//! The audit of accepted mutants that the exit of phase 3 asks for (the
//! plan, phase 3; `docs/v2/review.md`, section 3). The author set the rate
//! on 2 December 2026: every mutant for which a run of the oracle is stuck is
//! rejected, and 100 accepted mutants of each slice, drawn at random from its
//! standing campaign, are each explained as still valid, as equivalent to
//! the program, or as a gap of the checker, which becomes a finding.
//!
//! `vn2 audit --slice N` draws the sample (`villanelle_v2::audit`), and
//! `tests/audit/sliceN.txt` holds an explanation of each mutant it drew, one
//! line each:
//!
//! ```text
//! seed 6, mutant 41, DropGuard in `c0`: equivalent. The reason …
//! ```
//!
//! This test holds each line to the mutant it names, so that a change to the
//! generator or to the mutations, which gives other mutants, asks for the
//! audit to be made again.

use villanelle_v2::{fuzz, mutate};

/// The classes of an explanation.
const CLASSES: &[&str] = &["valid", "equivalent", "gap"];

/// An explained mutant: its seed, its index among the mutants of its
/// program, its kind, the control it changes, its class and the reason.
struct Explained {
    seed: u64,
    index: usize,
    kind: String,
    control: String,
    class: String,
    reason: String,
}

fn parse(line: &str) -> Result<Explained, String> {
    let wrong = || format!("not an explanation: {line}");
    let rest = line.strip_prefix("seed ").ok_or_else(wrong)?;
    let (seed, rest) = rest.split_once(", mutant ").ok_or_else(wrong)?;
    let (index, rest) = rest.split_once(", ").ok_or_else(wrong)?;
    let (kind, rest) = rest.split_once(" in `").ok_or_else(wrong)?;
    let (control, rest) = rest.split_once("`: ").ok_or_else(wrong)?;
    let (class, reason) = rest.split_once(". ").ok_or_else(wrong)?;
    Ok(Explained {
        seed: seed.parse().map_err(|_| wrong())?,
        index: index.parse().map_err(|_| wrong())?,
        kind: kind.to_string(),
        control: control.to_string(),
        class: class.to_string(),
        reason: reason.to_string(),
    })
}

/// The explanations of the sample of `slice`, held to the mutants they name.
fn audited(slice: u8) -> Vec<Explained> {
    let path = format!("tests/audit/slice{slice}.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let explained: Vec<Explained> = text
        .lines()
        .filter(|line| line.starts_with("seed "))
        .map(|line| parse(line).unwrap_or_else(|error| panic!("{path}: {error}")))
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    for entry in &explained {
        let at = format!("{path}: seed {}, mutant {}", entry.seed, entry.index);
        assert!(seen.insert((entry.seed, entry.index)), "{at}: twice");
        assert!(
            CLASSES.contains(&entry.class.as_str()),
            "{at}: class `{}`",
            entry.class
        );
        assert!(entry.reason.len() >= 20, "{at}: no reason given");
        let mutants = mutate::mutate(&fuzz::program_in(entry.seed, slice));
        let mutant = mutants
            .get(entry.index)
            .unwrap_or_else(|| panic!("{at}: the program has {} mutants", mutants.len()));
        assert_eq!(
            format!("{:?}", mutant.kind),
            entry.kind,
            "{at}: another mutant"
        );
        assert_eq!(mutant.control, entry.control, "{at}: another mutant");
    }
    explained
}

/// Each slice's sample has 100 explained mutants, each the mutant its line
/// names, and no gap of the checker is left without its finding.
#[test]
fn a_hundred_accepted_mutants_of_each_slice_are_explained_one_by_one() {
    for slice in 1..=4u8 {
        let explained = audited(slice);
        assert_eq!(explained.len(), 100, "slice {slice}");
        for entry in &explained {
            if entry.class == "gap" {
                assert!(
                    entry.reason.contains("RC"),
                    "slice {slice}, seed {}, mutant {}: a gap names its finding",
                    entry.seed,
                    entry.index
                );
            }
        }
    }
}

/// The sample is the draw of `vn2 audit`: the first mutants that a draw of
/// slice 1 keeps are among those explained, and each is one that `resolve`
/// reads and the checker accepts.
#[test]
fn the_explained_mutants_are_those_the_audit_draws() {
    let explained = audited(1);
    let effort = villanelle_v2::audit::Effort {
        entries: 2,
        hosts: 1,
        fuel: 20_000,
        seconds: 60,
    };
    let drawn = villanelle_v2::audit::sample(1, 25, 3, 1, effort);
    assert_eq!(drawn.sample.len(), 3);
    assert!(drawn.gaps.is_empty(), "{:?}", drawn.gaps);
    for sampled in &drawn.sample {
        assert!(
            explained
                .iter()
                .any(|entry| (entry.seed, entry.index) == (sampled.seed, sampled.index)),
            "seed {}, mutant {} is not explained",
            sampled.seed,
            sampled.index
        );
        assert_eq!(
            fuzz::checker(&sampled.mutant, 60),
            fuzz::Checked::Accepted,
            "seed {}, mutant {}",
            sampled.seed,
            sampled.index
        );
    }
}
