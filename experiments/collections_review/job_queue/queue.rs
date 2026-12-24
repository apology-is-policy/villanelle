// The Rust baselines of queue.rails: the same four ready queues doing the
// same work, timed as driver.c times the compiled Villanelle kernel.
// `heap` is the binary heap of queue.rails, node for node, over a vector
// with the index of each job in a second vector; `library` is the heap of
// the Villanelle library (v2/library/heap.rails) written again, generic in
// its items and their order, with the same comparisons, exchanges and
// tests; `map` is a `BTreeMap` from priority and id.
// `held` is held_heap.rails written again: `library` with the moving item
// held in a name and written once at each step, which asks that an item is
// `Copy`. `held.py` times it beside the other two heaps, in Rust alone.
// Usage: queue STRUCTURE PATTERN STEADY REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{cmp::Ordering, collections::BTreeMap, hint::black_box, time::Instant};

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
        heap.push(Node {
            pri: pris[i],
            id: i as u64,
            slot: i,
        });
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

trait Placed {
    type Item;
    fn compare(&self, left: &Self::Item, right: &Self::Item) -> Ordering;
    fn slot(&self, value: &Self::Item) -> usize;
}

fn note<O: Placed>(heap: &[O::Item], places: &mut [usize], rule: &O, index: usize) {
    let slot = rule.slot(&heap[index]);
    if slot < places.len() {
        places[slot] = index;
    }
}

fn rise_placed<O: Placed>(heap: &mut [O::Item], places: &mut [usize], rule: &O, start: usize) {
    let mut k = start;
    loop {
        if k == 0 {
            return note(heap, places, rule, k);
        }
        let parent = (k - 1) / 2;
        if rule.compare(&heap[k], &heap[parent]) != Ordering::Less {
            return note(heap, places, rule, k);
        }
        heap.swap(k, parent);
        note(heap, places, rule, k);
        k = parent;
    }
}

fn sink_placed<O: Placed>(heap: &mut [O::Item], places: &mut [usize], rule: &O, start: usize) {
    let n = heap.len();
    let mut k = start;
    loop {
        if k >= n - 1 - k {
            return note(heap, places, rule, k);
        }
        let left = k + k + 1;
        let right = left + 1;
        let mut child = left;
        if right < n && rule.compare(&heap[right], &heap[left]) == Ordering::Less {
            child = right;
        }
        if rule.compare(&heap[child], &heap[k]) != Ordering::Less {
            return note(heap, places, rule, k);
        }
        heap.swap(k, child);
        note(heap, places, rule, k);
        k = child;
    }
}

fn insert_placed<O: Placed>(
    heap: &mut Vec<O::Item>,
    places: &mut [usize],
    rule: &O,
    value: O::Item,
) {
    heap.push(value);
    let last = heap.len() - 1;
    rise_placed(heap, places, rule, last);
}

fn remove_at_placed<O: Placed>(
    heap: &mut Vec<O::Item>,
    places: &mut [usize],
    rule: &O,
    index: usize,
) -> O::Item {
    let last = heap.len() - 1;
    heap.swap(index, last);
    let value = heap.pop().unwrap();
    let slot = rule.slot(&value);
    if slot < places.len() {
        places[slot] = GONE;
    }
    if index == heap.len() {
        return value;
    }
    rise_placed(heap, places, rule, index);
    sink_placed(heap, places, rule, index);
    value
}

fn remove_placed<O: Placed>(
    heap: &mut Vec<O::Item>,
    places: &mut [usize],
    rule: &O,
    slot: usize,
) -> Option<O::Item> {
    if slot >= places.len() {
        return None;
    }
    let index = places[slot];
    if index >= heap.len() || rule.slot(&heap[index]) != slot {
        return None;
    }
    Some(remove_at_placed(heap, places, rule, index))
}

fn pop_least_placed<O: Placed>(
    heap: &mut Vec<O::Item>,
    places: &mut [usize],
    rule: &O,
) -> Option<O::Item> {
    if heap.is_empty() {
        return None;
    }
    Some(remove_at_placed(heap, places, rule, 0))
}

struct ByKey;

impl Placed for ByKey {
    type Item = Node;
    fn compare(&self, left: &Node, right: &Node) -> Ordering {
        if left.pri < right.pri {
            return Ordering::Less;
        }
        if left.pri > right.pri {
            return Ordering::Greater;
        }
        if left.id < right.id {
            return Ordering::Less;
        }
        if left.id > right.id {
            return Ordering::Greater;
        }
        Ordering::Equal
    }
    fn slot(&self, value: &Node) -> usize {
        value.slot
    }
}

fn churn_library(pris: &[u32], steady: usize, every: usize) -> u64 {
    let mut queue: Vec<Node> = Vec::new();
    let mut places: Vec<usize> = Vec::new();
    let rule = ByKey;
    let mut sum = 0u64;
    for i in 0..pris.len() {
        places.push(GONE);
        insert_placed(
            &mut queue,
            &mut places,
            &rule,
            Node {
                pri: pris[i],
                id: i as u64,
                slot: i,
            },
        );
        if i < steady {
            continue;
        }
        if i % every == 0 && i >= steady / 2 {
            if let Some(x) = remove_placed(&mut queue, &mut places, &rule, i - steady / 2) {
                sum = sum.wrapping_add(x.id);
                continue;
            }
        }
        let x = pop_least_placed(&mut queue, &mut places, &rule).unwrap();
        sum = sum.wrapping_add(x.id);
    }
    sum
}

fn rise_held<O: Placed>(heap: &mut [O::Item], places: &mut [usize], rule: &O, start: usize)
where
    O::Item: Copy,
{
    let mut k = start;
    loop {
        let x = heap[k];
        let slot = rule.slot(&x);
        if k == 0 {
            if slot < places.len() {
                places[slot] = 0;
            }
            return;
        }
        let p = (k - 1) / 2;
        let parent = heap[p];
        if rule.compare(&x, &parent) != Ordering::Less {
            if slot < places.len() {
                places[slot] = k;
            }
            return;
        }
        heap[k] = parent;
        let parent_slot = rule.slot(&parent);
        if parent_slot < places.len() {
            places[parent_slot] = k;
        }
        heap[p] = x;
        k = p;
    }
}

fn sink_held<O: Placed>(heap: &mut [O::Item], places: &mut [usize], rule: &O, start: usize)
where
    O::Item: Copy,
{
    let n = heap.len();
    let mut k = start;
    loop {
        let x = heap[k];
        let slot = rule.slot(&x);
        if k >= n - 1 - k {
            if slot < places.len() {
                places[slot] = k;
            }
            return;
        }
        let left = k + k + 1;
        let right = left + 1;
        let mut s = left;
        if right < n && rule.compare(&heap[right], &heap[left]) == Ordering::Less {
            s = right;
        }
        let child = heap[s];
        if rule.compare(&child, &x) != Ordering::Less {
            if slot < places.len() {
                places[slot] = k;
            }
            return;
        }
        heap[k] = child;
        let child_slot = rule.slot(&child);
        if child_slot < places.len() {
            places[child_slot] = k;
        }
        heap[s] = x;
        k = s;
    }
}

fn remove_at_held<O: Placed>(
    heap: &mut Vec<O::Item>,
    places: &mut [usize],
    rule: &O,
    index: usize,
) -> O::Item
where
    O::Item: Copy,
{
    let value = heap[index];
    let slot = rule.slot(&value);
    if slot < places.len() {
        places[slot] = GONE;
    }
    let last = heap.pop().unwrap();
    if index == heap.len() {
        return value;
    }
    heap[index] = last;
    rise_held(heap, places, rule, index);
    sink_held(heap, places, rule, index);
    value
}

fn churn_held(pris: &[u32], steady: usize, every: usize) -> u64 {
    let mut queue: Vec<Node> = Vec::new();
    let mut places: Vec<usize> = Vec::new();
    let rule = ByKey;
    let mut sum = 0u64;
    for i in 0..pris.len() {
        places.push(GONE);
        queue.push(Node {
            pri: pris[i],
            id: i as u64,
            slot: i,
        });
        let last = queue.len() - 1;
        rise_held(&mut queue, &mut places, &rule, last);
        if i < steady {
            continue;
        }
        if i % every == 0 && i >= steady / 2 {
            let slot = i - steady / 2;
            let index = places[slot];
            if index < queue.len() && rule.slot(&queue[index]) == slot {
                let x = remove_at_held(&mut queue, &mut places, &rule, index);
                sum = sum.wrapping_add(x.id);
                continue;
            }
        }
        let x = remove_at_held(&mut queue, &mut places, &rule, 0);
        sum = sum.wrapping_add(x.id);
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
        "library" => churn_library,
        "held" => churn_held,
        "map" => churn_map,
        _ => panic!("STRUCTURE is heap, library, held or map"),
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
            if random {
                (state >> 32) as u32
            } else {
                1024
            }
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
