// Read the port's output with the original server and the V2 decoder.
// Build and run from v2 so both Rails imports and the native test helper
// use the same paths they use in the ordinary test suite.
#[path = "../../../tests/support/beanstalkd.rs"]
mod beanstalkd;
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, fs, net::TcpStream, path::Path, process::Command};

fn restart(p: &mut TcpStream) {
    expect(p, b"peek-buried\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
    expect(p, b"peek-delayed\r\n", b"FOUND 2 0\r\n\r\n");
    expect(p, b"peek 3\r\n", b"FOUND 3 3\r\nend\r\n");
    expect(p, b"peek-ready\r\n", b"FOUND 4 2\r\nhi\r\n");
    expect(p, b"peek 5\r\n", b"NOT_FOUND\r\n");
    let mut observer = Peer::new(p.peer_addr().unwrap());
    for (id, state, priority, file, seconds) in [
        (1, "buried", 13, 1, 45),
        (2, "delayed", 12, 1, 60),
        (3, "buried", 17, 1, 1),
        (4, "ready", 900, 2, 1),
    ] {
        let job = observer.document(format!("stats-job {id}\r\n").as_bytes());
        assert_eq!(value(&job, "state"), state);
        field(&job, "pri", priority);
        field(&job, "file", file);
        field(&job, "ttr", seconds);
        field(&job, "reserves", u64::from(state == "buried"));
        field(&job, "buries", if state == "buried" { 2 } else { 0 });
    }
    let tube = observer.document(b"stats-tube default\r\n");
    field(&tube, "current-jobs-ready", 1);
    field(&tube, "current-jobs-delayed", 1);
    field(&tube, "current-jobs-buried", 2);
    field(&tube, "total-jobs", 0);
    let status = observer.document(b"stats\r\n");
    field(&status, "binlog-current-index", 3);
    observer.exchange(b"peek 5\r\n", "NOT_FOUND");
    observer.quit();
    expect(p, b"put 11 0 30 1\r\nx\r\n", b"INSERTED 6\r\n");
}

fn main() {
    let a: Vec<_> = env::args_os().collect();
    assert!(a.len() >= 3, "usage: log_write UPSTREAM WRITER...");
    let d = env::temp_dir().join(format!("vn2_write_{}", std::process::id()));
    fs::create_dir(&d).unwrap();
    let mut reference = None;
    for (i, writer) in a[2..].iter().enumerate() {
        let dir = d.join(i.to_string());
        fs::create_dir(&dir).unwrap();
        let write = Command::new(writer).arg(&dir).output().unwrap();
        assert!(
            write.status.success(),
            "{}",
            String::from_utf8_lossy(&write.stderr)
        );
        assert_eq!(write.stdout, b"Five jobs and three updates.\n");
        assert!(write.stderr.is_empty());
        let first = fs::read(dir.join("binlog.1")).unwrap();
        let second = fs::read(dir.join("binlog.2")).unwrap();
        assert_eq!((first.len(), second.len()), (290, 4096));
        assert!(second[445..].iter().all(|&b| b == 0));
        let files = (first, second);
        if let Some(pair) = &reference {
            assert_eq!(pair, &files);
        } else {
            reference = Some(files);
        }
        run(Path::new(&a[1]), &dir, restart);
        println!("Original server recovered jobs 1 to 4, next ID 6.");
    }
    fs::remove_dir_all(d).unwrap();
    let (first, second) = reference.unwrap();
    let pair = format!(
        "//! run pair({first:?}, {second:?}, 0) => done seen {{290, 445, 6, 1, 1, 2, 1, 4, 2, 1, 2, [97, 0, 255, 98]}}"
    );
    let file = format!(
        "//! run source(1, {first:?}, 2, {second:?}, 3) => done seen {{1, 17, [101, 110, 100]}}"
    );
    beanstalkd::check_cases(
        "tests/beanstalkd/replay_pair.rails",
        &format!("{pair}\n{file}\n"),
        2,
    );
    println!("Rails read 290 and 445 bytes at both widths. Job 3 still belongs to file 1.");
}
