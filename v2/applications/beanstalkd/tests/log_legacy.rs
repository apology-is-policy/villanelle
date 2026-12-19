// Measure the file that the historical writer actually leaves behind.
// Only the two upstream servers run here.
mod log_server;
mod log_source;
mod observer;

use log_server::run;
use log_source::{check, restart, write};
use std::{env, fs, path::Path};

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
