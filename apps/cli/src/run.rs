//! The `run` command: keyboard and Ctrl+C in, events out.

use std::io::IsTerminal;
use std::thread;

use flutterlink_core::{Action, Error, FlutterLink, Request, RunEnd, run_channel};
use tokio::sync::mpsc;

use crate::output;

pub async fn run(
    link: &FlutterLink,
    project: Option<&str>,
    device: Option<&str>,
    json: bool,
) -> Result<RunEnd, Error> {
    let target = link.run_target(project, device).await?;
    output::progress(&format!(
        "Running {} on {}...",
        target.project.name,
        target.device.model.as_deref().unwrap_or("the device")
    ));
    let interactive = !json && std::io::stdin().is_terminal();
    let (sender, requests) = run_channel();
    if interactive {
        read_keyboard(sender.clone());
    }
    stop_on_ctrl_c(sender.clone());
    let end = link
        .run(&target, (sender, requests), |event| {
            if json {
                output::json_line(&event);
            } else {
                output::run_event(&event, interactive);
            }
        })
        .await?;
    if json {
        output::json_line(&serde_json::json!({ "event": "ended", "reason": end }));
    } else {
        output::run_end(end);
    }
    Ok(end)
}

/// Reads a letter followed by Enter. A plain thread, because a blocked read would
/// otherwise keep the program from exiting.
fn read_keyboard(sender: mpsc::Sender<Request>) {
    thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let action = match line.trim() {
                "r" => Action::Reload,
                "R" => Action::Restart,
                "q" => Action::Stop,
                "" => continue,
                _ => {
                    output::progress(output::KEYS);
                    continue;
                }
            };
            if sender.blocking_send(action.into()).is_err() {
                break;
            }
        }
    });
}

/// The first Ctrl+C stops the app properly; a second one ends it by force.
fn stop_on_ctrl_c(sender: mpsc::Sender<Request>) {
    tokio::spawn(async move {
        while tokio::signal::ctrl_c().await.is_ok() {
            output::progress("Stopping...");
            if sender.send(Action::Stop.into()).await.is_err() {
                break;
            }
        }
    });
}
