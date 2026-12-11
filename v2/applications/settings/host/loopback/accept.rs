//! A listener is borrowed for a parked accept. Its connection result has one owner.
use crate::{
    delivery::ConnectionOwner,
    http::Listener,
    pending::{self, End},
    rust_api,
};
use std::ffi::c_void;

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_start(listener: *const Listener, idle_ms: u32) -> *mut c_void {
    let mut operation = crate::polled_accept::http_accept(unsafe { &*listener }, idle_ms);
    // The compiled request keeps the listener alive through complete/withdraw.
    pending::start_cancellable(move || operation.poll(unsafe { &*listener }).map(End::Accept))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_complete(
    state: *mut c_void,
    connection: *mut *mut ConnectionOwner,
    failure: *mut c_void,
    accepted_tag: i32,
    idle_tag: i32,
    failed_tag: i32,
    cancelled_tag: i32,
) -> i32 {
    use rust_api::http_accept_outcome::*;
    match unsafe { pending::complete(state) } {
        End::Accept(accepted(peer)) => {
            unsafe { connection.write(Box::into_raw(Box::new(ConnectionOwner::new(peer)))) };
            accepted_tag
        }
        End::Accept(idle) => idle_tag,
        End::Cancelled => cancelled_tag,
        End::Accept(failed(message)) | End::PollError(message) => {
            unsafe { super::output(failure, &message) };
            failed_tag
        }
        _ => unreachable!("selected a different operation for an accept"),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_close(
    connection: *mut ConnectionOwner,
    failure: *mut c_void,
) -> bool {
    let mut connection = unsafe { Box::from_raw(connection) };
    match crate::http::http_connection_close(connection.take()) {
        rust_api::http_connection_close_outcome::closed => true,
        rust_api::http_connection_close_outcome::failed(message) => {
            unsafe { super::output(failure, &message) };
            false
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_drop_connection(connection: *mut ConnectionOwner) {
    drop(unsafe { Box::from_raw(connection) });
}
