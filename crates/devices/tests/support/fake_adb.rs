//! Stands in for `adb` in integration tests. Never shipped.
//!
//! State lives in files beside the executable, so a test that places it in its
//! own directory gets an independent phone:
//! - `services`: text returned by `mdns services`; its presence enables this mode
//! - `reachable`: the one address that accepts connections
//! - `connected`: serials of the connected devices, one per line
//! - `auto_connect`: serial that appears by itself after pairing
//! - `reversed`: ports of the phone that lead to the computer, one per line
//! - `log`: every command received

use std::io::Write;
use std::path::Path;
use std::{env, fs, process};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // The path we were started by, not `current_exe`, which resolves links.
    let program = env::args_os().next().unwrap();
    let dir = Path::new(&program).parent().unwrap().to_path_buf();
    if dir.join("services").exists() {
        wireless(&dir, &args);
    } else {
        fixed_list(&args);
    }
}

fn wireless(dir: &Path, args: &[&str]) {
    let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
    let mut log = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join("log"))
        .unwrap();
    writeln!(log, "{}", args.join(" ")).unwrap();

    match args {
        ["mdns", "services"] => {
            println!("List of discovered mdns services\n{}", read("services"));
        }
        ["pair", address, "123456"] => {
            println!("Successfully paired to {address} [guid=adb-PHONE-x1]");
            let auto = read("auto_connect");
            if !auto.is_empty() {
                fs::write(dir.join("connected"), auto).unwrap();
            }
        }
        ["pair", ..] => println!("Failed: Wrong password or connection was dropped."),
        ["connect", address] if *address == read("reachable") => {
            fs::write(dir.join("connected"), address).unwrap();
            println!("connected to {address}");
        }
        // The real adb also exits with 0 here.
        ["connect", address] => println!("failed to connect to {address}"),
        ["disconnect", serial] if read("connected").lines().any(|s| s == *serial) => {
            let connected = read("connected");
            let left: Vec<&str> = connected.lines().filter(|s| s != serial).collect();
            fs::write(dir.join("connected"), left.join("\n")).unwrap();
            println!("disconnected {serial}");
        }
        ["devices", "-l"] => {
            println!("List of devices attached");
            for serial in read("connected").lines() {
                println!("{serial} device model:Pixel_7");
            }
        }
        ["-s", _, "reverse", "--list"] => print!("{}", read("reversed")),
        ["-s", _, "reverse", "--no-rebind", phone, computer] if *phone != "tcp:1" => {
            let list = read("reversed");
            fs::write(
                dir.join("reversed"),
                format!("{list}UsbFfs {phone} {computer}\n"),
            )
            .unwrap();
        }
        ["-s", _, "reverse", "--remove", phone] => {
            let list = read("reversed");
            let wanted = format!(" {phone} ");
            let left: Vec<&str> = list.lines().filter(|l| !l.contains(&wanted)).collect();
            if left.len() == list.lines().count() {
                fail();
            }
            let left: String = left.iter().map(|l| format!("{l}\n")).collect();
            fs::write(dir.join("reversed"), left).unwrap();
        }
        ["-s", serial, "shell", _] => {
            let hardware = if serial.contains("OTHER") {
                "OTHER"
            } else if serial.contains("CLONE") {
                "0123456789ABCDEF"
            } else {
                "PHONE"
            };
            println!("Google\nPixel 7\n14\n34\n{hardware}");
        }
        _ => fail(),
    }
}

fn fixed_list(args: &[&str]) {
    match args {
        ["devices", "-l"] => println!(
            "List of devices attached\n\
             USB1    device model:Short_Name transport_id:1\n\
             192.168.1.5:4000    device model:Flaky transport_id:2\n\
             USB2    unauthorized transport_id:3\n"
        ),
        ["-s", "USB1", "shell", _] => println!("Google\nPixel 7\n14\n34"),
        _ => fail(),
    }
}

fn fail() {
    eprintln!("error: device not found");
    process::exit(1);
}
