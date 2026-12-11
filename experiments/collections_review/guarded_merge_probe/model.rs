use std::{mem::MaybeUninit, ptr};

#[repr(C)]
pub struct VecHeader {
    data: *mut Row,
    len: usize,
    cap: usize,
}
#[repr(C)]
struct StringOwner {
    data: *mut u8,
    len: usize,
    cap: usize,
}
impl Drop for StringOwner {
    fn drop(&mut self) {
        unsafe { drop(Vec::from_raw_parts(self.data, self.len, self.cap)) }
    }
}
#[repr(C)]
pub struct Row {
    rank: u32,
    owner: StringOwner,
}

struct Gap {
    first: *mut Row,
    spare: *mut Row,
    count: usize,
}
impl Drop for Gap {
    fn drop(&mut self) {
        unsafe {
            ptr::copy_nonoverlapping(self.spare, self.first, self.count);
        }
        movement(self.count);
    }
}
#[inline(always)]
fn movement(_rows: usize) {
    #[cfg(measure_counts)]
    unsafe {
        rows_moved(_rows);
    }
}
#[cfg(measure_counts)]
unsafe extern "C" {
    fn rows_moved(n: usize);
    fn compared();
}

#[inline(always)]
unsafe fn after(left: *const Row, right: *const Row, down: bool) -> bool {
    #[cfg(measure_counts)]
    unsafe {
        compared();
    }
    let (a, b) = unsafe { ((*left).rank, (*right).rank) };
    if down { a < b } else { a > b }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_merge(
    values: &mut VecHeader,
    scratch: &mut VecHeader,
    first: usize,
    mid: usize,
    end: usize,
    down: &bool,
) -> i32 {
    let (left, right) = (mid - first, end - mid);
    if left == 0 || right == 0 {
        return 0;
    }
    unsafe {
        // The benchmark supplies empty or reusable owned scratch on both paths.
        if scratch.cap < values.len / 2 {
            let mut work: Vec<MaybeUninit<Row>> = if scratch.cap == 0 {
                Vec::new()
            } else {
                Vec::from_raw_parts(scratch.data.cast(), 0, scratch.cap)
            };
            work.reserve_exact(values.len / 2);
            scratch.data = work.as_mut_ptr().cast();
            scratch.cap = work.capacity();
            std::mem::forget(work);
        }
        let base = values.data.add(first);
        let split = values.data.add(mid);
        let buffer = scratch.data;
        if left <= right {
            ptr::copy_nonoverlapping(base, buffer, left);
            movement(left);
            let mut gap = Gap {
                first: base,
                spare: buffer,
                count: left,
            };
            let mut r = split;
            let limit = values.data.add(end);
            while gap.count != 0 && r != limit {
                if after(gap.spare, r, *down) {
                    ptr::copy_nonoverlapping(r, gap.first, 1);
                    r = r.add(1);
                } else {
                    ptr::copy_nonoverlapping(gap.spare, gap.first, 1);
                    gap.spare = gap.spare.add(1);
                    gap.count -= 1;
                }
                gap.first = gap.first.add(1);
                movement(1);
            }
        } else {
            ptr::copy_nonoverlapping(split, buffer, right);
            movement(right);
            let mut gap = Gap {
                first: split,
                spare: buffer,
                count: right,
            };
            while gap.count != 0 && gap.first != base {
                let l = gap.first.sub(1);
                let r = buffer.add(gap.count - 1);
                let dest = gap.first.add(gap.count - 1);
                if after(l, r, *down) {
                    ptr::copy_nonoverlapping(l, dest, 1);
                    gap.first = l;
                } else {
                    ptr::copy_nonoverlapping(r, dest, 1);
                    gap.count -= 1;
                }
                movement(1);
            }
        }
    }
    0
}
