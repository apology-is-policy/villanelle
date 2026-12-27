//! Behaviors in the oracle ([E-Watch], [E-Begin], [E-Step] and [E-Settle] of
//! `docs/v2/core.md`, section 6.13). Each program runs twice: with a behavior
//! declared, and without, where it ends. So a run that is stuck is stuck by the
//! behavior alone, and one that ends does so although the behavior looks on.
//!
//! The checker accepts each program without its behavior, and refuses it with
//! one that some run breaks. `tests/behavior_rules.rs` has its rule.

use villanelle_v2::{check, load, script};

const HOST: &str = "\
extern control ping(n: u8) ■ {ok │ late} faults uses net.ping
contingent extern control mark(n: u8) ■ {done} uses log
extern async control wait(n: u8) ■ {ok │ late │ cancelled} uses clock
extern async control tick(n: u8) ■ {ok │ cancelled} faults uses clock
";

/// What the controls of these programs are made of: one that is called, one
/// that is awaited, run or spawned, and a boundary for each of its two bodies.
const OWN: &str = "\
control marks(n: u8) ■ {ok} uses log
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
async control job(n: u8) ■ {ok │ no} uses log
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ no
  ⊤ ▷ ■ ok
async control fails() ■ {ok} faults uses log
  ⊤ ▷ m : Δ mark(9) ▸ done
  ⊤ ▷ fault \"a member\"
boundary work() {
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ terminate
} contingency (why: string) {
  ⊤ ▷ terminate
}
boundary after() {
  ⊤ ▷ fault \"b\"
} contingency (why: string) {
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ terminate
}
";

/// The control `f`, with every effect of the host.
fn f(head: &str, body: &str) -> String {
    let uses = "net.ping, log, clock, console.write";
    format!("{HOST}{OWN}{head} f() ■ {{ok │ no}} faults uses {uses}\n{body}\n")
}

#[track_caller]
fn ends_so(code: &str, run: &str, end: &str) {
    let source = format!("{code}//! run {run} => {end}\n");
    let report = script::check(&source);
    assert_eq!(report.failures, Vec::<String>::new(), "{source}");
    // The erased semantics knows nothing of behaviors, and agrees.
    assert_eq!((report.runs, report.compared), (1, 1), "{source}");
}

fn verdict(source: &str) -> Result<check::CheckedProgram, check::Error> {
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    check::check(&program)
}

/// The run ends with `end` whether `behavior` is there or not. Another run may
/// break it, and that is the one reason to refuse the program.
#[track_caller]
fn keeps(code: &str, behavior: &str, run: &str, end: &str) {
    ends_so(code, run, end);
    let source = format!("{code}{behavior}\n");
    ends_so(&source, run, end);
    if let Err(error) = verdict(code) {
        panic!("refused without a behavior: {error}\n{code}");
    }
    if let Err(error) = verdict(&source) {
        assert_eq!(error.clause, "PL8", "{error}\n{source}");
    }
}

/// Without `behavior` the run ends with `end`. With it the run is stuck by
/// `clause` at a statement of the control `at`, and says `why`.
#[track_caller]
fn breaks(code: &str, behavior: &str, run: &str, end: &str, [clause, at, why]: [&str; 3]) {
    ends_so(code, run, end);
    let source = format!("{code}{behavior}\n//! run {run} => stuck X11 {clause}\n");
    let report = script::check(&source);
    assert_eq!(report.failures, Vec::<String>::new(), "{source}");
    let said: Vec<(&str, &str)> = report
        .stuck_details
        .iter()
        .flat_map(|(control, said)| said.iter().map(move |why| (&**control, &**why)))
        .collect();
    assert_eq!(said, [(at, why)], "{source}");
    let error = verdict(&source).expect_err("a run breaks it");
    // A policy can stand in the place of the behavior.
    assert!(matches!(error.clause, "PL8" | "PL6"), "{error}\n{source}");
}

const EMIT: &str = "⊤ ▷ text : string := \"a\"\n  ⊤ ▷ e : Δ emit(&text) ▸ done";

/// A set with one member of `job`, which exits with `ok`.
const SPAWN: &str = "⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()\n  ⊤ ▷ spawn job(1) into jobs";

/// Ends the set of [`SPAWN`].
const DRAIN: &str = "\
⊤ ▷ all : ↻ drain() {
    ⊤ ▷ n : Δ await next(jobs) ▸ ok │ no │ empty
    n.ok ∨ n.no ▷ ↑ drain()
    n.empty ▷ □ over
  } ▸ over";

/// [E-Begin]: an operation of the host, `emit` and `next` are stuck where they
/// begin in a state that has no line for them, and with the line the run ends.
#[test]
fn what_a_state_does_not_list_does_not_begin() {
    let sync = [
        ("emit", "emit ▸ done → on", EMIT, ""),
        (
            "mark",
            "mark ▸ done → on",
            "⊤ ▷ d : Δ mark(1) ▸ done",
            "mark -> done",
        ),
        (
            "ping",
            "ping ▸ ok → on",
            "⊤ ▷ kept := capture ping(1)\n  ⊤ ▷ d : Δ outcome(kept) ▸ ok │ late",
            "ping -> ok",
        ),
        (
            "wait",
            "wait ▸ ok → on",
            "⊤ ▷ d : Δ run wait(1) ▸ ok │ late │ cancelled",
            "wait -> ok",
        ),
    ];
    let awaiting = [
        (
            "wait",
            "wait ▸ ok → on",
            "⊤ ▷ d : Δ await wait(1) ▸ ok │ late │ cancelled",
            "wait -> ok",
        ),
        // The operands begin together, and one that loses began.
        (
            "tick",
            "wait ▸ ok → on tick ▸ ok → on",
            "⊤ ▷ d : Δ await first {
      a : wait(1) ▸ ok │ late
      b : tick(1) ▸ ok
    } ▸ cancelled",
            "wait -> ok",
        ),
    ];
    let sync = sync.map(|case| ("control", case));
    for (head, (operation, lines, form, answer)) in sync
        .into_iter()
        .chain(awaiting.map(|case| ("async control", case)))
    {
        let code = f(head, &format!("  {form}\n  ⊤ ▷ ■ ok"));
        let run = format!("f() with [{answer}]");
        let with = |lines: &str| format!("behavior f {{ on {{ {lines} ■ ok }} }}");
        keeps(&code, &with(lines), &run, "done ok");
        let without: Vec<&str> = lines.split_inclusive("→ on").collect();
        let without = without[..without.len() - 1].concat();
        let why = format!(
            "`{operation}` begins in the state `on` of the behavior of `f`, which does not list it"
        );
        breaks(
            &code,
            &with(&without),
            &run,
            "done ok",
            ["E-Begin", "f", &why],
        );
    }
}

/// [E-Begin]: `next` begins at its `await`, also in an `await first`, before
/// any member has had a turn.
#[test]
fn a_next_that_is_not_listed_does_not_begin() {
    let first = "\
⊤ ▷ d : Δ await first {
      a : wait(1) ▸ ok │ late
      b : next(jobs) ▸ ok │ no │ empty
    } ▸ cancelled";
    for (form, lines) in [("", ""), (first, "wait ▸ ok → on ")] {
        let body = format!("  {SPAWN}\n  {form}\n  {DRAIN}\n  ⊤ ▷ ■ ok");
        let code = f("async control", &body.replace("  \n", ""));
        let with =
            |next: &str| format!("behavior f {{ on {{ spawn job → on {lines}{next} ■ ok }} }}");
        let run = "f() with [mark -> done]";
        let listed = with("next job ▸ ok → on │ empty → on");
        keeps(&code, &listed, run, "done ok");
        let why =
            "`next job` begins in the state `on` of the behavior of `f`, which does not list it";
        breaks(&code, &with(""), run, "done ok", ["E-Begin", "f", why]);
    }
}

/// [E-Step]: each way in which an operation completes has to be listed. The
/// line has it, or it has all the others.
#[test]
fn an_operation_completes_as_its_line_lists() {
    let ping = "⊤ ▷ d : Δ ping(1) ▸ ok │ late";
    let wait = "⊤ ▷ d : Δ await wait(1) ▸ ok │ late │ cancelled";
    let tick = "⊤ ▷ d : Δ await tick(1) ▸ ok │ cancelled";
    let runs = "⊤ ▷ d : Δ run tick(1) ▸ ok │ cancelled";
    let first = "\
⊤ ▷ d : Δ await first {
      a : wait(1) ▸ ok │ late
      b : tick(1) ▸ ok
    } ▸ cancelled";
    const PING: &[&str] = &["ok", "late", "fault"];
    const WAIT: &[&str] = &["ok", "late", "cancelled"];
    const TICK: &[&str] = &["ok", "cancelled", "fault"];
    let cases = [
        ("control", "ping", PING, ping, ""),
        ("async control", "wait", WAIT, wait, ""),
        ("async control", "tick", TICK, tick, ""),
        ("control", "tick", TICK, runs, ""),
        ("async control", "wait", &WAIT[..2], first, "tick ▸ ok → on"),
    ];
    for (head, operation, ways, form, more) in cases {
        let code = f(head, &format!("  {form}\n  ⊤ ▷ ■ ok"));
        for with in ways {
            let line = |keep: &dyn Fn(&str) -> bool| {
                let kept = ways.iter().filter(|way| keep(way));
                let steps: Vec<String> = kept.map(|way| format!("{way} → on")).collect();
                let line = format!("{operation} ▸ {}", steps.join(" │ "));
                format!("behavior f {{ on {{ {line} {more} ■ ok }} }}")
            };
            let (answer, end) = match *with {
                "fault" => ("fault \"x\"".to_string(), "faulted \"x\""),
                with => (with.to_string(), "done ok"),
            };
            let run = format!("f() with [{operation} -> {answer}]");
            keeps(&code, &line(&|way| way == *with), &run, end);
            let why = format!(
                "`{operation}` completes with `{with}` in the state `on` of the behavior of `f`, which does not list it"
            );
            breaks(
                &code,
                &line(&|way| way != *with),
                &run,
                end,
                ["E-Step", "f", &why],
            );
        }
    }
}

/// [E-Step]: a line leads to the state that follows, and `spawn`, `cancel` and
/// `next` have lines as operations do.
#[test]
fn a_line_leads_to_the_state_that_follows() {
    let body =
        format!("  {SPAWN}\n  ⊤ ▷ cancel jobs\n  {DRAIN}\n  ⊤ ▷ d : Δ mark(2) ▸ done\n  ⊤ ▷ ■ ok");
    let code = f("async control", &body);
    let run = "f() with [mark -> done; mark -> done]";
    let behavior = "\
behavior f {
  start { spawn job → running }
  running { cancel job → ending }
  ending { next job ▸ ok → ending │ no → ending │ empty → ended }
  ended { mark ▸ done → over }
  over { ■ ok }
}";
    keeps(&code, behavior, run, "done ok");
    let cases = [
        // The line is there, and leads to a state that lacks the next one.
        (
            "{ spawn job → running }",
            "{ spawn job → start }",
            "E-Step",
            "`cancel job`",
            "start",
        ),
        (
            "{ cancel job → ending }",
            "{ cancel job → running }",
            "E-Begin",
            "`next job` begins",
            "running",
        ),
        (
            "{ spawn job → running }",
            "{}",
            "E-Step",
            "`spawn job`",
            "start",
        ),
        (
            "{ cancel job → ending }",
            "{}",
            "E-Step",
            "`cancel job`",
            "running",
        ),
        (
            "ok → ending │ ",
            "",
            "E-Step",
            "`next job` completes with `ok`",
            "ending",
        ),
        (
            " │ empty → ended",
            "",
            "E-Step",
            "`next job` completes with `empty`",
            "ending",
        ),
        (
            "empty → ended",
            "empty → ending",
            "E-Begin",
            "`mark` begins",
            "ending",
        ),
    ];
    for (old, new, clause, what, state) in cases {
        assert!(behavior.contains(old), "{old}");
        let why =
            format!("{what} in the state `{state}` of the behavior of `f`, which does not list it");
        let other = behavior.replacen(old, new, 1);
        breaks(&code, &other, run, "done ok", [clause, "f", &why]);
    }
}

/// [E-Watch]: a behavior sees what is done under its control in the same
/// thread, through calls, runs, awaits and boundaries, and not the controls
/// themselves.
#[test]
fn a_behavior_sees_its_thread() {
    let places = [
        (
            "control",
            "⊤ ▷ d : Δ marks(1) ▸ ok",
            "marks",
            "mark -> done",
        ),
        (
            "control",
            "⊤ ▷ d : Δ run job(1) ▸ ok │ no",
            "job",
            "mark -> done",
        ),
        (
            "async control",
            "⊤ ▷ d : Δ await job(1) ▸ ok │ no",
            "job",
            "mark -> done",
        ),
        ("control", "⊤ ▷ supervise work()", "work", "mark -> done"),
        ("control", "⊤ ▷ supervise after()", "after", "mark -> done"),
        (
            "control",
            "⊤ ▷ b : boundary {\n    ⊤ ▷ fault \"b\"\n  } contingency (m: string) {\n    ⊤ ▷ d : Δ mark(2) ▸ done\n    ⊤ ▷ escalate\n  }",
            "f",
            "mark -> done",
        ),
    ];
    for (head, form, at, answer) in places {
        let code = f(head, &format!("  {form}\n  ⊤ ▷ ■ ok"));
        let run = format!("f() with [{answer}]");
        let end = if form.contains("escalate") {
            "faulted \"b\""
        } else {
            "done ok"
        };
        keeps(
            &code,
            "behavior f { on { mark ▸ done → off } off { ■ ok } }",
            &run,
            end,
        );
        let why = "`mark` begins in the state `on` of the behavior of `f`, which does not list it";
        breaks(
            &code,
            "behavior f { on { ■ ok } }",
            &run,
            end,
            ["E-Begin", at, why],
        );
    }
}

/// [E-Watch]: what a member does is the matter of its own behavior, each run
/// of it from the first state on. That of its owner does not see it.
#[test]
fn a_behavior_does_not_see_a_member() {
    let two = "⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()\n  ⊤ ▷ spawn job(1) into jobs\n  ⊤ ▷ spawn job(0) into jobs";
    let code = f("async control", &format!("  {two}\n  {DRAIN}\n  ⊤ ▷ ■ ok"));
    let run = "f() with [mark -> done; mark -> done]";
    let owner =
        "behavior f { on { spawn job → on next job ▸ ok → on │ no → on │ empty → on ■ ok } }";
    keeps(&code, owner, run, "done ok");
    let once = "behavior job { fresh { mark ▸ done → marked } marked { ■ ok ■ no } }";
    keeps(&code, &format!("{owner}\n{once}"), run, "done ok");
    let why = "`mark` begins in the state `on` of the behavior of `job`, which does not list it";
    breaks(
        &code,
        "behavior job { on { ■ ok ■ no } }",
        run,
        "done ok",
        ["E-Begin", "job", why],
    );
    // A policy of the owner sees both.
    let why = "`mark` begins in the state `marked` of the policy `once` of `f`, which forbids it";
    let policy = "policy once { fresh { mark ▸ done → marked } marked { mark → ⊥ } }\nrequire f satisfies once";
    breaks(&code, policy, run, "done ok", ["E-Begin", "job", why]);
}

/// [E-Watch]: a run that a member starts belongs to the thread of the member,
/// and not to that of the owner around it.
#[test]
fn a_run_of_a_member_belongs_to_the_member() {
    let code = f(
        "async control",
        "  ⊤ ▷ ~others : tasks⟨lead⟩ := tasks⟨lead⟩()
  ⊤ ▷ spawn lead() into others
  ⊤ ▷ a : Δ await next(others) ▸ ok │ empty
  ⊤ ▷ b : Δ await next(others) ▸ ok │ empty
  b.ok ▷ ⊥
  ⊤ ▷ ■ ok",
    );
    let code = format!(
        "{code}\
control begins() ■ {{ok}} uses log
  ⊤ ▷ d : Δ run job(1) ▸ ok │ no
  ⊤ ▷ ■ ok
async control lead() ■ {{ok}} uses log
  ⊤ ▷ d : Δ begins() ▸ ok
  ⊤ ▷ ■ ok
"
    );
    let run = "f() with [mark -> done]";
    let owner = "behavior f { on { spawn lead → on next lead ▸ ok → on │ empty → on ■ ok } }";
    keeps(&code, owner, run, "done ok");
    keeps(
        &code,
        "behavior lead { on { mark ▸ done → on ■ ok } }",
        run,
        "done ok",
    );
    let why = "`mark` begins in the state `on` of the behavior of `lead`, which does not list it";
    breaks(
        &code,
        "behavior lead { on { ■ ok } }",
        run,
        "done ok",
        ["E-Begin", "job", why],
    );
}

/// [E-Watch]: each activation has a state of its own, one that is called too.
#[test]
fn a_behavior_belongs_to_one_run_of_its_control() {
    let twice = "  ⊤ ▷ a : Δ marks(1) ▸ ok\n  ⊤ ▷ b : Δ marks(2) ▸ ok\n  ⊤ ▷ ■ ok";
    let code = f("control", twice);
    let run = "f() with [mark -> done; mark -> done]";
    let once = |of: &str| {
        format!("behavior {of} {{ fresh {{ mark ▸ done → marked }} marked {{ ■ ok }} }}")
    };
    keeps(&code, &once("marks"), run, "done ok");
    let why = "`mark` begins in the state `marked` of the behavior of `f`, which does not list it";
    breaks(&code, &once("f"), run, "done ok", ["E-Begin", "marks", why]);
}

/// [E-Step]: where `await first` selects its own `cancelled`, the operations of
/// the host in it take their steps in written order. A `next` takes none.
#[test]
fn a_next_in_await_first_is_not_cancelled() {
    let member = "\
async control waits() ■ {ok │ no} uses clock
  ⊤ ▷ w : Δ await wait(7) ▸ ok │ late │ cancelled
  ⊤ ▷ ■ ok
";
    let form = "\
⊤ ▷ d : Δ await first {
      a : wait(1) ▸ ok │ late
      n : next(others) ▸ ok │ no │ empty
      b : tick(1) ▸ ok
    } ▸ cancelled";
    let code = f(
        "async control",
        &format!(
            "  ⊤ ▷ ~others : tasks⟨waits⟩ := tasks⟨waits⟩()
  ⊤ ▷ spawn waits() into others
  {form}
  ⊤ ▷ all : ↻ drain() {{
    ¬n.empty ▷ m : Δ await next(others) ▸ ok │ no │ empty
    n.empty ∨ m.empty ▷ □ over
    ⊤ ▷ ↑ drain()
  }} ▸ over
  ⊤ ▷ ■ ok"
        ),
    );
    let code = format!("{code}{member}");
    let behavior = "\
behavior f {
  start { spawn waits → waiting }
  waiting {
    wait ▸ cancelled → between
    next waits ▸ ok → ending
    tick ▸ ok → ending
  }
  between { tick ▸ cancelled → ending }
  ending { next waits ▸ ok → ending │ empty → over }
  over { ■ ok }
}";
    let run = "f() with [wait -> cancelled; wait -> ok] waiting [0, 0]";
    keeps(&code, behavior, run, "done ok");
    let other = behavior.replace("tick ▸ cancelled → ending", "tick ▸ ok → ending");
    let why = "`tick` completes with `cancelled` in the state `between` of the behavior of `f`, which does not list it";
    breaks(&code, &other, run, "done ok", ["E-Step", "f", why]);
    // The member is done first, and `next` is what completes.
    let run = "f() with [wait -> ok] waiting [2]";
    keeps(&code, behavior, run, "done ok");
    let other = behavior.replacen("next waits ▸ ok → ending", "next waits ▸ no → ending", 1);
    let why = "`next waits` completes with `ok` in the state `waiting` of the behavior of `f`, which does not list it";
    breaks(&code, &other, run, "done ok", ["E-Step", "f", why]);
}

/// [E-Step]: the fault of a member is no completion of the `next` at which it
/// arrives. An end that is no exit asks nothing ([E-Settle]).
#[test]
fn the_fault_of_a_member_is_no_step() {
    let code = f(
        "async control",
        "  ⊤ ▷ ~others : tasks⟨fails⟩ := tasks⟨fails⟩()
  ⊤ ▷ spawn fails() into others
  ⊤ ▷ a : Δ await next(others) ▸ ok │ empty
  ⊤ ▷ b : Δ await next(others) ▸ ok │ empty
  b.ok ▷ ⊥
  ⊤ ▷ ■ ok",
    );
    keeps(
        &code,
        "behavior f { on { spawn fails → on next fails ▸ empty → off } off {} }",
        "f() with [mark -> done]",
        "faulted \"a member\"",
    );
}

/// [E-Settle]: an exit has to be listed in the state in which it is taken.
#[test]
fn an_exit_that_is_not_listed_is_stuck() {
    let code = f(
        "control",
        "  ⊤ ▷ d : Δ ping(1) ▸ ok │ late\n  d.ok ▷ ■ ok\n  d.late ▷ ■ no",
    );
    let behavior = "behavior f { on { ping ▸ ok → good │ late → bad │ fault → over } good { ■ ok } bad { ■ no } over {} }";
    for (answer, end) in [
        ("ok", "done ok"),
        ("late", "done no"),
        ("fault \"x\"", "faulted \"x\""),
    ] {
        keeps(
            &code,
            behavior,
            &format!("f() with [ping -> {answer}]"),
            end,
        );
    }
    let other = behavior.replace("good { ■ ok }", "good { ■ no }");
    let why =
        "`f` exits with `ok` in the state `good` of the behavior of `f`, which does not list it";
    breaks(
        &code,
        &other,
        "f() with [ping -> ok]",
        "done ok",
        ["E-Settle", "f", why],
    );
}
