//! The `run` command: keyboard and Ctrl+C in, events out.

use std::io::IsTerminal;

use flutterlink_core::{Action, Error, FlutterLink, Request, RunEnd, RunOptions, run_channel};
use tokio::sync::mpsc;

use crate::{keys, output};

pub async fn run(
    link: &FlutterLink,
    project: Option<&str>,
    device: Option<&str>,
    options: &RunOptions,
    json: bool,
) -> Result<RunEnd, Error> {
    let target = link.run_target(project, device, options).await?;
    output::progress(&format!(
        "Running {} on {}...",
        target.project.name,
        target.device.model.as_deref().unwrap_or("the device")
    ));
    let interactive = !json && std::io::stdin().is_terminal();
    let (sender, requests) = run_channel();
    // Kept until the run ends, then the terminal behaves normally again.
    let _single_keys = interactive.then(|| keys::listen(sender.clone()));
    stop_on_ctrl_c(sender.clone());
    let end = link
        .run(&target, options, (sender, requests), |event| {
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
