//! The skeletons of the bodies of a program ([V6] of `docs/v2/facts.md`):
//! the question that the check of a policy answers, for its search and for
//! the kernel.

use super::policies::{Bodies, Kept};
use super::selector;
use crate::bdd;
use crate::facts::Solver;
use crate::skeleton::{Act, Around, Enters, Machine, MachineState, Operand, Skeleton, Step};
use crate::typed::{
    Alternative, Arm, BodyId, BoundaryId, BuiltinOp, Command, ControlBody, ControlId, FirstOperand,
    Operation, PolicyDef, PolicyEvent, Program, Type,
};
use std::collections::{BTreeMap, BTreeSet};

/// The bodies of the closed program, each by its number: a control by its
/// own, and after them the two bodies of each named boundary. A control has
/// none if it is extern, if it was refused by itself, or if it has callable
/// parameters, since nothing invokes it in the closed program.
pub(super) struct Skeletons {
    pub(super) bodies: BTreeMap<usize, Skeleton>,
    /// The statement of each step, by body and block.
    pub(super) places: BTreeMap<usize, Vec<Vec<usize>>>,
}

/// The number of the work of a named boundary. Its contingency follows it.
pub(super) fn work_of(program: &Program, boundary: BoundaryId) -> usize {
    program.controls.len() + 2 * boundary
}

impl Skeletons {
    /// Writes the skeletons of `program`, the closed program, in the diagrams
    /// of `solvers`.
    pub(super) fn of(
        program: &Program,
        templates: &[ControlId],
        boundary_may_fault: &[bool],
        bodies: &Bodies,
        kept: &BTreeMap<usize, Kept>,
        solvers: &mut [Solver],
    ) -> Self {
        let mut out = Self {
            bodies: BTreeMap::new(),
            places: BTreeMap::new(),
        };
        let mut write = |number, name: String, is_boundary, tables: usize, body| {
            let mut writer = Writer {
                program,
                boundary_may_fault,
                body,
                kept: &kept[&tables],
                solver: &mut solvers[tables],
            };
            let blocks = (0..body.bodies.len()).map(|block| writer.block(block));
            let (blocks, places) = blocks.unzip();
            let skeleton = Skeleton {
                name,
                tables,
                is_boundary,
                blocks,
            };
            out.bodies.insert(number, skeleton);
            out.places.insert(number, places);
        };
        for (id, control) in program.controls.iter().enumerate() {
            let template = templates[id];
            if let (Some(body), Some(tables)) = (&control.body, bodies.controls[template])
                && !control.takes_callable()
            {
                let name = program.controls[template].name.clone();
                write(id, name, false, tables, body);
            }
        }
        for (id, boundary) in program.boundaries.iter().enumerate() {
            let (number, tables) = (work_of(program, id), bodies.boundaries[id]);
            write(number, boundary.name.clone(), true, tables, &boundary.body);
            let name = format!("{} contingency", boundary.name);
            write(number + 1, name, true, tables + 1, &boundary.contingency);
        }
        out
    }
}

/// `policy`, as it is required of a control with this contract.
pub(super) fn machine(policy: &PolicyDef, contract: &[Alternative]) -> Machine {
    let states = policy.states.iter().map(|state| {
        let forbids = |with: &Alternative| state.no_exit || state.no_exit_with.contains(&with.name);
        let exits = contract.iter().enumerate();
        MachineState {
            name: state.name.clone(),
            lines: state
                .lines
                .iter()
                .map(|line| (line.event, line.rule.clone()))
                .collect(),
            no_exit: exits
                .filter(|(_, with)| forbids(with))
                .map(|(alternative, _)| alternative)
                .collect(),
        }
    });
    Machine {
        name: policy.name.clone(),
        is_behavior: policy.is_behavior,
        states: states.collect(),
    }
}

/// Writes the skeleton of one body.
struct Writer<'a> {
    program: &'a Program,
    boundary_may_fault: &'a [bool],
    body: &'a ControlBody,
    kept: &'a Kept,
    solver: &'a mut Solver,
}

impl Writer<'_> {
    /// The steps of a block, and the statement of each.
    fn block(&mut self, block: BodyId) -> (Vec<Step>, Vec<usize>) {
        let statements = self.body.bodies[block].statements.iter().enumerate();
        let mut steps = Vec::new();
        let mut places = Vec::new();
        for (index, statement) in statements {
            let Some(act) = self.act(&statement.command, (block, index)) else {
                continue;
            };
            let guard = selector(self.solver, &self.kept.site_atoms, &statement.selector);
            steps.push(Step {
                line: statement.line,
                guard,
                act,
            });
            places.push(index);
        }
        (steps, places)
    }

    /// What a statement does. Nothing, where no operation completes in it and
    /// the run goes on.
    fn act(&self, command: &Command, place: (BodyId, usize)) -> Option<Act> {
        Some(match command {
            Command::Bind { .. }
            | Command::Unpack { .. }
            | Command::Assign { .. }
            | Command::AssignPlace { .. }
            | Command::Oblige(_)
            | Command::Test { .. } => return None,
            Command::Capture { operation, .. } => {
                self.operation(operation, self.kept.capture_atoms[&place].clone(), place)
            }
            Command::Decide {
                site,
                op_kind,
                arms,
                ..
            } => {
                let atoms = atoms_of(arms, &self.kept.site_atoms[*site], arms.len());
                self.operation(op_kind, atoms.into_iter().flatten().collect(), place)
            }
            Command::Loop { body, .. } => Act::Loop {
                block: *body,
                inside: inside(self.body, self.kept, *body),
            },
            Command::Boundary {
                body, contingency, ..
            } => Act::Boundary {
                work: *body,
                contingency: *contingency,
            },
            Command::Supervise { boundary, .. } => {
                let work = work_of(self.program, *boundary);
                let is_async = self.program.boundaries[*boundary].is_async;
                Act::Supervise {
                    work,
                    contingency: work + 1,
                    faults: self.boundary_may_fault[*boundary],
                    around: is_async.then(|| around(self.kept, place)),
                }
            }
            Command::Again { body, .. } | Command::Recover { body } => Act::Again(*body),
            Command::Leave { .. } => Act::Leave,
            Command::Exit { alternative, .. } => Act::Exit(*alternative),
            Command::Fault { .. } | Command::Escalate => Act::Fault,
            Command::Terminate(_) => Act::End,
            Command::Impossible => Act::Never,
            Command::First { site, operands, .. } => Act::First {
                operands: operands.iter().map(|one| self.operand(one)).collect(),
                cancelled: self.kept.site_atoms[*site][0],
                around: around(self.kept, place),
            },
            Command::Spawn { control, .. } => Act::Spawn(self.control(*control)),
            // For a policy it is nothing: a task learns of it at an `await`
            // alone ([E-Cancel]).
            Command::Cancel { set } => match self.body.vars[*set].ty {
                Type::Tasks(member, _) => Act::Cancel(member),
                _ => unreachable!("`cancel` of a task set"),
            },
        })
    }

    /// An operand of `await first`. Its site lists every alternative but the
    /// `cancelled` that is the one of the form ([W18]).
    fn operand(&self, operand: &FirstOperand) -> Operand {
        let count = operand.op_kind.contract(self.program).len();
        let atoms = atoms_of(&operand.arms, &self.kept.site_atoms[operand.site], count);
        let (event, faults) = match operand.op_kind {
            Operation::AwaitControl(id) => (
                Some(PolicyEvent::Control(id)),
                self.program.controls[id].faults,
            ),
            Operation::AwaitNext(_, member) => (Some(PolicyEvent::Next(member)), false),
            _ => (None, false),
        };
        Operand {
            event,
            atoms,
            faults,
        }
    }

    /// A decision on an operation, or a capture of one, with the atom of each
    /// alternative of its contract.
    fn operation(&self, operation: &Operation, atoms: Vec<usize>, place: (BodyId, usize)) -> Act {
        let (enters, faults) = match operation {
            Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) => {
                (self.control(*id), self.program.controls[*id].faults)
            }
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => {
                let event = Some(PolicyEvent::Emit);
                (Enters { event, body: None }, false)
            }
            // For a policy what a member does is a step where it does it, and
            // its end is one where it ends.
            Operation::AwaitNext(_, member) => {
                let event = Some(PolicyEvent::Next(*member));
                (Enters { event, body: None }, false)
            }
            Operation::AwaitTake { .. }
            | Operation::Builtin { .. }
            | Operation::Outcome(_)
            | Operation::Variant { .. } => (Enters::default(), false),
            Operation::Parameter { .. } => {
                unreachable!("a parameter of control type in the closed program")
            }
        };
        match operation {
            Operation::AwaitControl(_) | Operation::AwaitNext(..) | Operation::AwaitTake { .. } => {
                Act::Await {
                    enters,
                    atoms,
                    faults,
                    around: around(self.kept, place),
                }
            }
            _ => Act::Run {
                enters,
                atoms,
                faults,
            },
        }
    }

    fn control(&self, id: ControlId) -> Enters {
        Enters {
            event: Some(PolicyEvent::Control(id)),
            body: self.program.controls[id].body.as_ref().map(|_| id),
        }
    }
}

/// The atom of each alternative of a contract. Those of a site are in the
/// order of its arms, and an alternative that has no arm has none.
pub(super) fn atoms_of(arms: &[Arm], of_arms: &[usize], count: usize) -> Vec<Option<usize>> {
    let mut atoms = vec![None; count];
    for (arm, atom) in arms.iter().zip(of_arms) {
        atoms[arm.alternative] = Some(*atom);
    }
    atoms
}

/// What the task sets say at a statement. One that no history reaches was
/// not looked at, and there everything is possible.
pub(super) fn around(kept: &Kept, place: (BodyId, usize)) -> Around {
    let known = kept.around.get(&place).copied();
    known.unwrap_or(Around {
        sets: bdd::TRUE,
        faults: bdd::TRUE,
    })
}

/// The history atoms of the statements in the body of a loop, and in the
/// blocks within it ([PL3]).
pub(super) fn inside(body: &ControlBody, kept: &Kept, target: BodyId) -> BTreeSet<usize> {
    let is_inside = |mut block: BodyId| {
        while block != target {
            match body.bodies[block].parent {
                Some(parent) => block = parent,
                None => return false,
            }
        }
        true
    };
    let sites = body.sites.iter().zip(&kept.site_atoms);
    let sites = sites.filter(|(site, _)| is_inside(site.body));
    let captures = kept.capture_atoms.iter();
    let captures = captures.filter(|(place, _)| is_inside(place.0));
    let atoms = sites.map(|(_, atoms)| atoms);
    let atoms = atoms.chain(captures.map(|(_, atoms)| atoms));
    atoms.flatten().copied().collect()
}
