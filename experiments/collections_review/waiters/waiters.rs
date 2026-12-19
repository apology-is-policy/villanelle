#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

trait Positions: Default {
    fn insert(&mut self, slot: usize, at: usize) -> Option<()>;
    fn find(&self, slot: usize, line: &[usize]) -> Option<usize>;
    fn erase(&mut self, slot: usize, line: &[usize], at: usize) -> Option<()>;
}

impl Positions for () {
    fn insert(&mut self, _: usize, _: usize) -> Option<()> {
        Some(())
    }
    fn find(&self, slot: usize, line: &[usize]) -> Option<usize> {
        line.iter().position(|&s| s == slot)
    }
    fn erase(&mut self, _: usize, _: &[usize], _: usize) -> Option<()> {
        Some(())
    }
}

impl Positions for Vec<usize> {
    fn insert(&mut self, slot: usize, at: usize) -> Option<()> {
        while self.len() <= slot {
            self.push(usize::MAX);
        }
        self[slot] = at;
        Some(())
    }
    fn find(&self, slot: usize, _: &[usize]) -> Option<usize> {
        self.get(slot).copied().filter(|&i| i != usize::MAX)
    }
    fn erase(&mut self, slot: usize, line: &[usize], at: usize) -> Option<()> {
        *self.get_mut(slot)? = usize::MAX;
        if let Some(&moved) = line.get(at) {
            *self.get_mut(moved)? = at;
        }
        Some(())
    }
}

impl Positions for BTreeMap<usize, usize> {
    fn insert(&mut self, slot: usize, at: usize) -> Option<()> {
        self.insert(slot, at).is_none().then_some(())
    }
    fn find(&self, slot: usize, _: &[usize]) -> Option<usize> {
        self.get(&slot).copied()
    }
    fn erase(&mut self, slot: usize, line: &[usize], at: usize) -> Option<()> {
        self.remove(&slot)?;
        if let Some(&moved) = line.get(at) {
            *self.get_mut(&moved)? = at;
        }
        Some(())
    }
}

fn play<P: Positions>(words: &[u32], limit: usize) -> Option<u64> {
    let mut line = Vec::new();
    let mut index = P::default();
    let mut cursor = 0;
    let mut total = 0_u64;
    for &word in words {
        total = total.wrapping_mul(257);
        let at = if word == 0 {
            if line.is_empty() {
                continue;
            }
            let at = cursor % line.len();
            cursor = at + 1;
            at
        } else {
            let slot = (word as usize - 1) / 2;
            if slot >= limit {
                return None;
            }
            if word & 1 == 1 {
                index.insert(slot, line.len())?;
                line.push(slot);
                continue;
            }
            let Some(at) = index.find(slot, &line) else {
                continue;
            };
            at
        };
        if at >= line.len() {
            return None;
        }
        let slot = line.swap_remove(at);
        index.erase(slot, &line, at)?;
        total = total.wrapping_add(slot as u64 + 1);
    }
    total = total.wrapping_mul(257).wrapping_add(cursor as u64);
    for slot in line {
        total = total.wrapping_mul(257).wrapping_add(slot as u64 + 1);
    }
    Some(total)
}

type Call = fn(&[u32], usize) -> Option<u64>;

fn layout(name: &str) -> Call {
    match name {
        "scan" => play::<()>,
        "direct" => play::<Vec<usize>>,
        "ordered" => play::<BTreeMap<usize, usize>>,
        _ => panic!("unknown layout"),
    }
}

#[cfg(allocation_counts)]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    allocations::measure_requests(f)
}

#[cfg(not(allocation_counts))]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 4);
    let call = layout(&args[0]);
    let limit: usize = args[1].parse().unwrap();
    let bytes = std::fs::read(&args[2]).unwrap();
    assert_eq!(bytes.len() % 4, 0);
    let words: Vec<_> = bytes
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .collect();
    let repetitions: usize = args[3].parse().unwrap();
    assert!(repetitions > 0);
    let run = || black_box(call)(black_box(&words), black_box(limit)).expect("invalid event");
    let (first, calls, peak, requested) = counted(run);
    #[cfg(allocation_counts)]
    {
        let repeated = allocations::measure(run);
        assert_eq!(repeated, (first, calls, peak), "allocation counts changed");
    }
    let mut total = 0_u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        total = total.wrapping_add(run());
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{requested},0,{first},{total}");
}

#[test]
fn the_same_cases_apply_to_the_baselines() {
    let mut counts = BTreeMap::new();
    for line in include_str!("waiters.rails").lines() {
        let Some(test) = line.strip_prefix("//! run ") else {
            continue;
        };
        let (name, rest) = test.split_once("([").unwrap();
        let (input, rest) = rest.split_once("], ").unwrap();
        let (limit, outcome) = rest.split_once(") => done ").unwrap();
        let words: Vec<u32> = input
            .split(", ")
            .filter(|s| !s.is_empty())
            .map(|w| w.parse().unwrap())
            .collect();
        let expected = if outcome == "invalid {}" {
            None
        } else {
            Some(
                outcome
                    .strip_prefix("done {")
                    .unwrap()
                    .strip_suffix('}')
                    .unwrap()
                    .parse()
                    .unwrap(),
            )
        };
        assert_eq!(
            layout(name)(&words, limit.parse().unwrap()),
            expected,
            "{line}"
        );
        *counts.entry(name).or_insert(0) += 1;
    }
    assert_eq!(
        counts,
        BTreeMap::from([("scan", 35), ("direct", 35), ("ordered", 35)])
    );
}
