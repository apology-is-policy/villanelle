//! A V2 pending host state holds the shared operation until selection or withdrawal.
use crate::rust_api::{
    Poll, http_accept_outcome, http_connection_finish_outcome, http_receive_outcome,
    http_send_outcome,
};
use std::{ffi::c_void, os::fd::RawFd};

pub(crate) enum End {
    #[cfg(feature = "client")]
    ClientConnect(std::io::Result<std::net::TcpStream>),
    #[cfg(feature = "client")]
    ClientElapsed,
    #[cfg(feature = "client")]
    ClientClose,
    #[cfg(feature = "client")]
    ClientExchange(crate::client_exchange::Exchange),
    Accept(http_accept_outcome),
    Receive(http_receive_outcome),
    Send(http_send_outcome),
    Finish(http_connection_finish_outcome),
    PollError(String),
    Cancelled,
}

struct Pending {
    poll: Box<dyn FnMut() -> Poll<End>>,
    result: Option<End>,
    signal_cancellable: bool,
}
pub(crate) fn start(poll: impl FnMut() -> Poll<End> + 'static) -> *mut c_void {
    park(poll, false)
}

pub(crate) fn start_cancellable(poll: impl FnMut() -> Poll<End> + 'static) -> *mut c_void {
    park(poll, true)
}

fn park(poll: impl FnMut() -> Poll<End> + 'static, signal_cancellable: bool) -> *mut c_void {
    Box::into_raw(Box::new(Pending {
        poll: Box::new(poll),
        result: None,
        signal_cancellable,
    }))
    .cast()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_pending_cancel(state: *mut c_void) -> bool {
    let wait = unsafe { &mut *state.cast::<Pending>() };
    if wait.signal_cancellable {
        wait.result = Some(End::Cancelled);
    }
    wait.signal_cancellable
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
            // poll(2) takes a signed millisecond interval. A longer deadline
            // is polled in chunks and checked against its original Instant.
            timeout_ms.write(
                next.after
                    .as_nanos()
                    .div_ceil(1_000_000)
                    .min(i32::MAX as u128) as i32,
            );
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
