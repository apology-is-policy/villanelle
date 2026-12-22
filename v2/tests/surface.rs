//! Conformance and clause-coverage tests for the Rails surface reader and
//! elaborator (`docs/v2/surface.md`).
//!
//! Every layout (`[Y1]` to `[Y10]`), grammar (`[G1]` to `[G9]`) and
//! elaboration (`[U1]` to `[U4]`, `[U6]` to `[U9]`, `[U13]` to `[U15]`) clause
//! of slice 1 has both an accepting test (elaborated, resolved and executed in
//! the oracle and under the erased semantics) and a rejecting test (refused
//! with the clause's identifier).

use std::collections::BTreeSet;
use std::path::PathBuf;
use villanelle_v2::{script, surface};

const SURFACE_CLAUSES: [&str; 29] = [
    "Y1", "Y2", "Y3", "Y4", "Y5", "Y6", "Y7", "Y8", "Y9", "Y10", "G1", "G2", "G3", "G4", "G5",
    "G6", "G8", "G9", "U1", "U2", "U3", "U4", "U6", "U7", "U8", "U9", "U13", "U14", "U15",
];

fn surface_files() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/slice1_surface");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).expect("tests/slice1_surface") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|ext| ext == "rails") {
            let name = path
                .file_name()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            out.push((name, std::fs::read_to_string(&path).expect("readable")));
        }
    }
    out.sort();
    assert!(!out.is_empty());
    out
}

#[test]
fn surface_files_run_and_agree_with_erased_semantics() {
    let mut runs = 0;
    let mut compared = 0;
    let mut failures = Vec::new();
    for (name, source) in surface_files() {
        let report = script::check_surface(&source);
        if report.runs == 0 && report.rejected.is_none() {
            failures.push(format!("{name}: no directives"));
        }
        for failure in report.failures {
            failures.push(format!("{name}: {failure}"));
        }
        runs += report.runs;
        compared += report.compared;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(runs >= 14 && compared == runs);
}

#[test]
fn every_surface_clause_of_slice_one_accepts_and_rejects() {
    let accepting: &[(&[&str], &str)] = &[
        // Y1, Y2, Y3, Y8, Y9, G1
        (
            &["Y1", "Y2", "Y3", "Y8", "Y9", "G1"],
            "\
control add(a: u32, b: u32)
    ■ sum {value: u32}
    ■ zero
│ ┄ comment on rail
│
│ x: u32 := a +
│     b
│ ? x = 0 → ■ zero
│ ■ sum {x}
╵
//! run add(2, 3) => done sum {5}
//! run add(0, 0) => done zero
",
        ),
        // Y4, Y5, Y6, G5, G6, U4, U9
        (
            &["Y4", "Y5", "Y6", "G5", "G6", "U4", "U9"],
            "\
extern control probe(x: u32) ■ hit │ miss

control count_down(n: u32) ■ ended {steps: u32}
│ Δ probe(n): hit │ miss
│ ↻ step(rem: u32 := n, ~acc: u32 := 0)
│ ║ ⊢ rem ≤ n
│ ║ ? rem = 0 →
│ ║ ┆ □ done {acc}
│ ╠═ ¬miss ∧ hit: acc ← acc + 1
│ ╠═ miss
│ ║ ┆ acc ← acc + 2
│ ║ ↑ step(rem - 1, acc)
╞═ done: ■ ended {acc}
╵
//! run count_down(2) with [probe -> hit] => done ended {2}
//! run count_down(2) with [probe -> miss] => done ended {4}
",
        ),
        // Y7, U1, U2, U3, U6, U7, U8, U15
        (
            &["Y7", "U1", "U2", "U3", "U6", "U7", "U8", "U15"],
            "\
extern control ping(x: u32) ■ ok {v: u32} │ err
extern control log(x: u32) ■ logged

control check(x: u32, flag: bool) ■ out {v: u32} │ bad
│ first : Δ ping(x)
│ ├ ok {v: u32} → got
│ └ err →
│   ┆ log(x)
│   ┆ ■ bad
│ second : Δ ping(x): ok {w} → got │ err → ■ bad
│ Δ flag: true → high │ false → low
╞═ first.ok ∧ second.ok ∧ (high ∨ low) ∧ got
│ ┆ ■ out {x}
╵
//! run check(5, true) with [ping -> ok {5}; ping -> ok {5}] => done out {5}
//! run check(5, false) with [ping -> err; log -> logged] => done bad
",
        ),
        // G2, G3, G4, U13, U14
        (
            &["G2", "G3", "G4", "U13", "U14"],
            "\
outcome err_group: e1 ↦ 1 │ e2 {code: u32} ↦ 2

extern control step(x: u32) ■ good {v: u32} │ …err_group

control adapt(x: u32) ■ auto
│ ■ Δ step(x): good {v} → wrapped {v} │ …err_group
╵

control caller(x: u32) ■ wrapped {v: u32} │ …err_group
│ forward adapt(x)
╵
//! run caller(3) with [step -> good {9}] => done wrapped {9}
//! run caller(3) with [step -> e2 {4}] => done e2 {4}
",
        ),
        // G8, G9, Y10
        (
            &["G8", "G9", "Y10"],
            "\
function inc(x: u32) where x < 100 : u32 := x + 1

outcome res { ok {v: u32} |-> 0, fail |-> 1 }

extern control ask(x: u32) exits ..res

control run_plain(x: u32) exits ..res {
    mutable y: u32 := inc(x)
    delta ask(y) { ok {v} => got, fail => exit fail }
    [got]: {
        if v != 0 && v <= 50 => exit ok {v}
        exit fail
    }
}
//! run run_plain(4) with [ask -> ok {5}] => done ok {5}
",
        ),
    ];

    let mut accepted_clauses = BTreeSet::new();
    for (clauses, source) in accepting {
        let report = script::check_surface(source);
        assert!(
            report.failures.is_empty(),
            "accepting test for {clauses:?} failed: {:?}\n{source}",
            report.failures
        );
        assert!(report.runs > 0);
        for clause in *clauses {
            accepted_clauses.insert(*clause);
        }
    }

    let rejecting: &[(&str, &str)] = &[
        // Y1: declaration indented or continuation indented < 4 spaces
        ("Y1", "  control bad() ■ ok\n│ ■ ok\n╵\n//! reject Y1\n"),
        // Y2: rail character without trailing space
        (
            "Y2",
            "\
control bad() ■ ok
│■ ok
╵
//! reject Y2
",
        ),
        // Y3: control body not closed with `╵`
        (
            "Y3",
            "\
control bad() ■ ok
│ ■ ok
//! reject Y3
",
        ),
        // Y4: loop header without `║` body lines
        (
            "Y4",
            "\
control bad() ■ ok
│ ↻ spin
│ ■ ok
╵
//! reject Y4
",
        ),
        // Y5: label inside a `┆` test block
        (
            "Y5",
            "\
extern control ask() ■ a │ b

control bad(x: u32) ■ ok
│ Δ ask(): a │ b
│ ? x = 0 →
│ ┆ ╞═ a: ■ ok
│ ■ ok
╵
//! reject Y5
",
        ),
        // Y6: test `?` without `→`
        (
            "Y6",
            "\
control bad(x: u32) ■ ok
│ ? x = 0
│ ■ ok
╵
//! reject Y6
",
        ),
        // Y7: vertical decision arms not ending with `└`
        (
            "Y7",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
│ Δ ask()
│ ├ a → ■ ok
│ ├ b → ■ ok
╵
//! reject Y7
",
        ),
        // Y8: continuation line at the start of a body with no statement above it
        (
            "Y8",
            "\
control bad() ■ ok
│   ■ ok
╵
//! reject Y8
",
        ),
        // Y9: blank line inside a body without its rail prefix
        (
            "Y9",
            "\
control bad() ■ ok
│ x := 1

│ ■ ok
╵
//! reject Y9
",
        ),
        // Y10: rail prefix `│ ┆ ` when no label, test or arm block is open
        (
            "Y10",
            "\
control bad() ■ ok
│ ┆ ■ ok
╵
//! reject Y10
",
        ),
        // G1: empty contract
        (
            "G1",
            "\
control bad() ■
│ ■ ok
╵
//! reject G1
",
        ),
        // G2: `…unknown` outcome group in contract
        (
            "G2",
            "\
control bad() ■ …unknown_group
│ ■ ok
╵
//! reject G2
",
        ),
        // G3: `■ auto` on a `pub` control
        (
            "G3",
            "\
pub control bad() ■ auto
│ ■ ok
╵
//! reject G3
",
        ),
        // G4: `↦` on a control contract instead of an `outcome` declaration
        (
            "G4",
            "\
control bad() ■ ok ↦ 0
│ ■ ok
╵
//! reject G4
",
        ),
        // G5: `¬` applied to a parenthesized mask `¬(a ∧ b)`
        (
            "G5",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
│ Δ ask(): a │ b
╞═ ¬(a ∧ b): ■ ok
│ ■ ok
╵
//! reject G5
",
        ),
        // G6: first `⊢` line in loop body is the loop's invariant (stuck at X7 E-Again when violated)
        // and for syntax rejection, a malformed token in G8 / unclosed brace in G9:
        (
            "G8",
            "\
control bad() ■ ok
│ x := @
│ ■ ok
╵
//! reject G8
",
        ),
        (
            "G9",
            "\
control bad() exits ok {
    exit ok
//! reject G9
",
        ),
        // U1: two decisions share default site name `ask` and a label qualifies `ask.a`
        (
            "U1",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
│ Δ ask(): a │ b
│ Δ ask(): a │ b
╞═ ask.a: ■ ok
│ ■ ok
╵
//! reject U1
",
        ),
        // U2: referencing original alternative name `a` after it was renamed by a route `a → routed`
        (
            "U2",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
│ Δ ask(): a → routed │ b → ■ ok
╞═ a: ■ ok
╵
//! reject U2
",
        ),
        // U3: unqualified `failed` when two decisions have `failed` by default
        (
            "U3",
            "\
extern control first() ■ ok │ failed
extern control second() ■ ok │ failed

control bad() ■ done
│ Δ first(): ok │ failed
│ Δ second(): ok │ failed
╞═ failed: ■ done
│ ■ done
╵
//! reject U3
",
        ),
        // U4: mask references a path of a decision that appears after the label
        (
            "U4",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
╞═ a: ■ ok
│ Δ ask(): a │ b
│ ■ ok
╵
//! reject U4
",
        ),
        // U6: calling a multi-outcome operation without `Δ`
        (
            "U6",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
│ ask()
│ ■ ok
╵
//! reject U6
",
        ),
        // U7: decision omits an alternative of the operation's contract
        (
            "U7",
            "\
extern control ask() ■ a │ b

control bad() ■ ok
│ Δ ask(): a
│ ■ ok
╵
//! reject U7
",
        ),
        // U8: arm pattern has wrong number of payload fields
        (
            "U8",
            "\
extern control ask() ■ a {x: u32}

control bad() ■ ok
│ Δ ask(): a {x, y}
│ ■ ok
╵
//! reject U8
",
        ),
        // U9: loop mixes bare `□` with named `□ done`
        (
            "U9",
            "\
control bad(n: u32) ■ ok
│ ↻ step(i: u32 := n)
│ ║ ? i = 0 → □
│ ║ ? i = 1 → □ done
│ ║ ↑ step(i - 1)
│ ■ ok
╵
//! reject U9
",
        ),
        // U13: adapter `■ Δ` arm opens a block instead of exiting
        (
            "U13",
            "\
extern control ask() ■ a │ b

control bad() ■ a │ b
│ ■ Δ ask()
│ ├ a →
│ │ ┆ x := 1
│ │ ┆ ■ a
│ └ b
╵
//! reject U13
",
        ),
        // U14: `forward` where callee includes group `…err` and caller lists alternatives individually
        (
            "U14",
            "\
outcome err: e1 │ e2

extern control step() ■ ok │ …err

control bad() ■ ok │ e1 │ e2
│ forward step()
╵
//! reject U14
",
        ),
        // U15: exit with an alternative not in the control's contract
        (
            "U15",
            "\
control bad() ■ ok
│ ■ missing
╵
//! reject U15
",
        ),
    ];

    let mut rejected_clauses = BTreeSet::new();
    for (clause, source) in rejecting {
        let report = script::check_surface(source);
        assert!(
            report.failures.is_empty(),
            "rejecting test for [{clause}] failed: {:?}\n{source}",
            report.failures
        );
        assert_eq!(
            report.rejected.as_deref(),
            Some(*clause),
            "expected rejection by [{clause}]\n{source}"
        );
        rejected_clauses.insert(*clause);
    }

    // [G6] negative test: the first `⊢` line of a loop body is the loop's
    // invariant, so when it is false on `↑`, the oracle is stuck at `X7 E-Again`
    // (whereas a second `⊢` line is an obligation, stuck at `X7 E-Oblige`).
    let g6_check = "\
control inv_fails(n: u32) ■ ok
│ ↻ step(i: u32 := 0)
│ ║ ⊢ i < 1
│ ║ ⊢ i < 10
│ ║ ↑ step(i + 1)
╵
//! run inv_fails(2) => stuck X7 E-Again
";
    let g6_report = script::check_surface(g6_check);
    assert!(g6_report.failures.is_empty(), "{:?}", g6_report.failures);
    rejected_clauses.insert("G6");

    for clause in SURFACE_CLAUSES {
        assert!(
            accepted_clauses.contains(clause),
            "no accepting surface test covers [{clause}]"
        );
        assert!(
            rejected_clauses.contains(clause),
            "no rejecting surface test covers [{clause}]"
        );
    }

    // Also verify `surface::elaborate` produces a tree whose printed core text
    // re-parses identically.
    for (name, source) in surface_files() {
        let tree = surface::elaborate(&source).unwrap_or_else(|e| panic!("{name}: {e}"));
        let printed = tree.print();
        let reparsed = villanelle_v2::text::parse(&printed)
            .unwrap_or_else(|e| panic!("{name}: core parse failed: {e}\n{printed}"));
        assert_eq!(printed, reparsed.print(), "{name}");
    }
}

#[test]
fn g10_formatter_canonical_rails_idempotence_and_semantic_equivalence() {
    // [G10]: Every Rails file is either already a fixed point of `surface::format`
    // (for canonical Rails files) or formats plain-form declarations into
    // canonical Rails while preserving elaborated core semantics and idempotence.
    for (name, source) in surface_files() {
        let formatted =
            surface::format(&source).unwrap_or_else(|e| panic!("{name}: format failed: {e}"));
        let reformatted =
            surface::format(&formatted).unwrap_or_else(|e| panic!("{name}: reformat failed: {e}"));
        assert_eq!(
            formatted, reformatted,
            "{name}: surface::format is not idempotent"
        );
        let orig_core = surface::elaborate(&source).unwrap().print();
        let fmt_core = surface::elaborate(&formatted).unwrap().print();
        assert_eq!(
            orig_core, fmt_core,
            "{name}: formatting changed elaborated core program"
        );
        // `spend.rails` holds one control in the plain form ([G9]) on
        // purpose, so that the plain form runs through every stage. Its
        // canonical text is kept beside the formatter's tests.
        if name == "spend.rails" {
            assert_eq!(formatted, include_str!("format/spend_canonical.rails"));
        } else {
            assert_eq!(
                source, formatted,
                "{name} is not in canonical Rails form ([G10])"
            );
        }
    }

    // [G10] accepting: word-form ([G8]) and plain braced form ([G9]) format into
    // canonical Rails glyph form with aligned arrows and aligned short labels.
    let plain_and_word = "\
// Top-level comment in slash form.
pub outcome err { bad_input {code: u32} |-> 2, timeout |-> 3 }

extern control check_item(x: u32) exits ok {val: u32} when val == x | missing | denied

pub control handle(x: u32) where x <= 100 exits done {out: u32} | absent | failed {
    if x == 0 => exit absent
    delta check_item(x) {
        ok {~v: u32},
        missing => no_item,
        denied => {
            where x > 0;
            exit failed
        }
    }
    [ok]: v <- v + 1; exit done {v}
    [no_item]: exit absent
}
";
    let expected_rails = "\
┄ Top-level comment in slash form.
pub outcome err: bad_input {code: u32} ↦ 2 │ timeout ↦ 3

extern control check_item(x: u32)
    ■ ok {val: u32} ⇐ val = x
    ■ missing
    ■ denied

pub control handle(x: u32) ⊢ x ≤ 100 ■ done {out: u32} │ absent │ failed
│ ? x = 0 → ■ absent
│ Δ check_item(x)
│ ├ ok {~v: u32}
│ ├ missing → no_item
│ └ denied →
│   ┆ ⊢ x > 0
│   ┆ ■ failed
╞═ ok:      v ← v + 1; ■ done {v}
╞═ no_item: ■ absent
╵
";
    let formatted = surface::format(plain_and_word).expect("format plain_and_word");
    assert_eq!(formatted, expected_rails);
    assert_eq!(
        surface::format(&formatted).unwrap(),
        formatted,
        "idempotence on formatted plain_and_word"
    );
    assert_eq!(
        surface::elaborate(plain_and_word).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print(),
        "elaborated core semantics preserved by format"
    );

    // [G10] rejecting: invalid surface text is refused by `surface::format` with
    // the exact clause of the violation.
    let invalid = "\
control bad(x: u32) ■ ok
│ ? x = 0
│ ■ ok
╵
";
    let err = surface::format(invalid).expect_err("invalid test line must be refused");
    assert_eq!(err.clause, "Y6");
}

#[test]
fn u5_u17_u18_surface_warnings() {
    // [U5] / [U18]: Warn when `¬` is applied to a path of a decision that has
    // only one other continuing path, and suggest that path.
    let two_path_negation = "\
extern control step(x: u32) ■ a │ b │ c

pub control run_two(x: u32) ■ done
│ Δ step(x): a │ b │ c → ■ done
╞═ a:  ■ done
╞═ ¬a: ■ done
╵
//! check
//! warn U5
//! warn U18
";
    let report = script::check_surface(two_path_negation);
    assert!(
        report.failures.is_empty(),
        "expected U5/U18 warning, got failures: {:?}",
        report.failures
    );
    let elab = surface::elaborate_with_warnings(two_path_negation).unwrap();
    assert_eq!(elab.warnings.len(), 1);
    assert_eq!(elab.warnings[0].clause, "U5");
    assert!(
        elab.warnings[0].message.contains("`b`"),
        "expected suggestion of `b`, got: {}",
        elab.warnings[0].message
    );

    // When a decision has TWO other continuing paths (`b` and `c`), `¬a` does
    // NOT trigger [U5] / [U18].
    let three_path_negation = "\
extern control step(x: u32) ■ a │ b │ c

pub control run_three(x: u32) ■ done
│ Δ step(x): a │ b │ c
╞═ a:  ■ done
╞═ ¬a: ■ done
╵
";
    let elab3 = surface::elaborate_with_warnings(three_path_negation).unwrap();
    assert!(
        elab3.warnings.is_empty(),
        "expected no warning on 3-continuing-path negation, got {:?}",
        elab3.warnings
    );

    // [U17]: Warn when an arm introduces a route `→ name` and no later label in
    // the body mentions `name`.
    let unused_route = "\
extern control step(x: u32) ■ a │ b

pub control bad_route(x: u32) ■ done
│ Δ step(x): a → unused_path │ b → ■ done
│ ■ done
╵
//! check
//! warn U17
";
    let report_u17 = script::check_surface(unused_route);
    assert!(
        report_u17.failures.is_empty(),
        "expected U17 warning, got failures: {:?}",
        report_u17.failures
    );
    let elab_u17 = surface::elaborate_with_warnings(unused_route).unwrap();
    assert_eq!(elab_u17.warnings.len(), 1);
    assert_eq!(elab_u17.warnings[0].clause, "U17");
    assert!(elab_u17.warnings[0].message.contains("unused_path"));
}

#[test]
fn g10_keeps_comments_in_order_through_layout_changes() {
    let rails = include_str!("format/comments.rails");
    let plain = include_str!("format/plain_comments.rails");
    for (source, marker) in [(rails, '┄'), (plain, '/')] {
        let comments: Vec<_> = source
            .lines()
            .filter_map(|line| {
                let (_, comment) = line.split_once(marker)?;
                Some(comment.trim_start_matches('/').trim())
            })
            .collect();
        let printed = surface::format(source).unwrap();
        let kept: Vec<_> = printed
            .lines()
            .filter_map(|line| {
                let (_, comment) = line.split_once('┄')?;
                Some(comment.trim())
            })
            .collect();
        assert_eq!(kept, comments);
        assert_eq!(surface::format(&printed).unwrap(), printed);
        assert_eq!(
            surface::elaborate(source).unwrap().print(),
            surface::elaborate(&printed).unwrap().print()
        );
    }

    // A comment cannot take the place of the required last decision arm.
    let invalid = rails.replace("│ └ c → ■ failed", "│ ┄ └ c → ■ failed");
    assert!(surface::format(&invalid).is_err());
}

#[test]
fn g10_keeps_comments_on_folded_lines_and_delimiters() {
    let source = r#"control f(s: string) ■ done
│ x: string := "// not a comment ┄ either" // same
│ n: u32 := 1 + // same
│     2 // sum
│ ■ done // end
╵ // close
"#;
    let printed = surface::format(source).unwrap();
    assert_eq!(printed.matches("┄ same").count(), 2);
    assert!(printed.contains("\"// not a comment ┄ either\" ┄ same"));
    assert!(printed.contains("│ ┄ sum\n│ ■ done ┄ end\n╵ ┄ close"));
    assert_eq!(surface::format(&printed).unwrap(), printed);

    let plain = include_str!("format/plain_comments.rails");
    assert!(surface::format(plain).unwrap().contains("│ ┄ P8 last\n╵"));
}

#[test]
fn g10_keeps_plain_boundary_comments_next_to_the_work_body() {
    let source = "boundary guard() {\n    terminate\n} // work closed\n// between\ncontingency (m: string) {\n    terminate\n} // handler closed\n";
    let printed = surface::format(source).unwrap();
    assert!(printed.contains("│ ┄ work closed\n│ ┄ between\n╵\ncontingency"));
    assert_eq!(surface::format(&printed).unwrap(), printed);
}

#[test]
fn u9_renames_inner_binders_and_the_places_that_use_them() {
    for source in [
        include_str!("loop_names/capture_and_place.rails"),
        include_str!("loop_names/unpack.rails"),
        include_str!("loop_names/index_and_root.rails"),
    ] {
        let report = script::check_surface(source);
        assert_eq!(report.runs, 1);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }
    // A similarly spelled free name is still free after the loop is lowered.
    let source = include_str!("loop_names/capture_and_place.rails")
        .replace("cells[0] ← total", "cells[0] ← missing");
    assert!(villanelle_v2::load_surface(&source).is_err());
}

#[test]
fn u14_forwards_named_contracts_and_builtin_calls() {
    let named = r#"outcome answer: ok {n: u32} │ missing
control one() ■ ok {n: u32} │ missing
│ ■ ok {1}
╵
control direct() ■ answer
│ forward one()
╵
control captured() ■ answer
│ r := capture one()
│ ■ ▾r
╵
//! run direct() => done ok {1}
//! run captured() => done ok {1}
"#;
    let builtin = r#"control method() ■ done
│ ~xs: [u32] := [0]
│ forward xs.push(1)
╵
control direct() ■ done
│ ~xs: [u32] := [0]
│ forward push(&~xs, 1)
╵
//! run method() => done done
//! run direct() => done done
"#;
    for source in [named, builtin] {
        let printed = surface::format(source).unwrap();
        assert_eq!(surface::format(&printed).unwrap(), printed);
        let report = script::check_surface(&printed);
        assert_eq!(report.runs, 2, "{:?}", report.failures);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }
    let wrong_type = named.replacen("n: u32", "n: bool", 1);
    assert_eq!(surface::elaborate(&wrong_type).unwrap_err().clause, "U14");
    let bad_arity = builtin.replace("xs.push(1)", "xs.push()");
    assert_eq!(surface::elaborate(&bad_arity).unwrap_err().clause, "C1");
}

#[test]
fn layout_reads_decision_tokens_and_leaves_string_contents_alone() {
    let source = r#"extern control ask() ■ yes │ no

control plain() exits done {
    emit("\}")
    exit done
}

control on_rails() exits done
│ exits    delta ask()
│ ├ yes → done
│ └ no → done
╵

control label(x: bool) ■ done
│ Δ x: true → selected │ false → ■ done
╞═ selected: emit("a; \"b\" \{"); ■ done
╵
//! run plain() => done done trace [emit("}") -> done]
//! run label(true) => done done trace [emit("a; \"b\" {") -> done]
//! run on_rails() with [ask -> yes] => done done
"#;
    let formatted = surface::format(source).unwrap();
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert!(formatted.contains(r#"emit("a; \"b\" \{")"#));
    let report = script::check_surface(&formatted);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 3);
    let no_last_arm = source.replace("│ └ no → done\n", "");
    assert_eq!(surface::format(&no_last_arm).unwrap_err().clause, "Y7");
}

#[test]
fn hidden_payload_names_are_inaccessible_and_auto_needs_type_evidence() {
    let source = "extern control ask() ■ ok {value: u32}\ncontrol f(_v0: u32) ■ result {n: u32}\n│ Δ ask(): ok\n│ ■ result {_v0}\n╵\n//! run f(7) with [ask -> ok {41}] => done result {7}\n";
    assert!(script::check_surface(source).failures.is_empty());
    assert!(villanelle_v2::load_surface(&source.replace("f(_v0: u32)", "f()")).is_err());

    let vector = "control f() ■ auto\n│ xs := [1, 2]\n│ ■ ok {xs}\n╵\n";
    assert!(villanelle_v2::load_surface(vector).is_ok());
    for payload in ["[]", "∅", "4294967296"] {
        let s = format!("control sample() ■ auto\n│ ■ ok {{{payload}}}\n╵\n");
        assert_eq!(surface::elaborate(&s).unwrap_err().clause, "G3");
    }
    let inferred = "control sample(x: u64) ■ auto\n│ ? x = 0 → ■ ok {4294967296}\n│ ■ ok {x}\n╵\n//! run sample(0) => done ok {4294967296}\n";
    assert!(script::check_surface(inferred).failures.is_empty());
}

/// The comments of a Rails text, in order: what follows `┄` or `//` outside
/// a text literal, to the end of the line. A directive (`//!`) is not one.
fn comments_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("//!") {
            continue;
        }
        let mut quoted = false;
        let mut escaped = false;
        for (at, ch) in line.char_indices() {
            if quoted {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quoted = false;
                }
                continue;
            }
            if ch == '"' {
                quoted = true;
                continue;
            }
            let rest = &line[at..];
            if let Some(comment) = rest.strip_prefix('┄').or_else(|| rest.strip_prefix("//")) {
                out.push(comment.trim().to_string());
                break;
            }
        }
    }
    out
}

#[test]
fn g10_keeps_a_comment_in_every_position() {
    // [G10]: the formatter keeps comments. A comment is put after each line,
    // and on a line of its own before each line, of every Rails file of the
    // suite, one position at a time. The reader may refuse the text (a
    // comment in column 1 where a rail or a continuation is required); what
    // it reads, the formatter prints with every comment, in order, and is
    // the identity on.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = Vec::new();
    for directory in [
        "slice1_surface",
        "slice2_surface",
        "slice3_surface",
        "slice4_surface",
        "format",
        "loop_names",
        "kernels",
    ] {
        for entry in std::fs::read_dir(root.join(directory)).expect(directory) {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|ext| ext == "rails") {
                files.push(path);
            }
        }
    }
    files.sort();
    let (mut kept, mut refused) = (0, 0);
    for path in files {
        let source = std::fs::read_to_string(&path).expect("readable");
        surface::format(&source).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let lines: Vec<&str> = source.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("//!") {
                continue;
            }
            // The comment before a line stands where the line's content
            // begins: after its rails, or, before a line that continues a
            // signature, at its indentation, inside the signature (a comment
            // in column 1 there ends it, by [Y1] and [Y8], and shows nothing).
            // A `)` in column 1 goes on with wrapped parameters: the comment
            // before it stands four spaces in, where they do.
            let lead: String = line
                .chars()
                .take_while(|c| matches!(c, '│' | '║' | '┆' | ' '))
                .collect();
            let rails = lead.trim_end();
            let prefix = if line.starts_with(')') {
                "    ".to_string()
            } else if lead.ends_with("  ") || (rails.is_empty() && !lead.is_empty()) {
                lead.clone()
            } else if rails.is_empty() {
                String::new()
            } else {
                format!("{rails} ")
            };
            let before = {
                let mut changed: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                changed.insert(index, format!("{prefix}┄ probe {index}"));
                changed
            };
            let after = (!line.trim().is_empty() && comments_of(line).is_empty()).then(|| {
                let mut changed: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                changed[index] = format!("{line} ┄ probe {index}");
                changed
            });
            for changed in std::iter::once(before).chain(after) {
                let text = changed.join("\n") + "\n";
                let Ok(printed) = surface::format(&text) else {
                    refused += 1;
                    continue;
                };
                assert_eq!(
                    comments_of(&printed),
                    comments_of(&text),
                    "{}: a comment at line {} is lost or out of order",
                    path.display(),
                    index + 1
                );
                assert_eq!(
                    surface::format(&printed).unwrap(),
                    printed,
                    "{}: with a comment at line {} the formatter is not the identity on its output",
                    path.display(),
                    index + 1
                );
                kept += 1;
            }
        }
    }
    assert!(
        kept >= 1000 && refused * 8 < kept,
        "{kept} positions kept, {refused} refused"
    );
}

/// The formatter wraps a declaration head that does not fit in 100 columns
/// as the corpus writes one ([Y1], section 3 of the surface): the
/// parameters fill lines of their own, `)` stands in the first column and
/// the signature goes on from it, a function's expression stands on a line
/// of its own, and the controls of a trait and of an implementation are
/// wrapped within their rail. Every line of the result fits, the result
/// reads to the program the input elaborates to, it runs, and formatting it
/// again changes nothing.
#[test]
fn g10_wraps_declaration_heads_at_100_columns_y1() {
    let input = include_str!("format/long_heads_input.rails");
    let wrapped = include_str!("format/long_heads.rails");
    assert!(input.lines().any(|line| line.chars().count() > 100));
    let formatted = surface::format(input).expect("the input formats");
    assert_eq!(formatted, wrapped);
    assert_eq!(surface::format(wrapped).expect("it formats"), wrapped);
    for (number, line) in wrapped.lines().enumerate() {
        assert!(
            line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
    }
    for shape in [
        "control classify_against_limits(\n    reading: &reading,",
        ") ■ inside │ outside\n",
        "): bool :=\n    first.value",
        ": bool :=\n    reading.value ≥ lowest",
        "function spread(first: &reading, second: &reading)\n    ⊢ first.value",
        "second.value: u32 :=\n    second.value - first.value\n",
        ")\n    ■ found {value: u32} ⇐ value > threshold\n    ■ none\n",
        "│ control calibrate_against_reference(\n│     rule: &self,",
        "│ ) ■ calibrated │ rejected\n│ │ ? measured.value",
    ] {
        assert!(wrapped.contains(shape), "no {shape:?} in the result");
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(wrapped).unwrap().print()
    );
    let report = script::check_surface(wrapped);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 2);
}

/// Section 3 and review finding RS14: a signature that its author broke into
/// lines keeps those breaks, and the formatter breaks it further only where a
/// line does not fit: entries of one `■` go on after `│` on the next line, an
/// alternative too wide for a line has its fields one to a line, and `⊢` or
/// `uses` that no longer fits begins a line. The result reads to the program
/// the input elaborates to, it runs, and formatting it again changes nothing.
#[test]
fn g10_keeps_the_line_breaks_of_a_signature_and_wraps_what_does_not_fit_y1() {
    let input = include_str!("format/signatures_input.rails");
    let wrapped = include_str!("format/signatures.rails");
    assert_ne!(input, wrapped);
    assert!(input.lines().any(|line| line.chars().count() > 100));
    assert_eq!(surface::format(input).expect("the input formats"), wrapped);
    assert_eq!(surface::format(wrapped).expect("it formats"), wrapped);
    for (number, line) in wrapped.lines().enumerate() {
        assert!(
            line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(wrapped).unwrap().print()
    );
    let report = script::check_surface(wrapped);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 2);
}

/// Section 3 and review finding RS14: an outcome declaration keeps the form
/// its author wrote, on one line or one alternative to a line, and goes to
/// lines only where it does not fit; `trim` and `count` are written in the
/// method form wherever an expression stands (a function's body and
/// precondition, a control's precondition and exit conditions, a test, an
/// invariant); `contingency(` takes no space; and `retains` stays where it
/// was written if it fits there, and begins a line of its own otherwise.
#[test]
fn g10_keeps_the_heads_of_outcomes_and_boundaries_and_writes_the_method_forms_u12() {
    let input = include_str!("format/heads_and_forms_input.rails");
    let formatted = include_str!("format/heads_and_forms.rails");
    assert_ne!(input, formatted);
    assert!(input.contains("trim(text)") && input.contains("count(pool)"));
    assert!(input.contains("contingency (m: string)"));
    assert_eq!(
        surface::format(input).expect("the input formats"),
        formatted
    );
    assert_eq!(surface::format(formatted).expect("it formats"), formatted);
    for (number, line) in formatted.lines().enumerate() {
        assert!(
            line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
        for form in ["trim", "count"] {
            let method = format!("{form}()");
            let call = format!("{form}(");
            assert!(!line.replace(&method, "").contains(&call), "{line}");
        }
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(formatted).unwrap().print()
    );
    let report = script::check_surface(formatted);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 5);
}

/// Section 3 and review finding RS14: the bodies of a run of labels that
/// each name one alternative are aligned, and a label that names several
/// stands alone and ends the run; a list of parameters that its author
/// wrapped keeps the author's breaks, a control's and a boundary's alike,
/// and is broken further only where a line does not fit.
#[test]
fn g10_aligns_labels_of_one_alternative_and_keeps_the_breaks_of_parameters_y1() {
    let input = include_str!("format/alignment_input.rails");
    let formatted = include_str!("format/alignment.rails");
    assert_ne!(input, formatted);
    assert!(input.lines().any(|line| line.chars().count() > 100));
    assert_eq!(
        surface::format(input).expect("the input formats"),
        formatted
    );
    assert_eq!(surface::format(formatted).expect("it formats"), formatted);
    for (number, line) in formatted.lines().enumerate() {
        assert!(
            line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
    }
    for kept in [
        "╞═ loaded: ■ shown {len(text)}\n╞═ invalid_file ∨ storage_failed: ■ failed\n╞═ too_large: ■ failed\n",
        "    path: &string, authority: &string, method: string, target: string,\n    headers: string ⇀ string, body: string\n",
        "boundary serve_one(\n    connection: string,\n    path: string\n) retains connection\n",
        "function within(\n    reading: u32,\n    lowest: u32\n): bool :=\n",
    ] {
        assert!(formatted.contains(kept), "{kept}");
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(formatted).unwrap().print()
    );
    let report = script::check_surface(formatted);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 3);
}

/// Section 3 and review finding RS14: a test whose condition is a chain of
/// `∨` (or of `∧`) breaks before an operator where its author broke it, and
/// where a line would pass 100 columns, in a control's body, a loop's and an
/// arm's; the line that goes on stands two spaces in from the `?` ([Y8]),
/// and a body that no longer fits after the condition goes below it.
#[test]
fn g10_breaks_the_condition_of_a_test_at_its_operators_y8() {
    let input = include_str!("format/conditions_input.rails");
    let formatted = include_str!("format/conditions.rails");
    assert_ne!(input, formatted);
    assert_eq!(
        surface::format(input).expect("the input formats"),
        formatted
    );
    assert_eq!(surface::format(formatted).expect("it formats"), formatted);
    for (number, line) in formatted.lines().enumerate() {
        assert!(
            line.starts_with("//!") || line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
    }
    for kept in [
        "│ ? port = 1\n│   ∨ idle_ms = 1 → ■ refused\n",
        "│ ? port = 3 ∨ (idle_ms = 3 ∨ connections = 3)\n│   ∨ port = 4 → ■ refused\n",
        "│   ∧ idle_ms < 50 →\n",
        "│ ║   ∨ n = 555555 → ■ done {n}\n",
        "│   ┆   ∨ y = 1 →\n│   ┆ ┆ ■ refused_",
    ] {
        assert!(formatted.contains(kept), "{kept}");
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(formatted).unwrap().print()
    );
    let report = script::check_surface(formatted);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 5);
}

/// Section 3 and review finding RS14: a statement that does not fit breaks
/// after the opening bracket of its outermost list that holds a comma, the
/// last of them, and its items fill lines four spaces in, an item that does
/// not fit four spaces further in: arguments of a call, the head of a
/// decision, a payload, a struct literal and a vector literal, a test's
/// condition, `↑`, a function's expression, in a control's body, a loop's,
/// a label's and an implementation's, where the width is 98 for its rail. A
/// struct's fields fill lines as the parameters of a head do, with `}` in
/// the first column, and a label whose short form does not fit has its
/// statement below it, as one does whose short form no longer fits when
/// aligned with the labels before it. A comma or a bracket within a string
/// is not a break. The result reads to the program the input elaborates to,
/// it runs and the checker accepts it, and formatting it again changes
/// nothing; a comment after a statement that is wrapped goes after it.
#[test]
fn g10_wraps_statements_at_their_lists_y8() {
    let input = include_str!("format/statements_input.rails");
    let formatted = include_str!("format/statements.rails");
    assert_ne!(input, formatted);
    assert_eq!(
        surface::format(input).expect("the input formats"),
        formatted
    );
    assert_eq!(surface::format(formatted).expect("it formats"), formatted);
    for (number, line) in formatted.lines().enumerate() {
        assert!(
            line.starts_with("//!") || line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
    }
    for kept in [
        "struct reading_of_one_station {\n    station_identifier: u32, temperature_in_tenths: u32, \
         humidity_in_percent: u32\n}\n",
        "): u32 :=\n    pick(\n        pick(first_value_of_the_station, ",
        "│ chosen: u32 := pick(\n│     choose(first_station_reading, second_station_reading), \
         third_station_reading,\n│     second_station_reading)\n",
        "│ values: [u32] := [\n│     first_station_reading,",
        "> choose(\n│     third_station_reading, chosen) →\n│ ┆ ■ failed\n",
        "│ Δ measure(\n│     first_station_reading, second_station_reading, third_station_reading, \
         first_station_reading)\n│ ┄ Where the readings fall.\n│ ├ low\n",
        "╞═ low\n│ ┆ ■ done {\n│ ┆     reading_of_one_station {\n│ ┆         third_station_reading,",
        "╞═ out_of_every_known_range: ■ failed\n╞═ high: ■ done {reading, [chosen,",
        "│ ║ ⊢ count_of_rounds ≤ limit_of_the_rounds_in_this_loop ∧ len([\n│ ║     count_of_rounds,",
        "│ ║ ↑ step(\n│ ║     count_of_rounds + 1,\n│ ║     pick(",
        "│     first, \"one, two\", \"three (four\", \"nine\", \"ten, eleven\", \"twelve\",\n│     \
         \"five \\\"six, seven\\\" eight\"]\n",
        "│ │ ■ got {pick(\n│ │     choose(reading, reading),",
    ] {
        assert!(formatted.contains(kept), "{kept}");
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(formatted).unwrap().print()
    );
    let report = script::check_surface(formatted);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 7);
}

/// A line with no breakable list can still break before a binary operator.
/// The string contains operator text, a comma and an escaped quote.
#[test]
fn g10_wraps_a_long_expression_before_its_operators_y8() {
    let name = "temperature_at_the_station";
    let sum = [name; 9].join(" + ");
    let phrase = r#""a + b mod c, and a \"quote\"""#;
    let source = format!(
        "function total({name}: u32) ⊢ {name} ≤ 9: u32 := {sum}\n\n\
         control read({name}: u32) ⊢ {name} ≤ 9 ■ ok {{n: u32}}\n\
         │ text: string := {phrase}\n\
         │ n: u32 := {sum}\n\
         │ ┄ The comment belongs after the full expression.\n\
         │ ■ ok {{n}}\n╵\n\n//! run read(3) => done ok {{27}}\n//! check\n"
    );
    let formatted = surface::format(&source).expect("format an operator chain");
    assert!(
        formatted.lines().all(|line| line.chars().count() <= 100),
        "{formatted}"
    );
    assert!(formatted.contains(&format!("\n        + {name}")));
    assert!(formatted.contains(&format!("\n│     + {name}")));
    assert!(formatted.contains(phrase));
    assert!(formatted.contains(&format!("{name}\n│ ┄ The comment")));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(&source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let literal = format!(r#""{}""#, "words + inside mod a literal ".repeat(5));
    let quoted = format!("function sentence(): string := {literal}\n");
    let quoted = surface::format(&quoted).unwrap();
    assert!(quoted.contains(&literal), "{quoted}");
    let run = script::check_surface(&formatted);
    assert_eq!(run.runs, 1);
    assert!(run.failures.is_empty(), "{:?}", run.failures);
}

/// An arm's line is not continued ([Y7]): an arm whose statement does not
/// fit after it, with the arrows aligned, has the statement in its block,
/// where it wraps at its lists, in a control's body, a loop's and an
/// implementation's, where the width is 98 for its rail (section 3, review
/// finding RS14). The other arms keep their arrows aligned, the last arm's
/// block has no rail before it, a horizontal decision that does not fit is
/// drawn vertically first, and a comment before the next arm stays before
/// it. The result reads to the program the input elaborates to, it runs and
/// the checker accepts it, and formatting it again changes nothing.
#[test]
fn g10_puts_the_statement_of_a_wide_arm_in_its_block_y7() {
    let input = include_str!("format/arms_input.rails");
    let formatted = include_str!("format/arms.rails");
    assert_ne!(input, formatted);
    assert_eq!(
        surface::format(input).expect("the input formats"),
        formatted
    );
    assert_eq!(surface::format(formatted).expect("it formats"), formatted);
    for (number, line) in formatted.lines().enumerate() {
        assert!(
            line.starts_with("//!") || line.chars().count() <= 100,
            "line {} has {} columns",
            number + 1,
            line.chars().count()
        );
    }
    for kept in [
        "│ ├ low {value} →\n│ │ ┆ ■ done {reading_of_one_station {\n│ │ ┆     value, pick(",
        "third_station_reading}}\n│ ┄ The high readings as they are.\n│ ├ high {value}             \
         → ■ done {",
        "│ └ out_of_every_known_range →\n│   ┆ ■ done {reading_of_one_station {\n│   ┆     station,",
        "│ ├ low {value}  → ■ failed\n│ ┄ Aligned with the arm above once the last has moved \
         below.\n│ ├ high {value} → ■ done {reading_of_one_station {value, station, \
         other_station_with_a_long_name}}\n│ └ out_of_every_known_range →\n",
        "│ Δ measure(station)\n│ ├ low {value} →\n│ │ ┆ ■ done {reading_of_one_station {value, \
         station, pick(value, station, station)}}\n│ ├ high {value}             → ■ failed\n",
        "│ ║ ├ low {value} →\n│ ║ │ ┆ forward measure(pick(",
        "│ ║ ├ high {value}             → ↑ round(count + 1)\n",
        "│ │ ├ low {value} →\n│ │ │ ┆ ■ got {pick(pick(",
        "│ │ ├ high {value} →\n│ │ │ ┆ ■ got {pick(value, reading, ",
        "│ │ └ out_of_every_known_range → ■ none\n",
    ] {
        assert!(formatted.contains(kept), "{kept}");
    }
    assert_eq!(
        surface::elaborate(input).unwrap().print(),
        surface::elaborate(formatted).unwrap().print()
    );
    let report = script::check_surface(formatted);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 12);
}

/// [G13] (review finding RS10): a statement stands in at most 64 blocks, an
/// expression is a tree at most 256 deep, and it holds at most 1,024
/// brackets and prefix operators nested in one another. A program at each
/// limit reads, formats, runs and is checked, on a stack of
/// `surface::STACK_BYTES`; one past it is refused with the clause, and so
/// is one far past it, which the reader's recursion would not survive
/// without the limits.
#[test]
fn g13_limits_the_depth_of_blocks_and_expressions_rs10() {
    let program = |body: &str| {
        format!(
            "function f(a: u32): u32 := a\n\ncontrol main(x: u32, b: bool) ■ done {{v: u32}}\n\
             {body}│ ■ done {{0}}\n╵\n\n//! run main(3, true) => done done {{3}}\n"
        )
    };
    let tests = |count: usize| {
        let mut body = String::new();
        for depth in 0..count {
            body.push_str(&format!("│ {}? x > 0 →\n", "┆ ".repeat(depth)));
        }
        body.push_str(&format!("│ {}■ done {{x}}\n", "┆ ".repeat(count)));
        program(&body)
    };
    let value = |expr: &str| program(&format!("│ v: u32 := {expr}\n│ ■ done {{v}}\n"));
    let calls = |count: usize| value(&format!("{}x{}", "f(".repeat(count), ")".repeat(count)));
    let chain = |count: usize| value(&format!("x{}", " + 0".repeat(count)));
    let parens = |count: usize| value(&format!("{}x{}", "(".repeat(count), ")".repeat(count)));
    let negations = |count: usize| {
        program(&format!(
            "│ ? {}(b = true) → ■ done {{x}}\n",
            "¬".repeat(count)
        ))
    };
    let inline = |count: usize| program(&format!("│ {}■ done {{x}}\n", "? x > 0 → ".repeat(count)));
    let blocks = format!(
        "a statement stands in more than {} blocks",
        surface::MAX_BLOCKS
    );
    let deep = format!(
        "an expression is a tree more than {} deep",
        surface::MAX_EXPRESSION_DEPTH
    );
    let brackets = format!(
        "an expression holds more than {} brackets and prefix operators nested in one another",
        surface::MAX_BRACKETS
    );
    // At each limit: the innermost statement stands in 64 blocks, and each
    // expression is 256 deep or holds 1,024 brackets.
    for source in [
        tests(63),
        inline(63),
        calls(255),
        chain(255),
        negations(254),
        parens(1024),
    ] {
        let formatted = surface::format(&source).unwrap_or_else(|error| panic!("{error}"));
        let report = surface::on_stack(|| script::check_surface(&formatted));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert_eq!(report.rejected, None);
    }
    // One past each limit, and far past it.
    for (source, message) in [
        (tests(64), &blocks),
        (inline(64), &blocks),
        (inline(600_000), &blocks),
        (calls(256), &deep),
        (chain(256), &deep),
        (chain(1_500_000), &deep),
        (negations(255), &deep),
        (value(&format!("x{}", ".a".repeat(1_000_000))), &deep),
        (
            program(&format!("│ x{}.push(1)\n", ".a".repeat(1_000_000))),
            &deep,
        ),
        (parens(1025), &brackets),
        (parens(1_000_000), &brackets),
    ] {
        let error = surface::elaborate(&source).expect_err("too deep");
        assert_eq!(error.clause, "G13", "{error}");
        assert!(error.message == *message, "{error}");
        assert_eq!(
            surface::format(&source).expect_err("too deep").clause,
            "G13"
        );
    }
}

/// The files of the paper corpus whose layout the formatter keeps as their
/// author wrote it (review finding RS14): the corpus is the layout that the
/// formatter is held to. Since 2 December 2026 that is every file that reads;
/// `settings/http.txt` was the last, kept apart by its escapes `\{` (RS3).
#[test]
fn the_formatter_keeps_the_corpus_files_as_they_are_written_g10() {
    for file in [
        "library/membership.txt",
        "library/ordered_search.txt",
        "library/ordering.txt",
        "library/partition.txt",
        "library/reduction.txt",
        "library/search.txt",
        "library/sequence_batches.txt",
        "library/traversal.txt",
        "programs/interpreter.txt",
        "programs/retry_client.txt",
        "settings/json_file.txt",
        "settings/loopback_http.txt",
        "settings/http.txt",
        "settings/main.txt",
        "settings/server.txt",
        "settings/settings.txt",
    ] {
        let path = format!("../docs/v2/corpus/{file}");
        let source = std::fs::read_to_string(&path).expect(file);
        let formatted =
            surface::format_file(&path).unwrap_or_else(|error| panic!("{file}: {error}"));
        assert!(formatted == source, "{file} is not kept:\n{formatted}");
    }
}

/// A string literal is written as its author wrote it (section 3 of the
/// surface; review findings RS3 and RS14): `\{` and `\}` keep a brace from
/// the interpolation that comes with the library, and a brace written
/// without one introduces a substitution. Keep those meanings distinct in
/// either order. Two spellings of the same plain literal use its usual spelling.
#[test]
fn g10_writes_a_string_literal_as_its_author_wrote_it_rs3() {
    let source = r#"control show(name: string, x: string, y: string) ■ done uses console.write
│ emit("\{\"saved\":true\}")
│ emit("http://{name}")
│ emit("a\qb\tc")
│ emit("{x}")
│ emit("\{x\}")
│ emit("\{\x\}")
│ emit("\{y\}")
│ emit("{y}")
│ emit("s\ame")
│ emit("same")
│ ■ done
╵
"#;
    let formatted = surface::format(source).expect("it formats");
    let expected = source
        .replace(r#"emit("s\ame")"#, r#"emit("same")"#)
        .replace(r#"emit("\{\x\}")"#, r#"emit("\{x\}")"#);
    assert_eq!(formatted, expected);
    assert_eq!(surface::format(&formatted).expect("again"), formatted);
    let before = surface::elaborate(source).expect("it reads").print();
    let after = surface::elaborate(&formatted).expect("it reads").print();
    assert_eq!(before, after);
    assert!(before.contains(r#":= "{\"saved\":true}""#), "{before}");
}

/// Section 4 of the surface, as the author decided on 1 December 2026
/// (review finding RS12). A contextual word can be a field, a parameter,
/// a result field and a local. Test it as a control too, including the
/// three refusals of 20 December 2026 ([C1], RS47). The words
/// of the word form are keywords and name nothing. An `async control` is
/// not named `next`, since `await next` takes the next member of a task set
/// ([G7b]); a control that is not `async` may be.
#[test]
fn contextual_words_are_names_and_next_names_no_async_control_g7b() {
    const CONTEXTUAL: [&str; 21] = [
        "as",
        "clone",
        "copy",
        "implement",
        "import",
        "into",
        "len",
        "next",
        "on",
        "release",
        "retains",
        "self",
        "tasks",
        "trait",
        "type",
        "view",
        "bool",
        "string",
        "usize",
        "u8",
        "i64",
    ];
    let program = |word: &str, callee: &str| {
        format!(
            "struct holder {{{word}: u32}}\n\n\
             control takes({word}: u32) ■ got {{{word}: u32}}\n│ ■ got {{{word}}}\n╵\n\n\
             control {callee}() ■ done\n│ ■ done\n╵\n\n\
             control main() ■ ok {{value: u32}}\n\
             │ {word} := 3\n\
             │ h := holder {{{word}}}\n\
             │ Δ takes(h.{word}): got {{other}}\n\
             │ {callee}()\n\
             │ ■ ok {{other}}\n╵\n\n\
             //! run main() => done ok {{3}}\n"
        )
    };
    for word in CONTEXTUAL.into_iter().chain(["old", "box"]) {
        let callee = if matches!(word, "old" | "box" | "tasks") {
            let conflict = script::check_surface(&program(word, word));
            let message = format!("`{word}` is reserved and cannot name a callable [C1]");
            assert!(
                conflict.failures.iter().any(|f| f.contains(&message)),
                "{word}: {:?}",
                conflict.failures
            );
            "finish"
        } else {
            word
        };
        let report = script::check_surface(&program(word, callee));
        assert!(
            report.failures.is_empty() && report.runs == 1,
            "{word}: {:?}",
            report.failures
        );
    }
    for word in [
        "in", "for", "ref", "move", "delta", "loop", "auto", "uses", "run",
    ] {
        let report = script::check_surface(&program(word, word));
        assert!(
            report
                .failures
                .iter()
                .any(|f| f.contains("the program is refused")),
            "`{word}` is read as a name: {:?}",
            report.failures
        );
    }

    let async_next = "async control next() ■ done\n│ ■ done\n╵\n\n//! reject G7b\n";
    let report = script::check_surface(async_next);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.rejected.as_deref(), Some("G7b"));
    let async_other = "async control following() ■ done\n│ ■ done\n╵\n\n//! check\n";
    let report = script::check_surface(async_other);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}

/// `outcome<f>` in the grammar of the surface, as the author decided on 1
/// December 2026 (review finding RS13): the type of a captured outcome of
/// the control `f` ([C4] of the core) stands in a field of a struct or a
/// variant and in a parameter, also before `f`, and a decision on a name of
/// that type takes the alternatives of `f`. It is refused where a payload of
/// `f` holds a borrow ([T6]), and where `f` is neither a control nor an
/// outcome ([C1]).
#[test]
fn a_captured_outcome_has_the_type_outcome_of_its_control_rs13() {
    let report = script::check_surface(include_str!("slice2_surface/outcome_types.rails"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 4);

    let lending = "\
struct held {o: outcome<peek>}

extern control peek(v: &[u32]) ■ first {x: &u32 ∈ v} │ empty

//! reject T6
";
    let undeclared = "\
control settle(o: outcome<nothing>) ■ done
│ ■ done
╵

//! reject C1
";
    for (source, clause) in [(lending, "T6"), (undeclared, "C1")] {
        let report = script::check_surface(source);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.rejected.as_deref(), Some(clause));
    }
}

/// Both forms of a variant declaration can end up with a constructor
/// too wide for a single marked line. The colon form can continue fields
/// without introducing a new kind of arm or continuation.
#[test]
fn a_wide_variant_constructor_uses_signature_continuations_rs14() {
    let fields = "station_identifier_from_the_first_report: u32, temperature_from_the_second_report: u32, wind_speed_at_the_third_station: u32";
    let body = "\ncontrol sample() ■ value {p: packet}\n│ ■ value {packet.reading {1, 2, 3}}\n╵\n\n//! check\n//! run sample() => done value {packet.reading {1, 2, 3}}\n";
    let horizontal = format!("variant packet: empty │ reading {{{fields}}}\n{body}");
    let vertical = format!("variant packet\n├ empty\n└ reading {{{fields}}}\n{body}");
    let formatted = surface::format(&horizontal).unwrap();
    assert_eq!(surface::format(&vertical).unwrap(), formatted);
    assert!(
        formatted
            .starts_with("variant packet:\n    empty\n    │ reading {\n        station_identifier"),
        "{formatted}"
    );
    assert!(formatted.lines().all(|line| line.chars().count() <= 100));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(&horizontal).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let run = script::check_surface(&formatted);
    assert!(run.failures.is_empty(), "{:?}", run.failures);
    assert_eq!(run.runs, 1);
}

/// The status belongs to the whole alternative. A trailing comment and
/// the next alternative stay outside a wrapped payload.
#[test]
fn a_wide_outcome_payload_keeps_its_status_and_next_alternative_rs14() {
    let source = "pub outcome readings\n\
        ├ measured {temperature_at_the_first_station: u32, temperature_at_the_second_station: u32, temperature_at_the_third_station: u32} ↦ 7\n\
        ┄ No station has replied.\n\
        └ quiet ↦ 0\n\n\
        control report() ■ readings\n│ ■ measured {7, 8, 9}\n╵\n\n\
        //! check\n//! run report() => done measured {7, 8, 9}\n";
    let formatted = surface::format(source).unwrap();
    assert!(
        formatted.contains("    } ↦ 7\n    ┄ No station has replied.\n    │ quiet ↦ 0"),
        "{formatted}"
    );
    assert!(formatted.lines().all(|line| line.chars().count() <= 100));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let run = script::check_surface(&formatted);
    assert!(run.failures.is_empty(), "{:?}", run.failures);
    assert_eq!(run.runs, 1);
    // Two spaces at the start of a declaration continuation violate [Y1].
    let broken = formatted.replace("    │ quiet", "  │ quiet");
    assert_eq!(surface::format(&broken).unwrap_err().clause, "Y1");
}

/// Arguments at the start of a rail continuation stay there, including a
/// nested call and an argument after punctuation inside a quoted string.
#[test]
fn g10_keeps_argument_breaks_in_rail_statements_rs14() {
    let source = r#"function pick(a: u32, b: u32, c: u32): u32 := c
function flag(a: bool, b: bool): bool := b
extern control fetch(a: u32, b: u32, c: u32) ■ ok {v: u32}
control gather(x: u32) ■ ok {v: u32}
│ a := pick(x,
│     pick(0,
│         1, x), 9)
│ ┄ The next call has a different break.
│ flagged := flag("comma, quote \" and closing )" = "",
│     "open (" = "")
│ forward fetch(
│     a, x,
│     5)
╵

//! check
//! run gather(3) with [fetch -> ok {9}] => done ok {9}
"#;
    let input = source.replace("│     a, x,", "│       a,x,");
    let formatted = surface::format(&input).unwrap();
    assert_eq!(formatted, source);
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(&input).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let joined = source.replace("a, x,\n│     5", "a, x, 5");
    assert!(surface::format(&joined).unwrap().contains("│     a, x, 5)"));
    let broken = source.replace("│     a, x,", "│ ┄ interrupted\n│     a, x,");
    assert_eq!(surface::format(&broken).unwrap_err().clause, "Y8");
}

/// The junction stays on the arm's first line. An adapter still has no arm
/// block. A comment and the following arm stay at their original nesting.
#[test]
fn g10_continues_wide_marked_arms_without_opening_a_block_rs14() {
    let source = r#"extern control measure(station: u32) ■ low {value: u32} │ high

control adapt(
    station_with_a_rather_long_name_for_this_test: u32, other_station_with_a_long_name: u32
)
    ■ done {first: u32, second: u32}
    ■ failed
│ ■ Δ measure(station_with_a_rather_long_name_for_this_test)
│ ├ low {value} → ■ done {other_station_with_a_long_name, station_with_a_rather_long_name_for_this_test}
│ ┄ A high measurement has no payload.
│ └ high → failed
╵

//! check
//! run adapt(1, 2) with [measure -> low {0}] => done done {2, 1}
//! run adapt(1, 2) with [measure -> high] => done failed
"#;
    let formatted = surface::format(source).unwrap();
    assert!(formatted.contains("│ ├ low {value} → ■ done {\n│       other_station_with_a_long_name, station_with_a_rather_long_name_for_this_test}\n│ ┄ A high measurement has no payload.\n│ └ high"));
    assert!(formatted.lines().all(|line| line.chars().count() <= 100));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 2);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    for (comment, ending) in [
        ("ok", "this_test} ┄ ok\n│ ┄ A high"),
        (
            "This comment follows the complete mapped payload.",
            "this_test}\n│ ┄ This comment follows the complete mapped payload.\n│ ┄ A high",
        ),
    ] {
        let trailing = source.replace("this_test}\n│ ┄", &format!("this_test}} ┄ {comment}\n│ ┄"));
        let printed = surface::format(&trailing).unwrap();
        assert!(printed.contains(ending), "{printed}");
        assert_eq!(surface::format(&printed).unwrap(), printed);
        assert!(printed.lines().all(|line| line.chars().count() <= 100));
        assert_eq!(
            surface::elaborate(&printed).unwrap().print(),
            surface::elaborate(&trailing).unwrap().print()
        );
    }
    let block = source.replace("→ ■ done {", "→\n│ │ ┆ ■ done {");
    assert_eq!(surface::format(&block).unwrap_err().clause, "U13");
    let wrong_rail = formatted.replace("│       other_station", "│ ║       other_station");
    assert_eq!(surface::format(&wrong_rail).unwrap_err().clause, "Y8");
}

#[test]
fn g10_keeps_argument_breaks_in_a_function_expression_rs14() {
    let source = r#"function pick(a: u32, b: u32, c: u32): u32 := c
function composed(x: u32): u32 := pick(x,
    pick(0, 1, x), 9)
control gather(x: u32) ■ ok {v: u32}
│ ■ ok {composed(x)}
╵

//! check
//! run gather(3) => done ok {9}
"#;
    let formatted = surface::format(source).unwrap();
    assert!(
        formatted
            .contains("function composed(x: u32): u32 :=\n    pick(x,\n        pick(0, 1, x), 9)")
    );
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let broken = source.replace("    pick(0, 1, x), 9)", "  pick(0, 1, x), 9)");
    assert_eq!(surface::format(&broken).unwrap_err().clause, "Y1");
}

#[test]
fn g10_keeps_vector_constructor_and_exit_field_breaks_rs14() {
    let source = r#"struct point {x: u32, y: u32}
control gather(x: u32) ■ ok {values: [u32], p: point}
│ values: [u32] := [x,
│     2, 3]
│ p := point {
│     x, 4}
│ ■ ok {values,
│     p}
╵

//! check
//! run gather(1) => done ok {[1, 2, 3], point {1, 4}}
"#;
    let input = source.replace("│     2, 3]", "│          2,3]");
    let formatted = surface::format(&input).unwrap();
    assert_eq!(formatted, source);
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(&input).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let broken = source.replace("│     p}", "│ ║     p}");
    assert_eq!(surface::format(&broken).unwrap_err().clause, "Y8");
}

#[test]
fn g10_keeps_list_breaks_in_conditions_decisions_and_marked_arms_rs14() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
extern control step(x: u32, y: u32) ■ low {v: u32} │ high
control route(x: u32) ■ ok {v: u32} │ failed
│ ? pick(x,
│     0) > x → ■ failed
│ ■ Δ step(x,
│     1): low {v} → ok {v} │ high → failed
╵

control marked(x: u32) ■ ok {v: u32} │ failed
│ ■ Δ step(x, 1)
│ ├ low {v} → ok {pick(x,
│       v)}
│ └ high → failed
╵

//! check
//! run route(3) with [step -> low {7}] => done ok {7}
//! run marked(3) with [step -> low {7}] => done ok {7}
"#;
    let formatted = surface::format(source).unwrap();
    assert!(formatted.contains("│ ? pick(x,\n│     0) > x → ■ failed"));
    assert!(formatted.contains("│ ■ Δ step(x,\n│     1): low {v} → ok {v} │ high → failed"));
    assert!(formatted.contains("│ ├ low {v} → ok {pick(x,\n"));
    assert!(
        formatted
            .lines()
            .any(|line| line.trim_start_matches('│').trim_start() == "v)}")
    );
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 2);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let broken = source.replace("│     0)", "│ ║     0)");
    assert_eq!(surface::format(&broken).unwrap_err().clause, "Y8");
}

#[test]
fn g10_matches_written_lists_across_redundant_parentheses_rs14() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
control gather(x: u32) ⊢ x ≤ 1000 ■ ok {v: u32}
│ a := pick((x), 7) + pick((0),
│     x)
│ ■ ok {a}
╵

//! check
//! run gather(3) => done ok {10}
"#;
    let formatted = surface::format(source).unwrap();
    assert!(formatted.contains("│ a := pick(x, 7) + pick(0,\n│     x)"));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let broken = source.replace("pick((0),", "pick((0,");
    assert!(surface::format(&broken).is_err());
}

#[test]
fn g10_aligns_only_arrows_on_the_junction_line_rs14() {
    let source = r#"extern control measure() ■ low {a: u32, b: u32, c: u32} │ high

control adapt() ■ ok {v: u32} │ failed
│ ■ Δ measure()
│ ├ low {first_reading_from_the_previous_station, second_reading_from_the_previous_station, third_reading_from_the_previous_station} → ok {third_reading_from_the_previous_station}
│ └ high → failed
╵

//! check
//! run adapt() with [measure -> low {1, 2, 3}] => done ok {3}
//! run adapt() with [measure -> high] => done failed
"#;
    let formatted = surface::format(source).unwrap();
    assert!(formatted.contains("│ ├ low {\n"));
    assert!(formatted.contains("│ └ high → failed\n"));
    assert!(formatted.lines().all(|line| line.chars().count() <= 100));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 2);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let no_last = source.replace("└ high", "├ high");
    assert_eq!(surface::format(&no_last).unwrap_err().clause, "Y7");
}

#[test]
fn g10_keeps_argument_breaks_when_plain_statements_become_rails_rs14() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
control gather(x: u32) exits ok {v: u32} {
    first := pick(x, 0)
    value := pick(first,
        x)
    exit ok {value}
}

//! check
//! run gather(3) => done ok {3}
"#;
    let formatted = surface::format(source).unwrap();
    assert!(
        formatted
            .contains("│ first := pick(x, 0)\n│ value := pick(first,\n│     x)\n│ ■ ok {value}")
    );
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&formatted).unwrap().print()
    );
    let report = script::check_surface(&formatted);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let broken = source.replace("        x)", "        x");
    assert!(surface::format(&broken).is_err());
}

#[test]
fn g9_shared_lines_keep_only_the_owning_statements_argument_breaks() {
    let source = "function pick(a: u32, b: u32): u32 := b
control gather(x: u32) exits ok {v: u32} {
    first := pick(x, 0); value := pick(first,
        x); other := pick(value, 7)
    exit ok {other}
}

//! check
//! run gather(3) => done ok {7}
";
    let printed = surface::format(source).unwrap();
    assert!(printed.contains(
        "│ first := pick(x, 0)\n│ value := pick(first,\n│     x)\n│ other := pick(value, 7)"
    ));
    let padded = source.replace("pick(first,\n", "pick(first, \t\n");
    assert_eq!(surface::format(&padded).unwrap(), printed);
    assert_eq!(surface::format(&printed).unwrap(), printed);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&printed).unwrap().print()
    );
    let report = script::check_surface(&printed);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(surface::format(&source.replace("x); other", "x; other")).is_err());
}

/// Check both ends of a decision at the physical column limit. A width
/// measured without the body rails, or a strict inequality at column 100,
/// changes the selected layout.
#[test]
fn g10_marked_arms_at_columns_99_100_and_101_rs14() {
    for depth in 0..=2 {
        let prefix = format!("│ {}", "┆ ".repeat(depth));
        for width in [99, 100, 101] {
            for last in [false, true] {
                let marker = if last { '└' } else { '├' };
                let head = format!("{prefix}{marker} found {{v}} → ok {{");
                let parameter = "n".repeat(width - head.chars().count() - 1);
                let arm = format!("{head}{parameter}}}");
                let mut body = String::new();
                for level in 0..depth {
                    body.push_str(&format!("│ {}? 1 = 1 →\n", "┆ ".repeat(level)));
                }
                body.push_str(&format!("{prefix}■ Δ fetch()\n"));
                if last {
                    body.push_str(&format!("{prefix}├ absent → failed\n{arm}\n"));
                } else {
                    body.push_str(&format!("{arm}\n{prefix}└ absent → failed\n"));
                }
                if depth > 0 {
                    body.push_str("│ ■ failed\n");
                }
                let source = format!(
                    "extern control fetch() ■ found {{v: u32}} │ absent\ncontrol adapt({parameter}: u32) ■ ok {{v: u32}} │ failed\n{body}╵\n\n//! check\n//! run adapt(6) with [fetch -> found {{1}}] => done ok {{6}}\n//! run adapt(6) with [fetch -> absent] => done failed\n"
                );
                let formatted = surface::format(&source).unwrap();
                assert_eq!(
                    formatted.lines().any(|line| line == arm),
                    width <= 100,
                    "{formatted}"
                );
                assert!(
                    formatted.lines().all(|line| line.chars().count() <= 100),
                    "{formatted}"
                );
                assert_eq!(surface::format(&formatted).unwrap(), formatted);
                assert_eq!(
                    surface::elaborate(&source).unwrap().print(),
                    surface::elaborate(&formatted).unwrap().print()
                );
                let report = script::check_surface(&formatted);
                assert_eq!(report.runs, 2);
                assert!(report.failures.is_empty(), "{:?}", report.failures);
            }
        }
    }
}

fn check_plain_layout(source: &str, expected: &str, runs: usize, invalid: &str, clause: &str) {
    let printed = surface::format(source).unwrap();
    assert!(
        printed.contains(expected),
        "expected {expected:?} in\n{printed}"
    );
    assert_eq!(surface::format(&printed).unwrap(), printed);
    assert_eq!(
        surface::elaborate(source).unwrap().print(),
        surface::elaborate(&printed).unwrap().print()
    );
    for text in [source, &printed] {
        let report = script::check_surface(text);
        assert_eq!(report.runs, runs);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }
    assert_eq!(surface::format(invalid).unwrap_err().clause, clause);
}

#[test]
fn g9_trailing_comment_follows_the_last_statement_on_its_line() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
control gather(x: u32) exits ok {v: u32} {
    first := pick(x, 0); value := pick(first, x) // last call
    exit ok {value}
}

//! check
//! run gather(3) => done ok {3}
"#;
    check_plain_layout(
        source,
        "│ first := pick(x, 0)\n│ value := pick(first, x) ┄ last call\n│ ■ ok {value}",
        1,
        &source.replace("value := pick", "value := )"),
        "G8",
    );
}

#[test]
fn g9_braced_test_keeps_the_predicates_split_call() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
control gather(x: u32) exits ok {v: u32} {
    if pick(0,
        x) == 3 => { exit ok {x} }
    exit ok {0}
}

//! check
//! run gather(3) => done ok {3}
"#;
    check_plain_layout(
        source,
        "│ ? pick(0,\n│     x) = 3 →\n│ ┆ ■ ok {x}",
        1,
        &source.replace("== 3 =>", "== 3 ;"),
        "Y6",
    );
}

#[test]
fn g9_inline_test_keeps_the_consequences_argument_break() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
control gather(x: u32) exits ok {v: u32} {
    if x == 3 => exit ok {pick(0,
        x)}
    exit ok {0}
}

//! check
//! run gather(3) => done ok {3}
"#;
    check_plain_layout(
        source,
        "│ ? x = 3 → ■ ok {pick(0,\n│     x)}",
        1,
        &source.replace("== 3 =>", "== 3 ;"),
        "Y6",
    );
    let both = source.replace("if x == 3", "if pick(0,\n        x) == 3");
    check_plain_layout(
        &both,
        "│ ? pick(0,\n│     x) = 3 → ■ ok {pick(0,\n│     x)}",
        1,
        &both.replace("== 3 =>", "== 3 ;"),
        "Y6",
    );
}

#[test]
fn g9_decision_operand_keeps_its_own_argument_break() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
extern control ask(x: u32) exits yes | no
control gather(x: u32) exits ok {v: u32} {
    delta ask(pick(0,
        x)) { yes => exit ok {x}, no => exit ok {0} }
}

//! check
//! run gather(3) with [ask -> yes] => done ok {3}
//! run gather(3) with [ask -> no] => done ok {0}
"#;
    check_plain_layout(
        source,
        "│ Δ ask(pick(0,\n│     x)): yes → ■ ok {x} │ no → ■ ok {0}",
        2,
        &source.replace("yes => exit", "yes => )"),
        "G8",
    );
    let block = source.replace("yes => exit ok {x}", "yes => { exit ok {x} }");
    check_plain_layout(
        &block,
        "│ Δ ask(pick(0,\n│     x))\n│ ├ yes →",
        2,
        &block.replace("yes => {", "yes => ) {"),
        "G8",
    );
}

#[test]
fn g9_decision_arms_keep_their_own_argument_breaks() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
extern control ask() exits yes | no
control gather(x: u32) exits ok {v: u32} {
    delta ask() { yes => exit ok {pick(0,
        x)}, no => exit ok {0} }
}

//! check
//! run gather(3) with [ask -> yes] => done ok {3}
//! run gather(3) with [ask -> no] => done ok {0}
"#;
    check_plain_layout(
        source,
        "│ Δ ask(): yes → ■ ok {pick(0,\n│     x)} │ no → ■ ok {0}",
        2,
        &source.replace("yes => exit", "yes => )"),
        "G8",
    );
    let vertical = source.replace("no => exit ok {0}", "no => { exit ok {0} }");
    check_plain_layout(
        &vertical,
        "│ ├ yes → ■ ok {pick(0,\n│       x)}",
        2,
        &vertical.replace("yes => exit", "yes => )"),
        "G8",
    );
    let reading = "r".repeat(76);
    let moved = vertical
        .replace(
            "    delta ask()",
            &format!("    {reading} := x\n    delta ask()"),
        )
        .replace(
            "pick(0,\n        x)",
            &format!("pick({reading},\n        x)"),
        );
    check_plain_layout(
        &moved,
        &format!("│ ├ yes →\n│ │ ┆ ■ ok {{pick({reading},\n│ │ ┆     x)}}"),
        2,
        &moved.replace("yes => exit", "yes => )"),
        "G8",
    );
}

#[test]
fn g6_an_extracted_loop_invariant_keeps_its_argument_break() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
control gather(x: u32) exits ok {v: u32} {
    loop step {
        where pick(0,
            x) == x
        exit ok {x}
    }
}

//! check
//! run gather(3) => done ok {3}
"#;
    check_plain_layout(
        source,
        "│ ║ ⊢ pick(0,\n│ ║     x) = x\n│ ║ ■ ok {x}",
        1,
        &source.replace("loop step {", "loop step ;"),
        "G9",
    );
    let rails = "function pick(a: u32, b: u32): u32 := b\ncontrol gather(x: u32) ■ ok {v: u32}\n│ ↻ step\n│ ║ ⊢ pick(0,\n│ ║     x) = x\n│ ║ ■ ok {x}\n╵\n\n//! check\n//! run gather(3) => done ok {3}\n";
    assert_eq!(
        surface::format(rails).unwrap(),
        surface::format(source).unwrap()
    );
    let comment = rails.replace("│ ║ ⊢", "│ ║ ┄ before the invariant\n│ ║ ⊢");
    let printed = surface::format(&comment).unwrap();
    assert_eq!(printed.matches("before the invariant").count(), 1);
    assert!(printed.contains("│ ║ ┄ before the invariant\n│ ║ ⊢ pick(0,\n"));
    assert_eq!(surface::format(&printed).unwrap(), printed);
}

#[test]
fn y5_plain_labels_expand_only_for_breaks_that_survive_printing() {
    let source = r#"function pick(a: u32, b: u32): u32 := b
extern control ask() exits yes | no
control gather(x: u32) exits ok {v: u32} {
    delta ask() { yes, no }
    [yes]: exit ok {pick(0,
        x)}
    [no]: exit ok {0}
}

//! check
//! run gather(3) with [ask -> yes] => done ok {3}
//! run gather(3) with [ask -> no] => done ok {0}
"#;
    check_plain_layout(
        source,
        "╞═ yes\n│ ┆ ■ ok {pick(0,\n│ ┆     x)}\n╞═ no: ■ ok {0}",
        2,
        &source.replace("[yes]:", "[yes]"),
        "G9",
    );
    let grouped = source.replace("pick(0,\n        x)", "(\n        x)");
    check_plain_layout(
        &grouped,
        "╞═ yes: ■ ok {x}\n╞═ no:  ■ ok {0}",
        2,
        &grouped.replace("[yes]:", "[yes]"),
        "G9",
    );
}

#[test]
fn y5_label_keeps_a_horizontal_decision_through_column_100() {
    let source = r#"control choose(flag: bool, keep: bool) ■ yes │ no
│ ? flag ∧ keep → ■ yes
│ ■ no
╵

control route(flag: bool) ■ yes │ no
│ Δ choose(flag, true): yes │ no
│
╞═ yes: ■ Δ choose(flag, true): yes │ no
╞═ no: ■ no
╵

//! check
//! run route(true) => done yes
//! run route(false) => done no
"#;
    let disposition = "■ Δ choose(flag, true): yes │ no";
    let label = format!("╞═ yes: {disposition}");
    for width in [99, 100, 101] {
        let name = "g".repeat(width - label.chars().count() + "choose".len());
        let program = source.replace("choose", &name);
        let disposition = disposition.replace("choose", &name);
        let expected = if width <= 100 {
            format!("╞═ yes: {disposition}")
        } else {
            format!("╞═ yes\n│ ┆ {disposition}")
        };
        let invalid = program.replace(&disposition, &format!("■ Δ {name}(flag, true): yes │"));
        check_plain_layout(&program, &expected, 2, &invalid, "U7");
    }
}

#[test]
fn u10_for_each_collection_indices_keep_surface_string_spelling() {
    let source = r#"control gather(x: u32) exits ok {v: u32} {
    xs := [[x, x]]
    for item in xs[len("a\{b\}") * 0] {
        exit ok {item}
    }
    exit ok {0}
}

//! check
//! run gather(3) => done ok {3}
"#;
    check_plain_layout(
        source,
        "│ ∀ item ∈ xs[len(\"a\\{b\\}\") * 0]",
        1,
        &source.replace("for item in", "for item ;"),
        "U10",
    );
    let method = source.replace(r#"len("a\{b\}") * 0"#, r#"0 * len(trim(""))"#);
    check_plain_layout(
        &method,
        r#"│ ∀ item ∈ xs[0 * len("".trim())]"#,
        1,
        &method.replace("for item in", "for item ;"),
        "U10",
    );
}

#[test]
fn g9_identical_assignments_keep_their_own_break_across_shared_line_boundaries() {
    for (open, close, rail) in [
        ("", "", "│ "),
        ("    if true => {\n", "    }\n    exit ok {0}\n", "│ ┆ "),
        ("    loop step {\n", "    }\n", "│ ║ "),
    ] {
        for left in ["; ", "\n    "] {
            for right in ["; ", "\n    "] {
                for (middle, continued) in [
                    ("pick(\n        v, x)", "pick(\n{rail}    v, x)"),
                    ("pick(v,\n        x)", "pick(v,\n{rail}    x)"),
                ] {
                    let source = format!(
                        "function pick(a: u32, b: u32): u32 := b\ncontrol gather(x: u32) exits ok {{v: u32}} {{\n    note := \"déjà;λ\"; mutable v := x\n{open}    v <- pick(v, x){left}v <- {middle}{right}v <- pick(v, x)\n    exit ok {{v}}\n{close}}}\n\n//! check\n//! run gather(3) => done ok {{3}}\n"
                    );
                    let middle = continued.replace("{rail}", rail);
                    let expected =
                        format!("{rail}v ← pick(v, x)\n{rail}v ← {middle}\n{rail}v ← pick(v, x)");
                    check_plain_layout(
                        &source,
                        &expected,
                        1,
                        &source.replace("mutable v :=", "mutable v )"),
                        "G8",
                    );
                    let mut reads = 0;
                    let unsaved = surface::format_with_files("editor/main.rails", &mut |path| {
                        assert_eq!(path, "editor/main.rails");
                        reads += 1;
                        Ok(source.clone())
                    })
                    .unwrap();
                    assert_eq!(reads, 1);
                    assert_eq!(unsaved, surface::format(&source).unwrap());
                }
            }
        }
    }
}

fn check_signature_layout(source: &str, expected: &str, runs: usize, invalid: &str, clause: &str) {
    check_plain_layout(source, expected, runs, invalid, clause);
    let printed = surface::format(source).unwrap();
    for line in printed.lines() {
        assert!(line.chars().count() <= 100, "over 100 columns: {line}");
    }
}

#[test]
fn rs14_explicit_control_wraps_its_effect_list() {
    let source = r#"extern control read() exits ok uses station.sensor_north_reading_channel, station.sensor_south_reading_channel, station.sensor_east_reading_channel, station.sensor_west_reading_channel
control gather() exits ok uses station.sensor_north_reading_channel, station.sensor_south_reading_channel, station.sensor_east_reading_channel, station.sensor_west_reading_channel { forward read() }

//! check
//! run gather() with [read -> ok] => done ok
"#;
    check_signature_layout(
        source,
        "station.sensor_south_reading_channel,\n        station.sensor_east_reading_channel",
        1,
        &source.replace("station.sensor_north_reading_channel,", "station.,"),
        "G8",
    );
}

#[test]
fn rs14_inferred_contract_wraps_its_effect_list() {
    let source = r#"extern control read() exits ok uses station.sensor_north_reading_channel, station.sensor_south_reading_channel, station.sensor_east_reading_channel, station.sensor_west_reading_channel
control gather() exits auto uses station.sensor_north_reading_channel, station.sensor_south_reading_channel, station.sensor_east_reading_channel, station.sensor_west_reading_channel { forward read() }

//! check
//! run gather() with [read -> ok] => done ok
"#;
    check_signature_layout(
        source,
        "    ■ auto\n    uses station.sensor_north_reading_channel, station.sensor_south_reading_channel,\n        station.sensor_east_reading_channel",
        1,
        &source.replace("station.sensor_north_reading_channel,", "station.,"),
        "G8",
    );
}

#[test]
fn rs14_written_effect_breaks_and_comments_stay_with_their_names() {
    let source = r#"extern control read() exits ok uses net.read, // reads
        net.write
control gather() exits ok uses net.read, // reads
        net.write { forward read() }

//! check
//! run gather() with [read -> ok] => done ok
"#;
    check_signature_layout(
        source,
        "uses net.read, ┄ reads\n        net.write",
        1,
        &source.replace("net.read,", "net.,"),
        "G8",
    );
    let after_keyword = source.replace("uses net.read,", "uses\n        net.read,");
    check_signature_layout(
        &after_keyword,
        "uses\n        net.read, ┄ reads\n        net.write",
        1,
        &after_keyword.replace("net.read,", "net.,"),
        "G8",
    );
}

#[test]
fn rs14_boundary_wraps_retained_names() {
    let source = r#"boundary protect(sensor_north_reading_channel: u32, sensor_south_reading_channel: u32, sensor_east_reading_channel: u32, sensor_west_reading_channel: u32) retains sensor_north_reading_channel, sensor_south_reading_channel, sensor_east_reading_channel, sensor_west_reading_channel
│ terminate
╵
contingency(m: string)
│ terminate
╵

control gather() ■ ok
│ supervise protect(1, 2, 3, 4)
│ ■ ok
╵

//! check
//! run gather() => done ok
"#;
    check_signature_layout(
        source,
        "sensor_east_reading_channel,\n        sensor_west_reading_channel",
        1,
        &source.replace("retains sensor_north", "retains .sensor_north"),
        "G12",
    );
}

#[test]
fn rs14_retained_names_keep_their_break_and_comment() {
    let source = r#"boundary protect(left: u32, right: u32) retains left, // first retained value
        right
│ terminate
╵
contingency(m: string)
│ terminate
╵

control gather() ■ ok
│ supervise protect(1, 2)
│ ■ ok
╵

//! check
//! run gather() => done ok
"#;
    check_signature_layout(
        source,
        "retains left, ┄ first retained value\n        right",
        1,
        &source.replace("retains left,", "retains .left,"),
        "G12",
    );
}

#[test]
fn rs14_control_preconditions_wrap_at_boolean_operators() {
    let source = r#"control gather(x: u32) where x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x exits ok { exit ok }

//! check
//! run gather(3) => done ok
"#;
    check_signature_layout(
        source,
        "\n        ∧ x = x",
        1,
        &source.replace("where x == x", "where )"),
        "G8",
    );
    let inferred = source.replace("exits ok { exit", "exits auto { exit");
    check_signature_layout(
        &inferred,
        "\n        ∧ x = x",
        1,
        &inferred.replace("where x == x", "where )"),
        "G8",
    );
}

#[test]
fn rs14_function_preconditions_wrap_with_the_result_type() {
    let source = r#"function identity(x: u32) where x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x && x == x : u32 := x
control gather(x: u32) exits ok {v: u32} { exit ok {identity(x)} }

//! check
//! run gather(3) => done ok {3}
"#;
    check_signature_layout(
        source,
        "\n        ∧ x = x",
        1,
        &source.replace("where x == x", "where )"),
        "G8",
    );
    let printed = surface::format(source).unwrap();
    assert!(printed.contains(": u32 :=\n    x\n"));
}

#[test]
fn rs14_outcome_conditions_wrap_with_and_without_fields() {
    let source = r#"control gather(x: u32) exits ok {v: u32} when v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x && v == x
│ ■ ok {x}
╵

//! check
//! run gather(3) => done ok {3}
"#;
    check_signature_layout(
        source,
        "\n          = x ∧ v = x",
        1,
        &source.replace("when v == x", "when )"),
        "G8",
    );
    let fieldless = source
        .replace("ok {v: u32} when", "ok when")
        .replace("v == x", "x == x")
        .replace("■ ok {x}", "■ ok")
        .replace("done ok {3}", "done ok");
    check_signature_layout(
        &fieldless,
        "\n        = x ∧ x = x",
        1,
        &fieldless.replace("when x == x", "when )"),
        "G8",
    );
}

#[test]
fn rs14_inferred_contract_keeps_written_clause_breaks() {
    let source = r#"control gather(x: u32)
    where x == x
    exits auto
    uses net.read
│ ■ ok
╵

//! check
//! run gather(3) => done ok
"#;
    check_signature_layout(
        source,
        "control gather(x: u32)\n    ⊢ x = x\n    ■ auto\n    uses net.read",
        1,
        &source.replace("where x == x", "where )"),
        "G8",
    );
}

#[test]
fn rs14_signature_width_boundary_in_top_level_and_nested_declarations() {
    for kind in ["explicit", "auto", "trait", "boundary"] {
        for width in [99, 100, 101] {
            let rail = if kind == "trait" { "│ " } else { "" };
            let (keyword, stem, last) = if kind == "boundary" {
                ("retains", "retained_", "right")
            } else {
                ("uses", "io.read_", "net.read")
            };
            let fixed = format!("{rail}    {keyword} {stem}, {last}")
                .chars()
                .count();
            let first = format!("{stem}{}", "x".repeat(width - fixed));
            let clause = format!("{keyword} {first}, {last}");
            let entry = match kind {
                "boundary" => format!(
                    "boundary protect({first}: u32, {last}: u32)\n    {clause}\n│ terminate\n╵\ncontingency(m: string)\n│ terminate\n╵\n\ncontrol gather() ■ ok\n│ supervise protect(1, 2)\n│ ■ ok\n╵\n"
                ),
                "trait" => format!(
                    "trait probe\n│ control read(rule: &self) ■ ok {clause}\n╵\n\nstruct gauge {{}}\n\nimplement probe for gauge\n│ control read(rule: &self) ■ ok {clause}\n│ │ ■ ok\n│ ╵\n╵\n\ncontrol invoke<kind: probe>(g: &kind) ■ ok\n│ g.read()\n│ ■ ok\n╵\n\ncontrol gather() ■ ok\n│ g := gauge {{}}\n│ forward invoke(g)\n╵\n"
                ),
                _ => {
                    let contract = if kind == "auto" { "auto" } else { "ok" };
                    format!("control gather() ■ {contract} {clause}\n│ ■ ok\n╵\n")
                }
            };
            let src = format!("{entry}\n//! check\n//! run gather() => done ok\n");
            let separator = if width > 100 {
                format!("\n{rail}        ")
            } else {
                " ".into()
            };
            let expected = format!("{rail}    {keyword} {first},{separator}{last}");
            let invalid = src.replace(&format!("{keyword} {first}"), &format!("{keyword} ."));
            let clause = if kind == "boundary" { "G12" } else { "G8" };
            check_signature_layout(&src, &expected, 1, &invalid, clause);
            let printed = surface::format(&src).unwrap();
            assert_eq!(
                printed.matches(&expected).count(),
                if kind == "trait" { 2 } else { 1 }
            );
            let expanded = |text| {
                let closed = surface::elaborate_with_warnings(text)
                    .unwrap()
                    .closed_program()
                    .unwrap();
                villanelle_v2::expand::expand(&closed).unwrap().print()
            };
            assert_eq!(expanded(&src), expanded(&printed));
        }
    }
}

const FAULT_BOUNDARY: &str = r#"boundary watch()
│ fault "caught"
╵
contingency(m: string)
│ emit(m)
│ terminate
╵

control gather() ■ ok uses console.write
│ supervise watch()
│ ■ ok
╵

//! check
//! run gather() => done ok trace [emit("caught") -> done]
"#;

#[test]
fn y12_reader_accepts_a_continued_message_parameter() {
    let split = FAULT_BOUNDARY.replace("contingency(m: string)", "contingency(\n    m: string\n)");
    assert_eq!(
        surface::elaborate(&split).unwrap().print(),
        surface::elaborate(FAULT_BOUNDARY).unwrap().print()
    );
    let report = script::check_surface(&split);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let error = surface::format(&split.replace("    m:", "  m:")).unwrap_err();
    assert_eq!((error.line, error.clause), (5, "Y1"));
    assert_eq!(
        surface::format(&split.replace("    m: string", "    m: string, n: string"))
            .unwrap_err()
            .clause,
        "G12"
    );
}

#[test]
fn y12_formatter_wraps_an_overwide_contingency() {
    let name = format!("message_{}", "x".repeat(76));
    let src = FAULT_BOUNDARY
        .replace("m:", &format!("{name}:"))
        .replace("emit(m)", &format!("emit({name})"));
    let expected = format!("contingency(\n    {name}: string\n)");
    check_signature_layout(&src, &expected, 1, &src.replace(": string)", ": )"), "G12");
}

#[test]
fn y12_formatter_keeps_a_written_message_break() {
    let expected = "contingency(\n    m: string\n)";
    for head in [
        expected,
        "contingency(\n    m: string)",
        "contingency(m: string\n)",
    ] {
        let source = FAULT_BOUNDARY.replace("contingency(m: string)", head);
        check_signature_layout(
            &source,
            expected,
            1,
            &source.replace("m: string", "m:"),
            "G12",
        );
    }
}

fn braced_fault_boundary(handler: &str, body: &str, separate: bool) -> String {
    let join = if separate { "\n" } else { " " };
    let tail = FAULT_BOUNDARY.split_once("\n\n").unwrap().1;
    format!(
        "boundary watch() {{\n    fault \"caught\"\n}}{join}{handler} {{\n{body}\n    terminate\n}}\n\n{tail}"
    )
}

#[test]
fn y12_a_separate_braced_handler_reads_its_continued_head() {
    let src = braced_fault_boundary("contingency(\n    m: string\n)", "  emit(m)", true);
    check_signature_layout(
        &src,
        "contingency(\n    m: string\n)\n│ emit(m)",
        1,
        &src.replace("    m:", "  m:"),
        "Y1",
    );
    assert_eq!(
        surface::format(&src.replace("    m: string", "    m: string, extra: string"))
            .unwrap_err()
            .clause,
        "G12"
    );
}

#[test]
fn y12_a_separate_braced_handler_keeps_its_own_argument_break() {
    let src = braced_fault_boundary(
        "contingency(m: string)",
        "    first := 1; emit(\n        m) // message",
        true,
    );
    check_signature_layout(
        &src,
        "│ first := 1\n│ emit(\n│     m) ┄ message",
        1,
        &src.replace("emit(", "emit(,"),
        "G8",
    );
}

#[test]
fn y12_an_attached_braced_handler_continues_after_the_work_body() {
    let head = "contingency(\n    m: string\n)";
    let src = braced_fault_boundary(head, "    emit(\n        m)", false);
    check_signature_layout(
        &src,
        "╵\ncontingency(\n    m: string\n)\n│ emit(\n│     m)",
        1,
        &src.replace("    m:", "  m:"),
        "Y1",
    );
    let separate = braced_fault_boundary(head, "    emit(\n        m)", true);
    assert_eq!(
        surface::format(&src).unwrap(),
        surface::format(&separate).unwrap()
    );
    let inline = src
        .replace(
            "boundary watch() {\n    fault \"caught\"\n}",
            "boundary watch() { fault \"attrapé\" }",
        )
        .replace("emit(\"caught\")", "emit(\"attrapé\")");
    check_signature_layout(
        &inline,
        "╵\ncontingency(\n    m: string\n)",
        1,
        &inline.replace("    m:", "  m:"),
        "Y1",
    );
}

#[test]
fn y12_trailing_comment_follows_an_overwide_handler_header() {
    let name = "message_".to_owned() + &"x".repeat(76);
    let src = FAULT_BOUNDARY
        .replace("m:", &format!("{name}:"))
        .replace("emit(m)", &format!("emit({name})"))
        .replace(": string)", ": string) // receives the fault");
    let expected = format!("contingency(\n    {name}: string\n) ┄ receives the fault\n│ emit");
    check_signature_layout(&src, &expected, 1, &src.replace(": string)", ": )"), "G12");
    let annotated = FAULT_BOUNDARY.replace(
        "contingency(m: string)",
        "contingency( // header\n    m: string // parameter\n) // close",
    );
    check_signature_layout(
        &annotated,
        "contingency( ┄ header\n    m: string ┄ parameter\n) ┄ close",
        1,
        &annotated.replace("m: string", "m:"),
        "G12",
    );
}

#[test]
fn y12_the_fault_message_type_is_string_in_each_surface_form() {
    let legal = [
        FAULT_BOUNDARY.to_owned(),
        braced_fault_boundary("contingency(m: string)", "    emit(m)", true),
        braced_fault_boundary("contingency(m: string)", "    emit(m)", false),
    ];
    for source in legal {
        let report = script::check_surface(&source);
        assert_eq!(report.runs, 1);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        for ty in ["u32", "bool", "&string"] {
            let invalid = source.replace("m: string", &format!("m: {ty}"));
            let error = surface::elaborate(&invalid).unwrap_err();
            assert_eq!(error.clause, "G12");
            assert!(error.message.contains("must have type `string`"));
            assert!(error.message.contains(&format!("found `{ty}`")));
            assert_eq!(surface::format(&invalid).unwrap_err().clause, "G12");
        }
    }
}

#[test]
fn y12_a_boundary_keeps_the_parameter_break_with_an_inline_close() {
    let src = FAULT_BOUNDARY
        .replacen(
            "boundary watch()\n",
            "boundary watch(\n    first: u32, second: u32)\n",
            1,
        )
        .replacen("supervise watch()", "supervise watch(1, 2)", 1);
    let expected = "boundary watch(\n    first: u32, second: u32\n)";
    check_signature_layout(
        &src,
        expected,
        1,
        &src.replace("second: u32", "second:"),
        "G12",
    );
    let between = src.replace(
        "watch(\n    first: u32, second:",
        "watch(first: u32,\n    second:",
    );
    check_signature_layout(
        &between,
        "boundary watch(\n    first: u32,\n    second: u32\n)",
        1,
        &between.replace("second: u32", "second:"),
        "G12",
    );
}

#[test]
fn y12_handler_width_boundaries_in_rails_and_plain_forms() {
    let tail = "control gather(fail_now: bool) ■ ok uses console.write\n│ supervise watch(fail_now)\n│ ■ ok\n╵\n\n//! check\n//! run gather(false) => done ok trace []\n//! run gather(true) => done ok trace [emit(\"caught\") -> done]\n";
    for width in [99, 100, 101] {
        let name = "m".repeat(width - "contingency(: string)".len());
        let one = format!("contingency({name}: string)");
        let split = format!("contingency(\n    {name}: string\n)");
        for written_break in [false, true] {
            let head = if written_break { &split } else { &one };
            let canonical = if written_break || width > 100 {
                &split
            } else {
                &one
            };
            let expected = format!("\n{canonical}\n│ emit");
            for form in ["rail", "separate", "attached"] {
                let work = "boundary watch(fail_now: bool)";
                let boundary = if form == "rail" {
                    format!(
                        "{work}\n│ ? fail_now → fault \"caught\"\n│ terminate\n╵\n{head}\n│ emit({name})\n│ terminate\n╵"
                    )
                } else {
                    let join = if form == "separate" { "\n" } else { " " };
                    format!(
                        "{work} {{\n    if fail_now => {{ fault \"caught\" }}\n    terminate\n}}{join}{head} {{\n    emit({name})\n    terminate\n}}"
                    )
                };
                let source = format!("{boundary}\n\n{tail}");
                let invalid = source.replace(
                    &format!("{name}: string"),
                    &format!("{name}: string, extra: string"),
                );
                check_signature_layout(&source, &expected, 2, &invalid, "G12");
            }
        }
    }
}

// Run both acquisition paths and check the host's release event after a fault.
fn resource_example(name: &str) -> String {
    include_str!("slice2_surface/boundaries_and_faults.rails")
        .replace("open_conn", "acquire")
        .replace("close_conn", "close")
        .replace("conn", name)
}

#[test]
fn decl_an_overwide_resource_wraps_its_release_clause() {
    let name = "r".repeat(80);
    let source = resource_example(&name);
    let expected = format!("extern resource {name}\n    on fault release");
    check_plain_layout(
        &source,
        &expected,
        3,
        &source.replace("on fault release", "on fault forget"),
        "G8",
    );
    assert_eq!(
        format!("extern resource {name} on fault release").len(),
        113
    );
}

#[test]
fn decl_a_long_resource_name_begins_a_continuation() {
    let name = "r".repeat(90);
    let source = resource_example(&name);
    let expected = format!("extern resource\n    {name}\n    on fault release");
    check_plain_layout(
        &source,
        &expected,
        3,
        &source.replace("on fault release", "on fault forget"),
        "G8",
    );
    let plain = format!(
        "extern resource {name}\n\ncontrol ok() ■ done\n│ ■ done\n╵\n\n//! check\n//! run ok() => done done\n"
    );
    check_signature_layout(
        &plain,
        &format!("extern resource\n    {name}"),
        1,
        &plain.replace(&name, "123"),
        "G8",
    );
}

#[test]
fn decl_resource_names_and_cleanup_words_keep_authored_breaks() {
    let original = resource_example("conn");
    let expected = "extern resource\n    conn ┄ handle\n    on ┄ cleanup\n    fault\n    release";
    let source = original.replace(
        "extern resource conn on fault release",
        "extern resource\n    conn // handle\n    on // cleanup\n    fault\n    release",
    );
    check_plain_layout(
        &source,
        expected,
        3,
        &source.replace("    release", "    forget"),
        "G8",
    );
    let clause = original.replace(
        "conn on fault release",
        "conn // handle\n    on fault release",
    );
    check_plain_layout(
        &clause,
        "conn ┄ handle\n    on fault release",
        3,
        &clause.replace("on fault release", "on fault forget"),
        "G8",
    );
}

#[test]
fn decl_host_declarations_reject_file_visibility() {
    let legal = resource_example("conn");
    let report = script::check_surface(&legal);
    assert_eq!(report.runs, 3);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    for declaration in ["extern resource conn", "extern control acquire"] {
        let invalid = legal.replace(declaration, &format!("pub {declaration}"));
        let err = surface::elaborate(&invalid).unwrap_err();
        assert_eq!(err.clause, "U23");
        assert!(err.message.contains("cannot be `pub`"));
        assert_eq!(surface::format(&invalid).unwrap_err().clause, "U23");
    }
}

#[test]
fn decl_trait_names_wrap_at_the_file_width() {
    let original = include_str!("generics/traits.rails");
    let name = "t".repeat(95);
    for keyword in ["trait", "pub trait"] {
        let src = original
            .replace("trait measure\n", &format!("{keyword} measure\n"))
            .replace("measure", &name);
        let expected = format!("{keyword}\n    {name}\n│ type item");
        check_plain_layout(
            &src,
            &expected,
            10,
            &src.replace(
                &format!("{keyword} {name}"),
                &format!("{keyword} {name} extra"),
            ),
            "G11",
        );
    }
    let split = original.replace("trait measure\n", "trait\n    measure\n");
    check_plain_layout(
        &split,
        "trait\n    measure\n",
        10,
        &split.replace("    measure\n", "  measure\n"),
        "Y1",
    );
}

#[test]
fn decl_implementation_headers_wrap_the_trait_and_target() {
    let fixture = include_str!("generics/traits.rails");
    let trait_name = "t".repeat(54);
    let target = "v".repeat(52);
    let source = fixture
        .replace("measure", &trait_name)
        .replace("up_to", &target);
    let expected = format!("implement {trait_name}\n    for {target}");
    check_plain_layout(
        &source,
        &expected,
        10,
        &source.replace(&format!("for {target}"), "for )"),
        "G11",
    );
    let long_target = "v".repeat(94);
    let source = fixture.replace("up_to", &long_target);
    check_plain_layout(
        &source,
        &format!("implement measure for\n    {long_target}"),
        10,
        &source.replace(&format!("for {long_target}"), "for )"),
        "G11",
    );
    let split = fixture.replace(
        "implement measure for up_to",
        "implement\n    measure // selected trait\n    for\n    up_to",
    );
    check_plain_layout(
        &split,
        "implement\n    measure ┄ selected trait\n    for\n    up_to",
        10,
        &split.replace("    up_to\n", "  up_to\n"),
        "Y1",
    );
}

#[test]
fn decl_associated_types_wrap_inside_implementation_rails() {
    let name = "a".repeat(90);
    let src = include_str!("generics/traits.rails").replace("item", &name);
    let expected = format!("│ type {name} :=\n│     u8");
    check_plain_layout(
        &src,
        &expected,
        10,
        &src.replace(&format!("type {name} := u8"), &format!("type {name} := )")),
        "G11",
    );
    let split = include_str!("generics/traits.rails").replace(
        "│ type item := u8",
        "│ type item := // selected type\n│     u8",
    );
    check_plain_layout(
        &split,
        "│ type item := ┄ selected type\n│     u8",
        10,
        &split.replace("│     u8", "│     )"),
        "G11",
    );
    let printed = surface::format(&src).unwrap();
    assert!(printed.contains(&format!("│ type {name} :=\n│     string")));
    for line in printed.lines().filter(|line| line.starts_with("│ type ")) {
        assert!(line.chars().count() <= 100, "{line}");
    }
}

#[test]
fn generic_layout_struct_header() {
    let name = "t".repeat(90);
    let source = include_str!("generics/pairs.rails").replace(
        "pair<item> {left: item, right: item}",
        &format!("pair<{name}> {{left: {name}, right: {name}}}"),
    );
    let expected = format!("struct pair<\n    {name}> {{");
    check_plain_layout(
        &source,
        &expected,
        4,
        &source.replace(&format!("pair<{name}>"), "pair<u8>"),
        "U24",
    );
    assert_eq!(format!("struct pair<{name}> {{").len(), 105);
}

#[test]
fn generic_layout_written_parameter_breaks() {
    let base = include_str!("generics/pairs.rails");
    let source = base.replace(
        "struct pair<item>",
        "struct pair<\n    ┄ Element type.\n    item>",
    );
    check_plain_layout(
        &source,
        "struct pair<\n    ┄ Element type.\n    item>",
        4,
        &source.replace("    item>", "    item, item>"),
        "U24",
    );
    let second = "struct fields<a,\n    b> {first: a, second: b}";
    let source = format!("{second}\n{base}");
    check_plain_layout(
        &source,
        second,
        4,
        &source.replace("    b>", "    a>"),
        "U24",
    );
}

#[test]
fn generic_layout_variant_header() {
    let base = include_str!("generics/choices.rails")
        .replace("choice<", "optional_choice<")
        .replace("choice.", "optional_choice.");
    let name = "t".repeat(80);
    let prefix = format!("variant optional_choice<\n    {name}>");
    for (fields, suffix) in [("value", "\n├"), ("long_payload_field", ":\n    some")] {
        let source = base.replace(
            "optional_choice<item>: some {value: item}",
            &format!("optional_choice<{name}>: some {{{fields}: {name}}}"),
        );
        let expected = format!("{prefix}{suffix}");
        check_plain_layout(
            &source,
            &expected,
            3,
            &source.replace(&format!("optional_choice<{name}>"), "optional_choice<u8>"),
            "U24",
        );
    }
}

#[test]
fn generic_layout_function_header() {
    let base = include_str!("generics/pairs.rails");
    let name = "t".repeat(83);
    let source = base.replace(
        "length_of<item>(values: &[item])",
        &format!("length_of<{name}>(values: &[{name}])"),
    );
    check_plain_layout(
        &source,
        &format!("function length_of<\n    {name}>(\n"),
        4,
        &source.replace(&format!("length_of<{name}>"), "length_of<u8>"),
        "U24",
    );
    let authored = base.replace("length_of<item>", "length_of<\n    item>");
    check_plain_layout(
        &authored,
        "function length_of<\n    item>(values: &[item]): usize := len(values)",
        4,
        &authored.replace("    item>", "    u8>"),
        "U24",
    );
}

#[test]
fn generic_layout_control_header() {
    let name = "t".repeat(88);
    for contract in ["■ done {n: usize}", "■ auto"] {
        let source = format!(
            "control length<{name}>(values: &[{name}]) {contract}\n│ ■ done {{len(values)}}\n╵\ncontrol main(x: [u8]) ■ done {{n: usize}}\n│ forward length(&x)\n╵\n//! run main([1, 2]) => done done {{2}}\n"
        );
        check_plain_layout(
            &source,
            &format!("control length<\n    {name}>(\n"),
            1,
            &source.replace(&format!("length<{name}>"), "length<u8>"),
            "U24",
        );
    }
}

#[test]
fn generic_layout_long_trait_bound() {
    let bound = "measure_".repeat(9);
    let name = "first_receiver_type_parameter";
    let source = include_str!("generics/traits.rails")
        .replace("measure", &bound)
        .replace("excesses<one:", &format!("excesses<{name}:"))
        .replace("&one.item", &format!("&{name}.item"))
        .replace("&one,", &format!("&{name},"));
    check_plain_layout(
        &source,
        &format!("excesses<{name}:\n    {bound},"),
        10,
        &source.replace(&format!("{name}: {bound},"), &format!("{name}: ,")),
        "U24",
    );
}

#[test]
fn generic_layout_written_trait_bounds() {
    let source = include_str!("generics/traits.rails").replace(
        "excesses<one: measure, two: measure>",
        "excesses<one:\n    measure, two:\n    ┄ Second dispatch.\n    measure>",
    );
    check_plain_layout(
        &source,
        "excesses<one:\n    measure, two:\n    ┄ Second dispatch.\n    measure>",
        10,
        &source.replace("    measure, two:", "    , two:"),
        "U24",
    );
}

#[test]
fn generic_layout_written_generic_delimiters() {
    let base = include_str!("generics/pairs.rails");
    let source = base.replace(
        "struct pair<item>",
        "struct pair<item\n    ┄ End of parameters.\n    >",
    );
    check_plain_layout(
        &source,
        "struct pair<item\n    ┄ End of parameters.\n    > {left: item",
        4,
        &source.replace("    > {left", "    ,> {left"),
        "U24",
    );
    let decl = "struct fields<a\n    , b> {first: a, second: b}";
    let source = format!("{decl}\n{base}");
    check_plain_layout(&source, decl, 4, &source.replace(", b>", ", u8>"), "U24");
}

#[test]
fn generic_layout_written_open_angle() {
    let source = include_str!("generics/pairs.rails")
        .replace(
            "struct pair<item>",
            "struct pair\n    ┄ Element type.\n    <item>",
        )
        .replace("function length_of<item>", "function length_of\n    <item>");
    check_plain_layout(
        &source,
        "struct pair\n    ┄ Element type.\n    <item> {left: item",
        4,
        &source.replace("    <item>", "    <>"),
        "U24",
    );
    let printed = surface::format(&source).unwrap();
    assert!(
        printed.contains("function length_of\n    <item>(values: &[item]): usize := len(values)")
    );
    let name = "p".repeat(93);
    let source = include_str!("generics/pairs.rails").replace("pair", &name);
    check_plain_layout(
        &source,
        &format!("struct {name}\n    <item> {{left: item"),
        4,
        &source.replace(
            &format!("{name}<item> {{left:"),
            &format!("{name}<u8> {{left:"),
        ),
        "U24",
    );
}

#[test]
fn generic_layout_width_boundaries() {
    let pairs = include_str!("generics/pairs.rails");
    let choices = include_str!("generics/choices.rails");
    let paired = r#"┄ Both field types are inferred independently.
struct pair<left_type, right_type> {left: left_type, right: right_type}
control main(n: u8, text: string) ■ done {n: u8, text: string}
│ p: pair<u8, string> := pair {n, text}
│ pair {left, right} := p
│ ■ done {left, right}
╵
//! run main(7, "hello") => done done {7, "hello"}

"#;
    let auto = "┄ The generic control returns the sequence length.\ncontrol length<item>(values: &[item]) ■ auto\n│ ■ done {len(values)}\n╵\ncontrol main(x: [u8]) ■ done {n: usize}\n│ forward length(&x)\n╵\n//! run main([1, 2]) => done done {2}\n";
    let explicit = auto.replace("■ auto", "■ done {n: usize}");
    let explicit = explicit.as_str();
    for (fixture, head, suffix, original, template, runs) in [
        (
            pairs,
            "struct pair<",
            " {",
            "struct pair<item> {left: item, right: item}",
            "struct pair<$T> {left: $T, right: $T}",
            4,
        ),
        (
            choices,
            "variant choice<",
            "",
            "variant choice<item>: some {value: item} │ none",
            "variant choice<$T>: some {v: $T} │ none",
            3,
        ),
        (
            choices,
            "variant choice<",
            ":",
            "variant choice<item>: some {value: item} │ none",
            "variant choice<$T>: some {long_payload_field: $T} │ none",
            3,
        ),
        (
            pairs,
            "function length_of<",
            "(",
            "function length_of<item>(values: &[item])",
            "function length_of<$T>(values: &[$T])",
            4,
        ),
        (
            explicit,
            "control length<",
            "(",
            "control length<item>(values: &[item])",
            "control length<$T>(values: &[$T])",
            1,
        ),
        (
            auto,
            "control length<",
            "(",
            "control length<item>(values: &[item])",
            "control length<$T>(values: &[$T])",
            1,
        ),
        (
            paired,
            "struct pair<left_type, ",
            " {",
            "struct pair<left_type, right_type> {left: left_type, right: right_type}",
            "struct pair<left_type, $T> {left: left_type, right: $T}",
            1,
        ),
    ] {
        for width in [99, 100, 101] {
            let name = "t".repeat(width - head.len() - 1 - suffix.len());
            let flat = format!("{head}{name}>{suffix}");
            let split = format!("{}\n    {name}>{suffix}", head.trim_end());
            let source = fixture.replace(original, &template.replace("$T", &name));
            for written in [false, true] {
                let input = if written {
                    source.replacen(&flat, &split, 1)
                } else {
                    source.clone()
                };
                let expected = if written || width > 100 {
                    &split
                } else {
                    &flat
                };
                let invalid = input.replacen(&format!("{name}>"), "u8>", 1);
                check_plain_layout(&input, &format!("\n{expected}\n"), runs, &invalid, "U24");
            }
        }
    }
}

#[test]
fn field_layout_struct_fields_at_101_columns() {
    let base = include_str!("generics/pairs.rails");
    for (length, indent) in [(90, 8), (93, 4)] {
        let name = "t".repeat(length);
        let source = base.replace(
            "pair<item> {left: item, right: item}",
            &format!("pair<{name}> {{left: {name}, right: {name}}}"),
        );
        let pad = " ".repeat(indent);
        let expected = format!("    left:\n{pad}{name},\n    right:\n{pad}{name}\n}}");
        check_signature_layout(
            &source,
            &expected,
            4,
            &source.replace("left: ", "left "),
            "G4b",
        );
    }
}

#[test]
fn field_layout_control_payload_width() {
    let name = "v".repeat(88);
    let source = format!(
        "control sample() ■ ok {{{name}: u32, n: u8}}\n│ ■ ok {{7, 2}}\n╵\n//! run sample() => done ok {{7, 2}}\n"
    );
    check_signature_layout(
        &source,
        &format!("          {name}:\n              u32,\n          n: u8"),
        1,
        &source.replace(&format!("{name}:"), &name),
        "G8",
    );
    let source =
        include_str!("generics/traits.rails").replace("excess: u8", &format!("{name}: u8"));
    check_plain_layout(
        &source,
        &format!("│           {name}:\n│               u8"),
        10,
        &source.replace(&format!("{name}:"), &name),
        "G8",
    );
}

#[test]
fn field_layout_borrow_origins() {
    let a = "a".repeat(50);
    let b = "b".repeat(50);
    let base = include_str!("slice3_surface/borrows_and_variants.rails");
    let source = base
        .replace(
            "widest(a: &string, b: &string)",
            &format!("widest({a}: &string, {b}: &string)"),
        )
        .replace("out: &string ∈ a, b", &format!("out: &string ∈ {a}, {b}"))
        .replace(
            "len(a) ≥ len(b) → ■ ok {a}",
            &format!("len({a}) ≥ len({b}) → ■ ok {{{a}}}"),
        )
        .replacen("│ ■ ok {b}", &format!("│ ■ ok {{{b}}}"), 1);
    check_plain_layout(
        &source,
        &format!("out: &string\n              ∈ {a},\n              {b}"),
        6,
        &source.replace(&format!("∈ {a}, {b}"), "∈ }"),
        "G1",
    );
}

#[test]
fn field_layout_contingency_type() {
    let name = "m".repeat(90);
    let source = include_str!("slice2_surface/boundaries_and_faults.rails")
        .replace(
            "contingency(m: string)",
            &format!("contingency({name}: string)"),
        )
        .replace(
            "report_fault(tag, m)",
            &format!("report_fault(tag, {name})"),
        );
    check_plain_layout(
        &source,
        &format!("contingency(\n    {name}:\n        string\n)"),
        3,
        &source.replace(&format!("{name}: string"), &format!("{name}: u8")),
        "G12",
    );
}

#[test]
fn field_layout_written_function_parameters() {
    let source = "function choose(a: u8,\n    b: u8): u8 := b\ncontrol main() ■ ok {n: u8}\n│ ■ ok {choose(1, 2)}\n╵\n//! run main() => done ok {2}\n";
    check_signature_layout(
        source,
        "function choose(\n    a: u8,\n    b: u8\n): u8 :=",
        1,
        &source.replace("b: u8)", "b u8)"),
        "G8",
    );
}

#[test]
fn field_layout_written_control_parameters() {
    for contract in ["ok {n: u8}", "auto"] {
        let source = format!(
            "control choose(a: u8,\n    b: u8) ■ {contract}\n│ ■ ok {{b}}\n╵\n//! run choose(1, 2) => done ok {{2}}\n"
        );
        check_signature_layout(
            &source,
            "control choose(\n    a: u8,\n    b: u8\n)",
            1,
            &source.replace("b: u8)", "b u8)"),
            "G8",
        );
    }
}

#[test]
fn field_layout_written_parameter_types() {
    let base = include_str!("slice2_surface/boundaries_and_faults.rails");
    let source = base
        .replace(
            "worker(tag: string, fail_now: bool)",
            "worker(tag:\n        string, fail_now: bool)",
        )
        .replace("contingency(m: string)", "contingency(m:\n        string)")
        .replace(
            "run_worker(fail_now: bool)",
            "run_worker(fail_now:\n        bool)",
        );
    for expected in [
        "boundary worker(\n    tag:\n        string,",
        "contingency(\n    m:\n        string\n)",
        "control run_worker(\n    fail_now:\n        bool\n)",
    ] {
        check_plain_layout(
            &source,
            expected,
            3,
            &source.replace("        bool)", "        )"),
            "G8",
        );
    }
    let source = "function choose(value:\n        u8): u8 := value\ncontrol main() ■ ok {n: u8}\n│ ■ ok {choose(7)}\n╵\n//! run main() => done ok {7}\n";
    check_signature_layout(
        source,
        "function choose(\n    value:\n        u8\n)",
        1,
        &source.replace("        u8)", "        )"),
        "G8",
    );
}

#[test]
fn field_layout_parameter_comments() {
    let source = "function choose(a: u8, ┄ First value.\n    ┄ Second value.\n    b:\n        ┄ Result type.\n        u8): u8 := b\ncontrol main() ■ ok {n: u8}\n│ ■ ok {choose(1, 2)}\n╵\n//! run main() => done ok {2}\n";
    check_signature_layout(
        source,
        "a: u8, ┄ First value.\n    ┄ Second value.\n    b:\n        ┄ Result type.\n        u8",
        1,
        &source.replace("        u8):", "        ):"),
        "G8",
    );
    let source = source
        .replace("function choose(", "control choose(")
        .replace("u8): u8 := b", "u8) ■ ok {n: u8}\n│ ■ ok {b}\n╵")
        .replace("│ ■ ok {choose(1, 2)}", "│ forward choose(1, 2)");
    check_signature_layout(
        &source,
        "a: u8, ┄ First value.\n    ┄ Second value.\n    b:\n        ┄ Result type.\n        u8",
        1,
        &source.replace("        u8)", "        )"),
        "G8",
    );
    let source = include_str!("generics/traits.rails").replace("control size(rule: &self, value: &item)",
        "control size(rule: &self,\n│     ┄ The measured value.\n│     value:\n│         ┄ Associated type.\n│         &item)");
    check_plain_layout(
        &source,
        "│     rule: &self,\n│     ┄ The measured value.\n│     value:\n│         ┄ Associated type.\n│         &item\n│ )",
        10,
        &source.replace("│         &item)", "│         )"),
        "G8",
    );
}

#[test]
fn field_layout_written_struct_fields() {
    let source = "struct point {\n    ┄ Horizontal.\n    a: u8, ┄ First coordinate.\n    b:\n        ┄ Vertical.\n        u8\n    ┄ End of coordinates.\n}\ncontrol main() ■ ok {n: u8}\n│ p := point {1, 2}\n│ ■ ok {p.b}\n╵\n//! run main() => done ok {2}\n";
    check_signature_layout(
        source,
        source.split("control main").next().unwrap(),
        1,
        &source.replace("        u8\n", "        ,\n"),
        "G4b",
    );
    let short = source.replace("struct point {", "copy struct point {");
    check_signature_layout(
        &short,
        "copy struct point {\n    ┄ Horizontal.\n    a: u8,",
        1,
        &short.replace("a: u8,", "a u8,"),
        "G4b",
    );
}

fn field_width_cases(mut visit: impl FnMut(&str, &str, bool, usize, &str, &str)) {
    let base = include_str!("slice2_surface/boundaries_and_faults.rails");
    let boundary = base
        .replace("worker(tag: string,", "worker($FIELD: string,")
        .replace("retains tag", "retains $FIELD")
        .replace("report_fault(tag, m)", "report_fault($FIELD, m)");
    let contingency = base
        .replace("contingency(m: string)", "contingency($FIELD: string)")
        .replace("report_fault(tag, m)", "report_fault(tag, $FIELD)");
    let traits = include_str!("generics/traits.rails").replace("excess: u8", "$FIELD: u8");
    for (pad, ty, keeps_written, runs, template, clause) in [
        (
            "    ",
            "u8,",
            true,
            1,
            "struct pair {$FIELD: u8, other: u8}\ncontrol main() ■ ok {n: u8}\n│ p := pair {1, 2}\n│ ■ ok {p.other}\n╵\n//! run main() => done ok {2}\n",
            "G4b",
        ),
        (
            "        ",
            "u8,",
            false,
            1,
            "variant packet: empty │ reading {$FIELD: u8, other: u8}\ncontrol main() ■ ok {v: packet}\n│ ■ ok {packet.reading {1, 2}}\n╵\n//! run main() => done ok {packet.reading {1, 2}}\n",
            "G4b",
        ),
        (
            "        ",
            "u8,",
            false,
            1,
            "outcome readings: measured {$FIELD: u8, other: u8} ↦ 7 │ quiet ↦ 0\ncontrol main() ■ readings\n│ ■ measured {1, 2}\n╵\n//! run main() => done measured {1, 2}\n",
            "G2",
        ),
        (
            "    ",
            "u8,",
            true,
            1,
            "function select($FIELD: u8, other: u8): u8 := other\ncontrol main() ■ ok {n: u8}\n│ ■ ok {select(1, 2)}\n╵\n//! run main() => done ok {2}\n",
            "G8",
        ),
        (
            "    ",
            "u8,",
            true,
            1,
            "control select($FIELD: u8, other: u8) ■ ok {n: u8}\n│ ■ ok {other}\n╵\n//! run select(1, 2) => done ok {2}\n",
            "G8",
        ),
        (
            "          ",
            "u8,",
            false,
            1,
            "control main() ■ ok {$FIELD: u8, other: u8}\n│ ■ ok {1, 2}\n╵\n//! run main() => done ok {1, 2}\n",
            "G1",
        ),
        ("    ", "string,", true, 3, boundary.as_str(), "G12"),
        ("    ", "string", true, 3, contingency.as_str(), "G12"),
        ("│           ", "u8", false, 10, traits.as_str(), "G1"),
    ] {
        visit(pad, ty, keeps_written, runs, template, clause);
    }
}

#[test]
fn field_layout_width_boundaries() {
    field_width_cases(|pad, ty, keeps_written, runs, template, clause| {
        for width in [99, 100, 101] {
            let name = "v".repeat(width - pad.chars().count() - 2 - ty.len());
            let flat = format!("{pad}{name}: {ty}");
            let split = format!("{pad}{name}:\n{pad}    {ty}");
            let source = template.replace("$FIELD", &name);
            for &written in if keeps_written {
                &[false, true][..]
            } else {
                &[false][..]
            } {
                let input = if written {
                    source.replace(&format!("{name}: {ty}"), &format!("{name}:\n        {ty}"))
                } else {
                    source.clone()
                };
                let expected = if written || width > 100 {
                    &split
                } else {
                    &flat
                };
                let invalid = input.replacen(&format!("{name}:"), &format!("{name}: )"), 1);
                check_plain_layout(&input, &format!("\n{expected}\n"), runs, &invalid, clause);
            }
        }
    });
}

#[test]
fn alternative_layout_variant_field_type() {
    let base = include_str!("generics/choices.rails");
    let source = base.replace("some {value: item}", "some {value:\n        item}");
    check_plain_layout(
        &source,
        "variant choice<item>:\n    some {\n        value:\n            item\n    }\n    │ none",
        3,
        &source.replace("        item}", "        }"),
        "G4b",
    );
}

#[test]
fn alternative_layout_constructor_comments() {
    let base = include_str!("generics/choices.rails");
    let source = base.replace(
        "some {value: item} │ none",
        "some {value: item} ┄ Carries the value.\n    ┄ No payload follows.\n    │ none",
    );
    check_plain_layout(
        &source,
        "    some {value: item} ┄ Carries the value.\n    ┄ No payload follows.\n    │ none",
        3,
        &source.replace("│ none\n\ncontrol pick", "│ 2\n\ncontrol pick"),
        "G4b",
    );
    let marked = base.replace(
        ": some {value: item} │ none",
        "\n├ some {value: item} ┄ Carries the value.\n┄ No payload follows.\n└ none",
    );
    check_plain_layout(
        &marked,
        "├ some {value: item} ┄ Carries the value.\n┄ No payload follows.\n└ none",
        3,
        &marked.replace("└ none\n\ncontrol pick", "├ none\n\ncontrol pick"),
        "Y7",
    );
}

#[test]
fn alternative_layout_outcome_field_type() {
    let source = "outcome readings: measured {value:\n        u8} ↦ 7 │ quiet ↦ 0\n\ncontrol sample() ■ readings\n│ ■ measured {7}\n╵\n\n//! run sample() => done measured {7}\n";
    check_plain_layout(
        source,
        "outcome readings:\n    measured {\n        value:\n            u8\n    } ↦ 7\n    │ quiet ↦ 0",
        1,
        &source.replace("u8}", "}"),
        "G2",
    );
}

#[test]
fn alternative_layout_outcome_status() {
    let base = "outcome readings: measured {value: u8} ↦ 7 │ quiet ↦ 0\n\ncontrol sample() ■ readings\n│ ■ measured {7}\n╵\n\n//! run sample() => done measured {7}\n";
    for (spelling, shown) in [
        (
            "┄ With status.\n        ↦ 7",
            "    measured {value: u8} ┄ With status.\n        ↦ 7",
        ),
        (
            "↦ ┄ Exit number.\n        7",
            "    measured {value: u8} ↦ ┄ Exit number.\n        7",
        ),
        (
            "\n        ↦\n        7",
            "    measured {value: u8}\n        ↦\n        7",
        ),
    ] {
        let source = base.replace("↦ 7", spelling);
        check_plain_layout(&source, shown, 1, &source.replace("7 │", "bad │"), "G4");
    }
}

#[test]
fn alternative_layout_contract_field_type() {
    let base = include_str!("slice1_surface/recursion.rails");
    let source = base.replace(
        "total {value: u32} ⇐",
        "total {value: ┄ Count.\n        u32} ⇐",
    );
    check_plain_layout(
        &source,
        "    ■ total {\n          value: ┄ Count.\n              u32\n      } ⇐ value = n",
        3,
        &source.replace("        u32} ⇐", "        } ⇐"),
        "G1",
    );
}

#[test]
fn alternative_layout_contract_postcondition() {
    let base = include_str!("slice1_surface/recursion.rails");
    for (spelling, shown) in [
        ("}\n    ⇐ value = n", "total {value: u32}\n    ⇐ value = n"),
        (
            "} ⇐ ┄ Count.\n    value = n",
            "total {value: u32} ⇐ ┄ Count.\n    value = n",
        ),
        (
            "}\n    ⇐\n    value = n",
            "total {value: u32}\n    ⇐\n    value = n",
        ),
    ] {
        let source = base.replace("} ⇐ value = n", spelling);
        check_plain_layout(
            &source,
            shown,
            3,
            &source.replace("value = n\n", ")\n"),
            "G8",
        );
    }
    let spend = include_str!("slice1_surface/spend.rails");
    let source = spend.replace("underflow ⇐ a < b", "underflow\n    ⇐ a < b");
    check_plain_layout(
        &source,
        "    ■ underflow\n    ⇐ a < b",
        4,
        &source.replace("⇐ a < b", "⇐ )"),
        "G8",
    );
}

#[test]
fn alternative_layout_result_origin_marker() {
    let base = include_str!("slice3_surface/borrows_and_variants.rails");
    let source = base.replace(
        "out: &string ∈ a, b",
        "out: &string ┄ Borrowed.\n        ∈ a, b",
    );
    check_plain_layout(
        &source,
        "          out: &string ┄ Borrowed.\n              ∈ a, b",
        6,
        &source.replace("∈ a, b}", "∈ }"),
        "G1",
    );
    let both = source.replace("out: &string ┄", "out:\n        &string ┄");
    check_plain_layout(
        &both,
        "          out:\n              &string ┄ Borrowed.\n              ∈ a, b",
        6,
        &both.replace("∈ a, b}", "∈ 7}"),
        "G1",
    );
}

#[test]
fn alternative_layout_result_origin_names() {
    let base = include_str!("slice3_surface/borrows_and_variants.rails");
    for (spelling, shown) in [
        (
            "∈ ┄ Candidates.\n        a, b",
            "out: &string ∈ ┄ Candidates.\n              a, b",
        ),
        (
            "∈ a, ┄ First.\n        b",
            "out: &string ∈ a, ┄ First.\n              b",
        ),
        (
            "\n        ∈\n        a,\n        b",
            "out: &string\n              ∈\n              a,\n              b",
        ),
    ] {
        let source = base.replace("∈ a, b}", &format!("{spelling}}}"));
        check_plain_layout(&source, shown, 6, &source.replace("b}", "9}"), "G1");
    }
}

#[test]
fn alternative_layout_payload_opening_brace() {
    let base = include_str!("generics/choices.rails");
    let source = base.replace(
        "some {value: item}",
        "some ┄ This constructor has fields.\n        {value: item}",
    );
    check_plain_layout(
        &source,
        "    some ┄ This constructor has fields.\n    {\n        value: item\n    }",
        3,
        &source.replace("{value: item}", "{value: }"),
        "G4b",
    );
    let outcome = "outcome readings: measured\n        {value: u8} ↦ 7 │ quiet\ncontrol sample() ■ readings\n│ ■ measured {7}\n╵\n//! run sample() => done measured {7}\n";
    check_plain_layout(
        outcome,
        "    measured\n    {\n        value: u8\n    } ↦ 7",
        1,
        &outcome.replace("{value: u8}", "{value: }"),
        "G2",
    );
    let result = base.replace(
        "picked {result: choice<u16>}",
        "picked\n        {result: choice<u16>}",
    );
    check_plain_layout(
        &result,
        "    ■ picked\n      {\n          result: choice<u16>\n      }",
        3,
        &result.replace("result: choice<u16>", "result: "),
        "G1",
    );
}

#[test]
fn alternative_layout_payload_width_boundary() {
    let traits = include_str!("generics/traits.rails").replace("excess: u8", "$FIELD: u8");
    let payload = "{$FIELD: u8, other: u8}";
    let variant = |arms: &str| {
        format!(
            "variant packet: {arms}\ncontrol main() ■ ok {{v: packet}}\n│ ■ ok {{packet.reading {{1, 2}}}}\n╵\n//! run main() => done ok {{packet.reading {{1, 2}}}}\n"
        )
    };
    let outcome = |arms: &str| {
        format!(
            "outcome choices: {arms}\ncontrol main() ■ choices\n│ ■ reading {{1, 2}}\n╵\n//! run main() => done reading {{1, 2}}\n"
        )
    };
    for (template, pad, ty, count, runs, clause) in [
        (
            variant(&format!("empty │ reading {payload}")),
            "        ",
            "u8,",
            1,
            1,
            "G4b",
        ),
        (
            variant(&format!("reading {payload} │ empty")),
            "        ",
            "u8,",
            1,
            1,
            "G4b",
        ),
        (
            outcome(&format!("reading {payload} ↦ 7 │ empty ↦ 0")),
            "        ",
            "u8,",
            1,
            1,
            "G2",
        ),
        (
            outcome(&format!("empty ↦ 0 │ reading {payload} ↦ 7")),
            "        ",
            "u8,",
            1,
            1,
            "G2",
        ),
        (
            format!(
                "control main() ■ ok {payload}\n│ ■ ok {{1, 2}}\n╵\n//! run main() => done ok {{1, 2}}\n"
            ),
            "          ",
            "u8,",
            1,
            1,
            "G1",
        ),
        (traits, "│           ", "u8", 3, 10, "G1"),
    ] {
        for width in [99, 100, 101] {
            let name = "v".repeat(width - pad.chars().count() - 2 - ty.len());
            for written in [false, true] {
                let mut source = String::new();
                for line in template.lines() {
                    let rail = if line.starts_with("│ ") { "│ " } else { "" };
                    let replacement = if written {
                        format!("{name}:\n{rail}        u8")
                    } else {
                        format!("{name}: u8")
                    };
                    source.push_str(&line.replace("$FIELD: u8", &replacement));
                    source.push('\n');
                }
                let field = if written || width > 100 {
                    format!("\n{pad}{name}:\n{pad}    {ty}\n")
                } else {
                    format!("\n{pad}{name}: {ty}\n")
                };
                let invalid = source.replacen(&format!("{name}:"), &format!("{name}: )"), 1);
                check_plain_layout(&source, &field, runs, &invalid, clause);
                assert_eq!(
                    surface::format(&source).unwrap().matches(&field).count(),
                    count
                );
            }
        }
    }
}

#[test]
fn punctuation_layout_alternative_field_colon() {
    let base = include_str!("generics/choices.rails");
    let source = base.replace("some {value: item}", "some {value ┄ Name.\n        : item}");
    check_plain_layout(
        &source,
        "        value ┄ Name.\n            : item",
        3,
        &source.replace(": item}", ": }"),
        "G4b",
    );
    let outcome = "outcome readings: measured {value\n        : ┄ Type next.\n        u8} ↦ 7 │ quiet\ncontrol sample() ■ readings\n│ ■ measured {7}\n╵\n//! run sample() => done measured {7}\n";
    check_plain_layout(
        outcome,
        "        value\n            : ┄ Type next.\n            u8",
        1,
        &outcome.replace("        u8}", "        }"),
        "G2",
    );
    let borrows = include_str!("slice3_surface/borrows_and_variants.rails").replace(
        "out: &string ∈ a, b",
        "out\n        : &string\n        ∈ a, b",
    );
    check_plain_layout(
        &borrows,
        "          out\n              : &string\n              ∈ a, b",
        6,
        &borrows.replace(": &string\n        ∈", ": )\n        ∈"),
        "G1",
    );
}

#[test]
fn punctuation_layout_struct_field_colon() {
    let base = include_str!("generics/pairs.rails");
    let source = base.replace(
        "left: item, right: item",
        "left ┄ First field.\n        : item, right\n        :\n        item",
    );
    check_plain_layout(
        &source,
        "    left ┄ First field.\n        : item,\n    right\n        :\n        item",
        4,
        &source.replace(": item, right", ": , right"),
        "G4b",
    );
}

#[test]
fn punctuation_layout_input_colon() {
    let base = include_str!("generics/pairs.rails");
    for (old, new, shown, clause) in [
        (
            "values: &[item]",
            "values ┄ Input.\n        : &[item]",
            "    values ┄ Input.\n        : &[item]",
            "G8",
        ),
        (
            "p: pair<item>",
            "p\n        : pair<item>",
            "    p\n        : pair<item>",
            "G8",
        ),
    ] {
        let source = base.replacen(old, new, 1);
        check_plain_layout(
            &source,
            shown,
            4,
            &source.replace(new, &new.replace("        :", "        : )")),
            clause,
        );
    }
    let base = include_str!("slice2_surface/boundaries_and_faults.rails");
    for (old, new, shown) in [
        (
            "worker(tag: string",
            "worker(tag\n        : string",
            "    tag\n        : string,",
        ),
        (
            "contingency(m: string)",
            "contingency(m\n        : ┄ Message type.\n        string)",
            "    m\n        : ┄ Message type.\n        string",
        ),
    ] {
        let source = base.replace(old, new);
        check_plain_layout(
            &source,
            shown,
            3,
            &source.replace("        :", "        : )"),
            "G12",
        );
    }
}

#[test]
fn punctuation_layout_bound_colon() {
    let base = include_str!("generics/traits.rails");
    let source = base.replace(
        "excesses<one: measure, two: measure>",
        "excesses<one ┄ First type.\n    : measure, two\n    : ┄ Second bound.\n    measure>",
    );
    check_plain_layout(
        &source,
        "excesses<one ┄ First type.\n    : measure, two\n    : ┄ Second bound.\n    measure>",
        10,
        &source.replace(": measure, two", ": , two"),
        "U24",
    );
}

#[test]
fn punctuation_layout_struct_brace() {
    let base = include_str!("generics/pairs.rails");
    let source = base.replace(
        "struct pair<item> {",
        "struct pair<item> ┄ Fields.\n        {",
    );
    check_plain_layout(
        &source,
        "struct pair<item> ┄ Fields.\n    {left: item, right: item}",
        4,
        &source.replace("{left: item", "{left: )"),
        "G4b",
    );
    let empty = include_str!("generics/traits.rails")
        .replace("struct by_length {}", "struct by_length\n    {}");
    check_plain_layout(
        &empty,
        "struct by_length\n    {}",
        10,
        &empty.replace("    {}", "    {bad: }"),
        "G4b",
    );
}

#[test]
fn punctuation_layout_parameter_open() {
    let base = include_str!("generics/pairs.rails");
    for (old, new, shown) in [
        (
            "function length_of<item>(",
            "function length_of<item> ┄ Inputs.\n    (",
            "function length_of<item> ┄ Inputs.\n    (values: &[item])",
        ),
        (
            "control swap<item>(",
            "control swap<item>\n    (",
            "control swap<item>\n    (p: pair<item>)",
        ),
    ] {
        let source = base.replace(old, new);
        check_plain_layout(
            &source,
            shown,
            4,
            &source.replace("\n    (", "\n    )"),
            "G8",
        );
    }
    let base = include_str!("slice2_surface/boundaries_and_faults.rails");
    for (old, new, shown) in [
        (
            "boundary worker(",
            "boundary worker\n    (",
            "boundary worker\n    (tag: string, fail_now: bool)",
        ),
        (
            "contingency(",
            "contingency ┄ Handler.\n    (",
            "contingency ┄ Handler.\n    (m: string)",
        ),
    ] {
        let source = base.replace(old, new);
        check_plain_layout(
            &source,
            shown,
            3,
            &source.replace("\n    (", "\n    )"),
            "G12",
        );
    }
    for separate in [false, true] {
        let source = braced_fault_boundary("contingency\n    (m: string)", "    emit(m)", separate);
        check_plain_layout(
            &source,
            "╵\ncontingency\n    (m: string)\n│ emit(m)",
            1,
            &source.replace("(m: string)", "(m: )"),
            "G12",
        );
    }
}

#[test]
fn punctuation_layout_declaration_colon() {
    let source = include_str!("generics/choices.rails").replace(
        "variant choice<item>:",
        "variant choice<item> ┄ Constructors.\n    :",
    );
    check_plain_layout(
        &source,
        "variant choice<item> ┄ Constructors.\n    : some {value: item} │ none",
        3,
        &source.replace(": some {value: item}", ": 7"),
        "G4b",
    );
    let outcome = "outcome readings ┄ Paths.\n    : ┄ Alternatives.\n    measured {value: u8} ↦ 7 │ quiet\ncontrol sample() ■ readings\n│ ■ measured {7}\n╵\n//! run sample() => done measured {7}\n";
    check_plain_layout(
        outcome,
        "outcome readings ┄ Paths.\n    : ┄ Alternatives.\n    measured {value: u8} ↦ 7",
        1,
        &outcome.replace("measured {value: u8}", "7"),
        "G2",
    );
}

#[test]
fn punctuation_layout_function_result() {
    let base = include_str!("generics/pairs.rails");
    for (spelling, shown) in [
        (
            ") ┄ Result follows.\n    : usize",
            "(values: &[item]) ┄ Result follows.\n    : usize := len(values)",
        ),
        (
            "): ┄ Result type.\n    usize",
            "(values: &[item]): ┄ Result type.\n    usize := len(values)",
        ),
        (
            ")\n    :\n    usize",
            "(values: &[item])\n    :\n    usize := len(values)",
        ),
    ] {
        let source = base.replace("): usize", spelling);
        check_plain_layout(
            &source,
            shown,
            4,
            &source.replace("usize := len", ") := len"),
            "G8",
        );
    }
}

#[test]
fn punctuation_layout_function_body() {
    let base = include_str!("generics/pairs.rails");
    for (spelling, shown) in [
        (
            "usize ┄ Definition.\n    := len(values)",
            ": usize ┄ Definition.\n    := len(values)",
        ),
        (
            "usize := ┄ Compute length.\n    len(values)",
            ": usize := ┄ Compute length.\n    len(values)",
        ),
        (
            "usize\n    := ┄ Body.\n    len(values)",
            ": usize\n    := ┄ Body.\n    len(values)",
        ),
    ] {
        let source = base.replace("usize := len(values)", spelling);
        check_plain_layout(&source, shown, 4, &source.replace("len(values)", ")"), "G8");
    }
}

#[test]
fn punctuation_layout_width_boundaries() {
    field_width_cases(|pad, ty, _, runs, template, clause| {
        for width in [99, 100, 101] {
            let name = "v".repeat(width - pad.chars().count() - 2 - ty.len());
            let flat = format!("\n{pad}{name}: {ty}\n");
            let automatic = format!("\n{pad}{name}:\n{pad}    {ty}\n");
            let continued = format!("\n{pad}{name}\n{pad}    : {ty}\n");
            for written in [false, true] {
                let mut source = String::new();
                for line in template.lines() {
                    let rail = if line.starts_with("│ ") { "│ " } else { "" };
                    let replacement = if written {
                        format!("{name}\n{rail}        :")
                    } else {
                        format!("{name}:")
                    };
                    source.push_str(
                        &line
                            .replace("$FIELD:", &replacement)
                            .replace("$FIELD", &name),
                    );
                    source.push('\n');
                }
                let expected = if written {
                    &continued
                } else if width > 100 {
                    &automatic
                } else {
                    &flat
                };
                let invalid = if written {
                    source.replacen("        : ", "        : ) ", 1)
                } else {
                    source.replacen(&format!("{name}:"), &format!("{name}: )"), 1)
                };
                check_plain_layout(&source, expected, runs, &invalid, clause);
                let occurrences = if pad.starts_with('│') { 3 } else { 1 };
                assert_eq!(
                    surface::format(&source).unwrap().matches(expected).count(),
                    occurrences
                );
            }
        }
    });
}

#[test]
fn head_layout_struct_name() {
    let base = include_str!("generics/pairs.rails");
    let source = base.replace("struct pair<item>", "struct ┄ Pair.\n        pair<item>");
    check_plain_layout(
        &source,
        "struct ┄ Pair.\n    pair<item> {left: item, right: item}",
        4,
        &source.replace("pair<item> {left:", "1 {left:"),
        "G4b",
    );
    let copy = "pub ┄ Visibility.\n    copy ┄ Storage.\n    struct\n    point {x: u8}\ncontrol main() ■ ok {v: point}\n│ ■ ok {point {3}}\n╵\n//! run main() => done ok {point {3}}\n";
    check_plain_layout(
        copy,
        "pub ┄ Visibility.\n    copy ┄ Storage.\n    struct\n    point {x: u8}",
        1,
        &copy.replace("point {x:", "1 {x:"),
        "G4b",
    );
}

#[test]
fn head_layout_variant_name() {
    let base = include_str!("generics/choices.rails");
    let source = base.replace(
        "variant choice<item>",
        "variant ┄ Constructors.\n    choice<item>",
    );
    check_plain_layout(
        &source,
        "variant ┄ Constructors.\n    choice<item>: some {value: item} │ none",
        3,
        &source.replace("choice<item>:", "1:"),
        "G4b",
    );
    let marked = "pub\n    copy\n    variant ┄ Values.\n    direction\n├ left\n└ right\ncontrol main() ■ ok {v: direction}\n│ ■ ok {direction.right}\n╵\n//! run main() => done ok {direction.right}\n";
    check_plain_layout(
        marked,
        "pub\n    copy\n    variant ┄ Values.\n    direction\n├ left\n└ right",
        1,
        &marked.replace("    direction\n├", "    1\n├"),
        "G4b",
    );
}

#[test]
fn head_layout_outcome_name() {
    let tail = "\ncontrol sample() ■ readings\n│ ■ measured {7}\n╵\n//! run sample() => done measured {7}\n";
    for arms in [
        ": measured {value: u8} ↦ 7 │ quiet ↦ 0",
        "\n├ measured {value: u8} ↦ 7\n└ quiet ↦ 0",
    ] {
        let header = "pub ┄ Exported.\n    outcome ┄ Readings.\n    readings";
        let source = format!("{header}{arms}{tail}");
        check_plain_layout(
            &source,
            &format!("{header}{arms}"),
            1,
            &source.replace("    readings", "    7"),
            "G2",
        );
    }
}

#[test]
fn head_layout_function_name() {
    let base = include_str!("generics/pairs.rails");
    let source = base.replace(
        "function length_of<item>(",
        "pub ┄ Exported.\n    function ┄ Counts elements.\n    length_of\n    <item>\n    (",
    );
    check_plain_layout(
        &source,
        "pub ┄ Exported.\n    function ┄ Counts elements.\n    length_of\n    <item>\n    (values: &[item]): usize := len(values)",
        4,
        &source.replace("    length_of\n", "    7\n"),
        "G8",
    );
}

#[test]
fn head_layout_control_name() {
    let base = include_str!("generics/traits.rails");
    let source = base.replace(
        "│ control check(rule: &self)",
        "│ control ┄ Method.\n│     check(rule: &self)",
    );
    check_plain_layout(
        &source,
        "│ control ┄ Method.\n│     check(rule: &self)",
        10,
        &source.replace("│     check(", "│     1("),
        "G8",
    );
    let tasks = include_str!("slice4_surface/tasks_and_cancel.rails").replace(
        "extern async control fetch(",
        "extern ┄ Host.\n    async ┄ Suspends.\n    control\n    fetch(",
    );
    check_plain_layout(
        &tasks,
        "extern ┄ Host.\n    async ┄ Suspends.\n    control\n    fetch(id: u32)",
        6,
        &tasks.replace("    fetch(id:", "    7(id:"),
        "G8",
    );
    let handler = include_str!("slice2_surface/boundaries_and_faults.rails").replace(
        "contingent control report_fault(",
        "contingent\n    control\n    report_fault(",
    );
    check_plain_layout(
        &handler,
        "contingent\n    control\n    report_fault(tag: &string, msg: &string)",
        3,
        &handler.replace("    report_fault(tag:", "    7(tag:"),
        "G8",
    );
}

#[test]
fn head_layout_boundary_name() {
    let base = include_str!("slice2_surface/boundaries_and_faults.rails");
    let source = base.replace("boundary worker(", "boundary ┄ Work.\n    worker\n    (");
    check_plain_layout(
        &source,
        "boundary ┄ Work.\n    worker\n    (tag: string, fail_now: bool) retains tag",
        3,
        &source.replace("    worker\n", "    7\n"),
        "G12",
    );
    for separate in [false, true] {
        let source = braced_fault_boundary("contingency(m: string)", "    emit(m)", separate)
            .replace("boundary watch()", "boundary\n    watch()");
        check_plain_layout(
            &source,
            "boundary\n    watch()\n│ fault",
            1,
            &source.replace("    watch()", "    7()"),
            "G12",
        );
    }
}

#[test]
fn head_layout_trait_visibility() {
    let base = include_str!("generics/traits.rails");
    for head in [
        "pub ┄ Public.\n    trait measure",
        "pub ┄ Public.\n    trait ┄ Interface.\n    measure",
    ] {
        let source = base.replace("trait measure", head);
        check_plain_layout(
            &source,
            head,
            10,
            &source.replacen("measure", "7", 1),
            "G11",
        );
    }
}

#[test]
fn head_layout_resource_keyword() {
    let base = include_str!("slice2_surface/boundaries_and_faults.rails");
    let header = "extern ┄ Host.\n    resource ┄ Connection.\n    conn\n    on fault release";
    let source = base.replace("extern resource conn on fault release", header);
    check_plain_layout(
        &source,
        header,
        3,
        &source.replace("    conn\n", "    1\n"),
        "G8",
    );
    assert_eq!(
        surface::format(&source.replace("extern ┄ Host.", "pub extern ┄ Host."))
            .unwrap_err()
            .clause,
        "U23"
    );
}

#[test]
fn head_layout_delimiter_width() {
    let name = "n".repeat(100 - "control ".len());
    let source = format!(
        "control {name}() ■ ok\n│ ■ ok\n╵\ncontrol main() ■ ok\n│ forward {name}()\n╵\n//! run main() => done ok\n"
    );
    check_plain_layout(
        &source,
        &format!("control {name}\n    () ■ ok"),
        1,
        &source.replace("() ■ ok", "() ■ 7"),
        "G1",
    );
    let name = "n".repeat(100 - "outcome ".len());
    for (spelling, shown) in [
        (
            format!("outcome {name}:\n    value ↦ 0"),
            format!("outcome {name}\n    :\n    value ↦ 0"),
        ),
        (
            format!("outcome {name}\n└ value ↦ 0"),
            format!("outcome {name}\n└ value ↦ 0"),
        ),
    ] {
        let source = format!(
            "{spelling}\ncontrol main() ■ {name}\n│ ■ value\n╵\n//! run main() => done value\n"
        );
        check_plain_layout(&source, &shown, 1, &source.replace("↦ 0", "↦ bad"), "G4");
    }
}

#[test]
fn head_layout_width_boundaries() {
    for (rail, keyword, occurrences, runs, clause, template) in [
("", "struct", 1, 1, "G4b", "struct $NAME {v: u8}\ncontrol main() ■ ok {v: u8}\n│ p := $NAME {7}\n│ ■ ok {p.v}\n╵\n//! run main() => done ok {7}\n".to_owned()),
("", "variant", 1, 3, "G4b", include_str!("generics/choices.rails").replace("choice", "$NAME")),
("", "outcome", 1, 1, "G2", "outcome $NAME\n├ measured {value: u8} ↦ 7\n└ quiet ↦ 0\ncontrol main() ■ $NAME\n│ ■ measured {7}\n╵\n//! run main() => done measured {7}\n".to_owned()),
("", "function", 1, 4, "G8", include_str!("generics/pairs.rails").replace("length_of", "$NAME")),
("", "control", 1, 1, "G8", "control $NAME() ■ ok {v: u8}\n│ ■ ok {7}\n╵\ncontrol main() ■ ok {v: u8}\n│ forward $NAME()\n╵\n//! run main() => done ok {7}\n".to_owned()),
("│ ", "control", 3, 10, "G8", include_str!("generics/traits.rails").replace("control size(", "control $NAME(").replace(".size(", ".$NAME(")),
("", "boundary", 1, 3, "G12", include_str!("slice2_surface/boundaries_and_faults.rails").replace("boundary worker(", "boundary $NAME(").replace("supervise worker(", "supervise $NAME(")),
("", "pub trait", 1, 10, "G11", include_str!("generics/traits.rails").replace("measure", "$NAME").replace("trait $NAME", "pub trait $NAME")),
("", "extern resource", 1, 3, "G8", include_str!("slice2_surface/boundaries_and_faults.rails").replace("resource conn ", "resource $NAME ").replace(": conn", ": $NAME").replace("conn#", "$NAME#").replace("conn.release", "$NAME.release"))
] {
        for width in [99, 100, 101] {
            let name = "n".repeat(width - rail.chars().count() - keyword.len() - 1);
            let flat = format!("{rail}{keyword} {name}");
            let indent = format!("\n{rail}    ");
            for written in [false, true] {
                let lead = if written { keyword.replace(' ', &indent) } else { keyword.to_owned() };
                let expected = if written || width > 100 { format!("{rail}{lead}{indent}{name}") } else { flat.clone() };
                let spelling = if written { expected.clone() } else { flat.clone() };
                let source = template.replace(&format!("{rail}{keyword} $NAME"), &spelling).replace("$NAME", &name);
                let invalid = source.replacen(&spelling, &spelling.replace(&name, "7"), 1);
                check_plain_layout(&source, &expected, runs, &invalid, clause);
                let printed = format!("\n{}", surface::format(&source).unwrap());
                let matches: Vec<_> = printed.match_indices(&format!("\n{expected}")).collect();
                assert_eq!(matches.len(), occurrences, "{printed}");
                for (offset, _) in matches {
                    for line in printed[offset + 1..].lines().take(expected.lines().count()) {
                        assert!(line.chars().count() <= 100, "{line}");
                    }
                }
            }
        }
    }
}

#[test]
fn contract_layout_control_predicate() {
    for contract in ["ok", "auto"] {
        let head = format!("control main() ⊢ ┄ Allowed.\n    true ■ {contract}");
        let source = format!("{head}\n│ ■ ok\n╵\n//! run main() => done ok\n");
        check_plain_layout(&source, &head, 1, &source.replace("true", ")"), "G8");
    }
}

#[test]
fn contract_layout_function_marker() {
    let head = "function identity(x: u8) ┄ Argument.\n    ⊢ true: u8 := x";
    let source = format!(
        "{head}\ncontrol main() ■ ok {{v: u8}}\n│ ■ ok {{identity(3)}}\n╵\n//! run main() => done ok {{3}}\n"
    );
    check_plain_layout(&source, head, 1, &source.replace("⊢ true", "⊢ )"), "G8");
}

#[test]
fn contract_layout_function_predicate() {
    for parameters in ["(x: u8)", "(\n    x: u8\n)"] {
        let head =
            format!("function identity{parameters} ⊢ ┄ Domain.\n    true\n    : u8\n    := x");
        let source = format!(
            "{head}\ncontrol main() ■ ok {{v: u8}}\n│ ■ ok {{identity(7)}}\n╵\n//! run main() => done ok {{7}}\n"
        );
        check_plain_layout(
            &source,
            &head,
            1,
            &source.replace("    true", "    )"),
            "G8",
        );
    }
}

#[test]
fn contract_layout_inferred_name() {
    let head = "control main() ■ ┄ Inferred.\n    auto";
    let source = format!("{head}\n│ ■ ok\n╵\n//! run main() => done ok\n");
    check_plain_layout(&source, head, 1, &source.replace("    auto", "    0"), "G1");
}

#[test]
fn contract_layout_explicit_name() {
    let head = "control main() ■ ┄ First.\n    ok {v: u8} │ ┄ Second.\n    absent";
    let source = format!("{head}\n│ ■ ok {{7}}\n╵\n//! run main() => done ok {{7}}\n");
    check_plain_layout(
        &source,
        head,
        1,
        &source.replace("    absent", "    0"),
        "G1",
    );
    let head = "control main() ■ ┄ Payload.\n    ok\n    {\n        v: u8\n    } ⇐ v = 7";
    let source = format!("{head}\n│ ■ ok {{7}}\n╵\n//! run main() => done ok {{7}}\n");
    check_plain_layout(&source, head, 1, &source.replace("    ok", "    0"), "G1");
}

#[test]
fn contract_layout_group_name() {
    let head = "control main() ■ ok │ … ┄ Group.\n    problems";
    let source = format!(
        "outcome problems: absent ↦ 0 │ broken ↦ 1\n{head}\n│ ■ absent\n╵\n//! run main() => done absent\n"
    );
    check_plain_layout(
        &source,
        head,
        1,
        &source.replace("    problems", "    0"),
        "G2",
    );
}

#[test]
fn contract_layout_outcome_width() {
    let name = "n".repeat(95);
    for payload in ["", " {v: u8}"] {
        let value = if payload.is_empty() { "" } else { " {7}" };
        let source = format!(
            "control main() ■ {name}{payload}\n│ ■ {name}{value}\n╵\n//! run main() => done {name}{value}\n"
        );
        let expected = format!("control main()\n    ■\n    {name}");
        check_plain_layout(&source, &expected, 1, &source.replacen(&name, "7", 1), "G1");
        let printed = surface::format(&source).unwrap();
        assert!(
            printed
                .lines()
                .take_while(|line| !line.starts_with('│'))
                .all(|line| line.chars().count() <= 100),
            "{printed}"
        );
    }
}

#[test]
fn contract_layout_predicate_width() {
    let name = "p".repeat(95);
    for exits in ["ok", "auto"] {
        let source = format!(
            "control main({name}: bool) ⊢ {name} ■ {exits}\n│ ■ ok\n╵\n//! run main(true) => done ok\n"
        );
        let expected = format!("\n    ⊢\n    {name}\n    ■ {exits}");
        check_plain_layout(
            &source,
            &expected,
            1,
            &source.replace(&format!("⊢ {name}"), "⊢ )"),
            "G8",
        );
    }
}

#[test]
fn contract_layout_group_width() {
    let name = "g".repeat(94);
    let source = format!(
        "outcome {name}: ok ↦ 0 │ absent ↦ 1\ncontrol main() ■ …{name}\n│ ■ ok\n╵\n//! run main() => done ok\n"
    );
    let expected = format!("control main()\n    ■ …\n    {name}");
    check_plain_layout(
        &source,
        &expected,
        1,
        &source.replace(&format!("…{name}"), "…7"),
        "G2",
    );
}

#[test]
fn contract_layout_width_boundaries() {
    for (rail, marker, joiner, occurrences, runs, clause, template) in [
        (
            "",
            "■",
            " ",
            1,
            1,
            "G1",
            "control main() @CLAUSE\n│ ■ @NAME\n╵\n//! run main() => done @NAME\n".to_owned(),
        ),
        (
            "│ ",
            "■",
            " ",
            3,
            10,
            "G1",
            include_str!("generics/traits.rails")
                .replace(
                    "control check(rule: &self) ■ ok",
                    "control check(rule: &self) @CLAUSE",
                )
                .replace("│ │ ■ ok\n", "│ │ ■ @NAME\n"),
        ),
        (
            "",
            "■ …",
            "",
            1,
            1,
            "G2",
            "outcome @NAME: ok ↦ 0\ncontrol main() @CLAUSE\n│ ■ ok\n╵\n//! run main() => done ok\n"
                .to_owned(),
        ),
        (
            "│ ",
            "■ …",
            "",
            3,
            10,
            "G2",
            include_str!("generics/traits.rails")
                .replace(
                    "control check(rule: &self) ■ ok",
                    "control check(rule: &self) @CLAUSE",
                )
                .replace("trait measure\n", "outcome @NAME: ok ↦ 0\ntrait measure\n"),
        ),
        (
            "",
            "⊢",
            " ",
            1,
            1,
            "G8",
            "control main(@NAME: bool) @CLAUSE ■ ok\n│ ■ ok\n╵\n//! run main(true) => done ok\n"
                .to_owned(),
        ),
        (
            "",
            "⊢",
            " ",
            1,
            1,
            "G8",
            "control main(@NAME: bool) @CLAUSE ■ auto\n│ ■ ok\n╵\n//! run main(true) => done ok\n"
                .to_owned(),
        ),
        (
            "│ ",
            "⊢",
            " ",
            3,
            10,
            "G8",
            include_str!("generics/traits.rails")
                .replace(
                    "control check(rule: &self) ■ ok",
                    "control check(rule: &self, @NAME: bool) @CLAUSE ■ ok",
                )
                .replace("rule.check()", "rule.check(true)"),
        ),
    ] {
        let indent = format!("{rail}    ");
        for width in [99, 100, 101] {
            let name =
                "n".repeat(width - indent.chars().count() - marker.chars().count() - joiner.len());
            let flat = format!("{marker}{joiner}{name}");
            for written in [false, true] {
                let comment = if written { " ┄ Contract." } else { "" };
                let expected = if written || width > 100 {
                    format!("{indent}{marker}{comment}\n{indent}{name}")
                } else {
                    format!("{indent}{flat}")
                };
                let spelling = if written {
                    format!("\n{expected}")
                } else {
                    format!(" {flat}")
                };
                let source = template
                    .replace(" @CLAUSE", &spelling)
                    .replace("@NAME", &name);
                let bad = if marker == "⊢" { ")" } else { "7" };
                let invalid = source.replacen(&spelling, &spelling.replace(&name, bad), 1);
                check_plain_layout(&source, &expected, runs, &invalid, clause);
                let printed = format!("\n{}", surface::format(&source).unwrap());
                let expected_start = format!("\n{expected}");
                let mut count = 0;
                for (offset, _) in printed.match_indices(&expected_start) {
                    count += 1;
                    for line in printed[offset + 1..].lines().take(expected.lines().count()) {
                        assert!(line.chars().count() <= 100, "{line}");
                    }
                }
                assert_eq!(count, occurrences, "{printed}");
            }
        }
    }
}

#[test]
fn qualified_layout_effects() {
    for contract in ["ok", "auto"] {
        let head = format!(
            "control main() ■ {contract} uses net. ┄ Network.\n        read, cache ┄ Storage.\n        .disk. ┄ Device.\n        write"
        );
        let source = format!("{head}\n│ ■ ok\n╵\n//! run main() => done ok\n");
        check_plain_layout(
            &source,
            &head,
            1,
            &source.replace("        read,", "        7,"),
            "G8",
        );
    }
}

/// RS14: a comment after an interior comma of `uses` stays after that comma
/// when the width moves `uses` to a continuation and the next effect begins
/// a written line. It went to the line of `■` before.
#[test]
fn qualified_layout_interior_effect_comma() {
    let member = "a".repeat(72);
    for contract in ["ok", "auto"] {
        let source = format!(
            "control main() ■ {contract} uses net.{member}, ┄ Keep.\n    cache.write\n│ ■ ok\n╵\n//! run main() => done ok\n"
        );
        check_plain_layout(
            &source,
            &format!(") ■ {contract}\n    uses net.{member}, ┄ Keep.\n        cache.write\n"),
            1,
            &source.replace("cache.write", "cache.7"),
            "G8",
        );
    }
}

#[test]
fn qualified_layout_clause_comments() {
    let parameter = "n".repeat(90);
    for contract in ["ok", "auto"] {
        let clauses = "    faults ┄ May fault.\n    uses ┄ Effects.\n        net.read";
        let source = format!(
            "control main({parameter}: u8) ■ {contract}\n{clauses}\n│ ■ ok\n╵\n//! run main(1) => done ok\n"
        );
        check_plain_layout(
            &source,
            clauses,
            1,
            &source.replace("net.read", "net.7"),
            "G8",
        );
    }
}

#[test]
fn wrap_comment_control_close() {
    let parameter = "n".repeat(90);
    for contract in ["ok", "auto"] {
        let source = format!(
            "control main({parameter}: u8) ■ {contract} ┄ Contract.\n    faults\n│ ■ ok\n╵\n//! run main(1) => done ok\n"
        );
        check_plain_layout(
            &source,
            &format!(") ■ {contract} ┄ Contract.\n    faults"),
            1,
            &source.replace(": u8)", ": )"),
            "G8",
        );
    }
}

#[test]
fn wrap_comment_contract_end() {
    let name = "a".repeat(85);
    let source =
        format!("control {name}() ■ auto ┄ Inferred.\n│ ■ ok\n╵\n//! run {name}() => done ok\n");
    check_plain_layout(
        &source,
        "    ■ auto ┄ Inferred.",
        1,
        &source.replace("■ auto", "■ 7"),
        "G1",
    );
    let field = "n".repeat(90);
    let source = format!(
        "control main() ■ ok {{{field}: u8}} ┄ Payload.\n    uses net.read\n│ ■ ok {{7}}\n╵\n//! run main() => done ok {{7}}\n"
    );
    check_plain_layout(
        &source,
        "} ┄ Payload.\n    uses net.read",
        1,
        &source.replace(": u8}", ": }"),
        "G1",
    );
}

#[test]
fn wrap_comment_signature_tail() {
    let host = "a".repeat(83);
    for contract in ["ok", "auto"] {
        let source = format!(
            "control main() ■ {contract} uses net.read, {host}.write ┄ Effect.\n│ ■ ok\n╵\n//! run main() => done ok\n"
        );
        check_plain_layout(
            &source,
            &format!("{host}.write ┄ Effect."),
            1,
            &source.replace(".write", ".7"),
            "G8",
        );
    }
}

#[test]
fn wrap_comment_function_signature() {
    let parameter = "n".repeat(90);
    for (tail, expected) in [
        (" ⊢ true ┄ Domain.\n    : u8 := 7", ") ⊢ true ┄ Domain."),
        (": u8 ┄ Result.\n    := 7", "): u8 ┄ Result."),
        (": u8 := ┄ Definition.\n    7", "): u8 := ┄ Definition."),
    ] {
        let source = format!(
            "function choose({parameter}: u8){tail}\ncontrol main() ■ ok {{v: u8}}\n│ ■ ok {{choose(1)}}\n╵\n//! run main() => done ok {{7}}\n"
        );
        check_plain_layout(&source, expected, 1, &source.replace(":= ", ":= ) "), "G8");
    }
}

#[test]
fn wrap_comment_function_body() {
    let parameter = "n".repeat(90);
    let source = format!(
        "function choose({parameter}: u8): u8 := 7 ┄ Seven.\ncontrol main() ■ ok {{v: u8}}\n│ ■ ok {{choose(1)}}\n╵\n//! run main() => done ok {{7}}\n"
    );
    check_plain_layout(
        &source,
        "    7 ┄ Seven.",
        1,
        &source.replace(":= 7", ":= )"),
        "G8",
    );
}

#[test]
fn wrap_comment_boundary_header() {
    let parameter = "n".repeat(90);
    let base =
        include_str!("slice2_surface/boundaries_and_faults.rails").replace("fail_now", &parameter);
    for (ending, expected) in [
        (") retains tag ┄ Capture.", ") retains tag ┄ Capture."),
        (
            ") ┄ Inputs.\n    retains tag ┄ Capture.",
            ") ┄ Inputs.\n    retains tag ┄ Capture.",
        ),
    ] {
        let source = base.replace(") retains tag", ending);
        check_plain_layout(
            &source,
            expected,
            3,
            &source.replace("retains tag", "retains 7"),
            "G12",
        );
    }
}

#[test]
fn wrap_comment_contingency_close() {
    let parameter = "n".repeat(90);
    let base = include_str!("slice2_surface/boundaries_and_faults.rails").replace(
        "report_fault(tag, m)",
        &format!("report_fault(tag, {parameter})"),
    );
    for signature in [
        format!("contingency(\n    {parameter}: string)"),
        format!("contingency({parameter}:\n        string)"),
    ] {
        let source = base.replace("contingency(m: string)", &format!("{signature} ┄ Message."));
        check_plain_layout(
            &source,
            "\n) ┄ Message.\n│",
            3,
            &source.replace(&signature, "contingency(7: string)"),
            "G12",
        );
    }
}

#[test]
fn wrap_comment_field_list_close() {
    let name = "n".repeat(90);
    let structure = format!(
        "struct record {{{name}: u8}} ┄ Fields.\ncontrol main() ■ ok {{v: u8}}\n│ a := record {{7}}\n│ ■ ok {{a.{name}}}\n╵\n//! run main() => done ok {{7}}\n"
    );
    check_plain_layout(
        &structure,
        "\n} ┄ Fields.",
        1,
        &structure.replace(": u8} ┄ Fields.", ": } ┄ Fields."),
        "G4b",
    );
    let variant = format!(
        "variant choice: some {{\n    {name}: u8}} ┄ Constructor.\ncontrol main() ■ ok {{v: choice}}\n│ ■ ok {{choice.some {{7}}}}\n╵\n//! run main() => done ok {{choice.some {{7}}}}\n"
    );
    check_plain_layout(
        &variant,
        "} ┄ Constructor.",
        1,
        &variant.replace(": u8}", ": }"),
        "G4b",
    );
    let outcome = format!(
        "outcome result: ok {{\n    {name}: u8}} ↦ 0 ┄ Status.\ncontrol main() ■ result\n│ ■ ok {{7}}\n╵\n//! run main() => done ok {{7}}\n"
    );
    check_plain_layout(
        &outcome,
        "} ↦ 0 ┄ Status.",
        1,
        &outcome.replace("↦ 0", "↦ bad"),
        "G4",
    );
}

#[test]
fn wrap_comment_predicate_end() {
    let predicate = vec!["a"; 29].join(" ∧ ");
    for contract in ["ok", "auto"] {
        let source = format!(
            "control main(a: bool) ⊢ {predicate} ┄ Domain.\n    ■ {contract}\n│ ■ ok\n╵\n//! run main(true) => done ok\n"
        );
        check_plain_layout(
            &source,
            &format!("∧ a ┄ Domain.\n    ■ {contract}"),
            1,
            &source.replace("⊢ a", "⊢ )"),
            "G8",
        );
    }
}

#[test]
fn wrap_comment_width_boundaries() {
    let control = "HEADER\n    faults\n│ ■ ok\n╵\n//! run main(1) => done ok\n";
    let effect = "HEADER\n│ ■ ok\n╵\n//! run main() => done ok\n";
    let caller =
        "control main() ■ ok {v: u8}\n│ ■ ok {choose(1)}\n╵\n//! run main() => done ok {7}\n";
    let binding = format!("HEADER\n    7\n{caller}");
    let expression = format!("HEADER\n{caller}");
    let structure = "HEADER\ncontrol main() ■ ok {v: u8}\n│ a := record {7}\n│ ■ ok {a.@}\n╵\n//! run main() => done ok {7}\n";
    let payload = "HEADER\n    uses net.read\n│ ■ ok {7}\n╵\n//! run main() => done ok {7}\n";
    let fixture = include_str!("slice2_surface/boundaries_and_faults.rails");
    let boundary_header = "boundary worker(tag: string, @: bool) retains tag";
    let boundary = fixture
        .replace("fail_now", "@")
        .replace(boundary_header, "HEADER");
    let contingency = fixture
        .replace("contingency(m: string)", "HEADER")
        .replace("report_fault(tag, m)", "report_fault(tag, @)");
    for (header, split, program, next, runs, clause) in [
        (
            "control main(@: u8) ■ ok",
            "main(",
            control,
            "faults",
            1,
            "G8",
        ),
        (
            "control main(@: u8) ■ auto",
            "main(",
            control,
            "faults",
            1,
            "G8",
        ),
        (
            "control main() ■ ok uses net.read, @.write",
            "net.read,",
            effect,
            "│ ■ ok",
            1,
            "G8",
        ),
        (
            "function choose(@: u8): u8 :=",
            "choose(",
            &binding,
            "7",
            1,
            "G8",
        ),
        (
            "function choose(@: u8): u8 := 7",
            "choose(",
            &expression,
            "control main(",
            1,
            "G8",
        ),
        (
            "struct record {@: u8}",
            "record {",
            structure,
            "control main(",
            1,
            "G4b",
        ),
        (
            "control main() ■ ok {@: u8}",
            "ok {",
            payload,
            "uses net.read",
            1,
            "G8",
        ),
        (
            boundary_header,
            "worker(",
            &boundary,
            "│ Δ open_conn(",
            3,
            "G12",
        ),
        (
            "contingency(@: string)",
            "contingency(",
            &contingency,
            "│ report_fault(",
            3,
            "G12",
        ),
    ] {
        for width in [99, 100, 101] {
            let name = "n".repeat(width + 1 - header.chars().count());
            let flat = header.replace('@', &name);
            assert_eq!(flat.chars().count(), width);
            let (before, after) = flat.split_once(split).unwrap();
            let continued = format!("{before}{split}\n    {}", after.trim_start());
            for head in [&flat, &continued] {
                let plain = program.replace("HEADER", head).replace('@', &name);
                let marked = plain.replace(head, &format!("{head} ┄ Note."));
                let invalid = marked.replace(head, &head.replace(&name, "7"));
                // The comment belongs to the last code line before the next clause or declaration.
                let printed = surface::format(&plain).unwrap();
                let mut lines: Vec<_> = printed.lines().map(str::to_owned).collect();
                let following = lines
                    .iter()
                    .position(|line| line.trim_start().starts_with(next))
                    .unwrap();
                let last = lines[..following]
                    .iter_mut()
                    .rfind(|line| !line.is_empty())
                    .unwrap();
                last.push_str(" ┄ Note.");
                let expected = lines.join("\n") + "\n";
                check_plain_layout(&marked, &expected, runs, &invalid, clause);
                assert_eq!(surface::format(&marked).unwrap(), expected);
            }
        }
    }
}

/// Phase 5 Numbers in Rails: the six total operators, float literals and
/// their decisions are read by `tests/slice1_surface/numbers.rails`, run in
/// both semantics and checked whole; here, what the reader refuses.
#[test]
fn numbers_in_rails_are_refused_where_their_types_disagree_g3_c1() {
    let rejecting: &[(&str, &str)] = &[
        // [G3]: one field, given an integer literal and a float literal only.
        (
            "G3",
            "\
control mixed(x: u8) ■ auto
│ ? x = 0 → ■ value {1}
│ ■ value {1.5}
╵
//! reject G3
",
        ),
        // [G3]: a float literal where the other exit types the field `u8`.
        (
            "G3",
            "\
control fits(x: u8) ■ auto
│ ? x = 0 → ■ value {x}
│ ■ value {0.5}
╵
//! reject G3
",
        ),
        // [C1]: a conversion between integer types is no decision.
        (
            "C1",
            "\
control widen(n: u32) ■ wide {value: u64} │ outside
│ ■ Δ u64(n): truncated {value} → wide {value} │ outside → outside
╵
//! reject C1
",
        ),
        // [C1]: `total_order` of two float types.
        (
            "C1",
            "\
control order(a: f32, b: f64) ■ before │ equal │ after
│ ■ Δ total_order(a, b): before │ equal │ after
╵
//! reject C1
",
        ),
        // [C1]: `total_order` of integers.
        (
            "C1",
            "\
control order(a: u8, b: u8) ■ before │ equal │ after
│ ■ Δ total_order(a, b): before │ equal │ after
╵
//! reject C1
",
        ),
        // [C1]: no wrapping operator on floats.
        (
            "C1",
            "\
control wraps(a: f64, b: f64) ■ result {value: f64}
│ ■ result {a +% b}
╵
//! reject C1
",
        ),
        // [C1]: a binding of a float literal is an `f64`, so it does not
        // fit a `u32` field.
        (
            "C1",
            "\
control half() ■ result {value: u32}
│ h := 0.5
│ ■ result {h}
╵
//! reject C1
",
        ),
    ];
    for (clause, source) in rejecting {
        let report = script::check_surface(source);
        assert!(
            report.failures.is_empty(),
            "{:?}\n{source}",
            report.failures
        );
        assert_eq!(
            report.rejected.as_deref(),
            Some(*clause),
            "expected rejection by [{clause}]\n{source}"
        );
    }
    // The reader refuses a decision on an integer itself, before the core
    // would ([C1] of both).
    let error = surface::elaborate(rejecting[2].1).expect_err("the reader refuses it");
    assert!(
        error
            .to_string()
            .contains("only a float is decided into `u64`"),
        "{error}"
    );
}

/// The refusals of a decision that gives a value ([U26]) and of `x := ω(ā)`
/// ([U6]), the author's choice of 9 December 2026: each arm gives one
/// expression or ends, one arm at least gives a value, the arms give one
/// type, and the short form takes an operation with one alternative of one
/// field.
#[test]
fn decisions_that_give_a_value_refuse_arms_without_one_u26_u6() {
    const PARSE: &str = "\
extern control parse(text: u32) ■ number {value: u16} │ empty │ failed {code: u32}
extern control join(a: u32, b: u32) ■ joined {all: u32}
extern control pair(a: u32) ■ both {left: u32, right: u32}
extern control ping(a: u32) ■ sent
";
    let rejecting: &[(&str, &str, &str)] = &[
        // An arm with neither a value nor a terminator.
        (
            "U26",
            "gives none",
            "\
control a(t: u32) ■ result {value: u16}
│ n := Δ parse(t): number {value} │ empty → 0 │ failed → 1
│ ■ result {n}
╵
",
        ),
        // A vertical arm without a target.
        (
            "U26",
            "gives none",
            "\
control a(t: u32) ■ result {value: u16}
│ n := Δ parse(t)
│ ├ number {value} → value
│ ├ empty
│ └ failed → 1
│ ■ result {n}
╵
",
        ),
        // An arm that opens a block.
        (
            "U26",
            "one expression",
            "\
control a(t: u32) ■ result {value: u16}
│ n := Δ parse(t)
│ ├ number {value} →
│ │ ┆ ⊢ value ≥ 0
│ ├ empty → 0
│ └ failed → 1
│ ■ result {n}
╵
",
        ),
        // The call of an operation is no expression.
        (
            "U26",
            "is an operation",
            "\
control a(t: u32) ■ result {value: u32}
│ n := Δ parse(t): number → join(t, t) │ empty → 0 │ failed → 1
│ ■ result {n}
╵
",
        ),
        // No arm gives a value.
        (
            "U26",
            "no arm",
            "\
control a(t: u32) ■ number │ other
│ n := Δ parse(t): number → ■ number │ empty → ■ other │ failed → ■ other
╵
",
        ),
        // Arms of two types.
        (
            "U26",
            "types u16 and string",
            "\
control a(t: u32) ■ result {value: u16}
│ n := Δ parse(t): number {value} → value │ empty → \"none\" │ failed → 0
│ ■ result {n}
╵
",
        ),
        // Only literals, of integers and of floats.
        (
            "U26",
            "of integers and of floats",
            "\
control a(t: u32) ■ result {value: f64}
│ n := Δ parse(t): number → 1 │ empty → 2.5 │ failed → 0
│ ■ result {n}
╵
",
        ),
        // The short form of an operation with three alternatives.
        (
            "U6",
            "has 3 alternatives",
            "\
control a(t: u32) ■ result {value: u16}
│ n := parse(t)
│ ■ result {n}
╵
",
        ),
        // ... of an alternative with two fields.
        (
            "U6",
            "has 2 fields",
            "\
control a(t: u32) ■ result {value: u32}
│ n := pair(t)
│ ■ result {n}
╵
",
        ),
        // ... and with none.
        (
            "U6",
            "has 0 fields",
            "\
control a(t: u32) ■ done
│ n := ping(t)
│ ■ done
╵
",
        ),
        // ... and of a built-in operation with two alternatives.
        (
            "U6",
            "has 2 alternatives",
            "\
control a(x: i64, y: i64) ■ result {value: i64}
│ n := checked_add(x, y)
│ ■ result {n}
╵
",
        ),
        // A written type that is not the field's.
        (
            "U8",
            "not u64",
            "\
control a(t: u32) ■ result {value: u64}
│ n: u64 := join(t, t)
│ ■ result {n}
╵
",
        ),
    ];
    for (clause, message, body) in rejecting {
        let source = format!("{PARSE}\n{body}//! reject {clause}\n");
        let report = script::check_surface(&source);
        assert!(
            report.failures.is_empty(),
            "{:?}\n{source}",
            report.failures
        );
        assert_eq!(
            report.rejected.as_deref(),
            Some(*clause),
            "expected rejection by [{clause}]\n{source}"
        );
        let error = surface::elaborate(&source).expect_err("the reader refuses it");
        assert!(error.to_string().contains(message), "{error}\n{source}");
    }
}

/// [G8], core [E-Select]: the select `‽ c → a │ b` and its word form
/// `!? c => a | b` read wherever an expression does, the formatter writes
/// the glyph, and the core text reads and prints it. It is a value: it
/// begins no statement and no unbracketed operand, and its type is `copy`.
#[test]
fn g8_a_select_reads_in_glyph_and_word_form_where_a_value_stands() {
    let word = "\
control pick(a: u32, b: u32) exits result {value: u32} {
    m := !? a >= b => a | b;
    exit result {m};
}
";
    let canonical = "\
control pick(a: u32, b: u32) ■ result {value: u32}
│ m := ‽ a ≥ b → a │ b
│ ■ result {m}
╵
";
    assert_eq!(
        surface::format(word).expect("the word form reads"),
        canonical
    );
    let core = surface::elaborate(word).expect("elaborates").print();
    assert!(core.contains("⊤ ▷ m := ‽ a ≥ b → a │ b"), "{core}");
    assert_eq!(core, surface::elaborate(canonical).unwrap().print());
    // The core text reads the word too, and prints the glyph.
    let text = "control f(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {!? a ≥ b → a │ b}
";
    let printed = villanelle_v2::text::parse(text).expect("reads").print();
    assert!(printed.contains("result {‽ a ≥ b → a │ b}"), "{printed}");
    // A select in a field of a constructor keeps its arrow and bar.
    let field = "\
struct span {low: u32, high: u32}

control pick(a: u32, b: u32) ■ result {value: u32}
│ s := span {‽ a ≤ b → a │ b, ‽ a ≤ b → b │ a}
│ ■ result {s.high - s.low}
╵
//! run pick(3, 9) => done result {6}
//! run pick(9, 3) => done result {6}
";
    let report = script::check_surface(field);
    assert!(
        report.failures.is_empty() && report.runs == 2,
        "{:?}",
        report.failures
    );
    assert_eq!(surface::format(field).expect("formats"), field);

    for (clause, message, body) in [
        (
            "G8",
            "expected a statement, found select",
            "│ ‽ a ≥ b → ■ result {a}\n│ ■ result {b}\n",
        ),
        (
            "G8",
            "expected a statement, found select",
            "│ !? a ≥ b → ■ result {a}\n│ ■ result {b}\n",
        ),
        (
            "G8",
            "expected an expression, found select",
            "│ ■ result {a + ‽ a ≥ b → a │ b}\n",
        ),
    ] {
        let source = format!(
            "control pick(a: u32, b: u32) ■ result {{value: u32}}\n{body}╵\n//! reject {clause}\n"
        );
        let report = script::check_surface(&source);
        assert!(
            report.failures.is_empty(),
            "{:?}\n{source}",
            report.failures
        );
        assert_eq!(report.rejected.as_deref(), Some(clause), "{source}");
        let error = surface::elaborate(&source).expect_err("the reader refuses it");
        assert!(error.to_string().contains(message), "{error}\n{source}");
    }
    let text = "\
control pick(flag: bool) ■ result {value: string}
│ ■ result {‽ flag → \"l\" │ \"r\"}
╵
//! reject C1
";
    let report = script::check_surface(text);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.rejected.as_deref(), Some("C1"));
}
