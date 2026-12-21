//! Windows: Toolhelp snapshots, NtSuspendProcess / NtResumeProcess.

use lockdot_core::apps::ProcInfo;
use std::cell::RefCell;
use std::collections::HashMap;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess,
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(handle: HANDLE) -> i32;
    fn NtResumeProcess(handle: HANDLE) -> i32;
}

thread_local! {
    static SNAP: RefCell<HashMap<u32, (u32, String)>> = RefCell::new(HashMap::new());
}

pub fn list_pids() -> Vec<u32> {
    let mut map = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..len]);
                map.insert(e.th32ProcessID, (e.th32ParentProcessID, name));
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    let pids = map.keys().copied().collect();
    SNAP.with(|s| *s.borrow_mut() = map);
    pids
}

fn full_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub fn proc_info(pid: u32) -> Option<ProcInfo> {
    let (ppid, name) = SNAP.with(|s| s.borrow().get(&pid).cloned())?;
    if exited(pid) {
        return None; // exited, only kept by an open handle
    }
    let exe = full_path(pid).or_else(|| Some(name.clone()));
    Some(ProcInfo { pid, ppid, exe, name, cgroup: None })
}

fn with_handle(pid: u32, access: u32, f: impl FnOnce(HANDLE) -> bool) -> bool {
    if pid <= 4 || pid == std::process::id() {
        return false;
    }
    unsafe {
        let h = OpenProcess(access, 0, pid);
        if h.is_null() {
            return false;
        }
        let r = f(h);
        CloseHandle(h);
        r
    }
}

pub fn suspend(pid: u32) -> bool {
    with_handle(pid, PROCESS_SUSPEND_RESUME, |h| unsafe { NtSuspendProcess(h) >= 0 })
}

pub fn resume(pid: u32) -> bool {
    with_handle(pid, PROCESS_SUSPEND_RESUME, |h| unsafe { NtResumeProcess(h) >= 0 })
}

pub fn kill(pid: u32) -> bool {
    with_handle(pid, PROCESS_TERMINATE, |h| unsafe { TerminateProcess(h, 1) != 0 })
}

/// Still running (a process that exited but is kept open by a handle is not).
pub fn is_alive(pid: u32) -> bool {
    with_handle(pid, PROCESS_QUERY_LIMITED_INFORMATION, |_| true) && !exited(pid)
}

/// Known to have exited (false when it can't be opened at all).
fn exited(pid: u32) -> bool {
    const STILL_ACTIVE: u32 = 259;
    with_handle(pid, PROCESS_QUERY_LIMITED_INFORMATION, |h| {
        let mut code = 0u32;
        unsafe { windows_sys::Win32::System::Threading::GetExitCodeProcess(h, &mut code) != 0 && code != STILL_ACTIVE }
    })
}

pub fn boot_time() -> Option<i64> {
    let up_ms = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } as i64;
    Some(chrono::Utc::now().timestamp() - up_ms / 1000)
}

/// Is the Windows session locked? (The input desktop can't be opened then.)
pub fn screen_locked() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
    unsafe {
        let d = OpenInputDesktop(0, 0, 0x0100); // DESKTOP_SWITCHDESKTOP
        if d.is_null() {
            return true;
        }
        CloseDesktop(d);
        false
    }
}
