use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use flutterlink_process::{CommandSpec, ManagedProcess, ProcessError};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};

use crate::machine::{self, Action, Message};
use crate::options::FlutterOption;

/// How long Flutter may take to stop before it is ended by force.
const STOP_LIMIT: Duration = Duration::from_secs(10);
/// How long to keep reading output after Flutter exits. Its pipes can stay open
/// longer, because the Gradle daemon inherits them.
const DRAIN_LIMIT: Duration = Duration::from_millis(500);

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("Flutter could not start the app")]
    LaunchFailed {
        /// The `INSTALL_FAILED_*` code, when Android rejected the install.
        install_failure: Option<String>,
    },
}

/// What a running app reports to a front end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RunEvent {
    /// A step such as building or installing began.
    Progress { message: String },
    /// Output of the app or of Flutter itself.
    Log { text: String, error: bool },
    /// The app is running and accepts actions.
    Started,
    ActionDone {
        action: Action,
        milliseconds: u64,
        /// `None` on success.
        error: Option<String>,
    },
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunEnd {
    /// The user asked for it.
    Stopped,
    /// The app closed, or the device went away.
    AppEnded,
}

pub type ActionResult = Result<(), String>;

/// An action, and where to send its result.
#[derive(Debug)]
pub struct Request {
    pub action: Action,
    pub reply: Option<oneshot::Sender<ActionResult>>,
}

impl From<Action> for Request {
    fn from(action: Action) -> Self {
        Self {
            action,
            reply: None,
        }
    }
}

struct Pending {
    action: Action,
    since: Instant,
    reply: Option<oneshot::Sender<ActionResult>>,
}

/// One `flutter run`.
pub struct RunSession {
    process: ManagedProcess,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Message>,
    app_id: Option<String>,
    started: bool,
    next_id: u64,
    pending: HashMap<u64, Pending>,
    stop_deadline: Option<Instant>,
    stopping: bool,
    install_failure: Option<String>,
}

impl RunSession {
    /// Starts `flutter run` for a project on one device, with the user's `options`.
    pub fn start(
        flutter: &Path,
        project: &Path,
        device: &str,
        options: &[FlutterOption],
    ) -> Result<Self, RunError> {
        let mut process = CommandSpec::new(flutter)
            .args(["run", "--machine", "-d", device])
            .args(options.iter().map(FlutterOption::as_str))
            .current_dir(project)
            .spawn()?;
        let (sender, lines) = mpsc::channel(256);
        if let Some(stdout) = process.take_stdout() {
            forward(stdout, sender.clone(), machine::parse);
        }
        if let Some(stderr) = process.take_stderr() {
            forward(stderr, sender, |line| Message::Log {
                text: line.trim_end().to_owned(),
                error: true,
            });
        }
        Ok(Self {
            stdin: process.take_stdin(),
            process,
            lines,
            app_id: None,
            started: false,
            next_id: 1,
            pending: HashMap::new(),
            stop_deadline: None,
            stopping: false,
            install_failure: None,
        })
    }

    /// Runs until the app ends, handling `requests` and reporting events.
    pub async fn drive(
        mut self,
        mut requests: mpsc::Receiver<Request>,
        mut on_event: impl FnMut(RunEvent),
    ) -> Result<RunEnd, RunError> {
        let mut drain_until = None;
        loop {
            // The deadline is only polled when it is set.
            let deadline = drain_until.or(self.stop_deadline);
            tokio::select! {
                message = self.lines.recv() => match message {
                    Some(message) => self.handle(message, &mut on_event),
                    None => break,
                },
                Some(request) = requests.recv() => self.act(request, &mut on_event).await,
                _ = self.process.wait(), if drain_until.is_none() => {
                    drain_until = Some(Instant::now() + DRAIN_LIMIT);
                }
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    if drain_until.is_some() {
                        break;
                    }
                    self.stop_deadline = None;
                    let _ = self.process.kill_tree();
                }
            }
        }
        let _ = self.process.wait().await;

        for (_, pending) in self.pending.drain() {
            let result = match pending.action {
                Action::Stop => Ok(()),
                _ => Err("the app ended".to_owned()),
            };
            answer(pending.reply, result);
        }
        match (self.stopping, self.started) {
            (true, _) => Ok(RunEnd::Stopped),
            (false, true) => Ok(RunEnd::AppEnded),
            (false, false) => Err(RunError::LaunchFailed {
                install_failure: self.install_failure,
            }),
        }
    }

    fn handle(&mut self, message: Message, on_event: &mut impl FnMut(RunEvent)) {
        match message {
            Message::AppStart { app_id } => self.app_id = Some(app_id),
            Message::AppStarted => {
                self.started = true;
                on_event(RunEvent::Started);
            }
            Message::Progress(message) => on_event(RunEvent::Progress { message }),
            Message::Log { text, error } => {
                if self.install_failure.is_none() {
                    self.install_failure = install_failure(&text);
                }
                on_event(RunEvent::Log { text, error });
            }
            Message::Response { id, result } => {
                let Some(pending) = self.pending.remove(&id) else {
                    return;
                };
                if pending.action == Action::Stop && result.is_ok() {
                    // Answered when Flutter has really exited.
                    self.pending.insert(id, pending);
                    return;
                }
                finish(pending, result, on_event);
            }
            Message::Ignored => {}
        }
    }

    async fn act(&mut self, request: Request, on_event: &mut impl FnMut(RunEvent)) {
        let Request { action, reply } = request;
        let pending = Pending {
            action,
            since: Instant::now(),
            reply,
        };
        let id = self.next_id;
        self.next_id += 1;

        if action == Action::Stop {
            if self.stopping {
                // Asked twice: stop waiting politely.
                let _ = self.process.kill_tree();
            }
            self.stopping = true;
            self.stop_deadline
                .get_or_insert_with(|| Instant::now() + STOP_LIMIT);
        }
        if self.started
            && let (Some(app), Some(stdin)) = (&self.app_id, &mut self.stdin)
        {
            let line = machine::request(id, app, action);
            if stdin.write_all(line.as_bytes()).await.is_ok() && stdin.flush().await.is_ok() {
                self.pending.insert(id, pending);
                return;
            }
        }
        if action == Action::Stop {
            // Still building: Flutter shuts down when its input closes.
            self.stdin = None;
            self.pending.insert(id, pending);
        } else {
            finish(pending, Err("the app is still starting".into()), on_event);
        }
    }
}

/// Finds a code such as `INSTALL_FAILED_INSUFFICIENT_STORAGE` in a log line.
fn install_failure(text: &str) -> Option<String> {
    let start = text.find("INSTALL_FAILED_")?;
    let code = &text[start..];
    let end = code
        .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
        .unwrap_or(code.len());
    Some(code[..end].to_owned())
}

fn finish(pending: Pending, result: ActionResult, on_event: &mut impl FnMut(RunEvent)) {
    on_event(RunEvent::ActionDone {
        action: pending.action,
        milliseconds: pending.since.elapsed().as_millis().try_into().unwrap_or(0),
        error: result.clone().err(),
    });
    answer(pending.reply, result);
}

fn answer(reply: Option<oneshot::Sender<ActionResult>>, result: ActionResult) {
    if let Some(reply) = reply {
        // The asker may have given up; that is fine.
        let _ = reply.send(result);
    }
}

fn forward(
    source: impl AsyncRead + Unpin + Send + 'static,
    sender: mpsc::Sender<Message>,
    parse: impl Fn(&str) -> Message + Send + 'static,
) {
    tokio::spawn(async move {
        let mut source = BufReader::new(source);
        let mut line = Vec::new();
        // Bytes, not `lines()`: that stops at the first invalid UTF-8.
        while let Ok(1..) = source.read_until(b'\n', &mut line).await {
            let message = parse(&String::from_utf8_lossy(&line));
            line.clear();
            if sender.send(message).await.is_err() {
                break;
            }
        }
    });
}
