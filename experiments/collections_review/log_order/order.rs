#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{
    collections::BTreeMap,
    ffi::{CString, c_char},
    hint::black_box,
    time::Instant,
};

unsafe extern "C" {
    fn prepare(ids: *mut u32, n: u32, stride: u32, order: u32, path: *const c_char);
    fn attempts() -> u64;
    fn finish();
    fn vn2_ext_header(n: u32, version: *mut u32) -> i32;
}

fn read(n: u32) -> Result<Option<u32>, ()> {
    let mut version = 0;
    // The host writes at most one u32 and does not keep the pointer.
    match unsafe { vn2_ext_header(n, &mut version) } {
        0 => Ok(Some(version)),
        1 => Ok(None),
        _ => Err(()),
    }
}

fn add(hash: u64, n: u32, version: u32) -> u64 {
    hash.wrapping_mul(257)
        .wrapping_add(u64::from(n) * 11 + u64::from(version))
}

fn span(input: &[u32]) -> Result<u64, ()> {
    let Some(&first) = input.first() else {
        return Ok(0);
    };
    let (mut low, mut high) = (first, first);
    for &n in input {
        low = low.min(n);
        high = high.max(n);
    }
    let (mut hash, mut hits) = (0, 0);
    for n in low..=high {
        if let Some(version) = read(n)? {
            if hits >= input.len() {
                return Err(());
            }
            hits += 1;
            hash = add(hash, n, version);
        } else if n == high {
            return Err(());
        }
    }
    (hits == input.len()).then_some(hash).ok_or(())
}

fn visit(hash: u64, n: &u32) -> Result<u64, ()> {
    Ok(add(hash, *n, read(*n)?.ok_or(())?))
}

fn vector(input: &[u32]) -> Result<u64, ()> {
    let mut files = Vec::new();
    for &n in input {
        files.push(n);
    }
    #[cfg(unstable_sort)]
    files.sort_unstable();
    #[cfg(not(unstable_sort))]
    files.sort();
    files.iter().try_fold(0, visit)
}

fn tree(input: &[u32]) -> Result<u64, ()> {
    let mut files = BTreeMap::new();
    for &n in input {
        if files.insert(n, 1u8).is_some() {
            return Err(());
        }
    }
    files.keys().try_fold(0, visit)
}

fn main() {
    let a: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(a.len(), 6);
    let method = match a[0].as_str() {
        "span" => span,
        "vector" => vector,
        "tree" => tree,
        _ => panic!("unknown method"),
    };
    let n: u32 = a[1].parse().unwrap();
    let stride = a[2].parse().unwrap();
    let order = a[3].parse().unwrap();
    let times: u32 = a[4].parse().unwrap();
    let path = CString::new(a[5].as_bytes()).unwrap();
    assert!(times > 0 && n <= 4096);
    let mut ids = vec![0; n as usize];
    // Single-threaded. The C host fills n entries, retaining neither pointer.
    unsafe { prepare(ids.as_mut_ptr(), n, stride, order, path.as_ptr()) };
    let run = || black_box(method)(black_box(&ids)).unwrap();
    #[cfg(allocation_counts)]
    let (first, calls, peak, requested) = allocations::measure_requests(run);
    #[cfg(not(allocation_counts))]
    let (first, calls, peak, requested) = (run(), 0, 0, 0);
    let count = unsafe { attempts() };
    let start = Instant::now();
    let mut total = 0u64;
    for _ in 0..times {
        total = total.wrapping_add(run());
    }
    let elapsed = start.elapsed().as_nanos() as f64 / f64::from(times);
    assert_eq!(unsafe { attempts() }, count * (u64::from(times) + 1));
    #[cfg(allocation_counts)]
    assert_eq!(allocations::measure(run), (first, calls, peak));
    unsafe { finish() };
    println!("{elapsed:.3},{calls},{peak},{requested},{count},{first},{total}");
}
