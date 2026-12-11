
unsafe extern "C" {
    fn schedule_next(first: usize) -> usize;
    fn schedule_merge(first: usize, mid: usize, end: usize);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn study_prepare(
    v: &mut Header, first: usize, down: &u8, end: &mut usize,
) -> i32 {
    let rows = unsafe { std::slice::from_raw_parts_mut(v.data, v.len) };
    *end = prepare(rows, first, *down != 0);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn study_merge(
    v: &mut Header, scratch: &mut Header, first: usize, mid: usize, end: usize, down: &u8,
) -> i32 {
    let rows = unsafe { std::slice::from_raw_parts_mut(v.data, v.len) };
    assert_eq!(scratch.len, 0);
    // Each call returns ownership of the same workspace to the C replay.
    // A scratch row is uninitialized outside the merge, even when it has storage.
    let mut storage = std::mem::ManuallyDrop::new(if scratch.cap == 0 {
        Vec::new()
    } else {
        unsafe { Vec::from_raw_parts(scratch.data.cast::<MaybeUninit<Row>>(), 0, scratch.cap) }
    });
    merge(rows, &mut storage, first, mid, end, *down != 0);
    scratch.data = storage.as_mut_ptr().cast();
    scratch.cap = storage.capacity();
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn study_schedule(v: &Header, _down: &u8, out: *mut Header) -> i32 {
    let rows = unsafe { std::slice::from_raw_parts_mut(v.data, v.len) };
    schedule_only(rows);
    unsafe { ptr::write(out, Header {data: v.data, len: v.len, cap: v.cap}) };
    0
}
