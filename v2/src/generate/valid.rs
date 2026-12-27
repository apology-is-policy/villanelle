//! Random core programs of slice 1 that are valid by construction.
//!
//! A program is valid when it resolves, when no execution of it from an
//! entry that satisfies its precondition is stuck in the oracle under a host
//! that respects its contracts, and when the checker accepts it.
//!
//! The generator writes a body statement by statement and keeps, beside it,
//! every history that is still running ([K1] to [K3] of `docs/v2/core.md`).
//! A history is the set of its atoms with what is known on it: the names
//! that are bound and an interval for each integer. A statement with
//! selector `g` runs on the histories that satisfy `g`, a test or a decision
//! splits each of them, a terminator ends them, and the body is complete when
//! none is left ([K7]). A history whose intervals become empty cannot
//! happen, and gets `⊥` or nothing.
//!
//! Every obligation of a statement ([P1] to [P6]) is discharged on the
//! intervals of the histories that run it: an arithmetic result lies in its
//! type, a divisor is not zero, a precondition, an invariant and the
//! condition of an alternative hold. The intervals come from facts that the
//! checker has too (binds, tests, conditions of alternatives, preconditions,
//! invariants, the ranges of types), and the partial operators are bounded as
//! the fact logic bounds them ([`super::interval`]). So the generator never
//! concludes more than the fact logic entails.
//!
//! What it does not do: it knows nothing relational beyond an interval (the
//! one exception is a recalled definition, `⊢ x = e` straight after
//! `x := e`), and it covers slice 1 only.

use super::interval::{
    NEG, POS, Range, above, add, below, divide_by_literal, divide_by_term, multiply, negate,
    product_by_planes, remainder_by_literal, remainder_by_term, remainder_declared, scale,
    subtract,
};
use super::{bin, int, name, stmt};
use crate::int::Int;
use crate::rng::{Rng, mix};
use crate::syntax::{
    Alternative, Arm, Binary, CallMode, Command, Control, Declaration, Expr, Function,
    LoopParameter, Parameter, Program, Selector, Statement, Unary,
};
use crate::typed::{BorrowMode, IntType, Type};
use std::collections::{BTreeMap, BTreeSet};

mod borrows;
mod boxes;
mod breadth;
mod bytes;
mod cells;
mod changes;
mod closures;
mod conditionals;
mod data;
mod faults;
mod firsts;
mod floats;
mod moves;
mod numbers;
mod promises;
mod recursion;
mod slices;
mod tasks;
mod views;

use borrows::Loan;
use data::{Ctx, Kind, Types};
use faults::{BoundarySig, Unit, Work};
use tasks::Mode;

const ALTERNATIVES: [&str; 12] = [
    "done", "ok", "low", "high", "none", "some", "left", "right", "stop", "more", "hit", "miss",
];
const EFFECTS: [&str; 3] = ["io", "net", "log"];
const COMPARISONS: [Binary; 6] = [
    Binary::Equal,
    Binary::NotEqual,
    Binary::Less,
    Binary::LessEqual,
    Binary::Greater,
    Binary::GreaterEqual,
];

/// Beyond this many running histories a body stops splitting all of them.
const MAX_HISTORIES: usize = 24;
/// The control body and at most two loops inside each other.
const MAX_BODIES: usize = 3;
/// With the data of slice 2, the bodies of loops and the works of boundaries
/// that stand in each other, the body of the control among them.
const MAX_DEPTH: usize = 5;
/// The works of lexical boundaries that stand in each other.
const MAX_WORKS: usize = 2;
const MAX_LOOPS: usize = 3;
/// How deep the calls of functions nest in one expression. The arguments of
/// a call are expressions of their own, with a budget of their own.
const MAX_CALLS: usize = 8;

/// The values of a type on the widest target.
fn value_range(ty: IntType) -> Range {
    let greatest = Int::power_of_two(64).minus(&Int::from_u64(1));
    let (least, most) = ty.bounds(&greatest);
    Range::new(
        least.to_i128().unwrap_or(NEG),
        most.to_i128().unwrap_or(POS),
    )
}

/// Where the result of a checked operator must lie to be a value on every
/// target ([A2]): a `usize` within 32 bits.
fn fit_range(ty: IntType) -> Range {
    let (least, most) = ty.literal_bounds();
    Range::new(
        least.to_i128().unwrap_or(NEG),
        most.to_i128().unwrap_or(POS),
    )
}

/// The declared interval of a value term ([A9]): the bounds of its type that
/// are literals, so a `usize` has no upper end.
fn declared_range(ty: IntType) -> Range {
    let range = value_range(ty);
    if ty == IntType::Usize {
        Range::new(range.lo, POS)
    } else {
        range
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tri {
    True,
    False,
    Unknown,
}

impl Tri {
    fn of(value: bool) -> Tri {
        if value { Tri::True } else { Tri::False }
    }

    fn not(self) -> Tri {
        match self {
            Tri::True => Tri::False,
            Tri::False => Tri::True,
            Tri::Unknown => Tri::Unknown,
        }
    }

    fn and(self, other: Tri) -> Tri {
        match (self, other) {
            (Tri::False, _) | (_, Tri::False) => Tri::False,
            (Tri::True, Tri::True) => Tri::True,
            _ => Tri::Unknown,
        }
    }

    fn or(self, other: Tri) -> Tri {
        self.not().and(other.not()).not()
    }

    fn hull(self, other: Tri) -> Tri {
        if self == other { self } else { Tri::Unknown }
    }
}

/// What is known of an integer term: the interval that the facts give, its
/// declared interval ([A9]), and its value when it is a constant expression
/// ([I3]).
#[derive(Clone, Copy, Debug)]
struct Val {
    flow: Range,
    declared: Range,
    constant: Option<i128>,
}

impl Val {
    fn constant(value: i128) -> Val {
        Val {
            flow: Range::point(value),
            declared: Range::point(value),
            constant: Some(value),
        }
    }

    fn unknown() -> Val {
        Val {
            flow: Range::ALL,
            declared: Range::ALL,
            constant: None,
        }
    }

    /// A value term of `ty` known to lie in `flow`.
    fn value(ty: IntType, flow: Range) -> Val {
        Val {
            flow: flow.meet(value_range(ty)),
            declared: declared_range(ty),
            constant: None,
        }
    }
}

#[derive(Clone, Debug)]
enum Know {
    Int(Val),
    Bool(Tri),
    /// A struct, field by field ([A4]).
    Struct(Vec<Know>),
    /// A variant: for each constructor what is known of its fields, or
    /// `None` where the value is known not to be made by it ([A5]).
    Variant(Vec<Option<Vec<Know>>>),
    /// A vector, a map or a string: the interval of its length ([A3]).
    Sized(Range),
    /// A captured outcome whose capture is visible: for each parameter of
    /// the captured operation, the interval of its argument there ([I12]).
    Outcome(Vec<Range>),
    /// A resource, or a captured outcome whose capture is not visible.
    Opaque,
    /// A task set: the interval of the count of its members ([TK6]).
    Count(Range),
}

impl Know {
    fn top(ty: &Type) -> Know {
        match ty {
            Type::Int(int_ty) => Know::Int(Val::value(*int_ty, Range::ALL)),
            Type::Float(_) => Know::Opaque,
            _ => Know::Bool(Tri::Unknown),
        }
    }

    fn hull(&self, other: &Know) -> Know {
        match (self, other) {
            (Know::Int(a), Know::Int(b)) => Know::Int(Val {
                flow: a.flow.hull(b.flow),
                declared: a.declared.hull(b.declared),
                constant: if a.constant == b.constant {
                    a.constant
                } else {
                    None
                },
            }),
            (Know::Bool(a), Know::Bool(b)) => Know::Bool(a.hull(*b)),
            (Know::Struct(a), Know::Struct(b)) => {
                Know::Struct(a.iter().zip(b).map(|(x, y)| x.hull(y)).collect())
            }
            (Know::Variant(a), Know::Variant(b)) => Know::Variant(
                a.iter()
                    .zip(b)
                    .map(|(x, y)| match (x, y) {
                        (Some(x), Some(y)) => {
                            Some(x.iter().zip(y).map(|(x, y)| x.hull(y)).collect())
                        }
                        (Some(seen), None) | (None, Some(seen)) => Some(seen.clone()),
                        (None, None) => None,
                    })
                    .collect(),
            ),
            (Know::Sized(a), Know::Sized(b)) => Know::Sized(a.hull(*b)),
            (Know::Count(a), Know::Count(b)) => Know::Count(a.hull(*b)),
            (Know::Outcome(a), Know::Outcome(b)) if a.len() == b.len() => {
                Know::Outcome(a.iter().zip(b).map(|(x, y)| x.hull(*y)).collect())
            }
            (Know::Outcome(_), _) | (_, Know::Outcome(_)) => Know::Opaque,
            (seen, _) => seen.clone(),
        }
    }
}

/// A name on one history.
#[derive(Clone, Debug)]
struct Slot {
    ty: Type,
    mutable: bool,
    know: Know,
    /// For a `bool` bound once to an expression over names that never
    /// change: that expression ([I13]).
    definition: Option<Expr>,
    /// Whether the value has moved out of the name on this history ([O3]).
    gone: bool,
    /// For the counter of a loop: whether an assignment has moved it on
    /// this history since the loop went round. The loop can then go round
    /// with the counter as it is, and that is what `recover ↑ ℓ` does.
    turned: bool,
    /// The body that binds the name, as an index into the bodies being
    /// written.
    home: usize,
    /// The loans that the name holds, where it holds a borrow ([L1]).
    loans: Vec<Loan>,
    /// How the loans of the available names lend this one, as a statement
    /// sees the names ([`Generator::lend_view`]). A loop body also keeps a
    /// borrow name of the bodies around as lent shared where it does not
    /// write through it.
    lent: Option<BorrowMode>,
}

type Env = BTreeMap<String, Slot>;

struct FnSig {
    name: String,
    params: Vec<(String, Type)>,
    /// For each parameter, the interval its precondition gives it.
    pre: Vec<Range>,
    result: Type,
    body: Expr,
    /// Whether the function has no precondition, so that it may be given
    /// for a parameter of its type ([W14], `closures.rs`).
    free: bool,
}

/// One end of the interval that a condition gives a payload field.
#[derive(Clone, Copy, Debug)]
enum End {
    Open,
    Literal(i128),
    /// A parameter of the same type, plus a literal.
    Parameter(usize, i128),
}

#[derive(Clone, Debug)]
struct FieldSig {
    name: String,
    ty: Type,
    lo: End,
    hi: End,
    /// For a borrow, the parameters it is derived from ([W9]).
    origins: Vec<usize>,
}

#[derive(Clone, Debug)]
struct AltSig {
    name: String,
    fields: Vec<FieldSig>,
    /// What the condition says about each parameter.
    params: Vec<Option<Range>>,
}

/// The signature of a control as its callers see it.
#[derive(Clone, Debug)]
struct Sig {
    name: String,
    params: Vec<(String, Type)>,
    pre: Vec<Range>,
    /// `(i, j)`: the precondition also says `pᵢ ≤ pⱼ`, with `i < j`.
    order: Option<(usize, usize)>,
    alts: Vec<AltSig>,
    uses: Vec<String>,
    /// Whether the signature says `faults` ([F1]) and `contingent` ([F5]).
    faults: bool,
    contingent: bool,
    /// How the callable is invoked: by a decision, or as an async control.
    mode: Mode,
}

fn opposite(operator: Binary) -> Binary {
    match operator {
        Binary::Less => Binary::GreaterEqual,
        Binary::LessEqual => Binary::Greater,
        Binary::Greater => Binary::LessEqual,
        Binary::GreaterEqual => Binary::Less,
        Binary::Equal => Binary::NotEqual,
        Binary::NotEqual => Binary::Equal,
        other => other,
    }
}

fn compare(operator: Binary, a: Range, b: Range) -> Tri {
    let less = |a: Range, b: Range| {
        if a.hi < b.lo {
            Tri::True
        } else if a.lo >= b.hi {
            Tri::False
        } else {
            Tri::Unknown
        }
    };
    let less_equal = |a: Range, b: Range| {
        if a.hi <= b.lo {
            Tri::True
        } else if a.lo > b.hi {
            Tri::False
        } else {
            Tri::Unknown
        }
    };
    let equal = if a.as_point().is_some() && a.as_point() == b.as_point() {
        Tri::True
    } else if a.meet(b).is_empty() {
        Tri::False
    } else {
        Tri::Unknown
    };
    match operator {
        Binary::Less => less(a, b),
        Binary::LessEqual => less_equal(a, b),
        Binary::Greater => less(b, a),
        Binary::GreaterEqual => less_equal(b, a),
        Binary::Equal => equal,
        Binary::NotEqual => equal.not(),
        _ => Tri::Unknown,
    }
}

/// `a` without the value `point`, when that value is one of its ends.
fn without(a: Range, point: Option<i128>) -> Range {
    match point {
        Some(value) if a.lo == value && a.hi == value => Range { lo: 1, hi: 0 },
        Some(value) if a.lo == value => Range {
            lo: value + 1,
            hi: a.hi,
        },
        Some(value) if a.hi == value => Range {
            lo: a.lo,
            hi: value - 1,
        },
        _ => a,
    }
}

fn literal_of(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::Integer(value) => value.to_i128(),
        Expr::Unary(Unary::Negate, inner) => match &**inner {
            Expr::Integer(value) => value.to_i128().map(|value| -value),
            _ => None,
        },
        _ => None,
    }
}

/// The interval reasoning: what an expression is worth on a history, whether
/// its obligations hold there, and what a condition adds.
struct Lib<'a> {
    functions: &'a [FnSig],
    types: &'a Types,
}

impl Lib<'_> {
    fn function(&self, name: &str) -> Option<&FnSig> {
        self.functions.iter().find(|function| function.name == name)
    }

    /// The integer type that a name or a call in `expr` gives it. An
    /// expression of literals alone has none, and is `u32` unless its place
    /// expects another type ([C1]).
    fn anchor(&self, expr: &Expr, env: &Env) -> Option<IntType> {
        match expr {
            Expr::Name(name) => match env.get(name)?.ty.deref_type() {
                Type::Int(ty) => Some(*ty),
                _ => None,
            },
            // [E-Convert]: `τ(e)` has the type `τ`.
            Expr::Call(function, _) => match self.function(function) {
                Some(sig) => match &sig.result {
                    Type::Int(ty) => Some(*ty),
                    _ => None,
                },
                None => numbers::conversion(function),
            },
            Expr::Unary(Unary::Negate, inner) => self.anchor(inner, env),
            Expr::Binary(operator, left, right) if operator.level() >= 4 => {
                self.anchor(left, env).or_else(|| self.anchor(right, env))
            }
            // [E-Limit]: `τ.min` and `τ.max` have the type `τ`.
            Expr::Field(base, field) if breadth::limit_of(base, field).is_some() => {
                breadth::limit_of(base, field).map(|(ty, _)| ty)
            }
            Expr::Field(_, _) | Expr::Index(_, _) => match self.place(expr, env, false)?.0 {
                Type::Int(ty) => Some(ty),
                _ => None,
            },
            Expr::Len(_) => Some(IntType::Usize),
            // [C1]: the branches of a conditional have one type.
            Expr::Cond(_, _, chosen, other) => {
                self.anchor(chosen, env).or_else(|| self.anchor(other, env))
            }
            _ => None,
        }
    }

    /// The type of a place and what is known of the value there: a name
    /// that is available, a field of a struct, an element of a vector. With
    /// `evaluated`, an index has to be known less than the length ([P5]).
    fn place(&self, expr: &Expr, env: &Env, evaluated: bool) -> Option<(Type, Know)> {
        match expr {
            Expr::Name(name) => {
                let slot = env.get(name)?;
                (!slot.gone).then(|| (slot.ty.clone(), slot.know.clone()))
            }
            Expr::Field(base, field) => {
                let (ty, know) = self.place(base, env, evaluated)?;
                let Type::Named(name) = ty.deref_type() else {
                    return None;
                };
                let info = self.types.structure(name)?;
                let index = info.fields.iter().position(|(seen, _)| seen == field)?;
                let field_ty = info.fields[index].1.clone();
                let know = match know {
                    Know::Struct(mut fields) => fields.swap_remove(index),
                    _ => self.types.top(&field_ty),
                };
                Some((field_ty, know))
            }
            Expr::Index(base, index) => {
                let (ty, know) = self.place(base, env, evaluated)?;
                let (Type::Vector(item), Know::Sized(length)) = (ty.deref_type().clone(), know)
                else {
                    return None;
                };
                let position = self.int(index, env, evaluated.then_some(IntType::Usize))?;
                if evaluated && !(position.flow.lo >= 0 && position.flow.hi < length.lo) {
                    return None;
                }
                let know = self.types.top(&item);
                Some((*item, know))
            }
            _ => None,
        }
    }

    /// The name and the fields that lead to a place without an index.
    fn path(&self, expr: &Expr, env: &Env) -> Option<(String, Vec<usize>)> {
        match expr {
            Expr::Name(name) => Some((name.clone(), Vec::new())),
            Expr::Field(base, field) => {
                let (root, mut steps) = self.path(base, env)?;
                let Type::Named(name) = self.place(base, env, false)?.0.deref_type().clone() else {
                    return None;
                };
                let info = self.types.structure(&name)?;
                steps.push(info.fields.iter().position(|(seen, _)| seen == field)?);
                Some((root, steps))
            }
            _ => None,
        }
    }

    /// The value of an integer expression on `env`. With `fit`, the
    /// expression is evaluated ([E-Arith], [E-Fn]) and the answer is `None`
    /// unless every obligation of [P5] and [P3] follows from the intervals.
    /// Without, it is a term of a formula ([E-Formula]) and has no
    /// obligations.
    fn int(&self, expr: &Expr, env: &Env, fit: Option<IntType>) -> Option<Val> {
        let fits = |val: Val| match fit {
            Some(ty) if !val.flow.within(fit_range(ty)) => None,
            _ => Some(val),
        };
        match expr {
            Expr::Integer(_) | Expr::Unary(Unary::Negate, _) if literal_of(expr).is_some() => {
                fits(Val::constant(literal_of(expr)?))
            }
            Expr::Unary(Unary::Negate, inner) => {
                let operand = self.int(inner, env, fit)?;
                fits(Val {
                    flow: negate(operand.flow),
                    declared: negate(operand.declared),
                    constant: operand.constant.and_then(i128::checked_neg),
                })
            }
            Expr::Name(name) => match env.get(name)? {
                Slot { gone: true, .. } => None,
                Slot {
                    know: Know::Int(val),
                    ..
                } => Some(*val),
                _ => None,
            },
            // A limit is a value of its type, as a name is: it is no result
            // of an operator, so it has none of the obligations of one.
            Expr::Field(base, field) if breadth::limit_of(base, field).is_some() => {
                let (ty, max) = breadth::limit_of(base, field)?;
                Some(breadth::limit_val(ty, max))
            }
            Expr::Field(_, _) | Expr::Index(_, _) => match self.place(expr, env, fit.is_some())? {
                (_, Know::Int(val)) => Some(val),
                _ => None,
            },
            // [A3]: a length is a value of `usize`.
            Expr::Len(inner) => match self.place(inner, env, fit.is_some())? {
                (_, Know::Sized(length)) => Some(Val {
                    flow: length.meet(value_range(IntType::Usize)),
                    declared: declared_range(IntType::Usize),
                    constant: None,
                }),
                _ => None,
            },
            // The operands of a total operator are evaluated with their
            // obligations, and its result needs none ([E-Arith]). Its type is
            // that of the place, or of a name among its operands ([C1]).
            Expr::Binary(operator, left, right) if numbers::is_total(*operator) => {
                let a = self.int(left, env, fit)?;
                let b = self.int(right, env, fit)?;
                Some(match fit.or_else(|| self.anchor(expr, env)) {
                    Some(ty) => numbers::total(*operator, a, b, ty),
                    None => Val::unknown(),
                })
            }
            Expr::Binary(operator, left, right) => {
                let a = self.int(left, env, fit)?;
                let b = self.int(right, env, fit)?;
                let val = match operator {
                    Binary::Add => Val {
                        flow: add(a.flow, b.flow),
                        declared: add(a.declared, b.declared),
                        constant: a
                            .constant
                            .zip(b.constant)
                            .and_then(|(x, y)| x.checked_add(y)),
                    },
                    Binary::Subtract => Val {
                        flow: subtract(a.flow, b.flow),
                        declared: subtract(a.declared, b.declared),
                        constant: a
                            .constant
                            .zip(b.constant)
                            .and_then(|(x, y)| x.checked_sub(y)),
                    },
                    Binary::Multiply => match (a.constant, b.constant) {
                        (Some(x), Some(y)) => {
                            x.checked_mul(y).map_or(Val::unknown(), Val::constant)
                        }
                        (Some(factor), None) => Val {
                            flow: scale(b.flow, factor),
                            declared: scale(b.declared, factor),
                            constant: None,
                        },
                        (None, Some(factor)) => Val {
                            flow: scale(a.flow, factor),
                            declared: scale(a.declared, factor),
                            constant: None,
                        },
                        (None, None) => Val {
                            flow: product_by_planes(a.flow, a.declared, b.flow, b.declared),
                            declared: if a.declared.bounded() && b.declared.bounded() {
                                multiply(a.declared, b.declared)
                            } else {
                                Range::ALL
                            },
                            constant: None,
                        },
                    },
                    Binary::Divide | Binary::Remainder => {
                        let quotient = *operator == Binary::Divide;
                        match (b.constant, a.constant) {
                            (Some(0), _) => {
                                if fit.is_some() {
                                    return None;
                                }
                                Val::unknown()
                            }
                            (Some(divisor), Some(dividend)) => Val::constant(if quotient {
                                dividend / divisor
                            } else {
                                dividend % divisor
                            }),
                            (Some(divisor), None) => {
                                if quotient {
                                    Val {
                                        flow: divide_by_literal(a.flow, divisor),
                                        declared: divide_by_literal(a.declared, divisor),
                                        constant: None,
                                    }
                                } else {
                                    Val {
                                        flow: remainder_by_literal(a.flow, divisor),
                                        declared: remainder_declared(a.declared, divisor),
                                        constant: None,
                                    }
                                }
                            }
                            (None, _) => {
                                let flow = if quotient {
                                    divide_by_term(a.flow, b.flow)
                                } else {
                                    remainder_by_term(a.flow, b.flow)
                                };
                                match flow {
                                    Some(flow) => Val {
                                        flow,
                                        declared: Range::ALL,
                                        constant: None,
                                    },
                                    None => {
                                        if fit.is_some() {
                                            return None;
                                        }
                                        Val::unknown()
                                    }
                                }
                            }
                        }
                    }
                    _ => return None,
                };
                fits(val)
            }
            // [E-Convert], [I6]: `τ(e)` is the term `e`, evaluated as an
            // integer of its own type, or as one of `τ` where it is literals
            // alone, and it is a value of `τ` ([P5]).
            Expr::Call(function, arguments) if self.function(function).is_none() => {
                let target = numbers::conversion(function)?;
                let [operand] = arguments.as_slice() else {
                    return None;
                };
                let source = self.anchor(operand, env).unwrap_or(target);
                let val = self.int(operand, env, fit.map(|_| source))?;
                match fit {
                    Some(_) if !val.flow.within(fit_range(target)) => None,
                    _ => Some(val),
                }
            }
            Expr::Call(function, arguments) => {
                let sig = self.function(function)?;
                let inner = self.bind_arguments(sig, arguments, env, fit.is_some())?;
                // [I8]: the call is the body on the argument terms. Its own
                // obligations were proved where the function is declared.
                self.int(&sig.body, &inner, None)
            }
            // [E-Cond], [I14], [P7] (`conditionals.rs`).
            Expr::Cond(choice, condition, chosen, other) => {
                self.conditional(*choice, condition, chosen, other, env, fit)
            }
            _ => None,
        }
    }

    fn bind_arguments(
        &self,
        sig: &FnSig,
        arguments: &[Expr],
        env: &Env,
        evaluated: bool,
    ) -> Option<Env> {
        let mut inner = Env::new();
        for (index, (parameter, ty)) in sig.params.iter().enumerate() {
            let argument = arguments.get(index)?;
            let know = match ty {
                Type::Int(int_ty) => {
                    let val = self.int(argument, env, evaluated.then_some(*int_ty))?;
                    if evaluated && !val.flow.within(sig.pre[index]) {
                        return None;
                    }
                    Know::Int(val)
                }
                Type::Bool => Know::Bool(self.boolean(argument, env, evaluated)?),
                Type::Float(expected) => {
                    let actual = self.float(argument, env, evaluated)?;
                    if actual.is_some_and(|ty| ty != *expected) {
                        return None;
                    }
                    Know::Opaque
                }
                _ => return None,
            };
            inner.insert(
                parameter.clone(),
                Slot {
                    ty: ty.clone(),
                    mutable: false,
                    know,
                    definition: None,
                    gone: false,
                    turned: false,
                    home: 0,
                    loans: Vec::new(),
                    lent: None,
                },
            );
        }
        Some(inner)
    }

    /// The truth of a Boolean expression on `env`; `None` as for [`Lib::int`].
    fn boolean(&self, expr: &Expr, env: &Env, evaluated: bool) -> Option<Tri> {
        match expr {
            Expr::Boolean(value) => Some(Tri::of(*value)),
            Expr::Name(name) => match env.get(name)? {
                Slot { gone: true, .. } => None,
                Slot {
                    know: Know::Bool(tri),
                    ..
                } => Some(*tri),
                _ => None,
            },
            Expr::Unary(Unary::Not, inner) => Some(self.boolean(inner, env, evaluated)?.not()),
            // [E-Compare]: two places of data of one type whose components
            // compare ([C1]); nothing is known of the answer.
            Expr::Binary(Binary::Equal | Binary::NotEqual, left, right)
                if self
                    .place(left, env, false)
                    .is_some_and(|(ty, _)| !ty.deref_type().is_scalar()) =>
            {
                let (a, _) = self.place(left, env, evaluated)?;
                let (b, _) = self.place(right, env, evaluated)?;
                let ty = a.deref_type();
                (ty == b.deref_type() && self.types.comparable(ty)).then_some(Tri::Unknown)
            }
            Expr::Binary(Binary::And, left, right) => {
                // [E-Bool], [P7]: the right operand is evaluated, and its
                // obligations are proved, where the left one is true.
                let first = self.boolean(left, env, evaluated)?;
                let mut then = env.clone();
                let second = if self.refine(left, true, &mut then) {
                    self.boolean(right, &then, evaluated)?
                } else {
                    Tri::False
                };
                Some(first.and(second))
            }
            Expr::Binary(Binary::Or, left, right) => {
                let first = self.boolean(left, env, evaluated)?;
                let mut otherwise = env.clone();
                let second = if self.refine(left, false, &mut otherwise) {
                    self.boolean(right, &otherwise, evaluated)?
                } else {
                    Tri::True
                };
                Some(first.or(second))
            }
            // [E-Float]: a comparison of floats is a symbol of the logic
            // ([I6]); its operands ask what their integers ask.
            Expr::Binary(operator, left, right)
                if operator.level() == 3
                    && self.float_comparison(left, right, env, evaluated).is_some() =>
            {
                self.float_comparison(left, right, env, evaluated).flatten()
            }
            Expr::Binary(operator, left, right) if operator.level() == 3 => {
                let ty = self
                    .anchor(left, env)
                    .or_else(|| self.anchor(right, env))
                    .unwrap_or(IntType::U32);
                let fit = evaluated.then_some(ty);
                let a = self.int(left, env, fit)?;
                let b = self.int(right, env, fit)?;
                Some(compare(*operator, a.flow, b.flow))
            }
            Expr::Call(function, arguments) => {
                let sig = self.function(function)?;
                let inner = self.bind_arguments(sig, arguments, env, evaluated)?;
                self.boolean(&sig.body, &inner, false)
            }
            _ => None,
        }
    }

    /// Adds to `env` what follows from `expr` having the value `polarity`.
    /// False when it cannot have it.
    fn refine(&self, expr: &Expr, polarity: bool, env: &mut Env) -> bool {
        match expr {
            Expr::Boolean(value) => *value == polarity,
            Expr::Name(name) => {
                let Some(slot) = env.get_mut(name) else {
                    return true;
                };
                let Know::Bool(seen) = slot.know else {
                    return true;
                };
                if seen == Tri::of(!polarity) {
                    return false;
                }
                slot.know = Know::Bool(Tri::of(polarity));
                match slot.definition.clone() {
                    Some(definition) => self.refine(&definition, polarity, env),
                    None => true,
                }
            }
            Expr::Unary(Unary::Not, inner) => self.refine(inner, !polarity, env),
            Expr::Binary(Binary::And, left, right) => {
                if polarity {
                    self.refine(left, true, env) && self.refine(right, true, env)
                } else {
                    self.refine_one_of(left, right, false, env)
                }
            }
            Expr::Binary(Binary::Or, left, right) => {
                if polarity {
                    self.refine_one_of(left, right, true, env)
                } else {
                    self.refine(left, false, env) && self.refine(right, false, env)
                }
            }
            Expr::Binary(operator, left, right) if operator.level() == 3 => {
                self.refine_comparison(*operator, left, right, polarity, env)
            }
            other => self.boolean(other, env, false) != Some(Tri::of(!polarity)),
        }
    }

    /// At least one of the two has the value `wanted`.
    fn refine_one_of(&self, left: &Expr, right: &Expr, wanted: bool, env: &mut Env) -> bool {
        let excluded = Some(Tri::of(!wanted));
        let first = self.boolean(left, env, false) == excluded;
        let second = self.boolean(right, env, false) == excluded;
        match (first, second) {
            (true, true) => false,
            (true, false) => self.refine(right, wanted, env),
            (false, true) => self.refine(left, wanted, env),
            (false, false) => true,
        }
    }

    fn refine_comparison(
        &self,
        operator: Binary,
        left: &Expr,
        right: &Expr,
        polarity: bool,
        env: &mut Env,
    ) -> bool {
        let operator = if polarity {
            operator
        } else {
            opposite(operator)
        };
        let (Some(a), Some(b)) = (self.int(left, env, None), self.int(right, env, None)) else {
            return true;
        };
        let (a, b) = (a.flow, b.flow);
        let up_to = |hi: i128| Range { lo: NEG, hi };
        let from = |lo: i128| Range { lo, hi: POS };
        let (new_a, new_b) = match operator {
            Binary::Less => (a.meet(up_to(below(b.hi))), b.meet(from(above(a.lo)))),
            Binary::LessEqual => (a.meet(up_to(b.hi)), b.meet(from(a.lo))),
            Binary::Greater => (a.meet(from(above(b.lo))), b.meet(up_to(below(a.hi)))),
            Binary::GreaterEqual => (a.meet(from(b.lo)), b.meet(up_to(a.hi))),
            Binary::Equal => (a.meet(b), a.meet(b)),
            Binary::NotEqual => (without(a, b.as_point()), without(b, a.as_point())),
            _ => (a, b),
        };
        if new_a.is_empty() || new_b.is_empty() {
            return false;
        }
        self.narrow(left, new_a, env);
        self.narrow(right, new_b, env);
        true
    }

    /// `expr` lies in `range`: narrow the name it is, or the name it is a
    /// literal away from.
    fn narrow(&self, expr: &Expr, range: Range, env: &mut Env) {
        match expr {
            Expr::Field(_, _) => {
                if let Some((root, steps)) = self.path(expr, env)
                    && let Some(Know::Int(val)) = data::know_at(env, &root, &steps)
                {
                    let narrowed = val.flow.meet(range);
                    if !narrowed.is_empty() {
                        val.flow = narrowed;
                    }
                }
            }
            Expr::Len(inner) => {
                if let Some((root, steps)) = self.path(inner, env)
                    && let Some(Know::Sized(length)) = data::know_at(env, &root, &steps)
                {
                    let narrowed = length.meet(range);
                    if !narrowed.is_empty() {
                        *length = narrowed;
                    }
                }
            }
            Expr::Name(name) => {
                if let Some(Slot {
                    know: Know::Int(val),
                    ..
                }) = env.get_mut(name)
                {
                    let narrowed = val.flow.meet(range);
                    if !narrowed.is_empty() {
                        val.flow = narrowed;
                    }
                }
            }
            Expr::Binary(Binary::Add, left, right) => match (literal_of(left), literal_of(right)) {
                (None, Some(literal)) => {
                    self.narrow(left, subtract(range, Range::point(literal)), env);
                }
                (Some(literal), None) => {
                    self.narrow(right, subtract(range, Range::point(literal)), env);
                }
                _ => {}
            },
            Expr::Binary(Binary::Subtract, left, right) => {
                if let (None, Some(literal)) = (literal_of(left), literal_of(right)) {
                    self.narrow(left, add(range, Range::point(literal)), env);
                }
            }
            _ => {}
        }
    }
}

/// One history of a body that is still running.
#[derive(Clone, Debug)]
struct Path {
    /// `(site, alternative)`, as indices into the sites of the body.
    atoms: Vec<(usize, usize)>,
    env: Env,
}

struct SiteInfo {
    name: String,
    alternatives: Vec<String>,
}

#[derive(Clone)]
struct ParamInfo {
    name: String,
    ty: Type,
    invariant: Option<Range>,
}

#[derive(Clone)]
struct LeaveRecord {
    payload: Vec<Know>,
    assigned: BTreeMap<String, Know>,
}

#[derive(Clone)]
struct LoopInfo {
    name: String,
    params: Vec<ParamInfo>,
    /// The first parameter counts, up to `bound` or down to zero, and every
    /// `↑` moves it. That is what ends the loop.
    counter: String,
    bound: i128,
    up: bool,
    /// The alternatives that a `□` may use, with the types of their payloads.
    planned: Vec<(String, Vec<Type>)>,
    leaves: Vec<Vec<LeaveRecord>>,
    /// The outer names that the body may assign.
    assignable: BTreeSet<String>,
    /// The loans that a spawn at the start of the body gave a set of the
    /// body around the loop, with the set: each later iteration, and what
    /// follows the loop, sees the set hold them ([TK3]).
    carried: Vec<(String, Loan)>,
}

struct Scope {
    sites: Vec<SiteInfo>,
    live: Vec<Path>,
    statements: Vec<Statement>,
    looping: Option<LoopInfo>,
    /// For the work of a lexical boundary, how it and its contingency end.
    work: Option<Work>,
    /// Atoms of the bodies around that hold on every history that runs this
    /// loop ([H4]).
    outer_atoms: Vec<(String, String)>,
}

#[derive(Clone, Default)]
struct ExitRecord {
    used: bool,
    fields: Vec<Option<Range>>,
    params: Vec<Option<Range>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Bind,
    Assign,
    Oblige,
    Test,
    Decide,
    Loop,
    Terminate,
    Data,
    Boundary,
    Supervise,
    Borrow,
    Await,
    Run,
    Set,
    Breadth,
    Apply,
    Invoke,
}

struct Generator<'r> {
    rng: &'r mut Rng,
    functions: Vec<FnSig>,
    callables: Vec<Sig>,
    palette: Vec<IntType>,
    // The control being written.
    scopes: Vec<Scope>,
    fresh: usize,
    /// The count of the names that hold a value an operand lends.
    hidden: usize,
    loops: usize,
    contract: Vec<(String, Vec<(String, Type)>)>,
    parameters: Vec<String>,
    exits: Vec<ExitRecord>,
    effects: BTreeSet<String>,
    /// Whether the program has the data of slice 2, and the types it
    /// declares.
    data: bool,
    types: Types,
    /// Whether the program has the borrows of slice 3 too.
    borrows: bool,
    /// How many calls of functions the expression being written is inside.
    calls: usize,
    /// Whether the expressions of a terminator are being written, or those
    /// of a statement that may fault. What may not be held there is
    /// discharged before it, so its expressions read nothing of a name that
    /// holds an obligation.
    ending: bool,
    /// What the bodies being written are the bodies of.
    unit: Unit,
    /// Whether what is being written permits faults ([F1]), and whether it
    /// is an entry control, which no operation names ([F5](e)).
    faults: bool,
    entry: bool,
    /// The named boundaries declared so far.
    boundaries: Vec<BoundarySig>,
    /// The names that the named boundary being written retains ([F6]).
    retained: BTreeSet<String>,
    /// Whether a statement was written from which a fault leaves what is
    /// being written, and whether a contingency lets one out.
    faulted: bool,
    escaped: bool,
    /// Whether the program has the tasks of slice 4 too, whether the control
    /// being written is async, and the signatures of the async controls
    /// declared so far, defined and extern ([W10]).
    tasks: bool,
    asynchronous: bool,
    asyncs: Vec<Sig>,
    /// A source of its own for the choice of the parameters that a defined
    /// async control borrows ([TK3]), so that a program in which none does
    /// is the program it was before such parameters were written.
    side: Rng,
    /// A source of its own for the payload fields with which a defined
    /// control gives a borrow of a place behind one of its parameters
    /// ([L4]), so that a program in which no control does is the program it
    /// was before such fields were written.
    gives: Rng,
    /// A source of its own for the choice of a `run` in the work of a named
    /// boundary ([W10]), so that a program with none is the program it was
    /// before such runs were written.
    named: Rng,
    /// A source of its own for the choice of a `capture` of an `await` or a
    /// `run` in place of a decision on it, so that a program with none is
    /// the program it was before such captures were written.
    captures: Rng,
    /// A source of its own for the choice of a bulk operation, `split_off`,
    /// `append` or `pop_first`, in place of `pop`, `push` or an operation on
    /// a map (RG15), so that a program with none is the program it was
    /// before such operations were written.
    bulk: Rng,
    /// For each payload field of the contract being written, the parameter
    /// that a borrow in it is derived from ([W9]).
    derived: Vec<Vec<Option<usize>>>,
    /// Whether the program has the forms of phase 5 too (`breadth.rs`), and
    /// a source of its own for every choice of one, so that the programs of
    /// slices 1 to 4 are those they were.
    breadth: bool,
    wide: Rng,
    /// A source of its own for a boundary with marked parameters.
    marks: Rng,
    tree: Option<boxes::Tree>,
    /// Whether the program has the conversions and the total operators of
    /// phase 5 too (`numbers.rs`), and a source of its own for every choice
    /// of one, so that the programs of slice 5 without them are those they
    /// were.
    numbers: bool,
    figures: Rng,
    /// Whether the program has the floats of phase 5 too (`floats.rs`), and
    /// a source of its own for every choice of one, so that the programs of
    /// slice 5 without them are those they were.
    floats: bool,
    fractions: Rng,
    /// Whether a generated pure function may take a float parameter.
    float_calls: bool,
    /// Whether declared structs and variants may have float fields.
    float_fields: bool,
    /// Whether the program changes copies of its maps (`changes.rs`), and a
    /// source of its own for every choice of it, so that the programs of
    /// slice 5 without it are those they were.
    changes: bool,
    edits: Rng,
    /// Whether the program exchanges and moves the elements of its vectors
    /// (`moves.rs`), and a source of its own for every choice of it, so that
    /// the programs of slice 5 without it are those they were.
    moves: bool,
    turns: Rng,
    /// The count of the names of its moves.
    move_names: usize,
    /// Whether the program has the conditional expression of phase 5
    /// (`conditionals.rs`), and a source of its own for every choice of
    /// one, so that the programs of slice 5 without it are those they were.
    conditionals: bool,
    choices: Rng,
    /// Whether a float expression may be a conditional (a program with
    /// conditionals and floats), with a source of its own for that choice,
    /// so that a program in which none is chosen is the program it was.
    float_conditionals: bool,
    float_choices: Rng,
    /// Whether a conditional may be written as a select `‽` (a program with
    /// conditionals), with a source of its own for that choice, so that a
    /// program in which none is chosen is the program it was.
    selects: bool,
    picks: Rng,
    /// A name that the operands of the next call take where a parameter is
    /// a borrow of its type (`changes.rs`).
    offer: Option<String>,
    /// Whether the program has the closures of phase 5 (`closures.rs`), and
    /// a source of its own for every choice of them, so that the programs
    /// of slice 5 without them are those they were; the callable parameters
    /// of the control being written, and the choosers written so far.
    closures: bool,
    lambdas: Rng,
    /// Whether a function type written for a callable parameter may take or
    /// give a float, and a lambda capture one (a program with closures and
    /// floats); with a source of its own, so that the closures of a program
    /// without floats are those they were.
    float_closures: bool,
    float_lambdas: Rng,
    applicable: Vec<(String, crate::typed::Callable)>,
    choosers: Vec<Sig>,
    /// Whether the control being written is the caller written last in a
    /// program with closures, which has no callable parameter itself.
    calling: bool,
    /// Whether the program has the slices of phase 5 (`slices.rs`), and a
    /// source of its own for every choice of them, so that the programs of
    /// slice 5 without them are those they were.
    slices: bool,
    cuts: Rng,
    /// Whether the program slices fresh vectors of floats (a program with
    /// slices and floats), with a source of its own, so that a program in
    /// which none is written is the program it was.
    float_slices: bool,
    float_cuts: Rng,
    /// Whether the program has the two views between text and bytes
    /// (`bytes.rs`), and a source of its own for every choice of them, so
    /// that the programs of slice 5 without them are those they were.
    byte_views: bool,
    octets: Rng,
    /// Whether the program has cells (`cells.rs`): the type of what they
    /// hold, where it has. A source of its own makes that choice and every
    /// choice of an episode, so that the programs of slice 5 without cells
    /// are those they were.
    shared: Option<cells::Shared>,
    shares: Rng,
    // A separate draw keeps the ordinary cell episodes unchanged in
    // programs in which no member is lent a cell.
    cell_tasks: Rng,
    lent_cell: bool,
    /// Whether the program has promises (`promises.rs`): the type of what
    /// their links carry, where it has. A source of its own makes that
    /// choice and every choice of an episode, so that the programs of
    /// slice 5 without promises are those they were.
    promised: Option<promises::Promised>,
    promises: Rng,
    /// Whether the program has `await first` (`firsts.rs`): the type of
    /// what the links and the members of its episodes carry, where it has.
    /// A source of its own makes that choice and every choice of an
    /// episode but the operands of a host operation, so that the programs
    /// of slice 5 without the form are those they were.
    firsts: Option<firsts::Firsts>,
    races: Rng,
    /// Whether an episode of `await first` began: only then are the
    /// controls of `firsts.rs` declared, so that a program in which none
    /// began is the program it was.
    raced: bool,
    /// A separate draw selects interpolation and its operands. Other programs
    /// retain the same choices of expressions and statements.
    text_draws: Option<Rng>,
    view: Option<views::View>,
    view_draws: Rng,
    view_used: bool,
}

fn conjunction(parts: Vec<Expr>) -> Option<Expr> {
    parts
        .into_iter()
        .reduce(|left, right| bin(Binary::And, left, right))
}

fn and_selector(left: &Selector, right: Selector) -> Selector {
    match left {
        Selector::Top => right,
        _ => Selector::And(Box::new(left.clone()), Box::new(right)),
    }
}

fn holds(scope: &Scope, selector: &Selector, path: &Path) -> bool {
    match selector {
        Selector::Top => true,
        Selector::Atom(site, alternative) => {
            match scope.sites.iter().position(|seen| &seen.name == site) {
                Some(index) => scope.sites[index]
                    .alternatives
                    .iter()
                    .position(|seen| seen == alternative)
                    .is_some_and(|which| path.atoms.contains(&(index, which))),
                None => scope
                    .outer_atoms
                    .iter()
                    .any(|(seen, which)| seen == site && which == alternative),
            }
        }
        Selector::Not(inner) => !holds(scope, inner, path),
        Selector::And(left, right) => holds(scope, left, path) && holds(scope, right, path),
        Selector::Or(left, right) => holds(scope, left, path) || holds(scope, right, path),
    }
}

/// What holds on every one of `paths`.
fn merge(paths: &[&Path]) -> Env {
    let Some((first, rest)) = paths.split_first() else {
        return Env::new();
    };
    let mut env = first.env.clone();
    for other in rest {
        env.retain(|name, slot| match other.env.get(name) {
            Some(theirs) if theirs.ty == slot.ty && theirs.mutable == slot.mutable => {
                slot.know = slot.know.hull(&theirs.know);
                slot.gone |= theirs.gone;
                slot.turned &= theirs.turned;
                for loan in &theirs.loans {
                    if !slot.loans.contains(loan) {
                        slot.loans.push(loan.clone());
                    }
                }
                slot.lent = slot.lent.max(theirs.lent);
                let same = match (&slot.definition, &theirs.definition) {
                    (Some(ours), Some(theirs)) => ours.to_string() == theirs.to_string(),
                    _ => false,
                };
                if !same {
                    slot.definition = None;
                }
                true
            }
            _ => false,
        });
    }
    env
}

fn parameter(name: &str, ty: &Type) -> Parameter {
    Parameter {
        name: name.to_string(),
        ty: ty.clone(),
        origins: Vec::new(),
    }
}

impl Generator<'_> {
    fn lib(&self) -> Lib<'_> {
        Lib {
            functions: &self.functions,
            types: &self.types,
        }
    }

    fn scope(&self) -> &Scope {
        &self.scopes[self.scopes.len() - 1]
    }

    fn scope_mut(&mut self) -> &mut Scope {
        let last = self.scopes.len() - 1;
        &mut self.scopes[last]
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.fresh += 1;
        // With the forms of phase 5 no name is that of an integer type, such
        // as a counter `i8` or a set `u16`, so that `τ.min` and `τ.max` are
        // its limits wherever they stand ([E-Limit]).
        while self.breadth && IntType::from_name(&format!("{prefix}{}", self.fresh)).is_some() {
            self.fresh += 1;
        }
        format!("{prefix}{}", self.fresh)
    }

    fn push(&mut self, selector: &Selector, command: Command) {
        self.scope_mut()
            .statements
            .push(stmt(selector.clone(), command));
    }

    /// A type for a name, a parameter or a field. Most integers of one
    /// program have one of a few types, so that expressions find names to
    /// combine: both operands of an operator have one type ([C1]).
    fn random_type(&mut self) -> Type {
        if self.rng.chance(1, 6) {
            Type::Bool
        } else if self.rng.chance(4, 5) {
            Type::Int(*self.rng.pick(&self.palette))
        } else {
            Type::Int(*self.rng.pick(&IntType::ALL))
        }
    }

    // Literals and intervals.

    fn literal(&mut self, ty: IntType) -> i128 {
        let fit = fit_range(ty);
        match self.rng.below(24) {
            0 => fit.lo,
            1 => fit.hi,
            2 => fit.hi - 1,
            _ if ty.is_signed() => self.rng.range(-9, 9),
            _ => self.rng.range(0, 9),
        }
    }

    /// A value of `range`, which has both ends, with its ends preferred.
    fn literal_in(&mut self, range: Range) -> i128 {
        let span = range.hi - range.lo;
        match self.rng.below(6) {
            0 => range.lo,
            1 => range.hi,
            2 => (range.lo + 1).min(range.hi),
            3 => (range.hi - 1).max(range.lo),
            _ => range.lo + self.rng.range(0, span.min(12)),
        }
    }

    /// An interval of values of `ty` for a precondition, an invariant or a
    /// condition. Its lower end is a literal of the type on every target.
    fn subrange(&mut self, ty: IntType) -> Range {
        let value = value_range(ty);
        let fit = fit_range(ty);
        match self.rng.below(6) {
            0 => Range::new(0, self.rng.range(0, 9)),
            1 => {
                let lo = self.rng.range(fit.lo.max(-20), 20);
                Range::new(lo, (lo + self.rng.range(0, 30)).min(fit.hi))
            }
            2 => Range::new(fit.hi - self.rng.range(0, 9), fit.hi),
            3 => Range::new(fit.lo, fit.lo + self.rng.range(0, 9)),
            4 => Range::new(value.lo, self.rng.range(0, 100)),
            _ => Range::new(self.rng.range(fit.lo.max(-5), 50), value.hi),
        }
    }

    /// The conjuncts that say `subject` lies in `range`, where that is more
    /// than its type says.
    fn bounds(&mut self, subject: &Expr, range: Range, ty: IntType) -> Vec<Expr> {
        let value = value_range(ty);
        let mut out = Vec::new();
        if range.lo > value.lo {
            let literal = int(range.lo);
            out.push(match self.rng.below(4) {
                0 => bin(Binary::LessEqual, literal, subject.clone()),
                1 => Expr::Unary(
                    Unary::Not,
                    Box::new(bin(Binary::Less, subject.clone(), literal)),
                ),
                _ => bin(Binary::GreaterEqual, subject.clone(), literal),
            });
        }
        if range.hi < value.hi {
            let literal = int(range.hi);
            out.push(match self.rng.below(4) {
                0 => bin(Binary::GreaterEqual, literal, subject.clone()),
                1 => bin(Binary::Less, subject.clone(), int(range.hi + 1)),
                _ => bin(Binary::LessEqual, subject.clone(), literal),
            });
        }
        if out.len() == 2 && self.rng.chance(1, 2) {
            out.swap(0, 1);
        }
        out
    }

    // Expressions.

    fn names_of(env: &Env, ty: &Type) -> Vec<String> {
        env.iter()
            .filter(|(_, slot)| &slot.ty == ty && !slot.gone)
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The available names of the type `ty`, and with the borrows of
    /// slice 3 the borrow names through which a value of it is read.
    fn readable(&self, env: &Env, ty: &Type) -> Vec<String> {
        let mut names = Self::names_of(env, ty);
        if self.borrows {
            names.extend(
                env.iter()
                    .filter(|(_, slot)| {
                        !slot.gone && matches!(&slot.ty, Type::Ref(_, inner) if **inner == *ty)
                    })
                    .map(|(name, _)| name.clone()),
            );
        }
        names
    }

    fn atom(&mut self, env: &Env, ty: IntType) -> Expr {
        if self.breadth && self.wide.chance(1, 16) {
            return self.limit_atom(ty);
        }
        if self.data
            && self.rng.chance(1, 3)
            && let Some(place) = self.int_place(env, ty)
        {
            return place;
        }
        let names = self.readable(env, &Type::Int(ty));
        if !names.is_empty() && self.rng.chance(3, 4) {
            name(self.rng.pick(&names))
        } else {
            int(self.literal(ty))
        }
    }

    /// An integer expression of `ty` whose obligations hold on `env`.
    fn gen_int(&mut self, env: &Env, ty: IntType, depth: u8) -> (Expr, Val) {
        for _ in 0..6 {
            let proposal = self.propose_int(env, ty, depth);
            if let Some(val) = self.lib().int(&proposal, env, Some(ty)) {
                return (proposal, val);
            }
        }
        for _ in 0..4 {
            let proposal = self.atom(env, ty);
            if let Some(val) = self.lib().int(&proposal, env, Some(ty)) {
                return (proposal, val);
            }
        }
        (int(0), Val::constant(0))
    }

    /// An operand for an operator: an expression, brought into a small
    /// interval by `mod` or `÷` when it is wide.
    fn operand(&mut self, env: &Env, ty: IntType, depth: u8) -> Expr {
        let (expr, val) = self.gen_int(env, ty, depth - 1);
        let wide = val.flow.width().is_none_or(|width| width > 64);
        if wide && self.rng.chance(2, 3) {
            self.tame(expr, ty)
        } else {
            expr
        }
    }

    fn tame(&mut self, expr: Expr, ty: IntType) -> Expr {
        let fit = fit_range(ty);
        if self.rng.chance(3, 4) {
            bin(Binary::Remainder, expr, int(self.rng.range(2, 9)))
        } else {
            let divisor = *self.rng.pick(&[2, 3, 16, 100, 1000]);
            bin(Binary::Divide, expr, int(divisor.min(fit.hi)))
        }
    }

    fn propose_int(&mut self, env: &Env, ty: IntType, depth: u8) -> Expr {
        if depth == 0 || self.rng.chance(1, 4) {
            return self.atom(env, ty);
        }
        if self.numbers
            && self.figures.chance(1, 5)
            && let Some(number) = self.number(env, ty, depth)
        {
            return number;
        }
        if self.conditionals && self.choices.chance(1, 6) {
            return self.conditional(env, ty, depth);
        }
        let signed = ty.is_signed();
        match self.rng.below(12) {
            0 | 1 => {
                let left = self.operand(env, ty, depth);
                let right = self.operand(env, ty, depth);
                bin(Binary::Add, left, right)
            }
            2 | 3 => {
                let left = self.operand(env, ty, depth);
                let right = self.operand(env, ty, depth);
                bin(Binary::Subtract, left, right)
            }
            4 => {
                // [A9]: a product of two terms is bounded through the
                // declared intervals of its operands, so both are remainders.
                let left = self.gen_int(env, ty, depth - 1).0;
                let right = self.gen_int(env, ty, depth - 1).0;
                bin(
                    Binary::Multiply,
                    bin(Binary::Remainder, left, int(self.rng.range(2, 9))),
                    bin(Binary::Remainder, right, int(self.rng.range(2, 9))),
                )
            }
            5 => {
                let factor = if signed {
                    self.rng.range(-3, 5)
                } else {
                    self.rng.range(0, 5)
                };
                let other = self.operand(env, ty, depth);
                if self.rng.chance(1, 2) {
                    bin(Binary::Multiply, int(factor), other)
                } else {
                    bin(Binary::Multiply, other, int(factor))
                }
            }
            6 | 7 => {
                let operator = if self.rng.chance(1, 2) {
                    Binary::Divide
                } else {
                    Binary::Remainder
                };
                let mut divisor = self.rng.range(1, 9);
                if signed && self.rng.chance(1, 4) {
                    divisor = -divisor;
                }
                let left = self.gen_int(env, ty, depth - 1).0;
                bin(operator, left, int(divisor))
            }
            8 => {
                // [A8]: a divisor that is a term has to be known nonzero.
                let operator = if self.rng.chance(1, 2) {
                    Binary::Divide
                } else {
                    Binary::Remainder
                };
                let left = self.gen_int(env, ty, depth - 1).0;
                let right = self.gen_int(env, ty, depth - 1).0;
                bin(operator, left, right)
            }
            9 => self
                .call(env, &Type::Int(ty), depth)
                .unwrap_or_else(|| self.atom(env, ty)),
            10 if signed => {
                let inner = self.operand(env, ty, depth);
                Expr::Unary(Unary::Negate, Box::new(inner))
            }
            _ => self.operand(env, ty, depth),
        }
    }

    /// A call of a function with result `result`, with arguments that
    /// satisfy its precondition.
    fn call(&mut self, env: &Env, result: &Type, depth: u8) -> Option<Expr> {
        let candidates: Vec<usize> = (0..self.functions.len())
            .filter(|&index| &self.functions[index].result == result)
            .collect();
        if candidates.is_empty() || self.calls >= MAX_CALLS {
            return None;
        }
        let index = *self.rng.pick(&candidates);
        self.calls += 1;
        let arguments = self.call_arguments(env, index, depth);
        self.calls -= 1;
        Some(Expr::Call(self.functions[index].name.clone(), arguments?))
    }

    fn call_arguments(&mut self, env: &Env, index: usize, depth: u8) -> Option<Vec<Expr>> {
        let params = self.functions[index].params.clone();
        let pre = self.functions[index].pre.clone();
        let mut arguments = Vec::new();
        for (position, (_, ty)) in params.iter().enumerate() {
            arguments.push(match ty {
                Type::Int(int_ty) => self.gen_int_in(env, *int_ty, pre[position])?.0,
                Type::Bool => self.gen_bool(env, depth.saturating_sub(1)).0,
                Type::Float(ty) => self.gen_float(env, *ty, depth.saturating_sub(1)),
                _ => return None,
            });
        }
        Some(arguments)
    }

    /// An integer expression of `ty` that is known to lie in `target`.
    fn gen_int_in(&mut self, env: &Env, ty: IntType, target: Range) -> Option<(Expr, Val)> {
        let target = target.meet(fit_range(ty));
        if target.is_empty() {
            return None;
        }
        for _ in 0..3 {
            let (expr, val) = self.gen_int(env, ty, 2);
            if val.flow.within(target) {
                return Some((expr, val));
            }
        }
        let names = Self::names_of(env, &Type::Int(ty));
        let flow_of = |name: &String| match &env[name].know {
            Know::Int(val) => val.flow,
            _ => Range::ALL,
        };
        let inside: Vec<&String> = names
            .iter()
            .filter(|name| flow_of(name).within(target))
            .collect();
        if !inside.is_empty() && self.rng.chance(1, 2) {
            let chosen = (*self.rng.pick(&inside)).clone();
            let val = self.lib().int(&name(&chosen), env, Some(ty))?;
            return Some((name(&chosen), val));
        }
        let width = target.width()?;
        if width >= 2 && !names.is_empty() && self.rng.chance(2, 3) {
            let chosen = self.rng.pick(&names).clone();
            if flow_of(&chosen).lo >= 0 {
                let modulus = width.min(2 + self.rng.range(0, 14));
                let mut expr = bin(Binary::Remainder, name(&chosen), int(modulus));
                if target.lo > 0 {
                    expr = bin(Binary::Add, expr, int(target.lo));
                } else if target.lo < 0 {
                    expr = bin(Binary::Subtract, expr, int(-target.lo));
                }
                if let Some(val) = self.lib().int(&expr, env, Some(ty))
                    && val.flow.within(target)
                {
                    return Some((expr, val));
                }
            }
        }
        let literal = self.literal_in(target);
        Some((int(literal), Val::constant(literal)))
    }

    /// A Boolean expression whose obligations hold on `env`.
    fn gen_bool(&mut self, env: &Env, depth: u8) -> (Expr, Tri) {
        for _ in 0..6 {
            let proposal = self.propose_bool(env, depth);
            if let Some(tri) = self.lib().boolean(&proposal, env, true) {
                return (proposal, tri);
            }
        }
        let value = self.rng.chance(1, 2);
        (Expr::Boolean(value), Tri::of(value))
    }

    fn propose_bool(&mut self, env: &Env, depth: u8) -> Expr {
        let bools = self.readable(env, &Type::Bool);
        let choice = self.rng.below(if depth == 0 { 7 } else { 12 });
        match choice {
            0 if !bools.is_empty() => name(self.rng.pick(&bools)),
            1 if self.rng.chance(1, 4) => Expr::Boolean(self.rng.chance(1, 2)),
            0..=6 => self.comparison(env, depth),
            7 => {
                let inner = self.propose_bool(env, depth - 1);
                Expr::Unary(Unary::Not, Box::new(inner))
            }
            8 | 9 => {
                // The right operand may rely on the left one ([E-Bool]).
                let conjunction = choice == 8;
                let left = self.gen_bool(env, depth - 1).0;
                let mut after = env.clone();
                let right = if self.lib().refine(&left, conjunction, &mut after) {
                    self.gen_bool(&after, depth - 1).0
                } else {
                    self.gen_bool(env, depth - 1).0
                };
                let operator = if conjunction { Binary::And } else { Binary::Or };
                bin(operator, left, right)
            }
            _ => self
                .call(env, &Type::Bool, depth)
                .unwrap_or_else(|| self.comparison(env, depth)),
        }
    }

    fn comparison(&mut self, env: &Env, depth: u8) -> Expr {
        if self.floats
            && self.fractions.chance(1, 4)
            && let Some(comparison) = self.compare_floats(env, depth)
        {
            return comparison;
        }
        if self.breadth
            && self.wide.chance(1, 4)
            && let Some(equality) = self.data_equality(env)
        {
            return equality;
        }
        let typed: Vec<IntType> = env
            .values()
            .filter_map(|slot| match &slot.ty {
                Type::Int(ty) => Some(*ty),
                _ => None,
            })
            .collect();
        let ty = if !typed.is_empty() && self.rng.chance(5, 6) {
            *self.rng.pick(&typed)
        } else {
            *self.rng.pick(&IntType::ALL)
        };
        let depth = depth.min(2);
        let (mut left, left_val) = self.gen_int(env, ty, depth);
        let near = left_val.flow.meet(fit_range(ty));
        let mut right = if self.rng.chance(1, 2) && !near.is_empty() {
            // A literal at or beside what the left side can be.
            let fit = fit_range(ty);
            let literal = self.literal_in(near) + self.rng.range(-1, 1);
            int(literal.clamp(fit.lo, fit.hi))
        } else {
            self.gen_int(env, ty, depth).0
        };
        let anchored =
            self.lib().anchor(&left, env).is_some() || self.lib().anchor(&right, env).is_some();
        if !anchored && ty != IntType::U32 {
            // Literals alone are `u32` ([C1]).
            let empty = Env::new();
            left = self.gen_int(&empty, IntType::U32, 1).0;
            right = self.gen_int(&empty, IntType::U32, 1).0;
        }
        if self.rng.chance(1, 4) {
            std::mem::swap(&mut left, &mut right);
        }
        bin(*self.rng.pick(&COMPARISONS), left, right)
    }

    fn gen_expr(&mut self, env: &Env, ty: &Type, depth: u8) -> (Expr, Know) {
        match ty {
            Type::Int(int_ty) => {
                let (expr, val) = self.gen_int(env, *int_ty, depth);
                (expr, Know::Int(val))
            }
            Type::Float(float_ty) => (self.gen_float(env, *float_ty, depth), Know::Opaque),
            _ => {
                let (expr, tri) = self.gen_bool(env, depth.min(2));
                (expr, Know::Bool(tri))
            }
        }
    }

    /// A formula that the intervals of `env` make true.
    fn fact(&mut self, env: &Env) -> Expr {
        for _ in 0..8 {
            let proposal = self.propose_fact(env, 2);
            if self.lib().boolean(&proposal, env, false) == Some(Tri::True) {
                return proposal;
            }
        }
        Expr::Boolean(true)
    }

    fn propose_fact(&mut self, env: &Env, depth: u8) -> Expr {
        let ints: Vec<(String, IntType, Range)> = env
            .iter()
            .filter(|(_, slot)| !slot.gone)
            .filter_map(|(name, slot)| match (&slot.ty, &slot.know) {
                (Type::Int(ty), Know::Int(val)) => Some((name.clone(), *ty, val.flow)),
                (Type::Ref(_, inner), Know::Int(val)) if self.borrows => match **inner {
                    Type::Int(ty) => Some((name.clone(), ty, val.flow)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        match self.rng.below(if depth == 0 { 6 } else { 9 }) {
            0..=2 if !ints.is_empty() => {
                // An interval of a name, at its ends or beyond them.
                let (subject, ty, flow) = self.rng.pick(&ints).clone();
                let slack = if self.rng.chance(1, 3) {
                    self.rng.range(0, 3)
                } else {
                    0
                };
                let wider = Range::new(
                    if flow.has_lo() { flow.lo - slack } else { NEG },
                    if flow.has_hi() { flow.hi + slack } else { POS },
                );
                // The type says nothing here, so every end is written.
                let mut parts = Vec::new();
                let subject = name(&subject);
                if wider.has_lo() && self.rng.chance(2, 3) {
                    parts.push(bin(Binary::GreaterEqual, subject.clone(), int(wider.lo)));
                }
                if wider.has_hi() && (parts.is_empty() || self.rng.chance(2, 3)) {
                    parts.push(bin(Binary::LessEqual, subject.clone(), int(wider.hi)));
                }
                let _ = ty;
                conjunction(parts).unwrap_or(Expr::Boolean(true))
            }
            0..=4 => {
                let ty = if ints.is_empty() {
                    IntType::U32
                } else {
                    self.rng.pick(&ints).1
                };
                let (left, a) = self.gen_int(env, ty, 2);
                let (right, b) = self.gen_int(env, ty, 2);
                let anchored = self.lib().anchor(&left, env).is_some()
                    || self.lib().anchor(&right, env).is_some();
                if !anchored && ty != IntType::U32 {
                    return Expr::Boolean(true);
                }
                if a.flow.hi <= b.flow.lo {
                    bin(Binary::LessEqual, left, right)
                } else if b.flow.hi <= a.flow.lo {
                    bin(Binary::GreaterEqual, left, right)
                } else {
                    bin(
                        Binary::Or,
                        bin(Binary::LessEqual, left.clone(), right.clone()),
                        bin(Binary::Greater, left, right),
                    )
                }
            }
            5 => {
                let (expr, tri) = self.gen_bool(env, 1);
                match tri {
                    Tri::True => expr,
                    Tri::False => Expr::Unary(Unary::Not, Box::new(expr)),
                    Tri::Unknown => bin(
                        Binary::Or,
                        expr.clone(),
                        Expr::Unary(Unary::Not, Box::new(expr)),
                    ),
                }
            }
            6 | 7 => {
                let left = self.propose_fact(env, depth - 1);
                let right = self.propose_fact(env, depth - 1);
                bin(Binary::And, left, right)
            }
            _ => {
                let held = self.propose_fact(env, depth - 1);
                let other = self.gen_bool(env, 1).0;
                if self.rng.chance(1, 2) {
                    bin(Binary::Or, held, other)
                } else {
                    bin(Binary::Or, other, held)
                }
            }
        }
    }

    // Histories.

    fn running(&self, selector: &Selector) -> Vec<usize> {
        let scope = self.scope();
        (0..scope.live.len())
            .filter(|&index| holds(scope, selector, &scope.live[index]))
            .collect()
    }

    /// The names as a statement on the histories `running` sees them: what
    /// holds on every one of them, and what the live loans lend.
    fn running_env(&self, running: &[usize]) -> Env {
        let mut env = self.merged_env(running);
        if self.borrows {
            self.lend_view(running, &mut env);
        }
        env
    }

    /// What holds on every one of the histories `running`.
    fn merged_env(&self, running: &[usize]) -> Env {
        let scope = self.scope();
        let paths: Vec<&Path> = running.iter().map(|&index| &scope.live[index]).collect();
        merge(&paths)
    }

    /// The names around a body that starts on the histories `running`: what
    /// holds on every one of them. A holder of a loan that is not available
    /// on every one of them is not among those names, yet where it is, it
    /// lends what it lends through the body and may be used after it; so
    /// that stays lent in the body ([L3]), as a statement here sees it.
    fn body_env(&self, running: &[usize]) -> Env {
        let mut env = self.merged_env(running);
        if !self.borrows {
            return env;
        }
        let scope = self.scope();
        let mut lost: Vec<Loan> = Vec::new();
        for &index in running {
            for (holder, slot) in &scope.live[index].env {
                if slot.gone
                    || slot.loans.is_empty()
                    || env.get(holder).is_some_and(|merged| !merged.gone)
                {
                    continue;
                }
                lost.extend(slot.loans.iter().cloned());
            }
        }
        for loan in lost {
            if let Some(slot) = env.get_mut(&loan.root) {
                slot.lent = slot.lent.max(Some(loan.mode));
                if loan.mode == BorrowMode::Exclusive {
                    slot.gone = true;
                }
            }
        }
        env
    }

    /// The histories `running` are replaced by `children`.
    fn replace(&mut self, running: &[usize], children: Vec<Path>) {
        let scope = self.scope_mut();
        let mut kept = Vec::new();
        for (index, path) in std::mem::take(&mut scope.live).into_iter().enumerate() {
            if !running.contains(&index) {
                kept.push(path);
            }
        }
        kept.extend(children);
        scope.live = kept;
    }

    fn selector_of_some(&mut self) -> Selector {
        let count = self.scope().live.len();
        let which = self.rng.index(count);
        let atoms = self.scope().live[which].atoms.clone();
        if atoms.is_empty() {
            return Selector::Top;
        }
        let take = if atoms.len() > 1 && self.rng.chance(1, 3) {
            2
        } else {
            1
        };
        let first = self.rng.index(atoms.len());
        let mut out: Option<Selector> = None;
        for offset in 0..take {
            let (site, alternative) = atoms[(first + offset) % atoms.len()];
            let info = &self.scope().sites[site];
            let site_name = info.name.clone();
            let alternatives = info.alternatives.clone();
            // With two alternatives, `¬d.b` is `d.a` on every history that
            // reached `d`, and true on those that did not.
            let atom = if alternatives.len() == 2 && self.rng.chance(1, 6) {
                Selector::Not(Box::new(Selector::Atom(
                    site_name,
                    alternatives[1 - alternative].clone(),
                )))
            } else {
                Selector::Atom(site_name, alternatives[alternative].clone())
            };
            out = Some(match out {
                Some(seen) => Selector::And(Box::new(seen), Box::new(atom)),
                None => atom,
            });
        }
        out.unwrap_or(Selector::Top)
    }

    fn pick_selector(&mut self) -> (Selector, Vec<usize>) {
        let count = self.scope().live.len();
        if count == 0 {
            return (Selector::Top, Vec::new());
        }
        let mut selector = if self.scope().sites.is_empty() || self.rng.chance(1, 3) {
            Selector::Top
        } else {
            let first = self.selector_of_some();
            if self.rng.chance(1, 5) {
                let second = self.selector_of_some();
                match (&first, &second) {
                    (Selector::Top, _) | (_, Selector::Top) => Selector::Top,
                    _ => Selector::Or(Box::new(first), Box::new(second)),
                }
            } else {
                first
            }
        };
        if !self.scope().outer_atoms.is_empty() && self.rng.chance(1, 8) {
            let which = self.rng.index(self.scope().outer_atoms.len());
            let (site, alternative) = self.scope().outer_atoms[which].clone();
            selector = and_selector(&selector, Selector::Atom(site, alternative));
        }
        let running = self.running(&selector);
        (selector, running)
    }

    // Statements.

    fn fill(&mut self, budget: usize) {
        let mut last: Option<Selector> = None;
        for _ in 0..budget {
            if self.scope().live.is_empty() {
                break;
            }
            let (selector, running) = match &last {
                Some(selector) if self.rng.chance(1, 2) => {
                    (selector.clone(), self.running(selector))
                }
                _ => self.pick_selector(),
            };
            if running.is_empty() {
                last = None;
                continue;
            }
            last = Some(selector.clone());
            self.step(&selector, &running);
        }
        // [K7]: no history is left running. The work of a boundary is the
        // one body that may fall off its end ([E-Boundary]).
        if let Some(ends) = self.scope().work.as_ref().map(|work| work.ends) {
            self.close_work(ends);
            return;
        }
        let mut rounds = 0;
        while !self.scope().live.is_empty() {
            rounds += 1;
            let few = self.scope().live.len() == 1;
            let (selector, running) = if few || rounds > 12 || self.rng.chance(1, 3) {
                (Selector::Top, self.running(&Selector::Top))
            } else {
                self.pick_selector()
            };
            if !running.is_empty() {
                self.terminate(&selector, &running);
            }
        }
    }

    fn step(&mut self, selector: &Selector, running: &[usize]) {
        // A borrow that is not mentioned again ends here ([L2]).
        if self.borrows && self.rng.chance(1, 3) {
            self.retire(running);
        }
        if self.moves {
            self.move_elements(selector, running);
        }
        let live = self.scope().live.len();
        let room = live < MAX_HISTORIES || running.len() <= 2;
        let mut choices = vec![(5u64, Step::Bind), (3, Step::Assign), (2, Step::Oblige)];
        if room {
            choices.push((4, Step::Test));
            let callable = if self.data {
                !self.callees().is_empty()
            } else {
                !self.callables.is_empty()
            };
            if callable {
                choices.push((4, Step::Decide));
            }
            // The works of boundaries do not count among the bodies of
            // loops that stand in each other.
            let loops = self
                .scopes
                .iter()
                .filter(|scope| scope.looping.is_some())
                .count();
            if loops + 1 < MAX_BODIES && self.scopes.len() < MAX_DEPTH && self.loops < MAX_LOOPS {
                choices.push((2, Step::Loop));
            }
        }
        if running.len() < live {
            choices.push((2, Step::Terminate));
        }
        if self.data {
            choices.push((9, Step::Data));
            if room && self.boundary_fits() {
                let weight = if self.recoverable(running) { 5 } else { 2 };
                choices.push((weight, Step::Boundary));
            }
            if !self.boundaries.is_empty() {
                choices.push((2, Step::Supervise));
            }
        }
        if self.borrows {
            choices.push((8, Step::Borrow));
        }
        // An `await` and a `run` split the histories as a decision does.
        if self.tasks && room && !self.asyncs.is_empty() {
            if self.asynchronous {
                choices.push((6, Step::Await));
                choices.push((6, Step::Set));
            } else {
                choices.push((3, Step::Run));
            }
        }
        if self.breadth && room {
            choices.push((3, Step::Breadth));
        }
        // A callable parameter is used outside contingencies ([W14]).
        if room && !self.applicable.is_empty() && matches!(self.unit, Unit::Control) {
            choices.push((4, Step::Apply));
        }
        if room && self.closures && !self.invocable().is_empty() {
            choices.push((6, Step::Invoke));
        }
        let total: u64 = choices.iter().map(|(weight, _)| weight).sum();
        let mut drawn = self.rng.below(total);
        let mut chosen = Step::Bind;
        for (weight, step) in choices {
            if drawn < weight {
                chosen = step;
                break;
            }
            drawn -= weight;
        }
        let done = match chosen {
            Step::Bind => false,
            Step::Assign => self.assign(selector, running),
            Step::Oblige => {
                let env = self.running_env(running);
                let formula = self.fact(&env);
                self.push(selector, Command::Oblige(formula));
                true
            }
            Step::Test => {
                let env = self.running_env(running);
                let condition = self.gen_bool(&env, 2).0;
                self.branch(selector, running, condition);
                true
            }
            Step::Decide => self.decide(selector, running),
            Step::Loop => {
                self.make_loop(selector, running);
                true
            }
            Step::Terminate => {
                self.terminate(selector, running);
                true
            }
            Step::Data => self.data_step(selector, running, room),
            Step::Boundary => self.make_boundary(selector),
            Step::Supervise => self.supervise(selector, running),
            Step::Borrow => self.borrow_step(selector, running, room),
            Step::Await => self.await_op(selector, running),
            Step::Run => self.run_op(selector, running),
            Step::Set => self.set_step(selector, running),
            Step::Breadth => self.breadth_step(selector, running),
            Step::Apply => self.apply_step(selector, running),
            Step::Invoke => self.invoke(selector, running),
        };
        if !done {
            self.bind(selector, running);
        }
    }

    fn bind(&mut self, selector: &Selector, running: &[usize]) {
        let env = self.running_env(running);
        let ty = self.value_type();
        if !ty.is_scalar() {
            self.bind_data(selector, running, ty);
            return;
        }
        let bound = self.fresh("v");
        let mutable = self.rng.chance(1, 3);
        let (value, know) = self.gen_expr(&env, &ty, 3);
        let mut definition = None;
        let (know, typed) = match (&ty, know) {
            (Type::Int(int_ty), Know::Int(val)) => {
                // A bound name is a value term: it has the range of its type.
                let mut held = Val::value(*int_ty, val.flow);
                if !mutable {
                    held.constant = val.constant;
                }
                let anchored = *int_ty == IntType::U32 || self.lib().anchor(&value, &env).is_some();
                (Know::Int(held), !anchored || self.rng.chance(1, 2))
            }
            (_, know) => {
                if !mutable && Self::unchanging(&value, &env) {
                    definition = Some(value.clone());
                }
                (know, self.rng.chance(1, 2))
            }
        };
        self.push(
            selector,
            Command::Bind {
                mutable,
                name: bound.clone(),
                ty: typed.then(|| ty.clone()),
                value: value.clone(),
            },
        );
        let slot = Slot {
            ty: ty.clone(),
            mutable,
            know,
            definition,
            gone: false,
            turned: false,
            home: self.scopes.len() - 1,
            loans: Vec::new(),
            lent: None,
        };
        for &index in running {
            self.scope_mut().live[index]
                .env
                .insert(bound.clone(), slot.clone());
        }
        // [N4]: the bind is a fact, and the one thing here that an interval
        // does not say.
        if matches!(ty, Type::Int(_)) && self.rng.chance(1, 6) {
            self.push(
                selector,
                Command::Oblige(bin(Binary::Equal, name(&bound), value)),
            );
        }
    }

    /// Whether every name in `expr` is one that is never assigned. What is
    /// behind a borrow name changes with what it is borrowed from.
    fn unchanging(expr: &Expr, env: &Env) -> bool {
        match expr {
            Expr::Name(name) => env
                .get(name)
                .is_some_and(|slot| !slot.mutable && !matches!(slot.ty, Type::Ref(_, _))),
            Expr::Unary(_, inner) | Expr::Field(inner, _) | Expr::Len(inner) => {
                Self::unchanging(inner, env)
            }
            Expr::Index(base, index) => Self::unchanging(base, env) && Self::unchanging(index, env),
            Expr::Binary(_, left, right) => {
                Self::unchanging(left, env) && Self::unchanging(right, env)
            }
            Expr::Cond(_, condition, chosen, other) => {
                Self::unchanging(condition, env)
                    && Self::unchanging(chosen, env)
                    && Self::unchanging(other, env)
            }
            Expr::Call(_, arguments) => arguments
                .iter()
                .all(|argument| Self::unchanging(argument, env)),
            _ => true,
        }
    }

    /// The counters of the loops around.
    fn counters(&self) -> BTreeSet<String> {
        self.scopes
            .iter()
            .filter_map(|scope| scope.looping.as_ref())
            .map(|info| info.counter.clone())
            .collect()
    }

    fn assign(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let env = self.running_env(running);
        let counters = self.counters();
        let candidates: Vec<String> = env
            .iter()
            .filter(|(name, slot)| {
                slot.mutable
                    && slot.lent.is_none()
                    && slot.ty.is_scalar()
                    && !counters.contains(*name)
            })
            .map(|(name, _)| name.clone())
            .collect();
        if candidates.is_empty() {
            return false;
        }
        let target = self.rng.pick(&candidates).clone();
        let ty = env[&target].ty.clone();
        let (value, know) = self.gen_expr(&env, &ty, 3);
        let know = match (&ty, know) {
            (Type::Int(int_ty), Know::Int(val)) => Know::Int(Val::value(*int_ty, val.flow)),
            (_, know) => know,
        };
        self.push(
            selector,
            Command::Assign {
                name: target.clone(),
                value,
            },
        );
        for &index in running {
            if let Some(slot) = self.scope_mut().live[index].env.get_mut(&target) {
                slot.know = know.clone();
                slot.definition = None;
            }
        }
        true
    }

    /// A test on `condition`: each running history splits in two, and an
    /// arm that no history can take is `⊥` or left out.
    fn branch(&mut self, selector: &Selector, running: &[usize], condition: Expr) {
        let site = self.fresh("t");
        let site_index = self.scope().sites.len();
        let mut children = Vec::new();
        let mut reached = [false, false];
        for &index in running {
            let path = self.scope().live[index].clone();
            for (which, polarity) in [(0, true), (1, false)] {
                let mut env = path.env.clone();
                if self.lib().refine(&condition, polarity, &mut env) {
                    let mut atoms = path.atoms.clone();
                    atoms.push((site_index, which));
                    children.push(Path { atoms, env });
                    reached[which] = true;
                }
            }
        }
        let alternatives = vec!["true".to_string(), "false".to_string()];
        self.scope_mut().sites.push(SiteInfo {
            name: site.clone(),
            alternatives: alternatives.clone(),
        });
        self.push(
            selector,
            Command::Test {
                site: site.clone(),
                condition,
            },
        );
        self.replace(running, children);
        for (which, alternative) in alternatives.into_iter().enumerate() {
            if !reached[which] && self.rng.chance(3, 5) {
                let arm = and_selector(selector, Selector::Atom(site.clone(), alternative));
                self.push(&arm, Command::Impossible);
            }
        }
    }

    /// What the condition of an alternative says of a payload field, given
    /// the intervals of the arguments, or `None` where it says that the
    /// alternative does not occur.
    fn payload_know(&self, field: &FieldSig, argument: &dyn Fn(usize) -> Range) -> Option<Know> {
        let Type::Int(int_ty) = &field.ty else {
            return Some(self.types.top(&field.ty));
        };
        let mut range = value_range(*int_ty);
        match field.lo {
            End::Open => {}
            End::Literal(literal) => range.lo = range.lo.max(literal),
            End::Parameter(position, offset) => {
                let from = add(argument(position), Range::point(offset));
                range.lo = range.lo.max(from.lo);
            }
        }
        match field.hi {
            End::Open => {}
            End::Literal(literal) => range.hi = range.hi.min(literal),
            End::Parameter(position, offset) => {
                let to = add(argument(position), Range::point(offset));
                range.hi = range.hi.min(to.hi);
            }
        }
        if range.is_empty() {
            return None;
        }
        Some(Know::Int(Val::value(*int_ty, range)))
    }

    /// The histories on which a completed operation continues: one for each
    /// running history and each alternative that its condition allows there.
    fn complete(
        &mut self,
        selector: &Selector,
        running: &[usize],
        site: &str,
        callee: &Sig,
        arguments: &[Expr],
        arms: &[Arm],
    ) {
        let site_index = self.scope().sites.len();
        let mut children = Vec::new();
        let mut reached = vec![false; callee.alts.len()];
        for &index in running {
            let path = self.scope().live[index].clone();
            'alternative: for (which, alternative) in callee.alts.iter().enumerate() {
                let mut env = path.env.clone();
                // [N4]: `d.a ⇒ φₐ`, over the arguments and the payload names.
                for (position, bound) in alternative.params.iter().enumerate() {
                    let Some(bound) = bound else { continue };
                    let Some(val) = self.lib().int(&arguments[position], &env, None) else {
                        continue;
                    };
                    let narrowed = val.flow.meet(*bound);
                    if narrowed.is_empty() {
                        continue 'alternative;
                    }
                    self.lib().narrow(&arguments[position], narrowed, &mut env);
                }
                for (field, bound) in alternative.fields.iter().zip(&arms[which].names) {
                    let know = {
                        let lib = self.lib();
                        let argument = |position: usize| {
                            lib.int(&arguments[position], &env, None)
                                .map_or(Range::ALL, |val| val.flow)
                        };
                        self.payload_know(field, &argument)
                    };
                    let Some(know) = know else {
                        continue 'alternative;
                    };
                    // A borrow of the payload holds what the arguments it
                    // is derived from lend ([L1]).
                    let loans = Self::derived_loans(&env, arguments, &field.origins);
                    env.insert(
                        bound.clone(),
                        Slot {
                            ty: field.ty.clone(),
                            mutable: false,
                            know,
                            definition: None,
                            gone: false,
                            turned: false,
                            home: self.scopes.len() - 1,
                            loans,
                            lent: None,
                        },
                    );
                }
                let mut atoms = path.atoms.clone();
                atoms.push((site_index, which));
                children.push(Path { atoms, env });
                reached[which] = true;
            }
        }
        self.scope_mut().sites.push(SiteInfo {
            name: site.to_string(),
            alternatives: callee.alts.iter().map(|alt| alt.name.clone()).collect(),
        });
        self.replace(running, children);
        for (which, alternative) in callee.alts.iter().enumerate() {
            if !reached[which] && self.rng.chance(3, 5) {
                let arm = and_selector(
                    selector,
                    Selector::Atom(site.to_string(), alternative.name.clone()),
                );
                self.push(&arm, Command::Impossible);
            }
        }
    }

    /// The operands of a decision or of a capture on `callee`, or `None`
    /// where one of them cannot be written here. Where the operation may
    /// fault, what the histories may not hold there is discharged before
    /// the statement ([F2]), so its operands read no name that holds an
    /// obligation.
    fn arguments(&mut self, ctx: &mut Ctx, callee: &Sig) -> Option<Vec<Expr>> {
        self.ending = callee.faults;
        if callee.faults {
            self.hide_obligation_holders(&mut ctx.env);
        }
        let arguments = self.operands(ctx, callee);
        self.ending = false;
        arguments
    }

    fn operands(&mut self, ctx: &mut Ctx, callee: &Sig) -> Option<Vec<Expr>> {
        let mut arguments: Vec<Expr> = Vec::new();
        for (position, (_, ty)) in callee.params.iter().enumerate() {
            // An operand sees the names as the operands before it left
            // them ([O0]).
            let env = ctx.env.clone();
            if let Some(argument) = self.take_offer(ctx, ty, callee.pre[position]) {
                data::mentioned(&argument, &mut ctx.read);
                arguments.push(argument);
                continue;
            }
            let argument = match ty {
                Type::Int(int_ty) => {
                    let mut target = callee.pre[position];
                    match callee.order {
                        Some((small, large)) if position == small => {
                            target = target.meet(Range {
                                lo: NEG,
                                hi: callee.pre[large].hi,
                            });
                        }
                        Some((small, large)) if position == large => {
                            let first = self.lib().int(&arguments[small], &env, None)?;
                            target = target.meet(Range {
                                lo: first.flow.hi,
                                hi: POS,
                            });
                        }
                        _ => {}
                    }
                    self.gen_int_in(&env, *int_ty, target)?.0
                }
                Type::Bool => self.gen_bool(&env, 1).0,
                Type::Callable(callable) => self.callable_operand(ctx, callable)?,
                other => self.operand_for(ctx, other, callee.pre[position])?,
            };
            data::mentioned(&argument, &mut ctx.read);
            arguments.push(argument);
        }
        Some(arguments)
    }

    fn decide(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let callee = if self.data {
            let callees = self.callees();
            if callees.is_empty() {
                return false;
            }
            self.rng.pick(&callees).clone()
        } else {
            self.rng.pick(&self.callables).clone()
        };
        let faults = callee.faults;
        self.call_op(selector, running, &callee, CallMode::Sync, faults)
    }

    /// A decision on `callee`, invoked as `mode` says: a call, `await` or
    /// `run`. With `faults`, the decision may fault ([F1]).
    fn call_op(
        &mut self,
        selector: &Selector,
        running: &[usize],
        callee: &Sig,
        mode: CallMode,
        faults: bool,
    ) -> bool {
        self.ending = faults;
        let mut ctx = self.ctx(running);
        let arguments = self.operands(&mut ctx, callee);
        self.ending = false;
        let Some(arguments) = arguments else {
            return false;
        };
        // A fault of the operation occurs at the decision ([F1]).
        let exposed;
        let running = if faults {
            if !self.expose(selector, running, &ctx, false) {
                return false;
            }
            exposed = self.running(selector);
            &exposed[..]
        } else {
            self.apply(running, &ctx);
            running
        };
        // An `await` or a `run` whose outcome may be held is captured now
        // and then ([E-Capture]; review RG14).
        if matches!(mode, CallMode::Await | CallMode::Run)
            && Self::capturable_callee(callee)
            && self.captures.chance(1, 16)
        {
            self.bind_capture(selector, running, &mut ctx, callee, arguments, mode);
            return true;
        }
        let site = self.fresh("d");
        let arms: Vec<Arm> = callee
            .alts
            .iter()
            .map(|alternative| Arm {
                alternative: alternative.name.clone(),
                names: alternative.fields.iter().map(|_| self.fresh("v")).collect(),
            })
            .collect();
        self.effects.extend(callee.uses.iter().cloned());
        self.bind_hidden(selector, &mut ctx);
        self.push(
            selector,
            Command::Decide {
                site: site.clone(),
                mode,
                operation: callee.name.clone(),
                arguments: arguments.clone(),
                arms: arms.clone(),
            },
        );
        self.complete(selector, running, &site, callee, &arguments, &arms);
        true
    }

    fn make_loop(&mut self, selector: &Selector, running: &[usize]) {
        // A name that holds an obligation on some of the histories and not
        // on the others is one that the body can neither use nor end
        // ([O5]): it is discharged before the loop.
        let level;
        let running = if self.data {
            self.level(selector);
            level = self.running(selector);
            &level[..]
        } else {
            running
        };
        if self.data {
            self.prime(selector, running);
        }
        let prepared = self.tasks && self.asynchronous && self.prepare_lenders(selector, running);
        let env = self.running_env(running);
        self.loops += 1;
        let site = self.fresh("s");
        let loop_name = self.fresh("l");
        let counter = self.fresh("i");
        let counter_ty = *self.rng.pick(&IntType::ALL);
        let bound = self.rng.range(1, 4);
        let up = self.rng.chance(3, 4);
        let counter_invariant = self.rng.chance(1, 2).then(|| Range::new(0, bound));
        // `recover ↑ ℓ` goes round with the counter as it is, so a body
        // with such a boundary moves it by an assignment.
        let turning = self.data && self.rng.chance(3, 4);
        let mut parameters = vec![LoopParameter {
            mutable: turning,
            name: counter.clone(),
            ty: Type::Int(counter_ty),
            initial: int(if up { 0 } else { bound }),
        }];
        let mut params = vec![ParamInfo {
            name: counter.clone(),
            ty: Type::Int(counter_ty),
            invariant: counter_invariant,
        }];
        let mut ctx = self.ctx(running);
        for _ in 0..self.rng.below(3) {
            let ty = match self.held_type(&ctx) {
                Some(held) => held,
                None => self.value_type(),
            };
            let mutable = self.rng.chance(1, 4);
            // An initial value sees the names as the ones before it left
            // them ([O0]).
            let seen = ctx.env.clone();
            let (initial, invariant) = match &ty {
                Type::Int(int_ty) => {
                    let invariant = self.rng.chance(1, 2).then(|| self.subrange(*int_ty));
                    let initial = match invariant {
                        Some(range) => match self.gen_int_in(&seen, *int_ty, range) {
                            Some((expr, _)) => expr,
                            None => continue,
                        },
                        None => self.gen_int(&seen, *int_ty, 2).0,
                    };
                    (initial, invariant)
                }
                Type::Bool => (self.gen_bool(&seen, 1).0, None),
                other => {
                    let before = ctx.clone();
                    match self.value(&mut ctx, other, 2) {
                        Some((initial, _)) => (initial, None),
                        None => {
                            // What the parts of a value that was not
                            // written had consumed is still there.
                            ctx = before;
                            continue;
                        }
                    }
                }
            };
            let parameter = self.fresh("x");
            parameters.push(LoopParameter {
                mutable,
                name: parameter.clone(),
                ty: ty.clone(),
                initial,
            });
            params.push(ParamInfo {
                name: parameter,
                ty,
                invariant,
            });
        }
        let mut invariant_parts = Vec::new();
        for info in &params {
            if let (Type::Int(int_ty), Some(range)) = (&info.ty, info.invariant) {
                invariant_parts.extend(self.bounds(&name(&info.name), range, *int_ty));
            }
        }
        let invariant = conjunction(invariant_parts);

        // The body sees the names around it. Those it may assign are known
        // inside by their type alone ([N5]); the others do not change.
        self.apply(running, &ctx);
        let mut inner = if self.data {
            self.body_env(running)
        } else {
            env.clone()
        };
        let mut assignable = BTreeSet::new();
        let counters = self.counters();
        for (outer, slot) in inner.iter_mut() {
            if slot.mutable && counters.contains(outer) {
                slot.mutable = false;
            }
            if slot.mutable {
                if self.rng.chance(1, 2) {
                    slot.know = self.types.top(&slot.ty);
                    slot.definition = None;
                    assignable.insert(outer.clone());
                } else {
                    slot.mutable = false;
                }
            }
        }
        if self.borrows {
            // A borrow name of the bodies around that the body does not
            // write through is lent shared in it. One that it does write
            // through, and what its loans are on, are known by their types
            // alone inside the body and after the loop ([N5], [K8]).
            let mut behind = Vec::new();
            for (outer, slot) in inner.iter_mut() {
                if slot.gone || !matches!(slot.ty, Type::Ref(BorrowMode::Exclusive, _)) {
                    continue;
                }
                if self.rng.chance(1, 2) {
                    slot.know = self.types.top(&slot.ty);
                    assignable.insert(outer.clone());
                    behind.extend(
                        slot.loans
                            .iter()
                            .filter(|loan| loan.mode == BorrowMode::Exclusive)
                            .map(|loan| loan.root.clone()),
                    );
                } else {
                    slot.lent = Some(BorrowMode::Shared);
                }
            }
            for root in behind {
                if let Some(slot) = inner.get_mut(&root) {
                    slot.know = self.types.top(&slot.ty);
                    slot.definition = None;
                }
                assignable.insert(root);
            }
        }
        let home = self.scopes.len();
        for (info, parameter) in params.iter().zip(&parameters) {
            // A parameter of data is one name for every iteration: what the
            // first one knows of it holds of the first only ([N5]).
            let know = match &info.ty {
                Type::Int(int_ty) => {
                    Know::Int(Val::value(*int_ty, info.invariant.unwrap_or(Range::ALL)))
                }
                other => self.types.top(other),
            };
            inner.insert(
                info.name.clone(),
                Slot {
                    ty: info.ty.clone(),
                    mutable: parameter.mutable,
                    know,
                    definition: None,
                    gone: false,
                    turned: false,
                    home,
                    loans: Vec::new(),
                    lent: None,
                },
            );
        }
        let mut planned: Vec<(String, Vec<Type>)> = Vec::new();
        for _ in 0..=self.rng.below(2) {
            let alternative = (*self.rng.pick(&ALTERNATIVES)).to_string();
            if planned.iter().any(|(seen, _)| seen == &alternative) {
                continue;
            }
            let types = (0..self.rng.below(3))
                .map(|_| match self.parameter_type(&params) {
                    Some(held) => held,
                    None => self.value_type(),
                })
                .collect();
            planned.push((alternative, types));
        }
        // One alternative has no obligation in its payload, so that an
        // iteration can leave whatever it holds.
        if planned
            .iter()
            .all(|(_, types)| types.iter().any(|ty| self.types.kind(ty) == Kind::Must))
        {
            let types = &self.types;
            planned[0].1.retain(|ty| types.kind(ty) != Kind::Must);
        }
        let mut outer_atoms = self.scope().outer_atoms.clone();
        if let Some(&first) = running.first() {
            let scope = self.scope();
            for &(site_index, which) in &scope.live[first].atoms {
                if running
                    .iter()
                    .all(|&index| scope.live[index].atoms.contains(&(site_index, which)))
                {
                    let info = &scope.sites[site_index];
                    outer_atoms.push((info.name.clone(), info.alternatives[which].clone()));
                }
            }
        }
        let leaves = vec![Vec::new(); planned.len()];
        self.scopes.push(Scope {
            sites: Vec::new(),
            live: vec![Path {
                atoms: Vec::new(),
                env: inner,
            }],
            statements: Vec::new(),
            looping: Some(LoopInfo {
                name: loop_name.clone(),
                params,
                counter: counter.clone(),
                bound,
                up,
                planned,
                leaves,
                assignable,
                carried: Vec::new(),
            }),
            work: None,
            outer_atoms,
        });

        // The test that lets the counter move. Without an invariant only an
        // ordering bounds it; with one, an equation does too.
        let subject = name(&counter);
        let bounded = counter_invariant.is_some();
        let unsigned = !counter_ty.is_signed();
        let condition = if up {
            match self.rng.below(5) {
                0 => bin(Binary::GreaterEqual, subject, int(bound)),
                1 => bin(Binary::Greater, int(bound), subject),
                2 if bounded => bin(Binary::Equal, subject, int(bound)),
                3 if bounded => bin(Binary::NotEqual, subject, int(bound)),
                _ => bin(Binary::Less, subject, int(bound)),
            }
        } else {
            match self.rng.below(5) {
                0 => bin(Binary::GreaterEqual, subject, int(1)),
                1 => bin(Binary::Less, int(0), subject),
                2 if bounded || unsigned => bin(Binary::Equal, subject, int(0)),
                3 if bounded || unsigned => bin(Binary::NotEqual, subject, int(0)),
                _ => bin(Binary::Greater, subject, int(0)),
            }
        };
        self.branch(&Selector::Top, &[0], condition);
        // One draw either way, so that the programs without a prepared
        // lender go on as before.
        if self.tasks
            && self.asynchronous
            && self
                .rng
                .chance(if prepared { 3 } else { 1 }, if prepared { 4 } else { 2 })
        {
            self.spawn_in_loop(prepared);
        }
        let budget = 2 + self.rng.index(6);
        self.fill(budget);

        let body = self.scopes.pop().expect("the scope of the loop body");
        let info = body.looping.expect("the loop of the body");
        let mut arms = Vec::new();
        let mut used = Vec::new();
        for (which, (alternative, types)) in info.planned.iter().enumerate() {
            if info.leaves[which].is_empty() {
                continue;
            }
            let names: Vec<String> = types.iter().map(|_| self.fresh("v")).collect();
            arms.push(Arm {
                alternative: alternative.clone(),
                names: names.clone(),
            });
            used.push((which, names));
        }
        let site_index = self.scope().sites.len();
        let mut children = Vec::new();
        for &index in running {
            let path = self.scope().live[index].clone();
            for (position, (which, names)) in used.iter().enumerate() {
                let records = &info.leaves[*which];
                let mut env = path.env.clone();
                for (field, bound) in names.iter().enumerate() {
                    let ty = &info.planned[*which].1[field];
                    let mut know = records[0].payload[field].clone();
                    for record in &records[1..] {
                        know = know.hull(&record.payload[field]);
                    }
                    // A payload name is a value term of its type.
                    let know = match (ty, know) {
                        (Type::Int(int_ty), Know::Int(val)) => {
                            Know::Int(Val::value(*int_ty, val.flow))
                        }
                        // The capture is not visible through the loop.
                        (_, Know::Outcome(_)) => Know::Opaque,
                        (_, know) => know,
                    };
                    env.insert(
                        bound.clone(),
                        Slot {
                            ty: ty.clone(),
                            mutable: false,
                            know,
                            definition: None,
                            gone: false,
                            turned: false,
                            home: self.scopes.len() - 1,
                            loans: Vec::new(),
                            lent: None,
                        },
                    );
                }
                // [TK3]: a set of the bodies around holds what its members
                // borrow after the loop too.
                for (set, loan) in &info.carried {
                    if let Some(slot) = env.get_mut(set)
                        && !slot.loans.contains(loan)
                    {
                        slot.loans.push(loan.clone());
                    }
                }
                // [K8]: an outer name that the loop changed is, after the
                // loop, what it was where the iteration left.
                for outer in &info.assignable {
                    let Some(slot) = env.get_mut(outer) else {
                        continue;
                    };
                    // A set that the loop changed has a count that its type
                    // alone bounds ([I9]).
                    if let Type::TasksNamed(_) = slot.ty {
                        slot.know = Know::Count(Range::new(0, POS));
                        continue;
                    }
                    let mut know: Option<Know> = None;
                    for record in records {
                        if let Some(seen) = record.assigned.get(outer) {
                            know = Some(match know {
                                Some(joined) => joined.hull(seen),
                                None => seen.clone(),
                            });
                        }
                    }
                    slot.know = match (&slot.ty, know) {
                        (Type::Int(int_ty), Some(Know::Int(val))) => {
                            Know::Int(Val::value(*int_ty, val.flow))
                        }
                        (_, Some(know)) => know,
                        (ty, None) => self.types.top(ty),
                    };
                    slot.definition = None;
                }
                let mut atoms = path.atoms.clone();
                atoms.push((site_index, position));
                children.push(Path { atoms, env });
            }
        }
        self.scope_mut().sites.push(SiteInfo {
            name: site.clone(),
            alternatives: arms.iter().map(|arm| arm.alternative.clone()).collect(),
        });
        self.push(
            selector,
            Command::Loop {
                site,
                name: loop_name,
                parameters,
                invariant,
                body: body.statements,
                arms,
            },
        );
        self.replace(running, children);
    }

    fn terminate(&mut self, selector: &Selector, running: &[usize]) {
        if self.data
            && self.route().is_some()
            && self.rng.chance(1, 6)
            && self.fault(selector, running)
        {
            return;
        }
        // The loops that a terminator here may end or go round: all of
        // those around, or those inside a work that no terminator leaves.
        let reach = if self.data { self.reach() } else { 0 };
        let loops: Vec<usize> = (reach..self.scopes.len())
            .filter(|&index| self.scopes[index].looping.is_some())
            .collect();
        let Some((&innermost, outer)) = loops.split_last() else {
            if reach == 0 {
                self.finish(selector, running);
            } else {
                self.fault(selector, running);
            }
            return;
        };
        let done = match self.rng.below(10) {
            0..=4 => self.again(selector, running, innermost),
            5 if !outer.is_empty() => {
                let target = *self.rng.pick(outer);
                self.again(selector, running, target)
            }
            6 if reach == 0 => {
                self.finish(selector, running);
                true
            }
            _ => false,
        };
        if !done {
            self.leave(selector, running, innermost);
        }
    }

    /// Writes a terminator. What its expressions consumed is gone, what the
    /// scopes that it ends still hold is discharged before it ([O5]), and
    /// its histories end.
    fn end(
        &mut self,
        selector: &Selector,
        running: &[usize],
        ctx: &Ctx,
        floor: usize,
        command: Command,
    ) {
        self.apply(running, ctx);
        if self.data {
            self.settle(selector, floor);
            self.push(selector, command);
            let ended = self.running(selector);
            self.replace(&ended, Vec::new());
        } else {
            self.push(selector, command);
            self.replace(running, Vec::new());
        }
    }

    /// The payload of one of the alternatives `payloads`, beginning with
    /// one that is drawn: an alternative whose payload cannot be written
    /// here gives way to the next one, and one of them holds no obligation
    /// and no borrow. `derived` names, for a field of an alternative, the
    /// parameter that the borrow in it is derived from ([L4]).
    fn payload(
        &mut self,
        running: &[usize],
        payloads: &[Vec<Type>],
        derived: &[Vec<Option<usize>>],
    ) -> (usize, Ctx, Vec<(Expr, Know)>) {
        let first = self.rng.index(payloads.len());
        self.ending = self.data;
        for turn in 0..payloads.len() {
            let which = (first + turn) % payloads.len();
            let mut ctx = self.ctx(running);
            let mut values = Vec::new();
            for (position, ty) in payloads[which].iter().enumerate() {
                let origin = derived
                    .get(which)
                    .and_then(|fields| fields.get(position).copied().flatten());
                let value = match (origin, ty) {
                    (Some(origin), Type::Ref(mode, inner)) => {
                        let lender = self.parameters[origin].clone();
                        self.derived_borrow(&mut ctx, &lender, *mode, inner)
                    }
                    _ => self.value(&mut ctx, ty, 2),
                };
                match value {
                    Some(value) => values.push(value),
                    None => break,
                }
            }
            if values.len() == payloads[which].len() {
                self.ending = false;
                return (which, ctx, values);
            }
        }
        unreachable!("an alternative that holds no obligation");
    }

    fn exit(&mut self, selector: &Selector, running: &[usize]) {
        let env = self.running_env(running);
        let payloads: Vec<Vec<Type>> = self
            .contract
            .iter()
            .map(|(_, fields)| fields.iter().map(|(_, ty)| ty.clone()).collect())
            .collect();
        let derived = self.derived.clone();
        let (which, ctx, values) = self.payload(running, &payloads, &derived);
        let mut payload = Vec::new();
        for (position, (mut expr, know)) in values.into_iter().enumerate() {
            self.populate_empty_map(selector, &env, &payloads[which][position], &mut expr);
            if let Know::Int(val) = know {
                let seen = &mut self.exits[which].fields[position];
                *seen = Some(seen.map_or(val.flow, |range| range.hull(val.flow)));
            }
            payload.push(expr);
        }
        // [P4]: a condition speaks of the parameters as they were at entry,
        // and a parameter never changes.
        for (position, parameter) in self.parameters.clone().iter().enumerate() {
            if let Some(Slot {
                know: Know::Int(val),
                ..
            }) = env.get(parameter)
            {
                let seen = &mut self.exits[which].params[position];
                *seen = Some(seen.map_or(val.flow, |range| range.hull(val.flow)));
            }
        }
        self.exits[which].used = true;
        let alternative = self.contract[which].0.clone();
        let command = Command::Exit {
            alternative,
            payload,
        };
        self.end(selector, running, &ctx, 0, command);
    }

    /// `□` for the loop whose body is the scope `target`, the innermost
    /// one around.
    fn leave(&mut self, selector: &Selector, running: &[usize], target: usize) {
        let env = self.running_env(running);
        let info = self.scopes[target]
            .looping
            .clone()
            .expect("a loop to leave");
        let payloads: Vec<Vec<Type>> = info
            .planned
            .iter()
            .map(|(_, types)| types.clone())
            .collect();
        let (which, ctx, values) = self.payload(running, &payloads, &[]);
        let (alternative, types) = info.planned[which].clone();
        // An operand is bound to a name before the statement where the
        // payload cannot say its type: the type of a payload of data is that
        // of its operand too, and a literal of a collection does not say it;
        // [W9]: a payload field of a loop has the type of its operand, and
        // literals alone are `u32` ([C1]). A name says the type, and a
        // borrow name alone would make the field a borrow.
        let (exprs, knows): (Vec<Expr>, Vec<Know>) = values.into_iter().unzip();
        let mut bound: Vec<bool> = types
            .iter()
            .zip(&exprs)
            .map(|(ty, expr)| {
                let literal = !ty.is_scalar() && !matches!(expr, Expr::Name(_) | Expr::Move(_));
                let borrowed = matches!(
                    expr,
                    Expr::Name(held) if env.get(held).is_some_and(|slot| matches!(slot.ty, Type::Ref(_, _)))
                );
                literal
                    || borrowed
                    || matches!(ty, Type::Int(int_ty) if *int_ty != IntType::U32)
                        && self.lib().anchor(expr, &env).is_none()
            })
            .collect();
        // A bound operand is evaluated before the operands that stay in the
        // payload: where it moves a name that one before it mentions, that
        // one is bound before it, in their order ([O0]).
        for late in (0..exprs.len()).rev() {
            if !bound[late] {
                continue;
            }
            let mut mentions = BTreeSet::new();
            data::mentioned(&exprs[late], &mut mentions);
            mentions.retain(|held| ctx.moved.contains(held));
            if mentions.is_empty() {
                continue;
            }
            for early in 0..late {
                let mut theirs = BTreeSet::new();
                data::mentioned(&exprs[early], &mut theirs);
                if !bound[early] && !theirs.is_disjoint(&mentions) {
                    bound[early] = true;
                }
            }
        }
        let mut payload = Vec::new();
        for ((ty, expr), bind) in types.iter().zip(exprs).zip(bound) {
            if !bind {
                payload.push(expr);
                continue;
            }
            let held = self.fresh("v");
            self.push(
                selector,
                Command::Bind {
                    mutable: false,
                    name: held.clone(),
                    ty: Some(ty.clone()),
                    value: expr,
                },
            );
            payload.push(name(&held));
        }
        let assigned = info
            .assignable
            .iter()
            .filter_map(|outer| Some((outer.clone(), env.get(outer)?.know.clone())))
            .collect();
        if let Some(looping) = &mut self.scopes[target].looping {
            looping.leaves[which].push(LeaveRecord {
                payload: knows,
                assigned,
            });
        }
        let command = Command::Leave {
            alternative,
            payload,
        };
        self.end(selector, running, &ctx, target, command);
    }

    /// `↑ ℓ` for the loop whose body is the scope `target`. It needs room
    /// for the counter to move, which a test gave or did not.
    fn again(&mut self, selector: &Selector, running: &[usize], target: usize) -> bool {
        self.ending = self.data;
        let written = self.go_again(selector, running, target);
        self.ending = false;
        written
    }

    fn go_again(&mut self, selector: &Selector, running: &[usize], target: usize) -> bool {
        let mut ctx = self.ctx(running);
        let env = ctx.env.clone();
        let info = self.scopes[target].looping.clone().expect("a loop");
        let Some(Slot {
            know: Know::Int(counter),
            ty: Type::Int(counter_ty),
            turned,
            ..
        }) = env.get(&info.counter)
        else {
            return false;
        };
        let room = if info.up {
            info.bound - counter.flow.hi
        } else {
            counter.flow.lo
        };
        // A counter that an assignment has moved may go round as it is.
        let still = *turned && room >= 0 && (room < 1 || self.rng.chance(1, 2));
        if !still && room < 1 || !counter.flow.bounded() {
            return false;
        }
        let pace = if still {
            0
        } else {
            1 + self.rng.range(0, (room - 1).min(1))
        };
        let operator = if info.up {
            Binary::Add
        } else {
            Binary::Subtract
        };
        let moved = if still {
            name(&info.counter)
        } else {
            bin(operator, name(&info.counter), int(pace))
        };
        if self.lib().int(&moved, &env, Some(*counter_ty)).is_none() {
            return false;
        }
        let mut arguments = vec![moved];
        for parameter in &info.params[1..] {
            let seen = ctx.env.clone();
            arguments.push(match (&parameter.ty, parameter.invariant) {
                (Type::Int(int_ty), Some(range)) => match self.gen_int_in(&seen, *int_ty, range) {
                    Some((expr, _)) => expr,
                    None => return false,
                },
                (ty, _) => match self.value(&mut ctx, ty, 2) {
                    Some((expr, _)) => expr,
                    None => return false,
                },
            });
        }
        let command = Command::Again {
            name: info.name,
            arguments,
        };
        self.ending = false;
        self.end(selector, running, &ctx, target, command);
        true
    }

    // Declarations.

    fn precondition(
        &mut self,
        params: &[(String, Type)],
        pre: &[Range],
        order: Option<(usize, usize)>,
    ) -> Option<Expr> {
        let mut parts = Vec::new();
        for ((parameter, ty), range) in params.iter().zip(pre) {
            if let Type::Int(int_ty) = ty {
                parts.extend(self.bounds(&name(parameter), *range, *int_ty));
            } else if matches!(ty.deref_type(), Type::Vector(_)) && range.lo > 0 {
                // [A3]: a precondition on the length of a vector.
                let length = Expr::Len(Box::new(name(parameter)));
                parts.push(bin(Binary::GreaterEqual, length, int(range.lo)));
            }
        }
        if let Some((small, large)) = order {
            parts.push(bin(
                Binary::LessEqual,
                name(&params[small].0),
                name(&params[large].0),
            ));
        }
        conjunction(parts)
    }

    fn parameters_and_precondition(
        &mut self,
        prefix: &str,
        count: usize,
        bounded: u64,
        wide: bool,
    ) -> (Vec<(String, Type)>, Vec<Range>) {
        let mut params = Vec::new();
        let mut pre = Vec::new();
        for index in 0..count {
            let ty = if wide {
                self.payload_type()
            } else if self.float_calls && self.fractions.chance(1, 3) {
                Type::Float(self.float_type())
            } else {
                self.random_type()
            };
            pre.push(match &ty {
                Type::Int(int_ty) if self.rng.chance(bounded, 4) => {
                    self.subrange(*int_ty).meet(value_range(*int_ty))
                }
                Type::Int(int_ty) => value_range(*int_ty),
                // For a vector, the interval of its length.
                Type::Vector(_) if self.rng.chance(1, 3) => Range::new(self.rng.range(1, 3), POS),
                Type::Vector(_) => Range::new(0, POS),
                _ => Range::ALL,
            });
            params.push((format!("{prefix}{index}"), ty));
        }
        (params, pre)
    }

    fn function(&mut self, index: usize) -> Function {
        let count = 1 + self.rng.index(3);
        // A function that kept its old signature must also keep the old float
        // expression stream. Its parameter draws were only proposals.
        let before = self.float_calls.then(|| self.fractions.clone());
        let (params, pre) = self.parameters_and_precondition("a", count, 2, false);
        if let Some(before) = before
            && !params.iter().any(|(_, ty)| matches!(ty, Type::Float(_)))
        {
            self.fractions = before;
        }
        let mut env = Env::new();
        for ((parameter, ty), range) in params.iter().zip(&pre) {
            let know = match ty {
                Type::Int(int_ty) => Know::Int(Val::value(*int_ty, *range)),
                other => Know::top(other),
            };
            env.insert(
                parameter.clone(),
                Slot {
                    ty: ty.clone(),
                    mutable: false,
                    know,
                    definition: None,
                    gone: false,
                    turned: false,
                    home: 0,
                    loans: Vec::new(),
                    lent: None,
                },
            );
        }
        // The result has the type of a parameter more often than not, so
        // that the body can be made of them.
        let result = if self.rng.chance(2, 3) {
            self.rng.pick(&params).1.clone()
        } else {
            self.random_type()
        };
        // A float result is drawn from the formals. Returning one directly
        // lets the observable result depend on the caller's actual float.
        let body = if matches!(result, Type::Float(_)) && self.fractions.chance(1, 2) {
            name(self.fractions.pick(&Self::names_of(&env, &result)))
        } else {
            self.gen_expr(&env, &result, 3).0
        };
        let precondition = self.precondition(&params, &pre, None);
        let function = Function {
            name: format!("f{index}"),
            parameters: params.iter().map(|(n, ty)| parameter(n, ty)).collect(),
            precondition,
            result: result.clone(),
            body: body.clone(),
            line: 1,
        };
        self.functions.push(FnSig {
            name: function.name.clone(),
            params,
            pre,
            result,
            body,
            free: function.precondition.is_none(),
        });
        function
    }

    fn alternative_names(&mut self, count: usize) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        while names.len() < count {
            let candidate = (*self.rng.pick(&ALTERNATIVES)).to_string();
            if !names.contains(&candidate) {
                names.push(candidate);
            }
        }
        names
    }

    /// The condition `⇐ φ` that `alternative` states, as text.
    fn condition(&mut self, params: &[(String, Type)], alternative: &AltSig) -> Option<Expr> {
        let mut parts = Vec::new();
        for ((parameter, ty), bound) in params.iter().zip(&alternative.params) {
            if let (Type::Int(int_ty), Some(range)) = (ty, bound) {
                parts.extend(self.bounds(&name(parameter), *range, *int_ty));
            }
        }
        for field in &alternative.fields {
            let subject = name(&field.name);
            let end = |end: End| match end {
                End::Open => None,
                End::Literal(literal) => Some(int(literal)),
                End::Parameter(position, 0) => Some(name(&params[position].0)),
                End::Parameter(position, offset) if offset > 0 => {
                    Some(bin(Binary::Add, name(&params[position].0), int(offset)))
                }
                End::Parameter(position, offset) => Some(bin(
                    Binary::Subtract,
                    name(&params[position].0),
                    int(-offset),
                )),
            };
            if let Some(lo) = end(field.lo) {
                parts.push(if self.rng.chance(1, 3) {
                    bin(Binary::LessEqual, lo, subject.clone())
                } else {
                    bin(Binary::GreaterEqual, subject.clone(), lo)
                });
            }
            if let Some(hi) = end(field.hi) {
                parts.push(if self.rng.chance(1, 3) {
                    bin(Binary::GreaterEqual, hi, subject.clone())
                } else {
                    bin(Binary::LessEqual, subject.clone(), hi)
                });
            }
        }
        conjunction(parts)
    }

    fn signature(&mut self, sig: &Sig) -> (Vec<Parameter>, Option<Expr>, Vec<Alternative>) {
        let parameters = sig.params.iter().map(|(n, ty)| parameter(n, ty)).collect();
        let precondition = self.precondition(&sig.params, &sig.pre, sig.order);
        let contract = sig
            .alts
            .iter()
            .map(|alternative| Alternative {
                name: alternative.name.clone(),
                fields: alternative
                    .fields
                    .iter()
                    .map(|field| Parameter {
                        origins: field
                            .origins
                            .iter()
                            .map(|&position| sig.params[position].0.clone())
                            .collect(),
                        ..parameter(&field.name, &field.ty)
                    })
                    .collect(),
                condition: self.condition(&sig.params, alternative),
            })
            .collect();
        (parameters, precondition, contract)
    }

    /// Two parameters of one type whose intervals allow `pᵢ ≤ pⱼ`.
    fn order(&mut self, params: &[(String, Type)], pre: &[Range]) -> Option<(usize, usize)> {
        if !self.rng.chance(1, 4) {
            return None;
        }
        for small in 0..params.len() {
            for large in small + 1..params.len() {
                let same =
                    matches!(&params[small].1, Type::Int(_)) && params[small].1 == params[large].1;
                if same && pre[small].lo <= pre[large].hi && pre[small].lo <= pre[large].lo {
                    return Some((small, large));
                }
            }
        }
        None
    }

    fn external(&mut self, index: usize) -> Control {
        let count = self.rng.index(4);
        let (mut params, mut pre) = self.parameters_and_precondition("p", count, 1, true);
        if self.asynchronous {
            self.task_parameters(&mut params, &mut pre);
        } else {
            if self.data {
                self.lend_parameters(&mut params);
            }
            if self.borrows {
                self.lend_a_collection(&mut params, &mut pre);
            }
        }
        let names = {
            let count = 1 + self.rng.index(3);
            self.alternative_names(count)
        };
        let mut alts: Vec<AltSig> = Vec::new();
        for alternative in names {
            let mut fields = Vec::new();
            for position in 0..self.rng.index(3) {
                let mut ty = self.payload_type();
                if self.asynchronous && !self.task_safe(&ty) {
                    ty = self.random_type();
                }
                let (mut lo, mut hi) = (End::Open, End::Open);
                if let Type::Int(int_ty) = &ty {
                    let same: Vec<usize> = (0..params.len())
                        .filter(|&parameter| params[parameter].1 == ty)
                        .collect();
                    match self.rng.below(8) {
                        0 | 1 => {
                            let range = self.subrange(*int_ty);
                            let value = value_range(*int_ty);
                            if range.lo > value.lo {
                                lo = End::Literal(range.lo);
                            }
                            if range.hi < value.hi {
                                hi = End::Literal(range.hi);
                            }
                        }
                        // Each of these is satisfied by the argument itself.
                        2 if !same.is_empty() => {
                            let parameter = *self.rng.pick(&same);
                            lo = End::Parameter(parameter, 0);
                            hi = End::Parameter(parameter, self.rng.range(0, 5));
                        }
                        3 if !same.is_empty() => {
                            let parameter = *self.rng.pick(&same);
                            lo = End::Parameter(parameter, -self.rng.range(0, 5));
                            hi = End::Parameter(parameter, 0);
                        }
                        4 if !same.is_empty() => {
                            lo = End::Parameter(*self.rng.pick(&same), 0);
                        }
                        5 if !same.is_empty() => {
                            hi = End::Parameter(*self.rng.pick(&same), 0);
                        }
                        _ => {}
                    }
                }
                fields.push(FieldSig {
                    name: format!("r{position}"),
                    ty,
                    lo,
                    hi,
                    origins: Vec::new(),
                });
            }
            alts.push(AltSig {
                name: alternative,
                fields,
                params: vec![None; params.len()],
            });
        }
        // Two alternatives may divide the values of a parameter between
        // them. Every argument then has an answer.
        let ints: Vec<usize> = (0..params.len())
            .filter(|&parameter| matches!(params[parameter].1, Type::Int(_)))
            .collect();
        if alts.len() >= 2 && !ints.is_empty() && self.rng.chance(1, 2) {
            let parameter = *self.rng.pick(&ints);
            let Type::Int(int_ty) = params[parameter].1 else {
                unreachable!("an integer parameter");
            };
            let inside = pre[parameter].meet(fit_range(int_ty));
            if inside.width().is_some_and(|width| width >= 2) {
                let threshold = self.literal_in(Range::new(inside.lo, inside.hi - 1));
                alts[0].params[parameter] = Some(Range {
                    lo: NEG,
                    hi: threshold,
                });
                alts[1].params[parameter] = Some(Range {
                    lo: threshold + 1,
                    hi: POS,
                });
            }
        }
        if self.borrows && !self.asynchronous {
            // Where the first two alternatives divide the values of a
            // parameter, either may be the only one an argument allows.
            let divided = alts.len() >= 2 && alts[1].params.iter().any(Option::is_some);
            self.lend_payloads(&params, &mut alts, if divided { 2 } else { 1 });
        }
        let uses = if self.rng.chance(1, 2) {
            vec![(*self.rng.pick(&EFFECTS)).to_string()]
        } else {
            Vec::new()
        };
        // A contingency calls what is declared `contingent` ([F5]). No
        // host faults, so `faults` on an extern control asks of its callers
        // what [F2] asks and nothing happens.
        let contingent = self.data && !self.asynchronous && self.rng.chance(1, 3);
        let faults = self.data && !contingent && self.rng.chance(1, 6);
        // An extern async control that lists `cancelled` is cancellable; the
        // alternative has no payload and no condition ([W12]).
        let cancellable = self.asynchronous && self.rng.chance(1, 2);
        if cancellable {
            alts.push(AltSig {
                name: "cancelled".to_string(),
                fields: Vec::new(),
                params: vec![None; params.len()],
            });
        }
        let (prefix, mode) = if self.asynchronous {
            ("q", Mode::Host(cancellable))
        } else {
            ("e", Mode::Sync)
        };
        let sig = Sig {
            name: format!("{prefix}{index}"),
            params,
            pre,
            order: None,
            alts,
            uses,
            faults,
            contingent,
            mode,
        };
        let (parameters, precondition, contract) = self.signature(&sig);
        let control = Control {
            name: sig.name.clone(),
            public: false,
            external: true,
            is_async: self.asynchronous,
            contingent,
            faults,
            parameters,
            precondition,
            contract,
            uses: sig.uses.clone(),
            body: Vec::new(),
            line: 1,
        };
        if self.asynchronous {
            self.asyncs.push(sig);
        } else {
            self.callables.push(sig);
        }
        control
    }

    fn control(&mut self, index: usize) -> Control {
        self.fresh = 0;
        self.loops = 0;
        self.effects.clear();
        // An entry control may end the execution with `terminate n`, and
        // nothing invokes it ([F5](e)).
        let faults = self.data && self.rng.chance(1, 3);
        // An async control is invoked only by `await`, `run` and `spawn`
        // ([W10]): from no contingency, and never as an entry.
        let contingent = self.data && !faults && !self.asynchronous && self.rng.chance(1, 4);
        let entry = self.data && !self.asynchronous && self.rng.chance(1, 5);
        self.unit = Unit::Control;
        self.faults = faults;
        self.entry = entry;
        let count = self.rng.index(5);
        let (mut params, mut pre) = self.parameters_and_precondition("p", count, 2, true);
        if self.asynchronous {
            self.task_parameters(&mut params, &mut pre);
            if self.borrows {
                self.lend_to_tasks(&mut params);
            }
        } else if self.borrows {
            self.lend_parameters(&mut params);
        }
        // [W14]: a control that is invoked by decisions only may have a
        // callable parameter (`closures.rs`).
        if self.closures && !self.calling && !self.asynchronous && !entry && !faults && !contingent
        {
            self.callable_parameter(&mut params, &mut pre);
        }
        let order = self.order(&params, &pre);
        let names = {
            let count = 1 + self.rng.index(3);
            self.alternative_names(count)
        };
        self.contract = names
            .into_iter()
            .map(|alternative| {
                let fields = (0..self.rng.index(3))
                    .map(|position| (format!("r{position}"), self.payload_type()))
                    .collect();
                (alternative, fields)
            })
            .collect();
        if self.asynchronous {
            self.task_contract();
        }
        // One alternative has no obligation in its payload, so that a
        // history can end whatever it holds.
        if self.contract.iter().all(|(_, fields)| {
            fields
                .iter()
                .any(|(_, ty)| self.types.kind(ty) == Kind::Must)
        }) {
            let types = &self.types;
            self.contract[0]
                .1
                .retain(|(_, ty)| types.kind(ty) != Kind::Must);
        }
        self.derived = self
            .contract
            .iter()
            .map(|(_, fields)| vec![None; fields.len()])
            .collect();
        if self.borrows {
            self.lend_from_control(&params);
        }
        self.exits = self
            .contract
            .iter()
            .map(|(_, fields)| ExitRecord {
                used: false,
                fields: vec![None; fields.len()],
                params: vec![None; params.len()],
            })
            .collect();
        self.parameters = params.iter().map(|(n, _)| n.clone()).collect();
        let mut env = Env::new();
        for ((parameter, ty), range) in params.iter().zip(&pre) {
            // A callable parameter is used by calling it, never read.
            if matches!(ty, Type::Callable(_)) {
                continue;
            }
            let know = match ty.deref_type() {
                Type::Int(int_ty) => Know::Int(Val::value(*int_ty, *range)),
                Type::Vector(_) => Know::Sized(*range),
                other => self.types.top(other),
            };
            env.insert(
                parameter.clone(),
                Slot {
                    ty: ty.clone(),
                    mutable: false,
                    know,
                    definition: None,
                    gone: false,
                    turned: false,
                    home: 0,
                    loans: Vec::new(),
                    lent: None,
                },
            );
        }
        self.scopes.push(Scope {
            sites: Vec::new(),
            live: vec![Path {
                atoms: Vec::new(),
                env,
            }],
            statements: Vec::new(),
            looping: None,
            work: None,
            outer_atoms: Vec::new(),
        });
        // A callable parameter is used first of all.
        if !self.applicable.is_empty() {
            self.apply_step(&Selector::Top, &[0]);
        }
        let budget = 3 + self.rng.index(10);
        self.fill(budget);
        let body = self.scopes.pop().expect("the scope of the control");
        self.applicable.clear();

        // The conditions of the contract: what held at every exit with the
        // alternative, stated in full, in part or not at all.
        let mut alts = Vec::new();
        for (which, (alternative, fields)) in self.contract.clone().into_iter().enumerate() {
            let record = self.exits[which].clone();
            let mut field_sigs = Vec::new();
            for (position, (field, ty)) in fields.into_iter().enumerate() {
                let (mut lo, mut hi) = (End::Open, End::Open);
                if let (Type::Int(int_ty), Some(range)) = (&ty, record.fields[position]) {
                    let value = value_range(*int_ty);
                    if range.has_lo() && range.lo > value.lo && self.rng.chance(3, 4) {
                        lo = End::Literal(range.lo - self.slack());
                    }
                    if range.has_hi() && range.hi < value.hi && self.rng.chance(3, 4) {
                        hi = End::Literal(range.hi + self.slack());
                    }
                }
                field_sigs.push(FieldSig {
                    name: field,
                    ty,
                    lo,
                    hi,
                    origins: self.derived[which][position].into_iter().collect(),
                });
            }
            let mut param_bounds = vec![None; params.len()];
            for (position, (_, ty)) in params.iter().enumerate() {
                if let (Type::Int(_), Some(range)) = (ty, record.params[position]) {
                    let stated = Range {
                        lo: if range.lo > pre[position].lo && self.rng.chance(3, 4) {
                            range.lo
                        } else {
                            NEG
                        },
                        hi: if range.hi < pre[position].hi && self.rng.chance(3, 4) {
                            range.hi
                        } else {
                            POS
                        },
                    };
                    if stated != Range::ALL {
                        param_bounds[position] = Some(stated);
                    }
                }
            }
            alts.push(AltSig {
                name: alternative,
                fields: field_sigs,
                params: param_bounds,
            });
        }
        let mut uses: Vec<String> = self.effects.iter().cloned().collect();
        if self.rng.chance(1, 8) {
            let extra = (*self.rng.pick(&EFFECTS)).to_string();
            if !uses.contains(&extra) {
                uses.push(extra);
            }
        }
        let (prefix, mode) = if self.asynchronous {
            ("g", Mode::Defined)
        } else {
            ("c", Mode::Sync)
        };
        let mut sig = Sig {
            name: format!("{prefix}{index}"),
            params,
            pre,
            order,
            alts,
            uses,
            faults,
            contingent,
            mode,
        };
        let mut statements = body.statements;
        if self.breadth
            && !self.asynchronous
            && !entry
            && sig.params.iter().all(|(_, ty)| ty.is_scalar())
            && self.wide.chance(2, 3)
        {
            self.add_recursion(&mut sig, &mut statements);
        }
        let (parameters, precondition, contract) = self.signature(&sig);
        let control = Control {
            name: sig.name.clone(),
            public: self.rng.chance(1, 3),
            external: false,
            is_async: self.asynchronous,
            contingent,
            faults,
            parameters,
            precondition,
            contract,
            uses: sig.uses.clone(),
            body: statements,
            line: 1,
        };
        if self.asynchronous {
            self.asyncs.push(sig);
        } else if !entry {
            self.callables.push(sig);
        }
        control
    }

    /// How far a stated bound lies beyond what was found, most often not at
    /// all.
    fn slack(&mut self) -> i128 {
        if self.rng.chance(1, 4) {
            self.rng.range(1, 3)
        } else {
            0
        }
    }
}

/// Generates a core program of slice 1 that is valid by construction: it
/// resolves, the checker accepts it, and no execution from an entry that
/// satisfies its precondition is stuck in the oracle, on a 32-bit or a 64-bit
/// target, under a host that respects the contracts.
pub fn valid(rng: &mut Rng) -> Program {
    let palette = (0..3).map(|_| *rng.pick(&IntType::ALL)).collect();
    let mut generator = Generator {
        rng,
        functions: Vec::new(),
        callables: Vec::new(),
        palette,
        scopes: Vec::new(),
        fresh: 0,
        hidden: 0,
        loops: 0,
        contract: Vec::new(),
        parameters: Vec::new(),
        exits: Vec::new(),
        effects: BTreeSet::new(),
        data: false,
        types: Types::default(),
        borrows: false,
        calls: 0,
        ending: false,
        unit: Unit::Control,
        faults: false,
        entry: false,
        boundaries: Vec::new(),
        retained: BTreeSet::new(),
        faulted: false,
        escaped: false,
        tasks: false,
        asynchronous: false,
        asyncs: Vec::new(),
        side: Rng::new(0),
        gives: Rng::new(0),
        named: Rng::new(0),
        captures: Rng::new(0),
        bulk: Rng::new(0),
        derived: Vec::new(),
        breadth: false,
        wide: Rng::new(0),
        marks: Rng::new(0),
        tree: None,
        numbers: false,
        figures: Rng::new(0),
        floats: false,
        fractions: Rng::new(0),
        float_calls: false,
        float_fields: false,
        changes: false,
        edits: Rng::new(0),
        moves: false,
        turns: Rng::new(0),
        move_names: 0,
        conditionals: false,
        choices: Rng::new(0),
        float_conditionals: false,
        float_choices: Rng::new(0),
        selects: false,
        picks: Rng::new(0),
        offer: None,
        closures: false,
        lambdas: Rng::new(0),
        float_closures: false,
        float_lambdas: Rng::new(0),
        applicable: Vec::new(),
        choosers: Vec::new(),
        calling: false,
        slices: false,
        cuts: Rng::new(0),
        float_slices: false,
        float_cuts: Rng::new(0),
        byte_views: false,
        octets: Rng::new(0),
        shared: None,
        shares: Rng::new(0),
        cell_tasks: Rng::new(0),
        lent_cell: false,
        promised: None,
        promises: Rng::new(0),
        firsts: None,
        races: Rng::new(0),
        raced: false,
        text_draws: None,
        view: None,
        view_draws: Rng::new(0),
        view_used: false,
    };
    let mut declarations = Vec::new();
    for index in 0..generator.rng.index(3) {
        declarations.push(Declaration::Function(generator.function(index)));
    }
    for index in 0..1 + generator.rng.index(3) {
        declarations.push(Declaration::Control(generator.external(index)));
    }
    for index in 0..1 + generator.rng.index(3) {
        declarations.push(Declaration::Control(generator.control(index)));
    }
    Program { declarations }
}

/// As [`valid`], with the data of slice 2: structs, variants, vectors, maps
/// and strings, moved, taken apart and changed in place, the built-in
/// operations on them, resources and captured outcomes, and faults with
/// their lexical and named boundaries. A run of such a program ends with an
/// outcome, with a fault that leaves the entry, or with `terminate n`.
pub fn valid_data(rng: &mut Rng) -> Program {
    with_data(rng, false, false, false)
}

/// As [`valid_data`], with the borrows of slice 3: borrows of places and
/// through borrow names, bound to names, copied, moved, written through
/// and passed to operations, controls with borrowed parameters, and extern
/// controls whose payloads borrow from their arguments and whose hosts write
/// behind the arguments lent exclusively.
pub fn valid_borrows(rng: &mut Rng) -> Program {
    with_data(rng, true, false, false)
}

/// As [`valid_borrows`], with the tasks of slice 4: async controls, defined
/// and extern, some of them cancellable, awaited in the bodies of async
/// controls and run from the controls that are not async.
pub fn valid_tasks(rng: &mut Rng) -> Program {
    with_data(rng, true, true, false)
}

/// As [`valid_tasks`], with the forms of phase 5 that the corpus uses: the
/// limits of a type, checked arithmetic, data equality, recursive calls and
/// boxed trees; in one program in four the conversions and the wrapping and
/// saturating operators of phase 5 Numbers (`numbers.rs`), and in half of
/// those floats (`floats.rs`); in one in two changes to a copy of a map that
/// the run may be given long (`changes.rs`, RG17); in one in four exchanges
/// and block moves in a vector (`moves.rs`); and in one in four
/// conditional expressions (`conditionals.rs`), in half of those some
/// written as selects; and in one in four
/// closures: callable parameters, lambdas and the functions and controls
/// given for them (`closures.rs`). One in four programs may assemble strings
/// by observing strings and decimal integers in its current scope ([E-Text]).
pub fn valid_breadth(rng: &mut Rng) -> Program {
    with_data(rng, true, true, true)
}

fn data_generator(rng: &mut Rng, borrows: bool, tasks: bool, breadth: bool) -> Generator<'_> {
    let palette: Vec<_> = (0..3).map(|_| *rng.pick(&IntType::ALL)).collect();
    // Drawn from a copy, so that `rng` goes on as it did before.
    let side = Rng::new(mix(&[rng.clone().word(), 0x6c656e64]));
    let gives = Rng::new(mix(&[rng.clone().word(), 0x67697665]));
    let named = Rng::new(mix(&[rng.clone().word(), 0x6e616d6564]));
    let captures = Rng::new(mix(&[rng.clone().word(), 0x63617074]));
    let bulk = Rng::new(mix(&[rng.clone().word(), 0x62756c6b]));
    let wide = Rng::new(mix(&[rng.clone().word(), 0x77696465]));
    // This source marks nothing in seeds 1 to 40, whose mutants are explained
    // one by one (`tests/audit`), nor in two others that a test is held by.
    let marks = Rng::new(mix(&[rng.clone().word(), 0x6d_6172_6b00_3ae1]));
    // One program of slice 5 in four has the numbers of phase 5.
    let mut figures = Rng::new(mix(&[rng.clone().word(), 0x6e756d62]));
    let numbers = breadth && figures.chance(1, 4);
    // Half of those have its floats.
    let mut fractions = Rng::new(mix(&[rng.clone().word(), 0x666c6f74]));
    let floats = numbers && fractions.chance(1, 2);
    let float_calls = floats && Rng::new(mix(&[rng.clone().word(), 0x6663616c])).chance(1, 2);
    let float_fields = floats && Rng::new(mix(&[rng.clone().word(), 0x66666c64])).chance(1, 2);
    // One in two changes copies of its maps.
    let mut edits = Rng::new(mix(&[rng.clone().word(), 0x63686e67]));
    let changes = breadth && edits.chance(1, 2);
    // One in four moves the elements of its vectors.
    let mut turns = Rng::new(mix(&[rng.clone().word(), 0x6d6f7665]));
    let moves = breadth && turns.chance(1, 4);
    // One in four has conditional expressions.
    let mut choices = Rng::new(mix(&[rng.clone().word(), 0x636f6e64]));
    let conditionals = breadth && choices.chance(1, 4);
    // One in two of those with floats too writes float conditionals.
    let mut float_choices = Rng::new(mix(&[rng.clone().word(), 0x66636e64]));
    let float_conditionals = floats && conditionals && float_choices.chance(1, 2);
    // One in two of those with conditionals writes some of them as selects.
    let mut picks = Rng::new(mix(&[rng.clone().word(), 0x73656c65]));
    let selects = conditionals && picks.chance(1, 2);
    // One in four has closures.
    let mut lambdas = Rng::new(mix(&[rng.clone().word(), 0x636c6f73]));
    let closures = breadth && lambdas.chance(1, 4);
    // A program with floats and closures may have floats in its closures.
    let float_lambdas = Rng::new(mix(&[rng.clone().word(), 0x66636c6f]));
    let float_closures = floats && closures;
    // One in four has slices.
    let mut cuts = Rng::new(mix(&[rng.clone().word(), 0x736c6963]));
    let slices = breadth && cuts.chance(1, 4);
    // One in two of those with floats too slices fresh float vectors.
    let mut float_cuts = Rng::new(mix(&[rng.clone().word(), 0x66736c63]));
    let float_slices = slices && floats && float_cuts.chance(1, 2);
    // One in four has the views between text and bytes.
    let mut octets = Rng::new(mix(&[rng.clone().word(), 0x62797465]));
    let byte_views = breadth && octets.chance(1, 4);
    // One in four has cells; `with_data` declares what they hold.
    let cell_tasks = Rng::new(mix(&[rng.clone().word(), 0x7368617265]));
    let shares = Rng::new(mix(&[rng.clone().word(), 0x63656c6c]));
    // One in four has promises; `with_data` declares their controls.
    let promises = Rng::new(mix(&[rng.clone().word(), 0x70726f6d]));
    // One in four has `await first`; `with_data` declares its controls.
    let races = Rng::new(mix(&[rng.clone().word(), 0x66697273]));
    let mut text_draws = Rng::new(mix(&[rng.clone().word(), 0x74657874]));
    let text_enabled = breadth && text_draws.chance(1, 4);
    let mut view_draws = Rng::new(mix(&[rng.clone().word(), 0x76696577]));
    let view =
        (breadth && view_draws.chance(1, 4)).then(|| views::View::draw(&mut view_draws, &palette));
    // One view in two of a program with floats borrows floats.
    let mut float_views = Rng::new(mix(&[rng.clone().word(), 0x66766577]));
    let view = view.map(|view| {
        if floats && float_views.chance(1, 2) {
            view.of_floats(if float_views.chance(2, 3) {
                crate::typed::FloatType::F64
            } else {
                crate::typed::FloatType::F32
            })
        } else {
            view
        }
    });
    Generator {
        rng,
        functions: Vec::new(),
        callables: Vec::new(),
        palette,
        scopes: Vec::new(),
        fresh: 0,
        hidden: 0,
        loops: 0,
        contract: Vec::new(),
        parameters: Vec::new(),
        exits: Vec::new(),
        effects: BTreeSet::new(),
        data: true,
        types: Types::default(),
        borrows,
        calls: 0,
        ending: false,
        unit: Unit::Control,
        faults: false,
        entry: false,
        boundaries: Vec::new(),
        retained: BTreeSet::new(),
        faulted: false,
        escaped: false,
        tasks,
        asynchronous: false,
        asyncs: Vec::new(),
        side,
        gives,
        named,
        captures,
        bulk,
        derived: Vec::new(),
        breadth,
        wide,
        marks,
        tree: None,
        numbers,
        figures,
        floats,
        fractions,
        float_calls,
        float_fields,
        changes,
        edits,
        moves,
        turns,
        move_names: 0,
        conditionals,
        choices,
        float_conditionals,
        float_choices,
        selects,
        picks,
        offer: None,
        closures,
        lambdas,
        float_closures,
        float_lambdas,
        applicable: Vec::new(),
        choosers: Vec::new(),
        calling: false,
        slices,
        cuts,
        float_slices,
        float_cuts,
        byte_views,
        octets,
        shared: None,
        shares,
        cell_tasks,
        lent_cell: false,
        promised: None,
        promises,
        firsts: None,
        races,
        raced: false,
        text_draws: text_enabled.then_some(text_draws),
        view,
        view_draws,
        view_used: false,
    }
}

fn with_data(rng: &mut Rng, borrows: bool, tasks: bool, breadth: bool) -> Program {
    written(data_generator(rng, borrows, tasks, breadth))
}

/// The program of a generator that has written nothing yet.
fn written(mut generator: Generator<'_>) -> Program {
    let (tasks, breadth) = (generator.tasks, generator.breadth);
    let mut declarations = generator.declare_types();
    if breadth && generator.wide.chance(2, 3) {
        generator.declare_tree(&mut declarations);
    }
    // The declarations of a program with cells stand after every other
    // (below): the controls before them, and the runs that the harness
    // draws for those, are then what they were in a program that has
    // cells and no episode.
    let shared = if breadth && generator.shares.chance(1, 4) {
        generator.choose_shared()
    } else {
        Vec::new()
    };
    // So do those of a program with promises, after those of cells.
    let promised = if breadth && generator.promises.chance(1, 4) {
        generator.choose_promised()
    } else {
        Vec::new()
    };
    // So do those of a program with `await first`, after those of
    // promises, where an episode began.
    let firsts = if breadth && generator.races.chance(1, 4) {
        generator.choose_firsts()
    } else {
        Vec::new()
    };
    for index in 0..generator.rng.index(3) {
        declarations.push(Declaration::Function(generator.function(index)));
    }
    for index in 0..1 + generator.rng.index(3) {
        declarations.push(Declaration::Control(generator.external(index)));
    }
    // The async controls stand before the controls that run them, and each
    // awaits only those before it.
    if tasks {
        for index in 0..1 + generator.rng.index(2) {
            declarations.push(Declaration::Control(generator.host_async(index)));
        }
        for index in 0..1 + generator.rng.index(3) {
            declarations.push(Declaration::Control(generator.async_control(index)));
        }
    }
    // The choosers stand before the controls that take them (`closures.rs`).
    if generator.closures {
        for index in 0..1 + generator.lambdas.index(2) {
            declarations.push(Declaration::Control(generator.chooser(index)));
        }
    }
    // A named boundary stands before the controls that supervise it.
    let mut boundaries = 0;
    let mut controls = 0;
    for index in 0..1 + generator.rng.index(3) {
        if generator.rng.chance(1, 3) {
            declarations.push(Declaration::Boundary(generator.boundary(boundaries)));
            boundaries += 1;
        }
        declarations.push(Declaration::Control(generator.control(index)));
        controls = index + 1;
    }
    // A control with a callable parameter has a caller after it.
    if generator.closures && generator.callables.iter().any(closures::takes_callable) {
        declarations.push(Declaration::Control(generator.caller(controls)));
    }
    if let Some(view) = generator.view.filter(|_| generator.view_used) {
        declarations.insert(0, view.declaration());
    }
    if generator.lent_cell {
        declarations.push(generator.shared.expect("a cell episode").member());
    }
    // One program of slice 5 in four has a boundary with marked parameters.
    // The program's own source goes on after it as it did before it, and it has
    // no episode of a cell, a promise or an `await first`.
    let mut marked = Vec::new();
    if breadth && generator.marks.chance(1, 4) {
        generator.view = generator.view.filter(|_| generator.view_used);
        generator.shared = None;
        generator.promised = None;
        generator.firsts = None;
        let own = std::mem::replace(generator.rng, generator.marks.fork());
        let (boundary, control) = generator.marked_boundary(boundaries);
        marked = vec![
            Declaration::Boundary(boundary),
            Declaration::Control(control),
        ];
        *generator.rng = own;
    }
    declarations.extend(shared);
    declarations.extend(promised);
    if generator.raced {
        declarations.extend(firsts);
    }
    declarations.extend(marked);
    Program { declarations }
}
