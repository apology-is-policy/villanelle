//! Restart from a change of state before or after a failed append.
mod log_server;
mod observer;

use log_server::{configured, expect, run};
use observer::{Peer, field, value};
use std::{env, ffi::OsString, fs, net::TcpStream, path::Path, process::Command};

fn write(writer: &OsString, path: &Path, limit: u64, action: u64, failure: u64) -> Vec<Vec<u8>> {
    fs::create_dir(path).unwrap();
    let out = Command::new(writer)
        .arg(path)
        .args([limit.to_string(), action.to_string(), failure.to_string()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{writer:?} {limit} {action} {failure} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let count = fs::read_dir(path).unwrap().count() - 1;
    (8..8 + count)
        .map(|n| fs::read(path.join(format!("binlog.{n}"))).unwrap())
        .collect()
}

fn check(p: &mut TcpStream, action: u64, failure: u64, next: u64, limit: u64) {
    // When the second guard failed, only a full record survived.
    // The third guard can only follow a published change.
    let live = u64::from(failure != 0);
    let update = failure == 3;
    let buried = u64::from(update && action == 1);
    let delayed = u64::from(update && action == 6);
    let mut peer = Peer::new(p.peer_addr().unwrap());
    let stats = peer.document(b"stats\r\n");
    field(
        &stats,
        "binlog-oldest-index",
        if live == 0 { next } else { 8 },
    );
    field(&stats, "binlog-current-index", next);
    field(&stats, "binlog-max-size", limit);
    field(&stats, "binlog-records-written", 0);
    field(&stats, "binlog-records-migrated", 0);
    field(&stats, "current-tubes", 1 + live);
    field(&stats, "current-jobs-ready", live - buried - delayed);
    field(&stats, "current-jobs-buried", buried);
    field(&stats, "current-jobs-delayed", delayed);
    field(&stats, "current-jobs-reserved", 0);
    if live == 0 {
        peer.exchange(b"stats-job 1\r\n", "NOT_FOUND");
        peer.exchange(b"peek 1\r\n", "NOT_FOUND");
    } else {
        let job = peer.document(b"stats-job 1\r\n");
        assert_eq!(value(&job, "tube"), "\"blue\"");
        let (state, priority, delay) = match (update, action) {
            (false, _) => ("ready", 15, 0),
            (true, 1) => ("buried", 23, 0),
            (true, 3) => ("ready", 25, 4),
            (true, 6) => ("delayed", 27, 1),
            _ => unreachable!(),
        };
        assert_eq!(value(&job, "state"), state);
        field(&job, "id", 1);
        field(&job, "file", 8);
        field(&job, "pri", priority);
        field(&job, "delay", delay);
        field(&job, "ttr", 3);
        field(&job, "reserves", u64::from(update));
        field(&job, "releases", u64::from(update) - buried);
        // Replay buries the job again when installing the queues.
        field(&job, "buries", 2 * buried);
        field(&job, "timeouts", 0);
        field(&job, "kicks", 0);
        expect(p, b"peek 1\r\n", b"FOUND 1 3\r\n\0\xff\x07\r\n");
    }
    peer.exchange(b"stats-job 2\r\n", "NOT_FOUND");
    peer.quit();
    expect(p, b"put 4 0 1 1\r\nx\r\n", b"INSERTED 2\r\n");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    let [_, server, root, writers @ ..] = &args[..] else {
        panic!("SERVER WORK WRITERS...")
    };
    assert_eq!(writers.len(), 6);
    let server = Path::new(server);
    let root = Path::new(root);
    let mut trials = 0;
    for limit in [181, 264, 265, 4096] {
        for action in 0..7 {
            let logged = matches!(action, 1 | 3 | 6);
            for failure in [0, 2, 3] {
                if failure == 3 && !logged {
                    continue;
                }
                let path = root.join(format!("history-{limit}-{action}-{failure}"));
                let files = write(&writers[0], &path, limit, action, failure);
                for (i, writer) in writers.iter().enumerate().skip(1) {
                    let fresh = path.with_extension(i.to_string());
                    let same = write(writer, &fresh, limit, action, failure) == files;
                    assert!(same, "writer {i} on {limit} {action} {failure}");
                }
                let next = if logged && limit < 265 { 10 } else { 9 };
                assert_eq!(files.len() as u64, next - 8);
                configured(server, &path, 65535, 601, |p| {
                    check(p, action, failure, next, 601)
                });
                run(server, &path.with_extension("1"), |p| {
                    check(p, action, failure, next, 4096)
                });
                trials += 1;
            }
        }
    }
    assert_eq!(trials, 68);
    println!("408 histories from six builds, 136 upstream restarts, 136 first puts");
}
