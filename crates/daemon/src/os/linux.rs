//! Linux: read /proc, freeze with SIGSTOP, resume with SIGCONT.

use lockdot_core::apps::ProcInfo;

pub fn list_pids() -> Vec<u32> {
    let mut v = Vec::with_capacity(512);
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            if let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) {
                v.push(pid);
            }
        }
    }
    v
}

pub fn proc_info(pid: u32) -> Option<ProcInfo> {
    let base = format!("/proc/{pid}");
    let stat = std::fs::read_to_string(format!("{base}/stat")).ok()?;
    // "pid (comm) state ppid ..." — comm may contain spaces/parens; split at the last ')'.
    let close = stat.rfind(')')?;
    let name = stat.get(stat.find('(')? + 1..close).unwrap_or("").to_string();
    let rest: Vec<&str> = stat[close + 1..].split_whitespace().collect();
    if matches!(rest.first(), Some(&"Z" | &"X")) {
        return None; // exited, not yet collected by its parent
    }
    let ppid = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let exe = std::fs::read_link(format!("{base}/exe")).ok().map(|p| p.to_string_lossy().into_owned());
    let cgroup = std::fs::read_to_string(format!("{base}/cgroup")).ok();
    Some(ProcInfo { pid, ppid, exe, name, cgroup })
}

fn signal(pid: u32, sig: i32) -> bool {
    if pid <= 1 || pid == std::process::id() {
        return false;
    }
    // SAFETY: plain kill(2) on a pid we observed.
    unsafe { libc::kill(pid as i32, sig) == 0 }
}

pub fn suspend(pid: u32) -> bool {
    signal(pid, libc::SIGSTOP)
}

pub fn resume(pid: u32) -> bool {
    signal(pid, libc::SIGCONT)
}

pub fn kill(pid: u32) -> bool {
    signal(pid, libc::SIGKILL)
}

#[allow(dead_code)]
/// Running (an exited process its parent hasn't collected yet, a zombie, is not).
pub fn is_alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rfind(')').and_then(|i| s[i + 1..].split_whitespace().next().map(str::to_owned)))
        .is_some_and(|state| state != "Z" && state != "X")
}

/// Boot time as a Unix timestamp (from /proc/stat btime).
pub fn boot_time() -> Option<i64> {
    let s = std::fs::read_to_string("/proc/stat").ok()?;
    s.lines().find_map(|l| l.strip_prefix("btime ").and_then(|v| v.trim().parse().ok()))
}
