// The fold of `fold.rs`, the same function, exported to C under the name and
// the interface of the compiled kernel (`vn2_call_fold` of `vn2 emit-c`: the
// vector by reference, the end as the result, the total through the slot of
// the end), so that `driver.c` calls it as it calls the compiled module.
// `layout.py` builds it as a static library.

enum End {
    Exhausted(u32),
    Reached(u32),
    Offline(u32),
    Overflow(u32),
}

fn fold(weights: &[u32], target: u32) -> End {
    let mut state = 0u32;
    for &weight in weights {
        if weight == 0 {
            return End::Offline(state);
        }
        let Some(next) = state.checked_add(weight) else {
            return End::Overflow(state);
        };
        state = next;
        if state >= target {
            return End::Reached(state);
        }
    }
    End::Exhausted(state)
}

/// A shared borrow of a vector as the C interface of `vn2 emit-c` passes it:
/// its data and its length (a slice).
#[repr(C)]
pub struct Vn2Slice {
    data: *const u32,
    len: usize,
}

/// # Safety
///
/// `weights` points to a vector of `len` readings at `data`, and the four
/// slots are the caller's.
#[no_mangle]
pub unsafe extern "C" fn vn2_call_fold(
    weights: *const Vn2Slice,
    target: u32,
    exhausted: *mut u32,
    reached: *mut u32,
    offline: *mut u32,
    overflow: *mut u32,
) -> i32 {
    let weights = &*weights;
    let readings = std::slice::from_raw_parts(weights.data, weights.len);
    let (tag, total, slot) = match fold(readings, target) {
        End::Exhausted(total) => (0, total, exhausted),
        End::Reached(total) => (1, total, reached),
        End::Offline(total) => (2, total, offline),
        End::Overflow(total) => (3, total, overflow),
    };
    *slot = total;
    tag
}
