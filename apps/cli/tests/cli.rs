use std::path::Path;
use std::process::{Command, Output};

/// Runs the CLI with no tools discoverable through settings or environment.
fn flutterlink(config: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_flutterlink"));
    for name in [
        "ANDROID_HOME",
        "ANDROID_SDK_ROOT",
        "FLUTTER_ROOT",
        "LOCALAPPDATA",
        "USERPROFILE",
        "HOME",
    ] {
        command.env_remove(name);
    }
    command
        .env("PATH", config)
        .env("FLUTTERLINK_CONFIG_DIR", config)
        .args(args)
        .output()
        .unwrap()
}

fn settings_with_missing_tools(config: &Path) {
    let missing = config.join("missing");
    let json = serde_json::json!({ "adb": missing, "flutter_sdk": missing });
    std::fs::write(config.join("settings.json"), json.to_string()).unwrap();
}

#[test]
fn doctor_reports_missing_tools_as_json_and_fails() {
    let config = tempfile::tempdir().unwrap();
    settings_with_missing_tools(config.path());
    let out = flutterlink(config.path(), &["doctor", "--json"]);

    assert_eq!(out.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for name in ["Flutter", "ADB"] {
        let checks = report["checks"].as_array().unwrap();
        let check = checks.iter().find(|c| c["name"] == name).unwrap();
        assert_eq!(check["status"], "error", "{name}");
        assert!(check["hint"].is_string(), "{name}");
    }
}

#[test]
fn devices_error_goes_to_stderr_with_a_next_step() {
    let config = tempfile::tempdir().unwrap();
    settings_with_missing_tools(config.path());
    let out = flutterlink(config.path(), &["devices"]);

    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("error:") && stderr.contains("try:"),
        "{stderr}"
    );
    assert!(!stderr.contains('\u{1b}'), "colour codes in piped output");
}

#[test]
fn damaged_settings_name_the_file() {
    let config = tempfile::tempdir().unwrap();
    std::fs::write(config.path().join("settings.json"), "{oops").unwrap();
    let out = flutterlink(config.path(), &["devices"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("settings.json"));
}

#[test]
fn invalid_pairing_input_is_rejected_before_running_adb() {
    let config = tempfile::tempdir().unwrap();
    settings_with_missing_tools(config.path());
    for args in [
        &["pair", "192.168.1.20", "--code", "123456"][..],
        &["pair", "192.168.1.20:37251", "--code", "12345"],
        &["connect", "bad host:5555"],
    ] {
        let out = flutterlink(config.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn pair_does_not_wait_for_a_code_without_a_terminal() {
    let config = tempfile::tempdir().unwrap();
    let out = flutterlink(config.path(), &["pair", "192.168.1.20:37251"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--code"));
}

#[test]
fn controlling_nothing_says_how_to_start() {
    let config = tempfile::tempdir().unwrap();
    for command in ["reload", "restart", "stop"] {
        let out = flutterlink(config.path(), &[command]);
        assert_eq!(out.status.code(), Some(1), "{command}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("flutterlink run"), "{stderr}");
    }
}
