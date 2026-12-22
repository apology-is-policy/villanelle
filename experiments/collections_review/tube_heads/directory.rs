//! Same parallel label and state vectors as the Villanelle head study.
use std::collections::BTreeMap;

#[path = "board.rs"]
pub mod board;
use board::{before, Head, Heads, Queue};

type Entry = (i64, u64, usize);

#[derive(Default)]
pub enum Suspension {
    #[default]
    Active,
    Paused {
        duration: i64,
        until: i64,
    },
}

#[derive(Default)]
pub struct Tube {
    number: usize,
    pub ready: Vec<Entry>,
    pub delayed: Vec<Entry>,
    pub urgent: usize,
    service: Suspension,
    pauses: u64,
    buried: (usize, usize, usize),
    pub recovered: usize,
    pub total_jobs: u64,
    pub total_deletes: u64,
    pub users: u32,
    pub watchers: u32,
    pub waiting: u32,
    pub copies: u32,
}

impl Tube {
    fn new(number: usize) -> Self {
        Self {
            number,
            buried: (number, usize::MAX, 0),
            ..Self::default()
        }
    }

    fn put(queue: &mut Vec<Entry>, number: usize, delayed: bool, rank: i64) {
        let id = number * 2 + usize::from(delayed);
        let entry = (rank, id as u64, id);
        if queue.is_empty() {
            queue.push(entry);
        } else {
            queue[0] = entry;
        }
    }

    fn seed(&mut self, mode: u32) {
        let n = self.number;
        if matches!(mode, 1 | 3 | 4 | 5) {
            Self::put(&mut self.ready, n, false, n as i64);
            self.watchers = 1;
            self.waiting = u32::from(mode != 5);
        }
        if matches!(mode, 2..=4) {
            Self::put(&mut self.delayed, n, true, n as i64 / 2);
        }
        if mode == 4 {
            self.service = Suspension::Paused {
                duration: 1,
                until: n as i64,
            };
        }
    }

    fn change(&mut self, op: u32, arg: u32) -> Option<()> {
        match op {
            1 => {
                Self::put(&mut self.ready, self.number, false, arg as i64);
                self.watchers = 1;
                self.waiting = 1;
            }
            2 => {
                self.ready.pop();
            }
            3 => Self::put(&mut self.delayed, self.number, true, arg as i64),
            4 => {
                self.delayed.pop();
            }
            5 => {
                self.service = Suspension::Paused {
                    duration: 1,
                    until: arg as i64,
                }
            }
            6 if arg <= 1 => {
                self.watchers = 1;
                self.waiting = arg;
            }
            7 => self.service = Suspension::Active,
            _ => return None,
        }
        Some(())
    }

    fn pause(&self) -> Option<i64> {
        match self.service {
            Suspension::Active => None,
            Suspension::Paused { until, .. } => Some(until),
        }
    }
    fn resume(&mut self, now: i64) -> bool {
        if self.pause().is_some_and(|p| p <= now) {
            self.service = Suspension::Active;
            return true;
        }
        false
    }
    fn heads(&self, slot: usize, at: usize) -> Option<Heads> {
        if self.waiting > self.watchers {
            return None;
        }
        let ready = if self.waiting > 0 && self.pause().is_none() {
            self.ready.first().map(|&(rank, id, _)| (rank, id, slot))
        } else {
            None
        };
        let delay = self.delayed.first().map(|e| (e.0, at as u64, slot));
        let pause = self.pause().map(|p| (p, at as u64, slot));
        Some([ready, delay, pause])
    }
}

struct Label {
    name: String,
    at: usize,
}

#[derive(Default)]
struct Directory {
    keys: Vec<Label>,
    states: Vec<Tube>,
    order: Vec<usize>,
    free: Vec<usize>,
    index: BTreeMap<String, usize>,
}

impl Directory {
    fn shape(&self) -> Option<()> {
        let n = self.keys.len();
        let k = self.order.len();
        if self.states.len() != n
            || k == 0
            || k > n
            || self.free.len() != n - k
            || self.order[0] != 0
            || self.keys[0].at != 0
            || if self.index.is_empty() {
                k >= 160
            } else {
                self.index.len() != k
            }
        {
            return None;
        }
        Some(())
    }
    fn check(&self, s: usize) -> Option<usize> {
        let key = self.keys.get(s)?;
        let t = self.states.get(s)?;
        if self.order.get(key.at) != Some(&s)
            || t.number != s + 1
            || t.buried.0 != t.number
            || key.name.is_empty()
            || s == 0 && key.name != "default"
        {
            return None;
        }
        Some(key.at)
    }
    fn find(&self, name: &str) -> Option<usize> {
        if self.index.is_empty() {
            self.order
                .iter()
                .copied()
                .find(|&s| self.keys[s].name == name)
        } else if self.keys[0].name == name {
            Some(0)
        } else {
            self.index.get(name).copied()
        }
    }

    fn add(&mut self, name: &str) -> Option<usize> {
        if name.is_empty()
            || name.len() > 200
            || name.starts_with('-')
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"$()+-./;_".contains(&c))
            || self.find(name).is_some()
        {
            return None;
        }
        let at = self.order.len();
        let slot = self.free.pop().unwrap_or(at);
        let key = Label {
            name: name.to_owned(),
            at,
        };
        let t = Tube::new(slot + 1);
        if slot == self.keys.len() {
            self.keys.push(key);
            self.states.push(t);
        } else {
            self.keys[slot] = key;
            self.states[slot] = t;
        }
        self.order.push(slot);
        if !self.index.is_empty() {
            self.index.insert(name.to_owned(), slot);
        } else if self.order.len() == 160 {
            for &s in &self.order {
                self.index.insert(self.keys[s].name.clone(), s);
            }
        }
        Some(slot)
    }

    fn remove(&mut self, s: usize) -> Option<Option<usize>> {
        if s == 0 {
            return None;
        }
        self.shape()?;
        let i = self.check(s)?;
        if !self.index.is_empty() {
            self.index.remove(&self.keys[s].name)?;
        }
        self.order.swap_remove(i);
        let moved = self.order.get(i).copied();
        if let Some(last) = moved {
            self.keys[last].at = i;
        }
        self.states[s] = Tube::new(0);
        self.keys[s] = Label {
            name: String::new(),
            at: usize::MAX,
        };
        self.free.push(s);
        Some(moved)
    }
    fn scan(&mut self, now: Option<i64>) -> Option<Heads> {
        self.shape()?;
        let mut best = [None; 3];
        for (i, &s) in self.order.iter().enumerate() {
            if self.check(s)? != i {
                return None;
            }
            let t = &mut self.states[s];
            if let Some(time) = now {
                t.resume(time);
            }
            for (winner, candidate) in best.iter_mut().zip(t.heads(s, i)?) {
                if let Some(next) = candidate {
                    if winner.is_none_or(|old| before(next, old)) {
                        *winner = Some(next);
                    }
                }
            }
        }
        Some(best)
    }
}

enum Policy {
    Walk,
    Saved { best: Heads, dirty: bool },
    Indexed([Queue; 3]),
}

impl Policy {
    fn new(kind: u8, d: &Directory) -> Option<Self> {
        match kind {
            0 => Some(Self::Walk),
            1 => Some(Self::Saved {
                best: [None; 3],
                dirty: true,
            }),
            2 => {
                d.shape()?;
                let mut heaps: [Queue; 3] = Default::default();
                for q in &mut heaps {
                    q.grow(d.states.len())?;
                }
                let mut policy = Self::Indexed(heaps);
                for (i, &s) in d.order.iter().enumerate() {
                    if d.keys[s].at != i {
                        return None;
                    }
                    policy.changed(d, s)?;
                }
                Some(policy)
            }
            _ => None,
        }
    }

    fn keep(old: Option<Head>, next: Option<Head>, s: usize) -> Option<Option<Head>> {
        let Some(v) = old else { return Some(next) };
        if v.2 == s {
            if before(v, next?) {
                return None;
            }
            return Some(next);
        }
        Some(if next.is_some_and(|x| before(x, v)) {
            next
        } else {
            old
        })
    }

    fn changed(&mut self, d: &Directory, s: usize) -> Option<()> {
        if s >= d.keys.len() || s >= d.states.len() {
            return None;
        }
        if matches!(self, Self::Walk | Self::Saved { dirty: true, .. }) {
            return Some(());
        }
        let t = &d.states[s];
        let value = if d.keys[s].at == usize::MAX {
            if s == 0 || !d.keys[s].name.is_empty() || t.number != 0 {
                return None;
            }
            [None; 3]
        } else {
            t.heads(s, d.check(s)?)?
        };
        match self {
            Self::Walk => unreachable!(),
            Self::Saved { best, dirty } => {
                let mut result = *best;
                for (prior, new) in result.iter_mut().zip(value) {
                    let Some(v) = Self::keep(*prior, new, s) else {
                        *dirty = true;
                        return Some(());
                    };
                    *prior = v;
                }
                *best = result;
            }
            Self::Indexed(heaps) => {
                for (q, v) in heaps.iter_mut().zip(value) {
                    q.set(s, v)?;
                }
            }
        }
        Some(())
    }

    fn select(&mut self, d: &mut Directory, now: Option<i64>) -> Option<Heads> {
        match self {
            Self::Walk => return d.scan(now),
            Self::Saved { best, dirty } => {
                if *dirty || now.zip(best[2]).is_some_and(|(t, p)| p.0 <= t) {
                    *dirty = true;
                    *best = d.scan(now)?;
                    *dirty = false;
                }
                return Some(*best);
            }
            Self::Indexed(_) => {}
        }
        if let Some(time) = now {
            while let Self::Indexed(q) = self {
                let Some((until, _, s)) = q[2].least()? else {
                    break;
                };
                if until > time {
                    break;
                }
                d.check(s)?;
                if !d.states[s].resume(time) {
                    return None;
                }
                let count = q[2].count();
                self.changed(d, s)?;
                if let Self::Indexed(next) = self {
                    if next[2].count() >= count {
                        return None;
                    }
                }
            }
        }
        let Self::Indexed(q) = self else {
            unreachable!()
        };
        Some([q[0].least()?, q[1].least()?, q[2].least()?])
    }
}

pub struct Table {
    d: Directory,
    p: Policy,
}
impl Table {
    pub fn seed(kind: u8, n: usize, stride: usize, names: &[String], mode: u32) -> Option<Self> {
        if n == 0
            || n > 65536
            || stride == 0
            || n > names.len()
            || mode > 5
            || names[0] != "default"
        {
            return None;
        }
        let mut d = Directory {
            states: vec![Tube::new(1)],
            keys: vec![Label {
                name: "default".into(),
                at: 0,
            }],
            order: vec![0],
            ..Directory::default()
        };
        for (i, name) in names[..n].iter().enumerate() {
            if i > 0 && d.add(name)? != i {
                return None;
            }
            d.states[i].seed(mode);
        }
        let p = Policy::new(kind, &d)?;
        let mut t = Self { d, p };
        t.p.select(&mut t.d, None)?;
        for s in 1..n {
            if s % stride != 0 {
                t.retire(s)?;
            }
        }
        t.p.select(&mut t.d, None)?;
        Some(t)
    }
    #[cfg(population)]
    pub(super) fn reduce(&mut self, peak: usize, high: usize) -> Option<Heads> {
        if self.d.order.len() != peak || high == 0 || high > peak {
            return None;
        }
        for slot in (high..peak).rev() {
            self.retire(slot)?;
        }
        self.p.select(&mut self.d, None)
    }

    fn retire(&mut self, s: usize) -> Option<()> {
        if let Some(last) = self.d.remove(s)? {
            self.p.changed(&self.d, last)?;
        }
        self.p.changed(&self.d, s)
    }
    fn restore(&mut self, name: &str, s: usize) -> Option<()> {
        if self.d.add(name)? != s {
            return None;
        }
        if let Policy::Indexed(q) = &mut self.p {
            for heap in q {
                heap.grow(self.d.states.len())?;
            }
        }
        self.p.changed(&self.d, s)
    }

    pub fn step(&mut self, names: &[String], op: u32, s: usize, arg: u32) -> Option<Heads> {
        match op {
            0 | 8 => {}
            9 => {
                let name = names.get(s)?;
                self.retire(s)?;
                self.restore(name, s)?;
            }
            _ => {
                self.d.check(s)?;
                self.d.states[s].change(op, arg)?;
                self.p.changed(&self.d, s)?;
            }
        }
        self.p.select(&mut self.d, (op == 8).then_some(arg as i64))
    }
    pub fn finish(&self, names: &[String]) -> Option<u64> {
        self.d.shape()?;
        let mut hash = 0u64;
        for (i, &s) in self.d.order.iter().enumerate() {
            if self.d.check(s)? != i || self.d.keys[s].name != *names.get(s)? {
                return None;
            }
            let t = &self.d.states[s];
            // Synthetic head changes leave the command counter at zero.
            if t.pauses != 0 {
                return None;
            }
            for v in [
                t.number as u64,
                t.waiting as u64,
                t.ready.first().map_or(0, |h| h.0 as u64 + 1),
                t.delayed.first().map_or(0, |h| h.0 as u64 + 1),
                t.pause().map_or(0, |p| p as u64 + 1),
            ] {
                hash = hash.wrapping_mul(257).wrapping_add(v);
            }
        }
        Some(hash)
    }
}

#[cfg(swing)]
#[path = "swing.rs"]
pub mod swing;

#[cfg(test)]
mod tests {
    use super::*;
    fn names(n: usize) -> Vec<String> {
        (0..n)
            .map(|i| {
                if i == 0 {
                    "default".into()
                } else {
                    format!("t{i}")
                }
            })
            .collect()
    }
    #[test]
    fn moves_expiry_and_reuse() {
        let names = names(4);
        for kind in 0..3 {
            let mut t = Table::seed(kind, 4, 1, &names, 4).unwrap();
            let events = [
                (4, 0, 0),
                (3, 1, 9),
                (3, 2, 9),
                (3, 3, 9),
                (9, 1, 0),
                (3, 1, 9),
                (9, 3, 0),
                (3, 3, 9),
                (8, 0, 1),
                (8, 0, 2),
                (8, 0, 8),
            ];
            let expected = [
                (0, 5, 1),
                (0, 7, 1),
                (0, 9, 1),
                (0, 5, 1),
                (0, 9, 1),
                (0, 9, 1),
                (0, 5, 1),
                (0, 5, 1),
                (2, 5, 3),
                (2, 5, 3),
                (2, 5, 0),
            ];
            for ((op, s, a), want) in events.into_iter().zip(expected) {
                let [r, d, p] = t.step(&names, op, s, a).unwrap();
                assert_eq!(
                    (
                        r.map_or(0, |h| h.1),
                        d.map_or(0, |h| 2 * h.2 + 3),
                        p.map_or(0, |h| h.2 + 1)
                    ),
                    want
                );
            }
            assert_eq!(t.finish(&names), Some(9_120_760_544_523_675_184));
        }
    }

    #[test]
    fn retain_the_index_and_reject_invalid_updates() {
        let names = names(160);
        for kind in 0..3 {
            let mut t = Table::seed(kind, 160, 20, &names, 3).unwrap();
            assert_eq!(t.d.index.len(), 8);
            assert_eq!(t.d.free.len(), 152);
            for &slot in &t.d.order {
                assert_eq!(t.d.find(&names[slot]), Some(slot));
            }
            let prior = t.finish(&names).unwrap();
            for (op, s, a) in [(1, 1, 5), (9, 1, 0), (9, 0, 0), (6, 20, 2), (10, 0, 1)] {
                assert!(t.step(&names, op, s, a).is_none());
                assert_eq!(t.finish(&names), Some(prior));
            }
            assert!(t.step(&names, 9, 20, 0).is_some());
            assert_eq!(t.d.index.len(), 8);
            assert_eq!(t.d.find(&names[20]), Some(20));
            assert_ne!(t.finish(&names), Some(prior));
            assert!(Table::seed(kind, 159, 1, &names, 0)
                .unwrap()
                .d
                .index
                .is_empty());
            assert!(Table::seed(kind, 160, 0, &names, 2).is_none());
            assert!(Table::seed(kind, 160, 1, &names, 6).is_none());
        }
        assert!(Table::seed(3, 1, 1, &names, 1).is_none());
        let mut damaged = Table::seed(0, 1, 1, &names, 4).unwrap();
        damaged.d.states[0].pauses = 1;
        assert_eq!(damaged.finish(&names), None);
    }

    #[test]
    fn retiring_a_winner_without_immediate_reuse() {
        let names = names(8);
        for kind in 0..3 {
            let mut t = Table::seed(kind, 8, 1, &names, 3).unwrap();
            let top = t.step(&names, 1, 1, 0).unwrap();
            assert_eq!(top[0], Some((0, 4, 1)));
            t.retire(1).unwrap();
            let after = t.step(&names, 0, 0, 0).unwrap();
            assert_eq!(after[0], Some((1, 2, 0)));
            assert_eq!(t.d.free, vec![1]);
            assert_eq!(t.d.order, vec![0, 7, 2, 3, 4, 5, 6]);
        }
        let t = Table::seed(2, 8, 2, &names, 3).unwrap();
        let Policy::Indexed(q) = t.p else {
            panic!("expected three heaps")
        };
        assert_eq!(q.each_ref().map(Queue::count), [4, 4, 0]);
    }

    #[test]
    fn all_three_read_the_same_winners_on_each_change() {
        let n = 53;
        let names = names(n);
        for mode in 0..=5 {
            let mut tables = [0, 1, 2].map(|kind| Table::seed(kind, n, 1, &names, mode).unwrap());
            let mut state = 0x75b666678f1b3c23u64;
            for _ in 0..2048 {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let op = (state >> 32) as u32 % 10;
                let slot = (state >> 8) as usize % (n - 1) + usize::from(op == 9);
                let arg = (state >> 24) as u32 % if op == 6 { 2 } else { 64 };
                let [walk, saved, indexed] = tables
                    .each_mut()
                    .map(|t| t.step(&names, op, slot, arg).unwrap());
                assert_eq!(walk, saved);
                assert_eq!(walk, indexed);
            }
            let [a, b, c] = tables.each_ref().map(|t| t.finish(&names).unwrap());
            assert_eq!((a, a), (b, c));
        }
    }
}
