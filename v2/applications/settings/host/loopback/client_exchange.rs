//! One nonblocking settings GET and its length-framed UTF-8 reply.
use crate::{
    client::ClientConnection,
    pending::{self, End},
    rust_api::{Poll, Wait},
    settings_response::Response,
};
use std::{
    ffi::c_void,
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

pub(crate) enum Exchange {
    Replied(u32, String),
    TimedOut,
    Reset,
}

struct Request {
    sent: usize,
    response: Response,
    deadline: Instant,
}

impl Request {
    fn poll(&mut self, mut stream: &TcpStream, bytes: &[u8]) -> Poll<Exchange> {
        let now = Instant::now();
        if now >= self.deadline {
            return Poll::Ready(Exchange::TimedOut);
        }
        let wait = if self.sent < bytes.len() {
            match stream.write(&bytes[self.sent..]) {
                Ok(0) => return Poll::Ready(Exchange::Reset),
                Ok(count) => self.sent += count,
                Err(err)
                    if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Poll::Ready(Exchange::Reset),
            }
            if self.sent < bytes.len() {
                Wait::writable(stream)
            } else {
                Wait::readable(stream)
            }
        } else {
            let mut chunk = [0; 8192];
            match stream.read(&mut chunk) {
                Ok(0) => return Poll::Ready(Exchange::Reset),
                Ok(count) => match self.response.push(&chunk[..count]) {
                    Ok(Some((status, body))) => {
                        return Poll::Ready(Exchange::Replied(status, body));
                    }
                    Ok(None) => (),
                    Err(_) => return Poll::Ready(Exchange::Reset),
                },
                Err(err)
                    if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Poll::Ready(Exchange::Reset),
            }
            Wait::readable(stream)
        };
        Poll::Pending(wait.or_after(self.deadline.saturating_duration_since(Instant::now())))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_client_exchange_start(
    connection: *const ClientConnection,
    data: *const u8,
    len: usize,
    timeout_ms: u32,
) -> *mut c_void {
    let mut request = Request {
        sent: 0,
        response: Response::default(),
        deadline: Instant::now() + Duration::from_millis(timeout_ms.into()),
    };
    // The suspended extern borrows the connection and request until selection
    // or withdrawal. The wait owns its parser and never closes the socket.
    pending::start_cancellable(move || {
        let bytes = if len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(data, len) }
        };
        request
            .poll(unsafe { &(*connection).stream }, bytes)
            .map(End::ClientExchange)
    })
}

#[repr(C)]
struct Tags {
    replied: i32,
    timed_out: i32,
    reset: i32,
    cancelled: i32,
}

unsafe extern "C" {
    fn settings_client_store_text(out: *mut c_void, data: *const u8, len: usize);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn settings_client_exchange_complete(
    state: *mut c_void,
    status: *mut u32,
    body: *mut c_void,
    tags: Tags,
) -> i32 {
    match unsafe { pending::complete(state) } {
        End::ClientExchange(Exchange::Replied(code, text)) => {
            unsafe {
                status.write(code);
                settings_client_store_text(body, text.as_ptr(), text.len());
            }
            tags.replied
        }
        End::ClientExchange(Exchange::TimedOut) => tags.timed_out,
        End::ClientExchange(Exchange::Reset) | End::PollError(_) => tags.reset,
        End::Cancelled => tags.cancelled,
        _ => unreachable!("selected a different operation for an exchange"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Shutdown, TcpListener};

    #[test]
    fn incomplete_reply_waits_then_reports_peer_close_or_deadline() {
        let wire = b"GET /settings HTTP/1.1\r\nHost: local\r\n\r\n";
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.set_nonblocking(true).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        let mut call = Request {
            sent: 0,
            response: Response::default(),
            deadline: Instant::now() + Duration::from_secs(5),
        };
        let Poll::Pending(next) = call.poll(&client, wire) else {
            panic!("request must await reply")
        };
        assert!(!next.writable);
        let mut observed = vec![0; wire.len()];
        peer.read_exact(&mut observed).unwrap();
        assert_eq!(observed, wire);
        peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nxy")
            .unwrap();
        assert!(matches!(call.poll(&client, wire), Poll::Pending(_)));
        peer.shutdown(Shutdown::Write).unwrap();
        loop {
            match call.poll(&client, wire) {
                Poll::Pending(_) => std::thread::sleep(Duration::from_millis(1)),
                Poll::Ready(Exchange::Reset) => break,
                Poll::Ready(_) => panic!("incomplete response must report the peer close"),
            }
        }

        call.deadline = Instant::now();
        assert!(matches!(
            call.poll(&client, wire),
            Poll::Ready(Exchange::TimedOut)
        ));
    }
}
