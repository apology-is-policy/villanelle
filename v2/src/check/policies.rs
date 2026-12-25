//! Policies ([PL1] to [PL4] and [PL6] of `docs/v2/core.md`, section 7.9).
//!
//! A pass over the bodies after each has been checked by itself. It asks its
//! questions with all facts of a body, as the pass over the loans does, so the
//! solver of each body is kept until then. The pass reads the closed program,
//! in which an instance of a control with callable parameters has the sites and
//! the facts of the one body that was checked. What it walks is the skeleton
//! of each body (`check/skeletons.rs`).
//!
//! One policy of one control is checked at a time. First the summaries are
//! found, by walks that ask only whether a history can happen, until nothing
//! new comes. Then each body is walked once more in each state in which it can
//! begin, and the obligations of [PL6] are asked there. What was found is the
//! certificate of the policy, which the kernel holds to the rules ([V6]).
//!
//! The rules for tasks ([PL5]) and for the policies of resources ([PL7]) are
//! not written yet. A program that needs one is refused by its name.

use super::skeletons::{self, Skeletons, work_of};
use super::{
    CaptureAtoms, Error, Proofs, StatementPlace, VisibleVars, kernel_message, require_entailment,
};
use crate::bdd::{self, Bdd, Formula};
use crate::closing;
use crate::facts::{Decision, Solver};
use crate::kernel::{self, Kernel, Query};
use crate::skeleton::{
    Act, Beginning, Enters, Machine, Policed, PolicyProof, Skeleton, States, Summary, Table,
};
use crate::typed::{
    BoundaryId, ControlId, PolicyDef, PolicyEvent, PolicyRule, PolicyTarget, Program, StateId,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What the check of a body leaves for its policies.
pub(super) struct Kept {
    pub(super) site_atoms: Vec<Vec<usize>>,
    pub(super) capture_atoms: CaptureAtoms,
    /// The names that a counterexample shows at each statement ([M2]).
    pub(super) visible: BTreeMap<StatementPlace, VisibleVars>,
}

/// The position in [`Proofs::bodies`] of the solver of each body.
pub(super) struct Bodies {
    /// Nothing for an extern control, and for one that was refused.
    pub(super) controls: Vec<Option<usize>>,
    /// That of the work of each boundary. Its contingency follows it.
    pub(super) boundaries: Vec<usize>,
}

impl Bodies {
    pub(super) fn of(program: &Program) -> Self {
        Self {
            controls: vec![None; program.controls.len()],
            boundaries: Vec::new(),
        }
    }

    /// The control whose check has just ended.
    pub(super) fn control(&mut self, id: ControlId, proofs: &Proofs) {
        self.controls[id] = Some(proofs.bodies.len() - 1);
    }

    /// The boundary whose check has just ended.
    pub(super) fn boundary(&mut self, proofs: &Proofs) {
        self.boundaries.push(proofs.bodies.len() - 2);
    }
}

/// A verdict for each policy that is required of a control, with the control
/// of the program that it is required of.
pub(super) type Verdicts = Vec<(ControlId, Result<(), Error>)>;

/// Checks the policies in force. `bodies` says where the solvers of `program`
/// are in `proofs`. The certificates of the policies that hold go there too.
pub(super) fn check(
    program: &Program,
    boundary_may_fault: &[bool],
    bodies: &Bodies,
    proofs: &mut Proofs,
) -> Result<Verdicts, Error> {
    for resource in &program.resources {
        if let Some(&policy) = resource.keeps.first() {
            return Err(Error {
                control: resource.name.clone(),
                line: 0,
                clause: "PL7",
                message: format!(
                    "`{}` keeps the policy `{}`, and the checker has no rule for the policies of resources yet",
                    resource.name, program.policies[policy].name
                ),
                counterexample: None,
            });
        }
    }
    let (closed, templates) = closing::closed_with_templates(program);
    let mut solvers = std::mem::take(&mut proofs.bodies);
    let kept = std::mem::take(&mut proofs.kept);
    let mut skeletons = Skeletons::of(
        &closed,
        &templates,
        boundary_may_fault,
        bodies,
        &kept,
        &mut solvers,
    );
    let mut judge = Judge {
        program: &closed,
        skeletons: &skeletons,
        kernels: solvers.iter().map(|_| Kernel::new()).collect(),
        solvers,
        kept,
        proofs,
        possible: HashMap::new(),
    };
    let mut proved = Vec::new();
    let mut verdicts = Vec::new();
    for (id, control) in closed.controls.iter().enumerate() {
        // Nothing invokes a control with callable parameters in the closed
        // program.
        if control.body.is_none() || control.takes_callable() || judge.calls_refused(id) {
            continue;
        }
        for &policy in &control.satisfies {
            let verdict = judge.policy(id, policy).map(|proof| proved.push(proof));
            verdicts.push((templates[id], verdict));
        }
    }
    let solvers = judge.solvers;
    proofs.bodies = solvers;
    let named: BTreeSet<usize> = proved
        .iter()
        .flat_map(|proof: &PolicyProof| {
            let walked = proof.table.beginnings.iter().map(|begins| begins.body);
            walked.chain(proof.table.silent.iter().copied())
        })
        .collect();
    skeletons.bodies.retain(|body, _| named.contains(body));
    proofs.policies = Policed {
        skeletons: skeletons.bodies,
        proofs: proved,
    };
    Ok(verdicts)
}

/// What the steps of a body run.
fn entered(skeleton: &Skeleton) -> impl Iterator<Item = Enters> {
    let steps = skeleton.blocks.iter().flatten();
    steps.flat_map(|step| match &step.act {
        Act::Run { enters, .. } => vec![*enters],
        Act::Supervise {
            work, contingency, ..
        } => [*work, *contingency]
            .map(|body| Enters {
                event: None,
                body: Some(body),
            })
            .to_vec(),
        Act::Task(named) => named.clone(),
        _ => Vec::new(),
    })
}

/// The bodies of a program, for the policies that are checked in them.
struct Judge<'p> {
    /// The closed program.
    program: &'p Program,
    skeletons: &'p Skeletons,
    proofs: &'p mut Proofs,
    solvers: Vec<Solver>,
    kernels: Vec<Kernel>,
    kept: BTreeMap<usize, Kept>,
    /// Whether the histories of a formula can happen in a body, where that
    /// was asked.
    possible: HashMap<(usize, Formula), bool>,
}

impl<'p> Judge<'p> {
    /// Whether a body that runs under `control` was refused by itself.
    fn calls_refused(&self, control: ControlId) -> bool {
        let mut seen = BTreeSet::from([control]);
        let mut pending = vec![control];
        while let Some(body) = pending.pop() {
            let Some(skeleton) = self.skeletons.bodies.get(&body) else {
                return true;
            };
            let below = entered(skeleton).filter_map(|enters| enters.body);
            pending.extend(below.filter(|body| seen.insert(*body)));
        }
        false
    }

    /// The bodies that are not silent for a policy ([PL2]).
    fn loud(&self, machine: &Machine) -> BTreeSet<usize> {
        let lines = machine.states.iter().flat_map(|state| state.lines.keys());
        let events: BTreeSet<PolicyEvent> = lines.copied().collect();
        let mut loud = BTreeSet::new();
        loop {
            let is_step = |enters: Enters| {
                enters.event.is_some_and(|event| events.contains(&event))
                    || enters.body.is_some_and(|body| loud.contains(&body))
            };
            let bodies = self.skeletons.bodies.iter();
            let more: BTreeSet<usize> = bodies
                .filter(|(_, skeleton)| entered(skeleton).any(is_step))
                .map(|(body, _)| *body)
                .collect();
            if more == loud {
                return loud;
            }
            loud = more;
        }
    }

    /// Asks a question about the body `at`, whose own check is over.
    fn ask<T>(&mut self, at: usize, question: impl FnOnce(&mut Proofs, &mut Solver) -> T) -> T {
        self.proofs.asked = Some(at);
        std::mem::swap(&mut self.proofs.kernel, &mut self.kernels[at]);
        let answer = question(self.proofs, &mut self.solvers[at]);
        std::mem::swap(&mut self.proofs.kernel, &mut self.kernels[at]);
        self.proofs.asked = None;
        answer
    }

    /// Checks `policy`, which is required of `control`, and gives its
    /// certificate.
    fn policy(&mut self, control: ControlId, policy: usize) -> Result<PolicyProof, Error> {
        let policy = &self.program.policies[policy];
        let machine = skeletons::machine(policy, &self.program.controls[control].contract);
        let mut check = Check {
            loud: self.loud(&machine),
            judge: self,
            machine,
            policy,
            of: control,
            found: Vec::new(),
            places: BTreeMap::new(),
            pending: BTreeSet::new(),
        };
        check.begin(control, 0, None);
        // The last one found comes first: what it calls is found after it, and
        // it waits until that is walked.
        while let Some(next) = check.pending.pop_last() {
            check.walk(next, false)?;
        }
        for next in 0..check.found.len() {
            check.walk(next, true)?;
        }
        let proof = check.proof();
        self.validate(&proof).map_err(|error| Error {
            control: self.skeletons.bodies[&control].name.clone(),
            line: 0,
            clause: "V1",
            message: kernel_message(&error),
            counterexample: None,
        })?;
        Ok(proof)
    }

    /// Has the kernel hold a table to the rules ([V6]).
    fn validate(&mut self, proof: &PolicyProof) -> Result<(), String> {
        let tables: Vec<Query> = self
            .solvers
            .iter()
            .map(|solver| solver.query(bdd::TRUE))
            .collect();
        kernel::validate_policy(&self.skeletons.bodies, proof, &tables, &mut self.kernels)
    }
}

/// The first statement found that leads to a beginning, and the histories on
/// which it does.
#[derive(Clone, Copy)]
struct Way {
    from: usize,
    line: u32,
    place: StatementPlace,
    histories: Formula,
    /// The state before the statement.
    state: StateId,
}

/// A body with a state in which it can begin.
struct Found {
    beginning: Beginning,
    way: Option<Way>,
    /// The bodies whose walk reads the summary.
    users: BTreeSet<usize>,
}

/// Adds histories to those of a state. A state that no history has is left
/// out.
fn add(diagram: &mut Bdd, states: &mut States, state: StateId, histories: Formula) {
    if histories != bdd::FALSE {
        let known = states.entry(state).or_insert(bdd::FALSE);
        *known = diagram.or(*known, histories);
    }
}

/// `Rᵢ(q) = Lᵢ(q) ∧ gᵢ` for each state.
fn within(diagram: &mut Bdd, states: &States, guard: Formula) -> States {
    let both = states
        .iter()
        .map(|(&state, &histories)| (state, diagram.and(histories, guard)));
    both.filter(|(_, histories)| *histories != bdd::FALSE)
        .collect()
}

/// The walk of a body.
struct Walk<'p> {
    /// The place of the beginning in [`Check::found`]. The first is that of
    /// the control that the policy is required of.
    from: usize,
    body: usize,
    skeleton: &'p Skeleton,
    /// Whether the obligations are asked.
    asks: bool,
    place: StatementPlace,
    line: u32,
    summary: Summary,
    /// For each lexical boundary whose work is walked, innermost last, the
    /// states in which a statement of it may fault ([PL4]).
    faults: Vec<States>,
    /// The states that go round in each loop whose body is walked ([PL3]).
    rounds: BTreeMap<usize, States>,
    /// For each of these loops, innermost last, the states of its `□`.
    leaves: Vec<States>,
    /// `H` of each loop, for the states in which the loop began.
    heads: BTreeMap<(usize, States), States>,
}

/// A way in which an operation completes: an alternative, or a fault.
type Completes = Option<usize>;

/// The check of one policy of one control.
struct Check<'j, 'p> {
    judge: &'j mut Judge<'p>,
    machine: Machine,
    /// The policy as it is written, for what a refusal says.
    policy: &'p PolicyDef,
    of: ControlId,
    /// The bodies that are not silent.
    loud: BTreeSet<usize>,
    /// The bodies that run under the control, each with a state in which it
    /// can begin, in the order in which they were found.
    found: Vec<Found>,
    /// Where each is, but for the first: a call of the control that the
    /// policy is required of is another beginning.
    places: BTreeMap<(usize, StateId), usize>,
    /// Those to walk again: what they read has grown.
    pending: BTreeSet<usize>,
}

impl<'p> Check<'_, 'p> {
    /// Adds a beginning, and gives its place.
    fn begin(&mut self, body: usize, state: StateId, way: Option<Way>) -> usize {
        let at = self.found.len();
        self.found.push(Found {
            beginning: Beginning {
                body,
                state,
                heads: BTreeMap::new(),
                summary: Summary::default(),
            },
            way,
            users: BTreeSet::new(),
        });
        self.pending.insert(at);
        at
    }

    /// The summary of a body that begins at this statement ([PL2]).
    fn summary(&mut self, walk: &Walk, body: usize, state: StateId, way: Way) -> Summary {
        let at = match self.places.get(&(body, state)) {
            Some(at) => *at,
            None => {
                let at = self.begin(body, state, Some(way));
                self.places.insert((body, state), at);
                at
            }
        };
        self.found[at].users.insert(walk.from);
        self.found[at].beginning.summary.clone()
    }

    /// What was found, once every body was walked ([V6]).
    fn proof(self) -> PolicyProof {
        let mut silent = BTreeSet::new();
        let mut pending: Vec<usize> = self.found.iter().map(|one| one.beginning.body).collect();
        let skeletons = self.judge.skeletons;
        while let Some(body) = pending.pop() {
            for step in skeletons.bodies[&body].blocks.iter().flatten() {
                let below: Vec<usize> = match &step.act {
                    Act::Supervise {
                        work, contingency, ..
                    } => vec![*work, *contingency],
                    Act::Run { enters, .. } => enters.body.into_iter().collect(),
                    // Only a silent body can have a task.
                    Act::Task(named) => named.iter().filter_map(|enters| enters.body).collect(),
                    _ => Vec::new(),
                };
                if !below.iter().any(|body| self.loud.contains(body)) {
                    pending.extend(below.into_iter().filter(|body| silent.insert(*body)));
                }
            }
        }
        PolicyProof {
            machine: self.machine,
            root: self.of,
            table: Table {
                silent,
                beginnings: self.found.into_iter().map(|one| one.beginning).collect(),
            },
        }
    }

    fn walk(&mut self, from: usize, asks: bool) -> Result<(), Error> {
        let (body, state) = {
            let beginning = &self.found[from].beginning;
            (beginning.body, beginning.state)
        };
        let mut walk = Walk {
            from,
            body,
            skeleton: &self.judge.skeletons.bodies[&body],
            asks,
            place: (0, 0),
            line: 0,
            summary: Summary::default(),
            faults: Vec::new(),
            rounds: BTreeMap::new(),
            leaves: Vec::new(),
            heads: BTreeMap::new(),
        };
        self.block(&mut walk, 0, States::from([(state, bdd::TRUE)]))?;
        let found = &mut self.found[from];
        if walk.summary != found.beginning.summary {
            found.beginning.summary = walk.summary;
            self.pending.extend(&found.users);
        }
        Ok(())
    }

    fn diagram(&mut self, walk: &Walk) -> &mut Bdd {
        &mut self.judge.solvers[walk.skeleton.tables].bdd
    }

    /// Walks the steps of a block from `L₁ = live`, and gives `Lₙ₊₁`
    /// ([PL1]).
    fn block(
        &mut self,
        walk: &mut Walk<'p>,
        block: usize,
        mut live: States,
    ) -> Result<States, Error> {
        let skeletons = self.judge.skeletons;
        for (index, step) in walk.skeleton.blocks[block].iter().enumerate() {
            let reach = within(self.diagram(walk), &live, step.guard);
            if reach.is_empty() {
                continue;
            }
            walk.place = (block, skeletons.places[&walk.body][block][index]);
            walk.line = step.line;
            let after = self.step(walk, &step.act, &reach)?;
            let diagram = self.diagram(walk);
            let not_run = diagram.not(step.guard);
            live = within(diagram, &live, not_run);
            for (state, histories) in after {
                add(diagram, &mut live, state, histories);
            }
        }
        Ok(live)
    }

    /// The states of the histories that ran the statement. None are left after
    /// a terminator.
    fn step(&mut self, walk: &mut Walk<'p>, act: &'p Act, reach: &States) -> Result<States, Error> {
        match act {
            Act::Run {
                enters,
                atoms,
                faults,
            } => return self.operation(walk, *enters, atoms, *faults, reach),
            // [PL3]: the state goes with the `□` that left the loop. `Ω` says
            // which alternative that is ([K8]).
            Act::Loop { block, inside } => return self.loop_leaves(walk, *block, inside, reach),
            Act::Boundary { work, contingency } => {
                walk.faults.push(States::new());
                let end = self.block(walk, *work, reach.clone())?;
                // [PL4]: the contingency begins where the work may fault.
                let faulted = walk.faults.pop().expect("the faults of this boundary");
                if !faulted.is_empty() {
                    self.block(walk, *contingency, faulted)?;
                }
                return Ok(end);
            }
            Act::Supervise {
                work,
                contingency,
                faults,
            } => return self.supervise(walk, (*work, *contingency), *faults, reach),
            Act::Again(block) => self.go_round(walk, *block, reach)?,
            Act::Leave => {
                let diagram = &mut self.judge.solvers[walk.skeleton.tables].bdd;
                let innermost = walk.leaves.last_mut().expect("`□` in a loop");
                for (&state, &histories) in reach {
                    add(diagram, innermost, state, histories);
                }
            }
            Act::Exit(alternative) => self.exit(walk, *alternative, reach)?,
            Act::Fault => {
                for (&state, &histories) in reach {
                    self.fault(walk, state, histories)?;
                }
            }
            // The end of a run asks nothing ([E-Settle]), and after that of a
            // body of a named boundary its caller goes on.
            Act::End => {
                if walk.skeleton.is_boundary {
                    for (&state, &histories) in reach {
                        if self.happens(walk, histories, "PL4")? {
                            walk.summary.on.insert(state);
                        }
                    }
                }
            }
            Act::Never => {}
            Act::Task(_) => return Err(self.tasks(walk)),
        }
        Ok(States::new())
    }

    /// An operation that runs in the states `reach`, with the atom of each
    /// alternative of its contract ([PL1], [PL2]).
    fn operation(
        &mut self,
        walk: &mut Walk<'p>,
        enters: Enters,
        atoms: &[usize],
        faults: bool,
        reach: &States,
    ) -> Result<States, Error> {
        let program = self.judge.program;
        let (name, contract) = match enters.event {
            Some(PolicyEvent::Control(id) | PolicyEvent::Given(id, _)) => {
                let control = &program.controls[id];
                (control.name.as_str(), control.contract.as_slice())
            }
            Some(PolicyEvent::Emit) | None => ("emit", [].as_slice()),
        };
        let walked = enters.body.filter(|body| self.loud.contains(body));
        let mut after = States::new();
        for (&state, &histories) in reach {
            if self.rule(state, enters) == Some(&PolicyRule::Forbidden) {
                let (at, why) = (self.state(state), self.because(state, enters));
                self.forbid(walk, histories, || format!("`{name}` may begin {at}{why}"))?;
                continue;
            }
            // How the operation can complete, and the state that the policy is
            // in then.
            let mut completions: Vec<(Completes, StateId)> = Vec::new();
            if let Some(callee) = walked {
                if !self.happens(walk, histories, "PL2")? {
                    continue;
                }
                let way = way(walk, state, histories);
                let summary = self.summary(walk, callee, state, way);
                let exits = summary.exits.iter().map(|&(a, ends)| (Some(a), ends));
                completions.extend(exits.chain(summary.faults.iter().map(|&ends| (None, ends))));
            } else {
                completions.extend((0..atoms.len()).map(|a| (Some(a), state)));
                completions.extend(faults.then_some((None, state)));
            }
            for (with, ends) in completions {
                let diagram = self.diagram(walk);
                let on = match with {
                    Some(alternative) => {
                        let atom = diagram.variable(atoms[alternative]);
                        diagram.and(histories, atom)
                    }
                    None => histories,
                };
                match self.target(ends, enters, with) {
                    Ok(next) if with.is_some() => add(self.diagram(walk), &mut after, next, on),
                    Ok(next) => self.fault(walk, next, on)?,
                    Err(why) => {
                        let at = self.state(ends);
                        self.forbid(walk, on, || {
                            let with = match with {
                                None => "fault",
                                Some(a) => contract.get(a).map_or("done", |with| &with.name),
                            };
                            format!("`{name}` may complete with `{with}` {at}{why}")
                        })?;
                    }
                }
            }
        }
        Ok(after)
    }

    /// The line that a state has for an operation.
    fn rule(&self, state: StateId, enters: Enters) -> Option<&PolicyRule> {
        self.machine.states[state].lines.get(&enters.event?)
    }

    /// The line that forbids an operation, as it is written.
    fn because(&self, state: StateId, enters: Enters) -> String {
        let line = enters
            .event
            .and_then(|event| self.policy.line(state, event));
        match line.and_then(|line| line.effect.as_ref()) {
            Some(effect) => format!(": `uses {effect} → ⊥`"),
            None => ", which forbids it".to_string(),
        }
    }

    /// `δ(q, v, a)`, or why the policy forbids it.
    fn target(&self, state: StateId, enters: Enters, with: Completes) -> Result<StateId, String> {
        let Some(rule) = self.rule(state, enters) else {
            return Ok(state);
        };
        let target = match (rule, with) {
            (PolicyRule::Forbidden, _) => return Err(self.because(state, enters)),
            (PolicyRule::Steps { alternatives, .. }, Some(alternative)) => {
                alternatives[alternative]
            }
            (PolicyRule::Steps { fault, .. }, None) => {
                fault.expect("the line of an operation that faults")
            }
        };
        match target {
            PolicyTarget::State(next) => Ok(next),
            PolicyTarget::Forbidden => Err(", which leads to `⊥`".to_string()),
        }
    }

    /// `supervise b` ([PL4]): the work begins here, and the contingency where
    /// the work may fault. It has no alternatives, so what goes on goes on on
    /// all histories of the statement.
    fn supervise(
        &mut self,
        walk: &mut Walk<'p>,
        (work, contingency): (usize, usize),
        faults: bool,
        reach: &States,
    ) -> Result<States, Error> {
        if ![work, contingency]
            .iter()
            .any(|body| self.loud.contains(body))
        {
            if faults {
                for (&state, &histories) in reach {
                    self.fault(walk, state, histories)?;
                }
            }
            return Ok(reach.clone());
        }
        let mut after = States::new();
        for (&state, &histories) in reach {
            if !self.happens(walk, histories, "PL2")? {
                continue;
            }
            let way = way(walk, state, histories);
            let work = self.summary(walk, work, state, way);
            let (mut on, mut faults) = (work.on, BTreeSet::new());
            for begins in work.faults {
                let end = self.summary(walk, contingency, begins, way);
                on.extend(end.on);
                faults.extend(end.faults);
            }
            for next in on {
                add(self.diagram(walk), &mut after, next, histories);
            }
            for next in faults {
                self.fault(walk, next, histories)?;
            }
        }
        Ok(after)
    }

    /// A statement that may fault in `state`: the contingency around it
    /// begins there, or the body ends.
    fn fault(
        &mut self,
        walk: &mut Walk<'p>,
        state: StateId,
        histories: Formula,
    ) -> Result<(), Error> {
        if let Some(faults) = walk.faults.last_mut() {
            let diagram = &mut self.judge.solvers[walk.skeleton.tables].bdd;
            add(diagram, faults, state, histories);
        } else if walk.from != 0 && self.happens(walk, histories, "PL2")? {
            // Nothing goes on after the end of the control that the policy is
            // required of, and a fault is no exit ([E-Settle]).
            walk.summary.faults.insert(state);
        }
        Ok(())
    }

    /// `■ a`: a triple of the summary ([PL2]), and at the control that the
    /// policy is required of an obligation ([PL6]).
    fn exit(
        &mut self,
        walk: &mut Walk<'p>,
        alternative: usize,
        reach: &States,
    ) -> Result<(), Error> {
        for (&state, &histories) in reach {
            if walk.from != 0 {
                if self.happens(walk, histories, "PL2")? {
                    walk.summary.exits.insert((alternative, state));
                }
                continue;
            }
            if !self.machine.states[state].no_exit.contains(&alternative) {
                continue;
            }
            let control = &self.judge.program.controls[self.of];
            let with = &control.contract[alternative].name;
            let line = if self.policy.states[state].no_exit_with.contains(with) {
                format!("■ {with} → ⊥")
            } else {
                "■ → ⊥".to_string()
            };
            let at = self.state(state);
            self.forbid(walk, histories, || {
                format!("`{}` may exit with `{with}` {at}: `{line}`", control.name)
            })?;
        }
        Ok(())
    }

    /// `↑ ℓ` and `recover ↑ ℓ` ([PL3]): the states go round without what is
    /// known of this iteration.
    fn go_round(&mut self, walk: &mut Walk<'p>, block: usize, reach: &States) -> Result<(), Error> {
        for (&state, &histories) in reach {
            if self.happens(walk, histories, "PL3")? {
                let rounds = walk.rounds.get_mut(&block).expect("a loop around `↑`");
                let diagram = &mut self.judge.solvers[walk.skeleton.tables].bdd;
                add(diagram, rounds, state, histories);
            }
        }
        Ok(())
    }

    /// Finds `H` of a loop that begins in the states `reach`, and gives the
    /// states that leave it ([PL3]).
    fn loop_leaves(
        &mut self,
        walk: &mut Walk<'p>,
        block: usize,
        inside: &BTreeSet<usize>,
        reach: &States,
    ) -> Result<States, Error> {
        let begins = (block, reach.clone());
        if !walk.heads.contains_key(&begins) {
            let asks = std::mem::replace(&mut walk.asks, false);
            let mut head = reach.clone();
            loop {
                let (rounds, _) = self.iteration(walk, block, &head)?;
                let mut next = head.clone();
                for (state, histories) in rounds {
                    let diagram = self.diagram(walk);
                    let around = diagram.exists(histories, inside);
                    add(diagram, &mut next, state, around);
                }
                if next == head {
                    break;
                }
                head = next;
            }
            walk.heads.insert(begins.clone(), head);
            walk.asks = asks;
        }
        let head = walk.heads[&begins].clone();
        if walk.asks {
            // A loop is walked once from here, with the formulas that the
            // loops around it have in the end.
            let heads = &mut self.found[walk.from].beginning.heads;
            heads.insert(block, head.clone());
        }
        Ok(self.iteration(walk, block, &head)?.1)
    }

    /// Walks the body of a loop from `head`: the states that go round, and
    /// those that leave.
    fn iteration(
        &mut self,
        walk: &mut Walk<'p>,
        block: usize,
        head: &States,
    ) -> Result<(States, States), Error> {
        walk.rounds.insert(block, States::new());
        walk.leaves.push(States::new());
        self.block(walk, block, head.clone())?;
        let leaves = walk.leaves.pop().expect("the leaves of this loop");
        let rounds = walk.rounds.remove(&block);
        Ok((rounds.expect("the rounds of this loop"), leaves))
    }

    /// Whether one of `histories` can happen: `Θ ⊭ ¬histories` ([N1]).
    fn happens(
        &mut self,
        walk: &Walk,
        histories: Formula,
        clause: &'static str,
    ) -> Result<bool, Error> {
        let question = (walk.skeleton.tables, histories);
        if let Some(known) = self.judge.possible.get(&question) {
            return Ok(*known);
        }
        let owner = &walk.skeleton.name;
        let excluded = self.judge.ask(question.0, |proofs, solver| {
            let about = "whether a history is feasible";
            proofs.has_no_model(solver, histories, (owner, walk.line), clause, about)
        })?;
        self.judge.possible.insert(question, !excluded);
        Ok(!excluded)
    }

    /// An obligation of [PL6]: `Θ ⊨ ¬histories`, asked once the summaries are
    /// known.
    fn forbid(
        &mut self,
        walk: &Walk,
        histories: Formula,
        message: impl FnOnce() -> String,
    ) -> Result<(), Error> {
        let question = (walk.skeleton.tables, histories);
        if !walk.asks || self.judge.possible.get(&question) == Some(&false) {
            return Ok(());
        }
        let visible = self.judge.kept[&question.0].visible[&walk.place].clone();
        let in_loop = !walk.leaves.is_empty();
        let verdict = self.judge.ask(question.0, |proofs, solver| {
            require_entailment(
                solver,
                histories,
                &walk.skeleton.name,
                walk.line,
                "PL6",
                message(),
                &visible,
                in_loop,
                proofs,
            )
        });
        match verdict {
            Ok(()) => {
                self.judge.possible.insert(question, false);
                Ok(())
            }
            Err(mut error) => {
                if error.clause == "PL6" {
                    error.message.push_str(&self.way_there(walk.from));
                }
                Err(error)
            }
        }
    }

    /// The statements that lead to a body from the control that the policy is
    /// required of, each with a history on which it does ([PL6]).
    fn way_there(&mut self, mut to: usize) -> String {
        let program = self.judge.program;
        let mut steps = Vec::new();
        while let Some(way) = self.found[to].way {
            let Beginning { body, state, .. } = self.found[to].beginning;
            let caller = &self.judge.skeletons.bodies[&self.found[way.from].beginning.body];
            let at = caller.tables;
            let visible = self.judge.kept[&at].visible[&way.place].clone();
            let decision = self.judge.ask(at, |_, solver| {
                solver.decide(way.histories, &visible, false)
            });
            let history = match decision {
                Decision::Refuted(model) => format!(" {model}"),
                _ => String::new(),
            };
            let named = |state: StateId| &self.policy.states[state].name;
            let step = match body.checked_sub(program.controls.len()) {
                None => {
                    let callee = &program.controls[body].name;
                    format!("calls `{callee}` in the state `{}`", named(state))
                }
                Some(of) => {
                    let boundary: BoundaryId = of / 2;
                    let name = &program.boundaries[boundary].name;
                    let step = format!("supervises `{name}` in the state `{}`", named(way.state));
                    if body == work_of(program, boundary) {
                        step
                    } else {
                        let begins = named(state);
                        format!("{step}, and its contingency begins in the state `{begins}`")
                    }
                }
            };
            steps.push(format!("`{}`:{} {step}{history}", caller.name, way.line));
            to = way.from;
        }
        if steps.is_empty() {
            return String::new();
        }
        steps.reverse();
        format!(" ({})", steps.join("; "))
    }

    fn state(&self, state: StateId) -> String {
        format!(
            "in the state `{}` of the policy `{}` of `{}`",
            self.policy.states[state].name,
            self.policy.name,
            self.judge.program.controls[self.of].name
        )
    }

    /// A statement whose rule is [PL5], which is not written yet.
    fn tasks(&self, walk: &Walk) -> Error {
        Error {
            control: walk.skeleton.name.clone(),
            line: walk.line,
            clause: "PL5",
            message: format!(
                "the policy `{}` of `{}` is checked here, and the checker has no rule for tasks under a policy yet",
                self.policy.name, self.judge.program.controls[self.of].name
            ),
            counterexample: None,
        }
    }
}

/// How the statement of a walk leads to another body.
fn way(walk: &Walk, state: StateId, histories: Formula) -> Way {
    Way {
        from: walk.from,
        line: walk.line,
        place: walk.place,
        histories,
        state,
    }
}
