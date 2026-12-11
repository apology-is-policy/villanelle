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

#[test]
fn a_placeholder_cannot_refer_to_an_elaborator_generated_payload() {
    let source = r#"
extern control ask() ■ ok {value: u32}
control f(_v0: u32) ■ result {s: string}
│ Δ ask(): ok
│ ■ result {"{"{_v0}"}"}
╵
"#;
    let runs = r#"//! run f(7) with [ask -> ok {41}] => done result {"7"}"#;
    observed(script::check_surface(&format!("{source}{runs}")), 1);

    let unbound = source.replace("f(_v0: u32)", "f()");
    let core = surface::elaborate(&unbound).unwrap().print();
    assert!(core.contains("ok {_v1}"), "{core}");
    let error = villanelle_v2::load_surface(&unbound).unwrap_err();
    assert!(error.contains("_v0"), "{error}");

    // The same spelling inside literal text and comments is not a reference.
    let literal = unbound.replace(r#""{"{_v0}"}""#, r#""\{_v0\}""#);
    let literal = format!("┄ _v0\n{literal}");
    let core = surface::elaborate(&literal).unwrap().print();
    assert!(core.contains("ok {_v0}"), "{core}");
    let runs = r#"//! run f() with [ask -> ok {41}] => done result {"{_v0}"}"#;
    observed(script::check_surface(&format!("{literal}{runs}")), 1);
}

#[test]
fn an_import_path_containing_braces_survives_formatting() {
    let entry = r#"import "m\{x\}.rails" as m
control start() ■ got {n: u32}
│ ■ got {m.answer()}
╵
"#;
    let module = "pub function answer(): u32 := 42\n";
    let format_entry = |source: &str| {
        surface::format_with_files("main.rails", &mut |path| match path {
            "main.rails" => Ok(source.to_owned()),
            "m{x}.rails" => Ok(module.to_owned()),
            other => Err(format!("unexpected module {other}")),
        })
        .unwrap()
    };
    let formatted = format_entry(entry);
    assert!(
        formatted.contains(r#"import "m\{x\}.rails" as m"#),
        "{formatted}"
    );
    assert_eq!(format_entry(&formatted), formatted);
    let source = format!("{formatted}//! run start() => done got {{42}}");
    let report = script::check_surface_with_files("main.rails", &source, &mut |path| {
        if path == "m{x}.rails" {
            Ok(module.to_owned())
        } else {
            Err(format!("unexpected module {path}"))
        }
    });
    observed(report, 1);
}

#[test]
fn multiline_literals_in_braced_statements_round_trip_as_rails() {
    let source = r#"
control plain() exits got {s: string} {
    exit got {"line
        \{plain\}"}
}
control number(n: i64) exits got {s: string} {
    exit got {"{
        n
        }"}
}
control fields(n: i64) exits got {s: string, t: string} {
    exit got {"two
        lines",
        "{n}"}
}
control explanation(n: i64) exits got {s: string} {
    exit got {"value {n // keep the calculation
        }"}
}
control nested(n: i64) exits got {s: string} {
    exit got {"value {"line
        {n}"}"}
}
"#;
    let runs = r#"
//! run plain() => done got {"line\n        {plain}"}
//! run number(7) => done got {"7"}
//! run fields(6) => done got {"two\n        lines", "6"}
//! run explanation(8) => done got {"value 8"}
//! run nested(-1) => done got {"value line\n        -1"}
"#;
    let output = surface::format(source).unwrap();
    assert!(output.contains(r#"line\n        \{plain\}"#), "{output}");
    assert_eq!(
        output.matches("keep the calculation").count(),
        1,
        "{output}"
    );
    assert_eq!(surface::format(&output).unwrap(), output);
    assert_eq!(
        surface::elaborate(&output).unwrap().print(),
        surface::elaborate(source).unwrap().print()
    );
    for program in [source, &output] {
        observed(script::check_surface(&format!("{program}{runs}")), 5);
    }
    let missing_rail = "control f(n: i64) ■ got {s: string}\n│ ■ got {\"{\n    n\n    }\"}\n╵\n";
    assert_eq!(surface::elaborate(missing_rail).unwrap_err().clause, "Y3");
}
