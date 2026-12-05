//! Call expansion (Theorem 4 of `docs/v2/core.md`), finding RB8 of
//! `docs/v2/review.md`: the names an expansion makes are fresh for the
//! program, and the decisions it keeps are named with the reason.
//!
//! Each program here is checked and run in the oracle before and after its
//! expansion, so that an expansion that the checker refuses, or that a run
//! finds stuck or with another end, fails the test.

use villanelle_v2::expand::{self, Kept, Reason};
use villanelle_v2::syntax::Program;
use villanelle_v2::{check, resolve, script, text};

/// Checks `program` and runs the directives `runs` on it.
fn checked_and_run(name: &str, program: &Program, runs: &str) {
    let resolved = resolve::resolve(program).unwrap_or_else(|error| panic!("{name}: {error}"));
    if let Err(error) = check::check(&resolved) {
        panic!(
            "{name}: the checker refuses it: {error}\n{}",
            program.print()
        );
    }
    let report = script::check(&format!("{}\n{runs}", program.print()));
    assert!(
        report.failures.is_empty(),
        "{name}: {}\n{}",
        report.failures.join("\n"),
        program.print()
    );
    assert_eq!(report.runs, runs.lines().count(), "{name}");
}

fn parsed(source: &str) -> Program {
    text::parse(source).expect("the program reads")
}

fn kept(holder: &str, line: u32, callee: &str, reason: Reason) -> Kept {
    Kept {
        holder: holder.to_string(),
        line,
        callee: callee.to_string(),
        reason,
    }
}

/// A name that the program writes is never one that the expansion makes:
/// a parameter called `_exp0_x`, a local of the callee called as the snapshot
/// of `len(old(v))` was called, and the names of an exit lifted out of a loop,
/// expanded once and then expanded again. Before RB8 was closed the first
/// expansion bound `_exp0_x` a second time ([O1]) and its run was stuck.
/// `grow` passes its `&~` parameter on by moving it, and its condition reads
/// the parameter at completion ([E-Exit]); the expansion makes that operand a
/// reborrow, since before the obligation of the condition read a moved name
/// ([O2]).
#[test]
fn the_names_an_expansion_makes_meet_no_name_of_the_program_rb8() {
    let source = "\
control inc(x : u32) ⊢ x < 100 ■ { done {y : u32} ⇐ y = x + 1 }
⊤ ▷ ■ done {x + 1}

control grow(v : &~[u8]) ■ { done {} ⇐ len(v) = len(old(v)) + 1 }
⊤ ▷ old_len_v : u8 := 7
⊤ ▷ _exp1l_v : u8 := old_len_v
⊤ ▷ p : Δ push(v, _exp1l_v) ▸ done {}
⊤ ▷ ■ done {}

control first_over(xs : [u8], n : u8) ■ { found {i : usize} │ none }
⊤ ▷ s : ↻ scan(i : usize := 0) {
    ⊤ ▷ t : ? i < len(xs)
    t.false ▷ □ end {}
    t.true ▷ u : ? xs[i] > n
    t.true ∧ u.true ▷ ■ found {i}
    t.true ∧ u.false ▷ ↑ scan(i + 1)
} ▸ end {}
⊤ ▷ ■ none

control caller(_exp0_x : u32, xs : [u8]) ⊢ _exp0_x < 50 ∧ len(xs) < 1000 ■ { out {z : u32, at : usize, n : usize} │ missing }
⊤ ▷ d : Δ inc(_exp0_x + 1) ▸ done {z}
⊤ ▷ ~w : [u8] := clone(xs)
⊤ ▷ g : Δ grow(&~w) ▸ done {}
⊤ ▷ f : Δ first_over(xs, 2) ▸ found {at} │ none
f.found ▷ ■ out {z + _exp0_x, at, len(w)}
f.none ▷ ■ missing
";
    let runs = "\
//! run caller(3, [1, 5, 2]) => done out {8, 1, 4}
//! run caller(0, [1, 2]) => done missing";
    let program = parsed(source);
    checked_and_run("the program", &program, runs);
    let once = expand::expansion(&program).expect("it expands");
    assert!(once.kept.is_empty(), "{:?}", once.kept);
    let printed = once.program.print();
    assert!(!printed.contains("Δ inc") && !printed.contains("Δ grow"));
    assert!(!printed.contains("Δ first_over"));
    checked_and_run("its expansion", &once.program, runs);
    let twice = expand::expand(&once.program).expect("it expands again");
    assert_eq!(twice.print(), once.program.print(), "nothing is left");
    // A control whose expansion is expanded again, inside a caller.
    let nested = format!(
        "{}\ncontrol outer(a : u32, ys : [u8]) ⊢ a < 50 ∧ len(ys) < 1000 ■ {{ ok {{v : u32}} │ no }}\n\
         ⊤ ▷ c : Δ caller(a, ys) ▸ out {{v, at, n}} │ missing\n\
         c.out ▷ ■ ok {{v}}\nc.missing ▷ ■ no\n",
        once.program.print()
    );
    let nested = parsed(&nested);
    let again = expand::expansion(&nested).expect("it expands");
    assert!(again.kept.is_empty(), "{:?}", again.kept);
    checked_and_run(
        "a caller of the expansion, expanded",
        &again.program,
        "//! run outer(3, [1, 5, 2]) => done ok {8}\n//! run outer(4, []) => done no",
    );
}

/// A decision on a control that reaches itself through decisions is kept,
/// and named; the other decisions of its body and of its callers are
/// expanded. Before RB8 was closed the expansion put the body of a recursive
/// control in place once more in every round, as many rounds as the program
/// has controls, doubling it each time: with nine controls `vn2 expand` gave
/// no answer in a minute. The first program here has two controls, the
/// second seven.
#[test]
fn a_decision_on_a_recursive_control_is_kept_and_named_rb8() {
    const COUNT: &str = "\
control count(n : u32) ■ { done {k : u32} ⇐ k = n }
⊤ ▷ t : ? n = 0
t.true ▷ ■ done {0}
t.false ▷ e : Δ c0(n) ▸ ok {m}
t.false ▷ d : Δ count(m - 1) ▸ done {k}
d.done ▷ ■ done {k + 1}
";
    let trivial = |i: usize| {
        format!("control c{i}(n : u32) ■ {{ ok {{v : u32}} ⇐ v = n }}\n⊤ ▷ ■ ok {{n}}\n\n")
    };
    let statements = |program: &Program| -> usize { program.print().lines().count() };
    let small = parsed(&format!("{}{COUNT}", trivial(0)));
    let expansion = expand::expansion(&small).expect("it expands");
    assert_eq!(
        expansion.kept,
        vec![kept("count", 8, "count", Reason::Recursive)]
    );
    assert_eq!(statements(&expansion.program), statements(&small) + 2);
    checked_and_run(
        "the expansion of `count`",
        &expansion.program,
        "//! run count(3) => done done {3}",
    );

    let mut source = String::new();
    for i in 0..3 {
        source.push_str(&trivial(i));
    }
    source.push_str(COUNT);
    source.push_str(
        "
control ping(n : u32) ■ { even │ odd }
⊤ ▷ t : ? n = 0
t.true ▷ ■ even
t.false ▷ d : Δ pong(n - 1) ▸ even │ odd
d.even ▷ ■ even
d.odd ▷ ■ odd

control pong(n : u32) ■ { even │ odd }
⊤ ▷ t : ? n = 0
t.true ▷ ■ odd
t.false ▷ d : Δ ping(n - 1) ▸ even │ odd
d.even ▷ ■ odd
d.odd ▷ ■ even

control outer(n : u32) ⊢ n < 1000 ■ { got {k : u32} │ none }
⊤ ▷ a : Δ c2(n) ▸ ok {m}
⊤ ▷ b : Δ count(m) ▸ done {k}
⊤ ▷ p : Δ ping(k) ▸ even │ odd
p.even ▷ ■ got {k}
p.odd ▷ ■ none
",
    );
    let runs = "\
//! run outer(4) => done got {4}
//! run outer(1) => done none
//! run count(2) => done done {2}";
    let program = parsed(&source);
    checked_and_run("the program", &program, runs);
    let expansion = expand::expansion(&program).expect("it expands");
    let line = |holder: &str, callee: &str| -> u32 {
        let lines: Vec<&str> = source.lines().collect();
        let start = lines
            .iter()
            .position(|line| line.starts_with(&format!("control {holder}(")))
            .expect("the control");
        let at = lines[start..]
            .iter()
            .position(|line| line.contains(&format!("Δ {callee}(")))
            .expect("the decision");
        (start + at + 1) as u32
    };
    assert_eq!(
        expansion.kept,
        vec![
            kept("count", line("count", "count"), "count", Reason::Recursive),
            kept("ping", line("ping", "pong"), "pong", Reason::Recursive),
            kept("pong", line("pong", "ping"), "ping", Reason::Recursive),
            kept("outer", line("outer", "count"), "count", Reason::Recursive),
            kept("outer", line("outer", "ping"), "ping", Reason::Recursive),
        ]
    );
    let printed = expansion.program.print();
    for control in 0..3 {
        assert!(!printed.contains(&format!("Δ c{control}(")), "{printed}");
    }
    // Each body is the body as written, with its decision on `c0` or `c2`
    // in place, three statements for one (the parameter, the payload and the
    // condition), and nothing more.
    assert_eq!(statements(&expansion.program), statements(&program) + 4);
    checked_and_run("its expansion", &expansion.program, runs);
}

/// A decision on a control with an exit inside a boundary is kept and named:
/// the continuation of the caller cannot stand inside the boundary of the
/// callee, where a fault of the continuation would reach the callee's
/// contingency. Before RB8 was closed it was kept without a word.
#[test]
fn a_decision_on_a_control_with_an_exit_in_a_boundary_is_kept_and_named_rb8() {
    let source = "\
control inner(n : u32) ■ { ok {v : u32} }
⊤ ▷ b : boundary {
    ⊤ ▷ ■ ok {n}
} contingency (m : string) {
    ⊤ ▷ ⊥
}
⊤ ▷ ⊥

control plain(n : u32) ■ { ok {v : u32} }
⊤ ▷ ■ ok {n}

control outer(n : u32) ■ { got {v : u32} }
⊤ ▷ d : Δ inner(n) ▸ ok {v}
⊤ ▷ e : Δ plain(v) ▸ ok {w}
⊤ ▷ ■ got {w}
";
    let runs = "//! run outer(4) => done got {4}";
    let program = parsed(source);
    checked_and_run("the program", &program, runs);
    let expansion = expand::expansion(&program).expect("it expands");
    assert_eq!(
        expansion.kept,
        vec![kept("outer", 13, "inner", Reason::ExitInBoundary)]
    );
    assert!(!expansion.program.print().contains("Δ plain("));
    checked_and_run("its expansion", &expansion.program, runs);
}

/// A decision in an `async` control on a control whose body holds `run` is
/// kept ([W10] keeps `run` out of the body of an `async` control), and named:
/// the two of the rule file of [E-Run].
#[test]
fn a_decision_that_would_put_run_into_an_async_control_is_kept_and_named_rb8() {
    let source = include_str!("slice4/e_run.core");
    let program = parsed(source);
    let expansion = expand::expansion(&program).expect("it expands");
    let line = |text: &str| -> u32 {
        source
            .lines()
            .position(|line| line.contains(text))
            .expect("the decision") as u32
            + 1
    };
    assert_eq!(
        expansion.kept,
        vec![
            kept(
                "cancelled_caller",
                line("b : Δ bridge(l)"),
                "bridge",
                Reason::RunIntoAsync
            ),
            kept(
                "cancelled_lock_caller",
                line("b : Δ bridge_lock(k)"),
                "bridge_lock",
                Reason::RunIntoAsync
            ),
        ]
    );
    assert_eq!(
        expansion.kept[0].to_string(),
        format!(
            "the decision on `bridge` at line {} of `cancelled_caller` is kept: it holds `run` and \
             the decision is in an async control",
            expansion.kept[0].line
        )
    );
}

#[test]
fn fresh_names_follow_declaration_order_rb21() {
    let source = r#"control id(x : u32) ■ { ok {v : u32} ⇐ v = x }
⊤ ▷ ■ ok {x}

control zebra(z : u32) ■ { ok {v : u32} }
⊤ ▷ s : Δ id(z) ▸ ok {v}
s.ok ▷ ■ ok {v}

control alpha(a : u32) ■ { ok {v : u32} }
⊤ ▷ s : Δ id(a) ▸ ok {v}
s.ok ▷ ■ ok {v}

"#;
    let runs = "//! run zebra(7) => done ok {7}\n//! run alpha(9) => done ok {9}";
    let program = parsed(source);
    checked_and_run("source", &program, runs);
    let expanded = expand::expand(&program).unwrap();
    checked_and_run("expanded", &expanded, runs);
    let expected = expanded.print();
    assert!(expected.contains("_exp0_x : u32 := z"));
    assert!(expected.contains("_exp1_x : u32 := a"));
    for _ in 0..16 {
        assert_eq!(expand::expand(&program).unwrap().print(), expected);
    }
}
