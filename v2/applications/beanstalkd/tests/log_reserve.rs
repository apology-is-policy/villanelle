//! Measure log preallocation during recovery, before a client changes a job.
mod log_server;
mod observer;

use log_server::{configured, expect, run};
use observer::{Peer, field, value};
use std::{
    env,
    ffi::OsStr,
    fmt::Write,
    fs,
    io::Write as _,
    net::TcpStream,
    path::Path,
    process::{Command, Stdio},
};

const JOBS: usize = 145;

fn write(p: &mut TcpStream) {
    for id in 1..=JOBS {
        let delay = if id % 2 == 0 { 3600 } else { 0 };
        expect(
            p,
            format!("put 10 {delay} 30 1\r\nA\r\n").as_bytes(),
            format!("INSERTED {id}\r\n").as_bytes(),
        );
        if id == 1 {
            expect(p, b"reserve-job 1\r\n", b"RESERVED 1 1\r\nA\r\n");
            expect(p, b"bury 1 11\r\n", b"BURIED\r\n");
        }
    }
}

fn prefix(data: &[u8], jobs: usize) -> &[u8] {
    assert_eq!(&data[..4], &7_u32.to_le_bytes());
    let mut at = 4;
    for id in 1..=jobs {
        assert_eq!(&data[at..at + 4], &7_u32.to_le_bytes());
        assert_eq!(&data[at + 4..at + 11], b"default");
        assert_eq!(&data[at + 11..at + 19], &(id as u64).to_le_bytes());
        assert_eq!(data[at + 11 + 76], if id % 2 == 0 { 4 } else { 1 });
        assert_eq!(&data[at + 91..at + 94], b"A\r\n");
        at += 94;
        if id == 1 {
            assert_eq!(data[at..at + 4], [0; 4]);
            assert_eq!(&data[at + 4..at + 12], &1_u64.to_le_bytes());
            assert_eq!(data[at + 4 + 76], 3);
            at += 84;
        }
    }
    &data[..at]
}

fn check(p: &TcpStream, limit: u32, jobs: usize) {
    let mut probe = Peer::new(p.peer_addr().unwrap());
    let stats = probe.document(b"stats\r\n");
    let buried = u64::from(jobs > 0);
    field(&stats, "current-jobs-delayed", (jobs / 2) as u64);
    field(&stats, "current-jobs-buried", buried);
    field(
        &stats,
        "current-jobs-ready",
        jobs.div_ceil(2) as u64 - buried,
    );
    field(&stats, "binlog-oldest-index", if jobs == 0 { 2 } else { 1 });
    field(&stats, "binlog-current-index", 2);
    field(&stats, "binlog-max-size", u64::from(limit));
    field(&stats, "binlog-records-written", 0);
    field(&stats, "binlog-records-migrated", 0);
    if jobs > 0 {
        let job = probe.document(b"stats-job 1\r\n");
        assert_eq!(value(&job, "state"), "buried");
        field(&job, "file", 1);
    }
    probe.exchange(format!("peek {}\r\n", jobs + 1).as_bytes(), "NOT_FOUND");
    probe.quit();
}

fn trial(server: &Path, dir: &Path, data: &[u8], limit: u32, jobs: usize) -> usize {
    fs::create_dir(dir).unwrap();
    let part = prefix(data, jobs);
    fs::write(dir.join("binlog.1"), part).unwrap();
    if limit == 4096 {
        run(server, dir, |p| check(p, limit, jobs));
    } else {
        configured(server, dir, 65535, limit, |p| check(p, limit, jobs));
    }
    if jobs == 0 {
        assert!(!dir.join("binlog.1").try_exists().unwrap());
    } else {
        assert_eq!(fs::read(dir.join("binlog.1")).unwrap(), part);
    }
    let per_file = (limit as usize - 4) / 84;
    let count = jobs.div_ceil(per_file).max(1);
    let mut files = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() == "lock" || path.file_name().unwrap() == "binlog.1" {
            continue;
        }
        files += 1;
        let written = fs::read(&path).unwrap();
        assert_eq!(written.len(), (limit as usize).div_ceil(4096) * 4096);
        assert_eq!(&written[..4], &7_u32.to_le_bytes());
        assert!(written[4..].iter().all(|&b| b == 0));
    }
    assert_eq!(files, count, "limit {limit}, jobs {jobs}");
    for i in 0..files {
        assert!(dir.join(format!("binlog.{}", 2 + i)).is_file());
    }
    files
}

fn compare(reader: &OsStr, input: &str, expected: &str) {
    let mut child = Command::new(reader)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{reader:?} failed");
    let actual = String::from_utf8(result.stdout).unwrap();
    assert_eq!(actual, expected, "{reader:?}");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert!(args.len() >= 2, "usage: log_reserve UPSTREAM [PLANNER ...]");
    let planners = &args[2..];
    let mut input = String::new();
    let mut expected = String::new();
    let server = Path::new(&args[1]);
    let root = env::temp_dir().join(format!("vn2_space_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    configured(server, &root, 65535, 65536, write);
    let data = fs::read(root.join("binlog.1")).unwrap();
    let end = prefix(&data, JOBS).len();
    assert!(data[end..].iter().all(|&b| b == 0));
    let mut total = 0;
    for limit in [
        88_u32, 89, 171, 172, 173, 255, 256, 257, 4095, 4096, 4119, 4120, 4121,
    ] {
        let capacity = (limit as usize - 4) / 84;
        let mut counts = vec![
            0,
            1,
            capacity - 1,
            capacity,
            capacity + 1,
            2 * capacity,
            2 * capacity + 1,
            JOBS.min(3 * capacity + 1),
        ];
        counts.sort_unstable();
        counts.dedup();
        let mut files = Vec::new();
        for &jobs in &counts {
            let observed = trial(
                server,
                &root.join(format!("run-{total}")),
                &data,
                limit,
                jobs,
            );
            files.push(observed);
            // Writer 2 starts the range. Every writer before the last is full.
            let last = 2 + observed - 1;
            let tail = jobs - (observed - 1) * capacity;
            writeln!(input, "2 {limit} {jobs}").unwrap();
            writeln!(expected, "{last} {capacity} {tail}").unwrap();
            total += 1;
        }
        println!("Limit {limit}, jobs {counts:?}, files {files:?}");
    }
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(total, 92);
    println!("{total} restarts. The active writer stayed at 2.");
    for reader in planners {
        compare(reader, &input, &expected);
    }
    if !planners.is_empty() {
        println!(
            "{} plans checked against the original directories.",
            total * planners.len()
        );
    }
}
