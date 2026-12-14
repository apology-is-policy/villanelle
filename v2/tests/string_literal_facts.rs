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

/// Review RC54: a string literal has its instance of [A3] once a term is
/// the length of something that may be a text, and waits until then. The
/// length of a vector or of a map is none; the length of a term of the sort
/// `string` is one, and so is the length of a term whose sort nobody said.
/// The search made the instance for every literal of every query before,
/// and with it a term that every other length was paired with.
#[test]
fn a_literal_has_its_length_once_the_length_of_a_text_is_asked_rc54() {
    use villanelle_v2::facts::Solver;
    use villanelle_v2::terms::{AtomTerm, Instance, LinearTerm, TermId};
    use villanelle_v2::typed::{IntType, Type};

    /// Whether the search made the instance of the literal, and with it the
    /// term of its length.
    fn has_length(solver: &Solver, literal: TermId) -> bool {
        let instance = solver
            .instances
            .iter()
            .any(|instance| matches!(instance.name, Instance::Term(term) if term == literal));
        let term = solver
            .terms
            .iter()
            .any(|term| matches!(term, AtomTerm::Len(base) if base.as_var() == Some(literal)));
        assert!(
            term || !instance,
            "an instance for u{literal} without the term of its length"
        );
        instance
    }
    fn literals(solver: &mut Solver) -> (TermId, TermId) {
        let key = solver.intern_term(AtomTerm::StrLit("key".to_string()));
        let fox = solver.intern_term(AtomTerm::StrLit("🦊".to_string()));
        solver.register_sort(key, &Type::String);
        solver.register_sort(fox, &Type::String);
        (key, fox)
    }
    fn name(solver: &mut Solver, text: &str, ty: Option<Type>) -> LinearTerm {
        let id = solver.fresh_var(text.to_string(), None, false);
        if let Some(ty) = ty {
            solver.register_sort(id, &ty);
        }
        LinearTerm::var(id)
    }
    let byte = || Box::new(Type::Int(IntType::U8));

    // No length is asked, and then the lengths of a vector and of a map:
    // the literals wait, and no term stands for a length of theirs.
    let mut solver = Solver::new(Vec::new());
    let (key, fox) = literals(&mut solver);
    solver.instantiate_all();
    assert!(!has_length(&solver, key) && !has_length(&solver, fox));
    let vector = name(&mut solver, "vector", Some(Type::Vector(byte())));
    let map = name(&mut solver, "map", Some(Type::Map(byte(), byte())));
    solver.intern_term(AtomTerm::Len(vector));
    solver.intern_term(AtomTerm::Len(map));
    solver.instantiate_all();
    assert!(!has_length(&solver, key) && !has_length(&solver, fox));
    let lengths = |solver: &Solver| {
        solver
            .terms
            .iter()
            .filter(|term| matches!(term, AtomTerm::Len(_)))
            .count()
    };
    assert_eq!(lengths(&solver), 2, "{:?}", solver.terms);

    // The length of a text is asked after the literals: both have theirs,
    // and a literal that comes later has its own at once.
    let text = name(&mut solver, "text", Some(Type::String));
    solver.intern_term(AtomTerm::Len(text));
    solver.instantiate_all();
    assert!(has_length(&solver, key) && has_length(&solver, fox));
    assert_eq!(lengths(&solver), 5, "{:?}", solver.terms);
    let late = solver.intern_term(AtomTerm::StrLit("late".to_string()));
    solver.register_sort(late, &Type::String);
    solver.instantiate_all();
    assert!(has_length(&solver, late));

    // The length of a literal is the length of a text.
    let mut solver = Solver::new(Vec::new());
    let (key, fox) = literals(&mut solver);
    solver.intern_term(AtomTerm::Len(LinearTerm::var(key)));
    solver.instantiate_all();
    assert!(has_length(&solver, key) && has_length(&solver, fox));

    // So is the length of a term whose sort nobody said.
    let mut solver = Solver::new(Vec::new());
    let (key, fox) = literals(&mut solver);
    let unknown = name(&mut solver, "unknown", None);
    solver.intern_term(AtomTerm::Len(unknown));
    solver.instantiate_all();
    assert!(has_length(&solver, key) && has_length(&solver, fox));

    // A length that an instance speaks of counts, in the pass that makes
    // it: an update of a term of no known sort comes after the literals,
    // and its instance has the lengths of the two vectors.
    let mut solver = Solver::new(Vec::new());
    let (key, fox) = literals(&mut solver);
    solver.instantiate_all();
    let base = name(&mut solver, "base", None);
    let late = solver.intern_term(AtomTerm::StrLit("late".to_string()));
    solver.intern_term(AtomTerm::Update {
        base,
        index: LinearTerm::from_i128(0),
        value: LinearTerm::from_i128(7),
    });
    assert!(!has_length(&solver, key) && !has_length(&solver, late));
    solver.instantiate_all();
    assert!(has_length(&solver, key) && has_length(&solver, fox) && has_length(&solver, late));
}
