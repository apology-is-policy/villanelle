//! The exit of phase 5 (`docs/v2/review.md`, section 12): the table of its
//! features names tests, clauses and constructs that exist, one row for each
//! form of `docs/v2/analysis.md`; and the workaround of the paper corpus that
//! was the last to go.

use std::collections::BTreeSet;
use villanelle_v2::generate::{
    BORROW_CONSTRUCTS, BREADTH_CONSTRUCTS, CONSTRUCTS, DATA_CONSTRUCTS, TASK_CONSTRUCTS,
};
use villanelle_v2::{check, load_surface, script};

const REVIEW: &str = include_str!("../../docs/v2/review.md");
const PAGE: &str = include_str!("../../docs/v2/analysis.md");
const CORE: &str = include_str!("../../docs/v2/core.md");
const FACTS: &str = include_str!("../../docs/v2/facts.md");
const SURFACE: &str = include_str!("../../docs/v2/surface.md");
const EMPTY: &str = include_str!("slice2_surface/empty_vectors.rails");

/// The cells of each row of the first table under a heading.
fn table(text: &'static str, heading: &str) -> Vec<Vec<&'static str>> {
    let section = text
        .split("\n#")
        .find(|s| s.trim_start_matches(['#', ' ']).starts_with(heading))
        .unwrap_or_else(|| panic!("no section `{heading}`"));
    section
        .lines()
        .filter(|line| line.starts_with("| "))
        .skip(2)
        .map(|row| {
            let cells: Vec<_> = row.split('|').map(str::trim).collect();
            cells[1..cells.len() - 1].to_vec()
        })
        .collect()
}

fn quoted(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// Whether `suite::test` is a test of that file of `v2/tests`.
fn is_a_test(name: &str) -> bool {
    let (suite, test) = name.split_once("::").expect("suite::test");
    let path = format!("{}/tests/{suite}.rs", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    source.contains(&format!("#[test]\nfn {test}() {{"))
}

#[test]
fn the_table_of_the_features_names_what_exists() {
    let forms: Vec<_> = table(PAGE, "2. The forms").iter().map(|r| r[0]).collect();
    let rows = table(REVIEW, "12.2 The features");
    assert_eq!(rows.iter().map(|r| r[0]).collect::<Vec<_>>(), forms);
    let constructs: BTreeSet<&str> = CONSTRUCTS
        .iter()
        .chain(&DATA_CONSTRUCTS)
        .chain(&BORROW_CONSTRUCTS)
        .chain(&TASK_CONSTRUCTS)
        .chain(&BREADTH_CONSTRUCTS)
        .copied()
        .collect();
    let mut without_a_construct = Vec::new();
    for row in rows {
        let [form, rules, runs, refused, compiled, generated] = row[..] else {
            panic!("six cells: {row:?}")
        };
        let mut clauses = 0;
        for clause in rules.split(", ") {
            let defined = format!("**{}", clause.trim_end_matches(']'));
            assert!(
                [CORE, FACTS, SURFACE].iter().any(|t| {
                    t.contains(&defined)
                        || t.contains(&format!("**{}**", &clause[1..clause.len() - 1]))
                }),
                "{form}: no clause {clause}"
            );
            clauses += 1;
        }
        assert!(clauses > 0, "{form} names no clause");
        for cell in [runs, refused, compiled] {
            let tests = quoted(cell);
            assert!(!tests.is_empty(), "{form} names no test in {cell}");
            for test in tests {
                assert!(is_a_test(test), "{form}: no test `{test}`");
            }
        }
        let written = quoted(generated);
        if written.is_empty() {
            without_a_construct.push(form);
        }
        for construct in written {
            // Generic code is generated as Rails text, whose test counts it.
            let known = constructs.contains(construct)
                || (construct.contains("::") && is_a_test(construct));
            assert!(known, "{form}: `{construct}`");
        }
    }
    assert!(without_a_construct.is_empty(), "{without_a_construct:?}");
}

/// The clause that the checker has against `source`, if it has one, after its
/// runs went as its directives say; and the rules at which they are stuck.
fn verdict(source: &str) -> (Option<&'static str>, Vec<String>) {
    let program = load_surface(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let clause = check::check(&program).err().map(|error| error.clause);
    let runs = source.replace("//! check\n", "");
    let report = script::check_surface(&runs);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert_eq!(report.runs, 3);
    (clause, report.stuck.into_iter().collect())
}

#[test]
fn an_empty_vector_of_obligations_is_consumed_by_take_o5() {
    let report = script::check_surface(EMPTY);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert_eq!((report.runs, report.compared), (3, 3));
    assert_eq!(verdict(EMPTY), (None, vec![]));

    // Without the precondition an element may be there, and in a run it is.
    let (work, runs) = EMPTY.split_once("//! run closes_the_last_first()").unwrap();
    let hosts = runs.split_once("; close ->").unwrap().0;
    let work = work
        .replace(" ⊢ len(tickets) = 0", "")
        .replace("│ ∀ token ∈ ▾tickets\n│ ║ close(▾token)\n", "")
        .replace("dispose([])", "dispose(▾tickets)");
    let one = format!("{work}//! run closes_the_last_first(){hosts}] => stuck X6 E-Impossible\n");
    assert_eq!(
        verdict(&one),
        (Some("P6"), vec!["X6 E-Impossible".to_string()])
    );

    // Without the `take` the vector is left, and its type may hold obligations.
    let left = EMPTY.replace("│ Δ take(rest): item → ⊥ │ empty\n", "");
    assert_ne!(left, EMPTY);
    assert_eq!(verdict(&left), (Some("O5"), vec![]));
}
