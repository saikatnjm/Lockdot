//! macOS: libproc for listing, SIGSTOP/SIGCONT for freezing.

use lockdot_core::apps::ProcInfo;

pub fn list_pids() -> Vec<u32> {
    let mut buf = vec![0i32; 4096];
    let n = unsafe {
        libc::proc_listallpids(buf.as_mut_ptr() as *mut libc::c_void, (buf.len() * 4) as libc::c_int)
    };
    if n <= 0 {
        return vec![];
    }
    buf.truncate(n as usize);
    buf.into_iter().filter(|p| *p > 0).map(|p| p as u32).collect()
}

pub fn proc_info(pid: u32) -> Option<ProcInfo> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe {
        libc::proc_pidpath(pid as i32, path.as_mut_ptr() as *mut libc::c_void, path.len() as u32)
    };
    let exe = (n > 0).then(|| String::from_utf8_lossy(&path[..n as usize]).into_owned());
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let r = unsafe {
        libc::proc_pidinfo(pid as i32, libc::PROC_PIDTBSDINFO, 0, &mut info as *mut _ as *mut libc::c_void, size)
    };
    const SZOMB: u32 = 5;
    if r == size && info.pbi_status == SZOMB {
        return None; // exited, not yet collected by its parent
    }
    let ppid = if r == size { info.pbi_ppid } else { 0 };
    let name = exe.as_deref().map(lockdot_core::apps::file_name).unwrap_or_default();
    Some(ProcInfo { pid, ppid, exe, name, cgroup: None })
}

fn signal(pid: u32, sig: i32) -> bool {
    if pid <= 1 || pid == std::process::id() {
        return false;
    }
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
/// Running (an exited process its parent hasn't collected yet, a zombie, is not).
pub fn is_alive(pid: u32) -> bool {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let n = unsafe { libc::proc_pidinfo(pid as i32, libc::PROC_PIDTBSDINFO, 0, &mut info as *mut _ as *mut libc::c_void, size) };
    const SZOMB: u32 = 5;
    n == size && info.pbi_status != SZOMB
}

pub fn boot_time() -> Option<i64> {
    let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::timeval>();
    let mut mib = [libc::CTL_KERN, libc::KERN_BOOTTIME];
    let r = unsafe {
        libc::sysctl(mib.as_mut_ptr(), 2, &mut tv as *mut _ as *mut libc::c_void, &mut size, std::ptr::null_mut(), 0)
    };
    (r == 0).then_some(tv.tv_sec)
}
