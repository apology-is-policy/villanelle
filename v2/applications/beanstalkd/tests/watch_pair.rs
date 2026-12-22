//! Wait for the worker on both lines before changing the queue.
use super::observer::{Peer, field, value};
use std::time::{Duration, Instant};

pub fn pending(p: &mut Peer, w: &mut Peer, held: u64) {
    w.send(b"reserve\r\n");
    let start = Instant::now();
    loop {
        let all = p.document(b"stats\r\n");
        field(&all, "current-jobs-reserved", held);
        match value(&all, "current-waiting") {
            "1" => break,
            "0" if start.elapsed() < Duration::from_secs(5) => std::thread::yield_now(),
            count => panic!("expected one waiting worker, saw {count}"),
        }
    }
    for tube in ["red", "blue"] {
        let report = p.document(format!("stats-tube {tube}\r\n").as_bytes());
        field(&report, "current-waiting", 1);
    }
}
