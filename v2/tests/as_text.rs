//! Bytes read as text (the author's choice of 14 December 2026 for the port
//! of phase 8, the second of two views): the built-in operation `as_text`
//! decides whether the bytes of a shared borrow of a vector of `u8` are
//! well-formed UTF-8 and gives a shared borrow of the same bytes read as
//! text, or the length of their longest well-formed prefix ([E-AsText],
//! section 6.1, [L1] of the core; [I7] of the fact logic; [U12] of the
//! surface), in the oracle, the erased semantics, the checker, Rails and
//! compiled code.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::{check, script, surface, text};

#[path = "support/c_host.rs"]
mod c_host;

const CLAUSES: &str = include_str!("as_text/e_as_text.core");
const RAILS: &str = include_str!("as_text/as_text.rails");

#[test]
fn bytes_are_read_as_text_where_they_are_well_formed_e_as_text() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 39);
    // Every run that is not stuck is compared with the erased semantics,
    // which reads the table where the oracle asks the standard library.
    assert_eq!(report.compared, 32);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(stuck, ["X4 B1", "X7 E-Oblige", "X7 E-Slice"]);
    assert_eq!(
        report.rules.get("E-AsText"),
        Some(&44),
        "{:?}",
        report.rules
    );
    // The text is a borrow of its own, made through the borrow of the
    // bytes ([B3]).
    assert_eq!(report.rules.get("B3"), Some(&84), "{:?}", report.rules);
}

#[test]
fn the_core_text_of_as_text_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    assert!(
        first.contains("d : Δ as_text(&xs[a..z]) ▸ text {t} │ invalid {at}"),
        "{first}"
    );
}

/// The controls in which some run is stuck, with the clause of the run's
/// state, are those the checker refuses, by the clause that excludes the
/// state: [P5] for a range of the text that a run cuts inside a scalar,
/// [L3] for a write under the text, which holds the loan of the bytes, and
/// [P1] for a statement that the contract of `as_text` does not give.
#[test]
fn the_checker_refuses_as_text_exactly_where_a_run_is_stuck_p5_l3_p1() {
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
        let clause = match state.as_str() {
            "X7 E-Slice" => "P5",
            "X7 E-Oblige" => "P1",
            _ => "L3",
        };
        expected.insert(control.clone(), clause);
    }
    assert_eq!(
        expected.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "claims_more",
            "claims_prefix",
            "claims_some",
            "part",
            "push_under",
            "read_dead",
            "write_under"
        ]
    );
    assert_eq!(refused, expected);
}

/// A sequence of bytes at a bound of a row of the table of [E-AsText], with
/// the scalar it encodes.
const WELL_FORMED: &[(&[u8], u32)] = &[
    (&[0x00], 0x0),
    (&[0x7F], 0x7F),
    (&[0xC2, 0x80], 0x80),
    (&[0xDF, 0xBF], 0x7FF),
    (&[0xE0, 0xA0, 0x80], 0x800),
    (&[0xE0, 0xBF, 0xBF], 0xFFF),
    (&[0xE1, 0x80, 0x80], 0x1000),
    (&[0xEC, 0xBF, 0xBF], 0xCFFF),
    (&[0xED, 0x80, 0x80], 0xD000),
    (&[0xED, 0x9F, 0xBF], 0xD7FF),
    (&[0xEE, 0x80, 0x80], 0xE000),
    (&[0xEF, 0xBF, 0xBF], 0xFFFF),
    (&[0xF0, 0x90, 0x80, 0x80], 0x10000),
    (&[0xF0, 0xBF, 0xBF, 0xBF], 0x3FFFF),
    (&[0xF1, 0x80, 0x80, 0x80], 0x40000),
    (&[0xF3, 0xBF, 0xBF, 0xBF], 0xFFFFF),
    (&[0xF4, 0x80, 0x80, 0x80], 0x100000),
    (&[0xF4, 0x8F, 0xBF, 0xBF], 0x10FFFF),
];

/// Bytes that begin no sequence of the table: each is just outside a bound
/// of a row, or a row cut short, or has a byte with neither of the two
/// bits where one follows.
const ILL_FORMED: &[&[u8]] = &[
    // A byte that only follows, and the bytes that begin nothing.
    &[0x80],
    &[0xBF],
    &[0xC0, 0x80],
    &[0xC1, 0xBF],
    &[0xF5, 0x80, 0x80, 0x80],
    &[0xF8, 0x88, 0x80, 0x80, 0x80],
    &[0xFE],
    &[0xFF],
    // Two bytes.
    &[0xC2],
    &[0xC2, 0x7F],
    &[0xC2, 0xC0],
    &[0xDF, 0x7F],
    &[0xDF, 0xC0],
    // Three bytes: below U+0800, U+D800 through U+DFFF, and each byte.
    &[0xE0],
    &[0xE0, 0xA0],
    &[0xE0, 0x9F, 0xBF],
    &[0xE0, 0xC0, 0x80],
    &[0xE0, 0xA0, 0x7F],
    &[0xE0, 0xA0, 0xC0],
    &[0xE1, 0x7F, 0x80],
    &[0xE1, 0xC0, 0x80],
    &[0xE1, 0x80, 0x7F],
    &[0xEC, 0x80, 0xC0],
    &[0xED, 0x7F, 0x80],
    &[0xED, 0xA0, 0x80],
    &[0xED, 0xBF, 0xBF],
    &[0xED, 0x9F, 0xC0],
    &[0xEE, 0x7F, 0x80],
    &[0xEF, 0xC0, 0x80],
    &[0xEF, 0xBF, 0x7F],
    &[0xEF, 0xBF],
    // Four bytes: below U+10000, past U+10FFFF, and each byte.
    &[0xF0],
    &[0xF0, 0x90],
    &[0xF0, 0x90, 0x80],
    &[0xF0, 0x8F, 0xBF, 0xBF],
    &[0xF0, 0xC0, 0x80, 0x80],
    &[0xF0, 0x90, 0x7F, 0x80],
    &[0xF0, 0x90, 0x80, 0xC0],
    &[0xF1, 0x7F, 0x80, 0x80],
    &[0xF3, 0xC0, 0x80, 0x80],
    &[0xF1, 0x80, 0xC0, 0x80],
    &[0xF2, 0x80, 0x80, 0x7F],
    &[0xF4, 0x7F, 0x80, 0x80],
    &[0xF4, 0x90, 0x80, 0x80],
    &[0xF4, 0x8F, 0xC0, 0x80],
    &[0xF4, 0x8F, 0xBF, 0x7F],
    // A byte that follows begins with the bits 10. Compiled code tests
    // them by a mask in the second, third and fourth bytes: here each in
    // turn has neither bit, which a byte at a bound above does not show
    // (7F has the second).
    &[0xE1, 0x3F, 0x80],
    &[0xE1, 0x80, 0x3F],
    &[0xF1, 0x3F, 0x80, 0x80],
    &[0xF1, 0x80, 0x3F, 0x80],
    &[0xF1, 0x80, 0x80, 0x3F],
];

/// How many letters stand before and after a sequence: none, and enough
/// that compiled code tests the letters sixteen at a time before it, after
/// it, or both; and, from the row of twenty before on, enough that it
/// tests thirty-two together after the first sixteen: the sequence stands
/// in each of the four words of those thirty-two, at the head of the
/// thirty-two after them, in the second word of the sixteen that are
/// tested once more where fewer than thirty-two are left, and just past
/// what was tested.
const AROUND: &[(usize, usize)] = &[
    (0, 0),
    (1, 0),
    (15, 1),
    (16, 0),
    (17, 20),
    (33, 0),
    (0, 20),
    (20, 28),
    (24, 8),
    (24, 24),
    (32, 0),
    (32, 16),
    (40, 8),
    (48, 0),
    (48, 40),
    (56, 8),
    (64, 0),
];

/// The controls of the clause file with a run of `scalar_at` for each
/// sequence of the table between letters: a well-formed one is found where
/// it stands, with its scalar, and an ill-formed one gives the number of
/// the letters before it, since no letter completes a sequence.
fn table_program() -> (String, usize) {
    let mut source: String = CLAUSES
        .lines()
        .filter(|line| !line.starts_with("//! run"))
        .fold(String::new(), |mut text, line| {
            text.push_str(line);
            text.push('\n');
            text
        });
    let mut runs = 0;
    let listed = |before: usize, sequence: &[u8], after: usize| {
        let bytes: Vec<String> = std::iter::repeat_n(b'x', before)
            .chain(sequence.iter().copied())
            .chain(std::iter::repeat_n(b'z', after))
            .map(|byte| byte.to_string())
            .collect();
        format!("[{}]", bytes.join(", "))
    };
    for &(before, after) in AROUND {
        for &(sequence, scalar) in WELL_FORMED {
            let _ = writeln!(
                source,
                "//! run scalar_at({}, {before}) => done ok {{{}, {scalar}, {}}}",
                listed(before, sequence, after),
                before + sequence.len() + after,
                before + sequence.len()
            );
            runs += 1;
        }
        for sequence in ILL_FORMED {
            let _ = writeln!(
                source,
                "//! run scalar_at({}, {before}) => done bad {{{before}}}",
                listed(before, sequence, after)
            );
            runs += 1;
        }
    }
    // After a scalar of several bytes `at` counts each of its bytes.
    for (bytes, at) in [
        ("[195, 169, 255]", 2),
        ("[240, 159, 166, 138, 226, 130]", 4),
        ("[226, 130, 172, 237, 160, 128]", 3),
    ] {
        let _ = writeln!(source, "//! run scalar_at({bytes}, 0) => done bad {{{at}}}");
        runs += 1;
    }
    (source, runs)
}

/// Every bound of every row of the table of [E-AsText] is accepted with
/// its scalar, and the bytes just outside each bound are refused at the
/// position of the first of them, in the oracle and in the erased
/// semantics, which are compared on every run.
#[test]
fn each_row_of_the_table_is_accepted_and_each_edge_is_refused_where_it_begins() {
    let (source, runs) = table_program();
    assert_eq!(
        runs,
        AROUND.len() * (WELL_FORMED.len() + ILL_FORMED.len()) + 3
    );
    assert_eq!((WELL_FORMED.len(), ILL_FORMED.len()), (18, 51));
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (runs, runs));
}

#[test]
fn as_text_in_rails_reads_checks_and_runs_as_the_core() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let program = villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.certificates.len(), 116);
    assert!(checked.warnings.is_empty(), "{:?}", checked.warnings);
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(
        villanelle_v2::certificate::validate(&text),
        Ok(checked.certificates.len())
    );
    // The formatter keeps the file as it is written: the method form, the
    // call form and a decision that gives a value.
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    for form in [
        "Δ line.as_text()",
        "forward as_text(line)",
        "Δ bytes(line).as_text():",
        "c := Δ as_text(data[1..2]):",
    ] {
        assert!(RAILS.contains(form), "{form}");
    }
}

/// [C1]: `as_text` takes one shared borrow of a vector of `u8`, and gives
/// a text or a position.
const REFUSED: &[(&str, &str)] = &[
    (
        "borrowed place has type [u32], and [u8] is expected",
        "control c() ■ { out }\n⊤ ▷ v : [u32] := [1, 2]\n⊤ ▷ d : Δ as_text(&v) ▸ text {t} │ invalid {at}\n⊤ ▷ ■ out",
    ),
    (
        "borrowed place has type string, and [u8] is expected",
        "control c() ■ { out }\n⊤ ▷ s : string := \"ab\"\n⊤ ▷ d : Δ as_text(&s) ▸ text {t} │ invalid {at}\n⊤ ▷ ■ out",
    ),
    (
        "`as_text` takes 1 argument",
        "control c() ■ { out }\n⊤ ▷ d : Δ as_text() ▸ text {t} │ invalid {at}\n⊤ ▷ ■ out",
    ),
    (
        "`as_text` takes 1 argument",
        "control c() ■ { out }\n⊤ ▷ v : [u8] := [1, 2]\n⊤ ▷ d : Δ as_text(&v, 1) ▸ text {t} │ invalid {at}\n⊤ ▷ ■ out",
    ),
    (
        "expected &[u8], found exclusive borrow",
        "control c() ■ { out }\n⊤ ▷ ~v : [u8] := [1, 2]\n⊤ ▷ d : Δ as_text(&~v) ▸ text {t} │ invalid {at}\n⊤ ▷ ■ out",
    ),
    (
        "a slot of type &[u8] takes `&p` or a name of that type",
        "control c() ■ { out }\n⊤ ▷ v : [u8] := [1, 2]\n⊤ ▷ d : Δ as_text(v) ▸ text {t} │ invalid {at}\n⊤ ▷ ■ out",
    ),
    (
        "`t` has the type string, and [u8] is expected",
        "control c() ■ { out }\n⊤ ▷ v : [u8] := [1, 2]\n⊤ ▷ d : Δ as_text(&v) ▸ text {t} │ invalid {at}\nd.text ▷ w : [u8] := clone(t)\n⊤ ▷ ■ out",
    ),
    (
        "`at` has the type usize, and u8 is expected",
        "control c() ■ { out }\n⊤ ▷ v : [u8] := [1, 2]\n⊤ ▷ d : Δ as_text(&v) ▸ text {t} │ invalid {at}\nd.invalid ▷ w : u8 := at\n⊤ ▷ ■ out",
    ),
];

#[test]
fn each_misuse_of_as_text_is_refused_c1_c2_l4() {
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
    // In Rails the receiver of the method form is a vector of `u8`, and
    // neither form takes more than the bytes.
    for (message, call) in [
        (
            "`as_text` is not a built-in method of `[u32]`",
            "wide.as_text()",
        ),
        ("`as_text` takes 0 arguments", "narrow.as_text(1)"),
        ("`as_text` takes 1 argument", "as_text(narrow, 1)"),
    ] {
        let source = format!(
            "control c() ■ out\n│ wide: [u32] := [1]\n│ narrow: [u8] := [1]\n\
             │ Δ {call}: text │ invalid\n│ ■ out\n╵\n"
        );
        match villanelle_v2::load_surface(&source) {
            Err(error) if error.contains(message) => {}
            other => failures.push(format!("{other:?}, `{message}` expected:\n{source}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));

    // [C2]: a decision lists both alternatives, since the fact logic
    // excludes neither ([I7]); a run that takes the other has no arm.
    let one_arm = "control c(xs : [u8]) ■ { out {n : usize} }\n\
        ⊤ ▷ d : Δ as_text(&xs) ▸ text {t}\n⊤ ▷ ■ out {len(t)}\n\
        //! run c([104]) => done out {1}\n\
        //! run c([255]) => stuck X10 E-Decide\n";
    let report = script::check(one_arm);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    let error = check::check(&villanelle_v2::load(one_arm).expect("resolves"))
        .expect_err("one of two alternatives");
    assert_eq!(error.clause, "C2", "{error}");

    // [L4]: the text holds the loan of the bytes it was read from, and of
    // no other parameter.
    let lends = |origin: &str, bytes: &str| {
        format!(
            "control lend(xs : &[u8], ys : &[u8])\n    \
             ■ {{ text {{t : &string ∈ {origin}}} │ invalid }}\n    \
             ⊤ ▷ d : Δ as_text({bytes}) ▸ text {{value}} │ invalid {{at}}\n    \
             d.text ▷ ■ text {{value}}\n    d.invalid ▷ ■ invalid\n"
        )
    };
    let check_one = |source: &str| check::check(&villanelle_v2::load(source).expect("resolves"));
    assert!(check_one(&lends("xs", "xs")).is_ok());
    assert!(check_one(&lends("ys", "ys")).is_ok());
    let error = check_one(&lends("ys", "xs")).expect_err("the loan of another parameter");
    assert_eq!(error.clause, "L4", "{error}");
    assert!(error.message.contains("origin(xs)"), "{error}");
}

/// The built-in is reached only where the program declares no control of
/// the name: a core program that has one calls it, and in Rails the plain
/// call reaches the control while the method form reaches the built-in
/// ([U12], [U21]).
#[test]
fn a_declared_control_named_as_text_is_called_by_its_name() {
    let core = "control as_text(n : u32) ⊢ n < 9 ■ { text {m : u32} }\n⊤ ▷ ■ text {n + 1}\n\
        control c() ■ { out {n : u32} }\n⊤ ▷ d : Δ as_text(4) ▸ text {m}\n⊤ ▷ ■ out {m}\n\
        //! run c() => done out {5}\n";
    let report = script::check(core);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 1);
    check::check(&villanelle_v2::load(core).expect("resolves"))
        .unwrap_or_else(|error| panic!("{error}"));

    let rails = "control as_text(n: u32) ⊢ n < 9 ■ text {m: u32}\n│ ■ text {n + 1}\n╵\n\n\
        control c() ■ out {n: u32, k: usize}\n\
        │ line: [u8] := [104, 105]\n\
        │ Δ as_text(4): text {m}\n\
        │ Δ line.as_text(): text {value} │ invalid → ■ out {m, 0}\n\
        │ ■ out {m, len(value)}\n╵\n\n\
        //! check\n//! run c() => done out {5, 2}\n";
    let report = script::check_surface(rails);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 1);
}

/// [U16]: no vector of no bytes is `invalid`, since `at` would be less
/// than its length, so the arm is to be marked `⊥`, as `none_in_empty` of
/// the clause file marks it; either alternative can happen for bytes of
/// which nothing is known.
#[test]
fn an_alternative_that_the_lengths_exclude_is_reported_u16() {
    let program = |bind: &str| {
        format!(
            "control c(given: [u8]) ■ ok {{n: usize}}\n{bind}\
             │ Δ xs.as_text(): text {{value}} │ invalid {{at}} → ■ ok {{at}}\n\
             │ ■ ok {{len(value)}}\n╵\n"
        )
    };
    let warnings = |source: &str| {
        check::check(&villanelle_v2::load_surface(source).unwrap())
            .unwrap()
            .warnings
    };
    let reported = warnings(&program("│ xs: [u8] := []\n"));
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert_eq!(reported[0].clause, "U16");
    assert!(
        reported[0]
            .message
            .contains("the alternative `invalid` of `as_text` cannot happen here"),
        "{}",
        reported[0].message
    );
    assert!(warnings(&program("│ xs: [u8] := given\n")).is_empty());
}

/// In compiled code the text is the two words of the bytes that were lent,
/// after `@vn2_utf8_prefix` has read them: every run of the clause file
/// that ends, every run of the table and the run of the Rails file end in
/// compiled code as in the oracle and the erased semantics, at both
/// widths, unoptimized and optimized.
#[test]
fn compiled_code_reads_bytes_as_text_where_they_lie() {
    let (table, runs) = table_program();
    for bits in [32, 64] {
        assert_eq!(verify_native("e_as_text", CLAUSES, bits), 32);
        assert_eq!(verify_native("the table", &table, bits), runs);
        let printed = printed_with_runs(&rails_path("as_text.rails"), RAILS);
        assert_eq!(verify_native("as_text.rails", &printed, bits), 1);
    }
}

/// A C caller lends bytes as `struct vn2_slice` and is given the text as
/// `struct vn2_text_span`, the address of the first byte it lent and the
/// number of the bytes, or the length of the well-formed prefix; a C host
/// is given the text as it is given any. Both widths, unoptimized and
/// optimized.
#[test]
fn a_c_caller_is_given_the_text_of_the_bytes_it_lent() {
    c_host::run(
        &rails_path("to_a_host.rails"),
        include_str!("as_text/host.c"),
        "as_text",
        |_, bits, header, ir| {
            let usize_c = format!("uint{bits}_t");
            for declared in [
                format!(
                    "int32_t vn2_ext_shout(const struct vn2_string * text, {usize_c} *out_0_heard_0);"
                ),
                format!(
                    "int32_t vn2_call_read(const struct vn2_slice * line, struct vn2_text_span *out_0_text_0, {usize_c} *out_1_invalid_0);"
                ),
                format!(
                    "int32_t vn2_call_say(const struct vn2_slice * line, {usize_c} from, {usize_c} *out_0_said_0, {usize_c} *out_1_invalid_0);"
                ),
            ] {
                assert!(header.contains(&declared), "{declared}\n{header}");
            }
            // The validation is one function of the module, and no copy is
            // made of the bytes.
            assert_eq!(
                ir.matches(&format!(
                    "i{bits} @vn2_utf8_prefix(ptr %data, i{bits} %len) nounwind {{"
                ))
                .count(),
                1
            );
            assert!(!ir.contains("@malloc") && !ir.contains("@memcpy"), "{ir}");
        },
    );
}

fn rails_path(name: &str) -> String {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/as_text")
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
