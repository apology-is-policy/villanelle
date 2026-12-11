//! Bridge the frozen, nonblocking accept operation to a parked V2 request.
use std::ffi::c_void;
use std::io::{self, Read};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};

pub(super) mod http {
    pub use std::net::TcpListener as Listener;
    pub struct Connection(pub(super) std::net::TcpStream);
    impl Connection {
        pub fn new(stream: std::net::TcpStream) -> Self {
            Self(stream)
        }
    }
}

// These are the types expected by the frozen polling source.
#[allow(non_camel_case_types)]
pub(super) mod rust_api {
    use super::*;
    pub enum http_accept_outcome {
        accepted(http::Connection),
        idle,
        failed(String),
    }
    pub enum Poll<T> {
        Ready(T),
        Pending(Wait),
    }
    pub struct Wait {
        pub(super) fd: RawFd,
        pub(super) after: Duration,
    }
    impl Wait {
        pub fn readable(listener: &TcpListener) -> Self {
            Self {
                fd: listener.as_raw_fd(),
                after: Duration::ZERO,
            }
        }
        pub fn or_after(mut self, after: Duration) -> Self {
            self.after = after;
            self
        }
    }
    pub trait http_accept_operation {
        fn poll(&mut self, listener: &TcpListener) -> Poll<http_accept_outcome>;
    }
}

struct Pending {
    // The compiled request keeps this borrow alive through complete/withdraw.
    listener: *const TcpListener,
    operation: Box<dyn rust_api::http_accept_operation>,
    result: Option<rust_api::http_accept_outcome>,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_start(
    listener: *const TcpListener,
    idle_ms: u32,
) -> *mut c_void {
    let operation = crate::polled_accept::http_accept(unsafe { &*listener }, idle_ms);
    Box::into_raw(Box::new(Pending {
        listener,
        operation,
        result: None,
    }))
    .cast()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_ready(
    state: *mut c_void,
    fd: *mut RawFd,
    timeout_ms: *mut i32,
) -> bool {
    let wait = unsafe { &mut *state.cast::<Pending>() };
    match wait.operation.poll(unsafe { &*wait.listener }) {
        rust_api::Poll::Ready(result) => {
            wait.result = Some(result);
            true
        }
        rust_api::Poll::Pending(next) => unsafe {
            fd.write(next.fd);
            // The profile caps its deadline at 60 seconds. Round up for poll(2).
            timeout_ms.write(next.after.as_nanos().div_ceil(1_000_000) as i32);
            false
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_poll_error(state: *mut c_void, errno: i32) {
    let wait = unsafe { &mut *state.cast::<Pending>() };
    wait.result = Some(rust_api::http_accept_outcome::failed(
        io::Error::from_raw_os_error(errno).to_string(),
    ));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_withdraw(state: *mut c_void) {
    drop(unsafe { Box::from_raw(state.cast::<Pending>()) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_accept_complete(
    state: *mut c_void,
    connection: *mut *mut TcpStream,
    failure: *mut c_void,
    accepted_tag: i32,
    idle_tag: i32,
    failed_tag: i32,
) -> i32 {
    use rust_api::http_accept_outcome::*;
    let wait = unsafe { Box::from_raw(state.cast::<Pending>()) };
    match wait
        .result
        .expect("completion must have been selected by the host")
    {
        accepted(peer) => {
            unsafe { connection.write(Box::into_raw(Box::new(peer.0))) };
            accepted_tag
        }
        idle => idle_tag,
        failed(message) => {
            unsafe { super::output(failure, &message) };
            failed_tag
        }
    }
}

// As in library/host/loopback_http.rs, shut down writes before a bounded drain.
// The peer receives EOF even if it sent unread input after an early reply.
fn close(mut stream: TcpStream) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    if let Err(e) = stream.shutdown(Shutdown::Write) {
        return if e.kind() == io::ErrorKind::NotConnected {
            Ok(())
        } else {
            Err(io::Error::new(
                e.kind(),
                format!("write-half shutdown: {e}"),
            ))
        };
    }
    let deadline = Instant::now() + Duration::from_millis(100);
    let mut remaining = 1_048_576 + 16_384;
    let mut chunk = [0; 4096];
    while remaining > 0 && Instant::now() < deadline {
        let amount = remaining.min(chunk.len());
        match stream.read(&mut chunk[..amount]) {
            Ok(0) => break,
            Ok(n) => remaining -= n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(
                Duration::from_millis(5).min(deadline.saturating_duration_since(Instant::now())),
            ),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::NotConnected
                ) =>
            {
                break;
            }
            Err(e) => {
                return Err(io::Error::new(
                    e.kind(),
                    format!("draining connection: {e}"),
                ));
            }
        }
    }
    Ok(())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_close(connection: *mut TcpStream, failure: *mut c_void) -> bool {
    match close(*unsafe { Box::from_raw(connection) }) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::NotConnected => true,
        Err(error) => {
            unsafe { super::output(failure, &error.to_string()) };
            false
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_http_drop_connection(connection: *mut TcpStream) {
    drop(unsafe { Box::from_raw(connection) });
}
