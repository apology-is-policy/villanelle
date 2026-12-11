//! Park response transmission and owned connection completion at their original deadlines.
use crate::{
    http::Connection,
    output,
    pending::{self, End},
    polled_send, rust_api,
};
use std::ffi::c_void;

enum ConnectionState {
    Open(Connection),
    Finishing(Box<dyn rust_api::http_connection_finish_operation>),
}
pub(crate) struct ConnectionOwner {
    state: Option<ConnectionState>,
    pub(crate) token: crate::observe::Identity,
}
impl ConnectionOwner {
    pub(crate) fn new(connection: Connection) -> Self {
        Self {
            state: Some(ConnectionState::Open(connection)),
            token: crate::observe::Identity::new(),
        }
    }
    pub(crate) fn borrow(&self) -> &Connection {
        let Some(ConnectionState::Open(c)) = &self.state else {
            unreachable!("borrow of a consumed connection")
        };
        c
    }
    pub(crate) fn take(&mut self) -> Connection {
        let Some(ConnectionState::Open(c)) = self.state.take() else {
            unreachable!("second consumption of a connection")
        };
        c
    }
}

#[repr(C)]
struct Bytes {
    data: *const u8,
    len: usize,
}
impl Bytes {
    unsafe fn owned(&self) -> Result<String, std::str::Utf8Error> {
        if self.len == 0 {
            return Ok(String::new());
        }
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.data, self.len) })
            .map(str::to_owned)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_send_start(
    owner: *const ConnectionOwner,
    status: u32,
    body: Bytes,
    media: Bytes,
    allow: Bytes,
) -> *mut c_void {
    let args = unsafe {
        body.owned()
            .and_then(|b| Ok((b, media.owned()?, allow.owned()?)))
    };
    let (body, media, allow) = match args {
        Ok(args) => args,
        Err(e) => {
            return pending::start(move || {
                rust_api::Poll::Ready(End::Send(rust_api::http_send_outcome::failed(
                    e.to_string(),
                )))
            });
        }
    };
    let mut op = polled_send::http_send(unsafe { &*owner }.borrow(), status, body, media, allow);
    pending::start(move || op.poll(unsafe { &*owner }.borrow()).map(End::Send))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn settings_send_complete(state: *mut c_void, failure: *mut c_void) -> bool {
    match unsafe { pending::complete(state) } {
        End::Send(rust_api::http_send_outcome::sent) => true,
        End::Send(rust_api::http_send_outcome::failed(message)) | End::PollError(message) => {
            unsafe { output(failure, &message) };
            false
        }
        _ => unreachable!("selected a different operation for a send"),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_finish_start(owner: *mut ConnectionOwner) -> *mut c_void {
    let handle = unsafe { &mut *owner };
    let op = polled_send::http_connection_finish(handle.take());
    // On withdrawal the generated runtime releases its original owned input.
    // Keep the operation, and its socket, in that exact resource box.
    handle.state = Some(ConnectionState::Finishing(op));
    pending::start(move || {
        let Some(ConnectionState::Finishing(op)) = &mut unsafe { &mut *owner }.state else {
            unreachable!("finish has no owned connection")
        };
        op.poll().map(End::Finish)
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn settings_finish_complete(
    state: *mut c_void,
    owner: *mut ConnectionOwner,
    failure: *mut c_void,
) -> bool {
    let result = unsafe { pending::complete(state) };
    // Normal completion transfers the input to the host on both alternatives.
    drop(unsafe { Box::from_raw(owner) });
    match result {
        End::Finish(rust_api::http_connection_finish_outcome::closed) => true,
        End::Finish(rust_api::http_connection_finish_outcome::failed(message))
        | End::PollError(message) => {
            unsafe { output(failure, &message) };
            false
        }
        _ => unreachable!("selected a different operation for a finish"),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_reply_failure(
    owner: *const ConnectionOwner,
    failure: *mut c_void,
    sent: i32,
    unavailable: i32,
    failed: i32,
) -> i32 {
    use rust_api::http_reply_failure_outcome as reply;
    match crate::http::http_reply_failure(unsafe { &*owner }.borrow()) {
        reply::sent => sent,
        reply::unavailable => unavailable,
        reply::failed(message) => {
            unsafe { output(failure, &message) };
            failed
        }
    }
}
