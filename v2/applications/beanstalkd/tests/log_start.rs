//! Recover the same source files through a real scan and through the
//! original server. A second copy with a damaged update is for V2 only.
mod log_server;
mod log_source;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::ffi::OsStr;
use std::{env, fs, path::Path, process::Command};

fn read(reader: &OsStr, dir: &Path, mode: &str, expected: &[u8]) {
    let output = Command::new(reader).arg(dir).arg(mode).output().unwrap();
    assert!(
        output.status.success(),
        "{reader:?} {mode} {:?} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, expected);
    assert!(output.stderr.is_empty());
}

fn main() {
    let a: Vec<_> = env::args_os().collect();
    assert!(a.len() >= 4, "usage: log_start V1.4.6 UPSTREAM READER...");
    let server = Path::new(&a[2]);
    let root = env::temp_dir().join(format!("vn2_recover_{}", std::process::id()));
    fs::create_dir(&root).unwrap();

    run(Path::new(&a[1]), &root, log_source::write);
    let old = fs::read(root.join("binlog.1")).unwrap();
    log_source::check(&old);
    run(server, &root, |p| {
        log_source::restart(p);
        expect(p, b"reserve-job 3\r\n", b"RESERVED 3 3\r\nend\r\n");
        expect(p, b"bury 3 19\r\n", b"BURIED\r\n");
    });
    let new = fs::read(root.join("binlog.2")).unwrap();
    assert_eq!(new[..4], 7u32.to_le_bytes());
    assert_eq!(new.len(), 4096);
    assert_eq!(new[100..104], [0; 4]);
    assert_eq!(new[104..112], 3u64.to_le_bytes());
    assert_eq!(new[180], 3);
    let mut damaged = new.clone();
    damaged[180] = 255;

    let good = root.join("good");
    let bad = root.join("bad");
    for (dir, data) in [(&good, &new), (&bad, &damaged)] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("binlog.10"), data).unwrap();
        fs::write(dir.join("binlog.0023"), b"hint").unwrap();
        fs::write(dir.join("binlog.2"), &old).unwrap();
    }
    for reader in &a[3..] {
        read(
            reader,
            &good,
            "good",
            b"Four live jobs, next ID 6, next writer 24.\n",
        );
        read(reader, &bad, "bad", b"Rejected file 10 at offset 100.\n");
        for (dir, data) in [(&good, &new), (&bad, &damaged)] {
            assert_eq!(fs::read(dir.join("binlog.2")).unwrap(), old);
            assert_eq!(&fs::read(dir.join("binlog.10")).unwrap(), data);
            assert_eq!(fs::read(dir.join("binlog.0023")).unwrap(), b"hint");
            assert!(!dir.join("binlog.24").try_exists().unwrap());
        }
    }

    run(server, &good, |p| {
        let mut peer = Peer::new(p.peer_addr().unwrap());
        let stats = peer.document(b"stats\r\n");
        field(&stats, "binlog-current-index", 24);
        field(&stats, "current-jobs-ready", 1);
        field(&stats, "current-jobs-delayed", 1);
        field(&stats, "current-jobs-buried", 2);
        for (id, file, state, priority, buries) in [
            (1, 2, "buried", 17, 2),
            (2, 2, "delayed", 12, 0),
            (3, 2, "buried", 19, 2),
            (5, 10, "ready", 13, 0),
        ] {
            let job = peer.document(format!("stats-job {id}\r\n").as_bytes());
            field(&job, "file", file);
            assert_eq!(value(&job, "state"), state);
            field(&job, "pri", priority);
            field(&job, "buries", buries);
        }
        peer.quit();
        expect(p, b"peek 1\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
        expect(p, b"peek 2\r\n", b"FOUND 2 0\r\n\r\n");
        expect(p, b"peek 3\r\n", b"FOUND 3 3\r\nend\r\n");
        expect(p, b"peek 4\r\n", b"NOT_FOUND\r\n");
        expect(p, b"peek 5\r\n", b"FOUND 5 3\r\nend\r\n");
        expect(p, b"put 13 0 10 3\r\nend\r\n", b"INSERTED 6\r\n");
    });
    fs::remove_dir_all(root).unwrap();
    println!("Files 2 and 10. Four live jobs, next ID 6, next writer 24.");
    println!("V2 rejected the damaged copy at file 10 offset 100.");
}
