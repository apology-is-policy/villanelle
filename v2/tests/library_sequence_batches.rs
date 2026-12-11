//! The collection library moves both halves of a split and the elements of a join.
use std::fmt::Write;
use villanelle_v2::{certificate, check, codegen, script, surface};

const ENTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/batch_consumer.rails");
const LIBRARY: &str = include_str!("../library/sequence_batches.rails");
const CONSUMER: &str = "import \"../library/sequence_batches.rails\" as batches

control cut(items: [string], at: usize) ■ auto
│ forward batches.split_at(items, at)
╵

control stitch(left: [string], right: [string]) ■ auto
│ forward batches.join(left, right)
╵

extern resource ticket
extern control close(token: ticket) ■ closed uses io

control reorder(items: [ticket], at: usize) ■ closed
│ Δ batches.split_at(▾items, at)
│ ├ split {first, last} → from_split
│ └ out_of_bounds {original} → from_miss
╞═ from_split
│ ┆ Δ batches.join(▾last, ▾first): joined {all}
│ ┆ ∀ token ∈ ▾all
│ ┆ ║ close(▾token)
│ ┆ ■ closed
╞═ from_miss
│ ┆ ∀ token ∈ ▾original
│ ┆ ║ close(▾token)
│ ┆ ■ closed
╵
";

fn consumer_core(source: &str) -> String {
    surface::elaborate_with_files(ENTRY, &mut |path| {
        if path == ENTRY {
            Ok(source.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
    .unwrap()
    .closed_program()
    .unwrap()
    .print()
}

#[test]
fn split_and_join_move_owned_elements_and_keep_the_original_on_a_miss() {
    let (_, templates) = villanelle_v2::load_surface_with_templates(LIBRARY).unwrap();
    let checked = check::check(&templates.expect("split_at and join are generic")).unwrap();
    assert_eq!(
        certificate::validate(&checked.certificate_text().unwrap()).unwrap(),
        24
    );
    let mut cases = Vec::new();
    for size in 0..=4 {
        let input: Vec<_> = (0..size).map(|i| format!("row{i}")).collect();
        for at in 0..=size + 1 {
            let expected = if at <= size {
                format!("done split {{{:?}, {:?}}}", &input[..at], &input[at..])
            } else {
                format!("done out_of_bounds {{{input:?}}}")
            };
            cases.push((format!("cut({input:?}, {at})"), expected));
        }
    }
    for (left, right) in [
        (vec![], vec![]),
        (vec!["a"], vec![]),
        (vec![], vec!["z"]),
        (vec!["b", "a"], vec!["c", "a"]),
    ] {
        let expected = [left.as_slice(), right.as_slice()].concat();
        cases.push((
            format!("stitch({left:?}, {right:?})"),
            format!("done joined {{{expected:?}}}"),
        ));
    }
    let mut runs = String::new();
    for (args, end) in &cases {
        writeln!(runs, "//! run {args} => {end}").unwrap();
    }
    let report = script::check_surface_entry(ENTRY, &format!("{CONSUMER}\n//! check\n{runs}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (24, 24));

    let mut core = consumer_core(CONSUMER);
    core.push_str(&format!("\n{runs}"));
    let (typed, specs) = script::native_runs(&core).unwrap();
    for bits in [32, 64] {
        for level in [0, 2] {
            let results = codegen::run_native_batch(&typed, &specs, bits, level).unwrap();
            assert_eq!(results.len(), cases.len());
            for ((end, trace), (_, expected)) in results.iter().zip(&cases) {
                assert_eq!(&end.to_string(), expected, "usize {bits} -O{level}");
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn tickets_pass_to_their_new_owner_exactly_once() {
    let replies = "close -> closed; close -> closed; close -> closed";
    let args = "[ticket#1, ticket#2, ticket#3]";
    let mut source = format!("{CONSUMER}\n//! check\n");
    let mut directives = String::new();
    let mut expected = Vec::new();
    for (at, order) in [
        (0, [1, 2, 3]),
        (1, [2, 3, 1]),
        (2, [3, 1, 2]),
        (3, [1, 2, 3]),
        (4, [1, 2, 3]),
    ] {
        let trace: Vec<_> = order
            .iter()
            .map(|id| format!("close(ticket#{id}) -> closed {{}}"))
            .collect();
        writeln!(
            directives,
            "//! run reorder({args}, {at}) with [{replies}] => done closed trace [{}]",
            trace.join("; ")
        )
        .unwrap();
        expected.push(trace);
    }
    source.push_str(&directives);
    let report = script::check_surface_entry(ENTRY, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (5, 5));
    let core = consumer_core(CONSUMER);
    let (typed, specs) = script::native_runs(&format!("{core}\n{directives}")).unwrap();
    for bits in [32, 64] {
        for level in [0, 2] {
            let results = codegen::run_native_batch(&typed, &specs, bits, level).unwrap();
            assert_eq!(results.len(), expected.len());
            for ((end, trace), want) in results.iter().zip(&expected) {
                assert_eq!(end.to_string(), "done closed {}");
                assert_eq!(
                    trace.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    *want
                );
            }
        }
    }
    let wrong = CONSUMER.replace("batches.join(▾last, ▾first)", "batches.join(▾last, ▾last)");
    let report = script::check_surface_entry(
        ENTRY,
        &format!("{wrong}\n//! run reorder({args}, 1) => stuck X2 E-Var\n"),
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    let tree = consumer_core(&wrong);
    let error = check::check(&villanelle_v2::load(&tree).unwrap()).unwrap_err();
    assert_eq!(error.clause, "O2");
}
