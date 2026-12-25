//! Runs external programs from an argument list and locates installed tools.
//!
//! Nothing here goes through a shell, so arguments are never re-interpreted.

mod locate;
mod managed;
#[cfg(windows)]
mod std_handles;

pub use locate::{EnvLookup, Located, ToolSource, find_on_path, system_env};
pub use managed::ManagedProcess;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("could not start {}: {source}", program.display())]
    Start { program: PathBuf, source: io::Error },
    #[error("{} did not finish within {} seconds", program.display(), timeout.as_secs())]
    Timeout { program: PathBuf, timeout: Duration },
}

/// A program to run to completion.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    program: PathBuf,
    args: Vec<OsString>,
    dir: Option<PathBuf>,
    timeout: Duration,
}

/// Captured result of a finished program. Invalid UTF-8 is replaced.
#[derive(Debug, Clone)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl CommandSpec {
    pub fn new(program: impl AsRef<Path>) -> Self {
        Self {
            program: program.as_ref().to_path_buf(),
            args: Vec::new(),
            dir: None,
            timeout: Duration::from_secs(15),
        }
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets the working directory.
    pub fn current_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.dir = Some(dir.into());
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn command(&self) -> Command {
        #[cfg(windows)]
        std_handles::keep_private();
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        if let Some(dir) = &self.dir {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW, for the desktop app
        command
    }

    /// Runs the program and captures its output.
    ///
    /// On timeout only the direct child is killed. That is deliberate: `adb` may
    /// have just started the shared ADB server, which other tools rely on.
    pub async fn run(self) -> Result<Output, ProcessError> {
        let mut command = self.command();
        command.stdin(Stdio::null()).kill_on_drop(true);

        match tokio::time::timeout(self.timeout, command.output()).await {
            Err(_) => Err(ProcessError::Timeout {
                program: self.program,
                timeout: self.timeout,
            }),
            Ok(Err(source)) => Err(ProcessError::Start {
                program: self.program,
                source,
            }),
            Ok(Ok(out)) => Ok(Output {
                success: out.status.success(),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    fn sleeper() -> CommandSpec {
        CommandSpec::new("ping").args(["-n", "30", "127.0.0.1"])
    }
    #[cfg(unix)]
    fn sleeper() -> CommandSpec {
        CommandSpec::new("sleep").args(["30"])
    }

    #[tokio::test]
    async fn missing_program_is_a_start_error() {
        let result = CommandSpec::new("flutterlink-no-such-program").run().await;
        assert!(matches!(result, Err(ProcessError::Start { .. })));
    }

    #[tokio::test]
    async fn slow_program_times_out() {
        let started = std::time::Instant::now();
        let result = sleeper().timeout(Duration::from_millis(300)).run().await;
        assert!(matches!(result, Err(ProcessError::Timeout { .. })));
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
