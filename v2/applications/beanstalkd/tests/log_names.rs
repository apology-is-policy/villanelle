// Which directory entries set the next writer, and which are replayed?
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field};
use std::{env, fs, path::Path};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_names UPSTREAM");
    let server = Path::new(&args[1]);
    let root = env::temp_dir().join(format!("vn2_names_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    run(server, &root, |p| {
        expect(p, b"put 13 0 42 3\r\njob\r\n", b"INSERTED 1\r\n");
    });
    let segment = fs::read(root.join("binlog.1")).unwrap();
    assert_eq!(segment.len(), 4096);

    for (name, writer, file) in [
        ("binlog.0", 1, Some(0)),
        ("binlog.1", 2, Some(1)),
        ("binlog.9", 10, Some(9)),
        ("binlog.009", 10, None),
        ("binlog.+9", 10, None),
        ("binlog. 9", 10, None),
        ("binlog.\t+9", 10, None),
        ("binlog.9 ", 1, None),
        ("binlog.9.tmp", 1, None),
        ("xbinlog.9", 1, None),
    ] {
        let dir = root.join(format!("case-{name}"));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(name), &segment).unwrap();
        run(server, &dir, |p| {
            let mut observer = Peer::new(p.peer_addr().unwrap());
            let stats = observer.document(b"stats\r\n");
            field(&stats, "binlog-current-index", writer);
            field(&stats, "binlog-oldest-index", file.unwrap_or(writer));
            field(&stats, "current-jobs-ready", u64::from(file.is_some()));
            if let Some(number) = file {
                expect(p, b"peek 1\r\n", b"FOUND 1 3\r\njob\r\n");
                let doc = observer.document(b"stats-job 1\r\n");
                field(&doc, "file", number);
            } else {
                observer.exchange(b"peek 1\r\n", "NOT_FOUND");
            }
            observer.quit();
        });
        assert_eq!(fs::read(dir.join(name)).unwrap(), segment);
        let fresh = fs::read(dir.join(format!("binlog.{writer}"))).unwrap();
        assert_eq!(fresh.len(), 4096);
        assert_eq!(fresh[..4], 7u32.to_le_bytes());
        assert!(fresh[4..].iter().all(|&b| b == 0));
        println!("{name:?} sets writer {writer}, replay {file:?}");
    }

    // Write only a short record in the second file. Reading 10 before
    // 2 would lose the burial because its job would not yet exist.
    run(server, &root, |p| {
        expect(p, b"reserve-job 1\r\n", b"RESERVED 1 3\r\njob\r\n");
        expect(p, b"bury 1 17\r\n", b"BURIED\r\n");
    });
    let update = fs::read(root.join("binlog.2")).unwrap();
    assert_eq!(update[4..8], [0; 4]);
    assert_eq!(update[8..16], 1u64.to_le_bytes());
    assert_eq!(update[84], 3);
    assert!(update[88..].iter().all(|&b| b == 0));
    let dir = root.join("gap");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("binlog.10"), &update).unwrap();
    fs::write(dir.join("binlog.2"), &segment).unwrap();
    run(server, &dir, |p| {
        let mut observer = Peer::new(p.peer_addr().unwrap());
        let stats = observer.document(b"stats\r\n");
        field(&stats, "binlog-oldest-index", 2);
        field(&stats, "binlog-current-index", 11);
        field(&stats, "current-jobs-buried", 1);
        let doc = observer.document(b"stats-job 1\r\n");
        field(&doc, "file", 2);
        field(&doc, "pri", 17);
        expect(p, b"peek-buried\r\n", b"FOUND 1 3\r\njob\r\n");
        observer.quit();
    });
    assert_eq!(fs::read(dir.join("binlog.2")).unwrap(), segment);
    assert_eq!(fs::read(dir.join("binlog.10")).unwrap(), update);
    println!("File 2 then 10 restores the buried job and starts file 11.");
    fs::remove_dir_all(root).unwrap();
}
