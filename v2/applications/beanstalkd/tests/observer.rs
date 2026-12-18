//! A loopback client for command lines and length-delimited reports.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub struct Peer(BufReader<TcpStream>);

impl Peer {
    pub fn new(address: SocketAddr) -> Self {
        let limit = Duration::from_secs(5);
        let socket = TcpStream::connect_timeout(&address, limit).unwrap();
        socket.set_read_timeout(Some(limit)).unwrap();
        socket.set_write_timeout(Some(limit)).unwrap();
        Self(BufReader::new(socket))
    }

    pub fn send(&mut self, data: &[u8]) {
        self.0.get_mut().write_all(data).unwrap();
    }

    pub fn line(&mut self) -> String {
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        line.strip_suffix("\r\n").expect("reply line").to_owned()
    }

    pub fn exchange(&mut self, command: &[u8], reply: &str) {
        self.send(command);
        assert_eq!(self.line(), reply);
    }

    pub fn document(&mut self, command: &[u8]) -> String {
        self.send(command);
        let line = self.line();
        let size: usize = line.strip_prefix("OK ").unwrap().parse().unwrap();
        assert!(size < 16384);
        let mut body = vec![0; size];
        self.0.read_exact(&mut body).unwrap();
        assert_eq!(self.line(), "");
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with("---\n") && text.ends_with('\n'));
        text
    }

    pub fn quit(mut self) {
        self.send(b"quit\r\n");
        assert_eq!(self.0.read(&mut [0]).unwrap(), 0);
    }
}

pub fn value<'a>(text: &'a str, name: &str) -> &'a str {
    let mut values = text.lines().filter_map(|line| {
        let (key, value) = line.split_once(": ")?;
        (key == name).then_some(value)
    });
    let observed = values.next().expect(name);
    assert!(values.next().is_none(), "duplicate {name}");
    observed
}

pub fn field(text: &str, name: &str, expected: u64) {
    assert_eq!(value(text, name), expected.to_string(), "{name}");
}
