//! Observe tube references and the two independent listing orders over TCP.
mod log_server;
mod observer;

use observer::{Peer, field, value};
use std::net::SocketAddr;
use std::{env, fs, path::Path};

fn list(p: &mut Peer, watched: bool, names: &str) {
    let cmd = if watched {
        "list-tubes-watched"
    } else {
        "list-tubes"
    };
    let mut expected = String::from("---\n");
    for name in names.split_whitespace() {
        expected.push_str(&format!("- {name}\n"));
    }
    assert_eq!(
        p.document(format!("{cmd}\r\n").as_bytes()),
        expected,
        "{cmd}"
    );
}

fn counts(p: &mut Peer, name: &str, users: u64, watches: u64) -> String {
    let report = p.document(format!("stats-tube {name}\r\n").as_bytes());
    assert_eq!(value(&report, "name"), format!("\"{name}\""));
    field(&report, "current-using", users);
    field(&report, "current-watching", watches);
    report
}

// A paused tube disappears with its last use and watch. The
// permanent default remains in the server list after ignore.
fn selected(p: &mut Peer) {
    p.exchange(b"use red\r\n", "USING red");
    p.exchange(b"watch red\r\n", "WATCHING 2");
    p.exchange(b"ignore default\r\n", "WATCHING 1");
    p.exchange(b"list-tube-used\r\n", "USING red");
    list(p, false, "default red");
    list(p, true, "red");
    p.exchange(b"stats-tube RED\r\n", "NOT_FOUND");
    p.exchange(b"pause-tube red 900\r\n", "PAUSED");
    let r = counts(p, "red", 1, 1);
    field(&r, "cmd-pause-tube", 1);
    field(&r, "pause", 900);
    field(&p.document(b"stats\r\n"), "current-tubes", 2);
    p.exchange(b"use default\r\n", "USING default");
    counts(p, "red", 0, 1);
    p.exchange(b"watch default\r\n", "WATCHING 2");
    p.exchange(b"ignore red\r\n", "WATCHING 1");
    p.exchange(b"stats-tube red\r\n", "NOT_FOUND");
    field(&p.document(b"stats\r\n"), "current-tubes", 1);
    println!("The server lists default red. The client watches red. Removing red leaves default.");
}

// Grow past the port's lookup threshold. Remove a middle,
// first nondefault and last entry, then add a previously
// removed name. Both visible orders follow swap removal.
fn cross(p: &mut Peer) {
    let mut names = vec![String::from("default")];
    for n in 1..=160 {
        let name = format!("t{n:03}");
        p.exchange(
            format!("watch {name}\r\n").as_bytes(),
            &format!("WATCHING {}", n + 1),
        );
        names.push(name);
        if n >= 158 {
            list(p, false, &names.join(" "));
            list(p, true, &names.join(" "));
            field(&p.document(b"stats\r\n"), "current-tubes", n + 1);
        }
    }
    for i in [77, 1, 158, 15, 2] {
        let name = names.swap_remove(i);
        p.exchange(
            format!("ignore {name}\r\n").as_bytes(),
            &format!("WATCHING {}", names.len()),
        );
        p.exchange(format!("stats-tube {name}\r\n").as_bytes(), "NOT_FOUND");
        list(p, true, &names.join(" "));
        list(p, false, &names.join(" "));
    }
    for name in ["t077", "T077", "t001"] {
        names.push(name.to_owned());
        p.exchange(
            format!("watch {name}\r\n").as_bytes(),
            &format!("WATCHING {}", names.len()),
        );
        counts(p, name, 0, 1);
    }
    p.exchange(b"watch t077\r\n", "WATCHING 159");
    p.exchange(b"pause-tube t077 123\r\n", "PAUSED");
    field(&counts(p, "t077", 0, 1), "pause", 123);
    field(&counts(p, "T077", 0, 1), "pause", 0);
    list(p, false, &names.join(" "));
    list(p, true, &names.join(" "));
    field(&p.document(b"stats\r\n"), "current-tubes", 159);
    println!("Lists agree at 159, 160 and 161 tubes and after five removals and three additions.");
}

fn observe(addr: SocketAddr) {
    assert!(addr.ip().is_loopback());
    let mut p = Peer::new(addr);
    let mut x = Peer::new(addr);
    selected(&mut x);
    list(&mut p, false, "default");
    x.exchange(b"ignore default\r\n", "NOT_IGNORED");
    for _ in 0..2 {
        x.exchange(b"use alpha\r\n", "USING alpha");
        counts(&mut p, "alpha", 1, 0);
    }
    x.exchange(b"watch beta\r\n", "WATCHING 2");
    x.exchange(b"watch gamma\r\n", "WATCHING 3");
    x.exchange(b"watch delta\r\n", "WATCHING 4");
    x.exchange(b"watch delta\r\n", "WATCHING 4");
    counts(&mut p, "delta", 0, 1);
    list(&mut p, false, "default alpha beta gamma delta");
    list(&mut x, true, "default beta gamma delta");
    x.exchange(b"ignore beta\r\n", "WATCHING 3");
    list(&mut p, false, "default alpha delta gamma");
    list(&mut x, true, "default delta gamma");

    // Create zeta before dropping alpha. The new name fills the gap.
    x.exchange(b"use zeta\r\n", "USING zeta");
    list(&mut p, false, "default zeta delta gamma");
    p.exchange(b"stats-tube alpha\r\n", "NOT_FOUND");
    p.exchange(b"pause-tube gamma 600\r\n", "PAUSED");
    x.exchange(b"ignore gamma\r\n", "WATCHING 2");
    p.exchange(b"stats-tube gamma\r\n", "NOT_FOUND");
    x.exchange(b"ignore default\r\n", "WATCHING 1");
    x.exchange(b"ignore delta\r\n", "NOT_IGNORED");
    x.exchange(b"use default\r\n", "USING default");
    list(&mut p, false, "default delta");
    list(&mut x, true, "delta");
    x.exchange(b"watch default\r\n", "WATCHING 2");
    x.exchange(b"ignore delta\r\n", "WATCHING 1");
    list(&mut p, false, "default");

    // A job keeps a tube alive without a user or watcher.
    x.exchange(b"use kept\r\n", "USING kept");
    x.exchange(b"put 1 300 120 1\r\nx\r\n", "INSERTED 1");
    x.exchange(b"use default\r\n", "USING default");
    field(&counts(&mut p, "kept", 0, 0), "current-jobs-delayed", 1);
    p.exchange(b"kick-job 1\r\n", "KICKED");
    field(&counts(&mut p, "kept", 0, 0), "current-jobs-ready", 1);
    x.exchange(b"reserve-job 1\r\n", "RESERVED 1 1");
    assert_eq!(x.line(), "x");
    field(&counts(&mut p, "kept", 0, 0), "current-jobs-reserved", 1);
    p.exchange(b"delete 1\r\n", "NOT_FOUND");
    x.exchange(b"bury 1 4\r\n", "BURIED");
    field(&counts(&mut p, "kept", 0, 0), "current-jobs-buried", 1);
    p.exchange(b"delete 1\r\n", "DELETED");
    p.exchange(b"stats-tube kept\r\n", "NOT_FOUND");
    list(&mut p, false, "default");

    // Close removes watch zero repeatedly, then the tube used for puts.
    x.exchange(b"use own\r\n", "USING own");
    x.exchange(b"watch one\r\n", "WATCHING 2");
    x.exchange(b"ignore default\r\n", "WATCHING 1");
    x.exchange(b"watch two\r\n", "WATCHING 2");
    x.exchange(b"watch three\r\n", "WATCHING 3");
    for (i, name) in ["A", "B", "C", "D"].into_iter().enumerate() {
        p.exchange(
            format!("watch {name}\r\n").as_bytes(),
            &format!("WATCHING {}", i + 2),
        );
    }
    list(&mut p, false, "default own one two three A B C D");
    list(&mut x, true, "one two three");
    x.quit();
    list(&mut p, false, "default A D B C");
    list(&mut p, true, "default A B C D");
    p.quit();
    let mut y = Peer::new(addr);
    list(&mut y, false, "default");
    cross(&mut y);
    y.quit();
    println!("The server lists default A D B C. The survivor watches default A B C D.");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        2,
        "usage: tube_lifetime SERVER_OR_LOOPBACK_ADDRESS"
    );
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_tube_lifetime_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        observe(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
