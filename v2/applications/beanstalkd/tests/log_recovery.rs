// Measure what survives a restart. In particular the first burial
// and the first full record are deliberately in a different order.
mod log_pair;
mod log_server;
mod observer;
mod process;

use log_server::{expect, run};
use observer::{Peer, field, value};
use std::{env, fs, net::TcpStream, path::Path};

fn check(p: &mut TcpStream, restarted: bool, current: u64) {
    let first = if restarted { 1 } else { 2 };
    expect(
        p,
        b"peek-buried\r\n",
        format!("FOUND {first} 1\r\n{first}\r\n").as_bytes(),
    );
    expect(p, b"peek-ready\r\n", b"FOUND 3 1\r\n3\r\n");
    expect(p, b"peek 5\r\n", b"NOT_FOUND\r\n");

    let mut observer = Peer::new(p.peer_addr().unwrap());
    observer.exchange(b"peek-delayed\r\n", "NOT_FOUND");
    for id in 1..=2 {
        let job = observer.document(format!("stats-job {id}\r\n").as_bytes());
        assert_eq!(value(&job, "state"), "buried");
        field(&job, "pri", 20 + id);
        field(&job, "buries", if restarted { 2 } else { 1 });
        field(&job, "reserves", 1);
    }
    let job = observer.document(b"stats-job 3\r\n");
    assert_eq!(value(&job, "state"), "ready");
    field(&job, "pri", if restarted { 13 } else { 2 });
    field(&job, "reserves", u64::from(!restarted));
    field(&job, "releases", u64::from(!restarted));
    let kicked = observer.document(b"stats-job 4\r\n");
    assert_eq!(value(&kicked, "state"), "ready");
    field(&kicked, "delay", 3600);
    field(&kicked, "kicks", 1);
    let tube = observer.document(b"stats-tube default\r\n");
    field(&tube, "current-jobs-urgent", 2);
    field(&tube, "current-jobs-ready", 2);
    field(&tube, "current-jobs-buried", 2);
    field(&tube, "total-jobs", if restarted { 0 } else { 5 });
    let stats = observer.document(b"stats\r\n");
    field(&stats, "binlog-oldest-index", 1);
    field(&stats, "binlog-current-index", current);
    field(&stats, "binlog-records-migrated", 0);
    field(
        &stats,
        "binlog-records-written",
        if restarted { 0 } else { 9 },
    );
    observer.quit();
}

fn write(p: &mut TcpStream, current: u64) {
    for id in 1..=5 {
        let delay = if id == 4 { 3600 } else { 0 };
        let request = format!("put {} {delay} 45 1\r\n{id}\r\n", id + 10);
        expect(
            p,
            request.as_bytes(),
            format!("INSERTED {id}\r\n").as_bytes(),
        );
    }
    for id in [2, 1, 3] {
        let reserve = format!("reserve-job {id}\r\n");
        let body = format!("RESERVED {id} 1\r\n{id}\r\n");
        expect(p, reserve.as_bytes(), body.as_bytes());
        if id != 3 {
            expect(
                p,
                format!("bury {id} {}\r\n", id + 20).as_bytes(),
                b"BURIED\r\n",
            );
        }
    }
    expect(p, b"release 3 2 0\r\n", b"RELEASED\r\n");
    expect(p, b"kick-job 4\r\n", b"KICKED\r\n");
    expect(p, b"delete 5\r\n", b"DELETED\r\n");
    check(p, false, current);
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert!(
        matches!(args.len(), 2 | 3),
        "usage: log_recovery UPSTREAM [QUEUE]"
    );
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_replay_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    if let Some(port) = args.get(2) {
        log_pair::compare(server, Path::new(port), &dir);
        fs::remove_dir_all(dir).unwrap();
        return;
    }
    run(server, &dir, |p| write(p, 1));
    run(server, &dir, |p| {
        check(p, true, 2);
        expect(p, b"put 11 0 30 1\r\nx\r\n", b"INSERTED 6\r\n");
    });
    fs::remove_dir_all(dir).unwrap();
    println!("First buried 2 -> 1, buries 1 -> 2, priority 2 -> 13, total jobs 5 -> 0, next ID 6");
}
