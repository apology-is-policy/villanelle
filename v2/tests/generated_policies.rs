//! Policies on generated programs (`fuzz/policies.rs`; sections 6.13 and 7.9
//! of `docs/v2/core.md`). The oracle says which policies the runs break, and
//! the checker has to refuse each of those.

use std::collections::BTreeSet;
use std::thread;
use villanelle_v2::fuzz::{self, Policies, PolicyCounts, Report};

/// The policies of controls in some programs of a slice.
fn campaign(slice: u8, first: u64, count: u64) -> PolicyCounts {
    report(Policies::OfSlice, slice, first, count).policies
}

fn report(policies: Policies, slice: u8, first: u64, count: u64) -> Report {
    let options = fuzz::Options {
        slice,
        seconds: 60,
        policies,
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
    report
}

/// What is counted, how, and the least that it has to be.
type Least<'a> = (&'a str, fn(&PolicyCounts) -> u64, u64);

fn at_least(all: &[PolicyCounts], least: &[Least]) {
    for counts in all {
        assert_eq!(counts.limited, 0, "{counts:#?}");
    }
    for (what, of, least) in least {
        let count = all.iter().map(of).sum::<u64>();
        println!("{what}: {count}");
        assert!(count >= *least, "{what}: {count}\n{all:#?}");
    }
}

/// No policy that a run breaks is accepted, in the programs of any slice, and
/// the certificate of each accepted one is valid. There are enough of both,
/// and of each thing that a table can have.
#[test]
fn the_checker_refuses_each_policy_that_a_run_breaks() {
    let campaign = |slice| report(Policies::OfSlice, slice, 1, 12);
    let slices = [1, 2, 3, 4, 5].map(|slice| thread::spawn(move || campaign(slice)));
    let all = slices.map(|slice| slice.join().expect("no finding"));
    let of_controls = all.each_ref().map(|report| report.policies);
    let of_resources = all.each_ref().map(|report| report.kept_policies);
    at_least(
        &of_controls,
        &[
            ("broken by a run", |of| of.broken, 60),
            ("accepted", |of| of.accepted_forbidding, 80),
            ("accepted when weakened", |of| of.last_accepted, 20),
            ("refused though no run breaks it", |of| of.refused, 10),
            ("bodies entered", |of| of.entered, 20),
            ("silent bodies", |of| of.silent, 8),
            ("loops", |of| of.loops, 40),
            ("lexical boundaries", |of| of.boundaries, 20),
            ("runs", |of| of.runs, 10_000),
        ],
    );
    at_least(
        &of_resources,
        &[
            ("of resources, broken by a run", |of| of.broken, 3),
            ("accepted", |of| of.accepted_forbidding, 15),
        ],
    );
}

/// The same of the policies that `link` keeps in the programs that are made of
/// what can be done with one ([PL7]), without tasks and with them.
#[test]
fn the_checker_refuses_each_policy_of_a_link_that_a_run_breaks() {
    // Small programs that have together all that a table can have.
    let seeds = [
        (2, 22),
        (2, 67),
        (2, 87),
        (2, 121),
        (2, 137),
        (4, 9),
        (4, 42),
        (4, 97),
    ];
    let campaign = |(slice, seed)| report(Policies::OfLinks, slice, seed, 1);
    let seeds = seeds.map(|seed| thread::spawn(move || campaign(seed)));
    let all = seeds.map(|seed| seed.join().expect("no finding"));
    at_least(
        &all.map(|report| report.link_policies),
        &[
            ("of links, broken by a run", |of| of.broken, 15),
            ("accepted", |of| of.accepted_forbidding, 10),
            ("accepted when weakened", |of| of.last_accepted, 3),
            ("accepted beside tasks", |of| of.accepted_with_tasks, 6),
            ("refused though no run breaks it", |of| of.refused, 6),
            (
                "refused for what a control stores",
                |of| of.refused_stored,
                2,
            ),
            ("beginnings", |of| of.entered, 50),
            ("loops", |of| of.loops, 50),
            ("lexical boundaries", |of| of.boundaries, 20),
            ("states of stores", |of| of.stores, 13),
            ("states of stops", |of| of.stops, 6),
            ("states that a boundary keeps", |of| of.kept, 3),
            ("exits behind a borrow", |of| of.behind, 25),
            ("exits in a payload", |of| of.payloads, 10),
        ],
    );
}

/// The host of these runs faults now and then where an operation may, and a
/// line `fault → ⊥` is broken by that alone in the first program.
#[test]
fn a_fault_of_the_host_breaks_a_policy() {
    for (slice, seed) in [(4, 115), (4, 27), (2, 54)] {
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
    let of_links = || report(Policies::OfLinks, 4, 56, 1).link_policies;
    assert_eq!(of_links(), of_links());
}

/// The programs about links are other ones for each seed and slice. Drawn from
/// a mix of the two numbers alone, those of a slice came again in the next.
#[test]
fn each_slice_has_its_own_programs_about_links() {
    let of_slice = |slice| (1..=500).filter_map(move |seed| fuzz::link_source(seed, slice));
    let all: BTreeSet<String> = (1..=5).flat_map(of_slice).collect();
    assert_eq!(all.len(), 2_000);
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
