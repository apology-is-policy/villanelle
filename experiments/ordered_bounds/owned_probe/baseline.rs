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
