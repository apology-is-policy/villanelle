//! Interrupt cleanup in the listener and restart from the remaining files.
pub mod observer;
pub mod process;
pub mod retirement;

use observer::Peer;
use process::Server;
use retirement::{files, seed, stats, stop};
use std::{env, fs, path::Path};

const NAMES: [u32; 4] = [0, 3, 7, 12];

fn check_jobs(peer: &mut Peer, live: bool) {
    peer.exchange(b"peek 1\r\n", "NOT_FOUND");
    if live {
        peer.exchange(b"peek 2\r\n", "FOUND 2 4");
        assert_eq!(peer.line(), "left");
        peer.exchange(b"peek 3\r\n", "FOUND 3 5");
        assert_eq!(peer.line(), "right");
    } else {
        peer.exchange(b"peek 2\r\n", "NOT_FOUND");
        peer.exchange(b"peek 3\r\n", "NOT_FOUND");
    }
}

fn exercise(ordinary: &Path, interrupted: &Path, root: &Path, denied: u32, live: bool) {
    seed(ordinary, root, live);
    let at = |number| root.join(format!("binlog.{number}"));
    let old = NAMES.map(|n| fs::read(at(n)).unwrap());
    let prefix = if live { 2 } else { NAMES.len() };
    let failed = NAMES[..prefix].iter().position(|&n| n == denied);
    let removed = failed.unwrap_or(prefix);
    let attempts = removed + usize::from(failed.is_some());
    let mut trace = String::new();
    for n in &NAMES[..attempts] {
        trace.push_str(&format!("retire binlog.{n}\n"));
    }
    trace.push_str("stopped after 1 connections with 0 errors\n");

    let dir = root.to_str().unwrap();
    let mut server = Server::spawn(interrupted, &["-p0", "-b", dir, "-s88"]);
    let mut peer = Peer::new(server.address());
    let mut present = NAMES[removed..].to_vec();
    present.push(13);
    if live {
        present.push(14);
    }
    files(root, &present);
    for (&n, bytes) in NAMES.iter().zip(&old).skip(removed) {
        assert_eq!(&fs::read(at(n)).unwrap(), bytes);
    }
    stats(&mut peer, u64::from(present[0]), 13, 88);
    check_jobs(&mut peer, live);
    peer.quit();
    server.signal("-TERM");
    server.expect(0, "", &trace);

    let mut next = Server::spawn(ordinary, &["-p0", "-b", dir, "-s4096"]);
    let mut peer = Peer::new(next.address());
    check_jobs(&mut peer, live);
    if live {
        stats(&mut peer, 7, 15, 4096);
        files(root, &[7, 12, 13, 14, 15]);
        assert_eq!(fs::read(at(7)).unwrap(), old[2]);
    } else {
        stats(&mut peer, 14, 14, 4096);
        files(root, &[14]);
    }
    stop(next, peer);
    fs::remove_dir_all(root).unwrap();
    println!("deny {denied} live {live} removed {removed} attempted {attempts}");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 5);
    let denied: u32 = args[4].to_str().unwrap().parse().unwrap();
    assert_eq!(
        env::var("QUEUE_TEST_DENY").unwrap(),
        format!("binlog.{denied}")
    );
    for live in [false, true] {
        exercise(
            Path::new(&args[1]),
            Path::new(&args[2]),
            Path::new(&args[3]),
            denied,
            live,
        );
    }
}
