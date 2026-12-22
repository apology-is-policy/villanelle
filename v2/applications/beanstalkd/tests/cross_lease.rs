//! Hand a named job to a waiting worker on expiry, release or disconnect.
mod observer;
mod watch_pair;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use watch_pair::pending;

fn claim(p: &mut Peer, owner: &mut Peer, tube: &str, id: u64, pri: u32, ttr: u32) {
    p.exchange(
        format!("use {tube}\r\n").as_bytes(),
        &format!("USING {tube}"),
    );
    p.exchange(
        format!("put {pri} 0 {ttr} 1\r\n{id}\r\n").as_bytes(),
        &format!("INSERTED {id}"),
    );
    owner.exchange(
        format!("reserve-job {id}\r\n").as_bytes(),
        &format!("RESERVED {id} 1"),
    );
    assert_eq!(owner.line(), id.to_string());
}

fn receive(w: &mut Peer, p: &mut Peer, id: u64, tube: &str, timeouts: u64, releases: u64) {
    println!("Waiting for job {id} on {tube}");
    assert_eq!(w.line(), format!("RESERVED {id} 1"));
    assert_eq!(w.line(), id.to_string());
    let job = p.document(format!("stats-job {id}\r\n").as_bytes());
    assert_eq!(value(&job, "state"), "reserved");
    field(&job, "id", id);
    field(&job, "reserves", 2);
    field(&job, "timeouts", timeouts);
    field(&job, "releases", releases);
    for name in ["red", "blue"] {
        let report = p.document(format!("stats-tube {name}\r\n").as_bytes());
        field(&report, "current-waiting", 0);
        field(&report, "current-jobs-reserved", u64::from(name == tube));
    }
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
    let mut owner = Peer::new(addr);
    let p = &mut producer;
    let w = &mut worker;
    w.exchange(b"watch red\r\n", "WATCHING 2");
    w.exchange(b"watch blue\r\n", "WATCHING 3");
    w.exchange(b"ignore default\r\n", "WATCHING 2");

    // The owner reads no further commands. Only its reservation clock can wake it.
    claim(p, &mut owner, "red", 1, 7, 2);
    pending(p, w, 1);
    receive(w, p, 1, "red", 1, 0);
    owner.exchange(b"delete 1\r\n", "NOT_FOUND");
    w.exchange(b"delete 1\r\n", "DELETED");

    claim(p, &mut owner, "blue", 2, 8, 120);
    pending(p, w, 1);
    owner.exchange(b"release 2 4 1\r\n", "RELEASED");
    receive(w, p, 2, "blue", 0, 1);
    owner.exchange(b"touch 2\r\n", "NOT_FOUND");
    w.exchange(b"delete 2\r\n", "DELETED");

    // A worker can take the older claim before the owner gives up
    // its next job, even when that job has higher priority.
    claim(p, &mut owner, "red", 3, 9, 120);
    claim(p, &mut owner, "blue", 4, 1, 120);
    pending(p, w, 2);
    owner.quit();
    receive(w, p, 3, "red", 0, 0);
    field(&p.document(b"stats-tube blue\r\n"), "current-jobs-ready", 1);
    w.exchange(b"delete 3\r\n", "DELETED");
    w.send(b"reserve-with-timeout 0\r\n");
    receive(w, p, 4, "blue", 0, 0);
    w.exchange(b"delete 4\r\n", "DELETED");
    let all = p.document(b"stats\r\n");
    field(&all, "current-waiting", 0);
    field(&all, "current-jobs-reserved", 0);
    field(&all, "current-jobs-ready", 0);
    field(&all, "job-timeouts", 1);
    worker.quit();
    producer.quit();
    println!("One expiry, one delayed release and two claims returned in order.");
}
