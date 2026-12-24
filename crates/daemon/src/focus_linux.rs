//! Notices when you go back to a frozen app, so its lock screen can wait
//! until then. A frozen app can't tell us and desktops don't say which window
//! is active, so this reads two public signs:
//!
//! - Wayland windows: messages to a frozen app pile up unread in its display
//!   connection. A pile that grows just as GNOME announces a change of active
//!   app means that app became (or stopped being) the active one.
//! - X11 windows: the X server names the active window and its process.
//!
//! Nothing is read from the app or its messages: only sizes and process ids.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

/// Lockdot can wait for you to come back to the app here.
pub const SUPPORTED: bool = true;

/// Counts GNOME's "the active app changed" announcements.
pub static APP_SWITCHES: AtomicU32 = AtomicU32::new(0);

/// A pile growing and an announcement this close together are one event.
const TOGETHER: Duration = Duration::from_millis(600);
/// Unread bytes from moving the mouse over a frozen window for about a second.
/// Ask then too: a desktop closes an app whose pile gets full.
const HOVERED: u32 = 1500;
/// Other desktops don't announce switches: more than a stray event is a visit.
const VISITED: u32 = 96;
/// A request to a background app service to show itself.
const CALLED: u32 = 128;

/// One frozen app being watched.
pub struct Watch {
    wayland: Vec<u32>,
    /// Session-bus connections of background services (`--gapplication-service`):
    /// opening those from the dock starts no new program.
    bus: Vec<u32>,
    x11: bool,
    start: Instant,
    grace: Duration,
    gnome: bool,
    switches: u32,
    switched_at: Option<Instant>,
    unread: u32,
    grew_at: Option<Instant>,
    active: bool,
    base: u32,
    bus_base: u32,
}

impl Watch {
    /// `closed`: its lock screen was just closed, so the window under it getting
    /// active again isn't you coming back.
    pub fn new(pids: &HashSet<u32>, closed: bool) -> Watch {
        let mut w = Watch {
            wayland: vec![],
            bus: vec![],
            x11: false,
            start: Instant::now(),
            grace: Duration::from_millis(if closed { 1500 } else { 400 }),
            gnome: std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("GNOME") || d.contains("Unity")),
            switches: APP_SWITCHES.load(Ordering::Relaxed),
            switched_at: None,
            unread: 0,
            grew_at: None,
            active: false,
            base: 0,
            bus_base: 0,
        };
        let Some(diag) = Diag::open() else { return w };
        for pid in pids {
            let service = std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|c| c.split(|b| *b == 0).any(|a| a == b"--gapplication-service"));
            for ino in sockets(*pid) {
                let Some(server) = diag.get(ino).and_then(|s| s.peer).and_then(|p| diag.get(p)) else { continue };
                if server.name.contains(".X11-unix/") {
                    w.x11 = true;
                } else if server.name.contains("/wayland-") {
                    w.wayland.push(ino);
                } else if service && server.name.ends_with("/bus") {
                    w.bus.push(ino);
                }
            }
        }
        w.unread = diag.unread(&w.wayland);
        w.base = w.unread;
        w.bus_base = diag.unread(&w.bus);
        w
    }

    /// Its lock screen was closed without unlocking: start waiting again.
    pub fn closed(&mut self) {
        self.start = Instant::now();
        self.grace = Duration::from_millis(1500);
    }

    /// True when you just went back to this app.
    pub fn visited(&mut self, pids: &HashSet<u32>, x: &mut XServer) -> bool {
        let now = Instant::now();
        let settling = now.duration_since(self.start) < self.grace;
        let mut visit = false;

        if (!self.wayland.is_empty() || !self.bus.is_empty())
            && let Some(diag) = Diag::open()
        {
            let unread = diag.unread(&self.wayland);
            if unread > self.unread {
                self.grew_at = Some(now);
            }
            self.unread = unread;
            let switches = APP_SWITCHES.load(Ordering::Relaxed);
            if switches != self.switches {
                self.switches = switches;
                self.switched_at = Some(now);
            }
            match (self.switched_at, self.grew_at) {
                (Some(s), Some(g)) if s.max(g) - s.min(g) < TOGETHER => {
                    self.active = !self.active;
                    visit = self.active;
                    (self.switched_at, self.grew_at) = (None, None);
                }
                // A switch that didn't touch this app: it isn't the active one.
                (Some(s), _) if now - s > TOGETHER => {
                    self.active = false;
                    self.switched_at = None;
                }
                _ => {}
            }
            let bus = diag.unread(&self.bus);
            if settling {
                (self.base, self.bus_base) = (unread, bus);
            }
            visit |= unread.saturating_sub(self.base) > if self.gnome { HOVERED } else { VISITED };
            visit |= bus.saturating_sub(self.bus_base) > CALLED;
        }
        if self.x11 {
            let active = x.active_pid().is_some_and(|p| pids.contains(&p));
            // Closed lock screen: only a later return counts.
            let closed = self.grace > Duration::from_secs(1);
            visit |= active && !self.active;
            if !settling || closed {
                self.active = active;
            }
        }
        visit && !settling
    }
}

fn sockets(pid: u32) -> Vec<u32> {
    let Ok(rd) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return vec![] };
    rd.flatten()
        .filter_map(|e| std::fs::read_link(e.path()).ok())
        .filter_map(|l| l.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok())
        .collect()
}

/// The X server, connected to only while a frozen app uses it.
#[derive(Default)]
pub struct XServer {
    conn: Option<(RustConnection, Window, Atom, Atom)>,
}

impl XServer {
    fn active_pid(&mut self) -> Option<u32> {
        if self.conn.is_none() {
            let (c, screen) = x11rb::connect(None).ok()?;
            let root = c.setup().roots.get(screen)?.root;
            let atom = |n: &[u8]| Some(c.intern_atom(false, n).ok()?.reply().ok()?.atom);
            let (active, pid) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_WM_PID")?);
            self.conn = Some((c, root, active, pid));
        }
        let (c, root, active, pid) = self.conn.as_ref()?;
        let read = |w: Window, a: Atom, t: AtomEnum| c.get_property(false, w, a, t, 0, 1).ok().map(|r| r.reply());
        match read(*root, *active, AtomEnum::WINDOW)? {
            Ok(r) => {
                let w = r.value32()?.next().filter(|w| *w != 0)?;
                read(w, *pid, AtomEnum::CARDINAL)?.ok()?.value32()?.next()
            }
            Err(_) => {
                self.conn = None; // the server went away: connect again next time
                None
            }
        }
    }

    /// Nothing left to watch.
    pub fn close(&mut self) {
        self.conn = None;
    }
}

struct Sock {
    peer: Option<u32>,
    unread: u32,
    name: String,
}

/// Linux's socket information service (what `ss` uses), one socket at a time.
struct Diag(libc::c_int);

impl Diag {
    fn open() -> Option<Diag> {
        // SAFETY: plain socket(2); the descriptor is owned by Diag.
        let fd = unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_SOCK_DIAG) };
        (fd >= 0).then_some(Diag(fd))
    }

    fn unread(&self, inodes: &[u32]) -> u32 {
        inodes.iter().filter_map(|i| self.get(*i)).map(|s| s.unread).sum()
    }

    fn get(&self, inode: u32) -> Option<Sock> {
        const SHOW_NAME_PEER_RQLEN: u32 = 1 | 4 | 0x10;
        // nlmsghdr (16 bytes) + unix_diag_req (24 bytes).
        let mut req = Vec::with_capacity(40);
        req.extend(40u32.to_ne_bytes());
        req.extend(20u16.to_ne_bytes()); // SOCK_DIAG_BY_FAMILY
        req.extend(1u16.to_ne_bytes()); // NLM_F_REQUEST
        req.extend([0u8; 8]);
        req.extend([libc::AF_UNIX as u8, 0, 0, 0]);
        req.extend(u32::MAX.to_ne_bytes()); // any state
        req.extend(inode.to_ne_bytes());
        req.extend(SHOW_NAME_PEER_RQLEN.to_ne_bytes());
        req.extend([0xFFu8; 8]); // no cookie
        let mut buf = [0u8; 1024];
        // SAFETY: both buffers are valid for the lengths given.
        let n = unsafe {
            if libc::send(self.0, req.as_ptr().cast(), req.len(), 0) != req.len() as isize {
                return None;
            }
            libc::recv(self.0, buf.as_mut_ptr().cast(), buf.len(), 0)
        };
        parse(buf.get(..usize::try_from(n).ok()?)?)
    }
}

impl Drop for Diag {
    fn drop(&mut self) {
        // SAFETY: closing our own descriptor once.
        unsafe { libc::close(self.0) };
    }
}

/// One answer: nlmsghdr, unix_diag_msg (16 bytes), then attributes.
fn parse(b: &[u8]) -> Option<Sock> {
    let u16_at = |o: usize| Some(u16::from_ne_bytes(b.get(o..o + 2)?.try_into().ok()?));
    let u32_at = |o: usize| Some(u32::from_ne_bytes(b.get(o..o + 4)?.try_into().ok()?));
    if u16_at(4)? != 20 {
        return None; // an error: no such socket
    }
    let mut s = Sock { peer: None, unread: 0, name: String::new() };
    let mut o = 32;
    while let (Some(len), Some(kind)) = (u16_at(o), u16_at(o + 2)) {
        let len = len as usize;
        let Some(v) = b.get(o + 4..o + len) else { break };
        match kind {
            0 => s.name = String::from_utf8_lossy(v).trim_matches('\0').to_string(),
            2 => s.peer = u32_at(o + 4),
            4 => s.unread = u32_at(o + 4)?,
            _ => {}
        }
        o += len.max(4).next_multiple_of(4);
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};

    #[test]
    fn unread_messages_are_seen() {
        let dir = std::env::temp_dir().join(format!("lockdot-focus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wayland-t");
        let listener = UnixListener::bind(&path).unwrap();
        let client = UnixStream::connect(&path).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        let link = std::fs::read_link(format!("/proc/self/fd/{}", client.as_raw_fd())).unwrap();
        let ino: u32 = link.to_str().unwrap().trim_start_matches("socket:[").trim_end_matches(']').parse().unwrap();
        assert!(sockets(std::process::id()).contains(&ino));
        let diag = Diag::open().unwrap();
        let sock = diag.get(ino).unwrap();
        assert_eq!(sock.unread, 0);
        assert!(diag.get(sock.peer.unwrap()).unwrap().name.ends_with("/wayland-t"));
        server.write_all(&[0; 112]).unwrap();
        assert_eq!(diag.unread(&[ino]), 112);
        assert!(diag.get(u32::MAX - 1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
