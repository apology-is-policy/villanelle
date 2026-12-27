//! From the syntax tree to the typed core.
//!
//! This is the part of checking that has to be done before a program can run
//! at all: names and types are resolved, expressions are typed ([C1] to [C4]),
//! type usage kinds and fault-releasability are computed ([T1] to [T6]), and
//! the rules of well-formedness that are about the shape of the text are
//! enforced ([W1] to [W8]). Every error names the clause it comes from.

use crate::int::Int;
use crate::syntax;
use crate::typed::{
    Alternative, Arithmetic, Arm, Body, BodyId, BorrowMode, BoundaryDef, BoundaryId, BuiltinOp,
    Callable, CallableResult, Callee, Choice, Command, Comparison, Control, ControlBody, ControlId,
    Expr, FIRST_ALTERNATIVES, FirstOperand, FloatType, Function, FunctionId, IntType, Kind,
    LoopHead, Operation, OutcomeDef, OutcomeId, Overflow, Parameter, Place, PlaceStep, Program,
    ResourceDef, ResourceId, Selector, Site, SiteId, Statement, StructDef, StructId, Type, Var,
    VarId, VarRef, VariantConstructor, VariantDef, VariantId,
};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;

mod policies;

pub use policies::with_behaviors;

/// The same name can stand for both a type and an operation.
/// `Data` names a struct or variant, with its constructor
/// where argument types determine a variant's instance [U24].
#[derive(Clone, Copy)]
pub enum TemplateUse<'a> {
    Call,
    Data(Option<&'a str>),
}

/// The instances of the generic declarations of a surface program ([U24] of
/// the surface). A use of a generic declaration names one of its closed
/// instances, which this gives; the core program has closed declarations
/// only (section 4 of the core).
pub trait Instances {
    /// Whether `name` is a generic declaration.
    fn is_generic(&self, name: &str) -> bool;
    /// A name at this position denotes a value in scope. A recorder
    /// uses this when the name could also introduce a constructor.
    fn local(&self, _name: &str) {}

    /// Whether this use needs an instance. A resolver with one
    /// namespace may use the answer for the name alone.
    fn generic_at(&self, name: &str, _at: TemplateUse<'_>) -> bool {
        self.is_generic(name)
    }

    /// The name of the instance of the generic declaration `name` whose
    /// parameters, or the fields of its struct or of a constructor, take
    /// values of the types of `arguments` (`None` for one whose type its
    /// place gives), or the clause and the reason why there is none ([U20],
    /// [U25]). A call and a constructor of one name can have different type
    /// arguments, so `at` says which of the two uses the name.
    fn instance_for(
        &self,
        name: &str,
        at: TemplateUse<'_>,
        arguments: &[Option<Type>],
    ) -> Result<String, (&'static str, String)>;
    /// Whether the declaration named `instance` is an instance of `name`.
    fn instance_of(&self, instance: &str, name: &str) -> bool;
}

/// Whether the resource type `name` is the one that stands for a type
/// parameter or an associated type in the abstract instance of a generic
/// declaration (`‹f.p›`, [U24]), which no program can write.
pub(crate) fn stands_for_parameter(name: &str) -> bool {
    name.starts_with('‹')
}

/// A program without generic declarations.
struct Closed;

impl Instances for Closed {
    fn is_generic(&self, _name: &str) -> bool {
        false
    }

    fn instance_for(
        &self,
        name: &str,
        _at: TemplateUse<'_>,
        _arguments: &[Option<Type>],
    ) -> Result<String, (&'static str, String)> {
        Err(("U20", format!("`{name}` is no generic declaration")))
    }

    fn instance_of(&self, _instance: &str, _name: &str) -> bool {
        false
    }
}

#[derive(Clone, Debug)]
pub struct Error {
    pub line: u32,
    pub clause: &'static str,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "line {}: {} [{}]",
            self.line, self.message, self.clause
        )
    }
}

fn fail<T>(line: u32, clause: &'static str, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        line,
        clause,
        message: message.into(),
    })
}

/// [C1] These names introduce expressions that have no separate
/// method spelling. Check a written signature before file-local or
/// generic renaming, and check the same rule for a direct core input.
pub(crate) fn callable_signature(
    name: &str,
    parameters: &[syntax::Parameter],
    line: u32,
) -> Result<(), Error> {
    let locals = parameters
        .iter()
        .filter(|p| matches!(p.ty, Type::Callable(_)))
        .map(|p| p.name.as_str());
    for name in std::iter::once(name).chain(locals) {
        if matches!(name, "old" | "box" | "tasks") {
            return fail(
                line,
                "C1",
                format!("`{name}` is reserved and cannot name a callable"),
            );
        }
    }
    Ok(())
}

/// An integer literal that nothing else types is a `u32` (surface, section
/// 13, choice 10).
const DEFAULT_INTEGER: Type = Type::Int(IntType::U32);

/// The type of an expression whose only types are those of its literals
/// ([C1]): `f64` where a float literal is among its operands, else
/// [`DEFAULT_INTEGER`].
fn literal_default(expr: &syntax::Expr) -> Type {
    if float_literal(expr) {
        Type::Float(FloatType::F64)
    } else {
        DEFAULT_INTEGER
    }
}

/// Whether a float literal gives `expr` its type: the literal, its
/// negation, or arithmetic with one among its operands.
pub(crate) fn float_literal(expr: &syntax::Expr) -> bool {
    match expr {
        syntax::Expr::Float(_) => true,
        syntax::Expr::Cond(_, _, chosen, other) => float_literal(chosen) || float_literal(other),
        syntax::Expr::Unary(syntax::Unary::Negate, inner) => float_literal(inner),
        syntax::Expr::Binary(operator, left, right) if operator.level() > 3 => {
            float_literal(left) || float_literal(right)
        }
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Arithmetic belongs to a type, and a literal must be a value of it.
    Expression,
    /// Arithmetic is that of the mathematical integers ([S4], [E-Formula]).
    Formula,
    /// A contract outcome condition `⇐ φ`, where `old(y)` is allowed ([W7]).
    ContractCondition,
}

trait Scope {
    fn find(&self, name: &str) -> Option<(VarRef, Type)>;
    fn find_parameter(&self, _name: &str) -> Option<(usize, Type)> {
        None
    }
    fn is_mutable(&self, _var: VarId) -> bool {
        false
    }
    /// Whether the names are those of the body of a control, where a
    /// statement consumes a value; a function and a lambda read what they
    /// are given ([W5a], [W15]).
    fn is_a_body(&self) -> bool {
        false
    }
}

struct SignatureScope<'a> {
    parameters: &'a [Parameter],
    fields: &'a [Parameter],
}

impl Scope for SignatureScope<'_> {
    fn find(&self, name: &str) -> Option<(VarRef, Type)> {
        if let Some(index) = self.fields.iter().position(|field| field.name == name) {
            return Some((VarRef::Field(index), self.fields[index].ty.clone()));
        }
        let index = self
            .parameters
            .iter()
            .position(|parameter| parameter.name == name)?;
        Some((VarRef::Parameter(index), self.parameters[index].ty.clone()))
    }

    fn find_parameter(&self, name: &str) -> Option<(usize, Type)> {
        let index = self
            .parameters
            .iter()
            .position(|parameter| parameter.name == name)?;
        Some((index, self.parameters[index].ty.clone()))
    }
}

/// The names of the body of a lambda ([W15]): its own parameters, and the
/// names of the body around the operation, which it captures. The function
/// the lambda is lifted to takes a captured name as a shared borrow, after
/// the lambda's own parameters (section 4.3 of the core).
struct LambdaScope<'s> {
    globals: &'s Globals<'s>,
    outer: &'s dyn Scope,
    parameters: Vec<(String, Type)>,
    /// The captured names in the order of their first mention, with their
    /// types in the body around the lambda.
    captures: RefCell<Vec<(VarId, Type)>>,
    /// Why a name may not be captured, for the first such name.
    refusal: RefCell<Option<Error>>,
    line: u32,
}

impl LambdaScope<'_> {
    fn refuse(&self, clause: &'static str, message: String) {
        self.refusal.borrow_mut().get_or_insert(Error {
            line: self.line,
            clause,
            message,
        });
    }
}

impl Scope for LambdaScope<'_> {
    fn find(&self, name: &str) -> Option<(VarRef, Type)> {
        if let Some(index) = self.parameters.iter().position(|(own, _)| own == name) {
            return Some((VarRef::Parameter(index), self.parameters[index].1.clone()));
        }
        let (VarRef::Local(var), ty) = self.outer.find(name)? else {
            return None;
        };
        let refused = match &ty {
            Type::Callable(_) => {
                Some(("W14", "a callable parameter, which a lambda does not call"))
            }
            Type::Ref(BorrowMode::Exclusive, _) => Some(("W15", "an exclusive borrow")),
            Type::Tasks(_, _) | Type::TasksNamed(_) => Some(("W15", "a task set")),
            _ if self.globals.is_view(&ty) => Some(("W15", "a view")),
            _ => None,
        };
        if let Some((clause, what)) = refused {
            self.refuse(clause, format!("a lambda captures `{name}`, {what}"));
            return None;
        }
        let mut captures = self.captures.borrow_mut();
        let index = match captures.iter().position(|(earlier, _)| *earlier == var) {
            Some(index) => index,
            None => {
                captures.push((var, ty.clone()));
                captures.len() - 1
            }
        };
        let lifted = match ty {
            Type::Ref(BorrowMode::Shared, _) => ty,
            other => Type::Ref(BorrowMode::Shared, Box::new(other.unboxed().clone())),
        };
        Some((VarRef::Parameter(self.parameters.len() + index), lifted))
    }
}

struct Globals<'a> {
    struct_ids: HashMap<&'a str, StructId>,
    variant_ids: HashMap<&'a str, VariantId>,
    resource_ids: HashMap<&'a str, ResourceId>,
    outcome_ids: HashMap<String, OutcomeId>,
    /// The types made for the captured results of an operation that no
    /// `outcome⟨…⟩` names, by the operation ([C4]).
    captured: HashMap<String, Vec<OutcomeId>>,
    boundary_ids: HashMap<&'a str, BoundaryId>,
    function_ids: HashMap<&'a str, FunctionId>,
    function_types: Vec<(Vec<Type>, Type)>,
    /// Whether each declared function has a precondition: such a function
    /// is no operand for a callable parameter ([W14]).
    function_preconditions: Vec<bool>,
    /// The lambdas lifted to functions so far ([W15], section 4.3 of the
    /// core), numbered after the declared functions.
    lambdas: RefCell<Vec<Function>>,
    control_ids: HashMap<&'a str, ControlId>,
    structs: Vec<StructDef>,
    variants: Vec<VariantDef>,
    resources: Vec<ResourceDef>,
    outcomes: Vec<OutcomeDef>,
    /// The controls whose contract has a payload that holds a borrow or a
    /// view: `outcome⟨f⟩` names none of them ([T6]).
    borrowing_contracts: HashSet<&'a str>,
    /// Whether the kinds of the declared types are computed: until then a
    /// struct has no kind to hold what is promised to ([W17]), and the
    /// fields that are resolved before are asked once it has.
    kinds_known: bool,
    instances: &'a dyn Instances,
}

impl Globals<'_> {
    fn is_view(&self, ty: &Type) -> bool {
        matches!(ty, Type::Struct(id, _) if self.structs[*id].is_view)
    }

    /// Whether `ty` is an exclusive borrow of a view, which is the type of a
    /// parameter of a control and of nothing else ([W6]).
    pub(crate) fn lends_a_view(&self, ty: &Type) -> bool {
        matches!(ty, Type::Ref(BorrowMode::Exclusive, inner) if self.is_view(inner))
    }

    /// The view that a written type names, where it names one.
    fn view_named(&self, ty: &Type) -> Option<Type> {
        let id = match ty {
            Type::Named(name) => *self.struct_ids.get(name.as_str())?,
            Type::Struct(id, _) => *id,
            _ => return None,
        };
        let view = &self.structs[id];
        view.is_view.then(|| Type::Struct(id, view.name.clone()))
    }

    /// [`Self::contains_borrow_or_view`] for a type as it is written, once the
    /// names of the declared types are known and before their fields are.
    fn written_borrow_or_view(&self, ty: &Type) -> bool {
        match ty {
            Type::Ref(_, _) => true,
            Type::Named(name) => self
                .struct_ids
                .get(name.as_str())
                .is_some_and(|&id| self.structs[id].is_view),
            Type::Vector(elem) => self.written_borrow_or_view(elem),
            Type::Map(k, v) => self.written_borrow_or_view(k) || self.written_borrow_or_view(v),
            _ => self.contains_borrow_or_view(ty),
        }
    }

    fn contains_borrow_or_view(&self, ty: &Type) -> bool {
        match ty {
            Type::Ref(_, _) => true,
            Type::Struct(id, _) => self.structs[*id].is_view,
            Type::Vector(elem) | Type::Cell(elem) => self.contains_borrow_or_view(elem),
            Type::Map(k, v) => self.contains_borrow_or_view(k) || self.contains_borrow_or_view(v),
            _ => false,
        }
    }

    /// Whether a resource type occurs in `ty`, as the type itself, behind a
    /// borrow or in a component ([W14]). The resource that stands for a type
    /// parameter in an abstract instance does not: it is a type of the kind
    /// `must` ([U24]), and an instance at a resource is refused where the
    /// instance is resolved ([U27]).
    fn resource_occurs(&self, ty: &Type) -> bool {
        fn occurs(globals: &Globals<'_>, ty: &Type, seen: &mut Vec<Type>) -> bool {
            match ty {
                Type::Resource(_, name) => !stands_for_parameter(name),
                Type::Ref(_, inner)
                | Type::Vector(inner)
                | Type::Box(inner)
                | Type::Cell(inner) => occurs(globals, inner, seen),
                Type::Map(key, value) => occurs(globals, key, seen) || occurs(globals, value, seen),
                Type::Struct(id, _) | Type::Variant(id, _) | Type::Outcome(id, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<&Parameter> = match ty {
                        Type::Struct(_, _) => globals.structs[*id].fields.iter().collect(),
                        Type::Variant(_, _) => globals.variants[*id]
                            .constructors
                            .iter()
                            .flat_map(|constructor| constructor.fields.iter())
                            .collect(),
                        _ => globals.outcomes[*id]
                            .alternatives
                            .iter()
                            .flat_map(|alternative| alternative.fields.iter())
                            .collect(),
                    };
                    fields.iter().any(|field| occurs(globals, &field.ty, seen))
                }
                _ => false,
            }
        }
        occurs(self, ty, &mut Vec::new())
    }

    fn has_exclusive_borrow(&self, ty: &Type) -> bool {
        match ty {
            Type::Ref(BorrowMode::Exclusive, _) => true,
            Type::Struct(id, _) => {
                self.structs[*id].is_view && self.structs[*id].kind != Kind::Copy
            }
            _ => false,
        }
    }

    /// Whether a cell type occurs in `ty`: as the type itself, behind a
    /// borrow or in a component at any depth ([W16]).
    fn cell_occurs(&self, ty: &Type) -> bool {
        fn occurs(globals: &Globals<'_>, ty: &Type, seen: &mut Vec<Type>) -> bool {
            match ty {
                Type::Cell(_) => true,
                Type::Ref(_, inner) | Type::Vector(inner) | Type::Box(inner) => {
                    occurs(globals, inner, seen)
                }
                Type::Map(key, value) => occurs(globals, key, seen) || occurs(globals, value, seen),
                Type::Struct(id, _) | Type::Variant(id, _) | Type::Outcome(id, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<&Parameter> = match ty {
                        Type::Struct(_, _) => globals.structs[*id].fields.iter().collect(),
                        Type::Variant(_, _) => globals.variants[*id]
                            .constructors
                            .iter()
                            .flat_map(|constructor| constructor.fields.iter())
                            .collect(),
                        _ => globals.outcomes[*id]
                            .alternatives
                            .iter()
                            .flat_map(|alternative| alternative.fields.iter())
                            .collect(),
                    };
                    fields.iter().any(|field| occurs(globals, &field.ty, seen))
                }
                _ => false,
            }
        }
        occurs(self, ty, &mut Vec::new())
    }

    /// Whether `ty` holds a promise or a future ([W17]): as the type
    /// itself, behind a borrow or in a component at any depth.
    fn link_end_occurs(&self, ty: &Type) -> bool {
        fn occurs(globals: &Globals<'_>, ty: &Type, seen: &mut Vec<Type>) -> bool {
            match ty {
                Type::Promise(_) | Type::Future(_) => true,
                Type::Ref(_, inner)
                | Type::Vector(inner)
                | Type::Box(inner)
                | Type::Cell(inner) => occurs(globals, inner, seen),
                Type::Map(key, value) => occurs(globals, key, seen) || occurs(globals, value, seen),
                Type::Struct(id, _) | Type::Variant(id, _) | Type::Outcome(id, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<&Parameter> = match ty {
                        Type::Struct(_, _) => globals.structs[*id].fields.iter().collect(),
                        Type::Variant(_, _) => globals.variants[*id]
                            .constructors
                            .iter()
                            .flat_map(|constructor| constructor.fields.iter())
                            .collect(),
                        _ => globals.outcomes[*id]
                            .alternatives
                            .iter()
                            .flat_map(|alternative| alternative.fields.iter())
                            .collect(),
                    };
                    fields.iter().any(|field| occurs(globals, &field.ty, seen))
                }
                _ => false,
            }
        }
        occurs(self, ty, &mut Vec::new())
    }

    /// [W17]: no type in the signature of an extern control holds a promise
    /// or a future. A host knows nothing of a link.
    fn no_link_for_a_host(
        &self,
        control: &syntax::Control,
        what: &str,
        field: &Parameter,
    ) -> Result<(), Error> {
        if control.external && self.link_end_occurs(&field.ty) {
            return fail(
                control.line,
                "W17",
                format!(
                    "{what} `{}` of the extern control `{}` has the type `{}`, which holds a promise or a future: a host knows nothing of a link",
                    field.name, control.name, field.ty
                ),
            );
        }
        Ok(())
    }

    /// [W17]: what `promise⟨τ⟩` or `future⟨τ⟩` is of has the kind `copy`
    /// or `drop`. The type in `ty` that is of a type of the kind `must`,
    /// found without going into the fields of a struct or a variant, which
    /// are asked of where they are declared.
    fn must_promised_in(&self, ty: &Type) -> Option<Type> {
        match ty {
            Type::Promise(inner) | Type::Future(inner) => {
                if self.kind(inner) == Kind::Must {
                    Some(ty.clone())
                } else {
                    self.must_promised_in(inner)
                }
            }
            Type::Ref(_, inner) | Type::Vector(inner) | Type::Box(inner) | Type::Cell(inner) => {
                self.must_promised_in(inner)
            }
            Type::Map(key, value) => self
                .must_promised_in(key)
                .or_else(|| self.must_promised_in(value)),
            _ => None,
        }
    }

    /// [W16]: no cell type occurs in the signature of an extern control. A
    /// host is lent the contents of a cell, by an opening, and never the
    /// cell.
    fn no_cell_for_a_host(
        &self,
        control: &syntax::Control,
        what: &str,
        field: &Parameter,
    ) -> Result<(), Error> {
        if control.external && self.cell_occurs(&field.ty) {
            return fail(
                control.line,
                "W16",
                format!(
                    "{what} `{}` of the extern control `{}` has the type `{}`, which holds a cell: a host is lent the contents, by an opening",
                    field.name, control.name, field.ty
                ),
            );
        }
        Ok(())
    }

    /// Resolves a syntactic `Type` into a canonical `typed::Type`.
    /// `allow_ref` is true at top-level parameter, local, loop-parameter,
    /// view-field and payload-field positions ([W6]).
    fn resolve_type(
        &self,
        ty: &Type,
        allow_ref: bool,
        in_outcome: bool,
        line: u32,
    ) -> Result<Type, Error> {
        match ty {
            Type::Bool => Ok(Type::Bool),
            Type::Int(i) => Ok(Type::Int(*i)),
            Type::Float(f) => Ok(Type::Float(*f)),
            Type::String => Ok(Type::String),
            // A callable type is the type of a parameter of a control and of
            // nothing else ([W14]); `resolve_parameter_type` takes it there.
            Type::Callable(_) => fail(
                line,
                "W14",
                "a callable type is only the type of a parameter of a control",
            ),
            Type::Ref(mode, inner) => {
                if in_outcome {
                    return fail(
                        line,
                        "T6",
                        "`outcome⟨K⟩` is not allowed when a payload contains a borrow",
                    );
                }
                if !allow_ref {
                    return fail(
                        line,
                        "W6",
                        "borrow types `&τ` and `&~τ` may not occur inside another type",
                    );
                }
                if matches!(**inner, Type::Ref(_, _)) {
                    return fail(line, "W6", "a borrow may not refer to a borrow");
                }
                if matches!(**inner, Type::Box(_)) {
                    return fail(
                        line,
                        "W13",
                        "a borrow may not refer to a box: a box is lent as the value inside it",
                    );
                }
                // A view is lent exclusively, and never shared ([W6]).
                let resolved_inner = match (mode, self.view_named(inner)) {
                    (BorrowMode::Exclusive, Some(view)) => view,
                    _ => self.resolve_type(inner, false, false, line)?,
                };
                Ok(Type::Ref(*mode, Box::new(resolved_inner)))
            }
            Type::Vector(elem) => {
                let resolved_elem = self.resolve_type(elem, false, in_outcome, line)?;
                Ok(Type::Vector(Box::new(resolved_elem)))
            }
            Type::Box(inner) => {
                let resolved_inner = self.resolve_type(inner, false, in_outcome, line)?;
                Ok(Type::Box(Box::new(resolved_inner)))
            }
            // The contents of a cell hold no borrow and no view ([W6]).
            Type::Cell(inner) => {
                let resolved_inner = self.resolve_type(inner, false, in_outcome, line)?;
                Ok(Type::Cell(Box::new(resolved_inner)))
            }
            // What is promised holds no borrow and no view ([W6]), which
            // no type takes inside it, and has the kind `copy` or `drop`
            // ([W17]).
            Type::Promise(inner) | Type::Future(inner) => {
                let resolved_inner = self.resolve_type(inner, false, in_outcome, line)?;
                let resolved = match ty {
                    Type::Promise(_) => Type::Promise(Box::new(resolved_inner)),
                    _ => Type::Future(Box::new(resolved_inner)),
                };
                if self.kinds_known
                    && let Some(found) = self.must_promised_in(&resolved)
                {
                    return must_promised(line, &found);
                }
                Ok(resolved)
            }
            Type::Map(k, v) => {
                let rk = self.resolve_type(k, false, in_outcome, line)?;
                let rv = self.resolve_type(v, false, in_outcome, line)?;
                if self.holds_float(&rk) {
                    return float_key(line, &rk);
                }
                if self.cell_occurs(&rk) {
                    return cell_key(line, &rk);
                }
                if self.link_end_occurs(&rk) {
                    return link_key(line, &rk);
                }
                Ok(Type::Map(Box::new(rk), Box::new(rv)))
            }
            Type::OutcomeNamed(name) => {
                let Some(&id) = self.outcome_ids.get(name.as_str()) else {
                    if self.borrowing_contracts.contains(name.as_str()) {
                        return fail(
                            line,
                            "T6",
                            format!(
                                "`outcome⟨{name}⟩` is no type: a payload of `{name}` holds a borrow or a view"
                            ),
                        );
                    }
                    return fail(
                        line,
                        "C1",
                        format!("`{name}` is not a declared outcome or control"),
                    );
                };
                Ok(Type::Outcome(id, self.outcomes[id].name.clone()))
            }
            Type::TasksNamed(_) | Type::Tasks(_, _) => fail(
                line,
                "W11",
                "`tasks⟨f⟩` is only allowed as the type of a mutable local bound by `~x : tasks⟨f⟩ := tasks⟨f⟩()`",
            ),
            Type::Applied(name, _) => fail(
                line,
                "U24",
                format!("the generic type `{name}` stands here without an instance"),
            ),
            Type::Named(name) => {
                if let Some(t) = Type::from_name(name) {
                    return Ok(t);
                }
                if let Some(&id) = self.struct_ids.get(name.as_str()) {
                    if self.structs[id].is_view {
                        if in_outcome {
                            return fail(
                                line,
                                "T6",
                                "`outcome⟨K⟩` is not allowed when a payload contains a view",
                            );
                        }
                        if !allow_ref {
                            return fail(
                                line,
                                "W6",
                                format!(
                                    "view type `{name}` may not occur inside another type or borrow"
                                ),
                            );
                        }
                    }
                    return Ok(Type::Struct(id, name.clone()));
                }
                if let Some(&id) = self.variant_ids.get(name.as_str()) {
                    return Ok(Type::Variant(id, name.clone()));
                }
                if let Some(&id) = self.resource_ids.get(name.as_str()) {
                    return Ok(Type::Resource(id, name.clone()));
                }
                // [C4] An outcome is a value type only as outcome⟨K⟩.
                fail(line, "C1", format!("`{name}` is not a declared type"))
            }
            Type::Struct(id, name) => {
                if self.structs[*id].is_view {
                    if in_outcome {
                        return fail(
                            line,
                            "T6",
                            "`outcome⟨K⟩` is not allowed when a payload contains a view",
                        );
                    }
                    if !allow_ref {
                        return fail(
                            line,
                            "W6",
                            format!(
                                "view type `{name}` may not occur inside another type or borrow"
                            ),
                        );
                    }
                }
                Ok(Type::Struct(*id, name.clone()))
            }
            Type::Variant(id, name) => Ok(Type::Variant(*id, name.clone())),
            Type::Resource(id, name) => Ok(Type::Resource(*id, name.clone())),
            Type::Outcome(id, name) => Ok(Type::Outcome(*id, name.clone())),
        }
    }

    /// A callable type with its types resolved, held to [W14]: a function's
    /// parameters are `copy` or shared borrows and its result no borrow or
    /// view ([W5a]); a control's types hold no resource and its payloads no
    /// borrow or view.
    fn resolve_callable(&self, callable: &Callable, line: u32) -> Result<Type, Error> {
        let mut failure = None;
        let resolved = callable.map_types(|ty| match self.resolve_type(ty, true, false, line) {
            Ok(ty) => ty,
            Err(error) => {
                failure.get_or_insert(error);
                Type::Bool
            }
        });
        if let Some(error) = failure {
            return Err(error);
        }
        let refuse = |message: String| fail(line, "W14", message);
        match &resolved.result {
            CallableResult::Function(result) => {
                for ty in &resolved.parameters {
                    if self.kind(ty) != Kind::Copy {
                        return refuse(format!(
                            "a parameter of a function type has the type {ty}, which is not `copy` or `&τ`"
                        ));
                    }
                }
                if self.contains_borrow_or_view(result) {
                    return refuse(format!(
                        "the result of a function type is {result}, a borrow or a view"
                    ));
                }
            }
            CallableResult::Control(alternatives) => {
                let mut names: Vec<&str> = Vec::new();
                for (name, fields) in alternatives {
                    if names.contains(&name.as_str()) {
                        return refuse(format!("the control type lists `{name}` twice"));
                    }
                    names.push(name);
                    for (field, ty) in fields {
                        if self.contains_borrow_or_view(ty) {
                            return refuse(format!(
                                "the payload field `{field}` of a control type is {ty}, a borrow or a view"
                            ));
                        }
                    }
                }
                let types = resolved.parameters.iter().chain(
                    alternatives
                        .iter()
                        .flat_map(|(_, fields)| fields.iter().map(|(_, ty)| ty)),
                );
                for ty in types {
                    if self.resource_occurs(ty) {
                        return refuse(format!("a control type holds the resource type {ty}"));
                    }
                }
            }
        }
        Ok(Type::Callable(Box::new(resolved)))
    }

    fn is_clonable(&self, ty: &Type) -> bool {
        match ty.deref_type() {
            Type::Callable(_) => false,
            Type::Bool | Type::Int(_) | Type::Float(_) | Type::String => true,
            Type::Struct(id, _) => self.structs[*id].clonable,
            Type::Variant(id, _) => self.variants[*id].clonable,
            Type::Resource(id, _) => self.resources[*id].kind == Kind::Copy,
            Type::Outcome(_, _)
            | Type::OutcomeNamed(_)
            | Type::Tasks(_, _)
            | Type::TasksNamed(_) => false,
            Type::Vector(elem) | Type::Box(elem) => self.is_clonable(elem),
            Type::Map(k, v) => self.is_clonable(k) && self.is_clonable(v),
            // The contents of a cell are read only through an opening
            // ([B6]), so no cell is cloned ([E-Build]); and neither end of
            // a link is ([C1]).
            Type::Cell(_) | Type::Promise(_) | Type::Future(_) => false,
            Type::Ref(_, _) | Type::Named(_) | Type::Applied(..) => false,
        }
    }

    /// Whether a float occurs in `ty`, in a component at any depth ([C1]:
    /// no key of a map holds one), a payload of an outcome type among
    /// them (RO25). The fields of a struct or a variant declared later
    /// than the type that names it may not be resolved yet, nor the
    /// payloads of an outcome; every declared field and payload is asked
    /// again once they are.
    fn holds_float(&self, ty: &Type) -> bool {
        fn holds(globals: &Globals<'_>, ty: &Type, seen: &mut Vec<Type>) -> bool {
            match ty {
                Type::Float(_) => true,
                Type::Ref(_, inner)
                | Type::Vector(inner)
                | Type::Box(inner)
                | Type::Cell(inner) => holds(globals, inner, seen),
                Type::Map(key, value) => holds(globals, key, seen) || holds(globals, value, seen),
                Type::Struct(id, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<Type> = globals.structs[*id]
                        .fields
                        .iter()
                        .map(|field| field.ty.clone())
                        .collect();
                    fields.iter().any(|field| holds(globals, field, seen))
                }
                Type::Variant(id, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<Type> = globals.variants[*id]
                        .constructors
                        .iter()
                        .flat_map(|constructor| constructor.fields.iter())
                        .map(|field| field.ty.clone())
                        .collect();
                    fields.iter().any(|field| holds(globals, field, seen))
                }
                Type::Outcome(id, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<Type> = globals.outcomes[*id]
                        .alternatives
                        .iter()
                        .flat_map(|alternative| alternative.fields.iter())
                        .map(|field| field.ty.clone())
                        .collect();
                    fields.iter().any(|field| holds(globals, field, seen))
                }
                _ => false,
            }
        }
        holds(self, ty, &mut Vec::new())
    }

    /// The key type of a map within `ty` that holds a float, without going
    /// into the fields of a struct or a variant, which are asked of where
    /// they are declared.
    fn float_key_in(&self, ty: &Type) -> Option<Type> {
        self.key_in(ty, &|key| self.holds_float(key))
    }

    /// The key type of a map within `ty` that holds a cell ([W16]), found as
    /// one that holds a float is.
    fn cell_key_in(&self, ty: &Type) -> Option<Type> {
        self.key_in(ty, &|key| self.cell_occurs(key))
    }

    /// The key type of a map within `ty` that holds a promise or a future
    /// ([W17]), found as one that holds a float is.
    fn link_key_in(&self, ty: &Type) -> Option<Type> {
        self.key_in(ty, &|key| self.link_end_occurs(key))
    }

    /// The first key type of a map within `ty` that is `refused`.
    fn key_in(&self, ty: &Type, refused: &dyn Fn(&Type) -> bool) -> Option<Type> {
        match ty {
            Type::Ref(_, inner)
            | Type::Vector(inner)
            | Type::Box(inner)
            | Type::Cell(inner)
            | Type::Promise(inner)
            | Type::Future(inner) => self.key_in(inner, refused),
            Type::Map(key, value) => {
                if refused(key) {
                    Some((**key).clone())
                } else {
                    self.key_in(key, refused)
                        .or_else(|| self.key_in(value, refused))
                }
            }
            _ => None,
        }
    }

    fn is_comparable(&self, ty: &Type) -> bool {
        match ty.deref_type().unboxed() {
            Type::Bool | Type::Int(_) | Type::String => true,
            Type::Struct(id, _) => self.structs[*id].comparable,
            Type::Variant(id, _) => self.variants[*id].comparable,
            _ => false,
        }
    }

    fn kind(&self, ty: &Type) -> Kind {
        match ty {
            Type::Bool
            | Type::Int(_)
            | Type::Float(_)
            | Type::Ref(BorrowMode::Shared, _)
            | Type::Callable(_) => Kind::Copy,
            Type::String | Type::Ref(BorrowMode::Exclusive, _) => Kind::Drop,
            Type::Struct(id, _) => self.structs[*id].kind,
            Type::Variant(id, _) => self.variants[*id].kind,
            Type::Resource(id, _) => self.resources[*id].kind,
            Type::Outcome(_, _)
            | Type::OutcomeNamed(_)
            | Type::Tasks(_, _)
            | Type::TasksNamed(_)
            | Type::Promise(_) => Kind::Must,
            Type::Future(_) => Kind::Drop,
            Type::Vector(elem) | Type::Box(elem) | Type::Cell(elem) => {
                Kind::Drop.max(self.kind(elem))
            }
            Type::Map(k, v) => Kind::Drop.max(self.kind(k)).max(self.kind(v)),
            Type::Named(_) | Type::Applied(..) => Kind::Drop,
        }
    }

    fn is_fault_releasable(&self, ty: &Type) -> bool {
        match ty {
            Type::Bool
            | Type::Callable(_)
            | Type::Int(_)
            | Type::Float(_)
            | Type::String
            | Type::Ref(_, _)
            | Type::Tasks(_, _)
            | Type::TasksNamed(_)
            // A fault or a stop abandons a promise ([T3], [E-Abandon]).
            | Type::Promise(_)
            | Type::Future(_) => true,
            Type::Struct(id, _) => self.structs[*id].fault_releasable,
            Type::Variant(id, _) => self.variants[*id].fault_releasable,
            Type::Resource(id, _) => self.resources[*id].is_fault_releasable(),
            Type::Outcome(id, _) => self.outcomes[*id].fault_releasable,
            Type::Vector(elem) | Type::Box(elem) | Type::Cell(elem) => {
                self.is_fault_releasable(elem)
            }
            Type::Map(k, v) => self.is_fault_releasable(k) && self.is_fault_releasable(v),
            Type::Named(_) | Type::Applied(..) | Type::OutcomeNamed(_) => false,
        }
    }

    fn holds_obligation(&self, ty: &Type) -> bool {
        match ty {
            Type::Bool
            | Type::Callable(_)
            | Type::Int(_)
            | Type::Float(_)
            | Type::String
            | Type::Ref(_, _)
            | Type::Tasks(_, _)
            | Type::TasksNamed(_) => false,
            Type::Struct(id, _) => self.structs[*id].holds_obligation,
            Type::Variant(id, _) => self.variants[*id].holds_obligation,
            Type::Resource(_, _)
            | Type::Outcome(_, _)
            | Type::OutcomeNamed(_)
            | Type::Promise(_) => true,
            Type::Future(_) => false,
            Type::Vector(elem) | Type::Box(elem) | Type::Cell(elem) => self.holds_obligation(elem),
            Type::Map(k, v) => self.holds_obligation(k) || self.holds_obligation(v),
            Type::Named(_) | Type::Applied(..) => false,
        }
    }
}

struct Typer<'a> {
    globals: &'a Globals<'a>,
    scope: &'a dyn Scope,
    mode: Mode,
    line: u32,
}

impl Typer<'_> {
    fn error<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        fail(self.line, "C1", message)
    }

    /// [W6]: a borrow or a view is never inside another type, so neither a
    /// vector literal nor `box(…)` holds one, whether or not its type is
    /// written (RC48).
    fn holds_no_borrow(&self, ty: &Type, holder: &str) -> Result<(), Error> {
        if self.globals.contains_borrow_or_view(ty) {
            return fail(
                self.line,
                "W6",
                format!("{holder} holds no borrow and no view, and this one would hold `{ty}`"),
            );
        }
        Ok(())
    }

    /// In `x.field` the local x can hide a generic variant. Keep
    /// the binding when closing the program, including in a place.
    fn local_value(&self, name: &str) -> Option<(VarRef, Type)> {
        let binding = self.scope.find(name)?;
        self.globals.instances.local(name);
        Some(binding)
    }

    /// The instance that a use of the generic declaration `name` names, with
    /// the types of `arguments` ([U20], [U24]); `name` itself where it is no
    /// generic declaration.
    fn instance<'n>(
        &self,
        name: &'n str,
        at: TemplateUse<'_>,
        arguments: &[syntax::Expr],
    ) -> Result<Cow<'n, str>, Error> {
        if !self.globals.instances.generic_at(name, at) {
            return Ok(Cow::Borrowed(name));
        }
        let mut types = Vec::with_capacity(arguments.len());
        for argument in arguments {
            types.push(self.kind(argument)?);
        }
        self.instance_at(name, at, &types).map(Cow::Owned)
    }

    /// The instance of the generic declaration `name` whose parameters, or
    /// the fields of the constructor, take values of `types`.
    fn instance_at(
        &self,
        name: &str,
        at: TemplateUse<'_>,
        types: &[Option<Type>],
    ) -> Result<String, Error> {
        match self.globals.instances.instance_for(name, at, types) {
            Ok(instance) => Ok(instance),
            Err((clause, message)) => fail(self.line, clause, message),
        }
    }

    /// The instance of the generic struct or variant `name` that a
    /// constructor builds where `expected` is asked for: that type where it
    /// is one, otherwise the one its fields give.
    fn data_instance<'n>(
        &self,
        name: &'n str,
        member: Option<&str>,
        fields: &[syntax::Expr],
        expected: &Type,
    ) -> Result<Cow<'n, str>, Error> {
        if let Type::Struct(_, instance) | Type::Variant(_, instance) = expected
            && self.globals.instances.instance_of(instance, name)
        {
            return Ok(Cow::Owned(instance.clone()));
        }
        self.instance(name, TemplateUse::Data(member), fields)
    }

    /// A parameter of control type called in an expression: it is an
    /// operation, and occurs only in a decision ([W14]).
    fn applied_control<T>(&self, name: &str) -> Result<T, Error> {
        fail(
            self.line,
            "W14",
            format!("`{name}` is a parameter of control type, and is called only by a decision"),
        )
    }

    /// `x(ē)`, a call of the parameter `x` of function type ([W14], [C1]):
    /// its arguments are those of a function with its parameter types
    /// ([W5a]).
    fn apply(
        &self,
        name: &str,
        var: VarRef,
        callable: &Callable,
        arguments: &[syntax::Expr],
        expected: &Type,
    ) -> Result<Expr, Error> {
        let CallableResult::Function(result) = &callable.result else {
            return self.applied_control(name);
        };
        if result != expected {
            return self.error(format!(
                "`{name}` yields {result}, and {expected} is expected"
            ));
        }
        if callable.parameters.len() != arguments.len() {
            return self.error(format!(
                "`{name}` takes {} arguments, and {} are given",
                callable.parameters.len(),
                arguments.len()
            ));
        }
        let mut built = Vec::with_capacity(arguments.len());
        for (argument, ty) in arguments.iter().zip(&callable.parameters) {
            built.push(self.function_argument(name, argument, ty)?);
        }
        Ok(Expr::Apply(var, built, result.clone()))
    }

    fn function(&self, name: &str) -> Result<FunctionId, Error> {
        match self.globals.function_ids.get(name) {
            Some(id) => Ok(*id),
            None => self.error(format!("`{name}` is not a function")),
        }
    }

    /// The type an expression has by itself, or `None` for one made of
    /// integer literals, `[]` or `∅`, which takes the type its place expects.
    fn kind(&self, expr: &syntax::Expr) -> Result<Option<Type>, Error> {
        Ok(match expr {
            syntax::Expr::Integer(_) | syntax::Expr::Float(_) | syntax::Expr::EmptyMap => None,
            syntax::Expr::Boolean(_) => Some(Type::Bool),
            syntax::Expr::String(_) => Some(Type::String),
            syntax::Expr::Name(name) => match self.local_value(name) {
                Some((_, ty)) => Some(ty.deref_type().clone()),
                None => return self.error(format!("`{name}` is not a name here")),
            },
            syntax::Expr::Old(name) => {
                if self.mode != Mode::ContractCondition {
                    return fail(
                        self.line,
                        "W7",
                        "`old(…)` may only appear in an outcome condition `⇐ φ`",
                    );
                }
                let Some((_, ty)) = self.scope.find_parameter(name) else {
                    return fail(
                        self.line,
                        "W7",
                        format!("`{name}` is not a parameter of this control"),
                    );
                };
                let Type::Ref(BorrowMode::Exclusive, inner) = ty else {
                    return fail(
                        self.line,
                        "W7",
                        format!("`old({name})` requires `{name}` to be an `&~` parameter"),
                    );
                };
                Some(*inner)
            }
            syntax::Expr::Move(inner) => self.kind(inner)?,
            // A range has the type of the vector it is part of ([C1]).
            syntax::Expr::Slice(base, _, _) => self.kind(base)?.map(|ty| ty.unboxed().clone()),
            syntax::Expr::Borrow(mode, inner) => {
                let inner_ty = self.kind(inner)?.ok_or_else(|| Error {
                    line: self.line,
                    clause: "C1",
                    message: "borrowed place has no known type".to_string(),
                })?;
                // A box is lent as the value inside it ([C1]).
                Some(Type::Ref(*mode, Box::new(inner_ty.unboxed().clone())))
            }
            syntax::Expr::Field(base, field) => {
                if let Some(ty) = self.limit(base, field) {
                    return Ok(Some(Type::Int(ty)));
                }
                if let syntax::Expr::Name(vname) = &**base
                    && self.scope.find(vname).is_none()
                {
                    if let Some(&vid) = self.globals.variant_ids.get(vname.as_str()) {
                        return Ok(Some(Type::Variant(vid, vname.clone())));
                    }
                    if self
                        .globals
                        .instances
                        .generic_at(vname, TemplateUse::Data(None))
                    {
                        // `V.c` of a generic variant: its place gives the
                        // instance ([U24]).
                        return Ok(None);
                    }
                }
                let Some(base_ty) = self.kind(base)? else {
                    return Ok(None);
                };
                let Type::Struct(sid, sname) = base_ty.deref_type().unboxed() else {
                    return self.error(format!("cannot read field `{field}` on `{base_ty}`"));
                };
                let Some(f) = self.globals.structs[*sid]
                    .fields
                    .iter()
                    .find(|f| f.name == *field)
                else {
                    return self.error(format!("struct `{sname}` has no field `{field}`"));
                };
                Some(f.ty.deref_type().clone())
            }
            syntax::Expr::Index(base, _) => {
                let Some(base_ty) = self.kind(base)? else {
                    return Ok(None);
                };
                let Type::Vector(elem_ty) = base_ty.deref_type().unboxed() else {
                    return self.error(format!("cannot index value of type `{base_ty}`"));
                };
                Some((**elem_ty).clone())
            }
            syntax::Expr::Struct(name, fields) => {
                let name = self.instance(name, TemplateUse::Data(None), fields)?;
                let Some(&id) = self.globals.struct_ids.get(&*name) else {
                    return self.error(format!("`{name}` is not a struct type"));
                };
                Some(Type::Struct(id, name.into_owned()))
            }
            syntax::Expr::Variant(vname, cname, fields) => {
                let vname = self.instance(vname, TemplateUse::Data(Some(cname)), fields)?;
                let Some(&id) = self.globals.variant_ids.get(&*vname) else {
                    return self.error(format!("`{vname}` is not a variant type"));
                };
                Some(Type::Variant(id, vname.into_owned()))
            }
            syntax::Expr::Vector(items) => {
                let mut elem_ty: Option<Type> = None;
                for item in items {
                    if let Some(t) = self.kind(item)? {
                        if let Some(prev) = &elem_ty
                            && *prev != t
                        {
                            return self.error(format!(
                                "vector elements have conflicting types {prev} and {t}"
                            ));
                        }
                        elem_ty = Some(t);
                    }
                }
                elem_ty.map(|t| Type::Vector(Box::new(t)))
            }
            syntax::Expr::Len(_) => Some(Type::Int(IntType::Usize)),
            syntax::Expr::Clone(place) => self.kind(place)?.map(|t| t.deref_type().clone()),
            syntax::Expr::Box(inner) => self
                .kind(inner)?
                .map(|t| Type::Box(Box::new(t.deref_type().clone()))),
            syntax::Expr::Unary(syntax::Unary::Not, _) => Some(Type::Bool),
            syntax::Expr::Unary(syntax::Unary::Negate, operand) => self.kind(operand)?,
            syntax::Expr::Binary(operator, left, right) => {
                if operator.level() <= 3 {
                    return Ok(Some(Type::Bool));
                }
                match (self.kind(left)?, self.kind(right)?) {
                    (Some(a), Some(b)) if a != b => {
                        return self.error(format!(
                            "the operands of `{}` have the types {a} and {b}",
                            operator.glyph()
                        ));
                    }
                    (Some(a), _) | (_, Some(a)) => Some(a),
                    (None, None) => None,
                }
            }
            syntax::Expr::Cond(_, _, chosen, other) => {
                match (self.kind(chosen)?, self.kind(other)?) {
                    (Some(a), Some(b)) if a != b => {
                        return self.error(format!(
                            "the branches of a conditional have the types {a} and {b}"
                        ));
                    }
                    (Some(a), _) | (_, Some(a)) => Some(a),
                    (None, None) => None,
                }
            }
            syntax::Expr::Call(name, _) if name == "$text_join" => Some(Type::String),
            syntax::Expr::Call(name, arguments) => {
                if let Some((_, Type::Callable(callable))) = self.scope.find(name) {
                    return match &callable.result {
                        CallableResult::Function(result) => Ok(Some(result.clone())),
                        CallableResult::Control(_) => self.applied_control(name),
                    };
                }
                if name == "is_scalar_boundary"
                    && !self.globals.function_ids.contains_key(name.as_str())
                {
                    return Ok(Some(Type::Bool));
                }
                if self.is_byte_view(name) {
                    return Ok(Some(Type::Vector(Box::new(Type::Int(IntType::U8)))));
                }
                // [C1]: `cell(e)` is a cell of what `e` is, and `open(p)`
                // and `contents(e)` are what the cell holds.
                if let [inner] = arguments.as_slice() {
                    if self.is_cell_form(name, "cell") {
                        // A literal for the contents has the type that it
                        // has where nothing is expected of it.
                        let contents = match self.kind(inner)? {
                            Some(ty) => ty.deref_type().clone(),
                            None => self.infer(inner)?.ty(),
                        };
                        return Ok(Some(Type::Cell(Box::new(contents))));
                    }
                    if self.is_cell_form(name, "open") || self.is_cell_form(name, "contents") {
                        return Ok(match self.kind(inner)?.as_ref().map(Type::unboxed) {
                            Some(Type::Cell(contents)) => Some((**contents).clone()),
                            _ => None,
                        });
                    }
                }
                if name == syntax::TRIM_METHOD
                    || (name == "trim" && !self.globals.function_ids.contains_key(name.as_str()))
                {
                    return Ok(Some(Type::String));
                }
                if let Some(target) = self.conversion(name) {
                    return Ok(Some(Type::Int(target)));
                }
                if let Some(target) = self.float_conversion(name) {
                    return Ok(Some(Type::Float(target)));
                }
                let name = self.instance(name, TemplateUse::Call, arguments)?;
                Some(self.globals.function_types[self.function(&name)?].1.clone())
            }
            syntax::Expr::TasksEmpty(_) => {
                return fail(
                    self.line,
                    "W11",
                    "`tasks⟨f⟩()` may only initialize a `~x : tasks⟨f⟩` local",
                );
            }
            syntax::Expr::Count(_) => Some(Type::Int(IntType::Usize)),
            syntax::Expr::Lambda(_, _) => return self.misplaced_lambda(),
        })
    }

    /// A lambda written anywhere but as the operand for a callable
    /// parameter ([W15]).
    fn misplaced_lambda<T>(&self) -> Result<T, Error> {
        fail(
            self.line,
            "W15",
            "a lambda is written only as the operand for a parameter of function type",
        )
    }

    /// Like `kind`, but preserves borrow types on names and view fields for `□` ([W8], [W9]).
    fn leave_kind(&self, expr: &syntax::Expr) -> Result<Option<Type>, Error> {
        match expr {
            syntax::Expr::Name(name) => match self.local_value(name) {
                Some((_, ty)) => Ok(Some(ty)),
                None => self.error(format!("`{name}` is not a name here")),
            },
            syntax::Expr::Field(base, field) => {
                if let Some(ty) = self.limit(base, field) {
                    return Ok(Some(Type::Int(ty)));
                }
                if let syntax::Expr::Name(vname) = &**base
                    && self.scope.find(vname).is_none()
                    && let Some(&vid) = self.globals.variant_ids.get(vname.as_str())
                {
                    return Ok(Some(Type::Variant(vid, vname.clone())));
                }
                let Some(base_ty) = self.kind(base)? else {
                    return Ok(None);
                };
                let Type::Struct(sid, sname) = base_ty.deref_type().unboxed() else {
                    return self.error(format!("cannot read field `{field}` on `{base_ty}`"));
                };
                let Some(f) = self.globals.structs[*sid]
                    .fields
                    .iter()
                    .find(|f| f.name == *field)
                else {
                    return self.error(format!("struct `{sname}` has no field `{field}`"));
                };
                Ok(Some(f.ty.clone()))
            }
            _ => self.kind(expr),
        }
    }

    fn infer(&self, expr: &syntax::Expr) -> Result<Expr, Error> {
        let ty = match self.kind(expr)? {
            Some(ty) => ty,
            None => match expr {
                syntax::Expr::EmptyMap => {
                    return self.error("`∅` needs a map type annotation");
                }
                syntax::Expr::Vector(items) if items.is_empty() => {
                    return self.error("`[]` needs a vector type annotation");
                }
                syntax::Expr::Vector(items) => {
                    let element = if items.iter().any(float_literal) {
                        Type::Float(FloatType::F64)
                    } else {
                        DEFAULT_INTEGER
                    };
                    Type::Vector(Box::new(element))
                }
                _ => literal_default(expr),
            },
        };
        self.build(expr, &ty)
    }

    fn literal(&self, value: Int, expected: &Type) -> Result<Expr, Error> {
        let Type::Int(ty) = expected else {
            return self.error(format!(
                "the integer {value} stands where {expected} is expected"
            ));
        };
        if self.mode == Mode::Expression {
            let (least, greatest) = ty.literal_bounds();
            if value < least || value > greatest {
                return self.error(format!(
                    "{value} is not a value of {} on every target",
                    ty.name()
                ));
            }
        }
        Ok(Expr::Integer(value, *ty))
    }

    /// A float literal where `expected` is asked for ([C1], [E-Float]): the
    /// value of that float type nearest to it, which must be finite.
    fn float(&self, text: &str, expected: &Type) -> Result<Expr, Error> {
        let Type::Float(ty) = expected else {
            return self.error(format!(
                "the float {text} stands where {expected} is expected"
            ));
        };
        match ty.literal(text) {
            Some(value) => Ok(Expr::Float(value, *ty)),
            None => self.error(format!("{text} is not a finite value of {}", ty.name())),
        }
    }

    fn integer_type(&self, expected: &Type, what: &str) -> Result<IntType, Error> {
        match expected {
            Type::Int(ty) => Ok(*ty),
            other => self.error(format!("{what} stands where {other} is expected")),
        }
    }

    fn resolve_place(&self, expr: &syntax::Expr) -> Result<(Place, bool), Error> {
        match expr {
            syntax::Expr::Name(name) => {
                let Some((VarRef::Local(var), ty)) = self.local_value(name) else {
                    return self.error(format!("`{name}` is not a place here"));
                };
                if matches!(ty, Type::Tasks(_, _)) {
                    return fail(
                        self.line,
                        "W11",
                        format!("task set `{name}` cannot be lent or assigned"),
                    );
                }
                let through_exc = matches!(ty, Type::Ref(BorrowMode::Exclusive, _));
                let val_ty = ty.deref_type().clone();
                Ok((
                    Place {
                        root: var,
                        root_ty: ty,
                        steps: Vec::new(),
                        ty: val_ty,
                    },
                    through_exc,
                ))
            }
            syntax::Expr::Field(base, field_name) => {
                let (place, through_exc) = self.resolve_place(base)?;
                self.field_step(place, through_exc, field_name)
            }
            syntax::Expr::Index(base, idx_expr) => {
                let (place, through_exc) = self.resolve_place(base)?;
                self.index_step(place, through_exc, idx_expr)
            }
            _ => self.error("expected a place (`x`, `p.f` or `p[i]`)"),
        }
    }

    /// A place that is lent: a box is lent as the value inside it ([C1]).
    fn lent_place(&self, expr: &syntax::Expr) -> Result<(Place, bool), Error> {
        if let syntax::Expr::Slice(base, from, to) = expr {
            return self.range_place(base, from, to);
        }
        if let syntax::Expr::Call(name, arguments) = expr
            && self.is_byte_view(name)
        {
            return self.bytes_place(arguments);
        }
        if let syntax::Expr::Call(name, arguments) = expr
            && self.is_cell_form(name, "open")
        {
            return self.open_place(arguments);
        }
        let (place, through_exc) = self.resolve_place(expr)?;
        Ok((unbox_place(place), through_exc))
    }

    /// Whether a call of `name` is the form `form` of a cell: `cell(e)`,
    /// `open(p)` or `contents(e)` ([E-Cell], [E-Open]). It is read so only
    /// where no function of that name is declared and no callable
    /// parameter has it, as `bytes(p)` is.
    fn is_cell_form(&self, name: &str, form: &str) -> bool {
        name == form
            && !self.globals.function_ids.contains_key(name)
            && !self.globals.instances.generic_at(name, TemplateUse::Call)
            && !matches!(self.scope.find(name), Some((_, Type::Callable(_))))
    }

    /// The place of an opening `&~open(p)`: the contents of the cell `p`
    /// ([E-Open], [C1]). The cell is read, through a shared borrow as well
    /// as any other way, and its contents are a mutable place whatever the
    /// cell is reached through: the answer says so as it does of a place
    /// that passes through an exclusive borrow.
    fn open_place(&self, arguments: &[syntax::Expr]) -> Result<(Place, bool), Error> {
        let [cell] = arguments else {
            return self.error("`open` takes one place, a cell");
        };
        let (place, _) = self.resolve_place(cell)?;
        let mut place = unbox_place(place);
        let Type::Cell(contents) = &place.ty else {
            return self.error(format!(
                "`open` takes a cell, and this place has the type {}",
                place.ty
            ));
        };
        let contents = (**contents).clone();
        place.steps.push(PlaceStep::Open(contents.clone()));
        place.ty = contents;
        Ok((unbox_place(place), true))
    }

    /// [C1]: the contents of a cell end the place of an opening
    /// `&~open(p)`, an exclusive borrow, and are part of no other place.
    fn refuse_shared_opening(&self, place: &Place) -> Result<(), Error> {
        if is_opening(place) {
            return self.error(
                "a cell is opened by an exclusive borrow, `&~open(p)`, and its contents stand nowhere else",
            );
        }
        Ok(())
    }

    /// The place of a slice `&p[e₁..e₂]`: the range of the elements of the
    /// vector `p` between its bounds ([E-Slice], [C1]). It keeps the type of
    /// the vector, so that the slice has the type of a shared borrow of one.
    fn range_place(
        &self,
        base: &syntax::Expr,
        from: &syntax::Expr,
        to: &syntax::Expr,
    ) -> Result<(Place, bool), Error> {
        let (place, through_exc) = self.resolve_place(base)?;
        let mut place = unbox_place(place);
        if !matches!(place.ty, Type::Vector(_) | Type::String) {
            return self.error(format!(
                "a slice is taken of a vector or string, and this place has the type {}",
                place.ty
            ));
        }
        let usize_ty = Type::Int(IntType::Usize);
        let from = self.build(from, &usize_ty)?;
        let to = self.build(to, &usize_ty)?;
        place
            .steps
            .push(PlaceStep::Range(from, to, place.ty.clone()));
        Ok((place, through_exc))
    }

    /// `cell(e)`, a cell with the value of `e` for its contents, or
    /// `contents(e)`, the contents of the cell `e`; either consumes its
    /// operand ([E-Cell], [C1]). A formula builds and takes apart no cell:
    /// what a cell holds is known only through an opening ([B6]).
    fn cell_form(
        &self,
        name: &str,
        arguments: &[syntax::Expr],
        expected: &Type,
    ) -> Result<Expr, Error> {
        let [operand] = arguments else {
            return self.error(format!("`{name}` takes one value"));
        };
        if self.mode != Mode::Expression {
            return self.error(format!(
                "`{name}(…)` stands in no formula: what a cell holds is read through an opening"
            ));
        }
        if name == "cell" {
            let Type::Cell(contents) = expected else {
                return self.error(format!("`cell(…)` stands where {expected} is expected"));
            };
            self.holds_no_borrow(contents, "a cell")?;
            let built = self.build(operand, contents)?;
            return Ok(Expr::Cell(Box::new(built), expected.clone()));
        }
        if matches!(expected, Type::Ref(..) | Type::Callable(_)) {
            return self.error(format!("`contents(…)` stands where {expected} is expected"));
        }
        // [W5a], [W15]: a function and a lambda read what they are given
        // and keep nothing, and `contents(e)` consumes a cell.
        if !self.scope.is_a_body() {
            return fail(
                self.line,
                "W5a",
                "`contents(…)` consumes a cell, and stands in the body of a control: a function reads its arguments",
            );
        }
        let built = self.build(operand, &Type::Cell(Box::new(expected.clone())))?;
        Ok(Expr::Contents(Box::new(built), expected.clone()))
    }

    /// Whether a call of `name` is the byte view `bytes(p)` ([E-Bytes]): it
    /// is read so only where no function `bytes` is declared, a generic one
    /// neither, and no callable parameter has the name.
    fn is_byte_view(&self, name: &str) -> bool {
        name == "bytes"
            && !self.globals.function_ids.contains_key(name)
            && !self.globals.instances.generic_at(name, TemplateUse::Call)
            && !matches!(self.scope.find(name), Some((_, Type::Callable(_))))
    }

    /// The place of a byte view `&bytes(p)`: the text `p` read as its UTF-8
    /// bytes, a place of the type `[u8]` ([E-Bytes], [C1]).
    fn bytes_place(&self, arguments: &[syntax::Expr]) -> Result<(Place, bool), Error> {
        let [text] = arguments else {
            return self.error("`bytes` takes one place, a text");
        };
        let (place, through_exc) = self.resolve_place(text)?;
        let mut place = unbox_place(place);
        if place.ty != Type::String {
            return self.error(format!(
                "`bytes` takes a text, and this place has the type {}",
                place.ty
            ));
        }
        place.steps.push(PlaceStep::Bytes);
        place.ty = Type::Vector(Box::new(Type::Int(IntType::U8)));
        Ok((place, through_exc))
    }

    /// [C1]: a range ends the place of a shared borrow, a slice, and is
    /// part of no other place; an exclusive slice is not in this step. The
    /// bytes of a text end the place of a byte view in the same way.
    fn refuse_range(&self, place: &Place, mode: BorrowMode) -> Result<(), Error> {
        if is_range(place) {
            let what = match mode {
                BorrowMode::Shared => "a range stands only in a slice `&p[e₁..e₂]`",
                BorrowMode::Exclusive => "a slice is a shared borrow: `&~p[e₁..e₂]` is refused",
            };
            return self.error(what);
        }
        if is_bytes(place) {
            let what = match mode {
                BorrowMode::Shared => "the bytes of a text stand only in a byte view `&bytes(p)`",
                BorrowMode::Exclusive => "a byte view is a shared borrow: `&~bytes(p)` is refused",
            };
            return self.error(what);
        }
        if mode == BorrowMode::Shared {
            self.refuse_shared_opening(place)?;
        }
        Ok(())
    }

    /// The place that an assignment writes ([E-Assign]), its index
    /// expressions read from the tree itself, by whose text a use of a
    /// generic declaration in them is known ([U24]).
    fn resolve_target(&self, target: &syntax::Place) -> Result<(Place, bool), Error> {
        let mut resolved = self.resolve_place(&syntax::Expr::Name(target.root.clone()))?;
        for step in &target.steps {
            let (place, through_exc) = resolved;
            resolved = match step {
                syntax::PlaceStep::Field(field_name) => {
                    self.field_step(place, through_exc, field_name)?
                }
                syntax::PlaceStep::Index(idx_expr) => {
                    self.index_step(place, through_exc, idx_expr)?
                }
            };
        }
        Ok(resolved)
    }

    /// The field `field_name` of `place` ([E-Field]).
    fn field_step(
        &self,
        mut place: Place,
        through_exc: bool,
        field_name: &str,
    ) -> Result<(Place, bool), Error> {
        {
            place = unbox_place(place);
            let Type::Struct(sid, sname) = &place.ty else {
                return self.error(format!(
                    "cannot access field `{field_name}` on `{}`",
                    place.ty
                ));
            };
            let sid = *sid;
            let Some((fidx, field)) = self.globals.structs[sid]
                .fields
                .iter()
                .enumerate()
                .find(|(_, f)| f.name == *field_name)
            else {
                return self.error(format!("struct `{sname}` has no field `{field_name}`"));
            };
            let fty = field.ty.clone();
            let next_exc = match &fty {
                Type::Ref(BorrowMode::Exclusive, _) => true,
                Type::Ref(BorrowMode::Shared, _) => false,
                _ => through_exc,
            };
            let val_ty = fty.deref_type().clone();
            place.steps.push(PlaceStep::Field(sid, fidx, fty));
            place.ty = val_ty;
            Ok((place, next_exc))
        }
    }

    /// The element at `idx_expr` of `place` ([E-Index]).
    fn index_step(
        &self,
        mut place: Place,
        through_exc: bool,
        idx_expr: &syntax::Expr,
    ) -> Result<(Place, bool), Error> {
        place = unbox_place(place);
        let Type::Vector(elem_ty) = &place.ty else {
            return self.error(format!("cannot index value of type `{}`", place.ty));
        };
        let elem_ty = (**elem_ty).clone();
        let idx = self.build(idx_expr, &Type::Int(IntType::Usize))?;
        place.steps.push(PlaceStep::Index(idx, elem_ty.clone()));
        place.ty = elem_ty;
        Ok((place, through_exc))
    }

    /// An operand for a slot of borrow type: a parameter of a control, a
    /// payload field, a loop parameter, a field of a view, or a bind whose
    /// written type is a borrow type. It is `&p` or `&~p` in the mode of
    /// the slot, or a name or a field of a view that has the type of the
    /// slot and stands for the borrow itself ([C1], [W8]). An expression of
    /// the type that the borrow refers to is not one: the surface binds it
    /// to a hidden name first ([U11]).
    fn borrow_operand(
        &self,
        expr: &syntax::Expr,
        expected: &Type,
        exp_mode: BorrowMode,
        exp_inner: &Type,
    ) -> Result<Expr, Error> {
        let sign = match exp_mode {
            BorrowMode::Shared => "&",
            BorrowMode::Exclusive => "&~",
        };
        match expr {
            syntax::Expr::Borrow(mode, inner) => {
                if *mode != exp_mode {
                    return self.error(format!(
                        "expected {expected}, found {} borrow",
                        match mode {
                            BorrowMode::Shared => "shared",
                            BorrowMode::Exclusive => "exclusive",
                        }
                    ));
                }
                let (place, through_exc) = self.lent_place(inner)?;
                if *mode == BorrowMode::Exclusive {
                    self.refuse_range(&place, *mode)?;
                } else {
                    self.refuse_shared_opening(&place)?;
                }
                if *mode == BorrowMode::Exclusive
                    && !self.scope.is_mutable(place.root)
                    && !through_exc
                {
                    return self.error("cannot take an exclusive borrow of an immutable place");
                }
                if place.ty != *exp_inner {
                    return self.error(format!(
                        "borrowed place has type {}, and {} is expected",
                        place.ty, exp_inner
                    ));
                }
                Ok(Expr::Borrow(*mode, place, expected.clone()))
            }
            // A name of exclusive borrow type that stands here is moved
            // ([W8]), and may carry the move mark, which says so; a name of
            // shared borrow type is read, and a mark on it is refused.
            syntax::Expr::Move(inner)
                if exp_mode == BorrowMode::Exclusive
                    && matches!(**inner, syntax::Expr::Name(_)) =>
            {
                self.borrow_operand(inner, expected, exp_mode, exp_inner)
            }
            syntax::Expr::Name(name) => match self.local_value(name) {
                Some((var, var_ty)) if var_ty == *expected => Ok(Expr::Var(var, var_ty)),
                Some((_, var_ty)) => self.error(format!(
                    "`{name}` has the type {var_ty}, and a slot of type {expected} takes `{sign}p` or a name of that type"
                )),
                None => self.error(format!("`{name}` is not a name here")),
            },
            syntax::Expr::Field(base, field) => {
                if let Ok(base_expr) = self.infer(base)
                    && let Type::Struct(sid, _) = base_expr.ty().deref_type().clone()
                    && let Some((fidx, fdef)) = self.globals.structs[sid]
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, f)| f.name == *field)
                    && fdef.ty == *expected
                {
                    return Ok(Expr::Field(
                        Box::new(base_expr),
                        sid,
                        fidx,
                        expected.clone(),
                    ));
                }
                self.error(format!(
                    "a slot of type {expected} takes `{sign}p` or a name of that type"
                ))
            }
            _ => self.error(format!(
                "a slot of type {expected} takes `{sign}p` or a name of that type"
            )),
        }
    }

    /// An argument of a function. For a parameter of borrow type it is a
    /// place, which the function reads where it is: no borrow is written
    /// and none is made ([W5a], [E-Fn]). A formula has terms instead.
    fn function_argument(
        &self,
        function: &str,
        argument: &syntax::Expr,
        ty: &Type,
    ) -> Result<Expr, Error> {
        let Type::Ref(_, inner) = ty else {
            return self.build(argument, ty);
        };
        if self.mode != Mode::Expression {
            return self.build(argument, ty);
        }
        if matches!(argument, syntax::Expr::Borrow(_, _)) {
            return self.error(format!(
                "the argument of `{function}` for a borrow parameter is a place, read where it is: no borrow is written"
            ));
        }
        // [W5a] The argument can be rooted in a parameter of
        // a function or lambda. These names denote values in the
        // signature environment, without local slots to lend.
        // Require a place before reading it, just as for a local.
        let mut root = argument;
        while let syntax::Expr::Field(base, _) | syntax::Expr::Index(base, _) = root {
            root = base;
        }
        if let syntax::Expr::Name(head) = root
            && matches!(self.scope.find(head), Some((VarRef::Parameter(_), _)))
        {
            return self.read_in_place(argument, ty);
        }
        let Ok((place, _)) = self.lent_place(argument) else {
            return self.error(format!(
                "the argument of `{function}` for a parameter of type {ty} is a place"
            ));
        };
        self.refuse_range(&place, BorrowMode::Shared)?;
        if place.ty != **inner {
            return self.error(format!(
                "the argument of `{function}` has the type {}, and {inner} is expected",
                place.ty
            ));
        }
        self.read_in_place(argument, ty)
    }

    /// What stands for a parameter of borrow type where nothing is lent: a
    /// term of a formula, or the place that a function reads where it is.
    fn read_in_place(&self, expr: &syntax::Expr, expected: &Type) -> Result<Expr, Error> {
        let Type::Ref(exp_mode, exp_inner) = expected else {
            return self.build(expr, expected);
        };
        match expr {
            syntax::Expr::Borrow(mode, inner) => {
                if mode != exp_mode {
                    return self.error(format!(
                        "expected {expected}, found {} borrow",
                        match mode {
                            BorrowMode::Shared => "shared",
                            BorrowMode::Exclusive => "exclusive",
                        }
                    ));
                }
                let (place, through_exc) = self.lent_place(inner)?;
                if *mode == BorrowMode::Exclusive {
                    self.refuse_range(&place, *mode)?;
                } else {
                    self.refuse_shared_opening(&place)?;
                }
                if *mode == BorrowMode::Exclusive
                    && !self.scope.is_mutable(place.root)
                    && !through_exc
                {
                    return self.error("cannot take an exclusive borrow of an immutable place");
                }
                if place.ty != **exp_inner {
                    return self.error(format!(
                        "borrowed place has type {}, and {} is expected",
                        place.ty, exp_inner
                    ));
                }
                return Ok(Expr::Borrow(*mode, place, expected.clone()));
            }
            syntax::Expr::Name(name) => {
                if let Some((var, var_ty)) = self.local_value(name) {
                    if var_ty == *expected {
                        return Ok(Expr::Var(var, var_ty));
                    }
                    if *exp_mode == BorrowMode::Shared
                        && (var_ty == Type::Ref(BorrowMode::Exclusive, exp_inner.clone())
                            || var_ty == **exp_inner)
                    {
                        return match var {
                            VarRef::Local(id) => Ok(Expr::Borrow(
                                BorrowMode::Shared,
                                Place {
                                    root: id,
                                    root_ty: var_ty,
                                    steps: Vec::new(),
                                    ty: (**exp_inner).clone(),
                                },
                                expected.clone(),
                            )),
                            _ => Ok(Expr::Var(var, (**exp_inner).clone())),
                        };
                    }
                }
            }
            syntax::Expr::Field(base, field) => {
                if let Ok(base_expr) = self.infer(base)
                    && let Type::Struct(sid, _) = base_expr.ty().deref_type().clone()
                    && let Some((fidx, fdef)) = self.globals.structs[sid]
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, f)| f.name == *field)
                {
                    if fdef.ty == *expected {
                        return Ok(Expr::Field(
                            Box::new(base_expr),
                            sid,
                            fidx,
                            expected.clone(),
                        ));
                    }
                    if *exp_mode == BorrowMode::Shared && fdef.ty.deref_type() == &**exp_inner {
                        if let Ok((place, _)) = self.resolve_place(expr) {
                            return Ok(Expr::Borrow(BorrowMode::Shared, place, expected.clone()));
                        }
                        return Ok(Expr::Field(
                            Box::new(base_expr),
                            sid,
                            fidx,
                            (**exp_inner).clone(),
                        ));
                    }
                }
                if *exp_mode == BorrowMode::Shared {
                    return self.build(expr, exp_inner);
                }
            }
            _ if *exp_mode == BorrowMode::Shared => {
                // For `&τ` parameters in surface calls or functions ([W5a], [U11]),
                // allow reading an expression of type `τ` in place.
                return self.build(expr, exp_inner);
            }
            _ => {}
        }
        self.error(format!("expected {expected}"))
    }

    /// The integer type to which the call `name(…)` converts its operand,
    /// where `name` is an integer type and no function of that name is
    /// declared ([E-Convert]).
    fn conversion(&self, name: &str) -> Option<IntType> {
        if self.globals.function_ids.contains_key(name) {
            return None;
        }
        IntType::from_name(name)
    }

    /// `τ(e)` where `expected` is asked for ([E-Convert], [C1]): `e` is an
    /// integer of its own type, or a literal of `τ` where it has none.
    fn convert(
        &self,
        target: IntType,
        arguments: &[syntax::Expr],
        expected: &Type,
    ) -> Result<Expr, Error> {
        let name = target.name();
        if *expected != Type::Int(target) {
            return self.error(format!(
                "`{name}(…)` yields {name}, and {expected} is expected"
            ));
        }
        if arguments.len() != 1 {
            return self.error(format!(
                "a conversion to {name} takes 1 operand, and {} are given",
                arguments.len()
            ));
        }
        let source = match self.kind(&arguments[0])? {
            None => Type::Int(target),
            Some(ty) => match ty.deref_type() {
                Type::Int(source) => Type::Int(*source),
                Type::Float(_) => {
                    return self.error(format!(
                        "a float becomes {name} only as the operation of a decision, `Δ {name}(…)`"
                    ));
                }
                other => {
                    return self.error(format!(
                        "a conversion to {name} takes an integer, and its operand is {other}"
                    ));
                }
            },
        };
        let operand = self.build(&arguments[0], &source)?;
        Ok(Expr::Convert(Box::new(operand), target))
    }

    /// The float type to which the call `name(…)` converts its operand,
    /// where `name` is a float type and no function of that name is declared
    /// ([E-Float]).
    fn float_conversion(&self, name: &str) -> Option<FloatType> {
        if self.globals.function_ids.contains_key(name) {
            return None;
        }
        FloatType::from_name(name)
    }

    /// `τ(e)` for a float type `τ` ([E-Float], [C1]): `e` is an integer or a
    /// float of its own type; a float literal there is one of `τ`.
    fn to_float(
        &self,
        target: FloatType,
        arguments: &[syntax::Expr],
        expected: &Type,
    ) -> Result<Expr, Error> {
        let name = target.name();
        if *expected != Type::Float(target) {
            return self.error(format!(
                "`{name}(…)` yields {name}, and {expected} is expected"
            ));
        }
        if arguments.len() != 1 {
            return self.error(format!(
                "a conversion to {name} takes 1 operand, and {} are given",
                arguments.len()
            ));
        }
        let source = match self.kind(&arguments[0])? {
            None if float_literal(&arguments[0]) => Type::Float(target),
            None => DEFAULT_INTEGER,
            Some(ty) => match ty.deref_type() {
                Type::Int(source) => Type::Int(*source),
                Type::Float(source) => Type::Float(*source),
                other => {
                    return self.error(format!(
                        "a conversion to {name} takes an integer or a float, and its operand is {other}"
                    ));
                }
            },
        };
        let operand = self.build(&arguments[0], &source)?;
        Ok(Expr::ToFloat(Box::new(operand), target))
    }

    /// The type whose limit `τ.min` or `τ.max` is, where `τ` is an integer
    /// type and no name in scope ([E-Limit]).
    fn limit(&self, base: &syntax::Expr, field: &str) -> Option<IntType> {
        let syntax::Expr::Name(name) = base else {
            return None;
        };
        if !matches!(field, "min" | "max") || self.scope.find(name).is_some() {
            return None;
        }
        IntType::from_name(name)
    }

    /// `V.c {ē}`, or `V.c` written as a field of the variant's name, where
    /// `expected` is asked for ([E-Build]). `vname` is the tree's own text,
    /// by which a use of a generic variant is known ([U24]).
    fn build_variant(
        &self,
        vname: &str,
        cname: &str,
        fields: &[syntax::Expr],
        expected: &Type,
    ) -> Result<Expr, Error> {
        let vname = &*self.data_instance(vname, Some(cname), fields, expected)?;
        let Some(&vid) = self.globals.variant_ids.get(vname) else {
            return self.error(format!("`{vname}` is not a variant type"));
        };
        let vdef = &self.globals.variants[vid];
        let v_ty = Type::Variant(vid, vname.to_string());
        if v_ty != *expected {
            return self.error(format!(
                "`{vname}.{cname}` has type {v_ty}, and {expected} is expected"
            ));
        }
        let Some((cidx, cdef)) = vdef
            .constructors
            .iter()
            .enumerate()
            .find(|(_, c)| c.name == *cname)
        else {
            return self.error(format!("variant `{vname}` has no constructor `{cname}`"));
        };
        if fields.len() != cdef.fields.len() {
            return self.error(format!(
                "constructor `{vname}.{cname}` has {} fields, and {} are given",
                cdef.fields.len(),
                fields.len()
            ));
        }
        let mut built = Vec::with_capacity(fields.len());
        for (expr, fdef) in fields.iter().zip(&cdef.fields) {
            built.push(self.build(expr, &fdef.ty)?);
        }
        Ok(Expr::Variant(vid, cidx, built, v_ty))
    }

    fn build(&self, expr: &syntax::Expr, expected: &Type) -> Result<Expr, Error> {
        let consumes =
            |name: &str| self.is_cell_form(name, "cell") || self.is_cell_form(name, "contents");
        if marks_a_read(expr, false, &consumes) {
            return fail(
                self.line,
                "O3",
                "a move mark stands on an expression that is read: only what is consumed moves",
            );
        }
        // A slot of borrow type takes `&p` or `&~p`, or a name or a field of
        // a view that has that borrow type ([C1], [W8]). A formula has
        // terms, and reads whatever stands there ([E-Formula]).
        if let Type::Ref(exp_mode, exp_inner) = expected {
            if self.mode == Mode::Expression {
                return self.borrow_operand(expr, expected, *exp_mode, exp_inner);
            }
            return self.read_in_place(expr, expected);
        }

        match expr {
            syntax::Expr::Integer(value) => self.literal(value.clone(), expected),
            syntax::Expr::Float(text) => self.float(text, expected),
            syntax::Expr::Boolean(value) => {
                if *expected != Type::Bool {
                    return self.error(format!("a bool stands where {expected} is expected"));
                }
                Ok(Expr::Boolean(*value))
            }
            syntax::Expr::String(value) => {
                if *expected != Type::String {
                    return self.error(format!("a string stands where {expected} is expected"));
                }
                Ok(Expr::String(value.clone()))
            }
            syntax::Expr::Name(name) => {
                let Some((var, ty)) = self.local_value(name) else {
                    return self.error(format!("`{name}` is not a name here"));
                };
                if matches!(ty, Type::Tasks(_, _)) {
                    return fail(
                        self.line,
                        "W11",
                        format!(
                            "task set `{name}` cannot be used as a value; use `spawn`, `await next`, `cancel` or `count`"
                        ),
                    );
                }
                if matches!(ty, Type::Callable(_)) {
                    return fail(
                        self.line,
                        "W14",
                        format!(
                            "`{name}` has a callable type: it is called, or passed on as the operand for a callable parameter, and is no value"
                        ),
                    );
                }
                // [W8]: A name of borrow type stands for the value it refers to
                // everywhere a value is expected.
                let val_ty = ty.deref_type();
                if val_ty != expected {
                    return self.error(format!(
                        "`{name}` has the type {val_ty}, and {expected} is expected"
                    ));
                }
                Ok(Expr::Var(var, val_ty.clone()))
            }
            syntax::Expr::Old(name) => {
                if self.mode != Mode::ContractCondition {
                    return fail(
                        self.line,
                        "W7",
                        "`old(…)` may only appear in an outcome condition `⇐ φ`",
                    );
                }
                let Some((idx, ty)) = self.scope.find_parameter(name) else {
                    return fail(
                        self.line,
                        "W7",
                        format!("`{name}` is not a parameter of this control"),
                    );
                };
                let Type::Ref(BorrowMode::Exclusive, inner) = ty else {
                    return fail(
                        self.line,
                        "W7",
                        format!("`old({name})` requires `{name}` to be an `&~` parameter"),
                    );
                };
                if *inner != *expected {
                    return self.error(format!(
                        "`old({name})` has the type {inner}, and {expected} is expected"
                    ));
                }
                Ok(Expr::Old(idx, *inner))
            }
            syntax::Expr::Move(inner) => {
                let built = self.build(inner, expected)?;
                Ok(Expr::Move(Box::new(built), expected.clone()))
            }
            syntax::Expr::Borrow(_, _) => {
                self.error(format!("a borrow stands where {expected} is expected"))
            }
            syntax::Expr::Slice(_, _, _) => {
                self.error("a range stands only in a slice `&p[e₁..e₂]`")
            }
            syntax::Expr::Field(base, field) => {
                if let Some(ty) = self.limit(base, field) {
                    if *expected != Type::Int(ty) {
                        return self.error(format!(
                            "`{}.{field}` has type {}, and {expected} is expected",
                            ty.name(),
                            ty.name()
                        ));
                    }
                    let (least, greatest) = ty.bounds(&Int::zero());
                    return Ok(match (ty, field.as_str()) {
                        (IntType::Usize, "max") => Expr::UsizeMax,
                        (_, "min") => Expr::Integer(least, ty),
                        _ => Expr::Integer(greatest, ty),
                    });
                }
                if let syntax::Expr::Name(vname) = &**base
                    && self.scope.find(vname).is_none()
                    && (self.globals.variant_ids.contains_key(vname.as_str())
                        || self
                            .globals
                            .instances
                            .generic_at(vname, TemplateUse::Data(None)))
                {
                    return self.build_variant(vname, field, &[], expected);
                }
                let base_expr = unbox_expr(self.infer(base)?);
                let Type::Struct(sid, sname) = base_expr.ty().deref_type().clone() else {
                    return self.error(format!(
                        "cannot access field `{field}` on `{}`",
                        base_expr.ty()
                    ));
                };
                let Some((fidx, fdef)) = self.globals.structs[sid]
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, f)| f.name == *field)
                else {
                    return self.error(format!("struct `{sname}` has no field `{field}`"));
                };
                if fdef.ty.deref_type() != expected {
                    return self.error(format!(
                        "`{sname}.{field}` has type {}, and {expected} is expected",
                        fdef.ty
                    ));
                }
                Ok(Expr::Field(
                    Box::new(base_expr),
                    sid,
                    fidx,
                    expected.clone(),
                ))
            }
            syntax::Expr::Index(base, idx) => {
                let base_expr = unbox_expr(self.infer(base)?);
                let Type::Vector(elem_ty) = base_expr.ty().deref_type().clone() else {
                    return self.error(format!("cannot index value of type `{}`", base_expr.ty()));
                };
                if *elem_ty != *expected {
                    return self.error(format!(
                        "element has type {elem_ty}, and {expected} is expected"
                    ));
                }
                let idx_expr = self.build(idx, &Type::Int(IntType::Usize))?;
                Ok(Expr::Index(
                    Box::new(base_expr),
                    Box::new(idx_expr),
                    expected.clone(),
                ))
            }
            syntax::Expr::Struct(name, fields) => {
                let name = &*self.data_instance(name, None, fields, expected)?;
                let Some(&sid) = self.globals.struct_ids.get(name) else {
                    return self.error(format!("`{name}` is not a struct type"));
                };
                let st = &self.globals.structs[sid];
                let st_ty = Type::Struct(sid, name.to_string());
                if st_ty != *expected {
                    return self.error(format!(
                        "`{name}` has type {st_ty}, and {expected} is expected"
                    ));
                }
                if fields.len() != st.fields.len() {
                    return self.error(format!(
                        "struct `{name}` has {} fields, and {} are given",
                        st.fields.len(),
                        fields.len()
                    ));
                }
                let mut built = Vec::with_capacity(fields.len());
                for (expr, fdef) in fields.iter().zip(&st.fields) {
                    built.push(self.build(expr, &fdef.ty)?);
                }
                Ok(Expr::Struct(sid, built, st_ty))
            }
            syntax::Expr::Variant(vname, cname, fields) => {
                self.build_variant(vname, cname, fields, expected)
            }
            syntax::Expr::Vector(items) => {
                let Type::Vector(elem_ty) = expected else {
                    return self.error(format!(
                        "a vector literal stands where {expected} is expected"
                    ));
                };
                self.holds_no_borrow(elem_ty, "a vector")?;
                let mut built = Vec::with_capacity(items.len());
                for item in items {
                    built.push(self.build(item, elem_ty)?);
                }
                Ok(Expr::Vector(built, expected.clone()))
            }
            syntax::Expr::EmptyMap => {
                if !matches!(expected, Type::Map(_, _)) {
                    return self.error(format!("`∅` stands where {expected} is expected"));
                }
                Ok(Expr::EmptyMap(expected.clone()))
            }
            syntax::Expr::Len(place) => {
                if *expected != Type::Int(IntType::Usize) {
                    return self
                        .error(format!("`len(…)` yields usize, and {expected} is expected"));
                }
                let built = unbox_expr(self.infer(place)?);
                match built.ty().deref_type() {
                    Type::Vector(_) | Type::String | Type::Map(_, _) => {}
                    other => {
                        return self.error(format!(
                            "`len(…)` applies to vectors, strings and maps, not {other}"
                        ));
                    }
                }
                Ok(Expr::Len(Box::new(built)))
            }
            syntax::Expr::Clone(place) => {
                let built = self.build(place, expected)?;
                if !self.globals.is_clonable(expected) {
                    return self.error(format!("type `{expected}` cannot be cloned"));
                }
                Ok(Expr::Clone(Box::new(built), expected.clone()))
            }
            syntax::Expr::Box(inner) => {
                let Type::Box(inner_ty) = expected else {
                    return self.error(format!("`box(…)` stands where {expected} is expected"));
                };
                self.holds_no_borrow(inner_ty, "a box")?;
                let built = self.build(inner, inner_ty)?;
                Ok(Expr::Box(Box::new(built), expected.clone()))
            }
            syntax::Expr::Unary(syntax::Unary::Not, operand) => {
                if *expected != Type::Bool {
                    return self.error(format!("`¬` stands where {expected} is expected"));
                }
                Ok(Expr::Not(Box::new(self.build(operand, &Type::Bool)?)))
            }
            syntax::Expr::Unary(syntax::Unary::Negate, operand) => {
                if let Type::Float(ty) = expected {
                    let operand = self.build(operand, expected)?;
                    return Ok(Expr::FloatNegate(Box::new(operand), *ty));
                }
                let ty = self.integer_type(expected, "a negation")?;
                if let syntax::Expr::Integer(value) = &**operand {
                    return self.literal(value.negate(), expected);
                }
                Ok(Expr::Negate(Box::new(self.build(operand, expected)?), ty))
            }
            syntax::Expr::Binary(operator, left, right) => {
                self.binary(*operator, left, right, expected)
            }
            syntax::Expr::Cond(choice, condition, chosen, other) => {
                self.conditional(*choice, condition, chosen, other, expected)
            }
            syntax::Expr::Call(name, parts) if name == "$text_join" => {
                if *expected != Type::String {
                    return self.error(format!(
                        "interpolation yields string, and {expected} is expected"
                    ));
                }
                let mut built = Vec::with_capacity(parts.len());
                for part in parts {
                    let part = self.infer(part)?;
                    if !matches!(part.ty(), Type::String | Type::Int(_)) {
                        return self.error(format!(
                            "interpolation reads an integer or a string, found {}",
                            part.ty()
                        ));
                    }
                    built.push(part);
                }
                Ok(Expr::TextJoin(built))
            }
            syntax::Expr::Call(name, arguments) => {
                if let Some((var, Type::Callable(callable))) = self.scope.find(name) {
                    self.globals.instances.local(name);
                    return self.apply(name, var, &callable, arguments, expected);
                }
                if self.is_byte_view(name) {
                    return self.error("the bytes of a text stand only in a byte view `&bytes(p)`");
                }
                if self.is_cell_form(name, "open") {
                    return self.error(
                        "the contents of a cell stand only in an opening `&~open(p)`, an exclusive borrow",
                    );
                }
                if self.is_cell_form(name, "cell") || self.is_cell_form(name, "contents") {
                    return self.cell_form(name, arguments, expected);
                }
                if name == "is_scalar_boundary"
                    && !self.globals.function_ids.contains_key(name.as_str())
                {
                    let [text, index] = arguments.as_slice() else {
                        return self
                            .error("`is_scalar_boundary` takes a string and a byte position");
                    };
                    if *expected != Type::Bool {
                        return self.error(format!(
                            "`is_scalar_boundary` yields bool, and {expected} is expected"
                        ));
                    }
                    return Ok(Expr::ScalarBoundary(
                        Box::new(self.build(text, &Type::String)?),
                        Box::new(self.build(index, &Type::Int(IntType::Usize))?),
                    ));
                }
                if name == syntax::TRIM_METHOD
                    || (name == "trim" && !self.globals.function_ids.contains_key(name.as_str()))
                {
                    if *expected != Type::String {
                        return self
                            .error(format!("`trim` yields string, and {expected} is expected"));
                    }
                    if arguments.len() != 1 {
                        return self.error(format!(
                            "`trim` takes 1 argument, and {} are given",
                            arguments.len()
                        ));
                    }
                    let arg = self.build(&arguments[0], &Type::String)?;
                    return Ok(Expr::Trim(Box::new(arg)));
                }
                if let Some(target) = self.conversion(name) {
                    return self.convert(target, arguments, expected);
                }
                if let Some(target) = self.float_conversion(name) {
                    return self.to_float(target, arguments, expected);
                }
                let name = &*self.instance(name, TemplateUse::Call, arguments)?;
                let id = self.function(name)?;
                let (parameters, result) = &self.globals.function_types[id];
                if result != expected {
                    return self.error(format!(
                        "`{name}` yields {result}, and {expected} is expected"
                    ));
                }
                if parameters.len() != arguments.len() {
                    return self.error(format!(
                        "`{name}` takes {} arguments, and {} are given",
                        parameters.len(),
                        arguments.len()
                    ));
                }
                let mut built = Vec::new();
                for (argument, ty) in arguments.iter().zip(parameters) {
                    built.push(self.function_argument(name, argument, ty)?);
                }
                Ok(Expr::Call(id, built, result.clone()))
            }
            syntax::Expr::TasksEmpty(_) => fail(
                self.line,
                "W11",
                "`tasks⟨f⟩()` may only initialize a `~x : tasks⟨f⟩` local",
            ),
            syntax::Expr::Lambda(_, _) => self.misplaced_lambda(),
            syntax::Expr::Count(set_name) => {
                if *expected != Type::Int(IntType::Usize) {
                    return self.error(format!(
                        "`count({set_name})` yields usize, and {expected} is expected"
                    ));
                }
                let Some((VarRef::Local(vid), ty)) = self.scope.find(set_name) else {
                    return fail(
                        self.line,
                        "TK1",
                        format!("`{set_name}` is not a task set in scope"),
                    );
                };
                if !matches!(ty, Type::Tasks(_, _)) {
                    return fail(
                        self.line,
                        "TK1",
                        format!("`count({set_name})` requires a task set, found {ty}"),
                    );
                }
                Ok(Expr::Count(vid))
            }
        }
    }

    /// `? e₁ → e₂ │ e₃` where `expected` is expected ([C1], [E-Cond]): a
    /// `bool` condition and two branches of the expected type. A conditional
    /// lends nothing, so its type holds no borrow or view; and where its type
    /// is not `copy`, its branches are values built for it, not places, since
    /// a branch is consumed where the conditional is and nothing records
    /// which branch moved its name. A select `‽` evaluates both branches
    /// ([E-Select]), so its type is `copy`: neither branch is consumed for
    /// nothing.
    fn conditional(
        &self,
        choice: Choice,
        condition: &syntax::Expr,
        chosen: &syntax::Expr,
        other: &syntax::Expr,
        expected: &Type,
    ) -> Result<Expr, Error> {
        if self.globals.contains_borrow_or_view(expected) {
            return self.error(format!(
                "a conditional stands where {expected} is expected; a conditional lends nothing"
            ));
        }
        if choice == Choice::Select && self.globals.kind(expected) != Kind::Copy {
            return self.error(format!(
                "a select `‽` stands where {expected} is expected; it evaluates both \
                 branches, so its type is copy"
            ));
        }
        let condition = self.build(condition, &Type::Bool)?;
        let chosen = self.build(chosen, expected)?;
        let other = self.build(other, expected)?;
        if self.mode == Mode::Expression
            && (self.names_or_moves(&chosen, true) || self.names_or_moves(&other, true))
        {
            return self.error(format!(
                "a branch of a conditional of type {expected} names a place or moves a name; \
                 where its type is not copy, its branches are values built for it"
            ));
        }
        Ok(Expr::Cond(
            choice,
            Box::new(condition),
            Box::new(chosen),
            Box::new(other),
            expected.clone(),
        ))
    }

    /// Whether `expr`, consumed where `consumed` says, is a place of a type
    /// that is not `copy` or moves a name ([C1]). A branch of a conditional
    /// is consumed where the conditional is, and no site records which
    /// branch the condition chose, so a branch may do neither; operators,
    /// functions, `len` and `clone` read their operands.
    fn names_or_moves(&self, expr: &Expr, consumed: bool) -> bool {
        match expr {
            Expr::Var(_, ty)
            | Expr::Old(_, ty)
            | Expr::Move(_, ty)
            | Expr::Borrow(_, _, ty)
            | Expr::Field(_, _, _, ty)
            | Expr::Index(_, _, ty)
            | Expr::Unbox(_, ty) => consumed && self.globals.kind(ty) != Kind::Copy,
            Expr::Struct(_, items, _) | Expr::Variant(_, _, items, _) | Expr::Vector(items, _) => {
                items.iter().any(|item| self.names_or_moves(item, true))
            }
            Expr::Box(inner, _) | Expr::Cell(inner, _) | Expr::Contents(inner, _) => {
                self.names_or_moves(inner, true)
            }
            Expr::Cond(_, _, chosen, other, _) => {
                self.names_or_moves(chosen, consumed) || self.names_or_moves(other, consumed)
            }
            _ => false,
        }
    }

    fn binary(
        &self,
        operator: syntax::Binary,
        left: &syntax::Expr,
        right: &syntax::Expr,
        expected: &Type,
    ) -> Result<Expr, Error> {
        use syntax::Binary as B;
        let arithmetic = match operator {
            B::Add => Some(Arithmetic::Add),
            B::Subtract => Some(Arithmetic::Subtract),
            B::Multiply => Some(Arithmetic::Multiply),
            B::Divide => Some(Arithmetic::Divide),
            B::Remainder => Some(Arithmetic::Remainder),
            _ => None,
        };
        let total = match operator {
            B::WrapAdd => Some((Overflow::Wrap, Arithmetic::Add)),
            B::WrapSubtract => Some((Overflow::Wrap, Arithmetic::Subtract)),
            B::WrapMultiply => Some((Overflow::Wrap, Arithmetic::Multiply)),
            B::SatAdd => Some((Overflow::Saturate, Arithmetic::Add)),
            B::SatSubtract => Some((Overflow::Saturate, Arithmetic::Subtract)),
            B::SatMultiply => Some((Overflow::Saturate, Arithmetic::Multiply)),
            _ => None,
        };
        if let Some((overflow, arithmetic)) = total {
            if let Type::Float(ty) = expected {
                return self.error(format!(
                    "`{}` takes integers, and {} is expected",
                    overflow.glyph(arithmetic),
                    ty.name()
                ));
            }
            let ty = self.integer_type(expected, "arithmetic")?;
            return Ok(Expr::Total(
                overflow,
                arithmetic,
                Box::new(self.build(left, expected)?),
                Box::new(self.build(right, expected)?),
                ty,
            ));
        }
        if let Some(arithmetic) = arithmetic {
            if let Type::Float(ty) = expected {
                if arithmetic == Arithmetic::Remainder {
                    return self
                        .error(format!("`%` takes integers, and {} is expected", ty.name()));
                }
                return Ok(Expr::FloatArithmetic(
                    arithmetic,
                    Box::new(self.build(left, expected)?),
                    Box::new(self.build(right, expected)?),
                    *ty,
                ));
            }
            let ty = self.integer_type(expected, "arithmetic")?;
            return Ok(Expr::Arithmetic(
                arithmetic,
                Box::new(self.build(left, expected)?),
                Box::new(self.build(right, expected)?),
                ty,
            ));
        }
        if *expected != Type::Bool {
            return self.error(format!(
                "`{}` yields a bool, and {expected} is expected",
                operator.glyph()
            ));
        }
        match operator {
            B::And | B::Or => {
                let left = Box::new(self.build(left, &Type::Bool)?);
                let right = Box::new(self.build(right, &Type::Bool)?);
                Ok(if operator == B::And {
                    Expr::And(left, right)
                } else {
                    Expr::Or(left, right)
                })
            }
            _ => {
                let operand = match (self.kind(left)?, self.kind(right)?) {
                    (Some(a), Some(b)) if a != b => {
                        return self.error(format!(
                            "the operands of `{}` have the types {a} and {b}",
                            operator.glyph()
                        ));
                    }
                    (Some(a), _) | (_, Some(a)) => a,
                    (None, None) if float_literal(left) || float_literal(right) => {
                        Type::Float(FloatType::F64)
                    }
                    (None, None) => DEFAULT_INTEGER,
                };
                let comparison = match operator {
                    B::Equal => Comparison::Equal,
                    B::NotEqual => Comparison::NotEqual,
                    B::Less => Comparison::Less,
                    B::LessEqual => Comparison::LessEqual,
                    B::Greater => Comparison::Greater,
                    _ => Comparison::GreaterEqual,
                };
                let ordered = !matches!(comparison, Comparison::Equal | Comparison::NotEqual);
                // [E-Float]: floats compare and order as IEEE says, though a
                // value that holds one does not compare whole ([C1]).
                let float = matches!(operand.deref_type().unboxed(), Type::Float(_));
                if ordered {
                    if !matches!(operand, Type::Int(_) | Type::Float(_)) {
                        return self
                            .error(format!("`{}` does not order {operand}s", operator.glyph()));
                    }
                } else if !float && !self.globals.is_comparable(&operand) {
                    return self.error(format!(
                        "`{}` cannot compare values of type {operand}",
                        operator.glyph()
                    ));
                }
                Ok(Expr::Compare(
                    comparison,
                    Box::new(self.build(left, &operand)?),
                    Box::new(self.build(right, &operand)?),
                ))
            }
        }
    }
}

struct PendingLeave {
    /// The body that holds the statement: that of the loop, or `B₁` of a
    /// boundary in it ([E-Boundary]: it may end with any terminator).
    body: BodyId,
    statement: usize,
    alternative: usize,
    kinds: Vec<Option<Type>>,
    payload: Vec<syntax::Expr>,
    /// The operands whose type is known where the statement stands, built
    /// there, where their names are in scope.
    built: Vec<Option<Expr>>,
    line: u32,
}

struct LoopFrame {
    name: String,
    parameters: Vec<VarId>,
    alternatives: Vec<String>,
    arity: Vec<usize>,
    leaves: Vec<PendingLeave>,
}

/// What a frame is the body of, where the rules of a fault boundary ask
/// ([F5], [F6]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The body of a control, of a loop, or of a named boundary.
    Plain,
    /// `B₁` of a lexical boundary.
    Work,
    /// `B₂` of a lexical boundary. The names and the sites around it are not
    /// in scope ([E-Contingency]: it runs with `x̄` and the message).
    Contingency,
}

/// What a builder builds: the body of a control, or one of the two bodies of
/// a named boundary ([F6]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Control,
    NamedWork { is_async: bool },
    NamedContingency,
}

struct Frame {
    body: BodyId,
    names: HashMap<String, VarId>,
    /// Names bound in bodies nested in this one ([W4]).
    nested: HashSet<String>,
    /// The sites a selector of this body may mention so far ([W2]).
    sites: HashMap<String, SiteId>,
    looping: Option<LoopFrame>,
    part: Part,
}

impl Frame {
    fn new(body: BodyId, part: Part) -> Frame {
        Frame {
            body,
            names: HashMap::new(),
            nested: HashSet::new(),
            sites: HashMap::new(),
            looping: None,
            part,
        }
    }
}

struct BoundaryHeader {
    parameters: Vec<Parameter>,
    /// For each parameter, whether it is marked `~` ([W4]).
    mutable: Vec<bool>,
    retains: Vec<usize>,
    is_async: bool,
}

struct Builder<'g, 'a> {
    globals: &'g mut Globals<'a>,
    controls: &'g [Control],
    control_is_external: &'g [bool],
    boundaries: &'g [BoundaryHeader],
    control: Option<ControlId>,
    unit: Unit,
    /// For each control, whether its body holds `terminate n` ([F5]): it is
    /// then an entry control, and nothing invokes it.
    entry_only: &'g [bool],
    /// The parameters of the loops that a `recover` of the contingency names,
    /// while `B₁` of its boundary is built: `B₁` does not mention them ([F5]).
    protected: Vec<VarId>,
    /// A protected parameter that the statement being built mentioned.
    touched: Cell<Option<VarId>>,
    vars: Vec<Var>,
    sites: Vec<Site>,
    bodies: Vec<Body>,
    site_names: HashSet<String>,
    frames: Vec<Frame>,
}

impl Builder<'_, '_> {
    fn in_async_body(&self) -> bool {
        !self.in_contingency()
            && (matches!(self.unit, Unit::NamedWork { is_async: true })
                || self.control.is_some_and(|cid| self.controls[cid].is_async))
    }

    /// The frame of the innermost lexical contingency around this point.
    fn lexical_contingency(&self) -> Option<usize> {
        self.frames
            .iter()
            .rposition(|frame| frame.part == Part::Contingency)
    }

    /// Whether this point is in a contingency, lexical or named.
    fn in_contingency(&self) -> bool {
        self.unit == Unit::NamedContingency || self.lexical_contingency().is_some()
    }

    /// The frames in which a name or a site is looked up, innermost first:
    /// those of a lexical contingency end with its own.
    fn visible(&self) -> impl Iterator<Item = &Frame> {
        let first = self.lexical_contingency().unwrap_or(0);
        self.frames[first..].iter().rev()
    }

    /// The frame of the loop named `name` among `frames`, innermost first.
    fn loop_frame<'f>(frames: impl Iterator<Item = &'f Frame>, name: &str) -> Option<&'f Frame> {
        let mut frames = frames;
        frames.find(|frame| {
            frame
                .looping
                .as_ref()
                .is_some_and(|looping| looping.name == name)
        })
    }
}

impl Scope for Builder<'_, '_> {
    fn find(&self, name: &str) -> Option<(VarRef, Type)> {
        let id = self.visible().find_map(|frame| frame.names.get(name))?;
        if self.protected.contains(id) {
            self.touched.set(Some(*id));
        }
        Some((VarRef::Local(*id), self.vars[*id].ty.clone()))
    }

    fn is_mutable(&self, var: VarId) -> bool {
        self.vars[var].mutable
    }

    fn is_a_body(&self) -> bool {
        true
    }
}

impl<'g, 'a> Builder<'g, 'a> {
    fn typer(&self, mode: Mode, line: u32) -> Typer<'_> {
        Typer {
            globals: self.globals,
            scope: self,
            mode,
            line,
        }
    }

    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("a frame")
    }

    fn declare(
        &mut self,
        raw_name: &str,
        ty: Type,
        mutable: bool,
        line: u32,
    ) -> Result<VarId, Error> {
        let (has_prefix, name) = match raw_name.strip_prefix('~') {
            Some(stripped) => (true, stripped),
            None => (false, raw_name),
        };
        let mutable = mutable || has_prefix;
        // A view may be mutable, and then its fields that hold no borrow are
        // assigned; a borrow never is ([W8]).
        if mutable && matches!(ty, Type::Ref(_, _)) {
            return fail(
                line,
                "W8",
                format!("`{name}` has borrow type `{ty}` and cannot be declared mutable"),
            );
        }
        let current = self.frames.len() - 1;
        if let Some(id) = self.frames[current].names.get(name).copied() {
            let var = &self.vars[id];
            if var.ty != ty || var.mutable != mutable {
                return fail(
                    line,
                    "W4",
                    format!("the binders of `{name}` in one body differ in type or mutability"),
                );
            }
            return Ok(id);
        }
        let outer = self.frames[..current]
            .iter()
            .any(|frame| frame.names.contains_key(name));
        if outer || self.frames[current].nested.contains(name) {
            return fail(
                line,
                "W4",
                format!("`{name}` is bound in two nested bodies"),
            );
        }
        let body = self.frames[current].body;
        self.vars.push(Var {
            name: name.to_string(),
            ty,
            mutable,
            body,
        });
        let id = self.vars.len() - 1;
        self.frames[current].names.insert(name.to_string(), id);
        Ok(id)
    }

    fn new_site(
        &mut self,
        name: &str,
        alternatives: Vec<String>,
        line: u32,
    ) -> Result<SiteId, Error> {
        if !self.site_names.insert(name.to_string()) {
            return fail(
                line,
                "W1",
                format!("the site name `{name}` is used twice in one control"),
            );
        }
        let body = self.frame().body;
        self.sites.push(Site {
            name: name.to_string(),
            alternatives,
            body,
        });
        Ok(self.sites.len() - 1)
    }

    fn selector(&self, selector: &syntax::Selector, line: u32) -> Result<Selector, Error> {
        Ok(match selector {
            syntax::Selector::Top => Selector::Top,
            syntax::Selector::Not(inner) => Selector::Not(Box::new(self.selector(inner, line)?)),
            syntax::Selector::And(left, right) => Selector::And(
                Box::new(self.selector(left, line)?),
                Box::new(self.selector(right, line)?),
            ),
            syntax::Selector::Or(left, right) => Selector::Or(
                Box::new(self.selector(left, line)?),
                Box::new(self.selector(right, line)?),
            ),
            syntax::Selector::Atom(site, alternative) => {
                let Some(id) = self.visible().find_map(|frame| frame.sites.get(site)) else {
                    return fail(
                        line,
                        "W2",
                        format!(
                            "no site `{site}` precedes this statement in its body or around it"
                        ),
                    );
                };
                let Some(index) = self.sites[*id]
                    .alternatives
                    .iter()
                    .position(|name| name == alternative)
                else {
                    return fail(
                        line,
                        "W2",
                        format!("the site `{site}` has no alternative `{alternative}`"),
                    );
                };
                Selector::Atom(*id, index)
            }
        })
    }

    fn push(&mut self, command: Command, selector: Selector, line: u32) {
        let body = self.frame().body;
        self.bodies[body].statements.push(Statement {
            selector,
            command,
            line,
        });
    }

    fn statements(&mut self, statements: &[syntax::Statement]) -> Result<(), Error> {
        for statement in statements {
            let line = statement.line;
            let selector = self.selector(&statement.selector, line)?;
            let command = self.command(&statement.command, line)?;
            if let Some(var) = self.touched.take() {
                return fail(
                    line,
                    "F5",
                    format!(
                        "`{}` is a parameter of a loop that the contingency restarts with `recover`, and the body of the boundary does not mention it",
                        self.vars[var].name
                    ),
                );
            }
            self.push(command, selector, line);
        }
        Ok(())
    }

    fn is_mutable_place(&self, place: &Place, through_exc: bool) -> bool {
        self.vars[place.root].mutable || through_exc
    }

    fn arguments(
        &self,
        what: &str,
        arguments: &[syntax::Expr],
        types: &[Type],
        clause: &'static str,
        line: u32,
    ) -> Result<Vec<Expr>, Error> {
        if arguments.len() != types.len() {
            return fail(
                line,
                clause,
                format!(
                    "{what} takes {} values, and {} are given",
                    types.len(),
                    arguments.len()
                ),
            );
        }
        let typer = self.typer(Mode::Expression, line);
        let mut built = Vec::with_capacity(arguments.len());
        for (argument, ty) in arguments.iter().zip(types) {
            if let Type::Callable(callable) = ty {
                built.push(self.callable_operand(argument, callable, ty, line)?);
                continue;
            }
            if let Type::Ref(BorrowMode::Exclusive, inner) = ty {
                // [W8]: A name or view field of type `&~τ` passes the borrow
                // itself and is moved; the name may carry the move mark.
                let named = match argument {
                    syntax::Expr::Move(name) => &**name,
                    other => other,
                };
                if let syntax::Expr::Name(name) = named
                    && let Some((var, var_ty)) = self.find(name)
                    && var_ty == *ty
                {
                    built.push(Expr::Var(var, var_ty));
                    continue;
                }
                if matches!(argument, syntax::Expr::Field(_, _))
                    && let Ok(expr) = typer.build(argument, ty)
                    && expr.ty() == *ty
                {
                    built.push(expr);
                    continue;
                }
                // [C1]: otherwise the operand lends, and says so (RO14).
                let syntax::Expr::Borrow(BorrowMode::Exclusive, place_expr) = argument else {
                    return fail(
                        line,
                        "C1",
                        format!("a slot of type {ty} takes `&~p` or a name of that type"),
                    );
                };
                let (place, through_exc) = typer.lent_place(place_expr)?;
                typer.refuse_range(&place, BorrowMode::Exclusive)?;
                if !self.is_mutable_place(&place, through_exc) {
                    return fail(
                        line,
                        "C1",
                        format!("`{}` is not a mutable place", self.vars[place.root].name),
                    );
                }
                if place.ty != **inner {
                    return fail(
                        line,
                        clause,
                        format!(
                            "borrowed place has type {}, and {} is expected",
                            place.ty, inner
                        ),
                    );
                }
                built.push(Expr::Borrow(BorrowMode::Exclusive, place, ty.clone()));
            } else {
                built.push(typer.build(argument, ty)?);
            }
        }
        Ok(built)
    }

    /// The types that the arguments of a call of a generic control give its
    /// type parameters ([U24], [U27]): a lambda gives none, nor does the
    /// name of a generic function or control, whose instance the callable
    /// type gives; the name of another function or control gives its
    /// callable type.
    fn operand_types(
        &self,
        arguments: &[syntax::Expr],
        line: u32,
    ) -> Result<Vec<Option<Type>>, Error> {
        let typer = self.typer(Mode::Expression, line);
        let mut types = Vec::with_capacity(arguments.len());
        for argument in arguments {
            types.push(match argument {
                syntax::Expr::Lambda(..) => None,
                syntax::Expr::Name(name) if self.find(name).is_none() => {
                    if self.globals.instances.generic_at(name, TemplateUse::Call) {
                        None
                    } else if let Some(&function) = self.globals.function_ids.get(name.as_str()) {
                        let (parameters, result) = &self.globals.function_types[function];
                        Some(Type::Callable(Box::new(Callable {
                            parameters: parameters.clone(),
                            result: CallableResult::Function(result.clone()),
                        })))
                    } else if let Some(&control) = self.globals.control_ids.get(name.as_str()) {
                        let given = &self.controls[control];
                        Some(Type::Callable(Box::new(Callable {
                            parameters: given.parameters.iter().map(|p| p.ty.clone()).collect(),
                            result: CallableResult::Control(
                                given
                                    .contract
                                    .iter()
                                    .map(|alternative| {
                                        (
                                            alternative.name.clone(),
                                            alternative
                                                .fields
                                                .iter()
                                                .map(|field| (field.name.clone(), field.ty.clone()))
                                                .collect(),
                                        )
                                    })
                                    .collect(),
                            ),
                        })))
                    } else {
                        typer.kind(argument)?
                    }
                }
                _ => typer.kind(argument)?,
            });
        }
        Ok(types)
    }

    /// The operand for a parameter of the callable type `ty` ([W14]): a
    /// lambda for a function type ([W15]), a function or a control named,
    /// or a parameter of the calling control of that type.
    fn callable_operand(
        &self,
        argument: &syntax::Expr,
        callable: &Callable,
        ty: &Type,
        line: u32,
    ) -> Result<Expr, Error> {
        let name = match argument {
            syntax::Expr::Lambda(parameters, body) => {
                return self.lambda(parameters, body, callable, ty, line);
            }
            syntax::Expr::Name(name) => name,
            _ => {
                return fail(
                    line,
                    "W14",
                    format!(
                        "the operand for a parameter of type {ty} is a lambda, a function, a control or a parameter of that type"
                    ),
                );
            }
        };
        if let Some((var, var_ty)) = self.find(name) {
            if var_ty != *ty {
                return fail(
                    line,
                    "W14",
                    format!("`{name}` has the type {var_ty}, and {ty} is expected"),
                );
            }
            return Ok(Expr::Var(var, var_ty));
        }
        // A generic function or control given by its name is the instance
        // that the parameter types of the callable type give, as a call's
        // arguments give one ([U24], [U27]).
        let instance;
        let name = if self.globals.instances.generic_at(name, TemplateUse::Call) {
            let types: Vec<Option<Type>> = callable.parameters.iter().cloned().map(Some).collect();
            instance =
                self.typer(Mode::Expression, line)
                    .instance_at(name, TemplateUse::Call, &types)?;
            &instance
        } else {
            name
        };
        if let Some(&function) = self.globals.function_ids.get(name.as_str()) {
            let CallableResult::Function(result) = &callable.result else {
                return fail(
                    line,
                    "W14",
                    format!("`{name}` is a function, and a control of type {ty} is expected"),
                );
            };
            let (parameters, given) = &self.globals.function_types[function];
            if parameters != &callable.parameters || given != result {
                return fail(
                    line,
                    "W14",
                    format!("the function `{name}` is not of the type {ty}"),
                );
            }
            if self.globals.function_preconditions[function] {
                return fail(
                    line,
                    "W14",
                    format!("the function `{name}` has a precondition, and is given for {ty}"),
                );
            }
            return Ok(Expr::Callee(Callee::Function(function), ty.clone()));
        }
        if let Some(&control) = self.globals.control_ids.get(name.as_str()) {
            let CallableResult::Control(alternatives) = &callable.result else {
                return fail(
                    line,
                    "W14",
                    format!("`{name}` is a control, and a function of type {ty} is expected"),
                );
            };
            self.control_operand(name, control, &callable.parameters, alternatives, line)?;
            return Ok(Expr::Callee(Callee::Control(control), ty.clone()));
        }
        fail(line, "C1", format!("`{name}` is not in scope"))
    }

    /// [W14]: a control given for a parameter of control type is defined,
    /// not `async`, with no precondition, no condition, no `faults` and no
    /// callable parameter, and of the type of the parameter, with the
    /// alternatives in their order; that it is pure the whole program says
    /// (`check_control_operands`).
    fn control_operand(
        &self,
        name: &str,
        control: ControlId,
        parameters: &[Type],
        alternatives: &[(String, Vec<(String, Type)>)],
        line: u32,
    ) -> Result<(), Error> {
        let given = &self.controls[control];
        let refuse = |why: &str| {
            fail(
                line,
                "W14",
                format!("the control `{name}` {why}, and is given for a parameter of control type"),
            )
        };
        if self.control_is_external[control] {
            return refuse("is an extern control");
        }
        if given.is_async {
            return refuse("is `async`");
        }
        if given.precondition.is_some() {
            return refuse("has a precondition");
        }
        if given
            .contract
            .iter()
            .any(|alternative| alternative.condition.is_some())
        {
            return refuse("has a condition");
        }
        if given.faults {
            return refuse("says `faults`");
        }
        if given
            .parameters
            .iter()
            .any(|parameter| matches!(parameter.ty, Type::Callable(_)))
        {
            return refuse("takes a callable parameter");
        }
        let same_parameters = given.parameters.len() == parameters.len()
            && given
                .parameters
                .iter()
                .zip(parameters)
                .all(|(parameter, ty)| parameter.ty == *ty);
        let same_contract =
            given.contract.len() == alternatives.len()
                && given.contract.iter().zip(alternatives).all(
                    |(alternative, (wanted, fields))| {
                        alternative.name == *wanted
                            && alternative.fields.len() == fields.len()
                            && alternative
                                .fields
                                .iter()
                                .zip(fields)
                                .all(|(field, (_, ty))| field.ty == *ty)
                    },
                );
        if !same_parameters || !same_contract {
            return refuse("is not of its type");
        }
        self.invocable(control, line)
    }

    /// A lambda `x̄ ↦ e` as the operand for a parameter of function type
    /// ([W15]): it is lifted to a function whose parameters are the
    /// lambda's and then one for each name it captures, and stands for
    /// that function and the operands that lend those names (section 4.3).
    fn lambda(
        &self,
        parameters: &[String],
        body: &syntax::Expr,
        callable: &Callable,
        ty: &Type,
        line: u32,
    ) -> Result<Expr, Error> {
        let CallableResult::Function(result) = &callable.result else {
            return fail(
                line,
                "W15",
                format!(
                    "a lambda is given only for a parameter of function type, and {ty} is a control type"
                ),
            );
        };
        if parameters.len() != callable.parameters.len() {
            return fail(
                line,
                "W15",
                format!(
                    "a lambda for {ty} has {} parameters, and {} are written",
                    callable.parameters.len(),
                    parameters.len()
                ),
            );
        }
        for (index, parameter) in parameters.iter().enumerate() {
            if parameters[..index].contains(parameter) {
                return fail(
                    line,
                    "W15",
                    format!("the lambda names its parameter `{parameter}` twice"),
                );
            }
        }
        let scope = LambdaScope {
            globals: self.globals,
            outer: self,
            parameters: parameters
                .iter()
                .cloned()
                .zip(callable.parameters.iter().cloned())
                .collect(),
            captures: RefCell::new(Vec::new()),
            refusal: RefCell::new(None),
            line,
        };
        let built = Typer {
            globals: self.globals,
            scope: &scope,
            mode: Mode::Expression,
            line,
        }
        .build(body, result);
        if let Some(refusal) = scope.refusal.take() {
            return Err(refusal);
        }
        let built = built?;
        let mut lifted: Vec<Parameter> = scope
            .parameters
            .iter()
            .map(|(name, ty)| Parameter {
                name: name.clone(),
                ty: ty.clone(),
                origins: Vec::new(),
                held: Vec::new(),
            })
            .collect();
        let typer = self.typer(Mode::Expression, line);
        let mut operands = Vec::new();
        for (var, var_ty) in scope.captures.take() {
            let name = self.vars[var].name.clone();
            let operand = match &var_ty {
                Type::Ref(BorrowMode::Shared, _) => Expr::Var(VarRef::Local(var), var_ty),
                _ => {
                    let (place, _) = typer.lent_place(&syntax::Expr::Name(name.clone()))?;
                    let lent = Type::Ref(BorrowMode::Shared, Box::new(place.ty.clone()));
                    Expr::Borrow(BorrowMode::Shared, place, lent)
                }
            };
            lifted.push(Parameter {
                name,
                ty: operand.ty(),
                origins: Vec::new(),
                held: Vec::new(),
            });
            operands.push(operand);
        }
        let mut lambdas = self.globals.lambdas.borrow_mut();
        let id = self.globals.function_types.len() + lambdas.len();
        let name = format!("λ{}", lambdas.len() + 1);
        lambdas.push(Function {
            name,
            parameters: lifted,
            precondition: None,
            result: result.clone(),
            body: built,
            lambda: Some(parameters.len()),
        });
        Ok(Expr::Lambda(id, operands, ty.clone()))
    }

    /// [F5]: a control that holds `terminate n` is an entry control, and no
    /// operation names it.
    fn invocable(&self, callee: ControlId, line: u32) -> Result<(), Error> {
        if self.entry_only[callee] {
            return fail(
                line,
                "F5",
                format!(
                    "`{}` ends an execution with `terminate n`: it is an entry control, and nothing invokes it",
                    self.controls[callee].name
                ),
            );
        }
        Ok(())
    }

    fn resolve_operation(
        &mut self,
        mode: syntax::CallMode,
        is_capture: bool,
        operation: &str,
        arguments: &[syntax::Expr],
        line: u32,
    ) -> Result<(ControlId, Operation, Vec<Expr>, Vec<Alternative>), Error> {
        // [W14] An operation supplied by the caller is already
        // typed. Its name can also be the name of a template.
        if mode == syntax::CallMode::Sync
            && let Some((VarRef::Local(var), Type::Callable(callable))) = self.find(operation)
        {
            if !matches!(callable.result, CallableResult::Control(_)) {
                return fail(
                    line,
                    "W14",
                    format!(
                        "`{operation}` is a parameter of function type, called as `{operation}(ē)`"
                    ),
                );
            }
            if is_capture {
                return fail(
                    line,
                    "W14",
                    format!(
                        "`{operation}` is a parameter of control type, decided and not captured"
                    ),
                );
            }
            self.globals.instances.local(operation);
            let built_args = self.arguments(
                &format!("`{operation}`"),
                arguments,
                &callable.parameters,
                "C1",
                line,
            )?;
            let contract = callable.contract();
            return Ok((
                0,
                Operation::Parameter {
                    var,
                    contract: contract.clone(),
                },
                built_args,
                contract,
            ));
        }

        // A call of a generic control calls the instance that its arguments
        // give ([U20], [U24]).
        let instance;
        let operation = if mode != syntax::CallMode::AwaitNext
            && self
                .globals
                .instances
                .generic_at(operation, TemplateUse::Call)
        {
            let types = self.operand_types(arguments, line)?;
            instance = self.typer(Mode::Expression, line).instance_at(
                operation,
                TemplateUse::Call,
                &types,
            )?;
            instance.as_str()
        } else {
            operation
        };
        match mode {
            syntax::CallMode::AwaitNext => {
                if is_capture {
                    return fail(
                        line,
                        "W11",
                        "`await next(x)` occurs only in a decision, not in `capture`",
                    );
                }
                if !self.in_async_body() {
                    return fail(
                        line,
                        "W10",
                        "`await next` occurs only in the body of an `async control` or the protected work of an `async boundary`",
                    );
                }
                let Some((VarRef::Local(vid), ty)) = self.find(operation) else {
                    return fail(
                        line,
                        "TK1",
                        format!("`{operation}` is not a task set in scope"),
                    );
                };
                let Type::Tasks(prod_id, _) = ty else {
                    return fail(
                        line,
                        "TK1",
                        format!("`await next({operation})` requires a task set, found {ty}"),
                    );
                };
                let mut contract = self.controls[prod_id].contract.clone();
                contract.push(Alternative {
                    name: "empty".to_string(),
                    fields: Vec::new(),
                    condition: None,
                });
                return Ok((
                    prod_id,
                    Operation::AwaitNext(vid, prod_id),
                    Vec::new(),
                    contract,
                ));
            }
            syntax::CallMode::Await => {
                if !self.in_async_body() {
                    return fail(
                        line,
                        "W10",
                        "`await` occurs only in the body of an `async control` or the protected work of an `async boundary`",
                    );
                }
                let Some(callee) = self.globals.control_ids.get(operation).copied() else {
                    // `take` of a future is awaited, where no control has
                    // the name ([E-Take]).
                    if operation == "take" {
                        return self.resolve_take(arguments, line);
                    }
                    return fail(line, "C1", format!("`{operation}` is not a control"));
                };
                if !self.controls[callee].is_async {
                    return fail(
                        line,
                        "W10",
                        format!(
                            "`await {operation}` requires `{operation}` to be an `async control`"
                        ),
                    );
                }
                self.invocable(callee, line)?;
                let types: Vec<Type> = self.controls[callee]
                    .parameters
                    .iter()
                    .map(|parameter| parameter.ty.clone())
                    .collect();
                let built_args = self.arguments(
                    &format!("`await {operation}`"),
                    arguments,
                    &types,
                    "TK1",
                    line,
                )?;
                let contract = self.controls[callee].contract.clone();
                return Ok((
                    callee,
                    Operation::AwaitControl(callee),
                    built_args,
                    contract,
                ));
            }
            syntax::CallMode::Run => {
                if self.in_async_body() {
                    return fail(line, "W10", "`run` requires synchronous work");
                }
                let Some(callee) = self.globals.control_ids.get(operation).copied() else {
                    return fail(line, "C1", format!("`{operation}` is not a control"));
                };
                if !self.controls[callee].is_async {
                    return fail(
                        line,
                        "W10",
                        format!(
                            "`run {operation}` requires `{operation}` to be an `async control`"
                        ),
                    );
                }
                self.invocable(callee, line)?;
                if self.in_contingency() && !self.controls[callee].contingent {
                    return fail(
                        line,
                        "F6",
                        format!(
                            "`{operation}` is not marked `contingent` and cannot be run inside a contingency"
                        ),
                    );
                }
                let types: Vec<Type> = self.controls[callee]
                    .parameters
                    .iter()
                    .map(|parameter| parameter.ty.clone())
                    .collect();
                let built_args = self.arguments(
                    &format!("`run {operation}`"),
                    arguments,
                    &types,
                    "TK1",
                    line,
                )?;
                let contract = self.controls[callee].contract.clone();
                return Ok((callee, Operation::RunControl(callee), built_args, contract));
            }
            syntax::CallMode::Sync => {}
        }

        if let Some(callee) = self.globals.control_ids.get(operation).copied() {
            if self.control.is_none()
                && self.controls[callee]
                    .parameters
                    .iter()
                    .any(|parameter| matches!(parameter.ty, Type::Callable(_)))
            {
                return fail(
                    line,
                    "W14",
                    format!(
                        "`{operation}` takes a callable parameter, and is invoked only in a defined control"
                    ),
                );
            }
            if self.controls[callee].is_async {
                return fail(
                    line,
                    "W10",
                    format!(
                        "`async control` `{operation}` must be invoked with `await`, `run`, or `spawn`"
                    ),
                );
            }
            self.invocable(callee, line)?;
            if self.in_contingency() && !self.controls[callee].contingent {
                return fail(
                    line,
                    "F6",
                    format!(
                        "`{operation}` is not marked `contingent` and cannot be called inside a contingency"
                    ),
                );
            }
            let types: Vec<Type> = self.controls[callee]
                .parameters
                .iter()
                .map(|parameter| parameter.ty.clone())
                .collect();
            let built_args =
                self.arguments(&format!("`{operation}`"), arguments, &types, "C1", line)?;
            let contract = self.controls[callee].contract.clone();
            return Ok((callee, Operation::Control(callee), built_args, contract));
        }

        if operation == "outcome" {
            if arguments.len() != 1 {
                return fail(
                    line,
                    "C1",
                    format!("`outcome` takes 1 value, and {} are given", arguments.len()),
                );
            }
            let arg = self.typer(Mode::Expression, line).infer(&arguments[0])?;
            let Type::Outcome(oid, _) = arg.ty() else {
                return fail(
                    line,
                    "C1",
                    format!(
                        "`outcome` expects a captured outcome value, found {}",
                        arg.ty()
                    ),
                );
            };
            let contract = self.globals.outcomes[oid].alternatives.clone();
            return Ok((0, Operation::Outcome(oid), vec![arg], contract));
        }

        if let Some(&vid) = self.globals.variant_ids.get(operation) {
            if arguments.len() != 1 {
                return fail(
                    line,
                    "C1",
                    format!(
                        "`{operation}` takes 1 variant value, and {} are given",
                        arguments.len()
                    ),
                );
            }
            let raw = &arguments[0];
            let expected = Type::Variant(vid, operation.to_string());
            let typer = self.typer(Mode::Expression, line);
            let (borrow, arg) = match raw {
                syntax::Expr::Borrow(mode, inner) => {
                    let (place, through_exc) = typer.lent_place(inner)?;
                    if *mode == BorrowMode::Exclusive {
                        typer.refuse_range(&place, *mode)?;
                    } else {
                        typer.refuse_shared_opening(&place)?;
                    }
                    if *mode == BorrowMode::Exclusive && !self.is_mutable_place(&place, through_exc)
                    {
                        return fail(
                            line,
                            "C1",
                            format!("`{}` is not a mutable place", self.vars[place.root].name),
                        );
                    }
                    if place.ty != expected {
                        return fail(
                            line,
                            "C1",
                            format!(
                                "borrowed place has type {}, and {expected} is expected",
                                place.ty
                            ),
                        );
                    }
                    let bty = Type::Ref(*mode, Box::new(expected));
                    (Some(*mode), Expr::Borrow(*mode, place, bty))
                }
                syntax::Expr::Name(name)
                    if self.find(name).is_some_and(
                        |(_, ty)| matches!(&ty, Type::Ref(_, inner) if **inner == expected),
                    ) =>
                {
                    let (var, var_ty) = self.find(name).unwrap();
                    let Type::Ref(mode, _) = var_ty else {
                        unreachable!();
                    };
                    (Some(mode), Expr::Var(var, var_ty))
                }
                // A box is decided as the value inside it ([C1]): the
                // operand keeps its type, and the decision takes it apart.
                _ => match typer.kind(raw) {
                    Ok(Some(boxed @ Type::Box(_))) if *boxed.unboxed() == expected => {
                        (None, typer.build(raw, &boxed)?)
                    }
                    _ => (None, typer.build(raw, &expected)?),
                },
            };
            let contract: Vec<Alternative> = self.globals.variants[vid]
                .constructors
                .iter()
                .map(|c| Alternative {
                    name: c.name.clone(),
                    fields: c
                        .fields
                        .iter()
                        .map(|f| match borrow {
                            None => f.clone(),
                            // A box is lent as the value inside it ([C1]).
                            Some(mode) => Parameter {
                                name: f.name.clone(),
                                ty: Type::Ref(mode, Box::new(f.ty.unboxed().clone())),
                                origins: vec![0],
                                held: Vec::new(),
                            },
                        })
                        .collect(),
                    condition: None,
                })
                .collect();
            return Ok((
                0,
                Operation::Variant { id: vid, borrow },
                vec![arg],
                contract,
            ));
        }

        self.resolve_builtin_op(operation, arguments, line)
    }

    /// The operand of a built-in for a parameter `&~τ`, where `τ` is the
    /// type of the place it names: `&~p`, or a name of type `&~τ`, which
    /// passes the borrow itself ([W8]). The place is what the operation
    /// writes ([B5]).
    fn exclusive_operand(
        &self,
        operation: &str,
        argument: &syntax::Expr,
        line: u32,
    ) -> Result<(Expr, Place), Error> {
        let typer = self.typer(Mode::Expression, line);
        match argument {
            syntax::Expr::Borrow(BorrowMode::Exclusive, inner) => {
                let (place, through_exc) = typer.lent_place(inner)?;
                typer.refuse_range(&place, BorrowMode::Exclusive)?;
                if !self.is_mutable_place(&place, through_exc) {
                    return fail(
                        line,
                        "C1",
                        format!("`{}` is not a mutable place", self.vars[place.root].name),
                    );
                }
                let ty = Type::Ref(BorrowMode::Exclusive, Box::new(place.ty.clone()));
                Ok((
                    Expr::Borrow(BorrowMode::Exclusive, place.clone(), ty),
                    place,
                ))
            }
            syntax::Expr::Name(name)
                if self
                    .find(name)
                    .is_some_and(|(_, ty)| matches!(ty, Type::Ref(BorrowMode::Exclusive, _))) =>
            {
                let (var, ty) = self.find(name).expect("the name was found");
                let (place, _) = typer.resolve_place(argument)?;
                Ok((Expr::Var(var, ty), place))
            }
            _ => fail(
                line,
                "C1",
                format!(
                    "`{operation}` takes its collection as an exclusive borrow: `&~p`, or a name of type `&~`"
                ),
            ),
        }
    }

    /// The operand of a built-in for a parameter `&τ`, where `τ` is the type
    /// of the place or of the expression: `&p`, a name of type `&τ`, or a
    /// value that is read where it is, as for any operand of that type.
    fn shared_operand(&self, argument: &syntax::Expr, line: u32) -> Result<Expr, Error> {
        let typer = self.typer(Mode::Expression, line);
        let inner = match argument {
            syntax::Expr::Borrow(_, inner) => &**inner,
            other => other,
        };
        let ty = match typer.lent_place(inner) {
            Ok((place, _)) => place.ty,
            Err(_) => typer.infer(inner)?.ty().deref_type().clone(),
        };
        typer.build(argument, &Type::Ref(BorrowMode::Shared, Box::new(ty)))
    }

    /// `await take(o)` ([E-Take], [C1]): the operand is an exclusive
    /// borrow of a future, `&~p` for a mutable place or a name of the type
    /// `&~future⟨τ⟩`, and the contract is that of section 3 at `τ`.
    fn resolve_take(
        &mut self,
        arguments: &[syntax::Expr],
        line: u32,
    ) -> Result<(ControlId, Operation, Vec<Expr>, Vec<Alternative>), Error> {
        let [taker] = arguments else {
            return fail(line, "C1", "`await take` takes 1 operand, the future");
        };
        let refused = |found: String| {
            fail(
                line,
                "C1",
                format!(
                    "`await take` takes an exclusive borrow of a future: `&~p`, or a name of the type `&~future⟨τ⟩`{found}"
                ),
            )
        };
        let (taker, place) = match self.exclusive_operand("take", taker, line) {
            Ok(found) => found,
            // What is wrong with the place of `&~p` is said of the place.
            Err(error) if matches!(taker, syntax::Expr::Borrow(BorrowMode::Exclusive, _)) => {
                return Err(error);
            }
            Err(_) => return refused(String::new()),
        };
        let Type::Future(given) = &place.ty else {
            return refused(format!(", and the place has the type {}", place.ty));
        };
        let empty = |name: &str| Alternative {
            name: name.to_string(),
            fields: Vec::new(),
            condition: None,
        };
        let contract = vec![
            Alternative {
                name: "given".to_string(),
                fields: vec![Parameter {
                    name: "value".to_string(),
                    ty: (**given).clone(),
                    origins: Vec::new(),
                    held: Vec::new(),
                }],
                condition: None,
            },
            empty("abandoned"),
            empty("cancelled"),
        ];
        Ok((
            0,
            Operation::AwaitTake {
                contract: contract.clone(),
            },
            vec![taker],
            contract,
        ))
    }

    fn resolve_builtin_op(
        &mut self,
        operation: &str,
        arguments: &[syntax::Expr],
        line: u32,
    ) -> Result<(ControlId, Operation, Vec<Expr>, Vec<Alternative>), Error> {
        let typer = self.typer(Mode::Expression, line);
        let field = |name: &str, ty: Type| Parameter {
            name: name.to_string(),
            ty,
            origins: Vec::new(),
            held: Vec::new(),
        };
        // [E-Promise]: `promise⟨τ⟩()`, with no operand; the name of the
        // operation keeps the type as it is written.
        if let Some(written) = operation
            .strip_prefix("promise⟨")
            .and_then(|rest| rest.strip_suffix('⟩'))
            && !self.globals.control_ids.contains_key("promise")
        {
            if !arguments.is_empty() {
                return fail(line, "C1", "`promise⟨τ⟩` takes no operand");
            }
            let Ok(written) = crate::text::parse_type(written) else {
                return fail(line, "C1", format!("`{operation}`: `{written}` is no type"));
            };
            // [W6], [W17]: what is promised holds no borrow and is `copy`
            // or `drop`, which the type of the promise is asked.
            let giver =
                self.globals
                    .resolve_type(&Type::Promise(Box::new(written)), false, false, line)?;
            let Type::Promise(given) = &giver else {
                unreachable!("a promise type resolves to one");
            };
            let taker = Type::Future(given.clone());
            let contract = vec![Alternative {
                name: "made".to_string(),
                fields: vec![field("giver", giver.clone()), field("taker", taker)],
                condition: None,
            }];
            return Ok((
                0,
                Operation::Builtin {
                    op: BuiltinOp::Promise,
                    target: None,
                    contract: contract.clone(),
                },
                Vec::new(),
                contract,
            ));
        }
        match operation {
            "promise" => fail(
                line,
                "C1",
                "`promise` is written with the type of what it gives: `promise⟨τ⟩()`",
            ),
            // [E-Give]: a promise and a value of its type, both consumed.
            "give" => {
                let [giver, value] = arguments else {
                    return fail(
                        line,
                        "C1",
                        "`give` takes 2 operands, the promise and the value",
                    );
                };
                let giver = typer.infer(giver)?;
                let Type::Promise(given) = giver.ty() else {
                    return fail(
                        line,
                        "C1",
                        format!("`give` takes a promise, found {}", giver.ty()),
                    );
                };
                let value = typer.build(value, &given)?;
                let contract = vec![
                    Alternative {
                        name: "given".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                    Alternative {
                        name: "gone".to_string(),
                        fields: vec![field("value", *given)],
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Give,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![giver, value],
                    contract,
                ))
            }
            // [E-Abandon]: a promise, consumed.
            "abandon" => {
                let [giver] = arguments else {
                    return fail(line, "C1", "`abandon` takes 1 operand, the promise");
                };
                let giver = typer.infer(giver)?;
                if !matches!(giver.ty(), Type::Promise(_)) {
                    return fail(
                        line,
                        "C1",
                        format!("`abandon` takes a promise, found {}", giver.ty()),
                    );
                }
                let contract = vec![Alternative {
                    name: "done".to_string(),
                    fields: Vec::new(),
                    condition: None,
                }];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Abandon,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![giver],
                    contract,
                ))
            }
            "push" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`push` takes 2 arguments");
                }
                let (collection, place) = self.exclusive_operand("push", &arguments[0], line)?;
                let Type::Vector(elem_ty) = &place.ty else {
                    return fail(line, "C1", "`push` requires a vector place");
                };
                let elem_ty = (**elem_ty).clone();
                let val_expr = typer.build(&arguments[1], &elem_ty)?;
                let contract = vec![Alternative {
                    name: "done".to_string(),
                    fields: Vec::new(),
                    condition: None,
                }];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Push,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection, val_expr],
                    contract,
                ))
            }
            "pop" => {
                if arguments.len() != 1 {
                    return fail(line, "C1", "`pop` takes 1 argument");
                }
                let (collection, place) = self.exclusive_operand("pop", &arguments[0], line)?;
                let Type::Vector(elem_ty) = &place.ty else {
                    return fail(line, "C1", "`pop` requires a vector place");
                };
                let elem_ty = (**elem_ty).clone();
                let contract = vec![
                    Alternative {
                        name: "item".to_string(),
                        fields: vec![Parameter {
                            name: "value".to_string(),
                            ty: elem_ty,
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                    Alternative {
                        name: "empty".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Pop,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection],
                    contract,
                ))
            }
            "take" => {
                if arguments.len() != 1 {
                    return fail(line, "C1", "`take` takes 1 argument");
                }
                let vec_expr = typer.infer(&arguments[0])?;
                let Type::Vector(elem_ty) = vec_expr.ty() else {
                    return fail(line, "C1", "`take` requires a vector argument");
                };
                let vec_ty = Type::Vector(elem_ty.clone());
                let contract = vec![
                    Alternative {
                        name: "item".to_string(),
                        fields: vec![
                            Parameter {
                                name: "head".to_string(),
                                ty: *elem_ty,
                                origins: Vec::new(),
                                held: Vec::new(),
                            },
                            Parameter {
                                name: "tail".to_string(),
                                ty: vec_ty,
                                origins: Vec::new(),
                                held: Vec::new(),
                            },
                        ],
                        condition: None,
                    },
                    Alternative {
                        name: "empty".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Take,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![vec_expr],
                    contract,
                ))
            }
            // The exchange and the block move take a vector lent exclusively
            // and two indices, and each has a hit and a miss (section 6.6).
            "swap" | "slide" => {
                let (op, hit) = if operation == "swap" {
                    (BuiltinOp::Swap, "swapped")
                } else {
                    (BuiltinOp::Slide, "moved")
                };
                let [values, first, second] = arguments else {
                    return fail(line, "C1", format!("`{operation}` takes 3 arguments"));
                };
                let (collection, place) = self.exclusive_operand(operation, values, line)?;
                if !matches!(place.ty, Type::Vector(_)) {
                    return fail(line, "C1", format!("`{operation}` requires a vector place"));
                }
                let index = Type::Int(IntType::Usize);
                let first = typer.build(first, &index)?;
                let second = typer.build(second, &index)?;
                let contract: Vec<_> = [hit, "out_of_bounds"]
                    .into_iter()
                    .map(|name| Alternative {
                        name: name.to_string(),
                        fields: Vec::new(),
                        condition: None,
                    })
                    .collect();
                Ok((
                    0,
                    Operation::Builtin {
                        op,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection, first, second],
                    contract,
                ))
            }
            "split_off" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`split_off` takes 2 arguments");
                }
                let (collection, place) =
                    self.exclusive_operand("split_off", &arguments[0], line)?;
                let Type::Vector(elem_ty) = &place.ty else {
                    return fail(line, "C1", "`split_off` requires a vector place");
                };
                let vec_ty = Type::Vector(elem_ty.clone());
                let at_expr = typer.build(&arguments[1], &Type::Int(IntType::Usize))?;
                let contract = vec![
                    Alternative {
                        name: "split".to_string(),
                        fields: vec![Parameter {
                            name: "tail".to_string(),
                            ty: vec_ty,
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                    Alternative {
                        name: "out_of_bounds".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::SplitOff,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection, at_expr],
                    contract,
                ))
            }
            "append" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`append` takes 2 arguments");
                }
                let (collection, place) = self.exclusive_operand("append", &arguments[0], line)?;
                let Type::Vector(_) = &place.ty else {
                    return fail(line, "C1", "`append` requires a vector place");
                };
                let other_expr = typer.build(&arguments[1], &place.ty)?;
                let contract = vec![Alternative {
                    name: "done".to_string(),
                    fields: Vec::new(),
                    condition: None,
                }];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Append,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection, other_expr],
                    contract,
                ))
            }
            "pop_first" => {
                if arguments.len() != 1 {
                    return fail(line, "C1", "`pop_first` takes 1 argument");
                }
                let (collection, place) =
                    self.exclusive_operand("pop_first", &arguments[0], line)?;
                let Type::Map(k_ty, v_ty) = &place.ty else {
                    return fail(line, "C1", "`pop_first` requires a map place");
                };
                let (k_ty, v_ty) = ((**k_ty).clone(), (**v_ty).clone());
                let contract = vec![
                    Alternative {
                        name: "item".to_string(),
                        fields: vec![
                            Parameter {
                                name: "key".to_string(),
                                ty: k_ty,
                                origins: Vec::new(),
                                held: Vec::new(),
                            },
                            Parameter {
                                name: "value".to_string(),
                                ty: v_ty,
                                origins: Vec::new(),
                                held: Vec::new(),
                            },
                        ],
                        condition: None,
                    },
                    Alternative {
                        name: "empty".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::PopFirst,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection],
                    contract,
                ))
            }
            "get" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`get` takes 2 arguments");
                }
                let map_expr = self.shared_operand(&arguments[0], line)?;
                let Type::Map(k_ty, v_ty) = map_expr.ty().deref_type().clone() else {
                    return fail(line, "C1", "`get` requires a map argument");
                };
                let key_expr =
                    typer.build(&arguments[1], &Type::Ref(BorrowMode::Shared, k_ty.clone()))?;
                let contract = vec![
                    Alternative {
                        name: "found".to_string(),
                        fields: vec![Parameter {
                            name: "value".to_string(),
                            ty: Type::Ref(BorrowMode::Shared, v_ty),
                            origins: vec![0],
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                    Alternative {
                        name: "missing".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Get,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![map_expr, key_expr],
                    contract,
                ))
            }
            "insert" => {
                if arguments.len() != 3 {
                    return fail(line, "C1", "`insert` takes 3 arguments");
                }
                let (collection, place) = self.exclusive_operand("insert", &arguments[0], line)?;
                let Type::Map(k_ty, v_ty) = &place.ty else {
                    return fail(line, "C1", "`insert` requires a map place");
                };
                let (k_ty, v_ty) = ((**k_ty).clone(), (**v_ty).clone());
                let key_expr = typer.build(&arguments[1], &k_ty)?;
                let val_expr = typer.build(&arguments[2], &v_ty)?;
                let contract = vec![
                    Alternative {
                        name: "inserted".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                    Alternative {
                        name: "replaced".to_string(),
                        fields: vec![Parameter {
                            name: "previous".to_string(),
                            ty: v_ty,
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Insert,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection, key_expr, val_expr],
                    contract,
                ))
            }
            "remove" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`remove` takes 2 arguments");
                }
                let (collection, place) = self.exclusive_operand("remove", &arguments[0], line)?;
                let Type::Map(k_ty, v_ty) = &place.ty else {
                    return fail(line, "C1", "`remove` requires a map place");
                };
                let (k_ty, v_ty) = ((**k_ty).clone(), (**v_ty).clone());
                let key_expr = typer.build(
                    &arguments[1],
                    &Type::Ref(BorrowMode::Shared, Box::new(k_ty.clone())),
                )?;
                let contract = vec![
                    Alternative {
                        name: "removed".to_string(),
                        fields: vec![Parameter {
                            name: "previous".to_string(),
                            ty: v_ty,
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                    Alternative {
                        name: "missing".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Remove,
                        target: Some(place.clone()),
                        contract: contract.clone(),
                    },
                    vec![collection, key_expr],
                    contract,
                ))
            }
            "entry_at" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`entry_at` takes 2 arguments");
                }
                let map_expr = self.shared_operand(&arguments[0], line)?;
                let Type::Map(k_ty, v_ty) = map_expr.ty().deref_type().clone() else {
                    return fail(line, "C1", "`entry_at` requires a map argument");
                };
                let pos_expr = typer.build(&arguments[1], &Type::Int(IntType::Usize))?;
                let contract = vec![
                    Alternative {
                        name: "item".to_string(),
                        fields: vec![
                            Parameter {
                                name: "key".to_string(),
                                ty: Type::Ref(BorrowMode::Shared, k_ty),
                                origins: vec![0],
                                held: Vec::new(),
                            },
                            Parameter {
                                name: "value".to_string(),
                                ty: Type::Ref(BorrowMode::Shared, v_ty),
                                origins: vec![0],
                                held: Vec::new(),
                            },
                            Parameter {
                                name: "next".to_string(),
                                ty: Type::Int(IntType::Usize),
                                origins: Vec::new(),
                                held: Vec::new(),
                            },
                        ],
                        condition: None,
                    },
                    Alternative {
                        name: "finished".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::EntryAt,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![map_expr, pos_expr],
                    contract,
                ))
            }
            "emit" => {
                if arguments.len() != 1 {
                    return fail(line, "C1", "`emit` takes 1 argument");
                }
                let text_expr = typer.build(
                    &arguments[0],
                    &Type::Ref(BorrowMode::Shared, Box::new(Type::String)),
                )?;
                let contract = vec![Alternative {
                    name: "done".to_string(),
                    fields: Vec::new(),
                    condition: None,
                }];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Emit,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![text_expr],
                    contract,
                ))
            }
            "checked_add" | "checked_sub" | "checked_mul" | "checked_div" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", format!("`{operation}` takes 2 arguments"));
                }
                // [C1]: the operands have one integer type, as those of an
                // arithmetic operator, and the contract is the one of that
                // type (section 6.6).
                let ty = match (typer.kind(&arguments[0])?, typer.kind(&arguments[1])?) {
                    (Some(a), Some(b)) if a != b => {
                        return fail(
                            line,
                            "C1",
                            format!("the operands of `{operation}` have the types {a} and {b}"),
                        );
                    }
                    (Some(a), _) | (_, Some(a)) => a,
                    (None, None) => DEFAULT_INTEGER,
                };
                let Type::Int(kind) = ty else {
                    return fail(
                        line,
                        "C1",
                        format!(
                            "`{operation}` takes integers, and its operands have the type {ty}"
                        ),
                    );
                };
                let left = typer.build(&arguments[0], &ty)?;
                let right = typer.build(&arguments[1], &ty)?;
                let (op, fits) = match operation {
                    "checked_add" => (BuiltinOp::CheckedAdd, "sum"),
                    "checked_sub" => (BuiltinOp::CheckedSub, "difference"),
                    "checked_mul" => (BuiltinOp::CheckedMul, "product"),
                    _ => (BuiltinOp::CheckedDiv, "quotient"),
                };
                let (gives, leaves) = checked_conditions(op, kind);
                let contract = vec![
                    Alternative {
                        name: fits.to_string(),
                        fields: vec![Parameter {
                            name: "value".to_string(),
                            ty,
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: Some(gives),
                    },
                    Alternative {
                        name: "overflow".to_string(),
                        fields: Vec::new(),
                        condition: Some(leaves),
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![left, right],
                    contract,
                ))
            }
            "as_text" => {
                let [bytes] = arguments else {
                    return fail(line, "C1", "`as_text` takes 1 argument");
                };
                // [E-AsText]: the operand is a shared borrow of a vector of
                // `u8`, and the text holds the loans of that borrow.
                let bytes = typer.build(
                    bytes,
                    &Type::Ref(
                        BorrowMode::Shared,
                        Box::new(Type::Vector(Box::new(Type::Int(IntType::U8)))),
                    ),
                )?;
                let contract = vec![
                    Alternative {
                        name: "text".to_string(),
                        fields: vec![Parameter {
                            name: "value".to_string(),
                            ty: Type::Ref(BorrowMode::Shared, Box::new(Type::String)),
                            origins: vec![0],
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                    Alternative {
                        name: "invalid".to_string(),
                        fields: vec![Parameter {
                            name: "at".to_string(),
                            ty: Type::Int(IntType::Usize),
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::AsText,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![bytes],
                    contract,
                ))
            }
            "$text_step" => {
                let [source, at] = arguments else {
                    return fail(
                        line,
                        "C1",
                        "`$text_step` takes a shared string and a byte position",
                    );
                };
                let source = typer.build(
                    source,
                    &Type::Ref(BorrowMode::Shared, Box::new(Type::String)),
                )?;
                let at = typer.build(at, &Type::Int(IntType::Usize))?;
                let fields = [("value", IntType::U32), ("next", IntType::Usize)]
                    .into_iter()
                    .map(|(name, ty)| Parameter {
                        name: name.to_string(),
                        ty: Type::Int(ty),
                        origins: Vec::new(),
                        held: Vec::new(),
                    })
                    .collect();
                let contract = vec![
                    Alternative {
                        name: "found".to_string(),
                        fields,
                        condition: None,
                    },
                    Alternative {
                        name: "finished".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::TextStep,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![source, at],
                    contract,
                ))
            }
            "total_order" => {
                if arguments.len() != 2 {
                    return fail(line, "C1", "`total_order` takes 2 arguments");
                }
                // [C1]: two floats of one type (section 6.6).
                let ty = match (typer.kind(&arguments[0])?, typer.kind(&arguments[1])?) {
                    (Some(a), Some(b)) if a != b => {
                        return fail(
                            line,
                            "C1",
                            format!("the operands of `total_order` have the types {a} and {b}"),
                        );
                    }
                    (Some(a), _) | (_, Some(a)) => a,
                    (None, None) => Type::Float(FloatType::F64),
                };
                if !matches!(ty, Type::Float(_)) {
                    return fail(
                        line,
                        "C1",
                        format!("`total_order` takes floats, and its operands have the type {ty}"),
                    );
                }
                let left = typer.build(&arguments[0], &ty)?;
                let right = typer.build(&arguments[1], &ty)?;
                let contract: Vec<Alternative> = ["before", "equal", "after"]
                    .into_iter()
                    .map(|name| Alternative {
                        name: name.to_string(),
                        fields: Vec::new(),
                        condition: None,
                    })
                    .collect();
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::TotalOrder,
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![left, right],
                    contract,
                ))
            }
            _ if IntType::from_name(operation).is_some() => {
                // The conversion of a float to an integer type, decided
                // (section 6.6, the author's choice of 7 December 2026).
                let target = IntType::from_name(operation).expect("an integer type");
                if arguments.len() != 1 {
                    return fail(
                        line,
                        "C1",
                        format!("a conversion to {operation} takes 1 operand"),
                    );
                }
                let ty = match typer.kind(&arguments[0])? {
                    Some(ty) => ty.deref_type().clone(),
                    None => literal_default(&arguments[0]),
                };
                if !matches!(ty, Type::Float(_)) {
                    return fail(
                        line,
                        "C1",
                        format!(
                            "`Δ {operation}(…)` decides the conversion of a float, and its operand is {ty}; an integer converts as an expression, `{operation}(…)`"
                        ),
                    );
                }
                let operand = typer.build(&arguments[0], &ty)?;
                let contract = vec![
                    Alternative {
                        name: "truncated".to_string(),
                        fields: vec![Parameter {
                            name: "value".to_string(),
                            ty: Type::Int(target),
                            origins: Vec::new(),
                            held: Vec::new(),
                        }],
                        condition: None,
                    },
                    Alternative {
                        name: "outside".to_string(),
                        fields: Vec::new(),
                        condition: None,
                    },
                ];
                Ok((
                    0,
                    Operation::Builtin {
                        op: BuiltinOp::Truncate(target),
                        target: None,
                        contract: contract.clone(),
                    },
                    vec![operand],
                    contract,
                ))
            }
            _ => fail(line, "C1", format!("`{operation}` is not a control")),
        }
    }

    /// [C4] The type of the captured result of the operation `name`, whose
    /// contract is `contract`. A control has the type that was registered with
    /// its signature. A built-in operation has a type for each contract that it
    /// has in the program, the second with the types in its name (RO20). No
    /// outcome of another name is ever taken because its fields are the same
    /// (RS64).
    fn intern_outcome_for_contract(&mut self, name: &str, contract: &[Alternative]) -> OutcomeId {
        let outcomes = &self.globals.outcomes;
        let same = |id: &OutcomeId| same_contract(&outcomes[*id].alternatives, contract);
        if let Some(&id) = self.globals.outcome_ids.get(name).filter(|id| same(id)) {
            return id;
        }
        let earlier = self.globals.captured.entry(name.to_string()).or_default();
        if let Some(&id) = earlier.iter().find(|id| same(id)) {
            return id;
        }
        // The name is for messages alone: no type is written with it.
        let mut shown = name.to_string();
        if !earlier.is_empty() || self.globals.outcome_ids.contains_key(name) {
            let fields = contract.iter().flat_map(|alternative| &alternative.fields);
            let types: Vec<String> = fields.map(|field| field.ty.to_string()).collect();
            shown = format!("{name}⟨{}⟩", types.join(", "));
        }
        let id = outcomes.len();
        earlier.push(id);
        let mut fields = contract.iter().flat_map(|alternative| &alternative.fields);
        let fault_releasable = fields.all(|field| self.globals.is_fault_releasable(&field.ty));
        self.globals.outcomes.push(OutcomeDef {
            name: shown,
            public: false,
            fault_releasable,
            alternatives: contract.to_vec(),
        });
        id
    }

    fn command(&mut self, command: &syntax::Command, line: u32) -> Result<Command, Error> {
        match command {
            syntax::Command::Bind {
                mutable,
                name,
                ty,
                value,
            } => {
                // [W10], [W11], [W12]: task set local `~x : tasks⟨f⟩ := tasks⟨f⟩()`.
                let task_ty_prod = match ty {
                    Some(Type::TasksNamed(p)) | Some(Type::Tasks(_, p)) => Some(p.as_str()),
                    _ => None,
                };
                let task_val_prod = match value {
                    syntax::Expr::TasksEmpty(p) => Some(p.as_str()),
                    _ => None,
                };
                if task_ty_prod.is_some() || task_val_prod.is_some() {
                    if !self.in_async_body() {
                        return fail(
                            line,
                            "W10",
                            "`tasks⟨f⟩()` occurs only in the body of an `async control` or the protected work of an `async boundary`",
                        );
                    }
                    if !*mutable {
                        return fail(
                            line,
                            "W11",
                            format!("task set `{name}` must be declared mutable (`~{name}`)"),
                        );
                    }
                    let Some(val_prod) = task_val_prod else {
                        return fail(
                            line,
                            "W11",
                            format!("task set `{name}` must be initialized with `tasks⟨f⟩()`"),
                        );
                    };
                    if let Some(ty_prod) = task_ty_prod
                        && ty_prod != val_prod
                    {
                        return fail(
                            line,
                            "TK1",
                            format!(
                                "task set `{name}` has type `tasks⟨{ty_prod}⟩`, and `tasks⟨{val_prod}⟩()` is given"
                            ),
                        );
                    }
                    let Some(&pid) = self.globals.control_ids.get(val_prod) else {
                        return fail(
                            line,
                            "W10",
                            format!(
                                "producer `{val_prod}` of `tasks⟨{val_prod}⟩` is not a control"
                            ),
                        );
                    };
                    if !self.controls[pid].is_async || self.control_is_external[pid] {
                        return fail(
                            line,
                            "W10",
                            format!(
                                "producer `{val_prod}` of `tasks⟨{val_prod}⟩` must be a defined `async control`"
                            ),
                        );
                    }
                    if self.controls[pid]
                        .contract
                        .iter()
                        .any(|a| a.name == "empty")
                    {
                        return fail(
                            line,
                            "W12",
                            format!(
                                "producer `{val_prod}` may not declare an alternative named `empty`"
                            ),
                        );
                    }
                    if self
                        .frames
                        .last()
                        .is_some_and(|frame| frame.names.contains_key(name))
                    {
                        return fail(
                            line,
                            "W11",
                            format!("task set `{name}` may only be bound once"),
                        );
                    }
                    let task_ty = Type::Tasks(pid, val_prod.to_string());
                    let var = self.declare(name, task_ty.clone(), true, line)?;
                    return Ok(Command::Bind {
                        var,
                        value: Expr::TasksEmpty(pid, task_ty),
                    });
                }

                let resolved_ty = match ty {
                    Some(t) => Some(self.globals.resolve_type(t, true, false, line)?),
                    None => None,
                };
                if let Some(written) = resolved_ty
                    .as_ref()
                    .filter(|t| self.globals.lends_a_view(t))
                {
                    return refuse_lent_view(line, written);
                }
                let known = self
                    .frames
                    .last()
                    .and_then(|frame| frame.names.get(name))
                    .copied();
                let expected = resolved_ty.or_else(|| known.map(|id| self.vars[id].ty.clone()));
                let typer = self.typer(Mode::Expression, line);
                let value = match expected {
                    Some(expected) => typer.build(value, &expected)?,
                    None => typer.infer(value)?,
                };
                let var = self.declare(name, value.ty(), *mutable, line)?;
                Ok(Command::Bind { var, value })
            }
            syntax::Command::Unpack {
                struct_name,
                names,
                value,
            } => {
                // A generic struct is taken apart as the instance that the
                // value is ([U24]).
                let struct_name = &*if self
                    .globals
                    .instances
                    .generic_at(struct_name, TemplateUse::Data(None))
                {
                    match self.typer(Mode::Expression, line).kind(value)? {
                        Some(Type::Struct(_, instance))
                            if self.globals.instances.instance_of(&instance, struct_name) =>
                        {
                            Cow::Owned(instance)
                        }
                        _ => {
                            return fail(
                                line,
                                "U20",
                                format!("the value taken apart is no instance of `{struct_name}`"),
                            );
                        }
                    }
                } else {
                    Cow::Borrowed(struct_name.as_str())
                };
                let Some(&sid) = self.globals.struct_ids.get(struct_name) else {
                    return fail(
                        line,
                        "C1",
                        format!("`{struct_name}` is not a declared struct"),
                    );
                };
                let expected = Type::Struct(sid, struct_name.to_string());
                let value = self.typer(Mode::Expression, line).build(value, &expected)?;
                let field_types: Vec<Type> = self.globals.structs[sid]
                    .fields
                    .iter()
                    .map(|f| f.ty.clone())
                    .collect();
                if names.len() != field_types.len() {
                    return fail(
                        line,
                        "C1",
                        format!(
                            "struct `{struct_name}` has {} fields, and {} names are given",
                            field_types.len(),
                            names.len()
                        ),
                    );
                }
                let mut vars = Vec::with_capacity(names.len());
                for (name, fty) in names.iter().zip(field_types) {
                    vars.push(self.declare(name, fty, false, line)?);
                }
                Ok(Command::Unpack {
                    struct_id: sid,
                    vars,
                    value,
                })
            }
            syntax::Command::Capture {
                mutable,
                name,
                ty,
                mode,
                operation,
                arguments,
            } => {
                let (_, op_kind, built_args, contract) =
                    self.resolve_operation(*mode, true, operation, arguments, line)?;
                // [T6]: outcome<K> is allowed only when no payload of K contains a borrow or view.
                for alt in &contract {
                    for f in &alt.fields {
                        if self.globals.contains_borrow_or_view(&f.ty) {
                            return fail(
                                line,
                                "T6",
                                "`outcome⟨K⟩` is not allowed when a payload contains a borrow or view",
                            );
                        }
                    }
                }
                let outcome_id = self.intern_outcome_for_contract(operation, &contract);
                let out_ty =
                    Type::Outcome(outcome_id, self.globals.outcomes[outcome_id].name.clone());
                if let Some(written_ty) = ty {
                    let resolved_written =
                        self.globals.resolve_type(written_ty, true, false, line)?;
                    if resolved_written != out_ty {
                        return fail(
                            line,
                            "C4",
                            format!(
                                "captured outcome has type {out_ty}, and {resolved_written} is written"
                            ),
                        );
                    }
                }
                let var = self.declare(name, out_ty, *mutable, line)?;
                Ok(Command::Capture {
                    var,
                    outcome_id,
                    operation: op_kind,
                    arguments: built_args,
                })
            }
            syntax::Command::Assign { name, value } => {
                if matches!(value, syntax::Expr::Borrow(_, _)) {
                    return fail(line, "W8", "an assignment never takes a borrow");
                }
                let Some((VarRef::Local(var), ty)) = self.find(name) else {
                    return fail(line, "C1", format!("`{name}` is not a name here"));
                };
                if matches!(ty, Type::Ref(BorrowMode::Shared, _)) {
                    return fail(
                        line,
                        "W8",
                        format!("shared borrow `{name}` cannot be assigned"),
                    );
                }
                if self.globals.is_view(&ty) {
                    return fail(line, "W8", format!("view `{name}` cannot be assigned"));
                }
                if matches!(ty, Type::Tasks(_, _)) {
                    return fail(line, "W11", format!("task set `{name}` cannot be assigned"));
                }
                let through_exc = matches!(ty, Type::Ref(BorrowMode::Exclusive, _));
                if !self.vars[var].mutable && !through_exc {
                    return fail(line, "C1", format!("`{name}` is not a mutable place"));
                }
                let target_ty = ty.deref_type().clone();
                let value = self
                    .typer(Mode::Expression, line)
                    .build(value, &target_ty)?;
                if self.globals.contains_borrow_or_view(&value.ty()) {
                    return fail(line, "W8", "an assignment never takes a borrow or view");
                }
                Ok(Command::Assign { var, value })
            }
            syntax::Command::AssignPlace { target, value } => {
                if matches!(value, syntax::Expr::Borrow(_, _)) {
                    return fail(line, "W8", "an assignment never takes a borrow");
                }
                let typer = self.typer(Mode::Expression, line);
                let (place, through_exc) = typer.resolve_target(target)?;
                if !self.is_mutable_place(&place, through_exc) {
                    return fail(
                        line,
                        "C1",
                        format!("`{}` is not a mutable place", self.vars[place.root].name),
                    );
                }
                let value = typer.build(value, &place.ty)?;
                if self.globals.contains_borrow_or_view(&value.ty()) {
                    return fail(line, "W8", "an assignment never takes a borrow or view");
                }
                Ok(Command::AssignPlace {
                    target: place,
                    value,
                })
            }
            syntax::Command::Oblige(formula) => Ok(Command::Oblige(
                self.typer(Mode::Formula, line)
                    .build(formula, &Type::Bool)?,
            )),
            syntax::Command::Test { site, condition } => {
                let condition = self
                    .typer(Mode::Expression, line)
                    .build(condition, &Type::Bool)?;
                let id = self.new_site(site, vec!["true".into(), "false".into()], line)?;
                self.frame().sites.insert(site.clone(), id);
                Ok(Command::Test {
                    site: id,
                    condition,
                })
            }
            syntax::Command::Decide {
                site,
                mode,
                operation,
                arguments,
                arms,
            } => self.decide(site, *mode, operation, arguments, arms, line),
            syntax::Command::First {
                site,
                operands,
                arms,
            } => self.first(site, operands, arms, line),
            syntax::Command::Loop {
                site,
                name,
                parameters,
                invariant,
                body,
                arms,
            } => self.looping(site, name, parameters, invariant.as_ref(), body, arms, line),
            syntax::Command::Boundary {
                site,
                body,
                captures,
                message,
                contingency,
            } => {
                if self.in_contingency() {
                    return fail(
                        line,
                        if self.lexical_contingency().is_some() {
                            "F5"
                        } else {
                            "F6"
                        },
                        "a contingency protects no new work: a boundary does not occur in it",
                    );
                }
                self.lexical_boundary(site, body, captures, message.as_deref(), contingency, line)
            }
            syntax::Command::Supervise {
                boundary,
                arguments,
            } => {
                if self.in_contingency() {
                    return fail(
                        line,
                        if self.lexical_contingency().is_some() {
                            "F5"
                        } else {
                            "F6"
                        },
                        "a contingency supervises nothing",
                    );
                }
                let Some(&bid) = self.globals.boundary_ids.get(boundary.as_str()) else {
                    return fail(line, "C1", format!("`{boundary}` is not a named boundary"));
                };
                if self.boundaries[bid].is_async && !self.in_async_body() {
                    return fail(
                        line,
                        "W10",
                        format!(
                            "supervision of async boundary `{boundary}` requires an async body"
                        ),
                    );
                }
                let types: Vec<Type> = self.boundaries[bid]
                    .parameters
                    .iter()
                    .map(|p| p.ty.clone())
                    .collect();
                let built_args = self.arguments(
                    &format!("boundary `{boundary}`"),
                    arguments,
                    &types,
                    "C1",
                    line,
                )?;
                Ok(Command::Supervise {
                    boundary: bid,
                    arguments: built_args,
                })
            }
            syntax::Command::Spawn {
                control,
                arguments,
                set,
            } => {
                if !self.in_async_body() {
                    return fail(
                        line,
                        "W10",
                        "`spawn` occurs only in the body of an `async control` or the protected work of an `async boundary`",
                    );
                }
                let Some(&callee) = self.globals.control_ids.get(control.as_str()) else {
                    return fail(line, "C1", format!("`{control}` is not a control"));
                };
                if !self.controls[callee].is_async || self.control_is_external[callee] {
                    return fail(
                        line,
                        "W10",
                        format!("`spawn {control}` requires a defined `async control`"),
                    );
                }
                self.invocable(callee, line)?;
                let Some((VarRef::Local(set_var), set_ty)) = self.find(set) else {
                    return fail(line, "TK1", format!("`{set}` is not a task set in scope"));
                };
                let Type::Tasks(prod_id, prod_name) = set_ty else {
                    return fail(
                        line,
                        "TK1",
                        format!("`spawn … into {set}` requires a task set, found {set_ty}"),
                    );
                };
                if prod_id != callee {
                    return fail(
                        line,
                        "TK1",
                        format!(
                            "`{set}` has type `tasks⟨{prod_name}⟩`, and cannot spawn `{control}`"
                        ),
                    );
                }
                let types: Vec<Type> = self.controls[callee]
                    .parameters
                    .iter()
                    .map(|p| p.ty.clone())
                    .collect();
                let built_args = self.arguments(
                    &format!("`spawn {control}`"),
                    arguments,
                    &types,
                    "TK1",
                    line,
                )?;
                Ok(Command::Spawn {
                    control: callee,
                    arguments: built_args,
                    set: set_var,
                })
            }
            syntax::Command::Cancel { set } => {
                if !self.in_async_body() {
                    return fail(
                        line,
                        "W10",
                        "`cancel` occurs only in the body of an `async control` or the protected work of an `async boundary`",
                    );
                }
                let Some((VarRef::Local(set_var), set_ty)) = self.find(set) else {
                    return fail(line, "TK1", format!("`{set}` is not a task set in scope"));
                };
                if !matches!(set_ty, Type::Tasks(_, _)) {
                    return fail(
                        line,
                        "TK1",
                        format!("`cancel {set}` requires a task set, found {set_ty}"),
                    );
                }
                Ok(Command::Cancel { set: set_var })
            }
            syntax::Command::Again { name, arguments } => {
                let Some(frame) = Self::loop_frame(self.visible(), name) else {
                    if Self::loop_frame(self.frames.iter().rev(), name).is_some() {
                        return fail(
                            line,
                            "F5",
                            format!(
                                "a contingency does not go round the loop `{name}` again as its body does; `recover ↑ {name}` restarts it"
                            ),
                        );
                    }
                    return fail(
                        line,
                        "W3",
                        format!("`↑ {name}` is not inside the loop `{name}`"),
                    );
                };
                let body = frame.body;
                let looping = frame.looping.as_ref().expect("a loop frame");
                let types: Vec<Type> = looping
                    .parameters
                    .iter()
                    .map(|var| self.vars[*var].ty.clone())
                    .collect();
                let arguments =
                    self.arguments(&format!("the loop `{name}`"), arguments, &types, "C1", line)?;
                Ok(Command::Again { body, arguments })
            }
            syntax::Command::Leave {
                alternative,
                payload,
            } => {
                let typer = self.typer(Mode::Expression, line);
                let mut kinds = Vec::new();
                for operand in payload {
                    kinds.push(typer.leave_kind(operand)?);
                }
                let mut built = Vec::new();
                for (operand, kind) in payload.iter().zip(&kinds) {
                    built.push(match kind {
                        Some(ty) => self
                            .arguments(
                                "the alternative",
                                std::slice::from_ref(operand),
                                std::slice::from_ref(ty),
                                "C3",
                                line,
                            )?
                            .pop(),
                        None => None,
                    });
                }
                let body = self.frames.last().expect("a frame").body;
                let statement = self.bodies[body].statements.len();
                // [W3]: the innermost loop, through `B₁` of the boundaries
                // in its body. A contingency does not leave the loop of its
                // boundary ([E-Contingency]).
                let innermost = self
                    .frames
                    .iter()
                    .rposition(|frame| frame.looping.is_some() || frame.part != Part::Work)
                    .filter(|index| self.frames[*index].looping.is_some());
                let Some(looping) = innermost.and_then(|index| self.frames[index].looping.as_mut())
                else {
                    return fail(line, "W3", "`□` is not inside a loop body");
                };
                let Some(index) = looping
                    .alternatives
                    .iter()
                    .position(|name| name == alternative)
                else {
                    return fail(
                        line,
                        "C3",
                        format!("the loop statement does not list the alternative `{alternative}`"),
                    );
                };
                if looping.arity[index] != payload.len() {
                    return fail(
                        line,
                        "C3",
                        format!(
                            "`{alternative}` has {} payload names at the loop statement, and {} values leave",
                            looping.arity[index],
                            payload.len()
                        ),
                    );
                }
                looping.leaves.push(PendingLeave {
                    body,
                    statement,
                    alternative: index,
                    kinds,
                    payload: payload.clone(),
                    built,
                    line,
                });
                Ok(Command::Leave {
                    alternative: index,
                    payload: Vec::new(),
                })
            }
            syntax::Command::Exit {
                alternative,
                payload,
            } => {
                let Some(control_id) = self.control else {
                    return fail(line, "F6", "`■` is not allowed inside a named boundary");
                };
                if self.lexical_contingency().is_some() {
                    return fail(
                        line,
                        "F5",
                        "a contingency does not exit: it ends with `recover ↑ ℓ`, `escalate`, `fault` or `terminate n`",
                    );
                }
                let contract = &self.controls[control_id].contract;
                let Some(index) = contract.iter().position(|entry| entry.name == *alternative)
                else {
                    return fail(
                        line,
                        "C3",
                        format!("`{alternative}` is not an alternative of the control's contract"),
                    );
                };
                let types: Vec<Type> = contract[index]
                    .fields
                    .iter()
                    .map(|field| field.ty.clone())
                    .collect();
                let payload = self.arguments(
                    &format!("the alternative `{alternative}`"),
                    payload,
                    &types,
                    "C3",
                    line,
                )?;
                Ok(Command::Exit {
                    alternative: index,
                    payload,
                })
            }
            syntax::Command::Fault { message, assumed } => {
                let message = self
                    .typer(Mode::Expression, line)
                    .build(message, &Type::String)?;
                Ok(Command::Fault {
                    message,
                    assumed: *assumed,
                })
            }
            syntax::Command::Impossible => Ok(Command::Impossible),
            syntax::Command::Terminate(None) => {
                if self.lexical_contingency().is_some() {
                    return fail(
                        line,
                        "F5",
                        "the contingency of a lexical boundary does not let its control go on: it ends with `recover ↑ ℓ`, `escalate`, `fault` or `terminate n`",
                    );
                }
                if self.unit == Unit::Control {
                    return fail(
                        line,
                        "F6",
                        "`terminate` ends a body of a named boundary and occurs nowhere else",
                    );
                }
                Ok(Command::Terminate(None))
            }
            syntax::Command::Terminate(Some(status)) => {
                let outermost = !self.frames.iter().any(|frame| frame.part == Part::Work);
                if self.unit != Unit::Control || self.lexical_contingency().is_none() || !outermost
                {
                    return fail(
                        line,
                        "F5",
                        "`terminate n` occurs only in the contingency of a lexical boundary of an entry control, and that boundary is inside no other",
                    );
                }
                let status = match status {
                    syntax::Expr::Integer(value) => {
                        value.to_i128().filter(|n| (0..=255).contains(n))
                    }
                    _ => None,
                };
                let Some(status) = status else {
                    return fail(
                        line,
                        "F5",
                        "the status of `terminate` is a literal from 0 to 255",
                    );
                };
                Ok(Command::Terminate(Some(status as u8)))
            }
            syntax::Command::Escalate => {
                if !self.in_contingency() {
                    return fail(
                        line,
                        "F5",
                        "`escalate` is only allowed inside a contingency body",
                    );
                }
                Ok(Command::Escalate)
            }
            syntax::Command::Recover { loop_name } => {
                let Some(contingency) = self.lexical_contingency() else {
                    return fail(
                        line,
                        "F5",
                        "`recover` is only allowed inside a lexical contingency body",
                    );
                };
                // The loop encloses the boundary: it is around the contingency.
                let Some(frame) =
                    Self::loop_frame(self.frames[..contingency].iter().rev(), loop_name)
                else {
                    return fail(
                        line,
                        "F5",
                        format!("`recover ↑ {loop_name}` names no loop that encloses its boundary"),
                    );
                };
                Ok(Command::Recover { body: frame.body })
            }
        }
    }

    fn decide(
        &mut self,
        site: &str,
        mode: syntax::CallMode,
        operation: &str,
        arguments: &[syntax::Expr],
        arms: &[syntax::Arm],
        line: u32,
    ) -> Result<Command, Error> {
        let (callee_id, op_kind, built_args, contract) =
            self.resolve_operation(mode, false, operation, arguments, line)?;
        let mut listed = Vec::new();
        for arm in arms {
            let Some(index) = contract
                .iter()
                .position(|entry| entry.name == arm.alternative)
            else {
                return fail(
                    line,
                    "C2",
                    format!(
                        "`{}` is not an alternative of `{operation}`",
                        arm.alternative
                    ),
                );
            };
            if listed.contains(&index) {
                return fail(
                    line,
                    "C2",
                    format!("the alternative `{}` is listed twice", arm.alternative),
                );
            }
            if arm.names.len() != contract[index].fields.len() {
                return fail(
                    line,
                    "C2",
                    format!(
                        "`{}` has {} payload fields, and {} names are given",
                        arm.alternative,
                        contract[index].fields.len(),
                        arm.names.len()
                    ),
                );
            }
            listed.push(index);
        }
        let names = arms.iter().map(|arm| arm.alternative.clone()).collect();
        let id = self.new_site(site, names, line)?;
        let mut built = Vec::new();
        for (arm, index) in arms.iter().zip(&listed) {
            let mut vars = Vec::new();
            for (name, field) in arm.names.iter().zip(&contract[*index].fields) {
                vars.push(self.declare(name, field.ty.clone(), false, line)?);
            }
            built.push(Arm {
                alternative: *index,
                vars,
            });
        }
        self.frame().sites.insert(site.to_string(), id);
        Ok(Command::Decide {
            site: id,
            operation: callee_id,
            op_kind,
            arguments: built_args,
            arms: built,
        })
    }

    /// `d : Δ await first {F₁ … Fₙ} ▸ cancelled {}` ([W18], [E-First]).
    /// The operations are resolved before any payload name is declared:
    /// every operand is evaluated where the form is, and none of them sees
    /// what another selects.
    fn first(
        &mut self,
        site: &str,
        operands: &[syntax::FirstOperand],
        arms: &[syntax::Arm],
        line: u32,
    ) -> Result<Command, Error> {
        if !self.in_async_body() {
            return fail(
                line,
                "W10",
                "`await first` occurs only in the body of an `async control` or the protected work of an `async boundary`",
            );
        }
        if operands.is_empty() {
            return fail(line, "W18", "`await first` has at least one operand");
        }
        let mut resolved = Vec::with_capacity(operands.len());
        let mut sets: Vec<VarId> = Vec::new();
        for operand in operands {
            let operation = operand.operation.as_str();
            if operand.mode == syntax::CallMode::Await
                && let Some(&callee) = self.globals.control_ids.get(operation)
            {
                let control = &self.controls[callee];
                let refused = if !self.control_is_external[callee] {
                    Some(
                        "a defined control is no operand of `await first`: to end one in the middle is a stop, which the language keeps for the members of a set",
                    )
                } else if !control.is_async {
                    Some("an `extern control` that is not `async` is no operand of `await first`")
                } else if !control.is_cancellable() {
                    Some(
                        "an `extern async control` that does not list `cancelled` is no operand of `await first`, since the form withdraws the operations that lose",
                    )
                } else {
                    None
                };
                if let Some(why) = refused {
                    return fail(line, "W18", format!("`{operation}`: {why}"));
                }
            }
            let (_, op_kind, arguments, contract) =
                self.resolve_operation(operand.mode, false, operation, &operand.arguments, line)?;
            if let Operation::AwaitNext(set, _) = op_kind {
                if sets.contains(&set) {
                    return fail(
                        line,
                        "W18",
                        format!(
                            "the set `{operation}` is the operand of two `next` of one `await first`"
                        ),
                    );
                }
                sets.push(set);
            }
            let name = match op_kind {
                Operation::AwaitNext(..) => "next",
                _ => operation,
            };
            let mut listed = Vec::new();
            for arm in &operand.arms {
                // The cancellation of an operation of the host and of
                // `take` is the form's. `next` is not cancellable: a
                // `cancelled` of its producer is what a member exited with.
                if arm.alternative == "cancelled" && !matches!(op_kind, Operation::AwaitNext(..)) {
                    return fail(
                        line,
                        "W18",
                        format!(
                            "`cancelled` of `{name}` is not written in `await first`: the form has a `cancelled` of its own"
                        ),
                    );
                }
                let Some(index) = contract
                    .iter()
                    .position(|entry| entry.name == arm.alternative)
                else {
                    return fail(
                        line,
                        "C2",
                        format!("`{}` is not an alternative of `{name}`", arm.alternative),
                    );
                };
                if listed.contains(&index) {
                    return fail(
                        line,
                        "C2",
                        format!("the alternative `{}` is listed twice", arm.alternative),
                    );
                }
                if arm.names.len() != contract[index].fields.len() {
                    return fail(
                        line,
                        "C2",
                        format!(
                            "`{}` has {} payload fields, and {} names are given",
                            arm.alternative,
                            contract[index].fields.len(),
                            arm.names.len()
                        ),
                    );
                }
                listed.push(index);
            }
            resolved.push((operand, op_kind, arguments, contract, listed));
        }
        let mut form_arms = Vec::new();
        for arm in arms {
            if arm.alternative != FIRST_ALTERNATIVES[0] {
                return fail(
                    line,
                    "C2",
                    format!(
                        "`{}` is not an alternative of `await first`, whose one alternative is `cancelled`",
                        arm.alternative
                    ),
                );
            }
            if !form_arms.is_empty() {
                return fail(line, "C2", "the alternative `cancelled` is listed twice");
            }
            if !arm.names.is_empty() {
                return fail(
                    line,
                    "C2",
                    format!(
                        "`cancelled` has no payload, and {} names are given",
                        arm.names.len()
                    ),
                );
            }
            form_arms.push(Arm {
                alternative: 0,
                vars: Vec::new(),
            });
        }
        let mut built = Vec::with_capacity(resolved.len());
        let mut sites = Vec::with_capacity(resolved.len() + 1);
        for (operand, op_kind, arguments, contract, listed) in resolved {
            let names = operand
                .arms
                .iter()
                .map(|arm| arm.alternative.clone())
                .collect();
            let id = self.new_site(&operand.site, names, line)?;
            let mut operand_arms = Vec::with_capacity(listed.len());
            for (arm, index) in operand.arms.iter().zip(&listed) {
                let mut vars = Vec::new();
                for (name, field) in arm.names.iter().zip(&contract[*index].fields) {
                    vars.push(self.declare(name, field.ty.clone(), false, line)?);
                }
                operand_arms.push(Arm {
                    alternative: *index,
                    vars,
                });
            }
            sites.push((operand.site.clone(), id));
            built.push(FirstOperand {
                site: id,
                op_kind,
                arguments,
                arms: operand_arms,
            });
        }
        let names = arms.iter().map(|arm| arm.alternative.clone()).collect();
        let id = self.new_site(site, names, line)?;
        sites.push((site.to_string(), id));
        for (name, id) in sites {
            self.frame().sites.insert(name, id);
        }
        Ok(Command::First {
            site: id,
            operands: built,
            arms: form_arms,
        })
    }

    fn lexical_boundary(
        &mut self,
        site: &str,
        body: &[syntax::Statement],
        captures: &[String],
        message: Option<&str>,
        contingency: &[syntax::Statement],
        line: u32,
    ) -> Result<Command, Error> {
        let mut capture_vars = Vec::with_capacity(captures.len());
        let mut capture_types = Vec::with_capacity(captures.len());
        let mut seen = HashSet::new();
        for cap in captures {
            if !seen.insert(cap.as_str()) {
                return fail(
                    line,
                    "F5",
                    format!("`{cap}` is listed twice in contingency captures"),
                );
            }
            let Some((VarRef::Local(var), ty)) = self.find(cap) else {
                return fail(line, "C1", format!("`{cap}` is not a name here"));
            };
            if self.globals.contains_borrow_or_view(&ty) {
                return fail(
                    line,
                    "F5",
                    format!("captured name `{cap}` in boundary must own its value"),
                );
            }
            if matches!(ty, Type::Tasks(_, _)) {
                return fail(
                    line,
                    "W11",
                    format!("task set `{cap}` cannot be moved into a boundary contingency"),
                );
            }
            if matches!(ty, Type::Callable(_)) {
                return fail(
                    line,
                    "W14",
                    format!(
                        "`{cap}` has a callable type, and is not taken into the care of a boundary"
                    ),
                );
            }
            capture_vars.push(var);
            capture_types.push((cap.clone(), ty));
        }

        let site_id = self.new_site(site, vec!["done".to_string()], line)?;
        let parent = self.frame().body;

        // 1. Resolve `B₁` (`body`).
        self.bodies.push(Body {
            statements: Vec::new(),
            parent: Some(parent),
            head: None,
        });
        let b1_id = self.bodies.len() - 1;
        // [F5]: `B₁` does not mention the parameters of a loop that the
        // contingency restarts, so that they are at `recover` what they
        // were when the boundary was entered.
        let mut restarted = Vec::new();
        recovers(contingency, &mut restarted);
        let unprotected = self.protected.len();
        for name in &restarted {
            if let Some(frame) = Self::loop_frame(self.frames.iter().rev(), name) {
                let parameters = frame
                    .looping
                    .as_ref()
                    .expect("a loop frame")
                    .parameters
                    .clone();
                self.protected.extend(parameters);
            }
        }
        self.frames.push(Frame::new(b1_id, Part::Work));
        self.statements(body)?;
        let finished_b1 = self.frames.pop().expect("boundary frame");
        self.protected.truncate(unprotected);
        self.frame().nested.extend(finished_b1.names.into_keys());
        self.frame().nested.extend(finished_b1.nested);

        // 2. Resolve `B₂` (`contingency`).
        self.bodies.push(Body {
            statements: Vec::new(),
            parent: Some(parent),
            head: None,
        });
        let b2_id = self.bodies.len() - 1;
        self.frames.push(Frame::new(b2_id, Part::Contingency));
        let mut contingency_vars = Vec::with_capacity(capture_types.len());
        for (cap_name, cap_ty) in capture_types {
            let var = self.vars.len();
            self.vars.push(Var {
                name: cap_name.clone(),
                ty: cap_ty,
                mutable: false,
                body: b2_id,
            });
            self.frame().names.insert(cap_name, var);
            contingency_vars.push(var);
        }
        let message_var = if let Some(msg) = message {
            let var = self.vars.len();
            self.vars.push(Var {
                name: msg.to_string(),
                ty: Type::String,
                mutable: false,
                body: b2_id,
            });
            self.frame().names.insert(msg.to_string(), var);
            Some(var)
        } else {
            None
        };
        self.statements(contingency)?;
        let _finished_b2 = self.frames.pop().expect("contingency frame");

        self.frame().sites.insert(site.to_string(), site_id);
        Ok(Command::Boundary {
            site: site_id,
            body: b1_id,
            captures: capture_vars,
            contingency_vars,
            message_var,
            contingency: b2_id,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn looping(
        &mut self,
        site: &str,
        name: &str,
        parameters: &[syntax::LoopParameter],
        invariant: Option<&syntax::Expr>,
        body: &[syntax::Statement],
        arms: &[syntax::Arm],
        line: u32,
    ) -> Result<Command, Error> {
        let mut resolved_params = Vec::with_capacity(parameters.len());
        let mut initial = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let rty = self
                .globals
                .resolve_type(&parameter.ty, true, false, line)?;
            if self.globals.lends_a_view(&rty) {
                return refuse_lent_view(line, &rty);
            }
            initial.push(
                self.typer(Mode::Expression, line)
                    .build(&parameter.initial, &rty)?,
            );
            resolved_params.push((parameter.name.clone(), rty, parameter.mutable));
        }
        let mut alternatives: Vec<String> = Vec::new();
        for arm in arms {
            if alternatives.contains(&arm.alternative) {
                return fail(
                    line,
                    "C3",
                    format!("the alternative `{}` is listed twice", arm.alternative),
                );
            }
            alternatives.push(arm.alternative.clone());
        }
        let id = self.new_site(site, alternatives.clone(), line)?;
        let parent = self.frame().body;
        self.bodies.push(Body {
            statements: Vec::new(),
            parent: Some(parent),
            head: None,
        });
        let inner = self.bodies.len() - 1;
        let mut frame = Frame::new(inner, Part::Plain);
        frame.looping = Some(LoopFrame {
            name: name.to_string(),
            parameters: Vec::new(),
            alternatives,
            arity: arms.iter().map(|arm| arm.names.len()).collect(),
            leaves: Vec::new(),
        });
        self.frames.push(frame);
        let mut vars = Vec::new();
        for (pname, pty, pmut) in resolved_params {
            if vars.iter().any(|var: &VarId| self.vars[*var].name == pname) {
                return fail(
                    line,
                    "W4",
                    format!("the loop parameter `{pname}` is named twice"),
                );
            }
            vars.push(self.declare(&pname, pty, pmut, line)?);
        }
        self.frame()
            .looping
            .as_mut()
            .expect("a loop frame")
            .parameters = vars.clone();
        let invariant = match invariant {
            Some(formula) => Some(
                self.typer(Mode::Formula, line)
                    .build(formula, &Type::Bool)?,
            ),
            None => None,
        };
        self.bodies[inner].head = Some(LoopHead {
            name: name.to_string(),
            site: id,
            parameters: vars,
            invariant,
        });
        self.statements(body)?;

        // All `□` of one alternative agree on the types of its payload ([C3]).
        let looping = self.frame().looping.take().expect("a loop frame");
        let mut types: Vec<Vec<Type>> = Vec::new();
        for (index, arm) in arms.iter().enumerate() {
            let leaves: Vec<&PendingLeave> = looping
                .leaves
                .iter()
                .filter(|leave| leave.alternative == index)
                .collect();
            if leaves.is_empty() {
                return fail(
                    line,
                    "C3",
                    format!(
                        "no `□` of the loop body uses the listed alternative `{}`",
                        arm.alternative
                    ),
                );
            }
            let mut row = Vec::new();
            for place in 0..arm.names.len() {
                let mut decided: Option<Type> = None;
                for leave in &leaves {
                    match (&decided, &leave.kinds[place]) {
                        (Some(a), Some(b)) if a != b => {
                            return fail(
                                leave.line,
                                "C3",
                                format!(
                                    "the `□ {}` statements differ in a payload type: {a} and {b}",
                                    arm.alternative
                                ),
                            );
                        }
                        (None, Some(b)) => decided = Some(b.clone()),
                        _ => {}
                    }
                }
                // Where no `□` gives the place a type, nothing expects one,
                // and a literal has its own: `u32`, or `f64` for a float
                // ([C1]). The `□` of the alternative agree on it ([C3]).
                if decided.is_none() {
                    for leave in &leaves {
                        let own = literal_default(&leave.payload[place]);
                        match &decided {
                            Some(a) if *a != own => {
                                return fail(
                                    leave.line,
                                    "C3",
                                    format!(
                                        "the `□ {}` statements differ in a payload type: {a} and {own}",
                                        arm.alternative
                                    ),
                                );
                            }
                            None => decided = Some(own),
                            _ => {}
                        }
                    }
                }
                row.push(decided.expect("a `□` of the alternative"));
            }
            types.push(row);
        }
        for leave in looping.leaves {
            let mut payload = Vec::new();
            let operands = leave.payload.iter().zip(leave.built);
            for (place, (operand, built)) in operands.enumerate() {
                payload.push(match built {
                    Some(expr) => expr,
                    // An operand without a type of its own is a literal,
                    // and takes the type that the others decided.
                    None => self
                        .arguments(
                            "the alternative",
                            std::slice::from_ref(operand),
                            std::slice::from_ref(&types[leave.alternative][place]),
                            "C3",
                            leave.line,
                        )?
                        .pop()
                        .expect("one operand"),
                });
            }
            self.bodies[leave.body].statements[leave.statement].command = Command::Leave {
                alternative: leave.alternative,
                payload,
            };
        }

        let finished = self.frames.pop().expect("a loop frame");
        let outer = self.frame();
        outer.nested.extend(finished.names.into_keys());
        outer.nested.extend(finished.nested);
        let mut bound = Vec::new();
        for (arm, row) in arms.iter().zip(&types) {
            let mut vars = Vec::new();
            for (name, ty) in arm.names.iter().zip(row) {
                vars.push(self.declare(name, ty.clone(), false, line)?);
            }
            bound.push(vars);
        }
        self.frame().sites.insert(site.to_string(), id);
        Ok(Command::Loop {
            site: id,
            body: inner,
            initial,
            arms: bound,
        })
    }
}

/// The loops that the `recover` statements of a body name, at any depth.
fn recovers(statements: &[syntax::Statement], out: &mut Vec<String>) {
    for statement in statements {
        match &statement.command {
            syntax::Command::Recover { loop_name } => {
                if !out.contains(loop_name) {
                    out.push(loop_name.clone());
                }
            }
            syntax::Command::Loop { body, .. } => recovers(body, out),
            syntax::Command::Boundary {
                body, contingency, ..
            } => {
                recovers(body, out);
                recovers(contingency, out);
            }
            _ => {}
        }
    }
}

/// Whether a body holds `terminate n` at any depth ([F5]).
fn ends_an_execution(statements: &[syntax::Statement]) -> bool {
    statements.iter().any(|statement| match &statement.command {
        syntax::Command::Terminate(Some(_)) => true,
        syntax::Command::Loop { body, .. } => ends_an_execution(body),
        syntax::Command::Boundary {
            body, contingency, ..
        } => ends_an_execution(body) || ends_an_execution(contingency),
        _ => false,
    })
}

/// Whether two contracts have the same alternatives in the same order, with
/// payloads of the same types. The names of the payloads and the conditions
/// may differ: a value of `outcome⟨K⟩` holds neither ([C4]).
fn same_contract(one: &[Alternative], other: &[Alternative]) -> bool {
    let types = |alternative: &Alternative| -> Vec<Type> {
        let fields = alternative.fields.iter();
        fields.map(|field| field.ty.clone()).collect()
    };
    one.len() == other.len()
        && (one.iter().zip(other)).all(|(a, b)| a.name == b.name && types(a) == types(b))
}

fn resolve_parameters(
    globals: &Globals<'_>,
    parameters: &[syntax::Parameter],
    allow_ref: bool,
    in_outcome: bool,
    line: u32,
    what: &str,
) -> Result<Vec<Parameter>, Error> {
    let out = resolve_lending_parameters(globals, parameters, allow_ref, in_outcome, line, what)?;
    if let Some(parameter) = out.iter().find(|p| globals.lends_a_view(&p.ty)) {
        return refuse_lent_view(line, &parameter.ty);
    }
    Ok(out)
}

/// [W6]: an exclusive borrow of a view is the type of a parameter of a
/// control, and of nothing else.
fn refuse_lent_view<T>(line: u32, ty: &Type) -> Result<T, Error> {
    fail(
        line,
        "W6",
        format!("`{ty}` lends a view, and only a parameter of a control has such a type"),
    )
}

/// [`resolve_parameters`] where an exclusive borrow of a view may stand: the
/// parameters of a control.
fn resolve_lending_parameters(
    globals: &Globals<'_>,
    parameters: &[syntax::Parameter],
    allow_ref: bool,
    in_outcome: bool,
    line: u32,
    what: &str,
) -> Result<Vec<Parameter>, Error> {
    let mut out: Vec<Parameter> = Vec::new();
    for parameter in parameters {
        if out.iter().any(|earlier| earlier.name == parameter.name) {
            return fail(
                line,
                "W4",
                format!("{what} `{}` is named twice", parameter.name),
            );
        }
        let ty = globals.resolve_type(&parameter.ty, allow_ref, in_outcome, line)?;
        out.push(Parameter {
            name: parameter.name.clone(),
            ty,
            origins: Vec::new(),
            held: Vec::new(),
        });
    }
    Ok(out)
}

/// The parameters of a control: those of [`resolve_parameters`], and of a
/// defined control that is not `async` also those of a callable type
/// ([W14]).
fn resolve_control_parameters(
    globals: &Globals<'_>,
    control: &syntax::Control,
) -> Result<Vec<Parameter>, Error> {
    let line = control.line;
    let (callables, plain): (Vec<_>, Vec<_>) = control
        .parameters
        .iter()
        .enumerate()
        .partition(|(_, parameter)| matches!(parameter.ty, Type::Callable(_)));
    if callables.is_empty() {
        return resolve_lending_parameters(
            globals,
            &control.parameters,
            true,
            false,
            line,
            "the parameter",
        );
    }
    if control.external || control.is_async {
        return fail(
            line,
            "W14",
            format!(
                "`{}` takes a callable parameter, and only a defined control that is not `async` does",
                control.name
            ),
        );
    }
    let plain: Vec<syntax::Parameter> = plain.into_iter().map(|(_, p)| p.clone()).collect();
    let mut resolved =
        resolve_lending_parameters(globals, &plain, true, false, line, "the parameter")?
            .into_iter();
    let mut out: Vec<Parameter> = Vec::with_capacity(control.parameters.len());
    for parameter in &control.parameters {
        if out.iter().any(|earlier| earlier.name == parameter.name) {
            return fail(
                line,
                "W4",
                format!("the parameter `{}` is named twice", parameter.name),
            );
        }
        let ty = match &parameter.ty {
            Type::Callable(callable) => globals.resolve_callable(callable, line)?,
            _ => resolved.next().expect("a resolved parameter").ty,
        };
        out.push(Parameter {
            name: parameter.name.clone(),
            ty,
            origins: Vec::new(),
            held: Vec::new(),
        });
    }
    Ok(out)
}

/// Whether a move mark of the text form stands on an expression that is
/// read. Its position decides whether an expression is consumed ([E-Var]):
/// the value of a bind, an operand given by value, a payload, a field of a
/// constructor. An operand of an operator, an argument of a function, the
/// base of a field or an index and the place of `len` or `clone` are read,
/// and a read moves nothing ([O3]).
fn marks_a_read(expr: &syntax::Expr, read: bool, consumes: &dyn Fn(&str) -> bool) -> bool {
    use syntax::Expr as E;
    match expr {
        E::Integer(_)
        | E::Float(_)
        | E::Boolean(_)
        | E::String(_)
        | E::Name(_)
        | E::Old(_)
        | E::EmptyMap
        | E::TasksEmpty(_)
        | E::Count(_) => false,
        E::Move(inner) => read || marks_a_read(inner, false, consumes),
        E::Struct(_, fields) | E::Variant(_, _, fields) | E::Vector(fields) => fields
            .iter()
            .any(|field| marks_a_read(field, false, consumes)),
        E::Box(inner) => marks_a_read(inner, false, consumes),
        E::Borrow(_, inner)
        | E::Field(inner, _)
        | E::Len(inner)
        | E::Clone(inner)
        | E::Unary(_, inner) => marks_a_read(inner, true, consumes),
        E::Slice(base, from, to) => {
            marks_a_read(base, true, consumes)
                || marks_a_read(from, true, consumes)
                || marks_a_read(to, true, consumes)
        }
        E::Index(left, right) | E::Binary(_, left, right) => {
            marks_a_read(left, true, consumes) || marks_a_read(right, true, consumes)
        }
        // A branch is consumed where the conditional is ([E-Cond]).
        E::Cond(_, condition, chosen, other) => {
            marks_a_read(condition, true, consumes)
                || marks_a_read(chosen, read, consumes)
                || marks_a_read(other, read, consumes)
        }
        // A function reads its arguments ([W5a]); `cell(e)` and
        // `contents(e)` consume theirs ([E-Cell]).
        E::Call(name, arguments) => {
            let read = !consumes(name);
            arguments
                .iter()
                .any(|argument| marks_a_read(argument, read, consumes))
        }
        // A lambda reads what it captures ([W15]).
        E::Lambda(_, body) => marks_a_read(body, true, consumes),
    }
}

fn calls(expr: &Expr, out: &mut Vec<FunctionId>) {
    match expr {
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::Var(_, _)
        | Expr::Old(_, _)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax => {}
        Expr::Move(inner, _)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner)
        | Expr::Field(inner, _, _, _)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Cell(inner, _)
        | Expr::Contents(inner, _)
        | Expr::Trim(inner) => calls(inner, out),
        Expr::Borrow(_, place, _) => {
            for step in &place.steps {
                match step {
                    PlaceStep::Index(idx, _) => calls(idx, out),
                    PlaceStep::Range(from, to, _) => {
                        calls(from, out);
                        calls(to, out);
                    }
                    PlaceStep::Field(..)
                    | PlaceStep::Unbox(_)
                    | PlaceStep::Bytes
                    | PlaceStep::Open(_) => {}
                }
            }
        }
        Expr::Index(base, idx, _) => {
            calls(base, out);
            calls(idx, out);
        }
        Expr::Struct(_, items, _)
        | Expr::Variant(_, _, items, _)
        | Expr::Vector(items, _)
        | Expr::TextJoin(items) => {
            for item in items {
                calls(item, out);
            }
        }
        Expr::Arithmetic(_, left, right, _)
        | Expr::FloatArithmetic(_, left, right, _)
        | Expr::Total(_, _, left, right, _)
        | Expr::Compare(_, left, right)
        | Expr::And(left, right)
        | Expr::ScalarBoundary(left, right)
        | Expr::Or(left, right) => {
            calls(left, out);
            calls(right, out);
        }
        Expr::Cond(_, condition, chosen, other, _) => {
            calls(condition, out);
            calls(chosen, out);
            calls(other, out);
        }
        Expr::Call(id, arguments, _) => {
            out.push(*id);
            for argument in arguments {
                calls(argument, out);
            }
        }
        Expr::Apply(_, arguments, _) | Expr::Lambda(_, arguments, _) => {
            for argument in arguments {
                calls(argument, out);
            }
        }
        Expr::Callee(_, _) => {}
    }
}

/// Checks that no struct or variant contains itself by value ([T1]).
fn check_type_cycles<'a>(
    globals: &Globals<'_>,
    source_structs: &[&'a syntax::StructDecl],
    source_variants: &[&'a syntax::VariantDecl],
    source_contracts: &[(&'a str, u32)],
    at: &Cell<&'a str>,
) -> Result<(), Error> {
    #[derive(Clone, Copy, PartialEq, Eq, Hash)]
    enum Node {
        Struct(StructId),
        Variant(VariantId),
        Outcome(OutcomeId),
    }

    fn collect_direct_deps(ty: &Type, deps: &mut Vec<Node>) {
        match ty {
            Type::Struct(id, _) => deps.push(Node::Struct(*id)),
            Type::Variant(id, _) => deps.push(Node::Variant(*id)),
            // A captured outcome holds its payload by value (RO13).
            Type::Outcome(id, _) => deps.push(Node::Outcome(*id)),
            // A cell is the value it holds ([E-Cell]), in no storage of
            // its own, so what its contents hold directly the cell does.
            Type::Cell(inner) => collect_direct_deps(inner, deps),
            // A struct does not contain itself in a promise or a future
            // ([T1]): what a link holds is of no size either.
            Type::Promise(inner) | Type::Future(inner) => collect_direct_deps(inner, deps),
            // A vector or map is heap-allocated, so `[V]` does not have infinite size,
            // though we still compute its kind via fixed point.
            _ => {}
        }
    }

    let mut edges: HashMap<Node, Vec<Node>> = HashMap::new();
    for (id, st) in globals.structs.iter().enumerate() {
        let mut deps = Vec::new();
        for f in &st.fields {
            collect_direct_deps(&f.ty, &mut deps);
        }
        edges.insert(Node::Struct(id), deps);
    }
    for (id, var) in globals.variants.iter().enumerate() {
        let mut deps = Vec::new();
        for c in &var.constructors {
            for f in &c.fields {
                collect_direct_deps(&f.ty, &mut deps);
            }
        }
        edges.insert(Node::Variant(id), deps);
    }
    for (id, outcome) in globals.outcomes.iter().enumerate() {
        let mut deps = Vec::new();
        for alternative in &outcome.alternatives {
            for f in &alternative.fields {
                collect_direct_deps(&f.ty, &mut deps);
            }
        }
        edges.insert(Node::Outcome(id), deps);
    }

    // In the order of the declarations, so that the first error is the same
    // from run to run.
    let mut starts: Vec<Node> = edges.keys().copied().collect();
    starts.sort_by_key(|node| match *node {
        Node::Struct(id) => (0, id),
        Node::Variant(id) => (1, id),
        Node::Outcome(id) => (2, id),
    });
    for start in starts {
        let mut pending = edges[&start].clone();
        let mut seen = HashSet::new();
        while let Some(next) = pending.pop() {
            if next == start {
                let (declared, line) = match start {
                    Node::Struct(id) => (source_structs[id].name.as_str(), source_structs[id].line),
                    Node::Variant(id) => {
                        (source_variants[id].name.as_str(), source_variants[id].line)
                    }
                    Node::Outcome(id) => source_contracts[id],
                };
                at.set(declared);
                let name = match start {
                    Node::Outcome(_) => format!("outcome⟨{declared}⟩"),
                    _ => declared.to_string(),
                };
                return fail(
                    line,
                    "T1",
                    format!("type `{name}` contains itself by value"),
                );
            }
            if seen.insert(next)
                && let Some(more) = edges.get(&next)
            {
                pending.extend(more.iter().copied());
            }
        }
    }
    Ok(())
}

/// Computes `kind`, `fault_releasable`, `holds_obligation`, `clonable`, and
/// `comparable` for all structs, variants, and outcomes ([T1] to [T3]).
/// [C1]: a float in the key type of a map is refused: a map orders its keys,
/// and IEEE's comparisons are no order.
fn float_key<T>(line: u32, key: &Type) -> Result<T, Error> {
    fail(
        line,
        "C1",
        format!("the key type {key} of a map holds a float, which has no order of its own"),
    )
}

/// [W16]: a cell in the key type of a map is refused: a map keeps its keys
/// in their order, and an opening would change one where it stands.
fn cell_key<T>(line: u32, key: &Type) -> Result<T, Error> {
    fail(
        line,
        "W16",
        format!(
            "the key type {key} of a map holds a cell, whose contents an opening would change \
             where the map keeps the key"
        ),
    )
}

/// [W17]: a promise or a future in the key type of a map is refused:
/// neither is compared ([C1]).
fn link_key<T>(line: u32, key: &Type) -> Result<T, Error> {
    fail(
        line,
        "W17",
        format!("the key type {key} of a map holds a promise or a future, which are not compared"),
    )
}

/// [W17]: what is promised has the kind `copy` or `drop`.
fn must_promised<T>(line: u32, found: &Type) -> Result<T, Error> {
    fail(
        line,
        "W17",
        format!(
            "`{found}` is of a type of the kind `must`: what is promised is `copy` or `drop`, since what was given and is not taken is destroyed with the future"
        ),
    )
}

fn compute_type_properties<'a>(
    globals: &mut Globals<'_>,
    source_structs: &[&'a syntax::StructDecl],
    source_variants: &[&'a syntax::VariantDecl],
    at: &Cell<&'a str>,
) -> Result<(), Error> {
    let rounds = globals.structs.len() + globals.variants.len() + globals.outcomes.len() + 2;
    for _ in 0..rounds {
        for sid in 0..globals.structs.len() {
            let is_copy = globals.structs[sid].is_copy;
            let is_view = globals.structs[sid].is_view;
            let mut max_kind = if is_copy || is_view {
                Kind::Copy
            } else {
                Kind::Drop
            };
            let mut fault_rel = true;
            let mut holds_ob = false;
            let mut clonable = !is_view;
            let mut comparable = !is_view;
            for i in 0..globals.structs[sid].fields.len() {
                let fty = globals.structs[sid].fields[i].ty.clone();
                max_kind = max_kind.max(globals.kind(&fty));
                fault_rel = fault_rel && globals.is_fault_releasable(&fty);
                holds_ob = holds_ob || globals.holds_obligation(&fty);
                clonable = clonable && globals.is_clonable(&fty);
                comparable = comparable && globals.is_comparable(&fty);
            }
            let st = &mut globals.structs[sid];
            st.kind = max_kind;
            st.fault_releasable = fault_rel;
            st.holds_obligation = holds_ob;
            st.clonable = clonable;
            st.comparable = comparable;
        }
        for vid in 0..globals.variants.len() {
            let is_copy = globals.variants[vid].is_copy;
            let mut max_kind = if is_copy { Kind::Copy } else { Kind::Drop };
            let mut fault_rel = true;
            let mut holds_ob = false;
            let mut clonable = true;
            let mut comparable = true;
            for c in 0..globals.variants[vid].constructors.len() {
                for f in 0..globals.variants[vid].constructors[c].fields.len() {
                    let fty = globals.variants[vid].constructors[c].fields[f].ty.clone();
                    max_kind = max_kind.max(globals.kind(&fty));
                    fault_rel = fault_rel && globals.is_fault_releasable(&fty);
                    holds_ob = holds_ob || globals.holds_obligation(&fty);
                    clonable = clonable && globals.is_clonable(&fty);
                    comparable = comparable && globals.is_comparable(&fty);
                }
            }
            let var = &mut globals.variants[vid];
            var.kind = max_kind;
            var.fault_releasable = fault_rel;
            var.holds_obligation = holds_ob;
            var.clonable = clonable;
            var.comparable = comparable;
        }
        for oid in 0..globals.outcomes.len() {
            let mut fault_rel = true;
            for a in 0..globals.outcomes[oid].alternatives.len() {
                for f in 0..globals.outcomes[oid].alternatives[a].fields.len() {
                    let fty = globals.outcomes[oid].alternatives[a].fields[f].ty.clone();
                    fault_rel = fault_rel && globals.is_fault_releasable(&fty);
                }
            }
            globals.outcomes[oid].fault_releasable = fault_rel;
        }
    }

    // [C1]: no declared field is a map whose key holds a float. The fields
    // are all resolved now, which they may not have been when a map type
    // naming a struct declared after it was.
    // [W17]: the same of a promise or a future in a key, and of what is
    // promised, whose kind is known now.
    globals.kinds_known = true;
    for (sid, st) in globals.structs.iter().enumerate() {
        at.set(&source_structs[sid].name);
        for field in &st.fields {
            if let Some(key) = globals.float_key_in(&field.ty) {
                return float_key(source_structs[sid].line, &key);
            }
            if let Some(key) = globals.cell_key_in(&field.ty) {
                return cell_key(source_structs[sid].line, &key);
            }
            if let Some(key) = globals.link_key_in(&field.ty) {
                return link_key(source_structs[sid].line, &key);
            }
            if let Some(found) = globals.must_promised_in(&field.ty) {
                return must_promised(source_structs[sid].line, &found);
            }
        }
    }
    for (vid, var) in globals.variants.iter().enumerate() {
        at.set(&source_variants[vid].name);
        for field in var.constructors.iter().flat_map(|c| c.fields.iter()) {
            if let Some(key) = globals.float_key_in(&field.ty) {
                return float_key(source_variants[vid].line, &key);
            }
            if let Some(key) = globals.cell_key_in(&field.ty) {
                return cell_key(source_variants[vid].line, &key);
            }
            if let Some(key) = globals.link_key_in(&field.ty) {
                return link_key(source_variants[vid].line, &key);
            }
            if let Some(found) = globals.must_promised_in(&field.ty) {
                return must_promised(source_variants[vid].line, &found);
            }
        }
    }

    // [T1], [G4b]: a `copy` struct or variant must have only `copy` components.
    // [W6]: a `view struct` may contain only borrows, other views, or `copy` types.
    for (sid, st) in globals.structs.iter().enumerate() {
        at.set(&source_structs[sid].name);
        if st.is_copy && st.kind != Kind::Copy {
            return fail(
                source_structs[sid].line,
                "T1",
                format!(
                    "`copy struct {}` has a field whose type is not `copy`",
                    st.name
                ),
            );
        }
        if st.is_view {
            for f in &st.fields {
                let allowed = matches!(f.ty, Type::Ref(_, _))
                    || globals.is_view(&f.ty)
                    || globals.kind(&f.ty) == Kind::Copy;
                if !allowed {
                    return fail(
                        source_structs[sid].line,
                        "W6",
                        format!(
                            "`view struct {}` field `{}` has owned non-copy type `{}`",
                            st.name, f.name, f.ty
                        ),
                    );
                }
            }
        }
    }
    for (vid, var) in globals.variants.iter().enumerate() {
        at.set(&source_variants[vid].name);
        if var.is_copy && var.kind != Kind::Copy {
            return fail(
                source_variants[vid].line,
                "T1",
                format!(
                    "`copy variant {}` has a field whose type is not `copy`",
                    var.name
                ),
            );
        }
    }
    Ok(())
}

/// Resolves and types a program, or reports the first error with its clause.
/// `expr` read as the value inside every box that it is: the base of a
/// field or an index and the place of `len` read a box so ([C1]).
fn unbox_expr(mut expr: Expr) -> Expr {
    while let Type::Box(inner) = expr.ty() {
        expr = Expr::Unbox(Box::new(expr), *inner);
    }
    expr
}

/// `place` followed into every box that it is: a box is lent, and taken
/// apart by a field or an index, as the value inside it ([C1]).
fn unbox_place(mut place: Place) -> Place {
    while let Type::Box(inner) = &place.ty {
        let inner = (**inner).clone();
        place.steps.push(PlaceStep::Unbox(inner.clone()));
        place.ty = inner;
    }
    place
}

pub fn resolve(program: &syntax::Program) -> Result<Program, Error> {
    resolve_with(program, &Closed)
}

/// [`resolve`] for a program whose uses of generic declarations name the
/// instances that `instances` gives ([U24] of the surface).
pub fn resolve_with(
    program: &syntax::Program,
    instances: &dyn Instances,
) -> Result<Program, Error> {
    resolve_noting(program, instances, &Cell::new(""))
}

/// [`resolve_with`], which leaves the name of the declaration it has come to
/// in `at`: an error is about that one.
pub(crate) fn resolve_noting<'a>(
    program: &'a syntax::Program,
    instances: &dyn Instances,
    at: &Cell<&'a str>,
) -> Result<Program, Error> {
    let mut source_structs = Vec::new();
    let mut source_variants = Vec::new();
    let mut source_outcomes = Vec::new();
    let mut source_resources = Vec::new();
    let mut source_boundaries = Vec::new();
    let mut source_functions = Vec::new();
    let mut source_controls = Vec::new();

    for declaration in &program.declarations {
        match declaration {
            syntax::Declaration::Struct(s) => source_structs.push(s),
            syntax::Declaration::Variant(v) => source_variants.push(v),
            syntax::Declaration::Outcome(o) => source_outcomes.push(o),
            syntax::Declaration::Resource(r) => source_resources.push(r),
            syntax::Declaration::Boundary(b) => source_boundaries.push(b),
            syntax::Declaration::Function(f) => source_functions.push(f),
            syntax::Declaration::Control(c) => source_controls.push(c),
            // They name controls, and are read once those are.
            syntax::Declaration::Policy(_)
            | syntax::Declaration::Require(_)
            | syntax::Declaration::Behavior(_) => {}
        }
    }

    let mut globals = Globals {
        struct_ids: HashMap::new(),
        variant_ids: HashMap::new(),
        resource_ids: HashMap::new(),
        outcome_ids: HashMap::new(),
        captured: HashMap::new(),
        boundary_ids: HashMap::new(),
        function_ids: HashMap::new(),
        function_types: Vec::new(),
        function_preconditions: Vec::new(),
        lambdas: RefCell::new(Vec::new()),
        control_ids: HashMap::new(),
        structs: Vec::new(),
        variants: Vec::new(),
        resources: Vec::new(),
        outcomes: Vec::new(),
        borrowing_contracts: HashSet::new(),
        kinds_known: false,
        instances,
    };

    let mut type_names: HashSet<&str> = HashSet::new();
    for s in &source_structs {
        at.set(&s.name);
        if Type::from_name(&s.name).is_some() || !type_names.insert(&s.name) {
            return fail(s.line, "C1", format!("type `{}` is declared twice", s.name));
        }
        let id = globals.structs.len();
        globals.struct_ids.insert(&s.name, id);
        globals.structs.push(StructDef {
            name: s.name.clone(),
            public: s.public,
            is_copy: s.is_copy,
            is_view: s.is_view,
            kind: if s.is_copy || s.is_view {
                Kind::Copy
            } else {
                Kind::Drop
            },
            fault_releasable: true,
            holds_obligation: false,
            clonable: !s.is_view,
            comparable: !s.is_view,
            fields: Vec::new(),
        });
    }
    for v in &source_variants {
        at.set(&v.name);
        if Type::from_name(&v.name).is_some() || !type_names.insert(&v.name) {
            return fail(v.line, "C1", format!("type `{}` is declared twice", v.name));
        }
        let id = globals.variants.len();
        globals.variant_ids.insert(&v.name, id);
        globals.variants.push(VariantDef {
            name: v.name.clone(),
            public: v.public,
            is_copy: v.is_copy,
            kind: if v.is_copy { Kind::Copy } else { Kind::Drop },
            fault_releasable: true,
            holds_obligation: false,
            clonable: true,
            comparable: true,
            constructors: Vec::new(),
        });
    }
    for r in &source_resources {
        at.set(&r.name);
        if Type::from_name(&r.name).is_some() || !type_names.insert(&r.name) {
            return fail(r.line, "C1", format!("type `{}` is declared twice", r.name));
        }
        let id = globals.resources.len();
        globals.resource_ids.insert(&r.name, id);
        globals.resources.push(ResourceDef {
            name: r.name.clone(),
            on_fault_release: r.on_fault_release,
            kind: r.kind,
            keeps: Vec::new(),
        });
    }
    // The reader has refused a second outcome of one name ([G2]).
    for o in &source_outcomes {
        if globals.outcome_ids.contains_key(&o.name) {
            return fail(
                o.line,
                "C1",
                format!("outcome `{}` is declared twice", o.name),
            );
        }
        let id = globals.outcomes.len();
        globals.outcome_ids.insert(o.name.clone(), id);
        globals.outcomes.push(OutcomeDef {
            name: o.name.clone(),
            public: o.public,
            fault_releasable: true,
            alternatives: Vec::new(),
        });
    }
    let mut source_contracts: Vec<(&str, u32)> = source_outcomes
        .iter()
        .map(|o| (o.name.as_str(), o.line))
        .collect();
    // [T6], RO13: the contract of a control is the type `outcome⟨f⟩` unless a
    // payload holds a borrow or a view, or an outcome has the control's name.
    // Every such type is known before any field, parameter or payload is
    // resolved, so that each of them may name a control written anywhere.
    let mut control_outcomes: Vec<Option<OutcomeId>> = Vec::with_capacity(source_controls.len());
    for control in &source_controls {
        let borrows = control.contract.iter().any(|alternative| {
            alternative
                .fields
                .iter()
                .any(|field| globals.written_borrow_or_view(&field.ty))
        });
        if borrows {
            globals.borrowing_contracts.insert(&control.name);
        }
        if borrows || globals.outcome_ids.contains_key(&control.name) {
            control_outcomes.push(None);
            continue;
        }
        let id = globals.outcomes.len();
        globals.outcome_ids.insert(control.name.clone(), id);
        globals.outcomes.push(OutcomeDef {
            name: control.name.clone(),
            public: control.public,
            fault_releasable: true,
            alternatives: Vec::new(),
        });
        source_contracts.push((&control.name, control.line));
        control_outcomes.push(Some(id));
    }

    // Resolve fields of structs, variants and outcomes.
    for (id, s) in source_structs.iter().enumerate() {
        at.set(&s.name);
        globals.structs[id].fields =
            resolve_parameters(&globals, &s.fields, s.is_view, false, s.line, "the field")?;
    }
    for (id, v) in source_variants.iter().enumerate() {
        at.set(&v.name);
        let mut ctors: Vec<VariantConstructor> = Vec::new();
        for c in &v.constructors {
            if ctors.iter().any(|earlier| earlier.name == c.name) {
                return fail(
                    v.line,
                    "W7",
                    format!("variant `{}` lists constructor `{}` twice", v.name, c.name),
                );
            }
            let fields =
                resolve_parameters(&globals, &c.fields, false, false, v.line, "the field")?;
            ctors.push(VariantConstructor {
                name: c.name.clone(),
                fields,
            });
        }
        globals.variants[id].constructors = ctors;
    }
    for (id, o) in source_outcomes.iter().enumerate() {
        at.set(&o.name);
        let mut alts: Vec<Alternative> = Vec::new();
        for alt in &o.alternatives {
            if alts.iter().any(|earlier| earlier.name == alt.name) {
                return fail(
                    o.line,
                    "W7",
                    format!("outcome `{}` lists `{}` twice", o.name, alt.name),
                );
            }
            if alt.name == "cancelled" && !alt.fields.is_empty() {
                return fail(
                    o.line,
                    "W12",
                    format!(
                        "alternative `cancelled` in outcome `{}` may not have a payload",
                        o.name
                    ),
                );
            }
            let fields = resolve_parameters(
                &globals,
                &alt.fields,
                false,
                true,
                o.line,
                "the payload field",
            )?;
            alts.push(Alternative {
                name: alt.name.clone(),
                fields,
                condition: None,
            });
        }
        globals.outcomes[id].alternatives = alts;
    }
    // The payloads of the contracts. A payload that does not resolve is
    // reported where the control's signature is, below, in the order of the
    // text; here its type is left without alternatives.
    for (index, control) in source_controls.iter().enumerate() {
        let Some(id) = control_outcomes[index] else {
            continue;
        };
        let mut alternatives = Vec::new();
        for alternative in &control.contract {
            let Ok(fields) = resolve_parameters(
                &globals,
                &alternative.fields,
                true,
                false,
                control.line,
                "the payload field",
            ) else {
                alternatives.clear();
                break;
            };
            alternatives.push(Alternative {
                name: alternative.name.clone(),
                fields,
                condition: None,
            });
        }
        globals.outcomes[id].alternatives = alternatives;
    }

    check_type_cycles(
        &globals,
        &source_structs,
        &source_variants,
        &source_contracts,
        at,
    )?;
    compute_type_properties(&mut globals, &source_structs, &source_variants, at)?;
    // The payloads of the outcomes are asked as the fields were. [W17]:
    // they were resolved before the kinds were known. [C1], [W16], [W17]:
    // a key of a map in one may hold a float, a cell, a promise or a
    // future through an outcome whose payloads were resolved after it
    // (RO25).
    for (id, outcome) in globals.outcomes.iter().enumerate() {
        at.set(source_contracts[id].0);
        for field in outcome.alternatives.iter().flat_map(|a| a.fields.iter()) {
            if let Some(key) = globals.float_key_in(&field.ty) {
                return float_key(source_contracts[id].1, &key);
            }
            if let Some(key) = globals.cell_key_in(&field.ty) {
                return cell_key(source_contracts[id].1, &key);
            }
            if let Some(key) = globals.link_key_in(&field.ty) {
                return link_key(source_contracts[id].1, &key);
            }
            if let Some(found) = globals.must_promised_in(&field.ty) {
                return must_promised(source_contracts[id].1, &found);
            }
        }
    }

    let mut functions: Vec<Function> = Vec::new();
    for function in &source_functions {
        at.set(&function.name);
        callable_signature(&function.name, &function.parameters, function.line)?;
        if globals
            .function_ids
            .insert(&function.name, functions.len())
            .is_some()
        {
            return fail(
                function.line,
                "C1",
                format!("`{}` is declared twice", function.name),
            );
        }
        let parameters = resolve_parameters(
            &globals,
            &function.parameters,
            true,
            false,
            function.line,
            "the parameter",
        )?;
        // [W5a]: A function's parameters have types of kind `copy`, or shared
        // borrow types `&τ`. Its result is not a borrow or a view.
        for param in &parameters {
            if globals.kind(&param.ty) != Kind::Copy {
                return fail(
                    function.line,
                    "W5a",
                    format!(
                        "function parameter `{}` has type `{}`, which is not `copy` or `&τ`",
                        param.name, param.ty
                    ),
                );
            }
        }
        let result = globals.resolve_type(&function.result, true, false, function.line)?;
        if globals.contains_borrow_or_view(&result) {
            return fail(
                function.line,
                "W5a",
                "the result of a function may not be a borrow or a view",
            );
        }
        globals.function_types.push((
            parameters
                .iter()
                .map(|parameter| parameter.ty.clone())
                .collect(),
            result.clone(),
        ));
        globals
            .function_preconditions
            .push(function.precondition.is_some());
        functions.push(Function {
            name: function.name.clone(),
            parameters,
            precondition: None,
            result,
            body: Expr::Boolean(false),
            lambda: None,
        });
    }

    let mut controls: Vec<Control> = Vec::new();
    for (index, control) in source_controls.iter().enumerate() {
        at.set(&control.name);
        let line = control.line;
        callable_signature(&control.name, &control.parameters, line)?;
        if globals.function_ids.contains_key(control.name.as_str())
            || globals
                .control_ids
                .insert(&control.name, controls.len())
                .is_some()
        {
            return fail(line, "C1", format!("`{}` is declared twice", control.name));
        }
        let parameters = resolve_control_parameters(&globals, control)?;
        for parameter in &parameters {
            globals.no_cell_for_a_host(control, "the parameter", parameter)?;
            globals.no_link_for_a_host(control, "the parameter", parameter)?;
        }
        let mut contract: Vec<Alternative> = Vec::new();
        for alternative in &control.contract {
            if contract
                .iter()
                .any(|earlier| earlier.name == alternative.name)
            {
                return fail(
                    line,
                    "W7",
                    format!("the contract lists `{}` twice", alternative.name),
                );
            }
            if alternative.name == "cancelled" {
                if !alternative.fields.is_empty() {
                    return fail(
                        line,
                        "W12",
                        format!(
                            "alternative `cancelled` in `{}` may not have a payload",
                            control.name
                        ),
                    );
                }
                if control.external && control.is_async && alternative.condition.is_some() {
                    return fail(
                        line,
                        "W12",
                        format!(
                            "alternative `cancelled` in extern async control `{}` may not have a condition",
                            control.name
                        ),
                    );
                }
            }
            let mut fields = resolve_parameters(
                &globals,
                &alternative.fields,
                true,
                false,
                line,
                "the payload field",
            )?;
            for field in &fields {
                globals.no_cell_for_a_host(control, "the payload field", field)?;
                globals.no_link_for_a_host(control, "the payload field", field)?;
            }
            // [W7]: a field may have the name of a parameter, and then the
            // condition of its alternative does not mention that name.
            if let Some(condition) = &alternative.condition
                && let Some(field) = fields.iter().find(|field| {
                    parameters.iter().any(|p| p.name == field.name)
                        && syntax_mentions(condition, &field.name)
                })
            {
                return fail(
                    line,
                    "W7",
                    format!(
                        "the condition of `{}` names `{}`, which is a parameter and a payload field",
                        alternative.name, field.name
                    ),
                );
            }
            // [T4], [W9]: borrowed/view payload fields must declare valid parameter origins `∈ ȳ`.
            for (field, syn_field) in fields.iter_mut().zip(&alternative.fields) {
                let is_bv = globals.contains_borrow_or_view(&field.ty);
                if !is_bv && !syn_field.origins.is_empty() {
                    return fail(
                        line,
                        "T4",
                        format!(
                            "owned payload field `{}` may not declare borrow origins `∈`",
                            field.name
                        ),
                    );
                }
                if is_bv && syn_field.origins.is_empty() {
                    return fail(
                        line,
                        "W9",
                        format!(
                            "payload field `{}` of type `{}` must declare its origin with `∈`",
                            field.name, field.ty
                        ),
                    );
                }
                let field_exc = globals.has_exclusive_borrow(&field.ty);
                for origin_name in &syn_field.origins {
                    // `∈ y.*`: the shared borrows that the view behind `y`
                    // holds, and no loan on the view ([T4]).
                    if let Some(base) = origin_name.strip_suffix(".*") {
                        let Some(pidx) = parameters.iter().position(|p| p.name == base) else {
                            return fail(
                                line,
                                "T4",
                                format!(
                                    "origin `{origin_name}` on payload `{}` is not a parameter of `{}`",
                                    field.name, control.name
                                ),
                            );
                        };
                        if !globals.lends_a_view(&parameters[pidx].ty) {
                            return fail(
                                line,
                                "T4",
                                format!(
                                    "origin `{origin_name}` on payload `{}` names `{base}`, which does not lend a view exclusively (`&~V`)",
                                    field.name
                                ),
                            );
                        }
                        if field_exc {
                            return fail(
                                line,
                                "T4",
                                format!(
                                    "exclusive payload `{}` cannot originate from `{origin_name}`, the shared borrows of a view",
                                    field.name
                                ),
                            );
                        }
                        if !field.held.contains(&pidx) {
                            field.held.push(pidx);
                        }
                        continue;
                    }
                    let Some(pidx) = parameters.iter().position(|p| p.name == *origin_name) else {
                        return fail(
                            line,
                            "T4",
                            format!(
                                "origin `{origin_name}` on payload `{}` is not a parameter of `{}`",
                                field.name, control.name
                            ),
                        );
                    };
                    if !globals.contains_borrow_or_view(&parameters[pidx].ty) {
                        return fail(
                            line,
                            "T4",
                            format!(
                                "origin `{origin_name}` on payload `{}` must be a borrow or view parameter",
                                field.name
                            ),
                        );
                    }
                    if field_exc && !globals.has_exclusive_borrow(&parameters[pidx].ty) {
                        return fail(
                            line,
                            "T4",
                            format!(
                                "exclusive payload `{}` cannot originate from shared parameter `{origin_name}`",
                                field.name
                            ),
                        );
                    }
                    if !field.origins.contains(&pidx) {
                        field.origins.push(pidx);
                    }
                }
            }
            contract.push(Alternative {
                name: alternative.name.clone(),
                fields,
                condition: None,
            });
        }
        // The type `outcome⟨f⟩` was registered with these payloads above.
        if let Some(oid) = control_outcomes[index] {
            debug_assert!(same_contract(
                &globals.outcomes[oid].alternatives,
                &contract
            ));
        } else if let Some(&oid) = globals.outcome_ids.get(&control.name)
            && !same_contract(&globals.outcomes[oid].alternatives, &contract)
        {
            return fail(
                control.line,
                "C4",
                format!(
                    "`{0}` is an outcome and a control, and `outcome⟨{0}⟩` would name two contracts: the alternatives and the types of their payloads must be the same, in the same order",
                    control.name
                ),
            );
        }
        if control.contingent && control.is_async {
            return fail(
                control.line,
                "W10",
                format!("contingent control `{}` may not be `async`", control.name),
            );
        }
        controls.push(Control {
            name: control.name.clone(),
            public: control.public,
            is_async: control.is_async,
            contingent: control.contingent,
            faults: control.faults,
            parameters,
            precondition: None,
            contract,
            uses: control.uses.clone(),
            satisfies: Vec::new(),
            behavior: None,
            body: None,
        });
    }

    let mut boundary_headers = Vec::new();
    for b in &source_boundaries {
        at.set(&b.name);
        if globals
            .boundary_ids
            .insert(&b.name, boundary_headers.len())
            .is_some()
        {
            return fail(
                b.line,
                "C1",
                format!("boundary `{}` is declared twice", b.name),
            );
        }
        // [F6]: No parameter of a named boundary is or contains a borrow or view.
        let parameters = resolve_parameters(
            &globals,
            &b.parameters,
            true,
            false,
            b.line,
            "the parameter",
        )?;
        for param in &parameters {
            if globals.contains_borrow_or_view(&param.ty) {
                return fail(
                    b.line,
                    "F6",
                    format!(
                        "boundary parameter `{}` has type `{}`, which contains a borrow or view",
                        param.name, param.ty
                    ),
                );
            }
        }
        let mut retains_idx = Vec::with_capacity(b.retains.len());
        for ret_name in &b.retains {
            let Some(idx) = parameters.iter().position(|p| p.name == *ret_name) else {
                return fail(
                    b.line,
                    "F6",
                    format!("retained name `{ret_name}` is not among the boundary's parameters"),
                );
            };
            if retains_idx.contains(&idx) {
                return fail(
                    b.line,
                    "F6",
                    format!("retained name `{ret_name}` is listed twice"),
                );
            }
            retains_idx.push(idx);
        }
        let mutable = parameters
            .iter()
            .map(|parameter| b.mutable.contains(&parameter.name))
            .collect();
        boundary_headers.push(BoundaryHeader {
            parameters,
            mutable,
            retains: retains_idx,
            is_async: b.is_async,
        });
    }

    // Formulas of signatures, and the bodies of functions.
    for (id, function) in source_functions.iter().enumerate() {
        at.set(&function.name);
        let scope = SignatureScope {
            parameters: &functions[id].parameters,
            fields: &[],
        };
        let typer = |mode| Typer {
            globals: &globals,
            scope: &scope,
            mode,
            line: function.line,
        };
        let precondition = match &function.precondition {
            Some(formula) => Some(typer(Mode::Formula).build(formula, &Type::Bool)?),
            None => None,
        };
        let body = typer(Mode::Expression).build(&function.body, &functions[id].result)?;
        functions[id].precondition = precondition;
        functions[id].body = body;
    }
    for (id, control) in source_controls.iter().enumerate() {
        at.set(&control.name);
        let line = control.line;
        let formula = |formula: &syntax::Expr, fields: &[Parameter], mode: Mode| {
            let scope = SignatureScope {
                parameters: &controls[id].parameters,
                fields,
            };
            Typer {
                globals: &globals,
                scope: &scope,
                mode,
                line,
            }
            .build(formula, &Type::Bool)
        };
        let precondition = match &control.precondition {
            Some(text) => Some(formula(text, &[], Mode::Formula)?),
            None => None,
        };
        let mut conditions = Vec::new();
        for (index, alternative) in control.contract.iter().enumerate() {
            conditions.push(match &alternative.condition {
                Some(text) => Some(formula(
                    text,
                    &controls[id].contract[index].fields,
                    Mode::ContractCondition,
                )?),
                None => None,
            });
        }
        controls[id].precondition = precondition;
        for (index, condition) in conditions.into_iter().enumerate() {
            controls[id].contract[index].condition = condition;
        }
    }

    // [W5]: functions are not recursive.
    let mut edges: Vec<Vec<FunctionId>> = Vec::new();
    for function in &functions {
        let mut out = Vec::new();
        calls(&function.body, &mut out);
        if let Some(precondition) = &function.precondition {
            calls(precondition, &mut out);
        }
        edges.push(out);
    }
    for start in 0..functions.len() {
        let mut pending = edges[start].clone();
        let mut seen = HashSet::new();
        while let Some(next) = pending.pop() {
            if next == start {
                at.set(&source_functions[start].name);
                return fail(
                    source_functions[start].line,
                    "W5",
                    format!("the function `{}` reaches itself", functions[start].name),
                );
            }
            if seen.insert(next) {
                pending.extend(edges[next].iter().copied());
            }
        }
    }

    let control_is_external: Vec<bool> = source_controls.iter().map(|c| c.external).collect();
    let entry_only: Vec<bool> = source_controls
        .iter()
        .map(|c| ends_an_execution(&c.body))
        .collect();

    // Resolve named boundaries first so `supervise` knows their effects and fault behavior.
    let mut boundaries: Vec<BoundaryDef> = Vec::with_capacity(source_boundaries.len());
    for (bid, b) in source_boundaries.iter().enumerate() {
        at.set(&b.name);
        let header = &boundary_headers[bid];
        let params = &header.parameters;
        let retains_idx = &header.retains;
        // Build `B₁` (`body`).
        let mut b1_builder = Builder {
            globals: &mut globals,
            controls: &controls,
            control_is_external: &control_is_external,
            boundaries: &boundary_headers,
            control: None,
            unit: Unit::NamedWork {
                is_async: b.is_async,
            },
            entry_only: &entry_only,
            protected: Vec::new(),
            touched: Cell::new(None),
            vars: Vec::new(),
            sites: Vec::new(),
            bodies: vec![Body {
                statements: Vec::new(),
                parent: None,
                head: None,
            }],
            site_names: HashSet::new(),
            frames: vec![Frame::new(0, Part::Plain)],
        };
        for (param, &mutable) in params.iter().zip(&header.mutable) {
            b1_builder.declare(&param.name, param.ty.clone(), mutable, b.line)?;
        }
        b1_builder.statements(&b.body)?;
        let body_ctrl = ControlBody {
            vars: b1_builder.vars,
            sites: b1_builder.sites,
            bodies: b1_builder.bodies,
        };

        // Build `B₂` (`contingency`).
        let mut b2_builder = Builder {
            globals: &mut globals,
            controls: &controls,
            control_is_external: &control_is_external,
            boundaries: &boundary_headers,
            control: None,
            unit: Unit::NamedContingency,
            entry_only: &entry_only,
            protected: Vec::new(),
            touched: Cell::new(None),
            vars: Vec::new(),
            sites: Vec::new(),
            bodies: vec![Body {
                statements: Vec::new(),
                parent: None,
                head: None,
            }],
            site_names: HashSet::new(),
            frames: vec![Frame::new(0, Part::Plain)],
        };
        for &ridx in retains_idx {
            let p = &params[ridx];
            b2_builder.declare(&p.name, p.ty.clone(), header.mutable[ridx], b.line)?;
        }
        if retains_idx
            .iter()
            .any(|&ridx| params[ridx].name == b.message)
        {
            return fail(
                b.line,
                "W4",
                format!(
                    "contingency parameter `{}` collides with a retained parameter",
                    b.message
                ),
            );
        }
        b2_builder.declare(&b.message, Type::String, false, b.line)?;
        b2_builder.statements(&b.contingency)?;
        let contingency_ctrl = ControlBody {
            vars: b2_builder.vars,
            sites: b2_builder.sites,
            bodies: b2_builder.bodies,
        };

        // [F6]: `supervise b(ō)` may fault exactly when a history of `B₂` ends
        // with `escalate` or `fault`.
        let may_fault = contingency_ctrl.bodies.iter().any(|body| {
            body.statements
                .iter()
                .any(|s| matches!(s.command, Command::Escalate | Command::Fault { .. }))
        });
        let mut uses = Vec::new();
        for cb in [&body_ctrl, &contingency_ctrl] {
            for inner in &cb.bodies {
                for s in &inner.statements {
                    let callee = match &s.command {
                        Command::Spawn { control, .. } => Some(*control),
                        Command::Decide { op_kind, .. }
                        | Command::Capture {
                            operation: op_kind, ..
                        } => match op_kind {
                            Operation::Control(cid)
                            | Operation::RunControl(cid)
                            | Operation::AwaitControl(cid) => Some(*cid),
                            Operation::Builtin {
                                op: BuiltinOp::Emit,
                                ..
                            } => {
                                let effect = BuiltinOp::EMIT_EFFECT.to_owned();
                                if !uses.contains(&effect) {
                                    uses.push(effect);
                                }
                                None
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    // The operations of the host among the operands of an
                    // `await first` ([W18]).
                    let operands: Vec<ControlId> = match &s.command {
                        Command::First { operands, .. } => {
                            operands.iter().filter_map(FirstOperand::host).collect()
                        }
                        _ => Vec::new(),
                    };
                    for cid in callee.into_iter().chain(operands) {
                        for effect in &controls[cid].uses {
                            if !uses.contains(effect) {
                                uses.push(effect.clone());
                            }
                        }
                    }
                }
            }
        }
        boundaries.push(BoundaryDef {
            is_async: b.is_async,
            name: b.name.clone(),
            parameters: params.clone(),
            retains: retains_idx.clone(),
            body: body_ctrl,
            message: b.message.clone(),
            contingency: contingency_ctrl,
            may_fault,
            uses,
            line: b.line,
        });
    }

    // [F6]: the effects of both bodies of a boundary count toward what
    // supervises it, and the `B₁` of a named boundary may supervise another.
    loop {
        let mut changed = false;
        for id in 0..boundaries.len() {
            let supervised: Vec<usize> = boundaries[id]
                .body
                .bodies
                .iter()
                .flat_map(|inner| &inner.statements)
                .filter_map(|s| match &s.command {
                    Command::Supervise { boundary, .. } => Some(*boundary),
                    _ => None,
                })
                .collect();
            for other in supervised {
                for effect in boundaries[other].uses.clone() {
                    if !boundaries[id].uses.contains(&effect) {
                        boundaries[id].uses.push(effect);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Bodies of controls.
    let mut bodies = Vec::new();
    for (id, control) in source_controls.iter().enumerate() {
        at.set(&control.name);
        if control.external {
            bodies.push(None);
            continue;
        }
        let mut builder = Builder {
            globals: &mut globals,
            controls: &controls,
            control_is_external: &control_is_external,
            boundaries: &boundary_headers,
            control: Some(id),
            unit: Unit::Control,
            entry_only: &entry_only,
            protected: Vec::new(),
            touched: Cell::new(None),
            vars: Vec::new(),
            sites: Vec::new(),
            bodies: vec![Body {
                statements: Vec::new(),
                parent: None,
                head: None,
            }],
            site_names: HashSet::new(),
            frames: vec![Frame::new(0, Part::Plain)],
        };
        for parameter in &controls[id].parameters {
            builder.declare(&parameter.name, parameter.ty.clone(), false, control.line)?;
        }
        builder.statements(&control.body)?;
        bodies.push(Some(ControlBody {
            vars: builder.vars,
            sites: builder.sites,
            bodies: builder.bodies,
        }));
    }
    for (control, body) in controls.iter_mut().zip(bodies) {
        control.body = body;
    }
    // The lambdas follow the declared functions ([W15], section 4.3).
    functions.extend(globals.lambdas.take());
    let mut resolved = Program {
        structs: globals.structs,
        variants: globals.variants,
        resources: globals.resources,
        policies: Vec::new(),
        outcomes: globals.outcomes,
        boundaries,
        functions,
        controls,
        interface_names: Default::default(),
        origins: Default::default(),
        process_statuses: Default::default(),
        guarded_merges: Default::default(),
    };
    check_control_operands(&resolved, &source_controls, at)?;
    policies::read(&mut resolved, &program.declarations, at)?;
    Ok(resolved)
}

/// [W14]: a control given for a callable parameter is pure ([I10]), which
/// only the whole program says.
fn check_control_operands<'a>(
    program: &Program,
    source_controls: &[&'a syntax::Control],
    at: &Cell<&'a str>,
) -> Result<(), Error> {
    for (control, source) in program.controls.iter().zip(source_controls) {
        at.set(&source.name);
        let Some(body) = &control.body else {
            continue;
        };
        for statement in body.bodies.iter().flat_map(|body| &body.statements) {
            let arguments = match &statement.command {
                Command::Decide { arguments, .. } | Command::Capture { arguments, .. } => arguments,
                _ => continue,
            };
            for argument in arguments {
                if let Expr::Callee(Callee::Control(given), _) = argument
                    && !program.control_is_pure(*given)
                {
                    return fail(
                        statement.line,
                        "W14",
                        format!(
                            "`{}` is given for a parameter of control type, and is not pure",
                            program.controls[*given].name
                        ),
                    );
                }
            }
        }
    }
    Ok(())
}

/// Whether a place ends with the range of a slice ([E-Slice]).
pub(crate) fn is_range(place: &Place) -> bool {
    matches!(place.steps.last(), Some(PlaceStep::Range(..)))
}

/// Whether `place` is that of an opening `&~open(p)`, the contents of a
/// cell ([E-Open]).
pub(crate) fn is_opening(place: &Place) -> bool {
    place
        .steps
        .iter()
        .any(|step| matches!(step, PlaceStep::Open(_)))
}

/// Whether `place` is that of a byte view `&bytes(p)` ([E-Bytes]).
pub(crate) fn is_bytes(place: &Place) -> bool {
    matches!(place.steps.last(), Some(PlaceStep::Bytes))
}

/// Whether a formula of the core text mentions the name `name` ([W7]).
fn syntax_mentions(expr: &syntax::Expr, name: &str) -> bool {
    use syntax::Expr as E;
    match expr {
        E::Integer(_)
        | E::Float(_)
        | E::Boolean(_)
        | E::String(_)
        | E::EmptyMap
        | E::TasksEmpty(_) => false,
        E::Name(n) | E::Old(n) | E::Count(n) => n == name,
        E::Move(inner)
        | E::Borrow(_, inner)
        | E::Field(inner, _)
        | E::Len(inner)
        | E::Clone(inner)
        | E::Box(inner)
        | E::Unary(_, inner) => syntax_mentions(inner, name),
        E::Index(a, b) | E::Binary(_, a, b) => syntax_mentions(a, name) || syntax_mentions(b, name),
        E::Slice(base, from, to) => {
            syntax_mentions(base, name) || syntax_mentions(from, name) || syntax_mentions(to, name)
        }
        E::Cond(_, c, a, b) => {
            syntax_mentions(c, name) || syntax_mentions(a, name) || syntax_mentions(b, name)
        }
        E::Struct(_, items) | E::Variant(_, _, items) | E::Vector(items) | E::Call(_, items) => {
            items.iter().any(|item| syntax_mentions(item, name))
        }
        E::Lambda(parameters, body) => {
            !parameters.iter().any(|parameter| parameter == name) && syntax_mentions(body, name)
        }
    }
}

/// The conditions of the two alternatives of an operation of checked
/// arithmetic at the type `kind`, as `docs/v2/corpus/prelude.txt` writes
/// them: the first says what `value` is, and `overflow` that the result is no
/// value of the type. A side of the type that no result can pass is left out.
fn checked_conditions(op: BuiltinOp, kind: IntType) -> (Expr, Expr) {
    let operand = |index| Box::new(Expr::Var(VarRef::Parameter(index), Type::Int(kind)));
    let literal = |value: Int| Box::new(Expr::Integer(value, kind));
    let compare = |by, left, right| Expr::Compare(by, left, right);
    let (low, high) = kind.literal_bounds();
    let operator = match op {
        BuiltinOp::CheckedAdd => Arithmetic::Add,
        BuiltinOp::CheckedSub => Arithmetic::Subtract,
        BuiltinOp::CheckedMul => Arithmetic::Multiply,
        _ => Arithmetic::Divide,
    };
    let result = || Box::new(Expr::Arithmetic(operator, operand(0), operand(1), kind));
    let value = Box::new(Expr::Var(VarRef::Field(0), Type::Int(kind)));
    let gives = compare(Comparison::Equal, value, result());
    let below = || compare(Comparison::Less, result(), literal(low.clone()));
    let above = || {
        let limit = match kind {
            IntType::Usize => Box::new(Expr::UsizeMax),
            _ => literal(high.clone()),
        };
        compare(Comparison::Greater, result(), limit)
    };
    let leaves = match (operator, kind.is_signed()) {
        // Only the least value divided by `-1` is outside a signed type.
        (Arithmetic::Divide, true) => Expr::And(
            Box::new(compare(Comparison::Equal, operand(0), literal(low.clone()))),
            Box::new(compare(
                Comparison::Equal,
                operand(1),
                literal(Int::from_u64(1).negate()),
            )),
        ),
        (Arithmetic::Divide, false) => Expr::Boolean(false),
        (Arithmetic::Subtract, false) => below(),
        (_, false) => above(),
        (_, true) => Expr::Or(Box::new(below()), Box::new(above())),
    };
    (gives, leaves)
}
