//! What a run leaves behind the borrows among the arguments of its entry
//! (core, sections 6.11 and 8; review RG21): the two interpreters record
//! it, they are compared on it, a directive states it with `leaves (v̄)`,
//! and the campaign counts the runs that leave a place changed.

use villanelle_v2::differential::left_differs;
use villanelle_v2::int::Int;
use villanelle_v2::oracle::Value;
use villanelle_v2::{fuzz, script};

const BORROWS: &str = include_str!("slice3/e_left_behind.core");

/// The program of `slice3/e_left_behind.core` without its directives, and
/// one control more, which is stuck after it wrote.
fn program() -> String {
    let declarations: Vec<&str> = BORROWS
        .lines()
        .filter(|line| !line.starts_with("//!"))
        .collect();
    format!(
        "{}\n{}",
        declarations.join("\n"),
        r#"
control writes_then_is_stuck(a : &~u32)
    ■ { ok {} }
    ⊤ ▷ a ← 9
    ⊤ ▷ ⊢ a = 8
    ⊤ ▷ ■ ok {}
"#
    )
}

/// The failures of the one directive `directive` beside the program.
fn failures(directive: &str) -> Vec<String> {
    let source = format!("{}\n//! {directive}\n", program());
    let line = source.lines().count();
    script::check(&source)
        .failures
        .into_iter()
        .map(|failure| {
            failure
                .strip_prefix(&format!("line {line}: "))
                .unwrap_or_else(|| panic!("`{failure}` is not of line {line}"))
                .to_string()
        })
        .collect()
}

#[test]
fn a_directive_states_what_a_run_leaves_behind_its_borrowed_arguments() {
    let report = script::check(BORROWS);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert_eq!((report.runs, report.compared), (17, 14));
    // All but one have a borrow among their arguments, and ten of those
    // leave a place changed: two of the three runs of the erased
    // semantics alone, and eight of the others.
    assert_eq!((report.lent_runs, report.left_changed), (16, 10));
    // Each directive of the file passes beside the control more.
    for directive in BORROWS.lines().filter_map(|line| line.strip_prefix("//! ")) {
        if directive.starts_with("run") || directive.starts_with("erased") {
            let directive = directive.split(" trace ").next().unwrap();
            assert_eq!(failures(directive), Vec::<String>::new(), "{directive}");
        }
    }
    for accepted in [
        // A run that is stuck has no caller that goes on: nothing is asked.
        "run writes_then_is_stuck(1) => stuck X7 E-Oblige",
        // No borrow among the arguments: nothing to state, or the empty list.
        "run plain(4) => done ok {4} leaves ()",
    ] {
        assert_eq!(failures(accepted), Vec::<String>::new(), "{accepted}");
    }
}

/// A run that leaves another value than its directive states fails, and
/// without `leaves` the directive states the values that were given: the
/// two controls that differ only in a write are told apart.
#[test]
fn a_write_that_the_directive_does_not_state_fails_the_run() {
    for (directive, failure) in [
        (
            "run writes(3, 4) => done ok {}",
            "run writes: leaves (7), expected (3)",
        ),
        (
            "run writes(3, 4) => done ok {} leaves (8)",
            "run writes: leaves (7), expected (8)",
        ),
        (
            "run writes_nothing(3, 4) => done ok {} leaves (7)",
            "run writes_nothing: leaves (3), expected (7)",
        ),
        (
            "erased writes(3, 4) => done ok {}",
            "erased writes: leaves (7), expected (3)",
        ),
        (
            "erased writes_nothing(3, 4) => done ok {} leaves (7)",
            "erased writes_nothing: leaves (3), expected (7)",
        ),
        // A shared borrow has its place in the list, in the order written.
        (
            "run adds(5, 6) => done ok {} leaves (11, 5)",
            "run adds: leaves (5, 11), expected (11, 5)",
        ),
        (
            "run grows([4, 5], 6) => done ok {}",
            "run grows: leaves ([4, 5, 6]), expected ([4, 5])",
        ),
        // What was written before a fault is there after it.
        (
            "run writes_then_faults(1, 0) => faulted \"after the write\"",
            "run writes_then_faults: leaves (9), expected (1)",
        ),
        (
            "erased writes_then_faults(1, 0) => faulted \"after the write\"",
            "erased writes_then_faults: leaves (9), expected (1)",
        ),
        // The write of a host.
        (
            "run sets(false) with [set_flag -> set ~b <- true] => done ok {}",
            "run sets: leaves (true), expected (false)",
        ),
        (
            "run sets(false) with [set_flag -> set] => done ok {} leaves (true)",
            "run sets: leaves (false), expected (true)",
        ),
        // Each borrow of a view.
        (
            "run steps(cursor {[1, 2], 0}) => done ok {} leaves ([1, 2, 7], 0)",
            "run steps: leaves ([1, 2, 7], 1), expected ([1, 2, 7], 0)",
        ),
        (
            "run steps(cursor {[1, 2], 0}) => done ok {}",
            "run steps: leaves ([1, 2, 7], 1), expected ([1, 2], 0)",
        ),
    ] {
        assert_eq!(failures(directive), [failure], "{directive}");
    }
}

/// `leaves` is read after `done` and `faulted` alone, with one value for
/// each borrow among the arguments.
#[test]
fn leaves_has_one_value_for_each_borrow_and_follows_an_end_with_a_caller() {
    for (directive, failure) in [
        (
            "run writes(3, 4) => done ok {} leaves (7, 7)",
            "`leaves` has 2 values, and 1 borrows are among the arguments of `writes`",
        ),
        (
            "run writes(3, 4) => done ok {} leaves ()",
            "`leaves` has 0 values, and 1 borrows are among the arguments of `writes`",
        ),
        (
            "run plain(4) => done ok {4} leaves (4)",
            "`leaves` has 1 values, and 0 borrows are among the arguments of `plain`",
        ),
        (
            "run steps(cursor {[1, 2], 0}) => done ok {} leaves ([1, 2, 7])",
            "`leaves` has 1 values, and 2 borrows are among the arguments of `steps`",
        ),
    ] {
        assert_eq!(failures(directive), [failure], "{directive}");
    }
    // A value of another type than the one lent is not what the run leaves.
    assert_eq!(
        failures("run writes(3, 4) => done ok {} leaves ([7])"),
        ["run writes: leaves (7), expected ([7])"]
    );
    // The other ends: the directive is not read.
    for end in [
        "stuck X7 E-Oblige",
        "terminated 3",
        "exhausted",
        "fuel",
        "not-an-execution",
    ] {
        let source = format!(
            "{}\n//! run writes_then_is_stuck(1) => {end} leaves (9)\n",
            program()
        );
        let report = script::check(&source);
        assert_eq!(report.failures.len(), 1, "{end}: {:?}", report.failures);
        assert!(
            report.failures[0].contains("`leaves` follows `done` or `faulted`"),
            "{end}: {:?}",
            report.failures
        );
        assert_eq!(report.runs, 0, "{end}");
    }
}

/// A control that is lent a cell writes through its opening, and a caller
/// finds what it wrote: the three controls that the generator's programs
/// with cells first declared gave nothing back, and a run of one showed
/// nothing of its write (oracle section 16.223).
#[test]
fn a_write_through_the_opening_of_a_lent_cell_is_left_behind() {
    let cells = r#"
struct pair {first : cell⟨u32⟩, second : cell⟨u32⟩}

control bump(held : &cell⟨u32⟩, by : u32) ■ { done {} }
    ⊤ ▷ opened : &~u32 := &~open(held)
    ⊤ ▷ opened ← opened +% by
    ⊤ ▷ ■ done {}

control exchange(both : &pair) ■ { done {} }
    ⊤ ▷ one : &~u32 := &~open(both.first)
    ⊤ ▷ other : &~u32 := &~open(both.second)
    ⊤ ▷ was_one : u32 := one
    ⊤ ▷ was_other : u32 := other
    ⊤ ▷ one ← was_other
    ⊤ ▷ other ← was_one
    ⊤ ▷ ■ done {}

control append(held : &cell⟨[u32]⟩, last : u32) ■ { done {} }
    ⊤ ▷ opened : &~[u32] := &~open(held)
    ⊤ ▷ pushed : Δ push(&~opened, last) ▸ done {}
    ⊤ ▷ ■ done {}

control appends_nothing(held : &cell⟨[u32]⟩, last : u32) ■ { done {} }
    ⊤ ▷ opened : &~[u32] := &~open(held)
    ⊤ ▷ ■ done {}
"#;
    let failures = |directive: &str| {
        script::check(&format!("{cells}\n//! {directive}\n"))
            .failures
            .into_iter()
            .map(|failure| failure.split_once(": ").unwrap().1.to_string())
            .collect::<Vec<_>>()
    };
    for accepted in [
        "run bump(100, 5) => done done {} leaves (105)",
        "run bump(4294967295, 1) => done done {} leaves (0)",
        "run exchange(pair {1, 2}) => done done {} leaves (pair {2, 1})",
        "run append([1, 2], 3) => done done {} leaves ([1, 2, 3])",
        "run appends_nothing([1, 2], 3) => done done {}",
        "erased append([], 5) => done done {} leaves ([5])",
    ] {
        assert_eq!(failures(accepted), Vec::<String>::new(), "{accepted}");
    }
    for (directive, failure) in [
        (
            "run bump(100, 5) => done done {}",
            "run bump: leaves (105), expected (100)",
        ),
        (
            "run exchange(pair {1, 2}) => done done {}",
            "run exchange: leaves (pair {2, 1}), expected (pair {1, 2})",
        ),
        // The mutant that the audit drew: the control without its push.
        (
            "run appends_nothing([1, 2], 3) => done done {} leaves ([1, 2, 3])",
            "run appends_nothing: leaves ([1, 2]), expected ([1, 2, 3])",
        ),
    ] {
        assert_eq!(failures(directive), [failure], "{directive}");
    }
}

/// The comparison of what two runs leave: place by place, a place whose
/// value has moved in the oracle's run with nothing, and never two lists
/// of different lengths.
#[test]
fn what_two_runs_leave_is_compared_place_by_place() {
    let int = |n: u64| Value::Int(Int::from_u64(n));
    assert_eq!(left_differs(&[], &[]), None);
    assert_eq!(
        left_differs(&[Some(int(1)), Some(int(2))], &[int(1), int(2)]),
        None
    );
    assert_eq!(left_differs(&[None, Some(int(2))], &[int(7), int(2)]), None);
    let second = left_differs(&[Some(int(1)), Some(int(2))], &[int(1), int(3)]).unwrap();
    assert!(second.contains("argument 1") && second.contains("`2`") && second.contains("`3`"));
    let first = left_differs(&[Some(int(1)), Some(int(2))], &[int(0), int(3)]).unwrap();
    assert!(first.contains("argument 0"), "{first}");
    assert!(left_differs(&[Some(int(1))], &[]).is_some());
    assert!(left_differs(&[], &[int(1)]).is_some());
}

/// The campaigns compare what the runs of generated programs leave: of
/// the runs of the first forty programs of slices 3 and 5 that end `done`
/// or `faulted` with a borrow among their arguments, these leave a place
/// changed, and the two semantics agree on each (no finding). The counts
/// of slice 5 were 2,525 and 1,050 until 16 December 2026, when one
/// program in four gained promises (oracle section 16.232): of the first
/// forty, those of seeds 3, 8, 26, 27 and 31 changed, each a program with
/// an episode of a promise, whose controls are written otherwise from the
/// episode on; the runs of every other program are those they were. They
/// were 2,536 and 1,036 until 17 December 2026, when the programs in which
/// an episode of `await first` began changed (oracle section 16.239): of
/// the first forty, those of seeds 5, 12, 17, 23, 25, 28, 32 and 37, whose
/// controls are written otherwise from the episode on. The second count was
/// 1,035 until 22 December 2026, when `swap` and `slide` were written (oracle
/// section 16.637): eight of the forty have such moves, and those of seed 40
/// change the order of a vector behind a borrow in six more runs.
#[test]
fn generated_runs_leave_borrowed_arguments_changed_and_the_semantics_agree() {
    for (slice, lent, changed) in [(3, 792, 55), (5, 2478, 1041)] {
        let options = fuzz::Options {
            checker: false,
            slice,
            ..fuzz::Options::default()
        };
        let report = fuzz::campaign_without_checker(1, 40, &options);
        assert!(
            report.findings.is_empty(),
            "slice {slice}: {:#?}",
            report.findings
        );
        assert_eq!(
            (report.lent_runs, report.left_changed),
            (lent, changed),
            "slice {slice}"
        );
    }
}
