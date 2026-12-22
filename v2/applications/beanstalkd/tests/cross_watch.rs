//! Keep one worker on 157 lines while the tube directory grows and shrinks.
mod observer;
mod watch_pair;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use watch_pair::pending;

fn names(p: &mut Peer, expected: &[String]) {
    let list = p.document(b"list-tubes\r\n");
    let mut lines = list.lines();
    assert_eq!(lines.next(), Some("---"));
    for name in expected {
        assert_eq!(
            lines.next().unwrap().strip_prefix("- "),
            Some(name.as_str())
        );
    }
    assert_eq!(lines.next(), None);
    field(
        &p.document(b"stats\r\n"),
        "current-tubes",
        expected.len() as u64,
    );
}

fn check_waiters(p: &mut Peer, n: u64) {
    for name in (1..=155)
        .map(|k| format!("t{k}"))
        .chain(["red".to_string(), "blue".to_string()])
    {
        let reply = p.document(format!("stats-tube {name}\r\n").as_bytes());
        assert_eq!(value(&reply, "name"), format!("\"{name}\""));
        field(&reply, "current-watching", 1);
        field(&reply, "current-waiting", n);
    }
    field(&p.document(b"stats-tube default\r\n"), "current-waiting", 0);
    field(&p.document(b"stats\r\n"), "current-waiting", n);
}

fn main() {
    let addr: SocketAddr = std::env::args()
        .nth(1)
        .expect("loopback address")
        .parse()
        .unwrap();
    assert!(addr.ip().is_loopback());
    let mut producer = Peer::new(addr);
    let mut worker = Peer::new(addr);
    let p = &mut producer;
    let w = &mut worker;
    p.exchange(b"watch gap\r\n", "WATCHING 2");
    w.exchange(b"watch red\r\n", "WATCHING 2");
    w.exchange(b"ignore default\r\n", "WATCHING 1");
    let mut order = vec!["default".to_owned(), "gap".to_owned(), "red".to_owned()];
    for k in 1..=155 {
        w.exchange(
            format!("watch t{k}\r\n").as_bytes(),
            &format!("WATCHING {}", k + 1),
        );
        order.push(format!("t{k}"));
    }
    w.exchange(b"watch blue\r\n", "WATCHING 157");
    order.push("blue".to_string());
    names(p, &order);
    pending(p, w, 0);
    check_waiters(p, 1);

    // Cross the threshold with a waiting worker. The two temporary
    // names leave in reverse order.
    for k in [156, 157] {
        p.exchange(
            format!("watch t{k}\r\n").as_bytes(),
            &format!("WATCHING {}", k - 153),
        );
        order.push(format!("t{k}"));
        names(p, &order);
    }
    for k in [157, 156] {
        p.exchange(
            format!("ignore t{k}\r\n").as_bytes(),
            &format!("WATCHING {}", k - 154),
        );
        order.pop();
        names(p, &order);
    }
    check_waiters(p, 1);
    // Removing gap moves blue while it has a delayed job. The worker
    // must receive the job even though its tube's position changed.
    p.exchange(b"use blue\r\n", "USING blue");
    p.exchange(b"put 4 2 120 1\r\nx\r\n", "INSERTED 1");
    p.exchange(b"ignore gap\r\n", "WATCHING 1");
    assert_eq!(order.swap_remove(1), "gap");
    assert_eq!(order[1], "blue");

    println!("Waiting on blue after it moved to the second listing position");
    assert_eq!(w.line(), "RESERVED 1 1");
    assert_eq!(w.line(), "x");
    names(p, &order);
    check_waiters(p, 0);
    w.exchange(b"delete 1\r\n", "DELETED");

    p.exchange(b"use default\r\n", "USING default");
    w.exchange(b"ignore blue\r\n", "WATCHING 156");
    p.exchange(b"stats-tube blue\r\n", "NOT_FOUND");
    w.exchange(b"watch blue\r\n", "WATCHING 157");
    for k in 1..=155 {
        w.exchange(
            format!("ignore t{k}\r\n").as_bytes(),
            &format!("WATCHING {}", 157 - k),
        );
    }
    field(&p.document(b"stats\r\n"), "current-tubes", 3);
    w.exchange(b"ignore red\r\n", "WATCHING 1");
    field(&p.document(b"stats\r\n"), "current-tubes", 2);
    w.exchange(b"watch red\r\n", "WATCHING 2");
    pending(p, w, 0);
    p.exchange(b"use red\r\n", "USING red");
    p.exchange(b"put 2 1 120 1\r\ny\r\n", "INSERTED 2");
    println!("Waiting on red after removing and adding it again");
    assert_eq!(w.line(), "RESERVED 2 1");
    assert_eq!(w.line(), "y");
    w.exchange(b"delete 2\r\n", "DELETED");
    field(&p.document(b"stats\r\n"), "current-waiting", 0);
    worker.quit();
    producer.quit();
}
