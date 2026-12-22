//! Exercise the public server and the original as independent readers.
//! The latest headers may be empty even while the current writer is full.
use crate::{
    check,
    log_server::{configured, expect},
    process::Server,
    write,
};
use std::{fs, net::TcpStream, path::Path, time::Duration};

fn session(
    port: Option<&Path>,
    upstream: &Path,
    dir: &Path,
    size: u32,
    test: impl FnOnce(&mut TcpStream),
) {
    let Some(exe) = port else {
        return configured(upstream, dir, 65535, size, test);
    };
    let mut server = Server::spawn(
        exe,
        &["-p0", "-s", &size.to_string(), "-b", dir.to_str().unwrap()],
    );
    let bound = server.address();
    let wait = Duration::from_secs(5);
    let mut peer = TcpStream::connect_timeout(&bound, wait)
        .unwrap_or_else(|e| panic!("connect to server {} at {bound}: {e}", server.id()));
    peer.set_read_timeout(Some(wait)).unwrap();
    peer.set_write_timeout(Some(wait)).unwrap();
    test(&mut peer);
    server.signal("-TERM");
    server.expect(0, "", "stopped after 2 connections with 0 errors\n");
}

pub fn compare(upstream: &Path, port: &Path, root: &Path) {
    let limits = [(184, 11, 14), (256, 8, 11), (512, 3, 5), (4096, 1, 2)];
    let mut recovered = 0;
    for (size, current, next) in limits {
        for writer in [Some(port), None] {
            let from = root.join(format!("write-{size}-{}", writer.is_some()));
            fs::create_dir(&from).unwrap();
            session(writer, upstream, &from, size, |p| write(p, current));
            for reader in [Some(port), None] {
                let into = from.join(format!("read-{}", reader.is_some()));
                fs::create_dir(&into).unwrap();
                for n in 1..next {
                    let name = format!("binlog.{n}");
                    fs::copy(from.join(&name), into.join(&name)).unwrap();
                }
                assert!(!from.join(format!("binlog.{next}")).exists());
                session(reader, upstream, &into, size, |p| {
                    check(p, true, next);
                    expect(p, b"put 11 0 30 1\r\nx\r\n", b"INSERTED 6\r\n");
                    expect(p, b"peek 6\r\n", b"FOUND 6 1\r\nx\r\n");
                });
                recovered += 1;
            }
        }
    }
    assert_eq!(recovered, 16);
    println!("8 queues and 16 restarts, every reader recovered four jobs and issued ID 6");
}
