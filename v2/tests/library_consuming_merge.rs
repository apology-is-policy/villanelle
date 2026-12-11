//! The public merge consumes two sorted inputs and returns every original owner.
use std::fmt::Write;
use villanelle_v2::{check, codegen, load_surface_file, script, surface};

const SOURCE: &str = include_str!("library_support/consuming_merge.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/consuming_merge.rails"
);

fn rows(items: &[(u8, String)]) -> String {
    let fields = items
        .iter()
        .map(|(rank, id)| format!("row {{{rank}, {id:?}}}"))
        .collect::<Vec<_>>();
    format!("[{}]", fields.join(", "))
}

#[test]
fn the_two_input_merge_preserves_all_owners_and_left_first_ties() {
    let inputs: &[&[u8]] = &[
        &[],
        &[0],
        &[1],
        &[2, 2],
        &[0, 0, 2],
        &[0, 1, 2],
        &[1, 1, 2, 2],
    ];
    let mut cases = String::new();
    let mut native = String::new();
    let mut expected = Vec::new();
    for down in [false, true] {
        for (i, left) in inputs.iter().enumerate() {
            for (j, right) in inputs.iter().enumerate() {
                let identify = |ranks: &[u8], side: &str| {
                    let mut ranks = ranks.to_vec();
                    if down {
                        ranks.reverse();
                    }
                    ranks
                        .into_iter()
                        .enumerate()
                        .map(|(n, rank)| (rank, format!("{side}{n}")))
                        .collect::<Vec<_>>()
                };
                let left = identify(left, "left");
                let right = identify(right, "right");
                let args = format!("combine({}, {}, {down})", rows(&left), rows(&right));
                let mut all = left;
                all.extend(right);
                all.sort_by(|(a, _), (b, _)| if down { b.cmp(a) } else { a.cmp(b) });
                let want = format!("done merged {{{}}}", rows(&all));
                writeln!(cases, "//! run {args} => {want}").unwrap();
                // Include empty inputs, equal sizes and both shorter-run choices.
                if (i + j) % 3 == 0 {
                    writeln!(native, "//! run {args} => {want}").unwrap();
                    expected.push(want);
                }
            }
        }
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (98, 98));
    let imported = load_surface_file(FILE).unwrap();
    check::check(&imported).unwrap().revalidate().unwrap();
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (reference, specs) = script::native_runs(&format!("{core}\n{native}")).unwrap();
    for (program, specialized) in [(&imported, true), (&reference, false)] {
        assert_eq!(
            (0..program.controls.len()).any(|i| program.guarded_merge_comparator(i).is_some()),
            specialized
        );
        for bits in [32, 64] {
            for level in [0, 2] {
                let results = codegen::run_native_batch(program, &specs, bits, level).unwrap();
                assert_eq!(results.len(), expected.len());
                for ((end, trace), want) in results.iter().zip(&expected) {
                    assert_eq!(&end.to_string(), want, "usize {bits} -O{level}");
                    assert!(trace.is_empty());
                }
            }
        }
    }
}

#[test]
fn each_ticket_is_discharged_in_merge_order_and_neither_input_can_be_moved_twice() {
    let args = "discharge([parcel {1, ticket#1}, parcel {2, ticket#2}, parcel {2, ticket#3}], [parcel {1, ticket#4}, parcel {2, ticket#5}])";
    let replies = ["close -> closed"; 5].join("; ");
    let expected: Vec<_> = [1, 4, 2, 3, 5]
        .iter()
        .map(|id| format!("close(ticket#{id}) -> closed {{}}"))
        .collect();
    let directive = format!(
        "//! run {args} with [{replies}] => done closed trace [{}]",
        expected.join("; ")
    );
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n{directive}\n"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, runs) = script::native_runs(&format!("{core}\n{directive}\n")).unwrap();
    let program = load_surface_file(FILE).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&program, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), 1);
            let (end, trace) = &results[0];
            assert_eq!(end.to_string(), "done closed {}");
            assert_eq!(
                trace.iter().map(ToString::to_string).collect::<Vec<_>>(),
                expected
            );
        }
    }
    for inputs in ["▾left, ▾left", "▾right, ▾right"] {
        let wrong = SOURCE.replace("▾left, ▾right", inputs);
        let source = format!("{wrong}\n//! run {args} => stuck X2 E-Var\n");
        let report = script::check_surface_entry(FILE, &source);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert!(report.stuck_in.contains_key("discharge"));
        let elaborated = surface::elaborate_with_files(FILE, &mut |path| {
            if path == FILE {
                Ok(wrong.clone())
            } else {
                std::fs::read_to_string(path).map_err(|e| e.to_string())
            }
        })
        .unwrap();
        let err = check::check(&elaborated.resolve().unwrap()).unwrap_err();
        assert_eq!((err.control.as_str(), err.clause), ("discharge", "O2"));
    }
}
