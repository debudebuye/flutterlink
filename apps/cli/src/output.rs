//! Terminal rendering. Colour is dropped automatically when output is piped.

use anstream::{eprintln, println};
use flutterlink_core::{
    Action, Connected, Connection, Controlled, Device, DeviceState, Error, Installed, Paired,
    Project, ProjectList, Report, RunEnd, RunEvent, Status, Update,
};
use owo_colors::OwoColorize;
use serde::Serialize;

fn json(value: &impl Serialize) {
    let text = serde_json::to_string_pretty(value).expect("output types always serialize");
    println!("{text}");
}

pub fn error(error: &Error) {
    eprintln!("{} {error}", "error:".red().bold());
    if let Some(hint) = error.hint() {
        eprintln!("  {} {hint}", "try:".cyan());
    }
}

pub fn version(installed: &Installed) {
    println!("FlutterLink {}", installed.version);
    if let Some(path) = &installed.path {
        println!("{}", path.display());
    }
    progress("See if there is a newer one with `flutterlink update --check`.");
}

pub fn update(update: &Update) {
    let Update {
        installed, latest, ..
    } = update;
    if update.updated {
        println!("{} from {installed} to {latest}.", "Updated".green());
        whats_new(update);
    } else if update.available {
        println!("Version {latest} is available. You have {installed}.");
        whats_new(update);
        progress("Install it with `flutterlink update`.");
    } else {
        println!("{installed} is the latest version.");
    }
}

fn whats_new(update: &Update) {
    const SHOWN: usize = 10;
    if update.changes.is_empty() {
        return;
    }
    println!("\n{}", "What's new:".bold());
    for change in update.changes.iter().take(SHOWN) {
        println!("  - {change}");
    }
    if update.changes.len() > SHOWN {
        println!("  and {} more", update.changes.len() - SHOWN);
    }
    println!(
        "\nhttps://github.com/debudebuye/flutterlink/releases/tag/v{}",
        update.latest
    );
}

/// A short message after another command, so it goes to stderr.
pub fn update_notice(update: &Update) {
    eprintln!(
        "\n{} (you have {}). {}",
        format!("FlutterLink {} is available", update.latest).yellow(),
        update.installed,
        update.summary.as_deref().unwrap_or_default()
    );
    progress("Install it with `flutterlink update`.");
}

pub fn report(report: &Report) {
    for check in &report.checks {
        let label = match check.status {
            Status::Ok => "ok   ".green().to_string(),
            Status::Warning => "warn ".yellow().to_string(),
            Status::Error => "error".red().to_string(),
        };
        println!("{label}  {:<12} {}", check.name.bold(), check.detail);
        if let Some(hint) = check.hint {
            println!("       {:<12} {} {hint}", "", "try:".cyan());
        }
    }
}

pub fn devices(devices: &[Device]) {
    if devices.is_empty() {
        println!("No devices connected.");
        println!(
            "  {} connect a device with USB debugging or wireless debugging enabled",
            "try:".cyan()
        );
        return;
    }
    let rows: Vec<[String; 5]> = devices.iter().map(row).collect();
    table(
        ["DEVICE", "ANDROID", "CONNECTION", "STATE", "SERIAL"],
        &rows,
        |index| devices[index].hint(),
    );
    for (device, [name, ..]) in devices.iter().zip(&rows) {
        if !device.other_serials.is_empty() {
            let others = device.other_serials.join(", ");
            progress(&format!("{name} is also connected as {others}"));
        }
    }
}

fn row(device: &Device) -> [String; 5] {
    let name = match (&device.manufacturer, &device.model) {
        (Some(maker), Some(model)) if !model.starts_with(maker.as_str()) => {
            format!("{maker} {model}")
        }
        (_, Some(model)) => model.clone(),
        _ => "Unknown".into(),
    };
    let android = match (&device.android_version, device.api_level) {
        (Some(version), Some(api)) => format!("{version} (API {api})"),
        (Some(version), None) => version.clone(),
        _ => "-".into(),
    };
    let connection = match device.connection {
        Connection::Usb => "USB",
        Connection::Wifi => "Wi-Fi",
        Connection::Emulator => "Emulator",
    };
    let state = match &device.state {
        DeviceState::Online => "ready",
        DeviceState::Offline => "offline",
        DeviceState::Unauthorized => "unauthorized",
        DeviceState::NoPermissions => "no permission",
        DeviceState::Other(name) => name,
    };
    [
        name,
        android,
        connection.into(),
        state.into(),
        device.serial.clone(),
    ]
}

/// Prints `value` as JSON or with its text renderer.
pub fn show<T: Serialize>(as_json: bool, value: &T, text: impl FnOnce(&T)) {
    if as_json {
        json(value);
    } else {
        text(value);
    }
}

/// Status messages go to stderr so stdout stays clean for scripts.
pub fn progress(message: &str) {
    eprintln!("{}", message.dimmed());
}

pub fn usage_error(message: &str) {
    eprintln!("{} {message}", "error:".red().bold());
}

pub fn paired(paired: &Paired) {
    println!("{}", "Paired.".green());
    match &paired.device {
        Some(device) => ready(device, "Connected to"),
        None => println!(
            "Not connected yet. Run `flutterlink connect <ip:port>` with the address on the main Wireless debugging screen."
        ),
    }
}

pub fn connected(connected: &Connected) {
    let verb = if connected.already_connected {
        "Already connected to"
    } else {
        "Connected to"
    };
    ready(&connected.device, verb);
}

pub fn disconnected(serial: &str) {
    println!("Disconnected {serial}");
}

fn ready(device: &Device, verb: &str) {
    let [name, android, _, state, serial] = row(device);
    println!("{} {name}, Android {android}, {serial}", verb.green());
    if let Some(hint) = device.hint() {
        println!("  {state}. {} {hint}", "try:".cyan());
    }
}

pub fn projects(list: &ProjectList, scanned: bool) {
    for path in &list.removed {
        println!(
            "{} {} is gone and was removed from the list",
            "warn".yellow(),
            path.display()
        );
    }
    if !list.removed.is_empty() {
        progress("Searched again, in case it was moved or renamed.");
    }
    if list.projects.is_empty() {
        println!("No Flutter projects found.");
        println!(
            "  {} add one with `flutterlink project add <folder>`",
            "try:".cyan()
        );
    } else {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        let rows: Vec<[String; 5]> = list
            .projects
            .iter()
            .enumerate()
            .map(|(index, p)| {
                [
                    format!("{} {:>2}", if p.active { "*" } else { " " }, index + 1),
                    p.name.clone(),
                    p.version.clone().unwrap_or_else(|| "-".into()),
                    p.modified
                        .map_or_else(|| "-".into(), |t| age(now.saturating_sub(t))),
                    p.path.display().to_string(),
                ]
            })
            .collect();
        table(
            ["   #", "PROJECT", "VERSION", "EDITED", "FOLDER"],
            &rows,
            |_| None,
        );
        progress("* is the active project. Change it with `flutterlink project <number or name>`.");
    }
    if !list.complete {
        println!(
            "{} the last search took too long and may have missed some projects",
            "warn".yellow()
        );
        println!(
            "  {} add a missing one with `flutterlink project add <folder>`",
            "try:".cyan()
        );
    } else if !scanned {
        progress("Missing one? Search again with `flutterlink projects --scan`.");
    }
}

pub fn project(verb: &str, project: &Project) {
    println!(
        "{} {}, {}",
        verb.green(),
        project.name,
        project.path.display()
    );
}

fn age(seconds: u64) -> String {
    match seconds / 86_400 {
        0 => "today".into(),
        1 => "yesterday".into(),
        days @ 2..=59 => format!("{days} days ago"),
        days @ 60..=729 => format!("{} months ago", days / 30),
        days => format!("{} years ago", days / 365),
    }
}

/// Prints aligned columns, with an optional hint under each row.
fn table<const N: usize>(
    header: [&str; N],
    rows: &[[String; N]],
    hint: impl Fn(usize) -> Option<&'static str>,
) {
    let header = header.map(String::from);
    let widths: [usize; N] = std::array::from_fn(|column| {
        rows.iter()
            .chain([&header])
            .map(|row| row[column].chars().count())
            .max()
            .unwrap_or(0)
    });
    let line = |row: &[String; N]| {
        let cells: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        cells.join("  ").trim_end().to_owned()
    };
    println!("{}", line(&header).bold());
    for (index, row) in rows.iter().enumerate() {
        println!("{}", line(row));
        if let Some(hint) = hint(index) {
            println!("  {} {hint}", "try:".cyan());
        }
    }
}

pub const KEYS: &str = "Press r to hot reload, R to hot restart or q to stop.";

/// One event per line, for programs that read a stream.
pub fn json_line(value: &impl Serialize) {
    let text = serde_json::to_string(value).expect("output types always serialize");
    println!("{text}");
}

pub fn run_event(event: &RunEvent, interactive: bool) {
    match event {
        RunEvent::Progress { message } => progress(message),
        RunEvent::Log { text, error: false } => println!("{text}"),
        RunEvent::Log { text, error: true } => eprintln!("{}", text.red()),
        RunEvent::Started => {
            println!("{}", "The app is running.".green());
            if interactive {
                progress(KEYS);
            }
        }
        RunEvent::ActionDone {
            error: Some(error), ..
        } => usage_error(error),
        RunEvent::ActionDone {
            action,
            milliseconds,
            error: None,
        } => println!("{} in {milliseconds} ms", done(*action).green()),
    }
}

pub fn run_end(end: RunEnd) {
    match end {
        RunEnd::Stopped => println!("Stopped."),
        RunEnd::AppEnded => println!("The app closed or the device disconnected."),
    }
}

pub fn controlled(controlled: &Controlled) {
    println!(
        "{} {} on {}",
        done(controlled.action).green(),
        controlled.project,
        controlled.device
    );
}

fn done(action: Action) -> &'static str {
    match action {
        Action::Reload => "Reloaded",
        Action::Restart => "Restarted",
        Action::Stop => "Stopped",
    }
}
