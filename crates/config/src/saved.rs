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
        if let (Some(id), Some(other_id)) = (&self.id, &other.id) {
            return id == other_id || self.address == other.address;
        }
        // One of them was given by address only, and the port changes often.
        self.address == other.address || (self.host() == other.host() && self.model == other.model)
    }

    fn host(&self) -> &str {
        self.address
            .rsplit_once(':')
            .map_or(&self.address, |(host, _)| host)
    }
}

/// Project folders the user has added or that a scan found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedProjects {
    pub active: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
    /// Whether a scan was made, so an empty list is not scanned every time.
    pub scanned: bool,
    /// Whether the last scan ran out of time, so some projects may be missing.
    pub incomplete: bool,
    /// The order in which projects were last listed, so a number keeps its meaning.
    pub listed: Vec<PathBuf>,
}

/// When to look for a new FlutterLink version again, in seconds since 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateCheck {
    pub next: u64,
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

    #[test]
    fn phones_saved_by_address_are_not_repeated_for_every_port() {
        let saved = |id: Option<&str>, address: &str, model: &str| SavedDevice {
            id: id.map(Into::into),
            address: address.into(),
            model: Some(model.into()),
        };
        let mut devices = vec![
            saved(None, "10.0.0.1:1", "A"),
            saved(None, "10.0.0.1:2", "A"),
            saved(None, "10.0.0.1:3", "B"),
        ];
        remember(&mut devices, saved(Some("a"), "10.0.0.1:4", "A"));
        assert_eq!(
            devices,
            [
                saved(Some("a"), "10.0.0.1:4", "A"),
                saved(None, "10.0.0.1:3", "B")
            ]
        );
    }
}
