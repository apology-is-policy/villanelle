// Use the original writers for both versions. Give only the compiled
// reader the copies with a short header, broken trailer or bad version.
mod log_server;

use log_server::{expect, run};
use std::{env, fs, path::Path, process::Command};

fn from_server(server: &Path, dir: &Path, version: u32, used: usize) -> Vec<u8> {
    fs::create_dir(dir).unwrap();
    run(server, dir, |p| {
        expect(p, b"put 13 0 42 4\r\na\0\xffb\r\n", b"INSERTED 1\r\n");
        expect(p, b"peek 1\r\n", b"FOUND 1 4\r\na\0\xffb\r\n");
    });
    let bytes = fs::read(dir.join("binlog.1")).unwrap();
    assert_eq!(bytes.len(), 4096);
    assert_eq!(bytes[..4], version.to_le_bytes());
    assert_eq!(&bytes[used - 6..used], b"a\0\xffb\r\n");
    assert!(bytes[used..].iter().all(|&b| b == 0));
    bytes
}

fn main() {
    let a: Vec<_> = env::args_os().collect();
    assert!(a.len() >= 4, "usage: log_read V1.4.6 UPSTREAM READER...");
    let root = env::temp_dir().join(format!("vn2_read_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let old = from_server(Path::new(&a[1]), &root.join("old"), 5, 102);
    let new = from_server(Path::new(&a[2]), &root.join("new"), 7, 101);
    let mut broken = new[..101].to_vec();
    broken[100] = 0;
    let mut extra = new[..101].to_vec();
    extra.push(8);
    let cases = [
        (1, old.as_slice()),
        (3, &new),
        (4, &old[..3]),
        (5, &old[..101]),
        (6, &broken),
        (7, &[6, 0, 0, 0]),
        (8, &extra),
    ];
    let dir = root.join("reader");
    fs::create_dir(&dir).unwrap();
    for (n, data) in cases {
        fs::write(dir.join(format!("binlog.{n}")), data).unwrap();
    }
    for reader in &a[3..] {
        let result = Command::new(reader).arg(&dir).output().unwrap();
        assert!(
            result.status.success(),
            "{:?} {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            result.stdout,
            b"12 reads. Files 1 and 3 supplied the same four body bytes.\n"
        );
        assert!(result.stderr.is_empty());
        for (n, data) in cases {
            assert_eq!(fs::read(dir.join(format!("binlog.{n}"))).unwrap(), data);
        }
        assert!(!dir.join("binlog.2").try_exists().unwrap());
        println!("Twelve reads agreed. All seven files unchanged.");
    }
    fs::remove_dir_all(root).unwrap();
}
