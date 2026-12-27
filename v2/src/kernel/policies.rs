//! The certificate of a policy (`docs/v2/facts.md`, [V6]; the rules are in
//! `docs/v2/core.md`, section 7.9).
//!
//! The kernel is given the skeletons of the bodies, the policy and the
//! control that it is required of. It walks each body once for each state in
//! which the table says that it can begin, with the formulas of its loops and
//! the summaries read from the table, and checks that what a rule adds is
//! there. A history is left out only where its formula is `⊥` or the negated
//! goal of an entailment that the kernel of that body has validated. What
//! other threads can do while a body waits is read from the turns of the
//! table, and each turn that a walk ends is checked to be one of them.
//!
//! A behavior is held to the rules in the same walk ([PL8]). It is of one
//! thread, and what it has no line for is forbidden.
//!
//! It shares no code with the search (`check/policies.rs`).

use super::{Kernel, Query, validate_followed};
use crate::bdd::{self, Formula};
use crate::skeleton::{
    Act, Around, At, Beginning, Enters, Machine, Operand, Others, Policed, PolicyProof, Skeleton,
    States, Step, Summary, Table, Turns,
};
use crate::typed::{PolicyEvent, PolicyRule, PolicyTarget, StateId};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The number of blocks that may nest in a body. It bounds the depth to
/// which the kernel descends in a skeleton that it did not write.
pub const NESTED_BLOCKS: usize = 256;

/// Validates the tables of the policies of a program. `tables` and `kernels`
/// have the tables of each body, and the kernel that has validated the
/// entailments of that body.
pub fn validate_policies(
    policed: &Policed,
    tables: &[Query],
    kernels: &mut [Kernel],
) -> Result<(), String> {
    for proof in &policed.proofs {
        validate_policy(&policed.skeletons, proof, tables, kernels)?;
    }
    for followed in &policed.followed {
        validate_followed(followed, tables, kernels)?;
    }
    Ok(())
}

/// Validates the table of one policy ([V6]).
pub fn validate_policy(
    skeletons: &BTreeMap<usize, Skeleton>,
    proof: &PolicyProof,
    tables: &[Query],
    kernels: &mut [Kernel],
) -> Result<(), String> {
    let PolicyProof {
        machine,
        root,
        table,
    } = proof;
    let name = skeletons.get(root).map_or("?", |body| &body.name);
    let of = |error| match machine.is_behavior {
        true => format!("the behavior of `{name}`: {error}"),
        false => format!("the policy `{}` of `{name}`: {error}", machine.name),
    };
    let others = |one: &Beginning| one.others != Others::Nobody;
    if machine.is_behavior
        && (table.turns != Turns::default() || table.beginnings.iter().any(others))
    {
        return Err(of("it has turns of other threads".to_string()));
    }
    for body in &table.silent {
        is_silent(skeletons, machine, table, *body).map_err(of)?;
    }
    let first = table.beginnings.first();
    let begins = first.map(|first| (first.body, first.others, first.state));
    if begins != Some((*root, Others::Nobody, 0)) {
        return Err(of(
            "the control does not begin in the first state".to_string()
        ));
    }
    let mut summaries = HashMap::new();
    for Beginning {
        body,
        others,
        state,
        summary,
        ..
    } in &table.beginnings[1..]
    {
        let begins = (*body, *others, *state);
        if summaries.insert(begins, summary).is_some() {
            return Err(of(format!("body {body} begins twice in state {state}")));
        }
    }
    for (position, beginning) in table.beginnings.iter().enumerate() {
        let Some(skeleton) = skeletons.get(&beginning.body) else {
            return Err(of(format!("there is no body {}", beginning.body)));
        };
        let at = skeleton.tables;
        let (Some(query), Some(kernel)) = (tables.get(at), kernels.get_mut(at)) else {
            return Err(of(format!("there are no tables {at}")));
        };
        let mut walk = Walk {
            machine,
            turns: &table.turns,
            silent: &table.silent,
            summaries: &summaries,
            skeleton,
            query,
            kernel,
            beginning,
            is_root: position == 0,
            line: 0,
            entered: BTreeSet::new(),
            depth: 0,
            faults: Vec::new(),
            loops: Vec::new(),
            named: BTreeSet::new(),
        };
        let states = States::from([(At::new(beginning.state), bdd::TRUE)]);
        if let Err(error) = walk.block(0, states) {
            return Err(of(format!("`{}`:{}: {error}", skeleton.name, walk.line)));
        }
    }
    Ok(())
}

/// That nothing in the body is a step of the policy, if the same holds of the
/// other bodies that are named silent ([PL2]).
fn is_silent(
    skeletons: &BTreeMap<usize, Skeleton>,
    machine: &Machine,
    table: &Table,
    body: usize,
) -> Result<(), String> {
    let Some(skeleton) = skeletons.get(&body) else {
        return Err(format!("there is no body {body}"));
    };
    for step in skeleton.blocks.iter().flatten() {
        let mut entered = Vec::new();
        let mut events = Vec::new();
        match &step.act {
            // The member has a behavior of its own, and here it is `spawn`.
            Act::Spawn(enters) if machine.is_behavior => events.extend(enters.event),
            Act::Cancel(member) => events.push(PolicyEvent::Cancel(*member)),
            Act::Run { enters, .. } | Act::Await { enters, .. } | Act::Spawn(enters) => {
                entered.extend(enters.body);
                events.extend(seen(machine, *enters));
            }
            Act::First { operands, .. } => {
                events.extend(operands.iter().filter_map(|operand| operand.event));
            }
            Act::Supervise {
                work, contingency, ..
            } => entered.extend([*work, *contingency]),
            Act::Loop { .. }
            | Act::Boundary { .. }
            | Act::Again(_)
            | Act::Leave
            | Act::Exit(_)
            | Act::Fault
            | Act::End
            | Act::Never => {}
        }
        let has_a_line = |event| {
            let mut states = machine.states.iter();
            machine.is_behavior || states.any(|state| state.lines.contains_key(event))
        };
        if events.iter().any(has_a_line) || entered.iter().any(|body| !table.silent.contains(body))
        {
            let name = &skeleton.name;
            return Err(format!("`{name}`:{}: the body is not silent", step.line));
        }
    }
    Ok(())
}

/// A loop whose body is walked.
struct Open {
    block: usize,
    /// `H`, in the diagram of the kernel.
    head: States,
    /// The states of its `□`.
    leaves: States,
}

/// The walk of a body from one state.
struct Walk<'a> {
    machine: &'a Machine,
    turns: &'a Turns,
    silent: &'a BTreeSet<usize>,
    summaries: &'a HashMap<(usize, Others, StateId), &'a Summary>,
    skeleton: &'a Skeleton,
    query: &'a Query<'a>,
    kernel: &'a mut Kernel,
    beginning: &'a Beginning,
    /// Whether this is the control that the policy is required of.
    is_root: bool,
    line: u32,
    /// The blocks that were walked. Each has one statement that enters it.
    entered: BTreeSet<usize>,
    depth: usize,
    /// For each lexical boundary whose work is walked, innermost last, the
    /// states in which a step of it may fault ([PL4]).
    faults: Vec<States>,
    /// The loops around, innermost last.
    loops: Vec<Open>,
    /// The atoms that are decided by now, as far as the statements so far name
    /// them, whether they can run or not.
    named: BTreeSet<usize>,
}

impl<'a> Walk<'a> {
    fn add(&mut self, states: &mut States, at: At, histories: Formula) {
        if histories != bdd::FALSE {
            let known = states.entry(at).or_insert(bdd::FALSE);
            *known = self.kernel.diagram.or(*known, histories);
        }
    }

    fn within(&mut self, states: &States, guard: Formula) -> States {
        let mut out = States::new();
        for (&at, &histories) in states {
            let both = self.kernel.diagram.and(histories, guard);
            self.add(&mut out, at, both);
        }
        out
    }

    fn is_excluded(&mut self, histories: Formula) -> bool {
        self.kernel.is_excluded(histories)
    }

    /// An obligation of [PL6].
    fn forbid(&mut self, state: StateId, histories: Formula, what: &str) -> Result<(), String> {
        if self.is_excluded(histories) {
            return Ok(());
        }
        Err(format!("{what} in the state {}", self.name(state)))
    }

    fn name(&self, state: StateId) -> String {
        name_of(self.machine, state)
    }

    /// Walks a block from the states before its first step, and gives those
    /// after the last ([PL1]).
    fn block(&mut self, block: usize, mut live: States) -> Result<States, String> {
        let skeleton = self.skeleton;
        let Some(steps) = skeleton.blocks.get(block) else {
            return Err(format!("there is no block {block}"));
        };
        if !self.entered.insert(block) {
            return Err(format!("block {block} is entered twice"));
        }
        self.depth += 1;
        if self.depth > NESTED_BLOCKS {
            return Err(format!("more than {NESTED_BLOCKS} blocks nest"));
        }
        for step in steps {
            let guard = self.kernel.import(self.query, step.guard);
            let mut named = std::mem::take(&mut self.named);
            self.names_before(step, &mut named);
            self.named = named;
            let reach = self.within(&live, guard);
            let after = match reach.is_empty() {
                true => None,
                false => {
                    self.line = step.line;
                    Some(self.step(&step.act, reach)?)
                }
            };
            let mut named = std::mem::take(&mut self.named);
            self.names_in(step, &mut named);
            self.named = named;
            let Some(after) = after else {
                continue;
            };
            let not_run = self.kernel.diagram.not(guard);
            live = self.within(&live, not_run);
            for (at, histories) in after {
                self.add(&mut live, at, histories);
            }
        }
        self.depth -= 1;
        Ok(live)
    }

    /// The states after a step, on the histories that ran it.
    fn step(&mut self, act: &'a Act, reach: States) -> Result<States, String> {
        match act {
            Act::Run {
                enters,
                atoms,
                faults,
            } => return self.run(*enters, atoms, *faults, &reach),
            Act::Await {
                enters,
                atoms,
                faults,
                around,
            } => return self.wait(*enters, atoms, *faults, around, &reach),
            Act::First {
                operands,
                cancelled,
                around,
            } => return self.first(operands, *cancelled, around, &reach),
            Act::Spawn(enters) if self.machine.is_behavior => {
                let Some(PolicyEvent::Control(member)) = enters.event else {
                    return Err("`spawn` of no control".to_string());
                };
                return self.of_a_set(PolicyEvent::Spawn(member), &reach);
            }
            Act::Spawn(enters) => return self.spawn(*enters, &reach),
            Act::Cancel(member) if self.machine.is_behavior => {
                return self.of_a_set(PolicyEvent::Cancel(*member), &reach);
            }
            Act::Cancel(_) => return Ok(reach),
            Act::Supervise {
                work,
                contingency,
                faults,
                around: None,
            } => return self.supervise((*work, *contingency), *faults, reach),
            Act::Supervise {
                work,
                contingency,
                faults,
                around: Some(around),
            } => return self.supervise_async((*work, *contingency), *faults, around, &reach),
            Act::Loop { block, inside } => return self.go_in(*block, inside, &reach),
            Act::Boundary { work, contingency } => {
                self.faults.push(States::new());
                let after = self.block(*work, reach)?;
                let faulted = self.faults.pop().expect("the faults of this boundary");
                if !faulted.is_empty() {
                    self.block(*contingency, faulted)?;
                }
                return Ok(after);
            }
            Act::Again(block) => {
                let Some(open) = self.loops.iter().rfind(|open| open.block == *block) else {
                    return Err(format!("no loop around has block {block}"));
                };
                let head = open.head.clone();
                for (&at, &histories) in &reach {
                    // Those that are not in `H` cannot happen.
                    let known = head.get(&at).copied().unwrap_or(bdd::FALSE);
                    let others = self.kernel.diagram.minus(histories, known);
                    if !self.is_excluded(others) {
                        self.is_in_head(&head, at, others)?;
                    }
                }
            }
            Act::Leave => {
                let Some(mut open) = self.loops.pop() else {
                    return Err("`□` outside of a loop".to_string());
                };
                for (at, histories) in reach {
                    self.add(&mut open.leaves, at, histories);
                }
                self.loops.push(open);
            }
            Act::Exit(alternative) => {
                if self.skeleton.is_boundary {
                    return Err("`■` in a body of a named boundary".to_string());
                }
                for (&at, &histories) in &reach {
                    self.exit(*alternative, at, histories)?;
                }
            }
            Act::Fault => {
                for (&at, &histories) in &reach {
                    self.fault(at, histories)?;
                }
            }
            // The end of a run asks nothing. After that of a body of a named
            // boundary its caller goes on ([PL4]).
            Act::End => {
                for (&at, &histories) in &reach {
                    let is_known = self.beginning.summary.on.contains(&at);
                    if self.skeleton.is_boundary && !is_known && !self.is_excluded(histories) {
                        return Err(self.not_there("an end", at));
                    }
                }
            }
            Act::Never => {}
        }
        Ok(States::new())
    }

    fn not_there(&self, what: &str, at: At) -> String {
        let (since, now) = (self.name(at.since), self.name(at.now));
        if since == now {
            return format!("the summary has not {what} in the state {now}");
        }
        format!("the summary has not {what} in the state {now}, in a turn from {since}")
    }

    /// The policy goes from one state to another, within the turn. A behavior
    /// has no turns.
    fn moved(&self, at: At, now: StateId) -> At {
        if self.machine.is_behavior {
            At::new(now)
        } else {
            at.to(now)
        }
    }

    /// `spawn` and `cancel`, for a behavior ([PL8]).
    fn of_a_set(&mut self, event: PolicyEvent, reach: &States) -> Result<States, String> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            if !self.may_not_begin(Some(event), at.now, histories)?
                && let Some(next) = self.led(Some(event), Some(0), at.now, histories)?
            {
                self.add(&mut after, At::new(next), histories);
            }
        }
        Ok(after)
    }

    /// An operation ([PL1], [PL2]), and the obligations of its lines
    /// ([PL6]).
    fn run(
        &mut self,
        enters: Enters,
        atoms: &[usize],
        faults: bool,
        reach: &States,
    ) -> Result<States, String> {
        let mut after = States::new();
        let event = seen(self.machine, enters);
        for (&at, &histories) in reach {
            if self.may_not_begin(event, at.now, histories)? {
                continue;
            }
            // How it can end, each with the state of the policy just before
            // it completes. In a run the tasks around stand still.
            let mut ends: Vec<(Option<usize>, StateId)> = Vec::new();
            if let Some(body) = self.loud(enters) {
                if self.is_excluded(histories) {
                    continue;
                }
                let summary = self.summary(body, Others::Nobody, at.now)?;
                let exits = summary.exits.iter();
                ends.extend(exits.map(|&(with, end)| (Some(with), end.now)));
                ends.extend(summary.faults.iter().map(|&end| (None, end.now)));
            } else {
                ends.extend((0..atoms.len()).map(|with| (Some(with), at.now)));
                ends.extend(faults.then_some((None, at.now)));
            }
            for (with, end) in ends {
                let on = self.with(histories, atoms, with)?;
                if let Some(next) = self.led(event, with, end, on)? {
                    self.go_on(&mut after, with, self.moved(at, next), on)?;
                }
            }
        }
        Ok(after)
    }

    fn loud(&self, enters: Enters) -> Option<usize> {
        enters.body.filter(|body| !self.silent.contains(body))
    }

    /// Whether the policy forbids that the operation begins here, which is
    /// an obligation then.
    fn may_not_begin(
        &mut self,
        event: Option<PolicyEvent>,
        state: StateId,
        histories: Formula,
    ) -> Result<bool, String> {
        let is_forbidden = self.rule(event, state)? == Some(&PolicyRule::Forbidden);
        if is_forbidden {
            self.forbid(state, histories, "a forbidden operation may begin")?;
        }
        Ok(is_forbidden)
    }

    /// The histories on which an operation ends so.
    fn with(
        &mut self,
        histories: Formula,
        atoms: &[usize],
        with: Option<usize>,
    ) -> Result<Formula, String> {
        let Some(with) = with else {
            return Ok(histories);
        };
        match atoms.get(with) {
            Some(&atom) if atom < self.query.first_theory_var => {
                let atom = self.kernel.diagram.variable(atom);
                Ok(self.kernel.diagram.and(histories, atom))
            }
            _ => Err(format!("alternative {with} has no history atom")),
        }
    }

    /// Where a step leads. Nothing goes on where the policy forbids it, and
    /// that is an obligation.
    fn led(
        &mut self,
        event: Option<PolicyEvent>,
        with: Option<usize>,
        end: StateId,
        on: Formula,
    ) -> Result<Option<StateId>, String> {
        match target(self.rule(event, end)?, with, end)? {
            PolicyTarget::State(next) => Ok(Some(next)),
            PolicyTarget::Forbidden => {
                self.forbid(end, on, "an operation may complete as it must not")?;
                Ok(None)
            }
        }
    }

    fn go_on(
        &mut self,
        after: &mut States,
        with: Option<usize>,
        at: At,
        on: Formula,
    ) -> Result<(), String> {
        match with {
            Some(_) => self.add(after, at, on),
            None => self.fault(at, on)?,
        }
        Ok(())
    }

    /// The histories of a statement at which the turn can pass, by who else
    /// can have one ([PL5]).
    fn by_others(&mut self, around: &Around, histories: Formula) -> Vec<(Others, Formula)> {
        if self.beginning.others != Others::Nobody || self.machine.is_behavior {
            return vec![(self.beginning.others, histories)];
        }
        let sets = self.kernel.import(self.query, around.sets);
        let with = self.kernel.diagram.and(histories, sets);
        let without = self.kernel.diagram.minus(histories, sets);
        let mut parts = vec![(Others::Spawned, with), (Others::Nobody, without)];
        parts.retain(|(_, on)| !self.is_excluded(*on));
        parts
    }

    /// That the table has a turn of this thread, where others can see what it
    /// leads to.
    fn is_turn(&self, others: Others, begins: StateId, ends: StateId) -> Result<(), String> {
        let (known, whose) = match others {
            Others::Nobody => return Ok(()),
            Others::Spawned => (&self.turns.roots, "a thread that is not spawned"),
            Others::Anyone => (&self.turns.spawned, "a spawned thread"),
        };
        if begins == ends || known.contains(&(begins, ends)) {
            return Ok(());
        }
        let (begins, ends) = (self.name(begins), self.name(ends));
        Err(format!(
            "the table has not the turn of {whose} from {begins} to {ends}"
        ))
    }

    /// The states that the turns of others lead to: the least set that has
    /// `state` and that no turn leaves.
    fn seen(&self, others: Others, state: StateId) -> BTreeSet<StateId> {
        let mut seen = BTreeSet::from([state]);
        let roots = (others == Others::Anyone).then_some(&self.turns.roots);
        let spawned = (others != Others::Nobody).then_some(&self.turns.spawned);
        loop {
            let turns = roots.into_iter().chain(spawned).flatten();
            let ends = turns.filter(|(begins, _)| seen.contains(begins));
            let more: Vec<StateId> = ends.map(|(_, ends)| *ends).collect();
            let known = seen.len();
            seen.extend(more);
            if seen.len() == known {
                return seen;
            }
        }
    }

    /// The fault of a member can arrive ([TK5]).
    fn arrive(&mut self, around: &Around, state: StateId, on: Formula) -> Result<(), String> {
        let faults = self.kernel.import(self.query, around.faults);
        let on = self.kernel.diagram.and(on, faults);
        if on != bdd::FALSE {
            for state in self.seen(Others::Anyone, state) {
                self.fault(At::new(state), on)?;
            }
        }
        Ok(())
    }

    /// The task waits at a statement that was reached in `state`, and the fault
    /// of a member can arrive. A behavior says in `waits` in which states it can
    /// wait there, and those are in the summary ([PL8]).
    fn waited(
        &mut self,
        around: &Around,
        state: StateId,
        waits: &BTreeSet<StateId>,
        histories: Formula,
    ) -> Result<(), String> {
        if !self.machine.is_behavior {
            return self.arrive(around, state, histories);
        }
        let faults = self.kernel.import(self.query, around.faults);
        let on = self.kernel.diagram.and(histories, faults);
        for &state in waits {
            if !self.is_root && !self.beginning.summary.waits.contains(&state) {
                return Err(self.not_there("a wait", At::new(state)));
            }
            if on != bdd::FALSE {
                self.fault(At::new(state), on)?;
            }
        }
        Ok(())
    }

    /// An `await` of one operation ([PL5]).
    fn wait(
        &mut self,
        enters: Enters,
        atoms: &[usize],
        faults: bool,
        around: &Around,
        reach: &States,
    ) -> Result<States, String> {
        let mut after = States::new();
        let event = seen(self.machine, enters);
        // The host may complete its operation before the task goes on.
        let is_of_the_host = matches!(event, Some(PolicyEvent::Control(_)));
        for (&at, &histories) in reach {
            if self.may_not_begin(event, at.now, histories)? || self.is_excluded(histories) {
                continue;
            }
            for (others, histories) in self.by_others(around, histories) {
                let mut waits = BTreeSet::from([at.now]);
                self.is_turn(others, at.since, at.now)?;
                for state in self.seen(others, at.now) {
                    let mut ends: Vec<(Option<usize>, At)> = Vec::new();
                    if let Some(body) = self.loud(enters) {
                        let summary = self.summary(body, others, state)?;
                        waits.extend(&summary.waits);
                        ends.extend(summary.exits.iter().map(|&(with, end)| (Some(with), end)));
                        ends.extend(summary.faults.iter().map(|&end| (None, end)));
                    } else {
                        ends.extend((0..atoms.len()).map(|with| (Some(with), At::new(state))));
                        ends.extend(faults.then_some((None, At::new(state))));
                    }
                    for (with, end) in ends {
                        let on = self.with(histories, atoms, with)?;
                        let Some(next) = self.led(event, with, end.now, on)? else {
                            continue;
                        };
                        waits.extend(is_of_the_host.then_some(next));
                        if enters.body.is_some() {
                            // The exit of a control passes no turn.
                            self.go_on(&mut after, with, end.to(next), on)?;
                        } else {
                            self.resume(&mut after, others, with, (state, next), on)?;
                        }
                    }
                }
                self.waited(around, at.now, &waits, histories)?;
            }
        }
        Ok(after)
    }

    /// What the task waited for is there: the policy took this step, others
    /// may have turns, and then the task has its own.
    fn resume(
        &mut self,
        after: &mut States,
        others: Others,
        with: Option<usize>,
        step: (StateId, StateId),
        on: Formula,
    ) -> Result<(), String> {
        self.is_turn(others, step.0, step.1)?;
        for state in self.seen(others, step.1) {
            self.go_on(after, with, At::new(state), on)?;
        }
        Ok(())
    }

    /// `await first` ([PL5]).
    fn first(
        &mut self,
        operands: &[Operand],
        cancelled: usize,
        around: &Around,
        reach: &States,
    ) -> Result<States, String> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            let mut may_begin = !self.is_excluded(histories);
            for operand in operands {
                may_begin &= !self.may_not_begin(operand.event, at.now, histories)?;
            }
            if !may_begin {
                continue;
            }
            for (others, histories) in self.by_others(around, histories) {
                let mut waits = BTreeSet::from([at.now]);
                self.is_turn(others, at.since, at.now)?;
                for state in self.seen(others, at.now) {
                    for operand in operands {
                        let is_of_the_host = is_of_the_host(operand);
                        for (with, atom) in operand.atoms.iter().enumerate() {
                            let Some(atom) = *atom else { continue };
                            let on = self.with(histories, &[atom], Some(0))?;
                            if let Some(next) = self.led(operand.event, Some(with), state, on)? {
                                waits.extend(is_of_the_host.then_some(next));
                                self.resume(&mut after, others, Some(with), (state, next), on)?;
                            }
                        }
                        if operand.faults
                            && let Some(next) = self.led(operand.event, None, state, histories)?
                        {
                            waits.extend(is_of_the_host.then_some(next));
                            self.resume(&mut after, others, None, (state, next), histories)?;
                        }
                    }
                    // The form's own `cancelled`: each operation of the host
                    // completes so, in the order in which they are written.
                    let on = self.with(histories, &[cancelled], Some(0))?;
                    let mut next = Some(state);
                    for operand in operands.iter().filter(|one| is_of_the_host(one)) {
                        let own = operand.atoms.iter().position(Option::is_none);
                        next = match (next, own) {
                            (Some(now), Some(with)) => {
                                self.led(operand.event, Some(with), now, on)?
                            }
                            (None, Some(_)) => None,
                            (_, None) => {
                                return Err("an operand has no `cancelled`".to_string());
                            }
                        };
                    }
                    if let Some(next) = next {
                        waits.insert(next);
                        self.resume(&mut after, others, Some(0), (state, next), on)?;
                    }
                }
                self.waited(around, at.now, &waits, histories)?;
            }
        }
        Ok(after)
    }

    /// `spawn` ([PL5]): the turn is cut here, the member begins later, and its
    /// end is a step of its control.
    fn spawn(&mut self, enters: Enters, reach: &States) -> Result<States, String> {
        let mut after = States::new();
        for (&at, &histories) in reach {
            if self.may_not_begin(enters.event, at.now, histories)? || self.is_excluded(histories) {
                continue;
            }
            let thread = self.beginning.others.max(Others::Spawned);
            self.is_turn(thread, at.since, at.now)?;
            for state in self.seen(Others::Anyone, at.now) {
                let mut ends: Vec<(Option<usize>, At)> = Vec::new();
                if let Some(body) = self.loud(enters) {
                    let summary = self.summary(body, Others::Anyone, state)?;
                    ends.extend(summary.exits.iter().map(|&(with, end)| (Some(with), end)));
                    ends.extend(summary.faults.iter().map(|&end| (None, end)));
                } else if let Some(rule) = self.rule(enters.event, state)? {
                    // Nothing in the member is a step, and its end is one: each
                    // that the line has.
                    match rule {
                        PolicyRule::Forbidden => ends.push((None, At::new(state))),
                        PolicyRule::Steps {
                            alternatives,
                            fault,
                        } => {
                            let all = (0..alternatives.len()).map(Some);
                            let all = all.chain(fault.map(|_| None));
                            ends.extend(all.map(|with| (with, At::new(state))));
                        }
                    }
                }
                for (with, end) in ends {
                    if let Some(next) = self.led(enters.event, with, end.now, histories)? {
                        self.is_turn(Others::Anyone, end.since, next)?;
                    }
                }
            }
            self.add(&mut after, At::new(at.now), histories);
        }
        Ok(after)
    }

    /// `supervise b` of an async boundary ([PL4], [PL5]): the turn is cut
    /// before it.
    fn supervise_async(
        &mut self,
        (work, contingency): (usize, usize),
        faults: bool,
        around: &Around,
        reach: &States,
    ) -> Result<States, String> {
        let is_silent = self.silent.contains(&work) && self.silent.contains(&contingency);
        let mut after = States::new();
        for (&at, &histories) in reach {
            if self.is_excluded(histories) {
                continue;
            }
            for (others, histories) in self.by_others(around, histories) {
                let mut waits = BTreeSet::from([at.now]);
                self.is_turn(others, at.since, at.now)?;
                if is_silent {
                    for state in self.seen(others, at.now) {
                        self.add(&mut after, At::new(state), histories);
                        if faults {
                            self.fault(At::new(state), histories)?;
                        }
                    }
                } else {
                    let work = self.summary(work, others, at.now)?;
                    waits.extend(&work.waits);
                    for &end in &work.on {
                        self.add(&mut after, end, histories);
                    }
                    // The contingency runs at once, and does not wait
                    // ([E-Supervise]).
                    for &begins in &work.faults {
                        let end = self.summary(contingency, Others::Nobody, begins.now)?;
                        for on in &end.on {
                            self.add(&mut after, self.moved(begins, on.now), histories);
                        }
                        for fault in &end.faults {
                            self.fault(self.moved(begins, fault.now), histories)?;
                        }
                    }
                }
                self.waited(around, at.now, &waits, histories)?;
            }
        }
        Ok(after)
    }

    /// The line of the policy for an operation in a state.
    fn rule(
        &self,
        event: Option<PolicyEvent>,
        state: StateId,
    ) -> Result<Option<&'a PolicyRule>, String> {
        rule_of(self.machine, event, state)
    }

    fn summary(&self, body: usize, others: Others, state: StateId) -> Result<&'a Summary, String> {
        let summary = self.summaries.get(&(body, others, state)).copied();
        summary.ok_or_else(|| {
            let state = self.name(state);
            format!("body {body} is entered and does not begin in the state {state}")
        })
    }

    /// `supervise b` of a boundary that is not async ([PL4]).
    fn supervise(
        &mut self,
        (work, contingency): (usize, usize),
        faults: bool,
        reach: States,
    ) -> Result<States, String> {
        let is_silent = self.silent.contains(&work) && self.silent.contains(&contingency);
        let mut after = States::new();
        for (&at, &histories) in &reach {
            if self.is_excluded(histories) {
                continue;
            }
            if is_silent {
                self.add(&mut after, at, histories);
                if faults {
                    self.fault(at, histories)?;
                }
                continue;
            }
            let work = self.summary(work, Others::Nobody, at.now)?;
            let mut on = work.on.clone();
            for begins in &work.faults {
                let end = self.summary(contingency, Others::Nobody, begins.now)?;
                on.extend(&end.on);
                for end in &end.faults {
                    self.fault(self.moved(at, end.now), histories)?;
                }
            }
            for end in on {
                self.add(&mut after, self.moved(at, end.now), histories);
            }
        }
        Ok(after)
    }

    /// A step that may fault: the contingency around it begins, or the body
    /// ends.
    fn fault(&mut self, at: At, histories: Formula) -> Result<(), String> {
        if let Some(mut faults) = self.faults.pop() {
            self.add(&mut faults, at, histories);
            self.faults.push(faults);
            return Ok(());
        }
        // Nothing goes on after the control that the policy is required of,
        // and a fault is no exit.
        if self.is_root
            || self.beginning.summary.faults.contains(&at)
            || self.is_excluded(histories)
        {
            return Ok(());
        }
        Err(self.not_there("a fault", at))
    }

    fn exit(&mut self, alternative: usize, at: At, histories: Formula) -> Result<(), String> {
        if self.is_root {
            let known = self.machine.states.get(at.now);
            if known.is_none_or(|known| known.no_exit.contains(&alternative)) {
                self.forbid(at.now, histories, "the control may exit")?;
            }
            return Ok(());
        }
        let is_known = self.beginning.summary.exits.contains(&(alternative, at));
        if is_known || self.is_excluded(histories) {
            return Ok(());
        }
        Err(self.not_there(&format!("an exit with alternative {alternative}"), at))
    }

    /// A loop ([PL3]): the states after it.
    fn go_in(
        &mut self,
        block: usize,
        inside: &BTreeSet<usize>,
        reach: &States,
    ) -> Result<States, String> {
        let mut head = States::new();
        for (&at, &histories) in self.beginning.heads.get(&block).into_iter().flatten() {
            let histories = self.kernel.import(self.query, histories);
            self.kernel.is_around(self.query, histories, inside)?;
            self.add(&mut head, at, histories);
        }
        for (&at, &histories) in reach {
            self.is_in_head(&head, at, histories)?;
        }
        let mut named = self.named.clone();
        self.names_within(block, &mut named);
        self.kernel.is_known_before(head.values(), &named)?;
        self.loops.push(Open {
            block,
            head: head.clone(),
            leaves: States::new(),
        });
        self.block(block, head)?;
        Ok(self.loops.pop().expect("this loop").leaves)
    }

    /// The atoms that a statement decides, and those that are decided or named in
    /// the blocks within it.
    fn names_in(&mut self, step: &Step, named: &mut BTreeSet<usize>) {
        self.names_of(step, named);
        for block in blocks_of(step) {
            self.names_within(block, named);
        }
    }

    fn names_of(&self, step: &Step, named: &mut BTreeSet<usize>) {
        match &step.act {
            Act::Run { atoms, .. } | Act::Await { atoms, .. } => named.extend(atoms),
            Act::First {
                operands,
                cancelled,
                ..
            } => {
                let operands = operands.iter().flat_map(|operand| &operand.atoms);
                named.extend(operands.flatten());
                named.insert(*cancelled);
            }
            _ => {}
        }
    }

    /// The atoms that a statement reads: those of its selector, and those that
    /// its task sets speak of.
    fn names_before(&mut self, step: &Step, named: &mut BTreeSet<usize>) {
        let around = match &step.act {
            Act::Await { around, .. } | Act::First { around, .. } => Some(*around),
            Act::Supervise { around, .. } => *around,
            _ => None,
        };
        let sets = around.map(|around| [around.sets, around.faults]);
        for formula in sets.into_iter().flatten().chain([step.guard]) {
            let formula = self.kernel.import(self.query, formula);
            self.kernel.names(formula, named);
        }
    }

    /// All of these of a block and of those within it. The walk says what is
    /// wrong with how they nest.
    fn names_within(&mut self, block: usize, named: &mut BTreeSet<usize>) {
        let skeleton = self.skeleton;
        let mut seen = BTreeSet::new();
        let mut open = vec![block];
        while let Some(block) = open.pop() {
            let steps = skeleton.blocks.get(block).filter(|_| seen.insert(block));
            for step in steps.into_iter().flatten() {
                self.names_before(step, named);
                self.names_of(step, named);
                open.extend(blocks_of(step));
            }
        }
    }

    /// `R(q) → H(q)`.
    fn is_in_head(&mut self, head: &States, at: At, histories: Formula) -> Result<(), String> {
        let known = head.get(&at).copied().unwrap_or(bdd::FALSE);
        if self.kernel.diagram.minus(histories, known) == bdd::FALSE {
            return Ok(());
        }
        let state = self.name(at.now);
        Err(format!(
            "the loop has not all its histories in the state {state}"
        ))
    }
}

/// The blocks that a statement has.
fn blocks_of(step: &Step) -> Vec<usize> {
    match &step.act {
        Act::Loop { block, .. } => vec![*block],
        Act::Boundary { work, contingency } => vec![*work, *contingency],
        _ => Vec::new(),
    }
}

// What the policies of controls and those of resources both ask.

impl Kernel {
    /// Whether the histories cannot happen, as far as this kernel has seen a
    /// proof of it.
    pub(super) fn is_excluded(&mut self, histories: Formula) -> bool {
        let Kernel {
            refuted, diagram, ..
        } = self;
        histories == bdd::FALSE
            || refuted.contains(&histories)
            || refuted
                .iter()
                .any(|goal| diagram.minus(histories, *goal) == bdd::FALSE)
    }

    /// Adds the atoms that a formula reads.
    pub(super) fn names(&self, formula: Formula, named: &mut BTreeSet<usize>) {
        let mut seen = BTreeSet::new();
        let mut open = vec![formula];
        while let Some(formula) = open.pop() {
            if formula >= 2 && seen.insert(formula) {
                let node = self.diagram.node(formula);
                named.insert(node.var);
                open.extend([node.low, node.high]);
            }
        }
    }

    /// That a formula of a loop is over the history atoms that are not of its
    /// body.
    pub(super) fn is_around(
        &self,
        query: &Query,
        histories: Formula,
        inside: &BTreeSet<usize>,
    ) -> Result<(), String> {
        let mut names = BTreeSet::new();
        self.names(histories, &mut names);
        let is_around = |atom: &usize| *atom < query.first_theory_var && !inside.contains(atom);
        if names.iter().all(is_around) {
            return Ok(());
        }
        Err("a formula of a loop names what is known within it".to_string())
    }

    /// That the formulas of a loop are over atoms that are `named` before it or in
    /// its body. Those that are not of its body were decided before the loop, so
    /// they are in the next iteration what they are in this one. The loop's own
    /// atoms are not among them: the facts say of these how this iteration would
    /// leave it.
    pub(super) fn is_known_before<'f>(
        &self,
        head: impl Iterator<Item = &'f Formula>,
        named: &BTreeSet<usize>,
    ) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for &histories in head {
            self.names(histories, &mut names);
        }
        if names.is_subset(named) {
            return Ok(());
        }
        Err("a formula of a loop names what is not known before it".to_string())
    }
}

/// The operation that a policy sees in what a statement runs. A behavior does
/// not see the program's own controls, which have a body ([PL8]).
fn seen(machine: &Machine, enters: Enters) -> Option<PolicyEvent> {
    let is_seen = !machine.is_behavior || enters.body.is_none();
    enters.event.filter(|_| is_seen)
}

fn is_of_the_host(operand: &Operand) -> bool {
    matches!(operand.event, Some(PolicyEvent::Control(_)))
}

/// The line of a policy for an operation in a state. In a behavior the
/// operation is forbidden where there is none ([PL8]).
pub(super) fn rule_of(
    machine: &Machine,
    event: Option<PolicyEvent>,
    state: StateId,
) -> Result<Option<&PolicyRule>, String> {
    const UNLISTED: &PolicyRule = &PolicyRule::Forbidden;
    let Some(known) = machine.states.get(state) else {
        return Err(format!("the policy has no state {state}"));
    };
    let rule = event.and_then(|event| known.lines.get(&event));
    let is_missing = machine.is_behavior && event.is_some();
    Ok(rule.or(is_missing.then_some(UNLISTED)))
}

/// Where the line leads that an operation has in `state` when it ends so. An
/// operation without a line leads nowhere else.
pub(super) fn target(
    rule: Option<&PolicyRule>,
    with: Option<usize>,
    state: StateId,
) -> Result<PolicyTarget, String> {
    Ok(match (rule, with) {
        (None, _) => PolicyTarget::State(state),
        (Some(PolicyRule::Forbidden), _) => PolicyTarget::Forbidden,
        (Some(PolicyRule::Steps { alternatives, .. }), Some(with)) => {
            let target = alternatives.get(with).copied();
            target.ok_or(format!("alternative {with} leads nowhere"))?
        }
        (Some(PolicyRule::Steps { fault, .. }), None) => fault.ok_or("a fault leads nowhere")?,
    })
}

pub(super) fn name_of(machine: &Machine, state: StateId) -> String {
    match machine.states.get(state) {
        Some(known) => format!("`{}`", known.name),
        None => format!("{state}, which the policy has not"),
    }
}
