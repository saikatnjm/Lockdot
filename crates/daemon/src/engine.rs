//! The protection engine: watches new processes, freezes locked apps,
//! opens the lock screen, and handles unlocks, relocks and lockouts.

use crate::{bio, camera, events, focus, os};
use lockdot_core::apps::ProcInfo;
use lockdot_core::config::Config;
use lockdot_core::ipc::{ArcStream, Request, Response, StatusInfo};
use lockdot_core::{audit, secret};
use std::collections::{HashMap, HashSet};
use std::process::Child;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub enum TrayCmd {
    Open,
    LockAll,
    ShowWaiting,
    ToggleGuest,
    Quit,
}

pub enum Msg {
    /// A request from a client, its reply channel, and (for lock screens) the stream.
    Req(Request, Sender<Response>, Option<ArcStream>),
    ScreenLocked,
    BioDone { prompt: Option<u64>, result: Result<bool, String>, reply: Sender<Response> },
    Tray(TrayCmd),
}

/// How long after first seeing a process we keep re-checking it (fork → exec race).
const YOUNG: Duration = Duration::from_secs(3);
const FAST_TICK: Duration = Duration::from_millis(120);
const SLOW_TICK: Duration = Duration::from_millis(1000);
const MAX_LOCKOUT_SECS: u64 = 15 * 60;

struct Tracked {
    app: Option<String>,
    first_seen: Instant,
    /// App came from the parent, not from matching this process itself.
    inherited: bool,
    exe: Option<String>,
}

enum Status {
    Locked,
    Waiting(u64),
    Unlocked { at: Instant, empty_since: Option<Instant> },
}

struct Group {
    apps: Vec<String>,
    pids: HashSet<u32>,
    /// Frozen at launch (cancel closes it) vs. frozen while open (cancel keeps it frozen).
    from_launch: bool,
    conn: Option<ArcStream>,
    child: Option<Child>,
    helper_replies: Vec<Sender<Response>>,
    created: Instant,
    retries: u32,
    /// Notices when you go back to the app while no lock screen is up.
    watch: Option<focus::Watch>,
}

/// Fingerprint probe cache: (checked at, method name, probe running).
type BioCache = std::sync::Arc<std::sync::Mutex<(Option<Instant>, Option<String>, bool)>>;

/// Programs that commonly replace themselves with another program (`exec`).
fn may_exec(exe: &str) -> bool {
    let base = lockdot_core::apps::file_name(exe);
    lockdot_core::apps::is_never_lock(&base)
        || ["sh", "bash", "dash", "zsh", "fish", "ksh", "env", "nohup", "setsid", "flatpak-spawn", "xdg-open", "gio", "snap", "bwrap", "run", "launcher", "AppRun"]
            .iter()
            .any(|n| base == *n || base.starts_with(&format!("{n}-")))
        || base.ends_with(".sh")
        || base.ends_with("-wrapper")
        || base.ends_with("-launcher")
}

pub struct Engine {
    cfg: Config,
    procs: HashMap<u32, Tracked>,
    status: HashMap<String, Status>,
    app_pids: HashMap<String, HashSet<u32>>,
    groups: HashMap<u64, Group>,
    next_group: u64,
    failed: u32,
    lockout_level: u32,
    lockout_until: Option<Instant>,
    paused_until: Option<Instant>,
    tamper_warning: Option<String>,
    tx: Sender<Msg>,
    #[cfg(target_os = "linux")]
    tray: Option<crate::tray::Handle>,
    biometric: BioCache,
    first_scan: bool,
    last_exe_check: Instant,
    /// Newest pid seen at the last full scan (skip scans when nothing started).
    last_pid: Option<u32>,
    last_full_scan: Instant,
    last_heartbeat: Instant,
    last_helper_sync: Vec<String>,
    /// Apps that had a running process when this scan began. A process of an
    /// app that wasn't running is a new start and asks again.
    alive_before: HashSet<String>,
    /// During a settings rescan: the processes already running and the apps
    /// locked before it. Only those processes of newly locked apps are adopted.
    adopt: Option<(HashSet<u32>, HashSet<String>)>,
    /// Apps locked at the last scan.
    locked_seen: HashSet<String>,
    /// Apps whose lock turned on in the last scan (switch, profile, schedule,
    /// end of a pause): copies already open are locked right away.
    newly_locked: Vec<String>,
    xserver: focus::XServer,
    quit: bool,
}

impl Engine {
    pub fn new(tx: Sender<Msg>, tamper_warning: Option<String>) -> Engine {
        Engine {
            cfg: Config::load(),
            procs: HashMap::new(),
            status: HashMap::new(),
            app_pids: HashMap::new(),
            groups: HashMap::new(),
            next_group: 1,
            failed: 0,
            lockout_level: 0,
            lockout_until: None,
            paused_until: None,
            tamper_warning,
            tx,
            #[cfg(target_os = "linux")]
            tray: None,
            biometric: Default::default(),
            first_scan: true,
            last_exe_check: Instant::now(),
            last_pid: None,
            last_full_scan: Instant::now(),
            last_heartbeat: Instant::now().checked_sub(Duration::from_secs(3600)).unwrap_or_else(Instant::now),
            last_helper_sync: vec![],
            alive_before: HashSet::new(),
            adopt: None,
            locked_seen: HashSet::new(),
            newly_locked: vec![],
            xserver: Default::default(),
            quit: false,
        }
    }

    pub fn run(mut self, rx: Receiver<Msg>) {
        #[cfg(target_os = "linux")]
        {
            self.show_tray();
        }
        // First scan: apps already open when protection starts are frozen too
        // (but never closed if the lock screen is cancelled).
        self.scan();
        self.first_scan = false;
        let mut last_scan = Instant::now();
        while !self.quit && !crate::terminated() {
            let tick = if self.cfg.locked_apps().is_empty() || self.paused() { SLOW_TICK } else { FAST_TICK };
            let wait = tick.saturating_sub(last_scan.elapsed());
            match rx.recv_timeout(wait) {
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if last_scan.elapsed() >= tick {
                // Cheap check first: if no process started, a full scan only
                // needs to run about once a second (to notice exits and execs).
                let newest = os::last_pid();
                let now = Instant::now();
                // Young processes may still `exec` into an app: keep watching them every tick.
                let young = self.procs.values().any(|t| (t.app.is_none() || t.inherited) && now.duration_since(t.first_seen) < YOUNG);
                let idle = !young
                    && newest.is_some()
                    && newest == self.last_pid
                    && self.last_full_scan.elapsed() < SLOW_TICK
                    // A locked app's process quit: notice it now (relock on exit),
                    // not in a second. Other apps can wait: checking costs CPU.
                    && self.locked_seen.iter().filter_map(|a| self.app_pids.get(a)).flatten().all(|p| os::is_alive(*p));
                if !idle {
                    self.last_pid = newest;
                    self.last_full_scan = Instant::now();
                    self.scan();
                }
                self.housekeeping();
                last_scan = Instant::now();
            }
        }
        self.shutdown();
    }

    // ---------- state helpers ----------

    fn paused(&self) -> bool {
        self.paused_until.is_some_and(|t| Instant::now() < t)
    }

    fn locked_now(&self) -> HashSet<String> {
        if self.paused() || !self.cfg.is_set_up() {
            return HashSet::new();
        }
        self.cfg.locked_now().into_iter().map(|a| a.id.clone()).collect()
    }

    fn app_name(&self, id: &str) -> String {
        self.cfg.app(id).map(|a| a.name.clone()).unwrap_or_else(|| id.to_string())
    }

    /// Lockdot itself and its lock screens must never be frozen.
    fn is_ours(p: &ProcInfo) -> bool {
        let me = std::process::id();
        if p.pid == me || p.ppid == me {
            return true;
        }
        let base = p.exe.as_deref().map(lockdot_core::apps::file_name).unwrap_or_default();
        base.starts_with("lockdot") || p.name.starts_with("lockdot")
    }

    fn match_app(&self, p: &ProcInfo) -> Option<String> {
        if let Some(exe) = &p.exe {
            let base = lockdot_core::apps::file_name(exe);
            // Shared programs (shells, interpreters) only match through the app's
            // own cgroup or, for apps that are scripts, the script's name; never
            // by their exe name or path.
            if lockdot_core::apps::is_never_lock(&base) {
                return self
                    .cfg
                    .apps
                    .iter()
                    .find(|a| {
                        p.cgroup.as_deref().is_some_and(|cg| a.matcher.cgroup_tags.iter().any(|t| cg.contains(t.as_str())))
                            || a.matcher.matches_script(&base, &p.name)
                    })
                    .map(|a| a.id.clone());
            }
        }
        self.cfg.apps.iter().find(|a| a.matcher.matches(p)).map(|a| a.id.clone())
    }

    fn lockout_left(&self) -> u32 {
        self.lockout_until
            .map(|t| t.saturating_duration_since(Instant::now()).as_secs() as u32)
            .filter(|s| *s > 0)
            .unwrap_or(0)
    }

    fn attempts_left(&self) -> u32 {
        self.cfg.security.max_attempts.max(1).saturating_sub(self.failed)
    }

    // ---------- scanning ----------

    fn alive_apps(&self) -> HashSet<String> {
        self.app_pids.iter().filter(|(_, s)| !s.is_empty()).map(|(a, _)| a.clone()).collect()
    }

    fn scan(&mut self) {
        let alive = self.alive_apps();
        self.scan_from(alive);
        let ids = std::mem::take(&mut self.newly_locked);
        self.relock(ids, "lock turned on", false, false);
    }

    fn scan_from(&mut self, alive_before: HashSet<String>) {
        self.alive_before = alive_before;
        let pids = os::list_pids();
        let alive: HashSet<u32> = pids.iter().copied().collect();

        // Gone processes. An app's process that exited but wasn't collected
        // yet (a zombie) is gone too: the app has quit.
        let gone: Vec<u32> = self
            .procs
            .iter()
            .filter(|(p, t)| !alive.contains(p) || (t.app.as_ref().is_some_and(|a| self.locked_seen.contains(a)) && !os::is_alive(**p)))
            .map(|(p, _)| *p)
            .collect();
        for pid in gone {
            if let Some(t) = self.procs.remove(&pid)
                && let Some(app) = t.app
                    && let Some(set) = self.app_pids.get_mut(&app) {
                        set.remove(&pid);
                        // Its last copy quit since the previous scan: a copy
                        // seen in this same scan is a new start, however
                        // quickly it followed (scans can be far apart).
                        if set.is_empty() {
                            self.alive_before.remove(&app);
                        }
                    }
            for g in self.groups.values_mut() {
                g.pids.remove(&pid);
            }
        }

        let locked = self.locked_now();
        let now = Instant::now();
        // About once a second, look again at older processes that may have
        // exec'd into a locked app (wrappers, `exec firefox` in a terminal).
        let exe_check = now.duration_since(self.last_exe_check) >= Duration::from_secs(1);
        if exe_check {
            self.last_exe_check = now;
        }
        for pid in pids {
            let recheck = match self.procs.get(&pid) {
                None => true,
                Some(t) if (t.app.is_none() || t.inherited) && now.duration_since(t.first_seen) < YOUNG => true,
                // Any program may `exec` into an app (Linux, macOS); on Windows
                // a program can't become another one, so only launchers there.
                Some(t) if exe_check && (t.app.is_none() || t.inherited) && t.exe.as_deref().is_some_and(|e| cfg!(unix) || may_exec(e)) => {
                    os::proc_exe(pid).is_some_and(|e| Some(&e) != t.exe.as_ref())
                }
                _ => false,
            };
            if !recheck {
                continue;
            }
            let Some(info) = os::proc_info(pid) else { continue };
            if Self::is_ours(&info) {
                self.procs.insert(pid, Tracked { app: None, first_seen: now - YOUNG, inherited: false, exe: None });
                continue;
            }
            let old = self.procs.get(&pid).and_then(|t| t.app.clone());
            let mut app = self.match_app(&info);
            let mut inherited = false;
            if app.is_none() {
                // Children of a tracked app belong to it. Not a terminal's: what
                // runs inside keeps going (builds, servers), only its window locks.
                if let Some(parent_app) = self.procs.get(&info.ppid).and_then(|t| t.app.clone())
                    && !self.cfg.app(&parent_app).is_some_and(|a| a.matcher.terminal)
                    && !matches!(self.status.get(&parent_app), None | Some(Status::Locked)) {
                        app = Some(parent_app);
                        inherited = true;
                    }
            }
            let first_seen = self.procs.get(&pid).map(|t| t.first_seen).unwrap_or(now);
            self.procs.insert(pid, Tracked { app: app.clone(), first_seen, inherited, exe: info.exe.clone() });
            if old == app {
                continue;
            }
            if let Some(o) = old
                && let Some(set) = self.app_pids.get_mut(&o) {
                    set.remove(&pid);
                }
            if let Some(id) = app {
                self.app_pids.entry(id.clone()).or_default().insert(pid);
                self.on_new_process(&id, pid, locked.contains(&id));
            }
        }
        self.newly_locked = locked.difference(&self.locked_seen).cloned().collect();
        self.newly_locked.sort();
        self.locked_seen = locked;
    }

    fn on_new_process(&mut self, id: &str, pid: u32, locked: bool) {
        // Copies already running when a lock is turned on are an open session
        // here; the caller then locks them together, on one lock screen.
        let adopt = self.adopt.as_ref().is_some_and(|(pids, before)| pids.contains(&pid) && !before.contains(id));
        // Every earlier copy has quit, so this is a new start: it asks again,
        // also within the few seconds before relock-on-exit kicks in.
        let fresh = self.cfg.relock.on_app_exit
            && !self.alive_before.contains(id)
            && !self.app_pids.get(id).is_some_and(|s| s.iter().any(|p| *p != pid));
        let status = self.status.entry(id.to_string()).or_insert(Status::Locked);
        if !locked || adopt {
            if matches!(status, Status::Locked) {
                *status = Status::Unlocked { at: Instant::now(), empty_since: None };
            }
            return;
        }
        if fresh && matches!(status, Status::Unlocked { .. }) {
            *status = Status::Locked;
        }
        match status {
            Status::Unlocked { empty_since, .. } => *empty_since = None,
            Status::Waiting(g) => {
                let g = *g;
                // Frozen already, only matched again after a settings change.
                // Windows counts freezes: a second one would outlast the PIN.
                if self.groups.get(&g).is_some_and(|group| group.pids.contains(&pid)) {
                    return;
                }
                if !os::suspend(pid) {
                    return; // not ours to stop (another user's process)
                }
                // A new copy: you opened the app again.
                if let Some(group) = self.groups.get_mut(&g) {
                    group.pids.insert(pid);
                }
                self.open_prompt(g);
            }
            Status::Locked => {
                if !os::suspend(pid) {
                    return;
                }
                let from_launch = !self.first_scan;
                let g = self.new_group(vec![id.to_string()], HashSet::from([pid]), from_launch);
                self.open_prompt(g);
                audit::log("blocked", Some(&self.app_name(id)), None);
            }
        }
    }

    fn new_group(&mut self, apps: Vec<String>, pids: HashSet<u32>, from_launch: bool) -> u64 {
        let id = self.next_group;
        self.next_group += 1;
        for a in &apps {
            self.status.insert(a.clone(), Status::Waiting(id));
        }
        self.groups.insert(
            id,
            Group { apps, pids, from_launch, conn: None, child: None, helper_replies: vec![], created: Instant::now(), retries: 0, watch: None },
        );
        self.refresh_tray();
        id
    }

    fn open_prompt(&mut self, g: u64) {
        let Some(group) = self.groups.get_mut(&g) else { return };
        if group.child.is_some() || group.conn.is_some() {
            return;
        }
        match std::process::Command::new(os::ui_binary()).arg("prompt").arg(g.to_string()).spawn() {
            Ok(c) => group.child = Some(c),
            Err(e) => {
                // Never leave an app frozen with no way to unlock it.
                crate::log(&format!("could not open the lock screen: {e}"));
                self.drop_group(g, Response::Close);
            }
        }
    }

    // ---------- periodic work ----------

    fn housekeeping(&mut self) {
        let now = Instant::now();

        // You went back to a frozen app: ask now.
        let mut visited = vec![];
        let mut watching = false;
        for (id, g) in self.groups.iter_mut() {
            if let Some(w) = g.watch.as_mut() {
                watching = true;
                // Keep watching behind an open lock screen too, to know what's active.
                if w.visited(&g.pids, &mut self.xserver) && g.child.is_none() && g.conn.is_none() {
                    visited.push(*id);
                }
            }
        }
        if !watching {
            self.xserver.close();
        }
        for g in visited {
            self.open_prompt(g);
        }

        // Lock screens that went away without an answer.
        let mut exited = vec![];
        let mut reopen = vec![];
        for (id, g) in self.groups.iter_mut() {
            if let Some(c) = g.child.as_mut()
                && let Ok(Some(_)) = c.try_wait() {
                    g.child = None;
                    g.conn = None;
                    // Exited without Cancel or unlock: it crashed. Show it again a couple of times.
                    if g.retries < 2 {
                        g.retries += 1;
                        reopen.push(*id);
                    } else {
                        exited.push(*id);
                    }
                }
        }
        for id in reopen {
            self.open_prompt(id);
        }
        for id in exited {
            self.cancel_group(id, "lock screen closed");
        }

        // Groups whose processes all exited.
        let empty: Vec<u64> = self
            .groups
            .iter()
            .filter(|(_, g)| g.pids.is_empty() && g.helper_replies.is_empty() && now.duration_since(g.created) > Duration::from_secs(1))
            .map(|(id, _)| *id)
            .collect();
        for g in empty {
            self.drop_group(g, Response::Close);
        }

        // Relock rules for unlocked apps.
        let mut relock = vec![];
        let ids: Vec<String> = self.status.keys().cloned().collect();
        for id in ids {
            let alive = self.app_pids.get(&id).map(|s| !s.is_empty()).unwrap_or(false);
            let minutes = self.cfg.app(&id).and_then(|a| a.relock_minutes).unwrap_or(self.cfg.relock.after_minutes);
            let on_exit = self.cfg.relock.on_app_exit;
            if let Some(Status::Unlocked { at, empty_since }) = self.status.get_mut(&id) {
                if alive {
                    *empty_since = None;
                } else if empty_since.is_none() {
                    *empty_since = Some(now);
                }
                let exited = on_exit && empty_since.is_some_and(|t| now.duration_since(t) > Duration::from_secs(2));
                if exited {
                    self.status.insert(id.clone(), Status::Locked);
                    continue;
                }
                if minutes > 0 && now.duration_since(*at) >= Duration::from_secs(minutes as u64 * 60) {
                    relock.push(id);
                }
            }
        }
        if !relock.is_empty() {
            self.relock(relock, "timer", self.cfg.relock.close_on_relock, false);
        }

        // Pause ended.
        if self.paused_until.is_some_and(|t| now >= t) {
            self.paused_until = None;
            audit::log("resumed", None, None);
            self.refresh_tray();
            self.scan(); // locks what was opened meanwhile
        }

        if now.duration_since(self.last_heartbeat) > Duration::from_secs(30) {
            self.last_heartbeat = now;
            let _ = std::fs::write(lockdot_core::paths::running_marker(), chrono::Utc::now().timestamp().to_string());
            self.sync_helper();
        }
    }

    /// Lock open apps again. Closed apps simply become locked.
    /// `close` closes them instead of freezing them. `quiet` shows no lock
    /// screen yet: each app asks when you go back to it.
    fn relock(&mut self, ids: Vec<String>, reason: &str, close: bool, quiet: bool) {
        if self.paused() {
            return;
        }
        let locked = self.locked_now();
        let ids: Vec<String> = ids.into_iter().filter(|i| locked.contains(i)).collect();
        let mut frozen_apps = vec![];
        let mut frozen_pids = HashSet::new();
        for id in ids {
            if !matches!(self.status.get(&id), Some(Status::Unlocked { .. })) {
                continue;
            }
            let pids: Vec<u32> = self.app_pids.get(&id).map(|s| s.iter().copied().collect()).unwrap_or_default();
            if pids.is_empty() {
                self.status.insert(id, Status::Locked);
                continue;
            }
            if close {
                for p in &pids {
                    os::kill(*p);
                }
                self.status.insert(id.clone(), Status::Locked);
            } else {
                for p in &pids {
                    os::suspend(*p);
                }
                if quiet && focus::SUPPORTED {
                    let pids: HashSet<u32> = pids.into_iter().collect();
                    let watch = focus::Watch::new(&pids, false);
                    let g = self.new_group(vec![id.clone()], pids, false);
                    if let Some(group) = self.groups.get_mut(&g) {
                        group.watch = Some(watch);
                    }
                } else {
                    frozen_pids.extend(pids);
                    frozen_apps.push(id.clone());
                }
            }
            audit::log("relocked", Some(&self.app_name(&id)), Some(reason));
        }
        if !frozen_apps.is_empty() {
            let g = self.new_group(frozen_apps, frozen_pids, false);
            self.open_prompt(g);
        }
    }

    fn lock_all(&mut self, reason: &str, quiet: bool) {
        let ids: Vec<String> = self
            .status
            .iter()
            .filter(|(_, s)| matches!(s, Status::Unlocked { .. }))
            .map(|(k, _)| k.clone())
            .filter(|k| self.cfg.locked_apps().iter().any(|a| &a.id == k))
            .collect();
        self.relock(ids, reason, self.cfg.relock.close_on_relock, quiet);
    }

    // ---------- resolving lock screens ----------

    fn unlock_group(&mut self, g: u64) {
        let Some(group) = self.groups.remove(&g) else { return };
        for p in &group.pids {
            os::resume(*p);
        }
        let now = Instant::now();
        let names: Vec<String> = group.apps.iter().map(|a| self.app_name(a)).collect();
        for a in &group.apps {
            self.status.insert(a.clone(), Status::Unlocked { at: now, empty_since: None });
        }
        for r in group.helper_replies {
            let _ = r.send(Response::Verified { ok: true, attempts_left: 0, wait_secs: 0 });
        }
        if let Some(mut c) = group.conn {
            let _ = c.send(&Response::Unlocked);
        }
        reap(group.child);
        audit::log("unlocked", Some(&names.join(", ")), None);
        self.refresh_tray();
    }

    fn cancel_group(&mut self, g: u64, why: &str) {
        let Some(group) = self.groups.get_mut(&g) else { return };
        for r in group.helper_replies.drain(..) {
            let _ = r.send(Response::Verified { ok: false, attempts_left: 0, wait_secs: 0 });
        }
        if group.from_launch {
            let pids: Vec<u32> = group.pids.iter().copied().collect();
            for p in pids {
                os::kill(p);
            }
            let names: Vec<String> = group.apps.clone();
            self.drop_group(g, Response::Close);
            for a in &names {
                audit::log("cancelled", Some(&self.app_name(a)), Some(why));
            }
        } else {
            // Stay frozen; it asks again when the user goes back to it (or from
            // the tray, or Unlock in Lockdot).
            match group.watch.as_mut() {
                Some(w) => w.closed(),
                None => group.watch = Some(focus::Watch::new(&group.pids, true)),
            }
            group.conn = None;
            if let Some(c) = group.child.take() {
                kill_reap(c);
            }
        }
        self.refresh_tray();
    }

    /// Forget a group: resume anything still frozen and mark its apps locked.
    fn drop_group(&mut self, g: u64, push: Response) {
        let Some(mut group) = self.groups.remove(&g) else { return };
        for p in &group.pids {
            os::resume(*p);
        }
        let now = Instant::now();
        for a in &group.apps {
            // Still running (pause, profile change): treat as an open session so its
            // new child processes are not frozen one by one.
            let alive = self.app_pids.get(a).is_some_and(|s| s.iter().any(|p| !group.pids.contains(p) || os::is_alive(*p)));
            let st = if alive && !group.from_launch { Status::Unlocked { at: now, empty_since: None } } else { Status::Locked };
            self.status.insert(a.clone(), st);
        }
        for r in group.helper_replies.drain(..) {
            let _ = r.send(Response::Verified { ok: false, attempts_left: 0, wait_secs: 0 });
        }
        if let Some(mut c) = group.conn.take() {
            let _ = c.send(&push);
        }
        if let Some(c) = group.child.take() {
            kill_reap(c);
        }
        self.refresh_tray();
    }

    /// Release every frozen app (pause, quit, profile change).
    fn release_all(&mut self) {
        let ids: Vec<u64> = self.groups.keys().copied().collect();
        for g in ids {
            self.drop_group(g, Response::Close);
        }
    }

    fn release_unlocked_groups(&mut self) {
        let locked = self.cfg.locked_apps().iter().map(|a| a.id.clone()).collect::<HashSet<_>>();
        let mut stale = vec![];
        for (id, g) in self.groups.iter_mut() {
            if g.apps.iter().all(|a| !locked.contains(a)) {
                stale.push(*id);
                continue;
            }
            // Some apps of a shared lock screen are no longer locked: free those.
            let (keep, free): (Vec<_>, Vec<_>) = g.apps.drain(..).partition(|a| locked.contains(a));
            g.apps = keep;
            for a in free {
                for p in self.app_pids.get(&a).into_iter().flatten() {
                    if g.pids.remove(p) {
                        os::resume(*p);
                    }
                }
                self.status.insert(a, Status::Unlocked { at: Instant::now(), empty_since: None });
            }
        }
        for g in stale {
            self.drop_group(g, Response::Close);
        }
    }

    // ---------- secrets ----------

    /// Check a secret with lockout handling. Returns the Verified reply.
    /// The shared own unlock method of every app in a lock screen, if they have one.
    fn group_lock(&self, g: u64) -> Option<lockdot_core::config::AppLock> {
        let group = self.groups.get(&g)?;
        let mut locks = group.apps.iter().map(|a| self.cfg.app(a).and_then(|r| r.lock.clone()));
        let first = locks.next()??;
        locks.all(|l| l.as_ref() == Some(&first)).then_some(first)
    }

    fn check_secret(&mut self, secret: &str, recovery: bool) -> (bool, Response) {
        let wait = self.lockout_left();
        if wait > 0 {
            return (false, Response::Verified { ok: false, attempts_left: 0, wait_secs: wait });
        }
        let hash = if recovery { self.cfg.recovery_hash.clone() } else { self.cfg.secret_hash.clone() };
        let candidate = if recovery { secret::normalize_recovery(secret) } else { secret.to_string() };
        let ok = hash.as_deref().is_some_and(|h| secret::verify(&candidate, h));
        if ok {
            self.failed = 0;
            self.lockout_level = 0;
            self.lockout_until = None;
            return (true, Response::Verified { ok: true, attempts_left: self.cfg.security.max_attempts, wait_secs: 0 });
        }
        self.failed += 1;
        let mut wait_secs = 0;
        if self.failed >= self.cfg.security.max_attempts.max(1) {
            self.lockout_level += 1;
            let secs = (self.cfg.security.lockout_seconds.max(5) as u64)
                .saturating_mul(1 << (self.lockout_level - 1).min(10))
                .min(MAX_LOCKOUT_SECS);
            self.lockout_until = Some(Instant::now() + Duration::from_secs(secs));
            self.failed = 0;
            wait_secs = secs as u32;
            let app = self.groups.values().next().map(|g| g.apps.iter().map(|a| self.app_name(a)).collect::<Vec<_>>().join(", "));
            if self.cfg.security.intruder_photo {
                camera::capture_async(app.clone());
            }
            audit::log("lockout", app.as_deref(), Some(&format!("{secs}s wait after wrong tries")));
        } else {
            audit::log("wrong-secret", None, None);
        }
        (false, Response::Verified { ok: false, attempts_left: self.attempts_left(), wait_secs })
    }

    /// Fingerprint method to offer: only when available and turned on.
    fn biometric_name(&mut self) -> Option<String> {
        if !self.cfg.security.biometrics {
            return None;
        }
        self.biometric_available()
    }

    /// Fingerprint availability, probed on a background thread (it can be slow).
    fn biometric_available(&mut self) -> Option<String> {
        let mut b = self.biometric.lock().unwrap();
        let stale = b.0.is_none_or(|at| at.elapsed() > Duration::from_secs(60));
        if stale && !b.2 {
            b.2 = true;
            let shared = self.biometric.clone();
            std::thread::spawn(move || {
                let v = bio::available();
                *shared.lock().unwrap() = (Some(Instant::now()), v, false);
            });
        }
        b.1.clone()
    }

    // ---------- messages ----------

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Req(req, reply, stream) => {
                if let Some(resp) = self.request(req, &reply, stream) {
                    let _ = reply.send(resp);
                }
            }
            Msg::ScreenLocked => {
                if self.cfg.relock.on_screen_lock {
                    self.lock_all("screen locked", false);
                }
            }
            Msg::BioDone { prompt, result, reply } => match result {
                Ok(true) => {
                    self.failed = 0;
                    self.lockout_level = 0;
                    self.lockout_until = None;
                    if let Some(g) = prompt {
                        self.unlock_group(g);
                    }
                    let _ = reply.send(Response::Verified { ok: true, attempts_left: self.cfg.security.max_attempts, wait_secs: 0 });
                }
                Ok(false) => {
                    let _ = reply.send(Response::BiometricFailed { message: "Not recognised. Try again or use your PIN.".into() });
                }
                Err(e) => {
                    let _ = reply.send(Response::BiometricFailed { message: e });
                }
            },
            Msg::Tray(cmd) => match cmd {
                TrayCmd::Open => spawn_ui(&[]),
                TrayCmd::LockAll => self.lock_all("tray", false),
                TrayCmd::ShowWaiting => self.show_waiting(),
                TrayCmd::ToggleGuest => {
                    let guest = self.cfg.profiles.iter().find(|p| p.lock_everything).map(|p| p.name.clone());
                    if self.cfg.profile().lock_everything {
                        // Leaving Guest mode lowers protection: ask in the app.
                        spawn_ui(&["profile"]);
                    } else if let Some(name) = guest {
                        self.set_profile(&name);
                    }
                }
                TrayCmd::Quit => self.quit_app(),
            },
        }
    }

    /// The tray's Quit closes Lockdot's window and icon. Protection stays on:
    /// turning that off needs the PIN, inside the app.
    fn quit_app(&mut self) {
        if !self.cfg.is_set_up() {
            self.quit = true; // nothing to protect yet
            return;
        }
        spawn_ui(&["close"]);
        #[cfg(target_os = "linux")]
        if let Some(t) = self.tray.take() {
            t.shutdown();
        }
        events::notify("Your apps stay locked", "Lockdot keeps protecting them. Open Lockdot to bring the icon back or to turn protection off.");
    }

    /// Put the tray icon (back) up.
    fn show_tray(&mut self) {
        #[cfg(target_os = "linux")]
        if self.tray.is_none() && std::env::var_os("LOCKDOT_NO_TRAY").is_none() {
            self.tray = crate::tray::start(self.tx.clone(), self.tray_state());
        }
    }

    /// Ask for every waiting app, the quietly locked ones on one lock screen.
    fn show_waiting(&mut self) {
        let mut quiet: Vec<u64> = self.groups.iter().filter(|(_, g)| g.watch.is_some() && g.child.is_none() && g.conn.is_none()).map(|(id, _)| *id).collect();
        quiet.sort();
        if let Some((first, rest)) = quiet.split_first() {
            for id in rest {
                let Some(g) = self.groups.remove(id) else { continue };
                for a in &g.apps {
                    self.status.insert(a.clone(), Status::Waiting(*first));
                }
                if let Some(into) = self.groups.get_mut(first) {
                    into.apps.extend(g.apps);
                    into.pids.extend(g.pids);
                }
            }
        }
        let ids: Vec<u64> = self.groups.keys().copied().collect();
        for g in ids {
            self.open_prompt(g);
        }
    }

    fn set_profile(&mut self, name: &str) {
        self.scan(); // see Request::Reload
        // Start from what is on disk so changes saved by the app are kept
        // (but never from an unreadable file over a good config).
        let disk = Config::load();
        if disk.is_set_up() || !self.cfg.is_set_up() {
            self.cfg = disk;
        }
        let Some(p) = self.cfg.profiles.iter().find(|p| p.name == name).cloned() else { return };
        self.cfg.active_profile = p.name.clone();
        let _ = self.cfg.save();
        audit::log("profile", None, Some(&p.name));
        self.release_unlocked_groups();
        self.rescan_all(p.lock_everything);
        self.refresh_tray();
    }

    /// Re-match every known process (after settings change) and lock the open
    /// apps whose lock was just turned on, or every locked app (`all`: Guest).
    fn rescan_all(&mut self, all: bool) {
        let alive = self.alive_apps();
        self.adopt = Some((self.procs.keys().copied().collect(), self.locked_seen.clone()));
        self.procs.clear();
        self.app_pids.clear();
        self.scan_from(alive);
        self.adopt = None;
        let newly = std::mem::take(&mut self.newly_locked);
        if all {
            self.relock(self.locked_seen.iter().cloned().collect(), "guest mode", self.cfg.relock.close_on_relock, true);
        } else {
            self.relock(newly, "lock turned on", false, true);
        }
        self.sync_helper();
    }

    /// Returns None when the reply is sent later (biometrics, helper).
    fn request(&mut self, req: Request, reply: &Sender<Response>, stream: Option<ArcStream>) -> Option<Response> {
        Some(match req {
            Request::Status => Response::Status(self.status_info()),
            Request::Reload => {
                // Catch up on what started under the old settings first, so
                // open apps and new starts are told apart.
                self.scan();
                let old_profile = self.cfg.active_profile.clone();
                self.cfg = Config::load();
                self.biometric.lock().unwrap().0 = None;
                self.release_unlocked_groups();
                self.rescan_all(self.cfg.active_profile != old_profile && self.cfg.profile().lock_everything);
                self.refresh_tray();
                Response::Ok
            }
            Request::LockAll { quiet } => {
                self.lock_all("lock all", quiet);
                Response::Ok
            }
            Request::ShowWaiting => {
                self.show_waiting();
                Response::Ok
            }
            Request::ShowTray => {
                self.show_tray();
                Response::Ok
            }
            Request::PromptHello { prompt } => {
                let own = self.group_lock(prompt);
                let Some(group) = self.groups.get(&prompt) else {
                    return Some(Response::Close);
                };
                let apps = group.apps.clone();
                let names: Vec<String> = apps.iter().map(|a| self.app_name(a)).collect();
                let icon = apps.first().and_then(|a| self.cfg.app(a)).and_then(|a| a.icon.clone());
                let biometric = self.biometric_name();
                if let Some(g) = self.groups.get_mut(&prompt) {
                    g.conn = stream;
                }
                Response::PromptInfo {
                    app_name: names.join(", "),
                    app_icon: icon,
                    lock_type: own.as_ref().map(|l| l.lock_type).unwrap_or(self.cfg.lock_type),
                    pin_length: own.as_ref().map(|l| l.pin_length).unwrap_or(self.cfg.pin_length),
                    biometric,
                    attempts_left: self.attempts_left(),
                    wait_secs: self.lockout_left(),
                    decoy: self.cfg.security.decoy,
                }
            }
            Request::Verify { prompt, secret } => {
                // The app's own secret, or the main one.
                let own_ok = self.lockout_left() == 0
                    && prompt.and_then(|g| self.group_lock(g)).is_some_and(|l| secret::verify(&secret, &l.secret_hash));
                let (ok, resp) = if own_ok {
                    self.failed = 0;
                    self.lockout_level = 0;
                    (true, Response::Verified { ok: true, attempts_left: self.cfg.security.max_attempts, wait_secs: 0 })
                } else {
                    self.check_secret(&secret, false)
                };
                if ok
                    && let Some(g) = prompt {
                        // Reply first so the lock screen closes cleanly, then resume.
                        let _ = reply.send(resp);
                        self.unlock_group(g);
                        return None;
                    }
                resp
            }
            Request::Cancel { prompt } => {
                self.cancel_group(prompt, "cancelled");
                Response::Ok
            }
            Request::Biometric { prompt } => {
                if self.lockout_left() > 0 {
                    return Some(Response::BiometricFailed { message: "Too many tries. Please wait.".into() });
                }
                let Some(name) = self.biometric_name() else {
                    return Some(Response::BiometricFailed { message: "No fingerprint set up".into() });
                };
                let tx = self.tx.clone();
                let reply = reply.clone();
                let reason = match prompt.and_then(|g| self.groups.get(&g)) {
                    Some(g) => format!("unlock {}", g.apps.iter().map(|a| self.app_name(a)).collect::<Vec<_>>().join(", ")),
                    None => "open Lockdot".to_string(),
                };
                std::thread::spawn(move || {
                    let _ = name;
                    let result = bio::verify(&reason);
                    let _ = tx.send(Msg::BioDone { prompt, result, reply });
                });
                return None;
            }
            Request::Recover { code, lock_type, new_secret } => {
                let (ok, resp) = self.check_secret(&code, true);
                if !ok {
                    return Some(resp);
                }
                if let Err(m) = secret::validate(lock_type, &new_secret) {
                    return Some(Response::Error { message: m.into() });
                }
                let disk = Config::load();
                let mut next = if disk.is_set_up() { disk } else { self.cfg.clone() };
                next.lock_type = lock_type;
                next.pin_length = if lock_type == secret::LockType::Pin { new_secret.len() as u32 } else { 0 };
                next.secret_hash = Some(secret::hash(&new_secret));
                if let Err(e) = next.save() {
                    return Some(Response::Error { message: e.to_string() });
                }
                self.cfg = next;
                audit::log("recovered", None, Some("secret reset with recovery code"));
                resp
            }
            Request::Pause { secret, minutes } => {
                // Turning protection back on never needs the secret.
                let (ok, resp) = if self.cfg.is_set_up() && minutes > 0 { self.check_secret(&secret, false) } else { (true, Response::Verified { ok: true, attempts_left: 0, wait_secs: 0 }) };
                if !ok {
                    return Some(resp);
                }
                if minutes == 0 {
                    self.paused_until = None;
                    audit::log("resumed", None, None);
                    self.scan(); // locks what was opened meanwhile
                } else {
                    self.locked_seen.clear();
                    self.paused_until = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60));
                    self.release_all();
                    audit::log("paused", None, Some(&format!("{minutes} min")));
                }
                self.refresh_tray();
                resp
            }
            Request::SetProfile { name, secret } => {
                let Some(target) = self.cfg.profiles.iter().find(|p| p.name == name).cloned() else {
                    return Some(Response::Error { message: "No such profile".into() });
                };
                if !target.lock_everything {
                    let (ok, resp) = self.check_secret(secret.as_deref().unwrap_or(""), false);
                    if !ok {
                        return Some(resp);
                    }
                }
                self.set_profile(&name);
                Response::Ok
            }
            Request::Quit { secret } => {
                let (ok, resp) = if self.cfg.is_set_up() { self.check_secret(&secret, false) } else { (true, Response::Verified { ok: true, attempts_left: 0, wait_secs: 0 }) };
                if ok {
                    audit::log("stopped", None, Some("turned off with the PIN"));
                    self.quit = true;
                }
                resp
            }
            Request::HelperExec { path } => {
                let locked = self.locked_now();
                let hit = self
                    .cfg
                    .apps
                    .iter()
                    .find(|a| locked.contains(&a.id) && a.matcher.exe_paths.iter().any(|p| p == &path))
                    .map(|a| a.id.clone());
                let Some(id) = hit else {
                    return Some(Response::Verified { ok: true, attempts_left: 0, wait_secs: 0 });
                };
                match self.status.get(&id) {
                    Some(Status::Unlocked { .. }) => Response::Verified { ok: true, attempts_left: 0, wait_secs: 0 },
                    Some(Status::Waiting(g)) => {
                        let g = *g;
                        if let Some(group) = self.groups.get_mut(&g) {
                            group.helper_replies.push(reply.clone());
                        }
                        self.open_prompt(g);
                        return None;
                    }
                    _ => {
                        let g = self.new_group(vec![id.clone()], HashSet::new(), true);
                        if let Some(group) = self.groups.get_mut(&g) {
                            group.helper_replies.push(reply.clone());
                        }
                        self.open_prompt(g);
                        audit::log("blocked", Some(&self.app_name(&id)), Some("before start"));
                        return None;
                    }
                }
            }
        })
    }

    fn status_info(&mut self) -> StatusInfo {
        let waiting: Vec<String> = self
            .groups
            .values()
            .flat_map(|g| g.apps.iter())
            .map(|a| self.app_name(a))
            .collect();
        // Only apps with a lock: the others are simply open.
        let locked = self.locked_now();
        let unlocked: Vec<String> = self
            .status
            .iter()
            .filter(|(id, s)| locked.contains(*id) && matches!(s, Status::Unlocked { .. }) && self.app_pids.get(*id).is_some_and(|p| !p.is_empty()))
            .map(|(id, _)| self.app_name(id))
            .collect();
        StatusInfo {
            version: lockdot_core::VERSION.into(),
            setup_done: self.cfg.is_set_up(),
            protecting: self.cfg.is_set_up() && !self.paused(),
            paused_secs: self.paused_until.map(|t| t.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0),
            active_profile: self.cfg.active_profile.clone(),
            protected_apps: self.cfg.locked_apps().len() as u32,
            waiting,
            unlocked,
            biometric: self.biometric_available(),
            helper_active: helper_active(),
            tamper_warning: self.tamper_warning.clone(),
            lock_type: self.cfg.lock_type.as_str().into(),
            pin_length: self.cfg.pin_length,
        }
    }

    fn tray_state(&self) -> crate::tray::TrayState {
        crate::tray::TrayState {
            protecting: self.cfg.is_set_up(),
            paused: self.paused(),
            guest: self.cfg.profile().lock_everything,
            waiting: self.groups.len(),
            profile: self.cfg.active_profile.clone(),
        }
    }

    fn refresh_tray(&self) {
        #[cfg(target_os = "linux")]
        if let Some(h) = &self.tray {
            let st = self.tray_state();
            h.update(move |t| t.state = st);
        }
    }

    /// Tell the optional root helper which program files to guard.
    fn sync_helper(&mut self) {
        #[cfg(target_os = "linux")]
        {
            let mut paths: Vec<String> = self.cfg.locked_apps().iter().flat_map(|a| a.matcher.exe_paths.clone()).collect();
            paths.sort();
            paths.dedup();
            // Sent every heartbeat: the helper may have restarted or files changed.
            if paths.is_empty() && self.last_helper_sync.is_empty() {
                return;
            }
            if crate::helper_link::send_paths(&paths) {
                self.last_helper_sync = paths;
            }
        }
    }

    fn shutdown(&mut self) {
        self.release_all();
        let _ = std::fs::remove_file(lockdot_core::paths::running_marker());
        #[cfg(target_os = "linux")]
        {
            let _ = crate::helper_link::send_paths(&[]);
        }
    }

    pub fn tamper_notice(&self) {
        if let Some(w) = &self.tamper_warning {
            events::notify("Lockdot protection was stopped", w);
        }
    }
}

fn helper_active() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new(lockdot_core::paths::HELPER_SOCKET).exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn spawn_ui(args: &[&str]) {
    if let Ok(c) = std::process::Command::new(os::ui_binary()).args(args).spawn() {
        reap(Some(c));
    }
}

/// Wait for a finished lock screen in the background (no zombies).
fn reap(child: Option<Child>) {
    if let Some(mut c) = child {
        std::thread::spawn(move || {
            let _ = c.wait();
        });
    }
}

fn kill_reap(mut c: Child) {
    let _ = c.kill();
    reap(Some(c));
}
