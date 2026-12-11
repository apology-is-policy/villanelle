//! Rails text interpolation from the retry client and the settings server (O13/RS3).

use villanelle_v2::{check, script, surface, text};

const SOURCE: &str = r#"
copy struct row {value: i64}

function read_row(r: row): i64 := r.value
function text_join(n: i64): string := "user function"

control render(n: i64, label: string) ■ got {joined: string, original: string}
│ joined := "α \{raw\} {read_row(row {n})} {"nested {label} // ┄"} {text_join(n)}"
│ ■ got {joined, label}
╵

control integers(i: i64, u: u64, index: usize) ■ got {text: string}
│ ■ got {"{i}/{u}/{index}"}
╵

control escaped(n: i64) ■ got {text: string}
│ ■ got {"\\{n} \{n\} {""}"}
╵
"#;

const RUNS: &str = r#"
//! run render(-7, "kůň{z}") => done got {"α {raw} -7 nested kůň{z} // ┄ user function", "kůň{z}"}
//! run integers(-9223372036854775808, 18446744073709551615, 4294967295) => done got {"-9223372036854775808/18446744073709551615/4294967295"}
//! run escaped(-2) => done got {"\\-2 {n} "}
"#;

fn observed(report: script::Report, count: usize) {
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, count);
    assert_eq!(report.compared, count);
}

#[test]
fn nested_holes_preserve_escaped_text_owners_and_the_user_function() {
    let source = surface::elaborate(SOURCE).unwrap();
    let core = source.print();
    assert!(core.contains("$text_join("), "{core}");
    assert_eq!(text::parse(&core).unwrap().print(), core);
    let formatted = surface::format(SOURCE).unwrap();
    assert!(
        formatted
            .contains(r#""α \{raw\} {read_row(row {n})} {"nested {label} // ┄"} {text_join(n)}""#)
    );
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(surface::elaborate(&formatted).unwrap().print(), core);

    let program = villanelle_v2::load_surface(SOURCE).unwrap();
    check::check(&program).unwrap();
    observed(script::check_surface(&format!("{SOURCE}{RUNS}")), 3);
    observed(script::check_surface(&format!("{formatted}{RUNS}")), 3);
    observed(script::check(&format!("{core}{RUNS}")), 3);
}

#[test]
fn interpolation_reads_one_complete_string_or_integer_expression() {
    let program = |written: &str| {
        format!("control sample(n: i64) ■ got {{s: string}}\n│ ■ got {{{written}}}\n╵\n")
    };
    for bad in [r#""{}""#, r#""{ }""#, r#""{n n}""#, r#""{n""#] {
        let source = program(bad);
        assert!(surface::elaborate(&source).is_err(), "{bad}");
        assert!(surface::format(&source).is_err(), "{bad}");
    }
    for bad in [r#""{true}""#, r#""{1.5}""#, r#""{[n]}""#, r#""{unknown}""#] {
        assert!(villanelle_v2::load_surface(&program(bad)).is_err(), "{bad}");
    }
    let source = program(r#""{n}""#);
    observed(
        script::check_surface(&format!(
            "{source}//! run sample(31) => done got {{\"31\"}}"
        )),
        1,
    );
}

#[test]
fn the_original_settings_programs_emit_substituted_messages_and_literal_json() {
    const HTTP: &str = r#"
//! run route("s", "local", "PUT", "/settings", {"host" ↦ "local", "content-type" ↦ "application/json"}, "object") with [json_decode -> decoded {{"key" ↦ "a", "value" ↦ "2"}}; read_json_file -> missing; replace_json_file -> commit_uncertain {"directory moved"}] => done text {500, "commit_uncertain: reload before retrying; directory moved"}
//! run route("s", "local", "POST", "/remove", {"host" ↦ "local", "content-type" ↦ "application/json"}, "object") with [json_decode -> decoded {{"key" ↦ "a"}}; read_json_file -> loaded {{"a" ↦ "2"}}; replace_json_file -> commit_uncertain {"lost {rename}"}] => done text {500, "commit_uncertain: reload before retrying; lost {rename}"}
//! run route("s", "local", "PUT", "/settings", {"host" ↦ "local", "content-type" ↦ "application/json"}, "object") with [json_decode -> decoded {{"key" ↦ "a", "value" ↦ "2"}}; read_json_file -> missing; replace_json_file -> saved] => done json {200, "{\"saved\":true}"}
"#;
    const SERVER: &str = r#"
//! run start("s", 80, 1, 25) with [http_listen -> listening {http_listener#1, "local:80"}; http_accept -> idle; http_release -> released] => done idle trace [http_listen(80) -> listening {http_listener#1, "local:80"}; emit("http://local:80") -> done; http_accept(http_listener#1, 25) -> idle; http_release(http_listener#1) -> released]
"#;
    for (name, runs, count) in [("http", HTTP, 3), ("server", SERVER, 1)] {
        let path = format!("../docs/v2/corpus/settings/{name}.txt");
        observed(script::check_surface_file(&path, runs), count);
    }
}
