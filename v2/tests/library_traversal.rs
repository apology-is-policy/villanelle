//! Public window reads and map ranks retain the source's order and borrows.
use std::fmt::Write;
use villanelle_v2::{check, codegen, load_surface_file_with_templates, script, surface};

const SOURCE: &str = include_str!("library_support/traversal.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/traversal.rails"
);

#[test]
fn windows_use_half_open_coordinates_and_map_ranks_use_key_order() {
    let labels = ["zero", "one", "two"];
    let mut cases = Vec::new();
    for start in 0..=4 {
        for end in 0..=4 {
            for at in 0..=3 {
                let want = if start > end || end > labels.len() {
                    "done invalid {}".to_owned()
                } else if at < end - start {
                    format!("done found {{{:?}}}", labels[start + at])
                } else {
                    "done outside {}".to_owned()
                };
                cases.push((format!("read({labels:?}, {start}, {end}, {at})"), want));
            }
        }
    }
    cases.push((format!("last_offset({labels:?})"), "done outside {}".into()));
    for size in [0_usize, 1, 5, 17, 65] {
        let map = format!(
            "{{{}}}",
            (0..size)
                .rev()
                .map(|i| format!(r#""k{i:03}" ↦ "v{i}""#))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for at in [0, size / 2, size.saturating_sub(1), size, size + 1] {
            let want = if at < size {
                format!(r#"done found {{"k{at:03}", "v{at}", {}}}"#, at + 1)
            } else {
                "done finished {}".into()
            };
            cases.push((format!("entry({map}, {at})"), want));
        }
    }
    let mut directives = String::new();
    for (args, end) in &cases {
        writeln!(directives, "//! run {args} => {end}").unwrap();
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{directives}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (126, 126));
    let (typed, abstract_types) = load_surface_file_with_templates(FILE).unwrap();
    for program in [&typed, &abstract_types.unwrap()] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, runs) = script::native_runs(&format!("{core}\n{directives}")).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), cases.len());
            for ((end, trace), (_, want)) in results.iter().zip(&cases) {
                assert_eq!(&end.to_string(), want);
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn a_window_item_keeps_its_source_live_and_rejects_an_intervening_write() {
    let call = r#"held(["left","middle","right"], 1, 2)"#;
    let valid = format!("{SOURCE}\n//! run {call} => done found {{\"middle\"}}\n");
    let report = script::check_surface_entry(FILE, &valid);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let (prefix, caller) = SOURCE.split_once("control held").unwrap();
    let changed = caller.replace(
        "│ ■ found {clone(value)}",
        "│ source.push(\"later\")\n│ ■ found {clone(value)}",
    );
    let source = format!("{prefix}control held{changed}");
    let report =
        script::check_surface_entry(FILE, &format!("{source}\n//! run {call} => stuck X4 B1\n"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck_in.contains_key("held"));
    let error = check_source(&source).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), ("held", "L3"));
}

fn check_source(source: &str) -> Result<(), check::Error> {
    let typed = surface::elaborate_with_files(FILE, &mut |path| {
        if path == FILE {
            Ok(source.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        }
    })
    .unwrap()
    .resolve()
    .unwrap();
    check::check(&typed).map(|_| ())
}

#[test]
fn constructing_a_window_directly_still_requires_the_bounds_of_get() {
    for (begin, end) in [(1, 0), (0, 2)] {
        let source = format!(
            r#"{SOURCE}
control forged(values: &[string]) ■ found {{word: string}} │ outside
│ view: traversal.window<string> := traversal.window {{values, {begin}, {end}}}
│ Δ traversal.get(view, 0): found {{value}} │ finished → ■ outside
│ ■ found {{clone(value)}}
╵
"#
        );
        let report = script::check_surface_entry(
            FILE,
            &format!("{source}\n//! run forged([\"x\"]) => stuck X7 E-Call\n"),
        );
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert!(report.stuck_in.contains_key("forged"));
        let error = check_source(&source).unwrap_err();
        assert_eq!((error.control.as_str(), error.clause), ("forged", "P3"));
    }
}
