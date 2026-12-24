//! Notices when you go back to a frozen app (Windows: the foreground window).

use std::collections::HashSet;

/// Without this (macOS) the lock screen shows as soon as the app is locked.
pub const SUPPORTED: bool = cfg!(windows);

pub struct Watch {
    active: bool,
}

#[derive(Default)]
pub struct XServer;

impl XServer {
    pub fn close(&mut self) {}
}

impl Watch {
    /// `closed`: its lock screen was just closed, so the window under it getting
    /// active again isn't you coming back.
    pub fn new(_pids: &HashSet<u32>, closed: bool) -> Watch {
        Watch { active: closed }
    }

    /// Its lock screen was closed without unlocking: start waiting again.
    pub fn closed(&mut self) {
        self.active = true;
    }

    /// True when you just went back to this app.
    pub fn visited(&mut self, pids: &HashSet<u32>, _x: &mut XServer) -> bool {
        // No foreground window for a moment, while windows change: keep waiting.
        let Some(pid) = active_pid() else { return false };
        let active = pids.contains(&pid);
        let visit = active && !self.active;
        self.active = active;
        visit
    }
}

#[cfg(windows)]
fn active_pid() -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: plain queries; a stale window handle just gives 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    (pid != 0).then_some(pid)
}

#[cfg(not(windows))]
fn active_pid() -> Option<u32> {
    None
}
