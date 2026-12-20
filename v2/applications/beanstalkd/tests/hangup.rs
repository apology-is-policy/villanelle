//! Shut down only the sending half while a worker is waiting for a job.
mod half_close;
mod log_server;
mod observer;

use std::{env, fs, path::Path};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: hangup SERVER_OR_LOOPBACK_ADDRESS");
    if let Some(addr) = args[1].to_str().and_then(|v| v.parse().ok()) {
        half_close::exercise(addr);
        return;
    }
    let dir = env::temp_dir().join(format!("vn2_hangup_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    log_server::run(Path::new(&args[1]), &dir, |peer| {
        log_server::expect(peer, b"list-tube-used\r\n", b"USING default\r\n");
        half_close::exercise(peer.peer_addr().unwrap());
    });
    fs::remove_dir_all(dir).unwrap();
}
