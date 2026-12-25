mod output;
mod prompt;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use flutterlink_core::{Endpoint, Error, FlutterLink, PairingCode};

/// Android devices and Flutter projects from one command line.
#[derive(Parser)]
#[command(name = "flutterlink", version, arg_required_else_help = true)]
struct Cli {
    /// Print machine-readable JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check that Flutter, the Android SDK and ADB are ready
    Doctor,
    /// List connected Android devices
    Devices,
    /// Pair with a phone over Wi-Fi (Android 11 or newer), then connect to it
    ///
    /// On the phone, open Developer options > Wireless debugging > Pair device
    /// with pairing code, and keep that screen open.
    Pair {
        /// Address on the pairing screen; found automatically when omitted
        #[arg(value_name = "IP:PORT")]
        address: Option<Endpoint>,
        /// The 6-digit code on the pairing screen; asked for when omitted
        #[arg(long)]
        code: Option<PairingCode>,
    },
    /// Connect to a paired phone over Wi-Fi
    Connect {
        /// Address on the main Wireless debugging screen; the last used phone
        /// when omitted
        #[arg(value_name = "IP:PORT")]
        address: Option<Endpoint>,
    },
    /// Disconnect a Wi-Fi device
    Disconnect {
        /// Serial shown by `flutterlink devices`; optional when only one is connected
        serial: Option<String>,
    },
    /// Restart the ADB server when phones on the network are not found
    ///
    /// Drops all wireless connections, including those of other tools.
    RestartAdb,
    /// List Flutter projects, searching your user folder the first time
    Projects {
        /// Search again for new projects
        #[arg(long)]
        scan: bool,
    },
    /// Add or select a Flutter project
    #[command(subcommand)]
    Project(ProjectCommand),
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// Add a project from any folder
    Add {
        #[arg(default_value = ".")]
        folder: PathBuf,
    },
    /// Choose the active project
    Select {
        /// Project name or folder
        project: String,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(code) => code,
        Err(error) => {
            output::error(&error);
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode, Error> {
    let link = FlutterLink::open()?;
    let json = cli.json;
    match cli.command {
        Command::Doctor => {
            let report = link.doctor().await;
            output::show(json, &report, output::report);
            if report.has_errors() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Devices => {
            output::show(json, &link.devices().await?, |d| output::devices(d));
        }
        Command::Pair { address, code } => {
            let address = match address {
                Some(address) => address,
                None => {
                    output::progress("Looking for a phone with its pairing screen open...");
                    link.find_pairing_endpoint().await?
                }
            };
            let code = match code {
                Some(code) => code,
                None => match prompt::pairing_code(&address) {
                    Ok(code) => code,
                    Err(message) => {
                        output::usage_error(&message);
                        return Ok(ExitCode::from(2));
                    }
                },
            };
            output::progress(&format!("Pairing with {address}..."));
            output::show(json, &link.pair(&address, &code).await?, output::paired);
        }
        Command::Connect { address } => {
            output::progress("Connecting...");
            let connected = link.connect(address.as_ref()).await?;
            output::show(json, &connected, output::connected);
        }
        Command::Disconnect { serial } => {
            let serial = link.disconnect(serial.as_deref()).await?;
            output::show(json, &serial, |s| output::disconnected(s));
        }
        Command::RestartAdb => {
            link.restart_adb().await?;
            output::progress("ADB server restarted.");
        }
        Command::Projects { scan } => {
            output::progress("Reading projects...");
            output::show(json, &link.projects(scan).await?, output::projects);
        }
        Command::Project(ProjectCommand::Add { folder }) => {
            output::show(json, &link.add_project(&folder)?, |p| {
                output::project("Added", p)
            });
        }
        Command::Project(ProjectCommand::Select { project }) => {
            let project = link.select_project(&project)?;
            output::show(json, &project, |p| output::project("Active project:", p));
        }
    }
    Ok(ExitCode::SUCCESS)
}
