//! Parts of the phase 5 library's Powersort that do not move an element.
#[path = "library_support/ordering.rs"]
mod ordering;
use std::fmt::Write;
use villanelle_v2::{certificate, check, codegen, script};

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
    let report = script::check_surface_entry(ordering::ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (406, 406));
    let checked = check::check(&ordering::elaborate(&source).unwrap().resolve().unwrap()).unwrap();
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
    let report = script::check_surface_entry(ordering::ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    assert!(report.stuck_in.contains_key("scan"));
    let error =
        check::check(&ordering::elaborate(&source).unwrap().resolve().unwrap()).unwrap_err();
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
    let tree = ordering::elaborate(&source)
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

// Both exact midpoint numerators fit 65 bits. Scaling by 2^63 fits u128
// and keeps all 64 fractional digits that a pair of run midpoints can need.
fn midpoint_power(first: u64, middle: u64, end: u64, total: u64) -> u32 {
    let fraction = |a: u64, b: u64| {
        let scaled = (u128::from(a) + u128::from(b)) << 63;
        u64::try_from(scaled / u128::from(total)).unwrap()
    };
    (fraction(first, middle) ^ fraction(middle, end)).leading_zeros() + 1
}

#[test]
fn boundary_power_is_the_first_differing_midpoint_digit_at_either_width() {
    use villanelle_v2::differential::{Verdict, compare};
    use villanelle_v2::host::Script;

    let tree = ordering::elaborate(ORDERING)
        .unwrap()
        .closed_program()
        .unwrap();
    for bits in [32, 64] {
        let mut cases = Vec::new();
        for total in 2..=8 {
            for first in 0..total - 1 {
                for middle in first + 1..total {
                    for end in middle + 1..=total {
                        cases.push((first, middle, end, total));
                    }
                }
            }
        }
        let max = u64::MAX >> (64 - bits);
        // Witness each level at both ends of a nearly full dyadic interval.
        for level in 2..=bits {
            let total = if level == bits { max } else { 1_u64 << level };
            assert_eq!(midpoint_power(0, 1, 2, total), level);
            assert_eq!(midpoint_power(total - 2, total - 1, total, total), level);
            cases.push((0, 1, 2, total));
            cases.push((total - 2, total - 1, total, total));
        }
        let half = max / 2;
        cases.extend([
            (half - 1, half, half + 1, max),
            (0, half, max, max),
            (1, half + 1, max - 1, max),
        ]);
        let mut core = tree.print();
        let mut expected = Vec::new();
        for &(first, middle, end, total) in &cases {
            let depth = midpoint_power(first, middle, end, total);
            assert!((1..=bits).contains(&depth));
            let result = format!("done found {{{depth}}}");
            writeln!(
                core,
                "//! run boundary_power({first}, {middle}, {end}, {total}) => {result}"
            )
            .unwrap();
            expected.push(result);
        }
        let (typed, runs) = script::native_runs(&core).unwrap();
        assert_eq!(runs.len(), cases.len());
        let checked = check::check(&typed).unwrap();
        assert_eq!(
            certificate::validate(&checked.certificate_text().unwrap()).unwrap(),
            checked.certificates.len()
        );
        for ((run, want), case) in runs.iter().zip(&expected).zip(&cases) {
            let observed = compare(
                &typed,
                &run.entry,
                run.arguments.clone(),
                &mut Script::default(),
                &run.config(bits),
            );
            assert_eq!(observed.verdict, Verdict::Same, "{case:?}, usize {bits}");
            assert_eq!(
                &observed.oracle.end.to_string(),
                want,
                "{case:?}, usize {bits}"
            );
            assert!(observed.oracle.trace.is_empty());
        }
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), cases.len());
            for (((end, trace), want), case) in results.iter().zip(&expected).zip(&cases) {
                assert_eq!(&end.to_string(), want, "{case:?}, usize {bits} -O{opt}");
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn a_boundary_with_an_empty_or_outside_run_is_stuck_and_rejected() {
    let source = format!(
        "{ORDERING}\n{}",
        "
control unchecked_power(first: usize, middle: usize, end: usize, total: usize) ■ auto
│ forward boundary_power(first, middle, end, total)
╵
//! run unchecked_power(2, 2, 3, 5) => stuck X7 E-Call
//! run unchecked_power(1, 3, 3, 5) => stuck X7 E-Call
//! run unchecked_power(1, 2, 5, 4) => stuck X7 E-Call
"
    );
    let report = script::check_surface_entry(ordering::ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 3);
    assert!(report.stuck_in.contains_key("unchecked_power"));
    assert_eq!(
        check::check(&ordering::elaborate(&source).unwrap().resolve().unwrap())
            .unwrap_err()
            .clause,
        "P3"
    );
}
