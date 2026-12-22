//! Inspect the lock and the files on both sides of the announcement.
use crate::{
    observer::{Peer, field},
    process::Server,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

const IDLE: &str = "stopped after 0 connections with 0 errors\n";
const ONE: &str = "stopped after 1 connections with 0 errors\n";

fn inspect(server: &mut Server, size: u64, index: u64) {
    let mut peer = Peer::new(server.address());
    let text = peer.document(b"stats\r\n");
    field(&text, "binlog-max-size", size);
    field(&text, "binlog-current-index", index);
    field(&text, "binlog-records-written", 0);
    peer.quit();
    server.signal("-TERM");
}

// An empty log must hold the full job and a future deletion together.
fn just_fits(exe: &Path, root: &Path, name: &str, body: &str) {
    fs::create_dir(root).unwrap();
    let size = 4 + 84 + name.len() + body.len() + 2 + 84;
    let size_arg = size.to_string();
    let args = ["-p0", "-b", root.to_str().unwrap(), "-s", &size_arg];
    let mut first = Server::spawn(exe, &args);
    let mut client = Peer::new(first.address());
    client.exchange(
        format!("use {name}\r\n").as_bytes(),
        &format!("USING {name}"),
    );
    let n = body.len();
    client.exchange(
        format!("put 7 0 99 {}\r\n{body}x\r\n", n + 1).as_bytes(),
        "OUT_OF_MEMORY",
    );
    client.exchange(b"peek 1\r\n", "NOT_FOUND");
    let text = client.document(b"stats\r\n");
    field(&text, "total-jobs", 0);
    field(&text, "binlog-records-written", 0);
    assert!(!root.join("binlog.2").exists());

    client.exchange(
        format!("put 7 0 99 {n}\r\n{body}\r\n").as_bytes(),
        "INSERTED 2",
    );
    let text = client.document(b"stats\r\n");
    field(&text, "total-jobs", 1);
    field(&text, "binlog-records-written", 1);
    field(&text, "binlog-current-index", 1);
    client.quit();
    first.signal("-TERM");
    first.expect(0, "", ONE);
    assert_eq!(fs::read(root.join("binlog.1")).unwrap().len(), size - 84);

    let mut next = Server::spawn(exe, &args);
    let mut client = Peer::new(next.address());
    client.exchange(b"peek 1\r\n", "NOT_FOUND");
    client.exchange(b"peek 2\r\n", &format!("FOUND 2 {n}"));
    assert_eq!(client.line(), body);
    client.exchange(b"delete 2\r\n", "DELETED");
    client.quit();
    next.signal("-TERM");
    next.expect(0, "", ONE);
    fs::remove_dir_all(root).unwrap();
}

/// Two jobs of a killed server, and behind them a record of which only the
/// first `cut` bytes were written. `None` stands for a record that is damaged.
fn unfinished(exe: &Path, root: &Path, record: &[u8], cut: Option<usize>) {
    fs::create_dir(root).unwrap();
    let args = ["-p0", "-b", root.to_str().unwrap(), "-s4096"];
    let mut first = Server::spawn(exe, &args);
    let mut client = Peer::new(first.address());
    client.exchange(b"put 7 0 99 3\r\none\r\n", "INSERTED 1");
    client.exchange(b"put 8 0 99 3\r\ntwo\r\n", "INSERTED 2");
    first.signal("-KILL");
    drop(client);
    drop(first);
    let path = root.join("binlog.1");
    let mut data = fs::read(&path).unwrap();
    let end = 4 + 2 * (84 + 7 + 3 + 2);
    assert_eq!(data.len(), 4096);
    assert!(data[end - 5..end] == *b"two\r\n" && data[end..].iter().all(|&b| b == 0));
    let n = cut.unwrap_or(record.len());
    data[end..end + n].copy_from_slice(&record[..n]);
    data[end] = if cut.is_some() { 255 } else { 254 };
    // The server creates its files with no permission to write.
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&path, &data).unwrap();

    if cut.is_none() {
        Server::spawn(exe, &args).expect(
            1,
            "",
            &format!("log recovery failed: invalid record in binlog.1 at byte {end}\n"),
        );
        assert_eq!(fs::read(&path).unwrap(), data);
        fs::remove_dir_all(root).unwrap();
        return;
    }
    // The second start finds a later file behind the unfinished record.
    for last in 2..=3 {
        let mut next = Server::spawn(exe, &args);
        let mut client = Peer::new(next.address());
        for (id, body) in [(1, "one"), (2, "two"), (3, "new")] {
            let command = format!("peek {id}\r\n");
            if id > last {
                client.exchange(command.as_bytes(), "NOT_FOUND");
            } else {
                client.exchange(command.as_bytes(), &format!("FOUND {id} 3"));
                assert_eq!(client.line(), body);
            }
        }
        let text = client.document(b"stats\r\n");
        field(&text, "current-jobs-ready", last);
        field(&text, "binlog-current-index", last);
        if last == 2 {
            client.exchange(b"put 9 0 99 3\r\nnew\r\n", "INSERTED 3");
        }
        client.quit();
        next.signal("-TERM");
        next.expect(0, "", ONE);
        assert_eq!(fs::read(&path).unwrap(), data);
    }
    fs::remove_dir_all(root).unwrap();
}

pub fn exercise(exe: &Path) {
    for size in [4, 4096, 2_147_479_552] {
        let mut memory = Server::spawn(exe, &["-p0", "-s", &size.to_string()]);
        inspect(&mut memory, size, 0);
        memory.expect(0, "", ONE);
    }

    let root = exe.parent().unwrap().join("log folder λ");
    let dir = root.to_str().unwrap();
    let first = root.join("binlog.1");
    let second = root.join("binlog.2");
    Server::spawn(exe, &["-p0", "-b", dir]).expect(1, "", "no such log directory\n");
    assert!(!root.exists());
    let long = "x".repeat(300);
    Server::spawn(exe, &["-p0", "-b", &long]).expect(
        1,
        "",
        "opening or locking the log directory: File name too long\n",
    );
    fs::write(&root, b"keep").unwrap();
    Server::spawn(exe, &["-p0", "-b", dir]).expect(1, "", "no such log directory\n");
    assert_eq!(fs::read(&root).unwrap(), b"keep");
    fs::remove_file(&root).unwrap();
    fs::create_dir(&root).unwrap();

    let mut primary = Server::spawn(exe, &["-p0", &format!("-b{dir}"), "-s4096"]);
    let bound = primary.address();
    assert!(root.join("lock").is_file());
    assert_eq!(fs::metadata(&first).unwrap().len(), 4096);
    Server::spawn(exe, &["-p0", "-b", dir, "-s", "512"]).expect(
        1,
        "",
        "could not get exclusive access to the log directory\n",
    );
    assert!(!second.exists());
    let mut peer = Peer::new(bound);
    let report = peer.document(b"stats\r\n");
    field(&report, "binlog-max-size", 4096);
    field(&report, "binlog-current-index", 1);
    peer.quit();
    primary.signal("-INT");
    primary.expect(0, "", ONE);
    assert_eq!(fs::read(&first).unwrap(), [7, 0, 0, 0]);

    let mut holder = Server::spawn(exe, &["-p0"]);
    let busy = holder.address().port().to_string();
    Server::spawn(exe, &["-p", &busy, "-b", dir]).expect(1, "", "could not listen\n");
    assert!(!second.exists());
    assert_eq!(fs::read(&first).unwrap(), [7, 0, 0, 0]);
    holder.signal("-TERM");
    holder.expect(0, "", IDLE);

    let mut again = Server::spawn(exe, &["-p0", "-b", dir, "-s", "4"]);
    inspect(&mut again, 4, 2);
    again.expect(0, "", ONE);
    assert_eq!(fs::read(&second).unwrap(), [7, 0, 0, 0]);

    assert!(!first.exists());

    // Restore the empty first file. A bad third file must leave
    // both earlier files untouched, even though neither has jobs.
    fs::write(&first, [7, 0, 0, 0]).unwrap();
    let third = root.join("binlog.3");
    fs::write(&third, 1234u32.to_le_bytes()).unwrap();
    Server::spawn(exe, &["-p0", "-b", dir]).expect(
        1,
        "",
        "log recovery failed: binlog.3 has unsupported version 1234\n",
    );
    assert_eq!(fs::read(&first).unwrap(), [7, 0, 0, 0]);
    assert_eq!(fs::read(&second).unwrap(), [7, 0, 0, 0]);
    assert_eq!(fs::read(&third).unwrap(), 1234u32.to_le_bytes());
    assert!(!root.join("binlog.4").exists());
    fs::remove_dir_all(&root).unwrap();

    // The third record would store job 3, or delete job 1.
    let source = root.with_extension("records");
    fs::create_dir(&source).unwrap();
    let mut server = Server::spawn(exe, &["-p0", "-b", source.to_str().unwrap(), "-s4096"]);
    let mut client = Peer::new(server.address());
    for id in 1..=3 {
        client.exchange(b"put 7 0 99 3\r\nxyz\r\n", &format!("INSERTED {id}"));
    }
    client.exchange(b"delete 1\r\n", "DELETED");
    server.signal("-KILL");
    drop(client);
    drop(server);
    let bytes = fs::read(source.join("binlog.1")).unwrap();
    fs::remove_dir_all(&source).unwrap();
    let third = 4 + 2 * 96;
    let (put, delete) = (&bytes[third..third + 96], &bytes[third + 96..third + 180]);
    assert_eq!((put[0], delete[0], &put[91..]), (7, 0, &b"xyz\r\n"[..]));
    for (record, cuts) in [(put, [1, 5, 48, 91, 96]), (delete, [1, 5, 12, 83, 84])] {
        for cut in cuts {
            unfinished(exe, &root, record, Some(cut));
        }
        unfinished(exe, &root, record, None);
    }
    just_fits(exe, &root, "x", "");
    just_fits(exe, &root, "default", "abc");
    just_fits(exe, &root, &"t".repeat(200), &"q".repeat(200));
}
