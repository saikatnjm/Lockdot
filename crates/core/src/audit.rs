//! Local activity log (unlocks, failed attempts, relocks, tamper alerts).
//! Stays on this computer; nothing is ever sent anywhere.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub ts: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

const MAX_LINES: usize = 2000;
const KEEP_LINES: usize = 1000;

pub fn log(kind: &str, app: Option<&str>, detail: Option<&str>) {
    let ev = Event {
        ts: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        kind: kind.to_string(),
        app: app.map(str::to_string),
        detail: detail.map(str::to_string),
    };
    let path = crate::paths::audit_file();
    let _ = crate::paths::ensure_dirs();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        if let Ok(line) = serde_json::to_string(&ev) {
            let _ = writeln!(f, "{line}");
        }
    }
    trim_if_needed();
}

fn trim_if_needed() {
    let path = crate::paths::audit_file();
    let Ok(meta) = std::fs::metadata(&path) else { return };
    // Cheap check first: only count lines when the file is big.
    if meta.len() < (MAX_LINES as u64) * 60 {
        return;
    }
    let lines = read_lines();
    if lines.len() > MAX_LINES {
        let keep = &lines[lines.len() - KEEP_LINES..];
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, keep.join("\n") + "\n").is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

fn read_lines() -> Vec<String> {
    let Ok(f) = std::fs::File::open(crate::paths::audit_file()) else { return vec![] };
    BufReader::new(f).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).collect()
}

/// Newest first.
pub fn recent(n: usize) -> Vec<Event> {
    let lines = read_lines();
    lines
        .iter()
        .rev()
        .take(n)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

pub fn clear() {
    let _ = std::fs::remove_file(crate::paths::audit_file());
}
