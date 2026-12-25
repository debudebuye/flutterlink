use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A wireless device that connected successfully before.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDevice {
    /// The name the device announces on the network. It stays the same when the
    /// address changes. Unknown for devices that were only given by address.
    pub id: Option<String>,
    /// Last address that worked. Android changes the port, so this is a hint.
    pub address: String,
    pub model: Option<String>,
}

impl SavedDevice {
    fn is_same_device(&self, other: &Self) -> bool {
        self.address == other.address || (self.id.is_some() && self.id == other.id)
    }
}

/// Project folders the user has added or that a scan found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedProjects {
    pub active: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
    /// Whether a scan has completed, so an empty list is not scanned every time.
    pub scanned: bool,
}

/// Puts `device` first, replacing any earlier entry for it.
pub(crate) fn remember(devices: &mut Vec<SavedDevice>, mut device: SavedDevice) {
    if let Some(old) = devices.iter().find(|old| old.is_same_device(&device)) {
        device.id = device.id.or_else(|| old.id.clone());
        device.model = device.model.or_else(|| old.model.clone());
    }
    devices.retain(|old| !old.is_same_device(&device));
    devices.insert(0, device);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_device_on_a_new_port_replaces_the_old_entry() {
        let saved = |id: Option<&str>, address: &str| SavedDevice {
            id: id.map(Into::into),
            address: address.into(),
            model: None,
        };
        let mut devices = vec![
            saved(Some("a"), "10.0.0.1:1"),
            saved(Some("b"), "10.0.0.2:1"),
        ];
        remember(&mut devices, saved(Some("b"), "10.0.0.2:2"));
        assert_eq!(
            devices,
            [
                saved(Some("b"), "10.0.0.2:2"),
                saved(Some("a"), "10.0.0.1:1")
            ]
        );

        remember(&mut devices, saved(None, "10.0.0.1:1"));
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].id.as_deref(), Some("a"), "known id is kept");
    }
}
