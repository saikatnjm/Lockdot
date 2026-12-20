//! Dev-only headless test harness (cargo feature `headless`).
//!
//! LOCKDOT_HEADLESS=<dir> runs the real UI with Slint's software renderer into
//! memory (no window appears) and plays the script in LOCKDOT_SCRIPT
//! (LOCKDOT_PROMPT_SCRIPT for the lock screen):
//!
//!   tap <text> [n]      click the n-th (default: last) visible element labelled <text>
//!   click <x> <y>       click at a logical position
//!   drag x,y x,y ...    press, move through points, release (pattern drawing)
//!   dragin <label>; x,y ...  same, relative to the element with that label
//!   type <text>         type characters
//!   key <Name>          Return | Escape | Backspace | Tab | Ctrl+C
//!   scroll <x> <y> <dy> wheel scroll
//!   wait <ms>
//!   shot <name>         save <dir>/<name>.png
//!   expect <text>       fail unless a visible element is labelled <text>
//!   absent <text>       fail if one is
//!   clipboard <shape>   fail unless the copied text matches (X = A-Z/0-9)
//!   clipboardhas <text> fail unless the copied text contains <text>
//!   echo <text>
//!
//! Exits 0 if every step passed, 1 otherwise.

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize, Rgb8Pixel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Job = Box<dyn FnOnce() + Send>;
type Finder = Box<dyn Fn(&str) -> Vec<(f32, f32, f32, f32)>>;

thread_local! {
    static FINDER: RefCell<Option<Finder>> = const { RefCell::new(None) };
}

struct Proxy {
    tx: Mutex<Sender<Job>>,
    quit: Arc<AtomicBool>,
}

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        self.quit.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn invoke_from_event_loop(&self, event: Job) -> Result<(), slint::EventLoopError> {
        self.tx.lock().unwrap().send(event).map_err(|_| slint::EventLoopError::EventLoopTerminated)
    }
}

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    tx: Sender<Job>,
    rx: RefCell<Receiver<Job>>,
    quit: Arc<AtomicBool>,
    w: u32,
    h: u32,
    clip: RefCell<String>,
}

/// Call before creating any window.
pub fn install() {
    let (w, h) = std::env::var("LOCKDOT_HEADLESS_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().ok(), b.parse().ok())))
        .and_then(|(a, b)| Some((a?, b?)))
        .unwrap_or((460u32, 820u32));
    let (tx, rx) = channel();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.set_size(PhysicalSize::new(w, h));
    let p = Headless { window, tx, rx: RefCell::new(rx), quit: Arc::new(AtomicBool::new(false)), w, h, clip: RefCell::default() };
    slint::platform::set_platform(Box::new(p)).expect("headless platform");
}

/// Let the script find elements by their text / accessible label.
pub fn register<T: ComponentHandle + 'static>(ui: &T) {
    let weak = ui.as_weak();
    FINDER.with(|f| {
        *f.borrow_mut() = Some(Box::new(move |label: &str| {
            let Some(ui) = weak.upgrade() else { return vec![] };
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(&ui, label)
                .map(|e| {
                    let p = e.absolute_position();
                    let s = e.size();
                    (p.x, p.y, s.width, s.height)
                })
                .collect()
        }));
    });
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn set_clipboard_text(&self, text: &str, clipboard: slint::platform::Clipboard) {
        if clipboard == slint::platform::Clipboard::DefaultClipboard {
            *self.clip.borrow_mut() = text.to_string();
        }
    }

    fn clipboard_text(&self, clipboard: slint::platform::Clipboard) -> Option<String> {
        (clipboard == slint::platform::Clipboard::DefaultClipboard).then(|| self.clip.borrow().clone())
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy { tx: Mutex::new(self.tx.clone()), quit: self.quit.clone() }))
    }

    fn run_event_loop(&self) -> Result<(), slint::PlatformError> {
        let out = std::path::PathBuf::from(std::env::var("LOCKDOT_HEADLESS").unwrap_or_else(|_| ".".into()));
        let _ = std::fs::create_dir_all(&out);
        // The lock screen (`lockdot prompt`) has its own script.
        let var = if std::env::args().nth(1).as_deref() == Some("prompt") { "LOCKDOT_PROMPT_SCRIPT" } else { "LOCKDOT_SCRIPT" };
        let script: Vec<String> = std::env::var(var)
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        let (w, h) = (self.w as usize, self.h as usize);
        let mut buf = vec![Rgb8Pixel::default(); w * h];
        let mut step = 0usize;
        let mut next_at = Instant::now() + Duration::from_millis(400);
        let mut failed = 0;
        let win = self.window.clone();
        // `press <label>` holds the pointer down until `release` (long-press tests).
        let mut held: Option<LogicalPosition> = None;
        loop {
            slint::platform::update_timers_and_animations();
            while let Ok(job) = self.rx.borrow().try_recv() {
                job();
            }
            win.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            if self.quit.load(Ordering::SeqCst) {
                break;
            }
            if Instant::now() >= next_at {
                if step >= script.len() {
                    println!("RESULT {}", if failed == 0 { "PASS" } else { "FAIL" });
                    crate::single::release();
                    std::process::exit(if failed == 0 { 0 } else { 1 });
                }
                let line = script[step].clone();
                step += 1;
                let (cmd, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
                let mut delay = 120u64;
                let ok = match cmd {
                    "wait" => {
                        delay = rest.trim().parse().unwrap_or(200);
                        true
                    }
                    "echo" => {
                        println!("-- {rest}");
                        true
                    }
                    "click" => {
                        let v: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
                        v.len() == 2 && {
                            click(&win, v[0], v[1]);
                            true
                        }
                    }
                    "tap" => {
                        let (label, n) = split_n(rest);
                        match pick(label, n, w as f32, h as f32) {
                            Some((x, y)) => {
                                click(&win, x, y);
                                true
                            }
                            None => false,
                        }
                    }
                    "press" => {
                        let (label, n) = split_n(rest);
                        match pick(label, n, w as f32, h as f32) {
                            Some((x, y)) => {
                                let position = LogicalPosition::new(x, y);
                                win.dispatch_event(WindowEvent::PointerMoved { position });
                                win.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
                                held = Some(position);
                                true
                            }
                            None => false,
                        }
                    }
                    "release" => match held.take() {
                        Some(position) => {
                            win.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
                            true
                        }
                        None => false,
                    },
                    "drag" => {
                        let pts: Vec<(f32, f32)> = rest
                            .split_whitespace()
                            .filter_map(|p| p.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
                            .collect();
                        drag(&win, &pts);
                        !pts.is_empty()
                    }
                    "dragin" => {
                        // dragin <label>; x,y x,y ...  (points relative to that element)
                        let (label, pts) = rest.split_once(';').unwrap_or((rest, ""));
                        match find_rect(label.trim(), w as f32, h as f32) {
                            Some((ox, oy)) => {
                                let pts: Vec<(f32, f32)> = pts
                                    .split_whitespace()
                                    .filter_map(|p| p.split_once(',').and_then(|(a, b)| Some((ox + a.parse::<f32>().ok()?, oy + b.parse::<f32>().ok()?))))
                                    .collect();
                                drag(&win, &pts);
                                !pts.is_empty()
                            }
                            None => false,
                        }
                    }
                    "type" => {
                        for c in rest.chars() {
                            key(&win, c.to_string().into());
                        }
                        true
                    }
                    "key" if rest.trim() == "Ctrl+C" => {
                        let ctrl: slint::SharedString = Key::Control.into();
                        win.dispatch_event(WindowEvent::KeyPressed { text: ctrl.clone() });
                        key(&win, "c".into());
                        win.dispatch_event(WindowEvent::KeyReleased { text: ctrl });
                        true
                    }
                    "key" => {
                        let k: slint::SharedString = match rest.trim() {
                            "Return" | "Enter" => Key::Return.into(),
                            "Escape" => Key::Escape.into(),
                            "Backspace" => Key::Backspace.into(),
                            "Tab" => Key::Tab.into(),
                            other => other.into(),
                        };
                        key(&win, k);
                        true
                    }
                    "scroll" => {
                        let v: Vec<f32> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
                        v.len() == 3 && {
                            win.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(v[0], v[1]) });
                            win.dispatch_event(WindowEvent::PointerScrolled {
                                position: LogicalPosition::new(v[0], v[1]),
                                delta_x: 0.0,
                                delta_y: v[2],
                            });
                            true
                        }
                    }
                    "shot" => {
                        win.request_redraw();
                        win.draw_if_needed(|r| {
                            r.render(&mut buf, w);
                        });
                        write_png(&out.join(format!("{}.png", rest.trim())), w, h, &buf).is_ok()
                    }
                    "expect" => pick(rest.trim(), None, w as f32, h as f32).is_some(),
                    "absent" => pick(rest.trim(), None, w as f32, h as f32).is_none(),
                    "clipboard" => clip_matches(&self.clip.borrow(), rest.trim()),
                    "clipboardhas" => self.clip.borrow().contains(rest.trim()),
                    _ => false,
                };
                if ok {
                    println!("ok   {line}");
                } else {
                    failed += 1;
                    println!("FAIL {line}");
                }
                next_at = Instant::now() + Duration::from_millis(delay);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }
}

fn split_n(rest: &str) -> (&str, Option<usize>) {
    let rest = rest.trim();
    if let Some((a, b)) = rest.rsplit_once(' ')
        && let Ok(n) = b.parse::<usize>() {
            return (a, Some(n));
        }
    (rest, None)
}

/// Centre of a visible element with this label.
fn pick(label: &str, n: Option<usize>, w: f32, h: f32) -> Option<(f32, f32)> {
    let found = FINDER.with(|f| f.borrow().as_ref().map(|f| f(label)).unwrap_or_default());
    let vis: Vec<(f32, f32)> = found
        .into_iter()
        .filter(|(x, y, sw, sh)| *sw > 0.0 && *sh > 0.0 && x + sw / 2.0 >= 0.0 && x + sw / 2.0 <= w && y + sh / 2.0 >= 0.0 && y + sh / 2.0 <= h)
        .map(|(x, y, sw, sh)| (x + sw / 2.0, y + sh / 2.0))
        .collect();
    match n {
        Some(i) => vis.get(i).copied(),
        None => vis.last().copied(),
    }
}

/// Top-left corner of a visible element with this label.
fn find_rect(label: &str, w: f32, h: f32) -> Option<(f32, f32)> {
    let found = FINDER.with(|f| f.borrow().as_ref().map(|f| f(label)).unwrap_or_default());
    found
        .into_iter()
        .filter(|(x, y, sw, sh)| *sw > 0.0 && *sh > 0.0 && *x < w && *y < h)
        .map(|(x, y, _, _)| (x, y))
        .next_back()
}

fn click(win: &MinimalSoftwareWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    win.dispatch_event(WindowEvent::PointerMoved { position });
    win.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    win.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
}

fn drag(win: &MinimalSoftwareWindow, pts: &[(f32, f32)]) {
    let Some(&(x0, y0)) = pts.first() else { return };
    let p0 = LogicalPosition::new(x0, y0);
    win.dispatch_event(WindowEvent::PointerMoved { position: p0 });
    win.dispatch_event(WindowEvent::PointerPressed { position: p0, button: PointerEventButton::Left });
    let mut last = (x0, y0);
    for &(x, y) in &pts[1..] {
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let p = LogicalPosition::new(last.0 + (x - last.0) * t, last.1 + (y - last.1) * t);
            win.dispatch_event(WindowEvent::PointerMoved { position: p });
        }
        last = (x, y);
    }
    win.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(last.0, last.1), button: PointerEventButton::Left });
}

fn key(win: &MinimalSoftwareWindow, text: slint::SharedString) {
    win.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    win.dispatch_event(WindowEvent::KeyReleased { text });
}

/// Minimal PNG writer (stored deflate blocks), no extra crates.
fn write_png(path: &std::path::Path, w: usize, h: usize, px: &[Rgb8Pixel]) -> std::io::Result<()> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        for p in &px[y * w..(y + 1) * w] {
            raw.extend_from_slice(&[p.r, p.g, p.b]);
        }
    }
    let mut z = vec![0x78, 0x01];
    for (i, block) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(block.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)
}

/// Tiny matcher for `clipboard`: `X` = A-Z or 0-9, anything else literal.
/// Enough for the recovery-code shape (XXXX-XXXX-XXXX-XXXX) without a regex crate.
fn clip_matches(text: &str, pat: &str) -> bool {
    text.chars().count() == pat.chars().count()
        && text.chars().zip(pat.chars()).all(|(t, p)| match p {
            'X' => t.is_ascii_uppercase() || t.is_ascii_digit(),
            _ => t == p,
        })
}
