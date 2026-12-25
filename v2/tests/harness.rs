//! Differential fuzzing, construct coverage and mutation tests for slice 1.

use std::collections::BTreeSet;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::fuzz;
use villanelle_v2::generate::{CONSTRUCTS, Coverage, free, sample_runs, template};
use villanelle_v2::host::{Arithmetic, Seeded};
use villanelle_v2::mutate::{Class, Kind, classify, mutate};
use villanelle_v2::oracle::{Config, End};
use villanelle_v2::rng::Rng;
use villanelle_v2::{resolve, text};

const RULES: [&str; 12] = [
    "E-Skip", "E-Bind", "E-Assign", "E-Oblige", "E-Test", "E-Decide", "E-Call", "E-Exit",
    "E-Extern", "E-Loop", "E-Again", "E-Leave",
];

const STUCK: [&str; 15] = [
    "X1 E-End",
    "X2 E-Var",
    "X2 E-Assign",
    "X3 E-Bind",
    "X6 E-Impossible",
    "X7 E-Arith",
    "X7 E-Fn",
    "X7 E-Oblige",
    "X7 E-Call",
    "X7 E-Extern",
    "X7 E-Exit",
    "X7 E-Loop",
    "X7 E-Again",
    "X9 E-Effect",
    "X10 E-Decide",
];

/// The generator of valid programs ([`villanelle_v2::generate::valid`]): what
/// it writes reads back, resolves, runs to an end on every tried entry under
/// both widths of `usize`, and gives the same observation under the erased
/// semantics. Over these seeds it reaches every construct of the slice and
/// every statement rule. What the checker says of the same programs is not
/// asserted here yet: `docs/v2/review.md` (RC12, RC16) has the count.
#[test]
fn generated_valid_programs_run_to_an_end_and_reach_every_construct() {
    let options = fuzz::Options::default();
    let report = fuzz::campaign_without_checker(1, 120, &options);
    let failures: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        report.coverage.missing().is_empty(),
        "constructs not reached: {:?}",
        report.coverage.missing()
    );
    for rule in RULES {
        assert!(report.rules.contains(rule), "no run applied [{rule}]");
    }
    assert!(report.runs >= 2_000, "runs = {}", report.runs);
}

/// The generator with the data of slice 2
/// ([`villanelle_v2::generate::valid_data`]): as for slice 1, what it writes
/// reads back, resolves, runs to an end and gives the same observation under
/// the erased semantics. An end is an outcome, a fault that leaves the entry
/// or `terminate n`, and each of the three occurs. It reaches every
/// construct of slice 1 and every construct of slice 2: data, operations on
/// data, resources, captured outcomes, faults and boundaries.
#[test]
fn generated_programs_with_data_run_to_an_end_and_reach_the_data_constructs() {
    let options = fuzz::Options {
        slice: 2,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign_without_checker(1, 240, &options);
    let failures: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        report.coverage.missing().is_empty(),
        "constructs not reached: {:?}",
        report.coverage.missing()
    );
    assert!(
        report.coverage.missing_data().is_empty(),
        "constructs of slice 2 not reached: {:?}",
        report.coverage.missing_data()
    );
    assert!(report.runs >= 4_000, "runs = {}", report.runs);
    assert!(report.faulted >= 100, "faulted = {}", report.faulted);
    assert!(
        report.terminated >= 20,
        "terminated = {}",
        report.terminated
    );
    assert_eq!(
        fuzz::program_in(7, 2).print(),
        fuzz::program_in(7, 2).print()
    );
    assert_ne!(fuzz::program_in(7, 2).print(), fuzz::program_of(7).print());
}

/// The seeds, of the first 30, whose programs the checker does not answer
/// in a time that a test can wait for (`docs/v2/review.md`, RC22).
const NO_ANSWER: [u64; 0] = [];

/// The checker accepts the programs with data that the generator calls
/// valid, the ones of [`NO_ANSWER`] apart. `vn2 fuzz --slice 2` tries more
/// seeds.
#[test]
fn the_checker_accepts_generated_programs_with_data() {
    let options = fuzz::Options {
        slice: 2,
        entries: 1,
        hosts: 1,
        seconds: 120,
        ..fuzz::Options::default()
    };
    let mut accepted = 0;
    let mut findings: Vec<String> = Vec::new();
    for seed in (1..=30).filter(|seed| !NO_ANSWER.contains(seed)) {
        let report = fuzz::campaign(seed, 1, &options);
        accepted += report.accepted;
        findings.extend(
            report.findings.iter().map(|finding| {
                format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail)
            }),
        );
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
    assert_eq!(accepted, 30 - NO_ANSWER.len() as u64);
}

/// The kinds of place that a host may lend from its arguments, by the last
/// step to them, as `fuzz::Report::host_places` counts them.
const HOST_PLACES: [&str; 6] = [
    "whole arguments",
    "fields",
    "fields of variants",
    "elements",
    "values of maps",
    "keys of maps",
];

/// The generator with the borrows of slice 3
/// ([`villanelle_v2::generate::valid_borrows`]): as for slices 1 and 2, what
/// it writes reads back, resolves, runs to an end and gives the same
/// observation under the erased semantics, with seeded hosts that write
/// behind arguments lent exclusively and lend places within the arguments.
/// It reaches every construct of slices 1 and 2 and every construct of the
/// borrows, and the hosts lend every kind of place. Seed 204 is in the range:
/// its loop payload was written in an order that moved a name before an
/// operand read it (`docs/v2/review.md`, RG8).
#[test]
fn generated_programs_with_borrows_run_to_an_end_and_reach_the_borrow_constructs() {
    let options = fuzz::Options {
        slice: 3,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign_without_checker(1, 300, &options);
    let failures: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        report.coverage.missing().is_empty(),
        "constructs not reached: {:?}",
        report.coverage.missing()
    );
    assert!(
        report.coverage.missing_data().is_empty(),
        "constructs of slice 2 not reached: {:?}",
        report.coverage.missing_data()
    );
    assert!(
        report.coverage.missing_borrows().is_empty(),
        "constructs of slice 3 not reached: {:?}",
        report.coverage.missing_borrows()
    );
    for kind in HOST_PLACES {
        assert!(
            report.host_places.get(kind).is_some_and(|count| *count > 0),
            "no host lent {kind}: {:?}",
            report.host_places
        );
    }
    assert!(report.runs >= 10_000, "runs = {}", report.runs);
    assert!(report.faulted >= 100, "faulted = {}", report.faulted);
    assert!(
        report.terminated >= 20,
        "terminated = {}",
        report.terminated
    );
    assert_eq!(
        fuzz::program_in(7, 3).print(),
        fuzz::program_in(7, 3).print()
    );
    assert_ne!(
        fuzz::program_in(7, 3).print(),
        fuzz::program_in(7, 2).print()
    );
}

/// The checker accepts the programs with borrows that the generator calls
/// valid: those of the first 30 seeds, and that of seed 157, which divides by
/// a name that borrows a constant. The checker takes a name bound once to a
/// constant expression as that constant ([I3]) and a borrow name as no
/// constant, and a generator that took the borrow name as the constant wrote
/// a product there that the checker cannot bound. Among them are controls
/// that give a borrow of a place behind a parameter, shared and exclusive
/// ([L4], `docs/v2/review.md`, RG10), and a decision on one (seed 1); a
/// generator that left the origins `∈ p` out of their signatures has
/// programs of these seeds refused by `resolve` ([W9]). `vn2 fuzz --slice 3`
/// tries more seeds.
#[test]
fn the_checker_accepts_generated_programs_with_borrows() {
    let options = fuzz::Options {
        slice: 3,
        entries: 1,
        hosts: 1,
        seconds: 120,
        ..fuzz::Options::default()
    };
    let seeds: Vec<u64> = (1..=30).chain([157]).collect();
    let mut accepted = 0;
    let mut coverage = Coverage::new();
    let mut findings: Vec<String> = Vec::new();
    for &seed in &seeds {
        let report = fuzz::campaign(seed, 1, &options);
        accepted += report.accepted;
        coverage.observe(&fuzz::program_in(seed, 3));
        findings.extend(
            report.findings.iter().map(|finding| {
                format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail)
            }),
        );
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
    assert_eq!(accepted, seeds.len() as u64);
    for construct in [
        "control-lends",
        "control-lends-exclusive",
        "control-payload-borrow-name",
    ] {
        assert!(
            !coverage.missing_borrows().contains(&construct),
            "the seeds hold no {construct}"
        );
    }
}

/// The rules of the tasks that the runs of generated programs with async
/// controls apply: an `await` of a defined async control, of an extern one,
/// and a `run` ([E-Await], [E-AwaitHost], [E-Run]), the turns between them
/// ([E-Turn]), a member spawned into a set and awaited ([E-Spawn],
/// [E-Next]), a task that is done by its last exit ([E-Done]), a set
/// cancelled ([E-Cancel]), the fault of a member that reaches its owner
/// ([E-MemberFault]), a task stopped where it waits ([E-Stop]), and a
/// `spawn`, `push` or `insert` past the capacity of a run that has one
/// ([E-Exhaust]): every rule of section 6.12 of the core.
const TASK_RULES: [&str; 11] = [
    "E-Await",
    "E-AwaitHost",
    "E-Run",
    "E-Turn",
    "E-Spawn",
    "E-Next",
    "E-Done",
    "E-Cancel",
    "E-MemberFault",
    "E-Stop",
    "E-Exhaust",
];

/// The generator with the tasks of slice 4
/// ([`villanelle_v2::generate::valid_tasks`]): as for slices 1 to 3, what it
/// writes reads back, resolves, runs to an end and gives the same
/// observation under the erased semantics, with seeded hosts that choose the
/// turns and the operation that completes, and that cancel the root of a run
/// in one run of four. One run more of each entry has a capacity of a length
/// or a count, from none to two, and some of those end `exhausted`, in both
/// semantics alike ([E-Exhaust]). It reaches every construct of slices 1 to 3 and every
/// construct of the tasks, and the runs apply the rules of [`TASK_RULES`].
/// Some runs end otherwise, or do something else, when the first ready task
/// takes every turn or the first waiting operation completes each time
/// ([`villanelle_v2::differential::depends_on_order`]): in them a replay
/// that loses the host's choices is seen.
/// The async controls and the task sets take a share of the statements, so
/// a construct of slice 3 is met later than with the generator of slice 3;
/// 400 seeds reach every construct.
#[test]
fn generated_programs_with_tasks_run_to_an_end_and_reach_the_task_constructs() {
    let options = fuzz::Options {
        slice: 4,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign_without_checker(1, 400, &options);
    let failures: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let mut missing = report.coverage.missing();
    missing.extend(report.coverage.missing_data());
    missing.extend(report.coverage.missing_borrows());
    missing.extend(report.coverage.missing_tasks());
    assert!(missing.is_empty(), "constructs not reached: {missing:?}");
    for rule in TASK_RULES {
        assert!(
            report.rules.contains(rule),
            "no run applied {rule}: {:?}",
            report.rules
        );
    }
    assert!(
        report.cancelled_roots >= 100,
        "cancelled roots = {}",
        report.cancelled_roots
    );
    // Runs whose observation depends on the ready task that the host chose
    // at a turn, or on the waiting operation it chose to complete: the
    // erased run follows the oracle's host in them, and the compiled run
    // too with `--native` (177 and 643 of them).
    assert!(
        report.turn_dependent >= 100,
        "runs that depend on the ready task = {}",
        report.turn_dependent
    );
    assert!(
        report.waiting_dependent >= 300,
        "runs that depend on the waiting operation = {}",
        report.waiting_dependent
    );
    // Of the 15,589 runs with a capacity, 1,251 end `exhausted`: by a
    // `spawn`, a `push` or an `insert`.
    assert!(report.exhausted >= 500, "exhausted = {}", report.exhausted);
    assert!(report.runs >= 10_000, "runs = {}", report.runs);
    assert!(report.faulted >= 100, "faulted = {}", report.faulted);
    assert_eq!(
        fuzz::program_in(7, 4).print(),
        fuzz::program_in(7, 4).print()
    );
    assert_ne!(
        fuzz::program_in(7, 4).print(),
        fuzz::program_in(7, 3).print()
    );
}

/// RG11: the generator assigned a task set that `empty` had consumed, `u ←
/// ▾w` with `w` another set of the same producer, where [W11] says that a
/// set is never assigned or moved. `resolve` refused the programs of seeds
/// 7174, 7252 and 7542 of slice 4, which the campaign of seeds 1 to 10,000
/// met on 1 December. The generator leaves sets out of the names it
/// assigns, and the three programs resolve. Since the captures of RG14
/// the programs of seeds 7174 and 7542 are other ones, which resolve with
/// or without the change; that of seed 7252 is as it was, and is refused
/// without it.
#[test]
fn the_generator_never_assigns_a_task_set_rg11() {
    for seed in [7174, 7252, 7542] {
        if let Err(error) = resolve::resolve(&fuzz::program_in(seed, 4)) {
            panic!("seed {seed}: {error}");
        }
    }
}

/// The checker accepts the programs with tasks that the generator calls
/// valid: those of the first 31 seeds and seven more. Among them are awaits
/// and runs of controls that say `faults`, awaits in the works of
/// boundaries, task sets and the faults of their members, sets that hold
/// the loans of their members, in a loop too, and members and callees that
/// give borrows of places behind their parameters (RG10; seed 53 runs one).
/// Each seed below holds a defect that a generator could have, and the
/// checker refuses the program of that seed where the generator has it:
///
/// - 34: an `await` with a resource that a fault does not release still
///   held, where [TK4] asks the body to end it first;
/// - 25: an extern async control with a payload that holds an obligation
///   ([TK4]);
/// - 14, 15, 25 and 26: a task set available at a boundary ([TK5]);
/// - 102: the count of a set of a body around a loop taken as known in the
///   loop ([I9], refused by [P6]);
/// - 1647: the count of a set that a loop spawned into taken after the loop
///   as it was before ([I9], refused by [O2]);
/// - 50: a set that does not hold what its members borrow, or whose loans
///   from a spawn in a loop are lost after the loop ([TK3], refused by
///   [L3]; runs are stuck by [B1]);
/// - 635: a spawn with a borrowed operand into a set of a body around a loop
///   anywhere in the loop, lending what ends with the iteration ([TK3],
///   refused by [L3]; its runs are stuck by [B1]; seed 427 held it until
///   the captures of RG14 changed its program);
/// - 4088: the payload of an exit that reads a borrow into a value that
///   holds an obligation, which [O5] has the body take apart just before
///   the exit (RG13, refused by [L3]).
///
/// Seed 1236 held RG9 until the controls that give borrows changed its
/// program; `a_loop_body_respects_a_borrow_bound_on_some_histories_rg9`
/// holds it now. `vn2 fuzz --slice 4` tries more seeds.
#[test]
fn the_checker_accepts_generated_programs_with_tasks() {
    let options = fuzz::Options {
        slice: 4,
        entries: 1,
        hosts: 1,
        seconds: 120,
        ..fuzz::Options::default()
    };
    let seeds: Vec<u64> = (1..=31).chain([34, 50, 53, 102, 635, 1647, 4088]).collect();
    let mut accepted = 0;
    let mut coverage = Coverage::new();
    let mut findings: Vec<String> = Vec::new();
    for &seed in &seeds {
        let report = fuzz::campaign(seed, 1, &options);
        accepted += report.accepted;
        coverage.observe(&fuzz::program_in(seed, 4));
        findings.extend(
            report.findings.iter().map(|finding| {
                format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail)
            }),
        );
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
    assert_eq!(accepted, seeds.len() as u64);
    for construct in [
        "stop-release",
        "await-faults",
        "await-in-work",
        "run-faults",
        "task-set",
        "next-excluded",
        "next-faults",
        "drain-loop",
        "spawn-lends",
        "spawn-lends-in-loop",
        "await-lends",
        "run-lends",
        "next-gives-borrow",
        "await-gives-borrow",
        "run-gives-borrow",
    ] {
        assert!(
            !coverage.missing_tasks().contains(&construct),
            "the seeds hold no {construct}"
        );
    }
}

/// The generator with the forms of phase 5 that the corpus uses
/// ([`villanelle_v2::generate::valid_breadth`], `vn2 fuzz --slice 5`): the
/// limits of an integer type, checked arithmetic, data equality and recursion,
/// on top of the programs of slice 4. What it writes reads back, resolves,
/// runs to an end and gives the same observation under the erased
/// semantics, and it reaches every construct of [`BREADTH_CONSTRUCTS`]: a
/// limit of each kind, each of the four checked operations and a comparison
/// of a string, a struct and a variant, a call to the enclosing control, a
/// boxed tree, a widening and a narrowing conversion, each of the six
/// wrapping and saturating operators, and of the floats their arithmetic, a
/// negation, a conversion from an integer and one between `f32` and `f64`,
/// a comparison, an expression of `f32`, `Δ total_order`, a decided
/// conversion of a float to an integer, a struct or variant field of
/// each float type, a conditional of each float type, a slice of a
/// vector of each float type, a view field borrowing each float type and a
/// boxed tree with leaves of each float type; a key that `entry_at` found in a
/// copy of a map removed from it (RG17); a conditional expression, and a
/// select of an integer type and of a float type (seeds 11 and 59); and of
/// the closures a parameter of a function type and one of a control type,
/// a call of the first and a decision on the second, a lambda with and
/// without captures, a function and a control given by name and a
/// parameter passed on. Seed 128 holds the first function given by name,
/// since seed 63 gained float fields, and seed 409 the first parameter
/// passed on, since seed 250 gained promises (16 December 2026), as seed
/// 49 had gained the views between text and bytes (15 December). Seeds
/// 127 and 129 insert f32 and f64
/// map values,
/// four additional witnesses lend floats, seed
/// 171 passes an f32 to a named function, seed 745 gives a control a float
/// function type and a lambda for it that captures a float, and seed 1879
/// gives a control the type of a chooser that takes and gives floats and
/// decides on it with float arguments. Seed 6251
/// slices a fresh vector of each float type and reads through both, and
/// seeds 642 and 375 read a view field of `&f32` and of `&f64` (seed 527
/// read the first until its program gained promises). Seed 72
/// declares a boxed tree with `f32` leaves. Seed 337 spawns an async
/// control with a float argument; seeds 4 and 59, within the first 63,
/// await a float and supervise a named boundary with one, and seeds 59
/// and 63 leave a loop with a float (seed 26 did until its program gained
/// promises). Seed 285 forwards a float in a recursive call (seed 375 did
/// until the same day),
/// and seed 158 captures the outcome of a control that gives an `f64`, as
/// seed 130 did until its program gained the views between text and bytes.
/// Of those views the first 63 programs hold a byte view, bytes read as
/// text and a step over the first scalar of such a text, and their runs
/// evaluate each ([E-Bytes], [E-AsText], [E-TextStep]). Their runs make,
/// give, abandon and take promises, and some come to rest and end
/// `deadlocked`, which is an end and no finding ([E-Promise], [E-Give],
/// [E-Abandon], [E-Take], [E-Rest]; oracle section 16.232).
///
/// [`BREADTH_CONSTRUCTS`]: villanelle_v2::generate::BREADTH_CONSTRUCTS
#[test]
fn generated_programs_with_the_forms_of_phase_five_run_to_an_end_and_reach_them() {
    let options = fuzz::Options {
        slice: 5,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign_without_checker(1, 63, &options);
    let failures: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let additional = [
        (171, "function-arg-f32"),
        (128, "function-operand"),
        // Seed 114 held it until its program gained cells on 15 December
        // 2026 (oracle section 16.223).
        (127, "float-map-insert-f32"),
        (129, "float-map-insert-f64"),
        (156, "borrow-f32-shared"),
        // Seed 12 held it until its program gained `await first` on 17
        // December 2026 (oracle section 16.239).
        (69, "borrow-f64-shared"),
        (821, "borrow-f32-exclusive"),
        (337, "borrow-f64-exclusive"),
        (745, "callable-float"),
        (745, "lambda-capture-float"),
        (1879, "chooser-float"),
        (6251, "slice-f32"),
        (6251, "slice-f64"),
        // Seed 527 held it until its program gained promises on 16
        // December 2026 (oracle section 16.232).
        (642, "view-field-f32"),
        (375, "view-field-f64"),
        (72, "boxed-float-leaf-f32"),
        (337, "spawn-float"),
        // Seed 375 held it until the same day.
        (285, "recursive-float"),
        // Seed 158 held it until its program gained cells the same day.
        (586, "capture-float"),
        // Seed 250 held it until the same day.
        (409, "pass-on-operand"),
        // A string read by an interpolation: a program of the first 63 held
        // one until the views between text and bytes were written.
        (83, "text-read-string"),
    ];
    let missing = report.coverage.missing_breadth();
    assert!(
        missing
            .iter()
            .all(|name| additional.iter().any(|(_, extra)| extra == name)),
        "constructs not reached: {missing:?}"
    );
    for (seed, name) in additional {
        let focused = fuzz::campaign_without_checker(seed, 1, &options);
        assert!(
            focused.findings.is_empty(),
            "seed {seed}: {:?}",
            focused.findings
        );
        assert!(focused.runs > 0, "seed {seed}");
        assert!(
            focused.coverage.counts.contains_key(name),
            "seed {seed}: no {name}"
        );
    }
    assert!(report.runs >= 5_000, "runs = {}", report.runs);
    assert_eq!(
        fuzz::program_in(7, 5).print(),
        fuzz::program_in(7, 5).print()
    );
    assert_ne!(
        fuzz::program_in(7, 5).print(),
        fuzz::program_in(7, 4).print()
    );
    assert!(
        report.rules.contains("E-Box"),
        "no generated run evaluated a box"
    );
    assert!(
        report.rules.contains("E-Slice"),
        "no generated run evaluated a slice"
    );
    assert!(
        report.rules.contains("E-Text"),
        "no generated run evaluated interpolation"
    );
    for (rule, form) in [
        ("E-Bytes", "a byte view"),
        ("E-AsText", "bytes read as text"),
        ("E-TextStep", "a step over a scalar"),
    ] {
        assert!(
            report.rules.contains(rule),
            "no generated run evaluated {form}"
        );
    }
    for name in ["byte-view", "as-text", "first-scalar"] {
        assert!(report.coverage.counts.contains_key(name), "no {name}");
    }
    for (rule, form) in [
        ("E-Cell", "a cell made or consumed"),
        ("E-Open", "an opening of a cell"),
        ("B6", "an opening that ends another"),
    ] {
        assert!(
            report.rules.contains(rule),
            "no generated run evaluated {form}"
        );
    }
    for name in ["cell-made", "cell-opened", "cell-contents"] {
        assert!(report.coverage.counts.contains_key(name), "no {name}");
    }
    for (rule, form) in [
        ("E-Promise", "a promise made"),
        ("E-Give", "a promise given"),
        ("E-Abandon", "a promise abandoned"),
        ("E-Take", "a take"),
        ("E-Rest", "a run at rest"),
    ] {
        assert!(
            report.rules.contains(rule),
            "no generated run evaluated {form}"
        );
    }
    assert!(report.deadlocked > 0, "no generated run came to rest");
    for name in [
        "promise-made",
        "promise-given",
        "promise-abandoned",
        "promise-taken",
    ] {
        assert!(report.coverage.counts.contains_key(name), "no {name}");
    }
    for name in [
        "text-join-empty",
        "text-join-one",
        "text-join-many",
        "text-part-string",
        "text-part-usize",
        "text-part-signed",
        "text-part-unsigned",
        "text-read-integer",
    ] {
        assert!(report.coverage.counts.contains_key(name), "no {name}");
    }
}

/// The syntax walk sees the expression on either path. Only taking its
/// branch executes [E-Text], and a Boolean is not a decimal or a string.
#[test]
fn interpolation_coverage_distinguishes_a_written_expression_from_its_execution() {
    let source = r#"
control render(active : bool, n : i64, word : string) ■ { shown {text : string, original : string} }
    ⊤ ▷ t : ? active
    t.true ▷ ■ shown {$text_join(word, ":", n), word}
    t.false ▷ ■ shown {"off", word}
"#;
    let tree = text::parse(source).unwrap();
    villanelle_v2::check::check(&resolve::resolve(&tree).unwrap()).unwrap();
    let mut coverage = Coverage::new();
    coverage.observe(&tree);
    assert_eq!(coverage.counts.get("text-join"), Some(&1));
    assert_eq!(coverage.counts.get("text-part-read"), Some(&2));
    for (run, reached) in [
        (
            r#"//! run render(false, -7, "č") => done shown {"off", "č"}"#,
            false,
        ),
        (
            r#"//! run render(true, -7, "č") => done shown {"č:-7", "č"}"#,
            true,
        ),
    ] {
        let report = villanelle_v2::script::check(&format!("{source}{run}"));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (1, 1));
        assert_eq!(report.rules.contains_key("E-Text"), reached);
    }
    let invalid = source.replace("word, \":\", n", "word, active, n");
    let tree = text::parse(&invalid).unwrap();
    let error = resolve::resolve(&tree).unwrap_err();
    assert!(error.to_string().contains("found bool"), "{error}");
}

/// Seed 14 joins two literals and the limit `i16.min` into a message;
/// replacing just the generated limit with a Boolean does not type. (Seed 23
/// held such a join until its structs could have float fields.) The paper
/// spelling of a join denotes the same expression.
#[test]
fn a_generated_interpolation_has_the_rails_spelling_and_refuses_a_boolean_part() {
    const GENERATED: &str = r#"$text_join("key", "→", i16.min)"#;
    const JOIN: &str = r#"$text_join("é", i16.max, p1, v1, " {x} ")"#;
    let generated = fuzz::program_in(14, 5).print();
    assert_eq!(generated.matches(GENERATED).count(), 1);
    let valid = fuzz::campaign_without_checker(
        14,
        1,
        &fuzz::Options {
            slice: 5,
            ..Default::default()
        },
    );
    assert!(valid.findings.is_empty(), "{:?}", valid.findings);
    assert!(valid.rules.contains("E-Text"));
    let invalid = generated.replacen(GENERATED, &GENERATED.replace("i16.min", "true"), 1);
    let tree = text::parse(&invalid).unwrap();
    let error = resolve::resolve(&tree).unwrap_err();
    assert!(error.to_string().contains("found bool"), "{error}");

    let rails = r#"control show(p1: u8, v1: usize) ■ shown {text: string}
│ ■ shown {"é{i16.max}{p1}{v1} \{x\} "}
╵
//! run show(9, 8) => done shown {"é3276798 {x} "}
"#;
    let core = villanelle_v2::surface::elaborate(rails).unwrap().print();
    assert!(core.contains(JOIN), "{core}");
    let report = villanelle_v2::script::check_surface(rails);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
}

/// Reverse just the unequal range, which is taken through a borrow name;
/// the empty range is identical with its own reversal. The unmutated slice
/// yields the middle two elements, and the checker excludes the mutated
/// execution where the upper bound is below the lower ([P5]).
#[test]
fn swapping_unequal_slice_bounds_is_stuck_and_rejected_p5() {
    let source = r#"
control sample() ■ { got { values: [u8], empty: usize } }
    ⊤ ▷ ~v: [u8] := [11, 22, 33, 44]
    ⊤ ▷ parent: &~[u8] := &~v
    ⊤ ▷ s: &[u8] := &parent[1..3]
    ⊤ ▷ e: &[u8] := &s[1..1]
    ⊤ ▷ ■ got {clone(s), len(e)}
//! run sample() => done got {[22, 33], 0}
"#;
    let original = villanelle_v2::script::check(source);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    assert_eq!((original.runs, original.compared), (1, 1));
    let tree = text::parse(source).expect("reads");
    villanelle_v2::check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");

    let swaps: Vec<_> = mutate(&tree)
        .into_iter()
        .filter(|m| m.kind == Kind::SwapSliceBounds)
        .collect();
    assert_eq!(swaps.len(), 1);
    let mutant = &swaps[0];
    assert!(mutant.program.print().contains("&parent[3..1]"));
    let runs = [("sample".to_string(), Vec::new())];
    let Class::Stuck(stuck) = classify(mutant, &runs, 1, &Config::default()) else {
        panic!("the reversed slice should be stuck");
    };
    assert_eq!((stuck.state, stuck.clause), (7, "E-Slice"));
    let typed = resolve::resolve(&mutant.program).expect("mutant resolves");
    let refused = villanelle_v2::check::check(&typed).expect_err("reversed range rejected");
    assert_eq!(refused.clause, "P5");
}

/// The first 40 seeds of the mutation campaign contain only empty slices.
/// At depth zero, seed 563 reaches both nonempty slices of its local vector.
/// Reverse them one at a time: each must get stuck at its own range.
#[test]
fn the_mutator_reverses_reachable_slices_in_a_generated_program() {
    use villanelle_v2::{check, int::Int, oracle::Value};

    let seed = 563;
    let source = fuzz::program_in(seed, 5).print();
    let tree = text::parse(&source).expect("reads with source line numbers");
    let program = resolve::resolve(&tree).expect("resolves");
    check::check(&program).expect("checker accepts the original");
    let runs = [("c0".to_string(), vec![Value::Int(Int::from_u64(0))])];
    let config = Config::default();
    let mut host = Arithmetic(fuzz::host_of(&program, seed, 5));
    let before = compare(&program, "c0", runs[0].1.clone(), &mut host, &config);
    assert_eq!(before.verdict, Verdict::Same);
    assert_eq!(before.oracle.rules.get("E-Slice"), Some(&2));

    let mut locations = BTreeSet::new();
    for mutant in mutate(&tree)
        .into_iter()
        .filter(|m| m.kind == Kind::SwapSliceBounds)
    {
        let Class::Stuck(stuck) = classify(&mutant, &runs, seed, &config) else {
            panic!("the generated reversed slice was not reached");
        };
        assert_eq!((stuck.state, stuck.clause), (7, "E-Slice"));
        locations.insert(stuck.line);
        let typed = resolve::resolve(&mutant.program).expect("resolves");
        assert_eq!(
            check::check(&typed)
                .expect_err("reversed range rejected")
                .clause,
            "P5"
        );
    }
    assert_eq!(locations.len(), 2);
}

/// A field projection must keep the original element loan live. The
/// generated view of seed 111 reads its second source, the first element
/// of a local vector. The mutator borrows that exact element exclusively
/// before its projection.
#[test]
fn the_mutator_conflicts_with_a_generated_view_field_before_its_use() {
    use villanelle_v2::{check, oracle::Value};

    let seed = 111;
    let tree = text::parse(&fuzz::program_in(seed, 5).print()).expect("reads");
    let parsed = resolve::resolve(&tree).expect("resolves");
    check::check(&parsed).expect("the generated program checks");
    let runs = vec![("g0".to_string(), vec![Value::Bool(true)])];
    let cfg = Config::default();
    let mut host = Arithmetic(fuzz::host_of(&parsed, seed, 5));
    let before = compare(&parsed, "g0", runs[0].1.clone(), &mut host, &cfg);
    assert_eq!(before.verdict, Verdict::Same);
    assert!(matches!(before.oracle.end, End::Done { .. }));
    let targets: Vec<_> = mutate(&tree)
        .into_iter()
        .filter(|m| {
            m.control == "g0"
                && m.kind == Kind::ConflictingBorrow
                && m.detail.starts_with("`&~v3[0]`")
                && m.detail.contains("`window4`")
        })
        .collect();
    assert_eq!(targets.len(), 1);
    let mutant = &targets[0];
    let Class::Stuck(stuck) = classify(mutant, &runs, seed, &cfg) else {
        panic!("exclusive borrow did not invalidate the field");
    };
    assert_eq!((stuck.state, stuck.clause), (4, "B1"));
    let typed = resolve::resolve(&mutant.program).expect("the new borrow resolves");
    assert_eq!(
        check::check(&typed)
            .expect_err("the element is still lent")
            .clause,
        "L3"
    );
}

/// The closures that the generator of slice 5 writes resolve in each of the
/// first 1,200 programs ([W14], [W15]), which hold every shape of them often
/// enough: a function given by name has no precondition and the type of
/// the parameter, a chooser given by name and a parameter passed on have
/// the type of the parameter they are given for, and a lambda reads only
/// names that no operand before it lends exclusively. Seeds 1 to 63 hold
/// one function given by name and no parameter passed on; these hold more.
/// The first 900 were enough until 15 December 2026: since the generator
/// writes the views between text and bytes they pass a parameter on four
/// times (seeds 250, 339, 409 and 552), and the first 1,200 six times.
#[test]
fn the_closures_of_the_first_1200_programs_of_slice_five_resolve_w14_w15() {
    let mut coverage = Coverage::new();
    for seed in 1..=1200 {
        let program = fuzz::program_in(seed, 5);
        if let Err(error) = resolve::resolve(&program) {
            panic!("seed {seed}: {error}");
        }
        coverage.observe(&program);
    }
    let count = |construct: &str| coverage.counts.get(construct).copied().unwrap_or(0);
    let counts: Vec<(&str, u64)> = [
        "function-parameter",
        "control-parameter",
        "lambda-capture",
        "function-operand",
        "control-operand",
        "pass-on-operand",
    ]
    .into_iter()
    .map(|construct| (construct, count(construct)))
    .collect();
    assert!(
        counts.iter().all(|&(_, seen)| seen >= 5),
        "too few: {counts:?}"
    );
}

/// Enter the same generated control on its base case and with two units
/// of depth. A recursive branch must allocate another activation, forward
/// the outcome and payload, and give the same observations in erased code.
#[test]
fn generated_recursive_calls_run_and_forward_the_base_outcome() {
    use villanelle_v2::generate::entry_runs;
    use villanelle_v2::int::Int;
    use villanelle_v2::oracle::Value;
    use villanelle_v2::typed::{Command, Operation};

    let config = Config::default();
    let mut exercised = 0;
    for seed in 1..=60 {
        let program = resolve::resolve(&fuzz::program_in(seed, 5)).unwrap();
        let entries = entry_runs(&mut Rng::new(seed), &program, &config, 1);
        for (id, control) in program.controls.iter().enumerate() {
            if !control.parameters.last().is_some_and(|p| p.ty.is_scalar()) {
                continue;
            }
            let Some(unit) = &control.body else { continue };
            if !unit.bodies.iter().flat_map(|b| &b.statements).any(|s| {
                matches!(s.command,
                Command::Decide { op_kind: Operation::Control(callee), .. } if callee == id)
            }) {
                continue;
            }
            let Some((_, args)) = entries.iter().find(|(name, _)| name == &control.name) else {
                continue;
            };
            let run = |depth| {
                let mut args = args.clone();
                *args.last_mut().unwrap() = Value::Int(Int::from_u64(depth));
                let mut host = Arithmetic(fuzz::host_of(&program, seed, 5));
                let result = compare(&program, &control.name, args, &mut host, &config);
                assert_eq!(
                    result.verdict,
                    Verdict::Same,
                    "seed {seed}, {}",
                    control.name
                );
                result.oracle
            };
            let base = run(0);
            let nested = run(2);
            assert_eq!(nested.end.to_string(), base.end.to_string());
            assert_eq!(nested.trace, base.trace);
            let calls =
                |run: &villanelle_v2::oracle::Run| run.rules.get("E-Call").copied().unwrap_or(0);
            assert!(
                calls(&nested) > calls(&base),
                "seed {seed}: no recursive activation"
            );
            exercised += 1;
            if exercised == 3 {
                return;
            }
        }
    }
    panic!("expected three recursive controls with a valid entry, found {exercised}");
}

/// A comparison that appears only in a function is still reached. Integer
/// equality and a declaration of an unused variant count for neither data kind.
#[test]
fn breadth_coverage_counts_comparisons_by_operand_type() {
    let source = r#"
copy struct point {x : u8}
copy variant direction {left │ right}
function same(a : point, b : point) : bool := a = b
function largest(n : u8) : bool := n = u8.max
"#;
    let program = text::parse(source).unwrap();
    resolve::resolve(&program).unwrap();
    let mut coverage = Coverage::new();
    coverage.observe(&program);
    assert_eq!(coverage.counts.get("compare-struct"), Some(&1));
    assert_eq!(coverage.counts.get("limit-max"), Some(&1));
    for absent in [
        "compare-variant",
        "compare-string",
        "limit-min",
        "limit-usize-max",
    ] {
        assert!(coverage.missing_breadth().contains(&absent), "{absent}");
    }
}

/// Count resolved operands at a real call, including reads of live parameters.
/// The identity body and two distinct observations detect dropping its first
/// argument. A declaration with the same float types adds no call sites.
#[test]
fn float_call_coverage_distinguishes_arguments_and_the_callee_reads_the_value() {
    let source = r#"
function choose(x : f32, y : f64) : f32 := x
function unused(x : f64) : f64 := x
control choose_row(x : f32, y : f64) ■ { chosen {v : f32} }
⊤ ▷ ■ chosen {choose(x, y)}
//! run choose_row(0.5, 9.0) => done chosen {0.5}
//! run choose_row(-2.5, 9.0) => done chosen {-2.5}
"#;
    let tree = text::parse(source).unwrap();
    villanelle_v2::check::check(&resolve::resolve(&tree).unwrap()).unwrap();
    let mut coverage = Coverage::new();
    coverage.observe(&tree);
    for key in ["function-arg-f32", "function-arg-f64"] {
        assert_eq!(coverage.counts.get(key), Some(&1), "{key}");
    }
    let observed = villanelle_v2::script::check(source);
    assert!(observed.failures.is_empty(), "{:?}", observed.failures);
    assert_eq!((observed.runs, observed.compared), (2, 2));
    let wrong = source.replace("chosen {choose(x, y)}", "chosen {choose(y, x)}");
    let error = resolve::resolve(&text::parse(&wrong).unwrap()).unwrap_err();
    assert!(error.to_string().contains("f32"), "{error}");
}

/// Seed 126 constructs a named f64 identity and uses it in its generated
/// program. Give that same function two distinct operands through a public
/// control, so dropping or negating the value changes an observed result.
#[test]
fn the_generated_float_identity_preserves_its_argument() {
    let program = fuzz::program_in(126, 5);
    let mut coverage = Coverage::new();
    coverage.observe(&program);
    assert!(coverage.counts.contains_key("function-arg-f64"));
    let source = program.print()
        + r#"
control probe_float(x : f64) ■ { chosen {v : f64} }
⊤ ▷ ■ chosen {f0(x)}
//! run probe_float(0.5) => done chosen {0.5}
//! run probe_float(-2.5) => done chosen {-2.5}
"#;
    let observed = villanelle_v2::script::check(&source);
    assert!(observed.failures.is_empty(), "{:?}", observed.failures);
    assert_eq!((observed.runs, observed.compared), (2, 2));
}

/// A name of a program of slice 5 is never that of an integer type, such as
/// a counter `i8` or a set `u16`: [E-Limit] reads `τ.min` as a limit only
/// where no name `τ` is in scope, and `resolve` refused `i8.max` as a field
/// of such a name in 12 of the first 900 programs (seeds 78 to 893) until
/// `Generator::fresh` skipped those names. The four seeds below are among
/// them; their programs resolve now, and do not without the skip.
#[test]
fn no_name_of_a_program_with_the_forms_of_phase_five_is_that_of_a_type() {
    for seed in [78, 117, 180, 208] {
        if let Err(error) = resolve::resolve(&fuzz::program_in(seed, 5)) {
            panic!("seed {seed}: {error}");
        }
    }
}

/// The checker accepts the programs with the forms of phase 5 that the
/// generator calls valid: those of the first 20 seeds and of seeds 28, 43, 49,
/// 59, 63, 69, 72, 114, 126, 127, 128, 129, 130, 156, 158, 171, 250, 285, 337,
/// 375, 409, 527, 586, 642, 745, 821, 1879, 1951 and 6251. They hold every
/// construct of [`BREADTH_CONSTRUCTS`] (seed 409
/// a parameter of a callable type passed on, as seed 250 did until its
/// program gained promises on 16 December 2026, and seed 49 until it
/// gained the views between text and bytes on 15 December;
/// seed 128 a function given for
/// one by name, seed 2 the decision on a control parameter; seed 69 the
/// decisions on floats, `Δ total_order(a, b)` and `Δ τ(x)`, which seed 23
/// held until conditionals were written in its program, and seed 28 the
/// removal of a key that `entry_at` found in a copy of a map, which no
/// program of the first 20 has; seeds 1, 11, 12 and 18 hold conditional
/// expressions, seed 171 passes an f32 to a named function, seed 745 gives
/// a lambda of a float function type that captures a float, seed 1879 a
/// chooser of floats for a control parameter, seed 1951 both kinds, and
/// seed 59 writes float conditionals of both precisions, seed 6251 reads
/// an element through a slice of each float type, and seeds 642 and 375
/// read a view field that borrows an `f32` and an `f64` (seed 527 the
/// first, until its program gained promises), seed 127 inserts an `f32`
/// in a map (seeds 375 and 527 did until then), and seeds 72 and
/// 63 declare boxed trees with `f32` and `f64` leaves, seed 4 awaits a
/// float, seed 337 spawns with one and seed 59 supervises a named boundary
/// with one; seeds 59 and 69 loop with a float and seed 285 forwards one
/// in a recursive call (seed 375 did until its program gained promises),
/// and seed 586 captures an outcome with an `f64` field,
/// as seeds 130 and 158 did until their programs gained the views and
/// cells; seeds 18, 19, 114 and 158 make cells, open them and take their
/// contents; seeds 3, 7, 8, 9 and 18 declare the four controls of a
/// program with promises, which give, abandon and take, and seeds 3, 8
/// and 9 make promises in their bodies (oracle section 16.232); seeds 1
/// and 6 bind byte views, seeds 1, 12 and 16 read
/// bytes as text, seed 49 through a view given by its name, and seed 63
/// steps over the first scalar of such a text). Seed 63 uses the value that `truncated` gives: a
/// generator that took it to be 0 writes a conversion of it to `i8` there,
/// which the checker refuses by [P5]. Among the obligations are those of the
/// operands of checked
/// arithmetic and the precondition of `checked_div` ([P3]), those of an
/// integer converted to a float, and the facts of a sum and a difference
/// that the rest of a body relies on.
///
/// [`BREADTH_CONSTRUCTS`]: villanelle_v2::generate::BREADTH_CONSTRUCTS
#[test]
fn the_checker_accepts_generated_programs_with_the_forms_of_phase_five() {
    let options = fuzz::Options {
        slice: 5,
        entries: 1,
        hosts: 1,
        seconds: 120,
        ..fuzz::Options::default()
    };
    let mut accepted = 0;
    let mut coverage = Coverage::new();
    let mut findings: Vec<String> = Vec::new();
    for seed in (1..=20).chain([
        28, 43, 49, 59, 63, 69, 72, 114, 126, 127, 128, 129, 130, 156, 158, 171, 250, 285, 337,
        375, 409, 527, 586, 642, 745, 821, 1879, 1951, 6251, 54,
    ]) {
        let report = fuzz::campaign(seed, 1, &options);
        accepted += report.accepted;
        coverage.observe(&fuzz::program_in(seed, 5));
        findings.extend(
            report.findings.iter().map(|finding| {
                format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail)
            }),
        );
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
    // Seed 130 joined for `capture-float` on 13 December 2026; the checker
    // accepts its program, so 41 became 42. Seeds 158 and 250 joined on 15
    // December 2026 for `capture-float` and `pass-on-operand`, which the
    // programs of seeds 130 and 49 held until they gained the views between
    // text and bytes; the checker accepts both, so 42 became 44. Seed 586
    // joined the same day for `capture-float`, which the program of seed 158
    // held until it gained cells; the checker accepts it, so 44 became 45.
    // Seeds 127, 285, 409 and 642 joined on 16 December 2026 for
    // `float-map-insert-f32`, `recursive-float`, `pass-on-operand` and
    // `view-field-f32`, which the programs of seeds 375, 527 and 250 held
    // until they gained promises; the checker accepts all four, so 45
    // became 49. Seed 54 joined on 17 December 2026 for
    // `remove-found-key`, which the program of seed 28 held until it gained
    // `await first`; the checker accepts it, so 49 became 50.
    assert_eq!(accepted, 50);
    let missing = coverage.missing_breadth();
    assert!(missing.is_empty(), "the seeds hold no {missing:?}");
}

/// What the fix of RG9 prevents (`docs/v2/review.md`): the body of a loop
/// that reads what a borrow bound on some of the histories around it only
/// lends, where the borrow is used after the loop. The generator starts such
/// a body with those loans lent (`Generator::body_env`). Since the controls
/// that give borrows were written (RG10), no generated program of the first
/// 3,000 of slice 3 or 2,000 of slice 4 needs it, so the shape is written
/// here: with `flag` false the run is stuck, and the checker refuses the
/// control by [L3]; with the loop reading something else, the control is
/// accepted and its runs end.
#[test]
fn a_loop_body_respects_a_borrow_bound_on_some_histories_rg9() {
    use villanelle_v2::mutate::Mutant;
    use villanelle_v2::oracle::Value;

    let source = |read: &str| {
        format!(
            r#"control c0(flag : bool) ■ {{ ok {{v : bool}} }}
⊤ ▷ ~v : bool := true
⊤ ▷ t : ? flag
¬t.true ▷ r : &~bool := &~v
⊤ ▷ s : ↻ l() {{
    ⊤ ▷ seen : bool := {read}
    ⊤ ▷ □ done {{}}
}} ▸ done {{}}
¬t.true ▷ r ← false
⊤ ▷ ■ ok {{v}}
"#
        )
    };
    let runs: Vec<(String, Vec<Value>)> = [false, true]
        .into_iter()
        .map(|flag| ("c0".to_string(), vec![Value::Bool(flag)]))
        .collect();
    for (read, stuck) in [("v", true), ("flag", false)] {
        let tree = text::parse(&source(read)).expect("the program reads");
        let program = resolve::resolve(&tree).expect("the program resolves");
        let whole = Mutant {
            kind: Kind::AccessLent,
            control: String::new(),
            detail: String::new(),
            program: tree,
        };
        let class = classify(&whole, &runs, 1, &Config::default());
        let verdict = villanelle_v2::check::check(&program);
        if stuck {
            let Class::Stuck(state) = class else {
                panic!("a run is stuck where the loop reads `{read}`");
            };
            assert_eq!((state.state, state.clause), (4, "B1"), "{}", state.detail);
            let Err(error) = verdict else {
                panic!("the checker accepts the loop that reads `{read}`");
            };
            assert_eq!(error.clause, "L3", "{}", error.message);
        } else {
            assert!(matches!(class, Class::Unstuck), "no run is stuck");
            if let Err(error) = verdict {
                panic!("{}: {}", error.clause, error.message);
            }
        }
    }
}

/// The calls of functions in one expression nest to a depth and no deeper
/// (`docs/v2/review.md`, RG4): the arguments of a call began with a budget
/// of their own, and writing the program of this seed did not end.
#[test]
fn a_generated_expression_ends_where_calls_nest() {
    assert!(fuzz::program_in(151, 2).print().lines().count() > 10);
}

/// A program is a function of its seed, and seeds give different programs.
#[test]
fn a_generated_program_is_a_function_of_its_seed() {
    let texts: BTreeSet<String> = (1..=40)
        .map(|seed| fuzz::program_of(seed).print())
        .collect();
    assert_eq!(texts.len(), 40);
    assert_eq!(fuzz::program_of(7).print(), fuzz::program_of(7).print());
    let lines: Vec<usize> = texts.iter().map(|text| text.lines().count()).collect();
    assert!(lines.iter().max() > lines.iter().min());
}

#[test]
fn the_template_covers_every_construct_and_rule_and_never_sticks() {
    let mut rng = Rng::new(2026);
    let mut coverage = Coverage::new();
    let mut rules_seen = BTreeSet::new();
    let mut total_runs = 0usize;

    let config_64 = Config {
        fuel: 10_000,
        ..Config::default()
    };
    let config_32 = Config {
        fuel: 10_000,
        ..Config::with_usize_bits(32)
    };

    for seed in 0..80u64 {
        let tree = template(&mut rng);
        coverage.observe(&tree);

        // Every generated program prints as core text and reads back to the
        // same text.
        let printed = tree.print();
        let reparsed = text::parse(&printed)
            .unwrap_or_else(|error| panic!("seed {seed}: parse failed: {error}\n{printed}"));
        assert_eq!(printed, reparsed.print(), "seed {seed}");

        let program = resolve::resolve(&reparsed)
            .unwrap_or_else(|error| panic!("seed {seed}: resolve failed: {error}\n{printed}"));

        for config in [&config_64, &config_32] {
            let runs = sample_runs(&mut rng, &program, config);
            assert!(!runs.is_empty(), "seed {seed}: no runs generated");
            for (index, (entry, arguments)) in runs.into_iter().enumerate() {
                let mut host = Arithmetic(Seeded::new(&program, seed * 100 + index as u64));
                let outcome = compare(&program, &entry, arguments.clone(), &mut host, config);
                assert!(
                    matches!(outcome.oracle.end, End::Done { .. }),
                    "seed {seed}: `{entry}({arguments:?})` ended in `{}`\n{printed}",
                    outcome.oracle.end
                );
                assert_eq!(
                    outcome.verdict,
                    Verdict::Same,
                    "seed {seed}: `{entry}({arguments:?})` differed: {:?}\n{printed}",
                    outcome.verdict
                );
                for clause in outcome.oracle.rules.keys() {
                    rules_seen.insert(*clause);
                }
                total_runs += 1;
            }
        }
    }

    assert!(
        coverage.missing().is_empty(),
        "valid generator missed constructs: {:?}",
        coverage.missing()
    );
    assert_eq!(coverage.counts.len(), CONSTRUCTS.len());
    for rule in RULES {
        assert!(
            rules_seen.contains(rule),
            "valid runs never applied [{rule}]"
        );
    }
    assert!(total_runs >= 800);
}

#[test]
fn free_programs_cover_every_construct_and_agree_with_erased_when_unstuck() {
    let mut rng = Rng::new(4096);
    let mut coverage = Coverage::new();
    let mut compared = 0usize;
    let mut stuck = 0usize;
    let config = Config {
        fuel: 500,
        ..Config::default()
    };

    for seed in 0..250u64 {
        let tree = free(&mut rng);
        coverage.observe(&tree);

        let printed = tree.print();
        let reparsed = text::parse(&printed)
            .unwrap_or_else(|error| panic!("free seed {seed}: parse failed: {error}\n{printed}"));
        assert_eq!(printed, reparsed.print(), "free seed {seed}");

        let program = resolve::resolve(&reparsed)
            .unwrap_or_else(|error| panic!("free seed {seed}: resolve failed: {error}\n{printed}"));

        for (index, (entry, arguments)) in sample_runs(&mut rng, &program, &config)
            .into_iter()
            .enumerate()
        {
            let mut host = Arithmetic(Seeded::new(&program, seed * 37 + index as u64));
            let outcome = compare(&program, &entry, arguments.clone(), &mut host, &config);
            match outcome.verdict {
                Verdict::Same => compared += 1,
                Verdict::NotCompared => {
                    if matches!(outcome.oracle.end, End::Stuck(_)) {
                        stuck += 1;
                    }
                }
                Verdict::Differ(difference) => {
                    panic!("free seed {seed}: `{entry}({arguments:?})`: {difference}\n{printed}");
                }
            }
        }
    }

    assert!(
        coverage.missing().is_empty(),
        "free generator missed constructs: {:?}",
        coverage.missing()
    );
    assert!(compared > 100, "compared = {compared}");
    assert!(stuck > 50, "stuck = {stuck}");
}

#[test]
fn mutations_of_the_template_reach_every_stuck_state_of_the_slice() {
    let mut rng = Rng::new(9001);
    let config = Config {
        fuel: 5_000,
        ..Config::default()
    };
    let mut kinds_seen = BTreeSet::new();
    let mut stuck_seen = BTreeSet::new();
    let mut refused_count = 0usize;
    let mut stuck_count = 0usize;
    let mut unstuck_count = 0usize;

    for seed in 0..16u64 {
        let tree = template(&mut rng);
        let program = resolve::resolve(&tree).expect("a valid program");
        let runs = sample_runs(&mut rng, &program, &config);
        for mutant in mutate(&tree) {
            kinds_seen.insert(mutant.kind);
            match classify(&mutant, &runs, seed * 100, &config) {
                Class::Refused(_) => refused_count += 1,
                Class::Stuck(stuck) => {
                    stuck_count += 1;
                    stuck_seen.insert(format!("X{} {}", stuck.state, stuck.clause));
                }
                Class::Unstuck => unstuck_count += 1,
            }
        }
    }

    for kind in [
        Kind::RemoveArm,
        Kind::RemoveDisposition,
        Kind::DropGuard,
        Kind::DropInvariant,
        Kind::DropEffect,
        Kind::ShiftLiteral,
        Kind::FlipComparison,
    ] {
        assert!(kinds_seen.contains(&kind), "missing mutation kind {kind:?}");
    }
    for expected in STUCK {
        assert!(
            stuck_seen.contains(expected),
            "no mutant of a valid program was stuck at {expected}; seen: {stuck_seen:?}"
        );
    }
    assert!(stuck_count > 100);
    assert!(refused_count > 0);
    assert!(unstuck_count > 0);
}

#[test]
fn seeded_host_honors_contracts_and_purity() {
    let source = "
extern control pure_ bounded(x : i32) ■ { ok {v : i32} ⇐ v ≥ x ∧ v ≤ x + 4 }
extern control noisy(x : i32) ■ { a {v : i32} ⇐ v ≥ 0 ∧ v ≤ 3 │ b } uses io
extern control impossible_host(x : u8) ■ { bad {v : u8} ⇐ v > 300 }

control check(x : i32) ■ { same {v : i32} } uses io
⊤ ▷ d1 : Δ pure_bounded(x) ▸ ok {v1}
⊤ ▷ d2 : Δ pure_bounded(x) ▸ ok {v2}
⊤ ▷ ⊢ v1 = v2 ∧ v1 ≥ x ∧ v1 ≤ x + 4
⊤ ▷ n1 : Δ noisy(x) ▸ a {w1} │ b
⊤ ▷ n2 : Δ noisy(x) ▸ a {w2} │ b
⊤ ▷ ■ same {v1}

control unachievable(x : u8) ■ { done }
⊤ ▷ d : Δ impossible_host(x) ▸ bad {v}
⊤ ▷ ■ done
"
    .replace("pure_ bounded", "pure_bounded");
    let program = villanelle_v2::load(&source).expect("resolved");
    let config = Config::default();
    for seed in 0..30u64 {
        let mut host = Seeded::new(&program, seed);
        let outcome = compare(
            &program,
            "check",
            vec![villanelle_v2::oracle::Value::Int(
                villanelle_v2::int::Int::from_i128(10),
            )],
            &mut host,
            &config,
        );
        assert!(matches!(outcome.oracle.end, End::Done { .. }));
        assert_eq!(outcome.verdict, Verdict::Same);
    }
    let mut host = Seeded::new(&program, 1);
    let failed = villanelle_v2::oracle::run(
        &program,
        "unachievable",
        vec![villanelle_v2::oracle::Value::Int(
            villanelle_v2::int::Int::from_u64(1),
        )],
        &mut host,
        &config,
    );
    assert!(matches!(failed.end, End::HostFailed(_)));
}

/// The checker accepts what the generator calls valid ([N3], [J5]): it gives
/// no rejection, no limit and no fault, and its certificates pass the
/// kernel. More seeds are tried by `vn2 fuzz`.
#[test]
fn the_checker_accepts_generated_valid_programs() {
    let options = fuzz::Options {
        entries: 1,
        hosts: 1,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign(1, 40, &options);
    let findings: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("seed {} {}: {}", finding.seed, finding.kind, finding.detail))
        .collect();
    assert!(findings.is_empty(), "{}", findings.join("\n"));
    assert_eq!(report.accepted, 40);
}

/// A program in which a value of an outcome type crosses contracts: `taker`
/// is given one, and `asker` receives one in the answer of a host. The
/// checker accepts both controls by what the conditions of `scale` say of
/// the payload, over names for arguments that it does not see ([I12]).
const OUTCOMES_ACROSS_CONTRACTS: &str = r#"
extern control scale(by : u32)
    ⊢ by ≤ 9
    ■ { low {v : u32} ⇐ by ≤ 4 ∧ v ≤ by │ high {v : u32} ⇐ by > 4 ∧ by ≤ 9 ∧ v ≥ 100 ∧ v ≤ 100 + by }

extern control source(n : u32)
    ■ { given {o : outcome⟨scale⟩, k : u32} ⇐ k ≤ n │ none {} }
    uses net

control taker(o : outcome⟨scale⟩)
    ■ { small {v : u32} ⇐ v ≤ 4 │ large {v : u32} ⇐ v ≥ 100 ∧ v ≤ 109 }
    1  ⊤ ▷ d : Δ outcome(▾o) ▸ low {v} │ high {v}
    2  d.low ▷ ■ small {v}
    3  d.high ▷ ■ large {v}

control asker(n : u32)
    ■ { small {v : u32} ⇐ v ≤ 4 │ large {v : u32} ⇐ v ≥ 100 ∧ v ≤ 109 │ none {} }
    uses net
    1  ⊤ ▷ s : Δ source(n) ▸ given {o, k} │ none {}
    2  s.none ▷ ■ none {}
    3  s.given ▷ d : Δ outcome(▾o) ▸ low {v} │ high {v}
    4  d.low ▷ ■ small {v}
    5  d.high ▷ ■ large {v}
"#;

/// Review finding RG7. A value of an outcome type that an entry is given or
/// that a host answers with is one that the operation could have given: its
/// alternative and payload satisfy the condition of the alternative for
/// some arguments. A checked program may assume that much of a value whose
/// capture it does not see, so a harness that drew any value of the type
/// would report a stuck run of a program that the checker rightly accepts.
#[test]
fn a_drawn_value_of_an_outcome_type_is_one_that_its_operation_gives_i12() {
    use villanelle_v2::generate::entry_runs;
    use villanelle_v2::oracle::Value;

    let program = villanelle_v2::load(OUTCOMES_ACROSS_CONTRACTS).expect("resolved");
    let checked = villanelle_v2::check::check(&program);
    assert!(checked.is_ok(), "the checker accepts the program");
    let config = Config::default();
    // What the conditions of `scale` allow: `low` up to 4, `high` from 100
    // to 109.
    let allowed = |value: &Value| {
        let Value::Outcome {
            alternative_name,
            payload,
            ..
        } = value
        else {
            return false;
        };
        let Some(Value::Int(number)) = payload.first() else {
            return false;
        };
        let number = number.to_i128().expect("a small number");
        match alternative_name.as_str() {
            "low" => number <= 4,
            "high" => (100..=109).contains(&number),
            _ => false,
        }
    };

    // The entries of `taker`.
    let mut rng = Rng::new(7);
    let entries = entry_runs(&mut rng, &program, &config, 60);
    let mut alternatives = BTreeSet::new();
    let mut taken = 0;
    for (entry, arguments) in &entries {
        if entry != "taker" {
            continue;
        }
        taken += 1;
        assert!(allowed(&arguments[0]), "{:?}", arguments[0]);
        if let Value::Outcome {
            alternative_name, ..
        } = &arguments[0]
        {
            alternatives.insert(alternative_name.clone());
        }
        let mut host = Seeded::new(&program, taken);
        let outcome = compare(&program, entry, arguments.clone(), &mut host, &config);
        assert!(
            matches!(outcome.oracle.end, End::Done { .. }),
            "{:?}",
            outcome.oracle.end
        );
        assert_eq!(outcome.verdict, Verdict::Same);
    }
    assert_eq!(taken, 60);
    assert_eq!(alternatives.len(), 2, "{alternatives:?}");

    // The answers of the host of `asker`.
    let mut ends = BTreeSet::new();
    for seed in 0..200u64 {
        let mut host = Seeded::new(&program, seed);
        let arguments = vec![Value::Int(villanelle_v2::int::Int::from_u64(seed % 12))];
        let outcome = compare(&program, "asker", arguments, &mut host, &config);
        let End::Done { alternative, .. } = &outcome.oracle.end else {
            panic!("seed {seed}: {:?}", outcome.oracle.end);
        };
        ends.insert(alternative.clone());
        assert_eq!(outcome.verdict, Verdict::Same);
    }
    assert_eq!(ends.len(), 3, "{ends:?}");

    // A value that the operation could not have given leaves the program
    // stuck, which the checker accepted: that is what the harness must not
    // draw.
    let stuck = villanelle_v2::script::check(&format!(
        "{OUTCOMES_ACROSS_CONTRACTS}
//! run taker(outcome.low {{3}}) => done small {{3}}
//! run taker(outcome.high {{105}}) => done large {{105}}
//! run taker(outcome.low {{7}}) => stuck X7 E-Exit
//! run asker(1) with [source -> given {{outcome.high {{300}}, 1}}] => stuck X7 E-Exit
"
    ));
    assert!(stuck.failures.is_empty(), "{:?}", stuck.failures);
    assert_eq!(stuck.runs, 4);
}

/// A program for the kinds of mutation of the tasks: a set drained by as
/// many decisions as it has members (`exact`), one drained by a loop
/// (`drains`), one whose member faults (`relays`), and one with a member
/// that ends a lock before it awaits the host and a sibling that faults
/// (`stops`).
const TASKING: &str = r#"
async control work(n : u32) ■ { did {v : u32} }
    ⊤ ▷ ■ did {n}

async control fails(n : u32) ■ { did {v : u32} } faults
    ⊤ ▷ fault "no"

async control exact() ■ { ok {} }
    ⊤ ▷ ~pool : tasks⟨work⟩ := tasks⟨work⟩()
    ⊤ ▷ spawn work(1) into pool
    ⊤ ▷ n : Δ await next(pool) ▸ did {v} │ empty {}
    n.did ▷ o : Δ await next(pool) ▸ did {w} │ empty {}
    n.did ∧ o.empty ▷ ■ ok {}
    n.did ∧ o.did ▷ ⊥
    n.empty ▷ ⊥

control runs_exact() ■ { ok {} }
    ⊤ ▷ d : Δ run exact() ▸ ok {}
    d.ok ▷ ■ ok {}

async control drains() ■ { ok {} }
    ⊤ ▷ ~pool : tasks⟨work⟩ := tasks⟨work⟩()
    ⊤ ▷ spawn work(1) into pool
    ⊤ ▷ spawn work(2) into pool
    ⊤ ▷ lp : ↻ drain() {
        ⊤ ▷ n : Δ await next(pool) ▸ did {v} │ empty {}
        n.did ▷ ↑ drain()
        n.empty ▷ □ drained {}
    } ▸ drained {}
    ⊤ ▷ ■ ok {}

control runs_drains() ■ { ok {} }
    ⊤ ▷ d : Δ run drains() ▸ ok {}
    d.ok ▷ ■ ok {}

async control relays() ■ { ok {} } faults
    ⊤ ▷ ~pool : tasks⟨fails⟩ := tasks⟨fails⟩()
    ⊤ ▷ spawn fails(1) into pool
    ⊤ ▷ n : Δ await next(pool) ▸ did {v} │ empty {}
    n.did ▷ o : Δ await next(pool) ▸ did {w} │ empty {}
    n.did ∧ o.empty ▷ ■ ok {}
    n.did ∧ o.did ▷ ⊥
    n.empty ▷ ⊥

control runs_relays() ■ { ok {} } faults
    ⊤ ▷ d : Δ run relays() ▸ ok {}
    d.ok ▷ ■ ok {}

extern resource lock
extern control open_lock(id : u32) ■ { ok {k : lock} } uses io.res
extern control close_lock(k : lock) ■ { ok {} } uses io.res
extern async control tick(id : u32) ■ { done {} │ cancelled {} } uses io.net

async control closes(id : u32) ■ { ok {} } faults uses io.res, io.net
    ⊤ ▷ t : ? id = 0
    t.true ▷ fault "early"
    t.false ▷ o : Δ open_lock(id) ▸ ok {k}
    o.ok ▷ c : Δ close_lock(k) ▸ ok {}
    o.ok ▷ w : Δ await tick(id) ▸ done {} │ cancelled {}
    o.ok ▷ ■ ok {}

async control stops() ■ { ok {} } faults uses io.res, io.net
    ⊤ ▷ ~pool : tasks⟨closes⟩ := tasks⟨closes⟩()
    ⊤ ▷ spawn closes(3) into pool
    ⊤ ▷ spawn closes(0) into pool
    ⊤ ▷ lp : ↻ drain() {
        ⊤ ▷ n : Δ await next(pool) ▸ ok {} │ empty {}
        n.ok ▷ ↑ drain()
        n.empty ▷ □ drained {}
    } ▸ drained {}
    ⊤ ▷ ■ ok {}

control runs_stops() ■ { ok {} } faults uses io.res, io.net
    ⊤ ▷ d : Δ run stops() ▸ ok {}
    d.ok ▷ ■ ok {}
"#;

/// The kinds of mutation that slice 4 adds each break a rule of the tasks:
/// a mutant of [`TASKING`] of each kind is stuck in the oracle in the
/// controls listed and in no other, and the checker rejects every mutant
/// of any kind that is stuck. A `spawn` written twice takes an alternative
/// that the count excluded ([TK6], X6) where the set is drained exactly,
/// and leaves no member where a loop drains it or a member's fault stops
/// the others. A loop that drains removed leaves the set with members at
/// the end of its scope ([TK2], X5). A boundary with `⊥` around an `await`
/// is reached by the fault of a member delivered there ([TK5], X6), and by
/// nothing where no member faults. And the statement that ends a lock
/// swapped with the `await` after it leaves the lock held where the task
/// is stopped ([TK4], X8). The program itself runs to its ends, and the
/// checker accepts it.
#[test]
fn mutations_of_tasks_are_stuck_and_rejected() {
    use std::collections::BTreeMap;
    use villanelle_v2::mutate::Mutant;

    let tree = text::parse(TASKING).expect("the program reads");
    let program = resolve::resolve(&tree).expect("the program resolves");
    assert!(
        villanelle_v2::check::check(&program).is_ok(),
        "the checker accepts the program"
    );
    let config = Config::default();
    let runs: Vec<(String, Vec<villanelle_v2::oracle::Value>)> =
        ["runs_exact", "runs_drains", "runs_relays", "runs_stops"]
            .into_iter()
            .map(|entry| (entry.to_string(), Vec::new()))
            .collect();
    let whole = Mutant {
        kind: Kind::RepeatSpawn,
        control: String::new(),
        detail: String::new(),
        program: tree.clone(),
    };
    assert!(
        matches!(classify(&whole, &runs, 1, &config), Class::Unstuck),
        "a run of the program is stuck"
    );

    let mut stuck: BTreeMap<Kind, BTreeSet<String>> = BTreeMap::new();
    let mut made: BTreeMap<Kind, usize> = BTreeMap::new();
    for mutant in mutate(&tree) {
        *made.entry(mutant.kind).or_default() += 1;
        let Class::Stuck(state) = classify(&mutant, &runs, 1, &config) else {
            continue;
        };
        stuck.entry(mutant.kind).or_default().insert(format!(
            "{} X{} {}",
            mutant.control, state.state, state.clause
        ));
        let resolved = resolve::resolve(&mutant.program).expect("it ran");
        assert!(
            villanelle_v2::check::check(&resolved).is_err(),
            "{:?} in `{}` ({}) is stuck (X{} {}: {}) and the checker accepts it:\n{}",
            mutant.kind,
            mutant.control,
            mutant.detail,
            state.state,
            state.clause,
            state.detail,
            mutant.program.print()
        );
    }
    let states = |kind: Kind| -> Vec<String> {
        stuck
            .get(&kind)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default()
    };
    // Six spawns, two loops that drain, and seven awaits.
    let kinds = [Kind::RepeatSpawn, Kind::SkipDrain, Kind::ContainAwait];
    let counts: Vec<usize> = kinds.iter().map(|kind| made[kind]).collect();
    assert_eq!(counts, [6, 2, 7], "{made:?}");
    assert_eq!(
        states(Kind::RepeatSpawn),
        ["exact X6 E-Impossible"],
        "{stuck:?}"
    );
    assert_eq!(
        states(Kind::SkipDrain),
        ["drains X5 E-Scope", "stops X5 E-Scope"],
        "{stuck:?}"
    );
    assert_eq!(
        states(Kind::ContainAwait),
        ["relays X6 E-Impossible", "stops X6 E-Impossible"],
        "{stuck:?}"
    );
    assert!(
        states(Kind::SwapStatements).contains(&"closes X8 E-Stop".to_string()),
        "{stuck:?}"
    );
}

/// A program with two owners whose sets hold the loans of their members
/// ([TK3]): `shares` spawns a member that reads a vector it borrows shared,
/// `lends` one that writes a vector it borrows exclusively.
const LENDING: &str = r#"
async control reads(xs : &[u32]) ■ { did {n : usize} }
    ⊤ ▷ ■ did {len(xs)}

async control writes(xs : &~[u32]) ■ { did {} }
    ⊤ ▷ xs ← [5]
    ⊤ ▷ ■ did {}

async control shares() ■ { ok {} }
    ⊤ ▷ ~xs : [u32] := [1, 2]
    ⊤ ▷ ~pool : tasks⟨reads⟩ := tasks⟨reads⟩()
    ⊤ ▷ spawn reads(&xs) into pool
    ⊤ ▷ lp : ↻ drain() {
        ⊤ ▷ n : Δ await next(pool) ▸ did {k} │ empty {}
        n.did ▷ ↑ drain()
        n.empty ▷ □ drained {}
    } ▸ drained {}
    ⊤ ▷ ■ ok {}

control runs_shares() ■ { ok {} }
    ⊤ ▷ d : Δ run shares() ▸ ok {}
    d.ok ▷ ■ ok {}

async control lends() ■ { ok {} }
    ⊤ ▷ ~ys : [u32] := [1]
    ⊤ ▷ ~pool : tasks⟨writes⟩ := tasks⟨writes⟩()
    ⊤ ▷ spawn writes(&~ys) into pool
    ⊤ ▷ n : Δ await next(pool) ▸ did {} │ empty {}
    n.did ▷ o : Δ await next(pool) ▸ did {} │ empty {}
    n.did ∧ o.empty ▷ ■ ok {}
    n.did ∧ o.did ▷ ⊥
    n.empty ▷ ⊥

control runs_lends() ■ { ok {} }
    ⊤ ▷ d : Δ run lends() ▸ ok {}
    d.ok ▷ ■ ok {}
"#;

/// A set into which `&p` or `&~p` was spawned holds the borrow, as a name
/// bound to it does, and the mutants of the borrows reach it ([TK3]): a
/// borrow of `p` in the other mode, or an access of `p`, before a statement
/// that mentions the set ends the borrow of the member, and the member is
/// stuck where it uses it after (X4 [B1]). The checker rejects every mutant
/// with a stuck run. A set is borrowed by no mutant, since it is used for
/// as long as it is available.
#[test]
fn mutations_of_the_loans_of_a_set_are_stuck_and_rejected() {
    use std::collections::BTreeMap;
    use villanelle_v2::mutate::Mutant;

    let tree = text::parse(LENDING).expect("the program reads");
    let program = resolve::resolve(&tree).expect("the program resolves");
    assert!(
        villanelle_v2::check::check(&program).is_ok(),
        "the checker accepts the program"
    );
    let config = Config::default();
    let runs: Vec<(String, Vec<villanelle_v2::oracle::Value>)> = ["runs_shares", "runs_lends"]
        .into_iter()
        .map(|entry| (entry.to_string(), Vec::new()))
        .collect();
    let whole = Mutant {
        kind: Kind::AccessLent,
        control: String::new(),
        detail: String::new(),
        program: tree.clone(),
    };
    assert!(
        matches!(classify(&whole, &runs, 1, &config), Class::Unstuck),
        "a run of the program is stuck"
    );
    let mut stuck: BTreeMap<Kind, Vec<String>> = BTreeMap::new();
    let mut made: BTreeMap<Kind, Vec<String>> = BTreeMap::new();
    for mutant in mutate(&tree) {
        let named = format!("{} {}", mutant.control, mutant.detail);
        made.entry(mutant.kind).or_default().push(named.clone());
        let Class::Stuck(state) = classify(&mutant, &runs, 1, &config) else {
            continue;
        };
        stuck
            .entry(mutant.kind)
            .or_default()
            .push(format!("{named}: X{} {}", state.state, state.clause));
        let resolved = resolve::resolve(&mutant.program).expect("it ran");
        assert!(
            villanelle_v2::check::check(&resolved).is_err(),
            "{:?} in `{}` ({}) is stuck (X{} {}: {}) and the checker accepts it:\n{}",
            mutant.kind,
            mutant.control,
            mutant.detail,
            state.state,
            state.clause,
            state.detail,
            mutant.program.print()
        );
    }
    let listed = |kind: Kind| made.get(&kind).cloned().unwrap_or_default();
    let states = |kind: Kind| stuck.get(&kind).cloned().unwrap_or_default();
    assert!(listed(Kind::ExtendBorrow).is_empty(), "{made:?}");
    assert_eq!(
        listed(Kind::ConflictingBorrow),
        [
            "shares `&~xs` before statement 3, which mentions `pool`",
            "lends `&ys` before statement 3, which mentions `pool`",
            "lends `&ys` before statement 4, which mentions `pool`",
        ],
        "{made:?}"
    );
    assert_eq!(
        listed(Kind::AccessLent),
        [
            "shares `xs` before statement 3, which mentions `pool`",
            "lends `ys` before statement 3, which mentions `pool`",
            "lends `ys` before statement 4, which mentions `pool`",
        ],
        "{made:?}"
    );
    // Before statement 4 the member has written and left: nothing uses
    // the borrow after, and the checker refuses the mutant by [L3] alone.
    assert_eq!(
        states(Kind::ConflictingBorrow),
        [
            "shares `&~xs` before statement 3, which mentions `pool`: X4 B1",
            "lends `&ys` before statement 3, which mentions `pool`: X4 B1",
        ],
        "{stuck:?}"
    );
    assert_eq!(
        states(Kind::AccessLent),
        [
            "shares `xs` before statement 3, which mentions `pool`: X4 B1",
            "lends `ys` before statement 3, which mentions `pool`: X4 B1",
        ],
        "{stuck:?}"
    );
    // A second member that borrows `ys` exclusively ends the borrow of the
    // first.
    assert_eq!(
        states(Kind::RepeatSpawn),
        ["lends spawn into `pool` twice at statement 2: X4 B1"],
        "{stuck:?}"
    );
}

/// `vn2 fuzz --slice 4 --native` gives the compiled program the choices that
/// the seeded host made in the oracle's run: the ready task and the waiting
/// operation of each turn and the first turn at which it cancelled the root
/// ([E-Turn], [E-Cancel]). The program of seed 31 has runs whose end depends
/// on the operation that completes and on the turn of the cancellation:
/// without either replayed, some of its compiled runs end otherwise than the
/// oracle's (with the waiting operations left out, a batch of 48 runs gives
/// 13 answers, and with the cancellation left out 5). With them, each of its
/// 192 compiled runs without a capacity, at both widths of `usize` and at
/// `-O0` and `-O2`, ended as the oracle's with its trace and released every
/// allocation. Six of them depended on the ready task of a turn, a member
/// that calls a host with an effect while its owner waits, and with the
/// ready tasks left out those six gave another trace; 20 depended on the
/// waiting operation. Since 3 December 2026 the 48 runs with a capacity
/// are compiled too ([E-Exhaust]), and 12 of the compiled runs end
/// `exhausted`: 288 compiled runs, 568 allocations, 10 that depend on the
/// ready task of a turn and 24 on the waiting operation. Since its hosts
/// draw larger maps (RG17, oracle section 16.45), 50 of the compiled runs
/// are given a map of more than one leaf of the harness and 14 of them one
/// held as a tree, whose leaves and nodes make the allocations 702; every
/// other count is as it was. Since 22 December the harness gives each text
/// in storage of its own (review, RB7), which makes them 1,430: 714 texts
/// that the hosts give, and 14 copies that the program makes of them and
/// that asked for nothing before. Since 23 December the scheduler asks for
/// no list of the operations at a choice of the host (oracle section
/// 16.658), and the 124 choices between two of them in the compiled runs
/// leave 1,306. Needs `clang`.
#[test]
fn compiled_runs_of_a_generated_program_with_tasks_replay_the_hosts_choices() {
    let options = fuzz::Options {
        native: true,
        slice: 4,
        seconds: 60,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign(31, 1, &options);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    assert_eq!(report.accepted, 1);
    assert!(report.cancelled_roots > 0, "the host cancelled no root");
    assert_eq!(report.native_runs, 288);
    assert_eq!(report.native_allocations, 1306);
    assert_eq!(report.native_turn_dependent, 10);
    assert_eq!(report.native_waiting_dependent, 24);
    assert_eq!(report.native_exhausted, 12);
    assert_eq!((report.native_long_maps, report.native_trees), (50, 14));
}

/// RG17 (`docs/v2/review.md`): one program of slice 5 in two binds a copy
/// of a map that its runs may be given long and changes it (inserts, the
/// removal of a key that `entry_at` found, `pop_first`, seeks), and calls a
/// host that takes a map of its type with it
/// (`generate/valid/changes.rs`). The program of seed 3930 copies, in
/// each round of a loop of `c1`, a parameter that 30 of its compiled runs
/// are given as a tree, changes the copy (an insert, the removal of a key
/// that `entry_at` found) and releases it, shown by nothing; the program
/// of seed 869 gives its changed copy to the host `e0`, whose event shows
/// it (its control `c0` is the one it was; since 15 December 2026 a
/// boundary after it reads bytes as text, and the program has 312
/// compiled runs where it had 252, 66 of them given a long map where 40
/// were, and 22 a tree where 18 were). Every compiled run, at both widths
/// and at `-O0` and `-O2`, ends as the oracle's, and the harness checks
/// the shape of each tree that it prints or releases. With the count of
/// entries not kept by an insert, the campaign of seed 3930 gives 2
/// findings, and with a share of leaves that does nothing 2: the check of
/// the shape (`MALFORMED TREE`) sees each. The program of seed 426 stood
/// in its place until 15 December 2026, when it gained cells in the place
/// of its copy (oracle section 16.223), and that of seed 1009 until 17
/// December 2026, when it gained an episode of `await first` before its
/// copy, which it changes under a condition since, and neither break gave
/// a finding in its campaign any more (oracle section 16.239); of the
/// first 10,000 programs, 388 remove a key from a copy of a map, and the
/// campaigns of three of them see both breaks (3930, 4127 and 4343), of
/// which 3930 alone has no cell, promise or form, whose generators may
/// change its program again. Needs `clang`.
#[test]
fn generated_runs_change_copies_of_maps_that_are_trees_rg17() {
    let options = fuzz::Options {
        native: true,
        slice: 5,
        seconds: 60,
        ..fuzz::Options::default()
    };
    for (seed, runs, long, trees) in [(3930, 372, 54, 30), (869, 312, 66, 22)] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        assert_eq!(
            (
                report.native_runs,
                report.native_long_maps,
                report.native_trees
            ),
            (runs, long, trees),
            "seed {seed}"
        );
    }
    let changes = fuzz::program_in(3930, 5).print();
    assert!(
        changes.contains("~v8 : u16 ⇀ u16 := clone(p2)")
            && changes.contains("Δ insert(&~v8, x6, ")
            && changes.contains("Δ entry_at(&v8, len(v8) ÷ 3)")
            && changes.contains("Δ remove(&~v8, &v15)"),
        "{changes}"
    );
    let shown = fuzz::program_in(869, 5).print();
    assert!(
        shown.contains("~v20 : string ⇀ u16 := clone(v8)") && shown.contains("Δ e0(v19, &~v20)"),
        "{shown}"
    );
}

/// Supply the generated tree reader with two-level trees. The leaf values
/// identify both choices of child. Each reader follows the same declared
/// child at both levels, and through the seeds all three positions occur.
/// A tree whose leaves hold floats (seed 63, `f64`) is given float leaves of
/// the same values and gives back the float.
#[test]
fn generated_boxed_trees_return_the_selected_leaf() {
    use villanelle_v2::int::Int;
    use villanelle_v2::oracle::Value;
    use villanelle_v2::typed::{Float, Type};

    let mut positions = BTreeSet::new();
    let mut arities = BTreeSet::new();
    let mut leaves = BTreeSet::new();
    for seed in 1..=64 {
        let program = resolve::resolve(&fuzz::program_in(seed, 5)).unwrap();
        let Some((id, variant)) = program
            .variants
            .iter()
            .enumerate()
            .find(|(_, v)| v.name == "branching")
        else {
            continue;
        };
        let arity = variant.constructors[1].fields.len();
        let leaf_ty = variant.constructors[0].fields[0].ty.clone();
        leaves.insert(leaf_ty.to_string());
        let fork = |children| Value::Variant {
            ty: id,
            name: variant.name.clone(),
            constructor: 1,
            constructor_name: "fork".into(),
            fields: children,
        };
        let leaf = |n: usize| Value::Variant {
            ty: id,
            name: variant.name.clone(),
            constructor: 0,
            constructor_name: "leaf".into(),
            fields: vec![match &leaf_ty {
                Type::Float(precision) => Value::Float(*precision, Float::new(n as f64)),
                _ => Value::Int(Int::from_u64(n as u64)),
            }],
        };
        let run = |tree| {
            let mut host = Arithmetic(fuzz::host_of(&program, seed, 5));
            let result = compare(
                &program,
                "read_leaf",
                vec![tree],
                &mut host,
                &Config::default(),
            );
            assert_eq!(result.verdict, Verdict::Same, "seed {seed}");
            let End::Done {
                alternative,
                payload,
            } = result.oracle.end
            else {
                panic!("seed {seed}: {}", result.oracle.end)
            };
            assert_eq!(alternative, "found");
            match (&payload[..], &leaf_ty) {
                ([Value::Int(n)], Type::Int(_)) => n.to_i128().unwrap(),
                ([Value::Float(precision, x)], Type::Float(expected))
                    if precision == expected && x.value().fract() == 0.0 =>
                {
                    x.value() as i128
                }
                _ => panic!("seed {seed}: {payload:?} for a leaf of {leaf_ty}"),
            }
        };
        let selected = run(fork((0..arity).map(leaf).collect()));
        assert!((0..arity as i128).contains(&selected));
        let tree = fork(
            (0..arity)
                .map(|i| fork((0..arity).map(|j| leaf(10 + 3 * i + j)).collect()))
                .collect(),
        );
        assert_eq!(run(tree), 10 + 4 * selected);
        positions.insert(selected);
        arities.insert(arity);
    }
    assert_eq!(positions, BTreeSet::from([0, 1, 2]));
    assert_eq!(arities, BTreeSet::from([1, 2, 3]));
    assert!(leaves.contains("f64"), "{leaves:?}");
}

/// Phase 5 RC42. All five programs run in the oracle and erased semantics.
/// Seed 3618 exhausted the preliminary integer search. The other four grew
/// diagrams for loop histories or for the obligation of a task set. The
/// programs are kept as text (`tests/kernels/rc42_seed*.core`), since the
/// generator writes others for seeds 3618 and 9622 since 7 December, and
/// each is tried with the entries and hosts that its seed draws. The check
/// of each is bounded by the counts of its search, at twice those of
/// 10 December 2026, which do not depend on the load of the machine; the
/// clock only guards against a check that does not end (review RC42).
#[test]
fn the_five_phase_five_search_findings_are_decided_rc42() {
    let options = fuzz::Options {
        slice: 5,
        seconds: 1800,
        ..fuzz::Options::default()
    };
    // Seed, program, runs, and the theory checks and nodes of diagrams of
    // its check on 10 December 2026.
    for (seed, source, runs, theory_checks, nodes) in [
        (
            2326,
            include_str!("kernels/rc42_seed2326.core"),
            144,
            467,
            1_362_733,
        ),
        (
            3618,
            include_str!("kernels/rc42_seed3618.core"),
            180,
            378,
            90_891,
        ),
        (
            6258,
            include_str!("kernels/rc42_seed6258.core"),
            216,
            648,
            2_498_234,
        ),
        (
            9622,
            include_str!("kernels/rc42_seed9622.core"),
            144,
            647,
            961_372,
        ),
        (
            9760,
            include_str!("kernels/rc42_seed9760.core"),
            216,
            1382,
            4_115_483,
        ),
    ] {
        let mut report = fuzz::Report {
            slice: 5,
            ..fuzz::Report::default()
        };
        fuzz::one_of(seed, text::parse(source).unwrap(), &options, &mut report);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:?}",
            report.findings
        );
        assert_eq!((report.accepted, report.runs), (1, runs), "seed {seed}");
        let work = &report.search;
        assert!(
            work.theory_checks <= 2 * theory_checks && work.nodes <= 2 * nodes,
            "seed {seed}: {} theory checks, {} nodes of diagrams",
            work.theory_checks,
            work.nodes
        );
    }
}

/// Keep the full program behind the smaller RC44 regression. A debug
/// build has more time than the release campaign, and the node bound
/// catches declaration order independent of the speed of the machine.
#[test]
fn the_slice_two_history_timeout_replays_both_interpreters_rc44() {
    let options = fuzz::Options {
        slice: 2,
        seconds: 120,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign(4180, 1, &options);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!((report.programs, report.accepted, report.runs), (1, 1, 4));
    assert!(report.search.nodes < 4_000_000, "{}", report.search);
}

/// A seeded host and an entry draw one map in three with from 3 to 24
/// entries more than before, from a source of their own taken from a copy
/// of theirs (RG17, oracle section 16.45): what they draw after a map is
/// what they drew before, so a run that draws no map, and every value of a
/// run but its maps, is as it was; and some of the maps are longer than a
/// leaf of the native harness, a tree there where their number of entries
/// is odd.
#[test]
fn a_map_draws_its_larger_part_from_a_source_of_its_own_rg17() {
    use villanelle_v2::codegen::{harness_holds_as_tree, harness_passes_a_leaf};
    use villanelle_v2::host::draw_value_in_program;
    use villanelle_v2::oracle::Value;
    use villanelle_v2::typed::{IntType, Type};
    let source = "control f(m : u32 ⇀ u32) ■ { ok {} }\n⊤ ▷ ■ ok {}\n";
    let program = resolve::resolve(&text::parse(source).unwrap()).unwrap();
    let ty = program.controls[0].parameters[0].ty.clone();
    let word = Type::Int(IntType::U32);
    let config = Config::default();
    let (mut long, mut trees) = (0, 0);
    for seed in 0..300 {
        let mut drawn = Rng::new(seed);
        let mut opened = 0;
        let value = draw_value_in_program(&program, &mut drawn, &ty, &[], &config, &mut opened)
            .expect("a map of words is drawn");
        // The draw of before on the same source: up to two keys and values.
        let mut before = Rng::new(seed);
        let len = before.below(3);
        for _ in 0..2 * len {
            draw_value_in_program(&program, &mut before, &word, &[], &config, &mut opened);
        }
        assert_eq!(drawn.word(), before.word(), "seed {seed}");
        let Value::Map(entries) = value else {
            panic!("seed {seed}: no map");
        };
        long += usize::from(harness_passes_a_leaf(entries.len()));
        trees += usize::from(harness_holds_as_tree(entries.len()));
    }
    assert_eq!((long, trees), (100, 59));
}

/// RG23: an operation of the host that may fault does now and then in the
/// runs of a campaign. Without that no run showed what follows such a
/// fault: the boundary that takes it, the releases on the way, and the end
/// of the run where nothing takes it.
#[test]
fn an_operation_of_the_host_faults_in_the_campaigns_rg23() {
    std::thread::scope(|scope| {
        for (slice, at_least) in [(2, 10), (3, 2), (4, 80), (5, 50)] {
            scope.spawn(move || {
                let options = fuzz::Options {
                    slice,
                    ..fuzz::Options::default()
                };
                let report = fuzz::campaign_without_checker(1, 60, &options);
                assert!(report.findings.is_empty(), "{:#?}", report.findings);
                assert!(
                    report.host_faults >= at_least,
                    "slice {slice}: {}",
                    report.host_faults
                );
            });
        }
    });
}

/// RG23 for compiled code: each run with a fault of the host ends as the
/// oracle's, at both widths of `usize`, at `-O0` and at `-O2`. In the
/// program of slice 2 a boundary takes seven of its eight faults, and in the
/// others each fault leaves the entry. Needs `clang`.
#[test]
fn an_operation_of_the_host_faults_in_the_compiled_runs_rg23() {
    std::thread::scope(|scope| {
        for (slice, seed, faults, faulted) in [
            (2, 54, 8, 1),
            (3, 34, 2, 2),
            (4, 29, 11, 11),
            (5, 18, 23, 23),
        ] {
            scope.spawn(move || {
                let options = fuzz::Options {
                    native: true,
                    slice,
                    seconds: 60,
                    ..fuzz::Options::default()
                };
                let report = fuzz::campaign(seed, 1, &options);
                assert!(report.findings.is_empty(), "{:#?}", report.findings);
                assert_eq!(report.accepted, 1);
                assert_eq!((report.host_faults, report.faulted), (faults, faulted));
                assert_eq!(report.native_host_faults, 2 * faults, "slice {slice}");
            });
        }
    });
}
