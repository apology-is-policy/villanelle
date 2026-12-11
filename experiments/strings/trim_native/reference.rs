use std::{ffi::c_void, ptr, slice, str};

#[repr(C)]
pub struct Text {
    data: *const u8,
    len: usize,
    cap: usize,
}

unsafe extern "C" {
    fn malloc(bytes: usize) -> *mut c_void;
}

// The public string ABI supplies valid UTF-8. Match its result representation:
// an owned copy with a trailing NUL for nonempty results, an empty descriptor otherwise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_stripped(source: &Text, output: &mut Text) -> i32 {
    let utf8 = unsafe { str::from_utf8_unchecked(slice::from_raw_parts(source.data, source.len)) };
    let bytes = utf8.trim().as_bytes();
    if bytes.is_empty() {
        *output = Text {
            data: ptr::null(),
            len: 0,
            cap: 0,
        };
    } else {
        let cap = bytes.len() + 1;
        let data = unsafe { malloc(cap) }.cast::<u8>();
        if data.is_null() {
            std::process::abort();
        }
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            data.add(bytes.len()).write(0);
        }
        *output = Text {
            data,
            len: bytes.len(),
            cap,
        };
    }
    0
}
