//! Fuzzing with generated programs: the reader, the two semantics, the
//! checker and, when asked, the compiled code are held against each other on
//! programs that are valid by construction ([`crate::generate::valid`]) and
//! on their mutants ([`crate::mutate`]).
//!
//! What must hold, and what a **finding** is when it does not:
//!
//! | Kind | Must hold |
//! | --- | --- |
//! | `reader` | The printed program reads back to the same text |
//! | `resolve` | A valid program resolves |
//! | `stuck` | No run of a valid program is stuck in the oracle |
//! | `host`, `fuel` | The host has an answer for every call, and a run ends |
//! | `erased` | The erased semantics gives the same observation ([R1] to [R3]) |
//! | `rejected` | The checker accepts a valid program ([N3], [J5]) |
//! | `limit` | The checker reaches a verdict within its counted search budget ([J6]) |
//! | `checker-error` | The solver reports a checked model and the kernel validates its proofs ([M1], [V1]) |
//! | `panic`, `timeout` | The checker answers, and in time |
//! | `unsound` | A mutant that the checker accepts has no stuck run |
//! | `native` | The compiled program, at `-O0` and `-O2`, ends as the oracle does and with the same trace ([R1] to [R3]) |
//!
//! Every program is a function of its seed, so a finding is reproduced by
//! its seed alone.

use crate::check;
use crate::codegen::{self, NativeRunSpec, run_native_batch, run_native_counted};
use crate::counts::{self, Counts};
use crate::differential::{Order, Verdict, compare, depends_on_order};
use crate::erased;
use crate::generate::{
    Coverage, entry_runs, valid, valid_borrows, valid_breadth, valid_data, valid_tasks,
};
use crate::host::{Answer, Arithmetic, Completion, Seeded};
use crate::int::Int;
use crate::mutate::{Kind, mutate};
use crate::oracle::{self, Config, End, HOST_SCOPE, RuntimeStep, Value};
use crate::rng::{Rng, mix};
use crate::{resolve, text};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

mod behaviors;
mod generics;
mod links;
mod policies;
mod rails_walks;
pub use behaviors::Counts as BehaviorCounts;
pub use generics::{
    Counts as GenericCounts, bounds as generic_bounds, campaign as generic_campaign,
    source as generic_source,
};
pub use policies::Counts as PolicyCounts;
pub use rails_walks::{Counts as RailsWalkCounts, source as rails_walk_source};

#[derive(Clone, Debug)]
pub struct Options {
    /// Whether the checker is asked about each program.
    pub checker: bool,
    /// Whether the mutants of each program are tried too.
    pub mutants: bool,
    pub fuel: u64,
    /// The steps of one run of a mutant. A mutant that goes on without end
    /// uses all of them in every run, so they are fewer.
    pub mutant_fuel: u64,
    /// Entries for each control, on each target.
    pub entries: usize,
    /// Hosts for each entry.
    pub hosts: u64,
    /// How long the checker may take on one program.
    pub seconds: u64,
    /// Whether an accepted program is compiled and run too. Needs `clang`.
    pub native: bool,
    /// The slice whose constructs the programs have: 1, 2 for data, 3 for
    /// borrows, 4 for tasks, 5 for the forms of phase 5 that the corpus uses.
    pub slice: u8,
    /// Whether policies are tried, and nothing else.
    pub policies: Policies,
    /// Whether the behaviors that are found are tried, and nothing else.
    pub behaviors: bool,
}

/// The programs whose policies are tried.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policies {
    #[default]
    None,
    /// Those of the slice.
    OfSlice,
    /// Those about one type of resource (`fuzz/links.rs`).
    OfLinks,
    Both,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            checker: true,
            mutants: false,
            fuel: 200_000,
            mutant_fuel: 20_000,
            entries: 6,
            hosts: 2,
            seconds: 20,
            native: false,
            slice: 1,
            policies: Policies::None,
            behaviors: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingLanguage {
    Core,
    Rails,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub seed: u64,
    pub kind: &'static str,
    pub detail: String,
    /// The original source of the finding. Rails walks also retain their explicit core loop.
    pub program: String,
    pub reference_core: Option<String>,
    pub language: FindingLanguage,
}

/// What became of the mutants of one kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KindCount {
    pub mutants: u64,
    /// Those that `resolve` refuses.
    pub refused: u64,
    /// Those that the checker rejects, and of them those with a stuck run.
    pub rejected: u64,
    pub rejected_stuck: u64,
    /// Counted search limits ([J6]), which give no verdict.
    pub limited: u64,
    /// Those that the checker accepts and that no tried run leaves stuck.
    pub survived: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub rails_walks: RailsWalkCounts,
    pub generics: GenericCounts,
    /// Of the policies that are required of controls, of those that types of
    /// resources keep, and of those that `link` keeps in the programs about it.
    pub policies: PolicyCounts,
    pub kept_policies: PolicyCounts,
    pub link_policies: PolicyCounts,
    /// Of the behaviors that were found.
    pub behaviors: BehaviorCounts,
    pub programs: u64,
    pub runs: u64,
    /// The runs that ended in a fault that left the entry, and those that
    /// ended with `terminate n`.
    pub faulted: u64,
    pub terminated: u64,
    /// The runs in which the host cancelled the root of a run ([E-Cancel]).
    pub cancelled_roots: u64,
    /// The runs in which an operation of the host faulted ([E-Extern],
    /// [E-AwaitHost]; RG23).
    pub host_faults: u64,
    /// The runs whose observation depends on the ready task that the host
    /// chose at a turn, and those whose observation depends on the waiting
    /// operation it chose to complete ([`depends_on_order`]).
    pub turn_dependent: u64,
    pub waiting_dependent: u64,
    /// The runs with a capacity of a length or a count of a set, and the runs
    /// that ended `exhausted` ([E-Exhaust]).
    pub capacity_runs: u64,
    pub exhausted: u64,
    /// The runs that come to rest and end `deadlocked` ([E-Rest]): every
    /// task waits for a link or for a member, and none for the host.
    pub deadlocked: u64,
    /// The runs that end `done` or `faulted` and have a borrow among the
    /// arguments of their entry, and those of them that leave another
    /// value behind one than it was given (core, section 6.11; RG21).
    pub lent_runs: u64,
    pub left_changed: u64,
    pub accepted: u64,
    /// Runs of compiled programs that ended as the oracle's did.
    pub native_runs: u64,
    /// Of those, the runs that end `done` or `faulted` and were held to
    /// what the oracle's run leaves in the places it was lent, one at
    /// least, and those of them in which the compiled run says that it
    /// leaves another value in a place than it was given.
    pub native_lent_runs: u64,
    pub native_left_changed: u64,
    /// The allocations that the compiled runs made. A run that does not
    /// release every one of its own does not end as the oracle's ([R4]).
    pub native_allocations: u64,
    /// Of the compiled runs that end as the oracle's, those of a run whose
    /// observation depends on the ready task of a turn, and those of a run
    /// whose observation depends on the waiting operation that completes, by
    /// [`depends_on_order`]: runs in which the compiled program follows the
    /// host's choices.
    pub native_turn_dependent: u64,
    pub native_waiting_dependent: u64,
    /// Of the compiled runs that end as the oracle's, those that end
    /// `exhausted` ([E-Exhaust]).
    pub native_exhausted: u64,
    /// Of the compiled runs that end as the oracle's, those that end
    /// `deadlocked` ([E-Rest]).
    pub native_deadlocked: u64,
    /// Of the compiled runs that end as the oracle's, those in which an
    /// operation of the host faulted (RG23).
    pub native_host_faults: u64,
    /// Of the compiled runs that end as the oracle's, those given a map of
    /// more than one leaf of the native harness by an entry argument or an
    /// answer of the host, and those given one that the harness holds as a
    /// tree ([`codegen::harness_holds_as_tree`], oracle section 16.45).
    pub native_long_maps: u64,
    pub native_trees: u64,
    pub mutants: u64,
    /// Mutants that `resolve` refuses.
    pub refused: u64,
    /// Mutants that the checker rejects.
    pub rejected: u64,
    /// Rejected mutants for which a stuck run was found as well.
    pub rejected_stuck: u64,
    /// Mutants for which the counted search limit ([J6]) gave no verdict.
    pub limited: u64,
    /// Mutants that the checker accepts and that no tried run leaves stuck.
    pub survived: u64,
    /// The same counts for each kind of mutation.
    pub kinds: BTreeMap<Kind, KindCount>,
    pub coverage: Coverage,
    /// The slice whose constructs the campaign is to reach.
    pub slice: u8,
    pub rules: BTreeSet<&'static str>,
    /// The places that hosts lent in the runs, by the last step to them:
    /// a whole argument, a field, the field of a variant, an element, the
    /// value or the key of a map.
    pub host_places: BTreeMap<&'static str, u64>,
    /// The work of the search in every check that gave an answer in time.
    pub search: Counts,
    pub findings: Vec<Finding>,
}

/// What the checker says of a program, given as text so that the answer can
/// be awaited from another thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    Accepted,
    Rejected(String),
    /// The checker reached its deterministic search limit ([J6]) before the deadline.
    Limited(String),
    /// An internal failure checking a model or validating a proof.
    Defect(String),
    Panicked(String),
    TimedOut,
}

pub fn checker(source: &str, seconds: u64) -> Checked {
    checker_with_counts(source, seconds).0
}

/// As [`checker`], with the work of the search. A check runs on a thread of
/// its own, so the counts of that thread are the counts of the check. The
/// check ends when its time is up ([`counts::set_deadline`]): one that went
/// on after nobody waits for it would take the processor, and memory where
/// its diagrams grow.
pub fn checker_with_counts(source: &str, seconds: u64) -> (Checked, Counts) {
    let (answer, _, work) = checker_with_site(source, seconds, crate::load);
    (answer, work)
}

struct Refusal {
    clause: &'static str,
    control: String,
    line: u32,
}

fn checker_error(error: check::Error) -> (Checked, Option<Refusal>) {
    match error.clause {
        "J6" => return (Checked::Limited(error.to_string()), None),
        "M1" | "V1" => return (Checked::Defect(error.to_string()), None),
        _ => {}
    }
    (
        Checked::Rejected(error.to_string()),
        Some(Refusal {
            clause: error.clause,
            control: error.control,
            line: error.line,
        }),
    )
}

fn checker_with_site(
    source: &str,
    seconds: u64,
    load: fn(&str) -> Result<crate::typed::Program, String>,
) -> (Checked, Option<Refusal>, Counts) {
    let (answer, _, refusal, work) = checker_that(source, seconds, load, |_| Ok(()));
    (answer, refusal, work)
}

/// The answer of the checker, what `then` finds of an accepted program, the
/// place of a refusal, and the work of the search. An error of `then` is a
/// defect.
fn checker_that<T: Send + 'static>(
    source: &str,
    seconds: u64,
    load: fn(&str) -> Result<crate::typed::Program, String>,
    then: fn(&check::CheckedProgram) -> Result<T, String>,
) -> (Checked, Option<T>, Option<Refusal>, Counts) {
    let (sender, receiver) = mpsc::channel();
    let source = source.to_string();
    std::thread::spawn(move || {
        counts::set_deadline(Some(Instant::now() + Duration::from_secs(seconds)));
        let answer = std::panic::catch_unwind(|| match load(&source) {
            Ok(program) => match check::check(&program) {
                Ok(checked) => match then(&checked) {
                    Ok(found) => (Checked::Accepted, Some(found), None),
                    Err(error) => (Checked::Defect(error), None, None),
                },
                Err(error) => {
                    let (answer, refusal) = checker_error(error);
                    (answer, None, refusal)
                }
            },
            Err(error) => {
                let answer = Checked::Rejected(format!("not resolved: {error}"));
                (answer, None, None)
            }
        });
        let (answer, found, refusal) = answer.unwrap_or_else(|panic| {
            if panic.is::<counts::OutOfTime>() {
                return (Checked::TimedOut, None, None);
            }
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_string()))
                .unwrap_or_else(|| "a panic without a message".to_string());
            (Checked::Panicked(message), None, None)
        });
        // The work of a check that gave no answer depends on the clock, and
        // is not counted.
        let work = if answer == Checked::TimedOut {
            Counts::default()
        } else {
            counts::now()
        };
        let _ = sender.send((answer, found, refusal, work));
    });
    // The check ends itself where the search asks for the time; this is for
    // a stretch of it that does not ask.
    receiver
        .recv_timeout(Duration::from_secs(seconds.saturating_add(30)))
        .unwrap_or((Checked::TimedOut, None, None, Counts::default()))
}

/// The answer of the checker, with its work added to the report.
fn checked(report: &mut Report, source: &str, seconds: u64) -> Checked {
    let (answer, work) = checker_with_counts(source, seconds);
    report.search = report.search.plus(&work);
    answer
}

/// The answers of a host as a script writes them.
fn answers(answers: &[(String, crate::host::Answer)]) -> String {
    let shown: Vec<String> = answers
        .iter()
        .map(|(control, answer)| match &answer.completion {
            Completion::Returned {
                alternative,
                payload,
            } if payload.is_empty() => format!("{control} -> {alternative}"),
            Completion::Returned {
                alternative,
                payload,
            } => format!("{control} -> {alternative} {{{}}}", show(payload)),
            Completion::Fault(message) => format!(
                "{control} -> fault \"{}\"",
                crate::syntax::escape_string(message)
            ),
        })
        .collect();
    shown.join("; ")
}

fn show(arguments: &[oracle::Value]) -> String {
    let shown: Vec<String> = arguments.iter().map(ToString::to_string).collect();
    shown.join(", ")
}

/// The two widths of `usize` that a mutant runs at, with `fuel` steps.
pub fn configs(fuel: u64) -> [(u32, Config); 2] {
    [
        (
            64,
            Config {
                fuel,
                ..Config::default()
            },
        ),
        (
            32,
            Config {
                fuel,
                ..Config::with_usize_bits(32)
            },
        ),
    ]
}

/// A run that ended, for the compiled program: the width of `usize`, the
/// entry with the answers of the host, how the oracle's run ended and what
/// it did, and which choices of the host its observation depends on.
type Ended = (u32, NativeRunSpec, String, Vec<oracle::Event>, Order);

/// The program of `seed`, with the constructs of slice 1.
pub fn program_of(seed: u64) -> crate::syntax::Program {
    program_in(seed, 1)
}

/// The program of `seed` with the constructs of `slice`.
pub fn program_in(seed: u64, slice: u8) -> crate::syntax::Program {
    if slice >= 5 {
        // The seeds of slice 4; the programs are others, since a statement
        // of phase 5 is among the choices of each statement.
        valid_breadth(&mut Rng::new(mix(&[seed, 0x7461736b73])))
    } else if slice >= 4 {
        valid_tasks(&mut Rng::new(mix(&[seed, 0x7461736b73])))
    } else if slice >= 3 {
        valid_borrows(&mut Rng::new(mix(&[seed, 0x626f72726f77])))
    } else if slice >= 2 {
        valid_data(&mut Rng::new(mix(&[seed, 0x64617461])))
    } else {
        valid(&mut Rng::new(mix(&[seed, 0x76616c6964])))
    }
}

/// The text of the program about links of `seed` (`fuzz/links.rs`). The first
/// slice has none.
pub fn link_source(seed: u64, slice: u8) -> Option<String> {
    (slice >= 2).then(|| links::of(seed, slice).0)
}

/// Tries the program of `seed`, and its mutants if asked, and adds what it
/// sees to `report`.
pub fn one(seed: u64, options: &Options, report: &mut Report) {
    if options.behaviors {
        behaviors::try_seed(seed, options, report);
        return;
    }
    if options.policies != Policies::None {
        policies::try_seed(seed, options, report);
        return;
    }
    one_of(seed, program_in(seed, options.slice), options, report);
    if options.slice == 5 {
        rails_walks::try_seed(seed, options, report);
        generics::try_seed(seed, options, report);
    }
}

/// A tree as its debugging form shows it, without the line of each
/// declaration and statement, which the reader counts in the text and the
/// generator does not: two trees with the same shape are the same program.
fn shape(tree: &crate::syntax::Program) -> String {
    let shown = format!("{tree:?}");
    let mut out = String::with_capacity(shown.len());
    let mut rest = shown.as_str();
    while let Some(at) = rest.find("line: ") {
        out.push_str(&rest[..at + "line: ".len()]);
        rest = rest[at + "line: ".len()..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out.push_str(rest);
    out
}

/// Tries `tree` as [`one`] tries the program of `seed`, with the entries,
/// hosts and mutants that `seed` draws: so a program that the generator no
/// longer writes for its seed, kept as text, is tried as it was.
pub fn one_of(seed: u64, tree: crate::syntax::Program, options: &Options, report: &mut Report) {
    let printed = tree.print();
    report.programs += 1;
    report.coverage.observe_syntax(&tree);
    let find = |report: &mut Report, kind: &'static str, detail: String, program: &str| {
        report.findings.push(Finding {
            seed,
            kind,
            detail,
            program: program.to_string(),
            reference_core: None,
            language: FindingLanguage::Core,
        });
    };

    let reparsed = match text::parse(&printed) {
        Ok(reparsed) => reparsed,
        Err(error) => {
            find(report, "reader", error.to_string(), &printed);
            return;
        }
    };
    if reparsed.print() != printed {
        find(
            report,
            "reader",
            "the program reads back to another text".to_string(),
            &printed,
        );
        return;
    }
    // The mutants are made of the tree that the generator wrote, and the
    // program is run and checked as its text reads: a tree that the reader
    // never gives, though it prints as one that it does, makes them mutants
    // of another program than the one checked (RG22).
    if shape(&tree) != shape(&reparsed) {
        find(
            report,
            "reader",
            "the generated tree is not the tree that its text reads back to".to_string(),
            &printed,
        );
        return;
    }
    let program = match resolve::resolve(&reparsed) {
        Ok(program) => program,
        Err(error) => {
            find(report, "resolve", error.to_string(), &printed);
            return;
        }
    };

    report.coverage.observe_typed(&program);

    // The runs that ended, for the compiled program: the entry, the answers
    // of the host, and how the oracle's run ended and what it did.
    let mut ended: Vec<Ended> = Vec::new();
    let mut rng = Rng::new(mix(&[seed, 0x72756e73]));
    for (bits, config) in configs(options.fuel) {
        for (index, (entry, arguments)) in entry_runs(&mut rng, &program, &config, options.entries)
            .into_iter()
            .enumerate()
        {
            // With the tasks, one run more of each entry has a capacity of a
            // length or a count of a set, from none to two, drawn from a
            // source of its own so that the other runs are those of before
            // ([E-Exhaust]).
            let mut hosts: Vec<(u64, Option<u64>)> =
                (0..options.hosts).map(|host| (host, None)).collect();
            if options.slice >= 4 {
                let mut draw = Rng::new(mix(&[seed, index as u64, u64::from(bits), 0x6578686175]));
                hosts.push((options.hosts, Some(draw.below(3))));
            }
            for (host_seed, capacity) in hosts {
                let mut host = Arithmetic(host_of(
                    &program,
                    mix(&[seed, index as u64, host_seed, u64::from(bits)]),
                    options.slice,
                ));
                let config = Config {
                    capacity: capacity.map(Int::from_u64),
                    ..config.clone()
                };
                let outcome = compare(&program, &entry, arguments.clone(), &mut host, &config);
                report.runs += 1;
                report.capacity_runs += u64::from(capacity.is_some());
                if matches!(outcome.oracle.end, End::Done { .. } | End::Faulted(_)) {
                    let parameters: Vec<_> = program
                        .control(&entry)
                        .map(|id| &program.controls[id].parameters)
                        .into_iter()
                        .flatten()
                        .map(|parameter| parameter.ty.clone())
                        .collect();
                    let given = oracle::lent(&program, &parameters, &arguments);
                    if !given.is_empty() {
                        report.lent_runs += 1;
                        let as_given = outcome
                            .oracle
                            .left
                            .iter()
                            .map(Option::as_ref)
                            .eq(given.iter().map(|(_, value)| Some(value)));
                        report.left_changed += u64::from(!as_given);
                    }
                }
                if host.0.cancelled() {
                    report.cancelled_roots += 1;
                }
                report.host_faults += u64::from(host_faulted(&outcome.answers));
                let order = depends_on_order(&program, &entry, &arguments, &outcome, &config);
                report.turn_dependent += u64::from(order.turns);
                report.waiting_dependent += u64::from(order.waiting);
                for (_, answer) in &outcome.answers {
                    if let Completion::Returned { payload, .. } = &answer.completion {
                        for value in payload {
                            note_places(value, &mut report.host_places);
                        }
                    }
                }
                report.rules.extend(outcome.oracle.rules.keys().copied());
                let capacity_note = match capacity {
                    Some(capacity) => format!(", capacity {capacity}"),
                    None => String::new(),
                };
                let run = format!(
                    "`{entry}({})`, usize of {bits} bits, host {host_seed}{capacity_note}",
                    show(&arguments)
                );
                // A run that ended is one for the compiled program too, with
                // its capacity: the harness has the instrumented profile.
                let keep = |ended: &mut Vec<Ended>, end: erased::End| {
                    if options.native {
                        ended.push((
                            bits,
                            NativeRunSpec {
                                turns: outcome.turns.clone(),
                                waiting: outcome.waiting.clone(),
                                cancel_at_turn: outcome.cancel_at_turn,
                                capacity,
                                refusal: None,
                                entry: entry.clone(),
                                arguments: arguments.clone(),
                                arithmetic: false,
                                answers: outcome.answers.clone(),
                                leaves: None,
                            }
                            .held_to(&outcome.oracle),
                            end.to_string(),
                            outcome.oracle.trace.clone(),
                            order,
                        ));
                    }
                };
                let kind = match &outcome.oracle.end {
                    End::Done {
                        alternative,
                        payload,
                    } => match &outcome.verdict {
                        Verdict::Differ(difference) => {
                            find(report, "erased", format!("{run}: {difference}"), &printed);
                            continue;
                        }
                        _ => {
                            let end = erased::End::Done {
                                alternative: alternative.clone(),
                                payload: payload.clone(),
                            };
                            keep(&mut ended, end);
                            continue;
                        }
                    },
                    // A fault that leaves the entry and `terminate n` end a
                    // run as an outcome does ([E-Root], [E-Contingency]).
                    End::Faulted(message) => {
                        report.faulted += 1;
                        if let Verdict::Differ(difference) = &outcome.verdict {
                            find(report, "erased", format!("{run}: {difference}"), &printed);
                        } else {
                            keep(&mut ended, erased::End::Faulted(message.clone()));
                        }
                        continue;
                    }
                    End::Terminated(status) => {
                        report.terminated += 1;
                        if let Verdict::Differ(difference) = &outcome.verdict {
                            find(report, "erased", format!("{run}: {difference}"), &printed);
                        } else {
                            keep(&mut ended, erased::End::Terminated(*status));
                        }
                        continue;
                    }
                    // A step past the capacity ends the run `exhausted`: it
                    // is not stuck, and nothing is released ([E-Exhaust]).
                    End::Exhausted => {
                        report.exhausted += 1;
                        if let Verdict::Differ(difference) = &outcome.verdict {
                            find(report, "erased", format!("{run}: {difference}"), &printed);
                        } else {
                            keep(&mut ended, erased::End::Exhausted);
                        }
                        continue;
                    }
                    // A run at rest ends `deadlocked`: it is not stuck,
                    // and nothing is released ([E-Rest]).
                    End::Deadlocked => {
                        report.deadlocked += 1;
                        if let Verdict::Differ(difference) = &outcome.verdict {
                            find(report, "erased", format!("{run}: {difference}"), &printed);
                        } else {
                            keep(&mut ended, erased::End::Deadlocked);
                        }
                        continue;
                    }
                    End::Stuck(_) => "stuck",
                    End::OutOfFuel => "fuel",
                    _ => "host",
                };
                find(
                    report,
                    kind,
                    format!("{run} ends in `{}`", outcome.oracle.end),
                    &printed,
                );
            }
        }
    }

    if !options.checker {
        return;
    }
    let accepted = match checked(report, &printed, options.seconds) {
        Checked::Accepted => {
            report.accepted += 1;
            true
        }
        Checked::Rejected(message) => {
            find(report, "rejected", message, &printed);
            false
        }
        Checked::Limited(message) => {
            find(report, "limit", message, &printed);
            false
        }
        Checked::Defect(message) => {
            find(report, "checker-error", message, &printed);
            false
        }
        Checked::Panicked(message) => {
            find(report, "panic", message, &printed);
            false
        }
        Checked::TimedOut => {
            find(
                report,
                "timeout",
                format!("the checker took more than {} seconds", options.seconds),
                &printed,
            );
            false
        }
    };

    // The compiled program is what a checked program becomes, so only an
    // accepted program is compiled.
    if options.native && accepted {
        for bits in [64, 32] {
            let runs: Vec<_> = ended.iter().filter(|run| run.0 == bits).collect();
            let specs: Vec<NativeRunSpec> = runs.iter().map(|run| run.1.clone()).collect();
            for level in [0, 2] {
                let target = format!("usize of {bits} bits, -O{level}");
                let (results, lefts) = match run_native_counted(&program, &specs, bits, level) {
                    Ok(batch) => {
                        report.native_allocations += batch.allocations;
                        (batch.runs, batch.left)
                    }
                    Err(error) => {
                        // The runs of a batch share a process. Each one
                        // alone says which of them ended it.
                        let mut alone = Vec::new();
                        for (_, spec, end, _, _) in runs.iter().copied() {
                            let one = std::slice::from_ref(spec);
                            if let Err(error) = run_native_batch(&program, one, bits, level) {
                                let error: String = error.chars().take(300).collect();
                                alone.push(format!(
                                    "`{}({})` with the answers [{}], which the oracle ends in `{end}`: {error}",
                                    spec.entry,
                                    show(&spec.arguments),
                                    answers(&spec.answers)
                                ));
                            }
                        }
                        let error: String = error.chars().take(1500).collect();
                        let detail = if alone.is_empty() {
                            format!("{target}: {error}")
                        } else {
                            format!("{target}: {}", alone.join("; "))
                        };
                        find(report, "native", detail, &printed);
                        continue;
                    }
                };
                if results.len() != runs.len() {
                    let detail = format!(
                        "{target}: {} runs asked, {} answered",
                        runs.len(),
                        results.len()
                    );
                    find(report, "native", detail, &printed);
                    continue;
                }
                for (((_, spec, end, trace, order), (native_end, native_trace)), native_left) in
                    runs.iter().copied().zip(&results).zip(&lefts)
                {
                    let run = format!("`{}({})`, {target}", spec.entry, show(&spec.arguments));
                    if native_end.to_string() != *end {
                        let detail =
                            format!("{run}: ends in `{native_end}`, and the oracle in `{end}`");
                        find(report, "native", detail, &printed);
                    } else if native_trace != trace {
                        let detail = format!("{run}: the trace is not the oracle's");
                        find(report, "native", detail, &printed);
                    } else {
                        report.native_runs += 1;
                        report.native_turn_dependent += u64::from(order.turns);
                        report.native_waiting_dependent += u64::from(order.waiting);
                        report.native_exhausted +=
                            u64::from(matches!(native_end, erased::End::Exhausted));
                        report.native_deadlocked +=
                            u64::from(matches!(native_end, erased::End::Deadlocked));
                        report.native_host_faults += u64::from(host_faulted(&spec.answers));
                        // A run that leaves another list than the oracle's
                        // does not end as the oracle's (`NativeRunSpec::leaves`).
                        if matches!(
                            native_end,
                            erased::End::Done { .. } | erased::End::Faulted(_)
                        ) && spec.leaves.as_ref().is_some_and(|held| !held.is_empty())
                        {
                            report.native_lent_runs += 1;
                            let given = program
                                .control(&spec.entry)
                                .map(|id| {
                                    let parameters: Vec<_> = program.controls[id]
                                        .parameters
                                        .iter()
                                        .map(|parameter| parameter.ty.clone())
                                        .collect();
                                    oracle::lent(&program, &parameters, &spec.arguments)
                                })
                                .unwrap_or_default();
                            let as_given =
                                native_left.iter().eq(given.iter().map(|(_, value)| value));
                            report.native_left_changed += u64::from(!as_given);
                        }
                        let mut given = LongMaps::default();
                        for value in &spec.arguments {
                            given.note(value);
                        }
                        for (_, answer) in &spec.answers {
                            if let Completion::Returned { payload, .. } = &answer.completion {
                                for value in payload {
                                    given.note(value);
                                }
                            }
                            for (_, value) in &answer.writes {
                                given.note(value);
                            }
                        }
                        report.native_long_maps += u64::from(given.long);
                        report.native_trees += u64::from(given.tree);
                    }
                }
            }
        }
    }

    if !options.mutants {
        return;
    }
    for mutant in mutate(&tree) {
        report.mutants += 1;
        report.kinds.entry(mutant.kind).or_default().mutants += 1;
        let source = mutant.program.print();
        let Ok(typed) = resolve::resolve(&mutant.program) else {
            report.refused += 1;
            report.kinds.entry(mutant.kind).or_default().refused += 1;
            continue;
        };
        // The first stuck run of the mutant, if a tried run is stuck.
        let mut stuck: Option<String> = None;
        let mut rng = Rng::new(mix(&[seed, 0x6d7574]));
        'runs: for (bits, config) in configs(options.mutant_fuel) {
            for (index, (entry, arguments)) in
                entry_runs(&mut rng, &typed, &config, options.entries)
                    .into_iter()
                    .enumerate()
            {
                for host_seed in 0..options.hosts {
                    let mut host = Arithmetic(host_of(
                        &typed,
                        mix(&[seed, index as u64, host_seed, u64::from(bits)]),
                        options.slice,
                    ));
                    let run = oracle::run(&typed, &entry, arguments.clone(), &mut host, &config);
                    if let End::Stuck(state) = &run.end {
                        stuck = Some(format!(
                            "`{entry}({})`, usize of {bits} bits, host {host_seed}: stuck X{} {} at {}:{}: {}",
                            show(&arguments),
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
        let answer = checked(report, &source, options.seconds);
        report.record_mutant(seed, &mutant, source, answer, stuck, options.seconds);
    }
}

impl Report {
    fn record_mutant(
        &mut self,
        seed: u64,
        mutant: &crate::mutate::Mutant,
        source: String,
        answer: Checked,
        stuck: Option<String>,
        seconds: u64,
    ) {
        let counts = self.kinds.entry(mutant.kind).or_default();
        let (kind, message) = match answer {
            Checked::Accepted => match stuck {
                Some(run) => ("unsound", run),
                None => {
                    self.survived += 1;
                    counts.survived += 1;
                    return;
                }
            },
            Checked::Rejected(_) => {
                self.rejected += 1;
                counts.rejected += 1;
                if stuck.is_some() {
                    self.rejected_stuck += 1;
                    counts.rejected_stuck += 1;
                }
                return;
            }
            Checked::Limited(mut message) => {
                self.limited += 1;
                counts.limited += 1;
                if let Some(run) = stuck {
                    message.push_str("; ");
                    message.push_str(&run);
                }
                ("limit", message)
            }
            Checked::Defect(message) => ("checker-error", message),
            Checked::Panicked(message) => ("panic", message),
            Checked::TimedOut => (
                "timeout",
                format!("the checker took more than {seconds} seconds"),
            ),
        };
        self.findings.push(Finding {
            seed,
            kind,
            detail: format!(
                "{:?} in `{}` ({}); {message}",
                mutant.kind, mutant.control, mutant.detail
            ),
            program: source,
            reference_core: None,
            language: FindingLanguage::Core,
        });
    }
}

/// The host of the runs of a program of `slice`. From slice 3 on it writes
/// behind the arguments lent exclusively too, and from slice 4 on it
/// cancels the root of a run now and then. In every slice an operation that
/// may fault does at one call in four (RG23). A run that calls none is the
/// run that a host without faults gives: only the answer to such a call is
/// drawn otherwise.
pub fn host_of(program: &crate::typed::Program, seed: u64, slice: u8) -> Seeded<'_> {
    let host = if slice >= 4 {
        Seeded::tasking(program, seed)
    } else if slice >= 3 {
        Seeded::writing(program, seed)
    } else {
        Seeded::new(program, seed)
    };
    host.faulting()
}

/// Whether one of the answers that a host gave is a fault.
fn host_faulted(answers: &[(String, Answer)]) -> bool {
    answers
        .iter()
        .any(|(_, answer)| matches!(answer.completion, Completion::Fault(_)))
}

/// Counts the places that a host lent in `value`, a payload value, by the
/// last step to each.
/// Whether the values given to a compiled run hold a map of more than one
/// leaf of the native harness, and one that it holds as a tree.
#[derive(Default)]
struct LongMaps {
    long: bool,
    tree: bool,
}

impl LongMaps {
    fn note(&mut self, value: &Value) {
        match value {
            Value::Map(entries) => {
                self.long |= codegen::harness_passes_a_leaf(entries.len());
                self.tree |= codegen::harness_holds_as_tree(entries.len());
                for (key, item) in entries {
                    self.note(key);
                    self.note(item);
                }
            }
            Value::Struct { fields, .. } | Value::Variant { fields, .. } => {
                for field in fields {
                    self.note(field);
                }
            }
            Value::Vector(items) => {
                for item in items {
                    self.note(item);
                }
            }
            Value::Outcome { payload, .. } => {
                for item in payload {
                    self.note(item);
                }
            }
            _ => {}
        }
    }
}

fn note_places(value: &Value, out: &mut BTreeMap<&'static str, u64>) {
    match value {
        Value::Ref { place, .. } if place.scope == HOST_SCOPE => {
            let step = match place.steps.last() {
                None => "whole arguments",
                Some(RuntimeStep::Field(_)) => "fields",
                Some(RuntimeStep::VariantField(_, _)) => "fields of variants",
                Some(RuntimeStep::Index(_)) => "elements",
                Some(RuntimeStep::MapValue(_)) => "values of maps",
                Some(RuntimeStep::MapKey(_)) => "keys of maps",
                Some(RuntimeStep::Range(_, _)) => "slices",
                Some(RuntimeStep::Contents) => "contents of cells",
            };
            *out.entry(step).or_insert(0) += 1;
        }
        Value::Struct { fields, .. } => {
            for field in fields {
                note_places(field, out);
            }
        }
        _ => {}
    }
}

/// Tries the programs of `count` seeds from `first`.
pub fn campaign(first: u64, count: u64, options: &Options) -> Report {
    let mut report = Report {
        slice: options.slice,
        ..Report::default()
    };
    for seed in first..first + count {
        one(seed, options, &mut report);
    }
    report
}

/// As [`campaign`], for the reader and the two semantics alone.
pub fn campaign_without_checker(first: u64, count: u64, options: &Options) -> Report {
    let options = Options {
        checker: false,
        mutants: false,
        ..options.clone()
    };
    campaign(first, count, &options)
}

impl Report {
    /// The counts, one to a line.
    pub fn summary(&self) -> String {
        let mut by_kind: BTreeMap<&str, u64> = BTreeMap::new();
        for finding in &self.findings {
            *by_kind.entry(finding.kind).or_insert(0) += 1;
        }
        if self.behaviors != BehaviorCounts::default() {
            return self.behaviors.summary() + &self.search_and_findings(&by_kind);
        }
        let of_none = PolicyCounts::default();
        let of_resources = [
            (&self.kept_policies, "programs"),
            (&self.link_policies, "programs about links"),
        ];
        if self.policies != of_none || of_resources.iter().any(|(of, _)| **of != of_none) {
            let mut out = self.policies.summary();
            for (counts, programs) in of_resources {
                if *counts != of_none {
                    out.push_str(&counts.summary_of_kept(programs));
                }
            }
            out.push_str(&self.search_and_findings(&by_kind));
            return out;
        }
        let mut out = format!(
            "{} programs, {} runs, {} accepted by the checker\n",
            self.programs, self.runs, self.accepted
        );
        let generics = &self.generics;
        if generics.programs > 0 {
            out.push_str(&format!(
                "{} generic programs ({} with a bound on the kind), {} runs at their types as the model has them, {} compiled runs\n",
                generics.programs, generics.bounded, generics.runs, generics.native_runs
            ));
        }
        if generics.larger > 0 {
            out.push_str(&format!(
                "{} uses of bounded generic code at a type of a larger kind refused, {} programs under a weaker bound: {} not read and {} rejected ({} of them with a stuck run) where a step needs the bound, {} accepted where no run gets to it and {} where none does\n",
                generics.larger, generics.weaker, generics.weaker_unread, generics.weaker_rejected,
                generics.weaker_stuck, generics.weaker_unreached, generics.weaker_accepted
            ));
        }
        if generics.mutants > 0 {
            out.push_str(&format!(
                "{} mutants of generic code, {} not read, {} rejected at abstract types ({} of them with a stuck run), {} accepted there and at every use ({} with another answer), {} without a verdict\n",
                generics.mutants, generics.unread, generics.rejected, generics.rejected_stuck,
                generics.accepted, generics.accepted_differ, generics.limited
            ));
        }
        let walks = &self.rails_walks;
        if walks.programs > 0 {
            out.push_str(&format!(
                "{} generated Rails walks, {} pairs checked, {} inputs and widths compared against the explicit loop and expected output, {} compiled walk runs\n",
                walks.programs, walks.accepted_pairs, walks.compared_pairs, walks.native_runs
            ));
        }
        if walks.iterator_programs > 0 {
            out.push_str(&format!(
                "{} of the Rails walks call a declared iterator implementation\n",
                walks.iterator_programs
            ));
        }
        if walks.map_programs > 0 {
            out.push_str(&format!(
                "{} of the Rails walks visit ordered map entries\n",
                walks.map_programs
            ));
        }
        if walks.text_programs > 0 {
            out.push_str(&format!(
                "{} Rails walks visit text scalars, {} oracle steps in the lowered walks and {} in the byte-by-byte references\n",
                walks.text_programs, walks.text_steps, walks.reference_text_steps
            ));
        }
        if walks.owned_vector_programs > 0 {
            out.push_str(&format!(
                "{} of the Rails walks consume a vector of owned vectors\n",
                walks.owned_vector_programs
            ));
        }
        if walks.owned_mutants > 0 {
            out.push_str(&format!(
                "{} owned walk mutants, {} rejected by O2, {} inputs and widths stuck at X2 E-Var\n",
                walks.owned_mutants, walks.owned_rejected, walks.owned_stuck_runs
            ));
        }
        for (mutants, kind, rejection, stuck) in [
            (
                &walks.reused_cursors,
                "moved cursor reuse",
                "O2",
                "X2 E-Var",
            ),
            (&walks.read_logs, "reads of the lent log", "L3", "X4 B1"),
        ] {
            if mutants.programs > 0 {
                out.push_str(&format!(
                    "{} declared iterator mutants for {kind}, {} rejected by {rejection}, {} inputs and widths stuck at {stuck}\n",
                    mutants.programs, mutants.rejected, mutants.stuck_runs
                ));
            }
        }
        if walks.range_programs > 0 {
            out.push_str(&format!(
                "{} Rails walks traverse an integer range\n",
                walks.range_programs
            ));
        }
        if self.faulted + self.terminated > 0 {
            out.push_str(&format!(
                "{} of the runs end in a fault and {} with `terminate n`\n",
                self.faulted, self.terminated
            ));
        }
        if self.cancelled_roots > 0 {
            out.push_str(&format!(
                "the host cancelled the root of a run in {} of the runs\n",
                self.cancelled_roots
            ));
        }
        if self.host_faults > 0 {
            out.push_str(&format!(
                "an operation of the host faulted in {} of the runs\n",
                self.host_faults
            ));
        }
        if self.capacity_runs > 0 {
            out.push_str(&format!(
                "{} of the runs have a capacity, and {} end `exhausted`\n",
                self.capacity_runs, self.exhausted
            ));
        }
        if self.deadlocked > 0 {
            out.push_str(&format!(
                "{} of the runs come to rest and end `deadlocked`\n",
                self.deadlocked
            ));
        }
        if self.turn_dependent + self.waiting_dependent > 0 {
            out.push_str(&format!(
                "{} runs end otherwise with the first ready task at every turn, {} with the first waiting operation\n",
                self.turn_dependent, self.waiting_dependent
            ));
        }
        if self.lent_runs > 0 {
            out.push_str(&format!(
                "{} runs end `done` or `faulted` with a borrow among the arguments of their entry, and {} of them leave another value behind one than they were given\n",
                self.lent_runs, self.left_changed
            ));
        }
        if self.native_runs > 0 {
            out.push_str(&format!(
                "{} runs of compiled programs end as the oracle's do\n",
                self.native_runs
            ));
            out.push_str(&format!(
                "the compiled runs made {} allocations\n",
                self.native_allocations
            ));
            if self.native_turn_dependent + self.native_waiting_dependent > 0 {
                out.push_str(&format!(
                    "of the compiled runs, {} depend on the ready task of a turn and {} on the waiting operation\n",
                    self.native_turn_dependent, self.native_waiting_dependent
                ));
            }
            if self.native_exhausted > 0 {
                out.push_str(&format!(
                    "{} of the compiled runs end `exhausted`\n",
                    self.native_exhausted
                ));
            }
            if self.native_deadlocked > 0 {
                out.push_str(&format!(
                    "{} of the compiled runs end `deadlocked`\n",
                    self.native_deadlocked
                ));
            }
            if self.native_host_faults > 0 {
                out.push_str(&format!(
                    "an operation of the host faulted in {} of the compiled runs\n",
                    self.native_host_faults
                ));
            }
            if self.native_lent_runs > 0 {
                out.push_str(&format!(
                    "{} of the compiled runs were held to what the oracle's run leaves behind its borrowed arguments, and {} of them leave another value behind one than they were given\n",
                    self.native_lent_runs, self.native_left_changed
                ));
            }
            if self.native_long_maps > 0 {
                out.push_str(&format!(
                    "{} of the compiled runs were given a map of more than one leaf, {} of them one held as a tree\n",
                    self.native_long_maps, self.native_trees
                ));
            }
        }
        if self.mutants > 0 {
            out.push_str(&format!(
                "{} mutants: {} refused by resolve, {} rejected by the checker ({} of them with a stuck run), {} accepted with no stuck run\n",
                self.mutants, self.refused, self.rejected, self.rejected_stuck, self.survived
            ));
            if self.limited > 0 {
                out.push_str(&format!(
                    "{} mutants reached the checker search limit [J6]\n",
                    self.limited
                ));
            }
            for (kind, count) in &self.kinds {
                out.push_str(&format!(
                    "  {kind:?}: {} mutants, {} refused, {} rejected ({} with a stuck run), {} accepted\n",
                    count.mutants,
                    count.refused,
                    count.rejected,
                    count.rejected_stuck,
                    count.survived
                ));
                if count.limited > 0 {
                    out.push_str(&format!(
                        "    {} reached the checker search limit [J6]\n",
                        count.limited
                    ));
                }
            }
        }
        if !self.host_places.is_empty() {
            let places: Vec<String> = self
                .host_places
                .iter()
                .map(|(step, count)| format!("{count} {step}"))
                .collect();
            out.push_str(&format!("the hosts lent: {}\n", places.join(", ")));
        }
        let mut missing = self.coverage.missing();
        if self.slice >= 2 {
            missing.extend(self.coverage.missing_data());
        }
        if self.slice >= 3 {
            missing.extend(self.coverage.missing_borrows());
        }
        if self.slice >= 4 {
            missing.extend(self.coverage.missing_tasks());
        }
        if self.slice >= 5 {
            missing.extend(self.coverage.missing_breadth());
        }
        out.push_str(&format!(
            "constructs not reached: {}\n",
            if missing.is_empty() {
                "none".to_string()
            } else {
                missing.join(", ")
            }
        ));
        out.push_str(&self.search_and_findings(&by_kind));
        out
    }

    fn search_and_findings(&self, by_kind: &BTreeMap<&str, u64>) -> String {
        let mut out = String::new();
        if self.search != Counts::default() {
            out.push_str(&format!("the search: {}\n", self.search));
        }
        out.push_str(&format!("{} findings", self.findings.len()));
        for (kind, count) in by_kind {
            out.push_str(&format!("\n  {kind}: {count}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RG22: the mutants are made of the generated tree, so a tree in a
    /// form that the reader never gives, whose text reads as another tree,
    /// is a finding. `await next(u)` written as an `await` of an operation
    /// `next` prints as the reader's form does, and resolves only as text:
    /// every mutant of the tree is refused by `resolve`. The tree of a text
    /// is the tree that it reads back to, but for its lines.
    #[test]
    fn a_generated_tree_that_is_not_the_tree_its_text_reads_back_to_is_a_finding_rg22() {
        use crate::syntax::{CallMode, Command, Declaration, Expr};
        let source = "async control m() ■ { ok {} }
    ⊤ ▷ ■ ok {}

async control c() ■ { ok {} }
    ⊤ ▷ ~pool : tasks⟨m⟩ := tasks⟨m⟩()
    ⊤ ▷ spawn m() into pool
    ⊤ ▷ a : Δ await next(pool) ▸ ok {} │ empty {}
    a.empty ▷ ⊥
    ¬a.empty ▷ e : Δ await next(pool) ▸ ok {} │ empty {}
    ¬a.empty ∧ ¬e.empty ▷ ⊥
    ⊤ ▷ ■ ok {}
";
        let tree = text::parse(source).unwrap();
        let mut written = tree.clone();
        let Declaration::Control(control) = &mut written.declarations[1] else {
            panic!("the second declaration is `c`");
        };
        let Command::Decide {
            mode,
            operation,
            arguments,
            ..
        } = &mut control.body[2].command
        else {
            panic!("the third statement of `c` is the first `next`");
        };
        assert_eq!((*mode, operation.as_str()), (CallMode::AwaitNext, "pool"));
        *mode = CallMode::Await;
        *operation = "next".to_string();
        *arguments = vec![Expr::Name("pool".to_string())];
        assert_eq!(written.print(), tree.print());
        assert!(resolve::resolve(&written).is_err());
        assert!(
            mutate(&written)
                .iter()
                .all(|mutant| resolve::resolve(&mutant.program).is_err())
        );

        let options = Options {
            checker: false,
            slice: 4,
            ..Options::default()
        };
        let findings = |tree: crate::syntax::Program| {
            let mut report = Report::default();
            one_of(1, tree, &options, &mut report);
            (report.runs, report.findings)
        };
        // The generator gives a tree no lines, and the reader counts them: a
        // generated program and its reading differ in them alone.
        let generated = program_in(3, 5);
        let read = text::parse(&generated.print()).unwrap();
        assert_ne!(format!("{generated:?}"), format!("{read:?}"));
        assert_eq!(shape(&generated), shape(&read));
        let (runs, found) = findings(tree);
        assert!(runs > 0 && found.is_empty(), "{runs} runs, {found:?}");
        let (runs, found) = findings(written);
        assert_eq!(runs, 0);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, "reader");
        assert!(
            found[0]
                .detail
                .starts_with("the generated tree is not the tree that its text reads back to"),
            "{}",
            found[0].detail
        );
    }

    #[test]
    fn model_and_certificate_defects_report_the_checker_diagnostic_without_a_refusal_site() {
        for (clause, message) in [
            ("M1", "a defect of the compiler: inconsistent model"),
            ("V1", "certificate rejected by the kernel: wrong goal"),
        ] {
            let error = check::Error {
                control: "entry".into(),
                line: 7,
                clause,
                message: message.into(),
                counterexample: None,
            };
            let diagnostic = error.to_string();
            let (answer, refusal) = checker_error(error);
            assert_eq!(answer, Checked::Defect(diagnostic));
            assert!(refusal.is_none());
        }
    }

    #[test]
    fn a_counted_limit_retains_the_mutant_and_its_stuck_run_without_a_rejection() {
        let before = "pub control c(x : i32, y : i32)
            ⊢ 11 * x + 13 * y ≥ 27 ∧ 11 * x + 13 * y ≤ 45 ∧ 7 * x - 9 * y ≥ -10 ∧ 7 * x - 9 * y ≤ 4
            ■ { r } :=
            ⊤ ▷ ⊥";
        let wanted = text::parse(&before.replace("≤ 4\n", "≤ 5\n"))
            .unwrap()
            .print();
        let mutant = mutate(&text::parse(before).unwrap())
            .into_iter()
            .find(|m| m.kind == Kind::ShiftLiteral && m.program.print() == wanted)
            .unwrap();
        let program = resolve::resolve(&mutant.program).unwrap();
        let end = oracle::run(
            &program,
            "c",
            vec![Value::Int(Int::from_u64(2)), Value::Int(Int::from_u64(1))],
            &mut crate::host::Script::default(),
            &Config::with_usize_bits(64),
        )
        .end;
        let End::Stuck(state) = end else {
            panic!("expected stuck, got {end}");
        };
        assert_eq!((state.state, state.clause), (6, "E-Impossible"));
        let witness = format!(
            "c(2, 1): stuck X{} {} at {}:{}",
            state.state, state.clause, state.control, state.line
        );

        let error = crate::facts::with_step_limit(3, || check::check(&program)).unwrap_err();
        assert_eq!(error.clause, "J6");
        let diagnostic = error.to_string();
        let (answer, refusal) = checker_error(error);
        assert!(refusal.is_none());
        let mut report = Report::default();
        report.record_mutant(
            7,
            &mutant,
            wanted.clone(),
            answer,
            Some(witness.clone()),
            60,
        );
        let counts = &report.kinds[&Kind::ShiftLiteral];
        assert_eq!(
            (report.limited, report.rejected, report.rejected_stuck),
            (1, 0, 0)
        );
        assert_eq!(
            (counts.limited, counts.rejected, counts.rejected_stuck),
            (1, 0, 0)
        );
        assert_eq!(report.findings.len(), 1);
        let finding = &report.findings[0];
        assert_eq!(
            (finding.seed, finding.kind, &finding.program),
            (7, "limit", &wanted)
        );
        assert!(finding.detail.contains(&diagnostic));
        assert!(finding.detail.contains(&witness));

        let answer = checker(&wanted, 60);
        assert!(matches!(&answer, Checked::Rejected(message) if message.contains("[P6]")));
        report.record_mutant(7, &mutant, wanted, answer, Some(witness), 60);
        let counts = &report.kinds[&Kind::ShiftLiteral];
        assert_eq!(
            (report.limited, report.rejected, report.rejected_stuck),
            (1, 1, 1)
        );
        assert_eq!(
            (counts.limited, counts.rejected, counts.rejected_stuck),
            (1, 1, 1)
        );
        assert_eq!(report.findings.len(), 1);
    }
}
