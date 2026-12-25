//! Policies ([PL1] to [PL4] and [PL6] of `docs/v2/core.md`, section 7.9).
//!
//! A pass over the bodies after each has been checked by itself. It asks its
//! questions with all facts of a body, as the pass over the loans does, so the
//! solver of each body is kept until then. The pass reads the closed program,
//! in which an instance of a control with callable parameters has the sites and
//! the facts of the one body that was checked.
//!
//! One policy of one control is checked at a time. First the summaries are
//! found, by walks that ask only whether a history can happen, until nothing
//! new comes. Then each body is walked once more in each state in which it can
//! begin, and the obligations of [PL6] are asked there.
//!
//! The rules for tasks ([PL5]) and for the policies of resources ([PL7]) are
//! not written yet. A program that needs one is refused by its name.

use super::{
    CaptureAtoms, Error, Proofs, StatementPlace, VisibleVars, require_entailment, selector,
};
use crate::bdd::{self, Bdd, Formula};
use crate::closing;
use crate::facts::{Decision, Solver};
use crate::kernel::Kernel;
use crate::typed::{
    BodyId, BoundaryId, BuiltinOp, Command, ControlBody, ControlId, Operation, PolicyDef,
    PolicyEvent, PolicyLine, PolicyRule, PolicyTarget, Program, SiteId, StateId,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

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
    controls: Vec<Option<usize>>,
    /// That of the work of each boundary. Its contingency follows it.
    boundaries: Vec<usize>,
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
/// are in `proofs`.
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
    let solvers = std::mem::take(&mut proofs.bodies);
    let mut judge = Judge {
        program: &closed,
        templates: &templates,
        boundary_may_fault,
        bodies,
        kernels: solvers.iter().map(|_| Kernel::new()).collect(),
        solvers,
        kept: std::mem::take(&mut proofs.kept),
        proofs,
        possible: HashMap::new(),
        controls: closed
            .controls
            .iter()
            .map(|control| control.body.as_ref().map(Named::of).unwrap_or_default())
            .collect(),
        boundaries: closed
            .boundaries
            .iter()
            .map(|boundary| {
                let mut named = Named::of(&boundary.body);
                named.read(&boundary.contingency);
                named
            })
            .collect(),
    };
    let mut verdicts = Vec::new();
    for (id, control) in closed.controls.iter().enumerate() {
        // Nothing invokes a control with callable parameters in the closed
        // program.
        if control.body.is_none() || control.takes_callable() || judge.calls_refused(id) {
            continue;
        }
        for &policy in &control.satisfies {
            verdicts.push((templates[id], judge.policy(id, policy)));
        }
    }
    let solvers = judge.solvers;
    proofs.bodies = solvers;
    Ok(verdicts)
}

/// What the statements of a body name.
#[derive(Default)]
struct Named {
    controls: BTreeSet<ControlId>,
    boundaries: BTreeSet<BoundaryId>,
    emits: bool,
}

impl Named {
    fn of(body: &ControlBody) -> Self {
        let mut named = Self::default();
        named.read(body);
        named
    }

    fn read(&mut self, body: &ControlBody) {
        for statement in body.bodies.iter().flat_map(|block| &block.statements) {
            match &statement.command {
                Command::Decide { op_kind, .. } => self.operation(op_kind),
                Command::Capture { operation, .. } => self.operation(operation),
                Command::First { operands, .. } => {
                    for operand in operands {
                        self.operation(&operand.op_kind);
                    }
                }
                Command::Spawn { control, .. } => {
                    self.controls.insert(*control);
                }
                Command::Supervise { boundary, .. } => {
                    self.boundaries.insert(*boundary);
                }
                _ => {}
            }
        }
    }

    fn operation(&mut self, operation: &Operation) {
        match operation {
            Operation::Control(id)
            | Operation::AwaitControl(id)
            | Operation::RunControl(id)
            | Operation::AwaitNext(_, id) => {
                self.controls.insert(*id);
            }
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => self.emits = true,
            _ => {}
        }
    }
}

/// The bodies of a program, for the policies that are checked in them.
struct Judge<'p> {
    /// The closed program.
    program: &'p Program,
    /// The control that each control of the closed program is an instance of.
    templates: &'p [ControlId],
    boundary_may_fault: &'p [bool],
    bodies: &'p Bodies,
    proofs: &'p mut Proofs,
    solvers: Vec<Solver>,
    kernels: Vec<Kernel>,
    kept: BTreeMap<usize, Kept>,
    /// Whether the histories of a formula can happen in a body, where that
    /// was asked.
    possible: HashMap<(usize, Formula), bool>,
    /// What each control and each named boundary names.
    controls: Vec<Named>,
    boundaries: Vec<Named>,
}

impl<'p> Judge<'p> {
    /// Whether a body that runs under `control` was refused by itself.
    fn calls_refused(&self, control: ControlId) -> bool {
        let mut seen = BTreeSet::from([control]);
        let mut pending = vec![control];
        let mut entered = BTreeSet::new();
        while let Some(id) = pending.pop() {
            let is_defined = self.program.controls[id].body.is_some();
            if is_defined && self.bodies.controls[self.templates[id]].is_none() {
                return true;
            }
            let mut below = vec![&self.controls[id]];
            while let Some(named) = below.pop() {
                pending.extend(named.controls.iter().filter(|id| seen.insert(**id)));
                let new = named.boundaries.iter().filter(|id| entered.insert(**id));
                below.extend(new.map(|id| &self.boundaries[*id]));
            }
        }
        false
    }

    /// The controls and the boundaries that are not silent for `policy`
    /// ([PL2]), and the operations that it has a line for.
    fn loud(&self, policy: &PolicyDef) -> Loud {
        let lines = policy.states.iter().flat_map(|state| &state.lines);
        let events: BTreeSet<PolicyEvent> = lines.map(|line| line.event).collect();
        let mut loud = Loud {
            controls: vec![false; self.controls.len()],
            boundaries: vec![false; self.boundaries.len()],
            events,
        };
        loop {
            let controls = self.controls.iter().map(|named| loud.names(named));
            let controls: Vec<bool> = controls.collect();
            let boundaries = self.boundaries.iter().map(|named| loud.names(named));
            let boundaries: Vec<bool> = boundaries.collect();
            if (&controls, &boundaries) == (&loud.controls, &loud.boundaries) {
                return loud;
            }
            (loud.controls, loud.boundaries) = (controls, boundaries);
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

    /// Checks `policy`, which is required of `control`.
    fn policy(&mut self, control: ControlId, policy: usize) -> Result<(), Error> {
        let policy = &self.program.policies[policy];
        let mut check = Check {
            loud: self.loud(policy),
            judge: self,
            policy,
            of: control,
            found: Vec::new(),
            places: BTreeMap::new(),
            pending: BTreeSet::new(),
        };
        check.found_at((Unit::Root(control), 0), None);
        // The last one found comes first: what it calls is found after it, and
        // it waits until that is walked.
        while let Some(next) = check.pending.pop_last() {
            check.walk(next, false)?;
        }
        for next in 0..check.found.len() {
            check.walk(next, true)?;
        }
        Ok(())
    }
}

/// What is not silent for a policy ([PL2]).
struct Loud {
    controls: Vec<bool>,
    boundaries: Vec<bool>,
    events: BTreeSet<PolicyEvent>,
}

impl Loud {
    fn names(&self, named: &Named) -> bool {
        let steps =
            |id: &ControlId| self.controls[*id] || self.events.contains(&PolicyEvent::Control(*id));
        named.emits && self.events.contains(&PolicyEvent::Emit)
            || named.controls.iter().any(steps)
            || named.boundaries.iter().any(|id| self.boundaries[*id])
    }
}

/// A body that runs under the control of the policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    /// The control that the policy is required of, where the policy begins.
    Root(ControlId),
    /// A control that is called.
    Called(ControlId),
    /// The two bodies of a named boundary.
    Work(BoundaryId),
    Contingency(BoundaryId),
}

/// A body and a state in which it can begin.
type Beginning = (Unit, StateId);

/// The summary of a body for one state in which it begins ([PL2], [PL4]).
#[derive(Clone, Default, PartialEq, Eq)]
struct Summary {
    exits: BTreeSet<(usize, StateId)>,
    /// Where a body of a named boundary ends by `terminate`.
    on: BTreeSet<StateId>,
    faults: BTreeSet<StateId>,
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

struct Found {
    beginning: Beginning,
    way: Option<Way>,
    summary: Summary,
    /// The bodies whose walk reads the summary.
    users: BTreeSet<usize>,
}

/// The histories on which the policy may be in each state ([PL1]). A state
/// that no history has is left out.
type States = BTreeMap<StateId, Formula>;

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

/// What a statement leaves of the states.
enum After {
    /// Every state is as it was.
    Same,
    /// So it is, and one of the alternatives was selected.
    Decided(Formula),
    /// The states of the histories that ran the statement. None are left
    /// after a terminator.
    States(States),
}

/// The walk of a body.
struct Walk<'p> {
    /// The place of the beginning in [`Check::found`].
    from: usize,
    unit: Unit,
    /// The position of the solver of the body.
    at: usize,
    body: &'p ControlBody,
    /// Whether the obligations are asked.
    asks: bool,
    place: StatementPlace,
    line: u32,
    summary: Summary,
    /// For each lexical boundary whose work is walked, innermost last, the
    /// states in which a statement of it may fault ([PL4]).
    faults: Vec<States>,
    /// The states that go round in each loop whose body is walked ([PL3]).
    rounds: BTreeMap<BodyId, States>,
    /// For each of these loops, innermost last, the states that leave it by
    /// each alternative.
    leaves: Vec<Vec<(usize, States)>>,
    /// `H` of each loop, for the states in which the loop began.
    heads: BTreeMap<(BodyId, States), States>,
    /// The history atoms of each loop body ([PL3]).
    inside: BTreeMap<BodyId, Rc<BTreeSet<usize>>>,
}

/// A way in which an operation completes: an alternative, or a fault.
type Completes = Option<usize>;

/// The check of one policy of one control.
struct Check<'j, 'p> {
    judge: &'j mut Judge<'p>,
    policy: &'p PolicyDef,
    of: ControlId,
    loud: Loud,
    /// The bodies that run under the control, each with a state in which it
    /// can begin, in the order in which they were found.
    found: Vec<Found>,
    places: BTreeMap<Beginning, usize>,
    /// Those to walk again: what they read has grown.
    pending: BTreeSet<usize>,
}

impl<'p> Check<'_, 'p> {
    fn found_at(&mut self, beginning: Beginning, way: Option<Way>) -> usize {
        let next = self.found.len();
        let at = *self.places.entry(beginning).or_insert(next);
        if at == next {
            self.found.push(Found {
                beginning,
                way,
                summary: Summary::default(),
                users: BTreeSet::new(),
            });
            self.pending.insert(at);
        }
        at
    }

    /// The summary of a body that begins at this statement ([PL2]).
    fn summary(&mut self, walk: &Walk, unit: Unit, state: StateId, way: Way) -> Summary {
        let at = self.found_at((unit, state), Some(way));
        self.found[at].users.insert(walk.from);
        self.found[at].summary.clone()
    }

    fn walk(&mut self, from: usize, asks: bool) -> Result<(), Error> {
        let (unit, state) = self.found[from].beginning;
        let program = self.judge.program;
        let bodies = self.judge.bodies;
        let (body, at) = match unit {
            Unit::Root(id) | Unit::Called(id) => (
                program.controls[id].body.as_ref().expect("a body"),
                bodies.controls[self.judge.templates[id]].expect("a control that was checked"),
            ),
            Unit::Work(id) => (&program.boundaries[id].body, bodies.boundaries[id]),
            Unit::Contingency(id) => (
                &program.boundaries[id].contingency,
                bodies.boundaries[id] + 1,
            ),
        };
        let mut walk = Walk {
            from,
            unit,
            at,
            body,
            asks,
            place: (0, 0),
            line: 0,
            summary: Summary::default(),
            faults: Vec::new(),
            rounds: BTreeMap::new(),
            leaves: Vec::new(),
            heads: BTreeMap::new(),
            inside: BTreeMap::new(),
        };
        self.block(&mut walk, 0, States::from([(state, bdd::TRUE)]))?;
        let found = &mut self.found[from];
        if walk.summary != found.summary {
            found.summary = walk.summary;
            self.pending.extend(&found.users);
        }
        Ok(())
    }

    fn diagram(&mut self, walk: &Walk) -> &mut Bdd {
        &mut self.judge.solvers[walk.at].bdd
    }

    fn atom(&mut self, walk: &Walk, site: SiteId, position: usize) -> Formula {
        let atom = self.judge.kept[&walk.at].site_atoms[site][position];
        self.diagram(walk).variable(atom)
    }

    /// Walks the statements of a block from `L₁ = live`, and gives `Lₙ₊₁`
    /// ([PL1]).
    fn block(
        &mut self,
        walk: &mut Walk<'p>,
        block: BodyId,
        mut live: States,
    ) -> Result<States, Error> {
        let body = walk.body;
        for (index, statement) in body.bodies[block].statements.iter().enumerate() {
            let sites = &self.judge.kept[&walk.at].site_atoms;
            let guard = selector(&mut self.judge.solvers[walk.at], sites, &statement.selector);
            let reach = within(self.diagram(walk), &live, guard);
            if reach.is_empty() {
                continue;
            }
            (walk.place, walk.line) = ((block, index), statement.line);
            let after = self.statement(walk, &statement.command, &reach)?;
            let diagram = self.diagram(walk);
            live = match after {
                After::Same => live,
                After::Decided(any) => {
                    let decided = diagram.implies(guard, any);
                    within(diagram, &live, decided)
                }
                After::States(states) => {
                    let not_run = diagram.not(guard);
                    let mut next = within(diagram, &live, not_run);
                    for (state, histories) in states {
                        add(diagram, &mut next, state, histories);
                    }
                    next
                }
            };
        }
        Ok(live)
    }

    fn statement(
        &mut self,
        walk: &mut Walk<'p>,
        command: &'p Command,
        reach: &States,
    ) -> Result<After, Error> {
        match command {
            Command::Bind { .. }
            | Command::Unpack { .. }
            | Command::Assign { .. }
            | Command::AssignPlace { .. }
            | Command::Oblige(_)
            | Command::Test { .. } => return Ok(After::Same),
            Command::Capture { operation, .. } => {
                let atoms = self.judge.kept[&walk.at].capture_atoms[&walk.place].clone();
                let diagram = self.diagram(walk);
                let atoms: Vec<Formula> = atoms
                    .into_iter()
                    .map(|atom| diagram.variable(atom))
                    .collect();
                let after = self.operation(walk, operation, &atoms, reach)?;
                return Ok(after.map_or(After::Same, After::States));
            }
            Command::Decide {
                site,
                op_kind,
                arms,
                ..
            } => {
                let mut atoms = vec![bdd::FALSE; arms.len()];
                let mut any = bdd::FALSE;
                for (position, arm) in arms.iter().enumerate() {
                    let atom = self.atom(walk, *site, position);
                    atoms[arm.alternative] = atom;
                    any = self.diagram(walk).or(any, atom);
                }
                let after = self.operation(walk, op_kind, &atoms, reach)?;
                return Ok(after.map_or(After::Decided(any), After::States));
            }
            Command::Loop { site, body, .. } => {
                let leaves = self.loop_leaves(walk, *body, reach)?;
                let mut after = States::new();
                // [PL3]: the state goes with the `□` that left the loop.
                for (alternative, states) in leaves {
                    let atom = self.atom(walk, *site, alternative);
                    let diagram = self.diagram(walk);
                    for (state, histories) in within(diagram, &states, atom) {
                        add(diagram, &mut after, state, histories);
                    }
                }
                return Ok(After::States(after));
            }
            Command::Boundary {
                site,
                body,
                contingency,
                ..
            } => {
                walk.faults.push(States::new());
                let end = self.block(walk, *body, reach.clone())?;
                // [PL4]: the contingency begins where the work may fault.
                let faulted = walk.faults.pop().expect("the faults of this boundary");
                if !faulted.is_empty() {
                    self.block(walk, *contingency, faulted)?;
                }
                let done = self.atom(walk, *site, 0);
                return Ok(After::States(within(self.diagram(walk), &end, done)));
            }
            Command::Supervise { boundary, .. } => return self.supervise(walk, *boundary, reach),
            Command::Again { body, .. } | Command::Recover { body } => {
                self.go_round(walk, *body, reach)?;
            }
            Command::Leave { alternative, .. } => {
                let innermost = walk.leaves.last_mut().expect("`□` in a loop");
                innermost.push((*alternative, reach.clone()));
            }
            Command::Exit { alternative, .. } => self.exit(walk, *alternative, reach)?,
            Command::Fault { .. } | Command::Escalate => {
                for (&state, &histories) in reach {
                    self.fault(walk, state, histories)?;
                }
            }
            // The end of a run asks nothing ([E-Settle]), and after that of a
            // body of a named boundary its caller goes on.
            Command::Terminate(_) => {
                if let Unit::Work(_) | Unit::Contingency(_) = walk.unit {
                    for (&state, &histories) in reach {
                        if self.happens(walk, histories, "PL4")? {
                            walk.summary.on.insert(state);
                        }
                    }
                }
            }
            Command::Impossible => {}
            Command::First { .. } | Command::Spawn { .. } | Command::Cancel { .. } => {
                return Err(self.tasks(walk));
            }
        }
        Ok(After::States(States::new()))
    }

    /// An operation that runs in the states `reach`, with the atom of each
    /// alternative of its contract ([PL1], [PL2]). Gives nothing where every
    /// state stays as it is.
    fn operation(
        &mut self,
        walk: &mut Walk<'p>,
        operation: &Operation,
        atoms: &[Formula],
        reach: &States,
    ) -> Result<Option<States>, Error> {
        let (event, callee) = match operation {
            Operation::Control(id) => (PolicyEvent::Control(*id), Some(*id)),
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => (PolicyEvent::Emit, None),
            Operation::Builtin { .. } | Operation::Outcome(_) | Operation::Variant { .. } => {
                return Ok(None);
            }
            Operation::AwaitControl(_)
            | Operation::AwaitNext(..)
            | Operation::RunControl(_)
            | Operation::AwaitTake { .. } => return Err(self.tasks(walk)),
            Operation::Parameter { .. } => {
                unreachable!("a parameter of control type in the closed program")
            }
        };
        let program = self.judge.program;
        let faults = callee.is_some_and(|id| program.controls[id].faults);
        let walked = callee.filter(|id| self.loud.controls[*id]);
        if walked.is_none() && !self.loud.events.contains(&event) {
            if faults {
                for (&state, &histories) in reach {
                    self.fault(walk, state, histories)?;
                }
            }
            return Ok(None);
        }
        let name = operation.name(program);
        let mut after = States::new();
        for (&state, &histories) in reach {
            if let Some(line) = self.policy.line(state, event)
                && line.rule == PolicyRule::Forbidden
            {
                let (at, why) = (self.state(state), because(line));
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
                let summary = self.summary(walk, Unit::Called(callee), state, way);
                let exits = summary.exits.iter().map(|&(a, ends)| (Some(a), ends));
                completions.extend(exits.chain(summary.faults.iter().map(|&ends| (None, ends))));
            } else {
                completions.extend((0..atoms.len()).map(|a| (Some(a), state)));
                completions.extend(faults.then_some((None, state)));
            }
            for (with, ends) in completions {
                let on = match with {
                    Some(alternative) => self.diagram(walk).and(histories, atoms[alternative]),
                    None => histories,
                };
                match self.target(ends, event, with) {
                    Ok(next) if with.is_some() => add(self.diagram(walk), &mut after, next, on),
                    Ok(next) => self.fault(walk, next, on)?,
                    Err(why) => {
                        let at = self.state(ends);
                        self.forbid(walk, on, || {
                            let with = match (with, callee) {
                                (None, _) => "fault",
                                (Some(_), None) => "done",
                                (Some(a), Some(id)) => &program.controls[id].contract[a].name,
                            };
                            format!("`{name}` may complete with `{with}` {at}{why}")
                        })?;
                    }
                }
            }
        }
        Ok(Some(after))
    }

    /// `δ(q, v, a)`, or why the policy forbids it.
    fn target(
        &self,
        state: StateId,
        event: PolicyEvent,
        with: Completes,
    ) -> Result<StateId, String> {
        let Some(line) = self.policy.line(state, event) else {
            return Ok(state);
        };
        let target = match (&line.rule, with) {
            (PolicyRule::Forbidden, _) => return Err(because(line)),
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
        boundary: BoundaryId,
        reach: &States,
    ) -> Result<After, Error> {
        if self.judge.program.boundaries[boundary].is_async {
            return Err(self.tasks(walk));
        }
        if !self.loud.boundaries[boundary] {
            if self.judge.boundary_may_fault[boundary] {
                for (&state, &histories) in reach {
                    self.fault(walk, state, histories)?;
                }
            }
            return Ok(After::Same);
        }
        let mut after = States::new();
        for (&state, &histories) in reach {
            if !self.happens(walk, histories, "PL2")? {
                continue;
            }
            let way = way(walk, state, histories);
            let work = self.summary(walk, Unit::Work(boundary), state, way);
            let (mut on, mut faults) = (work.on, BTreeSet::new());
            for begins in work.faults {
                let end = self.summary(walk, Unit::Contingency(boundary), begins, way);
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
        Ok(After::States(after))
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
            add(
                &mut self.judge.solvers[walk.at].bdd,
                faults,
                state,
                histories,
            );
        } else if !matches!(walk.unit, Unit::Root(_)) && self.happens(walk, histories, "PL2")? {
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
            let Unit::Root(control) = walk.unit else {
                if self.happens(walk, histories, "PL2")? {
                    walk.summary.exits.insert((alternative, state));
                }
                continue;
            };
            let control = &self.judge.program.controls[control];
            let with = &control.contract[alternative].name;
            let at = &self.policy.states[state];
            let line = if at.no_exit_with.contains(with) {
                format!("■ {with} → ⊥")
            } else if at.no_exit {
                "■ → ⊥".to_string()
            } else {
                continue;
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
    fn go_round(
        &mut self,
        walk: &mut Walk<'p>,
        target: BodyId,
        reach: &States,
    ) -> Result<(), Error> {
        for (&state, &histories) in reach {
            if !self.happens(walk, histories, "PL3")? {
                continue;
            }
            let inside = self.inside(walk, target);
            let diagram = self.diagram(walk);
            let around = diagram.exists(histories, &inside);
            let rounds = walk.rounds.get_mut(&target).expect("a loop around `↑`");
            add(diagram, rounds, state, around);
        }
        Ok(())
    }

    /// The history atoms of the statements in the body of a loop, and in the
    /// blocks within it.
    fn inside(&mut self, walk: &mut Walk<'p>, target: BodyId) -> Rc<BTreeSet<usize>> {
        if let Some(inside) = walk.inside.get(&target) {
            return inside.clone();
        }
        let is_inside = |mut block: BodyId| {
            loop {
                if block == target {
                    return true;
                }
                match walk.body.bodies[block].parent {
                    Some(parent) => block = parent,
                    None => return false,
                }
            }
        };
        let kept = &self.judge.kept[&walk.at];
        let sites = walk.body.sites.iter().zip(&kept.site_atoms);
        let sites = sites.filter(|(site, _)| is_inside(site.body));
        let captures = kept.capture_atoms.iter();
        let captures = captures.filter(|(place, _)| is_inside(place.0));
        let atoms = sites.map(|(_, atoms)| atoms);
        let atoms: BTreeSet<usize> = atoms
            .chain(captures.map(|(_, atoms)| atoms))
            .flatten()
            .copied()
            .collect();
        walk.inside.entry(target).or_insert(Rc::new(atoms)).clone()
    }

    /// Finds `H` of a loop that begins in the states `reach`, and gives the
    /// states that leave it by each alternative ([PL3]).
    fn loop_leaves(
        &mut self,
        walk: &mut Walk<'p>,
        body: BodyId,
        reach: &States,
    ) -> Result<Vec<(usize, States)>, Error> {
        let begins = (body, reach.clone());
        if !walk.heads.contains_key(&begins) {
            let asks = std::mem::replace(&mut walk.asks, false);
            let mut head = reach.clone();
            loop {
                let (rounds, leaves) = self.iteration(walk, body, &head)?;
                let mut next = head.clone();
                for (state, histories) in rounds {
                    add(self.diagram(walk), &mut next, state, histories);
                }
                if next == head {
                    walk.heads.insert(begins, head);
                    walk.asks = asks;
                    if !asks {
                        return Ok(leaves);
                    }
                    break;
                }
                head = next;
            }
        }
        let head = walk.heads[&(body, reach.clone())].clone();
        Ok(self.iteration(walk, body, &head)?.1)
    }

    /// Walks the body of a loop from `head`: the states that go round, and
    /// those that leave.
    fn iteration(
        &mut self,
        walk: &mut Walk<'p>,
        body: BodyId,
        head: &States,
    ) -> Result<(States, Vec<(usize, States)>), Error> {
        walk.rounds.insert(body, States::new());
        walk.leaves.push(Vec::new());
        self.block(walk, body, head.clone())?;
        let leaves = walk.leaves.pop().expect("the leaves of this loop");
        let rounds = walk.rounds.remove(&body);
        Ok((rounds.expect("the rounds of this loop"), leaves))
    }

    /// Whether one of `histories` can happen: `Θ ⊭ ¬histories` ([N1]).
    fn happens(
        &mut self,
        walk: &Walk,
        histories: Formula,
        clause: &'static str,
    ) -> Result<bool, Error> {
        let question = (walk.at, histories);
        if let Some(known) = self.judge.possible.get(&question) {
            return Ok(*known);
        }
        let owner = self.owner(walk.unit);
        let excluded = self.judge.ask(walk.at, |proofs, solver| {
            let about = "whether a history is feasible";
            proofs.has_no_model(solver, histories, (&owner, walk.line), clause, about)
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
        let question = (walk.at, histories);
        if !walk.asks || self.judge.possible.get(&question) == Some(&false) {
            return Ok(());
        }
        let owner = self.owner(walk.unit);
        let visible = self.judge.kept[&walk.at].visible[&walk.place].clone();
        let in_loop = !walk.leaves.is_empty();
        let verdict = self.judge.ask(walk.at, |proofs, solver| {
            require_entailment(
                solver,
                histories,
                &owner,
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
            let (unit, begins) = self.found[to].beginning;
            let (caller, _) = self.found[way.from].beginning;
            let at = match caller {
                Unit::Root(id) | Unit::Called(id) => {
                    self.judge.bodies.controls[self.judge.templates[id]].expect("a body")
                }
                Unit::Work(id) => self.judge.bodies.boundaries[id],
                Unit::Contingency(id) => self.judge.bodies.boundaries[id] + 1,
            };
            let visible = self.judge.kept[&at].visible[&way.place].clone();
            let decision = self.judge.ask(at, |_, solver| {
                solver.decide(way.histories, &visible, false)
            });
            let history = match decision {
                Decision::Refuted(model) => format!(" {model}"),
                _ => String::new(),
            };
            let named = |state: StateId| &self.policy.states[state].name;
            let step = match unit {
                Unit::Root(id) | Unit::Called(id) => {
                    let callee = &program.controls[id].name;
                    format!("calls `{callee}` in the state `{}`", named(begins))
                }
                Unit::Work(id) => {
                    let boundary = &program.boundaries[id].name;
                    format!("supervises `{boundary}` in the state `{}`", named(begins))
                }
                Unit::Contingency(id) => format!(
                    "supervises `{}` in the state `{}`, and its contingency begins in the state `{}`",
                    program.boundaries[id].name,
                    named(way.state),
                    named(begins)
                ),
            };
            steps.push(format!(
                "`{}`:{} {step}{history}",
                self.owner(caller),
                way.line
            ));
            to = way.from;
        }
        if steps.is_empty() {
            return String::new();
        }
        steps.reverse();
        format!(" ({})", steps.join("; "))
    }

    /// The declaration that a body belongs to, as an error names it.
    fn owner(&self, unit: Unit) -> String {
        let program = self.judge.program;
        match unit {
            Unit::Root(id) | Unit::Called(id) => {
                program.controls[self.judge.templates[id]].name.clone()
            }
            Unit::Work(id) => program.boundaries[id].name.clone(),
            Unit::Contingency(id) => format!("{} contingency", program.boundaries[id].name),
        }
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
            control: self.owner(walk.unit),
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

/// The line that forbids, as it is written.
fn because(line: &PolicyLine) -> String {
    match &line.effect {
        Some(effect) => format!(": `uses {effect} → ⊥`"),
        None => ", which forbids it".to_string(),
    }
}
