//! Explicit reservation by job ID, including claims on a paused tube.
mod log_server;
mod observer;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use std::{env, fs, path::Path};

fn job(p: &mut Peer, id: u64, state: &str, priority: u64, counts: [u64; 3]) {
    let report = p.document(format!("stats-job {id}\r\n").as_bytes());
    assert_eq!(value(&report, "state"), state);
    field(&report, "id", id);
    field(&report, "pri", priority);
    field(&report, "reserves", counts[0]);
    field(&report, "releases", counts[1]);
    field(&report, "buries", counts[2]);
    field(&report, "timeouts", 0);
}

fn counts(p: &mut Peer, workers: u64, states: [u64; 4]) {
    let all = p.document(b"stats\r\n");
    field(&all, "current-workers", workers);
    field(&all, "current-waiting", 0);
    let tube = p.document(b"stats-tube default\r\n");
    for (name, count) in ["ready", "delayed", "buried", "reserved"]
        .into_iter()
        .zip(states)
    {
        let key = format!("current-jobs-{name}");
        field(&all, &key, count);
        field(&tube, &key, count);
    }
}

fn claim(owner: &mut Peer, id: u64, body: &str) {
    owner.exchange(
        format!("reserve-job {id}\r\n").as_bytes(),
        &format!("RESERVED {id} {}", body.len()),
    );
    assert_eq!(owner.line(), body);
}

fn observe(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    let mut a = Peer::new(addr);
    let mut b = Peer::new(addr);
    p.exchange(b"put 4 0 120 3\r\none\r\n", "INSERTED 1");
    p.exchange(b"put 5 120 120 3\r\ntwo\r\n", "INSERTED 2");
    p.exchange(b"pause-tube default 120\r\n", "PAUSED");
    a.exchange(b"reserve-job 3\r\n", "NOT_FOUND");
    counts(&mut p, 0, [1, 1, 0, 0]);

    claim(&mut a, 2, "two");
    job(&mut p, 2, "reserved", 5, [1, 0, 0]);
    counts(&mut p, 1, [1, 0, 0, 1]);
    a.exchange(b"reserve-job 2\r\n", "NOT_FOUND");
    for request in [
        "reserve-job 2",
        "touch 2",
        "release 2 6 0",
        "bury 2 7",
        "delete 2",
    ] {
        b.exchange(format!("{request}\r\n").as_bytes(), "NOT_FOUND");
    }
    counts(&mut p, 1, [1, 0, 0, 1]);
    a.exchange(b"touch 2\r\n", "TOUCHED");
    a.exchange(b"bury 2 8\r\n", "BURIED");
    job(&mut p, 2, "buried", 8, [1, 0, 1]);
    counts(&mut p, 1, [1, 0, 1, 0]);

    claim(&mut b, 2, "two");
    claim(&mut b, 1, "one");
    counts(&mut p, 2, [0, 0, 0, 2]);
    b.exchange(b"release 2 9 120\r\n", "RELEASED");
    job(&mut p, 2, "delayed", 9, [2, 1, 1]);
    b.exchange(b"release 1 11 0\r\n", "RELEASED");
    job(&mut p, 1, "ready", 11, [1, 1, 0]);
    counts(&mut p, 2, [1, 1, 0, 0]);

    claim(&mut a, 1, "one");
    claim(&mut a, 2, "two");
    a.exchange(b"delete 1\r\n", "DELETED");
    counts(&mut p, 2, [0, 0, 0, 1]);
    b.exchange(b"reserve-job 1\r\n", "NOT_FOUND");
    a.quit();
    job(&mut p, 2, "ready", 9, [3, 1, 1]);
    counts(&mut p, 1, [1, 0, 0, 0]);
    claim(&mut b, 2, "two");
    b.exchange(b"delete 2\r\n", "DELETED");
    counts(&mut p, 1, [0, 0, 0, 0]);
    b.quit();
    counts(&mut p, 0, [0, 0, 0, 0]);
    p.quit();
    println!("Six explicit claims during a pause. One disconnect returned job 2.");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: holds SERVER_OR_LOOPBACK_ADDRESS");
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_holds_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        observe(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
