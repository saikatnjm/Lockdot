//! `lockdot prompt <id>`: the full-screen lock screen for a frozen app.

use crate::pattern::Pattern;
use crate::system;
use crate::{LockWindow, ui_error};
use lockdot_core::ipc::{self, Conn, Request, Response};
use lockdot_core::secret::{self, LockType};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct State {
    id: u64,
    mode: LockType,
    pin: String,
    pattern: Pattern,
    pin_length: u32,
    wait_until: Option<Instant>,
    busy: bool,
}

fn wait_text(secs: u32) -> String {
    format!("Too many tries. Try again in {}:{:02}", secs / 60, secs % 60)
}

pub fn run(id: u64) -> Result<(), slint::PlatformError> {
    // Announce ourselves; the engine answers with what to show.
    let mut conn = Conn::connect().map_err(ui_error)?;
    conn.send(&Request::PromptHello { prompt: id }).map_err(ui_error)?;
    let info = conn.recv::<Response>().map_err(ui_error)?;
    let Some(Response::PromptInfo { app_name, app_icon, lock_type, pin_length, biometric, attempts_left: _, wait_secs, decoy }) = info else {
        return Ok(()); // nothing to unlock any more
    };

    let ui = LockWindow::new()?;
    #[cfg(feature = "headless")]
    crate::headless::register(&ui);
    ui.set_app_name(app_name.clone().into());
    ui.set_letter(system::letter_for(&app_name).into());
    ui.set_tint(system::tint_for(&app_name));
    if let Some(img) = system::icon(app_icon.as_deref()) {
        ui.set_app_icon(img);
        ui.set_has_icon(true);
    }
    ui.set_mode(lock_type.as_str().into());
    ui.set_pin_length(pin_length as i32);
    ui.set_show_bio(biometric.is_some());
    ui.set_bio_name(biometric.clone().unwrap_or_default().into());
    ui.set_decoy(decoy);

    let state = Rc::new(RefCell::new(State {
        id,
        mode: lock_type,
        pin: String::new(),
        pattern: Pattern::default(),
        pin_length,
        wait_until: (wait_secs > 0).then(|| Instant::now() + Duration::from_secs(wait_secs as u64)),
        busy: false,
    }));

    // Pushes from the engine (unlocked by fingerprint elsewhere, app closed...).
    {
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            // Ends on Unlocked/Close, or when the engine goes away.
            loop {
                match conn.recv::<Response>() {
                    Ok(Some(Response::Unlocked | Response::Close)) | Ok(None) => break,
                    Ok(Some(_)) => {}
                    // A line we can't read (newer engine): skip it.
                    Err(e) if e.kind() == std::io::ErrorKind::Other => {}
                    Err(_) => break,
                }
            }
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.hide();
                }
                let _ = slint::quit_event_loop();
            });
        });
    }

    // Lockout countdown.
    let timer = slint::Timer::default();
    {
        let weak = ui.as_weak();
        let st = state.clone();
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
            let Some(ui) = weak.upgrade() else { return };
            let left = st.borrow().wait_until.map(|t| t.saturating_duration_since(Instant::now()).as_secs() as u32).unwrap_or(0);
            if left == 0 && st.borrow().wait_until.is_some() {
                st.borrow_mut().wait_until = None;
                ui.set_message("".into());
                ui.set_error(false);
            }
            ui.set_wait_secs(left as i32);
            ui.set_wait_text(wait_text(left).into());
        });
    }

    let submit: Rc<dyn Fn(String)> = {
        let weak = ui.as_weak();
        let st = state.clone();
        Rc::new(move |secret: String| {
            if secret.is_empty() || st.borrow().busy {
                return;
            }
            st.borrow_mut().busy = true;
            let id = st.borrow().id;
            let w = weak.clone();
            std::thread::spawn(move || {
                let resp = ipc::request(&Request::Verify { prompt: Some(id), secret });
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = w.upgrade() else { return };
                    on_verified(&ui, resp);
                });
            });
        })
    };

    // Shared handling of a verify answer (needs access to state via a thread-local).
    STATE.with(|s| *s.borrow_mut() = Some(state.clone()));

    {
        let weak = ui.as_weak();
        let st = state.clone();
        let submit = submit.clone();
        ui.on_digit(move |d: SharedString| {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_decoy() {
                return;
            }
            let mut s = st.borrow_mut();
            if s.busy || s.wait_until.is_some() || s.pin.len() >= 12 {
                return;
            }
            s.pin.push_str(&d);
            ui.set_typed(s.pin.len() as i32);
            ui.set_error(false);
            ui.set_message("".into());
            if s.pin_length > 0 && s.pin.len() as u32 == s.pin_length {
                let secret = s.pin.clone();
                drop(s);
                submit(secret);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        ui.on_delete(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = st.borrow_mut();
            s.pin.pop();
            ui.set_typed(s.pin.len() as i32);
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        let submit = submit.clone();
        ui.on_submit(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mode = st.borrow().mode;
            let secret = match mode {
                // Too short to be right: don't count a wrong try.
                LockType::Pin if st.borrow().pin.len() < 4 => {
                    ui.set_message("Enter at least 4 digits".into());
                    return;
                }
                LockType::Pin => st.borrow().pin.clone(),
                LockType::Password => ui.get_password().to_string(),
                LockType::Pattern => st.borrow().pattern.secret(),
            };
            submit(secret);
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        ui.on_pattern_down(move |x, y| {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = st.borrow_mut();
            if s.busy || s.wait_until.is_some() {
                return;
            }
            s.pattern.down(x, y);
            ui.set_error(false);
            ui.set_message("".into());
            ui.set_lit(ModelRc::new(VecModel::from(s.pattern.lit())));
            ui.set_path_cmds(s.pattern.path().into());
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        ui.on_pattern_move(move |x, y| {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = st.borrow_mut();
            s.pattern.moved(x, y);
            ui.set_lit(ModelRc::new(VecModel::from(s.pattern.lit())));
            ui.set_path_cmds(s.pattern.path().into());
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        let submit = submit.clone();
        ui.on_pattern_up(move || {
            let Some(ui) = weak.upgrade() else { return };
            let secret = st.borrow_mut().pattern.up();
            ui.set_path_cmds(st.borrow().pattern.path().into());
            if secret.is_empty() {
                return;
            }
            if secret.split('-').count() < 4 {
                st.borrow_mut().pattern.clear();
                ui.set_lit(ModelRc::new(VecModel::from(vec![false; 9])));
                ui.set_path_cmds("M 0 0".into());
                ui.set_message("Connect at least 4 dots".into());
                ui.set_error(true);
                ui.invoke_shake();
                return;
            }
            submit(secret);
        });
    }
    {
        let st = state.clone();
        ui.on_cancel(move || {
            let id = st.borrow().id;
            let _ = ipc::request(&Request::Cancel { prompt: id });
            let _ = slint::quit_event_loop();
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        let bio = move || {
            let id = st.borrow().id;
            let w = weak.clone();
            if let Some(ui) = w.upgrade() {
                ui.set_message("Touch the fingerprint reader".into());
                ui.set_error(false);
            }
            std::thread::spawn(move || {
                // A separate connection: the reply can take a while.
                let resp = Conn::connect().and_then(|mut c| {
                    c.send(&Request::Biometric { prompt: Some(id) })?;
                    c.recv::<Response>()
                });
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = w.upgrade() else { return };
                    match resp {
                        Ok(Some(Response::Verified { ok: true, .. })) => unlocked(&ui),
                        Ok(Some(Response::BiometricFailed { message })) => {
                            ui.set_message(message.into());
                            ui.set_error(true);
                        }
                        _ => ui.set_message("".into()),
                    }
                });
            });
        };
        let bio = Rc::new(bio);
        let b2 = bio.clone();
        ui.on_bio(move || b2());
        let auto = biometric.is_some() && wait_secs == 0;
        if auto && !decoy {
            // Like a phone: the fingerprint reader is ready right away.
            let b3 = bio.clone();
            slint::Timer::single_shot(Duration::from_millis(300), move || b3());
        }
        // Behind the decoy, the reader starts once the real lock screen shows.
        let b4 = bio.clone();
        ui.on_reveal(move || {
            if auto {
                b4();
            }
        });
    }
    {
        let weak = ui.as_weak();
        let st = state.clone();
        ui.on_recover(move || {
            let Some(ui) = weak.upgrade() else { return };
            let code = ui.get_recovery_code().to_string();
            let a = ui.get_new_pin().to_string();
            let b = ui.get_new_pin2().to_string();
            if a != b {
                ui.set_recovery_error("The two PINs don't match".into());
                return;
            }
            if let Err(m) = secret::validate(LockType::Pin, &a) {
                ui.set_recovery_error(m.into());
                return;
            }
            let id = st.borrow().id;
            match ipc::request(&Request::Recover { code, lock_type: LockType::Pin, new_secret: a.clone() }) {
                Ok(Response::Verified { ok: true, .. }) => {
                    let _ = ipc::request(&Request::Verify { prompt: Some(id), secret: a });
                    unlocked(&ui);
                }
                Ok(Response::Verified { wait_secs, .. }) if wait_secs > 0 => {
                    ui.set_recovery_error(wait_text(wait_secs).into());
                }
                Ok(Response::Error { message }) => ui.set_recovery_error(message.into()),
                _ => ui.set_recovery_error("That recovery code is not right".into()),
            }
        });
    }
    {
        let st = state.clone();
        ui.window().on_close_requested(move || {
            let id = st.borrow().id;
            let _ = ipc::request(&Request::Cancel { prompt: id });
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
    }

    ui.show()?;
    ui.window().set_fullscreen(true);
    ui.invoke_focus_keys();
    slint::run_event_loop()?;
    drop(timer);
    Ok(())
}

thread_local! {
    static STATE: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

fn on_verified(ui: &LockWindow, resp: std::io::Result<Response>) {
    let Some(st) = STATE.with(|s| s.borrow().clone()) else { return };
    let mut s = st.borrow_mut();
    s.busy = false;
    match resp {
        Ok(Response::Verified { ok: true, .. }) => unlocked(ui),
        Ok(Response::Verified { ok: false, attempts_left, wait_secs }) => {
            s.pin.clear();
            s.pattern.clear();
            ui.set_typed(0);
            ui.set_password("".into());
            ui.set_lit(ModelRc::new(VecModel::from(vec![false; 9])));
            ui.set_path_cmds("M 0 0".into());
            ui.set_error(true);
            ui.invoke_shake();
            if wait_secs > 0 {
                s.wait_until = Some(Instant::now() + Duration::from_secs(wait_secs as u64));
                ui.set_wait_secs(wait_secs as i32);
                ui.set_wait_text(wait_text(wait_secs).into());
            } else {
                let what = match s.mode {
                    LockType::Pin => "Wrong PIN",
                    LockType::Pattern => "Wrong pattern",
                    LockType::Password => "Wrong password",
                };
                let msg = if attempts_left <= 2 {
                    format!("{what}. {attempts_left} {} left", if attempts_left == 1 { "try" } else { "tries" })
                } else {
                    format!("{what}. Try again")
                };
                ui.set_message(msg.into());
            }
        }
        Ok(Response::Close) | Ok(Response::Unlocked) => {
            let _ = slint::quit_event_loop();
        }
        _ => {
            ui.set_message("Lockdot engine is not responding".into());
            ui.set_error(true);
        }
    }
}

/// Show the short "unlocked" animation, then close the lock screen.
fn unlocked(ui: &LockWindow) {
    ui.set_unlocked(true);
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(420), move || {
        if let Some(ui) = weak.upgrade() {
            let _ = ui.hide();
        }
        let _ = slint::quit_event_loop();
    });
}
