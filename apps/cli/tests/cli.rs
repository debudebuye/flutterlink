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

#[test]
fn project_accepts_a_name_or_folder_without_select() {
    let config = tempfile::tempdir().unwrap();
    let app = config.path().join("my app");
    std::fs::create_dir_all(app.join("lib")).unwrap();
    std::fs::write(app.join("lib/main.dart"), "").unwrap();
    std::fs::write(
        app.join("pubspec.yaml"),
        "name: my_app\ndependencies:\n  flutter:\n    sdk: flutter\n",
    )
    .unwrap();
    let folder = app.to_str().unwrap();
    for args in [
        &["project", folder][..],
        &["project", "my_app"],
        &["project", "select", "my_app"],
        &["--json", "project", "my_app"],
        &["project", "select", "my_app", "--json"],
    ] {
        let out = flutterlink(config.path(), args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {stderr}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("my_app"));
    }
    let unknown = flutterlink(config.path(), &["project", "missing"]);
    assert_eq!(unknown.status.code(), Some(1));
}

#[test]
fn projects_finds_a_renamed_folder_and_says_what_is_gone() {
    let config = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let app = home.path().join("before");
    std::fs::create_dir_all(app.join("lib")).unwrap();
    std::fs::write(app.join("lib/main.dart"), "").unwrap();
    std::fs::write(
        app.join("pubspec.yaml"),
        "name: my_app\ndependencies:\n  flutter:\n    sdk: flutter\n",
    )
    .unwrap();
    let projects = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_flutterlink"))
            .env("FLUTTERLINK_CONFIG_DIR", config.path())
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .arg("projects")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };

    let (stdout, stderr) = projects(&[]);
    assert!(stdout.contains("before"), "{stdout}");
    assert!(stderr.contains("--scan"), "{stderr}");
    assert!(!projects(&["--scan"]).1.contains("--scan"));

    std::fs::rename(&app, home.path().join("after")).unwrap();
    let (stdout, _) = projects(&[]);
    assert!(
        stdout.contains("is gone") && stdout.contains("after"),
        "{stdout}"
    );
    let (stdout, _) = projects(&["--json"]);
    let list: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(list["projects"].as_array().unwrap().len(), 1);
    assert_eq!(list["removed"], serde_json::json!([]));
}

#[test]
fn scripts_never_cause_a_look_for_updates() {
    let config = tempfile::tempdir().unwrap();
    settings_with_missing_tools(config.path());
    for args in [&["doctor"][..], &["doctor", "--json"], &["stop"]] {
        let out = flutterlink(config.path(), args);
        assert!(!String::from_utf8_lossy(&out.stderr).contains("is available"));
    }
    assert!(!config.path().join("updates.json").exists());
}

#[test]
fn version_works_even_with_damaged_settings() {
    let config = tempfile::tempdir().unwrap();
    std::fs::write(config.path().join("settings.json"), "{oops").unwrap();
    let out = flutterlink(config.path(), &["version", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let shown: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(shown["version"], env!("CARGO_PKG_VERSION"));
}

/// GNU builds may leave the details out; see `build.rs`.
#[cfg(all(windows, target_env = "msvc"))]
#[test]
fn the_exe_has_a_product_name_and_version() {
    let script = "$i = (Get-Item -LiteralPath $env:EXE).VersionInfo; \
                  $i.ProductName, $i.FileDescription, $i.ProductVersion, $i.FileVersion -join '|'";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .env("EXE", env!("CARGO_BIN_EXE_flutterlink"))
        .output()
        .unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("FlutterLink|FlutterLink|{version}|{version}")
    );
}

#[test]
fn run_refuses_wrong_options_before_running_anything() {
    let config = tempfile::tempdir().unwrap();
    for (args, reason) in [
        (&["run", "--", "-d", "USB1"][..], "--device"),
        (&["run", "--", "--machine"], "itself"),
        (&["run", "--reverse", "0"], "--reverse"),
        (&["run", "--reverse", "70000"], "--reverse"),
        (&["run", "--flavor", "dev"], "--flavor"),
    ] {
        let out = flutterlink(config.path(), args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr.contains(reason), "{stderr}");
    }
}
