// Same 64-bit C ABI as probe.rails. Each identity owns its C-allocated string.
// The comparator borrows the row. Its parameters and the string never escape.
use std::{cmp::Ordering, ffi::c_char, ffi::c_void, ptr, slice};

#[repr(C)]
pub struct OwnedString {
    data: *mut c_char,
    len: usize,
    capacity: usize,
}
unsafe extern "C" {
    fn free(p: *mut c_void);
}
impl Drop for OwnedString {
    fn drop(&mut self) {
        if self.capacity != 0 {
            unsafe { free(self.data.cast()) };
        }
    }
}
#[repr(C)]
pub struct Row {
    rank: u32,
    id: OwnedString,
}
#[repr(C)]
pub struct Rows {
    data: *const Row,
    len: usize,
}
unsafe fn values<'a>(rows: *const Rows) -> &'a [Row] {
    let descriptor = unsafe { &*rows };
    unsafe { slice::from_raw_parts(descriptor.data, descriptor.len) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_lower(
    rows: *const Rows,
    needle: *const Row,
    position: *mut usize,
) -> i32 {
    let xs = unsafe { values(rows) };
    let key = unsafe { (*needle).rank };
    let i = xs.partition_point(|r| r.rank.cmp(&key) == Ordering::Less);
    unsafe { position.write(i) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_upper(
    rows: *const Rows,
    needle: *const Row,
    position: *mut usize,
) -> i32 {
    let xs = unsafe { values(rows) };
    let key = unsafe { (*needle).rank };
    let i = xs.partition_point(|r| r.rank.cmp(&key) != Ordering::Greater);
    unsafe { position.write(i) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_first(
    rows: *const Rows,
    needle: *const Row,
    index: *mut usize,
    item: *mut *const Row,
    missing: *mut usize,
) -> i32 {
    let xs = unsafe { values(rows) };
    let key = unsafe { (*needle).rank };
    let i = xs.partition_point(|r| r.rank.cmp(&key) == Ordering::Less);
    if let Some(row) = xs.get(i).filter(|r| r.rank.cmp(&key) == Ordering::Equal) {
        unsafe {
            index.write(i);
            item.write(ptr::from_ref(row))
        };
        0
    } else {
        unsafe { missing.write(i) };
        1
    }
}

// Source-level control on the same rustc. Match the size and base recurrences
// without asking the standard library how to lower an unpredictable selection.
fn plain(xs: &[Row], key: u32, upper: bool) -> usize {
    let mut size = xs.len();
    if size == 0 {
        return 0;
    }
    let mut base = 0;
    while size > 1 {
        let half = size / 2;
        let mid = base + half;
        // The range invariant establishes mid < xs.len(), as in the two
        // checked languages. Isolate that proof from the machine comparison.
        let rank = unsafe { xs.get_unchecked(mid) }.rank;
        let advance = if upper { rank <= key } else { rank < key };
        base = if advance { mid } else { base };
        size -= half;
    }
    let final_rank = unsafe { xs.get_unchecked(base) }.rank;
    base + usize::from(if upper {
        final_rank <= key
    } else {
        final_rank < key
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_lower(
    rows: *const Rows,
    needle: *const Row,
    position: *mut usize,
) -> i32 {
    unsafe { position.write(plain(values(rows), (*needle).rank, false)) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_upper(
    rows: *const Rows,
    needle: *const Row,
    position: *mut usize,
) -> i32 {
    unsafe { position.write(plain(values(rows), (*needle).rank, true)) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn plain_first(
    rows: *const Rows,
    needle: *const Row,
    index: *mut usize,
    item: *mut *const Row,
    missing: *mut usize,
) -> i32 {
    let xs = unsafe { values(rows) };
    let key = unsafe { (*needle).rank };
    let i = plain(xs, key, false);
    if let Some(row) = xs.get(i).filter(|r| r.rank == key) {
        unsafe {
            index.write(i);
            item.write(ptr::from_ref(row))
        };
        0
    } else {
        unsafe { missing.write(i) };
        1
    }
}
