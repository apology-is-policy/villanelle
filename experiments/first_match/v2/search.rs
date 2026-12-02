// The Rust baseline of the v2 comparison: the searches of ../search.rs, one
// function for each, timed over REPETITIONS calls through a function pointer
// hidden by `black_box`, as driver.c times the compiled Villanelle kernel,
// with the same limits.
// Usage: search OPERATION N LIMITS REPETITIONS (LIMITS: a number or `random`)
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

type Search = for<'a> fn(&'a [u32], u32) -> Result<Option<&'a u32>, &'static str>;

fn find(values: &[u32], limit: u32) -> Result<Option<&u32>, &'static str> {
    Ok(values.iter().find(|&&value| value >= limit))
}

fn find_valid(values: &[u32], limit: u32) -> Result<Option<&u32>, &'static str> {
    values
        .iter()
        .find_map(|value| {
            if *value == 127 {
                Some(Err("invalid"))
            } else if *value >= limit {
                Some(Ok(value))
            } else {
                None
            }
        })
        .transpose()
}

fn code(result: Result<Option<&u32>, &'static str>) -> u64 {
    match result {
        Ok(Some(value)) => u64::from(*value) + 1,
        Ok(None) => 0,
        Err(reason) => 1_000_000 + reason.len() as u64,
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let n: u32 = args[1].parse().unwrap();
    let repetitions: usize = args[3].parse().unwrap();
    let limits: Vec<u32> = if args[2] == "random" {
        let mut state: u64 = 1;
        (0..repetitions)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((state >> 33) % (u64::from(n) + 2)) as u32
            })
            .collect()
    } else {
        vec![args[2].parse().unwrap(); repetitions]
    };
    let values: Vec<u32> = (0..n).collect();
    let search: Search = match args[0].as_str() {
        "find" => find,
        "find_valid" => find_valid,
        _ => panic!("unknown operation"),
    };
    let input = values.as_slice();
    #[cfg(allocation_counts)]
    let (first, calls, peak, bytes) = allocations::measure_requests(|| {
        black_box(search)(black_box(input), black_box(limits[0]))
    });
    #[cfg(not(allocation_counts))]
    let (first, calls, peak, bytes) = (
        black_box(search)(black_box(input), black_box(limits[0])),
        0,
        0,
        0,
    );
    let reason = match first {
        Err(reason) => reason,
        Ok(_) => "-",
    };
    let first_code = code(first);
    let mut sum = 0u64;
    let start = Instant::now();
    for &limit in &limits {
        sum = sum.wrapping_add(code(black_box(search)(black_box(input), limit)));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},{first_code},{reason},{sum}");
}
