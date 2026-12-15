//! The mutants aimed at the two views between text and bytes
//! (`src/mutate.rs`, `ConflictingReading` and `AccessRead`), in a program
//! written by hand and in generated ones (`src/generate/valid/bytes.rs`,
//! oracle section 16.217).

use villanelle_v2::generate::Coverage;
use villanelle_v2::mutate::{Class, Kind, Mutant, classify, mutate};
use villanelle_v2::oracle::Config;
use villanelle_v2::{check, resolve, script, text};

/// A byte view of a text and a text read from a vector, each used at the
/// end; a text read from a byte view that is written where the operand
/// stands, and one read through a view by its name.
const READINGS: &str = r#"
control sample() ■ { got { x : u8, c : string } │ bad { at : usize } }
    ⊤ ▷ ~s : string := "né"
    ⊤ ▷ ~v : [u8] := [104, 105]
    ⊤ ▷ r : &[u8] := &bytes(s)
    ⊤ ▷ d : Δ as_text(&v) ▸ text {t} │ invalid {at}
    d.invalid ▷ ■ bad {at}
    d.text ▷ ■ got {r[1], clone(t)}

control chained() ■ { got { c : string, e : string } │ bad }
    ⊤ ▷ ~s : string := "né"
    ⊤ ▷ d : Δ as_text(&bytes(s)) ▸ text {t} │ invalid {at}
    ⊤ ▷ r : &[u8] := &bytes(s)
    ⊤ ▷ e : Δ as_text(r) ▸ text {u} │ invalid {x}
    d.text ∧ e.text ▷ ■ got {clone(t), clone(u)}
    ¬(d.text ∧ e.text) ▷ ■ bad
//! run sample() => done got {195, "hi"}
//! run chained() => done got {"né", "né"}
"#;

fn of_the_readings(mutants: &[Mutant]) -> Vec<&Mutant> {
    mutants
        .iter()
        .filter(|mutant| matches!(mutant.kind, Kind::ConflictingReading | Kind::AccessRead))
        .collect()
}

/// Each name that reads a place the other way has, before each statement
/// that mentions it, an exclusive borrow of the place read and an access of
/// its root: the text of a view, the vector that a text was read from, and
/// the text under a view that `as_text` was given where it stands. The text
/// read through a view by its name says of no place that it reads it, and
/// has no such mutant. Every one of the eight is stuck where the name is
/// used after its borrow ended (X4 [B1]), and the checker rejects each
/// ([L3]), as it rejects every stuck mutant of the program.
#[test]
fn a_borrow_or_an_access_under_a_reading_is_stuck_and_rejected_l3() {
    let original = script::check(READINGS);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    assert_eq!((original.runs, original.compared), (2, 2));
    let tree = text::parse(READINGS).expect("reads");
    check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");

    let mutants = mutate(&tree);
    let made: Vec<(Kind, &str, &str)> = of_the_readings(&mutants)
        .into_iter()
        .map(|mutant| (mutant.kind, mutant.control.as_str(), mutant.detail.as_str()))
        .collect();
    assert_eq!(
        made,
        [
            (
                Kind::ConflictingReading,
                "sample",
                "`&~s` before statement 5, which mentions `r`"
            ),
            (
                Kind::AccessRead,
                "sample",
                "`s` before statement 5, which mentions `r`"
            ),
            (
                Kind::ConflictingReading,
                "sample",
                "`&~v` before statement 5, which mentions `t`"
            ),
            (
                Kind::AccessRead,
                "sample",
                "`v` before statement 5, which mentions `t`"
            ),
            (
                Kind::ConflictingReading,
                "chained",
                "`&~s` before statement 4, which mentions `t`"
            ),
            (
                Kind::AccessRead,
                "chained",
                "`s` before statement 4, which mentions `t`"
            ),
            (
                Kind::ConflictingReading,
                "chained",
                "`&~s` before statement 3, which mentions `r`"
            ),
            (
                Kind::AccessRead,
                "chained",
                "`s` before statement 3, which mentions `r`"
            ),
        ]
    );

    let runs = [
        ("sample".to_string(), Vec::new()),
        ("chained".to_string(), Vec::new()),
    ];
    let config = Config::default();
    for mutant in of_the_readings(&mutants) {
        let Class::Stuck(stuck) = classify(mutant, &runs, 1, &config) else {
            panic!("{} is not stuck", mutant.detail);
        };
        assert_eq!((stuck.state, stuck.clause), (4, "B1"), "{}", mutant.detail);
        let typed = resolve::resolve(&mutant.program).expect("the mutant resolves");
        let refused = check::check(&typed).expect_err("the dead borrow is rejected");
        assert_eq!(refused.clause, "L3", "{}", mutant.detail);
    }
    let mut stuck = 0;
    for mutant in &mutants {
        if let Class::Stuck(_) = classify(mutant, &runs, 1, &config) {
            let typed = resolve::resolve(&mutant.program).expect("a stuck mutant resolves");
            assert!(
                check::check(&typed).is_err(),
                "accepted with a stuck run: {:?} {}",
                mutant.kind,
                mutant.detail
            );
            stuck += 1;
        }
    }
    assert!(stuck >= 8, "{stuck} stuck mutants");
}

/// A view bound on one alternative has its mutants on that alternative,
/// where the text it reads is bound: each resolves, is stuck on the run
/// that takes the alternative (X4 [B1]) and is rejected ([L3]). Bound on
/// every history, the borrow of the text would name what the other
/// alternative does not have.
#[test]
fn a_reading_bound_on_one_alternative_has_its_mutants_there() {
    let source = r#"
control guarded(p : bool) ■ { got { x : u8 } │ none }
    ⊤ ▷ k : ? p
    k.true ▷ ~s : string := "a"
    k.true ▷ r : &[u8] := &bytes(s)
    k.true ▷ ■ got {r[0]}
    ⊤ ▷ ■ none
//! run guarded(true) => done got {97}
//! run guarded(false) => done none
"#;
    let original = script::check(source);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    assert_eq!((original.runs, original.compared), (2, 2));
    let tree = text::parse(source).expect("reads");
    check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");
    let mutants = mutate(&tree);
    let made: Vec<(Kind, &str)> = of_the_readings(&mutants)
        .into_iter()
        .map(|mutant| (mutant.kind, mutant.detail.as_str()))
        .collect();
    assert_eq!(
        made,
        [
            (
                Kind::ConflictingReading,
                "`&~s` before statement 3, which mentions `r`"
            ),
            (
                Kind::AccessRead,
                "`s` before statement 3, which mentions `r`"
            ),
        ]
    );
    let runs = [(
        "guarded".to_string(),
        vec![villanelle_v2::oracle::Value::Bool(true)],
    )];
    let config = Config::default();
    for mutant in of_the_readings(&mutants) {
        let typed = resolve::resolve(&mutant.program).expect("the mutant resolves");
        let Class::Stuck(stuck) = classify(mutant, &runs, 1, &config) else {
            panic!("{} is not stuck", mutant.detail);
        };
        assert_eq!((stuck.state, stuck.clause), (4, "B1"), "{}", mutant.detail);
        let refused = check::check(&typed).expect_err("the dead borrow is rejected");
        assert_eq!(refused.clause, "L3", "{}", mutant.detail);
    }
}

/// A control that the program declares with the name `as_text` is no
/// reading: the name its payload gives holds the borrow that its contract
/// derives, and has the mutants of any such name.
#[test]
fn a_declared_control_named_as_text_has_no_mutant_of_the_readings() {
    let source = r#"
control as_text(xs : &[u8]) ■ { text {t : &[u8] ∈ xs} }
    ⊤ ▷ ■ text {xs}

control c() ■ { out {n : usize} }
    ⊤ ▷ ~v : [u8] := [104, 105]
    ⊤ ▷ d : Δ as_text(&v) ▸ text {t}
    ⊤ ▷ ■ out {len(t)}
//! run c() => done out {2}
"#;
    let original = script::check(source);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    let tree = text::parse(source).expect("reads");
    let mutants = mutate(&tree);
    assert!(of_the_readings(&mutants).is_empty());
    let conflicting: Vec<&str> = mutants
        .iter()
        .filter(|mutant| mutant.kind == Kind::ConflictingBorrow)
        .map(|mutant| mutant.detail.as_str())
        .collect();
    assert_eq!(
        conflicting,
        ["`&~v` before statement 2, which mentions `t`"]
    );
}

/// The coverage of the generated programs counts a byte view where a place
/// is read as bytes, `as_text` where it is decided, and the step over the
/// first scalar of a text, which is a step at a literal position; a borrow
/// through a borrow name given to `as_text` is one given to a built-in
/// operation.
#[test]
fn the_coverage_counts_the_two_views_and_the_first_scalar() {
    let counted = r#"
control counted(xs : [u8], n : usize) ■ { got {a : u32, b : u32} │ none }
    ⊤ ▷ r : &[u8] := &xs
    ⊤ ▷ d : Δ as_text(&r) ▸ text {t} │ invalid {at}
    d.text ▷ e : Δ $text_step(t, 0) ▸ found {a, k} │ finished
    d.text ▷ f : Δ $text_step(t, n) ▸ found {b, m} │ finished
    d.text ∧ e.found ∧ f.found ▷ ■ got {a, b}
    ¬(d.text ∧ e.found ∧ f.found) ▷ ■ none
//! run counted([104, 105], 1) => done got {104, 105}
//! run counted([104, 105], 2) => done none
//! run counted([104, 255], 0) => done none
"#;
    let source = format!("{READINGS}{counted}");
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (5, 5));
    let tree = text::parse(&source).expect("reads");
    check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");
    let mut coverage = Coverage::new();
    coverage.observe(&tree);
    for (name, count) in [
        ("byte-view", Some(3)),
        ("as-text", Some(4)),
        ("text-step", Some(2)),
        ("first-scalar", Some(1)),
        ("borrow-builtin", Some(1)),
        ("reborrow-argument", None),
    ] {
        assert_eq!(coverage.counts.get(name).copied(), count, "{name}");
    }
}
