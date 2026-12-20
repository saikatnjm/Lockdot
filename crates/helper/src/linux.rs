use lockdot_core::ipc::{Request, Response};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SOCK: &str = lockdot_core::paths::HELPER_SOCKET;
const UNIT_PATH: &str = "/etc/systemd/system/lockdot-helper.service";
const MAX_PATHS_PER_USER: usize = 512;
const ASK_TIMEOUT: Duration = Duration::from_secs(120);

// fanotify constants (stable kernel ABI).
const FAN_CLOEXEC: u32 = 0x0000_0001;
const FAN_CLASS_CONTENT: u32 = 0x0000_0004;
const FAN_MARK_ADD: u32 = 0x0000_0001;
const FAN_MARK_FLUSH: u32 = 0x0000_0080;
const FAN_OPEN_EXEC_PERM: u64 = 0x0004_0000;
const FAN_ALLOW: u32 = 0x01;
const FAN_DENY: u32 = 0x02;
const FANOTIFY_METADATA_VERSION: u8 = 3;

#[repr(C)]
struct EventMeta {
    event_len: u32,
    vers: u8,
    reserved: u8,
    metadata_len: u16,
    mask: u64,
    fd: i32,
    pid: i32,
}

#[repr(C)]
struct FanResponse {
    fd: i32,
    response: u32,
}

fn log(s: &str) {
    eprintln!("[lockdot-helper] {s}");
}

pub fn main(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("run") => run(),
        Some("install") => install(),
        Some("uninstall") => uninstall(),
        Some("status") => {
            if std::path::Path::new(SOCK).exists() && UnixStream::connect(SOCK).is_ok() {
                println!("Strict mode is ON (lockdot-helper is running).");
                0
            } else {
                println!("Strict mode is OFF. Turn it on with: sudo lockdot-helper install");
                1
            }
        }
        Some("--version") | Some("-V") => {
            println!("lockdot-helper {}", lockdot_core::VERSION);
            0
        }
        _ => {
            println!(
                "lockdot-helper {} — optional strict mode for Lockdot\n\n  sudo lockdot-helper install     turn strict mode on\n  sudo lockdot-helper uninstall   turn it off\n  lockdot-helper status           show status",
                lockdot_core::VERSION
            );
            0
        }
    }
}

fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

/// Runs `systemctl` and says whether it worked (not just whether it started).
fn systemctl(args: &[&str]) -> bool {
    std::process::Command::new("systemctl").args(args).status().is_ok_and(|s| s.success())
}

fn install() -> i32 {
    if !is_root() {
        eprintln!("Please run with sudo: sudo lockdot-helper install");
        return 1;
    }
    // Strict mode is a systemd service; check before changing anything.
    if !std::path::Path::new("/run/systemd/system").exists() {
        eprintln!("Strict mode needs systemd, and this system doesn't use it. Lockdot still works without strict mode.");
        return 1;
    }
    let me = std::env::current_exe().unwrap_or_default();
    let target = if me.starts_with("/usr/bin") || me.starts_with("/usr/local/bin") {
        me.clone()
    } else {
        let t = std::path::PathBuf::from("/usr/local/bin/lockdot-helper");
        if let Err(e) = std::fs::copy(&me, &t) {
            eprintln!("Couldn't copy to {}: {e}", t.display());
            return 1;
        }
        let _ = std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o755));
        t
    };
    let unit = format!(
        "[Unit]\nDescription=Lockdot strict mode (blocks locked apps before they start)\nAfter=local-fs.target\n\n[Service]\nExecStart={} run\nRestart=on-failure\nRestartSec=2\nNoNewPrivileges=yes\nProtectHome=read-only\nProtectSystem=strict\nReadWritePaths=/run\n\n[Install]\nWantedBy=multi-user.target\n",
        target.display()
    );
    // The .deb ships a unit in /usr/lib; only write our own if none exists.
    if !std::path::Path::new("/usr/lib/systemd/system/lockdot-helper.service").exists()
        && let Err(e) = std::fs::write(UNIT_PATH, unit) {
            eprintln!("Couldn't write {UNIT_PATH}: {e}");
            return 1;
        }
    if !systemctl(&["daemon-reload"]) {
        eprintln!("systemd couldn't reload its services. Check: systemctl daemon-reload");
        return 1;
    }
    if !systemctl(&["enable", "--now", "lockdot-helper.service"]) {
        eprintln!("Couldn't start the service. Check: systemctl status lockdot-helper");
        return 1;
    }
    // It can start and then fail at once (e.g. a kernel without fanotify):
    // give it a moment, then check it's really running.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    if !systemctl(&["is-active", "--quiet", "lockdot-helper.service"]) {
        eprintln!("The service started but stopped again. See why: journalctl -u lockdot-helper -n 20");
        return 1;
    }
    println!("Strict mode is on. Locked apps are now blocked before they start.");
    0
}

fn uninstall() -> i32 {
    if !is_root() {
        eprintln!("Please run with sudo: sudo lockdot-helper uninstall");
        return 1;
    }
    let _ = systemctl(&["disable", "--now", "lockdot-helper.service"]);
    if systemctl(&["is-active", "--quiet", "lockdot-helper.service"]) {
        eprintln!("Couldn't stop the service. Try: systemctl stop lockdot-helper");
        return 1;
    }
    let _ = std::fs::remove_file(UNIT_PATH);
    let _ = systemctl(&["daemon-reload"]);
    let _ = std::fs::remove_file("/usr/local/bin/lockdot-helper");
    println!("Strict mode is off.");
    0
}

static WAITING: std::sync::LazyLock<Mutex<HashMap<u32, u32>>> = std::sync::LazyLock::new(Default::default);

struct Shared {
    fan: RawFd,
    /// Program files each user wants guarded.
    by_uid: Mutex<HashMap<u32, Vec<String>>>,
}

fn run() -> i32 {
    if !is_root() {
        eprintln!("lockdot-helper run must be started as root (by systemd).");
        return 1;
    }
    let fan = unsafe {
        libc::fanotify_init(FAN_CLASS_CONTENT | FAN_CLOEXEC, (libc::O_RDONLY | libc::O_LARGEFILE | libc::O_CLOEXEC) as u32)
    };
    if fan < 0 {
        log(&format!("fanotify is not available: {}", std::io::Error::last_os_error()));
        return 1;
    }
    let shared = Arc::new(Shared { fan, by_uid: Mutex::new(HashMap::new()) });

    let _ = std::fs::remove_file(SOCK);
    let listener = match UnixListener::bind(SOCK) {
        Ok(l) => l,
        Err(e) => {
            log(&format!("cannot bind {SOCK}: {e}"));
            return 1;
        }
    };
    // Any local user may register their own locked programs.
    let _ = std::fs::set_permissions(SOCK, std::fs::Permissions::from_mode(0o666));

    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = shared.clone();
                std::thread::spawn(move || handle_client(stream, &shared));
            }
        });
    }

    log("running");
    events(&shared);
    0
}

fn peer_uid(s: &UnixStream) -> Option<u32> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut len)
    };
    (r == 0).then_some(cred.uid)
}

fn handle_client(stream: UnixStream, shared: &Shared) {
    let Some(uid) = peer_uid(&stream) else { return };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    use std::io::Read;
    if BufReader::new((&stream).take(256 * 1024)).read_line(&mut line).is_err() {
        return;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { return };
    let paths: Vec<String> = v["paths"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let mut clean: Vec<String> = paths
        .into_iter()
        .filter(|p| {
            p.starts_with('/')
                && std::path::Path::new(p).is_file()
                && !lockdot_core::apps::is_never_lock(&lockdot_core::apps::file_name(p))
        })
        .take(MAX_PATHS_PER_USER)
        .collect();
    clean.sort();
    clean.dedup();
    {
        let mut map = shared.by_uid.lock().unwrap();
        if clean.is_empty() {
            map.remove(&uid);
        } else {
            map.insert(uid, clean);
        }
        remark(shared.fan, &map);
    }
    let mut w = &stream;
    let _ = writeln!(w, "ok");
}

/// Replace all marks with the union of every user's paths.
fn remark(fan: RawFd, map: &HashMap<u32, Vec<String>>) {
    unsafe {
        libc::fanotify_mark(fan, FAN_MARK_FLUSH, 0, libc::AT_FDCWD, std::ptr::null());
    }
    let mut all: Vec<&String> = map.values().flatten().collect();
    all.sort();
    all.dedup();
    for p in all {
        let Ok(c) = std::ffi::CString::new(p.as_str()) else { continue };
        let r = unsafe { libc::fanotify_mark(fan, FAN_MARK_ADD, FAN_OPEN_EXEC_PERM, libc::AT_FDCWD, c.as_ptr()) };
        if r < 0 {
            log(&format!("cannot guard {p}: {}", std::io::Error::last_os_error()));
        }
    }
}

fn respond(fan: RawFd, fd: i32, allow: bool) {
    let r = FanResponse { fd, response: if allow { FAN_ALLOW } else { FAN_DENY } };
    unsafe {
        libc::write(fan, &r as *const _ as *const libc::c_void, std::mem::size_of::<FanResponse>());
        libc::close(fd);
    }
}

fn uid_of(pid: i32) -> Option<u32> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    s.lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
}

fn events(shared: &Arc<Shared>) {
    let mut buf = vec![0u8; 8192];
    loop {
        let n = unsafe { libc::read(shared.fan, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if n <= 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            log(&format!("read error: {e}"));
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let mut off = 0usize;
        let n = n as usize;
        while off + std::mem::size_of::<EventMeta>() <= n {
            // SAFETY: the kernel writes whole, aligned-enough metadata records.
            let meta: EventMeta = unsafe { std::ptr::read_unaligned(buf.as_ptr().add(off) as *const EventMeta) };
            if meta.vers != FANOTIFY_METADATA_VERSION || (meta.event_len as usize) < std::mem::size_of::<EventMeta>() {
                log("unexpected fanotify version");
                std::process::exit(1);
            }
            off += meta.event_len as usize;
            if meta.fd < 0 {
                continue;
            }
            if meta.mask & FAN_OPEN_EXEC_PERM == 0 {
                unsafe { libc::close(meta.fd) };
                continue;
            }
            let path = std::fs::read_link(format!("/proc/self/fd/{}", meta.fd))
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let uid = uid_of(meta.pid);
            let wanted = uid.is_some_and(|u| {
                shared.by_uid.lock().unwrap().get(&u).is_some_and(|v| v.iter().any(|p| p == &path))
            });
            if !wanted {
                respond(shared.fan, meta.fd, true);
                continue;
            }
            let fan = shared.fan;
            let fd = meta.fd;
            let uid = uid.unwrap_or(0);
            // At most a few held starts per user; beyond that, let them run.
            {
                let mut waiting = WAITING.lock().unwrap();
                let n = waiting.entry(uid).or_insert(0);
                if *n >= 8 {
                    drop(waiting);
                    respond(fan, fd, true);
                    continue;
                }
                *n += 1;
            }
            std::thread::spawn(move || {
                let allow = ask_user(uid, &path);
                respond(fan, fd, allow);
                if let Some(n) = WAITING.lock().unwrap().get_mut(&uid) {
                    *n = n.saturating_sub(1);
                }
            });
        }
    }
}

/// Ask the user's Lockdot engine. No engine (or no answer) means allow.
fn ask_user(uid: u32, path: &str) -> bool {
    let sock = format!("/run/user/{uid}/lockdot-{uid}.sock");
    let Ok(mut s) = UnixStream::connect(&sock) else { return true };
    let _ = s.set_read_timeout(Some(ASK_TIMEOUT));
    let Ok(req) = serde_json::to_string(&Request::HelperExec { path: path.to_string() }) else { return true };
    if writeln!(s, "{req}").is_err() {
        return true;
    }
    let mut line = String::new();
    if BufReader::new(&s).read_line(&mut line).is_err() {
        return false; // timed out waiting for the user: keep it blocked
    }
    match serde_json::from_str::<Response>(&line) {
        Ok(Response::Verified { ok, .. }) => ok,
        _ => true,
    }
}
