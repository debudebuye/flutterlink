//! Lets another FlutterLink process act on a running session.
//!
//! The session listens on loopback and writes its port and a random token to a file
//! only the user can read. The only thing a client can send is an [`Action`].

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;

use crate::{Action, ActionResult, Request};

const MAX_REQUEST: u64 = 1024;

/// A running app that other processes can control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub project: String,
    pub path: PathBuf,
    pub device: String,
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Call {
    token: String,
    action: Action,
}

/// Listens until [`close`](Self::close) is called.
pub struct ControlServer {
    file: PathBuf,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl ControlServer {
    pub async fn open(
        dir: &Path,
        project: &str,
        path: &Path,
        device: &str,
        requests: mpsc::Sender<Request>,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        let info = SessionInfo {
            project: project.to_owned(),
            path: path.to_path_buf(),
            device: device.to_owned(),
            port: listener.local_addr()?.port(),
            token: random.iter().map(|byte| format!("{byte:02x}")).collect(),
        };
        let file = dir.join(format!("{}.json", info.port));
        write_private(&file, &serde_json::to_vec(&info)?)?;
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(listener, info.token, requests, stopped));
        Ok(Self { file, stop, task })
    }

    /// Stops listening, after giving final answers a moment to be delivered.
    pub async fn close(self) {
        let _ = fs::remove_file(&self.file);
        let _ = self.stop.send(());
        let _ = timeout(Duration::from_secs(1), self.task).await;
    }
}

async fn serve(
    listener: TcpListener,
    token: String,
    requests: mpsc::Sender<Request>,
    mut stopped: oneshot::Receiver<()>,
) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            Ok((stream, _)) = listener.accept() => {
                clients.spawn(answer(stream, token.clone(), requests.clone()));
            }
            Some(_) = clients.join_next() => {}
        }
    }
    while clients.join_next().await.is_some() {}
}

async fn answer(mut stream: TcpStream, token: String, requests: mpsc::Sender<Request>) {
    let (read, mut write) = stream.split();
    let mut line = String::new();
    let mut read = BufReader::new(read.take(MAX_REQUEST));
    let received = timeout(Duration::from_secs(5), read.read_line(&mut line)).await;
    // A wrong token gets no answer at all.
    let Ok(Ok(_)) = received else { return };
    let Ok(call) = serde_json::from_str::<Call>(&line) else {
        return;
    };
    if !same_token(&call.token, &token) {
        return;
    }
    let (reply, result) = oneshot::channel();
    let request = Request {
        action: call.action,
        reply: Some(reply),
    };
    let result: ActionResult = match requests.send(request).await {
        Ok(()) => result.await.unwrap_or_else(|_| Err("the app ended".into())),
        Err(_) => Err("the app ended".into()),
    };
    if let Ok(mut json) = serde_json::to_vec(&result) {
        json.push(b'\n');
        let _ = write.write_all(&json).await;
        let _ = write.shutdown().await;
    }
}

/// Takes the same time wherever the first difference is.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |all, (a, b)| all | (a ^ b))
            == 0
}

/// Lists sessions that are still running, and removes files left by a crash.
pub async fn sessions(dir: &Path) -> Vec<SessionInfo> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let info = fs::read(entry.path())
            .ok()
            .and_then(|json| serde_json::from_slice::<SessionInfo>(&json).ok());
        let Some(info) = info else { continue };
        if connect(info.port).await.is_ok() {
            found.push(info);
        } else {
            let _ = fs::remove_file(entry.path());
        }
    }
    found.sort_by(|a, b| a.project.cmp(&b.project));
    found
}

/// Sends an action and waits for its result.
pub async fn send(session: &SessionInfo, action: Action) -> io::Result<ActionResult> {
    let mut stream = connect(session.port).await?;
    let mut call = serde_json::to_vec(&Call {
        token: session.token.clone(),
        action,
    })?;
    call.push(b'\n');
    stream.write_all(&call).await?;
    let mut answer = String::new();
    timeout(
        Duration::from_secs(90),
        BufReader::new(stream).read_line(&mut answer),
    )
    .await??;
    Ok(serde_json::from_str(&answer)?)
}

async fn connect(port: u16) -> io::Result<TcpStream> {
    timeout(
        Duration::from_secs(2),
        TcpStream::connect(("127.0.0.1", port)),
    )
    .await?
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = fs::File::options();
    options.write(true).create(true).truncate(true);
    // On Windows the per-user configuration folder is already private.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}
