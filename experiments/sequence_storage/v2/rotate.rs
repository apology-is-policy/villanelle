// The Rust baseline of the v2 comparison, timed over REPETITIONS calls through
// a function pointer hidden by `black_box`, each consuming an input made
// before the timer starts and keeping its result, as driver.c times the
// compiled Villanelle kernel, with the same inputs. The results are read and
// dropped after the timer. `flat` is the rotation of ../rotate.rs
// (`split_off` and `extend`); `same` is the algorithm of `rotate` in
// rotate.rails, that of the corpus library, written in Rust: the prefix
// pushed one value at a time from the input's iterator, the rest of the
// input kept as the suffix, and each value of the prefix pushed onto it.
// Usage: rotate flat|same N REPETITIONS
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

fn rotate_same(values: Vec<u32>, at: usize) -> Vec<u32> {
    // `split_at`: an index past the end returns the values (none here, since
    // `at` is n / 3), and the end itself splits off nothing.
    if at >= values.len() {
        return values;
    }
    // `split_prefix`: `take` and `push` until the prefix holds `at` values;
    // the rest of the input is the suffix.
    let mut rest = values.into_iter();
    let mut prefix = Vec::new();
    while prefix.len() < at {
        prefix.push(rest.next().unwrap());
    }
    // `join(suffix, prefix)`: each value of the prefix pushed onto the suffix.
    let mut result: Vec<u32> = rest.collect();
    for value in prefix {
        result.push(value);
    }
    result
}

// As `digest` in driver.c: FNV-1a over the values in order.
fn digest(values: &[u32]) -> u64 {
    values.iter().fold(14695981039346656037u64, |h, &value| {
        (h ^ u64::from(value)).wrapping_mul(1099511628211)
    })
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let rotate_fn: fn(Vec<u32>, usize) -> Vec<u32> = match args[0].as_str() {
        "flat" => rotate,
        "same" => rotate_same,
        _ => panic!("OPERATION is flat or same"),
    };
    let n: usize = args[1].parse().unwrap();
    let repetitions: usize = args[2].parse().unwrap();
    assert!(repetitions > 0);
    let at = n / 3;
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
    // Its pages are touched before the timer, as the driver's are.
    // SAFETY: the bytes are within the capacity, and no element is read.
    unsafe { results.as_mut_ptr().write_bytes(0xff, repetitions) };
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
