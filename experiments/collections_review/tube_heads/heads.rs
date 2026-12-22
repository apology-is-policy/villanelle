//! Run the same command stream as heads.rails. The input format,
//! timer and allocation windows follow the tube layout experiment.
use std::{hint::black_box, time::Instant};
pub mod directory;
use directory::Table;

#[cfg(allocation_counts)]
pub mod allocations {
    include!("../../ordered_maps/src/allocations.rs");

    pub fn live() -> usize {
        LIVE.load(Relaxed)
    }
}

struct Input {
    layout: u8,
    n: usize,
    stride: usize,
    names: Vec<String>,
    words: Vec<u32>,
}

#[cfg(population)]
mod population;
#[cfg(population)]
use population::one;

#[cfg(not(population))]
fn seed(input: &Input) -> Option<Table> {
    #[cfg(swing)]
    let init = Table::start;
    #[cfg(not(swing))]
    let init = Table::seed;
    init(
        input.layout,
        input.n,
        input.stride,
        &input.names,
        *input.words.first()?,
    )
}

fn mix(x: u64, y: u64) -> u64 {
    x.wrapping_mul(257).wrapping_add(y)
}

#[cfg(not(population))]
fn work(d: &mut Table, input: &Input) -> Option<u64> {
    let mut digest = 0u64;
    let mut triples = input.words.get(1..)?.chunks_exact(3);
    for v in triples.by_ref() {
        #[cfg(swing)]
        let heads = d.event(&input.names, input.layout, v[0], v[1] as usize, v[2])?;
        #[cfg(not(swing))]
        let heads = d.step(&input.names, v[0], v[1] as usize, v[2])?;
        for head in heads {
            if let Some((rank, tie, slot)) = head {
                digest = mix(digest, slot as u64 + 1);
                digest = mix(digest, rank.try_into().ok()?);
                digest = mix(digest, tie);
            } else {
                digest = mix(digest, 0);
            }
        }
    }
    triples.remainder().is_empty().then_some(digest)
}

#[derive(Default)]
struct Cost {
    nanos: u128,
    calls: usize,
    extra: usize,
    requested: usize,
    before: usize,
    after: usize,
}

#[cfg(allocation_counts)]
fn live() -> usize {
    allocations::live()
}

#[cfg(not(allocation_counts))]
fn live() -> usize {
    0
}

fn timed<T>(baseline: usize, f: impl FnOnce() -> T) -> (T, Cost) {
    let before = live() - baseline;
    let start = Instant::now();
    #[cfg(allocation_counts)]
    let (result, calls, extra, requested) = allocations::measure_requests(f);
    #[cfg(not(allocation_counts))]
    let (result, calls, extra, requested) = (f(), 0, 0, 0);
    let nanos = start.elapsed().as_nanos();
    (
        result,
        Cost {
            nanos,
            calls,
            extra,
            requested,
            before,
            after: live() - baseline,
        },
    )
}

#[cfg(not(population))]
fn one(input: &Input, full: bool) -> Option<((u64, u64), Cost)> {
    let baseline = live();
    let result = if full {
        let (pair, cost) = timed(baseline, || {
            let mut d = seed(input)?;
            Some((work(&mut d, input)?, d.finish(&input.names)?))
        });
        (pair?, cost)
    } else {
        let mut d = seed(input)?;
        let (value, cost) = timed(baseline, || work(&mut d, input));
        ((value?, d.finish(&input.names)?), cost)
    };
    assert_eq!(live(), baseline);
    Some(result)
}

fn read(layout: u8, path: &str) -> Input {
    fn word(bytes: &mut &[u8]) -> u32 {
        let (a, b) = bytes.split_at(4);
        *bytes = b;
        u32::from_le_bytes(a.try_into().unwrap())
    }
    let data = std::fs::read(path).unwrap();
    let mut bytes = &data[..];
    let n = word(&mut bytes) as usize;
    let stride = word(&mut bytes) as usize;
    let nn = word(&mut bytes);
    let nw = word(&mut bytes);
    assert!(nn <= 65536 && nw <= 65536);
    let names = (0..nn)
        .map(|_| {
            let len = word(&mut bytes) as usize;
            assert!(len <= 200);
            let (name, rest) = bytes.split_at(len);
            bytes = rest;
            std::str::from_utf8(name).unwrap().to_owned()
        })
        .collect();
    let words = (0..nw).map(|_| word(&mut bytes)).collect();
    assert!(bytes.is_empty());
    Input {
        layout,
        n,
        stride,
        names,
        words,
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let full = match args[2].as_str() {
        "full" => true,
        "work" => false,
        _ => std::process::exit(2),
    };
    let input = read(args[1].parse().unwrap(), &args[3]);
    let repetitions: u32 = args[4].parse().unwrap();
    assert!((1..=100000).contains(&repetitions));
    let mut cost = Cost::default();
    let (mut pair, mut a, mut b, mut ns) = ((0, 0), 0u64, 0u64, 0u128);
    for _ in 0..repetitions {
        let Some(result) = one(black_box(&input), full) else {
            eprintln!("invalid event");
            std::process::exit(1);
        };
        (pair, cost) = black_box(result);
        ns += cost.nanos;
        a = a.wrapping_add(pair.0);
        b = b.wrapping_add(pair.1);
    }
    println!(
        "{:.3},{},{},{},{},{},{a},{b},{},{}",
        ns as f64 / f64::from(repetitions),
        cost.calls,
        cost.extra,
        cost.requested,
        pair.0,
        pair.1,
        cost.before,
        cost.after
    );
}
