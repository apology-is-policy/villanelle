//! Give the pinned server a second full record with a different name.
//! Each restart gets its own directory and a copy of the original bytes.
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, fs, path::Path};

fn append(original: &[u8], name: &str, deleted: bool) -> Vec<u8> {
    assert_eq!(original.len(), 4096);
    assert_eq!(&original[..4], &7_u32.to_le_bytes());
    assert_eq!(&original[4..8], &3_u32.to_le_bytes());
    assert_eq!(&original[8..11], b"red");
    let header = &original[11..91];
    assert_eq!(&header[..8], &1_u64.to_le_bytes());
    assert_eq!(header[76], 1);
    assert_eq!(&original[91..94], b"A\r\n");
    assert_eq!(&original[94..98], &4_u32.to_le_bytes());
    assert_eq!(&original[98..102], b"blue");
    assert_eq!(&original[102..110], &2_u64.to_le_bytes());
    assert_eq!(&original[182..185], b"B\r\n");
    assert!(original[185..].iter().all(|&b| b == 0));
    let mut copy = original[..185].to_vec();
    if deleted {
        copy.extend_from_slice(&0_u32.to_le_bytes());
        copy.extend_from_slice(header);
        let state = copy.len() - 4;
        copy[state] = 0;
    }
    copy.extend_from_slice(&(name.len() as u32).to_le_bytes());
    copy.extend_from_slice(name.as_bytes());
    let mut r = header.to_vec();
    r[8..12].copy_from_slice(&2_u32.to_le_bytes());
    copy.extend_from_slice(&r);
    copy.extend_from_slice(b"C\r\n");
    copy.resize(original.len(), 0);
    copy
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_name_change UPSTREAM");
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_change_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    run(server, &dir, |p| {
        expect(p, b"use red\r\n", b"USING red\r\n");
        expect(p, b"put 5 0 45 1\r\nA\r\n", b"INSERTED 1\r\n");
        expect(p, b"use blue\r\n", b"USING blue\r\n");
        expect(p, b"put 8 0 45 1\r\nB\r\n", b"INSERTED 2\r\n");
    });
    let file = dir.join("binlog.1");
    let bytes = fs::read(&file).unwrap();
    for deleted in [false, true] {
        for name in ["red", "blue", "green", "default"] {
            let trial = dir.join(format!("{deleted}-{name}"));
            fs::create_dir(&trial).unwrap();
            fs::write(trial.join("binlog.1"), append(&bytes, name, deleted)).unwrap();
            run(server, &trial, |p| {
                let mut peer = Peer::new(p.peer_addr().unwrap());
                let expected = if deleted { name } else { "red" };
                let listing = if !deleted {
                    "---\n- default\n- red\n- blue\n".to_string()
                } else if matches!(name, "blue" | "default") {
                    "---\n- default\n- blue\n".to_string()
                } else {
                    format!("---\n- default\n- blue\n- {name}\n")
                };
                assert_eq!(peer.document(b"list-tubes\r\n"), listing);
                for (id, tube, pri) in [(1, expected, 2), (2, "blue", 8)] {
                    let report = peer.document(format!("stats-job {id}\r\n").as_bytes());
                    assert_eq!(value(&report, "tube"), format!("\"{tube}\""));
                    field(&report, "id", id);
                    field(&report, "file", 1);
                    field(&report, "pri", pri);
                }
                if !deleted {
                    peer.exchange(b"stats-tube green\r\n", "NOT_FOUND");
                }
                peer.quit();
                expect(p, b"peek 1\r\n", b"FOUND 1 1\r\nC\r\n");
                expect(p, b"peek 2\r\n", b"FOUND 2 1\r\nB\r\n");
                expect(p, b"put 1 0 30 1\r\nx\r\n", b"INSERTED 3\r\n");
            });
        }
    }
    assert_eq!(fs::read(file).unwrap(), bytes);
    fs::remove_dir_all(dir).unwrap();
    println!("Eight restarts. A live ID keeps its name. After deletion the full record chooses.");
}
