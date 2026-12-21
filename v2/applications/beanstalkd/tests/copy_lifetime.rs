//! Observe how an unfinished reply keeps the tube alive after delete.
mod log_server;
mod observer;

use observer::{Peer, field, value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

const SIZE: usize = 8 * 1024 * 1024;
const LIMIT: Duration = Duration::from_secs(8);

fn receive(stream: &mut TcpStream, data: &[u8]) {
    let mut buffer = [0; 8192];
    for expected in data.chunks(buffer.len()) {
        stream.read_exact(&mut buffer[..expected.len()]).unwrap();
        assert_eq!(&buffer[..expected.len()], expected);
    }
}

fn expired(p: &mut Peer, id: u64) {
    let start = Instant::now();
    loop {
        let doc = p.document(format!("stats-job {id}\r\n").as_bytes());
        if value(&doc, "state") == "ready" {
            field(&doc, "timeouts", 1);
            field(&doc, "reserves", 1);
            return;
        }
        assert_eq!(value(&doc, "state"), "reserved");
        assert!(start.elapsed() < LIMIT, "reservation did not expire");
        thread::sleep(Duration::from_millis(10));
    }
}

fn observe(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    field(&p.document(b"stats\r\n"), "max-job-size", SIZE as u64);
    let data: Vec<_> = (0..SIZE)
        .map(|i| (i ^ (i >> 8) ^ (i >> 16)) as u8)
        .collect();
    for (id, command, status) in [(1, "peek", "FOUND"), (2, "reserve-job", "RESERVED")] {
        p.exchange(b"use transient\r\n", "USING transient");
        p.send(format!("put 3 0 1 {SIZE}\r\n").as_bytes());
        p.send(&data);
        p.exchange(b"\r\n", &format!("INSERTED {id}"));
        p.exchange(b"use default\r\n", "USING default");

        let mut reader = TcpStream::connect_timeout(&addr, LIMIT).unwrap();
        reader.set_read_timeout(Some(LIMIT)).unwrap();
        reader.set_write_timeout(Some(LIMIT)).unwrap();
        reader
            .write_all(format!("{command} {id}\r\n").as_bytes())
            .unwrap();
        receive(&mut reader, format!("{status} {id} {SIZE}\r\n").as_bytes());
        receive(&mut reader, &data[..17]);
        if id == 2 {
            expired(&mut p, id);
        }
        p.exchange(format!("delete {id}\r\n").as_bytes(), "DELETED");
        p.exchange(format!("peek {id}\r\n").as_bytes(), "NOT_FOUND");
        let doc = p.document(b"stats-tube transient\r\n");
        assert_eq!(value(&doc, "name"), "\"transient\"");
        for field_name in [
            "current-using",
            "current-watching",
            "current-waiting",
            "current-jobs-ready",
            "current-jobs-buried",
            "current-jobs-reserved",
            "current-jobs-delayed",
        ] {
            field(&doc, field_name, 0);
        }
        field(&doc, "total-jobs", 1);
        assert_eq!(
            p.document(b"list-tubes\r\n"),
            "---\n- default\n- transient\n"
        );

        receive(&mut reader, &data[17..]);
        receive(&mut reader, b"\r\n");
        // This command is a barrier. Its reply must follow release of the copy.
        log_server::expect(&mut reader, b"stats-tube transient\r\n", b"NOT_FOUND\r\n");
        assert_eq!(p.document(b"list-tubes\r\n"), "---\n- default\n");
        reader.write_all(b"quit\r\n").unwrap();
        assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    }
    p.quit();
    println!("Peek and expired reservation each held the tube until the reply ended.");
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove the two temporary logs");
    }
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        2,
        "usage: copy_lifetime SERVER_OR_LOOPBACK_ADDRESS"
    );
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_copy_lifetime_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let upstream = Path::new(&args[1]);
    // A small reply has finished before the delete on this connection.
    let small = dir.join("small");
    fs::create_dir(&small).unwrap();
    log_server::run(upstream, &small, |s| {
        log_server::expect(
            s,
            b"use short\r\nput 1 0 1 1\r\nx\r\nuse default\r\n",
            b"USING short\r\nINSERTED 1\r\nUSING default\r\n",
        );
        log_server::expect(
            s,
            b"peek 1\r\ndelete 1\r\nstats-tube short\r\n",
            b"FOUND 1 1\r\nx\r\nDELETED\r\nNOT_FOUND\r\n",
        );
    });
    let large = dir.join("large");
    fs::create_dir(&large).unwrap();
    log_server::configured(upstream, &large, SIZE as u32, 3 * SIZE as u32, |s| {
        observe(s.peer_addr().unwrap());
    });
}
