//! The paper corpus (`docs/v2/corpus/`) in the reader, the checker and the
//! oracle: the files that read, those that do not yet and why (review finding
//! RS1), and the settings application, which reads, checks and runs.

use villanelle_v2::{check, script, surface};

const CORPUS: &str = "../docs/v2/corpus";

/// The files that read (elaborate and resolve), with the files they import.
/// The three library files of generic controls alone read without an
/// instance, which nothing of them has ([U24]); `tests/generics/` runs their
/// instances (`corpus_traversal.rails`, `corpus_batches.rails`).
const READS: &[&str] = &[
    "settings/json_file.txt",
    "settings/loopback_http.txt",
    "settings/settings.txt",
    "settings/http.txt",
    "settings/server.txt",
    "settings/main.txt",
    "programs/retry_client.txt",
    "library/membership.txt",
    "library/sequence_batches.txt",
    "library/traversal.txt",
];

/// The files that do not read yet, the clause that stops them and a part of
/// the message: traits and `box`, which the reader does not have yet.
const NOT_YET: &[(&str, &str, &str)] = &[
    ("library/search.txt", "G8", "found `trait`"),
    ("library/reduction.txt", "G8", "found `trait`"),
    ("library/partition.txt", "G8", "found `trait`"),
    ("library/ordering.txt", "G8", "found `trait`"),
    (
        "library/ordered_search.txt",
        "G8",
        "in `../docs/v2/corpus/library/ordering.txt`: expected `control`, found `trait`",
    ),
    (
        "programs/parser.txt",
        "U24",
        "`box` is no generic struct or variant",
    ),
    (
        "programs/interpreter.txt",
        "U24",
        "in `../docs/v2/corpus/programs/parser.txt`",
    ),
];

#[test]
fn the_files_of_the_corpus_that_read_and_those_that_do_not_yet_rs1() {
    for file in READS {
        let path = format!("{CORPUS}/{file}");
        villanelle_v2::load_surface_file(&path).unwrap_or_else(|error| panic!("{file}: {error}"));
    }
    for (file, clause, part) in NOT_YET {
        let path = format!("{CORPUS}/{file}");
        let error = surface::elaborate_file(&path).expect_err(file);
        assert_eq!(error.clause, *clause, "{file}: {error}");
        assert!(error.to_string().contains(part), "{file}: {error}");
    }
    assert_eq!(
        READS.len() + NOT_YET.len(),
        17,
        "the 17 files of the corpus"
    );
}

/// Runs of the entries of `settings/main.txt`, whose host answers for the
/// two library modules ([U23]).
const SETTINGS_RUNS: &str = r#"
//! run main("s.json") with [read_json_file -> loaded {{"a" ↦ "1"}}; json_encode -> encoded {"{}"}] => done done trace [read_json_file("s.json", 1048576) -> loaded {{"a" ↦ "1"}}; emit("{}") -> done]
//! run main("s.json") with [read_json_file -> too_large] => done failed trace [read_json_file("s.json", 1048576) -> too_large; emit("The settings file exceeds 1 MiB.") -> done]
//! run main("s.json") with [read_json_file -> invalid {"bad"}] => done failed trace [read_json_file("s.json", 1048576) -> invalid {"bad"}; emit("bad") -> done]
//! run get("s.json", "a") with [read_json_file -> loaded {{"a" ↦ "1"}}] => done done trace [read_json_file("s.json", 1048576) -> loaded {{"a" ↦ "1"}}; emit("1") -> done]
//! run get("s.json", "b") with [read_json_file -> missing] => done missing trace [read_json_file("s.json", 1048576) -> missing; emit("No setting has that key.") -> done]
//! run get("s.json", " a") => done invalid_key trace [emit("A key must be nonempty and have no surrounding whitespace.") -> done]
//! run set("s.json", "b", "2") with [read_json_file -> loaded {{"a" ↦ "1"}}; replace_json_file -> saved] => done saved trace [read_json_file("s.json", 1048576) -> loaded {{"a" ↦ "1"}}; replace_json_file("s.json", {"a" ↦ "1", "b" ↦ "2"}, 1048576) -> saved]
//! run remove("s.json", "a") with [read_json_file -> loaded {{"a" ↦ "1"}}; replace_json_file -> commit_uncertain {"disk"}] => done commit_uncertain {"disk"} trace [read_json_file("s.json", 1048576) -> loaded {{"a" ↦ "1"}}; replace_json_file("s.json", ∅, 1048576) -> commit_uncertain {"disk"}]
//! run remove("s.json", "z") with [read_json_file -> loaded {{"a" ↦ "1"}}] => done missing trace [read_json_file("s.json", 1048576) -> loaded {{"a" ↦ "1"}}]
"#;

#[test]
fn the_settings_application_reads_checks_and_runs_rs1() {
    let path = format!("{CORPUS}/settings/main.txt");
    let program = villanelle_v2::load_surface_file(&path).expect("the application reads");
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert!(
        checked.certificates.len() >= 500,
        "{}",
        checked.certificates.len()
    );
    let report = script::check_surface_file(&path, SETTINGS_RUNS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 9);
    assert_eq!(report.compared, 9);
}
