//! Observe an earlier alarm on another tube without sending a command to wake the server.
mod observer;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

fn put(p: &mut Peer, tube: &str, id: u64, priority: u32, delay: u32) {
    p.exchange(
        format!("use {tube}\r\n").as_bytes(),
        &format!("USING {tube}"),
    );
    p.exchange(
        format!("put {priority} {delay} 120 {}\r\n{tube}\r\n", tube.len()).as_bytes(),
        &format!("INSERTED {id}"),
    );
}

fn pending(p: &mut Peer, w: &mut Peer) {
    w.send(b"reserve\r\n");
    let start = Instant::now();
    loop {
        let all = p.document(b"stats\r\n");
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

fn receive(w: &mut Peer, p: &mut Peer, id: u64, tube: &str) {
    // Read before sending anything else. A command can tick the queue.
    println!("Waiting for job {id} on {tube}");
    assert_eq!(w.line(), format!("RESERVED {id} {}", tube.len()));
    assert_eq!(w.line(), tube);
    let all = p.document(b"stats\r\n");
    field(&all, "current-waiting", 0);
    field(&all, "current-jobs-reserved", 1);
    for name in ["red", "blue"] {
        let report = p.document(format!("stats-tube {name}\r\n").as_bytes());
        field(&report, "current-waiting", 0);
        field(&report, "current-jobs-reserved", u64::from(name == tube));
    }
    w.exchange(format!("delete {id}\r\n").as_bytes(), "DELETED");
}

fn main() {
    let addr: SocketAddr = std::env::args()
        .nth(1)
        .expect("loopback address")
        .parse()
        .unwrap();
    assert!(addr.ip().is_loopback());
    let mut producer = Peer::new(addr);
    let mut worker = Peer::new(addr);
    let p = &mut producer;
    let w = &mut worker;
    w.exchange(b"watch red\r\n", "WATCHING 2");
    w.exchange(b"ignore default\r\n", "WATCHING 1");
    w.exchange(b"watch blue\r\n", "WATCHING 2");

    // The listener has a long alarm on red. A put on blue shortens it.
    put(p, "red", 1, 8, 120);
    pending(p, w);
    put(p, "blue", 2, 1, 1);
    receive(w, p, 2, "blue");
    field(&p.document(b"stats\r\n"), "current-jobs-delayed", 1);

    // Shorten a pause with a job waiting behind it.
    p.exchange(b"pause-tube red 120\r\n", "PAUSED");
    put(p, "red", 3, 5, 0);
    pending(p, w);
    p.exchange(b"pause-tube red 1\r\n", "PAUSED");
    receive(w, p, 3, "red");

    // Kicking blue leaves the earlier job on red delayed.
    put(p, "blue", 4, 2, 120);
    pending(p, w);
    p.exchange(b"kick 1\r\n", "KICKED 1");
    receive(w, p, 4, "blue");
    let prior = p.document(b"stats-job 1\r\n");
    assert_eq!(value(&prior, "state"), "delayed");
    field(&prior, "reserves", 0);
    p.exchange(b"delete 1\r\n", "DELETED");

    // With both jobs ready, equal priority goes to the lower job ID,
    // even though blue comes last in both lists.
    put(p, "blue", 5, 3, 0);
    put(p, "red", 6, 3, 0);
    for (id, tube) in [(5, "blue"), (6, "red")] {
        w.send(b"reserve-with-timeout 0\r\n");
        receive(w, p, id, tube);
    }
    w.exchange(b"reserve-with-timeout 0\r\n", "TIMED_OUT");
    let all = p.document(b"stats\r\n");
    for name in ["ready", "delayed", "reserved", "buried"] {
        field(&all, &format!("current-jobs-{name}"), 0);
    }
    field(&all, "current-waiting", 0);
    worker.quit();
    producer.quit();
    println!("Jobs 2, 3, 4, 5 and 6 reached the waiting or polling worker. Job 1 stayed delayed.");
}
