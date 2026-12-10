//! Slices (phase 5, the author's choice of 10 December 2026): `&p[e₁..e₂]`
//! is a shared borrow of part of a vector, of the type `&[τ]` ([E-Slice],
//! section 6.1, [E-Index], [C1], [P5], [L1] of the core; [I7] of the fact
//! logic), in the oracle, the erased semantics, the checker and Rails.
//! Compiled code refuses a slice by a stand-in until a shared borrow of a
//! vector is passed as its data and its length (review RB23).

use std::collections::BTreeMap;

use villanelle_v2::{check, codegen, script, surface, text};

const CLAUSES: &str = include_str!("slices/e_slice.core");
const RAILS: &str = include_str!("slices/slices.rails");

#[test]
fn a_slice_is_a_borrow_of_a_range_of_the_vector_e_slice() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 15);
    // Every run that is not stuck is compared with the erased semantics.
    assert_eq!(report.compared, 9);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(stuck, ["X4 B1", "X7 E-Index", "X7 E-Slice"]);
}

#[test]
fn the_core_text_of_a_slice_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    assert!(first.contains("&xs[1..len(xs) - 1]"), "{first}");
    assert!(first.contains("&s[1..3]"), "{first}");
}

/// The controls in which some run is stuck, with the clause of the run's
/// state, are those the checker refuses, by the clause that excludes the
/// state ([P5] for X7, [L3] for X4); `write_outside` asks more, since the
/// loan of a slice covers every element of its vector ([L1]).
#[test]
fn the_checker_refuses_a_slice_exactly_where_a_run_is_stuck_p5_l3() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    let program = villanelle_v2::load(CLAUSES).expect("resolves");
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    let refused: BTreeMap<String, &str> = verdicts
        .iter()
        .filter_map(|(control, error)| error.as_ref().map(|e| (control.clone(), e.clause)))
        .collect();
    let mut expected: BTreeMap<String, &str> = BTreeMap::new();
    for (control, states) in &report.stuck_in {
        let state = states.iter().next().expect("a state");
        let clause = if state.starts_with("X7") { "P5" } else { "L3" };
        expected.insert(control.clone(), clause);
    }
    assert_eq!(
        expected.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "bounded",
            "past_outer",
            "past_slice",
            "push_under",
            "write_inside"
        ]
    );
    expected.insert("write_outside".to_string(), "L3");
    assert_eq!(refused, expected);
}

#[test]
fn slices_in_rails_read_check_and_run_as_the_core() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let program = villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(
        villanelle_v2::certificate::validate(&text),
        Ok(checked.certificates.len())
    );
    // The formatter keeps the file as it is written, and writes a range
    // as `..` whichever of `..` and `…` was read.
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    let glyphs = RAILS.replace("v[1..3]", "v[1…3]");
    assert_eq!(surface::format(&glyphs).expect("formats"), RAILS);
}

/// [C1]: a range ends the place of a shared borrow and is part of no other
/// place, and the place it is taken of is a vector.
const REFUSED: &[(&str, &str)] = &[
    (
        "a slice is a shared borrow",
        "control c() ■ { out }\n⊤ ▷ ~v : [u32] := [1, 2]\n⊤ ▷ s : &~[u32] := &~v[0..1]\n⊤ ▷ ■ out",
    ),
    (
        "a range stands only in a slice",
        "control c() ■ { out {w : [u32]} }\n⊤ ▷ v : [u32] := [1, 2]\n⊤ ▷ ■ out {v[0..1]}",
    ),
    (
        "a slice is taken of a vector",
        "control c() ■ { out }\n⊤ ▷ v : string := \"ab\"\n⊤ ▷ s : &string := &v[0..1]\n⊤ ▷ ■ out",
    ),
    (
        "a range stands only in a slice",
        "control c() ■ { out {n : usize} }\n⊤ ▷ v : [u32] := [1, 2]\n⊤ ▷ ■ out {len(v[0..1])}",
    ),
    (
        "a range stands only in a slice",
        "function f(xs : &[u32]) : usize := len(xs)\ncontrol c() ■ { out {n : usize} }\n⊤ ▷ v : [u32] := [1, 2]\n⊤ ▷ ■ out {f(v[0..1])}",
    ),
    (
        "usize",
        "control c() ■ { out }\n⊤ ▷ v : [u32] := [1, 2]\n⊤ ▷ s : &[u32] := &v[true..1]\n⊤ ▷ ■ out",
    ),
];

#[test]
fn each_misuse_of_a_slice_is_refused_c1() {
    let mut failures = Vec::new();
    for (message, source) in REFUSED {
        match villanelle_v2::load(source) {
            Ok(_) => failures.push(format!("accepted, `{message}` expected:\n{source}")),
            Err(error) if !error.contains("[C1]") || !error.contains(message) => {
                failures.push(format!("{error}, `{message}` [C1] expected:\n{source}"));
            }
            Err(_) => {}
        }
    }
    // In Rails, an exclusive slice is refused too.
    let rails = "control c() ■ out\n│ ~v: [u32] := [1, 2]\n│ s: &~[u32] := ~v[0..1]\n│ ■ out\n╵\n";
    match villanelle_v2::load_surface(rails) {
        Err(error) if error.contains("a slice is a shared borrow") => {}
        other => failures.push(format!("{other:?}, the exclusive slice refused expected")),
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// STAND-IN (review RB23): compiled code refuses a program that makes a
/// slice, in the program, the harness and the C interface alike.
#[test]
fn compiled_code_refuses_a_slice_for_now_rb23() {
    let program = villanelle_v2::load(CLAUSES).expect("resolves");
    let error = codegen::emit_llvm(&program, 64).expect_err("refused");
    assert!(error.contains("no slices yet"), "{error}");
    let error = codegen::check_c_names(&program).expect_err("refused");
    assert!(error.contains("no slices yet"), "{error}");
    // A program without one compiles as before.
    let plain = "control c() ■ { out {n : usize} }\n⊤ ▷ v : [u32] := [1, 2]\n⊤ ▷ s : &[u32] := &v\n⊤ ▷ ■ out {len(s)}";
    let program = villanelle_v2::load(plain).expect("resolves");
    assert!(codegen::emit_llvm(&program, 64).is_ok());
}
