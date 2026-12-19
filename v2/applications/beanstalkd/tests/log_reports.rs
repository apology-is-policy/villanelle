// Replay the real two-job file from the historical test. Compare the
// complete report to the pinned server during the same clock interval.
#[path = "../../../tests/support/beanstalkd.rs"]
mod beanstalkd;
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::fmt::Write;
use std::{
    env, fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn clock() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .try_into()
        .unwrap()
}

fn time(log: &[u8], pos: usize) -> i64 {
    let micros = u64::from_le_bytes(log[pos..pos + 8].try_into().unwrap());
    i64::try_from(u128::from(micros) * 1000).unwrap()
}

fn check(text: &str, id: u64, tube: &str) {
    field(text, "id", id);
    assert_eq!(value(text, "tube"), tube);
    assert_eq!(value(text, "state"), "delayed");
    field(text, "pri", if id == 1 { 1 } else { 4 });
    field(text, "delay", id + 1);
    field(text, "ttr", 4 - id);
    for name in ["reserves", "timeouts", "releases", "buries", "kicks"] {
        field(text, name, 0);
    }
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: log_reports V1.4.6 UPSTREAM");
    let dir = env::temp_dir().join(format!("vn2_reports_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    run(Path::new(&args[1]), &dir, |p| {
        expect(p, b"use test\r\n", b"USING test\r\n");
        expect(p, b"put 1 2 3 4\r\ntest\r\n", b"INSERTED 1\r\n");
        expect(p, b"put 4 3 2 1\r\nx\r\n", b"INSERTED 2\r\n");
        let mut reader = Peer::new(p.peer_addr().unwrap());
        for id in 1..=2 {
            let document = reader.document(format!("stats-job {id}\r\n").as_bytes());
            check(&document, id, "test");
            assert!(!document.contains("\nfile:"));
        }
        reader.quit();
    });
    let old = fs::read(dir.join("binlog.1")).unwrap();
    assert_eq!(old[..4], 5u32.to_le_bytes());
    assert_eq!(&old[12..16], b"test");
    assert_eq!(&old[107..111], b"test");
    assert!(old[191..].iter().all(|n| *n == 0));
    let mut cases = String::new();
    run(Path::new(&args[2]), &dir, |p| {
        let mut reader = Peer::new(p.peer_addr().unwrap());
        reader.exchange(b"peek 3\r\n", "NOT_FOUND");
        for (id, pos) in [(1, 16), (2, 111)] {
            let created = time(&old, pos + 40);
            let deadline = time(&old, pos + 48);
            let begin = clock();
            let document = reader.document(format!("stats-job {id}\r\n").as_bytes());
            let end = clock();
            check(&document, id, "\"test\"");
            field(&document, "file", 1);
            // Reject a sample that straddles a visible change of second.
            // Every possible server timestamp must give the same fields.
            assert!(created <= begin && begin <= end && end < deadline);
            for now in [begin, end] {
                field(&document, "age", ((now - created) / 1_000_000_000) as u64);
                field(
                    &document,
                    "time-left",
                    ((deadline - now) / 1_000_000_000) as u64,
                );
            }
            let header = format!("OK {}\r\n", document.len());
            writeln!(cases,"//! run report(\"test\", {old:?}, 1, {id}, {begin}) => done reply {{{:?}, {:?}, [13, 10]}}",header.as_bytes(),document.as_bytes()).unwrap();
        }
        reader.quit();
    });
    fs::remove_dir_all(dir).unwrap();
    beanstalkd::check_cases("tests/beanstalkd/replay_report.rails", &cases, 2);
    println!(
        "Version 5, tube test, 191 bytes used. Two quoted reports from file 1 agree at both widths."
    );
}
