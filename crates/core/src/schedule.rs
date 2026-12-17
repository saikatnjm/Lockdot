//! "Lock only at these times" rules, e.g. games on school nights.

use chrono::{Datelike, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// 0 = Monday ... 6 = Sunday. The day the window *starts* on.
    pub days: Vec<u8>,
    /// "HH:MM", 24h.
    pub from: String,
    /// "HH:MM". If earlier than `from`, the window runs past midnight.
    pub to: String,
}

fn parse(t: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(t.trim(), "%H:%M").ok()
}

impl Schedule {
    pub fn is_valid(&self) -> bool {
        parse(&self.from).is_some() && parse(&self.to).is_some() && !self.days.is_empty()
    }

    /// Is the lock window active at `now` (local time)?
    pub fn active_at<T: Datelike + Timelike>(&self, now: &T) -> bool {
        let (Some(from), Some(to)) = (parse(&self.from), parse(&self.to)) else {
            return true; // broken schedule: fail safe, stay locked
        };
        let day = now.weekday().num_days_from_monday() as u8;
        let yesterday = (day + 6) % 7;
        let t = NaiveTime::from_hms_opt(now.hour(), now.minute(), 0).unwrap_or_default();
        if from == to {
            return self.days.contains(&day);
        }
        if from < to {
            self.days.contains(&day) && t >= from && t < to
        } else {
            // Overnight window: today's part after `from`, or yesterday's part before `to`.
            (self.days.contains(&day) && t >= from) || (self.days.contains(&yesterday) && t < to)
        }
    }

    pub fn active_now(&self) -> bool {
        self.active_at(&chrono::Local::now())
    }

    pub fn describe(&self) -> String {
        const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let mut d: Vec<u8> = self.days.clone();
        d.sort_unstable();
        d.dedup();
        let days = if d.len() == 7 {
            "Every day".to_string()
        } else if d == [0, 1, 2, 3, 4] {
            "Weekdays".to_string()
        } else if d == [5, 6] {
            "Weekends".to_string()
        } else {
            d.iter().filter_map(|i| NAMES.get(*i as usize)).cloned().collect::<Vec<_>>().join(", ")
        };
        format!("{days} {}–{}", self.from, self.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap()
    }

    #[test]
    fn daytime_window() {
        // 2026-12-14 is a Monday.
        let s = Schedule { days: vec![0], from: "09:00".into(), to: "17:00".into() };
        assert!(s.active_at(&at(2026, 12, 14, 10, 0)));
        assert!(!s.active_at(&at(2026, 12, 14, 18, 0)));
        assert!(!s.active_at(&at(2026, 12, 15, 10, 0)));
    }

    #[test]
    fn overnight_window() {
        let s = Schedule { days: vec![6], from: "20:00".into(), to: "07:00".into() };
        assert!(s.active_at(&at(2026, 12, 20, 21, 0))); // Sunday night
        assert!(s.active_at(&at(2026, 12, 21, 6, 30))); // Monday early
        assert!(!s.active_at(&at(2026, 12, 21, 8, 0)));
    }
}
