use std::hint::black_box;
use std::time::Instant;
#[inline(never)]
fn fib(n: u32, out: &mut u64) -> i32 {
    if n < 2 { *out = 1; return 0; }
    let (mut x, mut y) = (0, 0);
    fib(n - 1, &mut x);
    fib(n - 2, &mut y);
    *out = x.saturating_add(y);
    0
}
#[inline(never)]
fn down(n: u64, out: &mut u64) -> i32 {
    if n == 0 { *out = 7; return 0; }
    let mut v = 0;
    down(n - 1, &mut v);
    *out = v;
    0
}
fn main() {
    let k = std::env::args().nth(1).unwrap();
    let (mut sum, mut v) = (0u64, 0u64);
    let f: fn(u32, &mut u64) -> i32 = black_box(fib);
    let d: fn(u64, &mut u64) -> i32 = black_box(down);
    let t = Instant::now();
    let ns = if k == "down" {
        for _ in 0..2000 { d(black_box(10000), &mut v); sum += v; }
        t.elapsed().as_nanos() as f64 / (2000.0 * 10001.0)
    } else {
        for _ in 0..50 { f(black_box(27), &mut v); sum += v; }
        t.elapsed().as_nanos() as f64 / (50.0 * 635621.0)
    };
    println!("{ns:.4} {sum}");
}
