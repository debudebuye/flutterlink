//! Lets apps on a phone reach servers on this computer through `localhost`.

use flutterlink_adb::{Adb, AdbError};

/// Ports that were opened on a phone, to close them again after use.
#[derive(Debug)]
#[must_use = "the ports stay open until `close` is called"]
pub struct ReversedPorts {
    adb: Adb,
    serial: String,
    ports: Vec<u16>,
}

/// Leads each port on the phone to the same port on this computer. A port that
/// already does so is used as it is, and left open by `close`.
pub async fn reverse(adb: &Adb, serial: &str, ports: &[u16]) -> Result<ReversedPorts, AdbError> {
    let mut opened = ReversedPorts {
        adb: adb.clone(),
        serial: serial.to_owned(),
        ports: Vec::new(),
    };
    if ports.is_empty() {
        return Ok(opened);
    }
    let existing = adb.reversed(serial).await?;
    for &port in ports {
        if opened.ports.contains(&port) {
            continue;
        }
        let address = format!("tcp:{port}");
        let result = match existing.iter().find(|(phone, _)| *phone == address) {
            Some((_, computer)) if *computer == address => continue,
            Some((_, computer)) => Err(AdbError::PortTaken {
                port,
                target: computer.clone(),
            }),
            None => adb.reverse(serial, port).await,
        };
        if let Err(error) = result {
            // The first problem is the one to report.
            let _ = opened.close().await;
            return Err(error);
        }
        opened.ports.push(port);
    }
    Ok(opened)
}

impl ReversedPorts {
    /// Closes the ports that `reverse` opened. Fails when one is already gone, for
    /// example because the phone disconnected.
    pub async fn close(self) -> Result<(), AdbError> {
        let mut result = Ok(());
        for port in self.ports {
            result = result.and(self.adb.remove_reverse(&self.serial, port).await);
        }
        result
    }
}
