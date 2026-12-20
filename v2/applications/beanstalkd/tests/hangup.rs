//! Shut down only the sending half while a worker is waiting for a job.
mod log_server;
mod observer;

use observer::{Peer, field, value};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use std::{env, fs, path::Path};

const LIMIT: Duration = Duration::from_secs(5);

fn wait_for(p: &mut Peer, waiting: u64, ready: u64) {
    let start = Instant::now();
    loop {
        let tube = p.document(b"stats-tube default\r\n");
        if value(&tube, "current-waiting") == waiting.to_string()
            && value(&tube, "current-jobs-ready") == ready.to_string()
        {
            break;
        }
        assert!(
            start.elapsed() < LIMIT,
            "waiting {waiting}, ready {ready}: {tube}"
        );
        std::thread::yield_now();
    }
    let report = p.document(b"stats\r\n");
    field(&report, "current-waiting", waiting);
    field(&report, "current-jobs-ready", ready);
}

fn worker(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&addr, LIMIT).unwrap();
    stream.set_read_timeout(Some(LIMIT)).unwrap();
    stream.set_write_timeout(Some(LIMIT)).unwrap();
    stream
}

fn half_close(addr: SocketAddr, p: &mut Peer, command: &[u8], lines: usize) {
    let mut c = worker(addr);
    c.write_all(command).unwrap();
    wait_for(p, 1, 0);
    // Write only after we have observed the registration. The following
    // input must survive the wait, including the final delimiter.
    c.write_all(&b"list-tube-used\r\n".repeat(lines)).unwrap();
    c.shutdown(Shutdown::Write).unwrap();
    log_server::expect(&mut c, b"", b"TIMED_OUT\r\n");
    for _ in 0..lines {
        log_server::expect(&mut c, b"", b"USING default\r\n");
    }
    assert_eq!(c.read(&mut [0]).unwrap(), 0);
    wait_for(p, 0, 0);
}

fn observe(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    for cmd in [b"reserve\r\n".as_slice(), b"reserve-with-timeout 60\r\n"] {
        for lines in [0, 1, 40] {
            half_close(addr, &mut p, cmd, lines);
        }
    }

    // Without a FIN, unread bytes leave the wait intact. Deliver a job
    // and read the queued command's reply after its complete body.
    let mut c = worker(addr);
    c.write_all(b"reserve\r\n").unwrap();
    wait_for(&mut p, 1, 0);
    c.write_all(b"list-tube-used\r\n").unwrap();
    wait_for(&mut p, 1, 0);
    p.exchange(b"put 4 0 120 3\r\na\0z\r\n", "INSERTED 1");
    log_server::expect(&mut c, b"", b"RESERVED 1 3\r\na\0z\r\nUSING default\r\n");
    wait_for(&mut p, 0, 0);

    // A worker who leaves completely must give back its earlier job.
    c.write_all(b"reserve\r\n").unwrap();
    wait_for(&mut p, 1, 0);
    field(&p.document(b"stats\r\n"), "current-jobs-reserved", 1);
    drop(c);
    wait_for(&mut p, 0, 1);
    field(&p.document(b"stats\r\n"), "current-jobs-reserved", 0);
    p.exchange(b"delete 1\r\n", "DELETED");
    wait_for(&mut p, 0, 0);
    p.quit();
    println!("6 half closes, one pipelined delivery and one return on disconnect");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: hangup SERVER_OR_LOOPBACK_ADDRESS");
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_hangup_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        observe(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
