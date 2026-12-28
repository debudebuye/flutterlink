#[cfg(windows)]
mod double_click;
mod keys;
mod output;
mod prompt;
mod run;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use flutterlink_core::{
    Action, Endpoint, Error, FlutterLink, FlutterOption, PairingCode, RunOptions, Update,
};
use tokio::task::JoinHandle;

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
    ///
    /// Pairing is needed once. If the phone is already paired, use `connect`.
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
    #[command(args_conflicts_with_subcommands = true, arg_required_else_help = true)]
    Project {
        /// Number, name or folder to make active, the same as `project select`
        project: Option<String>,
        #[command(subcommand)]
        command: Option<ProjectCommand>,
    },
    /// Run a Flutter app on a connected device
    ///
    /// Uses the project in the current folder, or the active project.
    Run {
        /// Number from `flutterlink projects`, name or folder
        #[arg(short, long)]
        project: Option<String>,
        /// Device serial; optional when only one is connected
        #[arg(short, long)]
        device: Option<String>,
        /// Let the app reach a server on this computer at localhost:PORT; can be repeated
        #[arg(long, value_name = "PORT", value_parser = clap::value_parser!(u16).range(1..))]
        reverse: Vec<u16>,
        /// Options for `flutter run`, such as `-- --flavor dev`
        #[arg(last = true, value_name = "FLUTTER OPTIONS")]
        flutter: Vec<FlutterOption>,
    },
    /// Hot reload the running app, keeping its state
    Reload {
        /// Project name or device serial; needed only when several apps run
        app: Option<String>,
    },
    /// Hot restart the running app with fresh state
    Restart {
        /// Project name or device serial; needed only when several apps run
        app: Option<String>,
    },
    /// Stop the running app
    Stop {
        /// Project name or device serial; needed only when several apps run
        app: Option<String>,
    },
    /// Show the installed version and where it is
    Version,
    /// Update FlutterLink to the latest version from GitHub
    Update {
        /// Only say whether a newer version exists
        #[arg(long)]
        check: bool,
    },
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
        /// Number from `flutterlink projects`, name or folder
        project: String,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    #[cfg(windows)]
    if std::env::args_os().len() < 2 && double_click::detected() {
        double_click::explain();
        return ExitCode::SUCCESS;
    }
    let cli = Cli::parse();
    let mut notice = None;
    let code = match execute(cli, &mut notice).await {
        Ok(code) => code,
        Err(error) => {
            output::error(&error);
            ExitCode::FAILURE
        }
    };
    if let Some(notice) = notice {
        show_notice(notice).await;
    }
    code
}

/// Looks for a new version while the command works. Only for people: scripts and
/// pipes neither see it nor wait for it.
fn start_notice(link: &FlutterLink, json: bool) -> Option<JoinHandle<Option<Update>>> {
    let watched = std::io::stdout().is_terminal() && std::io::stderr().is_terminal();
    (watched && !json).then(|| tokio::spawn(link.update_notice()))
}

async fn show_notice(notice: JoinHandle<Option<Update>>) {
    // The command is done, so do not keep the user waiting for long. A check often
    // takes two seconds; one that is cut off is tried again an hour later.
    if let Ok(Ok(Some(update))) = tokio::time::timeout(Duration::from_secs(4), notice).await {
        output::update_notice(&update);
    }
}

async fn control(
    link: &FlutterLink,
    action: Action,
    app: Option<String>,
    json: bool,
) -> Result<(), Error> {
    let done = link.control(action, app.as_deref()).await?;
    output::show(json, &done, output::controlled);
    Ok(())
}

async fn update(check_only: bool, json: bool) -> Result<(), Error> {
    output::progress("Checking for a new version...");
    let mut update = flutterlink_core::check_update().await?;
    if update.available && !check_only {
        output::progress(&format!("Downloading {}...", update.latest));
        update = flutterlink_core::install_update(update).await?;
    }
    output::show(json, &update, output::update);
    Ok(())
}

async fn execute(
    cli: Cli,
    notice: &mut Option<JoinHandle<Option<Update>>>,
) -> Result<ExitCode, Error> {
    let json = cli.json;
    // These work even when the settings are damaged.
    match cli.command {
        Command::Version => {
            output::show(json, &flutterlink_core::installed(), output::version);
            return Ok(ExitCode::SUCCESS);
        }
        Command::Update { check } => {
            update(check, json).await?;
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let link = FlutterLink::open()?;
    *notice = start_notice(&link, json);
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
            output::show(json, &link.projects(scan).await?, |list| {
                output::projects(list, scan)
            });
        }
        Command::Run {
            project,
            device,
            reverse,
            flutter,
        } => {
            let options = RunOptions { reverse, flutter };
            run::run(&link, project.as_deref(), device.as_deref(), &options, json).await?;
        }
        Command::Reload { app } => control(&link, Action::Reload, app, json).await?,
        Command::Restart { app } => control(&link, Action::Restart, app, json).await?,
        Command::Stop { app } => control(&link, Action::Stop, app, json).await?,
        Command::Project {
            command: Some(ProjectCommand::Add { folder }),
            ..
        } => {
            output::show(json, &link.add_project(&folder)?, |p| {
                output::project("Added", p)
            });
        }
        Command::Project {
            command: Some(ProjectCommand::Select { project }),
            ..
        }
        | Command::Project {
            project: Some(project),
            command: None,
        } => {
            let project = link.select_project(&project)?;
            output::show(json, &project, |p| output::project("Active project:", p));
        }
        // Clap shows the help instead when nothing is given.
        Command::Project { .. } => {}
        Command::Version | Command::Update { .. } => unreachable!("handled above"),
    }
    Ok(ExitCode::SUCCESS)
}
