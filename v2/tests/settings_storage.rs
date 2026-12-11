//! The settings application routes file and codec outcomes independently.
use villanelle_v2::{check, codegen, differential, host, script, surface};

const SOURCE: &str = include_str!("../applications/settings/json_file.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/applications/settings/json_file.rails"
);
const CASES: &str = r##"
//! check
//! run load("s", 13) with [file_read -> read {"payload"}; json_decode -> decoded {{"k" ↦ "é"}}] => done loaded {{"k" ↦ "é"}} trace [file_read("s", 13) -> read {"payload"}]
//! run load("s", 13) with [file_read -> read {"bad"}; json_decode -> invalid {"not an object"}] => done invalid {"not an object"} trace [file_read("s", 13) -> read {"bad"}]
//! run load("s", 0) with [file_read -> missing] => done missing trace [file_read("s", 0) -> missing {}]
//! run load("s", 8) with [file_read -> read_failed {"read denied"}] => done read_failed {"read denied"} trace [file_read("s", 8) -> read_failed {"read denied"}]
//! run load("s", 8) with [file_read -> too_large] => done too_large trace [file_read("s", 8) -> too_large {}]
//! run replace("s", {"k" ↦ "é"}, 12) with [json_encode -> encoded {"document"}; file_replace -> replaced] => done saved trace [file_replace("s", "document", 12) -> replaced {}]
//! run replace("s", {}, 0) with [json_encode -> encode_failed {"cannot encode"}] => done encode_failed {"cannot encode"} trace []
//! run replace("s", {}, 4) with [json_encode -> encoded {"body"}; file_replace -> write_failed {"prepare failed"}] => done write_failed {"prepare failed"} trace [file_replace("s", "body", 4) -> write_failed {"prepare failed"}]
//! run replace("s", {}, 4) with [json_encode -> encoded {"body"}; file_replace -> commit_uncertain {"rename failed"}] => done commit_uncertain {"rename failed"} trace [file_replace("s", "body", 4) -> commit_uncertain {"rename failed"}]
//! run replace("s", {}, 3) with [json_encode -> encoded {"body"}; file_replace -> too_large] => done too_large trace [file_replace("s", "body", 3) -> too_large {}]
"##;

#[test]
fn the_storage_module_preserves_every_outcome_and_the_exact_file_calls() {
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n{CASES}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (10, 10));
    assert_eq!(surface::format_file(FILE).unwrap(), SOURCE);
    let compiled = surface::elaborate_file(FILE).unwrap();
    let typed = compiled.resolve().unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    let core = compiled.closed_program().unwrap().print();
    let (_, runs) = script::native_runs(&format!("{core}\n{CASES}")).unwrap();
    assert_eq!(runs.len(), 10);
    for bits in [32, 64] {
        let expected: Vec<_> = runs
            .iter()
            .map(|run| {
                let mut replies = host::Script {
                    answers: run.answers.clone().into(),
                };
                let observed = differential::compare(
                    &typed,
                    &run.entry,
                    run.arguments.clone(),
                    &mut replies,
                    &run.config(bits),
                );
                assert_eq!(observed.verdict, differential::Verdict::Same);
                assert!(replies.answers.is_empty());
                (observed.oracle.end.to_string(), observed.oracle.trace)
            })
            .collect();
        for opt in [0, 2] {
            let result = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(result.len(), expected.len());
            for ((end, trace), (want, events)) in result.iter().zip(&expected) {
                assert_eq!((&end.to_string(), trace), (want, events));
            }
        }
    }
}

#[test]
fn reporting_success_for_an_uncertain_replacement_fails_the_application_contract() {
    let wrong = SOURCE.replace("│ ├ commit_uncertain", "│ ├ commit_uncertain → saved");
    assert_ne!(wrong, SOURCE);
    let report = script::check_surface_entry(FILE, &format!("{wrong}\n{CASES}"));
    assert_eq!(report.runs, 10);
    let [error] = report.failures.as_slice() else {
        panic!("expected one changed outcome: {:?}", report.failures);
    };
    assert!(
        error.contains("commit_uncertain") && error.contains("done saved"),
        "{error}"
    );
}
