// Representations of the built-in ordered map `k ⇀ v`, measured on the
// operations of the core (insert, get, remove, pop_first, entry_at) and an
// ordered scan, at several sizes, with u32 keys and with string keys.
//
// flat   a sorted array of entries searched by bisection, whose pop_first
//        leaves the rest of its buffer (a start offset), as the v2 crate's map
// btree  Rust's BTreeMap (B = 6: 5 to 11 keys a node); it has no rank, so
//        entry_at walks the entries in order
// bplus  a counted B+tree: leaves are sorted arrays of up to 64 entries,
//        inner nodes of up to 32 children keep separators and the count under
//        each child, so entry_at descends by counts; a map of one leaf is the
//        flat map's sorted array (the author's choice of 7 December 2026 to
//        measure it before the representation is chosen); its nodes are
//        searched by bisection
// bplus_linear  the same tree, its nodes searched from their start
// bplus_finger  bplus, with a finger: the leaf that entry_at reached last
//        (its entries and the position of its first), kept beside the root
//        and forgotten at every change, so that entry_at at the next
//        position does not descend again
//
// walk is entry_at at every position in order, the one ordered scan a
// Villanelle program can write: the core reads a map by position and has no
// iterator. BTreeMap is left out of it, since its entry_at walks the entries.
//
// ns_per_entry is per operation: per key inserted, looked up, removed or
// popped, per entry scanned, per position read.
// Usage: maps [TRIALS [OPERATION...]]   prints CSV on stdout; with operations
// named, only those are measured
use std::cell::Cell;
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


// A counted B+tree. Entries live in the leaves, sorted arrays of at most
// LEAF_MAX entries; an inner node holds the first key of each child but the
// first, and the number of entries under each child, so entry_at descends
// by counts. A map of one leaf is a sorted array, as the flat map is. A leaf
// or inner node that falls below a quarter of its maximum is merged with a
// neighbour, or shares entries with it where both would not fit in one.
const LEAF_MAX: usize = 64;
const LEAF_MIN: usize = LEAF_MAX / 4;
const INNER_MAX: usize = 32;
const INNER_MIN: usize = INNER_MAX / 4;

enum Node<K> {
    Leaf(Vec<(K, u32)>),
    Inner(Inner<K>),
}
struct Inner<K> {
    separators: Vec<K>,
    children: Vec<Node<K>>,
    counts: Vec<usize>,
}

// FINGER: whether entry_at keeps the leaf it reached last.
struct BPlus<K, S, const FINGER: bool = false> {
    root: Node<K>,
    len: usize,
    // The first entry of the leaf entry_at reached last, the position of that
    // entry and the leaf's length; length 0 for none. Every change resets it.
    finger: Cell<(*const (K, u32), usize, usize)>,
    search: std::marker::PhantomData<S>,
}
impl<K, S, const FINGER: bool> Default for BPlus<K, S, FINGER> {
    fn default() -> Self {
        BPlus {
            root: Node::Leaf(Vec::new()),
            len: 0,
            finger: Cell::new((std::ptr::null(), 0, 0)),
            search: std::marker::PhantomData,
        }
    }
}

type Split<K> = Option<(K, Node<K>, usize)>;

// How a node is searched: by bisection, or from its start, as BTreeMap does.
trait Search {
    // The child of an inner node under which k is.
    fn child<K: Ord>(separators: &[K], k: &K) -> usize;
    // Where k is in a leaf, or where it would go.
    fn leaf<K: Ord>(entries: &[(K, u32)], k: &K) -> Result<usize, usize>;
}
struct Bisect;
impl Search for Bisect {
    fn child<K: Ord>(separators: &[K], k: &K) -> usize {
        separators.partition_point(|s| s <= k)
    }
    fn leaf<K: Ord>(entries: &[(K, u32)], k: &K) -> Result<usize, usize> {
        entries.binary_search_by(|x| x.0.cmp(k))
    }
}
struct Linear;
impl Search for Linear {
    fn child<K: Ord>(separators: &[K], k: &K) -> usize {
        separators.iter().position(|s| s > k).unwrap_or(separators.len())
    }
    fn leaf<K: Ord>(entries: &[(K, u32)], k: &K) -> Result<usize, usize> {
        let i = entries.iter().position(|x| x.0 >= *k).unwrap_or(entries.len());
        if i < entries.len() && entries[i].0 == *k { Ok(i) } else { Err(i) }
    }
}

impl<K: Key> Node<K> {
    fn size(&self) -> usize {
        match self {
            Node::Leaf(e) => e.len(),
            Node::Inner(n) => n.children.len(),
        }
    }
    fn underfull(&self) -> bool {
        match self {
            Node::Leaf(e) => e.len() < LEAF_MIN,
            Node::Inner(n) => n.children.len() < INNER_MIN,
        }
    }
    fn insert<S: Search>(&mut self, k: K, v: u32) -> (Option<u32>, Split<K>) {
        match self {
            Node::Leaf(e) => match S::leaf(e, &k) {
                Ok(i) => (Some(std::mem::replace(&mut e[i].1, v)), None),
                Err(i) => {
                    e.insert(i, (k, v));
                    if e.len() <= LEAF_MAX {
                        return (None, None);
                    }
                    let mut right = Vec::with_capacity(LEAF_MAX + 1);
                    right.extend(e.drain(e.len() / 2..));
                    if e.capacity() > LEAF_MAX + 1 {
                        e.shrink_to(LEAF_MAX + 1);
                    }
                    let separator = right[0].0.clone();
                    let count = right.len();
                    (None, Some((separator, Node::Leaf(right), count)))
                }
            },
            Node::Inner(n) => {
                let i = S::child(&n.separators, &k);
                let (old, split) = n.children[i].insert::<S>(k, v);
                if old.is_none() {
                    n.counts[i] += 1;
                }
                let Some((separator, right, count)) = split else {
                    return (old, None);
                };
                n.counts[i] -= count;
                n.separators.insert(i, separator);
                n.children.insert(i + 1, right);
                n.counts.insert(i + 1, count);
                if n.children.len() <= INNER_MAX {
                    return (old, None);
                }
                let middle = n.children.len() / 2;
                let children = n.children.split_off(middle);
                let counts = n.counts.split_off(middle);
                let mut separators = n.separators.split_off(middle - 1);
                let up = separators.remove(0);
                let total = counts.iter().sum();
                (old, Some((up, Node::Inner(Inner { separators, children, counts }), total)))
            }
        }
    }
    // Removes the entry of key k, or the first entry where k is None, and
    // keeps every child at least a quarter full.
    fn remove_where<S: Search>(&mut self, k: Option<&K>) -> Option<(K, u32)> {
        match self {
            Node::Leaf(e) => match k {
                None => (!e.is_empty()).then(|| e.remove(0)),
                Some(k) => {
                    let i = S::leaf(e, k).ok()?;
                    Some(e.remove(i))
                }
            },
            Node::Inner(n) => {
                let i = k.map_or(0, |k| S::child(&n.separators, k));
                let removed = n.children[i].remove_where::<S>(k)?;
                n.counts[i] -= 1;
                if n.children[i].underfull() && n.children.len() > 1 {
                    n.rebalance(i);
                }
                Some(removed)
            }
        }
    }
    fn entry_at(&self, mut i: usize) -> Option<(&K, u32)> {
        match self {
            Node::Leaf(e) => e.get(i).map(|x| (&x.0, x.1)),
            Node::Inner(n) => {
                for (c, &count) in n.counts.iter().enumerate() {
                    if i < count {
                        return n.children[c].entry_at(i);
                    }
                    i -= count;
                }
                None
            }
        }
    }
    // The leaf that holds position i, and the position of its first entry.
    fn leaf_at(&self, mut i: usize) -> Option<(&Vec<(K, u32)>, usize)> {
        let mut node = self;
        let mut base = 0;
        loop {
            match node {
                Node::Leaf(e) => return (i < e.len()).then_some((e, base)),
                Node::Inner(n) => {
                    let mut c = 0;
                    while i >= *n.counts.get(c)? {
                        i -= n.counts[c];
                        base += n.counts[c];
                        c += 1;
                    }
                    node = &n.children[c];
                }
            }
        }
    }
    fn get<S: Search>(&self, k: &K) -> Option<u32> {
        let mut node = self;
        loop {
            match node {
                Node::Leaf(e) => return S::leaf(e, k).ok().map(|i| e[i].1),
                Node::Inner(n) => node = &n.children[S::child(&n.separators, k)],
            }
        }
    }
    fn scan(&self) -> u64 {
        match self {
            Node::Leaf(e) => e.iter().fold(0, |s, x| s.wrapping_add(u64::from(x.1) + x.0.weight())),
            Node::Inner(n) => n.children.iter().fold(0, |s, c| s.wrapping_add(c.scan())),
        }
    }
}

impl<K: Key> Inner<K> {
    // Child i is underfull: merge it with a neighbour, or share with it.
    fn rebalance(&mut self, i: usize) {
        let l = if i > 0 { i - 1 } else { i };
        let r = l + 1;
        let right = std::mem::replace(&mut self.children[r], Node::Leaf(Vec::new()));
        let fits = match (&self.children[l], &right) {
            (Node::Leaf(a), Node::Leaf(b)) => a.len() + b.len() <= LEAF_MAX,
            _ => self.children[l].size() + right.size() <= INNER_MAX,
        };
        match (&mut self.children[l], right) {
            (Node::Leaf(a), Node::Leaf(mut b)) => {
                if fits {
                    a.append(&mut b);
                } else {
                    a.append(&mut b);
                    let mut back = Vec::with_capacity(LEAF_MAX + 1);
                    back.extend(a.drain(a.len() / 2..));
                    self.separators[l] = back[0].0.clone();
                    let count = back.len();
                    self.counts[l] = a.len();
                    self.counts[r] = count;
                    self.children[r] = Node::Leaf(back);
                    return;
                }
            }
            (Node::Inner(a), Node::Inner(mut b)) => {
                let separator = self.separators[l].clone();
                a.separators.push(separator);
                a.separators.append(&mut b.separators);
                a.children.append(&mut b.children);
                a.counts.append(&mut b.counts);
                if !fits {
                    let middle = a.children.len() / 2;
                    let children = a.children.split_off(middle);
                    let counts = a.counts.split_off(middle);
                    let mut separators = a.separators.split_off(middle - 1);
                    self.separators[l] = separators.remove(0);
                    self.counts[l] = a.counts.iter().sum();
                    self.counts[r] = counts.iter().sum();
                    self.children[r] = Node::Inner(Inner { separators, children, counts });
                    return;
                }
            }
            _ => unreachable!("siblings are at one depth"),
        }
        self.counts[l] += self.counts[r];
        self.children.remove(r);
        self.counts.remove(r);
        self.separators.remove(l);
    }
}

impl<K: Key, S, const FINGER: bool> BPlus<K, S, FINGER> {
    fn forget(&mut self) {
        self.finger.set((std::ptr::null(), 0, 0));
    }
    fn collapse(&mut self) {
        if let Node::Inner(n) = &mut self.root {
            if n.children.len() == 1 {
                self.root = n.children.pop().unwrap();
            }
        }
    }
}

impl<K: Key, S: Search, const FINGER: bool> Map<K> for BPlus<K, S, FINGER> {
    fn insert(&mut self, k: K, v: u32) -> Option<u32> {
        self.forget();
        let (old, split) = self.root.insert::<S>(k, v);
        if old.is_none() {
            self.len += 1;
        }
        if let Some((separator, right, count)) = split {
            let left = std::mem::replace(&mut self.root, Node::Leaf(Vec::new()));
            self.root = Node::Inner(Inner {
                separators: vec![separator],
                children: vec![left, right],
                counts: vec![self.len - count, count],
            });
        }
        old
    }
    fn get(&self, k: &K) -> Option<u32> {
        self.root.get::<S>(k)
    }
    fn remove(&mut self, k: &K) -> Option<u32> {
        self.forget();
        let removed = self.root.remove_where::<S>(Some(k))?;
        self.len -= 1;
        self.collapse();
        Some(removed.1)
    }
    fn pop_first(&mut self) -> Option<(K, u32)> {
        self.forget();
        let removed = self.root.remove_where::<S>(None)?;
        self.len -= 1;
        self.collapse();
        Some(removed)
    }
    fn entry_at(&self, i: usize) -> Option<(&K, u32)> {
        if !FINGER {
            return self.root.entry_at(i);
        }
        let (data, base, n) = self.finger.get();
        if i.wrapping_sub(base) < n {
            // SAFETY: the finger was set from a leaf of this tree, and every
            // change to the tree goes through &mut self and resets it.
            let e = unsafe { &*data.add(i - base) };
            return Some((&e.0, e.1));
        }
        let (leaf, base) = self.root.leaf_at(i)?;
        self.finger.set((leaf.as_ptr(), base, leaf.len()));
        let e = &leaf[i - base];
        Some((&e.0, e.1))
    }
    fn scan(&self) -> u64 {
        self.root.scan()
    }
    fn len(&self) -> usize {
        self.len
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

const OPS: [&str; 9] = [
    "insert_random",
    "insert_ascending",
    "get",
    "scan",
    "pop_first",
    "remove_random",
    "entry_at",
    "churn",
    "walk",
];
const WALK: usize = 8;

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
        2 | 3 | 6 | WALK => {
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
                    WALK => {
                        for i in 0..n {
                            check = check.wrapping_add(m.entry_at(i).map_or(0, |e| u64::from(e.1)));
                        }
                    }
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

const MAPS: [&str; 5] = ["flat", "btree", "bplus", "bplus_linear", "bplus_finger"];

fn run_map<K: Key>(which: usize, op: usize, w: &Workload<K>, copies: usize) -> (f64, u64) {
    match which {
        0 => run::<K, Flat<K>>(op, w, copies),
        1 => run::<K, Tree<K>>(op, w, copies),
        2 => run::<K, BPlus<K, Bisect>>(op, w, copies),
        3 => run::<K, BPlus<K, Linear>>(op, w, copies),
        _ => run::<K, BPlus<K, Bisect, true>>(op, w, copies),
    }
}

// Requested bytes live after a random build (the keys' own text included),
// and the allocations of the build.
fn memory<K: Key, M: Map<K>>(keys: &[K]) -> (usize, usize) {
    let live = LIVE.load(Relaxed);
    let keys = keys.to_vec();
    let calls = CALLS.load(Relaxed);
    let mut m = M::default();
    for (i, k) in keys.into_iter().enumerate() {
        m.insert(k, i as u32);
    }
    let result = (LIVE.load(Relaxed) - live, CALLS.load(Relaxed) - calls);
    drop(m);
    result
}

fn bench<K: MakeKey>(key_name: &str, trials: usize, only: &[String]) {
    for &n in &[8usize, 64, 512, 4096, 32768] {
        let w: Workload<K> = workload(n, 0xc0ffee ^ n as u64);
        let copies = (131_072 / n).max(4);
        let memory = [
            memory::<K, Flat<K>>(&w.present),
            memory::<K, Tree<K>>(&w.present),
            memory::<K, BPlus<K, Bisect>>(&w.present),
            memory::<K, BPlus<K, Linear>>(&w.present),
            memory::<K, BPlus<K, Bisect, true>>(&w.present),
        ];
        let mut rng = Lcg(n as u64);
        for (op, name) in OPS.iter().enumerate() {
            if !only.is_empty() && !only.iter().any(|o| o == name) {
                continue;
            }
            let mut samples: Vec<Vec<f64>> = vec![Vec::new(); MAPS.len()];
            let mut checks = [None; MAPS.len()];
            let mut order: Vec<usize> = (0..MAPS.len()).filter(|&m| op != WALK || m != 1).collect();
            for trial in 0..trials {
                shuffle(&mut order, &mut rng);
                for &which in &order {
                    let (ns, c) = run_map::<K>(which, op, &w, copies);
                    checks[which] = Some(c);
                    if trial > 0 {
                        samples[which].push(ns);
                    }
                }
            }
            let first = checks[0];
            assert!(
                checks.iter().flatten().all(|&c| Some(c) == first),
                "{name} {key_name} {n}: the maps disagree: {checks:?}"
            );
            for (which, label) in MAPS.iter().enumerate() {
                if samples[which].is_empty() {
                    continue;
                }
                let v = &mut samples[which];
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                println!(
                    "{label},{key_name},{name},{n},{:.2},{:.1},{}",
                    v[v.len() / 2],
                    memory[which].0 as f64 / n as f64,
                    memory[which].1
                );
            }
        }
    }
}

// Every operation of the B+tree against the flat map, on random operations
// at sizes that make the tree two and three levels deep.
fn self_test() {
    self_test_with::<Bisect, false>();
    self_test_with::<Linear, false>();
    self_test_with::<Bisect, true>();
}

fn self_test_with<S: Search, const FINGER: bool>() {
    let mut rng = Lcg(7);
    for &n in &[1usize, 70, 3000, 70_000] {
        let mut flat = Flat::<u32>::default();
        let mut tree = BPlus::<u32, S, FINGER>::default();
        for step in 0..4 * n {
            let k = rng.below(2 * n) as u32;
            match rng.below(10) {
                0..=4 => assert_eq!(flat.insert(k, step as u32), tree.insert(k, step as u32)),
                5 | 6 => assert_eq!(flat.remove(&k), tree.remove(&k)),
                7 => assert_eq!(flat.pop_first(), tree.pop_first()),
                8 => assert_eq!(flat.get(&k), tree.get(&k)),
                _ => {
                    // a stretch of positions, so that a finger is used
                    // between the changes of the steps around it
                    let i = rng.below(flat.len() + 1);
                    for j in i..(i + rng.below(80)).min(flat.len() + 1) {
                        assert_eq!(flat.entry_at(j), tree.entry_at(j));
                    }
                }
            }
            assert_eq!(flat.len(), tree.len());
        }
        assert_eq!(flat.scan(), tree.scan());
        while let Some(e) = flat.pop_first() {
            assert_eq!(Some(e), tree.pop_first());
        }
        assert_eq!(tree.pop_first(), None);
    }
}

fn main() {
    let trials: usize = std::env::args().nth(1).map(|t| t.parse().unwrap()).unwrap_or(9);
    let only: Vec<String> = std::env::args().skip(2).collect();
    assert!(only.iter().all(|o| OPS.contains(&o.as_str())), "operations: {OPS:?}");
    self_test();
    println!("map,key,operation,n,ns_per_entry,bytes_per_entry,allocations_to_build");
    bench::<u32>("u32", trials, &only);
    bench::<String>("string", trials, &only);
}
