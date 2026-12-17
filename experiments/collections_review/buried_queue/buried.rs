#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{
    collections::{BTreeMap, VecDeque},
    hint::black_box,
    time::Instant,
};

const CHURN: usize = 16384;

#[derive(Clone, Copy)]
struct Link {
    prev: usize,
    next: usize,
}

fn node(k: usize, live: usize) -> Link {
    Link {
        prev: if k == 0 { live - 1 } else { k - 1 },
        next: if k + 1 == live { 0 } else { k + 1 },
    }
}

fn choose(word: u32, i: usize, every: usize, live: usize, spare: usize, head: usize) -> usize {
    if every == 0 || i % every != 0 {
        return head;
    }
    let slot = word as usize % live;
    if slot == spare {
        live
    } else {
        slot
    }
}

fn fold(sum: u64, slot: usize) -> u64 {
    sum.wrapping_mul(257).wrapping_add(slot as u64)
}

fn dense(words: &[u32], live: usize, slots: usize, every: usize) -> u64 {
    let mut links = Vec::new();
    for k in 0..slots {
        links.push(node(k, live));
    }
    let (mut head, mut spare, mut sum) = (0, live, 0);
    for (i, &word) in words.iter().enumerate() {
        let slot = choose(word, i, every, live, spare, head);
        if live == 1 {
            links[spare] = Link {
                prev: spare,
                next: spare,
            };
            head = spare;
        } else {
            let Link { prev, next } = links[slot];
            links[prev].next = next;
            links[next].prev = prev;
            if head == slot {
                head = next;
            }
            let tail = links[head].prev;
            links[spare] = Link {
                prev: tail,
                next: head,
            };
            links[tail].next = spare;
            links[head].prev = spare;
        }
        sum = fold(sum, slot);
        spare = slot;
    }
    let mut at = head;
    for _ in 0..live {
        sum = fold(sum, at);
        at = links[at].next;
    }
    assert_eq!(at, head);
    sum
}

fn sparse(words: &[u32], live: usize, _slots: usize, every: usize) -> u64 {
    let mut links = BTreeMap::new();
    for k in 0..live {
        assert!(links.insert(k, node(k, live)).is_none());
    }
    let (mut head, mut spare, mut sum) = (0, live, 0);
    for (i, &word) in words.iter().enumerate() {
        let slot = choose(word, i, every, live, spare, head);
        let Link { prev, next } = links.remove(&slot).unwrap();
        if live == 1 {
            assert!(links
                .insert(
                    spare,
                    Link {
                        prev: spare,
                        next: spare
                    }
                )
                .is_none());
            head = spare;
        } else {
            links.get_mut(&prev).unwrap().next = next;
            links.get_mut(&next).unwrap().prev = prev;
            if head == slot {
                head = next;
            }
            let tail = links[&head].prev;
            assert!(links
                .insert(
                    spare,
                    Link {
                        prev: tail,
                        next: head
                    }
                )
                .is_none());
            links.get_mut(&tail).unwrap().next = spare;
            links.get_mut(&head).unwrap().prev = spare;
        }
        sum = fold(sum, slot);
        spare = slot;
    }
    let mut at = head;
    for _ in 0..live {
        sum = fold(sum, at);
        at = links[&at].next;
    }
    assert_eq!(at, head);
    sum
}

fn ring(words: &[u32], live: usize, _slots: usize, every: usize) -> u64 {
    let mut q = VecDeque::new();
    for k in 0..live {
        q.push_back(k);
    }
    let (mut spare, mut sum) = (live, 0);
    for (i, &word) in words.iter().enumerate() {
        let slot = choose(word, i, every, live, spare, q[0]);
        if slot == q[0] {
            q.pop_front().unwrap();
        } else {
            let at = q.iter().position(|&s| s == slot).unwrap();
            q.remove(at).unwrap();
        }
        q.push_back(spare);
        sum = fold(sum, slot);
        spare = slot;
    }
    q.into_iter().fold(sum, fold)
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
        "dense" => dense,
        "ring" => ring,
        "sparse" => sparse,
        _ => panic!("expected dense, ring or sparse"),
    };
    let depth: usize = args[1].parse().unwrap();
    let slots: usize = args[2].parse().unwrap();
    let every: usize = args[3].parse().unwrap();
    let repetitions: usize = args[4].parse().unwrap();
    assert!(depth > 0 && depth < slots && slots <= 8192);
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
            black_box(slots),
            black_box(every),
        )
    });
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        total = total.wrapping_add(black_box(call)(
            black_box(&words),
            black_box(depth),
            black_box(slots),
            black_box(every),
        ));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},0,{first},{total}");
}
