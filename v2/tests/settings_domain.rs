//! The maintained settings domain preserves key, storage, and uncertain-write policy.
use villanelle_v2::{check, codegen, differential, host, oracle, script, surface, typed};

const ENTRY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/settings_domain_client.rails"
);
const CLIENT: &str = r##"import "../applications/settings/settings.rails" as settings

control lookup(path: &string, key: &string) ■ auto
│ forward settings.get(path, key)
╵

control put(path: &string, key: string, value: string) ■ auto
│ forward settings.set(path, key, value)
╵

control erase(path: &string, key: &string) ■ auto
│ forward settings.remove(path, key)
╵
"##;
const CASES: &str = r##"
//! check
//! run lookup("s", "") => done invalid_key trace []
//! run lookup("s", " a") => done invalid_key trace []
//! run put("s", "x ", "v") => done invalid_key trace []
//! run erase("s", "　x") => done invalid_key trace []
//! run lookup("s", "é🦊") with [file_read -> read {"object"}; json_decode -> decoded {{"é🦊" ↦ "kept"}}] => done found {"kept"} trace [file_read("s", 1048576) -> read {"object"}]
//! run lookup("s", "inside space") with [file_read -> missing] => done missing trace [file_read("s", 1048576) -> missing {}]
//! run lookup("s", "a") with [file_read -> read {"broken"}; json_decode -> invalid {"bad document"}] => done invalid_file {"bad document"} trace [file_read("s", 1048576) -> read {"broken"}]
//! run lookup("s", "a") with [file_read -> read_failed {"read denied"}] => done storage_failed {"read denied"} trace [file_read("s", 1048576) -> read_failed {"read denied"}]
//! run lookup("s", "a") with [file_read -> too_large] => done too_large trace [file_read("s", 1048576) -> too_large {}]
//! run put("s", "a", "new") with [file_read -> missing; json_encode -> encoded {"new document"}; file_replace -> replaced] => done saved trace [file_read("s", 1048576) -> missing {}; file_replace("s", "new document", 1048576) -> replaced {}]
//! run put("s", "a", "new") with [file_read -> read {"old document"}; json_decode -> decoded {{"a" ↦ "old", "z" ↦ "kept"}}; json_encode -> encoded {"new document"}; file_replace -> write_failed {"write denied"}] => done storage_failed {"write denied"} trace [file_read("s", 1048576) -> read {"old document"}; file_replace("s", "new document", 1048576) -> write_failed {"write denied"}]
//! run put("s", "a", "new") with [file_read -> missing; json_encode -> encode_failed {"codec error"}] => done storage_failed {"codec error"} trace [file_read("s", 1048576) -> missing {}]
//! run put("s", "a", "new") with [file_read -> missing; json_encode -> encoded {"large"}; file_replace -> too_large] => done too_large trace [file_read("s", 1048576) -> missing {}; file_replace("s", "large", 1048576) -> too_large {}]
//! run erase("s", "a") with [file_read -> missing] => done missing trace [file_read("s", 1048576) -> missing {}]
//! run erase("s", "a") with [file_read -> read {"old"}; json_decode -> decoded {{"a" ↦ "old", "b" ↦ "kept"}}; json_encode -> encoded {"new"}; file_replace -> replaced] => done removed trace [file_read("s", 1048576) -> read {"old"}; file_replace("s", "new", 1048576) -> replaced {}]
//! run erase("s", "a") with [file_read -> read {"old"}; json_decode -> decoded {{"a" ↦ "old"}}; json_encode -> encoded {"empty"}; file_replace -> commit_uncertain {"rename fault"}] => done commit_uncertain {"rename fault"} trace [file_read("s", 1048576) -> read {"old"}; file_replace("s", "empty", 1048576) -> commit_uncertain {"rename fault"}]
"##;

struct Mechanisms {
    replies: host::Script,
    encoded: Vec<String>,
}

impl host::Host for Mechanisms {
    fn call(
        &mut self,
        control: &typed::Control,
        args: &[oracle::Value],
        config: &oracle::Config,
    ) -> Result<host::Answer, String> {
        if control.name == "json_encode" {
            let [map] = args else {
                panic!("expected one map")
            };
            self.encoded.push(map.to_string());
        }
        self.replies.call(control, args, config)
    }
}

#[test]
fn the_domain_preserves_unicode_keys_and_saves_exactly_the_edited_map() {
    let source = format!("{CLIENT}\n{CASES}");
    let report = script::check_surface_entry(ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (16, 16));
    let elaborated = surface::elaborate_with_files(ENTRY, &mut |path| {
        if path == ENTRY {
            Ok(source.clone())
        } else {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        }
    })
    .unwrap();
    let typed = elaborated.resolve().unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    let core = elaborated.closed_program().unwrap().print();
    let (_, runs) = script::native_runs(&format!("{core}\n{CASES}")).unwrap();
    assert_eq!(runs.len(), 16);
    for bits in [32, 64] {
        let mut encoded = Vec::new();
        let mut expected = Vec::new();
        for run in &runs {
            let mut observed = Mechanisms {
                replies: host::Script {
                    answers: run.answers.clone().into(),
                },
                encoded: Vec::new(),
            };
            let result = differential::compare(
                &typed,
                &run.entry,
                run.arguments.clone(),
                &mut observed,
                &run.config(bits),
            );
            assert_eq!(result.verdict, differential::Verdict::Same);
            assert!(observed.replies.answers.is_empty());
            encoded.extend(observed.encoded);
            expected.push((result.oracle.end.to_string(), result.oracle.trace));
        }
        assert_eq!(
            encoded,
            [
                r#"{"a" ↦ "new"}"#,
                r#"{"a" ↦ "new", "z" ↦ "kept"}"#,
                r#"{"a" ↦ "new"}"#,
                r#"{"a" ↦ "new"}"#,
                r#"{"b" ↦ "kept"}"#,
                "∅"
            ]
        );
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(actual.len(), expected.len());
            for ((end, trace), (want, events)) in actual.iter().zip(&expected) {
                assert_eq!((&end.to_string(), trace), (want, events));
            }
        }
    }
}
