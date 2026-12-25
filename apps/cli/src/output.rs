//! Terminal rendering. Colour is dropped automatically when output is piped.

use anstream::{eprintln, println};
use flutterlink_core::{Connected, Connection, Device, DeviceState, Error, Paired, Report, Status};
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
    let header = ["DEVICE", "ANDROID", "CONNECTION", "STATE", "SERIAL"].map(String::from);
    let widths: [usize; 5] = std::array::from_fn(|column| {
        rows.iter()
            .chain([&header])
            .map(|row| row[column].chars().count())
            .max()
            .unwrap_or(0)
    });
    println!("{}", line(&header, &widths).bold());
    for (device, row) in devices.iter().zip(&rows) {
        println!("{}", line(row, &widths));
        if let Some(hint) = device.hint() {
            println!("  {} {hint}", "try:".cyan());
        }
    }
}

fn line(row: &[String; 5], widths: &[usize; 5]) -> String {
    let cells: Vec<String> = row
        .iter()
        .zip(widths)
        .map(|(cell, width)| format!("{cell:<width$}"))
        .collect();
    cells.join("  ").trim_end().to_owned()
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
