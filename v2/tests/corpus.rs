//! The paper corpus (`docs/v2/corpus/`) in the reader, the checker and the
//! oracle: the files that read, those that do not yet and why (review finding
//! RS1), and the settings application, which reads, checks and runs.

use villanelle_v2::host::{Arithmetic, Script};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, Value, run};
use villanelle_v2::{check, script, surface};

const CORPUS: &str = "../docs/v2/corpus";

/// The files that read (elaborate and resolve), with the files they import.
/// The eight library files of generic controls alone read without an
/// instance, which nothing of them has ([U24]); `tests/generics/` runs their
/// instances (`corpus_traversal.rails`, `corpus_batches.rails`), with
/// implementations of their traits (`corpus_search.rails`,
/// `corpus_reduction.rails`, `corpus_partition.rails`,
/// `corpus_ordering.rails`; [U25]).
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
    "library/search.txt",
    "library/reduction.txt",
    "library/partition.txt",
    "library/ordering.txt",
    "library/ordered_search.txt",
];

/// The files that do not read yet, the clause that stops them and a part of
/// the message: `box`, which the reader does not have yet.
const NOT_YET: &[(&str, &str, &str)] = &[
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

/// The eight files of the rewritten library. The exit of phase 3 asks that
/// they check with no filler arm (an arm for an alternative that cannot occur,
/// written only to be complete): section 3.3 of the corpus counts none, and
/// lists the three arms `→ ⊥` and the proof lines that stand where v1 had
/// thirteen.
const LIBRARY: &[&str] = &[
    "membership",
    "search",
    "reduction",
    "partition",
    "sequence_batches",
    "traversal",
    "ordering",
    "ordered_search",
];

/// What each `⊥` of the library and each proof line rests on, taken out or
/// weakened, and the refusal of the checker then: the file, the text and what
/// stands in its place, the control refused (in its abstract instance) and
/// the clause.
const LOAD_BEARING: &[(&str, &str, &str, &str, &str)] = &[
    // The test of the two lengths, on which both `empty → ⊥` of `merge` and
    // the reads `a[0]`, `b[0]` rest.
    (
        "ordering",
        "│ ║ ? len(a) = 0 ∨ len(b) = 0 →",
        "│ ║ ? len(a) = 0 →",
        "merge",
        "P5",
    ),
    // The precondition and the invariant on which `empty → ⊥` of
    // `split_prefix` rests.
    (
        "sequence_batches",
        "index: usize) ⊢ index < len(source)",
        "index: usize)",
        "split_prefix",
        "P6",
    ),
    (
        "sequence_batches",
        "│ ║ ⊢ len(taken) ≤ index ∧ len(taken) + len(rest) = total\n",
        "",
        "split_prefix",
        "P6",
    ),
    // The invariant of the binary search, where v1 had six filler arms.
    (
        "ordered_search",
        "│ ║ ⊢ start + count ≤ len(source)\n",
        "",
        "bound",
        "P4",
    ),
    // The precondition by which `get` reads within its window.
    (
        "traversal",
        "offset: usize) ⊢ bounded(view)",
        "offset: usize)",
        "get",
        "P5",
    ),
];

/// Checks the library file at `path` (with the files it imports), each
/// generic declaration once against its bounds.
fn check_library_file(path: &str) -> Result<usize, String> {
    let (program, templates) = villanelle_v2::load_surface_file_with_templates(path)?;
    let checked =
        villanelle_v2::check_with_templates(&program, templates.as_ref()).map_err(|error| {
            format!(
                "{} [{}] in `{}`",
                error.message, error.clause, error.control
            )
        })?;
    Ok(checked.iter().map(|one| one.certificates.len()).sum())
}

/// The first part of the exit of phase 3: the rewritten library checks, and
/// with no filler arm, since each of its three arms `→ ⊥` and each proof line
/// is needed: with what it rests on taken out, the checker refuses the
/// control, so none is an arm written only to be complete.
#[test]
fn the_rewritten_library_checks_and_each_impossible_arm_rests_on_a_proof_phase_3() {
    let mut certificates = 0;
    let mut impossible = 0;
    for file in LIBRARY {
        let path = format!("{CORPUS}/library/{file}.txt");
        certificates += check_library_file(&path).unwrap_or_else(|error| panic!("{file}: {error}"));
        let text = std::fs::read_to_string(&path).expect("a library file");
        impossible += text.matches('⊥').count();
    }
    assert!(certificates >= 1_500, "{certificates} certificates");
    assert_eq!(impossible, 3, "the arms `→ ⊥` of section 3.1");
    for (index, (file, text, replacement, control, clause)) in LOAD_BEARING.iter().enumerate() {
        let directory =
            std::env::temp_dir().join(format!("vn2-library-{}-{index}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("a directory");
        for each in LIBRARY {
            let source = std::fs::read_to_string(format!("{CORPUS}/library/{each}.txt"))
                .expect("a library file");
            let source = if each == file {
                assert_eq!(source.matches(text).count(), 1, "{file}: {text}");
                source.replace(text, replacement)
            } else {
                source
            };
            std::fs::write(directory.join(format!("{each}.txt")), source).expect("written");
        }
        let path = directory.join(format!("{file}.txt"));
        let result = check_library_file(path.to_str().expect("a path"));
        std::fs::remove_dir_all(&directory).expect("removed");
        let error = result.expect_err(&format!("{file} without `{}`", text.trim()));
        assert!(
            error.contains(&format!("[{clause}] in `")) && error.contains(&format!("{control}⟨")),
            "{file} without `{}`: {error}",
            text.trim()
        );
    }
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

/// The built-in operations of the core (section 6.6) that the crate
/// provides, which the prelude lists first with their contracts.
const OPERATIONS: &[&str] = &[
    "push", "pop", "take", "get", "insert", "remove", "entry_at", "emit",
];

/// The types put for the prelude's `t`, `k` and `v`, each another, so that
/// one written where another belongs is refused.
const STAND_INS: &[(&str, &str)] = &[("t", "u8"), ("k", "u16"), ("v", "u32")];

/// The entries of the prelude: an entry begins in the first column, and the
/// lines that go on with it are indented.
fn prelude_entries() -> Vec<String> {
    let text = std::fs::read_to_string(format!("{CORPUS}/prelude.txt")).expect("the prelude");
    let mut entries: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('┄') {
            continue;
        }
        if line.starts_with(' ') {
            let entry = entries.last_mut().expect("a line goes on with an entry");
            entry.push('\n');
            entry.push_str(line);
        } else {
            entries.push(line.to_string());
        }
    }
    entries
}

/// `text` with each stand-in name of a type replaced by its type.
fn at_stand_ins(text: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let ty = STAND_INS.iter().find(|(name, _)| name == word);
        out.push_str(ty.map_or(word.as_str(), |(_, ty)| ty));
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// The name of an entry and the operands that pass its parameters on: `~p`
/// for a parameter that is an exclusive borrow, `p` for any other.
fn name_and_operands(entry: &str) -> (String, String) {
    let head = entry.strip_prefix("function ").unwrap_or(entry);
    let open = head.find('(').expect("a list of parameters");
    let close = head.find(')').expect("a list of parameters");
    let operands: Vec<String> = head[open + 1..close]
        .split(", ")
        .map(|parameter| {
            let (name, ty) = parameter.split_once(": ").expect("a parameter");
            if ty.starts_with("&~") {
                format!("~{name}")
            } else {
                name.to_string()
            }
        })
        .collect();
    (head[..open].to_string(), operands.join(", "))
}

/// The prelude as a program: for each entry `f`, a declaration `the_f` with
/// the entry's signature at the types of `STAND_INS`, which passes `f` on
/// (`forward`, or the function's result). The checker must prove each
/// condition of the prelude from what it knows of the operation, and the
/// oracle holds the condition of the alternative at each exit. An entry of
/// checked arithmetic, which the crate does not provide yet (section 6.6 of
/// the core), is declared to the host with its signature as well.
fn prelude_program(entries: &[String]) -> String {
    let mut program = String::new();
    for entry in entries {
        let (name, operands) = name_and_operands(entry);
        let signature = at_stand_ins(entry);
        if let Some(head) = signature.strip_prefix("function ") {
            program.push_str(&format!("function the_{head} := {name}({operands})\n\n"));
            continue;
        }
        if !OPERATIONS.contains(&name.as_str()) {
            program.push_str(&format!("extern control {signature}\n\n"));
        }
        program.push_str(&format!(
            "control the_{signature}\n│ forward {name}({operands})\n╵\n\n"
        ));
    }
    program
}

/// Controls that hold what the operations borrow, and runs that take each
/// alternative of each operation, through the declarations of the prelude.
const PRELUDE_RUNS: &str = r#"
control push_on(values: [u8], value: u8) ■ done {values: [u8]}
│ ~items := values
│ the_push(&~items, value)
│ ■ done {items}
╵

control pop_from(values: [u8]) ■ item {value: u8, rest: [u8]} │ empty {rest: [u8]}
│ ~items := values
│ ■ Δ the_pop(&~items): item {value} → item {value, items} │ empty → empty {items}
╵

control get_in(map: u16 ⇀ u32, key: u16) ■ found {value: u32} │ missing
│ ■ Δ the_get(&map, &key): found {value} → found {value} │ missing → missing
╵

control insert_in(map: u16 ⇀ u32, key: u16, value: u32)
    ■ inserted {map: u16 ⇀ u32}
    ■ replaced {previous: u32, map: u16 ⇀ u32}
│ ~entries := map
│ ■ Δ the_insert(&~entries, key, value)
│ ├ inserted            → inserted {entries}
│ └ replaced {previous} → replaced {previous, entries}
╵

control remove_in(map: u16 ⇀ u32, key: u16)
    ■ removed {previous: u32, map: u16 ⇀ u32}
    ■ missing {map: u16 ⇀ u32}
│ ~entries := map
│ ■ Δ the_remove(&~entries, &key)
│ ├ removed {previous} → removed {previous, entries}
│ └ missing            → missing {entries}
╵

control entry_in(map: u16 ⇀ u32, position: usize)
    ■ item {key: u16, value: u32, next: usize}
    ■ finished
│ ■ Δ the_entry_at(&map, position)
│ ├ item {key, value, next} → item {key, value, next}
│ └ finished                → finished
╵

control emit_of(text: string) ■ done uses console.write
│ forward the_emit(&text)
╵

control trim_of(text: string) ■ done {trimmed: string}
│ ■ done {the_trim(text)}
╵

//! run push_on([1, 2], 3) => done done {[1, 2, 3]}
//! run push_on([], 3) => done done {[3]}
//! run pop_from([1, 2]) => done item {2, [1]}
//! run pop_from([]) => done empty {[]}
//! run the_take([1, 2]) => done item {1, [2]}
//! run the_take([]) => done empty
//! run get_in({1 ↦ 10, 2 ↦ 20}, 2) => done found {20}
//! run get_in({1 ↦ 10}, 2) => done missing
//! run get_in(∅, 2) => done missing
//! run insert_in({1 ↦ 10}, 2, 20) => done inserted {{1 ↦ 10, 2 ↦ 20}}
//! run insert_in({1 ↦ 10}, 1, 11) => done replaced {10, {1 ↦ 11}}
//! run remove_in({1 ↦ 10, 2 ↦ 20}, 1) => done removed {10, {2 ↦ 20}}
//! run remove_in({1 ↦ 10}, 2) => done missing {{1 ↦ 10}}
//! run remove_in(∅, 2) => done missing {∅}
//! run entry_in({1 ↦ 10, 2 ↦ 20}, 0) => done item {1, 10, 1}
//! run entry_in({1 ↦ 10, 2 ↦ 20}, 1) => done item {2, 20, 2}
//! run entry_in({1 ↦ 10}, 1) => done finished
//! run emit_of("hi") => done done trace [emit("hi") -> done]
//! run trim_of("  a b ") => done done {"a b"}
//! check
"#;

/// Checked arithmetic in the oracle, whose host computes it: each entry with
/// a run that fits and one that does not.
const ARITHMETIC_RUNS: &[(&str, i128, i128, &str)] = &[
    ("the_checked_add", 40, 2, "done sum {42}"),
    ("the_checked_add", i64::MAX as i128, 1, "done overflow {}"),
    ("the_checked_sub", 2, 44, "done difference {-42}"),
    ("the_checked_sub", i64::MIN as i128, 1, "done overflow {}"),
    ("the_checked_mul", -6, 7, "done product {-42}"),
    ("the_checked_mul", i64::MAX as i128, 2, "done overflow {}"),
    ("the_checked_div", 85, 2, "done quotient {42}"),
    ("the_checked_div", i64::MIN as i128, -1, "done overflow {}"),
];

/// The prelude reads as the signatures of controls, the checker proves each
/// of its conditions from what it knows of the operation, and the oracle
/// finds each true where a run takes the alternative (review finding RS12).
#[test]
fn each_contract_of_the_prelude_is_proved_by_the_checker_and_holds_in_the_oracle_rs12() {
    let entries = prelude_entries();
    let names: Vec<String> = entries.iter().map(|e| name_and_operands(e).0).collect();
    for operation in OPERATIONS {
        assert!(names.iter().any(|name| name == operation), "{operation}");
    }
    for name in &names {
        assert!(
            OPERATIONS.contains(&name.as_str()) || name == "trim" || name.starts_with("checked_"),
            "{name} is no operation of the core"
        );
    }
    assert_eq!(names.len(), 13, "{names:?}");
    let program = format!("{}{PRELUDE_RUNS}", prelude_program(&entries));
    let report = script::check_surface(&program);
    assert!(
        report.failures.is_empty(),
        "{:?}\n{program}",
        report.failures
    );
    assert_eq!(report.runs, 19);
    let typed = villanelle_v2::load_surface(&program).expect("the prelude reads");
    for (entry, a, b, end) in ARITHMETIC_RUNS {
        let arguments = vec![
            Value::Int(Int::from_i128(*a)),
            Value::Int(Int::from_i128(*b)),
        ];
        let mut host = Arithmetic(Script {
            answers: Default::default(),
        });
        let out = run(&typed, entry, arguments, &mut host, &Config::default());
        assert_eq!(out.end.to_string(), *end, "{entry}({a}, {b})");
    }
}
