//! Same size transitions and policy choices as switch.rails.
use super::{Heads, Policy, Table};

impl Table {
    pub fn start(kind: u8, peak: usize, high: usize, names: &[String], mode: u32) -> Option<Self> {
        if high == 0 || high > peak || kind > 4 {
            return None;
        }
        let initial = match kind {
            0..=2 => kind,
            _ if peak < 3 => 0,
            _ => 2,
        };
        let mut t = Self::seed(initial, peak, 1, names, mode)?;
        for s in (high..peak).rev() {
            t.shrink(kind, s)?;
        }
        t.p.select(&mut t.d, None)?;
        Some(t)
    }

    fn shrink(&mut self, kind: u8, s: usize) -> Option<()> {
        if s != self.d.order.len().checked_sub(1)? {
            return None;
        }
        self.retire(s)?;
        if (kind, s) == (3, 2) || (kind, s) == (4, 1) {
            self.p = Policy::Walk;
        }
        Some(())
    }

    pub fn event(
        &mut self,
        names: &[String],
        kind: u8,
        op: u32,
        s: usize,
        arg: u32,
    ) -> Option<Heads> {
        match (op, arg) {
            (0..=8, _) => return self.step(names, op, s, arg),
            (10, 0) => self.shrink(kind, s)?,
            (11, 0) if s == self.d.order.len() && s < self.d.states.len() => {
                self.restore(names.get(s)?, s)?;
                if kind >= 3 && s == 2 && matches!(self.p, Policy::Walk) {
                    self.p = Policy::new(2, &self.d)?;
                }
            }
            _ => return None,
        }
        self.p.select(&mut self.d, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mode(t: &Table) -> u8 {
        match &t.p {
            Policy::Walk => 0,
            Policy::Saved { .. } => 1,
            Policy::Indexed(_) => 2,
        }
    }

    #[test]
    fn dropping_and_rebuilding() {
        let names = ["default", "A", "B", "C", "D"].map(String::from);
        for kind in 0..=4 {
            let mut t = Table::start(kind, 5, 3, &names, 3).unwrap();
            let top = kind.min(2);
            let low = if kind >= 3 { 0 } else { kind };
            let mid = if kind == 3 { 0 } else { top };
            assert_eq!(mode(&t), top);
            for _ in 0..64 {
                for (op, s, expected) in [
                    (10, 2, mid),
                    (11, 2, top),
                    (10, 2, mid),
                    (10, 1, low),
                    (11, 1, low),
                    (11, 2, top),
                ] {
                    let h = t.event(&names, kind, op, s, 0).unwrap();
                    assert_eq!(mode(&t), expected);
                    assert_eq!(h, [Some((1, 2, 0)), Some((0, 0, 0)), None]);
                }
                let h = t.event(&names, kind, 1, 2, 0).unwrap();
                assert_eq!(h[0], Some((0, 6, 2)));
            }
            let saved = t.finish(&names);
            assert!(saved.is_some());
            for (op, s, arg) in [
                (10, 0, 0),
                (10, 1, 0),
                (10, 2, 1),
                (11, 4, 0),
                (11, 2, 0),
                (11, 3, 1),
                (9, 2, 0),
                (12, 2, 0),
            ] {
                assert!(t.event(&names, kind, op, s, arg).is_none());
                assert_eq!(t.finish(&names), saved);
            }
        }
        for kind in 3..=4 {
            assert_eq!(mode(&Table::start(kind, 2, 2, &names, 3).unwrap()), 0);
            assert_eq!(mode(&Table::start(kind, 5, 1, &names, 3).unwrap()), 0);
        }
        for (k, n, l) in [(0, 2, 0), (3, 3, 4), (5, 5, 3)] {
            assert!(Table::start(k, n, l, &names, 1).is_none());
        }
    }
}
