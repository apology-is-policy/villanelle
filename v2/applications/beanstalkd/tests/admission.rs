//! Peers that the listener cannot admit: gone before the accept, or
//! more than the process has descriptors for. Neither ends the service.
//! And more waiting operations than descriptors, and a peer that is
//! always ready.
use super::observer::{Peer, value};
use super::process::Server;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(10);

#[repr(C)]
struct Linger {
    on: i32,
    seconds: i32,
}

unsafe extern "C" {
    fn setsockopt(fd: i32, level: i32, name: i32, value: *const Linger, size: u32) -> i32;
}

// SOL_SOCKET and SO_LINGER.
#[cfg(target_os = "linux")]
const LINGER: (i32, i32) = (1, 13);
#[cfg(not(target_os = "linux"))]
const LINGER: (i32, i32) = (0xffff, 0x80);

/// Forty peers connect and reset while the process is stopped, so every
/// reset precedes its accept. The job put before them is still there
/// and a later peer is served. One more peer sends a job and closes,
/// which is no reset, and that job is kept as well.
fn resets(exe: &Path) {
    let mut server = Server::spawn(exe, &["-p0"]);
    let address = server.address();
    let mut first = Peer::new(address);
    first.exchange(b"put 0 0 60 1\r\nx\r\n", "INSERTED 1");
    server.pause();
    for _ in 0..40 {
        let peer = TcpStream::connect_timeout(&address, LIMIT).unwrap();
        let abort = Linger { on: 1, seconds: 0 };
        let size = size_of::<Linger>() as u32;
        let set = unsafe { setsockopt(peer.as_raw_fd(), LINGER.0, LINGER.1, &abort, size) };
        assert_eq!(set, 0);
    }
    let mut leaver = TcpStream::connect_timeout(&address, LIMIT).unwrap();
    leaver.write_all(b"put 1 0 60 1\r\ny\r\n").unwrap();
    drop(leaver);
    server.resume();
    let job = first.document(b"stats-job 1\r\n");
    assert_eq!(value(&job, "state"), "ready");
    let mut late = Peer::new(address);
    late.exchange(b"list-tube-used\r\n", "USING default");
    late.exchange(b"reserve\r\n", "RESERVED 1 1");
    assert_eq!(late.line(), "x");
    late.exchange(b"reserve-with-timeout 4\r\n", "RESERVED 2 1");
    assert_eq!(late.line(), "y");
    late.quit();
    first.quit();
    server.signal("-TERM");
    // As in the original, a peer counts once its connection is taken.
    server.expect(0, "", "stopped after 43 connections with 0 errors\n");
}

fn processor_seconds(peer: &mut Peer) -> f64 {
    let report = peer.document(b"stats\r\n");
    let seconds = |name| value(&report, name).parse::<f64>().unwrap();
    seconds("rusage-utime") + seconds("rusage-stime")
}

/// Ninety idle peers for a table of 64 descriptors. The server keeps
/// serving the peers it has and uses no processor time while the rest
/// wait in the backlog. It admits them once descriptors are free.
fn idle(exe: &Path) {
    let paused = "accept paused: Too many open files\n";
    let mut server = Server::limited(exe, &["-p0"], 64);
    let address = server.address();
    let mut first = Peer::new(address);
    first.exchange(b"put 0 0 60 1\r\nx\r\n", "INSERTED 1");
    let mut held: Vec<TcpStream> = (0..90)
        .map(|_| TcpStream::connect_timeout(&address, LIMIT).unwrap())
        .collect();
    let mut last = held.pop().unwrap();
    last.write_all(b"list-tube-used\r\n").unwrap();
    last.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let before = processor_seconds(&mut first);
    let silence = last.read(&mut [0]).unwrap_err().kind();
    assert!(matches!(
        silence,
        ErrorKind::WouldBlock | ErrorKind::TimedOut
    ));
    let used = processor_seconds(&mut first) - before;
    assert!(used < 0.5, "{used} s of processor time in one second");
    let job = first.document(b"stats-job 1\r\n");
    assert_eq!(value(&job, "state"), "ready");

    // The backlog is admitted in order, so a reply to the last peer
    // means that all ninety were accepted.
    held.drain(..40);
    last.set_read_timeout(Some(LIMIT)).unwrap();
    let mut reply = [0; 15];
    last.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"USING default\r\n");
    drop(held);
    drop(last);
    first.quit();
    server.signal("-TERM");
    let report = server.stopped(0, "");
    let rest = report.trim_start_matches(paused);
    assert!(rest.len() < report.len(), "{report}");
    assert_eq!(rest, "stopped after 91 connections with 0 errors\n");
}

/// Forty workers that each hold a reserved job, under a table of 64
/// descriptors. Each waits for its socket and for the deadline of its
/// job, which is more operations than the process may have descriptors.
fn holders(exe: &Path) {
    let mut server = Server::limited(exe, &["-p0"], 64);
    let address = server.address();
    let mut producer = Peer::new(address);
    let mut workers = Vec::new();
    for job in 1..=40 {
        producer.exchange(b"put 0 0 3600 1\r\nx\r\n", &format!("INSERTED {job}"));
        let mut worker = Peer::new(address);
        worker.exchange(b"reserve-with-timeout 0\r\n", &format!("RESERVED {job} 1"));
        assert_eq!(worker.line(), "x");
        workers.push(worker);
    }
    let tube = producer.document(b"stats-tube default\r\n");
    assert_eq!(value(&tube, "current-jobs-reserved"), "40");
    for (worker, job) in workers.iter_mut().zip(1..) {
        worker.exchange(format!("delete {job}\r\n").as_bytes(), "DELETED");
    }
    drop(workers);
    producer.quit();
    server.signal("-TERM");
    server.expect(0, "", "stopped after 41 connections with 0 errors\n");
}

/// One peer sends commands without pause and reads the replies in
/// another thread. A peer admitted after it is answered meanwhile.
fn flood(exe: &Path) {
    let mut server = Server::spawn(exe, &["-p0"]);
    let address = server.address();
    let mut busy = TcpStream::connect_timeout(&address, LIMIT).unwrap();
    let mut late = TcpStream::connect_timeout(&address, LIMIT).unwrap();
    late.set_read_timeout(Some(LIMIT)).unwrap();
    let stop = AtomicBool::new(false);
    let mut reply = [0; 15];
    // Stop the busy peer before any assertion, so that a server which
    // keeps the late peer waiting fails the test and does not hang it.
    let answered = thread::scope(|scope| {
        let mut replies = busy.try_clone().unwrap();
        let reader = scope.spawn(move || {
            let mut sink = vec![0; 1 << 16];
            let mut bytes = 0;
            loop {
                match replies.read(&mut sink).unwrap() {
                    0 => return bytes,
                    n => bytes += n,
                }
            }
        });
        let writer = scope.spawn(|| {
            let chunk = b"list-tube-used\r\n".repeat(4096);
            let mut commands = 0;
            while !stop.load(Ordering::Relaxed) {
                busy.write_all(&chunk).unwrap();
                commands += 4096;
            }
            busy.shutdown(Shutdown::Write).unwrap();
            commands
        });
        thread::sleep(Duration::from_millis(200));
        let answered = late
            .write_all(b"list-tube-used\r\n")
            .and_then(|()| late.read_exact(&mut reply));
        stop.store(true, Ordering::Relaxed);
        let commands: usize = writer.join().unwrap();
        // Every command of the busy peer is answered before its end.
        assert_eq!(reader.join().unwrap(), commands * reply.len());
        answered
    });
    answered.unwrap();
    assert_eq!(&reply, b"USING default\r\n");
    drop(late);
    drop(busy);
    server.signal("-TERM");
    server.expect(0, "", "stopped after 2 connections with 0 errors\n");
}

type Case = (&'static str, fn(&Path));
pub const CASES: [Case; 4] = [
    ("resets", resets),
    ("idle", idle),
    ("holders", holders),
    ("flood", flood),
];

pub fn exercise(exe: &Path) {
    for (name, case) in CASES {
        eprintln!("admission: {name}");
        case(exe);
    }
}
