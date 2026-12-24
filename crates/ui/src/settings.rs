//! The main Lockdot window: first-run setup, PIN gate, apps, security,
//! activity and about.

use crate::pattern::Pattern;
use crate::system;
use crate::update::{self, Release};
use crate::{ActivityItem, AppItem, MainWindow, ProfileItem, Theme, Ui, VersionItem};
use lockdot_core::apps::DiscoveredApp;
use lockdot_core::config::{Config, Theme as CfgTheme};
use lockdot_core::ipc::{self, Request, Response, StatusInfo};
use lockdot_core::schedule::Schedule;
use lockdot_core::secret::{self, LockType};
use lockdot_core::{audit, paths};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const RELOCK_MINUTES: [u32; 5] = [0, 1, 5, 15, 60];
const DETAIL_RELOCK: [Option<u32>; 6] = [None, Some(0), Some(1), Some(5), Some(15), Some(60)];
const ATTEMPTS: [u32; 3] = [3, 5, 10];

/// What happens after the PIN gate is passed.
#[derive(Clone, Copy, PartialEq)]
pub enum After {
    Open,
    Quit,
    Pause(u32),
    Profile,
    ChangeSecret,
    NewRecovery,
    AppLock,
}

#[derive(Clone, PartialEq)]
enum Flow {
    SetupFirst(LockType),
    SetupConfirm(LockType, String),
    Gate,
    ChangeFirst(LockType),
    ChangeConfirm(LockType, String),
}

struct State {
    cfg: Config,
    flow: Flow,
    pin: String,
    pattern: Pattern,
    apps: Vec<DiscoveredApp>,
    session_secret: Option<String>,
    after: After,
    pending_profile: Option<String>,
    /// The gate was opened from the main page, so Back returns there.
    gate_return: bool,
    /// The change sheet sets this app's own unlock method instead of the main one.
    change_target: Option<String>,
    /// App waiting for the gate before its own unlock method can be set.
    pending_app: Option<String>,
    detail_id: Option<String>,
    wait_until: Option<Instant>,
    local_failed: u32,
    toast_until: Option<Instant>,
    status: Option<StatusInfo>,
    releases: Vec<Release>,
}

type St = Rc<RefCell<State>>;

pub fn run(after: After) -> Result<(), slint::PlatformError> {
    // Already open? Bring that window forward instead of opening another.
    let action = match after {
        After::Quit => "quit",
        After::Profile => "profile",
        _ => "",
    };
    if crate::single::forward_to_running(action) {
        return Ok(());
    }
    let ui = MainWindow::new()?;
    {
        let weak = ui.as_weak();
        crate::single::listen(move |action| {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    if action == "close" {
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    bring_to_front(&ui);
                    // A tray action (Quit, Leave Guest) asked while this window was open.
                    if !action.is_empty() {
                        ui.global::<Ui>().invoke_remote_action(action.into());
                    }
                }
            });
        });
    }
    #[cfg(feature = "headless")]
    crate::headless::register(&ui);
    let cfg = Config::load();
    let g = ui.global::<Ui>();
    g.set_version(lockdot_core::VERSION.into());
    g.set_is_linux(cfg!(target_os = "linux"));
    ui.global::<Theme>().set_mode(match cfg.theme {
        CfgTheme::System => 0,
        CfgTheme::Light => 1,
        CfgTheme::Dark => 2,
    });
    if cfg.theme != CfgTheme::System {
        ui.invoke_apply_theme();
    }

    let setup_done = cfg.is_set_up();
    let st: St = Rc::new(RefCell::new(State {
        cfg,
        flow: Flow::Gate,
        pin: String::new(),
        pattern: Pattern::default(),
        apps: vec![],
        session_secret: None,
        after,
        pending_profile: None,
        gate_return: false,
        change_target: None,
        pending_app: None,
        detail_id: None,
        wait_until: None,
        local_failed: 0,
        toast_until: None,
        status: None,
        releases: Vec::new(),
    }));

    if after == After::Profile {
        // From the tray: leave Guest for the first normal profile.
        let s = &mut *st.borrow_mut();
        s.pending_profile = s.cfg.profiles.iter().find(|p| !p.lock_everything).map(|p| p.name.clone());
    }
    if !setup_done {
        g.set_page(0);
        g.set_setup_step(0);
    } else if st.borrow().cfg.security.protect_settings || after != After::Open {
        open_gate(&ui, &st, after);
    } else {
        g.set_page(2);
    }
    // Opening Lockdot means you want protection: bring the engine (and its
    // top-bar icon) back if it was quit. Not when this window was opened to quit.
    if setup_done && after != After::Quit {
        let _ = ipc::request(&Request::ShowTray);
        start_engine(&ui, &st);
    }

    load_apps(&ui, &st);
    wire(&ui, &st);
    refresh(&ui, &st);
    sync_settings(&ui, &st);
    // A settings file that exists but can't be read would otherwise look like a
    // fresh install. Say so; saving is refused until it is fixed or deleted.
    if let Some(problem) = Config::load_problem() {
        g.set_toast(format!("{problem}. Lockdot won't overwrite it.").into());
        st.borrow_mut().toast_until = Some(Instant::now() + Duration::from_secs(30));
    } else if setup_done {
        upgrade_settings(&ui, &st);
    }

    // Status refresh + lockout countdown + toast timeout.
    let timer = slint::Timer::default();
    {
        let weak = ui.as_weak();
        let st = st.clone();
        let mut ticks = 0u32;
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
            let Some(ui) = weak.upgrade() else { return };
            let g = ui.global::<Ui>();
            let left = st.borrow().wait_until.map(|t| t.saturating_duration_since(Instant::now()).as_secs() as u32).unwrap_or(0);
            if left == 0 && st.borrow().wait_until.is_some() {
                st.borrow_mut().wait_until = None;
                g.set_entry_message("".into());
                g.set_entry_error(false);
            }
            g.set_wait_secs(left as i32);
            g.set_wait_text(format!("Too many tries. Try again in {}:{:02}", left / 60, left % 60).into());
            if st.borrow().toast_until.is_some_and(|t| Instant::now() > t) {
                st.borrow_mut().toast_until = None;
                g.set_toast("".into());
            }
            ticks += 1;
            if ticks.is_multiple_of(4) && g.get_page() == 1 && gate_idle(&ui, &st) {
                // The PIN may have been reset from a lock screen meanwhile.
                let fresh = Config::load();
                let changed = {
                    let s = st.borrow();
                    fresh.lock_type != s.cfg.lock_type || fresh.pin_length != s.cfg.pin_length || fresh.secret_hash != s.cfg.secret_hash
                };
                if changed {
                    st.borrow_mut().cfg = fresh;
                    let (after, back) = { let s = st.borrow(); (s.after, s.gate_return) };
                    open_gate(&ui, &st, after);
                    st.borrow_mut().gate_return = back;
                    g.set_gate_can_back(back || after != After::Open);
                }
            }
            if ticks.is_multiple_of(4) && g.get_page() == 2 {
                // Pick up changes made elsewhere (tray, lock screen recovery).
                if !g.get_detail_open() && g.get_sheet().is_empty() {
                    st.borrow_mut().cfg = Config::load();
                }
                refresh_status(&ui, &st);
            }
        });
    }

    let res = ui.run();
    crate::single::release();
    res?;
    drop(timer);
    Ok(())
}

/// Open a link; if no browser could be started, offer it to copy instead.
fn open_link(ui: &MainWindow, url: &str) {
    let weak = ui.as_weak();
    let link = url.to_string();
    system::open_url(url, move |ok| {
        if ok {
            return;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                show_copy_sheet(&ui, "Couldn't open your browser", "Copy the link and paste it into your browser.", &link);
            }
        });
    });
}

/// Something Lockdot couldn't do for you: say why and give the text to copy.
fn show_copy_sheet(ui: &MainWindow, title: &str, message: &str, value: &str) {
    let g = ui.global::<Ui>();
    g.set_toast("".into());
    g.set_copy_title(title.into());
    g.set_copy_message(message.into());
    g.set_copy_value(value.into());
    g.set_sheet("copy".into());
}

/// Start the engine off the window's thread; say so if it didn't come up.
fn start_engine(ui: &MainWindow, st: &St) {
    background(ui, st, system::start_engine, |ui, st, res| {
        refresh_status(ui, st);
        if let Err(why) = res {
            warn(ui, st, &format!("Protection didn't start: {why}."));
        }
    });
}

/// Turn start at login on or off. If the system refuses, the setting (and its
/// switch) stays as it was and the reason is shown.
fn set_start_on_login(ui: &MainWindow, st: &St, on: bool) {
    match system::set_autostart(on) {
        Ok(()) => st.borrow_mut().cfg.start_on_login = on,
        Err(why) => warn(ui, st, &format!("Couldn't {} start at login: {why}.", if on { "turn on" } else { "turn off" })),
    }
    save(ui, st);
}

/// Once, for settings from before 0.4: Quit used to turn "start when I log in"
/// off as well, which left apps unlocked after a restart.
fn upgrade_settings(ui: &MainWindow, st: &St) {
    use lockdot_core::config::CONFIG_VERSION;
    let (version, on) = { let s = st.borrow(); (s.cfg.version, s.cfg.start_on_login) };
    if version >= CONFIG_VERSION {
        return;
    }
    st.borrow_mut().cfg.version = CONFIG_VERSION;
    if on {
        save(ui, st);
        return;
    }
    set_start_on_login(ui, st, true);
    sync_settings(ui, st);
    if st.borrow().cfg.start_on_login {
        warn(ui, st, "Lockdot starts when you log in again, so a restart keeps your apps locked. You can change this in Security.");
    }
}

/// A toast for something that went wrong: stays long enough to read.
fn warn(ui: &MainWindow, st: &St, text: &str) {
    toast(ui, st, text);
    st.borrow_mut().toast_until = Some(Instant::now() + Duration::from_secs(8));
}

fn toast(ui: &MainWindow, st: &St, text: &str) {
    ui.global::<Ui>().set_toast(text.into());
    st.borrow_mut().toast_until = Some(Instant::now() + Duration::from_millis(2600));
}

fn reload_engine() {
    let _ = ipc::request(&Request::Reload);
}

fn save(ui: &MainWindow, st: &St) {
    let result = st.borrow().cfg.save();
    if let Err(e) = result {
        toast(ui, st, &format!("Couldn't save settings: {e}"));
        return;
    }
    reload_engine();
}

// ---------------------------------------------------------------- entry ---

fn reset_entry(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();
    let mut s = st.borrow_mut();
    s.pin.clear();
    s.pattern.clear();
    g.set_entry_typed(0);
    g.set_entry_password("".into());
    g.set_lit(ModelRc::new(VecModel::from(vec![false; 9])));
    g.set_path_cmds("M 0 0".into());
}

fn begin_entry(ui: &MainWindow, st: &St, flow: Flow, title: &str, subtitle: &str) {
    let g = ui.global::<Ui>();
    let (mode, pin_len) = match &flow {
        Flow::SetupFirst(t) | Flow::ChangeFirst(t) => (*t, 0),
        Flow::SetupConfirm(t, first) | Flow::ChangeConfirm(t, first) => {
            (*t, if *t == LockType::Pin { first.len() as u32 } else { 0 })
        }
        Flow::Gate => (st.borrow().cfg.lock_type, st.borrow().cfg.pin_length),
    };
    st.borrow_mut().flow = flow;
    reset_entry(ui, st);
    g.set_entry_mode(mode.as_str().into());
    g.set_entry_pin_length(pin_len as i32);
    g.set_entry_title(title.into());
    g.set_entry_subtitle(subtitle.into());
    g.set_entry_message("".into());
    g.set_entry_error(false);
}

/// Nothing typed or drawn on the gate yet.
fn gate_idle(ui: &MainWindow, st: &St) -> bool {
    let s = st.borrow();
    s.flow == Flow::Gate && s.pin.is_empty() && s.pattern.secret().is_empty() && ui.global::<Ui>().get_entry_password().is_empty()
}

fn open_gate(ui: &MainWindow, st: &St, after: After) {
    let from_main = ui.global::<Ui>().get_page() == 2;
    {
        let mut s = st.borrow_mut();
        s.after = after;
        s.gate_return = from_main;
        // Always check against the newest PIN (it may have been reset elsewhere).
        s.cfg = Config::load();
    }
    let what = match st.borrow().cfg.lock_type {
        LockType::Pin => "PIN",
        LockType::Pattern => "pattern",
        LockType::Password => "password",
    };
    let sub = match after {
        After::Open => format!("Enter your {what} to open settings"),
        After::Quit => format!("Enter your {what} to turn protection off"),
        After::Pause(_) => format!("Enter your {what} to pause protection"),
        After::Profile => format!("Enter your {what} to switch profile"),
        After::ChangeSecret => format!("Enter your current {what} to change it"),
        After::NewRecovery => format!("Enter your {what} to make a new recovery code"),
        After::AppLock => format!("Enter your {what} to set an app's own unlock"),
    };
    begin_entry(ui, st, Flow::Gate, "Lockdot is locked", &sub);
    let g = ui.global::<Ui>();
    // Fingerprint only opens settings; actions that need the secret ask for it.
    let bio = after == After::Open
        && st.borrow().cfg.security.biometrics
        && ipc::status().and_then(|s| s.biometric).is_some();
    g.set_entry_show_bio(bio);
    g.set_gate_can_back(from_main || after != After::Open);
    g.set_page(1);
}

fn current_secret(ui: &MainWindow, st: &St) -> String {
    let s = st.borrow();
    let mode = match &s.flow {
        Flow::SetupFirst(t) | Flow::ChangeFirst(t) | Flow::SetupConfirm(t, _) | Flow::ChangeConfirm(t, _) => *t,
        Flow::Gate => s.cfg.lock_type,
    };
    match mode {
        LockType::Pin => s.pin.clone(),
        LockType::Pattern => s.pattern.secret(),
        LockType::Password => ui.global::<Ui>().get_entry_password().to_string(),
    }
}

fn entry_error(ui: &MainWindow, st: &St, msg: &str) {
    reset_entry(ui, st);
    let g = ui.global::<Ui>();
    g.set_entry_error(true);
    g.set_entry_message(msg.into());
    g.set_entry_shakes(g.get_entry_shakes() + 1);
}

fn submit(ui: &MainWindow, st: &St) {
    let secret = current_secret(ui, st);
    if secret.is_empty() {
        return;
    }
    let flow = st.borrow().flow.clone();
    if flow == Flow::Gate {
        // Too short to be right: don't count it as a wrong try.
        let lock_type = st.borrow().cfg.lock_type;
        match lock_type {
            LockType::Pin if secret.len() < 4 => {
                ui.global::<Ui>().set_entry_message("Enter at least 4 digits".into());
                return;
            }
            LockType::Pattern if secret.split('-').count() < 4 => {
                entry_error(ui, st, "Connect at least 4 dots");
                return;
            }
            _ => {}
        }
    }
    let is_setup = matches!(flow, Flow::SetupFirst(_) | Flow::SetupConfirm(..));
    match flow {
        Flow::SetupFirst(t) | Flow::ChangeFirst(t) => {
            if let Err(m) = secret::validate(t, &secret) {
                entry_error(ui, st, m);
                return;
            }
            let again = match t {
                LockType::Pin => "Enter the same PIN again",
                LockType::Pattern => "Draw the same pattern again",
                LockType::Password => "Type the same password again",
            };
            let next = if is_setup {
                Flow::SetupConfirm(t, secret)
            } else {
                Flow::ChangeConfirm(t, secret)
            };
            begin_entry(ui, st, next, "Confirm", again);
        }
        Flow::SetupConfirm(t, first) | Flow::ChangeConfirm(t, first) => {
            if secret != first {
                entry_error(ui, st, "That didn't match. Try again.");
                return;
            }
            let target = if is_setup { None } else { st.borrow_mut().change_target.take() };
            if let Some(id) = target {
                save_app_lock(ui, st, &id, t, &secret);
                return;
            }
            {
                let mut s = st.borrow_mut();
                s.cfg.lock_type = t;
                s.cfg.secret_hash = Some(secret::hash(&secret));
                s.cfg.pin_length = if t == LockType::Pin { secret.len() as u32 } else { 0 };
                s.session_secret = Some(secret.clone());
            }
            let g = ui.global::<Ui>();
            if is_setup {
                let code = secret::new_recovery_code();
                st.borrow_mut().cfg.recovery_hash = Some(secret::hash(&code));
                save(ui, st);
                g.set_recovery_code(code.into());
                g.set_recovery_saved(false);
                g.set_setup_step(3);
            } else {
                save(ui, st);
                audit::log("settings", None, Some("unlock method changed"));
                g.set_sheet("".into());
                toast(ui, st, "Unlock method changed");
            }
            sync_settings(ui, st);
        }
        Flow::Gate => gate_check(ui, st, secret),
    }
}

fn gate_check(ui: &MainWindow, st: &St, secret: String) {
    // Ask the engine (it keeps the wrong-try count); check locally if it's not running.
    let resp = ipc::request(&Request::Verify { prompt: None, secret: secret.clone() });
    let (ok, attempts_left, wait) = match resp {
        Ok(Response::Verified { ok, attempts_left, wait_secs }) => (ok, attempts_left, wait_secs),
        _ => {
            if st.borrow().wait_until.is_some() {
                return;
            }
            let ok = st.borrow().cfg.secret_hash.as_deref().is_some_and(|h| secret::verify(&secret, h));
            let mut s = st.borrow_mut();
            if ok {
                s.local_failed = 0;
                (true, 5, 0)
            } else {
                s.local_failed += 1;
                let max = s.cfg.security.max_attempts.max(1);
                if s.local_failed >= max {
                    s.local_failed = 0;
                    (false, 0, s.cfg.security.lockout_seconds.max(5))
                } else {
                    (false, max - s.local_failed, 0)
                }
            }
        }
    };
    if ok {
        st.borrow_mut().session_secret = Some(secret);
        gate_passed(ui, st);
    } else if wait > 0 {
        st.borrow_mut().wait_until = Some(Instant::now() + Duration::from_secs(wait as u64));
        entry_error(ui, st, "");
    } else {
        entry_error(ui, st, &format!("Wrong. {attempts_left} {} left", if attempts_left == 1 { "try" } else { "tries" }));
    }
}

fn gate_passed(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();
    let after = st.borrow().after;
    st.borrow_mut().after = After::Open;
    g.set_page(2);
    let secret = st.borrow().session_secret.clone();
    match after {
        After::Open => {}
        After::Quit => do_quit(ui, st),
        After::Pause(m) => do_pause(ui, st, m),
        After::Profile => {
            let _ = secret;
            let pending = st.borrow_mut().pending_profile.take();
            if let Some(p) = pending {
                do_profile(ui, st, &p);
            }
        }
        After::ChangeSecret => {
            g.set_change_step(0);
            g.set_sheet("change".into());
        }
        After::NewRecovery => new_recovery(ui, st),
        After::AppLock => {
            let pending = st.borrow_mut().pending_app.take();
            if let Some(id) = pending {
                start_app_lock(ui, st, &id);
            }
        }
    }
    refresh(ui, st);
}

/// Show the window again and ask the desktop to focus it.
fn bring_to_front(ui: &MainWindow) {
    let _ = ui.show();
    use slint::winit_030::WinitWindowAccessor;
    ui.window().with_winit_window(|w| {
        w.set_minimized(false);
        w.focus_window();
    });
}

// -------------------------------------------------------------- updates ---

/// Run `job` on a worker thread, then `done` back on the UI thread.
fn background<T: Send + 'static>(
    ui: &MainWindow,
    st: &St,
    job: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&MainWindow, &St, T) + 'static,
) {
    let weak = ui.as_weak();
    let st2 = Rc::downgrade(st);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    let timer = Rc::new(slint::Timer::default());
    let t2 = timer.clone();
    let mut done = Some(done);
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(150), move || {
        let Ok(v) = rx.try_recv() else { return };
        t2.stop();
        if let (Some(ui), Some(st), Some(done)) = (weak.upgrade(), st2.upgrade(), done.take()) {
            done(&ui, &st, v);
        }
    });
}

fn check_updates(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();
    if g.get_update_busy() {
        return;
    }
    g.set_update_busy(true);
    background(ui, st, update::fetch, move |ui, st, res| {
        let g = ui.global::<Ui>();
        g.set_update_busy(false);
        match res {
            Ok(list) => {
                let newest = list.iter().find(|r| update::is_newer(&r.version)).map(|r| r.version.clone());
                g.set_update_latest(newest.clone().unwrap_or_default().into());
                g.set_update_notes(list.iter().find(|r| Some(&r.version) == newest.as_ref()).map(|r| r.notes.clone()).unwrap_or_default().into());
                g.set_update_status(match &newest {
                    Some(v) => format!("Version {v} is ready to install"),
                    None => format!("You have the latest version ({})", lockdot_core::VERSION),
                }
                .into());
                let items: Vec<VersionItem> = list
                    .iter()
                    .map(|r| {
                        let current = r.version == lockdot_core::VERSION;
                        let newer = update::is_newer(&r.version);
                        let tag = if current { "This version" } else if newer { "Newer" } else { "Older" };
                        VersionItem {
                            version: r.version.clone().into(),
                            note: format!("{} · {tag}", r.date).into(),
                            notes: r.notes.clone().into(),
                            current,
                            newer,
                        }
                    })
                    .collect();
                g.set_versions(ModelRc::new(VecModel::from(items)));
                st.borrow_mut().releases = list;
                if let Some(v) = newest {
                    toast(ui, st, &format!("Lockdot {v} is available"));
                } else {
                    toast(ui, st, "You have the latest version");
                }
            }
            Err(e) => {
                g.set_update_status(e.clone().into());
                toast(ui, st, &e);
            }
        }
    });
}

fn install_version(ui: &MainWindow, st: &St, version: &str) {
    let Some(rel) = st.borrow().releases.iter().find(|r| r.version == version).cloned() else { return };
    let dir = update::install_dir();
    let (Some(dir), true) = (dir, rel.asset.is_some()) else {
        // .deb, Windows, macOS: the user installs it the usual way.
        open_link(ui, &rel.page);
        toast(ui, st, &format!("Opening the download page for {version}"));
        return;
    };
    let g = ui.global::<Ui>();
    g.set_update_busy(true);
    g.set_update_status(format!("Installing {version}…").into());
    let v = version.to_string();
    background(ui, st, move || update::install(&rel, &dir), move |ui, st, res| {
        let g = ui.global::<Ui>();
        g.set_update_busy(false);
        match res {
            Ok(()) => {
                g.set_update_status(format!("Installed {v}. Restarting…").into());
                toast(ui, st, &format!("Lockdot {v} installed"));
                if !system::sandbox() {
                    let secret = st.borrow().session_secret.clone();
                    system::restart_engine(secret.as_deref());
                    system::relaunch_ui();
                    let _ = slint::quit_event_loop();
                }
            }
            Err(e) => {
                g.set_update_status(e.clone().into());
                toast(ui, st, &e);
            }
        }
    });
}

// -------------------------------------------------------------- actions ---

fn do_quit(ui: &MainWindow, st: &St) {
    let Some(secret) = st.borrow().session_secret.clone() else { return };
    match ipc::request(&Request::Quit { secret }) {
        Ok(Response::Verified { ok: true, .. }) => {
            system::engine_stopped();
            // Start at login stays as it is: a restart protects your apps again.
            warn(ui, st, if st.borrow().cfg.start_on_login {
                "Protection is off until you log in again or turn it on here."
            } else {
                "Protection is off until you turn it on again."
            });
        }
        Ok(_) => toast(ui, st, "Couldn't turn protection off"),
        Err(_) => toast(ui, st, "Protection is already off"),
    }
    refresh_status(ui, st);
}

fn do_pause(ui: &MainWindow, st: &St, minutes: u32) {
    // Resuming needs no secret; pausing does.
    let secret = st.borrow().session_secret.clone();
    let Some(secret) = secret.or_else(|| (minutes == 0).then(String::new)) else { return };
    match ipc::request(&Request::Pause { secret, minutes }) {
        Ok(Response::Verified { ok: true, .. }) => {
            toast(ui, st, if minutes == 0 { "Protection is back on" } else { "Protection paused" });
        }
        _ => toast(ui, st, "Lockdot engine is not running"),
    }
    refresh_status(ui, st);
}

fn do_profile(ui: &MainWindow, st: &St, name: &str) {
    let secret = st.borrow().session_secret.clone();
    match ipc::request(&Request::SetProfile { name: name.into(), secret }) {
        Ok(Response::Ok) => {}
        Ok(Response::Verified { ok: false, .. }) => {
            toast(ui, st, "Wrong PIN");
            return;
        }
        _ => {
            // Engine not running: just save it.
            st.borrow_mut().cfg.active_profile = name.into();
            let _ = st.borrow().cfg.save();
        }
    }
    st.borrow_mut().cfg = Config::load();
    toast(ui, st, &format!("{name} profile"));
    refresh(ui, st);
}

// ---------------------------------------------------------------- apps ---

fn load_apps(ui: &MainWindow, st: &St) {
    let weak = ui.as_weak();
    let st2 = Rc::downgrade(st);
    let (tx, rx) = std::sync::mpsc::channel();
    // Tests only: hold the scan so the loading placeholder can be checked.
    let slow = crate::system::sandbox() && std::env::var_os("LOCKDOT_TEST_SLOW_APPS").is_some();
    std::thread::spawn(move || {
        if slow {
            std::thread::sleep(Duration::from_millis(2500));
        }
        let _ = tx.send(lockdot_core::apps::discover());
        let _ = slint::invoke_from_event_loop(move || {});
    });
    // Poll for the result on the UI thread (images must be made here).
    let timer = Rc::new(slint::Timer::default());
    let t2 = timer.clone();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
        if let Ok(apps) = rx.try_recv() {
            if let (Some(ui), Some(st)) = (weak.upgrade(), st2.upgrade()) {
                st.borrow_mut().apps = apps;
                ui.global::<Ui>().set_apps_loading(false);
                refresh_matchers(&ui, &st);
                rebuild_apps(&ui, &st);
            }
            t2.stop();
        }
    });
    // Keep the timer alive until it stops itself.
    std::mem::forget(timer);
}

/// Keep how known apps are recognised up to date (apps move, Lockdot learns).
fn refresh_matchers(ui: &MainWindow, st: &St) {
    let changed = {
        let s = &mut *st.borrow_mut();
        let mut changed = false;
        for rule in s.cfg.apps.iter_mut() {
            if let Some(a) = s.apps.iter().find(|a| a.id == rule.id && a.matcher != rule.matcher) {
                rule.matcher = a.matcher.clone();
                changed = true;
            }
        }
        changed
    };
    if changed && st.borrow().cfg.is_set_up() {
        save(ui, st);
    }
}

fn subtitle(cfg: &Config, id: &str, locked: bool) -> String {
    if !locked {
        return "Not locked".into();
    }
    match cfg.app(id).and_then(|a| a.schedule.as_ref()) {
        Some(s) => format!("Locked {}", s.describe()),
        None => "Locked".into(),
    }
}

fn rebuild_apps(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();
    let query = g.get_search().to_lowercase();
    let s = st.borrow();
    // Two sections, Apps and System; a search looks in both.
    let system = g.get_app_section() == 1;
    let is_system: std::collections::HashSet<&str> = s.apps.iter().filter(|a| a.system).map(|a| a.id.as_str()).collect();
    let mut list: Vec<(bool, String, String, Option<String>)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for a in &s.apps {
        seen.insert(a.id.clone());
        list.push((s.cfg.is_app_locked_in_profile(&a.id), a.id.clone(), a.name.clone(), a.icon.clone()));
    }
    // Apps in the settings that weren't found on disk any more.
    for a in &s.cfg.apps {
        if !seen.contains(&a.id) && s.cfg.is_app_locked_in_profile(&a.id) {
            list.push((true, a.id.clone(), a.name.clone(), a.icon.clone()));
        }
    }
    let locked_count = list.iter().filter(|x| x.0).count();
    let system_locked = list.iter().filter(|x| x.0 && is_system.contains(x.1.as_str())).count();
    let section = |name: &str, n: usize| SharedString::from(if n == 0 { name.to_string() } else { format!("{name} · {n} locked") });
    g.set_app_sections(ModelRc::new(VecModel::from(vec![
        section("Other apps", locked_count - system_locked),
        section("System", system_locked),
    ])));
    list.retain(|(_, id, name, _)| {
        if query.is_empty() { is_system.contains(id.as_str()) == system } else { name.to_lowercase().contains(&query) }
    });
    list.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.to_lowercase().cmp(&b.2.to_lowercase())));
    let shown_locked = list.iter().filter(|x| x.0).count();
    let shown_open = list.len() - shown_locked;
    let items: Vec<AppItem> = list
        .into_iter()
        .enumerate()
        .map(|(i, (locked, id, name, icon))| {
            let header = if locked && i == 0 {
                format!("LOCKED · {shown_locked}")
            } else if !locked && i == shown_locked {
                format!("NOT LOCKED · {shown_open}")
            } else {
                String::new()
            };
            let img = system::icon(icon.as_deref());
            AppItem {
                subtitle: subtitle(&s.cfg, &id, locked).into(),
                id: id.into(),
                letter: system::letter_for(&name).into(),
                tint: system::tint_for(&name),
                has_icon: img.is_some(),
                icon: img.unwrap_or_default(),
                name: name.into(),
                locked,
                header: header.into(),
            }
        })
        .collect();
    g.set_locked_count(locked_count as i32);
    g.set_apps(ModelRc::new(VecModel::from(items)));
}

fn find_rule(st: &St, id: &str) -> Option<lockdot_core::config::AppRule> {
    let s = st.borrow();
    s.apps
        .iter()
        .find(|a| a.id == id)
        .map(|a| {
            let mut r = a.to_rule();
            if let Some(old) = s.cfg.app(id) {
                r.schedule = old.schedule.clone();
                r.relock_minutes = old.relock_minutes;
                r.lock = old.lock.clone();
            }
            r
        })
        .or_else(|| s.cfg.app(id).cloned())
}

// ---------------------------------------------------------- refreshing ---

fn refresh(ui: &MainWindow, st: &St) {
    refresh_status(ui, st);
    refresh_profiles(ui, st);
    refresh_activity(ui);
    rebuild_apps(ui, st);
}

/// "Chat", "Chat and Mail", "Chat, Mail and 3 more".
fn short_list(names: &[String]) -> String {
    match names {
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
        _ => names.join(""),
    }
}

fn refresh_status(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();
    let status = ipc::status();
    let apps = {
        let s = st.borrow();
        let n = s.cfg.locked_apps().len();
        format!("{n} {} locked · {}", if n == 1 { "app" } else { "apps" }, s.cfg.active_profile)
    };
    match &status {
        None => {
            g.set_status_kind(3);
            g.set_status_title("Protection is off".into());
            g.set_status_detail("The Lockdot engine isn't running".into());
        }
        Some(s) if s.paused_secs > 0 => {
            g.set_status_kind(1);
            let m = s.paused_secs.div_ceil(60);
            g.set_status_title(format!("Paused for {m} more min").into());
            g.set_status_detail("Locked apps open without a PIN until then".into());
        }
        Some(s) if !s.setup_done => {
            g.set_status_kind(2);
            g.set_status_title("Not set up yet".into());
            g.set_status_detail("Choose a PIN to start".into());
        }
        Some(s) => {
            g.set_status_kind(0);
            g.set_status_title("Protection is on".into());
            let mut extra = if s.waiting.is_empty() { String::new() } else { format!(" · {} waiting", s.waiting.len()) };
            // Locked apps you unlocked that are still running (the button locks them).
            if !s.unlocked.is_empty() {
                extra.push_str(&format!("\nUnlocked right now: {}", short_list(&s.unlocked)));
            }
            g.set_status_detail(format!("{apps}{extra}").into());
        }
    }
    g.set_waiting_count(status.as_ref().map_or(0, |s| s.waiting.len() as i32));
    g.set_unlocked_count(status.as_ref().filter(|s| s.paused_secs == 0).map_or(0, |s| s.unlocked.len() as i32));
    g.set_tamper(status.as_ref().and_then(|s| s.tamper_warning.clone()).unwrap_or_default().into());
    g.set_bio_name(status.as_ref().and_then(|s| s.biometric.clone()).unwrap_or_default().into());
    g.set_helper_active(status.as_ref().is_some_and(|s| s.helper_active));
    st.borrow_mut().status = status;
}

fn refresh_profiles(ui: &MainWindow, st: &St) {
    let cfg = &st.borrow().cfg;
    let items: Vec<ProfileItem> = cfg
        .profiles
        .iter()
        .map(|p| ProfileItem {
            name: p.name.clone().into(),
            icon: profile_icon(&p.icon),
            active: p.name == cfg.active_profile,
            guest: p.lock_everything,
        })
        .collect();
    ui.global::<Ui>().set_profiles(ModelRc::new(VecModel::from(items)));
}

fn svg(bytes: &'static [u8]) -> Image {
    Image::load_from_svg_data(bytes).unwrap_or_default()
}

fn profile_icon(key: &str) -> Image {
    match key {
        "home" => svg(include_bytes!("../ui/icons/home.svg")),
        "work" => svg(include_bytes!("../ui/icons/work.svg")),
        "guest" => svg(include_bytes!("../ui/icons/guest.svg")),
        _ => svg(include_bytes!("../ui/icons/star.svg")),
    }
}

fn refresh_activity(ui: &MainWindow) {
    let g = ui.global::<Ui>();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let items: Vec<ActivityItem> = audit::recent(60)
        .into_iter()
        .map(|mut e| {
            // Older engines logged a failed photo as an "intruder" entry.
            if e.kind == "intruder" && e.detail.as_deref().is_some_and(|d| d.starts_with("no photo: ")) {
                e.kind = "intruder-failed".into();
                e.detail = e.detail.map(|d| d.trim_start_matches("no photo: ").to_string());
            }
            let (title, icon, tint) = describe(&e.kind);
            let time = if e.ts.starts_with(&today) { e.ts.get(11..16).unwrap_or("").to_string() } else { e.ts.get(5..10).unwrap_or("").replace('-', "/") };
            let detail = match (&e.app, &e.detail) {
                (Some(a), Some(d)) if e.kind != "intruder" => format!("{a} · {d}"),
                (Some(a), _) => a.clone(),
                (None, Some(d)) => d.clone(),
                _ => String::new(),
            };
            ActivityItem { title: title.into(), detail: detail.into(), time: time.into(), icon, tint }
        })
        .collect();
    g.set_activity(ModelRc::new(VecModel::from(items)));

    let mut photos: Vec<_> = std::fs::read_dir(paths::intruder_dir())
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jpg")).collect())
        .unwrap_or_default();
    photos.sort();
    photos.reverse();
    let imgs: Vec<Image> = photos.iter().take(4).filter_map(|p| Image::load_from_path(p).ok()).collect();
    g.set_intruders(ModelRc::new(VecModel::from(imgs)));
}

fn describe(kind: &str) -> (&'static str, Image, slint::Color) {
    let c = |r, g, b| slint::Color::from_rgb_u8(r, g, b);
    let accent = c(101, 163, 13);
    let red = c(220, 38, 38);
    let green = c(22, 163, 74);
    let grey = c(107, 114, 128);
    let amber = c(217, 119, 6);
    match kind {
        "unlocked" => ("Unlocked", svg(include_bytes!("../ui/icons/unlock.svg")), green),
        "blocked" => ("Asked for unlock", svg(include_bytes!("../ui/icons/lock.svg")), accent),
        "wrong-secret" => ("Wrong try", svg(include_bytes!("../ui/icons/close.svg")), red),
        "lockout" => ("Too many wrong tries", svg(include_bytes!("../ui/icons/shield-off.svg")), red),
        "intruder" => ("Intruder photo", svg(include_bytes!("../ui/icons/camera.svg")), red),
        "intruder-failed" => ("No intruder photo", svg(include_bytes!("../ui/icons/camera.svg")), amber),
        "relocked" => ("Locked again", svg(include_bytes!("../ui/icons/lock.svg")), accent),
        "cancelled" => ("Closed without unlocking", svg(include_bytes!("../ui/icons/close.svg")), grey),
        "tamper" => ("Protection was stopped", svg(include_bytes!("../ui/icons/shield-off.svg")), red),
        "paused" => ("Protection paused", svg(include_bytes!("../ui/icons/pause.svg")), amber),
        "resumed" => ("Protection resumed", svg(include_bytes!("../ui/icons/shield.svg")), green),
        "profile" => ("Profile changed", svg(include_bytes!("../ui/icons/guest.svg")), accent),
        "lock-on" => ("Lock turned on", svg(include_bytes!("../ui/icons/lock.svg")), accent),
        "lock-off" => ("Lock turned off", svg(include_bytes!("../ui/icons/unlock.svg")), grey),
        "started" => ("Protection started", svg(include_bytes!("../ui/icons/shield.svg")), green),
        "stopped" => ("Protection stopped", svg(include_bytes!("../ui/icons/power.svg")), grey),
        "recovered" => ("PIN reset with recovery code", svg(include_bytes!("../ui/icons/key.svg")), amber),
        _ => ("Settings changed", svg(include_bytes!("../ui/icons/info.svg")), grey),
    }
}

fn sync_settings(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();
    let c = &st.borrow().cfg;
    g.set_lock_type_name(match c.lock_type {
        LockType::Pin => "PIN",
        LockType::Pattern => "Pattern",
        LockType::Password => "Password",
    }.into());
    g.set_biometrics(c.security.biometrics);
    g.set_relock_exit(c.relock.on_app_exit);
    g.set_relock_screen(c.relock.on_screen_lock);
    g.set_relock_index(RELOCK_MINUTES.iter().position(|m| *m == c.relock.after_minutes).unwrap_or(0) as i32);
    g.set_close_on_relock(c.relock.close_on_relock);
    g.set_attempts_index(ATTEMPTS.iter().position(|m| *m == c.security.max_attempts).unwrap_or(1) as i32);
    g.set_intruder(c.security.intruder_photo);
    g.set_decoy(c.security.decoy);
    g.set_protect_settings(c.security.protect_settings);
    g.set_start_on_login(c.start_on_login);
}

// --------------------------------------------------------------- wiring ---

fn wire(ui: &MainWindow, st: &St) {
    let g = ui.global::<Ui>();

    macro_rules! cb {
        ($method:ident, |$ui:ident, $st:ident $(, $arg:ident : $t:ty)*| $body:block) => {{
            let weak = ui.as_weak();
            let st = st.clone();
            g.$method(move |$($arg: $t),*| {
                let Some($ui) = weak.upgrade() else { return Default::default() };
                let $st = &st;
                $body
            });
        }};
    }

    cb!(on_setup_start, |ui, _st| { ui.global::<Ui>().set_setup_step(1); });
    cb!(on_setup_choose, |ui, st, kind: SharedString| {
        let t = LockType::parse(&kind);
        let (title, sub) = match t {
            LockType::Pin => ("Create a PIN", "Use 4 to 12 digits"),
            LockType::Pattern => ("Draw a pattern", "Connect at least 4 dots"),
            LockType::Password => ("Create a password", "At least 4 characters"),
        };
        begin_entry(&ui, st, Flow::SetupFirst(t), title, sub);
        ui.global::<Ui>().set_entry_show_bio(false);
        ui.global::<Ui>().set_setup_step(2);
    });
    cb!(on_entry_back, |ui, st| {
        let g = ui.global::<Ui>();
        let flow = st.borrow().flow.clone();
        if flow == Flow::Gate && !g.get_gate_can_back() {
            return;
        }
        match flow {
            Flow::SetupFirst(_) => g.set_setup_step(1),
            Flow::SetupConfirm(t, _) => ui.global::<Ui>().invoke_setup_choose(t.as_str().into()),
            Flow::ChangeFirst(_) => g.set_change_step(0),
            Flow::ChangeConfirm(t, _) => g.invoke_change_choose(t.as_str().into()),
            Flow::Gate => {
                let back = st.borrow().gate_return;
                st.borrow_mut().after = After::Open;
                st.borrow_mut().pending_profile = None;
                if back {
                    g.set_page(2);
                } else {
                    // Opened only for this action (tray, command line): just close.
                    let _ = slint::quit_event_loop();
                }
            }
        }
    });
    cb!(on_entry_digit, |ui, st, d: SharedString| {
        let g = ui.global::<Ui>();
        if st.borrow().wait_until.is_some() {
            return;
        }
        let auto = {
            let mut s = st.borrow_mut();
            if s.pin.len() >= 12 {
                return;
            }
            s.pin.push_str(&d);
            g.set_entry_typed(s.pin.len() as i32);
            g.set_entry_error(false);
            g.set_entry_message("".into());
            let want = g.get_entry_pin_length();
            want > 0 && s.pin.len() as i32 == want
        };
        if auto {
            submit(&ui, st);
        }
    });
    cb!(on_entry_delete, |ui, st| {
        let mut s = st.borrow_mut();
        s.pin.pop();
        ui.global::<Ui>().set_entry_typed(s.pin.len() as i32);
    });
    cb!(on_entry_submit, |ui, st| { submit(&ui, st); });
    cb!(on_pattern_down, |ui, st, x: f32, y: f32| {
        let g = ui.global::<Ui>();
        let mut s = st.borrow_mut();
        s.pattern.down(x, y);
        g.set_entry_error(false);
        g.set_entry_message("".into());
        g.set_lit(ModelRc::new(VecModel::from(s.pattern.lit())));
        g.set_path_cmds(s.pattern.path().into());
    });
    cb!(on_pattern_move, |ui, st, x: f32, y: f32| {
        let g = ui.global::<Ui>();
        let mut s = st.borrow_mut();
        s.pattern.moved(x, y);
        g.set_lit(ModelRc::new(VecModel::from(s.pattern.lit())));
        g.set_path_cmds(s.pattern.path().into());
    });
    cb!(on_pattern_up, |ui, st| {
        let secret = st.borrow_mut().pattern.up();
        if !secret.is_empty() && secret.split('-').count() < 4 && st.borrow().flow == Flow::Gate {
            entry_error(&ui, st, "Connect at least 4 dots");
            return;
        }
        ui.global::<Ui>().set_path_cmds(st.borrow().pattern.path().into());
        if !secret.is_empty() {
            submit(&ui, st);
        }
    });
    cb!(on_entry_bio, |ui, st| {
        let g = ui.global::<Ui>();
        g.set_entry_message("Touch the fingerprint reader".into());
        g.set_entry_error(false);
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let resp = lockdot_core::ipc::Conn::connect().and_then(|mut c| {
                c.send(&Request::Biometric { prompt: None })?;
                c.recv::<Response>()
            });
            let ok = matches!(resp, Ok(Some(Response::Verified { ok: true, .. })));
            let msg = match resp {
                Ok(Some(Response::BiometricFailed { message })) => message,
                _ => String::new(),
            };
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak.upgrade() else { return };
                BIO_RESULT.with(|f| {
                    if let Some(f) = f.borrow().as_ref() {
                        f(&ui, ok, msg);
                    }
                });
            });
        });
        let _ = st;
    });
    {
        let st = st.clone();
        BIO_RESULT.with(|f| {
            *f.borrow_mut() = Some(Box::new(move |ui: &MainWindow, ok: bool, msg: String| {
                if ok {
                    // Biometrics open settings, but actions that need the secret will ask for it.
                    gate_passed(ui, &st);
                } else {
                    let g = ui.global::<Ui>();
                    g.set_entry_message(msg.into());
                    g.set_entry_error(true);
                    g.set_entry_shakes(g.get_entry_shakes() + 1);
                }
            }));
        });
    }
    cb!(on_setup_recovery_done, |ui, _st| { ui.global::<Ui>().set_setup_step(4); });
    cb!(on_setup_finish, |ui, st| {
        set_start_on_login(&ui, st, true);
        start_engine(&ui, st);
        audit::log("settings", None, Some("set up"));
        ui.global::<Ui>().set_setup_step(5);
        sync_settings(&ui, st);
    });

    cb!(on_show_waiting, |_ui, _st| { let _ = ipc::request(&Request::ShowWaiting); });
    cb!(on_section_changed, |ui, st| { rebuild_apps(&ui, st); });
    cb!(on_search_changed, |ui, st, _t: SharedString| { rebuild_apps(&ui, st); });
    cb!(on_app_toggled, |ui, st, id: SharedString, on: bool| {
        if let Some(rule) = find_rule(st, &id) {
            let name = rule.name.clone();
            st.borrow_mut().cfg.set_app_locked(rule, on);
            save(&ui, st);
            let profile = st.borrow().cfg.active_profile.clone();
            audit::log(if on { "lock-on" } else { "lock-off" }, Some(&name), Some(&profile));
            if on {
                start_engine(&ui, st);
            }
            // Update the row in place so its lock animation plays, then move
            // it to its new group a moment later.
            let apps = ui.global::<Ui>().get_apps();
            if let Some(i) = (0..apps.row_count()).find(|&i| apps.row_data(i).is_some_and(|a| a.id == id))
                && let Some(mut item) = apps.row_data(i)
            {
                item.locked = on;
                item.subtitle = subtitle(&st.borrow().cfg, &id, on).into();
                apps.set_row_data(i, item);
            }
            refresh_status(&ui, st);
            let weak = ui.as_weak();
            let st2 = Rc::downgrade(st);
            slint::Timer::single_shot(Duration::from_millis(550), move || {
                if let (Some(ui), Some(st)) = (weak.upgrade(), st2.upgrade()) {
                    rebuild_apps(&ui, &st);
                }
            });
        }
    });
    cb!(on_open_detail, |ui, st, id: SharedString| {
        let g = ui.global::<Ui>();
        let Some(item) = g.get_apps().iter().find(|a| a.id == id) else { return };
        let s = st.borrow();
        let rule = s.cfg.app(&id);
        g.set_detail_app(item.clone());
        g.set_detail_locked(item.locked);
        let sched = rule.and_then(|r| r.schedule.clone());
        g.set_detail_schedule(sched.is_some());
        let days: Vec<bool> = (0..7u8)
            .map(|d| sched.as_ref().map(|s| s.days.contains(&d)).unwrap_or(d < 5))
            .collect();
        g.set_detail_days(ModelRc::new(VecModel::from(days)));
        g.set_detail_from(sched.as_ref().map(|s| s.from.clone()).unwrap_or_else(|| "20:00".into()).into());
        g.set_detail_to(sched.as_ref().map(|s| s.to.clone()).unwrap_or_else(|| "07:00".into()).into());
        let rl = rule.and_then(|r| r.relock_minutes);
        g.set_detail_relock(DETAIL_RELOCK.iter().position(|v| *v == rl).unwrap_or(0) as i32);
        g.set_detail_error("".into());
        g.set_detail_own_lock(rule.and_then(|r| r.lock.as_ref()).map(|l| lock_name(l.lock_type)).unwrap_or("").into());
        drop(s);
        st.borrow_mut().detail_id = Some(id.to_string());
        g.set_detail_open(true);
    });
    cb!(on_detail_save, |ui, st| {
        let g = ui.global::<Ui>();
        let Some(id) = st.borrow().detail_id.clone() else { return };
        let Some(mut rule) = find_rule(st, &id) else { return };
        if g.get_detail_schedule() {
            let days: Vec<u8> = g.get_detail_days().iter().enumerate().filter(|(_, on)| *on).map(|(i, _)| i as u8).collect();
            let s = Schedule { days, from: g.get_detail_from().trim().to_string(), to: g.get_detail_to().trim().to_string() };
            if !s.is_valid() {
                g.set_detail_error("Pick at least one day and use times like 20:00".into());
                return;
            }
            rule.schedule = Some(s);
        } else {
            rule.schedule = None;
        }
        rule.relock_minutes = DETAIL_RELOCK.get(g.get_detail_relock() as usize).copied().flatten();
        let locked = g.get_detail_locked();
        {
            let mut s = st.borrow_mut();
            s.cfg.set_app_locked(rule.clone(), locked);
            if let Some(r) = s.cfg.apps.iter_mut().find(|a| a.id == id) {
                r.schedule = rule.schedule.clone();
                r.relock_minutes = rule.relock_minutes;
            }
        }
        save(&ui, st);
        g.set_detail_open(false);
        rebuild_apps(&ui, st);
        toast(&ui, st, "Saved");
    });
    cb!(on_set_profile, |ui, st, name: SharedString| {
        let target = st.borrow().cfg.profiles.iter().find(|p| p.name == name.as_str()).cloned();
        let Some(target) = target else { return };
        if target.name == st.borrow().cfg.active_profile {
            return;
        }
        if !target.lock_everything && st.borrow().session_secret.is_none() {
            st.borrow_mut().pending_profile = Some(name.to_string());
            open_gate(&ui, st, After::Profile);
            return;
        }
        do_profile(&ui, st, &name);
    });
    cb!(on_lock_all, |ui, st| {
        let open = st.borrow().status.as_ref().map(|s| s.unlocked.clone()).unwrap_or_default();
        match ipc::request(&Request::LockAll { quiet: true }) {
            Ok(_) if open.is_empty() => toast(&ui, st, "Nothing to lock: no locked app is open and unlocked"),
            Ok(_) => toast(&ui, st, &format!("Locked again: {}", short_list(&open))),
            Err(_) => toast(&ui, st, "Lockdot engine is not running"),
        }
        refresh_status(&ui, st);
    });
    cb!(on_apps_set_all, |ui, st, on: bool| {
        let apps = ui.global::<Ui>().get_apps();
        let ids: Vec<String> = (0..apps.row_count())
            .filter_map(|i| apps.row_data(i))
            .filter(|a| a.locked != on)
            .map(|a| a.id.to_string())
            .collect();
        let mut n = 0;
        for id in &ids {
            if let Some(rule) = find_rule(st, id) {
                st.borrow_mut().cfg.set_app_locked(rule, on);
                n += 1;
            }
        }
        if n == 0 {
            return;
        }
        save(&ui, st);
        let profile = st.borrow().cfg.active_profile.clone();
        if on {
            start_engine(&ui, st);
        }
        audit::log(if on { "lock-on" } else { "lock-off" }, None, Some(&format!("{} at once · {profile}", if n == 1 { "1 app".to_string() } else { format!("{n} apps") })));
        rebuild_apps(&ui, st);
        refresh_status(&ui, st);
        let what = if n == 1 { "1 app".to_string() } else { format!("{n} apps") };
        toast(&ui, st, &if on { format!("Locked {what}") } else { format!("Unlocked {what}") });
    });
    cb!(on_setting_bool, |ui, st, key: SharedString, v: bool| {
        {
            let mut s = st.borrow_mut();
            match key.as_str() {
                "biometrics" => s.cfg.security.biometrics = v,
                "relock_exit" => s.cfg.relock.on_app_exit = v,
                "relock_screen" => s.cfg.relock.on_screen_lock = v,
                "close_on_relock" => s.cfg.relock.close_on_relock = v,
                "intruder" => s.cfg.security.intruder_photo = v,
                "decoy" => s.cfg.security.decoy = v,
                "protect_settings" => s.cfg.security.protect_settings = v,
                _ => {}
            }
        }
        if key.as_str() == "start_on_login" {
            set_start_on_login(&ui, st, v);
            sync_settings(&ui, st);
            return;
        }
        if key.as_str() == "intruder" && v && !system::has_webcam() {
            toast(&ui, st, "No webcam found. Photos start once one is connected.");
        }
        save(&ui, st);
        sync_settings(&ui, st);
    });
    cb!(on_setting_int, |ui, st, key: SharedString, i: i32| {
        {
            let mut s = st.borrow_mut();
            match key.as_str() {
                "relock_minutes" => s.cfg.relock.after_minutes = RELOCK_MINUTES.get(i as usize).copied().unwrap_or(0),
                "max_attempts" => s.cfg.security.max_attempts = ATTEMPTS.get(i as usize).copied().unwrap_or(5),
                _ => {}
            }
        }
        save(&ui, st);
    });
    cb!(on_set_theme, |ui, st, i: i32| {
        ui.global::<Theme>().set_mode(i);
        ui.invoke_apply_theme();
        st.borrow_mut().cfg.theme = match i {
            1 => CfgTheme::Light,
            2 => CfgTheme::Dark,
            _ => CfgTheme::System,
        };
        save(&ui, st);
    });
    cb!(on_app_lock_set, |ui, st| {
        let Some(id) = st.borrow().detail_id.clone() else { return };
        ui.global::<Ui>().set_detail_open(false);
        if st.borrow().session_secret.is_none() {
            st.borrow_mut().pending_app = Some(id);
            open_gate(&ui, st, After::AppLock);
            return;
        }
        start_app_lock(&ui, st, &id);
    });
    cb!(on_app_lock_remove, |ui, st| {
        let Some(id) = st.borrow().detail_id.clone() else { return };
        if let Some(r) = st.borrow_mut().cfg.apps.iter_mut().find(|a| a.id == id) {
            r.lock = None;
        }
        save(&ui, st);
        ui.global::<Ui>().set_detail_own_lock("".into());
        toast(&ui, st, "It uses your main unlock method again");
    });
    cb!(on_change_secret, |ui, st| {
        st.borrow_mut().change_target = None;
        ui.global::<Ui>().set_change_title("New unlock method".into());
        if st.borrow().session_secret.is_none() {
            open_gate(&ui, st, After::ChangeSecret);
            return;
        }
        let g = ui.global::<Ui>();
        g.set_change_step(0);
        g.set_sheet("change".into());
    });
    cb!(on_change_choose, |ui, st, kind: SharedString| {
        let t = LockType::parse(&kind);
        let (title, sub) = match t {
            LockType::Pin => ("New PIN", "Use 4 to 12 digits"),
            LockType::Pattern => ("New pattern", "Connect at least 4 dots"),
            LockType::Password => ("New password", "At least 4 characters"),
        };
        begin_entry(&ui, st, Flow::ChangeFirst(t), title, sub);
        ui.global::<Ui>().set_entry_show_bio(false);
        ui.global::<Ui>().set_change_step(1);
    });
    cb!(on_new_recovery, |ui, st| {
        if st.borrow().session_secret.is_none() {
            open_gate(&ui, st, After::NewRecovery);
            return;
        }
        new_recovery(&ui, st);
    });
    cb!(on_pause, |ui, st, minutes: i32| {
        // Turning protection back on needs no PIN.
        if minutes > 0 && st.borrow().session_secret.is_none() {
            open_gate(&ui, st, After::Pause(minutes as u32));
            return;
        }
        do_pause(&ui, st, minutes as u32);
    });
    cb!(on_remote_action, |ui, st, action: slint::SharedString| {
        let after = match action.as_str() {
            "quit" => After::Quit,
            "profile" => After::Profile,
            _ => return,
        };
        if !st.borrow().cfg.is_set_up() {
            return;
        }
        if after == After::Profile {
            let s = &mut *st.borrow_mut();
            s.pending_profile = s.cfg.profiles.iter().find(|p| !p.lock_everything).map(|p| p.name.clone());
        }
        if st.borrow().session_secret.is_some() {
            st.borrow_mut().after = after;
            gate_passed(&ui, st);
        } else {
            open_gate(&ui, st, after);
        }
    });
    cb!(on_start_engine, |ui, st| {
        if !st.borrow().cfg.is_set_up() {
            ui.global::<Ui>().set_page(0);
            return;
        }
        if !st.borrow().cfg.start_on_login {
            set_start_on_login(&ui, st, true);
            sync_settings(&ui, st);
        }
        toast(&ui, st, "Starting protection…");
        start_engine(&ui, st);
    });
    cb!(on_quit_engine, |ui, st| {
        if st.borrow().session_secret.is_none() {
            open_gate(&ui, st, After::Quit);
            return;
        }
        do_quit(&ui, st);
    });
    cb!(on_strict_help, |ui, _st| {
        // Strict mode runs as root, so the user runs the command (and types
        // their password) in a terminal; Lockdot never asks for it.
        if ui.global::<Ui>().get_helper_active() {
            show_copy_sheet(&ui, "Turn off strict mode",
                "Run this in a terminal. It asks for your password there.", &system::helper_command("uninstall"));
        } else {
            show_copy_sheet(&ui, "Turn on strict mode",
                "Strict mode needs administrator rights, so run this once in a terminal. It asks for your password there.",
                &system::helper_command("install"));
        }
    });
    cb!(on_add_shortcut, |ui, st| {
        match system::add_shortcut() {
            Ok(()) => toast(&ui, st, "Shortcut added: Ctrl+Alt+K locks all apps"),
            Err(why) => show_copy_sheet(
                &ui,
                "Add the shortcut yourself",
                &format!("{why} In your system's keyboard settings, make a shortcut that runs this command:"),
                &system::lock_all_command(),
            ),
        }
    });
    cb!(on_update_check, |ui, st| { check_updates(&ui, st); });
    cb!(on_update_install, |ui, st, version: SharedString| { install_version(&ui, st, &version); });
    cb!(on_open_url, |ui, st, which: SharedString| {
        let url = match which.as_str() {
            "site" => lockdot_core::SITE_URL.to_string(),
            "guide" => format!("{}/guide.html", lockdot_core::SITE_URL.trim_end_matches('/')),
            "hood" => format!("{}/under-the-hood.html", lockdot_core::SITE_URL.trim_end_matches('/')),
            "repo" => lockdot_core::REPO_URL.to_string(),
            "issues" => format!("{}/issues", lockdot_core::REPO_URL),
            "coffee" => lockdot_core::COFFEE_URL.to_string(),
            "author" => lockdot_core::AUTHOR_URL.to_string(),
            _ => return,
        };
        open_link(&ui, &url);
        toast(&ui, st, "Opening in your browser");
    });
    // The copy itself happens in Slint (CodeBox.copy-all), which uses the
    // window's own clipboard; this only confirms it.
    cb!(on_copy_text, |ui, st, _text: SharedString| { toast(&ui, st, "Copied"); });
    cb!(on_clear_activity, |ui, _st| {
        audit::clear();
        if let Ok(rd) = std::fs::read_dir(paths::intruder_dir()) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        refresh_activity(&ui);
    });
    cb!(on_refresh, |ui, st| {
        st.borrow_mut().cfg = Config::load();
        refresh(&ui, st);
        sync_settings(&ui, st);
    });
}

fn lock_name(t: LockType) -> &'static str {
    match t {
        LockType::Pin => "PIN",
        LockType::Pattern => "pattern",
        LockType::Password => "password",
    }
}

/// Open the change sheet for one app's own unlock method.
fn start_app_lock(ui: &MainWindow, st: &St, id: &str) {
    let name = find_rule(st, id).map(|r| r.name).unwrap_or_else(|| id.to_string());
    st.borrow_mut().change_target = Some(id.to_string());
    let g = ui.global::<Ui>();
    g.set_change_title(format!("Unlock method for {name}").into());
    g.set_change_step(0);
    g.set_sheet("change".into());
}

fn save_app_lock(ui: &MainWindow, st: &St, id: &str, t: LockType, secret: &str) {
    let Some(mut rule) = find_rule(st, id) else { return };
    rule.lock = Some(lockdot_core::config::AppLock {
        lock_type: t,
        secret_hash: secret::hash(secret),
        pin_length: if t == LockType::Pin { secret.len() as u32 } else { 0 },
    });
    let name = rule.name.clone();
    {
        let mut s = st.borrow_mut();
        let locked = s.cfg.is_app_locked_in_profile(id);
        let lock = rule.lock.clone();
        s.cfg.set_app_locked(rule, locked);
        if let Some(r) = s.cfg.apps.iter_mut().find(|a| a.id == id) {
            r.lock = lock;
        }
    }
    save(ui, st);
    audit::log("settings", Some(&name), Some("own unlock method set"));
    let g = ui.global::<Ui>();
    g.set_sheet("".into());
    g.set_change_title("New unlock method".into());
    toast(ui, st, &format!("{name} now has its own {}", lock_name(t)));
    rebuild_apps(ui, st);
}

fn new_recovery(ui: &MainWindow, st: &St) {
    let code = secret::new_recovery_code();
    st.borrow_mut().cfg.recovery_hash = Some(secret::hash(&code));
    save(ui, st);
    audit::log("settings", None, Some("new recovery code"));
    let g = ui.global::<Ui>();
    g.set_recovery_code(code.into());
    g.set_sheet("recovery".into());
}

type BioFn = Box<dyn Fn(&MainWindow, bool, String)>;
thread_local! {
    static BIO_RESULT: RefCell<Option<BioFn>> = const { RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_lists_stay_short() {
        let list = |n: usize| super::short_list(&["Chat", "Mail", "Photos", "Music"].map(String::from)[..n]);
        assert_eq!([list(0), list(1), list(2), list(3), list(4)], ["", "Chat", "Chat and Mail", "Chat, Mail and 1 more", "Chat, Mail and 2 more"]);
    }
}
