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
//! This test holds each line to the mutant it names, and to the mutants that
//! the draw tried, so that a change to the generator or to the mutations,
//! which gives other mutants, asks for the audit to be made again where it
//! changes them.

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
    for slice in 1..=5u8 {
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

/// The audit compares a mutant with its program on what their runs leave
/// behind the borrows among the arguments of an entry, and says how many
/// runs are lent a place (RG21; oracle section 16.226). The first mutants
/// that a draw of slice 3 keeps have such runs, and none leaves another
/// value than the program's run; a draw of slice 1, whose programs have no
/// borrow, says nothing of it.
#[test]
fn the_audit_says_what_the_runs_of_its_mutants_leave() {
    let effort = villanelle_v2::audit::Effort {
        entries: 2,
        hosts: 1,
        fuel: 20_000,
        seconds: 60,
    };
    let drawn = villanelle_v2::audit::sample(3, 40, 4, 1, effort);
    assert_eq!(drawn.sample.len(), 4);
    assert!(drawn.gaps.is_empty(), "{:?}", drawn.gaps);
    assert_eq!(
        drawn.lent_runs().as_deref(),
        Some(
            "of the 30 runs of the kept mutants, 8 end `done` or `faulted` with a borrow among the arguments of their entry; 0 of them leave another value behind one than the program's run, and 0 of those have the end and the events of the program's run"
        )
    );
    let explained = audited(3);
    for sampled in &drawn.sample {
        assert!(
            explained
                .iter()
                .any(|entry| (entry.seed, entry.index) == (sampled.seed, sampled.index)),
            "seed {}, mutant {} is not explained",
            sampled.seed,
            sampled.index
        );
        assert_eq!(sampled.leave_alone, 0, "{}", sampled.show());
    }
    let without = villanelle_v2::audit::sample(1, 25, 2, 1, effort);
    assert_eq!(without.sample.len(), 2);
    assert_eq!(without.lent_runs(), None);
}

/// `vn2 audit` prints that line after the line of the draw, where a run of
/// a kept mutant is lent a place, and does not where none is.
#[test]
fn the_command_prints_what_the_runs_of_its_mutants_leave() {
    let printed = |slice: &str| -> Vec<String> {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_vn2"))
            .args(["audit", "--slice", slice, "--count", "4"])
            .output()
            .expect("vn2 runs");
        assert!(
            ran.status.success(),
            "{}",
            String::from_utf8_lossy(&ran.stderr)
        );
        String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    };
    let with = printed("3");
    let drawn = villanelle_v2::audit::sample(3, 40, 4, 1, Default::default());
    let line = drawn.lent_runs().expect("a run of slice 3 is lent a place");
    let draw = with
        .iter()
        .position(|printed| printed.starts_with("slice 3, seeds 1 to 40, draw 1: 4 accepted"))
        .expect("the line of the draw");
    assert_eq!(with.get(draw + 1), Some(&line), "{with:#?}");
    assert_eq!(with.iter().filter(|printed| **printed == line).count(), 1);
    let without = printed("1");
    assert!(
        without
            .iter()
            .any(|printed| printed.starts_with("slice 1, seeds 1 to 25, draw 1: 4 accepted")),
        "{without:#?}"
    );
    assert!(
        !without
            .iter()
            .any(|printed| printed.contains("of the kept mutants")),
        "{without:#?}"
    );
}

/// The seeds and the number of draws that the head of the sample of `slice`
/// gives: "(seeds 1 to S, draw 1): D draws".
fn drawn_from(slice: u8) -> (u64, usize) {
    let path = format!("tests/audit/slice{slice}.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let head: String = text
        .lines()
        .take_while(|line| line.starts_with('┄'))
        .map(|line| line.trim_start_matches('┄').trim())
        .collect::<Vec<_>>()
        .join(" ");
    let number = |after: &str, before: &str| -> u64 {
        let start = head
            .find(after)
            .unwrap_or_else(|| panic!("{path}: no `{after}`"))
            + after.len();
        let end = start
            + head[start..]
                .find(before)
                .unwrap_or_else(|| panic!("{path}: no `{before}`"));
        head[start..end]
            .replace(',', "")
            .parse()
            .unwrap_or_else(|_| panic!("{path}: `{}`", &head[start..end]))
    };
    (
        number("(seeds 1 to ", ","),
        number("draw 1): ", " draws") as usize,
    )
}

/// Each explained mutant is among the mutants that its draw tried, the first
/// of its order as many as the head says it drew; so a change to the
/// generator that changes the program of an explained mutant, whose key then
/// changes, or that puts other mutants before it, asks for that part of the
/// audit to be made again.
#[test]
fn each_explained_mutant_is_among_those_its_draw_tried() {
    for slice in 1..=5u8 {
        let (seeds, draws) = drawn_from(slice);
        let tried: std::collections::BTreeSet<(u64, usize)> =
            villanelle_v2::audit::order(slice, seeds, 1)
                .into_iter()
                .take(draws)
                .collect();
        for entry in audited(slice) {
            assert!(
                tried.contains(&(entry.seed, entry.index)),
                "slice {slice}, seed {}, mutant {}: not among the {draws} mutants that the draw tried",
                entry.seed,
                entry.index
            );
        }
    }
}

/// The program that seed 27 of slice 5 gave until 15 December 2026, when the
/// generator began writing byte views and gave the seed another (oracle
/// section 16.217). Its mutant 336 was in the sample until then, explained
/// as equivalent with an [E-Exhaust] sentence.
const UNUSED_VECTOR: &str = include_str!("audit/unused_vector.core");

/// The program still returns high, but its private loop payload needs room
/// for two elements in the mutant. Observe its length just before it is
/// discarded.
#[test]
fn the_audit_separates_an_unused_vector_from_its_storage_request() {
    let tree = villanelle_v2::text::parse(UNUSED_VECTOR).unwrap();
    let changed = mutate::mutate(&tree).swap_remove(336);
    assert_eq!(format!("{:?}", changed.kind), "ShiftLiteral");
    assert_eq!(changed.control, "c2");
    assert_eq!(changed.detail, "literal `1` to `0` (expression 19)");
    let binding = "s2.done ▷ v12 : u8 := 4";
    for (source, length) in [(tree.print(), 1), (changed.program.print(), 2)] {
        assert_eq!(source.matches(binding).count(), 1);
        // The checker reasons about a generic iteration. For the length
        // probes, state the initial counter value that this one-pass loop keeps.
        let loop_head = "⊤ ▷ s2 : ↻ l3(~i4 : usize := 0, x5 : u8 := 6) {";
        assert_eq!(source.matches(loop_head).count(), 1);
        let probe = source.replace(loop_head, &format!("{loop_head}\n    ⊢ i4 = 0"));
        let directive = "//! run c2(0, 0) => ";
        for (text, end) in [
            (source.clone(), "done high {}"),
            (
                probe.replace(binding, &format!("s2.done ▷ ⊢ len(v11) = {length}")),
                "done high {}",
            ),
            (
                probe.replace(binding, &format!("s2.done ▷ ⊢ len(v11) = {}", 3 - length)),
                "stuck X7 E-Oblige",
            ),
        ] {
            let report = villanelle_v2::script::check(&format!("{text}\n{directive}{end}\n"));
            assert_eq!(report.runs, 1);
            assert!(report.failures.is_empty(), "{:?}", report.failures);
            match (fuzz::checker(&text, 10), end) {
                (fuzz::Checked::Accepted, "done high {}") => {}
                (fuzz::Checked::Rejected(reason), "stuck X7 E-Oblige")
                    if reason.contains("[P1]") => {}
                (other, _) => panic!("expected {end}, checker returned {other:?}"),
            }
        }
    }

    // The sample holds mutants of the kind: equivalent on ordinary runs, with
    // the storage that only one execution asks for said apart.
    let apart = audited(5)
        .into_iter()
        .filter(|e| e.class == "equivalent" && e.reason.contains("[E-Exhaust]"))
        .count();
    // Fifteen until the draw of 15 December 2026, after the generator began
    // writing cells: five such entries left it and four came in. Fourteen
    // until the draw of 16 December 2026, after it began writing promises:
    // five left it, among them seed 14, mutant 285 below, and none came in.
    // Nine until the draw of 17 December 2026, after it began writing
    // `await first`: three left it (seed 17, mutant 143; seed 25, mutant
    // 285; seed 37, mutant 422) and five came in (seed 17, mutant 97; seed
    // 23, mutant 57; seed 25, mutant 226; seed 32, mutant 578; seed 37,
    // mutant 260). Eleven until the draw of 22 December 2026, after it began
    // writing `swap` and `slide`: two left it (seed 16, mutant 547; seed 37,
    // mutant 260) and three came in (seed 16, mutant 550; seed 37, mutants
    // 279 and 339).
    assert_eq!(apart, 12);
}

/// Seed 14 calls the supplied pure function once more before the same exit.
/// A storage refusal at its sixth call distinguishes the two executions.
/// Its mutant 285 was in the sample until 16 December 2026, when it fell
/// past the end of the draw. The program is kept in a file since the generator
/// gives the seed another one.
const EXTRA_ITERATION: &str = include_str!("audit/extra_iteration.core");

#[test]
fn the_audit_separates_an_extra_iteration_from_its_function_frame() {
    use villanelle_v2::differential::{Verdict, compare};
    use villanelle_v2::host::Script;
    use villanelle_v2::oracle::FrameRefusal;
    use villanelle_v2::{check, script};

    let tree = villanelle_v2::text::parse(EXTRA_ITERATION).unwrap();
    let mutant = mutate::mutate(&tree).swap_remove(285);
    let wrapper = "control probe() ■ {good {} │ miss {}} uses io, net
⊤ ▷ input : [bool] := [true]
⊤ ▷ d : Δ c0(0, 0, &input, z ↦ identity(z)) ▸ low {} │ hit {v}
d.hit ▷ ■ good {}
d.low ▷ ■ miss {}
//! run probe() with [e1 -> none {rs0#1, \"\"}; k0 -> done] => done good {}
";
    for (body, refused_end) in [
        (tree.print(), "exhausted"),
        (mutant.program.print(), "done good {}"),
    ] {
        let source = format!("function identity(x : i64) : i64 := x\n\n{body}\n{wrapper}");
        let (program, specs) = script::native_runs(&source).expect("a typed call and its answers");
        check::check(&program)
            .expect("accepted")
            .revalidate()
            .expect("certificates replay");
        let [spec] = specs.as_slice() else {
            panic!("one run")
        };
        for (refusal, expected) in [(None, "done good {}"), (Some(5), refused_end)] {
            let mut config = spec.config(64);
            config.frame_refusal = refusal.map(|after| FrameRefusal {
                callee: "identity".into(),
                after,
            });
            let mut host = Script {
                answers: spec.answers.iter().cloned().collect(),
            };
            let result = compare(&program, "probe", vec![], &mut host, &config);
            assert_eq!(result.verdict, Verdict::Same);
            assert_eq!(result.oracle.end.to_string(), expected);
        }
    }
}

#[test]
fn the_redrawn_seed_29_mutant_changes_a_public_alternative() {
    let tree = fuzz::program_in(29, 5);
    let mutant = mutate::mutate(&tree).swap_remove(203);
    for (body, end) in [(tree.print(), "some"), (mutant.program.print(), "miss")] {
        let source = format!("{body}\n//! check\n//! run j1(7) => done {end} {{}} trace []\n");
        let report = villanelle_v2::script::check(&source);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (1, 1));
    }
}
