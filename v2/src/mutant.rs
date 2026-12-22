//! Diagnostic only: the switches of the breaks that `v2/diag/schema.py` writes into the sources.
use std::io::Write;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
const MANY: usize = 6000;
static SEEN: [AtomicBool; MANY] = [const { AtomicBool::new(false) }; MANY];
fn on(n: usize) -> bool {
    static ACTIVE: OnceLock<usize> = OnceLock::new();
    static LOG: OnceLock<Option<String>> = OnceLock::new();
    let active = *ACTIVE.get_or_init(|| {
        std::env::var("VN2_MUT").map_or(0, |t| t.parse().expect("a number"))
    });
    if let Some(log) = LOG.get_or_init(|| std::env::var("VN2_MUT_SEEN").ok())
        && !SEEN[n].swap(true, Relaxed)
    {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(log).expect("the log");
        file.write_all(format!("{n}\n").as_bytes()).expect("a line");
    }
    active == n
}
pub fn flip(n: usize, b: bool) -> bool { b != on(n) }
pub fn keep(n: usize) -> bool { !on(n) }
pub fn off(n: usize) -> bool { on(n) }
pub fn one<T: Default>(n: usize, v: T) -> T { if on(n) { T::default() } else { v } }
