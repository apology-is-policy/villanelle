//! Park response transmission and owned connection completion at their original deadlines.
use crate::{
    http::Connection,
    observe::{self, Value},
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
    pub(crate) fn record(
        &self,
        operation: &'static str,
        effects: &[&str],
        outcome: &'static str,
        fields: &[Value<'_>],
    ) {
        observe::when_enabled(|sink| {
            sink(
                operation,
                effects,
                outcome,
                &[self.token.value("http_connection")],
                fields,
            )
        });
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
    unsafe fn text(&self) -> Result<&str, std::str::Utf8Error> {
        if self.len == 0 {
            return Ok("");
        }
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.data, self.len) })
    }
}

#[repr(C)]
struct SendArgs {
    owner: *const ConnectionOwner,
    status: u32,
    body: Bytes,
    media: Bytes,
    allow: Bytes,
}

impl SendArgs {
    unsafe fn texts(&self) -> Result<(&str, &str, &str), std::str::Utf8Error> {
        unsafe { Ok((self.body.text()?, self.media.text()?, self.allow.text()?)) }
    }

    unsafe fn record(&self, name: &'static str, fields: &[Value<'_>]) {
        observe::when_enabled(|sink| {
            // Generated Rails strings are UTF-8. A foreign invalid descriptor
            // has no typed string value, as on the storage adapter's input path.
            if let Ok((body, media, allow)) = unsafe { self.texts() } {
                let owner = unsafe { &*self.owner };
                sink(
                    "http_send",
                    &["net.write"],
                    name,
                    &[
                        owner.token.value("http_connection"),
                        Value::Number(self.status),
                        Value::Text(body),
                        Value::Text(media),
                        Value::Text(allow),
                    ],
                    fields,
                );
            }
        });
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_send_start(args: SendArgs) -> *mut c_void {
    let owner = args.owner;
    let status = args.status;
    let args = unsafe { args.texts() };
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
    let mut op = polled_send::http_send(
        unsafe { &*owner }.borrow(),
        status,
        body.to_owned(),
        media.to_owned(),
        allow.to_owned(),
    );
    pending::start(move || op.poll(unsafe { &*owner }.borrow()).map(End::Send))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn settings_send_complete(
    state: *mut c_void,
    args: SendArgs,
    failure: *mut c_void,
) -> bool {
    match unsafe { pending::complete(state) } {
        End::Send(rust_api::http_send_outcome::sent) => {
            unsafe { args.record("sent", &[]) };
            true
        }
        End::Send(rust_api::http_send_outcome::failed(message)) | End::PollError(message) => {
            unsafe {
                args.record("failed", &[Value::Text(&message)]);
                output(failure, &message)
            };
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
    let owner = unsafe { Box::from_raw(owner) };
    match result {
        End::Finish(rust_api::http_connection_finish_outcome::closed) => {
            owner.record("http_finish", &["net.write"], "closed", &[]);
            true
        }
        End::Finish(rust_api::http_connection_finish_outcome::failed(message))
        | End::PollError(message) => {
            owner.record(
                "http_finish",
                &["net.write"],
                "failed",
                &[Value::Text(&message)],
            );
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
    let owner = unsafe { &*owner };
    match crate::http::http_reply_failure(owner.borrow()) {
        reply::sent => {
            owner.record("http_reply_failure", &["net.write"], "sent", &[]);
            sent
        }
        reply::unavailable => {
            owner.record("http_reply_failure", &["net.write"], "unavailable", &[]);
            unavailable
        }
        reply::failed(message) => {
            owner.record(
                "http_reply_failure",
                &["net.write"],
                "failed",
                &[Value::Text(&message)],
            );
            unsafe { output(failure, &message) };
            failed
        }
    }
}
