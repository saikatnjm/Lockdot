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
    let name = if cfg!(windows) { "lockdot.exe" } else { "lockdot" };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| std::path::PathBuf::from(name))
}
