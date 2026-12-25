use std::fmt;
use std::str::FromStr;

use serde::Serialize;

/// A validated `host:port`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(into = "String")]
pub struct Endpoint {
    host: String,
    port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a valid address; use ip:port, such as 192.168.1.20:37251")]
pub struct InvalidEndpoint(String);

impl FromStr for Endpoint {
    type Err = InvalidEndpoint;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidEndpoint(text.to_owned());
        let (host, port) = text.trim().rsplit_once(':').ok_or_else(invalid)?;
        let port: u16 = port.parse().map_err(|_| invalid())?;
        // "192.1.3" is a legal host name to some resolvers, but here it is a typo.
        let numeric = host.rsplit('.').next().is_some_and(is_number);
        let valid_host = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            Some(v6) => v6.parse::<std::net::Ipv6Addr>().is_ok(),
            None if numeric => host.parse::<std::net::Ipv4Addr>().is_ok(),
            None => {
                host.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && host
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            }
        };
        if port == 0 || !valid_host {
            return Err(invalid());
        }
        Ok(Self {
            host: host.to_owned(),
            port,
        })
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

impl Endpoint {
    pub fn host(&self) -> &str {
        &self.host
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

impl From<Endpoint> for String {
    fn from(endpoint: Endpoint) -> Self {
        endpoint.to_string()
    }
}

/// A six-digit pairing code. `Debug` hides it so it cannot reach a log.
#[derive(Clone)]
pub struct PairingCode(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the pairing code must be the 6 digits shown on the device")]
pub struct InvalidCode;

impl FromStr for PairingCode {
    type Err = InvalidCode;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let code: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
            Ok(Self(code))
        } else {
            Err(InvalidCode)
        }
    }
}

impl PairingCode {
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingCode(hidden)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    /// The "Pair device with pairing code" screen is open.
    Pairing,
    /// Wireless debugging is on and accepts paired computers.
    Connect,
}

/// A device announcing itself on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdnsService {
    pub id: String,
    pub kind: ServiceKind,
    pub endpoint: Endpoint,
}

/// Parses `adb mdns services`. A device is repeated once per network adapter on
/// some computers, so duplicates are dropped.
pub(crate) fn parse_services(output: &str) -> Vec<MdnsService> {
    let mut services = Vec::new();
    for service in output.lines().filter_map(parse_service) {
        if !services.contains(&service) {
            services.push(service);
        }
    }
    services
}

fn parse_service(line: &str) -> Option<MdnsService> {
    let mut fields = line.split('\t').map(str::trim);
    let id = fields.next()?.to_owned();
    let kind = match fields.next()?.trim_end_matches('.') {
        "_adb-tls-pairing._tcp" => ServiceKind::Pairing,
        "_adb-tls-connect._tcp" => ServiceKind::Connect,
        _ => return None,
    };
    let endpoint = fields.next()?.parse().ok()?;
    Some(MdnsService { id, kind, endpoint })
}

/// `Ok` holds the device's network name when adb reports it.
pub(crate) fn parse_pair(output: &str) -> Result<Option<String>, String> {
    match output
        .lines()
        .find(|line| line.trim().starts_with("Successfully paired"))
    {
        Some(line) => Ok(line
            .split_once("[guid=")
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(guid, _)| guid.to_owned())),
        // adb's wording for "nothing answered there".
        None if output.contains("protocol fault") => {
            Err("no pairing screen answered at that address".to_owned())
        }
        None => Err(failure_text(output)),
    }
}

/// adb often exits with 0 when connecting fails, so only its text counts.
pub(crate) fn parse_connect(output: &str) -> Result<(), String> {
    let connected = output.lines().any(|line| {
        let line = line.trim();
        line.starts_with("connected to ") || line.starts_with("already connected to ")
    });
    if connected {
        Ok(())
    } else {
        Err(failure_text(output))
    }
}

fn failure_text(output: &str) -> String {
    let lines: Vec<&str> = output
        .lines()
        .map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("Failed: ").unwrap_or(line);
            line.strip_prefix("error: ").unwrap_or(line)
        })
        .filter(|line| !line.is_empty() && !line.starts_with('*'))
        .collect();
    if lines.is_empty() {
        "adb gave no reason".to_owned()
    } else {
        lines.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_validated() {
        for good in [
            "192.168.1.20:37251",
            "my-phone.local:5555",
            "[fe80::1]:5555",
        ] {
            assert_eq!(good.parse::<Endpoint>().unwrap().to_string(), good);
        }
        for bad in [
            "",
            "192.168.1.20",
            "192.168.1.20:0",
            "192.168.1.20:99999",
            "-s:5555",
            "a b:5555",
            "fe80::1:5555",
            "192.1.3:34681",
            "192.168.1.300:5555",
            "192.168.1.3.4:5555",
            ":5555",
        ] {
            assert!(bad.parse::<Endpoint>().is_err(), "{bad}");
        }
    }

    #[test]
    fn codes_are_validated_and_hidden() {
        let code: PairingCode = " 123 456\n".parse().unwrap();
        assert_eq!(code.expose(), "123456");
        assert!(!format!("{code:?}").contains("123"));
        for bad in ["12345", "1234567", "12345a", ""] {
            assert!(bad.parse::<PairingCode>().is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_services_with_and_without_trailing_dot() {
        let output = "List of discovered mdns services\r\n\
            adb-R58M-aBc\t_adb-tls-connect._tcp\t192.168.1.20:41235\r\n\
            adb-R58M-aBc\t_adb-tls-pairing._tcp.\t192.168.1.20:37251\r\n\
            adb-R58M-aBc\t_adb-tls-connect._tcp\t192.168.1.20:41235\r\n\
            adb-OLD\t_adb._tcp\t192.168.1.30:5555\r\n";
        let services = parse_services(output);
        assert_eq!(services.len(), 2);
        assert_eq!(services[0].id, "adb-R58M-aBc");
        assert_eq!(services[0].kind, ServiceKind::Connect);
        assert_eq!(services[1].kind, ServiceKind::Pairing);
        assert_eq!(services[1].endpoint.to_string(), "192.168.1.20:37251");
    }

    #[test]
    fn classifies_pairing_output() {
        assert_eq!(
            parse_pair("Successfully paired to 192.168.1.20:37251 [guid=adb-R58M-aBc]\r\n"),
            Ok(Some("adb-R58M-aBc".into()))
        );
        assert_eq!(
            parse_pair("Failed: Wrong password or connection was dropped.\n"),
            Err("Wrong password or connection was dropped.".into())
        );
        assert_eq!(
            parse_pair("error: protocol fault (couldn't read status message): No error"),
            Err("no pairing screen answered at that address".into())
        );
    }

    #[test]
    fn classifies_connect_output() {
        assert!(parse_connect("connected to 10.0.0.2:5555\n").is_ok());
        assert!(parse_connect("already connected to 10.0.0.2:5555\n").is_ok());
        for bad in [
            "failed to connect to 10.0.0.2:5555",
            "failed to authenticate to 10.0.0.2:5555",
            "cannot connect to 10.0.0.2:5555: No connection could be made (10061)",
            "",
        ] {
            assert!(parse_connect(bad).is_err(), "{bad}");
        }
    }
}
