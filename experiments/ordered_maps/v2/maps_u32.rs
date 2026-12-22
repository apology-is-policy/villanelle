// The Rust baselines of the v2 comparison over u32 keys: the four workloads
// of maps_u32.rails over a sorted vector with binary search (`flat`, the
// representation of the language's map of up to one leaf), over `BTreeMap`
// (`btree`) and over the counted B+tree of tree.rs (`tree`, the representation
// of the language's map past one leaf), as maps.rs has them for string keys,
// each timed over REPETITIONS calls through a function pointer hidden by
// `black_box`, as driver.c times the compiled Villanelle kernel, with the
// same keys. The maps that `lookup` and `scan` read and those that `drain`
// consumes are built before the timer starts; those that `insert` builds
// are read and dropped after it.
// Usage: maps OPERATION MAP N REPETITIONS
#[cfg(allocation_counts)]
#[path = "../src/allocations.rs"]
mod allocations;
mod tree;
use std::{collections::BTreeMap, hint::black_box, time::Instant};
use tree::Tree;

trait OrderedMap: Default {
    fn insert(&mut self, key: u32, value: u32) -> Option<u32>;
    fn get(&self, key: u32) -> Option<u32>;
    fn entries(&self) -> impl Iterator<Item = (u32, u32)>;
    fn pop_first(&mut self) -> Option<(u32, u32)>;
}

#[derive(Default)]
struct Flat(Vec<(u32, u32)>);

impl OrderedMap for Flat {
    fn insert(&mut self, key: u32, value: u32) -> Option<u32> {
        match self.0.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(i) => Some(std::mem::replace(&mut self.0[i].1, value)),
            Err(i) => {
                self.0.insert(i, (key, value));
                None
            }
        }
    }
    fn get(&self, key: u32) -> Option<u32> {
        self.0
            .binary_search_by(|(k, _)| k.cmp(&key))
            .ok()
            .map(|i| self.0[i].1)
    }
    fn entries(&self) -> impl Iterator<Item = (u32, u32)> {
        self.0.iter().copied()
    }
    fn pop_first(&mut self) -> Option<(u32, u32)> {
        (!self.0.is_empty()).then(|| self.0.remove(0))
    }
}

impl OrderedMap for BTreeMap<u32, u32> {
    fn insert(&mut self, key: u32, value: u32) -> Option<u32> {
        self.insert(key, value)
    }
    fn get(&self, key: u32) -> Option<u32> {
        self.get(&key).copied()
    }
    fn entries(&self) -> impl Iterator<Item = (u32, u32)> {
        self.iter().map(|(k, v)| (*k, *v))
    }
    fn pop_first(&mut self) -> Option<(u32, u32)> {
        self.pop_first()
    }
}

// As the kernel's scan: by position, which the tree's finger serves.
impl OrderedMap for Tree<u32> {
    fn insert(&mut self, key: u32, value: u32) -> Option<u32> {
        self.insert(key, value)
    }
    fn get(&self, key: u32) -> Option<u32> {
        self.get(&key)
    }
    fn entries(&self) -> impl Iterator<Item = (u32, u32)> {
        (0..self.len()).map_while(|at| self.entry_at(at).copied())
    }
    fn pop_first(&mut self) -> Option<(u32, u32)> {
        self.pop_first()
    }
}

// What one call gives back: alternative, count, total, third field.
type Answer = (u64, u64, u64, u64);

fn insert_all<M: OrderedMap>(keys: &[u32]) -> Option<M> {
    let mut map = M::default();
    let mut value = 0u32;
    for key in keys {
        if value == u32::MAX {
            return None;
        }
        map.insert(*key, value);
        value += 1;
    }
    Some(map)
}

fn lookup_all<M: OrderedMap>(map: &M, probes: &[u32]) -> Answer {
    let (mut hits, mut total) = (0u64, 0u32);
    for probe in probes {
        if let Some(value) = map.get(*probe) {
            if total > u32::MAX - value {
                return (1, 0, 0, 0);
            }
            hits += 1;
            total += value;
        }
    }
    (0, hits, u64::from(total), 0)
}

fn scan<M: OrderedMap>(map: &M) -> Answer {
    let (mut count, mut total, mut sum) = (0u64, 0u32, 0u64);
    for (key, value) in map.entries() {
        if total > u32::MAX - value {
            return (1, 0, 0, 0);
        }
        count += 1;
        total += value;
        sum = sum.wrapping_add(u64::from(key));
    }
    (0, count, u64::from(total), sum)
}

fn drain<M: OrderedMap>(mut map: M) -> Answer {
    let (mut count, mut total) = (0u64, 0u32);
    while let Some((_, value)) = map.pop_first() {
        if total > u32::MAX - value {
            return (1, 0, 0, 0);
        }
        count += 1;
        total += value;
    }
    (0, count, u64::from(total), 0)
}

const PRIME: u64 = 1099511628211;

// As `map_digest` in driver_u32.c: FNV-1a over the four bytes of each key,
// least first, and then its value, in order.
fn map_digest<M: OrderedMap>(map: &M) -> Answer {
    let mut h = 14695981039346656037u64;
    let (mut count, mut total) = (0u64, 0u64);
    for (key, value) in map.entries() {
        for byte in key.to_le_bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(PRIME);
        }
        h = (h ^ u64::from(value)).wrapping_mul(PRIME);
        count += 1;
        total += u64::from(value);
    }
    (0, count, total, h)
}

// As `digest_of` in driver_u32.c.
fn digest_of(answer: &Answer) -> u64 {
    answer
        .0
        .wrapping_add(answer.1.wrapping_mul(PRIME))
        .wrapping_add(answer.2.wrapping_mul(31))
        .wrapping_add(answer.3)
}

const SPREAD: u32 = 2654435769;

// As `make_keys` in driver_u32.c.
fn keys(n: usize) -> Vec<u32> {
    let mut keys: Vec<u32> = (0..n).map(|i| (i as u32).wrapping_mul(SPREAD)).collect();
    let mut seed = 1729u32;
    for i in (1..n).rev() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        keys.swap(i, seed as usize % (i + 1));
    }
    keys
}

#[cfg(allocation_counts)]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    allocations::measure_requests(f)
}

#[cfg(not(allocation_counts))]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn run<M: OrderedMap>(operation: &str, n: usize, repetitions: usize) {
    let keys = keys(n);
    let probes: Vec<u32> = keys
        .iter()
        .enumerate()
        .map(|(i, &k)| if i % 2 == 0 { k } else { ((n + i) as u32).wrapping_mul(SPREAD) })
        .collect();
    let insert_fn: fn(&[u32]) -> Option<M> = insert_all::<M>;
    let lookup_fn: fn(&M, &[u32]) -> Answer = lookup_all::<M>;
    let scan_fn: fn(&M) -> Answer = scan::<M>;
    let drain_fn: fn(M) -> Answer = drain::<M>;
    let build = || insert_all::<M>(&keys).unwrap();

    let counted_map = build();
    let (counted_answer, calls, peak, bytes) = match operation {
        "insert" => {
            let (map, calls, peak, bytes) = counted(|| black_box(insert_fn)(black_box(&keys)));
            (map_digest(&map.unwrap()), calls, peak, bytes)
        }
        "lookup" => counted(|| black_box(lookup_fn)(black_box(&counted_map), black_box(&probes))),
        "scan" => counted(|| black_box(scan_fn)(black_box(&counted_map))),
        "drain" => counted(|| black_box(drain_fn)(black_box(counted_map))),
        _ => panic!("OPERATION is insert, lookup, scan or drain"),
    };

    let mut answers: Vec<Answer> = Vec::with_capacity(repetitions);
    let elapsed = match operation {
        "insert" => {
            let mut maps: Vec<Option<M>> = Vec::with_capacity(repetitions);
            let start = Instant::now();
            for _ in 0..repetitions {
                maps.push(black_box(insert_fn)(black_box(&keys)));
            }
            let elapsed = start.elapsed();
            answers.extend(maps.iter().map(|map| map_digest(map.as_ref().unwrap())));
            elapsed
        }
        "lookup" | "scan" => {
            let shared = build();
            let start = Instant::now();
            for _ in 0..repetitions {
                answers.push(if operation == "lookup" {
                    black_box(lookup_fn)(black_box(&shared), black_box(&probes))
                } else {
                    black_box(scan_fn)(black_box(&shared))
                });
            }
            start.elapsed()
        }
        _ => {
            let mut maps: Vec<M> = (0..repetitions).map(|_| build()).collect();
            let start = Instant::now();
            for map in maps.iter_mut() {
                let map = std::mem::take(map);
                answers.push(black_box(drain_fn)(map));
            }
            start.elapsed()
        }
    };
    let elapsed = elapsed.as_nanos() as f64 / repetitions as f64;
    let sum = answers
        .iter()
        .fold(0u64, |sum, answer| sum.wrapping_add(digest_of(answer)));
    let first = answers[0];
    assert_eq!(digest_of(&counted_answer), digest_of(&first));
    println!(
        "{elapsed:.3},{calls},{peak},{bytes},{},{},{},{},{sum}",
        first.0, first.1, first.2, first.3
    );
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let n: usize = args[2].parse().unwrap();
    let repetitions: usize = args[3].parse().unwrap();
    assert!(repetitions > 0);
    match args[1].as_str() {
        "flat" => run::<Flat>(&args[0], n, repetitions),
        "btree" => run::<BTreeMap<u32, u32>>(&args[0], n, repetitions),
        "tree" => run::<Tree<u32>>(&args[0], n, repetitions),
        _ => panic!("MAP is flat, btree or tree"),
    }
}
