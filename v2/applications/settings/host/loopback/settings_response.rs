//! Read a single length-framed UTF-8 reply from the settings GET service.
use std::{io, mem, str};

const MAX_HEADER: usize = 16 * 1024;
const MAX_BODY: usize = 2 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Response {
    bytes: Vec<u8>,
    frame: Option<(u32, usize)>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

impl Response {
    pub(crate) fn push(&mut self, data: &[u8]) -> io::Result<Option<(u32, String)>> {
        let mut tail = data;
        if self.frame.is_none() {
            let from = self.bytes.len().saturating_sub(3);
            let take = data.len().min(MAX_HEADER - self.bytes.len());
            self.bytes.extend_from_slice(&data[..take]);
            let Some(delimiter) = self.bytes[from..].windows(4).position(|w| w == b"\r\n\r\n")
            else {
                if self.bytes.len() == MAX_HEADER {
                    return Err(invalid("settings response header exceeds limit"));
                }
                return Ok(None);
            };
            let end = from + delimiter + 4;
            self.frame = Some(parse_header(&self.bytes[..end])?);
            self.bytes.drain(..end);
            tail = &data[take..];
        }

        let (status, length) = self.frame.expect("parsed response header");
        if self.bytes.len() > length || tail.len() > length - self.bytes.len() {
            return Err(invalid("bytes beyond the settings response"));
        }
        self.bytes.extend_from_slice(tail);
        if self.bytes.len() < length {
            return Ok(None);
        }
        let body = String::from_utf8(mem::take(&mut self.bytes))
            .map_err(|_| invalid("settings response body is not UTF-8"))?;
        Ok(Some((status, body)))
    }
}

fn parse_header(bytes: &[u8]) -> io::Result<(u32, usize)> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut response = httparse::Response::new(&mut headers);
    if response.parse(bytes) != Ok(httparse::Status::Complete(bytes.len()))
        || response.version != Some(1)
    {
        return Err(invalid("expected a complete HTTP/1.1 response"));
    }
    let status = response
        .code
        .ok_or_else(|| invalid("missing response status"))?;
    let mut length = None;
    for header in response.headers.iter() {
        if header.name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(invalid("settings response requires a fixed length"));
        }
        if header.name.eq_ignore_ascii_case("content-length") {
            let digits = header.value;
            if length.is_some() || digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
                return Err(invalid("invalid settings response length"));
            }
            length = str::from_utf8(digits)
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&n| n <= MAX_BODY);
            if length.is_none() {
                return Err(invalid("settings response body exceeds limit"));
            }
        }
    }
    Ok((
        u32::from(status),
        length.ok_or_else(|| invalid("missing settings response length"))?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http;
    use std::net::{Ipv4Addr, TcpListener, TcpStream};

    #[test]
    fn reads_the_settings_writer_at_every_possible_split() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for (status, body) in [(200, "a🦊\0"), (404, "absent"), (500, ""), (503, "busy")] {
            let _peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let connection = http::Connection::new(listener.accept().unwrap().0);
            let bytes = http::response(&connection, status, body, "application/json", "").unwrap();
            for split in 0..bytes.len() {
                let mut parser = Response::default();
                assert_eq!(parser.push(&bytes[..split]).unwrap(), None);
                assert_eq!(
                    parser.push(&bytes[split..]).unwrap(),
                    Some((status, body.into()))
                );
            }
            let mut parser = Response::default();
            for byte in &bytes[..bytes.len() - 1] {
                assert_eq!(parser.push(std::slice::from_ref(byte)).unwrap(), None);
            }
            assert_eq!(
                parser.push(&bytes[bytes.len() - 1..]).unwrap(),
                Some((status, body.into()))
            );
        }
    }

    #[test]
    fn rejects_invalid_lengths_encoding_and_extra_data() {
        for (head, body) in [
            ("", &b""[..]),
            ("Content-Length: +1\r\n", b"a"),
            ("Content-Length: 1\r\nContent-Length: 1\r\n", b"a"),
            ("Content-Length: 2097153\r\n", b""),
            ("Transfer-Encoding: chunked\r\nContent-Length: 1\r\n", b"a"),
            ("Content-Length: 0\r\n", b"x"),
            ("Content-Length: 1\r\n", &[255]),
        ] {
            let mut bytes = format!("HTTP/1.1 200 OK\r\n{head}\r\n").into_bytes();
            bytes.extend_from_slice(body);
            assert_eq!(
                Response::default().push(&bytes).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        assert!(Response::default().push(&vec![b'x'; MAX_HEADER]).is_err());
    }
}
