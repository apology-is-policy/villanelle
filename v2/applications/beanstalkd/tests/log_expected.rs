//! What a client should see after the server reads one job's history.
use crate::{
    log_server::expect,
    observer::{Peer, field, value},
};
use std::net::TcpStream;

pub fn check(
    p: &mut TcpStream,
    action: u8,
    mode: u8,
    limit: u64,
    file: u64,
    writer: u64,
    first_written: bool,
) {
    // When the job was removed before the second write, the edit
    // wrote nothing. The first entry is still in force.
    let (action, mode) = if action == 6 { (0, 1) } else { (action, mode) };
    let mut peer = Peer::new(p.peer_addr().unwrap());
    let stats = peer.document(b"stats\r\n");
    let empty = !first_written || mode == 2;
    let buried = !empty && action == 7;
    field(
        &stats,
        "binlog-oldest-index",
        if empty { writer } else { file },
    );
    field(&stats, "binlog-current-index", writer);
    field(&stats, "binlog-max-size", limit);
    field(&stats, "binlog-records-written", 0);
    field(&stats, "binlog-records-migrated", 0);
    field(&stats, "current-tubes", if empty { 1 } else { 2 });
    field(&stats, "current-jobs-ready", u64::from(!empty && !buried));
    field(&stats, "current-jobs-buried", u64::from(buried));
    field(&stats, "current-jobs-delayed", 0);
    field(&stats, "current-jobs-reserved", 0);
    if empty {
        peer.exchange(b"stats-job 2\r\n", "NOT_FOUND");
        peer.exchange(b"peek 2\r\n", "NOT_FOUND");
    } else {
        let job = peer.document(b"stats-job 2\r\n");
        assert_eq!(value(&job, "tube"), "\"blue\"");
        assert_eq!(
            value(&job, "state"),
            if buried { "buried" } else { "ready" }
        );
        field(&job, "id", 2);
        field(&job, "file", file);
        field(
            &job,
            "pri",
            match action {
                4 => 72,
                7 | 8 => 88,
                _ => 15,
            },
        );
        field(&job, "delay", if action == 4 { 4 } else { 5 });
        field(&job, "ttr", 3);
        field(&job, "time-left", 0);
        field(&job, "reserves", u64::from(action >= 2));
        field(&job, "timeouts", u64::from(action == 5));
        field(&job, "releases", u64::from(action == 4));
        field(
            &job,
            "buries",
            if buried { 2 } else { u64::from(action == 8) },
        );
        field(&job, "kicks", u64::from(matches!(action, 1 | 8)));
        expect(p, b"peek 2\r\n", b"FOUND 2 2\r\n\0\xff\r\n");
    }
    peer.quit();
    let answer = if first_written {
        b"INSERTED 3\r\n"
    } else {
        b"INSERTED 1\r\n"
    };
    expect(p, b"put 4 0 1 1\r\nx\r\n", answer);
}
