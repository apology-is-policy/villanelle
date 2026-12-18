//! Read both reports from one observer while another connection issues commands.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

struct Peer(BufReader<TcpStream>);

impl Peer {
    fn new(address: SocketAddr) -> Self {
        let limit = Duration::from_secs(5);
        let socket = TcpStream::connect_timeout(&address, limit).unwrap();
        socket.set_read_timeout(Some(limit)).unwrap();
        socket.set_write_timeout(Some(limit)).unwrap();
        Self(BufReader::new(socket))
    }

    fn send(&mut self, data: &[u8]) {
        self.0.get_mut().write_all(data).unwrap();
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        line.strip_suffix("\r\n").expect("reply line").to_owned()
    }

    fn exchange(&mut self, command: &[u8], reply: &str) {
        self.send(command);
        assert_eq!(self.line(), reply);
    }

    fn document(&mut self, command: &[u8]) -> String {
        self.send(command);
        let line = self.line();
        let size: usize = line.strip_prefix("OK ").unwrap().parse().unwrap();
        assert!(size < 16384);
        let mut body = vec![0; size];
        self.0.read_exact(&mut body).unwrap();
        assert_eq!(self.line(), "");
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with("---\n") && text.ends_with('\n'));
        text
    }

    fn quit(mut self) {
        self.send(b"quit\r\n");
        assert_eq!(self.0.read(&mut [0]).unwrap(), 0);
    }
}

fn value<'a>(text: &'a str, name: &str) -> &'a str {
    let mut values = text.lines().filter_map(|line| {
        let (key, value) = line.split_once(": ")?;
        (key == name).then_some(value)
    });
    let observed = values.next().expect(name);
    assert!(values.next().is_none(), "duplicate {name}");
    observed
}

fn field(text: &str, name: &str, expected: u64) {
    assert_eq!(value(text, name), expected.to_string(), "{name}");
}

const KEYS: [&str; 51] = [
    "current-jobs-urgent",
    "current-jobs-ready",
    "current-jobs-reserved",
    "current-jobs-delayed",
    "current-jobs-buried",
    "cmd-put",
    "cmd-peek",
    "cmd-peek-ready",
    "cmd-peek-delayed",
    "cmd-peek-buried",
    "cmd-reserve",
    "cmd-reserve-with-timeout",
    "cmd-delete",
    "cmd-release",
    "cmd-use",
    "cmd-watch",
    "cmd-ignore",
    "cmd-bury",
    "cmd-kick",
    "cmd-touch",
    "cmd-stats",
    "cmd-stats-job",
    "cmd-stats-tube",
    "cmd-list-tubes",
    "cmd-list-tube-used",
    "cmd-list-tubes-watched",
    "cmd-pause-tube",
    "job-timeouts",
    "total-jobs",
    "max-job-size",
    "current-tubes",
    "current-connections",
    "current-producers",
    "current-workers",
    "current-waiting",
    "total-connections",
    "pid",
    "version",
    "rusage-utime",
    "rusage-stime",
    "uptime",
    "binlog-oldest-index",
    "binlog-current-index",
    "binlog-records-migrated",
    "binlog-records-written",
    "binlog-max-size",
    "draining",
    "id",
    "hostname",
    "os",
    "platform",
];

// Do not put the machine names or the server ID in a failure message.
fn check_server(text: &str, pid: Option<u32>, identity: &mut Option<[String; 6]>) {
    let mut lines = text.lines().skip(1);
    for key in KEYS {
        let (name, data) = lines.next().expect(key).split_once(": ").expect(key);
        assert!(name == key && !data.is_empty(), "{key}");
    }
    assert!(lines.next().is_none());
    let observed = value(text, "pid").parse::<u32>().unwrap();
    assert!(observed != 0 && pid.is_none_or(|id| id == observed), "pid");
    for key in ["version", "hostname", "os", "platform"] {
        let v = value(text, key);
        assert!(
            v.starts_with('"') && v.ends_with('"') && v.len() >= 2,
            "{key}"
        );
    }
    let id = value(text, "id");
    assert!(
        id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "id"
    );
    let stable = ["pid", "version", "id", "hostname", "os", "platform"]
        .map(|key| value(text, key).to_owned());
    if let Some(first) = identity {
        assert!(*first == stable, "identity changed");
    } else {
        *identity = Some(stable);
    }
    for key in ["rusage-utime", "rusage-stime"] {
        let (s, us) = value(text, key).split_once('.').expect(key);
        assert!(
            s.parse::<u64>().is_ok() && us.len() == 6 && us.bytes().all(|b| b.is_ascii_digit()),
            "{key}"
        );
    }
    assert!(value(text, "uptime").parse::<u32>().is_ok());
    assert_eq!(value(text, "draining"), "false");
    field(text, "max-job-size", 65535);
    field(text, "current-tubes", 1);
    field(text, "binlog-max-size", 10485760);
    for key in [
        "job-timeouts",
        "current-waiting",
        "binlog-oldest-index",
        "binlog-current-index",
        "binlog-records-migrated",
        "binlog-records-written",
    ] {
        field(text, key, 0);
    }
}

#[derive(Default)]
struct Counts {
    pid: Option<u32>,
    identity: Option<[String; 6]>,
    reports: u64,
    connections: u64,
    puts: u64,
    peeks: u64,
    producers: u64,
    jobs: u64,
    deletes: u64,
    deleted: u64,
    kicks: u64,
    pauses: u64,
    paused: u64,
}

impl Counts {
    fn check(&mut self, observer: &mut Peer) {
        let global = observer.document(b"stats\r\n");
        check_server(&global, self.pid, &mut self.identity);
        field(&global, "cmd-stats-tube", self.reports);
        self.reports += 1;
        field(&global, "cmd-stats", self.reports);
        field(&global, "current-connections", self.connections);
        field(&global, "total-connections", 2);
        field(&global, "cmd-put", self.puts);
        field(&global, "cmd-peek", self.peeks);
        field(&global, "current-producers", self.producers);
        field(&global, "current-workers", 0);
        field(&global, "cmd-delete", self.deletes);
        field(&global, "cmd-kick", self.kicks);
        field(&global, "cmd-pause-tube", self.pauses);
        let tube = observer.document(b"stats-tube default\r\n");
        field(&tube, "cmd-delete", self.deleted);
        field(&tube, "cmd-pause-tube", self.paused);
        field(&tube, "current-using", self.connections);
        field(&tube, "current-watching", self.connections);
        for report in [global, tube] {
            field(&report, "total-jobs", self.jobs);
            field(&report, "current-jobs-ready", self.jobs - self.deleted);
        }
    }
}

pub fn exercise(address: SocketAddr, pid: Option<u32>) {
    let mut observer = Peer::new(address);
    let mut sender = Peer::new(address);
    sender.exchange(b"peek 1\r\n", "NOT_FOUND");
    let mut counts = Counts {
        pid,
        connections: 2,
        peeks: 1,
        ..Counts::default()
    };
    counts.check(&mut observer);

    sender.exchange(b"put x 0 1 1\r\n", "BAD_FORMAT");
    counts.check(&mut observer);
    sender.exchange(b"put 1 0 1 1 extra\r\n", "BAD_FORMAT");
    counts.puts += 1;
    counts.check(&mut observer);
    sender.send(b"put 1 0 1 65536\r\n");
    sender.send(&[0; 65536]);
    sender.exchange(b"\r\n", "JOB_TOO_BIG");
    counts.puts += 1;
    counts.check(&mut observer);

    for (header, counted) in [
        ("put 1 0 1 3x", true),
        ("put 1 0 1 3 ", true),
        ("put 1 0 1 4294967296x", false),
        ("put 1 0 1 x", false),
        ("put 1 0 1x 3", false),
    ] {
        sender.exchange(format!("{header}\r\n").as_bytes(), "BAD_FORMAT");
        counts.puts += u64::from(counted);
        counts.check(&mut observer);
    }

    // The limit wins over the suffix. Ignore a command in the body,
    // drain the trailer too and leave the following request available.
    let mut upload = b"put 1 0 1 65536x\r\n".to_vec();
    let end = upload.len() + 65536;
    upload.extend_from_slice(b"quit\r\n");
    upload.resize(end, b'x');
    upload.extend_from_slice(b"\r\npeek 1\r\n");
    sender.exchange(&upload, "JOB_TOO_BIG");
    assert_eq!(sender.line(), "NOT_FOUND");
    counts.puts += 1;
    counts.peeks += 1;
    counts.check(&mut observer);

    sender.exchange(b"put 1 0 1 1\r\nx!!", "EXPECTED_CRLF");
    counts.puts += 1;
    counts.producers = 1;
    counts.check(&mut observer);
    sender.exchange(b"put 1 0 1 1\r\nx\r\n", "INSERTED 2");
    counts.puts += 1;
    counts.jobs += 1;
    counts.check(&mut observer);

    sender.exchange(b"delete 1\r\n", "NOT_FOUND");
    counts.deletes += 1;
    counts.check(&mut observer);
    sender.exchange(b"delete 2\r\n", "DELETED");
    counts.deletes += 1;
    counts.deleted += 1;
    counts.check(&mut observer);

    sender.exchange(b"kick-job 2\r\n", "NOT_FOUND");
    counts.check(&mut observer);
    sender.exchange(b"kick 1\r\n", "KICKED 0");
    counts.kicks += 1;
    counts.check(&mut observer);

    sender.exchange(b"pause-tube -test 1\r\n", "BAD_FORMAT");
    counts.pauses += 1;
    counts.check(&mut observer);
    sender.exchange(b"pause-tube -test 1x\r\n", "BAD_FORMAT");
    counts.check(&mut observer);
    let long = "a".repeat(201);
    sender.exchange(format!("pause-tube {long} 1\r\n").as_bytes(), "BAD_FORMAT");
    counts.pauses += 1;
    counts.check(&mut observer);

    sender.exchange(b"pause-tube missing 1\r\n", "NOT_FOUND");
    counts.pauses += 1;
    counts.check(&mut observer);
    sender.exchange(b"pause-tube default 0\r\n", "PAUSED");
    counts.pauses += 1;
    counts.paused += 1;
    counts.check(&mut observer);

    sender.quit();
    counts.connections -= 1;
    counts.producers -= 1;
    counts.check(&mut observer);
    assert_eq!(counts.reports, 22);
    observer.quit();
}
