//! The certificate of a policy (`docs/v2/facts.md`, [V6]; the rules are in
//! `docs/v2/core.md`, section 7.9).
//!
//! The kernel is given the skeletons of the bodies, the policy and the
//! control that it is required of. It walks each body once for each state in
//! which the table says that it can begin, with the formulas of its loops and
//! the summaries read from the table, and checks that what a rule adds is
//! there. A history is left out only where its formula is `⊥` or the negated
//! goal of an entailment that the kernel of that body has validated.
//!
//! It shares no code with the search (`check/policies.rs`).

use super::{Kernel, Query};
use crate::bdd::{self, Formula};
use crate::skeleton::{
    Act, Beginning, Enters, Machine, Policed, PolicyProof, Skeleton, States, Summary, Table,
};
use crate::typed::{PolicyRule, PolicyTarget, StateId};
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
    let of = |error| format!("the policy `{}` of `{name}`: {error}", machine.name);
    for body in &table.silent {
        is_silent(skeletons, machine, table, *body).map_err(of)?;
    }
    let first = table.beginnings.first();
    if first.map(|first| (first.body, first.state)) != Some((*root, 0)) {
        return Err(of(
            "the control does not begin in the first state".to_string()
        ));
    }
    let mut summaries = HashMap::new();
    for Beginning {
        body,
        state,
        summary,
        ..
    } in &table.beginnings[1..]
    {
        if summaries.insert((*body, *state), summary).is_some() {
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
        };
        let states = States::from([(beginning.state, bdd::TRUE)]);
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
            Act::Run { enters, .. } => {
                entered.extend(enters.body);
                events.extend(enters.event);
            }
            Act::Supervise {
                work, contingency, ..
            } => entered.extend([*work, *contingency]),
            Act::Task(named) => {
                entered.extend(named.iter().filter_map(|enters| enters.body));
                events.extend(named.iter().filter_map(|enters| enters.event));
            }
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
            states.any(|state| state.lines.contains_key(event))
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
    silent: &'a BTreeSet<usize>,
    summaries: &'a HashMap<(usize, StateId), &'a Summary>,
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
}

impl<'a> Walk<'a> {
    fn add(&mut self, states: &mut States, state: StateId, histories: Formula) {
        if histories != bdd::FALSE {
            let known = states.entry(state).or_insert(bdd::FALSE);
            *known = self.kernel.diagram.or(*known, histories);
        }
    }

    fn within(&mut self, states: &States, guard: Formula) -> States {
        let mut out = States::new();
        for (&state, &histories) in states {
            let both = self.kernel.diagram.and(histories, guard);
            self.add(&mut out, state, both);
        }
        out
    }

    /// Whether the histories cannot happen, as far as this kernel has seen a
    /// proof of it.
    fn is_excluded(&self, histories: Formula) -> bool {
        histories == bdd::FALSE || self.kernel.refuted.contains(&histories)
    }

    /// An obligation of [PL6].
    fn forbid(&self, state: StateId, histories: Formula, what: &str) -> Result<(), String> {
        if self.is_excluded(histories) {
            return Ok(());
        }
        Err(format!("{what} in the state {}", self.name(state)))
    }

    fn name(&self, state: StateId) -> String {
        match self.machine.states.get(state) {
            Some(known) => format!("`{}`", known.name),
            None => format!("{state}, which the policy has not"),
        }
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
            let reach = self.within(&live, guard);
            if reach.is_empty() {
                continue;
            }
            self.line = step.line;
            let after = self.step(&step.act, reach)?;
            let not_run = self.kernel.diagram.not(guard);
            live = self.within(&live, not_run);
            for (state, histories) in after {
                self.add(&mut live, state, histories);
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
            Act::Supervise {
                work,
                contingency,
                faults,
            } => return self.supervise((*work, *contingency), *faults, reach),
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
                for (&state, &histories) in &reach {
                    if !self.is_excluded(histories) {
                        self.is_in_head(&head, state, histories)?;
                    }
                }
            }
            Act::Leave => {
                let Some(mut open) = self.loops.pop() else {
                    return Err("`□` outside of a loop".to_string());
                };
                for (state, histories) in reach {
                    self.add(&mut open.leaves, state, histories);
                }
                self.loops.push(open);
            }
            Act::Exit(alternative) => {
                if self.skeleton.is_boundary {
                    return Err("`■` in a body of a named boundary".to_string());
                }
                for (&state, &histories) in &reach {
                    self.exit(*alternative, state, histories)?;
                }
            }
            Act::Fault => {
                for (&state, &histories) in &reach {
                    self.fault(state, histories)?;
                }
            }
            // The end of a run asks nothing. After that of a body of a named
            // boundary its caller goes on ([PL4]).
            Act::End => {
                for (&state, &histories) in &reach {
                    let is_known = self.beginning.summary.on.contains(&state);
                    if self.skeleton.is_boundary && !is_known && !self.is_excluded(histories) {
                        return Err(self.not_there("an end", state));
                    }
                }
            }
            Act::Never => {}
            Act::Task(_) => return Err("there is no rule for tasks yet".to_string()),
        }
        Ok(States::new())
    }

    fn not_there(&self, what: &str, state: StateId) -> String {
        format!(
            "the summary has not {what} in the state {}",
            self.name(state)
        )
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
        let body = enters.body.filter(|body| !self.silent.contains(body));
        let mut after = States::new();
        for (&state, &histories) in reach {
            if self.rule(enters, state)? == Some(&PolicyRule::Forbidden) {
                self.forbid(state, histories, "a forbidden operation may begin")?;
                continue;
            }
            // How it can end, each with the state of the policy just before
            // it completes.
            let mut ends: Vec<(Option<usize>, StateId)> = Vec::new();
            if let Some(body) = body {
                if self.is_excluded(histories) {
                    continue;
                }
                let summary = self.summary(body, state)?;
                ends.extend(summary.exits.iter().map(|&(with, end)| (Some(with), end)));
                ends.extend(summary.faults.iter().map(|&end| (None, end)));
            } else {
                ends.extend((0..atoms.len()).map(|with| (Some(with), state)));
                ends.extend(faults.then_some((None, state)));
            }
            for (with, end) in ends {
                let on = match with {
                    None => histories,
                    Some(with) => match atoms.get(with) {
                        Some(&atom) if atom < self.query.first_theory_var => {
                            let atom = self.kernel.diagram.variable(atom);
                            self.kernel.diagram.and(histories, atom)
                        }
                        _ => return Err(format!("alternative {with} has no history atom")),
                    },
                };
                let target = match (self.rule(enters, end)?, with) {
                    (None, _) => PolicyTarget::State(end),
                    (Some(PolicyRule::Forbidden), _) => PolicyTarget::Forbidden,
                    (Some(PolicyRule::Steps { alternatives, .. }), Some(with)) => {
                        let target = alternatives.get(with).copied();
                        target.ok_or(format!("alternative {with} leads nowhere"))?
                    }
                    (Some(PolicyRule::Steps { fault, .. }), None) => {
                        fault.ok_or("a fault leads nowhere")?
                    }
                };
                match (target, with) {
                    (PolicyTarget::Forbidden, _) => {
                        self.forbid(end, on, "an operation may complete as it must not")?;
                    }
                    (PolicyTarget::State(next), Some(_)) => self.add(&mut after, next, on),
                    (PolicyTarget::State(next), None) => self.fault(next, on)?,
                }
            }
        }
        Ok(after)
    }

    /// The line of the policy for an operation in a state.
    fn rule(&self, enters: Enters, state: StateId) -> Result<Option<&'a PolicyRule>, String> {
        let Some(known) = self.machine.states.get(state) else {
            return Err(format!("the policy has no state {state}"));
        };
        Ok(enters.event.and_then(|event| known.lines.get(&event)))
    }

    fn summary(&self, body: usize, state: StateId) -> Result<&'a Summary, String> {
        let summary = self.summaries.get(&(body, state)).copied();
        summary.ok_or_else(|| {
            let state = self.name(state);
            format!("body {body} is entered and does not begin in the state {state}")
        })
    }

    /// `supervise b` ([PL4]).
    fn supervise(
        &mut self,
        (work, contingency): (usize, usize),
        faults: bool,
        reach: States,
    ) -> Result<States, String> {
        if self.silent.contains(&work) && self.silent.contains(&contingency) {
            if faults {
                for (&state, &histories) in &reach {
                    self.fault(state, histories)?;
                }
            }
            return Ok(reach);
        }
        let mut after = States::new();
        for (&state, &histories) in &reach {
            if self.is_excluded(histories) {
                continue;
            }
            let work = self.summary(work, state)?;
            let mut on = work.on.clone();
            for &begins in &work.faults {
                let end = self.summary(contingency, begins)?;
                on.extend(&end.on);
                for &state in &end.faults {
                    self.fault(state, histories)?;
                }
            }
            for state in on {
                self.add(&mut after, state, histories);
            }
        }
        Ok(after)
    }

    /// A step that may fault: the contingency around it begins, or the body
    /// ends.
    fn fault(&mut self, state: StateId, histories: Formula) -> Result<(), String> {
        if let Some(mut faults) = self.faults.pop() {
            self.add(&mut faults, state, histories);
            self.faults.push(faults);
            return Ok(());
        }
        // Nothing goes on after the control that the policy is required of,
        // and a fault is no exit.
        if self.is_root
            || self.beginning.summary.faults.contains(&state)
            || self.is_excluded(histories)
        {
            return Ok(());
        }
        Err(self.not_there("a fault", state))
    }

    fn exit(
        &mut self,
        alternative: usize,
        state: StateId,
        histories: Formula,
    ) -> Result<(), String> {
        if self.is_root {
            let known = self.machine.states.get(state);
            if known.is_none_or(|known| known.no_exit.contains(&alternative)) {
                self.forbid(state, histories, "the control may exit")?;
            }
            return Ok(());
        }
        let is_known = self.beginning.summary.exits.contains(&(alternative, state));
        if is_known || self.is_excluded(histories) {
            return Ok(());
        }
        Err(self.not_there(&format!("an exit with alternative {alternative}"), state))
    }

    /// A loop ([PL3]): the states after it.
    fn go_in(
        &mut self,
        block: usize,
        inside: &BTreeSet<usize>,
        reach: &States,
    ) -> Result<States, String> {
        let mut head = States::new();
        for (&state, &histories) in self.beginning.heads.get(&block).into_iter().flatten() {
            let histories = self.kernel.import(self.query, histories);
            self.is_around(histories, inside)?;
            self.add(&mut head, state, histories);
        }
        for (&state, &histories) in reach {
            self.is_in_head(&head, state, histories)?;
        }
        self.loops.push(Open {
            block,
            head: head.clone(),
            leaves: States::new(),
        });
        self.block(block, head)?;
        Ok(self.loops.pop().expect("this loop").leaves)
    }

    /// `R(q) → H(q)`.
    fn is_in_head(
        &mut self,
        head: &States,
        state: StateId,
        histories: Formula,
    ) -> Result<(), String> {
        let known = head.get(&state).copied().unwrap_or(bdd::FALSE);
        if self.kernel.diagram.minus(histories, known) == bdd::FALSE {
            return Ok(());
        }
        let state = self.name(state);
        Err(format!(
            "the loop has not all its histories in the state {state}"
        ))
    }

    /// That a formula of a loop is over the history atoms that are not of its
    /// body.
    fn is_around(&self, histories: Formula, inside: &BTreeSet<usize>) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        let mut open = vec![histories];
        while let Some(formula) = open.pop() {
            if formula < 2 || !seen.insert(formula) {
                continue;
            }
            let node = self.kernel.diagram.node(formula);
            if node.var >= self.query.first_theory_var || inside.contains(&node.var) {
                return Err("a formula of a loop names what is known within it".to_string());
            }
            open.extend([node.low, node.high]);
        }
        Ok(())
    }
}
