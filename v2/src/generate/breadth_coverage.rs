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
pub const BREADTH_CONSTRUCTS: [&str; 29] = [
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
    "total-order",
    "truncate",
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

impl Coverage {
    /// Classify data equality by the resolved operand type, a conversion by
    /// its two types and a total operator by its kind. The fuzz harness
    /// already resolves each generated program as part of the comparison.
    pub(crate) fn observe_typed(&mut self, program: &typed::Program) {
        for (id, variant) in program.variants.iter().enumerate() {
            for field in variant.constructors.iter().flat_map(|ctor| &ctor.fields) {
                if let Type::Box(inner) = &field.ty
                    && matches!(inner.as_ref(), Type::Variant(child, _) if *child == id)
                {
                    self.hit("boxed-self-field");
                }
            }
        }
        for function in &program.functions {
            for expr in function.precondition.iter().chain([&function.body]) {
                self.expressions(expr);
            }
        }
        for (id, control) in program.controls.iter().enumerate() {
            if let Some(unit) = &control.body {
                for statement in unit.bodies.iter().flat_map(|body| &body.statements) {
                    if matches!(statement.command, typed::Command::Decide {
                        op_kind: typed::Operation::Control(callee), ..
                    } if callee == id)
                    {
                        self.hit("recursive-call");
                    }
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
        for body in bodies.flat_map(|unit| &unit.bodies) {
            if let Some(invariant) = body.head.as_ref().and_then(|head| head.invariant.as_ref()) {
                self.expressions(invariant);
            }
            for statement in &body.statements {
                self.command_expressions(&statement.command);
            }
        }
    }

    fn command_expressions(&mut self, command: &typed::Command) {
        use typed::Command as C;
        if let C::Decide {
            op_kind: typed::Operation::Builtin { op, .. },
            ..
        } = command
        {
            match op {
                BuiltinOp::TotalOrder => self.hit("total-order"),
                BuiltinOp::Truncate(_) => self.hit("truncate"),
                _ => {}
            }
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
            if let typed::PlaceStep::Index(index, _) = step {
                self.expressions(index);
            }
        }
    }

    /// The comparisons of data, the conversions, the total operators and
    /// the floats in `expr`.
    fn expressions(&mut self, expr: &typed::Expr) {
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
            typed::Expr::Borrow(_, place, _) => self.place_expressions(place),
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
            | typed::Expr::Or(left, right) => {
                self.expressions(left);
                self.expressions(right);
            }
            typed::Expr::Struct(_, items, _)
            | typed::Expr::Variant(_, _, items, _)
            | typed::Expr::Vector(items, _)
            | typed::Expr::Call(_, items, _) => {
                for item in items {
                    self.expressions(item);
                }
            }
            _ => {}
        }
    }
}
