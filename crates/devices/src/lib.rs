//! The device model shared by every front end.

mod lan;
mod wireless;

pub use lan::Lan;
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
    pub state: DeviceState,
    pub connection: Connection,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub android_version: Option<String>,
    pub api_level: Option<u32>,
}

impl Device {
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

/// Lists devices, asking the ready ones for details in parallel.
///
/// A device that disappears or fails while being queried is still listed, only
/// with fewer details.
pub async fn list(adb: &Adb) -> Result<Vec<Device>, AdbError> {
    let mut tasks = JoinSet::new();
    for (index, found) in adb.devices().await?.into_iter().enumerate() {
        let adb = adb.clone();
        tasks.spawn(async move { (index, describe(&adb, found).await) });
    }
    let mut devices = tasks.join_all().await;
    devices.sort_by_key(|(index, _)| *index);
    Ok(devices.into_iter().map(|(_, device)| device).collect())
}

async fn describe(adb: &Adb, found: AdbDevice) -> Device {
    let mut device = Device {
        connection: connection_of(&found.serial),
        serial: found.serial,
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
        ];
        if let Ok([manufacturer, model, version, sdk]) = adb.properties(&device.serial, names).await
        {
            let present = |text: String| Some(text).filter(|t| !t.is_empty());
            device.manufacturer = present(manufacturer);
            device.model = present(model).or(device.model);
            device.android_version = present(version);
            device.api_level = sdk.parse().ok();
        }
    }
    device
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
