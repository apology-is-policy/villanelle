//! Distinguish dispatch after each enqueue from dispatch after a whole batch.
mod log_server;
mod observer;
mod offer_order;

use std::{env, fs, path::Path};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        2,
        "usage: wake_order SERVER_OR_LOOPBACK_ADDRESS"
    );
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        offer_order::exercise(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_wake_order_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        offer_order::exercise(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
