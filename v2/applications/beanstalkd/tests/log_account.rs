//! Observe only the reserve and write calls. No queue, network or compaction.
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

type Step = (char, u32, u32);

struct Case {
    limit: u32,
    steps: Vec<Step>,
    current: u32,
    last: u32,
    peak: usize,
    skips: usize,
}

fn cases() -> Vec<Case> {
    let mut cases = vec![];
    for (limit, current, last, peak) in [
        (4095, 3, 4, 3),
        (4096, 3, 4, 3),
        (4097, 3, 4, 3),
        (7679, 2, 2, 2),
        (8192, 2, 2, 2),
        (8193, 2, 2, 2),
    ] {
        cases.push(Case {
            limit,
            steps: (1..=60).map(|id| ('p', id, 50)).collect(),
            current,
            last,
            peak,
            skips: 0,
        });
    }
    cases.push(Case {
        limit: 601,
        steps: (1..=5).map(|id| ('p', id, id * 67)).collect(),
        current: 5,
        last: 6,
        peak: 2,
        skips: 1,
    });
    cases.push(Case {
        limit: 601,
        steps: (1..=96)
            .map(|id| ('p', id, 22))
            .chain((1..=96).map(|id| ('d', id, 0)))
            .collect(),
        current: 43,
        last: 43,
        peak: 17,
        skips: 0,
    });
    for (limit, last, peak, skips) in [
        (601, 88, 13, 13),
        (813, 52, 9, 4),
        (1024, 32, 7, 0),
        (4096, 7, 3, 0),
    ] {
        cases.push(Case {
            limit,
            steps: (1..=63)
                .map(|id| ('p', id, (id * 67) % 350))
                .chain((1..=63).step_by(3).map(|id| ('u', id, 0)))
                .chain((1..=63).rev().map(|id| ('d', id, 0)))
                .collect(),
            current: last,
            last,
            peak,
            skips,
        });
    }
    cases
}

fn trace(program: &Path, dir: &Path, case: &Case) -> String {
    let mut input = String::new();
    for (kind, id, n) in &case.steps {
        writeln!(input, "{kind} {id} {n}").unwrap();
    }
    let mut proc = Command::new(program)
        .arg(dir)
        .arg(case.limit.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let result = proc.wait_with_output().unwrap();
    assert!(result.status.success(), "limit {}", case.limit);
    String::from_utf8(result.stdout).unwrap()
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct State {
    current: u32,
    reserved: u32,
    alive: u32,
    files: Vec<[u32; 3]>,
}

impl State {
    fn last(&self) -> u32 {
        self.current + self.files.len() as u32 - 1
    }
}

fn read(line: &str, phase: &str, limit: u32) -> State {
    let mut fields = line.split_whitespace();
    assert_eq!(fields.next(), Some(phase));
    let nums: Vec<u32> = fields.map(|word| word.parse().unwrap()).collect();
    assert!(nums.len() >= 6 && nums.len().is_multiple_of(3));
    let files: Vec<[u32; 3]> = nums[3..]
        .chunks_exact(3)
        .map(|x| x.try_into().unwrap())
        .collect();
    for (i, &[used, held, free]) in files.iter().enumerate() {
        assert!(used >= 4);
        assert_eq!(used + held + free, limit);
        if i != 0 {
            assert_eq!(used, 4);
            assert_eq!(held % 84, 0);
        }
    }
    assert_eq!(files.iter().map(|f| f[1]).sum::<u32>(), nums[1]);
    State {
        current: nums[0],
        reserved: nums[1],
        alive: nums[2],
        files,
    }
}

fn check(case: &Case, trace: &str) -> usize {
    let mut lines = trace.lines();
    let mut state = read(lines.next().unwrap(), "I", case.limit);
    assert_eq!(
        state,
        State {
            current: 1,
            reserved: 0,
            alive: 0,
            files: vec![[4, 0, case.limit - 4]]
        }
    );
    let mut sizes = [0; 129];
    let mut peak = 1;
    let mut skips = 0;
    for &(op, id, bytes) in &case.steps {
        let written = if op == 'p' { 93 + bytes } else { 84 };
        let request = match op {
            'p' => written + 84,
            'u' => 84,
            'd' => 0,
            _ => unreachable!(),
        };
        let mut next = read(lines.next().unwrap(), "R", case.limit);
        peak = peak.max(next.files.len());
        skips += usize::from(next.current > state.current + 1);
        assert!(next.current >= state.current && next.last() >= state.last());
        assert_eq!(next.reserved, state.reserved + request);
        assert_eq!(next.alive, state.alive);
        assert!(next.files[0][1] >= request);
        assert_eq!((next.files[0][1] - request) % 84, 0);
        if next.current == state.current {
            assert_eq!(next.files[0][0], state.files[0][0]);
        } else {
            assert_eq!(next.files[0][0], 4);
        }
        if request == 0 {
            assert_eq!(next, state);
        }
        // A deletion needs no new reservation. The current file can be
        // exhausted when that write starts.
        if next.files[0][1] == 0 {
            assert_eq!(op, 'd');
            next.files.remove(0);
            next.current += 1;
        }
        next.files[0][0] += written;
        next.files[0][1] -= written;
        next.reserved -= written;
        let size = &mut sizes[id as usize];
        if op == 'd' {
            *size = 0;
        } else {
            *size += written;
        }
        next.alive = sizes.iter().sum();
        assert_eq!(
            next.reserved,
            84 * sizes.iter().filter(|&&n| n != 0).count() as u32
        );
        state = read(lines.next().unwrap(), "W", case.limit);
        assert_eq!(state, next, "operation {op} job {id}");
    }
    assert_eq!(lines.next(), None);
    assert_eq!(
        (state.current, state.last(), peak, skips),
        (case.current, case.last, case.peak, case.skips)
    );
    1 + 2 * case.steps.len()
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert!(
        args.len() >= 2,
        "usage: log_account ORIGINAL_DRIVER [MODEL ...]"
    );
    let root = env::temp_dir().join(format!("vn2_space_trace_{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut total = 0;
    let cases = cases();
    for (i, case) in cases.iter().enumerate() {
        let output = trace(Path::new(&args[1]), &root.join(i.to_string()), case);
        total += check(case, &output);
        for model in &args[2..] {
            let actual = trace(Path::new(model), &root.join("unused"), case);
            assert_eq!(actual.lines().count(), output.lines().count(), "case {i}");
            for (step, (line, reference)) in actual.lines().zip(output.lines()).enumerate() {
                assert_eq!(line, reference, "model {model:?}, case {i}, step {step}");
            }
            assert_eq!(actual, output);
        }
    }
    assert_eq!((cases.len(), total), (12, 2302));
    fs::remove_dir_all(root).unwrap();
    if args.len() > 2 {
        println!(
            "{} model builds agreed at all {total} observations.",
            args.len() - 2
        );
    }
    println!(
        "12 workloads, 2302 snapshots. All offsets, reservations and live byte totals agreed."
    );
}
