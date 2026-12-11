//! Public checked indexed exchange, section 6.6 of the core and [U12].
use villanelle_v2::{certificate, check, script, surface};

const RAILS: &str = include_str!("slice2_surface/swap.rails");

#[test]
fn the_two_swap_outcomes_preserve_length_and_observe_the_owned_elements() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (11, 11));
    let checked = check::check(&villanelle_v2::load_surface(RAILS).unwrap()).unwrap();
    assert!(!checked.certificates.is_empty());
    assert_eq!(
        certificate::validate(&checked.certificate_text().unwrap()).unwrap(),
        checked.certificates.len()
    );
    assert_eq!(surface::format(RAILS).unwrap(), RAILS);
}

// A successful nontrivial exchange must forget the old value at each index.
// A failed or self exchange retains it (the positive programs above).
#[test]
fn a_fact_about_the_previous_element_is_stuck_and_rejected_after_exchange() {
    let source = "control old_item(source : [u8])
    ■ { done {} }
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ short : ? len(v) < 2
    short.true ▷ ■ done {}
    ⊤ ▷ expect : ? v[0] = 4 ∧ v[1] = 9
    expect.false ▷ ■ done {}
    ⊤ ▷ s : Δ swap(&~v, 0, 1) ▸ swapped {} │ out_of_bounds {}
    s.out_of_bounds ▷ ⊥
    ⊤ ▷ ⊢ v[0] = 4
    ⊤ ▷ ■ done {}
//! run old_item([4, 9]) => stuck X7 E-Oblige
";
    let runs = script::check(source);
    assert!(runs.failures.is_empty(), "{:?}", runs.failures);
    assert_eq!(runs.runs, 1);
    let error = check::check(&villanelle_v2::load(source).unwrap()).unwrap_err();
    assert_eq!(error.clause, "P1");
}

#[test]
fn using_an_old_element_loan_after_swap_is_stuck_and_rejected() {
    let source = "control stale(source : [u8])
    ■ { done {n : u8} }
    ⊤ ▷ ~v : [u8] := source
    ⊤ ▷ short : ? len(v) < 2
    short.true ▷ ■ done {0}
    ⊤ ▷ item : &u8 := &v[0]
    ⊤ ▷ s : Δ swap(&~v, 0, 1) ▸ swapped {} │ out_of_bounds {}
    ⊤ ▷ ■ done {item}
//! run stale([4, 9]) => stuck X4 B1
";
    let runs = script::check(source);
    assert!(runs.failures.is_empty(), "{:?}", runs.failures);
    assert_eq!(runs.runs, 1);
    let error = check::check(&villanelle_v2::load(source).unwrap()).unwrap_err();
    assert_eq!(error.clause, "L3");
}

#[test]
fn a_user_control_named_swap_coexists_with_the_builtin_method() {
    let source = "control swap(n: u8) ■ number {value: u8}
│ ■ number {n}
╵
control both(source: [u8]) ■ seen {values: [u8], n: u8}
│ ~v := source
│ Δ swap(7): number {n}
│ Δ v.swap(0, 1): swapped │ out_of_bounds
│ ■ seen {v, n}
╵
//! check
//! run both([1, 2]) => done seen {[2, 1], 7}
";
    let runs = script::check_surface(source);
    assert!(runs.failures.is_empty(), "{:?}", runs.failures);
    assert_eq!((runs.runs, runs.compared), (1, 1));
}
