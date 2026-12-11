use std::{hint::black_box, time::Instant};

#[repr(C)]
pub struct Text {
    data: *const u8,
    len: usize,
    capacity: usize,
}

type Walk = unsafe extern "C" fn(*const Text, *mut u64) -> i32;

extern "C" {
    fn walk_before(t: *const Text, out: *mut u64) -> i32;
    fn walk_after(t: *const Text, out: *mut u64) -> i32;
    fn counted_before(t: *const Text, out: *mut u64) -> i32;
    fn counted_after(t: *const Text, out: *mut u64) -> i32;
    static mut counters_before: [u64; 6];
    static mut counters_after: [u64; 6];
}

#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn rust_digest(t: *const Text, out: *mut u64) -> i32 {
    let c = &*t;
    let s = std::str::from_utf8_unchecked(std::slice::from_raw_parts(c.data, c.len));
    *out = s.char_indices().fold(0u64, |acc, (i, ch)| {
        acc.wrapping_add(i as u64).wrapping_add(ch as u64 * 65537)
    });
    0
}

fn once(w: Walk, s: &str) -> u64 {
    let mut digest = u64::MAX;
    let t = Text {
        data: s.as_ptr(),
        len: s.len(),
        capacity: 0,
    };
    assert_eq!(unsafe { w(&t, &mut digest) }, 0);
    digest
}

fn main() {
    let mut state = 1u64;
    let mut random = String::new();
    for _ in 0..65536 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if let Some(ch) = char::from_u32((state % 0x110000) as u32) {
            random.push(ch);
        }
    }
    let inputs = [
        ("ascii", "render page 123\0;".repeat(8192)),
        ("two", "λΘé".repeat(32768)),
        ("three", "봄中한".repeat(32768)),
        ("four", "🦊\u{10ffff}🧭🌌".repeat(24576)),
        ("mixed", "봄 aé🦊e\u{301}\0Σ".repeat(8192)),
        ("random", random),
        ("all", (0..=0x10ffff).filter_map(char::from_u32).collect()),
        ("empty", String::new()),
    ];
    let order = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
        [1, 0, 2],
        [0, 2, 1],
    ];
    let methods: [Walk; 3] = [walk_before, walk_after, rust_digest];
    let labels = ["before", "after", "rust"];
    for (name, s) in inputs {
        let mut digest = 0u64;
        let mut offset = 0u64;
        let mut counts = [0u64; 6];
        counts[5] = 1;
        for ch in s.chars() {
            digest = digest.wrapping_add(offset).wrapping_add(ch as u64 * 65537);
            let width = ch.len_utf8();
            offset += width as u64;
            for x in &mut counts[..width] {
                *x += 1;
            }
            counts[4] += 1;
        }
        assert_eq!(offset, s.len() as u64);
        for f in methods {
            assert_eq!(once(f, &s), digest);
        }
        let (measured_before, measured_after) = unsafe {
            counters_before = [0; 6];
            counters_after = [0; 6];
            assert_eq!(once(counted_before, &s), digest);
            assert_eq!(once(counted_after, &s), digest);
            (counters_before, counters_after)
        };
        assert_eq!(measured_before, counts);
        assert_eq!(measured_after, counts);
        println!(
            "work,{name},{},{digest},{},{},{},{},{},{}",
            s.len(),
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            counts[4],
            counts[5]
        );
        if name == "empty" || name == "all" {
            continue;
        }
        let reps = 48;
        for round in 0..24 {
            for m in order[round % 6] {
                let w = black_box(methods[m]);
                let start = Instant::now();
                let mut sum = 0u64;
                for _ in 0..reps {
                    sum = sum.wrapping_add(once(w, black_box(&s)));
                }
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(black_box(sum), digest.wrapping_mul(reps));
                if round >= 6 {
                    println!(
                        "timing,{name},{round},{},{elapsed},{reps},{}",
                        labels[m], counts[4]
                    );
                }
            }
        }
    }
}
