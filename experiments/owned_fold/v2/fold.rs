// The Rust baseline of the v2 comparison: the fold of ../fold.rs, returning
// an enum of the four ends where ../fold.rs returns a static reason with the
// total (the Rails control names the end by its alternative), timed over
// REPETITIONS calls through a function pointer hidden by `black_box`, as
// driver.c times the compiled Villanelle kernel, with the same targets.
// With INTERFACE `slots` the fold is called through the C interface that
// `vn2 emit-c` gives the compiled kernel: the borrowed vector as a slice,
// its data and its length, by reference to those two words (since 10
// December 2026; before, to the three words of the vector), the end as the
// result and the total through the slot of the
// end, which the caller then reads, as driver.c calls it. That measures
// what the interface costs apart from the code of the fold.
// Usage: fold N FIRST SECOND ZERO_AT TARGETS REPETITIONS [slots]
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

/// A shared borrow of a vector as the C interface of `vn2 emit-c` passes it:
/// its data and its length (a slice).
#[repr(C)]
struct Vn2Slice {
    data: *const u32,
    len: usize,
}

type SlotsFn = extern "C" fn(*const Vn2Slice, u32, *mut u32, *mut u32, *mut u32, *mut u32) -> i32;

/// The fold behind the C interface of the compiled kernel.
extern "C" fn fold_slots(
    weights: *const Vn2Slice,
    target: u32,
    exhausted: *mut u32,
    reached: *mut u32,
    offline: *mut u32,
    overflow: *mut u32,
) -> i32 {
    // SAFETY: the caller passes a vector of `len` readings at `data` and
    // four slots it owns.
    unsafe {
        let weights = &*weights;
        let readings = std::slice::from_raw_parts(weights.data, weights.len);
        let (tag, total, slot) = match fold(readings, target) {
            End::Exhausted(total) => (0, total, exhausted),
            End::Reached(total) => (1, total, reached),
            End::Offline(total) => (2, total, offline),
            End::Overflow(total) => (3, total, overflow),
        };
        *slot = total;
        tag
    }
}

/// One fold through `call`, as `fold` in driver.c makes it: the callee
/// writes the slot of the end it takes.
fn fold_through(call: SlotsFn, weights: &Vn2Slice, target: u32) -> (u64, u32) {
    let mut outs = [0u32; 4];
    let p = outs.as_mut_ptr();
    // SAFETY: the four pointers are to the elements of `outs`.
    let tag = unsafe { call(weights, target, p, p.add(1), p.add(2), p.add(3)) };
    assert!((0..4).contains(&tag));
    (tag as u64, outs[tag as usize])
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
    if args.get(6).map(String::as_str) == Some("slots") {
        return through_slots(&weights, &targets);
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

/// The timing of `main` with the fold called through the C interface.
fn through_slots(weights: &[u32], targets: &[u32]) {
    let vector = Vn2Slice {
        data: weights.as_ptr(),
        len: weights.len(),
    };
    let slots_fn: SlotsFn = fold_slots;
    #[cfg(allocation_counts)]
    let ((first_tag, first_total), calls, peak, bytes) = allocations::measure_requests(|| {
        fold_through(
            black_box(slots_fn),
            black_box(&vector),
            black_box(targets[0]),
        )
    });
    #[cfg(not(allocation_counts))]
    let ((first_tag, first_total), calls, peak, bytes) = (
        fold_through(
            black_box(slots_fn),
            black_box(&vector),
            black_box(targets[0]),
        ),
        0,
        0,
        0,
    );
    let mut sum = 0u64;
    let start = Instant::now();
    for &target in targets {
        let (tag, total) = fold_through(black_box(slots_fn), black_box(&vector), target);
        sum = sum.wrapping_add(4 * u64::from(total) + tag);
    }
    let elapsed = start.elapsed().as_nanos() as f64 / targets.len() as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},{first_tag},{first_total},{sum}");
}
