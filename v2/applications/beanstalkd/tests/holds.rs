//! Explicit reservation by job ID, including claims on a paused tube.
mod log_server;
mod observer;
mod reservations;

use std::{env, fs, path::Path};

fn observe(addr: std::net::SocketAddr) {
    reservations::exercise(addr);
    println!("Six explicit claims during a pause. One disconnect returned job 2.");
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: holds SERVER_OR_LOOPBACK_ADDRESS");
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        observe(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_holds_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        observe(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
