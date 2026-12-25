use std::io::{IsTerminal, Write};

use flutterlink_core::{Endpoint, PairingCode};

/// Asks for the pairing code. Fails instead of waiting when nobody can answer.
pub fn pairing_code(address: &Endpoint) -> Result<PairingCode, String> {
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Err("no pairing code given; pass it with --code".into());
    }
    eprintln!("Already paired with this phone? Press Ctrl+C and run `flutterlink connect`.");
    eprintln!("It needs no code.\n");
    eprint!("Pairing code shown on {address}: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    stdin.read_line(&mut line).map_err(|e| e.to_string())?;
    line.parse()
        .map_err(|e: flutterlink_core::InvalidCode| e.to_string())
}
