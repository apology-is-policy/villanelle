//! Policies on generated programs (`fuzz/policies.rs`; sections 6.13 and 7.9
//! of `docs/v2/core.md`). The oracle says which policies the runs break, and
//! the checker has to refuse each of those.

use std::thread;
use villanelle_v2::fuzz::{self, PolicyCounts};

fn campaign(slice: u8, first: u64, count: u64) -> PolicyCounts {
    let options = fuzz::Options {
        slice,
        seconds: 60,
        policies: true,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign(first, count, &options);
    let first = report.findings.first();
    let shown = first.map(|one| {
        format!(
            "seed {} {}: {}\n{}",
            one.seed, one.kind, one.detail, one.program
        )
    });
    assert!(
        shown.is_none(),
        "slice {slice}: {}",
        shown.unwrap_or_default()
    );
    // Nothing else is tried.
    assert_eq!((report.programs, report.runs), (0, 0));
    report.policies
}

/// No policy that a run breaks is accepted, in the programs of any slice, and
/// the certificate of each accepted one is valid. There are enough of both,
/// and of each thing that a table can have.
#[test]
fn the_checker_refuses_each_policy_that_a_run_breaks() {
    let slices = [1, 2, 3, 4, 5].map(|slice| thread::spawn(move || campaign(slice, 1, 12)));
    let all = slices.map(|slice| slice.join().expect("no finding"));
    let sum = |of: fn(&PolicyCounts) -> u64| all.iter().map(of).sum::<u64>();
    assert_eq!(sum(|counts| counts.limited), 0);
    let least: [(&str, u64, u64); 9] = [
        ("broken by a run", sum(|counts| counts.broken), 60),
        ("accepted", sum(|counts| counts.accepted_forbidding), 80),
        (
            "accepted when weakened",
            sum(|counts| counts.last_accepted),
            20,
        ),
        (
            "refused though no run breaks it",
            sum(|counts| counts.refused),
            10,
        ),
        ("bodies entered", sum(|counts| counts.entered), 20),
        ("silent bodies", sum(|counts| counts.silent), 8),
        ("loops", sum(|counts| counts.loops), 40),
        ("lexical boundaries", sum(|counts| counts.boundaries), 20),
        ("runs", sum(|counts| counts.runs), 10_000),
    ];
    for (what, count, least) in least {
        println!("{what}: {count}");
        assert!(count >= least, "{what}: {count}\n{all:#?}");
    }
}

/// The host of these runs faults now and then where an operation may, and a
/// line `fault → ⊥` is broken by that alone in the first program.
#[test]
fn a_fault_of_the_host_breaks_a_policy() {
    for (slice, seed) in [(3, 34), (4, 27), (2, 54)] {
        let counts = campaign(slice, seed, 1);
        assert!(counts.host_faults >= 10, "{counts:#?}");
        let broken = counts.broken + counts.refused_broken;
        assert!(broken >= 3, "{counts:#?}");
        assert_eq!(counts.refused, counts.refused_broken, "{counts:#?}");
    }
}

/// Policies of controls that spawn, where what other tasks do in their turns is
/// a step ([PL5]): some that runs break, each refused, and some accepted.
#[test]
fn a_policy_is_held_among_other_tasks() {
    let seeds = [(4, 31), (4, 73), (5, 5), (5, 74)];
    let all = seeds.map(|(slice, seed)| thread::spawn(move || campaign(slice, seed, 1)));
    for counts in all.map(|counts| counts.join().expect("no finding")) {
        assert_eq!((counts.spawning, counts.limited), (1, 0), "{counts:#?}");
        assert!(counts.broken >= 3, "{counts:#?}");
        assert!(counts.accepted_among_others >= 2, "{counts:#?}");
        assert!(counts.turns >= 9, "{counts:#?}");
    }
}

/// A policy of a program is a function of the seed.
#[test]
fn one_seed_gives_one_policy() {
    assert_eq!(campaign(2, 1, 2), campaign(2, 1, 2));
}

/// A policy is weakened where a run breaks it by a line `uses ε → ⊥` that stands
/// for an operation without a line of its own (the first two), and where an
/// instance of a control with callable parameters does it.
#[test]
fn a_policy_is_weakened_by_what_the_oracle_names() {
    for (slice, seed) in [(2, 724), (3, 92), (5, 128), (5, 159)] {
        let counts = campaign(slice, seed, 1);
        assert_eq!(counts.programs, 1);
        assert_eq!(counts.last_accepted + counts.last_refused, 1, "seed {seed}");
    }
}
