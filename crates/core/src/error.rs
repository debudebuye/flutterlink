use flutterlink_adb::AdbError;
use flutterlink_config::ConfigError;
use flutterlink_devices::WirelessError;
use flutterlink_projects::ProjectError;

use crate::doctor::{FIX_SETTINGS, INSTALL_ADB};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Adb(#[from] AdbError),
    #[error(transparent)]
    Wireless(#[from] WirelessError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("could not find your user folder")]
    NoHome,
}

impl Error {
    /// The next step to suggest, when there is an obvious one.
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Adb(error) | Self::Wireless(WirelessError::Adb(error)) => adb_hint(error),
            Self::Wireless(error) => wireless_hint(error),
            Self::Project(error) => project_hint(error),
            Self::Config(_) | Self::NoHome => None,
        }
    }
}

fn adb_hint(error: &AdbError) -> Option<&'static str> {
    match error {
        AdbError::NotFound => Some(INSTALL_ADB),
        AdbError::ConfiguredPathMissing(_) => Some(FIX_SETTINGS),
        AdbError::PairingFailed(_) => Some(
            "check the code and address, and keep the pairing screen open; the code and port change each time it is opened",
        ),
        AdbError::ConnectFailed { .. } => Some(
            "check that wireless debugging is on, both devices share a network, and the address is the one on the main Wireless debugging screen; a new device must be paired first",
        ),
        AdbError::Process(_) | AdbError::Failed(_) => None,
    }
}

fn wireless_hint(error: &WirelessError) -> Option<&'static str> {
    match error {
        WirelessError::NoPairingDevice => Some(
            "on the phone open Developer options > Wireless debugging > Pair device with pairing code; if it is on but not found, run `flutterlink restart-adb`, or `flutterlink pair <ip:port>` with the address shown there",
        ),
        WirelessError::NothingToConnect => Some(
            "turn on Wireless debugging on the phone; if it is on but not found, run `flutterlink restart-adb` or `flutterlink connect <ip:port>`; use `flutterlink pair` for a new device",
        ),
        WirelessError::Ambiguous(_) => Some("run the command again with the one you want"),
        WirelessError::NotConnected(_) => Some("run `flutterlink devices` to see serials"),
        WirelessError::NothingConnected | WirelessError::Adb(_) | WirelessError::Config(_) => None,
    }
}

fn project_hint(error: &ProjectError) -> Option<&'static str> {
    match error {
        ProjectError::Unknown(_) => Some(
            "run `flutterlink projects` to see names, or `flutterlink projects --scan` to search again",
        ),
        ProjectError::Ambiguous { .. } => {
            Some("use the full folder: `flutterlink project select \"<folder>\"`")
        }
        ProjectError::NoPubspec(_) => Some("choose the folder that contains pubspec.yaml"),
        ProjectError::NotAnApp { .. } | ProjectError::Io { .. } | ProjectError::Config(_) => None,
    }
}
