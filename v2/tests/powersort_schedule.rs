//! The sorting driver feeds the streaming scheduler Powersort's boundary powers.
//! The ordering driver knows only the next prepared run, its input endpoints,
//! and a stack of pending boundaries. Only this test client stores its output.

use std::fmt::Write;
use villanelle_v2::{certificate, check, codegen, differential, host, script, surface};

const ORDERING: &str = include_str!("../library/ordering.rails");
const SCHEDULE: &str = include_str!("../library/powersort_schedule.rails");
const DRIVER: &str = r#"
control collapse(stack: &~[schedule.pending_run], events: &~[usize], first: usize, end: usize, power: usize)
    ⊢ first < end
    ■ held │ finished │ invalid
│ ↻ poll(low: usize := first)
│ ║ ⊢ low < end
│ ║ Δ schedule.schedule_step(~stack, low, end, power)
│ ║ ├ merge {left, middle, right} →
│ ║ │ ┆ events.push(left)
│ ║ │ ┆ events.push(middle)
│ ║ │ ┆ events.push(right)
│ ║ │ ┆ ↑ poll(left)
│ ║ ├ held → ■ held
│ ║ ├ finished → ■ finished
│ ║ └ invalid → ■ invalid
╵

control drive(ends: &[usize], total: usize) ■ plan {events: [usize], peak: usize} │ invalid
│ ~stack: [schedule.pending_run] := []
│ ~events: [usize] := []
│ ~peak: usize := 0
│ ? len(ends) = 0 →
│ ┆ ? total ≠ 0 → ■ invalid
│ ┆ ■ plan {events, peak}
│ bound: usize := ends[0]
│ ? bound = 0 ∨ bound > total → ■ invalid
│ ↻ scan(i: usize := 1, start: usize := 0, end: usize := bound)
│ ║ ⊢ i ≤ len(ends) ∧ start < end ∧ end ≤ total
│ ║ ? i = len(ends) →
│ ║ ┆ ? end ≠ total → ■ invalid
│ ║ ┆ Δ collapse(~stack, ~events, start, end, 0)
│ ║ ┆ ├ finished → ■ plan {events, peak}
│ ║ ┆ ├ held → ■ invalid
│ ║ ┆ └ invalid → ■ invalid
│ ║ next_end: usize := ends[i]
│ ║ ? next_end ≤ end ∨ next_end > total → ■ invalid
│ ║ Δ boundary_power(start, end, next_end, total): found {power}
│ ║ Δ collapse(~stack, ~events, start, end, power)
│ ║ ├ held →
│ ║ │ ┆ ? len(stack) > peak → peak ← len(stack)
│ ║ │ ┆ ↑ scan(i + 1, end, next_end)
│ ║ ├ finished → ■ invalid
│ ║ └ invalid → ■ invalid
╵
"#;

fn core(schedule: &str, extra: &str) -> String {
    let source = format!("import \"schedule.rails\" as schedule\n{ORDERING}\n{DRIVER}\n{extra}");
    surface::elaborate_with_files("driver.rails", &mut |path| match path {
        "driver.rails" => Ok(source.clone()),
        "schedule.rails" => Ok(schedule.to_owned()),
        _ => Err(format!("unknown module {path}")),
    })
    .unwrap()
    .closed_program()
    .unwrap()
    .print()
}

// Definition 3 of Munro and Wild: the first differing fractional digit of the
// two original run midpoints. The products fit u128 even at the 64-bit limit.
fn power(left: u64, middle: u64, right: u64, total: u64) -> u32 {
    let fraction = |a: u64, b: u64| {
        let doubled = u128::from(a) + u128::from(b);
        u64::try_from((doubled << 63) / u128::from(total)).unwrap()
    };
    (fraction(left, middle) ^ fraction(middle, right)).leading_zeros() + 1
}

// The root of an internal subtree is its unique minimum-power boundary.
// Recursing left, then right, visits its merges in postorder. A pending
// left sibling occupies one slot while the right subtree is being visited.
fn cartesian(ends: &[u64], powers: &[u32], events: &mut Vec<u64>) -> usize {
    if powers.is_empty() {
        return 0;
    }
    let minimum = powers.iter().min().unwrap();
    let mut roots = powers
        .iter()
        .enumerate()
        .filter(|(_, depth)| *depth == minimum);
    let at = roots.next().unwrap().0;
    assert!(roots.next().is_none(), "equal root powers in {powers:?}");
    let left = cartesian(&ends[..=at + 1], &powers[..at], events);
    let right = cartesian(&ends[at + 1..], &powers[at + 1..], events);
    events.extend([ends[0], ends[at + 1], *ends.last().unwrap()]);
    left.max(1 + right)
}

fn expected(ends: &[u64]) -> (String, usize) {
    let total = ends.last().copied().unwrap_or(0);
    let boundaries: Vec<_> = std::iter::once(0).chain(ends.iter().copied()).collect();
    let powers: Vec<_> = boundaries
        .windows(3)
        .map(|p| power(p[0], p[1], p[2], total))
        .collect();
    let mut events = Vec::new();
    let peak = cartesian(&boundaries, &powers, &mut events);
    assert_eq!(events.len(), ends.len().saturating_sub(1) * 3);
    (format!("done plan {{{events:?}, {peak}}}"), peak)
}

fn small_partitions() -> Vec<Vec<u64>> {
    let mut cases = vec![vec![]];
    for total in 1..=9 {
        for cut_mask in 0..1_u32 << (total - 1) {
            let ends = (1..total)
                .filter(|&i| cut_mask & (1 << (i - 1)) != 0)
                .chain([total])
                .collect();
            cases.push(ends);
        }
    }
    assert_eq!(cases.len(), 512);
    cases
}

fn extreme_cases(bits: u32) -> Vec<Vec<u64>> {
    let max = u64::MAX >> (64 - bits);
    // One boundary for each power. The decreasing lengths fill the stack,
    // the reversed sequence collapses it early. The last two leaves are singletons.
    let mut lengths = vec![(1_u64 << (bits - 1)) - 1];
    lengths.extend((0..bits - 1).rev().map(|n| 1_u64 << n));
    lengths.push(1);
    let ends = |runs: &[u64]| {
        let mut acc = 0;
        runs.iter()
            .map(|&len| {
                acc += len;
                acc
            })
            .collect::<Vec<_>>()
    };
    let deep = ends(&lengths);
    lengths.reverse();
    let shallow = ends(&lengths);
    assert_eq!(deep.last(), Some(&max));
    assert_eq!(expected(&deep).1, bits as usize);
    assert_eq!(expected(&shallow).1, 1);
    vec![
        deep,
        shallow,
        vec![1, 2, max / 2, max - 3, max - 1, max],
        vec![max],
    ]
}

fn cases(
    core: &str,
    inputs: &[Vec<u64>],
) -> (
    villanelle_v2::typed::Program,
    Vec<codegen::NativeRunSpec>,
    Vec<String>,
) {
    let mut source = core.to_owned();
    let mut wants = Vec::new();
    for ends in inputs {
        let total = ends.last().copied().unwrap_or(0);
        let (want, peak) = expected(ends);
        assert!(peak <= (64 - total.leading_zeros()) as usize);
        writeln!(source, "//! run drive({ends:?}, {total}) => {want}").unwrap();
        wants.push(want);
    }
    let (typed, runs) = script::native_runs(&source).unwrap();
    assert_eq!(runs.len(), wants.len());
    (typed, runs, wants)
}

#[test]
fn the_stream_emits_the_cartesian_merges_for_all_small_partitions_and_word_limits() {
    let core = core(SCHEDULE, "");
    let checked = check::check(&villanelle_v2::load(&core).unwrap()).unwrap();
    let count = checked.certificates.len();
    assert!(count > 0);
    assert_eq!(
        certificate::validate(&checked.certificate_text().unwrap()).unwrap(),
        count
    );
    assert_eq!(surface::format(SCHEDULE).unwrap(), SCHEDULE);

    for bits in [32, 64] {
        let mut inputs = small_partitions();
        inputs.extend(extreme_cases(bits));
        let (typed, runs, wants) = cases(&core, &inputs);
        for ((run, want), input) in runs.iter().zip(wants).zip(&inputs) {
            let observed = differential::compare(
                &typed,
                &run.entry,
                run.arguments.clone(),
                &mut host::Script::default(),
                &run.config(bits),
            );
            assert_eq!(
                observed.verdict,
                differential::Verdict::Same,
                "usize {bits}: {input:?}"
            );
            assert_eq!(
                observed.oracle.end.to_string(),
                want,
                "usize {bits}: {input:?}"
            );
            assert!(observed.oracle.trace.is_empty());
        }
    }
}

#[test]
fn compiled_schedule_emits_the_same_triples_and_never_exceeds_a_words_stack() {
    let core = core(SCHEDULE, "");
    for bits in [32, 64] {
        let mut inputs = vec![
            vec![],
            vec![8],
            vec![2, 4, 6, 8],
            vec![32, 75, 110, 142, 175, 180],
        ];
        inputs.extend(extreme_cases(bits));
        let (typed, runs, wants) = cases(&core, &inputs);
        for level in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, level).unwrap();
            assert_eq!(results.len(), runs.len());
            for ((end, trace), want) in results.iter().zip(&wants) {
                assert_eq!(&end.to_string(), want, "usize {bits} -O{level}");
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn an_inverted_power_comparison_changes_the_merge_order() {
    // Draining still removes a record. Reverse only the incoming-boundary
    // decision so the mutant satisfies the stack-size and mode contracts.
    let mutant = SCHEDULE.replace("depth > power", "power = 0 ∨ depth < power");
    let core = core(&mutant, "");
    check::check(&villanelle_v2::load(&core).unwrap()).unwrap();
    let (want, _) = expected(&[2, 4, 6, 8]);
    let report = script::check(&format!(
        "{core}\n//! run drive([2, 4, 6, 8], 8) => {want}\n"
    ));
    assert_eq!(report.runs, 1);
    assert!(report.stuck.is_empty());
    assert_eq!(report.failures.len(), 1);
    assert!(report.failures[0].contains("run drive: expected"));
}

#[test]
fn a_call_without_a_nonempty_active_run_is_stuck_and_rejected() {
    let extra = "
control unchecked(first: usize, end: usize) ■ auto
│ ~stack: [schedule.pending_run] := []
│ forward schedule.schedule_step(~stack, first, end, 0)
╵";
    let core = core(SCHEDULE, extra);
    let report = script::check(&format!(
        "{core}\n//! run unchecked(2, 2) => stuck X7 E-Call\n"
    ));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck_in.contains_key("unchecked"));
    let error = check::check(&villanelle_v2::load(&core).unwrap()).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), ("unchecked", "P3"));
}

#[test]
fn the_stack_rejects_out_of_order_starts_equal_powers_and_depths_outside_the_word() {
    let extra = "
control try_step(empty: bool, old: usize, left: usize, first: usize, power: usize) ■ auto
│ ? first ≥ 8 → ■ invalid
│ ~stack: [schedule.pending_run] := []
│ ? empty = false → stack.push(schedule.pending_run {left, old})
│ forward schedule.schedule_step(~stack, first, 8, power)
╵";
    let core = core(SCHEDULE, extra);
    check::check(&villanelle_v2::load(&core).unwrap()).unwrap();
    let report = script::check(&format!(
        "{core}
        //! run try_step(true, 0, 0, 1, 1) => done invalid {{}}
        //! run try_step(false, 2, 4, 3, 1) => done invalid {{}}
        //! run try_step(false, 2, 0, 3, 2) => done invalid {{}}
        //! run try_step(true, 0, 0, 0, 33) usize 32 => done invalid {{}}
        //! run try_step(true, 0, 0, 0, 65) usize 64 => done invalid {{}}
        //! run try_step(true, 0, 0, 0, 33) usize 64 => done held {{}}
        //! run try_step(true, 0, 0, 0, 32) usize 32 => done held {{}}
        //! run drive([0], 5) => done invalid {{}}
        //! run drive([1, 1], 2) => done invalid {{}}
        //! run drive([3], 2) => done invalid {{}}
        //! run drive([2], 3) => done invalid {{}}
    "
    ));
    assert_eq!((report.runs, report.compared), (11, 11));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}
