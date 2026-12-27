//! The policies in force (section 6.13 of the core): the state of each one,
//! at an activation or at an open resource, and where a run is stuck by it.
//! The behavior of a control is held as a policy that is required of it, and
//! sees one thread.

use super::{Fail, FirstPart, Machine, Value, fail};
use crate::typed::{
    ControlId, FirstOperand, Operation, PolicyDef, PolicyEvent, PolicyId, PolicyLine, PolicyRule,
    PolicyTarget, Program, ResourceId, StateId,
};
use std::cell::Cell;
use std::rc::Rc;

/// A policy that is required of a control, or its behavior, at one run of it
/// ([E-Watch]). The activation holds it, and the tasks that begin while the
/// activation is on the stack share it, but for the behavior: that one is not
/// shared with the members of a task set.
#[derive(Clone)]
pub(super) struct Watch {
    policy: PolicyId,
    of: ControlId,
    state: Rc<Cell<StateId>>,
}

/// The host's record of a resource ([E-Resource]).
pub(super) struct Record {
    pub(super) open: bool,
    /// The state of each policy that the type of the resource keeps, in the
    /// order of `ResourceDef::keeps` ([E-Watch]).
    states: Vec<StateId>,
}

impl Record {
    /// A resource that the host has just made.
    pub(super) fn open(program: &Program, resource: ResourceId) -> Self {
        Self {
            open: true,
            states: vec![0; program.resources[resource].keeps.len()],
        }
    }
}

/// An open resource that an operation is given, by value or through a
/// borrow, and the index of the parameter.
pub(super) type Subject = (usize, (ResourceId, u64));

/// An operation that a policy or a behavior can speak of.
#[derive(Clone, Copy)]
pub(super) enum Watched {
    Emit,
    Control(ControlId),
    /// What a thread does with a set of members of this control. No policy has
    /// a line for these ([W22]).
    Spawn(ControlId),
    Cancel(ControlId),
    Next(ControlId),
}

impl Watched {
    fn name(self, program: &Program) -> String {
        let of = |word: &str, id: ControlId| format!("{word}{}", program.controls[id].name);
        match self {
            Watched::Emit => "emit".to_string(),
            Watched::Control(id) => of("", id),
            Watched::Spawn(id) => of("spawn ", id),
            Watched::Cancel(id) => of("cancel ", id),
            Watched::Next(id) => of("next ", id),
        }
    }

    /// What `policy` can have a line for, where it sees the operation. A
    /// behavior does not see the controls of the program.
    fn seen_by(self, policy: &PolicyDef, program: &Program) -> Option<PolicyEvent> {
        match self {
            Watched::Emit => Some(PolicyEvent::Emit),
            Watched::Control(id) => {
                let is_seen = !policy.is_behavior || program.controls[id].body.is_none();
                is_seen.then_some(PolicyEvent::Control(id))
            }
            Watched::Spawn(id) => Some(PolicyEvent::Spawn(id)),
            Watched::Cancel(id) => Some(PolicyEvent::Cancel(id)),
            Watched::Next(id) => Some(PolicyEvent::Next(id)),
        }
    }

    /// The operation, given the subject of a policy in `parameter`.
    fn given(self, parameter: usize) -> Option<PolicyEvent> {
        match self {
            Watched::Control(id) => Some(PolicyEvent::Given(id, parameter)),
            _ => None,
        }
    }
}

/// How an operation completed: with an alternative of its contract, or with a
/// fault.
#[derive(Clone, Copy)]
pub(super) enum Completed {
    With(usize),
    Fault,
}

impl Machine<'_> {
    /// The policies that a new activation of `control` holds, and its
    /// behavior, each in its first state.
    pub(super) fn watches_of(&self, control: ControlId) -> Vec<Watch> {
        let of = &self.program.controls[control];
        let policies = of.satisfies.iter().chain(&of.behavior);
        policies
            .map(|&policy| Watch {
                policy,
                of: control,
                state: Rc::new(Cell::new(0)),
            })
            .collect()
    }

    /// The policies that see what the current task does now, those of the
    /// innermost activation first: a task that this one begins is seen by
    /// them too.
    pub(super) fn watching(&self) -> Vec<Watch> {
        if !self.policed {
            return Vec::new();
        }
        let own = self.stack.iter().rev().flat_map(|act| &act.watches);
        let below = &self.tasks[self.current_task].watches;
        own.chain(below).cloned().collect()
    }

    /// Those that see what a member does that this task spawns now.
    pub(super) fn watching_members(&self) -> Vec<Watch> {
        let mut watching = self.watching();
        watching.retain(|watch| !self.program.policies[watch.policy].is_behavior);
        watching
    }

    /// The open resources among `arguments`, which are read through their
    /// borrows.
    pub(super) fn subjects(&self, arguments: &[Value]) -> Vec<Subject> {
        if !self.policed {
            return Vec::new();
        }
        let mut subjects = Vec::new();
        for (index, argument) in arguments.iter().enumerate() {
            if let Value::Resource { ty, id, .. } = argument
                && self.is_open(*ty, *id)
            {
                subjects.push((index, (*ty, *id)));
            }
        }
        subjects
    }

    pub(super) fn is_open(&self, resource: ResourceId, id: u64) -> bool {
        self.resources
            .get(&(resource, id))
            .is_some_and(|record| record.open)
    }

    /// The resource is closed or released. Its record keeps the states: the
    /// completion that closes it is the last one that its policies see, and
    /// a resource that the host gives back goes on where that step led.
    pub(super) fn close(&mut self, resource: (ResourceId, u64)) {
        if let Some(record) = self.resources.get_mut(&resource) {
            record.open = false;
        }
    }

    /// [E-Begin]: no policy that sees `operation`, which is given
    /// `arguments` with their borrows read, forbids it in its state.
    pub(super) fn begin(&mut self, operation: Watched, arguments: &[Value]) -> Result<(), Fail> {
        if !self.policed {
            return Ok(());
        }
        let forbids = |line: &PolicyLine| line.rule == PolicyRule::Forbidden;
        let name = operation.name(self.program);
        let watching = self.watching();
        let mut seen = !watching.is_empty();
        for watch in watching {
            let policy = &self.program.policies[watch.policy];
            let Some(event) = operation.seen_by(policy, self.program) else {
                continue;
            };
            let why = match policy.line(watch.state.get(), event) {
                Some(line) if forbids(line) => because(line),
                None if policy.is_behavior => UNLISTED.to_string(),
                _ => continue,
            };
            let who = self.watched(&watch);
            return self.broken("E-Begin", format!("`{name}` begins {who}{why}"));
        }
        for (parameter, resource) in self.subjects(arguments) {
            let Some(event) = operation.given(parameter) else {
                continue;
            };
            for (index, &kept) in self.program.resources[resource.0].keeps.iter().enumerate() {
                seen = true;
                let state = self.resources[&resource].states[index];
                if let Some(line) = self.program.policies[kept].line(state, event)
                    && forbids(line)
                {
                    let who = self.kept(resource, kept, state);
                    return self
                        .broken("E-Begin", format!("`{name}` begins {who}{}", because(line)));
                }
            }
        }
        if seen {
            self.count("E-Begin");
        }
        Ok(())
    }

    /// [E-Step]: each policy that sees `operation` takes the step of its
    /// completion.
    pub(super) fn step_policies(
        &mut self,
        operation: Watched,
        completed: Completed,
        subjects: &[Subject],
    ) -> Result<(), Fail> {
        if !self.policed {
            return Ok(());
        }
        let watching = self.watching();
        let mut seen = !watching.is_empty();
        for watch in watching {
            let state = watch.state.get();
            let policy = &self.program.policies[watch.policy];
            let Some(event) = operation.seen_by(policy, self.program) else {
                continue;
            };
            match self.target(watch.policy, state, event, completed) {
                Ok(next) => watch.state.set(next),
                Err(why) => {
                    let who = self.watched(&watch);
                    let how = self.how(operation, completed);
                    return self.broken("E-Step", format!("{how} {who}{why}"));
                }
            }
        }
        for &(parameter, resource) in subjects {
            let Some(event) = operation.given(parameter) else {
                continue;
            };
            for (index, &kept) in self.program.resources[resource.0].keeps.iter().enumerate() {
                seen = true;
                let state = self.resources[&resource].states[index];
                match self.target(kept, state, event, completed) {
                    Ok(next) => {
                        let record = self.resources.get_mut(&resource).expect("a record");
                        record.states[index] = next;
                    }
                    Err(why) => {
                        let who = self.kept(resource, kept, state);
                        let how = self.how(operation, completed);
                        return self.broken("E-Step", format!("{how} {who}{why}"));
                    }
                }
            }
        }
        if seen {
            self.count("E-Step");
        }
        Ok(())
    }

    /// `control` completes, whose activation has been popped and was given
    /// `arguments` ([E-Exit], [E-Unwind]). That of the entry is no operation,
    /// since no statement named it ([E-Begin]), and no policy sees its end.
    pub(super) fn step_popped(
        &mut self,
        control: ControlId,
        completed: Completed,
        arguments: &[Value],
    ) -> Result<(), Fail> {
        let is_member = self.tasks[self.current_task].member_of.is_some();
        if self.stack.is_empty() && self.runs.len() == 1 && !is_member {
            return Ok(());
        }
        let subjects = self.subjects(arguments);
        self.step_policies(Watched::Control(control), completed, &subjects)
    }

    /// Each operation of the host in an `await first` that selects its own
    /// `cancelled` completes with `cancelled`, in written order ([E-Step]).
    pub(super) fn step_cancelled(
        &mut self,
        operands: &[FirstOperand],
        parts: &[FirstPart],
    ) -> Result<(), Fail> {
        for (operand, part) in operands.iter().zip(parts) {
            if let (Operation::AwaitControl(callee), FirstPart::Withdrawn { subjects }) =
                (&operand.op_kind, part)
            {
                let cancelled = Completed::With(self.program.controls[*callee].cancelled());
                self.step_policies(Watched::Control(*callee), cancelled, subjects)?;
            }
        }
        Ok(())
    }

    /// [E-Settle]: no policy that is required of `activation` forbids its
    /// exit with `alternative` in its state.
    pub(super) fn settle(&mut self, activation: &[Watch], alternative: usize) -> Result<(), Fail> {
        for watch in activation {
            let state = &self.program.policies[watch.policy].states[watch.state.get()];
            let control = &self.program.controls[watch.of];
            let with = &control.contract[alternative].name;
            if self.program.policies[watch.policy].is_behavior && state.no_exit_with.contains(with)
            {
                let who = self.watched(watch);
                let how = format!("`{}` exits with `{with}`", control.name);
                return self.broken("E-Settle", format!("{how} {who}{UNLISTED}"));
            }
            let line = if state.no_exit_with.contains(with) {
                format!("■ {with} → ⊥")
            } else if state.no_exit {
                "■ → ⊥".to_string()
            } else {
                continue;
            };
            let who = self.watched(watch);
            return self.broken(
                "E-Settle",
                format!("`{}` exits with `{with}` {who}: `{line}`", control.name),
            );
        }
        if !activation.is_empty() {
            self.count("E-Settle");
        }
        Ok(())
    }

    /// Where the policy goes from `state`, or why it may not.
    fn target(
        &self,
        policy: PolicyId,
        state: StateId,
        event: PolicyEvent,
        completed: Completed,
    ) -> Result<StateId, String> {
        let policy = &self.program.policies[policy];
        let Some(line) = policy.line(state, event) else {
            if policy.is_behavior {
                return Err(UNLISTED.to_string());
            }
            return Ok(state);
        };
        let target = match &line.rule {
            PolicyRule::Forbidden => return Err(because(line)),
            PolicyRule::Steps {
                alternatives,
                fault,
            } => match completed {
                Completed::With(alternative) => alternatives[alternative],
                // Only an operation that `faults` completes so, and its line
                // says where that leads ([W19]).
                Completed::Fault => fault.expect("the line of an operation that faults"),
            },
        };
        match target {
            PolicyTarget::State(next) => Ok(next),
            PolicyTarget::Forbidden if policy.is_behavior => Err(UNLISTED.to_string()),
            PolicyTarget::Forbidden => Err(", which leads to `⊥`".to_string()),
        }
    }

    fn how(&self, operation: Watched, completed: Completed) -> String {
        let name = operation.name(self.program);
        let with = match (operation, completed) {
            (Watched::Spawn(_) | Watched::Cancel(_), _) => return format!("`{name}`"),
            (_, Completed::Fault) => "fault",
            (Watched::Emit, Completed::With(_)) => "done",
            (Watched::Control(id) | Watched::Next(id), Completed::With(alternative)) => {
                let contract = &self.program.controls[id].contract;
                // What `next` has after them is `empty` ([E-Next]).
                contract.get(alternative).map_or("empty", |with| &with.name)
            }
        };
        format!("`{name}` completes with `{with}`")
    }

    fn watched(&self, watch: &Watch) -> String {
        let policy = &self.program.policies[watch.policy];
        if policy.is_behavior {
            let state = &policy.states[watch.state.get()].name;
            return format!(
                "in the state `{state}` of the behavior of `{}`",
                policy.name
            );
        }
        format!(
            "in the state `{}` of the policy `{}` of `{}`",
            policy.states[watch.state.get()].name,
            policy.name,
            self.program.controls[watch.of].name
        )
    }

    fn kept(&self, (resource, id): (ResourceId, u64), policy: PolicyId, state: StateId) -> String {
        let policy = &self.program.policies[policy];
        format!(
            "in the state `{}` of the policy `{}` of `{}#{id}`",
            policy.states[state].name, policy.name, self.program.resources[resource].name
        )
    }

    /// The execution is stuck at the statement that waits, which for the
    /// root of a run is the `run` of its caller. For the end of a member of a
    /// task set, which no statement need wait for, it is the last one of the
    /// member.
    fn broken(&mut self, clause: &'static str, detail: String) -> Result<(), Fail> {
        let run = self.runs.last().expect("a run");
        if self.stack.is_empty()
            && run.root_task == self.current_task
            && let Some(caller) = run.caller_task
        {
            // Nothing runs after this, so the caller has the turn.
            self.activate_task(caller);
        }
        if !self.stack.is_empty() {
            self.locate();
        }
        fail(11, clause, detail)
    }
}

/// Why a behavior forbids something.
const UNLISTED: &str = ", which does not list it";

/// The line that forbids, as it is written.
fn because(line: &PolicyLine) -> String {
    match &line.effect {
        Some(effect) => format!(": `uses {effect} → ⊥`"),
        None => ", which forbids it".to_string(),
    }
}
