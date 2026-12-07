// Representations of the built-in ordered map `k ⇀ v`, measured on the
// operations of the core (insert, get, remove, pop_first, entry_at) and an
// ordered scan, at several sizes, with u32 keys and with string keys.
//
// flat   a sorted array of entries searched by bisection, whose pop_first
//        leaves the rest of its buffer (a start offset), as the v2 crate's map
// btree  Rust's BTreeMap (B = 6: 5 to 11 keys a node); it has no rank, so
//        entry_at walks the entries in order (an order-statistic B-tree would
//        keep a count in each node and find a position in O(log n))
//
// ns_per_entry is per operation: per key inserted, looked up, removed or
// popped, per entry scanned, per position read.
// Usage: maps [TRIALS]   prints CSV on stdout
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static CALLS: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static ALLOCATOR: Counting = Counting;
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            CALLS.fetch_add(1, Relaxed);
            let live = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(live, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }
}

trait Key: Ord + Clone + Default {
    fn weight(&self) -> u64;
}
impl Key for u32 {
    fn weight(&self) -> u64 {
        u64::from(*self)
    }
}
impl Key for String {
    fn weight(&self) -> u64 {
        self.len() as u64
    }
}

trait Map<K: Key>: Default {
    fn insert(&mut self, k: K, v: u32) -> Option<u32>;
    fn get(&self, k: &K) -> Option<u32>;
    fn remove(&mut self, k: &K) -> Option<u32>;
    fn pop_first(&mut self) -> Option<(K, u32)>;
    fn entry_at(&self, i: usize) -> Option<(&K, u32)>;
    fn scan(&self) -> u64;
    fn len(&self) -> usize;
}

#[derive(Default)]
struct Flat<K> {
    entries: Vec<(K, u32)>,
    start: usize,
}
impl<K: Key> Flat<K> {
    fn live(&self) -> &[(K, u32)] {
        &self.entries[self.start..]
    }
    fn compact(&mut self) {
        if self.start > 0 {
            self.entries.drain(..self.start);
            self.start = 0;
        }
    }
}
impl<K: Key> Map<K> for Flat<K> {
    fn insert(&mut self, k: K, v: u32) -> Option<u32> {
        match self.live().binary_search_by(|e| e.0.cmp(&k)) {
            Ok(i) => Some(std::mem::replace(&mut self.entries[self.start + i].1, v)),
            Err(i) => {
                self.compact();
                self.entries.insert(i, (k, v));
                None
            }
        }
    }
    fn get(&self, k: &K) -> Option<u32> {
        let live = self.live();
        live.binary_search_by(|e| e.0.cmp(k)).ok().map(|i| live[i].1)
    }
    fn remove(&mut self, k: &K) -> Option<u32> {
        let i = self.live().binary_search_by(|e| e.0.cmp(k)).ok()?;
        if i == 0 {
            return self.pop_first().map(|e| e.1);
        }
        Some(self.entries.remove(self.start + i).1)
    }
    fn pop_first(&mut self) -> Option<(K, u32)> {
        if self.start == self.entries.len() {
            return None;
        }
        let e = &mut self.entries[self.start];
        self.start += 1;
        Some((std::mem::take(&mut e.0), e.1))
    }
    fn entry_at(&self, i: usize) -> Option<(&K, u32)> {
        self.live().get(i).map(|e| (&e.0, e.1))
    }
    fn scan(&self) -> u64 {
        self.live().iter().fold(0, |s, e| s.wrapping_add(u64::from(e.1) + e.0.weight()))
    }
    fn len(&self) -> usize {
        self.entries.len() - self.start
    }
}

#[derive(Default)]
struct Tree<K>(BTreeMap<K, u32>);
impl<K: Key> Map<K> for Tree<K> {
    fn insert(&mut self, k: K, v: u32) -> Option<u32> {
        self.0.insert(k, v)
    }
    fn get(&self, k: &K) -> Option<u32> {
        self.0.get(k).copied()
    }
    fn remove(&mut self, k: &K) -> Option<u32> {
        self.0.remove(k)
    }
    fn pop_first(&mut self) -> Option<(K, u32)> {
        self.0.pop_first()
    }
    fn entry_at(&self, i: usize) -> Option<(&K, u32)> {
        self.0.iter().nth(i).map(|(k, v)| (k, *v))
    }
    fn scan(&self) -> u64 {
        self.0.iter().fold(0, |s, (k, v)| s.wrapping_add(u64::from(*v) + k.weight()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}
fn shuffle<T>(v: &mut [T], rng: &mut Lcg) {
    for i in (1..v.len()).rev() {
        v.swap(i, rng.below(i + 1));
    }
}

trait MakeKey: Key {
    // A key for each i, distinct for distinct i.
    fn of_rank(i: usize) -> Self;
}
impl MakeKey for u32 {
    fn of_rank(i: usize) -> Self {
        (i as u32).wrapping_mul(2_654_435_761)
    }
}
impl MakeKey for String {
    fn of_rank(i: usize) -> Self {
        format!("tenant-{:02}/service-{:03}/key-{:07}", i % 32, (i / 32) % 1000, i)
    }
}

const OPS: [&str; 8] =
    ["insert_random", "insert_ascending", "get", "scan", "pop_first", "remove_random", "entry_at", "churn"];

struct Workload<K> {
    present: Vec<K>, // the keys in the map, in random order
    sorted: Vec<K>,  // the same keys in order
    probes: Vec<K>,  // as many lookups, half of them missing
    positions: Vec<usize>,
    fresh: Vec<K>, // keys not in the map, for churn
}

fn workload<K: MakeKey>(n: usize, seed: u64) -> Workload<K> {
    let mut rng = Lcg(seed);
    let mut all: Vec<K> = (0..4 * n).map(K::of_rank).collect();
    all.sort();
    all.dedup();
    shuffle(&mut all, &mut rng);
    let present: Vec<K> = all[..n].to_vec();
    let absent: Vec<K> = all[n..2 * n].to_vec();
    let fresh: Vec<K> = all[2 * n..3 * n].to_vec();
    let mut sorted = present.clone();
    sorted.sort();
    let mut probes: Vec<K> = (0..n)
        .map(|i| if i % 2 == 0 { present[rng.below(n)].clone() } else { absent[rng.below(n)].clone() })
        .collect();
    shuffle(&mut probes, &mut rng);
    // entry_at walks a B-tree from its start, so its probes are capped
    let positions = (0..n.min(1024)).map(|_| rng.below(n)).collect();
    Workload { present, sorted, probes, positions, fresh }
}

fn build<K: Key, M: Map<K>>(keys: &[K]) -> M {
    let mut m = M::default();
    for (i, k) in keys.iter().enumerate() {
        m.insert(k.clone(), i as u32);
    }
    m
}

// One timed run of an operation over `copies` maps; returns ns per entry and a check value.
fn run<K: Key, M: Map<K>>(op: usize, w: &Workload<K>, copies: usize) -> (f64, u64) {
    let n = w.present.len();
    let mut check = 0u64;
    let elapsed;
    match op {
        0 | 1 => {
            let source = if op == 0 { &w.present } else { &w.sorted };
            let mut keys: Vec<Vec<K>> = (0..copies).map(|_| source.clone()).collect();
            let mut maps: Vec<M> = Vec::with_capacity(copies);
            let start = Instant::now();
            for ks in keys.iter_mut() {
                let mut m = M::default();
                for (i, k) in std::mem::take(ks).into_iter().enumerate() {
                    m.insert(k, i as u32);
                }
                maps.push(black_box(m));
            }
            elapsed = start.elapsed();
            check = maps.iter().map(|m| m.len() as u64).sum();
        }
        2 | 3 | 6 => {
            let m: M = build(&w.present);
            let rounds = copies;
            let start = Instant::now();
            for _ in 0..rounds {
                let m = black_box(&m);
                match op {
                    2 => {
                        for k in &w.probes {
                            check = check.wrapping_add(m.get(k).map_or(1, u64::from));
                        }
                    }
                    3 => check = check.wrapping_add(m.scan()),
                    _ => {
                        for &i in &w.positions {
                            check = check.wrapping_add(m.entry_at(i).map_or(0, |e| u64::from(e.1)));
                        }
                    }
                }
            }
            elapsed = start.elapsed();
        }
        4 | 5 => {
            let mut maps: Vec<M> = (0..copies).map(|_| build(&w.present)).collect();
            let start = Instant::now();
            for m in maps.iter_mut() {
                let m = black_box(m);
                if op == 4 {
                    while let Some((k, v)) = m.pop_first() {
                        check = check.wrapping_add(u64::from(v) + k.weight());
                    }
                } else {
                    for k in &w.present {
                        check = check.wrapping_add(m.remove(k).map_or(0, u64::from));
                    }
                }
            }
            elapsed = start.elapsed();
        }
        _ => {
            // churn: insert a fresh key, remove an old one, n times; size stays n
            let mut maps: Vec<M> = (0..copies).map(|_| build(&w.present)).collect();
            let mut fresh: Vec<Vec<K>> = (0..copies).map(|_| w.fresh.clone()).collect();
            let start = Instant::now();
            for (m, f) in maps.iter_mut().zip(fresh.iter_mut()) {
                let m = black_box(m);
                for (i, k) in std::mem::take(f).into_iter().enumerate() {
                    m.insert(k, i as u32);
                    check = check.wrapping_add(m.remove(&w.present[i]).map_or(0, u64::from));
                }
            }
            elapsed = start.elapsed();
        }
    }
    let per = if op == 6 { w.positions.len() } else { n };
    (elapsed.as_nanos() as f64 / (copies * per) as f64, check)
}

fn bench<K: MakeKey>(key_name: &str, trials: usize) {
    for &n in &[8usize, 64, 512, 4096, 32768] {
        let w: Workload<K> = workload(n, 0xc0ffee ^ n as u64);
        let copies = (131_072 / n).max(4);
        // Memory: requested bytes live after a random build, per entry, and allocations.
        // Memory: requested bytes live after a random build (the keys' own
        // text included), per entry, and the allocations of the build.
        let mut memory = Vec::new();
        for rep in 0..2 {
            let live = LIVE.load(Relaxed);
            let keys = w.present.clone();
            let calls = CALLS.load(Relaxed);
            if rep == 0 {
                let m: Flat<K> = {
                    let mut m = Flat::default();
                    for (i, k) in keys.into_iter().enumerate() {
                        m.insert(k, i as u32);
                    }
                    m
                };
                memory.push((LIVE.load(Relaxed) - live, CALLS.load(Relaxed) - calls));
                drop(m);
            } else {
                let m: Tree<K> = {
                    let mut m = Tree::default();
                    for (i, k) in keys.into_iter().enumerate() {
                        m.insert(k, i as u32);
                    }
                    m
                };
                memory.push((LIVE.load(Relaxed) - live, CALLS.load(Relaxed) - calls));
                drop(m);
            }
        }
        for (op, name) in OPS.iter().enumerate() {
            let mut flat = Vec::new();
            let mut tree = Vec::new();
            let mut checks = (0, 0);
            for trial in 0..trials {
                let order = if trial % 2 == 0 { [0, 1] } else { [1, 0] };
                for which in order {
                    let (ns, c) = if which == 0 {
                        run::<K, Flat<K>>(op, &w, copies)
                    } else {
                        run::<K, Tree<K>>(op, &w, copies)
                    };
                    if which == 0 {
                        checks.0 = c;
                    } else {
                        checks.1 = c;
                    }
                    if trial > 0 {
                        if which == 0 { flat.push(ns) } else { tree.push(ns) }
                    }
                }
            }
            assert_eq!(checks.0, checks.1, "{name} {key_name} {n}: the two maps disagree");
            for (label, mut v, mem) in [("flat", flat, memory[0]), ("btree", tree, memory[1])] {
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                println!(
                    "{label},{key_name},{name},{n},{:.2},{:.1},{}",
                    v[v.len() / 2],
                    mem.0 as f64 / n as f64,
                    mem.1
                );
            }
        }
    }
}

fn main() {
    let trials: usize = std::env::args().nth(1).map(|t| t.parse().unwrap()).unwrap_or(9);
    println!("map,key,operation,n,ns_per_entry,bytes_per_entry,allocations_to_build");
    bench::<u32>("u32", trials);
    bench::<String>("string", trials);
}
