use std::io;
use std::process::{ExitStatus, Stdio};

use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout};

use crate::{CommandSpec, ProcessError};

/// A long-running program with piped input and output.
///
/// Dropping it closes the program's stdin but does not end it.
#[derive(Debug)]
pub struct ManagedProcess {
    child: Child,
    tree: tree::Tree,
}

impl CommandSpec {
    /// Starts the program and returns while it is running. The timeout is ignored.
    pub fn spawn(self) -> Result<ManagedProcess, ProcessError> {
        let mut command = self.command();
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Away from the terminal's own group, so Ctrl+C reaches only us and we can
        // stop the program properly. Windows gets this from CREATE_NO_WINDOW.
        #[cfg(unix)]
        command.process_group(0);
        let start = |source| ProcessError::Start {
            program: self.program.clone(),
            source,
        };
        let child = command.spawn().map_err(start)?;
        let tree = tree::Tree::of(&child).map_err(start)?;
        Ok(ManagedProcess { child, tree })
    }
}

impl ManagedProcess {
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// Waits for the program itself, not for anything it started.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.child.wait().await
    }

    /// Ends the program and everything it started, without asking.
    pub fn kill_tree(&mut self) -> io::Result<()> {
        self.tree.kill()
    }
}

#[cfg(windows)]
mod tree {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null;

    use tokio::process::Child;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };

    /// A job object: Windows keeps every later descendant in it.
    ///
    /// It does not kill on close, so helpers meant to outlive a run, such as the
    /// Gradle daemon, survive a normal stop.
    #[derive(Debug)]
    pub struct Tree(OwnedHandle);

    impl Tree {
        pub fn of(child: &Child) -> io::Result<Self> {
            // SAFETY: null arguments ask for an unnamed job with default security.
            let job = unsafe { CreateJobObjectW(null(), null()) };
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `job` is a valid handle that nothing else owns.
            let job = unsafe { OwnedHandle::from_raw_handle(job) };
            if let Some(process) = child.raw_handle() {
                // SAFETY: both handles are open for the duration of the call.
                if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(Self(job))
        }

        pub fn kill(&self) -> io::Result<()> {
            // SAFETY: the job handle is owned by `self`.
            if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
}

#[cfg(unix)]
mod tree {
    use std::io;

    use tokio::process::Child;

    /// The process group whose leader is the program we started.
    #[derive(Debug)]
    pub struct Tree(Option<libc::pid_t>);

    impl Tree {
        pub fn of(child: &Child) -> io::Result<Self> {
            Ok(Self(child.id().and_then(|id| id.try_into().ok())))
        }

        pub fn kill(&self) -> io::Result<()> {
            let Some(group) = self.0 else { return Ok(()) };
            // SAFETY: plain system call; the group was created for our child.
            if unsafe { libc::killpg(group, libc::SIGKILL) } != 0 {
                let error = io::Error::last_os_error();
                // macOS answers EPERM when only finished processes are left. Ours all
                // run as the same user, so it cannot mean a missing permission.
                let gone = match error.raw_os_error() {
                    Some(libc::ESRCH) => true,
                    Some(libc::EPERM) => cfg!(target_os = "macos"),
                    _ => false,
                };
                if !gone {
                    return Err(error);
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    use crate::CommandSpec;

    /// A shell that starts a long-running child of its own.
    fn nested() -> CommandSpec {
        if cfg!(windows) {
            CommandSpec::new("cmd").args(["/c", "echo ready& ping -n 60 127.0.0.1"])
        } else {
            CommandSpec::new("sh").args(["-c", "echo ready; sleep 60; true"])
        }
    }

    #[tokio::test]
    async fn killing_ends_grandchildren_too() {
        let mut process = nested().spawn().unwrap();
        let mut stdout = BufReader::new(process.take_stdout().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).await.unwrap();
        assert!(line.starts_with("ready"));
        tokio::time::sleep(Duration::from_millis(300)).await;

        process.kill_tree().unwrap();
        process.wait().await.unwrap();
        // The pipe only closes when the grandchild, which holds it too, is gone.
        let mut rest = Vec::new();
        let closed = tokio::time::timeout(Duration::from_secs(10), stdout.read_to_end(&mut rest));
        closed.await.expect("grandchild still running").unwrap();
    }
}
