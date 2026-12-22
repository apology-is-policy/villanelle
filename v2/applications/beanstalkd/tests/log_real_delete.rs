//! Read the files of a recovered queue with the pinned server.
mod log_server;
mod observer;

use log_server::{configured, expect, run};
use observer::{Peer, field, value};
use std::{env, ffi::OsString, fs, net::TcpStream, path::Path, process::Command};

fn write(
    writer: &OsString,
    path: &Path,
    jobs: u64,
    limit: u64,
    id: u64,
    stop: bool,
) -> Vec<Vec<u8>> {
    fs::create_dir(path).unwrap();
    let out = Command::new(writer)
        .arg(path)
        .args([
            jobs.to_string(),
            limit.to_string(),
            id.to_string(),
            u8::from(stop).to_string(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{writer:?} {jobs} {limit} {id} {stop} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let count = fs::read_dir(path).unwrap().count() - 1;
    (8..8 + count)
        .map(|n| fs::read(path.join(format!("binlog.{n}"))).unwrap())
        .collect()
}

fn check(p: &mut TcpStream, jobs: u64, deleted: u64, next: u64, limit: u64) {
    let n = jobs - u64::from(deleted != 0);
    let mut peer = Peer::new(p.peer_addr().unwrap());
    let stats = peer.document(b"stats\r\n");
    let oldest = if n > 0 { 8 } else { next };
    field(&stats, "binlog-oldest-index", oldest);
    field(&stats, "binlog-current-index", next);
    field(&stats, "binlog-max-size", limit);
    field(&stats, "binlog-records-written", 0);
    field(&stats, "binlog-records-migrated", 0);
    field(&stats, "current-tubes", if n == 0 { 1 } else { 2 });
    field(&stats, "current-jobs-ready", n);
    field(&stats, "current-jobs-buried", 0);
    field(&stats, "current-jobs-delayed", 0);
    field(&stats, "current-jobs-reserved", 0);
    for id in 1..=jobs {
        if id == deleted {
            peer.exchange(format!("stats-job {id}\r\n").as_bytes(), "NOT_FOUND");
            peer.exchange(format!("peek {id}\r\n").as_bytes(), "NOT_FOUND");
            continue;
        }
        let job = peer.document(format!("stats-job {id}\r\n").as_bytes());
        assert_eq!(value(&job, "tube"), "\"blue\"");
        assert_eq!(value(&job, "state"), "ready");
        field(&job, "id", id);
        field(&job, "file", 8);
        field(&job, "pri", 15);
        field(&job, "delay", 5);
        field(&job, "ttr", 3);
        field(&job, "reserves", 0);
        let mut reply = format!("FOUND {id} 2\r\n").into_bytes();
        reply.extend_from_slice(b"\0\xff\r\n");
        expect(p, format!("peek {id}\r\n").as_bytes(), &reply);
    }
    let fresh = jobs + 1;
    peer.exchange(format!("stats-job {fresh}\r\n").as_bytes(), "NOT_FOUND");
    peer.exchange(format!("peek {fresh}\r\n").as_bytes(), "NOT_FOUND");
    peer.quit();
    expect(
        p,
        b"put 4 0 1 1\r\nx\r\n",
        format!("INSERTED {fresh}\r\n").as_bytes(),
    );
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
    for jobs in [0u64, 1, 2, 3, 5, 8, 63, 64, 65] {
        let mut ids = vec![jobs + 1];
        if jobs > 0 {
            ids.push(1);
        }
        if jobs > 1 {
            ids.push(jobs);
        }
        if jobs > 2 {
            ids.push(1 + jobs / 2);
        }
        for limit in [88, 172, 8192] {
            for &id in &ids {
                for stop in [false, true] {
                    if stop && id > jobs {
                        continue;
                    }
                    let path = root.join(format!("history-{jobs}-{limit}-{id}-{stop}"));
                    let files = write(&writers[0], &path, jobs, limit, id, stop);
                    for (i, writer) in writers.iter().enumerate().skip(1) {
                        let fresh = path.with_extension(i.to_string());
                        let same = write(writer, &fresh, jobs, limit, id, stop) == files;
                        assert!(same, "writer {i} on {jobs} {limit} {id} {stop}");
                    }
                    let capacity = (limit - 4) / 84;
                    let next = 9 + jobs.div_ceil(capacity).max(1);
                    assert_eq!(files.len() as u64, next - 8);
                    let deleted = if stop || id > jobs { 0 } else { id };
                    configured(server, &path, 65535, 601, |p| {
                        check(p, jobs, deleted, next, 601)
                    });
                    run(server, &path.with_extension("1"), |p| {
                        check(p, jobs, deleted, next, 4096)
                    });
                    trials += 1;
                }
            }
        }
    }
    assert_eq!(trials, 153);
    println!("918 histories from six builds, 306 upstream restarts, 306 first puts");
}
