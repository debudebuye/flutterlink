use std::io;
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::sync::Once;

use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

/// Stops child processes from inheriting our own stdin, stdout and stderr.
///
/// Windows passes every inheritable handle to a child, even when its output is
/// redirected. The ADB server outlives us, so it would keep our caller's pipe open
/// and `flutterlink devices | more` would never finish.
pub(crate) fn keep_private() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for handle in handles() {
            // SAFETY: only changes a flag on a handle this process owns. A null or
            // closed handle makes the call fail, which is harmless.
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
        }
    });
}

fn handles() -> [RawHandle; 3] {
    [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::GetHandleInformation;

    #[test]
    fn standard_handles_are_not_inheritable() {
        keep_private();
        for handle in handles() {
            let mut flags = 0;
            // SAFETY: `flags` is a valid place to write the result.
            if unsafe { GetHandleInformation(handle, &mut flags) } != 0 {
                assert_eq!(flags & HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}
