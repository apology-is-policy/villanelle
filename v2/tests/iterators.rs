//! Iteration through views (phase 5, the author's choices of 10 December
//! 2026): views that are mutable in their fields of kind `copy` and lent
//! exclusively ([W6], [W8]), and items that outlive the call that gave them,
//! the origin `∈ it.*` ([T4], [L1], [L4]), and the trait of the prelude,
//! `iterator`, which only views implement, walked by generic code checked
//! once against an abstract view ([U24], [U25]), and `∀` over each
//! implementation ([U10]).

use std::collections::BTreeMap;

use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::{check, script, surface};

/// The certificates of a program, and beside them those of the bounds of
/// numbers that several histories give (RC64).
fn apart_from_bounds(checked: &villanelle_v2::check::CheckedProgram) -> (usize, usize) {
    let is_bound = |proved: &&villanelle_v2::check::Proved| proved.clause == "I1";
    let bounds = checked.certificates.iter().filter(is_bound).count();
    (checked.certificates.len() - bounds, bounds)
}

const MUTABLE: &str = include_str!("iterators/mutable_views.rails");
const MUTABLE_STUCK: &str = include_str!("iterators/stuck/mutable_views.rails");
const ITEMS: &str = include_str!("iterators/items.rails");
const ITEMS_STUCK: &str = include_str!("iterators/stuck/items.rails");
const TRAIT: &str = include_str!("iterators/trait.rails");
const TRAIT_STUCK: &str = include_str!("iterators/stuck/trait.rails");
const WALKS: &str = include_str!("iterators/walks.rails");
const WALK_EXPRESSIONS: &str = include_str!("iterators/walk_expressions.rails");
const WALKS_STUCK: &str = include_str!("iterators/stuck/walks.rails");
const TEXT_WALKS: &str = include_str!("iterators/text_walks.rails");
const TEXT_WALKS_STUCK: &str = include_str!("iterators/stuck/text_walks.rails");

#[test]
fn text_walks_yield_scalar_values_and_their_byte_positions_u10() {
    let report = script::check_surface(TEXT_WALKS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (10, 10));
    let program = villanelle_v2::load_surface(TEXT_WALKS).expect("text walks resolve");
    check::check(&program)
        .expect("text walks check")
        .revalidate()
        .expect("replayable text walks");
    let formatted = surface::format(TEXT_WALKS).expect("text walks format");
    assert_eq!(formatted, TEXT_WALKS);
    let core = printed_with_runs(&rails_path("text_walks.rails"), TEXT_WALKS);
    assert_eq!(core.matches("Δ $text_step(").count(), 5, "{core}");
    let reread = script::check(&core);
    assert!(reread.failures.is_empty(), "{}", reread.failures.join("\n"));
    assert_eq!((reread.runs, reread.compared), (10, 10));
}

#[test]
fn text_walks_agree_in_native_code_at_both_widths_u10() {
    let core = printed_with_runs(&rails_path("text_walks.rails"), TEXT_WALKS);
    for width in [32, 64] {
        assert_eq!(verify_native("text walks", &core, width), 10);
    }
}

#[test]
fn text_walks_keep_the_source_borrowed_u10() {
    let report = script::check_surface(TEXT_WALKS_STUCK);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (2, 1));
    let (refused, abstract_refused) = refusals(TEXT_WALKS_STUCK);
    assert_eq!(refused, BTreeMap::from([("replaced".to_owned(), "L3")]));
    assert!(abstract_refused.is_empty());
}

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

/// The checker's verdict on each control of a program, and on each abstract
/// instance in the program of the abstract instances, where it has one: the
/// refused ones and their clauses.
fn refusals(
    source: &str,
) -> (
    BTreeMap<String, &'static str>,
    BTreeMap<String, &'static str>,
) {
    let (program, templates) = villanelle_v2::load_surface_with_templates(source)
        .unwrap_or_else(|error| panic!("{error}"));
    let refused = |program: &villanelle_v2::typed::Program| {
        check::check_each(program)
            .unwrap_or_else(|error| panic!("{error}"))
            .into_iter()
            .filter_map(|(control, error)| error.map(|e| (control, e.clause)))
            .collect::<BTreeMap<_, _>>()
    };
    let mut abstract_refused = templates
        .map(|templates| refused(&templates))
        .unwrap_or_default();
    abstract_refused.retain(|control, _| control.contains('‹'));
    (refused(&program), abstract_refused)
}

/// The trait of the prelude, `iterator` ([U25]): three views implement it,
/// and generic code walks each by value and behind an exclusive borrow, keeps
/// an item across a call of `next`, gives one through the origin of the view,
/// and drops a view. Each generic control is checked once, at an abstract
/// view of the kind `drop` that stands for its parameter, and the runs of its
/// instances end ([U24]). The checker accepts the file whole, the formatter
/// keeps it, and the method form lends its receiver exclusively ([U12]).
#[test]
fn the_trait_of_the_prelude_is_implemented_by_views_and_walked_by_generic_code_u24_u25() {
    let report = script::check_surface(TRAIT);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (13, 13));
    let (program, templates) =
        villanelle_v2::load_surface_with_templates(TRAIT).unwrap_or_else(|error| panic!("{error}"));
    let templates = templates.expect("generic declarations");
    let checked = villanelle_v2::check_with_templates(&program, Some(&templates))
        .unwrap_or_else(|error| panic!("{error}"));
    let certificates: Vec<_> = checked.iter().map(apart_from_bounds).collect();
    assert_eq!(certificates, [(142, 2), (169, 2)]);
    for checked in &checked {
        checked
            .revalidate()
            .unwrap_or_else(|error| panic!("{error}"));
    }
    // Each parameter bound by `iterator` is a view of the kind `drop` in the
    // abstract instance, and no resource.
    for control in ["first", "second", "tally", "unused"] {
        let name = format!("‹{control}.p›");
        let view = templates
            .structs
            .iter()
            .find(|st| st.name == name)
            .unwrap_or_else(|| panic!("no abstract view {name}"));
        assert!(view.is_view, "{name}");
        assert_eq!(view.kind, villanelle_v2::typed::Kind::Drop, "{name}");
        assert!(
            !templates.resources.iter().any(|r| r.name == name),
            "{name}"
        );
        let item = format!("‹{control}.p.item›");
        assert!(templates.resources.iter().any(|r| r.name == item), "{item}");
    }
    assert_eq!(surface::format(TRAIT).expect("formats"), TRAIT);
    let printed = printed_with_runs(&rails_path("trait.rails"), TRAIT);
    assert_eq!(
        printed.matches("Δ iterator⟨cursor⟩.next(&~it)").count(),
        3,
        "{printed}"
    );
}

/// The prelude lists the trait that the crate declares, as the crate writes
/// it.
#[test]
fn the_prelude_lists_the_trait_that_the_crate_declares_u25() {
    let prelude = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/v2/corpus/prelude.txt"
    ))
    .expect("the prelude");
    assert!(
        prelude.contains(&format!("\n{}", surface::ITERATOR_TRAIT)),
        "{prelude}"
    );
}

/// Where generic code over an `iterator` is refused, a run is stuck: a view
/// used after it was moved, refused in the abstract instance by [O2] although
/// the instance of a view of the kind `copy` runs and is accepted, and an
/// item of an instance used after its vector grew, refused in the caller by
/// [L3]. No other control is refused.
#[test]
fn the_checker_refuses_generic_code_over_an_iterator_exactly_where_a_run_is_stuck_o2_l3() {
    let report = script::check_surface(TRAIT_STUCK);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 4);
    assert_eq!(surface::format(TRAIT_STUCK).expect("formats"), TRAIT_STUCK);
    let stuck: BTreeMap<&str, Vec<&str>> = report
        .stuck_in
        .iter()
        .map(|(control, states)| {
            (
                control.as_str(),
                states.iter().map(|state| &state[..5]).collect(),
            )
        })
        .collect();
    assert_eq!(
        stuck,
        BTreeMap::from([("grows", vec!["X4 B1"]), ("twice⟨marked⟩", vec!["X2 E-"])])
    );
    let (refused, abstract_refused) = refusals(TRAIT_STUCK);
    assert_eq!(
        refused,
        BTreeMap::from([
            ("grows".to_string(), "L3"),
            ("twice⟨marked⟩".to_string(), "O2")
        ])
    );
    assert_eq!(
        abstract_refused,
        BTreeMap::from([("twice⟨‹twice.p›⟩".to_string(), "O2")])
    );
}

/// What generic code may do with a value of a parameter bound by `iterator`
/// ([U24]): move it, lend it exclusively, give an item through its origin and
/// drop it; and neither copy, clone nor lend it shared, nor put it in a
/// vector, nor name a field of it, nor lend it from a name that is not
/// mutable. Each case is the controls of `trait.rails` before the first
/// generic one, and one more.
const ABSTRACT_VIEWS: &[(&str, &str, &str)] = &[
    (
        "",
        "",
        "control unused<p: iterator>(source: p) ■ done\n│ ■ done\n╵",
    ),
    (
        "",
        "",
        "control holds<p: iterator>(it: &~p) ■ done │ none\n│ Δ it.next(): found {x} → ■ done │ finished → ■ none\n╵",
    ),
    (
        "O2",
        "`source` may not be available",
        "control twice<p: iterator>(source: p) ■ done\n│ a := source\n│ b := source\n│ ■ done\n╵",
    ),
    (
        "C1",
        "cannot be cloned",
        "control cloned<p: iterator>(source: p) ■ done\n│ a := clone(source)\n│ ■ done\n╵",
    ),
    (
        "W6",
        "may not occur inside another type or borrow",
        "control shared<p: iterator>(source: &p) ■ done\n│ ■ done\n╵",
    ),
    (
        "W6",
        "a vector holds no borrow and no view",
        "control listed<p: iterator>(source: p) ■ done\n│ a := [source]\n│ ■ done\n╵",
    ),
    (
        "C1",
        "has no field `at`",
        "control peek<p: iterator>(source: p) ■ done\n│ a := source.at\n│ ■ done\n╵",
    ),
    (
        "C1",
        "is not a mutable place",
        "control fixed<p: iterator>(source: p) ■ done │ none\n│ Δ source.next(): found {x} → ■ done │ finished → ■ none\n╵",
    ),
];

#[test]
fn generic_code_moves_lends_and_drops_an_abstract_view_and_does_nothing_else_with_it_u24() {
    let declarations = &TRAIT[..TRAIT.find("┄ The view is moved").expect("tally")];
    let mut failures = Vec::new();
    for (clause, message, case) in ABSTRACT_VIEWS {
        let source = format!("{declarations}{case}\n");
        let verdict =
            villanelle_v2::load_surface_with_templates(&source).and_then(|(program, templates)| {
                villanelle_v2::check_with_templates(&program, templates.as_ref())
                    .map(|_| ())
                    .map_err(|error| format!("{error} [{}]", error.clause))
            });
        match (verdict, clause.is_empty()) {
            (Ok(()), true) => {}
            (Err(error), true) => failures.push(format!("{error}, accepted expected:\n{case}")),
            (Ok(()), false) => failures.push(format!("accepted, [{clause}] expected:\n{case}")),
            (Err(error), false) => {
                if !error.contains(&format!("[{clause}]")) || !error.contains(message) {
                    failures.push(format!("{error}, `{message}` [{clause}] expected:\n{case}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// [U25] for the trait of the prelude: no file declares it, only a view
/// struct implements it, an implementation writes its signature, the origin
/// `∈ it.*` included, and gives its type, and a type given for a parameter
/// that it bounds has an implementation.
const TRAIT_REFUSED: &[(&str, &str, &str)] = &[
    (
        "U25",
        "is the trait of the prelude",
        "trait iterator\n│ type item\n╵",
    ),
    (
        "U25",
        "only a view struct implements `iterator`, and `pair` is none",
        "struct pair {values: [u32], at: usize}\n\nimplement iterator for pair\n│ type item := u32\n│ control next(it: &~pair) ■ found {value: &u32 ∈ it.*} │ finished\n│ │ ■ finished\n│ ╵\n╵",
    ),
    (
        "U25",
        "only a view struct implements `iterator`, and `choice` is none",
        "variant choice\n├ one\n└ two\n\nimplement iterator for choice\n│ type item := u32\n│ control next(it: &~choice) ■ found {value: &u32 ∈ it.*} │ finished\n│ │ ■ finished\n│ ╵\n╵",
    ),
    (
        "U25",
        "is in the file that declares the trait or the type",
        "implement iterator for u32\n│ type item := u32\n│ control next(it: &~u32) ■ found {value: &u32 ∈ it.*} │ finished\n│ │ ■ finished\n│ ╵\n╵",
    ),
    (
        "U25",
        "the payload of `found` of `next` has the types (&u32 ∈ parameter 1), and the trait gives (&u32 ∈ parameter 1.*)",
        "implement iterator for cursor\n│ type item := u32\n│ control next(it: &~cursor) ■ found {value: &u32 ∈ it} │ finished\n│ │ ■ finished\n│ ╵\n╵",
    ),
    (
        "U25",
        "gives no type `item` of `iterator`",
        "implement iterator for cursor\n│ control next(it: &~cursor) ■ found {value: &u32 ∈ it.*} │ finished\n│ │ ■ finished\n│ ╵\n╵",
    ),
    (
        "U25",
        "the parameters of `next` have the types",
        "implement iterator for cursor\n│ type item := u32\n│ control next(it: &cursor) ■ found {value: &u32 ∈ it.*} │ finished\n│ │ ■ finished\n│ ╵\n╵",
    ),
    (
        "U25",
        "`cursor` has no implementation of `iterator`",
        "control unused<p: iterator>(source: p) ■ done\n│ ■ done\n╵\n\ncontrol main(values: [u32]) ■ done\n│ c := cursor {&values, 0}\n│ forward unused(c)\n╵",
    ),
];

#[test]
fn each_misuse_of_the_trait_of_the_prelude_is_refused_u25() {
    let declarations = "view struct cursor {values: &[u32], at: usize}\n\n";
    let mut failures = Vec::new();
    for (clause, message, case) in TRAIT_REFUSED {
        let source = format!("{declarations}{case}\n");
        let wanted = format!("[{clause}]");
        match villanelle_v2::load_surface_with_templates(&source) {
            Ok(_) => failures.push(format!("accepted, `{message}` expected:\n{source}")),
            Err(error) if !error.contains(&wanted) || !error.contains(message) => {
                failures.push(format!("{error}, `{message}` {wanted} expected:\n{source}"));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Compiled code runs the instances of generic code over the trait as the
/// oracle does, read back from the core text.
#[test]
fn generic_code_over_an_iterator_runs_in_compiled_code_as_in_the_oracle_u24() {
    let printed = printed_with_runs(&rails_path("trait.rails"), TRAIT);
    let stuck = printed_with_runs(&rails_path("stuck/trait.rails"), TRAIT_STUCK);
    for bits in [32, 64] {
        assert_eq!(verify_native("trait.rails", &printed, bits), 13);
        assert_eq!(verify_native("stuck/trait.rails", &stuck, bits), 2);
    }
}

/// [W6]: a borrow or a view is inside no other type, so neither a vector
/// literal nor `box(…)` holds a view, whether or not a type is written (RC48).
/// Before, both programs were accepted where the type was left to the
/// literal, and each run was stuck (X4 B1): the vector and the box held the
/// view's borrow without its loan, so `push` killed it while it was used.
#[test]
fn a_vector_literal_or_a_box_holds_no_view_w6_rc48() {
    let program = |made: &str| {
        format!(
            "view struct cursor {{values: &[u32], at: usize}}

control stale(v: [u32]) ■ done {{x: u32}}
│ ~w := v
│ c := cursor {{&w, 0}}
│ {made}
│ w.push(7)
│ ? len(a.values) = 0 → ■ done {{0}}
│ ■ done {{a.values[0]}}
╵
"
        )
    };
    for (made, holder) in [
        ("l := [c]\n│ a := l[0]", "a vector"),
        ("a := box(c)", "a box"),
    ] {
        let error = villanelle_v2::load_surface(&program(made)).expect_err(made);
        assert!(
            error.contains(&format!("{holder} holds no borrow and no view"))
                && error.contains("[W6]"),
            "{made}: {error}"
        );
    }
}

/// `∀ x ∈ e` over a view that implements `iterator` ([U10]): a view of the
/// kind `copy` copied, so that it is walked twice and within its own walk, a
/// view of the kind `drop` moved, whose exclusive borrow is free after the
/// walk, an item that leaves the walk through the origin of the view, a body
/// that exits, and generic code that walks a type parameter the trait
/// bounds, checked once at its abstract view. Each walk binds a hidden
/// mutable name before a loop with no parameter, which lends it to the
/// control `next` of the implementation each round. The checker accepts the
/// file whole and the formatter keeps it.
#[test]
fn a_walk_of_an_iterator_lends_a_hidden_copy_of_it_to_next_each_round_u10() {
    let report = script::check_surface(WALKS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (22, 22));
    let (program, templates) =
        villanelle_v2::load_surface_with_templates(WALKS).unwrap_or_else(|error| panic!("{error}"));
    let templates = templates.expect("generic declarations");
    let checked = villanelle_v2::check_with_templates(&program, Some(&templates))
        .unwrap_or_else(|error| panic!("{error}"));
    let certificates: Vec<_> = checked.iter().map(apart_from_bounds).collect();
    assert_eq!(certificates, [(289, 2), (314, 2)]);
    for checked in &checked {
        checked
            .revalidate()
            .unwrap_or_else(|error| panic!("{error}"));
    }
    assert_eq!(surface::format(WALKS).expect("formats"), WALKS);
    let printed = printed_with_runs(&rails_path("walks.rails"), WALKS);
    let lent = |view: &str| {
        printed
            .matches(&format!("Δ iterator⟨{view}⟩.next(&~_v"))
            .count()
    };
    assert_eq!(
        (lent("cursor"), lent("words"), lent("marked")),
        (9, 2, 3),
        "{printed}"
    );
    let loops: Vec<&str> = printed.lines().filter(|line| line.contains('↻')).collect();
    assert_eq!(loops.len(), 14, "{printed}");
    assert!(loops.iter().all(|line| line.ends_with("() {")), "{loops:?}");
    assert!(printed.contains("⊤ ▷ ~_v1 := c\n"), "{printed}");
}

/// A constructor in the header is evaluated as an iterator expression. The
/// item, and both bindings of a vector position, can leave under their own
/// names ([U9], [U10]). The core still refuses ordinary shadowing ([W4])
/// and a conditional whose result would lend the view ([C1]).
#[test]
fn walks_bind_their_named_outputs_and_read_constructed_iterators_u9_u10() {
    let report = script::check_surface(WALK_EXPRESSIONS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (9, 9));
    let program = villanelle_v2::load_surface(WALK_EXPRESSIONS).expect("named outputs resolve");
    check::check(&program)
        .expect("named outputs check")
        .revalidate()
        .expect("valid certificates");
    assert_eq!(surface::format(WALK_EXPRESSIONS).unwrap(), WALK_EXPRESSIONS);

    let plain = "control braced(values: &[u32]) exits done {n: usize} {
    ~n: usize := 0;
    for x in cursor {values, 0} {
        n <- n +| 1;
    }
    c := cursor {values, 1};
    for y in c { n <- n +| 1; }
    exit done {n};
}
//! run braced([3, 5]) => done done {3}
//! run braced([]) => done done {0}

control braced_offset(values: &[u32], skip: bool) exits skipped {n: usize} | all {n: usize} {
    ~n: usize := 0;
    for x in cursor {values, (if skip => 1 | 0)} { n <- n +| 1; }
    delta skip {
        true => { count := if skip => n | 0; exit skipped {count}; },
        false => { count := if skip => 0 | n; exit all {count}; }
    }
}
//! run braced_offset([3, 5], true) => done skipped {1}
//! run braced_offset([3, 5], false) => done all {2}";
    let source = format!("{WALK_EXPRESSIONS}\n{plain}\n");
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (13, 13));
    let plain_program = villanelle_v2::load_surface(&source).expect("plain walk resolves");
    check::check(&plain_program).expect("plain walk checks");

    for (header, expected) in [
        ("∀ x ∈ l", "`x` is bound in two nested bodies [W4]"),
        (
            "∀ y ∈ ? pick → l │ r",
            "a conditional stands where cursor is expected; a conditional lends nothing [C1]",
        ),
    ] {
        let source = format!(
            "{WALK_EXPRESSIONS}\ncontrol bad(values: &[u32], x: u32, pick: bool) ■ done
│ l := cursor {{values, 0}}
│ r := cursor {{values, 1}}
│ {header}
│ ║ ■ done
│ ■ done
╵\n"
        );
        let error = villanelle_v2::load_surface(&source).expect_err(header);
        assert!(error.contains(expected), "{header}: {error}");
    }
}

/// Where a walk of an iterator is refused, a run is stuck: a view of the kind
/// `drop` walked after a walk moved it ([O2]), the vector that a walk lends
/// grown in its body, the vector that it lends exclusively read there, and an
/// item read after its vector grew ([L3]), and the slice in a constructor
/// with an end past its source ([P5]). No other control is refused.
#[test]
fn the_checker_refuses_a_walk_of_an_iterator_exactly_where_a_run_is_stuck_o2_l3() {
    let report = script::check_surface(WALKS_STUCK);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (9, 4));
    assert_eq!(surface::format(WALKS_STUCK).expect("formats"), WALKS_STUCK);
    let stuck: BTreeMap<&str, Vec<&str>> = report
        .stuck_in
        .iter()
        .map(|(control, states)| {
            (
                control.as_str(),
                states.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    // `grows` and `reads` are stuck in the `next` that they call, which keeps
    // its contract, once their body ended the borrow that the walk lends.
    assert_eq!(
        stuck,
        BTreeMap::from([
            ("iterator⟨cursor⟩.next", vec!["X4 B1"]),
            ("iterator⟨marked⟩.next", vec!["X4 B1"]),
            ("kept", vec!["X4 B1"]),
            ("moved", vec!["X2 E-Var"]),
            ("unchecked", vec!["X7 E-Slice"]),
        ])
    );
    let (refused, abstract_refused) = refusals(WALKS_STUCK);
    assert_eq!(
        refused,
        BTreeMap::from([
            ("grows".to_string(), "L3"),
            ("kept".to_string(), "L3"),
            ("moved".to_string(), "O2"),
            ("reads".to_string(), "L3"),
            ("unchecked".to_string(), "P5"),
        ])
    );
    assert!(abstract_refused.is_empty(), "{abstract_refused:?}");
}

/// [U10] for a walk of an iterator: it names one item, takes the iterator by
/// value without the mark `▾`, and walks no borrow of one, in generic code
/// either; a view that implements no `iterator`, and a struct, are walked by
/// no form.
const WALKS_REFUSED: &[(&str, &str)] = &[
    (
        "names one item of an iterator; it gives no position",
        "control f(values: [u32]) ■ done\n│ c := cursor {&values, 0}\n│ ∀ i, x ∈ c\n│ ║ ? x = 0 → ■ done\n│ ■ done\n╵",
    ),
    (
        "walks an iterator by value without `▾`: write `∀ x ∈ c`",
        "control f(values: [u32]) ■ done\n│ c := cursor {&values, 0}\n│ ∀ x ∈ ▾c\n│ ║ ? x = 0 → ■ done\n│ ■ done\n╵",
    ),
    (
        "copies or moves the iterator `e`, and `it` is a borrow of one",
        "control f(it: &~cursor) ■ done\n│ ∀ x ∈ it\n│ ║ ? x = 0 → ■ done\n│ ■ done\n╵",
    ),
    (
        "copies or moves the iterator `e`, and `it` is a borrow of one",
        "control f<p: iterator>(it: &~p) ■ done\n│ ∀ x ∈ it\n│ ║ □ out\n╞═ out: ■ done\n│ ■ done\n╵",
    ),
    (
        "requires a string, a vector, a map or an iterator, found `plain`",
        "view struct plain {values: &[u32], at: usize}\n\ncontrol f(values: [u32]) ■ done\n│ v := plain {&values, 0}\n│ ∀ x ∈ v\n│ ║ ? x = 0 → ■ done\n│ ■ done\n╵",
    ),
    (
        "requires a string, a vector, a map or an iterator, found `pair`",
        "struct pair {a: u32, b: u32}\n\ncontrol f() ■ done\n│ v := pair {1, 2}\n│ ∀ x ∈ v\n│ ║ ? x = 0 → ■ done\n│ ■ done\n╵",
    ),
];

#[test]
fn each_misuse_of_a_walk_of_an_iterator_is_refused_u10() {
    let declarations = "view struct cursor {values: &[u32], at: usize}

implement iterator for cursor
│ type item := u32
│ control next(it: &~cursor) ■ found {value: &u32 ∈ it.*} │ finished
│ │ ? it.at ≥ len(it.values) → ■ finished
│ │ value: &u32 := it.values[it.at]
│ │ it.at ← it.at + 1
│ │ ■ found {value}
│ ╵
╵

";
    let mut failures = Vec::new();
    for (message, case) in WALKS_REFUSED {
        let source = format!("{declarations}{case}\n");
        match villanelle_v2::load_surface_with_templates(&source) {
            Ok(_) => failures.push(format!("accepted, `{message}` expected:\n{source}")),
            Err(error) if !error.contains("[U10]") || !error.contains(message) => {
                failures.push(format!("{error}, `{message}` [U10] expected:\n{source}"));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Compiled code runs the walks of iterators as the oracle does, read back
/// from the core text.
#[test]
fn walks_of_iterators_run_in_compiled_code_as_in_the_oracle_u10() {
    let printed = printed_with_runs(&rails_path("walks.rails"), WALKS);
    let expressions = printed_with_runs(&rails_path("walk_expressions.rails"), WALK_EXPRESSIONS);
    let stuck = printed_with_runs(&rails_path("stuck/walks.rails"), WALKS_STUCK);
    for bits in [32, 64] {
        assert_eq!(verify_native("walks.rails", &printed, bits), 22);
        assert_eq!(
            verify_native("walk_expressions.rails", &expressions, bits),
            9
        );
        assert_eq!(verify_native("stuck/walks.rails", &stuck, bits), 4);
    }
}
