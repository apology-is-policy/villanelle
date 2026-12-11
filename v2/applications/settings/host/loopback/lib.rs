//! Native resource and wait adapters for the settings loopback transport.
use std::ffi::c_void;

mod accept;
mod delivery;
mod pending;
mod receive;
pub mod rust_api;
// The original host is also the Rust blocking reference for the polled transport.
#[path = "../../../../../library/host/loopback_http.rs"]
pub mod http;
#[path = "../../../../../library/host/loopback_http_accept.rs"]
mod polled_accept;
#[path = "../../../../../library/host/loopback_http_receive.rs"]
mod polled_receive;
#[path = "../../../../../library/host/loopback_http_send.rs"]
mod polled_send;

unsafe extern "C" {
    fn loopback_store_text(out: *mut c_void, data: *const u8, len: usize);
}
unsafe fn output(out: *mut c_void, value: &str) {
    unsafe { loopback_store_text(out, value.as_ptr(), value.len()) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_listen(
    port: u32,
    listener: *mut *mut http::Listener,
    authority: *mut c_void,
    failure: *mut c_void,
) -> bool {
    match http::http_listen(port) {
        rust_api::http_listen_outcome::listening(socket, address) => unsafe {
            output(authority, &address);
            listener.write(Box::into_raw(Box::new(socket)));
            true
        },
        rust_api::http_listen_outcome::failed(message) => unsafe {
            output(failure, &message);
            false
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_release(listener: *mut http::Listener) {
    let handle = unsafe { Box::from_raw(listener) };
    http::http_listener_release(*handle);
}
