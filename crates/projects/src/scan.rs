use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::inspect;

const MAX_DEPTH: usize = 8;

/// Folders that never hold a user's own app but can be huge.
const SKIPPED: [&str; 10] = [
    "appdata",
    "application data",
    "build",
    "local settings",
    "node_modules",
    "pods",
    "target",
    "vendor",
    "venv",
    "__pycache__",
];

/// Standard folders directly under the user folder. Deeper down, these are
/// ordinary names that an app may have.
const SKIPPED_AT_TOP: [&str; 7] = [
    "go", "library", "movies", "music", "pictures", "snap", "videos",
];

#[derive(Debug, Default)]
pub(crate) struct Found {
    pub apps: Vec<PathBuf>,
    /// False when the time limit was reached first.
    pub complete: bool,
}

/// Searches `root` for Flutter apps, nearest folders first. Links are not
/// followed, so loops and other drives are never entered.
pub(crate) fn scan(root: &Path, limit: Duration) -> Found {
    let started = Instant::now();
    let mut found = Found::default();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
    while let Some((dir, depth)) = queue.pop_front() {
        if started.elapsed() > limit {
            return found;
        }
        if inspect(&dir).is_ok() {
            found.apps.push(dir);
            continue;
        }
        if depth == MAX_DEPTH || is_flutter_sdk(&dir) {
            continue;
        }
        // Unreadable folders are skipped, not fatal.
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_dir && !is_skipped(&entry.file_name().to_string_lossy(), depth == 0) {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }
    found.complete = true;
    found
}

fn is_skipped(name: &str, at_top: bool) -> bool {
    let lower = name.to_lowercase();
    name.starts_with(['.', '$'])
        || SKIPPED.contains(&lower.as_str())
        || (at_top && SKIPPED_AT_TOP.contains(&lower.as_str()))
}

fn is_flutter_sdk(dir: &Path) -> bool {
    dir.join("packages/flutter_tools").is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::make_app;

    #[test]
    fn finds_apps_and_skips_sdk_and_generated_folders() {
        let root = tempfile::tempdir().unwrap();
        let at = |path: &str| root.path().join(path);
        make_app(&at("one"), "one");
        make_app(&at("work/client/two"), "two");
        make_app(&at("one/example"), "nested");
        make_app(&at("work/node_modules/x"), "no");
        make_app(&at(".hidden/x"), "no");
        fs::create_dir_all(at("sdk/packages/flutter_tools")).unwrap();
        make_app(&at("sdk/examples/hello"), "no");

        let found = scan(root.path(), Duration::from_secs(30));
        assert!(found.complete);
        assert_eq!(found.apps, [at("one"), at("work/client/two")]);
    }

    #[test]
    fn media_folder_names_are_skipped_only_at_the_top() {
        let root = tempfile::tempdir().unwrap();
        let at = |path: &str| root.path().join(path);
        for name in SKIPPED_AT_TOP {
            make_app(&at(name).join("x"), "no");
            make_app(&at("work").join(name), "yes");
        }

        let mut apps = scan(root.path(), Duration::from_secs(30)).apps;
        apps.sort();
        assert_eq!(apps, SKIPPED_AT_TOP.map(|name| at("work").join(name)));
    }

    #[test]
    fn reports_when_time_runs_out() {
        let root = tempfile::tempdir().unwrap();
        assert!(!scan(root.path(), Duration::ZERO).complete);
    }
}
