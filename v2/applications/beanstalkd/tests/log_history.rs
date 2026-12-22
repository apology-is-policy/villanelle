//! Let the pinned server read a live job's second entry.
mod log_expected;
mod log_server;
mod observer;

use log_expected::check;
use log_server::{configured, run};
use std::{env, ffi::OsString, fs, path::Path, process::Command};

fn write(writer: &OsString, path: &Path, action: u8, mode: u8) -> [Vec<u8>; 2] {
    fs::create_dir(path).unwrap();
    let out = Command::new(writer)
        .arg(path)
        .args([action.to_string(), mode.to_string()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{writer:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    assert_eq!(fs::read_dir(path).unwrap().count(), 3);
    let pair = [8, 11].map(|i| fs::read(path.join(format!("binlog.{i}"))).unwrap());
    assert_eq!(pair[0].len(), 96);
    assert_eq!(
        pair[1].len(),
        if action == 6 {
            4
        } else if mode == 0 {
            96
        } else {
            88
        }
    );
    // The pinned reader keeps the first tube even across a
    // second full entry. Compare the length and name here too.
    if mode == 0 && action != 6 {
        assert_eq!(&pair[1][4..12], &pair[0][4..12]);
    }
    pair
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    let [_, server, root, writers @ ..] = &args[..] else {
        panic!("SERVER WORK WRITERS...")
    };
    assert_eq!(writers.len(), 6);
    let server = Path::new(server);
    let root = Path::new(root);
    for action in 0..=8 {
        for mode in 0..=2 {
            let path = root.join(format!("history-{action}-{mode}"));
            let pair = write(&writers[0], &path, action, mode);
            for (i, writer) in writers.iter().enumerate().skip(1) {
                let fresh = path.with_extension(i.to_string());
                assert_eq!(write(writer, &fresh, action, mode), pair);
            }
            let body = if mode == 0 && action != 6 { 11 } else { 8 };
            // All the saved deadlines are in the first six seconds of 1970.
            configured(server, &path, 65535, 601, |p| {
                check(p, action, mode, 601, body, 12, true)
            });
            run(server, &path.with_extension("1"), |p| {
                check(p, action, mode, 4096, body, 12, true)
            });
        }
    }
    println!("162 pairs from six builds, 54 upstream restarts, 54 first puts");
}
