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
    #[error("no known project matches `{wanted}`{}", did_you_mean(similar))]
    Unknown {
        wanted: String,
        similar: Vec<Choice>,
    },
    #[error("more than one project is called `{name}`:{}", lines(choices))]
    Ambiguous { name: String, choices: Vec<Choice> },
    #[error(transparent)]
    Config(#[from] ConfigError),
}

/// A project offered in an error message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Its number in the last list, if it was in there.
    pub number: Option<usize>,
    pub name: String,
    pub path: PathBuf,
}

fn did_you_mean(similar: &[Choice]) -> String {
    if similar.is_empty() {
        String::new()
    } else {
        format!("; did you mean:{}", lines(similar))
    }
}

fn lines(choices: &[Choice]) -> String {
    let line = |c: &Choice| {
        let number = c.number.map_or_else(String::new, |n| n.to_string());
        format!("\n  {number:>2}  {}  {}", c.name, c.path.display())
    };
    choices.iter().map(line).collect()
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
    }
    let projects = known(&saved);
    let listed: Vec<PathBuf> = projects.iter().map(|p| p.path.clone()).collect();
    if rescan || saved.listed != listed {
        saved.listed = listed;
        store.save_projects(&saved)?;
    }
    Ok(ProjectList { projects, complete })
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

/// Finds the project to run: `wanted` by name, number or folder, else the app in the current
/// folder, else the active project.
pub fn resolve(store: &Store, wanted: Option<&str>) -> Result<Project, ProjectError> {
    if let Some(wanted) = wanted {
        return find(&store.load_projects()?, wanted);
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

fn find(saved: &SavedProjects, wanted: &str) -> Result<Project, ProjectError> {
    let known = known(saved);
    let matches: Vec<&Project> = known
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(wanted))
        .collect();
    match matches[..] {
        [project] => return Ok(project.clone()),
        [] => {}
        _ => {
            return Err(ProjectError::Ambiguous {
                name: wanted.to_owned(),
                choices: choices(saved, matches),
            });
        }
    }
    let number: Option<usize> = wanted.parse().ok();
    if let Some(path) = number.and_then(|n| saved.listed.get(n.checked_sub(1)?)) {
        return inspect(path);
    }
    if Path::new(wanted).is_dir() {
        return inspect(&absolute(Path::new(wanted))?);
    }
    let similar = known.iter().filter(|p| is_similar(p, wanted)).take(5);
    Err(ProjectError::Unknown {
        wanted: wanted.to_owned(),
        similar: choices(saved, similar),
    })
}

fn choices<'a>(
    saved: &SavedProjects,
    projects: impl IntoIterator<Item = &'a Project>,
) -> Vec<Choice> {
    let choice = |project: &Project| Choice {
        number: saved
            .listed
            .iter()
            .position(|path| same_path(path, &project.path))
            .map(|index| index + 1),
        name: project.name.clone(),
        path: project.path.clone(),
    };
    projects.into_iter().map(choice).collect()
}

/// Whether part of the name, the folder's name or a small typo was given.
fn is_similar(project: &Project, wanted: &str) -> bool {
    let simplify = |text: &str| -> Vec<char> {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let wanted = simplify(wanted);
    if wanted.len() < 3 {
        return false;
    }
    let folder = project.path.file_name().unwrap_or_default();
    [project.name.as_str(), &folder.to_string_lossy()]
        .into_iter()
        .map(simplify)
        .any(|name| {
            name.windows(wanted.len()).any(|part| part == wanted)
                || typos(&name, &wanted) <= wanted.len() / 4
        })
}

/// How many letters must be added, removed or changed to turn `a` into `b`.
fn typos(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = diagonal + usize::from(x != y);
            diagonal = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

fn absolute(path: &Path) -> Result<PathBuf, ProjectError> {
    std::path::absolute(path).map_err(|source| ProjectError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Makes a project active. `wanted` is a known project's name, its number in
/// the last list, or a folder.
pub fn select(store: &Store, wanted: &str) -> Result<Project, ProjectError> {
    let mut saved = store.load_projects()?;
    let mut project = find(&saved, wanted)?;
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

/// On Windows and macOS, paths that differ only by case are normally the same folder. Comparing components
/// also ignores a trailing separator.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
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
            Err(ProjectError::Ambiguous { choices, .. }) if choices.len() == 2
        ));
        assert!(matches!(
            select(&store, "nope"),
            Err(ProjectError::Unknown { similar, .. }) if similar.is_empty()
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
    fn a_number_means_the_project_last_shown_under_it() {
        let (root, store) = setup();
        for name in ["one", "two", "three"] {
            make_app(&root.path().join(name), name);
        }
        assert!(select(&store, "1").is_err(), "nothing was listed yet");
        let shown = list(&store, root.path(), true).unwrap().projects;

        // Adding or editing projects changes the order, but not what was shown.
        make_app(&root.path().join("new"), "new");
        add(&store, &root.path().join("new")).unwrap();
        for (index, project) in shown.iter().enumerate() {
            let selected = select(&store, &(index + 1).to_string()).unwrap();
            assert_eq!(selected.path, project.path);
        }
        assert!(select(&store, "0").is_err());
        assert!(select(&store, "4").is_err());
        assert_eq!(resolve(&store, Some("2")).unwrap().path, shown[1].path);
    }

    #[test]
    fn suggests_similar_projects_with_their_numbers() {
        let (root, store) = setup();
        make_app(&root.path().join("pilot_exam"), "pilot_exam_app");
        make_app(&root.path().join("other"), "weather");
        list(&store, root.path(), true).unwrap();
        for wanted in ["pilot_exam", "Pilot Exam", "exam", "pilot_exma_app"] {
            let Err(ProjectError::Unknown { similar, .. }) = select(&store, wanted) else {
                panic!("{wanted} should not be selected without asking");
            };
            assert_eq!(similar.len(), 1, "{wanted}");
            assert_eq!(similar[0].name, "pilot_exam_app");
            assert!(similar[0].number.is_some());
        }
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
