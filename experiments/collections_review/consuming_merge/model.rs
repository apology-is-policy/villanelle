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

unsafe fn adjacent(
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
        // The public call supplies a fresh, empty scratch vector.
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

// The C driver transfers each independently allocated vector. Its zero-capacity
// header may use null, whereas a Rust Vec uses a nonnull dangling pointer.
unsafe fn take(header: &VecHeader) -> Vec<Row> {
    if header.cap == 0 {
        assert_eq!(header.len, 0);
        Vec::new()
    } else {
        unsafe { Vec::from_raw_parts(header.data, header.len, header.cap) }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_combine(
    left: &VecHeader,
    right: &VecHeader,
    down: &bool,
    out: &mut VecHeader,
) -> i32 {
    let mut values = unsafe { take(left) };
    let mut other = unsafe { take(right) };
    let middle = values.len();
    if values.is_empty() && !other.is_empty() {
        // An empty left vector can take the right allocation intact.
        values = other;
    } else {
        #[cfg(measure_counts)]
        unsafe {
            joined(other.len());
        }
        values.append(&mut other);
        drop(other);
    }
    let mut scratch = VecHeader {
        data: ptr::null_mut(),
        len: 0,
        cap: 0,
    };
    let end = values.len();
    let mut joined_values = VecHeader {
        data: if values.capacity() == 0 {
            ptr::null_mut()
        } else {
            values.as_mut_ptr()
        },
        len: end,
        cap: values.capacity(),
    };
    unsafe {
        adjacent(&mut joined_values, &mut scratch, 0, middle, end, down);
    }
    if scratch.cap > 0 {
        unsafe {
            drop(Vec::from_raw_parts(
                scratch.data.cast::<MaybeUninit<Row>>(),
                0,
                scratch.cap,
            ));
        }
    }
    std::mem::forget(values);
    *out = joined_values;
    0
}

#[cfg(measure_counts)]
unsafe extern "C" {
    fn joined(n: usize);
}
