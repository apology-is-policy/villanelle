//! Generic code in the campaigns of slice 5 (`src/fuzz/generics.rs`, oracle
//! sections 16.645 and 16.665): a control written once for a type of which it
//! knows a trait and perhaps the kind, used at several types, with what a
//! model on plain numbers says of every run.

use villanelle_v2::fuzz;

fn options(mutants: bool, native: bool) -> fuzz::Options {
    fuzz::Options {
        slice: 5,
        seconds: 60,
        mutants,
        native,
        ..fuzz::Options::default()
    }
}

/// How the trait of a generated program bounds the item type: not at all, by
/// `drop` and by `copy`.
const BOUNDS: [&str; 3] = [
    "│ type item\n",
    "│ type item: drop\n",
    "│ type item: copy\n",
];

/// One seed in eight has a generic program, half of them name a kind in their
/// bound, and those of the first 900 seeds reach every step that the
/// generator can write under each bound, a loop in a loop included.
#[test]
fn generated_generic_code_reaches_every_step() {
    let sources: Vec<String> = (1..=900)
        .filter_map(|seed| fuzz::generic_source(seed, 1000))
        .collect();
    let steps = [
        "    ■ done",
        "had",
        "last(~",
        "trade(",
        ".swap(",
        ".slide(",
        "turn(",
        "pairs(",
        "sift",
        ".split_off(",
        "∀ x",
        "peek(",
        "→ ■ done",
        "again",
        "║ ║ ",
        "} │ empty\n",
        "] ← x",
        " ← []\n",
        "run post(",
        ".push(a[",
        "fill(~",
        "clone(",
        "chosen(",
    ];
    let counts = BOUNDS.map(|bound| {
        let with = |step: &str| {
            let of_bound = sources.iter().filter(|source| source.contains(bound));
            let work = of_bound.map(|source| {
                let body = source.split("control work<r: judge>").nth(1).expect("work");
                body.split("╵\n").next().expect("its body")
            });
            work.filter(|body| body.contains(step)).count()
        };
        steps.map(with)
    });
    assert_eq!(sources.len(), 105);
    // Each step at each bound that allows it, and at no other.
    assert_eq!(
        counts,
        [
            [
                53, 34, 21, 21, 22, 19, 21, 19, 19, 20, 22, 22, 27, 19, 13, 0, 0, 0, 0, 0, 0, 0, 0
            ],
            [
                31, 25, 10, 13, 8, 7, 8, 9, 8, 10, 10, 8, 9, 12, 5, 14, 11, 15, 9, 0, 0, 0, 0
            ],
            [
                21, 18, 10, 4, 5, 7, 2, 1, 5, 5, 6, 8, 3, 5, 3, 1, 6, 4, 3, 3, 5, 3, 6
            ]
        ]
    );
}

/// The programs give the model's answer at every type, in both interpreters
/// and in compiled code, and the checker accepts them once for all types and
/// at each.
#[test]
fn generated_generic_code_gives_one_answer_at_every_type() {
    let report = fuzz::generic_campaign(1, 80, &options(false, true));
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    let counts = &report.generics;
    let programs = (counts.programs, counts.bounded);
    assert_eq!(programs, (11, 5));
    assert_eq!((counts.runs, counts.native_runs), (408, 816));
}

/// What the checker accepts at abstract types it accepts at each use, and no
/// run of it is stuck at any type; the mutants that it refuses have stuck
/// runs among them; and a mutant accepted at the abstract types gives the
/// same answer at every type (a free theorem of [U24]).
fn mutants_of(first: u64, count: u64) -> fuzz::GenericCounts {
    let report = fuzz::generic_campaign(first, count, &options(true, false));
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    assert_eq!(report.generics.limited, 0);
    report.generics
}

#[test]
fn a_mutant_accepted_at_abstract_types_runs_the_same_at_every_type_u24() {
    let counts = mutants_of(1, 40);
    assert_eq!((counts.programs, counts.bounded), (6, 3));
    assert_eq!((counts.mutants, counts.unread), (50, 18));
    assert_eq!((counts.rejected, counts.rejected_stuck), (15, 13));
    assert_eq!((counts.accepted, counts.accepted_differ), (17, 2));
}

#[test]
fn a_mutant_under_a_bound_runs_the_same_at_every_type_u29() {
    let counts = mutants_of(41, 40);
    assert_eq!((counts.programs, counts.bounded), (5, 2));
    assert_eq!((counts.mutants, counts.unread), (33, 14));
    assert_eq!((counts.rejected, counts.rejected_stuck), (9, 7));
    assert_eq!((counts.accepted, counts.accepted_differ), (10, 1));
}

/// A use at a type of a larger kind than the bound takes is refused. Under a
/// weaker bound a program is refused where a step needs the bound, by the
/// reader or by the checker, and most of those that the checker refuses have
/// a stuck run at a type of the larger kind. It is accepted where no run gets
/// to such a step or none is there, and then it runs as before.
fn bounds_of(first: u64, count: u64) -> fuzz::GenericCounts {
    let report = fuzz::generic_bounds(first, count, &options(true, false));
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    assert_eq!(report.generics.limited, 0);
    report.generics
}

#[test]
fn generated_code_needs_the_bound_that_its_steps_need_u29() {
    let counts = bounds_of(1, 200);
    assert_eq!((counts.programs, counts.bounded), (26, 10));
    assert_eq!((counts.larger, counts.weaker), (25, 15));
    assert_eq!((counts.weaker_rejected, counts.weaker_stuck), (9, 8));
    assert_eq!((counts.weaker_unread, counts.weaker_unreached), (3, 1));
    assert_eq!(counts.weaker_accepted, 2);
}

#[test]
fn more_generated_code_needs_the_bound_that_its_steps_need_u29() {
    let counts = bounds_of(201, 200);
    assert_eq!((counts.programs, counts.bounded), (23, 10));
    assert_eq!((counts.larger, counts.weaker), (16, 12));
    assert_eq!((counts.weaker_rejected, counts.weaker_stuck), (10, 9));
    assert_eq!((counts.weaker_unread, counts.weaker_unreached), (1, 0));
    assert_eq!(counts.weaker_accepted, 1);
}
