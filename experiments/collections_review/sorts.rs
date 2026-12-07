// Stable sorts that the phase 5 library could ship, measured on one set of
// inputs: time, comparisons, extra memory and allocations.
//
// corpus     the merge of docs/v2/corpus/library/ordering.txt: singleton
//            runs, then passes that merge adjacent pairs (bottom-up, the odd
//            run carried), into a second buffer
// natural    experiments/stable_ordering/v2/sort.rs `same`: natural runs
//            (strict descents reversed), each extended to 16 by insertion,
//            then passes that merge adjacent runs into a second buffer
// powersort  natural runs extended to 32 by insertion, merged in the order
//            of Munro and Wild's powersort (as CPython since 3.11), with a
//            buffer of the shorter run; branchy merge
// bisecting  powersort, its runs extended by insertion with bisection
//            (Timsort's binary insertion): fewer comparisons, same moves
// branchless powersort's runs and order, merged by selects instead of
//            branches (driftsort's merge without its other parts)
// std        Rust's slice::sort_by (driftsort)
//
// Usage: sorts [TRIALS]   prints CSV on stdout
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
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

// ---------------------------------------------------------------- corpus
fn merge_into<T: Copy, F: Fn(&T, &T) -> bool>(
    src: &[T],
    dst: &mut [T],
    low: usize,
    mid: usize,
    high: usize,
    less: &F,
) {
    let (mut i, mut j, mut d) = (low, mid, low);
    while i < mid && j < high {
        if less(&src[j], &src[i]) {
            dst[d] = src[j];
            j += 1;
        } else {
            dst[d] = src[i];
            i += 1;
        }
        d += 1;
    }
    dst[d..d + (mid - i)].copy_from_slice(&src[i..mid]);
    let d = d + (mid - i);
    dst[d..d + (high - j)].copy_from_slice(&src[j..high]);
}

fn corpus<T: Copy, F: Fn(&T, &T) -> bool>(v: &mut Vec<T>, less: &F) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let mut src = std::mem::take(v);
    let mut dst = src.clone();
    let mut width = 1;
    while width < n {
        let mut low = 0;
        while low < n {
            let mid = (low + width).min(n);
            let high = (low + 2 * width).min(n);
            merge_into(&src, &mut dst, low, mid, high, less);
            low = high;
        }
        std::mem::swap(&mut src, &mut dst);
        width *= 2;
    }
    *v = src;
}

// ---------------------------------------------------------------- natural
fn ascending_end<T, F: Fn(&T, &T) -> bool>(v: &[T], low: usize, less: &F) -> usize {
    let mut end = low + 1;
    while end < v.len() && !less(&v[end], &v[end - 1]) {
        end += 1;
    }
    end
}

// A run from `low`: non-descending, or strictly descending and reversed.
fn run_end<T, F: Fn(&T, &T) -> bool>(v: &mut [T], low: usize, less: &F) -> usize {
    if low + 1 < v.len() && less(&v[low + 1], &v[low]) {
        let mut end = low + 2;
        while end < v.len() && less(&v[end], &v[end - 1]) {
            end += 1;
        }
        v[low..end].reverse();
        end
    } else {
        ascending_end(v, low, less)
    }
}

fn insert_tail<T: Copy, F: Fn(&T, &T) -> bool>(
    v: &mut [T],
    low: usize,
    sorted: usize,
    high: usize,
    less: &F,
) {
    for p in sorted..high {
        let moving = v[p];
        let mut q = p;
        while q > low && less(&moving, &v[q - 1]) {
            v[q] = v[q - 1];
            q -= 1;
        }
        v[q] = moving;
    }
}

// Insertion by bisection: the place of each new element is found with about
// log2 of the run's length comparisons (Timsort's run extension).
fn binary_insert_tail<T: Copy, F: Fn(&T, &T) -> bool>(
    v: &mut [T],
    low: usize,
    sorted: usize,
    high: usize,
    less: &F,
) {
    for p in sorted..high {
        let moving = v[p];
        let (mut lo, mut hi) = (low, p);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if less(&moving, &v[mid]) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        v.copy_within(lo..p, lo + 1);
        v[lo] = moving;
    }
}

fn merge_pass<T: Copy, F: Fn(&T, &T) -> bool>(src: &[T], dst: &mut [T], less: &F) -> usize {
    let n = src.len();
    let (mut low, mut runs) = (0, 0);
    while low < n {
        let mid = ascending_end(src, low, less);
        let high = if mid == n { n } else { ascending_end(src, mid, less) };
        merge_into(src, dst, low, mid, high, less);
        low = high;
        runs += 1;
    }
    runs
}

fn natural<T: Copy, F: Fn(&T, &T) -> bool>(v: &mut Vec<T>, less: &F) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let (mut low, mut runs) = (0, 0);
    while n - low > 1 {
        let end = run_end(v, low, less);
        let high = if end - low >= 16 { end } else { (low + 16).min(n) };
        insert_tail(v, low, end, high, less);
        low = high;
        runs += 1;
    }
    if runs + (n - low) <= 1 {
        return;
    }
    let mut src = std::mem::take(v);
    let mut dst = src.clone();
    loop {
        if merge_pass(&src, &mut dst, less) <= 1 {
            *v = dst;
            return;
        }
        std::mem::swap(&mut src, &mut dst);
    }
}

// ---------------------------------------------------------------- powersort
// CPython's powerloop: the depth of the boundary between the runs
// [s1, s1+n1) and [s1+n1, s1+n1+n2) in the tree of midpoints of 0..n.
fn power(s1: usize, n1: usize, n2: usize, n: usize) -> u32 {
    let mut a = 2 * s1 + n1;
    let mut b = a + n1 + n2;
    let mut result = 0;
    loop {
        result += 1;
        if a >= n {
            a -= n;
            b -= n;
        } else if b >= n {
            return result;
        }
        a <<= 1;
        b <<= 1;
    }
}

// Merges v[a..m] and v[m..b], copying the shorter run to `buffer`.
fn merge_runs<T: Copy, F: Fn(&T, &T) -> bool>(
    v: &mut [T],
    buffer: &mut Vec<T>,
    a: usize,
    m: usize,
    b: usize,
    less: &F,
    branchless: bool,
) {
    buffer.clear();
    if m - a <= b - m {
        buffer.extend_from_slice(&v[a..m]);
        let (mut i, mut j, mut d) = (0, m, a);
        let left = buffer.len();
        if branchless {
            while i < left && j < b {
                let take_right = less(&v[j], &buffer[i]);
                v[d] = if take_right { v[j] } else { buffer[i] };
                j += take_right as usize;
                i += (!take_right) as usize;
                d += 1;
            }
        } else {
            while i < left && j < b {
                if less(&v[j], &buffer[i]) {
                    v[d] = v[j];
                    j += 1;
                } else {
                    v[d] = buffer[i];
                    i += 1;
                }
                d += 1;
            }
        }
        v[d..d + (left - i)].copy_from_slice(&buffer[i..left]);
    } else {
        buffer.extend_from_slice(&v[m..b]);
        // From the end: i and j count what is left of the left run and the buffer.
        let (mut i, mut j, mut d) = (m, buffer.len(), b);
        if branchless {
            while i > a && j > 0 {
                let take_left = less(&buffer[j - 1], &v[i - 1]);
                v[d - 1] = if take_left { v[i - 1] } else { buffer[j - 1] };
                i -= take_left as usize;
                j -= (!take_left) as usize;
                d -= 1;
            }
        } else {
            while i > a && j > 0 {
                if less(&buffer[j - 1], &v[i - 1]) {
                    v[d - 1] = v[i - 1];
                    i -= 1;
                } else {
                    v[d - 1] = buffer[j - 1];
                    j -= 1;
                }
                d -= 1;
            }
        }
        v[d - j..d].copy_from_slice(&buffer[..j]);
    }
}

fn powersort_with<T: Copy, F: Fn(&T, &T) -> bool>(
    v: &mut Vec<T>,
    less: &F,
    branchless: bool,
    bisect: bool,
) {
    const MIN_RUN: usize = 32;
    let n = v.len();
    if n < 2 {
        return;
    }
    // (start, length, power of the boundary after this run)
    let mut stack: Vec<(usize, usize, u32)> = Vec::new();
    let mut buffer: Vec<T> = Vec::new();
    let mut low = 0;
    while low < n {
        let end = run_end(v, low, less);
        let high = if end - low >= MIN_RUN { end } else { (low + MIN_RUN).min(n) };
        if bisect {
            binary_insert_tail(v, low, end, high, less);
        } else {
            insert_tail(v, low, end, high, less);
        }
        let length = high - low;
        if let Some(&(s1, n1, _)) = stack.last() {
            let p = power(s1, n1, length, n);
            while stack.len() > 1 && stack[stack.len() - 2].2 > p {
                let (s2, n2, _) = stack.pop().unwrap();
                let top = stack.last_mut().unwrap();
                merge_runs(v, &mut buffer, top.0, s2, s2 + n2, less, branchless);
                top.1 += n2;
            }
            stack.last_mut().unwrap().2 = p;
        }
        stack.push((low, length, 0));
        low = high;
    }
    while stack.len() > 1 {
        let (s2, n2, _) = stack.pop().unwrap();
        let top = stack.last_mut().unwrap();
        merge_runs(v, &mut buffer, top.0, s2, s2 + n2, less, branchless);
        top.1 += n2;
    }
}

fn powersort<T: Copy, F: Fn(&T, &T) -> bool>(v: &mut Vec<T>, less: &F) {
    powersort_with(v, less, false, false)
}
fn bisecting<T: Copy, F: Fn(&T, &T) -> bool>(v: &mut Vec<T>, less: &F) {
    powersort_with(v, less, false, true)
}
fn branchless<T: Copy, F: Fn(&T, &T) -> bool>(v: &mut Vec<T>, less: &F) {
    powersort_with(v, less, true, false)
}
fn std_sort<T: Copy, F: Fn(&T, &T) -> bool>(v: &mut Vec<T>, less: &F) {
    v.sort_by(|a, b| {
        if less(a, b) {
            std::cmp::Ordering::Less
        } else if less(b, a) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    })
}

// ---------------------------------------------------------------- inputs
#[derive(Clone, Copy)]
struct Small {
    key: u32,
    id: u32,
}
#[derive(Clone, Copy)]
struct Text {
    key: &'static str,
    id: u32,
}
#[derive(Clone, Copy)]
struct Wide {
    key: u32,
    id: u32,
    _pad: [u64; 7],
}

trait Record: Copy {
    fn make(key: usize, id: usize, keys: &[&'static str]) -> Self;
    fn less(&self, other: &Self) -> bool;
    fn id(&self) -> u32;
}
impl Record for Small {
    fn make(key: usize, id: usize, _: &[&'static str]) -> Self {
        Small { key: key as u32, id: id as u32 }
    }
    fn less(&self, o: &Self) -> bool {
        self.key < o.key
    }
    fn id(&self) -> u32 {
        self.id
    }
}
impl Record for Text {
    fn make(key: usize, id: usize, keys: &[&'static str]) -> Self {
        Text { key: keys[key], id: id as u32 }
    }
    fn less(&self, o: &Self) -> bool {
        self.key < o.key
    }
    fn id(&self) -> u32 {
        self.id
    }
}
impl Record for Wide {
    fn make(key: usize, id: usize, _: &[&'static str]) -> Self {
        Wide { key: key as u32, id: id as u32, _pad: [key as u64; 7] }
    }
    fn less(&self, o: &Self) -> bool {
        self.key < o.key
    }
    fn id(&self) -> u32 {
        self.id
    }
}

struct Lcg(u64);
impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

// Keys in 0..n: the rank of a key decides its place in every record type.
fn keys(pattern: &str, n: usize, seed: u64) -> Vec<usize> {
    let mut rng = Lcg(seed);
    let mut k: Vec<usize> = match pattern {
        "random" => (0..n).map(|_| rng.below(n)).collect(),
        "few" => (0..n).map(|_| rng.below(8) * (n / 8).max(1)).collect(),
        "sorted" => (0..n).collect(),
        "reversed" => (0..n).rev().collect(),
        "equal" => vec![n / 2; n],
        "mixed" => (0..n).map(|i| (i * 37 + 11) % 31 * (n / 31).max(1) % n).collect(),
        // sorted runs of about sqrt(n), in random order of their ranges
        "runs" => {
            let run = ((n as f64).sqrt() as usize).max(1);
            let mut v = Vec::with_capacity(n);
            while v.len() < n {
                let base = rng.below(n);
                for i in 0..run.min(n - v.len()) {
                    v.push((base + i) % n);
                }
            }
            v
        }
        // sorted, then 1% (at least one) random keys appended
        "tail" => {
            let extra = (n / 100).max(1).min(n);
            let mut v: Vec<usize> = (0..n - extra).map(|i| i * n / (n - extra).max(1)).collect();
            v.extend((0..extra).map(|_| rng.below(n)));
            v
        }
        _ => panic!("unknown pattern {pattern}"),
    };
    k.truncate(n);
    k
}

fn text_keys(n: usize) -> Vec<&'static str> {
    // Settings-shaped paths with shared prefixes, in sorted order of their rank.
    let mut v: Vec<String> = (0..n)
        .map(|i| format!("tenant-{:02}/service-{:03}/key-{:07}", i % 32, (i / 32) % 1000, i))
        .collect();
    v.sort();
    v.into_iter().map(|s| &*Box::leak(s.into_boxed_str())).collect()
}

const SORTS: [&str; 6] = ["corpus", "natural", "powersort", "bisecting", "branchless", "std"];

fn sort_with<T: Record>(which: usize, v: &mut Vec<T>) {
    let less = |a: &T, b: &T| a.less(b);
    match which {
        0 => corpus(v, &less),
        1 => natural(v, &less),
        2 => powersort(v, &less),
        3 => bisecting(v, &less),
        4 => branchless(v, &less),
        _ => std_sort(v, &less),
    }
}

thread_local!(static COMPARISONS: Cell<u64> = const { Cell::new(0) });

// A record whose comparison is counted.
#[derive(Clone, Copy)]
struct Counted<T>(T);
impl<T: Record> Record for Counted<T> {
    fn make(key: usize, id: usize, keys: &[&'static str]) -> Self {
        Counted(T::make(key, id, keys))
    }
    fn less(&self, o: &Self) -> bool {
        COMPARISONS.with(|c| c.set(c.get() + 1));
        self.0.less(&o.0)
    }
    fn id(&self) -> u32 {
        self.0.id()
    }
}

fn run_one<T: Record>(which: usize, input: &[T]) -> (Vec<T>, u64, usize, usize) {
    let mut v: Vec<Counted<T>> = input.iter().map(|&r| Counted(r)).collect();
    COMPARISONS.with(|c| c.set(0));
    let (live, calls) = (LIVE.load(Relaxed), CALLS.load(Relaxed));
    PEAK.store(live, Relaxed);
    sort_with(which, &mut v);
    let peak = PEAK.load(Relaxed) - live;
    let calls = CALLS.load(Relaxed) - calls;
    (v.into_iter().map(|c| c.0).collect(), COMPARISONS.with(|c| c.get()), peak, calls)
}

fn time<T: Record>(which: usize, inputs: &mut [Vec<T>]) -> f64 {
    let start = Instant::now();
    for v in inputs.iter_mut() {
        sort_with(black_box(which), black_box(v));
    }
    start.elapsed().as_nanos() as f64 / inputs.len() as f64
}

fn bench<T: Record>(type_name: &str, text: &[&'static str], trials: usize) {
    for &n in &[16usize, 256, 4096, 65536] {
        for pattern in ["random", "few", "sorted", "reversed", "equal", "mixed", "runs", "tail"] {
            let ks = keys(pattern, n, 0x5eed ^ n as u64);
            let input: Vec<T> = ks.iter().enumerate().map(|(i, &k)| T::make(k, i, text)).collect();
            let mut expected = input.clone();
            sort_with(5, &mut expected);
            let copies = (262_144 / n).max(4);
            let mut samples: Vec<Vec<f64>> = vec![Vec::new(); SORTS.len()];
            let mut facts = Vec::new();
            for (s, name) in SORTS.iter().enumerate() {
                let (out, comparisons, peak, calls) = run_one(s, &input);
                assert!(
                    out.iter().zip(&expected).all(|(a, b)| a.id() == b.id()),
                    "{name} {type_name} {pattern} {n}: not the stable order"
                );
                facts.push((comparisons, peak, calls));
            }
            let mut order: Vec<usize> = (0..SORTS.len()).collect();
            let mut rng = Lcg(n as u64 * 31 + pattern.len() as u64);
            for trial in 0..trials {
                for i in (1..order.len()).rev() {
                    order.swap(i, rng.below(i + 1));
                }
                for &s in &order {
                    let mut inputs: Vec<Vec<T>> = (0..copies).map(|_| input.clone()).collect();
                    let ns = time(s, &mut inputs);
                    assert!(inputs[0].iter().zip(&expected).all(|(a, b)| a.id() == b.id()));
                    if trial > 0 {
                        samples[s].push(ns);
                    }
                }
            }
            for (s, name) in SORTS.iter().enumerate() {
                let mut v = samples[s].clone();
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let median = v[v.len() / 2];
                let (comparisons, peak, calls) = facts[s];
                println!("{name},{type_name},{pattern},{n},{median:.1},{comparisons},{peak},{calls}");
            }
        }
    }
}

fn main() {
    let trials: usize = std::env::args().nth(1).map(|t| t.parse().unwrap()).unwrap_or(9);
    let only: Option<String> = std::env::args().nth(2);
    println!("sort,record,input,n,ns_per_sort,comparisons,peak_extra_bytes,allocations");
    let text = text_keys(65536);
    if only.as_deref().map_or(true, |o| o == "small") {
        bench::<Small>("small", &text, trials);
    }
    if only.as_deref().map_or(true, |o| o == "text") {
        bench::<Text>("text", &text, trials);
    }
    if only.as_deref().map_or(true, |o| o == "wide") {
        bench::<Wide>("wide", &text, trials);
    }
}
