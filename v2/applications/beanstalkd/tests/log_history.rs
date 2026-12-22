//! Let the pinned server read a live job's second entry.
mod log_server;
mod observer;

use log_server::{configured, expect, run};
use observer::{Peer, field, value};
use std::{env, ffi::OsString, fs, net::TcpStream, path::Path, process::Command};

fn check(p: &mut TcpStream, action: u8, mode: u8, limit: u64) {
    // When the job was removed before the second write, file 11
    // has just a version. The first entry is still in force.
    let (action, mode) = if action == 6 { (0, 1) } else { (action, mode) };
    let mut peer = Peer::new(p.peer_addr().unwrap());
    let stats = peer.document(b"stats\r\n");
    let empty = mode == 2;
    let buried = !empty && action == 7;
    let file = if mode == 0 { 11 } else { 8 };
    field(&stats, "binlog-oldest-index", if empty { 12 } else { file });
    field(&stats, "binlog-current-index", 12);
    field(&stats, "binlog-max-size", limit);
    field(&stats, "binlog-records-written", 0);
    field(&stats, "binlog-records-migrated", 0);
    field(&stats, "current-tubes", if empty { 1 } else { 2 });
    field(&stats, "current-jobs-ready", u64::from(!empty && !buried));
    field(&stats, "current-jobs-buried", u64::from(buried));
    field(&stats, "current-jobs-delayed", 0);
    field(&stats, "current-jobs-reserved", 0);
    if empty {
        peer.exchange(b"stats-job 2\r\n", "NOT_FOUND");
        peer.exchange(b"peek 2\r\n", "NOT_FOUND");
    } else {
        let job = peer.document(b"stats-job 2\r\n");
        assert_eq!(value(&job, "tube"), "\"blue\"");
        assert_eq!(
            value(&job, "state"),
            if buried { "buried" } else { "ready" }
        );
        field(&job, "id", 2);
        field(&job, "file", file);
        field(
            &job,
            "pri",
            match action {
                4 => 72,
                7 | 8 => 88,
                _ => 15,
            },
        );
        field(&job, "delay", if action == 4 { 4 } else { 5 });
        field(&job, "ttr", 3);
        field(&job, "time-left", 0);
        field(&job, "reserves", u64::from(action >= 2));
        field(&job, "timeouts", u64::from(action == 5));
        field(&job, "releases", u64::from(action == 4));
        field(
            &job,
            "buries",
            if buried { 2 } else { u64::from(action == 8) },
        );
        field(&job, "kicks", u64::from(matches!(action, 1 | 8)));
        expect(p, b"peek 2\r\n", b"FOUND 2 2\r\n\0\xff\r\n");
    }
    peer.quit();
    expect(p, b"put 4 0 1 1\r\nx\r\n", b"INSERTED 3\r\n");
}

fn write(writer: &OsString, path: &Path, action: u8, mode: u8) -> [Vec<u8>; 2] {
    fs::create_dir(path).unwrap();
    let out = Command::new(writer)
        .arg(path)
        .args([action.to_string(), mode.to_string()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{writer:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    assert_eq!(fs::read_dir(path).unwrap().count(), 3);
    let pair = [8, 11].map(|i| fs::read(path.join(format!("binlog.{i}"))).unwrap());
    assert_eq!(pair[0].len(), 96);
    assert_eq!(
        pair[1].len(),
        if action == 6 {
            4
        } else if mode == 0 {
            96
        } else {
            88
        }
    );
    // The pinned reader keeps the first tube even across a
    // second full entry. Compare the length and name here too.
    if mode == 0 && action != 6 {
        assert_eq!(&pair[1][4..12], &pair[0][4..12]);
    }
    pair
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    let [_, server, root, writers @ ..] = &args[..] else {
        panic!("SERVER WORK WRITERS...")
    };
    assert_eq!(writers.len(), 6);
    let server = Path::new(server);
    let root = Path::new(root);
    for action in 0..=8 {
        for mode in 0..=2 {
            let path = root.join(format!("history-{action}-{mode}"));
            let pair = write(&writers[0], &path, action, mode);
            for (i, writer) in writers.iter().enumerate().skip(1) {
                let fresh = path.with_extension(i.to_string());
                assert_eq!(write(writer, &fresh, action, mode), pair);
            }
            // All the saved deadlines are in the first six seconds of 1970.
            configured(server, &path, 65535, 601, |p| check(p, action, mode, 601));
            run(server, &path.with_extension("1"), |p| {
                check(p, action, mode, 4096)
            });
        }
    }
    println!("162 pairs from six builds, 54 upstream restarts, 54 first puts");
}
