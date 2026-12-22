//! `docs/v2/analysis.md` says of each form of phase 5 what the facts can
//! leave out of the histories of a control and what they cannot, and names a
//! program for each. These tests hold the page to the programs, and the
//! programs to the two semantics and the checker.

use std::collections::{BTreeMap, BTreeSet};
use villanelle_v2::{check, load_surface, script};

const PAGE: &str = include_str!("../../docs/v2/analysis.md");
const KNOWN: &str = include_str!("precision/known.rails");
const LOST: &str = include_str!("precision/lost.rails");

/// The first clause and message that the checker has against each control of
/// a file, if it has any.
fn verdicts(source: &str) -> BTreeMap<String, Option<(&'static str, String)>> {
    let program = load_surface(source).unwrap_or_else(|error| panic!("{error}"));
    check::check_each(&program)
        .unwrap_or_else(|error| panic!("{error}"))
        .into_iter()
        .map(|(control, error)| (control, error.map(|error| (error.clause, error.message))))
        .collect()
}

/// The text of each control of a file that has an arm `⊥`, by its name.
fn with_an_impossible_arm(source: &str) -> BTreeMap<&str, &str> {
    source
        .split("\n\n")
        .filter_map(|block| {
            let mut code = block.lines().filter(|line| !line.starts_with('┄'));
            let head = code.clone().find(|line| line.contains("control "))?;
            if !code.any(|line| line.contains('⊥')) {
                return None;
            }
            let name = head.split("control ").nth(1)?.split(['(', '<']).next()?;
            Some((name, block))
        })
        .collect()
}

/// The names in one column of the table of section 3 of the page.
fn listed(column: usize) -> BTreeSet<&'static str> {
    let section = PAGE.split("\n## ").find(|s| s.starts_with("3. ")).unwrap();
    let mut names = BTreeSet::new();
    for row in section
        .lines()
        .filter(|line| line.starts_with("| "))
        .skip(2)
    {
        let cell = row.split('|').nth(column).unwrap();
        for name in cell.split('`').skip(1).step_by(2) {
            assert!(names.insert(name), "`{name}` stands twice in the table");
        }
    }
    names
}

#[test]
fn what_the_page_calls_known_is_proved_and_runs() {
    let report = script::check_surface(KNOWN);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert!(report.stuck.is_empty() && report.compared == report.runs);
    let arms = with_an_impossible_arm(KNOWN);
    assert_eq!(arms.keys().copied().collect::<BTreeSet<_>>(), listed(2));
    for name in arms.keys() {
        assert!(
            KNOWN.contains(&format!("//! run {name}(")) || called_by_a_run(KNOWN, name),
            "no run enters `{name}`"
        );
    }
}

/// Whether a control that a directive runs passes on to `name`.
fn called_by_a_run(source: &str, name: &str) -> bool {
    source.split("\n\n").any(|block| {
        block.contains(&format!("forward {name}("))
            && block
                .split("control ")
                .nth(1)
                .and_then(|rest| rest.split('(').next())
                .is_some_and(|caller| source.contains(&format!("//! run {caller}(")))
    })
}

#[test]
fn what_the_page_calls_lost_is_refused_and_never_reached() {
    let report = script::check_surface(LOST);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert!(report.stuck.is_empty() && report.compared == report.runs);
    let arms = with_an_impossible_arm(LOST);
    assert_eq!(arms.keys().copied().collect::<BTreeSet<_>>(), listed(3));
    let verdicts = verdicts(LOST);
    for (control, verdict) in &verdicts {
        // An instance has the name of its control and its types.
        let name = control.split('⟨').next().unwrap();
        match verdict {
            Some((clause, message)) => {
                assert!(arms.contains_key(name), "`{control}`: [{clause}] {message}");
                assert_eq!(*clause, "P6", "`{control}`: {message}");
            }
            None => assert!(!arms.contains_key(name), "`{control}` is accepted"),
        }
    }
    for (name, block) in &arms {
        assert!(
            LOST.contains(&format!("//! run {name}(")) || called_by_a_run(LOST, name),
            "no run enters `{name}`"
        );
        // The arm in question is the last of the control: with another end
        // for it the checker has nothing against the program, so whatever
        // else the control claims is proved.
        let end = block.split("■ ").nth(1).unwrap();
        let end = end.split([' ', '\n']).next().unwrap();
        let (before, after) = block.rsplit_once('⊥').unwrap();
        let disposed = LOST.replace(block, &format!("{before}■ {end}{after}"));
        assert_eq!(
            self::verdicts(&disposed)[*name],
            None,
            "`{name}` with its last arm disposed"
        );
    }
}
