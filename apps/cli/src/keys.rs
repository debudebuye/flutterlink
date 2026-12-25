//! Single key presses for the `run` command, without Enter.

use std::io::{self, Read};
use std::thread;

use flutterlink_core::{Action, Request};
use tokio::sync::{mpsc, oneshot};

use crate::output;

/// Reads keys until the run ends. A plain thread, because a blocked read would
/// otherwise keep the program from exiting.
///
/// Dropping the result gives the terminal its normal behaviour back. If single
/// keys cannot be switched on, a letter followed by Enter still works.
pub fn listen(sender: mpsc::Sender<Request>) -> Option<terminal::SingleKeys> {
    let single = terminal::SingleKeys::on_stdin().ok();
    thread::spawn(move || {
        let mut keys = Keys::default();
        for key in io::stdin().lock().bytes().map_while(Result::ok) {
            if key == b'?' {
                output::progress(output::KEYS);
            }
            if let Some(request) = keys.press(key)
                && sender.blocking_send(request).is_err()
            {
                break;
            }
        }
    });
    single
}

/// Turns key presses into requests. A key that is held down repeats, so extra
/// presses are dropped while an action is still going on.
#[derive(Default)]
struct Keys {
    running: Option<oneshot::Receiver<Result<(), String>>>,
    stopping: bool,
}

impl Keys {
    fn press(&mut self, key: u8) -> Option<Request> {
        let action = match key {
            b'r' => Action::Reload,
            b'R' => Action::Restart,
            b'q' | b'Q' => Action::Stop,
            _ => return None,
        };
        // A second stop request would end the app by force.
        if self.stopping {
            return None;
        }
        if action == Action::Stop {
            self.stopping = true;
            return Some(action.into());
        }
        if let Some(running) = &mut self.running
            && running.try_recv() == Err(oneshot::error::TryRecvError::Empty)
        {
            return None;
        }
        let (reply, running) = oneshot::channel();
        self.running = Some(running);
        Some(Request {
            action,
            reply: Some(reply),
        })
    }
}

#[cfg(unix)]
mod terminal {
    use std::io;
    use std::os::fd::RawFd;

    /// Delivers each key at once and unseen, until dropped. Ctrl+C keeps working.
    pub struct SingleKeys {
        terminal: RawFd,
        before: libc::termios,
    }

    impl SingleKeys {
        pub fn on_stdin() -> io::Result<Self> {
            Self::on(libc::STDIN_FILENO)
        }

        pub(super) fn on(terminal: RawFd) -> io::Result<Self> {
            // SAFETY: termios is plain data, and tcgetattr fills it on success.
            let before = unsafe {
                let mut state = std::mem::zeroed();
                if libc::tcgetattr(terminal, &mut state) != 0 {
                    return Err(io::Error::last_os_error());
                }
                state
            };
            let mut single = before;
            single.c_lflag &= !(libc::ICANON | libc::ECHO);
            single.c_cc[libc::VMIN] = 1;
            single.c_cc[libc::VTIME] = 0;
            // SAFETY: `single` is a valid state, taken from this terminal.
            if unsafe { libc::tcsetattr(terminal, libc::TCSANOW, &single) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { terminal, before })
        }
    }

    impl Drop for SingleKeys {
        fn drop(&mut self) {
            // SAFETY: puts back the state this terminal had before.
            unsafe { libc::tcsetattr(self.terminal, libc::TCSANOW, &self.before) };
        }
    }
}

#[cfg(windows)]
mod terminal {
    use std::io;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Console::{
        ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE,
        SetConsoleMode,
    };

    /// Delivers each key at once and unseen, until dropped. Ctrl+C keeps working.
    pub struct SingleKeys {
        console: HANDLE,
        before: u32,
    }

    impl SingleKeys {
        pub fn on_stdin() -> io::Result<Self> {
            let mut before = 0;
            // SAFETY: the calls fail cleanly when stdin is not a console.
            unsafe {
                let console = GetStdHandle(STD_INPUT_HANDLE);
                if GetConsoleMode(console, &mut before) == 0 {
                    return Err(io::Error::last_os_error());
                }
                let single = before & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT);
                if SetConsoleMode(console, single) == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(Self { console, before })
            }
        }
    }

    impl Drop for SingleKeys {
        fn drop(&mut self) {
            // SAFETY: puts back the mode this console had before.
            unsafe { SetConsoleMode(self.console, self.before) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(request: Option<Request>) -> Option<Action> {
        request.map(|request| request.action)
    }

    #[test]
    fn a_held_key_acts_once_until_it_is_done() {
        let mut keys = Keys::default();
        let first = keys.press(b'r').unwrap();
        assert_eq!(first.action, Action::Reload);
        assert!(keys.press(b'r').is_none());
        assert!(keys.press(b'R').is_none());

        first.reply.unwrap().send(Ok(())).unwrap();
        assert_eq!(action(keys.press(b'R')), Some(Action::Restart));
    }

    #[test]
    fn stop_works_during_a_reload_but_is_sent_once() {
        let mut keys = Keys::default();
        let _reload = keys.press(b'r');
        assert_eq!(action(keys.press(b'q')), Some(Action::Stop));
        assert!(keys.press(b'q').is_none());
        assert!(keys.press(b'r').is_none());
    }

    #[test]
    fn enter_and_other_keys_do_nothing() {
        let mut keys = Keys::default();
        for key in *b"\r\n x\x1b[A" {
            assert!(keys.press(key).is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_terminal_delivers_one_key_without_enter_and_is_restored() {
        use std::os::fd::RawFd;
        use std::ptr::null_mut;

        fn flags(terminal: RawFd) -> libc::tcflag_t {
            // SAFETY: termios is plain data, and the terminal is open.
            unsafe {
                let mut state: libc::termios = std::mem::zeroed();
                assert_eq!(libc::tcgetattr(terminal, &mut state), 0);
                // macOS sets PENDIN itself until the next read. It is no setting.
                state.c_lflag & !libc::PENDIN
            }
        }

        let (mut keyboard, mut terminal) = (0, 0);
        // SAFETY: both places are valid, and null asks for the defaults.
        let opened = unsafe {
            libc::openpty(
                &mut keyboard,
                &mut terminal,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert_eq!(opened, 0);
        let before = flags(terminal);
        assert_ne!(before & libc::ICANON, 0);

        let single = terminal::SingleKeys::on(terminal).unwrap();
        assert_ne!(flags(terminal) & libc::ISIG, 0, "Ctrl+C must keep working");
        let mut key = [0_u8; 8];
        // SAFETY: the buffers are valid for the given lengths.
        let read = unsafe {
            assert_eq!(libc::write(keyboard, b"r".as_ptr().cast(), 1), 1);
            libc::read(terminal, key.as_mut_ptr().cast(), key.len())
        };
        assert_eq!((read, key[0]), (1, b'r'));

        drop(single);
        assert_eq!(flags(terminal), before);
        // SAFETY: both were opened above and are not used again.
        unsafe {
            libc::close(keyboard);
            libc::close(terminal);
        }
    }
}
