// Measure the pinned upstream server. A larger limit on a second
// copy checks that both the record and its payload reached the file.
mod log_server;
use log_server::{expect, limited, run};
use std::{env, fs, path::Path};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_limit UPSTREAM");
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_log_limit_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for size in 13..=17 {
        let first = dir.join(size.to_string());
        let copy = dir.join(format!("copy-{size}"));
        fs::create_dir(&first).unwrap();
        fs::create_dir(&copy).unwrap();
        let data = "x".repeat(size);
        let cmd = format!("put 11 0 45 {size}\r\n{data}\r\n");
        let accepted = if size <= 16 {
            "INSERTED 1"
        } else {
            "JOB_TOO_BIG"
        };
        limited(server, &first, 16, |p| {
            expect(p, cmd.as_bytes(), format!("{accepted}\r\n").as_bytes());
        });
        fs::copy(first.join("binlog.1"), copy.join("binlog.1")).unwrap();
        let found = format!("FOUND 1 {size}\r\n{data}\r\n");
        let missing = "NOT_FOUND\r\n";
        let small = if size <= 14 { &found } else { missing };
        let large = if size <= 16 { &found } else { missing };
        limited(server, &first, 16, |p| {
            expect(p, b"peek 1\r\n", small.as_bytes())
        });
        run(server, &copy, |p| {
            expect(p, b"peek 1\r\n", large.as_bytes())
        });
        println!(
            "{size} | {accepted} | {} | {}",
            small.lines().next().unwrap(),
            large.lines().next().unwrap()
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
