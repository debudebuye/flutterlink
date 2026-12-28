//! Pairing and connection workflows.

use std::net::Ipv4Addr;
use std::time::Duration;

use flutterlink_adb::{
    Adb, AdbError, DeviceState, Endpoint, MdnsService, PairingCode, ServiceKind,
};
use flutterlink_config::{ConfigError, SavedDevice, Store};
use serde::Serialize;
use tokio::time::{Instant, sleep};

use crate::{Connection, Device, Lan, connection_of, connections, list};

/// Discovery needs a moment after the ADB server starts or a screen is opened.
const DISCOVERY_WAIT: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, thiserror::Error)]
pub enum WirelessError {
    #[error("no device is waiting to be paired on this network")]
    NoPairingDevice,
    #[error("no wireless device was found")]
    NothingToConnect,
    #[error("no wireless device is connected")]
    NothingConnected,
    #[error("`{0}` is not a connected wireless device")]
    NotConnected(String),
    #[error("more than one device matches: {}", .0.join(", "))]
    Ambiguous(Vec<String>),
    #[error(transparent)]
    Adb(#[from] AdbError),
    #[error(transparent)]
    Config(#[from] ConfigError),
}

#[derive(Debug, Clone, Serialize)]
pub struct Paired {
    /// `None` when pairing worked but the device could not be connected yet.
    pub device: Option<Device>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Connected {
    pub device: Device,
    pub already_connected: bool,
}

/// Finds the one device whose pairing screen is open.
pub async fn find_pairing_endpoint(
    adb: &Adb,
    lan: &Lan,
    store: &Store,
) -> Result<Endpoint, WirelessError> {
    let known = hosts(&store.load_devices()?);
    let found = discover(adb, lan, ServiceKind::Pairing, &known, |services| {
        !services.is_empty()
    })
    .await?;
    only_one(found)?.ok_or(WirelessError::NoPairingDevice)
}

/// Pairs, then connects if the device can be found on the network.
pub async fn pair(
    adb: &Adb,
    lan: &Lan,
    store: &Store,
    endpoint: &Endpoint,
    code: &PairingCode,
) -> Result<Paired, WirelessError> {
    let Some(id) = adb.pair(endpoint, code).await? else {
        return Ok(Paired { device: None });
    };

    // The ADB server may connect to a newly paired device by itself. Give it a
    // moment first, otherwise the same phone is listed twice.
    let host = host_ip(endpoint).into_iter().collect::<Vec<_>>();
    let started = Instant::now();
    while started.elapsed() < DISCOVERY_WAIT {
        if let Some(device) = find_online(adb, Some(&id), None).await? {
            let address = address_of(adb, lan, &id, &host).await?;
            remember(store, Some(id), address, &device)?;
            return Ok(Paired {
                device: Some(device),
            });
        }
        if started.elapsed() > 3 * POLL_INTERVAL
            && let Some(address) = address_of(adb, lan, &id, &host).await?
            && let Ok(device) = connect_to(adb, store, Some(id.clone()), &address).await
        {
            return Ok(Paired {
                device: Some(device),
            });
        }
        sleep(POLL_INTERVAL).await;
    }
    Ok(Paired { device: None })
}

/// Connects to `target`, or to the most recently used device that answers.
///
/// Without a target, unknown devices are only tried when exactly one is
/// announcing itself, so other people's phones are left alone.
pub async fn connect(
    adb: &Adb,
    lan: &Lan,
    store: &Store,
    target: Option<&Endpoint>,
) -> Result<Connected, WirelessError> {
    if let Some(endpoint) = target {
        let host = host_ip(endpoint).into_iter().collect::<Vec<_>>();
        let service = look(adb, lan, ServiceKind::Connect, &host)
            .await
            .unwrap_or_default()
            .into_iter()
            .find(|s| s.endpoint == *endpoint);
        return connect_or_reuse(adb, store, service.map(|s| s.id), endpoint).await;
    }

    let saved = store.load_devices()?;
    for known in &saved {
        if let Some(device) = find_online(adb, known.id.as_deref(), Some(&known.address)).await? {
            return Ok(Connected {
                device,
                already_connected: true,
            });
        }
    }

    let services = discover(adb, lan, ServiceKind::Connect, &hosts(&saved), |found| {
        if saved.is_empty() {
            !found.is_empty()
        } else {
            found.iter().any(|s| saved.iter().any(|k| is_known(k, s)))
        }
    })
    .await?;

    if saved.is_empty() {
        let id = services.first().map(|s| s.id.clone());
        let endpoint = only_one(services)?.ok_or(WirelessError::NothingToConnect)?;
        return connect_or_reuse(adb, store, id, &endpoint).await;
    }

    // Devices seen on the network right now come first: a stale address can take
    // many seconds to fail.
    let mut candidates = Vec::new();
    let mut stale = Vec::new();
    for known in &saved {
        if let Some(service) = services.iter().find(|s| is_known(known, s)) {
            candidates.push((Some(service.id.clone()), service.endpoint.clone()));
        } else if let Ok(endpoint) = known.address.parse() {
            stale.push((known.id.clone(), endpoint));
        }
    }
    candidates.append(&mut stale);

    let mut last_error = WirelessError::NothingToConnect;
    for (id, endpoint) in candidates {
        match connect_or_reuse(adb, store, id, &endpoint).await {
            Ok(connected) => return Ok(connected),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

fn is_known(known: &SavedDevice, service: &MdnsService) -> bool {
    match &known.id {
        Some(id) => *id == service.id || known.address == service.endpoint.to_string(),
        // Saved by address only. The port changes, so the host has to be enough; a
        // phone that was never paired refuses the connection anyway.
        None => known
            .address
            .parse::<Endpoint>()
            .is_ok_and(|saved| saved.host() == service.endpoint.host()),
    }
}

/// Where saved phones were last seen, to ask them directly.
fn hosts(saved: &[SavedDevice]) -> Vec<Ipv4Addr> {
    let mut hosts: Vec<Ipv4Addr> = saved
        .iter()
        .filter_map(|known| host_ip(&known.address.parse().ok()?))
        .collect();
    hosts.sort();
    hosts.dedup();
    hosts
}

fn host_ip(endpoint: &Endpoint) -> Option<Ipv4Addr> {
    endpoint.host().parse().ok()
}

/// Connects unless the device is already there, perhaps under its network name:
/// the ADB server connects to paired devices by itself.
async fn connect_or_reuse(
    adb: &Adb,
    store: &Store,
    id: Option<String>,
    endpoint: &Endpoint,
) -> Result<Connected, WirelessError> {
    if let Some(device) = find_online(adb, id.as_deref(), Some(&endpoint.to_string())).await? {
        remember(store, id, Some(endpoint.clone()), &device)?;
        return Ok(Connected {
            device,
            already_connected: true,
        });
    }
    Ok(Connected {
        device: connect_to(adb, store, id, endpoint).await?,
        already_connected: false,
    })
}

/// Disconnects `target`, or the only connected wireless device. Every wireless
/// connection of that phone is closed, otherwise it would still be connected.
pub async fn disconnect(adb: &Adb, target: Option<&str>) -> Result<String, WirelessError> {
    let mut phones: Vec<Vec<String>> = list(adb)
        .await?
        .into_iter()
        .map(|d| {
            let mut serials = vec![d.serial];
            serials.extend(d.other_serials);
            serials.retain(|s| connection_of(s) == Connection::Wifi);
            serials
        })
        .filter(|serials| !serials.is_empty())
        .collect();
    let serials = match target {
        Some(target) => phones
            .into_iter()
            .find(|serials| serials.iter().any(|serial| serial == target))
            .ok_or_else(|| WirelessError::NotConnected(target.to_owned()))?,
        None if phones.len() > 1 => {
            let first = phones.into_iter().filter_map(|s| s.into_iter().next());
            return Err(WirelessError::Ambiguous(first.collect()));
        }
        None => phones.pop().ok_or(WirelessError::NothingConnected)?,
    };
    for serial in &serials {
        adb.disconnect(serial).await?;
    }
    Ok(target.unwrap_or(&serials[0]).to_owned())
}

async fn connect_to(
    adb: &Adb,
    store: &Store,
    id: Option<String>,
    endpoint: &Endpoint,
) -> Result<Device, WirelessError> {
    adb.connect(endpoint).await?;
    let serial = endpoint.to_string();
    let device = connections(adb)
        .await?
        .into_iter()
        .find(|d| d.serial == serial)
        .ok_or_else(|| AdbError::ConnectFailed {
            endpoint: endpoint.clone(),
            reason: "the device disconnected straight away".into(),
        })?;
    remember(store, id, Some(endpoint.clone()), &device)?;
    Ok(device)
}

fn remember(
    store: &Store,
    id: Option<String>,
    address: Option<Endpoint>,
    device: &Device,
) -> Result<(), ConfigError> {
    store.remember_device(SavedDevice {
        id,
        address: address.map_or_else(|| device.serial.clone(), |a| a.to_string()),
        model: device.model.clone(),
    })
}

/// A ready device, found by network name or address.
async fn find_online(
    adb: &Adb,
    id: Option<&str>,
    address: Option<&str>,
) -> Result<Option<Device>, AdbError> {
    let matches = |serial: &str| {
        Some(serial) == address
            || id.is_some_and(|id| {
                serial
                    .strip_prefix(id)
                    .is_some_and(|rest| rest.starts_with("._adb"))
            })
    };
    Ok(connections(adb)
        .await?
        .into_iter()
        .find(|d| d.state == DeviceState::Online && matches(&d.serial)))
}

async fn address_of(
    adb: &Adb,
    lan: &Lan,
    id: &str,
    host: &[Ipv4Addr],
) -> Result<Option<Endpoint>, AdbError> {
    let services = look(adb, lan, ServiceKind::Connect, host).await?;
    Ok(services
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.endpoint))
}

/// One look at the network, through both ADB and our own questions.
async fn look(
    adb: &Adb,
    lan: &Lan,
    kind: ServiceKind,
    known: &[Ipv4Addr],
) -> Result<Vec<MdnsService>, AdbError> {
    let (mut found, from_adb) = tokio::join!(lan.ask(kind, known), adb.mdns_services());
    match from_adb {
        // Our own answers are fresh, while ADB can remember an old port.
        Ok(services) => merge(&mut found, services.into_iter().filter(|s| s.kind == kind)),
        Err(error) if found.is_empty() => return Err(error),
        Err(_) => {}
    }
    Ok(found)
}

/// Adds phones that are not listed yet.
fn merge(found: &mut Vec<MdnsService>, more: impl IntoIterator<Item = MdnsService>) {
    for service in more {
        if !found.iter().any(|s| s.id == service.id) {
            found.push(service);
        }
    }
}

/// Looks until `enough` is satisfied or time runs out; returns everything seen, with
/// the latest address of each phone.
async fn discover(
    adb: &Adb,
    lan: &Lan,
    kind: ServiceKind,
    known: &[Ipv4Addr],
    enough: impl Fn(&[MdnsService]) -> bool,
) -> Result<Vec<MdnsService>, AdbError> {
    let started = Instant::now();
    let mut seen = Vec::new();
    loop {
        let mut found = look(adb, lan, kind, known).await?;
        merge(&mut found, seen);
        if enough(&found) || started.elapsed() >= DISCOVERY_WAIT {
            return Ok(found);
        }
        seen = found;
        sleep(POLL_INTERVAL).await;
    }
}

fn only_one(mut services: Vec<MdnsService>) -> Result<Option<Endpoint>, WirelessError> {
    if services.len() > 1 {
        return Err(WirelessError::Ambiguous(
            services.iter().map(|s| s.endpoint.to_string()).collect(),
        ));
    }
    Ok(services.pop().map(|s| s.endpoint))
}
