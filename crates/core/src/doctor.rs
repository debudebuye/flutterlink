use flutterlink_adb::{Adb, DeviceState, find_android_sdk};
use flutterlink_config::{Settings, Store};
use flutterlink_flutter::{FlutterError, FlutterSdk};
use flutterlink_process::system_env;
use serde::Serialize;

pub(crate) const INSTALL_ADB: &str = "install \"Android SDK Platform-Tools\" from Android Studio's SDK Manager, or from https://developer.android.com/tools/releases/platform-tools";
pub(crate) const FIX_SETTINGS: &str = "correct or remove that path in FlutterLink's settings.json";
pub(crate) const INSTALL_FLUTTER: &str =
    "install Flutter from https://docs.flutter.dev/get-started/install";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
    pub hint: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    pub fn has_errors(&self) -> bool {
        self.checks.iter().any(|c| c.status == Status::Error)
    }
}

impl Check {
    fn new(
        name: &'static str,
        status: Status,
        detail: impl Into<String>,
        hint: Option<&'static str>,
    ) -> Self {
        Self {
            name,
            status,
            detail: detail.into(),
            hint,
        }
    }
}

pub(crate) async fn run(settings: &Settings, store: &Store) -> Report {
    let mut checks = vec![flutter(settings), android_sdk(settings)];
    checks.extend(adb_and_devices(settings).await);
    checks.push(Check::new(
        "Settings",
        Status::Ok,
        store.settings_path().display().to_string(),
        None,
    ));
    Report { checks }
}

fn flutter(settings: &Settings) -> Check {
    match FlutterSdk::locate(settings, &system_env) {
        Ok(sdk) => {
            let place = format!("{} (from {})", sdk.root.display(), sdk.source);
            match (sdk.version, sdk.channel) {
                (Some(version), Some(channel)) => Check::new(
                    "Flutter",
                    Status::Ok,
                    format!("{version} {channel}, {place}"),
                    None,
                ),
                (Some(version), None) => {
                    Check::new("Flutter", Status::Ok, format!("{version}, {place}"), None)
                }
                (None, _) => Check::new(
                    "Flutter",
                    Status::Warning,
                    format!("version unknown, {place}"),
                    Some("run `flutter --version` once to finish setting up the SDK"),
                ),
            }
        }
        Err(error) => {
            let hint = match error {
                FlutterError::NotFound => INSTALL_FLUTTER,
                FlutterError::ConfiguredPathInvalid(_) => FIX_SETTINGS,
            };
            Check::new("Flutter", Status::Error, error.to_string(), Some(hint))
        }
    }
}

fn android_sdk(settings: &Settings) -> Check {
    match find_android_sdk(settings, &system_env) {
        Some(sdk) => Check::new(
            "Android SDK",
            Status::Ok,
            format!("{} (from {})", sdk.path.display(), sdk.source),
            None,
        ),
        None => Check::new(
            "Android SDK",
            Status::Warning,
            "not found; it is needed to build Android apps",
            Some("install Android Studio, or set ANDROID_HOME"),
        ),
    }
}

async fn adb_and_devices(settings: &Settings) -> Vec<Check> {
    let error = |detail: String, hint| vec![Check::new("ADB", Status::Error, detail, hint)];

    let located = match flutterlink_adb::locate(settings, &system_env) {
        Ok(located) => located,
        Err(e) => {
            let e = crate::Error::from(e);
            return error(e.to_string(), e.hint());
        }
    };
    let adb = Adb::new(&located.path);
    let version = match adb.version().await {
        Ok(version) => version,
        Err(e) => return error(e.to_string(), Some(INSTALL_ADB)),
    };
    let place = format!("{} (from {})", located.path.display(), located.source);
    vec![
        Check::new("ADB", Status::Ok, format!("{version}, {place}"), None),
        devices(&adb).await,
    ]
}

async fn devices(adb: &Adb) -> Check {
    match adb.devices().await {
        Err(e) => Check::new("Devices", Status::Error, e.to_string(), None),
        Ok(found) => {
            let ready = found
                .iter()
                .filter(|d| d.state == DeviceState::Online)
                .count();
            let detail = format!("{ready} ready, {} not ready", found.len() - ready);
            if found.is_empty() {
                Check::new(
                    "Devices",
                    Status::Warning,
                    "none connected",
                    Some("connect a device with USB debugging or wireless debugging enabled"),
                )
            } else if ready < found.len() {
                Check::new(
                    "Devices",
                    Status::Warning,
                    detail,
                    Some("run `flutterlink devices` for details"),
                )
            } else {
                Check::new("Devices", Status::Ok, detail, None)
            }
        }
    }
}
