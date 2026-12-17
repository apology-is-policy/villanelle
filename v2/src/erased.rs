//! The erased semantics: section 9 of `docs/v2/core.md`, implemented
//! directly.
//!
//! This is what release code does, written as a second interpreter. It is
//! the oracle with the bookkeeping removed:
//!
//! - **[R1]** Slots hold values. There are no moved marks and no tags.
//! - **[R2]** `⊢`, invariants, preconditions, the conditions of alternatives
//!   and the allowances of effects are not evaluated. Integer arithmetic and
//!   indexing are unchecked. `⊥` has no behavior.
//! - **[R3]** Histories remain, as one bit per atom that some selector or
//!   destruction condition mentions.
//! - **[R4]** At the end of a scope the names destroyed are those whose
//!   availability formula holds on the current history ([O5], [O6]). No value
//!   carries a flag of its own.
//! - **[R5]** Under a fault, resources declared `on fault release` are released
//!   under the same condition.
//!
//! A future is the one `drop` value whose destruction another part of the
//! program can see ([T2]): it leaves its link where section 6 destroys it,
//! at the end of its scope, where it is overwritten and with a temporary
//! that holds it, under the formula of [R4].

use crate::host::{Completion, Host};
use crate::int::Int;
use crate::oracle::{
    Config, Event, HOST_SCOPE, LinkId, Reading, RuntimePlace, RuntimeStep, ScopeId,
    StorageRequests, TaskSetId, Value, lent_within, list, through_stored_borrows,
};
use crate::syntax::escape_string;
use crate::typed::{
    Arithmetic, BodyId, BorrowMode, BoundaryId, BuiltinOp, Choice, Command, Comparison, Control,
    ControlBody, ControlId, Expr, FirstOperand, Float, FloatType, IntType, Kind, Operation,
    Overflow, Place, PlaceStep, Program, Selector, SiteId, Type, VarId, VarRef,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

#[derive(Clone, Debug)]
pub enum End {
    Done {
        alternative: String,
        payload: Vec<Value>,
    },
    Faulted(String),
    /// The entry control ended the execution with a status (`terminate n`).
    Terminated(u8),
    /// The run met something that erased code has no behavior for.
    Undefined(String),
    /// The host of this run had no answer.
    HostFailed(String),
    OutOfFuel,
    /// A step would have made a length or a count greater than the capacity
    /// ([E-Exhaust], [R7]).
    Exhausted,
    /// The innermost run came to rest ([E-Rest], [R7]).
    Deadlocked,
    NotAnExecution(String),
}

impl fmt::Display for End {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            End::Done {
                alternative,
                payload,
            } => {
                write!(formatter, "done {alternative} {{{}}}", list(payload))
            }
            End::Terminated(status) => write!(formatter, "terminated {status}"),
            End::Faulted(message) => {
                write!(formatter, "faulted \"{}\"", escape_string(message))
            }
            End::Undefined(detail) => write!(formatter, "undefined: {detail}"),
            End::HostFailed(detail) => write!(formatter, "host-failed: {detail}"),
            End::OutOfFuel => formatter.write_str("fuel"),
            End::Exhausted => formatter.write_str("exhausted"),
            End::Deadlocked => formatter.write_str("deadlocked"),
            End::NotAnExecution(detail) => write!(formatter, "not-an-execution: {detail}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Run {
    pub end: End,
    pub trace: Vec<Event>,
    pub steps: u64,
    /// The links that are when the run ends: none where it ends `done`,
    /// `faulted` or `terminated` (core, section 8).
    pub links: usize,
    /// What stands behind each borrow among the arguments of the entry
    /// when the run ends, in the order of [`crate::oracle::lent`] (RG21).
    pub left: Vec<Value>,
}

/// The integer type of the operand of a conversion ([E-Convert]); the
/// resolver gives every operand one.
fn source_int(operand: &Expr) -> IntType {
    match operand.ty().deref_type() {
        Type::Int(ty) => *ty,
        other => unreachable!("a conversion of a value of type {other}"),
    }
}

/// How an integer type lies in a machine word.
#[derive(Clone, Copy)]
struct Shape {
    bits: u32,
    signed: bool,
}

impl Shape {
    fn wrap(self, word: u64) -> u64 {
        if self.bits == 64 {
            word
        } else {
            word & ((1u64 << self.bits) - 1)
        }
    }

    /// The word read as a number in two's complement.
    fn number(self, word: u64) -> i64 {
        let shift = 64 - self.bits;
        ((word << shift) as i64) >> shift
    }
}

/// The arithmetic of the machine.
#[derive(Clone, Copy)]
struct Arith<'a> {
    frames: &'a StorageRequests<'a>,
    program: &'a Program,
    usize_bits: u32,
}

enum Names<'a> {
    Arguments(&'a [Value]),
}

/// A float as the machine holds it: an `f32` in binary32, an `f64` in
/// binary64 ([E-Float]).
#[derive(Clone, Copy)]
enum Real {
    Single(f32),
    Double(f64),
}

impl Arith<'_> {
    fn real(self, value: &Value, ty: FloatType) -> Real {
        let wide = match value {
            Value::Float(_, value) => value.value(),
            _ => 0.0,
        };
        match ty {
            FloatType::F32 => Real::Single(wide as f32),
            FloatType::F64 => Real::Double(wide),
        }
    }

    fn real_value(self, real: Real) -> Value {
        match real {
            Real::Single(x) => Value::Float(FloatType::F32, Float::new(f64::from(x))),
            Real::Double(x) => Value::Float(FloatType::F64, Float::new(x)),
        }
    }

    /// `e₁ ⊕ e₂` on floats, as the machine computes it in the width of
    /// their type.
    fn float_arithmetic(
        self,
        op: Arithmetic,
        left: &Value,
        right: &Value,
        ty: FloatType,
    ) -> Result<Value, String> {
        fn apply<
            T: std::ops::Add<Output = T>
                + std::ops::Sub<Output = T>
                + std::ops::Mul<Output = T>
                + std::ops::Div<Output = T>,
        >(
            op: Arithmetic,
            a: T,
            b: T,
        ) -> Option<T> {
            Some(match op {
                Arithmetic::Add => a + b,
                Arithmetic::Subtract => a - b,
                Arithmetic::Multiply => a * b,
                Arithmetic::Divide => a / b,
                Arithmetic::Remainder => return None,
            })
        }
        let result = match (self.real(left, ty), self.real(right, ty)) {
            (Real::Single(a), Real::Single(b)) => apply(op, a, b).map(Real::Single),
            (Real::Double(a), Real::Double(b)) => apply(op, a, b).map(Real::Double),
            _ => unreachable!("operands of one float type"),
        };
        result
            .map(|real| self.real_value(real))
            .ok_or_else(|| "`%` of floats".to_string())
    }

    fn float_negate(self, operand: &Value, ty: FloatType) -> Value {
        self.real_value(match self.real(operand, ty) {
            Real::Single(x) => Real::Single(-x),
            Real::Double(x) => Real::Double(-x),
        })
    }

    /// `τ(e)` for a float type `τ`, as the machine converts: an integer
    /// word by its sign, a float widened or narrowed.
    fn to_float(self, operand: &Expr, value: &Value, ty: FloatType) -> Value {
        let real = match operand.ty().deref_type() {
            Type::Int(from) => {
                let shape = self.shape(*from);
                let word = self.word(value, *from);
                match (shape.signed, ty) {
                    (true, FloatType::F32) => Real::Single(shape.number(word) as f32),
                    (true, FloatType::F64) => Real::Double(shape.number(word) as f64),
                    (false, FloatType::F32) => Real::Single(shape.wrap(word) as f32),
                    (false, FloatType::F64) => Real::Double(shape.wrap(word) as f64),
                }
            }
            Type::Float(from) => match (self.real(value, *from), ty) {
                (Real::Single(x), FloatType::F64) => Real::Double(f64::from(x)),
                (Real::Double(x), FloatType::F32) => Real::Single(x as f32),
                (real, _) => real,
            },
            other => unreachable!("a conversion to a float of a value of type {other}"),
        };
        self.real_value(real)
    }

    fn float_compare(
        self,
        comparison: Comparison,
        left: &Value,
        right: &Value,
        ty: FloatType,
    ) -> bool {
        fn holds<T: PartialOrd>(comparison: Comparison, a: T, b: T) -> bool {
            match comparison {
                Comparison::Equal => a == b,
                Comparison::NotEqual => a != b,
                Comparison::Less => a < b,
                Comparison::LessEqual => a <= b,
                Comparison::Greater => a > b,
                Comparison::GreaterEqual => a >= b,
            }
        }
        match (self.real(left, ty), self.real(right, ty)) {
            (Real::Single(a), Real::Single(b)) => holds(comparison, a, b),
            (Real::Double(a), Real::Double(b)) => holds(comparison, a, b),
            _ => unreachable!("operands of one float type"),
        }
    }

    /// The alternative of `total_order` (section 6.6), by the total order
    /// of IEEE 754, in which the one NaN of the core, of positive sign,
    /// comes after every number.
    fn total_order(self, left: &Value, right: &Value, ty: FloatType) -> usize {
        let order = match (self.real(left, ty), self.real(right, ty)) {
            (Real::Single(a), Real::Single(b)) => a.total_cmp(&b),
            (Real::Double(a), Real::Double(b)) => a.total_cmp(&b),
            _ => unreachable!("operands of one float type"),
        };
        match order {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Greater => 2,
        }
    }

    /// The decision `Δ τ(x)` of a float (section 6.6), as the machine makes
    /// it: the truncation compared with the powers of two that bound `τ`,
    /// then converted.
    fn truncate(self, operand: &Value, from: FloatType, to: IntType) -> Option<Value> {
        let whole = match self.real(operand, from) {
            Real::Single(x) => f64::from(x.trunc()),
            Real::Double(x) => x.trunc(),
        };
        let shape = self.shape(to);
        let (least, past) = if shape.signed {
            (
                -(2f64.powi(shape.bits as i32 - 1)),
                2f64.powi(shape.bits as i32 - 1),
            )
        } else {
            (0.0, 2f64.powi(shape.bits as i32))
        };
        // NaN fails both comparisons.
        if !(whole >= least && whole < past) {
            return None;
        }
        Some(if shape.signed {
            self.int_value(whole as i64 as u64, to)
        } else {
            self.int_value(whole as u64, to)
        })
    }
}

impl Arith<'_> {
    fn shape(self, ty: IntType) -> Shape {
        let (bits, signed) = match ty {
            IntType::U8 => (8, false),
            IntType::U16 => (16, false),
            IntType::U32 => (32, false),
            IntType::U64 => (64, false),
            IntType::I8 => (8, true),
            IntType::I16 => (16, true),
            IntType::I32 => (32, true),
            IntType::I64 => (64, true),
            IntType::Usize => (self.usize_bits, false),
        };
        Shape { bits, signed }
    }

    fn word(self, value: &Value, ty: IntType) -> u64 {
        match value {
            Value::Int(v) => self.shape(ty).wrap(v.to_i128().unwrap_or(0) as u64),
            Value::Bool(b) => u64::from(*b),
            _ => 0,
        }
    }

    /// A word of type `from` as a value of type `to`, as the machine
    /// converts it: extended by the sign of `from`, then cut to the width of
    /// `to` ([E-Convert]; a checked program never cuts a value).
    fn convert(self, word: u64, from: IntType, to: IntType) -> Value {
        let source = self.shape(from);
        let extended = if source.signed {
            source.number(word) as u64
        } else {
            source.wrap(word)
        };
        self.int_value(self.shape(to).wrap(extended), to)
    }

    /// A total operator on the words of type `ty`, as the machine computes
    /// it ([E-Arith], [A11]): the word of the result, cut to the type, or the
    /// bound of the type that the number of the result passes.
    fn total(
        self,
        overflow: Overflow,
        op: Arithmetic,
        left: u64,
        right: u64,
        ty: IntType,
    ) -> Value {
        let shape = self.shape(ty);
        let word = match (overflow, op) {
            (Overflow::Wrap, Arithmetic::Add) => left.wrapping_add(right),
            (Overflow::Wrap, Arithmetic::Subtract) => left.wrapping_sub(right),
            (Overflow::Wrap, _) => left.wrapping_mul(right),
            (Overflow::Saturate, _) => {
                let number = |word: u64| {
                    if shape.signed {
                        i128::from(shape.number(word))
                    } else {
                        i128::from(shape.wrap(word))
                    }
                };
                let (a, b) = (number(left), number(right));
                let (least, greatest) = if shape.signed {
                    (
                        -(1i128 << (shape.bits - 1)),
                        (1i128 << (shape.bits - 1)) - 1,
                    )
                } else {
                    (0, (1i128 << shape.bits) - 1)
                };
                // A sum or difference of two words fits in i128; a product of
                // two u64 words may not, and then it passes the bound on the
                // side of its sign.
                let exact = match op {
                    Arithmetic::Add => a + b,
                    Arithmetic::Subtract => a - b,
                    _ => a.checked_mul(b).unwrap_or(if (a < 0) != (b < 0) {
                        least
                    } else {
                        greatest
                    }),
                };
                exact.clamp(least, greatest) as u64
            }
        };
        self.int_value(shape.wrap(word), ty)
    }

    fn int_value(self, word: u64, ty: IntType) -> Value {
        let shape = self.shape(ty);
        if shape.signed {
            Value::Int(Int::from_i128(i128::from(shape.number(word))))
        } else {
            Value::Int(Int::from_u64(shape.wrap(word)))
        }
    }

    fn normalize(self, value: &Value, ty: &Type) -> Value {
        match (value, ty.deref_type()) {
            (Value::Bool(b), _) => Value::Bool(*b),
            (Value::Int(_), Type::Int(int_ty)) => {
                self.int_value(self.word(value, *int_ty), *int_ty)
            }
            (other, _) => other.clone(),
        }
    }

    fn eval(self, expr: &Expr, names: &Names) -> Result<Value, String> {
        Ok(match expr {
            Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
            Expr::Boolean(value) => Value::Bool(*value),
            Expr::Integer(value, ty) => {
                self.int_value(self.word(&Value::Int(value.clone()), *ty), *ty)
            }
            Expr::String(s) => Value::String(s.clone()),
            Expr::Var(var, _) => match (var, names) {
                (VarRef::Parameter(index), Names::Arguments(arguments)) => {
                    arguments[*index].clone()
                }
                _ => return Err("a name of a signature stands in a body".to_string()),
            },
            Expr::Old(_, _) => return Err("`old` evaluated in erased code".to_string()),
            Expr::Move(inner, _)
            | Expr::Box(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Cell(inner, _)
            | Expr::Contents(inner, _) => self.eval(inner, names)?,
            Expr::Borrow(_, _, _) => return Err("borrow in function".to_string()),
            Expr::Field(base, _, fidx, _) => {
                let Value::Struct { mut fields, .. } = self.eval(base, names)? else {
                    return Err("field access on non-struct".to_string());
                };
                fields.swap_remove(*fidx)
            }
            Expr::Index(base, idx_expr, _) => {
                let Value::Vector(mut items) = self.eval(base, names)? else {
                    return Err("index on non-vector".to_string());
                };
                let idx = self.word(&self.eval(idx_expr, names)?, IntType::Usize) as usize;
                if idx >= items.len() {
                    return Err("out-of-bounds index".to_string());
                }
                items.swap_remove(idx)
            }
            Expr::Struct(sid, fields, _) => {
                let mut vals = Vec::with_capacity(fields.len());
                for f in fields {
                    vals.push(self.eval(f, names)?);
                }
                Value::Struct {
                    ty: *sid,
                    name: self.program.structs[*sid].name.clone(),
                    fields: vals,
                }
            }
            Expr::Variant(vid, cidx, fields, _) => {
                let mut vals = Vec::with_capacity(fields.len());
                for f in fields {
                    vals.push(self.eval(f, names)?);
                }
                let vdef = &self.program.variants[*vid];
                Value::Variant {
                    ty: *vid,
                    name: vdef.name.clone(),
                    constructor: *cidx,
                    constructor_name: vdef.constructors[*cidx].name.clone(),
                    fields: vals,
                }
            }
            Expr::Vector(items, _) => {
                let mut vals = Vec::with_capacity(items.len());
                for item in items {
                    vals.push(self.eval(item, names)?);
                }
                Value::Vector(vals)
            }
            Expr::EmptyMap(_) => Value::Map(BTreeMap::new()),
            Expr::TasksEmpty(_, _) => {
                return Err("`tasks()` evaluated in pure function".to_string());
            }
            Expr::Count(_) => return Err("`count` evaluated in pure function".to_string()),
            Expr::UsizeMax => {
                self.int_value(self.shape(IntType::Usize).wrap(u64::MAX), IntType::Usize)
            }
            Expr::Len(place) => {
                let len = match self.eval(place, names)? {
                    Value::Vector(v) => v.len() as u64,
                    Value::String(s) => s.len() as u64,
                    Value::Map(m) => m.len() as u64,
                    _ => 0,
                };
                self.int_value(len, IntType::Usize)
            }
            Expr::Clone(place, _) => self.eval(place, names)?,
            Expr::TextJoin(parts) => {
                let mut text = String::new();
                for part in parts {
                    let value = self.eval(part, names)?;
                    crate::oracle::append_text_part(&mut text, value)?;
                }
                if self.frames.denies_text(text.len()) {
                    return Err("interpolation exceeds text capacity".into());
                }
                Value::String(text)
            }
            Expr::ScalarBoundary(text, index) => {
                let Value::String(text) = self.eval(text, names)? else {
                    return Err("a scalar boundary requires a string".into());
                };
                let i = self.word(&self.eval(index, names)?, IntType::Usize);
                Value::Bool(usize::try_from(i).is_ok_and(|i| text.is_char_boundary(i)))
            }
            Expr::Trim(arg) => {
                let Value::String(s) = self.eval(arg, names)? else {
                    return Err("`trim` on non-string".to_string());
                };
                Value::String(s.trim().to_string())
            }
            Expr::Not(operand) => match self.eval(operand, names)? {
                Value::Bool(b) => Value::Bool(!b),
                _ => Value::Bool(false),
            },
            Expr::Convert(operand, ty) => {
                let from = source_int(operand);
                let w = self.word(&self.eval(operand, names)?, from);
                self.convert(w, from, *ty)
            }
            Expr::Float(value, ty) => self.real_value(self.real(&Value::Float(*ty, *value), *ty)),
            Expr::FloatArithmetic(op, left, right, ty) => {
                let left = self.eval(left, names)?;
                let right = self.eval(right, names)?;
                self.float_arithmetic(*op, &left, &right, *ty)?
            }
            Expr::FloatNegate(operand, ty) => self.float_negate(&self.eval(operand, names)?, *ty),
            Expr::ToFloat(operand, ty) => {
                let value = self.eval(operand, names)?;
                self.to_float(operand, &value, *ty)
            }
            Expr::Total(overflow, op, left, right, ty) => {
                let left = self.word(&self.eval(left, names)?, *ty);
                let right = self.word(&self.eval(right, names)?, *ty);
                self.total(*overflow, *op, left, right, *ty)
            }
            Expr::Negate(operand, ty) => {
                let w = self.word(&self.eval(operand, names)?, *ty);
                self.int_value(self.shape(*ty).wrap(w.wrapping_neg()), *ty)
            }
            Expr::Arithmetic(operator, left, right, ty) => {
                let shape = self.shape(*ty);
                let left = self.word(&self.eval(left, names)?, *ty);
                let right = self.word(&self.eval(right, names)?, *ty);
                let result = match operator {
                    Arithmetic::Add => left.wrapping_add(right),
                    Arithmetic::Subtract => left.wrapping_sub(right),
                    Arithmetic::Multiply => left.wrapping_mul(right),
                    Arithmetic::Divide | Arithmetic::Remainder => {
                        if right == 0 {
                            return Err("a division by zero".to_string());
                        }
                        let divide = *operator == Arithmetic::Divide;
                        if shape.signed {
                            let (left, right) = (shape.number(left), shape.number(right));
                            (if divide {
                                left.wrapping_div(right)
                            } else {
                                left.wrapping_rem(right)
                            }) as u64
                        } else if divide {
                            left / right
                        } else {
                            left % right
                        }
                    }
                };
                self.int_value(shape.wrap(result), *ty)
            }
            Expr::Compare(comparison, left, right) => {
                let l_ty = left.ty();
                let l_val = self.eval(left, names)?;
                let r_val = self.eval(right, names)?;
                let res = if let Type::Float(float_ty) = l_ty.deref_type() {
                    self.float_compare(*comparison, &l_val, &r_val, *float_ty)
                } else if let Type::Int(int_ty) = l_ty.deref_type() {
                    let shape = self.shape(*int_ty);
                    let lw = self.word(&l_val, *int_ty);
                    let rw = self.word(&r_val, *int_ty);
                    let ord = if shape.signed {
                        shape.number(lw).cmp(&shape.number(rw))
                    } else {
                        lw.cmp(&rw)
                    };
                    match comparison {
                        Comparison::Equal => ord.is_eq(),
                        Comparison::NotEqual => ord.is_ne(),
                        Comparison::Less => ord.is_lt(),
                        Comparison::LessEqual => ord.is_le(),
                        Comparison::Greater => ord.is_gt(),
                        Comparison::GreaterEqual => ord.is_ge(),
                    }
                } else {
                    match comparison {
                        Comparison::Equal => l_val == r_val,
                        Comparison::NotEqual => l_val != r_val,
                        _ => false,
                    }
                };
                Value::Bool(res)
            }
            Expr::And(left, right) => {
                let Value::Bool(l) = self.eval(left, names)? else {
                    return Ok(Value::Bool(false));
                };
                if !l {
                    Value::Bool(false)
                } else {
                    self.eval(right, names)?
                }
            }
            Expr::Or(left, right) => {
                let Value::Bool(l) = self.eval(left, names)? else {
                    return Ok(Value::Bool(false));
                };
                if l {
                    Value::Bool(true)
                } else {
                    self.eval(right, names)?
                }
            }
            Expr::Cond(choice, condition, chosen, other, _) => {
                let Value::Bool(holds) = self.eval(condition, names)? else {
                    return Err("the condition of a conditional is no bool".to_string());
                };
                // [E-Select] evaluates both branches, [E-Cond] the chosen one.
                if *choice == Choice::Select {
                    let chosen = self.eval(chosen, names)?;
                    let other = self.eval(other, names)?;
                    if holds { chosen } else { other }
                } else {
                    self.eval(if holds { chosen } else { other }, names)?
                }
            }
            Expr::Call(id, arguments, _) => {
                let mut vals = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    vals.push(self.eval(argument, names)?);
                }
                if self.frames.denies(&self.program.functions[*id].name) {
                    return Err("function frame refused".into());
                }
                self.eval(&self.program.functions[*id].body, &Names::Arguments(&vals))?
            }
        })
    }
}

/// Static layout for a `ControlBody` under `[R3]`, `[R4]` and `[R5]`.
struct Plan {
    /// [R3]: the bit of each atom that a selector or destruction/fault-release
    /// condition mentions, by site and alternative.
    bit: Vec<Vec<Option<usize>>>,
    bits: usize,
    /// The bits of the sites of each body. A new run of the body clears them.
    own: Vec<Vec<usize>>,
    /// [R4], [R5]: static availability selector `D(x) ∧ ¬M(x)` for each
    /// `(body_id, statement_pc, var_id)` after statement `pc`'s arguments
    /// have moved, used to decide resource release on fault unwind with zero
    /// runtime moved flags.
    avail_at: Vec<Vec<Vec<Option<Selector>>>>,
    /// The same formulas before each statement's arguments have moved: where
    /// a task that is ready stands when it is stopped ([E-Stop]).
    before_at: Vec<Vec<Vec<Option<Selector>>>>,
    /// For a `□` whose loop leaves a name of the bodies around it in another
    /// state than it found it, by body and position: the bit that says the
    /// loop ended there ([O6](b)).
    leave_bit: BTreeMap<(BodyId, usize), usize>,
    /// For a statement of the work of a boundary at which a name of the
    /// bodies around the boundary is in another state than the boundary
    /// found it, by body and position: the bit that says the work faulted
    /// there ([F5]).
    fault_bit: BTreeMap<(BodyId, usize), usize>,
    /// The statements at which the layout expects a fault.
    may_fault: BTreeSet<(BodyId, usize)>,
}

/// A statement at which a body ends: where it stands, and the names that
/// are moved there, after the statement's own arguments.
struct Point {
    body: BodyId,
    pc: usize,
    moved: Vec<Option<Selector>>,
}

/// A statement that an availability formula names: its body and position,
/// the site of the loop or the boundary that ends there, and the index of
/// its atom at that site, which follows the alternatives of the site.
pub(crate) type Mark = (BodyId, usize, SiteId, usize);

/// What the layout of a body takes from the bodies inside it.
struct Nest {
    /// Whether the unit holds a set of tasks: a fault of a member reaches
    /// the owner wherever it stands ([E-MemberFault]).
    tasks: bool,
    /// The `□` statements of the innermost loop around the body being laid
    /// out.
    leaves: Vec<Point>,
    /// The statements that may fault inside the work of the innermost
    /// boundary around the body being laid out, or inside no boundary.
    faults: Vec<Point>,
    leave_marks: Vec<Mark>,
    fault_marks: Vec<Mark>,
    /// Every statement that may fault.
    may_fault: BTreeSet<(BodyId, usize)>,
    /// The formulas of each body that has been laid out, by statement and
    /// by name.
    avail_at: Vec<Vec<Vec<Option<Selector>>>>,
    /// The formulas before each statement's arguments have moved.
    before_at: Vec<Vec<Vec<Option<Selector>>>>,
}

/// The layout of a unit, which the erased semantics and compiled code share
/// ([R3] to [R5]).
pub(crate) struct Layout {
    /// The availability `D(x) ∧ ¬M(x)` of each name at each statement of
    /// each body, after the statement's arguments have moved, and after the
    /// last statement. It covers the names of the bodies around the
    /// statement too, as the bodies inside left them.
    pub(crate) avail_at: Vec<Vec<Vec<Option<Selector>>>>,
    /// The availability of each name before each statement of each body,
    /// before its arguments have moved: where a task stands between two
    /// statements, as it does when it is ready ([E-Stop]).
    pub(crate) before_at: Vec<Vec<Vec<Option<Selector>>>>,
    /// The `□` statements that a formula names ([O6](b)).
    pub(crate) leaves: Vec<Mark>,
    /// The statements of the work of a boundary that a formula names
    /// ([F5]).
    pub(crate) faults: Vec<Mark>,
    /// Every statement at which a fault may occur or arrive.
    pub(crate) may_fault: BTreeSet<(BodyId, usize)>,
}

/// Whether a fault may occur at a statement with this command, or reach it
/// there ([F1]): `fault`, `escalate`, an operation of a control that permits
/// `faults`, and the supervision of a boundary that lets a fault out.
fn may_fault(program: &Program, command: &Command, tasks: bool) -> bool {
    if tasks {
        return true;
    }
    match command {
        Command::Fault { .. } | Command::Escalate => true,
        Command::Supervise { boundary, .. } => program.boundaries[*boundary].may_fault,
        Command::Capture { operation, .. }
        | Command::Decide {
            op_kind: operation, ..
        } => match operation {
            Operation::Parameter { .. } => closed_away(),
            Operation::Control(control)
            | Operation::AwaitControl(control)
            | Operation::RunControl(control)
            | Operation::AwaitNext(_, control) => program.controls[*control].faults,
            Operation::Builtin { .. }
            | Operation::Outcome(_)
            | Operation::Variant { .. }
            | Operation::AwaitTake { .. } => false,
        },
        // A fault of the host, or of a member that `next` waits for, is
        // pending at the form ([E-First], [E-MemberFault]).
        Command::First { operands, .. } => operands.iter().any(|operand| match operand.op_kind {
            Operation::AwaitControl(control) | Operation::AwaitNext(_, control) => {
                program.controls[control].faults
            }
            _ => false,
        }),
        _ => false,
    }
}

/// The names that are moved after a body that ended at one of `points`: as
/// the point left them whose atom the history has. The atoms of the points
/// follow the `first` alternatives of `site`.
fn moved_at_one_of(points: &[Point], var: VarId, site: SiteId, first: usize) -> Option<Selector> {
    let mut after = None;
    for (index, point) in points.iter().enumerate() {
        let mark = Selector::Atom(site, first + index);
        match &point.moved[var] {
            None => {}
            Some(Selector::Top) => after = sel_or(after, mark),
            Some(inside) => {
                after = sel_or(
                    after,
                    Selector::And(Box::new(mark), Box::new(inside.clone())),
                );
            }
        }
    }
    after
}

fn sel_or(a: Option<Selector>, b: Selector) -> Option<Selector> {
    match a {
        None => Some(b),
        Some(Selector::Top) => Some(Selector::Top),
        Some(prev) => {
            if matches!(b, Selector::Top) {
                Some(Selector::Top)
            } else {
                Some(Selector::Or(Box::new(prev), Box::new(b)))
            }
        }
    }
}

fn sel_and_not(a: Option<Selector>, b: &Selector) -> Option<Selector> {
    let prev = a?;
    if matches!(b, Selector::Top) {
        None
    } else {
        Some(Selector::And(
            Box::new(prev),
            Box::new(Selector::Not(Box::new(b.clone()))),
        ))
    }
}

fn collect_consumed_vars(
    program: &Program,
    body: &ControlBody,
    expr: &Expr,
    consumed: bool,
    out: &mut Vec<VarId>,
) {
    match expr {
        Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
        Expr::Var(VarRef::Local(id), expr_ty) => {
            if consumed {
                match &body.vars[*id].ty {
                    Type::Ref(BorrowMode::Exclusive, _) => {
                        if matches!(expr_ty, Type::Ref(BorrowMode::Exclusive, _)) {
                            out.push(*id);
                        }
                    }
                    Type::Ref(BorrowMode::Shared, _) => {}
                    other if program.kind(other) != Kind::Copy => {
                        out.push(*id);
                    }
                    _ => {}
                }
            }
        }
        // `cell(e)` and `contents(e)` consume their operand ([E-Cell]).
        Expr::Move(inner, _)
        | Expr::Box(inner, _)
        | Expr::Cell(inner, _)
        | Expr::Contents(inner, _) => collect_consumed_vars(program, body, inner, true, out),
        Expr::Unbox(inner, _) => collect_consumed_vars(program, body, inner, consumed, out),
        Expr::Struct(_, fields, _) | Expr::Variant(_, _, fields, _) | Expr::Vector(fields, _) => {
            for f in fields {
                collect_consumed_vars(program, body, f, true, out);
            }
        }
        Expr::TextJoin(parts) => {
            for part in parts {
                collect_consumed_vars(program, body, part, false, out);
            }
        }
        Expr::Field(base, _, _, _)
        | Expr::Len(base)
        | Expr::Clone(base, _)
        | Expr::Trim(base)
        | Expr::Not(base)
        | Expr::Negate(base, _)
        | Expr::Convert(base, _)
        | Expr::FloatNegate(base, _)
        | Expr::ToFloat(base, _) => {
            collect_consumed_vars(program, body, base, false, out);
        }
        Expr::Index(base, idx, _)
        | Expr::Arithmetic(_, base, idx, _)
        | Expr::FloatArithmetic(_, base, idx, _)
        | Expr::Total(_, _, base, idx, _)
        | Expr::Compare(_, base, idx)
        | Expr::And(base, idx)
        | Expr::ScalarBoundary(base, idx)
        | Expr::Or(base, idx) => {
            collect_consumed_vars(program, body, base, false, out);
            collect_consumed_vars(program, body, idx, false, out);
        }
        // [C1]: a branch moves no name, so a conditional consumes none.
        Expr::Cond(_, condition, chosen, other, _) => {
            collect_consumed_vars(program, body, condition, false, out);
            collect_consumed_vars(program, body, chosen, consumed, out);
            collect_consumed_vars(program, body, other, consumed, out);
        }
        Expr::Call(_, args, _) => {
            for a in args {
                collect_consumed_vars(program, body, a, false, out);
            }
        }
        Expr::Borrow(_, place, _) => {
            for step in &place.steps {
                match step {
                    PlaceStep::Index(idx, _) => {
                        collect_consumed_vars(program, body, idx, false, out)
                    }
                    PlaceStep::Range(from, to, _) => {
                        collect_consumed_vars(program, body, from, false, out);
                        collect_consumed_vars(program, body, to, false, out);
                    }
                    PlaceStep::Field(..)
                    | PlaceStep::Unbox(_)
                    | PlaceStep::Bytes
                    | PlaceStep::Open(_) => {}
                }
            }
        }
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
    }
}

fn mention(selector: &Selector, plan: &mut Plan) {
    match selector {
        Selector::Top => {}
        Selector::Atom(site, alternative) => {
            if plan.bit[*site].len() <= *alternative {
                plan.bit[*site].resize(*alternative + 1, None);
            }
            if plan.bit[*site][*alternative].is_none() {
                plan.bit[*site][*alternative] = Some(plan.bits);
                plan.bits += 1;
            }
        }
        Selector::Not(inner) => mention(inner, plan),
        Selector::And(left, right) | Selector::Or(left, right) => {
            mention(left, plan);
            mention(right, plan);
        }
    }
}

fn compute_body_availability(
    program: &Program,
    body: &ControlBody,
    body_id: BodyId,
    param_count: usize,
    mut defined: Vec<Option<Selector>>,
    mut moved: Vec<Option<Selector>>,
    nest: &mut Nest,
) -> (Vec<Option<Selector>>, Vec<Option<Selector>>) {
    if body_id == 0 {
        for slot in defined.iter_mut().take(param_count.min(body.vars.len())) {
            *slot = Some(Selector::Top);
        }
    } else if let Some(head) = &body.bodies[body_id].head {
        for &p in &head.parameters {
            defined[p] = Some(Selector::Top);
            moved[p] = None;
        }
    }

    let stmts = &body.bodies[body_id].statements;
    let mut body_avail = Vec::with_capacity(stmts.len());
    let mut body_before = Vec::with_capacity(stmts.len() + 1);

    for (pc, stmt) in stmts.iter().enumerate() {
        body_before.push(availability(&defined, &moved));
        let g = &stmt.selector;
        // 1. Move variables consumed by `stmt.command`'s arguments.
        let mut consumed = Vec::new();
        match &stmt.command {
            Command::Bind { value, .. }
            | Command::Unpack { value, .. }
            | Command::Assign { value, .. }
            | Command::AssignPlace { value, .. } => {
                collect_consumed_vars(program, body, value, true, &mut consumed);
            }
            Command::Capture {
                operation,
                arguments,
                ..
            }
            | Command::Decide {
                op_kind: operation,
                arguments,
                ..
            } => match operation {
                Operation::Parameter { .. } => closed_away(),
                Operation::Control(cid)
                | Operation::AwaitControl(cid)
                | Operation::RunControl(cid) => {
                    let callee = &program.controls[*cid];
                    for (arg, param) in arguments.iter().zip(&callee.parameters) {
                        let is_val = !matches!(param.ty, Type::Ref(_, _)) && !arg.lends();
                        collect_consumed_vars(program, body, arg, is_val, &mut consumed);
                    }
                }
                Operation::AwaitNext(_, _) => {}
                // The operand of `take` is a borrow ([E-Take]).
                Operation::AwaitTake { .. } => {
                    for arg in arguments {
                        collect_consumed_vars(program, body, arg, false, &mut consumed);
                    }
                }
                Operation::Builtin { op, .. } => {
                    for (i, arg) in arguments.iter().enumerate() {
                        let is_val = op.consumes(i);
                        collect_consumed_vars(program, body, arg, is_val, &mut consumed);
                    }
                }
                Operation::Outcome(_) => {
                    for arg in arguments {
                        collect_consumed_vars(program, body, arg, true, &mut consumed);
                    }
                }
                Operation::Variant { borrow, .. } => {
                    let is_val = borrow.is_none();
                    for arg in arguments {
                        collect_consumed_vars(program, body, arg, is_val, &mut consumed);
                    }
                }
            },
            Command::Loop { initial, .. }
            | Command::Supervise {
                arguments: initial, ..
            }
            | Command::Again {
                arguments: initial, ..
            }
            | Command::Leave {
                payload: initial, ..
            }
            | Command::Exit {
                payload: initial, ..
            } => {
                for arg in initial {
                    collect_consumed_vars(program, body, arg, true, &mut consumed);
                }
            }
            Command::Boundary { captures, .. } => {
                for &cvar in captures {
                    if program.kind(&body.vars[cvar].ty) != Kind::Copy {
                        consumed.push(cvar);
                    }
                }
            }
            Command::Spawn {
                control, arguments, ..
            } => {
                let callee = &program.controls[*control];
                for (arg, param) in arguments.iter().zip(&callee.parameters) {
                    let is_val = !matches!(param.ty, Type::Ref(_, _)) && !arg.lends();
                    collect_consumed_vars(program, body, arg, is_val, &mut consumed);
                }
            }
            // The fault takes its message ([E-Fault]).
            Command::Fault { message, .. } => {
                collect_consumed_vars(program, body, message, true, &mut consumed);
            }
            // The operations of the host take what they are given by value,
            // whichever operand completes ([E-First]); `take` is given a
            // borrow, and `next` the name of its set.
            Command::First { operands, .. } => {
                for operand in operands {
                    match operand.op_kind {
                        Operation::AwaitControl(cid) => {
                            let callee = &program.controls[cid];
                            for (arg, param) in operand.arguments.iter().zip(&callee.parameters) {
                                let is_val = !matches!(param.ty, Type::Ref(_, _)) && !arg.lends();
                                collect_consumed_vars(program, body, arg, is_val, &mut consumed);
                            }
                        }
                        _ => {
                            for arg in &operand.arguments {
                                collect_consumed_vars(program, body, arg, false, &mut consumed);
                            }
                        }
                    }
                }
            }
            Command::Cancel { .. }
            | Command::Oblige(_)
            | Command::Test { .. }
            | Command::Impossible
            | Command::Terminate(_)
            | Command::Escalate
            | Command::Recover { .. } => {}
        }
        for var in consumed {
            moved[var] = sel_or(moved[var].take(), g.clone());
        }
        if matches!(stmt.command, Command::Leave { .. }) {
            nest.leaves.push(Point {
                body: body_id,
                pc,
                moved: moved.clone(),
            });
        }
        if may_fault(program, &stmt.command, nest.tasks) {
            nest.may_fault.insert((body_id, pc));
            nest.faults.push(Point {
                body: body_id,
                pc,
                moved: moved.clone(),
            });
        }

        // 2. Record availability `D(x) ∧ ¬M(x)` at this statement (after args moved).
        body_avail.push(availability(&defined, &moved));

        // 3. Apply post-command bindings / assignments / nested bodies.
        match &stmt.command {
            Command::Bind { var, .. } | Command::Capture { var, .. } => {
                defined[*var] = sel_or(defined[*var].take(), g.clone());
            }
            Command::Unpack { vars, .. } => {
                for &var in vars {
                    defined[var] = sel_or(defined[var].take(), g.clone());
                }
            }
            Command::Assign { var, .. } => {
                moved[*var] = sel_and_not(moved[*var].take(), g);
            }
            Command::Decide {
                site,
                op_kind,
                arms,
                ..
            } => {
                for (pos, arm) in arms.iter().enumerate() {
                    let atom = Selector::Atom(*site, pos);
                    for &var in &arm.vars {
                        defined[var] = sel_or(defined[var].take(), atom.clone());
                    }
                    if let Operation::AwaitNext(set_var, prod_id) = op_kind
                        && arm.alternative == program.controls[*prod_id].contract.len()
                    {
                        moved[*set_var] = sel_or(moved[*set_var].take(), atom);
                    }
                }
            }
            // Each operand is a site of its own ([E-First]).
            Command::First { operands, .. } => {
                for operand in operands {
                    for (pos, arm) in operand.arms.iter().enumerate() {
                        let atom = Selector::Atom(operand.site, pos);
                        for &var in &arm.vars {
                            defined[var] = sel_or(defined[var].take(), atom.clone());
                        }
                        if let Operation::AwaitNext(set_var, prod_id) = operand.op_kind
                            && arm.alternative == program.controls[prod_id].contract.len()
                        {
                            moved[set_var] = sel_or(moved[set_var].take(), atom);
                        }
                    }
                }
            }
            Command::Loop {
                site,
                body: inner,
                arms,
                ..
            } => {
                let around = std::mem::take(&mut nest.leaves);
                let _ = compute_body_availability(
                    program,
                    body,
                    *inner,
                    param_count,
                    defined.clone(),
                    moved.clone(),
                    nest,
                );
                let leaves = std::mem::replace(&mut nest.leaves, around);
                // [O6](b): after the loop a name of the bodies around it is
                // as the `□` that ended the loop left it. Which one that was
                // is a bit of the history; where every `□` leaves the name
                // as the loop found it, none is asked. On a history on which
                // the loop did not run no `□` ended it, and the name is as
                // it was before.
                for var in 0..body.vars.len() {
                    if defined[var].is_none()
                        || leaves.iter().all(|leave| leave.moved[var] == moved[var])
                    {
                        continue;
                    }
                    let ended = moved_at_one_of(&leaves, var, *site, arms.len());
                    let ran = (0..leaves.len())
                        .map(|index| Selector::Atom(*site, arms.len() + index))
                        .reduce(|left, right| Selector::Or(Box::new(left), Box::new(right)));
                    moved[var] = match (moved[var].take(), ran) {
                        (Some(before), Some(ran)) => sel_or(
                            ended,
                            Selector::And(Box::new(Selector::Not(Box::new(ran))), Box::new(before)),
                        ),
                        _ => ended,
                    };
                }
                for (index, leave) in leaves.iter().enumerate() {
                    nest.leave_marks
                        .push((leave.body, leave.pc, *site, arms.len() + index));
                }
                for (pos, arm_vars) in arms.iter().enumerate() {
                    let atom = Selector::Atom(*site, pos);
                    for &var in arm_vars {
                        defined[var] = sel_or(defined[var].take(), atom.clone());
                    }
                }
            }
            Command::Boundary {
                site,
                body: b1,
                contingency_vars,
                message_var,
                contingency: b2,
                ..
            } => {
                // A `□` in the work is one of the loop around the boundary,
                // and a fault in it is the boundary's.
                let faults_around = std::mem::take(&mut nest.faults);
                let (_, after) = compute_body_availability(
                    program,
                    body,
                    *b1,
                    param_count,
                    defined.clone(),
                    moved.clone(),
                    nest,
                );
                let points = std::mem::replace(&mut nest.faults, faults_around);
                // [F5]: the contingency finds a name of the bodies around
                // the boundary as it was at the statement of the work that
                // faulted. Which one that was is a bit of the history;
                // where every such statement has the name as the boundary
                // found it, none is asked.
                let first = body.sites[*site].alternatives.len();
                let mut b2_def = defined.clone();
                let mut b2_mov = moved.clone();
                for var in 0..body.vars.len() {
                    if defined[var].is_none()
                        || points.iter().all(|point| point.moved[var] == moved[var])
                    {
                        continue;
                    }
                    b2_mov[var] = moved_at_one_of(&points, var, *site, first);
                }
                for (index, point) in points.iter().enumerate() {
                    nest.fault_marks
                        .push((point.body, point.pc, *site, first + index));
                }
                for &cv in contingency_vars {
                    b2_def[cv] = Some(Selector::Top);
                    b2_mov[cv] = None;
                }
                if let Some(mv) = message_var {
                    b2_def[*mv] = Some(Selector::Top);
                    b2_mov[*mv] = None;
                }
                // The histories that fall off the end of the work go on
                // after the boundary: a name of the bodies around it is as
                // the work left it ([E-Boundary]). They are the histories
                // that have the alternative of the site; on one on which
                // the boundary did not run, the name is as it was before.
                let done = Selector::Atom(*site, 0);
                for var in 0..body.vars.len() {
                    if defined[var].is_none() || after[var] == moved[var] {
                        continue;
                    }
                    let left = match &after[var] {
                        None => None,
                        Some(Selector::Top) => Some(done.clone()),
                        Some(inside) => Some(Selector::And(
                            Box::new(done.clone()),
                            Box::new(inside.clone()),
                        )),
                    };
                    moved[var] = match moved[var].take() {
                        None => left,
                        Some(before) => sel_or(
                            left,
                            Selector::And(
                                Box::new(Selector::Not(Box::new(done.clone()))),
                                Box::new(before),
                            ),
                        ),
                    };
                }
                // The contingency leaves no loop ([E-Contingency]); a
                // fault in it is one of the boundary around this one.
                let around = std::mem::take(&mut nest.leaves);
                let _ = compute_body_availability(
                    program,
                    body,
                    *b2,
                    param_count,
                    b2_def,
                    b2_mov,
                    nest,
                );
                nest.leaves = around;
            }
            _ => {}
        }
    }

    // Also record post-end availability at index `stmts.len()` after the last
    // statement's binders/assignments take effect (`[R4]`).
    let end_snap = availability(&defined, &moved);
    body_before.push(end_snap.clone());
    body_avail.push(end_snap);

    nest.avail_at[body_id] = body_avail;
    nest.before_at[body_id] = body_before;
    (defined, moved)
}

/// The formula `D(x) ∧ ¬M(x)` of each name, from where it is defined and
/// where it is moved.
fn availability(defined: &[Option<Selector>], moved: &[Option<Selector>]) -> Vec<Option<Selector>> {
    defined
        .iter()
        .zip(moved)
        .map(|(d, m)| {
            let d = d.as_ref()?;
            match m {
                None => Some(d.clone()),
                Some(Selector::Top) => None,
                Some(m) => Some(Selector::And(
                    Box::new(d.clone()),
                    Box::new(Selector::Not(Box::new(m.clone()))),
                )),
            }
        })
        .collect()
}

/// Lays a unit out: its first `param_count` names are its parameters.
pub(crate) fn layout(program: &Program, body: &ControlBody, param_count: usize) -> Layout {
    let defined = vec![None; body.vars.len()];
    let moved = vec![None; body.vars.len()];
    let mut nest = Nest {
        tasks: body
            .vars
            .iter()
            .any(|var| matches!(var.ty, Type::Tasks(_, _))),
        leaves: Vec::new(),
        faults: Vec::new(),
        leave_marks: Vec::new(),
        fault_marks: Vec::new(),
        may_fault: BTreeSet::new(),
        avail_at: vec![Vec::new(); body.bodies.len()],
        before_at: vec![Vec::new(); body.bodies.len()],
    };
    let _ = compute_body_availability(program, body, 0, param_count, defined, moved, &mut nest);
    Layout {
        avail_at: nest.avail_at,
        before_at: nest.before_at,
        leaves: nest.leave_marks,
        faults: nest.fault_marks,
        may_fault: nest.may_fault,
    }
}

fn plan(program: &Program, body: &ControlBody, param_count: usize) -> Plan {
    let mut plan = Plan {
        bit: body
            .sites
            .iter()
            .map(|site| vec![None; site.alternatives.len()])
            .collect(),
        bits: 0,
        own: vec![Vec::new(); body.bodies.len()],
        avail_at: vec![Vec::new(); body.bodies.len()],
        before_at: vec![Vec::new(); body.bodies.len()],
        leave_bit: BTreeMap::new(),
        fault_bit: BTreeMap::new(),
        may_fault: BTreeSet::new(),
    };
    let laid = layout(program, body, param_count);
    plan.avail_at = laid.avail_at;
    plan.before_at = laid.before_at;
    plan.may_fault = laid.may_fault;

    for inner in &body.bodies {
        for statement in &inner.statements {
            mention(&statement.selector, &mut plan);
        }
    }
    // [R3]: also allocate bits for any atom mentioned in a destruction /
    // fault-release availability formula of a variable that can hold a
    // resource, or a future, which leaves its link where it is destroyed.
    let mut avail_selectors = Vec::new();
    for body_snaps in &plan.avail_at {
        for snap in body_snaps {
            for (var_id, sel) in snap.iter().enumerate() {
                if released(program, &body.vars[var_id].ty)
                    && let Some(s) = sel
                {
                    avail_selectors.push(s.clone());
                }
            }
        }
    }
    for s in &avail_selectors {
        mention(s, &mut plan);
    }
    for (leave_body, pc, site, index) in laid.leaves {
        if let Some(Some(bit)) = plan.bit[site].get(index) {
            plan.leave_bit.insert((leave_body, pc), *bit);
        }
    }
    for (fault_body, pc, site, index) in laid.faults {
        if let Some(Some(bit)) = plan.bit[site].get(index) {
            plan.fault_bit.insert((fault_body, pc), *bit);
        }
    }
    for (site, bits) in body.sites.iter().zip(&plan.bit) {
        plan.own[site.body].extend(bits.iter().flatten());
    }
    plan
}

/// Whether the end of a name of the type `ty` does something that a run
/// shows: it holds an obligation that a fault releases or a task set whose
/// members are stopped ([R5]), or a future, which leaves its link ([R4],
/// [T2]). The formulas of such a name have their bits ([R3]).
fn released(program: &Program, ty: &Type) -> bool {
    program.holds_obligation(ty) || matches!(ty, Type::Tasks(_, _)) || program.owns_future(ty)
}

fn selects(selector: &Selector, plan: &Plan, bits: &[bool]) -> bool {
    match selector {
        Selector::Top => true,
        Selector::Atom(site, alternative) => plan.bit[*site]
            .get(*alternative)
            .copied()
            .flatten()
            .is_some_and(|bit| bits[bit]),
        Selector::Not(inner) => !selects(inner, plan, bits),
        Selector::And(left, right) => selects(left, plan, bits) && selects(right, plan, bits),
        Selector::Or(left, right) => selects(left, plan, bits) || selects(right, plan, bits),
    }
}

#[derive(Clone, Debug)]
enum FrameKind {
    Normal,
    Loop,
    LexicalBoundary {
        site: SiteId,
        parent_body: BodyId,
        parent_pc: usize,
        captures: Vec<Value>,
        contingency_body: BodyId,
        contingency_vars: Vec<VarId>,
        message_var: Option<VarId>,
    },
    LexicalContingency {
        parent_body: BodyId,
        parent_pc: usize,
        fault_message: String,
    },
}

#[derive(Clone, Debug)]
struct BodyFrame {
    body: BodyId,
    kind: FrameKind,
}

#[derive(Clone, Debug)]
enum ActKind {
    Control(ControlId),
    Boundary {
        id: BoundaryId,
        in_contingency: Option<String>,
    },
}

/// One call of a control or named boundary.
struct Activation {
    id: ScopeId,
    kind: ActKind,
    slots: Vec<Value>,
    bits: Vec<bool>,
    positions: Vec<usize>,
    frames: Vec<BodyFrame>,
}

struct TaskSet {
    owner_task: usize,
    owner_act_id: ScopeId,
    members: Vec<usize>,
    done_queue: VecDeque<usize>,
}

/// [E-Extern]: a borrow in the payload of a host names a place within one
/// of the arguments (`Value::within`); this is the borrow of that place.
fn lend(
    arguments: &[Value],
    value: Value,
    read: &dyn Fn(&RuntimePlace) -> Result<Value, String>,
) -> Result<Value, String> {
    match value {
        Value::Ref { mode, place, .. } if place.scope == HOST_SCOPE => {
            let (_, lent, _) = through_stored_borrows(read, lent_within(arguments, &place)?);
            Ok(Value::Ref {
                mode,
                place: lent,
                tag: 0,
            })
        }
        Value::Struct { ty, name, fields } => Ok(Value::Struct {
            ty,
            name,
            fields: fields
                .into_iter()
                .map(|field| lend(arguments, field, read))
                .collect::<Result<_, _>>()?,
        }),
        other => Ok(other),
    }
}

enum HostStep {
    Returned(usize, Vec<Value>),
    Fault(String),
    Failed(String),
}

enum TaskState {
    HostFault(String),
    Ready,
    WaitingHost {
        callee: ControlId,
        /// The arguments as they were passed, with their borrows.
        arguments: Vec<Value>,
        concrete_args: Vec<Value>,
    },
    WaitingNext {
        set_id: TaskSetId,
        prod_id: ControlId,
    },
    WaitingRun,
    /// At `await take(o)`: the task waits for the link while it is open
    /// and the task is not cancelled ([E-Take]); `place` is where the
    /// future is.
    WaitingTake {
        link: LinkId,
        place: RuntimePlace,
    },
    /// At `await first`: the task waits for the first of its operands, the
    /// operations of the host among them started ([E-First]).
    WaitingFirst {
        parts: Vec<FirstPart>,
    },
    /// The `await first` of the task is ready; when the task has the turn
    /// it reads the futures of its `take` operands again, and then `then`
    /// says what completes.
    FirstReady {
        parts: Vec<FirstPart>,
        then: FirstThen,
    },
    Done {
        alternative: usize,
        payload: Vec<Value>,
    },
    Stopped,
}

/// What an operand of `await first` waits for ([E-First]).
enum FirstPart {
    /// An operation of the host, started where the task waits.
    Host {
        callee: ControlId,
        arguments: Vec<Value>,
        concrete_args: Vec<Value>,
    },
    /// An operation of the host that completed or was withdrawn, or that
    /// the host was not asked for.
    Withdrawn,
    /// `take` of the future at `place`, whose link is `link`.
    Take { link: LinkId, place: RuntimePlace },
    /// `next` of a task set.
    Next {
        set_id: TaskSetId,
        prod_id: ControlId,
    },
}

/// What completes when a ready `await first` has the turn ([E-First]).
enum FirstThen {
    /// The host completed an operation, whose site has its alternative.
    Completed,
    /// The host completed an operation with a fault, pending at the await.
    Fault(String),
    /// The first complete operand in written order, or else `cancelled`.
    Select,
}

/// The state of a link (core, section 6.12); one whose second end has gone
/// has none.
#[derive(Clone, Debug)]
enum Link {
    Open,
    Full(Value),
    Spent,
    Gone,
}

struct Task {
    stack: Vec<Activation>,
    state: TaskState,
    member_of: Option<TaskSetId>,
    cancelled: bool,
}

struct TaskRun {
    root_task: usize,
    caller_task: Option<usize>,
    tasks: Vec<usize>,
}

struct Machine<'a> {
    program: &'a Program,
    config: &'a Config,
    arith: Arith<'a>,
    control_plans: &'a [Option<Plan>],
    boundary_plans: &'a [(Plan, Plan)],
    host: &'a mut dyn Host,
    /// Synthetic entry slots (`ScopeId = 0`) for entry arguments passed by borrow or view.
    entry_slots: Vec<Value>,
    next_act_id: ScopeId,
    stack: Vec<Activation>,
    tasks: Vec<Task>,
    task_sets: Vec<TaskSet>,
    /// The state of each link by its number, and `None` for one that is no
    /// more. An expression that reads a temporary destroys it, and the
    /// futures in it leave their links, so the evaluation of an expression
    /// changes this and nothing else of the machine.
    links: RefCell<Vec<Option<Link>>>,
    /// What erased code has no behavior for, met where a link was used:
    /// the run ends `undefined` at the step that set it.
    undefined: RefCell<Option<String>>,
    runs: Vec<TaskRun>,
    current_task: usize,
    has_turn: bool,
    turns_taken: u64,
    /// Set by the step that ended the execution `exhausted` ([R7]).
    exhausted: bool,
    trace: Vec<Event>,
}

impl<'a> Machine<'a> {
    fn top(&mut self) -> &mut Activation {
        self.stack.last_mut().expect("an activation")
    }

    fn alloc_act_id(&mut self) -> ScopeId {
        let id = self.next_act_id;
        self.next_act_id += 1;
        id
    }

    fn current_body(&self) -> BodyId {
        self.stack
            .last()
            .expect("an activation")
            .frames
            .last()
            .expect("a frame")
            .body
    }

    fn laid_out(&self) -> (&'a ControlBody, &'a Plan) {
        let act = self.stack.last().expect("an activation");
        match &act.kind {
            ActKind::Control(cid) => (
                self.program.controls[*cid]
                    .body
                    .as_ref()
                    .expect("a defined control"),
                self.control_plans[*cid].as_ref().expect("a plan"),
            ),
            ActKind::Boundary { id, in_contingency } => {
                if in_contingency.is_some() {
                    (
                        &self.program.boundaries[*id].contingency,
                        &self.boundary_plans[*id].1,
                    )
                } else {
                    (
                        &self.program.boundaries[*id].body,
                        &self.boundary_plans[*id].0,
                    )
                }
            }
        }
    }

    fn make_control_activation(
        &mut self,
        control: ControlId,
        arguments: &[Value],
    ) -> Result<Activation, String> {
        if self
            .arith
            .frames
            .denies(&self.program.controls[control].name)
        {
            return Err("control frame refused".into());
        }
        let body = self.program.controls[control]
            .body
            .as_ref()
            .expect("a defined control");
        let plan = self.control_plans[control].as_ref().expect("a plan");
        let mut slots = vec![Value::Int(Int::zero()); body.vars.len()];
        slots[..arguments.len()].clone_from_slice(arguments);
        let id = self.alloc_act_id();
        Ok(Activation {
            id,
            kind: ActKind::Control(control),
            slots,
            bits: vec![false; plan.bits],
            positions: vec![0; body.bodies.len()],
            frames: vec![BodyFrame {
                body: 0,
                kind: FrameKind::Normal,
            }],
        })
    }

    fn push_control(&mut self, control: ControlId, arguments: &[Value]) -> Result<(), String> {
        if self.stack.try_reserve(1).is_err() {
            return self.exhaust();
        }
        let act = self.make_control_activation(control, arguments)?;
        self.stack.push(act);
        Ok(())
    }

    fn park_current(&mut self, state: TaskState) {
        let tid = self.current_task;
        self.tasks[tid].stack = std::mem::take(&mut self.stack);
        self.tasks[tid].state = state;
        self.has_turn = false;
    }

    fn activate_task(&mut self, tid: usize) {
        self.current_task = tid;
        self.stack = std::mem::take(&mut self.tasks[tid].stack);
        self.tasks[tid].state = TaskState::Ready;
        self.has_turn = true;
    }

    /// Whether `tid` is cancelled directly or through an owning task / `run` caller ([E-Cancel]).
    fn is_task_cancelled(&self, mut tid: usize) -> bool {
        loop {
            if self.tasks[tid].cancelled {
                return true;
            }
            if let Some(set_id) = self.tasks[tid].member_of {
                tid = self.task_sets[set_id as usize].owner_task;
                continue;
            }
            if let Some(caller) = self
                .runs
                .iter()
                .find(|r| r.root_task == tid)
                .and_then(|r| r.caller_task)
            {
                tid = caller;
                continue;
            }
            return false;
        }
    }

    fn wrap_entry_arg(&mut self, value: Value, ty: &Type) -> Value {
        match ty {
            Type::Ref(mode, _) => {
                let idx = self.entry_slots.len();
                self.entry_slots.push(value);
                Value::Ref {
                    mode: *mode,
                    place: RuntimePlace::root(0, idx),
                    tag: 0,
                }
            }
            Type::Struct(sid, _) if self.program.structs[*sid].is_view => {
                let Value::Struct { ty, name, fields } = value else {
                    return value;
                };
                let fdefs: Vec<Type> = self.program.structs[*sid]
                    .fields
                    .iter()
                    .map(|f| f.ty.clone())
                    .collect();
                let wrapped = fields
                    .into_iter()
                    .zip(&fdefs)
                    .map(|(fv, ft)| self.wrap_entry_arg(fv, ft))
                    .collect();
                Value::Struct {
                    ty,
                    name,
                    fields: wrapped,
                }
            }
            _ => value,
        }
    }

    fn slot_ref(&self, scope: ScopeId, var: VarId) -> Result<&Value, String> {
        if scope == 0 {
            return self
                .entry_slots
                .get(var)
                .ok_or_else(|| "dangling entry slot".to_string());
        }
        for act in self.stack.iter().rev() {
            if act.id == scope {
                return act
                    .slots
                    .get(var)
                    .ok_or_else(|| "invalid slot index".to_string());
            }
        }
        for task in &self.tasks {
            for act in task.stack.iter().rev() {
                if act.id == scope {
                    return act
                        .slots
                        .get(var)
                        .ok_or_else(|| "invalid slot index".to_string());
                }
            }
        }
        Err("dangling borrow to ended scope".to_string())
    }

    fn slot_mut(&mut self, scope: ScopeId, var: VarId) -> Result<&mut Value, String> {
        if scope == 0 {
            return self
                .entry_slots
                .get_mut(var)
                .ok_or_else(|| "dangling entry slot".to_string());
        }
        for act in self.stack.iter_mut().rev() {
            if act.id == scope {
                return act
                    .slots
                    .get_mut(var)
                    .ok_or_else(|| "invalid slot index".to_string());
            }
        }
        for task in &mut self.tasks {
            for act in task.stack.iter_mut().rev() {
                if act.id == scope {
                    return act
                        .slots
                        .get_mut(var)
                        .ok_or_else(|| "invalid slot index".to_string());
                }
            }
        }
        Err("dangling borrow to ended scope".to_string())
    }

    fn read_place(&self, place: &RuntimePlace) -> Result<Value, String> {
        let mut current = self.slot_ref(place.scope, place.var)?.clone();
        for step in &place.steps {
            match step {
                RuntimeStep::Field(fidx) => {
                    let Value::Struct { mut fields, .. } = current else {
                        return Err("field access on non-struct".to_string());
                    };
                    current = fields.swap_remove(*fidx);
                }
                RuntimeStep::Index(idx) => {
                    // An element of a text is its byte there ([E-Bytes]).
                    let Value::Vector(mut items) = encoded(current) else {
                        return Err("index on non-vector".to_string());
                    };
                    if *idx >= items.len() {
                        return Err("out-of-bounds index".to_string());
                    }
                    current = items.swap_remove(*idx);
                }
                RuntimeStep::VariantField(cidx, fidx) => {
                    let Value::Variant {
                        constructor,
                        mut fields,
                        ..
                    } = current
                    else {
                        return Err("variant field access on non-variant".to_string());
                    };
                    if constructor != *cidx || *fidx >= fields.len() {
                        return Err("variant constructor mismatch".to_string());
                    }
                    current = fields.swap_remove(*fidx);
                }
                RuntimeStep::MapValue(key) => {
                    let Value::Map(mut entries) = current else {
                        return Err("map lookup on non-map".to_string());
                    };
                    let Some(v) = entries.remove(key) else {
                        return Err("dangling map value borrow".to_string());
                    };
                    current = v;
                }
                RuntimeStep::MapKey(key) => {
                    let Value::Map(entries) = current else {
                        return Err("map key access on non-map".to_string());
                    };
                    if !entries.contains_key(key) {
                        return Err("dangling map key borrow".to_string());
                    }
                    current = key.clone();
                }
                RuntimeStep::Range(from, to) => {
                    if place.reading == Reading::Bytes {
                        current = encoded(current);
                    }
                    current = match current {
                        Value::Vector(mut items) if from <= to && *to <= items.len() => {
                            items.truncate(*to);
                            Value::Vector(items.split_off(*from))
                        }
                        Value::String(s) => Value::String(
                            s.get(*from..*to).ok_or("dangling text slice")?.to_owned(),
                        ),
                        _ => return Err("dangling slice".to_string()),
                    };
                }
                // A cell is the value it holds ([E-Cell]).
                RuntimeStep::Contents => {}
            }
        }
        match place.reading {
            Reading::Stored => Ok(current),
            Reading::Bytes => Ok(encoded(current)),
            Reading::Text => decoded(&current),
        }
    }

    fn write_place(&mut self, place: &RuntimePlace, new_val: Value) -> Result<(), String> {
        if place.steps.is_empty() {
            *self.slot_mut(place.scope, place.var)? = new_val;
            return Ok(());
        }
        let mut root_val = self.slot_ref(place.scope, place.var)?.clone();
        update_nested_erased(&mut root_val, &place.steps, new_val)?;
        *self.slot_mut(place.scope, place.var)? = root_val;
        Ok(())
    }

    /// [E-Extern]: what the host leaves behind an argument lent
    /// exclusively is written there. The oracle tells a write that the
    /// host may not make; here each is made as it is given.
    fn host_writes(
        &mut self,
        callee: ControlId,
        arguments: &[Value],
        writes: &[(usize, Value)],
    ) -> Result<(), String> {
        let program = self.program;
        for (position, value) in writes {
            let Some(Type::Ref(_, referent)) = program.controls[callee]
                .parameters
                .get(*position)
                .map(|p| &p.ty)
            else {
                return Err("a host wrote behind an argument that is no borrow".to_string());
            };
            if program.kind(referent) == Kind::Must {
                continue;
            }
            let Some(Value::Ref { place, .. }) = arguments.get(*position) else {
                return Err("a host wrote behind an argument that holds no borrow".to_string());
            };
            let value = self.arith.normalize(value, referent);
            self.write_place(&place.clone(), value)?;
        }
        Ok(())
    }

    fn deref_value(&self, value: &Value) -> Result<Value, String> {
        match value {
            Value::Ref { place, .. } => {
                let inner = self.read_place(place)?;
                self.deref_value(&inner)
            }
            Value::Struct { ty, name, fields } => {
                let mut out = Vec::with_capacity(fields.len());
                for f in fields {
                    out.push(self.deref_value(f)?);
                }
                Ok(Value::Struct {
                    ty: *ty,
                    name: name.clone(),
                    fields: out,
                })
            }
            Value::Variant {
                ty,
                name,
                constructor,
                constructor_name,
                fields,
            } => {
                let mut out = Vec::with_capacity(fields.len());
                for f in fields {
                    out.push(self.deref_value(f)?);
                }
                Ok(Value::Variant {
                    ty: *ty,
                    name: name.clone(),
                    constructor: *constructor,
                    constructor_name: constructor_name.clone(),
                    fields: out,
                })
            }
            other => Ok(other.clone()),
        }
    }

    fn resolve_place(&self, place: &Place) -> Result<RuntimePlace, String> {
        let act = self.stack.last().expect("an activation");
        let mut cur = match &act.slots[place.root] {
            Value::Ref { place, .. } => place.clone(),
            _ => RuntimePlace::root(act.id, place.root),
        };
        for step in &place.steps {
            match step {
                // A box is its value ([E-Box]).
                PlaceStep::Unbox(_) => {}
                PlaceStep::Field(_, fidx, _) => {
                    let current_val = self.read_place(&cur)?;
                    let Value::Struct { fields, .. } = current_val else {
                        return Err("field access on non-struct".to_string());
                    };
                    if let Value::Ref { place: fplace, .. } = &fields[*fidx] {
                        cur = fplace.clone();
                    } else {
                        cur.steps.push(RuntimeStep::Field(*fidx));
                    }
                }
                PlaceStep::Index(idx_expr, _) => {
                    let v = self.eval_expr(idx_expr)?;
                    let idx = self.arith.word(&v, IntType::Usize) as usize;
                    cur = cur.element(idx);
                }
                PlaceStep::Range(from_expr, to_expr, _) => {
                    let from = self.eval_expr(from_expr)?;
                    let to = self.eval_expr(to_expr)?;
                    let from = self.arith.word(&from, IntType::Usize) as usize;
                    let to = self.arith.word(&to, IntType::Usize) as usize;
                    cur = cur.range(from, to);
                }
                PlaceStep::Bytes => cur = cur.bytes(),
                // [E-Open]: the contents of the cell, a place of their own.
                PlaceStep::Open(_) => cur.steps.push(RuntimeStep::Contents),
            }
        }
        Ok(cur)
    }

    fn eval_expr(&self, expr: &Expr) -> Result<Value, String> {
        Ok(match expr {
            Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
            Expr::Boolean(value) => Value::Bool(*value),
            Expr::Integer(value, ty) => self
                .arith
                .int_value(self.arith.word(&Value::Int(value.clone()), *ty), *ty),
            Expr::String(s) => Value::String(s.clone()),
            Expr::Var(VarRef::Local(id), expr_ty) => {
                let raw = self.stack.last().expect("an activation").slots[*id].clone();
                if !matches!(expr_ty, Type::Ref(_, _))
                    && let Value::Ref { place, .. } = &raw
                {
                    self.read_place(place)?
                } else {
                    raw
                }
            }
            Expr::Var(_, _) => return Err("a name of a signature stands in a body".to_string()),
            Expr::Old(_, _) => return Err("`old` evaluated in erased code".to_string()),
            // A box is its value ([E-Box]), and so is a cell ([E-Cell]).
            Expr::Move(inner, _)
            | Expr::Box(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Cell(inner, _)
            | Expr::Contents(inner, _) => self.eval_expr(inner)?,
            Expr::Borrow(mode, place, _) => {
                let rplace = self.resolve_place(place)?;
                Value::Ref {
                    mode: *mode,
                    place: rplace,
                    tag: 0,
                }
            }
            Expr::Field(base, _, fidx, fty) => {
                let base_val = self.eval_read(base)?;
                let base_val = match base_val {
                    Value::Ref { place, .. } => self.read_place(&place)?,
                    other => other,
                };
                let Value::Struct { mut fields, .. } = base_val else {
                    return Err("field access on non-struct".to_string());
                };
                let raw = fields.swap_remove(*fidx);
                if !matches!(fty, Type::Ref(_, _))
                    && let Value::Ref { place, .. } = &raw
                {
                    self.read_place(place)?
                } else {
                    raw
                }
            }
            Expr::Index(base, idx_expr, _) => {
                let base_val = self.eval_read(base)?;
                let base_val = match base_val {
                    Value::Ref { place, .. } => self.read_place(&place)?,
                    other => other,
                };
                let Value::Vector(mut items) = base_val else {
                    return Err("index on non-vector".to_string());
                };
                let idx = self.arith.word(&self.eval_expr(idx_expr)?, IntType::Usize) as usize;
                if idx >= items.len() {
                    return Err("out-of-bounds index".to_string());
                }
                items.swap_remove(idx)
            }
            Expr::Struct(sid, fields, _) => {
                let vals = if self.program.structs[*sid].is_view {
                    self.eval_operands(fields)?
                } else {
                    let mut out = Vec::with_capacity(fields.len());
                    for f in fields {
                        out.push(self.eval_expr(f)?);
                    }
                    out
                };
                Value::Struct {
                    ty: *sid,
                    name: self.program.structs[*sid].name.clone(),
                    fields: vals,
                }
            }
            Expr::Variant(vid, cidx, fields, _) => {
                let mut vals = Vec::with_capacity(fields.len());
                for f in fields {
                    vals.push(self.eval_expr(f)?);
                }
                let vdef = &self.program.variants[*vid];
                Value::Variant {
                    ty: *vid,
                    name: vdef.name.clone(),
                    constructor: *cidx,
                    constructor_name: vdef.constructors[*cidx].name.clone(),
                    fields: vals,
                }
            }
            Expr::Vector(items, _) => {
                let mut vals = Vec::with_capacity(items.len());
                for item in items {
                    vals.push(self.eval_expr(item)?);
                }
                Value::Vector(vals)
            }
            Expr::EmptyMap(_) => Value::Map(BTreeMap::new()),
            Expr::TasksEmpty(_, _) => return Err("`tasks()` outside binding".to_string()),
            Expr::UsizeMax => self.arith.int_value(
                self.arith.shape(IntType::Usize).wrap(u64::MAX),
                IntType::Usize,
            ),
            Expr::Count(var_id) => {
                let Value::TaskSet(set_id) =
                    self.stack.last().expect("an activation").slots[*var_id]
                else {
                    return Err("`count` on non-task-set".to_string());
                };
                let n = self.task_sets[set_id as usize].members.len() as u64;
                self.arith.int_value(n, IntType::Usize)
            }
            Expr::Len(place) => {
                let v = self.eval_read(place)?;
                let v = self.deref_value(&v)?;
                let len = match v {
                    Value::Vector(v) => v.len() as u64,
                    Value::String(s) => s.len() as u64,
                    Value::Map(m) => m.len() as u64,
                    _ => 0,
                };
                self.arith.int_value(len, IntType::Usize)
            }
            Expr::Clone(place, _) => {
                let v = self.eval_expr(place)?;
                self.deref_value(&v)?
            }
            Expr::TextJoin(parts) => {
                let mut text = String::new();
                for part in parts {
                    let value = {
                        let value = self.eval_expr(part)?;
                        self.deref_value(&value)?
                    };
                    crate::oracle::append_text_part(&mut text, value)?;
                }
                if self.arith.frames.denies_text(text.len()) {
                    return Err("interpolation exceeds text capacity".into());
                }
                Value::String(text)
            }
            Expr::ScalarBoundary(text, index) => {
                let Value::String(text) = self.deref_value(&self.eval_expr(text)?)? else {
                    return Err("a scalar boundary requires a string".into());
                };
                let i = self.arith.word(&self.eval_expr(index)?, IntType::Usize);
                Value::Bool(usize::try_from(i).is_ok_and(|i| text.is_char_boundary(i)))
            }
            Expr::Trim(arg) => {
                let v = self.eval_expr(arg)?;
                let Value::String(s) = self.deref_value(&v)? else {
                    return Err("`trim` on non-string".to_string());
                };
                Value::String(s.trim().to_string())
            }
            Expr::Not(operand) => match self.eval_expr(operand)? {
                Value::Bool(b) => Value::Bool(!b),
                _ => Value::Bool(false),
            },
            Expr::Convert(operand, ty) => {
                let from = source_int(operand);
                let w = self.arith.word(&self.eval_expr(operand)?, from);
                self.arith.convert(w, from, *ty)
            }
            Expr::Float(value, ty) => self
                .arith
                .real_value(self.arith.real(&Value::Float(*ty, *value), *ty)),
            Expr::FloatArithmetic(op, left, right, ty) => {
                let left = self.eval_expr(left)?;
                let right = self.eval_expr(right)?;
                self.arith.float_arithmetic(*op, &left, &right, *ty)?
            }
            Expr::FloatNegate(operand, ty) => {
                self.arith.float_negate(&self.eval_expr(operand)?, *ty)
            }
            Expr::ToFloat(operand, ty) => {
                let value = self.eval_expr(operand)?;
                self.arith.to_float(operand, &value, *ty)
            }
            Expr::Total(overflow, op, left, right, ty) => {
                let left = self.arith.word(&self.eval_expr(left)?, *ty);
                let right = self.arith.word(&self.eval_expr(right)?, *ty);
                self.arith.total(*overflow, *op, left, right, *ty)
            }
            Expr::Negate(operand, ty) => {
                let w = self.arith.word(&self.eval_expr(operand)?, *ty);
                self.arith
                    .int_value(self.arith.shape(*ty).wrap(w.wrapping_neg()), *ty)
            }
            Expr::Arithmetic(operator, left, right, ty) => {
                let shape = self.arith.shape(*ty);
                let left = self.arith.word(&self.eval_expr(left)?, *ty);
                let right = self.arith.word(&self.eval_expr(right)?, *ty);
                let result = match operator {
                    Arithmetic::Add => left.wrapping_add(right),
                    Arithmetic::Subtract => left.wrapping_sub(right),
                    Arithmetic::Multiply => left.wrapping_mul(right),
                    Arithmetic::Divide | Arithmetic::Remainder => {
                        if right == 0 {
                            return Err("a division by zero".to_string());
                        }
                        let divide = *operator == Arithmetic::Divide;
                        if shape.signed {
                            let (left, right) = (shape.number(left), shape.number(right));
                            (if divide {
                                left.wrapping_div(right)
                            } else {
                                left.wrapping_rem(right)
                            }) as u64
                        } else if divide {
                            left / right
                        } else {
                            left % right
                        }
                    }
                };
                self.arith.int_value(shape.wrap(result), *ty)
            }
            Expr::Compare(comparison, left, right) => {
                let l_ty = left.ty();
                let l_val = self.eval_expr(left)?;
                let r_val = self.eval_expr(right)?;
                let res = if let Type::Float(float_ty) = l_ty.deref_type() {
                    self.arith
                        .float_compare(*comparison, &l_val, &r_val, *float_ty)
                } else if let Type::Int(int_ty) = l_ty.deref_type() {
                    let shape = self.arith.shape(*int_ty);
                    let lw = self.arith.word(&l_val, *int_ty);
                    let rw = self.arith.word(&r_val, *int_ty);
                    let ord = if shape.signed {
                        shape.number(lw).cmp(&shape.number(rw))
                    } else {
                        lw.cmp(&rw)
                    };
                    match comparison {
                        Comparison::Equal => ord.is_eq(),
                        Comparison::NotEqual => ord.is_ne(),
                        Comparison::Less => ord.is_lt(),
                        Comparison::LessEqual => ord.is_le(),
                        Comparison::Greater => ord.is_gt(),
                        Comparison::GreaterEqual => ord.is_ge(),
                    }
                } else {
                    match comparison {
                        Comparison::Equal => l_val == r_val,
                        Comparison::NotEqual => l_val != r_val,
                        _ => false,
                    }
                };
                Value::Bool(res)
            }
            Expr::And(left, right) => {
                let Value::Bool(l) = self.eval_expr(left)? else {
                    return Ok(Value::Bool(false));
                };
                if !l {
                    Value::Bool(false)
                } else {
                    self.eval_expr(right)?
                }
            }
            Expr::Or(left, right) => {
                let Value::Bool(l) = self.eval_expr(left)? else {
                    return Ok(Value::Bool(false));
                };
                if l {
                    Value::Bool(true)
                } else {
                    self.eval_expr(right)?
                }
            }
            Expr::Cond(choice, condition, chosen, other, _) => {
                let Value::Bool(holds) = self.eval_expr(condition)? else {
                    return Err("the condition of a conditional is no bool".to_string());
                };
                // [E-Select] evaluates both branches, [E-Cond] the chosen one.
                if *choice == Choice::Select {
                    let chosen = self.eval_expr(chosen)?;
                    let other = self.eval_expr(other)?;
                    if holds { chosen } else { other }
                } else {
                    self.eval_expr(if holds { chosen } else { other })?
                }
            }
            Expr::Call(id, arguments, _) => {
                let mut vals = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    let v = self.eval_expr(argument)?;
                    vals.push(self.deref_value(&v)?);
                }
                if self.arith.frames.denies(&self.program.functions[*id].name) {
                    return Err("function frame refused".into());
                }
                self.arith
                    .eval(&self.program.functions[*id].body, &Names::Arguments(&vals))?
            }
        })
    }

    /// The value of `expr` where it is read and not consumed, as the
    /// struct of a field, the vector of an element and what is measured
    /// are. A value that no name holds is destroyed when its reader is
    /// done ([E-Temp]), and a future in it leaves its link ([T2]). The
    /// other expressions that read an operand take none of a type that
    /// holds a future ([C1]).
    fn eval_read(&self, expr: &Expr) -> Result<Value, String> {
        match expr {
            Expr::Unbox(inner, _) => self.eval_read(inner),
            Expr::Cond(Choice::Branch, condition, chosen, other, _) => {
                let Value::Bool(holds) = self.eval_expr(condition)? else {
                    return Err("the condition of a conditional is no bool".to_string());
                };
                self.eval_read(if holds { chosen } else { other })
            }
            Expr::Struct(..)
            | Expr::Box(..)
            | Expr::Cell(..)
            | Expr::Contents(..)
            | Expr::Variant(..)
            | Expr::Vector(..)
            | Expr::EmptyMap(_)
            | Expr::Clone(..)
            | Expr::Call(..) => {
                let value = self.eval_expr(expr)?;
                self.destroy(&value);
                Ok(value)
            }
            _ => self.eval_expr(expr),
        }
    }

    /// The link `link` in a state that has no successor for the step
    /// `what`: erased code has no behavior there.
    fn no_link(&self, link: LinkId, what: &str) {
        self.undefined
            .borrow_mut()
            .get_or_insert_with(|| format!("{what} on the link {link}, which has no such end"));
    }

    /// [E-Abandon]: the promise of `link` is consumed and gives nothing.
    fn abandon(&self, link: LinkId) {
        let mut links = self.links.borrow_mut();
        match links.get_mut(link as usize) {
            Some(state @ Some(Link::Open)) => *state = Some(Link::Spent),
            Some(state @ Some(Link::Gone)) => *state = None,
            _ => {
                drop(links);
                self.no_link(link, "`abandon`");
            }
        }
    }

    /// [E-Take], the last paragraph: the future of `link` leaves it. What
    /// was given and not taken is destroyed with it.
    fn leave(&self, link: LinkId) {
        let left = {
            let mut links = self.links.borrow_mut();
            match links.get_mut(link as usize) {
                Some(state @ Some(Link::Open)) => {
                    *state = Some(Link::Gone);
                    Some(None)
                }
                Some(state @ Some(Link::Full(_))) => match state.take() {
                    Some(Link::Full(value)) => Some(Some(value)),
                    _ => None,
                },
                Some(state @ Some(Link::Spent)) => {
                    *state = None;
                    Some(None)
                }
                _ => None,
            }
        };
        match left {
            Some(Some(value)) => self.destroy(&value),
            Some(None) => {}
            None => self.no_link(link, "the end of a future"),
        }
    }

    /// Destroys `value`: each future in it leaves its link ([R4], [T2]).
    fn destroy(&self, value: &Value) {
        match value {
            Value::Future(link) => self.leave(*link),
            Value::Struct { fields, .. }
            | Value::Variant { fields, .. }
            | Value::Vector(fields)
            | Value::Outcome {
                payload: fields, ..
            } => {
                for field in fields {
                    self.destroy(field);
                }
            }
            Value::Map(entries) => {
                for (key, entry) in entries {
                    self.destroy(key);
                    self.destroy(entry);
                }
            }
            Value::Bool(_)
            | Value::Int(_)
            | Value::Float(..)
            | Value::String(_)
            | Value::Resource { .. }
            | Value::Ref { .. }
            | Value::TaskSet(_)
            | Value::Promise(_) => {}
        }
    }

    /// [R4]: the frame `frame` ends at the statement at `point`, by the
    /// formulas after its arguments have moved: each name of its body
    /// whose formula holds on the current history is destroyed, and so
    /// are the captures of a boundary. Only a future shows it ([T2]).
    fn end_frame(&mut self, frame: &BodyFrame, point: (BodyId, usize)) {
        let (body, plan) = self.laid_out();
        let act = self.stack.last().expect("an activation");
        let mut destroyed = Vec::new();
        if let Some(snap) = plan.avail_at[point.0].get(point.1) {
            for (var_id, var) in body.vars.iter().enumerate() {
                if var.body != frame.body || !self.program.owns_future(&var.ty) {
                    continue;
                }
                if let Some(sel) = &snap[var_id]
                    && selects(sel, plan, &act.bits)
                {
                    destroyed.push(act.slots[var_id].clone());
                }
            }
        }
        if let FrameKind::LexicalBoundary { captures, .. } = &frame.kind {
            destroyed.extend(captures.iter().cloned());
        }
        for value in &destroyed {
            self.destroy(value);
        }
    }

    fn eval_operands(&self, exprs: &[Expr]) -> Result<Vec<Value>, String> {
        let mut results: Vec<Option<Value>> = vec![None; exprs.len()];
        for (i, expr) in exprs.iter().enumerate() {
            if !expr.lends() {
                results[i] = Some(self.eval_expr(expr)?);
            }
        }
        for (i, expr) in exprs.iter().enumerate() {
            if expr.lends() {
                results[i] = Some(self.eval_expr(expr)?);
            }
        }
        Ok(results.into_iter().map(|v| v.expect("evaluated")).collect())
    }

    /// A new run of the body of a loop.
    fn enter(&mut self, target: BodyId, values: &[Value]) {
        let (body, plan) = self.laid_out();
        let head = body.bodies[target].head.as_ref().expect("a loop body");
        let top = self.top();
        for bit in &plan.own[target] {
            top.bits[*bit] = false;
        }
        for (var, val) in head.parameters.iter().zip(values) {
            top.slots[*var] = val.clone();
        }
        top.positions[target] = 0;
        top.frames.push(BodyFrame {
            body: target,
            kind: FrameKind::Loop,
        });
    }

    /// The waiting decision or capture completes.
    fn complete(&mut self, alternative: usize, payload: &[Value]) -> Result<(), String> {
        let (body, plan) = self.laid_out();
        let program = self.program;
        let current = self.current_body();
        let top = self.top();
        let statement = &body.bodies[current].statements[top.positions[current]];
        match &statement.command {
            Command::Decide { site, arms, .. } => {
                let Some(position) = arms.iter().position(|arm| arm.alternative == alternative)
                else {
                    return Err("an alternative that the decision does not list".to_string());
                };
                if let Some(bit) = plan.bit[*site][position] {
                    top.bits[bit] = true;
                }
                for (var, val) in arms[position].vars.iter().zip(payload) {
                    top.slots[*var] = val.clone();
                }
                top.positions[current] += 1;
                Ok(())
            }
            Command::Capture {
                var, outcome_id, ..
            } => {
                let alt_name = program.outcomes[*outcome_id].alternatives[alternative]
                    .name
                    .clone();
                top.slots[*var] = Value::Outcome {
                    ty: *outcome_id,
                    alternative,
                    alternative_name: alt_name,
                    payload: payload.to_vec(),
                };
                top.positions[current] += 1;
                Ok(())
            }
            _ => Err("an operation completes where no decision or capture waits".to_string()),
        }
    }

    /// Exactly one site of the waiting `await first` completes ([E-First]):
    /// that of the operand `operand`, or with `None` the form's own.
    fn complete_first(
        &mut self,
        operand: Option<usize>,
        alternative: usize,
        payload: &[Value],
    ) -> Result<(), String> {
        let program = self.program;
        let (body, plan) = self.laid_out();
        let current = self.current_body();
        let top = self.top();
        let statement = &body.bodies[current].statements[top.positions[current]];
        let Command::First {
            site,
            operands,
            arms,
        } = &statement.command
        else {
            return Err("an operand completes where no `await first` waits".to_string());
        };
        // A host operation that completes with `cancelled` selects the
        // form's own site (RO27).
        let (operand, alternative) =
            crate::oracle::first_site(program, operands, operand, alternative);
        let (site, arms) = match operand {
            Some(index) => (operands[index].site, &operands[index].arms),
            None => (*site, arms),
        };
        let Some(position) = arms.iter().position(|arm| arm.alternative == alternative) else {
            return Err("an alternative that the form does not list".to_string());
        };
        if let Some(bit) = plan.bit[site][position] {
            top.bits[bit] = true;
        }
        for (var, val) in arms[position].vars.iter().zip(payload) {
            top.slots[*var] = val.clone();
        }
        top.positions[current] += 1;
        Ok(())
    }

    /// [E-First]: the operands are evaluated in written order and the task
    /// gives up its turn; it is ready at once where an operand is complete
    /// or it is cancelled, and the host is not asked.
    fn await_first(&mut self, operands: &[FirstOperand]) -> Result<Option<End>, String> {
        let mut parts = Vec::with_capacity(operands.len());
        for operand in operands {
            parts.push(match &operand.op_kind {
                Operation::AwaitControl(callee) => {
                    let arguments = self.eval_operands(&operand.arguments)?;
                    let mut concrete_args = Vec::with_capacity(arguments.len());
                    for v in &arguments {
                        concrete_args.push(self.deref_value(v)?);
                    }
                    FirstPart::Host {
                        callee: *callee,
                        arguments,
                        concrete_args,
                    }
                }
                Operation::AwaitTake { .. } => {
                    let mut values = self.eval_operands(&operand.arguments)?;
                    let Value::Ref { place, .. } = values.remove(0) else {
                        return Err("`take` requires an exclusive borrow".to_string());
                    };
                    let Value::Future(link) = self.read_place(&place)? else {
                        return Err("`take` on a place that holds no future".to_string());
                    };
                    FirstPart::Take { link, place }
                }
                Operation::AwaitNext(set_var, prod_id) => {
                    let Value::TaskSet(set_id) =
                        self.stack.last().expect("an activation").slots[*set_var]
                    else {
                        return Err("`next` of `await first` on non-task-set".to_string());
                    };
                    FirstPart::Next {
                        set_id,
                        prod_id: *prod_id,
                    }
                }
                _ => {
                    return Err(
                        "an operand of `await first` is an operation of the host, `take` or `next`"
                            .to_string(),
                    );
                }
            });
        }
        if self.first_complete(&parts) || self.is_task_cancelled(self.current_task) {
            self.withdraw_first(&mut parts);
            self.park_current(TaskState::FirstReady {
                parts,
                then: FirstThen::Select,
            });
        } else {
            self.park_current(TaskState::WaitingFirst { parts });
        }
        Ok(None)
    }

    /// Whether an operand of `await first` is complete ([E-First]).
    fn first_complete(&self, parts: &[FirstPart]) -> bool {
        parts.iter().any(|part| match part {
            FirstPart::Take { link, .. } => !matches!(
                self.links.borrow().get(*link as usize),
                Some(Some(Link::Open))
            ),
            FirstPart::Next { set_id, .. } => {
                let set = &self.task_sets[*set_id as usize];
                set.members.is_empty() || !set.done_queue.is_empty()
            }
            FirstPart::Host { .. } | FirstPart::Withdrawn => false,
        })
    }

    /// The host withdraws every operation of an `await first` that it
    /// started, in written order, and what it was given by value is
    /// released ([E-First], [E-AwaitHost]).
    fn withdraw_first(&mut self, parts: &mut [FirstPart]) {
        for part in parts {
            if !matches!(part, FirstPart::Host { .. }) {
                continue;
            }
            let FirstPart::Host {
                callee,
                concrete_args,
                ..
            } = std::mem::replace(part, FirstPart::Withdrawn)
            else {
                unreachable!();
            };
            let param_is_ref: Vec<bool> = self.program.controls[callee]
                .parameters
                .iter()
                .map(|p| matches!(p.ty, Type::Ref(_, _)))
                .collect();
            for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                if !is_ref {
                    self.release_value_resources(arg);
                }
            }
        }
    }

    /// [R4], [R5]: releases fault-releasable resources in `value`.
    fn release_value_resources(&mut self, value: &Value) {
        match value {
            Value::Resource { ty, name, .. } => {
                if self.program.resources[*ty].on_fault_release {
                    self.trace.push(Event {
                        control: format!("{name}.release"),
                        arguments: vec![value.clone()],
                        completion: Completion::Returned {
                            alternative: "released".to_string(),
                            payload: Vec::new(),
                        },
                    });
                }
            }
            Value::Outcome { payload, .. }
            | Value::Struct {
                fields: payload, ..
            }
            | Value::Variant {
                fields: payload, ..
            }
            | Value::Vector(payload) => {
                for item in payload {
                    self.release_value_resources(item);
                }
            }
            Value::Map(entries) => {
                for (k, v) in entries {
                    self.release_value_resources(k);
                    self.release_value_resources(v);
                }
            }
            Value::TaskSet(set_id) => {
                self.stop_task_set(*set_id);
            }
            // A promise that a fault or a stop releases is abandoned, and
            // a future leaves its link ([E-Abandon], [R5]).
            Value::Promise(link) => self.abandon(*link),
            Value::Future(link) => self.leave(*link),
            Value::Bool(_)
            | Value::Int(_)
            | Value::Float(..)
            | Value::String(_)
            | Value::Ref { .. } => {}
        }
    }

    /// [E-Stop]: ends the scopes of `act`, innermost first. `started` says
    /// whether the statement at which it stands has begun, as an await whose
    /// arguments have gone to the callee or to the host has; a task that is
    /// ready stands before a statement it has not begun.
    fn stop_activation(&mut self, mut act: Activation, started: bool) {
        self.stack.push(act);
        let point = self.fault_point();
        while let Some(frame) = self.stack.last_mut().expect("act").frames.pop() {
            if let Some(point) = point {
                self.unwind_frame_at(frame.body, point, &[], !started);
            }
            match frame.kind {
                FrameKind::LexicalBoundary { captures, .. } => {
                    for cap in &captures {
                        self.release_value_resources(cap);
                    }
                }
                // The formulas of a contingency say of the names around
                // its boundary how the work left them ([F5]).
                FrameKind::LexicalContingency { .. } | FrameKind::Normal | FrameKind::Loop => {}
            }
        }
        act = self.stack.pop().expect("act");
        drop(act);
    }

    fn stop_task(&mut self, tid: usize) {
        if matches!(self.tasks[tid].state, TaskState::Stopped) {
            return;
        }
        let prev = std::mem::replace(&mut self.tasks[tid].state, TaskState::Stopped);
        // An `await first` that completed at a site of the host stands, as
        // a task that is ready, before the statement after it.
        let started = !matches!(
            prev,
            TaskState::Ready
                | TaskState::FirstReady {
                    then: FirstThen::Completed,
                    ..
                }
        );
        match prev {
            TaskState::WaitingFirst { mut parts } => self.withdraw_first(&mut parts),
            TaskState::WaitingHost {
                callee,
                concrete_args,
                ..
            } => {
                let param_is_ref: Vec<bool> = self.program.controls[callee]
                    .parameters
                    .iter()
                    .map(|p| matches!(p.ty, Type::Ref(_, _)))
                    .collect();
                for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                    if !is_ref {
                        self.release_value_resources(arg);
                    }
                }
            }
            TaskState::Done { payload, .. } => {
                for v in &payload {
                    self.release_value_resources(v);
                }
            }
            // A task stopped while it waits for a link: the link is as
            // it was ([E-Take]).
            TaskState::HostFault(_)
            | TaskState::Ready
            | TaskState::WaitingNext { .. }
            | TaskState::WaitingTake { .. }
            | TaskState::FirstReady { .. }
            | TaskState::WaitingRun
            | TaskState::Stopped => {}
        }
        let mut stack = std::mem::take(&mut self.tasks[tid].stack);
        // The activations below the top wait at an await of the one above,
        // whose arguments have gone to it.
        let mut top = true;
        while let Some(act) = stack.pop() {
            self.stop_activation(act, started || !top);
            top = false;
        }
    }

    fn stop_task_set(&mut self, set_id: TaskSetId) {
        let members = std::mem::take(&mut self.task_sets[set_id as usize].members);
        self.task_sets[set_id as usize].done_queue.clear();
        for mid in members {
            self.stop_task(mid);
        }
    }

    /// [R7]: the step ends the execution `exhausted`; the run loop turns the
    /// error into the end.
    fn exhaust<T>(&mut self) -> Result<T, String> {
        self.exhausted = true;
        Err("exhausted".to_string())
    }

    /// The root of a run of an `extern async control` is done: the run ends
    /// and the caller's decision completes ([E-Run]).
    fn finish_extern_root(
        &mut self,
        tid: usize,
        alternative: usize,
        payload: &[Value],
    ) -> Result<(), String> {
        self.resume_run_caller(tid);
        self.complete(alternative, payload)
    }

    fn resume_run_caller(&mut self, tid: usize) {
        let finished_run = self.runs.pop().expect("the run of an extern root");
        debug_assert_eq!(finished_run.root_task, tid);
        self.tasks[tid].state = TaskState::Stopped;
        let caller = finished_run.caller_task.expect("a run has a caller");
        self.activate_task(caller);
    }

    fn withdraw_cancelled_host_waits(&mut self) -> Result<(), String> {
        let run_tasks = self.runs.last().expect("a run").tasks.clone();
        for tid in run_tasks {
            // [E-First]: the task is ready, and the host withdraws every
            // operation of the form that it started.
            if matches!(self.tasks[tid].state, TaskState::WaitingFirst { .. })
                && self.is_task_cancelled(tid)
            {
                let TaskState::WaitingFirst { mut parts } =
                    std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
                else {
                    unreachable!();
                };
                self.withdraw_first(&mut parts);
                self.tasks[tid].state = TaskState::FirstReady {
                    parts,
                    then: FirstThen::Select,
                };
                continue;
            }
            let should_withdraw = match &self.tasks[tid].state {
                TaskState::WaitingHost { callee, .. } => {
                    self.program.controls[*callee].is_cancellable() && self.is_task_cancelled(tid)
                }
                _ => false,
            };
            if should_withdraw {
                let TaskState::WaitingHost {
                    callee,
                    concrete_args,
                    ..
                } = std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
                else {
                    unreachable!();
                };
                let param_is_ref: Vec<bool> = self.program.controls[callee]
                    .parameters
                    .iter()
                    .map(|p| matches!(p.ty, Type::Ref(_, _)))
                    .collect();
                for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                    if !is_ref {
                        self.release_value_resources(arg);
                    }
                }
                let cancel_idx = self.program.controls[callee]
                    .contract
                    .iter()
                    .position(|a| a.name == "cancelled")
                    .expect("cancellable control has `cancelled`");
                if self.tasks[tid].stack.is_empty() {
                    // The root of a run of an extern control ([E-Run]).
                    return self.finish_extern_root(tid, cancel_idx, &[]);
                }
                let saved_stack = std::mem::take(&mut self.stack);
                let saved_task = self.current_task;
                let saved_turn = self.has_turn;
                self.stack = std::mem::take(&mut self.tasks[tid].stack);
                self.current_task = tid;
                let res = self.complete(cancel_idx, &[]);
                self.tasks[tid].stack = std::mem::take(&mut self.stack);
                self.stack = saved_stack;
                self.current_task = saved_task;
                self.has_turn = saved_turn;
                res?;
            }
        }
        Ok(())
    }

    /// The body and the position of the statement at which the activation
    /// on top stands: where a fault that reaches it occurs.
    fn fault_point(&self) -> Option<(BodyId, usize)> {
        let act = self.stack.last()?;
        let frame = act.frames.last()?;
        Some((frame.body, act.positions[frame.body]))
    }

    /// [R4], [R5]: unwinds one body frame using only static history-bit
    /// availability formulas, without any runtime moved flags. The formulas
    /// are those of the statement at `point`, where the fault occurred:
    /// they say of every name in scope there, of this body and of those
    /// around it, whether it is available on the current history; where
    /// `before` is set, before the arguments of that statement have moved
    /// ([E-Stop], [E-MemberFault]).
    fn unwind_frame_at(
        &mut self,
        frame_body: BodyId,
        point: (BodyId, usize),
        exclude: &[VarId],
        before: bool,
    ) {
        let (body, plan) = self.laid_out();
        let act = self.stack.last().expect("an activation");
        let table = if before {
            &plan.before_at
        } else {
            &plan.avail_at
        };
        let pc = point.1.min(table[point.0].len().saturating_sub(1));
        let mut to_release = Vec::new();
        if let Some(snap) = table[point.0].get(pc) {
            for (var_id, var) in body.vars.iter().enumerate().rev() {
                if var.body != frame_body || exclude.contains(&var_id) {
                    continue;
                }
                if !released(self.program, &var.ty) {
                    continue;
                }
                if let Some(sel) = &snap[var_id]
                    && selects(sel, plan, &act.bits)
                {
                    to_release.push(act.slots[var_id].clone());
                }
            }
        }
        for val in to_release {
            self.release_value_resources(&val);
        }
    }

    /// The contingency of the named boundary `id` takes the fault
    /// `message`, which arrived at `point`; `before` says that the work
    /// stands before the statement there, as an owner that is ready does
    /// when the fault of a member arrives (RO26).
    fn enter_named_contingency(
        &mut self,
        id: BoundaryId,
        message: String,
        point: Option<(BodyId, usize)>,
        before: bool,
    ) {
        let retains = self.program.boundaries[id].retains.clone();
        let root_frame = self
            .stack
            .last_mut()
            .expect("an activation")
            .frames
            .pop()
            .unwrap();
        let retained_vals: Vec<Value> = retains
            .iter()
            .map(|&v| self.stack.last().unwrap().slots[v].clone())
            .collect();
        if let Some(point) = point {
            self.unwind_frame_at(root_frame.body, point, &retains, before);
        }

        let b2_body = &self.program.boundaries[id].contingency;
        let b2_plan = &self.boundary_plans[id].1;
        let mut b2_slots = vec![Value::Int(Int::zero()); b2_body.vars.len()];
        for (i, val) in retained_vals.into_iter().enumerate() {
            b2_slots[i] = val;
        }
        b2_slots[retains.len()] = Value::String(message.clone());

        let act = self.top();
        act.kind = ActKind::Boundary {
            id,
            in_contingency: Some(message),
        };
        act.slots = b2_slots;
        act.bits = vec![false; b2_plan.bits];
        act.positions = vec![0; b2_body.bodies.len()];
        act.frames = vec![BodyFrame {
            body: 0,
            kind: FrameKind::Normal,
        }];
    }

    /// A fault goes outward: the frames end innermost first, until a
    /// boundary takes it or the last activation is popped.
    fn trigger_unwind(&mut self, message: String) -> Result<Option<End>, String> {
        // Where the fault occurred in the activation on top, for the
        // availability of its names. `None` asks for it anew.
        let mut point = None;
        // Set where the fault of a member arrives at an owner that is ready:
        // its await has completed, and it stands before the next statement,
        // which has not begun ([E-MemberFault]).
        let mut before = false;
        loop {
            if point.is_none() {
                point = self.fault_point();
            }
            let act = self.stack.last().expect("an activation");
            // The body of a named boundary takes the fault when only its
            // own frame is left: a lexical boundary inside it comes first.
            if let ActKind::Boundary {
                id,
                in_contingency: None,
            } = &act.kind
                && act.frames.len() == 1
            {
                let id = *id;
                self.enter_named_contingency(id, message, point, before);
                return Ok(None);
            }

            if !act.frames.is_empty() {
                let frame = self
                    .stack
                    .last_mut()
                    .expect("an activation")
                    .frames
                    .pop()
                    .unwrap();
                let at = point.expect("the position of the frame");
                self.unwind_frame_at(frame.body, at, &[], before);
                // The statement at which the fault arrived: the await that
                // completed, where the owner is ready.
                let at = if before {
                    (at.0, at.1.saturating_sub(1))
                } else {
                    at
                };
                match frame.kind {
                    FrameKind::LexicalBoundary {
                        parent_body,
                        parent_pc,
                        captures,
                        contingency_body,
                        contingency_vars,
                        message_var,
                        ..
                    } => {
                        let plan = self.laid_out().1;
                        if !plan.may_fault.contains(&at) {
                            return Err(format!(
                                "a fault at statement {} of body {}, where the layout expects none",
                                at.1, at.0
                            ));
                        }
                        let own_bits = plan.own[contingency_body].clone();
                        let top = self.top();
                        for bit in own_bits {
                            top.bits[bit] = false;
                        }
                        // [F5]: the contingency reads the names around the
                        // boundary as this statement left them.
                        if let Some(&bit) = plan.fault_bit.get(&at) {
                            top.bits[bit] = true;
                        }
                        for (var, val) in contingency_vars.into_iter().zip(captures) {
                            top.slots[var] = val;
                        }
                        if let Some(mvar) = message_var {
                            top.slots[mvar] = Value::String(message.clone());
                        }
                        top.positions[contingency_body] = 0;
                        top.frames.push(BodyFrame {
                            body: contingency_body,
                            kind: FrameKind::LexicalContingency {
                                parent_body,
                                parent_pc,
                                fault_message: message,
                            },
                        });
                        return Ok(None);
                    }
                    FrameKind::LexicalContingency {
                        parent_body,
                        parent_pc,
                        ..
                    } => {
                        // The boundary statement has moved what it took
                        // into its care: the frame around it is past it.
                        // The formulas of the statement of the contingency
                        // that faulted say of the names around the boundary
                        // how its work left them ([F5]), so the frames
                        // around are ended by them too.
                        self.top().positions[parent_body] = parent_pc + 1;
                    }
                    FrameKind::Normal | FrameKind::Loop => {}
                }
                continue;
            }

            let _popped = self.stack.pop().expect("an activation");
            point = None;
            before = false;
            if self.stack.is_empty() {
                let cur = self.current_task;
                if let Some(set_id) = self.tasks[cur].member_of {
                    // [E-MemberFault]: remove member and deliver fault to owner activation `A`.
                    self.tasks[cur].state = TaskState::Stopped;
                    self.task_sets[set_id as usize]
                        .members
                        .retain(|&m| m != cur);
                    self.task_sets[set_id as usize]
                        .done_queue
                        .retain(|&m| m != cur);
                    let owner_task = self.task_sets[set_id as usize].owner_task;
                    let owner_act_id = self.task_sets[set_id as usize].owner_act_id;

                    let owner_state =
                        std::mem::replace(&mut self.tasks[owner_task].state, TaskState::Ready);
                    // Where the owner task is ready, its top activation
                    // stands before a statement it has not begun; so it
                    // does where its `await first` completed at a site of
                    // the host.
                    let mut started = !matches!(
                        owner_state,
                        TaskState::Ready
                            | TaskState::FirstReady {
                                then: FirstThen::Completed,
                                ..
                            }
                    );
                    match owner_state {
                        TaskState::WaitingHost {
                            callee,
                            concrete_args,
                            ..
                        } => {
                            let param_is_ref: Vec<bool> = self.program.controls[callee]
                                .parameters
                                .iter()
                                .map(|p| matches!(p.ty, Type::Ref(_, _)))
                                .collect();
                            for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                                if !is_ref {
                                    self.release_value_resources(arg);
                                }
                            }
                        }
                        TaskState::WaitingFirst { mut parts } => self.withdraw_first(&mut parts),
                        _ => {}
                    }

                    self.activate_task(owner_task);
                    let owner_act_idx = self
                        .stack
                        .iter()
                        .position(|act| act.id == owner_act_id)
                        .expect("owner activation still on owner task stack");
                    while self.stack.len() > owner_act_idx + 1 {
                        let above = self.stack.pop().expect("activation above owner");
                        self.stop_activation(above, started);
                        started = true;
                    }
                    before = !started;
                    continue;
                }
                if self.runs.len() > 1 {
                    let finished_run = self.runs.pop().expect("nested run");
                    self.tasks[cur].state = TaskState::Stopped;
                    let caller = finished_run.caller_task.expect("nested run has caller");
                    self.activate_task(caller);
                    continue;
                }
                return Ok(Some(End::Faulted(message)));
            }
        }
    }

    fn execute_builtin(
        &mut self,
        op: BuiltinOp,
        _target: Option<&Place>,
        arguments: &[Expr],
    ) -> Result<(usize, Vec<Value>), String> {
        let mut vals = self.eval_operands(arguments)?;
        match op {
            // [E-Promise]: a fresh link, which is storage that the host may
            // refuse ([R7]).
            BuiltinOp::Promise => {
                if self.arith.frames.denies("promise") {
                    return Err("link refused".to_string());
                }
                let mut links = self.links.borrow_mut();
                let link = links.len() as LinkId;
                links.push(Some(Link::Open));
                Ok((0, vec![Value::Promise(link), Value::Future(link)]))
            }
            // [E-Give]
            BuiltinOp::Give => {
                let value = vals.remove(1);
                let Value::Promise(link) = vals.remove(0) else {
                    return Err("`give` on a value that is no promise".to_string());
                };
                let mut links = self.links.borrow_mut();
                match links.get_mut(link as usize) {
                    Some(state @ Some(Link::Open)) => {
                        *state = Some(Link::Full(value));
                        Ok((0, Vec::new()))
                    }
                    Some(state @ Some(Link::Gone)) => {
                        *state = None;
                        Ok((1, vec![value]))
                    }
                    _ => Err(format!("`give` on the link {link}, which has no promise")),
                }
            }
            // [E-Abandon]
            BuiltinOp::Abandon => {
                let Value::Promise(link) = vals.remove(0) else {
                    return Err("`abandon` on a value that is no promise".to_string());
                };
                self.abandon(link);
                Ok((0, Vec::new()))
            }
            BuiltinOp::Push => {
                let elem = vals.remove(1);
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`push` requires an exclusive borrow".to_string());
                };
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return Err("`push` on non-vector".to_string());
                };
                if self.config.exhausts(items.len()) {
                    return self.exhaust();
                }
                items.push(elem);
                self.write_place(&place, Value::Vector(items))?;
                Ok((0, Vec::new()))
            }
            BuiltinOp::Pop => {
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`pop` requires an exclusive borrow".to_string());
                };
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return Err("`pop` on non-vector".to_string());
                };
                if let Some(last) = items.pop() {
                    self.write_place(&place, Value::Vector(items))?;
                    Ok((0, vec![last]))
                } else {
                    Ok((1, Vec::new()))
                }
            }
            BuiltinOp::Take => {
                let Value::Vector(mut items) = vals.remove(0) else {
                    return Err("`take` on non-vector".to_string());
                };
                if items.is_empty() {
                    Ok((1, Vec::new()))
                } else {
                    let head = items.remove(0);
                    Ok((0, vec![head, Value::Vector(items)]))
                }
            }
            BuiltinOp::Swap => {
                let left = self.arith.word(&vals[1], IntType::Usize);
                let right = self.arith.word(&vals[2], IntType::Usize);
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`swap` requires an exclusive borrow".to_string());
                };
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return Err("`swap` on non-vector".to_string());
                };
                if left >= items.len() as u64 || right >= items.len() as u64 {
                    return Ok((1, Vec::new()));
                }
                if left != right {
                    items.swap(left as usize, right as usize);
                    self.write_place(&place, Value::Vector(items))?;
                }
                Ok((0, Vec::new()))
            }
            BuiltinOp::Slide => {
                let from = self.arith.word(&vals[1], IntType::Usize);
                let to = self.arith.word(&vals[2], IntType::Usize);
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`slide` requires an exclusive borrow".to_string());
                };
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return Err("`slide` on non-vector".to_string());
                };
                if from >= items.len() as u64 || to >= items.len() as u64 {
                    return Ok((1, Vec::new()));
                }
                // The elements between go one index toward `from`.
                if from < to {
                    items[from as usize..=to as usize].rotate_left(1);
                    self.write_place(&place, Value::Vector(items))?;
                } else if to < from {
                    items[to as usize..=from as usize].rotate_right(1);
                    self.write_place(&place, Value::Vector(items))?;
                }
                Ok((0, Vec::new()))
            }
            BuiltinOp::SplitOff => {
                let at = self.arith.word(&vals.remove(1), IntType::Usize);
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`split_off` requires an exclusive borrow".to_string());
                };
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return Err("`split_off` on non-vector".to_string());
                };
                if at > items.len() as u64 {
                    return Ok((1, Vec::new()));
                }
                let tail = items.split_off(at as usize);
                self.write_place(&place, Value::Vector(items))?;
                Ok((0, vec![Value::Vector(tail)]))
            }
            BuiltinOp::Append => {
                let Value::Vector(other) = vals.remove(1) else {
                    return Err("`append` of non-vector".to_string());
                };
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`append` requires an exclusive borrow".to_string());
                };
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return Err("`append` onto non-vector".to_string());
                };
                if self.config.exceeds(items.len(), other.len()) {
                    return self.exhaust();
                }
                items.extend(other);
                self.write_place(&place, Value::Vector(items))?;
                Ok((0, Vec::new()))
            }
            BuiltinOp::PopFirst => {
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`pop_first` requires an exclusive borrow".to_string());
                };
                let Value::Map(mut entries) = self.read_place(&place)? else {
                    return Err("`pop_first` on non-map".to_string());
                };
                let Some((key, value)) = entries.pop_first() else {
                    return Ok((1, Vec::new()));
                };
                self.write_place(&place, Value::Map(entries))?;
                Ok((0, vec![key, value]))
            }
            BuiltinOp::Get => {
                let raw_key = vals.remove(1);
                let key = self.deref_value(&raw_key)?;
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`get` requires a map borrow".to_string());
                };
                let Value::Map(entries) = self.read_place(&place)? else {
                    return Err("`get` on non-map".to_string());
                };
                if entries.contains_key(&key) {
                    Ok((
                        0,
                        vec![Value::Ref {
                            mode: BorrowMode::Shared,
                            place: place.with_step(RuntimeStep::MapValue(key)),
                            tag: 0,
                        }],
                    ))
                } else {
                    Ok((1, Vec::new()))
                }
            }
            BuiltinOp::Insert => {
                let value = vals.remove(2);
                let key = vals.remove(1);
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`insert` requires an exclusive borrow".to_string());
                };
                let Value::Map(mut entries) = self.read_place(&place)? else {
                    return Err("`insert` on non-map".to_string());
                };
                if !entries.contains_key(&key) && self.config.exhausts(entries.len()) {
                    return self.exhaust();
                }
                let prev = entries.insert(key, value);
                self.write_place(&place, Value::Map(entries))?;
                match prev {
                    None => Ok((0, Vec::new())),
                    Some(old) => Ok((1, vec![old])),
                }
            }
            BuiltinOp::Remove => {
                let raw_key = vals.remove(1);
                let key = self.deref_value(&raw_key)?;
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`remove` requires an exclusive borrow".to_string());
                };
                let Value::Map(mut entries) = self.read_place(&place)? else {
                    return Err("`remove` on non-map".to_string());
                };
                let prev = entries.remove(&key);
                self.write_place(&place, Value::Map(entries))?;
                match prev {
                    Some(old) => Ok((0, vec![old])),
                    None => Ok((1, Vec::new())),
                }
            }
            BuiltinOp::EntryAt => {
                let pos = self.arith.word(&vals.remove(1), IntType::Usize) as usize;
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`entry_at` requires a map borrow".to_string());
                };
                let Value::Map(entries) = self.read_place(&place)? else {
                    return Err("`entry_at` on non-map".to_string());
                };
                if pos >= entries.len() {
                    return Ok((1, Vec::new()));
                }
                let (k, _) = entries.iter().nth(pos).unwrap();
                let key_val = k.clone();
                let next = self.arith.int_value((pos + 1) as u64, IntType::Usize);
                Ok((
                    0,
                    vec![
                        Value::Ref {
                            mode: BorrowMode::Shared,
                            place: place.with_step(RuntimeStep::MapKey(key_val.clone())),
                            tag: 0,
                        },
                        Value::Ref {
                            mode: BorrowMode::Shared,
                            place: place.with_step(RuntimeStep::MapValue(key_val)),
                            tag: 0,
                        },
                        next,
                    ],
                ))
            }
            BuiltinOp::Emit => {
                let raw_text = vals.remove(0);
                let text = self.deref_value(&raw_text)?;
                self.trace.push(Event {
                    control: "emit".to_string(),
                    arguments: vec![text],
                    completion: Completion::Returned {
                        alternative: "done".to_string(),
                        payload: Vec::new(),
                    },
                });
                Ok((0, Vec::new()))
            }
            BuiltinOp::CheckedAdd
            | BuiltinOp::CheckedSub
            | BuiltinOp::CheckedMul
            | BuiltinOp::CheckedDiv => {
                // Section 6.6, on the words of the machine: the result
                // where it fits the type of the operands, `overflow`
                // where it does not.
                let Type::Int(ty) = arguments[0].ty().deref_type().clone() else {
                    return Err(format!("`{}` of a value that is no integer", op.name()));
                };
                let shape = self.arith.shape(ty);
                let left = self.arith.word(&vals[0], ty);
                let right = self.arith.word(&vals[1], ty);
                let number = |word: u64| -> i128 {
                    if shape.signed {
                        i128::from(shape.number(word))
                    } else {
                        i128::from(shape.wrap(word))
                    }
                };
                let (a, b) = (number(left), number(right));
                let result = match op {
                    BuiltinOp::CheckedAdd => a.checked_add(b),
                    BuiltinOp::CheckedSub => a.checked_sub(b),
                    BuiltinOp::CheckedMul => a.checked_mul(b),
                    _ => {
                        if b == 0 {
                            return Err("a division by zero".to_string());
                        }
                        a.checked_div(b)
                    }
                };
                let (least, greatest) = if shape.signed {
                    (
                        -(1i128 << (shape.bits - 1)),
                        (1i128 << (shape.bits - 1)) - 1,
                    )
                } else {
                    (0, (1i128 << shape.bits) - 1)
                };
                match result {
                    Some(value) if (least..=greatest).contains(&value) => {
                        Ok((0, vec![self.arith.int_value(shape.wrap(value as u64), ty)]))
                    }
                    _ => Ok((1, Vec::new())),
                }
            }
            BuiltinOp::AsText => {
                let Value::Ref { place, .. } = vals.remove(0) else {
                    return Err("`as_text` requires a borrow of bytes".to_string());
                };
                let bytes = byte_values(&self.read_place(&place)?)?;
                let (prefix, _) = well_formed(&bytes);
                if prefix == bytes.len() {
                    Ok((
                        0,
                        vec![Value::Ref {
                            mode: BorrowMode::Shared,
                            place: place.text(),
                            tag: 0,
                        }],
                    ))
                } else {
                    Ok((1, vec![Value::Int(Int::from_u64(prefix as u64))]))
                }
            }
            BuiltinOp::TextStep => {
                let Value::String(text) = self.deref_value(&vals[0])? else {
                    return Err("a scalar walk requires a string".into());
                };
                let at = self.arith.word(&vals[1], IntType::Usize);
                let Some(tail) = usize::try_from(at).ok().and_then(|at| text.get(at..)) else {
                    return Ok((1, Vec::new()));
                };
                let mut scalars = tail.chars();
                let Some(value) = scalars.next() else {
                    return Ok((1, Vec::new()));
                };
                let next = text.len() - scalars.as_str().len();
                Ok((
                    0,
                    vec![
                        Value::Int(Int::from_u64(u64::from(value))),
                        Value::Int(Int::from_u64(next as u64)),
                    ],
                ))
            }
            BuiltinOp::TotalOrder => {
                let Type::Float(ty) = arguments[0].ty().deref_type().clone() else {
                    return Err("`total_order` of a value that is no float".to_string());
                };
                Ok((self.arith.total_order(&vals[0], &vals[1], ty), Vec::new()))
            }
            BuiltinOp::Truncate(target) => {
                let Type::Float(ty) = arguments[0].ty().deref_type().clone() else {
                    return Err(format!("`{}` of a value that is no float", op.name()));
                };
                match self.arith.truncate(&vals[0], ty, target) {
                    Some(value) => Ok((0, vec![value])),
                    None => Ok((1, Vec::new())),
                }
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn execute_operation(
        &mut self,
        op_kind: &Operation,
        arguments: &[Expr],
    ) -> Result<Option<Result<(usize, Vec<Value>), End>>, String> {
        let program = self.program;
        match op_kind {
            Operation::Parameter { .. } => closed_away(),
            Operation::Control(callee_id) => {
                let values = self.eval_operands(arguments)?;
                let callee = &program.controls[*callee_id];
                if callee.body.is_some() {
                    self.push_control(*callee_id, &values)?;
                    return Ok(None);
                }
                let mut concrete_args = Vec::with_capacity(values.len());
                for v in &values {
                    concrete_args.push(self.deref_value(v)?);
                }
                match self.host_completion(*callee_id, &values, concrete_args)? {
                    HostStep::Returned(index, payload) => Ok(Some(Ok((index, payload)))),
                    HostStep::Fault(message) => Ok(self.trigger_unwind(message)?.map(Err)),
                    HostStep::Failed(detail) => Ok(Some(Err(End::HostFailed(detail)))),
                }
            }
            Operation::AwaitControl(callee_id) => {
                let values = self.eval_operands(arguments)?;
                let callee = &program.controls[*callee_id];
                if callee.body.is_none() {
                    let mut concrete_args = Vec::with_capacity(values.len());
                    for v in &values {
                        concrete_args.push(self.deref_value(v)?);
                    }
                    if self.is_task_cancelled(self.current_task) && callee.is_cancellable() {
                        let param_is_ref: Vec<bool> = callee
                            .parameters
                            .iter()
                            .map(|p| matches!(p.ty, Type::Ref(_, _)))
                            .collect();
                        for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                            if !is_ref {
                                self.release_value_resources(arg);
                            }
                        }
                        let cancel_idx = callee
                            .contract
                            .iter()
                            .position(|a| a.name == "cancelled")
                            .expect("cancellable control has `cancelled`");
                        self.complete(cancel_idx, &[])?;
                        self.park_current(TaskState::Ready);
                        return Ok(None);
                    }
                    self.park_current(TaskState::WaitingHost {
                        callee: *callee_id,
                        arguments: values,
                        concrete_args,
                    });
                    return Ok(None);
                }
                self.push_control(*callee_id, &values)?;
                self.park_current(TaskState::Ready);
                Ok(None)
            }
            // [E-Take]: the task reads the future behind the borrow, gives
            // up its turn and waits for the link.
            Operation::AwaitTake { .. } => {
                let mut values = self.eval_operands(arguments)?;
                let Value::Ref { place, .. } = values.remove(0) else {
                    return Err("`take` requires an exclusive borrow".to_string());
                };
                let Value::Future(link) = self.read_place(&place)? else {
                    return Err("`take` on a place that holds no future".to_string());
                };
                self.park_current(TaskState::WaitingTake { link, place });
                Ok(None)
            }
            Operation::AwaitNext(set_var, prod_id) => {
                let Value::TaskSet(set_id) =
                    self.stack.last().expect("an activation").slots[*set_var]
                else {
                    return Err("`await next` on non-task-set".to_string());
                };
                self.park_current(TaskState::WaitingNext {
                    set_id,
                    prod_id: *prod_id,
                });
                Ok(None)
            }
            Operation::RunControl(callee_id) => {
                let values = self.eval_operands(arguments)?;
                let callee = &program.controls[*callee_id];
                if callee.body.is_none() {
                    let mut concrete_args = Vec::with_capacity(values.len());
                    for v in &values {
                        concrete_args.push(self.deref_value(v)?);
                    }
                    if self.is_task_cancelled(self.current_task) && callee.is_cancellable() {
                        let param_is_ref: Vec<bool> = callee
                            .parameters
                            .iter()
                            .map(|p| matches!(p.ty, Type::Ref(_, _)))
                            .collect();
                        for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                            if !is_ref {
                                self.release_value_resources(arg);
                            }
                        }
                        let cancel_idx = callee
                            .contract
                            .iter()
                            .position(|a| a.name == "cancelled")
                            .expect("cancellable control has `cancelled`");
                        return Ok(Some(Ok((cancel_idx, Vec::new()))));
                    }
                    // The root of the run has no activation: it waits for the
                    // operation as an awaiting task does ([E-Run]).
                    let caller = self.current_task;
                    self.park_current(TaskState::WaitingRun);
                    let root_id = self.tasks.len();
                    self.tasks.push(Task {
                        stack: Vec::new(),
                        state: TaskState::WaitingHost {
                            callee: *callee_id,
                            arguments: values,
                            concrete_args,
                        },
                        member_of: None,
                        cancelled: false,
                    });
                    self.runs.push(TaskRun {
                        root_task: root_id,
                        caller_task: Some(caller),
                        tasks: vec![root_id],
                    });
                    self.current_task = root_id;
                    return Ok(None);
                }
                let caller = self.current_task;
                self.park_current(TaskState::WaitingRun);
                let root_id = self.tasks.len();
                let root_act = self.make_control_activation(*callee_id, &values)?;
                self.tasks.push(Task {
                    stack: Vec::new(),
                    state: TaskState::Ready,
                    member_of: None,
                    cancelled: false,
                });
                self.runs.push(TaskRun {
                    root_task: root_id,
                    caller_task: Some(caller),
                    tasks: vec![root_id],
                });
                self.stack = vec![root_act];
                self.current_task = root_id;
                self.has_turn = true;
                Ok(None)
            }
            Operation::Builtin { op, target, .. } => {
                let (alt, payload) = self.execute_builtin(*op, target.as_ref(), arguments)?;
                Ok(Some(Ok((alt, payload))))
            }
            Operation::Outcome(_) => {
                let val = self.eval_expr(&arguments[0])?;
                let Value::Outcome {
                    alternative,
                    payload,
                    ..
                } = val
                else {
                    return Err("`outcome` on non-outcome value".to_string());
                };
                Ok(Some(Ok((alternative, payload))))
            }
            Operation::Variant { borrow, .. } => match borrow {
                None => {
                    let val = self.eval_expr(&arguments[0])?;
                    let Value::Variant {
                        constructor,
                        fields,
                        ..
                    } = val
                    else {
                        return Err("variant decision on non-variant value".to_string());
                    };
                    Ok(Some(Ok((constructor, fields))))
                }
                Some(mode) => {
                    let val = self.eval_expr(&arguments[0])?;
                    let Value::Ref { place, .. } = val else {
                        return Err("borrowed variant decision requires a borrow".to_string());
                    };
                    let Value::Variant {
                        constructor,
                        fields,
                        ..
                    } = self.read_place(&place)?
                    else {
                        return Err("variant decision on non-variant value".to_string());
                    };
                    let refs = (0..fields.len())
                        .map(|fidx| Value::Ref {
                            mode: *mode,
                            place: place.with_step(RuntimeStep::VariantField(constructor, fidx)),
                            tag: 0,
                        })
                        .collect();
                    Ok(Some(Ok((constructor, refs))))
                }
            },
        }
    }

    fn step(&mut self) -> Result<Option<End>, String> {
        let (body, plan) = self.laid_out();
        let program = self.program;
        let current = self.current_body();
        let position = self.stack.last().expect("an activation").positions[current];
        let Some(statement) = body.bodies[current].statements.get(position) else {
            let last_kind = self
                .stack
                .last()
                .expect("an activation")
                .frames
                .last()
                .expect("a frame")
                .kind
                .clone();
            if let FrameKind::LexicalBoundary {
                site,
                parent_body,
                parent_pc,
                ..
            } = last_kind
            {
                let ended = self.top().frames.pop().expect("a frame");
                self.end_frame(&ended, (current, position));
                let top = self.top();
                if let Some(bit) = plan.bit[site][0] {
                    top.bits[bit] = true;
                }
                top.positions[parent_body] = parent_pc + 1;
                return Ok(None);
            }
            return Err("the end of a body".to_string());
        };
        if !selects(
            &statement.selector,
            plan,
            &self.stack.last().expect("an activation").bits,
        ) {
            self.top().positions[current] += 1;
            return Ok(None);
        }
        let command = statement.command.clone();
        match &command {
            Command::Bind { var, value } => {
                let val = if let Expr::TasksEmpty(_, _) = value {
                    let set_id = self.task_sets.len() as TaskSetId;
                    let owner_act_id = self.stack.last().expect("an activation").id;
                    self.task_sets.push(TaskSet {
                        owner_task: self.current_task,
                        owner_act_id,
                        members: Vec::new(),
                        done_queue: VecDeque::new(),
                    });
                    Value::TaskSet(set_id)
                } else {
                    self.eval_expr(value)?
                };
                let top = self.top();
                top.slots[*var] = val;
                top.positions[current] += 1;
            }
            Command::Assign { var, value } => {
                let val = self.eval_expr(value)?;
                let act = self.stack.last().expect("an activation");
                let existing = act.slots[*var].clone();
                if let Value::Ref { place, .. } = existing {
                    // [E-Assign]: what the borrow refers to is replaced,
                    // and the value that was there is destroyed.
                    if program.owns_future(body.vars[*var].ty.deref_type()) {
                        self.destroy(&self.read_place(&place)?);
                    }
                    self.write_place(&place, val)?;
                } else {
                    // The name is destroyed where it is available after
                    // the value has moved ([R4]); a moved name holds
                    // nothing that is its own.
                    if program.owns_future(&body.vars[*var].ty)
                        && plan.avail_at[current][position][*var]
                            .as_ref()
                            .is_some_and(|formula| selects(formula, plan, &act.bits))
                    {
                        self.destroy(&existing);
                    }
                    self.top().slots[*var] = val;
                }
                self.top().positions[current] += 1;
            }
            Command::Unpack { vars, value, .. } => {
                let Value::Struct { fields, .. } = self.eval_expr(value)? else {
                    return Err("unpacking non-struct".to_string());
                };
                let top = self.top();
                for (var, fval) in vars.iter().zip(fields) {
                    top.slots[*var] = fval;
                }
                top.positions[current] += 1;
            }
            Command::Capture {
                operation,
                arguments,
                ..
            } => {
                if let Some(res) = self.execute_operation(operation, arguments)? {
                    match res {
                        Err(end) => return Ok(Some(end)),
                        Ok((alt, payload)) => self.complete(alt, &payload)?,
                    }
                }
            }
            Command::AssignPlace { target, value } => {
                let val = self.eval_expr(value)?;
                let rplace = self.resolve_place(target)?;
                // [E-Assign]: the component that is replaced is destroyed.
                if program.owns_future(&target.ty) {
                    self.destroy(&self.read_place(&rplace)?);
                }
                self.write_place(&rplace, val)?;
                self.top().positions[current] += 1;
            }
            // [R2]: not evaluated.
            Command::Oblige(_) => self.top().positions[current] += 1,
            Command::Test { site, condition } => {
                let val = self.eval_expr(condition)?;
                let alternative = if matches!(val, Value::Bool(true)) {
                    0
                } else {
                    1
                };
                let top = self.top();
                if let Some(bit) = plan.bit[*site][alternative] {
                    top.bits[bit] = true;
                }
                top.positions[current] += 1;
            }
            Command::First { operands, .. } => return self.await_first(operands),
            Command::Decide {
                op_kind, arguments, ..
            } => {
                if let Some(res) = self.execute_operation(op_kind, arguments)? {
                    match res {
                        Err(end) => return Ok(Some(end)),
                        Ok((alt, payload)) => self.complete(alt, &payload)?,
                    }
                }
            }
            Command::Loop {
                body: inner,
                initial,
                ..
            } => {
                let values = self.eval_operands(initial)?;
                self.enter(*inner, &values);
            }
            Command::Boundary {
                site,
                body: b1,
                captures,
                contingency_vars,
                message_var,
                contingency: b2,
            } => {
                let cap_vals: Vec<Value> = captures
                    .iter()
                    .map(|&v| self.stack.last().unwrap().slots[v].clone())
                    .collect();
                let own_bits = plan.own[*b1].clone();
                let top = self.top();
                for bit in own_bits {
                    top.bits[bit] = false;
                }
                top.positions[*b1] = 0;
                top.frames.push(BodyFrame {
                    body: *b1,
                    kind: FrameKind::LexicalBoundary {
                        site: *site,
                        parent_body: current,
                        parent_pc: position,
                        captures: cap_vals,
                        contingency_body: *b2,
                        contingency_vars: contingency_vars.clone(),
                        message_var: *message_var,
                    },
                });
            }
            Command::Supervise {
                boundary,
                arguments,
            } => {
                let values = self.eval_operands(arguments)?;
                let b1_body = &program.boundaries[*boundary].body;
                let b1_plan = &self.boundary_plans[*boundary].0;
                let mut slots = vec![Value::Int(Int::zero()); b1_body.vars.len()];
                slots[..values.len()].clone_from_slice(&values);
                let id = self.alloc_act_id();
                self.stack.push(Activation {
                    id,
                    kind: ActKind::Boundary {
                        id: *boundary,
                        in_contingency: None,
                    },
                    slots,
                    bits: vec![false; b1_plan.bits],
                    positions: vec![0; b1_body.bodies.len()],
                    frames: vec![BodyFrame {
                        body: 0,
                        kind: FrameKind::Normal,
                    }],
                });
            }
            Command::Spawn {
                control,
                arguments,
                set,
            } => {
                let values = self.eval_operands(arguments)?;
                let Value::TaskSet(set_id) = self.stack.last().expect("an activation").slots[*set]
                else {
                    return Err("`spawn` into non-task-set".to_string());
                };
                if self
                    .config
                    .exhausts(self.task_sets[set_id as usize].members.len())
                {
                    return self.exhaust();
                }
                let member_act = self.make_control_activation(*control, &values)?;
                let tid = self.tasks.len();
                self.tasks.push(Task {
                    stack: vec![member_act],
                    state: TaskState::Ready,
                    member_of: Some(set_id),
                    cancelled: false,
                });
                self.task_sets[set_id as usize].members.push(tid);
                self.runs.last_mut().expect("a run").tasks.push(tid);
                self.top().positions[current] += 1;
            }
            Command::Cancel { set } => {
                let Value::TaskSet(set_id) = self.stack.last().expect("an activation").slots[*set]
                else {
                    return Err("`cancel` on non-task-set".to_string());
                };
                let members = self.task_sets[set_id as usize].members.clone();
                for mid in members {
                    self.tasks[mid].cancelled = true;
                }
                self.withdraw_cancelled_host_waits()?;
                self.top().positions[current] += 1;
            }
            Command::Again {
                body: target,
                arguments,
            } => {
                let values = self.eval_operands(arguments)?;
                while let Some(frame) = self.top().frames.pop() {
                    self.end_frame(&frame, (current, position));
                    if frame.body == *target {
                        break;
                    }
                }
                self.enter(*target, &values);
            }
            Command::Leave {
                alternative,
                payload,
            } => {
                let values = self.eval_operands(payload)?;
                if let Some(&bit) = plan.leave_bit.get(&(current, position)) {
                    self.top().bits[bit] = true;
                }
                while let Some(frame) = self.top().frames.pop() {
                    self.end_frame(&frame, (current, position));
                    if matches!(frame.kind, FrameKind::Loop) {
                        break;
                    }
                }
                let parent = self.current_body();
                let top = self.top();
                let statement = &body.bodies[parent].statements[top.positions[parent]];
                let Command::Loop { site, arms, .. } = &statement.command else {
                    return Err("a loop is left where no loop statement waits".to_string());
                };
                if let Some(bit) = plan.bit[*site][*alternative] {
                    top.bits[bit] = true;
                }
                for (var, val) in arms[*alternative].iter().zip(&values) {
                    top.slots[*var] = val.clone();
                }
                top.positions[parent] += 1;
            }
            Command::Exit {
                alternative,
                payload,
            } => {
                let values = self.eval_operands(payload)?;
                let frames = self.top().frames.clone();
                for frame in frames.iter().rev() {
                    self.end_frame(frame, (current, position));
                }
                let popped = self.stack.pop().expect("an activation");
                if self.stack.is_empty() {
                    let cur = self.current_task;
                    if let Some(set_id) = self.tasks[cur].member_of {
                        self.tasks[cur].state = TaskState::Done {
                            alternative: *alternative,
                            payload: values,
                        };
                        self.task_sets[set_id as usize].done_queue.push_back(cur);
                        self.has_turn = false;
                        return Ok(None);
                    }
                    if self.runs.len() > 1 {
                        let finished_run = self.runs.pop().expect("nested run");
                        self.tasks[cur].state = TaskState::Stopped;
                        let caller = finished_run.caller_task.expect("nested run has caller");
                        self.activate_task(caller);
                        self.complete(*alternative, &values)?;
                        return Ok(None);
                    }
                    let ActKind::Control(control_id) = popped.kind else {
                        return Err("boundary exited as control".to_string());
                    };
                    let mut observable = Vec::with_capacity(values.len());
                    for v in &values {
                        observable.push(self.deref_value(v)?);
                    }
                    let entry = &program.controls[control_id].contract[*alternative];
                    return Ok(Some(End::Done {
                        alternative: entry.name.clone(),
                        payload: observable,
                    }));
                }
                self.complete(*alternative, &values)?;
            }
            Command::Fault { message, .. } => {
                let Value::String(msg) = self.eval_expr(message)? else {
                    return Err("fault message is not a string".to_string());
                };
                return self.trigger_unwind(msg);
            }
            // [R2]: no code is generated for it.
            Command::Impossible => return Err("`⊥` has no behavior".to_string()),
            Command::Terminate(None) => {
                // The body of a named boundary ends; its supervisor goes on.
                let frames = self.top().frames.clone();
                for frame in frames.iter().rev() {
                    self.end_frame(frame, (current, position));
                }
                self.stack.pop();
                if self.stack.is_empty() {
                    return Err("`terminate` outside a body of a named boundary".to_string());
                }
                let caller_body = self.current_body();
                self.top().positions[caller_body] += 1;
            }
            Command::Terminate(Some(status)) => {
                // Every scope of the entry's activation ends
                // ([E-Contingency], [R4]).
                let frames = self.top().frames.clone();
                for frame in frames.iter().rev() {
                    self.end_frame(frame, (current, position));
                }
                self.stack.pop();
                return Ok(Some(End::Terminated(*status)));
            }
            Command::Escalate => {
                let lexical = self
                    .stack
                    .last()
                    .expect("an activation")
                    .frames
                    .iter()
                    .rev()
                    .find_map(|frame| match &frame.kind {
                        FrameKind::LexicalContingency { fault_message, .. } => {
                            Some(fault_message.clone())
                        }
                        _ => None,
                    });
                let message = match lexical {
                    Some(message) => message,
                    None => {
                        let ActKind::Boundary {
                            in_contingency: Some(message),
                            ..
                        } = self.stack.last().expect("an activation").kind.clone()
                        else {
                            return Err("`escalate` outside contingency".to_string());
                        };
                        message
                    }
                };
                return self.trigger_unwind(message);
            }
            Command::Recover { body: target_loop } => {
                // The loop starts again with its own parameters.
                let operands: Vec<Expr> = body.bodies[*target_loop]
                    .head
                    .as_ref()
                    .expect("a loop body")
                    .parameters
                    .iter()
                    .map(|var| Expr::Var(VarRef::Local(*var), body.vars[*var].ty.clone()))
                    .collect();
                let values = self.eval_operands(&operands)?;
                let mut found = false;
                while let Some(frame) = self.top().frames.pop() {
                    self.end_frame(&frame, (current, position));
                    if frame.body == *target_loop {
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Err("`recover` target loop not found".to_string());
                }
                self.enter(*target_loop, &values);
            }
        }
        Ok(None)
    }

    fn complete_waiting_host(&mut self, tid: usize) -> Result<Option<End>, String> {
        let TaskState::WaitingHost {
            callee,
            arguments,
            concrete_args,
        } = std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
        else {
            unreachable!();
        };
        let root = self.tasks[tid].stack.is_empty();
        match self.host_completion(callee, &arguments, concrete_args)? {
            HostStep::Failed(detail) => return Ok(Some(End::HostFailed(detail))),
            HostStep::Fault(message) if root => {
                self.resume_run_caller(tid);
                return self.trigger_unwind(message);
            }
            HostStep::Fault(message) => self.tasks[tid].state = TaskState::HostFault(message),
            HostStep::Returned(index, payload) if root => {
                self.finish_extern_root(tid, index, &payload)?
            }
            HostStep::Returned(index, payload) => {
                self.stack = std::mem::take(&mut self.tasks[tid].stack);
                self.current_task = tid;
                self.complete(index, &payload)?;
                self.tasks[tid].stack = std::mem::take(&mut self.stack);
            }
        }
        Ok(None)
    }

    fn host_completion(
        &mut self,
        callee: ControlId,
        arguments: &[Value],
        concrete_args: Vec<Value>,
    ) -> Result<HostStep, String> {
        let callee_ctrl = &self.program.controls[callee];
        let answer = match self.host.call(callee_ctrl, &concrete_args, self.config) {
            Ok(answer) => answer,
            Err(detail) => return Ok(HostStep::Failed(detail)),
        };
        let (name, payload) = match answer.completion {
            Completion::Returned {
                alternative,
                payload,
            } => (alternative, payload),
            Completion::Fault(message) => {
                if !callee_ctrl.faults {
                    return Err(format!(
                        "host fault from {} without faults",
                        callee_ctrl.name
                    ));
                }
                self.host_writes(callee, arguments, &answer.writes)?;
                if !callee_ctrl.is_pure(self.program) {
                    self.trace.push(Event {
                        control: callee_ctrl.name.clone(),
                        arguments: concrete_args,
                        completion: Completion::Fault(message.clone()),
                    });
                }
                return Ok(HostStep::Fault(message));
            }
        };
        let Some(index) = callee_ctrl
            .contract
            .iter()
            .position(|entry| entry.name == name)
        else {
            return Err(format!(
                "`{}` answered `{}`, which its contract does not list",
                callee_ctrl.name, name
            ));
        };
        self.host_writes(callee, arguments, &answer.writes)?;
        let callee_ctrl = &self.program.controls[callee];
        let fields = &callee_ctrl.contract[index].fields;
        if payload.len() != fields.len() {
            return Err(format!(
                "`{}` answered a payload of the wrong shape",
                callee_ctrl.name
            ));
        }
        let arith = self.arith;
        let payload: Vec<Value> = payload
            .iter()
            .zip(fields)
            .map(|(value, field)| {
                lend(arguments, arith.normalize(value, &field.ty), &|at| {
                    self.read_place(at)
                })
            })
            .collect::<Result<_, _>>()?;
        if !callee_ctrl.is_pure(self.program) {
            let mut concrete_payload = Vec::with_capacity(payload.len());
            for v in &payload {
                concrete_payload.push(self.deref_value(v)?);
            }
            self.trace.push(Event {
                control: callee_ctrl.name.clone(),
                arguments: concrete_args,
                completion: Completion::Returned {
                    alternative: name,
                    payload: concrete_payload,
                },
            });
        }
        Ok(HostStep::Returned(index, payload))
    }

    fn step_scheduler(&mut self) -> Result<Option<End>, String> {
        if self.has_turn {
            return self.step();
        }
        let top_run_root = self.runs.last().expect("a run").root_task;
        self.turns_taken += 1;
        if !self.is_task_cancelled(top_run_root) && self.host.should_cancel_root(self.turns_taken) {
            self.tasks[top_run_root].cancelled = true;
            self.withdraw_cancelled_host_waits()?;
            if self.has_turn {
                // The withdrawal ended the run of an extern root ([E-Run]).
                return Ok(None);
            }
        }

        let run_tasks = self.runs.last().expect("a run").tasks.clone();
        let mut ready = Vec::new();
        for &tid in &run_tasks {
            // [E-First]: ready from the first step at which an operand is
            // complete or the task is cancelled; the host withdraws the
            // operations of the form at that step.
            if let TaskState::WaitingFirst { parts } = &self.tasks[tid].state
                && (self.first_complete(parts) || self.is_task_cancelled(tid))
            {
                let TaskState::WaitingFirst { mut parts } =
                    std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
                else {
                    unreachable!();
                };
                self.withdraw_first(&mut parts);
                self.tasks[tid].state = TaskState::FirstReady {
                    parts,
                    then: FirstThen::Select,
                };
            }
            match self.tasks[tid].state {
                TaskState::Ready | TaskState::HostFault(_) | TaskState::FirstReady { .. } => {
                    ready.push(tid);
                }
                TaskState::WaitingNext { set_id, .. } => {
                    let set = &self.task_sets[set_id as usize];
                    if set.members.is_empty() || !set.done_queue.is_empty() {
                        ready.push(tid);
                    }
                }
                // [E-Take]: the task waits while the link is open and the
                // task is not cancelled.
                TaskState::WaitingTake { link, .. } => {
                    let open = matches!(
                        self.links.borrow().get(link as usize),
                        Some(Some(Link::Open))
                    );
                    if !open || self.is_task_cancelled(tid) {
                        ready.push(tid);
                    }
                }
                _ => {}
            }
        }
        if !ready.is_empty() {
            let choice = self.host.pick_turn(ready.len()) % ready.len();
            let tid = ready[choice];
            if let TaskState::HostFault(message) = &self.tasks[tid].state {
                let message = message.clone();
                self.activate_task(tid);
                return self.trigger_unwind(message);
            }
            if matches!(self.tasks[tid].state, TaskState::FirstReady { .. }) {
                return self.first_turn(tid);
            }
            if let TaskState::WaitingTake { place, .. } = &self.tasks[tid].state {
                // [E-Take]: the task has the turn again and reads the
                // future behind the borrow.
                let place = place.clone();
                self.activate_task(tid);
                let Value::Future(link) = self.read_place(&place)? else {
                    return Err("`take` on a place that holds no future".to_string());
                };
                let taken = {
                    let mut links = self.links.borrow_mut();
                    match links.get_mut(link as usize) {
                        Some(state @ Some(Link::Full(_))) => match state.replace(Link::Spent) {
                            Some(Link::Full(value)) => Some((0, vec![value])),
                            _ => None,
                        },
                        Some(Some(Link::Spent)) => Some((1, Vec::new())),
                        // Nothing was given: the task is cancelled.
                        Some(Some(Link::Open)) => Some((2, Vec::new())),
                        _ => None,
                    }
                };
                let Some((alternative, payload)) = taken else {
                    return Err(format!("`take` on the link {link}, which has no future"));
                };
                self.complete(alternative, &payload)?;
                return Ok(None);
            }
            if let TaskState::WaitingNext { set_id, prod_id } = self.tasks[tid].state {
                self.activate_task(tid);
                if self.task_sets[set_id as usize].members.is_empty() {
                    let empty_idx = self.program.controls[prod_id].contract.len();
                    self.complete(empty_idx, &[])?;
                } else {
                    let done_tid = self.task_sets[set_id as usize]
                        .done_queue
                        .pop_front()
                        .expect("done member");
                    self.task_sets[set_id as usize]
                        .members
                        .retain(|&m| m != done_tid);
                    let prev =
                        std::mem::replace(&mut self.tasks[done_tid].state, TaskState::Stopped);
                    let TaskState::Done {
                        alternative,
                        payload,
                    } = prev
                    else {
                        unreachable!();
                    };
                    self.complete(alternative, &payload)?;
                }
                return Ok(None);
            }
            self.activate_task(tid);
            return Ok(None);
        }

        // The operations of the host that tasks wait for, by task and, at
        // `await first`, in written order ([E-Turn]).
        let mut waiting: Vec<(usize, Option<usize>)> = Vec::new();
        for &tid in &run_tasks {
            match &self.tasks[tid].state {
                TaskState::WaitingHost { .. } => waiting.push((tid, None)),
                TaskState::WaitingFirst { parts } => {
                    for (index, part) in parts.iter().enumerate() {
                        if matches!(part, FirstPart::Host { .. }) {
                            waiting.push((tid, Some(index)));
                        }
                    }
                }
                _ => {}
            }
        }
        if waiting.is_empty() {
            // [E-Rest]: the run is at rest, and the host cancelled no root.
            if run_tasks.iter().any(|&tid| {
                matches!(
                    self.tasks[tid].state,
                    TaskState::WaitingTake { .. } | TaskState::WaitingFirst { .. }
                )
            }) {
                return Ok(Some(End::Deadlocked));
            }
            return Ok(Some(End::HostFailed(
                "no ready or waiting task in run".to_string(),
            )));
        }
        let descriptors: Vec<(&Control, &[Value])> = waiting
            .iter()
            .map(|&(tid, operand)| match (&self.tasks[tid].state, operand) {
                (
                    TaskState::WaitingHost {
                        callee,
                        concrete_args,
                        ..
                    },
                    None,
                ) => (&self.program.controls[*callee], concrete_args.as_slice()),
                (TaskState::WaitingFirst { parts }, Some(index)) => match &parts[index] {
                    FirstPart::Host {
                        callee,
                        concrete_args,
                        ..
                    } => (&self.program.controls[*callee], concrete_args.as_slice()),
                    _ => unreachable!(),
                },
                _ => unreachable!(),
            })
            .collect();
        let widx = self.host.pick_waiting(&descriptors) % waiting.len();
        let (chosen, operand) = waiting[widx];
        match operand {
            None => self.complete_waiting_host(chosen),
            Some(index) => self.complete_first_host(chosen, index),
        }
    }

    /// [E-First]: the host completes the operation of the operand `index`
    /// and withdraws every other operation of the form that it started.
    fn complete_first_host(&mut self, tid: usize, index: usize) -> Result<Option<End>, String> {
        let TaskState::WaitingFirst { mut parts } =
            std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
        else {
            unreachable!();
        };
        let FirstPart::Host {
            callee,
            arguments,
            concrete_args,
        } = std::mem::replace(&mut parts[index], FirstPart::Withdrawn)
        else {
            unreachable!();
        };
        let step = self.host_completion(callee, &arguments, concrete_args)?;
        self.withdraw_first(&mut parts);
        let then = match step {
            HostStep::Failed(detail) => return Ok(Some(End::HostFailed(detail))),
            HostStep::Fault(message) => FirstThen::Fault(message),
            HostStep::Returned(alternative, payload) => {
                self.stack = std::mem::take(&mut self.tasks[tid].stack);
                self.current_task = tid;
                self.complete_first(Some(index), alternative, &payload)?;
                self.tasks[tid].stack = std::mem::take(&mut self.stack);
                FirstThen::Completed
            }
        };
        self.tasks[tid].state = TaskState::FirstReady { parts, then };
        Ok(None)
    }

    /// [E-First]: a task whose `await first` is ready has the turn: it reads
    /// the futures of its `take` operands again, and exactly one site
    /// completes.
    fn first_turn(&mut self, tid: usize) -> Result<Option<End>, String> {
        let TaskState::FirstReady { parts, then } =
            std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
        else {
            unreachable!();
        };
        self.activate_task(tid);
        let mut links = Vec::with_capacity(parts.len());
        for part in &parts {
            links.push(match part {
                FirstPart::Take { place, .. } => {
                    let Value::Future(link) = self.read_place(place)? else {
                        return Err("`take` on a place that holds no future".to_string());
                    };
                    Some(link)
                }
                _ => None,
            });
        }
        match then {
            FirstThen::Completed => return Ok(None),
            FirstThen::Fault(message) => return self.trigger_unwind(message),
            FirstThen::Select => {}
        }
        for (index, (part, link)) in parts.iter().zip(links).enumerate() {
            match part {
                FirstPart::Take { .. } => {
                    let link = link.expect("a `take` reads its link");
                    let taken = {
                        let mut links = self.links.borrow_mut();
                        match links.get_mut(link as usize) {
                            Some(state @ Some(Link::Full(_))) => match state.replace(Link::Spent) {
                                Some(Link::Full(value)) => Some((0, vec![value])),
                                _ => None,
                            },
                            Some(Some(Link::Spent)) => Some((1, Vec::new())),
                            Some(Some(Link::Open)) => None,
                            _ => {
                                return Err(format!(
                                    "`take` on the link {link}, which has no future"
                                ));
                            }
                        }
                    };
                    if let Some((alternative, payload)) = taken {
                        self.complete_first(Some(index), alternative, &payload)?;
                        return Ok(None);
                    }
                }
                FirstPart::Next { set_id, prod_id } => {
                    let set = *set_id as usize;
                    if self.task_sets[set].members.is_empty() {
                        let empty_idx = self.program.controls[*prod_id].contract.len();
                        self.complete_first(Some(index), empty_idx, &[])?;
                        return Ok(None);
                    }
                    if let Some(done_tid) = self.task_sets[set].done_queue.pop_front() {
                        self.task_sets[set].members.retain(|&m| m != done_tid);
                        let prev =
                            std::mem::replace(&mut self.tasks[done_tid].state, TaskState::Stopped);
                        let TaskState::Done {
                            alternative,
                            payload,
                        } = prev
                        else {
                            unreachable!();
                        };
                        self.complete_first(Some(index), alternative, &payload)?;
                        return Ok(None);
                    }
                }
                FirstPart::Host { .. } | FirstPart::Withdrawn => {}
            }
        }
        if !self.is_task_cancelled(tid) {
            return Err(
                "`await first` has the turn, no operand is complete and the task is not cancelled"
                    .to_string(),
            );
        }
        self.complete_first(None, 0, &[])?;
        Ok(None)
    }
}

fn update_nested_erased(
    current: &mut Value,
    steps: &[RuntimeStep],
    new_val: Value,
) -> Result<(), String> {
    let (first, rest) = steps.split_first().expect("non-empty steps");
    match first {
        RuntimeStep::Field(fidx) => {
            let Value::Struct { fields, .. } = current else {
                return Err("field assignment on non-struct".to_string());
            };
            if rest.is_empty() {
                fields[*fidx] = new_val;
                Ok(())
            } else {
                update_nested_erased(&mut fields[*fidx], rest, new_val)
            }
        }
        RuntimeStep::Index(idx) => {
            let Value::Vector(items) = current else {
                return Err("index assignment on non-vector".to_string());
            };
            let Some(elem) = items.get_mut(*idx) else {
                return Err("out-of-bounds index assignment".to_string());
            };
            if rest.is_empty() {
                *elem = new_val;
                Ok(())
            } else {
                update_nested_erased(elem, rest, new_val)
            }
        }
        RuntimeStep::VariantField(cidx, fidx) => {
            let Value::Variant {
                constructor,
                fields,
                ..
            } = current
            else {
                return Err("variant field assignment on non-variant".to_string());
            };
            if *constructor != *cidx || *fidx >= fields.len() {
                return Err("variant constructor mismatch".to_string());
            }
            if rest.is_empty() {
                fields[*fidx] = new_val;
                Ok(())
            } else {
                update_nested_erased(&mut fields[*fidx], rest, new_val)
            }
        }
        RuntimeStep::MapValue(key) => {
            let Value::Map(entries) = current else {
                return Err("map value assignment on non-map".to_string());
            };
            let Some(val) = entries.get_mut(key) else {
                return Err("dangling map value borrow".to_string());
            };
            if rest.is_empty() {
                *val = new_val;
                Ok(())
            } else {
                update_nested_erased(val, rest, new_val)
            }
        }
        RuntimeStep::MapKey(_) => Err("cannot assign through a map key borrow".to_string()),
        RuntimeStep::Range(_, _) => Err("cannot assign through a slice".to_string()),
        // A cell is the value it holds ([E-Cell]).
        RuntimeStep::Contents => {
            if rest.is_empty() {
                *current = new_val;
                Ok(())
            } else {
                update_nested_erased(current, rest, new_val)
            }
        }
    }
}

/// Runs the control `entry` on `arguments` under the erased semantics.
pub fn run(
    program: &Program,
    entry: &str,
    arguments: Vec<Value>,
    host: &mut dyn Host,
    config: &Config,
) -> Run {
    // A control with callable parameters runs as its closed instances
    // (section 4.3 of the core).
    let closed = crate::closing::closed(program);
    let program = &*closed;
    let refuse = |detail: String| Run {
        end: End::NotAnExecution(detail),
        trace: Vec::new(),
        steps: 0,
        links: 0,
        left: Vec::new(),
    };
    let Some(usize_bits) = (32..=64)
        .find(|bits| Int::power_of_two(*bits).minus(&Int::from_u64(1)) == config.usize_max)
    else {
        return refuse("no machine word has that greatest `usize`".to_string());
    };
    let Some(id) = program.control(entry) else {
        return refuse(format!("`{entry}` is not a control"));
    };
    let control = &program.controls[id];
    if control.body.is_none() {
        return refuse(format!("`{entry}` is an extern control"));
    }
    if control.takes_callable() {
        return refuse(format!(
            "`{entry}` takes a callable parameter, and is invoked only by a decision or a capture in a defined control ([W14])"
        ));
    }
    if let Some(found) = crate::oracle::entry_link_end(program, control) {
        return refuse(found);
    }
    if arguments.len() != control.parameters.len() {
        return refuse(format!(
            "({}) are not arguments of `{entry}`",
            list(&arguments)
        ));
    }
    let control_plans: Vec<Option<Plan>> = program
        .controls
        .iter()
        .map(|c| {
            c.body
                .as_ref()
                .map(|b| plan(program, b, c.parameters.len()))
        })
        .collect();
    let boundary_plans: Vec<(Plan, Plan)> = program
        .boundaries
        .iter()
        .map(|b| {
            (
                plan(program, &b.body, b.parameters.len()),
                plan(program, &b.contingency, b.retains.len() + 1),
            )
        })
        .collect();
    let frames = StorageRequests::new(config);
    let arith = Arith {
        frames: &frames,
        program,
        usize_bits,
    };
    let normalized_args: Vec<Value> = arguments
        .iter()
        .zip(&control.parameters)
        .map(|(value, parameter)| arith.normalize(value, &parameter.ty))
        .collect();
    let mut machine = Machine {
        program,
        config,
        arith,
        control_plans: &control_plans,
        boundary_plans: &boundary_plans,
        host,
        entry_slots: Vec::new(),
        next_act_id: 1,
        stack: Vec::new(),
        tasks: vec![Task {
            stack: Vec::new(),
            state: TaskState::Ready,
            member_of: None,
            cancelled: false,
        }],
        task_sets: Vec::new(),
        links: RefCell::new(Vec::new()),
        undefined: RefCell::new(None),
        runs: vec![TaskRun {
            root_task: 0,
            caller_task: None,
            tasks: vec![0],
        }],
        current_task: 0,
        has_turn: true,
        turns_taken: 0,
        exhausted: false,
        trace: Vec::new(),
    };
    let wrapped_args: Vec<Value> = normalized_args
        .into_iter()
        .zip(&control.parameters)
        .map(|(v, p)| machine.wrap_entry_arg(v, &p.ty))
        .collect();
    let mut steps = 0;
    let end = if machine.push_control(id, &wrapped_args).is_err() {
        End::Exhausted
    } else {
        loop {
            if steps >= config.fuel {
                break End::OutOfFuel;
            }
            steps += 1;
            let stepped = machine.step_scheduler();
            if let Some(detail) = machine.undefined.borrow_mut().take() {
                break End::Undefined(detail);
            }
            match stepped {
                Ok(None) => {}
                Ok(Some(end)) => break end,
                Err(_) if machine.exhausted || frames.refused() => break End::Exhausted,
                Err(detail) => break End::Undefined(detail),
            }
        }
    };
    let links = machine.links.borrow().iter().flatten().count();
    Run {
        end,
        trace: machine.trace,
        steps,
        links,
        left: machine.entry_slots,
    }
}

/// The semantics runs the closed program (section 4.3 of the core), in
/// which no body calls a callable parameter ([`crate::closing`]).
fn closed_away() -> ! {
    unreachable!("a run is of the closed program")
}

/// A text as the vector of the bytes that encode its scalars in UTF-8, one
/// scalar after another ([E-Bytes], [E-Text]); any other value as it is.
/// The oracle takes the bytes that the text is stored as; this encodes each
/// scalar by the table of the encoding, so the two are compared on every
/// run of a byte view.
fn encoded(value: Value) -> Value {
    let Value::String(text) = value else {
        return value;
    };
    let mut bytes = Vec::with_capacity(text.len());
    for scalar in text.chars().map(u32::from) {
        let (lead, following) = match scalar {
            0..=0x7F => (scalar, 0),
            0x80..=0x7FF => (0xC0 | scalar >> 6, 1),
            0x800..=0xFFFF => (0xE0 | scalar >> 12, 2),
            _ => (0xF0 | scalar >> 18, 3),
        };
        bytes.push(lead);
        for rest in (0..following).rev() {
            bytes.push(0x80 | (scalar >> (6 * rest) & 0x3F));
        }
    }
    Value::Vector(
        bytes
            .into_iter()
            .map(|byte| Value::Int(Int::from_u64(u64::from(byte))))
            .collect(),
    )
}

/// The bytes of a vector of `u8`.
fn byte_values(value: &Value) -> Result<Vec<u8>, String> {
    let Value::Vector(items) = value else {
        return Err("bytes are read of a value that is no vector".to_string());
    };
    items
        .iter()
        .map(|item| match item {
            Value::Int(byte) => byte.to_i128().and_then(|byte| u8::try_from(byte).ok()),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(|| "a vector of bytes holds a value that is no byte".to_string())
}

/// The length of the longest prefix of `bytes` that is well-formed UTF-8,
/// and the scalars that the prefix encodes, by the table of [E-AsText]:
/// the first byte of a sequence says how many follow and between which
/// bounds the second lies, and the others lie from 80 through BF. The
/// oracle asks the standard library; this reads the table, so the two are
/// compared on every run of `as_text`.
fn well_formed(bytes: &[u8]) -> (usize, Vec<u32>) {
    let mut scalars = Vec::new();
    let mut at = 0;
    while let Some(&lead) = bytes.get(at) {
        let (low, high, following, head) = match lead {
            0x00..=0x7F => (0x00, 0x00, 0, lead),
            0xC2..=0xDF => (0x80, 0xBF, 1, lead & 0x1F),
            0xE0 => (0xA0, 0xBF, 2, lead & 0x0F),
            0xE1..=0xEC | 0xEE..=0xEF => (0x80, 0xBF, 2, lead & 0x0F),
            0xED => (0x80, 0x9F, 2, lead & 0x0F),
            0xF0 => (0x90, 0xBF, 3, lead & 0x07),
            0xF1..=0xF3 => (0x80, 0xBF, 3, lead & 0x07),
            0xF4 => (0x80, 0x8F, 3, lead & 0x07),
            _ => break,
        };
        let Some(rest) = bytes.get(at + 1..at + 1 + following) else {
            break;
        };
        let second = rest.first().is_none_or(|byte| (low..=high).contains(byte));
        let others = rest.iter().skip(1).all(|byte| (0x80..=0xBF).contains(byte));
        if !(second && others) {
            break;
        }
        scalars.push(rest.iter().fold(u32::from(head), |scalar, byte| {
            scalar << 6 | u32::from(byte & 0x3F)
        }));
        at += 1 + following;
    }
    (at, scalars)
}

/// A vector of `u8` as the text that its bytes encode ([E-AsText]): each
/// scalar decoded by the table, where [`encoded`] goes the other way.
fn decoded(value: &Value) -> Result<Value, String> {
    let bytes = byte_values(value)?;
    let (prefix, scalars) = well_formed(&bytes);
    if prefix != bytes.len() {
        return Err("bytes read as text are no text".to_string());
    }
    scalars
        .into_iter()
        .map(char::from_u32)
        .collect::<Option<String>>()
        .map(Value::String)
        .ok_or_else(|| "bytes read as text hold a value that is no scalar".to_string())
}
