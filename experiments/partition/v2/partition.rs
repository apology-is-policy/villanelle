// The Rust baseline of the v2 comparison: the partition of ../partition.rs,
// timed over REPETITIONS calls through a function pointer hidden by
// `black_box`, each consuming an input made before the timer starts and
// keeping its results, as driver.c times the compiled Villanelle kernel, with
// the same inputs. The results are read and dropped after the timer.
// `collected` gives the values after a zero back in a vector of their own;
// `kept` gives back the rest of the source, as the kernel's `take` does: the
// same algorithm and the same representation.
// Usage: partition collected|kept N STOP VALUES REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant, vec::IntoIter};

type Partitioned<R> = (Vec<u32>, Vec<u32>, Option<u32>, R);

fn collected(values: Vec<u32>, limit: u32) -> Partitioned<Vec<u32>> {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut rest = values.into_iter();
    while let Some(current) = rest.next() {
        if current == 0 {
            return (left, right, Some(current), rest.collect());
        }
        if current < limit {
            left.push(current);
        } else {
            right.push(current);
        }
    }
    (left, right, None, Vec::new())
}

fn kept(values: Vec<u32>, limit: u32) -> Partitioned<IntoIter<u32>> {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut rest = values.into_iter();
    while let Some(current) = rest.next() {
        if current == 0 {
            return (left, right, Some(current), rest);
        }
        if current < limit {
            left.push(current);
        } else {
            right.push(current);
        }
    }
    (left, right, None, Vec::new().into_iter())
}

fn input(n: usize, stop: usize, random: bool, state: &mut u64) -> Vec<u32> {
    let mut values: Vec<u32> = (0..n)
        .map(|i| {
            if random {
                *state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((*state >> 33) % n as u64 + 1) as u32
            } else {
                i as u32 + 1
            }
        })
        .collect();
    if stop < n {
        values[stop] = 0;
    }
    values
}

fn hash(values: &[u32]) -> u64 {
    values.iter().fold(14695981039346656037u64, |h, &value| {
        (h ^ u64::from(value)).wrapping_mul(1099511628211)
    })
}

// As `digest` in driver.c: tag + 3 h(left) + 5 h(right) + 7 current
// + 11 h(remaining), wrapping.
fn digest<R: AsRef<[u32]>>((left, right, current, remaining): &Partitioned<R>) -> u64 {
    u64::from(current.is_some())
        .wrapping_add(hash(left).wrapping_mul(3))
        .wrapping_add(hash(right).wrapping_mul(5))
        .wrapping_add(u64::from(current.unwrap_or(0)).wrapping_mul(7))
        .wrapping_add(hash(remaining.as_ref()).wrapping_mul(11))
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "collected" => run(collected, &args[1..]),
        "kept" => run(kept, &args[1..]),
        _ => panic!("the first argument is collected or kept"),
    }
}

fn run<R: AsRef<[u32]>>(partition_fn: fn(Vec<u32>, u32) -> Partitioned<R>, args: &[String]) {
    let n: usize = args[0].parse().unwrap();
    let stop: usize = args[1].parse().unwrap();
    let random = match args[2].as_str() {
        "random" => true,
        "ascending" => false,
        _ => panic!("VALUES is ascending or random"),
    };
    let repetitions: usize = args[3].parse().unwrap();
    assert!(repetitions > 0);
    let limit = n as u32 / 2 + 1;

    let mut state = 1u64;
    let counted_input = input(n, stop, random, &mut state);
    #[cfg(allocation_counts)]
    let (counted, calls, peak, bytes) = allocations::measure_requests(|| {
        black_box(partition_fn)(black_box(counted_input), black_box(limit))
    });
    #[cfg(not(allocation_counts))]
    let (counted, calls, peak, bytes) = (
        black_box(partition_fn)(black_box(counted_input), black_box(limit)),
        0,
        0,
        0,
    );

    let mut state = 1u64;
    let mut inputs: Vec<Vec<u32>> = (0..repetitions)
        .map(|_| input(n, stop, random, &mut state))
        .collect();
    let mut results: Vec<Partitioned<R>> = Vec::with_capacity(repetitions);
    // Its pages are touched before the timer, as the driver's are.
    // SAFETY: the bytes are within the capacity, and no element is read.
    unsafe { results.as_mut_ptr().write_bytes(0xff, repetitions) };
    let start = Instant::now();
    for values in inputs.iter_mut() {
        let values = std::mem::take(values);
        results.push(black_box(partition_fn)(values, black_box(limit)));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    drop(inputs);

    let sum = results
        .iter()
        .fold(0u64, |sum, result| sum.wrapping_add(digest(result)));
    let first = &results[0];
    assert_eq!(digest(&counted), digest(first));
    println!(
        "{elapsed:.3},{calls},{peak},{bytes},{},{},{},{},{},{sum}",
        u8::from(first.2.is_some()),
        first.0.len(),
        first.1.len(),
        first.3.as_ref().len(),
        first.2.unwrap_or(0),
    );
}
