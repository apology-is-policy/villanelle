//! Every standard collection exports proofs checkable from their text alone.
use std::process::Command;
use villanelle_v2::certificate;

const MODULES: [&str; 11] = [
    "library/heap.rails",
    "library/membership.rails",
    "library/ordered_search.rails",
    "library/ordering.rails",
    "library/partition.rails",
    "library/powersort_schedule.rails",
    "library/reduction.rails",
    "library/search.rails",
    "library/sequence_batches.rails",
    "library/text.rails",
    "library/traversal.rails",
];

#[test]
fn the_installed_modules_are_canonical_and_every_exported_question_has_a_valid_proof() {
    let compiler = env!("CARGO_BIN_EXE_vn2");
    let formatted = Command::new(compiler)
        .arg("format")
        .args(MODULES)
        .arg("--check")
        .output()
        .unwrap();
    assert!(
        formatted.status.success(),
        "format: {}{}",
        String::from_utf8_lossy(&formatted.stdout),
        String::from_utf8_lossy(&formatted.stderr)
    );
    let export = Command::new(compiler)
        .args(["check", "--certificates"])
        .args(MODULES)
        .output()
        .unwrap();
    assert!(
        export.status.success(),
        "check: {}{}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let text = String::from_utf8(export.stdout).unwrap();
    let mut expected = 0;
    for (part, file) in text.split("\n# library/").skip(1).zip(MODULES) {
        let (filename, body) = part.split_once('\n').unwrap();
        assert_eq!(filename, file.strip_prefix("library/").unwrap());
        let questions = body
            .lines()
            .filter(|line| line.starts_with("question "))
            .count();
        assert!(questions > 0, "{filename} has no checked question");
        expected += questions;
    }
    assert_eq!(text.matches("\n# library/").count(), MODULES.len());
    assert_eq!(certificate::validate(&text).unwrap(), expected);
    assert!(text.contains(&format!(
        "{} files checked, {expected} certificates validated, 0 failures",
        MODULES.len()
    )));

    // A trivially closed membership goal has no proof for the opposite terminal.
    let (before, membership) = text.split_once("\n# library/membership.rails\n").unwrap();
    let forged_part = membership.replacen("\ngoal n0\n", "\ngoal n1\n", 1);
    assert_ne!(forged_part, membership);
    let forged = format!("{before}\n# library/membership.rails\n{forged_part}");
    let error = certificate::validate(&forged).unwrap_err();
    assert!(
        error.contains("contains_key") && error.contains("leave a case open"),
        "{error}"
    );
}
