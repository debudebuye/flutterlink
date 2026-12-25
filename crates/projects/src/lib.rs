//! Finds, validates and remembers Flutter projects.

mod pubspec;
mod scan;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use flutterlink_config::{ConfigError, SavedProjects, Store};
use serde::Serialize;

const SCAN_LIMIT: Duration = Duration::from_secs(45);

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{} has no pubspec.yaml", .0.display())]
    NoPubspec(PathBuf),
    #[error("{} is not a Flutter app: {reason}", path.display())]
    NotAnApp { path: PathBuf, reason: &'static str },
    #[error("could not read {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("no project is selected")]
    NoneSelected,
    #[error("no known project matches `{0}`")]
    Unknown(String),
    #[error("more than one project is called `{name}`:\n{}", list_paths(paths))]
    Ambiguous { name: String, paths: Vec<PathBuf> },
    #[error(transparent)]
    Config(#[from] ConfigError),
}

fn list_paths(paths: &[PathBuf]) -> String {
    let lines: Vec<_> = paths.iter().map(|p| format!("  {}", p.display())).collect();
    lines.join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    pub name: String,
    pub path: PathBuf,
    pub version: Option<String>,
    /// When the project was last edited, in seconds since 1970.
    pub modified: Option<u64>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectList {
    pub projects: Vec<Project>,
    /// False when a scan ran out of time and may have missed some.
    pub complete: bool,
}

/// Reads a project folder. Only apps that can be run are accepted.
pub fn inspect(path: &Path) -> Result<Project, ProjectError> {
    let file = path.join("pubspec.yaml");
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Err(ProjectError::NoPubspec(path.to_path_buf()));
        }
        Err(source) => return Err(ProjectError::Io { path: file, source }),
    };
    let not_an_app = |reason| ProjectError::NotAnApp {
        path: path.to_path_buf(),
        reason,
    };
    let pubspec = pubspec::parse(&text);
    if !pubspec.uses_flutter {
        return Err(not_an_app("pubspec.yaml does not depend on flutter"));
    }
    let main = path.join("lib/main.dart");
    if !main.is_file() {
        return Err(not_an_app("lib/main.dart is missing"));
    }
    let name = pubspec
        .name
        .ok_or_else(|| not_an_app("pubspec.yaml has no name"))?;

    let modified = [file, main, path.join("lib")]
        .iter()
        .filter_map(|p| fs::metadata(p).ok()?.modified().ok())
        .max()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|age| age.as_secs());
    Ok(Project {
        name,
        path: path.to_path_buf(),
        version: pubspec.version,
        modified,
        active: false,
    })
}

/// Lists known projects, most recently edited first. Searches `root` the first
/// time, or when `rescan` is set. Folders that no longer hold an app are left out.
pub fn list(store: &Store, root: &Path, rescan: bool) -> Result<ProjectList, ProjectError> {
    let mut saved = store.load_projects()?;
    let mut complete = true;
    if rescan || !saved.scanned {
        let found = scan::scan(root, SCAN_LIMIT);
        complete = found.complete;
        for path in found.apps {
            insert(&mut saved, path);
        }
        saved.scanned = true;
        store.save_projects(&saved)?;
    }
    Ok(ProjectList {
        projects: known(&saved),
        complete,
    })
}

/// Validates and remembers one project folder.
pub fn add(store: &Store, path: &Path) -> Result<Project, ProjectError> {
    let path = absolute(path)?;
    let project = inspect(&path)?;
    let mut saved = store.load_projects()?;
    insert(&mut saved, path);
    store.save_projects(&saved)?;
    Ok(project)
}

/// Finds the project to run: `wanted` by name or folder, else the app in the current
/// folder, else the active project.
pub fn resolve(store: &Store, wanted: Option<&str>) -> Result<Project, ProjectError> {
    if let Some(wanted) = wanted {
        return find(&known(&store.load_projects()?), wanted);
    }
    let current = std::env::current_dir().ok();
    if let Some(project) = current.and_then(|dir| inspect(&dir).ok()) {
        return Ok(project);
    }
    known(&store.load_projects()?)
        .into_iter()
        .find(|project| project.active)
        .ok_or(ProjectError::NoneSelected)
}

fn find(known: &[Project], wanted: &str) -> Result<Project, ProjectError> {
    let matches: Vec<&Project> = known
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(wanted))
        .collect();
    match matches[..] {
        [project] => Ok(project.clone()),
        [] if Path::new(wanted).is_dir() => inspect(&absolute(Path::new(wanted))?),
        [] => Err(ProjectError::Unknown(wanted.to_owned())),
        _ => Err(ProjectError::Ambiguous {
            name: wanted.to_owned(),
            paths: matches.into_iter().map(|p| p.path.clone()).collect(),
        }),
    }
}

fn absolute(path: &Path) -> Result<PathBuf, ProjectError> {
    std::path::absolute(path).map_err(|source| ProjectError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Makes a project active. `wanted` is a known project's name or a folder.
pub fn select(store: &Store, wanted: &str) -> Result<Project, ProjectError> {
    let mut saved = store.load_projects()?;
    let mut project = find(&known(&saved), wanted)?;
    insert(&mut saved, project.path.clone());
    saved.active = Some(project.path.clone());
    store.save_projects(&saved)?;
    project.active = true;
    Ok(project)
}

fn known(saved: &SavedProjects) -> Vec<Project> {
    let mut projects: Vec<Project> = saved
        .paths
        .iter()
        .filter_map(|path| inspect(path).ok())
        .map(|mut project| {
            project.active = saved
                .active
                .as_ref()
                .is_some_and(|active| same_path(active, &project.path));
            project
        })
        .collect();
    projects.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
    projects
}

fn insert(saved: &mut SavedProjects, path: PathBuf) {
    if !saved.paths.iter().any(|known| same_path(known, &path)) {
        saved.paths.push(path);
    }
}

/// Windows paths differ only by case for the same folder. Comparing components
/// also ignores a trailing separator.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(a) == lower(b)
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn make_app(dir: &Path, name: &str) {
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::write(dir.join("lib/main.dart"), "void main() {}").unwrap();
        fs::write(
            dir.join("pubspec.yaml"),
            format!("name: {name}\nversion: 1.0.0\ndependencies:\n  flutter:\n    sdk: flutter\n"),
        )
        .unwrap();
    }

    fn setup() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join(".config"));
        (dir, store)
    }

    #[test]
    fn first_list_scans_and_later_ones_use_the_saved_result() {
        let (root, store) = setup();
        make_app(&root.path().join("one"), "one");
        assert_eq!(list(&store, root.path(), false).unwrap().projects.len(), 1);

        make_app(&root.path().join("two"), "two");
        assert_eq!(list(&store, root.path(), false).unwrap().projects.len(), 1);
        assert_eq!(list(&store, root.path(), true).unwrap().projects.len(), 2);

        fs::remove_dir_all(root.path().join("one")).unwrap();
        let left = list(&store, root.path(), false).unwrap().projects;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "two");
    }

    #[test]
    fn selects_by_name_or_folder_and_refuses_to_guess() {
        let (root, store) = setup();
        for (folder, name) in [("a", "app"), ("b", "app"), ("c", "other")] {
            make_app(&root.path().join(folder), name);
        }
        list(&store, root.path(), true).unwrap();

        assert!(matches!(
            select(&store, "app"),
            Err(ProjectError::Ambiguous { paths, .. }) if paths.len() == 2
        ));
        assert!(matches!(
            select(&store, "nope"),
            Err(ProjectError::Unknown(_))
        ));
        select(&store, "OTHER").unwrap();
        let folder = root.path().join("b");
        select(&store, folder.to_str().unwrap()).unwrap();
        let active: Vec<_> = list(&store, root.path(), false)
            .unwrap()
            .projects
            .into_iter()
            .filter(|p| p.active)
            .collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].path, folder);
    }

    #[test]
    fn adding_twice_keeps_one_entry_and_packages_are_rejected() {
        let (root, store) = setup();
        let app = root.path().join("app");
        make_app(&app, "app");
        add(&store, &app).unwrap();
        add(&store, &app.join("")).unwrap();
        assert_eq!(store.load_projects().unwrap().paths.len(), 1);

        fs::remove_file(app.join("lib/main.dart")).unwrap();
        assert!(matches!(
            add(&store, &app),
            Err(ProjectError::NotAnApp { .. })
        ));
        assert!(matches!(
            add(&store, root.path()),
            Err(ProjectError::NoPubspec(_))
        ));
    }
}
