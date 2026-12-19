// Compare every prefix of a short burial in an already allocated file.
// Only the port reads these interrupted files.
#[path = "../../../tests/support/beanstalkd.rs"]
mod beanstalkd;
use std::{env, fmt::Write, fs, path::Path, process::Command};

fn stop(exe: &Path, root: &Path, cut: i32) -> Vec<u8> {
    let dir = root.join(cut.to_string());
    fs::create_dir(&dir).unwrap();
    let result = Command::new(exe)
        .arg(&dir)
        .arg(cut.to_string())
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(if cut < 0 { 0 } else { 17 }),
        "cut {cut}"
    );
    assert!(result.stdout.is_empty() && result.stderr.is_empty());
    let bytes = fs::read(dir.join("binlog.1")).unwrap();
    assert_eq!(bytes.len(), 4096);
    bytes
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_interrupt WRITER");
    let writer = Path::new(&args[1]);
    let root = env::temp_dir().join(format!("vn2_cut_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let full = stop(writer, &root, -1);
    assert_eq!(full[101 + 4], 1);
    assert_eq!(full[101 + 12], 91);
    assert_eq!(full[101 + 36], 6);
    assert_eq!(full[101 + 80], 3);
    assert!(full[185..].iter().all(|&b| b == 0));

    let mut cases = String::new();
    for cut in 0..=84 {
        let bytes = stop(writer, &root, cut);
        let end = 101 + cut as usize;
        assert_eq!(&bytes[..end], &full[..end]);
        assert!(bytes[end..].iter().all(|&b| b == 0));
        let result = match cut {
            0..=4 => "read {101, 1, 2, 11, [97, 0, 255, 98]}",
            5..=36 => "invalid {101}",
            37..=80 => "read {185, 0, 2, 0, []}",
            _ => "read {185, 1, 2, 91, [97, 0, 255, 98]}",
        };
        writeln!(
            cases,
            "//! run play({:?}, 65535) => done {result}",
            &bytes[..185]
        )
        .unwrap();
    }
    fs::remove_dir_all(root).unwrap();
    beanstalkd::check_cases("tests/beanstalkd/replay_segment.rails", &cases, 85);
    println!("85 prefixes. Original 5, invalid 32, deleted 44, updated 4.");
}
