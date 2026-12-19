//! Encode the same version 7 record with a bounded stack header. Both
//! implementations pass borrowed slices to the same writer.
#[cfg(allocation_counts)]
#[path = "../ordered_maps/src/allocations.rs"]
mod allocations;

use std::ffi::{CString, c_char, c_void};
use std::slice;

#[repr(C)]
struct Record {
    id: u64,
    priority: u32,
    delay: i64,
    ttr: i64,
    size: u32,
    created: i64,
    deadline: i64,
    reserves: u32,
    timeouts: u32,
    releases: u32,
    buries: u32,
    kicks: u32,
    state: u8,
}

#[repr(C)]
struct Bytes {
    data: *const u8,
    len: u64,
}

impl From<&[u8]> for Bytes {
    fn from(data: &[u8]) -> Self {
        Self {
            data: data.as_ptr(),
            len: data.len() as u64,
        }
    }
}

#[repr(C)]
struct Name {
    data: *const u8,
    len: u64,
    cap: u64,
}

type File = *mut *const c_void;

unsafe extern "C" {
    fn vn2_ext_queue_writer_append(
        file: File,
        header: &Bytes,
        body: &Bytes,
        trailer: &Bytes,
    ) -> i32;
    fn run_appends(
        dir: *const c_char,
        mode: i32,
        counted: i32,
        updates: i32,
        length: u32,
        count: u32,
        out: *mut u64,
    );
}

// The host returns 0 for written, 1 for no space, 2 for failed.
// The public call inserts invalid at 2.
const INVALID: i32 = 2;

fn encode(file: File, r: &Record, name: &[u8], body: &Bytes, trailer: &[u8]) -> i32 {
    if r.id == 0 || !(2..=i32::MAX as u32).contains(&r.size) || r.state > 4 {
        return INVALID;
    }
    let mut buffer = [0u8; 284];
    buffer[..4].copy_from_slice(&(name.len() as u32).to_le_bytes());
    let prefix = 4 + name.len();
    buffer[4..prefix].copy_from_slice(name);
    let bytes = &mut buffer[prefix..prefix + 80];
    bytes[..8].copy_from_slice(&r.id.to_le_bytes());
    bytes[8..12].copy_from_slice(&r.priority.to_le_bytes());
    bytes[16..24].copy_from_slice(&r.delay.to_le_bytes());
    bytes[24..32].copy_from_slice(&r.ttr.to_le_bytes());
    bytes[32..36].copy_from_slice(&r.size.to_le_bytes());
    bytes[40..48].copy_from_slice(&r.created.to_le_bytes());
    bytes[48..56].copy_from_slice(&r.deadline.to_le_bytes());
    bytes[56..60].copy_from_slice(&r.reserves.to_le_bytes());
    bytes[60..64].copy_from_slice(&r.timeouts.to_le_bytes());
    bytes[64..68].copy_from_slice(&r.releases.to_le_bytes());
    bytes[68..72].copy_from_slice(&r.buries.to_le_bytes());
    bytes[72..76].copy_from_slice(&r.kicks.to_le_bytes());
    bytes[76] = r.state;
    let header = Bytes::from(&buffer[..prefix + 80]);
    // The host borrows these three spans only for this call.
    match unsafe { vn2_ext_queue_writer_append(file, &header, body, &trailer.into()) } {
        0 => 0,
        1 => 1,
        _ => 3,
    }
}

#[unsafe(no_mangle)]
extern "C" fn rust_update(file: File, r: &Record) -> i32 {
    encode(file, r, &[], &Bytes::from(&[][..]), &[])
}

#[unsafe(no_mangle)]
extern "C" fn rust_full(file: File, r: &Record, name: &Name, body: &Bytes) -> i32 {
    if r.state == 0
        || r.size < 2
        || u64::from(r.size - 2) != body.len
        || !(1..=200).contains(&name.len)
    {
        return INVALID;
    }
    // The caller supplies a string valid for the duration of this call.
    let name = unsafe { slice::from_raw_parts(name.data, name.len as usize) };
    if name[0] == b'-'
        || !name
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"$()+-./;_".contains(b))
    {
        return INVALID;
    }
    encode(file, r, name, body, b"\r\n")
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let dir = CString::new(args[0].as_bytes()).unwrap();
    let mode = match args[1].as_str() {
        "villanelle" => 0,
        "rust" => 1,
        "reuse" => 2,
        _ => panic!("unknown encoder"),
    };
    let updates = args[2].as_str() == "short";
    let length = args[3].parse().unwrap();
    let count = args[4].parse().unwrap();
    let run = || {
        let mut out = [0; 10];
        // The driver only borrows the path and the ten output words here.
        unsafe {
            run_appends(
                dir.as_ptr(),
                mode,
                cfg!(allocation_counts).into(),
                updates.into(),
                length,
                count,
                out.as_mut_ptr(),
            )
        };
        out
    };
    #[cfg(allocation_counts)]
    let out = {
        assert_eq!(allocations::measure(|| ()), ((), 0, 0));
        // Rust also performs no allocations in the setup and rejection checks.
        // Fail if that changes, as those calls must stay outside the counts.
        let (out, calls, peak, requested) = allocations::measure_requests(run);
        assert_eq!((calls, peak, requested), (0, 0, 0));
        if mode == 1 {
            assert_eq!(out[1..6], [0; 5]);
        }
        out
    };
    #[cfg(not(allocation_counts))]
    let out = run();
    for x in out {
        print!("{x} ");
    }
    println!();
}
