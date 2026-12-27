//! The checker's rule for behaviors ([PL8] of `docs/v2/core.md`, section
//! 7.9). Every program runs in the oracle too: one that is refused has a run
//! that its behavior stops, unless the test says that no run does that.

mod policy_tables;

use policy_tables::{every_entry_is_needed, rests_on_proofs};
use std::collections::BTreeSet;
use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::skeleton::MachineState;
use villanelle_v2::typed::{PolicyRule, PolicyTarget};
use villanelle_v2::{certificate, load, script};

const HOST: &str = "\
contingent extern control mark(n: u8) ■ {done} uses log
contingent extern control undo(n: u8) ■ {done} uses log
extern control ping(n: u8) ■ {ok │ late ⇐ n > 5} uses net
extern control risk(n: u8) ■ {ok │ late} faults uses net
extern async control wait(n: u8) ■ {ok │ cancelled} uses clock
extern async control tick(n: u8) ■ {ok │ cancelled} faults uses clock
";

fn f(head: &str, statements: &str) -> String {
    let lines: Vec<String> = statements.lines().map(|line| format!("  {line}")).collect();
    let lines = lines.join("\n");
    format!("{HOST}{head}control f(n: u8) ■ {{ok │ no}} faults uses log, net, clock\n{lines}\n")
}

#[track_caller]
fn runs(source: &str, run: &str, end: &str) -> Vec<String> {
    let report = script::check(&format!("{source}//! run {run} => {end}\n"));
    assert_eq!(report.failures, Vec::<String>::new(), "{source}");
    assert_eq!(report.runs, 1, "{source}");
    report.stuck_details.into_values().flatten().collect()
}

#[track_caller]
fn verdict(source: &str) -> Result<CheckedProgram, Error> {
    check::check(&load(source).unwrap_or_else(|error| panic!("{error}\n{source}")))
}

/// The runs end, and the checker accepts the program with its behavior. A
/// kernel of its own validates the certificates, in memory and as text, and no
/// table can do without an entry.
#[track_caller]
fn accepted(code: &str, behavior: &str, all: &[(&str, &str)]) -> CheckedProgram {
    let source = format!("{code}{behavior}\n");
    for (run, end) in all {
        runs(&source, run, end);
    }
    let checked = verdict(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    checked.revalidate().expect("the certificates are valid");
    let text = checked.certificate_text().expect("a text");
    let count = certificate::validate(&text).expect("the text is valid");
    assert_eq!(count, checked.count());
    assert!(text.contains("\nbehavior s"), "{text}");
    every_entry_is_needed(&checked, &source);
    assert_ne!(rests_on_proofs(&checked), Some(false), "{source}");
    checked
}

/// The program is accepted without the behavior, and refused with it for
/// `what`. Gives the message.
#[track_caller]
fn refused_though_it_holds(code: &str, behavior: &str, what: &str) -> String {
    verdict(code).unwrap_or_else(|error| panic!("refused without it: {error}\n{code}"));
    let source = format!("{code}{behavior}\n");
    let Err(error) = verdict(&source) else {
        panic!("accepted though it must not be:\n{source}");
    };
    assert_eq!(error.clause, "PL8", "{error}\n{source}");
    assert!(error.message.starts_with(what), "{error}\n{source}");
    error.message
}

/// The same, and a run is stuck where the message says.
#[track_caller]
fn refused(code: &str, behavior: &str, (run, end): (&str, &str), what: &str) {
    let message = refused_though_it_holds(code, behavior, what);
    runs(code, run, end);
    let (clause, said) = [
        (" may begin ", " begins ", "E-Begin"),
        (" may complete ", " completes ", "E-Step"),
        (" may exit ", " exits ", "E-Settle"),
    ]
    .into_iter()
    .find(|(may, ..)| message.contains(may))
    .map(|(may, does, clause)| (clause, message.replacen(may, does, 1)))
    .expect("an obligation");
    // `spawn` and `cancel` are one step.
    let is_of_a_set = ["`spawn ", "`cancel "]
        .iter()
        .any(|word| message.starts_with(word));
    let (clause, said) = match is_of_a_set {
        true => ("E-Step", said.replacen(" begins ", " ", 1)),
        false => (clause, said),
    };
    let source = format!("{code}{behavior}\n");
    let stuck = runs(&source, run, &format!("stuck X11 {clause}"));
    let said = said.split(" (`").next().expect("a message");
    assert_eq!(stuck, [said], "{source}");
}

/// Each edit takes one thing out of a behavior that is accepted, and a run
/// needs it.
#[track_caller]
fn needs_each(code: &str, behavior: &str, edits: &[(&str, &str, (&str, &str), &str)]) {
    for (old, new, run, what) in edits {
        assert_eq!(behavior.matches(old).count(), 1, "`{old}` in\n{behavior}");
        refused(code, &behavior.replacen(old, new, 1), *run, what);
    }
}

/// Alternatives lead to states, a loop goes round in one, and an exit is listed.
#[test]
fn a_loop_and_its_exits() {
    let code = f(
        "",
        "\
⊤ ▷ l : ↻ go(i: u8 := n) {
  ⊤ ▷ t : ? i = 0
  t.true ▷ □ over
  ⊤ ▷ r : Δ risk(i) ▸ ok │ late
  r.late ▷ □ broken
  ⊤ ▷ ↑ go(i - 1)
} ▸ over │ broken
l.broken ▷ u : Δ undo(1) ▸ done
l.broken ▷ ■ no
⊤ ▷ ■ ok",
    );
    let behavior = "\
behavior f {
  going { risk ▸ ok → going │ late → broken │ fault → over ■ ok }
  broken { undo ▸ done → undone }
  undone { ■ no }
  over {}
}";
    let twice = ("f(2) with [risk -> ok; risk -> ok]", "done ok");
    let late = ("f(1) with [risk -> late; undo -> done]", "done no");
    let fault = ("f(1) with [risk -> fault \"x\"]", "faulted \"x\"");
    accepted(&code, behavior, &[twice, late, fault]);
    needs_each(
        &code,
        behavior,
        &[
            (
                "ok → going",
                "ok → over",
                twice,
                "`risk` may begin in the state `over`",
            ),
            (
                " │ late → broken",
                "",
                late,
                "`risk` may complete with `late` in the state `going`",
            ),
            (
                " │ fault → over",
                "",
                fault,
                "`risk` may complete with `fault` in the state `going`",
            ),
            (
                "undo ▸ done → undone",
                "",
                late,
                "`undo` may begin in the state `broken`",
            ),
            (
                "■ no",
                "",
                late,
                "`f` may exit with `no` in the state `undone`",
            ),
            (
                " ■ ok",
                "",
                twice,
                "`f` may exit with `ok` in the state `going`",
            ),
        ],
    );
}

/// Two histories meet in one state of a loop, and one of them goes round
/// ([PL3]). The other had another alternative there, and that it does not go
/// round is proved. The campaign of found behaviors had one like this refused.
#[test]
fn who_goes_round_is_proved() {
    let code = f(
        "",
        "\
⊤ ▷ x : Δ ping(n) ▸ ok │ late
⊤ ▷ l : ↻ go() {
  ⊤ ▷ r : Δ risk(n) ▸ ok │ late
  r.late ▷ ↑ go()
  ⊤ ▷ □ over
} ▸ over
x.ok ▷ m : Δ mark(1) ▸ done
⊤ ▷ ■ ok",
    );
    let behavior = "\
behavior f {
  start { ping ▸ ok → good │ late → bad }
  good { risk ▸ ok → shared │ late → good │ fault → off }
  bad { risk ▸ ok → over │ late → shared │ fault → off }
  shared { risk ▸ ok → over │ late → shared │ fault → off mark ▸ done → over }
  over { ■ ok }
  off {}
}";
    let good = (
        "f(6) with [ping -> ok; risk -> late; risk -> ok; mark -> done]",
        "done ok",
    );
    let bad = (
        "f(6) with [ping -> late; risk -> late; risk -> ok]",
        "done ok",
    );
    let checked = accepted(&code, behavior, &[good, bad]);
    assert_eq!(rests_on_proofs(&checked), Some(true));
}

/// What the facts exclude need not be listed, and then the certificate rests
/// on a proof.
#[test]
fn what_cannot_happen_is_not_asked() {
    let of = |argument: &str| {
        f(
            "",
            &format!("⊤ ▷ p : Δ ping({argument}) ▸ ok │ late\n⊤ ▷ ■ ok"),
        )
    };
    let behavior = "behavior f { on { ping ▸ ok → on ■ ok } }";
    let checked = accepted(&of("5"), behavior, &[("f(1) with [ping -> ok]", "done ok")]);
    assert_eq!(rests_on_proofs(&checked), Some(true));
    refused(
        &of("n"),
        behavior,
        ("f(6) with [ping -> late]", "done ok"),
        "`ping` may complete with `late` in the state `on` of the behavior of `f`, which does not list it",
    );
}

/// The program's own controls are no operations. What they do is, through a
/// call, a run, an await and the bodies of a boundary, and the refusal says the
/// way there. A silent control has no state of its own in the certificate.
#[test]
fn what_is_done_below() {
    let own = "\
control quiet(n: u8) ■ {ok}
  ⊤ ▷ ■ ok
control down(n: u8) ■ {ok │ no} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ no
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ d : Δ down(n - 1) ▸ ok │ no
  ⊤ ▷ ■ ok
async control job(n: u8) ■ {ok} uses log
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
boundary guard() {
  ⊤ ▷ fault \"g\"
} contingency (m: string) {
  ⊤ ▷ u : Δ mark(1) ▸ done
  ⊤ ▷ terminate
}
";
    let behavior = "behavior f { on { mark ▸ done → on ■ ok } }";
    let forms = [
        ("", "⊤ ▷ d : Δ down(n) ▸ ok │ no", "calls `down`"),
        ("", "⊤ ▷ d : Δ run job(n) ▸ ok", "runs `job`"),
        ("async ", "⊤ ▷ d : Δ await job(n) ▸ ok", "awaits `job`"),
        ("", "⊤ ▷ supervise guard()", "supervises `guard`"),
    ];
    for (head, form, does) in forms {
        let code = f(head, &format!("⊤ ▷ q : Δ quiet(n) ▸ ok\n{form}\n⊤ ▷ ■ ok"));
        let code = format!("{code}{own}");
        let run = ("f(1) with [mark -> done]", "done ok");
        let checked = accepted(&code, behavior, &[run]);
        let quiet = checked.policies.skeletons.values();
        let quiet: Vec<_> = quiet.filter(|body| body.name == "quiet").collect();
        assert_eq!(quiet.len(), 1, "a silent body is named");
        let what =
            "`mark` may begin in the state `on` of the behavior of `f`, which does not list it";
        let none = "behavior f { on { ■ ok } }";
        refused(&code, none, run, what);
        let message = refused_though_it_holds(&code, none, what);
        assert!(
            message.contains(&format!("{does} in the state `on`")),
            "{message}"
        );
    }
}

/// `spawn`, `cancel` and `next` are steps, and the operations of a member are
/// not. Its own behavior has them.
#[test]
fn a_task_set() {
    let code = f(
        "async ",
        "\
⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
⊤ ▷ spawn job(n) into jobs
⊤ ▷ t : ? n = 0
t.true ▷ cancel jobs
⊤ ▷ l : ↻ drain() {
  ⊤ ▷ j : Δ await next(jobs) ▸ ok │ empty
  j.ok ▷ ↑ drain()
  ⊤ ▷ □ over
} ▸ over
⊤ ▷ m : Δ mark(9) ▸ done
⊤ ▷ ■ ok",
    );
    let code = format!(
        "{code}\
async control job(n: u8) ■ {{ok}} uses log, clock
  ⊤ ▷ w : Δ await wait(n) ▸ ok │ cancelled
  w.ok ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
"
    );
    let owner = "\
behavior f {
  start { spawn job → begun }
  begun { cancel job → ending next job ▸ ok → ending │ empty → ended }
  ending { next job ▸ ok → ending │ empty → ended }
  ended { mark ▸ done → over }
  over { ■ ok }
}";
    let member = "\
behavior job {
  start { wait ▸ ok → came │ cancelled → over }
  came { mark ▸ done → over }
  over { ■ ok }
}";
    let one = (
        "f(1) with [wait -> ok; mark -> done; mark -> done]",
        "done ok",
    );
    let none = ("f(0) with [mark -> done]", "done ok");
    accepted(&code, owner, &[one, none]);
    accepted(&code, member, &[one, none]);
    accepted(&code, &format!("{owner}\n{member}"), &[one, none]);
    needs_each(
        &code,
        owner,
        &[
            (
                "spawn job → begun",
                "",
                one,
                "`spawn job` may begin in the state `start`",
            ),
            (
                "cancel job → ending ",
                "",
                none,
                "`cancel job` may begin in the state `begun`",
            ),
            (
                "ending { next job ▸ ok → ending │ empty → ended }",
                "ending { next job ▸ ok → ending }",
                one,
                "`next job` may complete with `empty` in the state `ending`",
            ),
            (
                "ended { mark ▸ done → over }",
                "ended {}",
                one,
                "`mark` may begin in the state `ended`",
            ),
        ],
    );
    needs_each(
        &code,
        member,
        &[
            (
                " │ cancelled → over",
                "",
                none,
                "`wait` may complete with `cancelled`",
            ),
            (
                "came { mark ▸ done → over }",
                "came {}",
                one,
                "`mark` may begin in the state `came`",
            ),
        ],
    );
}

/// `await first`: one operand completes, or the operations of the host are
/// cancelled one after the other.
#[test]
fn an_await_first() {
    let code = f(
        "async ",
        "\
⊤ ▷ d : Δ await first {
  a : wait(1) ▸ ok
  b : tick(1) ▸ ok
} ▸ cancelled
⊤ ▷ ■ ok",
    );
    let behavior = "\
behavior f {
  on { wait ▸ ok → over │ cancelled → between tick ▸ ok → over │ fault → off }
  between { tick ▸ cancelled → over }
  over { ■ ok }
  off {}
}";
    let wait = ("f(1) with [wait -> ok] waiting [0]", "done ok");
    let gone = ("f(1) with [tick -> cancelled] waiting [1]", "done ok");
    let fault = (
        "f(1) with [tick -> fault \"x\"] waiting [1]",
        "faulted \"x\"",
    );
    accepted(&code, behavior, &[wait, gone, fault]);
    needs_each(
        &code,
        behavior,
        &[
            (
                "wait ▸ ok → over │",
                "wait ▸",
                wait,
                "`wait` may complete with `ok`",
            ),
            (
                " │ cancelled → between",
                "",
                gone,
                "`wait` may complete with `cancelled`",
            ),
            (
                "tick ▸ cancelled → over",
                "",
                gone,
                "`tick` may complete with `cancelled` in the state `between`",
            ),
            (
                " │ fault → off",
                "",
                fault,
                "`tick` may complete with `fault`",
            ),
        ],
    );
}

/// The fault of a member arrives in each state in which the owner may wait at
/// its `await`: where it is reached, in the waits of what it awaits, and where
/// the host has completed the operation, but not in a state that it passes
/// within a turn.
#[test]
fn the_fault_of_a_member_arrives_where_the_owner_waits() {
    let code = f(
        "async ",
        "\
⊤ ▷ b : boundary {
  ⊤ ▷ ~jobs : tasks⟨fails⟩ := tasks⟨fails⟩()
  ⊤ ▷ spawn fails() into jobs
  ⊤ ▷ s : Δ await steps() ▸ ok
  ⊤ ▷ x : Δ await next(jobs) ▸ ok │ empty
  x.ok ▷ y : Δ await next(jobs) ▸ ok │ empty
  y.ok ▷ ⊥
} contingency (m: string) {
  ⊤ ▷ u : Δ undo(1) ▸ done
  ⊤ ▷ escalate
}
⊤ ▷ ■ ok",
    );
    let code = format!(
        "{code}\
async control fails() ■ {{ok}} faults uses clock
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ fault \"m\"
async control steps() ■ {{ok}} uses log, clock
  ⊤ ▷ a : Δ await wait(1) ▸ ok │ cancelled
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ k : Δ mark(2) ▸ done
  ⊤ ▷ b : Δ await wait(2) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
"
    );
    let undo = "undo ▸ done → over";
    let behavior = format!(
        "\
behavior f {{
  start {{ spawn fails → s0 }}
  s0 {{ wait ▸ ok → s1 │ cancelled → c1 {undo} }}
  s1 {{ mark ▸ done → m1 {undo} }}
  c1 {{ mark ▸ done → m1 undo ▸ done → over }}
  m1 {{ mark ▸ done → s2 }}
  s2 {{ wait ▸ ok → s3 │ cancelled → s3 undo ▸ done → over }}
  s3 {{ next fails ▸ ok → s4 │ empty → s5 undo ▸ done → over }}
  s4 {{ next fails ▸ ok → s5 │ empty → s5 undo ▸ done → over }}
  s5 {{ ■ ok }}
  over {{}}
}}"
    );
    let fault = "faulted \"m\"";
    let at_once = ("f(1) with [tick -> ok; undo -> done] waiting [1]", fault);
    let later = (
        "f(1) with [wait -> ok; mark -> done; mark -> done; tick -> ok; undo -> done] waiting [0, 1]",
        fault,
    );
    let last = (
        "f(1) with [wait -> ok; mark -> done; mark -> done; wait -> ok; tick -> ok; undo -> done] waiting [0, 0]",
        fault,
    );
    accepted(&code, &behavior, &[at_once, later, last]);
    let without = |state: &str| {
        let at = behavior.find(&format!("  {state} {{")).expect("the state");
        let end = at + behavior[at..].find('\n').expect("the end of the line");
        let line = behavior[at..end].replace(undo, "");
        format!("{}{line}{}", &behavior[..at], &behavior[end..])
    };
    let what = |state: &str| {
        format!(
            "`undo` may begin in the state `{state}` of the behavior of `f`, which does not list it"
        )
    };
    for (state, run) in [("s0", at_once), ("s2", later), ("s3", last)] {
        refused(&code, &without(state), run, &what(state));
    }
    // No run of the oracle completes an operation of the host and lets a
    // member have a turn before its task. A host may.
    for state in ["s1", "c1", "s4"] {
        refused_though_it_holds(&code, &without(state), &what(state));
    }
}

/// The fault of a member arrives in an async boundary that the owner supervises,
/// in the work and in the contingency.
#[test]
fn the_fault_of_a_member_arrives_in_a_boundary() {
    let code = f(
        "async ",
        "\
⊤ ▷ b : boundary {
  ⊤ ▷ ~jobs : tasks⟨fails⟩ := tasks⟨fails⟩()
  ⊤ ▷ spawn fails() into jobs
  ⊤ ▷ supervise guard()
  ⊤ ▷ x : Δ await next(jobs) ▸ ok │ empty
  x.ok ▷ y : Δ await next(jobs) ▸ ok │ empty
  y.ok ▷ ⊥
} contingency (m: string) {
  ⊤ ▷ u : Δ undo(1) ▸ done
  ⊤ ▷ escalate
}
⊤ ▷ ■ ok",
    );
    let code = format!(
        "{code}\
async control fails() ■ {{ok}} faults uses clock
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ fault \"m\"
async boundary guard() {{
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ a : Δ await wait(1) ▸ ok │ cancelled
  ⊤ ▷ terminate
}} contingency (m: string) {{
  ⊤ ▷ terminate
}}
"
    );
    let behavior = "\
behavior f {
  start { spawn fails → s0 }
  s0 { mark ▸ done → s1 undo ▸ done → over }
  s1 { wait ▸ ok → s2 │ cancelled → s2 undo ▸ done → over }
  s2 { next fails ▸ ok → s2 │ empty → s2 undo ▸ done → over ■ ok }
  over {}
}";
    let run = (
        "f(1) with [mark -> done; tick -> ok; undo -> done] waiting [1]",
        "faulted \"m\"",
    );
    accepted(&code, behavior, &[run]);
    let less = behavior.replacen("cancelled → s2 undo ▸ done → over", "cancelled → s2", 1);
    refused(&code, &less, run, "`undo` may begin in the state `s1`");
}

/// What an awaited control waits for in turn is a wait of its own: another
/// control, an async boundary, each operand of an `await first` that the host
/// has completed, and the end of its chain of `cancelled`. The certificate has
/// each of these states, and the kernel needs it.
#[test]
fn the_waits_of_what_an_awaited_control_awaits() {
    let code = |form: &str| {
        let owner = "\
⊤ ▷ b : boundary {
  ⊤ ▷ ~jobs : tasks⟨fails⟩ := tasks⟨fails⟩()
  ⊤ ▷ spawn fails() into jobs
  ⊤ ▷ s : Δ await steps() ▸ ok
  ⊤ ▷ x : Δ await next(jobs) ▸ ok │ empty
  x.ok ▷ y : Δ await next(jobs) ▸ ok │ empty
  y.ok ▷ ⊥
} contingency (m: string) {
  ⊤ ▷ u : Δ undo(1) ▸ done
  ⊤ ▷ escalate
}
⊤ ▷ ■ ok";
        let form = form.replace('\n', "\n  ");
        format!(
            "{}\
async control fails() ■ {{ok}} faults uses clock
  ⊤ ▷ t : Δ await tick(9) ▸ ok │ cancelled
  ⊤ ▷ fault \"m\"
async control steps() ■ {{ok}} faults uses log, clock
  {form}
  ⊤ ▷ k : Δ mark(9) ▸ done
  ⊤ ▷ ■ ok
async control below() ■ {{ok}} uses log, clock
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ a : Δ await wait(1) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
async boundary guard() {{
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ a : Δ await wait(1) ▸ ok │ cancelled
  ⊤ ▷ terminate
}} contingency (m: string) {{
  ⊤ ▷ terminate
}}
",
            f("async ", owner)
        )
    };
    let passes = "\
  start { spawn fails → s0 }
  s0 { mark ▸ done → s1 undo ▸ done → over }
  s1 { wait ▸ ok → s2 │ cancelled → s3 undo ▸ done → over }
  s2 { mark ▸ done → end undo ▸ done → over }
  s3 { mark ▸ done → end undo ▸ done → over }";
    let first = "\
  start { spawn fails → s0 }
  s0 { wait ▸ ok → s1 │ cancelled → between tick ▸ ok → s2 │ fault → s3 undo ▸ done → over }
  between { tick ▸ cancelled → s4 }
  s1 { mark ▸ done → end undo ▸ done → over }
  s2 { mark ▸ done → end undo ▸ done → over }
  s3 { undo ▸ done → over }
  s4 { mark ▸ done → end undo ▸ done → over }";
    let forms = [
        ("⊤ ▷ d : Δ await below() ▸ ok", passes, 1, 1),
        ("⊤ ▷ supervise guard()", passes, 1, 1),
        (
            "\
⊤ ▷ d : Δ await first {
  a : wait(1) ▸ ok
  b : tick(1) ▸ ok
} ▸ cancelled",
            first,
            0,
            2,
        ),
    ];
    for (form, lines, marks, waiting) in forms {
        let code = code(form);
        let end = "\
  end { next fails ▸ ok → end │ empty → end undo ▸ done → over ■ ok }
  over {}";
        let behavior = format!("behavior f {{\n{lines}\n{end}\n}}");
        let marks = "mark -> done; ".repeat(marks);
        let run = format!("f(1) with [{marks}tick -> ok; undo -> done] waiting [{waiting}]");
        let checked = accepted(&code, &behavior, &[(&run, "faulted \"m\"")]);
        let proof = &checked.policies.proofs[0];
        let name = |body: usize| checked.policies.skeletons[&body].name.as_str();
        let steps = proof.table.beginnings.iter();
        let steps: Vec<_> = steps.filter(|one| name(one.body) == "steps").collect();
        assert_eq!(steps.len(), 1, "{form}");
        let waits = steps[0].summary.waits.iter();
        let waits: BTreeSet<&str> = waits
            .map(|state| proof.machine.states[*state].name.as_str())
            .collect();
        let states = lines.lines().filter(|line| line.contains("undo"));
        let states: BTreeSet<&str> = states
            .map(|line| line.trim_start().split(' ').next().expect("a name"))
            .collect();
        assert_eq!(waits, states, "{form}");
        for state in states {
            let line = lines
                .lines()
                .find(|line| line.trim_start().starts_with(&format!("{state} ")));
            let line = line.expect("the state");
            let less = line.replace("undo ▸ done → over ", "");
            refused_though_it_holds(
                &code,
                &behavior.replacen(line, &less, 1),
                &format!("`undo` may begin in the state `{state}` of the behavior of `f`"),
            );
        }
    }
}

/// A `next` in an `await first` is a step like one that stands alone.
#[test]
fn a_next_in_an_await_first() {
    let code = f(
        "async ",
        "\
⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
⊤ ▷ spawn job() into jobs
⊤ ▷ d : Δ await first {
  n : next(jobs) ▸ ok │ empty
  w : wait(1) ▸ ok
} ▸ cancelled
⊤ ▷ l : ↻ drain() {
  ⊤ ▷ j : Δ await next(jobs) ▸ ok │ empty
  j.ok ▷ ↑ drain()
  ⊤ ▷ □ over
} ▸ over
⊤ ▷ ■ ok",
    );
    let code = format!("{code}async control job() ■ {{ok}}\n  ⊤ ▷ ■ ok\n");
    let behavior = "\
behavior f {
  start { spawn job → begun }
  begun { next job ▸ ok → after │ empty → after wait ▸ ok → after │ cancelled → after }
  after { next job ▸ ok → after │ empty → over }
  over { ■ ok }
}";
    let run = ("f(1) with []", "done ok");
    accepted(&code, behavior, &[run]);
    needs_each(
        &code,
        behavior,
        &[
            (
                "begun { next job ▸ ok → after │ empty → after ",
                "begun { ",
                run,
                "`next job` may begin in the state `begun`",
            ),
            (
                "begun { next job ▸ ok → after │ ",
                "begun { next job ▸ ",
                run,
                "`next job` may complete with `ok` in the state `begun`",
            ),
        ],
    );
}

/// The policies of a control and its behavior are checked beside each other.
#[test]
fn a_policy_and_a_behavior() {
    let code = f("", "⊤ ▷ m : Δ mark(n) ▸ done\n⊤ ▷ ■ ok");
    let policy = "policy once { fresh { mark ▸ done → spent } spent { mark → ⊥ } }\nrequire f satisfies once";
    let behavior = "behavior f { on { mark ▸ done → on ■ ok } }";
    let run = ("f(1) with [mark -> done]", "done ok");
    let checked = accepted(&code, &format!("{policy}\n{behavior}"), &[run]);
    let kinds: Vec<bool> = checked
        .policies
        .proofs
        .iter()
        .map(|proof| proof.machine.is_behavior)
        .collect();
    assert_eq!(kinds, [false, true]);
}

/// The kernel decides by itself: it refuses the certificate of a program that
/// is accepted where the behavior in it has a line or a way to complete less,
/// or an exit.
#[test]
fn the_kernel_holds_a_behavior_to_its_lines() {
    let code = f(
        "async ",
        "\
⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
⊤ ▷ spawn job(n) into jobs
⊤ ▷ cancel jobs
⊤ ▷ l : ↻ drain() {
  ⊤ ▷ j : Δ await next(jobs) ▸ ok │ empty
  j.ok ▷ ↑ drain()
  ⊤ ▷ □ over
} ▸ over
⊤ ▷ d : Δ await first {
  a : wait(1) ▸ ok
  b : tick(1) ▸ ok
} ▸ cancelled
⊤ ▷ r : Δ risk(n) ▸ ok │ late
r.late ▷ ■ no
⊤ ▷ ■ ok",
    );
    let code = format!("{code}async control job(n: u8) ■ {{ok}}\n  ⊤ ▷ ■ ok\n");
    let behavior = "\
behavior f {
  start { spawn job → begun }
  begun { cancel job → ending }
  ending { next job ▸ ok → ending │ empty → ended }
  ended { wait ▸ ok → last │ cancelled → between tick ▸ ok → last │ fault → over }
  between { tick ▸ cancelled → last }
  last { risk ▸ ok → good │ late → bad │ fault → over }
  good { ■ ok }
  bad { ■ no }
  over {}
}";
    let run = ("f(1) with [wait -> ok; risk -> ok] waiting [0]", "done ok");
    let checked = accepted(&code, behavior, &[run]);
    let mut count = 0;
    let mut refuses = |change: &dyn Fn(&mut Vec<MachineState>), what: String| {
        let mut policed = checked.policies.clone();
        change(&mut policed.proofs[0].machine.states);
        let mut changed = checked.clone();
        changed.policies = policed;
        assert!(changed.revalidate().is_err(), "{what}");
        count += 1;
    };
    for (at, state) in checked.policies.proofs[0].machine.states.iter().enumerate() {
        for (event, rule) in &state.lines {
            let what = format!("`{}` without {event:?}", state.name);
            let less = |states: &mut Vec<MachineState>| {
                states[at].lines.remove(event);
            };
            refuses(&less, what.clone());
            let PolicyRule::Steps {
                alternatives,
                fault,
            } = rule
            else {
                panic!("a line that forbids");
            };
            let ways = (0..alternatives.len()).map(Some).chain(fault.map(|_| None));
            for way in ways {
                let lists = |rule: &mut PolicyRule| -> bool {
                    let PolicyRule::Steps {
                        alternatives,
                        fault,
                    } = rule
                    else {
                        return false;
                    };
                    let target = match way {
                        Some(way) => &mut alternatives[way],
                        None => fault.as_mut().expect("a fault"),
                    };
                    std::mem::replace(target, PolicyTarget::Forbidden) != PolicyTarget::Forbidden
                };
                if lists(&mut rule.clone()) {
                    let less = |states: &mut Vec<MachineState>| {
                        lists(states[at].lines.get_mut(event).expect("the line"));
                    };
                    refuses(&less, format!("{what}, {way:?}"));
                }
            }
        }
        for exit in 0..2 {
            if !state.no_exit.contains(&exit) {
                let less = |states: &mut Vec<MachineState>| {
                    states[at].no_exit.insert(exit);
                };
                refuses(&less, format!("`{}` without exit {exit}", state.name));
            }
        }
    }
    // Seven lines, twelve ways to complete and two exits.
    assert_eq!(count, 21);
    // A behavior is of one thread.
    let mut changed = checked.clone();
    changed.policies.proofs[0].table.turns.roots.insert((0, 1));
    assert!(changed.revalidate().is_err());
    let mut changed = checked.clone();
    changed.policies.proofs[0].machine.is_behavior = false;
    assert!(changed.revalidate().is_err(), "a policy has turns");
}
