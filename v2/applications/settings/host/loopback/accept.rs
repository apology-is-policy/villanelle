//! A listener is borrowed for a parked accept. Its connection result has one owner.
use crate::{
    ListenerOwner,
    delivery::ConnectionOwner,
    observe::{self, Value},
    pending::{self, End},
    rust_api,
};
use std::ffi::c_void;

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_start(
    listener: *const ListenerOwner,
    idle_ms: u32,
) -> *mut c_void {
    let socket = &unsafe { &*listener }.socket;
    let mut operation = crate::polled_accept::http_accept(socket, idle_ms);
    // The compiled request keeps the listener alive through complete/withdraw.
    pending::start_cancellable(move || operation.poll(socket).map(End::Accept))
}

#[repr(C)]
struct AcceptTags {
    accepted: i32,
    idle: i32,
    failed: i32,
    cancelled: i32,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_complete(
    state: *mut c_void,
    listener: *const ListenerOwner,
    idle_ms: u32,
    connection: *mut *mut ConnectionOwner,
    failure: *mut c_void,
    tags: AcceptTags,
) -> i32 {
    use rust_api::http_accept_outcome::*;
    let listener = unsafe { &*listener };
    let record = |outcome, field: Option<Value<'_>>| {
        observe::when_enabled(|sink| {
            sink(
                "http_accept",
                &["net.accept"],
                outcome,
                &[
                    listener.token.value("http_listener"),
                    Value::Number(idle_ms),
                ],
                field.as_slice(),
            )
        });
    };
    match unsafe { pending::complete(state) } {
        End::Accept(accepted(peer)) => {
            let owner = Box::new(ConnectionOwner::new(peer));
            observe::when_enabled(|sink| {
                sink(
                    "http_accept",
                    &["net.accept"],
                    "accepted",
                    &[
                        listener.token.value("http_listener"),
                        Value::Number(idle_ms),
                    ],
                    &[owner.token.value("http_connection")],
                )
            });
            unsafe { connection.write(Box::into_raw(owner)) };
            tags.accepted
        }
        End::Accept(idle) => {
            record("idle", None);
            tags.idle
        }
        End::Cancelled => {
            record("cancelled", None);
            tags.cancelled
        }
        End::Accept(failed(message)) | End::PollError(message) => {
            record("failed", Some(Value::Text(&message)));
            unsafe { super::output(failure, &message) };
            tags.failed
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
        rust_api::http_connection_close_outcome::closed => {
            observe::when_enabled(|sink| {
                sink(
                    "http_close",
                    &[],
                    "closed",
                    &[connection.token.value("http_connection")],
                    &[],
                )
            });
            true
        }
        rust_api::http_connection_close_outcome::failed(message) => {
            observe::when_enabled(|sink| {
                sink(
                    "http_close",
                    &[],
                    "failed",
                    &[connection.token.value("http_connection")],
                    &[Value::Text(&message)],
                )
            });
            unsafe { super::output(failure, &message) };
            false
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_drop_connection(connection: *mut ConnectionOwner) {
    let owner = unsafe { Box::from_raw(connection) };
    observe::when_enabled(|sink| {
        sink(
            "http_connection.release",
            &[],
            "released",
            &[owner.token.value("http_connection")],
            &[],
        )
    });
}
