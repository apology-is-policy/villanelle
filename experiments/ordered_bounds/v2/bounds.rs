// The Rust baseline of the v2 comparison: the queries of ../bounds.rs, timed
// over REPETITIONS calls through a function pointer hidden by `black_box`, as
// driver.c times the compiled Villanelle kernel, with the same needles.
// `library_lower_bound` is compared with the same query as `lower_bound`.
// Usage: bounds OPERATION N NEEDLES REPETITIONS (NEEDLES: a number or `random`)
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

type Query = fn(&[u32], u32) -> (usize, Option<u32>);
fn lower(values: &[u32], needle: u32) -> (usize, Option<u32>) {
    (values.partition_point(|x| *x < needle), None)
}
fn upper(values: &[u32], needle: u32) -> (usize, Option<u32>) {
    (values.partition_point(|x| *x <= needle), None)
}
fn first(values: &[u32], needle: u32) -> (usize, Option<u32>) {
    let index = values.partition_point(|x| *x < needle);
    (index, values.get(index).copied().filter(|x| *x == needle))
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let n: u32 = args[1].parse().unwrap();
    let repetitions: usize = args[3].parse().unwrap();
    let needles: Vec<u32> = if args[2] == "random" {
        let mut state: u64 = 1;
        (0..repetitions)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((state >> 33) % (u64::from(n) / 3 + 2)) as u32
            })
            .collect()
    } else {
        vec![args[2].parse().unwrap(); repetitions]
    };
    let values: Vec<_> = (0..n).map(|i| i / 3).collect();
    let query: Query = match args[0].as_str() {
        "lower_bound" | "library_lower_bound" => lower,
        "upper_bound" => upper,
        "first_equal" => first,
        _ => panic!("unknown operation"),
    };
    let input = values.as_slice();
    #[cfg(allocation_counts)]
    let ((index, value), calls, peak, bytes) = allocations::measure_requests(|| {
        black_box(query)(black_box(input), black_box(needles[0]))
    });
    #[cfg(not(allocation_counts))]
    let ((index, value), calls, peak, bytes) = (
        black_box(query)(black_box(input), black_box(needles[0])),
        0,
        0,
        0,
    );
    let mut sum = 0u64;
    let start = Instant::now();
    for &needle in &needles {
        let (i, v) = black_box(query)(black_box(input), needle);
        sum = sum
            .wrapping_add(i as u64)
            .wrapping_add(v.map_or(0, |v| u64::from(v) + 1));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!(
        "{elapsed:.3},{calls},{peak},{bytes},{index},{},{sum}",
        value.map(i64::from).unwrap_or(-1)
    );
}
