// The Rust baselines of queue.rails: the same two ready queues doing the
// same work, timed as driver.c times the compiled Villanelle kernel.
// `heap` is the binary heap of queue.rails, node for node, over a vector
// with the index of each job in a second vector; `map` is a `BTreeMap` from
// priority and id.
// Usage: queue STRUCTURE PATTERN STEADY REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

const CHURN: usize = 65536;
const EVERY: usize = 4;
const GONE: usize = usize::MAX;

#[derive(Clone, Copy)]
struct Node {
    pri: u32,
    id: u64,
    slot: usize,
}

fn before(a: Node, b: Node) -> bool {
    a.pri < b.pri || (a.pri == b.pri && a.id < b.id)
}

fn rise(heap: &mut [Node], pos: &mut [usize], start: usize) {
    let mut k = start;
    loop {
        let x = heap[k];
        if k == 0 {
            pos[x.slot] = 0;
            return;
        }
        let p = (k - 1) / 2;
        let parent = heap[p];
        if !before(x, parent) {
            pos[x.slot] = k;
            return;
        }
        heap[k] = parent;
        pos[parent.slot] = k;
        heap[p] = x;
        k = p;
    }
}

fn sink(heap: &mut [Node], pos: &mut [usize], start: usize) {
    let n = heap.len();
    let mut k = start;
    loop {
        let x = heap[k];
        if k >= n - 1 - k {
            pos[x.slot] = k;
            return;
        }
        let l = k + k + 1;
        let r = l + 1;
        let mut s = l;
        if r < n && before(heap[r], heap[l]) {
            s = r;
        }
        let child = heap[s];
        if !before(child, x) {
            pos[x.slot] = k;
            return;
        }
        heap[k] = child;
        pos[child.slot] = k;
        heap[s] = x;
        k = s;
    }
}

fn remove_at(heap: &mut Vec<Node>, pos: &mut [usize], k: usize) -> Node {
    let x = heap[k];
    pos[x.slot] = GONE;
    let last = heap.pop().unwrap();
    if k == heap.len() {
        return x;
    }
    heap[k] = last;
    rise(heap, pos, k);
    sink(heap, pos, k);
    x
}

fn churn_heap(pris: &[u32], steady: usize, every: usize) -> u64 {
    let mut heap: Vec<Node> = Vec::new();
    let mut pos: Vec<usize> = Vec::new();
    let mut sum = 0u64;
    for i in 0..pris.len() {
        pos.push(0);
        heap.push(Node { pri: pris[i], id: i as u64, slot: i });
        let last = heap.len() - 1;
        rise(&mut heap, &mut pos, last);
        if i < steady {
            continue;
        }
        let mut at = 0;
        if i % every == 0 && i >= steady / 2 {
            let found = pos[i - steady / 2];
            if found != GONE {
                at = found;
            }
        }
        sum = sum.wrapping_add(remove_at(&mut heap, &mut pos, at).id);
    }
    sum
}

fn churn_map(pris: &[u32], steady: usize, every: usize) -> u64 {
    let mut ready: BTreeMap<(u32, u64), usize> = BTreeMap::new();
    let mut sum = 0u64;
    for i in 0..pris.len() {
        ready.insert((pris[i], i as u64), i);
        if i < steady {
            continue;
        }
        if i % every == 0 && i >= steady / 2 {
            let v = i - steady / 2;
            if ready.remove(&(pris[v], v as u64)).is_some() {
                sum = sum.wrapping_add(v as u64);
                continue;
            }
        }
        let ((_, id), _) = ready.pop_first().unwrap();
        sum = sum.wrapping_add(id);
    }
    sum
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
    let call: fn(&[u32], usize, usize) -> u64 = match args[0].as_str() {
        "heap" => churn_heap,
        "map" => churn_map,
        _ => panic!("STRUCTURE is heap or map"),
    };
    let random = match args[1].as_str() {
        "random" => true,
        "equal" => false,
        _ => panic!("PATTERN is random or equal"),
    };
    let steady: usize = args[2].parse().unwrap();
    let repetitions: usize = args[3].parse().unwrap();
    assert!(repetitions > 0);
    let mut state = 1729u64;
    let pris: Vec<u32> = (0..steady + CHURN)
        .map(|_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            if random { (state >> 32) as u32 } else { 1024 }
        })
        .collect();
    let (first, calls, peak, bytes) =
        counted(|| black_box(call)(black_box(&pris), black_box(steady), black_box(EVERY)));
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        total = total.wrapping_add(black_box(call)(
            black_box(&pris),
            black_box(steady),
            black_box(EVERY),
        ));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},0,{first},{total}");
}
