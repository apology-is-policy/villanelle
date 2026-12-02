// The Rust baseline of the v2 comparison: the flat rotation of ../rotate.rs
// (`split_off` and `extend`), timed over REPETITIONS calls through a function
// pointer hidden by `black_box`, each consuming an input made before the
// timer starts and keeping its result, as driver.c times the compiled
// Villanelle kernel, with the same inputs. The results are read and dropped
// after the timer.
// Usage: rotate N REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

fn rotate(values: Vec<u32>, at: usize) -> Vec<u32> {
    let mut first = values;
    let mut rest = first.split_off(at);
    rest.extend(first);
    rest
}

// As `digest` in driver.c: FNV-1a over the values in order.
fn digest(values: &[u32]) -> u64 {
    values.iter().fold(14695981039346656037u64, |h, &value| {
        (h ^ u64::from(value)).wrapping_mul(1099511628211)
    })
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let n: usize = args[0].parse().unwrap();
    let repetitions: usize = args[1].parse().unwrap();
    assert!(repetitions > 0);
    let at = n / 3;
    let rotate_fn: fn(Vec<u32>, usize) -> Vec<u32> = rotate;
    let input = || (0..n as u32).collect::<Vec<u32>>();

    let counted_input = input();
    #[cfg(allocation_counts)]
    let (counted, calls, peak, bytes) = allocations::measure_requests(|| {
        black_box(rotate_fn)(black_box(counted_input), black_box(at))
    });
    #[cfg(not(allocation_counts))]
    let (counted, calls, peak, bytes) = (
        black_box(rotate_fn)(black_box(counted_input), black_box(at)),
        0,
        0,
        0,
    );

    let mut inputs: Vec<Vec<u32>> = (0..repetitions).map(|_| input()).collect();
    let mut results: Vec<Vec<u32>> = Vec::with_capacity(repetitions);
    let start = Instant::now();
    for values in inputs.iter_mut() {
        let values = std::mem::take(values);
        results.push(black_box(rotate_fn)(values, black_box(at)));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    drop(inputs);

    let sum = results
        .iter()
        .fold(0u64, |sum, result| sum.wrapping_add(digest(result)));
    let first = digest(&results[0]);
    assert_eq!(digest(&counted), first);
    println!(
        "{elapsed:.3},{calls},{peak},{bytes},0,{},{first},{sum}",
        results[0].len()
    );
}
