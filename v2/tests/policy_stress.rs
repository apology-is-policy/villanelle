//! Policies of controls with many independent decisions (step 2 of the order
//! of work in `docs/v2/behavior-proposal.md`; the exit of phase 6 names a
//! control with 48). Such a control has 2⁴⁸ histories. The work of the check is
//! held in counts, which are the same on every machine.

use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::counts::{self, Counts};
use villanelle_v2::{certificate, load, script};

const HOST: &str = "\
extern control ping(n: u8) ■ {ok │ late} uses net
contingent extern control undo(n: u8) ■ {done} uses log
";

/// Whether the number of late answers, less those that were undone, is even:
/// the state is a function of every decision so far. Nobody ends with an odd
/// one.
const EVEN: &str = "\
policy even {
  even { ping ▸ ok → even │ late → odd undo ▸ done → odd }
  odd { ping ▸ ok → odd │ late → even undo ▸ done → even ■ → ⊥ }
}
require f satisfies even
";

/// One late answer at a time, and nobody ends with one.
const AT_ONCE: &str = "\
policy at_once {
  clear { ping ▸ ok → clear │ late → owed undo → ⊥ }
  owed { ping → ⊥ undo ▸ done → clear ■ → ⊥ }
}
require f satisfies at_once
";

/// A control that decides `count` times and undoes what was late, but for the
/// decision `forgets`.
#[derive(Clone, Copy)]
struct Shape {
    /// Whether everything is undone after the last decision, and not each
    /// after its own.
    at_the_end: bool,
    /// Whether a control of the program asks the host.
    calls: bool,
}

const AFTER_ALL: Shape = Shape {
    at_the_end: true,
    calls: false,
};
const EACH: Shape = Shape {
    at_the_end: false,
    calls: false,
};
const BY_CALLS: Shape = Shape {
    at_the_end: false,
    calls: true,
};

fn program(shape: Shape, count: usize, forgets: Option<usize>) -> String {
    let asks = if shape.calls { "ask" } else { "ping" };
    let decision = |i: usize| format!("  ⊤ ▷ a{i} : Δ {asks}({i}) ▸ ok │ late\n");
    let undone = |i: usize| match forgets {
        Some(forgets) if forgets == i => String::new(),
        _ => format!("  a{i}.late ▷ u{i} : Δ undo({i}) ▸ done\n"),
    };
    let body: String = if shape.at_the_end {
        let first = (0..count).map(decision);
        first.chain((0..count).map(undone)).collect()
    } else {
        (0..count).map(|i| decision(i) + &undone(i)).collect()
    };
    let ask = "control ask(n: u8) ■ {ok │ late} uses net
  ⊤ ▷ d : Δ ping(n) ▸ ok │ late
  d.ok ▷ ■ ok
  ⊤ ▷ ■ late
";
    let ask = if shape.calls { ask } else { "" };
    format!("{HOST}{ask}control f() ■ {{ok}} uses log, net\n{body}  ⊤ ▷ ■ ok\n")
}

fn check(source: &str) -> (Result<CheckedProgram, Error>, Counts) {
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let before = counts::now();
    let checked = check::check(&program);
    (checked, counts::now().since(&before))
}

/// Accepts the control of this shape under the policy, with certificates that
/// a kernel of its own validates in memory and as text. Gives the work of the
/// check with the policy.
#[track_caller]
fn accepted(shape: Shape, policy: &str, count: usize) -> (CheckedProgram, Counts) {
    let (checked, work) = check(&(program(shape, count, None) + policy));
    let checked = checked.unwrap_or_else(|error| panic!("{error}"));
    checked.revalidate().expect("the certificates are valid");
    let text = checked.certificate_text().expect("a text");
    assert_eq!(certificate::validate(&text), Ok(checked.count()));
    (checked, work)
}

/// The answers of the host in their order, late for the decisions in `late`.
fn answers(shape: Shape, count: usize, late: &[usize], forgets: Option<usize>) -> String {
    let mut first = Vec::new();
    let mut last = Vec::new();
    for i in 0..count {
        let is_late = late.contains(&i);
        first.push(format!("ping -> {}", if is_late { "late" } else { "ok" }));
        if is_late && forgets != Some(i) {
            let to = if shape.at_the_end {
                &mut last
            } else {
                &mut first
            };
            to.push("undo -> done".to_string());
        }
    }
    first.append(&mut last);
    first.join("; ")
}

/// Runs the control of this shape under the policy.
#[track_caller]
fn runs(shape: Shape, policy: &str, late: &[usize], forgets: Option<usize>, end: &str) {
    let source = program(shape, 48, forgets) + policy;
    let answers = answers(shape, 48, late, forgets);
    let report = script::check(&format!("{source}//! run f() with [{answers}] => {end}\n"));
    assert_eq!(report.failures, Vec::<String>::new());
    assert_eq!(report.runs, 1);
}

/// 48 independent decisions, and a state that depends on all of them. The
/// policy holds because each late answer is undone after the last decision.
#[test]
fn a_control_with_48_decisions_is_checked_under_a_policy() {
    runs(AFTER_ALL, EVEN, &[], None, "done ok");
    runs(AFTER_ALL, EVEN, &[0, 17, 47], None, "done ok");
    let (checked, _) = accepted(AFTER_ALL, EVEN, 48);
    let [proof] = &checked.policies.proofs[..] else {
        panic!("one policy");
    };
    assert_eq!(proof.table.beginnings.len(), 1);

    // One of the 48 is forgotten. The history has the late answer that shows
    // it, and no other thing has to be known of it.
    let forgets = Some(17);
    runs(AFTER_ALL, EVEN, &[0, 47], forgets, "done ok");
    runs(AFTER_ALL, EVEN, &[0, 17, 47], forgets, "stuck X11 E-Settle");
    let (refused, _) = check(&(program(AFTER_ALL, 48, forgets) + EVEN));
    let error = refused.expect_err("one late answer is not undone");
    assert_eq!(error.clause, "PL6", "{error}");
    assert!(error.message.contains("exit"), "{error}");
    let history = error.counterexample.expect("a history").to_string();
    assert!(history.contains("a17.late"), "{history}");
}

/// The same decisions, each undone after its own, by the host's operation
/// itself and by a control of the program that is called 48 times.
#[test]
fn a_state_that_returns_after_each_of_48_decisions() {
    for (shape, bodies) in [(EACH, 1), (BY_CALLS, 2)] {
        runs(shape, AT_ONCE, &[0, 17, 47], None, "done ok");
        let (checked, _) = accepted(shape, AT_ONCE, 48);
        // Every call begins in one state, so its body is walked for one.
        let table = &checked.policies.proofs[0].table;
        assert_eq!(table.beginnings.len(), bodies);

        let forgets = Some(17);
        runs(shape, AT_ONCE, &[0, 47], forgets, "done ok");
        runs(shape, AT_ONCE, &[0, 17, 47], forgets, "stuck X11 E-Begin");
        let (refused, _) = check(&(program(shape, 48, forgets) + AT_ONCE));
        let error = refused.expect_err("one late answer is not undone");
        assert_eq!(error.clause, "PL6", "{error}");
        // Where a control asks the host, it is refused there, and the way
        // there has the history of the call.
        assert!(error.to_string().contains("a17.late"), "{error}");
    }
}

/// The number of late answers that are not undone, modulo `states`.
fn modulo(states: usize) -> String {
    let lines = (0..states).map(|at| {
        let up = (at + 1) % states;
        let down = (at + states - 1) % states;
        let exit = if at == 0 { "" } else { " ■ → ⊥" };
        format!("  q{at} {{ ping ▸ ok → q{at} │ late → q{up} undo ▸ done → q{down}{exit} }}\n")
    });
    let lines: String = lines.collect();
    format!("policy modulo {{\n{lines}}}\nrequire f satisfies modulo\n")
}

/// The work never grows with the number of histories. Twice the decisions
/// take four times the nodes, as they do without a policy (each formula has a
/// node for each decision before it). Twice the states take four times the
/// nodes too: each state has a formula, whose nodes tell the states apart.
#[test]
fn the_work_of_a_policy_grows_with_the_square_of_the_decisions() {
    let cases = [(AFTER_ALL, EVEN), (EACH, AT_ONCE), (BY_CALLS, AT_ONCE)];
    for (shape, policy) in cases {
        let [few, half, whole] = [12, 24, 48].map(|count| accepted(shape, policy, count).1);
        for (less, more) in [(few, half), (half, whole)] {
            assert!(more.nodes * 10 <= less.nodes * 45, "{less}\n{more}");
            assert!(more.queries * 10 <= less.queries * 25, "{less}\n{more}");
        }
    }
    let of_states = |states| accepted(AFTER_ALL, &modulo(states), 24).1;
    let [few, half, whole] = [2, 4, 8].map(of_states);
    for (less, more) in [(few, half), (half, whole)] {
        assert!(more.nodes * 10 <= less.nodes * 45, "{less}\n{more}");
    }
}
