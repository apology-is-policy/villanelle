//! Each reduction outcome returns the original accumulator owner and the visited prefix.
use std::fmt::Write;
use villanelle_v2::{check, codegen, load_surface_file_with_templates, script, surface};

const SOURCE: &str = include_str!("library_support/reduction.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/reduction.rails"
);

#[test]
fn the_owned_state_returns_on_finish_stop_and_failure_at_the_first_decision() {
    let source = [3, 1, 2, 1];
    let mut cases = String::new();
    let mut native = String::new();
    let mut ends = Vec::new();
    let mut count = 0;
    for from in 0..=source.len() {
        for end in from..=source.len() {
            for (stop, fail) in [(0, 0), (1, 2), (2, 1), (3, 3), (9, 2)] {
                let mut visited = vec![7];
                let mut outcome = "finished";
                for &rank in &source[from..end] {
                    if rank == fail {
                        outcome = "failed";
                        break;
                    }
                    if rank == stop {
                        outcome = "stopped";
                        break;
                    }
                    visited.push(rank);
                }
                let state = format!("state {{ticket#42, {visited:?}}}");
                let payload = if outcome == "failed" {
                    format!(r#"{state}, "failed before visiting""#)
                } else {
                    state
                };
                let want = format!("done {outcome} {{{payload}}}");
                let call = format!(
                    "walk({source:?}, {from}, {end}, state {{ticket#42, [7]}}, {stop}, {fail})"
                );
                writeln!(cases, "//! run {call} => {want}").unwrap();
                count += 1;
                if from == 1 || end == source.len() {
                    writeln!(native, "//! run {call} => {want}").unwrap();
                    ends.push(want);
                }
            }
        }
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    assert_eq!(count, 75);
    let (typed, abstract_types) = load_surface_file_with_templates(FILE).unwrap();
    for program in [&typed, &abstract_types.unwrap()] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, runs) = script::native_runs(&format!("{core}\n{native}")).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), ends.len());
            for ((end, trace), want) in results.iter().zip(&ends) {
                assert_eq!(&end.to_string(), want);
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn a_reducer_cannot_return_an_accumulator_it_already_moved() {
    let wrong = SOURCE.replace(
        "│ │ ? value = rule.stop → ■ stopped {▾current}",
        "│ │ ? value = rule.stop →\n│ │ ┆ first := ▾current\n│ │ ┆ ■ stopped {▾current}",
    );
    assert_ne!(wrong, SOURCE);
    let call = "walk([1], 0, 1, state {ticket#42, [7]}, 1, 2)";
    let report = script::check_surface_entry(
        FILE,
        &format!("{wrong}\n//! run {call} => stuck X2 E-Var\n"),
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    let typed = surface::elaborate_with_files(FILE, &mut |path| {
        if path == FILE {
            Ok(wrong.clone())
        } else {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        }
    })
    .unwrap()
    .resolve()
    .unwrap();
    let error = check::check(&typed).unwrap_err();
    assert_eq!(error.clause, "O2");
}
