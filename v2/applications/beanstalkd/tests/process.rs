//! Run a queue server and bound all waits for its output.
use std::{
    io::{BufRead, BufReader, Read},
    net::SocketAddr,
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

    /// Give the server a table of `files` descriptors.
    pub fn limited(exe: &Path, args: &[&str], files: u32) -> Self {
        Self(
            Command::new("sh")
                .arg("-c")
                .arg(format!("ulimit -n {files} && exec \"$0\" \"$@\""))
                .arg(exe)
                .args(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }

    pub fn announcement(&mut self) -> String {
        let stdout = self.0.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let _ = tx.send((line, reader));
        });
        let (line, reader) = rx.recv_timeout(LIMIT).expect("listener announcement");
        assert!(reader.buffer().is_empty());
        self.0.stdout = Some(reader.into_inner());
        line
    }

    pub fn address(&mut self) -> SocketAddr {
        let line = self.announcement();
        let address: SocketAddr = line.trim_end().parse().expect("bound address");
        assert!(address.ip().is_loopback() && address.port() != 0);
        assert_eq!(line, format!("127.0.0.1:{}\n", address.port()));
        address
    }

    pub fn id(&self) -> u32 {
        self.0.id()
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

    /// Hold the process still. What its peers do until `resume` comes
    /// before its next system call.
    pub fn pause(&self) {
        self.signal("-STOP");
        let start = Instant::now();
        while !self.is_paused() {
            assert!(start.elapsed() < LIMIT, "the server did not pause");
        }
    }

    pub fn resume(&self) {
        self.signal("-CONT");
    }

    fn is_paused(&self) -> bool {
        let state = Command::new("ps")
            .args(["-o", "stat=", "-p", &self.id().to_string()])
            .output()
            .unwrap();
        assert!(state.status.success());
        state.stdout.first() == Some(&b'T')
    }

    pub fn expect(self, code: i32, stdout: &str, stderr: &str) {
        assert_eq!(self.stopped(code, stdout), stderr);
    }

    /// The standard error of a server that has stopped as expected.
    pub fn stopped(mut self, code: i32, stdout: &str) -> String {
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
        err
    }
}
