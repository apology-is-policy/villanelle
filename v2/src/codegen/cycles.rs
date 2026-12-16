//! The units of a compiled program that lie on a cycle of its call graph
//! (review finding RB30).
//!
//! [E-Fn], [E-Call] and [E-Exhaust] end a run `exhausted` when the host
//! cannot store the frame of a call. Compiled code takes its frames from the
//! stack of the thread, and a chain of calls without a cycle has a depth
//! that the program bounds. Only a call that can repeat without end, a call
//! within a cycle, needs to ask whether the stack can hold another frame.
//! By the author's choice of 13 December 2026, compiled code checks the
//! stack there and nowhere else.
//!
//! A unit is a function, a defined control or a named boundary (its work and
//! its contingency are one unit). An edge goes from a unit to each unit whose
//! activation it may start while its own is on the stack: a function call,
//! the decision, capture, `run` or `await` of a defined control, a `spawn`,
//! the supervision of a named boundary, and a function or control given as
//! a value (a lambda's function or a callee), which the receiver may call.
//! The edges are read from every expression, formulas included, so the set
//! may hold more units than the runs can reach, never fewer.

use std::collections::BTreeSet;

use crate::typed::{
    Body, Callee, Command, ControlBody, Expr, Operation, Place, PlaceStep, Program,
};

/// A function, a defined control or a named boundary of the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unit {
    Function(usize),
    Control(usize),
    Boundary(usize),
}

/// The units that lie on a cycle of the call graph of `program`: each one
/// that reaches itself by one edge or more.
pub fn units_in_cycles(program: &Program) -> BTreeSet<Unit> {
    let units: Vec<Unit> = (0..program.functions.len())
        .map(Unit::Function)
        .chain((0..program.controls.len()).map(Unit::Control))
        .chain((0..program.boundaries.len()).map(Unit::Boundary))
        .collect();
    let index = |unit: Unit| match unit {
        Unit::Function(id) => id,
        Unit::Control(id) => program.functions.len() + id,
        Unit::Boundary(id) => program.functions.len() + program.controls.len() + id,
    };
    let edges: Vec<BTreeSet<usize>> = units
        .iter()
        .map(|&unit| {
            let mut callees = BTreeSet::new();
            edges_of(program, unit, &mut callees);
            callees.into_iter().map(index).collect()
        })
        .collect();
    // A unit is on a cycle when it reaches itself.
    units
        .iter()
        .enumerate()
        .filter(|&(start, _)| {
            let mut seen = vec![false; units.len()];
            let mut stack: Vec<usize> = edges[start].iter().copied().collect();
            while let Some(next) = stack.pop() {
                if next == start {
                    return true;
                }
                if !std::mem::replace(&mut seen[next], true) {
                    stack.extend(edges[next].iter().copied());
                }
            }
            false
        })
        .map(|(_, &unit)| unit)
        .collect()
}

fn edges_of(program: &Program, unit: Unit, out: &mut BTreeSet<Unit>) {
    match unit {
        Unit::Function(id) => expr(&program.functions[id].body, out),
        Unit::Control(id) => {
            let control = &program.controls[id];
            for formula in control.precondition.iter().chain(
                control
                    .contract
                    .iter()
                    .filter_map(|alternative| alternative.condition.as_ref()),
            ) {
                expr(formula, out);
            }
            if let Some(body) = &control.body {
                unit_body(program, body, out);
            }
        }
        Unit::Boundary(id) => {
            let boundary = &program.boundaries[id];
            unit_body(program, &boundary.body, out);
            unit_body(program, &boundary.contingency, out);
        }
    }
}

fn unit_body(program: &Program, unit: &ControlBody, out: &mut BTreeSet<Unit>) {
    for Body {
        statements, head, ..
    } in &unit.bodies
    {
        if let Some(invariant) = head.as_ref().and_then(|head| head.invariant.as_ref()) {
            expr(invariant, out);
        }
        for statement in statements {
            command(program, &statement.command, out);
        }
    }
}

fn command(program: &Program, command: &Command, out: &mut BTreeSet<Unit>) {
    let operation = |operation: &Operation, out: &mut BTreeSet<Unit>| match *operation {
        Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id)
            if program.controls[id].body.is_some() =>
        {
            out.insert(Unit::Control(id));
        }
        _ => {}
    };
    match command {
        Command::Bind { value, .. }
        | Command::Unpack { value, .. }
        | Command::Assign { value, .. }
        | Command::Oblige(value)
        | Command::Test {
            condition: value, ..
        }
        | Command::Fault { message: value, .. } => expr(value, out),
        Command::AssignPlace { target, value } => {
            place(target, out);
            expr(value, out);
        }
        Command::Capture {
            operation: op,
            arguments,
            ..
        }
        | Command::Decide {
            op_kind: op,
            arguments,
            ..
        } => {
            operation(op, out);
            if let Operation::Builtin {
                target: Some(target),
                ..
            } = op
            {
                place(target, out);
            }
            exprs(arguments, out);
        }
        Command::First { operands, .. } => {
            for operand in operands {
                operation(&operand.op_kind, out);
                exprs(&operand.arguments, out);
            }
        }
        Command::Supervise {
            boundary,
            arguments,
        } => {
            out.insert(Unit::Boundary(*boundary));
            exprs(arguments, out);
        }
        Command::Spawn {
            control, arguments, ..
        } => {
            if program.controls[*control].body.is_some() {
                out.insert(Unit::Control(*control));
            }
            exprs(arguments, out);
        }
        Command::Loop { initial: items, .. }
        | Command::Again {
            arguments: items, ..
        }
        | Command::Leave { payload: items, .. }
        | Command::Exit { payload: items, .. } => exprs(items, out),
        Command::Boundary { .. }
        | Command::Cancel { .. }
        | Command::Impossible
        | Command::Terminate(_)
        | Command::Escalate
        | Command::Recover { .. } => {}
    }
}

fn exprs(items: &[Expr], out: &mut BTreeSet<Unit>) {
    for item in items {
        expr(item, out);
    }
}

fn place(place: &Place, out: &mut BTreeSet<Unit>) {
    for step in &place.steps {
        match step {
            PlaceStep::Index(index, _) => expr(index, out),
            PlaceStep::Range(low, high, _) => {
                expr(low, out);
                expr(high, out);
            }
            PlaceStep::Field(..) | PlaceStep::Unbox(_) | PlaceStep::Bytes | PlaceStep::Open(_) => {}
        }
    }
}

fn expr(expr_: &Expr, out: &mut BTreeSet<Unit>) {
    match expr_ {
        Expr::Boolean(_)
        | Expr::Integer(..)
        | Expr::Float(..)
        | Expr::String(_)
        | Expr::Var(..)
        | Expr::Old(..)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(..)
        | Expr::Count(_)
        | Expr::UsizeMax => {}
        Expr::Borrow(_, target, _) => place(target, out),
        Expr::Move(inner, _)
        | Expr::Field(inner, ..)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Trim(inner)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Cell(inner, _)
        | Expr::Contents(inner, _) => expr(inner, out),
        Expr::Index(left, right, _)
        | Expr::ScalarBoundary(left, right)
        | Expr::Total(_, _, left, right, _)
        | Expr::FloatArithmetic(_, left, right, _)
        | Expr::Arithmetic(_, left, right, _)
        | Expr::Compare(_, left, right)
        | Expr::And(left, right)
        | Expr::Or(left, right) => {
            expr(left, out);
            expr(right, out);
        }
        Expr::Cond(_, condition, chosen, other, _) => {
            expr(condition, out);
            expr(chosen, out);
            expr(other, out);
        }
        Expr::Struct(_, items, _)
        | Expr::Variant(_, _, items, _)
        | Expr::Vector(items, _)
        | Expr::TextJoin(items)
        | Expr::Apply(_, items, _) => exprs(items, out),
        Expr::Call(function, items, _) | Expr::Lambda(function, items, _) => {
            out.insert(Unit::Function(*function));
            exprs(items, out);
        }
        Expr::Callee(Callee::Function(function), _) => {
            out.insert(Unit::Function(*function));
        }
        Expr::Callee(Callee::Control(control), _) => {
            out.insert(Unit::Control(*control));
        }
    }
}
