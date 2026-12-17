//! Per-OS process control: list, inspect, freeze, resume, close.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

/// Path of the Lockdot app (UI) binary next to this engine binary.
pub fn ui_binary() -> std::path::PathBuf {
    // For automated tests: a stand-in lock screen.
    if let Some(p) = std::env::var_os("LOCKDOT_UI_BIN") {
        return std::path::PathBuf::from(p);
    }
    let name = if cfg!(windows) { "lockdot.exe" } else { "lockdot" };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| std::path::PathBuf::from(name))
}

/// The program file a process runs now (cheap re-check for exec).
/// Newest process id on the system, if the OS tells us cheaply (Linux:
/// /proc/loadavg). Unchanged means no process started since the last look.
pub fn last_pid() -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        let s = std::fs::read_to_string("/proc/loadavg").ok()?;
        s.split_whitespace().nth(4)?.parse().ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

pub fn proc_exe(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok().map(|p| p.to_string_lossy().into_owned())
    }
    #[cfg(not(target_os = "linux"))]
    {
        proc_info(pid).and_then(|i| i.exe)
    }
}
