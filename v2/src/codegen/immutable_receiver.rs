//! Promote a shared, one-Boolean record to local storage in a hot synchronous control.
//! The control graph may inspect its field but never exposes the receiver's address.
use crate::typed::{
    BorrowMode, BuiltinOp, Command, ControlId, Expr, Operation, PlaceStep, Program, Type, VarRef,
};
use std::collections::BTreeSet;

/// The loop entry before which the copy can be made, and its parameter slot.
/// A root call and a different call inside a loop must both receive the same
/// record. This limits the extra load and local slot to repeated use across writes.
pub(super) fn promotion(program: &Program, control: ControlId) -> Option<(usize, usize)> {
    let candidate = &program.controls[control];
    let body = candidate.body.as_ref()?;
    if body.bodies.len() < 2 {
        return None;
    }
    let mut parameters = candidate
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, param)| {
            let Type::Ref(BorrowMode::Shared, inner) = &param.ty else {
                return false;
            };
            let Type::Struct(id, _) = inner.as_ref() else {
                return false;
            };
            let record = &program.structs[*id];
            !record.is_view && record.fields.len() == 1 && record.fields[0].ty == Type::Bool
        });
    let (param, _) = parameters.next()?;
    if parameters.next().is_some() {
        return None;
    }
    let calls = |statement: &crate::typed::Statement| match &statement.command {
        Command::Decide {
            op_kind: Operation::Control(callee),
            arguments,
            ..
        } if arguments.iter().any(|arg| forwards(arg, param)) => Some(*callee),
        _ => None,
    };
    let mut root_calls = BTreeSet::new();
    let mut entry = None;
    for (pc, statement) in body.bodies[0].statements.iter().enumerate() {
        if let Some(target) = calls(statement) {
            root_calls.insert(target);
        }
        if let Command::Loop { body: inner, .. } = statement.command
            && body.bodies[inner]
                .statements
                .iter()
                .filter_map(calls)
                .any(|target| root_calls.iter().any(|first| *first != target))
        {
            entry = Some(pc);
            break;
        }
    }
    let entry = entry?;
    closed_scalar_graph(program, control, param).then_some((entry, param))
}

fn forwards(expr: &Expr, param: usize) -> bool {
    match expr {
        Expr::Var(VarRef::Local(id), _) => *id == param,
        Expr::Borrow(BorrowMode::Shared, place, _) => place.root == param && place.steps.is_empty(),
        _ => false,
    }
}

/// Scalar observations and vector operands that cannot retain the receiver.
/// In particular a map operation can change its search cursor even on a read.
fn safe_expr(expr: &Expr, receiver: Option<usize>) -> bool {
    match expr {
        Expr::Boolean(_) | Expr::Integer(..) | Expr::UsizeMax => true,
        Expr::Var(VarRef::Local(id), _) => Some(*id) != receiver,
        Expr::Field(base, _, field, ty) => {
            if receiver.is_some_and(|id| forwards(base, id)) {
                *field == 0 && *ty == Type::Bool
            } else {
                ty.is_scalar() && safe_expr(base, receiver)
            }
        }
        Expr::Borrow(_, place, _) => {
            Some(place.root) != receiver
                && place.steps.iter().all(|step| match step {
                    PlaceStep::Field(..) => true,
                    PlaceStep::Index(index, _) => safe_expr(index, receiver),
                    _ => false,
                })
        }
        Expr::Len(value) => {
            matches!(value.ty().deref_type(), Type::Vector(_)) && safe_expr(value, receiver)
        }
        Expr::Not(value) => safe_expr(value, receiver),
        Expr::Index(a, b, _) => {
            matches!(a.ty().deref_type(), Type::Vector(_))
                && safe_expr(a, receiver)
                && safe_expr(b, receiver)
        }
        Expr::Arithmetic(_, a, b, _)
        | Expr::Compare(_, a, b)
        | Expr::And(a, b)
        | Expr::Or(a, b) => safe_expr(a, receiver) && safe_expr(b, receiver),
        _ => false,
    }
}

fn closed_scalar_graph(program: &Program, first: ControlId, param: usize) -> bool {
    let mut pending = vec![(first, Some(param))];
    let mut visited = BTreeSet::new();
    let mut swaps = false;
    while let Some((id, receiver)) = pending.pop() {
        if !visited.insert((id, receiver)) {
            continue;
        }
        let control = &program.controls[id];
        let Some(body) = &control.body else {
            return false;
        };
        if control.is_async
            || control.contingent
            || control.faults
            || !control.uses.is_empty()
            || control
                .contract
                .iter()
                .flat_map(|a| &a.fields)
                .any(|p| !p.ty.is_scalar())
        {
            return false;
        }
        for statement in body.bodies.iter().flat_map(|b| &b.statements) {
            let okay = match &statement.command {
                Command::Test { condition, .. } | Command::Oblige(condition) => {
                    safe_expr(condition, receiver)
                }
                Command::Bind { var, value } | Command::Assign { var, value } => {
                    Some(*var) != receiver
                        && body.vars[*var].ty.is_scalar()
                        && safe_expr(value, receiver)
                }
                Command::Loop { initial, .. }
                | Command::Again {
                    arguments: initial, ..
                }
                | Command::Exit {
                    payload: initial, ..
                }
                | Command::Leave {
                    payload: initial, ..
                } => initial.iter().all(|arg| safe_expr(arg, receiver)),
                Command::Decide {
                    op_kind: Operation::Control(callee),
                    arguments,
                    ..
                } => {
                    let mut forwarded = None;
                    for (i, arg) in arguments.iter().enumerate() {
                        if receiver.is_some_and(|param| forwards(arg, param)) {
                            if program.controls[*callee].parameters[i].ty
                                != program.controls[first].parameters[param].ty
                                || forwarded.replace(i).is_some()
                            {
                                return false;
                            }
                        } else if !safe_expr(arg, receiver) {
                            return false;
                        }
                    }
                    pending.push((*callee, forwarded));
                    true
                }
                Command::Decide {
                    op_kind:
                        Operation::Builtin {
                            op: BuiltinOp::Swap,
                            ..
                        },
                    arguments,
                    ..
                } => {
                    swaps = true;
                    arguments.iter().all(|arg| safe_expr(arg, receiver))
                }
                Command::Impossible => true,
                _ => false,
            };
            if !okay {
                return false;
            }
        }
    }
    swaps
}
