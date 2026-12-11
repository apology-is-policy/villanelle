//! Result and readiness types of the shared loopback host source.
#![allow(non_camel_case_types)] // Names are fixed by the original host manifest.
use crate::http::{Connection, Listener};
use std::collections::BTreeMap;
use std::os::fd::{AsRawFd, RawFd};
use std::time::Duration;

pub enum http_listen_outcome {
    listening(Listener, String),
    failed(String),
}
pub enum http_listener_release_outcome {
    released,
}
pub enum http_accept_outcome {
    accepted(Connection),
    idle,
    failed(String),
}
pub enum http_receive_outcome {
    request(String, String, BTreeMap<String, String>, String),
    malformed(String),
    headers_too_large,
    body_too_large,
    unsupported_transfer,
    unsupported_expectation,
    timed_out,
    disconnected,
    failed(String),
}
pub enum http_send_outcome {
    sent,
    failed(String),
}
pub enum http_connection_finish_outcome {
    closed,
    failed(String),
}
pub enum http_connection_close_outcome {
    closed,
    failed(String),
}
pub enum http_reply_failure_outcome {
    sent,
    unavailable,
    failed(String),
}
pub enum Poll<T> {
    Ready(T),
    Pending(Wait),
}
impl<T> Poll<T> {
    pub(crate) fn map<U>(self, result: impl FnOnce(T) -> U) -> Poll<U> {
        match self {
            Self::Ready(value) => Poll::Ready(result(value)),
            Self::Pending(wait) => Poll::Pending(wait),
        }
    }
}
pub struct Wait {
    pub(crate) fd: RawFd,
    pub(crate) writable: bool,
    pub(crate) after: Duration,
}
impl Wait {
    pub fn readable(source: &impl AsRawFd) -> Self {
        Self {
            fd: source.as_raw_fd(),
            writable: false,
            after: Duration::ZERO,
        }
    }
    pub fn writable(source: &impl AsRawFd) -> Self {
        Self {
            writable: true,
            ..Self::readable(source)
        }
    }
    pub fn or_after(mut self, after: Duration) -> Self {
        self.after = after;
        self
    }
}
pub trait http_accept_operation {
    fn poll(&mut self, listener: &Listener) -> Poll<http_accept_outcome>;
}
pub trait http_receive_operation {
    fn poll(&mut self, connection: &Connection) -> Poll<http_receive_outcome>;
}

pub trait http_send_operation {
    fn poll(&mut self, connection: &Connection) -> Poll<http_send_outcome>;
}
pub trait http_connection_finish_operation {
    fn poll(&mut self) -> Poll<http_connection_finish_outcome>;
}
