//! The paper corpus (`docs/v2/corpus/`) in the reader, the checker, the
//! oracle and compiled code: the files that read (review finding RS1), the
//! library and what its impossible arms rest on
//! (phase 3), the prelude, and the settings application, the retry client,
//! the parser and the interpreter, which read, check and run, in the oracle
//! (phase 2) and compiled (phase 4).

use villanelle_v2::codegen::{NativeRunSpec, run_native_batch};
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::typed::Program;
use villanelle_v2::{check, codegen, script, surface};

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
    "programs/parser.txt",
    "programs/interpreter.txt",
    "library/membership.txt",
    "library/sequence_batches.txt",
    "library/traversal.txt",
    "library/search.txt",
    "library/reduction.txt",
    "library/partition.txt",
    "library/ordering.txt",
    "library/ordered_search.txt",
];

/// Every file of the corpus reads: the last, the interpreter, since the
/// crate gives the checked arithmetic of the prelude (core section 6.6).
#[test]
fn the_files_of_the_corpus_read_rs1() {
    for file in READS {
        let path = format!("{CORPUS}/{file}");
        villanelle_v2::load_surface_file(&path).unwrap_or_else(|error| panic!("{file}: {error}"));
    }
    assert_eq!(READS.len(), 17, "the 17 files of the corpus");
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

/// Compiles the corpus program at `file` (with the files it imports) and
/// asks that it end each of `runs` as the oracle and the erased semantics end
/// it, with the same events, at both widths of `usize` and at `-O0` and
/// `-O2`; `runs` are written as for [`script::check_surface_file`], and each
/// must end (`count` of them).
fn compiled_as_the_oracle_runs(file: &str, runs: &str, count: usize) {
    compiled_at(&format!("{CORPUS}/{file}"), file, runs, count);
}

/// [`compiled_as_the_oracle_runs`] for the program at `path`, named `file` in
/// a failure.
fn compiled_at(path: &str, file: &str, runs: &str, count: usize) {
    let elaborated = surface::elaborate_file(path).unwrap_or_else(|error| panic!("{error}"));
    let (program, specs) = script::native_surface_runs(&elaborated, runs)
        .unwrap_or_else(|error| panic!("{file}: {error}"));
    assert_eq!(specs.len(), count, "{file}: every run ends");
    for usize_bits in [32, 64] {
        verify_native_specs(file, &program, &specs, usize_bits);
    }
}

/// The corpus part of the exit of phase 4, compiled code that agrees with the
/// oracle on the corpus: the settings application compiled to native code
/// ends each run of [`SETTINGS_RUNS`] as the oracle does. Two of its entries,
/// `get` and `remove`, are named otherwise in the core program (RS6).
#[test]
fn the_settings_application_runs_natively_as_the_oracle_does_phase_4() {
    let path = format!("{CORPUS}/settings/main.txt");
    let elaborated = surface::elaborate_file(&path).unwrap_or_else(|error| panic!("{error}"));
    for entry in ["get", "remove"] {
        assert!(
            elaborated.renamed.contains_key(entry),
            "`{entry}` keeps its name: {:?}",
            elaborated.renamed
        );
    }
    compiled_as_the_oracle_runs("settings/main.txt", SETTINGS_RUNS, 9);
}

/// The files that run the instances of the eight library files, each with
/// implementations of the traits that its library file asks for, and the
/// number of their runs (`v2/tests/generics/`).
const LIBRARY_DRIVERS: [(&str, usize); 6] = [
    ("corpus_traversal.rails", 2),
    ("corpus_batches.rails", 9),
    ("corpus_search.rails", 5),
    ("corpus_ordering.rails", 7),
    ("corpus_reduction.rails", 3),
    ("corpus_partition.rails", 3),
];

/// The library part of the corpus in compiled code (phase 4): the instances
/// of the eight library files, whose controls are named `f⟨τ̄⟩` and
/// `t⟨τ⟩.m`, compile, and end each run of their drivers as the oracle and the
/// erased semantics end it. A name enters a symbol by
/// `codegen::symbol_name` (oracle section 16.19); before, it entered as it
/// was, and clang refused the module.
#[test]
fn the_library_runs_natively_as_the_oracle_does_phase_4() {
    for (driver, count) in LIBRARY_DRIVERS {
        let path = format!("tests/generics/{driver}");
        let source = std::fs::read_to_string(&path).expect("a driver");
        let runs: String = source
            .lines()
            .filter(|line| line.starts_with("//! run "))
            .map(|line| format!("{line}\n"))
            .collect();
        compiled_at(&path, driver, &runs, count);
    }
}

/// Keep the paper clients and their independent expected outcomes. Redirect
/// just the import lines to the installed Rails sources, so that nested
/// imports and the ordering specialization use their real module identities.
#[test]
fn the_eight_standard_collections_run_the_original_six_clients() {
    let mut imports = std::collections::BTreeSet::new();
    for (driver, count) in LIBRARY_DRIVERS {
        let path = format!("tests/generics/{driver}");
        let original = std::fs::read_to_string(&path).unwrap();
        let mut source = String::new();
        for line in original.lines() {
            if let Some(target) = line.strip_prefix("import \"../../../docs/v2/corpus/library/") {
                let (name, alias) = target.split_once(".txt\" as ").unwrap();
                imports.insert(name.to_owned());
                source.push_str(&format!("import \"../../library/{name}.rails\" as {alias}"));
            } else {
                source.push_str(line);
            }
            source.push('\n');
        }
        let report = script::check_surface_entry(&path, &source);
        assert!(
            report.failures.is_empty(),
            "{driver}: {:?}",
            report.failures
        );
        assert_eq!((report.runs, report.compared), (count, count), "{driver}");

        let elaborated = surface::elaborate_with_files(&path, &mut |requested| {
            if requested == path {
                Ok(source.clone())
            } else {
                std::fs::read_to_string(requested).map_err(|error| error.to_string())
            }
        })
        .unwrap();
        let (typed, specs) = script::native_surface_runs(&elaborated, &source).unwrap();
        let template = elaborated.resolve_templates().unwrap().unwrap();
        for program in [&typed, &template] {
            villanelle_v2::check::check(program)
                .unwrap()
                .revalidate()
                .unwrap();
        }
        if driver == "corpus_ordering.rails" {
            let eligible = (0..typed.controls.len())
                .filter(|&id| typed.guarded_merge_comparator(id).is_some())
                .count();
            assert_eq!(
                eligible, 2,
                "both imported comparators reach their reviewed merge"
            );
        }
        assert_eq!(specs.len(), count, "{driver}");
        for bits in [32, 64] {
            verify_native_specs(driver, &typed, &specs, bits);
        }
    }
    assert_eq!(
        imports.into_iter().collect::<Vec<_>>(),
        [
            "membership",
            "ordered_search",
            "ordering",
            "partition",
            "reduction",
            "search",
            "sequence_batches",
            "traversal"
        ]
    );
}

/// The C interface of the library's instances names each as an identifier of
/// C (`codegen::symbol_name`): the header of every driver, at both widths of
/// `usize`, compiles with every warning an error, and declares the entry of
/// `ordering__sort⟨ascending⟩` and of the control `compare` of the
/// implementation `ordering__comparator⟨ascending⟩` under their symbol names.
#[test]
fn the_c_interface_of_the_library_names_each_instance_as_a_c_identifier() {
    let directory = std::env::temp_dir().join(format!("vn2-library-header-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(
        directory.join("main.c"),
        "#include \"module.h\"\nint main(void) { return 0; }\n",
    )
    .expect("written");
    let mut headers = String::new();
    for (driver, _) in LIBRARY_DRIVERS {
        let path = format!("tests/generics/{driver}");
        let program =
            villanelle_v2::load_surface_file(&path).unwrap_or_else(|error| panic!("{error}"));
        for bits in [32, 64] {
            let header = codegen::emit_c_header(&program, bits);
            std::fs::write(directory.join("module.h"), &header).expect("written");
            let output = std::process::Command::new("clang")
                .args([
                    "-std=c11",
                    "-fsyntax-only",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "main.c",
                ])
                .current_dir(&directory)
                .output()
                .expect("clang runs");
            assert!(
                output.status.success(),
                "{driver} at {bits} bits:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            headers.push_str(&header);
        }
    }
    std::fs::remove_dir_all(&directory).expect("removed");
    for declared in [
        "int32_t vn2_call_ordering__sort_27e8_ascending_27e9_(",
        "int32_t vn2_call_ordering__comparator_27e8_ascending_27e9__2e_compare(",
    ] {
        assert!(headers.contains(declared), "{declared}");
    }
}

/// Runs of the retry client (`programs/retry_client.txt`), a program with
/// tasks: an answer at once, a refusal, a status that is retried, each kind
/// of transient failure until the attempts run out, the cap of the delay
/// (an entry at `fetch` with a policy of its own), an answer `cancelled` of
/// each await, and the root cancelled by the host at its first turn and at
/// its third. The first turn ends at `await once`, which gives up the turn
/// before `once` begins ([E-Await]), and the second at `connect`: cancelled
/// at the first, `once` issues no `connect`; at the third, after the
/// connection, it issues no `exchange` and closes the connection all the same
/// ([E-AwaitHost], [E-Cancel]). The printed refusal and exhaustion reasons
/// include the actual status, attempt count and final host result (RS3).
const RETRY_RUNS: &str = r#"
//! run main("h") with [connect -> connected {connection#1}; exchange -> replied {200, "ok"}; close -> closed] => done done trace [connect("h", 8080, 3000) -> connected {connection#1}; exchange(connection#1, "ping", 3000) -> replied {200, "ok"}; close(connection#1) -> closed; emit("ok") -> done]
//! run main("h") with [connect -> connected {connection#1}; exchange -> replied {404, "nf"}; close -> closed] => done refused trace [connect("h", 8080, 3000) -> connected {connection#1}; exchange(connection#1, "ping", 3000) -> replied {404, "nf"}; close(connection#1) -> closed; emit("The server refused the request with status 404.") -> done]
//! run main("h") with [connect -> connected {connection#1}; exchange -> replied {429, "busy"}; close -> closed; sleep -> elapsed; connect -> connected {connection#2}; exchange -> replied {200, "late"}; close -> closed] => done done trace [connect("h", 8080, 3000) -> connected {connection#1}; exchange(connection#1, "ping", 3000) -> replied {429, "busy"}; close(connection#1) -> closed; sleep(200) -> elapsed; connect("h", 8080, 3000) -> connected {connection#2}; exchange(connection#2, "ping", 3000) -> replied {200, "late"}; close(connection#2) -> closed; emit("late") -> done]
//! run main("h") with [connect -> refused; sleep -> elapsed; connect -> refused; sleep -> elapsed; connect -> refused; sleep -> elapsed; connect -> refused] => done unavailable trace [connect("h", 8080, 3000) -> refused; sleep(200) -> elapsed; connect("h", 8080, 3000) -> refused; sleep(400) -> elapsed; connect("h", 8080, 3000) -> refused; sleep(800) -> elapsed; connect("h", 8080, 3000) -> refused; emit("Gave up after 4 attempts: connection refused") -> done]
//! run main("h") with [connect -> unreachable {"no route"}; sleep -> elapsed; connect -> connected {connection#1}; exchange -> timed_out; close -> closed; sleep -> elapsed; connect -> connected {connection#2}; exchange -> reset; close -> closed; sleep -> elapsed; connect -> timed_out] => done unavailable trace [connect("h", 8080, 3000) -> unreachable {"no route"}; sleep(200) -> elapsed; connect("h", 8080, 3000) -> connected {connection#1}; exchange(connection#1, "ping", 3000) -> timed_out; close(connection#1) -> closed; sleep(400) -> elapsed; connect("h", 8080, 3000) -> connected {connection#2}; exchange(connection#2, "ping", 3000) -> reset; close(connection#2) -> closed; sleep(800) -> elapsed; connect("h", 8080, 3000) -> timed_out; emit("Gave up after 4 attempts: connecting timed out") -> done]
//! run main("h") with [connect -> connected {connection#1}; exchange -> replied {503, "down"}; close -> closed; sleep -> elapsed; connect -> connected {connection#2}; exchange -> replied {500, "down"}; close -> closed; sleep -> elapsed; connect -> connected {connection#3}; exchange -> replied {300, "moved"}; close -> closed] => done refused trace [connect("h", 8080, 3000) -> connected {connection#1}; exchange(connection#1, "ping", 3000) -> replied {503, "down"}; close(connection#1) -> closed; sleep(200) -> elapsed; connect("h", 8080, 3000) -> connected {connection#2}; exchange(connection#2, "ping", 3000) -> replied {500, "down"}; close(connection#2) -> closed; sleep(400) -> elapsed; connect("h", 8080, 3000) -> connected {connection#3}; exchange(connection#3, "ping", 3000) -> replied {300, "moved"}; close(connection#3) -> closed; emit("The server refused the request with status 300.") -> done]
//! run fetch("h", 1, "r", policy {1, 0, 0, 7}) with [connect -> connected {connection#1}; exchange -> replied {503, "busy"}; close -> closed] => done exhausted {1, "the server answered 503"} trace [connect("h", 1, 7) -> connected {connection#1}; exchange(connection#1, "r", 7) -> replied {503, "busy"}; close(connection#1) -> closed]
//! run fetch("h", 1, "r", policy {3, 3000, 5000, 7}) with [connect -> refused; sleep -> elapsed; connect -> refused; sleep -> elapsed; connect -> refused] => done exhausted {3, "connection refused"} trace [connect("h", 1, 7) -> refused; sleep(3000) -> elapsed; connect("h", 1, 7) -> refused; sleep(5000) -> elapsed; connect("h", 1, 7) -> refused]
//! run main("h") with [connect -> cancelled] => done interrupted trace [connect("h", 8080, 3000) -> cancelled]
//! run main("h") with [connect -> connected {connection#1}; exchange -> cancelled; close -> closed] => done interrupted trace [connect("h", 8080, 3000) -> connected {connection#1}; exchange(connection#1, "ping", 3000) -> cancelled; close(connection#1) -> closed]
//! run main("h") with [connect -> refused; sleep -> cancelled] => done interrupted trace [connect("h", 8080, 3000) -> refused; sleep(200) -> cancelled]
//! run main("h") cancel_at 1 => done interrupted trace []
//! run main("h") with [connect -> connected {connection#1}; close -> closed] cancel_at 3 => done interrupted trace [connect("h", 8080, 3000) -> connected {connection#1}; close(connection#1) -> closed]
"#;

/// The retry client reads, checks and runs in the oracle, as the erased
/// semantics runs it.
#[test]
fn the_retry_client_reads_checks_and_runs_rs1() {
    let path = format!("{CORPUS}/programs/retry_client.txt");
    let program = villanelle_v2::load_surface_file(&path).expect("the client reads");
    check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    let report = script::check_surface_file(&path, RETRY_RUNS);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert_eq!(report.runs, 13);
    assert_eq!(report.compared, 13);
}

/// The retry client compiled to native code ends each run of [`RETRY_RUNS`]
/// as the oracle does, its turns and the cancellation of its root replayed
/// (the corpus part of the exit of phase 4).
#[test]
fn the_retry_client_runs_natively_as_the_oracle_does_phase_4() {
    compiled_as_the_oracle_runs("programs/retry_client.txt", RETRY_RUNS, 13);
}

/// Runs of `programs/parser.txt`: each rule of its grammar, the precedence
/// and the grouping of its operators, a tree whose fields are boxes, and every
/// way in which it ends, `trailing` and each alternative of `syntax_error`,
/// with the position each names.
const PARSER_RUNS: &str = r#"
//! run parse([token.number {1}, token.operator {op.add}, token.number {2}, token.operator {op.multiply}, token.number {3}]) => done parsed {expr.binary {op.add, expr.literal {1}, expr.binary {op.multiply, expr.literal {2}, expr.literal {3}}}}
//! run parse([token.number {1}, token.operator {op.subtract}, token.number {2}, token.operator {op.subtract}, token.number {3}]) => done parsed {expr.binary {op.subtract, expr.binary {op.subtract, expr.literal {1}, expr.literal {2}}, expr.literal {3}}}
//! run parse([token.number {8}, token.operator {op.divide}, token.number {2}, token.operator {op.multiply}, token.name {"k"}]) => done parsed {expr.binary {op.multiply, expr.binary {op.divide, expr.literal {8}, expr.literal {2}}, expr.variable {"k"}}}
//! run parse([token.operator {op.subtract}, token.mark {punctuation.open}, token.number {1}, token.operator {op.add}, token.name {"x"}, token.mark {punctuation.close}]) => done parsed {expr.negate {expr.binary {op.add, expr.literal {1}, expr.variable {"x"}}}}
//! run parse([token.mark {punctuation.let_word}, token.name {"x"}, token.mark {punctuation.equals}, token.number {2}, token.mark {punctuation.in_word}, token.name {"x"}, token.operator {op.multiply}, token.name {"x"}]) => done parsed {expr.bind {"x", expr.literal {2}, expr.binary {op.multiply, expr.variable {"x"}, expr.variable {"x"}}}}
//! run parse([token.name {"x"}]) => done parsed {expr.variable {"x"}}
//! run parse([token.number {1}, token.number {2}]) => done trailing {1}
//! run parse([token.number {1}, token.operator {op.add}, token.number {2}, token.mark {punctuation.close}]) => done trailing {3}
//! run parse([]) => done ended
//! run parse([token.mark {punctuation.open}, token.number {1}]) => done unclosed {0}
//! run parse([token.number {5}, token.operator {op.add}, token.mark {punctuation.open}, token.number {1}, token.number {2}]) => done unclosed {2}
//! run parse([token.operator {op.multiply}, token.number {1}]) => done unexpected {0}
//! run parse([token.mark {punctuation.close}]) => done unexpected {0}
//! run parse([token.mark {punctuation.let_word}, token.number {1}]) => done unexpected {1}
//! run parse([token.mark {punctuation.let_word}]) => done ended
//! run parse([token.mark {punctuation.let_word}, token.name {"x"}, token.number {1}]) => done unexpected {2}
//! run parse([token.mark {punctuation.let_word}, token.name {"x"}, token.mark {punctuation.in_word}, token.number {1}]) => done unexpected {2}
//! run parse([token.mark {punctuation.open}, token.number {1}, token.mark {punctuation.equals}]) => done unclosed {0}
//! run parse([token.mark {punctuation.let_word}, token.name {"x"}, token.mark {punctuation.equals}, token.number {1}, token.name {"x"}]) => done unexpected {4}
//! run parse([token.mark {punctuation.let_word}, token.name {"x"}, token.mark {punctuation.equals}, token.number {1}, token.mark {punctuation.in_word}]) => done ended
//! run parse([token.number {1}, token.operator {op.add}]) => done ended
//! run parse([token.operator {op.subtract}]) => done ended
//! run parse([token.number {1}, token.operator {op.multiply}, token.operator {op.add}]) => done unexpected {2}
"#;

/// Runs of `programs/interpreter.txt`, whose trees are of the type that the
/// parser declares (`parser__expr` in the core program, [U22]): each
/// operator, checked arithmetic at the limits of `i64` with a quotient
/// truncated toward zero, a name bound, shadowed and given back, a name that
/// no `let` binds, and an error in a bound value and in a body.
const INTERPRETER_RUNS: &str = r#"
//! run compute(parser__expr.literal {3}) => done value {3}
//! run compute(parser__expr.binary {parser__op.add, parser__expr.literal {1}, parser__expr.literal {2}}) => done value {3}
//! run compute(parser__expr.binary {parser__op.subtract, parser__expr.literal {2}, parser__expr.literal {5}}) => done value {-3}
//! run compute(parser__expr.binary {parser__op.multiply, parser__expr.literal {6}, parser__expr.literal {7}}) => done value {42}
//! run compute(parser__expr.binary {parser__op.divide, parser__expr.literal {-7}, parser__expr.literal {2}}) => done value {-3}
//! run compute(parser__expr.binary {parser__op.divide, parser__expr.literal {1}, parser__expr.literal {0}}) => done division_by_zero
//! run compute(parser__expr.binary {parser__op.divide, parser__expr.literal {-9223372036854775808}, parser__expr.literal {-1}}) => done overflow
//! run compute(parser__expr.binary {parser__op.add, parser__expr.literal {9223372036854775807}, parser__expr.literal {1}}) => done overflow
//! run compute(parser__expr.binary {parser__op.subtract, parser__expr.literal {-9223372036854775808}, parser__expr.literal {1}}) => done overflow
//! run compute(parser__expr.binary {parser__op.multiply, parser__expr.literal {4611686018427387904}, parser__expr.literal {2}}) => done overflow
//! run compute(parser__expr.binary {parser__op.multiply, parser__expr.literal {-4611686018427387904}, parser__expr.literal {2}}) => done value {-9223372036854775808}
//! run compute(parser__expr.negate {parser__expr.literal {5}}) => done value {-5}
//! run compute(parser__expr.negate {parser__expr.literal {-9223372036854775808}}) => done overflow
//! run compute(parser__expr.negate {parser__expr.negate {parser__expr.literal {9223372036854775807}}}) => done value {9223372036854775807}
//! run compute(parser__expr.variable {"x"}) => done unbound {"x"}
//! run compute(parser__expr.bind {"x", parser__expr.literal {4}, parser__expr.binary {parser__op.multiply, parser__expr.variable {"x"}, parser__expr.variable {"x"}}}) => done value {16}
//! run compute(parser__expr.bind {"x", parser__expr.literal {1}, parser__expr.binary {parser__op.add, parser__expr.bind {"x", parser__expr.literal {2}, parser__expr.variable {"x"}}, parser__expr.variable {"x"}}}) => done value {3}
//! run compute(parser__expr.binary {parser__op.add, parser__expr.bind {"y", parser__expr.literal {1}, parser__expr.variable {"y"}}, parser__expr.variable {"y"}}) => done unbound {"y"}
//! run compute(parser__expr.bind {"x", parser__expr.variable {"z"}, parser__expr.literal {1}}) => done unbound {"z"}
//! run compute(parser__expr.bind {"x", parser__expr.literal {1}, parser__expr.binary {parser__op.add, parser__expr.bind {"x", parser__expr.literal {2}, parser__expr.binary {parser__op.divide, parser__expr.variable {"x"}, parser__expr.literal {0}}}, parser__expr.variable {"x"}}}) => done division_by_zero
//! run compute(parser__expr.bind {"a", parser__expr.bind {"b", parser__expr.literal {2}, parser__expr.binary {parser__op.multiply, parser__expr.variable {"b"}, parser__expr.variable {"b"}}}, parser__expr.binary {parser__op.subtract, parser__expr.variable {"a"}, parser__expr.literal {1}}}) => done value {3}
"#;

/// The last two programs of the corpus, the parser and the interpreter of
/// expressions, read, check and run in the oracle, as the erased semantics
/// runs them: with them the oracle runs the whole paper corpus (the exit of
/// phase 2). They are written with recursion, `box⟨τ⟩`, equality on a variant,
/// the limits of a type and checked arithmetic (core section 10, the forms
/// with which phase 5 began on 3 December 2026).
#[test]
fn the_parser_and_the_interpreter_read_check_and_run_rs1() {
    for (file, runs, count, least) in [
        ("programs/parser.txt", PARSER_RUNS, 23, 250),
        ("programs/interpreter.txt", INTERPRETER_RUNS, 21, 350),
    ] {
        let path = format!("{CORPUS}/{file}");
        let program = villanelle_v2::load_surface_file(&path).expect("the program reads");
        let checked = check::check(&program).unwrap_or_else(|error| panic!("{file}: {error}"));
        assert!(
            checked.certificates.len() >= least,
            "{file}: {}",
            checked.certificates.len()
        );
        let report = script::check_surface_file(&path, runs);
        assert!(report.failures.is_empty(), "{file}: {:#?}", report.failures);
        assert_eq!(report.runs, count, "{file}");
        assert_eq!(report.compared, count, "{file}");
    }
}

/// The parser and the interpreter compiled to native code end each of their
/// runs as the oracle does, with no allocation left live: the boxes of a
/// tree, the strings of its names and the map of the interpreter's scope
/// (the corpus part of the exit of phase 4).
#[test]
fn the_parser_and_the_interpreter_run_natively_as_the_oracle_does_phase_4() {
    compiled_as_the_oracle_runs("programs/parser.txt", PARSER_RUNS, 23);
    compiled_as_the_oracle_runs("programs/interpreter.txt", INTERPRETER_RUNS, 21);
}

/// Runs `specs` in the oracle and the erased semantics, with the host's
/// answers, turns, waiting operations and cancellation of the root that each
/// gives ([`Scheduled`]), and in compiled code at `-O0` and `-O2`, and asks
/// that all of them end each run alike with the same events (as
/// `tests/backend_slice4.rs` does). Compiled code ends a run that leaves an
/// allocation live otherwise ([R4]).
fn verify_native_specs(label: &str, program: &Program, specs: &[NativeRunSpec], usize_bits: u32) {
    let mut expected = Vec::with_capacity(specs.len());
    for (i, spec) in specs.iter().enumerate() {
        assert!(
            !spec.arithmetic,
            "{label} run {i}: no host of arithmetic here"
        );
        let mut host = Scheduled::new(Script {
            answers: spec.answers.iter().cloned().collect(),
        });
        host.turns = spec.turns.iter().copied().collect();
        host.waiting = spec.waiting.iter().copied().collect();
        host.cancel_at_turn = spec.cancel_at_turn;
        let comparison = compare(
            program,
            &spec.entry,
            spec.arguments.clone(),
            &mut host,
            &spec.config(usize_bits),
        );
        assert_eq!(
            comparison.verdict,
            Verdict::Same,
            "{label} run {i} ({}, usize={usize_bits}): {}",
            spec.entry,
            comparison.oracle.end
        );
        let erased = comparison.erased.expect("a compared run");
        expected.push((erased.end.to_string(), erased.trace));
    }
    for level in [0, 2] {
        let native = run_native_batch(program, specs, usize_bits, level)
            .unwrap_or_else(|e| panic!("{label} (usize={usize_bits}, -O{level}) failed:\n{e}"));
        assert_eq!(native.len(), expected.len(), "{label} -O{level} count");
        for (i, ((end, trace), (native_end, native_trace))) in
            expected.iter().zip(&native).enumerate()
        {
            assert_eq!(
                &native_end.to_string(),
                end,
                "{label} run {i} ({}, usize={usize_bits}): native -O{level} ends otherwise",
                specs[i].entry
            );
            assert_eq!(
                native_trace, trace,
                "{label} run {i} ({}, usize={usize_bits}): native -O{level} events differ",
                specs[i].entry
            );
        }
    }
}

/// The built-in operations of the core (section 6.6), which the prelude
/// lists with their contracts: the bulk operations `split_off`, `append` and
/// `pop_first` and checked arithmetic among them, which the author added on
/// 2 December 2026, the block move `slide`, on 14 December, and `as_text`,
/// which reads bytes as text, the second of the two views the author chose
/// that day; and the four operations of a promise (section 3), which the
/// prelude lists since 16 December. `take` is the name of two of them: of
/// a vector, and awaited, of a future.
const OPERATIONS: &[&str] = &[
    "promise",
    "give",
    "abandon",
    "push",
    "pop",
    "take",
    "swap",
    "slide",
    "split_off",
    "append",
    "get",
    "insert",
    "remove",
    "entry_at",
    "pop_first",
    "emit",
    "as_text",
    "checked_add",
    "checked_sub",
    "checked_mul",
    "checked_div",
];

/// The types put for the prelude's `t`, `k` and `v`, each another, so that
/// one written where another belongs is refused.
const STAND_INS: &[(&str, &str)] = &[("t", "u8"), ("k", "u16"), ("v", "u32")];

/// The entries of the prelude: an entry begins in the first column, and the
/// lines that go on with it are indented. The trait `iterator`, from `trait`
/// to the `╵` that closes its rail, is no entry: the crate declares its text
/// (`tests/iterators.rs`).
fn prelude_entries() -> Vec<String> {
    let text = std::fs::read_to_string(format!("{CORPUS}/prelude.txt")).expect("the prelude");
    let mut entries: Vec<String> = Vec::new();
    let mut in_trait = false;
    for line in text.lines() {
        if line.starts_with("trait ") {
            in_trait = true;
        }
        if in_trait {
            in_trait = !line.starts_with('╵');
            continue;
        }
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
/// for a parameter that is an exclusive borrow, `▾p` for a promise, which
/// is an obligation ([U11]), and `p` for any other.
fn name_and_operands(entry: &str) -> (String, String) {
    let head = entry.strip_prefix("function ").unwrap_or(entry);
    let head = head.strip_prefix("async ").unwrap_or(head);
    let open = head.find('(').expect("a list of parameters");
    let close = head.find(')').expect("a list of parameters");
    let operands: Vec<String> = head[open + 1..close]
        .split(", ")
        .filter(|parameter| !parameter.is_empty())
        .map(|parameter| {
            let (name, ty) = parameter.split_once(": ").expect("a parameter");
            if ty.starts_with("&~") {
                format!("~{name}")
            } else if ty.starts_with("promise<") {
                format!("▾{name}")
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
/// oracle holds the condition of the alternative at each exit. An entry
/// that begins with `async` is awaited by an `async control`, `the_await_f`;
/// and `promise`, which has no operand to take its type from, exits with
/// its two ends by a decision that writes the type ([U20]).
fn prelude_program(entries: &[String]) -> String {
    let mut program = String::new();
    for entry in entries {
        let (name, operands) = name_and_operands(entry);
        let signature = at_stand_ins(entry);
        if let Some(head) = signature.strip_prefix("function ") {
            program.push_str(&format!("function the_{head} := {name}({operands})\n\n"));
            continue;
        }
        if let Some(awaited) = signature.strip_prefix("async ") {
            program.push_str(&format!(
                "async control the_await_{awaited}\n│ forward await {name}({operands})\n╵\n\n"
            ));
            continue;
        }
        if name == "promise" {
            let written = at_stand_ins("giver: promise<t>");
            program.push_str(&format!(
                "control the_{signature}\n│ ■ Δ promise(): made {{{written}, taker}}\n╵\n\n"
            ));
            continue;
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

control swap_in(values: [u8], left: usize, right: usize)
    ■ changed {values: [u8]} │ missing {values: [u8]}
│ ~items := values
│ ■ Δ the_swap(&~items, left, right)
│ ├ swapped       → changed {items}
│ └ out_of_bounds → missing {items}
╵

control slide_in(values: [u8], from: usize, to: usize)
    ■ changed {values: [u8]} │ missing {values: [u8]}
│ ~items := values
│ ■ Δ the_slide(&~items, from, to)
│ ├ moved         → changed {items}
│ └ out_of_bounds → missing {items}
╵

control split_in(values: [u8], at: usize) ■ split {head: [u8], tail: [u8]} │ out_of_bounds {values: [u8]}
│ ~items := values
│ ■ Δ the_split_off(&~items, at): split {tail} → split {items, tail} │ out_of_bounds → out_of_bounds {items}
╵

control append_to(values: [u8], other: [u8]) ■ done {values: [u8]}
│ ~items := values
│ the_append(&~items, other)
│ ■ done {items}
╵

control pop_first_of(map: u16 ⇀ u32)
    ■ item {key: u16, value: u32, rest: u16 ⇀ u32}
    ■ empty {rest: u16 ⇀ u32}
│ ~entries := map
│ ■ Δ the_pop_first(&~entries)
│ ├ item {key, value} → item {key, value, entries}
│ └ empty             → empty {entries}
╵

control emit_of(text: string) ■ done uses console.write
│ forward the_emit(&text)
╵

control trim_of(text: string) ■ done {trimmed: string}
│ ■ done {the_trim(text)}
╵

control text_of(bytes: [u8]) ■ text {value: string} │ invalid {at: usize}
│ ■ Δ the_as_text(&bytes): text {value} → text {clone(value)} │ invalid {at} → invalid {at}
╵

async control given_and_taken(sent: u8) ■ got {value: u8} │ none │ stopped
│ Δ the_promise(): made {giver, ~taker}
│ Δ the_give(▾giver, sent): given │ gone {back}
│ ■ Δ await the_await_take(~taker): given {value} → got {value} │ abandoned → none │ cancelled → stopped
╵

control drops(taker: future<u8>) ■ done
│ ■ done
╵

control given_to_no_one(sent: u8) ■ left │ back {value: u8}
│ Δ the_promise(): made {giver, taker}
│ drops(taker)
│ ■ Δ the_give(▾giver, sent): given → left │ gone {value} → back {value}
╵

async control abandoned_and_taken() ■ got {value: u8} │ none │ stopped
│ Δ the_promise(): made {giver, ~taker}
│ the_abandon(▾giver)
│ ■ Δ await the_await_take(~taker): given {value} → got {value} │ abandoned → none │ cancelled → stopped
╵

async control waits() ■ got {value: u8} │ none │ stopped
│ Δ the_promise(): made {giver, ~taker}
│ early := Δ await the_await_take(~taker)
│ ├ given {value} → value
│ ├ abandoned     → 1
│ └ cancelled     → 2
│ the_abandon(▾giver)
│ ■ stopped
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
//! run swap_in([1, 2, 3], 2, 0) => done changed {[3, 2, 1]}
//! run swap_in([1, 2, 3], 2, 2) => done changed {[1, 2, 3]}
//! run swap_in([1, 2, 3], 3, 0) => done missing {[1, 2, 3]}
//! run swap_in([1, 2, 3], 0, 3) => done missing {[1, 2, 3]}
//! run slide_in([1, 2, 3, 4], 3, 1) => done changed {[1, 4, 2, 3]}
//! run slide_in([1, 2, 3, 4], 0, 2) => done changed {[2, 3, 1, 4]}
//! run slide_in([1, 2, 3], 2, 2) => done changed {[1, 2, 3]}
//! run slide_in([1, 2, 3], 3, 0) => done missing {[1, 2, 3]}
//! run slide_in([1, 2, 3], 0, 3) => done missing {[1, 2, 3]}
//! run split_in([1, 2, 3], 1) => done split {[1], [2, 3]}
//! run split_in([1, 2, 3], 3) => done split {[1, 2, 3], []}
//! run split_in([1, 2, 3], 4) => done out_of_bounds {[1, 2, 3]}
//! run append_to([1], [2, 3]) => done done {[1, 2, 3]}
//! run append_to([], []) => done done {[]}
//! run pop_first_of({2 ↦ 20, 1 ↦ 10}) => done item {1, 10, {2 ↦ 20}}
//! run pop_first_of(∅) => done empty {∅}
//! run emit_of("hi") => done done trace [emit("hi") -> done]
//! run trim_of("  a b ") => done done {"a b"}
//! run text_of([104, 195, 169]) => done text {"hé"}
//! run text_of([]) => done text {""}
//! run text_of([104, 195, 40]) => done invalid {1}
//! run given_and_taken(7) => done got {7}
//! run given_to_no_one(7) => done back {7}
//! run abandoned_and_taken() => done none
//! run waits() cancel_at 1 => done stopped
//! run waits() => deadlocked
//! run the_checked_add(40, 2) => done sum {42}
//! run the_checked_add(9223372036854775807, 1) => done overflow
//! run the_checked_sub(2, 44) => done difference {-42}
//! run the_checked_sub(-9223372036854775808, 1) => done overflow
//! run the_checked_mul(-6, 7) => done product {-42}
//! run the_checked_mul(9223372036854775807, 2) => done overflow
//! run the_checked_div(85, 2) => done quotient {42}
//! run the_checked_div(-9223372036854775808, -1) => done overflow
//! check
"#;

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
            OPERATIONS.contains(&name.as_str()) || name == "trim",
            "{name} is no operation of the core"
        );
    }
    assert_eq!(names.len(), 23, "{names:?}");
    assert_eq!(names.iter().filter(|name| *name == "take").count(), 2);
    let program = format!("{}{PRELUDE_RUNS}", prelude_program(&entries));
    let report = script::check_surface(&program);
    assert!(
        report.failures.is_empty(),
        "{:?}\n{program}",
        report.failures
    );
    assert_eq!(report.runs, 51);
}
