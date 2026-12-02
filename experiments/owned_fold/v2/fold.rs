// The Rust baseline of the v2 comparison: the fold of ../fold.rs, returning
// an enum of the four ends where ../fold.rs returns a static reason with the
// total (the Rails control names the end by its alternative), timed over
// REPETITIONS calls through a function pointer hidden by `black_box`, as
// driver.c times the compiled Villanelle kernel, with the same targets.
// Usage: fold N FIRST SECOND ZERO_AT TARGETS REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

#[derive(Clone, Copy)]
enum End {
    Exhausted(u32),
    Reached(u32),
    Offline(u32),
    Overflow(u32),
}

fn fold(weights: &[u32], target: u32) -> End {
    let mut state = 0u32;
    for &weight in weights {
        if weight == 0 {
            return End::Offline(state);
        }
        let Some(next) = state.checked_add(weight) else {
            return End::Overflow(state);
        };
        state = next;
        if state >= target {
            return End::Reached(state);
        }
    }
    End::Exhausted(state)
}

fn code(end: End) -> (u64, u32) {
    match end {
        End::Exhausted(total) => (0, total),
        End::Reached(total) => (1, total),
        End::Offline(total) => (2, total),
        End::Overflow(total) => (3, total),
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let n: usize = args[0].parse().unwrap();
    let first: u32 = args[1].parse().unwrap();
    let second: u32 = args[2].parse().unwrap();
    let zero_at: usize = args[3].parse().unwrap();
    let repetitions: usize = args[5].parse().unwrap();
    let targets: Vec<u32> = if args[4] == "random" {
        let mut state: u64 = 1;
        (0..repetitions)
            .map(|_| {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((state >> 33) % (n as u64 + 1) + 1) as u32
            })
            .collect()
    } else {
        vec![args[4].parse().unwrap(); repetitions]
    };
    let mut weights = vec![1u32; n];
    if n > 0 && first != 0 {
        weights[0] = first;
    }
    if n > 1 && second != 0 {
        weights[1] = second;
    }
    if zero_at < n {
        weights[zero_at] = 0;
    }
    let fold_fn: fn(&[u32], u32) -> End = fold;
    let input = weights.as_slice();
    #[cfg(allocation_counts)]
    let (end, calls, peak, bytes) = allocations::measure_requests(|| {
        black_box(fold_fn)(black_box(input), black_box(targets[0]))
    });
    #[cfg(not(allocation_counts))]
    let (end, calls, peak, bytes) = (
        black_box(fold_fn)(black_box(input), black_box(targets[0])),
        0,
        0,
        0,
    );
    let (first_tag, first_total) = code(end);
    let mut sum = 0u64;
    let start = Instant::now();
    for &target in &targets {
        let (tag, total) = code(black_box(fold_fn)(black_box(input), target));
        sum = sum.wrapping_add(4 * u64::from(total) + tag);
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},{first_tag},{first_total},{sum}");
}
