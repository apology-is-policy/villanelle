//! Exercise the public CLI decisions of the maintained settings application.
#[path = "support/settings.rs"]
mod settings;

use villanelle_v2::script;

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
    settings::check_native_cases(FILE, SOURCE, CASES, 12);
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
