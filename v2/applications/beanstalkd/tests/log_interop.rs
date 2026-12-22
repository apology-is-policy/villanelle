//! Put binary payloads at the size limit. On each fresh copy, check
//! both the next read and the first newly issued job ID.
mod log_server;
mod process;

use log_server::expect;
use process::Server;
use std::{env, fs, net::TcpStream, path::Path, time::Duration};

fn serve(exe: &Path, dir: &Path, limit: u32, test: impl FnOnce(&mut TcpStream)) {
    let mut server = Server::spawn(
        exe,
        &[
            "-p0",
            "-s4096",
            "-b",
            dir.to_str().unwrap(),
            "-z",
            &limit.to_string(),
        ],
    );
    let bound = server.address();
    let wait = Duration::from_secs(5);
    let mut peer = TcpStream::connect_timeout(&bound, wait)
        .unwrap_or_else(|e| panic!("connect to server {} at {bound}: {e}", server.id()));
    peer.set_read_timeout(Some(wait)).unwrap();
    peer.set_write_timeout(Some(wait)).unwrap();
    test(&mut peer);
    server.signal("-TERM");
    server.expect(0, "", "stopped after 1 connections with 0 errors\n");
}

fn send(peer: &mut TcpStream, data: &[u8]) {
    let mut put = format!("put 7 0 99 {}\r\n", data.len()).into_bytes();
    put.extend_from_slice(data);
    put.extend_from_slice(b"\r\n");
    let reply = if data.len() > 16 {
        "JOB_TOO_BIG"
    } else {
        "INSERTED 1"
    };
    expect(peer, &put, format!("{reply}\r\n").as_bytes());
    peek(peer, data, data.len() <= 16);
}

fn peek(peer: &mut TcpStream, data: &[u8], found: bool) {
    if found {
        let mut reply = format!("FOUND 1 {}\r\n", data.len()).into_bytes();
        reply.extend_from_slice(data);
        reply.extend_from_slice(b"\r\n");
        expect(peer, b"peek 1\r\n", &reply);
    } else {
        expect(peer, b"peek 1\r\n", b"NOT_FOUND\r\n");
    }
}

fn first(peer: &mut TcpStream, data: &[u8], found: bool) {
    peek(peer, data, found);
    let id = if found { 2 } else { 1 };
    expect(
        peer,
        b"put 7 0 99 1\r\nR\r\n",
        format!("INSERTED {id}\r\n").as_bytes(),
    );
    expect(
        peer,
        format!("peek {id}\r\n").as_bytes(),
        format!("FOUND {id} 1\r\nR\r\n").as_bytes(),
    );
}

fn refuse(exe: &Path, dir: &Path) {
    let file = dir.join("binlog.1");
    let before = fs::read(&file).unwrap();
    Server::spawn(exe, &["-p0", "-s4096", "-b", dir.to_str().unwrap(), "-z13"]).expect(
        1,
        "",
        "log recovery failed: job in binlog.1 at byte 4 exceeds the job size limit\n",
    );
    assert_eq!(fs::read(file).unwrap(), before);
    assert!(!dir.join("binlog.2").exists());
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: log_interop QUEUE UPSTREAM");
    let port = Path::new(&args[1]);
    let original = Path::new(&args[2]);
    let root = env::temp_dir().join(format!("vn2_log_interop_{}", std::process::id()));
    fs::create_dir(&root).unwrap();

    let mut counts = [0; 4];
    for writer in ["original", "port"] {
        for n in 13..=17 {
            let path = root.join(format!("{writer}-{n}"));
            fs::create_dir(&path).unwrap();
            let data = &b"\0\r\n\xff1\0\r\n\xff1\0\r\n\xff1ab"[..n];
            if writer == "port" {
                serve(port, &path, 16, |p| send(p, data));
            } else {
                log_server::limited(original, &path, 16, |p| send(p, data));
            }

            for limit in [13, 16, 65535] {
                for reader in ["original", "port"] {
                    let dir = path.join(format!("{reader}-{limit}"));
                    fs::create_dir(&dir).unwrap();
                    fs::copy(path.join("binlog.1"), dir.join("binlog.1")).unwrap();

                    let inserted = n <= 16;
                    if reader == "port" && inserted && n > limit {
                        refuse(port, &dir);
                        counts[1] += 1;
                        continue;
                    }
                    // The pinned reader charges CR LF when recovering.
                    let found = inserted && (reader == "port" || n + 2 <= limit);
                    let read = |p: &mut TcpStream| first(p, data, found);
                    if reader == "port" {
                        serve(port, &dir, limit as u32, read);
                    } else if limit == 65535 {
                        log_server::run(original, &dir, read);
                    } else {
                        log_server::limited(original, &dir, limit as u32, read);
                    }
                    counts[if found {
                        0
                    } else if inserted {
                        2
                    } else {
                        3
                    }] += 1;
                }
            }
        }
    }
    assert_eq!(counts, [30, 6, 12, 12]);
    fs::remove_dir_all(root).unwrap();
    println!("60 restarts, 30 recovered, 6 refused, 12 missing upstream, 12 never inserted");
}
