//! Distinguish dispatch after each enqueue from dispatch after a whole batch.
mod log_server;
mod observer;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use std::{env, fs, path::Path};

fn waiting(p: &mut Peer, count: u64) {
    let start = Instant::now();
    loop {
        let report = p.document(b"stats-tube default\r\n");
        if value(&report, "current-waiting") == count.to_string() {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "wanted {count} waiting: {report}"
        );
        std::thread::yield_now();
    }
    field(&p.document(b"stats\r\n"), "current-waiting", count);
}

fn enter(p: &mut Peer, a: &mut Peer, b: &mut Peer) {
    a.send(b"reserve\r\n");
    waiting(p, 1);
    b.send(b"reserve\r\n");
    waiting(p, 2);
}

fn put(p: &mut Peer, id: u64, priority: u64, delay: u64) {
    p.exchange(
        format!("put {priority} {delay} 120 1\r\n{id}\r\n").as_bytes(),
        &format!("INSERTED {id}"),
    );
}

fn received(worker: &mut Peer, id: u64) {
    assert_eq!(worker.line(), format!("RESERVED {id} 1"));
    assert_eq!(worker.line(), id.to_string());
}

fn collect(p: &mut Peer, a: &mut Peer, b: &mut Peer, ids: [u64; 2], kicks: u64, claims: u64) {
    waiting(p, 0);
    field(&p.document(b"stats\r\n"), "current-jobs-reserved", 2);
    for (worker, id) in [a, b].into_iter().zip(ids) {
        received(worker, id);
        let job = p.document(format!("stats-job {id}\r\n").as_bytes());
        field(&job, "kicks", kicks);
        field(&job, "reserves", claims);
        assert_eq!(value(&job, "state"), "reserved");
        let delete = format!("delete {id}\r\n");
        p.exchange(delete.as_bytes(), "NOT_FOUND");
        worker.exchange(delete.as_bytes(), "DELETED");
    }
    field(&p.document(b"stats\r\n"), "current-jobs-reserved", 0);
    println!("Clients A and B received {ids:?}.");
}

fn observe(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    let mut a = Peer::new(addr);
    let mut b = Peer::new(addr);

    // The delay heap yields 1 before 2. A gets the first turn.
    put(&mut p, 1, 9, 120);
    put(&mut p, 2, 1, 240);
    enter(&mut p, &mut a, &mut b);
    p.exchange(b"kick 2\r\n", "KICKED 2");
    collect(&mut p, &mut a, &mut b, [1, 2], 1, 1);

    // The last take leaves the cursor at one. B starts each
    // remaining round. Bury 4 before 3 despite its lower priority.
    put(&mut p, 3, 1, 0);
    put(&mut p, 4, 9, 0);
    for (id, pri) in [(4, 9), (3, 1)] {
        p.send(format!("reserve-job {id}\r\n").as_bytes());
        received(&mut p, id);
        p.exchange(format!("bury {id} {pri}\r\n").as_bytes(), "BURIED");
    }
    enter(&mut p, &mut a, &mut b);
    p.exchange(b"kick 2\r\n", "KICKED 2");
    collect(&mut p, &mut a, &mut b, [3, 4], 1, 2);

    let mut owner = Peer::new(addr);
    put(&mut p, 5, 9, 0);
    put(&mut p, 6, 1, 0);
    for id in [5, 6] {
        owner.send(format!("reserve-job {id}\r\n").as_bytes());
        received(&mut owner, id);
    }
    enter(&mut p, &mut a, &mut b);
    owner.quit();
    collect(&mut p, &mut a, &mut b, [6, 5], 0, 2);

    // While paused both jobs can become ready. Now priority wins.
    p.exchange(b"pause-tube default 120\r\n", "PAUSED");
    put(&mut p, 7, 9, 120);
    put(&mut p, 8, 1, 240);
    enter(&mut p, &mut a, &mut b);
    p.exchange(b"kick 2\r\n", "KICKED 2");
    let report = p.document(b"stats-tube default\r\n");
    field(&report, "current-waiting", 2);
    field(&report, "current-jobs-ready", 2);
    p.exchange(b"pause-tube default 0\r\n", "PAUSED");
    collect(&mut p, &mut a, &mut b, [7, 8], 1, 1);

    a.quit();
    b.quit();
    p.quit();
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        2,
        "usage: wake_order SERVER_OR_LOOPBACK_ADDRESS"
    );
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_wake_order_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        observe(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
