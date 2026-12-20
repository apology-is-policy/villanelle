//! Stop reading a reservation until the job expires and another client deletes it.
use super::observer::{Peer, field, value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const SIZE: usize = 8 * 1024 * 1024;
const LIMIT: Duration = Duration::from_secs(8);

fn receive(stream: &mut TcpStream, expected: &[u8]) {
    let mut buffer = [0; 8192];
    for (n, want) in expected.chunks(buffer.len()).enumerate() {
        stream.read_exact(&mut buffer[..want.len()]).unwrap();
        if let Some(i) = want.iter().zip(buffer.iter()).position(|(a, b)| a != b) {
            panic!("different byte at {}", n * buffer.len() + i);
        }
    }
}

pub fn exercise(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    field(&p.document(b"stats\r\n"), "max-job-size", SIZE as u64);
    let mut reader = TcpStream::connect_timeout(&addr, LIMIT).unwrap();
    reader.set_read_timeout(Some(LIMIT)).unwrap();
    reader.set_write_timeout(Some(LIMIT)).unwrap();

    let data: Vec<_> = (0..SIZE)
        .map(|i| (i ^ (i >> 8) ^ (i >> 16)) as u8)
        .collect();
    p.send(format!("put 3 0 1 {SIZE}\r\n").as_bytes());
    p.send(&data);
    p.exchange(b"\r\n", "INSERTED 1");
    reader.write_all(b"reserve-job 1\r\n").unwrap();
    receive(&mut reader, format!("RESERVED 1 {SIZE}\r\n").as_bytes());
    receive(&mut reader, &data[..17]);

    let first = p.document(b"stats-job 1\r\n");
    assert_eq!(value(&first, "state"), "reserved");
    field(&first, "timeouts", 0);
    let start = Instant::now();
    loop {
        let job = p.document(b"stats-job 1\r\n");
        if value(&job, "state") == "ready" {
            field(&job, "timeouts", 1);
            field(&job, "reserves", 1);
            break;
        }
        assert_eq!(value(&job, "state"), "reserved");
        assert!(start.elapsed() < LIMIT, "job 1 did not expire");
        std::thread::sleep(Duration::from_millis(10));
    }
    p.exchange(b"delete 1\r\n", "DELETED");
    p.exchange(b"put 4 0 3 3\r\nnew\r\n", "INSERTED 2");
    p.exchange(b"peek 1\r\n", "NOT_FOUND");
    receive(&mut reader, &data[17..]);
    receive(&mut reader, b"\r\n");
    reader.write_all(b"touch 1\r\npeek 2\r\nquit\r\n").unwrap();
    receive(&mut reader, b"NOT_FOUND\r\nFOUND 2 3\r\nnew\r\n");
    assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    let end = p.document(b"stats\r\n");
    field(&end, "job-timeouts", 1);
    field(&end, "current-jobs-reserved", 0);
    field(&end, "current-jobs-ready", 1);
    p.quit();
}
