/// The few `pubspec.yaml` fields FlutterLink needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Pubspec {
    pub name: Option<String>,
    pub version: Option<String>,
    pub uses_flutter: bool,
}

/// Reads top-level `name` and `version`, and whether `dependencies` has `flutter`.
///
/// A full YAML parser would be a large dependency for three simple fields.
pub(crate) fn parse(text: &str) -> Pubspec {
    let mut pubspec = Pubspec::default();
    let mut section = "";
    let mut section_indent = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let Some((key, value)) = content.split_once(':') else {
            continue;
        };
        let indent = line.len() - content.len();
        if indent == 0 {
            section = key.trim();
            section_indent = None;
            match section {
                "name" => pubspec.name = scalar(value),
                "version" => pubspec.version = scalar(value),
                _ => {}
            }
        } else if section == "dependencies"
            && indent == *section_indent.get_or_insert(indent)
            && key.trim() == "flutter"
        {
            pubspec.uses_flutter = true;
        }
    }
    pubspec
}

fn scalar(value: &str) -> Option<String> {
    let value = value.split(" #").next()?.trim();
    let value = value.trim_matches(|c| c == '"' || c == '\'');
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_app() {
        let pubspec = parse(
            "# comment\r\nname: my_app  # inline\r\nversion: \"1.2.0+3\"\r\n\
             dependencies:\r\n  # state\r\n  provider: ^6.0.0\r\n  flutter:\r\n    sdk: flutter\r\n",
        );
        assert_eq!(pubspec.name.as_deref(), Some("my_app"));
        assert_eq!(pubspec.version.as_deref(), Some("1.2.0+3"));
        assert!(pubspec.uses_flutter);
    }

    #[test]
    fn flutter_elsewhere_does_not_count() {
        for text in [
            "name: a\ndev_dependencies:\n  flutter:\n    sdk: flutter\n",
            "name: a\ndependencies:\n  path: ^1.0.0\nflutter:\n  uses-material-design: true\n",
            "name: a\ndependencies:\n  thing:\n    flutter: 1\n",
        ] {
            assert!(!parse(text).uses_flutter, "{text}");
        }
    }
}
