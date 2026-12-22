//! Generic code in the campaigns of slice 5 (`src/fuzz/generics.rs`, oracle
//! section 16.644): a control written once for a type it does not know, used
//! at five types, with what a model on plain numbers says of every run.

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

/// One seed in eight has a generic program, and those of the first 900 seeds
/// reach every step that the generator can write, a loop in a loop included.
#[test]
fn generated_generic_code_reaches_every_step() {
    let sources: Vec<String> = (1..=900)
        .filter_map(|seed| fuzz::generic_source(seed, 1000))
        .collect();
    let with = |text: &str| {
        let work = |source: &&String| {
            let body = source.split("control work<r: judge>").nth(1).expect("work");
            body.split("╵\n").next().expect("its body").contains(text)
        };
        sources.iter().filter(work).count()
    };
    let steps = [
        ".pop()",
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
    ];
    let counts: Vec<usize> = steps.iter().map(|step| with(step)).collect();
    assert_eq!(
        (sources.len(), counts),
        (
            105,
            vec![38, 45, 41, 45, 39, 40, 41, 38, 42, 48, 38, 51, 43, 26]
        )
    );
}

/// The programs give the model's answer at every type, in both interpreters
/// and in compiled code, and the checker accepts them once for all types and
/// at each.
#[test]
fn generated_generic_code_gives_one_answer_at_every_type() {
    let report = fuzz::generic_campaign(1, 40, &options(false, true));
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    let counts = &report.generics;
    assert_eq!(
        (counts.programs, counts.runs, counts.native_runs),
        (6, 240, 480)
    );
}

/// What the checker accepts at abstract types it accepts at each use, and no
/// run of it is stuck at any type; the mutants that it refuses have stuck
/// runs among them; and a mutant accepted at the abstract types gives the
/// same answer at every type (a free theorem of [U24]). The kind of a type
/// parameter ([T1a]) is held by the hand-written `generics` tests, which
/// fail when it is weakened; no generated program here turns on it.
#[test]
fn a_mutant_accepted_at_abstract_types_runs_the_same_at_every_type_u24() {
    let report = fuzz::generic_campaign(1, 40, &options(true, false));
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    let counts = &report.generics;
    assert_eq!(
        (
            counts.mutants,
            counts.unread,
            counts.rejected,
            counts.rejected_stuck
        ),
        (45, 15, 12, 11)
    );
    assert_eq!(
        (counts.accepted, counts.accepted_differ, counts.limited),
        (18, 5, 0)
    );
}
