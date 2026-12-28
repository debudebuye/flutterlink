//! The FlutterLink engine. The CLI and desktop app use only this crate.

mod doctor;
mod error;
mod notes;
mod run;
mod update;

pub use doctor::{Check, Report, Status};
pub use error::Error;
pub use flutterlink_adb::{
    AdbError, DeviceState, Endpoint, InvalidCode, InvalidEndpoint, PairingCode,
};
pub use flutterlink_config::{ConfigError, SavedDevice, Settings, Store};
pub use flutterlink_devices::{Connected, Connection, Device, Paired, WirelessError};
pub use flutterlink_flutter::{
    Action, FlutterError, FlutterOption, FlutterSdk, InvalidOption, Request, RunEnd, RunError,
    RunEvent,
};
pub use flutterlink_projects::{Project, ProjectError, ProjectList};

pub use run::{Controlled, RunOptions, RunTarget, run_channel};
pub use update::{Installed, Update, UpdateError, check_update, install_update, installed};

use std::path::Path;

use flutterlink_adb::Adb;
use flutterlink_devices::Lan;
use flutterlink_process::system_env;

pub struct FlutterLink {
    store: Store,
    settings: Settings,
}

impl FlutterLink {
    /// Loads settings from the default location.
    pub fn open() -> Result<Self, Error> {
        let store = Store::open_default()?;
        let settings = store.load_settings()?;
        Ok(Self { store, settings })
    }

    /// Looks for a new version, at most once a day. Gives `None` when there is none,
    /// when it is too early, when GitHub does not answer or when it is turned off.
    pub fn update_notice(&self) -> impl Future<Output = Option<Update>> + Send + use<> {
        let store = self.store.clone();
        let wanted = self.settings.check_for_updates != Some(false);
        async move {
            if wanted {
                update::notice(&store).await
            } else {
                None
            }
        }
    }

    /// Checks every external tool FlutterLink depends on.
    pub async fn doctor(&self) -> Report {
        doctor::run(&self.settings, &self.store).await
    }

    pub async fn devices(&self) -> Result<Vec<Device>, Error> {
        Ok(flutterlink_devices::list(&self.adb()?).await?)
    }

    /// Finds the one device on the network whose pairing screen is open.
    pub async fn find_pairing_endpoint(&self) -> Result<Endpoint, Error> {
        Ok(
            flutterlink_devices::find_pairing_endpoint(&self.adb()?, &Lan::new(), &self.store)
                .await?,
        )
    }

    /// Pairs with a device, then connects to it and remembers it.
    pub async fn pair(&self, endpoint: &Endpoint, code: &PairingCode) -> Result<Paired, Error> {
        Ok(
            flutterlink_devices::pair(&self.adb()?, &Lan::new(), &self.store, endpoint, code)
                .await?,
        )
    }

    /// Connects to an address, or to the last used device when none is given.
    pub async fn connect(&self, endpoint: Option<&Endpoint>) -> Result<Connected, Error> {
        Ok(flutterlink_devices::connect(&self.adb()?, &Lan::new(), &self.store, endpoint).await?)
    }

    /// Disconnects a wireless device and returns its serial.
    pub async fn disconnect(&self, serial: Option<&str>) -> Result<String, Error> {
        Ok(flutterlink_devices::disconnect(&self.adb()?, serial).await?)
    }

    /// Restarts the shared ADB server, dropping all wireless connections.
    pub async fn restart_adb(&self) -> Result<(), Error> {
        Ok(self.adb()?.restart_server().await?)
    }

    /// Lists Flutter apps. The first call, `rescan` or a project that was moved
    /// makes it search the user's folder.
    pub async fn projects(&self, rescan: bool) -> Result<ProjectList, Error> {
        let store = self.store.clone();
        let home = std::env::home_dir().ok_or(Error::NoHome)?;
        // Searching reads thousands of folders, so keep it off the async thread.
        tokio::task::spawn_blocking(move || flutterlink_projects::list(&store, &home, rescan))
            .await
            .expect("project search does not panic")
            .map_err(Error::from)
    }

    pub fn add_project(&self, path: &Path) -> Result<Project, Error> {
        Ok(flutterlink_projects::add(&self.store, path)?)
    }

    /// Makes a project active, by name or folder.
    pub fn select_project(&self, wanted: &str) -> Result<Project, Error> {
        Ok(flutterlink_projects::select(&self.store, wanted)?)
    }

    fn adb(&self) -> Result<Adb, AdbError> {
        flutterlink_adb::locate(&self.settings, &system_env).map(|found| Adb::new(found.path))
    }
}
