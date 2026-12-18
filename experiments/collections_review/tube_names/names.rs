#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

type Index = BTreeMap<String, usize>;

struct Input {
    names: Vec<String>,
    order: Vec<usize>,
    queries: Vec<String>,
    index: Index,
}

fn index(input: &Input) -> Index {
    let mut map = Index::new();
    for &slot in &input.order {
        assert!(map.insert(input.names[slot].clone(), slot).is_none());
    }
    map
}

fn build(input: &Input) -> u64 {
    black_box(index(input)).len() as u64
}

fn digest(input: &Input, find: impl Fn(&str) -> Option<usize>) -> u64 {
    input.queries.iter().fold(0u64, |sum, key| {
        sum.wrapping_mul(257)
            .wrapping_add(find(key).map_or(0, |i| i as u64 + 1))
    })
}

fn scan(input: &Input) -> u64 {
    digest(input, |key| {
        input
            .order
            .iter()
            .copied()
            .find(|&slot| input.names[slot] == key)
    })
}

fn tree(input: &Input) -> u64 {
    digest(input, |key| input.index.get(key).copied())
}

fn front(input: &Input) -> u64 {
    let slot = input.order[0];
    let name = &input.names[slot];
    digest(input, |key| {
        if key == name {
            Some(slot)
        } else {
            input.index.get(key).copied()
        }
    })
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let call: fn(&Input) -> u64 = match args[0].as_str() {
        "scan" => scan,
        "tree" => tree,
        "front" => front,
        "build" => build,
        _ => panic!("expected scan, tree, front or build"),
    };
    let n: usize = args[1].parse().unwrap();
    let mode: usize = args[2].parse().unwrap();
    let times: usize = args[3].parse().unwrap();
    assert!(n % 17 != 0 && n <= 4096 && mode <= 2 && times > 0);
    let tube = |i: usize| {
        let width = if mode == 2 { 199 } else { 5 + i % 5 };
        format!("t{i:0width$}")
    };
    let mut state = 1729u64;
    let mut input = Input {
        names: (0..n).map(tube).collect(),
        order: (0..n).map(|i| i * 17 % n).collect(),
        queries: (0..2048)
            .map(|i| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let word = (state >> 32) as usize;
                let id = (word >> 2) % n + if word % 4 == 0 { n } else { 0 };
                tube(if mode == 1 && i % 16 != 0 { 0 } else { id })
            })
            .collect(),
        index: Index::new(),
    };
    if matches!(args[0].as_str(), "tree" | "front") {
        input.index = index(&input);
    }
    let run = || black_box(call)(black_box(&input));
    #[cfg(allocation_counts)]
    let (first, calls, peak, requested) = allocations::measure_requests(run);
    #[cfg(allocation_counts)]
    assert_eq!(allocations::measure(run), (first, calls, peak));
    #[cfg(not(allocation_counts))]
    let (first, calls, peak, requested) = (run(), 0, 0, 0);
    let start = Instant::now();
    let mut total = 0u64;
    for _ in 0..times {
        total = total.wrapping_add(run());
    }
    let elapsed = start.elapsed().as_nanos() as f64 / times as f64;
    println!("{elapsed:.3},{calls},{peak},{requested},0,{first},{total}");
}
