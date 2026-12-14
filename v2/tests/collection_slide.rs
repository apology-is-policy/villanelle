//! Public checked block move, section 6.6 of the core and [U12].
use villanelle_v2::{certificate, check, script, surface};

const RAILS: &str = include_str!("slice2_surface/slide.rails");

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
/// checker accepts it with certificates that the kernel validates.
fn done_and_accepted(clause: &str, source: &str) {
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
}

#[test]
fn the_two_slide_outcomes_preserve_length_and_move_the_owned_elements() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (20, 20));
    let checked = check::check(&villanelle_v2::load_surface(RAILS).unwrap()).unwrap();
    assert!(!checked.certificates.is_empty());
    assert_eq!(
        certificate::validate(&checked.certificate_text().unwrap()).unwrap(),
        checked.certificates.len()
    );
    assert_eq!(surface::format(RAILS).unwrap(), RAILS);
}

/// The frame of the programs below: a slide of `v` at `i` and `j`, decided
/// as `s`, with `n` the length before it and `after` the statements that
/// follow it.
fn program(after: &str) -> String {
    format!(
        "control inspect(source : [u8], i : usize, j : usize)
    ■ {{ done {{}} }}
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ n : usize := len(v)
    ⊤ ▷ s : Δ slide(&~v, i, j) ▸ moved {{}} │ out_of_bounds {{}}
{after}
    ⊤ ▷ ■ done {{}}
"
    )
}

// What each alternative says of the indices and of the length (the prelude).
#[test]
fn each_alternative_gives_its_condition_and_no_more() {
    done_and_accepted(
        "I12",
        &format!(
            "{}{}",
            program(
                "    s.moved ▷ ⊢ i < len(v) ∧ j < len(v) ∧ len(v) = n
    s.out_of_bounds ▷ ⊢ (i ≥ len(v) ∨ j ≥ len(v)) ∧ len(v) = n"
            ),
            "//! run inspect([4, 9, 7], 0, 2) => done done
//! run inspect([4, 9, 7], 2, 0) => done done
//! run inspect([4, 9, 7], 1, 1) => done done
//! run inspect([4, 9, 7], 3, 0) => done done
//! run inspect([4, 9, 7], 0, 3) => done done
//! run inspect([], 0, 0) => done done
"
        ),
    );
    for (wrong, run) in [
        // A miss does not say that the first index is inside, nor the second.
        ("s.out_of_bounds ▷ ⊢ i < len(v)", "[4, 9], 2, 0"),
        ("s.out_of_bounds ▷ ⊢ j < len(v)", "[4, 9], 0, 2"),
        // Nor which of the two is outside.
        ("s.out_of_bounds ▷ ⊢ i ≥ len(v)", "[4, 9], 0, 2"),
        ("s.out_of_bounds ▷ ⊢ j ≥ len(v)", "[4, 9], 2, 0"),
        // A hit does not say that an index is outside.
        ("s.moved ▷ ⊢ i ≥ len(v) ∨ j ≥ len(v)", "[4, 9], 0, 1"),
        // Neither alternative changes the length.
        ("s.moved ▷ ⊢ len(v) = n + 1", "[4, 9], 1, 0"),
        ("s.out_of_bounds ▷ ⊢ len(v) + 1 = n", "[4, 9], 2, 2"),
    ] {
        stuck_and_rejected(
            "P1",
            &format!(
                "{}//! run inspect({run}) => stuck X7 E-Oblige\n",
                program(&format!("    {wrong}"))
            ),
        );
    }
}

// `⊥` on an alternative needs the proof that the other is taken.
#[test]
fn an_impossible_alternative_needs_the_bounds_proved() {
    done_and_accepted(
        "P6",
        "control bounded(source : [u8], i : usize, j : usize)
    ■ { done {} }
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ t : ? i < len(v) ∧ j < len(v)
    t.false ▷ ■ done {}
    ⊤ ▷ s : Δ slide(&~v, i, j) ▸ moved {} │ out_of_bounds {}
    s.out_of_bounds ▷ ⊥
    ⊤ ▷ ■ done {}
//! run bounded([4, 9], 1, 0) => done done
//! run bounded([4, 9], 2, 0) => done done
",
    );
    done_and_accepted(
        "P6",
        "control outside(source : [u8], j : usize)
    ■ { done {} }
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ s : Δ slide(&~v, len(v), j) ▸ moved {} │ out_of_bounds {}
    s.moved ▷ ⊥
    ⊤ ▷ ■ done {}
//! run outside([4, 9], 0) => done done
",
    );
    for (alternative, run) in [("out_of_bounds", "[4], 1, 0"), ("moved", "[4], 0, 0")] {
        stuck_and_rejected(
            "P6",
            &format!(
                "{}//! run inspect({run}) => stuck X6 E-Impossible\n",
                program(&format!("    s.{alternative} ▷ ⊥"))
            ),
        );
    }
}

// A move of one element to another index must forget the old value at each
// index from one to the other. A miss or a move to its own index retains it
// (the positive programs of the Rails file).
#[test]
fn a_fact_about_a_moved_element_is_stuck_and_rejected() {
    for (from, to, index, old) in [
        // The element moved, at its old and at its new index.
        (0, 2, 0, 4),
        (0, 2, 2, 7),
        (2, 0, 2, 7),
        (2, 0, 0, 4),
        // An element between the two indices.
        (0, 2, 1, 9),
        (2, 0, 1, 9),
    ] {
        let source = format!(
            "control old_item(source : [u8])
    ■ {{ done {{}} }}
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ short : ? len(v) < 3
    short.true ▷ ■ done {{}}
    ⊤ ▷ expect : ? v[0] = 4 ∧ v[1] = 9 ∧ v[2] = 7
    expect.false ▷ ■ done {{}}
    ⊤ ▷ s : Δ slide(&~v, {from}, {to}) ▸ moved {{}} │ out_of_bounds {{}}
    s.out_of_bounds ▷ ⊥
    ⊤ ▷ ⊢ v[{index}] = {old}
    ⊤ ▷ ■ done {{}}
//! run old_item([4, 9, 7]) => stuck X7 E-Oblige
"
        );
        stuck_and_rejected("P1", &source);
    }
}

#[test]
fn using_an_old_element_loan_after_slide_is_stuck_and_rejected() {
    stuck_and_rejected(
        "L3",
        "control stale(source : [u8])
    ■ { done {n : u8} }
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ short : ? len(v) < 2
    short.true ▷ ■ done {0}
    ⊤ ▷ item : &u8 := &v[0]
    ⊤ ▷ s : Δ slide(&~v, 0, 1) ▸ moved {} │ out_of_bounds {}
    ⊤ ▷ ■ done {item}
//! run stale([4, 9]) => stuck X4 B1
",
    );
}

// [B3]: the operation uses its exclusive borrow whether or not it moves an
// element, so a loan made through that borrow ends with a move to the same
// index and with a miss too. The exchange is held to the same.
#[test]
fn a_use_of_the_exclusive_borrow_that_moves_nothing_ends_an_element_loan() {
    for (operation, hit) in [("slide", "moved"), ("swap", "swapped")] {
        stuck_and_rejected(
            "L3",
            &format!(
                "control stale(source : [u8], i : usize, j : usize)
    ■ {{ done {{n : u8}} }}
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ short : ? len(v) < 2
    short.true ▷ ■ done {{0}}
    ⊤ ▷ row : &~[u8] := &~v
    ⊤ ▷ item : &u8 := &row[0]
    ⊤ ▷ s : Δ {operation}(row, i, j) ▸ {hit} {{}} │ out_of_bounds {{}}
    ⊤ ▷ ■ done {{item}}
//! run stale([4, 9], 1, 1) => stuck X4 B1
//! run stale([4, 9], 2, 0) => stuck X4 B1
//! run stale([4, 9], 0, 2) => stuck X4 B1
"
            ),
        );
    }
}

// The operation runs where it is captured, and what its alternative says of
// the vector is known where the outcome is decided (review finding RC51, for
// the exchange).
#[test]
fn a_captured_slide_miss_preserves_the_vector_at_capture() {
    done_and_accepted(
        "I12",
        "control inspect(i : usize, j : usize) ■ { done {} }
    ⊤ ▷ ~v : [u8] := [4, 9]
    ⊤ ▷ first : u8 := v[0]
    ⊤ ▷ second : u8 := v[1]
    ⊤ ▷ result := capture slide(&~v, i, j)
    ⊤ ▷ d : Δ outcome(▾result) ▸ moved {} │ out_of_bounds {}
    ⊤ ▷ ⊢ len(v) = 2
    d.out_of_bounds ▷ ⊢ v[0] = first ∧ v[1] = second
    ⊤ ▷ ■ done {}

//! run inspect(3, 0) => done done
//! run inspect(0, 3) => done done
//! run inspect(0, 1) => done done
",
    );
    // An old miss cannot restore a value moved after the capture.
    stuck_and_rejected(
        "P1",
        "control subsequent() ■ { done {} }
    ⊤ ▷ ~v : [u8] := [4, 9]
    ⊤ ▷ first : u8 := v[0]
    ⊤ ▷ result := capture slide(&~v, 3, 0)
    ⊤ ▷ next : Δ slide(&~v, 0, 1) ▸ moved {} │ out_of_bounds {}
    ⊤ ▷ d : Δ outcome(▾result) ▸ moved {} │ out_of_bounds {}
    d.out_of_bounds ▷ ⊢ v[0] = first
    ⊤ ▷ ■ done {}

//! run subsequent() => stuck X7 E-Oblige
",
    );
}

#[test]
fn a_user_control_named_slide_coexists_with_the_builtin_method() {
    for signature in [
        "control slide(n: u8) ■ number {value: u8}",
        "control slide<item>(n: item) ■ number {value: item}",
    ] {
        let source = format!(
            "{signature}\n{}",
            "
│ ■ number {n}
╵
control both(source: [u8]) ■ seen {values: [u8], n: u8}
│ ~v := source
│ seven: u8 := 7
│ Δ slide(seven): number {n}
│ Δ v.slide(0, 2): moved │ out_of_bounds
│ ■ seen {v, n}
╵
//! check
//! run both([1, 2, 3]) => done seen {[2, 3, 1], 7}
"
            .trim_start()
        );
        let runs = script::check_surface(&source);
        assert!(runs.failures.is_empty(), "{:?}", runs.failures);
        assert_eq!((runs.runs, runs.compared), (1, 1));
    }
}

#[test]
fn slide_requires_an_exclusive_vector_and_two_usize_indices() {
    let source = "control relocate(source : [u8])
    ■ { done {} }
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ s : Δ slide(&~v, 0, 1) ▸ moved {} │ out_of_bounds {}
    ⊤ ▷ ■ done {}
//! run relocate([1, 2]) => done done {}
";
    let good = script::check(source);
    assert!(good.failures.is_empty(), "{:?}", good.failures);
    assert_eq!((good.runs, good.compared), (1, 1));
    check::check(&villanelle_v2::load(source).unwrap()).unwrap();

    for (arguments, expected) in [
        ("&v, 0, 1", "exclusive borrow"),
        ("&~v, true, 1", "usize is expected"),
        ("&~v, 0, false", "usize is expected"),
        ("&~v, 0", "takes 3 arguments"),
    ] {
        let wrong = source.replace("&~v, 0, 1", arguments);
        let error = villanelle_v2::load(&wrong).unwrap_err();
        assert!(error.contains(expected), "{arguments}: {error}");
    }
    // A map is no vector, and the alternatives are those of the prelude.
    let wrong = source
        .replace("[u8]", "u8 ⇀ u8")
        .replace("relocate([1, 2])", "relocate(∅)");
    let error = villanelle_v2::load(&wrong).unwrap_err();
    assert!(error.contains("requires a vector place"), "{error}");
    let wrong = source.replace("moved {}", "swapped {}");
    villanelle_v2::load(&wrong).unwrap_err();

    let wrong = RAILS.replacen("v.slide(from, to)", "v.slide(from)", 1);
    let error = villanelle_v2::load_surface(&wrong).unwrap_err();
    assert!(error.contains("takes 2 index arguments"), "{error}");
    let wrong = RAILS.replacen("slide(~v, i, i)", "slide(~v, i)", 1);
    let error = villanelle_v2::load_surface(&wrong).unwrap_err();
    assert!(error.contains("takes 3 arguments"), "{error}");
}

// [U16]: an alternative that the facts exclude is to be marked `→ ⊥`.
#[test]
fn an_alternative_that_cannot_happen_is_reported_for_slide() {
    let guarded = "control relocate(source: [u8], i: usize, j: usize)
    ■ changed {values: [u8]} │ miss {values: [u8]}
│ ~v := source
│ ? i ≥ len(v) ∨ j ≥ len(v) → ■ miss {v}
│ Δ v.slide(i, j): moved │ out_of_bounds → ■ miss {v}
│ ■ changed {v}
╵
";
    let warnings = |source: &str| {
        check::check(&villanelle_v2::load_surface(source).unwrap())
            .unwrap()
            .warnings
    };
    let reported = warnings(guarded);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert_eq!(reported[0].clause, "U16");
    assert!(
        reported[0]
            .message
            .contains("the alternative `out_of_bounds` of `slide` cannot happen here"),
        "{}",
        reported[0].message
    );
    // The same for the hit, where an index is known to be outside.
    let outside = guarded
        .replace("i ≥ len(v) ∨ j ≥ len(v)", "i < len(v)")
        .replace("out_of_bounds → ■ miss {v}", "out_of_bounds");
    let reported = warnings(&outside);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(
        reported[0]
            .message
            .contains("the alternative `moved` of `slide` cannot happen here"),
        "{}",
        reported[0].message
    );
    // Either alternative can happen where nothing is known of the indices.
    let open = guarded.replace("│ ? i ≥ len(v) ∨ j ≥ len(v) → ■ miss {v}\n", "");
    assert_ne!(open, guarded);
    assert!(warnings(&open).is_empty());
}
