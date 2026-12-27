//! Finds the behavior of a control ([U33] of `docs/v2/surface.md`): the
//! smallest machine that has the events of its thread ([W22]).
//!
//! Nothing here is trusted. What is found is written into the program as a
//! behavior, and the check of behaviors ([PL8]) and the kernel judge it as one
//! that somebody wrote.
//!
//! Each body has a machine of its own, and that of a caller goes through those
//! of its callees. A state of a machine is the set of all places in which the
//! body can be after the same events, each with the histories on which it can
//! be there. Every decision is a step of these histories, also one that is no
//! event, so they need no fact. The facts are asked for one thing: which
//! alternatives never hold where they are decided. The places are those of the
//! checker's walk, with less said of the histories, so the machine has at least
//! the events that the check asks for.

use super::policies::{Bodies, Judge};
use super::skeletons::{Skeletons, around, atoms_of, inside, work_of};
use super::{Error, Proofs, selector};
use crate::bdd::{self, Bdd, Formula};
use crate::closing;
use crate::syntax::{BehaviorDecl, BehaviorLine, BehaviorRule, BehaviorState, BehaviorStep};
use crate::typed::{
    BodyId, BoundaryId, BuiltinOp, Command, ControlBody, ControlId, Expr, FirstOperand, Operation,
    PolicyEvent, Program, Statement, Type, VarId, VarRef,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// A way in which an operation completes: an alternative, or a fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Completes {
    With(usize),
    Fault,
}

use Completes::{Fault, With};

/// An event as it is over.
type Step = (PolicyEvent, Completes);

/// More states than this are not looked at.
const MOST_STATES: usize = 50_000;

/// The behavior that was found for a control.
#[derive(Clone, Debug)]
pub struct Behavior {
    pub declaration: BehaviorDecl,
    /// Whether it was not asked for, and is the control of members that are
    /// spawned under one that was.
    pub is_member: bool,
    /// Whether a control that it enters enters itself. The machine then has
    /// runs that no run of the control has.
    pub is_larger: bool,
}

/// The controls of `program` that have a contract of their own ([U33]): the
/// public ones that its entry file defines, but for those with callable or type
/// parameters.
pub(super) fn contracted(program: &Program) -> Vec<ControlId> {
    let controls = program.controls.iter().enumerate();
    let has_one = controls.filter(|(_, control)| {
        control.public
            && control.body.is_some()
            && !control.takes_callable()
            && !control.name.contains('⟨')
            && program.origins.imported_from(&control.name).is_none()
    });
    has_one.map(|(id, _)| id).collect()
}

/// The behaviors of `controls`, none of which has callable parameters, and after them those of the members that are
/// spawned under one of them.
pub(super) fn of_controls(
    program: &Program,
    controls: &[ControlId],
    boundary_may_fault: &[bool],
    bodies: &Bodies,
    proofs: &mut Proofs,
) -> Result<Vec<Behavior>, Error> {
    let (closed, templates) = closing::closed_with_templates(program);
    let mut solvers = std::mem::take(&mut proofs.bodies);
    let kept = std::mem::take(&mut proofs.kept);
    let skeletons = Skeletons::of(
        &closed,
        &templates,
        boundary_may_fault,
        bodies,
        &kept,
        &mut solvers,
    );
    let mut judge = Judge::new(&closed, &skeletons, (solvers, kept), proofs);
    let mut search = Search::new(&mut judge, &templates, boundary_may_fault, bodies);
    let mut out = Vec::new();
    let mut all = controls.to_vec();
    let mut next = 0;
    while let Some(&control) = all.get(next) {
        next += 1;
        let (machine, is_larger) = search.behavior(control)?;
        out.push(Behavior {
            declaration: declaration(program, control, &machine),
            is_member: next > controls.len(),
            is_larger,
        });
        let mut entered = BTreeSet::from([control]);
        let mut pending = vec![control];
        while let Some(body) = pending.pop() {
            let (below, spawned) = search.below(body);
            for member in spawned {
                if !all.contains(&member) {
                    all.push(member);
                }
            }
            pending.extend(below.into_iter().filter(|body| entered.insert(*body)));
        }
    }
    Ok(out)
}

/// A machine as the behavior of `control`. A state has its name from the event
/// that first leads there.
fn declaration(program: &Program, control: ControlId, machine: &Machine) -> BehaviorDecl {
    let of = |id: ControlId| program.controls[id].name.clone();
    let with = |event: PolicyEvent, with: Completes| -> String {
        let With(with) = with else {
            return "fault".to_string();
        };
        match event {
            PolicyEvent::Control(id) | PolicyEvent::Next(id) => {
                let contract = &program.controls[id].contract;
                contract
                    .get(with)
                    .map_or("empty", |with| &with.name)
                    .to_string()
            }
            _ => "done".to_string(),
        }
    };
    let mut names = vec!["start".to_string()];
    let mut used: BTreeSet<String> = BTreeSet::from([names[0].clone()]);
    for state in &machine.states {
        for (&(event, way), &to) in &state.steps {
            // The states are in the order in which they are first reached.
            if to < names.len() {
                continue;
            }
            let name = match event {
                PolicyEvent::Emit => "emit_done".to_string(),
                PolicyEvent::Control(id) | PolicyEvent::Given(id, _) => {
                    format!("{}_{}", of(id), with(event, way))
                }
                PolicyEvent::Spawn(id) => format!("spawn_{}", of(id)),
                PolicyEvent::Cancel(id) => format!("cancel_{}", of(id)),
                PolicyEvent::Next(id) => format!("next_{}_{}", of(id), with(event, way)),
            };
            let mut unused = name.clone();
            let mut number = 2;
            while !used.insert(unused.clone()) {
                unused = format!("{name}_{number}");
                number += 1;
            }
            names.push(unused);
        }
    }
    let states = machine.states.iter().zip(&names).map(|(state, name)| {
        let mut lines: BTreeMap<PolicyEvent, Vec<BehaviorStep>> = BTreeMap::new();
        for (&(event, way), &to) in &state.steps {
            lines.entry(event).or_default().push(BehaviorStep {
                alternative: with(event, way),
                target: names[to].clone(),
            });
        }
        let lines = lines.into_iter().map(|(event, steps)| match event {
            PolicyEvent::Emit => BehaviorRule::Operation("emit".to_string(), steps),
            PolicyEvent::Control(id) | PolicyEvent::Given(id, _) => {
                BehaviorRule::Operation(of(id), steps)
            }
            PolicyEvent::Next(id) => BehaviorRule::Next(of(id), steps),
            PolicyEvent::Spawn(id) => BehaviorRule::Spawn(of(id), steps[0].target.clone()),
            PolicyEvent::Cancel(id) => BehaviorRule::Cancel(of(id), steps[0].target.clone()),
        });
        let exits = state.ends.exits.iter();
        let exits = exits
            .map(|&with| BehaviorRule::Exit(program.controls[control].contract[with].name.clone()));
        let lines = lines
            .chain(exits)
            .map(|rule| BehaviorLine { rule, line: 0 });
        BehaviorState {
            name: name.clone(),
            lines: lines.collect(),
            line: 0,
        }
    });
    BehaviorDecl {
        control: of(control),
        states: states.collect(),
        line: 0,
    }
}

/// The machine of a body.
#[derive(Clone, Debug, Default)]
struct Machine {
    /// The first is the one in which the body begins.
    states: Vec<State>,
}

/// What a body can do after the same events.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    steps: BTreeMap<Step, usize>,
    ends: Ends,
}

/// How a body can end without another event, and whether it can wait.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Ends {
    exits: BTreeSet<usize>,
    /// `terminate` in a body of a named boundary.
    on: bool,
    faults: bool,
    /// Whether the fault of a member of a caller can arrive here ([PL8]).
    waits: bool,
}

impl Ends {
    fn add(&mut self, other: &Ends) {
        self.exits.extend(&other.exits);
        self.on |= other.on;
        self.faults |= other.faults;
        self.waits |= other.waits;
    }
}

/// A statement of a body, or the end of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Place {
    body: usize,
    block: BodyId,
    index: usize,
}

/// Where a body can be when the next event is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum At {
    /// Before the event of the statement.
    Before(Place),
    /// In the control that the statement runs, in this state of its machine.
    Within(Place, usize),
    /// In the work of the boundary that the statement supervises.
    Work(Place, usize),
    /// In its contingency.
    Contingency(Place, usize),
    /// In an `await first`, with this many of its operations cancelled.
    Cancelled(Place, usize),
}

impl At {
    fn place(self) -> Place {
        match self {
            At::Before(place)
            | At::Within(place, _)
            | At::Work(place, _)
            | At::Contingency(place, _)
            | At::Cancelled(place, _) => place,
        }
    }
}

/// The places in which a body can be after the same events.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct Reached {
    at: BTreeMap<At, Formula>,
    ends: Ends,
    /// Of bodies that enter each other, which were entered so far, by which
    /// statement and on which histories.
    entered: BTreeMap<(usize, Place), Formula>,
}

/// What goes on after an event.
#[derive(Clone, Copy, Debug)]
enum Go {
    /// The statement at the place runs next.
    On(Place, Formula),
    /// The statement at the place faults.
    Fault(Place, Formula),
    /// The body stays at a statement that has another event.
    Hold(At, Formula),
    /// The task waits at the statement.
    Wait(Place, Formula),
}

/// The places that follow an event, while they are found.
#[derive(Default)]
struct Settling {
    out: Reached,
    /// The histories on which a statement was run, or faulted.
    seen: HashMap<(bool, Place), Formula>,
    /// How each of the bodies that enter each other ended.
    ended: BTreeMap<usize, Ends>,
    pending: Vec<Go>,
}

impl Settling {
    /// The part of `histories` that a place did not have before.
    fn new_at(
        &mut self,
        diagram: &mut Bdd,
        place: (bool, Place),
        histories: Formula,
    ) -> Option<Formula> {
        let known = self.seen.entry(place).or_insert(bdd::FALSE);
        let new = diagram.minus(histories, *known);
        *known = diagram.or(*known, histories);
        (new != bdd::FALSE).then_some(new)
    }
}

/// How a block is a part of its statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Loop,
    Work,
    Contingency,
}

/// A body, with what does not depend on the events.
struct Shape<'p> {
    code: &'p ControlBody,
    /// The position of its tables.
    tables: usize,
    name: String,
    /// The statement that each block belongs to, but for the first.
    owners: Vec<Option<(BodyId, usize, Part)>>,
    /// The atoms that are named from each statement on, by block. A block has
    /// one entry more than it has statements.
    named: Vec<Vec<BTreeSet<usize>>>,
    /// The atoms that are named after each statement, and by its task sets.
    held: Vec<Vec<BTreeSet<usize>>>,
    /// For each name that a capture alone binds, the place of the capture.
    captures: BTreeMap<VarId, (BodyId, usize)>,
}

impl Shape<'_> {
    /// The loop around a block, by the statement.
    fn loop_around(&self, mut block: BodyId) -> (BodyId, usize) {
        loop {
            let (outer, index, part) = self.owners[block].expect("a loop around `□`");
            if part == Part::Loop {
                return (outer, index);
            }
            block = outer;
        }
    }

    /// The contingency that begins where a statement of a block faults.
    fn contingency_around(&self, mut block: BodyId) -> Option<BodyId> {
        while let Some((outer, index, part)) = self.owners[block] {
            if part == Part::Work {
                let owner = &self.code.bodies[outer].statements[index];
                let Command::Boundary { contingency, .. } = owner.command else {
                    unreachable!("the work of a boundary");
                };
                return Some(contingency);
            }
            block = outer;
        }
        None
    }
}

/// The atoms that a formula reads.
fn support(diagram: &Bdd, formula: Formula) -> BTreeSet<usize> {
    let mut names = BTreeSet::new();
    let mut seen = BTreeSet::from([bdd::FALSE, bdd::TRUE]);
    let mut pending = vec![formula];
    while let Some(next) = pending.pop() {
        if seen.insert(next) {
            let node = diagram.node(next);
            names.insert(node.var);
            pending.extend([node.low, node.high]);
        }
    }
    names
}

/// `histories`, without what they say of atoms that nothing names.
fn only(diagram: &mut Bdd, histories: Formula, named: &BTreeSet<usize>) -> Formula {
    let mut gone = support(diagram, histories);
    gone.retain(|atom| !named.contains(atom));
    if gone.is_empty() {
        return histories;
    }
    diagram.exists(histories, &gone)
}

/// The names that a capture alone binds.
fn captures(code: &ControlBody) -> BTreeMap<VarId, (BodyId, usize)> {
    let mut out = BTreeMap::new();
    for (block, of) in code.bodies.iter().enumerate() {
        for (index, statement) in of.statements.iter().enumerate() {
            if let Command::Capture { var, .. } = &statement.command
                && !code.vars[*var].mutable
            {
                out.insert(*var, (block, index));
            }
        }
    }
    out
}

/// The search for the machines of a program.
struct Search<'j, 'p> {
    judge: &'j mut Judge<'p>,
    /// The closed program.
    program: &'p Program,
    /// The control of the program that each of its controls is.
    templates: &'p [ControlId],
    boundary_may_fault: &'p [bool],
    bodies: &'p Bodies,
    /// The bodies that have an event.
    loud: BTreeSet<usize>,
    shapes: BTreeMap<usize, Rc<Shape<'p>>>,
    machines: BTreeMap<usize, Rc<Machine>>,
}

impl<'j, 'p> Search<'j, 'p> {
    fn new(
        judge: &'j mut Judge<'p>,
        templates: &'p [ControlId],
        boundary_may_fault: &'p [bool],
        bodies: &'p Bodies,
    ) -> Self {
        let any = crate::skeleton::Machine {
            name: String::new(),
            is_behavior: true,
            states: Vec::new(),
        };
        Self {
            program: judge.program,
            loud: judge.loud(&any),
            judge,
            templates,
            boundary_may_fault,
            bodies,
            shapes: BTreeMap::new(),
            machines: BTreeMap::new(),
        }
    }

    /// The machine of a control as a contract says it: that it can fault or wait
    /// is no event. With it, whether a control that it enters enters itself.
    fn behavior(&mut self, control: ControlId) -> Result<(Machine, bool), Error> {
        let mut machine = (*self.machine(control)?).clone();
        for state in &mut machine.states {
            let exits = std::mem::take(&mut state.ends.exits);
            state.ends = Ends {
                exits,
                ..Ends::default()
            };
        }
        let mut entered = self.reached(control);
        entered.insert(control);
        let is_larger = entered.into_iter().any(|body| self.is_recursive(body));
        Ok((minimized(&machine), is_larger))
    }

    /// The bodies that a body enters in its own thread, and the members that
    /// it spawns.
    fn below(&self, body: usize) -> (BTreeSet<usize>, BTreeSet<ControlId>) {
        let (code, _, _) = self.code(body);
        let (mut entered, mut spawned) = (BTreeSet::new(), BTreeSet::new());
        for statement in code.bodies.iter().flat_map(|block| &block.statements) {
            match &statement.command {
                Command::Capture { operation, .. }
                | Command::Decide {
                    op_kind: operation, ..
                } => entered.extend(self.runs(operation)),
                Command::Supervise { boundary, .. } => {
                    let work = work_of(self.program, *boundary);
                    entered.extend([work, work + 1]);
                }
                Command::Spawn { control, .. } => {
                    spawned.insert(*control);
                }
                _ => {}
            }
        }
        (entered, spawned)
    }

    /// The control of the program that an operation runs.
    fn runs(&self, operation: &Operation) -> Option<ControlId> {
        match operation {
            Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) => {
                self.program.controls[*id].body.as_ref().map(|_| *id)
            }
            _ => None,
        }
    }

    /// The boundary that a body is one of, and whether it is its contingency.
    fn boundary(&self, body: usize) -> Option<(BoundaryId, bool)> {
        let of = body.checked_sub(self.program.controls.len())?;
        Some((of / 2, of % 2 == 1))
    }

    /// The code of a body, the position of its tables and its name.
    fn code(&self, body: usize) -> (&'p ControlBody, usize, &'p str) {
        let program = self.program;
        let Some((boundary, is_contingency)) = self.boundary(body) else {
            let template = self.templates[body];
            let code = program.controls[body].body.as_ref().expect("a body");
            let tables = self.bodies.controls[template].expect("a body that was checked");
            return (code, tables, &program.controls[template].name);
        };
        let definition = &program.boundaries[boundary];
        let tables = self.bodies.boundaries[boundary];
        if is_contingency {
            (&definition.contingency, tables + 1, &definition.name)
        } else {
            (&definition.body, tables, &definition.name)
        }
    }

    /// Whether a body that is entered is gone through. A silent control is what
    /// its signature says ([PL2]), and the two bodies of a boundary go together.
    fn needs(&self, body: usize) -> bool {
        match self.boundary(body) {
            None => self.loud.contains(&body),
            Some((boundary, _)) => {
                let work = work_of(self.program, boundary);
                self.loud.contains(&work) || self.loud.contains(&(work + 1))
            }
        }
    }

    /// The machine of a body, with its ends.
    fn machine(&mut self, body: usize) -> Result<Rc<Machine>, Error> {
        if let Some(known) = self.machines.get(&body) {
            return Ok(known.clone());
        }
        let component = self.component(body);
        for &body in &component {
            self.shape(body);
            for callee in self.below(body).0 {
                if !component.contains(&callee) && self.needs(callee) {
                    self.machine(callee)?;
                }
            }
        }
        let machine = Rc::new(
            Building {
                search: self,
                root: body,
                component,
            }
            .machine()?,
        );
        self.machines.insert(body, machine.clone());
        Ok(machine)
    }

    /// The bodies that are gone through from one that `body` enters.
    fn reached(&self, body: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut pending = vec![body];
        while let Some(next) = pending.pop() {
            let below = self.below(next).0.into_iter();
            pending.extend(below.filter(|&below| self.needs(below) && seen.insert(below)));
        }
        seen
    }

    fn is_recursive(&self, body: usize) -> bool {
        self.reached(body).contains(&body)
    }

    /// The bodies that are entered from `body` and enter it, with itself.
    fn component(&self, body: usize) -> BTreeSet<usize> {
        let mut component = BTreeSet::from([body]);
        let below = self.reached(body);
        if below.contains(&body) {
            let back = below.into_iter();
            component.extend(back.filter(|&one| self.reached(one).contains(&body)));
        }
        component
    }

    /// Finds what of a body does not depend on the events.
    fn shape(&mut self, body: usize) {
        if self.shapes.contains_key(&body) {
            return;
        }
        let (code, tables, name) = self.code(body);
        let mut owners = vec![None; code.bodies.len()];
        for (block, of) in code.bodies.iter().enumerate() {
            for (index, statement) in of.statements.iter().enumerate() {
                match &statement.command {
                    Command::Loop { body, .. } => owners[*body] = Some((block, index, Part::Loop)),
                    Command::Boundary {
                        body, contingency, ..
                    } => {
                        owners[*body] = Some((block, index, Part::Work));
                        owners[*contingency] = Some((block, index, Part::Contingency));
                    }
                    _ => {}
                }
            }
        }
        let mut shape = Shape {
            code,
            tables,
            name: name.to_string(),
            owners,
            named: Vec::new(),
            held: Vec::new(),
            captures: captures(code),
        };
        self.name_atoms(&mut shape);
        self.shapes.insert(body, Rc::new(shape));
    }

    /// Finds the atoms that are named from each statement of each block on,
    /// there and in the blocks around it.
    fn name_atoms(&mut self, shape: &mut Shape) {
        let code = shape.code;
        // Those of the block alone and of the blocks within. A block comes
        // after the one around it.
        let mut within: Vec<Vec<BTreeSet<usize>>> = vec![Vec::new(); code.bodies.len()];
        let mut sets = within.clone();
        for (block, of) in code.bodies.iter().enumerate().rev() {
            let mut all = vec![BTreeSet::new(); of.statements.len() + 1];
            for (index, statement) in of.statements.iter().enumerate().rev() {
                let (mut here, of_sets) = self.names(shape, (block, index), statement);
                here.extend(&of_sets);
                sets[block].push(of_sets);
                let nested = match &statement.command {
                    Command::Loop { body, .. } => vec![*body],
                    Command::Boundary {
                        body, contingency, ..
                    } => vec![*body, *contingency],
                    _ => Vec::new(),
                };
                for nested in nested {
                    here.extend(&within[nested][0]);
                }
                here.extend(&all[index + 1]);
                all[index] = here;
            }
            sets[block].reverse();
            within[block] = all;
        }
        for (block, own) in within.iter().enumerate() {
            let mut around = BTreeSet::new();
            if let Some((outer, index, part)) = shape.owners[block] {
                around.extend(&shape.named[outer][index + 1]);
                match (part, &code.bodies[outer].statements[index].command) {
                    // What the loop gave its names in this iteration is
                    // forgotten when it goes round.
                    (Part::Loop, _) => {
                        let gone = inside(code, &self.judge.kept[&shape.tables], block);
                        around.extend(own[0].difference(&gone));
                    }
                    (Part::Work, Command::Boundary { contingency, .. }) => {
                        around.extend(&within[*contingency][0]);
                    }
                    _ => {}
                }
            }
            let named: Vec<BTreeSet<usize>> = own.iter().map(|one| one | &around).collect();
            let held = sets[block].iter().zip(&named[1..]);
            shape
                .held
                .push(held.map(|(sets, after)| sets | after).collect());
            shape.named.push(named);
        }
    }

    /// The atoms that a statement names: those of its selector and of the
    /// capture that it decides, and those of what its task sets say.
    fn names(
        &mut self,
        shape: &Shape,
        place: (BodyId, usize),
        statement: &Statement,
    ) -> (BTreeSet<usize>, BTreeSet<usize>) {
        let kept = &self.judge.kept[&shape.tables];
        let solver = &mut self.judge.solvers[shape.tables];
        let guard = selector(solver, &kept.site_atoms, &statement.selector);
        let mut names = support(&solver.bdd, guard);
        if let Some(capture) = captured(shape, &statement.command) {
            names.extend(&kept.capture_atoms[&capture]);
        }
        (names, support(&solver.bdd, around(kept, place).faults))
    }
}

/// The capture whose outcome a statement decides, where that is known.
fn captured(shape: &Shape, command: &Command) -> Option<(BodyId, usize)> {
    let Command::Decide {
        op_kind: Operation::Outcome(_),
        arguments,
        ..
    } = command
    else {
        return None;
    };
    let mut value = arguments.first()?;
    while let Expr::Move(inner, _) = value {
        value = inner;
    }
    let Expr::Var(VarRef::Local(var), _) = value else {
        return None;
    };
    shape.captures.get(var).copied()
}

/// The machine of one body, while it is built. The bodies that enter each other
/// have one copy each, so that an end of one goes on after every statement that
/// entered it so far.
struct Building<'s, 'j, 'p> {
    search: &'s mut Search<'j, 'p>,
    root: usize,
    component: BTreeSet<usize>,
}

impl<'s, 'j, 'p> Building<'s, 'j, 'p> {
    fn machine(mut self) -> Result<Machine, Error> {
        let start = self.settle(vec![Go::On(first(self.root), bdd::TRUE)], &BTreeMap::new())?;
        let mut numbers = HashMap::from([(start.clone(), 0)]);
        let mut reached = vec![start];
        let mut states = Vec::new();
        while let Some(from) = reached.get(states.len()).cloned() {
            let mut goes: BTreeMap<Step, Vec<Go>> = BTreeMap::new();
            for (&at, &histories) in &from.at {
                for (step, after) in self.steps(at, histories)? {
                    goes.entry(step).or_default().extend(after);
                }
            }
            let mut steps = BTreeMap::new();
            for (step, goes) in goes {
                let to = self.settle(goes, &from.entered)?;
                let number = *numbers.entry(to).or_insert_with_key(|to| {
                    reached.push(to.clone());
                    reached.len() - 1
                });
                steps.insert(step, number);
            }
            states.push(State {
                steps,
                ends: from.ends,
            });
            if reached.len() > MOST_STATES {
                return Err(Error {
                    control: self.search.shapes[&self.root].name.clone(),
                    line: 0,
                    clause: "U33",
                    message: format!("its behavior has more than {MOST_STATES} states"),
                    counterexample: None,
                });
            }
        }
        Ok(minimized(&Machine { states }))
    }

    fn shape(&self, place: Place) -> Rc<Shape<'p>> {
        self.search.shapes[&place.body].clone()
    }

    fn diagram(&mut self, place: Place) -> &mut Bdd {
        let tables = self.search.shapes[&place.body].tables;
        &mut self.search.judge.solvers[tables].bdd
    }

    /// The atoms of the alternatives of a site.
    fn site(&self, place: Place, site: usize) -> Vec<usize> {
        let tables = self.search.shapes[&place.body].tables;
        self.search.judge.kept[&tables].site_atoms[site].clone()
    }

    /// The atom of each alternative of the operation of a statement.
    fn alternatives(&self, place: Place) -> Vec<Option<usize>> {
        let shape = self.shape(place);
        match &shape.code.bodies[place.block].statements[place.index].command {
            Command::Test { site, .. } => self.site(place, *site).into_iter().map(Some).collect(),
            Command::Capture { .. } => {
                let kept = &self.search.judge.kept[&shape.tables];
                let atoms = kept.capture_atoms[&(place.block, place.index)].iter();
                atoms.copied().map(Some).collect()
            }
            Command::Decide { site, arms, .. } => {
                atoms_of(arms, &self.site(place, *site), arms.len())
            }
            _ => Vec::new(),
        }
    }

    /// The histories go on after a statement, where the last of its names to
    /// hold is `one`. The others do not.
    fn after(&mut self, place: Place, histories: Formula, one: Option<usize>) -> Go {
        let shape = self.shape(place);
        let atoms = match &shape.code.bodies[place.block].statements[place.index].command {
            Command::Capture { .. } => self.alternatives(place).into_iter().flatten().collect(),
            Command::Test { site, .. }
            | Command::Decide { site, .. }
            | Command::Loop { site, .. }
            | Command::Boundary { site, .. } => self.site(place, *site),
            Command::First { site, operands, .. } => {
                let sites = operands.iter().map(|operand| operand.site);
                sites
                    .chain([*site])
                    .flat_map(|site| self.site(place, site))
                    .collect()
            }
            _ => Vec::new(),
        };
        let next = Place {
            index: place.index + 1,
            ..place
        };
        let named = &shape.named[next.block][next.index];
        let diagram = self.diagram(place);
        let all = atoms.into_iter().filter(|atom| named.contains(atom));
        let histories = all.fold(histories, |histories, atom| {
            let literal = diagram.literal(atom, Some(atom) == one);
            diagram.and(histories, literal)
        });
        Go::On(next, histories)
    }

    /// Whether an alternative can hold where it is decided.
    fn can_be(&mut self, place: Place, atom: usize) -> Result<bool, Error> {
        let shape = self.shape(place);
        let line = shape.code.bodies[place.block].statements[place.index].line;
        let holds = self.diagram(place).variable(atom);
        let judge = &mut *self.search.judge;
        judge.happens((shape.tables, &shape.name, line), holds, "PL8")
    }

    /// The alternatives that can hold, each with its atom. All of them, if none
    /// can: an operation that begins has to have a line.
    fn possible(
        &mut self,
        place: Place,
        atoms: &[Option<usize>],
    ) -> Result<Vec<(usize, usize)>, Error> {
        let atoms = atoms.iter().enumerate();
        let all: Vec<(usize, usize)> = atoms
            .filter_map(|(at, atom)| Some((at, (*atom)?)))
            .collect();
        let mut some = Vec::new();
        for &(at, atom) in &all {
            if self.can_be(place, atom)? {
                some.push((at, atom));
            }
        }
        Ok(if some.is_empty() { all } else { some })
    }

    /// Goes on until each place is before an event. `entered` is what was
    /// entered before.
    fn settle(
        &mut self,
        goes: Vec<Go>,
        entered: &BTreeMap<(usize, Place), Formula>,
    ) -> Result<Reached, Error> {
        let mut settling = Settling {
            pending: goes,
            ..Settling::default()
        };
        settling.out.entered.clone_from(entered);
        while let Some(go) = settling.pending.pop() {
            match go {
                Go::On(place, histories) => {
                    let shape = self.shape(place);
                    let diagram = self.diagram(place);
                    let named = &shape.named[place.block][place.index];
                    let histories = only(diagram, histories, named);
                    let new = settling.new_at(diagram, (false, place), histories);
                    if let Some(new) = new {
                        self.walk(&mut settling, place, new)?;
                    }
                }
                Go::Fault(place, histories) => {
                    let diagram = self.diagram(place);
                    let new = settling.new_at(diagram, (true, place), histories);
                    if let Some(new) = new {
                        self.fault(&mut settling, place, new)?;
                    }
                }
                Go::Hold(at, histories) => {
                    let place = at.place();
                    let shape = self.shape(place);
                    let diagram = self.diagram(place);
                    let named = &shape.held[place.block][place.index];
                    let histories = only(diagram, histories, named);
                    let known = settling.out.at.entry(at).or_insert(bdd::FALSE);
                    let new = diagram.minus(histories, *known);
                    *known = diagram.or(*known, histories);
                    if new != bdd::FALSE {
                        self.hold(&mut settling, at, new)?;
                    }
                }
                Go::Wait(place, histories) => self.wait(&mut settling, place, histories),
            }
        }
        Ok(settling.out)
    }

    /// The task waits at a statement, and there the fault of a member arrives
    /// ([TK5]), also at a statement that awaits a body that enters itself.
    fn wait(&mut self, settling: &mut Settling, place: Place, histories: Formula) {
        settling.out.ends.waits = true;
        self.member_faults(settling, place, histories);
        for ((_, at), runs) in settling.out.entered.clone() {
            self.member_faults(settling, at, runs);
        }
    }

    fn member_faults(&mut self, settling: &mut Settling, place: Place, histories: Formula) {
        let tables = self.search.shapes[&place.body].tables;
        let kept = &self.search.judge.kept[&tables];
        let faults = around(kept, (place.block, place.index)).faults;
        let on = self.diagram(place).and(histories, faults);
        if on != bdd::FALSE && self.is_awaited(place) {
            settling.pending.push(Go::Fault(place, on));
        }
    }

    /// Whether the task can wait at a statement.
    fn is_awaited(&self, place: Place) -> bool {
        let shape = self.shape(place);
        match &shape.code.bodies[place.block].statements[place.index].command {
            Command::Capture { operation, .. }
            | Command::Decide {
                op_kind: operation, ..
            } => is_awaited(operation),
            Command::Supervise { boundary, .. } => {
                self.search.program.boundaries[*boundary].is_async
            }
            Command::First { .. } => true,
            _ => false,
        }
    }

    /// A statement faults: the contingency around it begins, or the body ends.
    fn fault(
        &mut self,
        settling: &mut Settling,
        place: Place,
        histories: Formula,
    ) -> Result<(), Error> {
        if let Some(block) = self.shape(place).contingency_around(place.block) {
            let begins = Place {
                block,
                index: 0,
                ..place
            };
            settling.pending.push(Go::On(begins, histories));
            return Ok(());
        }
        let ends = Ends {
            faults: true,
            ..Ends::default()
        };
        self.end(settling, place.body, &ends)
    }

    /// A body ends in this way. One that is entered by another of the component
    /// goes on there.
    fn end(&mut self, settling: &mut Settling, body: usize, ends: &Ends) -> Result<(), Error> {
        if body == self.root {
            settling.out.ends.add(ends);
        }
        let known = settling.ended.entry(body).or_default();
        let before = known.clone();
        known.add(ends);
        if *known != before {
            for ((entered, place), runs) in settling.out.entered.clone() {
                if entered == body {
                    self.goes_on(settling, (body, place), ends, runs)?;
                }
            }
        }
        Ok(())
    }

    /// What goes on after a statement that entered `body`, which ends so.
    fn goes_on(
        &mut self,
        settling: &mut Settling,
        (body, place): (usize, Place),
        ends: &Ends,
        histories: Formula,
    ) -> Result<(), Error> {
        for &alternative in &ends.exits {
            if let Some(atom) = self.alternatives(place)[alternative]
                && self.can_be(place, atom)?
            {
                let on = self.after(place, histories, Some(atom));
                settling.pending.push(on);
            }
        }
        if ends.on {
            let on = self.after(place, histories, None);
            settling.pending.push(on);
        }
        if ends.faults {
            if let Some((_, false)) = self.search.boundary(body) {
                let contingency = At::Contingency(place, 0);
                self.enter(settling, body + 1, contingency, histories)?;
            } else {
                settling.pending.push(Go::Fault(place, histories));
            }
        }
        Ok(())
    }

    /// A statement enters a body that is gone through: one of the component at
    /// its first statement, and another in the first state of its machine.
    fn enter(
        &mut self,
        settling: &mut Settling,
        body: usize,
        at: At,
        histories: Formula,
    ) -> Result<(), Error> {
        if !self.component.contains(&body) {
            settling.pending.push(Go::Hold(at, histories));
            return Ok(());
        }
        settling.pending.push(Go::On(first(body), bdd::TRUE));
        let place = at.place();
        let shape = self.shape(place);
        let diagram = self.diagram(place);
        let histories = only(diagram, histories, &shape.held[place.block][place.index]);
        let entered = &mut settling.out.entered;
        let known = entered.entry((body, place)).or_insert(bdd::FALSE);
        let new = diagram.minus(histories, *known);
        *known = diagram.or(*known, histories);
        if new != bdd::FALSE {
            let ended = settling.ended.get(&body).cloned().unwrap_or_default();
            self.goes_on(settling, (body, place), &ended, new)?;
            if settling.out.ends.waits {
                self.member_faults(settling, place, new);
            }
        }
        Ok(())
    }

    /// Runs the statement at a place on `histories`, or ends the block.
    fn walk(
        &mut self,
        settling: &mut Settling,
        place: Place,
        histories: Formula,
    ) -> Result<(), Error> {
        let shape = self.shape(place);
        let code = shape.code;
        let Some(statement) = code.bodies[place.block].statements.get(place.index) else {
            // Only the end of a boundary's work goes on ([E-Boundary]).
            if let Some((block, index, Part::Work)) = shape.owners[place.block] {
                let owner = Place {
                    block,
                    index,
                    ..place
                };
                let Command::Boundary { site, .. } = code.bodies[block].statements[index].command
                else {
                    unreachable!("the work of a boundary");
                };
                let done = self.site(place, site)[0];
                let on = self.after(owner, histories, Some(done));
                settling.pending.push(on);
            }
            return Ok(());
        };
        let judge = &mut *self.search.judge;
        let solver = &mut judge.solvers[shape.tables];
        let kept = &judge.kept[&shape.tables];
        let guard = selector(solver, &kept.site_atoms, &statement.selector);
        let runs = solver.bdd.and(histories, guard);
        let skips = solver.bdd.minus(histories, guard);
        if skips != bdd::FALSE {
            let on = self.after(place, skips, None);
            settling.pending.push(on);
        }
        if runs == bdd::FALSE {
            return Ok(());
        }
        let begins = |block: BodyId| Place {
            block,
            index: 0,
            ..place
        };
        match &statement.command {
            Command::Bind { .. }
            | Command::Unpack { .. }
            | Command::Assign { .. }
            | Command::AssignPlace { .. }
            | Command::Oblige(_) => {
                let on = self.after(place, runs, None);
                settling.pending.push(on);
            }
            Command::Test { .. } => self.silent(settling, place, runs)?,
            Command::Capture { operation, .. }
            | Command::Decide {
                op_kind: operation, ..
            } => self.operation(settling, place, operation, runs)?,
            Command::Loop { body, .. } | Command::Boundary { body, .. } => {
                settling.pending.push(Go::On(begins(*body), runs));
            }
            Command::Supervise { boundary, .. } => {
                let work = work_of(self.search.program, *boundary);
                if self.search.needs(work) {
                    self.enter(settling, work, At::Work(place, 0), runs)?;
                } else {
                    let on = self.after(place, runs, None);
                    settling.pending.push(on);
                    if self.search.boundary_may_fault[*boundary] {
                        settling.pending.push(Go::Fault(place, runs));
                    }
                }
                if self.search.program.boundaries[*boundary].is_async {
                    settling.pending.push(Go::Wait(place, runs));
                }
            }
            Command::Again { body, .. } | Command::Recover { body } => {
                let gone = inside(code, kept_of(self.search, &shape), *body);
                let again = self.diagram(place).exists(runs, &gone);
                settling.pending.push(Go::On(begins(*body), again));
            }
            Command::Leave { alternative, .. } => {
                let (block, index) = shape.loop_around(place.block);
                let Command::Loop { site, .. } = code.bodies[block].statements[index].command
                else {
                    unreachable!("the statement of a loop");
                };
                let owner = Place {
                    block,
                    index,
                    ..place
                };
                let with = self.site(place, site)[*alternative];
                let on = self.after(owner, runs, Some(with));
                settling.pending.push(on);
            }
            Command::Exit { alternative, .. } => {
                let ends = Ends {
                    exits: BTreeSet::from([*alternative]),
                    ..Ends::default()
                };
                self.end(settling, place.body, &ends)?;
            }
            Command::Fault { .. } | Command::Escalate => {
                settling.pending.push(Go::Fault(place, runs));
            }
            // The end of a run is no event ([E-Settle]).
            Command::Terminate(_) => {
                if self.search.boundary(place.body).is_some() {
                    let ends = Ends {
                        on: true,
                        ..Ends::default()
                    };
                    self.end(settling, place.body, &ends)?;
                }
            }
            Command::Impossible => {}
            Command::First { site, operands, .. } => {
                settling.pending.push(Go::Hold(At::Before(place), runs));
                settling.pending.push(Go::Wait(place, runs));
                self.taken(settling, place, (*site, operands), runs)?;
            }
            Command::Spawn { .. } | Command::Cancel { .. } => {
                settling.pending.push(Go::Hold(At::Before(place), runs));
            }
        }
        Ok(())
    }

    /// A decision or a capture that is no event: each of its alternatives can
    /// hold. One on a captured outcome has the alternative of the capture.
    fn silent(
        &mut self,
        settling: &mut Settling,
        place: Place,
        histories: Formula,
    ) -> Result<(), Error> {
        let shape = self.shape(place);
        let command = &shape.code.bodies[place.block].statements[place.index].command;
        let atoms = self.alternatives(place);
        let known = captured(&shape, command).map(|at| {
            let Command::Capture { operation, .. } =
                &shape.code.bodies[at.0].statements[at.1].command
            else {
                unreachable!("the place of a capture");
            };
            let Command::Decide { op_kind, .. } = command else {
                unreachable!("a decision on an outcome");
            };
            let captured = operation.contract(self.search.program).into_iter();
            let atoms = kept_of(self.search, &shape).capture_atoms[&at].iter();
            let captured: BTreeMap<String, usize> =
                captured.map(|with| with.name).zip(atoms.copied()).collect();
            let decided = op_kind.contract(self.search.program).into_iter();
            let decided: Vec<Option<usize>> = decided
                .map(|with| captured.get(&with.name).copied())
                .collect();
            decided
        });
        for (alternative, atom) in self.possible(place, &atoms)? {
            let histories = match known.as_ref().and_then(|known| known[alternative]) {
                Some(capture) => {
                    let diagram = self.diagram(place);
                    let with = diagram.variable(capture);
                    diagram.and(histories, with)
                }
                None => histories,
            };
            if histories != bdd::FALSE {
                let on = self.after(place, histories, Some(atom));
                settling.pending.push(on);
            }
        }
        Ok(())
    }

    /// A decision on an operation, or a capture of one.
    fn operation(
        &mut self,
        settling: &mut Settling,
        place: Place,
        operation: &Operation,
        histories: Formula,
    ) -> Result<(), Error> {
        if is_awaited(operation) {
            settling.pending.push(Go::Wait(place, histories));
        }
        match self.search.runs(operation) {
            Some(id) if self.search.needs(id) => {
                self.enter(settling, id, At::Within(place, 0), histories)?;
            }
            Some(id) => {
                self.silent(settling, place, histories)?;
                if self.search.program.controls[id].faults {
                    settling.pending.push(Go::Fault(place, histories));
                }
            }
            None if self.event(operation).is_some() => {
                settling
                    .pending
                    .push(Go::Hold(At::Before(place), histories));
            }
            None => self.silent(settling, place, histories)?,
        }
        Ok(())
    }

    /// The event of an operation that runs no body of the program, and whether
    /// it can fault.
    fn event(&self, operation: &Operation) -> Option<(PolicyEvent, bool)> {
        Some(match operation {
            Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) => {
                let faults = self.search.program.controls[*id].faults;
                (PolicyEvent::Control(*id), faults)
            }
            Operation::AwaitNext(_, member) => (PolicyEvent::Next(*member), false),
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => (PolicyEvent::Emit, false),
            _ => return None,
        })
    }

    /// What of an `await first` is no event: a `take` that completes, and the
    /// `cancelled` of one that has no operation of the host.
    fn taken(
        &mut self,
        settling: &mut Settling,
        place: Place,
        (site, operands): (usize, &[FirstOperand]),
        histories: Formula,
    ) -> Result<(), Error> {
        for operand in operands {
            if self.event(&operand.op_kind).is_none() {
                let atoms: Vec<Option<usize>> = self
                    .site(place, operand.site)
                    .into_iter()
                    .map(Some)
                    .collect();
                for (_, atom) in self.possible(place, &atoms)? {
                    let on = self.after(place, histories, Some(atom));
                    settling.pending.push(on);
                }
            }
        }
        if operands.iter().all(|operand| operand.host().is_none()) {
            let cancelled = self.site(place, site)[0];
            if self.can_be(place, cancelled)? {
                let on = self.after(place, histories, Some(cancelled));
                settling.pending.push(on);
            }
        }
        Ok(())
    }

    /// The body is at a place where the next event is due. A callee may also
    /// end there.
    fn hold(&mut self, settling: &mut Settling, at: At, histories: Formula) -> Result<(), Error> {
        let Some((body, state)) = self.machine_at(at) else {
            return Ok(());
        };
        let place = at.place();
        let ends = self.search.machines[&body].states[state].ends.clone();
        self.goes_on(settling, (body, place), &ends, histories)?;
        if ends.waits && self.is_awaited(place) {
            settling.pending.push(Go::Wait(place, histories));
        }
        Ok(())
    }

    /// The work of the boundary that a statement supervises.
    fn supervised(&self, place: Place) -> usize {
        let shape = self.shape(place);
        match &shape.code.bodies[place.block].statements[place.index].command {
            Command::Supervise { boundary, .. } => work_of(self.search.program, *boundary),
            _ => unreachable!("a `supervise`"),
        }
    }

    /// The body whose machine a place is in, and the state of it.
    fn machine_at(&self, at: At) -> Option<(usize, usize)> {
        Some(match at {
            At::Before(_) | At::Cancelled(..) => return None,
            At::Work(place, state) => (self.supervised(place), state),
            At::Contingency(place, state) => (self.supervised(place) + 1, state),
            At::Within(place, state) => {
                let shape = self.shape(place);
                let command = &shape.code.bodies[place.block].statements[place.index].command;
                let (Command::Capture { operation, .. }
                | Command::Decide {
                    op_kind: operation, ..
                }) = command
                else {
                    unreachable!("a statement that runs a control");
                };
                (self.search.runs(operation).expect("its body"), state)
            }
        })
    }

    /// The events that can be next at a place, each with what goes on after it.
    fn steps(&mut self, at: At, histories: Formula) -> Result<Vec<(Step, Vec<Go>)>, Error> {
        if let Some((body, state)) = self.machine_at(at) {
            let machine = &self.search.machines[&body];
            let to = |state: usize| match at {
                At::Within(place, _) => At::Within(place, state),
                At::Work(place, _) => At::Work(place, state),
                _ => At::Contingency(at.place(), state),
            };
            let steps = machine.states[state].steps.iter();
            return Ok(steps
                .map(|(&step, &next)| (step, vec![Go::Hold(to(next), histories)]))
                .collect());
        }
        let place = at.place();
        let shape = self.shape(place);
        let one = |event| ((event, With(0)), None);
        // Each event with the atom that it gives, but for a fault, and then
        // whether the task may wait after it.
        let (steps, waits): (Vec<(Step, Option<usize>)>, bool) =
            match &shape.code.bodies[place.block].statements[place.index].command {
                Command::Capture { operation, .. }
                | Command::Decide {
                    op_kind: operation, ..
                } => {
                    let atoms = self.alternatives(place);
                    let steps = self.completions(place, operation, &atoms)?;
                    (steps, matches!(operation, Operation::AwaitControl(_)))
                }
                Command::Spawn { control, .. } => (vec![one(PolicyEvent::Spawn(*control))], false),
                Command::Cancel { set } => {
                    let Type::Tasks(member, _) = shape.code.vars[*set].ty else {
                        unreachable!("`cancel` of a task set");
                    };
                    (vec![one(PolicyEvent::Cancel(member))], false)
                }
                Command::First { site, operands, .. } => {
                    let of_form = (self.site(place, *site)[0], operands.as_slice());
                    return self.steps_of_first(at, of_form, histories);
                }
                _ => unreachable!("a statement with an event"),
            };
        Ok(steps
            .into_iter()
            .map(|(step, atom)| {
                (
                    step,
                    self.completed(place, histories, (step.1, atom), waits),
                )
            })
            .collect())
    }

    /// What goes on after an operation that completed so. The host may complete
    /// one before the task has its turn, and then it still waits.
    fn completed(
        &mut self,
        place: Place,
        histories: Formula,
        (with, atom): (Completes, Option<usize>),
        waits: bool,
    ) -> Vec<Go> {
        let on = match with {
            With(_) => self.after(place, histories, atom),
            Fault => Go::Fault(place, histories),
        };
        let mut goes = vec![on];
        goes.extend(waits.then_some(Go::Wait(place, histories)));
        goes
    }

    /// The ways in which an operation completes, each with its atom.
    fn completions(
        &mut self,
        place: Place,
        operation: &Operation,
        atoms: &[Option<usize>],
    ) -> Result<Vec<(Step, Option<usize>)>, Error> {
        let (event, faults) = self.event(operation).expect("an operation with an event");
        let with = self.possible(place, atoms)?.into_iter();
        let with = with.map(|(alternative, atom)| ((event, With(alternative)), Some(atom)));
        Ok(with
            .chain(faults.then_some(((event, Fault), None)))
            .collect())
    }

    /// `await first`: one operand completes, or each operation of the host does
    /// with `cancelled`, one after the other.
    fn steps_of_first(
        &mut self,
        at: At,
        (cancelled, operands): (usize, &[FirstOperand]),
        histories: Formula,
    ) -> Result<Vec<(Step, Vec<Go>)>, Error> {
        let place = at.place();
        let mut steps = Vec::new();
        let done = match at {
            At::Cancelled(_, done) => done,
            _ => 0,
        };
        if done == 0 {
            for operand in operands {
                if self.event(&operand.op_kind).is_none() {
                    continue;
                }
                let count = operand.op_kind.contract(self.search.program).len();
                let atoms = atoms_of(&operand.arms, &self.site(place, operand.site), count);
                let waits = operand.host().is_some();
                for (step, atom) in self.completions(place, &operand.op_kind, &atoms)? {
                    let goes = self.completed(place, histories, (step.1, atom), waits);
                    steps.push((step, goes));
                }
            }
        }
        let hosts: Vec<ControlId> = operands.iter().filter_map(FirstOperand::host).collect();
        if let Some(&next) = hosts.get(done)
            && self.can_be(place, cancelled)?
        {
            let with = self.search.program.controls[next].cancelled();
            let event = PolicyEvent::Control(next);
            let goes = if done + 1 == hosts.len() {
                self.completed(place, histories, (With(with), Some(cancelled)), true)
            } else {
                vec![Go::Hold(At::Cancelled(place, done + 1), histories)]
            };
            steps.push(((event, With(with)), goes));
        }
        Ok(steps)
    }
}

/// What the check of a body left.
fn kept_of<'a>(search: &'a Search, shape: &Shape) -> &'a super::policies::Kept {
    &search.judge.kept[&shape.tables]
}

/// Whether the task waits for an operation.
fn is_awaited(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::AwaitControl(_) | Operation::AwaitNext(..) | Operation::AwaitTake { .. }
    )
}

/// The first statement of a body.
fn first(body: usize) -> Place {
    Place {
        body,
        block: 0,
        index: 0,
    }
}

/// The smallest machine with the same runs. Its states are in the order in which
/// they are reached.
fn minimized(machine: &Machine) -> Machine {
    let states = &machine.states;
    // States that differ in what they can do next, or in where that leads, are
    // told apart until no more are.
    let mut classes = vec![0; states.len()];
    let mut count = 1;
    loop {
        // By its class before, how it ends, and where each of its steps leads.
        type Told<'m> = (usize, &'m Ends, Vec<(Step, usize)>);
        let mut known: HashMap<Told, usize> = HashMap::new();
        let next: Vec<usize> = states
            .iter()
            .enumerate()
            .map(|(at, state)| {
                let steps = state.steps.iter();
                let steps = steps.map(|(&step, &to)| (step, classes[to])).collect();
                let new = known.len();
                *known
                    .entry((classes[at], &state.ends, steps))
                    .or_insert(new)
            })
            .collect();
        let found = known.len();
        classes = next;
        if found == count {
            break;
        }
        count = found;
    }
    let mut numbers = HashMap::from([(classes[0], 0)]);
    let mut reached = vec![0];
    let mut out = Vec::new();
    while let Some(&from) = reached.get(out.len()) {
        let steps = states[from].steps.iter();
        let steps = steps.map(|(&step, &to)| {
            let number = *numbers.entry(classes[to]).or_insert_with(|| {
                reached.push(to);
                reached.len() - 1
            });
            (step, number)
        });
        let steps = steps.collect();
        out.push(State {
            steps,
            ends: states[from].ends.clone(),
        });
    }
    Machine { states: out }
}
