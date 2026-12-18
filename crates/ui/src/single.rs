//! One settings window at a time.
//!
//! The first window listens on a localhost port (written to `ui.port` in the
//! data folder). Opening Lockdot again connects there, asks the open window to
//! come to the front, and exits. Same code on Linux, Windows and macOS.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

const HELLO: &str = "lockdot-show";
const REPLY: &str = "lockdot-ok";

fn port_file() -> std::path::PathBuf {
    lockdot_core::paths::data_dir().join("ui.port")
}

/// Ask an already open settings window to show itself and do `action`
/// ("" just shows it; "quit" or "profile" come from the tray). True if one answered.
pub fn forward_to_running(action: &str) -> bool {
    let Some(port) = std::fs::read_to_string(port_file()).ok().and_then(|s| s.trim().parse::<u16>().ok()) else {
        return false;
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    if writeln!(s, "{HELLO} {action}").is_err() {
        return false;
    }
    let mut line = String::new();
    // Only our own window answers this; a stale port reused by another program won't.
    BufReader::new(s).read_line(&mut line).is_ok() && line.trim() == REPLY
}

/// Start answering later launches. `show` gets the asked action; it runs on a
/// worker thread and must hop to the UI thread itself.
pub fn listen(show: impl Fn(String) + Send + 'static) {
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return };
    let Ok(addr) = listener.local_addr() else { return };
    let dir = lockdot_core::paths::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::write(port_file(), addr.port().to_string()).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            let mut reader = BufReader::new(&conn);
            let line = if reader.read_line(&mut line).is_ok() { line.trim().to_string() } else { continue };
            if let Some(action) = line.strip_prefix(HELLO).filter(|r| r.is_empty() || r.starts_with(' ')) {
                let _ = (&conn).write_all(format!("{REPLY}\n").as_bytes());
                show(action.trim().to_string());
            }
        }
    });
}

/// Forget the port when the window closes, so the next launch starts fresh.
pub fn release() {
    let _ = std::fs::remove_file(port_file());
}
