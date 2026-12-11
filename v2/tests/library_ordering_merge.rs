//! Observable ordering and ownership at a private adjacent merge.
use std::fmt::Write;
use villanelle_v2::{check, codegen, differential, host, oracle, script, surface, typed};

const ENTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/library/ordering.rails");
const LIBRARY: &str = include_str!("../library/ordering.rails");
const CALLER: &str = r#"
struct row {rank: u8, id: string}
struct by_rank {descending: bool}
implement comparator for by_rank
│ type item := row
│ control compare(rule: &by_rank, a: &row, b: &row) ■ before │ equal │ after
│ │ ? a.rank = b.rank → ■ equal
│ │ ? rule.descending →
│ │ ┆ ? a.rank > b.rank → ■ before
│ │ ┆ ■ after
│ │ ? a.rank < b.rank → ■ before
│ │ ■ after
│ ╵
╵

control arrange(source: [row], space: [row], first: usize, middle: usize, end: usize, down: bool)
    ⊢ first ≤ middle ∧ middle ≤ end ∧ end ≤ len(source) ∧ len(space) = 0
    ■ merged {values: [row], space: [row]}
│ ~values := source
│ ~scratch := space
│ rule := by_rank {down}
│ Δ merge_adjacent(~values, ~scratch, first, middle, end, rule): merged
│ ■ merged {values, scratch}
╵
"#;

fn source() -> String {
    format!("{LIBRARY}\n{CALLER}")
}

fn core(source: &str) -> String {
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

fn print_rows(rows: &[(u8, usize)]) -> String {
    let entries: Vec<_> = rows
        .iter()
        .map(|(key, id)| format!(r#"row {{{key}, "id{id}"}}"#))
        .collect();
    format!("[{}]", entries.join(", "))
}

fn case(left: &[u8], right: &[u8], descending: bool) -> (String, String) {
    // Leave distinguishable sentinels outside the merge, even when either side is empty.
    let mut keys = vec![99];
    keys.extend(left);
    keys.extend(right);
    keys.push(90);
    let mut rows: Vec<_> = keys.into_iter().zip(0..).collect();
    let end = rows.len() - 1;
    let input = print_rows(&rows);
    if descending {
        rows[1..end].sort_by(|(a, _), (b, _)| b.cmp(a));
    } else {
        rows[1..end].sort_by_key(|(key, _)| *key);
    }
    (
        format!(
            "arrange({input}, [], 1, {}, {end}, {descending})",
            1 + left.len()
        ),
        format!("done merged {{{}, []}}", print_rows(&rows)),
    )
}

fn small_runs() -> Vec<Vec<u8>> {
    let mut runs = Vec::new();
    for len in 0..=3 {
        for zeros in 0..=len {
            for ones in 0..=len - zeros {
                let mut run = vec![0; zeros];
                run.resize(zeros + ones, 1);
                run.resize(len, 2);
                runs.push(run);
            }
        }
    }
    runs
}

#[test]
fn the_merge_keeps_stable_original_ids_and_untouched_neighbors() {
    let mut program = format!("{}\n//! check\n", source());
    let mut cases = 0;
    for descending in [false, true] {
        let mut runs = small_runs();
        if descending {
            for run in &mut runs {
                run.reverse();
            }
        }
        for left in &runs {
            for right in &runs {
                let (args, end) = case(left, right, descending);
                writeln!(program, "//! run {args} => {end}").unwrap();
                cases += 1;
            }
        }
    }
    let report = script::check_surface_entry(ENTRY, &program);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (800, 800));
    assert_eq!(cases, report.runs);
}

#[test]
fn compiled_merges_move_original_ids_in_both_directions() {
    let mut program = core(&source());
    let mut expected = Vec::new();
    for (left, right) in [
        (vec![1, 3], vec![0, 1, 2, 3]),
        (vec![1, 1, 2, 4], vec![1, 3]),
        (vec![1, 3], vec![1, 2]),
        (vec![], vec![0]),
        (vec![0], vec![]),
    ] {
        for descending in [false, true] {
            let (mut a, mut b) = (left.clone(), right.clone());
            if descending {
                a.reverse();
                b.reverse();
            }
            let (args, end) = case(&a, &b, descending);
            writeln!(program, "\n//! run {args} => {end}").unwrap();
            expected.push(end);
        }
    }
    let (typed, runs) = script::native_runs(&program).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for width in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, width, opt).unwrap();
            assert_eq!(results.len(), expected.len());
            for ((end, trace), wanted) in results.iter().zip(&expected) {
                assert_eq!(&end.to_string(), wanted, "usize {width} -O{opt}");
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn invalid_ranges_and_nonempty_workspace_are_stuck_and_rejected() {
    let unguarded = source().replace(
        "    ⊢ first ≤ middle ∧ middle ≤ end ∧ end ≤ len(source) ∧ len(space) = 0\n",
        "",
    );
    let error = check::check(&villanelle_v2::load(&core(&unguarded)).unwrap()).unwrap_err();
    assert_eq!(error.clause, "P3", "{error}");
    for input in [
        "arrange([], [], 1, 0, 0, false)",
        "arrange([], [], 0, 1, 0, false)",
        "arrange([], [], 0, 0, 1, false)",
        r#"arrange([], [row {0, "live"}], 0, 0, 0, false)"#,
    ] {
        let report = script::check_surface_entry(
            ENTRY,
            &format!("{unguarded}\n//! run {input} => stuck X7 E-Call\n"),
        );
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert!(!report.stuck.is_empty());
    }
}

#[test]
fn the_shorter_run_sets_comparison_order_and_the_side_of_a_tie() {
    // The host chooses each outcome and the trace checks the identity of both
    // arguments. Equal ranks on opposite sides still have different IDs.
    let caller = CALLER.replace(
        "struct row {rank: u8, id: string}",
        "extern control decide(left: &string, right: &string) ■ before │ equal │ after\nstruct row {rank: u8, id: string}",
    );
    let begin = caller.find("│ │ ? a.rank").unwrap();
    let end = caller[begin..].find("│ ╵").unwrap() + begin;
    let caller = format!(
        "{}│ │ forward decide(a.id, b.id)\n{}",
        &caller[..begin],
        &caller[end..]
    );
    let source = format!("{LIBRARY}\n{caller}");
    let typed = villanelle_v2::load(&core(&source)).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for (left, right, steps) in [
        (
            &[1, 3][..],
            &[0, 1, 2, 4][..],
            &[
                (1, 3, "after"),
                (1, 4, "equal"),
                (2, 4, "after"),
                (2, 5, "after"),
                (2, 6, "before"),
            ][..],
        ),
        (
            &[0, 1, 2, 4][..],
            &[1, 3][..],
            &[
                (4, 6, "after"),
                (3, 6, "before"),
                (3, 5, "after"),
                (2, 5, "equal"),
            ][..],
        ),
    ] {
        let answers = steps
            .iter()
            .map(|(_, _, tag)| format!("decide -> {tag}"))
            .collect::<Vec<_>>()
            .join("; ");
        let (args, end) = case(left, right, false);
        let program = format!(
            "{}\n//! run {args} with [{answers}] => {end}\n",
            core(&source)
        );
        let (_, runs) = script::native_runs(&program).unwrap();
        let spec = &runs[0];
        let expected: Vec<_> = steps
            .iter()
            .map(|(a, b, _)| {
                vec![
                    oracle::Value::String(format!("id{a}")),
                    oracle::Value::String(format!("id{b}")),
                ]
            })
            .collect();
        for width in [32, 64] {
            let mut observed = Comparisons {
                script: host::Script {
                    answers: spec.answers.clone().into(),
                },
                pairs: Vec::new(),
            };
            let result = differential::compare(
                &typed,
                &spec.entry,
                spec.arguments.clone(),
                &mut observed,
                &spec.config(width),
            );
            assert_eq!(result.verdict, differential::Verdict::Same);
            assert_eq!(result.oracle.end.to_string(), end);
            assert_eq!(observed.pairs, expected);
            assert!(observed.script.answers.is_empty());
        }
    }
}

struct Comparisons {
    script: host::Script,
    pairs: Vec<Vec<oracle::Value>>,
}

impl host::Host for Comparisons {
    fn call(
        &mut self,
        control: &typed::Control,
        arguments: &[oracle::Value],
        config: &oracle::Config,
    ) -> Result<host::Answer, String> {
        assert_eq!(control.name, "decide");
        self.pairs.push(arguments.to_vec());
        self.script.call(control, arguments, config)
    }
}
