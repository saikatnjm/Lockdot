//! lockdotd — the Lockdot background protection engine.
//! Tiny and event-driven: watches new processes, freezes locked apps and
//! opens the lock screen. All settings and logs stay on this computer.
// The tray and strict-mode helper exist only on Linux; elsewhere their types sit unused.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod bio;
mod camera;
#[cfg(target_os = "linux")]
mod v4l2;
mod engine;
mod events;
#[cfg_attr(target_os = "linux", path = "focus_linux.rs")]
#[cfg_attr(not(target_os = "linux"), path = "focus_other.rs")]
mod focus;
mod os;
#[cfg(target_os = "linux")]
mod helper_link;
#[cfg(target_os = "linux")]
mod tray;
#[cfg(not(target_os = "linux"))]
mod tray {
    #[derive(Clone, Default)]
    pub struct TrayState {
        pub protecting: bool,
        pub paused: bool,
        pub guest: bool,
        pub waiting: usize,
        pub profile: String,
    }
}

use engine::{Engine, Msg};
use lockdot_core::ipc::{self, Conn, Request};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

static TERM: AtomicBool = AtomicBool::new(false);

pub fn terminated() -> bool {
    TERM.load(Ordering::Relaxed)
}

pub fn log(s: &str) {
    eprintln!("[lockdotd {}] {s}", chrono::Local::now().format("%H:%M:%S"));
}

#[cfg(unix)]
fn install_signal_handlers() {
    extern "C" fn on_signal(_: libc::c_int) {
        TERM.store(true, Ordering::Relaxed);
    }
    for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only stores to an atomic.
        unsafe {
            libc::signal(sig, on_signal as *const () as libc::sighandler_t);
        }
    }
}

#[cfg(not(unix))]
fn install_signal_handlers() {}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("lockdotd {}", lockdot_core::VERSION);
        println!("{}", lockdot_core::SIGNATURE);
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("lockdotd {} — Lockdot protection engine\n\nUsually started on login. Open the `lockdot` app to set it up.", lockdot_core::VERSION);
        return;
    }
    if args.first().map(String::as_str) == Some("hash") {
        // Dev/test helper: print the Argon2 hash of a secret.
        println!("{}", lockdot_core::secret::hash(args.get(1).map(String::as_str).unwrap_or("")));
        return;
    }
    let _ = lockdot_core::paths::ensure_dirs();

    if ipc::status().is_some() {
        log("already running");
        return;
    }

    // Tamper check: the marker survives only if the engine was killed.
    let marker = lockdot_core::paths::running_marker();
    let mut tamper = None;
    if let Ok(ts) = std::fs::read_to_string(&marker) {
        let last: i64 = ts.trim().parse().unwrap_or(0);
        let boot = os::boot_time().unwrap_or(0);
        if last > boot {
            let when = chrono::DateTime::from_timestamp(last, 0)
                .map(|t| t.with_timezone(&chrono::Local).format("%H:%M on %d %b").to_string())
                .unwrap_or_default();
            let msg = format!("Protection stopped unexpectedly (last seen {when}).");
            lockdot_core::audit::log("tamper", None, Some(&msg));
            tamper = Some(msg);
        }
    }
    let _ = std::fs::write(&marker, chrono::Utc::now().timestamp().to_string());

    install_signal_handlers();
    let (tx, rx) = mpsc::channel::<Msg>();

    let listener = match ipc::listen() {
        Ok(l) => l,
        Err(e) => {
            log(&format!("cannot open local socket: {e}"));
            std::process::exit(1);
        }
    };
    let server_tx = tx.clone();
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            use interprocess::local_socket::traits::ListenerExt;
            for stream in listener.incoming().filter_map(Result::ok) {
                let tx = server_tx.clone();
                let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || client(Conn::from_stream(stream), tx));
            }
        })
        .expect("ipc thread");

    events::start(tx.clone());
    lockdot_core::audit::log("started", None, None);
    let engine = Engine::new(tx, tamper);
    engine.tamper_notice();
    engine.run(rx);
    log("stopped");
    if terminated() {
        // Ended by a signal, not by the user's PIN: the failure code makes
        // systemd (Linux) and launchd (macOS) start the engine again.
        std::process::exit(143);
    }
}

/// One client connection: requests in, replies out.
fn client(mut conn: Conn, tx: mpsc::Sender<Msg>) {
    while let Ok(Some(req)) = conn.recv::<Request>() {
        let stream = matches!(req, Request::PromptHello { .. }).then(|| conn.sender());
        let (rtx, rrx) = mpsc::channel();
        if tx.send(Msg::Req(req, rtx, stream)).is_err() {
            break;
        }
        match rrx.recv() {
            Ok(resp) => {
                if conn.send(&resp).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}
