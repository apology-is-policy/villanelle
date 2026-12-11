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
