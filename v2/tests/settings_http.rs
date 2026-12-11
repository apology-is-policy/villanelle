//! HTTP read decisions use the same bounds, status codes and bodies as the maintained service.
#[path = "support/settings.rs"]
mod settings;

use villanelle_v2::script;

const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/applications/settings/http.rails"
);
const SOURCE: &str = include_str!("../applications/settings/http.rails");
const CASES: &str = r##"
//! check
//! run list_settings("s") with [file_read -> missing; json_encode -> encoded {"{}"}] => done json {200, "{}"} trace [file_read("s", 1048576) -> missing {}]
//! run list_settings("s") with [file_read -> read {"object"}; json_decode -> decoded {{"language" ↦ "čeština"}}; json_encode -> encoded {"stored"}] => done json {200, "stored"} trace [file_read("s", 1048576) -> read {"object"}]
//! run list_settings("s") with [file_read -> too_large] => done text {500, "Settings file exceeds 1 MiB"} trace [file_read("s", 1048576) -> too_large {}]
//! run list_settings("s") with [file_read -> read_failed {"permission"}] => done text {500, "permission"} trace [file_read("s", 1048576) -> read_failed {"permission"}]
//! run list_settings("s") with [file_read -> read {"bad"}; json_decode -> invalid {"duplicate key"}] => done text {500, "duplicate key"} trace [file_read("s", 1048576) -> read {"bad"}]
//! run list_settings("s") with [file_read -> missing; json_encode -> encode_failed {"cannot encode"}] => done text {500, "cannot encode"} trace [file_read("s", 1048576) -> missing {}]
//! run lookup_setting("s", ∅, "ignored") => done text {415, "Content-Type must be application/json"} trace []
//! run lookup_setting("s", {"content-type" ↦ "text/plain"}, "ignored") => done text {415, "Content-Type must be application/json"} trace []
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "broken") with [json_decode -> invalid {"bad string"}] => done text {400, "bad string"} trace []
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "empty") with [json_decode -> decoded {∅}] => done text {400, "Expected exactly one string field: key"} trace []
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "extra") with [json_decode -> decoded {{"key" ↦ "x", "extra" ↦ "y"}}] => done text {400, "Expected exactly one string field: key"} trace []
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "wrong") with [json_decode -> decoded {{"other" ↦ "x"}}] => done text {400, "Expected exactly one string field: key"} trace []
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ " x"}}] => done text {400, "Invalid setting key"} trace []
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> missing] => done text {404, "Setting not found"} trace [file_read("s", 1048576) -> missing {}]
//! run lookup_setting("s", {"content-type" ↦ "application/json; charset=utf-8"}, "key") with [json_decode -> decoded {{"key" ↦ "é"}}; file_read -> read {"store"}; json_decode -> decoded {{"é" ↦ "čaj"}}; json_encode -> encoded {"body"}] => done json {200, "body"} trace [file_read("s", 1048576) -> read {"store"}]
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read {"store"}; json_decode -> decoded {{"x" ↦ "v"}}; json_encode -> encode_failed {"output"}] => done text {500, "output"} trace [file_read("s", 1048576) -> read {"store"}]
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read {"store"}; json_decode -> invalid {"input"}] => done text {500, "input"} trace [file_read("s", 1048576) -> read {"store"}]
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read_failed {"denied"}] => done text {500, "denied"} trace [file_read("s", 1048576) -> read_failed {"denied"}]
//! run lookup_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> too_large] => done text {500, "Settings file exceeds 1 MiB"} trace [file_read("s", 1048576) -> too_large {}]
"##;

#[test]
fn read_responses_preserve_media_validation_file_traces_and_exact_messages() {
    settings::check_native_cases(FILE, SOURCE, CASES, 19);
}

#[test]
fn accepting_extra_key_fields_changes_the_response_before_any_storage_access() {
    let source = SOURCE.replace("len(values) ≠ 1", "len(values) = 0");
    assert_ne!(source, SOURCE);
    let r = script::check_surface_entry(FILE, &format!("{source}\n{CASES}"));
    let [error] = r.failures.as_slice() else {
        panic!(
            "expected exactly the extra-field case to fail: {:?}",
            r.failures
        );
    };
    assert!(
        error.contains("Expected exactly one string field: key"),
        "{error}"
    );
}
