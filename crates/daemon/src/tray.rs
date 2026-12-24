//! Tray icon (Linux, StatusNotifierItem). Needs the AppIndicator extension on GNOME.

use crate::engine::{Msg, TrayCmd};
use std::sync::mpsc::Sender;

#[derive(Clone, Default)]
pub struct TrayState {
    pub protecting: bool,
    pub paused: bool,
    pub guest: bool,
    pub waiting: usize,
    pub profile: String,
}

pub struct LockTray {
    pub tx: Sender<Msg>,
    pub state: TrayState,
}

/// A 32x32 ARGB icon: 3x3 dots with a keyhole in the middle (the Lockdot mark).
fn icon(active: bool) -> ksni::Icon {
    let (w, h) = (32i32, 32i32);
    let mut data = vec![0u8; (w * h * 4) as usize];
    let tile: [u8; 3] = if active { [0xC8, 0xF5, 0x42] } else { [0x80, 0x80, 0x88] };
    let dot: [u8; 3] = if active { [0x0B, 0x0D, 0x06] } else { [0xFF, 0xFF, 0xFF] };
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            // Rounded square, radius 7.
            let (cx, cy) = (x.clamp(7, 24), y.clamp(7, 24));
            let (dx, dy) = ((x - cx) as f32, (y - cy) as f32);
            if dx * dx + dy * dy > 49.0 {
                continue;
            }
            let mut px = [0xFF, tile[0], tile[1], tile[2]];
            for gy in 0..3 {
                for gx in 0..3 {
                    if gx == 1 && gy == 1 {
                        continue; // the keyhole sits here
                    }
                    let (ox, oy) = (9 + gx * 7, 9 + gy * 7);
                    let (ddx, ddy) = ((x - ox) as f32, (y - oy) as f32);
                    if ddx * ddx + ddy * ddy <= 5.0 {
                        px = [0xFF, dot[0], dot[1], dot[2]];
                    }
                }
            }
            // Keyhole in the middle: round head, flared stem.
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let head = (fx - 16.0).powi(2) + (fy - 15.0).powi(2) <= 2.6 * 2.6;
            let stem = (15.0..20.5).contains(&fy) && (fx - 16.0).abs() <= 1.1 + (fy - 15.0) * 0.22;
            if head || stem {
                px = [0xFF, dot[0], dot[1], dot[2]];
            }
            data[i..i + 4].copy_from_slice(&px);
        }
    }
    ksni::Icon { width: w, height: h, data }
}

impl ksni::Tray for LockTray {
    fn id(&self) -> String {
        "lockdot".into()
    }
    fn title(&self) -> String {
        "Lockdot".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![icon(self.state.protecting && !self.state.paused)]
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Lockdot".into(),
            description: self.status_line(),
            ..Default::default()
        }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(Msg::Tray(TrayCmd::Open));
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let mut items: Vec<ksni::MenuItem<Self>> = vec![
            StandardItem { label: self.status_line(), enabled: false, ..Default::default() }.into(),
            MenuItem::Separator,
            StandardItem {
                label: "Open Lockdot".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Msg::Tray(TrayCmd::Open));
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Lock again now".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Msg::Tray(TrayCmd::LockAll));
                }),
                ..Default::default()
            }
            .into(),
        ];
        if self.state.waiting > 0 {
            items.push(
                StandardItem {
                    label: format!("Unlock waiting apps ({})", self.state.waiting),
                    activate: Box::new(|t: &mut Self| {
                        let _ = t.tx.send(Msg::Tray(TrayCmd::ShowWaiting));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(
            CheckmarkItem {
                label: "Guest mode".into(),
                checked: self.state.guest,
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Msg::Tray(TrayCmd::ToggleGuest));
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit (apps stay locked)".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Msg::Tray(TrayCmd::Quit));
                }),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

impl LockTray {
    fn status_line(&self) -> String {
        if !self.state.protecting {
            "Protection is off".into()
        } else if self.state.paused {
            "Protection paused".into()
        } else {
            format!("Protection on · {}", self.state.profile)
        }
    }
}

pub type Handle = ksni::blocking::Handle<LockTray>;

pub fn start(tx: Sender<Msg>, state: TrayState) -> Option<Handle> {
    use ksni::blocking::TrayMethods;
    LockTray { tx, state }.spawn().map_err(|e| crate::log(&format!("tray unavailable: {e}"))).ok()
}
