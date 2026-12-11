//! Built-in decisions and captured outcomes share the public swap contract.
use villanelle_v2::{
    check, codegen,
    differential::{Verdict, compare},
    host::Script,
    script,
};

const EXCHANGES: &str = "
control deferred(source: [u8], i: usize, j: usize, early: bool)
    ■ { changed {v: [u8]} │ missed {v: [u8]} │ other {v: [u8]} }
    ⊤ ▷ ~v: [u8] := source
    ⊤ ▷ d : Δ swap(&~v, i, j) ▸ out_of_bounds {} │ swapped {}
    ⊤ ▷ t : ? early
    t.true ▷ ■ other {v}
    d.out_of_bounds ▷ ■ missed {v}
    d.swapped ▷ ■ changed {v}

control captured(source: [u8], i: usize, j: usize)
    ■ { changed {v: [u8]} │ missed {v: [u8]} }
    ⊤ ▷ ~v: [u8] := source
    ⊤ ▷ result := capture swap(&~v, i, j)
    ⊤ ▷ d : Δ outcome(result) ▸ out_of_bounds {} │ swapped {}
    d.out_of_bounds ▷ ■ missed {v}
    d.swapped ▷ ■ changed {v}

//! run deferred([2,4], 0, 1, false) => done changed {[4,2]}
//! run deferred([2,4], 3, 0, false) => done missed {[2,4]}
//! run deferred([2,4], 1, 0, true) => done other {[4,2]}
//! run deferred([2,4], 3, 0, true) => done other {[2,4]}
//! run captured([2,4], 1, 0) => done changed {[4,2]}
//! run captured([2,4], 0, 0) => done changed {[2,4]}
//! run captured([2,4], 0, 3) => done missed {[2,4]}
";

const GUARDED: &str = "
control bounded(source: [u8], i: usize, j: usize)
    ■ { changed {v: [u8]} │ missed {v: [u8]} }
    ⊤ ▷ ~v: [u8] := source
    ⊤ ▷ t : ? i < len(v) ∧ j < len(v)
    t.false ▷ ■ missed {v}
    ⊤ ▷ d : Δ swap(&~v, i, j) ▸ swapped {} │ out_of_bounds {}
    d.out_of_bounds ▷ ⊥
    ⊤ ▷ ■ changed {v}

//! run bounded([2,4], 0, 1) => done changed {[4,2]}
//! run bounded([2,4], 1, 1) => done changed {[2,4]}
//! run bounded([], 0, 0) => done missed {[]}
";

#[test]
fn immediate_misses_keep_their_disposition_and_other_swaps_keep_the_result_tag() {
    check_native(EXCHANGES, 7);
    check_native(GUARDED, 3);

    let checked_ir = |source| {
        let program = villanelle_v2::load(source).unwrap();
        codegen::emit_llvm(&program, 64).unwrap()
    };
    let guarded = checked_ir(GUARDED);
    let mut lines = guarded.lines();
    lines
        .find(|line| line.starts_with("swap_out_of_bounds_") && line.ends_with(':'))
        .unwrap();
    let target = lines
        .next()
        .unwrap()
        .trim()
        .strip_prefix("br label %")
        .unwrap();
    assert!(guarded.contains(&format!("{target}:\n  unreachable\n")));
    assert!(!guarded.contains("phi i32 [ 1, %swap_out_of_bounds_"));
    assert_eq!(
        checked_ir(EXCHANGES)
            .matches("phi i32 [ 1, %swap_out_of_bounds_")
            .count(),
        2
    );
}

fn check_native(source: &str, count: usize) {
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    let (typed, runs) = script::native_runs(source).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let native = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), count);
            for (spec, (end, trace)) in runs.iter().zip(native) {
                let observed = compare(
                    &typed,
                    &spec.entry,
                    spec.arguments.clone(),
                    &mut Script::default(),
                    &spec.config(bits),
                );
                assert_eq!(observed.verdict, Verdict::Same);
                assert_eq!(
                    (end.to_string(), trace),
                    (observed.oracle.end.to_string(), observed.oracle.trace),
                    "usize {bits} -O{opt}"
                );
            }
        }
    }
}
