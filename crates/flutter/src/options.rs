//! Extra options that the user passes on to `flutter run`.

use std::str::FromStr;

/// An option for `flutter run` that does not clash with the ones FlutterLink sets.
/// Values can contain keys, so there is no `Debug` that shows them.
#[derive(Clone, PartialEq, Eq)]
pub struct FlutterOption(String);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidOption {
    #[error("choose the device before the `--`, as in `flutterlink run --device <serial> -- ...`")]
    Device,
    #[error("FlutterLink sets this option itself")]
    Machine,
}

impl FlutterOption {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for FlutterOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FlutterOption(..)")
    }
}

impl FromStr for FlutterOption {
    type Err = InvalidOption;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let name = text.split_once('=').map_or(text, |(name, _)| name);
        match name {
            "--device-id" | "--device" => Err(InvalidOption::Device),
            "--machine" | "--no-machine" => Err(InvalidOption::Machine),
            // Flutter also accepts the serial without a space: `-dUSB1`.
            _ if name.starts_with("-d") => Err(InvalidOption::Device),
            _ => Ok(Self(text.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_only_what_flutterlink_sets() {
        for text in ["-d", "-dUSB1", "--device-id", "--device-id=USB1"] {
            assert_eq!(text.parse::<FlutterOption>(), Err(InvalidOption::Device));
        }
        assert_eq!(
            "--machine".parse::<FlutterOption>(),
            Err(InvalidOption::Machine)
        );
        for text in ["--dart-define=A=-d", "--flavor", "dev", "-t", "--debug"] {
            assert_eq!(text.parse::<FlutterOption>().unwrap().as_str(), text);
        }
    }

    #[test]
    fn debug_output_hides_the_value() {
        let option: FlutterOption = "--dart-define=KEY=secret".parse().unwrap();
        assert!(!format!("{option:?}").contains("secret"));
    }
}
