//! A membership query borrows the key and map for the duration of the decision.
use std::fmt::Write;
use villanelle_v2::{check, codegen, host, oracle, script, surface};

const ENTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/membership_client.rails");
const SOURCE: &str = r#"
import "../library/membership.rails" as membership

extern resource ticket
control check_owners(values: string ⇀ ticket, key: string)
    ■ observed {seen: bool, original: string ⇀ ticket}
│ seen := Δ membership.contains_key(values, key): present → true │ absent → false
│ ■ observed {seen, ▾values}
╵

control check_and_write(values: string ⇀ string, key: string)
    ■ observed {seen: bool, current: string ⇀ string}
│ ~table := values
│ found := Δ membership.contains_key(table, key): present → true │ absent → false
│ Δ table.insert("changed", "after"): inserted │ replaced {old}
│ ■ observed {found, table}
╵

control retained(values: string ⇀ string, key: string) ■ got {item: string} │ missing
│ ~table := values
│ ~query := key
│ Δ table.get(query): found {value} │ missing → ■
│ Δ membership.contains_key(table, query): present │ absent
│ query ← "changed"
│ ■ got {clone(value)}
╵
"#;

fn elaborate(s: &str) -> surface::Elaborated {
    surface::elaborate_with_files(ENTRY, &mut |path| {
        if path == ENTRY {
            Ok(s.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        }
    })
    .unwrap()
}

#[test]
fn membership_preserves_every_resource_and_leaves_the_map_writable() {
    let mut cases = Vec::new();
    for size in [0, 1, 4, 5, 17, 65] {
        let map = format!(
            "{{{}}}",
            (0..size)
                .map(|i| format!(r#""k{i:03}" ↦ ticket#{}"#, i + 1))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for index in [-1, 0, size / 2, size - 1, size] {
            let key = format!("k{index:03}");
            let found = (0..size).contains(&index);
            cases.push((
                format!("check_owners({map}, {key:?})"),
                format!("done observed {{{found}, {map}}}"),
            ));
        }
    }
    for (key, found) in [("changed", true), ("other", false)] {
        cases.push((
            format!(r#"check_and_write({{"changed" ↦ "before"}}, {key:?})"#),
            format!(r#"done observed {{{found}, {{"changed" ↦ "after"}}}}"#),
        ));
    }
    let mut directives = String::new();
    for (call, want) in &cases {
        writeln!(directives, "//! run {call} => {want}").unwrap();
    }
    let report = script::check_surface_entry(ENTRY, &format!("{SOURCE}\n//! check\n{directives}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (32, 32));
    let elaborated = elaborate(SOURCE);
    let typed = elaborated.resolve().unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    let core = elaborated.closed_program().unwrap().print();
    let (_, runs) = script::native_runs(&format!("{core}\n{directives}")).unwrap();
    assert_eq!(runs.len(), cases.len());
    for bits in [32, 64] {
        // The script checks the expected map as a value, including the empty map.
        // Compare native output in the oracle's canonical spelling at this width.
        let expected: Vec<_> = runs
            .iter()
            .map(|run| {
                oracle::run(
                    &typed,
                    &run.entry,
                    run.arguments.clone(),
                    &mut host::Script::default(),
                    &run.config(bits),
                )
                .end
                .to_string()
            })
            .collect();
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), cases.len());
            for ((end, trace), want) in results.iter().zip(&expected) {
                assert_eq!(&end.to_string(), want);
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn a_membership_reply_preserves_an_existing_value_loan() {
    let call = r#"retained({"k" ↦ "old"}, "k")"#;
    let valid = format!("{SOURCE}\n//! run {call} => done got {{\"old\"}}\n");
    let report = script::check_surface_entry(ENTRY, &valid);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    check::check(&elaborate(&valid).resolve().unwrap())
        .unwrap()
        .revalidate()
        .unwrap();
    let wrong = SOURCE.replace(
        r#"query ← "changed""#,
        r#"Δ table.insert("new", "write"): inserted │ replaced {old}"#,
    );
    let report =
        script::check_surface_entry(ENTRY, &format!("{wrong}\n//! run {call} => stuck X4 B1\n"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck_in.contains_key("retained"));
    let error = check::check(&elaborate(&wrong).resolve().unwrap()).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), ("retained", "L3"));
}
