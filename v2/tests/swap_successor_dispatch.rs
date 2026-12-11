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

#[test]
fn reordered_arms_keep_the_history_and_captures_keep_the_result_tag() {
    let report = script::check(EXCHANGES);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (7, 7));
    let (typed, runs) = script::native_runs(EXCHANGES).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let native = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), 7);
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
