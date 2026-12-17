//! Talks to the optional root helper (`lockdot-helper`), which can block a
//! locked program before it even starts (fanotify).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub fn send_paths(paths: &[String]) -> bool {
    let sock = lockdot_core::paths::HELPER_SOCKET;
    if !std::path::Path::new(sock).exists() {
        return false;
    }
    let Ok(mut s) = UnixStream::connect(sock) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let msg = serde_json::json!({ "paths": paths });
    if writeln!(s, "{msg}").is_err() {
        return false;
    }
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line).is_ok() && line.trim() == "ok"
}
