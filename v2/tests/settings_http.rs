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

#[test]
fn the_route_checks_authority_and_origin_before_selecting_a_method_and_target() {
    // All four methods are tried against all four target classes with and without a body.
    // Header errors also take precedence over a malformed method or unknown target.
    use std::fmt::Write as _;
    let mut cases = String::new();
    let mut count = 0;
    for (headers, header_error) in [
        (r#"{"host" ↦ "localhost:8123"}"#, None),
        ("∅", Some(r#"text {400, "Host header required"}"#)),
        (
            r#"{"host" ↦ "localhost:8124", "origin" ↦ "here"}"#,
            Some(r#"text {403, "Host must match the listening address"}"#),
        ),
        (
            r#"{"host" ↦ "localhost:8123", "origin" ↦ ""}"#,
            Some(r#"text {403, "Browser-origin requests are unsupported"}"#),
        ),
    ] {
        for (target, results) in [
            (
                "/settings",
                [
                    "list",
                    "update",
                    r#"method_not_allowed {"GET, PUT"}"#,
                    r#"method_not_allowed {"GET, PUT"}"#,
                ],
            ),
            (
                "/lookup",
                [
                    r#"method_not_allowed {"POST"}"#,
                    r#"method_not_allowed {"POST"}"#,
                    "lookup",
                    r#"method_not_allowed {"POST"}"#,
                ],
            ),
            (
                "/remove",
                [
                    r#"method_not_allowed {"POST"}"#,
                    r#"method_not_allowed {"POST"}"#,
                    "remove",
                    r#"method_not_allowed {"POST"}"#,
                ],
            ),
            ("/Settings", [r#"text {404, "Unknown endpoint"}"#; 4]),
        ] {
            for (method, endpoint) in ["GET", "PUT", "POST", "get"].into_iter().zip(results) {
                for body in ["", "x"] {
                    let want = header_error.unwrap_or(if endpoint == "list" && !body.is_empty() {
                        r#"text {400, "GET must have an empty body"}"#
                    } else {
                        endpoint
                    });
                    writeln!(cases, r#"//! run select_endpoint("localhost:8123", "{method}", "{target}", {headers}, "{body}") => done {want} trace []"#).unwrap();
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 128);
    settings::check_native_cases(FILE, SOURCE, &cases, count);
}

#[test]
fn an_update_takes_its_two_fields_and_rejects_malformed_objects_before_storage() {
    const UPDATES: &str = r##"
//! run update_body(∅, "no codec") => done wrong_media trace []
//! run update_body({"content-type" ↦ "other"}, "no codec") => done wrong_media trace []
//! run update_body({"content-type" ↦ "application/json"}, "broken") with [json_decode -> invalid {"duplicate key"}] => done invalid {"duplicate key"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "empty") with [json_decode -> decoded {∅}] => done invalid {"Expected exactly two string fields: key and value"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "one") with [json_decode -> decoded {{"key" ↦ "x"}}] => done invalid {"Expected exactly two string fields: key and value"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "three") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y", "extra" ↦ "z"}}] => done invalid {"Expected exactly two string fields: key and value"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "no key") with [json_decode -> decoded {{"other" ↦ "x", "value" ↦ "y"}}] => done invalid {"Missing key field"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "no value") with [json_decode -> decoded {{"key" ↦ "x", "other" ↦ "y"}}] => done invalid {"Missing value field"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "neither") with [json_decode -> decoded {{"first" ↦ "x", "second" ↦ "y"}}] => done invalid {"Missing key field"} trace []
//! run update_body({"content-type" ↦ "application/json"}, "two") with [json_decode -> decoded {{"key" ↦ "é", "value" ↦ "čaj"}}] => done fields {"é", "čaj"} trace []
//! run update_body({"content-type" ↦ "application/json; charset=utf-8"}, "empty value") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ ""}}] => done fields {"x", ""} trace []
"##;
    settings::check_native_cases(FILE, SOURCE, UPDATES, 11);
    let reversed = SOURCE.replace("→ fields {key, value}", "→ fields {value, key}");
    assert_ne!(reversed, SOURCE);
    let result = script::check_surface_entry(FILE, &format!("{reversed}\n{UPDATES}"));
    assert_eq!(result.failures.len(), 2, "{:?}", result.failures);
    assert!(
        result
            .failures
            .iter()
            .all(|message| message.contains("expected done fields"))
    );
}

#[test]
fn the_update_handler_reports_storage_results_and_preserves_uncertain_replacement() {
    const WRITE: &str = r##"
//! run update_setting("s", ∅, "no codec") => done text {415, "Content-Type must be application/json"} trace []
//! run update_setting("s", {"content-type" ↦ "application/json"}, "broken") with [json_decode -> invalid {"bad object"}] => done text {400, "bad object"} trace []
//! run update_setting("s", {"content-type" ↦ "application/json"}, "one") with [json_decode -> decoded {{"key" ↦ "x"}}] => done text {400, "Expected exactly two string fields: key and value"} trace []
//! run update_setting("s", {"content-type" ↦ "application/json"}, "bad key") with [json_decode -> decoded {{"key" ↦ " x", "value" ↦ "y"}}] => done text {400, "Invalid setting key"} trace []
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> replaced] => done json {200, "{\"saved\":true}"} trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> replaced {}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> read {"previous"}; json_decode -> invalid {"bad file"}] => done text {500, "bad file"} trace [file_read("s", 1048576) -> read {"previous"}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> too_large] => done text {413, "Settings size limit exceeded"} trace [file_read("s", 1048576) -> too_large {}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> read_failed {"read denied"}] => done text {500, "read denied"} trace [file_read("s", 1048576) -> read_failed {"read denied"}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encode_failed {"codec error"}] => done text {500, "codec error"} trace [file_read("s", 1048576) -> missing {}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> write_failed {"write denied"}] => done text {500, "write denied"} trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> write_failed {"write denied"}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> commit_uncertain {"rename fault"}] => done uncertain {"rename fault"} trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> commit_uncertain {"rename fault"}]
//! run update_setting("s", {"content-type" ↦ "application/json"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> too_large] => done text {413, "Settings size limit exceeded"} trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> too_large {}]
"##;
    settings::check_native_cases(FILE, SOURCE, WRITE, 12);
}

#[test]
fn the_remove_handler_persists_only_a_found_key_and_preserves_storage_outcomes() {
    const REMOVE: &str = r##"
//! run remove_setting("s", ∅, "no codec") => done text {415, "Content-Type must be application/json"} trace []
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "broken") with [json_decode -> invalid {"bad object"}] => done text {400, "bad object"} trace []
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "other") with [json_decode -> decoded {{"other" ↦ "x"}}] => done text {400, "Expected exactly one string field: key"} trace []
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ ""}}] => done text {400, "Invalid setting key"} trace []
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> missing] => done text {404, "Setting not found"} trace [file_read("s", 1048576) -> missing {}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read {"object"}; json_decode -> invalid {"bad stored object"}] => done text {500, "bad stored object"} trace [file_read("s", 1048576) -> read {"object"}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read_failed {"read denied"}] => done text {500, "read denied"} trace [file_read("s", 1048576) -> read_failed {"read denied"}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> too_large] => done text {413, "Settings size limit exceeded"} trace [file_read("s", 1048576) -> too_large {}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "é"}}; file_read -> read {"object"}; json_decode -> decoded {{"é" ↦ "v", "z" ↦ "kept"}}; json_encode -> encoded {"new"}; file_replace -> replaced] => done json {200, "{\"removed\":true}"} trace [file_read("s", 1048576) -> read {"object"}; file_replace("s", "new", 1048576) -> replaced {}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read {"object"}; json_decode -> decoded {{"x" ↦ "v"}}; json_encode -> encode_failed {"codec error"}] => done text {500, "codec error"} trace [file_read("s", 1048576) -> read {"object"}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read {"object"}; json_decode -> decoded {{"x" ↦ "v"}}; json_encode -> encoded {"new"}; file_replace -> commit_uncertain {"rename fault"}] => done uncertain {"rename fault"} trace [file_read("s", 1048576) -> read {"object"}; file_replace("s", "new", 1048576) -> commit_uncertain {"rename fault"}]
//! run remove_setting("s", {"content-type" ↦ "application/json"}, "key") with [json_decode -> decoded {{"key" ↦ "x"}}; file_read -> read {"object"}; json_decode -> decoded {{"x" ↦ "v"}}; json_encode -> encoded {"new"}; file_replace -> write_failed {"write denied"}] => done text {500, "write denied"} trace [file_read("s", 1048576) -> read {"object"}; file_replace("s", "new", 1048576) -> write_failed {"write denied"}]
"##;
    settings::check_native_cases(FILE, SOURCE, REMOVE, 12);
}

#[test]
fn dispatch_preserves_rejection_precedence_and_uncertain_storage_results() {
    const ROUTES: &str = r##"
//! run dispatch("s", "local", "PUT", "/settings", {"host" ↦ "other"}, "data") => done text {403, "Host must match the listening address"} trace []
//! run dispatch("s", "local", "GET", "/settings", {"host" ↦ "local", "origin" ↦ "client"}, "") => done text {403, "Browser-origin requests are unsupported"} trace []
//! run dispatch("s", "local", "GET", "/remove", {"host" ↦ "local"}, "") => done method_not_allowed {"POST"} trace []
//! run dispatch("s", "local", "POST", "/lookup", {"host" ↦ "local"}, "data") => done text {415, "Content-Type must be application/json"} trace []
//! run dispatch("s", "local", "PUT", "/settings", {"content-type" ↦ "application/json", "host" ↦ "local"}, "data") with [json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> commit_uncertain {"rename fault"}] => done uncertain {"rename fault"} trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new", 1048576) -> commit_uncertain {"rename fault"}]
"##;
    settings::check_native_cases(FILE, SOURCE, ROUTES, 5);
}
