//! Ordered queries use the public comparator and return a loan of the selected source row.
use std::fmt::Write;
use villanelle_v2::{check, codegen, script, surface};

const ENTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/search_consumer.rails");
const CONSUMER: &str = r#"
import "../library/ordering.rails" as ordering
import "../library/ordered_search.rails" as search

struct row {rank: u8, id: string}
struct by_rank {descending: bool}

implement ordering.comparator for by_rank
│ type item := row
│ control compare(rule: &by_rank, a: &row, b: &row) ■ before │ equal │ after
│ │ ? a.rank = b.rank → ■ equal
│ │ ? rule.descending →
│ │ ┆ ? a.rank > b.rank → ■ before
│ │ ┆ ■ after
│ │ ? a.rank < b.rank → ■ before
│ │ ■ after
│ ╵
╵

control query(source: &[row], needle: &row, descending: bool)
    ■ hit {lower: usize, upper: usize, index: usize, id: &string ∈ source}
    ■ miss {lower: usize, upper: usize, insertion: usize}
│ rule := by_rank {descending}
│ Δ search.lower_bound(source, rule, needle): position {lo}
│ Δ search.upper_bound(source, rule, needle): position {hi}
│ Δ search.first_equal(source, rule, needle): found {index, value} │ missing {insertion} → ■ miss {lo, hi, insertion}
│ ■ hit {lo, hi, index, value.id}
╵

control after_search(values: [row], needle: row) ■ read {rank: u8} │ missing
│ ~source: [row] := values
│ ~probe: row := needle
│ rule := by_rank {false}
│ Δ search.first_equal(&source, rule, probe): found {index, value} │ missing {insertion} → ■ missing
│ probe.rank ← 9
│ ■ read {value.rank}
╵
"#;

fn core(source: &str) -> String {
    surface::elaborate_with_files(ENTRY, &mut |path| {
        if path == ENTRY {
            Ok(source.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
    .unwrap()
    .closed_program()
    .unwrap()
    .print()
}

fn query_case(ranks: &[u8], needle: u8, descending: bool) -> (String, String) {
    // Count against the preorder directly. Duplicate ranks have distinct owned identities.
    let lo = ranks
        .iter()
        .filter(|&&key| {
            if descending {
                key > needle
            } else {
                key < needle
            }
        })
        .count();
    let hi = lo + ranks.iter().filter(|&&key| key == needle).count();
    let rows = ranks
        .iter()
        .enumerate()
        .map(|(i, rank)| format!("row {{{rank}, \"r{i}\"}}"))
        .collect::<Vec<_>>()
        .join(", ");
    let args = format!("query([{rows}], row {{{needle}, \"needle\"}}, {descending})");
    let end = if lo == hi {
        format!("done miss {{{lo}, {hi}, {lo}}}")
    } else {
        format!("done hit {{{lo}, {hi}, {lo}, \"r{lo}\"}}")
    };
    (args, end)
}

#[test]
fn bounds_and_first_equal_follow_the_comparator_and_retain_the_first_identity() {
    let mut source = format!("{CONSUMER}\n//! check\n");
    let mut cases = 0;
    for len in 0..=4 {
        for low in 0..=len {
            for middle in 0..=len - low {
                let mut ranks = vec![2; low];
                ranks.resize(low + middle, 4);
                ranks.resize(len, 6);
                for descending in [false, true] {
                    if descending {
                        ranks.reverse();
                    }
                    for needle in 1..=7 {
                        let (args, end) = query_case(&ranks, needle, descending);
                        writeln!(source, "//! run {args} => {end}").unwrap();
                        cases += 1;
                    }
                }
            }
        }
    }
    let report = script::check_surface_entry(ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (cases, cases));
    assert_eq!(cases, 490);
}

#[test]
fn only_the_source_loan_stays_live_after_the_search() {
    let args = r#"after_search([row {3, "left"}, row {3, "right"}], row {3, "needle"})"#;
    let valid = format!("{CONSUMER}\n//! run {args} => done read {{3}}\n");
    let report = script::check_surface_entry(ENTRY, &valid);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let (typed, _) = script::native_runs(&core(&valid)).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();

    let stale = CONSUMER.replace("probe.rank ← 9", r#"source.push(row {9, "later"})"#);
    let stale = format!("{stale}\n//! run {args} => stuck X4 B1\n");
    let report = script::check_surface_entry(ENTRY, &stale);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    assert!(report.stuck_in.contains_key("after_search"));
    let (typed, _) = script::native_runs(&core(&stale)).unwrap();
    assert_eq!(check::check(&typed).unwrap_err().clause, "L3");
}

#[test]
fn native_bounds_and_first_equal_return_the_same_indices_and_payloads() {
    let mut program = core(CONSUMER);
    let mut expected = Vec::new();
    for descending in [false, true] {
        let mut keys = [2, 2, 4, 6, 6];
        if descending {
            keys.reverse();
        }
        for ranks in [&[][..], &keys[..]] {
            for needle in [1, 2, 3, 4, 6, 7] {
                let (args, end) = query_case(ranks, needle, descending);
                writeln!(program, "//! run {args} => {end}").unwrap();
                expected.push(end);
            }
        }
    }
    let (typed, runs) = script::native_runs(&program).unwrap();
    // The comparison chooses the next base by a select ([E-Select]), which
    // compiled code asks to keep free of a jump: one marked select in the
    // search loop of each instance of `bound` that the consumer reaches.
    let ir = codegen::emit_llvm(&typed, 64).unwrap();
    let marked = ir
        .lines()
        .filter(|line| line.contains(" = select i1 ") && line.ends_with(", !unpredictable !{}"))
        .count();
    assert!(marked >= 1, "{marked} marked selects");
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), expected.len());
            for ((end, trace), want) in results.iter().zip(&expected) {
                assert_eq!(&end.to_string(), want, "usize {bits} -O{opt}");
                assert!(trace.is_empty());
            }
        }
    }
}
