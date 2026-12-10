//! Iteration through views (phase 5, the author's choices of 10 December
//! 2026): views that are mutable in their fields of kind `copy` and lent
//! exclusively ([W6], [W8]), and items that outlive the call that gave them,
//! the origin `∈ it.*` ([T4], [L1], [L4]).

use std::collections::BTreeMap;

use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::{check, script, surface};

const MUTABLE: &str = include_str!("iterators/mutable_views.rails");
const MUTABLE_STUCK: &str = include_str!("iterators/stuck/mutable_views.rails");
const ITEMS: &str = include_str!("iterators/items.rails");
const ITEMS_STUCK: &str = include_str!("iterators/stuck/items.rails");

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

/// Items `∈ it.*` ([T4], [L1], [L4]): kept while the cursor is lent again,
/// carried round a loop that lends it each round, given on by a control that
/// lends the cursor on, and given by a host through the shared borrow of the
/// view, with the host's answers that are no such borrow refused ([E-Host]);
/// `∈ it` lets a host name a place within the view or through its borrows,
/// exclusively only through an exclusive one ([E-Extern]). The checker
/// accepts the file whole and the formatter keeps it.
#[test]
fn an_item_of_the_shared_borrows_of_a_view_outlives_the_call_that_gave_it_t4_l1_l4() {
    let report = script::check_surface(ITEMS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (24, 20));
    let program = villanelle_v2::load_surface(ITEMS).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.certificates.len(), 108);
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(
        villanelle_v2::certificate::validate(&text),
        Ok(checked.certificates.len())
    );
    assert_eq!(surface::format(ITEMS).expect("formats"), ITEMS);
}

/// Where an item `∈ it.*` is refused, a run is stuck: a vector that grows
/// while an item of it is used, in a statement, round a loop and carried to
/// the next round, and a use
/// of a view, owned or behind an `&~V`, which writes what its exclusive
/// borrow lends while a borrow made through it is used ([L3], [L5], RC47); an index of the cursor given as an
/// item, and an item borrowed through the exclusive borrow of a view, which a
/// later call writes ([L4]). A run stuck
/// in a caller that keeps the contract is refused in the control that broke
/// it, and no other control is refused.
#[test]
fn the_checker_refuses_an_item_exactly_where_a_run_is_stuck_l3_l4() {
    let report = script::check_surface(ITEMS_STUCK);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 7);
    assert_eq!(surface::format(ITEMS_STUCK).expect("formats"), ITEMS_STUCK);
    let program =
        villanelle_v2::load_surface(ITEMS_STUCK).unwrap_or_else(|error| panic!("{error}"));
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    let refused: BTreeMap<String, &str> = verdicts
        .iter()
        .filter_map(|(control, error)| error.as_ref().map(|e| (control.clone(), e.clause)))
        .collect();
    let stuck: Vec<&str> = report.stuck_in.keys().map(String::as_str).collect();
    assert_eq!(
        stuck,
        [
            "carry", "grows", "inner", "kept", "round", "stale", "through"
        ]
    );
    assert!(
        report
            .stuck_in
            .values()
            .all(|states| states.iter().all(|state| state.starts_with("X4 B1"))),
        "{:?}",
        report.stuck_in
    );
    let expected = BTreeMap::from([
        ("carry".to_string(), "L3"),
        ("first".to_string(), "L4"),
        ("grows".to_string(), "L3"),
        ("index".to_string(), "L4"),
        ("inner".to_string(), "L3"),
        ("round".to_string(), "L3"),
        ("through".to_string(), "L3"),
    ]);
    assert_eq!(refused, expected);
    // The core text passes the parameter itself on, `zero(it)`, where Rails
    // reborrows it: a use of the name uses the view's borrows as well ([L5]).
    let printed = printed_with_runs(&rails_path("stuck/items.rails"), ITEMS_STUCK);
    assert_eq!(printed.matches("Δ zero(&~it)").count(), 1, "{printed}");
    let moved = printed.replace("Δ zero(&~it)", "Δ zero(it)");
    let report = script::check(&moved);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert!(
        report.stuck_in.contains_key("inner"),
        "{:?}",
        report.stuck_in
    );
    let program = villanelle_v2::load(&moved).unwrap_or_else(|error| panic!("{error}"));
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    let inner = verdicts
        .iter()
        .find(|(control, _)| control == "inner")
        .and_then(|(_, error)| error.as_ref())
        .expect("inner refused");
    assert_eq!(inner.clause, "L3", "{inner}");
}

/// The origin `∈ it` lends the cursor: an item of it holds the loan on the
/// view, and a second call of `next` while the first item is used is refused
/// ([L3]), although no run is stuck by it; `∈ it.*` is accepted.
#[test]
fn an_item_of_the_view_itself_holds_the_loan_on_the_view_l3() {
    let program = |origin: &str| {
        format!(
            "view struct cursor {{values: &[u32], at: usize}}

control next(it: &~cursor) ■ found {{value: &u32 ∈ {origin}}} │ finished
│ ? it.at ≥ len(it.values) → ■ finished
│ value: &u32 := it.values[it.at]
│ it.at ← it.at + 1
│ ■ found {{value}}
╵

control first_two(values: [u32]) ■ done {{sum: u32}}
│ ~c: cursor := cursor {{&values, 0}}
│ Δ next(~c): found {{a}} │ finished → ■ done {{0}}
│ Δ next(~c): found {{b}} → ■ done {{a +| b}} │ finished → ■ done {{a}}
╵
//! run first_two([4, 5, 6]) => done done {{9}}
"
        )
    };
    for origin in ["it", "it.*"] {
        let source = program(origin);
        let report = script::check_surface(&source);
        assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
        let loaded = villanelle_v2::load_surface(&source).unwrap_or_else(|error| panic!("{error}"));
        let verdict = check::check(&loaded);
        match origin {
            "it" => {
                let Err(error) = verdict else {
                    panic!("`∈ it` accepted")
                };
                assert_eq!((error.clause, error.line), ("L3", 13), "{error}");
            }
            _ => assert!(verdict.is_ok(), "{:?}", verdict.err()),
        }
    }
}

/// [T4] for `∈ y.*`: `y` is a parameter that lends a view exclusively, and
/// the field holds no exclusive borrow and no value of its own.
const HELD_REFUSED: &[(&str, &str, &str)] = &[
    (
        "T4",
        "does not lend a view exclusively",
        "control f(v: &[u32]) ■ found {value: &u32 ∈ v.*} │ finished\n│ ■ finished\n╵",
    ),
    (
        "T4",
        "does not lend a view exclusively",
        "control f(c: cursor) ■ found {value: &u32 ∈ c.*} │ finished\n│ ■ finished\n╵",
    ),
    (
        "T4",
        "cannot originate from `it.*`",
        "control f(it: &~cursor) ■ found {value: &~u32 ∈ it.*} │ finished\n│ ■ finished\n╵",
    ),
    (
        "T4",
        "is not a parameter",
        "control f(it: &~cursor) ■ found {value: &u32 ∈ other.*} │ finished\n│ ■ finished\n╵",
    ),
    (
        "T4",
        "may not declare borrow origins",
        "control f(it: &~cursor) ■ found {value: u32 ∈ it.*} │ finished\n│ ■ finished\n╵",
    ),
];

#[test]
fn each_misuse_of_the_origin_of_the_borrows_of_a_view_is_refused_t4() {
    let declarations = "view struct cursor {values: &[u32], at: usize}\n\n";
    let mut failures = Vec::new();
    for (clause, message, case) in HELD_REFUSED {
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

/// Compiled code runs the items as the oracle does, the borrows that a host
/// gives through a view lent exclusively included, read back from the core
/// text, where the origin is written `∈ it.*`.
#[test]
fn items_run_in_compiled_code_as_in_the_oracle_t4() {
    let printed = printed_with_runs(&rails_path("items.rails"), ITEMS);
    assert!(printed.contains("∈ it.*"), "{printed}");
    // The core text keeps the origin: the checker accepts what it reads.
    let (program, _) = script::native_runs(&printed).expect("native runs");
    check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    for bits in [32, 64] {
        assert_eq!(verify_native("items.rails", &printed, bits), 20);
        let printed = printed_with_runs(&rails_path("stuck/items.rails"), ITEMS_STUCK);
        assert_eq!(verify_native("stuck/items.rails", &printed, bits), 0);
    }
}

/// Example 8.7 of the reference model, an item that outlives the call of
/// `next`, as the document has it: it runs and the checker accepts it.
#[test]
fn the_items_of_example_8_7_of_the_reference_model_run_and_check() {
    let source = "view struct cursor {values: &[u32], at: usize}

control next(it: &~cursor) ■ found {value: &u32 ∈ it.*} │ finished
│ ? it.at ≥ len(it.values) → ■ finished
│ value: &u32 := it.values[it.at]
│ it.at ← it.at + 1
│ ■ found {value}
╵

control first_two(values: [u32]) ■ done {sum: u32}
│ ~c: cursor := cursor {&values, 0}
│ Δ next(~c): found {a} │ finished → ■ done {0}
│ Δ next(~c): found {b} → ■ done {a +| b} │ finished → ■ done {a}
╵
";
    let document = include_str!("../../docs/v2/references.md");
    assert!(
        document.contains(source),
        "example 8.7 differs from the document"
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

/// The seeded host answers a payload `∈ it.*` with a place behind a shared
/// borrow of the view behind `it`, and a payload `∈ it` lent exclusively
/// with no place through a shared borrow ([E-Extern]): every run ends, with
/// no host violation, as the erased semantics ends it, and some take the
/// item.
#[test]
fn the_seeded_host_lends_through_the_borrows_of_a_view_e_extern() {
    let source = "view struct cursor {values: &[u32], at: usize}

extern control pick(it: &~cursor) ■ found {value: &u32 ∈ it.*} │ finished uses io

extern control steal(it: &~cursor) ■ found {value: &~u32 ∈ it} │ finished uses io

control kept(values: [u32]) ■ done {sum: u32}
│ ~c: cursor := cursor {&values, 0}
│ Δ pick(~c): found {a} │ finished → ■ done {0}
│ Δ pick(~c): found {b} → ■ done {a +| b} │ finished → ■ done {a}
╵

control stolen(values: [u32]) ■ done {took: bool}
│ ~c: cursor := cursor {&values, 0}
│ Δ steal(~c): found {a} → ■ done {true} │ finished → ■ done {false}
╵
";
    let program = villanelle_v2::load_surface(source).unwrap_or_else(|error| panic!("{error}"));
    let config = villanelle_v2::oracle::Config::default();
    let values = || {
        vec![villanelle_v2::oracle::Value::Vector(
            [4u64, 5]
                .iter()
                .map(|&n| villanelle_v2::oracle::Value::Int(villanelle_v2::int::Int::from_u64(n)))
                .collect(),
        )]
    };
    let mut sums = std::collections::BTreeSet::new();
    for seed in 0..40u64 {
        for entry in ["kept", "stolen"] {
            let mut host = villanelle_v2::host::Seeded::new(&program, seed);
            let outcome = compare(&program, entry, values(), &mut host, &config);
            let end = outcome.oracle.end.to_string();
            assert!(end.starts_with("done"), "{entry} seed {seed}: {end}");
            assert_eq!(outcome.verdict, Verdict::Same, "{entry} seed {seed}");
            if entry == "kept" {
                sums.insert(end);
            } else {
                assert_eq!(end, "done done {false}", "seed {seed}");
            }
        }
    }
    assert!(sums.len() > 3, "{sums:?}");
}
