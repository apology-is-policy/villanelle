//! Settings configuration limits take effect before the application acquires a listener.
#[path = "support/settings.rs"]
mod settings;

use villanelle_v2::script;

const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/applications/settings/server.rails"
);
const SOURCE: &str = include_str!("../applications/settings/server.rails");
const CASES: &str = r##"
//! check
//! run open_listener(65536, 1, 1) => done invalid_configuration trace []
//! run open_listener(0, 0, 1) => done invalid_configuration trace []
//! run open_listener(0, 1000001, 1) => done invalid_configuration trace []
//! run open_listener(0, 1, 0) => done invalid_configuration trace []
//! run open_listener(0, 1, 60001) => done invalid_configuration trace []
//! run open_listener(4294967295, 4294967295, 4294967295) => done invalid_configuration trace []
//! run open_listener(0, 1, 1) with [http_listen -> listening {http_listener#11, "127.0.0.1:31000"}] => done listening {http_listener#11, "127.0.0.1:31000"} trace [http_listen(0) -> listening {http_listener#11, "127.0.0.1:31000"}]
//! run open_listener(65535, 1000000, 60000) with [http_listen -> listening {http_listener#22, "127.0.0.1:65535"}] => done listening {http_listener#22, "127.0.0.1:65535"} trace [http_listen(65535) -> listening {http_listener#22, "127.0.0.1:65535"}]
//! run open_listener(8123, 64, 5000) with [http_listen -> failed {"address in use"}] => done failed {"address in use"} trace [http_listen(8123) -> failed {"address in use"}]
"##;

#[test]
fn the_server_returns_each_invalid_configuration_before_calling_listen() {
    settings::check_native_cases(FILE, SOURCE, CASES, 9);
    for bound in [
        "port > 65535",
        "max_connections > 1000000",
        "idle_ms > 60000",
    ] {
        let wrong = SOURCE.replace(bound, &bound.replace('>', "≥"));
        assert_ne!(wrong, SOURCE);
        let report = script::check_surface_entry(FILE, &format!("{wrong}\n{CASES}"));
        let [failure] = report.failures.as_slice() else {
            panic!(
                "expected the inclusive upper boundary to fail: {:?}",
                report.failures
            );
        };
        assert!(
            failure.contains("done listening") && failure.contains("invalid_configuration"),
            "{failure}"
        );
    }
}

const PREPARE: &str = r##"
//! check
//! run prepare("s", "local", http_connection#9) with [http_receive -> malformed {"invalid HTTP version"}] => done prepared {400, "invalid HTTP version", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> headers_too_large] => done prepared {431, "Request headers too large", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> body_too_large] => done prepared {413, "Request body exceeds 1 MiB", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> unsupported_transfer] => done prepared {501, "Transfer-Encoding is unsupported", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> unsupported_expectation] => done prepared {417, "Expect is unsupported", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> timed_out] => done prepared {408, "Request deadline exceeded", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> cancelled] => done prepared {503, "Service is shutting down", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> disconnected] => done disconnected
//! run prepare("s", "local", http_connection#9) with [http_receive -> failed {"socket lost"}] => done failed {"socket lost"}
//! run prepare("s", "local", http_connection#9) with [http_receive -> request {"GET", "/settings", {"host" ↦ "local"}, ""}; file_read -> missing; json_encode -> encoded {"empty config"}] => done prepared {200, "empty config", "application/json", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> request {"GET", "/settings", {"host" ↦ "another"}, ""}] => done prepared {403, "Host must match the listening address", "text/plain; charset=utf-8", ""}
//! run prepare("s", "local", http_connection#9) with [http_receive -> request {"DELETE", "/settings", {"host" ↦ "local"}, ""}] => done prepared {405, "Method not allowed", "text/plain; charset=utf-8", "GET, PUT"}
//! run prepare("s", "local", http_connection#9) with [http_receive -> request {"PUT", "/settings", {"host" ↦ "local", "content-type" ↦ "application/json"}, "data"}; json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> commit_uncertain {"rename fault"}] => done prepared {500, "commit_uncertain: reload before retrying; rename fault", "text/plain; charset=utf-8", ""}
"##;

#[test]
fn the_connection_prepares_the_status_media_and_body_for_each_receive_outcome() {
    settings::check_native_cases(FILE, SOURCE, PREPARE, 13);
    let wrong = SOURCE.replace("prepared {503,", "prepared {500,");
    assert_ne!(wrong, SOURCE);
    let report = script::check_surface_entry(FILE, &format!("{wrong}\n{PREPARE}"));
    let [failure] = report.failures.as_slice() else {
        panic!(
            "expected only the cancellation case to fail: {:?}",
            report.failures
        );
    };
    assert!(
        failure.contains("503") && failure.contains("500"),
        "{failure}"
    );
}

const EXCHANGE: &str = r##"
//! check
//! run exchange("s", "local", http_connection#9) with [http_receive -> disconnected] => done disconnected trace [http_receive(http_connection#9) -> disconnected]
//! run exchange("s", "local", http_connection#9) with [http_receive -> failed {"read error"}] => done failed {"read error"} trace [http_receive(http_connection#9) -> failed {"read error"}]
//! run exchange("s", "local", http_connection#9) with [http_receive -> cancelled; http_send -> sent] => done sent trace [http_receive(http_connection#9) -> cancelled; http_send(http_connection#9, 503, "Service is shutting down", "text/plain; charset=utf-8", "") -> sent]
//! run exchange("s", "local", http_connection#9) with [http_receive -> malformed {"bad frame"}; http_send -> failed {"write error"}] => done failed {"write error"} trace [http_receive(http_connection#9) -> malformed {"bad frame"}; http_send(http_connection#9, 400, "bad frame", "text/plain; charset=utf-8", "") -> failed {"write error"}]
//! run exchange("s", "local", http_connection#9) with [http_receive -> request {"PUT", "/settings", {"host" ↦ "local", "content-type" ↦ "application/json"}, "data"}; json_decode -> decoded {{"key" ↦ "x", "value" ↦ "y"}}; file_read -> missing; json_encode -> encoded {"new"}; file_replace -> commit_uncertain {"rename fault"}; http_send -> sent] => done sent trace [http_receive(http_connection#9) -> request {"PUT", "/settings", {"host" ↦ "local", "content-type" ↦ "application/json"}, "data"}; file_read("s", 1048576) -> missing; file_replace("s", "new", 1048576) -> commit_uncertain {"rename fault"}; http_send(http_connection#9, 500, "commit_uncertain: reload before retrying; rename fault", "text/plain; charset=utf-8", "") -> sent]
"##;

#[test]
fn the_exchange_sends_prepared_responses_and_keeps_failures_distinct() {
    settings::check_native_cases(FILE, SOURCE, EXCHANGE, 5);
}

const SERVICE: &str = r##"
//! check
//! run serve("data", http_listener#1, "local", 0, 1000) => done completed trace []
//! run serve("data", http_listener#1, "local", 1, 1000) with [http_accept -> idle] => done idle trace [http_accept(http_listener#1, 1000) -> idle]
//! run serve("data", http_listener#1, "local", 2, 1000) with [http_accept -> failed {"accept failed"}] => done failed {"accept failed"}
//! run serve("data", http_listener#1, "local", 2, 1000) with [http_accept -> cancelled] => done stopped
//! run serve_connection(http_connection#2, "data", "local") with [http_receive -> disconnected; http_finish -> closed] => done handled trace [http_receive(http_connection#2) -> disconnected; http_finish(http_connection#2) -> closed]
//! run serve_connection(http_connection#2, "data", "local") with [http_receive -> failed {"read error"}; http_finish -> failed {"finish error"}] => done handled trace [http_receive(http_connection#2) -> failed {"read error"}; http_finish(http_connection#2) -> failed {"finish error"}; emit("read error") -> done; emit("finish error") -> done]
//! run serve_connection(http_connection#2, "data", "local") with [http_receive -> cancelled; http_send -> sent; http_finish -> closed] => done handled trace [http_receive(http_connection#2) -> cancelled; http_send(http_connection#2, 503, "Service is shutting down", "text/plain; charset=utf-8", "") -> sent; http_finish(http_connection#2) -> closed]
//! run serve("data", http_listener#1, "local", 1, 1000) with [http_accept -> accepted {http_connection#2}; http_receive -> disconnected; http_finish -> closed] => done completed trace [http_accept(http_listener#1, 1000) -> accepted {http_connection#2}; http_receive(http_connection#2) -> disconnected; http_finish(http_connection#2) -> closed]
//! run serve("data", http_listener#1, "local", 2, 1000) with [http_accept -> accepted {http_connection#2}; http_accept -> idle; http_receive -> disconnected; http_finish -> closed] => done idle trace [http_accept(http_listener#1, 1000) -> accepted {http_connection#2}; http_accept(http_listener#1, 1000) -> idle; http_receive(http_connection#2) -> disconnected; http_finish(http_connection#2) -> closed]
//! run serve("data", http_listener#1, "local", 2, 1000) with [http_accept -> accepted {http_connection#2}; http_accept -> failed {"out of descriptors"}; http_receive -> disconnected; http_finish -> closed] => done failed {"out of descriptors"} trace [http_accept(http_listener#1, 1000) -> accepted {http_connection#2}; http_accept(http_listener#1, 1000) -> failed {"out of descriptors"}; http_receive(http_connection#2) -> disconnected; http_finish(http_connection#2) -> closed]
//! run start("s",65536,1,1) => done invalid_configuration trace []
//! run start("s",8123,1,10) with [http_listen -> failed {"busy"}] => done failed {"busy"} trace [http_listen(8123) -> failed {"busy"}]
//! run start("s",0,1,10) with [http_listen -> listening {http_listener#1, "local:80"}; http_accept -> idle; http_release -> released] => done idle trace [http_listen(0) -> listening {http_listener#1, "local:80"}; emit("http://local:80") -> done; http_accept(http_listener#1, 10) -> idle; http_release(http_listener#1) -> released]
"##;

#[test]
fn the_service_supervises_connections_drains_the_pool_and_releases_the_listener() {
    settings::check_native_cases(FILE, SOURCE, SERVICE, 13);
}
