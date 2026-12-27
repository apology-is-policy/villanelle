//! The phase 3 checker (`docs/v2/core.md`, section 7; `docs/v2/facts.md`).
//!
//! For each function, named boundary, and defined control of a
//! [`typed::Program`], [`check`] verifies:
//!
//! - **[K1] to [K8]** Live histories, structure `Ω`, loop post-iteration facts
//!   and coverage (`Θ ⊨ ¬Lₙ₊₁`, [K7]).
//! - **[N1] to [N5]** Conditional facts `Ψ`, SSA renaming on mutation and loop
//!   entry, and exact entailment. The checker gives the certificate of every
//!   yes to the kernel, with the goal it asked about, and accepts only what
//!   the kernel validates ([`crate::kernel::Kernel::validate`], [V1]).
//! - **[C2]** Decision acknowledgement (every alternative of the operation's
//!   contract is listed).
//! - **[O0] to [O6]** Ownership and availability (`D(x)` and `M(x)` on
//!   histories: operand order [O0], no double bind [O1], available at use [O2],
//!   move-on-consume and no partial/borrowed moves [O3], no discarded `must`
//!   temporaries [O3a], overwrite/component assignment rules [O4], scope-exit
//!   obligations [O5], outer names across loops [O6]).
//! - **[L1] to [L5], [L2a]** Second-class borrow and view loan checking (loan
//!   creation and inheritance across `&`/`&~`, `view struct`, `∈` contracts,
//!   and borrowed variant decisions [L1]; history-conditioned backward liveness
//!   [L2] and loop cross-iteration liveness [L2a]; place-overlap access
//!   conflicts and scope-end invalidations [L3]; outcome origin escape
//!   checking [L4]; view borrow aggregation [L5]).
//! - **[P1] to [P8]** Proof obligations: `⊢ φ` ([P1]), loop invariants at
//!   entry and `↑` ([P2]), preconditions of functions and controls ([P3]),
//!   contract exit conditions `⇐ φ` with `old(y)` ([P4]), arithmetic bounds,
//!   non-zero divisors, and vector index bounds ([P5]), unreachable `⊥` ([P6]),
//!   left-to-right and short-circuit order ([P7]), and function bodies ([P8]).
//! - **[F1] to [F6]** Fault permissions ([F1]), fault-releasable values at
//!   faulting statements ([F2]), effects within `uses` ([F3]), `assume ⊥`
//!   ([F4]), lexical boundaries ([F5]), and named boundaries ([F6]).

use crate::bdd::{self, Bdd, Formula};
use crate::certificate::{self, Asked};
use crate::facts::{
    AtomTerm, Certificate, Counterexample, Decision, LinearTerm, Shown, Solver, TermId,
};
use crate::int::Int;
use crate::kernel::{Kernel, Query, validate_policies};
use crate::skeleton::{Around, Policed};
use crate::terms::{FloatOp, OperationSymbol, ParameterSymbol};
use crate::typed::{
    Alternative, Arithmetic, Arm, BodyId, BorrowMode, BoundaryDef, BoundaryId, BuiltinOp, Callee,
    Choice, Command, Comparison, Control, ControlBody, ControlId, Expr, FIRST_ALTERNATIVES,
    FirstOperand, Function, FunctionId, IntType, Kind, LoopHead, Operation, OutcomeId, Place,
    PlaceStep, Program, Selector, SiteId, Statement, StructId, Type, VarId, VarRef,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

mod behaviors;
mod flows;
mod policies;
mod resources;
mod skeletons;

pub use behaviors::Behavior;

#[derive(Clone, Debug)]
pub struct Error {
    pub control: String,
    pub line: u32,
    pub clause: &'static str,
    pub message: String,
    pub counterexample: Option<Box<Counterexample>>,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}: {} [{}]",
            self.control, self.line, self.message, self.clause
        )?;
        if let Some(cex) = &self.counterexample {
            write!(formatter, " — {cex}")?;
        }
        Ok(())
    }
}

/// An entailment that the kernel has validated ([V1]).
#[derive(Clone, Debug)]
pub struct Proved {
    pub control: String,
    pub line: u32,
    /// The clause that asked.
    pub clause: &'static str,
    /// The position in [`CheckedProgram::bodies`] of the body whose lists
    /// the certificate names.
    pub body: usize,
    /// The negated goal, as the checker gave it to the search and to the
    /// kernel.
    pub goal: Formula,
    pub certificate: Certificate,
}

/// What the check of a program gathers: the entailments proved, each
/// validated by the kernel when it was proved, and the solver of every body
/// as it was at the end, which holds the lists that the certificates name.
#[derive(Default)]
pub struct Proofs {
    proved: Vec<Proved>,
    bodies: Vec<Solver>,
    /// The kernel for the body that is being checked.
    kernel: Kernel,
    /// Whether policies are checked after the bodies (section 7.9). A body
    /// then has a hidden history atom for each alternative of a capture
    /// ([PL1]).
    policed: bool,
    /// What the check of the policies reads of each body, by the position of
    /// its solver in `bodies`.
    kept: BTreeMap<usize, policies::Kept>,
    /// The position of a body whose check is over, while a question about it
    /// is asked again for a policy.
    asked: Option<usize>,
    /// The certificates of the policies that hold ([V6]).
    policies: Policed,
}

impl Proofs {
    fn with_policies(policed: bool) -> Self {
        Self {
            policed,
            ..Self::default()
        }
    }

    /// Has the kernel validate a certificate against the goal that the
    /// checker asked about, and records it.
    fn accept(
        &mut self,
        solver: &Solver,
        goal: Formula,
        control: &str,
        line: u32,
        clause: &'static str,
        certificate: Certificate,
    ) -> Result<(), String> {
        self.kernel.validate(&solver.query(goal), &certificate)?;
        self.proved.push(Proved {
            control: control.to_string(),
            line,
            clause,
            body: self.asked.unwrap_or(self.bodies.len()),
            goal,
            certificate,
        });
        Ok(())
    }

    /// Whether `negated` has no model under what the body states. A yes is
    /// validated by the kernel and recorded, as every entailment is ([V1]).
    /// The error says why there is no verdict.
    fn has_no_model(
        &mut self,
        solver: &mut Solver,
        negated: Formula,
        (control, line): (&str, u32),
        clause: &'static str,
        about: &str,
    ) -> Result<bool, Error> {
        let trouble = |clause, message| Error {
            control: control.to_string(),
            line,
            clause,
            message,
            counterexample: None,
        };
        self.state_bounds(solver, control, line)
            .map_err(|error| trouble("V1", kernel_message(&error)))?;
        match solver.decide_unreported(negated) {
            None | Some(Decision::Refuted(_)) => Ok(false),
            Some(Decision::Proved(certificate)) => self
                .accept(solver, negated, control, line, clause, certificate)
                .map(|()| true)
                .map_err(|error| trouble("V1", kernel_message(&error))),
            Some(Decision::Limit { steps }) => Err(trouble("J6", limit_message(steps, about))),
            Some(Decision::Fault(fault)) => Err(trouble("M1", fault_message(&fault, about))),
        }
    }

    /// Has the bounds proved that the names of the body have by now
    /// ([`Solver::next_bound`]), each from what was stated before it, and
    /// states them. One without a proof is left out, and the questions go on
    /// without it. The error is the kernel's.
    fn state_bounds(
        &mut self,
        solver: &mut Solver,
        control: &str,
        line: u32,
    ) -> Result<(), String> {
        while let Some((id, premise)) = solver.next_bound() {
            let goal = solver.bdd.not(premise);
            let Some(certificate) = solver.prove_bound(id, goal) else {
                debug_assert!(false, "{control}:{line}: a bound that is not proved");
                continue;
            };
            self.accept(solver, goal, control, line, "I1", certificate)?;
            solver.state_bound(id, premise);
        }
        Ok(())
    }

    /// Ends the check of a body. Its solver is kept for the certificates
    /// that name its lists, and the next body gets a kernel of its own.
    fn close_body(&mut self, solver: Solver) {
        self.bodies.push(solver);
        self.kernel = Kernel::new();
    }

    /// Forgets the body that was being checked when it was refused.
    fn drop_body(&mut self) {
        let checked = self.bodies.len();
        self.proved.retain(|proved| proved.body < checked);
        self.kernel = Kernel::new();
    }
}

#[derive(Clone, Debug)]
pub struct CheckedProgram {
    pub certificates: Vec<Proved>,
    /// The solver of each body that was checked, as it was at the end.
    pub bodies: Vec<Solver>,
    /// The certificate of each policy that is required of a control, or that a
    /// type of resource keeps. The entailments that it rests on are among
    /// `certificates`.
    pub policies: Policed,
    pub warnings: Vec<crate::surface::Warning>,
}

impl CheckedProgram {
    /// Validates every certificate again, with a kernel that has seen
    /// nothing of the check.
    pub fn revalidate(&self) -> Result<(), String> {
        let mut kernels: Vec<Kernel> = self.bodies.iter().map(|_| Kernel::new()).collect();
        for proved in &self.certificates {
            let query = self.bodies[proved.body].query(proved.goal);
            kernels[proved.body]
                .validate(&query, &proved.certificate)
                .map_err(|error| {
                    format!(
                        "{}:{} [{}]: {error}",
                        proved.control, proved.line, proved.clause
                    )
                })?;
        }
        let tables: Vec<Query> = self
            .bodies
            .iter()
            .map(|solver| solver.query(crate::bdd::TRUE))
            .collect();
        validate_policies(&self.policies, &tables, &mut kernels)
    }

    /// The number of certificates: one for each entailment, and one for each
    /// policy of a control or of a type of resource.
    pub fn count(&self) -> usize {
        self.certificates.len() + self.policies.count()
    }

    /// Proves from the definitions of the names each reading that took a
    /// component or a length from another term ([I1]), with a certificate
    /// that the kernel validates, and says how many there were.
    pub fn prove_readings(&self) -> Result<usize, String> {
        self.bodies.iter().map(Solver::prove_readings).sum()
    }

    /// Writes the certificates of every body in the text of [V5]
    /// ([`crate::certificate`]), without the line that begins a text.
    pub fn write_certificates(&self, out: &mut String) -> Result<(), String> {
        for (position, solver) in self.bodies.iter().enumerate() {
            let asked: Vec<Asked> = self
                .certificates
                .iter()
                .filter(|proved| proved.body == position)
                .map(|proved| Asked {
                    control: &proved.control,
                    line: proved.line,
                    clause: proved.clause,
                    goal: proved.goal,
                    certificate: &proved.certificate,
                })
                .collect();
            if !asked.is_empty() || self.policies.names(position) {
                let tables = solver.query(crate::bdd::TRUE);
                let policed = (&self.policies, position);
                certificate::write_body(out, &tables, &solver.history_names, &asked, policed)?;
            }
        }
        certificate::write_policies(out, &self.policies);
        Ok(())
    }

    /// The text of the certificates of the program.
    pub fn certificate_text(&self) -> Result<String, String> {
        let mut out = format!("{}\n", certificate::HEADER);
        self.write_certificates(&mut out)?;
        Ok(out)
    }
}

/// Whether `place` is the place of an opening `&~open(p)`: the contents of
/// a cell ([E-Open]).
fn opens(place: &Place) -> bool {
    place
        .steps
        .iter()
        .any(|step| matches!(step, PlaceStep::Open(_)))
}

/// [I7]: the contents of a cell where it is opened are a logical name of
/// their own, of which nothing is known. No term of the cell speaks of
/// them, and another task may have written them since the last opening.
fn translate_opening(solver: &mut Solver, contents: &Type) -> LinearTerm {
    let id = solver.fresh_var("_open".to_string(), None, false);
    solver.register_sort(id, contents);
    LinearTerm::var(id)
}

/// Checks every function, named boundary, and defined control of `program`,
/// and then the policies in force (section 7.9).
pub fn check(program: &Program) -> Result<CheckedProgram, Error> {
    let origins = &program.origins;
    let mut checked = check_named(program).map_err(|error| Error {
        control: origins.shown(&error.control),
        message: origins.shown_about(&error.message, &error.control),
        ..error
    })?;
    for warning in &mut checked.warnings {
        warning.message = origins.shown_about(&warning.message, &warning.control);
        warning.control = origins.shown(&warning.control);
    }
    Ok(checked)
}

/// [`check`], with the names of the core in what it says.
fn check_named(program: &Program) -> Result<CheckedProgram, Error> {
    let policed = program.has_policies_in_force();
    let mut certificates = Proofs::with_policies(policed);
    let Alone {
        boundary_may_fault,
        bodies,
        warnings,
    } = check_bodies(program, &mut certificates)?;
    if policed {
        for verdict in policies::check(program, &boundary_may_fault, &bodies, &mut certificates)? {
            verdict.1?;
        }
    }
    Ok(CheckedProgram {
        certificates: certificates.proved,
        bodies: certificates.bodies,
        policies: certificates.policies,
        warnings,
    })
}

/// The behavior of each of `controls` and of the members that are spawned under
/// one of them ([U33]), as the smallest machine that has its events. The bodies
/// are checked before that, and the policies are not. What is found is a guess
/// that [`check`] judges once the program has it.
pub fn behaviors(program: &Program, controls: &[ControlId]) -> Result<Vec<Behavior>, Error> {
    let mut certificates = Proofs::with_policies(true);
    let alone = check_bodies(program, &mut certificates)?;
    behaviors::of_controls(
        program,
        controls,
        &alone.boundary_may_fault,
        &alone.bodies,
        &mut certificates,
    )
}

/// The controls of `program` that a contract file has a contract for ([U33]),
/// but for the members under them.
pub fn contracted(program: &Program) -> Vec<ControlId> {
    behaviors::contracted(program)
}

/// What the check of each body by itself finds.
struct Alone {
    boundary_may_fault: Vec<bool>,
    /// Where the solver of each body is.
    bodies: policies::Bodies,
    warnings: Vec<crate::surface::Warning>,
}

/// Checks every function, named boundary and defined control by itself.
fn check_bodies(program: &Program, certificates: &mut Proofs) -> Result<Alone, Error> {
    let mut warnings = Vec::new();
    let mut bodies = policies::Bodies::of(program);
    for (id, function) in program.functions.iter().enumerate() {
        check_function(program, id, function, certificates)?;
    }
    let mut boundary_may_fault: Vec<bool> =
        program.boundaries.iter().map(|b| b.may_fault).collect();
    for (bid, boundary) in program.boundaries.iter().enumerate() {
        let may_fault = check_boundary(
            program,
            boundary,
            &boundary_may_fault,
            certificates,
            &mut warnings,
        )?;
        boundary_may_fault[bid] = may_fault;
        bodies.boundary(certificates);
    }
    for (id, control) in program.controls.iter().enumerate() {
        if control.body.is_some() {
            check_control(
                program,
                control,
                &boundary_may_fault,
                certificates,
                &mut warnings,
            )?;
            bodies.control(id, certificates);
        }
    }
    Ok(Alone {
        boundary_may_fault,
        bodies,
        warnings,
    })
}

/// The verdict on each defined control of `program`, in the order of the
/// program: `None` where the control is accepted, and the error where it is
/// refused. A control is checked against the signatures of the others
/// ([T5]), so one that is refused does not hide the next. The functions and
/// the named boundaries are checked first, as `check` does, and an error in
/// one of them is the error of the whole.
///
/// The verdict on a policy is one on the control that it is required of. None
/// is given where a body that the policy is checked in is refused by itself.
pub fn check_each(program: &Program) -> Result<Vec<(String, Option<Error>)>, Error> {
    let policed = program.has_policies_in_force();
    let mut certificates = Proofs::with_policies(policed);
    let mut warnings = Vec::new();
    let mut bodies = policies::Bodies::of(program);
    for (id, function) in program.functions.iter().enumerate() {
        check_function(program, id, function, &mut certificates)?;
    }
    let mut boundary_may_fault: Vec<bool> =
        program.boundaries.iter().map(|b| b.may_fault).collect();
    for (bid, boundary) in program.boundaries.iter().enumerate() {
        let may_fault = check_boundary(
            program,
            boundary,
            &boundary_may_fault,
            &mut certificates,
            &mut warnings,
        )?;
        boundary_may_fault[bid] = may_fault;
        bodies.boundary(&certificates);
    }
    let mut verdicts: Vec<Option<Error>> = vec![None; program.controls.len()];
    for (id, control) in program.controls.iter().enumerate() {
        if control.body.is_some() {
            if !policed {
                // Nothing asks about the bodies before this one again.
                certificates = Proofs::default();
            }
            let verdict = check_control(
                program,
                control,
                &boundary_may_fault,
                &mut certificates,
                &mut warnings,
            );
            match verdict {
                Ok(()) => bodies.control(id, &certificates),
                Err(error) => {
                    certificates.drop_body();
                    verdicts[id] = Some(error);
                }
            }
        }
    }
    if policed {
        for (id, verdict) in
            policies::check(program, &boundary_may_fault, &bodies, &mut certificates)?
        {
            if let (None, Err(error)) = (&verdicts[id], verdict) {
                verdicts[id] = Some(error);
            }
        }
    }
    let controls = program.controls.iter().zip(verdicts);
    Ok(controls
        .filter(|(control, _)| control.body.is_some())
        .map(|(control, verdict)| (control.name.clone(), verdict))
        .collect())
}

#[derive(Clone)]
struct Env {
    locals: BTreeMap<VarId, LinearTerm>,
    parameters: Vec<LinearTerm>,
    old_parameters: Vec<LinearTerm>,
    fields: Vec<LinearTerm>,
    constants: BTreeMap<VarId, Int>,
    /// What each callable parameter of the control whose names these are
    /// stands for, by the index of the parameter ([I8]); nothing for
    /// another parameter.
    callables: Vec<Option<Given>>,
}

/// What a callable parameter ([W14]) stands for where a formula or a body
/// that calls it is read ([I8], [I10]).
#[derive(Clone, Debug)]
enum Given {
    /// The parameter of this index of the control being checked: its calls
    /// are its symbol, and a decision on it one on a pure operation whose
    /// answer is not known ([S5], [I10]).
    Symbol(usize),
    /// A named function, whose body a call denotes ([I8]).
    Function(FunctionId),
    /// A lambda, whose body a call denotes, with the terms of the names it
    /// captures at the statement of the call ([I8]).
    Lambda(FunctionId, Vec<LinearTerm>),
    /// A named control ([I10]).
    Control(ControlId),
    /// An operand that is not seen: a captured outcome that arrived as a
    /// parameter or a payload ([I12]). A call of it is a fresh name each
    /// time, of which nothing is known.
    Unknown,
}

impl Given {
    /// The term that stands for the operand among the arguments of the
    /// symbols of a pure control with callable parameters ([I10]): one
    /// integer for each named function, lambda, named control and
    /// parameter passed on, and none for two of them.
    fn key(&self) -> LinearTerm {
        let (index, kind) = match self {
            Given::Function(id) => (*id, 0),
            Given::Lambda(id, _) => (*id, 1),
            Given::Control(id) => (*id, 2),
            Given::Symbol(index) => (*index, 3),
            Given::Unknown => {
                unreachable!("an operand that is not seen is no argument of a decision")
            }
        };
        LinearTerm::constant(Int::from_u64(index as u64 * 4 + kind))
    }

    /// The terms that a lambda captured, which follow the operands among
    /// the arguments of the symbols of a pure control ([I10]).
    fn captured(&self) -> &[LinearTerm] {
        match self {
            Given::Lambda(_, captures) => captures,
            _ => &[],
        }
    }
}

/// The index of the callable parameter that `var` names: in a body the
/// parameters are its first names ([W14]).
fn parameter_index(var: &VarRef) -> usize {
    match var {
        VarRef::Local(index) | VarRef::Parameter(index) => *index,
        VarRef::Field(_) => unreachable!("no payload field has a callable type ([W14])"),
    }
}

/// What each parameter of `callee` stands for, where it is invoked with
/// the operands `arguments` in the names `env`: a callable parameter is
/// given its operand ([I8]); another parameter nothing.
fn given_operands(
    program: &Program,
    solver: &mut Solver,
    callee: ControlId,
    arguments: &[Expr],
    env: &Env,
) -> Vec<Option<Given>> {
    let parameters = &program.controls[callee].parameters;
    parameters
        .iter()
        .zip(arguments)
        .map(|(parameter, argument)| {
            if !matches!(parameter.ty, Type::Callable(_)) {
                return None;
            }
            Some(match argument {
                Expr::Lambda(function, captures, _) => Given::Lambda(
                    *function,
                    captures
                        .iter()
                        .map(|capture| translate_term(program, solver, capture, env))
                        .collect(),
                ),
                Expr::Callee(Callee::Function(function), _) => Given::Function(*function),
                Expr::Callee(Callee::Control(control), _) => Given::Control(*control),
                Expr::Var(var, _) => env.callables[parameter_index(var)]
                    .clone()
                    .expect("a callable parameter passed on stands for its operand"),
                other => unreachable!("an operand for a callable parameter: {other:?}"),
            })
        })
        .collect()
}

/// Nothing known of the operands of the callable parameters of `control`,
/// where its condition is read without them ([I12], [TK6]).
fn unknown_callables(program: &Program, control: Option<ControlId>) -> Vec<Option<Given>> {
    control.map_or_else(Vec::new, |control| {
        program.controls[control]
            .parameters
            .iter()
            .map(|parameter| matches!(parameter.ty, Type::Callable(_)).then_some(Given::Unknown))
            .collect()
    })
}

/// What a call `x(ē)` of a callable parameter denotes ([I8]).
enum Applied {
    /// The body of the function or lambda given, with the arguments `ē` for
    /// its parameters, to be read in the names given.
    Body(Box<(Expr, Env)>),
    /// The symbol of a parameter of the control being checked.
    Symbol(usize),
    /// Nothing known.
    Unknown,
}

/// What `var(arguments)` denotes in the names `env` ([I8]). The body of a
/// lambda reads the names it captures as the parameters after those of
/// `env`, which have the terms of the names at the call.
fn applied(program: &Program, var: &VarRef, arguments: &[Expr], env: &Env) -> Applied {
    let index = parameter_index(var);
    let given = env
        .callables
        .get(index)
        .cloned()
        .flatten()
        .expect("a called parameter stands for its operand");
    match given {
        Given::Symbol(index) => Applied::Symbol(index),
        Given::Unknown => Applied::Unknown,
        Given::Function(function) => Applied::Body(Box::new((
            subst_parameters(&program.functions[function].body, arguments),
            env.clone(),
        ))),
        Given::Lambda(function, captures) => {
            let lambda = &program.functions[function];
            let own = lambda.lambda.expect("a lambda");
            let mut env = env.clone();
            let base = env.parameters.len();
            let mut substituted = arguments.to_vec();
            // A lambda's body names no `old` ([W15]).
            for (k, capture) in captures.into_iter().enumerate() {
                env.parameters.push(capture);
                substituted.push(Expr::Var(
                    VarRef::Parameter(base + k),
                    lambda.parameters[own + k].ty.clone(),
                ));
            }
            Applied::Body(Box::new((
                subst_parameters(&lambda.body, &substituted),
                env,
            )))
        }
        Given::Control(_) => unreachable!("a parameter of control type is decided, not called"),
    }
}

impl Env {
    fn lookup(&self, var: VarRef) -> LinearTerm {
        match var {
            VarRef::Local(id) => self
                .locals
                .get(&id)
                .cloned()
                .unwrap_or_else(|| LinearTerm::from_i128(0)),
            VarRef::Parameter(idx) => self
                .parameters
                .get(idx)
                .cloned()
                .unwrap_or_else(|| LinearTerm::from_i128(0)),
            VarRef::Field(idx) => self
                .fields
                .get(idx)
                .cloned()
                .unwrap_or_else(|| LinearTerm::from_i128(0)),
        }
    }

    fn lookup_old(&self, idx: usize) -> LinearTerm {
        self.old_parameters
            .get(idx)
            .cloned()
            .unwrap_or_else(|| LinearTerm::from_i128(0))
    }
}

fn subst_place(place: &Place, args: &[Expr]) -> Place {
    Place {
        root: place.root,
        root_ty: place.root_ty.clone(),
        steps: place
            .steps
            .iter()
            .map(|step| match step {
                PlaceStep::Open(ty) => PlaceStep::Open(ty.clone()),
                PlaceStep::Field(sid, fidx, ty) => PlaceStep::Field(*sid, *fidx, ty.clone()),
                PlaceStep::Index(idx, ty) => {
                    PlaceStep::Index(subst_parameters(idx, args), ty.clone())
                }
                PlaceStep::Range(from, to, ty) => PlaceStep::Range(
                    subst_parameters(from, args),
                    subst_parameters(to, args),
                    ty.clone(),
                ),
                PlaceStep::Unbox(ty) => PlaceStep::Unbox(ty.clone()),
                PlaceStep::Bytes => PlaceStep::Bytes,
            })
            .collect(),
        ty: place.ty.clone(),
    }
}

fn unfold_place(program: &Program, place: &Place) -> Place {
    Place {
        root: place.root,
        root_ty: place.root_ty.clone(),
        steps: place
            .steps
            .iter()
            .map(|step| match step {
                PlaceStep::Open(ty) => PlaceStep::Open(ty.clone()),
                PlaceStep::Field(sid, fidx, ty) => PlaceStep::Field(*sid, *fidx, ty.clone()),
                PlaceStep::Index(idx, ty) => {
                    PlaceStep::Index(unfold_functions(program, idx), ty.clone())
                }
                PlaceStep::Range(from, to, ty) => PlaceStep::Range(
                    unfold_functions(program, from),
                    unfold_functions(program, to),
                    ty.clone(),
                ),
                PlaceStep::Unbox(ty) => PlaceStep::Unbox(ty.clone()),
                PlaceStep::Bytes => PlaceStep::Bytes,
            })
            .collect(),
        ty: place.ty.clone(),
    }
}

/// Unfolds non-recursive function calls in `expr` ([I8]). A call of a
/// callable parameter stays, with its arguments unfolded: what it denotes
/// depends on the names it is read in ([`applied`]).
fn unfold_functions(program: &Program, expr: &Expr) -> Expr {
    match expr {
        Expr::Cell(inner, ty) => Expr::Cell(Box::new(unfold_functions(program, inner)), ty.clone()),
        Expr::Contents(inner, ty) => {
            Expr::Contents(Box::new(unfold_functions(program, inner)), ty.clone())
        }
        Expr::Apply(var, arguments, ty) => Expr::Apply(
            *var,
            arguments
                .iter()
                .map(|a| unfold_functions(program, a))
                .collect(),
            ty.clone(),
        ),
        Expr::Lambda(..) | Expr::Callee(..) => expr.clone(),
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Var(_, _)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax => expr.clone(),
        Expr::Move(inner, ty) => Expr::Move(Box::new(unfold_functions(program, inner)), ty.clone()),
        Expr::Borrow(mode, place, ty) => {
            Expr::Borrow(*mode, unfold_place(program, place), ty.clone())
        }
        Expr::Field(base, sid, fidx, ty) => Expr::Field(
            Box::new(unfold_functions(program, base)),
            *sid,
            *fidx,
            ty.clone(),
        ),
        Expr::Index(base, idx, ty) => Expr::Index(
            Box::new(unfold_functions(program, base)),
            Box::new(unfold_functions(program, idx)),
            ty.clone(),
        ),
        Expr::Struct(sid, args, ty) => Expr::Struct(
            *sid,
            args.iter().map(|a| unfold_functions(program, a)).collect(),
            ty.clone(),
        ),
        Expr::Variant(vid, cidx, args, ty) => Expr::Variant(
            *vid,
            *cidx,
            args.iter().map(|a| unfold_functions(program, a)).collect(),
            ty.clone(),
        ),
        Expr::Vector(args, ty) => Expr::Vector(
            args.iter().map(|a| unfold_functions(program, a)).collect(),
            ty.clone(),
        ),
        Expr::Len(inner) => Expr::Len(Box::new(unfold_functions(program, inner))),
        Expr::Box(inner, ty) => Expr::Box(Box::new(unfold_functions(program, inner)), ty.clone()),
        Expr::Unbox(inner, ty) => {
            Expr::Unbox(Box::new(unfold_functions(program, inner)), ty.clone())
        }
        Expr::Clone(inner, ty) => {
            Expr::Clone(Box::new(unfold_functions(program, inner)), ty.clone())
        }
        Expr::TextJoin(parts) => {
            Expr::TextJoin(parts.iter().map(|p| unfold_functions(program, p)).collect())
        }
        Expr::Trim(inner) => Expr::Trim(Box::new(unfold_functions(program, inner))),
        Expr::ScalarBoundary(text, index) => Expr::ScalarBoundary(
            Box::new(unfold_functions(program, text)),
            Box::new(unfold_functions(program, index)),
        ),
        Expr::Negate(inner, ty) => Expr::Negate(Box::new(unfold_functions(program, inner)), *ty),
        Expr::Convert(inner, ty) => Expr::Convert(Box::new(unfold_functions(program, inner)), *ty),
        Expr::FloatNegate(inner, ty) => {
            Expr::FloatNegate(Box::new(unfold_functions(program, inner)), *ty)
        }
        Expr::ToFloat(inner, ty) => Expr::ToFloat(Box::new(unfold_functions(program, inner)), *ty),
        Expr::FloatArithmetic(op, l, r, ty) => Expr::FloatArithmetic(
            *op,
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
            *ty,
        ),
        Expr::Not(inner) => Expr::Not(Box::new(unfold_functions(program, inner))),
        Expr::Arithmetic(op, l, r, ty) => Expr::Arithmetic(
            *op,
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
            *ty,
        ),
        Expr::Total(overflow, op, l, r, ty) => Expr::Total(
            *overflow,
            *op,
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
            *ty,
        ),
        Expr::Compare(cmp, l, r) => Expr::Compare(
            *cmp,
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
        ),
        Expr::And(l, r) => Expr::And(
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
        ),
        Expr::Or(l, r) => Expr::Or(
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
        ),
        Expr::Cond(choice, c, l, r, ty) => Expr::Cond(
            *choice,
            Box::new(unfold_functions(program, c)),
            Box::new(unfold_functions(program, l)),
            Box::new(unfold_functions(program, r)),
            ty.clone(),
        ),
        Expr::Call(fn_id, args, _) => {
            let unfolded_args: Vec<Expr> =
                args.iter().map(|a| unfold_functions(program, a)).collect();
            let body = subst_parameters(&program.functions[*fn_id].body, &unfolded_args);
            unfold_functions(program, &body)
        }
    }
}

fn subst_parameters(expr: &Expr, args: &[Expr]) -> Expr {
    match expr {
        Expr::Cell(inner, ty) => Expr::Cell(Box::new(subst_parameters(inner, args)), ty.clone()),
        Expr::Contents(inner, ty) => {
            Expr::Contents(Box::new(subst_parameters(inner, args)), ty.clone())
        }
        Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => {
            unreachable!("the body of a function or a lambda holds no callable ([W14], [W15])")
        }
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax => expr.clone(),
        Expr::Var(VarRef::Parameter(idx), _) => args[*idx].clone(),
        Expr::Var(_, _) => expr.clone(),
        Expr::Move(inner, ty) => Expr::Move(Box::new(subst_parameters(inner, args)), ty.clone()),
        Expr::Borrow(mode, place, ty) => Expr::Borrow(*mode, subst_place(place, args), ty.clone()),
        Expr::Field(base, sid, fidx, ty) => Expr::Field(
            Box::new(subst_parameters(base, args)),
            *sid,
            *fidx,
            ty.clone(),
        ),
        Expr::Index(base, idx, ty) => Expr::Index(
            Box::new(subst_parameters(base, args)),
            Box::new(subst_parameters(idx, args)),
            ty.clone(),
        ),
        Expr::Struct(sid, items, ty) => Expr::Struct(
            *sid,
            items.iter().map(|a| subst_parameters(a, args)).collect(),
            ty.clone(),
        ),
        Expr::Variant(vid, cidx, items, ty) => Expr::Variant(
            *vid,
            *cidx,
            items.iter().map(|a| subst_parameters(a, args)).collect(),
            ty.clone(),
        ),
        Expr::Vector(items, ty) => Expr::Vector(
            items.iter().map(|a| subst_parameters(a, args)).collect(),
            ty.clone(),
        ),
        Expr::Len(inner) => Expr::Len(Box::new(subst_parameters(inner, args))),
        Expr::Clone(inner, ty) => Expr::Clone(Box::new(subst_parameters(inner, args)), ty.clone()),
        Expr::Box(inner, ty) => Expr::Box(Box::new(subst_parameters(inner, args)), ty.clone()),
        Expr::Unbox(inner, ty) => Expr::Unbox(Box::new(subst_parameters(inner, args)), ty.clone()),
        Expr::TextJoin(parts) => {
            Expr::TextJoin(parts.iter().map(|p| subst_parameters(p, args)).collect())
        }
        Expr::Trim(inner) => Expr::Trim(Box::new(subst_parameters(inner, args))),
        Expr::ScalarBoundary(text, index) => Expr::ScalarBoundary(
            Box::new(subst_parameters(text, args)),
            Box::new(subst_parameters(index, args)),
        ),
        Expr::Negate(inner, ty) => Expr::Negate(Box::new(subst_parameters(inner, args)), *ty),
        Expr::Convert(inner, ty) => Expr::Convert(Box::new(subst_parameters(inner, args)), *ty),
        Expr::FloatNegate(inner, ty) => {
            Expr::FloatNegate(Box::new(subst_parameters(inner, args)), *ty)
        }
        Expr::ToFloat(inner, ty) => Expr::ToFloat(Box::new(subst_parameters(inner, args)), *ty),
        Expr::FloatArithmetic(op, l, r, ty) => Expr::FloatArithmetic(
            *op,
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
            *ty,
        ),
        Expr::Not(inner) => Expr::Not(Box::new(subst_parameters(inner, args))),
        Expr::Arithmetic(op, l, r, ty) => Expr::Arithmetic(
            *op,
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
            *ty,
        ),
        Expr::Total(overflow, op, l, r, ty) => Expr::Total(
            *overflow,
            *op,
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
            *ty,
        ),
        Expr::Compare(cmp, l, r) => Expr::Compare(
            *cmp,
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
        ),
        Expr::And(l, r) => Expr::And(
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
        ),
        Expr::Or(l, r) => Expr::Or(
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
        ),
        Expr::Cond(choice, c, l, r, ty) => Expr::Cond(
            *choice,
            Box::new(subst_parameters(c, args)),
            Box::new(subst_parameters(l, args)),
            Box::new(subst_parameters(r, args)),
            ty.clone(),
        ),
        Expr::Call(id, call_args, ty) => Expr::Call(
            *id,
            call_args
                .iter()
                .map(|a| subst_parameters(a, args))
                .collect(),
            ty.clone(),
        ),
    }
}

/// Evaluates a constant integer expression ([I3]).
fn eval_const(program: &Program, expr: &Expr, constants: &BTreeMap<VarId, Int>) -> Option<Int> {
    let unfolded = unfold_functions(program, expr);
    eval_const_unfolded(&unfolded, constants)
}

fn eval_const_unfolded(expr: &Expr, constants: &BTreeMap<VarId, Int>) -> Option<Int> {
    match expr {
        Expr::Integer(n, _) => Some(n.clone()),
        Expr::Var(VarRef::Local(id), _) => constants.get(id).cloned(),
        Expr::Negate(inner, _) => Some(eval_const_unfolded(inner, constants)?.negate()),
        // [I3]: a conversion of a constant expression is constant, and it is
        // the same integer ([I6]); [P5] asks that it fits.
        Expr::Convert(inner, _) => eval_const_unfolded(inner, constants),
        Expr::Arithmetic(op, l, r, _) => {
            let a = eval_const_unfolded(l, constants)?;
            let b = eval_const_unfolded(r, constants)?;
            match op {
                Arithmetic::Add => Some(a.plus(&b)),
                Arithmetic::Subtract => Some(a.minus(&b)),
                Arithmetic::Multiply => Some(a.times(&b)),
                Arithmetic::Divide => Some(a.divide(&b)?.0),
                Arithmetic::Remainder => Some(a.divide(&b)?.1),
            }
        }
        _ => None,
    }
}

fn int_bounds_for_type(ty: &Type) -> (Option<Int>, Option<Int>) {
    match ty.deref_type() {
        Type::Int(IntType::Usize) => (Some(Int::zero()), None),
        Type::Int(int_ty) => {
            let (lo, hi) = int_ty.literal_bounds();
            (Some(lo), Some(hi))
        }
        _ => (None, None),
    }
}

/// Whether an expression denotes a place: a name, or a component of one.
fn is_place(expr: &Expr) -> bool {
    match expr {
        Expr::Var(_, _) | Expr::Old(_, _) | Expr::Borrow(_, _, _) => true,
        Expr::Field(base, _, _, _) | Expr::Index(base, _, _) => is_place(base),
        Expr::Move(inner, _) | Expr::Clone(inner, _) | Expr::Unbox(inner, _) => is_place(inner),
        _ => false,
    }
}

/// Computes the declared interval `[low, high]` of an unfolded integer
/// expression for `[A9]`.
fn interval_unfolded(expr: &Expr, constants: &BTreeMap<VarId, Int>) -> (Option<Int>, Option<Int>) {
    if let Some(c) = eval_const_unfolded(expr, constants) {
        return (Some(c.clone()), Some(c));
    }
    match expr {
        Expr::Integer(n, _) => (Some(n.clone()), Some(n.clone())),
        Expr::Var(_, ty) | Expr::Old(_, ty) => int_bounds_for_type(ty),
        Expr::Move(inner, _) | Expr::Clone(inner, _) => interval_unfolded(inner, constants),
        Expr::Borrow(_, place, _) => int_bounds_for_type(&place.ty),
        Expr::Len(_) | Expr::Count(_) => (Some(Int::zero()), None),
        // [A2].
        Expr::UsizeMax => (
            Some(Int::power_of_two(32).minus(&Int::from_u64(1))),
            Some(Int::power_of_two(64).minus(&Int::from_u64(1))),
        ),
        // The declared interval of a component belongs to a place. Read out
        // of a constructor, at any depth, a component is the term that was
        // written there, and a formula does not hold that term to the range
        // of the field's type.
        Expr::Field(base, _, _, ty) | Expr::Index(base, _, ty) => {
            if is_place(base) {
                int_bounds_for_type(ty)
            } else {
                (None, None)
            }
        }
        Expr::Negate(inner, _) => {
            let (lo, hi) = interval_unfolded(inner, constants);
            (hi.map(|h| h.negate()), lo.map(|l| l.negate()))
        }
        // [A9]: a conversion of `s` has the interval of `s`.
        Expr::Convert(inner, _) => interval_unfolded(inner, constants),
        Expr::Arithmetic(Arithmetic::Add, l, r, _) => {
            let (l1, h1) = interval_unfolded(l, constants);
            let (l2, h2) = interval_unfolded(r, constants);
            (
                l1.zip(l2).map(|(a, b)| a.plus(&b)),
                h1.zip(h2).map(|(a, b)| a.plus(&b)),
            )
        }
        Expr::Arithmetic(Arithmetic::Subtract, l, r, _) => {
            let (l1, h1) = interval_unfolded(l, constants);
            let (l2, h2) = interval_unfolded(r, constants);
            (
                l1.zip(h2).map(|(a, b)| a.minus(&b)),
                h1.zip(l2).map(|(a, b)| a.minus(&b)),
            )
        }
        Expr::Arithmetic(Arithmetic::Multiply, l, r, _) => {
            // A multiple by a literal keeps the ends that its operand has.
            let multiple = |factor: Int, operand: &Expr| {
                let (low, high) = interval_unfolded(operand, constants);
                let low = low.map(|end| end.times(&factor));
                let high = high.map(|end| end.times(&factor));
                if factor.is_zero() {
                    (Some(Int::zero()), Some(Int::zero()))
                } else if factor.is_negative() {
                    (high, low)
                } else {
                    (low, high)
                }
            };
            if let Some(factor) = eval_const_unfolded(l, constants) {
                return multiple(factor, r);
            }
            if let Some(factor) = eval_const_unfolded(r, constants) {
                return multiple(factor, l);
            }
            let (l1, h1) = interval_unfolded(l, constants);
            let (l2, h2) = interval_unfolded(r, constants);
            if let (Some(a), Some(big_a), Some(b), Some(big_b)) = (l1, h1, l2, h2) {
                let p1 = a.times(&b);
                let p2 = a.times(&big_b);
                let p3 = big_a.times(&b);
                let p4 = big_a.times(&big_b);
                let min = p1.clone().min(p2.clone()).min(p3.clone()).min(p4.clone());
                let max = p1.max(p2).max(p3).max(p4);
                (Some(min), Some(max))
            } else {
                (None, None)
            }
        }
        Expr::Arithmetic(Arithmetic::Divide, l, r, _) => {
            if let Some(k) = eval_const_unfolded(r, constants)
                && !k.is_zero()
            {
                let (l1, h1) = interval_unfolded(l, constants);
                if !k.is_negative() {
                    (
                        l1.map(|a| a.divide(&k).unwrap().0),
                        h1.map(|b| b.divide(&k).unwrap().0),
                    )
                } else {
                    (
                        h1.map(|b| b.divide(&k).unwrap().0),
                        l1.map(|a| a.divide(&k).unwrap().0),
                    )
                }
            } else {
                (None, None)
            }
        }
        Expr::Arithmetic(Arithmetic::Remainder, l, r, _) => {
            if let Some(k) = eval_const_unfolded(r, constants)
                && !k.is_zero()
            {
                let (l1, h1) = interval_unfolded(l, constants);
                let abs_k = if k.is_negative() { k.negate() } else { k };
                let max_rem = abs_k.minus(&Int::from_u64(1));
                let lo = if l1.as_ref().is_some_and(|a| !a.is_negative()) {
                    Int::zero()
                } else {
                    max_rem.negate()
                };
                let hi = if h1.as_ref().is_some_and(|b| *b <= Int::zero()) {
                    Int::zero()
                } else {
                    max_rem
                };
                (Some(lo), Some(hi))
            } else {
                (None, None)
            }
        }
        _ => (None, None),
    }
}

fn int_and_bool_info(ty: &Type) -> (Option<IntType>, bool) {
    match ty.deref_type() {
        Type::Int(it) => (Some(*it), false),
        Type::Bool => (None, true),
        _ => (None, false),
    }
}

fn translate_field_term(
    solver: &mut Solver,
    base: LinearTerm,
    sid: StructId,
    fidx: usize,
    fty: &Type,
) -> LinearTerm {
    if let Some(bid) = base.as_var()
        && let AtomTerm::StructCtor(c_sid, fields) = &solver.terms[bid]
        && *c_sid == sid
        && fidx < fields.len()
    {
        return fields[fidx].clone();
    }
    let term = solver.read_field(&base, (sid, fidx), fty);
    solver.instantiate_all();
    term
}

/// The field term of `base` itself, for the comparison of two structs by
/// their fields ([A4]).
fn own_field_term(solver: &mut Solver, base: LinearTerm, sid: StructId, fidx: usize, fty: &Type) {
    let (int_ty, is_bool) = int_and_bool_info(fty);
    let is_value_term = solver.is_value_term_linear(&base);
    let id = solver.intern_term(AtomTerm::Field {
        base,
        struct_id: sid,
        field_idx: fidx,
        int_ty,
        is_bool,
        is_value_term,
    });
    solver.register_sort(id, fty.deref_type());
    solver.instantiate_all();
}

fn translate_index_term(
    solver: &mut Solver,
    base: LinearTerm,
    index: LinearTerm,
    ety: &Type,
) -> LinearTerm {
    let (int_ty, is_bool) = int_and_bool_info(ety);
    let is_value_term = solver.is_value_term_linear(&base);
    let id = solver.intern_term(AtomTerm::Index {
        base,
        index,
        int_ty,
        is_bool,
        is_value_term,
    });
    solver.register_sort(id, ety.deref_type());
    solver.instantiate_all();
    LinearTerm::var(id)
}

fn translate_place(program: &Program, solver: &mut Solver, place: &Place, env: &Env) -> LinearTerm {
    let mut cur = env.lookup(VarRef::Local(place.root));
    for step in &place.steps {
        match step {
            PlaceStep::Open(contents) => cur = translate_opening(solver, contents),
            PlaceStep::Field(sid, fidx, fty) => {
                cur = translate_field_term(solver, cur, *sid, *fidx, fty);
            }
            // A box is a term of what it holds ([E-Box]).
            PlaceStep::Unbox(_) => {}
            PlaceStep::Index(idx_expr, ety) => {
                let idx_term = translate_term(program, solver, idx_expr, env);
                cur = translate_index_term(solver, cur, idx_term, ety);
            }
            PlaceStep::Range(from, to, ety) => {
                let from = translate_term(program, solver, from, env);
                let to = translate_term(program, solver, to, env);
                cur = translate_slice_term(solver, cur, from, to, ety);
            }
            PlaceStep::Bytes => cur = translate_bytes_term(solver, cur),
        }
    }
    cur
}

/// [I7]: the bytes of a text are a logical name of their own, a vector of
/// `u8` as long as the text ([E-Bytes], [A3]). Nothing else is known of
/// them: no fact about a byte follows from the text, nor one about the text
/// from a byte.
fn translate_bytes_term(solver: &mut Solver, base: LinearTerm) -> LinearTerm {
    let id = solver.fresh_var("_bytes".to_string(), None, false);
    solver.register_sort(id, &Type::Vector(Box::new(Type::Int(IntType::U8))));
    let base_len = solver.read_length(&base);
    let bytes_len = solver.intern_term(AtomTerm::Len(LinearTerm::var(id)));
    solver.instantiate_all();
    solver.add_def_linear(crate::bdd::TRUE, bytes_len, LinearTerm::var(base_len));
    LinearTerm::var(id)
}

/// [I7]: a slice is a logical name of its own, whose length is the
/// difference of its bounds where they are within the vector ([E-Slice]).
/// The definition is guarded by the bounds, so that the fact that a length
/// is never negative proves nothing of them before [P5] has.
fn translate_slice_term(
    solver: &mut Solver,
    base: LinearTerm,
    from: LinearTerm,
    to: LinearTerm,
    container: &Type,
) -> LinearTerm {
    let id = solver.fresh_var("_slice".to_string(), None, false);
    solver.register_sort(id, container);
    let base_len = solver.read_length(&base);
    let slice_len = solver.intern_term(AtomTerm::Len(LinearTerm::var(id)));
    let within = valid_slice(solver, &base, &from, &to, container, base_len);
    solver.add_def_linear(within, slice_len, to.sub(&from));
    LinearTerm::var(id)
}

fn valid_slice(
    solver: &mut Solver,
    base: &LinearTerm,
    from: &LinearTerm,
    to: &LinearTerm,
    container: &Type,
    len: TermId,
) -> Formula {
    solver.instantiate_all();
    let bounds = slice_bounds(solver, from, to, &LinearTerm::var(len));
    if *container != Type::String {
        return bounds;
    }
    let first = scalar_boundary(solver, base, from);
    let last = scalar_boundary(solver, base, to);
    let endpoints = solver.bdd.and(first, last);
    solver.bdd.and(bounds, endpoints)
}

/// [E-Text]: the ends are always boundaries. At an interior byte the
/// predicate depends on the text and the position, with congruence [S5].
/// For a string literal at a numeral the answer is an instance of [A3],
/// as the literal's length is, which the kernel computes too.
fn scalar_boundary(solver: &mut Solver, text: &LinearTerm, index: &LinearTerm) -> Formula {
    let len = solver.read_length(text);
    let bit = solver.intern_term(AtomTerm::ScalarBoundary(text.clone(), index.clone()));
    solver.instantiate_all();
    let len = LinearTerm::var(len);
    let zero = LinearTerm::from_i128(0);
    let at_start = solver.eq(index, &zero);
    let at_end = solver.eq(index, &len);
    let ends = solver.bdd.or(at_start, at_end);
    let positive = solver.lt(&zero, index);
    let below = solver.lt(index, &len);
    let inside = solver.bdd.and(positive, below);
    let boundary = solver.le(&LinearTerm::from_i128(1), &LinearTerm::var(bit));
    let interior = solver.bdd.and(inside, boundary);
    solver.bdd.or(ends, interior)
}

/// `0 ≤ from ≤ to ≤ len`, the bounds of a slice ([P5]).
fn slice_bounds(
    solver: &mut Solver,
    from: &LinearTerm,
    to: &LinearTerm,
    len: &LinearTerm,
) -> Formula {
    let low = solver.le(&LinearTerm::from_i128(0), from);
    let ordered = solver.le(from, to);
    let high = solver.le(to, len);
    let both = solver.bdd.and(low, ordered);
    solver.bdd.and(both, high)
}

/// Computes `upd(root_term, steps, new_val)` per `[I9]`.
fn functional_update(
    program: &Program,
    solver: &mut Solver,
    cur_term: LinearTerm,
    cur_ty: &Type,
    steps: &[PlaceStep],
    new_val: LinearTerm,
    env: &Env,
) -> LinearTerm {
    let Some((first, rest)) = steps.split_first() else {
        return new_val;
    };
    match first {
        PlaceStep::Open(_) => unreachable!(
            "a write to the contents of a cell gives no name a new value, and is no update ([I7])"
        ),
        PlaceStep::Range(..) => unreachable!("a range is part of no place that is written ([C1])"),
        PlaceStep::Bytes => {
            unreachable!("the bytes of a text are part of no place that is written ([C1])")
        }
        PlaceStep::Unbox(inner) => {
            functional_update(program, solver, cur_term, inner, rest, new_val, env)
        }
        PlaceStep::Field(sid, fidx, fty) => {
            let sdef = &program.structs[*sid];
            let sub_old = translate_field_term(solver, cur_term.clone(), *sid, *fidx, fty);
            let updated_field =
                functional_update(program, solver, sub_old, fty, rest, new_val, env);
            let mut fields = Vec::with_capacity(sdef.fields.len());
            for (idx, field_param) in sdef.fields.iter().enumerate() {
                if idx == *fidx {
                    fields.push(updated_field.clone());
                } else {
                    fields.push(translate_field_term(
                        solver,
                        cur_term.clone(),
                        *sid,
                        idx,
                        &field_param.ty,
                    ));
                }
            }
            let cid = solver.intern_term(AtomTerm::StructCtor(*sid, fields));
            solver.register_sort(cid, cur_ty.deref_type());
            solver.instantiate_all();
            LinearTerm::var(cid)
        }
        PlaceStep::Index(idx_expr, ety) => {
            let idx_term = translate_term(program, solver, idx_expr, env);
            let sub_old = translate_index_term(solver, cur_term.clone(), idx_term.clone(), ety);
            let updated_elem = functional_update(program, solver, sub_old, ety, rest, new_val, env);
            solver.tie_length(&cur_term);
            let uid = solver.intern_term(AtomTerm::Update {
                base: cur_term,
                index: idx_term,
                value: updated_elem,
            });
            solver.register_sort(uid, cur_ty.deref_type());
            solver.instantiate_all();
            LinearTerm::var(uid)
        }
    }
}

fn ensure_struct_fields(program: &Program, solver: &mut Solver, sid: StructId, term: &LinearTerm) {
    if let Some(tid) = term.as_var()
        && matches!(solver.terms[tid], AtomTerm::StructCtor(_, _))
    {
        return;
    }
    for (fidx, field) in program.structs[sid].fields.iter().enumerate() {
        own_field_term(solver, term.clone(), sid, fidx, &field.ty);
    }
}

/// Translates `expr` into a [`LinearTerm`] in `solver` ([I1] to [I13]).
fn translate_term(program: &Program, solver: &mut Solver, expr: &Expr, env: &Env) -> LinearTerm {
    let unfolded = unfold_functions(program, expr);
    if let Some(c) = eval_const_unfolded(&unfolded, &env.constants) {
        return LinearTerm::constant(c);
    }
    match &unfolded {
        // [I7]: a cell that is made, and what `contents` gives of one, are
        // names of which nothing is known.
        Expr::Cell(_, ty) | Expr::Contents(_, ty) => {
            let id = solver.fresh_var("_cell".to_string(), None, false);
            solver.register_sort(id, ty);
            LinearTerm::var(id)
        }
        // [I8]: a call of a callable parameter; one with a `Bool` result is
        // a formula, named below ([I13]).
        Expr::Apply(var, arguments, ty) if *ty != Type::Bool => {
            match applied(program, var, arguments, env) {
                Applied::Body(given) => translate_term(program, solver, &given.0, &given.1),
                Applied::Symbol(index) => {
                    let args: Vec<LinearTerm> = arguments
                        .iter()
                        .map(|argument| translate_term(program, solver, argument, env))
                        .collect();
                    let id =
                        solver.intern_term(AtomTerm::Parameter(ParameterSymbol::Call(index), args));
                    solver.register_sort(id, ty);
                    solver.instantiate_all();
                    LinearTerm::var(id)
                }
                Applied::Unknown => {
                    let id = solver.fresh_var("_call".to_string(), None, false);
                    solver.register_sort(id, ty);
                    LinearTerm::var(id)
                }
            }
        }
        // An operand for a callable parameter, among the arguments of a
        // decision: the key of the operand ([I10]).
        Expr::Lambda(function, _, _) => Given::Lambda(*function, Vec::new()).key(),
        Expr::Callee(Callee::Function(function), _) => Given::Function(*function).key(),
        Expr::Callee(Callee::Control(control), _) => Given::Control(*control).key(),
        Expr::Var(var, Type::Callable(_)) => env.callables[parameter_index(var)]
            .as_ref()
            .expect("a callable parameter passed on stands for its operand")
            .key(),
        Expr::Boolean(b) => LinearTerm::from_i128(i128::from(*b)),
        Expr::Integer(n, _) => LinearTerm::constant(n.clone()),
        Expr::String(s) => {
            let id = solver.intern_term(AtomTerm::StrLit(s.clone()));
            solver.register_sort(id, &Type::String);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Var(vr, _) => env.lookup(*vr),
        Expr::Old(idx, _) => env.lookup_old(*idx),
        Expr::Move(inner, _)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _) => translate_term(program, solver, inner, env),
        Expr::Borrow(_, place, _) => translate_place(program, solver, place, env),
        Expr::Field(base, sid, fidx, fty) => {
            let bt = translate_term(program, solver, base, env);
            translate_field_term(solver, bt, *sid, *fidx, fty)
        }
        Expr::Index(base, idx, ety) => {
            let bt = translate_term(program, solver, base, env);
            let it = translate_term(program, solver, idx, env);
            translate_index_term(solver, bt, it, ety)
        }
        Expr::Struct(sid, items, ty) => {
            let fields: Vec<LinearTerm> = items
                .iter()
                .map(|item| translate_term(program, solver, item, env))
                .collect();
            let id = solver.intern_term(AtomTerm::StructCtor(*sid, fields));
            solver.register_sort(id, ty);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Variant(vid, cidx, items, ty) => {
            let fields: Vec<LinearTerm> = items
                .iter()
                .map(|item| translate_term(program, solver, item, env))
                .collect();
            let num_ctors = program.variants[*vid].constructors.len();
            let id = solver.intern_term(AtomTerm::VariantCtor {
                variant_id: *vid,
                ctor_idx: *cidx,
                fields,
                num_ctors,
            });
            solver.register_sort(id, ty);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Vector(items, ty) => {
            let elems: Vec<LinearTerm> = items
                .iter()
                .map(|item| translate_term(program, solver, item, env))
                .collect();
            // A literal is a term of its type: `[]` at two types is two
            // terms, and so is `[1, 0]` beside `[true, false]`.
            let element = match ty.deref_type() {
                Type::Vector(element) => element.to_string(),
                other => other.to_string(),
            };
            let id = solver.intern_term(AtomTerm::VecLit(element, elems));
            solver.register_sort(id, ty);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::EmptyMap(ty) => {
            let (key, value) = match ty.deref_type() {
                Type::Map(key, value) => (key.to_string(), value.to_string()),
                other => (other.to_string(), String::new()),
            };
            let id = solver.intern_term(AtomTerm::EmptyMap(key, value));
            solver.register_sort(id, ty);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        // A new set is a value the logic knows nothing of here: a bind of
        // it gives it its count ([TK6], `bind_empty_set`).
        Expr::TasksEmpty(_, ty) => {
            let id = solver.fresh_var("_tasks".to_string(), None, false);
            solver.register_sort(id, ty);
            LinearTerm::var(id)
        }
        // The constant of [A2], with its instance.
        Expr::UsizeMax => LinearTerm::var(solver.usize_max_term),
        // `count` is a measure ([A3]), written with the symbol of `len`: the
        // term of a set is of no sort that `len` has another axiom for.
        Expr::Count(set) => {
            let bt = env.lookup(VarRef::Local(*set));
            let id = solver.read_length(&bt);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Len(inner) => {
            let bt = translate_term(program, solver, inner, env);
            let id = solver.read_length(&bt);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::TextJoin(parts) => {
            let args = parts
                .iter()
                .map(|part| {
                    let t = translate_term(program, solver, part, env);
                    if matches!(part.ty(), Type::Int(_)) {
                        let id = solver.intern_term(AtomTerm::Decimal(t));
                        solver.register_sort(id, &Type::String);
                        LinearTerm::var(id)
                    } else {
                        t
                    }
                })
                .collect();
            let id = solver.intern_term(AtomTerm::TextJoin(args));
            solver.register_sort(id, &Type::String);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Trim(inner) => {
            let bt = translate_term(program, solver, inner, env);
            let id = solver.intern_term(AtomTerm::Trim(bt));
            solver.register_sort(id, &Type::String);
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Negate(inner, _) => translate_term(program, solver, inner, env).negate(),
        // [I6]: every operation on floats is a symbol by operator and types;
        // the logic knows only that equal arguments give equal results.
        Expr::Float(value, ty) => float_term(solver, FloatOp::Literal(*value, *ty), Vec::new()),
        Expr::FloatArithmetic(op, l, r, ty) => {
            let left = translate_term(program, solver, l, env);
            let right = translate_term(program, solver, r, env);
            float_term(solver, FloatOp::Arithmetic(*op, *ty), vec![left, right])
        }
        Expr::FloatNegate(inner, ty) => {
            let operand = translate_term(program, solver, inner, env);
            float_term(solver, FloatOp::Negate(*ty), vec![operand])
        }
        Expr::ToFloat(inner, ty) => {
            let operand = translate_term(program, solver, inner, env);
            let op = if matches!(inner.ty().deref_type(), Type::Int(_)) {
                FloatOp::FromInt(*ty)
            } else {
                FloatOp::FromFloat(*ty)
            };
            float_term(solver, op, vec![operand])
        }
        // [I6]: a conversion denotes the same integer.
        Expr::Convert(inner, _) => translate_term(program, solver, inner, env),
        // [I6]: a total operator is a symbol by operator and type, with the
        // instances of [A1] and [A11].
        Expr::Total(overflow, op, l, r, ty) => {
            let left = translate_term(program, solver, l, env);
            let right = translate_term(program, solver, r, env);
            let id = solver.intern_term(AtomTerm::Total {
                overflow: *overflow,
                op: *op,
                left,
                right,
                ty: *ty,
            });
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Arithmetic(Arithmetic::Add, l, r, _) => {
            let tl = translate_term(program, solver, l, env);
            let tr = translate_term(program, solver, r, env);
            tl.add(&tr)
        }
        Expr::Arithmetic(Arithmetic::Subtract, l, r, _) => {
            let tl = translate_term(program, solver, l, env);
            let tr = translate_term(program, solver, r, env);
            tl.sub(&tr)
        }
        Expr::Arithmetic(Arithmetic::Multiply, l, r, _) => {
            if let Some(k) = eval_const_unfolded(l, &env.constants) {
                return translate_term(program, solver, r, env).scale(&k);
            }
            if let Some(k) = eval_const_unfolded(r, &env.constants) {
                return translate_term(program, solver, l, env).scale(&k);
            }
            let tl = translate_term(program, solver, l, env);
            let tr = translate_term(program, solver, r, env);
            let bl = interval_unfolded(l, &env.constants);
            let br = interval_unfolded(r, &env.constants);
            let ((left, left_bounds), (right, right_bounds)) = if tl <= tr {
                ((tl, bl), (tr, br))
            } else {
                ((tr, br), (tl, bl))
            };
            let id = solver.intern_term(AtomTerm::Mul {
                left,
                right,
                left_bounds,
                right_bounds,
            });
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Arithmetic(Arithmetic::Divide, l, r, _) => {
            let tl = translate_term(program, solver, l, env);
            if let Some(k) = eval_const_unfolded(r, &env.constants)
                && !k.is_zero()
            {
                let abs_k = if k.is_negative() {
                    k.negate()
                } else {
                    k.clone()
                };
                if abs_k == Int::from_u64(1) {
                    return if k.is_negative() { tl.negate() } else { tl };
                }
                let id = solver.intern_term(AtomTerm::DivConst(tl, abs_k));
                solver.instantiate_all();
                let q = LinearTerm::var(id);
                return if k.is_negative() { q.negate() } else { q };
            }
            let tr = translate_term(program, solver, r, env);
            let id = solver.intern_term(AtomTerm::Div(tl, tr));
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        Expr::Arithmetic(Arithmetic::Remainder, l, r, _) => {
            let tl = translate_term(program, solver, l, env);
            if let Some(k) = eval_const_unfolded(r, &env.constants)
                && !k.is_zero()
            {
                let abs_k = if k.is_negative() { k.negate() } else { k };
                if abs_k == Int::from_u64(1) {
                    return LinearTerm::from_i128(0);
                }
                let id = solver.intern_term(AtomTerm::DivConst(tl.clone(), abs_k.clone()));
                solver.instantiate_all();
                let q = LinearTerm::var(id);
                return tl.sub(&q.scale(&abs_k));
            }
            let tr = translate_term(program, solver, r, env);
            let id = solver.intern_term(AtomTerm::Rem(tl, tr));
            solver.instantiate_all();
            LinearTerm::var(id)
        }
        // [I14]: the term of a conditional that is not a formula is a name,
        // equal to the term of the first branch where the condition holds
        // and to that of the second where it does not, one for each
        // condition and pair of branches (RC56). It has no interval of its
        // own: in a formula its branches are terms of the mathematical
        // integers ([S4]).
        Expr::Cond(_, c, l, r, ty) if *ty != Type::Bool => {
            let holds = translate_formula(program, solver, c, env);
            let tl = translate_term(program, solver, l, env);
            let tr = translate_term(program, solver, r, env);
            solver.conditional(holds, tl, tr, ty.deref_type())
        }
        // [I13]: A Boolean formula used where a value term is needed.
        Expr::Apply(_, _, _)
        | Expr::Not(_)
        | Expr::ScalarBoundary(_, _)
        | Expr::Compare(_, _, _)
        | Expr::And(_, _)
        | Expr::Or(_, _)
        | Expr::Cond(_, _, _, _, _) => {
            let phi = translate_formula(program, solver, &unfolded, env);
            let b_id = solver.fresh_var("_bool".to_string(), None, false);
            let b_term = LinearTerm::var(b_id);
            let ge_0 = solver.le(&LinearTerm::from_i128(0), &b_term);
            let le_1 = solver.le(&b_term, &LinearTerm::from_i128(1));
            let range = solver.bdd.and(ge_0, le_1);
            solver.add_fact(bdd::TRUE, range);
            solver.add_def_bool(bdd::TRUE, b_id, phi);
            b_term
        }
        Expr::Call(_, _, _) => unreachable!("unfolded above"),
    }
}

/// The term of a float operation ([I6]): a symbol by operator and types,
/// of the float sort of its result or, for a comparison, of `Bool`.
fn float_term(solver: &mut Solver, op: FloatOp, args: Vec<LinearTerm>) -> LinearTerm {
    let id = solver.intern_term(AtomTerm::Float { op, args });
    let sort = op.result().map_or(Type::Bool, Type::Float);
    solver.register_sort(id, &sort);
    solver.instantiate_all();
    LinearTerm::var(id)
}

/// Translates a Boolean expression or formula into a BDD [`Formula`] ([S4],
/// [I6], [I8]).
fn translate_formula(program: &Program, solver: &mut Solver, expr: &Expr, env: &Env) -> Formula {
    let unfolded = unfold_functions(program, expr);
    match &unfolded {
        Expr::ScalarBoundary(text, index) => {
            let text = translate_term(program, solver, text, env);
            let index = translate_term(program, solver, index, env);
            scalar_boundary(solver, &text, &index)
        }
        Expr::Boolean(true) => bdd::TRUE,
        Expr::Boolean(false) => bdd::FALSE,
        // [I8]: the body of the operand, or `1 ≤ t` for the symbol `t`.
        Expr::Apply(var, arguments, _) => match applied(program, var, arguments, env) {
            Applied::Body(given) => translate_formula(program, solver, &given.0, &given.1),
            Applied::Symbol(index) => {
                let args: Vec<LinearTerm> = arguments
                    .iter()
                    .map(|argument| translate_term(program, solver, argument, env))
                    .collect();
                let id =
                    solver.intern_term(AtomTerm::Parameter(ParameterSymbol::Call(index), args));
                solver.register_sort(id, &Type::Bool);
                solver.instantiate_all();
                solver.le(&LinearTerm::from_i128(1), &LinearTerm::var(id))
            }
            Applied::Unknown => {
                let id = solver.fresh_var("_call".to_string(), None, false);
                solver.register_sort(id, &Type::Bool);
                solver.le(&LinearTerm::from_i128(1), &LinearTerm::var(id))
            }
        },
        Expr::Var(_, _)
        | Expr::Old(_, _)
        | Expr::Move(_, _)
        | Expr::Clone(_, _)
        | Expr::Borrow(_, _, _)
        | Expr::Field(_, _, _, _)
        | Expr::Index(_, _, _) => {
            let term = translate_term(program, solver, &unfolded, env);
            solver.le(&LinearTerm::from_i128(1), &term)
        }
        Expr::Not(inner) => {
            let f = translate_formula(program, solver, inner, env);
            solver.bdd.not(f)
        }
        Expr::And(l, r) => {
            let fl = translate_formula(program, solver, l, env);
            let fr = translate_formula(program, solver, r, env);
            solver.bdd.and(fl, fr)
        }
        Expr::Or(l, r) => {
            let fl = translate_formula(program, solver, l, env);
            let fr = translate_formula(program, solver, r, env);
            solver.bdd.or(fl, fr)
        }
        // [I14]: `(c ∧ φ₁) ∨ (¬c ∧ φ₂)`.
        Expr::Cond(_, c, l, r, _) => {
            let fc = translate_formula(program, solver, c, env);
            let fl = translate_formula(program, solver, l, env);
            let fr = translate_formula(program, solver, r, env);
            let first = solver.bdd.and(fc, fl);
            let not_c = solver.bdd.not(fc);
            let second = solver.bdd.and(not_c, fr);
            solver.bdd.or(first, second)
        }
        Expr::Compare(cmp, l, r) => {
            // [I6]: a comparison of floats, `=` included, is a symbol with a
            // `Bool` result, and not the equality of the logic: IEEE's `=`
            // does not hold of NaN and NaN.
            if let Type::Float(ty) = l.ty().deref_type().unboxed() {
                let left = translate_term(program, solver, l, env);
                let right = translate_term(program, solver, r, env);
                let truth = float_term(solver, FloatOp::Compare(*cmp, *ty), vec![left, right]);
                return solver.le(&LinearTerm::from_i128(1), &truth);
            }
            if *l.ty().deref_type() == Type::Bool {
                let fl = translate_formula(program, solver, l, env);
                let fr = translate_formula(program, solver, r, env);
                let iff = solver.bdd.iff(fl, fr);
                match cmp {
                    Comparison::Equal => iff,
                    Comparison::NotEqual => solver.bdd.not(iff),
                    _ => bdd::FALSE,
                }
            } else {
                let tl = translate_term(program, solver, l, env);
                let tr = translate_term(program, solver, r, env);
                if let Type::Struct(sid, _) = l.ty().deref_type()
                    && matches!(cmp, Comparison::Equal | Comparison::NotEqual)
                {
                    ensure_struct_fields(program, solver, *sid, &tl);
                    ensure_struct_fields(program, solver, *sid, &tr);
                }
                match cmp {
                    Comparison::Equal => solver.eq(&tl, &tr),
                    Comparison::NotEqual => solver.ne(&tl, &tr),
                    Comparison::Less => solver.lt(&tl, &tr),
                    Comparison::LessEqual => solver.le(&tl, &tr),
                    Comparison::Greater => solver.lt(&tr, &tl),
                    Comparison::GreaterEqual => solver.le(&tr, &tl),
                }
            }
        }
        _ => bdd::FALSE,
    }
}

/// What is reported when the count of steps of [J6] runs out. It is not a
/// verdict on the program.
fn limit_message(steps: u64, about: &str) -> String {
    format!("the compiler's limit of {steps} steps was reached before this was decided: {about}")
}

fn kernel_message(error: &str) -> String {
    format!("certificate rejected by the kernel: {error}")
}

/// What is reported when the decision procedure contradicts itself ([M1]).
fn fault_message(fault: &str, about: &str) -> String {
    format!("a defect of the compiler: {fault}; it arose while deciding: {about}")
}

/// Proves that `negated_goal` is unsatisfiable under `solver`, validates the
/// resulting [`Certificate`] in the kernel ([`Proofs::accept`], [V1]), and
/// records it.
#[allow(clippy::too_many_arguments)]
fn require_entailment(
    solver: &mut Solver,
    negated_goal: Formula,
    control: &str,
    line: u32,
    clause: &'static str,
    message: impl Into<String>,
    visible_vars: &[Shown],
    in_loop: bool,
    certificates: &mut Proofs,
) -> Result<(), Error> {
    certificates
        .state_bounds(solver, control, line)
        .map_err(|kernel_err| Error {
            control: control.to_string(),
            line,
            clause: "V1",
            message: kernel_message(&kernel_err),
            counterexample: None,
        })?;
    match solver.decide(negated_goal, visible_vars, in_loop) {
        Decision::Proved(cert) => certificates
            .accept(solver, negated_goal, control, line, clause, cert)
            .map_err(|kernel_err| Error {
                control: control.to_string(),
                line,
                clause: "V1",
                message: kernel_message(&kernel_err),
                counterexample: None,
            }),
        Decision::Refuted(cex) => Err(Error {
            control: control.to_string(),
            line,
            clause,
            message: message.into(),
            counterexample: Some(cex),
        }),
        Decision::Limit { steps } => Err(Error {
            control: control.to_string(),
            line,
            clause: "J6",
            message: limit_message(steps, &message.into()),
            counterexample: None,
        }),
        Decision::Fault(fault) => Err(Error {
            control: control.to_string(),
            line,
            clause: "M1",
            message: fault_message(&fault, &message.into()),
            counterexample: None,
        }),
    }
}

/// Checks `Θ; guard ⊨ goal` ([N2]).
#[allow(clippy::too_many_arguments)]
fn require_formula(
    solver: &mut Solver,
    guard: Formula,
    goal: Formula,
    control: &str,
    line: u32,
    clause: &'static str,
    message: impl Into<String>,
    visible_vars: &[Shown],
    in_loop: bool,
    certificates: &mut Proofs,
) -> Result<(), Error> {
    let not_goal = solver.bdd.not(goal);
    let negated = solver.bdd.and(guard, not_goal);
    require_entailment(
        solver,
        negated,
        control,
        line,
        clause,
        message,
        visible_vars,
        in_loop,
        certificates,
    )
}

/// Whether every value of `source` is a value of `target`, for every
/// `usize.max` that [A2] allows ([P5]).
fn converts_every_value(source: IntType, target: IntType) -> bool {
    let widest = Int::power_of_two(64).minus(&Int::from_u64(1));
    let narrowest = Int::power_of_two(32).minus(&Int::from_u64(1));
    let (source_low, source_high) = source.bounds(&widest);
    let (target_low, target_high) = target.bounds(&narrowest);
    target_low <= source_low && source_high <= target_high
}

fn type_range_formula(solver: &mut Solver, term: &LinearTerm, ty: IntType) -> Formula {
    if ty == IntType::Usize {
        let low = solver.le(&LinearTerm::from_i128(0), term);
        let umax = LinearTerm::var(solver.usize_max_term);
        let high = solver.le(term, &umax);
        solver.bdd.and(low, high)
    } else {
        let (lo, hi) = ty.literal_bounds();
        let low = solver.le(&LinearTerm::constant(lo), term);
        let high = solver.le(term, &LinearTerm::constant(hi));
        solver.bdd.and(low, high)
    }
}

#[allow(clippy::too_many_arguments)]
fn check_index_bounds(
    solver: &mut Solver,
    base_term: &LinearTerm,
    idx_term: &LinearTerm,
    guard: Formula,
    control: &str,
    line: u32,
    visible_vars: &[Shown],
    in_loop: bool,
    certificates: &mut Proofs,
) -> Result<(), Error> {
    let len_id = solver.read_length(base_term);
    solver.instantiate_all();
    let len_term = LinearTerm::var(len_id);
    let ge_zero = solver.le(&LinearTerm::from_i128(0), idx_term);
    let lt_len = solver.lt(idx_term, &len_term);
    let in_bounds = solver.bdd.and(ge_zero, lt_len);
    require_formula(
        solver,
        guard,
        in_bounds,
        control,
        line,
        "P5",
        "vector index may be out of bounds",
        visible_vars,
        in_loop,
        certificates,
    )?;
    solver.add_fact(guard, in_bounds);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn check_place_obligations(
    program: &Program,
    solver: &mut Solver,
    place: &Place,
    guard: Formula,
    env: &Env,
    control: &str,
    line: u32,
    visible_vars: &[Shown],
    in_loop: bool,
    certificates: &mut Proofs,
) -> Result<(), Error> {
    let mut cur = env.lookup(VarRef::Local(place.root));
    for step in &place.steps {
        match step {
            // No step with an obligation follows an opening ([C1]).
            PlaceStep::Open(_) => {}
            PlaceStep::Field(sid, fidx, fty) => {
                cur = translate_field_term(solver, cur, *sid, *fidx, fty);
            }
            // A box is a term of what it holds ([E-Box]).
            PlaceStep::Unbox(_) => {}
            PlaceStep::Index(idx_expr, ety) => {
                check_expr_obligations(
                    program,
                    solver,
                    idx_expr,
                    guard,
                    env,
                    control,
                    line,
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
                let idx_term = translate_term(program, solver, idx_expr, env);
                check_index_bounds(
                    solver,
                    &cur,
                    &idx_term,
                    guard,
                    control,
                    line,
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
                cur = translate_index_term(solver, cur, idx_term, ety);
            }
            // [P5]: the bounds of a slice, after their own obligations.
            PlaceStep::Range(from, to, ety) => {
                for bound in [from, to] {
                    check_expr_obligations(
                        program,
                        solver,
                        bound,
                        guard,
                        env,
                        control,
                        line,
                        visible_vars,
                        in_loop,
                        certificates,
                    )?;
                }
                let from = translate_term(program, solver, from, env);
                let to = translate_term(program, solver, to, env);
                let len = solver.read_length(&cur);
                let within = valid_slice(solver, &cur, &from, &to, ety, len);
                require_formula(
                    solver,
                    guard,
                    within,
                    control,
                    line,
                    "P5",
                    "the bounds of the slice may be out of range",
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
                solver.add_fact(guard, within);
                cur = translate_slice_term(solver, cur, from, to, ety);
            }
            // [E-Bytes] is never stuck: the bytes of a text owe nothing.
            PlaceStep::Bytes => cur = translate_bytes_term(solver, cur),
        }
    }
    Ok(())
}

/// Checks `[P5]` (arithmetic range, non-zero divisor, vector index bounds) and
/// `[P3]` (function preconditions) for `expr` under history guard `guard`, in
/// the evaluation order of `[P7]` and `[E-Bool]`.
#[allow(clippy::too_many_arguments)]
fn check_expr_obligations(
    program: &Program,
    solver: &mut Solver,
    expr: &Expr,
    guard: Formula,
    env: &Env,
    control: &str,
    line: u32,
    visible_vars: &[Shown],
    in_loop: bool,
    certificates: &mut Proofs,
) -> Result<(), Error> {
    match expr {
        Expr::Cell(inner, _) | Expr::Contents(inner, _) => check_expr_obligations(
            program,
            solver,
            inner,
            guard,
            env,
            control,
            line,
            visible_vars,
            in_loop,
            certificates,
        ),
        // [P8]: a call of a function parameter has no precondition; its
        // arguments carry their own obligations, in order.
        Expr::Apply(_, arguments, _) => {
            for argument in arguments {
                check_expr_obligations(
                    program,
                    solver,
                    argument,
                    guard,
                    env,
                    control,
                    line,
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
            }
            Ok(())
        }
        // [P9]: a lambda's body is checked here, on the histories that run
        // the statement and after the operands before it: each name it
        // captures is the term that it is here, and each parameter of the
        // lambda a fresh name of its type.
        Expr::Lambda(function, captures, _) => {
            let lambda = &program.functions[*function];
            let own = lambda.lambda.expect("a lambda");
            let mut parameters = Vec::new();
            let mut visible = visible_vars.to_vec();
            for parameter in &lambda.parameters[..own] {
                let id = alloc_type_term_in(solver, parameter.name.clone(), &parameter.ty);
                parameters.push(LinearTerm::var(id));
                visible.push(Shown {
                    name: parameter.name.clone(),
                    term: id,
                    is_bool: *parameter.ty.deref_type() == Type::Bool,
                    on: bdd::TRUE,
                });
            }
            for capture in captures {
                parameters.push(translate_term(program, solver, capture, env));
            }
            let lambda_env = Env {
                locals: BTreeMap::new(),
                parameters: parameters.clone(),
                old_parameters: parameters,
                fields: Vec::new(),
                constants: BTreeMap::new(),
                callables: Vec::new(),
            };
            check_expr_obligations(
                program,
                solver,
                &lambda.body,
                guard,
                &lambda_env,
                control,
                line,
                &visible,
                in_loop,
                certificates,
            )
        }
        Expr::Callee(..) => Ok(()),
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Var(_, _)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax => Ok(()),
        Expr::Move(inner, _)
        | Expr::Field(inner, _, _, _)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Trim(inner)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner) => check_expr_obligations(
            program,
            solver,
            inner,
            guard,
            env,
            control,
            line,
            visible_vars,
            in_loop,
            certificates,
        ),
        Expr::Borrow(_, place, _) => check_place_obligations(
            program,
            solver,
            place,
            guard,
            env,
            control,
            line,
            visible_vars,
            in_loop,
            certificates,
        ),
        Expr::Index(base, idx, _) => {
            check_expr_obligations(
                program,
                solver,
                base,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            check_expr_obligations(
                program,
                solver,
                idx,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let base_term = translate_term(program, solver, base, env);
            let idx_term = translate_term(program, solver, idx, env);
            check_index_bounds(
                solver,
                &base_term,
                &idx_term,
                guard,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )
        }
        Expr::Struct(sid, items, _) => {
            if program.structs[*sid].is_view {
                for item in items.iter().filter(|e| !e.lends()) {
                    check_expr_obligations(
                        program,
                        solver,
                        item,
                        guard,
                        env,
                        control,
                        line,
                        visible_vars,
                        in_loop,
                        certificates,
                    )?;
                }
                for item in items.iter().filter(|e| e.lends()) {
                    check_expr_obligations(
                        program,
                        solver,
                        item,
                        guard,
                        env,
                        control,
                        line,
                        visible_vars,
                        in_loop,
                        certificates,
                    )?;
                }
            } else {
                for item in items {
                    check_expr_obligations(
                        program,
                        solver,
                        item,
                        guard,
                        env,
                        control,
                        line,
                        visible_vars,
                        in_loop,
                        certificates,
                    )?;
                }
            }
            Ok(())
        }
        Expr::Variant(_, _, items, _) | Expr::Vector(items, _) | Expr::TextJoin(items) => {
            for item in items {
                check_expr_obligations(
                    program,
                    solver,
                    item,
                    guard,
                    env,
                    control,
                    line,
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
            }
            Ok(())
        }
        Expr::Convert(inner, target) => {
            check_expr_obligations(
                program,
                solver,
                inner,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let source = match inner.ty().deref_type() {
                Type::Int(source) => *source,
                other => unreachable!("a conversion of a value of type {other}"),
            };
            // [P5]: a conversion fits its target type, unless every value of
            // the source type is a value of the target type.
            if converts_every_value(source, *target) {
                return Ok(());
            }
            let term = translate_term(program, solver, expr, env);
            let fits = type_range_formula(solver, &term, *target);
            require_formula(
                solver,
                guard,
                fits,
                control,
                line,
                "P5",
                format!(
                    "a value of `{}` converted may not be a value of `{}`",
                    source.name(),
                    target.name()
                ),
                visible_vars,
                in_loop,
                certificates,
            )?;
            solver.add_fact(guard, fits);
            Ok(())
        }
        Expr::Negate(inner, ty) => {
            check_expr_obligations(
                program,
                solver,
                inner,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let term = translate_term(program, solver, expr, env);
            let fits = type_range_formula(solver, &term, *ty);
            require_formula(
                solver,
                guard,
                fits,
                control,
                line,
                "P5",
                format!("negation may overflow `{}`", ty.name()),
                visible_vars,
                in_loop,
                certificates,
            )?;
            solver.add_fact(guard, fits);
            Ok(())
        }
        // A total operator and a float operation have no obligation of their
        // own ([E-Arith], [E-Float]); their operands have theirs, left first
        // ([P7]).
        Expr::Total(_, _, left, right, _) | Expr::FloatArithmetic(_, left, right, _) => {
            for operand in [left, right] {
                check_expr_obligations(
                    program,
                    solver,
                    operand,
                    guard,
                    env,
                    control,
                    line,
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
            }
            Ok(())
        }
        Expr::Arithmetic(op, left, right, ty) => {
            check_expr_obligations(
                program,
                solver,
                left,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            check_expr_obligations(
                program,
                solver,
                right,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            if matches!(op, Arithmetic::Divide | Arithmetic::Remainder) {
                let r_term = translate_term(program, solver, right, env);
                let non_zero = solver.ne(&r_term, &LinearTerm::from_i128(0));
                require_formula(
                    solver,
                    guard,
                    non_zero,
                    control,
                    line,
                    "P5",
                    "divisor may be zero",
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
                solver.add_fact(guard, non_zero);
            }
            let term = translate_term(program, solver, expr, env);
            let fits = type_range_formula(solver, &term, *ty);
            require_formula(
                solver,
                guard,
                fits,
                control,
                line,
                "P5",
                format!("arithmetic result may overflow `{}`", ty.name()),
                visible_vars,
                in_loop,
                certificates,
            )?;
            solver.add_fact(guard, fits);
            Ok(())
        }
        Expr::ScalarBoundary(left, right) | Expr::Compare(_, left, right) => {
            check_expr_obligations(
                program,
                solver,
                left,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            check_expr_obligations(
                program,
                solver,
                right,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )
        }
        // [P7], [E-Cond]: a branch is evaluated where the condition chose
        // it, so its obligations are owed there only. [E-Select] evaluates
        // both branches wherever the select is evaluated, so each owes its
        // obligations under the guard of the select itself.
        Expr::Cond(choice, condition, chosen, other, _) => {
            check_expr_obligations(
                program,
                solver,
                condition,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let holds = translate_formula(program, solver, condition, env);
            let eager = *choice == Choice::Select;
            let chosen_guard = if eager {
                guard
            } else {
                solver.bdd.and(guard, holds)
            };
            check_expr_obligations(
                program,
                solver,
                chosen,
                chosen_guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let fails = solver.bdd.not(holds);
            let other_guard = if eager {
                guard
            } else {
                solver.bdd.and(guard, fails)
            };
            check_expr_obligations(
                program,
                solver,
                other,
                other_guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )
        }
        // [P7], [E-Bool]: The right operand of `∧` is evaluated where the left
        // operand is true, and that of `∨` where the left operand is false.
        Expr::And(left, right) => {
            check_expr_obligations(
                program,
                solver,
                left,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let left_holds = translate_formula(program, solver, left, env);
            let right_guard = solver.bdd.and(guard, left_holds);
            check_expr_obligations(
                program,
                solver,
                right,
                right_guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )
        }
        Expr::Or(left, right) => {
            check_expr_obligations(
                program,
                solver,
                left,
                guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )?;
            let left_holds = translate_formula(program, solver, left, env);
            let not_left = solver.bdd.not(left_holds);
            let right_guard = solver.bdd.and(guard, not_left);
            check_expr_obligations(
                program,
                solver,
                right,
                right_guard,
                env,
                control,
                line,
                visible_vars,
                in_loop,
                certificates,
            )
        }
        Expr::Call(fn_id, arguments, _) => {
            for arg in arguments {
                check_expr_obligations(
                    program,
                    solver,
                    arg,
                    guard,
                    env,
                    control,
                    line,
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
            }
            let callee = &program.functions[*fn_id];
            if let Some(pre) = &callee.precondition {
                let arg_terms: Vec<LinearTerm> = arguments
                    .iter()
                    .map(|a| translate_term(program, solver, a, env))
                    .collect();
                let call_env = Env {
                    locals: BTreeMap::new(),
                    parameters: arg_terms.clone(),
                    old_parameters: arg_terms,
                    fields: Vec::new(),
                    constants: BTreeMap::new(),
                    callables: Vec::new(),
                };
                let pre_formula = translate_formula(program, solver, pre, &call_env);
                require_formula(
                    solver,
                    guard,
                    pre_formula,
                    control,
                    line,
                    "P3",
                    format!("precondition of function `{}` may not hold", callee.name),
                    visible_vars,
                    in_loop,
                    certificates,
                )?;
                solver.add_fact(guard, pre_formula);
            }
            Ok(())
        }
    }
}

fn check_expr_pure_ownership(
    program: &Program,
    param_types: &[Type],
    expr: &Expr,
    consumed: bool,
    control: &str,
    line: u32,
) -> Result<(), Error> {
    match expr {
        // A cell that a function makes consumes the value given for it, as
        // a box does ([E-Cell]).
        Expr::Cell(inner, ty) => {
            if !consumed && program.kind(ty) == Kind::Must {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3a",
                    message: "temporary value of kind `must` cannot be discarded".to_string(),
                    counterexample: None,
                });
            }
            check_expr_pure_ownership(program, param_types, inner, true, control, line)
        }
        Expr::Contents(..) => {
            unreachable!("`contents` stands in no function and no lambda ([W5a])")
        }
        Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => {
            unreachable!("the body of a function or a lambda holds no callable ([W14], [W15])")
        }
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax => Ok(()),
        Expr::Var(VarRef::Parameter(idx), expr_ty) => {
            if consumed
                && param_types
                    .get(*idx)
                    .is_some_and(|pt| matches!(pt, Type::Ref(_, _)))
                && !matches!(expr_ty, Type::Ref(_, _))
                && program.kind(expr_ty) != Kind::Copy
            {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3",
                    message: format!("cannot move `{expr_ty}` value out through a borrow"),
                    counterexample: None,
                });
            }
            Ok(())
        }
        Expr::Var(_, _) => Ok(()),
        Expr::Borrow(_, place, _) => {
            for idx in place.steps.iter().flat_map(PlaceStep::exprs) {
                check_expr_pure_ownership(program, param_types, idx, false, control, line)?;
            }
            Ok(())
        }
        Expr::Move(inner, _) => {
            check_expr_pure_ownership(program, param_types, inner, true, control, line)
        }
        Expr::Field(base, _, _, fty) => {
            check_expr_pure_ownership(program, param_types, base, false, control, line)?;
            if consumed && program.kind(fty) != Kind::Copy {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3",
                    message: "cannot move out of a struct field of non-copy type".to_string(),
                    counterexample: None,
                });
            }
            Ok(())
        }
        Expr::Index(base, idx, ety) => {
            check_expr_pure_ownership(program, param_types, base, false, control, line)?;
            check_expr_pure_ownership(program, param_types, idx, false, control, line)?;
            if consumed && program.kind(ety) != Kind::Copy {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3",
                    message: "cannot move out of a vector element of non-copy type".to_string(),
                    counterexample: None,
                });
            }
            Ok(())
        }
        Expr::Struct(sid, items, ty) => {
            if !consumed && program.kind(ty) == Kind::Must {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3a",
                    message: "temporary value of kind `must` cannot be discarded".to_string(),
                    counterexample: None,
                });
            }
            if program.structs[*sid].is_view {
                for item in items.iter().filter(|e| !e.lends()) {
                    check_expr_pure_ownership(program, param_types, item, true, control, line)?;
                }
                for item in items.iter().filter(|e| e.lends()) {
                    check_expr_pure_ownership(program, param_types, item, true, control, line)?;
                }
            } else {
                for item in items {
                    check_expr_pure_ownership(program, param_types, item, true, control, line)?;
                }
            }
            Ok(())
        }
        Expr::Variant(_, _, items, ty) | Expr::Vector(items, ty) => {
            if !consumed && program.kind(ty) == Kind::Must {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3a",
                    message: "temporary value of kind `must` cannot be discarded".to_string(),
                    counterexample: None,
                });
            }
            for item in items {
                check_expr_pure_ownership(program, param_types, item, true, control, line)?;
            }
            Ok(())
        }
        Expr::Box(inner, ty) => {
            if !consumed && program.kind(ty) == Kind::Must {
                return Err(Error {
                    control: control.to_string(),
                    line,
                    clause: "O3a",
                    message: "temporary value of kind `must` cannot be discarded".to_string(),
                    counterexample: None,
                });
            }
            check_expr_pure_ownership(program, param_types, inner, true, control, line)
        }
        Expr::TextJoin(parts) => parts.iter().try_for_each(|part| {
            check_expr_pure_ownership(program, param_types, part, false, control, line)
        }),
        Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Trim(inner)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner) => {
            check_expr_pure_ownership(program, param_types, inner, false, control, line)
        }
        Expr::Arithmetic(_, l, r, _)
        | Expr::FloatArithmetic(_, l, r, _)
        | Expr::Total(_, _, l, r, _)
        | Expr::Compare(_, l, r)
        | Expr::And(l, r)
        | Expr::ScalarBoundary(l, r)
        | Expr::Or(l, r) => {
            check_expr_pure_ownership(program, param_types, l, false, control, line)?;
            check_expr_pure_ownership(program, param_types, r, false, control, line)
        }
        Expr::Cond(_, c, l, r, _) => {
            check_expr_pure_ownership(program, param_types, c, false, control, line)?;
            check_expr_pure_ownership(program, param_types, l, consumed, control, line)?;
            check_expr_pure_ownership(program, param_types, r, consumed, control, line)
        }
        Expr::Call(fn_id, args, _) => {
            let callee_params = &program.functions[*fn_id].parameters;
            for (i, arg) in args.iter().enumerate() {
                if !arg.lends() {
                    let is_ref = callee_params
                        .get(i)
                        .is_some_and(|p| matches!(p.ty, Type::Ref(_, _)));
                    check_expr_pure_ownership(program, param_types, arg, !is_ref, control, line)?;
                }
            }
            for (i, arg) in args.iter().enumerate() {
                if arg.lends() {
                    let is_ref = callee_params
                        .get(i)
                        .is_some_and(|p| matches!(p.ty, Type::Ref(_, _)));
                    check_expr_pure_ownership(program, param_types, arg, !is_ref, control, line)?;
                }
            }
            Ok(())
        }
    }
}

fn alloc_type_term_in(solver: &mut Solver, name: String, ty: &Type) -> TermId {
    let base_ty = ty.deref_type();
    let id = match base_ty {
        Type::Int(int_ty) => solver.fresh_var(name, Some(*int_ty), true),
        Type::Bool => {
            let id = solver.fresh_var(name, None, true);
            let t = LinearTerm::var(id);
            let lo = solver.le(&LinearTerm::from_i128(0), &t);
            let hi = solver.le(&t, &LinearTerm::from_i128(1));
            let both = solver.bdd.and(lo, hi);
            solver.add_structure(both);
            id
        }
        _ => solver.fresh_var(name, None, true),
    };
    solver.register_sort(id, base_ty);
    solver.instantiate_all();
    id
}

fn register_program_structs(program: &Program, solver: &mut Solver) {
    for (sid, s) in program.structs.iter().enumerate() {
        solver.register_struct_arity(sid, s.fields.len());
    }
}

/// Checks a [`Function`] declaration ([P8]).
fn check_function(
    program: &Program,
    _id: FunctionId,
    function: &Function,
    certificates: &mut Proofs,
) -> Result<(), Error> {
    let fn_param_tys: Vec<Type> = function.parameters.iter().map(|p| p.ty.clone()).collect();
    if function.lambda.is_some() {
        // [P9]: a lambda's body is checked at the statement that gives it,
        // with the facts of the names it captures there. What it owns does
        // not depend on the site ([P8]).
        return check_expr_pure_ownership(
            program,
            &fn_param_tys,
            &function.body,
            true,
            &function.name,
            1,
        );
    }
    let mut solver = Solver::new(Vec::new());
    register_program_structs(program, &mut solver);
    let mut param_terms = Vec::new();
    let mut visible_vars = Vec::new();

    for param in &function.parameters {
        let term_id = alloc_type_term_in(&mut solver, param.name.clone(), &param.ty);
        param_terms.push(LinearTerm::var(term_id));
        visible_vars.push(Shown {
            name: param.name.clone(),
            term: term_id,
            is_bool: *param.ty.deref_type() == Type::Bool,
            on: bdd::TRUE,
        });
    }

    let env = Env {
        locals: BTreeMap::new(),
        parameters: param_terms.clone(),
        old_parameters: param_terms,
        fields: Vec::new(),
        constants: BTreeMap::new(),
        callables: Vec::new(),
    };

    if let Some(pre) = &function.precondition {
        let pre_formula = translate_formula(program, &mut solver, pre, &env);
        solver.add_fact(bdd::TRUE, pre_formula);
    }

    check_expr_pure_ownership(
        program,
        &fn_param_tys,
        &function.body,
        true,
        &function.name,
        1,
    )?;
    let result = check_expr_obligations(
        program,
        &mut solver,
        &function.body,
        bdd::TRUE,
        &env,
        &function.name,
        1,
        &visible_vars,
        false,
        certificates,
    );
    certificates.close_body(solver);
    result
}

fn collect_read_vars(expr: &Expr, out: &mut Vec<VarId>) {
    match expr {
        Expr::Cell(inner, _) | Expr::Contents(inner, _) => collect_read_vars(inner, out),
        // A callable parameter is not read by a call of it ([W14]); a
        // lambda reads the names it captures ([W15]).
        Expr::Apply(_, args, _) | Expr::Lambda(_, args, _) => {
            for arg in args {
                collect_read_vars(arg, out);
            }
        }
        Expr::Callee(..) => {}
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::UsizeMax => {}
        Expr::Count(var) => out.push(*var),
        Expr::Var(VarRef::Local(id), _) => {
            if !out.contains(id) {
                out.push(*id);
            }
        }
        Expr::Var(_, _) => {}
        Expr::Borrow(_, place, _) => {
            if !out.contains(&place.root) {
                out.push(place.root);
            }
            for idx in place.steps.iter().flat_map(PlaceStep::exprs) {
                collect_read_vars(idx, out);
            }
        }
        Expr::Move(inner, _)
        | Expr::Field(inner, _, _, _)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Trim(inner)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner) => collect_read_vars(inner, out),
        Expr::Index(l, r, _)
        | Expr::Arithmetic(_, l, r, _)
        | Expr::FloatArithmetic(_, l, r, _)
        | Expr::Total(_, _, l, r, _)
        | Expr::Compare(_, l, r)
        | Expr::And(l, r)
        | Expr::ScalarBoundary(l, r)
        | Expr::Or(l, r) => {
            collect_read_vars(l, out);
            collect_read_vars(r, out);
        }
        Expr::Cond(_, c, l, r, _) => {
            collect_read_vars(c, out);
            collect_read_vars(l, out);
            collect_read_vars(r, out);
        }
        Expr::Struct(_, args, _)
        | Expr::Variant(_, _, args, _)
        | Expr::Vector(args, _)
        | Expr::TextJoin(args)
        | Expr::Call(_, args, _) => {
            for arg in args {
                collect_read_vars(arg, out);
            }
        }
    }
}

fn collect_operand_modified(program: &Program, arg: &Expr, out: &mut BTreeSet<VarId>) {
    match arg {
        Expr::Borrow(BorrowMode::Exclusive, place, _) => {
            out.insert(place.root);
        }
        Expr::Var(VarRef::Local(id), ty) if program.has_exclusive_borrow(ty) => {
            out.insert(*id);
        }
        Expr::Struct(sid, fields, _) if program.structs[*sid].is_view => {
            for field in fields {
                collect_operand_modified(program, field, out);
            }
        }
        Expr::Move(inner, _) => collect_operand_modified(program, inner, out),
        _ => {}
    }
}

/// Whether the selected alternative can change the collection or its elements.
fn changes_collection(op: BuiltinOp, alt_pos: usize) -> bool {
    match op {
        BuiltinOp::Push
        | BuiltinOp::Pop
        | BuiltinOp::Remove
        | BuiltinOp::Swap
        | BuiltinOp::Slide
        | BuiltinOp::SplitOff
        | BuiltinOp::PopFirst => alt_pos == 0,
        BuiltinOp::Insert | BuiltinOp::Append => true,
        BuiltinOp::Promise
        | BuiltinOp::Give
        | BuiltinOp::Abandon
        | BuiltinOp::Take
        | BuiltinOp::Get
        | BuiltinOp::EntryAt
        | BuiltinOp::TextStep
        | BuiltinOp::AsText
        | BuiltinOp::Emit
        | BuiltinOp::CheckedAdd
        | BuiltinOp::CheckedSub
        | BuiltinOp::CheckedMul
        | BuiltinOp::CheckedDiv
        | BuiltinOp::TotalOrder
        | BuiltinOp::Truncate(_) => false,
    }
}

fn collect_modified_vars(
    program: &Program,
    body: &ControlBody,
    body_id: BodyId,
    out: &mut BTreeSet<VarId>,
) {
    for stmt in &body.bodies[body_id].statements {
        match &stmt.command {
            // [I9]: what a body changes is read off its text, and a place
            // that it lends exclusively is one, wherever the borrow stands:
            // a borrow bound in the body writes the name around it although
            // no loan of it is recorded when the loop is entered (RC1).
            Command::Bind { value, .. } | Command::Unpack { value, .. } => {
                collect_operand_modified(program, value, out);
            }
            Command::Assign { var, value } => {
                out.insert(*var);
                collect_operand_modified(program, value, out);
            }
            Command::AssignPlace { target, value } => {
                out.insert(target.root);
                collect_operand_modified(program, value, out);
            }
            // [I9]: `spawn … into x` and `await next(x)` rename the set.
            Command::Spawn { arguments, set, .. } => {
                out.insert(*set);
                for arg in arguments {
                    collect_operand_modified(program, arg, out);
                }
            }
            Command::Again { arguments, .. }
            | Command::Supervise { arguments, .. }
            | Command::Leave {
                payload: arguments, ..
            }
            | Command::Exit {
                payload: arguments, ..
            } => {
                for arg in arguments {
                    collect_operand_modified(program, arg, out);
                }
            }
            Command::Decide {
                op_kind, arguments, ..
            } => {
                match op_kind {
                    Operation::Builtin {
                        target: Some(place),
                        ..
                    } => {
                        out.insert(place.root);
                    }
                    Operation::AwaitNext(set, _) => {
                        out.insert(*set);
                    }
                    _ => {}
                }
                for arg in arguments {
                    collect_operand_modified(program, arg, out);
                }
            }
            // [I9]: `next` among the operands of `await first` renames its
            // set too.
            Command::First { operands, .. } => {
                for operand in operands {
                    if let Operation::AwaitNext(set, _) = operand.op_kind {
                        out.insert(set);
                    }
                    for arg in &operand.arguments {
                        collect_operand_modified(program, arg, out);
                    }
                }
            }
            Command::Capture {
                operation,
                arguments,
                ..
            } => {
                if let Operation::Builtin {
                    target: Some(place),
                    ..
                } = operation
                {
                    out.insert(place.root);
                }
                for arg in arguments {
                    collect_operand_modified(program, arg, out);
                }
            }
            Command::Loop {
                body: inner,
                initial,
                ..
            } => {
                for arg in initial {
                    collect_operand_modified(program, arg, out);
                }
                collect_modified_vars(program, body, *inner, out);
            }
            Command::Boundary {
                body: b1,
                contingency: b2,
                ..
            } => {
                collect_modified_vars(program, body, *b1, out);
                collect_modified_vars(program, body, *b2, out);
            }
            _ => {}
        }
    }
}

/// Identifies single-binder immutable locals bound to constant expressions ([I3]).
fn find_constant_locals(
    program: &Program,
    body: &ControlBody,
    param_count: usize,
) -> BTreeMap<VarId, Int> {
    let mut bind_counts: BTreeMap<VarId, usize> = BTreeMap::new();
    let mut bind_exprs: BTreeMap<VarId, Expr> = BTreeMap::new();
    // A name in the care of a boundary, as its contingency has it, with the
    // name of the body around that the boundary took.
    let mut cared: Vec<(VarId, VarId)> = Vec::new();
    for (idx, _) in body.vars.iter().enumerate() {
        bind_counts.insert(idx, 0);
    }
    for param_idx in 0..param_count.min(body.vars.len()) {
        // Parameters of the control/boundary are not constant expressions ([I3]).
        *bind_counts.entry(param_idx).or_insert(0) += 2;
    }
    for b in &body.bodies {
        if let Some(head) = &b.head {
            for &lp in &head.parameters {
                *bind_counts.entry(lp).or_insert(0) += 2;
            }
        }
        for stmt in &b.statements {
            match &stmt.command {
                Command::Spawn { .. } | Command::Cancel { .. } => {}
                Command::Bind { var, value } => {
                    *bind_counts.entry(*var).or_insert(0) += 1;
                    if !matches!(value, Expr::Borrow(BorrowMode::Exclusive, _, _)) {
                        bind_exprs.insert(*var, value.clone());
                    }
                }
                Command::Unpack { vars, .. } => {
                    for &v in vars {
                        *bind_counts.entry(v).or_insert(0) += 2;
                    }
                }
                Command::Capture { var, .. } => {
                    *bind_counts.entry(*var).or_insert(0) += 2;
                }
                Command::Boundary {
                    captures,
                    contingency_vars,
                    message_var,
                    ..
                } => {
                    for (&v, &taken) in contingency_vars.iter().zip(captures) {
                        *bind_counts.entry(v).or_insert(0) += 2;
                        cared.push((v, taken));
                    }
                    if let Some(mv) = message_var {
                        *bind_counts.entry(*mv).or_insert(0) += 2;
                    }
                }
                Command::Decide { arms, .. } => {
                    for arm in arms {
                        for &v in &arm.vars {
                            *bind_counts.entry(v).or_insert(0) += 2;
                        }
                    }
                }
                Command::First { operands, .. } => {
                    for arm in operands.iter().flat_map(|operand| &operand.arms) {
                        for &v in &arm.vars {
                            *bind_counts.entry(v).or_insert(0) += 2;
                        }
                    }
                }
                Command::Loop { arms, .. } => {
                    for arm in arms {
                        for &v in arm {
                            *bind_counts.entry(v).or_insert(0) += 2;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let mut constants = BTreeMap::new();
    let mut changed = true;
    while changed {
        changed = false;
        for (&var, &count) in &bind_counts {
            if count == 1
                && !body.vars[var].mutable
                && !constants.contains_key(&var)
                && let Some(expr) = bind_exprs.get(&var)
                && let Some(val) = eval_const(program, expr, &constants)
            {
                let fits = match body.vars[var].ty {
                    Type::Int(int_ty) => {
                        let (lo, hi) = int_ty.literal_bounds();
                        val >= lo && val <= hi
                    }
                    _ => false,
                };
                if fits {
                    constants.insert(var, val);
                    changed = true;
                }
            }
        }
        // The care list is no binder: in the contingency the name is the
        // one that the boundary took, with its single binder ([I3]).
        for &(inside, taken) in &cared {
            if !constants.contains_key(&inside)
                && let Some(val) = constants.get(&taken).cloned()
            {
                constants.insert(inside, val);
                changed = true;
            }
        }
    }
    constants
}

#[derive(Clone)]
struct CapturedInfo {
    operation: Operation,
    old_args: Vec<LinearTerm>,
    post_args: Vec<LinearTerm>,
    /// What the callable parameters of the control captured stand for
    /// ([I8]).
    callables: Vec<Option<Given>>,
    /// The hidden atom of each alternative, where policies are checked
    /// ([PL1]).
    atoms: Vec<Formula>,
}

#[derive(Clone)]
enum FrozenStep {
    Field(StructId, usize, Type),
    Index(LinearTerm, Type),
}

#[derive(Clone)]
struct FrozenPlace {
    root: VarId,
    root_ty: Type,
    steps: Vec<FrozenStep>,
}

type VisibleVars = Vec<Shown>;

/// `D(x)`, `M(x)` and the terms of every name at one point of a body.
#[derive(Clone)]
struct Names {
    defined: Vec<Formula>,
    moved: Vec<Formula>,
    versions: Vec<Vec<(Formula, TermId)>>,
}

/// A statement that leaves a loop, as the end of the loop reads it ([K8]).
struct Leave {
    alternative: usize,
    /// `Rⱼ` of the statement.
    reach: Formula,
    /// The terms of the payload.
    payload: Vec<LinearTerm>,
    /// The names where the statement left.
    names: Names,
    /// The names that each borrow of the payload was lent from ([I9]).
    roots: Vec<Vec<(Formula, VarId)>>,
}

/// A statement by the body that it stands in and its position there.
type StatementPlace = (BodyId, usize);

/// A statement as the rules of a body read it.
struct Point {
    place: StatementPlace,
    line: u32,
    /// The selector `gᵢ` of the statement.
    guard: Formula,
    /// `Rᵢ = Lᵢ ∧ gᵢ`: the histories that run the statement ([K2]).
    reach: Formula,
    /// The terms of the names that those histories see.
    env: Env,
    /// The same names, for a counterexample ([M2]).
    visible: VisibleVars,
    /// Whether the statement is in the body of a loop.
    in_loop: bool,
}

/// What a statement leaves of the histories `Lᵢ` for the statement after it
/// ([K3]).
enum Flow {
    /// The statement decides nothing and ends nothing: `Lᵢ₊₁ = Lᵢ`.
    On,
    /// A decision with the disjunction of its alternatives:
    /// `Lᵢ₊₁ = Lᵢ ∧ (gᵢ → d.a₁ ∨ … ∨ d.aₙ)`.
    Decided(Formula),
    /// A terminator: `Lᵢ₊₁ = Lᵢ ∧ ¬gᵢ`.
    Ended,
}

/// A decision while its alternatives are checked.
struct Deciding<'d> {
    operation: &'d Operation,
    arguments: &'d [Expr],
    contract: Vec<Alternative>,
    /// The terms of the operands before the operation ran.
    old: Vec<LinearTerm>,
    /// The same after it ran: they differ where it wrote through an `&~`
    /// operand.
    post: Vec<LinearTerm>,
    /// The symbols, where the operation is a pure one ([S5], [I10]), and
    /// their arguments.
    pure: Option<(Pure, Vec<LinearTerm>)>,
    /// Where the decided value is a captured outcome: its captures ([I12]).
    captures: Option<Vec<(Formula, CapturedInfo)>>,
    /// What the callable parameters of the control decided stand for
    /// ([I8]).
    callables: Vec<Option<Given>>,
}

/// Whose symbols the alternative and the payload of a pure operation are
/// ([I10]).
enum Pure {
    /// A control's, by its id.
    Control(ControlId),
    /// A built-in operation's, by its name at the types of its operands.
    Builtin(String),
    /// A control parameter's of the control being checked, by its index.
    Parameter(usize),
}

impl Pure {
    fn alternative(&self, args: Vec<LinearTerm>) -> AtomTerm {
        match self {
            Pure::Control(control) => AtomTerm::PureAlt(*control, args),
            Pure::Builtin(name) => {
                AtomTerm::Operation(OperationSymbol::Alternative(name.clone()), args)
            }
            Pure::Parameter(index) => {
                AtomTerm::Parameter(ParameterSymbol::Alternative(*index), args)
            }
        }
    }

    fn payload(&self, alternative: usize, field: usize, args: Vec<LinearTerm>) -> AtomTerm {
        match self {
            Pure::Control(control) => AtomTerm::PurePay(*control, alternative, field, args),
            Pure::Builtin(name) => AtomTerm::Operation(
                OperationSymbol::Payload(name.clone(), alternative, field),
                args,
            ),
            Pure::Parameter(index) => {
                AtomTerm::Parameter(ParameterSymbol::Payload(*index, alternative, field), args)
            }
        }
    }
}

/// The pure built-in operations that `body` decides at more than one site,
/// each at the types of its operands. The built-in operations of one
/// alternative give no payload that a symbol could speak of. A symbol that one site applies stands
/// in no other fact, so it could not change an answer: its facts can be true
/// whatever the others say. Nor could one of `swap` or `slide`. Neither gives
/// a payload, and which alternative it selects follows from the indices and
/// the length, as the facts of its contract say.
fn asked_again(program: &Program, body: &ControlBody) -> BTreeSet<String> {
    let mut asked = BTreeSet::new();
    let mut again = BTreeSet::new();
    for statement in body.bodies.iter().flat_map(|body| &body.statements) {
        if let Command::Decide {
            op_kind: Operation::Builtin { op, contract, .. },
            arguments,
            ..
        } = &statement.command
            && contract.len() > 1
            && !matches!(op, BuiltinOp::Swap | BuiltinOp::Slide)
            && let Some(name) = program.pure_builtin(*op, contract, arguments)
            && !asked.insert(name.clone())
        {
            again.insert(name);
        }
    }
    again
}

/// The ownership of every name where a statement of the `B₁` of a lexical
/// boundary may fault ([F5]).
#[derive(Clone)]
struct FaultState {
    /// `Rₖ` of the statement.
    reach: Formula,
    defined: Vec<Formula>,
    moved: Vec<Formula>,
}

struct BodyChecker<'a> {
    program: &'a Program,
    owner_name: String,
    allowed_uses: Vec<String>,
    contract: Vec<Alternative>,
    param_types: Vec<Type>,
    body: &'a ControlBody,
    boundary_may_fault: &'a [bool],
    /// The pure built-in operations whose symbols are written ([I10]).
    asked_again: BTreeSet<String>,
    solver: Solver,
    /// BDD variable index for each `(SiteId, alternative_position)`.
    site_atoms: Vec<Vec<usize>>,
    /// The same for each alternative of a capture, where policies are checked
    /// ([PL1]).
    capture_atoms: CaptureAtoms,
    /// `D(x)` for each `VarId` ([7.4]).
    defined: Vec<Formula>,
    /// `M(x)` for each `VarId` ([7.4]).
    moved: Vec<Formula>,
    /// Disjoint `(history_guard, logical_term_id)` versions of each `VarId` ([I1], [N5]).
    versions: Vec<Vec<(Formula, TermId)>>,
    /// Entry logical terms for the control/boundary parameters ([P4]).
    entry_parameters: Vec<LinearTerm>,
    /// The symbols of the callable parameters of the control ([I8],
    /// [I10]): it is checked once, for every operand it may be given.
    own_callables: Vec<Option<Given>>,
    /// Constant local map ([I3]).
    constants: BTreeMap<VarId, Int>,
    /// Captured operation metadata for outcome variables ([I12]).
    captured: BTreeMap<VarId, Vec<(Formula, CapturedInfo)>>,
    /// Frozen place(s) abbreviated by a local borrow variable ([I7], [I9]).
    local_borrows: BTreeMap<VarId, Vec<(Formula, FrozenPlace)>>,
    /// Underlying loan root variables held by each borrow/view variable ([I9]).
    var_loan_roots: Vec<Vec<(Formula, VarId)>>,
    /// Recorded `Rᵢ` for each `(BodyId, stmt_idx)` for Pass 2 loan checking.
    stmt_r: BTreeMap<(BodyId, usize), Formula>,
    /// [TK3]: available sets use their loans even with no later mention.
    available_sets: BTreeMap<(BodyId, usize), BTreeMap<VarId, Formula>>,
    /// Recorded visible variables at `(BodyId, stmt_idx)` for Pass 2 counterexamples.
    stmt_visible: BTreeMap<(BodyId, usize), VisibleVars>,
    /// What the sets in scope say at each `await` ([PL5]).
    around: BTreeMap<StatementPlace, Around>,
    /// Recorded fallthrough `live` at end of lexical boundary `B₁` for Pass 2.
    boundary_fallthrough_live: BTreeMap<BodyId, Formula>,
    /// Entry availability snapshot `D(v) ∧ ¬M(v)` per loop body ([O6]).
    loop_entry_avail: BTreeMap<BodyId, Vec<Formula>>,
    /// Stack of enclosing active body scopes (outermost first).
    active_scopes: Vec<BodyId>,
    /// The leaves found so far in each loop whose body is being checked
    /// ([K8]).
    leaves: BTreeMap<BodyId, Vec<Leave>>,
    /// Whether this scope permits faults (`faults` signature or inside `B₁`).
    permits_faults: bool,
    /// Whether currently checking a `contingency` body `B₂` ([F5], [F6]).
    in_contingency: bool,
    /// Retained variables in a named boundary `B₁` ([F6]).
    retained_vars: Vec<VarId>,
    /// Set to `true` when checking a named boundary's `B₂` and a feasible
    /// `escalate` or `fault` occurs ([F6]).
    boundary_can_fault: bool,
    /// For each lexical boundary whose `B₁` is being checked, innermost
    /// last: the states in which a statement of it may fault ([F5]).
    fault_frames: Vec<Vec<FaultState>>,
    /// While the `B₂` of a lexical boundary is checked: the states in which
    /// its `B₁` may fault, and the number of scopes around the boundary.
    after_fault: Option<(Vec<FaultState>, usize)>,
    /// Whether this body is the work of a named boundary, and whether a
    /// statement of it that no lexical boundary encloses may fault on a
    /// history that can happen: the contingency runs on nothing else
    /// ([F6], [P6]).
    named_work: bool,
    work_can_fault: bool,
    /// What each lexical boundary whose `B₁` is being checked has in its
    /// care, with the body of that `B₁` ([E-Boundary]).
    care: Vec<(BodyId, Vec<VarId>)>,
    /// Whether the body is the contingency of a named boundary, which
    /// nothing encloses ([F6]).
    named_contingency: bool,
    certificates: &'a mut Proofs,
    warnings: &'a mut Vec<crate::surface::Warning>,
    /// The line of the statement being checked.
    at_line: u32,
    /// The first question that got no verdict: a limit ([J6]), a fault of
    /// the procedure ([M1]) or a certificate that the kernel refused
    /// ([V1]). It is reported in place of whatever the body's check
    /// concludes, since that may rest on the missing answer.
    trouble: Option<Error>,
}

impl<'a> BodyChecker<'a> {
    /// The result of checking the body, unless a question got no verdict.
    fn settle<T>(&mut self, result: Result<T, Error>) -> Result<T, Error> {
        match self.trouble.take() {
            Some(trouble) => Err(trouble),
            None => result,
        }
    }

    /// [`Proofs::has_no_model`] for the body being checked. Without a verdict
    /// the answer is no, and the trouble is noted.
    fn has_no_model(&mut self, negated: Formula, clause: &'static str, about: &str) -> bool {
        let at = (self.owner_name.as_str(), self.at_line);
        let answer = self
            .certificates
            .has_no_model(&mut self.solver, negated, at, clause, about);
        answer.unwrap_or_else(|trouble| {
            self.trouble.get_or_insert(trouble);
            false
        })
    }

    fn atom(&mut self, site: SiteId, alt_pos: usize) -> Formula {
        let var = self.site_atoms[site][alt_pos];
        self.solver.bdd.variable(var)
    }

    /// Ends the check of the body, and keeps what the later checks read of
    /// it.
    fn close(self) {
        let certificates = self.certificates;
        if certificates.policed {
            let kept = policies::Kept {
                site_atoms: self.site_atoms,
                capture_atoms: self.capture_atoms,
                around: self.around,
                visible: self.stmt_visible,
            };
            certificates.kept.insert(certificates.bodies.len(), kept);
        }
        certificates.close_body(self.solver);
    }

    fn alloc_var_term(&mut self, var: VarId) -> TermId {
        let info = &self.body.vars[var];
        alloc_type_term_in(&mut self.solver, info.name.clone(), &info.ty)
    }

    fn alloc_type_term(&mut self, name: &str, ty: &Type) -> TermId {
        alloc_type_term_in(&mut self.solver, name.to_string(), ty)
    }

    fn set_version(&mut self, var: VarId, guard: Formula, term_id: TermId) {
        let mut updated = Vec::new();
        for (old_guard, old_term) in self.versions[var].drain(..) {
            let remaining = self.solver.bdd.minus(old_guard, guard);
            if remaining != bdd::FALSE {
                updated.push((remaining, old_term));
            }
        }
        if guard != bdd::FALSE {
            updated.push((guard, term_id));
        }
        self.versions[var] = updated;
    }

    fn avail(&mut self, var: VarId) -> Formula {
        let not_moved = self.solver.bdd.not(self.moved[var]);
        self.solver.bdd.and(self.defined[var], not_moved)
    }

    fn is_feasible(&mut self, guard: Formula) -> bool {
        if guard == bdd::FALSE {
            return false;
        }
        !self.has_no_model(guard, "N1", "whether a history is feasible")
    }

    /// Latest version of a defined name, joining its guarded versions as needed.
    fn current_version(&mut self, var: VarId) -> TermId {
        if self.versions[var].len() == 1 {
            self.versions[var][0].1
        } else {
            let mux = self.alloc_var_term(var);
            let entries = self.versions[var].clone();
            let values = entries.iter().map(|&(h, tid)| (h, LinearTerm::var(tid)));
            self.solver.name_stands_for(mux, values.collect());
            let mut union_guard = bdd::FALSE;
            for (h, tid) in entries {
                union_guard = self.solver.bdd.or(union_guard, h);
                self.solver.add_def_linear(h, mux, LinearTerm::var(tid));
            }
            self.versions[var] = vec![(union_guard, mux)];
            mux
        }
    }

    /// Builds an [`Env`] that maps each currently defined variable to its
    /// logical term (introducing a multiplexer variable when a variable has
    /// more than one version across histories, [I1]).
    fn current_env(&mut self) -> (Env, VisibleVars) {
        let mut locals = BTreeMap::new();
        let mut visible = Vec::new();
        for var in 0..self.body.vars.len() {
            if self.versions[var].is_empty() {
                continue;
            }
            let term_id = self.current_version(var);
            locals.insert(var, LinearTerm::var(term_id));
            // A callable parameter has no value to show ([W14]).
            if matches!(self.body.vars[var].ty, Type::Callable(_)) {
                continue;
            }
            // [`BodyChecker::current_version`] left one version.
            visible.push(Shown {
                name: self.body.vars[var].name.clone(),
                term: term_id,
                is_bool: *self.body.vars[var].ty.deref_type() == Type::Bool,
                on: self.versions[var][0].0,
            });
        }
        (
            Env {
                locals,
                parameters: self.entry_parameters.clone(),
                old_parameters: self.entry_parameters.clone(),
                fields: Vec::new(),
                constants: self.constants.clone(),
                callables: self.own_callables.clone(),
            },
            visible,
        )
    }

    fn check_available(
        &mut self,
        var: VarId,
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        let avail_var = self.avail(var);
        let msg = if self.moved[var] != bdd::FALSE {
            format!(
                "`{}` may not be available (unbound or already moved) on this history",
                self.body.vars[var].name
            )
        } else {
            format!(
                "`{}` may not be bound on this history",
                self.body.vars[var].name
            )
        };
        require_formula(
            &mut self.solver,
            r_i,
            avail_var,
            &self.owner_name,
            line,
            "O2",
            msg,
            visible_vars,
            in_loop,
            self.certificates,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn check_consume_expr(
        &mut self,
        expr: &Expr,
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        match expr {
            Expr::Var(VarRef::Local(id), expr_ty) => {
                self.check_available(*id, r_i, line, visible_vars, in_loop)?;
                let var_ty = &self.body.vars[*id].ty;
                if matches!(var_ty, Type::Ref(_, _)) && !matches!(expr_ty, Type::Ref(_, _)) {
                    // Dereferencing a borrow in a consumed slot never moves the
                    // borrow itself; only `copy` values may leave behind a borrow ([O3]).
                    if self.program.kind(expr_ty) != Kind::Copy && self.is_feasible(r_i) {
                        return Err(Error {
                            control: self.owner_name.clone(),
                            line,
                            clause: "O3",
                            message: format!(
                                "cannot move `{expr_ty}` value out through borrow `{}`",
                                self.body.vars[*id].name
                            ),
                            counterexample: None,
                        });
                    }
                } else if self.program.kind(var_ty) != Kind::Copy {
                    self.moved[*id] = self.solver.bdd.or(self.moved[*id], r_i);
                }
                Ok(())
            }
            Expr::Move(inner, _) => {
                self.check_consume_expr(inner, r_i, line, visible_vars, in_loop)
            }
            Expr::Field(base, _, _, fty) => {
                self.check_read_expr(base, r_i, line, visible_vars, in_loop)?;
                if self.program.kind(fty) != Kind::Copy && self.is_feasible(r_i) {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "O3",
                        message: "cannot move out of a struct field of non-copy type".to_string(),
                        counterexample: None,
                    });
                }
                Ok(())
            }
            Expr::Index(base, idx, ety) => {
                self.check_read_expr(base, r_i, line, visible_vars, in_loop)?;
                self.check_read_expr(idx, r_i, line, visible_vars, in_loop)?;
                if self.program.kind(ety) != Kind::Copy && self.is_feasible(r_i) {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "O3",
                        message: "cannot move out of a vector element of non-copy type".to_string(),
                        counterexample: None,
                    });
                }
                Ok(())
            }
            Expr::Struct(sid, items, _) => {
                if self.program.structs[*sid].is_view {
                    for item in items.iter().filter(|e| !e.lends()) {
                        self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                    }
                    for item in items.iter().filter(|e| e.lends()) {
                        self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                    }
                } else {
                    for item in items {
                        self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                    }
                }
                Ok(())
            }
            Expr::Variant(_, _, items, _) | Expr::Vector(items, _) => {
                for item in items {
                    self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                }
                Ok(())
            }
            // A box and a cell consume what they are made of, and
            // `contents` its cell ([E-Box], [E-Cell]).
            Expr::Box(inner, _) | Expr::Cell(inner, _) | Expr::Contents(inner, _) => {
                self.check_consume_expr(inner, r_i, line, visible_vars, in_loop)
            }
            Expr::Borrow(_, place, _) => {
                self.check_available(place.root, r_i, line, visible_vars, in_loop)?;
                for idx in place.steps.iter().flat_map(PlaceStep::exprs) {
                    self.check_read_expr(idx, r_i, line, visible_vars, in_loop)?;
                }
                Ok(())
            }
            other => self.check_read_expr(other, r_i, line, visible_vars, in_loop),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_read_expr(
        &mut self,
        expr: &Expr,
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        match expr {
            // What `cell(e)` or `contents(e)` gives where it is only read
            // is a temporary value, as a box is ([E-Temp]).
            Expr::Cell(inner, ty) | Expr::Contents(inner, ty) => {
                if self.program.kind(ty) == Kind::Must && self.is_feasible(r_i) {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "O3a",
                        message: "temporary value of kind `must` cannot be discarded".to_string(),
                        counterexample: None,
                    });
                }
                self.check_consume_expr(inner, r_i, line, visible_vars, in_loop)
            }
            // A call reads its arguments, and a lambda the names it
            // captures, which are available where the operation is
            // ([W15]).
            Expr::Apply(_, args, _) | Expr::Lambda(_, args, _) => {
                for arg in args {
                    self.check_read_expr(arg, r_i, line, visible_vars, in_loop)?;
                }
                Ok(())
            }
            Expr::Callee(..) => Ok(()),
            Expr::Boolean(_)
            | Expr::Integer(_, _)
            | Expr::Float(_, _)
            | Expr::String(_)
            | Expr::Old(_, _)
            | Expr::EmptyMap(_)
            | Expr::TasksEmpty(_, _)
            | Expr::UsizeMax => Ok(()),
            // [TK2]: `count(x)` asks for `x` ([O2]).
            Expr::Var(VarRef::Local(id), _) | Expr::Count(id) => {
                self.check_available(*id, r_i, line, visible_vars, in_loop)
            }
            Expr::Var(_, _) => Ok(()),
            Expr::Borrow(_, place, _) => {
                self.check_available(place.root, r_i, line, visible_vars, in_loop)?;
                for idx in place.steps.iter().flat_map(PlaceStep::exprs) {
                    self.check_read_expr(idx, r_i, line, visible_vars, in_loop)?;
                }
                Ok(())
            }
            Expr::Struct(sid, items, ty) => {
                if self.program.kind(ty) == Kind::Must && self.is_feasible(r_i) {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "O3a",
                        message: "temporary value of kind `must` cannot be discarded".to_string(),
                        counterexample: None,
                    });
                }
                if self.program.structs[*sid].is_view {
                    for item in items.iter().filter(|e| !e.lends()) {
                        self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                    }
                    for item in items.iter().filter(|e| e.lends()) {
                        self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                    }
                } else {
                    for item in items {
                        self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                    }
                }
                Ok(())
            }
            Expr::Variant(_, _, items, ty) | Expr::Vector(items, ty) => {
                if self.program.kind(ty) == Kind::Must && self.is_feasible(r_i) {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "O3a",
                        message: "temporary value of kind `must` cannot be discarded".to_string(),
                        counterexample: None,
                    });
                }
                for item in items {
                    self.check_consume_expr(item, r_i, line, visible_vars, in_loop)?;
                }
                Ok(())
            }
            Expr::Box(inner, ty) => {
                if self.program.kind(ty) == Kind::Must && self.is_feasible(r_i) {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "O3a",
                        message: "temporary value of kind `must` cannot be discarded".to_string(),
                        counterexample: None,
                    });
                }
                self.check_consume_expr(inner, r_i, line, visible_vars, in_loop)
            }
            Expr::Move(inner, _)
            | Expr::Field(inner, _, _, _)
            | Expr::Len(inner)
            | Expr::Clone(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Trim(inner)
            | Expr::Negate(inner, _)
            | Expr::Convert(inner, _)
            | Expr::FloatNegate(inner, _)
            | Expr::ToFloat(inner, _)
            | Expr::Not(inner) => self.check_read_expr(inner, r_i, line, visible_vars, in_loop),
            Expr::Index(l, r, _)
            | Expr::Arithmetic(_, l, r, _)
            | Expr::FloatArithmetic(_, l, r, _)
            | Expr::Total(_, _, l, r, _)
            | Expr::Compare(_, l, r)
            | Expr::And(l, r)
            | Expr::ScalarBoundary(l, r)
            | Expr::Or(l, r) => {
                self.check_read_expr(l, r_i, line, visible_vars, in_loop)?;
                self.check_read_expr(r, r_i, line, visible_vars, in_loop)
            }
            Expr::Cond(_, c, l, r, _) => {
                self.check_read_expr(c, r_i, line, visible_vars, in_loop)?;
                self.check_read_expr(l, r_i, line, visible_vars, in_loop)?;
                self.check_read_expr(r, r_i, line, visible_vars, in_loop)
            }
            Expr::TextJoin(args) | Expr::Call(_, args, _) => {
                for arg in args {
                    self.check_read_expr(arg, r_i, line, visible_vars, in_loop)?;
                }
                Ok(())
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_reads(
        &mut self,
        expr: &Expr,
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        let mut vars = Vec::new();
        collect_read_vars(expr, &mut vars);
        for var in vars {
            self.check_available(var, r_i, line, visible_vars, in_loop)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn check_operands_o0(
        &mut self,
        arguments: &[Expr],
        _param_types: Option<&[Type]>,
        r_i: Formula,
        env: &Env,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        // [O0] Pass 1: non-lending operands (`!arg.lends()`, matching [E-Operands]) left to right.
        for arg in arguments {
            if !arg.lends() {
                check_expr_obligations(
                    self.program,
                    &mut self.solver,
                    arg,
                    r_i,
                    env,
                    &self.owner_name,
                    line,
                    visible_vars,
                    in_loop,
                    self.certificates,
                )?;
                self.check_consume_expr(arg, r_i, line, visible_vars, in_loop)?;
            }
        }
        // [O0] Pass 2: lending operands left to right.
        for arg in arguments {
            if arg.lends() {
                check_expr_obligations(
                    self.program,
                    &mut self.solver,
                    arg,
                    r_i,
                    env,
                    &self.owner_name,
                    line,
                    visible_vars,
                    in_loop,
                    self.certificates,
                )?;
                self.check_consume_expr(arg, r_i, line, visible_vars, in_loop)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn check_scope_obligations(
        &mut self,
        scope_bodies: &[BodyId],
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        if r_i == bdd::FALSE {
            return Ok(());
        }
        for var in 0..self.body.vars.len() {
            if !scope_bodies.contains(&self.body.vars[var].body) {
                continue;
            }
            if self.program.kind(&self.body.vars[var].ty) != Kind::Must {
                continue;
            }
            let avail_var = self.avail(var);
            let live_must = self.solver.bdd.and(r_i, avail_var);
            require_entailment(
                &mut self.solver,
                live_must,
                &self.owner_name,
                line,
                "O5",
                format!(
                    "`{}` holds an unconsumed obligation when its scope ends",
                    self.body.vars[var].name
                ),
                visible_vars,
                in_loop,
                self.certificates,
            )?;
        }
        // [E-Boundary]: what a boundary has in its care ends with the scope
        // of its `B₁`, and nothing can consume it there.
        for (work, cared) in self.care.clone() {
            if !scope_bodies.contains(&work) {
                continue;
            }
            for var in cared {
                if self.program.kind(&self.body.vars[var].ty) != Kind::Must {
                    continue;
                }
                require_entailment(
                    &mut self.solver,
                    r_i,
                    &self.owner_name,
                    line,
                    "O5",
                    format!(
                        "`{}`, which the boundary has in its care, holds an unconsumed obligation when the work of the boundary ends",
                        self.body.vars[var].name
                    ),
                    visible_vars,
                    in_loop,
                    self.certificates,
                )?;
            }
        }
        Ok(())
    }

    /// Runs the check of a terminator once for each state in which the `B₁`
    /// of the boundary may have faulted, with the names around the boundary
    /// as they were then ([F5]). Outside the `B₂` of a lexical boundary it
    /// runs the check once, as things are.
    fn for_each_fault_state(
        &mut self,
        r_i: Formula,
        mut check: impl FnMut(&mut Self, Formula) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let Some((states, around)) = self.after_fault.clone() else {
            return check(self, r_i);
        };
        let outer: Vec<VarId> = (0..self.body.vars.len())
            .filter(|&var| self.active_scopes[..around].contains(&self.body.vars[var].body))
            .collect();
        let (defined, moved) = (self.defined.clone(), self.moved.clone());
        for state in &states {
            for &var in &outer {
                self.defined[var] = state.defined[var];
                self.moved[var] = state.moved[var];
            }
            let reach = self.solver.bdd.and(r_i, state.reach);
            check(self, reach)?;
            self.defined.clone_from(&defined);
            self.moved.clone_from(&moved);
        }
        Ok(())
    }

    /// [F1], [F6]: nothing encloses a statement of the contingency of a
    /// named boundary, so a call there must not fault.
    fn check_call_enclosed(
        &mut self,
        callee: &str,
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        if !self.named_contingency {
            return Ok(());
        }
        require_entailment(
            &mut self.solver,
            r_i,
            &self.owner_name,
            line,
            "F1",
            format!(
                "`{callee}` may fault, and nothing encloses a call in the contingency of a named boundary"
            ),
            visible_vars,
            in_loop,
            self.certificates,
        )
    }

    fn check_may_fault(
        &mut self,
        r_i: Formula,
        line: u32,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        // [F1]: Control or enclosing boundary permits faults.
        if !self.permits_faults {
            require_entailment(
                &mut self.solver,
                r_i,
                &self.owner_name,
                line,
                "F1",
                format!(
                    "`{}` may fault here without declaring `faults`",
                    self.owner_name
                ),
                visible_vars,
                in_loop,
                self.certificates,
            )?;
        }
        // In the `B₂` of a lexical boundary the names around the boundary
        // are as they were where `B₁` faulted, and [F6] and [F2] were
        // required of them there ([F5]).
        let around = self.after_fault.as_ref().map_or(0, |(_, around)| *around);
        let retained = if self.after_fault.is_some() {
            Vec::new()
        } else {
            self.retained_vars.clone()
        };
        // [F6]: In a named boundary's `B₁`, every retained parameter stays available at a fault.
        for &ret_var in &retained {
            let avail_ret = self.avail(ret_var);
            require_formula(
                &mut self.solver,
                r_i,
                avail_ret,
                &self.owner_name,
                line,
                "F6",
                format!(
                    "retained parameter `{}` may already be moved where a fault can occur",
                    self.body.vars[ret_var].name
                ),
                visible_vars,
                in_loop,
                self.certificates,
            )?;
        }
        // [F2]: Every non-fault-releasable name in scope must already be consumed.
        for var in 0..self.body.vars.len() {
            if !self.active_scopes[around..].contains(&self.body.vars[var].body) {
                continue;
            }
            if self.retained_vars.contains(&var) {
                continue;
            }
            if self.program.is_fault_releasable(&self.body.vars[var].ty) {
                continue;
            }
            let avail_var = self.avail(var);
            let live_non_rel = self.solver.bdd.and(r_i, avail_var);
            require_entailment(
                &mut self.solver,
                live_non_rel,
                &self.owner_name,
                line,
                "F2",
                format!(
                    "`{}` holds a non-fault-releasable value where a fault can occur",
                    self.body.vars[var].name
                ),
                visible_vars,
                in_loop,
                self.certificates,
            )?;
        }
        // [F5]: the contingency of the boundary around this statement begins
        // in the state of this fault. A statement of a `B₂` faults in the
        // states in which its own `B₁` did.
        if let Some(frame) = self.fault_frames.len().checked_sub(1) {
            let states = match self.after_fault.clone() {
                Some((states, _)) => states
                    .into_iter()
                    .map(|state| FaultState {
                        reach: self.solver.bdd.and(r_i, state.reach),
                        ..state
                    })
                    .collect(),
                None => vec![FaultState {
                    reach: r_i,
                    defined: self.defined.clone(),
                    moved: self.moved.clone(),
                }],
            };
            self.fault_frames[frame].extend(states);
        } else if self.named_work && !self.work_can_fault && self.is_feasible(r_i) {
            self.work_can_fault = true;
        }
        Ok(())
    }

    fn check_effects(
        &mut self,
        effects: &[String],
        op_name: &str,
        r_i: Formula,
        line: u32,
    ) -> Result<(), Error> {
        let mut checked_feasible = None;
        for effect in effects {
            if !self.allowed_uses.contains(effect) {
                let feasible = *checked_feasible.get_or_insert_with(|| self.is_feasible(r_i));
                if feasible {
                    return Err(Error {
                        control: self.owner_name.clone(),
                        line,
                        clause: "F3",
                        message: format!(
                            "`{op_name}` uses effect `{effect}`, which `{}` does not allow",
                            self.owner_name
                        ),
                        counterexample: None,
                    });
                }
            }
        }
        Ok(())
    }

    fn bind_value_term(&mut self, var: VarId, r_i: Formula, val_term: LinearTerm) -> TermId {
        let term_id = self.alloc_var_term(var);
        if *self.body.vars[var].ty.deref_type() == Type::Bool {
            let b = self.solver.le(&LinearTerm::from_i128(1), &val_term);
            self.solver.add_def_bool(r_i, term_id, b);
        } else {
            self.solver
                .name_stands_for(term_id, vec![(r_i, val_term.clone())]);
            self.solver.add_def_linear(r_i, term_id, val_term);
        }
        self.set_version(var, r_i, term_id);
        term_id
    }

    fn bind_value(&mut self, var: VarId, r_i: Formula, expr: &Expr, env: &Env) -> TermId {
        let term_id = self.alloc_var_term(var);
        if *self.body.vars[var].ty.deref_type() == Type::Bool {
            let phi = translate_formula(self.program, &mut self.solver, expr, env);
            self.solver.add_def_bool(r_i, term_id, phi);
        } else {
            let val_term = translate_term(self.program, &mut self.solver, expr, env);
            self.solver
                .name_stands_for(term_id, vec![(r_i, val_term.clone())]);
            self.solver.add_def_linear(r_i, term_id, val_term);
        }
        self.set_version(var, r_i, term_id);
        term_id
    }

    fn var_in_body_tree(&self, var: VarId, root_body: BodyId) -> bool {
        let mut cur = Some(self.body.vars[var].body);
        while let Some(b) = cur {
            if b == root_body {
                return true;
            }
            cur = self.body.bodies[b].parent;
        }
        false
    }

    fn bind_local_borrow(&mut self, var: VarId, r_i: Formula, place: &Place, env: &Env) {
        if r_i == bdd::FALSE {
            return;
        }
        let tail = freeze_place(self.program, &mut self.solver, place, env);
        if let Some(parent_entries) = self.local_borrows.get(&place.root).cloned() {
            let mut covered = bdd::FALSE;
            let dest = self.local_borrows.entry(var).or_default();
            for (bg, parent_fp) in &parent_entries {
                let g = self.solver.bdd.and(r_i, *bg);
                if g != bdd::FALSE {
                    covered = self.solver.bdd.or(covered, g);
                    let mut combined_steps = parent_fp.steps.clone();
                    combined_steps.extend(tail.steps.clone());
                    dest.push((
                        g,
                        FrozenPlace {
                            root: parent_fp.root,
                            root_ty: parent_fp.root_ty.clone(),
                            steps: combined_steps,
                        },
                    ));
                }
            }
            let rest = self.solver.bdd.minus(r_i, covered);
            if rest != bdd::FALSE {
                dest.push((rest, tail));
            }
        } else {
            self.local_borrows.entry(var).or_default().push((r_i, tail));
        }
    }

    fn push_var_loan_root(&mut self, var: VarId, guard: Formula, root_v: VarId) {
        if guard == bdd::FALSE {
            return;
        }
        let entries = &mut self.var_loan_roots[var];
        for (eg, rv) in entries.iter_mut() {
            if *rv == root_v {
                *eg = self.solver.bdd.or(*eg, guard);
                return;
            }
        }
        entries.push((guard, root_v));
    }

    fn expr_loan_roots(&mut self, expr: &Expr, r_i: Formula) -> Vec<(Formula, VarId)> {
        let mut out = Vec::new();
        if r_i == bdd::FALSE {
            return out;
        }
        match expr {
            // [I7]: a write through an opening gives no name a new value.
            Expr::Borrow(_, place, _) if opens(place) => {}
            Expr::Borrow(_, place, _) => {
                out.push((r_i, place.root));
                for (lg, rv) in self.var_loan_roots[place.root].clone() {
                    let g = self.solver.bdd.and(r_i, lg);
                    if g != bdd::FALSE {
                        out.push((g, rv));
                    }
                }
            }
            Expr::Var(VarRef::Local(id), ty) if self.program.contains_borrow_or_view(ty) => {
                out.push((r_i, *id));
                for (lg, rv) in self.var_loan_roots[*id].clone() {
                    let g = self.solver.bdd.and(r_i, lg);
                    if g != bdd::FALSE {
                        out.push((g, rv));
                    }
                }
            }
            Expr::Field(base, _, _, ty) if self.program.contains_borrow_or_view(ty) => {
                return self.expr_loan_roots(base, r_i);
            }
            Expr::Struct(sid, fields, _) if self.program.structs[*sid].is_view => {
                for field in fields {
                    out.extend(self.expr_loan_roots(field, r_i));
                }
            }
            Expr::Move(inner, _) => return self.expr_loan_roots(inner, r_i),
            _ => {}
        }
        out
    }

    fn record_expr_loan_roots(&mut self, dest_var: VarId, expr: &Expr, guard: Formula) {
        if !self
            .program
            .contains_borrow_or_view(&self.body.vars[dest_var].ty)
        {
            return;
        }
        let roots = self.expr_loan_roots(expr, guard);
        for (lg, rv) in roots {
            self.push_var_loan_root(dest_var, lg, rv);
        }
    }

    fn invalidate_loan_roots(&mut self, var: VarId, guard: Formula) {
        if guard == bdd::FALSE
            || !self
                .program
                .contains_borrow_or_view(&self.body.vars[var].ty)
        {
            return;
        }
        let local_fps: Vec<VarId> = self
            .local_borrows
            .get(&var)
            .map(|entries| entries.iter().map(|(_, fp)| fp.root).collect())
            .unwrap_or_default();
        let roots = self.var_loan_roots[var].clone();
        for (lg, root_v) in roots {
            if root_v == var || local_fps.contains(&root_v) {
                continue;
            }
            let g = self.solver.bdd.and(guard, lg);
            if g != bdd::FALSE
                && self.defined[root_v] != bdd::FALSE
                && self.active_scopes.contains(&self.body.vars[root_v].body)
            {
                let fresh_tid = self.alloc_var_term(root_v);
                self.set_version(root_v, g, fresh_tid);
            }
        }
    }

    fn refresh_dependent_local_borrows(&mut self, written_root: VarId, guard: Formula) {
        if guard == bdd::FALSE {
            return;
        }
        let mut raw_deps: Vec<(VarId, Formula, FrozenPlace)> = Vec::new();
        for (&lb_var, entries) in &self.local_borrows {
            if self.defined[lb_var] == bdd::FALSE
                || !self.active_scopes.contains(&self.body.vars[lb_var].body)
            {
                continue;
            }
            for (bg, fp) in entries {
                if fp.root == written_root {
                    raw_deps.push((lb_var, *bg, fp.clone()));
                }
            }
        }
        let mut dependents: Vec<(VarId, Formula, FrozenPlace)> = Vec::new();
        for (lb_var, bg, fp) in raw_deps {
            let g = self.solver.bdd.and(guard, bg);
            if g != bdd::FALSE {
                dependents.push((lb_var, g, fp));
            }
        }
        if dependents.is_empty() {
            return;
        }
        let (env, _) = self.current_env();
        let root_term = env
            .locals
            .get(&written_root)
            .cloned()
            .unwrap_or_else(|| LinearTerm::from_i128(0));
        for (lb_var, g, fp) in dependents {
            let mut sub_term = root_term.clone();
            for step in &fp.steps {
                match step {
                    FrozenStep::Field(sid, fidx, fty) => {
                        sub_term =
                            translate_field_term(&mut self.solver, sub_term, *sid, *fidx, fty);
                    }
                    FrozenStep::Index(idx_t, ety) => {
                        sub_term =
                            translate_index_term(&mut self.solver, sub_term, idx_t.clone(), ety);
                    }
                }
            }
            let _ = self.bind_value_term(lb_var, g, sub_term);
        }
    }

    fn invalidate_exclusive_operand(&mut self, arg: &Expr, guard: Formula, env: &Env) {
        if guard == bdd::FALSE {
            return;
        }
        match arg {
            Expr::Borrow(BorrowMode::Exclusive, place, _) => {
                let z_tid = self.alloc_type_term("_mut", &place.ty);
                self.write_place(place, guard, LinearTerm::var(z_tid), env, true);
            }
            Expr::Var(VarRef::Local(vid), ty) if self.program.has_exclusive_borrow(ty) => {
                if matches!(ty, Type::Ref(BorrowMode::Exclusive, _)) {
                    let inner_ty = ty.deref_type();
                    let z_tid = self.alloc_type_term("_mut", inner_ty);
                    let place = Place {
                        root: *vid,
                        root_ty: ty.clone(),
                        steps: Vec::new(),
                        ty: inner_ty.clone(),
                    };
                    self.write_place(&place, guard, LinearTerm::var(z_tid), env, true);
                } else {
                    let fresh_tid = self.alloc_var_term(*vid);
                    self.set_version(*vid, guard, fresh_tid);
                    self.invalidate_loan_roots(*vid, guard);
                }
            }
            Expr::Struct(sid, fields, _) if self.program.structs[*sid].is_view => {
                for field in fields {
                    if self.program.has_exclusive_borrow(&field.ty()) {
                        self.invalidate_exclusive_operand(field, guard, env);
                    }
                }
            }
            Expr::Move(inner, _) => self.invalidate_exclusive_operand(inner, guard, env),
            _ => {}
        }
    }

    fn close_modified_with_borrows(&self, vars: &mut BTreeSet<VarId>) {
        let mut stack: Vec<VarId> = vars.iter().copied().collect();
        while let Some(v) = stack.pop() {
            if let Some(entries) = self.local_borrows.get(&v) {
                for (_, fp) in entries {
                    if vars.insert(fp.root) {
                        stack.push(fp.root);
                    }
                }
            }
            for (_, rv) in &self.var_loan_roots[v] {
                if vars.insert(*rv) {
                    stack.push(*rv);
                }
            }
        }
    }

    fn collect_loop_again_root_vars(&mut self, loop_body: BodyId, r_i: Formula) {
        let Some(head) = self.body.bodies[loop_body].head.clone() else {
            return;
        };
        let mut collected: Vec<Vec<VarId>> = vec![Vec::new(); head.parameters.len()];
        self.scan_again_roots_in_body(loop_body, loop_body, &mut collected);
        for (&lp_var, raw_roots) in head.parameters.iter().zip(collected) {
            if !self
                .program
                .contains_borrow_or_view(&self.body.vars[lp_var].ty)
            {
                continue;
            }
            let mut root_set: BTreeSet<VarId> = raw_roots.into_iter().collect();
            self.close_modified_with_borrows(&mut root_set);
            for rv in root_set {
                if !self.var_in_body_tree(rv, loop_body) {
                    self.push_var_loan_root(lp_var, r_i, rv);
                }
            }
        }
    }

    fn scan_again_roots_in_body(
        &self,
        cur_body: BodyId,
        target_loop: BodyId,
        out: &mut [Vec<VarId>],
    ) {
        fn collect_expr_vars(expr: &Expr, out: &mut Vec<VarId>) {
            match expr {
                Expr::Borrow(_, place, _) => out.push(place.root),
                Expr::Var(VarRef::Local(id), _) => out.push(*id),
                Expr::Field(base, _, _, _) | Expr::Move(base, _) => collect_expr_vars(base, out),
                Expr::Struct(_, fields, _) => {
                    for f in fields {
                        collect_expr_vars(f, out);
                    }
                }
                _ => {}
            }
        }
        for stmt in &self.body.bodies[cur_body].statements {
            match &stmt.command {
                Command::Again { body, arguments } if *body == target_loop => {
                    for (slot, arg) in out.iter_mut().zip(arguments) {
                        collect_expr_vars(arg, slot);
                    }
                }
                Command::Loop { body: inner, .. } => {
                    self.scan_again_roots_in_body(*inner, target_loop, out);
                }
                Command::Boundary {
                    body: b1,
                    contingency: b2,
                    ..
                } => {
                    self.scan_again_roots_in_body(*b1, target_loop, out);
                    self.scan_again_roots_in_body(*b2, target_loop, out);
                }
                _ => {}
            }
        }
    }

    fn apply_place_write(&mut self, place: &Place, guard: Formula, new_val: LinearTerm, env: &Env) {
        self.write_place(place, guard, new_val, env, false);
    }

    fn write_place(
        &mut self,
        place: &Place,
        guard: Formula,
        new_val: LinearTerm,
        env: &Env,
        cumulative: bool,
    ) {
        // [I7]: a write to the contents of a cell gives the cell, and what
        // holds it, no new logical name.
        if guard == bdd::FALSE || opens(place) {
            return;
        }
        // Alternative outcomes write from their common entry state. Multiple
        // exclusive operands of one call or spawn update the root in sequence.
        // In both cases index expressions denote their entry values.
        let root_term = |checker: &mut Self, var| {
            if cumulative {
                LinearTerm::var(checker.current_version(var))
            } else {
                env.lookup(VarRef::Local(var))
            }
        };
        let local_root_term = root_term(self, place.root);
        let local_root_ty = self.body.vars[place.root].ty.deref_type().clone();
        let updated_local = functional_update(
            self.program,
            &mut self.solver,
            local_root_term,
            &local_root_ty,
            &place.steps,
            new_val.clone(),
            env,
        );
        if let Some(entries) = self.local_borrows.get(&place.root).cloned() {
            let mut covered = bdd::FALSE;
            for (bg, frozen) in &entries {
                let g = self.solver.bdd.and(guard, *bg);
                if g == bdd::FALSE {
                    continue;
                }
                covered = self.solver.bdd.or(covered, g);
                let cur_root_term = root_term(self, frozen.root);
                let updated_sub = if place.steps.is_empty() {
                    new_val.clone()
                } else {
                    let mut sub_term = cur_root_term.clone();
                    let mut sub_ty = frozen.root_ty.deref_type().clone();
                    for fstep in &frozen.steps {
                        match fstep {
                            FrozenStep::Field(sid, fidx, fty) => {
                                sub_term = translate_field_term(
                                    &mut self.solver,
                                    sub_term,
                                    *sid,
                                    *fidx,
                                    fty,
                                );
                                sub_ty = fty.clone();
                            }
                            FrozenStep::Index(idx_t, ety) => {
                                sub_term = translate_index_term(
                                    &mut self.solver,
                                    sub_term,
                                    idx_t.clone(),
                                    ety,
                                );
                                sub_ty = ety.clone();
                            }
                        }
                    }
                    functional_update(
                        self.program,
                        &mut self.solver,
                        sub_term,
                        &sub_ty,
                        &place.steps,
                        new_val.clone(),
                        env,
                    )
                };
                let new_root = functional_update_frozen(
                    self.program,
                    &mut self.solver,
                    cur_root_term,
                    frozen.root_ty.deref_type(),
                    &frozen.steps,
                    updated_sub,
                );
                let _ = self.bind_value_term(frozen.root, g, new_root);
                self.invalidate_loan_roots(frozen.root, g);
                self.refresh_dependent_local_borrows(frozen.root, g);
            }
            let uncovered = self.solver.bdd.minus(guard, covered);
            if uncovered != bdd::FALSE {
                self.invalidate_loan_roots(place.root, uncovered);
            }
            let _ = self.bind_value_term(place.root, guard, updated_local);
            return;
        }
        let _ = self.bind_value_term(place.root, guard, updated_local);
        self.invalidate_loan_roots(place.root, guard);
        self.refresh_dependent_local_borrows(place.root, guard);
    }

    /// [I12]: the facts of a capture are facts of the value that was
    /// captured. On the histories `guard`, where the name gets another
    /// value, they are no longer facts of the name.
    fn forget_capture(&mut self, var: VarId, guard: Formula) {
        if let Some(entries) = self.captured.get_mut(&var) {
            let outside = self.solver.bdd.not(guard);
            for (captured_on, _) in entries.iter_mut() {
                *captured_on = self.solver.bdd.and(*captured_on, outside);
            }
            entries.retain(|(captured_on, _)| *captured_on != bdd::FALSE);
        }
    }

    /// [I12]: a captured outcome that is given to another name, by a bind
    /// or an assignment on the histories `guard`, takes the facts of its
    /// capture with it.
    fn carry_capture(&mut self, value: &Expr, to: VarId, guard: Formula) {
        let from = match value {
            Expr::Var(VarRef::Local(from), _) => *from,
            Expr::Move(inner, _) => match &**inner {
                Expr::Var(VarRef::Local(from), _) => *from,
                _ => return,
            },
            _ => return,
        };
        let Some(entries) = self.captured.get(&from).cloned() else {
            return;
        };
        for (captured_on, info) in entries {
            let on = self.solver.bdd.and(captured_on, guard);
            if on != bdd::FALSE {
                self.captured.entry(to).or_default().push((on, info));
            }
        }
    }

    /// A fresh name for a collection of the type `ty` after an operation
    /// that changes its shape.
    fn alloc_shape_term(&mut self, ty: &Type) -> TermId {
        let prefix = if matches!(ty, Type::Map(_, _)) {
            "_map"
        } else {
            "_vec"
        };
        self.alloc_type_term(prefix, ty)
    }

    /// What `push`, `pop`, `split_off`, `append`, `insert`, `remove` and
    /// `pop_first` say of their collection as it was (`old`) and as it is
    /// (`new`) on the alternative `alt_pos`: the conditions of the corpus
    /// prelude. On an alternative that leaves the collection as it was, `new`
    /// is `old`. `operands` are the terms of the operands as the operation
    /// took them (the first is the collection's, which `old` replaces), and
    /// `fields` those of the payload of the alternative.
    #[allow(clippy::too_many_arguments)]
    fn shape_facts(
        &mut self,
        op: BuiltinOp,
        old: &LinearTerm,
        new: &LinearTerm,
        operands: &[LinearTerm],
        fields: &[LinearTerm],
        alt_pos: usize,
        atom: Formula,
    ) {
        let len_old_id = self.solver.read_length(old);
        let len_new_id = self.solver.read_length(new);
        // The length of the vector that `append` consumes, and of the tail
        // that `split_off` gives.
        let len_other_id = match (op, alt_pos) {
            (BuiltinOp::Append, _) => operands.get(1).map(|other| self.solver.read_length(other)),
            (BuiltinOp::SplitOff, 0) => fields.first().map(|tail| self.solver.read_length(tail)),
            _ => None,
        };
        self.solver.instantiate_all();
        let len_old = LinearTerm::var(len_old_id);
        let len_new = LinearTerm::var(len_new_id);
        let one = LinearTerm::from_i128(1);
        // Where histories meet, the lengths there are compared (RC64).
        let length = match (op, alt_pos) {
            (BuiltinOp::Push, 0) | (BuiltinOp::Insert, 0) => Some(len_old.add(&one)),
            (BuiltinOp::Pop, 0) | (BuiltinOp::Remove, 0) | (BuiltinOp::PopFirst, 0) => {
                Some(len_old.sub(&one))
            }
            (BuiltinOp::Insert, _) => Some(len_old.clone()),
            (BuiltinOp::Append, _) => {
                len_other_id.map(|other| len_old.add(&LinearTerm::var(other)))
            }
            (BuiltinOp::SplitOff, 0) => operands.get(1).cloned(),
            _ => None,
        };
        if new != old
            && let Some(length) = length
        {
            self.solver.bound(len_new_id, &[(atom, length)]);
        }
        let fact = match (op, alt_pos) {
            (BuiltinOp::Push, 0) | (BuiltinOp::Insert, 0) => {
                self.solver.eq(&len_new, &len_old.add(&one))
            }
            (BuiltinOp::Pop, 0) | (BuiltinOp::Remove, 0) | (BuiltinOp::PopFirst, 0) => {
                let non_empty = self.solver.le(&one, &len_old);
                let shorter = self.solver.eq(&len_new, &len_old.sub(&one));
                self.solver.bdd.and(non_empty, shorter)
            }
            (BuiltinOp::Pop, _) | (BuiltinOp::PopFirst, _) => {
                let empty = self.solver.eq(&len_old, &LinearTerm::from_i128(0));
                let same = self.solver.eq(new, old);
                self.solver.bdd.and(empty, same)
            }
            (BuiltinOp::Insert, _) => {
                let non_empty = self.solver.le(&one, &len_old);
                let same_length = self.solver.eq(&len_new, &len_old);
                self.solver.bdd.and(non_empty, same_length)
            }
            (BuiltinOp::Remove, _) => self.solver.eq(new, old),
            (BuiltinOp::Append, _) => {
                let Some(len_other_id) = len_other_id else {
                    return;
                };
                let len_other = LinearTerm::var(len_other_id);
                self.solver.eq(&len_new, &len_old.add(&len_other))
            }
            // The exchange and the block move say the same of the vector:
            // both indices are within it and its length is kept where the
            // operation hits, equal indices leave it as it was, and a miss
            // has an index outside it and leaves it as it was (section 6.6).
            (BuiltinOp::Swap | BuiltinOp::Slide, _) => {
                let [_, left, right] = operands else { return };
                let left_in = self.solver.lt(left, &len_old);
                let right_in = self.solver.lt(right, &len_old);
                let both_in = self.solver.bdd.and(left_in, right_in);
                if alt_pos == 0 {
                    let same_length = self.solver.eq(&len_new, &len_old);
                    let same_index = self.solver.eq(left, right);
                    let same_value = self.solver.eq(new, old);
                    let self_swap = self.solver.bdd.implies(same_index, same_value);
                    let bounds_and_length = self.solver.bdd.and(both_in, same_length);
                    self.solver.bdd.and(bounds_and_length, self_swap)
                } else {
                    // A capture gives the post-state a fresh term. Relate
                    // that captured term back to the original vector on a miss.
                    let miss = self.solver.bdd.not(both_in);
                    let unchanged = self.solver.eq(new, old);
                    self.solver.bdd.and(miss, unchanged)
                }
            }
            (BuiltinOp::SplitOff, 0) => {
                let (Some(at), Some(len_tail_id)) = (operands.get(1), len_other_id) else {
                    return;
                };
                let len_tail = LinearTerm::var(len_tail_id);
                let kept = self.solver.eq(&len_new, at);
                let whole = self.solver.eq(&len_new.add(&len_tail), &len_old);
                self.solver.bdd.and(kept, whole)
            }
            (BuiltinOp::SplitOff, _) => {
                let Some(at) = operands.get(1) else {
                    return;
                };
                let beyond = self.solver.lt(&len_old, at);
                let same = self.solver.eq(new, old);
                self.solver.bdd.and(beyond, same)
            }
            // `push` has one alternative, and the others change no
            // collection.
            (BuiltinOp::Push, _)
            | (
                BuiltinOp::Promise
                | BuiltinOp::Give
                | BuiltinOp::Abandon
                | BuiltinOp::Take
                | BuiltinOp::Get
                | BuiltinOp::EntryAt
                | BuiltinOp::Emit
                | BuiltinOp::TextStep
                | BuiltinOp::AsText
                | BuiltinOp::TotalOrder
                | BuiltinOp::Truncate(_)
                | BuiltinOp::CheckedAdd
                | BuiltinOp::CheckedSub
                | BuiltinOp::CheckedMul
                | BuiltinOp::CheckedDiv,
                _,
            ) => {
                return;
            }
        };
        self.solver
            .bounds
            .given_by(len_new_id, self.solver.facts.len());
        self.solver.add_fact(atom, fact);
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_builtin_facts(
        &mut self,
        op: BuiltinOp,
        target: Option<&Place>,
        arg_terms: &[LinearTerm],
        alt_pos: usize,
        atom: Formula,
        field_terms: &[LinearTerm],
        env: &Env,
    ) {
        match op {
            BuiltinOp::Push
            | BuiltinOp::Pop
            | BuiltinOp::Swap
            | BuiltinOp::Slide
            | BuiltinOp::SplitOff
            | BuiltinOp::Append
            | BuiltinOp::Insert
            | BuiltinOp::Remove
            | BuiltinOp::PopFirst => {
                // A successful swap or slide changes elements and preserves length.
                // The other operations change the collection as specified by [B5].
                if let Some(place) = target {
                    let old = translate_place(self.program, &mut self.solver, place, env);
                    if changes_collection(op, alt_pos) {
                        let id = self.alloc_shape_term(&place.ty);
                        if matches!(op, BuiltinOp::Swap | BuiltinOp::Slide) {
                            self.solver.length_is_kept(id, atom, &old);
                        }
                        let new = LinearTerm::var(id);
                        self.shape_facts(op, &old, &new, arg_terms, field_terms, alt_pos, atom);
                        self.apply_place_write(place, atom, new, env);
                    } else {
                        self.shape_facts(op, &old, &old, arg_terms, field_terms, alt_pos, atom);
                    }
                }
            }
            BuiltinOp::Take => {
                if let Some(v_old) = arg_terms.first() {
                    let len_old_id = self.solver.read_length(v_old);
                    self.solver.instantiate_all();
                    let len_old = LinearTerm::var(len_old_id);
                    if alt_pos == 0 {
                        let non_empty = self.solver.le(&LinearTerm::from_i128(1), &len_old);
                        self.solver.add_fact(atom, non_empty);
                        if let Some(tail) = field_terms.get(1) {
                            let len_tail_id = self.solver.read_length(tail);
                            self.solver.instantiate_all();
                            let minus_one = len_old.sub(&LinearTerm::from_i128(1));
                            let eq_len = self.solver.eq(&LinearTerm::var(len_tail_id), &minus_one);
                            self.solver.add_fact(atom, eq_len);
                        }
                    } else {
                        let is_empty = self.solver.eq(&len_old, &LinearTerm::from_i128(0));
                        self.solver.add_fact(atom, is_empty);
                    }
                }
            }
            BuiltinOp::TextStep => {
                let [text, at] = arg_terms else { return };
                let len_id = self.solver.read_length(text);
                let len = LinearTerm::var(len_id);
                let boundary = scalar_boundary(&mut self.solver, text, at);
                let before_end = self.solver.lt(at, &len);
                let found = self.solver.bdd.and(boundary, before_end);
                if alt_pos == 0 {
                    self.solver.add_fact(atom, found);
                    let [value, next] = field_terms else { return };
                    let advance = self.solver.lt(at, next);
                    let within = self.solver.le(next, &len);
                    let next_boundary = scalar_boundary(&mut self.solver, text, next);
                    let below_surrogates = self.solver.lt(value, &LinearTerm::from_i128(0xd800));
                    let above_surrogates = self.solver.lt(&LinearTerm::from_i128(0xdfff), value);
                    let scalar = self.solver.bdd.or(below_surrogates, above_surrogates);
                    let limit = self.solver.le(value, &LinearTerm::from_i128(0x10ffff));
                    for fact in [advance, within, next_boundary, scalar, limit] {
                        self.solver.add_fact(atom, fact);
                    }
                } else {
                    let finished = self.solver.bdd.not(found);
                    self.solver.add_fact(atom, finished);
                }
            }
            BuiltinOp::AsText => {
                // The conditions of the contract ([E-AsText], [I7]): the
                // text has the length of the bytes, and `at` is less than
                // it. The logic has no term for well-formed bytes.
                let (Some(bytes), Some(field)) = (arg_terms.first(), field_terms.first()) else {
                    return;
                };
                let len_bytes_id = self.solver.read_length(bytes);
                let len_bytes = LinearTerm::var(len_bytes_id);
                let fact = if alt_pos == 0 {
                    let len_text_id = self.solver.read_length(field);
                    self.solver.instantiate_all();
                    self.solver.eq(&LinearTerm::var(len_text_id), &len_bytes)
                } else {
                    self.solver.instantiate_all();
                    self.solver.lt(field, &len_bytes)
                };
                self.solver.add_fact(atom, fact);
            }
            BuiltinOp::Get => {
                if alt_pos == 0
                    && let Some(m_old) = arg_terms.first()
                {
                    let len_old_id = self.solver.read_length(m_old);
                    self.solver.instantiate_all();
                    let non_empty = self
                        .solver
                        .le(&LinearTerm::from_i128(1), &LinearTerm::var(len_old_id));
                    self.solver.add_fact(atom, non_empty);
                }
            }
            BuiltinOp::EntryAt => {
                if let (Some(m_old), Some(pos)) = (arg_terms.first(), arg_terms.get(1)) {
                    let len_old_id = self.solver.read_length(m_old);
                    self.solver.instantiate_all();
                    let len_old = LinearTerm::var(len_old_id);
                    if alt_pos == 0 {
                        let in_range = self.solver.lt(pos, &len_old);
                        self.solver.add_fact(atom, in_range);
                        if let Some(next_term) = field_terms.get(2) {
                            let plus_one = pos.add(&LinearTerm::from_i128(1));
                            let eq_next = self.solver.eq(next_term, &plus_one);
                            self.solver.add_fact(atom, eq_next);
                        }
                    } else {
                        let at_end = self.solver.le(&len_old, pos);
                        self.solver.add_fact(atom, at_end);
                    }
                }
            }
            // The contract states the conditions of checked arithmetic
            // (`contract_facts`).
            BuiltinOp::CheckedAdd
            | BuiltinOp::CheckedSub
            | BuiltinOp::CheckedMul
            | BuiltinOp::CheckedDiv => {}
            // A float is opaque to the fact logic ([I6]): the alternatives of
            // `total_order` and of a decided conversion say nothing more, and
            // the integer that `truncated` gives has the range of its type.
            BuiltinOp::Emit | BuiltinOp::TotalOrder | BuiltinOp::Truncate(_) => {}
            // [TK8]: no fact is known of what `give` selects, since the
            // logic has no term for a link ([S3]); the two ends that
            // `promise` makes and what `gone` gives back are names of
            // which nothing is said.
            BuiltinOp::Promise | BuiltinOp::Give | BuiltinOp::Abandon => {}
        }
    }

    /// [P3]: the precondition of a built-in operation, which only
    /// `checked_div` has: `b ≠ 0` (section 6.6). `old` has the terms of the
    /// operands; the precondition is known afterwards.
    fn check_builtin_precondition(
        &mut self,
        at: &Point,
        op: BuiltinOp,
        old: &[LinearTerm],
    ) -> Result<(), Error> {
        if op == BuiltinOp::CheckedDiv
            && let Some(divisor) = old.get(1)
        {
            let nonzero = self.solver.ne(divisor, &LinearTerm::from_i128(0));
            self.require(
                at,
                nonzero,
                "P3",
                "precondition of `checked_div` may not hold",
            )?;
            self.solver.add_fact(at.reach, nonzero);
        }
        Ok(())
    }

    /// [U16]: an arm of an alternative that cannot happen. An instance of a
    /// generic control gets no warning, since the alternative may happen in
    /// another one (Q5 of the core); its name ends with its arguments
    /// ([U24]), which that of an implementation's control does not.
    #[allow(clippy::too_many_arguments)]
    fn warn_unreachable_arms(
        &mut self,
        op_name: &str,
        line: u32,
        statements: &[crate::typed::Statement],
        contract: &[Alternative],
        arms: &[crate::typed::Arm],
        arm_atoms: &[Formula],
        is_pure: bool,
        always_check: bool,
        r_i: Formula,
    ) {
        if self.owner_name.ends_with('⟩') {
            return;
        }
        let mut checked_r_i_feasible: Option<bool> = None;
        for (pos, arm) in arms.iter().enumerate() {
            let atom = arm_atoms[pos];
            let contract_alt = &contract[arm.alternative];
            if !always_check && contract_alt.condition.is_none() && !is_pure {
                continue;
            }
            let has_impossible = statements.iter().any(|s| {
                if matches!(s.command, Command::Impossible) {
                    let sel = selector(&mut self.solver, &self.site_atoms, &s.selector);
                    self.solver.bdd.implies(atom, sel) == bdd::TRUE
                } else {
                    false
                }
            });
            if has_impossible {
                continue;
            }
            let r_i_feasible = *checked_r_i_feasible.get_or_insert_with(|| self.is_feasible(r_i));
            if !r_i_feasible {
                break;
            }
            self.at_line = line;
            if self.has_no_model(atom, "U16", "whether an alternative can happen") {
                self.warnings.push(crate::surface::Warning {
                    control: self.owner_name.clone(),
                    line,
                    clause: "U16",
                    message: format!(
                        "the alternative `{}` of `{op_name}` cannot happen here; mark its arm `→ ⊥`",
                        contract_alt.name
                    ),
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_loop_repeat_scope(
        &mut self,
        target_body: BodyId,
        r_i: Formula,
        line: u32,
        label: &str,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<(), Error> {
        let Some(pos) = self.active_scopes.iter().position(|&b| b == target_body) else {
            return Ok(());
        };
        let ended: Vec<BodyId> = self.active_scopes[pos..].to_vec();
        self.check_scope_obligations(&ended, r_i, line, visible_vars, in_loop)?;
        let outer_bodies: Vec<BodyId> = self.active_scopes[..pos].to_vec();
        if let Some(entry_avail) = self.loop_entry_avail.get(&target_body).cloned() {
            for (var, &entry_a) in entry_avail.iter().enumerate().take(self.body.vars.len()) {
                if !outer_bodies.contains(&self.body.vars[var].body) {
                    continue;
                }
                let cur_a = self.avail(var);
                let eq_entry = self.solver.bdd.iff(cur_a, entry_a);
                require_formula(
                    &mut self.solver,
                    r_i,
                    eq_entry,
                    &self.owner_name,
                    line,
                    "O6",
                    format!(
                        "outer `{}` does not match its loop-entry availability at `{label}`",
                        self.body.vars[var].name
                    ),
                    visible_vars,
                    in_loop,
                    self.certificates,
                )?;
            }
        }
        Ok(())
    }

    fn apply_call_exclusive_updates(
        &mut self,
        cid: ControlId,
        arguments: &[Expr],
        r_i: Formula,
        post_args: &mut [LinearTerm],
        env: &Env,
    ) {
        let param_tys: Vec<Type> = self.program.controls[cid]
            .parameters
            .iter()
            .map(|p| p.ty.clone())
            .collect();
        for (pidx, (arg, pty)) in arguments.iter().zip(&param_tys).enumerate() {
            if matches!(pty, Type::Ref(BorrowMode::Exclusive, _)) {
                let inner_ty = pty.deref_type();
                let z_tid = self.alloc_type_term("_mut", inner_ty);
                let z_term = LinearTerm::var(z_tid);
                post_args[pidx] = z_term.clone();
                match arg {
                    Expr::Borrow(BorrowMode::Exclusive, place, _) => {
                        self.write_place(place, r_i, z_term, env, true);
                    }
                    Expr::Var(VarRef::Local(vid), _) => {
                        let place = Place {
                            root: *vid,
                            root_ty: pty.clone(),
                            steps: Vec::new(),
                            ty: inner_ty.clone(),
                        };
                        self.write_place(&place, r_i, z_term, env, true);
                    }
                    _ => {}
                }
            } else if self.program.has_exclusive_borrow(pty) {
                self.invalidate_exclusive_operand(arg, r_i, env);
            }
        }
    }

    fn check_body(&mut self, body_id: BodyId, live: Formula, in_loop: bool) -> Result<(), Error> {
        self.check_body_inner(body_id, live, in_loop, false)
            .map(|_| ())
    }

    /// Checks the statements of a body in their order with `L₁ = live`, and
    /// gives `Lₙ₊₁`: the histories that reach the end of the body. There
    /// must be none ([K7]) unless `allow_fallthrough`.
    fn check_body_inner(
        &mut self,
        body_id: BodyId,
        mut live: Formula,
        in_loop: bool,
        allow_fallthrough: bool,
    ) -> Result<Formula, Error> {
        let statements = self.body.bodies[body_id].statements.clone();
        let last_line = statements.last().map_or(1, |s| s.line);

        let sets: Vec<_> = self
            .body
            .vars
            .iter()
            .enumerate()
            .filter_map(|(v, var)| {
                (matches!(var.ty, Type::Tasks(_, _)) && self.active_scopes.contains(&var.body))
                    .then_some(v)
            })
            .collect();
        for (stmt_idx, statement) in statements.iter().enumerate() {
            self.at_line = statement.line;
            let guard = selector(&mut self.solver, &self.site_atoms, &statement.selector);
            // [K2]: Rᵢ = Lᵢ ∧ gᵢ
            let reach = self.solver.bdd.and(live, guard);
            let (env, visible) = self.current_env();
            self.stmt_r.insert((body_id, stmt_idx), reach);
            self.stmt_visible
                .insert((body_id, stmt_idx), visible.clone());
            let at = Point {
                place: (body_id, stmt_idx),
                line: statement.line,
                guard,
                reach,
                env,
                visible,
                in_loop,
            };
            // [K3]: what the statement leaves of `Lᵢ` for the next.
            live = match self.check_statement(&at, &statement.command, &statements, live)? {
                Flow::On => live,
                Flow::Decided(alternatives) => {
                    let decided = self.solver.bdd.implies(guard, alternatives);
                    self.solver.bdd.and(live, decided)
                }
                Flow::Ended => self.solver.bdd.minus(live, guard),
            };
            if !sets.is_empty() {
                let guards = sets.iter().map(|&v| (v, self.avail(v))).collect();
                self.available_sets.insert((body_id, stmt_idx), guards);
            }
        }

        if !allow_fallthrough {
            // [K7] Coverage: Θ ⊨ ¬Lₙ₊₁
            let (_, visible_vars) = self.current_env();
            require_entailment(
                &mut self.solver,
                live,
                &self.owner_name,
                last_line,
                "K7",
                "a feasible history reaches the end of the body without a disposition",
                &visible_vars,
                in_loop,
                self.certificates,
            )?;
        }
        Ok(live)
    }

    /// Checks one statement by the rules of its command, and says what it
    /// leaves of the histories that reach it. `live` is `Lᵢ`.
    fn check_statement(
        &mut self,
        at: &Point,
        command: &Command,
        statements: &[Statement],
        live: Formula,
    ) -> Result<Flow, Error> {
        match command {
            Command::First {
                site,
                operands,
                arms,
            } => self.check_first(at, *site, operands, arms, statements),
            Command::Spawn {
                control,
                arguments,
                set,
            } => self.check_spawn(at, *control, arguments, *set),
            Command::Cancel { set } => self.check_cancel(at, *set),
            Command::Bind { var, value } => self.check_bind(at, *var, value),
            Command::Unpack {
                struct_id,
                vars,
                value,
            } => self.check_unpack(at, *struct_id, vars, value),
            Command::Assign { var, value } => self.check_assign(at, *var, value),
            Command::AssignPlace { target, value } => self.check_assign_place(at, target, value),
            Command::Oblige(formula) => self.check_oblige(at, formula),
            Command::Test { site, condition } => self.check_test(at, *site, condition),
            Command::Capture {
                var,
                outcome_id: _,
                operation,
                arguments,
            } => self.check_capture(at, *var, operation, arguments),
            Command::Decide {
                site,
                operation: _,
                op_kind,
                arguments,
                arms,
            } => self.check_decide(at, *site, op_kind, arguments, arms, statements),
            Command::Loop {
                site,
                body,
                initial,
                arms,
            } => self.check_loop(at, *site, *body, initial, arms),
            Command::Boundary {
                site,
                body,
                captures,
                contingency_vars,
                message_var,
                contingency,
            } => self.check_boundary(
                at,
                live,
                *site,
                *body,
                captures,
                contingency_vars,
                *message_var,
                *contingency,
            ),
            Command::Supervise {
                boundary,
                arguments,
            } => self.check_supervise(at, *boundary, arguments),
            Command::Again { body, arguments } => self.check_again(at, *body, arguments),
            Command::Leave {
                alternative,
                payload,
            } => self.check_leave(at, *alternative, payload),
            Command::Exit {
                alternative,
                payload,
            } => self.check_exit(at, *alternative, payload),
            Command::Fault {
                message,
                assumed: _,
            } => self.check_fault(at, message),
            Command::Escalate => self.check_escalate(at),
            Command::Terminate(_) => self.check_terminate(at),
            Command::Recover { body } => self.check_recover(at, *body),
            Command::Impossible => self.check_impossible(at),
        }
    }

    /// An error at a statement that a feasible history runs, for a clause
    /// that goes by the types of the program.
    fn refuse_if_run(
        &mut self,
        at: &Point,
        clause: &'static str,
        message: String,
    ) -> Result<(), Error> {
        if self.is_feasible(at.reach) {
            return Err(Error {
                control: self.owner_name.clone(),
                line: at.line,
                clause,
                message,
                counterexample: None,
            });
        }
        Ok(())
    }

    /// `count(x)` of the set whose term is `set` ([TK6]; fact logic, [A3]).
    fn count_of(&mut self, set: &LinearTerm) -> LinearTerm {
        let id = self.solver.read_length(set);
        self.solver.instantiate_all();
        LinearTerm::var(id)
    }

    /// `x := tasks⟨f⟩()`: the set has no members, `Rᵢ ⇒ count(x) = 0`
    /// ([TK6]).
    fn bind_empty_set(&mut self, var: VarId, histories: Formula) {
        let term = self.alloc_var_term(var);
        let count = self.count_of(&LinearTerm::var(term));
        let none = self.solver.eq(&count, &LinearTerm::from_i128(0));
        self.solver.add_fact(histories, none);
        self.set_version(var, histories, term);
    }

    /// [I9], [TK6]: the set `var` gets a fresh name `x′` on `histories`,
    /// with `count(x′) = count(x) + step`.
    fn rename_set(&mut self, var: VarId, before: &LinearTerm, histories: Formula, step: i128) {
        let count_before = self.count_of(before);
        let renamed = self.alloc_var_term(var);
        let count_after = self.count_of(&LinearTerm::var(renamed));
        let fact = self.solver.eq(
            &count_after,
            &count_before.add(&LinearTerm::from_i128(step)),
        );
        self.solver.add_fact(histories, fact);
        self.set_version(var, histories, renamed);
    }

    /// [TK4]: a task can be stopped wherever it waits at an `await`
    /// ([E-Stop]), so no name in scope whose type is not fault-releasable is
    /// available there, after the statement's own arguments have moved, and
    /// what a boundary around the `await` has in its care is
    /// fault-releasable. In the `B₂` of a lexical boundary the names around
    /// it are as they were where `B₁` faulted, and [F2] asked as much of
    /// them there ([F5]).
    fn check_stop(&mut self, at: &Point) -> Result<(), Error> {
        let around = self.after_fault.as_ref().map_or(0, |(_, around)| *around);
        for var in 0..self.body.vars.len() {
            if !self.active_scopes[around..].contains(&self.body.vars[var].body)
                || self.program.is_fault_releasable(&self.body.vars[var].ty)
            {
                continue;
            }
            let available = self.avail(var);
            let held = self.solver.bdd.and(at.reach, available);
            self.exclude(
                at,
                held,
                "TK4",
                format!(
                    "`{}` holds a value that is not fault-releasable at an `await`, where the task can be stopped",
                    self.body.vars[var].name
                ),
            )?;
        }
        for (_, cared) in self.care.clone() {
            for var in cared {
                if !self.program.is_fault_releasable(&self.body.vars[var].ty) {
                    let name = self.body.vars[var].name.clone();
                    self.refuse_if_run(
                        at,
                        "TK4",
                        format!(
                            "`{name}`, in the care of a boundary around this `await`, is not fault-releasable, and the task can be stopped here"
                        ),
                    )?;
                }
            }
        }
        Ok(())
    }

    /// [TK4]: what `f` is given by value by `await f`, `spawn f` and a `run
    /// f` of a cancellable `extern async control` is held by `f` or by the
    /// host while the task can be stopped, so its type is fault-releasable.
    fn check_held_operands(&mut self, at: &Point, cid: ControlId, how: &str) -> Result<(), Error> {
        let callee = &self.program.controls[cid];
        for parameter in &callee.parameters {
            if !self.program.is_fault_releasable(&parameter.ty) {
                let message = format!(
                    "`{how} {}` gives `{}` of type `{}` by value, which is not fault-releasable",
                    callee.name, parameter.name, parameter.ty
                );
                return self.refuse_if_run(at, "TK4", message);
            }
        }
        Ok(())
    }

    /// [TK4]: a payload of a producer, or of an `extern async control` that a
    /// task awaits, reaches a task that can be stopped before it runs again,
    /// so its type is fault-releasable.
    fn check_held_payloads(&mut self, at: &Point, cid: ControlId) -> Result<(), Error> {
        let callee = &self.program.controls[cid];
        for alternative in &callee.contract {
            for field in &alternative.fields {
                if !self.program.is_fault_releasable(&field.ty) {
                    let message = format!(
                        "the payload `{}` of `{}` in `{}` reaches a task that can be stopped, and its type `{}` is not fault-releasable",
                        field.name, alternative.name, callee.name, field.ty
                    );
                    return self.refuse_if_run(at, "TK4", message);
                }
            }
        }
        Ok(())
    }

    /// [TK5]: the histories of a statement on which a member's fault can
    /// arrive: a set whose producer permits `faults` is available.
    fn member_fault_histories(&mut self, reach: Formula) -> Formula {
        let any = self.available_sets(|producer| producer.faults);
        self.solver.bdd.and(reach, any)
    }

    /// The histories on which a set in scope is available whose producer is
    /// one of those asked for.
    fn available_sets(&mut self, is_asked: impl Fn(&Control) -> bool) -> Formula {
        let mut any = bdd::FALSE;
        for var in 0..self.body.vars.len() {
            if let Type::Tasks(producer, _) = self.body.vars[var].ty
                && is_asked(&self.program.controls[producer])
                && self.active_scopes.contains(&self.body.vars[var].body)
            {
                let available = self.avail(var);
                any = self.solver.bdd.or(any, available);
            }
        }
        any
    }

    /// What every `await` asks: the task can be stopped there ([TK4]), and
    /// the fault of a member can arrive there unless the callee's own fault
    /// already counts ([TK5], [F1], [F2]).
    fn check_await(&mut self, at: &Point, callee_faults: bool) -> Result<(), Error> {
        self.check_stop(at)?;
        if self.certificates.policed {
            // [PL5]: who else can have a turn here, and whose fault can
            // arrive.
            let around = Around {
                sets: self.available_sets(|_| true),
                faults: self.available_sets(|producer| producer.faults),
            };
            self.around.insert(at.place, around);
        }
        if !callee_faults {
            let arrives = self.member_fault_histories(at.reach);
            if arrives != bdd::FALSE {
                self.check_may_fault(arrives, at.line, &at.visible, at.in_loop)?;
            }
        }
        Ok(())
    }

    /// `spawn f(ō) into x` ([TK1] to [TK4], [TK6], [TK7]): the operands are
    /// those of a call of `f`, with its precondition ([P3]); the set is
    /// available ([TK2]) and renamed with one more member. A spawn passes no
    /// turn and does not fault: the fault of a member arrives at an `await`
    /// ([TK5]).
    fn check_spawn(
        &mut self,
        at: &Point,
        cid: ControlId,
        arguments: &[Expr],
        set: VarId,
    ) -> Result<Flow, Error> {
        let producer = &self.program.controls[cid];
        self.check_available(set, at.reach, at.line, &at.visible, at.in_loop)?;
        let old: Vec<LinearTerm> = arguments
            .iter()
            .map(|a| translate_term(self.program, &mut self.solver, a, &at.env))
            .collect();
        let parameter_types: Vec<Type> = producer.parameters.iter().map(|p| p.ty.clone()).collect();
        self.check_operands_o0(
            arguments,
            Some(&parameter_types),
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;
        self.check_call_in_contingency(at, cid)?;
        self.check_held_operands(at, cid, "spawn")?;
        self.check_held_payloads(at, cid)?;
        let producer = &self.program.controls[cid];
        self.check_effects(&producer.uses, &producer.name, at.reach, at.line)?;
        if let Some(pre) = &producer.precondition {
            let name = producer.name.clone();
            let call_env = Env {
                locals: BTreeMap::new(),
                parameters: old.clone(),
                old_parameters: old,
                fields: Vec::new(),
                constants: BTreeMap::new(),
                callables: Vec::new(),
            };
            let pre_formula = translate_formula(self.program, &mut self.solver, pre, &call_env);
            self.require(
                at,
                pre_formula,
                "P3",
                format!("precondition of `{name}` may not hold"),
            )?;
            self.solver.add_fact(at.reach, pre_formula);
        }
        // The member may write through its exclusive operands after the spawn ([N5]).
        // Only a borrow returned in a payload can be used to write a
        // member's lender after the drain. A set whose members return
        // plain values changes its count without renaming the lenders.
        let may_return_exclusive = producer
            .contract
            .iter()
            .flat_map(|alt| &alt.fields)
            .any(|field| self.program.has_exclusive_borrow(&field.ty));
        for (argument, ty) in arguments.iter().zip(&parameter_types) {
            if self.program.has_exclusive_borrow(ty) {
                self.invalidate_exclusive_operand(argument, at.reach, &at.env);
            }
            if may_return_exclusive && self.program.contains_borrow_or_view(ty) {
                for (guard, root) in self.expr_loan_roots(argument, at.reach) {
                    self.push_var_loan_root(set, guard, root);
                }
            }
        }
        let before = at.env.lookup(VarRef::Local(set));
        self.rename_set(set, &before, at.reach, 1);
        Ok(Flow::On)
    }

    /// `cancel x` reads the set, which is available ([TK2]); it changes no
    /// count.
    fn check_cancel(&mut self, at: &Point, set: VarId) -> Result<Flow, Error> {
        self.check_available(set, at.reach, at.line, &at.visible, at.in_loop)?;
        Ok(Flow::On)
    }

    /// `Θ; Rᵢ ⊨ goal` at a statement ([N2]).
    fn require(
        &mut self,
        at: &Point,
        goal: Formula,
        clause: &'static str,
        message: impl Into<String>,
    ) -> Result<(), Error> {
        require_formula(
            &mut self.solver,
            at.reach,
            goal,
            &self.owner_name,
            at.line,
            clause,
            message,
            &at.visible,
            at.in_loop,
            self.certificates,
        )
    }

    /// `Θ ⊨ ¬histories` at a statement.
    fn exclude(
        &mut self,
        at: &Point,
        histories: Formula,
        clause: &'static str,
        message: impl Into<String>,
    ) -> Result<(), Error> {
        require_entailment(
            &mut self.solver,
            histories,
            &self.owner_name,
            at.line,
            clause,
            message,
            &at.visible,
            at.in_loop,
            self.certificates,
        )
    }

    /// What an expression asks of the histories that evaluate it at a
    /// statement.
    fn obligations(&mut self, at: &Point, expr: &Expr) -> Result<(), Error> {
        check_expr_obligations(
            self.program,
            &mut self.solver,
            expr,
            at.reach,
            &at.env,
            &self.owner_name,
            at.line,
            &at.visible,
            at.in_loop,
            self.certificates,
        )
    }

    /// [O1]: `Θ ⊨ ¬(H ∧ D(x))` for the histories `H` on which a statement
    /// binds `x`.
    fn unbound(&mut self, at: &Point, var: VarId, histories: Formula) -> Result<(), Error> {
        let d_var = self.defined[var];
        let double_bind = self.solver.bdd.and(histories, d_var);
        self.exclude(
            at,
            double_bind,
            "O1",
            format!(
                "`{}` may already be bound on this history",
                self.body.vars[var].name
            ),
        )
    }

    /// From here on `x` has a slot that holds a value on `histories`.
    fn bound_on(&mut self, var: VarId, histories: Formula) {
        self.defined[var] = self.solver.bdd.or(self.defined[var], histories);
        self.holds_on(var, histories);
    }

    /// From here on the slot of `x` holds a value on `histories`.
    fn holds_on(&mut self, var: VarId, histories: Formula) {
        let elsewhere = self.solver.bdd.not(histories);
        self.moved[var] = self.solver.bdd.and(self.moved[var], elsewhere);
    }

    /// `D(x)`, `M(x)` and the terms of every name, as they are here.
    fn names(&self) -> Names {
        Names {
            defined: self.defined.clone(),
            moved: self.moved.clone(),
            versions: self.versions.clone(),
        }
    }

    fn restore(&mut self, names: Names) {
        self.defined = names.defined;
        self.moved = names.moved;
        self.versions = names.versions;
    }

    /// Whether the statement at hand is in the scope of the name.
    fn is_in_scope(&self, var: VarId) -> bool {
        self.active_scopes.contains(&self.body.vars[var].body)
    }

    /// The names where two sets of histories meet: as `left` has them on
    /// `on_left`, and as `right` has them on `on_right`. A name of a scope
    /// that has ended has no value.
    fn join_names(&mut self, left: &Names, on_left: Formula, right: &Names, on_right: Formula) {
        for v in 0..self.body.vars.len() {
            if !self.is_in_scope(v) {
                self.defined[v] = bdd::FALSE;
                self.moved[v] = bdd::FALSE;
                self.versions[v].clear();
                continue;
            }
            let left_d = self.solver.bdd.and(left.defined[v], on_left);
            let right_d = self.solver.bdd.and(right.defined[v], on_right);
            self.defined[v] = self.solver.bdd.or(left_d, right_d);

            let left_m = self.solver.bdd.and(left.moved[v], on_left);
            let right_m = self.solver.bdd.and(right.moved[v], on_right);
            self.moved[v] = self.solver.bdd.or(left_m, right_m);

            let mut merged = Vec::new();
            for (g, tid) in &left.versions[v] {
                let mg = self.solver.bdd.and(*g, on_left);
                if mg != bdd::FALSE {
                    merged.push((mg, *tid));
                }
            }
            for (g, tid) in &right.versions[v] {
                let mg = self.solver.bdd.and(*g, on_right);
                if mg != bdd::FALSE {
                    merged.push((mg, *tid));
                }
            }
            self.versions[v] = merged;
        }
    }

    /// A bind `x := e` ([O1]).
    fn check_bind(&mut self, at: &Point, var: VarId, value: &Expr) -> Result<Flow, Error> {
        self.obligations(at, value)?;
        self.check_consume_expr(value, at.reach, at.line, &at.visible, at.in_loop)?;
        // [O1]: Θ ⊨ ¬(Rᵢ ∧ D(x))
        self.unbound(at, var, at.reach)?;
        if let Expr::TasksEmpty(_, _) = value {
            self.bind_empty_set(var, at.reach);
        } else {
            self.bind_value(var, at.reach, value, &at.env);
        }
        self.bound_on(var, at.reach);
        if let Expr::Borrow(_, place, _) = value
            && !crate::resolve::is_range(place)
            && !crate::resolve::is_bytes(place)
            && !opens(place)
        {
            self.bind_local_borrow(var, at.reach, place, &at.env);
        } else if let Expr::Var(VarRef::Local(src), ty) = value
            && matches!(ty, Type::Ref(_, _))
            && let Some(entries) = self.local_borrows.get(src).cloned()
        {
            let dest = self.local_borrows.entry(var).or_default();
            for (bg, fp) in entries {
                let g = self.solver.bdd.and(at.reach, bg);
                if g != bdd::FALSE {
                    dest.push((g, fp));
                }
            }
        }
        self.record_expr_loan_roots(var, value, at.reach);
        self.carry_capture(value, var, at.reach);
        Ok(Flow::On)
    }

    /// A bind that takes a struct value apart into a name for each field
    /// ([O1]).
    fn check_unpack(
        &mut self,
        at: &Point,
        struct_id: StructId,
        vars: &[VarId],
        value: &Expr,
    ) -> Result<Flow, Error> {
        self.obligations(at, value)?;
        self.check_consume_expr(value, at.reach, at.line, &at.visible, at.in_loop)?;
        let val_term = translate_term(self.program, &mut self.solver, value, &at.env);
        let mut field_terms = Vec::with_capacity(vars.len());
        for (fidx, &var_id) in vars.iter().enumerate() {
            self.unbound(at, var_id, at.reach)?;
            let fty = self.program.structs[struct_id].fields[fidx].ty.clone();
            let ft =
                translate_field_term(&mut self.solver, val_term.clone(), struct_id, fidx, &fty);
            let tid = self.bind_value_term(var_id, at.reach, ft);
            self.bound_on(var_id, at.reach);
            self.record_expr_loan_roots(var_id, value, at.reach);
            field_terms.push(LinearTerm::var(tid));
        }
        let cid = self
            .solver
            .intern_term(AtomTerm::StructCtor(struct_id, field_terms));
        self.solver.instantiate_all();
        let eq = self.solver.eq(&val_term, &LinearTerm::var(cid));
        self.solver.add_fact(at.reach, eq);
        Ok(Flow::On)
    }

    /// An assignment `x ← e` to a name ([O4]).
    fn check_assign(&mut self, at: &Point, var: VarId, value: &Expr) -> Result<Flow, Error> {
        self.obligations(at, value)?;
        self.check_consume_expr(value, at.reach, at.line, &at.visible, at.in_loop)?;
        // [O4]: Θ ⊨ Rᵢ → D(x)
        let d_var = self.defined[var];
        self.require(
            at,
            d_var,
            "O4",
            format!("`{}` has no slot on this history", self.body.vars[var].name),
        )?;
        if self.program.kind(self.body.vars[var].ty.deref_type()) == Kind::Must {
            let m_var = self.moved[var];
            self.require(
                at,
                m_var,
                "O4",
                format!(
                    "`{}` holds an unconsumed `must` value and cannot be overwritten",
                    self.body.vars[var].name
                ),
            )?;
        }
        if matches!(self.body.vars[var].ty, Type::Ref(BorrowMode::Exclusive, _)) {
            // [E-Assign]: the borrow name through which the assignment
            // writes is read as [E-Var] says, so it is available ([O2]):
            // a bind, an operand or a call that took the borrow moved it.
            self.check_available(var, at.reach, at.line, &at.visible, at.in_loop)?;
            let new_val = translate_term(self.program, &mut self.solver, value, &at.env);
            let place = Place {
                root: var,
                root_ty: self.body.vars[var].ty.clone(),
                steps: Vec::new(),
                ty: self.body.vars[var].ty.deref_type().clone(),
            };
            self.apply_place_write(&place, at.reach, new_val, &at.env);
        } else {
            self.bind_value(var, at.reach, value, &at.env);
            self.refresh_dependent_local_borrows(var, at.reach);
        }
        self.holds_on(var, at.reach);
        self.forget_capture(var, at.reach);
        self.carry_capture(value, var, at.reach);
        Ok(Flow::On)
    }

    /// An assignment to a component of a name ([O4]).
    fn check_assign_place(
        &mut self,
        at: &Point,
        target: &Place,
        value: &Expr,
    ) -> Result<Flow, Error> {
        self.obligations(at, value)?;
        self.check_consume_expr(value, at.reach, at.line, &at.visible, at.in_loop)?;
        self.check_available(target.root, at.reach, at.line, &at.visible, at.in_loop)?;
        for step in &target.steps {
            if let PlaceStep::Index(idx_expr, _) = step {
                self.check_read_expr(idx_expr, at.reach, at.line, &at.visible, at.in_loop)?;
            }
        }
        check_place_obligations(
            self.program,
            &mut self.solver,
            target,
            at.reach,
            &at.env,
            &self.owner_name,
            at.line,
            &at.visible,
            at.in_loop,
            self.certificates,
        )?;
        if self.program.kind(&target.ty) == Kind::Must && self.is_feasible(at.reach) {
            return Err(Error {
                control: self.owner_name.clone(),
                line: at.line,
                clause: "O4",
                message: "cannot assign to a place of kind `must`".to_string(),
                counterexample: None,
            });
        }
        let new_val = translate_term(self.program, &mut self.solver, value, &at.env);
        self.apply_place_write(target, at.reach, new_val, &at.env);
        Ok(Flow::On)
    }

    /// A proof obligation `⊢ φ` ([P1]), which is known afterwards.
    fn check_oblige(&mut self, at: &Point, formula: &Expr) -> Result<Flow, Error> {
        self.check_reads(formula, at.reach, at.line, &at.visible, at.in_loop)?;
        let phi = translate_formula(self.program, &mut self.solver, formula, &at.env);
        // [P1]: Θ; Rᵢ ⊨ φ
        self.require(at, phi, "P1", "proof obligation may not hold")?;
        self.solver.add_fact(at.reach, phi);
        Ok(Flow::On)
    }

    /// A decision on a condition ([K4], [K5], [N4]).
    fn check_test(&mut self, at: &Point, site: SiteId, condition: &Expr) -> Result<Flow, Error> {
        self.obligations(at, condition)?;
        self.check_read_expr(condition, at.reach, at.line, &at.visible, at.in_loop)?;
        let d_true = self.atom(site, 0);
        let d_false = self.atom(site, 1);
        // [K4]: d.true → Rᵢ, d.false → Rᵢ, ¬(d.true ∧ d.false)
        let t_imp_r = self.solver.bdd.implies(d_true, at.reach);
        let f_imp_r = self.solver.bdd.implies(d_false, at.reach);
        let both = self.solver.bdd.and(d_true, d_false);
        let not_both = self.solver.bdd.not(both);
        // [K5]: Rᵢ → d.true ∨ d.false
        let either = self.solver.bdd.or(d_true, d_false);
        let r_imp_either = self.solver.bdd.implies(at.reach, either);
        self.solver.add_structure(t_imp_r);
        self.solver.add_structure(f_imp_r);
        self.solver.add_structure(not_both);
        self.solver.add_structure(r_imp_either);

        // [N4]: d.true ⇒ e, d.false ⇒ ¬e
        let phi = translate_formula(self.program, &mut self.solver, condition, &at.env);
        let not_phi = self.solver.bdd.not(phi);
        self.solver.add_fact(d_true, phi);
        self.solver.add_fact(d_false, not_phi);
        Ok(Flow::On)
    }

    /// [F5]: a contingency calls contingent controls only.
    fn check_call_in_contingency(&mut self, at: &Point, cid: ControlId) -> Result<(), Error> {
        let callee = &self.program.controls[cid];
        if self.in_contingency && !callee.contingent && self.is_feasible(at.reach) {
            return Err(Error {
                control: self.owner_name.clone(),
                line: at.line,
                clause: "F5",
                message: format!("contingency may not call non-contingent `{}`", callee.name),
                counterexample: None,
            });
        }
        Ok(())
    }

    /// A call of a control, once its operands are checked: where it may
    /// fault ([F1], [F2], [F6]), its effects ([F3]), its precondition
    /// ([P3], known afterwards) and what it writes through its `&~`
    /// parameters. `old` has the terms of the operands, and `post` gets
    /// those of what the call wrote.
    fn check_call(
        &mut self,
        at: &Point,
        cid: ControlId,
        arguments: &[Expr],
        old: &[LinearTerm],
        post: &mut [LinearTerm],
    ) -> Result<(), Error> {
        let callee = &self.program.controls[cid];
        if callee.faults {
            self.check_call_enclosed(&callee.name, at.reach, at.line, &at.visible, at.in_loop)?;
            self.check_may_fault(at.reach, at.line, &at.visible, at.in_loop)?;
        }
        self.check_effects(&callee.uses, &callee.name, at.reach, at.line)?;
        if let Some(pre) = &callee.precondition {
            // [I8]: a call of a callable parameter in the precondition is
            // the body of its operand, with the names a lambda captures as
            // they are here.
            let given = given_operands(self.program, &mut self.solver, cid, arguments, &at.env);
            let call_env = Env {
                locals: BTreeMap::new(),
                parameters: old.to_vec(),
                old_parameters: old.to_vec(),
                fields: Vec::new(),
                constants: BTreeMap::new(),
                callables: given,
            };
            let pre_formula = translate_formula(self.program, &mut self.solver, pre, &call_env);
            self.require(
                at,
                pre_formula,
                "P3",
                format!("precondition of `{}` may not hold", callee.name),
            )?;
            self.solver.add_fact(at.reach, pre_formula);
        }
        self.apply_call_exclusive_updates(cid, arguments, at.reach, post, &at.env);
        Ok(())
    }

    /// An invocation of `cid` by a decision or a capture, once its operands
    /// are checked: a call, `await f` or `run f`. `await f` and `run f` give
    /// the facts, faults and effects of a call ([TK6], [TK7]); `await f`
    /// is where the task can be stopped and the fault of a member can arrive
    /// ([TK4], [TK5]), and what a cancellable extern control is given by a
    /// `run` the host releases when the run is cancelled ([TK4], [E-Run]).
    fn check_invocation(
        &mut self,
        at: &Point,
        operation: &Operation,
        cid: ControlId,
        arguments: &[Expr],
        old: &[LinearTerm],
        post: &mut [LinearTerm],
    ) -> Result<(), Error> {
        let callee = &self.program.controls[cid];
        let (faults, external, cancellable) = (
            callee.faults,
            callee.body.is_none(),
            callee.is_cancellable(),
        );
        match operation {
            Operation::AwaitControl(_) => {
                self.check_held_operands(at, cid, "await")?;
                if external {
                    self.check_held_payloads(at, cid)?;
                }
            }
            Operation::RunControl(_) if cancellable => {
                self.check_held_operands(at, cid, "run")?;
            }
            _ => {}
        }
        self.check_call(at, cid, arguments, old, post)?;
        if let Operation::AwaitControl(_) = operation {
            self.check_await(at, faults)?;
        }
        Ok(())
    }

    /// A captured operation: it runs here, and what its alternative says is
    /// known where the outcome is decided ([I12]).
    fn check_capture(
        &mut self,
        at: &Point,
        var: VarId,
        operation: &Operation,
        arguments: &[Expr],
    ) -> Result<Flow, Error> {
        let mut old_args: Vec<LinearTerm> = arguments
            .iter()
            .map(|a| translate_term(self.program, &mut self.solver, a, &at.env))
            .collect();
        let cap_param_tys: Option<Vec<Type>> = match operation {
            Operation::Control(cid) | Operation::AwaitControl(cid) | Operation::RunControl(cid) => {
                Some(
                    self.program.controls[*cid]
                        .parameters
                        .iter()
                        .map(|p| p.ty.clone())
                        .collect(),
                )
            }
            _ => None,
        };
        self.check_operands_o0(
            arguments,
            cap_param_tys.as_deref(),
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;

        let mut post_args = old_args.clone();
        match operation {
            Operation::Control(cid) | Operation::AwaitControl(cid) | Operation::RunControl(cid) => {
                self.check_call_in_contingency(at, *cid)?;
                self.check_invocation(at, operation, *cid, arguments, &old_args, &mut post_args)?;
            }
            // [TK8]: the task gives up its turn where `take` is captured.
            Operation::AwaitTake { .. } => self.check_await(at, false)?,
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            } => {
                let uses = vec![BuiltinOp::EMIT_EFFECT.to_string()];
                self.check_effects(&uses, "emit", at.reach, at.line)?;
            }
            Operation::Builtin { op, .. } if op.is_checked_arithmetic() => {
                self.check_builtin_precondition(at, *op, &old_args)?;
            }
            Operation::Builtin {
                target: Some(place),
                ..
            } => {
                // [B5], [I12]: the operation runs at the capture,
                // so the collection is written here, whatever
                // the alternative. What the alternative says of
                // the old and the new collection is known when
                // the outcome is decided.
                let old = translate_place(self.program, &mut self.solver, place, &at.env);
                let new = LinearTerm::var(self.alloc_shape_term(&place.ty));
                self.apply_place_write(place, at.reach, new.clone(), &at.env);
                old_args[0] = old;
                post_args[0] = new;
            }
            _ => {}
        }

        let callables = match operation {
            Operation::Control(cid) | Operation::AwaitControl(cid) | Operation::RunControl(cid) => {
                given_operands(self.program, &mut self.solver, *cid, arguments, &at.env)
            }
            _ => Vec::new(),
        };
        // [O1] on `var`.
        self.unbound(at, var, at.reach)?;
        let tid = self.alloc_var_term(var);
        self.set_version(var, at.reach, tid);
        self.bound_on(var, at.reach);
        let atoms = self.capture_atoms.get(&at.place).cloned();
        let atoms: Vec<Formula> = atoms
            .into_iter()
            .flatten()
            .map(|var| self.solver.bdd.variable(var))
            .collect();
        // [PL1], [K4]: one alternative at most, and only where it runs.
        for &atom in &atoms {
            let runs = self.solver.bdd.implies(atom, at.reach);
            self.solver.add_structure(runs);
        }
        self.exclude_each_other(&atoms);
        let captured = CapturedInfo {
            operation: operation.clone(),
            old_args,
            post_args,
            callables,
            atoms,
        };
        self.captured_facts(&captured);
        let captures = self.captured.entry(var).or_default();
        captures.push((at.reach, captured));
        Ok(Flow::On)
    }

    /// [PL1], [I12]: what the condition of each alternative of a capture says
    /// of the operands alone. It holds from the capture on, under the hidden
    /// atom of the alternative. What it says of the payload is known where the
    /// outcome is decided.
    fn captured_facts(&mut self, info: &CapturedInfo) {
        let (Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id)) =
            info.operation
        else {
            return;
        };
        let env = Env {
            locals: BTreeMap::new(),
            parameters: info.post_args.clone(),
            old_parameters: info.old_args.clone(),
            fields: Vec::new(),
            constants: BTreeMap::new(),
            callables: info.callables.clone(),
        };
        let contract = &self.program.controls[id].contract;
        for (alternative, &atom) in contract.iter().zip(&info.atoms) {
            let mut parts: Vec<&Expr> = alternative.condition.iter().collect();
            while let Some(part) = parts.pop() {
                if let Expr::And(left, right) = part {
                    parts.extend([&**right, &**left]);
                } else if !crate::typed::occurs(part, &|part| {
                    matches!(part, Expr::Var(VarRef::Field(_), _))
                }) {
                    let fact = translate_formula(self.program, &mut self.solver, part, &env);
                    self.solver.add_fact(atom, fact);
                }
            }
        }
    }

    /// A decision on an operation, on a variant value or on a captured
    /// outcome, with a payload for each alternative.
    fn check_decide(
        &mut self,
        at: &Point,
        site: SiteId,
        op_kind: &Operation,
        arguments: &[Expr],
        arms: &[Arm],
        statements: &[Statement],
    ) -> Result<Flow, Error> {
        let contract = op_kind.contract(self.program);
        let op_name = op_kind.name(self.program).to_string();
        // [C2]: Every alternative of the operation's contract is listed.
        if arms.len() != contract.len() {
            return Err(Error {
                control: self.owner_name.clone(),
                line: at.line,
                clause: "C2",
                message: format!(
                    "decision on `{op_name}` lists {} of {} alternatives",
                    arms.len(),
                    contract.len()
                ),
                counterexample: None,
            });
        }

        let old_arg_terms: Vec<LinearTerm> = arguments
            .iter()
            .map(|a| translate_term(self.program, &mut self.solver, a, &at.env))
            .collect();
        let mut post_arg_terms = old_arg_terms.clone();
        self.check_decided_operands(at, op_kind, arguments, &old_arg_terms, &mut post_arg_terms)?;

        let (arm_atoms, any_arm) = self.decision_atoms(at, site, arms.len());

        let callables = match op_kind {
            Operation::Control(cid) | Operation::AwaitControl(cid) | Operation::RunControl(cid) => {
                given_operands(self.program, &mut self.solver, *cid, arguments, &at.env)
            }
            _ => Vec::new(),
        };
        // [I10]: the symbols of a pure control take the operands, and after
        // them the names that each lambda among them captures; those of a
        // control parameter its operands.
        let pure = match op_kind {
            Operation::Control(cid) if self.program.control_is_pure(*cid) => {
                let mut args = old_arg_terms.clone();
                for given in callables.iter().flatten() {
                    args.extend(given.captured().iter().cloned());
                }
                Some((Pure::Control(*cid), args))
            }
            Operation::Parameter { var, .. } => {
                Some((Pure::Parameter(*var), old_arg_terms.clone()))
            }
            Operation::Builtin { op, contract, .. } => self
                .program
                .pure_builtin(*op, contract, arguments)
                .filter(|name| self.asked_again.contains(name))
                .map(|name| (Pure::Builtin(name), old_arg_terms.clone())),
            _ => None,
        };
        let is_pure = pure.is_some();
        let pure_alt_term = pure.as_ref().map(|(symbols, args)| {
            let id = self.solver.intern_term(symbols.alternative(args.clone()));
            self.solver.instantiate_all();
            LinearTerm::var(id)
        });

        // Snapshot captured entries if deciding an outcome variable.
        let outcome_captures = match op_kind {
            Operation::Outcome(_) => match arguments.first() {
                Some(Expr::Var(VarRef::Local(v), _)) => self.captured.get(v).cloned(),
                Some(Expr::Move(inner, _)) => match &**inner {
                    Expr::Var(VarRef::Local(v), _) => self.captured.get(v).cloned(),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        let decision = Deciding {
            operation: op_kind,
            arguments,
            contract,
            old: old_arg_terms,
            post: post_arg_terms,
            pure,
            captures: outcome_captures,
            callables,
        };

        // [TK6]: every alternative of the producer takes one member out of
        // the set, so the set has one new name on all of them. A name for
        // each alternative would make a multiplexer of as many versions at
        // the next statement, and the diagram of the premises grows with
        // their product over the decisions that follow (RC34).
        if let Operation::AwaitNext(set, producer) = op_kind {
            let produced = self.program.controls[*producer].contract.len();
            let taken = arms
                .iter()
                .zip(&arm_atoms)
                .filter(|(arm, _)| arm.alternative < produced)
                .fold(bdd::FALSE, |any, (_, &atom)| self.solver.bdd.or(any, atom));
            let before = at.env.lookup(VarRef::Local(*set));
            self.rename_set(*set, &before, taken, -1);
        }

        for (pos, arm) in arms.iter().enumerate() {
            let atom = arm_atoms[pos];
            let payload = self.bind_arm_payload(at, &decision, atom, arm)?;
            if let Some(alt_term) = &pure_alt_term {
                let eq = self
                    .solver
                    .eq(alt_term, &LinearTerm::from_i128(arm.alternative as i128));
                self.solver.add_fact(atom, eq);
            }
            self.arm_facts(at, &decision, atom, arm, payload);
        }

        let always_check_u16 = matches!(op_kind, Operation::Outcome(_))
            || matches!(
                op_kind,
                Operation::Builtin {
                    op: BuiltinOp::Pop
                        | BuiltinOp::Take
                        | BuiltinOp::Swap
                        | BuiltinOp::Slide
                        | BuiltinOp::SplitOff
                        | BuiltinOp::Insert
                        | BuiltinOp::Remove
                        | BuiltinOp::Get
                        | BuiltinOp::EntryAt
                        | BuiltinOp::AsText
                        | BuiltinOp::PopFirst
                        | BuiltinOp::CheckedAdd
                        | BuiltinOp::CheckedSub,
                    ..
                }
            );
        self.warn_unreachable_arms(
            &op_name,
            at.line,
            statements,
            &decision.contract,
            arms,
            &arm_atoms,
            is_pure,
            always_check_u16,
            at.reach,
        );
        Ok(Flow::Decided(any_arm))
    }

    /// `d : Δ await first {F₁ … Fₙ} ▸ cancelled {}` ([TK9]). The operands of
    /// all the operations are those of the statement, checked in written
    /// order as each await of its own checks them ([TK1], [TK8], [P3],
    /// [F3]); then the task waits once ([TK4], [TK5]). The form is one
    /// decision with the sites `d`, `d₁`, …, `dₙ` (section 7.1): each of
    /// their alternatives holds only where the statement runs, and no two
    /// hold together ([K4]). An operand site has the alternatives that
    /// [W18] lists, with the facts of its operation ([N4], [TK6], and none
    /// for `take`), and `d` has `cancelled`, with no payload and no fact.
    fn check_first(
        &mut self,
        at: &Point,
        site: SiteId,
        operands: &[FirstOperand],
        arms: &[Arm],
        statements: &[Statement],
    ) -> Result<Flow, Error> {
        // [C2]: each operand lists the alternatives of [W18], every one of
        // its operation but the `cancelled` of an operation of the host and
        // of `take`, which is the form's; the form lists its `cancelled`.
        for operand in operands {
            let contract = operand.op_kind.contract(self.program);
            let listed = match operand.op_kind {
                Operation::AwaitNext(..) => contract.len(),
                _ => contract.len() - 1,
            };
            if operand.arms.len() != listed {
                return Err(Error {
                    control: self.owner_name.clone(),
                    line: at.line,
                    clause: "C2",
                    message: format!(
                        "the operand `{}` of `await first` lists {} of {listed} alternatives",
                        operand.op_kind.name(self.program),
                        operand.arms.len(),
                    ),
                    counterexample: None,
                });
            }
        }
        if arms.len() != FIRST_ALTERNATIVES.len() {
            return Err(Error {
                control: self.owner_name.clone(),
                line: at.line,
                clause: "C2",
                message: "`await first` does not list its alternative `cancelled`".to_string(),
                counterexample: None,
            });
        }

        let mut terms = Vec::with_capacity(operands.len());
        let mut faults = false;
        for operand in operands {
            let old: Vec<LinearTerm> = operand
                .arguments
                .iter()
                .map(|a| translate_term(self.program, &mut self.solver, a, &at.env))
                .collect();
            let mut post = old.clone();
            match operand.op_kind {
                // No form stands in a contingency ([W10]), so [F5] has
                // nothing to ask of an operand.
                Operation::AwaitControl(cid) => {
                    let parameter_types: Vec<Type> = self.program.controls[cid]
                        .parameters
                        .iter()
                        .map(|p| p.ty.clone())
                        .collect();
                    self.check_operands_o0(
                        &operand.arguments,
                        Some(&parameter_types),
                        at.reach,
                        &at.env,
                        at.line,
                        &at.visible,
                        at.in_loop,
                    )?;
                    // [TK4]: the host holds what it is given by value, and
                    // releases it where the operation loses.
                    self.check_held_operands(at, cid, "await")?;
                    self.check_held_payloads(at, cid)?;
                    self.check_call(at, cid, &operand.arguments, &old, &mut post)?;
                    faults |= self.program.controls[cid].faults;
                }
                // [TK8]: the operand of `take` is a borrow.
                Operation::AwaitTake { .. } => self.check_operands_o0(
                    &operand.arguments,
                    None,
                    at.reach,
                    &at.env,
                    at.line,
                    &at.visible,
                    at.in_loop,
                )?,
                // [TK2]: the set is available.
                Operation::AwaitNext(set, _) => {
                    self.check_available(set, at.reach, at.line, &at.visible, at.in_loop)?;
                }
                _ => unreachable!(
                    "an operand of `await first` is an operation of the host, `take` or `next` ([W18])"
                ),
            }
            terms.push((old, post));
        }
        // The task waits once, after the operands of every operation have
        // moved; where an operation may fault, [F1] and [F2] were asked of
        // the statement already.
        self.check_await(at, faults)?;

        let mut every = Vec::new();
        let mut atoms_of = Vec::with_capacity(operands.len() + 1);
        let sites = operands
            .iter()
            .map(|operand| (operand.site, operand.arms.len()))
            .chain([(site, arms.len())]);
        for (id, count) in sites {
            let mut atoms = Vec::with_capacity(count);
            for pos in 0..count {
                let atom = self.atom(id, pos);
                // [K4]: d.a → Rᵢ
                let imp = self.solver.bdd.implies(atom, at.reach);
                self.solver.add_structure(imp);
                atoms.push(atom);
                every.push(atom);
            }
            atoms_of.push(atoms);
        }
        // [K4]: no two alternatives of the form hold together, of one site
        // or of two.
        self.exclude_each_other(&every);
        let mut any = bdd::FALSE;
        for &atom in &every {
            any = self.solver.bdd.or(any, atom);
        }

        for ((operand, (old, post)), atoms) in operands.iter().zip(terms).zip(&atoms_of) {
            let callables = match operand.op_kind {
                Operation::AwaitControl(cid) => given_operands(
                    self.program,
                    &mut self.solver,
                    cid,
                    &operand.arguments,
                    &at.env,
                ),
                _ => Vec::new(),
            };
            let decision = Deciding {
                operation: &operand.op_kind,
                arguments: &operand.arguments,
                contract: operand.op_kind.contract(self.program),
                old,
                post,
                pure: None,
                captures: None,
                callables,
            };
            // [TK6]: every alternative of the producer takes one member out
            // of the set, which has one new name on all of them.
            if let Operation::AwaitNext(set, producer) = operand.op_kind {
                let produced = self.program.controls[producer].contract.len();
                let mut taken = bdd::FALSE;
                for (arm, &atom) in operand.arms.iter().zip(atoms) {
                    if arm.alternative < produced {
                        taken = self.solver.bdd.or(taken, atom);
                    }
                }
                let before = at.env.lookup(VarRef::Local(set));
                self.rename_set(set, &before, taken, -1);
            }
            for (arm, &atom) in operand.arms.iter().zip(atoms) {
                let payload = self.bind_arm_payload(at, &decision, atom, arm)?;
                self.arm_facts(at, &decision, atom, arm, payload);
            }
            let op_name = operand.op_kind.name(self.program).to_string();
            self.warn_unreachable_arms(
                &op_name,
                at.line,
                statements,
                &decision.contract,
                &operand.arms,
                atoms,
                false,
                false,
                at.reach,
            );
        }
        Ok(Flow::Decided(any))
    }

    /// The atoms of the alternatives of a decision and their disjunction:
    /// an alternative is taken on histories of the statement only, and no
    /// two are taken together ([K4]).
    fn decision_atoms(
        &mut self,
        at: &Point,
        site: SiteId,
        count: usize,
    ) -> (Vec<Formula>, Formula) {
        let mut any_arm = bdd::FALSE;
        let mut arm_atoms = Vec::new();
        for pos in 0..count {
            let atom = self.atom(site, pos);
            arm_atoms.push(atom);
            any_arm = self.solver.bdd.or(any_arm, atom);
            // [K4]: d.a → Rᵢ
            let imp = self.solver.bdd.implies(atom, at.reach);
            self.solver.add_structure(imp);
        }
        self.exclude_each_other(&arm_atoms);
        (arm_atoms, any_arm)
    }

    /// [K4]: `¬(d.a ∧ d.b)` for every two alternatives of a decision.
    fn exclude_each_other(&mut self, arm_atoms: &[Formula]) {
        for i in 0..arm_atoms.len() {
            for j in (i + 1)..arm_atoms.len() {
                let both = self.solver.bdd.and(arm_atoms[i], arm_atoms[j]);
                let not_both = self.solver.bdd.not(both);
                self.solver.add_structure(not_both);
            }
        }
    }

    /// The operands of a decision, and what its operation asks where it
    /// runs ([O0], [F5], [F1] to [F3], [P3]).
    fn check_decided_operands(
        &mut self,
        at: &Point,
        op_kind: &Operation,
        arguments: &[Expr],
        old: &[LinearTerm],
        post: &mut [LinearTerm],
    ) -> Result<(), Error> {
        match op_kind {
            // [TK8]: `await take` is an `await` ([TK4], [TK5]). Its operand
            // is a borrow, so nothing is held for it by value.
            Operation::AwaitTake { .. } => {
                self.check_operands_o0(
                    arguments,
                    None,
                    at.reach,
                    &at.env,
                    at.line,
                    &at.visible,
                    at.in_loop,
                )?;
                self.check_await(at, false)?;
            }
            // A decision on a control parameter: the control given is pure,
            // with no precondition, no faults and no condition ([W14]), so
            // only its operands are checked.
            Operation::Parameter { var, .. } => {
                let Type::Callable(callable) = &self.body.vars[*var].ty else {
                    unreachable!("a parameter of control type");
                };
                let parameter_types = callable.parameters.clone();
                self.check_operands_o0(
                    arguments,
                    Some(&parameter_types),
                    at.reach,
                    &at.env,
                    at.line,
                    &at.visible,
                    at.in_loop,
                )?;
            }
            // [TK2]: the set is available; the task gives up its turn here
            // ([TK4], [TK5]).
            Operation::AwaitNext(set, _) => {
                self.check_available(*set, at.reach, at.line, &at.visible, at.in_loop)?;
                self.check_await(at, false)?;
            }
            Operation::Control(cid) | Operation::AwaitControl(cid) | Operation::RunControl(cid) => {
                self.check_call_in_contingency(at, *cid)?;
                let parameter_types: Vec<Type> = self.program.controls[*cid]
                    .parameters
                    .iter()
                    .map(|p| p.ty.clone())
                    .collect();
                self.check_operands_o0(
                    arguments,
                    Some(&parameter_types),
                    at.reach,
                    &at.env,
                    at.line,
                    &at.visible,
                    at.in_loop,
                )?;
                self.check_invocation(at, op_kind, *cid, arguments, old, post)?;
            }
            Operation::Builtin { op, .. } => {
                self.check_operands_o0(
                    arguments,
                    None,
                    at.reach,
                    &at.env,
                    at.line,
                    &at.visible,
                    at.in_loop,
                )?;
                if *op == BuiltinOp::Emit {
                    let uses = vec![BuiltinOp::EMIT_EFFECT.to_string()];
                    self.check_effects(&uses, "emit", at.reach, at.line)?;
                }
                self.check_builtin_precondition(at, *op, old)?;
            }
            Operation::Outcome(_) => {
                self.check_operands_o0(
                    arguments,
                    None,
                    at.reach,
                    &at.env,
                    at.line,
                    &at.visible,
                    at.in_loop,
                )?;
            }
            Operation::Variant { .. } => {
                if let Some(arg) = arguments.first() {
                    self.obligations(at, arg)?;
                    self.check_consume_expr(arg, at.reach, at.line, &at.visible, at.in_loop)?;
                }
            }
        }
        Ok(())
    }

    /// Binds the payload names of one alternative of a decision on the
    /// histories that take it ([O1]), and gives their terms.
    fn bind_arm_payload(
        &mut self,
        at: &Point,
        decision: &Deciding,
        atom: Formula,
        arm: &Arm,
    ) -> Result<Vec<LinearTerm>, Error> {
        let contract_alt = &decision.contract[arm.alternative];
        let mut field_terms = Vec::new();
        for (field_idx, &var_id) in arm.vars.iter().enumerate() {
            // [O1]: Θ ⊨ ¬(d.a ∧ D(x))
            self.unbound(at, var_id, atom)?;
            let tid = self.alloc_var_term(var_id);
            let v_term = LinearTerm::var(tid);
            self.set_version(var_id, atom, tid);
            self.bound_on(var_id, atom);
            if let Some(field) = contract_alt.fields.get(field_idx)
                && self.program.contains_borrow_or_view(&field.ty)
            {
                if let Operation::AwaitNext(set, _) = decision.operation {
                    for (guard, root) in self.var_loan_roots[*set].clone() {
                        let g = self.solver.bdd.and(atom, guard);
                        self.push_var_loan_root(var_id, g, root);
                    }
                }
                for &oidx in field.origins.iter().chain(&field.held) {
                    if let Some(arg) = decision.arguments.get(oidx) {
                        self.record_expr_loan_roots(var_id, arg, atom);
                    }
                }
            }

            if let Some((symbols, args)) = &decision.pure {
                let pay_id = self.solver.intern_term(symbols.payload(
                    arm.alternative,
                    field_idx,
                    args.clone(),
                ));
                self.solver.instantiate_all();
                let eq = self.solver.eq(&v_term, &LinearTerm::var(pay_id));
                self.solver.add_fact(atom, eq);
            }
            field_terms.push(v_term);
        }
        Ok(field_terms)
    }

    /// What one alternative of a decision says, on the histories that take
    /// it, of its payload `field_terms` and of the operands: the condition
    /// of a control's alternative, what a built-in does, the constructor of
    /// a variant value ([I11]) and the conditions of a captured operation
    /// ([I12]).
    fn arm_facts(
        &mut self,
        at: &Point,
        decision: &Deciding,
        atom: Formula,
        arm: &Arm,
        field_terms: Vec<LinearTerm>,
    ) {
        let contract_alt = &decision.contract[arm.alternative];
        match decision.operation {
            // [TK8]: no fact is known of what `take` gives. The contract of
            // a control type has no condition ([W14]).
            Operation::AwaitTake { .. } | Operation::Parameter { .. } => {}
            Operation::AwaitNext(set, producer) => {
                self.next_facts(at, *set, *producer, atom, arm.alternative, field_terms);
            }
            Operation::Control(_) | Operation::AwaitControl(_) | Operation::RunControl(_) => {
                if let Some(cond) = &contract_alt.condition {
                    let cond_env = Env {
                        locals: BTreeMap::new(),
                        parameters: decision.post.clone(),
                        old_parameters: decision.old.clone(),
                        fields: field_terms,
                        constants: BTreeMap::new(),
                        callables: decision.callables.clone(),
                    };
                    let cond_formula =
                        translate_formula(self.program, &mut self.solver, cond, &cond_env);
                    self.solver.add_fact(atom, cond_formula);
                }
            }
            Operation::Builtin { op, target, .. } => {
                self.apply_builtin_facts(
                    *op,
                    target.as_ref(),
                    &decision.old,
                    arm.alternative,
                    atom,
                    &field_terms,
                    &at.env,
                );
                self.contract_facts(
                    &decision.contract,
                    arm.alternative,
                    &decision.old,
                    field_terms,
                    atom,
                );
            }
            Operation::Variant { id: vid, .. } => {
                // [I11]: `d.c ⇒ x = V.c {ȳ}`
                if let Some(scrutinee) = decision.old.first() {
                    let num_ctors = self.program.variants[*vid].constructors.len();
                    let ctor_id = self.solver.intern_term(AtomTerm::VariantCtor {
                        variant_id: *vid,
                        ctor_idx: arm.alternative,
                        fields: field_terms,
                        num_ctors,
                    });
                    self.solver.instantiate_all();
                    let eq = self.solver.eq(scrutinee, &LinearTerm::var(ctor_id));
                    self.solver.add_fact(atom, eq);
                }
            }
            Operation::Outcome(oid) => {
                self.outcome_facts(at, decision, atom, arm, *oid, field_terms);
            }
        }
    }

    /// The condition that the contract of a built-in operation writes for its
    /// alternative `position` (section 6.6), over the terms of the operands.
    /// Only checked arithmetic has one, whose operands have the type of its
    /// result; `apply_builtin_facts` states what the others say.
    fn contract_facts(
        &mut self,
        contract: &[Alternative],
        position: usize,
        operands: &[LinearTerm],
        fields: Vec<LinearTerm>,
        atom: Formula,
    ) {
        let Some(condition) = &contract[position].condition else {
            return;
        };
        let Type::Int(kind) = contract[0].fields[0].ty else {
            unreachable!("checked arithmetic gives an integer");
        };
        // [I5]: an operand whose term is a number is that number in the
        // condition, so that a product with it is a multiple.
        let operand = |(index, term): (usize, &LinearTerm)| match term.as_constant() {
            Some(number) => Expr::Integer(number, kind),
            None => Expr::Var(VarRef::Parameter(index), Type::Int(kind)),
        };
        let given: Vec<Expr> = operands.iter().enumerate().map(operand).collect();
        let env = Env {
            locals: BTreeMap::new(),
            parameters: operands.to_vec(),
            old_parameters: operands.to_vec(),
            fields,
            constants: BTreeMap::new(),
            callables: Vec::new(),
        };
        let condition = subst_parameters(condition, &given);
        let fact = translate_formula(self.program, &mut self.solver, &condition, &env);
        self.solver.add_fact(atom, fact);
    }

    /// [I12]: what the alternative of a decided outcome value says: the
    /// condition of the operation that gave it, over the operands of the
    /// capture where the capture is seen, and over fresh names elsewhere.
    fn outcome_facts(
        &mut self,
        at: &Point,
        decision: &Deciding,
        atom: Formula,
        arm: &Arm,
        oid: OutcomeId,
        field_terms: Vec<LinearTerm>,
    ) {
        let contract_alt = &decision.contract[arm.alternative];
        // [I12]: the conditions of the captured
        // operation over the arguments of the
        // capture, on the histories that saw it.
        let mut seen = bdd::FALSE;
        if let Some(entries) = &decision.captures {
            for (cap_guard, info) in entries {
                seen = self.solver.bdd.or(seen, *cap_guard);
                let g = self.solver.bdd.and(*cap_guard, atom);
                if g == bdd::FALSE {
                    continue;
                }
                if let Some(&hidden) = info.atoms.get(arm.alternative) {
                    let same = self.solver.bdd.implies(g, hidden);
                    self.solver.add_structure(same);
                }
                match &info.operation {
                    Operation::Control(cid)
                    | Operation::AwaitControl(cid)
                    | Operation::RunControl(cid) => {
                        if let Some(cond) =
                            &self.program.controls[*cid].contract[arm.alternative].condition
                        {
                            let cond_env = Env {
                                locals: BTreeMap::new(),
                                parameters: info.post_args.clone(),
                                old_parameters: info.old_args.clone(),
                                fields: field_terms.clone(),
                                constants: BTreeMap::new(),
                                callables: info.callables.clone(),
                            };
                            let cf =
                                translate_formula(self.program, &mut self.solver, cond, &cond_env);
                            self.solver.add_fact(g, cf);
                        }
                    }
                    Operation::Builtin {
                        op,
                        target,
                        contract,
                    } => {
                        self.apply_builtin_facts(
                            *op,
                            None,
                            &info.old_args,
                            arm.alternative,
                            g,
                            &field_terms,
                            &at.env,
                        );
                        let given = field_terms.clone();
                        self.contract_facts(contract, arm.alternative, &info.old_args, given, g);
                        if target.is_some() {
                            self.shape_facts(
                                *op,
                                &info.old_args[0],
                                &info.post_args[0],
                                &info.old_args,
                                &field_terms,
                                arm.alternative,
                                g,
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        // Where the capture is not visible (the
        // value arrived as a parameter or as a
        // payload), the arguments are fresh names.
        let source = outcome_control(self.program, oid);
        let condition = contract_alt.condition.clone().or_else(|| {
            let control = &self.program.controls[source?];
            control.contract[arm.alternative].condition.clone()
        });
        let unseen = self.solver.bdd.minus(at.reach, seen);
        if unseen != bdd::FALSE
            && let Some(cond) = condition
        {
            let (parameters, old_parameters) =
                self.fresh_arguments(source, &cond, "_out_arg", "_out_old");
            let cond_env = Env {
                locals: BTreeMap::new(),
                parameters,
                old_parameters,
                fields: field_terms,
                constants: BTreeMap::new(),
                callables: unknown_callables(self.program, source),
            };
            let cf = translate_formula(self.program, &mut self.solver, &cond, &cond_env);
            let not_seen = self.solver.bdd.not(seen);
            let guard = self.solver.bdd.and(atom, not_seen);
            self.solver.add_fact(guard, cf);
        }
    }

    /// Fresh names for the arguments of an operation whose condition `cond`
    /// is read where its operands are not known ([I12], [TK6]): one for each
    /// parameter that `cond` can name, of the parameter's type, and a second
    /// one for `old` of an `&~` parameter or of one whose type is not known
    /// ([P4]).
    fn fresh_arguments(
        &mut self,
        source: Option<ControlId>,
        cond: &Expr,
        now_tag: &str,
        old_tag: &str,
    ) -> (Vec<LinearTerm>, Vec<LinearTerm>) {
        let mut parameters = Vec::new();
        let mut old_parameters = Vec::new();
        for p in 0..max_param_index(cond) {
            let ty = source
                .and_then(|cid| self.program.controls[cid].parameters.get(p))
                .map(|parameter| parameter.ty.clone());
            let fresh = |checker: &mut Self, tag: &str| match &ty {
                Some(ty) => checker.alloc_type_term(&format!("{tag}{p}"), ty),
                None => checker.solver.fresh_var(format!("{tag}{p}"), None, false),
            };
            let now = LinearTerm::var(fresh(self, now_tag));
            // `old(p)` is another value than `p` for an `&~` parameter
            // alone ([P4]).
            let exclusive = matches!(ty, None | Some(Type::Ref(BorrowMode::Exclusive, _)));
            old_parameters.push(if exclusive {
                LinearTerm::var(fresh(self, old_tag))
            } else {
                now.clone()
            });
            parameters.push(now);
        }
        (parameters, old_parameters)
    }

    /// [TK2], [TK6]: what an alternative of `await next(x)` says. On `empty`
    /// the set has no members, and it moves. On an alternative of the
    /// producer one member has left the set, which is renamed, and the
    /// payload satisfies the condition of that alternative over fresh names
    /// for the member's arguments.
    fn next_facts(
        &mut self,
        at: &Point,
        set: VarId,
        producer: ControlId,
        atom: Formula,
        alternative: usize,
        field_terms: Vec<LinearTerm>,
    ) {
        let before = at.env.lookup(VarRef::Local(set));
        let contract = &self.program.controls[producer].contract;
        if alternative == contract.len() {
            let count = self.count_of(&before);
            let none = self.solver.eq(&count, &LinearTerm::from_i128(0));
            self.solver.add_fact(atom, none);
            self.moved[set] = self.solver.bdd.or(self.moved[set], atom);
            return;
        }
        let condition = contract[alternative].condition.clone();
        if let Some(cond) = condition {
            let (parameters, old_parameters) =
                self.fresh_arguments(Some(producer), &cond, "_next_arg", "_next_old");
            let cond_env = Env {
                locals: BTreeMap::new(),
                parameters,
                old_parameters,
                fields: field_terms,
                constants: BTreeMap::new(),
                callables: unknown_callables(self.program, Some(producer)),
            };
            let cf = translate_formula(self.program, &mut self.solver, &cond, &cond_env);
            self.solver.add_fact(atom, cf);
        }
    }

    /// A loop: its body is checked once, for an iteration that stands for
    /// every one ([K6]), and the loop is a decision among the alternatives
    /// of its leaves ([K8]).
    fn check_loop(
        &mut self,
        at: &Point,
        site: SiteId,
        loop_body: BodyId,
        initial: &[Expr],
        arms: &[Vec<VarId>],
    ) -> Result<Flow, Error> {
        self.check_operands_o0(
            initial,
            None,
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;

        let head = self.body.bodies[loop_body]
            .head
            .as_ref()
            .expect("a loop head")
            .clone();

        // [P2]: Loop invariant holds for the initial arguments at entry.
        if let Some(inv) = &head.invariant {
            let mut init_env = at.env.clone();
            for (&param_var, init_expr) in head.parameters.iter().zip(initial) {
                let init_term = translate_term(self.program, &mut self.solver, init_expr, &at.env);
                init_env.locals.insert(param_var, init_term);
            }
            let inv_entry = translate_formula(self.program, &mut self.solver, inv, &init_env);
            self.require(
                at,
                inv_entry,
                "P2",
                format!("invariant of loop `{}` may not hold at entry", head.name),
            )?;
        }

        // The names around the loop are restored when its body is checked
        // ([K6], [N5], [O6]).
        let around = self.names();
        let modified_outer = self.enter_loop(at, loop_body, &head, initial);

        self.leaves.insert(loop_body, Vec::new());
        self.active_scopes.push(loop_body);
        // [K6]: Check the loop body for one generic iteration with L₁ = R_d.
        self.check_body_inner(loop_body, at.reach, true, false)?;
        self.active_scopes.pop();
        self.loop_entry_avail.remove(&loop_body);
        let leaves = self.leaves.remove(&loop_body).unwrap_or_default();
        self.restore(around);

        let (arm_atoms, any_arm) = self.loop_alternatives(at, site, arms.len(), &leaves);
        self.join_leaves(&modified_outer, &leaves);
        self.check_leaves_agree(at, &arm_atoms, &leaves)?;
        self.bind_loop_payloads(at, loop_body, arms, &arm_atoms, &leaves)?;
        Ok(Flow::Decided(any_arm))
    }

    /// Makes the names as an iteration of a loop finds them: the parameters
    /// and every name around that the body can change are fresh ([N5],
    /// [I9]), and the invariant holds ([N4]). Gives the names around the
    /// loop that its body can change.
    fn enter_loop(
        &mut self,
        at: &Point,
        loop_body: BodyId,
        head: &LoopHead,
        initial: &[Expr],
    ) -> BTreeSet<VarId> {
        let mut entry_avail = Vec::with_capacity(self.body.vars.len());
        for v in 0..self.body.vars.len() {
            entry_avail.push(self.avail(v));
        }
        self.loop_entry_avail.insert(loop_body, entry_avail);

        for (&param_var, init_expr) in head.parameters.iter().zip(initial) {
            self.record_expr_loan_roots(param_var, init_expr, at.reach);
        }
        self.collect_loop_again_root_vars(loop_body, at.reach);

        // [N5], [I9]: Give fresh logical names to loop parameters
        // and to outer names that the loop body can change.
        let mut modified_outer = BTreeSet::new();
        collect_modified_vars(self.program, self.body, loop_body, &mut modified_outer);
        self.close_modified_with_borrows(&mut modified_outer);
        for &var in &modified_outer {
            if self.body.vars[var].body != loop_body && self.defined[var] != bdd::FALSE {
                let fresh_tid = self.alloc_var_term(var);
                let active_on_loop = self.solver.bdd.and(self.defined[var], at.reach);
                self.set_version(var, active_on_loop, fresh_tid);
                self.forget_capture(var, at.reach);
            }
        }

        for &param_var in &head.parameters {
            let tid = self.alloc_var_term(param_var);
            self.defined[param_var] = at.reach;
            self.holds_on(param_var, at.reach);
            self.versions[param_var] = vec![(at.reach, tid)];
        }

        // [N4]: Inside the loop body, the invariant is assumed on R_d.
        if let Some(inv) = &head.invariant {
            let (iter_env, _) = self.current_env();
            let inv_iter = translate_formula(self.program, &mut self.solver, inv, &iter_env);
            self.solver.add_fact(at.reach, inv_iter);
        }
        modified_outer
    }

    /// The alternatives of a loop: each is taken on the histories of the
    /// leaves that name it ([K4], [K8]). Gives the atom of each and their
    /// disjunction.
    fn loop_alternatives(
        &mut self,
        at: &Point,
        site: SiteId,
        count: usize,
        leaves: &[Leave],
    ) -> (Vec<Formula>, Formula) {
        let mut any_arm = bdd::FALSE;
        let mut arm_atoms = Vec::new();
        for alt_idx in 0..count {
            let atom = self.atom(site, alt_idx);
            arm_atoms.push(atom);
            any_arm = self.solver.bdd.or(any_arm, atom);
            // [K4]: d.a → Rᵢ
            let imp = self.solver.bdd.implies(atom, at.reach);
            self.solver.add_structure(imp);

            // [K8]: d.a ↔ R_{j₁} ∨ … ∨ R_{jₖ}
            let mut leave_disj = bdd::FALSE;
            for leave in leaves {
                if leave.alternative == alt_idx {
                    leave_disj = self.solver.bdd.or(leave_disj, leave.reach);
                }
            }
            let iff = self.solver.bdd.iff(atom, leave_disj);
            self.solver.add_structure(iff);
        }
        self.exclude_each_other(&arm_atoms);
        (arm_atoms, any_arm)
    }

    /// After a loop, a name around it that the body can change is what the
    /// leave that was taken found ([K8]), where it had a value there.
    fn join_leaves(&mut self, modified_outer: &BTreeSet<VarId>, leaves: &[Leave]) {
        for leave in leaves {
            for &var in modified_outer {
                if self.is_in_scope(var) {
                    let mux = self.alloc_var_term(var);
                    let mut values = Vec::new();
                    let mut has_value = bdd::FALSE;
                    for &(h, tid) in &leave.names.versions[var] {
                        let on_leave = self.solver.bdd.and(leave.reach, h);
                        if on_leave != bdd::FALSE {
                            has_value = self.solver.bdd.or(has_value, on_leave);
                            values.push((on_leave, LinearTerm::var(tid)));
                            self.solver
                                .add_def_linear(on_leave, mux, LinearTerm::var(tid));
                        }
                    }
                    self.solver.name_stands_for(mux, values);
                    self.set_version(var, has_value, mux);
                }
            }
        }
    }

    /// [O6](b): on the leaves of one alternative a name around the loop is
    /// as the loop found it, or holds a value on every one of them, or on
    /// none; and after the loop it is as they left it.
    fn check_leaves_agree(
        &mut self,
        at: &Point,
        arm_atoms: &[Formula],
        leaves: &[Leave],
    ) -> Result<(), Error> {
        for (alt_idx, &atom) in arm_atoms.iter().enumerate() {
            for var in 0..self.body.vars.len() {
                if !self.active_scopes.contains(&self.body.vars[var].body) {
                    continue;
                }
                let mut same_as_entry_bad = bdd::FALSE;
                let mut moved_bad = bdd::FALSE;
                let mut avail_bad = bdd::FALSE;
                let entry_a = self.avail(var);
                let mut has_leaf = false;
                for leave in leaves {
                    if leave.alternative != alt_idx {
                        continue;
                    }
                    has_leaf = true;
                    let not_lmov = self.solver.bdd.not(leave.names.moved[var]);
                    let l_avail = self.solver.bdd.and(leave.names.defined[var], not_lmov);
                    let eq_entry = self.solver.bdd.iff(l_avail, entry_a);
                    let not_eq_entry = self.solver.bdd.not(eq_entry);
                    let b_entry = self.solver.bdd.and(leave.reach, not_eq_entry);
                    same_as_entry_bad = self.solver.bdd.or(same_as_entry_bad, b_entry);

                    let b_mov = self.solver.bdd.and(leave.reach, l_avail);
                    moved_bad = self.solver.bdd.or(moved_bad, b_mov);

                    let not_lav = self.solver.bdd.not(l_avail);
                    let b_av = self.solver.bdd.and(leave.reach, not_lav);
                    avail_bad = self.solver.bdd.or(avail_bad, b_av);
                }
                if !has_leaf || same_as_entry_bad == bdd::FALSE {
                    continue;
                }
                let about = "the ownership of a name after a loop";
                if self.has_no_model(same_as_entry_bad, "O6", about) {
                    continue;
                }
                if self.has_no_model(moved_bad, "O6", about) {
                    self.moved[var] = self.solver.bdd.or(self.moved[var], atom);
                    continue;
                }
                if self.has_no_model(avail_bad, "O6", about) {
                    self.bound_on(var, atom);
                    continue;
                }
                self.exclude(
                    at,
                    same_as_entry_bad,
                    "O6",
                    format!(
                        "loop leaves disagree on ownership of outer `{}`",
                        self.body.vars[var].name
                    ),
                )?;
            }
        }
        Ok(())
    }

    /// Binds the payload names of each alternative of a loop to what its
    /// leaves carry ([O1], [K8]).
    fn bind_loop_payloads(
        &mut self,
        at: &Point,
        loop_body: BodyId,
        arms: &[Vec<VarId>],
        arm_atoms: &[Formula],
        leaves: &[Leave],
    ) -> Result<(), Error> {
        for (alt_idx, arm_vars) in arms.iter().enumerate() {
            let atom = arm_atoms[alt_idx];
            for (field_pos, &var_id) in arm_vars.iter().enumerate() {
                self.unbound(at, var_id, atom)?;
                let out_tid = self.alloc_var_term(var_id);
                let out_is_borrow_or_view = self
                    .program
                    .contains_borrow_or_view(&self.body.vars[var_id].ty);
                for leave in leaves {
                    if leave.alternative == alt_idx {
                        if let Some(val_term) = leave.payload.get(field_pos) {
                            if *self.body.vars[var_id].ty.deref_type() == Type::Bool {
                                let b = self.solver.le(&LinearTerm::from_i128(1), val_term);
                                self.solver.add_def_bool(leave.reach, out_tid, b);
                            } else {
                                self.solver
                                    .add_def_linear(leave.reach, out_tid, val_term.clone());
                            }
                        }
                        if out_is_borrow_or_view && let Some(proots) = leave.roots.get(field_pos) {
                            for &(lg, rv) in proots {
                                if !self.var_in_body_tree(rv, loop_body) {
                                    let rj_lg = self.solver.bdd.and(leave.reach, lg);
                                    let g = self.solver.bdd.and(atom, rj_lg);
                                    self.push_var_loan_root(var_id, g, rv);
                                }
                            }
                        }
                    }
                }
                self.set_version(var_id, atom, out_tid);
                self.bound_on(var_id, atom);
            }
        }
        Ok(())
    }

    /// A lexical boundary ([F5]): `B₂` begins in the states in which a
    /// statement of `B₁` may fault, and the statement after the boundary is
    /// reached from the end of `B₁` alone. `live` is `Lᵢ`.
    #[allow(clippy::too_many_arguments)]
    fn check_boundary(
        &mut self,
        at: &Point,
        live: Formula,
        site: SiteId,
        b1_body: BodyId,
        captures: &[VarId],
        contingency_vars: &[VarId],
        message_var: Option<VarId>,
        b2_body: BodyId,
    ) -> Result<Flow, Error> {
        // [TK5]: no task set is available at a lexical boundary, so the
        // fault of a member of a set around it never arrives inside it.
        for var in 0..self.body.vars.len() {
            if matches!(self.body.vars[var].ty, Type::Tasks(_, _))
                && self.active_scopes.contains(&self.body.vars[var].body)
            {
                let available = self.avail(var);
                let held = self.solver.bdd.and(at.reach, available);
                self.exclude(
                    at,
                    held,
                    "TK5",
                    format!(
                        "task set `{}` may be available at a boundary statement",
                        self.body.vars[var].name
                    ),
                )?;
            }
        }
        let cap_terms = self.take_into_care(at, captures)?;
        let outer = self.names();
        let outer_permits_faults = self.permits_faults;
        let outer_in_contingency = self.in_contingency;

        // Check `B₁` with fault permission enabled ([F5]). The
        // boundary has `x̄` in its care while `B₁` runs, and the
        // states in which `B₁` may fault are where `B₂` begins.
        self.care.push((b1_body, captures.to_vec()));
        self.fault_frames.push(Vec::new());
        self.active_scopes.push(b1_body);
        self.permits_faults = true;
        self.in_contingency = false;
        let b1_exit_live = self.check_body_inner(b1_body, at.reach, at.in_loop, true)?;
        self.boundary_fallthrough_live.insert(b1_body, b1_exit_live);
        let (_, b1_visible) = self.current_env();
        self.check_scope_obligations(&[b1_body], b1_exit_live, at.line, &b1_visible, at.in_loop)?;
        self.active_scopes.pop();
        self.care.pop();
        let fault_states = self.fault_frames.pop().unwrap_or_default();
        let after_work = self.names();

        // Check `B₂` with the names around the boundary as they were before
        // `B₁`, and with the names of the contingency bound.
        self.restore(outer.clone());
        self.enter_contingency(at, b1_body, contingency_vars, &cap_terms, message_var);
        // [F5]: `B₂` runs after a fault at a statement of `B₁`,
        // so its histories are those of the statements of `B₁`
        // that may fault, and none when there is no such
        // statement.
        let mut faulted = bdd::FALSE;
        for state in &fault_states {
            faulted = self.solver.bdd.or(faulted, state.reach);
        }
        let b2_live = self.solver.bdd.and(at.reach, faulted);
        let outer_after_fault = self
            .after_fault
            .replace((fault_states, self.active_scopes.len()));
        self.active_scopes.push(b2_body);
        self.permits_faults = outer_permits_faults;
        self.in_contingency = true;
        self.check_body_inner(b2_body, b2_live, at.in_loop, false)?;
        self.active_scopes.pop();
        self.after_fault = outer_after_fault;

        // After the boundary the names are as the end of `B₁` left them, and
        // as they were where the statement was not selected.
        self.permits_faults = outer_permits_faults;
        self.in_contingency = outer_in_contingency;
        let bypassed = self.solver.bdd.minus(live, at.guard);
        self.join_names(&outer, bypassed, &after_work, b1_exit_live);
        let d_done = self.atom(site, 0);
        let iff = self.solver.bdd.iff(d_done, b1_exit_live);
        self.solver.add_structure(iff);
        Ok(Flow::Decided(d_done))
    }

    /// [F5]: the names that a boundary takes into its care hold their
    /// values, and the boundary has them from here on. Gives their terms.
    fn take_into_care(&mut self, at: &Point, captures: &[VarId]) -> Result<Vec<LinearTerm>, Error> {
        let mut cap_terms = Vec::with_capacity(captures.len());
        for &cap_var in captures {
            self.check_available(cap_var, at.reach, at.line, &at.visible, at.in_loop)?;
            let cap_term = at
                .env
                .locals
                .get(&cap_var)
                .cloned()
                .unwrap_or_else(|| LinearTerm::from_i128(0));
            cap_terms.push(cap_term);
            if self.program.kind(&self.body.vars[cap_var].ty) != Kind::Copy {
                self.moved[cap_var] = self.solver.bdd.or(self.moved[cap_var], at.reach);
            }
        }
        Ok(cap_terms)
    }

    /// Makes the names as the contingency of a lexical boundary finds them:
    /// what `B₁` can change of the names around it is fresh, and the names
    /// of the contingency are bound to what the boundary took and to the
    /// message.
    fn enter_contingency(
        &mut self,
        at: &Point,
        b1_body: BodyId,
        contingency_vars: &[VarId],
        cap_terms: &[LinearTerm],
        message_var: Option<VarId>,
    ) {
        let mut b1_modified = BTreeSet::new();
        collect_modified_vars(self.program, self.body, b1_body, &mut b1_modified);
        self.close_modified_with_borrows(&mut b1_modified);
        for &var in &b1_modified {
            if self.active_scopes.contains(&self.body.vars[var].body)
                && self.defined[var] != bdd::FALSE
            {
                let fresh_tid = self.alloc_var_term(var);
                let on_b2 = self.solver.bdd.and(self.defined[var], at.reach);
                self.set_version(var, on_b2, fresh_tid);
            }
        }
        for (cvar, cap_term) in contingency_vars.iter().zip(cap_terms) {
            let _ = self.bind_value_term(*cvar, at.reach, cap_term.clone());
            self.bound_on(*cvar, at.reach);
        }
        if let Some(mvar) = message_var {
            let mtid = self.alloc_var_term(mvar);
            self.set_version(mvar, at.reach, mtid);
            self.bound_on(mvar, at.reach);
        }
    }

    /// A named boundary is supervised ([F5], [O0], [F3], [F1]).
    fn check_supervise(
        &mut self,
        at: &Point,
        bid: BoundaryId,
        arguments: &[Expr],
    ) -> Result<Flow, Error> {
        let bdef = &self.program.boundaries[bid];
        let bname = bdef.name.clone();
        if self.in_contingency && self.is_feasible(at.reach) {
            return Err(Error {
                control: self.owner_name.clone(),
                line: at.line,
                clause: "F5",
                message: format!("contingency may not supervise boundary `{bname}`"),
                counterexample: None,
            });
        }
        let b_param_tys: Vec<Type> = bdef.parameters.iter().map(|p| p.ty.clone()).collect();
        self.check_operands_o0(
            arguments,
            Some(&b_param_tys),
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;
        // A suspension inside the boundary leaves its caller parked. A fault from
        // a member of the caller's own set is delivered in this activation.
        if bdef.is_async {
            self.check_await(at, self.boundary_may_fault[bid])?;
        }
        let uses = bdef.uses.clone();
        self.check_effects(&uses, &bname, at.reach, at.line)?;
        if self.boundary_may_fault[bid] {
            self.check_may_fault(at.reach, at.line, &at.visible, at.in_loop)?;
        }
        Ok(Flow::On)
    }

    /// `↑`: the loop goes round with new arguments ([P2], [O5], [O6]).
    fn check_again(
        &mut self,
        at: &Point,
        target_body: BodyId,
        arguments: &[Expr],
    ) -> Result<Flow, Error> {
        self.check_operands_o0(
            arguments,
            None,
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;
        let head = self.body.bodies[target_body]
            .head
            .as_ref()
            .expect("a loop head")
            .clone();
        // [P2]: Loop invariant holds for the new arguments at `↑`.
        if let Some(inv) = &head.invariant {
            let mut next_env = at.env.clone();
            for (&param_var, arg_expr) in head.parameters.iter().zip(arguments) {
                let arg_term = translate_term(self.program, &mut self.solver, arg_expr, &at.env);
                next_env.locals.insert(param_var, arg_term);
            }
            let inv_again = translate_formula(self.program, &mut self.solver, inv, &next_env);
            self.require(
                at,
                inv_again,
                "P2",
                format!("invariant of loop `{}` may not hold at `↑`", head.name),
            )?;
        }
        self.check_loop_repeat_scope(target_body, at.reach, at.line, "↑", &at.visible, at.in_loop)?;
        Ok(Flow::Ended)
    }

    /// `□`: the innermost loop is left by an alternative, and the leave is
    /// kept for the end of the loop ([K8]).
    fn check_leave(
        &mut self,
        at: &Point,
        alternative: usize,
        payload: &[Expr],
    ) -> Result<Flow, Error> {
        self.check_operands_o0(
            payload,
            None,
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;
        let payload_terms: Vec<LinearTerm> = payload
            .iter()
            .map(|e| translate_term(self.program, &mut self.solver, e, &at.env))
            .collect();
        let payload_roots: Vec<Vec<(Formula, VarId)>> = payload
            .iter()
            .map(|e| self.expr_loan_roots(e, bdd::TRUE))
            .collect();
        let target_loop_pos = self
            .active_scopes
            .iter()
            .rposition(|&b| self.body.bodies[b].head.is_some());
        if let Some(pos) = target_loop_pos {
            let target_loop = self.active_scopes[pos];
            let ended: Vec<BodyId> = self.active_scopes[pos..].to_vec();
            self.check_scope_obligations(&ended, at.reach, at.line, &at.visible, at.in_loop)?;
            let leave = Leave {
                alternative,
                reach: at.reach,
                payload: payload_terms,
                names: self.names(),
                roots: payload_roots,
            };
            if let Some(list) = self.leaves.get_mut(&target_loop) {
                list.push(leave);
            }
        }
        Ok(Flow::Ended)
    }

    /// `■`: the control ends by an alternative of its contract ([P4],
    /// [O5]).
    fn check_exit(
        &mut self,
        at: &Point,
        alternative: usize,
        payload: &[Expr],
    ) -> Result<Flow, Error> {
        self.check_operands_o0(
            payload,
            None,
            at.reach,
            &at.env,
            at.line,
            &at.visible,
            at.in_loop,
        )?;
        let entry = &self.contract[alternative];
        // [P4]: Contract condition `⇐ φₐ` at `■`.
        if let Some(cond) = &entry.condition {
            let payload_terms: Vec<LinearTerm> = payload
                .iter()
                .map(|e| translate_term(self.program, &mut self.solver, e, &at.env))
                .collect();
            let exit_parameters: Vec<LinearTerm> = self
                .param_types
                .iter()
                .enumerate()
                .map(|(pidx, pty)| {
                    if self.program.has_exclusive_borrow(pty) {
                        at.env
                            .locals
                            .get(&pidx)
                            .cloned()
                            .unwrap_or_else(|| self.entry_parameters[pidx].clone())
                    } else {
                        self.entry_parameters[pidx].clone()
                    }
                })
                .collect();
            let exit_env = Env {
                locals: BTreeMap::new(),
                parameters: exit_parameters,
                old_parameters: self.entry_parameters.clone(),
                fields: payload_terms,
                constants: BTreeMap::new(),
                callables: self.own_callables.clone(),
            };
            let cond_formula = translate_formula(self.program, &mut self.solver, cond, &exit_env);
            self.require(
                at,
                cond_formula,
                "P4",
                format!(
                    "condition of exit alternative `{}` may not hold",
                    entry.name
                ),
            )?;
        }
        let all_scopes = self.active_scopes.clone();
        self.check_scope_obligations(&all_scopes, at.reach, at.line, &at.visible, at.in_loop)?;
        Ok(Flow::Ended)
    }

    /// A fault with a message ([F1], [F6]).
    fn check_fault(&mut self, at: &Point, message: &Expr) -> Result<Flow, Error> {
        self.obligations(at, message)?;
        self.check_consume_expr(message, at.reach, at.line, &at.visible, at.in_loop)?;
        self.check_may_fault(at.reach, at.line, &at.visible, at.in_loop)?;
        if self.in_contingency && self.is_feasible(at.reach) {
            self.boundary_can_fault = true;
        }
        Ok(Flow::Ended)
    }

    /// A contingency passes its fault on ([F1], [F6]).
    fn check_escalate(&mut self, at: &Point) -> Result<Flow, Error> {
        self.check_may_fault(at.reach, at.line, &at.visible, at.in_loop)?;
        if self.in_contingency && self.is_feasible(at.reach) {
            self.boundary_can_fault = true;
        }
        Ok(Flow::Ended)
    }

    /// A contingency ends the run: every scope ends, in each state in which
    /// the work may have faulted ([O5]).
    fn check_terminate(&mut self, at: &Point) -> Result<Flow, Error> {
        let all_scopes = self.active_scopes.clone();
        self.for_each_fault_state(at.reach, |checker, reach| {
            checker.check_scope_obligations(&all_scopes, reach, at.line, &at.visible, at.in_loop)
        })?;
        Ok(Flow::Ended)
    }

    /// A contingency restarts a loop around its boundary ([P2], and the
    /// scopes end as at `↑`).
    fn check_recover(&mut self, at: &Point, target_body: BodyId) -> Result<Flow, Error> {
        let head = self.body.bodies[target_body]
            .head
            .as_ref()
            .expect("a loop head")
            .clone();
        if let Some(inv) = head.invariant.clone() {
            let inv_rec = translate_formula(self.program, &mut self.solver, &inv, &at.env);
            self.require(
                at,
                inv_rec,
                "P2",
                "loop invariant may not hold at `recover ↑`",
            )?;
        }
        // [E-Contingency]: the parameters of the loop are read
        // as operands ([O2], [O3]), and then the scopes end as
        // at `↑` ([O5], [O6]).
        let target = target_body;
        self.for_each_fault_state(at.reach, |checker, reach| {
            for &parameter in &head.parameters {
                checker.check_available(parameter, reach, at.line, &at.visible, at.in_loop)?;
                if checker.program.kind(&checker.body.vars[parameter].ty) != Kind::Copy {
                    checker.moved[parameter] =
                        checker.solver.bdd.or(checker.moved[parameter], reach);
                }
            }
            checker.check_loop_repeat_scope(
                target,
                reach,
                at.line,
                "recover ↑",
                &at.visible,
                at.in_loop,
            )
        })?;
        Ok(Flow::Ended)
    }

    /// `⊥`: no history reaches the statement ([P6]).
    fn check_impossible(&mut self, at: &Point) -> Result<Flow, Error> {
        // [P6]: Θ ⊨ ¬Rᵢ
        self.exclude(at, at.reach, "P6", "`⊥` may be reachable on this history")?;
        Ok(Flow::Ended)
    }
}

fn freeze_place(program: &Program, solver: &mut Solver, place: &Place, env: &Env) -> FrozenPlace {
    let steps = place
        .steps
        .iter()
        .filter_map(|s| match s {
            PlaceStep::Open(_) => {
                unreachable!(
                    "an opening is a logical name of its own, and abbreviates no place ([I7])"
                )
            }
            PlaceStep::Field(sid, fidx, ty) => Some(FrozenStep::Field(*sid, *fidx, ty.clone())),
            PlaceStep::Index(idx_expr, ty) => {
                let it = translate_term(program, solver, idx_expr, env);
                Some(FrozenStep::Index(it, ty.clone()))
            }
            PlaceStep::Unbox(_) => None,
            PlaceStep::Range(..) | PlaceStep::Bytes => {
                unreachable!("a slice or a byte view is not an abbreviation of a place ([I7])")
            }
        })
        .collect();
    FrozenPlace {
        root: place.root,
        root_ty: place.root_ty.clone(),
        steps,
    }
}

fn functional_update_frozen(
    program: &Program,
    solver: &mut Solver,
    cur_term: LinearTerm,
    cur_ty: &Type,
    steps: &[FrozenStep],
    new_val: LinearTerm,
) -> LinearTerm {
    let Some((first, rest)) = steps.split_first() else {
        return new_val;
    };
    match first {
        FrozenStep::Field(sid, fidx, fty) => {
            let sdef = &program.structs[*sid];
            let sub_old = translate_field_term(solver, cur_term.clone(), *sid, *fidx, fty);
            let updated_field =
                functional_update_frozen(program, solver, sub_old, fty, rest, new_val);
            let mut fields = Vec::with_capacity(sdef.fields.len());
            for (idx, field_param) in sdef.fields.iter().enumerate() {
                if idx == *fidx {
                    fields.push(updated_field.clone());
                } else {
                    fields.push(translate_field_term(
                        solver,
                        cur_term.clone(),
                        *sid,
                        idx,
                        &field_param.ty,
                    ));
                }
            }
            let cid = solver.intern_term(AtomTerm::StructCtor(*sid, fields));
            solver.register_sort(cid, cur_ty.deref_type());
            solver.instantiate_all();
            LinearTerm::var(cid)
        }
        FrozenStep::Index(idx_term, ety) => {
            let sub_old = translate_index_term(solver, cur_term.clone(), idx_term.clone(), ety);
            let updated_elem =
                functional_update_frozen(program, solver, sub_old, ety, rest, new_val);
            solver.tie_length(&cur_term);
            let uid = solver.intern_term(AtomTerm::Update {
                base: cur_term,
                index: idx_term.clone(),
                value: updated_elem,
            });
            solver.register_sort(uid, cur_ty.deref_type());
            solver.instantiate_all();
            LinearTerm::var(uid)
        }
    }
}

/// The control whose contract the outcome type names ([C4]), where a control
/// gives the type its name.
fn outcome_control(program: &Program, outcome: OutcomeId) -> Option<ControlId> {
    let name = &program.outcomes[outcome].name;
    program
        .controls
        .iter()
        .position(|control| &control.name == name)
}

fn max_param_index(expr: &Expr) -> usize {
    match expr {
        Expr::Cell(inner, _) | Expr::Contents(inner, _) => max_param_index(inner),
        // The callable parameter called is a parameter the formula names.
        Expr::Apply(var, args, _) => args
            .iter()
            .map(max_param_index)
            .fold(parameter_index(var) + 1, usize::max),
        Expr::Lambda(_, args, _) => args.iter().map(max_param_index).max().unwrap_or(0),
        Expr::Callee(..) => 0,
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax
        | Expr::Var(VarRef::Local(_), _)
        | Expr::Var(VarRef::Field(_), _) => 0,
        Expr::Var(VarRef::Parameter(idx), _) | Expr::Old(idx, _) => *idx + 1,
        Expr::Borrow(_, place, _) => place
            .steps
            .iter()
            .flat_map(PlaceStep::exprs)
            .map(max_param_index)
            .max()
            .unwrap_or(0),
        Expr::Move(inner, _)
        | Expr::Field(inner, _, _, _)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Trim(inner)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner) => max_param_index(inner),
        Expr::Index(l, r, _)
        | Expr::Arithmetic(_, l, r, _)
        | Expr::FloatArithmetic(_, l, r, _)
        | Expr::Total(_, _, l, r, _)
        | Expr::Compare(_, l, r)
        | Expr::And(l, r)
        | Expr::ScalarBoundary(l, r)
        | Expr::Or(l, r) => max_param_index(l).max(max_param_index(r)),
        Expr::Cond(_, c, l, r, _) => max_param_index(c)
            .max(max_param_index(l))
            .max(max_param_index(r)),
        Expr::Struct(_, items, _)
        | Expr::Variant(_, _, items, _)
        | Expr::Vector(items, _)
        | Expr::TextJoin(items)
        | Expr::Call(_, items, _) => items.iter().map(max_param_index).max().unwrap_or(0),
    }
}

/// Visit a site followed by the sites guarded by one of its alternatives.
/// Interleaving independent decisions with their guarded decisions makes even
/// the conjunction of the site structures grow exponentially (RC44).
fn history_site_order(body: &ControlBody) -> Vec<SiteId> {
    let mut parents = vec![None; body.sites.len()];
    for block in &body.bodies {
        for statement in &block.statements {
            let Selector::Atom(parent, _) = statement.selector else {
                continue;
            };
            match &statement.command {
                Command::Test { site, .. }
                | Command::Decide { site, .. }
                | Command::Loop { site, .. }
                | Command::Boundary { site, .. } => parents[*site] = Some(parent),
                // The sites of the operands and the form's own, which the
                // resolver declares in that order.
                Command::First { site, operands, .. } => {
                    for operand in operands {
                        parents[operand.site] = Some(parent);
                    }
                    parents[*site] = Some(parent);
                }
                _ => {}
            }
        }
    }
    // Site IDs are in declaration order. Keep that order among roots and
    // among siblings. The resolver binds a selector only to earlier sites.
    let mut children = vec![Vec::new(); parents.len()];
    let mut pending = Vec::new();
    for (site, parent) in parents.into_iter().enumerate() {
        match parent {
            Some(parent) => children[parent].push(site),
            None => pending.push(site),
        }
    }
    pending.reverse();
    let mut order = Vec::with_capacity(body.sites.len());
    while let Some(site) = pending.pop() {
        order.push(site);
        pending.extend(children[site].iter().rev());
    }
    order
}

/// The captures of `body`, each with the next site of its block after it: the
/// site that decides the outcome, as a rule. The hidden atoms of a capture stand
/// before those of this site in the order of the history atoms, since what ties
/// the two would make a diagram grow that has them far apart (RC44).
fn captures_before(body: &ControlBody) -> (Vec<Vec<StatementPlace>>, Vec<StatementPlace>) {
    let mut before = vec![Vec::new(); body.sites.len()];
    let mut last = Vec::new();
    for (id, block) in body.bodies.iter().enumerate() {
        let mut open = Vec::new();
        for (index, statement) in block.statements.iter().enumerate() {
            match &statement.command {
                Command::Capture { .. } => open.push((id, index)),
                Command::Test { site, .. }
                | Command::Decide { site, .. }
                | Command::First { site, .. }
                | Command::Loop { site, .. }
                | Command::Boundary { site, .. } => before[*site].append(&mut open),
                _ => {}
            }
        }
        last.append(&mut open);
    }
    (before, last)
}

/// The history atoms of the alternatives of each capture of a body ([PL1]).
type CaptureAtoms = BTreeMap<StatementPlace, Vec<usize>>;

fn solver_for_control_body(
    program: &Program,
    body: &ControlBody,
    policed: bool,
) -> (Solver, Vec<Vec<usize>>, CaptureAtoms) {
    let mut history_names = Vec::new();
    let mut site_atoms = vec![Vec::new(); body.sites.len()];
    let mut capture_atoms = CaptureAtoms::new();
    let (before, last) = if policed {
        captures_before(body)
    } else {
        (vec![Vec::new(); body.sites.len()], Vec::new())
    };
    let mut hide = |place: &StatementPlace, history_names: &mut Vec<(String, String)>| {
        let Command::Capture { var, operation, .. } =
            &body.bodies[place.0].statements[place.1].command
        else {
            unreachable!("the place of a capture");
        };
        let name = &body.vars[*var].name;
        let contract = operation.contract(program);
        let first = history_names.len();
        history_names.extend(contract.into_iter().map(|alt| (name.clone(), alt.name)));
        capture_atoms.insert(*place, (first..history_names.len()).collect());
    };
    for id in history_site_order(body) {
        for place in &before[id] {
            hide(place, &mut history_names);
        }
        let site = &body.sites[id];
        for alt in &site.alternatives {
            site_atoms[id].push(history_names.len());
            history_names.push((site.name.clone(), alt.clone()));
        }
    }
    for place in &last {
        hide(place, &mut history_names);
    }
    let mut report_order: Vec<usize> = Vec::with_capacity(history_names.len());
    for (captures, atoms) in before.iter().zip(&site_atoms) {
        report_order.extend(captures.iter().flat_map(|place| &capture_atoms[place]));
        report_order.extend(atoms);
    }
    report_order.extend(last.iter().flat_map(|place| &capture_atoms[place]));
    let mut solver = Solver::with_history_order(history_names, report_order);
    register_program_structs(program, &mut solver);
    (solver, site_atoms, capture_atoms)
}

/// The formula of a selector over the history atoms of the sites.
fn selector(solver: &mut Solver, site_atoms: &[Vec<usize>], sel: &Selector) -> Formula {
    match sel {
        Selector::Top => bdd::TRUE,
        Selector::Atom(site, alt_pos) => solver.bdd.variable(site_atoms[*site][*alt_pos]),
        Selector::Not(inner) => {
            let f = selector(solver, site_atoms, inner);
            solver.bdd.not(f)
        }
        Selector::And(l, r) => {
            let fl = selector(solver, site_atoms, l);
            let fr = selector(solver, site_atoms, r);
            solver.bdd.and(fl, fr)
        }
        Selector::Or(l, r) => {
            let fl = selector(solver, site_atoms, l);
            let fr = selector(solver, site_atoms, r);
            solver.bdd.or(fl, fr)
        }
    }
}

fn check_boundary(
    program: &Program,
    boundary: &BoundaryDef,
    boundary_may_fault: &[bool],
    certificates: &mut Proofs,
    warnings: &mut Vec<crate::surface::Warning>,
) -> Result<bool, Error> {
    // 1. Check `B₁` (`boundary.body`) with `permits_faults = true` and `retains` checked ([F6]).
    let (solver1, site_atoms1, capture_atoms1) =
        solver_for_control_body(program, &boundary.body, certificates.policed);
    let var_count1 = boundary.body.vars.len();
    let constants1 = find_constant_locals(program, &boundary.body, boundary.parameters.len());
    let mut checker1 = BodyChecker {
        program,
        owner_name: boundary.name.clone(),
        allowed_uses: boundary.uses.clone(),
        contract: Vec::new(),
        param_types: boundary.parameters.iter().map(|p| p.ty.clone()).collect(),
        body: &boundary.body,
        boundary_may_fault,
        asked_again: asked_again(program, &boundary.body),
        solver: solver1,
        site_atoms: site_atoms1,
        capture_atoms: capture_atoms1,
        defined: vec![bdd::FALSE; var_count1],
        moved: vec![bdd::FALSE; var_count1],
        versions: vec![Vec::new(); var_count1],
        entry_parameters: Vec::new(),
        own_callables: Vec::new(),
        constants: constants1,
        captured: BTreeMap::new(),
        local_borrows: BTreeMap::new(),
        var_loan_roots: vec![Vec::new(); var_count1],
        stmt_r: BTreeMap::new(),
        available_sets: BTreeMap::new(),
        stmt_visible: BTreeMap::new(),
        around: BTreeMap::new(),
        boundary_fallthrough_live: BTreeMap::new(),
        loop_entry_avail: BTreeMap::new(),
        active_scopes: vec![0],
        leaves: BTreeMap::new(),
        permits_faults: true,
        in_contingency: false,
        retained_vars: boundary.retains.clone(),
        boundary_can_fault: false,
        fault_frames: Vec::new(),
        after_fault: None,
        named_work: true,
        work_can_fault: false,
        care: Vec::new(),
        named_contingency: false,
        certificates,
        warnings,
        at_line: 1,
        trouble: None,
    };
    for param_idx in 0..boundary.parameters.len() {
        let tid = checker1.alloc_var_term(param_idx);
        checker1.defined[param_idx] = bdd::TRUE;
        checker1.versions[param_idx] = vec![(bdd::TRUE, tid)];
        checker1.entry_parameters.push(LinearTerm::var(tid));
    }
    let result = checker1
        .check_body(0, bdd::TRUE, false)
        .and_then(|()| checker1.check_loans());
    checker1.settle(result)?;
    let work_can_fault = checker1.work_can_fault;
    checker1.close();

    // 2. Check `B₂` (`boundary.contingency`) with `retains` + `message` bound ([F6]).
    let cont_param_count = boundary.retains.len() + 1;
    let (solver2, site_atoms2, capture_atoms2) =
        solver_for_control_body(program, &boundary.contingency, certificates.policed);
    let var_count2 = boundary.contingency.vars.len();
    let constants2 = find_constant_locals(program, &boundary.contingency, cont_param_count);
    let mut checker2 = BodyChecker {
        program,
        owner_name: format!("{} contingency", boundary.name),
        allowed_uses: boundary.uses.clone(),
        contract: Vec::new(),
        param_types: boundary
            .retains
            .iter()
            .map(|&r| boundary.parameters[r].ty.clone())
            .chain(std::iter::once(Type::String))
            .collect(),
        body: &boundary.contingency,
        boundary_may_fault,
        asked_again: asked_again(program, &boundary.contingency),
        solver: solver2,
        site_atoms: site_atoms2,
        capture_atoms: capture_atoms2,
        defined: vec![bdd::FALSE; var_count2],
        moved: vec![bdd::FALSE; var_count2],
        versions: vec![Vec::new(); var_count2],
        entry_parameters: Vec::new(),
        own_callables: Vec::new(),
        constants: constants2,
        captured: BTreeMap::new(),
        local_borrows: BTreeMap::new(),
        var_loan_roots: vec![Vec::new(); var_count2],
        stmt_r: BTreeMap::new(),
        available_sets: BTreeMap::new(),
        stmt_visible: BTreeMap::new(),
        around: BTreeMap::new(),
        boundary_fallthrough_live: BTreeMap::new(),
        loop_entry_avail: BTreeMap::new(),
        active_scopes: vec![0],
        leaves: BTreeMap::new(),
        permits_faults: true,
        in_contingency: true,
        retained_vars: Vec::new(),
        boundary_can_fault: false,
        fault_frames: Vec::new(),
        after_fault: None,
        named_work: false,
        work_can_fault: false,
        care: Vec::new(),
        named_contingency: true,
        certificates,
        warnings,
        at_line: 1,
        trouble: None,
    };
    for param_idx in 0..cont_param_count.min(var_count2) {
        let tid = checker2.alloc_var_term(param_idx);
        checker2.defined[param_idx] = bdd::TRUE;
        checker2.versions[param_idx] = vec![(bdd::TRUE, tid)];
        checker2.entry_parameters.push(LinearTerm::var(tid));
    }
    // [F6]: `B₂` runs after a fault of `B₁`, and on no history when `B₁`
    // cannot fault.
    let entry2 = if work_can_fault {
        bdd::TRUE
    } else {
        bdd::FALSE
    };
    let result = checker2
        .check_body(0, entry2, false)
        .and_then(|()| checker2.check_loans());
    checker2.settle(result)?;
    let can_fault = checker2.boundary_can_fault;
    checker2.close();
    Ok(can_fault)
}

fn check_control(
    program: &Program,
    control: &Control,
    boundary_may_fault: &[bool],
    certificates: &mut Proofs,
    warnings: &mut Vec<crate::surface::Warning>,
) -> Result<(), Error> {
    let body = control.body.as_ref().expect("a defined control");
    let (solver, site_atoms, capture_atoms) =
        solver_for_control_body(program, body, certificates.policed);
    let var_count = body.vars.len();
    let constants = find_constant_locals(program, body, control.parameters.len());

    let mut checker = BodyChecker {
        program,
        owner_name: control.name.clone(),
        allowed_uses: control.uses.clone(),
        contract: control.contract.clone(),
        param_types: control.parameters.iter().map(|p| p.ty.clone()).collect(),
        body,
        boundary_may_fault,
        asked_again: asked_again(program, body),
        solver,
        site_atoms,
        capture_atoms,
        defined: vec![bdd::FALSE; var_count],
        moved: vec![bdd::FALSE; var_count],
        versions: vec![Vec::new(); var_count],
        entry_parameters: Vec::new(),
        own_callables: control
            .parameters
            .iter()
            .enumerate()
            .map(|(index, parameter)| {
                matches!(parameter.ty, Type::Callable(_)).then_some(Given::Symbol(index))
            })
            .collect(),
        constants,
        captured: BTreeMap::new(),
        local_borrows: BTreeMap::new(),
        var_loan_roots: vec![Vec::new(); var_count],
        stmt_r: BTreeMap::new(),
        available_sets: BTreeMap::new(),
        stmt_visible: BTreeMap::new(),
        around: BTreeMap::new(),
        boundary_fallthrough_live: BTreeMap::new(),
        loop_entry_avail: BTreeMap::new(),
        active_scopes: vec![0],
        leaves: BTreeMap::new(),
        permits_faults: control.faults,
        in_contingency: false,
        retained_vars: Vec::new(),
        boundary_can_fault: false,
        fault_frames: Vec::new(),
        after_fault: None,
        named_work: false,
        work_can_fault: false,
        care: Vec::new(),
        named_contingency: false,
        certificates,
        warnings,
        at_line: 1,
        trouble: None,
    };

    for param_idx in 0..control.parameters.len() {
        let tid = checker.alloc_var_term(param_idx);
        checker.defined[param_idx] = bdd::TRUE;
        checker.versions[param_idx] = vec![(bdd::TRUE, tid)];
        checker.entry_parameters.push(LinearTerm::var(tid));
    }

    if let Some(pre) = &control.precondition {
        let (env, _) = checker.current_env();
        let pre_formula = translate_formula(program, &mut checker.solver, pre, &env);
        checker.solver.add_fact(bdd::TRUE, pre_formula);
    }

    let result = checker
        .check_body(0, bdd::TRUE, false)
        .and_then(|()| checker.check_loans());
    checker.settle(result)?;
    checker.close();
    Ok(())
}

// ============================================================================
// Pass 2: Static ROBDD Loan Checking ([L1]-[L5], [L2a])
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum LoanRoot {
    Owned(VarId),
    Behind(VarId, Vec<(StructId, usize)>),
    ParamOrigin(usize),
    /// The shared borrows of the view behind a parameter of type `&~V`,
    /// which the caller lent before the call and which nothing in it can
    /// change: what a payload `∈ y.*` may hold ([T4], [L4]).
    ParamHeld(usize),
    /// The contents of the cell at the place, which has the cell type
    /// given: a place of their own and no part of the cell's ([B6],
    /// section 7.5).
    Contents(Box<LoanPlace>, Type),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum LoanStep {
    Field(StructId, usize),
    Elem,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LoanPlace {
    root: LoanRoot,
    steps: Vec<LoanStep>,
}

impl LoanPlace {
    fn overlaps(&self, other: &LoanPlace) -> bool {
        match (&self.root, &other.root) {
            // The contents of two cells are one place unless the two
            // cannot be one cell (section 7.5). A loan on the contents has
            // no path of its own: a borrow made through an opening is a
            // borrow behind the name of the opening.
            (LoanRoot::Contents(cell, ty), LoanRoot::Contents(other_cell, other_ty)) => {
                one_cell(cell, ty, other_cell, other_ty)
            }
            // The contents of a cell are no part of a place of a name.
            (LoanRoot::Contents(..), _) | (_, LoanRoot::Contents(..)) => false,
            (root, other_root) => {
                root == other_root && self.steps.iter().zip(&other.steps).all(|(a, b)| a == b)
            }
        }
    }
}

/// How a command waits ([L3] (a)), in the words of the message: by an
/// `await`,
const AWAIT: &str = "`await`";
/// or by the supervision of an `async boundary`, whose body waits in the
/// supervising task.
const SUPERVISE: &str = "supervise an `async boundary`, whose body waits,";

/// Whether a cell type mentions a type parameter: the resource that stands
/// for one in an abstract instance (`‹f.p›`), in the type or in the name
/// of an instance it holds.
fn mentions_a_parameter(ty: &Type) -> bool {
    ty.to_string().contains('‹')
}

/// Whether two cell types are taken for one: unless they differ and
/// neither mentions a type parameter (section 7.5, [L3]).
fn one_cell_type(a: &Type, b: &Type) -> bool {
    a == b || mentions_a_parameter(a) || mentions_a_parameter(b)
}

/// Whether two places that do not overlap are told apart by their roots:
/// both are places of names that own their values, or both are places
/// behind one borrow name. Two borrow names may refer to one cell, and so
/// may a borrow name and a name that owns (section 7.5).
fn told_apart(a: &LoanRoot, b: &LoanRoot) -> bool {
    match (a, b) {
        (LoanRoot::Owned(_), LoanRoot::Owned(_)) => true,
        (LoanRoot::Behind(..), LoanRoot::Behind(..)) => a == b,
        _ => false,
    }
}

/// Whether the cells at the places `a` and `b`, of the cell types given,
/// are taken for one cell (section 7.5).
fn one_cell(a: &LoanPlace, a_ty: &Type, b: &LoanPlace, b_ty: &Type) -> bool {
    one_cell_type(a_ty, b_ty) && (a.overlaps(b) || !told_apart(&a.root, &b.root))
}

/// The borrow name through which a place with the root `root` is reached,
/// with the fields of its view that lead to the borrow: for the contents
/// of a cell, the name through which the cell is reached ([L1]).
fn reached_through(root: &LoanRoot) -> Option<(VarId, &[(StructId, usize)])> {
    match root {
        LoanRoot::Behind(var, prefix) => Some((*var, prefix)),
        LoanRoot::Contents(cell, _) => reached_through(&cell.root),
        LoanRoot::Owned(_) | LoanRoot::ParamOrigin(_) | LoanRoot::ParamHeld(_) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Holder {
    Var(VarId),
    Temp(usize),
}

/// A loan carried by a value. Even an exclusive loan can be inherited by a
/// shared field through a reborrow. The field that carries it, not the
/// original loan's mode, determines whether an item with origin `∈ y.*`
/// can hold it.
#[derive(Clone, Copy, Debug)]
struct CarriedLoan {
    id: usize,
    guard: Formula,
    exclusive_field_only: bool,
}

#[derive(Clone, Copy, Debug)]
struct Holding {
    holder: Holder,
    guard: Formula,
    exclusive_field_only: bool,
}

impl Holding {
    fn new(holder: Holder, guard: Formula) -> Self {
        Self {
            holder,
            guard,
            exclusive_field_only: false,
        }
    }
}

#[derive(Clone, Debug)]
struct Loan {
    place: LoanPlace,
    mode: BorrowMode,
    created_on: Formula,
    holders: Vec<Holding>,
}

type LeaveLoanRecord = (BodyId, usize, Formula, Vec<Vec<CarriedLoan>>);

struct EvalCtx<'c> {
    r_i: Formula,
    after_live: &'c BTreeMap<VarId, Formula>,
    later_in_stmt: &'c BTreeSet<VarId>,
    in_loop: bool,
    visible: &'c [Shown],
}

impl<'c> EvalCtx<'c> {
    fn with_later<'n>(&self, later: &'n BTreeSet<VarId>) -> EvalCtx<'n>
    where
        'c: 'n,
    {
        EvalCtx {
            r_i: self.r_i,
            after_live: self.after_live,
            later_in_stmt: later,
            in_loop: self.in_loop,
            visible: self.visible,
        }
    }
}

fn view_borrow_field_paths(
    program: &Program,
    ty: &Type,
) -> Vec<(Vec<(StructId, usize)>, BorrowMode)> {
    fn collect(
        program: &Program,
        ty: &Type,
        prefix: &mut Vec<(StructId, usize)>,
        out: &mut Vec<(Vec<(StructId, usize)>, BorrowMode)>,
    ) {
        match ty {
            Type::Ref(mode, _) => out.push((prefix.clone(), *mode)),
            Type::Struct(sid, _) if program.structs[*sid].is_view => {
                for (fidx, fdef) in program.structs[*sid].fields.iter().enumerate() {
                    prefix.push((*sid, fidx));
                    collect(program, &fdef.ty, prefix, out);
                    prefix.pop();
                }
            }
            _ => {}
        }
    }
    let mut prefix = Vec::new();
    let mut out = Vec::new();
    collect(program, ty, &mut prefix, &mut out);
    out
}

fn place_to_loan_place(program: &Program, body: &ControlBody, place: &Place) -> LoanPlace {
    let opening = place
        .steps
        .iter()
        .position(|step| matches!(step, PlaceStep::Open(_)));
    let Some(at) = opening else {
        return loan_place_of(program, body, place.root, &place.steps);
    };
    let PlaceStep::Open(contents) = &place.steps[at] else {
        unreachable!("the step that was found")
    };
    // The contents of a cell are a place of their own ([B6]). Nothing
    // follows the opening but the step into a box that the contents are
    // ([C1]), which names no part.
    LoanPlace {
        root: LoanRoot::Contents(
            Box::new(loan_place_of(program, body, place.root, &place.steps[..at])),
            Type::Cell(Box::new(contents.clone())),
        ),
        steps: Vec::new(),
    }
}

/// The place of the name `root` with `steps`, none of which is an opening.
fn loan_place_of(
    program: &Program,
    body: &ControlBody,
    root: VarId,
    steps: &[PlaceStep],
) -> LoanPlace {
    let root_ty = &body.vars[root].ty;
    let convert_steps = |steps: &[PlaceStep]| -> Vec<LoanStep> {
        steps
            .iter()
            .filter_map(|s| match s {
                PlaceStep::Open(_) => unreachable!("the place of an opening is taken apart at it"),
                PlaceStep::Field(sid, fidx, _) => Some(LoanStep::Field(*sid, *fidx)),
                PlaceStep::Index(_, _) => Some(LoanStep::Elem),
                // [L1]: a slice is a loan on an element, which covers every
                // element of the vector.
                PlaceStep::Range(..) => Some(LoanStep::Elem),
                // A box is its value: lending into it lends its place ([E-Box]).
                PlaceStep::Unbox(_) => None,
                // [L1]: a byte view is a loan on the text itself.
                PlaceStep::Bytes => None,
            })
            .collect()
    };
    let lent_view = lent_view(program, root_ty);
    if matches!(root_ty, Type::Ref(_, _)) && lent_view.is_none() {
        return LoanPlace {
            root: LoanRoot::Behind(root, Vec::new()),
            steps: convert_steps(steps),
        };
    }
    if program.is_view(root_ty) || lent_view.is_some() {
        let mut prefix = Vec::new();
        for (idx, step) in steps.iter().enumerate() {
            if let PlaceStep::Field(sid, fidx, fty) = step {
                prefix.push((*sid, *fidx));
                if matches!(fty, Type::Ref(_, _)) {
                    return LoanPlace {
                        root: LoanRoot::Behind(root, prefix),
                        steps: convert_steps(&steps[idx + 1..]),
                    };
                }
            } else {
                break;
            }
        }
    }
    // A place within the view behind an `&~V` that goes through none of
    // its borrows is a place behind the parameter itself.
    let at = if lent_view.is_some() {
        LoanRoot::Behind(root, Vec::new())
    } else {
        LoanRoot::Owned(root)
    };
    LoanPlace {
        root: at,
        steps: convert_steps(steps),
    }
}

/// The name at the root of an operand for an `&~V` parameter: `&~p`, or a
/// name of that type passed on.
fn operand_root(argument: &Expr) -> Option<VarId> {
    match argument {
        Expr::Borrow(_, place, _) => Some(place.root),
        Expr::Var(VarRef::Local(id), _) => Some(*id),
        Expr::Move(inner, _) => operand_root(inner),
        _ => None,
    }
}

/// Whether a loan with the root `root` is a loan on the view that `view`
/// holds or lends, rather than one that the view's borrows hold.
fn on_the_view(root: &LoanRoot, view: VarId) -> bool {
    match root {
        LoanRoot::Owned(v) | LoanRoot::ParamOrigin(v) => *v == view,
        LoanRoot::Behind(v, prefix) => *v == view && prefix.is_empty(),
        LoanRoot::ParamHeld(_) | LoanRoot::Contents(..) => false,
    }
}

/// The view behind a name of type `&~V` ([W6]), whose borrow fields are
/// places of their own: a borrow through one of them is a borrow behind
/// that field, as for a view that the name owns ([L1], [L5]).
fn lent_view<'t>(program: &Program, ty: &'t Type) -> Option<&'t Type> {
    match ty {
        Type::Ref(BorrowMode::Exclusive, inner) if program.is_view(inner) => Some(inner),
        _ => None,
    }
}

enum RawStep<'e> {
    Field(StructId, usize, Type),
    Index(&'e Expr),
}

struct DecomposedPlace<'e> {
    root: VarId,
    loan_place: LoanPlace,
    raw_field_steps: Vec<LoanStep>,
    view_prefix: Vec<(StructId, usize)>,
    index_exprs: Vec<&'e Expr>,
}

fn decompose_place_expr<'e>(
    program: &Program,
    body: &ControlBody,
    expr: &'e Expr,
) -> Option<DecomposedPlace<'e>> {
    let mut raw_rev: Vec<RawStep<'e>> = Vec::new();
    let mut cur = expr;
    let root = loop {
        match cur {
            Expr::Move(inner, _) | Expr::Unbox(inner, _) => cur = inner,
            Expr::Field(base, sid, fidx, _) => {
                let decl_ty = program.structs[*sid].fields[*fidx].ty.clone();
                raw_rev.push(RawStep::Field(*sid, *fidx, decl_ty));
                cur = base;
            }
            Expr::Index(base, idx, _) => {
                raw_rev.push(RawStep::Index(idx));
                cur = base;
            }
            Expr::Var(VarRef::Local(id), _) => break *id,
            _ => return None,
        }
    };
    raw_rev.reverse();
    let index_exprs: Vec<&'e Expr> = raw_rev
        .iter()
        .filter_map(|s| match s {
            RawStep::Index(e) => Some(*e),
            RawStep::Field(_, _, _) => None,
        })
        .collect();
    let raw_field_steps: Vec<LoanStep> = raw_rev
        .iter()
        .map(|s| match s {
            RawStep::Field(sid, fidx, _) => LoanStep::Field(*sid, *fidx),
            RawStep::Index(_) => LoanStep::Elem,
        })
        .collect();
    let root_ty = &body.vars[root].ty;
    let lent_view = lent_view(program, root_ty);
    if matches!(root_ty, Type::Ref(_, _)) && lent_view.is_none() {
        return Some(DecomposedPlace {
            root,
            loan_place: LoanPlace {
                root: LoanRoot::Behind(root, Vec::new()),
                steps: raw_field_steps.clone(),
            },
            raw_field_steps,
            view_prefix: Vec::new(),
            index_exprs,
        });
    }
    let mut prefix = Vec::new();
    if program.is_view(root_ty) || lent_view.is_some() {
        for (idx, step) in raw_rev.iter().enumerate() {
            if let RawStep::Field(sid, fidx, decl_ty) = step {
                prefix.push((*sid, *fidx));
                if matches!(decl_ty, Type::Ref(_, _)) {
                    return Some(DecomposedPlace {
                        root,
                        loan_place: LoanPlace {
                            root: LoanRoot::Behind(root, prefix.clone()),
                            steps: raw_field_steps[idx + 1..].to_vec(),
                        },
                        raw_field_steps,
                        view_prefix: prefix,
                        index_exprs,
                    });
                }
            } else {
                break;
            }
        }
    }
    let loan_root = if lent_view.is_some() {
        LoanRoot::Behind(root, Vec::new())
    } else {
        LoanRoot::Owned(root)
    };
    Some(DecomposedPlace {
        root,
        loan_place: LoanPlace {
            root: loan_root,
            steps: raw_field_steps.clone(),
        },
        raw_field_steps,
        view_prefix: prefix,
        index_exprs,
    })
}

fn collect_expr_mentions(expr: &Expr, out: &mut BTreeSet<VarId>) {
    match expr {
        Expr::Cell(inner, _) | Expr::Contents(inner, _) => collect_expr_mentions(inner, out),
        Expr::Apply(_, items, _) | Expr::Lambda(_, items, _) => {
            for item in items {
                collect_expr_mentions(item, out);
            }
        }
        Expr::Callee(..) => {}
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::UsizeMax => {}
        Expr::Count(id) => {
            out.insert(*id);
        }
        Expr::Var(VarRef::Local(id), _) => {
            out.insert(*id);
        }
        Expr::Var(_, _) => {}
        Expr::Borrow(_, place, _) => {
            out.insert(place.root);
            for idx in place.steps.iter().flat_map(PlaceStep::exprs) {
                collect_expr_mentions(idx, out);
            }
        }
        Expr::Move(inner, _)
        | Expr::Field(inner, _, _, _)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Trim(inner)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner) => collect_expr_mentions(inner, out),
        Expr::Index(l, r, _)
        | Expr::Arithmetic(_, l, r, _)
        | Expr::FloatArithmetic(_, l, r, _)
        | Expr::Total(_, _, l, r, _)
        | Expr::Compare(_, l, r)
        | Expr::And(l, r)
        | Expr::ScalarBoundary(l, r)
        | Expr::Or(l, r) => {
            collect_expr_mentions(l, out);
            collect_expr_mentions(r, out);
        }
        Expr::Cond(_, c, l, r, _) => {
            collect_expr_mentions(c, out);
            collect_expr_mentions(l, out);
            collect_expr_mentions(r, out);
        }
        Expr::Struct(_, items, _)
        | Expr::Variant(_, _, items, _)
        | Expr::Vector(items, _)
        | Expr::TextJoin(items)
        | Expr::Call(_, items, _) => {
            for item in items {
                collect_expr_mentions(item, out);
            }
        }
    }
}

fn stmt_direct_mentions(
    program: &Program,
    body: &ControlBody,
    stmt: &crate::typed::Statement,
) -> BTreeSet<VarId> {
    let mut out = BTreeSet::new();
    match &stmt.command {
        Command::First { operands, .. } => {
            for operand in operands {
                if let Operation::AwaitNext(set, _) = operand.op_kind {
                    out.insert(set);
                }
                for a in &operand.arguments {
                    collect_expr_mentions(a, &mut out);
                }
            }
        }
        Command::Bind { value, .. } | Command::Unpack { value, .. } => {
            collect_expr_mentions(value, &mut out);
        }
        Command::Assign { var, value } => {
            if matches!(body.vars[*var].ty, Type::Ref(_, _)) {
                out.insert(*var);
            }
            collect_expr_mentions(value, &mut out);
        }
        Command::AssignPlace { target, value } => {
            if program.contains_borrow_or_view(&body.vars[target.root].ty) {
                out.insert(target.root);
            }
            for step in &target.steps {
                if let PlaceStep::Index(idx, _) = step {
                    collect_expr_mentions(idx, &mut out);
                }
            }
            collect_expr_mentions(value, &mut out);
        }
        Command::Oblige(f) => collect_expr_mentions(f, &mut out),
        Command::Test { condition, .. } => collect_expr_mentions(condition, &mut out),
        Command::Decide {
            op_kind: Operation::AwaitNext(set, _),
            ..
        } => {
            out.insert(*set);
        }
        Command::Capture { arguments, .. }
        | Command::Decide { arguments, .. }
        | Command::Supervise { arguments, .. }
        | Command::Again { arguments, .. } => {
            for a in arguments {
                collect_expr_mentions(a, &mut out);
            }
        }
        Command::Loop {
            body: loop_body,
            initial,
            ..
        } => {
            for a in initial {
                collect_expr_mentions(a, &mut out);
            }
            if let Some(head) = &body.bodies[*loop_body].head
                && let Some(inv) = &head.invariant
            {
                collect_expr_mentions(inv, &mut out);
            }
        }
        Command::Boundary { captures, .. } => {
            out.extend(captures.iter().copied());
        }
        Command::Leave { payload, .. } | Command::Exit { payload, .. } => {
            for p in payload {
                collect_expr_mentions(p, &mut out);
            }
        }
        Command::Fault { message, .. } => collect_expr_mentions(message, &mut out),
        Command::Spawn { arguments, set, .. } => {
            out.insert(*set);
            for a in arguments {
                collect_expr_mentions(a, &mut out);
            }
        }
        Command::Cancel { set } => {
            out.insert(*set);
        }
        Command::Terminate(_)
        | Command::Escalate
        | Command::Recover { .. }
        | Command::Impossible => {}
    }
    out
}

fn or_guard_map(map: &mut BTreeMap<VarId, Formula>, var: VarId, guard: Formula, bdd: &mut Bdd) {
    if guard == bdd::FALSE {
        return;
    }
    match map.get_mut(&var) {
        Some(existing) => *existing = bdd.or(*existing, guard),
        None => {
            map.insert(var, guard);
        }
    }
}

struct LoanChecker<'a, 'b> {
    bc: &'a mut BodyChecker<'b>,
    loans: Vec<Loan>,
    next_temp: usize,
    mentions_in_body: BTreeMap<BodyId, BTreeMap<VarId, Formula>>,
    feasible_mentions: BTreeMap<BodyId, BTreeSet<VarId>>,
    live_after_stmt: BTreeMap<(BodyId, usize), BTreeMap<VarId, Formula>>,
    boundary_after_live: BTreeMap<BodyId, BTreeMap<VarId, Formula>>,
}

impl<'a, 'b> LoanChecker<'a, 'b> {
    fn new(bc: &'a mut BodyChecker<'b>) -> Self {
        let mut loans = Vec::new();
        for (pidx, pty) in bc.param_types.iter().enumerate() {
            if bc.program.contains_borrow_or_view(pty) {
                let mode = if bc.program.has_exclusive_borrow(pty) {
                    BorrowMode::Exclusive
                } else {
                    BorrowMode::Shared
                };
                loans.push(Loan {
                    place: LoanPlace {
                        root: LoanRoot::ParamOrigin(pidx),
                        steps: Vec::new(),
                    },
                    mode,
                    created_on: bdd::TRUE,
                    holders: vec![Holding::new(Holder::Var(pidx), bdd::TRUE)],
                });
            }
            // The loans of the shared borrows of the view behind an `&~V`
            // parameter are live throughout too, apart from the loan on the
            // view itself ([L2], [L4]).
            if lent_view(bc.program, pty).is_some() {
                loans.push(Loan {
                    place: LoanPlace {
                        root: LoanRoot::ParamHeld(pidx),
                        steps: Vec::new(),
                    },
                    mode: BorrowMode::Shared,
                    created_on: bdd::TRUE,
                    holders: vec![Holding::new(Holder::Var(pidx), bdd::TRUE)],
                });
            }
        }
        LoanChecker {
            bc,
            loans,
            next_temp: 0,
            mentions_in_body: BTreeMap::new(),
            feasible_mentions: BTreeMap::new(),
            live_after_stmt: BTreeMap::new(),
            boundary_after_live: BTreeMap::new(),
        }
    }

    fn fresh_temp(&mut self) -> Holder {
        let id = self.next_temp;
        self.next_temp += 1;
        Holder::Temp(id)
    }

    fn describe_place(&self, place: &LoanPlace) -> String {
        let mut s = match &place.root {
            LoanRoot::Owned(v) => self.bc.body.vars[*v].name.clone(),
            LoanRoot::Behind(v, prefix) => {
                let mut base = format!("*{}", self.bc.body.vars[*v].name);
                for &(sid, fidx) in prefix {
                    base.push('.');
                    base.push_str(&self.bc.program.structs[sid].fields[fidx].name);
                }
                base
            }
            LoanRoot::ParamOrigin(pidx) => {
                format!("origin({})", self.bc.body.vars[*pidx].name)
            }
            LoanRoot::ParamHeld(pidx) => {
                format!("origin({}.*)", self.bc.body.vars[*pidx].name)
            }
            LoanRoot::Contents(cell, _) => format!("open({})", self.describe_place(cell)),
        };
        for step in &place.steps {
            match step {
                LoanStep::Field(sid, fidx) => {
                    s.push('.');
                    s.push_str(&self.bc.program.structs[*sid].fields[*fidx].name);
                }
                LoanStep::Elem => s.push_str("[…]"),
            }
        }
        s
    }

    fn collect_body_mentions(&mut self, body_id: BodyId) -> BTreeMap<VarId, Formula> {
        let mut map = BTreeMap::new();
        let stmts = self.bc.body.bodies[body_id].statements.clone();
        for (stmt_idx, stmt) in stmts.iter().enumerate() {
            let r_i = self
                .bc
                .stmt_r
                .get(&(body_id, stmt_idx))
                .copied()
                .unwrap_or(bdd::FALSE);
            for v in stmt_direct_mentions(self.bc.program, self.bc.body, stmt) {
                or_guard_map(&mut map, v, r_i, &mut self.bc.solver.bdd);
            }
            match &stmt.command {
                Command::Loop { body: inner, .. } => {
                    let inner_m = self.collect_body_mentions(*inner);
                    for (v, g) in inner_m {
                        or_guard_map(&mut map, v, g, &mut self.bc.solver.bdd);
                    }
                }
                Command::Boundary {
                    body: b1,
                    contingency: b2,
                    ..
                } => {
                    let m1 = self.collect_body_mentions(*b1);
                    for (v, g) in m1 {
                        or_guard_map(&mut map, v, g, &mut self.bc.solver.bdd);
                    }
                    let m2 = self.collect_body_mentions(*b2);
                    for (v, g) in m2 {
                        or_guard_map(&mut map, v, g, &mut self.bc.solver.bdd);
                    }
                }
                _ => {}
            }
        }
        // A loop restart and the entry to a contingency need the feasible
        // mentions of that nested body. Neither can target the root. Its
        // statements still take part in the ordinary backward liveness walk.
        if body_id == 0 {
            return map;
        }
        let mut feasible = BTreeSet::new();
        for (&v, &g) in &map {
            if self
                .bc
                .program
                .contains_borrow_or_view(&self.bc.body.vars[v].ty)
                && self.bc.is_feasible(g)
            {
                feasible.insert(v);
            }
        }
        self.mentions_in_body.insert(body_id, map.clone());
        self.feasible_mentions.insert(body_id, feasible);
        map
    }

    fn collect_repeat_and_leave_guards(
        &mut self,
        cur_body: BodyId,
        targets: &[BodyId],
        in_inner_loop: bool,
    ) -> (Formula, Formula) {
        let (by_target, lv) = self.repeat_guards_by_target(cur_body, targets, in_inner_loop);
        let mut rep = bdd::FALSE;
        for g in by_target.into_values() {
            rep = self.bc.solver.bdd.or(rep, g);
        }
        (rep, lv)
    }

    /// The histories on which `cur_body`, or a body within it, restarts each
    /// loop of `targets` (by `↑` or `recover ↑`), and those on which it
    /// leaves the loop it is the body of.
    fn repeat_guards_by_target(
        &mut self,
        cur_body: BodyId,
        targets: &[BodyId],
        in_inner_loop: bool,
    ) -> (BTreeMap<BodyId, Formula>, Formula) {
        let mut rep: BTreeMap<BodyId, Formula> = BTreeMap::new();
        let mut lv = bdd::FALSE;
        let stmts = self.bc.body.bodies[cur_body].statements.clone();
        for (stmt_idx, stmt) in stmts.iter().enumerate() {
            let r_i = self
                .bc
                .stmt_r
                .get(&(cur_body, stmt_idx))
                .copied()
                .unwrap_or(bdd::FALSE);
            let mut nested = Vec::new();
            match &stmt.command {
                Command::Again { body: target, .. } | Command::Recover { body: target }
                    if targets.contains(target) =>
                {
                    nested.push(BTreeMap::from([(*target, r_i)]));
                }
                Command::Leave { .. } if !in_inner_loop => {
                    lv = self.bc.solver.bdd.or(lv, r_i);
                }
                Command::Loop { body: inner, .. } => {
                    nested.push(self.repeat_guards_by_target(*inner, targets, true).0);
                }
                Command::Boundary {
                    body: b1,
                    contingency: b2,
                    ..
                } => {
                    let (r1, l1) = self.repeat_guards_by_target(*b1, targets, in_inner_loop);
                    lv = self.bc.solver.bdd.or(lv, l1);
                    nested.push(r1);
                    nested.push(self.repeat_guards_by_target(*b2, targets, in_inner_loop).0);
                }
                _ => {}
            }
            for map in nested {
                for (target, g) in map {
                    let old = rep.get(&target).copied().unwrap_or(bdd::FALSE);
                    let new = self.bc.solver.bdd.or(old, g);
                    rep.insert(target, new);
                }
            }
        }
        (rep, lv)
    }

    /// Whether `var` keeps its value across a restart of the loop whose body
    /// is `target`: a name bound within the body, in any body within it, is
    /// bound anew by the next iteration ([L2a], RC30, RC37); a parameter of
    /// the loop receives the arguments of the `↑` and is kept as one that
    /// holds what they lend.
    fn outlives_restart(&self, var: VarId, target: BodyId) -> bool {
        !self.bc.var_in_body_tree(var, target)
            || self.bc.body.bodies[target]
                .head
                .as_ref()
                .is_some_and(|head| head.parameters.contains(&var))
    }

    /// The disjunction of the restarts in `by_target` that `var` outlives.
    fn restarts_outlived(&mut self, var: VarId, by_target: &BTreeMap<BodyId, Formula>) -> Formula {
        let mut g = bdd::FALSE;
        for (&target, &t) in by_target {
            if self.outlives_restart(var, target) {
                g = self.bc.solver.bdd.or(g, t);
            }
        }
        g
    }

    fn collect_recover_guard(&mut self, cur_body: BodyId) -> (Formula, BTreeSet<BodyId>) {
        let mut rec_g = bdd::FALSE;
        let mut targets = BTreeSet::new();
        for (stmt_idx, stmt) in self.bc.body.bodies[cur_body].statements.iter().enumerate() {
            let r_i = self
                .bc
                .stmt_r
                .get(&(cur_body, stmt_idx))
                .copied()
                .unwrap_or(bdd::FALSE);
            match &stmt.command {
                Command::Recover { body: target } => {
                    rec_g = self.bc.solver.bdd.or(rec_g, r_i);
                    targets.insert(*target);
                }
                Command::Loop { body: inner, .. } => {
                    let (ig, it) = self.collect_recover_guard(*inner);
                    rec_g = self.bc.solver.bdd.or(rec_g, ig);
                    targets.extend(it);
                }
                Command::Boundary {
                    body: b1,
                    contingency: b2,
                    ..
                } => {
                    let (g1, t1) = self.collect_recover_guard(*b1);
                    let (g2, t2) = self.collect_recover_guard(*b2);
                    rec_g = self.bc.solver.bdd.or(rec_g, g1);
                    rec_g = self.bc.solver.bdd.or(rec_g, g2);
                    targets.extend(t1);
                    targets.extend(t2);
                }
                _ => {}
            }
        }
        (rec_g, targets)
    }

    /// Records the names live after each statement of `body_id` and returns
    /// those live before its first statement. `fault_live` holds what is
    /// live where a fault in the body arrives: at the start of the
    /// contingency of the innermost boundary whose work holds the body, or
    /// nothing at the level of the unit. A fault may arrive from any
    /// statement, before any leave or `↑` of a loop around it, so a loop
    /// body keeps those names live whatever its histories (RC36).
    /// Records the names live after each statement of `body_id` and returns
    /// those live before its first statement. `fault_live` holds what is
    /// live where a fault in the body arrives: at the start of the
    /// contingency of the innermost boundary whose work holds the body, or
    /// nothing at the level of the unit. A fault may arrive from any
    /// statement, before any leave or `↑` of a loop around it, so a loop
    /// body keeps those names live whatever its histories (RC36).
    fn compute_body_liveness(
        &mut self,
        body_id: BodyId,
        after_body_live: &BTreeMap<VarId, Formula>,
        fault_live: &BTreeMap<VarId, Formula>,
        ancestors: &[BodyId],
        loop_ancestors: &[BodyId],
    ) -> BTreeMap<VarId, Formula> {
        let mut running = if let Some(head) = &self.bc.body.bodies[body_id].head.clone() {
            let mut loop_targets = loop_ancestors.to_vec();
            loop_targets.push(body_id);
            // A restart of this loop, or of one around it, keeps alive only
            // the names that outlive that restart: `↑ ℓ` or `recover ↑ ℓ`
            // ends the scopes of the body of `ℓ`, and the next iteration
            // binds their names anew (RC37).
            let (repeat_by_target, leave_g) =
                self.repeat_guards_by_target(body_id, &loop_targets, false);
            let mut seeded = BTreeMap::new();
            for (&v, &g) in after_body_live {
                let mut inner_g = self.bc.solver.bdd.and(g, leave_g);
                if g != bdd::FALSE && self.bc.is_feasible(g) {
                    let repeat_g = self.restarts_outlived(v, &repeat_by_target);
                    inner_g = self.bc.solver.bdd.or(inner_g, repeat_g);
                }
                if inner_g != bdd::FALSE {
                    seeded.insert(v, inner_g);
                }
            }
            let feasible = self
                .feasible_mentions
                .get(&body_id)
                .cloned()
                .unwrap_or_default();
            for v in feasible {
                let var_body = self.bc.body.vars[v].body;
                if head.parameters.contains(&v) || ancestors.contains(&var_body) {
                    let repeat_g = self.restarts_outlived(v, &repeat_by_target);
                    or_guard_map(&mut seeded, v, repeat_g, &mut self.bc.solver.bdd);
                }
            }
            for (&v, &g) in fault_live {
                or_guard_map(&mut seeded, v, g, &mut self.bc.solver.bdd);
            }
            seeded
        } else {
            after_body_live.clone()
        };

        let stmts = self.bc.body.bodies[body_id].statements.clone();
        for (stmt_idx, stmt) in stmts.iter().enumerate().rev() {
            // Once a control exit is selected, this activation cannot restart
            // or reach the code after its loop. The operand pass accounts for
            // the exit payload itself and for loans held by live task sets.
            if !matches!(stmt.command, Command::Exit { .. }) {
                self.live_after_stmt
                    .insert((body_id, stmt_idx), running.clone());
            }
            let r_i = self
                .bc
                .stmt_r
                .get(&(body_id, stmt_idx))
                .copied()
                .unwrap_or(bdd::FALSE);
            match &stmt.command {
                Command::Loop {
                    body: inner,
                    initial,
                    ..
                } => {
                    let mut next_anc = ancestors.to_vec();
                    next_anc.push(body_id);
                    let mut next_loop_anc = loop_ancestors.to_vec();
                    if self.bc.body.bodies[body_id].head.is_some() {
                        next_loop_anc.push(body_id);
                    }
                    // A use after the loop can follow one of its restarts only
                    // on a history that entered this invocation. Decisions in
                    // the body may change between iterations; its entry cannot.
                    let mut after_loop = BTreeMap::new();
                    for (&var, &guard) in &running {
                        let after_entry = self.bc.solver.bdd.and(r_i, guard);
                        if after_entry != bdd::FALSE {
                            after_loop.insert(var, after_entry);
                        }
                    }
                    self.compute_body_liveness(
                        *inner,
                        &after_loop,
                        fault_live,
                        &next_anc,
                        &next_loop_anc,
                    );
                    let inner_m = self
                        .mentions_in_body
                        .get(inner)
                        .cloned()
                        .unwrap_or_default();
                    for (v, g) in inner_m {
                        if self.bc.body.vars[v].body != *inner {
                            or_guard_map(&mut running, v, g, &mut self.bc.solver.bdd);
                        }
                    }
                    let mut head_vars = BTreeSet::new();
                    for a in initial {
                        collect_expr_mentions(a, &mut head_vars);
                    }
                    if let Some(head) = &self.bc.body.bodies[*inner].head
                        && let Some(inv) = &head.invariant
                    {
                        collect_expr_mentions(inv, &mut head_vars);
                    }
                    for v in head_vars {
                        or_guard_map(&mut running, v, r_i, &mut self.bc.solver.bdd);
                    }
                }
                Command::Boundary {
                    body: b1,
                    captures,
                    contingency: b2,
                    ..
                } => {
                    let b1_exit = self
                        .bc
                        .boundary_fallthrough_live
                        .get(b1)
                        .copied()
                        .unwrap_or(bdd::FALSE);
                    let (b1_rep, b1_lv) =
                        self.collect_repeat_and_leave_guards(*b1, loop_ancestors, false);
                    let b1_rl = self.bc.solver.bdd.or(b1_rep, b1_lv);
                    let b1_cont = self.bc.solver.bdd.or(b1_exit, b1_rl);
                    let mut b1_after = BTreeMap::new();
                    for (&v, &g) in &running {
                        let fg = self.bc.solver.bdd.and(g, b1_cont);
                        or_guard_map(&mut b1_after, v, fg, &mut self.bc.solver.bdd);
                    }
                    let b2_feasible = self.feasible_mentions.get(b2).cloned().unwrap_or_default();
                    for v in b2_feasible {
                        if !self.bc.var_in_body_tree(v, *b2) {
                            or_guard_map(&mut b1_after, v, r_i, &mut self.bc.solver.bdd);
                        }
                    }
                    self.boundary_after_live.insert(*b1, b1_after.clone());

                    let mut next_anc = ancestors.to_vec();
                    next_anc.push(body_id);
                    let mut next_loop_anc = loop_ancestors.to_vec();
                    if self.bc.body.bodies[body_id].head.is_some() {
                        next_loop_anc.push(body_id);
                    }

                    // A fault in the contingency, or its `escalate`, goes
                    // on to where a fault of the body around arrives.
                    let mut b2_after = fault_live.clone();
                    let (rec_g, rec_targets) = self.collect_recover_guard(*b2);
                    if rec_g != bdd::FALSE {
                        for &target in &rec_targets {
                            let feas = self
                                .feasible_mentions
                                .get(&target)
                                .cloned()
                                .unwrap_or_default();
                            // A name that the restarted loop body binds,
                            // in any body within it, is bound anew by the
                            // next iteration: what holds a borrow there
                            // does not outlive this one ([L2a], RC30).
                            for v in feas {
                                if !self.bc.var_in_body_tree(v, target)
                                    && !self.bc.var_in_body_tree(v, *b2)
                                {
                                    or_guard_map(&mut b2_after, v, rec_g, &mut self.bc.solver.bdd);
                                }
                            }
                            for (&v, &g) in &running {
                                let fg = self.bc.solver.bdd.and(g, rec_g);
                                or_guard_map(&mut b2_after, v, fg, &mut self.bc.solver.bdd);
                            }
                        }
                    }
                    let b2_entry = self.compute_body_liveness(
                        *b2,
                        &b2_after,
                        fault_live,
                        &next_anc,
                        &next_loop_anc,
                    );

                    // A fault of the work arrives at the start of the
                    // contingency, so what is live there is live after
                    // every statement of the work (RC36): a `recover ↑ ℓ`
                    // there keeps alive what the next iteration of `ℓ`, or
                    // the code after `ℓ`, uses.
                    let mut work_fault_live = BTreeMap::new();
                    for (&v, &g) in &b2_entry {
                        if !self.bc.var_in_body_tree(v, *b2) {
                            or_guard_map(&mut work_fault_live, v, g, &mut self.bc.solver.bdd);
                        }
                    }
                    let mut work_after = b1_after;
                    for (&v, &g) in &work_fault_live {
                        or_guard_map(&mut work_after, v, g, &mut self.bc.solver.bdd);
                    }
                    self.compute_body_liveness(
                        *b1,
                        &work_after,
                        &work_fault_live,
                        &next_anc,
                        &next_loop_anc,
                    );

                    for sub in [*b1, *b2] {
                        let subm = self.mentions_in_body.get(&sub).cloned().unwrap_or_default();
                        for (v, g) in subm {
                            if self.bc.body.vars[v].body != sub {
                                or_guard_map(&mut running, v, g, &mut self.bc.solver.bdd);
                            }
                        }
                    }
                    for &c in captures {
                        or_guard_map(&mut running, c, r_i, &mut self.bc.solver.bdd);
                    }
                }
                _ => {
                    for v in stmt_direct_mentions(self.bc.program, self.bc.body, stmt) {
                        or_guard_map(&mut running, v, r_i, &mut self.bc.solver.bdd);
                    }
                }
            }
        }
        running
    }

    fn loans_for_holder(&mut self, holder: Holder, r_i: Formula) -> Vec<CarriedLoan> {
        let mut out = Vec::new();
        for lid in 0..self.loans.len() {
            let holders = self.loans[lid].holders.clone();
            for carried in holders {
                if carried.holder == holder {
                    let g = self.bc.solver.bdd.and(r_i, carried.guard);
                    if g != bdd::FALSE {
                        out.push(CarriedLoan {
                            id: lid,
                            guard: g,
                            exclusive_field_only: carried.exclusive_field_only,
                        });
                    }
                }
            }
        }
        out
    }

    fn attach_holder_loans(&mut self, holder: Holder, src: &[CarriedLoan], guard: Formula) {
        if guard == bdd::FALSE {
            return;
        }
        for carried in src {
            let g = self.bc.solver.bdd.and(guard, carried.guard);
            if g == bdd::FALSE {
                continue;
            }
            let holders = &mut self.loans[carried.id].holders;
            if let Some(existing) = holders.iter_mut().find(|h| {
                h.holder == holder && h.exclusive_field_only == carried.exclusive_field_only
            }) {
                existing.guard = self.bc.solver.bdd.or(existing.guard, g);
            } else {
                holders.push(Holding {
                    holder,
                    guard: g,
                    exclusive_field_only: carried.exclusive_field_only,
                });
            }
        }
    }

    /// A callee can put any loan allowed by an ordinary origin in any
    /// borrow field of its result. Only the result's constructor knows
    /// which field, and it may be behind a host or an abstract control.
    fn attach_origin_loans(&mut self, var: VarId, src: &[CarriedLoan], guard: Formula) {
        if self.bc.program.is_view(&self.bc.body.vars[var].ty)
            && src.iter().any(|loan| loan.exclusive_field_only)
        {
            let mut possible = src.to_vec();
            for loan in &mut possible {
                loan.exclusive_field_only = false;
            }
            self.attach_holder_loans(Holder::Var(var), &possible, guard);
        } else {
            self.attach_holder_loans(Holder::Var(var), src, guard);
        }
    }

    fn check_access(
        &mut self,
        access_place: &LoanPlace,
        is_write: bool,
        through: Option<Holder>,
        ctx: &EvalCtx<'_>,
        active_temps: &[Holder],
        line: u32,
    ) -> Result<(), Error> {
        let loan_count = self.loans.len();
        for lid in 0..loan_count {
            let (l_place, l_mode) = {
                let l = &self.loans[lid];
                (l.place.clone(), l.mode)
            };
            if !l_place.overlaps(access_place) {
                continue;
            }
            if !is_write && l_mode == BorrowMode::Shared {
                continue;
            }
            let conflict = self.conflict(lid, through, ctx, active_temps);
            if conflict != bdd::FALSE {
                let desc = self.describe_place(&l_place);
                let action = if is_write { "write" } else { "read" };
                let access_desc = self.describe_place(access_place);
                let msg = format!(
                    "cannot {action} `{access_desc}` while `{desc}` is lent and its borrow is still used"
                );
                require_entailment(
                    &mut self.bc.solver,
                    conflict,
                    &self.bc.owner_name,
                    line,
                    "L3",
                    msg,
                    ctx.visible,
                    ctx.in_loop,
                    self.bc.certificates,
                )?;
            }
        }
        if is_write {
            self.check_cells_written(access_place, through, ctx, active_temps, line)?;
        }
        Ok(())
    }

    /// The histories on which an access of this statement that does not
    /// go through the loan `lid` is made while the loan is live ([L2],
    /// [L3]).
    fn conflict(
        &mut self,
        lid: usize,
        through: Option<Holder>,
        ctx: &EvalCtx<'_>,
        active_temps: &[Holder],
    ) -> Formula {
        let (l_created, l_holders) = {
            let l = &self.loans[lid];
            (l.created_on, l.holders.clone())
        };
        let mut through_guard = bdd::FALSE;
        let mut holder_live = bdd::FALSE;
        for Holding {
            holder: h,
            guard: hg,
            ..
        } in &l_holders
        {
            if Some(*h) == through {
                through_guard = self.bc.solver.bdd.or(through_guard, *hg);
            }
            let used = match h {
                Holder::Temp(_) => {
                    if active_temps.contains(h) {
                        ctx.r_i
                    } else {
                        bdd::FALSE
                    }
                }
                Holder::Var(vid) => {
                    let after = ctx.after_live.get(vid).copied().unwrap_or(bdd::FALSE);
                    if ctx.later_in_stmt.contains(vid) {
                        self.bc.solver.bdd.or(after, ctx.r_i)
                    } else {
                        after
                    }
                }
            };
            let h_live = self.bc.solver.bdd.and(*hg, used);
            holder_live = self.bc.solver.bdd.or(holder_live, h_live);
        }
        let not_through = self.bc.solver.bdd.not(through_guard);
        let r_not_through = self.bc.solver.bdd.and(ctx.r_i, not_through);
        let created_and_live = self.bc.solver.bdd.and(l_created, holder_live);
        self.bc.solver.bdd.and(r_not_through, created_and_live)
    }

    /// Whether a loan on the contents of a cell is held in this body.
    fn lends_contents(&self) -> bool {
        self.loans
            .iter()
            .any(|loan| matches!(loan.place.root, LoanRoot::Contents(..)))
    }

    /// The type of the place `place`, where its root and its steps tell it.
    fn place_type(&self, place: &LoanPlace) -> Option<Type> {
        let program = self.bc.program;
        let mut ty = match &place.root {
            LoanRoot::Owned(var) => self.bc.body.vars[*var].ty.clone(),
            LoanRoot::Behind(var, prefix) => match prefix.last() {
                // Behind a borrow of a view: what that field refers to.
                Some(&(sid, fidx)) => program.structs[sid].fields[fidx].ty.deref_type().clone(),
                None => self.bc.body.vars[*var].ty.deref_type().clone(),
            },
            LoanRoot::Contents(_, Type::Cell(contents)) => (**contents).clone(),
            LoanRoot::Contents(..) | LoanRoot::ParamOrigin(_) | LoanRoot::ParamHeld(_) => {
                return None;
            }
        };
        for step in &place.steps {
            ty = match step {
                LoanStep::Field(sid, fidx) => program.structs[*sid].fields[*fidx].ty.clone(),
                LoanStep::Elem => match ty.unboxed() {
                    Type::Vector(element) => (**element).clone(),
                    Type::Map(_, value) => (**value).clone(),
                    _ => return None,
                },
            };
        }
        Some(ty)
    }

    /// [L3] (c): a write to a place is a write to the contents of every
    /// cell in it. The contents of a cell elsewhere are written with them
    /// where that cell is taken for one of those (section 7.5): where it
    /// has the type of one, and the roots of the two places do not tell
    /// them apart.
    fn check_cells_written(
        &mut self,
        written: &LoanPlace,
        through: Option<Holder>,
        ctx: &EvalCtx<'_>,
        active_temps: &[Holder],
        line: u32,
    ) -> Result<(), Error> {
        if !self.lends_contents() {
            return Ok(());
        }
        // The cell types within the place; `None` where its type is not
        // told, and it is taken to hold a cell of every type.
        let within = self
            .place_type(written)
            .map(|ty| self.bc.program.cells_within(&ty));
        for lid in 0..self.loans.len() {
            let (cell, cell_ty) = match &self.loans[lid].place.root {
                LoanRoot::Contents(cell, cell_ty) => ((**cell).clone(), cell_ty.clone()),
                _ => continue,
            };
            let written_with = cell.overlaps(written)
                || (!told_apart(&cell.root, &written.root)
                    && within
                        .as_ref()
                        .is_none_or(|types| types.iter().any(|ty| one_cell_type(ty, &cell_ty))));
            if !written_with {
                continue;
            }
            let conflict = self.conflict(lid, through, ctx, active_temps);
            if conflict != bdd::FALSE {
                let desc = self.describe_place(&self.loans[lid].place.clone());
                let access_desc = self.describe_place(written);
                let msg = format!(
                    "cannot write `{access_desc}` while `{desc}` is lent and its borrow is still used: a write to a place writes the contents of every cell in it"
                );
                require_entailment(
                    &mut self.bc.solver,
                    conflict,
                    &self.bc.owner_name,
                    line,
                    "L3",
                    msg,
                    ctx.visible,
                    ctx.in_loop,
                    self.bc.certificates,
                )?;
            }
        }
        Ok(())
    }

    /// [L3] (a) and (b): the writes that the command of a statement makes
    /// to the contents of cells when its operands are evaluated, so that a
    /// borrow among their values, which `active_temps` hold, is used after
    /// them ([L2]). (a) A command that waits, an `await` or the
    /// supervision of an `async boundary`, writes the contents of every
    /// cell: another task may open any of them while this one waits.
    /// `waits` says how the command waits, in the words of the message.
    /// (b) An operand that gives a way to a cell and does not lend it
    /// exclusively writes the contents of every cell of that type: the
    /// operation may open every cell it is given a way to.
    fn check_command_cells(
        &mut self,
        waits: Option<&str>,
        arguments: &[Expr],
        ctx: &EvalCtx<'_>,
        active_temps: &[Holder],
        line: u32,
    ) -> Result<(), Error> {
        if !self.lends_contents() {
            return Ok(());
        }
        let mut given = Vec::new();
        for argument in arguments {
            for ty in self.bc.program.cells_shared_by(&argument.ty()) {
                if !given.contains(&ty) {
                    given.push(ty);
                }
            }
        }
        for lid in 0..self.loans.len() {
            let cell_ty = match &self.loans[lid].place.root {
                LoanRoot::Contents(_, cell_ty) => cell_ty.clone(),
                _ => continue,
            };
            let way = given.iter().find(|ty| one_cell_type(ty, &cell_ty));
            if waits.is_none() && way.is_none() {
                continue;
            }
            let conflict = self.conflict(lid, None, ctx, active_temps);
            if conflict != bdd::FALSE {
                let desc = self.describe_place(&self.loans[lid].place.clone());
                let msg = if let Some(waits) = waits {
                    format!(
                        "cannot {waits} while `{desc}` is lent and its borrow is still used: an `await` writes the contents of every cell"
                    )
                } else {
                    let ty = way.expect("a way to a cell of the type");
                    format!(
                        "cannot give a way to a cell of the type `{ty}` while `{desc}` is lent and its borrow is still used: the operation may open the cell"
                    )
                };
                require_entailment(
                    &mut self.bc.solver,
                    conflict,
                    &self.bc.owner_name,
                    line,
                    "L3",
                    msg,
                    ctx.visible,
                    ctx.in_loop,
                    self.bc.certificates,
                )?;
            }
        }
        Ok(())
    }

    /// Whether `place` is a view that a name owns, reached by fields of
    /// views only: a borrow of it lends the view.
    fn lends_a_view(&self, place: &LoanPlace, ty: &Type) -> bool {
        matches!(place.root, LoanRoot::Owned(_))
            && self.bc.program.is_view(ty)
            && place
                .steps
                .iter()
                .all(|step| matches!(step, LoanStep::Field(_, _)))
    }

    /// Whether `prefix` goes through the fields of the view behind the
    /// parameter `var`, of type `&~V`, to one of its shared borrows: what is
    /// behind it, the caller lent before the call ([T4], `∈ y.*`).
    fn behind_a_shared_field(&self, var: VarId, prefix: &[(StructId, usize)]) -> bool {
        lent_view(self.bc.program, &self.bc.body.vars[var].ty).is_some()
            && prefix.last().is_some_and(|&(sid, fidx)| {
                matches!(
                    self.bc.program.structs[sid].fields[fidx].ty,
                    Type::Ref(BorrowMode::Shared, _)
                )
            })
    }

    /// The loans that a borrow made through `var` holds besides its own
    /// ([L1]): every loan that `var` holds, or, behind a shared borrow of
    /// the view behind an `&~V`, only the loans of those borrows.
    fn inherited_behind(
        &mut self,
        var: VarId,
        prefix: &[(StructId, usize)],
        r_i: Formula,
    ) -> Vec<CarriedLoan> {
        let mut loans = self.loans_for_holder(Holder::Var(var), r_i);
        if self.behind_a_shared_field(var, prefix) {
            loans.retain(|item| matches!(self.loans[item.id].place.root, LoanRoot::ParamHeld(_)));
        }
        loans
    }

    /// The loans of the operand `argument` that a payload `∈ y.*` holds:
    /// those carried by a shared field, apart from the loan on the view itself ([L1]).
    fn held_through(&self, argument: &Expr, loans: &[CarriedLoan]) -> Vec<CarriedLoan> {
        let Some(view) = operand_root(argument) else {
            return loans.to_vec();
        };
        loans
            .iter()
            .copied()
            .filter(|item| {
                !item.exclusive_field_only && !on_the_view(&self.loans[item.id].place.root, view)
            })
            .collect()
    }

    fn eval_loan_expr(
        &mut self,
        expr: &Expr,
        consumed: bool,
        ctx: &EvalCtx<'_>,
        active_temps: &mut Vec<Holder>,
        line: u32,
    ) -> Result<Vec<CarriedLoan>, Error> {
        match expr {
            // `cell(e)` and `contents(e)` consume their operand ([E-Cell]):
            // of a name that is not `copy` a move, which is a write to it
            // ([L3]). Neither value holds a borrow ([W6]).
            Expr::Cell(inner, _) | Expr::Contents(inner, _) => {
                self.eval_loan_expr(inner, true, ctx, active_temps, line)?;
                Ok(Vec::new())
            }
            // [L1]: a lambda lends each name it captures shared, as `&z`
            // does, and gives the loans to what it is an operand of, as the
            // view of its captures does (section 4.3); a captured name of
            // shared borrow type gives the loans it holds.
            Expr::Lambda(_, captures, _) => {
                let per_capture = self.eval_loan_operands(captures, ctx, active_temps, line)?;
                Ok(per_capture.into_iter().flatten().collect())
            }
            // The arguments of a call of a function parameter are accesses,
            // as those of a function are (RC28), and its value holds no
            // borrow ([W14]).
            Expr::Apply(_, args, _) => {
                let mut call_temps = active_temps.clone();
                let _ = self.eval_loan_operands(args, ctx, &mut call_temps, line)?;
                Ok(Vec::new())
            }
            Expr::Callee(..) => Ok(Vec::new()),
            Expr::Boolean(_)
            | Expr::Integer(_, _)
            | Expr::Float(_, _)
            | Expr::String(_)
            | Expr::Old(_, _)
            | Expr::EmptyMap(_)
            | Expr::TasksEmpty(_, _)
            | Expr::Count(_)
            | Expr::UsizeMax => Ok(Vec::new()),
            Expr::Var(VarRef::Local(id), expr_ty) => {
                let var_ty = self.bc.body.vars[*id].ty.clone();
                if matches!(var_ty, Type::Ref(_, _)) {
                    let is_ref_val = matches!(expr_ty, Type::Ref(_, _));
                    let is_write =
                        is_ref_val && matches!(var_ty, Type::Ref(BorrowMode::Exclusive, _));
                    let lp = LoanPlace {
                        root: LoanRoot::Behind(*id, Vec::new()),
                        steps: Vec::new(),
                    };
                    self.check_access(
                        &lp,
                        is_write,
                        Some(Holder::Var(*id)),
                        ctx,
                        active_temps,
                        line,
                    )?;
                    // [L5]: a use of the view behind an `&~V` uses each of
                    // its borrows in that borrow's own mode.
                    if let Some(view_ty) = lent_view(self.bc.program, &var_ty) {
                        for (prefix, mode) in view_borrow_field_paths(self.bc.program, view_ty) {
                            self.check_access(
                                &LoanPlace {
                                    root: LoanRoot::Behind(*id, prefix),
                                    steps: Vec::new(),
                                },
                                is_write && mode == BorrowMode::Exclusive,
                                Some(Holder::Var(*id)),
                                ctx,
                                active_temps,
                                line,
                            )?;
                        }
                    }
                    Ok(if is_ref_val {
                        self.loans_for_holder(Holder::Var(*id), ctx.r_i)
                    } else {
                        Vec::new()
                    })
                } else if self.bc.program.is_view(&var_ty) {
                    let is_write = consumed && self.bc.program.kind(&var_ty) != Kind::Copy;
                    self.check_access(
                        &LoanPlace {
                            root: LoanRoot::Owned(*id),
                            steps: Vec::new(),
                        },
                        is_write,
                        None,
                        ctx,
                        active_temps,
                        line,
                    )?;
                    for (prefix, mode) in view_borrow_field_paths(self.bc.program, &var_ty) {
                        self.check_access(
                            &LoanPlace {
                                root: LoanRoot::Behind(*id, prefix),
                                steps: Vec::new(),
                            },
                            mode == BorrowMode::Exclusive,
                            Some(Holder::Var(*id)),
                            ctx,
                            active_temps,
                            line,
                        )?;
                    }
                    Ok(self.loans_for_holder(Holder::Var(*id), ctx.r_i))
                } else {
                    let is_write = consumed && self.bc.program.kind(&var_ty) != Kind::Copy;
                    self.check_access(
                        &LoanPlace {
                            root: LoanRoot::Owned(*id),
                            steps: Vec::new(),
                        },
                        is_write,
                        None,
                        ctx,
                        active_temps,
                        line,
                    )?;
                    Ok(Vec::new())
                }
            }
            Expr::Var(_, _) => Ok(Vec::new()),
            Expr::Move(inner, _) => self.eval_loan_expr(inner, true, ctx, active_temps, line),
            Expr::Borrow(mode, place, _) => {
                let idx_exprs: Vec<&Expr> = place.steps.iter().flat_map(PlaceStep::exprs).collect();
                let root_borrow_or_view = self
                    .bc
                    .program
                    .contains_borrow_or_view(&self.bc.body.vars[place.root].ty);
                for (k, ie) in idx_exprs.iter().enumerate() {
                    let mut ilater = ctx.later_in_stmt.clone();
                    if root_borrow_or_view {
                        ilater.insert(place.root);
                    }
                    for rem in &idx_exprs[k + 1..] {
                        collect_expr_mentions(rem, &mut ilater);
                    }
                    let ictx = ctx.with_later(&ilater);
                    self.eval_loan_expr(ie, false, &ictx, active_temps, line)?;
                }
                let lp = place_to_loan_place(self.bc.program, self.bc.body, place);
                let through = reached_through(&lp.root).map(|(var, _)| Holder::Var(var));
                // [L1]: an opening reads the cell, and is an exclusive
                // loan on its contents.
                if let LoanRoot::Contents(cell, _) = &lp.root {
                    self.check_access(cell, false, through, ctx, active_temps, line)?;
                }
                self.check_access(
                    &lp,
                    *mode == BorrowMode::Exclusive,
                    through,
                    ctx,
                    active_temps,
                    line,
                )?;
                // [L5]: lending a view, owned or behind an `&~V`, uses each
                // of its borrows in that borrow's own mode, as passing it
                // does: a borrow made through one of them before, which goes
                // through the view and so was refused nowhere, is met here
                // (RC47).
                if self.bc.program.is_view(&place.ty)
                    && lp
                        .steps
                        .iter()
                        .all(|step| matches!(step, LoanStep::Field(_, _)))
                {
                    let root = match &lp.root {
                        LoanRoot::Owned(view) => Some(*view),
                        LoanRoot::Behind(var, prefix)
                            if prefix.is_empty()
                                && lent_view(self.bc.program, &self.bc.body.vars[*var].ty)
                                    .is_some() =>
                        {
                            Some(*var)
                        }
                        _ => None,
                    };
                    if let Some(root) = root {
                        let at: Vec<(StructId, usize)> = lp
                            .steps
                            .iter()
                            .filter_map(|step| match step {
                                LoanStep::Field(sid, fidx) => Some((*sid, *fidx)),
                                LoanStep::Elem => None,
                            })
                            .collect();
                        for (sub, field_mode) in view_borrow_field_paths(self.bc.program, &place.ty)
                        {
                            let mut prefix = at.clone();
                            prefix.extend(sub);
                            self.check_access(
                                &LoanPlace {
                                    root: LoanRoot::Behind(root, prefix),
                                    steps: Vec::new(),
                                },
                                *mode == BorrowMode::Exclusive
                                    && field_mode == BorrowMode::Exclusive,
                                Some(Holder::Var(root)),
                                ctx,
                                active_temps,
                                line,
                            )?;
                        }
                    }
                }
                let temp = self.fresh_temp();
                active_temps.push(temp);
                let lid = self.loans.len();
                self.loans.push(Loan {
                    place: lp.clone(),
                    mode: *mode,
                    created_on: ctx.r_i,
                    holders: vec![Holding::new(temp, ctx.r_i)],
                });
                let mut ret = vec![CarriedLoan {
                    id: lid,
                    guard: ctx.r_i,
                    exclusive_field_only: false,
                }];
                if let Some((var, prefix)) = reached_through(&lp.root) {
                    let inherited = self.inherited_behind(var, prefix, ctx.r_i);
                    self.attach_holder_loans(temp, &inherited, ctx.r_i);
                    ret.extend(inherited);
                } else if self.lends_a_view(&lp, &place.ty) {
                    // [L5]: the borrow of a view holds the loans that the
                    // view holds ([L1]), so the command uses them ([L2]).
                    let LoanRoot::Owned(view) = lp.root else {
                        unreachable!("a view lent from a name it owns")
                    };
                    let inherited = self.loans_for_holder(Holder::Var(view), ctx.r_i);
                    self.attach_holder_loans(temp, &inherited, ctx.r_i);
                    ret.extend(inherited);
                }
                Ok(ret)
            }
            Expr::Field(base, _, _, expr_ty) | Expr::Index(base, _, expr_ty) => {
                if let Some(decomp) = decompose_place_expr(self.bc.program, self.bc.body, expr) {
                    let root_borrow_or_view = self
                        .bc
                        .program
                        .contains_borrow_or_view(&self.bc.body.vars[decomp.root].ty);
                    for (k, ie) in decomp.index_exprs.iter().enumerate() {
                        let mut ilater = ctx.later_in_stmt.clone();
                        if root_borrow_or_view {
                            ilater.insert(decomp.root);
                        }
                        for rem in &decomp.index_exprs[k + 1..] {
                            collect_expr_mentions(rem, &mut ilater);
                        }
                        let ictx = ctx.with_later(&ilater);
                        self.eval_loan_expr(ie, false, &ictx, active_temps, line)?;
                    }
                    // The view itself: owned by the name, or behind an `&~V`.
                    let view_root =
                        match lent_view(self.bc.program, &self.bc.body.vars[decomp.root].ty) {
                            Some(_) => LoanRoot::Behind(decomp.root, Vec::new()),
                            None => LoanRoot::Owned(decomp.root),
                        };
                    if let Type::Ref(fmode, _) = expr_ty {
                        self.check_access(
                            &LoanPlace {
                                root: view_root,
                                steps: decomp.raw_field_steps.clone(),
                            },
                            false,
                            None,
                            ctx,
                            active_temps,
                            line,
                        )?;
                        self.check_access(
                            &LoanPlace {
                                root: LoanRoot::Behind(decomp.root, decomp.view_prefix.clone()),
                                steps: Vec::new(),
                            },
                            *fmode == BorrowMode::Exclusive,
                            Some(Holder::Var(decomp.root)),
                            ctx,
                            active_temps,
                            line,
                        )?;
                        return Ok(self.inherited_behind(
                            decomp.root,
                            &decomp.view_prefix,
                            ctx.r_i,
                        ));
                    } else if self.bc.program.is_view(expr_ty) {
                        let is_write = consumed && self.bc.program.kind(expr_ty) != Kind::Copy;
                        self.check_access(
                            &LoanPlace {
                                root: view_root,
                                steps: decomp.raw_field_steps,
                            },
                            is_write,
                            None,
                            ctx,
                            active_temps,
                            line,
                        )?;
                        for (sub_prefix, sub_mode) in
                            view_borrow_field_paths(self.bc.program, expr_ty)
                        {
                            let mut full = decomp.view_prefix.clone();
                            full.extend(sub_prefix);
                            self.check_access(
                                &LoanPlace {
                                    root: LoanRoot::Behind(decomp.root, full),
                                    steps: Vec::new(),
                                },
                                sub_mode == BorrowMode::Exclusive,
                                Some(Holder::Var(decomp.root)),
                                ctx,
                                active_temps,
                                line,
                            )?;
                        }
                        return Ok(self.loans_for_holder(Holder::Var(decomp.root), ctx.r_i));
                    }
                    let through = match &decomp.loan_place.root {
                        LoanRoot::Behind(v, _) => Some(Holder::Var(*v)),
                        _ => None,
                    };
                    self.check_access(&decomp.loan_place, false, through, ctx, active_temps, line)?;
                    return Ok(Vec::new());
                }
                if let Expr::Index(b, idx, _) = expr {
                    let mut blater = ctx.later_in_stmt.clone();
                    collect_expr_mentions(idx, &mut blater);
                    let bctx = ctx.with_later(&blater);
                    let ret = self.eval_loan_expr(b, false, &bctx, active_temps, line)?;
                    self.eval_loan_expr(idx, false, ctx, active_temps, line)?;
                    return Ok(if self.bc.program.contains_borrow_or_view(expr_ty) {
                        ret
                    } else {
                        Vec::new()
                    });
                }
                let ret = self.eval_loan_expr(base, false, ctx, active_temps, line)?;
                Ok(if self.bc.program.contains_borrow_or_view(expr_ty) {
                    ret
                } else {
                    Vec::new()
                })
            }
            Expr::Struct(sid, items, _) => {
                if self.bc.program.structs[*sid].is_view {
                    let per_arg = self.eval_loan_operands(items, ctx, active_temps, line)?;
                    let mut out = Vec::new();
                    for (mut carried, field) in per_arg
                        .into_iter()
                        .zip(&self.bc.program.structs[*sid].fields)
                    {
                        if let Type::Ref(mode, _) = field.ty {
                            for loan in &mut carried {
                                loan.exclusive_field_only = mode == BorrowMode::Exclusive;
                            }
                        }
                        // A nested view keeps the classification of its own borrow fields.
                        out.extend(carried);
                    }
                    Ok(out)
                } else {
                    for (k, item) in items.iter().enumerate() {
                        let mut ilater = ctx.later_in_stmt.clone();
                        for rem in &items[k + 1..] {
                            collect_expr_mentions(rem, &mut ilater);
                        }
                        let ictx = ctx.with_later(&ilater);
                        self.eval_loan_expr(item, true, &ictx, active_temps, line)?;
                    }
                    Ok(Vec::new())
                }
            }
            Expr::TextJoin(items) | Expr::Variant(_, _, items, _) | Expr::Vector(items, _) => {
                let consume_parts = !matches!(expr, Expr::TextJoin(_));
                for (k, item) in items.iter().enumerate() {
                    let mut ilater = ctx.later_in_stmt.clone();
                    for rem in &items[k + 1..] {
                        collect_expr_mentions(rem, &mut ilater);
                    }
                    let ictx = ctx.with_later(&ilater);
                    self.eval_loan_expr(item, consume_parts, &ictx, active_temps, line)?;
                }
                Ok(Vec::new())
            }
            Expr::Box(inner, _) => {
                self.eval_loan_expr(inner, true, ctx, active_temps, line)?;
                Ok(Vec::new())
            }
            Expr::Len(inner)
            | Expr::Clone(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Trim(inner)
            | Expr::Negate(inner, _)
            | Expr::Convert(inner, _)
            | Expr::FloatNegate(inner, _)
            | Expr::ToFloat(inner, _)
            | Expr::Not(inner) => {
                // [L2]: the operation uses a borrow of its operand where it is
                // applied, and its value carries none, so the borrow is not
                // used after it; what the statement holds is used throughout.
                let mut inner_temps = active_temps.clone();
                self.eval_loan_expr(inner, false, ctx, &mut inner_temps, line)?;
                Ok(Vec::new())
            }
            Expr::Arithmetic(_, l, r, _)
            | Expr::FloatArithmetic(_, l, r, _)
            | Expr::Total(_, _, l, r, _)
            | Expr::Compare(_, l, r)
            | Expr::And(l, r)
            | Expr::ScalarBoundary(l, r)
            | Expr::Or(l, r) => {
                let mut llater = ctx.later_in_stmt.clone();
                collect_expr_mentions(r, &mut llater);
                let lctx = ctx.with_later(&llater);
                self.eval_loan_expr(l, false, &lctx, active_temps, line)?;
                self.eval_loan_expr(r, false, ctx, active_temps, line)?;
                Ok(Vec::new())
            }
            // A conditional lends nothing ([C1]); its operands are read,
            // the condition while the branches are still to come.
            Expr::Cond(_, c, l, r, _) => {
                let mut later = ctx.later_in_stmt.clone();
                collect_expr_mentions(l, &mut later);
                collect_expr_mentions(r, &mut later);
                let cctx = ctx.with_later(&later);
                self.eval_loan_expr(c, false, &cctx, active_temps, line)?;
                self.eval_loan_expr(l, false, ctx, active_temps, line)?;
                self.eval_loan_expr(r, false, ctx, active_temps, line)?;
                Ok(Vec::new())
            }
            Expr::Call(_, args, _) => {
                // The arguments are accesses while what the statement holds
                // for its command is used (RC28); the borrows of the
                // arguments are used by the function only.
                let mut call_temps = active_temps.clone();
                let _ = self.eval_loan_operands(args, ctx, &mut call_temps, line)?;
                Ok(Vec::new())
            }
        }
    }

    fn eval_loan_operands(
        &mut self,
        exprs: &[Expr],
        ctx: &EvalCtx<'_>,
        active_temps: &mut Vec<Holder>,
        line: u32,
    ) -> Result<Vec<Vec<CarriedLoan>>, Error> {
        let mut results: Vec<Option<Vec<CarriedLoan>>> = vec![None; exprs.len()];
        let pass1: Vec<usize> = (0..exprs.len()).filter(|&i| !exprs[i].lends()).collect();
        let pass2: Vec<usize> = (0..exprs.len()).filter(|&i| exprs[i].lends()).collect();

        for (pos, &i) in pass1.iter().enumerate() {
            let mut later = ctx.later_in_stmt.clone();
            for &j in &pass1[pos + 1..] {
                collect_expr_mentions(&exprs[j], &mut later);
            }
            for &j in &pass2 {
                collect_expr_mentions(&exprs[j], &mut later);
            }
            let ictx = ctx.with_later(&later);
            let loans = self.eval_loan_expr(&exprs[i], true, &ictx, active_temps, line)?;
            if !loans.is_empty() {
                let temp = self.fresh_temp();
                active_temps.push(temp);
                self.attach_holder_loans(temp, &loans, ctx.r_i);
            }
            results[i] = Some(loans);
        }
        for (pos, &i) in pass2.iter().enumerate() {
            let mut later = ctx.later_in_stmt.clone();
            for &j in &pass2[pos + 1..] {
                collect_expr_mentions(&exprs[j], &mut later);
            }
            let ictx = ctx.with_later(&later);
            let loans = self.eval_loan_expr(&exprs[i], true, &ictx, active_temps, line)?;
            if !loans.is_empty() {
                let temp = self.fresh_temp();
                active_temps.push(temp);
                self.attach_holder_loans(temp, &loans, ctx.r_i);
            }
            results[i] = Some(loans);
        }
        Ok(results
            .into_iter()
            .map(|r| r.expect("operand evaluated"))
            .collect())
    }

    fn seed_loop_again_loans(&mut self, loop_body: BodyId, r_loop: Formula) {
        let Some(head) = self.bc.body.bodies[loop_body].head.clone() else {
            return;
        };
        let mut ancestors = BTreeSet::new();
        let mut cur = self.bc.body.bodies[loop_body].parent;
        while let Some(p) = cur {
            ancestors.insert(p);
            cur = self.bc.body.bodies[p].parent;
        }
        let program = self.bc.program;
        let body = self.bc.body;
        let is_outside = |root: &LoanRoot| -> bool {
            // The contents of a cell are outside the loop where the cell is.
            let mut root = root;
            while let LoanRoot::Contents(cell, _) = root {
                root = &cell.root;
            }
            match root {
                LoanRoot::ParamOrigin(_) | LoanRoot::ParamHeld(_) => true,
                LoanRoot::Owned(v) | LoanRoot::Behind(v, _) => {
                    ancestors.contains(&body.vars[*v].body)
                }
                LoanRoot::Contents(..) => unreachable!("followed to the place of the cell"),
            }
        };

        let mut env_map: BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>> = BTreeMap::new();
        for loan in &self.loans {
            for &Holding {
                holder, guard: hg, ..
            } in &loan.holders
            {
                if let Holder::Var(v) = holder
                    && (ancestors.contains(&self.bc.body.vars[v].body)
                        || head.parameters.contains(&v))
                    && self.bc.solver.bdd.and(r_loop, hg) != bdd::FALSE
                {
                    env_map
                        .entry(v)
                        .or_default()
                        .push((loan.place.clone(), loan.mode));
                }
            }
        }
        for list in env_map.values_mut() {
            dedup_loan_pairs(list);
        }

        let mut eval_struct_loans =
            |expr: &Expr, env: &BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>| {
                expr_structural_external_loans(program, body, expr, env, &is_outside)
            };

        let mut spawn_sites = BTreeSet::new();
        let mut changed = true;
        while changed {
            changed = false;
            changed |= self.propagate_loop_body_loans(
                loop_body,
                loop_body,
                &mut spawn_sites,
                &mut env_map,
                &mut eval_struct_loans,
            );
        }

        let mut carried = BTreeMap::new();
        for param in head.parameters {
            if program.contains_borrow_or_view(&body.vars[param].ty)
                && let Some(pairs) = env_map.get(&param)
            {
                carried.insert(param, pairs.clone());
            }
        }
        // [L2a]: only a spawn on a path back to this loop head can
        // introduce a new loan on a later iteration. Existing set loans
        // retain their original guards.
        if !spawn_sites.is_empty() {
            let (repeat, _) = self.collect_repeat_and_leave_guards(loop_body, &[loop_body], false);
            for (scope, index) in spawn_sites {
                let Command::Spawn {
                    control,
                    set,
                    arguments,
                } = &body.bodies[scope].statements[index].command
                else {
                    unreachable!()
                };
                if !ancestors.contains(&body.vars[*set].body) {
                    continue;
                }
                if !self.spawn_can_reach_repeat(scope, index, loop_body, repeat) {
                    continue;
                }
                for (param, argument) in program.controls[*control].parameters.iter().zip(arguments)
                {
                    if program.contains_borrow_or_view(&param.ty) {
                        let pairs = eval_struct_loans(argument, &env_map);
                        extend_loan_pairs(carried.entry(*set).or_default(), pairs);
                    }
                }
            }
        }
        for (holder, pairs) in &carried {
            for (place, mode) in pairs {
                let already_covered = self.loans.iter().any(|l| {
                    l.place == *place
                        && l.mode == *mode
                        && self.bc.solver.bdd.implies(r_loop, l.created_on) == bdd::TRUE
                        && l.holders.iter().any(|h| {
                            h.holder == Holder::Var(*holder)
                                && !h.exclusive_field_only
                                && self.bc.solver.bdd.implies(r_loop, h.guard) == bdd::TRUE
                        })
                });
                if !already_covered {
                    self.loans.push(Loan {
                        place: place.clone(),
                        mode: *mode,
                        created_on: r_loop,
                        holders: vec![Holding::new(Holder::Var(*holder), r_loop)],
                    });
                }
            }
        }
    }

    fn spawn_can_reach_repeat(
        &mut self,
        scope: BodyId,
        index: usize,
        loop_body: BodyId,
        repeat: Formula,
    ) -> bool {
        let Some(&spawn) = self.bc.stmt_r.get(&(scope, index)) else {
            return false;
        };
        let scopes = self.scopes_down_to(loop_body, scope);
        let inner = scopes
            .iter()
            .rev()
            .skip(1)
            .find(|&&b| self.bc.body.bodies[b].head.is_some());
        let entry = if let Some(&inner) = inner {
            // The spawn may run on an earlier inner iteration than the one
            // that leaves or repeats the outer loop. Their inner decisions
            // can differ, but both require this inner loop to be entered.
            if !self.bc.is_feasible(spawn) {
                return false;
            }
            let parent = self.bc.body.bodies[inner].parent.expect("nested loop");
            let statement = self.bc.body.bodies[parent]
                .statements
                .iter()
                .position(|s| matches!(s.command, Command::Loop { body, .. } if body == inner))
                .expect("loop in parent body");
            self.bc.stmt_r[&(parent, statement)]
        } else {
            spawn
        };
        let guard = self.bc.solver.bdd.and(entry, repeat);
        self.bc.is_feasible(guard)
    }

    /// The loans that the payload names of the arms of one decision, or of
    /// one operand of `await first`, take from its operands and from the
    /// set of `next`, for the walk of a loop body. Whether one changed.
    fn propagate_arm_loans<F>(
        &self,
        op_kind: &Operation,
        arguments: &[Expr],
        arms: &[Arm],
        env_map: &mut BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
        eval_struct: &mut F,
    ) -> bool
    where
        F: FnMut(
            &Expr,
            &BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
        ) -> Vec<(LoanPlace, BorrowMode)>,
    {
        let mut changed = false;
        let contract = op_kind.contract(self.bc.program);
        let arg_items: Vec<Vec<(LoanPlace, BorrowMode)>> =
            arguments.iter().map(|a| eval_struct(a, env_map)).collect();
        for arm in arms {
            let alt = &contract[arm.alternative];
            for (fidx, &v) in arm.vars.iter().enumerate() {
                if let Some(field) = alt.fields.get(fidx)
                    && self.bc.program.contains_borrow_or_view(&field.ty)
                {
                    if let Operation::AwaitNext(set, _) = op_kind {
                        let items = env_map.get(set).cloned().unwrap_or_default();
                        changed |= extend_loan_pairs(env_map.entry(v).or_default(), items);
                    }
                    for &oidx in &field.origins {
                        if let Some(items) = arg_items.get(oidx) {
                            changed |=
                                extend_loan_pairs(env_map.entry(v).or_default(), items.clone());
                        }
                    }
                    for &hidx in &field.held {
                        if let (Some(items), Some(argument)) =
                            (arg_items.get(hidx), arguments.get(hidx))
                        {
                            let view = operand_root(argument);
                            let held: Vec<(LoanPlace, BorrowMode)> = items
                                .iter()
                                .filter(|(place, _)| {
                                    view.is_none_or(|v| !on_the_view(&place.root, v))
                                })
                                .cloned()
                                .collect();
                            changed |= extend_loan_pairs(env_map.entry(v).or_default(), held);
                        }
                    }
                }
            }
        }
        changed
    }

    fn propagate_loop_body_loans<F>(
        &self,
        cur_body: BodyId,
        target_loop: BodyId,
        spawn_sites: &mut BTreeSet<(BodyId, usize)>,
        env_map: &mut BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
        eval_struct: &mut F,
    ) -> bool
    where
        F: FnMut(
            &Expr,
            &BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
        ) -> Vec<(LoanPlace, BorrowMode)>,
    {
        let mut changed = false;
        for (index, stmt) in self.bc.body.bodies[cur_body].statements.iter().enumerate() {
            match &stmt.command {
                Command::Spawn {
                    control,
                    arguments,
                    set,
                } => {
                    for (param, argument) in self.bc.program.controls[*control]
                        .parameters
                        .iter()
                        .zip(arguments)
                    {
                        if self.bc.program.contains_borrow_or_view(&param.ty) {
                            spawn_sites.insert((cur_body, index));
                            let items = eval_struct(argument, env_map);
                            changed |= extend_loan_pairs(env_map.entry(*set).or_default(), items);
                        }
                    }
                }
                Command::Bind { var, value } => {
                    if self
                        .bc
                        .program
                        .contains_borrow_or_view(&self.bc.body.vars[*var].ty)
                    {
                        let items = eval_struct(value, env_map);
                        changed |= extend_loan_pairs(env_map.entry(*var).or_default(), items);
                    }
                }
                Command::Unpack { vars, value, .. } => {
                    let items = eval_struct(value, env_map);
                    for &v in vars {
                        if self
                            .bc
                            .program
                            .contains_borrow_or_view(&self.bc.body.vars[v].ty)
                        {
                            changed |=
                                extend_loan_pairs(env_map.entry(v).or_default(), items.clone());
                        }
                    }
                }
                Command::Decide {
                    op_kind,
                    arguments,
                    arms,
                    ..
                } => {
                    changed |=
                        self.propagate_arm_loans(op_kind, arguments, arms, env_map, eval_struct);
                }
                Command::First { operands, .. } => {
                    for operand in operands {
                        changed |= self.propagate_arm_loans(
                            &operand.op_kind,
                            &operand.arguments,
                            &operand.arms,
                            env_map,
                            eval_struct,
                        );
                    }
                }
                Command::Loop {
                    body: inner,
                    initial,
                    arms,
                    ..
                } => {
                    if let Some(inner_head) = &self.bc.body.bodies[*inner].head {
                        for (&lp, init_e) in inner_head.parameters.iter().zip(initial) {
                            let items = eval_struct(init_e, env_map);
                            changed |= extend_loan_pairs(env_map.entry(lp).or_default(), items);
                        }
                    }
                    changed |= self.propagate_loop_body_loans(
                        *inner,
                        target_loop,
                        spawn_sites,
                        env_map,
                        eval_struct,
                    );
                    changed |= self.propagate_inner_leaves(*inner, arms, env_map, eval_struct);
                }
                Command::Boundary {
                    body: b1,
                    contingency: b2,
                    ..
                } => {
                    changed |= self.propagate_loop_body_loans(
                        *b1,
                        target_loop,
                        spawn_sites,
                        env_map,
                        eval_struct,
                    );
                    changed |= self.propagate_loop_body_loans(
                        *b2,
                        target_loop,
                        spawn_sites,
                        env_map,
                        eval_struct,
                    );
                }
                Command::Again { body, arguments } if *body == target_loop => {
                    for (&lp, arg) in self.bc.body.bodies[target_loop]
                        .head
                        .as_ref()
                        .unwrap()
                        .parameters
                        .iter()
                        .zip(arguments)
                    {
                        if self
                            .bc
                            .program
                            .contains_borrow_or_view(&self.bc.body.vars[lp].ty)
                        {
                            let items = eval_struct(arg, env_map);
                            changed |= extend_loan_pairs(env_map.entry(lp).or_default(), items);
                        }
                    }
                }
                _ => {}
            }
        }
        changed
    }

    fn propagate_inner_leaves<F>(
        &self,
        cur_body: BodyId,
        arms: &[Vec<VarId>],
        env_map: &mut BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
        eval_struct: &mut F,
    ) -> bool
    where
        F: FnMut(
            &Expr,
            &BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
        ) -> Vec<(LoanPlace, BorrowMode)>,
    {
        let mut changed = false;
        for stmt in &self.bc.body.bodies[cur_body].statements {
            match &stmt.command {
                Command::Leave {
                    alternative,
                    payload,
                } => {
                    if let Some(arm_vars) = arms.get(*alternative) {
                        for (&v, p) in arm_vars.iter().zip(payload) {
                            if self
                                .bc
                                .program
                                .contains_borrow_or_view(&self.bc.body.vars[v].ty)
                            {
                                let items = eval_struct(p, env_map);
                                changed |= extend_loan_pairs(env_map.entry(v).or_default(), items);
                            }
                        }
                    }
                }
                Command::Boundary {
                    body: b1,
                    contingency: b2,
                    ..
                } => {
                    changed |= self.propagate_inner_leaves(*b1, arms, env_map, eval_struct);
                    changed |= self.propagate_inner_leaves(*b2, arms, env_map, eval_struct);
                }
                _ => {}
            }
        }
        changed
    }

    fn scopes_down_to(&self, target_body: BodyId, mut cur_body: BodyId) -> Vec<BodyId> {
        let mut ended = Vec::new();
        loop {
            ended.push(cur_body);
            if cur_body == target_body {
                break;
            }
            match self.bc.body.bodies[cur_body].parent {
                Some(p) => cur_body = p,
                None => break,
            }
        }
        ended
    }

    fn enclosing_loop(&self, mut cur_body: BodyId) -> Option<BodyId> {
        loop {
            if self.bc.body.bodies[cur_body].head.is_some() {
                return Some(cur_body);
            }
            cur_body = self.bc.body.bodies[cur_body].parent?;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_scope_end_loans(
        &mut self,
        ended_scopes: &[BodyId],
        r_i: Formula,
        after_live: &BTreeMap<VarId, Formula>,
        active_temps: &[Holder],
        line: u32,
        in_loop: bool,
        visible: &[Shown],
    ) -> Result<(), Error> {
        let empty = BTreeSet::new();
        let ctx = EvalCtx {
            r_i,
            after_live,
            later_in_stmt: &empty,
            in_loop,
            visible,
        };
        for var in 0..self.bc.body.vars.len() {
            if !ended_scopes.contains(&self.bc.body.vars[var].body) {
                continue;
            }
            if matches!(self.bc.body.vars[var].ty, Type::Ref(_, _)) {
                continue;
            }
            self.check_access(
                &LoanPlace {
                    root: LoanRoot::Owned(var),
                    steps: Vec::new(),
                },
                true,
                None,
                &ctx,
                active_temps,
                line,
            )?;
        }
        Ok(())
    }

    /// The loans that the payload names of the arms of one decision, or of
    /// one operand of `await first`, take on the histories of their
    /// alternatives: from the operands that `arg_loans` has the loans of,
    /// by the origins and the holds of each field, and from the set of
    /// `next`.
    fn attach_arm_loans(
        &mut self,
        site: SiteId,
        op_kind: &Operation,
        arguments: &[Expr],
        arg_loans: &[Vec<CarriedLoan>],
        arms: &[Arm],
        r_i: Formula,
    ) {
        let contract = op_kind.contract(self.bc.program);
        for (pos, arm) in arms.iter().enumerate() {
            let atom = self.bc.atom(site, pos);
            let g = self.bc.solver.bdd.and(r_i, atom);
            let alt = &contract[arm.alternative];
            for (fidx, &var_id) in arm.vars.iter().enumerate() {
                if let Some(field) = alt.fields.get(fidx)
                    && self.bc.program.contains_borrow_or_view(&field.ty)
                {
                    if let Operation::AwaitNext(set, _) = op_kind {
                        let src = self.loans_for_holder(Holder::Var(*set), g);
                        self.attach_origin_loans(var_id, &src, g);
                    }
                    for &oidx in &field.origins {
                        if let Some(src) = arg_loans.get(oidx) {
                            self.attach_origin_loans(var_id, src, g);
                        }
                    }
                    for &hidx in &field.held {
                        if let (Some(src), Some(argument)) =
                            (arg_loans.get(hidx), arguments.get(hidx))
                        {
                            let src = self.held_through(argument, src);
                            self.attach_holder_loans(Holder::Var(var_id), &src, g);
                        }
                    }
                }
            }
        }
    }

    fn check_body_loans(
        &mut self,
        body_id: BodyId,
        in_loop: bool,
    ) -> Result<Vec<LeaveLoanRecord>, Error> {
        let mut leaves = Vec::new();
        let stmts = self.bc.body.bodies[body_id].statements.clone();
        for (stmt_idx, stmt) in stmts.iter().enumerate() {
            let line = stmt.line;
            let r_i = self
                .bc
                .stmt_r
                .get(&(body_id, stmt_idx))
                .copied()
                .unwrap_or(bdd::FALSE);
            let visible = self
                .bc
                .stmt_visible
                .get(&(body_id, stmt_idx))
                .cloned()
                .unwrap_or_default();
            let mut after_live = self
                .live_after_stmt
                .get(&(body_id, stmt_idx))
                .cloned()
                .unwrap_or_default();
            if let Some(sets) = self.bc.available_sets.get(&(body_id, stmt_idx)) {
                for (&set, &guard) in sets {
                    or_guard_map(&mut after_live, set, guard, &mut self.bc.solver.bdd);
                }
            }
            let empty = BTreeSet::new();
            let ctx = EvalCtx {
                r_i,
                after_live: &after_live,
                later_in_stmt: &empty,
                in_loop,
                visible: &visible,
            };

            match &stmt.command {
                Command::Spawn {
                    control,
                    arguments,
                    set,
                } => {
                    let mut temps = Vec::new();
                    let loans = self.eval_loan_operands(arguments, &ctx, &mut temps, line)?;
                    self.check_command_cells(None, arguments, &ctx, &temps, line)?;
                    for (param, src) in self.bc.program.controls[*control]
                        .parameters
                        .iter()
                        .zip(&loans)
                    {
                        if self.bc.program.contains_borrow_or_view(&param.ty) {
                            self.attach_holder_loans(Holder::Var(*set), src, r_i);
                        }
                    }
                }
                // A task set is never lent ([W11]): no loan meets the read.
                Command::Cancel { .. } => {}
                Command::Bind { var, value } => {
                    let mut temps = Vec::new();
                    let ret = self.eval_loan_expr(value, true, &ctx, &mut temps, line)?;
                    if self
                        .bc
                        .program
                        .contains_borrow_or_view(&self.bc.body.vars[*var].ty)
                    {
                        self.attach_holder_loans(Holder::Var(*var), &ret, r_i);
                    }
                }
                Command::Unpack { vars, value, .. } => {
                    let mut temps = Vec::new();
                    let ret = self.eval_loan_expr(value, true, &ctx, &mut temps, line)?;
                    for &v in vars {
                        if self
                            .bc
                            .program
                            .contains_borrow_or_view(&self.bc.body.vars[v].ty)
                        {
                            self.attach_holder_loans(Holder::Var(v), &ret, r_i);
                        }
                    }
                }
                Command::Assign { var, value } => {
                    let mut temps = Vec::new();
                    let is_ref = matches!(self.bc.body.vars[*var].ty, Type::Ref(_, _));
                    let mut later = BTreeSet::new();
                    if is_ref {
                        later.insert(*var);
                    }
                    let vctx = ctx.with_later(&later);
                    let ret = self.eval_loan_expr(value, true, &vctx, &mut temps, line)?;
                    let (lp, through) = if is_ref {
                        (
                            LoanPlace {
                                root: LoanRoot::Behind(*var, Vec::new()),
                                steps: Vec::new(),
                            },
                            Some(Holder::Var(*var)),
                        )
                    } else {
                        (
                            LoanPlace {
                                root: LoanRoot::Owned(*var),
                                steps: Vec::new(),
                            },
                            None,
                        )
                    };
                    self.check_access(&lp, true, through, &ctx, &temps, line)?;
                    if self
                        .bc
                        .program
                        .contains_borrow_or_view(&self.bc.body.vars[*var].ty)
                    {
                        self.attach_holder_loans(Holder::Var(*var), &ret, r_i);
                    }
                }
                Command::AssignPlace { target, value } => {
                    let mut temps = Vec::new();
                    let target_has_ref_or_view =
                        self.bc.program.contains_borrow_or_view(&target.root_ty);
                    let idx_exprs: Vec<&Expr> =
                        target.steps.iter().flat_map(PlaceStep::exprs).collect();
                    let mut value_later = BTreeSet::new();
                    if target_has_ref_or_view {
                        value_later.insert(target.root);
                    }
                    for ie in &idx_exprs {
                        collect_expr_mentions(ie, &mut value_later);
                    }
                    let vctx = ctx.with_later(&value_later);
                    self.eval_loan_expr(value, true, &vctx, &mut temps, line)?;
                    for (k, ie) in idx_exprs.iter().enumerate() {
                        let mut ilater = BTreeSet::new();
                        if target_has_ref_or_view {
                            ilater.insert(target.root);
                        }
                        for rem in &idx_exprs[k + 1..] {
                            collect_expr_mentions(rem, &mut ilater);
                        }
                        let ictx = ctx.with_later(&ilater);
                        self.eval_loan_expr(ie, false, &ictx, &mut temps, line)?;
                    }
                    let lp = place_to_loan_place(self.bc.program, self.bc.body, target);
                    let through = match &lp.root {
                        LoanRoot::Behind(v, _) => Some(Holder::Var(*v)),
                        _ => None,
                    };
                    self.check_access(&lp, true, through, &ctx, &temps, line)?;
                }
                Command::Oblige(_) | Command::Escalate | Command::Impossible => {}
                Command::Test { condition, .. } => {
                    let mut temps = Vec::new();
                    self.eval_loan_expr(condition, false, &ctx, &mut temps, line)?;
                }
                Command::Capture {
                    operation,
                    arguments,
                    ..
                } => {
                    let mut temps = Vec::new();
                    let _ = self.eval_loan_operands(arguments, &ctx, &mut temps, line)?;
                    let waits = matches!(
                        operation,
                        Operation::AwaitControl(_)
                            | Operation::AwaitNext(_, _)
                            | Operation::AwaitTake { .. }
                    )
                    .then_some(AWAIT);
                    self.check_command_cells(waits, arguments, &ctx, &temps, line)?;
                }
                Command::Decide {
                    site,
                    op_kind,
                    arguments,
                    arms,
                    ..
                } => {
                    let mut temps = Vec::new();
                    let arg_loans = self.eval_loan_operands(arguments, &ctx, &mut temps, line)?;
                    let waits = matches!(
                        op_kind,
                        Operation::AwaitControl(_)
                            | Operation::AwaitNext(_, _)
                            | Operation::AwaitTake { .. }
                    )
                    .then_some(AWAIT);
                    self.check_command_cells(waits, arguments, &ctx, &temps, line)?;
                    self.attach_arm_loans(*site, op_kind, arguments, &arg_loans, arms, r_i);
                }
                // [TK9]: the operands of all the operations are those of the
                // statement, evaluated in written order and lent together
                // while the task waits ([L2], [L3]), and the form is an
                // `await` ([L3] (a)).
                Command::First { operands, .. } => {
                    let arguments: Vec<Expr> = operands
                        .iter()
                        .flat_map(|operand| operand.arguments.iter().cloned())
                        .collect();
                    let mut temps = Vec::new();
                    let arg_loans = self.eval_loan_operands(&arguments, &ctx, &mut temps, line)?;
                    self.check_command_cells(Some(AWAIT), &arguments, &ctx, &temps, line)?;
                    let mut from = 0;
                    for operand in operands {
                        let to = from + operand.arguments.len();
                        self.attach_arm_loans(
                            operand.site,
                            &operand.op_kind,
                            &operand.arguments,
                            &arg_loans[from..to],
                            &operand.arms,
                            r_i,
                        );
                        from = to;
                    }
                }
                Command::Loop {
                    site,
                    body: inner,
                    initial,
                    arms,
                } => {
                    let mut temps = Vec::new();
                    let init_loans = self.eval_loan_operands(initial, &ctx, &mut temps, line)?;
                    let head = self.bc.body.bodies[*inner]
                        .head
                        .clone()
                        .expect("a loop head");
                    for (&lp_var, iloans) in head.parameters.iter().zip(&init_loans) {
                        if self
                            .bc
                            .program
                            .contains_borrow_or_view(&self.bc.body.vars[lp_var].ty)
                        {
                            self.attach_holder_loans(Holder::Var(lp_var), iloans, r_i);
                        }
                    }
                    self.seed_loop_again_loans(*inner, r_i);
                    let inner_leaves = self.check_body_loans(*inner, true)?;
                    for (target_loop, leave_alt, leave_r, pay_loans) in inner_leaves {
                        if target_loop != *inner {
                            leaves.push((target_loop, leave_alt, leave_r, pay_loans));
                            continue;
                        }
                        let atom = self.bc.atom(*site, leave_alt);
                        let g = self.bc.solver.bdd.and(atom, leave_r);
                        if let Some(arm_vars) = arms.get(leave_alt) {
                            for (&var_id, ploans) in arm_vars.iter().zip(&pay_loans) {
                                if self
                                    .bc
                                    .program
                                    .contains_borrow_or_view(&self.bc.body.vars[var_id].ty)
                                {
                                    self.attach_holder_loans(Holder::Var(var_id), ploans, g);
                                }
                            }
                        }
                    }
                }
                Command::Boundary {
                    body: b1,
                    captures,
                    contingency: b2,
                    ..
                } => {
                    for &cap_var in captures {
                        let is_write =
                            self.bc.program.kind(&self.bc.body.vars[cap_var].ty) != Kind::Copy;
                        self.check_access(
                            &LoanPlace {
                                root: LoanRoot::Owned(cap_var),
                                steps: Vec::new(),
                            },
                            is_write,
                            None,
                            &ctx,
                            &[],
                            line,
                        )?;
                    }
                    let b1_leaves = self.check_body_loans(*b1, in_loop)?;
                    leaves.extend(b1_leaves);
                    let b1_exit = self
                        .bc
                        .boundary_fallthrough_live
                        .get(b1)
                        .copied()
                        .unwrap_or(bdd::FALSE);
                    if b1_exit != bdd::FALSE {
                        let b1_end_after = self
                            .boundary_after_live
                            .get(b1)
                            .cloned()
                            .unwrap_or_default();
                        self.check_scope_end_loans(
                            &[*b1],
                            b1_exit,
                            &b1_end_after,
                            &[],
                            line,
                            in_loop,
                            &visible,
                        )?;
                    }
                    let b2_leaves = self.check_body_loans(*b2, in_loop)?;
                    leaves.extend(b2_leaves);
                }
                Command::Supervise {
                    boundary,
                    arguments,
                } => {
                    let mut temps = Vec::new();
                    let _ = self.eval_loan_operands(arguments, &ctx, &mut temps, line)?;
                    // The body of an `async boundary` waits in the task
                    // that supervises it ([E-Supervise]). A boundary is
                    // given no way to a cell: its parameters own what
                    // they hold.
                    if self.bc.program.boundaries[*boundary].is_async {
                        self.check_command_cells(Some(SUPERVISE), &[], &ctx, &temps, line)?;
                    }
                }
                Command::Again {
                    body: target,
                    arguments,
                } => {
                    let mut temps = Vec::new();
                    let _ = self.eval_loan_operands(arguments, &ctx, &mut temps, line)?;
                    let ended = self.scopes_down_to(*target, body_id);
                    self.check_scope_end_loans(
                        &ended,
                        r_i,
                        &after_live,
                        &temps,
                        line,
                        in_loop,
                        &visible,
                    )?;
                }
                Command::Leave {
                    alternative,
                    payload,
                } => {
                    let mut temps = Vec::new();
                    let pay_loans = self.eval_loan_operands(payload, &ctx, &mut temps, line)?;
                    if let Some(target_loop) = self.enclosing_loop(body_id) {
                        let ended = self.scopes_down_to(target_loop, body_id);
                        self.check_scope_end_loans(
                            &ended,
                            r_i,
                            &after_live,
                            &temps,
                            line,
                            in_loop,
                            &visible,
                        )?;
                        leaves.push((target_loop, *alternative, r_i, pay_loans));
                    }
                }
                Command::Exit {
                    alternative,
                    payload,
                } => {
                    let mut temps = Vec::new();
                    let pay_loans = self.eval_loan_operands(payload, &ctx, &mut temps, line)?;
                    let alt = &self.bc.contract[*alternative];
                    for (fidx, field) in alt.fields.iter().enumerate() {
                        if self.bc.program.contains_borrow_or_view(&field.ty)
                            && let Some(ploans) = pay_loans.get(fidx)
                        {
                            for carried in ploans {
                                let loan = &self.loans[carried.id];
                                let allowed = match &loan.place.root {
                                    LoanRoot::ParamOrigin(pidx) => field.origins.contains(pidx),
                                    // `∈ y.*` takes what the view behind `y`
                                    // lends shared, and `∈ y` all of it.
                                    LoanRoot::ParamHeld(pidx) => {
                                        field.origins.contains(pidx) || field.held.contains(pidx)
                                    }
                                    LoanRoot::Behind(v, prefix)
                                        if *v < self.bc.param_types.len() =>
                                    {
                                        field.origins.contains(v)
                                            || (field.held.contains(v)
                                                && self.behind_a_shared_field(*v, prefix))
                                    }
                                    LoanRoot::Behind(_, _) => true,
                                    LoanRoot::Owned(_) => false,
                                    // [L4]: the contents of a cell behind a
                                    // parameter are not behind the
                                    // parameter, and no borrow from an
                                    // opening leaves the control.
                                    LoanRoot::Contents(..) => false,
                                };
                                if !allowed {
                                    let created_and_held =
                                        self.bc.solver.bdd.and(loan.created_on, carried.guard);
                                    let bad = self.bc.solver.bdd.and(r_i, created_and_held);
                                    if bad != bdd::FALSE {
                                        let desc = self.describe_place(&loan.place);
                                        let msg = format!(
                                            "borrowed payload `{}` in exit `{}` holds a loan on `{desc}`, which does not match its allowed origins",
                                            field.name, alt.name
                                        );
                                        require_entailment(
                                            &mut self.bc.solver,
                                            bad,
                                            &self.bc.owner_name,
                                            line,
                                            "L4",
                                            msg,
                                            &visible,
                                            in_loop,
                                            self.bc.certificates,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                    let ended = self.scopes_down_to(0, body_id);
                    self.check_scope_end_loans(
                        &ended,
                        r_i,
                        &after_live,
                        &temps,
                        line,
                        in_loop,
                        &visible,
                    )?;
                }
                Command::Fault { message, .. } => {
                    let mut temps = Vec::new();
                    self.eval_loan_expr(message, true, &ctx, &mut temps, line)?;
                }
                Command::Terminate(_) => {
                    let temps = Vec::new();
                    let ended = self.scopes_down_to(0, body_id);
                    self.check_scope_end_loans(
                        &ended,
                        r_i,
                        &after_live,
                        &temps,
                        line,
                        in_loop,
                        &visible,
                    )?;
                }
                Command::Recover { body: target } => {
                    let ended = self.scopes_down_to(*target, body_id);
                    self.check_scope_end_loans(
                        &ended,
                        r_i,
                        &after_live,
                        &[],
                        line,
                        in_loop,
                        &visible,
                    )?;
                }
            }
        }
        Ok(leaves)
    }
}

fn dedup_loan_pairs(list: &mut Vec<(LoanPlace, BorrowMode)>) {
    let mut out = Vec::with_capacity(list.len());
    for item in list.drain(..) {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    *list = out;
}

fn extend_loan_pairs(
    dest: &mut Vec<(LoanPlace, BorrowMode)>,
    items: Vec<(LoanPlace, BorrowMode)>,
) -> bool {
    let mut changed = false;
    for item in items {
        if !dest.contains(&item) {
            dest.push(item);
            changed = true;
        }
    }
    changed
}

fn expr_structural_external_loans(
    program: &Program,
    body: &ControlBody,
    expr: &Expr,
    env: &BTreeMap<VarId, Vec<(LoanPlace, BorrowMode)>>,
    is_outside: &dyn Fn(&LoanRoot) -> bool,
) -> Vec<(LoanPlace, BorrowMode)> {
    let mut out = Vec::new();
    match expr {
        Expr::Borrow(mode, place, _) => {
            let lp = place_to_loan_place(program, body, place);
            if is_outside(&lp.root) {
                out.push((lp.clone(), *mode));
            }
            // [L1], [L5]: a borrow through a borrow, and the borrow of a view,
            // hold what the borrow or the view holds; behind a shared borrow
            // of the view behind an `&~V`, only what those borrows hold.
            let lends_a_view = matches!(lp.root, LoanRoot::Owned(_))
                && program.is_view(&place.ty)
                && lp
                    .steps
                    .iter()
                    .all(|step| matches!(step, LoanStep::Field(_, _)));
            if (reached_through(&lp.root).is_some() || lends_a_view)
                && let Some(inherited) = env.get(&place.root)
            {
                let shared_field = match reached_through(&lp.root) {
                    Some((var, prefix)) => {
                        lent_view(program, &body.vars[var].ty).is_some()
                            && prefix.last().is_some_and(|&(sid, fidx)| {
                                matches!(
                                    program.structs[sid].fields[fidx].ty,
                                    Type::Ref(BorrowMode::Shared, _)
                                )
                            })
                    }
                    None => false,
                };
                out.extend(
                    inherited
                        .iter()
                        .filter(|(place, _)| {
                            !shared_field || matches!(place.root, LoanRoot::ParamHeld(_))
                        })
                        .cloned(),
                );
            }
        }
        Expr::Var(VarRef::Local(id), ty) if program.contains_borrow_or_view(ty) => {
            if let Some(items) = env.get(id) {
                out.extend(items.iter().cloned());
            }
        }
        Expr::Field(base, _, _, ty) if program.contains_borrow_or_view(ty) => {
            out.extend(expr_structural_external_loans(
                program, body, base, env, is_outside,
            ));
        }
        Expr::Struct(sid, fields, _) if program.structs[*sid].is_view => {
            for field in fields {
                out.extend(expr_structural_external_loans(
                    program, body, field, env, is_outside,
                ));
            }
        }
        Expr::Move(inner, _) => {
            out.extend(expr_structural_external_loans(
                program, body, inner, env, is_outside,
            ));
        }
        _ => {}
    }
    dedup_loan_pairs(&mut out);
    out
}

impl<'a> BodyChecker<'a> {
    fn check_loans(&mut self) -> Result<(), Error> {
        let mut checker = LoanChecker::new(self);
        checker.collect_body_mentions(0);
        let empty = BTreeMap::new();
        checker.compute_body_liveness(0, &empty, &empty, &[], &[]);
        let _ = checker.check_body_loans(0, false)?;
        Ok(())
    }
}
