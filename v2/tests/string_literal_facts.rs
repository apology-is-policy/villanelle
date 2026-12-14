//! What the fact logic knows of a string literal ([A3], [J3]): its length in
//! bytes, and at a numeral whether a scalar begins there. The literal of
//! these tests is `aß€🦊z`: one, two, three, four and one byte, eleven in
//! all and five scalars, with boundaries at 0, 1, 3, 6, 10 and 11.
use villanelle_v2::{certificate, check, script};

/// The program is stuck in the oracle in the way its directive says, and the
/// checker refuses it by `clause`.
fn stuck_and_rejected(clause: &str, source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && !report.stuck.is_empty(),
        "[{clause}] the oracle does not find the program stuck: {:?}\n{source}",
        report.failures
    );
    match check::check(&villanelle_v2::load(source).unwrap()) {
        Ok(_) => panic!("[{clause}] expected rejection, but accepted:\n{source}"),
        Err(error) => assert_eq!(error.clause, clause, "{error}\n{source}"),
    }
}

/// The program runs to its end in the oracle, as its directive says, and the
/// checker accepts it with certificates that the kernel validates, as given
/// and read back from their text.
fn done_and_accepted(clause: &str, source: &str) -> String {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "[{clause}] the oracle does not run the program to its end: {:?}\n{source}",
        report.failures
    );
    assert_eq!(report.runs, report.compared, "[{clause}]\n{source}");
    let checked = check::check(&villanelle_v2::load(source).unwrap())
        .unwrap_or_else(|error| panic!("[{clause}] expected acceptance, got: {error}\n{source}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("[{clause}] the kernel rejected {error}"));
    let text = checked.certificate_text().unwrap();
    assert_eq!(
        certificate::validate(&text).unwrap(),
        checked.certificates.len(),
        "[{clause}]"
    );
    text
}

#[test]
fn a_string_literal_has_the_length_of_its_bytes_a3() {
    done_and_accepted(
        "A3",
        "control measured() ■ { done {} }
    ⊤ ▷ ⊢ len(\"aß€🦊z\") = 11 ∧ len(\"\") = 0
    ⊤ ▷ ■ done {}

control named() ■ { done {n : usize} ⇐ n = 11 }
    ⊤ ▷ s : string := \"aß€🦊z\"
    ⊤ ▷ ■ done {len(s)}

//! run measured() => done done {}
//! run named() => done done {11}
",
    );
    // Five is the number of its scalars.
    stuck_and_rejected(
        "P1",
        "control measured() ■ { done {} }
    ⊤ ▷ ⊢ len(\"aß€🦊z\") = 5
    ⊤ ▷ ■ done {}
//! run measured() => stuck X7 E-Oblige
",
    );
    // A string that is no literal has the length it is given.
    stuck_and_rejected(
        "P1",
        "control measured(s : &string) ■ { done {} }
    ⊤ ▷ ⊢ len(s) = 11
    ⊤ ▷ ■ done {}
//! run measured(\"abc\") => stuck X7 E-Oblige
",
    );
}

#[test]
fn at_a_numeral_the_boundaries_of_a_string_literal_are_known_a3() {
    let text = done_and_accepted(
        "A3",
        "control answers() ■ { done {} }
    ⊤ ▷ ⊢ is_scalar_boundary(\"aß€🦊z\", 1) ∧ ¬is_scalar_boundary(\"aß€🦊z\", 2)
    ⊤ ▷ ⊢ is_scalar_boundary(\"aß€🦊z\", 3) ∧ ¬is_scalar_boundary(\"aß€🦊z\", 4)
    ⊤ ▷ ⊢ ¬is_scalar_boundary(\"aß€🦊z\", 5) ∧ is_scalar_boundary(\"aß€🦊z\", 6)
    ⊤ ▷ ⊢ ¬is_scalar_boundary(\"aß€🦊z\", 9) ∧ is_scalar_boundary(\"aß€🦊z\", 10)
    ⊤ ▷ ⊢ is_scalar_boundary(\"aß€🦊z\", 0) ∧ is_scalar_boundary(\"aß€🦊z\", 11)
    ⊤ ▷ ⊢ ¬is_scalar_boundary(\"aß€🦊z\", 12)
    ⊤ ▷ ■ done {}
//! run answers() => done done {}
",
    );
    // The answers are instances that the kernel computes from the literal
    // in the certificate, not constants of the checker.
    assert!(text.contains("scalar-boundary"), "{text}");
    for wrong in [
        "is_scalar_boundary(\"aß€🦊z\", 2)",
        "¬is_scalar_boundary(\"aß€🦊z\", 3)",
        "is_scalar_boundary(\"aß€🦊z\", 9)",
        "¬is_scalar_boundary(\"aß€🦊z\", 11)",
        "is_scalar_boundary(\"aß€🦊z\", 12)",
    ] {
        stuck_and_rejected(
            "P1",
            &format!(
                "control answers() ■ {{ done {{}} }}
    ⊤ ▷ ⊢ {wrong}
    ⊤ ▷ ■ done {{}}
//! run answers() => stuck X7 E-Oblige
"
            ),
        );
    }
    // A position that is no numeral has no answer from the literal.
    stuck_and_rejected(
        "P1",
        "control anywhere(i : usize) ⊢ 0 < i ∧ i < 11 ■ { done {} }
    ⊤ ▷ ⊢ is_scalar_boundary(\"aß€🦊z\", i)
    ⊤ ▷ ■ done {}
//! run anywhere(2) => stuck X7 E-Oblige
",
    );
}

#[test]
fn a_text_range_of_a_literal_at_numerals_is_proved_a3_p5() {
    // The literal is bound to a name, which a slice needs, and the name has
    // the literal's answers by [S5]. A position may be a name of a numeral.
    done_and_accepted(
        "P5",
        "control middle() ■ { got {v : string} }
    ⊤ ▷ s : string := \"aß€🦊z\"
    ⊤ ▷ v : &string := &s[1..6]
    ⊤ ▷ ■ got {clone(v)}

control whole() ■ { got {v : string} }
    ⊤ ▷ s : string := \"aß€🦊z\"
    ⊤ ▷ v : &string := &s[0..11]
    ⊤ ▷ ■ got {clone(v)}

control by_name() ■ { got {v : string} }
    ⊤ ▷ s : string := \"aß€🦊z\"
    ⊤ ▷ from : usize := 3
    ⊤ ▷ to : usize := from + 3
    ⊤ ▷ v : &string := &s[from..to]
    ⊤ ▷ ■ got {clone(v)}

control one_of_two() ■ { got {v : string} }
    ⊤ ▷ other : string := \"a🦊🦊zz\"
    ⊤ ▷ s : string := \"aß€🦊z\"
    ⊤ ▷ v : &string := &s[1..6]
    ⊤ ▷ w : &string := &other[1..5]
    ⊤ ▷ ■ got {clone(v)}

//! run middle() => done got {\"ß€\"}
//! run whole() => done got {\"aß€🦊z\"}
//! run by_name() => done got {\"€\"}
//! run one_of_two() => done got {\"ß€\"}
",
    );
    for (from, to) in [(1, 2), (4, 6), (6, 12), (2, 3)] {
        stuck_and_rejected(
            "P5",
            &format!(
                "control middle() ■ {{ got {{v : string}} }}
    ⊤ ▷ s : string := \"aß€🦊z\"
    ⊤ ▷ v : &string := &s[{from}..{to}]
    ⊤ ▷ ■ got {{clone(v)}}
//! run middle() => stuck X7 E-Slice
"
            ),
        );
    }
    // Another literal of the same length has its own boundaries: one and
    // six are boundaries of `aß€🦊z`, and six is inside the second fox.
    stuck_and_rejected(
        "P5",
        "control middle() ■ { got {v : string} }
    ⊤ ▷ t : string := \"aß€🦊z\"
    ⊤ ▷ s : string := \"a🦊🦊zz\"
    ⊤ ▷ v : &string := &s[1..6]
    ⊤ ▷ ■ got {clone(v)}
//! run middle() => stuck X7 E-Slice
",
    );
    // A text of the same length that is no literal has none.
    stuck_and_rejected(
        "P5",
        "control middle(s : &string) ⊢ len(s) = 11 ■ { got {v : string} }
    ⊤ ▷ v : &string := &s[1..6]
    ⊤ ▷ ■ got {clone(v)}
//! run middle(\"a🦊🦊zz\") => stuck X7 E-Slice
",
    );
}
