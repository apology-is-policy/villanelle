#![no_std]
use core::{slice, str};

#[repr(C)]
pub struct Text {
    data: *const u8,
    len: usize,
    capacity: usize,
}

#[repr(C)]
pub struct Span {
    data: *const u8,
    len: usize,
}

impl Text {
    fn text(&self) -> &str {
        // The driver gives both implementations the same valid UTF-8 owner,
        // with a non-null data pointer also for the empty workload.
        unsafe { str::from_utf8_unchecked(slice::from_raw_parts(self.data, self.len)) }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rust_checked(text: &Text, first: usize, end: usize, out: &mut Span) -> i32 {
    if let Some(part) = text.text().get(first..end) {
        *out = Span { data: part.as_ptr(), len: part.len() };
        0
    } else {
        1
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rust_predicate(text: &Text, at: usize, out: &mut u8) -> i32 {
    *out = u8::from(text.text().is_char_boundary(at));
    0
}
