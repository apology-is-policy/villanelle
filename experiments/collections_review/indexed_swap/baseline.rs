use std::ffi::c_void;
use std::slice;

#[repr(C)]
struct OwnedString {
    data: *mut u8,
    len: usize,
    capacity: usize,
}

unsafe extern "C" {
    fn free(block: *mut c_void);
}

impl Drop for OwnedString {
    fn drop(&mut self) {
        unsafe { free(self.data.cast()) }
    }
}

#[repr(C)]
struct Row {
    rank: u64,
    id: OwnedString,
}

#[repr(C)]
pub struct Vector {
    data: *mut Row,
    len: usize,
    capacity: usize,
}

// The host supplies a uniquely borrowed initialized slice on each call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_checked_swap(vector: &mut Vector, left: usize, right: usize) -> i32 {
    if left >= vector.len || right >= vector.len {
        return 1;
    }
    if left != right {
        let values = unsafe { slice::from_raw_parts_mut(vector.data, vector.len) };
        values.swap(left, right);
    }
    0
}
