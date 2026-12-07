//! The constructs of phase 5 in generated programs (`vn2 fuzz --slice 5`),
//! and their count.
//!
//! A limit and a decision on checked arithmetic are seen in the syntax. What
//! a comparison compares is a matter of types, so the program is resolved
//! and its comparisons are counted in the typed program by the type of their
//! operands.

use super::Coverage;
use crate::typed::{self, Type};

/// The constructs of phase 5 that the generator of slice 5 writes.
pub const BREADTH_CONSTRUCTS: [&str; 13] = [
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
];

impl Coverage {
    /// Classify data equality by the resolved operand type. The fuzz harness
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
                self.comparisons(expr);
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
                self.comparisons(expr);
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
                self.comparisons(invariant);
            }
            for statement in &body.statements {
                self.command_comparisons(&statement.command);
            }
        }
    }

    fn command_comparisons(&mut self, command: &typed::Command) {
        use typed::Command as C;
        match command {
            C::AssignPlace { target, value } => {
                self.place_comparisons(target);
                self.comparisons(value);
            }
            C::Bind { value, .. }
            | C::Unpack { value, .. }
            | C::Assign { value, .. }
            | C::Oblige(value)
            | C::Test {
                condition: value, ..
            }
            | C::Fault { message: value, .. } => self.comparisons(value),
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
                    self.comparisons(item);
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

    fn place_comparisons(&mut self, place: &typed::Place) {
        for step in &place.steps {
            if let typed::PlaceStep::Index(index, _) = step {
                self.comparisons(index);
            }
        }
    }

    fn comparisons(&mut self, expr: &typed::Expr) {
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
            typed::Expr::Borrow(_, place, _) => self.place_comparisons(place),
            typed::Expr::Move(inner, _)
            | typed::Expr::Field(inner, _, _, _)
            | typed::Expr::Len(inner)
            | typed::Expr::Clone(inner, _)
            | typed::Expr::Trim(inner)
            | typed::Expr::Negate(inner, _)
            | typed::Expr::Convert(inner, _)
            | typed::Expr::Not(inner)
            | typed::Expr::Box(inner, _)
            | typed::Expr::Unbox(inner, _) => self.comparisons(inner),
            typed::Expr::Index(left, right, _)
            | typed::Expr::Arithmetic(_, left, right, _)
            | typed::Expr::Total(_, _, left, right, _)
            | typed::Expr::Compare(_, left, right)
            | typed::Expr::And(left, right)
            | typed::Expr::Or(left, right) => {
                self.comparisons(left);
                self.comparisons(right);
            }
            typed::Expr::Struct(_, items, _)
            | typed::Expr::Variant(_, _, items, _)
            | typed::Expr::Vector(items, _)
            | typed::Expr::Call(_, items, _) => {
                for item in items {
                    self.comparisons(item);
                }
            }
            _ => {}
        }
    }
}
