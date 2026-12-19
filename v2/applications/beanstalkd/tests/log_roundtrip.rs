// Build an upstream log on loopback, pass it through the compiled
// Rails codec and start upstream on a fresh directory with that copy.
use std::{
    env, fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        self.0.wait().unwrap();
    }
}

fn run(upstream: &Path, dir: &Path, test: fn(&mut TcpStream)) {
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut server = Server(
        Command::new(upstream)
            .args(["-l", "127.0.0.1", "-p", &addr.port().to_string(), "-b"])
            .arg(dir)
            .args(["-s", "4096", "-f", "0"])
            .spawn()
            .unwrap(),
    );
    let limit = Duration::from_secs(5);
    let start = Instant::now();
    loop {
        assert_eq!(server.0.try_wait().unwrap(), None, "upstream exited");
        match TcpStream::connect_timeout(&addr, limit) {
            Ok(mut peer) => {
                peer.set_read_timeout(Some(limit)).unwrap();
                peer.set_write_timeout(Some(limit)).unwrap();
                test(&mut peer);
                assert_eq!(server.0.try_wait().unwrap(), None);
                return;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::ConnectionRefused && start.elapsed() < limit =>
            {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("upstream listener: {e}"),
        }
    }
}

fn expect(peer: &mut TcpStream, request: &[u8], reply: &[u8]) {
    peer.write_all(request).unwrap();
    let mut got = vec![0; reply.len()];
    peer.read_exact(&mut got).unwrap();
    assert_eq!(got, reply, "request {request:?}");
}

fn populate(p: &mut TcpStream) {
    expect(p, b"put 11 0 45 4\r\na\0\xffb\r\n", b"INSERTED 1\r\n");
    expect(p, b"put 12 3600 60 0\r\n\r\n", b"INSERTED 2\r\n");
    expect(p, b"reserve-job 1\r\n", b"RESERVED 1 4\r\na\0\xffb\r\n");
    expect(p, b"bury 1 13\r\n", b"BURIED\r\n");
    expect(p, b"kick-job 1\r\n", b"KICKED\r\n");
    expect(p, b"reserve-job 1\r\n", b"RESERVED 1 4\r\na\0\xffb\r\n");
    expect(p, b"release 1 14 3600\r\n", b"RELEASED\r\n");
    expect(p, b"delete 1\r\n", b"DELETED\r\n");
    expect(p, b"put 15 0 1 3\r\nend\r\n", b"INSERTED 3\r\n");
    expect(p, b"put 16 0 30 4\r\n\xff\0\r\n\r\n", b"INSERTED 4\r\n");
    expect(p, b"reserve-job 4\r\n", b"RESERVED 4 4\r\n\xff\0\r\n\r\n");
    expect(p, b"bury 4 17\r\n", b"BURIED\r\n");
}

fn recovered(p: &mut TcpStream) {
    expect(p, b"peek 1\r\n", b"NOT_FOUND\r\n");
    expect(p, b"peek-delayed\r\n", b"FOUND 2 0\r\n\r\n");
    expect(p, b"peek-ready\r\n", b"FOUND 3 3\r\nend\r\n");
    expect(p, b"peek-buried\r\n", b"FOUND 4 4\r\n\xff\0\r\n\r\n");
    expect(p, b"put 18 0 30 1\r\nz\r\n", b"INSERTED 5\r\n");
}

// The four full records have seven name bytes each. Only they have a
// body. Sizes here include CR LF. Check offsets independently of Rails.
fn canonical(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), 4096);
    assert_eq!(&input[..4], &7u32.to_le_bytes());
    let mut bytes = input.to_vec();
    let mut i = 4;
    for (id, state, body) in [
        (1u64, 1, 6),
        (2, 4, 2),
        (1, 3, 0),
        (1, 1, 0),
        (1, 4, 0),
        (1, 0, 0),
        (3, 1, 5),
        (4, 1, 6),
        (4, 3, 0),
    ] {
        let n = if body == 0 { 0u32 } else { 7 };
        assert_eq!(&input[i..i + 4], &n.to_le_bytes());
        if n == 7 {
            assert_eq!(&input[i + 4..i + 11], b"default");
        }
        let start = i + 4 + n as usize;
        assert_eq!(&input[start..start + 8], &id.to_le_bytes());
        assert_eq!(input[start + 76], state);
        for at in (12..16).chain(36..40).chain(77..80) {
            bytes[start + at] = 0;
        }
        i = start + 80 + body;
    }
    assert_eq!(i, 807);
    assert!(input[i..].iter().all(|&b| b == 0));
    bytes.truncate(i);
    bytes
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: log_roundtrip UPSTREAM LOG_COPY");
    let upstream = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_log_roundtrip_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("original");
    let rewritten = dir.join("rewritten");
    fs::create_dir(&original).unwrap();
    fs::create_dir(&rewritten).unwrap();
    run(upstream, &original, populate);
    let input = fs::read(original.join("binlog.1")).unwrap();
    let expected = canonical(&input);
    let mut driver = Command::new(&args[2])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    driver.stdin.take().unwrap().write_all(&input).unwrap();
    let out = driver.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, expected);
    fs::write(rewritten.join("binlog.1"), out.stdout).unwrap();
    run(upstream, &original, recovered);
    run(upstream, &rewritten, recovered);
    fs::remove_dir_all(dir).unwrap();
    println!("4 full, 5 short, 807 bytes. Both restarts agree on all four jobs and the next ID.");
}
