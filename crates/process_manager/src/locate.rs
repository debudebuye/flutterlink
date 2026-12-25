use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use serde::Serialize;

/// Reads an environment variable. Injected so lookups can be tested.
pub type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// The real process environment. Empty variables count as unset.
pub fn system_env(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// Which rule found a tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    Settings,
    Environment(String),
    Path,
    StandardLocation,
}

impl fmt::Display for ToolSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings => f.write_str("FlutterLink settings"),
            Self::Environment(name) => f.write_str(name),
            Self::Path => f.write_str("PATH"),
            Self::StandardLocation => f.write_str("standard location"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Located {
    pub path: PathBuf,
    pub source: ToolSource,
}

/// Finds a file on `PATH`. Relative entries are skipped, so a program planted in
/// the current directory is never picked up.
pub fn find_on_path(file_name: &str, env: EnvLookup) -> Option<PathBuf> {
    std::env::split_paths(&env("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(file_name))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_files_in_absolute_entries_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("tool"), "").unwrap();
        let path = std::env::join_paths([PathBuf::from("."), dir.path().into()]).unwrap();
        let env = |name: &str| (name == "PATH").then(|| path.clone());

        assert_eq!(find_on_path("tool", &env), Some(dir.path().join("tool")));
        // Exists relative to the crate directory, where tests run.
        assert_eq!(find_on_path("Cargo.toml", &env), None);
    }
}
