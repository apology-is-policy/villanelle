// Measure the file that the historical writer actually leaves behind.
// Only the two upstream servers run here.
mod log_server;
mod observer;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, fs, net::TcpStream, path::Path};

fn write(p: &mut TcpStream) {
    expect(p, b"put 11 0 45 4\r\na\0\xffb\r\n", b"INSERTED 1\r\n");
    expect(p, b"put 12 3600 60 0\r\n\r\n", b"INSERTED 2\r\n");
    expect(p, b"put 13 0 10 3\r\nend\r\n", b"INSERTED 3\r\n");
    expect(p, b"reserve\r\n", b"RESERVED 1 4\r\na\0\xffb\r\n");
    expect(p, b"bury 1 17\r\n", b"BURIED\r\n");
    expect(p, b"put 10 0 10 1\r\nx\r\n", b"INSERTED 4\r\n");
    expect(p, b"delete 4\r\n", b"DELETED\r\n");
}

fn word(bytes: &[u8], start: usize) -> u64 {
    u64::from_le_bytes(bytes[start..start + 8].try_into().unwrap())
}

fn check(data: &[u8]) {
    assert_eq!(data[..4], 5u32.to_le_bytes());
    // Each expected start follows the previous body, if present.
    for (start, id, state, body) in [
        (4, 1, 1, Some(&b"a\0\xffb\r\n"[..])),
        (102, 2, 4, Some(b"\r\n")),
        (196, 3, 1, Some(b"end\r\n")),
        (293, 1, 3, None),
        (378, 4, 1, Some(b"x\r\n")),
        (473, 4, 0, None),
    ] {
        let n = word(data, start);
        assert_eq!(n, if body.is_some() { 7 } else { 0 });
        let pos = start + 8 + n as usize;
        assert_eq!(word(data, pos), id);
        assert_eq!(data[pos + 76], state);
        if let Some(body) = body {
            assert_eq!(&data[start + 8..pos], b"default");
            assert_eq!(data[pos + 32..pos + 36], (body.len() as i32).to_le_bytes());
            assert_eq!(&data[pos + 77..pos + 77 + body.len()], body);
        }
    }
    let delayed = 102 + 8 + 7;
    assert_eq!(word(data, delayed + 16), 3_600_000_000);
    assert_eq!(word(data, delayed + 24), 60_000_000);
    let created = word(data, delayed + 40);
    assert!(created > 0);
    assert!(word(data, delayed + 48) >= created + 3_600_000_000);
    // The third put starts after the second INSERTED reply.
    let third = word(data, 196 + 8 + 7 + 40);
    assert!(word(data, delayed + 48) <= third + 3_600_000_000);
    assert!(data[558..].iter().all(|n| *n == 0));
}

fn restart(p: &mut TcpStream) {
    expect(p, b"peek-buried\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
    expect(p, b"peek-delayed\r\n", b"FOUND 2 0\r\n\r\n");
    expect(p, b"peek-ready\r\n", b"FOUND 3 3\r\nend\r\n");
    let mut observer = Peer::new(p.peer_addr().unwrap());
    observer.exchange(b"peek 4\r\n", "NOT_FOUND");
    let first = observer.document(b"stats-job 1\r\n");
    assert_eq!(value(&first, "state"), "buried");
    field(&first, "pri", 17);
    field(&first, "buries", 2);
    field(&first, "reserves", 1);
    let delayed = observer.document(b"stats-job 2\r\n");
    field(&delayed, "delay", 3600);
    field(&delayed, "ttr", 60);
    observer.quit();
    expect(p, b"put 13 0 10 3\r\nend\r\n", b"INSERTED 5\r\n");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: log_legacy V1.4.6 UPSTREAM");
    let dir = env::temp_dir().join(format!("vn2_legacy_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    run(Path::new(&args[1]), &dir, write);
    let old = fs::read(dir.join("binlog.1")).unwrap();
    check(&old);
    run(Path::new(&args[2]), &dir, restart);
    fs::remove_dir_all(dir).unwrap();
    println!(
        "Version 5: 558 bytes used, 4 full records, 2 updates. Buried 1, delayed 2, ready 3, next ID 5."
    );
}
