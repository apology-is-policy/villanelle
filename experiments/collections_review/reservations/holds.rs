#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

const CHURN: usize = 4096;

struct Row {
    due: u64,
    next: usize,
}

fn init(live: usize, stride: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    for k in 0..live {
        rows.push(Row {
            due: 1 + (k % 7) as u64,
            next: (k + stride) % live,
        });
    }
    rows
}

fn observe(total: u64, slot: usize, due: u64) -> u64 {
    total
        .wrapping_mul(257)
        .wrapping_add(slot as u64)
        .wrapping_mul(257)
        .wrapping_add(due)
}

fn disconnect(rows: &[Row], mut total: u64) -> u64 {
    let mut at = 0;
    for k in 0..rows.len() {
        assert!(k == 0 || at != 0);
        total = observe(total, at, rows[at].due);
        at = rows[at].next;
    }
    assert_eq!(at, 0);
    total
}

fn change(mode: usize, i: usize, word: u32, first: usize, live: usize) -> Option<(usize, u64)> {
    if mode == 0 && i % 16 != 0 {
        return None;
    }
    let slot = if mode == 2 {
        first
    } else {
        word as usize % live
    };
    Some((slot, (i / 3 + 2 + slot % 7) as u64))
}

fn earliest(rows: &[Row]) -> usize {
    let mut at = 0;
    let mut best = 0;
    for _ in 0..rows.len() {
        if rows[at].due < rows[best].due {
            best = at;
        }
        at = rows[at].next;
    }
    best
}

fn scan(words: &[u32], live: usize, stride: usize, mode: usize, keep: bool) -> u64 {
    let mut rows = init(live, stride);
    let mut first = 0;
    let mut total = 0;
    for (i, &word) in words.iter().enumerate() {
        if let Some((s, due)) = change(mode, i, word, first, live) {
            rows[s].due = due;
            if !keep || s == first {
                first = earliest(&rows);
            }
        }
        total = observe(total, first, rows[first].due);
    }
    disconnect(&rows, total)
}

fn rescan(words: &[u32], live: usize, stride: usize, mode: usize) -> u64 {
    scan(words, live, stride, mode, false)
}

fn cached(words: &[u32], live: usize, stride: usize, mode: usize) -> u64 {
    scan(words, live, stride, mode, true)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    due: u64,
    order: usize,
    slot: usize,
}

fn rise(q: &mut [Entry], pos: &mut [usize], mut i: usize) {
    while i != 0 {
        let p = (i - 1) / 2;
        if q[i] >= q[p] {
            break;
        }
        q.swap(i, p);
        pos[q[i].slot] = i;
        i = p;
    }
    pos[q[i].slot] = i;
}

fn sink(q: &mut [Entry], pos: &mut [usize], mut i: usize) {
    while i < q.len() - 1 - i {
        let mut child = i * 2 + 1;
        if child + 1 < q.len() && q[child + 1] < q[child] {
            child += 1;
        }
        if q[child] >= q[i] {
            break;
        }
        q.swap(i, child);
        pos[q[i].slot] = i;
        i = child;
    }
    pos[q[i].slot] = i;
}

fn insert(q: &mut Vec<Entry>, pos: &mut [usize], e: Entry) {
    let i = q.len();
    q.push(e);
    rise(q, pos, i);
}

fn indexed(words: &[u32], live: usize, stride: usize, mode: usize) -> u64 {
    let mut rows = init(live, stride);
    let mut pos = vec![usize::MAX; live];
    let mut q = Vec::new();
    let mut slot = 0;
    for order in 0..live {
        insert(
            &mut q,
            &mut pos,
            Entry {
                due: rows[slot].due,
                order,
                slot,
            },
        );
        slot = rows[slot].next;
    }
    let mut total = 0;
    for (i, &word) in words.iter().enumerate() {
        if let Some((s, due)) = change(mode, i, word, q[0].slot, live) {
            let at = pos[s];
            let old = q.swap_remove(at);
            assert_eq!(old.slot, s);
            pos[s] = usize::MAX;
            if at < q.len() {
                rise(&mut q, &mut pos, at);
                sink(&mut q, &mut pos, at);
            }
            rows[s].due = due;
            insert(&mut q, &mut pos, Entry { due, ..old });
        }
        total = observe(total, q[0].slot, q[0].due);
    }
    disconnect(&rows, total)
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
    let call: fn(&[u32], usize, usize, usize) -> u64 = match args[0].as_str() {
        "rescan" => rescan,
        "indexed" => indexed,
        "cached" => cached,
        _ => panic!("expected rescan, indexed or cached"),
    };
    let depth: usize = args[1].parse().unwrap();
    let stride: usize = args[2].parse().unwrap();
    let mode: usize = args[3].parse().unwrap();
    let repetitions: usize = args[4].parse().unwrap();
    assert!(depth > 0 && depth <= 8192 && stride > 0 && stride <= 8192 && mode <= 2);
    assert!(repetitions > 0);
    let mut state = 1729u64;
    let words: Vec<u32> = (0..CHURN)
        .map(|_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as u32
        })
        .collect();
    let (first, calls, peak, bytes) = counted(|| {
        black_box(call)(
            black_box(&words),
            black_box(depth),
            black_box(stride),
            black_box(mode),
        )
    });
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        total = total.wrapping_add(black_box(call)(
            black_box(&words),
            black_box(depth),
            black_box(stride),
            black_box(mode),
        ));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},0,{first},{total}");
}
