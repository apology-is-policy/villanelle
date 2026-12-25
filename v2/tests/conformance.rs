//! The conformance suite of the current slice.
//!
//! Every file under `tests/slice1` is a program in the core text form with
//! its directives. The suite carries them out, and then checks that the
//! files together reach what the slice must reach: every rule of the
//! semantics applied, every way of being stuck met, and every refusal of
//! `resolve` given, each by the clause it is named after. Each run that ends
//! is compared with the erased semantics on the way (`script::check`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use villanelle_v2::{script, text};

fn files() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/slice1");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).expect("the directory of slice 1") {
        let path = entry.expect("an entry").path();
        if path
            .extension()
            .is_some_and(|extension| extension == "core")
        {
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            out.push((
                name,
                std::fs::read_to_string(&path).expect("a readable file"),
            ));
        }
    }
    out.sort();
    assert!(!out.is_empty());
    out
}

/// The rules of section 6 that a statement of slice 1 can apply.
const RULES: [&str; 16] = [
    "E-Skip",
    "E-Bind",
    "E-Assign",
    "E-Oblige",
    "E-Test",
    "E-Decide",
    "E-Call",
    "E-Exit",
    "E-Extern",
    "E-Loop",
    "E-Again",
    "E-Leave",
    "E-Convert",
    "E-Float",
    "E-Cond",
    "E-Select",
];

/// The ways of being stuck that slice 1 has, as the row of the table of
/// section 6.10 and the clause without a successor.
const STUCK: [&str; 16] = [
    "X1 E-End",
    "X2 E-Var",
    "X2 E-Assign",
    "X3 E-Bind",
    "X6 E-Impossible",
    "X7 E-Arith",
    "X7 E-Convert",
    "X7 E-Fn",
    "X7 E-Oblige",
    "X7 E-Call",
    "X7 E-Extern",
    "X7 E-Exit",
    "X7 E-Loop",
    "X7 E-Again",
    "X9 E-Effect",
    "X10 E-Decide",
];

/// The clauses by which `resolve` refuses a program.
const REFUSALS: [&str; 9] = ["W1", "W2", "W3", "W4", "W5", "W7", "C1", "C2", "C3"];

#[test]
fn slice_one_conforms() {
    let mut failures = Vec::new();
    let mut rules: BTreeMap<&str, u64> = BTreeMap::new();
    let mut stuck = BTreeSet::new();
    let mut refusals = BTreeSet::new();
    let mut runs = 0;
    let mut compared = 0;
    for (name, source) in files() {
        let report = script::check(&source);
        if report.runs == 0 && report.rejected.is_none() && report.failures.is_empty() {
            failures.push(format!("{name}: the file has no directive"));
        }
        failures.extend(
            report
                .failures
                .iter()
                .map(|failure| format!("{name}: {failure}")),
        );
        runs += report.runs;
        compared += report.compared;
        for (clause, count) in report.rules {
            *rules.entry(clause).or_insert(0) += count;
        }
        stuck.extend(report.stuck);
        refusals.extend(report.rejected);
    }
    for rule in RULES {
        if !rules.contains_key(rule) {
            failures.push(format!("no run applies [{rule}]"));
        }
    }
    for state in STUCK {
        if !stuck.contains(state) {
            failures.push(format!("no run is stuck by {state}"));
        }
    }
    for clause in REFUSALS {
        if !refusals.contains(clause) {
            failures.push(format!("no program is refused by [{clause}]"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(runs > 0);
    // Every run that ends is also carried out under the erased semantics.
    assert!(compared > 0 && compared < runs);
}

/// Printing a program and reading the print gives the same program.
#[test]
fn the_printer_and_the_reader_agree() {
    for (name, source) in files() {
        let first = text::parse(&source)
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .print();
        let second = text::parse(&first)
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .print();
        assert_eq!(first, second, "{name}");
    }
}

/// A recursion 200,000 activations deep runs in the oracle and the erased
/// semantics in a time linear in its depth: an access looks only at the
/// borrow tags of its own root, not at those of every activation below it.
/// Before, every access scanned every tag ever made, and a run of this depth
/// took minutes (16,000 activations took 1.4 s in a release build, four times
/// as long at each doubling); now it takes seconds in a debug build. The
/// limit is generous, so that the load of the machine cannot fail the test.
#[test]
fn a_deep_recursion_runs_in_time_linear_in_its_depth() {
    let source = "control count(n : u32) ■ { total {value : u32} ⇐ value = n }
⊤ ▷ t : ? n = 0
t.true ▷ ■ total {0}
⊤ ▷ r : Δ count(n - 1) ▸ total {rest}
⊤ ▷ ■ total {rest + 1}

//! run count(200000) => done total {200000}
";
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(script::check(source));
    });
    let report = receiver
        .recv_timeout(std::time::Duration::from_secs(120))
        .expect("the run ends within two minutes");
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
}

#[test]
fn scripted_outcomes_are_read_in_the_declared_type_ro21() {
    let source = include_str!("slice2/scripted_outcome_types.core");
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.compared, 4);
    let wrong_trace = source.replace(
        "trace [relay_host(outcome.off {})",
        "trace [relay_host(outcome.same {0})",
    );
    let trace_result = script::check(&wrong_trace);
    assert_eq!(
        trace_result.failures.len(),
        1,
        "{:?}",
        trace_result.failures
    );
    assert!(
        trace_result.failures[0].contains("trace"),
        "{:?}",
        trace_result.failures
    );
    let wrong = source.replace(
        "supply -> give {outcome.same {7}}",
        "supply -> give {outcome.first_only {}}",
    );
    let rejected = script::check(&wrong);
    assert_eq!(rejected.failures.len(), 1, "{:?}", rejected.failures);
    assert!(
        rejected.failures[0].contains("has no alternative `first_only`"),
        "{:?}",
        rejected.failures
    );
}

#[test]
fn copy_is_a_declaration_modifier_and_a_name_in_ordinary_positions() {
    let source = "pub copy struct label {copy: u8}
copy variant choice: item {copy: u8}
control named(copy: label) ■ got {copy: u8}
│ ■ got {copy.copy}
╵
";
    let printed = villanelle_v2::surface::elaborate(source).unwrap().print();
    assert_eq!(text::parse(&printed).unwrap().print(), printed);
    let run = "//! run named(label {9}) => done got {9}\n";
    let report = script::check(&format!("{printed}{run}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    assert!(text::parse("copy control bad() ■ {ok {}}").is_err());
}

/// The words that the reader of the core text compares with, as its source
/// has them.
fn words_of_the_core() -> BTreeSet<&'static str> {
    let source = include_str!("../src/text.rs");
    source
        .split('"')
        .filter(|word| {
            word.starts_with(|first: char| first.is_ascii_lowercase())
                && word.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        })
        .collect()
}

/// Review finding RS74. A name that a Rails program may use reads back from
/// the printed core, whatever the core text form has the word for: each word
/// of its reader is tried in each place where a name stands.
#[test]
fn every_name_of_rails_reads_back_from_the_printed_core_rs74() {
    let places = [
        (
            "a parameter",
            "control f(@: u8) ■ {ok {n: u8}}\n│ ■ ok {@}\n╵",
        ),
        (
            "a value",
            "control f(n: u8) ■ {ok {n: u8}}\n│ @ := n\n│ ■ ok {@}\n╵",
        ),
        (
            "a variable",
            "control f(n: u8) ■ {ok {n: u8}}\n│ ~@ := n\n│ @ ← 1\n│ ■ ok {@}\n╵",
        ),
        (
            "a site",
            "extern control g() ■ {a │ b}\ncontrol f() ■ {ok │ no}\n│ @: Δ g(): a │ b\n╞═ @.a\n│ ┆ ■ ok\n╞═ @.b\n│ ┆ ■ no\n╵",
        ),
        (
            "an alternative",
            "extern control g() ■ {@ │ other}\ncontrol f() ■ {ok}\n│ Δ g(): @ │ other\n│ ■ ok\n╵",
        ),
        (
            "a payload field",
            "control f() ■ {ok {@: u8}}\n│ ■ ok {1}\n╵",
        ),
        (
            "a field",
            "struct s {@: u8}\ncontrol f(v: s) ■ {ok {n: u8}}\n│ ■ ok {v.@}\n╵",
        ),
        (
            "a struct",
            "struct @ {n: u8}\ncontrol f(v: @) ■ {ok {n: u8}}\n│ ■ ok {v.n}\n╵",
        ),
        (
            "a control",
            "control @() ■ {ok}\n│ ■ ok\n╵\ncontrol f() ■ {ok}\n│ Δ @(): ok\n│ ■ ok\n╵",
        ),
        (
            "a function",
            "function @(n: u8): u8 := n\ncontrol f(n: u8) ■ {ok {n: u8}}\n│ ■ ok {@(n)}\n╵",
        ),
        (
            "an effect",
            "extern control g() ■ {a} uses @\ncontrol f() ■ {ok} uses @\n│ Δ g(): a\n│ ■ ok\n╵",
        ),
    ];
    let mut names = BTreeSet::new();
    for word in words_of_the_core() {
        for (place, program) in places {
            let source = format!("{}\n", program.replace('@', word));
            // Some words are reserved in Rails, or in this place.
            let Ok(tree) = villanelle_v2::surface::elaborate(&source) else {
                continue;
            };
            if villanelle_v2::resolve::resolve(&tree).is_err() {
                continue;
            }
            let printed = tree.print();
            let read = text::parse(&printed);
            let read =
                read.unwrap_or_else(|error| panic!("`{word}` as {place}: {error}\n{printed}"));
            assert_eq!(read.print(), printed, "`{word}` as {place}");
            names.insert((word, place));
        }
    }
    for word in ["top", "retains", "copy", "policy", "keeps"] {
        for (place, _) in places {
            assert!(names.contains(&(word, place)), "`{word}` as {place}");
        }
    }
}
