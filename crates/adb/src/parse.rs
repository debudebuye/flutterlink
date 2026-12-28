use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    /// Ready to use.
    Online,
    Offline,
    Unauthorized,
    /// Linux only: udev rules do not let this user open the USB device.
    NoPermissions,
    Other(String),
}

/// One line of `adb devices -l`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AdbDevice {
    pub serial: String,
    pub state: DeviceState,
    pub model: Option<String>,
}

const OTHER_STATES: [&str; 8] = [
    "authorizing",
    "bootloader",
    "connecting",
    "detached",
    "host",
    "recovery",
    "rescue",
    "sideload",
];

/// Parses `adb devices -l`, ignoring the header and server start-up messages.
pub fn parse_devices(output: &str) -> Vec<AdbDevice> {
    output.lines().filter_map(parse_device).collect()
}

fn parse_device(line: &str) -> Option<AdbDevice> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('*') || line.starts_with("List of devices") {
        return None;
    }
    // Discovered serials can contain spaces ("adb-X (2)._adb-tls-connect._tcp"),
    // so look for the state instead of assuming it is the second word.
    let words: Vec<&str> = line.split_whitespace().collect();
    let (index, state) = words
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, word)| Some((i, parse_state(word, words.get(i + 1).copied())?)))?;

    Some(AdbDevice {
        serial: words[..index].join(" "),
        state,
        model: words[index + 1..]
            .iter()
            .find_map(|word| word.strip_prefix("model:"))
            .map(|model| model.replace('_', " ")),
    })
}

fn parse_state(word: &str, next: Option<&str>) -> Option<DeviceState> {
    Some(match word {
        "device" => DeviceState::Online,
        "offline" => DeviceState::Offline,
        "unauthorized" => DeviceState::Unauthorized,
        "no" if next.is_some_and(|w| w.starts_with("permissions")) => DeviceState::NoPermissions,
        other if OTHER_STATES.contains(&other) => DeviceState::Other(other.to_owned()),
        _ => return None,
    })
}

pub(crate) fn parse_version(output: &str) -> Option<String> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix("Version "))
        .map(str::to_owned)
}

/// Reads `adb reverse --list`: a connection name, the phone's address and ours.
pub(crate) fn parse_reversed(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace().rev();
            let computer = words.next()?;
            Some((words.next()?.to_owned(), computer.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reversed_ports() {
        let list = parse_reversed("UsbFfs tcp:3000 tcp:3000\r\nhost-19 tcp:8081 tcp:9000\n\n");
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            list,
            [pair("tcp:3000", "tcp:3000"), pair("tcp:8081", "tcp:9000")]
        );
    }

    #[test]
    fn parses_mixed_device_list() {
        let output = "* daemon not running; starting now at tcp:5037\r\n\
            * daemon started successfully\r\n\
            List of devices attached\r\n\
            R58M123ABC             device product:a52 model:SM_A525F device:a52q transport_id:1\r\n\
            192.168.1.20:41235     offline transport_id:2\r\n\
            adb-R58M (2)._adb-tls-connect._tcp device product:p model:Pixel_7 device:d transport_id:4\r\n\
            0A1B2C                 unauthorized usb:1-1 transport_id:3\r\n\
            FFFF                   no permissions (user in plugdev group; are your udev rules wrong?); see [http://x]\r\n\r\n";
        let devices = parse_devices(output);
        let summary: Vec<_> = devices
            .iter()
            .map(|d| (d.serial.as_str(), &d.state, d.model.as_deref()))
            .collect();
        assert_eq!(
            summary,
            [
                ("R58M123ABC", &DeviceState::Online, Some("SM A525F")),
                ("192.168.1.20:41235", &DeviceState::Offline, None),
                (
                    "adb-R58M (2)._adb-tls-connect._tcp",
                    &DeviceState::Online,
                    Some("Pixel 7")
                ),
                ("0A1B2C", &DeviceState::Unauthorized, None),
                ("FFFF", &DeviceState::NoPermissions, None),
            ]
        );
    }

    #[test]
    fn empty_list_has_no_devices() {
        assert!(parse_devices("List of devices attached\n\n").is_empty());
    }

    #[test]
    fn reads_version() {
        let output = "Android Debug Bridge version 1.0.41\r\nVersion 35.0.2-12147458\r\n";
        assert_eq!(parse_version(output).as_deref(), Some("35.0.2-12147458"));
    }
}
