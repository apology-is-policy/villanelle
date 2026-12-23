//! The differential harness between the two semantics.
//!
//! Theorem 3 of the core says that, for a checked program and a faithful
//! host, the instrumented and the erased semantics yield the same observation
//! from the same initial state and the same host choices. The harness tests
//! the statement run by run, and for every program, checked or not: where
//! the oracle is not stuck, the erased run of the same control on the same
//! arguments, with the host's answers replayed, must end the same way with
//! the same trace.
//!
//! This is the first of the three comparisons of the plan. The compiled code
//! of phase 4 is compared with the oracle in the same way.

use crate::erased;
use crate::host::{Answer, Host, Scheduled, Script};
use crate::oracle::{self, Config, Value};
use crate::typed::{Control, Program};
use std::collections::VecDeque;

/// A host that passes every call and scheduling choice on and keeps them for replay.
pub struct Recording<'a> {
    pub host: &'a mut dyn Host,
    pub answers: Vec<(String, Answer)>,
    pub turns: Vec<usize>,
    pub waiting: Vec<usize>,
    pub cancel_decisions: Vec<bool>,
    /// The first turn at which the host cancelled the root of a run.
    pub cancelled_at: Option<u64>,
}

impl Host for Recording<'_> {
    fn call(
        &mut self,
        control: &Control,
        arguments: &[Value],
        config: &Config,
    ) -> Result<Answer, String> {
        let answer = self.host.call(control, arguments, config)?;
        self.answers.push((control.name.clone(), answer.clone()));
        Ok(answer)
    }

    fn pick_turn(&mut self, ready_count: usize) -> usize {
        let choice = self.host.pick_turn(ready_count);
        self.turns.push(choice);
        choice
    }

    fn pick_waiting(&mut self, waiting: &[(&Control, &[Value])]) -> usize {
        let choice = self.host.pick_waiting(waiting);
        self.waiting.push(choice + waiting.len() * waiting.len() * 10_000);
        choice
    }

    fn should_cancel_root(&mut self, turn: u64) -> bool {
        let flag = self.host.should_cancel_root(turn);
        self.cancel_decisions.push(flag);
        if flag && self.cancelled_at.is_none() {
            self.cancelled_at = Some(turn);
        }
        flag
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Both runs give the same observation.
    Same,
    /// The run in the oracle has no observation to compare: it is stuck, the
    /// host broke a contract or had no answer, or it is not an execution.
    NotCompared,
    Differ(String),
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub oracle: oracle::Run,
    pub erased: Option<erased::Run>,
    /// What the host answered in the oracle's run, in order.
    pub answers: Vec<(String, Answer)>,
    /// The ready task and the waiting operation that the host chose at each
    /// turn of the oracle's run, in order ([E-Turn]), for a replay.
    pub turns: Vec<usize>,
    pub waiting: Vec<usize>,
    /// The first turn at which the host cancelled the root of a run: from
    /// it on, a host that cancels at a turn cancels every root it is asked
    /// about, as the seeded host does ([E-Cancel]).
    pub cancel_at_turn: Option<u64>,
    pub verdict: Verdict,
}

fn differ(oracle: &oracle::Run, erased: &erased::Run, unused: usize) -> Option<String> {
    let same_end = match (&oracle.end, &erased.end) {
        (
            oracle::End::Done {
                alternative,
                payload,
            },
            erased::End::Done {
                alternative: a,
                payload: p,
            },
        ) => alternative == a && payload == p,
        (oracle::End::Faulted(m1), erased::End::Faulted(m2)) => m1 == m2,
        (oracle::End::Terminated(n1), erased::End::Terminated(n2)) => n1 == n2,
        (oracle::End::OutOfFuel, erased::End::OutOfFuel) => true,
        (oracle::End::Exhausted, erased::End::Exhausted) => true,
        (oracle::End::Deadlocked, erased::End::Deadlocked) => true,
        _ => false,
    };
    if !same_end {
        return Some(format!(
            "the oracle ends in `{}` and the erased run in `{}`",
            oracle.end, erased.end
        ));
    }
    if oracle.trace != erased.trace {
        let at = oracle
            .trace
            .iter()
            .zip(&erased.trace)
            .position(|(a, b)| a != b)
            .unwrap_or(oracle.trace.len().min(erased.trace.len()));
        let show = |trace: &[oracle::Event]| match trace.get(at) {
            Some(event) => event.to_string(),
            None => "nothing".to_string(),
        };
        return Some(format!(
            "the traces differ at event {at}: the oracle has `{}` and the erased run `{}`",
            show(&oracle.trace),
            show(&erased.trace)
        ));
    }
    // What a run leaves behind the borrowed arguments of its entry is
    // part of what it shows where a caller goes on: at `done` and at a
    // fault (RG21).
    if matches!(
        oracle.end,
        oracle::End::Done { .. } | oracle::End::Faulted(_)
    ) && let Some(difference) = left_differs(&oracle.left, &erased.left)
    {
        return Some(difference);
    }
    // Where every scope has ended, every promise was given or abandoned
    // and every future has left its link, so no link is left (core,
    // section 8). A future that erased code did not destroy where the
    // oracle does shows here, and nowhere else where no `give` follows.
    if matches!(
        oracle.end,
        oracle::End::Done { .. } | oracle::End::Faulted(_) | oracle::End::Terminated(_)
    ) && (oracle.links != 0 || erased.links != 0)
    {
        return Some(format!(
            "the oracle's run ends with {} links and the erased run with {}, and every scope has ended",
            oracle.links, erased.links
        ));
    }
    // A run at rest releases nothing ([E-Rest]): its links stay, and the
    // two runs have as many. A future that erased code destroyed where
    // the oracle keeps it shows here, where no `give` follows.
    if matches!(oracle.end, oracle::End::Deadlocked) && oracle.links != erased.links {
        return Some(format!(
            "the oracle's run is at rest with {} links and the erased run with {}",
            oracle.links, erased.links
        ));
    }
    if oracle.steps != erased.steps {
        return Some(format!(
            "the oracle takes {} steps and the erased run {}",
            oracle.steps, erased.steps
        ));
    }
    if unused > 0 {
        return Some(format!(
            "the erased run leaves {unused} answers of the host unused"
        ));
    }
    None
}

/// Where what the oracle's run leaves behind the borrows among the
/// arguments of its entry is not what `other` leaves there. A value that
/// has moved in the oracle's run is compared with nothing.
pub fn left_differs(oracle: &[Option<Value>], other: &[Value]) -> Option<String> {
    if oracle.len() != other.len() {
        return Some(format!(
            "the oracle leaves {} places behind the arguments and the erased run {}",
            oracle.len(),
            other.len()
        ));
    }
    oracle
        .iter()
        .zip(other)
        .enumerate()
        .find_map(|(at, (left, other))| match left {
            Some(left) if left != other => Some(format!(
                "behind borrowed argument {at} the oracle leaves `{left}` and the erased run `{other}`"
            )),
            _ => None,
        })
}

/// The host of a replay that gives the oracle's answers in order, and takes
/// the first ready task at every turn, or the first waiting operation, in
/// place of the choice that the oracle's host made ([E-Turn]).
struct Reordered {
    answers: Script,
    turns: Option<VecDeque<usize>>,
    waiting: Option<VecDeque<usize>>,
    cancel_at_turn: Option<u64>,
}

impl Host for Reordered {
    fn call(
        &mut self,
        control: &Control,
        arguments: &[Value],
        config: &Config,
    ) -> Result<Answer, String> {
        self.answers.call(control, arguments, config)
    }

    fn pick_turn(&mut self, ready_count: usize) -> usize {
        let choice = self.turns.as_mut().and_then(VecDeque::pop_front);
        choice.unwrap_or(0) % ready_count.max(1)
    }

    fn pick_waiting(&mut self, waiting: &[(&Control, &[Value])]) -> usize {
        let choice = self.waiting.as_mut().and_then(VecDeque::pop_front);
        choice.unwrap_or(0) % waiting.len().max(1)
    }

    fn should_cancel_root(&mut self, turn: u64) -> bool {
        self.cancel_at_turn.is_some_and(|at| turn >= at)
    }
}

/// Which choices of the host a run's observation depends on: whether the
/// erased run, with the oracle's answers replayed, ends otherwise than the
/// oracle's or does something else when it takes the first ready task at
/// every turn, and when it takes the first waiting operation each time no
/// task is ready ([E-Turn]). A run whose host chose the first every time
/// depends on neither. These are runs in which a replay that loses the
/// host's choices is seen, in the erased semantics and in compiled code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub turns: bool,
    pub waiting: bool,
}

/// [`Order`] for a run that [`compare`] gave, where its two runs agree.
pub fn depends_on_order(
    program: &Program,
    entry: &str,
    arguments: &[Value],
    outcome: &Outcome,
    config: &Config,
) -> Order {
    if outcome.verdict != Verdict::Same {
        return Order::default();
    }
    let differs = |first_turns: bool| {
        let mut host = Reordered {
            answers: Script {
                answers: outcome.answers.iter().cloned().collect(),
            },
            turns: (!first_turns).then(|| outcome.turns.iter().copied().collect()),
            waiting: first_turns.then(|| outcome.waiting.iter().copied().collect()),
            cancel_at_turn: outcome.cancel_at_turn,
        };
        let erased = erased::run(program, entry, arguments.to_vec(), &mut host, config);
        differ(&outcome.oracle, &erased, host.answers.answers.len()).is_some()
    };
    Order {
        turns: outcome.turns.iter().any(|&choice| choice != 0) && differs(true),
        waiting: outcome.waiting.iter().any(|&choice| choice != 0) && differs(false),
    }
}

/// Runs `entry` in the oracle and, where that run has an observation, under
/// the erased semantics with the same answers of the host.
pub fn compare(
    program: &Program,
    entry: &str,
    arguments: Vec<Value>,
    host: &mut dyn Host,
    config: &Config,
) -> Outcome {
    let mut recording = Recording {
        host,
        answers: Vec::new(),
        turns: Vec::new(),
        waiting: Vec::new(),
        cancel_decisions: Vec::new(),
        cancelled_at: None,
    };
    let oracle = oracle::run(program, entry, arguments.clone(), &mut recording, config);
    let answers = recording.answers;
    let (turns, waiting) = (recording.turns, recording.waiting);
    let cancel_at_turn = recording.cancelled_at;
    if !matches!(
        oracle.end,
        oracle::End::Done { .. }
            | oracle::End::Faulted(_)
            | oracle::End::Terminated(_)
            | oracle::End::Exhausted
            | oracle::End::Deadlocked
            | oracle::End::OutOfFuel
    ) {
        return Outcome {
            oracle,
            erased: None,
            answers,
            turns,
            waiting,
            cancel_at_turn,
            verdict: Verdict::NotCompared,
        };
    }
    let mut replay = Scheduled {
        inner: Script {
            answers: answers.iter().cloned().collect(),
        },
        turns: turns.iter().copied().collect(),
        waiting: waiting.iter().copied().collect(),
        cancel_at_turn: None,
        cancel_decisions: recording.cancel_decisions.into_iter().collect(),
    };
    let erased = erased::run(program, entry, arguments, &mut replay, config);
    let verdict = match differ(&oracle, &erased, replay.inner.answers.len()) {
        None => Verdict::Same,
        Some(difference) => Verdict::Differ(difference),
    };
    Outcome {
        oracle,
        erased: Some(erased),
        answers,
        turns,
        waiting,
        cancel_at_turn,
        verdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::int::Int;
    use std::collections::BTreeMap;

    fn int(n: u64) -> Value {
        Value::Int(Int::from_u64(n))
    }

    fn runs(
        end: oracle::End,
        erased_end: erased::End,
        left: Vec<Option<Value>>,
        erased_left: Vec<Value>,
    ) -> (oracle::Run, erased::Run) {
        (
            oracle::Run {
                end,
                trace: Vec::new(),
                steps: 3,
                links: 0,
                left,
                rules: BTreeMap::new(),
            },
            erased::Run {
                end: erased_end,
                trace: Vec::new(),
                steps: 3,
                links: 0,
                left: erased_left,
            },
        )
    }

    /// Two runs that agree in their end, their events and their steps
    /// differ where one leaves another value behind a borrowed argument,
    /// at `done` and at a fault; at an end with no caller that goes on
    /// they do not (core, section 6.11; RG21).
    #[test]
    fn two_runs_differ_in_what_they_leave_where_a_caller_goes_on() {
        let done = || oracle::End::Done {
            alternative: "ok".to_string(),
            payload: Vec::new(),
        };
        let erased_done = || erased::End::Done {
            alternative: "ok".to_string(),
            payload: Vec::new(),
        };
        let (oracle, erased) = runs(done(), erased_done(), vec![Some(int(7))], vec![int(7)]);
        assert_eq!(differ(&oracle, &erased, 0), None);
        let (oracle, erased) = runs(done(), erased_done(), vec![Some(int(7))], vec![int(3)]);
        assert_eq!(
            differ(&oracle, &erased, 0).as_deref(),
            Some("behind borrowed argument 0 the oracle leaves `7` and the erased run `3`")
        );
        let (oracle, erased) = runs(
            oracle::End::Faulted("m".to_string()),
            erased::End::Faulted("m".to_string()),
            vec![Some(int(1)), Some(int(7))],
            vec![int(1), int(3)],
        );
        assert_eq!(
            differ(&oracle, &erased, 0).as_deref(),
            Some("behind borrowed argument 1 the oracle leaves `7` and the erased run `3`")
        );
        // A place whose value moved in the oracle's run is compared with
        // nothing.
        let (oracle, erased) = runs(done(), erased_done(), vec![None], vec![int(3)]);
        assert_eq!(differ(&oracle, &erased, 0), None);
        for (end, erased_end) in [
            (oracle::End::Terminated(3), erased::End::Terminated(3)),
            (oracle::End::OutOfFuel, erased::End::OutOfFuel),
            (oracle::End::Exhausted, erased::End::Exhausted),
        ] {
            let (oracle, erased) = runs(end, erased_end, vec![Some(int(7))], vec![int(3)]);
            assert_eq!(differ(&oracle, &erased, 0), None, "{}", oracle.end);
        }
    }

    /// Where every scope has ended no link is left (core, section 8): two
    /// runs that agree in all else differ where either has one, at `done`,
    /// at a fault and at `terminated`. A run at rest keeps its links, as
    /// does any end at which nothing is released, and an end of one kind
    /// is no end of another.
    #[test]
    fn two_runs_differ_where_a_link_is_left_when_every_scope_has_ended() {
        let ends = || {
            [
                (
                    oracle::End::Done {
                        alternative: "ok".to_string(),
                        payload: Vec::new(),
                    },
                    erased::End::Done {
                        alternative: "ok".to_string(),
                        payload: Vec::new(),
                    },
                    "none",
                ),
                (
                    oracle::End::Faulted("m".to_string()),
                    erased::End::Faulted("m".to_string()),
                    "none",
                ),
                (
                    oracle::End::Terminated(3),
                    erased::End::Terminated(3),
                    "none",
                ),
                (oracle::End::Deadlocked, erased::End::Deadlocked, "as many"),
                (oracle::End::OutOfFuel, erased::End::OutOfFuel, "any"),
                (oracle::End::Exhausted, erased::End::Exhausted, "any"),
            ]
        };
        for (in_oracle, in_erased) in [(0, 0), (1, 0), (0, 2), (1, 1)] {
            for (end, erased_end, links) in ends() {
                let (mut oracle, mut erased) = runs(end, erased_end, Vec::new(), Vec::new());
                oracle.links = in_oracle;
                erased.links = in_erased;
                let said = differ(&oracle, &erased, 0);
                // Where every scope has ended no link is left, and a run
                // at rest keeps its links, as many in both runs.
                let expected = match links {
                    "none" if (in_oracle, in_erased) != (0, 0) => Some(format!(
                        "the oracle's run ends with {in_oracle} links and the erased run with {in_erased}, and every scope has ended"
                    )),
                    "as many" if in_oracle != in_erased => Some(format!(
                        "the oracle's run is at rest with {in_oracle} links and the erased run with {in_erased}"
                    )),
                    _ => None,
                };
                assert_eq!(said, expected, "{}", oracle.end);
            }
        }
        let (oracle, erased) = runs(
            oracle::End::Deadlocked,
            erased::End::Exhausted,
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(
            differ(&oracle, &erased, 0).as_deref(),
            Some("the oracle ends in `deadlocked` and the erased run in `exhausted`")
        );
    }
}
