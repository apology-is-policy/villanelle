//! The skeletons of the bodies of a program ([V6] of `docs/v2/facts.md`):
//! the question that the check of a policy answers, for its search and for
//! the kernel.

use super::policies::{Bodies, Kept};
use super::selector;
use crate::facts::Solver;
use crate::skeleton::{Act, Enters, Machine, MachineState, Skeleton, Step};
use crate::typed::{
    Alternative, BodyId, BoundaryId, BuiltinOp, Command, ControlBody, ControlId, Operation,
    PolicyDef, PolicyEvent, Program,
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
                self.operation(operation, self.kept.capture_atoms[&place].clone())
            }
            Command::Decide {
                site,
                op_kind,
                arms,
                ..
            } => {
                // The atoms of a site are in the order of its arms.
                let of_arms = &self.kept.site_atoms[*site];
                let mut atoms = of_arms.clone();
                for (arm, atom) in arms.iter().zip(of_arms) {
                    atoms[arm.alternative] = *atom;
                }
                self.operation(op_kind, atoms)
            }
            Command::Loop { body, .. } => Act::Loop {
                block: *body,
                inside: self.inside(*body),
            },
            Command::Boundary {
                body, contingency, ..
            } => Act::Boundary {
                work: *body,
                contingency: *contingency,
            },
            Command::Supervise { boundary, .. } => {
                let work = work_of(self.program, *boundary);
                if self.program.boundaries[*boundary].is_async {
                    return Some(Act::Task(vec![enters(work), enters(work + 1)]));
                }
                Act::Supervise {
                    work,
                    contingency: work + 1,
                    faults: self.boundary_may_fault[*boundary],
                }
            }
            Command::Again { body, .. } | Command::Recover { body } => Act::Again(*body),
            Command::Leave { .. } => Act::Leave,
            Command::Exit { alternative, .. } => Act::Exit(*alternative),
            Command::Fault { .. } | Command::Escalate => Act::Fault,
            Command::Terminate(_) => Act::End,
            Command::Impossible => Act::Never,
            Command::First { operands, .. } => {
                let operands = operands.iter();
                Act::Task(operands.map(|one| self.named(&one.op_kind)).collect())
            }
            Command::Spawn { control, .. } => Act::Task(vec![self.control(*control)]),
            Command::Cancel { .. } => Act::Task(Vec::new()),
        })
    }

    /// A decision on an operation, or a capture of one, with the atom of each
    /// alternative of its contract.
    fn operation(&self, operation: &Operation, atoms: Vec<usize>) -> Act {
        let faults = match operation {
            Operation::Control(id) => self.program.controls[*id].faults,
            Operation::Builtin { .. } | Operation::Outcome(_) | Operation::Variant { .. } => false,
            Operation::AwaitControl(_)
            | Operation::AwaitNext(..)
            | Operation::RunControl(_)
            | Operation::AwaitTake { .. } => return Act::Task(vec![self.named(operation)]),
            Operation::Parameter { .. } => {
                unreachable!("a parameter of control type in the closed program")
            }
        };
        Act::Run {
            enters: self.named(operation),
            atoms,
            faults,
        }
    }

    fn named(&self, operation: &Operation) -> Enters {
        match operation {
            Operation::Control(id)
            | Operation::AwaitControl(id)
            | Operation::RunControl(id)
            | Operation::AwaitNext(_, id) => self.control(*id),
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => Enters {
                event: Some(PolicyEvent::Emit),
                body: None,
            },
            _ => Enters::default(),
        }
    }

    fn control(&self, id: ControlId) -> Enters {
        Enters {
            event: Some(PolicyEvent::Control(id)),
            body: self.program.controls[id].body.as_ref().map(|_| id),
        }
    }

    /// The history atoms of the statements in the body of a loop, and in the
    /// blocks within it ([PL3]).
    fn inside(&self, target: BodyId) -> BTreeSet<usize> {
        let is_inside = |mut block: BodyId| {
            while block != target {
                match self.body.bodies[block].parent {
                    Some(parent) => block = parent,
                    None => return false,
                }
            }
            true
        };
        let sites = self.body.sites.iter().zip(&self.kept.site_atoms);
        let sites = sites.filter(|(site, _)| is_inside(site.body));
        let captures = self.kept.capture_atoms.iter();
        let captures = captures.filter(|(place, _)| is_inside(place.0));
        let atoms = sites.map(|(_, atoms)| atoms);
        let atoms = atoms.chain(captures.map(|(_, atoms)| atoms));
        atoms.flatten().copied().collect()
    }
}

fn enters(body: usize) -> Enters {
    Enters {
        event: None,
        body: Some(body),
    }
}
