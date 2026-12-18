//! Start before the signal, finish after it and continue using the same peer.
use super::observer::{Peer, field, value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

fn until(peer: &mut Peer, key: &str, target: &str) -> String {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let report = peer.document(b"stats\r\n");
        if value(&report, key) == target {
            return report;
        }
        assert!(Instant::now() < end, "waiting for {key}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn exercise(address: SocketAddr, pid: u32, signal: impl Fn()) {
    let mut observer = Peer::new(address);
    let start = observer.document(b"stats\r\n");
    assert!(value(&start, "pid") == pid.to_string(), "unexpected server");
    let mut sender = Peer::new(address);
    observer.exchange(b"put 1 0 1 1\r\nx\r\n", "INSERTED 1");

    // Wait for the upload to start on the server. A completed TCP
    // write does not by itself prove that the header was read.
    sender.send(b"put 1 0 1 2\r\na");
    let before = until(&mut observer, "cmd-put", "2");
    assert_eq!(value(&before, "draining"), "false");
    field(&before, "total-jobs", 1);
    field(&before, "current-producers", 2);
    signal();
    let after = until(&mut observer, "draining", "true");
    field(&after, "cmd-put", 2);
    field(&after, "current-jobs-ready", 1);
    sender.exchange(b"b\r\npeek 2\r\n", "DRAINING");
    assert_eq!(sender.line(), "NOT_FOUND");
    sender.exchange(b"peek 1\r\n", "FOUND 1 1");
    assert_eq!(sender.line(), "x");

    // Errors that precede insertion keep their own replies.
    sender.exchange(b"put 1 0 1 x\r\n", "BAD_FORMAT");
    sender.exchange(b"put 1 0 1 1\r\ny!!", "EXPECTED_CRLF");
    sender.send(b"put 1 0 1 65536\r\n");
    sender.send(&[0; 65536]);
    sender.exchange(b"\r\n", "JOB_TOO_BIG");
    sender.exchange(b"put 1 0 1 0\r\n\r\n", "DRAINING");

    signal();
    let mut late = Peer::new(address);
    late.exchange(b"put 1 0 1 1\r\nz\r\n", "DRAINING");
    let report = observer.document(b"stats\r\n");
    assert_eq!(value(&report, "draining"), "true");
    field(&report, "cmd-put", 6);
    field(&report, "current-producers", 3);
    field(&report, "current-connections", 3);
    field(&report, "total-jobs", 1);
    field(&report, "current-jobs-ready", 1);
    late.exchange(b"delete 1\r\n", "DELETED");
    late.exchange(b"peek-ready\r\n", "NOT_FOUND");
    for command in [b"stats\r\n".as_slice(), b"stats-tube default\r\n"] {
        let empty = observer.document(command);
        field(&empty, "total-jobs", 1);
        field(&empty, "current-jobs-ready", 0);
        field(&empty, "cmd-delete", 1);
    }
    late.quit();
    sender.quit();
    observer.quit();
}
