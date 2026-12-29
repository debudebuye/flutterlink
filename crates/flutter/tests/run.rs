use std::path::Path;
use std::time::{Duration, Instant};

use flutterlink_flutter::control::{ControlServer, send, sessions};
use flutterlink_flutter::{Action, Request, RunEnd, RunError, RunEvent, RunSession};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

fn start(device: &str) -> RunSession {
    let program = Path::new(env!("CARGO_BIN_EXE_fake_flutter"));
    RunSession::start(program, Path::new("."), device, &[]).unwrap()
}

#[tokio::test]
async fn reports_events_and_reload_results() {
    let (sender, requests) = mpsc::channel(8);
    let mut events = Vec::new();
    let end = start("ok")
        .drive(requests, |event| {
            let next = match &event {
                RunEvent::Started => Some(Action::Reload),
                RunEvent::ActionDone { action, .. } => Some(match action {
                    Action::Reload => Action::Restart,
                    _ => Action::Stop,
                }),
                _ => None,
            };
            if let Some(action) = next {
                sender.try_send(action.into()).unwrap();
            }
            events.push(event);
        })
        .await
        .unwrap();

    assert_eq!(end, RunEnd::Stopped);
    assert!(events.contains(&RunEvent::Progress {
        message: "Building...".into()
    }));
    let errors: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RunEvent::ActionDone { action, error, .. } => Some((*action, error.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(
        errors,
        [
            (Action::Reload, Some("Syntax error")),
            (Action::Restart, None)
        ]
    );
}

#[tokio::test]
async fn failed_launch_is_an_error_with_its_output() {
    let (_sender, requests) = mpsc::channel(1);
    let mut errors = Vec::new();
    let result = start("fails")
        .drive(requests, |event| {
            if let RunEvent::Log { text, error: true } = event {
                errors.push(text);
            }
        })
        .await;
    assert!(matches!(
        result,
        Err(RunError::LaunchFailed {
            install_failure: None
        })
    ));
    assert_eq!(errors, ["Gradle task failed"]);
}

#[tokio::test]
async fn failed_launch_names_the_install_failure() {
    let (_sender, requests) = mpsc::channel(1);
    let result = start("no-space").drive(requests, |_| {}).await;
    let Err(RunError::LaunchFailed { install_failure }) = result else {
        panic!("{result:?}");
    };
    assert_eq!(
        install_failure.as_deref(),
        Some("INSTALL_FAILED_INSUFFICIENT_STORAGE")
    );
}

#[tokio::test]
async fn can_stop_while_building_but_not_reload() {
    let (sender, requests) = mpsc::channel(8);
    sender.send(Action::Reload.into()).await.unwrap();
    sender.send(Action::Stop.into()).await.unwrap();
    let mut refused = false;
    let started = Instant::now();
    let end = start("slow")
        .drive(requests, |event| {
            refused |= matches!(event, RunEvent::ActionDone { error: Some(_), .. });
        })
        .await
        .unwrap();
    assert_eq!(end, RunEnd::Stopped);
    assert!(refused);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn stopping_twice_ends_a_stubborn_app_by_force() {
    let (sender, requests) = mpsc::channel(8);
    let started = Instant::now();
    let end = start("stubborn")
        .drive(requests, |event| {
            if event == RunEvent::Started {
                sender.try_send(Action::Stop.into()).unwrap();
                sender.try_send(Action::Stop.into()).unwrap();
            }
        })
        .await
        .unwrap();
    assert_eq!(end, RunEnd::Stopped);
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[tokio::test]
async fn another_process_can_control_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let (sender, requests) = mpsc::channel(8);
    let server = ControlServer::open(dir.path(), "app", Path::new("p"), "phone", sender.clone())
        .await
        .unwrap();
    let (ready, started) = tokio::sync::oneshot::channel();
    let mut ready = Some(ready);
    let running = tokio::spawn(start("ok").drive(requests, move |event| {
        if event == RunEvent::Started {
            ready.take().unwrap().send(()).unwrap();
        }
    }));
    started.await.unwrap();

    let found = sessions(dir.path()).await;
    assert_eq!(found.len(), 1);
    assert_eq!(
        send(&found[0], Action::Reload).await.unwrap(),
        Err("Syntax error".into())
    );
    assert_eq!(send(&found[0], Action::Restart).await.unwrap(), Ok(()));
    assert_eq!(send(&found[0], Action::Stop).await.unwrap(), Ok(()));
    assert_eq!(running.await.unwrap().unwrap(), RunEnd::Stopped);
    server.close().await;
    assert!(sessions(dir.path()).await.is_empty());
}

#[tokio::test]
async fn a_wrong_token_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let (sender, mut requests) = mpsc::channel::<Request>(8);
    let _server = ControlServer::open(dir.path(), "app", Path::new("p"), "phone", sender)
        .await
        .unwrap();
    let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
    let port: u16 = file
        .unwrap()
        .path()
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();

    for body in [r#"{"token":"wrong","action":"stop"}"#, "nonsense"] {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream
            .write_all(format!("{body}\n").as_bytes())
            .await
            .unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer).await;
        assert!(answer.is_empty());
    }
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn files_of_crashed_sessions_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let stale = dir.path().join("1.json");
    std::fs::write(
        &stale,
        r#"{"project":"a","path":"p","device":"d","port":1,"token":"x"}"#,
    )
    .unwrap();
    assert!(sessions(dir.path()).await.is_empty());
    assert!(!stale.exists());
}

#[tokio::test]
async fn passes_the_users_options_to_flutter() {
    let (_sender, requests) = mpsc::channel(1);
    let options = ["--flavor", "dev", "--dart-define=A=http://localhost:3000"]
        .map(|option| option.parse().unwrap());
    let program = Path::new(env!("CARGO_BIN_EXE_fake_flutter"));
    let mut output = Vec::new();
    let _ = RunSession::start(program, Path::new("."), "fails", &options)
        .unwrap()
        .drive(requests, |event| {
            if let RunEvent::Log { text, .. } = event {
                output.push(text);
            }
        })
        .await;
    let expected = "Started with run --machine -d fails \
                    --flavor dev --dart-define=A=http://localhost:3000";
    assert!(output.iter().any(|line| line == expected), "{output:?}");
}
