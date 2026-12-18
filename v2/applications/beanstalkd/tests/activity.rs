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

fn field(text: &str, name: &str, expected: u64) {
    let mut values = text.lines().filter_map(|line| {
        let (key, value) = line.split_once(": ")?;
        (key == name).then_some(value)
    });
    let observed = values.next().expect(name);
    assert_eq!(observed, expected.to_string(), "{name}");
    assert!(values.next().is_none(), "duplicate {name}");
}

#[derive(Default)]
struct Counts {
    reports: u64,
    connections: u64,
    puts: u64,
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
        field(&global, "cmd-stats-tube", self.reports);
        self.reports += 1;
        field(&global, "cmd-stats", self.reports);
        field(&global, "current-connections", self.connections);
        field(&global, "total-connections", 2);
        field(&global, "cmd-put", self.puts);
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

fn main() {
    let address = std::env::args().nth(1).unwrap().parse().unwrap();
    let mut observer = Peer::new(address);
    let mut sender = Peer::new(address);
    sender.exchange(b"peek 1\r\n", "NOT_FOUND");
    let mut counts = Counts {
        connections: 2,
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
    assert_eq!(counts.reports, 13);
    observer.quit();
}
