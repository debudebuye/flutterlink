//! Pairing and connection workflows.

use std::time::Duration;

use flutterlink_adb::{
    Adb, AdbError, DeviceState, Endpoint, MdnsService, PairingCode, ServiceKind,
};
use flutterlink_config::{ConfigError, SavedDevice, Store};
use serde::Serialize;
use tokio::time::{Instant, sleep};

use crate::{Connection, Device, list};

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
pub async fn find_pairing_endpoint(adb: &Adb) -> Result<Endpoint, WirelessError> {
    let found = discover(adb, ServiceKind::Pairing, |services| !services.is_empty()).await?;
    only_one(found)?.ok_or(WirelessError::NoPairingDevice)
}

/// Pairs, then connects if the device can be found on the network.
pub async fn pair(
    adb: &Adb,
    store: &Store,
    endpoint: &Endpoint,
    code: &PairingCode,
) -> Result<Paired, WirelessError> {
    let Some(id) = adb.pair(endpoint, code).await? else {
        return Ok(Paired { device: None });
    };

    // The ADB server may connect to a newly paired device by itself. Give it a
    // moment first, otherwise the same phone is listed twice.
    let started = Instant::now();
    while started.elapsed() < DISCOVERY_WAIT {
        if let Some(device) = find_online(adb, Some(&id), None).await? {
            let address = address_of(adb, &id).await?;
            remember(store, Some(id), address, &device)?;
            return Ok(Paired {
                device: Some(device),
            });
        }
        if started.elapsed() > 3 * POLL_INTERVAL
            && let Some(address) = address_of(adb, &id).await?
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
    store: &Store,
    target: Option<&Endpoint>,
) -> Result<Connected, WirelessError> {
    if let Some(endpoint) = target {
        let services = adb.mdns_services().await.unwrap_or_default();
        let service = services
            .into_iter()
            .find(|s| s.kind == ServiceKind::Connect && s.endpoint == *endpoint);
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

    let services = discover(adb, ServiceKind::Connect, |found| {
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
    known.id.as_ref() == Some(&service.id) || known.address == service.endpoint.to_string()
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

/// Disconnects `target`, or the only connected wireless device.
pub async fn disconnect(adb: &Adb, target: Option<&str>) -> Result<String, WirelessError> {
    let mut serials: Vec<String> = list(adb)
        .await?
        .into_iter()
        .filter(|d| d.connection == Connection::Wifi)
        .map(|d| d.serial)
        .collect();
    let serial = match target {
        Some(target) => serials
            .into_iter()
            .find(|serial| serial == target)
            .ok_or_else(|| WirelessError::NotConnected(target.to_owned()))?,
        None if serials.len() > 1 => return Err(WirelessError::Ambiguous(serials)),
        None => serials.pop().ok_or(WirelessError::NothingConnected)?,
    };
    adb.disconnect(&serial).await?;
    Ok(serial)
}

async fn connect_to(
    adb: &Adb,
    store: &Store,
    id: Option<String>,
    endpoint: &Endpoint,
) -> Result<Device, WirelessError> {
    adb.connect(endpoint).await?;
    let serial = endpoint.to_string();
    let device = list(adb)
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
    Ok(list(adb)
        .await?
        .into_iter()
        .find(|d| d.state == DeviceState::Online && matches(&d.serial)))
}

async fn address_of(adb: &Adb, id: &str) -> Result<Option<Endpoint>, AdbError> {
    Ok(adb
        .mdns_services()
        .await?
        .into_iter()
        .find(|s| s.kind == ServiceKind::Connect && s.id == id)
        .map(|s| s.endpoint))
}

/// Polls until `enough` is satisfied or time runs out; returns what was seen last.
async fn discover(
    adb: &Adb,
    kind: ServiceKind,
    enough: impl Fn(&[MdnsService]) -> bool,
) -> Result<Vec<MdnsService>, AdbError> {
    let started = Instant::now();
    loop {
        let mut found = adb.mdns_services().await?;
        found.retain(|service| service.kind == kind);
        if enough(&found) || started.elapsed() >= DISCOVERY_WAIT {
            return Ok(found);
        }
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
