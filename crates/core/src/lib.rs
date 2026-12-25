//! The FlutterLink engine. The CLI and desktop app use only this crate.

mod doctor;
mod error;

pub use doctor::{Check, Report, Status};
pub use error::Error;
pub use flutterlink_adb::{
    AdbError, DeviceState, Endpoint, InvalidCode, InvalidEndpoint, PairingCode,
};
pub use flutterlink_config::{ConfigError, SavedDevice, Settings, Store};
pub use flutterlink_devices::{Connected, Connection, Device, Paired, WirelessError};
pub use flutterlink_flutter::{FlutterError, FlutterSdk};

use flutterlink_adb::Adb;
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

    /// Checks every external tool FlutterLink depends on.
    pub async fn doctor(&self) -> Report {
        doctor::run(&self.settings, &self.store).await
    }

    pub async fn devices(&self) -> Result<Vec<Device>, Error> {
        Ok(flutterlink_devices::list(&self.adb()?).await?)
    }

    /// Finds the one device on the network whose pairing screen is open.
    pub async fn find_pairing_endpoint(&self) -> Result<Endpoint, Error> {
        Ok(flutterlink_devices::find_pairing_endpoint(&self.adb()?).await?)
    }

    /// Pairs with a device, then connects to it and remembers it.
    pub async fn pair(&self, endpoint: &Endpoint, code: &PairingCode) -> Result<Paired, Error> {
        Ok(flutterlink_devices::pair(&self.adb()?, &self.store, endpoint, code).await?)
    }

    /// Connects to an address, or to the last used device when none is given.
    pub async fn connect(&self, endpoint: Option<&Endpoint>) -> Result<Connected, Error> {
        Ok(flutterlink_devices::connect(&self.adb()?, &self.store, endpoint).await?)
    }

    /// Disconnects a wireless device and returns its serial.
    pub async fn disconnect(&self, serial: Option<&str>) -> Result<String, Error> {
        Ok(flutterlink_devices::disconnect(&self.adb()?, serial).await?)
    }

    /// Restarts the shared ADB server, dropping all wireless connections.
    pub async fn restart_adb(&self) -> Result<(), Error> {
        Ok(self.adb()?.restart_server().await?)
    }

    fn adb(&self) -> Result<Adb, AdbError> {
        flutterlink_adb::locate(&self.settings, &system_env).map(|found| Adb::new(found.path))
    }
}
