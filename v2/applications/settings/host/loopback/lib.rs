//! Native resource and wait adapters for the settings loopback transport.
use std::ffi::c_void;

mod accept;
#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
mod client_exchange;
mod delivery;
pub mod observe;
mod pending;
mod receive;
pub mod rust_api;
#[cfg(feature = "client")]
mod settings_response;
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

pub(crate) struct ListenerOwner {
    socket: http::Listener,
    token: observe::Identity,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_listen(
    port: u32,
    listener: *mut *mut ListenerOwner,
    authority: *mut c_void,
    failure: *mut c_void,
) -> bool {
    match http::http_listen(port) {
        rust_api::http_listen_outcome::listening(socket, address) => unsafe {
            output(authority, &address);
            let handle = Box::new(ListenerOwner {
                socket,
                token: observe::Identity::new(),
            });
            observe::when_enabled(|record| {
                record(
                    "http_listen",
                    &["net.listen"],
                    "listening",
                    &[observe::Value::Number(port)],
                    &[
                        handle.token.value("http_listener"),
                        observe::Value::Text(&address),
                    ],
                )
            });
            listener.write(Box::into_raw(handle));
            true
        },
        rust_api::http_listen_outcome::failed(message) => unsafe {
            output(failure, &message);
            observe::when_enabled(|record| {
                record(
                    "http_listen",
                    &["net.listen"],
                    "failed",
                    &[observe::Value::Number(port)],
                    &[observe::Value::Text(&message)],
                )
            });
            false
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_release(listener: *mut ListenerOwner) {
    let handle = unsafe { Box::from_raw(listener) };
    http::http_listener_release(handle.socket);
    observe::when_enabled(|record| {
        record(
            "http_release",
            &[],
            "released",
            &[handle.token.value("http_listener")],
            &[],
        )
    });
}
