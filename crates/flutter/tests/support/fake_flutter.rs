//! Stands in for `flutter run --machine` in tests. Never shipped.
//!
//! The device name chooses the behaviour: `ok`, `fails`, `no-space` (Android
//! rejects the install), `slow` (never finishes building) or `stubborn` (ignores
//! every request to stop).

use std::io::stdin;
use std::thread::sleep;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let device = args.iter().skip_while(|a| *a != "-d").nth(1).unwrap();
    println!("Started with {}", args.join(" "));
    println!(r#"[{{"event":"app.start","params":{{"appId":"app-1"}}}}]"#);
    println!(r#"[{{"event":"app.progress","params":{{"id":"1","message":"Building..."}}}}]"#);
    match device.as_str() {
        "fails" => {
            eprintln!("Gradle task failed");
            std::process::exit(1);
        }
        "no-space" => {
            eprintln!(
                "adb: failed to install app.apk: Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]"
            );
            eprintln!("Error launching application on phone.");
            std::process::exit(1);
        }
        "slow" => {
            // Like Flutter, end when the input closes.
            stdin().lines().for_each(drop);
            return;
        }
        _ => println!(r#"[{{"event":"app.started","params":{{"appId":"app-1"}}}}]"#),
    }
    for line in stdin().lines().map_while(Result::ok) {
        let id = line.split("\"id\":").nth(1).unwrap();
        let id: String = id.chars().take_while(char::is_ascii_digit).collect();
        if line.contains("app.stop") {
            if device != "stubborn" {
                println!(r#"[{{"id":{id},"result":true}}]"#);
                return;
            }
        } else if line.contains("\"fullRestart\":true") {
            println!(r#"[{{"id":{id},"result":{{"code":0,"message":"ok"}}}}]"#);
        } else {
            println!(r#"[{{"id":{id},"result":{{"code":1,"message":"Syntax error"}}}}]"#);
        }
    }
    sleep(Duration::from_secs(60));
}
