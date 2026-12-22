//! Observe which segment the pinned reader retains at the head of the log.
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, ffi::OsString, fs, net::TcpStream, path::Path, process::Command};

fn write(p: &mut TcpStream) {
    expect(p, b"use red\r\n", b"USING red\r\n");
    expect(p, b"put 11 0 30 1\r\nA\r\n", b"INSERTED 1\r\n");
    expect(p, b"use blue\r\n", b"USING blue\r\n");
    expect(p, b"put 21 0 30 1\r\nB\r\n", b"INSERTED 2\r\n");
    expect(p, b"reserve-job 1\r\n", b"RESERVED 1 1\r\nA\r\n");
    expect(p, b"bury 1 12\r\n", b"BURIED\r\n");
    expect(p, b"delete 1\r\n", b"DELETED\r\n");
    expect(p, b"delete 2\r\n", b"DELETED\r\n");
}

fn record(data: &[u8], code: u8) -> &[u8] {
    let (begin, end, name, id, state) = match code {
        b'a' => (4, 94, "red", 1_u64, 1),
        b'b' => (94, 185, "blue", 2, 1),
        b'c' => (185, 269, "", 1, 3),
        b'x' => (269, 353, "", 1, 0),
        b'y' => (353, 437, "", 2, 0),
        _ => panic!("record {code}"),
    };
    let bytes = &data[begin..end];
    let start = 4 + name.len();
    assert_eq!(&bytes[..4], &(name.len() as u32).to_le_bytes());
    assert_eq!(&bytes[4..start], name.as_bytes());
    assert_eq!(&bytes[start..start + 8], &id.to_le_bytes());
    assert_eq!(bytes[start + 76], state);
    bytes
}

// The signed -1 denotes an absent job. File zero is a valid source.
struct Case {
    first: u32,
    parts: &'static [&'static str],
    oldest: u32,
    sources: [i32; 2],
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            first: 1,
            parts: &[],
            oldest: 1,
            sources: [-1, -1],
        },
        Case {
            first: 0,
            parts: &[""],
            oldest: 1,
            sources: [-1, -1],
        },
        Case {
            first: 1,
            parts: &["", ""],
            oldest: 3,
            sources: [-1, -1],
        },
        Case {
            first: 0,
            parts: &["a", "", "b"],
            oldest: 0,
            sources: [0, 2],
        },
        Case {
            first: 0,
            parts: &["a", "", "b", "x"],
            oldest: 2,
            sources: [-1, 2],
        },
        Case {
            first: 1,
            parts: &["a", "b", "y"],
            oldest: 1,
            sources: [1, -1],
        },
        Case {
            first: 2,
            parts: &["a", "", "x"],
            oldest: 5,
            sources: [-1, -1],
        },
        Case {
            first: 2,
            parts: &["a", "b", "a"],
            oldest: 3,
            sources: [4, 3],
        },
        Case {
            first: 2,
            parts: &["a", "c", "bx"],
            oldest: 4,
            sources: [-1, 4],
        },
        Case {
            first: 0,
            parts: &["", "a", "c"],
            oldest: 1,
            sources: [1, -1],
        },
        Case {
            first: 2,
            parts: &["a", "a", "b"],
            oldest: 3,
            sources: [3, 4],
        },
        Case {
            first: 3,
            parts: &["b", "ac", "y"],
            oldest: 4,
            sources: [4, -1],
        },
    ]
}

impl Case {
    fn writer(&self) -> u32 {
        self.first + self.parts.len() as u32
    }

    fn prepare(&self, dir: &Path, data: &[u8]) {
        for (i, part) in self.parts.iter().enumerate() {
            let mut segment = 7_u32.to_le_bytes().to_vec();
            for c in part.bytes() {
                segment.extend(record(data, c));
            }
            fs::write(
                dir.join(format!("binlog.{}", self.first + i as u32)),
                segment,
            )
            .unwrap();
        }
    }

    fn compare(&self, dir: &Path, readers: &[OsString]) {
        let segments = || {
            (self.first..self.writer())
                .map(|n| fs::read(dir.join(format!("binlog.{n}"))).unwrap())
                .collect::<Vec<_>>()
        };
        let before = segments();
        let first = if self.parts.is_empty() { 0 } else { self.first };
        let wanted = format!(
            "{} {} {} {} {} {}\n",
            first,
            self.parts.len(),
            self.oldest,
            self.writer(),
            self.sources[0],
            self.sources[1]
        );
        for reader in readers {
            let out = Command::new(reader).arg(dir).output().unwrap();
            assert!(
                out.status.success(),
                "{reader:?} {:?}: {}",
                self.parts,
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.stdout, wanted.as_bytes(), "{reader:?} {:?}", self.parts);
            assert!(out.stderr.is_empty());
            assert_eq!(segments(), before);
            assert!(
                !dir.join(format!("binlog.{}", self.writer()))
                    .try_exists()
                    .unwrap()
            );
        }
    }

    fn check(&self, p: &TcpStream) {
        let mut probe = Peer::new(p.peer_addr().unwrap());
        let stats = probe.document(b"stats\r\n");
        field(&stats, "binlog-oldest-index", u64::from(self.oldest));
        field(&stats, "binlog-current-index", u64::from(self.writer()));
        field(&stats, "binlog-records-migrated", 0);
        field(&stats, "binlog-records-written", 0);
        field(&stats, "binlog-max-size", 4096);
        for (i, file) in self.sources.iter().enumerate() {
            let id = i + 1;
            let command = format!("stats-job {id}\r\n");
            if *file < 0 {
                probe.exchange(command.as_bytes(), "NOT_FOUND");
                continue;
            }
            let job = probe.document(command.as_bytes());
            field(&job, "file", *file as u64);
            assert_eq!(
                value(&job, "tube"),
                if id == 1 { "\"red\"" } else { "\"blue\"" }
            );
            let buried = id == 1 && self.parts.iter().any(|part| part.contains('c'));
            assert_eq!(
                value(&job, "state"),
                if buried { "buried" } else { "ready" }
            );
        }
        probe.quit();
    }
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert!(args.len() >= 2, "usage: log_oldest UPSTREAM [READER ...]");
    let server = Path::new(&args[1]);
    let root = env::temp_dir().join(format!("vn2_oldest_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    run(server, &root, write);
    let data = fs::read(root.join("binlog.1")).unwrap();
    assert_eq!(data.len(), 4096);
    assert_eq!(&data[..4], &7_u32.to_le_bytes());
    assert!(data[437..].iter().all(|&b| b == 0));
    let mut total = 0;
    for case in cases() {
        let dir = root.join(format!("case-{total}"));
        fs::create_dir(&dir).unwrap();
        case.prepare(&dir, &data);
        case.compare(&dir, &args[2..]);
        run(server, &dir, |p| case.check(p));
        for n in case.first..=case.writer() {
            assert_eq!(
                dir.join(format!("binlog.{n}")).try_exists().unwrap(),
                n >= case.oldest,
                "file {n} in {:?}",
                case.parts
            );
        }
        total += 1;
    }
    fs::remove_dir_all(&root).unwrap();
    if args.len() > 2 {
        println!("{} comparisons before cleanup.", total * (args.len() - 2));
    }
    println!("{total} restarts. The oldest file held a live body or was the new writer.");
}
