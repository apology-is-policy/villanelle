//! Send the same requests to the port and to the original, each with a log
//! in files of 4,096 bytes. After every request compare the replies, the
//! names and sizes of the files and the four counters of the log. At the
//! end let each server start on the log of the other.
//!
//!     log_upkeep PORT UPSTREAM DIR [RUNS]
use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

const REQUESTS: usize = 160;

static STARTED: AtomicUsize = AtomicUsize::new(0);

struct Server {
    name: String,
    child: Child,
    peer: BufReader<UnixStream>,
}

impl Server {
    fn start(exe: &Path, dir: &Path) -> Self {
        let limit = Duration::from_secs(20);
        // A socket of its own: a free TCP port can be taken by another
        // program before the server listens on it.
        let count = STARTED.fetch_add(1, Ordering::Relaxed);
        let path = dir.with_file_name(format!("{count}.socket"));
        let mut child = Command::new(exe)
            .arg("-l")
            .arg(format!("unix:{}", path.display()))
            .arg("-b")
            .arg(dir)
            .args(["-s", "4096", "-f", "0"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let begun = Instant::now();
        let stream = loop {
            assert_eq!(child.try_wait().unwrap(), None, "{exe:?} exited");
            match UnixStream::connect(&path) {
                Ok(stream) => break stream,
                Err(_) if begun.elapsed() < limit => thread::sleep(Duration::from_millis(5)),
                Err(e) => panic!("{exe:?}: {e}"),
            }
        };
        stream.set_read_timeout(Some(limit)).unwrap();
        Self {
            name: format!("{exe:?} on {dir:?}"),
            child,
            peer: BufReader::new(stream),
        }
    }

    /// The first line of the reply, and the body where one follows.
    fn ask(&mut self, request: &[u8]) -> (String, Vec<u8>) {
        let mut line = String::new();
        let sent = self.peer.get_mut().write_all(request);
        if let Err(e) = sent.and_then(|()| self.peer.read_line(&mut line)) {
            let end = request.iter().position(|&b| b == b'\r').unwrap();
            let text = String::from_utf8_lossy(&request[..end]);
            let ended = self.child.try_wait().unwrap();
            panic!("{} ({ended:?}): no reply to {text}: {e}", self.name);
        }
        let words: Vec<_> = line.split_whitespace().collect();
        let mut body = Vec::new();
        if matches!(words[0], "OK" | "RESERVED" | "FOUND") {
            body.resize(words[words.len() - 1].parse::<usize>().unwrap() + 2, 0);
            self.peer.read_exact(&mut body).unwrap();
        }
        (line, body)
    }

    fn counters(&mut self) -> [u64; 4] {
        let text = String::from_utf8(self.ask(b"stats\r\n").1).unwrap();
        [
            "oldest-index",
            "current-index",
            "records-migrated",
            "records-written",
        ]
        .map(|name| {
            let key = format!("binlog-{name}: ");
            let line = text.lines().find_map(|l| l.strip_prefix(&key));
            line.unwrap().parse().unwrap()
        })
    }

    /// What a client can see of a job, but for the times.
    fn job(&mut self, id: u64) -> Vec<String> {
        let (_, body) = self.ask(format!("peek {id}\r\n").as_bytes());
        let (line, text) = self.ask(format!("stats-job {id}\r\n").as_bytes());
        let mut seen = vec![format!("{body:?}"), line[..2].to_string()];
        let text = String::from_utf8(text).unwrap();
        let timeless = |l: &&str| {
            !["age:", "time-left:", "file:"]
                .iter()
                .any(|k| l.starts_with(k))
        };
        seen.extend(text.lines().filter(timeless).map(String::from));
        seen
    }

    fn stop(mut self) {
        let pid = self.child.id().to_string();
        assert!(Command::new("kill").arg(&pid).status().unwrap().success());
        self.child.wait().unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn files(dir: &Path) -> BTreeMap<u32, u64> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if let Some(number) = name.strip_prefix("binlog.") {
            found.insert(number.parse().unwrap(), entry.metadata().unwrap().len());
        }
    }
    found
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((self.0 >> 33) as usize) % n
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Ready,
    Held,
    Buried,
    Delayed,
}

/// Chooses the next request. The long runs of puts and of deletions make a
/// log that is much larger than its jobs.
fn next(r: &mut Random, jobs: &BTreeMap<u64, State>, id: u64, step: usize) -> Vec<u8> {
    let filling = step / 25 % 2 == 0;
    if jobs.is_empty() || r.below(10) < if filling { 7 } else { 2 } {
        // The port refuses a job that does not fit a file with its deletion.
        let size = [0, 1, 80, 300, 700, 1200, 3000, 3898][r.below(8)] + r.below(12);
        let delay = if r.below(8) == 0 { 5000 } else { 0 };
        let mut request = format!("put {} {delay} 4000 {size}\r\n", r.below(9)).into_bytes();
        request.extend((0..size).map(|i| (id as usize * 31 + i) as u8));
        request.extend(b"\r\n");
        return request;
    }
    // The first job stays for long, so that its file has to be copied.
    let at = if jobs.len() > 1 && r.below(12) != 0 {
        1 + r.below(jobs.len() - 1)
    } else {
        0
    };
    let (&id, &state) = jobs.iter().nth(at).unwrap();
    let pri = r.below(9);
    let text = match (state, r.below(5)) {
        (_, 0 | 1) => format!("delete {id}\r\n"),
        (State::Ready, _) => format!("reserve-job {id}\r\n"),
        (State::Held, 2) => format!("bury {id} {pri}\r\n"),
        (State::Held, 3) => format!("release {id} {pri} 0\r\n"),
        (State::Held, _) => format!("release {id} {pri} 6000\r\n"),
        (State::Buried | State::Delayed, _) => format!("kick-job {id}\r\n"),
    };
    text.into_bytes()
}

fn track(jobs: &mut BTreeMap<u64, State>, request: &[u8], reply: &str) {
    let end = request.iter().position(|&b| b == b'\r').unwrap();
    let text = std::str::from_utf8(&request[..end]).unwrap();
    let asked: Vec<_> = text.split(' ').collect();
    let id = || asked[1].parse().unwrap();
    match reply.split_whitespace().next().unwrap() {
        "INSERTED" => {
            let state = if asked[2] == "0" {
                State::Ready
            } else {
                State::Delayed
            };
            let id = reply.split_whitespace().nth(1).unwrap();
            jobs.insert(id.parse().unwrap(), state);
        }
        "RESERVED" => drop(jobs.insert(id(), State::Held)),
        "BURIED" => drop(jobs.insert(id(), State::Buried)),
        "RELEASED" if asked[3] == "0" => drop(jobs.insert(id(), State::Ready)),
        "RELEASED" => drop(jobs.insert(id(), State::Delayed)),
        "KICKED" => drop(jobs.insert(id(), State::Ready)),
        "DELETED" => drop(jobs.remove(&id())),
        other => panic!("{text}: {other}"),
    }
}

/// Both servers answer alike and leave the same counters and files.
fn same(
    a: &mut Server,
    b: &mut Server,
    dirs: &[PathBuf; 2],
    request: &[u8],
    place: &str,
) -> String {
    let line = String::from_utf8_lossy(&request[..request.len().min(40)]);
    let (one, two) = (a.ask(request), b.ask(request));
    assert_eq!(one, two, "{place}: {line}");
    assert_eq!(a.counters(), b.counters(), "{place}: {line}");
    assert_eq!(files(&dirs[0]), files(&dirs[1]), "{place}: {line}");
    one.0
}

/// Returns the copies, the files removed and whether an ID came again.
fn compare(port: &Path, upstream: &Path, root: &Path, seed: u64) -> [u64; 3] {
    let dirs: [PathBuf; 2] = ["port", "upstream"].map(|n| root.join(format!("{n}-{seed}")));
    dirs.iter().for_each(|d| fs::create_dir(d).unwrap());
    let mut a = Server::start(port, &dirs[0]);
    let mut b = Server::start(upstream, &dirs[1]);
    let mut r = Random(seed);
    let mut jobs = BTreeMap::new();
    let mut made = 0;
    for tube in ["default", "a", "mail.outgoing"]
        .iter()
        .cycle()
        .take(REQUESTS / 40)
    {
        let using = format!("use {tube}\r\n");
        assert_eq!(a.ask(using.as_bytes()), b.ask(using.as_bytes()));
        for step in 0..40 {
            let request = next(&mut r, &jobs, made + 1, step);
            let place = format!("seed {seed}, request {step} in {tube}");
            let reply = same(&mut a, &mut b, &dirs, &request, &place);
            track(&mut jobs, &request, &reply);
            made += u64::from(reply.starts_with("INSERTED"));
        }
    }
    // Without a job the last file alone stays, perhaps with no full record.
    if seed.is_multiple_of(2) {
        while let Some((id, _)) = jobs.pop_first() {
            let request = format!("delete {id}\r\n").into_bytes();
            let reply = same(&mut a, &mut b, &dirs, &request, &format!("seed {seed}"));
            assert_eq!(reply, "DELETED\r\n");
        }
        assert_eq!(files(&dirs[0]).len(), 1, "seed {seed}");
    }
    let last = a.counters();
    a.stop();
    b.stop();
    let mut a = Server::start(port, &dirs[1]);
    let mut b = Server::start(upstream, &dirs[0]);
    for id in 1..=made {
        let one = a.job(id);
        assert_eq!(one, b.job(id), "seed {seed}: job {id} after a restart");
        assert_eq!(one[1] == "OK", jobs.contains_key(&id), "job {id}: {one:?}");
    }
    let kept = |dir| files(dir).into_keys().collect::<Vec<_>>();
    assert_eq!(
        kept(&dirs[0]),
        kept(&dirs[1]),
        "seed {seed}: after a restart"
    );
    // A restart counts on from the last full record that is left.
    let put = b"put 1 0 60 1\r\nx\r\n";
    let (one, two) = (a.ask(put), b.ask(put));
    assert_eq!(one, two, "seed {seed}: a put after a restart");
    let again = one.0 != format!("INSERTED {}\r\n", made + 1);
    a.stop();
    b.stop();
    [last[2], last[0] - 1, u64::from(again)]
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [port, upstream, root, rest @ ..] = &args[..] else {
        panic!("usage: log_upkeep PORT UPSTREAM DIR [RUNS]");
    };
    let runs = rest
        .first()
        .map_or(24, |n| n.to_str().unwrap().parse().unwrap());
    let mut total = [0; 3];
    thread::scope(|s| {
        let lanes: Vec<_> = (0..4)
            .map(|lane| {
                s.spawn(move || {
                    let seeds = (1..=runs).filter(|n| n % 4 == lane);
                    seeds.fold([0; 3], |sum, seed| {
                        let one = compare(port, upstream, root, seed);
                        std::array::from_fn(|i| sum[i] + one[i])
                    })
                })
            })
            .collect();
        for lane in lanes {
            let lane = lane.join().unwrap();
            total = std::array::from_fn(|i| total[i] + lane[i]);
        }
    });
    assert!(
        total[..2].iter().all(|&n| n >= runs),
        "too few events: {total:?}"
    );
    println!(
        "{runs} runs of {REQUESTS} requests agree after each: {} copies, {} files removed, \
         {} restarts that give an ID again",
        total[0], total[1], total[2]
    );
}
