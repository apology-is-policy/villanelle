//! Let a short reservation expire during a header wait and a partial put.
use super::observer::{Peer, field, value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

fn wait(p: &mut Peer, name: &str, target: u64) -> String {
    let start = Instant::now();
    loop {
        let report = p.document(b"stats\r\n");
        let observed = value(&report, name).parse::<u64>().unwrap();
        if observed == target {
            return report;
        }
        assert!(
            observed < target && start.elapsed() < Duration::from_secs(5),
            "{name} stayed at {observed}, expected {target}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn job(p: &mut Peer, id: u64, state: &str, timeouts: u64) {
    let report = p.document(format!("stats-job {id}\r\n").as_bytes());
    assert_eq!(value(&report, "state"), state);
    field(&report, "id", id);
    field(&report, "reserves", 1);
    field(&report, "timeouts", timeouts);
    field(&report, "releases", 0);
}

pub fn exercise(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    let mut idle = Peer::new(addr);
    let mut upload = Peer::new(addr);
    p.exchange(b"put 4 120 1 1\r\na\r\n", "INSERTED 1");
    p.exchange(b"put 6 0 120 1\r\nb\r\n", "INSERTED 2");
    p.exchange(b"put 5 0 1 1\r\nc\r\n", "INSERTED 3");

    idle.exchange(b"reserve-job 2\r\n", "RESERVED 2 1");
    assert_eq!(idle.line(), "b");
    idle.exchange(b"reserve-job 1\r\n", "RESERVED 1 1");
    assert_eq!(idle.line(), "a");
    upload.exchange(b"reserve-job 3\r\n", "RESERVED 3 1");
    assert_eq!(upload.line(), "c");
    upload.send(b"put 9 0 120 2\r\nx");

    // The second producer has supplied its header. Neither worker
    // sends another byte until the producer observes both timeouts.
    let before = wait(&mut p, "current-producers", 2);
    field(&before, "current-jobs-reserved", 3);
    field(&before, "current-workers", 2);
    field(&before, "job-timeouts", 0);
    let after = wait(&mut p, "job-timeouts", 2);
    field(&after, "current-jobs-reserved", 1);
    field(&after, "current-jobs-ready", 2);
    field(&after, "current-jobs-delayed", 0);
    job(&mut p, 1, "ready", 1);
    job(&mut p, 2, "reserved", 0);
    job(&mut p, 3, "ready", 1);

    idle.exchange(b"touch 1\r\n", "NOT_FOUND");
    idle.exchange(b"touch 2\r\n", "TOUCHED");
    upload.exchange(b"y\r\ntouch 3\r\n", "INSERTED 4");
    assert_eq!(upload.line(), "NOT_FOUND");
    p.exchange(b"peek 4\r\n", "FOUND 4 2");
    assert_eq!(p.line(), "xy");
    idle.quit();
    job(&mut p, 2, "ready", 0);
    upload.quit();
    let done = p.document(b"stats\r\n");
    field(&done, "job-timeouts", 2);
    field(&done, "current-workers", 0);
    field(&done, "current-jobs-ready", 4);
    field(&done, "current-jobs-reserved", 0);
    p.quit();
}
