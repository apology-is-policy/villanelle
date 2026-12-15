// The Rust baseline of validate.rails: `std::str::from_utf8` on the same
// bytes, timed as driver.c times the compiled Villanelle kernel. A call
// gives the number of the bytes where they are text, or `valid_up_to` of
// the error.
// Usage: validate PATTERN SIZE REPETITIONS
#[cfg(allocation_counts)]
#[path = "../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

#[inline(never)]
fn validate(bytes: &[u8]) -> Result<usize, usize> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(text.len()),
        Err(error) => Err(error.valid_up_to()),
    }
}

fn fill(size: usize, pattern: &str) -> Vec<u8> {
    let mut out = vec![0u8; size];
    let mut state = 1729u64;
    let mut n = 0;
    while n < size {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let r = state >> 33;
        let mut width = match pattern {
            "latin" => {
                if r % 8 == 0 {
                    2
                } else {
                    1
                }
            }
            "cjk" => 3,
            "emoji" => 4,
            "mixed" => 1 + (r % 4) as usize,
            _ => 1,
        };
        if width > size - n {
            width = 1;
        }
        match width {
            1 => out[n] = (0x20 + (r >> 8) % 95) as u8,
            2 => {
                out[n] = 0xC3;
                out[n + 1] = (0x80 + (r >> 8) % 64) as u8;
            }
            3 => {
                out[n] = (0xE4 + (r >> 8) % 5) as u8;
                out[n + 1] = (0x80 + (r >> 16) % 64) as u8;
                out[n + 2] = (0x80 + (r >> 24) % 64) as u8;
            }
            _ => {
                out[n] = 0xF0;
                out[n + 1] = 0x9F;
                out[n + 2] = (0x98 + (r >> 8) % 4) as u8;
                out[n + 3] = (0x80 + (r >> 16) % 64) as u8;
            }
        }
        n += width;
    }
    if pattern == "late" && size > 0 {
        out[size - 1] = 0xFF;
    }
    out
}

#[cfg(allocation_counts)]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    allocations::measure_requests(f)
}

#[cfg(not(allocation_counts))]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn number(result: Result<usize, usize>) -> (u64, u64) {
    match result {
        Ok(n) => (0, n as u64),
        Err(at) => (1, at as u64),
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let pattern = args[0].as_str();
    assert!(
        ["ascii", "latin", "cjk", "emoji", "mixed", "late"].contains(&pattern),
        "PATTERN is ascii, latin, cjk, emoji, mixed or late"
    );
    let size: usize = args[1].parse().unwrap();
    let repetitions: u64 = args[2].parse().unwrap();
    assert!(repetitions > 0);
    let bytes = fill(size, pattern);
    let call: fn(&[u8]) -> Result<usize, usize> = black_box(validate);

    let (one, calls, peak, requested) = counted(|| call(black_box(&bytes)));
    let (counted_tag, counted_number) = number(one);

    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        let (tag, n) = number(call(black_box(&bytes)));
        total = total.wrapping_add(tag + n);
    }
    let elapsed = start.elapsed().as_nanos() as f64;
    println!(
        "{:.3},{calls},{peak},{requested},{counted_tag},{counted_number},{total}",
        elapsed / repetitions as f64
    );
}
