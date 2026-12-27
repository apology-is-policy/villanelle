//! Behaviors that are found for generated programs ([U33] of the surface,
//! [PL8] of the core).
//!
//! Each control of a program of [`super::program_in`] gets the behavior that
//! `check::behaviors` finds for it:
//!
//! - the checker accepts the program with all of them, and its certificates are
//!   valid in memory and as text;
//! - no run of the oracle does what one of them does not list;
//! - without a line, a way to complete or an exit, drawn from all that they
//!   list, the checker refuses the program by [PL8].
//!
//! Where the checker accepts a behavior that lists less, the search has listed
//! too much. That is no error, since what is found only has to be large enough,
//! and it is counted.

use super::policies::{Trial, trials};
use super::{Checked, Finding, FindingLanguage, Options, Report, checker_that};
use crate::check::{self, Behavior};
use crate::oracle::End;
use crate::rng::{Rng, mix};
use crate::syntax::{self, BehaviorDecl, Declaration};
use crate::typed::{ControlId, Program};
use crate::{certificate, counts, resolve, text};
use std::collections::BTreeSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How many things are taken out of the behaviors of a program.
const LESS: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The programs whose behaviors were found, those that the checker refuses
    /// without any, and those for which the search or the check had no answer
    /// in time.
    pub programs: u64,
    pub refused: u64,
    pub limited: u64,
    /// What was found, and of it the behaviors of controls that enter
    /// themselves.
    pub behaviors: u64,
    pub larger: u64,
    pub states: u64,
    pub lines: u64,
    pub most_states: u64,
    pub runs: u64,
    /// The behaviors with one thing less: those that the checker refuses, those
    /// among them that a run breaks, those that it accepts, and those of them
    /// that belong to a control that enters itself.
    pub needed: u64,
    pub broken: u64,
    pub loose: u64,
    pub loose_larger: u64,
}

/// What the search has to say of a program.
enum Found {
    Behaviors(Vec<Behavior>),
    /// The checker refuses the program by itself, or had no verdict.
    Refused,
    Limited,
    Panicked(String),
}

/// The behaviors of every control of a program that can have one.
fn found(source: &str, seconds: u64) -> Found {
    let (sender, receiver) = mpsc::channel();
    let source = source.to_string();
    std::thread::spawn(move || {
        counts::set_deadline(Some(Instant::now() + Duration::from_secs(seconds)));
        let answer = std::panic::catch_unwind(|| {
            let program = crate::load(&source).expect("a program that was read");
            check::behaviors(&program, &defined(&program))
        });
        let answer = match answer {
            Ok(Ok(behaviors)) => Found::Behaviors(behaviors),
            Ok(Err(error)) if matches!(error.clause, "J6" | "U33") => Found::Limited,
            Ok(Err(_)) => Found::Refused,
            Err(panic) if panic.is::<counts::OutOfTime>() => Found::Limited,
            Err(panic) => Found::Panicked(match panic.downcast_ref::<String>() {
                Some(message) => message.clone(),
                None => "a panic without a message".to_string(),
            }),
        };
        let _ = sender.send(answer);
    });
    let most = Duration::from_secs(seconds.saturating_add(30));
    receiver.recv_timeout(most).unwrap_or(Found::Limited)
}

/// The controls with a body and without callable parameters.
fn defined(program: &Program) -> Vec<ControlId> {
    let controls = program.controls.iter().enumerate();
    let defined =
        controls.filter(|(_, control)| control.body.is_some() && !control.takes_callable());
    defined.map(|(id, _)| id).collect()
}

/// Finds the behaviors of the program of `seed`, and tries them.
pub(super) fn try_seed(seed: u64, options: &Options, report: &mut Report) {
    let tree = super::program_in(seed, options.slice);
    let subject = Subject {
        seed,
        options,
        tree,
    };
    if let Err((kind, detail, program)) = subject.try_all(report) {
        report.findings.push(Finding {
            seed,
            kind,
            detail,
            program,
            reference_core: None,
            language: FindingLanguage::Core,
        });
    }
}

struct Subject<'a> {
    seed: u64,
    options: &'a Options,
    tree: syntax::Program,
}

type Wrong = (&'static str, String, String);

impl Subject<'_> {
    /// The program with these behaviors, as its text reads.
    fn with(&self, behaviors: &[BehaviorDecl]) -> Result<(String, Program), Wrong> {
        let mut tree = self.tree.clone();
        let behaviors = behaviors.iter().cloned().map(Declaration::Behavior);
        tree.declarations.extend(behaviors);
        let printed = tree.print();
        let of = |kind, detail: String| (kind, detail, printed.clone());
        let read = text::parse(&printed).map_err(|error| of("reader", error.to_string()))?;
        if read.print() != printed {
            let detail = "the program reads back to another text";
            return Err(of("reader", detail.to_string()));
        }
        let program = resolve::resolve(&read).map_err(|error| of("resolve", error.to_string()))?;
        Ok((printed, program))
    }

    fn try_all(&self, report: &mut Report) -> Result<(), Wrong> {
        let plain = self.tree.print();
        let seconds = self.options.seconds;
        let behaviors = match found(&plain, seconds) {
            Found::Behaviors(behaviors) => behaviors,
            // The other campaigns look at these.
            Found::Refused => {
                report.behaviors.refused += 1;
                return Ok(());
            }
            Found::Limited => {
                report.behaviors.limited += 1;
                return Ok(());
            }
            Found::Panicked(message) => return Err(("panic", message, plain)),
        };
        let counts = &mut report.behaviors;
        counts.programs += 1;
        for behavior in &behaviors {
            let states = &behavior.declaration.states;
            let lines = states.iter().map(|state| state.lines.len() as u64);
            counts.behaviors += 1;
            counts.larger += u64::from(behavior.is_larger);
            counts.states += states.len() as u64;
            counts.lines += lines.sum::<u64>();
            counts.most_states = counts.most_states.max(states.len() as u64);
        }
        let all: Vec<BehaviorDecl> = behaviors
            .iter()
            .map(|behavior| behavior.declaration.clone())
            .collect();
        let (source, program) = self.with(&all)?;
        let valid = |checked: &check::CheckedProgram| {
            checked.revalidate()?;
            certificate::validate(&checked.certificate_text()?).map(|_| ())
        };
        let (answer, _, _, work) = checker_that(&source, seconds, crate::load, valid);
        report.search = report.search.plus(&work);
        match answer {
            Checked::Accepted => {}
            Checked::Limited(_) | Checked::TimedOut => {
                report.behaviors.limited += 1;
                return Ok(());
            }
            Checked::Rejected(why) => return Err(("behavior-refused", why, source)),
            Checked::Defect(why) => return Err(("behavior-defect", why, source)),
            Checked::Panicked(why) => return Err(("panic", why, source)),
        }
        let mut rng = Rng::new(mix(&[
            self.seed,
            u64::from(self.options.slice),
            0x6265_6861_7665,
        ]));
        let entries: BTreeSet<ControlId> = defined(&program).into_iter().collect();
        let hosts = self.options.hosts;
        let trials = trials(&mut rng, &program, &entries, self.options, hosts, false);
        for trial in &trials {
            report.behaviors.runs += 1;
            let run = trial.run(&program, self.options.slice);
            if let End::Stuck(_) = &run.end {
                let detail = format!("{}: `{}`", trial.show(), run.end);
                return Err(("behavior-unsound", detail, source));
            }
        }
        self.try_less(&behaviors, &all, &trials, &mut rng, report)
    }

    /// Takes some of the things out that the behaviors list, one at a time.
    fn try_less(
        &self,
        behaviors: &[Behavior],
        all: &[BehaviorDecl],
        trials: &[Trial],
        rng: &mut Rng,
        report: &mut Report,
    ) -> Result<(), Wrong> {
        let mut less: Vec<(usize, BehaviorDecl)> = Vec::new();
        for (of, behavior) in all.iter().enumerate() {
            less.extend(
                behavior
                    .with_one_less()
                    .into_iter()
                    .map(|(_, one)| (of, one)),
            );
        }
        for _ in 0..LESS.min(less.len()) {
            let (of, one) = less.swap_remove(rng.below(less.len() as u64) as usize);
            let mut changed = all.to_vec();
            changed[of] = one;
            let (source, program) = self.with(&changed)?;
            let seconds = self.options.seconds;
            let (answer, _, refusal, work) =
                checker_that(&source, seconds, crate::load, |_| Ok(()));
            report.search = report.search.plus(&work);
            let runs = trials
                .iter()
                .map(|trial| trial.run(&program, self.options.slice));
            let is_stuck = |end: &End| matches!(end, End::Stuck(stuck) if stuck.state == 11);
            let broken = runs.filter(|run| is_stuck(&run.end)).count() > 0;
            let counts = &mut report.behaviors;
            match answer {
                Checked::Rejected(why) => {
                    if refusal.is_none_or(|refusal| refusal.clause != "PL8") {
                        return Err(("behavior-refusal", why, source));
                    }
                    counts.needed += 1;
                    counts.broken += u64::from(broken);
                }
                Checked::Accepted if broken => {
                    let detail = "a run breaks a behavior that is accepted".to_string();
                    return Err(("behavior-unsound", detail, source));
                }
                Checked::Accepted => {
                    counts.loose += 1;
                    counts.loose_larger += u64::from(behaviors[of].is_larger);
                }
                Checked::Limited(_) | Checked::TimedOut => counts.limited += 1,
                Checked::Defect(why) => return Err(("behavior-defect", why, source)),
                Checked::Panicked(why) => return Err(("panic", why, source)),
            }
        }
        Ok(())
    }
}

impl Counts {
    pub(super) fn summary(&self) -> String {
        format!(
            "{} programs with behaviors, {} refused without one, {} without an answer in time, {} runs under them\n\
             {} behaviors with {} states and {} lines, the largest with {} states, {} of controls that enter themselves\n\
             with one thing less {} are refused ({} of them broken by a run) and {} accepted ({} of them of controls that enter themselves)\n",
            self.programs,
            self.refused,
            self.limited,
            self.runs,
            self.behaviors,
            self.states,
            self.lines,
            self.most_states,
            self.larger,
            self.needed,
            self.broken,
            self.loose,
            self.loose_larger
        )
    }
}
