//! Run the original server on the files a booking actually chose.
mod log_expected;
mod log_server;
mod observer;

use log_expected::check;
use log_server::{configured, run};
use std::{env, ffi::OsString, fs, path::Path, process::Command};

fn write(writer: &OsString, path: &Path, action: u8, mode: u8, limit: u32) -> Vec<Vec<u8>> {
    fs::create_dir(path).unwrap();
    let out = Command::new(writer)
        .arg(path)
        .args([action.to_string(), mode.to_string(), limit.to_string()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{writer:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let mut files = vec![fs::read(path.join("binlog.8")).unwrap()];
    if path.join("binlog.9").try_exists().unwrap() {
        files.push(fs::read(path.join("binlog.9")).unwrap());
    }
    assert_eq!(fs::read_dir(path).unwrap().count(), files.len() + 1);
    files
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    let [_, server, root, writers @ ..] = &args[..] else {
        panic!("SERVER WORK WRITERS...")
    };
    assert_eq!(writers.len(), 6);
    let server = Path::new(server);
    let root = Path::new(root);
    let mut trials = 0;
    for limit in [180, 263, 264, 271, 272] {
        for action in 0..=8 {
            for mode in 0..=4 {
                let path = root.join(format!("history-{limit}-{action}-{mode}"));
                let files = write(&writers[0], &path, action, mode, limit);
                for (i, writer) in writers.iter().enumerate().skip(1) {
                    let fresh = path.with_extension(i.to_string());
                    assert_eq!(write(writer, &fresh, action, mode, limit), files);
                }
                let migrated = action != 6 && matches!(mode, 0 | 3) && limit < 272;
                let transferred = action != 6 && matches!(mode, 1 | 4) && limit < 264;
                let next = if migrated || transferred { 10 } else { 9 };
                let body = if migrated { 9 } else { 8 };
                assert_eq!(files.len() as u64, next - 8);
                // The first put on restart needs more than 180 bytes
                // for the seven-byte default name, body and deletion.
                let last = mode.min(2);
                configured(server, &path, 65535, 601, |p| {
                    check(p, action, last, 601, body, next)
                });
                run(server, &path.with_extension("1"), |p| {
                    check(p, action, last, 4096, body, next)
                });
                trials += 1;
            }
        }
    }
    assert_eq!(trials, 225);
    println!("1350 histories from six builds, 450 upstream restarts, 450 first puts");
}
