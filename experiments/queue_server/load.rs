//! One workload on a running queue server, over its Unix socket.
//!
//!     load SOCKET WORKLOAD COUNT
//!
//! Prints the nanoseconds of the measured part and the number of its commands.
//! Every reply is read and checked, so that both servers are known to have done
//! the same work. One thread, and never more than `WINDOW` commands under way on
//! a connection, whose replies the socket holds.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Instant;

const WINDOW: usize = 64;
const CLIENTS: usize = 100;
const TUBES: usize = 500;

struct Client {
    out: UnixStream,
    replies: BufReader<UnixStream>,
    line: String,
    body: Vec<u8>,
}

impl Client {
    fn new(path: &str) -> Client {
        let out = UnixStream::connect(path).expect("the server listens");
        let replies = BufReader::with_capacity(1 << 17, out.try_clone().unwrap());
        Client {
            out,
            replies,
            line: String::new(),
            body: Vec::new(),
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.out.write_all(bytes).unwrap();
    }

    fn reply(&mut self) -> &str {
        self.line.clear();
        self.replies.read_line(&mut self.line).unwrap();
        self.line.strip_suffix("\r\n").expect("a whole reply")
    }

    fn expect(&mut self, wanted: &str) {
        let got = self.reply();
        assert!(got == wanted, "{wanted} expected, not {got}");
    }

    fn inserted(&mut self) -> u64 {
        let got = self.reply();
        let id = got
            .strip_prefix("INSERTED ")
            .unwrap_or_else(|| panic!("INSERTED expected, not {got}"));
        id.parse().unwrap()
    }

    /// The ID of the reserved job; its body is left in `body`.
    fn reserved(&mut self) -> u64 {
        let got = self.reply();
        let rest = got
            .strip_prefix("RESERVED ")
            .unwrap_or_else(|| panic!("RESERVED expected, not {got}"));
        let (id, size) = rest.split_once(' ').unwrap();
        let (id, size): (u64, usize) = (id.parse().unwrap(), size.parse().unwrap());
        self.body.resize(size + 2, 0);
        self.replies.read_exact(&mut self.body).unwrap();
        assert!(self.body.ends_with(b"\r\n"));
        id
    }
}

/// A fixed sequence of numbers (SplitMix64).
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

fn put(into: &mut Vec<u8>, priority: u64, delay: u64, body: &[u8]) {
    write!(into, "put {priority} {delay} 120 {}\r\n", body.len()).unwrap();
    into.extend_from_slice(body);
    into.extend_from_slice(b"\r\n");
}

fn delete(into: &mut Vec<u8>, id: u64) {
    write!(into, "delete {id}\r\n").unwrap();
}

/// Takes `count` jobs in windows and deletes them; gives the first eight bytes of each body.
fn drain(client: &mut Client, count: usize) -> Vec<u64> {
    let mut seen = Vec::with_capacity(count);
    let mut left = count;
    while left > 0 {
        let now = left.min(WINDOW);
        client.send(&b"reserve\r\n".repeat(now));
        let mut deletes = Vec::new();
        for _ in 0..now {
            let id = client.reserved();
            seen.push(u64::from_be_bytes(client.body[..8].try_into().unwrap()));
            delete(&mut deletes, id);
        }
        client.send(&deletes);
        (0..now).for_each(|_| client.expect("DELETED"));
        left -= now;
    }
    seen
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, path, workload, count] = &args[..] else {
        panic!("load SOCKET WORKLOAD COUNT")
    };
    let count: usize = count.parse().unwrap();
    let mut numbers = Numbers(count as u64);
    let mut one = Client::new(path);
    let small = [b'x'; 100];
    let mut text = Vec::new();
    let (time, commands) = match workload.as_str() {
        // One job at a time: put, reserve, delete, each after the reply to the last.
        "single" | "large" => {
            let body = if workload == "large" {
                vec![b'y'; 60_000]
            } else {
                small.to_vec()
            };
            let start = Instant::now();
            for _ in 0..count {
                text.clear();
                put(&mut text, 0, 0, &body);
                one.send(&text);
                let id = one.inserted();
                one.send(b"reserve\r\n");
                assert!(one.reserved() == id && one.body[..body.len()] == body[..]);
                text.clear();
                delete(&mut text, id);
                one.send(&text);
                one.expect("DELETED");
            }
            (start.elapsed(), 3 * count)
        }
        // The same with 64 commands under way.
        "window" => {
            let count = count / WINDOW * WINDOW;
            let start = Instant::now();
            for _ in 0..count / WINDOW {
                text.clear();
                (0..WINDOW).for_each(|_| put(&mut text, 0, 0, &small));
                one.send(&text);
                (0..WINDOW).for_each(|_| _ = one.inserted());
                drain(&mut one, WINDOW);
            }
            (start.elapsed(), 3 * count)
        }
        // All jobs wait in one tube, by random priorities, and leave in their order.
        "deep" => {
            let mut priorities: Vec<u64> = (0..count).map(|_| numbers.next() >> 33).collect();
            let start = Instant::now();
            for part in priorities.chunks(WINDOW) {
                text.clear();
                for priority in part {
                    let mut body = small;
                    body[..8].copy_from_slice(&priority.to_be_bytes());
                    put(&mut text, *priority, 0, &body);
                }
                one.send(&text);
                part.iter().for_each(|_| _ = one.inserted());
            }
            let seen = drain(&mut one, count);
            let time = start.elapsed();
            priorities.sort();
            assert!(seen == priorities, "the jobs leave by priority");
            (time, 3 * count)
        }
        // Delayed jobs, deleted by ID in a random order.
        "delayed" => {
            let start = Instant::now();
            let mut ids = Vec::with_capacity(count);
            for first in (0..count).step_by(WINDOW) {
                let now = WINDOW.min(count - first);
                text.clear();
                (0..now).for_each(|_| put(&mut text, 0, 3600 + (numbers.next() >> 45), &small));
                one.send(&text);
                (0..now).for_each(|_| ids.push(one.inserted()));
            }
            for at in (1..count).rev() {
                ids.swap(at, (numbers.next() % (at as u64 + 1)) as usize);
            }
            for part in ids.chunks(WINDOW) {
                text.clear();
                part.iter().for_each(|id| delete(&mut text, *id));
                one.send(&text);
                part.iter().for_each(|_| one.expect("DELETED"));
            }
            (start.elapsed(), 2 * count)
        }
        // Jobs in random tubes of 500, and a worker that watches all of them.
        "tubes" => {
            let mut worker = Client::new(path);
            for tube in 0..TUBES {
                worker.send(format!("watch tube-{tube}\r\n").as_bytes());
                worker.expect(&format!("WATCHING {}", tube + 2));
            }
            let start = Instant::now();
            for first in (0..count).step_by(WINDOW) {
                let now = WINDOW.min(count - first);
                let tubes: Vec<u64> = (0..now).map(|_| numbers.next() % TUBES as u64).collect();
                text.clear();
                for tube in &tubes {
                    write!(text, "use tube-{tube}\r\n").unwrap();
                    put(&mut text, tube % 7, 0, &small);
                }
                one.send(&text);
                for tube in &tubes {
                    one.expect(&format!("USING tube-{tube}"));
                    one.inserted();
                }
                drain(&mut worker, now);
            }
            (start.elapsed(), 4 * count)
        }
        // 100 connections, each with one job at a time.
        "clients" => {
            let mut all: Vec<Client> = (0..CLIENTS).map(|_| Client::new(path)).collect();
            let rounds = count / CLIENTS;
            put(&mut text, 0, 0, &small);
            let start = Instant::now();
            for _ in 0..rounds {
                all.iter_mut().for_each(|c| c.send(&text));
                all.iter_mut().for_each(|c| _ = c.inserted());
                all.iter_mut().for_each(|c| c.send(b"reserve\r\n"));
                let ids: Vec<u64> = all.iter_mut().map(Client::reserved).collect();
                all.iter_mut()
                    .zip(ids)
                    .for_each(|(c, id)| c.send(format!("delete {id}\r\n").as_bytes()));
                all.iter_mut().for_each(|c| c.expect("DELETED"));
            }
            (start.elapsed(), 3 * rounds * CLIENTS)
        }
        // 100 workers wait, and each put wakes one of them.
        "waiters" => {
            let mut all: Vec<Client> = (0..CLIENTS).map(|_| Client::new(path)).collect();
            let rounds = count / CLIENTS;
            put(&mut text, 0, 0, &small);
            let start = Instant::now();
            for _ in 0..rounds {
                all.iter_mut().for_each(|c| c.send(b"reserve\r\n"));
                for _ in 0..CLIENTS {
                    one.send(&text);
                    one.inserted();
                }
                let ids: Vec<u64> = all.iter_mut().map(Client::reserved).collect();
                all.iter_mut()
                    .zip(ids)
                    .for_each(|(c, id)| c.send(format!("delete {id}\r\n").as_bytes()));
                all.iter_mut().for_each(|c| c.expect("DELETED"));
            }
            (start.elapsed(), 3 * rounds * CLIENTS)
        }
        other => panic!("no workload {other}"),
    };
    one.send(b"stats\r\n");
    let size = one
        .reply()
        .strip_prefix("OK ")
        .expect("statistics")
        .parse::<usize>()
        .unwrap();
    let mut stats = vec![0; size + 2];
    one.replies.read_exact(&mut stats).unwrap();
    let stats = String::from_utf8(stats).unwrap();
    for (name, of) in [
        ("current-jobs-ready", 0),
        ("current-jobs-reserved", 0),
        ("current-jobs-delayed", 0),
    ] {
        assert!(
            stats.contains(&format!("\n{name}: {of}\n")),
            "{name} is not {of}"
        );
    }
    println!("{} {commands}", time.as_nanos());
}
