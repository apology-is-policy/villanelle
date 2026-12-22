//! Describe the long handle traces without pasting them into the fixture.
use std::fmt::Write;

struct Trace {
    first: usize,
    replies: Vec<String>,
    events: Vec<String>,
}

fn handle(i: usize) -> String {
    format!("queue_writer#{}", 9000 - i * 7)
}

impl Trace {
    fn new(first: usize) -> Trace {
        Trace {
            first,
            replies: Vec::new(),
            events: Vec::new(),
        }
    }

    fn create(&mut self, i: usize, failure: Option<&str>) {
        let reply = match failure {
            Some(reason) => reason.to_owned(),
            None => format!("created {{{}}}", handle(i)),
        };
        self.replies.push(format!("queue_writer_create -> {reply}"));
        self.events.push(format!(
            "queue_writer_create({}, 256, [7, 0, 0, 0]) -> {reply}",
            self.first + i
        ));
    }

    fn close(&mut self, i: usize, trim: bool, failed: bool) {
        let reply = if failed { "failed" } else { "closed" };
        self.replies.push(format!("queue_writer_close -> {reply}"));
        self.events.push(format!(
            "queue_writer_close({}, {trim}) -> {reply}",
            handle(i)
        ));
    }

    fn line(self, out: &mut String, call: &str, result: &str) {
        writeln!(
            out,
            "//! run {call} with [{}] => done {result} trace [{}]",
            self.replies.join("; "),
            self.events.join("; ")
        )
        .unwrap();
    }
}

pub fn plans() -> String {
    let mut cases = String::new();
    let mut plan = |n, short, damage, tag, count| {
        let mut trace = Trace::new(61);
        for i in 0..=n {
            trace.create(i, None);
        }
        for i in 0..=n {
            trace.close(i, false, false);
        }
        trace.line(
            &mut cases,
            &format!("inspect({n}, {short}, {damage})"),
            &format!("result {{{tag}, {count}}}"),
        );
    };
    for n in [2, 31] {
        for short in [0, 1, n] {
            plan(n, short, 0, 0, 0);
        }
    }
    for n in [32, 33, 64] {
        plan(n, 0, 0, 1, 0);
        plan(n, 1, 0, 0, 0);
        for short in [2, 3, n - 1, n] {
            plan(n, short, 0, 2, short);
        }
    }
    plan(32, 6, 1, 3, 0);
    plan(32, 6, 2, 3, 0);
    plan(32, 6, 3, 2, 6);
    plan(32, 6, 4, 0, 0);
    plan(32, 6, 5, 3, 0);
    plan(32, 0, 3, 3, 0);
    cases
}

// File n starts with two records. Each retired writer adds one
// more. Fill the resulting total in groups of three to predict
// the final files without replaying the movement of the vector.
fn transfer(
    out: &mut String,
    n: usize,
    short: usize,
    damage: bool,
    refuse: Option<(usize, &str)>,
    bad: &[usize],
) {
    let mut trace = Trace::new(61);
    for i in 0..=n {
        trace.create(i, None);
    }
    let mut tag = usize::from(damage);
    let mut number = 0;
    let mut moved = 0;
    if !damage {
        for i in 0..short {
            if i % 3 == 1 {
                let dest = n + i / 3 + 1;
                let failure = refuse.filter(|&(at, _)| at == i).map(|(_, reason)| reason);
                trace.create(dest, failure);
                if let Some(reason) = failure {
                    tag = if reason == "exists" { 3 } else { 4 };
                    number = 61 + dest;
                    break;
                }
            }
            moved += 1;
            trace.close(i, true, bad.contains(&i));
            if bad.contains(&i) {
                tag = 5;
                number = 61 + i;
                break;
            }
        }
    }
    let first = if n >= 32 && short >= 2 && !damage {
        short
    } else {
        moved
    };
    let position = if tag == 0 { n - moved } else { 0 };
    let mut rows = vec![61 + first, 256];
    for i in first..n {
        rows.extend([4, if i < short { 84 } else { 252 }]);
    }
    let mut records = 2 + moved;
    while records > 0 {
        let take = records.min(3);
        rows.extend([4, take * 84]);
        records -= take;
    }
    let mut errors = 0;
    let mut extra = 0;
    let end = first + (rows.len() - 2) / 2;
    for i in moved..end {
        let failed = bad.contains(&i);
        trace.close(i, false, failed);
        if failed {
            if i < first { errors += 1 } else { extra += 1 }
        }
    }
    trace.line(
        out,
        &format!("advance({n}, {short}, {damage})"),
        &format!("result {{{tag}, {number}, {position}, {errors}, {rows:?}, {extra}}}"),
    );
}

// The last file has the highest number a file can have.
fn finish(out: &mut String, n: usize) {
    let last = 2147483647;
    let mut trace = Trace::new(last - n);
    for i in 0..=n {
        trace.create(i, None);
    }
    for i in 0..=n {
        trace.close(i, i < n, false);
    }
    trace.line(
        out,
        &format!("finish({n})"),
        &format!("result {{0, 0, 0, 0, [{last}, 256, 4, 168]}}"),
    );
}

pub fn transfers() -> String {
    let mut cases = String::new();
    for n in [31, 32, 33] {
        for short in [0, 1, 2, 4, n - 1, n] {
            transfer(&mut cases, n, short, false, None, &[]);
        }
    }
    transfer(&mut cases, 32, 2, true, None, &[]);
    for n in [31, 32] {
        for i in [0, 1, 7] {
            transfer(&mut cases, n, 8, false, None, &[i, i + 1, 7, n]);
        }
        for i in [1, 4, 7] {
            for reason in ["exists", "failed"] {
                transfer(
                    &mut cases,
                    n,
                    8,
                    false,
                    Some((i, reason)),
                    &[i, i + 1, 7, n],
                );
            }
        }
    }
    finish(&mut cases, 32);
    cases
}
