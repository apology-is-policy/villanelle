//! Same slots, order, name index and operations as churn.rails.
use std::{collections::BTreeMap, hint::black_box, time::Instant};

#[cfg(allocation_counts)]
pub mod allocations {
    include!("../../ordered_maps/src/allocations.rs");

    pub fn live() -> usize {
        LIVE.load(Relaxed)
    }
}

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

    fn pause(&mut self) -> u64 {
        self.service = Suspension::Paused {
            duration: 1_000_000_000,
            until: 1_000_000_000,
        };
        self.pauses = self.pauses.wrapping_add(1);
        self.pauses
    }
}

struct Label {
    name: String,
    at: usize,
}

enum Rows {
    Combined(Vec<(Label, Tube)>),
    Separate(Vec<Label>, Vec<Tube>),
    Indirect(Vec<Label>, Vec<Option<Box<Tube>>>),
}

impl Rows {
    fn label(&self, slot: usize) -> &Label {
        match self {
            Self::Combined(rows) => &rows[slot].0,
            Self::Separate(keys, _) | Self::Indirect(keys, _) => &keys[slot],
        }
    }

    fn move_to(&mut self, slot: usize, at: usize) {
        let key = match self {
            Self::Combined(rows) => &mut rows[slot].0,
            Self::Separate(keys, _) | Self::Indirect(keys, _) => &mut keys[slot],
        };
        key.at = at;
    }

    fn state(&mut self, slot: usize) -> Option<&mut Tube> {
        match self {
            Self::Combined(rows) => Some(&mut rows[slot].1),
            Self::Separate(_, states) => Some(&mut states[slot]),
            Self::Indirect(_, states) => states[slot].as_deref_mut(),
        }
    }

    fn store(&mut self, slot: usize, key: Label, new: bool) {
        let value = Tube::new(slot + 1);
        match self {
            Self::Combined(rows) => put(rows, slot, (key, value), new),
            Self::Separate(keys, states) => {
                put(keys, slot, key, new);
                put(states, slot, value, new);
            }
            Self::Indirect(keys, states) => {
                put(keys, slot, key, new);
                put(states, slot, Some(Box::new(value)), new);
            }
        }
    }

    fn clear(&mut self, slot: usize) {
        let empty = Label {
            name: String::new(),
            at: usize::MAX,
        };
        match self {
            Self::Combined(rows) => rows[slot] = (empty, Tube::new(0)),
            Self::Separate(keys, states) => {
                keys[slot] = empty;
                states[slot] = Tube::new(0);
            }
            Self::Indirect(keys, states) => {
                keys[slot] = empty;
                states[slot] = None;
            }
        }
    }
}

fn put<T>(v: &mut Vec<T>, slot: usize, value: T, new: bool) {
    if new {
        v.push(value);
    } else {
        v[slot] = value;
    }
}

struct Directory {
    rows: Rows,
    order: Vec<usize>,
    free: Vec<usize>,
    index: BTreeMap<String, usize>,
}

impl Directory {
    fn find(&self, name: &str) -> Option<usize> {
        if !self.index.is_empty() {
            let first = *self.order.first()?;
            if self.rows.label(first).name == name {
                return Some(first);
            }
            return self.index.get(name).copied();
        }
        let mut slots = self.order.iter().copied();
        match &self.rows {
            Rows::Combined(rows) => slots.find(|&s| rows[s].0.name == name),
            Rows::Separate(keys, _) | Rows::Indirect(keys, _) => {
                slots.find(|&s| keys[s].name == name)
            }
        }
    }

    fn add(&mut self, name: &str) -> Option<usize> {
        if name.is_empty() || self.find(name).is_some() {
            return None;
        }
        let at = self.order.len();
        let spare = self.free.pop();
        let slot = spare.unwrap_or(at);
        self.rows.store(
            slot,
            Label {
                name: name.to_owned(),
                at,
            },
            spare.is_none(),
        );
        self.order.push(slot);
        if !self.index.is_empty() {
            self.index.insert(name.to_owned(), slot);
        } else if self.order.len() == 160 {
            for &i in &self.order {
                self.index.insert(self.rows.label(i).name.clone(), i);
            }
        }
        Some(slot)
    }

    fn remove(&mut self, slot: usize) -> Option<()> {
        let key = self.rows.label(slot);
        let at = key.at;
        if *self.order.get(at)? != slot {
            return None;
        }
        if !self.index.is_empty() {
            self.index.remove(&key.name)?;
        }
        self.order.swap_remove(at);
        if let Some(&moved) = self.order.get(at) {
            self.rows.move_to(moved, at);
        }
        self.rows.clear(slot);
        self.free.push(slot);
        Some(())
    }
}

struct Input {
    layout: u8,
    n: usize,
    stride: usize,
    names: Vec<String>,
    words: Vec<u32>,
}

fn seed(input: &Input) -> Option<Directory> {
    let rows = match input.layout {
        0 => Rows::Combined(Vec::new()),
        1 => Rows::Separate(Vec::new(), Vec::new()),
        2 => Rows::Indirect(Vec::new(), Vec::new()),
        _ => return None,
    };
    if input.n == 0 || input.stride == 0 {
        return None;
    }
    let mut d = Directory {
        rows,
        order: vec![],
        free: vec![],
        index: BTreeMap::new(),
    };
    for name in input.names.get(..input.n)? {
        d.add(name)?;
    }
    for i in 0..input.n {
        if i % input.stride != 0 {
            d.remove(i)?;
        }
    }
    Some(d)
}

fn work(d: &mut Directory, input: &Input) -> Option<u64> {
    let mut digest = 0u64;
    for &word in &input.words {
        let i = (word / 2) as usize;
        let change = word % 2 != 0;
        digest = digest.wrapping_mul(257);
        let Some(slot) = d.find(input.names.get(i)?) else {
            if change {
                return None;
            }
            continue;
        };
        let term = (slot as u64 + 1) * 65537;
        if change {
            let next = if i == slot {
                slot + input.n
            } else if i == slot + input.n {
                slot
            } else {
                return None;
            };
            d.remove(slot)?;
            if d.add(input.names.get(next)?)? != slot {
                return None;
            }
            digest = digest.wrapping_add(term);
        } else {
            let count = d.rows.state(slot)?.pause();
            digest = digest.wrapping_add(term).wrapping_add(count);
        }
    }
    Some(digest)
}

fn finish(d: &mut Directory, input: &Input) -> Option<u64> {
    let expected = if input.n >= 160 { d.order.len() } else { 0 };
    if d.order.len() + d.free.len() != input.n || d.index.len() != expected {
        return None;
    }
    let mut sum = 0u64;
    for (i, &slot) in d.order.iter().enumerate() {
        let key = d.rows.label(slot);
        if key.at != i || d.find(&key.name)? != slot {
            return None;
        }
        let mut id = slot;
        if key.name != input.names[id] {
            id += input.n;
            if &key.name != input.names.get(id)? {
                return None;
            }
        }
        let tube = d.rows.state(slot)?;
        if tube.number != slot + 1 || tube.buried.0 != tube.number {
            return None;
        }
        sum = sum
            .wrapping_mul(257)
            .wrapping_add((id as u64 + 1) * 65537)
            .wrapping_add(tube.pauses);
    }
    Some(sum)
}

#[derive(Default)]
struct Cost {
    nanos: u128,
    calls: usize,
    extra: usize,
    requested: usize,
    before: usize,
    after: usize,
}

#[cfg(allocation_counts)]
fn live() -> usize {
    allocations::live()
}

#[cfg(not(allocation_counts))]
fn live() -> usize {
    0
}

fn timed<T>(baseline: usize, f: impl FnOnce() -> T) -> (T, Cost) {
    let before = live() - baseline;
    let start = Instant::now();
    #[cfg(allocation_counts)]
    let (result, calls, extra, requested) = allocations::measure_requests(f);
    #[cfg(not(allocation_counts))]
    let (result, calls, extra, requested) = (f(), 0, 0, 0);
    let nanos = start.elapsed().as_nanos();
    (
        result,
        Cost {
            nanos,
            calls,
            extra,
            requested,
            before,
            after: live() - baseline,
        },
    )
}

fn one(input: &Input, full: bool) -> Option<((u64, u64), Cost)> {
    let baseline = live();
    let result = if full {
        let (pair, cost) = timed(baseline, || {
            let mut d = seed(input)?;
            Some((work(&mut d, input)?, finish(&mut d, input)?))
        });
        (pair?, cost)
    } else {
        let mut d = seed(input)?;
        let (value, cost) = timed(baseline, || work(&mut d, input));
        ((value?, finish(&mut d, input)?), cost)
    };
    assert_eq!(live(), baseline);
    Some(result)
}

fn read(layout: u8, path: &str) -> Input {
    fn word(bytes: &mut &[u8]) -> u32 {
        let (a, b) = bytes.split_at(4);
        *bytes = b;
        u32::from_le_bytes(a.try_into().unwrap())
    }
    let data = std::fs::read(path).unwrap();
    let mut bytes = &data[..];
    let n = word(&mut bytes) as usize;
    let stride = word(&mut bytes) as usize;
    let nn = word(&mut bytes);
    let nw = word(&mut bytes);
    assert!(nn <= 65536 && nw <= 65536);
    let names = (0..nn)
        .map(|_| {
            let len = word(&mut bytes) as usize;
            assert!(len <= 200);
            let (name, rest) = bytes.split_at(len);
            bytes = rest;
            std::str::from_utf8(name).unwrap().to_owned()
        })
        .collect();
    let words = (0..nw).map(|_| word(&mut bytes)).collect();
    assert!(bytes.is_empty());
    Input {
        layout,
        n,
        stride,
        names,
        words,
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let full = match args[2].as_str() {
        "full" => true,
        "work" => false,
        _ => std::process::exit(2),
    };
    let input = read(args[1].parse().unwrap(), &args[3]);
    let repetitions: u32 = args[4].parse().unwrap();
    assert!((1..=100000).contains(&repetitions));
    let mut cost = Cost::default();
    let (mut pair, mut a, mut b, mut ns) = ((0, 0), 0u64, 0u64, 0u128);
    for _ in 0..repetitions {
        let Some(result) = one(black_box(&input), full) else {
            eprintln!("invalid event");
            std::process::exit(1);
        };
        (pair, cost) = black_box(result);
        ns += cost.nanos;
        a = a.wrapping_add(pair.0);
        b = b.wrapping_add(pair.1);
    }
    println!(
        "{:.3},{},{},{},{},{},{a},{b},{},{}",
        ns as f64 / f64::from(repetitions),
        cost.calls,
        cost.extra,
        cost.requested,
        pair.0,
        pair.1,
        cost.before,
        cost.after
    );
}
