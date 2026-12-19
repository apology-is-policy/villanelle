// Observe the file containing the full job before and after compaction.
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, fs, path::Path};

fn files(p: &mut Peer, oldest: u64, current: u64, moved: u64, written: u64) {
    let report = p.document(b"stats\r\n");
    field(&report, "binlog-oldest-index", oldest);
    field(&report, "binlog-current-index", current);
    field(&report, "binlog-records-migrated", moved);
    field(&report, "binlog-records-written", written);
    field(&report, "binlog-max-size", 4096);
}

fn job(p: &mut Peer, id: u64, state: &str, file: u64, buries: u64) {
    let report = p.document(format!("stats-job {id}\r\n").as_bytes());
    assert_eq!(value(&report, "state"), state);
    field(&report, "id", id);
    field(&report, "file", file);
    field(&report, "buries", buries);
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_files UPSTREAM");
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_files_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    run(server, &dir, |p| {
        let mut observer = Peer::new(p.peer_addr().unwrap());
        files(&mut observer, 1, 1, 0, 0);
        expect(p, b"put 11 0 45 4\r\na\0\xffb\r\n", b"INSERTED 1\r\n");
        job(&mut observer, 1, "ready", 1, 0);
        files(&mut observer, 1, 1, 0, 1);
        observer.quit();
    });
    run(server, &dir, |p| {
        let mut observer = Peer::new(p.peer_addr().unwrap());
        files(&mut observer, 1, 2, 0, 0);
        job(&mut observer, 1, "ready", 1, 0);
        expect(p, b"reserve-job 1\r\n", b"RESERVED 1 4\r\na\0\xffb\r\n");
        observer.exchange(b"peek 2\r\n", "NOT_FOUND");
        expect(p, b"bury 1 17\r\n", b"BURIED\r\n");
        expect(p, b"put 12 3600 60 0\r\n\r\n", b"INSERTED 2\r\n");
        job(&mut observer, 1, "buried", 1, 1);
        job(&mut observer, 2, "delayed", 2, 0);
        files(&mut observer, 1, 2, 0, 2);
        observer.quit();
    });
    let second = fs::read(dir.join("binlog.2")).unwrap();
    assert_eq!(second[4..8], [0; 4]);
    assert_eq!(second[8..16], 1u64.to_le_bytes());
    assert_eq!(second[84], 3);
    run(server, &dir, |p| {
        let mut observer = Peer::new(p.peer_addr().unwrap());
        files(&mut observer, 1, 3, 0, 0);
        job(&mut observer, 1, "buried", 1, 2);
        expect(p, b"put 13 0 10 3\r\nend\r\n", b"INSERTED 3\r\n");
        files(&mut observer, 2, 3, 1, 2);
        job(&mut observer, 1, "buried", 3, 2);
        job(&mut observer, 2, "delayed", 2, 0);
        job(&mut observer, 3, "ready", 3, 0);
        observer.quit();
    });
    assert!(!dir.join("binlog.1").try_exists().unwrap());
    assert_eq!(fs::read(dir.join("binlog.2")).unwrap(), second);
    let third = fs::read(dir.join("binlog.3")).unwrap();
    assert_eq!(third[100..104], 7u32.to_le_bytes());
    assert_eq!(&third[104..111], b"default");
    assert_eq!(third[111..119], 1u64.to_le_bytes());
    assert_eq!(&third[191..197], b"a\0\xffb\r\n");
    run(server, &dir, |p| {
        let mut observer = Peer::new(p.peer_addr().unwrap());
        files(&mut observer, 2, 4, 0, 0);
        job(&mut observer, 1, "buried", 3, 3);
        job(&mut observer, 2, "delayed", 2, 0);
        job(&mut observer, 3, "ready", 3, 0);
        expect(p, b"peek-buried\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
        observer.quit();
    });
    fs::remove_dir_all(dir).unwrap();
    println!(
        "Job 1 stayed in file 1 across a short update in 2. File 3 received the full job. Oldest file 2, current file 4."
    );
}
