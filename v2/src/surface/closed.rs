//! The core program of a generic program, each use of a generic declaration
//! naming its instance ([U24] of `docs/v2/surface.md`).
//!
//! The elaborated program names templates at their uses: `pair {a, b}`,
//! `length_of(v)`, `choice.some {x}`, and `resolve` picks the instance that
//! the types of each use give. The core text has no templates, so `vn2 print`
//! and `vn2 expand` need the program in which every use names its instance
//! (`pair⟨u8, bool⟩ {a, b}`). [`Recorder`] stands between `resolve` and the
//! instances and records the instance that each use names, by the address of
//! the name in the tree that `resolve` reads; [`rename`] then gives each of
//! those names, in that same tree, its instance.

use super::generics::Instances;
use crate::resolve::{self, TemplateUse};
use crate::syntax::{CallMode, Command, Declaration, Expr, PlaceStep, Program, Statement};
use crate::typed::Type;
use std::cell::RefCell;
use std::collections::HashMap;

/// The key of a name of the tree: the address and the length of its text,
/// which no other name of the same tree shares.
fn key(name: &str) -> (usize, usize) {
    (name.as_ptr() as usize, name.len())
}

/// The instances of a program, recording the instance named at each use.
pub(super) struct Recorder<'i> {
    instances: &'i Instances,
    named: RefCell<HashMap<(usize, usize), String>>,
}

impl<'i> Recorder<'i> {
    pub(super) fn new(instances: &'i Instances) -> Self {
        Recorder {
            instances,
            named: RefCell::new(HashMap::new()),
        }
    }

    fn record(&self, name: &str, instance: &str) {
        self.named
            .borrow_mut()
            .insert(key(name), instance.to_string());
    }
}

impl resolve::Instances for Recorder<'_> {
    fn is_generic(&self, name: &str) -> bool {
        resolve::Instances::is_generic(self.instances, name)
    }

    fn local(&self, name: &str) {
        if self.is_generic(name) {
            self.record(name, name);
        }
    }

    fn generic_at(&self, name: &str, at: TemplateUse<'_>) -> bool {
        resolve::Instances::generic_at(self.instances, name, at)
    }

    fn instance_for(
        &self,
        name: &str,
        at: TemplateUse<'_>,
        arguments: &[Option<Type>],
    ) -> Result<String, (&'static str, String)> {
        let instance = resolve::Instances::instance_for(self.instances, name, at, arguments)?;
        self.record(name, &instance);
        Ok(instance)
    }

    fn instance(
        &self,
        name: &str,
        member: Option<&str>,
        arguments: &[Option<Type>],
    ) -> Result<String, (&'static str, String)> {
        let instance = resolve::Instances::instance(self.instances, name, member, arguments)?;
        self.record(name, &instance);
        Ok(instance)
    }

    fn instance_of(&self, instance: &str, name: &str) -> bool {
        let is = resolve::Instances::instance_of(self.instances, instance, name);
        if is {
            self.record(name, instance);
        }
        is
    }
}

/// An error of [`rename`]: a use of the generic declaration `name` that the
/// resolution of the program did not name an instance for.
#[derive(Debug)]
pub(super) struct Unnamed {
    pub(super) name: String,
    pub(super) line: u32,
}

struct Renamer<'r> {
    named: HashMap<(usize, usize), String>,
    instances: &'r Instances,
    line: u32,
}

/// Gives each use of a generic declaration in `program` the instance that
/// `recorder` recorded for it while `program` was resolved, and fails on a
/// use for which it recorded none.
pub(super) fn rename(program: &mut Program, recorder: Recorder<'_>) -> Result<(), Unnamed> {
    let mut renamer = Renamer {
        named: recorder.named.into_inner(),
        instances: recorder.instances,
        line: 0,
    };
    for declaration in &mut program.declarations {
        match declaration {
            Declaration::Struct(_) | Declaration::Variant(_) | Declaration::Resource(_) => {}
            Declaration::Outcome(outcome) => {
                renamer.line = outcome.line;
                for alternative in &mut outcome.alternatives {
                    renamer.optional(&mut alternative.condition)?;
                }
            }
            Declaration::Boundary(boundary) => {
                renamer.line = boundary.line;
                renamer.statements(&mut boundary.body)?;
                renamer.statements(&mut boundary.contingency)?;
            }
            Declaration::Function(function) => {
                renamer.line = function.line;
                renamer.optional(&mut function.precondition)?;
                renamer.expr(&mut function.body)?;
            }
            Declaration::Control(control) => {
                renamer.line = control.line;
                renamer.optional(&mut control.precondition)?;
                for alternative in &mut control.contract {
                    renamer.optional(&mut alternative.condition)?;
                }
                renamer.statements(&mut control.body)?;
            }
        }
    }
    Ok(())
}

impl Renamer<'_> {
    /// Gives `name` its recorded instance; a name of a generic declaration
    /// with no instance recorded is an error.
    fn name(&mut self, name: &mut String, at: TemplateUse<'_>) -> Result<(), Unnamed> {
        if let Some(instance) = self.named.get(&key(name)) {
            *name = instance.clone();
        } else if resolve::Instances::generic_at(self.instances, name, at) {
            return Err(Unnamed {
                name: name.clone(),
                line: self.line,
            });
        }
        Ok(())
    }

    fn optional(&mut self, expr: &mut Option<Expr>) -> Result<(), Unnamed> {
        match expr {
            Some(expr) => self.expr(expr),
            None => Ok(()),
        }
    }

    fn exprs(&mut self, exprs: &mut [Expr]) -> Result<(), Unnamed> {
        for expr in exprs {
            self.expr(expr)?;
        }
        Ok(())
    }

    fn expr(&mut self, expr: &mut Expr) -> Result<(), Unnamed> {
        match expr {
            Expr::Integer(_)
            | Expr::Float(_)
            | Expr::Boolean(_)
            | Expr::String(_)
            | Expr::Old(_)
            | Expr::EmptyMap
            | Expr::TasksEmpty(_)
            | Expr::Count(_) => Ok(()),
            // A local that hides a generic name keeps its own spelling.
            Expr::Name(name) => match self.named.get(&key(name)) {
                Some(instance) => {
                    *name = instance.clone();
                    Ok(())
                }
                None => Ok(()),
            },
            Expr::Move(inner)
            | Expr::Borrow(_, inner)
            | Expr::Len(inner)
            | Expr::Clone(inner)
            | Expr::Box(inner)
            | Expr::Unary(_, inner) => self.expr(inner),
            Expr::Field(base, _) => {
                if let Expr::Name(name) = &mut **base {
                    // `V.c` of a generic variant: `resolve` asks for its
                    // instance by the name `V`.
                    return self.name(name, TemplateUse::Data(None));
                }
                self.expr(base)
            }
            Expr::Index(base, index) => {
                self.expr(base)?;
                self.expr(index)
            }
            Expr::Binary(_, left, right) => {
                self.expr(left)?;
                self.expr(right)
            }
            Expr::Cond(_, condition, chosen, other) | Expr::Slice(condition, chosen, other) => {
                self.expr(condition)?;
                self.expr(chosen)?;
                self.expr(other)
            }
            Expr::Lambda(_, body) => self.expr(body),
            Expr::Struct(name, fields) | Expr::Variant(name, _, fields) => {
                self.name(name, TemplateUse::Data(None))?;
                self.exprs(fields)
            }
            Expr::Call(name, fields) => {
                self.name(name, TemplateUse::Call)?;
                self.exprs(fields)
            }
            Expr::Vector(items) => self.exprs(items),
        }
    }

    fn statements(&mut self, statements: &mut [Statement]) -> Result<(), Unnamed> {
        for statement in statements {
            self.line = statement.line;
            self.command(&mut statement.command)?;
        }
        Ok(())
    }

    fn command(&mut self, command: &mut Command) -> Result<(), Unnamed> {
        match command {
            Command::Bind { value, .. } | Command::Assign { value, .. } => self.expr(value),
            Command::Unpack {
                struct_name, value, ..
            } => {
                self.name(struct_name, TemplateUse::Data(None))?;
                self.expr(value)
            }
            // The operand of `await next` is a local task set,
            // just as it is in an arm of `await first`.
            Command::Decide {
                mode: CallMode::AwaitNext,
                arguments,
                ..
            } => self.exprs(arguments),
            Command::Capture {
                operation,
                arguments,
                ..
            }
            | Command::Decide {
                operation,
                arguments,
                ..
            } => {
                self.name(operation, TemplateUse::Call)?;
                self.exprs(arguments)
            }
            Command::First { operands, .. } => {
                for operand in operands {
                    // The set of `next` is a name of the body.
                    if operand.mode != CallMode::AwaitNext {
                        self.name(&mut operand.operation, TemplateUse::Call)?;
                    }
                    self.exprs(&mut operand.arguments)?;
                }
                Ok(())
            }
            Command::Spawn {
                control, arguments, ..
            } => {
                self.name(control, TemplateUse::Call)?;
                self.exprs(arguments)
            }
            Command::AssignPlace { target, value } => {
                for step in &mut target.steps {
                    if let PlaceStep::Index(index) = step {
                        self.expr(index)?;
                    }
                }
                self.expr(value)
            }
            Command::Oblige(expr)
            | Command::Test {
                condition: expr, ..
            } => self.expr(expr),
            Command::Fault { message, .. } => self.expr(message),
            Command::Terminate(code) => self.optional(code),
            Command::Loop {
                parameters,
                invariant,
                body,
                ..
            } => {
                for parameter in parameters {
                    self.expr(&mut parameter.initial)?;
                }
                self.optional(invariant)?;
                self.statements(body)
            }
            Command::Boundary {
                body, contingency, ..
            } => {
                self.statements(body)?;
                self.statements(contingency)
            }
            Command::Supervise { arguments, .. }
            | Command::Again { arguments, .. }
            | Command::Leave {
                payload: arguments, ..
            }
            | Command::Exit {
                payload: arguments, ..
            } => self.exprs(arguments),
            Command::Cancel { .. }
            | Command::Impossible
            | Command::Escalate
            | Command::Recover { .. } => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Recorder, rename};

    const SOURCE: &str = "function first<item>(values: &[item]): usize := 0\n\n\
                          control main(v: [u8]) ■ done {n: usize}\n│ ■ done {first(v)}\n╵\n";

    #[test]
    fn a_use_whose_instance_was_not_recorded_is_refused_u24() {
        let elaborated = super::super::elaborate_with_warnings(SOURCE).expect("it reads");
        // A recorder that no resolution went through has recorded nothing,
        // and the use of `first` would be written with the template's name.
        let mut program = elaborated.program.clone();
        let error = rename(&mut program, Recorder::new(&elaborated.instances))
            .expect_err("a use without an instance");
        assert_eq!((error.name.as_str(), error.line), ("first", 4));
        // Through the resolution, it names its instance.
        let closed = elaborated.closed_program().expect("every use is named");
        assert!(closed.print().contains("■ done {first⟨u8⟩(v)}"));
    }
}
