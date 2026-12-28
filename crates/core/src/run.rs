//! Running apps, and controlling apps that another process is running.

use flutterlink_adb::DeviceState;
use flutterlink_devices::Device;
use flutterlink_flutter::control::{self, ControlServer, SessionInfo};
use flutterlink_flutter::{
    Action, FlutterOption, FlutterSdk, Request, RunEnd, RunEvent, RunSession,
};
use flutterlink_process::system_env;
use flutterlink_projects::Project;
use serde::Serialize;
use tokio::sync::mpsc;

use crate::{Error, FlutterLink};

/// What to run, and where.
#[derive(Debug, Clone, Serialize)]
pub struct RunTarget {
    pub project: Project,
    pub device: Device,
}

/// How to run it.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Ports on this computer that the app reaches through `localhost`.
    pub reverse: Vec<u16>,
    /// More options for `flutter run`.
    pub flutter: Vec<FlutterOption>,
}

/// A session another process is running, after acting on it.
#[derive(Debug, Clone, Serialize)]
pub struct Controlled {
    pub action: Action,
    pub project: String,
    pub device: String,
}

/// Creates the channel through which a front end sends actions to a run.
pub fn run_channel() -> (mpsc::Sender<Request>, mpsc::Receiver<Request>) {
    mpsc::channel(8)
}

impl FlutterLink {
    /// Chooses the project and device, reconnecting the last used phone when no
    /// device is ready. Never guesses between several.
    pub async fn run_target(
        &self,
        project: Option<&str>,
        device: Option<&str>,
        options: &RunOptions,
    ) -> Result<RunTarget, Error> {
        let wanted = project;
        let project = flutterlink_projects::resolve(&self.store, wanted)?;
        let mut ready = self.devices().await?;
        if let Some(serial) = device {
            let device = ready
                .into_iter()
                .find_map(|d| d.through(serial))
                .ok_or_else(|| Error::DeviceNotReady(serial.to_owned()))?;
            return if device.state == DeviceState::Online {
                Ok(RunTarget { project, device })
            } else {
                Err(Error::DeviceNotReady(serial.to_owned()))
            };
        }
        ready.retain(|d| d.state == DeviceState::Online);
        if ready.is_empty() {
            if self.store.load_devices()?.is_empty() {
                return Err(Error::NoDevice);
            }
            ready.push(self.connect(None).await?.device);
        }
        if ready.len() > 1 {
            return Err(Error::SeveralDevices {
                devices: ready,
                project: wanted.map(str::to_owned),
                more_options: !options.reverse.is_empty() || !options.flutter.is_empty(),
            });
        }
        let device = ready.pop().ok_or(Error::NoDevice)?;
        Ok(RunTarget { project, device })
    }

    /// Runs an app until it ends. Actions arrive through `channel`, from the caller
    /// and from other FlutterLink processes.
    pub async fn run(
        &self,
        target: &RunTarget,
        options: &RunOptions,
        channel: (mpsc::Sender<Request>, mpsc::Receiver<Request>),
        mut on_event: impl FnMut(RunEvent),
    ) -> Result<RunEnd, Error> {
        let sdk = FlutterSdk::locate(&self.settings, &system_env)?;
        let serial = &target.device.serial;
        let ports = flutterlink_devices::reverse(&self.adb()?, serial, &options.reverse).await?;
        for port in &options.reverse {
            on_event(RunEvent::Progress {
                message: format!("localhost:{port} on the phone leads to this computer."),
            });
        }
        let end = self
            .run_session(&sdk, target, options, channel, &mut on_event)
            .await;
        let closed = ports.close().await;
        if closed.is_err() && matches!(end, Ok(RunEnd::AppEnded)) {
            on_event(RunEvent::Log {
                text: "The phone can no longer reach this computer through localhost. Reconnect it and run the same command again.".into(),
                error: true,
            });
        }
        end
    }

    async fn run_session(
        &self,
        sdk: &FlutterSdk,
        target: &RunTarget,
        options: &RunOptions,
        channel: (mpsc::Sender<Request>, mpsc::Receiver<Request>),
        on_event: impl FnMut(RunEvent),
    ) -> Result<RunEnd, Error> {
        let (sender, requests) = channel;
        let project = &target.project;
        let serial = &target.device.serial;
        let session = RunSession::start(&sdk.program(), &project.path, serial, &options.flutter)?;
        let server = ControlServer::open(
            &self.store.sessions_dir(),
            &project.name,
            &project.path,
            serial,
            sender,
        )
        .await
        .map_err(Error::Control)?;
        let end = session.drive(requests, on_event).await;
        server.close().await;
        Ok(end?)
    }

    /// Reloads, restarts or stops an app that another FlutterLink process runs.
    /// `wanted` is its project name or device, needed only when several run.
    pub async fn control(&self, action: Action, wanted: Option<&str>) -> Result<Controlled, Error> {
        let mut running = control::sessions(&self.store.sessions_dir()).await;
        if let Some(wanted) = wanted {
            running.retain(|s| s.project.eq_ignore_ascii_case(wanted) || s.device == wanted);
        }
        if running.len() > 1 {
            let label = |s: SessionInfo| format!("{} on {}", s.project, s.device);
            return Err(Error::SeveralRunning(
                running.into_iter().map(label).collect(),
            ));
        }
        let session = running.pop().ok_or(Error::NothingRunning)?;
        control::send(&session, action)
            .await
            .map_err(Error::Control)?
            .map_err(Error::ActionFailed)?;
        Ok(Controlled {
            action,
            project: session.project,
            device: session.device,
        })
    }
}
