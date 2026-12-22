//! Apply a three-file allocation pattern to each server in a fresh directory.
//! Spell out the observed differences on a refused reservation or batch kick.
pub mod log_server;
mod observer;
mod process;

use log_server::expect;
use observer::{Peer, field, value};
use process::Server;
use std::{
    env, fs,
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Request {
    Bury,
    Release,
    Single,
    One,
    Two,
    Put,
}

fn exercise(peer: &mut TcpStream, op: Request, pattern: &str, original: bool, dir: &Path) {
    use Request::*;
    let room = pattern == "111";
    let held = matches!(op, Bury | Release);
    let delayed = matches!(op, Single | One | Two);
    let moved = delayed && (room || (original && op == Two && pattern == "101"));
    let delay = if delayed { 3600 } else { 0 };
    let put = format!("put 15 {delay} 100 3\r\nabc\r\n");
    expect(peer, put.as_bytes(), b"INSERTED 1\r\n");
    if held {
        expect(peer, b"reserve-job 1\r\n", b"RESERVED 1 3\r\nabc\r\n");
    }
    let (command, accepted, refused) = match op {
        Bury => ("bury 1 23", "BURIED", "INTERNAL_ERROR"),
        Release => ("release 1 25 3600", "RELEASED", "OUT_OF_MEMORY"),
        Single => ("kick-job 1", "KICKED", "NOT_FOUND"),
        One => (
            "kick 1",
            "KICKED 1",
            if original { "KICKED 1" } else { "KICKED 0" },
        ),
        Two => (
            "kick 2",
            "KICKED 1",
            if original { "KICKED 2" } else { "KICKED 0" },
        ),
        Put => ("put 15 0 100 3\r\nxyz", "INSERTED 2", "OUT_OF_MEMORY"),
    };
    let reply = if room { accepted } else { refused };
    expect(
        peer,
        format!("{command}\r\n").as_bytes(),
        format!("{reply}\r\n").as_bytes(),
    );

    let mut observer = Peer::new(peer.peer_addr().unwrap());
    let report = observer.document(b"stats-job 1\r\n");
    let (state, priority) = match op {
        Bury if room => ("buried", 23),
        Bury if original => ("reserved", 23),
        Release if room => ("delayed", 25),
        Bury | Release => ("reserved", 15),
        Single | One | Two if !moved => ("delayed", 15),
        _ => ("ready", 15),
    };
    assert_eq!(value(&report, "state"), state);
    field(&report, "pri", priority);
    field(&report, "kicks", u64::from(moved));
    observer.exchange(b"peek 1\r\n", "FOUND 1 3");
    assert_eq!(observer.line(), "abc");
    observer.quit();

    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    files.sort();
    let mut names = vec!["binlog.1"];
    if room || moved {
        names.push("binlog.2");
    }
    if room && op == Put {
        names.push("binlog.3");
    }
    names.push("lock");
    assert_eq!(files, names);

    let reserved = held && !room;
    let touch: &[u8] = if reserved && !original {
        b"TOUCHED\r\n"
    } else {
        b"NOT_FOUND\r\n"
    };
    let delete: &[u8] = if reserved && original {
        b"NOT_FOUND\r\n"
    } else {
        b"DELETED\r\n"
    };
    expect(peer, b"touch 1\r\n", touch);
    expect(peer, b"delete 1\r\n", delete);
    peer.write_all(b"quit\r\n").unwrap();
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);
}

fn port(exe: &Path, dir: &Path, test: impl FnOnce(&mut TcpStream)) {
    let mut server = Server::spawn(exe, &["-p0", "-s184", "-f0", "-b", dir.to_str().unwrap()]);
    let bound = server.address();
    let wait = Duration::from_secs(5);
    let mut peer = TcpStream::connect_timeout(&bound, wait)
        .unwrap_or_else(|e| panic!("connect to {} at {bound}: {e}", server.id()));
    peer.set_read_timeout(Some(wait)).unwrap();
    peer.set_write_timeout(Some(wait)).unwrap();
    test(&mut peer);
    server.signal("-TERM");
    server.expect(0, "", "stopped after 2 connections with 0 errors\n");
}

fn main() {
    use Request::*;
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: log_space UPSTREAM VILLANELLE");
    let pattern = env::var("QUEUE_TEST_ALLOCATIONS").unwrap();
    assert!(matches!(pattern.as_str(), "100" | "101" | "111"));
    let dir = env::temp_dir().join(format!("log_space_{}", std::process::id()));
    for op in [Bury, Release, Single, One, Two, Put] {
        for original in [true, false] {
            fs::create_dir(&dir).unwrap();
            let check = |peer: &mut TcpStream| exercise(peer, op, &pattern, original, &dir);
            if original {
                log_server::configured(Path::new(&args[1]), &dir, 65535, 184, check);
            } else {
                port(Path::new(&args[2]), &dir, check);
            }
            fs::remove_dir_all(&dir).unwrap();
        }
    }
    println!("Allocation pattern {pattern}, six requests on each server");
}
