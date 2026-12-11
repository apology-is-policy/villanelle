//! A V2 pending host state holds the shared operation until selection or withdrawal.
use crate::rust_api::{
    Poll, http_accept_outcome, http_connection_finish_outcome, http_receive_outcome,
    http_send_outcome,
};
use std::{ffi::c_void, os::fd::RawFd};

pub(crate) enum End {
    Accept(http_accept_outcome),
    Receive(http_receive_outcome),
    Send(http_send_outcome),
    Finish(http_connection_finish_outcome),
    PollError(String),
}

struct Pending {
    poll: Box<dyn FnMut() -> Poll<End>>,
    result: Option<End>,
}
pub(crate) fn start(poll: impl FnMut() -> Poll<End> + 'static) -> *mut c_void {
    Box::into_raw(Box::new(Pending {
        poll: Box::new(poll),
        result: None,
    }))
    .cast()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_pending_ready(
    state: *mut c_void,
    fd: *mut RawFd,
    writable: *mut bool,
    timeout_ms: *mut i32,
) -> bool {
    let wait = unsafe { &mut *state.cast::<Pending>() };
    match (wait.poll)() {
        Poll::Ready(result) => {
            wait.result = Some(result);
            true
        }
        Poll::Pending(next) => unsafe {
            fd.write(next.fd);
            writable.write(next.writable);
            // The profile caps its deadline at 60 seconds. Round up for poll(2).
            timeout_ms.write(next.after.as_nanos().div_ceil(1_000_000) as i32);
            false
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_pending_poll_error(state: *mut c_void, errno: i32) {
    let wait = unsafe { &mut *state.cast::<Pending>() };
    wait.result = Some(End::PollError(
        std::io::Error::from_raw_os_error(errno).to_string(),
    ));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_pending_withdraw(state: *mut c_void) {
    drop(unsafe { Box::from_raw(state.cast::<Pending>()) });
}

pub(crate) unsafe fn complete(state: *mut c_void) -> End {
    let wait = unsafe { Box::from_raw(state.cast::<Pending>()) };
    wait.result
        .expect("completion must have been selected by the host")
}
