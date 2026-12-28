//! Replaces the running program with the latest release from GitHub.
//!
//! Goes online only when called, and for one look a day at the latest version unless
//! the user turned that off. Downloads use the system's own `curl` and `tar`,
//! so no network or archive code has to be part of FlutterLink.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{env, fs, io};

use flutterlink_config::{Store, UpdateCheck};
use flutterlink_process::{CommandSpec, ProcessError, system_env};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::notes::{self, Notes, parse_version};

const RELEASES: &str = "https://github.com/debudebuye/flutterlink/releases";
const SOURCE: &str = "https://raw.githubusercontent.com/debudebuye/flutterlink";
const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;
const INSTALLED: &str = env!("CARGO_PKG_VERSION");
const PROGRAM: &str = if cfg!(windows) {
    "flutterlink.exe"
} else {
    "flutterlink"
};

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("`{0}` was not found on this computer")]
    ToolMissing(&'static str),
    #[error("could not reach GitHub: {0}")]
    Download(String),
    #[error("GitHub did not name a latest version")]
    NoRelease,
    #[error("there is no download for this system")]
    Unsupported,
    #[error("the download is damaged: its checksum does not match")]
    Checksum,
    #[error("the downloaded program does not work here: {0}")]
    Broken(String),
    #[error("could not replace {}: {source}", path.display())]
    Replace { path: PathBuf, source: io::Error },
    #[error("could not prepare the update: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Process(#[from] ProcessError),
}

/// The program that is running now.
#[derive(Debug, Serialize)]
pub struct Installed {
    pub version: &'static str,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Serialize)]
pub struct Update {
    pub installed: &'static str,
    pub latest: String,
    /// A newer version than the installed one exists.
    pub available: bool,
    /// The program on disk is now the latest version.
    pub updated: bool,
    /// One sentence about the latest version.
    pub summary: Option<String>,
    /// What changed since the installed version, newest first.
    pub changes: Vec<String>,
}

pub fn installed() -> Installed {
    Installed {
        version: INSTALLED,
        path: env::current_exe().ok(),
    }
}

/// Asks GitHub for the latest version without changing anything.
pub async fn check_update() -> Result<Update, UpdateError> {
    // The "latest" page redirects to the release, which avoids the limited API.
    let latest = format!("{RELEASES}/latest");
    let answer = curl(["--head", "--write-out", "\n%{redirect_url}", &latest], 30).await?;
    let latest = answer
        .lines()
        .last()
        .and_then(|url| url.rsplit_once("/tag/v"))
        .map(|(_, version)| version.trim().to_owned())
        .ok_or(UpdateError::NoRelease)?;
    let installed = parse_version(INSTALLED).expect("our own version is valid");
    let newest = parse_version(&latest).ok_or(UpdateError::NoRelease)?;
    let available = newest > installed;
    let mut notes = Notes::default();
    if available {
        let changelog = format!("{SOURCE}/v{latest}/CHANGELOG.md");
        // Nice to have: an update must not fail because of it.
        if let Ok(text) = curl(["--max-filesize", "1000000", &changelog], 10).await {
            notes = notes::since(&text, installed, newest);
        }
    }
    Ok(Update {
        installed: INSTALLED,
        latest,
        available,
        updated: false,
        summary: notes.summary,
        changes: notes.changes,
    })
}

/// Checks for a new version unless that was done in the last day.
pub(crate) async fn notice(store: &Store) -> Option<Update> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    if !is_due(&store.load_update_check().unwrap_or_default(), now) {
        return None;
    }
    // Saved first: without a connection, not every command should have to wait.
    store
        .save_update_check(&UpdateCheck { next: now + HOUR })
        .ok()?;
    let update = check_update().await.ok()?;
    store
        .save_update_check(&UpdateCheck { next: now + DAY })
        .ok()?;
    update.available.then_some(update)
}

fn is_due(check: &UpdateCheck, now: u64) -> bool {
    // A time further away than a day means that the clock was wrong.
    now >= check.next || check.next > now + DAY
}

/// Installs the version that [`check_update`] found.
///
/// The current program stays in place unless the new one is intact and runs.
pub async fn install_update(mut update: Update) -> Result<Update, UpdateError> {
    let name = asset().ok_or(UpdateError::Unsupported)?;
    let program = env::current_exe()?;
    // Follow links, so a link in a bin folder keeps working. Windows is left
    // alone because canonical paths there gain a `\\?\` prefix.
    let program = if cfg!(windows) {
        program
    } else {
        program.canonicalize()?
    };

    let dir = tempfile::tempdir()?;
    let from = format!("{RELEASES}/download/v{}", update.latest);
    let sums = download(&format!("{from}/SHA256SUMS.txt"), dir.path(), "sums").await?;
    let archive = download(&format!("{from}/{name}"), dir.path(), name).await?;
    if !checksum_matches(&fs::read(archive)?, &fs::read_to_string(sums)?, name) {
        return Err(UpdateError::Checksum);
    }

    // Relative names, because some versions of tar read `C:` as a remote host.
    let unpacked = CommandSpec::new(tool("tar")?)
        .args(["-xf", name])
        .current_dir(dir.path())
        .timeout(Duration::from_secs(60))
        .run()
        .await?;
    if !unpacked.success {
        return Err(UpdateError::Broken(unpacked.stderr.trim().to_owned()));
    }
    let folder = name.split('.').next().unwrap_or(name);
    let new = dir.path().join(folder).join(PROGRAM);
    let reported = CommandSpec::new(&new).args(["--version"]).run().await?;
    if reported.stdout.trim() != format!("flutterlink {}", update.latest) {
        return Err(UpdateError::Broken("it reports another version".into()));
    }

    replace(&program, &new).map_err(|source| UpdateError::Replace {
        path: program,
        source,
    })?;
    update.updated = true;
    Ok(update)
}

/// The release file for this system.
fn asset() -> Option<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Some("flutterlink-windows-x64.zip"),
        ("linux", "x86_64") => Some("flutterlink-linux-x64.tar.gz"),
        ("macos", _) => Some("flutterlink-macos.tar.gz"),
        _ => None,
    }
}

fn checksum_matches(archive: &[u8], sums: &str, name: &str) -> bool {
    let actual: String = Sha256::digest(archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    sums.lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .any(|(sum, file)| {
            file.trim_start().trim_start_matches('*') == name && sum.eq_ignore_ascii_case(&actual)
        })
}

/// Puts `new` in the place of `program`, which may be running.
fn replace(program: &Path, new: &Path) -> io::Result<()> {
    // Copied next to the program first, so the last step is a plain rename.
    let staged = program.with_extension("new");
    let result = fs::copy(new, &staged).and_then(|_| swap(program, &staged));
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

#[cfg(unix)]
fn swap(program: &Path, staged: &Path) -> io::Result<()> {
    fs::rename(staged, program)
}

/// Windows does not overwrite a running program but lets it be renamed. The old
/// one cannot be deleted while it runs, so the next update replaces it.
#[cfg(windows)]
fn swap(program: &Path, staged: &Path) -> io::Result<()> {
    let old = program.with_extension("old.exe");
    fs::rename(program, &old)?;
    fs::rename(staged, program).inspect_err(|_| {
        let _ = fs::rename(&old, program);
    })
}

async fn download(url: &str, dir: &Path, name: &str) -> Result<PathBuf, UpdateError> {
    let path = dir.join(name);
    let mut args = ["--location", "--proto-redir", "=https", "--output"]
        .map(Into::into)
        .to_vec();
    args.extend([path.clone().into_os_string(), url.into()]);
    curl(args, 300).await?;
    Ok(path)
}

async fn curl<I, S>(args: I, seconds: u64) -> Result<String, UpdateError>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    let output = CommandSpec::new(tool("curl")?)
        .args(["--fail", "--silent", "--show-error", "--proto", "=https"])
        .args(["--connect-timeout", "15"])
        .args(args)
        .timeout(Duration::from_secs(seconds))
        .run()
        .await?;
    if output.success {
        Ok(output.stdout)
    } else {
        Err(UpdateError::Download(output.stderr.trim().to_owned()))
    }
}

/// Finds a program that comes with the system.
fn tool(name: &'static str) -> Result<PathBuf, UpdateError> {
    let found = if cfg!(windows) {
        // Not from PATH: Git's tar, for example, cannot open zip files.
        system_env("SystemRoot")
            .map(|root| PathBuf::from(root).join(format!("System32\\{name}.exe")))
            .filter(|path| path.is_file())
    } else {
        flutterlink_process::find_on_path(name, &system_env)
    };
    found.ok_or(UpdateError::ToolMissing(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_for_updates_once_a_day() {
        let now = 1_800_000_000;
        assert!(is_due(&UpdateCheck::default(), now));
        assert!(!is_due(&UpdateCheck { next: now + 1 }, now));
        assert!(!is_due(&UpdateCheck { next: now + DAY }, now));
        assert!(is_due(&UpdateCheck { next: now }, now));
        assert!(is_due(
            &UpdateCheck {
                next: now + 2 * DAY
            },
            now
        ));
    }

    #[tokio::test]
    async fn an_early_notice_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap();
        let check = UpdateCheck {
            next: now.as_secs() + HOUR,
        };
        store.save_update_check(&check).unwrap();
        assert!(notice(&store).await.is_none());
        assert_eq!(store.load_update_check().unwrap(), check);
    }

    #[test]
    fn only_the_right_file_with_the_right_checksum_is_accepted() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let sums = format!("{}  other.zip\n{abc}  app.zip\n", "0".repeat(64));
        assert!(checksum_matches(b"abc", &sums, "app.zip"));
        assert!(!checksum_matches(b"abd", &sums, "app.zip"));
        assert!(!checksum_matches(b"abc", &sums, "other.zip"));
        assert!(!checksum_matches(b"abc", "", "app.zip"));
    }

    #[test]
    fn replacing_works_twice_and_a_failure_keeps_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(PROGRAM);
        let new = dir.path().join("download");
        fs::write(&program, "one").unwrap();
        for version in ["two", "three"] {
            fs::write(&new, version).unwrap();
            replace(&program, &new).unwrap();
            assert_eq!(fs::read_to_string(&program).unwrap(), version);
        }

        assert!(replace(&program, &dir.path().join("missing")).is_err());
        assert_eq!(fs::read_to_string(&program).unwrap(), "three");
        assert!(!program.with_extension("new").exists());
    }
}
