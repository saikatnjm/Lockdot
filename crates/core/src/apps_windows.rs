//! Windows: read Start Menu shortcuts (.lnk) and point at the real program.

use super::{DiscoveredApp, Matcher, NEVER_LOCK, file_name};
use std::path::{Path, PathBuf};

pub fn discover() -> Vec<DiscoveredApp> {
    let mut roots = Vec::new();
    if let Some(pd) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut out = Vec::new();
    for r in roots {
        walk(&r, &mut out);
    }
    out
}

fn walk(dir: &Path, out: &mut Vec<DiscoveredApp>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
            continue;
        }
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            continue;
        }
        let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let lower = name.to_lowercase();
        if lower.contains("uninstall") || lower.contains("readme") || lower.contains("help") {
            continue;
        }
        let Some(target) = lnk_target(&p) else { continue };
        if !target.to_lowercase().ends_with(".exe") {
            continue;
        }
        let base = file_name(&target);
        if NEVER_LOCK.iter().any(|n| n.eq_ignore_ascii_case(&base)) {
            continue;
        }
        let id = target.to_lowercase();
        if out.iter().any(|a: &DiscoveredApp| a.id == id) {
            continue;
        }
        out.push(DiscoveredApp {
            system: id.contains(r"\windows\") || is_terminal(&base),
            id,
            name,
            icon: None,
            matcher: Matcher { exe_paths: vec![target.clone()], terminal: is_terminal(&base), exe_names: vec![base], ..Default::default() },
        });
    }
}

fn is_terminal(exe: &str) -> bool {
    ["cmd.exe", "powershell.exe", "pwsh.exe", "WindowsTerminal.exe", "wt.exe", "alacritty.exe", "wezterm-gui.exe"]
        .iter()
        .any(|t| t.eq_ignore_ascii_case(exe))
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
}

/// Minimal Shell Link (.lnk) reader: returns LinkInfo's local base path.
fn lnk_target(path: &Path) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    if u32_at(&b, 0)? != 0x4C {
        return None;
    }
    let flags = u32_at(&b, 0x14)?;
    let mut off = 0x4C;
    if flags & 0x1 != 0 {
        off += 2 + u16_at(&b, off)?;
    }
    if flags & 0x2 == 0 {
        return None;
    }
    let li = off;
    let header_size = u32_at(&b, li + 4)?;
    if header_size >= 0x24 {
        let uoff = u32_at(&b, li + 0x1C)?;
        if uoff != 0 {
            let start = li + uoff;
            let mut units = Vec::new();
            let mut i = start;
            while let Some(u) = u16_at(&b, i) {
                if u == 0 {
                    break;
                }
                units.push(u as u16);
                i += 2;
            }
            return Some(String::from_utf16_lossy(&units));
        }
    }
    let boff = u32_at(&b, li + 0x10)?;
    let start = li + boff;
    let end = b[start..].iter().position(|&c| c == 0)? + start;
    let s: String = b[start..end].iter().map(|&c| c as char).collect();
    (!s.is_empty()).then_some(s)
}
