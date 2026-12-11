//! Outbound connection owners and cancellable monotonic timers for the settings client.
use crate::{
    pending::{self, End},
    rust_api::{Poll, Wait},
};
use std::{
    ffi::{c_int, c_void},
    io,
    net::TcpStream,
    os::fd::{AsRawFd, FromRawFd},
    time::{Duration, Instant},
};

pub(crate) struct ClientConnection {
    pub(crate) stream: TcpStream,
}

unsafe extern "C" {
    fn settings_client_open_socket(port: u16) -> c_int;
    fn settings_client_connect_ready(fd: c_int) -> c_int;
    fn settings_client_store_text(out: *mut c_void, bytes: *const u8, len: usize);
}

fn open_stream(localhost: bool, port: u16, timeout_ms: u32) -> io::Result<TcpStream> {
    if !localhost {
        return Err(io::Error::other("settings client requires 127.0.0.1"));
    }
    if timeout_ms == 0 {
        return Err(io::ErrorKind::TimedOut.into());
    }
    let fd = unsafe { settings_client_open_socket(port) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // The native helper transfers a nonblocking, close-on-exec socket.
    Ok(unsafe { TcpStream::from_raw_fd(fd) })
}

#[unsafe(no_mangle)]
extern "C" fn settings_client_start_connect(
    localhost: bool,
    port: u16,
    timeout_ms: u32,
) -> *mut c_void {
    let end = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    let mut connecting = Some(open_stream(localhost, port, timeout_ms));
    pending::start_cancellable(move || {
        let handle = connecting.take().expect("connect already selected");
        let socket = match handle {
            Ok(socket) => socket,
            Err(error) => return Poll::Ready(End::ClientConnect(Err(error))),
        };
        // A nonblocking connect reports its final SO_ERROR after writable readiness.
        // Reading it before that point can race the kernel completing the connection.
        let ready = unsafe { settings_client_connect_ready(socket.as_raw_fd()) };
        if ready < 0 {
            return Poll::Ready(End::ClientConnect(Err(io::Error::last_os_error())));
        }
        if ready > 0 {
            let result = socket
                .take_error()
                .and_then(|error| error.map_or(Ok(socket), Err));
            return Poll::Ready(End::ClientConnect(result));
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Poll::Ready(End::ClientConnect(Err(io::ErrorKind::TimedOut.into())));
        }
        let wait = Wait::writable(&socket).or_after(left);
        connecting = Some(Ok(socket));
        Poll::Pending(wait)
    })
}

#[repr(C)]
struct ConnectTags {
    connected: i32,
    refused: i32,
    timed_out: i32,
    unreachable: i32,
    cancelled: i32,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_client_complete_connect(
    pending: *mut c_void,
    owner: *mut *mut ClientConnection,
    reason: *mut c_void,
    tags: ConnectTags,
) -> i32 {
    let message = match unsafe { pending::complete(pending) } {
        End::ClientConnect(Ok(stream)) => {
            unsafe { owner.write(Box::into_raw(Box::new(ClientConnection { stream }))) };
            return tags.connected;
        }
        End::ClientConnect(Err(error)) => match error.kind() {
            io::ErrorKind::ConnectionRefused => return tags.refused,
            io::ErrorKind::TimedOut => return tags.timed_out,
            _ => error.to_string(),
        },
        End::Cancelled => return tags.cancelled,
        End::PollError(message) => message,
        _ => unreachable!("selected a different operation for connect"),
    };
    unsafe { settings_client_store_text(reason, message.as_ptr(), message.len()) };
    tags.unreachable
}

#[unsafe(no_mangle)]
extern "C" fn settings_client_start_close() -> *mut c_void {
    pending::start(|| Poll::Ready(End::ClientClose))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_client_complete_close(
    state: *mut c_void,
    owner: *mut ClientConnection,
) {
    assert!(matches!(
        unsafe { pending::complete(state) },
        End::ClientClose
    ));
    unsafe { settings_client_release(owner) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_client_release(owner: *mut ClientConnection) {
    let owner = unsafe { Box::from_raw(owner) };
    drop(owner.stream);
}

#[unsafe(no_mangle)]
extern "C" fn settings_client_start_sleep(ms: u32) -> *mut c_void {
    let end = Instant::now() + Duration::from_millis(u64::from(ms));
    pending::start_cancellable(move || {
        let after = end.saturating_duration_since(Instant::now());
        if after.is_zero() {
            Poll::Ready(End::ClientElapsed)
        } else {
            Poll::Pending(Wait {
                fd: -1,
                writable: false,
                after,
            })
        }
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_client_complete_sleep(state: *mut c_void) -> bool {
    match unsafe { pending::complete(state) } {
        End::ClientElapsed => true,
        End::Cancelled => false,
        _ => unreachable!("selected a different operation for sleep"),
    }
}
