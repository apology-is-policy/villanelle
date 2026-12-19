// Feed two logs written by separate upstream processes to Rails.
// Run from v2 so both Rails imports and the native test helper use
// the same paths they use in the ordinary test suite.
#[path = "../../../tests/support/beanstalkd.rs"]
mod beanstalkd;
mod log_server;

use log_server::{expect, run};
use std::{env, fs, net::TcpStream, path::Path};

fn first(p: &mut TcpStream) {
    expect(p, b"put 11 0 45 4\r\na\0\xffb\r\n", b"INSERTED 1\r\n");
    expect(p, b"put 12 3600 60 0\r\n\r\n", b"INSERTED 2\r\n");
    expect(p, b"put 13 0 1 3\r\nend\r\n", b"INSERTED 3\r\n");
}

fn second(p: &mut TcpStream) {
    expect(p, b"reserve-job 3\r\n", b"RESERVED 3 3\r\nend\r\n");
    expect(p, b"bury 3 17\r\n", b"BURIED\r\n");
    expect(p, b"reserve-job 1\r\n", b"RESERVED 1 4\r\na\0\xffb\r\n");
    expect(p, b"bury 1 13\r\n", b"BURIED\r\n");
    expect(p, b"put 900 0 1 2\r\nhi\r\n", b"INSERTED 4\r\n");
    expect(p, b"put 9 0 4 1\r\nx\r\n", b"INSERTED 5\r\n");
    expect(p, b"delete 5\r\n", b"DELETED\r\n");
    expect(p, b"peek-buried\r\n", b"FOUND 3 3\r\nend\r\n");
}

fn restart(p: &mut TcpStream, both: bool) {
    if both {
        expect(p, b"peek-buried\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
        expect(p, b"peek-delayed\r\n", b"FOUND 2 0\r\n\r\n");
        expect(p, b"peek 3\r\n", b"FOUND 3 3\r\nend\r\n");
    } else {
        expect(p, b"peek-buried\r\n", b"NOT_FOUND\r\n");
        expect(p, b"peek-delayed\r\n", b"NOT_FOUND\r\n");
        expect(p, b"peek 3\r\n", b"NOT_FOUND\r\n");
    }
    expect(p, b"peek-ready\r\n", b"FOUND 4 2\r\nhi\r\n");
    expect(p, b"peek 5\r\n", b"NOT_FOUND\r\n");
    expect(p, b"put 11 0 30 1\r\nx\r\n", b"INSERTED 6\r\n");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_replay UPSTREAM");
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_pair_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let both = dir.join("both");
    let later = dir.join("later");
    fs::create_dir(&both).unwrap();
    fs::create_dir(&later).unwrap();
    run(server, &both, first);
    run(server, &both, second);
    let a = fs::read(both.join("binlog.1")).unwrap();
    let b = fs::read(both.join("binlog.2")).unwrap();
    assert_eq!((a.len(), b.len()), (4096, 4096));
    assert!(a[290..].iter().chain(&b[445..]).all(|n| *n == 0));
    fs::write(later.join("binlog.2"), &b).unwrap();
    run(server, &both, |p| restart(p, true));
    run(server, &later, |p| restart(p, false));
    fs::remove_dir_all(dir).unwrap();

    // Use time zero so the stored future deadline remains in the future.
    // The empty version header represents the absent earlier file.
    let pair = format!(
        "//! run pair({a:?}, {b:?}, 0) => done seen {{290, 445, 6, 1, 1, 2, 1, 4, 2, 1, 2, [97, 0, 255, 98]}}"
    );
    let later = format!(
        "//! run pair([7, 0, 0, 0], {b:?}, 0) => done seen {{4, 445, 6, 1, 0, 0, 1, 4, 0, 0, 0, []}}"
    );
    beanstalkd::check_cases(
        "tests/beanstalkd/replay_pair.rails",
        &format!("{pair}\n{later}\n"),
        2,
    );
    println!(
        "Two upstream segments, 290 and 445 bytes used. Both files and second alone agree at both widths."
    );
}
