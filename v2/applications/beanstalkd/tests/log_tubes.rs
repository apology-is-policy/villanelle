//! Observe listing order and burial order across restart with interleaved tube names.
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, ffi::OsString, fs, net::TcpStream, path::Path, process::Command};

const NAMES: [&str; 9] = [
    "red", "gone", "blue", "red", "green", "default", "red", "gold", "red",
];

fn select(p: &mut TcpStream, name: &str) {
    expect(
        p,
        format!("use {name}\r\n").as_bytes(),
        format!("USING {name}\r\n").as_bytes(),
    );
}

fn put(p: &mut TcpStream, ids: std::ops::RangeInclusive<usize>) {
    for id in ids {
        let name = NAMES[id - 1];
        select(p, name);
        let delay = if id == 5 { 3600 } else { 0 };
        let put = format!("put {} {delay} 45 2\r\n\0{id}\r\n", id + 100);
        expect(p, put.as_bytes(), format!("INSERTED {id}\r\n").as_bytes());
        if id == 6 {
            // The final reference to gone disappears. Move green
            // over it before a new tube takes its slot.
            expect(p, b"delete 2\r\n", b"DELETED\r\n");
        }
    }
}

fn write(p: &mut TcpStream, mixed: bool) {
    if !mixed {
        put(p, 1..=6);
    }
    put(p, 7..=9);
    for id in [7, 3, 4] {
        expect(
            p,
            format!("reserve-job {id}\r\n").as_bytes(),
            format!("RESERVED {id} 2\r\n\0{id}\r\n").as_bytes(),
        );
        expect(
            p,
            format!("bury {id} {}\r\n", 20 + id).as_bytes(),
            b"BURIED\r\n",
        );
    }
    expect(p, b"delete 9\r\n", b"DELETED\r\n");
    inspect(p, false, mixed);
}

fn peek(p: &mut TcpStream, queue: &str, id: usize) {
    expect(
        p,
        format!("peek-{queue}\r\n").as_bytes(),
        format!("FOUND {id} 2\r\n\0{id}\r\n").as_bytes(),
    );
}

fn inspect(p: &mut TcpStream, restart: bool, mixed: bool) {
    let mut observer = Peer::new(p.peer_addr().unwrap());
    assert_eq!(
        observer.document(b"list-tubes\r\n"),
        "---\n- default\n- red\n- green\n- blue\n- gold\n"
    );
    observer.exchange(b"stats-tube gone\r\n", "NOT_FOUND");
    for id in [2, 9] {
        observer.exchange(format!("peek {id}\r\n").as_bytes(), "NOT_FOUND");
    }
    for id in [1, 3, 4, 5, 6, 7, 8] {
        let buried = matches!(id, 3 | 4 | 7);
        let report = observer.document(format!("stats-job {id}\r\n").as_bytes());
        assert_eq!(value(&report, "tube"), format!("\"{}\"", NAMES[id - 1]));
        let expected = if buried {
            "buried"
        } else if id == 5 {
            "delayed"
        } else {
            "ready"
        };
        assert_eq!(value(&report, "state"), expected);
        field(&report, "id", id as u64);
        field(&report, "file", if mixed && id >= 7 { 2 } else { 1 });
        field(&report, "pri", (id + if buried { 20 } else { 100 }) as u64);
        field(
            &report,
            "buries",
            u64::from(buried) * (1 + u64::from(restart)),
        );
    }
    for (name, ready, delayed, buried, total) in [
        ("default", 1, 0, 0, 1),
        ("red", 1, 0, 2, 4),
        ("green", 0, 1, 0, 1),
        ("blue", 0, 0, 1, 1),
        ("gold", 1, 0, 0, 1),
    ] {
        let report = observer.document(format!("stats-tube {name}\r\n").as_bytes());
        field(&report, "current-jobs-ready", ready);
        field(&report, "current-jobs-delayed", delayed);
        field(&report, "current-jobs-buried", buried);
        field(&report, "current-jobs-reserved", 0);
        let puts = if restart {
            0
        } else if mixed {
            match name {
                "red" => 2,
                "gold" => 1,
                _ => 0,
            }
        } else {
            total
        };
        field(&report, "total-jobs", puts);
    }
    observer.quit();
    select(p, "red");
    peek(p, "ready", 1);
    peek(p, "buried", if restart { 4 } else { 7 });
    select(p, "blue");
    peek(p, "buried", 3);
    select(p, "green");
    peek(p, "delayed", 5);
    select(p, "gold");
    peek(p, "ready", 8);
    select(p, "default");
    peek(p, "ready", 6);
}

// Check the writer's inputs to both recoveries independently.
fn records(data: &[u8], version: u32, range: std::ops::Range<usize>, end: usize) {
    assert_eq!(data.len(), 4096);
    assert_eq!(&data[..4], &version.to_le_bytes());
    let mut at = 4;
    let expected = [
        (1, true),
        (2, true),
        (3, true),
        (4, true),
        (5, true),
        (6, true),
        (2, false),
        (7, true),
        (8, true),
        (9, true),
        (7, false),
        (3, false),
        (4, false),
        (9, false),
    ];
    for &(id, full) in &expected[range] {
        let name = if full { NAMES[id - 1] } else { "" };
        if version == 5 {
            assert_eq!(&data[at..at + 8], &(name.len() as u64).to_le_bytes());
            at += 8;
        } else {
            assert_eq!(&data[at..at + 4], &(name.len() as u32).to_le_bytes());
            at += 4;
        }
        assert_eq!(&data[at..at + name.len()], name.as_bytes());
        at += name.len();
        assert_eq!(&data[at..at + 8], &(id as u64).to_le_bytes());
        assert_eq!(&data[at + 32..at + 36], &4_u32.to_le_bytes());
        let state = if full {
            if id == 5 { 4 } else { 1 }
        } else if matches!(id, 2 | 9) {
            0
        } else {
            3
        };
        assert_eq!(data[at + 76], state, "job {id} at {at}");
        at += if version == 5 { 77 } else { 80 };
        if full {
            assert_eq!(data[at..at + 4], [0, b'0' + id as u8, b'\r', b'\n']);
            at += 4;
        }
    }
    assert_eq!(at, end);
    assert!(data[at..].iter().all(|&b| b == 0));
}

fn compare(readers: &[OsString], dir: &Path, mut data: Vec<u8>) {
    if readers.is_empty() {
        return;
    }
    let damaged = dir.join("damaged");
    fs::create_dir(&damaged).unwrap();
    // The full record for job 3 begins at 187. Its state byte follows
    // the length, the name "blue" and 76 bytes of metadata.
    let state = 187 + 4 + 4 + 76;
    assert_eq!(data[state], 1);
    data[state] = 255;
    fs::write(damaged.join("binlog.1"), data).unwrap();
    for reader in readers {
        for (root, mode, line) in [
            (
                dir,
                "good",
                "Five tubes, seven jobs, next ID 10, next writer 2.\n",
            ),
            (damaged.as_path(), "bad", "Rejected file 1 at offset 187.\n"),
        ] {
            let out = Command::new(reader).arg(root).arg(mode).output().unwrap();
            assert!(
                out.status.success(),
                "{reader:?} {mode}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.stdout, line.as_bytes());
        }
    }
    fs::remove_dir_all(&damaged).unwrap();
    println!(
        "{} {} checked the snapshot and rejected the damaged copy.",
        readers.len(),
        if readers.len() == 1 {
            "reader"
        } else {
            "readers"
        }
    );
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    let mixed = args.get(2).is_some_and(|s| s == "--legacy");
    assert!(
        args.len() >= 2 && (!mixed || args.len() == 4),
        "usage: log_tubes UPSTREAM [READER ... | --legacy V1.4.6]"
    );
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_tubes_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    if mixed {
        run(Path::new(&args[3]), &dir, |p| put(p, 1..=6));
    }
    run(server, &dir, |p| write(p, mixed));
    let data = fs::read(dir.join("binlog.1")).unwrap();
    if mixed {
        records(&data, 5, 0..7, 649);
        let current = fs::read(dir.join("binlog.2")).unwrap();
        records(&current, 7, 7..14, 614);
    } else {
        records(&data, 7, 0..14, 1252);
        compare(&args[2..], &dir, data);
    }
    run(server, &dir, |p| {
        inspect(p, true, mixed);
        expect(p, b"put 1 0 30 1\r\nx\r\n", b"INSERTED 10\r\n");
    });
    fs::remove_dir_all(dir).unwrap();
    if mixed {
        println!("File 1 version 5 used 649 bytes. File 2 version 7 used 614 bytes.");
    }
    println!("Five tubes and seven jobs. First buried in red 7 then 4. Next ID 10.");
}
