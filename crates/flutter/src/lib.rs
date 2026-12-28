//! Locates the Flutter SDK, and runs and controls apps.

pub mod control;
mod machine;
mod options;
mod run;

pub use machine::Action;
pub use options::{FlutterOption, InvalidOption};
pub use run::{ActionResult, Request, RunEnd, RunError, RunEvent, RunSession};

use std::fs;
use std::path::{Path, PathBuf};

use flutterlink_config::Settings;
use flutterlink_process::{EnvLookup, ToolSource, find_on_path};
use serde::{Deserialize, Serialize};

const FLUTTER: &str = if cfg!(windows) {
    "flutter.bat"
} else {
    "flutter"
};

#[derive(Debug, thiserror::Error)]
pub enum FlutterError {
    #[error("the Flutter SDK was not found")]
    NotFound,
    #[error("the configured Flutter SDK path is not a Flutter SDK: {}", .0.display())]
    ConfiguredPathInvalid(PathBuf),
}

#[derive(Debug, Clone, Serialize)]
pub struct FlutterSdk {
    pub root: PathBuf,
    pub source: ToolSource,
    /// Unknown until Flutter has been run once after installation.
    pub version: Option<String>,
    pub channel: Option<String>,
}

impl FlutterSdk {
    /// Finds the SDK: settings, `FLUTTER_ROOT`, `PATH`, then standard locations.
    ///
    /// The version is read from the SDK's own files. Running `flutter --version`
    /// takes seconds and may start an update.
    pub fn locate(settings: &Settings, env: EnvLookup) -> Result<Self, FlutterError> {
        if let Some(root) = &settings.flutter_sdk {
            return if is_sdk(root) {
                Ok(Self::read(root.clone(), ToolSource::Settings))
            } else {
                Err(FlutterError::ConfiguredPathInvalid(root.clone()))
            };
        }
        let environment = env("FLUTTER_ROOT")
            .map(|root| (root.into(), ToolSource::Environment("FLUTTER_ROOT".into())));
        let path = find_on_path(FLUTTER, env)
            .and_then(|file| sdk_root_of(&file))
            .map(|root| (root, ToolSource::Path));
        let standard = standard_roots(env)
            .into_iter()
            .map(|root| (root, ToolSource::StandardLocation));

        environment
            .into_iter()
            .chain(path)
            .chain(standard)
            .find(|(root, _)| is_sdk(root))
            .map(|(root, source)| Self::read(root, source))
            .ok_or(FlutterError::NotFound)
    }

    /// The `flutter` launcher.
    pub fn program(&self) -> PathBuf {
        self.root.join("bin").join(FLUTTER)
    }

    fn read(root: PathBuf, source: ToolSource) -> Self {
        #[derive(Default, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        struct VersionFile {
            framework_version: Option<String>,
            channel: Option<String>,
        }
        let info: VersionFile = fs::read(root.join("bin/cache/flutter.version.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let version = info.framework_version.or_else(|| {
            let text = fs::read_to_string(root.join("version")).ok()?;
            Some(text.trim().to_owned()).filter(|v| !v.is_empty())
        });
        Self {
            root,
            source,
            version,
            channel: info.channel,
        }
    }
}

fn is_sdk(root: &Path) -> bool {
    root.join("bin").join(FLUTTER).is_file() && root.join("packages/flutter_tools").is_dir()
}

fn sdk_root_of(flutter: &Path) -> Option<PathBuf> {
    // Linux installs often symlink `flutter` into a bin directory. Windows is
    // left alone because canonical paths there gain a `\\?\` prefix.
    let real = if cfg!(windows) {
        flutter.to_path_buf()
    } else {
        flutter.canonicalize().ok()?
    };
    Some(real.parent()?.parent()?.to_path_buf())
}

fn standard_roots(env: EnvLookup) -> Vec<PathBuf> {
    let (home, relative, fixed): (_, &[&str], &[&str]) = if cfg!(windows) {
        (
            env("USERPROFILE"),
            &["develop\\flutter", "flutter"],
            &["C:\\src\\flutter", "C:\\flutter"],
        )
    } else {
        (
            env("HOME"),
            &["develop/flutter", "flutter", "snap/flutter/common/flutter"],
            &["/opt/flutter"],
        )
    };
    let home = home.map(PathBuf::from);
    relative
        .iter()
        .filter_map(|rest| Some(home.as_ref()?.join(rest)))
        .chain(fixed.iter().map(PathBuf::from))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_sdk(root: &Path) {
        fs::create_dir_all(root.join("bin/cache")).unwrap();
        fs::create_dir_all(root.join("packages/flutter_tools")).unwrap();
        fs::write(root.join("bin").join(FLUTTER), "").unwrap();
    }

    #[test]
    fn finds_sdk_on_path_and_reads_version() {
        let dir = tempfile::tempdir().unwrap();
        fake_sdk(dir.path());
        fs::write(
            dir.path().join("bin/cache/flutter.version.json"),
            r#"{"frameworkVersion":"3.32.7","channel":"stable","dartSdkVersion":"3.8.1"}"#,
        )
        .unwrap();
        let env = |name: &str| (name == "PATH").then(|| dir.path().join("bin").into_os_string());

        let sdk = FlutterSdk::locate(&Settings::default(), &env).unwrap();
        assert_eq!(sdk.source, ToolSource::Path);
        assert_eq!(sdk.version.as_deref(), Some("3.32.7"));
        assert_eq!(sdk.channel.as_deref(), Some("stable"));
    }

    #[test]
    fn uses_plain_version_file_as_fallback() {
        let dir = tempfile::tempdir().unwrap();
        fake_sdk(dir.path());
        fs::write(dir.path().join("version"), "3.10.0\n").unwrap();
        let env = |name: &str| (name == "FLUTTER_ROOT").then(|| dir.path().into());
        let sdk = FlutterSdk::locate(&Settings::default(), &env).unwrap();
        assert_eq!(sdk.version.as_deref(), Some("3.10.0"));
    }

    #[test]
    fn rejects_configured_directory_that_is_not_an_sdk() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            flutter_sdk: Some(dir.path().into()),
            ..Settings::default()
        };
        assert!(matches!(
            FlutterSdk::locate(&settings, &|_| None),
            Err(FlutterError::ConfiguredPathInvalid(_))
        ));
    }
}
