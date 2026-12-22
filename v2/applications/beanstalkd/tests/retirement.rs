//! Drive startup through the published executable and a private directory.
use crate::{
    observer::{Peer, field},
    process::Server,
};
use std::{fs, path::Path};

const ONE: &str = "stopped after 1 connections with 0 errors\n";
const VERSION: [u8; 4] = 7u32.to_le_bytes();

pub fn stop(server: Server, peer: Peer) {
    peer.quit();
    server.signal("-TERM");
    server.expect(0, "", ONE);
}

pub fn files(root: &Path, numbers: &[u32]) {
    let mut wanted = vec!["lock".to_owned(), "binlog.00012".to_owned()];
    wanted.extend(numbers.iter().map(|n| format!("binlog.{n}")));
    let mut names: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    wanted.sort();
    assert_eq!(names, wanted);
    assert_eq!(fs::read(root.join("binlog.00012")).unwrap(), b"keep");
}

pub fn stats(peer: &mut Peer, oldest: u64, current: u64, size: u64) {
    let report = peer.document(b"stats\r\n");
    field(&report, "binlog-oldest-index", oldest);
    field(&report, "binlog-current-index", current);
    field(&report, "binlog-max-size", size);
    field(&report, "binlog-records-written", 0);
    field(&report, "binlog-records-migrated", 0);
}

// Make a real body in file 0 and its deletion in file 7, as a server
// leaves them that stops before it removes the first. The optional
// pair of survivors shares file 7. Leave gaps on both sides.
pub fn seed(exe: &Path, root: &Path, live: bool) {
    fs::create_dir(root).unwrap();
    let args = ["-p0", "-b", root.to_str().unwrap(), "-s4096"];
    let mut first = Server::spawn(exe, &args);
    let mut peer = Peer::new(first.address());
    peer.exchange(b"put 1 0 90 3\r\nold\r\n", "INSERTED 1");
    stop(first, peer);
    let body = fs::read(root.join("binlog.1")).unwrap();
    let mut second = Server::spawn(exe, &args);
    let mut peer = Peer::new(second.address());
    peer.exchange(b"delete 1\r\n", "DELETED");
    if live {
        peer.exchange(b"put 3 0 90 4\r\nleft\r\n", "INSERTED 2");
        peer.exchange(b"put 2 0 90 5\r\nright\r\n", "INSERTED 3");
    }
    stop(second, peer);
    assert!(
        !root.join("binlog.1").exists(),
        "the running server keeps it"
    );
    fs::write(root.join("binlog.0"), body).unwrap();
    fs::rename(root.join("binlog.2"), root.join("binlog.7")).unwrap();
    fs::write(root.join("binlog.3"), VERSION).unwrap();
    fs::write(root.join("binlog.12"), VERSION).unwrap();
    fs::write(root.join("binlog.00012"), b"keep").unwrap();
    files(root, &[0, 3, 7, 12]);
}

pub fn exercise(exe: &Path) {
    let root = exe.parent().unwrap().join("startup history");
    seed(exe, &root, true);
    let dir = root.to_str().unwrap();
    let old = fs::read(root.join("binlog.0")).unwrap();
    let live = fs::read(root.join("binlog.7")).unwrap();
    Server::spawn(exe, &["-p0", "-b", dir, "-s87"]).expect(
        1,
        "",
        "log recovery failed: log file size too small for recovery\n",
    );
    files(&root, &[0, 3, 7, 12]);
    assert_eq!(fs::read(root.join("binlog.0")).unwrap(), old);
    assert_eq!(fs::read(root.join("binlog.3")).unwrap(), VERSION);
    assert_eq!(fs::read(root.join("binlog.7")).unwrap(), live);
    assert_eq!(fs::read(root.join("binlog.12")).unwrap(), VERSION);

    // One deletion fits in each new file. Both writers must exist
    // and both obsolete files must be gone by the announcement.
    let mut next = Server::spawn(exe, &["-p0", "-b", dir, "-s88"]);
    let bound = next.address();
    files(&root, &[7, 12, 13, 14]);
    assert_eq!(fs::read(root.join("binlog.7")).unwrap(), live);
    assert_eq!(fs::read(root.join("binlog.12")).unwrap(), VERSION);
    let mut peer = Peer::new(bound);
    stats(&mut peer, 7, 13, 88);
    peer.exchange(b"peek 1\r\n", "NOT_FOUND");
    peer.exchange(b"peek 2\r\n", "FOUND 2 4");
    assert_eq!(peer.line(), "left");
    peer.exchange(b"peek 3\r\n", "FOUND 3 5");
    assert_eq!(peer.line(), "right");
    peer.exchange(b"delete 3\r\n", "DELETED");
    peer.exchange(b"delete 2\r\n", "DELETED");
    stop(next, peer);

    let mut last = Server::spawn(exe, &["-p0", "-b", dir, "-s4"]);
    let bound = last.address();
    files(&root, &[15]);
    let mut peer = Peer::new(bound);
    stats(&mut peer, 15, 15, 4);
    for id in 1..=3 {
        peer.exchange(format!("peek {id}\r\n").as_bytes(), "NOT_FOUND");
    }
    stop(last, peer);
    assert_eq!(fs::read(root.join("binlog.15")).unwrap(), VERSION);
    fs::remove_dir_all(&root).unwrap();
}
