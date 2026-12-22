//! Drive the executable over a file socket, including occupied names.
use crate::process::Server;
use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    net::TcpListener,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    time::Duration,
};

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn connect(path: &Path) -> UnixStream {
    let peer = UnixStream::connect(path).unwrap();
    let limit = Some(Duration::from_secs(5));
    peer.set_read_timeout(limit).unwrap();
    peer.set_write_timeout(limit).unwrap();
    peer
}

fn exchange(peer: &mut UnixStream, request: &[u8], reply: &[u8]) {
    peer.write_all(request).unwrap();
    let mut data = vec![0; reply.len()];
    peer.read_exact(&mut data).unwrap();
    assert_eq!(data, reply);
}

fn report(peer: &UnixStream) -> String {
    let mut to = peer;
    to.write_all(b"stats\r\n").unwrap();
    let (mut reader, mut head) = (BufReader::new(peer), String::new());
    reader.read_line(&mut head).unwrap();
    let size: usize = head.trim_end()[3..].parse().unwrap();
    let mut text = vec![0; size + 2];
    reader.read_exact(&mut text).unwrap();
    String::from_utf8(text).unwrap()
}

fn absent(path: &Path) {
    assert_eq!(
        fs::symlink_metadata(path).unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

pub fn exercise(exe: &Path) {
    // The full temporary build path can exceed the socket name limit.
    let root = PathBuf::from(format!("/tmp/vn2-queue-endpoints-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let directory = Directory(root);
    let path = directory.0.join("job queue\nλ");
    let address = format!("unix:{}", path.display());
    let short = format!("-l{address}");
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupied.local_addr().unwrap().port().to_string();

    fs::write(&path, b"keep").unwrap();
    Server::spawn(exe, &["-l", &address]).expect(1, "", "could not listen\n");
    assert_eq!(fs::read(&path).unwrap(), b"keep");
    fs::remove_file(&path).unwrap();
    let long = format!("{address}{}", "s".repeat(108));
    Server::spawn(exe, &["-l", &long]).expect(1, "", "could not listen\n");
    let pipe = fs::File::open("/dev/null").unwrap();
    Server::with_stdout(exe, &[&short], pipe.into()).expect(1, "", "could not announce listener\n");
    absent(&path);

    let mut server = Server::spawn(exe, &["-l", "127.0.0.1", &short, "-p", &port, "-z4"]);
    assert_eq!(server.announcement(), "unix\n");
    assert!(fs::symlink_metadata(&path).unwrap().file_type().is_socket());
    Server::spawn(exe, &["-l", &address]).expect(1, "", "could not listen\n");
    let mut producer = connect(&path);
    exchange(
        &mut producer,
        b"put 0 0 60 5\r\n12345\r\nput 0 0 60 4\r\nx\0\xffy\r\npeek 1\r\n",
        b"JOB_TOO_BIG\r\nINSERTED 1\r\nFOUND 1 4\r\nx\0\xffy\r\n",
    );
    let mut worker = connect(&path);
    exchange(&mut worker, b"reserve\r\n", b"RESERVED 1 4\r\nx\0\xffy\r\n");
    server.signal("-TERM");
    // The server that found the name taken asked for a connection too.
    server.expect(0, "", "stopped after 3 connections with 0 errors\n");
    for mut peer in [producer, worker] {
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }
    absent(&path);

    // A client can send its job and leave before its connection is taken.
    let mut held = Server::spawn(exe, &["-l", &address]);
    assert_eq!(held.announcement(), "unix\n");
    held.pause();
    let mut leaver = connect(&path);
    leaver.write_all(b"put 0 0 60 1\r\ny\r\n").unwrap();
    drop(leaver);
    held.resume();
    let mut worker = connect(&path);
    exchange(
        &mut worker,
        b"reserve-with-timeout 4\r\n",
        b"RESERVED 1 1\r\ny\r\n",
    );
    held.signal("-TERM");
    held.expect(0, "", "stopped after 2 connections with 0 errors\n");
    absent(&path);

    // A killed server leaves its socket behind. The next one takes the name.
    let mut killed = Server::spawn(exe, &["-l", &address]);
    assert_eq!(killed.announcement(), "unix\n");
    drop(killed);
    assert!(fs::symlink_metadata(&path).unwrap().file_type().is_socket());

    let mut again = Server::spawn(exe, &["-l", &address]);
    assert_eq!(again.announcement(), "unix\n");
    let mut peer = connect(&path);
    exchange(&mut peer, b"peek 1\r\n", b"NOT_FOUND\r\n");
    assert!(report(&peer).contains("\nbinlog-max-size: 10485760\n"));
    fs::remove_file(&path).unwrap();
    fs::write(&path, b"replacement").unwrap();
    again.signal("-INT");
    again.expect(0, "", "stopped after 1 connections with 0 errors\n");
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    assert_eq!(fs::read(&path).unwrap(), b"replacement");

    let mut tcp = Server::spawn(exe, &[&short, "-l127.0.0.1", "-p0"]);
    tcp.address();
    tcp.signal("-TERM");
    tcp.expect(0, "", "stopped after 0 connections with 0 errors\n");
    assert_eq!(fs::read(&path).unwrap(), b"replacement");
    fs::remove_file(&path).unwrap();

    // A log works the same way behind a file socket. A server that is told no
    // size takes the original's.
    let log = directory.0.join("log");
    fs::create_dir(&log).unwrap();
    let args = ["-l", &address, "-b", log.to_str().unwrap(), "-s4096"];
    let sized: [(&[&str], u32, &[u8], &[u8]); 2] = [
        (&args, 4096, b"put 0 0 60 1\r\ny\r\n", b"INSERTED 1\r\n"),
        (&args[..4], 10485760, b"peek 1\r\n", b"FOUND 1 1\r\ny\r\n"),
    ];
    for (args, size, request, reply) in sized {
        let mut server = Server::spawn(exe, args);
        assert_eq!(server.announcement(), "unix\n");
        let mut peer = connect(&path);
        exchange(&mut peer, request, reply);
        assert!(report(&peer).contains(&format!("\nbinlog-max-size: {size}\n")));
        server.signal("-TERM");
        server.expect(0, "", "stopped after 1 connections with 0 errors\n");
        absent(&path);
    }
    fs::remove_dir_all(&log).unwrap();
    assert!(fs::read_dir(&directory.0).unwrap().next().is_none());
}
