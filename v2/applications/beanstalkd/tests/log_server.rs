//! Start the pinned server on loopback with one small segment.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        self.0.wait().unwrap();
    }
}

pub fn run(upstream: &Path, dir: &Path, test: impl FnOnce(&mut TcpStream)) {
    limited(upstream, dir, 65535, test)
}

pub fn limited(upstream: &Path, dir: &Path, size: u32, test: impl FnOnce(&mut TcpStream)) {
    configured(upstream, dir, size, 4096, test)
}

pub fn configured(
    upstream: &Path,
    dir: &Path,
    size: u32,
    file: u32,
    test: impl FnOnce(&mut TcpStream),
) {
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut server = Server(
        Command::new(upstream)
            .args(["-l", "127.0.0.1", "-p", &addr.port().to_string(), "-b"])
            .arg(dir)
            .args(["-s", &file.to_string(), "-f", "0", "-z", &size.to_string()])
            .spawn()
            .unwrap(),
    );
    let limit = Duration::from_secs(5);
    let start = Instant::now();
    loop {
        assert_eq!(server.0.try_wait().unwrap(), None, "upstream exited");
        match TcpStream::connect_timeout(&addr, limit) {
            Ok(mut peer) => {
                peer.set_read_timeout(Some(limit)).unwrap();
                peer.set_write_timeout(Some(limit)).unwrap();
                test(&mut peer);
                assert_eq!(server.0.try_wait().unwrap(), None);
                return;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::ConnectionRefused && start.elapsed() < limit =>
            {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("upstream listener: {e}"),
        }
    }
}

pub fn expect(peer: &mut TcpStream, request: &[u8], reply: &[u8]) {
    peer.write_all(request).unwrap();
    let mut got = vec![0; reply.len()];
    peer.read_exact(&mut got).unwrap();
    assert_eq!(got, reply, "request {request:?}");
}
