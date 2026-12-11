//! Private comparison of two lowerings for a closed field-only comparator.
use crate::typed::{BorrowMode, Command, Control, Expr, Program, Type, VarRef};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Original,
    LocalCopy,
    Split,
}

impl Mode {
    pub(super) fn select(program: &Program, compare: &Control) -> Self {
        // Only a study build exposes the process-local choice. The ordinary
        // compiler follows its original path, independent of the environment.
        if option_env!("VN2_ENABLE_MERGE_RECEIVER_STUDY") != Some("1")
            || !reads_only_scalar_fields(program, compare)
        {
            return Self::Original;
        }
        match std::env::var("VN2_MERGE_RECEIVER_STUDY").as_deref() {
            Ok("copy") => Self::LocalCopy,
            Ok("split") => Self::Split,
            _ => Self::Original,
        }
    }
}

fn shared_record(ty: &Type) -> Option<usize> {
    let Type::Ref(BorrowMode::Shared, referent) = ty else {
        return None;
    };
    match referent.as_ref() {
        Type::Struct(id, _) => Some(*id),
        _ => None,
    }
}

// Read through the parameter directly. No aliases, captured references,
// helper calls, collection lookups, or accesses through a second projection.
fn projection(program: &Program, compare: &Control, expr: &Expr) -> Option<(usize, usize, Type)> {
    let Expr::Field(base, record, field, ty) = expr else {
        return None;
    };
    let Expr::Var(VarRef::Local(parameter), value_ty) = &**base else {
        return None;
    };
    let declared = &compare.parameters.get(*parameter)?.ty;
    // The resolved expression reads the referent while the parameter retains
    // its original borrow type. Check both parts of the projection.
    if shared_record(declared) != Some(*record)
        || declared.deref_type() != value_ty
        || program.structs.get(*record)?.fields.get(*field)?.ty != *ty
    {
        return None;
    }
    Some((*parameter, *field, ty.clone()))
}

fn reads_only_scalar_fields(program: &Program, compare: &Control) -> bool {
    let [rule, left, right] = compare.parameters.as_slice() else {
        return false;
    };
    let Some(receiver) = shared_record(&rule.ty).and_then(|id| program.structs.get(id)) else {
        return false;
    };
    if receiver.is_view
        || !matches!(receiver.fields.as_slice(), [field] if field.ty == Type::Bool)
        || shared_record(&left.ty).is_none()
        || left.ty != right.ty
    {
        return false;
    }
    let Some(body) = &compare.body else {
        return false;
    };
    let [root] = body.bodies.as_slice() else {
        return false;
    };
    let mut reads_rule = false;
    let mut compares_rows = false;
    for statement in &root.statements {
        match &statement.command {
            Command::Exit { payload, .. } if payload.is_empty() => {}
            Command::Test { condition, .. } => match condition {
                Expr::Compare(_, a, b) => {
                    let (Some((1, field, Type::Int(ty))), Some((2, other, Type::Int(other_ty)))) = (
                        projection(program, compare, a),
                        projection(program, compare, b),
                    ) else {
                        return false;
                    };
                    if field != other || ty != other_ty {
                        return false;
                    }
                    compares_rows = true;
                }
                field if projection(program, compare, field) == Some((0, 0, Type::Bool)) => {
                    reads_rule = true;
                }
                _ => return false,
            },
            _ => return false,
        }
    }
    reads_rule && compares_rows
}
