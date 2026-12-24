//! Slices (phase 5, the author's choice of 10 December 2026): `&p[e₁..e₂]`
//! is a shared borrow of part of a vector, of the type `&[τ]` ([E-Slice],
//! section 6.1, [E-Index], [C1], [P5], [L1] of the core; [I7] of the fact
//! logic), in the oracle, the erased semantics, the checker, Rails and
//! compiled code, which passes a shared borrow of a vector as its data and
//! its length (review RB23).

use std::collections::BTreeMap;

use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::{check, codegen, script, surface, text};

/// The certificates of a program, and beside them those of the bounds of
/// numbers that several histories give (RC64).
fn apart_from_bounds(checked: &villanelle_v2::check::CheckedProgram) -> (usize, usize) {
    let is_bound = |proved: &&villanelle_v2::check::Proved| proved.clause == "I1";
    let bounds = checked.certificates.iter().filter(is_bound).count();
    (checked.certificates.len() - bounds, bounds)
}

const CLAUSES: &str = include_str!("slices/e_slice.core");
const RAILS: &str = include_str!("slices/slices.rails");
const CHECKED: &str = include_str!("slices/checked_slices.core");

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
/// place. Its source is a vector or a string.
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
        "a slice is taken of a vector or string",
        "control c() ■ { out }\n⊤ ▷ v : bool := true\n⊤ ▷ s : &bool := &v[0..1]\n⊤ ▷ ■ out",
    ),
    (
        "a slice is a shared borrow",
        "control c() ■ { out }\n⊤ ▷ ~s : string := \"ab\"\n⊤ ▷ x : &~string := &~s[0..1]\n⊤ ▷ ■ out",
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

/// Compiled code passes a shared borrow of a vector as its data and its
/// length (the author's choice of 10 December 2026, review RB23): every run
/// of the clause file that ends, and of the Rails file, ends in compiled
/// code as in the oracle and the erased semantics, at both widths,
/// unoptimized and optimized.
/// `checked_slices.core` goes through each way in which compiled code holds,
/// passes or reads a slice: a vector that a push has grown, functions, a
/// field of a view, a payload, the
/// entry's argument and payload, a loop and a recursive control on a slice
/// that shortens, the values and keys of a map, a vector field lent by a
/// decision through a borrow, a field, an element, a box and an empty
/// vector, a host that lends from the slice it is given and one that lends
/// it back, with the events of their calls, and members of a set. The
/// checker accepts it whole.
#[test]
fn compiled_code_runs_a_slice_as_its_data_and_length_rb23() {
    let program = villanelle_v2::load(CHECKED).expect("resolves");
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(apart_from_bounds(&checked), (197, 2));
    for bits in [32, 64] {
        assert_eq!(verify_native("e_slice", CLAUSES, bits), 9);
        assert_eq!(verify_native("checked_slices", CHECKED, bits), 15);
        let printed = printed_with_runs(&rails_path("slices.rails"), RAILS);
        assert_eq!(verify_native("slices.rails", &printed, bits), 1);
    }
}

const FLOATS: &str = include_str!("slices/float_slices.core");

/// Slices of vectors of `f64` and `f32`: an element read through a slice,
/// given to a function, summed, cloned and doubled in `f32`, and an empty
/// slice. The checker accepts the file and the kernel validates its
/// certificates; each run, with −0.0, NaN from ∞ − ∞ and an `f32` product
/// that overflows among them, ends in compiled code at both widths, -O0 and
/// -O2, as the oracle and the erased semantics end it.
#[test]
fn compiled_code_reads_slices_of_floats_as_the_oracle_does() {
    let report = script::check(FLOATS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (7, 7));
    let program = villanelle_v2::load(FLOATS).expect("resolves");
    check::check(&program)
        .unwrap_or_else(|error| panic!("{error}"))
        .revalidate()
        .expect("certificates replay");
    for bits in [32, 64] {
        assert_eq!(verify_native("float_slices", FLOATS, bits), 7);
    }
}

/// A C host gives compiled code slices and takes one back (review RB23): the
/// header declares `struct vn2_slice`, the data and the length of what a
/// slice borrows, which the C interface passes at its address as it does
/// any aggregate, and which a field of a view holds; a host control is given
/// one and lends an element of it. Both widths, unoptimized and optimized.
#[test]
fn a_c_host_gives_and_takes_slices_as_their_data_and_length_rb23() {
    let program = villanelle_v2::load(include_str!("slices/to_a_host.core"))
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(check::check(&program).is_ok());
    let directory = std::env::temp_dir().join(format!("vn2-slices-host-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("host.c"), include_str!("slices_host.c")).expect("written");
    let expected = "middle 0 4 6 5 8 within\nat 0 7\npicked 0 9\npicked 0 7\n";
    for bits in [64, 32] {
        let header = codegen::emit_c_header(&program, bits);
        let usize_c = if bits == 32 { "uint32_t" } else { "uint64_t" };
        for declared in [
            format!("typedef struct vn2_slice {{ const void *data; {usize_c} len; }} vn2_slice;"),
            format!(
                "typedef struct vn2_struct_window {{ struct vn2_slice items; {usize_c} start; }} vn2_struct_window;"
            ),
            format!(
                "int32_t vn2_call_middle(const struct vn2_slice * xs, struct vn2_slice *out_0_part_0, {usize_c} *out_0_part_1);"
            ),
            "int32_t vn2_ext_pick(const struct vn2_slice * xs, const uint32_t **out_0_one_0);"
                .to_string(),
        ] {
            assert!(header.contains(&declared), "{declared}\n{header}");
        }
        std::fs::write(directory.join("module.h"), header).expect("written");
        let ir = codegen::emit_llvm(&program, bits).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(directory.join("module.ll"), ir).expect("written");
        for level in ["-O0", "-O2"] {
            let binary = directory.join(format!("slices_{bits}{level}"));
            let built = std::process::Command::new("clang")
                .current_dir(&directory)
                .args([level, "-Wno-override-module", "-x", "ir", "module.ll"])
                .args([
                    "-x", "c", "-std=c11", "-Wall", "-Wextra", "-Werror", "host.c",
                ])
                .args(["-I.", "-o"])
                .arg(&binary)
                .output()
                .expect("clang runs");
            assert!(
                built.status.success(),
                "{bits} bits {level}: {}",
                String::from_utf8_lossy(&built.stderr)
            );
            let ran = std::process::Command::new(&binary)
                .output()
                .expect("it runs");
            assert!(ran.status.success(), "{bits} bits {level}: {ran:?}");
            assert_eq!(
                String::from_utf8_lossy(&ran.stdout),
                expected,
                "{bits} bits {level}"
            );
        }
    }
    std::fs::remove_dir_all(&directory).expect("removed");
}

fn rails_path(name: &str) -> String {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/slices")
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

const FOR_EACH: &str = include_str!("slices/for_each.rails");
const FOR_EACH_BOUNDS: &str = include_str!("slices/stuck/for_each_bounds.rails");

/// The forms of `∀` ([U10], the author's choice of 10 December 2026): the
/// positions of a vector, the entries of a map in the order of their keys
/// (through a borrow of either mode and in a local map), the elements of a
/// vector by value (strings, and resources that each iteration closes),
/// and ranges of integers (from an expression, signed, of literals alone,
/// empty, nested). The checker accepts the file whole, the formatter keeps
/// it, and the word forms of the headers read as the glyphs.
#[test]
fn each_form_of_for_each_reads_checks_and_runs_as_the_core_u10() {
    let report = script::check_surface(FOR_EACH);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (23, 23));
    let program = villanelle_v2::load_surface(FOR_EACH).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(apart_from_bounds(&checked), (313, 4));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(
        villanelle_v2::certificate::validate(&text),
        Ok(checked.certificates.len())
    );
    assert_eq!(surface::format(FOR_EACH).expect("formats"), FOR_EACH);
    let words: String = FOR_EACH
        .lines()
        .map(|line| match line.find('∀') {
            Some(at) if !line.starts_with('┄') => format!(
                "{}{}",
                &line[..at],
                line[at..]
                    .replacen('∀', "for", 1)
                    .replacen(" ∈ ", " in ", 1)
                    .replacen('▾', "move ", 1)
            ),
            _ => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert!(words.contains("for token in move tickets") && words.contains("for i in 0..n"));
    assert_eq!(surface::format(&words).expect("formats"), FOR_EACH);
}

/// What each form lets the checker know ([U10]): `a ≤ i < b` in the body of
/// a range, the index of a walk of a map within the map ([P2] where the body
/// removes an entry), the elements a walk by value has not taken, which it
/// owns ([O5] where it leaves with resources among them), and the vector,
/// which it has moved ([O2]). The controls in which a run is stuck are those
/// the checker refuses, by the clause that excludes the state of the run.
#[test]
fn the_checker_refuses_a_form_of_for_each_exactly_where_a_run_is_stuck_u10() {
    let report = script::check_surface(FOR_EACH_BOUNDS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 13);
    assert_eq!(
        surface::format(FOR_EACH_BOUNDS).expect("formats"),
        FOR_EACH_BOUNDS
    );
    let program =
        villanelle_v2::load_surface(FOR_EACH_BOUNDS).unwrap_or_else(|error| panic!("{error}"));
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
        "X7 E-Index" | "X7 E-Arith" => "P5",
        "X7 E-Again" => "P2",
        "X5 E-Scope" => "O5",
        "X2 E-Var" => "O2",
        other => panic!("no clause for {other}"),
    };
    let expected: BTreeMap<String, &str> = stuck
        .iter()
        .map(|(control, state)| (control.clone(), excluded(state)))
        .collect();
    assert_eq!(
        stuck.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "below_start",
            "leaves_the_rest",
            "past_end",
            "read_after",
            "shrinks"
        ]
    );
    assert_eq!(refused, expected);
}

/// [U10]: the names of a `∀` and its collection agree: one name for the
/// elements of a vector or for a range, two for positions or entries; a
/// walk by value takes a vector; a range is of integers of one type.
const FOR_EACH_REFUSED: &[(&str, &str)] = &[
    ("names a key and a value", "table: &u16 ⇀ u32|∀ key ∈ table"),
    (
        "by value, found `u16 ⇀ u32`",
        "table: u16 ⇀ u32|∀ key ∈ ▾table",
    ),
    ("it gives no position", "values: [u32]|∀ i, value ∈ ▾values"),
    (
        "by value, found `&[u32]`",
        "values: &[u32]|∀ value ∈ ▾values",
    ),
    ("names one integer", "n: u32|∀ i, j ∈ 0..n"),
    ("not `u8` and `u16`", "low: u8, high: u16|∀ i ∈ low..high"),
    ("`flag` is `bool`", "flag: bool|∀ i ∈ 0..flag"),
    ("`0.5` is a float", "n: u32|∀ i ∈ 0.5..n"),
    (
        "requires a string, a vector, a map or an iterator, found `u32`",
        "n: u32|∀ i ∈ n",
    ),
    ("`∈`", "table: &u16 ⇀ u32|∀ a, b, c ∈ table"),
];

#[test]
fn each_misuse_of_a_form_of_for_each_is_refused_u10() {
    let mut failures = Vec::new();
    for (message, case) in FOR_EACH_REFUSED {
        let (parameters, header) = case.split_once('|').expect("a case");
        let source =
            format!("control c({parameters}) ■ done\n│ {header}\n│ ║ ■ done\n│ ■ done\n╵\n");
        match villanelle_v2::load_surface(&source) {
            Ok(_) => failures.push(format!("accepted, `{message}` expected:\n{source}")),
            Err(error) if !error.contains("[U10]") || !error.contains(message) => {
                failures.push(format!("{error}, `{message}` [U10] expected:\n{source}"));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The forms of `∀` elaborate into loops of the core, which compiled code
/// runs as the oracle and the erased semantics do: every run of both files
/// that ends, at both widths, unoptimized and optimized.
#[test]
fn the_forms_of_for_each_run_in_compiled_code_as_in_the_oracle_u10() {
    for bits in [32, 64] {
        let printed = printed_with_runs(&rails_path("for_each.rails"), FOR_EACH);
        assert_eq!(verify_native("for_each.rails", &printed, bits), 23);
        let printed =
            printed_with_runs(&rails_path("stuck/for_each_bounds.rails"), FOR_EACH_BOUNDS);
        assert_eq!(verify_native("for_each_bounds.rails", &printed, bits), 8);
    }
}
