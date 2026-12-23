//! One Powersort run, through the actual library and its owning comparator instances.
#[path = "library_support/ordering.rs"]
mod ordering;
use std::fmt::Write;
use villanelle_v2::{check, codegen, script};

const ORDERING: &str = include_str!("../library/ordering.rails");
const ROWS: &str = r#"
struct row {rank: u8, id: string}
struct by_rank {descending: bool}

implement comparator for by_rank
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

control rows(input: [row], first: usize, down: bool) ⊢ first ≤ len(input)
    ■ ordered {end: usize, output: [row]} │ finished {output: [row]}
│ ~values := input
│ rule := by_rank {down}
│ Δ prepare_run(~values, first, rule): prepared {end} │ finished → ■ finished {values}
│ ■ ordered {end, values}
╵
"#;

fn display_rows(rows: &[(usize, u8)]) -> String {
    format!(
        "[{}]",
        rows.iter()
            .map(|(id, rank)| format!(r#"row {{{rank}, "id{id}"}}"#))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn expected_case(keys: &[u8], first: usize, descending: bool) -> (String, String) {
    let mut rows: Vec<_> = keys.iter().copied().enumerate().collect();
    let args = format!("rows({}, {first}, {descending})", display_rows(&rows));
    if first == rows.len() {
        return (args, format!("done finished {{{}}}", display_rows(&rows)));
    }
    // Inspect whole prefixes from longest to shortest. Strict descent stops on a tie.
    let compare = |a: &u8, b: &u8| if descending { b.cmp(a) } else { a.cmp(b) };
    let natural = (first + 1..=keys.len())
        .rev()
        .find(|&end| {
            let mut pairs = keys[first..end].windows(2);
            pairs.clone().all(|p| compare(&p[0], &p[1]).is_le())
                || pairs.all(|p| compare(&p[0], &p[1]).is_gt())
        })
        .unwrap();
    let end = natural.max((first + 32).min(keys.len()));
    rows[first..end].sort_by(|(_, a), (_, b)| compare(a, b));
    (
        args,
        format!("done ordered {{{end}, {}}}", display_rows(&rows)),
    )
}

fn boundary_cases() -> Vec<(String, String)> {
    let mut result = Vec::new();
    for descending in [false, true] {
        for len in [0, 1, 2, 31, 32, 33, 34, 65] {
            let keys = (0..len)
                .map(|i| ((i * 5 + 2) % 7) as u8)
                .collect::<Vec<_>>();
            result.push(expected_case(&keys, 0, descending));
            result.push(expected_case(&keys, len.min(2), descending));
        }
        let growing = (0..43).collect::<Vec<u8>>();
        let mut falling = growing.clone();
        falling.reverse();
        result.push(expected_case(&growing, 3, descending));
        result.push(expected_case(&falling, 3, descending));
        // A tie just after a strict run ≥32 must stay beyond the run boundary.
        for keys in [&growing, &falling] {
            let mut plateau = keys[..35].to_vec();
            plateau.extend([keys[34], keys[35]]);
            result.push(expected_case(&plateau, 1, descending));
        }
    }
    result
}

#[test]
fn preparation_preserves_identities_and_the_elements_outside_the_run() {
    let mut source = format!("{ORDERING}\n{ROWS}\n//! check\n");
    let mut cases = boundary_cases();
    for len in 0..=4 {
        for mut digits in 0..3_u32.pow(len) {
            let keys = (0..len)
                .map(|_| {
                    let rank = (digits % 3) as u8;
                    digits /= 3;
                    rank
                })
                .collect::<Vec<_>>();
            for first in 0..=keys.len() {
                for descending in [false, true] {
                    cases.push(expected_case(&keys, first, descending));
                }
            }
        }
    }
    for (args, end) in &cases {
        writeln!(source, "//! run {args} => {end}").unwrap();
    }
    let report = script::check_surface_entry(ordering::ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (cases.len(), cases.len()));
}

#[test]
fn compiled_preparation_observes_the_same_stable_rows_and_boundary() {
    let cases = boundary_cases();
    let mut core = ordering::elaborate(&format!("{ORDERING}\n{ROWS}"))
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    for (args, end) in &cases {
        writeln!(core, "//! run {args} => {end}").unwrap();
    }
    let (typed, runs) = script::native_runs(&core).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let native = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), cases.len());
            for ((end, trace), (args, expected)) in native.iter().zip(&cases) {
                assert_eq!(&end.to_string(), expected, "{args}, usize {bits} -O{opt}");
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn starting_past_the_end_is_stuck_and_rejected() {
    let source = format!(
        "{ORDERING}\n{ROWS}\n{}",
        r#"
control unchecked(input: [row], first: usize) ■ auto
│ forward rows(input, first, false)
╵
//! run unchecked([], 1) => stuck X7 E-Call
"#
    );
    let report = script::check_surface_entry(ordering::ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck_in.contains_key("unchecked"));
    let typed = ordering::elaborate(&source).unwrap().resolve().unwrap();
    assert_eq!(check::check(&typed).unwrap_err().clause, "P3");
}

#[test]
fn recovery_releases_the_prepared_resources_in_stable_order() {
    let sample = r#"
extern resource token on fault release
struct parcel {rank: u8, ticket: token}
struct ascending {}

implement comparator for ascending
│ type item := parcel
│ control compare(rule: &ascending, a: &parcel, b: &parcel) ■ before │ equal │ after
│ │ ? a.rank < b.rank → ■ before
│ │ ? a.rank = b.rank → ■ equal
│ │ ■ after
│ ╵
╵

control unwind(input: [parcel]) ■ done faults
│ ~values := ▾input
│ rule := ascending {}
│ Δ prepare_run(~values, 0, rule): prepared {end} │ finished
│ fault "stop"
╵
//! run unwind([parcel {3, token#1}, parcel {1, token#2}, parcel {1, token#3}, parcel {2, token#4}]) => faulted "stop" trace [token.release(token#2) -> released; token.release(token#3) -> released; token.release(token#4) -> released; token.release(token#1) -> released]
"#;
    let source = format!("{ORDERING}\n{sample}");
    let report = script::check_surface_entry(ordering::ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let mut core = ordering::elaborate(&source)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    writeln!(
        core,
        "{}",
        sample.lines().find(|l| l.starts_with("//! run")).unwrap()
    )
    .unwrap();
    let (typed, runs) = script::native_runs(&core).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        let spec = &runs[0];
        let result = villanelle_v2::differential::compare(
            &typed,
            &spec.entry,
            spec.arguments.clone(),
            &mut villanelle_v2::host::Script::default(),
            &spec.config(bits),
        );
        assert_eq!(result.verdict, villanelle_v2::differential::Verdict::Same);
        for opt in [0, 2] {
            let native = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), 1);
            assert_eq!(native[0].0.to_string(), r#"faulted "stop""#);
            assert_eq!(native[0].1, result.oracle.trace);
        }
    }
}

// The insertion reads the vector while it looks for the index, and then
// moves the new element there with the elements between in one block (the
// author's choice of 14 December 2026): its code has one block move in each
// direction and no exchange.
#[test]
fn the_insertion_scans_and_then_moves_one_block() {
    let typed = ordering::elaborate(&format!("{ORDERING}\n{ROWS}"))
        .unwrap()
        .resolve()
        .unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        let ir = codegen::emit_llvm(&typed, bits).unwrap();
        let wrapper = ir
            .split("\ndefine ")
            .find(|function| function.starts_with("i32 @vn2_call_insert_at_"))
            .expect("the C entry of the insertion");
        let callee = wrapper
            .split("call fastcc i32 @")
            .nth(1)
            .and_then(|rest| rest.split('(').next())
            .expect("the insertion's control");
        let body = ir
            .split("\ndefine ")
            .find(|function| function.starts_with(&format!("internal fastcc i32 @{callee}(")))
            .expect("the insertion's body");
        assert_eq!(
            body.matches("call void @llvm.memmove.p0.p0.i64(").count(),
            2
        );
        assert_eq!(body.matches("store %vn2.struct.").count(), 1, "{body}");
        assert!(!body.contains("swap_items_"), "{body}");
        // The miss of the move is proved impossible, and no tag is made for it.
        assert!(!body.contains("phi i32 [ 1, %slide_out_of_bounds_"));
        // The rule can be read before the scan: its direction is loaded once
        // for an insertion when LLVM takes the load out of the loop (oracle
        // section 16.211).
        let signature = body.lines().next().unwrap();
        assert!(
            signature.contains("ptr noalias readonly align 1 dereferenceable(1) %p3"),
            "{signature}"
        );
    }
}
