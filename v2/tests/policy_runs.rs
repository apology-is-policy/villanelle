//! Policies in the oracle ([E-Watch], [E-Begin], [E-Step] and [E-Settle] of
//! `docs/v2/core.md`, section 6.13). Each program runs twice: with its policy
//! in force, and without, where it ends. So a run that is stuck is stuck by
//! the policy alone, and one that ends does so although the policy looks on.
//!
//! The checker accepts each program without its policy, and refuses it with a
//! policy that some run breaks. `tests/policy_rules.rs` has its rules one by
//! one.

use villanelle_v2::{check, load, script};

/// What the host of these programs offers.
const HOST: &str = "\
extern resource link on fault release
extern control dial(host: u8) ■ {up {to: link} │ down} uses net.open
extern control read(from: &~link) ■ {some │ closed} faults uses net.read
extern control peek(from: &link) ■ {ready │ quiet} uses net.read
extern control send(to: link) ■ {sent {back: link} │ lost} faults uses net.write
extern control splice(from: &~link, to: &~link) ■ {done} uses net.read, net.write
extern control hang_up(which: link) ■ {done} uses net.close
extern control ping(n: u8) ⊢ n > 0 ■ {ok │ late} faults uses net.ping
contingent extern control mark(n: u8) ■ {done} uses log
extern async control wait(n: u8) ■ {ok │ late │ cancelled} uses clock
extern async control tick(n: u8) ■ {ok │ cancelled} faults uses clock
extern async control steady(n: u8) ■ {ok} faults uses clock
extern async control deliver(to: link) ■ {ok │ cancelled} uses net.write
extern async control pull(from: &~link) ■ {got │ cancelled} faults uses net.read
";

/// The host, and `code` with `force` in it: `require f satisfies p`, or `keeps p`,
/// which the resource of the host has then.
fn with(force: &str, code: &str) -> String {
    if force.starts_with("keeps ") {
        let resource = "extern resource link ";
        let kept = format!("{resource}{force} ");
        return format!("{}{code}\n", HOST.replacen(resource, &kept, 1));
    }
    format!("{HOST}{code}\n{force}\n")
}

/// `source` without the lines of the host.
fn own(source: &str) -> String {
    let lines = source.lines().skip(HOST.lines().count());
    lines.collect::<Vec<_>>().join("\n")
}

/// The run is [`stuck`] for `force` alone, and the checker refuses the program
/// for it.
#[track_caller]
fn breaks(force: &str, code: &str, run: &str, end: &str, clause: &str, at: &str, why: &str) {
    stuck(force, code, run, end, clause, at, why);
    if let Err(error) = verdict("", code) {
        panic!("refused without a policy: {error}\n{code}");
    }
    let error = verdict(force, code).expect_err("a run breaks the policy");
    assert_eq!(error.clause, "PL6", "{error}\n{code}");
}

fn verdict(force: &str, code: &str) -> Result<check::CheckedProgram, check::Error> {
    let source = with(force, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{}", own(&source)));
    check::check(&program)
}

/// Without `force` the run ends with `end`. With it the run is stuck by
/// `clause` at a statement of the control `at`, and says `why`.
#[track_caller]
fn stuck(force: &str, code: &str, run: &str, end: &str, clause: &str, at: &str, why: &str) {
    ends_so("", code, run, end);
    let source = format!("{}//! run {run} => stuck X11 {clause}\n", with(force, code));
    let report = script::check(&source);
    assert_eq!(report.failures, Vec::<String>::new(), "{}", own(&source));
    let said: Vec<(&str, &str)> = report
        .stuck_details
        .iter()
        .flat_map(|(control, said)| said.iter().map(move |why| (&**control, &**why)))
        .collect();
    assert_eq!(said, [(at, why)], "{}", own(&source));
}

/// The run ends with `end` whether `force` is there or not.
#[track_caller]
fn ends(force: &str, code: &str, run: &str, end: &str) {
    ends_so("", code, run, end);
    ends_so(force, code, run, end);
    // Another run may break the policy, and that is the one reason to refuse a
    // program that is accepted without it.
    if verdict("", code).is_ok()
        && let Err(error) = verdict(force, code)
    {
        assert_eq!(error.clause, "PL6", "{error}\n{code}");
    }
}

#[track_caller]
fn ends_so(force: &str, code: &str, run: &str, end: &str) {
    let source = format!("{}//! run {run} => {end}\n", with(force, code));
    let report = script::check(&source);
    assert_eq!(report.failures, Vec::<String>::new(), "{}", own(&source));
    // The erased semantics knows nothing of policies, and agrees.
    assert_eq!((report.runs, report.compared), (1, 1), "{}", own(&source));
}

/// A control `f` whose body is `body`, with every effect and with `faults`.
fn f(head: &str, body: &str) -> String {
    let uses = "net.open, net.read, net.write, net.close, net.ping, log, clock, console.write";
    format!("{head} f() ■ {{ok │ no}} faults uses {uses}\n{body}\n")
}

/// `emit`, which reads a text where it stands.
const EMIT: &str = "⊤ ▷ text : string := \"a\"\n  ⊤ ▷ e : Δ emit(&text) ▸ done";

/// A control without `async` that runs an operation, for a task to call.
const RUNS: &str = "\
control runs_wait() ■ {ok} uses clock
  ⊤ ▷ d : Δ run wait(1) ▸ ok │ late │ cancelled
  ⊤ ▷ ■ ok
control runs_tick() ■ {ok} faults uses clock
  ⊤ ▷ d : Δ run tick(1) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
";

/// The control whose statement `form` begins the operation: `f`, or the one of
/// [`RUNS`] that it calls.
fn called_in(form: &str) -> &'static str {
    let runs = ["runs_wait", "runs_tick"].into_iter();
    let mut called = runs.filter(|name| form.contains(name));
    called.next().unwrap_or("f")
}

/// Ends a set `jobs` whose members exit with `ok`.
const DRAIN: &str = "\
  ⊤ ▷ all : ↻ drain() {
    ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
    n.ok ▷ ↑ drain()
    n.empty ▷ □ over
  } ▸ over
  ⊤ ▷ ■ ok";

/// [E-Begin]: every form that names an operation asks before the operation
/// has done anything. The trace is empty.
#[test]
fn a_forbidden_operation_does_not_begin() {
    let sync = [
        ("emit", "", EMIT, ""),
        ("mark", "", "⊤ ▷ d : Δ mark(1) ▸ done", "mark -> done"),
        (
            "ping",
            "",
            "⊤ ▷ kept := capture ping(1)\n  ⊤ ▷ d : Δ outcome(kept) ▸ ok │ late",
            "ping -> ok",
        ),
        (
            "g",
            "control g() ■ {ok}\n  ⊤ ▷ ■ ok\n",
            "⊤ ▷ d : Δ g() ▸ ok",
            "",
        ),
        (
            "wait",
            "",
            "⊤ ▷ d : Δ run wait(1) ▸ ok │ late │ cancelled",
            "wait -> ok",
        ),
        (
            "h",
            "async control h() ■ {ok}\n  ⊤ ▷ ■ ok\n",
            "⊤ ▷ d : Δ run h() ▸ ok",
            "",
        ),
    ];
    for (operation, more, statement, answer) in sync {
        let code = format!(
            "{more}{}policy p {{ on {{ {operation} → ⊥ }} }}",
            f("control", &format!("  {statement}\n  ⊤ ▷ ■ ok"))
        );
        let run = format!("f() with [{answer}]");
        begins(operation, &code, &run);
    }
    let awaiting = [
        (
            "wait",
            "⊤ ▷ d : Δ await wait(1) ▸ ok │ late │ cancelled\n  ⊤ ▷ ■ ok".to_string(),
            "f() with [wait -> ok]",
        ),
        (
            "h",
            "⊤ ▷ d : Δ await h() ▸ ok\n  ⊤ ▷ ■ ok".to_string(),
            "f()",
        ),
        (
            "h",
            format!("⊤ ▷ ~jobs : tasks⟨h⟩ := tasks⟨h⟩()\n  ⊤ ▷ spawn h() into jobs\n{DRAIN}"),
            "f()",
        ),
        (
            "tick",
            "⊤ ▷ d : Δ await first {
      a : wait(1) ▸ ok │ late
      b : tick(1) ▸ ok
    } ▸ cancelled
  ⊤ ▷ ■ ok"
                .to_string(),
            "f() with [wait -> ok]",
        ),
    ];
    for (operation, statements, run) in awaiting {
        let code = format!(
            "async control h() ■ {{ok}}\n  ⊤ ▷ ■ ok\n{}policy p {{ on {{ {operation} → ⊥ }} }}",
            f("async control", &format!("  {statements}"))
        );
        begins(operation, &code, run);
    }
}

/// `operation` is stuck where it begins, and nothing has happened.
#[track_caller]
fn begins(operation: &str, code: &str, run: &str) {
    let force = "require f satisfies p";
    let why = format!(
        "`{operation}` begins in the state `on` of the policy `p` of `f`, which forbids it"
    );
    breaks(force, code, run, "done ok", "E-Begin", "f", &why);
    let source = format!(
        "{}//! run {run} => stuck X11 E-Begin trace []\n",
        with(force, code)
    );
    assert_eq!(script::check(&source).failures, Vec::<String>::new());
}

/// [E-Begin]: an awaited operation begins although the task is cancelled and
/// the host is not asked.
#[test]
fn an_operation_begins_in_a_cancelled_task() {
    let forms = [
        "⊤ ▷ d : Δ await wait(1) ▸ ok │ late │ cancelled",
        "⊤ ▷ d : Δ runs_wait() ▸ ok",
        "⊤ ▷ d : Δ await first { a : wait(1) ▸ ok │ late } ▸ cancelled",
    ];
    for form in forms {
        let body = format!("  ⊤ ▷ s : Δ await steady(1) ▸ ok\n  {form}\n  ⊤ ▷ ■ ok");
        let code = format!(
            "{RUNS}{}policy p {{ on {{ wait → ⊥ }} }}",
            f("async control", &body)
        );
        breaks(
            "require f satisfies p",
            &code,
            "f() with [steady -> ok] cancel_at 1",
            "done ok trace [steady(1) -> ok]",
            "E-Begin",
            called_in(form),
            "`wait` begins in the state `on` of the policy `p` of `f`, which forbids it",
        );
    }
}

/// [E-Begin]: the precondition is asked first.
#[test]
fn a_precondition_is_asked_before_the_policy() {
    let forms = [
        ("ping", "ping(0) ▸ ok │ late", "E-Extern"),
        ("g", "g(0) ▸ ok", "E-Call"),
        ("k", "run k(0) ▸ ok", "E-Call"),
    ];
    for (operation, form, clause) in forms {
        let code = format!(
            "control g(n: u8) ⊢ n > 0 ■ {{ok}}\n  ⊤ ▷ ■ ok
async control k(n: u8) ⊢ n > 0 ■ {{ok}}\n  ⊤ ▷ ■ ok
{}policy p {{ on {{ {operation} → ⊥ }} }}",
            f("control", &format!("  ⊤ ▷ d : Δ {form}\n  ⊤ ▷ ■ ok"))
        );
        for force in ["", "require f satisfies p"] {
            let source = format!("{}//! run f() => stuck X7 {clause}\n", with(force, &code));
            let report = script::check(&source);
            assert_eq!(report.failures, Vec::<String>::new(), "{}", own(&source));
        }
    }
}

/// A line of `operation` whose alternatives `all` lead back, but for `with`.
fn only(operation: &str, all: &[&str], with: &str) -> String {
    let steps: Vec<String> = all
        .iter()
        .map(|name| format!("{name} → {}", if *name == with { "⊥" } else { "on" }))
        .collect();
    format!(
        "policy p {{ on {{ {operation} ▸ {} }} }}",
        steps.join(" │ ")
    )
}

/// An operation, its alternatives, the form, the run, its end, and the
/// alternative with which the operation completes.
type Completes = (
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// [E-Step]: each way in which an operation completes is a step. Where the
/// line of that alternative leads to `⊥` the run is stuck, and where the
/// lines of all the others do the run ends.
#[test]
fn every_completion_is_a_step() {
    const PING: &[&str] = &["ok", "late", "fault"];
    const WAIT: &[&str] = &["ok", "late", "cancelled"];
    const TICK: &[&str] = &["ok", "cancelled", "fault"];
    const OWN: &[&str] = &["ok", "no", "fault"];
    let own = "\
control g(n: u8) ■ {ok │ no} faults
  ⊤ ▷ a : ? n = 1
  a.true ▷ ■ ok
  ⊤ ▷ b : ? n = 2
  b.true ▷ ■ no
  ⊤ ▷ fault \"g\"
async control h(n: u8) ■ {ok │ no} faults
  ⊤ ▷ a : ? n = 1
  a.true ▷ ■ ok
  ⊤ ▷ b : ? n = 2
  b.true ▷ ■ no
  ⊤ ▷ fault \"h\"
";
    let ping = "⊤ ▷ d : Δ ping(1) ▸ ok │ late";
    let wait = "⊤ ▷ d : Δ await wait(1) ▸ ok │ late │ cancelled";
    let tick = "⊤ ▷ d : Δ await tick(1) ▸ ok │ cancelled";
    let runs = "⊤ ▷ d : Δ run tick(1) ▸ ok │ cancelled";
    let first = "⊤ ▷ d : Δ await first { a : tick(1) ▸ ok } ▸ cancelled";
    let cases: &[Completes] = &[
        ("emit", &["done"], EMIT, "f()", "done ok", "done"),
        ("ping", PING, ping, "f() with [ping -> ok]", "done ok", "ok"),
        (
            "ping",
            PING,
            ping,
            "f() with [ping -> late]",
            "done ok",
            "late",
        ),
        (
            "ping",
            PING,
            ping,
            "f() with [ping -> fault \"x\"]",
            "faulted \"x\"",
            "fault",
        ),
        (
            "ping",
            PING,
            "⊤ ▷ kept := capture ping(1)\n  ⊤ ▷ d : Δ outcome(kept) ▸ ok │ late",
            "f() with [ping -> late]",
            "done ok",
            "late",
        ),
        ("g", OWN, "⊤ ▷ d : Δ g(1) ▸ ok │ no", "f()", "done ok", "ok"),
        ("g", OWN, "⊤ ▷ d : Δ g(2) ▸ ok │ no", "f()", "done ok", "no"),
        (
            "g",
            OWN,
            "⊤ ▷ d : Δ g(3) ▸ ok │ no",
            "f()",
            "faulted \"g\"",
            "fault",
        ),
        (
            "h",
            OWN,
            "⊤ ▷ d : Δ await h(2) ▸ ok │ no",
            "f()",
            "done ok",
            "no",
        ),
        (
            "h",
            OWN,
            "⊤ ▷ d : Δ await h(3) ▸ ok │ no",
            "f()",
            "faulted \"h\"",
            "fault",
        ),
        (
            "h",
            OWN,
            "⊤ ▷ d : Δ run h(2) ▸ ok │ no",
            "f()",
            "done ok",
            "no",
        ),
        (
            "h",
            OWN,
            "⊤ ▷ d : Δ run h(3) ▸ ok │ no",
            "f()",
            "faulted \"h\"",
            "fault",
        ),
        (
            "wait",
            WAIT,
            wait,
            "f() with [wait -> late]",
            "done ok",
            "late",
        ),
        // The host answers `cancelled` by itself, withdraws the operation at
        // the first turn, or is not asked by a task that is cancelled.
        (
            "wait",
            WAIT,
            wait,
            "f() with [wait -> cancelled]",
            "done ok",
            "cancelled",
        ),
        (
            "wait",
            WAIT,
            wait,
            "f() cancel_at 1",
            "done ok trace []",
            "cancelled",
        ),
        (
            "tick",
            TICK,
            "⊤ ▷ s : Δ await steady(1) ▸ ok\n  ⊤ ▷ d : Δ await tick(1) ▸ ok │ cancelled",
            "f() with [steady -> ok] cancel_at 1",
            "done ok trace [steady(1) -> ok]",
            "cancelled",
        ),
        (
            "tick",
            TICK,
            tick,
            "f() with [tick -> fault \"x\"]",
            "faulted \"x\"",
            "fault",
        ),
        ("tick", TICK, runs, "f() with [tick -> ok]", "done ok", "ok"),
        (
            "tick",
            TICK,
            runs,
            "f() with [tick -> fault \"x\"]",
            "faulted \"x\"",
            "fault",
        ),
        (
            "tick",
            TICK,
            runs,
            "f() cancel_at 1",
            "done ok trace []",
            "cancelled",
        ),
        (
            "tick",
            TICK,
            "⊤ ▷ s : Δ await steady(1) ▸ ok\n  ⊤ ▷ d : Δ runs_tick() ▸ ok",
            "f() with [steady -> ok] cancel_at 1",
            "done ok trace [steady(1) -> ok]",
            "cancelled",
        ),
        (
            "tick",
            TICK,
            first,
            "f() with [tick -> ok]",
            "done ok",
            "ok",
        ),
        (
            "tick",
            TICK,
            first,
            "f() with [tick -> fault \"x\"]",
            "faulted \"x\"",
            "fault",
        ),
        (
            "tick",
            TICK,
            first,
            "f() with [tick -> cancelled]",
            "done ok",
            "cancelled",
        ),
        (
            "tick",
            TICK,
            first,
            "f() cancel_at 1",
            "done ok trace []",
            "cancelled",
        ),
    ];
    for (operation, all, form, run, end, with) in cases {
        let body = format!("  {form}\n  ⊤ ▷ ■ ok");
        // Only a control without `async` can `run`.
        let head = if form.contains("Δ run ") {
            "control"
        } else {
            "async control"
        };
        let code = format!("{own}{RUNS}{}", f(head, &body));
        let force = "require f satisfies p";
        breaks(
            force,
            &format!("{code}{}", only(operation, all, with)),
            run,
            end,
            "E-Step",
            called_in(form),
            &format!(
                "`{operation}` completes with `{with}` in the state `on` of the policy `p` of `f`, which leads to `⊥`"
            ),
        );
        for other in all.iter().filter(|other| *other != with) {
            let policy = only(operation, all, other);
            ends(force, &format!("{code}{policy}"), run, end);
        }
    }
}

/// A policy that allows one `mark`.
const ONCE: &str = "\
policy once {
  fresh { mark ▸ done → spent }
  spent { mark → ⊥ }
}";

const SECOND: &str =
    "`mark` begins in the state `spent` of the policy `once` of `f`, which forbids it";

/// [E-Watch]: a policy of `f` sees what is on the stack above `f`, through
/// the runs and the task sets that begin there.
#[test]
fn a_policy_sees_everything_under_its_control() {
    let under = "\
contingent control one() ■ {ok} uses log
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ ■ ok
contingent control deep() ■ {ok} uses log
  ⊤ ▷ o : Δ one() ▸ ok
  ⊤ ▷ ■ ok
async control job() ■ {ok} uses log
  ⊤ ▷ o : Δ deep() ▸ ok
  ⊤ ▷ ■ ok
async control lead() ■ {ok} uses log
  ⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
  ⊤ ▷ spawn job() into jobs
  ⊤ ▷ all : ↻ drain() {
    ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
    n.ok ▷ ↑ drain()
    n.empty ▷ □ over
  } ▸ over
  ⊤ ▷ ■ ok
boundary body() {
  ⊤ ▷ o : Δ deep() ▸ ok
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
boundary after() {
  ⊤ ▷ fault \"b\"
} contingency (m: string) {
  ⊤ ▷ o : Δ deep() ▸ ok
  ⊤ ▷ terminate
}
";
    // Where the second `mark` is, and the control in which it stands.
    let places = [
        ("⊤ ▷ d : Δ mark(2) ▸ done", "f"),
        ("⊤ ▷ d : Δ one() ▸ ok", "one"),
        ("⊤ ▷ d : Δ deep() ▸ ok", "one"),
        ("⊤ ▷ d : Δ run job() ▸ ok", "one"),
        ("⊤ ▷ d : Δ run lead() ▸ ok", "one"),
        ("⊤ ▷ supervise body()", "one"),
        ("⊤ ▷ supervise after()", "one"),
        (
            "⊤ ▷ b : boundary {
    ⊤ ▷ d : Δ mark(2) ▸ done
  } contingency (m: string) {
    ⊤ ▷ escalate
  }",
            "f",
        ),
        (
            "⊤ ▷ b : boundary {
    ⊤ ▷ fault \"b\"
  } contingency (m: string) {
    ⊤ ▷ d : Δ mark(2) ▸ done
    ⊤ ▷ terminate 3
  }",
            "f",
        ),
        (
            "⊤ ▷ l : ↻ go(i: u8 := 0) {
    ⊤ ▷ d : Δ mark(2) ▸ done
    ⊤ ▷ □ over
  } ▸ over",
            "f",
        ),
    ];
    for (place, at) in places {
        let body = format!("  ⊤ ▷ first : Δ mark(1) ▸ done\n  {place}\n  ⊤ ▷ ■ ok");
        let code = format!("{under}{}{ONCE}", f("control", &body));
        let end = if place.contains("terminate 3") {
            "terminated 3"
        } else {
            "done ok"
        };
        breaks(
            "require f satisfies once",
            &code,
            "f() with [mark -> done; mark -> done]",
            end,
            "E-Begin",
            at,
            SECOND,
        );
    }
}

/// [E-Watch]: each activation has a state of its own, from the first one on.
/// One policy at the control around them sees both.
#[test]
fn a_policy_belongs_to_one_run_of_its_control() {
    let code = |head: &str, body: &str| {
        format!(
            "\
control serve() ■ {{ok}} uses log
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ ■ ok
async control job() ■ {{ok}} faults uses log, clock
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ s : Δ await steady(1) ▸ ok
  ⊤ ▷ ■ ok
{}{ONCE}",
            f(head, body)
        )
    };
    let one_by_one = "  ⊤ ▷ a : Δ serve() ▸ ok\n  ⊤ ▷ b : Δ serve() ▸ ok\n  ⊤ ▷ ■ ok";
    let side_by_side = format!(
        "  ⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()\n  ⊤ ▷ spawn job() into jobs\n  ⊤ ▷ spawn job() into jobs\n{DRAIN}"
    );
    let two = "f() with [mark -> done; mark -> done; steady -> ok; steady -> ok]";
    let cases = [
        ("control", one_by_one, "serve"),
        ("async control", &side_by_side, "job"),
    ];
    for (head, body, of) in cases {
        let code = code(head, body);
        let run = if of == "serve" {
            "f() with [mark -> done; mark -> done]"
        } else {
            two
        };
        ends(
            &format!("require {of} satisfies once"),
            &code,
            run,
            "done ok",
        );
        breaks(
            "require f satisfies once",
            &code,
            run,
            "done ok",
            "E-Begin",
            of,
            SECOND,
        );
    }
}

/// [E-Watch]: an activation of a recursive control is seen by those below it,
/// and does not see its own completion.
#[test]
fn a_policy_sees_the_runs_above_and_not_its_own_end() {
    let code = "\
control down(n: u8) ■ {ok} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ d : Δ down(n - 1) ▸ ok
  ⊤ ▷ ■ ok
policy one_mark {
  fresh { mark ▸ done → spent }
  spent { mark → ⊥ }
}
policy flat { on { down → ⊥ } }";
    ends(
        "require down satisfies one_mark",
        code,
        "down(1) with [mark -> done]",
        "done ok",
    );
    breaks(
        "require down satisfies one_mark",
        code,
        "down(2) with [mark -> done; mark -> done]",
        "done ok",
        "E-Begin",
        "down",
        "`mark` begins in the state `spent` of the policy `one_mark` of `down`, which forbids it",
    );
    ends("require down satisfies flat", code, "down(0)", "done ok");
    breaks(
        "require down satisfies flat",
        code,
        "down(1) with [mark -> done]",
        "done ok",
        "E-Begin",
        "down",
        "`down` begins in the state `on` of the policy `flat` of `down`, which forbids it",
    );
}

/// [E-Watch]: a policy of one member does not see what another does.
#[test]
fn a_policy_does_not_see_the_task_beside() {
    let code = format!(
        "\
async control marks() ■ {{ok}} uses log
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ ■ ok
async control waits() ■ {{ok}} uses log, clock
  ⊤ ▷ a : Δ await steady(1) ▸ ok
  ⊤ ▷ b : Δ await steady(2) ▸ ok
  ⊤ ▷ ■ ok
{}policy silent {{ on {{ mark → ⊥ marks → ⊥ }} }}",
        f(
            "async control",
            "  ⊤ ▷ ~jobs : tasks⟨marks⟩ := tasks⟨marks⟩()
  ⊤ ▷ ~others : tasks⟨waits⟩ := tasks⟨waits⟩()
  ⊤ ▷ spawn waits() into others
  ⊤ ▷ spawn marks() into jobs
  ⊤ ▷ o : Δ await next(others) ▸ ok │ empty
  ⊤ ▷ x : Δ await next(others) ▸ ok │ empty
  x.ok ▷ ⊥
  ⊤ ▷ j : Δ await next(jobs) ▸ ok │ empty
  ⊤ ▷ y : Δ await next(jobs) ▸ ok │ empty
  y.ok ▷ ⊥
  ⊤ ▷ ■ ok"
        )
    );
    ends(
        "require waits satisfies silent",
        &code,
        "f() with [mark -> done; steady -> ok; steady -> ok]",
        "done ok",
    );
}

/// Two tasks under `f`: one awaits `wait`, and the other `tick` and does `mark`
/// after it.
fn two_tasks(policy: &str) -> String {
    let tasks = "\
async control waits() ■ {ok} uses clock
  ⊤ ▷ w : Δ await wait(1) ▸ ok │ late │ cancelled
  ⊤ ▷ ■ ok
async control marks() ■ {ok} faults uses log, clock
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ ■ ok
";
    let body = "  ⊤ ▷ ~jobs : tasks⟨waits⟩ := tasks⟨waits⟩()
  ⊤ ▷ ~others : tasks⟨marks⟩ := tasks⟨marks⟩()
  ⊤ ▷ spawn waits() into jobs
  ⊤ ▷ spawn marks() into others
  ⊤ ▷ j : Δ await next(jobs) ▸ ok │ empty
  ⊤ ▷ x : Δ await next(jobs) ▸ ok │ empty
  x.ok ▷ ⊥
  ⊤ ▷ o : Δ await next(others) ▸ ok │ empty
  ⊤ ▷ y : Δ await next(others) ▸ ok │ empty
  y.ok ▷ ⊥
  ⊤ ▷ ■ ok";
    format!("{tasks}{}{policy}", f("async control", body))
}

const WAIT_FIRST: &str = "f() with [wait -> ok; tick -> ok; mark -> done] waiting [0, 0]";
const TICK_FIRST: &str = "f() with [tick -> ok; mark -> done; wait -> ok] waiting [1, 0]";

/// [E-Step]: the host completes an operation before its task has the turn,
/// and the policy is in the next state from then on.
#[test]
fn an_awaited_operation_takes_its_step_when_the_host_completes_it() {
    let code = two_tasks(
        "policy p {
  before { wait ▸ ok → after │ late → before │ cancelled → before }
  after { mark → ⊥ }
}",
    );
    let force = "require f satisfies p";
    breaks(
        force,
        &code,
        WAIT_FIRST,
        "done ok",
        "E-Begin",
        "marks",
        "`mark` begins in the state `after` of the policy `p` of `f`, which forbids it",
    );
    ends(force, &code, TICK_FIRST, "done ok");
}

/// [E-Step]: `v → ⊥` forbids the end of an operation that began in another
/// state: one that waits while another task acts, and a control that takes
/// steps of its own.
#[test]
fn an_operation_does_not_complete_in_a_state_that_forbids_it() {
    let code = two_tasks("policy p { open { mark ▸ done → shut } shut { wait → ⊥ } }");
    let force = "require f satisfies p";
    let why =
        "`wait` completes with `ok` in the state `shut` of the policy `p` of `f`, which forbids it";
    breaks(force, &code, TICK_FIRST, "done ok", "E-Step", "waits", why);
    ends(force, &code, WAIT_FIRST, "done ok");

    let code = "\
control g(n: u8) ■ {ok} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
control main(n: u8) ■ {ok} uses log
  ⊤ ▷ d : Δ g(n) ▸ ok
  ⊤ ▷ ■ ok
policy p { open { mark ▸ done → shut } shut { g → ⊥ } }"
        .to_string();
    let force = "require main satisfies p";
    let why =
        "`g` completes with `ok` in the state `shut` of the policy `p` of `main`, which forbids it";
    breaks(
        force,
        &code,
        "main(1) with [mark -> done]",
        "done ok",
        "E-Step",
        "main",
        why,
    );
    ends(force, &code, "main(0)", "done ok");
}

/// [E-Step]: where `await first` selects its own `cancelled`, each operation
/// of the host in it completes with `cancelled`, in written order, whichever
/// of them the host gave this answer.
#[test]
fn the_operations_of_await_first_are_cancelled_in_written_order() {
    let form = |operands: &str| {
        let body = format!(
            "  ⊤ ▷ d : Δ await first {{ {operands} }} ▸ cancelled
  ⊤ ▷ e : Δ ping(1) ▸ ok │ late
  ⊤ ▷ ■ ok"
        );
        format!(
            "{}policy p {{
  start {{
    wait ▸ ok → start │ late → start │ cancelled → between
    tick ▸ ok → start │ cancelled → ⊥ │ fault → start
  }}
  between {{ tick ▸ ok → ⊥ │ cancelled → over │ fault → ⊥ ping → ⊥ }}
  over {{ wait → ⊥ }}
}}",
            f("async control", &body)
        )
    };
    let wait_then_tick = form("a : wait(1) ▸ ok │ late b : tick(1) ▸ ok");
    let tick_then_wait = form("b : tick(1) ▸ ok a : wait(1) ▸ ok │ late");
    let runs = [
        "f() with [ping -> ok] cancel_at 1",
        "f() with [wait -> cancelled; ping -> ok] waiting [0]",
        "f() with [tick -> cancelled; ping -> ok] waiting [1]",
    ];
    let force = "require f satisfies p";
    for run in runs {
        ends(force, &wait_then_tick, run, "done ok");
        let other = run.replace("waiting [0]", "waiting [x]");
        let other = other.replace("waiting [1]", "waiting [0]");
        let why = "`tick` completes with `cancelled` in the state `start` of the policy `p` of `f`, which leads to `⊥`";
        breaks(
            force,
            &tick_then_wait,
            &other.replace("waiting [x]", "waiting [1]"),
            "done ok",
            "E-Step",
            "f",
            why,
        );
    }
}

/// [E-Step]: an operation that another one won over, that the host was not
/// asked for since an operand was complete, or that a stop ends completes
/// with nothing, and so does a control that a stop ends.
#[test]
fn what_loses_or_is_stopped_takes_no_step() {
    let never = "policy p { on {
  tick ▸ ok → ⊥ │ cancelled → ⊥ │ fault → ⊥
  ticks ▸ ok → ⊥ │ fault → ⊥
} }";
    let ticks = "\
async control ticks() ■ {ok} faults uses clock
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
async control fails() ■ {ok} faults uses clock
  ⊤ ▷ s : Δ await wait(1) ▸ ok │ late │ cancelled
  ⊤ ▷ fault \"m\"
";
    let wins = "  ⊤ ▷ d : Δ await first { a : tick(1) ▸ ok b : wait(1) ▸ ok │ late } ▸ cancelled
  ⊤ ▷ ■ ok";
    let given = "  ⊤ ▷ p : Δ promise⟨u8⟩() ▸ made {g, ~w}
  ⊤ ▷ e : Δ give(g, 1) ▸ given │ gone {back}
  ⊤ ▷ d : Δ await first { a : tick(1) ▸ ok b : take(&~w) ▸ given {v} │ abandoned } ▸ cancelled
  ⊤ ▷ ■ ok";
    let stopped = "  ⊤ ▷ b : boundary {
    ⊤ ▷ ~jobs : tasks⟨ticks⟩ := tasks⟨ticks⟩()
    ⊤ ▷ ~others : tasks⟨fails⟩ := tasks⟨fails⟩()
    ⊤ ▷ spawn ticks() into jobs
    ⊤ ▷ spawn fails() into others
    ⊤ ▷ o : Δ await next(others) ▸ ok │ empty
    ⊤ ▷ x : Δ await next(others) ▸ ok │ empty
    x.ok ▷ ⊥
    ⊤ ▷ all : ↻ drain() {
      ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
      n.ok ▷ ↑ drain()
      n.empty ▷ □ over
    } ▸ over
  } contingency (m: string) {
    ⊤ ▷ terminate 3
  }
  ⊤ ▷ ■ ok"
        .to_string();
    let cases = [
        (wins, "f() with [wait -> ok] waiting [1]", "done ok"),
        (given, "f()", "done ok"),
        (
            &stopped,
            "f() with [wait -> ok] waiting [1]",
            "terminated 3",
        ),
    ];
    for (body, run, end) in cases {
        let code = format!("{ticks}{}{never}", f("async control", body));
        ends("require f satisfies p", &code, run, end);
    }
    // The policy forbids what it says: the same operation, not stopped.
    let code = format!("{ticks}{}{never}", f("async control", wins));
    let why =
        "`tick` completes with `ok` in the state `on` of the policy `p` of `f`, which leads to `⊥`";
    let run = "f() with [tick -> ok] waiting [0]";
    breaks(
        "require f satisfies p",
        &code,
        run,
        "done ok",
        "E-Step",
        "f",
        why,
    );
}

/// [E-Settle]: an exit is stuck in a state with a line for it, by any
/// alternative or by one, after the condition of the alternative.
#[test]
fn an_exit_is_asked_of_the_state() {
    let code = "\
control g(n: u8) ■ {ok ⇐ n > 0 │ no} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ no
  ⊤ ▷ u : ? n > 1
  u.true ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
control main(n: u8) ■ {ok │ no} uses log
  ⊤ ▷ d : Δ g(n) ▸ ok │ no
  d.no ▷ ■ no
  ⊤ ▷ ■ ok
policy all { before { mark ▸ done → after ■ → ⊥ } after {} }
policy good { before { mark ▸ done → after ■ ok → ⊥ } after {} }
policy both { before { mark ▸ done → after ■ ok → ⊥ ■ → ⊥ } after {} }";
    let marked = "g(2) with [mark -> done]";
    let said = |with: &str, policy: &str, line: &str| {
        format!(
            "`g` exits with `{with}` in the state `before` of the policy `{policy}` of `g`: `{line}`"
        )
    };
    let why = said("no", "all", "■ → ⊥");
    let second = "require g satisfies good, all";
    breaks(second, code, "g(0)", "done no", "E-Settle", "g", &why);
    for (policy, run, end, line) in [
        ("all", "g(1)", "ok", "■ → ⊥"),
        ("all", "g(0)", "no", "■ → ⊥"),
        ("good", "g(1)", "ok", "■ ok → ⊥"),
        ("both", "g(1)", "ok", "■ ok → ⊥"),
        ("both", "g(0)", "no", "■ → ⊥"),
    ] {
        let force = format!("require g satisfies {policy}");
        let why = said(end, policy, line);
        breaks(
            &force,
            code,
            run,
            &format!("done {end}"),
            "E-Settle",
            "g",
            &why,
        );
        ends(&force, code, marked, "done ok");
    }
    ends("require g satisfies good", code, "g(0)", "done no");
    // The exit of a control that `main` calls is no exit of `main`.
    ends(
        "require main satisfies all",
        code,
        "main(2) with [mark -> done]",
        "done ok",
    );
    let why = "`main` exits with `ok` in the state `before` of the policy `all` of `main`: `■ → ⊥`";
    breaks(
        "require main satisfies all",
        code,
        "main(1)",
        "done ok",
        "E-Settle",
        "main",
        why,
    );
    // Both the condition of `ok` and the policy are broken.
    let source = format!(
        "{}//! run g(1) => stuck X7 E-Exit\n",
        with(
            "require g satisfies all",
            &code.replace("⇐ n > 0", "⇐ n > 1")
        )
    );
    let report = script::check(&source);
    assert_eq!(report.failures, Vec::<String>::new(), "{}", own(&source));
}

/// [E-Settle]: a run that does not exit is asked nothing.
#[test]
fn an_end_that_is_no_exit_is_not_asked() {
    let ends_otherwise = [
        ("control", "  ⊤ ▷ fault \"x\"", "f()", "faulted \"x\""),
        (
            "control",
            "  ⊤ ▷ b : boundary {
    ⊤ ▷ fault \"x\"
  } contingency (m: string) {
    ⊤ ▷ terminate 3
  }
  ⊤ ▷ ■ ok",
            "f()",
            "terminated 3",
        ),
        (
            "control",
            "  ⊤ ▷ ~v : [u8] := []
  ⊤ ▷ a : Δ push(&~v, 1) ▸ done
  ⊤ ▷ ■ ok",
            "f() capacity 0",
            "exhausted",
        ),
        (
            "async control",
            "  ⊤ ▷ p : Δ promise⟨u8⟩() ▸ made {g, ~w}
  ⊤ ▷ t : Δ await take(&~w) ▸ given {v} │ abandoned │ cancelled
  ⊤ ▷ a : Δ abandon(g) ▸ done
  ⊤ ▷ ■ ok",
            "f()",
            "deadlocked",
        ),
    ];
    for (head, body, run, end) in ends_otherwise {
        let code = format!("{}policy p {{ on {{ ■ → ⊥ }} }}", f(head, body));
        ends("require f satisfies p", &code, run, end);
    }
}

/// The policies of one control each have a state, and the first that is
/// broken ends the run, wherever it stands in the requirement.
#[test]
fn each_policy_of_a_control_has_its_state() {
    let body = "  ⊤ ▷ a : Δ mark(1) ▸ done
  ⊤ ▷ b : Δ mark(2) ▸ done
  ⊤ ▷ c : Δ mark(3) ▸ done
  ⊤ ▷ ■ ok";
    let code = format!(
        "{}{ONCE}
policy twice {{ none {{ mark ▸ done → one }} one {{ mark ▸ done → two }} two {{ mark → ⊥ }} }}",
        f("control", body)
    );
    let run = "f() with [mark -> done; mark -> done; mark -> done]";
    let two = "`mark` begins in the state `two` of the policy `twice` of `f`, which forbids it";
    for (force, why, done) in [
        ("require f satisfies once", SECOND, 1),
        ("require f satisfies twice", two, 2),
        ("require f satisfies once, twice", SECOND, 1),
        ("require f satisfies twice, once", SECOND, 1),
    ] {
        breaks(force, &code, run, "done ok", "E-Begin", "f", why);
        let events: Vec<String> = (1..=done).map(|n| format!("mark({n}) -> done")).collect();
        let source = format!(
            "{}//! run {run} => stuck X11 E-Begin trace [{}]\n",
            with(force, &code),
            events.join("; ")
        );
        let report = script::check(&source);
        assert_eq!(report.failures, Vec::<String>::new(), "{}", own(&source));
    }
}

/// [W19]: a line `uses ε → ⊥` forbids the operations of the host with the
/// effect, and the message names the line that is written. A defined control
/// with the effect is seen by what it does.
#[test]
fn a_line_for_an_effect_forbids_its_operations() {
    let code = "\
control g(n: u8) ■ {ok} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
control main(n: u8) ■ {ok} uses log
  ⊤ ▷ d : Δ g(n) ▸ ok
  ⊤ ▷ ■ ok
policy p { on { uses log → ⊥ } }"
        .to_string();
    let force = "require main satisfies p";
    let why = "`mark` begins in the state `on` of the policy `p` of `main`: `uses log → ⊥`";
    breaks(
        force,
        &code,
        "main(1) with [mark -> done]",
        "done ok",
        "E-Begin",
        "g",
        why,
    );
    ends(force, &code, "main(0)", "done ok");
}

/// Section 4.3: a control with a callable parameter runs as its closed
/// instances. A line for it speaks of each, and a requirement is one of each.
#[test]
fn an_instance_is_watched_as_its_control_is() {
    let code = "\
function twice(n: u8) : u8 := n + n
control apply(n: u8, g: (u8) → u8) ■ {ok} uses log
  ⊤ ▷ m : Δ mark(g(n)) ▸ done
  ⊤ ▷ ■ ok
control main() ■ {ok} uses log
  ⊤ ▷ a : Δ apply(1, twice) ▸ ok
  ⊤ ▷ b : Δ apply(1, x ↦ x) ▸ ok
  ⊤ ▷ ■ ok
policy p { on { apply ▸ ok → off } off { apply → ⊥ } }
policy q { on { mark ▸ done → off } off { mark → ⊥ } }";
    let run = "main() with [mark -> done; mark -> done]";
    let report = script::check(&format!(
        "{}//! run {run} => stuck X11 E-Begin trace [mark(2) -> done]\n",
        with("require main satisfies p", code)
    ));
    assert_eq!(report.failures, Vec::<String>::new());
    ends("require apply satisfies q", code, run, "done ok");
}

/// A control `f` that is given the link `l` by the host, and does `body` with
/// it, as `~l`.
fn holds(head: &str, body: &str) -> String {
    f(
        head,
        &format!(
            "  ⊤ ▷ o : Δ dial(1) ▸ up {{first}} │ down
  o.down ▷ ■ no
  ⊤ ▷ ~l : link := first
{body}"
        ),
    )
}

const CLOSE: &str = "  ⊤ ▷ h : Δ hang_up(l) ▸ done\n  ⊤ ▷ ■ ok";

/// A value that can have a link in it.
const SLOT: &str = "variant slot {full {to: link} │ free {}}\n";

/// One `read` for each link.
const READ_ONCE: &str = "\
policy p(l: link) {
  fresh { read(l) ▸ some → used │ closed → fresh │ fault → fresh }
  used { read(l) → ⊥ }
}";

/// [E-Watch]: a resource that the host makes has a state of its own, the
/// first one, whoever gives it to an operation and wherever it lay before.
#[test]
fn a_resource_has_a_state_of_its_own() {
    let given = "\
control reads(from: &~link) ■ {ok} faults uses net.read
  ⊤ ▷ r : Δ read(&~from) ▸ some │ closed
  ⊤ ▷ ■ ok
async control job(from: link) ■ {ok} faults uses net.read, net.close
  ⊤ ▷ ~mine : link := from
  ⊤ ▷ r : Δ reads(&~mine) ▸ ok
  ⊤ ▷ h : Δ hang_up(mine) ▸ done
  ⊤ ▷ ■ ok
";
    // The second `read`: of the same link, or of another one.
    let two = |second: &str| {
        holds(
            "control",
            &format!(
                "  ⊤ ▷ q : Δ dial(2) ▸ up {{next}} │ down
  q.down ▷ x : Δ hang_up(l) ▸ done
  q.down ▷ ■ no
  ⊤ ▷ ~k : link := next
  ⊤ ▷ a : Δ read(&~l) ▸ some │ closed
  ⊤ ▷ b : Δ read(&~{second}) ▸ some │ closed
  ⊤ ▷ g : Δ hang_up(k) ▸ done
{CLOSE}"
            ),
        )
    };
    let dials = "dial -> up {link#1}; dial -> up {link#2}; read -> some; read -> some; hang_up -> done; hang_up -> done";
    let run = format!("f() with [{dials}]");
    let why = "`read` begins in the state `used` of the policy `p` of `link#1`, which forbids it";
    let force = "keeps p";
    ends(force, &format!("{}{READ_ONCE}", two("k")), &run, "done ok");
    breaks(
        force,
        &format!("{}{READ_ONCE}", two("l")),
        &run,
        "done ok",
        "E-Begin",
        "f",
        why,
    );

    let later = |taken: &str| {
        format!(
            "  ⊤ ▷ ~m := {taken}
  ⊤ ▷ b : Δ read(&~m) ▸ some │ closed
  ⊤ ▷ h : Δ hang_up(m) ▸ done
  ⊤ ▷ ■ ok"
        )
    };
    let one = "dial -> up {link#1}; read -> some; read -> some; hang_up -> done";
    let one_closed = "dial -> up {link#1}; read -> closed; read -> some; hang_up -> done";
    let ways = [
        (format!("  ⊤ ▷ b : Δ reads(&~l) ▸ ok\n{CLOSE}"), "reads"),
        (
            "  ⊤ ▷ b : Δ run job(l) ▸ ok\n  ⊤ ▷ ■ ok".to_string(),
            "reads",
        ),
        (
            format!(
                "  ⊤ ▷ kept : slot := slot.full {{l}}
  ⊤ ▷ t : Δ slot(kept) ▸ full {{later}} │ free
  t.free ▷ ⊥
{}",
                later("later")
            ),
            "f",
        ),
        // Nothing ends a vector of a `must` type, so the checker refuses this
        // one without its policy too.
        (
            format!(
                "  ⊤ ▷ ~kept : [link] := [l]
  ⊤ ▷ t : Δ pop(&~kept) ▸ item {{later}} │ empty
  t.empty ▷ ⊥
{}",
                later("later")
            ),
            "",
        ),
    ];
    for (rest, at) in ways {
        let body = format!("  ⊤ ▷ a : Δ read(&~l) ▸ some │ closed\n{rest}");
        let body = holds("control", &body);
        let code = format!("{given}{SLOT}{body}{READ_ONCE}");
        let run = format!("f() with [{one}]");
        if at.is_empty() {
            stuck(force, &code, &run, "done ok", "E-Begin", "f", why);
        } else {
            breaks(force, &code, &run, "done ok", "E-Begin", at, why);
        }
        ends(force, &code, &format!("f() with [{one_closed}]"), "done ok");
    }

    // A resource among the arguments of the entry is new too.
    let code = format!("{given}{READ_ONCE}");
    ends(
        force,
        &code,
        "job(link#7) with [read -> some; hang_up -> done]",
        "done ok",
    );
}

/// [E-Watch], [W21]: a line speaks of the operation that is given the
/// resource in the parameter that it names, by an effect too.
#[test]
fn a_line_speaks_of_one_parameter() {
    let body = "  ⊤ ▷ q : Δ dial(2) ▸ up {next} │ down
  q.down ▷ x : Δ hang_up(l) ▸ done
  q.down ▷ ■ no
  ⊤ ▷ ~k : link := next
  ⊤ ▷ a : Δ splice(&~l, &~k) ▸ done
  ⊤ ▷ g : Δ hang_up(k) ▸ done
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ ■ ok";
    let run = "f() with [dial -> up {link#1}; dial -> up {link#2}; splice -> done; hang_up -> done; hang_up -> done]";
    let why = |link: &str, line: &str| {
        format!("`splice` begins in the state `on` of the policy `p` of `{link}`{line}")
    };
    for (rule, why) in [
        ("splice(from: l) → ⊥", why("link#1", ", which forbids it")),
        ("splice(to: l) → ⊥", why("link#2", ", which forbids it")),
        (
            "uses net.write → ⊥",
            why("link#1", ": `uses net.write → ⊥`"),
        ),
    ] {
        let code = format!(
            "{}policy p(l: link) {{ on {{ {rule} }} }}",
            holds("control", body)
        );
        breaks("keeps p", &code, run, "done ok", "E-Begin", "f", &why);
    }
}

/// [E-Step], [E-Resource]: what a link that is sent comes back in is the
/// state that this step led to. The completion that closes it, or that
/// comes with its release, is the last one that its policy sees.
#[test]
fn the_completion_that_closes_a_resource_is_seen() {
    let sends = "  ⊤ ▷ s : Δ send(l) ▸ sent {back} │ lost
  s.lost ▷ ■ no
  ⊤ ▷ t : Δ send(back) ▸ sent {later} │ lost
  t.lost ▷ ■ no
  ⊤ ▷ h : Δ hang_up(later) ▸ done
  ⊤ ▷ ■ ok"
        .to_string();
    let steps = |first: &str, second: &str| {
        format!(
            "{}policy p(l: link) {{ on {{ {first} }} sent {{ {second} }} }}",
            holds("control", &sends)
        )
    };
    let up = "dial -> up {link#1}";
    let twice = format!(
        "f() with [{up}; send -> sent {{link#1}}; send -> sent {{link#1}}; hang_up -> done]"
    );
    let lost = format!("f() with [{up}; send -> lost]");
    let lost_later = format!("f() with [{up}; send -> sent {{link#1}}; send -> lost]");
    let fault = format!("f() with [{up}; send -> fault \"x\"]");
    let to_sent = "send(l) ▸ sent → sent │ lost → on │ fault → on";
    let force = "keeps p";

    let code = steps(to_sent, "send(l) → ⊥");
    let why = "`send` begins in the state `sent` of the policy `p` of `link#1`, which forbids it";
    breaks(force, &code, &twice, "done ok", "E-Begin", "f", why);
    breaks(force, &code, &lost_later, "done no", "E-Begin", "f", why);
    ends(force, &code, &lost, "done no");

    let code = steps(to_sent, "send(l) ▸ sent → sent │ lost → ⊥ │ fault → sent");
    let why = "`send` completes with `lost` in the state `sent` of the policy `p` of `link#1`, which leads to `⊥`";
    breaks(force, &code, &lost_later, "done no", "E-Step", "f", why);
    ends(force, &code, &twice, "done ok");
    ends(force, &code, &lost, "done no");

    let code = steps("send(l) ▸ sent → on │ lost → on │ fault → ⊥", "");
    let why = "`send` completes with `fault` in the state `on` of the policy `p` of `link#1`, which leads to `⊥`";
    let end = "faulted \"x\"";
    breaks(force, &code, &fault, end, "E-Step", "f", why);
    ends(force, &code, &twice, "done ok");

    // `cancelled` comes with the release of what the operation was given,
    // whether the host was asked or not.
    let forms = [
        "⊤ ▷ d : Δ await deliver(l) ▸ ok │ cancelled",
        "⊤ ▷ d : Δ await first { a : deliver(l) ▸ ok } ▸ cancelled",
    ];
    let line = |rest: &str| format!("policy p(l: link) {{ on {{ deliver(l) ▸ {rest} }} }}");
    let why = "`deliver` completes with `cancelled` in the state `on` of the policy `p` of `link#1`, which leads to `⊥`";
    for form in forms {
        let waits = format!("  {form}\n  ⊤ ▷ ■ ok");
        let late = format!("  ⊤ ▷ s : Δ await steady(1) ▸ ok\n{waits}");
        let asked = format!("f() with [{up}; deliver -> cancelled]");
        let withdrawn = format!("f() with [{up}] cancel_at 1");
        let not_asked = format!("f() with [{up}; steady -> ok] cancel_at 1");
        for (body, run) in [(&waits, asked), (&waits, withdrawn), (&late, not_asked)] {
            let code = holds("async control", body);
            let forbids = format!("{code}{}", line("ok → on │ cancelled → ⊥"));
            breaks(force, &forbids, &run, "done ok", "E-Step", "f", why);
            let allows = format!("{code}{}", line("ok → ⊥ │ cancelled → on"));
            ends(force, &allows, &run, "done ok");
        }
    }
}

/// [E-Step]: `cancelled` is a step of a resource that was lent, which goes on
/// in the state that it led to. An operation that loses takes none.
#[test]
fn a_resource_that_was_lent_goes_on_after_cancelled() {
    let policy = "\
policy p(l: link) {
  on { pull(l) ▸ got → on │ cancelled → off │ fault → on }
  off { read(l) → ⊥ }
}";
    let rest = format!("  ⊤ ▷ r : Δ read(&~l) ▸ some │ closed\n{CLOSE}");
    let single = format!("  ⊤ ▷ d : Δ await pull(&~l) ▸ got │ cancelled\n{rest}");
    let first = format!(
        "  ⊤ ▷ d : Δ await first {{ a : pull(&~l) ▸ got b : wait(1) ▸ ok │ late }} ▸ cancelled\n{rest}"
    );
    let up = "dial -> up {link#1}";
    let then = "read -> some; hang_up -> done";
    let cancelled = format!("f() with [{up}; {then}] cancel_at 1");
    let got = format!("f() with [{up}; pull -> got; {then}] waiting [0]");
    let why = "`read` begins in the state `off` of the policy `p` of `link#1`, which forbids it";
    for body in [&single, &first] {
        let code = format!("{}{policy}", holds("async control", body));
        breaks("keeps p", &code, &cancelled, "done ok", "E-Begin", "f", why);
        ends("keeps p", &code, &got, "done ok");
    }
    let code = format!("{}{policy}", holds("async control", &first));
    let lost = format!("f() with [{up}; wait -> ok; {then}] waiting [1]");
    ends("keeps p", &code, &lost, "done ok");
}

/// [E-Step]: the policy of a resource sees the end of a defined control that
/// was given it, while the resource is open. One that closed it or let it go
/// by a fault ends after the policy did.
#[test]
fn a_defined_control_ends_before_the_policy_or_after_it() {
    let defined = "\
control looks(at: &~link, bad: bool) ■ {ok} faults
  ⊤ ▷ t : ? bad
  t.true ▷ fault \"d\"
  ⊤ ▷ ■ ok
control passes(at: link) ■ {ok {back: link}}
  ⊤ ▷ ■ ok {at}
control closes(at: link, bad: bool) ■ {ok} faults uses net.close
  ⊤ ▷ t : ? bad
  t.true ▷ fault \"d\"
  ⊤ ▷ h : Δ hang_up(at) ▸ done
  ⊤ ▷ ■ ok
";
    let looks = |bad: bool| format!("  ⊤ ▷ d : Δ looks(&~l, {bad}) ▸ ok\n{CLOSE}");
    let passes = "  ⊤ ▷ d : Δ passes(l) ▸ ok {m}\n  ⊤ ▷ h : Δ hang_up(m) ▸ done\n  ⊤ ▷ ■ ok";
    let closes = |bad: bool| format!("  ⊤ ▷ d : Δ closes(l, {bad}) ▸ ok\n  ⊤ ▷ ■ ok");
    let run = "f() with [dial -> up {link#1}; hang_up -> done]";
    let cases = [
        ("looks", looks(false), "ok → ⊥ │ fault → on", Some("ok")),
        ("looks", looks(false), "ok → on │ fault → ⊥", None),
        ("looks", looks(true), "ok → on │ fault → ⊥", Some("fault")),
        ("passes", passes.to_string(), "ok → ⊥", Some("ok")),
        ("closes", closes(false), "ok → ⊥ │ fault → ⊥", None),
        ("closes", closes(true), "ok → ⊥ │ fault → ⊥", None),
    ];
    for (operation, body, steps, seen) in cases {
        let end = if body.contains("true)") {
            "faulted \"d\""
        } else {
            "done ok"
        };
        let code = format!(
            "{defined}{}policy p(l: link) {{ on {{ {operation}(l) ▸ {steps} }} }}",
            holds("control", &body)
        );
        match seen {
            None => ends("keeps p", &code, run, end),
            Some(with) => {
                let why = format!(
                    "`{operation}` completes with `{with}` in the state `on` of the policy `p` of `link#1`, which leads to `⊥`"
                );
                breaks("keeps p", &code, run, end, "E-Step", "f", &why);
            }
        }
    }
}

/// [E-Begin], [E-Step]: an operation is what a statement names. The host starts
/// the entry, and no policy sees it begin or end. A call of the same control, a
/// `run` of it and a member that runs it are seen.
#[test]
fn no_policy_sees_the_entry_begin_or_end() {
    let code = "\
async control job(at: &link, n: u8) ■ {ok} faults
  ⊤ ▷ t : ? n = 9
  t.true ▷ fault \"d\"
  ⊤ ▷ ■ ok
control repeats(at: &link, n: u8) ■ {ok}
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ d : Δ repeats(at, n - 1) ▸ ok
  ⊤ ▷ ■ ok
control runs(at: &link) ■ {ok} faults
  ⊤ ▷ d : Δ run job(at, 0) ▸ ok
  ⊤ ▷ ■ ok
async control spawns(at: &link) ■ {ok} faults
  ⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
  ⊤ ▷ spawn job(at, 0) into jobs
  ⊤ ▷ all : ↻ drain() {
    ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
    n.ok ▷ ↑ drain()
    n.empty ▷ □ over
  } ▸ over
  ⊤ ▷ ■ ok
";
    let policy = |line: &str| format!("{code}policy p(l: link) {{ on {{ {line} }} }}");
    let begins = "begins in the state `on` of the policy `p` of `link#7`, which forbids it";
    let ends_there =
        "completes with `ok` in the state `on` of the policy `p` of `link#7`, which leads to `⊥`";

    // The entry alone.
    let entries = [
        ("job(link#7, 0) with []", "done ok"),
        ("job(link#7, 9) with []", "faulted \"d\""),
        ("repeats(link#7, 0) with []", "done ok"),
    ];
    for (run, end) in entries {
        for line in [
            "job(l) → ⊥ repeats(l) → ⊥",
            "job(l) ▸ ok → ⊥ │ fault → ⊥ repeats(l) ▸ ok → ⊥",
        ] {
            ends("keeps p", &policy(line), run, end);
        }
    }
    // The same control where a statement names it.
    for (run, of, at) in [
        ("repeats(link#7, 1) with []", "repeats", "repeats"),
        ("runs(link#7) with []", "job", "runs"),
        ("spawns(link#7) with []", "job", "spawns"),
    ] {
        let forbidden = policy(&format!("{of}(l) → ⊥"));
        let why = format!("`{of}` {begins}");
        breaks("keeps p", &forbidden, run, "done ok", "E-Begin", at, &why);
        let fault = if of == "job" { " │ fault → on" } else { "" };
        let ended = policy(&format!("{of}(l) ▸ ok → ⊥{fault}"));
        // A member ends where no statement of its owner is run.
        let at = if at == "spawns" { "job" } else { at };
        let why = format!("`{of}` {ends_there}");
        breaks("keeps p", &ended, run, "done ok", "E-Step", at, &why);
    }
    // The checker says the same of the entry.
    let alone = code
        .split("control repeats")
        .next()
        .expect("the first control");
    let line = "job(l) ▸ ok → ⊥ │ fault → ⊥";
    let alone = format!("{alone}policy p(l: link) {{ on {{ {line} }} }}");
    verdict("keeps p", &alone).unwrap_or_else(|error| panic!("{error}\n{alone}"));
}

/// [E-Step]: an awaited operation that is lent a resource is seen by its
/// policy at each completion, in each form.
#[test]
fn every_completion_of_an_awaited_operation_is_seen_by_its_resource() {
    const PULL: &[&str] = &["got", "cancelled", "fault"];
    let runs = "\
control runs_pull(at: &~link) ■ {ok} faults uses net.read
  ⊤ ▷ d : Δ run pull(&~at) ▸ got │ cancelled
  ⊤ ▷ ■ ok
";
    let steady = "⊤ ▷ s : Δ await steady(1) ▸ ok\n  ";
    let awaits = "⊤ ▷ d : Δ await pull(&~l) ▸ got │ cancelled";
    let first = "⊤ ▷ d : Δ await first { a : pull(&~l) ▸ got } ▸ cancelled";
    let run = "⊤ ▷ d : Δ run pull(&~l) ▸ got │ cancelled";
    let mut cases = Vec::new();
    for (head, form) in [
        ("async control", awaits),
        ("async control", first),
        ("control", run),
    ] {
        for (with, end) in [
            ("got", "done ok"),
            ("cancelled", "done ok"),
            ("fault", "faulted \"x\""),
        ] {
            let message = if with == "fault" { " \"x\"" } else { "" };
            let answers = format!("pull -> {with}{message}; hang_up -> done");
            cases.push((head, form.to_string(), answers, "", with, end, "f"));
        }
        let answers = "hang_up -> done".to_string();
        let withdrawn = " cancel_at 1";
        cases.push((
            head,
            form.to_string(),
            answers,
            withdrawn,
            "cancelled",
            "done ok",
            "f",
        ));
    }
    // The host is not asked.
    for (form, at) in [
        (awaits, "f"),
        (first, "f"),
        ("⊤ ▷ d : Δ runs_pull(&~l) ▸ ok", "runs_pull"),
    ] {
        let form = format!("{steady}{form}");
        let answers = "steady -> ok; hang_up -> done".to_string();
        cases.push((
            "async control",
            form,
            answers,
            " cancel_at 1",
            "cancelled",
            "done ok",
            at,
        ));
    }
    for (head, form, answers, cancel, with, end, at) in cases {
        let code = format!("{runs}{}", holds(head, &format!("  {form}\n{CLOSE}")));
        let run = format!("f() with [dial -> up {{link#1}}; {answers}]{cancel}");
        let line =
            |other: &str| only("pull(l)", PULL, other).replace("policy p", "policy p(l: link)");
        let why = format!(
            "`pull` completes with `{with}` in the state `on` of the policy `p` of `link#1`, which leads to `⊥`"
        );
        let forbids = format!("{code}{}", line(with));
        breaks("keeps p", &forbids, &run, end, "E-Step", at, &why);
        for other in PULL.iter().filter(|other| **other != with) {
            ends("keeps p", &format!("{code}{}", line(other)), &run, end);
        }
    }
}

/// [U30]: what Rails reads runs so too. A line for a generic control speaks
/// of each of its instances, and they lead the one policy.
#[test]
fn a_generic_control_leads_a_policy_by_each_instance() {
    let source = "\
control keep<item: copy>(x: item) ■ kept {y: item}
│ ■ kept {x}
╵

control main(n: u8) ■ ok
│ Δ keep(u8(1)): kept {a}
│ ? n = 0 → ■ ok
│ Δ keep(u16(2)): kept {b}
│ ■ ok
╵

policy once
│ on
│ └ keep: kept → off
│ off
│ └ keep → ⊥
╵

require main satisfies once

┄! run main(0) => done ok
┄! run main(1) => stuck X11 E-Begin
";
    let report = script::check_surface(source);
    assert_eq!(report.failures, Vec::<String>::new());
    assert_eq!(report.runs, 2);
    let free = source
        .replace("require main satisfies once\n", "")
        .replace("stuck X11 E-Begin", "done ok");
    let report = script::check_surface(&free);
    assert_eq!(report.failures, Vec::<String>::new());
}

/// The counts of a run name the clauses of policies where one looks on, and
/// nowhere else.
#[test]
fn the_clauses_of_policies_are_counted_where_one_sees() {
    let code = format!(
        "\
control quiet() ■ {{ok}} uses log
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ ■ ok
control g() ■ {{ok}} uses log
  ⊤ ▷ a : Δ mark(1) ▸ done
  ⊤ ▷ q : Δ quiet() ▸ ok
  ⊤ ▷ ■ ok
{}policy p {{ on {{ ■ no → ⊥ }} }}",
        f("control", "  ⊤ ▷ d : Δ quiet() ▸ ok\n  ⊤ ▷ ■ ok")
    );
    let counts = |force: &str, run: &str| {
        let source = format!("{}//! run {run} => done ok\n", with(force, &code));
        let report = script::check(&source);
        assert_eq!(report.failures, Vec::<String>::new(), "{}", own(&source));
        ["E-Begin", "E-Step", "E-Settle"].map(|clause| report.rules.get(clause).copied())
    };
    let run = "f() with [mark -> done]";
    // `quiet` and its `mark` begin and complete, and `f` exits.
    assert_eq!(
        counts("require f satisfies p", run),
        [Some(2), Some(2), Some(1)]
    );
    assert_eq!(
        counts(
            "require runs satisfies p\ncontrol runs() ■ {no}\n  ⊤ ▷ ■ no",
            run
        ),
        [None; 3]
    );
    assert_eq!(counts("", run), [None; 3]);
}
