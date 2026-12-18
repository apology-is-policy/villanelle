//! Run a loopback server and bound all waits for its output.
use std::{
    io::{BufRead, BufReader, Read},
    net::{SocketAddr, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(10);

pub struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Server {
    pub fn spawn(exe: &Path, args: &[&str]) -> Self {
        Self::with_stdout(exe, args, Stdio::piped())
    }

    pub fn with_stdout(exe: &Path, args: &[&str], out: Stdio) -> Self {
        Self(
            Command::new(exe)
                .args(args)
                .stdout(out)
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }

    pub fn address(&mut self) -> SocketAddr {
        let stdout = self.0.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let _ = tx.send((line, reader));
        });
        let (line, reader) = rx.recv_timeout(LIMIT).expect("listener announcement");
        let address: SocketAddr = line.trim_end().parse().expect("bound address");
        assert!(address.ip().is_loopback() && address.port() != 0);
        assert_eq!(line, format!("127.0.0.1:{}\n", address.port()));
        assert!(reader.buffer().is_empty());
        self.0.stdout = Some(reader.into_inner());
        address
    }

    pub fn signal(&self, name: &str) {
        assert!(
            Command::new("kill")
                .arg(name)
                .arg(self.0.id().to_string())
                .status()
                .unwrap()
                .success()
        );
    }

    pub fn expect(mut self, code: i32, stdout: &str, stderr: &str) {
        let start = Instant::now();
        let status = loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                break status;
            }
            assert!(start.elapsed() < LIMIT, "server did not stop");
            thread::sleep(Duration::from_millis(5));
        };
        let mut out = String::new();
        let mut err = String::new();
        if let Some(mut pipe) = self.0.stdout.take() {
            pipe.read_to_string(&mut out).unwrap();
        }
        self.0
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut err)
            .unwrap();
        assert_eq!(status.code(), Some(code), "{status} {out} {err}");
        assert_eq!(out, stdout);
        assert_eq!(err, stderr);
    }
}

pub fn connect(address: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&address, LIMIT).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    stream.set_write_timeout(Some(LIMIT)).unwrap();
    stream
}
