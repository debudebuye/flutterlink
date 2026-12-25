use flutterlink_adb::AdbError;
use flutterlink_config::ConfigError;
use flutterlink_devices::WirelessError;
use flutterlink_flutter::{FlutterError, RunError};
use flutterlink_projects::ProjectError;

use crate::doctor::{FIX_SETTINGS, INSTALL_ADB, INSTALL_FLUTTER};
use crate::update::UpdateError;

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
    #[error(transparent)]
    Flutter(#[from] FlutterError),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error(transparent)]
    Update(#[from] UpdateError),
    #[error("no device is connected")]
    NoDevice,
    #[error("`{0}` is not connected and ready")]
    DeviceNotReady(String),
    #[error("more than one device is connected: {}", .0.join(", "))]
    SeveralDevices(Vec<String>),
    #[error("no app is running")]
    NothingRunning,
    #[error("more than one app is running: {}", .0.join(", "))]
    SeveralRunning(Vec<String>),
    #[error("{0}")]
    ActionFailed(String),
    #[error("could not talk to the running app: {0}")]
    Control(std::io::Error),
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
            Self::Flutter(FlutterError::NotFound) => Some(INSTALL_FLUTTER),
            Self::Flutter(FlutterError::ConfiguredPathInvalid(_)) => Some(FIX_SETTINGS),
            Self::Run(RunError::LaunchFailed) => {
                Some("see the messages above; `flutterlink doctor` checks your tools")
            }
            Self::Update(error) => Some(update_hint(error)),
            Self::NoDevice => Some("connect a phone with `flutterlink pair`, or plug one in"),
            Self::DeviceNotReady(_) => Some("run `flutterlink devices` to see serials and states"),
            Self::SeveralDevices(_) => Some("choose one with `--device <serial>`"),
            Self::NothingRunning => Some(
                "start one with `flutterlink run`; apps started elsewhere are not visible here",
            ),
            Self::SeveralRunning(_) => Some("add the project name or the device serial"),
            Self::Config(_)
            | Self::NoHome
            | Self::Run(RunError::Process(_))
            | Self::ActionFailed(_)
            | Self::Control(_) => None,
        }
    }
}

fn update_hint(error: &UpdateError) -> &'static str {
    match error {
        UpdateError::Download(_) => "check your internet connection and run the command again",
        UpdateError::Replace { .. } => {
            "check that you may change files in that folder and that no other FlutterLink is running"
        }
        UpdateError::Unsupported => {
            "build it from source: https://github.com/debudebuye/flutterlink#build-from-source"
        }
        _ => {
            "download it from https://github.com/debudebuye/flutterlink/releases/latest; your current version was not changed"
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
        ProjectError::Unknown { similar, .. } if similar.is_empty() => Some(
            "run `flutterlink projects` to see names, or `flutterlink projects --scan` to search again",
        ),
        ProjectError::Unknown { .. } | ProjectError::Ambiguous { .. } => {
            Some("use its number from `flutterlink projects`, or its full folder in quotes")
        }
        ProjectError::NoneSelected => {
            Some("run this inside a project, or choose one with `flutterlink project <name>`")
        }
        ProjectError::NoPubspec(_) => Some("choose the folder that contains pubspec.yaml"),
        ProjectError::NotAnApp { .. } | ProjectError::Io { .. } | ProjectError::Config(_) => None,
    }
}
