//! Policies ([PL1] to [PL6] of `docs/v2/core.md`, section 7.9).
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
//! The turns of tasks are found with the summaries ([PL5]): what one thread
//! can do in a turn is written down where its turn ends, and each body that
//! waits is walked again when that grows.
//!
//! The behavior of a control is checked by the same walks, as a policy that is
//! required of it, forbids what it has no line for, and sees one thread
//! ([PL8]).
//!
//! The policies of resources ([PL7]) are checked after these, by
//! `check/resources.rs`.

use super::flows::{self, Flows};
use super::resources;
use super::skeletons::{self, Skeletons, work_of};
use super::{
    CaptureAtoms, Error, Proofs, StatementPlace, VisibleVars, kernel_message, require_entailment,
};
use crate::bdd::{self, Bdd, Formula};
use crate::closing;
use crate::facts::{Decision, Solver};
use crate::flow::Followed;
use crate::kernel::{self, Kernel, Query};
use crate::skeleton::{
    Act, Around, At, Beginning, Enters, Machine, Operand, Others, Policed, PolicyProof, Skeleton,
    States, Summary, Table, Turns,
};
use crate::typed::{
    BoundaryId, ControlId, PolicyDef, PolicyEvent, PolicyRule, PolicyTarget, Program, StateId,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// What the check of a body leaves for its policies.
pub(super) struct Kept {
    pub(super) site_atoms: Vec<Vec<usize>>,
    pub(super) capture_atoms: CaptureAtoms,
    /// What the task sets say at each statement where the turn can pass.
    pub(super) around: BTreeMap<StatementPlace, Around>,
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
    // How the resources go that keep a policy ([PL7]).
    let resources = closed.resources.iter().enumerate();
    let followed: Vec<(usize, Flows)> = resources
        .filter(|(_, resource)| !resource.keeps.is_empty())
        .map(|(id, _)| {
            let flows = flows::of(
                &closed,
                id,
                &templates,
                boundary_may_fault,
                bodies,
                &kept,
                &mut solvers,
            );
            (id, flows)
        })
        .collect();
    let mut judge = Judge::new(&closed, &skeletons, (solvers, kept), proofs);
    let mut proved = Vec::new();
    let mut verdicts = Vec::new();
    for (id, control) in closed.controls.iter().enumerate() {
        // Nothing invokes a control with callable parameters in the closed
        // program.
        if control.body.is_none() || control.takes_callable() || judge.calls_refused(id) {
            continue;
        }
        for &policy in control.satisfies.iter().chain(&control.behavior) {
            let verdict = judge.policy(id, policy).map(|proof| proved.push(proof));
            verdicts.push((templates[id], verdict));
        }
    }
    // A resource can go anywhere, so its policies are not asked where a body
    // was refused by itself.
    let is_whole = !(0..closed.controls.len()).any(|id| {
        let control = &closed.controls[id];
        control.body.is_some() && !control.takes_callable() && judge.calls_refused(id)
    });
    let mut kept = Vec::new();
    for (id, flows) in followed.into_iter().filter(|_| is_whole) {
        kept.push(resources::check_all(&mut judge, flows, id)?);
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
        followed: kept,
    };
    Ok(verdicts)
}

/// What a step runs.
fn enters(act: &Act) -> Vec<Enters> {
    match act {
        Act::Run { enters, .. } | Act::Await { enters, .. } | Act::Spawn(enters) => vec![*enters],
        Act::First { operands, .. } => {
            let events = operands.iter().map(|operand| operand.event);
            events.map(|event| Enters { event, body: None }).collect()
        }
        Act::Supervise {
            work, contingency, ..
        } => {
            let bodies = [Some(*work), Some(*contingency)];
            bodies.map(|body| Enters { event: None, body }).to_vec()
        }
        _ => Vec::new(),
    }
}

/// What the steps of a body run.
fn entered(skeleton: &Skeleton) -> impl Iterator<Item = Enters> {
    let steps = skeleton.blocks.iter().flatten();
    steps.flat_map(|step| enters(&step.act))
}

/// What a step runs, as `machine` sees it. A behavior sees no control of the
/// program, but what is done in one. A member is no part of its thread, and
/// `spawn` and `cancel` are what it sees of it ([PL8]).
fn seen(machine: &Machine, act: &Act) -> Vec<Enters> {
    let step = |event| Enters {
        event: Some(event),
        body: None,
    };
    match act {
        _ if !machine.is_behavior => enters(act),
        Act::Spawn(enters) => vec![step(PolicyEvent::Spawn(member(enters)))],
        Act::Cancel(member) => vec![step(PolicyEvent::Cancel(*member))],
        _ => {
            let mut all = enters(act);
            all.iter_mut()
                .filter(|enters| enters.body.is_some())
                .for_each(|enters| enters.event = None);
            all
        }
    }
}

/// The control whose member a `spawn` begins.
fn member(enters: &Enters) -> ControlId {
    match enters.event {
        Some(PolicyEvent::Control(id)) => id,
        _ => unreachable!("a member of a control"),
    }
}

/// Whether an operand of `await first` is an operation of the host.
fn is_of_the_host(operand: &Operand) -> bool {
    matches!(operand.event, Some(PolicyEvent::Control(_)))
}

/// The bodies of a program, for the policies that are checked in them.
pub(super) struct Judge<'p> {
    /// The closed program.
    pub(super) program: &'p Program,
    skeletons: &'p Skeletons,
    proofs: &'p mut Proofs,
    pub(super) solvers: Vec<Solver>,
    kernels: Vec<Kernel>,
    pub(super) kept: BTreeMap<usize, Kept>,
    /// Whether the histories of a formula can happen in a body, where that
    /// was asked.
    possible: HashMap<(usize, Formula), bool>,
    /// For the tables of a body, what the structure says of each atom of a
    /// decision, where that was asked: the other atoms of the decision, and
    /// the formulas about one of these.
    structure: HashMap<usize, Rc<BTreeMap<usize, Told>>>,
}

/// The other atoms of a decision, and the formulas of the structure ([K4],
/// [K5], [K8]) whose last atom is one of them.
#[derive(Default)]
struct Told {
    others: Vec<usize>,
    formulas: Vec<Formula>,
}

impl<'p> Judge<'p> {
    /// `program` is the closed program. The solver of each body, and what its
    /// check left, are by the position of its tables.
    pub(super) fn new(
        program: &'p Program,
        skeletons: &'p Skeletons,
        (solvers, kept): (Vec<Solver>, BTreeMap<usize, Kept>),
        proofs: &'p mut Proofs,
    ) -> Self {
        for (at, solver) in solvers.iter().enumerate() {
            let names: Vec<String> = solver.history_names.iter().enumerate().map(|(i, (s, a))| format!("{i}={s}.{a}")).collect();
            eprintln!("ATOMS {at}: {}", names.join(" "));
        }
        Self {
            program,
            skeletons,
            kernels: solvers.iter().map(|_| Kernel::new()).collect(),
            solvers,
            kept,
            proofs,
            possible: HashMap::new(),
            structure: HashMap::new(),
        }
    }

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
    pub(super) fn loud(&self, machine: &Machine) -> BTreeSet<usize> {
        let lines = machine.states.iter().flat_map(|state| state.lines.keys());
        let events: BTreeSet<PolicyEvent> = lines.copied().collect();
        let mut loud = BTreeSet::new();
        loop {
            // A behavior has a rule for whatever it sees.
            let is_event = |event: PolicyEvent| machine.is_behavior || events.contains(&event);
            let is_step = |enters: Enters| {
                enters.event.is_some_and(is_event)
                    || enters.body.is_some_and(|body| loud.contains(&body))
            };
            let is_loud = |skeleton: &Skeleton| {
                let mut steps = skeleton.blocks.iter().flatten();
                steps.any(|step| seen(machine, &step.act).into_iter().any(is_step))
            };
            let bodies = self.skeletons.bodies.iter();
            let more: BTreeSet<usize> = bodies
                .filter(|(_, skeleton)| is_loud(skeleton))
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

    /// Whether one of `histories` can happen in the body whose tables are at
    /// `tables`: `Θ ⊭ ¬histories` ([N1]).
    pub(super) fn happens(
        &mut self,
        (tables, owner, line): (usize, &str, u32),
        histories: Formula,
        clause: &'static str,
    ) -> Result<bool, Error> {
        let question = (tables, histories);
        if let Some(known) = self.possible.get(&question) {
            return Ok(*known);
        }
        let excluded = self.ask(tables, |proofs, solver| {
            let about = "whether a history is feasible";
            proofs.has_no_model(solver, histories, (owner, line), clause, about)
        })?;
        self.possible.insert(question, !excluded);
        Ok(!excluded)
    }

    /// What a loop keeps of `histories` when it goes round ([PL3]): what they say
    /// of the atoms around the loop, where `inside` are those of its body. Where
    /// the structure excludes some of them, their part is left out, and that they
    /// cannot happen is proved. The structure says of the loop too how this
    /// iteration would leave it, which is another matter in the next one. So
    /// nothing is kept of an atom that `histories` do not name.
    pub(super) fn goes_round(
        &mut self,
        at: (usize, &str, u32),
        histories: Formula,
        inside: &BTreeSet<usize>,
    ) -> Result<Formula, Error> {
        let structure = self.structure(at.0);
        let diagram = &mut self.solvers[at.0].bdd;
        let all = diagram.exists(histories, inside);
        let mut can_be = histories;
        let mut seen = BTreeSet::new();
        let named = diagram.support(histories);
        let mut pending: Vec<usize> = named.iter().copied().collect();
        while let Some(atom) = pending.pop() {
            if !inside.contains(&atom) || !seen.insert(atom) {
                continue;
            }
            let Some(told) = structure.get(&atom) else {
                continue;
            };
            pending.extend(&told.others);
            for &formula in &told.formulas {
                can_be = diagram.and(can_be, formula);
                pending.extend(diagram.support(formula));
            }
        }
        let mut gone = diagram.support(can_be);
        gone.retain(|atom| inside.contains(atom) || !named.contains(atom));
        let less = diagram.exists(can_be, &gone);
        if less == all {
            return Ok(all);
        }
        let gone = diagram.minus(histories, less);
        Ok(match self.happens(at, gone, "PL3")? {
            true => all,
            false => less,
        })
    }

    fn structure(&mut self, tables: usize) -> Rc<BTreeMap<usize, Told>> {
        let (solver, kept) = (&self.solvers[tables], &self.kept[&tables]);
        let known = self.structure.entry(tables).or_insert_with(|| {
            let mut all: BTreeMap<usize, Told> = BTreeMap::new();
            for atoms in kept.site_atoms.iter().chain(kept.capture_atoms.values()) {
                for atom in atoms {
                    all.entry(*atom).or_default().others.clone_from(atoms);
                }
            }
            for &formula in &solver.structure {
                if let Some(last) = solver.bdd.support(formula).last() {
                    all.entry(*last).or_default().formulas.push(formula);
                }
            }
            Rc::new(all)
        });
        known.clone()
    }

    /// An obligation at a statement of that body: `Θ ⊨ ¬histories`.
    pub(super) fn forbid(
        &mut self,
        (tables, owner, line): (usize, &str, u32),
        (place, in_loop, clause): (StatementPlace, bool, &'static str),
        histories: Formula,
        message: impl FnOnce() -> String,
    ) -> Result<(), Error> {
        let question = (tables, histories);
        if self.possible.get(&question) == Some(&false) {
            return Ok(());
        }
        let visible = self.kept[&tables].visible[&place].clone();
        self.ask(tables, |proofs, solver| {
            require_entailment(
                solver,
                histories,
                owner,
                line,
                clause,
                message(),
                &visible,
                in_loop,
                proofs,
            )
        })?;
        self.possible.insert(question, false);
        Ok(())
    }

    /// A history on which a statement of that body leads somewhere.
    pub(super) fn history(
        &mut self,
        tables: usize,
        place: StatementPlace,
        histories: Formula,
    ) -> String {
        let visible = self.kept[&tables].visible[&place].clone();
        let decision = self.ask(tables, |_, solver| {
            solver.decide(histories, &visible, false)
        });
        match decision {
            Decision::Refuted(model) => format!(" {model}"),
            _ => String::new(),
        }
    }

    /// Checks `policy`, which is required of `control`, and gives its
    /// certificate.
    fn policy(&mut self, control: ControlId, policy: usize) -> Result<PolicyProof, Error> {
        let proof = match self.search(control, policy, &BTreeSet::new()) {
            Ok(proof) => proof,
            Err(refused) => return Err(self.least(control, policy, refused)),
        };
        self.validate(&proof).map_err(|error| Error {
            control: self.skeletons.bodies[&control].name.clone(),
            line: 0,
            clause: "V1",
            message: kernel_message(&error),
            counterexample: None,
        })?;
        Ok(proof)
    }

    /// The refusal of a policy that needs no turn that it does not name
    /// ([PL6]). The search is made again as if threads never had some of the
    /// turns that it found, and each that a refusal is left without is out. The
    /// verdict stands: this finds only what the refusal says.
    fn least(&mut self, control: ControlId, policy: usize, refused: Refused) -> Error {
        let found: BTreeSet<Turn> = refused.sources.keys().copied().collect();
        let mut refused = refused;
        // A behavior is of one thread, and has no turns.
        if refused.error.clause != "PL6" || found.is_empty() {
            return refused.error;
        }
        let mut again = |without: &BTreeSet<Turn>| {
            let refused = self.search(control, policy, without).err();
            refused.filter(|refused| refused.error.clause == "PL6")
        };
        if let Some(alone) = again(&found) {
            return alone.error;
        }
        let mut without = BTreeSet::new();
        for turn in found {
            without.insert(turn);
            match again(&without) {
                Some(less) => refused = less,
                None => {
                    without.remove(&turn);
                }
            }
        }
        let Refused { mut error, sources } = refused;
        let policy = &self.program.policies[policy];
        let turns: Vec<String> = sources
            .iter()
            .map(|(turn, source)| self.told(policy, turn, source))
            .collect();
        error.message.push_str(&format!(
            ", after these turns of tasks ({})",
            turns.join("; ")
        ));
        error
    }

    /// What a refusal says of a turn that it needs.
    fn told(&self, policy: &PolicyDef, turn: &Turn, source: &Source) -> String {
        let [begins, ends] = [turn.begins, turn.ends].map(|state| &policy.states[state].name);
        let at = format!(
            "`{}`:{}",
            self.skeletons.bodies[&source.body].name, source.line
        );
        let leads = format!("leads from `{begins}` to `{ends}`");
        match source.how {
            How::Before(then) => format!("{at} {leads} before it {then}"),
            How::Completed(enters, with) => {
                let (name, with) = (self.name(enters), self.with(enters, with));
                format!("{at} {leads} when `{name}` completes with `{with}`")
            }
            How::Cancelled => format!("{at} {leads} when it is cancelled"),
            How::Ended(enters) => {
                let name = self.name(enters);
                format!("{at} spawns `{name}`, whose last turn {leads}")
            }
        }
    }

    /// The name of an operation that a policy can have a line for.
    fn name(&self, enters: Enters) -> String {
        let of = |word: &str, id: ControlId| format!("{word}{}", self.program.controls[id].name);
        match enters.event {
            Some(PolicyEvent::Control(id) | PolicyEvent::Given(id, _)) => of("", id),
            Some(PolicyEvent::Spawn(id)) => of("spawn ", id),
            Some(PolicyEvent::Cancel(id)) => of("cancel ", id),
            Some(PolicyEvent::Next(id)) => of("next ", id),
            Some(PolicyEvent::Emit) | None => "emit".to_string(),
        }
    }

    /// The name of the way in which an operation completes.
    fn with(&self, enters: Enters, with: Completes) -> &'p str {
        match (with, enters.event) {
            (None, _) => "fault",
            (Some(a), Some(PolicyEvent::Control(id) | PolicyEvent::Given(id, _))) => {
                &self.program.controls[id].contract[a].name
            }
            (Some(a), Some(PolicyEvent::Next(id))) => {
                // What `next` has after the alternatives of the member is
                // `empty` ([E-Next]).
                let contract = &self.program.controls[id].contract;
                contract.get(a).map_or("empty", |with| &with.name)
            }
            (Some(_), _) => "done",
        }
    }

    /// Looks for a refusal of `policy`, which is required of `control`, as if
    /// no thread had a turn of `without`. With none left out this is the check
    /// of the policy, and gives its certificate.
    fn search(
        &mut self,
        control: ControlId,
        policy: usize,
        without: &BTreeSet<Turn>,
    ) -> Result<PolicyProof, Refused> {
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
            turns: Turns::default(),
            waiting: BTreeSet::new(),
            without,
            sources: BTreeMap::new(),
        };
        check.begin(control, Others::Nobody, 0, None);
        match check.walk_all() {
            Ok(()) => Ok(check.proof()),
            Err(error) => Err(Refused {
                error,
                sources: check.sources,
            }),
        }
    }

    /// Has the kernel hold a table to the rules ([V6]).
    fn validate(&mut self, proof: &PolicyProof) -> Result<(), String> {
        let tables = tables(&self.solvers);
        kernel::validate_policy(&self.skeletons.bodies, proof, &tables, &mut self.kernels)
    }

    /// The same for the policies that a type of resource keeps.
    pub(super) fn validate_followed(&mut self, followed: &Followed) -> Result<(), String> {
        kernel::validate_followed(followed, &tables(&self.solvers), &mut self.kernels)
    }
}

/// The tables of each body, without a question.
fn tables(solvers: &[Solver]) -> Vec<Query<'_>> {
    let solvers = solvers.iter();
    solvers.map(|solver| solver.query(bdd::TRUE)).collect()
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
    /// What the statement does with the body.
    does: &'static str,
}

/// A turn that leads the policy from one state to another ([PL5]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Turn {
    /// Whether it is one of a thread that was spawned.
    of_member: bool,
    begins: StateId,
    ends: StateId,
}

/// The first statement found at which a turn is written down.
#[derive(Clone, Copy)]
struct Source {
    body: usize,
    line: u32,
    how: How,
}

/// How a statement comes to have a turn.
#[derive(Clone, Copy)]
enum How {
    /// The turn is over before the statement, or cut there, and this is what
    /// it does.
    Before(&'static str),
    /// The host completes what it awaits.
    Completed(Enters, Completes),
    /// Every operation of its `await first` is cancelled.
    Cancelled,
    /// A member that it spawns ends.
    Ended(Enters),
}

/// A refusal, with the turns that were found before it.
struct Refused {
    error: Error,
    sources: BTreeMap<Turn, Source>,
}

/// A body with a state in which it can begin.
struct Found {
    beginning: Beginning,
    way: Option<Way>,
    /// The bodies whose walk reads the summary.
    users: BTreeSet<usize>,
}

/// Adds histories to those of a place. One that no history has is left out.
fn add(diagram: &mut Bdd, states: &mut States, at: At, histories: Formula) {
    if histories != bdd::FALSE {
        let known = states.entry(at).or_insert(bdd::FALSE);
        *known = diagram.or(*known, histories);
    }
}

/// `Rᵢ(q) = Lᵢ(q) ∧ gᵢ` for each place.
fn within(diagram: &mut Bdd, states: &States, guard: Formula) -> States {
    let both = states
        .iter()
        .map(|(&at, &histories)| (at, diagram.and(histories, guard)));
    both.filter(|(_, histories)| *histories != bdd::FALSE)
        .collect()
}

/// The states that `turns` lead to from `state`, in any number ([PL5]).
fn reached<'t>(
    state: StateId,
    turns: impl IntoIterator<Item = &'t (StateId, StateId)> + Clone,
) -> BTreeSet<StateId> {
    let mut reached = BTreeSet::from([state]);
    let mut pending = vec![state];
    while let Some(from) = pending.pop() {
        for &(begins, ends) in turns.clone() {
            if begins == from && reached.insert(ends) {
                pending.push(ends);
            }
        }
    }
    reached
}

/// The walk of a body.
struct Walk<'p> {
    /// The place of the beginning in [`Check::found`]. The first is that of
    /// the control that the policy is required of.
    from: usize,
    body: usize,
    others: Others,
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
    /// The atoms of the body of each of these loops.
    inside: BTreeMap<usize, &'p BTreeSet<usize>>,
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
    places: BTreeMap<(usize, Others, StateId), usize>,
    /// Those to walk again: what they read has grown.
    pending: BTreeSet<usize>,
    /// What the threads do in their turns ([PL5]).
    turns: Turns,
    /// The bodies whose walk reads the turns of others.
    waiting: BTreeSet<usize>,
    /// The turns that no thread has in this search ([`Judge::least`]).
    without: &'j BTreeSet<Turn>,
    /// Where each of the others was found first.
    sources: BTreeMap<Turn, Source>,
}

impl<'p> Check<'_, 'p> {
    /// Finds the summaries and the turns, and asks the obligations.
    fn walk_all(&mut self) -> Result<(), Error> {
        // The last one found comes first: what it calls is found after it, and
        // it waits until that is walked.
        while let Some(next) = self.pending.pop_last() {
            self.walk(next, false)?;
        }
        for next in 0..self.found.len() {
            self.walk(next, true)?;
        }
        Ok(())
    }

    /// Adds a beginning, and gives its place.
    fn begin(&mut self, body: usize, others: Others, state: StateId, way: Option<Way>) -> usize {
        let at = self.found.len();
        self.found.push(Found {
            beginning: Beginning {
                body,
                others,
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
    fn summary(
        &mut self,
        walk: &Walk,
        (body, others): (usize, Others),
        state: StateId,
        way: Way,
    ) -> Summary {
        let at = match self.places.get(&(body, others, state)) {
            Some(at) => *at,
            None => {
                let at = self.begin(body, others, state, Some(way));
                self.places.insert((body, others, state), at);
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
                let below = seen(&self.machine, &step.act).into_iter();
                let below: Vec<usize> = below.filter_map(|enters| enters.body).collect();
                if !below.iter().any(|body| self.loud.contains(body)) {
                    pending.extend(below.into_iter().filter(|body| silent.insert(*body)));
                }
            }
        }
        PolicyProof {
            machine: self.machine,
            root: self.of,
            table: Table {
                turns: self.turns,
                silent,
                beginnings: self.found.into_iter().map(|one| one.beginning).collect(),
            },
        }
    }

    fn walk(&mut self, from: usize, asks: bool) -> Result<(), Error> {
        let (body, others, state) = {
            let beginning = &self.found[from].beginning;
            (beginning.body, beginning.others, beginning.state)
        };
        let mut walk = Walk {
            from,
            body,
            others,
            skeleton: &self.judge.skeletons.bodies[&body],
            asks,
            place: (0, 0),
            line: 0,
            summary: Summary::default(),
            faults: Vec::new(),
            rounds: BTreeMap::new(),
            inside: BTreeMap::new(),
            leaves: Vec::new(),
            heads: BTreeMap::new(),
        };
        self.block(&mut walk, 0, States::from([(At::new(state), bdd::TRUE)]))?;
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
            for (at, histories) in after {
                add(diagram, &mut live, at, histories);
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
            Act::Await {
                enters,
                atoms,
                faults,
                around,
            } => return self.wait(walk, *enters, (atoms, *faults), *around, reach),
            Act::First {
                operands,
                cancelled,
                around,
            } => return self.first(walk, operands, *cancelled, *around, reach),
            Act::Spawn(_) | Act::Cancel(_) if self.machine.is_behavior => {
                let of_a_set = seen(&self.machine, act)[0];
                return self.of_a_set(walk, of_a_set, reach);
            }
            Act::Spawn(enters) => return self.spawn(walk, *enters, reach),
            Act::Cancel(_) => return Ok(reach.clone()),
            Act::Supervise {
                work,
                contingency,
                faults,
                around,
            } => return self.supervise(walk, (*work, *contingency), *faults, *around, reach),
            Act::Again(block) => self.go_round(walk, *block, reach)?,
            Act::Leave => {
                let diagram = &mut self.judge.solvers[walk.skeleton.tables].bdd;
                let innermost = walk.leaves.last_mut().expect("`□` in a loop");
                for (&at, &histories) in reach {
                    add(diagram, innermost, at, histories);
                }
            }
            Act::Exit(alternative) => self.exit(walk, *alternative, reach)?,
            Act::Fault => {
                for (&at, &histories) in reach {
                    self.fault(walk, at, histories)?;
                }
            }
            // The end of a run asks nothing ([E-Settle]), and after that of a
            // body of a named boundary its caller goes on.
            Act::End => {
                if walk.skeleton.is_boundary {
                    for (&at, &histories) in reach {
                        if self.happens(walk, histories, "PL4")? {
                            walk.summary.on.insert(at);
                        }
                    }
                }
            }
            Act::Never => {}
        }
        Ok(States::new())
    }

    /// An operation that runs in the states `reach`, with the atom of each
    /// alternative of its contract ([PL1], [PL2]). No turn passes in it: a run
    /// has tasks of its own, and those around it stand still.
    fn operation(
        &mut self,
        walk: &mut Walk<'p>,
        enters: Enters,
        atoms: &[usize],
        faults: bool,
        reach: &States,
    ) -> Result<States, Error> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            if self.is_forbidden(walk, enters, at.now, histories)? {
                continue;
            }
            // How the operation can complete, and the state that the policy is
            // in then.
            let mut completions: Vec<(Completes, StateId)> = Vec::new();
            if let Some(callee) = self.walked(enters) {
                if !self.happens(walk, histories, "PL2")? {
                    continue;
                }
                let does = match enters.event {
                    Some(PolicyEvent::Control(id)) if self.judge.program.controls[id].is_async => {
                        "runs"
                    }
                    _ => "calls",
                };
                let way = way(walk, at.now, histories, does);
                let summary = self.summary(walk, (callee, Others::Nobody), at.now, way);
                let exits = summary.exits.iter().map(|&(a, ends)| (Some(a), ends.now));
                let faults = summary.faults.iter().map(|&ends| (None, ends.now));
                completions.extend(exits.chain(faults));
            } else {
                completions.extend(ways(atoms, faults).map(|with| (with, at.now)));
            }
            for (with, ends) in completions {
                let on = self.on(walk, histories, atoms, with);
                if let Some(next) = self.completes(walk, enters, with, ends, on)? {
                    self.goes_on(walk, &mut after, with, self.moved(at, next), on)?;
                }
            }
        }
        Ok(after)
    }

    /// `spawn` and `cancel`, for a behavior ([PL8]).
    fn of_a_set(
        &mut self,
        walk: &mut Walk<'p>,
        step: Enters,
        reach: &States,
    ) -> Result<States, Error> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            if self.is_forbidden(walk, step, at.now, histories)? {
                continue;
            }
            if let Some(next) = self.completes(walk, step, Some(0), at.now, histories)? {
                add(self.diagram(walk), &mut after, At::new(next), histories);
            }
        }
        Ok(after)
    }

    /// The policy goes to another state within the turn. A behavior has no
    /// turns.
    fn moved(&self, at: At, now: StateId) -> At {
        if self.machine.is_behavior {
            At::new(now)
        } else {
            at.to(now)
        }
    }

    /// The body that an operation runs, where it is not silent.
    fn walked(&self, enters: Enters) -> Option<usize> {
        enters.body.filter(|body| self.loud.contains(body))
    }

    /// [PL6]: whether the policy forbids that the operation begins in this
    /// state.
    fn is_forbidden(
        &mut self,
        walk: &Walk,
        enters: Enters,
        state: StateId,
        histories: Formula,
    ) -> Result<bool, Error> {
        if self.rule(state, enters) != Some(&PolicyRule::Forbidden) {
            return Ok(false);
        }
        let (at, why) = (self.state(state), self.because(state, enters));
        let name = self.judge.name(enters);
        self.forbid(walk, histories, || format!("`{name}` may begin {at}{why}"))?;
        Ok(true)
    }

    /// `R ∧ d.a`, and `R` for a fault.
    fn on(&mut self, walk: &Walk, histories: Formula, atoms: &[usize], with: Completes) -> Formula {
        let diagram = self.diagram(walk);
        match with {
            Some(alternative) => {
                let atom = diagram.variable(atoms[alternative]);
                diagram.and(histories, atom)
            }
            None => histories,
        }
    }

    /// The operation completes in the state `ends`: the state that this step
    /// leads to, or nothing where the policy forbids it ([PL6]).
    fn completes(
        &mut self,
        walk: &Walk,
        enters: Enters,
        with: Completes,
        ends: StateId,
        on: Formula,
    ) -> Result<Option<StateId>, Error> {
        let why = match self.target(ends, enters, with) {
            Ok(next) => return Ok(Some(next)),
            Err(why) => why,
        };
        let (name, with) = (self.judge.name(enters), self.judge.with(enters, with));
        let at = self.state(ends);
        self.forbid(walk, on, || {
            format!("`{name}` may complete with `{with}` {at}{why}")
        })?;
        Ok(None)
    }

    /// The run goes on after an operation that completed so.
    fn goes_on(
        &mut self,
        walk: &mut Walk<'p>,
        after: &mut States,
        with: Completes,
        at: At,
        on: Formula,
    ) -> Result<(), Error> {
        match with {
            Some(_) => add(self.diagram(walk), after, at, on),
            None => self.fault(walk, at, on)?,
        }
        Ok(())
    }

    /// Who else can have a turn at a statement where it can pass, each with
    /// the histories on which it is so ([PL5]). That no set is available is
    /// asked of the facts, as in [TK5].
    fn others(
        &mut self,
        walk: &Walk,
        around: Around,
        histories: Formula,
    ) -> Result<Vec<(Others, Formula)>, Error> {
        if walk.others != Others::Nobody || self.machine.is_behavior {
            return Ok(vec![(walk.others, histories)]);
        }
        let diagram = self.diagram(walk);
        let not_there = diagram.not(around.sets);
        let with = diagram.and(histories, around.sets);
        let without = diagram.and(histories, not_there);
        let mut parts = Vec::new();
        if with != bdd::FALSE && self.happens(walk, with, "PL5")? {
            parts.push((Others::Spawned, with));
        }
        if without != bdd::FALSE {
            parts.push((Others::Nobody, without));
        }
        Ok(parts)
    }

    /// A thread leads the policy from one state to another where others can
    /// have a turn next ([PL5]). `others` says who they are for this thread.
    fn turn(&mut self, walk: &Walk, others: Others, (begins, ends): (StateId, StateId), how: How) {
        if others == Others::Nobody || begins == ends {
            return;
        }
        let of_member = others == Others::Anyone;
        let turn = Turn {
            of_member,
            begins,
            ends,
        };
        if self.without.contains(&turn) {
            return;
        }
        let Turns { spawned, roots } = &mut self.turns;
        let turns = if of_member { spawned } else { roots };
        if turns.insert((begins, ends)) {
            self.pending.extend(&self.waiting);
            let (body, line) = (walk.body, walk.line);
            self.sources.insert(turn, Source { body, line, how });
        }
    }

    /// `J`: the states in which the policy may be once the others had their
    /// turns ([PL5]).
    fn after_others(&mut self, walk: &Walk, others: Others, state: StateId) -> BTreeSet<StateId> {
        let Turns { spawned, roots } = &self.turns;
        let reached = match others {
            Others::Nobody => return BTreeSet::from([state]),
            Others::Spawned => reached(state, spawned),
            Others::Anyone => reached(state, spawned.iter().chain(roots).collect::<Vec<_>>()),
        };
        self.waiting.insert(walk.from);
        reached
    }

    /// The fault of a member arrives while the task waits ([TK5]). What it
    /// waits for may have had turns before that, so any thread may. For a
    /// behavior these are the states in which the task may wait at the
    /// statement, and its summary has them too ([PL8]).
    fn member_faults(
        &mut self,
        walk: &mut Walk<'p>,
        around: Around,
        state: StateId,
        waits: BTreeSet<StateId>,
        histories: Formula,
    ) -> Result<(), Error> {
        let arrives = if self.machine.is_behavior {
            if walk.from != 0 {
                walk.summary.waits.extend(&waits);
            }
            Some(waits)
        } else {
            None
        };
        let on = self.diagram(walk).and(histories, around.faults);
        if on != bdd::FALSE {
            let arrives = arrives.unwrap_or_else(|| self.after_others(walk, Others::Anyone, state));
            for arrives in arrives {
                self.fault(walk, At::new(arrives), on)?;
            }
        }
        Ok(())
    }

    /// An operation that the task waits for ([PL5]).
    fn wait(
        &mut self,
        walk: &mut Walk<'p>,
        enters: Enters,
        (atoms, faults): (&[usize], bool),
        around: Around,
        reach: &States,
    ) -> Result<States, Error> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            if self.is_forbidden(walk, enters, at.now, histories)?
                || !self.happens(walk, histories, "PL5")?
            {
                continue;
            }
            for (others, histories) in self.others(walk, around, histories)? {
                let mut waits = BTreeSet::from([at.now]);
                self.turn(walk, others, (at.since, at.now), How::Before("waits"));
                for begins in self.after_others(walk, others, at.now) {
                    let Some(callee) = self.walked(enters) else {
                        for with in ways(atoms, faults) {
                            let on = self.on(walk, histories, atoms, with);
                            let Some(next) = self.completes(walk, enters, with, begins, on)? else {
                                continue;
                            };
                            if enters.body.is_some() {
                                // Its exit passes no turn.
                                let at = At::new(begins).to(next);
                                self.goes_on(walk, &mut after, with, at, on)?;
                                continue;
                            }
                            // The host completes it before the task has its
                            // turn.
                            if let Some(PolicyEvent::Control(_)) = enters.event {
                                waits.insert(next);
                            }
                            let how = How::Completed(enters, with);
                            self.turn(walk, others, (begins, next), how);
                            for next in self.after_others(walk, others, next) {
                                self.goes_on(walk, &mut after, with, At::new(next), on)?;
                            }
                        }
                        continue;
                    };
                    let way = way(walk, at.now, histories, "awaits");
                    let summary = self.summary(walk, (callee, others), begins, way);
                    waits.extend(&summary.waits);
                    let exits = summary.exits.iter().map(|&(a, ends)| (Some(a), ends));
                    let faults = summary.faults.iter().map(|&ends| (None, ends));
                    for (with, ends) in exits.chain(faults) {
                        let on = self.on(walk, histories, atoms, with);
                        if let Some(next) = self.completes(walk, enters, with, ends.now, on)? {
                            let ends = self.moved(ends, next);
                            self.goes_on(walk, &mut after, with, ends, on)?;
                        }
                    }
                }
                self.member_faults(walk, around, at.now, waits, histories)?;
            }
        }
        Ok(after)
    }

    /// `await first` ([PL5]): one operand completes, or each operation of the
    /// host does with `cancelled`, one after the other.
    fn first(
        &mut self,
        walk: &mut Walk<'p>,
        operands: &[Operand],
        cancelled: usize,
        around: Around,
        reach: &States,
    ) -> Result<States, Error> {
        let of = |operand: &Operand| Enters {
            event: operand.event,
            body: None,
        };
        let mut after = States::new();
        'reach: for (&at, &histories) in reach {
            for operand in operands {
                if self.is_forbidden(walk, of(operand), at.now, histories)? {
                    continue 'reach;
                }
            }
            if !self.happens(walk, histories, "PL5")? {
                continue;
            }
            for (others, histories) in self.others(walk, around, histories)? {
                let mut waits = BTreeSet::from([at.now]);
                self.turn(walk, others, (at.since, at.now), How::Before("waits"));
                for begins in self.after_others(walk, others, at.now) {
                    // Each way in which the form ends: whether it is a fault,
                    // the histories, the state after the steps, and what a
                    // refusal says of it.
                    let mut ends: Vec<(Completes, Formula, StateId, How)> = Vec::new();
                    for operand in operands {
                        let atoms = operand.atoms.iter().enumerate();
                        let listed = atoms.filter_map(|(a, atom)| Some((Some(a), Some((*atom)?))));
                        let fault = operand.faults.then_some((None, None));
                        for (with, atom) in listed.chain(fault) {
                            let on = match atom {
                                Some(atom) => self.on(walk, histories, &[atom], Some(0)),
                                None => histories,
                            };
                            let next = self.completes(walk, of(operand), with, begins, on)?;
                            waits.extend(next.filter(|_| is_of_the_host(operand)));
                            let how = How::Completed(of(operand), with);
                            ends.extend(next.map(|next| (with, on, next, how)));
                        }
                    }
                    let on = self.on(walk, histories, &[cancelled], Some(0));
                    let mut next = Some(begins);
                    for operand in operands.iter().filter(|operand| is_of_the_host(operand)) {
                        let with = operand.atoms.iter().position(Option::is_none);
                        if let Some(state) = next {
                            next = self.completes(walk, of(operand), with, state, on)?;
                        }
                    }
                    // The host may give one of them this answer before the
                    // task has its turn.
                    waits.extend(next);
                    ends.extend(next.map(|next| (Some(0), on, next, How::Cancelled)));
                    for (with, on, next, how) in ends {
                        self.turn(walk, others, (begins, next), how);
                        for next in self.after_others(walk, others, next) {
                            self.goes_on(walk, &mut after, with, At::new(next), on)?;
                        }
                    }
                }
                self.member_faults(walk, around, at.now, waits, histories)?;
            }
        }
        Ok(after)
    }

    /// `spawn` ([PL5]). The turn is cut, and the member begins at some time
    /// after it. Its end is the completion of its control, and is asked here.
    fn spawn(
        &mut self,
        walk: &mut Walk<'p>,
        enters: Enters,
        reach: &States,
    ) -> Result<States, Error> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            if self.is_forbidden(walk, enters, at.now, histories)?
                || !self.happens(walk, histories, "PL5")?
            {
                continue;
            }
            let thread = match walk.others {
                Others::Nobody => Others::Spawned,
                others => others,
            };
            self.turn(
                walk,
                thread,
                (at.since, at.now),
                How::Before("spawns a task"),
            );
            for begins in self.after_others(walk, Others::Anyone, at.now) {
                let ends: Vec<(Completes, At)> = match self.walked(enters) {
                    Some(member) => {
                        let way = way(walk, at.now, histories, "spawns");
                        let summary = self.summary(walk, (member, Others::Anyone), begins, way);
                        let exits = summary.exits.iter().map(|&(a, ends)| (Some(a), ends));
                        let faults = summary.faults.iter().map(|&ends| (None, ends));
                        exits.chain(faults).collect()
                    }
                    // Only its end can be a step.
                    None => {
                        let control = &self.judge.program.controls[member(&enters)];
                        let exits = (0..control.contract.len()).map(Some);
                        let all = exits.chain(control.faults.then_some(None));
                        all.map(|with| (with, At::new(begins))).collect()
                    }
                };
                for (with, ends) in ends {
                    if let Some(next) = self.completes(walk, enters, with, ends.now, histories)? {
                        let how = How::Ended(enters);
                        self.turn(walk, Others::Anyone, (ends.since, next), how);
                    }
                }
            }
            add(self.diagram(walk), &mut after, At::new(at.now), histories);
        }
        Ok(after)
    }

    /// The line that a state has for an operation. In a behavior what has none
    /// is forbidden, but for the program's own controls, which it does not
    /// see.
    fn rule(&self, state: StateId, enters: Enters) -> Option<&PolicyRule> {
        let event = enters.event?;
        if self.machine.is_behavior && enters.body.is_some() {
            return None;
        }
        let line = self.machine.states[state].lines.get(&event);
        let unlisted = self.machine.is_behavior.then_some(&PolicyRule::Forbidden);
        line.or(unlisted)
    }

    /// The line that forbids an operation, as it is written.
    fn because(&self, state: StateId, enters: Enters) -> String {
        if self.machine.is_behavior {
            return UNLISTED.to_string();
        }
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
            PolicyTarget::Forbidden if self.machine.is_behavior => Err(UNLISTED.to_string()),
            PolicyTarget::Forbidden => Err(", which leads to `⊥`".to_string()),
        }
    }

    /// `supervise b` ([PL4]): the work begins here, and the contingency where
    /// the work may fault. It has no alternatives, so what goes on goes on on
    /// all histories of the statement. The turn can pass in an async boundary,
    /// and is cut before it ([PL5]).
    fn supervise(
        &mut self,
        walk: &mut Walk<'p>,
        (work, contingency): (usize, usize),
        faults: bool,
        around: Option<Around>,
        reach: &States,
    ) -> Result<States, Error> {
        let mut after = States::new();
        let is_silent = !self.loud.contains(&work) && !self.loud.contains(&contingency);
        for (&at, &histories) in reach {
            if !self.happens(walk, histories, "PL2")? {
                continue;
            }
            let parts = match around {
                Some(around) => self.others(walk, around, histories)?,
                None => vec![(Others::Nobody, histories)],
            };
            for (others, histories) in parts {
                let mut waits = BTreeSet::from([at.now]);
                let how = How::Before("supervises a boundary");
                self.turn(walk, others, (at.since, at.now), how);
                let (mut on, mut faulted) = (BTreeSet::new(), BTreeSet::new());
                if is_silent {
                    let ends = self.after_others(walk, others, at.now);
                    on.extend(ends.into_iter().map(At::new));
                    if faults {
                        faulted.clone_from(&on);
                    }
                } else {
                    let way = way(walk, at.now, histories, "supervises");
                    let work = self.summary(walk, (work, others), at.now, way);
                    on.extend(work.on);
                    waits.extend(work.waits);
                    // The contingency runs at once, and does not wait
                    // ([E-Supervise]).
                    for begins in work.faults {
                        let begun = (contingency, Others::Nobody);
                        let end = self.summary(walk, begun, begins.now, way);
                        on.extend(end.on.iter().map(|end| self.moved(begins, end.now)));
                        let faults = end.faults.iter();
                        faulted.extend(faults.map(|end| self.moved(begins, end.now)));
                    }
                }
                // In a boundary that is not async the turn goes on.
                for end in on {
                    let end = if around.is_some() {
                        end
                    } else {
                        self.moved(at, end.now)
                    };
                    add(self.diagram(walk), &mut after, end, histories);
                }
                for end in faulted {
                    let end = if around.is_some() {
                        end
                    } else {
                        self.moved(at, end.now)
                    };
                    self.fault(walk, end, histories)?;
                }
                if let Some(around) = around {
                    self.member_faults(walk, around, at.now, waits, histories)?;
                }
            }
        }
        Ok(after)
    }

    /// A statement that may fault: the contingency around it begins there, or
    /// the body ends.
    fn fault(&mut self, walk: &mut Walk<'p>, at: At, histories: Formula) -> Result<(), Error> {
        if let Some(faults) = walk.faults.last_mut() {
            let diagram = &mut self.judge.solvers[walk.skeleton.tables].bdd;
            add(diagram, faults, at, histories);
        } else if walk.from != 0 && self.happens(walk, histories, "PL2")? {
            // Nothing goes on after the end of the control that the policy is
            // required of, and a fault is no exit ([E-Settle]).
            walk.summary.faults.insert(at);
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
        for (&at, &histories) in reach {
            if walk.from != 0 {
                if self.happens(walk, histories, "PL2")? {
                    walk.summary.exits.insert((alternative, at));
                }
                continue;
            }
            let state = at.now;
            if !self.machine.states[state].no_exit.contains(&alternative) {
                continue;
            }
            let control = &self.judge.program.controls[self.of];
            let with = &control.contract[alternative].name;
            let why = if self.machine.is_behavior {
                UNLISTED.to_string()
            } else if self.policy.states[state].no_exit_with.contains(with) {
                format!(": `■ {with} → ⊥`")
            } else {
                ": `■ → ⊥`".to_string()
            };
            let at = self.state(state);
            self.forbid(walk, histories, || {
                format!("`{}` may exit with `{with}` {at}{why}", control.name)
            })?;
        }
        Ok(())
    }

    /// `↑ ℓ` and `recover ↑ ℓ` ([PL3]): the states go round without what is
    /// known of this iteration.
    fn go_round(&mut self, walk: &mut Walk<'p>, block: usize, reach: &States) -> Result<(), Error> {
        for (&at, &histories) in reach {
            if self.happens(walk, histories, "PL3")? {
                let place = (walk.skeleton.tables, &*walk.skeleton.name, walk.line);
                let inside = walk.inside[&block];
                let histories = self.judge.goes_round(place, histories, inside)?;
                let rounds = walk.rounds.get_mut(&block).expect("a loop around `↑`");
                let diagram = &mut self.judge.solvers[walk.skeleton.tables].bdd;
                add(diagram, rounds, at, histories);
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
        inside: &'p BTreeSet<usize>,
        reach: &States,
    ) -> Result<States, Error> {
        walk.inside.insert(block, inside);
        let begins = (block, reach.clone());
        if !walk.heads.contains_key(&begins) {
            let asks = std::mem::replace(&mut walk.asks, false);
            let mut head = reach.clone();
            loop {
                let (rounds, _) = self.iteration(walk, block, &head)?;
                let mut next = head.clone();
                for (at, histories) in rounds {
                    add(self.diagram(walk), &mut next, at, histories);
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
        let at = (walk.skeleton.tables, &*walk.skeleton.name, walk.line);
        self.judge.happens(at, histories, clause)
    }

    /// An obligation of [PL6]: `Θ ⊨ ¬histories`, asked once the summaries are
    /// known.
    fn forbid(
        &mut self,
        walk: &Walk,
        histories: Formula,
        message: impl FnOnce() -> String,
    ) -> Result<(), Error> {
        if !walk.asks {
            return Ok(());
        }
        let at = (walk.skeleton.tables, &*walk.skeleton.name, walk.line);
        let in_loop = !walk.leaves.is_empty();
        let clause = if self.machine.is_behavior {
            "PL8"
        } else {
            "PL6"
        };
        let asked = (walk.place, in_loop, clause);
        let verdict = self.judge.forbid(at, asked, histories, message);
        verdict.map_err(|mut error| {
            if error.clause == clause {
                error.message.push_str(&self.way_there(walk.from));
            }
            error
        })
    }

    /// The statements that lead to a body from the control that the policy is
    /// required of, each with a history on which it does ([PL6]).
    fn way_there(&mut self, mut to: usize) -> String {
        let program = self.judge.program;
        let mut steps = Vec::new();
        while let Some(way) = self.found[to].way {
            let Beginning { body, state, .. } = self.found[to].beginning;
            let caller = &self.judge.skeletons.bodies[&self.found[way.from].beginning.body];
            let history = self.judge.history(caller.tables, way.place, way.histories);
            let named = |state: StateId| &self.policy.states[state].name;
            let step = match body.checked_sub(program.controls.len()) {
                None => {
                    let callee = &program.controls[body].name;
                    let begins = named(state);
                    let step = format!(
                        "{} `{callee}` in the state `{}`",
                        way.does,
                        named(way.state)
                    );
                    if state == way.state {
                        step
                    } else {
                        format!("{step}, and it begins in the state `{begins}`")
                    }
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
        if self.machine.is_behavior {
            let state = &self.policy.states[state].name;
            return format!(
                "in the state `{state}` of the behavior of `{}`",
                self.policy.name
            );
        }
        format!(
            "in the state `{}` of the policy `{}` of `{}`",
            self.policy.states[state].name,
            self.policy.name,
            self.judge.program.controls[self.of].name
        )
    }
}

/// Why a behavior forbids something.
const UNLISTED: &str = ", which does not list it";

/// The ways in which an operation with these atoms can complete.
fn ways(atoms: &[usize], faults: bool) -> impl Iterator<Item = Completes> + use<> {
    let with = (0..atoms.len()).map(Some);
    with.chain(faults.then_some(None))
}

/// How the statement of a walk leads to another body.
fn way(walk: &Walk, state: StateId, histories: Formula, does: &'static str) -> Way {
    Way {
        from: walk.from,
        line: walk.line,
        place: walk.place,
        histories,
        state,
        does,
    }
}
