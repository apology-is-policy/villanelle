//! Exercise the public CLI decisions of the maintained settings application.
use villanelle_v2::{check, codegen, differential, host, script, surface};

const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/applications/settings/main.rails"
);
const SOURCE: &str = include_str!("../applications/settings/main.rails");
const CASES: &str = r##"
//! check
//! run main("s") with [file_read -> missing; json_encode -> encoded {"{}"}] => done done trace [file_read("s", 1048576) -> missing {}; emit("{}") -> done]
//! run main("s") with [file_read -> read {"object"}; json_decode -> decoded {{"a" ↦ "word"}}; json_encode -> encoded {"shown"}] => done done trace [file_read("s", 1048576) -> read {"object"}; emit("shown") -> done]
//! run main("s") with [file_read -> read {"bad"}; json_decode -> invalid {"line one"}] => done failed trace [file_read("s", 1048576) -> read {"bad"}; emit("line one") -> done]
//! run main("s") with [file_read -> missing; json_encode -> encode_failed {"codec error"}] => done failed trace [file_read("s", 1048576) -> missing {}; emit("codec error") -> done]
//! run main("s") with [file_read -> too_large] => done failed trace [file_read("s", 1048576) -> too_large {}; emit("The settings file exceeds 1 MiB.") -> done]
//! run get("s", "a") with [file_read -> read {"object"}; json_decode -> decoded {{"a" ↦ "fox🦊"}}] => done done trace [file_read("s", 1048576) -> read {"object"}; emit("fox🦊") -> done]
//! run get("s", "a") with [file_read -> missing] => done missing trace [file_read("s", 1048576) -> missing {}; emit("No setting has that key.") -> done]
//! run get("s", "") => done invalid_key trace [emit("A key must be nonempty and have no surrounding whitespace.") -> done]
//! run get("s", "a") with [file_read -> read_failed {"permission"}] => done failed trace [file_read("s", 1048576) -> read_failed {"permission"}; emit("permission") -> done]
//! run set("s", "a", "new") with [file_read -> missing; json_encode -> encoded {"new"}; file_replace -> replaced] => done saved trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> replaced {}]
//! run set("s", "a", "new") with [file_read -> missing; json_encode -> encoded {"new"}; file_replace -> commit_uncertain {"rename fault"}] => done commit_uncertain {"rename fault"} trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> commit_uncertain {"rename fault"}]
//! run remove("s", "absent") with [file_read -> missing] => done missing trace [file_read("s", 1048576) -> missing {}]
"##;

#[test]
fn the_cli_prints_the_expected_message_and_preserves_every_file_result() {
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n{CASES}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (12, 12));
    let elaborated = surface::elaborate_file(FILE).unwrap();
    let (typed, runs) = script::native_surface_runs(&elaborated, CASES).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    assert_eq!(runs.len(), 12);
    for bits in [32, 64] {
        let expected: Vec<_> = runs
            .iter()
            .map(|run| {
                let mut replies = host::Script {
                    answers: run.answers.clone().into(),
                };
                let result = differential::compare(
                    &typed,
                    &run.entry,
                    run.arguments.clone(),
                    &mut replies,
                    &run.config(bits),
                );
                assert_eq!(result.verdict, differential::Verdict::Same);
                assert!(replies.answers.is_empty());
                (result.oracle.end.to_string(), result.oracle.trace)
            })
            .collect();
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(actual.len(), expected.len());
            for ((end, trace), (want, events)) in actual.iter().zip(&expected) {
                assert_eq!((&end.to_string(), trace), (want, events));
            }
        }
    }
}

#[test]
fn a_missing_key_and_a_broken_file_are_distinct_cli_dispositions() {
    let wrong = SOURCE.replace(
        "emit(\"No setting has that key.\"); ■ missing",
        "emit(\"No setting has that key.\"); ■ failed",
    );
    assert_ne!(wrong, SOURCE);
    let r = script::check_surface_entry(FILE, &format!("{wrong}\n{CASES}"));
    let [error] = r.failures.as_slice() else {
        panic!(
            "expected the missing-key disposition to fail: {:?}",
            r.failures
        );
    };
    assert!(
        error.contains("done missing") && error.contains("done failed"),
        "{error}"
    );
}
