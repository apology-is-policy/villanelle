//! Native adapters for the settings storage module. Its C shim owns all Villanelle
//! descriptors and copies outputs into allocations compatible with the generated code.
// Include the socket exports and the storage exports in one native static library.
#[cfg(feature = "loopback")]
extern crate villanelle_loopback_host;

use std::{collections::BTreeMap, ffi::c_void, slice, str};

// The shared implementations use the outcome names of their original manifest.
#[allow(non_camel_case_types)]
mod rust_api {
    use super::BTreeMap;
    pub enum file_read_outcome {
        read(String),
        missing,
        too_large,
        read_failed(String),
    }
    pub enum file_replace_outcome {
        replaced,
        write_failed(String),
        commit_uncertain(String),
        too_large,
    }
    pub enum json_decode_outcome {
        decoded(BTreeMap<String, String>),
        invalid(String),
    }
    pub enum json_encode_outcome {
        encoded(String),
        encode_failed(String),
    }
}

#[path = "../../../../library/host/json_string_map.rs"]
mod json_string_map;
#[path = "../../../../library/host/text_file.rs"]
mod text_file;

#[repr(C)]
struct Bytes {
    data: *const u8,
    len: usize,
}

impl Bytes {
    fn from_str(s: &str) -> Self {
        Self {
            data: s.as_ptr(),
            len: s.len(),
        }
    }

    // The shim lends the indicated bytes for this call. Empty strings can have
    // a null data pointer. File paths and map entries retain their original owner.
    unsafe fn as_str(&self) -> Result<&str, str::Utf8Error> {
        if self.len == 0 {
            Ok("")
        } else {
            str::from_utf8(unsafe { slice::from_raw_parts(self.data, self.len) })
        }
    }
}

#[repr(C)]
struct Pair {
    key: Bytes,
    value: Bytes,
}

// The C shim supplies the outcome constants from the generated header.
#[repr(C)]
struct Tags {
    ok: i32,
    failed: i32,
    missing: i32,
    too_large: i32,
    uncertain: i32,
}

unsafe extern "C" {
    fn settings_store_text(out: *mut c_void, text: Bytes);
    fn settings_begin_map(out: *mut c_void, count: usize);
    fn settings_put_entry(out: *mut c_void, pos: usize, key: Bytes, value: Bytes);
    fn settings_get_entry(map: *const c_void, pos: usize) -> Pair;
}

unsafe fn output(out: *mut c_void, text: &str, tag: i32) -> i32 {
    unsafe { settings_store_text(out, Bytes::from_str(text)) };
    tag
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_file_read(
    path: Bytes,
    limit: u32,
    text: *mut c_void,
    failure: *mut c_void,
    tags: Tags,
) -> i32 {
    use rust_api::file_read_outcome::*;
    let path = match unsafe { path.as_str() } {
        Ok(p) => p,
        Err(e) => return unsafe { output(failure, &e.to_string(), tags.failed) },
    };
    match text_file::file_read(path, limit) {
        read(s) => unsafe { output(text, &s, tags.ok) },
        read_failed(s) => unsafe { output(failure, &s, tags.failed) },
        missing => tags.missing,
        too_large => tags.too_large,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_file_replace(
    path: Bytes,
    text: Bytes,
    limit: u32,
    failure: *mut c_void,
    uncertain: *mut c_void,
    tags: Tags,
) -> i32 {
    use rust_api::file_replace_outcome::*;
    let parts = unsafe { path.as_str().and_then(|p| text.as_str().map(|t| (p, t))) };
    let (path, text) = match parts {
        Ok(parts) => parts,
        Err(e) => return unsafe { output(failure, &e.to_string(), tags.failed) },
    };
    match text_file::file_replace(path, text, limit) {
        replaced => tags.ok,
        write_failed(s) => unsafe { output(failure, &s, tags.failed) },
        commit_uncertain(s) => unsafe { output(uncertain, &s, tags.uncertain) },
        too_large => tags.too_large,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_json_decode(
    text: Bytes,
    map: *mut c_void,
    failure: *mut c_void,
    tags: Tags,
) -> i32 {
    use rust_api::json_decode_outcome::*;
    let text = match unsafe { text.as_str() } {
        Ok(s) => s.to_owned(),
        Err(e) => return unsafe { output(failure, &e.to_string(), tags.failed) },
    };
    match json_string_map::json_decode(text) {
        decoded(entries) => {
            unsafe { settings_begin_map(map, entries.len()) };
            for (pos, (k, v)) in entries.iter().enumerate() {
                unsafe { settings_put_entry(map, pos, Bytes::from_str(k), Bytes::from_str(v)) };
            }
            tags.ok
        }
        invalid(s) => unsafe { output(failure, &s, tags.failed) },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_json_encode(
    map: *const c_void,
    len: usize,
    text: *mut c_void,
    failure: *mut c_void,
    tags: Tags,
) -> i32 {
    use rust_api::json_encode_outcome::*;
    let mut entries = BTreeMap::new();
    for pos in 0..len {
        let pair = unsafe { settings_get_entry(map, pos) };
        let entry = unsafe {
            pair.key
                .as_str()
                .and_then(|k| pair.value.as_str().map(|v| (k.to_owned(), v.to_owned())))
        };
        match entry {
            Ok((k, v)) => {
                entries.insert(k, v);
            }
            Err(e) => return unsafe { output(failure, &e.to_string(), tags.failed) },
        }
    }
    match json_string_map::json_encode(&entries) {
        encoded(s) => unsafe { output(text, &s, tags.ok) },
        encode_failed(s) => unsafe { output(failure, &s, tags.failed) },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_valid_utf8(data: *const u8, len: usize) -> bool {
    unsafe { (Bytes { data, len }).as_str().is_ok() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_quote(data: *const u8, len: usize, out: *mut c_void) -> bool {
    let bytes = Bytes { data, len };
    let Ok(s) = (unsafe { bytes.as_str() }) else {
        return false;
    };
    let Ok(quoted) = serde_json::to_string(s) else {
        return false;
    };
    unsafe { settings_store_text(out, Bytes::from_str(&quoted)) };
    true
}
