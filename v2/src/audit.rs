//! The audit of accepted mutants that the exit of phase 3 asks for (the plan,
//! phase 3; `docs/v2/review.md`, section 3). The rate the author set on
//! 2 December 2026 has two parts: every mutant for which a run of the oracle
//! is stuck is rejected, which the campaigns of `vn2 fuzz --mutants` count,
//! and 100 accepted mutants of each slice, drawn at random from its
//! campaign, are each explained as still valid, as equivalent to the
//! program, or as a gap of the checker. This module draws that sample.
//!
//! A draw is uniform over the mutants of the campaign's programs (seeds 1 to
//! `seeds` of the slice), and keeps a mutant that `resolve` reads and the
//! checker accepts; so the mutants kept are uniform over the accepted ones.
//! It goes through the mutants in the order of a key of each, drawn from the
//! draw, the seed, the mutant's index and the text of its program, so a
//! change to the generator that changes some programs changes only the
//! mutants of those in the sample, and those that theirs put after its end;
//! and a draw over the first seeds of another goes through the mutants of
//! those seeds in the other's order.
//! Each kept mutant is run harder than the campaign runs it: more entries,
//! more hosts and more fuel. A stuck run of an accepted mutant is a gap of
//! the checker, and is reported as one, not kept.

use crate::fuzz::{self, Checked};
use crate::generate::entry_runs;
use crate::mutate::{Kind, mutate};
use crate::oracle::{self, End};
use crate::rng::{Rng, mix};

/// How hard each kept mutant is run: the entries drawn for each width of
/// `usize`, the hosts for each entry, and the fuel of a run. The campaign
/// runs 6 entries, 2 hosts and 20,000 steps.
#[derive(Clone, Copy, Debug)]
pub struct Effort {
    pub entries: usize,
    pub hosts: u64,
    pub fuel: u64,
    /// The time of the checker on one mutant.
    pub seconds: u64,
}

impl Default for Effort {
    fn default() -> Effort {
        Effort {
            entries: 24,
            hosts: 8,
            fuel: 200_000,
            seconds: 10,
        }
    }
}

/// An accepted mutant of the sample: mutant `index` of the program of
/// `seed`, as `mutate` lists them.
#[derive(Clone, Debug)]
pub struct Sampled {
    pub seed: u64,
    pub index: usize,
    pub kind: Kind,
    pub control: String,
    pub detail: String,
    pub program: String,
    pub mutant: String,
    /// The runs tried, none of them stuck.
    pub runs: u64,
    /// The runs that differ from the run of the program with the same
    /// entry, arguments and host: in the end, in the trace, or, where the
    /// run ends `done` or `faulted`, in what it leaves behind the borrows
    /// among its arguments (core, section 6.11).
    pub differ: u64,
    /// The runs that end `done` or `faulted` with a borrow among the
    /// arguments of their entry, and those of them that leave another list
    /// behind those borrows than the program's run does.
    pub lent: u64,
    pub leave_otherwise: u64,
    /// Of the runs that differ, those that differ in what they leave and in
    /// nothing else: a run of the mutant that no end and no event tells
    /// from the program's (RG21).
    pub leave_alone: u64,
}

/// A draw whose checker returned no verdict, with its exact input and diagnostic.
#[derive(Clone, Debug)]
pub struct DrawDiagnostic {
    pub seed: u64,
    pub index: usize,
    pub detail: String,
    pub source: String,
}

/// A draw whose checker reached its counted search limit ([J6]).
pub type Limited = DrawDiagnostic;

/// What a draw found besides the sample.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub sample: Vec<Sampled>,
    /// Draws refused by `resolve`, rejected by the checker, or not answered
    /// in time.
    pub refused: u64,
    pub rejected: u64,
    pub timed_out: u64,
    pub limits: Vec<Limited>,
    /// A checker panic or an internal model or certificate failure.
    pub failures: Vec<DrawDiagnostic>,
    /// Accepted mutants with a stuck run: gaps of the checker.
    pub gaps: Vec<String>,
}

/// A number for the text of a program (FNV-1a), so that the key of a mutant
/// changes with its program.
fn text_key(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The mutants of the programs of seeds 1 to `seeds` of `slice`, each as
/// its seed and its index among the mutants of its program, in the order in
/// which the draw `draw` tries them: that of a key of each, drawn from the
/// draw, the seed, the index and the text of the program.
pub fn order(slice: u8, seeds: u64, draw: u64) -> Vec<(u64, usize)> {
    let mut keyed: Vec<(u64, u64, usize)> = Vec::new();
    for seed in 1..=seeds {
        let tree = fuzz::program_in(seed, slice);
        let text = text_key(&tree.print());
        for at in 0..mutate(&tree).len() {
            let key = mix(&[draw, u64::from(slice), seed, at as u64, text, 0x61756469]);
            keyed.push((key, seed, at));
        }
    }
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, seed, at)| (seed, at)).collect()
}

/// Draws `count` accepted mutants of the programs of seeds 1 to `seeds` of
/// `slice`, with the random source of `draw`.
pub fn sample(slice: u8, seeds: u64, count: usize, draw: u64, effort: Effort) -> Drawn {
    sample_with(
        slice,
        count,
        effort,
        order(slice, seeds, draw),
        |seed| fuzz::program_in(seed, slice),
        fuzz::checker,
    )
}

impl Drawn {
    /// What the runs of the kept mutants leave behind their borrowed
    /// arguments, as `vn2 audit` says it after the sample; nothing where no
    /// run is lent a place (core, section 6.11; RG21).
    pub fn lent_runs(&self) -> Option<String> {
        let total = |count: fn(&Sampled) -> u64| -> u64 { self.sample.iter().map(count).sum() };
        let lent = total(|sampled| sampled.lent);
        (lent > 0).then(|| {
            format!(
                "of the {} runs of the kept mutants, {lent} end `done` or `faulted` with a borrow among the arguments of their entry; {} of them leave another value behind one than the program's run, and {} of those have the end and the events of the program's run",
                total(|sampled| sampled.runs),
                total(|sampled| sampled.leave_otherwise),
                total(|sampled| sampled.leave_alone)
            )
        })
    }
}

fn sample_with(
    slice: u8,
    count: usize,
    effort: Effort,
    candidates: impl IntoIterator<Item = (u64, usize)>,
    program_in: impl Fn(u64) -> crate::syntax::Program,
    mut check: impl FnMut(&str, u64) -> Checked,
) -> Drawn {
    let mut drawn = Drawn::default();
    for (seed, at) in candidates {
        if drawn.sample.len() >= count {
            break;
        }
        let tree = program_in(seed);
        let program = tree.print();
        let original = crate::resolve::resolve(&tree).expect("a generated program resolves");
        let mutant = mutate(&tree).swap_remove(at);
        let source = mutant.program.print();
        let Ok(typed) = crate::resolve::resolve(&mutant.program) else {
            drawn.refused += 1;
            continue;
        };
        let diagnostic = match check(&source, effort.seconds) {
            Checked::Accepted => None,
            Checked::Rejected(_) => {
                drawn.rejected += 1;
                continue;
            }
            Checked::TimedOut => {
                drawn.timed_out += 1;
                continue;
            }
            Checked::Limited(message) => Some((&mut drawn.limits, message)),
            Checked::Defect(message) => Some((&mut drawn.failures, message)),
            Checked::Panicked(message) => {
                Some((&mut drawn.failures, format!("checker panicked: {message}")))
            }
        };
        if let Some((records, message)) = diagnostic {
            records.push(DrawDiagnostic {
                seed,
                index: at,
                detail: format!(
                    "{:?} in `{}` ({}); {message}",
                    mutant.kind, mutant.control, mutant.detail
                ),
                source,
            });
            continue;
        }
        let mut runs = 0;
        let mut differ = 0;
        let mut lent = 0;
        let mut leave_otherwise = 0;
        let mut leave_alone = 0;
        let mut stuck = None;
        let mut runs_rng = Rng::new(mix(&[seed, at as u64, 0x72756e73]));
        'runs: for (bits, config) in fuzz::configs(effort.fuel) {
            for (index, (entry, arguments)) in
                entry_runs(&mut runs_rng, &typed, &config, effort.entries)
                    .into_iter()
                    .enumerate()
            {
                for host_seed in 0..effort.hosts {
                    let host_seed = mix(&[seed, index as u64, host_seed, u64::from(bits), 0x61]);
                    let mut host = crate::host::Arithmetic(fuzz::host_of(&typed, host_seed, slice));
                    let run = oracle::run(&typed, &entry, arguments.clone(), &mut host, &config);
                    runs += 1;
                    let mut host =
                        crate::host::Arithmetic(fuzz::host_of(&original, host_seed, slice));
                    let before =
                        oracle::run(&original, &entry, arguments.clone(), &mut host, &config);
                    // What a run leaves behind the borrows among its
                    // arguments is part of what it shows where a caller
                    // goes on: at `done` and at a fault (core, section
                    // 6.11; RG21).
                    let shown_otherwise =
                        before.end.to_string() != run.end.to_string() || before.trace != run.trace;
                    let is_lent = matches!(run.end, End::Done { .. } | End::Faulted(_))
                        && !run.left.is_empty();
                    let leaves_otherwise = is_lent && before.left != run.left;
                    lent += u64::from(is_lent);
                    leave_otherwise += u64::from(leaves_otherwise);
                    if shown_otherwise || leaves_otherwise {
                        differ += 1;
                    }
                    if leaves_otherwise && !shown_otherwise {
                        leave_alone += 1;
                    }
                    if let End::Stuck(state) = &run.end {
                        stuck = Some(format!(
                            "slice {slice}, seed {seed}, mutant {at} ({:?} in `{}`: {}): `{entry}` stuck X{} {} at {}:{}: {}",
                            mutant.kind,
                            mutant.control,
                            mutant.detail,
                            state.state,
                            state.clause,
                            state.control,
                            state.line,
                            state.detail
                        ));
                        break 'runs;
                    }
                }
            }
        }
        if let Some(gap) = stuck {
            drawn.gaps.push(gap);
            continue;
        }
        drawn.sample.push(Sampled {
            seed,
            index: at,
            kind: mutant.kind,
            control: mutant.control,
            detail: mutant.detail,
            program,
            mutant: source,
            runs,
            differ,
            lent,
            leave_otherwise,
            leave_alone,
        });
    }
    drawn
        .sample
        .sort_by_key(|sampled| (sampled.seed, sampled.index));
    drawn
}

/// The lines in which `mutant` differs from `program`, with `context` lines
/// around them: the lines of the program marked `-`, those of the mutant
/// `+`, and the rest ` `.
pub fn difference(program: &str, mutant: &str, context: usize) -> String {
    let old: Vec<&str> = program.lines().collect();
    let new: Vec<&str> = mutant.lines().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = format!("@@ line {}\n", prefix.saturating_sub(context) + 1);
    for line in &old[prefix.saturating_sub(context)..prefix] {
        out.push_str(&format!("  {line}\n"));
    }
    for line in &old[prefix..old.len() - suffix] {
        out.push_str(&format!("- {line}\n"));
    }
    for line in &new[prefix..new.len() - suffix] {
        out.push_str(&format!("+ {line}\n"));
    }
    let after = new.len() - suffix;
    for line in &new[after..(after + context).min(new.len())] {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

/// The declaration of `program` that holds line `line` (counted from 0): the
/// lines between the blank lines around it.
pub fn declaration_at(program: &str, line: usize) -> String {
    let lines: Vec<&str> = program.lines().collect();
    let line = line.min(lines.len().saturating_sub(1));
    let start = (0..=line)
        .rev()
        .find(|&i| lines[i].trim().is_empty())
        .map_or(0, |i| i + 1);
    let end = (line..lines.len())
        .find(|&i| lines[i].trim().is_empty())
        .unwrap_or(lines.len());
    lines[start..end].join("\n")
}

impl Sampled {
    /// The sampled mutant as the audit shows it: what it is, its change, and
    /// the declaration of the program that it changes.
    pub fn show(&self) -> String {
        let first = self
            .program
            .lines()
            .zip(self.mutant.lines())
            .take_while(|(a, b)| a == b)
            .count();
        // Where a run differs from the program's in what it leaves behind
        // a borrowed argument and in nothing else, the line says how many.
        let leave_alone = if self.leave_alone > 0 {
            format!(
                ", {} of them in what they leave behind a borrowed argument alone",
                self.leave_alone
            )
        } else {
            String::new()
        };
        format!(
            "== seed {}, mutant {}: {:?} in `{}` ({}); {} runs, none stuck, {} differ from the program's{leave_alone}\n{}-- the declaration of the program\n{}\n",
            self.seed,
            self.index,
            self.kind,
            self.control,
            self.detail,
            self.runs,
            self.differ,
            difference(&self.program, &self.mutant, 1),
            declaration_at(&self.program, first)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_errors_do_not_count_as_rejections_or_displace_the_accepted_sample() {
        let effort = Effort {
            entries: 1,
            hosts: 1,
            seconds: 60,
            ..Default::default()
        };
        let program =
            crate::text::parse("control pick() ■ {ok {v : usize}}\n⊤ ▷ ⊢ 0 = 0\n⊤ ▷ ■ ok {3}")
                .unwrap();
        let original = program.print();
        let source = original.replace("0 = 0", "0 ≠ 0");
        let expected = original.replace("ok {3}", "ok {4}");
        let mutants = mutate(&program);
        let index_of = |text: &str| {
            mutants
                .iter()
                .position(|m| m.program.print() == text)
                .unwrap()
        };
        let rejected_at = index_of(&source);
        let accepted_at = index_of(&expected);
        // Try the false obligation first, then the changed return. Only the checker
        // response for the false obligation is replaced in the two error cases.
        let sample = |checker: &mut dyn FnMut(&str, u64) -> Checked| {
            sample_with(
                5,
                1,
                effort,
                [(1, rejected_at), (1, accepted_at)],
                |_| program.clone(),
                checker,
            )
        };
        let ordinary = sample(&mut fuzz::checker);
        assert_eq!(ordinary.rejected, 1);
        assert!(
            ordinary.limits.is_empty() && ordinary.failures.is_empty() && ordinary.gaps.is_empty()
        );
        let [accepted] = ordinary.sample.as_slice() else {
            panic!("expected one accepted mutant")
        };
        assert_eq!((accepted.seed, accepted.index), (1, accepted_at));
        assert_eq!(accepted.mutant, expected);
        assert!(accepted.runs > 0);
        assert_eq!(accepted.differ, accepted.runs);
        for (injected, detail) in [
            (
                Checked::Panicked("callback failed".into()),
                "checker panicked: callback failed",
            ),
            (
                Checked::Defect("g1:41: certificate rejected by the kernel [V1]".into()),
                "g1:41: certificate rejected by the kernel [V1]",
            ),
        ] {
            let drawn = sample(&mut |candidate, seconds| {
                if candidate == source {
                    injected.clone()
                } else {
                    fuzz::checker(candidate, seconds)
                }
            });
            assert_eq!(drawn.rejected, 0);
            assert_eq!(drawn.timed_out, 0);
            assert!(drawn.limits.is_empty() && drawn.gaps.is_empty());
            let [failure] = drawn.failures.as_slice() else {
                panic!("expected one checker failure")
            };
            assert_eq!((failure.seed, failure.index), (1, rejected_at));
            assert_eq!(failure.source, source);
            assert!(failure.detail.contains(&mutants[rejected_at].detail));
            assert!(failure.detail.ends_with(detail));
            let [kept] = drawn.sample.as_slice() else {
                panic!("expected one accepted mutant")
            };
            assert_eq!(
                (kept.seed, kept.index, &kept.mutant),
                (accepted.seed, accepted.index, &accepted.mutant)
            );
        }
    }

    /// A mutant that changes only what a control writes behind a borrowed
    /// parameter has runs that no end and no event tells from the
    /// program's: the audit counts them as differing, and says that they
    /// differ in what they leave alone (RG21), after a fault as at `done`.
    /// A mutant of a write that the control gives back leaves another
    /// value and ends otherwise, and one that changes what a control gives
    /// back and nothing it writes leaves what the program leaves. A run of
    /// the control without a borrow is lent nothing.
    #[test]
    fn a_mutant_that_changes_only_what_a_run_leaves_differs_from_its_program() {
        let effort = Effort {
            entries: 8,
            hosts: 1,
            seconds: 60,
            ..Default::default()
        };
        let program = crate::text::parse(
            "control writes(a : &~u32, n : u32)\n    ⊢ a < 1000 ∧ n < 1000\n    ■ { ok {m : u32} }\n    ⊤ ▷ a ← a + 2\n    ⊤ ▷ ■ ok {7}\n\ncontrol breaks(a : &~u32)\n    ⊢ a < 1000\n    ■ { ok {} }\n    faults\n    ⊤ ▷ a ← a + 3\n    ⊤ ▷ fault \"after the write\"\n\ncontrol gives(a : &~u32)\n    ⊢ a < 1000\n    ■ { ok {m : u32} }\n    ⊤ ▷ a ← a + 4\n    ⊤ ▷ ■ ok {a}\n\ncontrol plain(n : u32)\n    ■ { ok {m : u32} }\n    ⊤ ▷ ■ ok {n}\n",
        )
        .unwrap();
        let original = program.print();
        let mutants = mutate(&program);
        // The mutants that change the line with `mark` and no other.
        let changes_only = |mark: &str| -> Vec<usize> {
            mutants
                .iter()
                .enumerate()
                .filter(|(_, mutant)| {
                    let text = mutant.program.print();
                    text.lines().count() == original.lines().count()
                        && original
                            .lines()
                            .zip(text.lines())
                            .all(|(old, new)| old == new || old.contains(mark))
                })
                .map(|(at, _)| at)
                .collect()
        };
        let sample = |mark: &str| {
            let drawn = sample_with(
                3,
                usize::MAX,
                effort,
                changes_only(mark).into_iter().map(|at| (1, at)),
                |_| program.clone(),
                fuzz::checker,
            );
            assert!(drawn.gaps.is_empty(), "{mark}: {:?}", drawn.gaps);
            assert!(!drawn.sample.is_empty(), "no accepted mutant of `{mark}`");
            for kept in &drawn.sample {
                // Each control but `plain` is lent a place, and `plain` runs.
                assert!(0 < kept.lent && kept.lent < kept.runs, "{}", kept.show());
            }
            drawn
        };
        // The line of the sums of a draw: of the runs that are lent a
        // place, `otherwise` leave another list, and `alone` of those
        // differ from the program's run in that alone.
        let sums = |drawn: &Drawn, otherwise: fn(&Sampled) -> u64, alone: fn(&Sampled) -> u64| {
            let total =
                |count: fn(&Sampled) -> u64| -> u64 { drawn.sample.iter().map(count).sum() };
            Some(format!(
                "of the {} runs of the kept mutants, {} end `done` or `faulted` with a borrow among the arguments of their entry; {} of them leave another value behind one than the program's run, and {} of those have the end and the events of the program's run",
                total(|kept| kept.runs),
                total(|kept| kept.lent),
                total(otherwise),
                total(alone)
            ))
        };
        for mark in ["a ← a + 2", "a ← a + 3"] {
            let drawn = sample(mark);
            for kept in &drawn.sample {
                assert!(kept.differ > 0, "{}", kept.show());
                assert_eq!(
                    (kept.leave_otherwise, kept.leave_alone),
                    (kept.differ, kept.differ),
                    "{}",
                    kept.show()
                );
                assert!(
                    kept.show().contains(&format!(
                        "{} differ from the program's, {} of them in what they leave behind a borrowed argument alone\n",
                        kept.differ, kept.leave_alone
                    )),
                    "{}",
                    kept.show()
                );
            }
            assert_eq!(
                drawn.lent_runs(),
                sums(&drawn, |kept| kept.differ, |kept| kept.differ)
            );
        }
        // The write that is given back: another value is left, and shown.
        // The line of the sums has the runs that leave another list and
        // none that does so alone.
        let drawn = sample("a ← a + 4");
        assert_eq!(drawn.lent_runs(), sums(&drawn, |kept| kept.differ, |_| 0));
        for kept in &drawn.sample {
            assert!(kept.differ > 0, "{}", kept.show());
            assert_eq!(
                (kept.leave_otherwise, kept.leave_alone),
                (kept.differ, 0),
                "{}",
                kept.show()
            );
        }
        // What is given back and not written: nothing else is left.
        let drawn = sample("■ ok {7}");
        assert_eq!(drawn.lent_runs(), sums(&drawn, |_| 0, |_| 0));
        for kept in &drawn.sample {
            assert!(kept.differ > 0, "{}", kept.show());
            assert_eq!(
                (kept.leave_otherwise, kept.leave_alone),
                (0, 0),
                "{}",
                kept.show()
            );
            assert!(
                kept.show()
                    .contains(&format!("{} differ from the program's\n", kept.differ)),
                "{}",
                kept.show()
            );
        }
        // A program in which no run is lent a place says nothing of it.
        let plain = crate::text::parse(
            "control plain(n : u32)\n    ■ { ok {m : u32} }\n    ⊤ ▷ ■ ok {7}\n",
        )
        .unwrap();
        let drawn = sample_with(
            3,
            usize::MAX,
            effort,
            (0..mutate(&plain).len()).map(|at| (1, at)),
            |_| plain.clone(),
            fuzz::checker,
        );
        assert!(!drawn.sample.is_empty());
        assert_eq!(drawn.lent_runs(), None);
    }
}
