//! An item with origin `∈ it.*` outlives a write through another field's
//! exclusive loan. It keeps every loan of its shared field, including the
//! original exclusive loan behind a shared reborrow.

use std::collections::BTreeMap;
use villanelle_v2::{check, load_surface, script};

const MIXED: &str = include_str!("iterators/mixed_origins.rails");

#[test]
fn items_of_mixed_views_are_done_and_accepted_after_writing_the_other_root() {
    let report = script::check_surface(MIXED);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    assert_eq!((report.runs, report.compared), (4, 4));
    let program = load_surface(MIXED).expect("mixed views resolve");
    check::check(&program)
        .expect("an item survives a write to the exclusive field's root")
        .revalidate()
        .expect("the kernel accepts the certificates");
}

#[test]
fn items_of_mixed_views_are_stuck_and_rejected_after_writing_the_shared_root() {
    let source = MIXED
        .replace("scratch ← 42", "source ← 42")
        .replace("scratch.push(42)", "source.push(42)")
        .replace("done done {31}", "stuck X4 B1")
        .replace("other ← 42", "scratch ← 42")
        .replace("done done {23}", "stuck X4 B1")
        .replace("done done {17}", "stuck X4 B1")
        .replace("done done {29}", "stuck X4 B1");
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 4);
    let program = load_surface(&source).expect("stale item cases resolve");
    let refused: BTreeMap<_, _> = check::check_each(&program)
        .expect("check each control")
        .into_iter()
        .filter_map(|(name, error)| error.map(|e| (name, e.clause)))
        .collect();
    let expected = BTreeMap::from([
        ("after_append".to_owned(), "L3"),
        ("read_after_write".to_owned(), "L3"),
        ("read_repacked".to_owned(), "L3"),
        ("read_through_reborrow".to_owned(), "L3"),
    ]);
    assert_eq!(refused, expected);
    assert!(expected.keys().eq(report.stuck_in.keys()));
}
