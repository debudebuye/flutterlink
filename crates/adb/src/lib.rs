//! Locates `adb`, builds its arguments and parses its output.

mod locate;
mod parse;
mod wireless;

pub use locate::{find_android_sdk, locate};
pub use parse::{AdbDevice, DeviceState, parse_devices};
pub use wireless::{Endpoint, InvalidCode, InvalidEndpoint, MdnsService, PairingCode, ServiceKind};

use std::path::PathBuf;
use std::time::Duration;

use flutterlink_process::{CommandSpec, Output, ProcessError};

#[derive(Debug, thiserror::Error)]
pub enum AdbError {
    #[error("ADB was not found")]
    NotFound,
    #[error("the configured ADB path does not exist: {}", .0.display())]
    ConfiguredPathMissing(PathBuf),
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("pairing failed: {0}")]
    PairingFailed(String),
    #[error("could not connect to {endpoint}: {reason}")]
    ConnectFailed { endpoint: Endpoint, reason: String },
    #[error("port {port} on the phone already leads to {target}")]
    PortTaken { port: u16, target: String },
    #[error("adb failed: {0}")]
    Failed(String),
}

/// Runs a known `adb` executable.
#[derive(Debug, Clone)]
pub struct Adb {
    path: PathBuf,
}

impl Adb {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The platform-tools version, such as `35.0.2-12147458`.
    pub async fn version(&self) -> Result<String, AdbError> {
        let out = self.run(["version"]).await?;
        parse::parse_version(&out.stdout)
            .ok_or_else(|| AdbError::Failed("unrecognised `adb version` output".into()))
    }

    /// Lists devices. Starts the ADB server if it is not already running.
    pub async fn devices(&self) -> Result<Vec<AdbDevice>, AdbError> {
        Ok(parse_devices(&self.run(["devices", "-l"]).await?.stdout))
    }

    /// Reads system properties in one round trip, in the order given.
    pub async fn properties<const N: usize>(
        &self,
        serial: &str,
        names: [&'static str; N],
    ) -> Result<[String; N], AdbError> {
        let script = names.map(|name| format!("getprop {name}")).join("; ");
        let out = self.run(["-s", serial, "shell", &script]).await?;
        let mut lines = out.stdout.lines();
        Ok(names.map(|_| lines.next().unwrap_or_default().trim().to_owned()))
    }

    /// Pairs with a device. Returns its network name when adb reports one.
    pub async fn pair(
        &self,
        endpoint: &Endpoint,
        code: &PairingCode,
    ) -> Result<Option<String>, AdbError> {
        let text = self
            .run_for_text(["pair", &endpoint.to_string(), code.expose()])
            .await?;
        wireless::parse_pair(&text).map_err(AdbError::PairingFailed)
    }

    pub async fn connect(&self, endpoint: &Endpoint) -> Result<(), AdbError> {
        let text = self
            .run_for_text(["connect", &endpoint.to_string()])
            .await?;
        wireless::parse_connect(&text).map_err(|reason| AdbError::ConnectFailed {
            endpoint: endpoint.clone(),
            reason,
        })
    }

    /// Disconnects one wireless device by its exact serial.
    pub async fn disconnect(&self, serial: &str) -> Result<(), AdbError> {
        self.run(["disconnect", serial]).await.map(drop)
    }

    /// Lists devices announcing wireless debugging on the local network.
    pub async fn mdns_services(&self) -> Result<Vec<MdnsService>, AdbError> {
        let out = self.run(["mdns", "services"]).await?;
        Ok(wireless::parse_services(&out.stdout))
    }

    /// Lists the ports of the phone that lead to this computer, as pairs of the
    /// address on the phone and the one here, such as `tcp:3000`.
    pub async fn reversed(&self, serial: &str) -> Result<Vec<(String, String)>, AdbError> {
        let out = self.run(["-s", serial, "reverse", "--list"]).await?;
        Ok(parse::parse_reversed(&out.stdout))
    }

    /// Leads a port on the phone to the same port here. Never replaces another use.
    pub async fn reverse(&self, serial: &str, port: u16) -> Result<(), AdbError> {
        let address = format!("tcp:{port}");
        self.run(["-s", serial, "reverse", "--no-rebind", &address, &address])
            .await
            .map(drop)
    }

    pub async fn remove_reverse(&self, serial: &str, port: u16) -> Result<(), AdbError> {
        let address = format!("tcp:{port}");
        self.run(["-s", serial, "reverse", "--remove", &address])
            .await
            .map(drop)
    }

    /// Restarts the shared ADB server. This drops every wireless connection, also
    /// those of other tools, so only do it when the user asks.
    pub async fn restart_server(&self) -> Result<(), AdbError> {
        // Fails when no server is running, which is fine here.
        let _ = self.run(["kill-server"]).await;
        self.run(["start-server"]).await.map(drop)
    }

    /// For commands whose exit code cannot be trusted. Allows extra time because
    /// an unreachable address takes a while to fail.
    async fn run_for_text<const N: usize>(&self, args: [&str; N]) -> Result<String, AdbError> {
        let out = CommandSpec::new(&self.path)
            .args(args)
            .timeout(Duration::from_secs(30))
            .run()
            .await?;
        Ok(format!("{}\n{}", out.stdout, out.stderr))
    }

    async fn run<const N: usize>(&self, args: [&str; N]) -> Result<Output, AdbError> {
        let out = CommandSpec::new(&self.path).args(args).run().await?;
        if out.success {
            return Ok(out);
        }
        let text = if out.stderr.trim().is_empty() {
            out.stdout
        } else {
            out.stderr
        };
        Err(AdbError::Failed(text.trim().to_owned()))
    }
}
