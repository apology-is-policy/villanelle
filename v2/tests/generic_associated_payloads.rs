//! An outcome binder has the associated type of the selected implementation.
use villanelle_v2::{check, load_surface_with_templates, script};

const SOURCE: &str = r#"
trait collection
│ type item
╵

struct texts {}
implement collection for texts
│ type item := string
╵

extern resource token
extern control close(t: token) ■ closed uses io
struct tickets {}
implement collection for tickets
│ type item := token
╵

control relay<rule: collection>(values: [rule.item], witness: &rule) ■ ready {items: [rule.item]}
│ ■ ready {values}
╵

control last(values: [string]) ■ result {word: string}
│ witness := texts {}
│ Δ relay(values, witness): ready {items}
│ ~word := ""
│ ∀ item ∈ ▾items
│ ║ word ← item
│ ■ result {word}
╵

control close_all(values: [token]) ■ closed
│ witness := tickets {}
│ Δ relay(▾values, witness): ready {items}
│ ∀ item ∈ ▾items
│ ║ close(▾item)
│ ■ closed
╵
"#;

#[test]
fn an_owned_walk_uses_the_concrete_associated_element_of_its_callee() {
    let source = format!(
        "{SOURCE}\n//! check\n//! run last([]) => done result {{\"\"}}\n//! run last([\"first\", \"last\"]) => done result {{\"last\"}}\n//! run close_all([token#2, token#1]) with [close -> closed; close -> closed] => done closed trace [close(token#2) -> closed {{}}; close(token#1) -> closed {{}}]\n"
    );
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (3, 3));
    let (typed, templates) = load_surface_with_templates(&source).unwrap();
    for program in [&typed, &templates.unwrap()] {
        check::check(program).unwrap().revalidate().unwrap();
    }
}

#[test]
fn associated_owners_still_require_completion_and_cannot_be_moved_twice() {
    let wrong = SOURCE.replace("│ ║ close(▾item)", "│ ║ close(▾item)\n│ ║ close(▾item)");
    let source =
        format!("{wrong}\n//! run close_all([token#2]) with [close -> closed] => stuck X2 E-Var\n");
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    assert!(report.stuck_in.contains_key("close_all"));
    let (typed, _) = load_surface_with_templates(&wrong).unwrap();
    let error = check::check(&typed).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), ("close_all", "O2"));
}
