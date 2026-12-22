//! The constructs of phase 5 in generated programs (`vn2 fuzz --slice 5`),
//! and their count.
//!
//! A limit and a decision on checked arithmetic are seen in the syntax. What
//! a comparison compares and what a conversion converts are matters of
//! types, so the program is resolved and its comparisons, conversions,
//! total operators, floats and decisions on floats are counted in the typed
//! program.

use super::Coverage;
use crate::int::Int;
use crate::typed::{self, Arithmetic, BuiltinOp, FloatType, IntType, Overflow, Type};

/// The constructs of phase 5 that the generator of slice 5 writes.
pub const BREADTH_CONSTRUCTS: [&str; 91] = [
    "limit-min",
    "limit-max",
    "limit-usize-max",
    "checked-add",
    "checked-sub",
    "checked-mul",
    "checked-div",
    "compare-string",
    "compare-struct",
    "compare-variant",
    "recursive-call",
    "box-build",
    "boxed-self-field",
    "boxed-float-leaf-f32",
    "boxed-float-leaf-f64",
    "convert-widening",
    "convert-narrowing",
    "wrap-add",
    "wrap-sub",
    "wrap-mul",
    "sat-add",
    "sat-sub",
    "sat-mul",
    "float-arith",
    "float-negate",
    "float-from-int",
    "float-between",
    "float-compare",
    "float-f32",
    "float-vector-f32",
    "float-vector-f64",
    "float-field-f32",
    "float-field-f64",
    "float-map-insert-f32",
    "float-map-insert-f64",
    "borrow-f32-shared",
    "borrow-f64-shared",
    "borrow-f32-exclusive",
    "borrow-f64-exclusive",
    "function-arg-f32",
    "function-arg-f64",
    "total-order",
    "truncate",
    "remove-found-key",
    "swap",
    "slide",
    "conditional",
    "select",
    "float-select",
    "float-conditional-f32",
    "float-conditional-f64",
    "function-parameter",
    "control-parameter",
    "apply-parameter",
    "decide-parameter",
    "lambda-operand",
    "lambda-capture",
    "callable-float",
    "chooser-float",
    "lambda-capture-float",
    "function-operand",
    "control-operand",
    "pass-on-operand",
    "slice",
    "slice-f32",
    "slice-f64",
    "view-construction",
    "view-field-read",
    "view-field-f32",
    "view-field-f64",
    "text-join",
    "byte-view",
    "as-text",
    "first-scalar",
    "cell-made",
    "cell-opened",
    "spawn-borrowed-cell",
    "cell-contents",
    "promise-made",
    "promise-given",
    "promise-abandoned",
    "promise-taken",
    "first-host",
    "first-take",
    "first-next",
    "await-float",
    "spawn-float",
    "supervise-float",
    "loop-float",
    "recursive-float",
    "capture-float",
];

/// Whether every value of `source` is a value of `target` on every target
/// ([E-Convert]), so that the conversion is widening and asks for no proof;
/// otherwise it is narrowing, and [P5] asks that its value fits.
fn widening(source: IntType, target: IntType) -> bool {
    let widest = Int::power_of_two(64).minus(&Int::from_u64(1));
    let (source_low, source_high) = source.bounds(&widest);
    let (target_low, target_high) = target.literal_bounds();
    target_low <= source_low && source_high <= target_high
}

/// Whether a unit removes from a map a key that `entry_at` gave
/// (`changes.rs`): `Δ entry_at(&m, i) ▸ item {k, v, n}`, `x := k` or `x :=
/// clone(k)`, and `Δ remove(&~m, &x)`.
fn removes_a_found_key(unit: &typed::ControlBody) -> bool {
    use std::collections::BTreeSet;
    let statements = || unit.bodies.iter().flat_map(|body| &body.statements);
    let mut keys = BTreeSet::new();
    for statement in statements() {
        if let typed::Command::Decide {
            op_kind:
                typed::Operation::Builtin {
                    op: BuiltinOp::EntryAt,
                    ..
                },
            arms,
            ..
        } = &statement.command
        {
            keys.extend(
                arms.iter()
                    .filter(|arm| arm.vars.len() == 3)
                    .map(|arm| arm.vars[0]),
            );
        }
    }
    let read = |expr: &typed::Expr| {
        let expr = match expr {
            typed::Expr::Clone(inner, _) => inner.as_ref(),
            expr => expr,
        };
        matches!(expr, typed::Expr::Var(typed::VarRef::Local(id), _) if keys.contains(id))
    };
    let copies: BTreeSet<_> = statements()
        .filter_map(|statement| match &statement.command {
            typed::Command::Bind { var, value } if read(value) => Some(*var),
            _ => None,
        })
        .collect();
    statements().any(|statement| {
        matches!(&statement.command, typed::Command::Decide {
            op_kind: typed::Operation::Builtin { op: BuiltinOp::Remove, .. },
            arguments,
            ..
        } if matches!(arguments.get(1), Some(typed::Expr::Borrow(_, place, _))
            if place.steps.is_empty() && copies.contains(&place.root)))
    })
}

impl Coverage {
    /// Classify data equality by the resolved operand type, a conversion by
    /// its two types and a total operator by its kind. The fuzz harness
    /// already resolves each generated program as part of the comparison.
    pub(crate) fn observe_typed(&mut self, program: &typed::Program) {
        for (id, variant) in program.variants.iter().enumerate() {
            let fields = || variant.constructors.iter().flat_map(|ctor| &ctor.fields);
            let recursive = fields().any(|field| {
                matches!(&field.ty, Type::Box(inner)
                    if matches!(inner.as_ref(), Type::Variant(child, _) if *child == id))
            });
            if recursive {
                self.hit("boxed-self-field");
                // A recursive variant whose leaves hold floats.
                for field in fields() {
                    if let Type::Float(precision) = &field.ty {
                        self.hit(match precision {
                            FloatType::F32 => "boxed-float-leaf-f32",
                            FloatType::F64 => "boxed-float-leaf-f64",
                        });
                    }
                }
            }
        }
        for function in &program.functions {
            for expr in function.precondition.iter().chain([&function.body]) {
                self.expressions(expr);
            }
        }
        for (id, control) in program.controls.iter().enumerate() {
            for parameter in &control.parameters {
                if let Type::Callable(callable) = &parameter.ty {
                    self.hit(match callable.result {
                        typed::CallableResult::Function(_) => "function-parameter",
                        typed::CallableResult::Control(_) => "control-parameter",
                    });
                    let float = |ty: &Type| matches!(ty, Type::Float(_));
                    match &callable.result {
                        typed::CallableResult::Function(result) => {
                            if callable.parameters.iter().chain([result]).any(float) {
                                self.hit("callable-float");
                            }
                        }
                        // A control type (a chooser's) with a float among its
                        // parameters or the payload fields of its contract.
                        typed::CallableResult::Control(alternatives) => {
                            let fields = alternatives
                                .iter()
                                .flat_map(|(_, fields)| fields.iter().map(|(_, ty)| ty));
                            if callable.parameters.iter().chain(fields).any(float) {
                                self.hit("chooser-float");
                            }
                        }
                    }
                }
            }
            if let Some(unit) = &control.body {
                for statement in unit.bodies.iter().flat_map(|body| &body.statements) {
                    let float = |ty: &Type| matches!(ty, Type::Float(_));
                    match &statement.command {
                        typed::Command::Decide {
                            op_kind: typed::Operation::Control(callee),
                            arguments,
                            ..
                        } if *callee == id => {
                            self.hit("recursive-call");
                            // A recursive call that forwards a float.
                            if arguments.iter().any(|argument| float(&argument.ty())) {
                                self.hit("recursive-float");
                            }
                        }
                        // A loop that starts with a float or leaves with one.
                        typed::Command::Loop { initial, arms, .. }
                            if initial.iter().any(|value| float(&value.ty()))
                                || arms.iter().flatten().any(|var| float(&unit.vars[*var].ty)) =>
                        {
                            self.hit("loop-float");
                        }
                        // A capture of an operation that may give a float,
                        // which a later decision on the outcome binds.
                        typed::Command::Capture { outcome_id, .. }
                            if program.outcomes[*outcome_id]
                                .alternatives
                                .iter()
                                .flat_map(|alternative| &alternative.fields)
                                .any(|field| float(&field.ty)) =>
                        {
                            self.hit("capture-float");
                        }
                        _ => {}
                    }
                    self.tasks_with_floats(program, &statement.command);
                }
            }
            for expr in control.precondition.iter().chain(
                control
                    .contract
                    .iter()
                    .filter_map(|alt| alt.condition.as_ref()),
            ) {
                self.expressions(expr);
            }
        }
        let bodies = program
            .controls
            .iter()
            .filter_map(|control| control.body.as_ref())
            .chain(
                program
                    .boundaries
                    .iter()
                    .flat_map(|boundary| [&boundary.body, &boundary.contingency]),
            );
        for unit in program
            .controls
            .iter()
            .filter_map(|control| control.body.as_ref())
        {
            if removes_a_found_key(unit) {
                self.hit("remove-found-key");
            }
        }
        for body in bodies.flat_map(|unit| &unit.bodies) {
            if let Some(invariant) = body.head.as_ref().and_then(|head| head.invariant.as_ref()) {
                self.expressions(invariant);
            }
            for statement in &body.statements {
                if let typed::Command::Bind { value, .. } = &statement.command {
                    match value {
                        typed::Expr::Struct(id, _, _) if program.structs[*id].is_view => {
                            self.hit("view-construction");
                        }
                        typed::Expr::Field(_, id, _, ty) if program.structs[*id].is_view => {
                            self.hit("view-field-read");
                            if let Type::Float(precision) = ty {
                                self.hit(match precision {
                                    FloatType::F32 => "view-field-f32",
                                    FloatType::F64 => "view-field-f64",
                                });
                            }
                        }
                        _ => {}
                    }
                }
                self.command_expressions(&statement.command);
            }
        }
    }

    /// Floats that cross a task or a named boundary: an `await`, `run` or
    /// `await next` whose callee takes a float or whose arm binds a float
    /// payload field ([E-Await], [E-Run], [E-Next]), a `spawn` given a float
    /// ([E-Spawn]), and a supervision of a named boundary given a float.
    fn tasks_with_floats(&mut self, program: &typed::Program, command: &typed::Command) {
        let float = |ty: &Type| matches!(ty, Type::Float(_));
        match command {
            typed::Command::Decide {
                op_kind:
                    typed::Operation::AwaitControl(callee)
                    | typed::Operation::RunControl(callee)
                    | typed::Operation::AwaitNext(_, callee),
                arms,
                ..
            } => {
                let callee = &program.controls[*callee];
                let takes = callee.parameters.iter().any(|p| float(&p.ty));
                let binds = arms.iter().any(|arm| {
                    !arm.vars.is_empty()
                        && callee.contract[arm.alternative]
                            .fields
                            .iter()
                            .any(|field| float(&field.ty))
                });
                if takes || binds {
                    self.hit("await-float");
                }
            }
            typed::Command::Spawn { arguments, .. }
                if arguments.iter().any(|argument| float(&argument.ty())) =>
            {
                self.hit("spawn-float");
            }
            typed::Command::Supervise { arguments, .. }
                if arguments.iter().any(|argument| float(&argument.ty())) =>
            {
                self.hit("supervise-float");
            }
            _ => {}
        }
    }

    fn command_expressions(&mut self, command: &typed::Command) {
        use typed::Command as C;
        if let C::Spawn { arguments, .. } = command
            && arguments.iter().any(|arg| {
                matches!(arg.ty(),
                Type::Ref(typed::BorrowMode::Shared, ty) if matches!(*ty, Type::Cell(_)))
            })
        {
            self.hit("spawn-borrowed-cell");
        }
        if let C::Decide {
            op_kind: typed::Operation::Builtin { op, .. },
            arguments,
            ..
        } = command
        {
            match op {
                BuiltinOp::Insert => {
                    if let Type::Float(ty) = arguments[2].ty() {
                        self.hit(match ty {
                            FloatType::F32 => "float-map-insert-f32",
                            FloatType::F64 => "float-map-insert-f64",
                        });
                    }
                }
                BuiltinOp::TextStep => {
                    self.hit("text-step");
                    // The step that the core generator writes on a text
                    // that `as_text` gave (`valid/bytes.rs`).
                    if matches!(arguments[1], typed::Expr::Integer(..)) {
                        self.hit("first-scalar");
                    }
                }
                BuiltinOp::Swap => self.hit("swap"),
                BuiltinOp::Slide => self.hit("slide"),
                BuiltinOp::AsText => self.hit("as-text"),
                BuiltinOp::TotalOrder => self.hit("total-order"),
                BuiltinOp::Truncate(_) => self.hit("truncate"),
                BuiltinOp::Promise => self.hit("promise-made"),
                BuiltinOp::Give => self.hit("promise-given"),
                BuiltinOp::Abandon => self.hit("promise-abandoned"),
                _ => {}
            }
        }
        if let C::Decide {
            op_kind: typed::Operation::AwaitTake { .. },
            ..
        } = command
        {
            self.hit("promise-taken");
        }
        if let C::Decide {
            op_kind: typed::Operation::Parameter { .. },
            ..
        } = command
        {
            self.hit("decide-parameter");
        }
        match command {
            C::AssignPlace { target, value } => {
                self.place_expressions(target);
                self.expressions(value);
            }
            C::Bind { value, .. }
            | C::Unpack { value, .. }
            | C::Assign { value, .. }
            | C::Oblige(value)
            | C::Test {
                condition: value, ..
            }
            | C::Fault { message: value, .. } => self.expressions(value),
            C::Capture {
                arguments: items, ..
            }
            | C::Decide {
                arguments: items, ..
            }
            | C::Supervise {
                arguments: items, ..
            }
            | C::Spawn {
                arguments: items, ..
            }
            | C::Again {
                arguments: items, ..
            }
            | C::Loop { initial: items, .. }
            | C::Leave { payload: items, .. }
            | C::Exit { payload: items, .. } => {
                for item in items {
                    self.expressions(item);
                }
            }
            // An operand of each kind of `await first` ([W18]).
            C::First { operands, .. } => {
                for operand in operands {
                    self.hit(match operand.op_kind {
                        typed::Operation::AwaitTake { .. } => "first-take",
                        typed::Operation::AwaitNext(..) => "first-next",
                        _ => "first-host",
                    });
                }
                for item in operands.iter().flat_map(|operand| &operand.arguments) {
                    self.expressions(item);
                }
            }
            C::Boundary { .. }
            | C::Cancel { .. }
            | C::Recover { .. }
            | C::Terminate(_)
            | C::Escalate
            | C::Impossible => {}
        }
    }

    fn place_expressions(&mut self, place: &typed::Place) {
        for step in &place.steps {
            match step {
                typed::PlaceStep::Index(index, _) => self.expressions(index),
                typed::PlaceStep::Range(from, to, ty) => {
                    self.hit("slice");
                    if let Type::Vector(element) = ty
                        && let Type::Float(precision) = element.as_ref()
                    {
                        self.hit(match precision {
                            FloatType::F32 => "slice-f32",
                            FloatType::F64 => "slice-f64",
                        });
                    }
                    self.expressions(from);
                    self.expressions(to);
                }
                typed::PlaceStep::Bytes => self.hit("byte-view"),
                typed::PlaceStep::Open(_) => self.hit("cell-opened"),
                typed::PlaceStep::Field(..) | typed::PlaceStep::Unbox(_) => {}
            }
        }
    }

    /// The comparisons of data, the conversions, the total operators and
    /// the floats in `expr`.
    fn expressions(&mut self, expr: &typed::Expr) {
        if let typed::Expr::Vector(items, Type::Vector(element)) = expr
            && !items.is_empty()
            && let Type::Float(ty) = element.as_ref()
        {
            self.hit(match ty {
                FloatType::F32 => "float-vector-f32",
                FloatType::F64 => "float-vector-f64",
            });
        }
        match expr {
            typed::Expr::FloatArithmetic(_, _, _, ty)
            | typed::Expr::FloatNegate(_, ty)
            | typed::Expr::ToFloat(_, ty)
                if *ty == FloatType::F32 =>
            {
                self.hit("float-f32")
            }
            _ => {}
        }
        match expr {
            typed::Expr::FloatArithmetic(..) => self.hit("float-arith"),
            typed::Expr::FloatNegate(..) => self.hit("float-negate"),
            typed::Expr::ToFloat(inner, _) => self.hit(match inner.ty().deref_type() {
                Type::Float(_) => "float-between",
                _ => "float-from-int",
            }),
            typed::Expr::Compare(_, left, _)
                if matches!(left.ty().deref_type(), Type::Float(_)) =>
            {
                self.hit("float-compare")
            }
            _ => {}
        }
        match expr {
            typed::Expr::Convert(inner, target) => {
                if let Type::Int(source) = inner.ty().deref_type() {
                    self.hit(if widening(*source, *target) {
                        "convert-widening"
                    } else {
                        "convert-narrowing"
                    });
                }
            }
            typed::Expr::Total(overflow, op, _, _, _) => self.hit(match (overflow, op) {
                (Overflow::Wrap, Arithmetic::Add) => "wrap-add",
                (Overflow::Wrap, Arithmetic::Subtract) => "wrap-sub",
                (Overflow::Wrap, _) => "wrap-mul",
                (Overflow::Saturate, Arithmetic::Add) => "sat-add",
                (Overflow::Saturate, Arithmetic::Subtract) => "sat-sub",
                (Overflow::Saturate, _) => "sat-mul",
            }),
            _ => {}
        }
        if let typed::Expr::Compare(
            typed::Comparison::Equal | typed::Comparison::NotEqual,
            left,
            _,
        ) = expr
        {
            match left.ty().deref_type() {
                Type::String => self.hit("compare-string"),
                Type::Struct(_, _) => self.hit("compare-struct"),
                Type::Variant(_, _) => self.hit("compare-variant"),
                _ => {}
            }
        }
        match expr {
            typed::Expr::Borrow(mode, place, _) => {
                if let Type::Float(precision) = &place.ty {
                    let key = match (mode, precision) {
                        (typed::BorrowMode::Shared, FloatType::F32) => "borrow-f32-shared",
                        (typed::BorrowMode::Shared, FloatType::F64) => "borrow-f64-shared",
                        (typed::BorrowMode::Exclusive, FloatType::F32) => "borrow-f32-exclusive",
                        (typed::BorrowMode::Exclusive, FloatType::F64) => "borrow-f64-exclusive",
                    };
                    self.hit(key);
                }
                self.place_expressions(place);
            }

            typed::Expr::Move(inner, _)
            | typed::Expr::Field(inner, _, _, _)
            | typed::Expr::Len(inner)
            | typed::Expr::Clone(inner, _)
            | typed::Expr::Trim(inner)
            | typed::Expr::Negate(inner, _)
            | typed::Expr::Convert(inner, _)
            | typed::Expr::Not(inner)
            | typed::Expr::Box(inner, _)
            | typed::Expr::Unbox(inner, _)
            | typed::Expr::FloatNegate(inner, _)
            | typed::Expr::ToFloat(inner, _) => self.expressions(inner),
            typed::Expr::Index(left, right, _)
            | typed::Expr::Arithmetic(_, left, right, _)
            | typed::Expr::Total(_, _, left, right, _)
            | typed::Expr::FloatArithmetic(_, left, right, _)
            | typed::Expr::Compare(_, left, right)
            | typed::Expr::And(left, right)
            | typed::Expr::ScalarBoundary(left, right)
            | typed::Expr::Or(left, right) => {
                self.expressions(left);
                self.expressions(right);
            }
            typed::Expr::Cond(choice, condition, chosen, other, ty) => {
                self.hit("conditional");
                if *choice == typed::Choice::Select {
                    self.hit(match ty {
                        Type::Float(_) => "float-select",
                        _ => "select",
                    });
                }
                if let Type::Float(ty) = ty {
                    self.hit(match ty {
                        FloatType::F32 => "float-conditional-f32",
                        FloatType::F64 => "float-conditional-f64",
                    });
                }
                self.expressions(condition);
                self.expressions(chosen);
                self.expressions(other);
            }
            typed::Expr::Call(_, arguments, _) => {
                for argument in arguments {
                    if let Type::Float(ty) = argument.ty() {
                        self.hit(match ty {
                            FloatType::F32 => "function-arg-f32",
                            FloatType::F64 => "function-arg-f64",
                        });
                    }
                    self.expressions(argument);
                }
            }
            typed::Expr::Struct(_, items, _) | typed::Expr::Variant(_, _, items, _) => {
                for item in items {
                    if let Type::Float(ty) = item.ty() {
                        self.hit(match ty {
                            FloatType::F32 => "float-field-f32",
                            FloatType::F64 => "float-field-f64",
                        });
                    }
                    self.expressions(item);
                }
            }
            typed::Expr::Vector(items, _) => {
                for item in items {
                    self.expressions(item);
                }
            }
            typed::Expr::TextJoin(parts) => {
                self.hit("text-join");
                self.hit(match parts.len() {
                    0 => "text-join-empty",
                    1 => "text-join-one",
                    _ => "text-join-many",
                });
                for part in parts {
                    match part.ty() {
                        Type::String => self.hit("text-part-string"),
                        Type::Int(IntType::Usize) => self.hit("text-part-usize"),
                        Type::Int(ty) if ty.is_signed() => self.hit("text-part-signed"),
                        Type::Int(_) => self.hit("text-part-unsigned"),
                        _ => {}
                    }
                    if let typed::Expr::Var(_, ty) = part {
                        self.hit("text-part-read");
                        self.hit(if *ty == Type::String {
                            "text-read-string"
                        } else {
                            "text-read-integer"
                        });
                    }
                    self.expressions(part);
                }
            }
            // The body of a lambda is that of the function it is lifted
            // to, which is seen among the functions.
            typed::Expr::Apply(_, items, _) => {
                self.hit("apply-parameter");
                for item in items {
                    self.expressions(item);
                }
            }
            typed::Expr::Lambda(_, captures, _) => {
                self.hit("lambda-operand");
                if !captures.is_empty() {
                    self.hit("lambda-capture");
                }
                for capture in captures {
                    // A capture is lent to the lifted function ([W15]).
                    if let Type::Ref(_, inner) = capture.ty()
                        && matches!(inner.as_ref(), Type::Float(_))
                    {
                        self.hit("lambda-capture-float");
                    }
                    self.expressions(capture);
                }
            }
            typed::Expr::Callee(typed::Callee::Function(_), _) => self.hit("function-operand"),
            typed::Expr::Callee(typed::Callee::Control(_), _) => self.hit("control-operand"),
            // A name of a callable type is read only as an operand, where
            // it is passed on ([W14]).
            typed::Expr::Var(_, Type::Callable(_)) => self.hit("pass-on-operand"),
            typed::Expr::Cell(inner, _) => {
                self.hit("cell-made");
                self.expressions(inner);
            }
            typed::Expr::Contents(inner, _) => {
                self.hit("cell-contents");
                self.expressions(inner);
            }
            _ => {}
        }
    }
}
