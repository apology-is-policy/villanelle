//! Transfer the selected receive outcome into its generated C slots.
use crate::{
    delivery::ConnectionOwner,
    observe::Value,
    output,
    pending::{self, End},
    rust_api::http_receive_outcome::*,
};
use std::ffi::c_void;

#[repr(C)]
struct Fields {
    method: *mut c_void,
    target: *mut c_void,
    headers: *mut c_void,
    body: *mut c_void,
    malformed: *mut c_void,
    failed: *mut c_void,
}
#[repr(C)]
struct Tags {
    request: i32,
    malformed: i32,
    headers_too_large: i32,
    body_too_large: i32,
    unsupported_transfer: i32,
    unsupported_expectation: i32,
    timed_out: i32,
    disconnected: i32,
    failed: i32,
    cancelled: i32,
}
unsafe extern "C" {
    fn loopback_begin_headers(out: *mut c_void, len: usize);
    fn loopback_store_header(
        out: *mut c_void,
        pos: usize,
        key: *const u8,
        key_len: usize,
        value: *const u8,
        value_len: usize,
    );
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_receive_start(connection: *const ConnectionOwner) -> *mut c_void {
    let mut op = crate::polled_receive::http_receive(unsafe { &*connection }.borrow());
    pending::start_cancellable(move || op.poll(unsafe { &*connection }.borrow()).map(End::Receive))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_receive_complete(
    state: *mut c_void,
    owner: *const ConnectionOwner,
    out: Fields,
    tags: Tags,
) -> i32 {
    let complete = |name, tag, fields: &[Value<'_>]| {
        unsafe { &*owner }.record("http_receive", &["net.read"], name, fields);
        tag
    };
    match unsafe { pending::complete(state) } {
        End::Receive(request(method, target, headers, body)) => unsafe {
            output(out.method, &method);
            output(out.target, &target);
            loopback_begin_headers(out.headers, headers.len());
            for (i, (k, v)) in headers.iter().enumerate() {
                loopback_store_header(out.headers, i, k.as_ptr(), k.len(), v.as_ptr(), v.len());
            }
            output(out.body, &body);
            complete(
                "request",
                tags.request,
                &[
                    Value::Text(&method),
                    Value::Text(&target),
                    Value::StringMap(&headers),
                    Value::Text(&body),
                ],
            )
        },
        End::Receive(malformed(message)) => {
            unsafe { output(out.malformed, &message) };
            complete("malformed", tags.malformed, &[Value::Text(&message)])
        }
        End::Receive(headers_too_large) => {
            complete("headers_too_large", tags.headers_too_large, &[])
        }
        End::Receive(body_too_large) => complete("body_too_large", tags.body_too_large, &[]),
        End::Receive(unsupported_transfer) => {
            complete("unsupported_transfer", tags.unsupported_transfer, &[])
        }
        End::Receive(unsupported_expectation) => {
            complete("unsupported_expectation", tags.unsupported_expectation, &[])
        }
        End::Receive(timed_out) => complete("timed_out", tags.timed_out, &[]),
        End::Receive(disconnected) => complete("disconnected", tags.disconnected, &[]),
        End::Cancelled => complete("cancelled", tags.cancelled, &[]),
        End::Receive(failed(message)) | End::PollError(message) => {
            unsafe { output(out.failed, &message) };
            complete("failed", tags.failed, &[Value::Text(&message)])
        }
        _ => unreachable!("selected a different operation for a receive"),
    }
}
