//! Parts of the phase 5 library's Powersort that do not move an element.
use std::fmt::Write;
use villanelle_v2::{certificate, check, codegen, script, surface};

const ORDERING: &str = include_str!("../library/ordering.rails");
const SCAN: &str = "
struct ascending {}

implement comparator for ascending
│ type item := u8
│ control compare(rule: &self, left: &u8, right: &u8) ■ before │ equal │ after
│ │ ? left < right → ■ before
│ │ ? left = right → ■ equal
│ │ ■ after
│ ╵
╵

control scan(values: &[u8], first: usize) ■ auto
│ ? first ≥ len(values) → ■ empty
│ rule := ascending {}
│ forward natural_run(values, first, rule)
╵
";

#[test]
fn the_run_is_the_longest_ordered_prefix_and_only_strict_descent_can_be_reversed() {
    let mut source = format!("{ORDERING}\n{SCAN}\n//! check\n//! run scan([], 0) => done empty\n");
    // All four-key sequences over three ranks, starting at every boundary.
    // Test possible prefixes from longest to shortest, independently of the scan.
    for pattern in 0..81 {
        let keys: Vec<u8> = (0..4)
            .map(|k| ((pattern / 3_u32.pow(k)) % 3) as u8)
            .collect();
        for first in 0..=keys.len() {
            if first == keys.len() {
                writeln!(source, "//! run scan({keys:?}, {first}) => done empty").unwrap();
                continue;
            }
            let down = keys.get(first + 1).is_some_and(|&next| next < keys[first]);
            let end = (first + 1..=keys.len())
                .rev()
                .find(|&end| {
                    keys[first..end]
                        .windows(2)
                        .all(|p| if down { p[0] > p[1] } else { p[0] <= p[1] })
                })
                .unwrap();
            writeln!(
                source,
                "//! run scan({keys:?}, {first}) => done found {{{end}, {down}}}"
            )
            .unwrap();
        }
    }
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (406, 406));
    let checked = check::check(&villanelle_v2::load_surface(&source).unwrap()).unwrap();
    let count = checked.certificates.len();
    assert!(count > 0);
    assert_eq!(
        certificate::validate(&checked.certificate_text().unwrap()).unwrap(),
        count
    );
}

#[test]
fn a_run_called_without_an_element_is_stuck_and_rejected() {
    let source = format!(
        "{ORDERING}\n{}\n//! run scan([], 0) => stuck X7 E-Call\n",
        SCAN.replace("│ ? first ≥ len(values) → ■ empty\n", "")
    );
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    assert!(report.stuck_in.contains_key("scan"));
    let error = check::check(&villanelle_v2::load_surface(&source).unwrap()).unwrap_err();
    assert_eq!(error.clause, "P3");
}

#[test]
fn native_run_boundaries_retain_equal_keys_and_respect_the_start() {
    let cases = [
        ("[], 0", "done empty {}"),
        ("[9], 0", "done found {1, false}"),
        ("[2, 2, 4, 1], 0", "done found {3, false}"),
        ("[5, 3, 3, 2], 0", "done found {2, true}"),
        ("[0, 7, 5, 1, 4], 1", "done found {4, true}"),
    ];
    let source = format!("{ORDERING}\n{SCAN}");
    let tree = surface::elaborate_with_warnings(&source)
        .unwrap()
        .closed_program()
        .unwrap();
    let mut core = tree.print();
    for (args, expected) in cases {
        writeln!(core, "//! run scan({args}) => {expected}").unwrap();
    }
    let (typed, runs) = script::native_runs(&core).unwrap();
    for bits in [32, 64] {
        for level in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, level).unwrap();
            assert_eq!(results.len(), cases.len());
            for ((end, trace), (_, expected)) in results.iter().zip(cases) {
                assert_eq!(end.to_string(), expected, "usize {bits} -O{level}");
                assert!(trace.is_empty());
            }
        }
    }
}
