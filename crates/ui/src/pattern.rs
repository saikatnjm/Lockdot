//! Android-style 3x3 pattern input. Dots are numbered 1..9.

const CENTERS: [(f32, f32); 9] = [
    (42.0, 42.0), (132.0, 42.0), (222.0, 42.0),
    (42.0, 132.0), (132.0, 132.0), (222.0, 132.0),
    (42.0, 222.0), (132.0, 222.0), (222.0, 222.0),
];
const HIT: f32 = 34.0;

#[derive(Default)]
pub struct Pattern {
    seq: Vec<usize>,
    pointer: Option<(f32, f32)>,
    active: bool,
}

impl Pattern {
    fn hit(x: f32, y: f32) -> Option<usize> {
        CENTERS.iter().position(|(cx, cy)| (x - cx).powi(2) + (y - cy).powi(2) <= HIT * HIT)
    }

    fn add(&mut self, i: usize) {
        if self.seq.contains(&i) {
            return;
        }
        // Passing straight over a middle dot picks it up, like on phones.
        if let Some(&last) = self.seq.last() {
            let (lr, lc) = (last / 3, last % 3);
            let (r, c) = (i / 3, i % 3);
            if (lr + r) % 2 == 0 && (lc + c) % 2 == 0 {
                let mid = ((lr + r) / 2) * 3 + (lc + c) / 2;
                if mid != last && mid != i && !self.seq.contains(&mid) {
                    self.seq.push(mid);
                }
            }
        }
        self.seq.push(i);
    }

    pub fn down(&mut self, x: f32, y: f32) {
        self.seq.clear();
        self.active = true;
        self.pointer = Some((x, y));
        if let Some(i) = Self::hit(x, y) {
            self.add(i);
        }
    }

    pub fn moved(&mut self, x: f32, y: f32) {
        if !self.active {
            return;
        }
        self.pointer = Some((x, y));
        if let Some(i) = Self::hit(x, y) {
            self.add(i);
        }
    }

    /// Finish drawing. Returns the pattern as "1-5-9-6" (empty if nothing drawn).
    pub fn up(&mut self) -> String {
        self.active = false;
        self.pointer = None;
        self.secret()
    }

    pub fn secret(&self) -> String {
        self.seq.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join("-")
    }

    pub fn clear(&mut self) {
        self.seq.clear();
        self.pointer = None;
        self.active = false;
    }

    pub fn lit(&self) -> Vec<bool> {
        (0..9).map(|i| self.seq.contains(&i)).collect()
    }

    pub fn path(&self) -> String {
        let mut s = String::new();
        for (n, i) in self.seq.iter().enumerate() {
            let (x, y) = CENTERS[*i];
            s.push_str(&format!("{} {x} {y} ", if n == 0 { "M" } else { "L" }));
        }
        if let (Some((x, y)), true) = (self.pointer, !self.seq.is_empty()) {
            s.push_str(&format!("L {x} {y}"));
        }
        if s.is_empty() { "M 0 0".into() } else { s }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_and_picks_middle() {
        let mut p = Pattern::default();
        p.down(42.0, 42.0);
        p.moved(222.0, 42.0); // passes over dot 2
        p.moved(222.0, 222.0); // passes over dot 6
        assert_eq!(p.up(), "1-2-3-6-9");
    }
}
