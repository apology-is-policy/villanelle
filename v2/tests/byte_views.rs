//! Byte views (the author's choice of 14 December 2026 for the port of
//! phase 8): `&bytes(p)` is a shared borrow of the text `p` read as the
//! vector of its UTF-8 bytes, of the type `&[u8]` ([E-Bytes], section 6.1,
//! [E-Index], [E-Slice], [C1], [L1] of the core; [I7] and [A3] of the fact
//! logic), in the oracle, the erased semantics, the checker, Rails and
//! compiled code, where a text and its bytes are the same two words.

use std::collections::BTreeMap;

use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::{check, script, surface, text};

#[path = "support/c_host.rs"]
mod c_host;

const CLAUSES: &str = include_str!("byte_views/e_bytes.core");
const RAILS: &str = include_str!("byte_views/byte_views.rails");

#[test]
fn a_byte_view_reads_the_bytes_of_a_text_e_bytes() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 18);
    // Every run that is not stuck is compared with the erased semantics,
    // which encodes each scalar where the oracle takes the stored bytes.
    assert_eq!(report.compared, 13);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(stuck, ["X4 B1", "X7 E-Index", "X7 E-Slice"]);
    assert_eq!(report.rules.get("E-Bytes"), Some(&21), "{:?}", report.rules);
}

#[test]
fn the_core_text_of_a_byte_view_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    assert!(first.contains("b : &[u8] := &bytes(s)"), "{first}");
    assert!(first.contains("&bytes(r.name)"), "{first}");
}

/// The controls in which some run is stuck, with the clause of the run's
/// state, are those the checker refuses, by the clause that excludes the
/// state: [P5] for X7, since the length of a view is the length of its
/// text, and [L3] for X4, since a view is a loan on the text ([L1]).
#[test]
fn the_checker_refuses_a_byte_view_exactly_where_a_run_is_stuck_p5_l3() {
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
        ["assign_under", "move_under", "past_bytes", "past_view"]
    );
    assert_eq!(refused, expected);
}

/// A formula reads a view as a run does: the oracle holds a statement
/// about a byte to the bytes of the text. The checker knows the length of
/// a view and nothing of its bytes ([I7]), so it proves neither statement,
/// the true one included.
#[test]
fn a_formula_reads_the_bytes_and_the_checker_knows_only_their_number_i7() {
    let source = |claim: &str| {
        format!(
            "function is_ascii(xs : &[u8], i : usize) ⊢ i < len(xs) : bool := xs[i] < 128
             control c() ■ {{ out }}
             ⊤ ▷ s : string := \"aé\"
             ⊤ ▷ ⊢ {claim}
             ⊤ ▷ ■ out
             //! run c() => {}
",
            if claim.starts_with('¬') {
                "stuck X7 E-Oblige"
            } else {
                "done out"
            }
        )
    };
    for claim in [
        "is_ascii(&bytes(s), 0) ∧ ¬is_ascii(&bytes(s), 1)",
        "¬is_ascii(&bytes(s), 0)",
    ] {
        let source = source(claim);
        let report = script::check(&source);
        assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
        assert_eq!(report.runs, 1);
        let program = villanelle_v2::load(&source).expect("resolves");
        let error = check::check(&program).expect_err("nothing is known of a byte");
        assert_eq!(error.clause, "P1", "{error}");
    }
}

#[test]
fn byte_views_in_rails_read_check_and_run_as_the_core() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let program = villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.certificates.len(), 115);
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(
        villanelle_v2::certificate::validate(&text),
        Ok(checked.certificates.len())
    );
    // The formatter keeps the file as it is written: a view with the
    // borrow sign and one without it.
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    assert!(RAILS.contains("total(&bytes(line))") && RAILS.contains("starts_with(bytes(line),"));
}

/// [C1]: the bytes of a text end the place of a shared borrow and are part
/// of no other place; their source is a text at a place.
const REFUSED: &[(&str, &str)] = &[
    (
        "a byte view is a shared borrow",
        "control c() ■ { out }\n⊤ ▷ ~s : string := \"ab\"\n⊤ ▷ b : &~[u8] := &~bytes(s)\n⊤ ▷ ■ out",
    ),
    (
        "the bytes of a text stand only in a byte view",
        "control c() ■ { out {w : [u8]} }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ ■ out {bytes(s)}",
    ),
    (
        "the bytes of a text stand only in a byte view",
        "control c() ■ { out {n : usize} }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ ■ out {len(bytes(s))}",
    ),
    (
        "the bytes of a text stand only in a byte view",
        "control c() ■ { out {x : u8} }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ ■ out {bytes(s)[0]}",
    ),
    (
        "the bytes of a text stand only in a byte view",
        "function f(xs : &[u8]) : usize := len(xs)\ncontrol c() ■ { out {n : usize} }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ ■ out {f(bytes(s))}",
    ),
    (
        "`bytes` takes a text",
        "control c() ■ { out }\n⊤ ▷ v : [u8] := [1, 2]\n⊤ ▷ b : &[u8] := &bytes(v)\n⊤ ▷ ■ out",
    ),
    (
        "`bytes` takes one place",
        "control c() ■ { out }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ b : &[u8] := &bytes(s, 1)\n⊤ ▷ ■ out",
    ),
    (
        "expected a place",
        "control c() ■ { out }\n⊤ ▷ b : &[u8] := &bytes(\"ab\")\n⊤ ▷ ■ out",
    ),
    (
        "borrowed place has type [u8], and [u32] is expected",
        "control c() ■ { out }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ b : &[u32] := &bytes(s)\n⊤ ▷ ■ out",
    ),
];

#[test]
fn each_misuse_of_a_byte_view_is_refused_c1() {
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
    // In Rails, an exclusive view and a view bound with no borrow type are
    // refused too.
    let exclusive =
        "control c() ■ out\n│ ~s: string := \"ab\"\n│ b: &~[u8] := ~bytes(s)\n│ ■ out\n╵\n";
    match villanelle_v2::load_surface(exclusive) {
        Err(error) if error.contains("a byte view is a shared borrow") => {}
        other => failures.push(format!("{other:?}, the exclusive view refused expected")),
    }
    let untyped = "control c() ■ out\n│ s: string := \"ab\"\n│ b := bytes(s)\n│ ■ out\n╵\n";
    match villanelle_v2::load_surface(untyped) {
        Err(error) if error.contains("the bytes of a text stand only in a byte view") => {}
        other => failures.push(format!("{other:?}, the untyped view refused expected")),
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `bytes` is read as the view only where the program declares no function
/// of that name: a program that has one calls it, as before.
#[test]
fn a_declared_function_named_bytes_is_called() {
    let source = "function bytes(n : u32) : u32 := n + 1\n\
        control c() ■ { out {n : u32} }\n⊤ ▷ ■ out {bytes(4)}\n\
        //! run c() => done out {5}\n";
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 1);
    let lent = "function bytes(n : u32) : u32 := n + 1\n\
        control c() ■ { out }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ b : &[u8] := &bytes(s)\n⊤ ▷ ■ out\n";
    let error = villanelle_v2::load(lent).expect_err("the function hides the view");
    assert!(error.contains("expected a place"), "{error}");
}

/// A generic function named `bytes` is called as any function of the name
/// is, and hides the view. The reader took its calls for the view until
/// 15 December 2026 and refused them: it asked only for a function with no
/// type parameter.
#[test]
fn a_generic_function_named_bytes_is_called() {
    let declared = "function bytes<t>(x: &[t]): usize := len(x)\n\n";
    let source = format!(
        "{declared}control c() ■ out {{a: usize, b: usize}}\n│ xs: [u32] := [4, 5]\n\
         │ ys: [bool] := [true]\n│ ■ out {{bytes(xs), bytes(ys)}}\n╵\n\n\
         //! run c() => done out {{2, 1}}\n"
    );
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let lent = format!(
        "{declared}control c() ■ out\n│ s: string := \"ab\"\n│ b: &[u8] := &bytes(s)\n│ ■ out\n╵\n"
    );
    let error = villanelle_v2::load_surface(&lent).expect_err("the function hides the view");
    assert!(error.contains("expected a place"), "{error}");
}

/// In Rails a declared control of the name is what `bytes(a)` names: a bind
/// decides it ([U6]), and it does not stand in an argument, where no
/// control is called. `&bytes(p)` is the view there, as in the core.
#[test]
fn a_declared_control_named_bytes_hides_the_bare_view_in_rails() {
    let program = |argument: &str| {
        format!(
            "control total(xs: &[u8]) ■ sum {{n: usize}}\n│ ■ sum {{len(xs)}}\n╵\n\n\
             control bytes(s: &string) ■ made {{v: [u8]}}\n│ ■ made {{[1, 2, 3, 4, 5]}}\n╵\n\n\
             control c() ■ ok {{n: usize, m: usize}}\n\
             │ line: string := \"put\"\n\
             │ Δ total({argument}): sum {{n}}\n\
             │ v: [u8] := bytes(line)\n\
             │ ■ ok {{n, len(v)}}\n╵\n\n\
             //! run c() => done ok {{3, 5}}\n"
        )
    };
    let report = script::check_surface(&program("&bytes(line)"));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 1);
    let error = villanelle_v2::load_surface(&program("bytes(line)"))
        .expect_err("a control is not called in an argument");
    assert!(
        error.contains("the bytes of a text stand only in a byte view `&bytes(p)`"),
        "{error}"
    );
}

/// In compiled code a text and a vector have their data and their length
/// in the same two words, so a byte view is those of the text: every run
/// of the clause file that ends, and of the Rails file, ends in compiled
/// code as in the oracle and the erased semantics, at both widths,
/// unoptimized and optimized.
#[test]
fn compiled_code_reads_the_bytes_of_a_text_where_they_are() {
    for bits in [32, 64] {
        assert_eq!(verify_native("e_bytes", CLAUSES, bits), 13);
        let printed = printed_with_runs(&rails_path("byte_views.rails"), RAILS);
        assert_eq!(verify_native("byte_views.rails", &printed, bits), 1);
    }
}

/// A C host is given a byte view as `struct vn2_slice`, the address of the
/// first byte of the text and the number of its bytes, and a C caller is
/// given one back that points into the text it lent. Both widths,
/// unoptimized and optimized.
#[test]
fn a_c_host_takes_a_byte_view_as_the_data_and_length_of_the_text() {
    c_host::run(
        &rails_path("to_a_host.rails"),
        include_str!("byte_views/host.c"),
        "byte_views",
        |_, bits, header, _| {
            let usize_c = format!("uint{bits}_t");
            for declared in [
                "int32_t vn2_ext_checksum(const struct vn2_slice * xs, uint64_t *out_0_sum_0);"
                    .to_string(),
                "int32_t vn2_call_of(const struct vn2_string * s, struct vn2_slice *out_0_view_0);"
                    .to_string(),
                format!(
                    "int32_t vn2_call_sums(const struct vn2_string * s, {usize_c} from, uint64_t *out_0_ok_0, uint64_t *out_0_ok_1);"
                ),
            ] {
                assert!(header.contains(&declared), "{declared}\n{header}");
            }
        },
    );
}

fn rails_path(name: &str) -> String {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/byte_views")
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
/// of the run, and asks that the three agree, events and all; gives the
/// number of runs.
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
