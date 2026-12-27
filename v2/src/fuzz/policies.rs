//! Policies on generated programs (sections 6.13 and 7.9 of the core).
//!
//! A program of [`super::program_in`] gets a policy that is drawn over what
//! runs under one of its controls. Where a run breaks the policy, the oracle
//! says at which line, and the policy is weakened there, until none of the
//! runs breaks it. So the last policy is as strict as these runs allow, and
//! then it is made stricter at one place at a time. The checker is asked about
//! the first policy, the last one and the stricter ones:
//!
//! - it refuses each policy that a run breaks, and it does so by [PL6];
//! - no run breaks one that it accepts, among more runs than before;
//! - its certificate is valid in memory and as text;
//! - a run that keeps the policy is the run of the program without it, and
//!   compiled code is the same.
//!
//! A policy that is refused and that no run breaks is counted: it may be one
//! that holds ("What is lost", section 7.9), or one that other runs break.
//!
//! A program with a type of resource gets a second policy, which this type
//! keeps ([PL7]), over the operations that are given one. It is tried in the
//! same way, in runs that begin at the entries that [PL7] names.

use super::links;
use super::{
    Checked, Finding, FindingLanguage, Options, Policies, Report, checker_that, configs, host_of,
};
use crate::check::CheckedProgram;
use crate::flow::{Act, Ends};
use crate::generate::entry_runs;
use crate::host::{Arithmetic, Completion, Host};
use crate::oracle::{self, Config, End, Stuck, Value};
use crate::rng::{Rng, mix};
use crate::syntax::{
    self, Declaration, PolicyDecl, PolicyEvent, PolicyLine, PolicyRule, PolicyState, PolicyStep,
    PolicySubject, RequireDecl,
};
use crate::typed::{
    BorrowMode, BuiltinOp, Command, Control, ControlBody, ControlId, Operation, Program,
    ResourceId, Type,
};
use crate::ways::Ways;
use crate::{certificate, closing, codegen, resolve, text};
use std::collections::BTreeSet;

/// The name of every policy here.
const NAME: &str = "drawn";
/// The name of the subject in each policy of a resource.
const SUBJECT: &str = "subject";
/// How many places of the last policy are made stricter.
const STRICTER: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The programs with a control that a policy was required of, and those
    /// without one: a control with an operation under it that a policy can
    /// name. And the programs in which a task is spawned under that control.
    pub programs: u64,
    pub without: u64,
    pub spawning: u64,
    /// The policies that the checker was asked about.
    pub policies: u64,
    /// Those that a run breaks. The checker refused each.
    pub broken: u64,
    /// Those that it accepted, and of them those that forbid something.
    pub accepted: u64,
    pub accepted_forbidding: u64,
    /// Those that it refused and that no run of the first ones breaks, and of
    /// them those that one of the further runs breaks.
    pub refused: u64,
    pub refused_broken: u64,
    /// The same for the last policies alone: the strictest ones, as far as it
    /// goes, that every one of the first runs keeps.
    pub last_accepted: u64,
    pub last_refused: u64,
    pub last_refused_broken: u64,
    /// The policies with which others can have turns while a body waits
    /// ([PL5]): those accepted whose table has a turn of a spawned thread, and
    /// the turns that the tables have. And of all policies of a control under
    /// which a task runs, how many are accepted, and refused though no first
    /// run breaks them.
    pub accepted_among_others: u64,
    pub turns: u64,
    pub accepted_with_tasks: u64,
    pub refused_with_tasks: u64,
    /// The search gave no verdict.
    pub limited: u64,
    /// The runs of the oracle under a policy, and those in which an operation
    /// of the host faulted.
    pub runs: u64,
    pub host_faults: u64,
    /// What the tables of the accepted policies have: beginnings after the
    /// first, silent bodies, loops, and boundaries whose work can fault.
    pub entered: u64,
    pub silent: u64,
    pub loops: u64,
    pub boundaries: u64,
    /// Of the policies of resources: those refused by [PL7] itself, since a
    /// control whose end is a step stores what it was given. And what the
    /// tables of the accepted ones have: states of stores, states in which a
    /// stop finds a resource, those that a named boundary keeps, and exits
    /// with a resource behind a borrow and in a payload.
    pub refused_stored: u64,
    pub stores: u64,
    pub stops: u64,
    pub kept: u64,
    pub behind: u64,
    pub payloads: u64,
}

/// An operation that a policy can name, and the ways in which it completes:
/// its alternatives, and `fault` where it faults.
#[derive(Clone, Debug)]
struct Event {
    name: String,
    ways: Vec<String>,
    uses: Vec<String>,
    /// How it is given the subject, where the policy has one.
    subject: Option<Given>,
}

#[derive(Clone, Debug)]
struct Given {
    /// The parameter, where the line names it.
    parameter: Option<String>,
    /// Through a shared borrow it changes no state ([W21]).
    shared: bool,
}

/// Whose policy it is.
#[derive(Clone, Debug)]
enum Of {
    Control(String),
    Resource(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Rule {
    Forbidden,
    /// Where each way leads; `None` is `⊥`.
    Steps(Vec<Option<usize>>),
}

#[derive(Clone, Debug)]
struct State {
    /// The line for each event, where there is one.
    rules: Vec<Option<Rule>>,
    /// `uses ε → ⊥`.
    effects: BTreeSet<String>,
    no_exit: bool,
    no_exit_with: BTreeSet<String>,
}

/// A policy that was drawn.
#[derive(Clone, Debug)]
struct Drawn {
    of: Of,
    /// Whether the program is one of `links.rs`.
    of_links: bool,
    events: Vec<Event>,
    states: Vec<State>,
    /// Whether a task runs under the control, and whether one is spawned.
    tasks: bool,
    spawns: bool,
}

/// What runs under a control.
#[derive(Default)]
struct Under {
    controls: BTreeSet<ControlId>,
    boundaries: BTreeSet<usize>,
    emits: bool,
    tasks: bool,
    /// Whether a task is spawned there.
    spawns: bool,
}

impl Under {
    fn of(program: &Program, control: ControlId) -> Self {
        let mut under = Self::default();
        under.enter(program, control);
        under
    }

    fn enter(&mut self, program: &Program, control: ControlId) {
        if let Some(body) = &program.controls[control].body {
            self.read(program, body);
        }
    }

    fn control(&mut self, program: &Program, id: ControlId) {
        if self.controls.insert(id) {
            self.enter(program, id);
        }
    }

    fn operation(&mut self, program: &Program, operation: &Operation) {
        match operation {
            Operation::Control(id) => self.control(program, *id),
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => self.emits = true,
            Operation::Builtin { .. } | Operation::Outcome(_) | Operation::Variant { .. } => {}
            Operation::AwaitControl(id)
            | Operation::RunControl(id)
            | Operation::AwaitNext(_, id) => {
                self.tasks = true;
                self.control(program, *id);
            }
            _ => self.tasks = true,
        }
    }

    fn read(&mut self, program: &Program, body: &ControlBody) {
        for statement in body.bodies.iter().flat_map(|block| &block.statements) {
            match &statement.command {
                Command::Decide {
                    op_kind: operation, ..
                }
                | Command::Capture { operation, .. } => self.operation(program, operation),
                Command::First { operands, .. } => {
                    self.tasks = true;
                    for operand in operands {
                        self.operation(program, &operand.op_kind);
                    }
                }
                Command::Spawn { control, .. } => {
                    self.tasks = true;
                    self.spawns = true;
                    self.control(program, *control);
                }
                Command::Cancel { .. } => self.tasks = true,
                Command::Supervise { boundary, .. } => {
                    let declared = &program.boundaries[*boundary];
                    self.tasks |= declared.is_async;
                    if self.boundaries.insert(*boundary) {
                        self.read(program, &declared.body);
                        self.read(program, &declared.contingency);
                    }
                }
                _ => {}
            }
        }
    }
}

/// A run of the oracle: an entry with its arguments, at one width of `usize`,
/// with one host.
#[derive(Clone)]
pub(super) struct Trial {
    config: Config,
    entry: String,
    arguments: Vec<Value>,
    host: u64,
    /// Whether it is the host of `links.rs`.
    of_links: bool,
}

impl Trial {
    pub(super) fn run(&self, program: &Program, slice: u8) -> oracle::Run {
        let with = |host: &mut dyn Host| {
            let arguments = self.arguments.clone();
            oracle::run(program, &self.entry, arguments, host, &self.config)
        };
        match self.of_links {
            true => with(&mut Ways::new(links::Drawn(Rng::new(self.host)))),
            false => with(&mut Arithmetic(host_of(program, self.host, slice))),
        }
    }

    pub(super) fn show(&self) -> String {
        format!("`{}({})`", self.entry, super::show(&self.arguments))
    }
}

impl Drawn {
    /// Draws a control of `program` and a policy of it. Nothing where no
    /// control has an operation to name.
    fn draw(rng: &mut Rng, program: &Program) -> Option<(Self, BTreeSet<ControlId>)> {
        let (closed, templates) = closing::closed_with_templates(program);
        let mut candidates = Vec::new();
        for (id, control) in program.controls.iter().enumerate() {
            if control.body.is_none() || control.takes_callable() {
                continue;
            }
            let under = Under::of(&closed, id);
            if under.emits || !under.controls.is_empty() {
                candidates.push((id, under));
            }
        }
        if candidates.is_empty() {
            return None;
        }
        // Few controls have members, and what others do in their turns is seen
        // under them alone: three times in four one of them is taken where
        // there is one.
        let spawns = |(_, under): &(ControlId, Under)| under.spawns;
        if candidates.iter().any(spawns) && rng.chance(3, 4) {
            candidates.retain(spawns);
        }
        let (control, under) = candidates.swap_remove(rng.index(candidates.len()));
        // An instance of a control with callable parameters goes by the name
        // of that control.
        let named: BTreeSet<ControlId> = under.controls.iter().map(|id| templates[*id]).collect();
        let mut events: Vec<Event> = named
            .iter()
            .map(|id| &program.controls[*id])
            .map(|control| {
                let ways = control.contract.iter().map(|with| with.name.clone());
                Event {
                    name: control.name.clone(),
                    ways: ways
                        .chain(control.faults.then(|| "fault".to_string()))
                        .collect(),
                    uses: match control.body {
                        Some(_) => Vec::new(),
                        None => control.uses.clone(),
                    },
                    subject: None,
                }
            })
            .collect();
        if under.emits {
            events.push(Event {
                name: BuiltinOp::Emit.name().to_string(),
                ways: vec!["done".to_string()],
                uses: vec![BuiltinOp::EMIT_EFFECT.to_string()],
                subject: None,
            });
        }
        while events.len() > 5 || events.len() > 1 && rng.chance(1, 4) {
            events.remove(rng.index(events.len()));
        }
        let mut drawn = Self {
            of: Of::Control(program.controls[control].name.clone()),
            of_links: false,
            events,
            states: Vec::new(),
            tasks: under.tasks,
            spawns: under.spawns,
        };
        let count = 2 + rng.index(3);
        let exits = &program.controls[control].contract;
        for _ in 0..count {
            let rules = drawn.events.iter().map(|event| {
                if rng.chance(1, 5) {
                    return None;
                }
                if rng.chance(1, 3) {
                    return Some(Rule::Forbidden);
                }
                let ways = event.ways.iter();
                let steps = ways.map(|_| (!rng.chance(1, 5)).then(|| rng.index(count)));
                Some(Rule::Steps(steps.collect()))
            });
            let rules = rules.collect();
            let effects = drawn.events.iter().flat_map(|event| &event.uses);
            let effects = effects.filter(|_| rng.chance(1, 8)).cloned().collect();
            let no_exit = rng.chance(1, 10);
            let exits = exits.iter().map(|with| with.name.clone());
            drawn.states.push(State {
                rules,
                effects,
                no_exit,
                no_exit_with: exits.filter(|_| rng.chance(1, 8)).collect(),
            });
        }
        let mut entries = BTreeSet::from([control]);
        for (id, other) in program.controls.iter().enumerate() {
            if other.body.is_some()
                && !other.takes_callable()
                && Under::of(&closed, id).controls.contains(&control)
            {
                entries.insert(id);
            }
        }
        Some((drawn, entries))
    }

    /// Draws a type of resource of `program` and a policy that it keeps, with
    /// the controls at which a run can begin. Nothing where no operation is
    /// given a resource.
    fn draw_kept(rng: &mut Rng, program: &Program) -> Option<(Self, BTreeSet<ControlId>)> {
        let (closed, templates) = closing::closed_with_templates(program);
        let under: Vec<Under> = (0..closed.controls.len())
            .map(|id| Under::of(&closed, id))
            .collect();
        let mut begins = Vec::new();
        for (id, control) in program.controls.iter().enumerate() {
            let mut above = under.iter().enumerate();
            let is_entry = control.body.is_some()
                && !control.takes_callable()
                && above.all(|(above, runs)| {
                    !runs.controls.contains(&id) || under[id].controls.contains(&above)
                });
            if is_entry {
                begins.push(id);
            }
        }
        // A line for an operation that nothing runs says nothing.
        let runs = |id: &ControlId| under[*id].controls.iter().map(|id| templates[*id]);
        let run: BTreeSet<ControlId> = begins.iter().flat_map(runs).collect();
        let mut candidates = Vec::new();
        for (id, resource) in program.resources.iter().enumerate() {
            let controls = program.controls.iter().enumerate();
            let controls = controls.filter(|(of, _)| run.contains(of));
            let events = controls.filter_map(|(of, control)| Some((of, given(rng, control, id)?)));
            let events: Vec<(ControlId, Event)> = events.collect();
            if !events.is_empty() {
                candidates.push((resource.name.clone(), events));
            }
        }
        if candidates.is_empty() {
            return None;
        }
        // What only closes a resource leads it nowhere: three times in four a
        // type is taken that something else is given, where there is one.
        let leads = |(_, events): &(String, Vec<(ControlId, Event)>)| events.len() > 1;
        if candidates.iter().any(leads) && rng.chance(3, 4) {
            candidates.retain(leads);
        }
        let (resource, mut events) = candidates.swap_remove(rng.index(candidates.len()));
        while events.len() > 5 || events.len() > 2 && rng.chance(1, 5) {
            // The host's operations are many, and one that the program defines
            // has a body with steps of its own.
            let of_host = |(id, _): &(ControlId, Event)| program.controls[*id].body.is_none();
            let of_host = (0..events.len()).filter(|at| of_host(&events[*at]));
            let of_host: Vec<usize> = of_host.collect();
            let at = match !of_host.is_empty() && rng.chance(2, 3) {
                true => *rng.pick(&of_host),
                false => rng.index(events.len()),
            };
            events.remove(at);
        }

        let named: BTreeSet<ControlId> = events.iter().map(|(id, _)| *id).collect();
        let mut entries = BTreeSet::new();
        let (mut tasks, mut spawns) = (false, false);
        for id in begins {
            if runs(&id).any(|id| named.contains(&id)) {
                entries.insert(id);
                tasks |= under[id].tasks;
                spawns |= under[id].spawns;
            }
        }
        if entries.is_empty() {
            return None;
        }

        let events: Vec<Event> = events.into_iter().map(|(_, event)| event).collect();
        let count = 2 + rng.index(3);
        let mut states = Vec::new();
        for state in 0..count {
            let rules = events.iter().map(|event| {
                if rng.chance(1, 6) {
                    return None;
                }
                if rng.chance(1, 6) {
                    return Some(Rule::Forbidden);
                }
                let steps = event.ways.iter();
                let steps =
                    steps.map(|_| (!rng.chance(1, 6)).then(|| event.leads(rng, state, count)));
                Some(Rule::Steps(steps.collect()))
            });
            let rules = rules.collect();
            let effects = events.iter().flat_map(|event| &event.uses);
            let effects = effects.filter(|_| rng.chance(1, 12)).cloned().collect();
            states.push(State {
                rules,
                effects,
                no_exit: false,
                no_exit_with: BTreeSet::new(),
            });
        }
        let drawn = Self {
            of: Of::Resource(resource),
            of_links: false,
            events,
            states,
            tasks,
            spawns,
        };
        Some((drawn, entries))
    }

    /// `tree` with the policy, required of its control or kept by its type of
    /// resource.
    fn declared(&self, tree: &syntax::Program) -> syntax::Program {
        let line = 0;
        let event = |event: &Event| PolicyEvent {
            operation: event.name.clone(),
            subject: event.subject.as_ref().map(|given| PolicySubject {
                parameter: given.parameter.clone(),
                name: SUBJECT.to_string(),
            }),
        };
        let state = |state: usize| format!("q{state}");
        let states = self.states.iter().enumerate().map(|(position, of)| {
            let mut rules = Vec::new();
            for (named, rule) in self.events.iter().zip(&of.rules) {
                match rule {
                    None => {}
                    Some(Rule::Forbidden) => rules.push(PolicyRule::Forbidden(event(named))),
                    Some(Rule::Steps(steps)) => {
                        let steps = named.ways.iter().zip(steps).map(|(way, to)| PolicyStep {
                            alternative: way.clone(),
                            target: to.map(state),
                        });
                        rules.push(PolicyRule::Steps(event(named), steps.collect()));
                    }
                }
            }
            rules.extend(of.effects.iter().cloned().map(PolicyRule::Effect));
            rules.extend(of.no_exit.then_some(PolicyRule::Exit(None)));
            let with = of.no_exit_with.iter().cloned();
            rules.extend(with.map(|with| PolicyRule::Exit(Some(with))));
            let lines = rules.into_iter().map(|rule| PolicyLine { rule, line });
            PolicyState {
                name: state(position),
                lines: lines.collect(),
                line,
            }
        });
        let mut out = tree.clone();
        out.declarations.push(Declaration::Policy(PolicyDecl {
            name: NAME.to_string(),
            public: false,
            subject: match &self.of {
                Of::Control(_) => None,
                Of::Resource(resource) => Some((SUBJECT.to_string(), resource.clone())),
            },
            states: states.collect(),
            line,
        }));
        let policies = vec![NAME.to_string()];
        match &self.of {
            Of::Control(control) => {
                out.declarations.push(Declaration::Require(RequireDecl {
                    control: control.clone(),
                    policies,
                    line,
                }));
            }
            Of::Resource(resource) => {
                for declaration in &mut out.declarations {
                    if let Declaration::Resource(of) = declaration
                        && of.name == *resource
                    {
                        of.keeps.clone_from(&policies);
                    }
                }
            }
        }
        out
    }

    /// Where what is found of this policy is counted.
    fn counts<'r>(&self, report: &'r mut Report) -> &'r mut Counts {
        match self.of {
            Of::Control(_) => &mut report.policies,
            Of::Resource(_) if self.of_links => &mut report.link_policies,
            Of::Resource(_) => &mut report.kept_policies,
        }
    }

    fn forbids(&self) -> bool {
        self.states.iter().any(|state| {
            let mut rules = state.rules.iter().flatten();
            state.no_exit
                || !state.no_exit_with.is_empty()
                || !state.effects.is_empty()
                || rules.any(|rule| match rule {
                    Rule::Forbidden => true,
                    Rule::Steps(steps) => steps.contains(&None),
                })
        })
    }

    /// Takes away what the run broke, which the oracle names: the state, and
    /// the operation or the exit.
    fn weaken(&mut self, stuck: &Stuck, rng: &mut Rng) -> Result<(), String> {
        let names: Vec<&str> = stuck.detail.split('`').skip(1).step_by(2).collect();
        let unknown = || format!("the refusal names nothing of the policy: {}", stuck.detail);
        let count = self.states.len();
        let state = |name: Option<&&str>| {
            let number = name.and_then(|name| name.strip_prefix('q')?.parse().ok());
            number.filter(|state: &usize| *state < count)
        };
        if stuck.clause == "E-Settle" {
            let at = state(names.get(2)).ok_or_else(unknown)?;
            let at = &mut self.states[at];
            if !at.no_exit_with.remove(names[1]) {
                at.no_exit = false;
            }
            return Ok(());
        }
        let begins = stuck.clause == "E-Begin";
        let at = state(names.get(if begins { 1 } else { 2 })).ok_or_else(unknown)?;
        // An instance `f{…}` of a control with callable parameters goes by the
        // name of that control.
        let of = names[0].split('{').next();
        let mut names_of = self.events.iter();
        let event = names_of.position(|event| Some(event.name.as_str()) == of);
        let has_line = event.is_some_and(|event| self.states[at].rules[event].is_some());
        let effect = names.last().and_then(|line| line.strip_prefix("uses "));
        let effect = effect.and_then(|line| line.strip_suffix(" → ⊥"));
        let Some(event) = event.filter(|_| !(has_line && effect.is_some())) else {
            // It was not drawn, or its line speaks of another parameter, and a
            // line for its effect stands for it.
            let was_there = effect.is_some_and(|effect| self.states[at].effects.remove(effect));
            return was_there.then_some(()).ok_or_else(unknown);
        };
        let of = &self.events[event];
        match &mut self.states[at].rules[event] {
            Some(Rule::Steps(steps)) => {
                let mut ways = of.ways.iter();
                let way = ways.position(|way| *way == names[1]).ok_or_else(unknown)?;
                steps[way] = Some(of.leads(rng, at, count));
            }
            rule => {
                let steps = of.ways.iter().map(|_| Some(of.leads(rng, at, count)));
                *rule = Some(Rule::Steps(steps.collect()));
            }
        }
        Ok(())
    }

    /// The policy with one thing more that it forbids.
    fn stricter(&self, rng: &mut Rng) -> Self {
        let mut out = self.clone();
        let state = rng.index(out.states.len());
        let state = &mut out.states[state];
        // The policy of a resource says nothing of an exit ([W21]).
        let exits = usize::from(matches!(self.of, Of::Control(_)));
        let event = rng.index(state.rules.len() + exits);
        match state.rules.get_mut(event) {
            None => state.no_exit = true,
            Some(Some(Rule::Steps(steps))) if rng.chance(3, 4) => {
                let way = rng.index(steps.len());
                steps[way] = None;
            }
            Some(rule) => *rule = Some(Rule::Forbidden),
        }
        out
    }
}

impl Event {
    /// Where a way of this operation leads from `state`.
    fn leads(&self, rng: &mut Rng, state: usize, count: usize) -> usize {
        match &self.subject {
            Some(given) if given.shared => state,
            _ => rng.index(count),
        }
    }
}

/// The lines that a policy of `resource` can have for a control: one of its
/// parameters is the subject.
fn given(rng: &mut Rng, control: &Control, resource: ResourceId) -> Option<Event> {
    let is_one = |ty: &Type| matches!(ty, Type::Resource(id, _) if *id == resource);
    let parameters = control.parameters.iter();
    let subjects: Vec<_> = parameters
        .filter(|one| is_one(one.ty.deref_type()))
        .collect();
    if subjects.is_empty() {
        return None;
    }
    let subject = subjects[rng.index(subjects.len())];
    let is_named = subjects.len() > 1 || rng.chance(1, 4);
    let ways = control.contract.iter().map(|with| with.name.clone());
    Some(Event {
        name: control.name.clone(),
        ways: ways
            .chain(control.faults.then(|| "fault".to_string()))
            .collect(),
        uses: match control.body {
            Some(_) => Vec::new(),
            None => control.uses.clone(),
        },
        subject: Some(Given {
            parameter: is_named.then(|| subject.name.clone()),
            shared: matches!(subject.ty, Type::Ref(BorrowMode::Shared, _)),
        }),
    })
}

/// What the checker found of a policy that it accepts.
#[derive(Clone, Copy, Default)]
struct Found {
    /// Whether a body waits beside a thread whose turns are steps.
    others: bool,
    turns: u64,
    entered: u64,
    silent: u64,
    loops: u64,
    boundaries: u64,
    stores: u64,
    stops: u64,
    kept: u64,
    behind: u64,
    payloads: u64,
}

/// Validates the certificates again, in memory and as text.
fn certified(checked: &CheckedProgram) -> Result<Found, String> {
    checked.revalidate()?;
    let count = certificate::validate(&checked.certificate_text()?)?;
    if count != checked.count() {
        return Err(format!(
            "the text has {count} certificates and the check {}",
            checked.count()
        ));
    }
    let mut found = Found::default();
    for proof in &checked.policies.proofs {
        let turns = &proof.table.turns;
        found.others |= !turns.spawned.is_empty();
        found.turns += (turns.spawned.len() + turns.roots.len()) as u64;
        let begins = &proof.table.beginnings;
        found.entered += begins.len() as u64 - 1;
        found.silent += proof.table.silent.len() as u64;
        let loops = begins.iter().map(|one| one.heads.len() as u64);
        found.loops += loops.sum::<u64>();
        for begin in begins {
            let steps = checked.policies.skeletons[&begin.body].blocks.iter();
            let lexical = |step: &crate::skeleton::Step| {
                matches!(step.act, crate::skeleton::Act::Boundary { .. })
            };
            let boundaries = steps.flatten().filter(|step| lexical(step)).count();
            found.boundaries += boundaries as u64;
        }
    }
    for followed in &checked.policies.followed {
        for table in followed.proofs.iter().map(|proof| &proof.table) {
            found.stores += table.stores.len() as u64;
            found.entered += table.beginnings.len() as u64;
            for begin in &table.beginnings {
                let steps = followed.flows[&begin.body].blocks.iter().flatten();
                let boundaries = steps.filter(|step| matches!(step.act, Act::Boundary { .. }));
                found.boundaries += boundaries.count() as u64;
                found.loops += begin.heads.len() as u64;
                found.stops += begin.summary.stops.len() as u64;
                found.kept += begin.summary.kept.len() as u64;
                let exits = begin.summary.exits.iter();
                let behind = exits.filter(|(_, ends, _)| *ends == Ends::Behind).count();
                found.behind += behind as u64;
                found.payloads += (begin.summary.exits.len() - behind) as u64;
            }
        }
    }
    Ok(found)
}

/// A program with what is asked of its policies.
struct Subject<'a> {
    seed: u64,
    options: &'a Options,
    tree: syntax::Program,
    plain: Program,
    /// The runs that a policy is weakened by, and those that one is tried on
    /// after them.
    first: Vec<Trial>,
    further: Vec<Trial>,
}

impl Subject<'_> {
    /// The program with `drawn`, as its text reads.
    fn with(&self, drawn: &Drawn) -> Result<(String, Program), (&'static str, String)> {
        let printed = drawn.declared(&self.tree).print();
        let read = text::parse(&printed).map_err(|error| ("reader", error.to_string()))?;
        if read.print() != printed {
            let detail = "the program reads back to another text";
            return Err(("reader", detail.to_string()));
        }
        let program = resolve::resolve(&read).map_err(|error| ("resolve", error.to_string()))?;
        Ok((printed, program))
    }

    /// The first of `trials` that breaks the policy, and how. A run that
    /// keeps it does what it does without it.
    fn broken(
        &self,
        program: &Program,
        trials: &[Trial],
        counts: &mut Counts,
    ) -> Result<Option<(String, Stuck)>, (&'static str, String)> {
        for trial in trials {
            counts.runs += 1;
            let run = trial.run(program, self.options.slice);
            let mut trace = run.trace.iter();
            let faults = |event: &oracle::Event| matches!(event.completion, Completion::Fault(_));
            counts.host_faults += u64::from(trace.any(faults));
            if let End::Stuck(stuck) = &run.end
                && stuck.state == 11
            {
                return Ok(Some((trial.show(), stuck.clone())));
            }
            if let End::HostViolation(_) | End::NotAnExecution(_) = &run.end {
                let detail = format!("{}: `{}`", trial.show(), run.end);
                return Err(("host", detail));
            }
            let plain = trial.run(&self.plain, self.options.slice);
            if (run.end.to_string(), &run.trace) != (plain.end.to_string(), &plain.trace) {
                let detail = format!(
                    "{}: `{}` under the policy, and `{}` without it",
                    trial.show(),
                    run.end,
                    plain.end
                );
                return Err(("policy-run", detail));
            }
        }
        Ok(None)
    }

    /// Asks the checker about a policy, and holds what it says to the runs.
    fn judge(
        &self,
        drawn: &Drawn,
        is_last: bool,
        report: &mut Report,
    ) -> Result<(), (&'static str, String, String)> {
        let nothing = |(kind, detail)| (kind, detail, drawn.declared(&self.tree).print());
        let (source, program) = self.with(drawn).map_err(nothing)?;
        let of = |(kind, detail)| (kind, detail, source.clone());
        let counts = drawn.counts(report);
        counts.policies += 1;
        let first = self.broken(&program, &self.first, counts).map_err(of)?;
        let seconds = self.options.seconds;
        let (answer, found, refusal, work) = checker_that(&source, seconds, crate::load, certified);
        report.search = report.search.plus(&work);
        let counts = drawn.counts(report);
        let is_refused = match answer {
            Checked::Accepted => false,
            Checked::Rejected(message) => match refusal.map(|refusal| refusal.clause) {
                Some("PL6") => true,
                Some("PL7") if message.contains("into a store") => {
                    counts.refused_stored += 1;
                    true
                }
                _ => return Err(of(("rejected", message))),
            },
            Checked::Limited(_) => {
                counts.limited += 1;
                return Ok(());
            }
            Checked::Defect(message) => return Err(of(("checker-error", message))),
            Checked::Panicked(message) => return Err(of(("panic", message))),
            Checked::TimedOut => {
                let detail = format!("the checker took more than {seconds} seconds");
                return Err(of(("timeout", detail)));
            }
        };
        let unsound = |(run, stuck): (String, Stuck)| {
            let detail = format!("{run}: {} [{}]", stuck.detail, stuck.clause);
            of(("unsound", detail))
        };
        if let Some(broken) = first {
            if !is_refused {
                return Err(unsound(broken));
            }
            counts.broken += 1;
            return Ok(());
        }
        let further = self.broken(&program, &self.further, counts).map_err(of)?;
        if is_refused {
            let is_broken = u64::from(further.is_some());
            counts.refused += 1;
            counts.refused_broken += is_broken;
            counts.refused_with_tasks += u64::from(drawn.tasks);
            if is_last {
                counts.last_refused += 1;
                counts.last_refused_broken += is_broken;
            }
            return Ok(());
        }
        if let Some(broken) = further {
            return Err(unsound(broken));
        }
        counts.accepted += 1;
        counts.accepted_forbidding += u64::from(drawn.forbids());
        counts.accepted_with_tasks += u64::from(drawn.tasks);
        counts.last_accepted += u64::from(is_last);
        let found = found.expect("what the check found");
        counts.accepted_among_others += u64::from(found.others);
        counts.turns += found.turns;
        counts.entered += found.entered;
        counts.silent += found.silent;
        counts.loops += found.loops;
        counts.boundaries += found.boundaries;
        counts.stores += found.stores;
        counts.stops += found.stops;
        counts.kept += found.kept;
        counts.behind += found.behind;
        counts.payloads += found.payloads;
        let emitted = |program: &Program| codegen::emit_llvm(program, 64);
        if emitted(&program) != emitted(&self.plain) {
            let detail = "the policy changes the compiled code";
            return Err(of(("policy-code", detail.to_string())));
        }
        Ok(())
    }

    fn try_all(
        &self,
        mut drawn: Drawn,
        rng: &mut Rng,
        report: &mut Report,
    ) -> Result<(), (&'static str, String, String)> {
        self.judge(&drawn, false, report)?;
        let mut weakened = 0;
        loop {
            let nothing = |(kind, detail)| (kind, detail, drawn.declared(&self.tree).print());
            let (source, program) = self.with(&drawn).map_err(nothing)?;
            let of = |(kind, detail)| (kind, detail, source.clone());
            let broken = self.broken(&program, &self.first, drawn.counts(report));
            let Some((_, stuck)) = broken.map_err(of)? else {
                break;
            };
            weakened += 1;
            let weaker = drawn.weaken(&stuck, rng);
            weaker.map_err(|detail| ("policy-run", detail, source))?;
        }
        if weakened > 0 {
            self.judge(&drawn, true, report)?;
        }
        for _ in 0..STRICTER {
            self.judge(&drawn.stricter(rng), false, report)?;
        }
        Ok(())
    }
}

/// The entries of the controls in `of`, each with some hosts.
pub(super) fn trials(
    rng: &mut Rng,
    program: &Program,
    of: &BTreeSet<ControlId>,
    options: &Options,
    hosts: u64,
    of_links: bool,
) -> Vec<Trial> {
    let names: BTreeSet<&str> = of
        .iter()
        .map(|id| program.controls[*id].name.as_str())
        .collect();
    let mut out = Vec::new();
    for (_, config) in configs(options.fuel) {
        for (entry, arguments) in entry_runs(rng, program, &config, options.entries) {
            if names.contains(entry.as_str()) {
                out.extend((0..hosts).map(|_| Trial {
                    config: config.clone(),
                    entry: entry.clone(),
                    arguments: arguments.clone(),
                    host: rng.word(),
                    of_links,
                }));
            }
        }
    }
    out
}

/// Tries policies of the program of `seed`: one that is required of a control,
/// and one that a type of resource keeps.
pub(super) fn try_seed(seed: u64, options: &Options, report: &mut Report) {
    // Whatever else is drawn for the program, its policies are drawn from
    // sources of their own.
    let source = |of: u64| Rng::new(mix(&[seed, u64::from(options.slice), of]));
    // The first slice has no resources.
    if options.policies != Policies::OfSlice && options.slice >= 2 {
        try_links(seed, options, report);
    }
    if options.policies == Policies::OfLinks {
        return;
    }
    let tree = super::program_in(seed, options.slice);
    let Ok(plain) = resolve::resolve(&tree) else {
        return;
    };
    let mut rng = source(0x706f_6c69_6379);
    match Drawn::draw(&mut rng, &plain) {
        Some(drawn) => try_drawn(seed, options, (&tree, &plain), drawn, &mut rng, report),
        None => report.policies.without += 1,
    }
    let mut rng = source(0x006b_6565_7073);
    match Drawn::draw_kept(&mut rng, &plain) {
        Some(drawn) => try_drawn(seed, options, (&tree, &plain), drawn, &mut rng, report),
        None => report.kept_policies.without += 1,
    }
}

/// Tries a policy that `link` keeps in a program of `links.rs`.
fn try_links(seed: u64, options: &Options, report: &mut Report) {
    let (source, mut rng) = links::of(seed, options.slice);
    let mut found = |kind, detail: String, program: String| {
        report.findings.push(Finding {
            seed,
            kind,
            detail,
            program,
            reference_core: None,
            language: FindingLanguage::Core,
        });
    };
    let tree = match text::parse(&source) {
        Ok(tree) => tree,
        Err(error) => return found("links-reader", error.to_string(), source),
    };
    let plain = match resolve::resolve(&tree) {
        Ok(plain) => plain,
        Err(error) => return found("links-resolve", error.to_string(), source),
    };
    // Without a policy there is nothing to refuse.
    let printed = tree.print();
    match checker_that(&printed, options.seconds, crate::load, |_| Ok(())).0 {
        Checked::Accepted => {}
        Checked::Limited(_) => return report.link_policies.limited += 1,
        Checked::Rejected(why) | Checked::Defect(why) | Checked::Panicked(why) => {
            return found("links-refused", why, printed);
        }
        Checked::TimedOut => return found("timeout", "without a policy".to_string(), printed),
    }
    match Drawn::draw_kept(&mut rng, &plain) {
        Some((drawn, entries)) => {
            let drawn = Drawn {
                of_links: true,
                ..drawn
            };
            let drawn = (drawn, entries);
            try_drawn(seed, options, (&tree, &plain), drawn, &mut rng, report);
        }
        None => report.link_policies.without += 1,
    }
}

fn try_drawn(
    seed: u64,
    options: &Options,
    (tree, plain): (&syntax::Program, &Program),
    (drawn, entries): (Drawn, BTreeSet<ControlId>),
    rng: &mut Rng,
    report: &mut Report,
) {
    let counts = drawn.counts(report);
    counts.programs += 1;
    counts.spawning += u64::from(drawn.spawns);
    let of_links = drawn.of_links;
    let runs = |hosts: u64, rng: &mut Rng| trials(rng, plain, &entries, options, hosts, of_links);
    let subject = Subject {
        seed,
        options,
        first: runs(options.hosts, rng),
        further: runs(4 * options.hosts, rng),
        tree: tree.clone(),
        plain: plain.clone(),
    };
    if let Err((kind, detail, program)) = subject.try_all(drawn, rng, report) {
        // What is found of the program without a policy is a finding of the
        // other campaigns.
        report.findings.push(Finding {
            seed: subject.seed,
            kind,
            detail,
            program,
            reference_core: None,
            language: FindingLanguage::Core,
        });
    }
}

impl Counts {
    /// The same of the policies that types of resources keep.
    pub(super) fn summary_of_kept(&self, programs: &str) -> String {
        format!(
            "{} {programs} with a policy of a resource ({} with a task that is spawned), {} without an operation for one, {} runs under it ({} with a fault of the host)\n\
             {} policies of resources: {} broken by a run and refused, {} accepted ({} of them forbid something, and tasks run beside {}), {} refused that no first run breaks ({} of them broken by a further run, and tasks run beside {}; {} for what a control stores), {} without a verdict\n\
             of those weakened until every first run keeps them, {} accepted and {} refused ({} of them broken by a further run)\n\
             the tables of the accepted ones have {} beginnings, {} loops, {} lexical boundaries, {} states of stores, {} of stops and {} that a boundary keeps, and {} exits with the resource behind a borrow and {} with it in the payload\n",
            self.programs,
            self.spawning,
            self.without,
            self.runs,
            self.host_faults,
            self.policies,
            self.broken,
            self.accepted,
            self.accepted_forbidding,
            self.accepted_with_tasks,
            self.refused,
            self.refused_broken,
            self.refused_with_tasks,
            self.refused_stored,
            self.limited,
            self.last_accepted,
            self.last_refused,
            self.last_refused_broken,
            self.entered,
            self.loops,
            self.boundaries,
            self.stores,
            self.stops,
            self.kept,
            self.behind,
            self.payloads
        )
    }

    pub(super) fn summary(&self) -> String {
        format!(
            "{} programs with a policy ({} of a control that spawns), {} without a control for one, {} runs under a policy ({} with a fault of the host)\n\
             {} policies: {} broken by a run and refused, {} accepted ({} of them forbid something, and a task runs under {}), {} refused that no first run breaks ({} of them broken by a further run, and a task runs under {}), {} without a verdict\n\
             of the policies weakened until every first run keeps them, {} accepted and {} refused ({} of them broken by a further run)\n\
             the accepted ones enter {} bodies, {} silent ones, {} loops and {} lexical boundaries\n\
             in {} of the accepted ones a spawned thread takes steps, and the tables have {} turns\n",
            self.programs,
            self.spawning,
            self.without,
            self.runs,
            self.host_faults,
            self.policies,
            self.broken,
            self.accepted,
            self.accepted_forbidding,
            self.accepted_with_tasks,
            self.refused,
            self.refused_broken,
            self.refused_with_tasks,
            self.limited,
            self.last_accepted,
            self.last_refused,
            self.last_refused_broken,
            self.entered,
            self.silent,
            self.loops,
            self.boundaries,
            self.accepted_among_others,
            self.turns
        )
    }
}
