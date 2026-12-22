//! Observe tube listing order, all job IDs and their names across a restart.
mod log_server;
mod observer;

use log_server::{configured, expect, run};
use observer::{Peer, field, value};
use std::{env, ffi::OsStr, fmt::Write, fs, net::TcpStream, path::Path, process::Command};

const SIZE: u32 = 65536;

struct Case {
    start: usize,
    remove: Vec<usize>,
    reuse: Vec<usize>,
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<_> = (158..=160)
        .map(|start| Case {
            start,
            remove: vec![],
            reuse: vec![],
        })
        .collect();
    cases.insert(
        0,
        Case {
            start: 3,
            remove: vec![1],
            reuse: vec![1],
        },
    );
    let holes = vec![2, 159, 1, 80, 3, 121, 160];
    cases.push(Case {
        start: 160,
        remove: holes.clone(),
        reuse: vec![],
    });
    cases.push(Case {
        start: 160,
        remove: holes,
        reuse: vec![2, 159, 160, 3, 121, 80, 1],
    });
    cases.push(Case {
        start: 163,
        remove: (2..=163).collect(),
        reuse: vec![2, 80, 161],
    });
    cases.push(Case {
        start: 159,
        remove: (1..=159).collect(),
        reuse: vec![],
    });
    cases
}

fn name(number: usize) -> String {
    if number == 0 {
        return "default".to_owned();
    }
    format!("q{number:03}")
}

fn select(p: &mut TcpStream, number: usize) {
    let name = name(number);
    expect(
        p,
        format!("use {name}\r\n").as_bytes(),
        format!("USING {name}\r\n").as_bytes(),
    );
}

fn put(p: &mut TcpStream, id: usize, number: usize) {
    select(p, number);
    let command = format!("put {} 0 30 3\r\n{id:03}\r\n", id + 1000);
    expect(
        p,
        command.as_bytes(),
        format!("INSERTED {id}\r\n").as_bytes(),
    );
}

// Keep the job ID and the original name together. Removing a final
// reference moves the last listed name over it, even after restart.
impl Case {
    // The small control uses the 4096-byte segment of the earlier
    // restart tests. Keep each larger case in a single segment too.
    fn size(&self) -> u32 {
        if self.start == 3 { 4096 } else { SIZE }
    }

    fn serve(&self, server: &Path, dir: &Path, task: impl FnOnce(&mut TcpStream)) {
        if self.size() == 4096 {
            run(server, dir, task);
        } else {
            configured(server, dir, 65535, self.size(), task);
        }
    }

    fn live(&self) -> Vec<(usize, usize)> {
        let mut order: Vec<_> = (0..=self.start).map(|id| (id, id)).collect();
        for &id in &self.remove {
            let at = order.iter().position(|&(job, _)| job == id).unwrap();
            order.swap_remove(at);
        }
        for (i, &number) in self.reuse.iter().enumerate() {
            assert!(self.remove.contains(&number));
            order.push((self.start + i + 1, number));
        }
        order
    }

    fn next(&self) -> usize {
        self.start + self.reuse.len() + 1
    }

    fn write(&self, p: &mut TcpStream) {
        for id in 1..=self.start {
            put(p, id, id);
        }
        select(p, 0);
        for id in &self.remove {
            expect(p, format!("delete {id}\r\n").as_bytes(), b"DELETED\r\n");
        }
        for (i, &number) in self.reuse.iter().enumerate() {
            put(p, self.start + i + 1, number);
        }
        select(p, 0);
    }

    // The test reader returns the directory and rows as owned vectors.
    // Construct the expected bytes from the commands, independent of the file.
    fn inventory(&self) -> Vec<u8> {
        let live = self.live();
        let slots = self.start + 1;
        let indexed = if slots >= 160 { live.len() } else { 0 };
        let mut names = Vec::new();
        let mut rows = Vec::new();
        let mut bodies = Vec::new();
        for (id, number) in live {
            names.extend(name(number).bytes());
            names.push(0);
            if id != 0 {
                rows.extend([id, id + 1000, 1, 3]);
                bodies.extend(format!("{id:03}").bytes());
            }
        }
        let mut result = Vec::new();
        for word in [
            2,
            self.next(),
            slots,
            indexed,
            names.len(),
            rows.len(),
            bodies.len(),
        ] {
            result.extend((word as u64).to_ne_bytes());
        }
        result.extend(names);
        for word in rows {
            result.extend((word as u64).to_ne_bytes());
        }
        result.extend(bodies);
        result
    }

    fn compare(&self, reader: &OsStr, dir: &Path) {
        let out = Command::new(reader).arg(dir).output().unwrap();
        assert!(
            out.status.success(),
            "{reader:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let expected = self.inventory();
        assert_eq!(out.stdout.len(), expected.len(), "length from {reader:?}");
        if let Some(at) = out.stdout.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "inventory differs at byte {at} for {reader:?}: {} expected {}",
                out.stdout[at], expected[at]
            );
        }
    }

    fn check(&self, p: &mut TcpStream) {
        let mut probe = Peer::new(p.peer_addr().unwrap());
        let live = self.live();
        let stats = probe.document(b"stats\r\n");
        field(&stats, "current-tubes", live.len() as u64);
        field(&stats, "current-jobs-ready", (live.len() - 1) as u64);
        let mut names = String::from("---\n");
        for (id, number) in live {
            let tube = name(number);
            writeln!(names, "- {tube}").unwrap();
            if id == 0 {
                continue;
            }
            expect(
                p,
                format!("peek {id}\r\n").as_bytes(),
                format!("FOUND {id} 3\r\n{id:03}\r\n").as_bytes(),
            );
            let job = probe.document(format!("stats-job {id}\r\n").as_bytes());
            field(&job, "id", id as u64);
            field(&job, "file", 1);
            field(&job, "pri", (id + 1000) as u64);
            assert_eq!(value(&job, "state"), "ready");
            assert_eq!(value(&job, "tube"), format!("\"{tube}\""));
        }
        assert_eq!(probe.document(b"list-tubes\r\n"), names);
        for id in &self.remove {
            probe.exchange(format!("peek {id}\r\n").as_bytes(), "NOT_FOUND");
        }
        probe.quit();
    }
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert!(args.len() >= 2, "usage: log_index UPSTREAM [READER ...]");
    let server = Path::new(&args[1]);
    let dir = env::temp_dir().join(format!("vn2_index_{}", std::process::id()));
    let trials = cases();
    let mut checked = 0;
    for case in trials {
        fs::create_dir(&dir).unwrap();
        case.serve(server, &dir, |p| {
            case.write(p);
            case.check(p);
        });
        let file = fs::read(dir.join("binlog.1")).unwrap();
        assert_eq!(file.len(), case.size() as usize);
        assert_eq!(file[..4], 7_u32.to_le_bytes());
        assert!(!dir.join("binlog.2").exists());
        for reader in &args[2..] {
            case.compare(reader, &dir);
        }
        assert_eq!(fs::read(dir.join("binlog.1")).unwrap(), file);
        case.serve(server, &dir, |p| {
            case.check(p);
            put(p, case.next(), 0);
        });
        fs::remove_dir_all(&dir).unwrap();
        checked += args.len() - 2;
        println!(
            "{} tubes, {} removed, {} reused, {} after restart, next ID {}.",
            case.start + 1,
            case.remove.len(),
            case.reuse.len(),
            case.live().len(),
            case.next()
        );
    }
    if checked > 0 {
        println!("{checked} inventory comparisons.");
    }
}
