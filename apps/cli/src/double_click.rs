//! Helps people who open the program by double-clicking it. Windows then makes a
//! window just for us and closes it as soon as we exit, before anyone can read it.

use windows_sys::Win32::System::Console::GetConsoleProcessList;

/// True when no terminal started us: we are the only program in our window.
pub fn detected() -> bool {
    let mut processes = [0; 2];
    // SAFETY: the pointer and length describe a buffer that we own.
    let count = unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) };
    count == 1
}

/// Explains how to start FlutterLink and keeps the window open until Enter.
pub fn explain() {
    println!(
        "FlutterLink {} works, but it is used by typing commands in a terminal.\n",
        env!("CARGO_PKG_VERSION")
    );
    println!("  1. Open the folder that contains flutterlink.exe");
    println!("  2. Click the address bar at the top, type powershell and press Enter");
    println!("  3. Type this command and press Enter:\n");
    println!("       .\\flutterlink doctor\n");
    if let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.to_path_buf()))
    {
        println!("The folder is {}", folder.display());
    }
    println!("Full guide:   https://debudebuye.github.io/flutterlink/#install\n");
    println!("Press Enter to close this window.");
    let _ = std::io::stdin().read_line(&mut String::new());
}
