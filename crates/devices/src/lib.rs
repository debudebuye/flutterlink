//! The device model shared by every front end.

mod lan;
mod reverse;
mod wireless;

pub use lan::Lan;
pub use reverse::{ReversedPorts, reverse};
pub use wireless::{
    Connected, Paired, WirelessError, connect, disconnect, find_pairing_endpoint, pair,
};

use flutterlink_adb::{Adb, AdbDevice, AdbError, DeviceState};
use serde::Serialize;
use tokio::task::JoinSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    Usb,
    Wifi,
    Emulator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    pub serial: String,
    /// More serials of the same phone, when it is connected in several ways.
    pub other_serials: Vec<String>,
    pub state: DeviceState,
    pub connection: Connection,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub android_version: Option<String>,
    pub api_level: Option<u32>,
}

impl Device {
    /// This device, reached through `serial`, if that is one of its connections.
    pub fn through(mut self, serial: &str) -> Option<Self> {
        if self.serial != serial {
            let other = self.other_serials.iter_mut().find(|s| *s == serial)?;
            std::mem::swap(&mut self.serial, other);
            self.connection = connection_of(&self.serial);
        }
        Some(self)
    }

    /// Adds another connection of the same phone, and prefers the better one.
    fn merge(&mut self, mut other: Self) {
        if preference(&other.serial) < preference(&self.serial) {
            std::mem::swap(self, &mut other);
        }
        self.other_serials.push(other.serial);
        self.other_serials.append(&mut other.other_serials);
    }

    /// What the user can do when the device is not ready.
    pub fn hint(&self) -> Option<&'static str> {
        match self.state {
            DeviceState::Unauthorized => {
                Some("unlock the device and accept the \"Allow debugging\" prompt")
            }
            DeviceState::Offline => Some("reconnect the device, or turn debugging off and on"),
            DeviceState::NoPermissions => Some(
                "add udev rules for the device (Ubuntu: install android-sdk-platform-tools-common)",
            ),
            DeviceState::Online | DeviceState::Other(_) => None,
        }
    }
}

/// Lists devices. A phone that is connected in several ways is listed once.
pub async fn list(adb: &Adb) -> Result<Vec<Device>, AdbError> {
    let mut phones: Vec<(Device, Option<String>)> = Vec::new();
    for (device, hardware) in describe_all(adb).await? {
        // Two cables always mean two phones, even if a maker reused a serial.
        let same = phones.iter_mut().find(|(known, id)| {
            hardware.is_some()
                && *id == hardware
                && (known.connection, device.connection) != (Connection::Usb, Connection::Usb)
        });
        match same {
            Some((known, _)) => known.merge(device),
            None => phones.push((device, hardware)),
        }
    }
    Ok(phones.into_iter().map(|(device, _)| device).collect())
}

/// Lists every connection by itself, even when several lead to one phone.
async fn connections(adb: &Adb) -> Result<Vec<Device>, AdbError> {
    let all = describe_all(adb).await?;
    Ok(all.into_iter().map(|(device, _)| device).collect())
}

/// Every connection with its phone's hardware serial, asking the ready ones for
/// details in parallel.
///
/// A device that disappears or fails while being queried is still listed, only
/// with fewer details.
async fn describe_all(adb: &Adb) -> Result<Vec<(Device, Option<String>)>, AdbError> {
    let mut tasks = JoinSet::new();
    for (index, found) in adb.devices().await?.into_iter().enumerate() {
        let adb = adb.clone();
        tasks.spawn(async move { (index, describe(&adb, found).await) });
    }
    let mut devices = tasks.join_all().await;
    devices.sort_by_key(|(index, _)| *index);
    Ok(devices.into_iter().map(|(_, device)| device).collect())
}

async fn describe(adb: &Adb, found: AdbDevice) -> (Device, Option<String>) {
    let mut hardware = None;
    let mut device = Device {
        connection: connection_of(&found.serial),
        serial: found.serial,
        other_serials: Vec::new(),
        state: found.state,
        manufacturer: None,
        model: found.model,
        android_version: None,
        api_level: None,
    };
    if device.state == DeviceState::Online {
        let names = [
            "ro.product.manufacturer",
            "ro.product.model",
            "ro.build.version.release",
            "ro.build.version.sdk",
            "ro.serialno",
        ];
        if let Ok([manufacturer, model, version, sdk, serial]) =
            adb.properties(&device.serial, names).await
        {
            let present = |text: String| Some(text).filter(|t| !t.is_empty());
            device.manufacturer = present(manufacturer);
            device.model = present(model).or(device.model);
            device.android_version = present(version);
            device.api_level = sdk.parse().ok();
            hardware = Some(serial).filter(|s| is_unique(s));
        }
    }
    (device, hardware)
}

/// Whether a hardware serial identifies one phone. Emulators and some cheap phones
/// all report the same one.
fn is_unique(serial: &str) -> bool {
    !(serial.is_empty()
        || serial == "unknown"
        || serial.eq_ignore_ascii_case("0123456789ABCDEF")
        || serial.starts_with("EMULATOR"))
}

/// A cable is fastest, and an address is easier to type than a network name.
fn preference(serial: &str) -> u8 {
    match connection_of(serial) {
        Connection::Usb | Connection::Emulator => 0,
        Connection::Wifi if serial.contains("._adb") => 2,
        Connection::Wifi => 1,
    }
}

fn connection_of(serial: &str) -> Connection {
    if serial.starts_with("emulator-") {
        Connection::Emulator
    } else if serial.contains(':') || serial.contains("._adb") {
        Connection::Wifi
    } else {
        Connection::Usb
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_connections() {
        for (serial, expected) in [
            ("R58M123ABC", Connection::Usb),
            ("192.168.1.20:5555", Connection::Wifi),
            ("adb-R58M-abc._adb-tls-connect._tcp", Connection::Wifi),
            ("emulator-5554", Connection::Emulator),
        ] {
            assert_eq!(connection_of(serial), expected, "{serial}");
        }
    }
}
