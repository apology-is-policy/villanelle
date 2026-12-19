//! Observe which client gets each job, including withdrawal on a second tube.
mod log_server;
mod observer;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use std::{env, fs, path::Path};

fn wait_for(p: &mut Peer, expected: usize) {
    // Each command has been processed before the next peer starts.
    let start = Instant::now();
    loop {
        let report = p.document(b"stats-tube default\r\n");
        let count = value(&report, "current-waiting").parse::<usize>().unwrap();
        if count == expected {
            return;
        }
        assert!(
            count < expected && start.elapsed() < Duration::from_secs(5),
            "waiting {count}, expected {expected}"
        );
        std::thread::yield_now();
    }
}

fn round(p: &mut Peer, clients: &mut [Peer], start: usize, order: [usize; 6], side: bool) {
    if side {
        clients[2].exchange(b"watch side\r\n", "WATCHING 2");
    }
    for (i, c) in clients.iter_mut().enumerate() {
        c.send(b"reserve\r\n");
        wait_for(p, i + 1);
    }
    let report = p.document(b"stats\r\n");
    field(&report, "current-waiting", 6);
    if side {
        field(&p.document(b"stats-tube side\r\n"), "current-waiting", 1);
        p.exchange(b"use side\r\n", "USING side");
    }
    for offset in 0..clients.len() {
        let id = start + offset;
        p.exchange(b"put 7 0 120 1\r\nx\r\n", &format!("INSERTED {id}"));
        let report = p.document(b"stats-tube default\r\n");
        field(
            &report,
            "current-waiting",
            (clients.len() - offset - 1) as u64,
        );
        if side && offset == 0 {
            field(&p.document(b"stats-tube side\r\n"), "current-waiting", 0);
            p.exchange(b"use default\r\n", "USING default");
        }
    }
    let report = p.document(b"stats\r\n");
    field(&report, "current-jobs-reserved", 6);
    field(&report, "current-waiting", 0);
    for (offset, number) in order.into_iter().enumerate() {
        let id = start + offset;
        let c = &mut clients[number - 1];
        assert_eq!(c.line(), format!("RESERVED {id} 1"), "client {number}");
        assert_eq!(c.line(), "x");
        let delete = format!("delete {id}\r\n");
        p.exchange(delete.as_bytes(), "NOT_FOUND");
        c.exchange(delete.as_bytes(), "DELETED");
    }
    field(&p.document(b"stats\r\n"), "current-jobs-reserved", 0);
    println!(
        "Jobs {start} through {} went to {order:?}.",
        start + order.len() - 1
    );
}

fn observe(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    let mut clients: Vec<_> = (0..6).map(|_| Peer::new(addr)).collect();
    round(&mut p, &mut clients, 1, [1, 2, 3, 6, 5, 4], false);
    round(&mut p, &mut clients, 7, [2, 3, 4, 6, 1, 5], false);
    round(&mut p, &mut clients, 13, [3, 2, 6, 1, 5, 4], true);
    for c in clients {
        c.quit();
    }
    p.quit();
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: dispatch SERVER_OR_LOOPBACK_ADDRESS");
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_dispatch_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        observe(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
