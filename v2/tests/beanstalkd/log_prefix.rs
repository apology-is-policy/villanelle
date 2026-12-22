//! Describe the long handle traces without pasting them into the fixture.
use std::fmt::Write;

#[derive(Default)]
struct Trace {
    replies: Vec<String>,
    events: Vec<String>,
}

fn handle(i: usize) -> String {
    format!("queue_writer#{}", 9000 - i * 7)
}

impl Trace {
    fn create(&mut self, i: usize, failure: Option<&str>) {
        let reply = match failure {
            Some(reason) => reason.to_owned(),
            None => format!("created {{{}}}", handle(i)),
        };
        self.replies.push(format!("queue_writer_create -> {reply}"));
        self.events.push(format!(
            "queue_writer_create({}, 256, [7, 0, 0, 0]) -> {reply}",
            61 + i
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
        let mut trace = Trace::default();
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
