//! Loopback listener resource at the synchronous V2 host boundary.
use std::ffi::c_void;
use std::net::{Ipv4Addr, TcpListener};

mod accept;
use accept::{http, rust_api};
#[path = "../../../../../library/host/loopback_http_accept.rs"]
mod polled_accept;

unsafe extern "C" {
    fn loopback_store_text(out: *mut c_void, data: *const u8, len: usize);
}

// A C-owned, native-width vn2_string is written into the selected output slot.
unsafe fn output(out: *mut c_void, value: &str) {
    unsafe { loopback_store_text(out, value.as_ptr(), value.len()) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_listen(
    port: u32,
    listener: *mut *mut TcpListener,
    authority: *mut c_void,
    failure: *mut c_void,
) -> bool {
    // Match library/host/loopback_http.rs, including the port selected for 0.
    let result = (|| -> std::io::Result<_> {
        let port = u16::try_from(port).map_err(|_| std::io::Error::other("invalid port"))?;
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        socket.set_nonblocking(true)?;
        let address = socket.local_addr()?.to_string();
        Ok((socket, address))
    })();
    match result {
        Ok((socket, address)) => unsafe {
            output(authority, &address);
            listener.write(Box::into_raw(Box::new(socket)));
            true
        },
        Err(error) => unsafe {
            output(failure, &error.to_string());
            false
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_release(listener: *mut TcpListener) {
    // A selected listening outcome transfers one box to the Rails owner.
    drop(unsafe { Box::from_raw(listener) });
}
