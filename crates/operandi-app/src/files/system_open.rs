//! Opens a link or file with the system's default app (browser, image
//! viewer, video player, file manager).
//!
//! Windows goes straight to the shell's own "open" (`ShellExecuteW`), not
//! through `cmd /C start`: cmd reads `&` as "run another command" and `%` as
//! a variable, so a GitHub issue link (`…?template=bug.yml&title=…&what=…`)
//! was cut at its first `&` and the bug form opened with nothing filled in.
//! A file path with `&` in a folder name broke the same way.
use std::ffi::OsStr;

/// Opens `what` (a URL or a file path) with the default app.
pub fn open(what: &OsStr) -> std::io::Result<()> {
    platform_open(what)
}

#[cfg(target_os = "macos")]
fn platform_open(what: &OsStr) -> std::io::Result<()> {
    std::process::Command::new("open")
        .arg(what)
        .spawn()
        .map(drop)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn platform_open(what: &OsStr) -> std::io::Result<()> {
    std::process::Command::new("xdg-open")
        .arg(what)
        .spawn()
        .map(drop)
}

#[cfg(target_os = "windows")]
fn platform_open(what: &OsStr) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    /// `ShellExecuteW` returns a value above 32 when it worked.
    const SHELL_EXECUTE_ERROR_MAX: isize = 32;
    let wide = |text: &OsStr| -> Vec<u16> { text.encode_wide().chain(Some(0)).collect() };
    let verb = wide(OsStr::new("open"));
    let file = wide(what);
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive
    // the call; the window, parameters and directory are allowed to be null.
    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result > SHELL_EXECUTE_ERROR_MAX {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
