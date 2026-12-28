//! User settings and remembered devices, stored as JSON in the per-user configuration directory.

mod saved;

pub use saved::{SavedDevice, SavedProjects, UpdateCheck};

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not find your user configuration directory; set FLUTTERLINK_CONFIG_DIR")]
    NoDirectory,
    #[error("could not access {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{} is not valid: {source}. Fix or delete the file", path.display())]
    Invalid {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// Choices the user made by hand. `None` means the default: tools are detected
/// automatically.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub flutter_sdk: Option<PathBuf>,
    pub android_sdk: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    /// `false` turns off the daily look for a new version.
    pub check_for_updates: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Uses `FLUTTERLINK_CONFIG_DIR` when set, otherwise the platform default.
    pub fn open_default() -> Result<Self, ConfigError> {
        default_dir().map(Self::at).ok_or(ConfigError::NoDirectory)
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    /// Loads settings. A missing file means defaults; a damaged one is an error,
    /// so it is never silently overwritten.
    pub fn load_settings(&self) -> Result<Settings, ConfigError> {
        load(&self.settings_path())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), ConfigError> {
        save(&self.settings_path(), settings)
    }

    /// Remembered wireless devices, most recently used first.
    pub fn load_devices(&self) -> Result<Vec<SavedDevice>, ConfigError> {
        load(&self.devices_path())
    }

    /// Remembers a device and makes it the most recently used one.
    pub fn remember_device(&self, device: SavedDevice) -> Result<(), ConfigError> {
        let mut devices = self.load_devices()?;
        saved::remember(&mut devices, device);
        save(&self.devices_path(), &devices)
    }

    /// Known projects and the active one.
    pub fn load_projects(&self) -> Result<SavedProjects, ConfigError> {
        load(&self.dir.join("projects.json"))
    }

    pub fn save_projects(&self, projects: &SavedProjects) -> Result<(), ConfigError> {
        save(&self.dir.join("projects.json"), projects)
    }

    pub fn load_update_check(&self) -> Result<UpdateCheck, ConfigError> {
        load(&self.dir.join("updates.json"))
    }

    pub fn save_update_check(&self, check: &UpdateCheck) -> Result<(), ConfigError> {
        save(&self.dir.join("updates.json"), check)
    }

    /// Where running apps announce themselves to other FlutterLink processes.
    pub fn sessions_dir(&self) -> PathBuf {
        self.dir.join("sessions")
    }

    fn devices_path(&self) -> PathBuf {
        self.dir.join("devices.json")
    }
}

fn load<T: DeserializeOwned + Default>(path: &Path) -> Result<T, ConfigError> {
    let path = path.to_path_buf();
    match fs::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|source| ConfigError::Invalid { path, source })
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(source) => Err(ConfigError::Io { path, source }),
    }
}

fn save<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), ConfigError> {
    let json = serde_json::to_vec_pretty(value).map_err(|source| ConfigError::Invalid {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, &json).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Writes beside the target and renames, so a crash cannot leave half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    let mut file = fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

fn default_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if let Some(dir) = var("FLUTTERLINK_CONFIG_DIR") {
        return Some(dir);
    }
    if cfg!(windows) {
        var("APPDATA").map(|dir| dir.join("FlutterLink"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|dir| dir.join("Library/Application Support/FlutterLink"))
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|dir| dir.join(".config")))
            .map(|dir| dir.join("flutterlink"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_replace() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("nested"));
        assert_eq!(store.load_settings().unwrap(), Settings::default());

        for name in ["one", "two"] {
            let settings = Settings {
                adb: Some(name.into()),
                ..Settings::default()
            };
            store.save_settings(&settings).unwrap();
            assert_eq!(store.load_settings().unwrap(), settings);
        }
    }

    #[test]
    fn damaged_settings_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        fs::write(store.settings_path(), "{oops").unwrap();
        assert!(matches!(
            store.load_settings(),
            Err(ConfigError::Invalid { .. })
        ));
    }
}
