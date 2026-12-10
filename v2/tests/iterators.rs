//! Iteration through views (phase 5, the author's choices of 10 December
//! 2026): views that are mutable in their fields of kind `copy` and lent
//! exclusively ([W6], [W8]).

use std::collections::BTreeMap;

use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::{check, script, surface};

const MUTABLE: &str = include_str!("iterators/mutable_views.rails");
const MUTABLE_STUCK: &str = include_str!("iterators/stuck/mutable_views.rails");

/// A view bound `~` is assigned in its fields of kind `copy`, and lent as
/// `&~V` to a control that advances it, passes it on and reads through it
/// ([W6], [W8], [C1]): a cursor in a local and in a loop parameter, a copy
/// that keeps its own index, and a view that holds an exclusive borrow,
/// written through two borrows. The checker accepts the file whole and the
/// formatter keeps it.
#[test]
fn a_mutable_view_is_lent_exclusively_and_assigned_in_its_copy_fields_w6_w8() {
    let report = script::check_surface(MUTABLE);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (7, 7));
    let program = villanelle_v2::load_surface(MUTABLE).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.certificates.len(), 92);
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(
        villanelle_v2::certificate::validate(&text),
        Ok(checked.certificates.len())
    );
    assert_eq!(surface::format(MUTABLE).expect("formats"), MUTABLE);
}

/// What a mutable view lets the checker know: the index of a cursor, which a
/// read through it keeps in range ([P5]); the vector it lends shared, which
/// nothing writes while it is used, and the vector a view lends exclusively,
/// which only the view touches, and neither while a view that borrows it
/// is lent in the same statement ([L3], [L5]); a view that holds an exclusive
/// borrow, which moves ([O2]). Each control in which a run is stuck, or
/// whose run is stuck in the control it lends a view to, is refused by the
/// clause that excludes the state of the run, and no other is.
#[test]
fn the_checker_refuses_a_mutable_view_exactly_where_a_run_is_stuck_p5_l3_o2() {
    let report = script::check_surface(MUTABLE_STUCK);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 10);
    assert_eq!(
        surface::format(MUTABLE_STUCK).expect("formats"),
        MUTABLE_STUCK
    );
    let program =
        villanelle_v2::load_surface(MUTABLE_STUCK).unwrap_or_else(|error| panic!("{error}"));
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    let refused: BTreeMap<String, &str> = verdicts
        .iter()
        .filter_map(|(control, error)| error.as_ref().map(|e| (control.clone(), e.clause)))
        .collect();
    let stuck: BTreeMap<String, String> = report
        .stuck_in
        .iter()
        .map(|(control, states)| {
            let state = states.iter().next().expect("a state");
            (
                control.clone(),
                state.split(' ').take(2).collect::<Vec<_>>().join(" "),
            )
        })
        .collect();
    let excluded = |state: &str| match state {
        "X7 E-Index" => "P5",
        "X4 B1" => "L3",
        "X2 E-Var" => "O2",
        other => panic!("no clause for {other}"),
    };
    // A run stuck in the control that a view is lent to is refused in the
    // control that lent it, where the write that ended the loan is.
    let lent_by = BTreeMap::from([
        ("peek", "grows"),
        ("zero", "beside"),
        ("two", "both"),
        ("owe", "owing"),
    ]);
    let expected: BTreeMap<String, &str> = stuck
        .iter()
        .map(|(control, state)| {
            let at = lent_by.get(control.as_str()).copied().unwrap_or(control);
            (at.to_string(), excluded(state))
        })
        .collect();
    assert_eq!(
        stuck.keys().map(String::as_str).collect::<Vec<_>>(),
        ["look", "moves", "owe", "peek", "two", "zero"]
    );
    assert_eq!(refused, expected);
}

/// [W6], [W8] and [C1] for views: an exclusive borrow of a view is the type
/// of a parameter of a control and of nothing else, and no view is lent
/// shared; a view is assigned only in its fields that hold no borrow, and
/// only where it is a mutable place; a borrow is never mutable.
const MUTABLE_REFUSED: &[(&str, &str, &str)] = &[
    (
        "W6",
        "only a parameter of a control",
        "control f(c: cursor) ■ done\n│ r: &~cursor := ~c\n│ ■ done\n╵",
    ),
    (
        "W6",
        "only a parameter of a control",
        "control f(it: &~cursor) ■ done {r: &~cursor ∈ it}\n│ ■ done {~it}\n╵",
    ),
    (
        "W6",
        "only a parameter of a control",
        "function f(c: &~cursor): usize := 0",
    ),
    (
        "W6",
        "only a parameter of a control",
        "control f(it: &~cursor) ■ done\n│ ↻ l(x: &~cursor := ~it)\n│ ║ □\n│ ■ done\n╵",
    ),
    (
        "W6",
        "only a parameter of a control",
        "view struct pair {a: &~cursor, n: usize}",
    ),
    (
        "W6",
        "may not occur inside another type or borrow",
        "control f(it: &cursor) ■ done\n│ ■ done\n╵",
    ),
    (
        "W8",
        "never takes a borrow or view",
        "control f(it: &~cursor, w: &[u32]) ■ done\n│ it ← cursor {w, 0}\n│ ■ done\n╵",
    ),
    (
        "W8",
        "never takes a borrow or view",
        "control f(it: &~holder, d: cursor) ■ done\n│ it.inner ← d\n│ ■ done\n╵",
    ),
    (
        "W8",
        "never takes a borrow",
        "control f(it: &~cursor) ■ done\n│ ~w: [u32] := [2]\n│ it.values ← &w\n│ ■ done\n╵",
    ),
    (
        "W8",
        "cannot be declared mutable",
        "control f(v: &[u32]) ■ done\n│ ~r: &[u32] := v\n│ ■ done\n╵",
    ),
    (
        "C1",
        "is not a mutable place",
        "control f(v: [u32]) ■ done\n│ c: cursor := cursor {&v, 0}\n│ c.at ← 1\n│ ■ done\n╵",
    ),
    (
        "C1",
        "is not a mutable place",
        "control g(it: &~cursor) ■ done\n│ ■ done\n╵\n\ncontrol f(v: [u32]) ■ done\n│ c: cursor := cursor {&v, 0}\n│ g(~c)\n│ ■ done\n╵",
    ),
    (
        "C1",
        "is not a mutable place",
        "control f(it: &~cursor, w: &[u32]) ■ done\n│ it.values ← w\n│ ■ done\n╵",
    ),
];

#[test]
fn each_misuse_of_a_mutable_view_is_refused_w6_w8_c1() {
    let declarations = "view struct cursor {values: &[u32], at: usize}\n\nview struct holder {inner: cursor, n: usize}\n\n";
    let mut failures = Vec::new();
    for (clause, message, case) in MUTABLE_REFUSED {
        let source = format!("{declarations}{case}\n");
        let wanted = format!("[{clause}]");
        match villanelle_v2::load_surface(&source) {
            Ok(_) => failures.push(format!("accepted, `{message}` expected:\n{source}")),
            Err(error) if !error.contains(&wanted) || !error.contains(message) => {
                failures.push(format!("{error}, `{message}` {wanted} expected:\n{source}"));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Compiled code passes a view lent exclusively as the address of the view,
/// and runs both files as the oracle and the erased semantics do: every run
/// that ends, at both widths, unoptimized and optimized.
#[test]
fn mutable_views_run_in_compiled_code_as_in_the_oracle_w6_w8() {
    for bits in [32, 64] {
        let printed = printed_with_runs(&rails_path("mutable_views.rails"), MUTABLE);
        assert_eq!(verify_native("mutable_views.rails", &printed, bits), 7);
        let printed = printed_with_runs(&rails_path("stuck/mutable_views.rails"), MUTABLE_STUCK);
        assert_eq!(
            verify_native("stuck/mutable_views.rails", &printed, bits),
            4
        );
    }
}

fn rails_path(name: &str) -> String {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/iterators")
        .join(name)
        .to_string_lossy()
        .into_owned()
}
/// The core text of the program at `path`, with the runs of its file.
fn printed_with_runs(path: &str, source: &str) -> String {
    let elaborated = surface::elaborate_file(path).unwrap_or_else(|error| panic!("{error}"));
    let tree = elaborated
        .closed_program()
        .unwrap_or_else(|error| panic!("{error}"));
    let runs: Vec<&str> = source
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    format!("{}\n{}\n", tree.print(), runs.join("\n"))
}

/// Runs every run of `source` that ends in the oracle, the erased semantics
/// and compiled code, unoptimized and optimized, with the host's answers
/// and choices of the run, and asks that the three agree, events and all;
/// gives the number of runs.
fn verify_native(label: &str, source: &str, usize_bits: u32) -> usize {
    let (program, specs) = script::native_runs(source).expect("native runs");
    let mut expected = Vec::new();
    for spec in &specs {
        let mut host = Scheduled::new(Script {
            answers: spec.answers.iter().cloned().collect(),
        });
        host.turns = spec.turns.iter().copied().collect();
        host.waiting = spec.waiting.iter().copied().collect();
        host.cancel_at_turn = spec.cancel_at_turn;
        let comparison = compare(
            &program,
            &spec.entry,
            spec.arguments.clone(),
            &mut host,
            &spec.config(usize_bits),
        );
        assert_eq!(
            comparison.verdict,
            Verdict::Same,
            "{label} {} (usize {usize_bits}): {}",
            spec.entry,
            comparison.oracle.end
        );
        let erased = comparison.erased.expect("a compared run");
        assert!(
            erased.end.to_string().starts_with("done"),
            "{label} {}: {}",
            spec.entry,
            erased.end
        );
        expected.push((erased.end.to_string(), erased.trace));
    }
    for level in [0, 2] {
        let native = run_native_batch(&program, &specs, usize_bits, level)
            .unwrap_or_else(|error| panic!("{label} (usize {usize_bits}, -O{level}):\n{error}"));
        assert_eq!(native.len(), expected.len());
        for ((end, trace), ((native_end, native_trace), spec)) in
            expected.iter().zip(native.iter().zip(&specs))
        {
            let at = format!("{label} {} (usize {usize_bits}, -O{level})", spec.entry);
            assert_eq!(&native_end.to_string(), end, "{at}");
            assert_eq!(native_trace, trace, "{at}");
        }
    }
    specs.len()
}

/// Example 8.6 of the reference model (`docs/v2/references.md`), a cursor
/// that advances, as the document has it, with runs in the oracle: it runs
/// to its end and the checker accepts it.
#[test]
fn the_cursor_of_example_8_6_of_the_reference_model_runs_and_checks() {
    let source = "view struct cursor {values: &[u32], at: usize}

control peek(it: &~cursor) ■ found {value: u32} │ finished
│ ? it.at ≥ len(it.values) → ■ finished
│ value := it.values[it.at]
│ it.at ← it.at + 1
│ ■ found {value}
╵

control first_two(values: [u32]) ■ done {sum: u32}
│ ~c: cursor := cursor {&values, 0}
│ Δ peek(~c): found {a} │ finished → ■ done {0}
│ Δ peek(~c): found {b} → ■ done {a +| b} │ finished → ■ done {a}
╵
";
    let document = include_str!("../../docs/v2/references.md");
    assert!(
        document.contains(source),
        "example 8.6 differs from the document"
    );
    let runs = "//! run first_two([4, 5, 6]) => done done {9}\n//! run first_two([4]) => done done {4}\n//! run first_two([]) => done done {0}\n";
    let file = format!("{source}{runs}");
    let report = script::check_surface(&file);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (3, 3));
    let program = villanelle_v2::load_surface(&file).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
}
