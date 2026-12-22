//! A server with few descriptors, or held still while its peers go on. These
//! stand apart from `process.rs`, which programs include that hold no server.
use crate::process::Server;
use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(10);

impl Server {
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
}
