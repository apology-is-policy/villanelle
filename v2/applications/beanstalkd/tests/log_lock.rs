// Exercise the directory host and the pinned server as competing writers.
mod log_server;

use log_server::{expect, run};
use std::{
    env,
    ffi::{CString, c_char, c_int},
    fs, io,
    net::TcpListener,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn queue_directory_open(path: *const c_char) -> c_int;
    fn queue_directory_close() -> c_int;
}

fn rejected(server: &Path, dir: &Path) {
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut child = Command::new(server)
        .args(["-l", "127.0.0.1", "-p", &addr.port().to_string(), "-b"])
        .arg(dir)
        .args(["-s", "4096"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(5) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("second writer did not refuse startup");
        }
        thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(10));
    assert!(String::from_utf8_lossy(&out.stderr).contains("failed to lock wal dir"));
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    assert!(dir.join("lock").is_file());
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 2, "usage: log_lock UPSTREAM");
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_lock_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let name = CString::new(dir.as_os_str().as_bytes()).unwrap();
    // The string outlives each call. Only this thread calls the directory host.
    let open = || unsafe { queue_directory_open(name.as_ptr()) };
    let close = || unsafe { queue_directory_close() };
    assert_eq!(open(), 0);
    rejected(server, &dir);
    assert_eq!(close(), 0);
    run(server, &dir, |peer| {
        expect(peer, b"put 0 0 30 1\r\nx\r\n", b"INSERTED 1\r\n");
        assert_eq!(open(), -1);
        assert!(matches!(
            io::Error::last_os_error().kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::PermissionDenied
        ));
        expect(peer, b"peek 1\r\n", b"FOUND 1 1\r\nx\r\n");
    });
    let bytes = fs::read(dir.join("binlog.1")).unwrap();
    assert_eq!(bytes.len(), 4096);
    assert_eq!(open(), 0);
    assert_eq!(close(), 0);
    assert_eq!(fs::read(dir.join("binlog.1")).unwrap(), bytes);
    fs::remove_dir_all(dir).unwrap();
    println!("Upstream exit 10. Host refused a live writer and reopened after shutdown.");
}
