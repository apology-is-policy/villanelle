use std::{cmp::Ordering, mem::MaybeUninit, ptr};

// The C driver owns every allocation of the input, including a distinct string
// for every row. The three operations return the input ownership to that driver.
#[repr(C)]
struct Owner {
    data: *mut u8,
    len: usize,
    cap: usize,
}
impl Drop for Owner {
    fn drop(&mut self) {
        unsafe { drop(Vec::from_raw_parts(self.data, self.len, self.cap)) }
    }
}
#[repr(C)]
struct Row {
    rank: u32,
    owner: Owner,
}
#[repr(C)]
pub struct Header {
    data: *mut Row,
    len: usize,
    cap: usize,
}

#[cfg(traffic)]
unsafe extern "C" {
    fn bench_compared();
    fn bench_rows(n: usize);
    fn bench_stack(n: usize);
    fn bench_scratch(n: usize);
}

#[inline(always)]
fn compare(left: &Row, right: &Row, down: bool) -> Ordering {
    #[cfg(traffic)]
    unsafe {
        bench_compared()
    }
    #[cfg(equality_first)]
    {
        if left.rank == right.rank {
            Ordering::Equal
        } else if (down && left.rank > right.rank) || (!down && left.rank < right.rank) {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }
    #[cfg(not(equality_first))]
    {
        let order = left.rank.cmp(&right.rank);
        if down { order.reverse() } else { order }
    }
}

#[inline(always)]
fn written(_n: usize) {
    #[cfg(traffic)]
    unsafe {
        bench_rows(_n)
    }
}

fn prepare(rows: &mut [Row], first: usize, down: bool) -> usize {
    let second = first + 1;
    if second == rows.len() {
        return second;
    }
    let descending = compare(&rows[second], &rows[first], down).is_lt();
    let mut end = second + 1;
    while end < rows.len() && compare(&rows[end], &rows[end - 1], down).is_lt() == descending {
        end += 1;
    }
    if descending {
        rows[first..end].reverse();
        written(2 * ((end - first) / 2));
    }
    let limit = rows.len().min(first + 32);
    while end < limit {
        let mut i = end;
        while i > first && compare(&rows[i], &rows[i - 1], down).is_lt() {
            rows.swap(i - 1, i);
            written(2);
            i -= 1;
        }
        end += 1;
    }
    end
}

fn power(first: usize, mid: usize, end: usize, len: usize) -> usize {
    // Overflow-free midpoint arithmetic as in the public Rails module.
    let other = len - mid;
    let (mut a, mut b) = if first >= other {
        (first - other, end - other)
    } else if end >= other {
        return 1;
    } else {
        (first + mid, end + mid)
    };
    let mut depth = 1;
    loop {
        depth += 1;
        if a >= len - a {
            a -= len - a;
            b -= len - b;
        } else if b >= len - b {
            return depth;
        } else {
            a += a;
            b += b;
        }
    }
}

// One owner from the buffer belongs in every gap. Restoring those rows
// also preserves the input owners if comparison unwinds.
struct Gap {
    first: *mut Row,
    spare: *mut Row,
    count: usize,
}
impl Drop for Gap {
    fn drop(&mut self) {
        unsafe { ptr::copy_nonoverlapping(self.spare, self.first, self.count) }
        written(self.count);
    }
}

fn merge(
    rows: &mut [Row],
    scratch: &mut Vec<MaybeUninit<Row>>,
    first: usize,
    mid: usize,
    end: usize,
    down: bool,
) {
    let (left, right) = (mid - first, end - mid);
    if left == 0 || right == 0 {
        return;
    }
    if scratch.capacity() == 0 {
        scratch.reserve_exact(rows.len() / 2);
        #[cfg(traffic)]
        unsafe {
            bench_scratch(scratch.capacity())
        }
    }
    unsafe {
        let base = rows.as_mut_ptr().add(first);
        let split = rows.as_mut_ptr().add(mid);
        let buffer = scratch.as_mut_ptr().cast::<Row>();
        if left <= right {
            ptr::copy_nonoverlapping(base, buffer, left);
            written(left);
            let mut gap = Gap {
                first: base,
                spare: buffer,
                count: left,
            };
            let mut other = split;
            let limit = rows.as_ptr().add(end);
            while gap.count != 0 && !ptr::eq(other, limit) {
                if compare(&*gap.spare, &*other, down).is_gt() {
                    ptr::copy_nonoverlapping(other, gap.first, 1);
                    other = other.add(1);
                } else {
                    ptr::copy_nonoverlapping(gap.spare, gap.first, 1);
                    gap.spare = gap.spare.add(1);
                    gap.count -= 1;
                }
                gap.first = gap.first.add(1);
                written(1);
            }
        } else {
            ptr::copy_nonoverlapping(split, buffer, right);
            written(right);
            let mut gap = Gap {
                first: split,
                spare: buffer,
                count: right,
            };
            while gap.count != 0 && gap.first != base {
                let left = gap.first.sub(1);
                let right = buffer.add(gap.count - 1);
                let dest = gap.first.add(gap.count - 1);
                if compare(&*left, &*right, down).is_gt() {
                    ptr::copy_nonoverlapping(left, dest, 1);
                    gap.first = left;
                } else {
                    ptr::copy_nonoverlapping(right, dest, 1);
                    gap.count -= 1;
                }
                written(1);
            }
        }
    }
}

fn powersort(rows: &mut [Row], down: bool) {
    if rows.len() < 2 {
        return;
    }
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut scratch = Vec::new();
    let mut first = 0;
    let mut end = prepare(rows, first, down);
    loop {
        let next = if end == rows.len() {
            end
        } else {
            prepare(rows, end, down)
        };
        let p = if next == end {
            0
        } else {
            power(first, end, next, rows.len())
        };
        loop {
            #[cfg(traffic)]
            unsafe {
                bench_stack(stack.len());
            }
            let Some(&(left, depth)) = stack.last() else {
                break;
            };
            if depth <= p {
                break;
            }
            stack.pop();
            merge(rows, &mut scratch, left, first, end, down);
            first = left;
        }
        if p == 0 {
            break;
        }
        stack.push((first, p));
        first = end;
        end = next;
    }
}

unsafe fn run(source: &Header, down: &u8, out: *mut Header, standard: bool) -> i32 {
    // A zero-length C vector may have a null allocation.
    let p = if source.len == 0 {
        ptr::NonNull::<Row>::dangling().as_ptr()
    } else {
        source.data
    };
    let rows = unsafe { std::slice::from_raw_parts_mut(p, source.len) };
    if standard {
        rows.sort_by(|a, b| compare(a, b, *down != 0));
    } else {
        powersort(rows, *down != 0);
    }
    unsafe {
        ptr::write(
            out,
            Header {
                data: source.data,
                len: source.len,
                cap: source.cap,
            },
        );
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_powersort(source: &Header, down: &u8, out: *mut Header) -> i32 {
    unsafe { run(source, down, out, false) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_standard(source: &Header, down: &u8, out: *mut Header) -> i32 {
    unsafe { run(source, down, out, true) }
}
