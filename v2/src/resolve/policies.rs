//! The policies of a program ([W19], [W20], [W21] of the core): what each
//! line speaks of, where it leads, and of what each policy is required.

use super::{Error, fail};
use crate::syntax;
use crate::typed::{
    BuiltinOp, Control, ControlId, PolicyDef, PolicyEvent, PolicyId, PolicyLine, PolicyRule,
    PolicyState, PolicyTarget, Program, ResourceId, Type,
};
use std::cell::Cell;

type Resolved<T> = Result<T, Error>;

/// Reads the policies, the requirements and what each resource keeps into
/// `program`, whose controls are resolved.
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
            PolicyEvent::Emit => (vec!["done"], false),
            PolicyEvent::Control(id) | PolicyEvent::Given(id, _) => {
                let control = &self.program.controls[id];
                let names = control.contract.iter().map(|a| a.name.as_str());
                (names.collect(), control.faults)
            }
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
    match program.policies.iter().position(|p| p.name == name) {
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
    let defined: Option<ControlId> = program
        .control(name)
        .filter(|&id| program.controls[id].body.is_some());
    let Some(control) = defined else {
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
