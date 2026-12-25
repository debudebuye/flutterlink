//! Finds phones without the help of the ADB server.
//!
//! ADB waits for multicast mDNS answers. Phones often ignore multicast to save power,
//! and a long-running server can stop listening. A phone does answer a question sent
//! straight to its address, so known phones are asked directly as well.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdSocket};
use std::time::Duration;

use flutterlink_adb::{MdnsService, ServiceKind};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout_at};

const MULTICAST: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const PORT: u16 = 5353;
/// How long one round of questions waits for answers.
const ROUND: Duration = Duration::from_millis(500);

const TYPE_A: u16 = 1;
const TYPE_PTR: u16 = 12;
const TYPE_SRV: u16 = 33;

/// The local network, or a stand-in for tests.
#[derive(Debug, Clone, Default)]
pub struct Lan {
    only: Option<SocketAddr>,
}

impl Lan {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sends every question to one address instead of the network.
    pub fn only(address: SocketAddr) -> Self {
        Self {
            only: Some(address),
        }
    }

    /// Asks once who offers `kind`. Returns early when one of `known` answers.
    pub(crate) async fn ask(&self, kind: ServiceKind, known: &[Ipv4Addr]) -> Vec<MdnsService> {
        let question = question(service_name(kind));
        let mut sockets = Vec::new();
        for (from, to) in self.routes(known) {
            // A computer has adapters that lead nowhere; failing on one is normal.
            let Ok(socket) = UdpSocket::bind((from, 0)).await else {
                continue;
            };
            for address in to {
                let _ = socket.send_to(&question, address).await;
            }
            sockets.push(socket);
        }

        // Callers ask ADB at the same time, and starting a program can block for a
        // while. Let that happen first so it does not use up the listening time.
        tokio::task::yield_now().await;
        let deadline = Instant::now() + ROUND;
        let (sender, mut answers) = mpsc::channel(16);
        let mut listeners = JoinSet::new();
        for socket in sockets {
            let sender = sender.clone();
            listeners.spawn(async move {
                let mut buffer = [0; 9000];
                while let Ok(received) = timeout_at(deadline, socket.recv_from(&mut buffer)).await {
                    // Windows reports an unreachable phone as a receive error.
                    let Ok((length, source)) = received else {
                        continue;
                    };
                    let _ = sender.send((buffer[..length].to_vec(), source.ip())).await;
                }
            });
        }
        drop(sender);

        let mut found: Vec<MdnsService> = Vec::new();
        while let Some((message, source)) = answers.recv().await {
            let services = parse(&message, kind, source).unwrap_or_default();
            let answered = !services.is_empty();
            for service in services {
                if !found.contains(&service) {
                    found.push(service);
                }
            }
            if answered && matches!(source, IpAddr::V4(ip) if known.contains(&ip)) {
                break;
            }
        }
        found
    }

    /// Which local address to ask from, and whom to ask.
    fn routes(&self, known: &[Ipv4Addr]) -> Vec<(Ipv4Addr, Vec<SocketAddr>)> {
        if let Some(only) = self.only {
            return vec![(Ipv4Addr::UNSPECIFIED, vec![only])];
        }
        let direct = known.iter().map(|ip| (*ip, PORT).into()).collect();
        let mut routes = vec![(Ipv4Addr::UNSPECIFIED, direct)];
        // Virtual adapters can capture multicast, so send it from the adapters that
        // lead to the known phones and to the internet. 192.0.2.1 is a reserved
        // example address; nothing is sent to it.
        for towards in known.iter().copied().chain([Ipv4Addr::new(192, 0, 2, 1)]) {
            if let Some(local) = local_address(towards)
                && !routes.iter().any(|(from, _)| *from == local)
            {
                routes.push((local, vec![(MULTICAST, PORT).into()]));
            }
        }
        routes
    }
}

/// The address this computer would use to reach `target`. Sends nothing.
fn local_address(target: Ipv4Addr) -> Option<Ipv4Addr> {
    let socket = StdSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((target, PORT)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

fn service_name(kind: ServiceKind) -> &'static str {
    match kind {
        ServiceKind::Pairing => "_adb-tls-pairing._tcp.local",
        ServiceKind::Connect => "_adb-tls-connect._tcp.local",
    }
}

fn question(service: &str) -> Vec<u8> {
    let mut message = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in service.split('.') {
        message.push(label.len() as u8);
        message.extend(label.bytes());
    }
    message.push(0);
    message.extend(TYPE_PTR.to_be_bytes());
    message.extend([0x80, 1]); // Internet class, please answer directly.
    message
}

/// Reads the services out of an answer. `None` when it is malformed; anyone on the
/// network can send one, so nothing in it is trusted.
fn parse(message: &[u8], kind: ServiceKind, source: IpAddr) -> Option<Vec<MdnsService>> {
    let mut reader = Reader { message, at: 4 };
    let questions = reader.u16()?;
    let records = u32::from(reader.u16()?) + u32::from(reader.u16()?) + u32::from(reader.u16()?);
    for _ in 0..questions {
        reader.name()?;
        reader.skip(4)?;
    }

    let service = service_name(kind);
    let mut instances = Vec::new();
    let mut targets = HashMap::new();
    let mut addresses: HashMap<String, Vec<Ipv4Addr>> = HashMap::new();
    for _ in 0..records {
        let name = reader.name()?;
        let record = reader.u16()?;
        reader.skip(6)?;
        let length = usize::from(reader.u16()?);
        let end = reader.at + length;
        match record {
            TYPE_PTR if name.eq_ignore_ascii_case(service) => instances.push(reader.name()?),
            TYPE_SRV => {
                reader.skip(4)?;
                targets.insert(name, (reader.u16()?, reader.name()?));
            }
            TYPE_A if length == 4 => {
                let ip = <[u8; 4]>::try_from(message.get(reader.at..end)?).ok()?;
                addresses.entry(name).or_default().push(ip.into());
            }
            _ => {}
        }
        reader.at = end;
    }

    let services = instances.into_iter().filter_map(|instance| {
        let (port, host) = targets.get(&instance)?;
        let id = instance.strip_suffix(service)?.strip_suffix('.')?;
        let announced = addresses.get(host).map_or(&[][..], Vec::as_slice);
        // The address that answered is known to be reachable from here.
        let ip = match source {
            IpAddr::V4(ip) if announced.is_empty() || announced.contains(&ip) => ip,
            _ => *announced.first()?,
        };
        let printable = !id.is_empty() && id.bytes().all(|b| b.is_ascii_graphic());
        printable.then_some(MdnsService {
            id: id.to_owned(),
            kind,
            endpoint: format!("{ip}:{port}").parse().ok()?,
        })
    });
    Some(services.collect())
}

struct Reader<'a> {
    message: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u16(&mut self) -> Option<u16> {
        let bytes = self.message.get(self.at..self.at + 2)?;
        self.at += 2;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        self.at += count;
        (self.at <= self.message.len()).then_some(())
    }

    /// Reads a name, following compression pointers. Pointers may only lead
    /// backwards, so a hostile message cannot cause an endless loop.
    fn name(&mut self) -> Option<String> {
        let mut name = String::new();
        let mut at = self.at;
        let mut limit = at;
        let mut after = None;
        loop {
            let length = usize::from(*self.message.get(at)?);
            match length {
                0 => break,
                1..=63 => {
                    let label = self.message.get(at + 1..at + 1 + length)?;
                    if !name.is_empty() {
                        name.push('.');
                    }
                    name.push_str(std::str::from_utf8(label).ok()?);
                    at += 1 + length;
                }
                192.. => {
                    let low = usize::from(*self.message.get(at + 1)?);
                    after.get_or_insert(at + 2);
                    at = (length & 0x3f) << 8 | low;
                    if at >= limit {
                        return None;
                    }
                    limit = at;
                }
                _ => return None,
            }
        }
        self.at = after.unwrap_or(at + 1);
        Some(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout a Samsung phone on Android 17 sends, with made-up names.
    fn answer() -> Vec<u8> {
        let mut m = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 2];
        m.extend(b"\x10_adb-tls-connect\x04_tcp\x05local\0"); // at 12
        m.extend([0, 12, 0, 1, 0, 0, 0, 120, 0, 15]);
        let instance = m.len() as u8;
        m.extend(b"\x0cadb-PHONE-x1\xc0\x0c");
        m.extend([0xc0, instance, 0, 33, 0x80, 1, 0, 0, 0, 120, 0, 16]);
        m.extend([0, 0, 0, 0, 0x8b, 0xe3]);
        let host = m.len() as u8;
        m.extend(b"\x07Android\xc0\x22");
        m.extend([0xc0, host, 0, 1, 0x80, 1, 0, 0, 0, 120, 0, 4, 10, 0, 0, 2]);
        m
    }

    #[test]
    fn reads_name_address_and_port() {
        let found = parse(&answer(), ServiceKind::Connect, [10, 0, 0, 2].into()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "adb-PHONE-x1");
        assert_eq!(found[0].endpoint.to_string(), "10.0.0.2:35811");
        assert_eq!(
            parse(&answer(), ServiceKind::Pairing, [10, 0, 0, 2].into()),
            Some(vec![])
        );
    }

    #[test]
    fn damaged_answers_never_panic() {
        let answer = answer();
        for length in 0..answer.len() {
            assert!(
                parse(
                    &answer[..length],
                    ServiceKind::Connect,
                    [10, 0, 0, 2].into()
                )
                .is_none()
            );
        }
        for at in 0..answer.len() {
            for value in [0, 12, 63, 192, 255] {
                let mut damaged = answer.clone();
                damaged[at] = value;
                let _ = parse(&damaged, ServiceKind::Connect, [10, 0, 0, 2].into());
            }
        }
    }

    #[test]
    fn question_matches_the_standard_format() {
        let expected =
            b"\0\0\0\0\0\x01\0\0\0\0\0\0\x10_adb-tls-connect\x04_tcp\x05local\0\0\x0c\x80\x01";
        assert_eq!(question(service_name(ServiceKind::Connect)), expected);
    }
}
