//! Reads what is new from the changelog of a release.

/// Longer lines are cut, so a notice cannot fill the terminal.
const LONGEST_LINE: usize = 200;
const MOST_CHANGES: usize = 50;

pub(crate) type Version = [u64; 3];

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Notes {
    /// One sentence about the latest version.
    pub summary: Option<String>,
    /// What changed since the installed version, newest first.
    pub changes: Vec<String>,
}

pub(crate) fn parse_version(version: &str) -> Option<Version> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(parsed)
}

/// Collects the entries after `installed`, up to and including `latest`.
///
/// Each version is a `## 1.2.3 - date` heading, an optional line that sums it up,
/// and a list. Long entries continue on indented lines.
pub(crate) fn since(changelog: &str, installed: Version, latest: Version) -> Notes {
    let mut notes = Notes::default();
    let mut section = None;
    // Whether the next indented line continues an entry.
    let mut in_entry = false;
    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            section = heading
                .split_whitespace()
                .next()
                .and_then(parse_version)
                .filter(|version| *version > installed && *version <= latest);
            in_entry = false;
            continue;
        }
        let Some(version) = section else { continue };
        let text = line.trim();
        if let Some(entry) = line.strip_prefix("- ") {
            notes.changes.push(entry.trim().to_owned());
            in_entry = true;
        } else if text.is_empty() {
            in_entry = false;
        } else if in_entry {
            if let Some(entry) = notes.changes.last_mut() {
                entry.push(' ');
                entry.push_str(text);
            }
        } else if version == latest && notes.summary.is_none() {
            notes.summary = Some(text.to_owned());
        }
    }
    notes.changes.truncate(MOST_CHANGES);
    Notes {
        summary: notes.summary.as_deref().map(plain),
        changes: notes.changes.iter().map(|entry| plain(entry)).collect(),
    }
}

/// The text comes from the internet and goes to a terminal, so characters that
/// could control it or reorder the text are left out.
fn plain(text: &str) -> String {
    let safe = |c: &char| {
        !c.is_control()
            && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let mut line: String = text.chars().filter(safe).take(LONGEST_LINE + 1).collect();
    if line.chars().count() > LONGEST_LINE {
        line = line.chars().take(LONGEST_LINE - 3).collect();
        line.push_str("...");
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str = "# Changelog\r\n\r\n## Unreleased\r\n\r\n- Secret\r\n\r\n\
        ## 0.5.0 - 2027-01-02\r\n\r\nFaster runs.\r\n\r\n- One that is\r\n  long\r\n- Two\r\n\r\n\
        ## 0.4.9 - 2027-01-01\r\n\r\nOlder summary.\r\n\r\n- Three\r\n\r\n\
        ## 0.4.8 - 2026-12-30\r\n\r\n- Four\r\n";

    #[test]
    fn versions_compare_as_numbers() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        for wrong in ["0.3", "0.3.1.2", "0.3.x", ""] {
            assert_eq!(parse_version(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn collects_every_version_that_was_skipped() {
        let notes = since(CHANGELOG, [0, 4, 8], [0, 5, 0]);
        assert_eq!(notes.summary.as_deref(), Some("Faster runs."));
        assert_eq!(notes.changes, ["One that is long", "Two", "Three"]);

        assert_eq!(since(CHANGELOG, [0, 5, 0], [0, 5, 0]), Notes::default());
        let without_summary = since(CHANGELOG, [0, 4, 7], [0, 4, 8]);
        assert_eq!(without_summary.summary, None);
        assert_eq!(without_summary.changes, ["Four"]);
        assert_eq!(since("<html>", [0, 0, 1], [0, 5, 0]), Notes::default());
    }

    #[test]
    fn text_cannot_control_the_terminal() {
        assert_eq!(plain("a\u{1b}[31mb\u{7}\u{202e}c"), "a[31mbc");
        let long = plain(&"é".repeat(500));
        assert_eq!(long.chars().count(), LONGEST_LINE);
        assert!(long.ends_with("..."));
    }

    #[test]
    fn our_own_changelog_describes_this_version() {
        let version = parse_version(env!("CARGO_PKG_VERSION")).unwrap();
        let notes = since(include_str!("../../../CHANGELOG.md"), [0, 0, 0], version);
        assert!(notes.summary.is_some(), "add a one-line summary");
        assert!(!notes.changes.is_empty());
    }
}
