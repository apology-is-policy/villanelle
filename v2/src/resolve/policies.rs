//! The policies of a program ([W19], [W20], [W21] of the core): what each
//! line speaks of, where it leads, and of what each policy is required. Its
//! behaviors too ([W22]).

use super::{Error, fail};
use crate::syntax;
use crate::typed::{
    BuiltinOp, Control, ControlId, PolicyDef, PolicyEvent, PolicyId, PolicyLine, PolicyRule,
    PolicyState, PolicyTarget, Program, ResourceId, StateId, Type,
};
use std::cell::Cell;

type Resolved<T> = Result<T, Error>;

/// Reads the policies, the requirements, what each resource keeps and the
/// behaviors into `program`, whose controls are resolved.
pub(super) fn read<'a>(
    program: &mut Program,
    declarations: &'a [syntax::Declaration],
    at: &Cell<&'a str>,
) -> Resolved<()> {
    for declaration in declarations {
        if let syntax::Declaration::Policy(policy) = declaration {
            at.set(&policy.name);
            if program
                .policies
                .iter()
                .any(|other| other.name == policy.name)
            {
                return fail(
                    policy.line,
                    "C1",
                    format!("policy `{}` is declared twice", policy.name),
                );
            }
            let read = read_policy(program, policy)?;
            program.policies.push(read);
        }
    }
    for declaration in declarations {
        match declaration {
            syntax::Declaration::Require(require) => {
                at.set(&require.control);
                read_requirement(program, require)?;
            }
            syntax::Declaration::Resource(resource) => {
                at.set(&resource.name);
                read_kept(program, resource)?;
            }
            syntax::Declaration::Behavior(behavior) => {
                at.set(&behavior.control);
                read_behavior(program, behavior)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn read_policy(program: &Program, source: &syntax::PolicyDecl) -> Resolved<PolicyDef> {
    let name = &source.name;
    let subject = match &source.subject {
        None => None,
        Some((_, resource)) => {
            let Some(id) = program.resources.iter().position(|r| r.name == *resource) else {
                return fail(
                    source.line,
                    "W21",
                    format!(
                        "the subject of the policy `{name}` has the type `{resource}`, which is no resource"
                    ),
                );
            };
            Some(id)
        }
    };
    if source.states.is_empty() {
        return fail(
            source.line,
            "W19",
            format!("the policy `{name}` has no state"),
        );
    }
    for (index, state) in source.states.iter().enumerate() {
        if source.states[..index]
            .iter()
            .any(|earlier| earlier.name == state.name)
        {
            return fail(
                state.line,
                "W19",
                format!("the policy `{name}` has two states `{}`", state.name),
            );
        }
    }
    let reader = Reader {
        program,
        source,
        subject,
    };
    let mut states = Vec::with_capacity(source.states.len());
    for index in 0..source.states.len() {
        states.push(reader.state(index)?);
    }
    Ok(PolicyDef {
        name: name.clone(),
        public: source.public,
        is_behavior: false,
        subject,
        states,
    })
}

struct Reader<'p> {
    program: &'p Program,
    source: &'p syntax::PolicyDecl,
    subject: Option<ResourceId>,
}

impl Reader<'_> {
    fn state(&self, index: usize) -> Resolved<PolicyState> {
        let source = &self.source.states[index];
        let mut state = PolicyState {
            name: source.name.clone(),
            lines: Vec::new(),
            no_exit: false,
            no_exit_with: Vec::new(),
        };
        let mut effects: Vec<&str> = Vec::new();
        let twice = |line: u32, what: &str| {
            fail(
                line,
                "W19",
                format!("the state `{}` has two lines for `{what}`", source.name),
            )
        };
        for line in &source.lines {
            match &line.rule {
                syntax::PolicyRule::Forbidden(event) => {
                    let found = self.event(event, line.line)?;
                    if state.lines.iter().any(|other| other.event == found) {
                        return twice(line.line, &event.operation);
                    }
                    state.lines.push(PolicyLine {
                        event: found,
                        rule: PolicyRule::Forbidden,
                        effect: None,
                    });
                }
                syntax::PolicyRule::Steps(event, steps) => {
                    let found = self.event(event, line.line)?;
                    if state.lines.iter().any(|other| other.event == found) {
                        return twice(line.line, &event.operation);
                    }
                    let rule = self.steps(&event.operation, found, steps, line.line)?;
                    self.moves_what_it_changes(index, found, &rule, line.line)?;
                    state.lines.push(PolicyLine {
                        event: found,
                        rule,
                        effect: None,
                    });
                }
                syntax::PolicyRule::Effect(effect) => {
                    if effects.contains(&effect.as_str()) {
                        return twice(line.line, &format!("uses {effect}"));
                    }
                    effects.push(effect);
                }
                syntax::PolicyRule::Exit(alternative) => {
                    if self.subject.is_some() {
                        return fail(
                            line.line,
                            "W21",
                            format!(
                                "the policy `{}` has a subject, and a line with `■` speaks of the exits of a control",
                                self.source.name
                            ),
                        );
                    }
                    match alternative {
                        None if state.no_exit => return twice(line.line, "■"),
                        None => state.no_exit = true,
                        Some(name) if state.no_exit_with.contains(name) => {
                            return twice(line.line, &format!("■ {name}"));
                        }
                        Some(name) => state.no_exit_with.push(name.clone()),
                    }
                }
            }
        }
        // An operation's own line stands before one for its effect.
        for effect in effects {
            for event in self.with_effect(effect) {
                if state.lines.iter().all(|line| line.event != event) {
                    state.lines.push(PolicyLine {
                        event,
                        rule: PolicyRule::Forbidden,
                        effect: Some(effect.to_string()),
                    });
                }
            }
        }
        Ok(state)
    }

    /// The operations of the host with the effect `effect`, given the
    /// subject where the policy has one.
    fn with_effect(&self, effect: &str) -> Vec<PolicyEvent> {
        let mut events = Vec::new();
        for (id, control) in self.program.controls.iter().enumerate() {
            if control.body.is_some() || !control.uses.iter().any(|used| used == effect) {
                continue;
            }
            match self.subject {
                None => events.push(PolicyEvent::Control(id)),
                Some(resource) => events.extend(
                    given_in(control, resource).map(|parameter| PolicyEvent::Given(id, parameter)),
                ),
            }
        }
        if self.subject.is_none() && effect == BuiltinOp::EMIT_EFFECT {
            events.push(PolicyEvent::Emit);
        }
        events
    }

    fn event(&self, event: &syntax::PolicyEvent, line: u32) -> Resolved<PolicyEvent> {
        let name = &event.operation;
        if name.contains("⟩.") {
            return fail(
                line,
                "W19",
                format!("`{name}` is a control of a capability, which no policy names"),
            );
        }
        let control = self.program.control(name);
        if control.is_none() && name != BuiltinOp::Emit.name() {
            let what = if self.program.boundary(name).is_some() {
                "is a named boundary"
            } else {
                "is no control of the program"
            };
            return fail(
                line,
                "W19",
                format!("`{name}` {what}: a policy names controls and `emit`"),
            );
        }
        let (resource, given) = match (self.subject, &event.subject) {
            (None, None) => {
                return Ok(control.map_or(PolicyEvent::Emit, PolicyEvent::Control));
            }
            (None, Some(_)) => {
                return fail(
                    line,
                    "W21",
                    format!(
                        "`{name}` is written with a subject, and the policy `{}` has none",
                        self.source.name
                    ),
                );
            }
            (Some(_), None) => {
                return fail(
                    line,
                    "W21",
                    format!(
                        "the policy `{}` has a subject, and `{name}` is written without it",
                        self.source.name
                    ),
                );
            }
            (Some(resource), Some(given)) => (resource, given),
        };
        let subject = self.source.subject.as_ref().map_or("", |(name, _)| name);
        if given.name != subject {
            return fail(
                line,
                "W21",
                format!(
                    "`{}` is not the subject of the policy, which is `{subject}`",
                    given.name
                ),
            );
        }
        let resource_name = &self.program.resources[resource].name;
        let Some(id) = control else {
            return fail(
                line,
                "W21",
                format!("`{name}` has no parameter of the type `{resource_name}`"),
            );
        };
        let control = &self.program.controls[id];
        let mut candidates = given_in(control, resource);
        if let Some(written) = &given.parameter {
            return match candidates.find(|&index| control.parameters[index].name == *written) {
                Some(index) => Ok(PolicyEvent::Given(id, index)),
                None => fail(
                    line,
                    "W21",
                    format!(
                        "`{name}` has no parameter `{written}` of the type `{resource_name}` or a borrow of one"
                    ),
                ),
            };
        }
        match (candidates.next(), candidates.next()) {
            (Some(index), None) => Ok(PolicyEvent::Given(id, index)),
            (None, _) => fail(
                line,
                "W21",
                format!(
                    "`{name}` has no parameter of the type `{resource_name}` or a borrow of one"
                ),
            ),
            (Some(first), Some(_)) => fail(
                line,
                "W21",
                format!(
                    "`{name}` has more than one parameter of the type `{resource_name}`: the line names one, as in `{name}({}: {subject})`",
                    control.parameters[first].name
                ),
            ),
        }
    }

    /// Where a line leads: each alternative of the contract once, and
    /// `fault` where the signature has it ([W19]).
    fn steps(
        &self,
        name: &str,
        event: PolicyEvent,
        steps: &[syntax::PolicyStep],
        line: u32,
    ) -> Resolved<PolicyRule> {
        let (contract, faults): (Vec<&str>, bool) = match event {
            PolicyEvent::Control(id) | PolicyEvent::Given(id, _) => {
                let control = &self.program.controls[id];
                let names = control.contract.iter().map(|a| a.name.as_str());
                (names.collect(), control.faults)
            }
            // No line of a policy speaks of a task set.
            _ => (vec!["done"], false),
        };
        let mut alternatives = vec![None; contract.len()];
        let mut fault = None;
        for step in steps {
            let target = self.target(step.target.as_deref(), line)?;
            let written = &step.alternative;
            // `fault` is a word, and no alternative has it as its name.
            let slot = if written == "fault" {
                if !faults {
                    return fail(
                        line,
                        "W19",
                        format!(
                            "the line for `{name}` has `fault`, which its signature does not say"
                        ),
                    );
                }
                &mut fault
            } else {
                match contract
                    .iter()
                    .position(|alternative| alternative == written)
                {
                    Some(index) => &mut alternatives[index],
                    None => {
                        return fail(
                            line,
                            "W19",
                            format!("`{written}` is no alternative of `{name}`"),
                        );
                    }
                }
            };
            if slot.replace(target).is_some() {
                return fail(
                    line,
                    "W19",
                    format!("the line for `{name}` has `{written}` twice"),
                );
            }
        }
        if faults && fault.is_none() {
            return fail(
                line,
                "W19",
                format!("the line for `{name}` does not say where its `fault` leads"),
            );
        }
        let mut targets = Vec::with_capacity(contract.len());
        for (alternative, target) in contract.iter().zip(alternatives) {
            let Some(target) = target else {
                return fail(
                    line,
                    "W19",
                    format!("the line for `{name}` does not say where `{alternative}` leads"),
                );
            };
            targets.push(target);
        }
        Ok(PolicyRule::Steps {
            alternatives: targets,
            fault,
        })
    }

    fn target(&self, target: Option<&str>, line: u32) -> Resolved<PolicyTarget> {
        let Some(name) = target else {
            return Ok(PolicyTarget::Forbidden);
        };
        match self.source.states.iter().position(|s| s.name == name) {
            Some(state) => Ok(PolicyTarget::State(state)),
            None => fail(
                line,
                "W19",
                format!("`{name}` is no state of the policy `{}`", self.source.name),
            ),
        }
    }

    /// [W21]: an operation that can lead a policy with a subject from
    /// `state` to another one has the subject for itself.
    fn moves_what_it_changes(
        &self,
        state: usize,
        event: PolicyEvent,
        rule: &PolicyRule,
        line: u32,
    ) -> Resolved<()> {
        let (
            PolicyEvent::Given(id, index),
            PolicyRule::Steps {
                alternatives,
                fault,
            },
        ) = (event, rule)
        else {
            return Ok(());
        };
        let changes = alternatives
            .iter()
            .chain(fault)
            .any(|target| matches!(target, PolicyTarget::State(next) if *next != state));
        let control = &self.program.controls[id];
        let parameter = &control.parameters[index];
        if changes && matches!(parameter.ty, Type::Ref(crate::typed::BorrowMode::Shared, _)) {
            return fail(
                line,
                "W21",
                format!(
                    "`{}` leads to another state and has only a shared borrow of the subject: its parameter `{}` has the type `{}`",
                    control.name, parameter.name, parameter.ty
                ),
            );
        }
        Ok(())
    }
}

/// The parameters in which `control` can be given a `resource`: those of its
/// type, or of a borrow of it.
fn given_in(control: &Control, resource: ResourceId) -> impl Iterator<Item = usize> {
    let is = move |ty: &Type| matches!(ty, Type::Resource(id, _) if *id == resource);
    control
        .parameters
        .iter()
        .enumerate()
        .filter(move |(_, parameter)| match &parameter.ty {
            Type::Ref(_, inner) => is(inner),
            ty => is(ty),
        })
        .map(|(index, _)| index)
}

fn policy_named(
    program: &Program,
    name: &str,
    line: u32,
    clause: &'static str,
) -> Resolved<PolicyId> {
    let mut policies = program.policies.iter();
    match policies.position(|p| p.name == name && !p.is_behavior) {
        Some(id) => Ok(id),
        None => fail(
            line,
            clause,
            format!("`{name}` is no policy of the program"),
        ),
    }
}

/// [W20].
fn read_requirement(program: &mut Program, require: &syntax::RequireDecl) -> Resolved<()> {
    let (name, line) = (&require.control, require.line);
    let Some(control) = defined(program, name) else {
        return fail(
            line,
            "W20",
            format!("`{name}` is no control that the program defines"),
        );
    };
    for written in &require.policies {
        let id = policy_named(program, written, line, "W20")?;
        let policy = &program.policies[id];
        if policy.subject.is_some() {
            return fail(
                line,
                "W20",
                format!(
                    "the policy `{written}` has a subject: a resource keeps it, and no control satisfies it"
                ),
            );
        }
        if program.controls[control].satisfies.contains(&id) {
            return fail(
                line,
                "W20",
                format!("the policy `{written}` is required of `{name}` twice"),
            );
        }
        let contract = &program.controls[control].contract;
        for alternative in policy.states.iter().flat_map(|state| &state.no_exit_with) {
            if contract.iter().all(|own| own.name != *alternative) {
                return fail(
                    line,
                    "W20",
                    format!(
                        "the policy `{written}` speaks of the exit `{alternative}`, which `{name}` does not have"
                    ),
                );
            }
        }
        program.controls[control].satisfies.push(id);
    }
    Ok(())
}

/// [W21]: what `extern resource R keeps p̄` puts in force.
fn read_kept(program: &mut Program, source: &syntax::ResourceDecl) -> Resolved<()> {
    let (name, line) = (&source.name, source.line);
    let resource = program
        .resources
        .iter()
        .position(|resource| resource.name == *name)
        .expect("a declared resource");
    for written in &source.keeps {
        let id = policy_named(program, written, line, "W21")?;
        if program.policies[id].subject != Some(resource) {
            return fail(
                line,
                "W21",
                format!("the policy `{written}` has no subject of the type `{name}`"),
            );
        }
        if program.resources[resource].keeps.contains(&id) {
            return fail(
                line,
                "W21",
                format!("`{name}` keeps the policy `{written}` twice"),
            );
        }
        program.resources[resource].keeps.push(id);
    }
    Ok(())
}

/// `program` with these behaviors in place of those that it has.
pub fn with_behaviors(program: &Program, behaviors: &[syntax::BehaviorDecl]) -> Resolved<Program> {
    let mut program = program.clone();
    for control in &mut program.controls {
        control.behavior = None;
    }
    for behavior in behaviors {
        read_behavior(&mut program, behavior)?;
    }
    Ok(program)
}

/// [W22].
fn read_behavior(program: &mut Program, source: &syntax::BehaviorDecl) -> Resolved<()> {
    let (name, line) = (&source.control, source.line);
    let Some(control) = defined(program, name) else {
        return fail(
            line,
            "W22",
            format!("`{name}` is no control that the program defines"),
        );
    };
    if program.controls[control].behavior.is_some() {
        return fail(line, "W22", format!("`{name}` has two behaviors"));
    }
    if source.states.is_empty() {
        return fail(
            line,
            "W22",
            format!("the behavior of `{name}` has no state"),
        );
    }
    let reader = BehaviorReader {
        program,
        source,
        control,
    };
    let mut states = Vec::with_capacity(source.states.len());
    for (index, state) in source.states.iter().enumerate() {
        let mut earlier = source.states[..index].iter();
        if earlier.any(|earlier| earlier.name == state.name) {
            return fail(
                state.line,
                "W22",
                format!("the behavior of `{name}` has two states `{}`", state.name),
            );
        }
        states.push(reader.state(state)?);
    }
    program.controls[control].behavior = Some(program.policies.len());
    program.policies.push(PolicyDef {
        name: name.clone(),
        public: false,
        is_behavior: true,
        subject: None,
        states,
    });
    Ok(())
}

fn defined(program: &Program, name: &str) -> Option<ControlId> {
    let id = program.control(name);
    id.filter(|&id| program.controls[id].body.is_some())
}

struct BehaviorReader<'p> {
    program: &'p Program,
    source: &'p syntax::BehaviorDecl,
    control: ControlId,
}

impl BehaviorReader<'_> {
    fn state(&self, source: &syntax::BehaviorState) -> Resolved<PolicyState> {
        let mut lines: Vec<PolicyLine> = Vec::new();
        let mut exits: Vec<&str> = Vec::new();
        let contract = &self.program.controls[self.control].contract;
        for line in &source.lines {
            let at = line.line;
            let (event, rule, name) = match &line.rule {
                syntax::BehaviorRule::Operation(name, steps) => {
                    let (event, ways, faults) = self.operation(name, at)?;
                    (
                        event,
                        self.steps(name, &ways, faults, steps, at)?,
                        name.clone(),
                    )
                }
                syntax::BehaviorRule::Next(member, steps) => {
                    let id = self.member(member, at)?;
                    let own = self.program.controls[id].contract.iter();
                    let mut ways: Vec<&str> = own.map(|a| a.name.as_str()).collect();
                    ways.push("empty");
                    let name = format!("next {member}");
                    let rule = self.steps(&name, &ways, false, steps, at)?;
                    (PolicyEvent::Next(id), rule, name)
                }
                syntax::BehaviorRule::Spawn(member, target) => {
                    let event = PolicyEvent::Spawn(self.member(member, at)?);
                    (event, self.leads(target, at)?, format!("spawn {member}"))
                }
                syntax::BehaviorRule::Cancel(member, target) => {
                    let event = PolicyEvent::Cancel(self.member(member, at)?);
                    (event, self.leads(target, at)?, format!("cancel {member}"))
                }
                syntax::BehaviorRule::Exit(alternative) => {
                    if contract.iter().all(|own| own.name != *alternative) {
                        return fail(
                            at,
                            "W22",
                            format!(
                                "`{alternative}` is no alternative of `{}`",
                                self.source.control
                            ),
                        );
                    }
                    if exits.contains(&alternative.as_str()) {
                        return self.twice(source, &format!("■ {alternative}"), at);
                    }
                    exits.push(alternative);
                    continue;
                }
            };
            if lines.iter().any(|other| other.event == event) {
                return self.twice(source, &name, at);
            }
            lines.push(PolicyLine {
                event,
                rule,
                effect: None,
            });
        }
        // An exit that it does not list is forbidden, as `■ a → ⊥` says.
        let others = contract.iter().map(|own| &own.name);
        let others = others.filter(|name| !exits.contains(&name.as_str()));
        Ok(PolicyState {
            name: source.name.clone(),
            lines,
            no_exit: false,
            no_exit_with: others.cloned().collect(),
        })
    }

    fn twice<T>(&self, state: &syntax::BehaviorState, what: &str, line: u32) -> Resolved<T> {
        fail(
            line,
            "W22",
            format!("the state `{}` has two lines for `{what}`", state.name),
        )
    }

    /// An operation of the host, or `emit`, with the ways in which it
    /// completes and whether it can fault.
    fn operation(&self, name: &str, line: u32) -> Resolved<(PolicyEvent, Vec<&str>, bool)> {
        let Some(id) = self.program.control(name) else {
            if name == BuiltinOp::Emit.name() {
                return Ok((PolicyEvent::Emit, vec!["done"], false));
            }
            return fail(
                line,
                "W22",
                format!(
                    "`{name}` is no control of the program: a behavior names operations of the host and `emit`"
                ),
            );
        };
        let control = &self.program.controls[id];
        if control.body.is_some() {
            return fail(
                line,
                "W22",
                format!(
                    "the program defines `{name}`: a behavior names operations of the host and `emit`"
                ),
            );
        }
        let ways = control.contract.iter().map(|a| a.name.as_str());
        Ok((PolicyEvent::Control(id), ways.collect(), control.faults))
    }

    /// The control of the members of a set.
    fn member(&self, name: &str, line: u32) -> Resolved<ControlId> {
        let id = defined(self.program, name);
        match id.filter(|&id| self.program.controls[id].is_async) {
            Some(id) => Ok(id),
            None => fail(
                line,
                "W22",
                format!(
                    "`{name}` is no `async` control that the program defines, and no task set has members of it"
                ),
            ),
        }
    }

    /// Where a line leads: each way to complete that it lists, once. The
    /// others are forbidden.
    fn steps(
        &self,
        name: &str,
        ways: &[&str],
        faults: bool,
        steps: &[syntax::BehaviorStep],
        line: u32,
    ) -> Resolved<PolicyRule> {
        let mut alternatives = vec![PolicyTarget::Forbidden; ways.len()];
        let mut fault = faults.then_some(PolicyTarget::Forbidden);
        for step in steps {
            let written = &step.alternative;
            // `fault` is a word, and no alternative has it as its name.
            let slot = if written == "fault" {
                fault.as_mut()
            } else {
                let at = ways.iter().position(|way| way == written);
                at.map(|at| &mut alternatives[at])
            };
            let Some(slot) = slot else {
                return fail(
                    line,
                    "W22",
                    format!("`{name}` does not complete with `{written}`"),
                );
            };
            let target = PolicyTarget::State(self.target(&step.target, line)?);
            if std::mem::replace(slot, target) != PolicyTarget::Forbidden {
                return fail(
                    line,
                    "W22",
                    format!("the line for `{name}` has `{written}` twice"),
                );
            }
        }
        Ok(PolicyRule::Steps {
            alternatives,
            fault,
        })
    }

    /// The rule of a line that has one way to go.
    fn leads(&self, target: &str, line: u32) -> Resolved<PolicyRule> {
        Ok(PolicyRule::Steps {
            alternatives: vec![PolicyTarget::State(self.target(target, line)?)],
            fault: None,
        })
    }

    fn target(&self, name: &str, line: u32) -> Resolved<StateId> {
        let mut states = self.source.states.iter();
        match states.position(|state| state.name == name) {
            Some(state) => Ok(state),
            None => fail(
                line,
                "W22",
                format!(
                    "`{name}` is no state of the behavior of `{}`",
                    self.source.control
                ),
            ),
        }
    }
}
