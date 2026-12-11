use std::{cmp::Ordering, ffi::c_void, slice};
#[repr(C)]
pub struct OwnedId {
    data: *mut u8,
    len: u64,
    cap: u64,
}
extern "C" {
    #[cfg(count_moves)]
    fn record_compare();
    #[cfg(count_moves)]
    fn record_exchange();
    fn free(p: *mut c_void);
}
impl Drop for OwnedId {
    fn drop(&mut self) {
        unsafe {
            free(self.data.cast());
        }
    }
}
#[repr(C)]
pub struct Row {
    rank: u32,
    identity: OwnedId,
}
#[repr(C)]
pub struct VecAbi {
    data: *mut Row,
    len: u64,
    cap: u64,
}
#[no_mangle]
pub unsafe extern "C" fn rust_prepare(
    input: *mut VecAbi,
    first: usize,
    descending: u8,
    out: *mut u64,
) -> i32 {
    let vec = &mut *input;
    let v = slice::from_raw_parts_mut(vec.data, vec.len as usize);
    assert!(first <= v.len());
    if first == v.len() {
        return 1;
    }
    let compare = |a: &Row, b: &Row| -> Ordering {
        #[cfg(count_moves)]
        record_compare();
        if descending == 0 {
            a.rank.cmp(&b.rank)
        } else {
            b.rank.cmp(&a.rank)
        }
    };
    let mut end = first + 1;
    if end < v.len() {
        let down = compare(&v[end], &v[first]).is_lt();
        end += 1;
        while end < v.len() && compare(&v[end], &v[end - 1]).is_lt() == down {
            end += 1;
        }
        if down {
            let (mut lo, mut hi) = (first, end);
            while hi - lo >= 2 {
                hi -= 1;
                #[cfg(count_moves)]
                record_exchange();
                v.swap(lo, hi);
                lo += 1;
            }
        }
    }
    while end < v.len() && end - first < 32 {
        let mut i = end;
        while i > first && compare(&v[i], &v[i - 1]).is_lt() {
            #[cfg(count_moves)]
            record_exchange();
            v.swap(i - 1, i);
            i -= 1;
        }
        end += 1;
    }
    *out = end as u64;
    0
}
