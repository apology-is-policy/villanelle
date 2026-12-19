// Observe preallocation and rotation independently. An open future file
// is not necessarily the file that receives the next record.
mod log_server;
mod observer;

use log_server::{configured, expect, run};
use observer::{Peer, field};
use std::{env, fs, net::TcpStream, path::Path};

const FRAME: usize = 4 + 7 + 80 + 50 + 2;
const JOBS: usize = 60;

fn check_file(dir: &Path, file: usize, maximum: usize, per_file: usize, jobs: usize) {
    let path = dir.join(format!("binlog.{file}"));
    assert!(path.is_file());
    let bytes = fs::read(path).unwrap();
    let first = (file - 1) * per_file;
    let count = jobs.saturating_sub(first).min(per_file);
    let used = 4 + count * FRAME;
    let len = if jobs > first + per_file {
        used
    } else {
        maximum.div_ceil(4096) * 4096
    };
    assert_eq!(bytes.len(), len, "size {maximum} job {jobs} file {file}");
    assert_eq!(bytes[..4], 7u32.to_le_bytes());
    for (j, frame) in bytes[4..used].chunks_exact(FRAME).enumerate() {
        assert_eq!(frame[..4], 7u32.to_le_bytes());
        assert_eq!(&frame[4..11], b"default");
        assert_eq!(frame[11..19], ((first + j + 1) as u64).to_le_bytes());
        assert_eq!(frame[43..47], 52u32.to_le_bytes());
        assert_eq!(frame[87], 1);
        assert_eq!(frame[91..141], [b'x'; 50]);
        assert_eq!(&frame[141..], b"\r\n");
    }
    assert!(bytes[used..].iter().all(|&b| b == 0));
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_space UPSTREAM");
    let server = Path::new(&args[1]);
    let root = env::temp_dir().join(format!("vn2_space_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let put = format!("put 0 0 100 50\r\n{}\r\n", "x".repeat(50));
    for (maximum, per_file, open) in [
        (4095, 27, &[19, 36, 53][..]),
        (4096, 27, &[19, 36, 53]),
        (4097, 27, &[19, 36, 53]),
        (7679, 52, &[34]),
        (8192, 56, &[37]),
        (8193, 56, &[37]),
    ] {
        let dir = root.join(maximum.to_string());
        fs::create_dir(&dir).unwrap();
        let probe = |p: &mut TcpStream| {
            let mut observer = Peer::new(p.peer_addr().unwrap());
            for i in 0..=JOBS {
                if i != 0 {
                    expect(p, put.as_bytes(), format!("INSERTED {i}\r\n").as_bytes());
                }
                let current = i.saturating_sub(1) / per_file + 1;
                let last = 1 + open.iter().filter(|&&id| id <= i).count();
                assert!(current <= last);
                let stats = observer.document(b"stats\r\n");
                field(&stats, "binlog-oldest-index", 1);
                field(&stats, "binlog-current-index", current as u64);
                field(&stats, "binlog-records-written", i as u64);
                field(&stats, "binlog-records-migrated", 0);
                field(&stats, "binlog-max-size", maximum as u64);
                if i != 0 {
                    let job = observer.document(format!("stats-job {i}\r\n").as_bytes());
                    field(&job, "file", current as u64);
                }
                for file in 1..=last {
                    check_file(&dir, file, maximum, per_file, i);
                }
                assert!(
                    !dir.join(format!("binlog.{}", last + 1))
                        .try_exists()
                        .unwrap()
                );
            }
            observer.exchange(b"peek 61\r\n", "NOT_FOUND");
            observer.quit();
        };
        if maximum == 4096 {
            run(server, &dir, probe);
        } else {
            configured(server, &dir, 65535, maximum as u32, probe);
        }
        println!(
            "Limit {maximum}, file 2 opened at {}, first used at {}, closed file 1 has {} bytes.",
            open[0],
            per_file + 1,
            4 + per_file * FRAME
        );
    }
    skip_reserved_file(server, &root.join("unequal"));
    fs::remove_dir_all(root).unwrap();
}

// File 4 holds only reservations. The fifth put needs more than
// either remaining reservation in files 3 and 4.
fn skip_reserved_file(server: &Path, dir: &Path) {
    fs::create_dir(dir).unwrap();
    configured(server, dir, 65535, 601, |p| {
        let mut observer = Peer::new(p.peer_addr().unwrap());
        for (i, current) in [1, 1, 2, 3, 5].into_iter().enumerate() {
            let id = i + 1;
            let size = id * 67;
            let put = format!("put 0 0 100 {size}\r\n{}\r\n", "a".repeat(size));
            expect(p, put.as_bytes(), format!("INSERTED {id}\r\n").as_bytes());
            let stats = observer.document(b"stats\r\n");
            field(&stats, "binlog-current-index", current);
            field(&stats, "binlog-records-written", id as u64);
            field(&stats, "binlog-records-migrated", 0);
            let job = observer.document(format!("stats-job {id}\r\n").as_bytes());
            field(&job, "file", current);
            if id == 4 {
                let future = fs::read(dir.join("binlog.4")).unwrap();
                assert_eq!(future.len(), 4096);
                assert_eq!(future[..4], 7u32.to_le_bytes());
                assert!(future[4..].iter().all(|&b| b == 0));
                assert!(!dir.join("binlog.5").try_exists().unwrap());
            }
        }
        observer.quit();
    });
    let lengths: Vec<_> = (1..=6)
        .map(|i| fs::metadata(dir.join(format!("binlog.{i}"))).unwrap().len())
        .collect();
    assert_eq!(lengths, [391, 298, 365, 4, 4096, 4096]);
    assert_eq!(fs::read(dir.join("binlog.4")).unwrap(), 7u32.to_le_bytes());
    assert!(!dir.join("binlog.7").try_exists().unwrap());
    run(server, dir, |p| {
        for id in 1..=5 {
            let size = id * 67;
            let found = format!("FOUND {id} {size}\r\n{}\r\n", "a".repeat(size));
            expect(p, format!("peek {id}\r\n").as_bytes(), found.as_bytes());
        }
    });
    println!("Limit 601, full records in files 1, 1, 2, 3, 5. All five jobs survived restart.");
}
