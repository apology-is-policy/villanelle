//! The warnings of section 8 of `docs/v2/surface.md` in `vn2 check` (finding
//! RS72): on standard error, each once, beside a verdict that they leave as
//! it is.
use std::process::{Command, Output};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/warnings");

/// `vn2 check` of a program that takes the arm `high` of `one` twice where it
/// cannot happen, and has two routes that no label mentions and a `¬`.
const SAID: [&str; 4] = [
    // An imported file's control, as the entry file names it.
    "entry.rails: unit.gone:5: warning: the route `there` is never mentioned in a later label mask [U17]",
    // A generic control with two instances.
    "entry.rails: lost:26: warning: the route `here` is never mentioned in a later label mask [U17]",
    "entry.rails: two:44: warning: `¬a` on a two-path decision can be written directly as `b` [U5]",
    // Nothing of `any`, whose instances have the same arm (Q5 of the core).
    "entry.rails: pick:13: warning: the alternative `high` of `one` cannot happen here; mark its arm `→ ⊥` [U16]",
];

fn vn2(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vn2"))
        .current_dir(DIR)
        .args(arguments)
        .output()
        .unwrap()
}

fn sorted(lines: &[u8]) -> Vec<String> {
    let mut lines: Vec<String> = String::from_utf8_lossy(lines)
        .lines()
        .map(String::from)
        .collect();
    lines.sort_unstable();
    lines
}

#[test]
fn check_prints_each_warning_once_and_accepts_the_file_rs72() {
    let mut expected = SAID;
    expected.sort_unstable();
    let checked = vn2(&["check", "entry.rails"]);
    assert_eq!(sorted(&checked.stderr), expected);
    let told = String::from_utf8(checked.stdout).unwrap();
    assert!(told.starts_with("1 files checked, "), "{told}");
    assert!(told.ends_with(" 0 failures\n"), "{told}");
    assert_eq!(told.lines().count(), 1, "{told}");
    assert!(checked.status.success());

    // The certificate text holds none of them.
    let certified = vn2(&["check", "--certificates", "entry.rails"]);
    assert_eq!(sorted(&certified.stderr), expected);
    assert!(certified.status.success());
    let text = String::from_utf8(certified.stdout).unwrap();
    assert!(!text.contains("warning"), "{text}");
    let count = villanelle_v2::certificate::validate(&text).unwrap();
    assert!(
        told.contains(&format!(" {count} certificates validated")),
        "{told}"
    );
}

#[test]
fn a_file_without_a_warning_says_nothing_on_standard_error_rs72() {
    let checked = vn2(&["check", "../../library/ordering.rails"]);
    assert_eq!(String::from_utf8_lossy(&checked.stderr), "");
    assert!(checked.status.success());
}

#[test]
fn a_refused_file_has_the_warnings_of_the_reader_and_its_error_rs72() {
    let path = std::env::temp_dir().join(format!("vn2_warnings_{}.rails", std::process::id()));
    let source = "\
extern control step(x: u32) ■ a │ b

control stray(x: u32) ■ done {v: u32}
│ Δ step(x)
│ ├ a → there
│ └ b → ■ done {1}
│ ■ done {x + 1}
╵
";
    std::fs::write(&path, source).unwrap();
    let name = path.to_str().unwrap();
    let checked = vn2(&["check", name]);
    let _ = std::fs::remove_file(&path);
    let route = "warning: the route `there` is never mentioned in a later label mask [U17]";
    assert_eq!(
        sorted(&checked.stderr),
        [format!("{name}: stray:5: {route}")]
    );
    let told = String::from_utf8(checked.stdout).unwrap();
    assert!(told.contains("may overflow `u32` [P5]"), "{told}");
    assert!(told.ends_with(" 1 failures\n"), "{told}");
    assert!(!checked.status.success());
}
