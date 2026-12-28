use std::borrow::Cow;

use flutterlink_adb::AdbError;
use flutterlink_config::ConfigError;
use flutterlink_devices::{Device, WirelessError};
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
    #[error("more than one device is connected:{}", lines(devices))]
    SeveralDevices {
        devices: Vec<Device>,
        /// The project as it was asked for, to repeat it in the hint.
        project: Option<String>,
        /// Whether more options were given, which the hint does not repeat.
        more_options: bool,
    },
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
    pub fn hint(&self) -> Option<Cow<'static, str>> {
        if let Self::SeveralDevices {
            devices,
            project,
            more_options,
        } = self
        {
            let mut hint = choose_device(devices.first()?, project.as_deref());
            if *more_options {
                hint.push_str("; add your other options after it");
            }
            return Some(hint.into());
        }
        self.fixed_hint().map(Cow::Borrowed)
    }

    fn fixed_hint(&self) -> Option<&'static str> {
        match self {
            Self::Adb(error) | Self::Wireless(WirelessError::Adb(error)) => adb_hint(error),
            Self::Wireless(error) => wireless_hint(error),
            Self::Project(error) => project_hint(error),
            Self::Flutter(FlutterError::NotFound) => Some(INSTALL_FLUTTER),
            Self::Flutter(FlutterError::ConfiguredPathInvalid(_)) => Some(FIX_SETTINGS),
            Self::Run(RunError::LaunchFailed { install_failure }) => Some(
                install_failure
                    .as_deref()
                    .and_then(install_hint)
                    .unwrap_or("see the messages above; `flutterlink doctor` checks your tools"),
            ),
            Self::Update(error) => Some(update_hint(error)),
            Self::NoDevice => Some("connect a phone with `flutterlink pair`, or plug one in"),
            Self::DeviceNotReady(_) => Some("run `flutterlink devices` to see serials and states"),
            Self::NothingRunning => Some(
                "start one with `flutterlink run`; apps started elsewhere are not visible here",
            ),
            Self::SeveralRunning(_) => Some("add the project name or the device serial"),
            Self::Config(_)
            | Self::SeveralDevices { .. }
            | Self::NoHome
            | Self::Run(RunError::Process(_))
            | Self::ActionFailed(_)
            | Self::Control(_) => None,
        }
    }
}

fn lines(devices: &[Device]) -> String {
    let line = |d: &Device| {
        let name = d.model.as_deref().unwrap_or("Unknown");
        format!("\n  {name}  {}", d.serial)
    };
    devices.iter().map(line).collect()
}

/// A complete command that can be copied.
fn choose_device(device: &Device, project: Option<&str>) -> String {
    let project = project.map_or_else(String::new, |p| format!(" --project {}", quoted(p)));
    format!(
        "`flutterlink run{project} --device {}`, or the same with another serial from above",
        quoted(&device.serial)
    )
}

fn quoted(text: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_.:/\\".contains(c);
    if text.chars().all(plain) {
        text.to_owned()
    } else {
        format!("\"{text}\"")
    }
}

/// Next steps for the codes Android gives most often when it rejects an install.
fn install_hint(code: &str) -> Option<&'static str> {
    match code {
        "INSTALL_FAILED_INSUFFICIENT_STORAGE" => Some("free some space on the phone"),
        "INSTALL_FAILED_UPDATE_INCOMPATIBLE" => {
            Some("uninstall the existing app first; this deletes its data")
        }
        "INSTALL_FAILED_USER_RESTRICTED" => {
            Some("allow installs over USB in Developer options and accept the prompt on the phone")
        }
        "INSTALL_FAILED_VERSION_DOWNGRADE" => {
            Some("uninstall the newer version, or raise the version in `pubspec.yaml`")
        }
        _ => None,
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

pub(crate) fn adb_hint(error: &AdbError) -> Option<&'static str> {
    match error {
        AdbError::NotFound => Some(INSTALL_ADB),
        AdbError::ConfiguredPathMissing(_) => Some(FIX_SETTINGS),
        AdbError::PairingFailed(_) => Some(
            "check the code and address, and keep the pairing screen open; the code and port change each time it is opened",
        ),
        AdbError::ConnectFailed { .. } => Some(
            "check that wireless debugging is on, both devices share a network, and the address is the one on the main Wireless debugging screen; a new device must be paired first",
        ),
        AdbError::PortTaken { .. } => {
            Some("stop the tool that uses it, or remove it with `adb reverse --remove tcp:<port>`")
        }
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

#[cfg(test)]
mod tests {
    use flutterlink_adb::DeviceState;
    use flutterlink_devices::Connection;

    use super::*;

    #[test]
    fn install_failures_have_their_own_hint() {
        let hint = |code: Option<&str>| {
            Error::Run(RunError::LaunchFailed {
                install_failure: code.map(Into::into),
            })
            .hint()
            .unwrap()
        };
        let general = "see the messages above; `flutterlink doctor` checks your tools";
        for (code, expected) in [
            (
                "INSTALL_FAILED_INSUFFICIENT_STORAGE",
                "free some space on the phone",
            ),
            (
                "INSTALL_FAILED_UPDATE_INCOMPATIBLE",
                "uninstall the existing app first; this deletes its data",
            ),
            (
                "INSTALL_FAILED_USER_RESTRICTED",
                "allow installs over USB in Developer options and accept the prompt on the phone",
            ),
            (
                "INSTALL_FAILED_VERSION_DOWNGRADE",
                "uninstall the newer version, or raise the version in `pubspec.yaml`",
            ),
            ("INSTALL_FAILED_NO_MATCHING_ABIS", general),
        ] {
            assert_eq!(hint(Some(code)), expected);
        }
        assert_eq!(hint(None), general);
    }

    #[test]
    fn several_devices_hint_is_a_complete_command() {
        let device = |serial: &str| Device {
            serial: serial.into(),
            other_serials: Vec::new(),
            state: DeviceState::Online,
            connection: Connection::Wifi,
            manufacturer: None,
            model: Some("Pixel 7".into()),
            android_version: None,
            api_level: None,
        };
        let error = |project: Option<&str>| Error::SeveralDevices {
            devices: vec![device("10.0.0.2:4001"), device("USB1")],
            project: project.map(Into::into),
            more_options: false,
        };
        let text = error(None).to_string();
        assert!(text.contains("Pixel 7  10.0.0.2:4001") && text.contains("USB1"));
        for (project, command) in [
            (None, "`flutterlink run --device 10.0.0.2:4001`"),
            (
                Some("shop"),
                "`flutterlink run --project shop --device 10.0.0.2:4001`",
            ),
            (
                Some("C:\\my app"),
                "`flutterlink run --project \"C:\\my app\" --device 10.0.0.2:4001`",
            ),
        ] {
            let hint = error(project).hint().unwrap();
            assert!(hint.starts_with(command), "{hint}");
        }
    }
}
