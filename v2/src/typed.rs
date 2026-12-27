//! The typed core.
//!
//! `resolve` produces this form from the syntax tree. Every name is an index,
//! every expression has its type, and a type is never raw text once resolved.
//! The oracle runs this form, and the checker of phase 3 judges it.

use crate::int::Int;
use std::fmt;

pub(crate) mod guarded_merge;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum IntType {
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    Usize,
}

impl IntType {
    pub const ALL: [IntType; 9] = [
        IntType::U8,
        IntType::U16,
        IntType::U32,
        IntType::U64,
        IntType::I8,
        IntType::I16,
        IntType::I32,
        IntType::I64,
        IntType::Usize,
    ];

    pub fn name(self) -> &'static str {
        match self {
            IntType::U8 => "u8",
            IntType::U16 => "u16",
            IntType::U32 => "u32",
            IntType::U64 => "u64",
            IntType::I8 => "i8",
            IntType::I16 => "i16",
            IntType::I32 => "i32",
            IntType::I64 => "i64",
            IntType::Usize => "usize",
        }
    }

    pub fn from_name(name: &str) -> Option<IntType> {
        IntType::ALL.into_iter().find(|ty| ty.name() == name)
    }

    pub fn is_signed(self) -> bool {
        matches!(
            self,
            IntType::I8 | IntType::I16 | IntType::I32 | IntType::I64
        )
    }

    /// The least and the greatest value of the type. The greatest `usize` is
    /// a parameter of the run: the fact logic bounds it and does not fix it
    /// ([A2]).
    pub fn bounds(self, usize_max: &Int) -> (Int, Int) {
        let unsigned = |bits: u32| {
            (
                Int::zero(),
                Int::power_of_two(bits).minus(&Int::from_u64(1)),
            )
        };
        let signed = |bits: u32| {
            let half = Int::power_of_two(bits - 1);
            (half.negate(), half.minus(&Int::from_u64(1)))
        };
        match self {
            IntType::U8 => unsigned(8),
            IntType::U16 => unsigned(16),
            IntType::U32 => unsigned(32),
            IntType::U64 => unsigned(64),
            IntType::I8 => signed(8),
            IntType::I16 => signed(16),
            IntType::I32 => signed(32),
            IntType::I64 => signed(64),
            IntType::Usize => (Int::zero(), usize_max.clone()),
        }
    }

    /// The bounds that do not depend on the target, for literals: a `usize`
    /// literal must fit the narrowest address width.
    pub fn literal_bounds(self) -> (Int, Int) {
        self.bounds(&Int::power_of_two(32).minus(&Int::from_u64(1)))
    }
}

pub type FunctionId = usize;
pub type ControlId = usize;
pub type VarId = usize;
pub type SiteId = usize;
pub type BodyId = usize;
pub type StructId = usize;
pub type VariantId = usize;
pub type ResourceId = usize;
pub type OutcomeId = usize;
pub type BoundaryId = usize;

/// Usage kind of a type (`docs/v2/core.md` section 4.1, `copy < drop < must`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    Copy,
    Drop,
    Must,
}

impl ResourceDef {
    /// [T3]: a type of the kind `copy` or `drop` is fault-releasable, and a
    /// resource where its declaration says so.
    pub fn is_fault_releasable(&self) -> bool {
        self.on_fault_release || self.kind != Kind::Must
    }
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Copy => "copy",
            Kind::Drop => "drop",
            Kind::Must => "must",
        }
    }
}

/// `f32` and `f64`: IEEE 754 binary32 and binary64 ([E-Float]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum FloatType {
    F32,
    F64,
}

/// A value of `f32` or `f64` ([E-Float]): the bits of its binary64 form. A
/// value of `f32` is one that binary32 holds, widened, which is exact. No
/// step tells two NaNs apart, so every NaN is one value, [`Float::NAN`], and
/// equal values have equal bits.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Float(u64);

impl Float {
    /// The one NaN of the core, the quiet NaN of positive sign.
    pub const NAN: Float = Float(0x7FF8_0000_0000_0000);

    pub fn new(value: f64) -> Float {
        if value.is_nan() {
            Float::NAN
        } else {
            Float(value.to_bits())
        }
    }

    pub fn from_bits(bits: u64) -> Float {
        Float::new(f64::from_bits(bits))
    }

    pub fn bits(self) -> u64 {
        self.0
    }

    pub fn value(self) -> f64 {
        f64::from_bits(self.0)
    }

    /// IEEE's comparison ([E-Float]): false where either is NaN, but `≠`,
    /// which is the negation of `=`. A value of `f32` compares as its
    /// widening does.
    pub fn compare(self, cmp: Comparison, other: Float) -> bool {
        let (a, b) = (self.value(), other.value());
        match cmp {
            Comparison::Equal => a == b,
            Comparison::NotEqual => a != b,
            Comparison::Less => a < b,
            Comparison::LessEqual => a <= b,
            Comparison::Greater => a > b,
            Comparison::GreaterEqual => a >= b,
        }
    }

    /// `total_order` (section 6.6 of the core): NaN after every number and
    /// equal to itself, `-0.0` before `0.0`, the numbers otherwise by value.
    pub fn total_order(self, other: Float) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let (a, b) = (self.value(), other.value());
        match (a.is_nan(), b.is_nan()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => a
                .partial_cmp(&b)
                .expect("numbers")
                .then_with(|| b.is_sign_negative().cmp(&a.is_sign_negative())),
        }
    }

    /// The integer that the value truncated toward zero is, where the value
    /// is a number ([E-Float], the decision of section 6.6).
    pub fn truncated(self) -> Option<Int> {
        let value = self.value();
        if !value.is_finite() {
            return None;
        }
        let whole = value.trunc();
        // Every finite binary64 whose magnitude is below 2^127 is an integer
        // that `i128` holds exactly once truncated; larger ones are no value
        // of any integer type.
        if whole.abs() >= 2f64.powi(127) {
            return None;
        }
        Some(Int::from_i128(whole as i128))
    }
}

impl FloatType {
    pub const ALL: [FloatType; 2] = [FloatType::F32, FloatType::F64];

    pub fn name(self) -> &'static str {
        match self {
            FloatType::F32 => "f32",
            FloatType::F64 => "f64",
        }
    }

    pub fn from_name(name: &str) -> Option<FloatType> {
        FloatType::ALL.into_iter().find(|ty| ty.name() == name)
    }

    /// The value of this type nearest to `value`, ties to even.
    pub fn round(self, value: Float) -> Float {
        match self {
            FloatType::F64 => value,
            FloatType::F32 => Float::new(f64::from(value.value() as f32)),
        }
    }

    /// The value of this type nearest to the integer `n`, ties to even
    /// ([E-Float]). Rust's conversions round so, and from `i128` straight to
    /// `f32` there is no second rounding.
    pub fn from_int(self, n: &Int) -> Float {
        let n = n.to_i128().expect("a value of an integer type");
        match self {
            FloatType::F64 => Float::new(n as f64),
            FloatType::F32 => Float::new(f64::from(n as f32)),
        }
    }

    /// The literal `text` at this type: the value nearest to the decimal
    /// number it writes, or nothing where that is not finite ([C1]). Rust
    /// rounds a parse correctly, and parses an `f32` directly.
    pub fn literal(self, text: &str) -> Option<Float> {
        let value = match self {
            FloatType::F64 => text.parse::<f64>().ok()?,
            FloatType::F32 => f64::from(text.parse::<f32>().ok()?),
        };
        value.is_finite().then(|| Float::new(value))
    }

    /// `a ⊕ b` at this type, as IEEE 754 gives it ([E-Float]). `Remainder`
    /// is no float operator ([C1]).
    pub fn apply(self, op: Arithmetic, a: Float, b: Float) -> Float {
        match self {
            FloatType::F64 => {
                let (x, y) = (a.value(), b.value());
                Float::new(match op {
                    Arithmetic::Add => x + y,
                    Arithmetic::Subtract => x - y,
                    Arithmetic::Multiply => x * y,
                    Arithmetic::Divide => x / y,
                    Arithmetic::Remainder => unreachable!("no remainder of floats"),
                })
            }
            FloatType::F32 => {
                let (x, y) = (a.value() as f32, b.value() as f32);
                Float::new(f64::from(match op {
                    Arithmetic::Add => x + y,
                    Arithmetic::Subtract => x - y,
                    Arithmetic::Multiply => x * y,
                    Arithmetic::Divide => x / y,
                    Arithmetic::Remainder => unreachable!("no remainder of floats"),
                }))
            }
        }
    }

    /// `-a`: the value with the other sign.
    pub fn negate(self, a: Float) -> Float {
        Float::new(-a.value())
    }

    /// The text of a value of this type: the shortest decimal that reads
    /// back as it, as a literal does, and `NaN`, `inf` and `-inf`.
    pub fn display(self, a: Float) -> String {
        match self {
            FloatType::F64 => format!("{:?}", a.value()),
            FloatType::F32 => format!("{:?}", a.value() as f32),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum BorrowMode {
    Shared,
    Exclusive,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Type {
    Bool,
    Int(IntType),
    /// `f32` or `f64` ([E-Float]).
    Float(FloatType),
    String,
    /// Unresolved named type in `syntax::Program` before `resolve::resolve`.
    Named(String),
    /// Unresolved `outcome⟨name⟩` in `syntax::Program` before `resolve::resolve`.
    OutcomeNamed(String),
    /// Unresolved `tasks⟨f⟩` in `syntax::Program` before `resolve::resolve`.
    TasksNamed(String),
    /// Unresolved `S⟨τ̄⟩`, a generic struct or variant applied to types. It
    /// stands in the surface until the instance is made ([U24] of the
    /// surface) and never reaches `resolve::resolve`.
    Applied(String, Vec<Type>),
    Struct(StructId, String),
    Variant(VariantId, String),
    Resource(ResourceId, String),
    Vector(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Outcome(OutcomeId, String),
    Tasks(ControlId, String),
    Ref(BorrowMode, Box<Type>),
    /// `box⟨τ⟩`: a `τ` in storage of its own ([E-Box]). Its values are those
    /// of `τ`; a place of this type is read, lent and decided as the `τ`
    /// inside it ([C1]).
    Box(Box<Type>),
    /// `cell⟨τ⟩`: one value of `τ`, its contents, which an opening
    /// `&~open(p)` lends exclusively through any borrow of the cell
    /// ([E-Cell], [E-Open], [B6]). Its values are those of `τ`; the
    /// contents are a place of their own and no part of the cell's.
    Cell(Box<Type>),
    /// `promise⟨τ⟩`: the end of a link that gives a value of `τ`, of the
    /// kind `must`: `give` or `abandon` consumes it ([E-Promise], [TK8]).
    Promise(Box<Type>),
    /// `future⟨τ⟩`: the end of a link that waits, of the kind `drop`; a
    /// task awaits `take` on an exclusive borrow of it ([E-Take]). It
    /// leaves its link where it is destroyed ([T2]).
    Future(Box<Type>),
    /// `(τ̄) → τ` or `(τ̄) ■ K`: the type of a callable parameter of a control,
    /// and of nothing else ([W14]).
    Callable(Box<Callable>),
}

/// A callable type ([W14]): the types of its parameters, and the result of a
/// function or the contract of a control.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Callable {
    pub parameters: Vec<Type>,
    pub result: CallableResult,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CallableResult {
    /// `(τ̄) → τ`: a function to `τ`.
    Function(Type),
    /// `(τ̄) ■ K`: a control with the contract `K`, each alternative with the
    /// names and the types of its payload fields. `K` has no condition.
    Control(Vec<(String, Vec<(String, Type)>)>),
}

impl Callable {
    /// The contract of a control type, as the alternatives of an operation.
    pub fn contract(&self) -> Vec<Alternative> {
        match &self.result {
            CallableResult::Function(_) => Vec::new(),
            CallableResult::Control(alternatives) => alternatives
                .iter()
                .map(|(name, fields)| Alternative {
                    name: name.clone(),
                    fields: fields
                        .iter()
                        .map(|(field, ty)| Parameter {
                            name: field.clone(),
                            ty: ty.clone(),
                            origins: Vec::new(),
                            held: Vec::new(),
                        })
                        .collect(),
                    condition: None,
                })
                .collect(),
        }
    }

    /// Every type in the callable type, to change in place: the parameter
    /// types, then the result or the payload types in order.
    pub fn types_mut(&mut self) -> Vec<&mut Type> {
        let mut types: Vec<&mut Type> = self.parameters.iter_mut().collect();
        match &mut self.result {
            CallableResult::Function(ty) => types.push(ty),
            CallableResult::Control(alternatives) => types.extend(
                alternatives
                    .iter_mut()
                    .flat_map(|(_, fields)| fields.iter_mut().map(|(_, ty)| ty)),
            ),
        }
        types
    }

    /// Applies `map` to every type in the callable type.
    pub fn map_types(&self, mut map: impl FnMut(&Type) -> Type) -> Callable {
        Callable {
            parameters: self.parameters.iter().map(&mut map).collect(),
            result: match &self.result {
                CallableResult::Function(ty) => CallableResult::Function(map(ty)),
                CallableResult::Control(alternatives) => CallableResult::Control(
                    alternatives
                        .iter()
                        .map(|(name, fields)| {
                            (
                                name.clone(),
                                fields
                                    .iter()
                                    .map(|(field, ty)| (field.clone(), map(ty)))
                                    .collect(),
                            )
                        })
                        .collect(),
                ),
            },
        }
    }
}

impl fmt::Display for Callable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("(")?;
        for (index, parameter) in self.parameters.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }
            write!(formatter, "{parameter}")?;
        }
        formatter.write_str(")")?;
        match &self.result {
            CallableResult::Function(ty) => write!(formatter, " → {ty}"),
            CallableResult::Control(alternatives) => {
                formatter.write_str(" ■ {")?;
                for (index, (name, fields)) in alternatives.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(" │ ")?;
                    }
                    formatter.write_str(name)?;
                    if !fields.is_empty() {
                        formatter.write_str(" {")?;
                        for (position, (field, ty)) in fields.iter().enumerate() {
                            if position > 0 {
                                formatter.write_str(", ")?;
                            }
                            write!(formatter, "{field} : {ty}")?;
                        }
                        formatter.write_str("}")?;
                    }
                }
                formatter.write_str("}")
            }
        }
    }
}

impl Type {
    pub fn from_name(name: &str) -> Option<Type> {
        if name == "bool" {
            return Some(Type::Bool);
        }
        if name == "string" {
            return Some(Type::String);
        }
        IntType::from_name(name)
            .map(Type::Int)
            .or_else(|| FloatType::from_name(name).map(Type::Float))
    }

    pub fn is_scalar(&self) -> bool {
        matches!(self, Type::Bool | Type::Int(_) | Type::Float(_))
    }

    /// Unwraps a reference type `&τ` or `&~τ` to `τ` ([W8]).
    pub fn deref_type(&self) -> &Type {
        match self {
            Type::Ref(_, inner) => inner,
            other => other,
        }
    }

    /// The `τ` inside every `box⟨…⟩` around it ([C1]): the type as which a
    /// place of this type is taken apart or lent.
    pub fn unboxed(&self) -> &Type {
        let mut ty = self;
        while let Type::Box(inner) = ty {
            ty = inner;
        }
        ty
    }

    /// The `τ` inside every `cell⟨…⟩` around it: a cell is the value it
    /// holds ([E-Cell]), and compiled code keeps it as that value, where
    /// the cell is.
    pub fn uncelled(&self) -> &Type {
        let mut ty = self;
        while let Type::Cell(inner) = ty {
            ty = inner;
        }
        ty
    }

    /// The `τ` inside every `box⟨…⟩` and `cell⟨…⟩` around it, in whatever
    /// order they stand: the values of this type are those of `τ`
    /// ([E-Box], [E-Cell]).
    pub fn held(&self) -> &Type {
        let mut ty = self;
        while let Type::Box(inner) | Type::Cell(inner) = ty {
            ty = inner;
        }
        ty
    }
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Bool => formatter.write_str("bool"),
            Type::Int(ty) => formatter.write_str(ty.name()),
            Type::Float(ty) => formatter.write_str(ty.name()),
            Type::String => formatter.write_str("string"),
            Type::Named(name)
            | Type::Struct(_, name)
            | Type::Variant(_, name)
            | Type::Resource(_, name) => formatter.write_str(name),
            Type::OutcomeNamed(name) | Type::Outcome(_, name) => {
                write!(formatter, "outcome⟨{name}⟩")
            }
            Type::TasksNamed(name) | Type::Tasks(_, name) => {
                write!(formatter, "tasks⟨{name}⟩")
            }
            Type::Applied(name, arguments) => {
                write!(formatter, "{name}⟨")?;
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(", ")?;
                    }
                    write!(formatter, "{argument}")?;
                }
                formatter.write_str("⟩")
            }
            Type::Vector(elem) => write!(formatter, "[{elem}]"),
            Type::Box(inner) => write!(formatter, "box⟨{inner}⟩"),
            Type::Cell(inner) => write!(formatter, "cell⟨{inner}⟩"),
            Type::Promise(inner) => write!(formatter, "promise⟨{inner}⟩"),
            Type::Future(inner) => write!(formatter, "future⟨{inner}⟩"),
            Type::Map(k, v) => write!(formatter, "{k} ⇀ {v}"),
            Type::Ref(BorrowMode::Shared, inner) => write!(formatter, "&{inner}"),
            Type::Ref(BorrowMode::Exclusive, inner) => write!(formatter, "&~{inner}"),
            Type::Callable(callable) => write!(formatter, "{callable}"),
        }
    }
}

/// What a name in an expression stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VarRef {
    /// A name of a control body: a parameter, a local, a loop parameter or a
    /// payload name.
    Local(VarId),
    /// A parameter, in a precondition, a contract condition or a function.
    Parameter(usize),
    /// A payload field, in the condition of its alternative.
    Field(usize),
}

/// What a total operator gives where the mathematical result is not a
/// value of its type ([A11]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Overflow {
    /// The result modulo the number of values of the type.
    Wrap,
    /// The bound of the type that the result passes.
    Saturate,
}

impl Overflow {
    /// The glyph of the operator with `op`, `+%` or `*|`.
    pub fn glyph(self, op: Arithmetic) -> &'static str {
        match (self, op) {
            (Overflow::Wrap, Arithmetic::Add) => "+%",
            (Overflow::Wrap, Arithmetic::Subtract) => "-%",
            (Overflow::Wrap, _) => "*%",
            (Overflow::Saturate, Arithmetic::Add) => "+|",
            (Overflow::Saturate, Arithmetic::Subtract) => "-|",
            (Overflow::Saturate, _) => "*|",
        }
    }

    /// The value of `a op b` at the type `ty`, for operands that are values
    /// of `ty` ([E-Arith], [A11]): the mathematical result where it is a value
    /// of `ty`; otherwise that result modulo the number of values of `ty`,
    /// or the bound of `ty` that it passes. `usize_max` is the greatest
    /// `usize` of the run ([A2]).
    pub fn apply(self, op: Arithmetic, a: &Int, b: &Int, ty: IntType, usize_max: &Int) -> Int {
        let exact = match op {
            Arithmetic::Add => a.plus(b),
            Arithmetic::Subtract => a.minus(b),
            _ => a.times(b),
        };
        let (least, greatest) = ty.bounds(usize_max);
        match self {
            Overflow::Saturate => exact.clamp(least, greatest),
            Overflow::Wrap => {
                let count = greatest.minus(&least).plus(&Int::from_u64(1));
                let (_, rest) = exact
                    .minus(&least)
                    .divide(&count)
                    .expect("a type has values");
                let rest = if rest.is_negative() {
                    rest.plus(&count)
                } else {
                    rest
                };
                least.plus(&rest)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Arithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

/// A place `p ::= x | p.x | p[e]` (`docs/v2/core.md` section 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub root: VarId,
    pub root_ty: Type,
    pub steps: Vec<PlaceStep>,
    pub ty: Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceStep {
    Field(StructId, usize, Type),
    Index(Expr, Type),
    /// Into the value that a box holds, of this type ([C1], [E-Box]). The
    /// semantics does not tell a box from its value, so the step names no
    /// component; compiled code follows the box to its storage.
    Unbox(Type),
    /// The range between the two bounds in the given vector or string type,
    /// the last step of the place of a slice
    /// `&p[e₁..e₂]` and of no other place ([E-Slice], [C1]).
    Range(Expr, Expr, Type),
    /// The text at the place read as its UTF-8 bytes, the last step of the
    /// place of a byte view `&bytes(p)` and of no other place ([E-Bytes],
    /// [C1]). The place then has the type `[u8]`.
    Bytes,
    /// Into the contents of the cell at the place, of this type: the last
    /// step of the place of an opening `&~open(p)`, but for the step into a
    /// box that the contents are, and of no other place ([E-Open], [B6],
    /// [C1]).
    Open(Type),
}

impl PlaceStep {
    /// The expressions the step evaluates: an index, or the two bounds of
    /// a range.
    pub fn exprs(&self) -> Vec<&Expr> {
        match self {
            PlaceStep::Index(at, _) => vec![at],
            PlaceStep::Range(from, to, _) => vec![from, to],
            PlaceStep::Field(..) | PlaceStep::Unbox(_) | PlaceStep::Bytes | PlaceStep::Open(_) => {
                Vec::new()
            }
        }
    }
}

/// How a conditional chooses its value. `?` evaluates the condition and then
/// only the branch it chooses ([E-Cond]). `‽` evaluates the condition and
/// both branches, in that order, and then chooses ([E-Select]): its value is
/// the same, and since nothing is left unevaluated, compiled code may choose
/// without a branch. That is a hint to the backend, never a promise of
/// branch-free or constant-time code (the author's choice of 13 December
/// 2026).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    Branch,
    Select,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Boolean(bool),
    Integer(Int, IntType),
    /// A float literal, as the value of its type ([E-Float]).
    Float(Float, FloatType),
    String(String),
    Var(VarRef, Type),
    /// Value of an `&~` parameter at entry in a contract condition (`old(y)`, [W7]).
    Old(usize, Type),
    /// Explicit move mark `▾p` ([U11], [G7a]).
    Move(Box<Expr>, Type),
    /// Explicit borrow operand `&p` or `&~p` ([E-Borrow], [U11]).
    Borrow(BorrowMode, Place, Type),
    Field(Box<Expr>, StructId, usize, Type),
    Index(Box<Expr>, Box<Expr>, Type),
    Struct(StructId, Vec<Expr>, Type),
    Variant(VariantId, usize, Vec<Expr>, Type),
    Vector(Vec<Expr>, Type),
    EmptyMap(Type),
    Len(Box<Expr>),
    Clone(Box<Expr>, Type),
    Trim(Box<Expr>),
    /// A UTF-8 byte position in text, including the end ([E-Text]).
    ScalarBoundary(Box<Expr>, Box<Expr>),
    /// Interpolation parts read in source order ([E-Text]).
    TextJoin(Vec<Expr>),
    Negate(Box<Expr>, IntType),
    /// `e₁ +% e₂`, `e₁ +| e₂` and the others: a total operator, by what it
    /// does where the mathematical result is not a value of the type
    /// ([E-Arith], [A11]). The operator is `Add`, `Subtract` or `Multiply`.
    Total(Overflow, Arithmetic, Box<Expr>, Box<Expr>, IntType),
    /// `τ(e)`: the integer `e` as a value of the integer type `τ`
    /// ([E-Convert]). The source type is that of the operand.
    Convert(Box<Expr>, IntType),
    /// `+`, `-`, `*` or `/` on floats of one type ([E-Float]).
    FloatArithmetic(Arithmetic, Box<Expr>, Box<Expr>, FloatType),
    /// `-e` of a float: the value with the other sign ([E-Float]).
    FloatNegate(Box<Expr>, FloatType),
    /// `τ(e)` for a float type `τ`: the integer or float `e` rounded to `τ`
    /// ([E-Float]). The source type is that of the operand.
    ToFloat(Box<Expr>, FloatType),
    Not(Box<Expr>),
    Arithmetic(Arithmetic, Box<Expr>, Box<Expr>, IntType),
    Compare(Comparison, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Call(FunctionId, Vec<Expr>, Type),
    /// `tasks⟨f⟩()` empty task set constructor ([W11], [TK6]).
    TasksEmpty(ControlId, Type),
    /// `count(x)` member count of a task set ([W11], [TK1], [A3]).
    Count(VarId),
    /// `usize.max`, the greatest `usize` of the run ([E-Limit], [A2]). The
    /// limits of the other integer types are literals.
    UsizeMax,
    /// `box(e)`: the value of `e` in storage of its own ([E-Box]); the type
    /// is `box⟨τ⟩`.
    Box(Box<Expr>, Type),
    /// A box read as the value inside it, of this type: the base of a field
    /// or an index, or the place of `len` ([C1]). It is the value of the
    /// box ([E-Box]).
    Unbox(Box<Expr>, Type),
    /// `cell(e)`: a cell whose contents are the value of `e` ([E-Cell]);
    /// the type is `cell⟨τ⟩`.
    Cell(Box<Expr>, Type),
    /// `contents(e)`: the contents of the cell `e`, which it consumes, of
    /// this type ([E-Cell]).
    Contents(Box<Expr>, Type),
    /// `? e₁ → e₂ │ e₃` of this type: the value of the branch that the
    /// condition chooses, which alone is evaluated ([E-Cond], [C1]); or
    /// `‽ e₁ → e₂ │ e₃`, which evaluates both and then chooses ([E-Select]).
    Cond(Choice, Box<Expr>, Box<Expr>, Box<Expr>, Type),
    /// `x(ē)`: a call of the parameter `x` of a function type, of this
    /// result type ([W14]). Its arguments are those of a function ([W5a]).
    Apply(VarRef, Vec<Expr>, Type),
    /// A lambda, as the operand for a callable parameter of this type
    /// ([W15]): the function it is lifted to, whose parameters are the
    /// lambda's and then one for each name it captures, and the operands
    /// that lend those names, `&z` or a name of shared borrow type
    /// (section 4.3 of the core).
    Lambda(FunctionId, Vec<Expr>, Type),
    /// A function or a control named as the operand for a callable
    /// parameter of this type ([W14]).
    Callee(Callee, Type),
}

/// What a callable parameter is given by name ([W14]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Callee {
    Function(FunctionId),
    Control(ControlId),
}

impl Expr {
    pub fn ty(&self) -> Type {
        match self {
            Expr::Boolean(_)
            | Expr::Not(_)
            | Expr::Compare(_, _, _)
            | Expr::And(_, _)
            | Expr::ScalarBoundary(_, _)
            | Expr::Or(_, _) => Type::Bool,
            Expr::Integer(_, ty)
            | Expr::Negate(_, ty)
            | Expr::Convert(_, ty)
            | Expr::Total(_, _, _, _, ty)
            | Expr::Arithmetic(_, _, _, ty) => Type::Int(*ty),
            Expr::Float(_, ty)
            | Expr::FloatArithmetic(_, _, _, ty)
            | Expr::FloatNegate(_, ty)
            | Expr::ToFloat(_, ty) => Type::Float(*ty),
            Expr::String(_) | Expr::Trim(_) | Expr::TextJoin(_) => Type::String,
            Expr::Len(_) | Expr::Count(_) | Expr::UsizeMax => Type::Int(IntType::Usize),
            Expr::Var(_, ty)
            | Expr::Old(_, ty)
            | Expr::Move(_, ty)
            | Expr::Borrow(_, _, ty)
            | Expr::Field(_, _, _, ty)
            | Expr::Index(_, _, ty)
            | Expr::Struct(_, _, ty)
            | Expr::Variant(_, _, _, ty)
            | Expr::Vector(_, ty)
            | Expr::EmptyMap(ty)
            | Expr::Clone(_, ty)
            | Expr::Call(_, _, ty)
            | Expr::Box(_, ty)
            | Expr::Unbox(_, ty)
            | Expr::Cell(_, ty)
            | Expr::Contents(_, ty)
            | Expr::Cond(_, _, _, _, ty)
            | Expr::Apply(_, _, ty)
            | Expr::Lambda(_, _, ty)
            | Expr::Callee(_, ty)
            | Expr::TasksEmpty(_, ty) => ty.clone(),
        }
    }

    /// Whether this operand lends (`&p`, `&~p`, or a view constructor with a
    /// field that lends) for `[E-Operands]`.
    pub fn lends(&self) -> bool {
        match self {
            Expr::Borrow(_, _, _) => true,
            Expr::Struct(_, fields, _) | Expr::Lambda(_, fields, _) => {
                fields.iter().any(Expr::lends)
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub ty: Type,
    /// Indices into the enclosing control's parameters for `∈ y₁, y₂` ([T4], [W9]).
    pub origins: Vec<usize>,
    /// Indices of the parameters `y` of type `&~V` for `∈ y.*` ([T4]): the
    /// field holds the loans of the shared borrows of the view behind `y`,
    /// and no loan on the view.
    pub held: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: String,
    pub public: bool,
    pub is_copy: bool,
    pub is_view: bool,
    pub kind: Kind,
    pub fault_releasable: bool,
    pub holds_obligation: bool,
    pub clonable: bool,
    pub comparable: bool,
    pub fields: Vec<Parameter>,
}

#[derive(Clone, Debug)]
pub struct VariantConstructor {
    pub name: String,
    pub fields: Vec<Parameter>,
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: String,
    pub public: bool,
    pub is_copy: bool,
    pub kind: Kind,
    pub fault_releasable: bool,
    pub holds_obligation: bool,
    pub clonable: bool,
    pub comparable: bool,
    pub constructors: Vec<VariantConstructor>,
}

#[derive(Clone, Debug)]
pub struct ResourceDef {
    pub name: String,
    pub on_fault_release: bool,
    /// `must`, or the kind of the type parameter it stands for ([T1a]).
    pub kind: Kind,
    /// The policies that each resource of the type keeps ([W21]).
    pub keeps: Vec<PolicyId>,
}

pub type PolicyId = usize;

/// A state of a policy, by its place in [`PolicyDef::states`]. The first
/// one, 0, is the one that a policy begins in.
pub type StateId = usize;

/// A policy ([W19]): a machine with named states. The behavior of a control
/// ([W22]) is one too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyDef {
    /// The name of a behavior is that of its control.
    pub name: String,
    pub public: bool,
    /// Whether it is a behavior: what a state has no line for cannot happen
    /// there, and it sees one thread ([E-Watch]).
    pub is_behavior: bool,
    /// The type of its subject ([W21]).
    pub subject: Option<ResourceId>,
    pub states: Vec<PolicyState>,
}

impl PolicyDef {
    /// The line that `state` has for `event`. Without one a policy stays
    /// where it is, and a behavior does not have the event there.
    pub fn line(&self, state: StateId, event: PolicyEvent) -> Option<&PolicyLine> {
        self.states[state]
            .lines
            .iter()
            .find(|line| line.event == event)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyState {
    pub name: String,
    /// One line for each event that matters here: the lines written, and
    /// those that a line `uses ε → ⊥` stands for.
    pub lines: Vec<PolicyLine>,
    /// `■ → ⊥`: the control may not end here.
    pub no_exit: bool,
    /// `■ a → ⊥`: it may not end here with `a`.
    pub no_exit_with: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyLine {
    pub event: PolicyEvent,
    pub rule: PolicyRule,
    /// The effect `ε` where a line `uses ε → ⊥` stands for this one.
    pub effect: Option<String>,
}

/// What a line of a policy speaks of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PolicyEvent {
    Emit,
    Control(ControlId),
    /// The control, given the subject in the parameter of this index.
    Given(ControlId, usize),
    /// `spawn f`, `cancel` of a set of members of `f`, and `await next` on
    /// one. Only a behavior has lines for them ([W22]).
    Spawn(ControlId),
    Cancel(ControlId),
    Next(ControlId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyRule {
    /// `v → ⊥`: neither beginning nor completing is allowed.
    Forbidden,
    Steps {
        /// Where each alternative leads, in the order of the contract.
        alternatives: Vec<PolicyTarget>,
        /// Where a fault leads, for an operation that `faults`.
        fault: Option<PolicyTarget>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyTarget {
    State(StateId),
    /// `⊥`: the operation may not complete this way here.
    Forbidden,
}

#[derive(Clone, Debug)]
pub struct OutcomeDef {
    pub name: String,
    pub public: bool,
    pub fault_releasable: bool,
    pub alternatives: Vec<Alternative>,
}

#[derive(Clone, Debug)]
pub struct BoundaryDef {
    /// Whether protected work runs in the supervising task ([W10]).
    pub is_async: bool,
    pub name: String,
    pub parameters: Vec<Parameter>,
    /// Indices into `parameters` that are retained for `contingency` ([F6]).
    pub retains: Vec<usize>,
    pub body: ControlBody,
    pub message: String,
    pub contingency: ControlBody,
    pub may_fault: bool,
    pub uses: Vec<String>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub parameters: Vec<Parameter>,
    /// A formula over the parameters.
    pub precondition: Option<Expr>,
    pub result: Type,
    pub body: Expr,
    /// For a lambda lifted to a function ([W15]), the number of the
    /// lambda's own parameters; the parameters after them stand for the
    /// names it captures. Such a function is checked where the lambda is
    /// written ([P9]), and not as itself.
    pub lambda: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alternative {
    pub name: String,
    pub fields: Vec<Parameter>,
    /// A formula over the parameters and the fields.
    pub condition: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub name: String,
    pub public: bool,
    pub is_async: bool,
    pub contingent: bool,
    pub faults: bool,
    pub parameters: Vec<Parameter>,
    /// A formula over the parameters.
    pub precondition: Option<Expr>,
    pub contract: Vec<Alternative>,
    pub uses: Vec<String>,
    /// The policies in force for each run of the control ([W20]).
    pub satisfies: Vec<PolicyId>,
    /// All that its thread may do, where that is declared ([W22]).
    pub behavior: Option<PolicyId>,
    /// `None` for an extern control.
    pub body: Option<ControlBody>,
}

impl Control {
    /// Whether the control takes a callable parameter ([W14]): it runs as
    /// the closed instances that its operands give (section 4.3).
    pub fn takes_callable(&self) -> bool {
        self.parameters
            .iter()
            .any(|parameter| matches!(parameter.ty, Type::Callable(_)))
    }

    /// Whether this extern async control is cancellable (`[W12]`): lists `cancelled`.
    pub fn is_cancellable(&self) -> bool {
        self.is_async && self.body.is_none() && self.contract.iter().any(|a| a.name == "cancelled")
    }

    /// The alternative `cancelled` of a cancellable control.
    pub fn cancelled(&self) -> usize {
        self.contract
            .iter()
            .position(|alternative| alternative.name == "cancelled")
            .expect("a cancellable control lists `cancelled`")
    }

    /// Whether the precondition or a condition of the contract mentions
    /// the parameter `index`, as it is or under `old`. The instrumented
    /// semantics keeps the value at entry of such a parameter
    /// ([E-Formula]); of the others it needs nothing.
    pub fn signature_reads(&self, index: usize) -> bool {
        self.precondition
            .iter()
            .chain(
                self.contract
                    .iter()
                    .filter_map(|alternative| alternative.condition.as_ref()),
            )
            .any(|formula| {
                mentions(formula, VarRef::Parameter(index)) || mentions_old(formula, index)
            })
    }

    /// Whether the operation is locally pure ([I10]): not `async`, no effects,
    /// and no resource type and no type that holds a cell, a promise or a
    /// future anywhere in its parameters or payloads. This is the whole of
    /// [I10] for an extern control; for a defined one, which may reach a
    /// `run`, use `Program::control_is_pure`.
    pub fn is_pure(&self, program: &Program) -> bool {
        !self.is_async
            && self.uses.is_empty()
            && !self
                .parameters
                .iter()
                .any(|parameter| program.escapes_the_logic(&parameter.ty))
            && !gives_what_escapes(program, &self.contract)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
    /// The body the name belongs to ([W4]).
    pub body: BodyId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    pub alternatives: Vec<String>,
    /// The body whose statement the site is.
    pub body: BodyId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopHead {
    pub name: String,
    pub site: SiteId,
    pub parameters: Vec<VarId>,
    /// A formula over the loop's parameters and the names around the loop.
    pub invariant: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub statements: Vec<Statement>,
    pub parent: Option<BodyId>,
    /// `Some` for a loop body, `None` for the control's body or a boundary body.
    pub head: Option<LoopHead>,
}

/// The bodies of one control (or named boundary). `bodies[0]` is the root
/// body; the others are loop bodies or lexical boundary/contingency bodies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlBody {
    pub vars: Vec<Var>,
    pub sites: Vec<Site>,
    pub bodies: Vec<Body>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub selector: Selector,
    pub command: Command,
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Selector {
    Top,
    /// A site and the index of one of its alternatives.
    Atom(SiteId, usize),
    Not(Box<Selector>),
    And(Box<Selector>, Box<Selector>),
    Or(Box<Selector>, Box<Selector>),
}

/// One listed alternative of a decision: the index of the alternative in the
/// operation's contract, and the names its payload is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arm {
    pub alternative: usize,
    pub vars: Vec<VarId>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuiltinOp {
    Push,
    Pop,
    Take,
    Swap,
    /// `slide(values, from, to)` (section 6.6, the author's choice of
    /// 14 December 2026): the element at `from` goes to `to`, and those
    /// between go one index toward `from`.
    Slide,
    SplitOff,
    Append,
    Get,
    /// A Unicode scalar and the byte position immediately after it ([E-Text]).
    TextStep,
    /// `as_text(bytes)` ([E-AsText], the author's choice of 14 December
    /// 2026): the bytes lent read as text where they are well-formed UTF-8,
    /// and the length of their longest well-formed prefix where not.
    AsText,
    Insert,
    Remove,
    EntryAt,
    PopFirst,
    Emit,
    /// Checked arithmetic at the integer type of its operands (section 6.6,
    /// the author's choice of 2 December 2026): the first alternative gives
    /// the result where it fits the type, the second says it does not.
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    /// `total_order(a, b)` on floats of one type (section 6.6): `before`,
    /// `equal` or `after`, NaN after every number.
    TotalOrder,
    /// `τ(x)` of a float `x`, decided (section 6.6): `truncated {value}`
    /// where `x` truncated toward zero is a value of this integer type,
    /// `outside` otherwise.
    Truncate(IntType),
    /// `promise⟨τ⟩()` ([E-Promise]): a fresh link, and its two ends in the
    /// payload of `made`.
    Promise,
    /// `give(g, v)` ([E-Give]): consumes the promise and the value;
    /// `given` where the future is there, `gone {value}` where it is not.
    Give,
    /// `abandon(g)` ([E-Abandon]): consumes the promise and gives nothing.
    Abandon,
}

impl BuiltinOp {
    /// The effect of `emit`, in its signature in the prelude.
    pub const EMIT_EFFECT: &'static str = "console.write";

    /// Whether it is one of the operations of checked arithmetic.
    pub fn is_checked_arithmetic(self) -> bool {
        matches!(
            self,
            BuiltinOp::CheckedAdd
                | BuiltinOp::CheckedSub
                | BuiltinOp::CheckedMul
                | BuiltinOp::CheckedDiv
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            BuiltinOp::Push => "push",
            BuiltinOp::Pop => "pop",
            BuiltinOp::Take => "take",
            BuiltinOp::Swap => "swap",
            BuiltinOp::Slide => "slide",
            BuiltinOp::SplitOff => "split_off",
            BuiltinOp::Append => "append",
            BuiltinOp::Get => "get",
            BuiltinOp::TextStep => "$text_step",
            BuiltinOp::AsText => "as_text",
            BuiltinOp::Insert => "insert",
            BuiltinOp::Remove => "remove",
            BuiltinOp::EntryAt => "entry_at",
            BuiltinOp::PopFirst => "pop_first",
            BuiltinOp::Emit => "emit",
            BuiltinOp::CheckedAdd => "checked_add",
            BuiltinOp::CheckedSub => "checked_sub",
            BuiltinOp::CheckedMul => "checked_mul",
            BuiltinOp::CheckedDiv => "checked_div",
            BuiltinOp::TotalOrder => "total_order",
            BuiltinOp::Truncate(ty) => ty.name(),
            BuiltinOp::Promise => "promise",
            BuiltinOp::Give => "give",
            BuiltinOp::Abandon => "abandon",
        }
    }

    /// Whether the operand at `index` is consumed: passed by value, as the
    /// contract of the prelude takes it.
    pub fn consumes(self, index: usize) -> bool {
        match self {
            BuiltinOp::Push | BuiltinOp::Append => index == 1,
            BuiltinOp::Take
            | BuiltinOp::CheckedAdd
            | BuiltinOp::CheckedSub
            | BuiltinOp::CheckedMul
            | BuiltinOp::CheckedDiv
            | BuiltinOp::TotalOrder
            | BuiltinOp::Truncate(_)
            | BuiltinOp::Promise
            | BuiltinOp::Give
            | BuiltinOp::Abandon => true,
            BuiltinOp::Insert => index == 1 || index == 2,
            BuiltinOp::Swap
            | BuiltinOp::Slide
            | BuiltinOp::SplitOff
            | BuiltinOp::Pop
            | BuiltinOp::Get
            | BuiltinOp::TextStep
            | BuiltinOp::AsText
            | BuiltinOp::Remove
            | BuiltinOp::EntryAt
            | BuiltinOp::PopFirst
            | BuiltinOp::Emit => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Control(ControlId),
    /// `await f(ō)` on a defined or extern `async control` ([E-Await], [E-AwaitHost]).
    AwaitControl(ControlId),
    /// `await next(x)` on a task set `x : tasks⟨f⟩` ([E-Next]).
    AwaitNext(VarId, ControlId),
    /// `run f(ō)` starting a task run from a synchronous control ([E-Run]).
    RunControl(ControlId),
    /// `await take(o)` on an exclusive borrow of a future ([E-Take]), with
    /// the contract of section 3 at the type of the future.
    AwaitTake {
        contract: Vec<Alternative>,
    },
    Builtin {
        op: BuiltinOp,
        /// For `Push`, `Pop`, `Insert`, `Remove`: the mutable target place.
        target: Option<Place>,
        contract: Vec<Alternative>,
    },
    /// Decides a captured outcome value (`Δ outcome(x)`).
    Outcome(OutcomeId),
    /// Decides a variant value (`Δ V(e)`), or a borrowed variant (`Δ V(&p)` / `Δ V(&~p)`).
    Variant {
        id: VariantId,
        borrow: Option<BorrowMode>,
    },
    /// Decides the parameter `x` of a control type ([W14]), with the
    /// contract of that type. It occurs only in a control with callable
    /// parameters, which runs as its closed instances (section 4.3).
    Parameter {
        var: VarId,
        contract: Vec<Alternative>,
    },
}

impl Operation {
    pub fn name<'a>(&'a self, program: &'a Program) -> &'a str {
        match self {
            Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) => {
                &program.controls[*id].name
            }
            Operation::AwaitNext(_, _) => "next",
            Operation::AwaitTake { .. } => "take",
            Operation::Builtin { op, .. } => op.name(),
            Operation::Outcome(_) => "outcome",
            Operation::Variant { id, .. } => &program.variants[*id].name,
            Operation::Parameter { .. } => "a parameter of control type",
        }
    }

    pub fn contract<'a>(&'a self, program: &'a Program) -> Vec<Alternative> {
        match self {
            Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) => {
                program.controls[*id].contract.clone()
            }
            Operation::AwaitNext(_, prod_id) => {
                let mut alts = program.controls[*prod_id].contract.clone();
                alts.push(Alternative {
                    name: "empty".to_string(),
                    fields: Vec::new(),
                    condition: None,
                });
                alts
            }
            Operation::Builtin { contract, .. }
            | Operation::Parameter { contract, .. }
            | Operation::AwaitTake { contract } => contract.clone(),
            Operation::Outcome(id) => program.outcomes[*id].alternatives.clone(),
            Operation::Variant { id, borrow } => program.variants[*id]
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
                                ty: Type::Ref(*mode, Box::new(f.ty.unboxed().clone())),
                                origins: vec![0],
                                held: Vec::new(),
                            },
                        })
                        .collect(),
                    condition: None,
                })
                .collect(),
        }
    }
}

/// An operand `dⱼ : ωⱼ(ōⱼ) ▸ āⱼ` of `await first` ([W18]): `op_kind` is
/// `Operation::AwaitControl` of a cancellable `extern async control`,
/// `Operation::AwaitTake` or `Operation::AwaitNext`, and the arms list
/// alternatives of its contract other than `cancelled`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstOperand {
    pub site: SiteId,
    pub op_kind: Operation,
    pub arguments: Vec<Expr>,
    pub arms: Vec<Arm>,
}

impl FirstOperand {
    /// Whether the operand is an operation of the host.
    pub fn host(&self) -> Option<ControlId> {
        match self.op_kind {
            Operation::AwaitControl(callee) => Some(callee),
            _ => None,
        }
    }
}

/// The alternatives of the site of an `await first` form itself: one,
/// `cancelled`, with no payload ([W18], [E-First]).
pub const FIRST_ALTERNATIVES: [&str; 1] = ["cancelled"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Bind {
        var: VarId,
        value: Expr,
    },
    /// `S {x̄} := e` ([E-Unpack]).
    Unpack {
        struct_id: StructId,
        vars: Vec<VarId>,
        value: Expr,
    },
    /// `[~]x := capture ω(ō)` ([E-Capture], [C4]).
    Capture {
        var: VarId,
        outcome_id: OutcomeId,
        operation: Operation,
        arguments: Vec<Expr>,
    },
    Assign {
        var: VarId,
        value: Expr,
    },
    /// `p ← e` where `p` has field or index steps ([E-Assign], [I9]).
    AssignPlace {
        target: Place,
        value: Expr,
    },
    Oblige(Expr),
    /// The site has the alternatives `true` (0) and `false` (1).
    Test {
        site: SiteId,
        condition: Expr,
    },
    Decide {
        site: SiteId,
        operation: ControlId,
        op_kind: Operation,
        arguments: Vec<Expr>,
        arms: Vec<Arm>,
    },
    /// `d : Δ await first {F₁ … Fₙ} ▸ cancelled {}` ([E-First], [W18]).
    /// `arms` are those of the site `d`, whose one alternative is
    /// `cancelled` ([`FIRST_ALTERNATIVES`]).
    First {
        site: SiteId,
        operands: Vec<FirstOperand>,
        arms: Vec<Arm>,
    },
    /// `arms[i]` holds the payload names of the site's alternative `i`.
    Loop {
        site: SiteId,
        body: BodyId,
        initial: Vec<Expr>,
        arms: Vec<Vec<VarId>>,
    },
    /// Lexical fault boundary `d : boundary {B₁} contingency [x̄] (m) {B₂}` ([E-Boundary], [F5]).
    Boundary {
        site: SiteId,
        body: BodyId,
        /// Variables in the enclosing scope moved into the boundary's care.
        captures: Vec<VarId>,
        /// Corresponding variables bound in `contingency`.
        contingency_vars: Vec<VarId>,
        /// Optional fault message variable bound in `contingency`.
        message_var: Option<VarId>,
        contingency: BodyId,
    },
    /// `supervise b(ō)` ([E-Supervise], [F6]).
    Supervise {
        boundary: BoundaryId,
        arguments: Vec<Expr>,
    },
    /// `spawn f(ō) into x` ([E-Spawn], [TK1]–[TK3]).
    Spawn {
        control: ControlId,
        arguments: Vec<Expr>,
        set: VarId,
    },
    /// `cancel x` ([E-Cancel], [TK1]).
    Cancel {
        set: VarId,
    },
    Again {
        body: BodyId,
        arguments: Vec<Expr>,
    },
    /// The index is that of the alternative at the innermost loop's site.
    Leave {
        alternative: usize,
        payload: Vec<Expr>,
    },
    /// The index is that of the alternative in the control's contract.
    Exit {
        alternative: usize,
        payload: Vec<Expr>,
    },
    /// `fault e` or `assume ⊥ "reason"` ([E-Fault], [F1], [F2], [F4]).
    Fault {
        message: Expr,
        assumed: bool,
    },
    Impossible,
    /// `terminate` in a body of a named boundary ([E-Supervise], [F6]), or
    /// `terminate n` in the contingency of a lexical boundary of an entry
    /// control, with its status ([E-Contingency], [F5]).
    Terminate(Option<u8>),
    /// `escalate` in a boundary contingency ([E-Contingency], [E-Supervise], [F5], [F6]).
    Escalate,
    /// `recover ↑ ℓ` in a lexical boundary contingency ([E-Contingency], [F5]).
    Recover {
        body: BodyId,
    },
}

/// [G4] Final contract defaults, by the control and alternative of a Rails entry.
impl Command {
    /// The expressions that the command evaluates: its operands, its value
    /// or its condition, and the indices of the place it assigns.
    pub fn exprs(&self) -> Vec<&Expr> {
        match self {
            Command::Bind { value, .. }
            | Command::Unpack { value, .. }
            | Command::Assign { value, .. }
            | Command::Oblige(value)
            | Command::Test {
                condition: value, ..
            }
            | Command::Fault { message: value, .. } => vec![value],
            Command::AssignPlace { target, value } => {
                let mut out: Vec<&Expr> = target.steps.iter().flat_map(PlaceStep::exprs).collect();
                out.push(value);
                out
            }
            Command::Capture { arguments, .. }
            | Command::Decide { arguments, .. }
            | Command::Supervise { arguments, .. }
            | Command::Spawn { arguments, .. }
            | Command::Loop {
                initial: arguments, ..
            }
            | Command::Again { arguments, .. }
            | Command::Leave {
                payload: arguments, ..
            }
            | Command::Exit {
                payload: arguments, ..
            } => arguments.iter().collect(),
            Command::First { operands, .. } => operands
                .iter()
                .flat_map(|operand| &operand.arguments)
                .collect(),
            Command::Boundary { .. }
            | Command::Cancel { .. }
            | Command::Impossible
            | Command::Terminate(_)
            | Command::Escalate
            | Command::Recover { .. } => Vec::new(),
        }
    }
}

pub(crate) type ProcessStatuses =
    std::collections::HashMap<String, std::collections::HashMap<String, u8>>;

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub structs: Vec<StructDef>,
    pub variants: Vec<VariantDef>,
    pub resources: Vec<ResourceDef>,
    pub policies: Vec<PolicyDef>,
    pub outcomes: Vec<OutcomeDef>,
    pub boundaries: Vec<BoundaryDef>,
    pub functions: Vec<Function>,
    pub controls: Vec<Control>,
    /// C interface spellings of core names introduced by the reader.
    pub(crate) interface_names: std::collections::HashMap<String, String>,
    /// How the files of the program write its names.
    pub origins: std::sync::Arc<crate::origins::Origins>,
    pub(crate) process_statuses: ProcessStatuses,
    pub(crate) guarded_merges: guarded_merge::GuardedMerges,
}

impl Program {
    /// Whether a policy is in force somewhere: required of a control, the
    /// behavior of one, or kept by a resource (section 6.13).
    pub fn has_policies_in_force(&self) -> bool {
        self.controls
            .iter()
            .any(|control| !control.satisfies.is_empty() || control.behavior.is_some())
            || self
                .resources
                .iter()
                .any(|resource| !resource.keeps.is_empty())
    }

    pub fn control(&self, name: &str) -> Option<ControlId> {
        self.controls
            .iter()
            .position(|control| control.name == name)
    }

    pub fn boundary(&self, name: &str) -> Option<BoundaryId> {
        self.boundaries
            .iter()
            .position(|boundary| boundary.name == name)
    }

    /// Whether `ty` is a `view struct` ([W6]).
    pub fn is_view(&self, ty: &Type) -> bool {
        matches!(ty, Type::Struct(id, _) if self.structs[*id].is_view)
    }

    /// Whether `ty` is or contains a borrow or a view ([W6], [T6], [W5a], [F6]).
    pub fn contains_borrow_or_view(&self, ty: &Type) -> bool {
        match ty {
            Type::Ref(_, _) => true,
            Type::Struct(id, _) => self.structs[*id].is_view,
            Type::Vector(elem) | Type::Cell(elem) => self.contains_borrow_or_view(elem),
            Type::Map(k, v) => self.contains_borrow_or_view(k) || self.contains_borrow_or_view(v),
            _ => false,
        }
    }

    /// Whether a cell type occurs in `ty`: as the type itself, behind a
    /// borrow or in a component at any depth ([W16]).
    pub fn cell_occurs(&self, ty: &Type) -> bool {
        fn occurs(program: &Program, ty: &Type, seen: &mut Vec<Type>) -> bool {
            match ty {
                Type::Cell(_) => true,
                Type::Ref(_, inner) | Type::Vector(inner) | Type::Box(inner) => {
                    occurs(program, inner, seen)
                }
                Type::Map(key, value) => occurs(program, key, seen) || occurs(program, value, seen),
                Type::Callable(callable) => {
                    callable
                        .parameters
                        .iter()
                        .any(|parameter| occurs(program, parameter, seen))
                        || match &callable.result {
                            CallableResult::Function(result) => occurs(program, result, seen),
                            CallableResult::Control(contract) => contract
                                .iter()
                                .flat_map(|(_, fields)| fields)
                                .any(|(_, field)| occurs(program, field, seen)),
                        }
                }
                Type::Struct(_, _) | Type::Variant(_, _) | Type::Outcome(_, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<&Parameter> = match ty {
                        Type::Struct(id, _) => program.structs[*id].fields.iter().collect(),
                        Type::Variant(id, _) => program.variants[*id]
                            .constructors
                            .iter()
                            .flat_map(|constructor| constructor.fields.iter())
                            .collect(),
                        Type::Outcome(id, _) => program.outcomes[*id]
                            .alternatives
                            .iter()
                            .flat_map(|alternative| alternative.fields.iter())
                            .collect(),
                        _ => Vec::new(),
                    };
                    fields.iter().any(|field| occurs(program, &field.ty, seen))
                }
                _ => false,
            }
        }
        occurs(self, ty, &mut Vec::new())
    }

    /// The cell types within `ty`: the types of the cells in a value of the
    /// type, in the contents of a cell too, and not behind a borrow. A
    /// write to a place of the type writes the contents of each ([L3] (c)).
    pub fn cells_within(&self, ty: &Type) -> Vec<Type> {
        let mut found = Vec::new();
        self.collect_cells(ty, false, true, &mut Vec::new(), &mut found);
        found
    }

    /// The cell types that an operand of the type `ty` gives a way to and
    /// does not lend exclusively: those within what a shared borrow of the
    /// type refers to, in the contents of a cell too ([L3] (b)).
    pub fn cells_shared_by(&self, ty: &Type) -> Vec<Type> {
        let mut found = Vec::new();
        self.collect_cells(ty, true, false, &mut Vec::new(), &mut found);
        found
    }

    /// The cell types in `ty` where `counted`; with `borrows`, behind its
    /// borrows too, and counted from the first shared one on.
    fn collect_cells(
        &self,
        ty: &Type,
        borrows: bool,
        counted: bool,
        seen: &mut Vec<(Type, bool)>,
        found: &mut Vec<Type>,
    ) {
        match ty {
            Type::Cell(inner) => {
                if counted && !found.contains(ty) {
                    found.push(ty.clone());
                }
                self.collect_cells(inner, borrows, counted, seen, found);
            }
            Type::Ref(mode, inner) => {
                if borrows {
                    let counted = counted || *mode == BorrowMode::Shared;
                    self.collect_cells(inner, borrows, counted, seen, found);
                }
            }
            Type::Vector(inner) | Type::Box(inner) => {
                self.collect_cells(inner, borrows, counted, seen, found);
            }
            Type::Map(key, value) => {
                self.collect_cells(key, borrows, counted, seen, found);
                self.collect_cells(value, borrows, counted, seen, found);
            }
            Type::Struct(_, _) | Type::Variant(_, _) | Type::Outcome(_, _) => {
                let at = (ty.clone(), counted);
                if seen.contains(&at) {
                    return;
                }
                seen.push(at);
                let fields: Vec<&Parameter> = match ty {
                    Type::Struct(id, _) => self.structs[*id].fields.iter().collect(),
                    Type::Variant(id, _) => self.variants[*id]
                        .constructors
                        .iter()
                        .flat_map(|constructor| constructor.fields.iter())
                        .collect(),
                    Type::Outcome(id, _) => self.outcomes[*id]
                        .alternatives
                        .iter()
                        .flat_map(|alternative| alternative.fields.iter())
                        .collect(),
                    _ => Vec::new(),
                };
                for field in fields {
                    self.collect_cells(&field.ty, borrows, counted, seen, found);
                }
            }
            _ => {}
        }
    }

    /// Whether `ty` holds a promise or a future ([W17]): it is one, or a
    /// borrow, a vector, a map, a box or a cell of a type that does, or a
    /// struct, a variant or `outcome⟨K⟩` with a field or a payload that
    /// does, at any depth, or a callable type with one in its signature.
    pub fn link_end_occurs(&self, ty: &Type) -> bool {
        self.finds(ty, true, &|ty| {
            matches!(ty, Type::Promise(_) | Type::Future(_))
        })
    }

    /// Whether `ty` holds a future ([W17]), behind a borrow too: a name of
    /// such a type keeps a callee from being expanded (Theorem 4).
    pub fn holds_future(&self, ty: &Type) -> bool {
        self.finds(ty, true, &|ty| matches!(ty, Type::Future(_)))
    }

    /// Whether a value of `ty` has a future in it, which leaves its link
    /// where the value is destroyed ([T2], [E-Take]): the type holds a
    /// future and not behind a borrow. What a promise or a future is of
    /// is at the link and in no value of the type.
    pub fn owns_future(&self, ty: &Type) -> bool {
        self.finds(ty, false, &|ty| matches!(ty, Type::Future(_)))
    }

    /// Whether a type that is `wanted` stands in `ty`: as the type itself
    /// or in a component at any depth, and with `borrows` behind a borrow
    /// and in the signature of a callable type too. It does not look into
    /// what a promise or a future is of.
    fn finds(&self, ty: &Type, borrows: bool, wanted: &dyn Fn(&Type) -> bool) -> bool {
        fn go(
            program: &Program,
            ty: &Type,
            borrows: bool,
            wanted: &dyn Fn(&Type) -> bool,
            seen: &mut Vec<Type>,
        ) -> bool {
            if wanted(ty) {
                return true;
            }
            match ty {
                Type::Ref(_, inner) => borrows && go(program, inner, borrows, wanted, seen),
                Type::Vector(inner) | Type::Box(inner) | Type::Cell(inner) => {
                    go(program, inner, borrows, wanted, seen)
                }
                Type::Map(key, value) => {
                    go(program, key, borrows, wanted, seen)
                        || go(program, value, borrows, wanted, seen)
                }
                Type::Callable(callable) => {
                    borrows
                        && (callable
                            .parameters
                            .iter()
                            .any(|parameter| go(program, parameter, borrows, wanted, seen))
                            || match &callable.result {
                                CallableResult::Function(result) => {
                                    go(program, result, borrows, wanted, seen)
                                }
                                CallableResult::Control(contract) => contract
                                    .iter()
                                    .flat_map(|(_, fields)| fields)
                                    .any(|(_, field)| go(program, field, borrows, wanted, seen)),
                            })
                }
                Type::Struct(_, _) | Type::Variant(_, _) | Type::Outcome(_, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    let fields: Vec<&Parameter> = match ty {
                        Type::Struct(id, _) => program.structs[*id].fields.iter().collect(),
                        Type::Variant(id, _) => program.variants[*id]
                            .constructors
                            .iter()
                            .flat_map(|constructor| constructor.fields.iter())
                            .collect(),
                        Type::Outcome(id, _) => program.outcomes[*id]
                            .alternatives
                            .iter()
                            .flat_map(|alternative| alternative.fields.iter())
                            .collect(),
                        _ => Vec::new(),
                    };
                    fields
                        .iter()
                        .any(|field| go(program, &field.ty, borrows, wanted, seen))
                }
                _ => false,
            }
        }
        go(self, ty, borrows, wanted, &mut Vec::new())
    }

    /// Whether `ty` is `&~σ` or a view containing an exclusive borrow.
    pub fn has_exclusive_borrow(&self, ty: &Type) -> bool {
        match ty {
            Type::Ref(BorrowMode::Exclusive, _) => true,
            Type::Struct(id, _) => {
                self.structs[*id].is_view && self.structs[*id].kind != Kind::Copy
            }
            _ => false,
        }
    }

    /// Usage kind of `ty` (`copy < drop < must`, [T1]).
    pub fn kind(&self, ty: &Type) -> Kind {
        match ty {
            // A callable parameter is only called ([W14]); its operand is
            // given by the closed program (section 4.3 of the core).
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

    /// Whether `ty` is fault-releasable ([T3]).
    pub fn is_fault_releasable(&self, ty: &Type) -> bool {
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

    /// Whether a resource type occurs in `ty` ([I10]): as the type itself,
    /// behind a borrow, or in a component of a struct, a variant, a
    /// collection or the payload of a captured outcome.
    pub fn resource_occurs(&self, ty: &Type) -> bool {
        fn occurs(program: &Program, ty: &Type, seen: &mut Vec<Type>) -> bool {
            match ty {
                Type::Resource(_, _) => true,
                // A control type holds no resource ([W14]).
                Type::Callable(_) => false,
                Type::Bool
                | Type::Int(_)
                | Type::Float(_)
                | Type::String
                | Type::Tasks(_, _)
                | Type::TasksNamed(_)
                | Type::Named(_)
                | Type::Applied(..)
                | Type::OutcomeNamed(_)
                // What is promised holds no obligation ([W17]).
                | Type::Promise(_)
                | Type::Future(_) => false,
                Type::Ref(_, inner)
                | Type::Vector(inner)
                | Type::Box(inner)
                | Type::Cell(inner) => occurs(program, inner, seen),
                Type::Map(key, value) => occurs(program, key, seen) || occurs(program, value, seen),
                Type::Struct(_, _) | Type::Variant(_, _) | Type::Outcome(_, _) => {
                    if seen.contains(ty) {
                        return false;
                    }
                    seen.push(ty.clone());
                    match ty {
                        Type::Struct(id, _) => program.structs[*id]
                            .fields
                            .iter()
                            .any(|field| occurs(program, &field.ty, seen)),
                        Type::Variant(id, _) => {
                            program.variants[*id]
                                .constructors
                                .iter()
                                .any(|constructor| {
                                    constructor
                                        .fields
                                        .iter()
                                        .any(|field| occurs(program, &field.ty, seen))
                                })
                        }
                        Type::Outcome(id, _) => {
                            program.outcomes[*id]
                                .alternatives
                                .iter()
                                .any(|alternative| {
                                    alternative
                                        .fields
                                        .iter()
                                        .any(|field| occurs(program, &field.ty, seen))
                                })
                        }
                        _ => unreachable!("an aggregate"),
                    }
                }
            }
        }
        occurs(self, ty, &mut Vec::new())
    }

    /// Whether `ty` holds an obligation ([U11]): a resource, a captured outcome,
    /// or an aggregate with a component that does.
    pub fn holds_obligation(&self, ty: &Type) -> bool {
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

    /// Whether `ty` supports `=` and `≠` ([I6]). A box compares as what it
    /// holds ([C1]).
    pub fn is_comparable(&self, ty: &Type) -> bool {
        let base = ty.deref_type().unboxed();
        match base {
            Type::Bool | Type::Int(_) | Type::String => true,
            Type::Struct(id, _) => self.structs[*id].comparable,
            Type::Variant(id, _) => self.variants[*id].comparable,
            _ => false,
        }
    }

    /// The first `await first` of the program, with the name of its
    /// control or named boundary and its line.
    pub fn first_await_first(&self) -> Option<(&str, u32)> {
        let find = |body: &ControlBody| {
            body.bodies
                .iter()
                .flat_map(|body| &body.statements)
                .find(|statement| matches!(statement.command, Command::First { .. }))
                .map(|statement| statement.line)
        };
        for control in &self.controls {
            if let Some(line) = control.body.as_ref().and_then(find) {
                return Some((&control.name, line));
            }
        }
        for boundary in &self.boundaries {
            if let Some(line) = find(&boundary.body).or_else(|| find(&boundary.contingency)) {
                return Some((&boundary.name, line));
            }
        }
        None
    }

    /// Full purity check ([I10]): not `async`, no effects, no resource types, and
    /// no `run` occurring in its body, in any control it calls, or in any named
    /// boundary it supervises.
    /// Whether a type in the signature of an operation keeps it from being
    /// pure ([I10]). What an operation does with a cell depends on the
    /// contents, of which no term speaks; and what `give` selects depends
    /// on the link, of which none speaks either.
    fn escapes_the_logic(&self, ty: &Type) -> bool {
        self.resource_occurs(ty) || self.cell_occurs(ty) || self.link_end_occurs(ty)
    }

    /// The name of a built-in operation at the types of `arguments`, where
    /// it is a pure one ([I10]): `emit` has an effect.
    pub fn pure_builtin(
        &self,
        op: BuiltinOp,
        contract: &[Alternative],
        arguments: &[Expr],
    ) -> Option<String> {
        let types: Vec<Type> = arguments.iter().map(Expr::ty).collect();
        if op == BuiltinOp::Emit
            || types.iter().any(|ty| self.escapes_the_logic(ty))
            || gives_what_escapes(self, contract)
        {
            return None;
        }
        let types: Vec<String> = types
            .iter()
            .map(|ty| ty.deref_type().unboxed().to_string())
            .collect();
        Some(format!("{}({})", op.name(), types.join(", ")))
    }

    pub fn control_is_pure(&self, id: ControlId) -> bool {
        fn body_has_run(
            program: &Program,
            cb: &ControlBody,
            seen_ctrl: &mut Vec<bool>,
            seen_bnd: &mut Vec<bool>,
        ) -> bool {
            for body in &cb.bodies {
                for stmt in &body.statements {
                    match &stmt.command {
                        Command::Decide { op_kind, .. }
                        | Command::Capture {
                            operation: op_kind, ..
                        } => match op_kind {
                            Operation::RunControl(_)
                            | Operation::AwaitControl(_)
                            | Operation::AwaitTake { .. }
                            | Operation::AwaitNext(_, _) => return true,
                            Operation::Control(cid) if !seen_ctrl[*cid] => {
                                seen_ctrl[*cid] = true;
                                if let Some(sub) = &program.controls[*cid].body
                                    && body_has_run(program, sub, seen_ctrl, seen_bnd)
                                {
                                    return true;
                                }
                            }
                            _ => {}
                        },
                        Command::Supervise { boundary, .. } => {
                            if !seen_bnd[*boundary] {
                                seen_bnd[*boundary] = true;
                                let b = &program.boundaries[*boundary];
                                if body_has_run(program, &b.body, seen_ctrl, seen_bnd)
                                    || body_has_run(program, &b.contingency, seen_ctrl, seen_bnd)
                                {
                                    return true;
                                }
                            }
                        }
                        Command::Spawn { .. } | Command::Cancel { .. } | Command::First { .. } => {
                            return true;
                        }
                        _ => {}
                    }
                }
            }
            false
        }
        let ctrl = &self.controls[id];
        if !ctrl.is_pure(self) {
            return false;
        }
        let Some(body) = &ctrl.body else {
            return true;
        };
        let mut seen_ctrl = vec![false; self.controls.len()];
        let mut seen_bnd = vec![false; self.boundaries.len()];
        seen_ctrl[id] = true;
        !body_has_run(self, body, &mut seen_ctrl, &mut seen_bnd)
    }
}

/// Whether a payload of `contract` keeps its operation from being pure.
fn gives_what_escapes(program: &Program, contract: &[Alternative]) -> bool {
    contract
        .iter()
        .flat_map(|alternative| &alternative.fields)
        .any(|field| program.escapes_the_logic(&field.ty))
}

/// Whether `expr`, a formula of a signature, mentions the name `wanted` as
/// it is: a parameter under `old` is not such a mention.
pub fn mentions(expr: &Expr, wanted: VarRef) -> bool {
    occurs(
        expr,
        &|part| matches!(part, Expr::Var(name, _) if *name == wanted),
    )
}

/// Whether `expr` mentions `old` of the parameter `index`.
pub fn mentions_old(expr: &Expr, index: usize) -> bool {
    occurs(
        expr,
        &|part| matches!(part, Expr::Old(parameter, _) if *parameter == index),
    )
}

/// Whether `expr` or a part of it is one that `wanted` picks.
pub fn occurs(expr: &Expr, wanted: &dyn Fn(&Expr) -> bool) -> bool {
    if wanted(expr) {
        return true;
    }
    match expr {
        Expr::Boolean(_)
        | Expr::Integer(_, _)
        | Expr::Float(_, _)
        | Expr::String(_)
        | Expr::EmptyMap(_)
        | Expr::TasksEmpty(_, _)
        | Expr::Count(_)
        | Expr::UsizeMax
        | Expr::Old(_, _)
        | Expr::Callee(_, _)
        | Expr::Var(_, _) => false,
        Expr::Borrow(_, place, _) => place.steps.iter().any(|step| match step {
            PlaceStep::Index(at, _) => occurs(at, wanted),
            PlaceStep::Range(from, to, _) => occurs(from, wanted) || occurs(to, wanted),
            PlaceStep::Field(_, _, _)
            | PlaceStep::Unbox(_)
            | PlaceStep::Bytes
            | PlaceStep::Open(_) => false,
        }),
        Expr::Move(inner, _)
        | Expr::Field(inner, _, _, _)
        | Expr::Len(inner)
        | Expr::Clone(inner, _)
        | Expr::Box(inner, _)
        | Expr::Unbox(inner, _)
        | Expr::Cell(inner, _)
        | Expr::Contents(inner, _)
        | Expr::Trim(inner)
        | Expr::Negate(inner, _)
        | Expr::Convert(inner, _)
        | Expr::FloatNegate(inner, _)
        | Expr::ToFloat(inner, _)
        | Expr::Not(inner) => occurs(inner, wanted),
        Expr::Index(left, right, _)
        | Expr::Arithmetic(_, left, right, _)
        | Expr::FloatArithmetic(_, left, right, _)
        | Expr::Total(_, _, left, right, _)
        | Expr::Compare(_, left, right)
        | Expr::And(left, right)
        | Expr::ScalarBoundary(left, right)
        | Expr::Or(left, right) => occurs(left, wanted) || occurs(right, wanted),
        Expr::Cond(_, condition, chosen, other, _) => {
            occurs(condition, wanted) || occurs(chosen, wanted) || occurs(other, wanted)
        }
        Expr::Struct(_, items, _)
        | Expr::Variant(_, _, items, _)
        | Expr::Vector(items, _)
        | Expr::TextJoin(items)
        | Expr::Apply(_, items, _)
        | Expr::Lambda(_, items, _)
        | Expr::Call(_, items, _) => items.iter().any(|item| occurs(item, wanted)),
    }
}
