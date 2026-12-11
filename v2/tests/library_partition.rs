//! An early stop returns the current owner and every owner still waiting to be classified.
use std::fmt::Write;
use villanelle_v2::{check, codegen, load_surface_file_with_templates, script, surface};

const SOURCE: &str = include_str!("library_support/partition.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/partition.rails"
);

fn rows(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

#[test]
fn classification_preserves_order_identity_and_the_unvisited_suffix() {
    let inputs: &[&[u8]] = &[
        &[],
        &[0],
        &[2, 1, 2, 0, 3],
        &[3, 0, 2, 0],
        &[1, 1, 1],
        &[2, 1, 0, 3, 1, 0, 2],
    ];
    let mut cases = String::new();
    let mut expected = Vec::new();
    for ranks in inputs {
        let items: Vec<_> = ranks
            .iter()
            .enumerate()
            .map(|(i, rank)| format!("row {{{rank}, ticket#{}}}", 100 + i))
            .collect();
        for pivot in [0, 2, 4] {
            for stop in [0, 1, 3, 9] {
                let mut left = Vec::new();
                let mut right = Vec::new();
                let mut stopped = None;
                for (i, &rank) in ranks.iter().enumerate() {
                    if rank == stop {
                        stopped = Some(i);
                        break;
                    }
                    if rank < pivot {
                        left.push(items[i].clone());
                    } else {
                        right.push(items[i].clone());
                    }
                }
                let sides = format!("{}, {}", rows(&left), rows(&right));
                let end = match stopped {
                    None => format!("done split {{{sides}}}"),
                    Some(i) => format!(
                        r#"done stopped {{{sides}, {}, {}, "halt"}}"#,
                        items[i],
                        rows(&items[i + 1..])
                    ),
                };
                writeln!(
                    cases,
                    "//! run split({}, {pivot}, {stop}) => {end}",
                    rows(&items)
                )
                .unwrap();
                expected.push(end);
            }
        }
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (72, 72));
    let (typed, template) = load_surface_file_with_templates(FILE).unwrap();
    for program in [&typed, &template.unwrap()] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, runs) = script::native_runs(&format!("{core}\n{cases}")).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(actual.len(), expected.len());
            for ((end, trace), want) in actual.iter().zip(&expected) {
                assert_eq!(&end.to_string(), want);
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn a_caller_cannot_hand_the_same_resource_vector_to_partition_twice() {
    let wrong = SOURCE.replace(
        "│ forward partition.partition(▾rows, rule)",
        "│ moved := ▾rows\n│ forward partition.partition(▾rows, rule)",
    );
    assert_ne!(wrong, SOURCE);
    let case = "//! run split([row {2, ticket#1}], 1, 2) => stuck X2 E-Var";
    let report = script::check_surface_entry(FILE, &format!("{wrong}\n{case}\n"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck_in.contains_key("split"));
    let typed = surface::elaborate_with_files(FILE, &mut |path| {
        if path == FILE {
            Ok(wrong.clone())
        } else {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        }
    })
    .unwrap()
    .resolve()
    .unwrap();
    let error = check::check(&typed).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), ("split", "O2"));
}
