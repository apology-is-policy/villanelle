// Start 1.4.6, then a newer writer, then recover both files.
// The programs under test receive exactly the bytes from the writers.
#[path = "../../../tests/support/beanstalkd.rs"]
mod beanstalkd;
mod log_server;
mod log_source;
mod observer;

use log_server::{expect, run};
use std::{env, fs, path::Path};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: log_mixed V1.4.6 UPSTREAM");
    let server = Path::new(&args[2]);
    let dir = env::temp_dir().join(format!("vn2_mixed_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    run(Path::new(&args[1]), &dir, log_source::write);
    let old = fs::read(dir.join("binlog.1")).unwrap();
    log_source::check(&old);
    run(server, &dir, |p| {
        log_source::restart(p);
        expect(p, b"reserve-job 3\r\n", b"RESERVED 3 3\r\nend\r\n");
        expect(p, b"bury 3 19\r\n", b"BURIED\r\n");
    });
    let new = fs::read(dir.join("binlog.2")).unwrap();
    assert_eq!(new[..4], 7u32.to_le_bytes());
    assert_eq!(new.len(), 4096);
    assert_eq!(new[100..104], [0; 4]);
    assert_eq!(new[104..112], 3u64.to_le_bytes());
    assert!(new[184..].iter().all(|n| *n == 0));
    run(server, &dir, |p| {
        expect(p, b"peek-buried\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
        expect(p, b"peek-delayed\r\n", b"FOUND 2 0\r\n\r\n");
        expect(p, b"peek-ready\r\n", b"FOUND 5 3\r\nend\r\n");
        expect(p, b"peek 4\r\n", b"NOT_FOUND\r\n");
        let mut peer = observer::Peer::new(p.peer_addr().unwrap());
        for (id, priority) in [(1, 17), (3, 19)] {
            let job = peer.document(format!("stats-job {id}\r\n").as_bytes());
            assert_eq!(observer::value(&job, "state"), "buried");
            observer::field(&job, "pri", priority);
            observer::field(&job, "buries", 2);
        }
        peer.quit();
        expect(p, b"put 13 0 10 3\r\nend\r\n", b"INSERTED 6\r\n");
    });
    fs::remove_dir_all(dir).unwrap();
    let first = format!(
        "//! run pair({old:?}, [7, 0, 0, 0], 0) => done seen {{558, 4, 5, 1, 1, 1, 1, 3, 2, 1, 2, [97, 0, 255, 98]}}"
    );
    let both = format!(
        "//! run pair({old:?}, {new:?}, 0) => done seen {{558, 184, 6, 1, 1, 2, 1, 5, 2, 1, 2, [97, 0, 255, 98]}}"
    );
    beanstalkd::check_cases(
        "tests/beanstalkd/replay_pair.rails",
        &format!("{first}\n{both}\n"),
        2,
    );
    println!(
        "Version 5 then 7, 558 and 184 bytes used. Ready 3 then 5, delayed 2, first buried 1, next ID 5 then 6."
    );
}
