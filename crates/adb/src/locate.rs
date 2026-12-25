use std::path::{Path, PathBuf};

use flutterlink_config::Settings;
use flutterlink_process::{EnvLookup, Located, ToolSource, find_on_path};

use crate::AdbError;

const ADB: &str = if cfg!(windows) { "adb.exe" } else { "adb" };

/// Finds `adb`: settings, then environment, then `PATH`, then standard locations.
///
/// A configured path that does not exist is an error rather than a fallback, so
/// a typo in settings is noticed.
pub fn locate(settings: &Settings, env: EnvLookup) -> Result<Located, AdbError> {
    let configured = settings
        .adb
        .clone()
        .or_else(|| settings.android_sdk.as_deref().map(adb_in));
    if let Some(path) = configured {
        return if path.is_file() {
            Ok(Located {
                path,
                source: ToolSource::Settings,
            })
        } else {
            Err(AdbError::ConfiguredPathMissing(path))
        };
    }

    let from_sdk = |(sdk, source): (PathBuf, ToolSource)| Located {
        path: adb_in(&sdk),
        source,
    };
    environment_sdks(env)
        .map(from_sdk)
        .find(|found| found.path.is_file())
        .or_else(|| {
            find_on_path(ADB, env).map(|path| Located {
                path,
                source: ToolSource::Path,
            })
        })
        .or_else(|| {
            standard_sdks(env)
                .into_iter()
                .map(|sdk| from_sdk((sdk, ToolSource::StandardLocation)))
                .find(|found| found.path.is_file())
        })
        .ok_or(AdbError::NotFound)
}

/// Finds the Android SDK directory, if there is one.
pub fn find_android_sdk(settings: &Settings, env: EnvLookup) -> Option<Located> {
    let configured = settings
        .android_sdk
        .clone()
        .map(|path| (path, ToolSource::Settings));
    let standard = standard_sdks(env)
        .into_iter()
        .map(|path| (path, ToolSource::StandardLocation));
    configured
        .into_iter()
        .chain(environment_sdks(env))
        .chain(standard)
        .find(|(path, _)| path.is_dir())
        .map(|(path, source)| Located { path, source })
}

fn adb_in(sdk: &Path) -> PathBuf {
    sdk.join("platform-tools").join(ADB)
}

fn environment_sdks(env: EnvLookup) -> impl Iterator<Item = (PathBuf, ToolSource)> {
    ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(move |name| Some((env(name)?.into(), ToolSource::Environment(name.to_owned()))))
}

fn standard_sdks(env: EnvLookup) -> Vec<PathBuf> {
    let under = |name: &str, rest: &str| env(name).map(|dir| PathBuf::from(dir).join(rest));
    if cfg!(windows) {
        under("LOCALAPPDATA", "Android\\Sdk").into_iter().collect()
    } else if cfg!(target_os = "macos") {
        under("HOME", "Library/Android/sdk").into_iter().collect()
    } else {
        under("HOME", "Android/Sdk")
            .into_iter()
            .chain([PathBuf::from("/usr/lib/android-sdk")])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fake_sdk(dir: &Path) -> PathBuf {
        let adb = adb_in(dir);
        fs::create_dir_all(adb.parent().unwrap()).unwrap();
        fs::write(&adb, "").unwrap();
        adb
    }

    #[test]
    fn environment_wins_over_path() {
        let root = tempfile::tempdir().unwrap();
        let env_adb = fake_sdk(&root.path().join("env"));
        let path_adb = fake_sdk(&root.path().join("path"));
        let env = |name: &str| match name {
            "ANDROID_HOME" => Some(root.path().join("env").into_os_string()),
            "PATH" => Some(path_adb.parent().unwrap().as_os_str().to_owned()),
            _ => None,
        };

        let found = locate(&Settings::default(), &env).unwrap();
        assert_eq!(found.path, env_adb);
        assert_eq!(found.source, ToolSource::Environment("ANDROID_HOME".into()));
    }

    #[test]
    fn bad_configured_path_does_not_fall_back() {
        let root = tempfile::tempdir().unwrap();
        fake_sdk(root.path());
        let env = |name: &str| (name == "ANDROID_HOME").then(|| root.path().into());
        let settings = Settings {
            adb: Some(root.path().join("missing")),
            ..Settings::default()
        };
        assert!(matches!(
            locate(&settings, &env),
            Err(AdbError::ConfiguredPathMissing(_))
        ));
    }
}
