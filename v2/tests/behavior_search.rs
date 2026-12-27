//! The machine that is found for a control ([U33] of `docs/v2/surface.md`).
//! Each program has the machine that was worked out by hand. The checker has to
//! accept what is found, the runs of the oracle keep it, and it is the smallest:
//! without any of its lines, ways to complete or exits the checker refuses it.

use villanelle_v2::check::{self, Behavior};
use villanelle_v2::syntax::{BehaviorDecl, BehaviorRule, Declaration};
use villanelle_v2::{load, resolve, script, text};

const HOST: &str = "\
contingent extern control mark(n: u8) ■ {done} uses log
contingent extern control undo(n: u8) ■ {done} uses log
extern control ping(n: u8) ■ {ok │ late ⇐ n > 5} uses net
extern control risk(n: u8) ■ {ok │ late} faults uses net
extern async control wait(n: u8) ■ {ok │ cancelled} uses clock
extern async control tick(n: u8) ■ {ok │ cancelled} faults uses clock
";

/// The public control `f` with these statements, and what is declared beside it.
fn f(head: &str, statements: &str, beside: &str) -> String {
    let lines: Vec<String> = statements.lines().map(|line| format!("  {line}")).collect();
    let lines = lines.join("\n");
    format!(
        "{HOST}pub {head}control f(n: u8) ■ {{ok │ no}} faults uses log, net, clock\n{lines}\n{beside}"
    )
}

/// The declarations of behaviors in a text, each as it is printed.
fn printed(behaviors: &str) -> Vec<String> {
    let program = text::parse(behaviors).unwrap_or_else(|error| panic!("{error}\n{behaviors}"));
    let declarations = program.declarations.iter();
    let behaviors = declarations.map(|declaration| match declaration {
        Declaration::Behavior(behavior) => behavior.print(),
        _ => panic!("a behavior"),
    });
    behaviors.collect()
}

/// A behavior without one of the things that it lists, for each of them.
fn with_one_less(behavior: &BehaviorDecl) -> Vec<(String, BehaviorDecl)> {
    let mut out = Vec::new();
    for (at, state) in behavior.states.iter().enumerate() {
        for (line, one) in state.lines.iter().enumerate() {
            let mut less = behavior.clone();
            less.states[at].lines.remove(line);
            out.push((format!("`{}` without {:?}", state.name, one.rule), less));
            let (BehaviorRule::Operation(_, steps) | BehaviorRule::Next(_, steps)) = &one.rule
            else {
                continue;
            };
            if steps.len() < 2 {
                continue;
            }
            for step in 0..steps.len() {
                let mut less = behavior.clone();
                let (BehaviorRule::Operation(_, steps) | BehaviorRule::Next(_, steps)) =
                    &mut less.states[at].lines[line].rule
                else {
                    unreachable!("the same line");
                };
                let gone = steps.remove(step);
                out.push((format!("`{}` without {gone:?}", state.name), less));
            }
        }
    }
    out
}

/// What is found for `code` is `expected`, the checker accepts it, and the runs
/// keep it. The checker refuses it where it lists one thing less.
#[track_caller]
fn found(code: &str, expected: &str, runs: &[(&str, &str)]) -> Vec<Behavior> {
    let behaviors = found_with_more(code, expected, runs);
    let program = load(code).expect("a program");
    let declarations: Vec<BehaviorDecl> = behaviors
        .iter()
        .map(|behavior| behavior.declaration.clone())
        .collect();
    let mut count = 0;
    for (at, behavior) in declarations.iter().enumerate() {
        for (what, less) in with_one_less(behavior) {
            let mut all = declarations.clone();
            all[at] = less;
            let program = resolve::with_behaviors(&program, &all).expect("a program");
            let Err(error) = check::check(&program) else {
                panic!("`{}` can do with less: {what}\n{code}", behavior.control);
            };
            assert_eq!(error.clause, "PL8", "{error}\n{code}");
            count += 1;
        }
    }
    assert!(count > 0, "nothing is listed");
    behaviors
}

/// The same for a machine that is larger than the control needs.
#[track_caller]
fn found_with_more(code: &str, expected: &str, runs: &[(&str, &str)]) -> Vec<Behavior> {
    let program = load(code).unwrap_or_else(|error| panic!("{error}\n{code}"));
    let behaviors = check::behaviors(&program).unwrap_or_else(|error| panic!("{error}\n{code}"));
    let all: Vec<String> = behaviors
        .iter()
        .map(|behavior| behavior.declaration.print())
        .collect();
    assert_eq!(all.join("\n"), printed(expected).join("\n"), "{code}");
    let declarations: Vec<BehaviorDecl> = behaviors
        .iter()
        .map(|behavior| behavior.declaration.clone())
        .collect();
    let with = resolve::with_behaviors(&program, &declarations).expect("a program");
    let checked = check::check(&with).unwrap_or_else(|error| panic!("{error}\n{code}{expected}"));
    checked.revalidate().expect("the certificates are valid");
    for (run, end) in runs {
        let source = format!("{code}{expected}\n//! run {run} => {end}\n");
        let report = script::check(&source);
        assert_eq!(report.failures, Vec::<String>::new(), "{source}");
        assert_eq!(report.runs, 1, "{source}");
    }
    behaviors
}

/// Alternatives lead to states, a loop goes round in one, and a state is told
/// from another by its exits too.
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
        "",
    );
    let behavior = "\
behavior f {
  start { risk ▸ ok → start │ late → risk_late │ fault → risk_fault ■ ok }
  risk_late { undo ▸ done → undo_done }
  risk_fault {}
  undo_done { ■ no }
}";
    let runs = [
        ("f(2) with [risk -> ok; risk -> ok]", "done ok"),
        ("f(1) with [risk -> late; undo -> done]", "done no"),
        ("f(1) with [risk -> fault \"x\"]", "faulted \"x\""),
    ];
    let behaviors = found(&code, behavior, &runs);
    assert!(!behaviors[0].is_larger && !behaviors[0].is_member);
}

/// A decision far back is kept for as long as a statement names it, and no
/// longer. Of two histories that go on alike there is one state.
#[test]
fn a_decision_is_kept_while_it_is_named() {
    let code = f(
        "",
        "\
⊤ ▷ a : Δ ping(n) ▸ ok │ late
⊤ ▷ b : Δ risk(n) ▸ ok │ late
a.late ▷ u : Δ undo(1) ▸ done
⊤ ▷ m : Δ mark(1) ▸ done
⊤ ▷ ■ ok",
        "",
    );
    let behavior = "\
behavior f {
  start { ping ▸ ok → ping_ok │ late → ping_late }
  ping_ok { risk ▸ ok → risk_ok │ late → risk_ok │ fault → risk_fault }
  ping_late { risk ▸ ok → risk_ok_2 │ late → risk_ok_2 │ fault → risk_fault }
  risk_ok { mark ▸ done → mark_done }
  risk_fault {}
  risk_ok_2 { undo ▸ done → risk_ok }
  mark_done { ■ ok }
}";
    let run = (
        "f(6) with [ping -> late; risk -> ok; undo -> done; mark -> done]",
        "done ok",
    );
    found(&code, behavior, &[run]);
}

/// Forty-eight decisions that nothing names make a state each, and not one for
/// each of their combinations.
#[test]
fn many_decisions_are_as_many_states() {
    let statements: Vec<String> = (0..48)
        .map(|at| {
            format!("⊤ ▷ d{at} : Δ risk(n) ▸ ok │ late\nd{at}.late ▷ m{at} : Δ mark(n) ▸ done")
        })
        .collect();
    let code = f("", &format!("{}\n⊤ ▷ ■ ok", statements.join("\n")), "");
    let program = load(&code).expect("a program");
    let behaviors = check::behaviors(&program).expect("behaviors");
    // Before each `risk`, before each `mark`, after a fault and at the end.
    assert_eq!(behaviors[0].declaration.states.len(), 48 + 48 + 2);
}

/// A test, a `take`, and a decision on an outcome that was captured are no
/// events. The last has the alternative of its capture.
#[test]
fn a_captured_outcome_is_decided_as_it_was() {
    let code = f(
        "",
        "\
⊤ ▷ x := capture risk(n)
⊤ ▷ m : Δ mark(1) ▸ done
⊤ ▷ d : Δ outcome(▾x) ▸ ok │ late
d.late ▷ u : Δ undo(1) ▸ done
d.late ▷ ■ no
⊤ ▷ ■ ok",
        "",
    );
    let behavior = "\
behavior f {
  start { risk ▸ ok → risk_ok │ late → risk_late │ fault → risk_fault }
  risk_ok { mark ▸ done → mark_done }
  risk_late { mark ▸ done → mark_done_2 }
  risk_fault {}
  mark_done { ■ ok }
  mark_done_2 { undo ▸ done → undo_done }
  undo_done { ■ no }
}";
    let run = (
        "f(1) with [risk -> late; mark -> done; undo -> done]",
        "done no",
    );
    found(&code, behavior, &[run]);
}

/// The facts exclude an alternative, and it is not listed.
#[test]
fn what_cannot_happen_is_not_listed() {
    let of = |argument: &str| {
        let ping = format!("⊤ ▷ p : Δ ping({argument}) ▸ ok │ late\np.late ▷ ■ no\n⊤ ▷ ■ ok");
        f("", &ping, "")
    };
    let never = "\
behavior f {
  start { ping ▸ ok → ping_ok }
  ping_ok { ■ ok }
}";
    found(&of("5"), never, &[("f(1) with [ping -> ok]", "done ok")]);
    let either = "\
behavior f {
  start { ping ▸ ok → ping_ok │ late → ping_late }
  ping_ok { ■ ok }
  ping_late { ■ no }
}";
    found(&of("n"), either, &[("f(6) with [ping -> late]", "done no")]);
}

/// What the program's own controls do is done where they are called, run,
/// awaited or supervised. How one exits decides what follows.
#[test]
fn what_is_done_below() {
    let beside = "\
control quiet(n: u8) ■ {ok │ no}
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ no
  ⊤ ▷ ■ ok
control down(n: u8) ■ {ok │ no} uses net, log
  ⊤ ▷ p : Δ ping(n) ▸ ok │ late
  ⊤ ▷ m : Δ mark(n) ▸ done
  p.late ▷ ■ no
  ⊤ ▷ ■ ok
async control job(n: u8) ■ {ok │ no} uses net, log
  ⊤ ▷ p : Δ ping(n) ▸ ok │ late
  ⊤ ▷ m : Δ mark(n) ▸ done
  p.late ▷ ■ no
  ⊤ ▷ ■ ok
";
    let behavior = "\
behavior f {
  start { ping ▸ ok → ping_ok │ late → ping_late }
  ping_ok { mark ▸ done → mark_done }
  ping_late { mark ▸ done → mark_done_2 }
  mark_done { ■ ok }
  mark_done_2 { undo ▸ done → undo_done }
  undo_done { ■ no }
}";
    let run = (
        "f(6) with [ping -> late; mark -> done; undo -> done]",
        "done no",
    );
    for (head, form) in [
        ("", "Δ down(n)"),
        ("", "Δ run job(n)"),
        ("async ", "Δ await job(n)"),
    ] {
        let body = format!(
            "\
⊤ ▷ q : Δ quiet(n) ▸ ok │ no
⊤ ▷ d : {form} ▸ ok │ no
d.no ▷ u : Δ undo(1) ▸ done
d.no ▷ ■ no
⊤ ▷ ■ ok"
        );
        found(&f(head, &body, beside), behavior, &[run]);
    }
}

/// A fault leads to the contingency around it, of a lexical boundary and of a
/// named one, and the run goes on after the boundary or ends.
#[test]
fn a_fault_leads_to_a_contingency() {
    let code = f(
        "",
        "\
⊤ ▷ supervise guard()
⊤ ▷ l : ↻ again() {
  ⊤ ▷ b : boundary {
    ⊤ ▷ r : Δ risk(1) ▸ ok │ late
  } contingency (m: string) {
    ⊤ ▷ u : Δ undo(1) ▸ done
    ⊤ ▷ recover ↑ again()
  }
  ⊤ ▷ □ over
} ▸ over
⊤ ▷ ■ ok",
        "\
boundary guard() {
  ⊤ ▷ r : Δ risk(2) ▸ ok │ late
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ u : Δ mark(1) ▸ done
  ⊤ ▷ terminate
}
",
    );
    let behavior = "\
behavior f {
  start { risk ▸ ok → risk_ok │ late → risk_ok │ fault → risk_fault }
  risk_ok { risk ▸ ok → risk_ok_2 │ late → risk_ok_2 │ fault → risk_fault_2 }
  risk_fault { mark ▸ done → risk_ok }
  risk_ok_2 { ■ ok }
  risk_fault_2 { undo ▸ done → risk_ok }
}";
    let run = (
        "f(1) with [risk -> fault \"a\"; mark -> done; risk -> fault \"b\"; undo -> done; risk -> ok]",
        "done ok",
    );
    found(&code, behavior, &[run]);
}

/// `spawn`, `cancel` and `next` are events of the owner. The member has a
/// machine of its own after it, and none of its events are the owner's.
#[test]
fn a_task_set_and_its_members() {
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
        "\
async control job(n: u8) ■ {ok} uses log, clock
  ⊤ ▷ w : Δ await wait(n) ▸ ok │ cancelled
  w.ok ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
",
    );
    let behaviors = "\
behavior f {
  start { spawn job → spawn_job }
  spawn_job { cancel job → cancel_job next job ▸ ok → cancel_job │ empty → next_job_empty }
  cancel_job { next job ▸ ok → cancel_job │ empty → next_job_empty }
  next_job_empty { mark ▸ done → mark_done }
  mark_done { ■ ok }
}
behavior job {
  start { wait ▸ ok → wait_ok │ cancelled → wait_cancelled }
  wait_ok { mark ▸ done → wait_cancelled }
  wait_cancelled { ■ ok }
}";
    let runs = [
        (
            "f(1) with [wait -> ok; mark -> done; mark -> done]",
            "done ok",
        ),
        ("f(0) with [mark -> done]", "done ok"),
    ];
    let behaviors = found(&code, behaviors, &runs);
    let members: Vec<bool> = behaviors.iter().map(|one| one.is_member).collect();
    assert_eq!(members, [false, true]);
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
a.ok ▷ m : Δ mark(1) ▸ done
d.cancelled ▷ ■ no
⊤ ▷ ■ ok",
        "",
    );
    let behavior = "\
behavior f {
  start {
    wait ▸ ok → wait_ok │ cancelled → wait_cancelled
    tick ▸ ok → tick_ok │ fault → tick_fault
  }
  wait_ok { mark ▸ done → tick_ok }
  wait_cancelled { tick ▸ cancelled → tick_cancelled }
  tick_ok { ■ ok }
  tick_fault {}
  tick_cancelled { ■ no }
}";
    let runs = [
        (
            "f(1) with [wait -> ok; mark -> done] waiting [0]",
            "done ok",
        ),
        ("f(1) with [tick -> cancelled] waiting [1]", "done no"),
        (
            "f(1) with [tick -> fault \"x\"] waiting [1]",
            "faulted \"x\"",
        ),
    ];
    found(&code, behavior, &runs);
}

/// The fault of a member arrives in each state in which its owner may wait, so
/// each of them has the event of the contingency: where the control that it
/// awaits waits, where the host has completed the operation, but not where the
/// control passes within a turn.
#[test]
fn the_fault_of_a_member_arrives_where_the_owner_waits() {
    let owner = |form: &str| {
        format!(
            "\
⊤ ▷ b : boundary {{
  ⊤ ▷ ~jobs : tasks⟨fails⟩ := tasks⟨fails⟩()
  ⊤ ▷ spawn fails() into jobs
  {form}
  ⊤ ▷ x : Δ await next(jobs) ▸ ok │ empty
  x.ok ▷ y : Δ await next(jobs) ▸ ok │ empty
  y.ok ▷ ⊥
}} contingency (m: string) {{
  ⊤ ▷ u : Δ undo(1) ▸ done
  ⊤ ▷ escalate
}}
⊤ ▷ ■ ok"
        )
    };
    let beside = "\
async control fails() ■ {ok} faults uses clock
  ⊤ ▷ t : Δ await tick(9) ▸ ok │ cancelled
  ⊤ ▷ fault \"m\"
async control steps() ■ {ok} uses log, clock
  ⊤ ▷ a : Δ await wait(1) ▸ ok │ cancelled
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ k : Δ mark(2) ▸ done
  ⊤ ▷ ■ ok
async boundary guard() {
  ⊤ ▷ a : Δ await wait(1) ▸ ok │ cancelled
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ k : Δ mark(2) ▸ done
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
";
    // Once a member came, one that comes no more is not known to be the only
    // one.
    let behaviors = "\
behavior f {
  start { spawn fails → spawn_fails }
  spawn_fails { undo ▸ done → undo_done wait ▸ ok → wait_ok │ cancelled → wait_ok }
  undo_done {}
  wait_ok { mark ▸ done → mark_done undo ▸ done → undo_done }
  mark_done { mark ▸ done → mark_done_2 }
  mark_done_2 { undo ▸ done → undo_done next fails ▸ ok → next_fails_ok │ empty → next_fails_empty }
  next_fails_ok { undo ▸ done → undo_done next fails ▸ empty → next_fails_empty }
  next_fails_empty { ■ ok }
}
behavior fails {
  start { tick ▸ ok → tick_ok │ cancelled → tick_ok │ fault → tick_ok }
  tick_ok {}
}";
    let runs = [
        (
            "f(1) with [tick -> ok; undo -> done] waiting [1]",
            "faulted \"m\"",
        ),
        (
            "f(1) with [wait -> ok; mark -> done; mark -> done; tick -> ok; undo -> done] waiting [0, 0]",
            "faulted \"m\"",
        ),
    ];
    for form in ["⊤ ▷ s : Δ await steps() ▸ ok", "⊤ ▷ supervise guard()"] {
        found(&f("async ", &owner(form), beside), behaviors, &runs);
    }
}

/// A control that calls itself has one copy in its machine, and an end of it
/// goes on after every call. So the machine has runs that the control has not,
/// and that is said.
#[test]
fn a_recursive_control_has_a_larger_machine() {
    let code = f(
        "",
        "\
⊤ ▷ d : Δ down(n) ▸ ok
⊤ ▷ ■ ok",
        "\
control down(n: u8) ■ {ok} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ d : Δ down(n - 1) ▸ ok
  ⊤ ▷ u : Δ undo(n) ▸ done
  ⊤ ▷ ■ ok
",
    );
    let behavior = "\
behavior f {
  start { mark ▸ done → mark_done ■ ok }
  mark_done { mark ▸ done → mark_done undo ▸ done → undo_done }
  undo_done { undo ▸ done → undo_done ■ ok }
}";
    let run = (
        "f(2) with [mark -> done; mark -> done; undo -> done; undo -> done]",
        "done ok",
    );
    let behaviors = found_with_more(&code, behavior, &[run]);
    assert!(behaviors[0].is_larger);
}

/// A control with a callable parameter has one machine for all its instances,
/// and an event names the control.
#[test]
fn the_instances_of_a_control_have_one_machine() {
    let code = f(
        "async ",
        "\
⊤ ▷ ~jobs : tasks⟨asks⟩ := tasks⟨asks⟩()
⊤ ▷ spawn asks(n, same) into jobs
⊤ ▷ spawn asks(n, one) into jobs
⊤ ▷ l : ↻ drain() {
  ⊤ ▷ j : Δ await next(jobs) ▸ ok │ empty
  j.ok ▷ ↑ drain()
  ⊤ ▷ □ over
} ▸ over
⊤ ▷ ■ ok",
        "\
function same(x: u8) → u8 := x
function one(x: u8) → u8 := 1
async control asks(n: u8, of: (u8) → u8) ■ {ok} uses log
  ⊤ ▷ m : Δ mark(of(n)) ▸ done
  ⊤ ▷ ■ ok
",
    );
    let behaviors = "\
behavior f {
  start { spawn asks → spawn_asks }
  spawn_asks { spawn asks → spawn_asks_2 }
  spawn_asks_2 { next asks ▸ ok → spawn_asks_2 │ empty → next_asks_empty }
  next_asks_empty { ■ ok }
}
behavior asks {
  start { mark ▸ done → mark_done }
  mark_done { ■ ok }
}";
    let run = ("f(1) with [mark -> done; mark -> done]", "done ok");
    found(&code, behaviors, &[run]);
}
