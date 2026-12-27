//! The oracle: the instrumented semantics of `docs/v2/core.md`, section 6,
//! implemented directly.
//!
//! It runs a typed core program and is stuck on every violation the checker
//! is meant to exclude. Each rule below carries the name of its clause, and
//! each way of being stuck carries its number from the table of section 6.10.

use crate::host::{Completion, Host};
use crate::int::Int;
use crate::syntax::escape_string;
use crate::typed::{
    self, Arithmetic, BodyId, BorrowMode, BoundaryId, BuiltinOp, Choice, Command, Comparison,
    Control, ControlBody, ControlId, Expr, FIRST_ALTERNATIVES, FirstOperand, Float, FloatType,
    Kind, Operation, OutcomeId, Place, PlaceStep, Program, ResourceId, Selector, SiteId, StructId,
    Type, VarId, VarRef, VariantId,
};
use policies::{Completed, Record, Subject, Watch, Watched};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;

mod policies;

pub type ScopeId = u64;
pub type TagId = u64;
pub type TaskSetId = u64;
/// The number of a link, which a promise and its future share
/// ([E-Promise]).
pub type LinkId = u64;

/// One concrete step inside a runtime place (`docs/v2/core.md` section 6.1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum RuntimeStep {
    Field(usize),
    Index(usize),
    VariantField(usize, usize),
    MapValue(Value),
    MapKey(Value),
    /// The elements from the first position up to the second, which end
    /// the place of a slice ([E-Slice], section 6.1 of the core).
    Range(usize, usize),
    /// Into the contents of the cell at the place before it: `open(π)`
    /// ([E-Open], [B6]). A cell is its value, so the step names no
    /// component of it; it tells the contents, a place of their own, from
    /// the cell (section 6.1 of the core).
    Contents,
}

/// How a borrow reads what is stored at its place (section 6.1 of the
/// core). A reading names no storage of its own: whether a place lies
/// within another, and whether two overlap, does not depend on it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Reading {
    /// As the value stored there.
    Stored,
    /// A text, or a range of one, as the vector of its UTF-8 bytes
    /// ([E-Bytes]).
    Bytes,
    /// A vector of `u8`, or a range of one, as the text that its bytes
    /// encode ([E-AsText]).
    Text,
}

/// A live runtime location `(scope, var, steps)` referred to by a borrow,
/// and how the borrow reads it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RuntimePlace {
    pub scope: ScopeId,
    pub var: VarId,
    pub steps: Vec<RuntimeStep>,
    pub reading: Reading,
}

impl RuntimePlace {
    pub fn root(scope: ScopeId, var: VarId) -> RuntimePlace {
        RuntimePlace {
            scope,
            var,
            steps: Vec::new(),
            reading: Reading::Stored,
        }
    }

    /// The text at `self`, or the range of one that `self` is, read as its
    /// bytes ([E-Bytes]): a vector read as text is read as it is stored.
    pub fn bytes(&self) -> RuntimePlace {
        let mut out = self.clone();
        out.reading = match self.reading {
            Reading::Text => Reading::Stored,
            Reading::Stored | Reading::Bytes => Reading::Bytes,
        };
        out
    }

    /// The bytes at `self`, or the range of them that `self` is, read as
    /// text ([E-AsText]): a text read as bytes is read as it is stored.
    pub fn text(&self) -> RuntimePlace {
        let mut out = self.clone();
        out.reading = match self.reading {
            Reading::Bytes => Reading::Stored,
            Reading::Stored | Reading::Text => Reading::Text,
        };
        out
    }

    pub fn with_step(&self, step: RuntimeStep) -> RuntimePlace {
        let mut out = self.clone();
        out.steps.push(step);
        out
    }

    /// The element `index` of the vector at `self`, or of the range that
    /// ends `self`, counted from its first element ([E-Index]). An element
    /// of the bytes of a text is the byte at that position of the text.
    pub fn element(&self, index: usize) -> RuntimePlace {
        let mut out = self.clone();
        match out.steps.last_mut() {
            Some(RuntimeStep::Range(from, _)) => {
                let at = *from + index;
                *out.steps.last_mut().expect("a last step") = RuntimeStep::Index(at);
            }
            _ => out.steps.push(RuntimeStep::Index(index)),
        }
        out
    }

    /// The range `from..to` of the vector at `self`, or of the range that
    /// ends `self`, a range of the same vector ([E-Slice]).
    pub fn range(&self, from: usize, to: usize) -> RuntimePlace {
        let mut out = self.clone();
        match out.steps.last_mut() {
            Some(RuntimeStep::Range(first, _)) => {
                let base = *first;
                *out.steps.last_mut().expect("a last step") =
                    RuntimeStep::Range(base + from, base + to);
            }
            _ => out.steps.push(RuntimeStep::Range(from, to)),
        }
        out
    }

    /// `self` with the steps `steps` after it, an index into a range
    /// counted from the range's first element.
    pub fn extended(&self, steps: &[RuntimeStep]) -> RuntimePlace {
        let mut out = self.clone();
        for step in steps {
            out = match step {
                RuntimeStep::Index(index) => out.element(*index),
                RuntimeStep::Range(from, to) => out.range(*from, *to),
                other => out.with_step(other.clone()),
            };
        }
        out
    }

    /// Whether `other` lies within `self` (section 6.1 of the core): `self`
    /// is a prefix of it, or `self` ends with a range and `other` has, at
    /// that step, an element or a range within it; and no step of `other`
    /// after those of `self` goes into a cell, since the contents of a cell
    /// are no part of its place ([B6]).
    pub fn contains(&self, other: &RuntimePlace) -> bool {
        self.reaches(other) && !other.steps[self.steps.len()..].contains(&RuntimeStep::Contents)
    }

    /// Whether `other` lies within `self` or within the contents of a cell
    /// that lies within `self`, at any depth: what a write to `self` writes
    /// ([B6]).
    pub fn reaches(&self, other: &RuntimePlace) -> bool {
        if self.scope != other.scope
            || self.var != other.var
            || other.steps.len() < self.steps.len()
        {
            return false;
        }
        let Some((last, prefix)) = self.steps.split_last() else {
            return true;
        };
        if other.steps[..prefix.len()] != *prefix {
            return false;
        }
        match (last, &other.steps[prefix.len()]) {
            (RuntimeStep::Range(from, to), RuntimeStep::Index(at)) => from <= at && at < to,
            (RuntimeStep::Range(from, to), RuntimeStep::Range(first, end)) => {
                from <= first && end <= to && first <= end
            }
            (mine, theirs) => mine == theirs,
        }
    }

    /// Whether `self` and `other` overlap: one lies within the other, or
    /// both are ranges of one vector that share an element (section 6.1).
    pub fn overlaps(&self, other: &RuntimePlace) -> bool {
        if self.contains(other) || other.contains(self) {
            return true;
        }
        if self.scope != other.scope
            || self.var != other.var
            || self.steps.len() != other.steps.len()
        {
            return false;
        }
        let (Some((RuntimeStep::Range(a, b), mine)), Some((RuntimeStep::Range(c, d), theirs))) =
            (self.steps.split_last(), other.steps.split_last())
        else {
            return false;
        };
        mine == theirs && a.max(c) < b.min(d)
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Value {
    Bool(bool),
    Int(Int),
    /// A value of `f32` or `f64` ([E-Float]), with its type, which says how
    /// it is written.
    Float(FloatType, Float),
    String(String),
    Struct {
        ty: StructId,
        name: String,
        fields: Vec<Value>,
    },
    Variant {
        ty: VariantId,
        name: String,
        constructor: usize,
        constructor_name: String,
        fields: Vec<Value>,
    },
    Vector(Vec<Value>),
    Map(BTreeMap<Value, Value>),
    Resource {
        ty: ResourceId,
        name: String,
        id: u64,
    },
    Outcome {
        ty: OutcomeId,
        alternative: usize,
        alternative_name: String,
        payload: Vec<Value>,
    },
    Ref {
        mode: BorrowMode,
        place: RuntimePlace,
        tag: TagId,
    },
    TaskSet(TaskSetId),
    /// `promise(k)`: the end of the link `k` that gives ([E-Promise]).
    Promise(LinkId),
    /// `future(k)`: the end of the link `k` that waits ([E-Promise]).
    Future(LinkId),
}

/// The scope of a place that a host names within one of its arguments. No
/// scope of a run has this number.
pub const HOST_SCOPE: ScopeId = ScopeId::MAX;

impl Value {
    /// A borrow as a host answers it ([E-Extern]): the place `steps` within
    /// its argument number `argument`. A host sees values and no slots, so
    /// it names the place and the semantics makes the reborrow ([B3]).
    pub fn within(mode: BorrowMode, argument: usize, steps: Vec<RuntimeStep>) -> Value {
        Value::Ref {
            mode,
            place: RuntimePlace {
                scope: HOST_SCOPE,
                var: argument,
                steps,
                reading: Reading::Stored,
            },
            tag: 0,
        }
    }
}

/// The borrow among the arguments of a host call that the place `named` by
/// the host lies within, and that place in the store. The steps of `named`
/// first go through the fields of a view to a borrow that it holds, and
/// then into what that borrow refers to.
pub(crate) fn lent_within(
    arguments: &[Value],
    named: &RuntimePlace,
) -> Result<(BorrowMode, RuntimePlace, TagId), String> {
    let Some(mut current) = arguments.get(named.var) else {
        return Err(format!("argument {} does not exist", named.var));
    };
    let mut steps = named.steps.as_slice();
    loop {
        match current {
            Value::Ref { mode, place, tag } => {
                return Ok((*mode, place.extended(steps), *tag));
            }
            Value::Struct { fields, .. } => {
                let Some((RuntimeStep::Field(index), rest)) = steps.split_first() else {
                    return Err(format!("argument {} is not a borrow", named.var));
                };
                let Some(field) = fields.get(*index) else {
                    return Err(format!("argument {} has no field {index}", named.var));
                };
                current = field;
                steps = rest;
            }
            _ => return Err(format!("argument {} is not a borrow", named.var)),
        }
    }
}

/// The borrow that the place `lent` of a borrow `(mode, lent, tag)` lies
/// behind, where `lent` goes into the view behind an `&~V` and through one
/// of the borrows that it holds: a place within what that borrow refers to,
/// reached through its tag ([B3]), in the mode of both borrows. `read` gives
/// the value at a place of the store.
pub(crate) fn through_stored_borrows<E>(
    read: impl Fn(&RuntimePlace) -> Result<Value, E>,
    (mut mode, mut lent, mut tag): (BorrowMode, RuntimePlace, TagId),
) -> (BorrowMode, RuntimePlace, TagId) {
    'outer: loop {
        for cut in 0..lent.steps.len() {
            let prefix = RuntimePlace {
                scope: lent.scope,
                var: lent.var,
                steps: lent.steps[..cut].to_vec(),
                reading: Reading::Stored,
            };
            if let Ok(Value::Ref {
                mode: stored_mode,
                place,
                tag: stored_tag,
            }) = read(&prefix)
            {
                if stored_mode == BorrowMode::Shared {
                    mode = BorrowMode::Shared;
                }
                lent = place.extended(&lent.steps[cut..]);
                tag = stored_tag;
                continue 'outer;
            }
        }
        return (mode, lent, tag);
    }
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(value) => write!(formatter, "{value}"),
            Value::Int(value) => write!(formatter, "{value}"),
            Value::Float(ty, value) => formatter.write_str(&ty.display(*value)),
            Value::String(value) => write!(formatter, "\"{}\"", escape_string(value)),
            Value::Struct { name, fields, .. } => {
                write!(formatter, "{name} {{{}}}", list(fields))
            }
            Value::Variant {
                name,
                constructor_name,
                fields,
                ..
            } => {
                write!(formatter, "{name}.{constructor_name} {{{}}}", list(fields))
            }
            Value::Vector(items) => write!(formatter, "[{}]", list(items)),
            Value::Map(entries) => {
                if entries.is_empty() {
                    formatter.write_str("∅")
                } else {
                    let parts: Vec<String> =
                        entries.iter().map(|(k, v)| format!("{k} ↦ {v}")).collect();
                    write!(formatter, "{{{}}}", parts.join(", "))
                }
            }
            Value::Resource { name, id, .. } => write!(formatter, "{name}#{id}"),
            Value::Outcome {
                alternative_name,
                payload,
                ..
            } => write!(
                formatter,
                "outcome.{alternative_name} {{{}}}",
                list(payload)
            ),
            Value::Ref { mode, place, .. } if place.scope == HOST_SCOPE => {
                let sign = match mode {
                    BorrowMode::Shared => "&",
                    BorrowMode::Exclusive => "&~",
                };
                write!(formatter, "{sign}argument#{}", place.var)?;
                for step in &place.steps {
                    match step {
                        RuntimeStep::Field(index) => write!(formatter, ".{index}")?,
                        RuntimeStep::Index(index) => write!(formatter, "[{index}]")?,
                        RuntimeStep::VariantField(_, index) => write!(formatter, ".{index}")?,
                        RuntimeStep::MapValue(key) => write!(formatter, "[{key}]")?,
                        RuntimeStep::MapKey(key) => write!(formatter, "[key {key}]")?,
                        RuntimeStep::Range(from, to) => write!(formatter, "[{from}..{to}]")?,
                        RuntimeStep::Contents => write!(formatter, ".open")?,
                    }
                }
                Ok(())
            }
            Value::Ref { mode, tag, .. } => match mode {
                BorrowMode::Shared => write!(formatter, "&ref#{tag}"),
                BorrowMode::Exclusive => write!(formatter, "&~ref#{tag}"),
            },
            Value::TaskSet(id) => write!(formatter, "tasks#{id}"),
            Value::Promise(link) => write!(formatter, "promise#{link}"),
            Value::Future(link) => write!(formatter, "future#{link}"),
        }
    }
}

pub fn list(values: &[Value]) -> String {
    values
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A storage refusal in the instrumented run profile. Grant `after` calls
/// to the named function or control, then refuse the next frame before
/// the callee starts. Proof formulas are substitutions ([E-Formula]).
#[derive(Clone, Debug)]
pub struct FrameRefusal {
    pub callee: String,
    pub after: u64,
}

pub(crate) struct StorageRequests<'a> {
    config: &'a Config,
    refusal: Option<&'a FrameRefusal>,
    remaining: std::cell::Cell<u64>,
    refused: std::cell::Cell<bool>,
}

impl<'a> StorageRequests<'a> {
    pub(crate) fn new(config: &'a Config) -> Self {
        let refusal = config.frame_refusal.as_ref();
        Self {
            config,
            refusal,
            remaining: std::cell::Cell::new(refusal.map_or(0, |r| r.after)),
            refused: std::cell::Cell::new(false),
        }
    }

    pub(crate) fn denies(&self, callee: &str) -> bool {
        if self.refusal.is_none_or(|r| r.callee != callee) {
            return false;
        }
        if let Some(left) = self.remaining.get().checked_sub(1) {
            self.remaining.set(left);
            return false;
        }
        self.refused.set(true);
        true
    }

    pub(crate) fn denies_text(&self, len: usize) -> bool {
        if self.config.exceeds(0, len) {
            self.refused.set(true);
            return true;
        }
        false
    }

    pub(crate) fn refused(&self) -> bool {
        self.refused.get()
    }
}

/// The parameters of a run that the program text does not fix.
#[derive(Clone, Debug)]
pub struct Config {
    /// The greatest `usize`. The fact logic bounds it between `2^32 - 1` and
    /// `2^64 - 1` and proves for every value between ([A2]); a run has one.
    pub usize_max: Int,
    /// The number of steps after which a run is reported as not ending.
    pub fuel: u64,
    /// The largest length of a collection and count of a set that a step may
    /// make, where a script gives one; `usize_max` otherwise ([E-Exhaust]).
    pub capacity: Option<Int>,
    pub frame_refusal: Option<FrameRefusal>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            usize_max: Int::power_of_two(64).minus(&Int::from_u64(1)),
            fuel: 1_000_000,
            capacity: None,
            frame_refusal: None,
        }
    }
}

impl Config {
    /// Whether a step that adds one to a length or a count of `len` ends the
    /// execution `exhausted` ([E-Exhaust]).
    pub fn exhausts(&self, len: usize) -> bool {
        let capacity = self.capacity.as_ref().unwrap_or(&self.usize_max);
        Int::from_u64(len as u64) >= *capacity
    }

    /// Whether a step that makes a length of `first + second` ends the
    /// execution `exhausted` ([E-Exhaust]): `append`.
    pub fn exceeds(&self, first: usize, second: usize) -> bool {
        let capacity = self.capacity.as_ref().unwrap_or(&self.usize_max);
        Int::from_u64(first as u64).plus(&Int::from_u64(second as u64)) > *capacity
    }

    pub fn with_usize_bits(bits: u32) -> Config {
        Config {
            usize_max: Int::power_of_two(bits).minus(&Int::from_u64(1)),
            ..Config::default()
        }
    }

    pub fn fits(&self, value: &Value, ty: &Type) -> bool {
        if let (Value::Ref { mode, .. }, Type::Ref(exp_mode, _)) = (value, ty) {
            return mode == exp_mode;
        }
        match (value, ty.deref_type().held()) {
            (Value::Bool(_), Type::Bool) => true,
            (Value::Int(value), Type::Int(ty)) => {
                let (least, greatest) = ty.bounds(&self.usize_max);
                *value >= least && *value <= greatest
            }
            // A float of its type, which an `f32` is only if binary32 holds it.
            (Value::Float(value_ty, value), Type::Float(ty)) => {
                value_ty == ty && ty.round(*value) == *value
            }
            (Value::String(_), Type::String) => true,
            (Value::Struct { ty: sid, .. }, Type::Struct(exp_sid, _)) => sid == exp_sid,
            (Value::Variant { ty: vid, .. }, Type::Variant(exp_vid, _)) => vid == exp_vid,
            (Value::Vector(items), Type::Vector(elem_ty)) => {
                items.iter().all(|item| self.fits(item, elem_ty))
            }
            (Value::Map(entries), Type::Map(k_ty, v_ty)) => entries
                .iter()
                .all(|(k, v)| self.fits(k, k_ty) && self.fits(v, v_ty)),
            (Value::Resource { ty: rid, .. }, Type::Resource(exp_rid, _)) => rid == exp_rid,
            (Value::Outcome { ty: oid, .. }, Type::Outcome(exp_oid, _)) => oid == exp_oid,
            _ => false,
        }
    }

    pub fn fits_in_program(&self, program: &Program, value: &Value, ty: &Type) -> bool {
        if let (Value::Ref { mode, .. }, Type::Ref(exp_mode, _)) = (value, ty) {
            return mode == exp_mode;
        }
        match (value, ty.deref_type().held()) {
            (Value::Bool(_), Type::Bool) => true,
            (Value::Int(value), Type::Int(ty)) => {
                let (least, greatest) = ty.bounds(&self.usize_max);
                *value >= least && *value <= greatest
            }
            // A float of its type, which an `f32` is only if binary32 holds it.
            (Value::Float(value_ty, value), Type::Float(ty)) => {
                value_ty == ty && ty.round(*value) == *value
            }
            (Value::String(_), Type::String) => true,
            (
                Value::Struct {
                    ty: sid, fields, ..
                },
                Type::Struct(exp_sid, _),
            ) if sid == exp_sid => {
                let st = &program.structs[*sid];
                fields.len() == st.fields.len()
                    && fields
                        .iter()
                        .zip(&st.fields)
                        .all(|(v, f)| self.fits_in_program(program, v, &f.ty))
            }
            (
                Value::Variant {
                    ty: vid,
                    constructor,
                    fields,
                    ..
                },
                Type::Variant(exp_vid, _),
            ) if vid == exp_vid => {
                let var = &program.variants[*vid];
                let Some(ctor) = var.constructors.get(*constructor) else {
                    return false;
                };
                fields.len() == ctor.fields.len()
                    && fields
                        .iter()
                        .zip(&ctor.fields)
                        .all(|(v, f)| self.fits_in_program(program, v, &f.ty))
            }
            (Value::Vector(items), Type::Vector(elem_ty)) => items
                .iter()
                .all(|item| self.fits_in_program(program, item, elem_ty)),
            (Value::Map(entries), Type::Map(k_ty, v_ty)) => entries.iter().all(|(k, v)| {
                self.fits_in_program(program, k, k_ty) && self.fits_in_program(program, v, v_ty)
            }),
            (Value::Resource { ty: rid, .. }, Type::Resource(exp_rid, _)) => rid == exp_rid,
            (
                Value::Outcome {
                    ty: oid,
                    alternative,
                    payload,
                    ..
                },
                Type::Outcome(exp_oid, _),
            ) if oid == exp_oid => {
                let oc = &program.outcomes[*oid];
                let Some(alt) = oc.alternatives.get(*alternative) else {
                    return false;
                };
                payload.len() == alt.fields.len()
                    && payload
                        .iter()
                        .zip(&alt.fields)
                        .all(|(v, f)| self.fits_in_program(program, v, &f.ty))
            }
            _ => false,
        }
    }
}

/// One step of the host that had an effect ([E-Extern], [E-Unwind]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Event {
    pub control: String,
    pub arguments: Vec<Value>,
    pub completion: Completion<Value>,
}

impl fmt::Display for Event {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}({}) -> ", self.control, list(&self.arguments))?;
        match &self.completion {
            Completion::Returned {
                alternative,
                payload,
            } => write!(formatter, "{alternative} {{{}}}", list(payload)),
            Completion::Fault(message) => write!(formatter, "fault \"{}\"", escape_string(message)),
        }
    }
}

/// A stuck configuration: which row of the table of section 6.10, the clause
/// that has no successor, and where.
#[derive(Clone, Debug)]
pub struct Stuck {
    pub state: u8,
    pub clause: &'static str,
    pub control: String,
    pub line: u32,
    pub detail: String,
}

/// How an execution ends ([6.11]), and the ways a run can fail to be one.
#[derive(Clone, Debug)]
pub enum End {
    Done {
        alternative: String,
        payload: Vec<Value>,
    },
    /// A fault unwound out of the entry control ([E-Root]).
    Faulted(String),
    /// The entry control ended the execution with a status
    /// ([E-Contingency], `terminate n`).
    Terminated(u8),
    Stuck(Stuck),
    /// The host broke a contract ([E-Host]). Not a stuck state.
    HostViolation(String),
    /// The host of this run had no answer. A defect of the test, not of the
    /// program.
    HostFailed(String),
    /// The fuel ran out. The instrumented profile's stand-in for divergence.
    OutOfFuel,
    /// A step would have made a length or a count greater than the capacity
    /// ([E-Exhaust]). Not a stuck state.
    Exhausted,
    /// The innermost run came to rest: none of its tasks was ready and
    /// none waited for the host, and the host cancelled no root ([E-Rest]).
    /// Not a stuck state.
    Deadlocked,
    /// The entry or its arguments do not start an execution (section 8).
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
            End::Faulted(message) => {
                write!(formatter, "faulted \"{}\"", escape_string(message))
            }
            End::Terminated(status) => write!(formatter, "terminated {status}"),
            End::Stuck(stuck) => write!(
                formatter,
                "stuck X{} {} at {}:{}: {}",
                stuck.state, stuck.clause, stuck.control, stuck.line, stuck.detail
            ),
            End::HostViolation(detail) => write!(formatter, "violation: {detail}"),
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
    /// The links that are when the run ends. None is where it ends `done`,
    /// `faulted` or `terminated`: every scope has ended, so every promise
    /// was given or abandoned and every future has left its link (core,
    /// section 8).
    pub links: usize,
    /// What stands behind each borrow among the arguments of the entry
    /// when the run ends, in the order of [`lent`]: `None` where the value
    /// has moved. A caller of the entry finds these values after the call,
    /// so a run that ends `done` or `faulted` shows them, as it shows its
    /// end and its events (RG21).
    pub left: Vec<Option<Value>>,
    /// How often each rule of the semantics was applied, by clause.
    pub rules: BTreeMap<&'static str, u64>,
}

/// The places that a run makes for the borrows among `arguments`, the
/// arguments of an entry with `parameters`: one for a parameter of borrow
/// type and one for each borrow field of a view, in the order written.
/// Each is given with the type of what it holds and the value it starts
/// with.
pub fn lent(program: &Program, parameters: &[Type], arguments: &[Value]) -> Vec<(Type, Value)> {
    fn places(program: &Program, ty: &Type, value: &Value, out: &mut Vec<(Type, Value)>) {
        match (ty, value) {
            (Type::Ref(_, inner), value) => out.push(((**inner).clone(), value.clone())),
            (Type::Struct(sid, _), Value::Struct { fields, .. })
                if program.structs[*sid].is_view =>
            {
                for (field, value) in program.structs[*sid].fields.iter().zip(fields) {
                    places(program, &field.ty, value, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (ty, value) in parameters.iter().zip(arguments) {
        places(program, ty, value, &mut out);
    }
    out
}

struct Fail {
    state: u8,
    clause: &'static str,
    detail: String,
}

fn fail<T>(state: u8, clause: &'static str, detail: impl Into<String>) -> Result<T, Fail> {
    Err(Fail {
        state,
        clause,
        detail: detail.into(),
    })
}

trait Env {
    fn get(&self, var: VarRef) -> Result<Value, Fail>;
    fn get_old(&self, index: usize) -> Result<Value, Fail>;
    fn get_task_count(&self, _var: VarId) -> Result<usize, Fail> {
        fail(10, "E-Formula", "`count` is only available inside a body")
    }
}

/// The parameters of a signature and the payload of one alternative.
struct SignatureEnv<'a> {
    parameters: &'a [Value],
    old_parameters: &'a [Value],
    fields: &'a [Value],
}

impl Env for SignatureEnv<'_> {
    fn get(&self, var: VarRef) -> Result<Value, Fail> {
        let value = match var {
            VarRef::Parameter(index) => self.parameters.get(index),
            VarRef::Field(index) => self.fields.get(index),
            VarRef::Local(_) => None,
        };
        match value {
            Some(value) => Ok(value.clone()),
            None => fail(
                10,
                "E-Formula",
                "a signature refers to a name it does not have",
            ),
        }
    }

    fn get_old(&self, index: usize) -> Result<Value, Fail> {
        match self.old_parameters.get(index) {
            Some(value) => Ok(value.clone()),
            None => fail(
                10,
                "E-Formula",
                "a signature refers to an old parameter it does not have",
            ),
        }
    }
}

/// A slot in a scope (`docs/v2/core.md` section 6.1): available with value `v`,
/// or moved (`◌`).
#[derive(Clone, Debug)]
enum Slot {
    Available(Value),
    Moved,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TagMode {
    Owner,
    Shared,
    Exclusive,
}

/// What an access is for: the clause of section 6.3 that makes it one. A
/// tag that an access kills keeps it, so that a run that is stuck by [B1]
/// says what ended the borrow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Access {
    /// A place is read ([E-Var], [E-Field], [E-Index]).
    Read,
    /// A place is assigned ([E-Assign], [B4]).
    Assign,
    /// A value is moved out of its slot ([B4]).
    Move,
    /// A shared borrow of the place is made ([B3]): a read.
    LendShared,
    /// An exclusive borrow of the place is made ([B3]): a write.
    LendExclusive,
    /// The shape of a collection changes ([B5]): a write to all of it.
    Shape,
    /// A host writes behind an argument it was lent exclusively ([E-Extern]).
    Host,
    /// A cell is opened ([B6]): a write to its contents.
    Open,
}

impl Access {
    fn writes(self) -> bool {
        !matches!(self, Access::Read | Access::LendShared)
    }

    fn lend(mode: BorrowMode) -> Access {
        match mode {
            BorrowMode::Shared => Access::LendShared,
            BorrowMode::Exclusive => Access::LendExclusive,
        }
    }
}

/// How a tag came to be dead: by an access to a place that overlaps its own
/// ([B2]), or with the scope of the slot it was made from ([B4]). A
/// descendant has the death of the tag that took it along.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Death {
    By(Access),
    ScopeEnd,
}

impl Death {
    fn says(self) -> &'static str {
        match self {
            Death::By(Access::Read) => "a read of its place ended it, an exclusive borrow ([B2])",
            Death::By(Access::LendShared) => {
                "a shared borrow of its place ended it, an exclusive borrow ([B2], [B3])"
            }
            Death::By(Access::Assign) => "an assignment to its place ended it ([B2], [B4])",
            Death::By(Access::Move) => "a move of what it refers to ended it ([B2], [B4])",
            Death::By(Access::LendExclusive) => {
                "an exclusive borrow of its place ended it ([B2], [B3])"
            }
            Death::By(Access::Shape) => "a change of shape of its collection ended it ([B2], [B5])",
            Death::By(Access::Host) => "a write of the host behind it ended it ([B2], [E-Extern])",
            Death::By(Access::Open) => "another opening of its cell ended it ([B6])",
            Death::ScopeEnd => "the scope of what it refers to ended ([B4])",
        }
    }
}

#[derive(Clone, Debug)]
struct Tag {
    mode: TagMode,
    place: RuntimePlace,
    parent: Option<TagId>,
    dead: Option<Death>,
}

/// The borrow tag table (`docs/v2/core.md` section 6.3, `[B1]`–`[B5]`).
/// Tag IDs are 1-based indices into `tags` (index 0 is a dummy sentinel).
///
/// Two places overlap only under one root `(scope, var)`, so an access looks
/// only at the tags of its root (`by_root`), and a death follows `children`:
/// the work of a step does not grow with the tags of other scopes, which a
/// deep recursion leaves on the stack.
struct TagTable {
    tags: Vec<Tag>,
    /// The tags whose place is under each root, in the order they were made.
    by_root: BTreeMap<(ScopeId, VarId), Vec<TagId>>,
    /// The tags derived from each tag ([B3]).
    children: Vec<Vec<TagId>>,
}

impl TagTable {
    fn new() -> TagTable {
        TagTable {
            tags: vec![Tag {
                mode: TagMode::Owner,
                place: RuntimePlace::root(0, 0),
                parent: None,
                dead: Some(Death::ScopeEnd),
            }],
            by_root: BTreeMap::new(),
            children: vec![Vec::new()],
        }
    }

    fn push(&mut self, tag: Tag) -> TagId {
        let id = self.tags.len() as TagId;
        self.by_root
            .entry((tag.place.scope, tag.place.var))
            .or_default()
            .push(id);
        if let Some(parent) = tag.parent {
            self.children[parent as usize].push(id);
        }
        self.tags.push(tag);
        self.children.push(Vec::new());
        id
    }

    fn new_owner(&mut self, scope: ScopeId, var: VarId) -> TagId {
        self.push(Tag {
            mode: TagMode::Owner,
            place: RuntimePlace::root(scope, var),
            parent: None,
            dead: None,
        })
    }

    fn is_alive(&self, id: TagId) -> bool {
        self.tags.get(id as usize).is_some_and(|t| t.dead.is_none())
    }

    /// [B1]: a borrow is used only while its tag is alive.
    fn live(&self, id: TagId) -> Result<(), Fail> {
        match self.tags.get(id as usize) {
            None => fail(4, "B1", "a borrow has a tag that the table does not"),
            Some(Tag {
                dead: Some(death), ..
            }) => fail(4, "B1", format!("the borrow is dead: {}", death.says())),
            Some(_) => Ok(()),
        }
    }

    fn ancestors(&self, mut id: TagId) -> Vec<TagId> {
        let mut out = Vec::new();
        while id != 0 {
            out.push(id);
            match self.tags.get(id as usize).and_then(|t| t.parent) {
                Some(p) => id = p,
                None => break,
            }
        }
        out
    }

    /// Kills `root_id` and every descendant tag derived from it (`[B2]`, `[B4]`).
    fn kill_with_descendants(&mut self, root_id: TagId, death: Death) {
        let start = root_id as usize;
        if start == 0 || start >= self.tags.len() {
            return;
        }
        // A tag is made only under a live parent, and dies with its
        // descendants, so no live tag has a dead parent: the descendants
        // that are alive are those reached through live tags.
        let mut pending = vec![root_id];
        while let Some(id) = pending.pop() {
            let tag = &mut self.tags[id as usize];
            if tag.dead.is_some() {
                continue;
            }
            tag.dead = Some(death);
            pending.extend(self.children[id as usize].iter().copied());
        }
    }

    /// `[B1]` + `[B2]`: checks `tag_id` for an access to `place`, then kills
    /// the other live tags that the access conflicts with, and their
    /// descendants. The answer is whether it killed one.
    fn access(
        &mut self,
        tag_id: TagId,
        place: &RuntimePlace,
        access: Access,
    ) -> Result<bool, Fail> {
        self.live(tag_id)?;
        let tag = &self.tags[tag_id as usize];
        if !tag.place.contains(place) {
            return fail(
                4,
                "B1",
                "an access through a borrow lies outside the place it borrows",
            );
        }
        if access.writes() && tag.mode == TagMode::Shared {
            return fail(4, "B1", "a write goes through a shared borrow");
        }
        let anc = self.ancestors(tag_id);
        let mut to_kill = Vec::new();
        // A dead tag stays dead: it leaves the list of its root here, so
        // that a root borrowed again and again is not scanned for them.
        let tags = &self.tags;
        let under_root = match self.by_root.get_mut(&(place.scope, place.var)) {
            Some(list) => {
                list.retain(|id| tags[*id as usize].dead.is_none());
                list.as_slice()
            }
            None => &[],
        };
        for &u_id in under_root {
            let entry = &self.tags[u_id as usize];
            if entry.dead.is_some() || anc.contains(&u_id) {
                continue;
            }
            let ends = if entry.place.overlaps(place) {
                access.writes() || entry.mode == TagMode::Exclusive
            } else {
                // [B6]: a write to a place writes the contents of every
                // cell in it; a read of a cell is no read of its contents.
                access.writes() && place.reaches(&entry.place)
            };
            if ends {
                to_kill.push(u_id);
            }
        }
        let killed = !to_kill.is_empty();
        for u_id in to_kill {
            self.kill_with_descendants(u_id, Death::By(access));
        }
        Ok(killed)
    }

    /// `[B3]`: creates a child borrow of `place` derived from `parent_tag`.
    /// With the tag, whether the access that makes it killed a tag.
    fn create_borrow(
        &mut self,
        parent_tag: TagId,
        place: RuntimePlace,
        mode: BorrowMode,
    ) -> Result<(TagId, bool), Fail> {
        let killed = self.access(parent_tag, &place, Access::lend(mode))?;
        let id = self.push(Tag {
            mode: match mode {
                BorrowMode::Shared => TagMode::Shared,
                BorrowMode::Exclusive => TagMode::Exclusive,
            },
            place,
            parent: Some(parent_tag),
            dead: None,
        });
        Ok((id, killed))
    }

    /// `[B6]`: opens the cell at `cell`, reached through the tag `through`.
    /// It is a read access to the cell, whatever the mode of `through`;
    /// then every live tag of a place within the contents is killed, with
    /// its descendants; then the contents get a fresh exclusive tag, whose
    /// parent is `through`. With the tag and the place of the contents,
    /// whether a tag was killed.
    fn open(
        &mut self,
        through: TagId,
        cell: &RuntimePlace,
    ) -> Result<(TagId, RuntimePlace, bool), Fail> {
        let mut killed = self.access(through, cell, Access::Read)?;
        let contents = cell.with_step(RuntimeStep::Contents);
        let earlier: Vec<TagId> = self
            .by_root
            .get(&(cell.scope, cell.var))
            .map(|ids| {
                ids.iter()
                    .copied()
                    .filter(|id| {
                        let tag = &self.tags[*id as usize];
                        tag.dead.is_none() && contents.reaches(&tag.place)
                    })
                    .collect()
            })
            .unwrap_or_default();
        for id in earlier {
            self.kill_with_descendants(id, Death::By(Access::Open));
            killed = true;
        }
        let id = self.push(Tag {
            mode: TagMode::Exclusive,
            place: contents.clone(),
            parent: Some(through),
            dead: None,
        });
        Ok((id, contents, killed))
    }
}

#[derive(Clone, Debug)]
enum ScopeKind {
    Normal,
    Loop,
    LexicalBoundary {
        site: SiteId,
        parent_pc: usize,
        captures: Vec<Value>,
        contingency_body: BodyId,
        contingency_vars: Vec<VarId>,
        message_var: Option<VarId>,
    },
    LexicalContingency {
        fault_message: String,
    },
}

/// One run of one body ([6.2]).
struct Scope {
    id: ScopeId,
    body: BodyId,
    pc: usize,
    slots: Vec<(VarId, Slot, TagId)>,
    history: Vec<(SiteId, usize)>,
    kind: ScopeKind,
}

#[derive(Clone, Debug)]
enum ActivationKind {
    Control(ControlId),
    Boundary {
        id: BoundaryId,
        in_contingency: Option<String>,
    },
}

/// One call of a control or named boundary.
struct Activation {
    kind: ActivationKind,
    /// Concrete entry argument snapshots (`old(y)` in contract conditions, [E-Formula]).
    arguments: Vec<Value>,
    /// The arguments that are or hold a borrow, as they were passed: the
    /// instrumented semantics keeps them so that a condition reads the value
    /// at completion through them whatever the body did with the parameter
    /// ([E-Formula], [E-Exit]).
    borrowed: Vec<Option<Value>>,
    scopes: Vec<Scope>,
    /// The policies that are required of the control, at this run of it
    /// ([E-Watch]).
    watches: Vec<Watch>,
}

struct TaskSet {
    owner_task: usize,
    owner_scope: ScopeId,
    members: Vec<usize>,
    done_queue: VecDeque<usize>,
}

enum TaskState {
    HostFault(String),
    Ready,
    WaitingHost {
        callee: ControlId,
        arguments: Vec<Value>,
        concrete_args: Vec<Value>,
        consumed_resources: Vec<(ResourceId, u64)>,
    },
    WaitingNext {
        set_id: TaskSetId,
        set_var: VarId,
        prod_id: ControlId,
    },
    WaitingRun,
    /// At `await take(o)`: the task waits for the link while it is open
    /// and the task is not cancelled ([E-Take]). The borrow is the operand,
    /// through which the future is read again when the task has the turn.
    WaitingTake {
        link: LinkId,
        place: RuntimePlace,
        tag: TagId,
    },
    /// At `await first`: the task waits for the first of its operands, the
    /// operations of the host among them started ([E-First]).
    WaitingFirst {
        parts: Vec<FirstPart>,
    },
    /// The `await first` of the task is ready, its operations of the host
    /// withdrawn but one that completed. When the task has the turn it
    /// reads the futures of its `take` operands through their borrows once
    /// more ([B1]), and then `then` says what completes.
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
#[derive(Clone, Debug)]
enum FirstPart {
    /// An operation of the host, started where the task waits.
    Host {
        callee: ControlId,
        arguments: Vec<Value>,
        concrete_args: Vec<Value>,
        consumed_resources: Vec<(ResourceId, u64)>,
    },
    /// An operation of the host that completed or was withdrawn, or that
    /// the host was not asked for; and the resources that it was given.
    Withdrawn { subjects: Vec<Subject> },
    /// `take` of the future behind the borrow.
    Take {
        link: LinkId,
        place: RuntimePlace,
        tag: TagId,
    },
    /// `next` of a task set.
    Next {
        set_id: TaskSetId,
        set_var: VarId,
        prod_id: ControlId,
    },
}

/// What completes when a ready `await first` has the turn ([E-First]).
#[derive(Clone, Debug)]
enum FirstThen {
    /// The host completed an operation, whose site has its alternative.
    Completed,
    /// The host completed an operation with a fault, pending at the await.
    Fault(String),
    /// The first complete operand in written order, or else `cancelled`.
    Select,
}

/// The state of a link (core, section 6.12). A link whose second end has
/// gone is no more, and has no state.
#[derive(Clone, Debug)]
enum Link {
    /// Nothing was given, and both ends are.
    Open,
    /// The value was given and not taken, and the future is.
    Full(Value),
    /// The promise was abandoned or what it gave was taken, and the future
    /// is.
    Spent,
    /// The future was destroyed, and the promise is.
    Gone,
}

struct Task {
    stack: Vec<Activation>,
    state: TaskState,
    member_of: Option<TaskSetId>,
    cancelled: bool,
    /// Effect allowances inherited from spawning or running ancestor activations ([E-Effect]).
    parent_allowances: Vec<Vec<String>>,
    /// The policies of those activations, which see what this task does
    /// ([E-Watch]).
    watches: Vec<Watch>,
}

struct TaskRun {
    root_task: usize,
    caller_task: Option<usize>,
    tasks: Vec<usize>,
}

fn find_slot_ref<'a>(
    entry_slots: &'a [(VarId, Slot, TagId)],
    stack: &'a [Activation],
    tasks: &'a [Task],
    place: &RuntimePlace,
) -> Option<&'a Slot> {
    if place.scope == 0 {
        return entry_slots
            .iter()
            .find(|(v, _, _)| *v == place.var)
            .map(|(_, s, _)| s);
    }
    for act in stack.iter().rev() {
        for scope in act.scopes.iter().rev() {
            if scope.id == place.scope {
                return scope
                    .slots
                    .iter()
                    .find(|(v, _, _)| *v == place.var)
                    .map(|(_, s, _)| s);
            }
        }
    }
    for task in tasks {
        for act in task.stack.iter().rev() {
            for scope in act.scopes.iter().rev() {
                if scope.id == place.scope {
                    return scope
                        .slots
                        .iter()
                        .find(|(v, _, _)| *v == place.var)
                        .map(|(_, s, _)| s);
                }
            }
        }
    }
    None
}

fn read_place_from_state(
    entry_slots: &[(VarId, Slot, TagId)],
    stack: &[Activation],
    tasks: &[Task],
    place: &RuntimePlace,
) -> Result<Value, Fail> {
    let Some(slot) = find_slot_ref(entry_slots, stack, tasks, place) else {
        return fail(4, "B1", "borrow refers to a scope that has ended");
    };
    let Slot::Available(mut current) = slot.clone() else {
        return fail(2, "E-Var", "borrowed slot has been moved");
    };
    for step in &place.steps {
        match step {
            RuntimeStep::Field(fidx) => {
                let Value::Struct { mut fields, .. } = current else {
                    return fail(10, "E-Field", "field access on non-struct");
                };
                current = fields.swap_remove(*fidx);
            }
            RuntimeStep::Index(idx) => {
                // The element of a text is its byte at that position
                // (section 6.1): the place of an element of a byte view.
                let Value::Vector(mut items) = text_bytes(current) else {
                    return fail(10, "E-Index", "index on non-vector");
                };
                if *idx >= items.len() {
                    return fail(
                        7,
                        "E-Index",
                        format!("index {idx} is out of bounds for length {}", items.len()),
                    );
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
                    return fail(10, "E-Outcome", "variant field access on non-variant");
                };
                if constructor != *cidx || *fidx >= fields.len() {
                    return fail(4, "B1", "variant constructor changed under borrow");
                }
                current = fields.swap_remove(*fidx);
            }
            RuntimeStep::MapValue(key) => {
                let Value::Map(mut entries) = current else {
                    return fail(10, "E-Extern", "map lookup on non-map");
                };
                let Some(val) = entries.remove(key) else {
                    return fail(4, "B1", "map key removed under borrow");
                };
                current = val;
            }
            RuntimeStep::MapKey(key) => {
                let Value::Map(entries) = current else {
                    return fail(10, "E-Extern", "map key access on non-map");
                };
                if !entries.contains_key(key) {
                    return fail(4, "B1", "map key removed under borrow");
                }
                current = key.clone();
            }
            // The value at a range is the vector of its elements (section
            // 6.1); a shape change kills the borrows of the range ([B5]).
            RuntimeStep::Range(from, to) => {
                // A range of the bytes of a text may end inside a scalar,
                // so the bytes are taken first ([E-Bytes]).
                if place.reading == Reading::Bytes {
                    current = text_bytes(current);
                }
                let Some(part) = range_value(current, *from, *to) else {
                    return fail(4, "B1", "range outside the borrowed value");
                };
                current = part;
            }
            // A cell is the value it holds ([E-Cell]).
            RuntimeStep::Contents => {}
        }
    }
    match place.reading {
        Reading::Stored => Ok(current),
        Reading::Bytes => Ok(text_bytes(current)),
        Reading::Text => match bytes_text(&current) {
            Ok(text) => Ok(Value::String(text)),
            Err(_) => fail(10, "E-AsText", "bytes read as text are no text"),
        },
    }
}

/// Recursively dereferences `Value::Ref` and changes no tag ([E-Formula]).
/// A formula reads through a borrow only while its tag is alive ([B1]).
fn deref_value_formula(
    tags: &TagTable,
    entry_slots: &[(VarId, Slot, TagId)],
    stack: &[Activation],
    tasks: &[Task],
    value: &Value,
) -> Result<Value, Fail> {
    match value {
        Value::Ref { place, tag, .. } => {
            tags.live(*tag)?;
            let inner = read_place_from_state(entry_slots, stack, tasks, place)?;
            deref_value_formula(tags, entry_slots, stack, tasks, &inner)
        }
        Value::Struct { ty, name, fields } => {
            let mut out = Vec::with_capacity(fields.len());
            for f in fields {
                out.push(deref_value_formula(tags, entry_slots, stack, tasks, f)?);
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
                out.push(deref_value_formula(tags, entry_slots, stack, tasks, f)?);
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

struct ActivationEnv<'a> {
    body: &'a ControlBody,
    tags: &'a TagTable,
    entry_slots: &'a [(VarId, Slot, TagId)],
    stack: &'a [Activation],
    tasks: &'a [Task],
    task_sets: &'a [TaskSet],
}

impl Env for ActivationEnv<'_> {
    /// [E-Formula]: reads current values through borrows and changes no tag.
    fn get(&self, var: VarRef) -> Result<Value, Fail> {
        let VarRef::Local(id) = var else {
            return fail(10, "E-Var", "a body refers to a name of a signature");
        };
        let activation = self.stack.last().expect("an activation");
        for scope in activation.scopes.iter().rev() {
            if let Some((_, slot, _)) = scope.slots.iter().find(|(slot, _, _)| *slot == id) {
                return match slot {
                    Slot::Available(value) => deref_value_formula(
                        self.tags,
                        self.entry_slots,
                        self.stack,
                        self.tasks,
                        value,
                    ),
                    Slot::Moved => fail(
                        2,
                        "E-Var",
                        format!(
                            "`{}` has been moved on this history",
                            self.body.vars[id].name
                        ),
                    ),
                };
            }
        }
        fail(
            2,
            "E-Var",
            format!("`{}` has no value on this history", self.body.vars[id].name),
        )
    }

    fn get_old(&self, index: usize) -> Result<Value, Fail> {
        let activation = self.stack.last().expect("an activation");
        match activation.arguments.get(index) {
            Some(v) => Ok(v.clone()),
            None => fail(10, "E-Formula", "no entry argument for `old`"),
        }
    }

    fn get_task_count(&self, var: VarId) -> Result<usize, Fail> {
        let activation = self.stack.last().expect("an activation");
        for scope in activation.scopes.iter().rev() {
            if let Some((_, slot, _)) = scope.slots.iter().find(|(s, _, _)| *s == var) {
                return match slot {
                    Slot::Available(Value::TaskSet(set_id)) => {
                        Ok(self.task_sets[*set_id as usize].members.len())
                    }
                    Slot::Available(_) => fail(10, "E-Formula", "non-task-set in `count`"),
                    Slot::Moved => fail(
                        2,
                        "E-Var",
                        format!(
                            "`{}` has been moved on this history",
                            self.body.vars[var].name
                        ),
                    ),
                };
            }
        }
        fail(
            2,
            "E-Var",
            format!(
                "`{}` has no value on this history",
                self.body.vars[var].name
            ),
        )
    }
}

struct Evaluator<'a> {
    frames: &'a StorageRequests<'a>,
    program: &'a Program,
    config: &'a Config,
}

fn integer(value: Value) -> Result<Int, Fail> {
    match value {
        Value::Int(value) => Ok(value),
        _ => fail(
            10,
            "E-Arith",
            "a non-integer stands where an integer is needed",
        ),
    }
}

fn boolean(value: Value) -> Result<bool, Fail> {
    match value {
        Value::Bool(value) => Ok(value),
        _ => fail(10, "E-Test", "a non-bool stands where a bool is needed"),
    }
}

fn float(value: Value) -> Result<Float, Fail> {
    match value {
        Value::Float(_, value) => Ok(value),
        _ => fail(10, "E-Float", "a non-float stands where a float is needed"),
    }
}

/// `e₁ ⊕ e₂` on floats of type `ty` ([E-Float]): IEEE 754, never stuck.
fn float_arithmetic(
    op: Arithmetic,
    ty: FloatType,
    left: Value,
    right: Value,
) -> Result<Value, Fail> {
    if op == Arithmetic::Remainder {
        return fail(10, "E-Float", "`%` applied to floats");
    }
    Ok(Value::Float(ty, ty.apply(op, float(left)?, float(right)?)))
}

/// `τ(e)` for a float type `τ` ([E-Float]): the integer or float nearest,
/// ties to even, never stuck.
fn to_float(ty: FloatType, operand: Value) -> Result<Value, Fail> {
    Ok(Value::Float(
        ty,
        match operand {
            Value::Int(n) => ty.from_int(&n),
            Value::Float(_, value) => ty.round(value),
            _ => return fail(10, "E-Float", "a conversion to a float of a non-number"),
        },
    ))
}

fn compare(comparison: Comparison, left: &Value, right: &Value) -> Result<bool, Fail> {
    Ok(match (left, right) {
        (Value::Float(_, a), Value::Float(_, b)) => a.compare(comparison, *b),
        (Value::Int(a), Value::Int(b)) => match comparison {
            Comparison::Equal => a == b,
            Comparison::NotEqual => a != b,
            Comparison::Less => a < b,
            Comparison::LessEqual => a <= b,
            Comparison::Greater => a > b,
            Comparison::GreaterEqual => a >= b,
        },
        (a, b) => match comparison {
            Comparison::Equal => a == b,
            Comparison::NotEqual => a != b,
            _ => return fail(10, "E-Arith", "values of this type are not ordered"),
        },
    })
}

fn sign(operator: Arithmetic) -> &'static str {
    match operator {
        Arithmetic::Add => "+",
        Arithmetic::Subtract => "-",
        Arithmetic::Multiply => "*",
        Arithmetic::Divide => "÷",
        Arithmetic::Remainder => "mod",
    }
}

/// The bytes contributed by an interpolation operand. Both interpreters
/// check its type independently when reading a program.
pub(crate) fn append_text_part(out: &mut String, value: Value) -> Result<(), &'static str> {
    match value {
        Value::String(s) => out.push_str(&s),
        Value::Int(i) => {
            use std::fmt::Write;
            write!(out, "{i}").expect("writing to a String");
        }
        _ => return Err("interpolation requires an integer or a string"),
    }
    Ok(())
}

fn byte_position(value: &Int) -> Option<usize> {
    value.to_i128().and_then(|i| usize::try_from(i).ok())
}

fn scalar_boundary(text: Value, index: Value) -> Result<Value, Fail> {
    let Value::String(s) = text else {
        return fail(10, "E-Text", "a scalar boundary requires a string");
    };
    Ok(Value::Bool(
        byte_position(&integer(index)?).is_some_and(|i| s.is_char_boundary(i)),
    ))
}

fn valid_range(value: &Value, from: usize, to: usize) -> bool {
    match value {
        Value::Vector(items) => from <= to && to <= items.len(),
        Value::String(text) => text.get(from..to).is_some(),
        _ => false,
    }
}

fn range_value(value: Value, from: usize, to: usize) -> Option<Value> {
    match value {
        Value::Vector(mut items) if from <= to && to <= items.len() => {
            items.truncate(to);
            Some(Value::Vector(items.split_off(from)))
        }
        Value::String(text) => text.get(from..to).map(|s| Value::String(s.to_owned())),
        _ => None,
    }
}

/// A text as the vector of its UTF-8 bytes, each a `u8` ([E-Bytes]); any
/// other value as it is.
pub(crate) fn text_bytes(value: Value) -> Value {
    match value {
        Value::String(text) => Value::Vector(
            text.bytes()
                .map(|byte| Value::Int(Int::from_u64(u64::from(byte))))
                .collect(),
        ),
        other => other,
    }
}

/// The text that a vector of `u8` encodes, or the length of its longest
/// well-formed prefix ([E-AsText]), by the validation of the standard
/// library.
pub(crate) fn bytes_text(value: &Value) -> Result<String, usize> {
    let Value::Vector(items) = value else {
        return Err(0);
    };
    let bytes: Vec<u8> = items
        .iter()
        .map(|item| match item {
            Value::Int(byte) => byte.to_i128().and_then(|byte| u8::try_from(byte).ok()),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or(0usize)?;
    String::from_utf8(bytes).map_err(|error| error.utf8_error().valid_up_to())
}

fn value_len(value: &Value) -> Result<Int, Fail> {
    match value {
        Value::Vector(items) => Ok(Int::from_u64(items.len() as u64)),
        Value::String(s) => Ok(Int::from_u64(s.len() as u64)),
        Value::Map(entries) => Ok(Int::from_u64(entries.len() as u64)),
        _ => fail(10, "E-Arith", "`len` applied to a value without a length"),
    }
}

impl Evaluator<'_> {
    /// `e ⇓ v` in a pure read context (such as inside a function body).
    fn value(&self, expr: &Expr, env: &dyn Env) -> Result<Value, Fail> {
        Ok(match expr {
            Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
            Expr::Boolean(value) => Value::Bool(*value),
            Expr::Integer(value, _) => Value::Int(value.clone()),
            Expr::Float(value, ty) => Value::Float(*ty, *value),
            Expr::String(value) => Value::String(value.clone()),
            Expr::Var(var, _) => env.get(*var)?,
            Expr::Old(idx, _) => env.get_old(*idx)?,
            // A box is its value ([E-Box]), and so is a cell ([E-Cell]).
            Expr::Move(inner, _)
            | Expr::Box(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Cell(inner, _)
            | Expr::Contents(inner, _) => self.value(inner, env)?,
            Expr::FloatArithmetic(op, left, right, ty) => {
                let left = self.value(left, env)?;
                let right = self.value(right, env)?;
                float_arithmetic(*op, *ty, left, right)?
            }
            Expr::FloatNegate(operand, ty) => {
                Value::Float(*ty, ty.negate(float(self.value(operand, env)?)?))
            }
            Expr::ToFloat(operand, ty) => to_float(*ty, self.value(operand, env)?)?,
            Expr::Borrow(_, place, _) => {
                let mut current = env.get(VarRef::Local(place.root))?;
                for step in &place.steps {
                    match step {
                        PlaceStep::Unbox(_) | PlaceStep::Open(_) => {}
                        PlaceStep::Field(_, fidx, _) => {
                            let Value::Struct { mut fields, .. } = current else {
                                return fail(10, "E-Field", "field access on non-struct");
                            };
                            current = fields.swap_remove(*fidx);
                        }
                        PlaceStep::Index(idx_expr, _) => {
                            let Value::Vector(mut items) = current else {
                                return fail(10, "E-Index", "index on non-vector");
                            };
                            let idx = integer(self.value(idx_expr, env)?)?;
                            let Some(i) = idx
                                .to_i128()
                                .filter(|&i| i >= 0 && (i as usize) < items.len())
                            else {
                                return fail(
                                    7,
                                    "E-Index",
                                    format!(
                                        "index {idx} is out of bounds for length {}",
                                        items.len()
                                    ),
                                );
                            };
                            current = items.swap_remove(i as usize);
                        }
                        PlaceStep::Range(from_expr, to_expr, _) => {
                            let from = integer(self.value(from_expr, env)?)?;
                            let to = integer(self.value(to_expr, env)?)?;
                            let len = value_len(&current)?;
                            let part = byte_position(&from)
                                .zip(byte_position(&to))
                                .and_then(|(a, b)| range_value(current, a, b));
                            let Some(part) = part else {
                                return fail(
                                    7,
                                    "E-Slice",
                                    format!("invalid slice {from}..{to} for length {len}"),
                                );
                            };
                            current = part;
                        }
                        PlaceStep::Bytes => current = text_bytes(current),
                    }
                }
                current
            }
            Expr::Field(base, _, fidx, _) => {
                let base_val = self.value(base, env)?;
                let Value::Struct { mut fields, .. } = base_val else {
                    return fail(10, "E-Field", "field access on non-struct");
                };
                fields.swap_remove(*fidx)
            }
            Expr::Index(base, idx_expr, _) => {
                let base_val = self.value(base, env)?;
                let Value::Vector(mut items) = base_val else {
                    return fail(10, "E-Index", "index on non-vector");
                };
                let idx = integer(self.value(idx_expr, env)?)?;
                let Some(i) = idx
                    .to_i128()
                    .filter(|&i| i >= 0 && (i as usize) < items.len())
                else {
                    return fail(
                        7,
                        "E-Index",
                        format!("index {idx} is out of bounds for length {}", items.len()),
                    );
                };
                items.swap_remove(i as usize)
            }
            Expr::Struct(sid, fields, _) => {
                let mut vals = Vec::with_capacity(fields.len());
                for f in fields {
                    vals.push(self.value(f, env)?);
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
                    vals.push(self.value(f, env)?);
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
                    vals.push(self.value(item, env)?);
                }
                Value::Vector(vals)
            }
            Expr::EmptyMap(_) => Value::Map(BTreeMap::new()),
            Expr::Len(place) => Value::Int(value_len(&self.value(place, env)?)?),
            Expr::Clone(place, _) => self.value(place, env)?,
            Expr::TextJoin(parts) => {
                let mut text = String::new();
                for part in parts {
                    let value = self.value(part, env)?;
                    if let Err(message) = append_text_part(&mut text, value) {
                        return fail(10, "E-Text", message);
                    }
                }
                if self.frames.denies_text(text.len()) {
                    return fail(0, "E-Exhaust", "interpolation exceeds text capacity");
                }
                Value::String(text)
            }
            Expr::ScalarBoundary(text, index) => {
                scalar_boundary(self.value(text, env)?, self.value(index, env)?)?
            }
            Expr::Trim(arg) => {
                let Value::String(s) = self.value(arg, env)? else {
                    return fail(10, "E-Fn", "`trim` expects a string");
                };
                Value::String(s.trim().to_string())
            }
            Expr::Not(operand) => Value::Bool(!boolean(self.value(operand, env)?)?),
            Expr::Total(overflow, op, left, right, ty) => {
                let left = integer(self.value(left, env)?)?;
                let right = integer(self.value(right, env)?)?;
                Value::Int(overflow.apply(*op, &left, &right, *ty, &self.config.usize_max))
            }
            Expr::Convert(operand, ty) => {
                let value = integer(self.value(operand, env)?)?;
                if !self
                    .config
                    .fits(&Value::Int(value.clone()), &Type::Int(*ty))
                {
                    return fail(
                        7,
                        "E-Convert",
                        format!("{value} is not a value of {}", ty.name()),
                    );
                }
                Value::Int(value)
            }
            Expr::Negate(operand, ty) => {
                let operand = integer(self.value(operand, env)?)?;
                let result = operand.negate();
                if !self
                    .config
                    .fits(&Value::Int(result.clone()), &Type::Int(*ty))
                {
                    return fail(
                        7,
                        "E-Arith",
                        format!("-{operand} = {result} is not a value of {}", ty.name()),
                    );
                }
                Value::Int(result)
            }
            Expr::Arithmetic(operator, left, right, ty) => {
                let left = integer(self.value(left, env)?)?;
                let right = integer(self.value(right, env)?)?;
                let result = match operator {
                    Arithmetic::Add => left.plus(&right),
                    Arithmetic::Subtract => left.minus(&right),
                    Arithmetic::Multiply => left.times(&right),
                    Arithmetic::Divide | Arithmetic::Remainder => {
                        let Some((quotient, remainder)) = left.divide(&right) else {
                            return fail(
                                7,
                                "E-Arith",
                                format!("{left} {} 0: the divisor is zero", sign(*operator)),
                            );
                        };
                        if *operator == Arithmetic::Divide {
                            quotient
                        } else {
                            remainder
                        }
                    }
                };
                if !self
                    .config
                    .fits(&Value::Int(result.clone()), &Type::Int(*ty))
                {
                    return fail(
                        7,
                        "E-Arith",
                        format!(
                            "{left} {} {right} = {result} is not a value of {}",
                            sign(*operator),
                            ty.name()
                        ),
                    );
                }
                Value::Int(result)
            }
            Expr::Compare(comparison, left, right) => {
                let left = self.value(left, env)?;
                let right = self.value(right, env)?;
                Value::Bool(compare(*comparison, &left, &right)?)
            }
            Expr::And(left, right) => {
                Value::Bool(boolean(self.value(left, env)?)? && boolean(self.value(right, env)?)?)
            }
            Expr::Or(left, right) => {
                Value::Bool(boolean(self.value(left, env)?)? || boolean(self.value(right, env)?)?)
            }
            // [E-Select]: the condition and both branches are evaluated, in
            // that order, and then one value is chosen.
            Expr::Cond(Choice::Select, condition, chosen, other, _) => {
                let holds = boolean(self.value(condition, env)?)?;
                let chosen = self.value(chosen, env)?;
                let other = self.value(other, env)?;
                if holds { chosen } else { other }
            }
            // [E-Cond]: only the branch that the condition chooses is
            // evaluated.
            Expr::Cond(Choice::Branch, condition, chosen, other, _) => {
                if boolean(self.value(condition, env)?)? {
                    self.value(chosen, env)?
                } else {
                    self.value(other, env)?
                }
            }
            Expr::Call(id, arguments, _) => {
                let function = &self.program.functions[*id];
                let mut values = Vec::new();
                for argument in arguments {
                    values.push(self.value(argument, env)?);
                }
                let inner = SignatureEnv {
                    parameters: &values,
                    old_parameters: &values,
                    fields: &[],
                };
                if let Some(precondition) = &function.precondition
                    && !self.holds(precondition, &inner)?
                {
                    return fail(
                        7,
                        "E-Fn",
                        format!(
                            "the precondition of `{}` is false for ({})",
                            function.name,
                            list(&values)
                        ),
                    );
                }
                if self.frames.denies(&function.name) {
                    return fail(0, "E-Exhaust", "function frame refused");
                }
                self.value(&function.body, &inner)?
            }
            Expr::TasksEmpty(_, _) => {
                return fail(10, "E-Fn", "`tasks⟨f⟩()` cannot be evaluated in a function");
            }
            Expr::Count(var) => Value::Int(Int::from_u64(env.get_task_count(*var)? as u64)),
            Expr::UsizeMax => Value::Int(self.config.usize_max.clone()),
        })
    }

    /// The value of a term of a formula ([E-Formula]): over the mathematical
    /// integers, total, and with no obligation of its own.
    fn term(&self, expr: &Expr, env: &dyn Env) -> Result<Value, Fail> {
        Ok(match expr {
            Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
            Expr::Boolean(value) => Value::Bool(*value),
            Expr::Integer(value, _) => Value::Int(value.clone()),
            Expr::Float(value, ty) => Value::Float(*ty, *value),
            Expr::String(value) => Value::String(value.clone()),
            Expr::Var(var, _) => env.get(*var)?,
            Expr::Old(idx, _) => env.get_old(*idx)?,
            Expr::Move(inner, _)
            | Expr::Box(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Cell(inner, _)
            | Expr::Contents(inner, _) => self.term(inner, env)?,
            // A float operation is total ([E-Float]): a term has the value
            // that a run computes.
            Expr::FloatArithmetic(op, left, right, ty) => {
                let left = self.term(left, env)?;
                let right = self.term(right, env)?;
                float_arithmetic(*op, *ty, left, right)?
            }
            Expr::FloatNegate(operand, ty) => {
                Value::Float(*ty, ty.negate(float(self.term(operand, env)?)?))
            }
            Expr::ToFloat(operand, ty) => to_float(*ty, self.term(operand, env)?)?,
            Expr::Borrow(_, place, _) => {
                let mut current = env.get(VarRef::Local(place.root))?;
                for step in &place.steps {
                    match step {
                        PlaceStep::Unbox(_) | PlaceStep::Open(_) => {}
                        PlaceStep::Field(_, fidx, _) => {
                            if let Value::Struct { mut fields, .. } = current {
                                current = fields.swap_remove(*fidx);
                            }
                        }
                        PlaceStep::Index(idx_expr, elem_ty) => {
                            if let Value::Vector(mut items) = current {
                                let idx = integer(self.term(idx_expr, env)?)?;
                                current = match idx
                                    .to_i128()
                                    .filter(|&i| i >= 0 && (i as usize) < items.len())
                                {
                                    Some(i) => items.swap_remove(i as usize),
                                    None => self.default_formula_value(elem_ty),
                                };
                            }
                        }
                        // An invalid range in a formula denotes the empty value
                        // of its container type ([E-Formula]).
                        PlaceStep::Range(from_expr, to_expr, container) => {
                            let from = integer(self.term(from_expr, env)?)?;
                            let to = integer(self.term(to_expr, env)?)?;
                            current = byte_position(&from)
                                .zip(byte_position(&to))
                                .and_then(|(a, b)| range_value(current, a, b))
                                .unwrap_or_else(|| self.default_formula_value(container));
                        }
                        PlaceStep::Bytes => current = text_bytes(current),
                    }
                }
                current
            }
            Expr::Field(base, _, fidx, _) => {
                let Value::Struct { mut fields, .. } = self.term(base, env)? else {
                    return fail(10, "E-Formula", "field access on non-struct in formula");
                };
                fields.swap_remove(*fidx)
            }
            Expr::Index(base, idx_expr, elem_ty) => {
                let Value::Vector(mut items) = self.term(base, env)? else {
                    return fail(10, "E-Formula", "index on non-vector in formula");
                };
                let idx = integer(self.term(idx_expr, env)?)?;
                // [E-Formula]: an out-of-range index in a formula denotes a
                // deterministic value of the element type.
                match idx
                    .to_i128()
                    .filter(|&i| i >= 0 && (i as usize) < items.len())
                {
                    Some(i) => items.swap_remove(i as usize),
                    None => self.default_formula_value(elem_ty),
                }
            }
            Expr::Struct(sid, fields, _) => {
                let mut vals = Vec::with_capacity(fields.len());
                for f in fields {
                    vals.push(self.term(f, env)?);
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
                    vals.push(self.term(f, env)?);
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
                    vals.push(self.term(item, env)?);
                }
                Value::Vector(vals)
            }
            Expr::EmptyMap(_) => Value::Map(BTreeMap::new()),
            Expr::Len(place) => Value::Int(value_len(&self.term(place, env)?)?),
            Expr::Clone(place, _) => self.term(place, env)?,
            Expr::TextJoin(parts) => {
                let mut text = String::new();
                for part in parts {
                    let value = self.term(part, env)?;
                    if let Err(message) = append_text_part(&mut text, value) {
                        return fail(10, "E-Text", message);
                    }
                }
                Value::String(text)
            }
            Expr::ScalarBoundary(text, index) => {
                scalar_boundary(self.term(text, env)?, self.term(index, env)?)?
            }
            Expr::Trim(arg) => {
                let Value::String(s) = self.term(arg, env)? else {
                    return fail(10, "E-Formula", "`trim` expects a string");
                };
                Value::String(s.trim().to_string())
            }
            Expr::Not(operand) => Value::Bool(!boolean(self.term(operand, env)?)?),
            Expr::Negate(operand, _) => Value::Int(integer(self.term(operand, env)?)?.negate()),
            // A conversion denotes the same integer ([I6]); a formula carries
            // no obligation ([E-Formula]).
            Expr::Convert(operand, _) => Value::Int(integer(self.term(operand, env)?)?),
            // A total operator has a value for all its operands ([E-Formula]).
            Expr::Total(overflow, op, left, right, ty) => {
                let left = integer(self.term(left, env)?)?;
                let right = integer(self.term(right, env)?)?;
                Value::Int(overflow.apply(*op, &left, &right, *ty, &self.config.usize_max))
            }
            Expr::Arithmetic(operator, left, right, _) => {
                let left = integer(self.term(left, env)?)?;
                let right = integer(self.term(right, env)?)?;
                Value::Int(match operator {
                    Arithmetic::Add => left.plus(&right),
                    Arithmetic::Subtract => left.minus(&right),
                    Arithmetic::Multiply => left.times(&right),
                    Arithmetic::Divide => left.divide(&right).map_or(Int::zero(), |pair| pair.0),
                    Arithmetic::Remainder => {
                        left.divide(&right).map_or(left.clone(), |pair| pair.1)
                    }
                })
            }
            Expr::Compare(comparison, left, right) => {
                let left = self.term(left, env)?;
                let right = self.term(right, env)?;
                Value::Bool(compare(*comparison, &left, &right)?)
            }
            Expr::And(left, right) => {
                let left = boolean(self.term(left, env)?)?;
                let right = boolean(self.term(right, env)?)?;
                Value::Bool(left && right)
            }
            Expr::Or(left, right) => {
                let left = boolean(self.term(left, env)?)?;
                let right = boolean(self.term(right, env)?)?;
                Value::Bool(left || right)
            }
            // A formula has no order of evaluation and its terms are total
            // ([E-Formula]), so `‽` is `?` here.
            Expr::Cond(_, condition, chosen, other, _) => {
                if boolean(self.term(condition, env)?)? {
                    self.term(chosen, env)?
                } else {
                    self.term(other, env)?
                }
            }
            Expr::Call(id, arguments, _) => {
                let mut values = Vec::new();
                for argument in arguments {
                    values.push(self.term(argument, env)?);
                }
                let inner = SignatureEnv {
                    parameters: &values,
                    old_parameters: &values,
                    fields: &[],
                };
                self.term(&self.program.functions[*id].body, &inner)?
            }
            Expr::TasksEmpty(_, _) => Value::TaskSet(0),
            Expr::Count(var) => Value::Int(Int::from_u64(env.get_task_count(*var)? as u64)),
            Expr::UsizeMax => Value::Int(self.config.usize_max.clone()),
        })
    }

    fn default_formula_value(&self, ty: &Type) -> Value {
        self.default_value_within(ty, &mut Vec::new())
            .unwrap_or(Value::Int(Int::zero()))
    }

    /// The value that an element out of range denotes in a formula
    /// ([E-Formula]), or `None` where `ty` has no value in which a type of
    /// `path` does not recur. A type recurs only through a box ([T1]): a
    /// variant takes its first constructor that does not recur, and a type
    /// with no value at all denotes zero, which no value of it can equal.
    fn default_value_within(&self, ty: &Type, path: &mut Vec<Type>) -> Option<Value> {
        let ty = ty.deref_type().unboxed();
        Some(match ty {
            Type::Bool => Value::Bool(false),
            Type::Int(_) => Value::Int(Int::zero()),
            Type::String => Value::String(String::new()),
            Type::Struct(sid, name) => {
                if path.contains(ty) {
                    return None;
                }
                path.push(ty.clone());
                let fields = self.program.structs[*sid]
                    .fields
                    .iter()
                    .map(|f| self.default_value_within(&f.ty, path))
                    .collect::<Option<Vec<_>>>();
                path.pop();
                Value::Struct {
                    ty: *sid,
                    name: name.clone(),
                    fields: fields?,
                }
            }
            Type::Variant(vid, name) => {
                if path.contains(ty) {
                    return None;
                }
                path.push(ty.clone());
                let chosen = self.program.variants[*vid]
                    .constructors
                    .iter()
                    .enumerate()
                    .find_map(|(index, ctor)| {
                        ctor.fields
                            .iter()
                            .map(|f| self.default_value_within(&f.ty, path))
                            .collect::<Option<Vec<_>>>()
                            .map(|fields| (index, fields))
                    });
                path.pop();
                let (constructor, fields) = chosen?;
                Value::Variant {
                    ty: *vid,
                    name: name.clone(),
                    constructor,
                    constructor_name: self.program.variants[*vid].constructors[constructor]
                        .name
                        .clone(),
                    fields,
                }
            }
            Type::Vector(_) => Value::Vector(Vec::new()),
            Type::Map(_, _) => Value::Map(BTreeMap::new()),
            Type::Resource(rid, name) => Value::Resource {
                ty: *rid,
                name: name.clone(),
                id: 0,
            },
            Type::Outcome(oid, _) => {
                if path.contains(ty) {
                    return None;
                }
                path.push(ty.clone());
                let alt = &self.program.outcomes[*oid].alternatives[0];
                let payload = alt
                    .fields
                    .iter()
                    .map(|f| self.default_value_within(&f.ty, path))
                    .collect::<Option<Vec<_>>>();
                path.pop();
                Value::Outcome {
                    ty: *oid,
                    alternative: 0,
                    alternative_name: alt.name.clone(),
                    payload: payload?,
                }
            }
            _ => Value::Int(Int::zero()),
        })
    }

    fn holds(&self, formula: &Expr, env: &dyn Env) -> Result<bool, Fail> {
        boolean(self.term(formula, env)?)
    }
}

/// What a pure extern control gave: the alternative, the payload and the
/// values of its parameters at completion ([E-Extern], RO11).
type Given = (Completion<Value>, Vec<Value>);

struct Machine<'a> {
    frames: &'a StorageRequests<'a>,
    program: &'a Program,
    config: &'a Config,
    host: &'a mut dyn Host,
    /// Synthetic owner slots (`ScopeId = 0`) for entry arguments passed by borrow or view.
    entry_slots: Vec<(VarId, Slot, TagId)>,
    /// Borrow tag table (`[B1]`–`[B5]`).
    tags: TagTable,
    next_scope_id: ScopeId,
    stack: Vec<Activation>,
    tasks: Vec<Task>,
    task_sets: Vec<TaskSet>,
    /// The state of each link by its number, and `None` for one that is no
    /// more. A link belongs to no run (core, section 6.12).
    links: Vec<Option<Link>>,
    runs: Vec<TaskRun>,
    current_task: usize,
    has_turn: bool,
    turns_taken: u64,
    /// Set by the step that ended the execution `exhausted` ([E-Exhaust]).
    exhausted: bool,
    trace: Vec<Event>,
    steps: u64,
    rules: BTreeMap<&'static str, u64>,
    /// What each pure extern control answered, by its arguments ([E-Host]).
    answers: HashMap<(ControlId, Vec<Value>), Given>,
    /// The record of each resource that the host made, by its number
    /// ([E-Resource]).
    resources: BTreeMap<(ResourceId, u64), Record>,
    /// Whether a policy is in force somewhere in the program.
    policed: bool,
    /// Where the statement being run is, for the report of a stuck state.
    location: (String, u32),
}

/// What a step of the host leads to.
enum Answered {
    Fault(String),
    Completed(usize, Vec<Value>),
    Ended(End),
}

/// What the host is given for an awaited operation: the arguments with
/// their borrows read, and the open resources that it consumes.
type HostRequest = (Vec<Value>, Vec<(ResourceId, u64)>);

fn collect_resources(value: &Value, out: &mut Vec<(ResourceId, u64)>) {
    match value {
        Value::Resource { ty, id, .. } => out.push((*ty, *id)),
        Value::Struct { fields, .. }
        | Value::Variant { fields, .. }
        | Value::Vector(fields)
        | Value::Outcome {
            payload: fields, ..
        } => {
            for f in fields {
                collect_resources(f, out);
            }
        }
        Value::Map(entries) => {
            for (k, v) in entries {
                collect_resources(k, out);
                collect_resources(v, out);
            }
        }
        Value::Bool(_)
        | Value::Int(_)
        | Value::Float(..)
        | Value::String(_)
        | Value::Ref { .. }
        | Value::TaskSet(_)
        | Value::Promise(_)
        | Value::Future(_) => {}
    }
}

impl<'a> Machine<'a> {
    fn count(&mut self, clause: &'static str) {
        *self.rules.entry(clause).or_insert(0) += 1;
    }

    fn evaluator(&self) -> Evaluator<'a> {
        Evaluator {
            frames: self.frames,
            program: self.program,
            config: self.config,
        }
    }

    fn body(&self) -> &'a ControlBody {
        let act = self.stack.last().expect("an activation");
        match &act.kind {
            ActivationKind::Control(cid) => self.program.controls[*cid]
                .body
                .as_ref()
                .expect("a defined control"),
            ActivationKind::Boundary { id, in_contingency } => {
                if in_contingency.is_some() {
                    &self.program.boundaries[*id].contingency
                } else {
                    &self.program.boundaries[*id].body
                }
            }
        }
    }

    fn current_name(&self) -> String {
        let act = self.stack.last().expect("an activation");
        match &act.kind {
            ActivationKind::Control(cid) => self.program.controls[*cid].name.clone(),
            ActivationKind::Boundary { id, .. } => self.program.boundaries[*id].name.clone(),
        }
    }

    fn scope(&mut self) -> &mut Scope {
        self.stack
            .last_mut()
            .expect("an activation")
            .scopes
            .last_mut()
            .expect("a scope")
    }

    /// Whether `value` contains an open resource, captured outcome,
    /// non-empty task set or promise ([6.8]).
    fn contains_obligation(&self, value: &Value) -> bool {
        match value {
            Value::Resource { ty, id, .. } => self.is_open(*ty, *id),
            Value::Outcome { .. } | Value::Promise(_) => true,
            Value::TaskSet(set_id) => !self.task_sets[*set_id as usize].members.is_empty(),
            Value::Struct { fields, .. }
            | Value::Variant { fields, .. }
            | Value::Vector(fields) => fields.iter().any(|f| self.contains_obligation(f)),
            Value::Map(entries) => entries
                .iter()
                .any(|(k, v)| self.contains_obligation(k) || self.contains_obligation(v)),
            Value::Bool(_)
            | Value::Int(_)
            | Value::Float(..)
            | Value::String(_)
            | Value::Ref { .. }
            | Value::Future(_) => false,
        }
    }

    /// The state of the link `link`, which is: an end of it is being used.
    fn link(&mut self, link: LinkId, clause: &'static str) -> Result<&mut Option<Link>, Fail> {
        match self.links.get_mut(link as usize) {
            Some(state @ Some(_)) => Ok(state),
            _ => fail(
                10,
                clause,
                format!("the link {link} is no more, and an end of it is used"),
            ),
        }
    }

    /// [E-Abandon]: the promise of `link` is consumed and gives nothing.
    /// Where the future is, the link is spent; where it is gone, the link
    /// is no more.
    fn abandon(&mut self, link: LinkId) -> Result<(), Fail> {
        let state = self.link(link, "E-Abandon")?;
        match state {
            Some(Link::Open) => *state = Some(Link::Spent),
            Some(Link::Gone) => *state = None,
            _ => {
                return fail(
                    10,
                    "E-Abandon",
                    format!("the link {link} has no promise, and one is abandoned"),
                );
            }
        }
        self.count("E-Abandon");
        Ok(())
    }

    /// [E-Take], the last paragraph: the future of `link` leaves it, where
    /// it is destroyed. What was given and not taken is destroyed with it.
    fn leave(&mut self, link: LinkId) -> Result<(), Fail> {
        let state = self.link(link, "E-Take")?;
        match state.take() {
            Some(Link::Open) => *state = Some(Link::Gone),
            Some(Link::Full(value)) => self.destroy(&value)?,
            Some(Link::Spent) => {}
            _ => {
                return fail(
                    10,
                    "E-Take",
                    format!("the link {link} has no future, and one leaves it"),
                );
            }
        }
        Ok(())
    }

    /// Destroys `value`, which contains no obligation: each future in it
    /// leaves its link ([E-Scope], [E-Assign], [E-Temp], [T2]). Nothing
    /// else of a destruction can be seen.
    fn destroy(&mut self, value: &Value) -> Result<(), Fail> {
        match value {
            Value::Future(link) => self.leave(*link),
            Value::Struct { fields, .. }
            | Value::Variant { fields, .. }
            | Value::Vector(fields)
            | Value::Outcome {
                payload: fields, ..
            } => {
                for field in fields {
                    self.destroy(field)?;
                }
                Ok(())
            }
            Value::Map(entries) => {
                for (key, entry) in entries {
                    self.destroy(key)?;
                    self.destroy(entry)?;
                }
                Ok(())
            }
            Value::Bool(_)
            | Value::Int(_)
            | Value::Float(..)
            | Value::String(_)
            | Value::Resource { .. }
            | Value::Ref { .. }
            | Value::TaskSet(_)
            | Value::Promise(_) => Ok(()),
        }
    }

    fn alloc_scope_id(&mut self) -> ScopeId {
        let id = self.next_scope_id;
        self.next_scope_id += 1;
        id
    }

    /// [B1], and [B2] where the access ends another borrow.
    fn access_tag(
        &mut self,
        tag_id: TagId,
        place: &RuntimePlace,
        access: Access,
    ) -> Result<(), Fail> {
        let killed = self.tags.access(tag_id, place, access)?;
        self.count("B1");
        if killed {
            self.count("B2");
        }
        Ok(())
    }

    fn create_borrow_tag(
        &mut self,
        parent_tag: TagId,
        place: RuntimePlace,
        mode: BorrowMode,
    ) -> Result<TagId, Fail> {
        let (tag, killed) = self.tags.create_borrow(parent_tag, place, mode)?;
        self.count("B3");
        if killed {
            self.count("B2");
        }
        Ok(tag)
    }

    fn read_place(&self, place: &RuntimePlace) -> Result<Value, Fail> {
        read_place_from_state(&self.entry_slots, &self.stack, &self.tasks, place)
    }

    /// [E-Extern]: writes what the host leaves behind the arguments lent
    /// exclusively, each a write access through the tag of its argument
    /// ([B1], [B2]), and gives the values of the parameters at completion.
    /// Nothing is written behind an argument of kind `must`. An answer that
    /// writes where it may not, or a value of the wrong type, is a
    /// violation ([E-Host]), whose reason is returned.
    fn host_writes(
        &mut self,
        callee: ControlId,
        arguments: &[Value],
        concrete_args: &[Value],
        writes: Vec<(usize, Value)>,
    ) -> Result<Result<Vec<Value>, String>, Fail> {
        let program = self.program;
        let control = &program.controls[callee];
        let mut completed = concrete_args.to_vec();
        let mut written = Vec::new();
        for (position, value) in writes {
            let Some(parameter) = control.parameters.get(position) else {
                return Ok(Err(format!(
                    "`{}` wrote behind argument {position}, which it does not have",
                    control.name
                )));
            };
            let Type::Ref(BorrowMode::Exclusive, referent) = &parameter.ty else {
                return Ok(Err(format!(
                    "`{}` wrote behind `{}`, which it was not lent exclusively",
                    control.name, parameter.name
                )));
            };
            if written.contains(&position) {
                return Ok(Err(format!(
                    "`{}` wrote behind `{}` twice",
                    control.name, parameter.name
                )));
            }
            written.push(position);
            if !self.config.fits_in_program(program, &value, referent) {
                return Ok(Err(format!(
                    "`{}` left {value} behind `{}`, which is no value of {referent}",
                    control.name, parameter.name
                )));
            }
            if program.kind(referent) == Kind::Must {
                if value != concrete_args[position] {
                    return Ok(Err(format!(
                        "`{}` changed what `{}` refers to, which has kind must",
                        control.name, parameter.name
                    )));
                }
                continue;
            }
            let Value::Ref { place, tag, .. } = &arguments[position] else {
                return Ok(Err(format!(
                    "`{}` wrote behind `{}`, which holds no borrow",
                    control.name, parameter.name
                )));
            };
            let (place, tag) = (place.clone(), *tag);
            self.write_runtime_place(&place, tag, value.clone(), false, Access::Host)?;
            completed[position] = value;
        }
        Ok(Ok(completed))
    }

    /// [E-Extern]: a borrow in the payload of a host is a reborrow, by [B3],
    /// of a place within one of the arguments. The host named the place
    /// (`Value::within`); this makes the borrow, with a tag under the tag of
    /// the argument. An answer that names no such place is not a payload of
    /// the alternative, and the reason is returned ([E-Host]).
    fn lend(&mut self, arguments: &[Value], value: &mut Value, ty: &Type) -> Result<(), String> {
        match value {
            Value::Ref { mode, place, tag } if place.scope == HOST_SCOPE => {
                let Type::Ref(_, referent_ty) = ty else {
                    return Err("a borrow stands where the contract has a value".to_string());
                };
                let (lender, lent, parent) = through_stored_borrows(
                    |at| self.read_place(at),
                    lent_within(arguments, place)?,
                );
                if *mode == BorrowMode::Exclusive && lender != BorrowMode::Exclusive {
                    return Err(format!(
                        "an exclusive borrow within argument {}, which was lent shared",
                        place.var
                    ));
                }
                let referent = self
                    .read_place(&lent)
                    .map_err(|_| format!("a place that is not within argument {}", place.var))?;
                if !self
                    .config
                    .fits_in_program(self.program, &referent, referent_ty)
                {
                    return Err(format!(
                        "a place within argument {} that holds no value of type {referent_ty}",
                        place.var
                    ));
                }
                let made = self
                    .create_borrow_tag(parent, lent.clone(), *mode)
                    .map_err(|failure| failure.detail)?;
                *place = lent;
                *tag = made;
                Ok(())
            }
            Value::Struct { ty: id, fields, .. } if self.program.structs[*id].is_view => {
                let program = self.program;
                for (field, definition) in fields.iter_mut().zip(&program.structs[*id].fields) {
                    self.lend(arguments, field, &definition.ty)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The values of the arguments at entry, which the instrumented
    /// semantics keeps for the precondition and the conditions of the
    /// contract ([E-Formula], [E-Call]). A borrow is read through for it and
    /// no tag changes; a dead one is stuck by [B1]. A parameter that no
    /// formula of the signature mentions is not read: passing a borrow on
    /// is no access (section 6.3).
    fn entry_values(&self, callee: ControlId, arguments: &[Value]) -> Result<Vec<Value>, Fail> {
        let mut out = Vec::with_capacity(arguments.len());
        for (index, argument) in arguments.iter().enumerate() {
            match self.deref_formula(argument) {
                Ok(value) => out.push(value),
                Err(stuck) if self.program.controls[callee].signature_reads(index) => {
                    return Err(stuck);
                }
                // No formula reads it. The place holder is of no type.
                Err(_) => out.push(Value::Vector(Vec::new())),
            }
        }
        Ok(out)
    }

    fn deref_formula(&self, value: &Value) -> Result<Value, Fail> {
        deref_value_formula(
            &self.tags,
            &self.entry_slots,
            &self.stack,
            &self.tasks,
            value,
        )
    }

    /// Recursively materializes any `Value::Ref` by performing a `[B1]` read
    /// access through its tag (used for pure function calls, host calls,
    /// traces, and final entry `Done` payloads).
    fn deref_checked(&mut self, value: &Value) -> Result<Value, Fail> {
        match value {
            Value::Ref { place, tag, .. } => {
                self.access_tag(*tag, place, Access::Read)?;
                let inner = self.read_place(place)?;
                self.deref_checked(&inner)
            }
            Value::Struct { ty, name, fields } => {
                let mut out = Vec::with_capacity(fields.len());
                for f in fields {
                    out.push(self.deref_checked(f)?);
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
                    out.push(self.deref_checked(f)?);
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

    fn find_local_slot(&self, var: VarId) -> Result<(ScopeId, Slot, TagId), Fail> {
        let var_name = &self.body().vars[var].name;
        let activation = self.stack.last().expect("an activation");
        for scope in activation.scopes.iter().rev() {
            if let Some((_, slot, owner_tag)) = scope.slots.iter().find(|(s, _, _)| *s == var) {
                return Ok((scope.id, slot.clone(), *owner_tag));
            }
        }
        fail(
            2,
            "E-Var",
            format!("`{var_name}` has no value on this history"),
        )
    }

    fn slot_mut(&mut self, scope_id: ScopeId, var: VarId) -> Option<&mut Slot> {
        if scope_id == 0 {
            return self
                .entry_slots
                .iter_mut()
                .find(|(v, _, _)| *v == var)
                .map(|(_, s, _)| s);
        }
        for act in self.stack.iter_mut().rev() {
            for scope in act.scopes.iter_mut().rev() {
                if scope.id == scope_id {
                    return scope
                        .slots
                        .iter_mut()
                        .find(|(v, _, _)| *v == var)
                        .map(|(_, s, _)| s);
                }
            }
        }
        for task in &mut self.tasks {
            for act in task.stack.iter_mut().rev() {
                for scope in act.scopes.iter_mut().rev() {
                    if scope.id == scope_id {
                        return scope
                            .slots
                            .iter_mut()
                            .find(|(v, _, _)| *v == var)
                            .map(|(_, s, _)| s);
                    }
                }
            }
        }
        None
    }

    /// Resolves a syntactic `Place` into `(RuntimePlace, TagId)` through any
    /// borrow root or borrow-typed view field.
    fn resolve_place(&mut self, place: &Place) -> Result<(RuntimePlace, TagId), Fail> {
        let var_name = self.body().vars[place.root].name.clone();
        let (scope_id, slot, owner_tag) = self.find_local_slot(place.root)?;
        let Slot::Available(root_val) = slot else {
            return fail(
                2,
                "E-Var",
                format!("`{var_name}` has been moved on this history"),
            );
        };
        let (mut cur_place, mut cur_tag) = match root_val {
            Value::Ref { place, tag, .. } => (place, tag),
            _ => (RuntimePlace::root(scope_id, place.root), owner_tag),
        };
        for step in &place.steps {
            match step {
                // A box is its value: the step names no component ([E-Box]).
                PlaceStep::Unbox(_) => {}
                PlaceStep::Field(_, fidx, _) => {
                    self.tags.live(cur_tag)?;
                    let current_val = self.read_place(&cur_place)?;
                    let Value::Struct { fields, .. } = current_val else {
                        return fail(10, "E-Field", "field access on non-struct");
                    };
                    if let Value::Ref {
                        place: fplace,
                        tag: ftag,
                        ..
                    } = &fields[*fidx]
                    {
                        cur_place = fplace.clone();
                        cur_tag = *ftag;
                    } else {
                        cur_place.steps.push(RuntimeStep::Field(*fidx));
                    }
                }
                PlaceStep::Index(idx_expr, _) => {
                    let idx_val = integer(self.eval_expr(idx_expr, false)?)?;
                    self.tags.live(cur_tag)?;
                    let current_val = self.read_place(&cur_place)?;
                    let Value::Vector(items) = current_val else {
                        return fail(10, "E-Index", "index on non-vector");
                    };
                    let Some(i) = idx_val
                        .to_i128()
                        .filter(|&i| i >= 0 && (i as usize) < items.len())
                    else {
                        return fail(
                            7,
                            "E-Index",
                            format!(
                                "index {idx_val} is out of bounds for length {}",
                                items.len()
                            ),
                        );
                    };
                    cur_place = cur_place.element(i as usize);
                }
                // [E-Slice]: the bounds, then the range of the vector, or
                // of the range that the place already is.
                PlaceStep::Range(from_expr, to_expr, _) => {
                    let from_val = integer(self.eval_expr(from_expr, false)?)?;
                    let to_val = integer(self.eval_expr(to_expr, false)?)?;
                    self.tags.live(cur_tag)?;
                    let current_val = self.read_place(&cur_place)?;
                    let bounds = byte_position(&from_val).zip(byte_position(&to_val));
                    let Some((from, to)) = bounds.filter(|&(a, b)| valid_range(&current_val, a, b))
                    else {
                        let len = value_len(&current_val)?;
                        return fail(
                            7,
                            "E-Slice",
                            format!("invalid slice {from_val}..{to_val} for length {len}"),
                        );
                    };
                    cur_place = cur_place.range(from, to);
                }
                // [E-Bytes]: the same place, read as its bytes.
                PlaceStep::Bytes => cur_place = cur_place.bytes(),
                // [E-Open], [B6]: the cell is read through the tag it is
                // reached by, the earlier borrows of its contents end, and
                // the contents are borrowed under a tag of their own.
                PlaceStep::Open(_) => {
                    let (tag, contents, killed) = self.tags.open(cur_tag, &cur_place)?;
                    self.count("B1");
                    self.count("B6");
                    if killed {
                        self.count("B2");
                    }
                    cur_place = contents;
                    cur_tag = tag;
                }
            }
        }
        Ok((cur_place, cur_tag))
    }

    /// If `expr` is a place chain (`Var` followed by `Field`/`Index`), resolves
    /// it to `(RuntimePlace, TagId)` so reads access only the leaf component (`[B5]`).
    fn resolve_expr_place(&mut self, expr: &Expr) -> Result<Option<(RuntimePlace, TagId)>, Fail> {
        match expr {
            Expr::Var(VarRef::Local(id), _) => {
                let var_name = self.body().vars[*id].name.clone();
                let (scope_id, slot, owner_tag) = self.find_local_slot(*id)?;
                let Slot::Available(root_val) = slot else {
                    return fail(
                        2,
                        "E-Var",
                        format!("`{var_name}` has been moved on this history"),
                    );
                };
                match root_val {
                    Value::Ref { place, tag, .. } => Ok(Some((place, tag))),
                    _ => Ok(Some((RuntimePlace::root(scope_id, *id), owner_tag))),
                }
            }
            Expr::Field(base, _, fidx, expr_ty) => {
                let Some((mut cur_place, mut cur_tag)) = self.resolve_expr_place(base)? else {
                    return Ok(None);
                };
                self.tags.live(cur_tag)?;
                let current_val = self.read_place(&cur_place)?;
                let Value::Struct { fields, .. } = current_val else {
                    return fail(10, "E-Field", "field access on non-struct");
                };
                if !matches!(expr_ty, Type::Ref(_, _))
                    && let Value::Ref {
                        place: fplace,
                        tag: ftag,
                        ..
                    } = &fields[*fidx]
                {
                    cur_place = fplace.clone();
                    cur_tag = *ftag;
                } else {
                    cur_place.steps.push(RuntimeStep::Field(*fidx));
                }
                Ok(Some((cur_place, cur_tag)))
            }
            Expr::Index(base, idx_expr, _) => {
                let Some((cur_place, cur_tag)) = self.resolve_expr_place(base)? else {
                    return Ok(None);
                };
                let idx_val = integer(self.eval_expr(idx_expr, false)?)?;
                self.tags.live(cur_tag)?;
                let current_val = self.read_place(&cur_place)?;
                let Value::Vector(items) = current_val else {
                    return fail(10, "E-Index", "index on non-vector");
                };
                let Some(i) = idx_val
                    .to_i128()
                    .filter(|&i| i >= 0 && (i as usize) < items.len())
                else {
                    return fail(
                        7,
                        "E-Index",
                        format!(
                            "index {idx_val} is out of bounds for length {}",
                            items.len()
                        ),
                    );
                };
                Ok(Some((cur_place.element(i as usize), cur_tag)))
            }
            Expr::Unbox(inner, _) => self.resolve_expr_place(inner),
            _ => Ok(None),
        }
    }

    /// Writes `new_val` at `place` through `tag` (`[B1]`, `[B2]`, `[E-Assign]`).
    fn write_runtime_place(
        &mut self,
        place: &RuntimePlace,
        tag: TagId,
        new_val: Value,
        check_replaced_obligation: bool,
        access: Access,
    ) -> Result<(), Fail> {
        self.access_tag(tag, place, access)?;
        let Some(slot_clone) =
            find_slot_ref(&self.entry_slots, &self.stack, &self.tasks, place).cloned()
        else {
            return fail(4, "B1", "assignment target scope has ended");
        };
        if place.steps.is_empty() {
            if check_replaced_obligation
                && let Slot::Available(old_val) = &slot_clone
                && self.contains_obligation(old_val)
            {
                return fail(
                    5,
                    "E-Assign",
                    "overwriting slot destroys an uncompleted obligation",
                );
            }
            // [E-Assign]: the value that is replaced is destroyed.
            if check_replaced_obligation && let Slot::Available(old_val) = &slot_clone {
                self.destroy(old_val)?;
            }
            let slot = self.slot_mut(place.scope, place.var).expect("slot exists");
            *slot = Slot::Available(new_val);
            return Ok(());
        }
        let Slot::Available(mut root_val) = slot_clone else {
            return fail(2, "E-Assign", "assignment target slot has been moved");
        };
        let replaced = update_nested(&mut root_val, &place.steps, new_val)?;
        if check_replaced_obligation && self.contains_obligation(&replaced) {
            return fail(
                5,
                "E-Assign",
                "overwriting component destroys an uncompleted obligation",
            );
        }
        if check_replaced_obligation {
            self.destroy(&replaced)?;
        }
        let slot = self.slot_mut(place.scope, place.var).expect("slot exists");
        *slot = Slot::Available(root_val);
        Ok(())
    }

    /// Evaluates an expression `expr` in the current activation, checking
    /// borrow tags (`[B1]`–`[B4]`), moving slots when `consumed` is true and
    /// the variable's type does not have kind `copy` (`[E-Var]`, `[O3]`), and
    /// checking temporary obligations when `consumed` is false (`[E-Temp]`).
    fn eval_expr(&mut self, expr: &Expr, consumed: bool) -> Result<Value, Fail> {
        let is_temp = matches!(
            expr,
            Expr::Struct(_, _, _)
                | Expr::Box(_, _)
                | Expr::Cell(_, _)
                | Expr::Contents(_, _)
                | Expr::Variant(_, _, _, _)
                | Expr::Vector(_, _)
                | Expr::EmptyMap(_)
                | Expr::Clone(_, _)
                | Expr::Call(_, _, _)
        );
        let value = match expr {
            Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
            Expr::Boolean(v) => Value::Bool(*v),
            Expr::Integer(v, _) => Value::Int(v.clone()),
            Expr::Float(v, ty) => Value::Float(*ty, *v),
            Expr::String(v) => Value::String(v.clone()),
            Expr::FloatArithmetic(op, left, right, ty) => {
                let left = self.eval_expr(left, false)?;
                let right = self.eval_expr(right, false)?;
                self.count("E-Float");
                float_arithmetic(*op, *ty, left, right)?
            }
            Expr::FloatNegate(operand, ty) => {
                let operand = float(self.eval_expr(operand, false)?)?;
                self.count("E-Float");
                Value::Float(*ty, ty.negate(operand))
            }
            Expr::ToFloat(operand, ty) => {
                let operand = self.eval_expr(operand, false)?;
                self.count("E-Float");
                to_float(*ty, operand)?
            }
            Expr::Var(VarRef::Local(id), expr_ty) => {
                let var_name = self.body().vars[*id].name.clone();
                let var_ty = self.body().vars[*id].ty.clone();
                let (scope_id, slot, owner_tag) = self.find_local_slot(*id)?;
                let Slot::Available(val) = slot else {
                    return fail(
                        2,
                        "E-Var",
                        format!("`{var_name}` has been moved on this history"),
                    );
                };
                if matches!(var_ty, Type::Ref(_, _)) {
                    if matches!(expr_ty, Type::Ref(_, _)) {
                        // [W8]: passing the borrow itself (copying `&τ` or moving `&~τ`).
                        // Copying a shared borrow copies its tag; moving an exclusive
                        // borrow moves its tag. Neither is an access to the referent.
                        if consumed && self.program.kind(&var_ty) != Kind::Copy {
                            let own_place = RuntimePlace::root(scope_id, *id);
                            self.access_tag(owner_tag, &own_place, Access::Move)?;
                            *self.slot_mut(scope_id, *id).expect("slot") = Slot::Moved;
                        }
                        self.count("E-Var");
                        val
                    } else {
                        // [W8]: dereferencing a borrow name to read its referent value.
                        if consumed && self.program.kind(expr_ty) != Kind::Copy {
                            return fail(
                                2,
                                "E-Var",
                                format!("cannot move non-copy value out of borrow `{var_name}`"),
                            );
                        }
                        let Value::Ref { place, tag, .. } = val else {
                            return fail(10, "E-Var", "borrow slot does not hold a reference");
                        };
                        self.access_tag(tag, &place, Access::Read)?;
                        let derefed = self.read_place(&place)?;
                        self.count("E-Var");
                        derefed
                    }
                } else {
                    let is_copy = self.program.kind(&var_ty) == Kind::Copy;
                    let own_place = RuntimePlace::root(scope_id, *id);
                    if consumed && !is_copy {
                        // [B4]: moving a value out of a slot is a write access through owner tag.
                        self.access_tag(owner_tag, &own_place, Access::Move)?;
                        *self.slot_mut(scope_id, *id).expect("slot") = Slot::Moved;
                        self.count("B4");
                    } else {
                        self.access_tag(owner_tag, &own_place, Access::Read)?;
                    }
                    self.count("E-Var");
                    val
                }
            }
            Expr::Var(_, _) | Expr::Old(_, _) => {
                return fail(10, "E-Var", "a body refers to a name of a signature");
            }
            Expr::Move(inner, _) => self.eval_expr(inner, true)?,
            Expr::Borrow(mode, place, _) => {
                let (rplace, parent_tag) = self.resolve_place(place)?;
                // [E-Open]: the borrow of an opening is the one that
                // resolving its place made ([B6]); any other is made here.
                let tag = if crate::resolve::is_opening(place) {
                    parent_tag
                } else {
                    self.create_borrow_tag(parent_tag, rplace.clone(), *mode)?
                };
                self.count(if crate::resolve::is_opening(place) {
                    "E-Open"
                } else if crate::resolve::is_range(place) {
                    "E-Slice"
                } else if crate::resolve::is_bytes(place) {
                    "E-Bytes"
                } else {
                    "E-Borrow"
                });
                Value::Ref {
                    mode: *mode,
                    place: rplace,
                    tag,
                }
            }
            Expr::Field(base, _, fidx, fty) => {
                if consumed && self.program.kind(fty) != Kind::Copy {
                    return fail(
                        2,
                        "E-Field",
                        "cannot partially move a non-copy field out of a struct",
                    );
                }
                if let Some((rplace, tag)) = self.resolve_expr_place(expr)? {
                    if matches!(fty, Type::Ref(_, _)) {
                        // Copying a `&τ` borrow field out of a view without touching referent.
                        self.tags.live(tag)?;
                        let val = self.read_place(&rplace)?;
                        self.count("E-Field");
                        val
                    } else {
                        self.access_tag(tag, &rplace, Access::Read)?;
                        let val = self.read_place(&rplace)?;
                        self.count("E-Field");
                        val
                    }
                } else {
                    let base_val = self.eval_expr(base, false)?;
                    let Value::Struct { mut fields, .. } = base_val else {
                        return fail(10, "E-Field", "field access on non-struct");
                    };
                    let raw = fields.swap_remove(*fidx);
                    let val = if !matches!(fty, Type::Ref(_, _))
                        && let Value::Ref { place, tag, .. } = &raw
                    {
                        self.access_tag(*tag, place, Access::Read)?;
                        self.read_place(place)?
                    } else {
                        raw
                    };
                    self.count("E-Field");
                    val
                }
            }
            Expr::Index(base, idx_expr, ety) => {
                if consumed && self.program.kind(ety) != Kind::Copy {
                    return fail(
                        2,
                        "E-Index",
                        "cannot partially move a non-copy element out of a vector",
                    );
                }
                if let Some((rplace, tag)) = self.resolve_expr_place(expr)? {
                    self.access_tag(tag, &rplace, Access::Read)?;
                    let val = self.read_place(&rplace)?;
                    self.count("E-Index");
                    val
                } else {
                    let base_val = self.eval_expr(base, false)?;
                    let idx_val = integer(self.eval_expr(idx_expr, false)?)?;
                    let Value::Vector(mut items) = base_val else {
                        return fail(10, "E-Index", "index on non-vector");
                    };
                    let Some(i) = idx_val
                        .to_i128()
                        .filter(|&i| i >= 0 && (i as usize) < items.len())
                    else {
                        return fail(
                            7,
                            "E-Index",
                            format!(
                                "index {idx_val} is out of bounds for length {}",
                                items.len()
                            ),
                        );
                    };
                    self.count("E-Index");
                    items.swap_remove(i as usize)
                }
            }
            Expr::Struct(sid, fields, _) => {
                let vals = if self.program.structs[*sid].is_view {
                    // [E-Operands]: a view constructor evaluates non-lending fields first.
                    self.eval_operands(fields)?
                } else {
                    let mut out = Vec::with_capacity(fields.len());
                    for f in fields {
                        out.push(self.eval_expr(f, true)?);
                    }
                    out
                };
                self.count("E-Build");
                Value::Struct {
                    ty: *sid,
                    name: self.program.structs[*sid].name.clone(),
                    fields: vals,
                }
            }
            Expr::Variant(vid, cidx, fields, _) => {
                let mut vals = Vec::with_capacity(fields.len());
                for f in fields {
                    vals.push(self.eval_expr(f, true)?);
                }
                self.count("E-Build");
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
                    vals.push(self.eval_expr(item, true)?);
                }
                self.count("E-Build");
                Value::Vector(vals)
            }
            Expr::EmptyMap(_) => {
                self.count("E-Build");
                Value::Map(BTreeMap::new())
            }
            Expr::Len(place) => {
                let v = self.eval_expr(place, false)?;
                let v = self.deref_checked(&v)?;
                Value::Int(value_len(&v)?)
            }
            Expr::Clone(place, _) => {
                let v = self.eval_expr(place, false)?;
                let v = self.deref_checked(&v)?;
                self.count("E-Build");
                v
            }
            Expr::Box(inner, _) => {
                let v = self.eval_expr(inner, true)?;
                self.count("E-Box");
                v
            }
            Expr::Unbox(inner, _) => self.eval_expr(inner, consumed)?,
            // [E-Cell]: a cell is the value it is made of, and its contents
            // are the value of the cell that is consumed for them.
            Expr::Cell(inner, _) | Expr::Contents(inner, _) => {
                let v = self.eval_expr(inner, true)?;
                self.count("E-Cell");
                v
            }
            Expr::TextJoin(parts) => {
                let mut text = String::new();
                for part in parts {
                    let value = {
                        let value = self.eval_expr(part, false)?;
                        self.deref_checked(&value)?
                    };
                    if let Err(message) = append_text_part(&mut text, value) {
                        return fail(10, "E-Text", message);
                    }
                }
                if self.frames.denies_text(text.len()) {
                    return fail(0, "E-Exhaust", "interpolation exceeds text capacity");
                }
                self.count("E-Text");
                Value::String(text)
            }
            Expr::ScalarBoundary(text, index) => {
                let text = self.eval_expr(text, false)?;
                let text = self.deref_checked(&text)?;
                let index = self.eval_expr(index, false)?;
                self.count("E-TextBoundary");
                scalar_boundary(text, index)?
            }
            Expr::Trim(arg) => {
                let v = self.eval_expr(arg, false)?;
                let Value::String(s) = self.deref_checked(&v)? else {
                    return fail(10, "E-Fn", "`trim` expects a string");
                };
                Value::String(s.trim().to_string())
            }
            Expr::Not(operand) => Value::Bool(!boolean(self.eval_expr(operand, false)?)?),
            Expr::Total(overflow, op, left, right, ty) => {
                let left = integer(self.eval_expr(left, false)?)?;
                let right = integer(self.eval_expr(right, false)?)?;
                Value::Int(overflow.apply(*op, &left, &right, *ty, &self.config.usize_max))
            }
            Expr::Convert(operand, ty) => {
                let value = integer(self.eval_expr(operand, false)?)?;
                if !self
                    .config
                    .fits(&Value::Int(value.clone()), &Type::Int(*ty))
                {
                    return fail(
                        7,
                        "E-Convert",
                        format!("{value} is not a value of {}", ty.name()),
                    );
                }
                self.count("E-Convert");
                Value::Int(value)
            }
            Expr::Negate(operand, ty) => {
                let operand = integer(self.eval_expr(operand, false)?)?;
                let result = operand.negate();
                if !self
                    .config
                    .fits(&Value::Int(result.clone()), &Type::Int(*ty))
                {
                    return fail(
                        7,
                        "E-Arith",
                        format!("-{operand} = {result} is not a value of {}", ty.name()),
                    );
                }
                Value::Int(result)
            }
            Expr::Arithmetic(operator, left, right, ty) => {
                let left = integer(self.eval_expr(left, false)?)?;
                let right = integer(self.eval_expr(right, false)?)?;
                let result = match operator {
                    Arithmetic::Add => left.plus(&right),
                    Arithmetic::Subtract => left.minus(&right),
                    Arithmetic::Multiply => left.times(&right),
                    Arithmetic::Divide | Arithmetic::Remainder => {
                        let Some((quotient, remainder)) = left.divide(&right) else {
                            return fail(
                                7,
                                "E-Arith",
                                format!("{left} {} 0: the divisor is zero", sign(*operator)),
                            );
                        };
                        if *operator == Arithmetic::Divide {
                            quotient
                        } else {
                            remainder
                        }
                    }
                };
                if !self
                    .config
                    .fits(&Value::Int(result.clone()), &Type::Int(*ty))
                {
                    return fail(
                        7,
                        "E-Arith",
                        format!(
                            "{left} {} {right} = {result} is not a value of {}",
                            sign(*operator),
                            ty.name()
                        ),
                    );
                }
                Value::Int(result)
            }
            Expr::Compare(comparison, left, right) => {
                let left = self.eval_expr(left, false)?;
                let right = self.eval_expr(right, false)?;
                if matches!(comparison, Comparison::Equal | Comparison::NotEqual) {
                    self.count("E-Compare");
                }
                Value::Bool(compare(*comparison, &left, &right)?)
            }
            Expr::And(left, right) => Value::Bool(
                boolean(self.eval_expr(left, false)?)? && boolean(self.eval_expr(right, false)?)?,
            ),
            Expr::Or(left, right) => Value::Bool(
                boolean(self.eval_expr(left, false)?)? || boolean(self.eval_expr(right, false)?)?,
            ),
            // [E-Cond]: the condition is read, and the branch it chooses is
            // evaluated as the conditional is, consumed or read; the other
            // branch is not evaluated.
            // [E-Select]: the condition is read, both branches are evaluated
            // as the select is, and then one value is chosen. Its type is
            // `copy` ([C1]), so evaluating the other branch consumes nothing.
            Expr::Cond(Choice::Select, condition, chosen, other, _) => {
                let holds = boolean(self.eval_expr(condition, false)?)?;
                let chosen = self.eval_expr(chosen, consumed)?;
                let other = self.eval_expr(other, consumed)?;
                self.count("E-Select");
                if holds { chosen } else { other }
            }
            Expr::Cond(Choice::Branch, condition, chosen, other, _) => {
                let holds = boolean(self.eval_expr(condition, false)?)?;
                self.count("E-Cond");
                self.eval_expr(if holds { chosen } else { other }, consumed)?
            }
            Expr::Call(id, arguments, _) => {
                let function = &self.program.functions[*id];
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    // [E-Fn], [W5a]: a place given for a borrow parameter is
                    // read where it is, an access by [B1], and no borrow is
                    // made. A borrow or view that an argument holds is read
                    // through.
                    let v = if let Expr::Borrow(_, place, _) = argument {
                        let (place, tag) = self.resolve_place(place)?;
                        self.access_tag(tag, &place, Access::Read)?;
                        self.read_place(&place)?
                    } else {
                        self.eval_expr(argument, false)?
                    };
                    values.push(self.deref_checked(&v)?);
                }
                let inner = SignatureEnv {
                    parameters: &values,
                    old_parameters: &values,
                    fields: &[],
                };
                if let Some(precondition) = &function.precondition
                    && !self.evaluator().holds(precondition, &inner)?
                {
                    return fail(
                        7,
                        "E-Fn",
                        format!(
                            "the precondition of `{}` is false for ({})",
                            function.name,
                            list(&values)
                        ),
                    );
                }
                if self.frames.denies(&function.name) {
                    return fail(0, "E-Exhaust", "function frame refused");
                }
                self.evaluator().value(&function.body, &inner)?
            }
            Expr::TasksEmpty(_, _) => {
                let owner_scope = self.scope().id;
                let set_id = self.task_sets.len() as TaskSetId;
                self.task_sets.push(TaskSet {
                    owner_task: self.current_task,
                    owner_scope,
                    members: Vec::new(),
                    done_queue: VecDeque::new(),
                });
                Value::TaskSet(set_id)
            }
            Expr::UsizeMax => Value::Int(self.config.usize_max.clone()),
            Expr::Count(var) => {
                let (scope_id, slot, owner_tag) = self.find_local_slot(*var)?;
                let Slot::Available(Value::TaskSet(set_id)) = slot else {
                    let var_name = &self.body().vars[*var].name;
                    return fail(
                        2,
                        "E-Var",
                        format!("`{var_name}` has been moved on this history"),
                    );
                };
                self.access_tag(owner_tag, &RuntimePlace::root(scope_id, *var), Access::Read)?;
                let count = self.task_sets[set_id as usize].members.len() as u64;
                Value::Int(Int::from_u64(count))
            }
        };
        // [E-Temp]: A temporary value that was read and not consumed is
        // destroyed when its reader is done; if it contains an obligation, stuck.
        if !consumed && is_temp {
            if self.contains_obligation(&value) {
                return fail(
                    5,
                    "E-Temp",
                    "a temporary value containing an obligation was not consumed",
                );
            }
            self.destroy(&value)?;
            self.count("E-Temp");
        }
        Ok(value)
    }

    /// Evaluates operands according to `[E-Operands]`: operands that do not
    /// lend are evaluated first, left to right, and operands that lend (`&p`,
    /// `&~p`, or view constructors with a lending field) afterwards, left to right.
    fn eval_operands(&mut self, exprs: &[Expr]) -> Result<Vec<Value>, Fail> {
        let mut results: Vec<Option<Value>> = vec![None; exprs.len()];
        for (i, expr) in exprs.iter().enumerate() {
            if !expr.lends() {
                results[i] = Some(self.eval_expr(expr, true)?);
            }
        }
        for (i, expr) in exprs.iter().enumerate() {
            if expr.lends() {
                results[i] = Some(self.eval_expr(expr, true)?);
            }
        }
        if exprs.len() > 1 && exprs.iter().any(Expr::lends) {
            self.count("E-Operands");
        }
        Ok(results.into_iter().map(|v| v.expect("evaluated")).collect())
    }

    fn formula(&self, formula: &Expr) -> Result<bool, Fail> {
        let env = ActivationEnv {
            body: self.body(),
            tags: &self.tags,
            entry_slots: &self.entry_slots,
            stack: &self.stack,
            tasks: &self.tasks,
            task_sets: &self.task_sets,
        };
        self.evaluator().holds(formula, &env)
    }

    /// [E-Bind]: a name gets its slot and owner tag once in a run of its body.
    fn bind(&mut self, var: VarId, value: Value) -> Result<(), Fail> {
        let name = self.body().vars[var].name.clone();
        let scope_id = {
            let scope = self.scope();
            if scope.slots.iter().any(|(slot, _, _)| *slot == var) {
                return fail(
                    3,
                    "E-Bind",
                    format!("`{name}` is bound twice in one run of its body"),
                );
            }
            scope.id
        };
        let owner_tag = self.tags.new_owner(scope_id, var);
        self.scope()
            .slots
            .push((var, Slot::Available(value), owner_tag));
        Ok(())
    }

    /// [E-Scope], [B4]: ends a scope normally; stuck with X5 if any available
    /// slot contains an uncompleted obligation, and kills all owner tags of the scope.
    fn end_scope(&mut self, scope: &Scope) -> Result<(), Fail> {
        for (var_id, slot, owner_tag) in scope.slots.iter().rev() {
            if let Slot::Available(val) = slot
                && self.contains_obligation(val)
            {
                let var_name = &self.body().vars[*var_id].name;
                return fail(
                    5,
                    "E-Scope",
                    format!(
                        "`{var_name}` holds an uncompleted obligation `{val}` when its scope ends"
                    ),
                );
            }
            if let Slot::Available(val) = slot {
                self.destroy(val)?;
            }
            self.tags.kill_with_descendants(*owner_tag, Death::ScopeEnd);
        }
        if let ScopeKind::LexicalBoundary { captures, .. } = &scope.kind {
            for val in captures {
                if self.contains_obligation(val) {
                    return fail(
                        5,
                        "E-Scope",
                        format!(
                            "boundary capture `{val}` holds an uncompleted obligation when the boundary ends"
                        ),
                    );
                }
                self.destroy(val)?;
            }
        }
        self.count("B4");
        self.count("E-Scope");
        Ok(())
    }

    /// [E-Unwind] / [E-Stop]: releases fault-releasable obligations in `value`
    /// and gets stuck with X8 on any open resource not declared `on fault release`.
    fn unwind_value_with_clause(
        &mut self,
        value: &Value,
        clause: &'static str,
    ) -> Result<(), Fail> {
        match value {
            Value::Resource { ty, name, id } => {
                if self.is_open(*ty, *id) {
                    if !self.program.resources[*ty].on_fault_release {
                        return fail(
                            8,
                            clause,
                            format!(
                                "open resource `{name}#{id}` is not declared `on fault release`"
                            ),
                        );
                    }
                    self.close((*ty, *id));
                    self.trace.push(Event {
                        control: format!("{name}.release"),
                        arguments: vec![value.clone()],
                        completion: Completion::Returned {
                            alternative: "released".to_string(),
                            payload: Vec::new(),
                        },
                    });
                }
                Ok(())
            }
            Value::TaskSet(set_id) => self.stop_task_set(*set_id),
            // A promise that a fault or a stop releases is abandoned, and
            // a future leaves its link; neither is an event ([E-Abandon]).
            Value::Promise(link) => self.abandon(*link),
            Value::Future(link) => self.leave(*link),
            Value::Outcome { payload, .. } => {
                for item in payload {
                    self.unwind_value_with_clause(item, clause)?;
                }
                Ok(())
            }
            Value::Struct { fields, .. }
            | Value::Variant { fields, .. }
            | Value::Vector(fields) => {
                for item in fields {
                    self.unwind_value_with_clause(item, clause)?;
                }
                Ok(())
            }
            Value::Map(entries) => {
                for (k, v) in entries {
                    self.unwind_value_with_clause(k, clause)?;
                    self.unwind_value_with_clause(v, clause)?;
                }
                Ok(())
            }
            Value::Bool(_)
            | Value::Int(_)
            | Value::Float(..)
            | Value::String(_)
            | Value::Ref { .. } => Ok(()),
        }
    }

    fn unwind_scope_with_clause(
        &mut self,
        scope: &Scope,
        clause: &'static str,
        release_boundary_captures: bool,
    ) -> Result<(), Fail> {
        // [E-Unwind]: the names of a body are visited in the reverse of the
        // order in which its text first binds them, which is the order of
        // their ids. The order in which this run bound them is not that
        // order where a name has two binders, and the erased semantics does
        // not keep it ([R4]).
        let mut order: Vec<usize> = (0..scope.slots.len()).collect();
        order.sort_by_key(|&index| std::cmp::Reverse(scope.slots[index].0));
        for index in order {
            let (_, slot, owner_tag) = &scope.slots[index];
            if let Slot::Available(val) = slot {
                self.unwind_value_with_clause(val, clause)?;
            }
            self.tags.kill_with_descendants(*owner_tag, Death::ScopeEnd);
        }
        if release_boundary_captures
            && let ScopeKind::LexicalBoundary { captures, .. } = &scope.kind
        {
            for val in captures {
                self.unwind_value_with_clause(val, clause)?;
            }
        }
        self.count(clause);
        Ok(())
    }

    fn unwind_scope(&mut self, scope: &Scope) -> Result<(), Fail> {
        self.unwind_scope_with_clause(scope, "E-Unwind", false)
    }

    /// [E-Stop]: stops one activation, ending all of its scopes innermost first
    /// (including boundary captures) without running contingencies or checking `faults`.
    fn stop_activation(&mut self, mut act: Activation) -> Result<(), Fail> {
        while let Some(scope) = act.scopes.pop() {
            self.unwind_scope_with_clause(&scope, "E-Stop", true)?;
        }
        Ok(())
    }

    /// [E-Stop]: stops a task, withdrawing any waiting host operation, releasing
    /// any `Done` payload, and stopping all of its activations last-first.
    fn stop_task(&mut self, tid: usize) -> Result<(), Fail> {
        let prev_state = std::mem::replace(&mut self.tasks[tid].state, TaskState::Stopped);
        match prev_state {
            TaskState::WaitingHost {
                callee,
                concrete_args,
                ..
            } => {
                // Withdrawn host operation has no completion and no event; release by-value args.
                let param_is_ref: Vec<bool> = self.program.controls[callee]
                    .parameters
                    .iter()
                    .map(|p| matches!(p.ty, Type::Ref(_, _)))
                    .collect();
                for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                    if !is_ref {
                        self.unwind_value_with_clause(arg, "E-Stop")?;
                    }
                }
            }
            TaskState::Done { payload, .. } => {
                for val in &payload {
                    self.unwind_value_with_clause(val, "E-Stop")?;
                }
            }
            TaskState::WaitingFirst { mut parts } => self.withdraw_first(&mut parts, "E-Stop")?,
            TaskState::Stopped => return Ok(()),
            // A task stopped while it waits for a link: the link is as
            // it was ([E-Take]).
            TaskState::HostFault(_)
            | TaskState::Ready
            | TaskState::WaitingNext { .. }
            | TaskState::WaitingTake { .. }
            | TaskState::FirstReady { .. }
            | TaskState::WaitingRun => {}
        }
        let mut stack = std::mem::take(&mut self.tasks[tid].stack);
        while let Some(act) = stack.pop() {
            self.stop_activation(act)?;
        }
        self.count("E-Stop");
        Ok(())
    }

    /// [E-Stop]: stops every member of task set `set_id`.
    fn stop_task_set(&mut self, set_id: TaskSetId) -> Result<(), Fail> {
        let members = std::mem::take(&mut self.task_sets[set_id as usize].members);
        self.task_sets[set_id as usize].done_queue.clear();
        for mid in members {
            self.stop_task(mid)?;
        }
        Ok(())
    }

    /// Whether `tid` is effectively cancelled ([E-Cancel]): its own flag is set,
    /// its owner task is cancelled, or the caller of its nested run is cancelled.
    fn is_task_cancelled(&self, mut tid: usize) -> bool {
        loop {
            if self.tasks[tid].cancelled {
                return true;
            }
            if let Some(set_id) = self.tasks[tid].member_of {
                tid = self.task_sets[set_id as usize].owner_task;
                continue;
            }
            if let Some(run) = self.runs.iter().find(|r| r.root_task == tid)
                && let Some(caller) = run.caller_task
            {
                tid = caller;
                continue;
            }
            return false;
        }
    }

    /// Snapshot of effect allowances currently active on the call stack and
    /// spawning/running ancestor chain ([E-Effect]).
    fn collect_allowances(&self) -> Vec<Vec<String>> {
        let mut out = self.tasks[self.current_task].parent_allowances.clone();
        for act in &self.stack {
            if let ActivationKind::Control(cid) = act.kind {
                out.push(self.program.controls[cid].uses.clone());
            }
        }
        out
    }

    fn park_current(&mut self, state: TaskState) {
        let tid = self.current_task;
        self.tasks[tid].stack = std::mem::take(&mut self.stack);
        self.tasks[tid].state = state;
        self.has_turn = false;
    }

    fn activate_task(&mut self, tid: usize) {
        self.stack = std::mem::take(&mut self.tasks[tid].stack);
        self.tasks[tid].state = TaskState::Ready;
        self.current_task = tid;
        self.has_turn = true;
    }

    /// [E-Exhaust]: the step ends the execution `exhausted`. No scope ends
    /// and nothing is released; the run loop turns the failure into the end.
    fn exhaust<T>(&mut self, what: &str) -> Result<T, Fail> {
        self.exhausted = true;
        self.count("E-Exhaust");
        fail(0, "E-Exhaust", what)
    }

    /// The open resources among the arguments of a host operation that it is
    /// given by value ([E-Resource]); stuck where one of them is not open.
    fn consumed_resources(
        &self,
        callee_id: ControlId,
        concrete_args: &[Value],
    ) -> Result<Vec<(ResourceId, u64)>, Fail> {
        let callee = &self.program.controls[callee_id];
        let mut consumed = Vec::new();
        for (arg, param) in concrete_args.iter().zip(&callee.parameters) {
            let mut arg_res = Vec::new();
            collect_resources(arg, &mut arg_res);
            for &(rid, handle_id) in &arg_res {
                if !self.is_open(rid, handle_id) {
                    return fail(
                        5,
                        "E-Resource",
                        format!(
                            "resource `{}#{handle_id}` passed to `{}` is not open",
                            self.program.resources[rid].name, callee.name
                        ),
                    );
                }
            }
            if !matches!(param.ty, Type::Ref(_, _)) {
                consumed.extend(arg_res);
            }
        }
        Ok(consumed)
    }

    /// The root of a run of an `extern async control`, which has no
    /// activation, is done: the run ends, and the decision of the caller
    /// completes with `alternative` and `payload` ([E-Run]).
    fn finish_extern_root(
        &mut self,
        tid: usize,
        callee: ControlId,
        subjects: &[Subject],
        alternative: usize,
        payload: Vec<Value>,
    ) -> Result<(), Fail> {
        self.resume_run_caller(tid);
        let completed = Completed::With(alternative);
        self.step_policies(Watched::Control(callee), completed, subjects)?;
        self.complete(alternative, payload)?;
        self.count("E-Done");
        Ok(())
    }

    fn resume_run_caller(&mut self, tid: usize) {
        let finished_run = self.runs.pop().expect("the run of an extern root");
        debug_assert_eq!(finished_run.root_task, tid);
        self.tasks[tid].state = TaskState::Stopped;
        let caller = finished_run.caller_task.expect("a run has a caller");
        self.activate_task(caller);
        self.locate();
    }

    fn receive_host_fault(&mut self, message: String) -> Result<Option<End>, Fail> {
        if !self.current_permits_faults() {
            return fail(
                8,
                "E-Unwind",
                format!(
                    "a host fault reached `{}`, which does not permit `faults` and has no enclosing boundary",
                    self.current_name()
                ),
            );
        }
        self.unwind(message)
    }

    /// Withdraws any `WaitingHost` cancellable operation in the innermost run
    /// whose task is now effectively cancelled ([E-Cancel], [E-AwaitHost]).
    fn withdraw_cancelled_host_waits(&mut self) -> Result<(), Fail> {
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
                self.withdraw_first(&mut parts, "E-First")?;
                self.tasks[tid].state = TaskState::FirstReady {
                    parts,
                    then: FirstThen::Select,
                };
                continue;
            }
            let is_waiting_cancellable = matches!(
                self.tasks[tid].state,
                TaskState::WaitingHost { callee, .. } if self.program.controls[callee].is_cancellable()
            );
            if !is_waiting_cancellable || !self.is_task_cancelled(tid) {
                continue;
            }
            let prev = std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready);
            let TaskState::WaitingHost {
                callee,
                concrete_args,
                ..
            } = prev
            else {
                unreachable!();
            };
            let subjects = self.subjects(&concrete_args);
            let param_is_ref: Vec<bool> = self.program.controls[callee]
                .parameters
                .iter()
                .map(|p| matches!(p.ty, Type::Ref(_, _)))
                .collect();
            for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                if !is_ref {
                    self.unwind_value_with_clause(arg, "E-Unwind")?;
                }
            }
            let cancel_idx = self.program.controls[callee].cancelled();
            if self.tasks[tid].stack.is_empty() {
                // The root of a run of an extern control is `done(cancelled)` ([E-Run]).
                self.count("E-AwaitHost");
                return self.finish_extern_root(tid, callee, &subjects, cancel_idx, Vec::new());
            }
            // Temporarily swap `tid`'s stack in to complete its waiting decision/capture.
            let saved_stack = std::mem::take(&mut self.stack);
            let saved_tid = self.current_task;
            self.stack = std::mem::take(&mut self.tasks[tid].stack);
            self.current_task = tid;
            let completed = Completed::With(cancel_idx);
            let res = self
                .step_policies(Watched::Control(callee), completed, &subjects)
                .and_then(|()| self.complete(cancel_idx, Vec::new()));
            self.tasks[tid].stack = std::mem::take(&mut self.stack);
            self.stack = saved_stack;
            self.current_task = saved_tid;
            res?;
            self.count("E-AwaitHost");
        }
        Ok(())
    }

    /// Whether the current activation runs the contingency of a named
    /// boundary ([E-Supervise]).
    fn in_named_contingency(&self) -> bool {
        matches!(
            self.stack.last().expect("an activation").kind,
            ActivationKind::Boundary {
                in_contingency: Some(_),
                ..
            }
        )
    }

    /// Whether the current position in the top activation is permitted to fault
    /// ([E-Fault], [E-Unwind]).
    fn current_permits_faults(&self) -> bool {
        let act = self.stack.last().expect("an activation");
        if act
            .scopes
            .iter()
            .any(|s| matches!(s.kind, ScopeKind::LexicalBoundary { .. }))
        {
            return true;
        }
        match &act.kind {
            ActivationKind::Control(cid) => self.program.controls[*cid].faults,
            ActivationKind::Boundary {
                in_contingency: None,
                ..
            } => true,
            ActivationKind::Boundary {
                in_contingency: Some(_),
                ..
            } => false,
        }
    }

    /// [E-Unwind], [E-Contingency], [E-Supervise], [E-Root]: the mode is
    /// `fault(message)`. The scopes end innermost first, until a boundary
    /// takes the fault or the last activation is popped.
    fn unwind(&mut self, message: String) -> Result<Option<End>, Fail> {
        loop {
            // The scopes of the current activation, innermost first. A
            // lexical boundary takes the fault before anything around it,
            // and the body of a named boundary when only its own scope is
            // left.
            loop {
                let activation = self.stack.last().expect("an activation");
                if let ActivationKind::Boundary {
                    id,
                    in_contingency: None,
                } = activation.kind
                    && activation.scopes.len() == 1
                {
                    return self.enter_named_contingency(id, message);
                }
                let Some(scope) = self.stack.last_mut().expect("an activation").scopes.pop() else {
                    break;
                };
                self.unwind_scope(&scope)?;
                if let ScopeKind::LexicalBoundary {
                    captures,
                    contingency_body,
                    contingency_vars,
                    message_var,
                    ..
                } = scope.kind
                {
                    // [E-Contingency]: `B₂` runs with `x̄` and the message, in
                    // the place of `B₁`.
                    let scope_id = self.alloc_scope_id();
                    let mut slots = Vec::with_capacity(contingency_vars.len() + 1);
                    for (var, val) in contingency_vars.into_iter().zip(captures) {
                        let tag = self.tags.new_owner(scope_id, var);
                        slots.push((var, Slot::Available(val), tag));
                    }
                    if let Some(mvar) = message_var {
                        let tag = self.tags.new_owner(scope_id, mvar);
                        slots.push((mvar, Slot::Available(Value::String(message.clone())), tag));
                    }
                    self.stack
                        .last_mut()
                        .expect("an activation")
                        .scopes
                        .push(Scope {
                            id: scope_id,
                            body: contingency_body,
                            pc: 0,
                            slots,
                            history: Vec::new(),
                            kind: ScopeKind::LexicalContingency {
                                fault_message: message,
                            },
                        });
                    self.count("E-Contingency");
                    return Ok(None);
                }
            }

            // The activation has no scopes left: it is popped, and the
            // unwinding continues where it was called from.
            let popped = self.stack.pop().expect("an activation");
            if let ActivationKind::Control(id) = popped.kind {
                self.step_popped(id, Completed::Fault, &popped.arguments)?;
            }
            let mut arrival = "a fault";
            if self.stack.is_empty() {
                let cur = self.current_task;
                if let Some(set_id) = self.tasks[cur].member_of {
                    // [E-MemberFault]: remove member and deliver fault to the owner activation `A`.
                    self.tasks[cur].state = TaskState::Stopped;
                    self.task_sets[set_id as usize]
                        .members
                        .retain(|&m| m != cur);
                    self.task_sets[set_id as usize]
                        .done_queue
                        .retain(|&m| m != cur);
                    let owner_task = self.task_sets[set_id as usize].owner_task;
                    let owner_scope = self.task_sets[set_id as usize].owner_scope;
                    self.count("E-MemberFault");

                    // If the owner task was waiting on a host operation, withdraw it ([E-Stop]),
                    // and at `await first` every operation of the form ([E-First]).
                    match std::mem::replace(&mut self.tasks[owner_task].state, TaskState::Ready) {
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
                                    self.unwind_value_with_clause(arg, "E-Stop")?;
                                }
                            }
                        }
                        TaskState::WaitingFirst { mut parts } => {
                            self.withdraw_first(&mut parts, "E-Stop")?;
                        }
                        _ => {}
                    }

                    self.activate_task(owner_task);
                    let owner_act_idx = self
                        .stack
                        .iter()
                        .position(|act| act.scopes.iter().any(|s| s.id == owner_scope))
                        .expect("owner scope still in owner task stack");
                    // Stop every activation above `A` ([E-Stop]).
                    while self.stack.len() > owner_act_idx + 1 {
                        let above = self.stack.pop().expect("activation above owner");
                        self.stop_activation(above)?;
                    }
                    arrival = "a member fault";
                } else if self.runs.len() > 1 {
                    // Root of a nested `run`: the fault reaches the caller waiting at `run` ([E-Run]).
                    let finished_run = self.runs.pop().expect("nested run");
                    self.tasks[cur].state = TaskState::Stopped;
                    let caller = finished_run.caller_task.expect("nested run has caller");
                    self.activate_task(caller);
                    arrival = "a fault from `run`";
                } else {
                    self.count("E-Root");
                    return Ok(Some(End::Faulted(message)));
                }
            }
            self.locate();
            // [E-Unwind]: the activation the fault reaches permits `faults`,
            // or a boundary encloses the waiting statement.
            if !self.current_permits_faults() {
                let name = self.current_name();
                return fail(
                    8,
                    "E-Unwind",
                    format!(
                        "{arrival} reached `{name}`, which does not permit `faults` and has no enclosing boundary"
                    ),
                );
            }
        }
    }

    /// [E-Supervise]: unwinds `B₁` of named boundary `id` except for its
    /// retained parameters `ȳ`, and starts `B₂` (`contingency`).
    fn enter_named_contingency(
        &mut self,
        id: BoundaryId,
        message: String,
    ) -> Result<Option<End>, Fail> {
        let retains = self.program.boundaries[id].retains.clone();
        // The scopes inside `B₁` have ended ([E-Unwind]); its own is left.
        let mut root_scope = self
            .stack
            .last_mut()
            .expect("an activation")
            .scopes
            .pop()
            .expect("root scope of named boundary");
        let mut retained_values = Vec::with_capacity(retains.len());
        for &param_var in &retains {
            let param_name = self.program.boundaries[id].parameters[param_var]
                .name
                .clone();
            let slot = root_scope
                .slots
                .iter_mut()
                .find(|(s, _, _)| *s == param_var);
            match slot {
                Some((_, s @ Slot::Available(_), _)) => {
                    let Slot::Available(val) = std::mem::replace(s, Slot::Moved) else {
                        unreachable!();
                    };
                    retained_values.push(val);
                }
                _ => {
                    return fail(
                        2,
                        "E-Supervise",
                        format!(
                            "retained parameter `{param_name}` is not available when boundary `{}` faults",
                            self.program.boundaries[id].name
                        ),
                    );
                }
            }
        }
        // Unwind all remaining non-retained slots of `B₁`.
        self.unwind_scope(&root_scope)?;

        let scope_id = self.alloc_scope_id();
        let mut b2_slots = Vec::with_capacity(retained_values.len() + 1);
        for (idx, val) in retained_values.into_iter().enumerate() {
            let tag = self.tags.new_owner(scope_id, idx);
            b2_slots.push((idx, Slot::Available(val), tag));
        }
        let msg_var = retains.len();
        let msg_tag = self.tags.new_owner(scope_id, msg_var);
        b2_slots.push((
            msg_var,
            Slot::Available(Value::String(message.clone())),
            msg_tag,
        ));
        let act = self.stack.last_mut().expect("an activation");
        act.kind = ActivationKind::Boundary {
            id,
            in_contingency: Some(message),
        };
        act.scopes.push(Scope {
            id: scope_id,
            body: 0,
            pc: 0,
            slots: b2_slots,
            history: Vec::new(),
            kind: ScopeKind::Normal,
        });
        self.count("E-Supervise");
        Ok(None)
    }

    fn selects(&self, selector: &Selector) -> bool {
        match selector {
            Selector::Top => true,
            Selector::Atom(site, alternative) => {
                let activation = self.stack.last().expect("an activation");
                activation
                    .scopes
                    .iter()
                    .any(|scope| scope.history.contains(&(*site, *alternative)))
            }
            Selector::Not(inner) => !self.selects(inner),
            Selector::And(left, right) => self.selects(left) && self.selects(right),
            Selector::Or(left, right) => self.selects(left) || self.selects(right),
        }
    }

    fn locate(&mut self) {
        let activation = self.stack.last().expect("an activation");
        let scope = activation.scopes.last().expect("a scope");
        let statements = &self.body().bodies[scope.body].statements;
        let line = match statements.get(scope.pc).or(statements.last()) {
            Some(statement) => statement.line,
            None => 0,
        };
        self.location = (self.current_name(), line);
    }

    /// [E-Loop], [E-Again]: a fresh scope for the body of a loop, with its
    /// parameters bound and the invariant true for them.
    fn enter(
        &mut self,
        body: BodyId,
        values: Vec<Value>,
        clause: &'static str,
    ) -> Result<(), Fail> {
        let params = self.body().bodies[body]
            .head
            .as_ref()
            .expect("a loop body")
            .parameters
            .clone();
        let scope_id = self.alloc_scope_id();
        let mut slots = Vec::with_capacity(params.len());
        for (&var, val) in params.iter().zip(values) {
            let tag = self.tags.new_owner(scope_id, var);
            slots.push((var, Slot::Available(val), tag));
        }
        let activation = self.stack.last_mut().expect("an activation");
        activation.scopes.push(Scope {
            id: scope_id,
            body,
            pc: 0,
            slots,
            history: Vec::new(),
            kind: ScopeKind::Loop,
        });
        let head = self.body().bodies[body].head.as_ref().expect("a loop body");
        if let Some(invariant) = &head.invariant
            && !self.formula(invariant)?
        {
            return fail(
                7,
                clause,
                format!("the invariant of the loop `{}` is false", head.name),
            );
        }
        Ok(())
    }

    /// [E-Decide], [E-Capture]: the waiting decision or capture completes with
    /// an alternative of the operation's contract and its payload.
    fn complete(&mut self, alternative: usize, payload: Vec<Value>) -> Result<(), Fail> {
        let body = self.body();
        let scope = self.scope();
        let statement = &body.bodies[scope.body].statements[scope.pc];
        match &statement.command {
            Command::Decide {
                site,
                op_kind,
                arms,
                ..
            } => {
                let site = *site;
                let arms = arms.clone();
                let contract = op_kind.contract(self.program);
                let op_name = op_kind.name(self.program).to_string();
                let Some(position) = arms.iter().position(|arm| arm.alternative == alternative)
                else {
                    return fail(
                        10,
                        "E-Decide",
                        format!(
                            "`{op_name}` completed with `{}`, which the decision does not list",
                            contract[alternative].name
                        ),
                    );
                };
                let scope = self.scope();
                scope.history.push((site, position));
                scope.pc += 1;
                for (var, value) in arms[position].vars.iter().zip(payload) {
                    self.bind(*var, value)?;
                }
                self.count("E-Decide");
                Ok(())
            }
            Command::Capture {
                var, outcome_id, ..
            } => {
                let var = *var;
                let outcome_id = *outcome_id;
                let alt_name = self.program.outcomes[outcome_id].alternatives[alternative]
                    .name
                    .clone();
                let out_val = Value::Outcome {
                    ty: outcome_id,
                    alternative,
                    alternative_name: alt_name,
                    payload,
                };
                self.bind(var, out_val)?;
                self.scope().pc += 1;
                self.count("E-Capture");
                Ok(())
            }
            _ => fail(
                10,
                "E-Decide",
                "an operation completes where no decision or capture waits",
            ),
        }
    }

    /// Exactly one site of the waiting `await first` completes ([E-First]):
    /// that of the operand `operand` with `alternative` of its operation and
    /// `payload`, or with `None` the form's own site, with `cancelled`.
    /// The policies see the operations of the host that complete by it
    /// ([E-Step]).
    fn complete_first(
        &mut self,
        parts: &[FirstPart],
        operand: Option<usize>,
        alternative: usize,
        payload: Vec<Value>,
    ) -> Result<(), Fail> {
        let body = self.body();
        let scope = self.scope();
        let statement = &body.bodies[scope.body].statements[scope.pc];
        let Command::First {
            site,
            operands,
            arms,
        } = &statement.command
        else {
            return fail(
                10,
                "E-First",
                "an operand completes where no `await first` waits",
            );
        };
        // A host operation that completes with `cancelled`, which its site
        // does not list, selects the form's own (RO27).
        let (operand, alternative) = first_site(self.program, operands, operand, alternative);
        match operand {
            None => self.step_cancelled(operands, parts)?,
            Some(index) => {
                let completed = Completed::With(alternative);
                match (&operands[index].op_kind, &parts[index]) {
                    (Operation::AwaitControl(callee), FirstPart::Withdrawn { subjects }) => {
                        self.step_policies(Watched::Control(*callee), completed, subjects)?;
                    }
                    (Operation::AwaitNext(_, member), _) => {
                        self.step_policies(Watched::Next(*member), completed, &[])?;
                    }
                    _ => {}
                }
            }
        }
        let (site, arms, name) = match operand {
            Some(index) => {
                let operand = &operands[index];
                let contract = operand.op_kind.contract(self.program);
                (
                    operand.site,
                    operand.arms.clone(),
                    format!(
                        "`{}` completed with `{}`",
                        operand.op_kind.name(self.program),
                        contract[alternative].name
                    ),
                )
            }
            None => (
                *site,
                arms.clone(),
                format!(
                    "`await first` completed with `{}`",
                    FIRST_ALTERNATIVES[alternative]
                ),
            ),
        };
        let Some(position) = arms.iter().position(|arm| arm.alternative == alternative) else {
            return fail(
                10,
                "E-Decide",
                format!("{name}, which the form does not list"),
            );
        };
        let scope = self.scope();
        scope.history.push((site, position));
        scope.pc += 1;
        for (var, value) in arms[position].vars.iter().zip(payload) {
            self.bind(*var, value)?;
        }
        self.count("E-Decide");
        Ok(())
    }

    fn check_effects(&self, uses: &[String], callee_name: &str) -> Result<(), Fail> {
        for effect in uses {
            for activation in &self.stack {
                if let ActivationKind::Control(cid) = activation.kind {
                    let caller = &self.program.controls[cid];
                    if !caller.uses.contains(effect) {
                        return fail(
                            9,
                            "E-Effect",
                            format!(
                                "`{callee_name}` has the effect `{effect}`, which `{}` does not allow",
                                caller.name
                            ),
                        );
                    }
                }
            }
            for allowed in &self.tasks[self.current_task].parent_allowances {
                if !allowed.contains(effect) {
                    return fail(
                        9,
                        "E-Effect",
                        format!(
                            "`{callee_name}` has the effect `{effect}`, which an enclosing task activation does not allow"
                        ),
                    );
                }
            }
        }
        Ok(())
    }

    /// [E-Extern], [E-Effect], [E-Host], [E-Resource]: one step of the host.
    fn external(&mut self, id: ControlId, arguments: Vec<Value>) -> Result<Answered, Fail> {
        let mut concrete_args = Vec::with_capacity(arguments.len());
        for arg in &arguments {
            concrete_args.push(self.deref_checked(arg)?);
        }
        let callee: &Control = &self.program.controls[id];
        if let Some(precondition) = &callee.precondition {
            let env = SignatureEnv {
                parameters: &concrete_args,
                old_parameters: &concrete_args,
                fields: &[],
            };
            if !self.evaluator().holds(precondition, &env)? {
                return fail(
                    7,
                    "E-Extern",
                    format!(
                        "the precondition of `{}` is false for ({})",
                        callee.name,
                        list(&concrete_args)
                    ),
                );
            }
        }
        self.check_effects(&callee.uses, &callee.name)?;

        let consumed_resources = self.consumed_resources(id, &concrete_args)?;
        self.begin(Watched::Control(id), &concrete_args)?;
        let subjects = self.subjects(&concrete_args);
        let answered = self.host_completion(id, &arguments, concrete_args, consumed_resources)?;
        let completed = match &answered {
            Answered::Completed(alternative, _) => Completed::With(*alternative),
            Answered::Fault(_) => Completed::Fault,
            Answered::Ended(_) => return Ok(answered),
        };
        self.step_policies(Watched::Control(id), completed, &subjects)?;
        Ok(answered)
    }

    fn host_completion(
        &mut self,
        id: ControlId,
        arguments: &[Value],
        concrete_args: Vec<Value>,
        consumed_resources: Vec<(ResourceId, u64)>,
    ) -> Result<Answered, Fail> {
        let callee = &self.program.controls[id];
        let answer = match self.host.call(callee, &concrete_args, self.config) {
            Ok(answer) => answer,
            Err(detail) => return Ok(Answered::Ended(End::HostFailed(detail))),
        };
        let violation = |detail: String| Ok(Answered::Ended(End::HostViolation(detail)));
        let (name, mut payload) = match answer.completion {
            Completion::Returned {
                alternative,
                payload,
            } => (alternative, payload),
            Completion::Fault(message) => {
                if !callee.faults {
                    return violation(format!(
                        "host fault from `{}` without `faults`",
                        callee.name
                    ));
                }
                let completed =
                    match self.host_writes(id, arguments, &concrete_args, answer.writes)? {
                        Ok(values) => values,
                        Err(detail) => return violation(detail),
                    };
                if !consumed_resources.is_empty() {
                    for resource in consumed_resources {
                        self.close(resource);
                    }
                    self.count("E-Resource");
                }
                if let Err(detail) = self.observe_host(
                    id,
                    concrete_args,
                    Completion::Fault(message.clone()),
                    completed,
                ) {
                    return violation(detail);
                }
                return Ok(Answered::Fault(message));
            }
        };
        let Some(index) = callee.contract.iter().position(|entry| entry.name == name) else {
            return violation(format!(
                "`{}` answered `{}`, which its contract does not list",
                callee.name, name
            ));
        };
        let writes = answer.writes;
        let completed = match self.host_writes(id, arguments, &concrete_args, writes)? {
            Ok(completed) => completed,
            Err(detail) => return violation(detail),
        };
        let alternative = &callee.contract[index];
        for (value, field) in payload.iter_mut().zip(&alternative.fields) {
            if let Err(detail) = self.lend(arguments, value, &field.ty) {
                return violation(format!(
                    "`{}` answered `{}` with {detail} in `{}`",
                    callee.name, name, field.name
                ));
            }
        }
        let typed = payload.len() == alternative.fields.len()
            && payload
                .iter()
                .zip(&alternative.fields)
                .all(|(value, field)| self.config.fits_in_program(self.program, value, &field.ty));
        if !typed {
            return violation(format!(
                "`{}` answered `{} {{{}}}`, which is not a payload of that alternative",
                callee.name,
                name,
                list(&payload)
            ));
        }

        // [E-Host]: validate any returned borrow/view payload against declared origins `∈ ȳ`.
        fn collect_refs(v: &Value, out: &mut Vec<(BorrowMode, RuntimePlace, TagId)>) {
            match v {
                Value::Ref { mode, place, tag } => out.push((*mode, place.clone(), *tag)),
                Value::Struct { fields, .. } => {
                    for f in fields {
                        collect_refs(f, out);
                    }
                }
                _ => {}
            }
        }
        let mut all_payload_refs: Vec<(BorrowMode, RuntimePlace, TagId)> = Vec::new();
        for (val, field) in payload.iter().zip(&alternative.fields) {
            if self.program.contains_borrow_or_view(&field.ty) {
                let mut frefs = Vec::new();
                collect_refs(val, &mut frefs);
                if frefs.is_empty() && matches!(field.ty, Type::Ref(_, _)) {
                    return violation(format!(
                        "`{}` answered a non-borrow value for borrowed payload `{}`",
                        callee.name, field.name
                    ));
                }
                let mut allowed_sources = Vec::new();
                for &oidx in &field.origins {
                    collect_refs(&arguments[oidx], &mut allowed_sources);
                }
                // The borrows that the view behind an argument `&~V` holds:
                // all of them for `∈ y`, the shared ones for `∈ y.*`.
                for (&index, shared_only) in field
                    .origins
                    .iter()
                    .map(|i| (i, false))
                    .chain(field.held.iter().map(|i| (i, true)))
                {
                    if let Value::Ref { place, .. } = &arguments[index]
                        && let Ok(view) = self.read_place(place)
                    {
                        let mut stored = Vec::new();
                        collect_refs(&view, &mut stored);
                        allowed_sources.extend(
                            stored
                                .into_iter()
                                .filter(|(mode, _, _)| !shared_only || *mode == BorrowMode::Shared),
                        );
                    }
                }
                for (rmode, rplace, rtag) in &frefs {
                    if !self.tags.is_alive(*rtag) {
                        return violation(format!(
                            "`{}` returned a dead borrow in `{}`",
                            callee.name, field.name
                        ));
                    }
                    let anc = self.tags.ancestors(*rtag);
                    let valid_origin = allowed_sources
                        .iter()
                        .any(|(_, aplace, atag)| anc.contains(atag) && aplace.contains(rplace));
                    if !valid_origin {
                        return violation(format!(
                            "`{}` returned a borrow in `{}` not derived from its declared origins",
                            callee.name, field.name
                        ));
                    }
                    all_payload_refs.push((*rmode, rplace.clone(), *rtag));
                }
            }
        }
        for i in 0..all_payload_refs.len() {
            for j in (i + 1)..all_payload_refs.len() {
                let (m1, p1, _) = &all_payload_refs[i];
                let (m2, p2, _) = &all_payload_refs[j];
                if (*m1 == BorrowMode::Exclusive || *m2 == BorrowMode::Exclusive) && p1.overlaps(p2)
                {
                    return violation(format!(
                        "`{}` returned overlapping exclusive borrows in its payload",
                        callee.name
                    ));
                }
            }
        }

        // [E-Resource]: resources taken by value are closed unless returned in
        // the payload; new resources in the payload are recorded as open.
        for &resource in &consumed_resources {
            self.close(resource);
        }
        let mut returned_resources = Vec::new();
        for val in &payload {
            collect_resources(val, &mut returned_resources);
        }
        for &(rid, handle_id) in &returned_resources {
            if consumed_resources.contains(&(rid, handle_id)) {
                let record = self.resources.get_mut(&(rid, handle_id));
                record.expect("a consumed resource").open = true;
            } else if let std::collections::btree_map::Entry::Vacant(e) =
                self.resources.entry((rid, handle_id))
            {
                e.insert(Record::open(self.program, rid));
            } else {
                return violation(format!(
                    "`{}` returned an already-used resource handle `{}#{handle_id}`",
                    callee.name, self.program.resources[rid].name
                ));
            }
        }
        if !consumed_resources.is_empty() || !returned_resources.is_empty() {
            self.count("E-Resource");
        }

        let mut concrete_payload = Vec::with_capacity(payload.len());
        for val in &payload {
            concrete_payload.push(self.deref_formula(val)?);
        }
        if let Some(condition) = &alternative.condition {
            let env = SignatureEnv {
                parameters: &completed,
                old_parameters: &concrete_args,
                fields: &concrete_payload,
            };
            if !self.evaluator().holds(condition, &env)? {
                return violation(format!(
                    "`{}` answered `{} {{{}}}` for ({}), and the condition of the alternative is false",
                    callee.name,
                    name,
                    list(&concrete_payload),
                    list(&concrete_args)
                ));
            }
        }
        let result = Completion::Returned {
            alternative: name,
            payload: concrete_payload,
        };
        if let Err(detail) = self.observe_host(id, concrete_args, result, completed) {
            return violation(detail);
        }
        Ok(Answered::Completed(index, payload))
    }

    fn observe_host(
        &mut self,
        id: ControlId,
        arguments: Vec<Value>,
        completion: Completion<Value>,
        completed: Vec<Value>,
    ) -> Result<(), String> {
        let callee = &self.program.controls[id];
        if callee.is_pure(self.program) {
            let key = (id, arguments);
            let given = (completion, completed);
            match self.answers.get(&key) {
                Some(earlier) if *earlier != given => {
                    return Err(format!(
                        "`{}` has no effect and answered ({}) in two ways",
                        callee.name,
                        list(&key.1)
                    ));
                }
                Some(_) => {}
                None => {
                    self.answers.insert(key, given);
                }
            }
        } else {
            self.trace.push(Event {
                control: callee.name.clone(),
                arguments,
                completion,
            });
        }
        self.count("E-Extern");
        Ok(())
    }

    fn execute_builtin(
        &mut self,
        op: BuiltinOp,
        _target: Option<&Place>,
        arguments: &[Expr],
    ) -> Result<(usize, Vec<Value>), Fail> {
        let mut vals = self.eval_operands(arguments)?;
        match op {
            // [E-Promise]: a fresh link, open, and its two ends. A link is
            // storage of its own, which the host may refuse.
            BuiltinOp::Promise => {
                if self.frames.denies("promise") {
                    return fail(0, "E-Exhaust", "no room for a link");
                }
                let link = self.links.len() as LinkId;
                self.links.push(Some(Link::Open));
                self.count("E-Promise");
                Ok((0, vec![Value::Promise(link), Value::Future(link)]))
            }
            // [E-Give]: the promise and the value are consumed. The value
            // is left at the link for the future, or is the giver's again
            // where the future is gone.
            BuiltinOp::Give => {
                let value = vals.remove(1);
                let Value::Promise(link) = vals.remove(0) else {
                    return fail(10, "E-Give", "`give` on a value that is no promise");
                };
                let state = self.link(link, "E-Give")?;
                match state {
                    Some(Link::Open) => {
                        *state = Some(Link::Full(value));
                        self.count("E-Give");
                        Ok((0, Vec::new()))
                    }
                    Some(Link::Gone) => {
                        *state = None;
                        self.count("E-Give");
                        Ok((1, vec![value]))
                    }
                    _ => fail(
                        10,
                        "E-Give",
                        format!("the link {link} has no promise, and one gives"),
                    ),
                }
            }
            // [E-Abandon]: the promise is consumed and gives nothing.
            BuiltinOp::Abandon => {
                let Value::Promise(link) = vals.remove(0) else {
                    return fail(10, "E-Abandon", "`abandon` on a value that is no promise");
                };
                self.abandon(link)?;
                Ok((0, Vec::new()))
            }
            BuiltinOp::Push => {
                // [B5]: push is a write access to the whole vector.
                let elem = vals.remove(1);
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`push` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`push` on non-vector");
                };
                if self.config.exhausts(items.len()) {
                    return self.exhaust("`push` onto a vector at its capacity");
                }
                items.push(elem);
                self.write_runtime_place(&place, tag, Value::Vector(items), false, Access::Shape)?;
                self.count("B5");
                Ok((0, Vec::new()))
            }
            BuiltinOp::Pop => {
                // [B5]: pop is a write access to the whole vector.
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`pop` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`pop` on non-vector");
                };
                self.count("B5");
                if let Some(last) = items.pop() {
                    self.write_runtime_place(
                        &place,
                        tag,
                        Value::Vector(items),
                        false,
                        Access::Shape,
                    )?;
                    Ok((0, vec![last]))
                } else {
                    Ok((1, Vec::new()))
                }
            }
            BuiltinOp::Take => {
                let Value::Vector(mut items) = vals.remove(0) else {
                    return fail(10, "E-Extern", "`take` on non-vector");
                };
                if items.is_empty() {
                    Ok((1, Vec::new()))
                } else {
                    let head = items.remove(0);
                    Ok((0, vec![head, Value::Vector(items)]))
                }
            }
            BuiltinOp::Swap => {
                let left = integer(vals[1].clone())?
                    .to_i128()
                    .and_then(|i| usize::try_from(i).ok());
                let right = integer(vals[2].clone())?
                    .to_i128()
                    .and_then(|i| usize::try_from(i).ok());
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`swap` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Assign)?;
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`swap` on non-vector");
                };
                let (Some(left), Some(right)) = (left, right) else {
                    return Ok((1, Vec::new()));
                };
                if left >= items.len() || right >= items.len() {
                    return Ok((1, Vec::new()));
                }
                if left != right {
                    items.swap(left, right);
                    self.write_runtime_place(
                        &place,
                        tag,
                        Value::Vector(items),
                        false,
                        Access::Assign,
                    )?;
                }
                Ok((0, Vec::new()))
            }
            BuiltinOp::Slide => {
                let from = integer(vals[1].clone())?
                    .to_i128()
                    .and_then(|i| usize::try_from(i).ok());
                let to = integer(vals[2].clone())?
                    .to_i128()
                    .and_then(|i| usize::try_from(i).ok());
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`slide` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Assign)?;
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`slide` on non-vector");
                };
                let (Some(from), Some(to)) = (from, to) else {
                    return Ok((1, Vec::new()));
                };
                if from >= items.len() || to >= items.len() {
                    return Ok((1, Vec::new()));
                }
                if from != to {
                    // The elements between go one index toward `from`.
                    let item = items.remove(from);
                    items.insert(to, item);
                    self.write_runtime_place(
                        &place,
                        tag,
                        Value::Vector(items),
                        false,
                        Access::Assign,
                    )?;
                }
                Ok((0, Vec::new()))
            }
            BuiltinOp::SplitOff => {
                // [B5]: split_off is a write access to the whole vector; it
                // changes the vector only where `at` is within it (6.6).
                let at = integer(vals.remove(1))?;
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`split_off` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`split_off` on non-vector");
                };
                self.count("B5");
                let Some(at) = at
                    .to_i128()
                    .filter(|&i| i >= 0 && i as u128 <= items.len() as u128)
                else {
                    return Ok((1, Vec::new()));
                };
                let tail = items.split_off(at as usize);
                self.write_runtime_place(&place, tag, Value::Vector(items), false, Access::Shape)?;
                Ok((0, vec![Value::Vector(tail)]))
            }
            BuiltinOp::Append => {
                // [B5]: append is a write access to the whole vector, and
                // consumes `other` (6.6).
                let Value::Vector(other) = vals.remove(1) else {
                    return fail(10, "E-Extern", "`append` of non-vector");
                };
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`append` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Vector(mut items) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`append` onto non-vector");
                };
                if self.config.exceeds(items.len(), other.len()) {
                    return self.exhaust("`append` of vectors longer together than the capacity");
                }
                items.extend(other);
                self.write_runtime_place(&place, tag, Value::Vector(items), false, Access::Shape)?;
                self.count("B5");
                Ok((0, Vec::new()))
            }
            BuiltinOp::PopFirst => {
                // [B5]: pop_first is a write access to the whole map; the
                // entry of the least key goes (6.6).
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`pop_first` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Map(mut entries) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`pop_first` on non-map");
                };
                self.count("B5");
                let Some((key, value)) = entries.pop_first() else {
                    return Ok((1, Vec::new()));
                };
                self.write_runtime_place(&place, tag, Value::Map(entries), false, Access::Shape)?;
                Ok((0, vec![key, value]))
            }
            BuiltinOp::Get => {
                // `get(map: &k ⇀ v, key: &k) ■ found {value: &v ∈ map} │ missing`
                let raw_key = vals.remove(1);
                let key = self.deref_checked(&raw_key)?;
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`get` requires a map borrow");
                };
                self.access_tag(tag, &place, Access::Read)?;
                let Value::Map(entries) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`get` on non-map");
                };
                if entries.contains_key(&key) {
                    let val_place = place.with_step(RuntimeStep::MapValue(key));
                    let val_tag =
                        self.create_borrow_tag(tag, val_place.clone(), BorrowMode::Shared)?;
                    Ok((
                        0,
                        vec![Value::Ref {
                            mode: BorrowMode::Shared,
                            place: val_place,
                            tag: val_tag,
                        }],
                    ))
                } else {
                    Ok((1, Vec::new()))
                }
            }
            BuiltinOp::Insert => {
                // [B5]: insert is a write access to the whole map.
                let value = vals.remove(2);
                let key = vals.remove(1);
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`insert` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Map(mut entries) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`insert` on non-map");
                };
                if !entries.contains_key(&key) && self.config.exhausts(entries.len()) {
                    return self.exhaust("`insert` of a new key into a map at its capacity");
                }
                let prev = entries.insert(key, value);
                self.write_runtime_place(&place, tag, Value::Map(entries), false, Access::Shape)?;
                self.count("B5");
                match prev {
                    None => Ok((0, Vec::new())),
                    Some(old) => Ok((1, vec![old])),
                }
            }
            BuiltinOp::Remove => {
                // [B5]: remove is a write access to the whole map.
                let raw_key = vals.remove(1);
                let key = self.deref_checked(&raw_key)?;
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`remove` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Shape)?;
                let Value::Map(mut entries) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`remove` on non-map");
                };
                let prev = entries.remove(&key);
                self.write_runtime_place(&place, tag, Value::Map(entries), false, Access::Shape)?;
                self.count("B5");
                match prev {
                    Some(old) => Ok((0, vec![old])),
                    None => Ok((1, Vec::new())),
                }
            }
            BuiltinOp::EntryAt => {
                // `entry_at(map: &k ⇀ v, position: usize) ■ item {key: &k ∈ map, value: &v ∈ map, next: usize} │ finished`
                let pos = integer(vals.remove(1))?;
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Extern", "`entry_at` requires a map borrow");
                };
                self.access_tag(tag, &place, Access::Read)?;
                let Value::Map(entries) = self.read_place(&place)? else {
                    return fail(10, "E-Extern", "`entry_at` on non-map");
                };
                let Some(idx) = pos
                    .to_i128()
                    .filter(|&i| i >= 0 && (i as usize) < entries.len())
                else {
                    return Ok((1, Vec::new()));
                };
                let (k, _) = entries.iter().nth(idx as usize).unwrap();
                let key_val = k.clone();
                let key_place = place.with_step(RuntimeStep::MapKey(key_val.clone()));
                let val_place = place.with_step(RuntimeStep::MapValue(key_val));
                let key_tag = self.create_borrow_tag(tag, key_place.clone(), BorrowMode::Shared)?;
                let val_tag = self.create_borrow_tag(tag, val_place.clone(), BorrowMode::Shared)?;
                let next = pos.plus(&Int::from_u64(1));
                Ok((
                    0,
                    vec![
                        Value::Ref {
                            mode: BorrowMode::Shared,
                            place: key_place,
                            tag: key_tag,
                        },
                        Value::Ref {
                            mode: BorrowMode::Shared,
                            place: val_place,
                            tag: val_tag,
                        },
                        Value::Int(next),
                    ],
                ))
            }
            BuiltinOp::Emit => {
                self.check_effects(&[BuiltinOp::EMIT_EFFECT.to_string()], "emit")?;
                self.begin(Watched::Emit, &[])?;
                let raw_text = vals.remove(0);
                let text = self.deref_checked(&raw_text)?;
                self.trace.push(Event {
                    control: "emit".to_string(),
                    arguments: vec![text],
                    completion: Completion::Returned {
                        alternative: "done".to_string(),
                        payload: Vec::new(),
                    },
                });
                self.count("E-Extern");
                self.step_policies(Watched::Emit, Completed::With(0), &[])?;
                Ok((0, Vec::new()))
            }
            BuiltinOp::CheckedAdd
            | BuiltinOp::CheckedSub
            | BuiltinOp::CheckedMul
            | BuiltinOp::CheckedDiv => {
                // Section 6.6: the result where it fits the type of the
                // operands, `overflow` where it does not; a divisor of zero
                // fails the precondition of `checked_div`.
                let ty = arguments[0].ty();
                let right = integer(vals.remove(1))?;
                let left = integer(vals.remove(0))?;
                let result = match op {
                    BuiltinOp::CheckedAdd => left.plus(&right),
                    BuiltinOp::CheckedSub => left.minus(&right),
                    BuiltinOp::CheckedMul => left.times(&right),
                    _ => match left.divide(&right) {
                        Some((quotient, _)) => quotient,
                        None => {
                            return fail(
                                7,
                                "E-Extern",
                                format!(
                                    "the precondition of `checked_div` is false for ({left}, {right})"
                                ),
                            );
                        }
                    },
                };
                self.count("E-Extern");
                let result = Value::Int(result);
                if self.config.fits(&result, &ty) {
                    Ok((0, vec![result]))
                } else {
                    Ok((1, Vec::new()))
                }
            }
            BuiltinOp::AsText => {
                // `as_text(bytes: &[u8]) ■ text {value: &string ∈ bytes}
                // │ invalid {at: usize}`: a read through the borrow, and on
                // `text` a borrow of the same place that reads it as text.
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-AsText", "`as_text` requires a borrow of bytes");
                };
                self.access_tag(tag, &place, Access::Read)?;
                let bytes = self.read_place(&place)?;
                if !matches!(bytes, Value::Vector(_)) {
                    return fail(10, "E-AsText", "`as_text` of a value that is no vector");
                }
                self.count("E-AsText");
                match bytes_text(&bytes) {
                    Ok(_) => {
                        let text = place.text();
                        let text_tag =
                            self.create_borrow_tag(tag, text.clone(), BorrowMode::Shared)?;
                        Ok((
                            0,
                            vec![Value::Ref {
                                mode: BorrowMode::Shared,
                                place: text,
                                tag: text_tag,
                            }],
                        ))
                    }
                    Err(at) => Ok((1, vec![Value::Int(Int::from_u64(at as u64))])),
                }
            }
            BuiltinOp::TextStep => {
                let Value::String(text) = self.deref_checked(&vals[0])? else {
                    return fail(10, "E-Text", "a scalar walk requires a string");
                };
                let at = integer(vals.remove(1))?;
                self.count("E-TextStep");
                let Some((at, scalar)) = byte_position(&at).and_then(|at| {
                    let scalar = text.get(at..)?.chars().next()?;
                    Some((at, scalar))
                }) else {
                    return Ok((1, Vec::new()));
                };
                let next = at + scalar.len_utf8();
                Ok((
                    0,
                    vec![
                        Value::Int(Int::from_u64(u64::from(scalar))),
                        Value::Int(Int::from_u64(next as u64)),
                    ],
                ))
            }
            BuiltinOp::TotalOrder => {
                // Section 6.6: NaN after every number, `-0.0` before `0.0`.
                let right = float(vals.remove(1))?;
                let left = float(vals.remove(0))?;
                self.count("E-Extern");
                Ok((
                    match left.total_order(right) {
                        std::cmp::Ordering::Less => 0,
                        std::cmp::Ordering::Equal => 1,
                        std::cmp::Ordering::Greater => 2,
                    },
                    Vec::new(),
                ))
            }
            BuiltinOp::Truncate(target) => {
                // Section 6.6: the value truncated toward zero where it is
                // a value of the target, `outside` where it is not or the
                // operand is no number.
                let operand = float(vals.remove(0))?;
                self.count("E-Extern");
                match operand.truncated().map(Value::Int) {
                    Some(value) if self.config.fits(&value, &Type::Int(target)) => {
                        Ok((0, vec![value]))
                    }
                    _ => Ok((1, Vec::new())),
                }
            }
        }
    }

    /// The arguments of an awaited operation of the host as the host is
    /// given them, with their borrows read, once its precondition, its
    /// effects and its resources are checked ([E-AwaitHost], [E-Extern],
    /// [E-Effect], [E-Resource]); and the open resources it consumes.
    fn host_request(
        &mut self,
        callee_id: ControlId,
        arg_values: &[Value],
    ) -> Result<HostRequest, Fail> {
        let mut concrete_args = Vec::with_capacity(arg_values.len());
        for arg in arg_values {
            concrete_args.push(self.deref_checked(arg)?);
        }
        let callee = &self.program.controls[callee_id];
        if let Some(precondition) = &callee.precondition {
            let env = SignatureEnv {
                parameters: &concrete_args,
                old_parameters: &concrete_args,
                fields: &[],
            };
            if !self.evaluator().holds(precondition, &env)? {
                return fail(
                    7,
                    "E-Extern",
                    format!(
                        "the precondition of `{}` is false for ({})",
                        callee.name,
                        list(&concrete_args)
                    ),
                );
            }
        }
        self.check_effects(&callee.uses, &callee.name)?;
        let consumed_resources = self.consumed_resources(callee_id, &concrete_args)?;
        Ok((concrete_args, consumed_resources))
    }

    /// [E-First]: the operands are evaluated in written order, and the task
    /// gives up its turn. Where an operand is complete or the task is
    /// cancelled the host is not asked, and the task is ready; otherwise
    /// the host starts the operations among the operands, and the task
    /// waits.
    fn await_first(&mut self, operands: &[FirstOperand]) -> Result<Option<End>, Fail> {
        let mut parts = Vec::with_capacity(operands.len());
        for operand in operands {
            parts.push(match &operand.op_kind {
                Operation::AwaitControl(callee) => {
                    let arguments = self.eval_operands(&operand.arguments)?;
                    let (concrete_args, consumed_resources) =
                        self.host_request(*callee, &arguments)?;
                    FirstPart::Host {
                        callee: *callee,
                        arguments,
                        concrete_args,
                        consumed_resources,
                    }
                }
                // The future is read through the borrow ([E-Take], [B1]).
                Operation::AwaitTake { .. } => {
                    let mut values = self.eval_operands(&operand.arguments)?;
                    let Value::Ref { place, tag, .. } = values.remove(0) else {
                        return fail(10, "E-First", "`take` requires an exclusive borrow");
                    };
                    self.access_tag(tag, &place, Access::Read)?;
                    let Value::Future(link) = self.read_place(&place)? else {
                        return fail(10, "E-First", "`take` on a place that holds no future");
                    };
                    FirstPart::Take { link, place, tag }
                }
                Operation::AwaitNext(set_var, prod_id) => {
                    let (scope_id, slot, owner_tag) = self.find_local_slot(*set_var)?;
                    let Slot::Available(Value::TaskSet(set_id)) = slot else {
                        let var_name = &self.body().vars[*set_var].name;
                        return fail(
                            2,
                            "E-Var",
                            format!("`{var_name}` has been moved on this history"),
                        );
                    };
                    self.access_tag(
                        owner_tag,
                        &RuntimePlace::root(scope_id, *set_var),
                        Access::Shape,
                    )?;
                    FirstPart::Next {
                        set_id,
                        set_var: *set_var,
                        prod_id: *prod_id,
                    }
                }
                _ => {
                    return fail(
                        10,
                        "E-First",
                        "an operand of `await first` is an operation of the host, `take` or `next`",
                    );
                }
            });
        }
        for part in &parts {
            match part {
                FirstPart::Host {
                    callee,
                    concrete_args,
                    ..
                } => self.begin(Watched::Control(*callee), concrete_args)?,
                FirstPart::Next { prod_id, .. } => self.begin(Watched::Next(*prod_id), &[])?,
                FirstPart::Take { .. } | FirstPart::Withdrawn { .. } => {}
            }
        }
        self.count("E-First");
        if self.first_complete(&parts) || self.is_task_cancelled(self.current_task) {
            // The host is not asked: what it would have been given by
            // value is released.
            self.withdraw_first(&mut parts, "E-First")?;
            self.park_current(TaskState::FirstReady {
                parts,
                then: FirstThen::Select,
            });
        } else {
            self.park_current(TaskState::WaitingFirst { parts });
        }
        Ok(None)
    }

    /// Whether an operand of `await first` is complete ([E-First]): its
    /// `take` finds its link not open, or the set of its `next` has no
    /// members or one that is done.
    fn first_complete(&self, parts: &[FirstPart]) -> bool {
        parts.iter().any(|part| match part {
            FirstPart::Take { link, .. } => {
                !matches!(self.links.get(*link as usize), Some(Some(Link::Open)))
            }
            FirstPart::Next { set_id, .. } => {
                let set = &self.task_sets[*set_id as usize];
                set.members.is_empty() || !set.done_queue.is_empty()
            }
            FirstPart::Host { .. } | FirstPart::Withdrawn { .. } => false,
        })
    }

    /// The host withdraws every operation of an `await first` that it
    /// started, in written order: it has no completion and no event, and
    /// what it was given by value is released ([E-First], [E-AwaitHost]).
    fn withdraw_first(
        &mut self,
        parts: &mut [FirstPart],
        clause: &'static str,
    ) -> Result<(), Fail> {
        for part in parts {
            if !matches!(part, FirstPart::Host { .. }) {
                continue;
            }
            let FirstPart::Host {
                callee,
                concrete_args,
                ..
            } = std::mem::replace(
                part,
                FirstPart::Withdrawn {
                    subjects: Vec::new(),
                },
            )
            else {
                unreachable!();
            };
            *part = FirstPart::Withdrawn {
                subjects: self.subjects(&concrete_args),
            };
            let param_is_ref: Vec<bool> = self.program.controls[callee]
                .parameters
                .iter()
                .map(|p| matches!(p.ty, Type::Ref(_, _)))
                .collect();
            for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                if !is_ref {
                    self.unwind_value_with_clause(arg, clause)?;
                }
            }
        }
        Ok(())
    }

    fn execute_operation(
        &mut self,
        op_kind: &Operation,
        arguments: &[Expr],
    ) -> Result<Option<Answered>, Fail> {
        match op_kind {
            Operation::Parameter { .. } => closed_away(),
            Operation::Control(callee_id) => {
                let arg_values = self.eval_operands(arguments)?;
                let callee = &self.program.controls[*callee_id];
                if callee.body.is_none() {
                    return Ok(Some(self.external(*callee_id, arg_values)?));
                }
                // [E-Call]
                let entry_snapshots = self.entry_values(*callee_id, &arg_values)?;
                if let Some(precondition) = &callee.precondition {
                    let env = SignatureEnv {
                        parameters: &entry_snapshots,
                        old_parameters: &entry_snapshots,
                        fields: &[],
                    };
                    if !self.evaluator().holds(precondition, &env)? {
                        return fail(
                            7,
                            "E-Call",
                            format!(
                                "the precondition of `{}` is false for ({})",
                                callee.name,
                                list(&entry_snapshots)
                            ),
                        );
                    }
                }
                self.begin(Watched::Control(*callee_id), &entry_snapshots)?;
                self.push_control(*callee_id, arg_values, entry_snapshots)?;
                self.count("E-Call");
                Ok(None)
            }
            Operation::AwaitControl(callee_id) => {
                let arg_values = self.eval_operands(arguments)?;
                let callee = &self.program.controls[*callee_id];
                if callee.body.is_none() {
                    // [E-AwaitHost]: check precondition, effects, and resources before waiting or cancelling.
                    let (concrete_args, consumed_resources) =
                        self.host_request(*callee_id, &arg_values)?;
                    self.begin(Watched::Control(*callee_id), &concrete_args)?;
                    let callee = &self.program.controls[*callee_id];
                    let is_cancellable = callee.is_cancellable();
                    if self.is_task_cancelled(self.current_task) && is_cancellable {
                        let subjects = self.subjects(&concrete_args);
                        let param_is_ref: Vec<bool> = callee
                            .parameters
                            .iter()
                            .map(|p| matches!(p.ty, Type::Ref(_, _)))
                            .collect();
                        for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                            if !is_ref {
                                self.unwind_value_with_clause(arg, "E-Unwind")?;
                            }
                        }
                        let cancel_idx = self.program.controls[*callee_id].cancelled();
                        let completed = Completed::With(cancel_idx);
                        self.step_policies(Watched::Control(*callee_id), completed, &subjects)?;
                        self.complete(cancel_idx, Vec::new())?;
                        self.park_current(TaskState::Ready);
                        self.count("E-AwaitHost");
                        return Ok(None);
                    }
                    self.park_current(TaskState::WaitingHost {
                        callee: *callee_id,
                        arguments: arg_values,
                        concrete_args,
                        consumed_resources,
                    });
                    self.count("E-AwaitHost");
                    return Ok(None);
                }
                // [E-Await]: defined async control — bind parameters in the same task and give up turn.
                let entry_snapshots = self.entry_values(*callee_id, &arg_values)?;
                if let Some(precondition) = &callee.precondition {
                    let env = SignatureEnv {
                        parameters: &entry_snapshots,
                        old_parameters: &entry_snapshots,
                        fields: &[],
                    };
                    if !self.evaluator().holds(precondition, &env)? {
                        return fail(
                            7,
                            "E-Call",
                            format!(
                                "the precondition of `{}` is false for ({})",
                                callee.name,
                                list(&entry_snapshots)
                            ),
                        );
                    }
                }
                self.begin(Watched::Control(*callee_id), &entry_snapshots)?;
                self.push_control(*callee_id, arg_values, entry_snapshots)?;
                self.park_current(TaskState::Ready);
                self.count("E-Await");
                Ok(None)
            }
            // [E-Take]: the operand is an exclusive borrow of a place that
            // holds a future. The task reads the future through the borrow
            // ([B1]), gives up its turn and waits for the link.
            Operation::AwaitTake { .. } => {
                let mut vals = self.eval_operands(arguments)?;
                let Value::Ref { place, tag, .. } = vals.remove(0) else {
                    return fail(10, "E-Take", "`take` requires an exclusive borrow");
                };
                self.access_tag(tag, &place, Access::Read)?;
                let Value::Future(link) = self.read_place(&place)? else {
                    return fail(10, "E-Take", "`take` on a place that holds no future");
                };
                self.park_current(TaskState::WaitingTake { link, place, tag });
                self.count("E-Take");
                Ok(None)
            }
            Operation::AwaitNext(set_var, prod_id) => {
                let (scope_id, slot, owner_tag) = self.find_local_slot(*set_var)?;
                let Slot::Available(Value::TaskSet(set_id)) = slot else {
                    let var_name = &self.body().vars[*set_var].name;
                    return fail(
                        2,
                        "E-Var",
                        format!("`{var_name}` has been moved on this history"),
                    );
                };
                self.access_tag(
                    owner_tag,
                    &RuntimePlace::root(scope_id, *set_var),
                    Access::Shape,
                )?;
                self.begin(Watched::Next(*prod_id), &[])?;
                self.park_current(TaskState::WaitingNext {
                    set_id,
                    set_var: *set_var,
                    prod_id: *prod_id,
                });
                self.count("E-Next");
                Ok(None)
            }
            Operation::RunControl(callee_id) => {
                let arg_values = self.eval_operands(arguments)?;
                let callee = &self.program.controls[*callee_id];
                if callee.body.is_none() {
                    // Running an `extern async control` directly via `run f(ō)` ([E-Run], [E-Cancel]).
                    let mut concrete_args = Vec::with_capacity(arg_values.len());
                    for arg in &arg_values {
                        concrete_args.push(self.deref_checked(arg)?);
                    }
                    let callee = &self.program.controls[*callee_id];
                    if let Some(precondition) = &callee.precondition {
                        let env = SignatureEnv {
                            parameters: &concrete_args,
                            old_parameters: &concrete_args,
                            fields: &[],
                        };
                        if !self.evaluator().holds(precondition, &env)? {
                            return fail(
                                7,
                                "E-Extern",
                                format!(
                                    "the precondition of `{}` is false for ({})",
                                    callee.name,
                                    list(&concrete_args)
                                ),
                            );
                        }
                    }
                    self.check_effects(&callee.uses, &callee.name)?;
                    let consumed_resources = self.consumed_resources(*callee_id, &concrete_args)?;
                    self.begin(Watched::Control(*callee_id), &concrete_args)?;
                    let callee = &self.program.controls[*callee_id];
                    let is_cancellable = callee.is_cancellable();
                    if self.is_task_cancelled(self.current_task) && is_cancellable {
                        let subjects = self.subjects(&concrete_args);
                        let param_is_ref: Vec<bool> = callee
                            .parameters
                            .iter()
                            .map(|p| matches!(p.ty, Type::Ref(_, _)))
                            .collect();
                        for (arg, is_ref) in concrete_args.iter().zip(param_is_ref) {
                            if !is_ref {
                                self.unwind_value_with_clause(arg, "E-Unwind")?;
                            }
                        }
                        let cancel_idx = self.program.controls[*callee_id].cancelled();
                        let completed = Completed::With(cancel_idx);
                        self.step_policies(Watched::Control(*callee_id), completed, &subjects)?;
                        self.count("E-Run");
                        return Ok(Some(Answered::Completed(cancel_idx, Vec::new())));
                    }
                    // The root of the run has no activation: it waits for the
                    // operation as an awaiting task does ([E-Run], [E-AwaitHost]).
                    let caller = self.current_task;
                    let allowances = self.collect_allowances();
                    self.park_current(TaskState::WaitingRun);
                    let root_id = self.tasks.len();
                    self.tasks.push(Task {
                        stack: Vec::new(),
                        state: TaskState::WaitingHost {
                            callee: *callee_id,
                            arguments: arg_values,
                            concrete_args,
                            consumed_resources,
                        },
                        member_of: None,
                        cancelled: false,
                        parent_allowances: allowances,
                        // The caller has the turn again before the one
                        // operation of this task takes its step.
                        watches: Vec::new(),
                    });
                    self.runs.push(TaskRun {
                        root_task: root_id,
                        caller_task: Some(caller),
                        tasks: vec![root_id],
                    });
                    self.current_task = root_id;
                    self.count("E-Run");
                    return Ok(None);
                }
                // Defined `async control` started as a nested run ([E-Run]).
                let entry_snapshots = self.entry_values(*callee_id, &arg_values)?;
                if let Some(precondition) = &callee.precondition {
                    let env = SignatureEnv {
                        parameters: &entry_snapshots,
                        old_parameters: &entry_snapshots,
                        fields: &[],
                    };
                    if !self.evaluator().holds(precondition, &env)? {
                        return fail(
                            7,
                            "E-Call",
                            format!(
                                "the precondition of `{}` is false for ({})",
                                callee.name,
                                list(&entry_snapshots)
                            ),
                        );
                    }
                }
                self.begin(Watched::Control(*callee_id), &entry_snapshots)?;
                let caller = self.current_task;
                let allowances = self.collect_allowances();
                let watches = self.watching();
                self.park_current(TaskState::WaitingRun);
                let root_id = self.tasks.len();
                let root_act =
                    self.make_control_activation(*callee_id, arg_values, entry_snapshots)?;
                self.tasks.push(Task {
                    stack: Vec::new(),
                    state: TaskState::Ready,
                    member_of: None,
                    cancelled: false,
                    parent_allowances: allowances,
                    watches,
                });
                self.runs.push(TaskRun {
                    root_task: root_id,
                    caller_task: Some(caller),
                    tasks: vec![root_id],
                });
                self.stack = vec![root_act];
                self.current_task = root_id;
                self.has_turn = true;
                self.count("E-Run");
                Ok(None)
            }
            Operation::Builtin { op, target, .. } => {
                let (alt, payload) = self.execute_builtin(*op, target.as_ref(), arguments)?;
                Ok(Some(Answered::Completed(alt, payload)))
            }
            Operation::Outcome(_) => {
                let val = self.eval_expr(&arguments[0], true)?;
                let Value::Outcome {
                    alternative,
                    payload,
                    ..
                } = val
                else {
                    return fail(10, "E-Outcome", "`outcome` on non-outcome value");
                };
                self.count("E-Outcome");
                Ok(Some(Answered::Completed(alternative, payload)))
            }
            Operation::Variant { borrow, .. } => match borrow {
                None => {
                    let val = self.eval_expr(&arguments[0], true)?;
                    let Value::Variant {
                        constructor,
                        fields,
                        ..
                    } = val
                    else {
                        return fail(10, "E-Outcome", "variant decision on non-variant value");
                    };
                    self.count("E-Outcome");
                    Ok(Some(Answered::Completed(constructor, fields)))
                }
                Some(mode) => {
                    // [E-Outcome]: deciding a borrowed variant reborrows each field through it.
                    let val = self.eval_expr(&arguments[0], true)?;
                    let Value::Ref { place, tag, .. } = val else {
                        return fail(
                            10,
                            "E-Outcome",
                            "borrowed variant decision requires a borrow value",
                        );
                    };
                    self.access_tag(tag, &place, Access::Read)?;
                    let Value::Variant {
                        constructor,
                        fields,
                        ..
                    } = self.read_place(&place)?
                    else {
                        return fail(10, "E-Outcome", "variant decision on non-variant value");
                    };
                    let mut field_refs = Vec::with_capacity(fields.len());
                    for fidx in 0..fields.len() {
                        let fplace = place.with_step(RuntimeStep::VariantField(constructor, fidx));
                        let ftag = self.create_borrow_tag(tag, fplace.clone(), *mode)?;
                        field_refs.push(Value::Ref {
                            mode: *mode,
                            place: fplace,
                            tag: ftag,
                        });
                    }
                    self.count("E-Outcome");
                    Ok(Some(Answered::Completed(constructor, field_refs)))
                }
            },
        }
    }

    /// One step. `Ok(None)` when the configuration has a successor.
    fn step(&mut self) -> Result<Option<End>, Fail> {
        self.locate();
        let body = self.body();
        let (body_id, pc) = {
            let scope = self.scope();
            (scope.body, scope.pc)
        };
        let statements = &body.bodies[body_id].statements;
        let Some(statement) = statements.get(pc) else {
            // [E-Boundary]: `B₁` of a lexical boundary may fall off its end,
            // which completes site `d` with its single alternative.
            if matches!(self.scope().kind, ScopeKind::LexicalBoundary { .. }) {
                let top_scope = self
                    .stack
                    .last_mut()
                    .expect("an activation")
                    .scopes
                    .pop()
                    .unwrap();
                self.end_scope(&top_scope)?;
                let ScopeKind::LexicalBoundary {
                    site, parent_pc, ..
                } = top_scope.kind
                else {
                    unreachable!();
                };
                let parent = self.scope();
                parent.history.push((site, 0));
                parent.pc = parent_pc + 1;
                return Ok(None);
            }
            // [E-End]: a body never falls off its end.
            return fail(
                1,
                "E-End",
                "the body reaches its end and the history is not disposed",
            );
        };
        if !self.selects(&statement.selector) {
            self.count("E-Skip");
            self.scope().pc += 1;
            return Ok(None);
        }
        let command = statement.command.clone();
        match &command {
            Command::Bind { var, value } => {
                let value = self.eval_expr(value, true)?;
                self.bind(*var, value)?;
                self.scope().pc += 1;
                self.count("E-Bind");
            }
            Command::Unpack { vars, value, .. } => {
                let val = self.eval_expr(value, true)?;
                let Value::Struct { fields, .. } = val else {
                    return fail(10, "E-Unpack", "unpacking a non-struct value");
                };
                for (var, fval) in vars.iter().zip(fields) {
                    self.bind(*var, fval)?;
                }
                self.scope().pc += 1;
                self.count("E-Unpack");
            }
            Command::Capture {
                operation,
                arguments,
                ..
            } => {
                if let Some(answered) = self.execute_operation(operation, arguments)? {
                    match answered {
                        Answered::Fault(message) => return self.receive_host_fault(message),
                        Answered::Ended(end) => return Ok(Some(end)),
                        Answered::Completed(alternative, payload) => {
                            self.complete(alternative, payload)?;
                        }
                    }
                }
            }
            Command::Assign { var, value } => {
                let value = self.eval_expr(value, true)?;
                let var_name = self.body().vars[*var].name.clone();
                let var_ty = self.body().vars[*var].ty.clone();
                // [W8]: `r ← e` writes through the borrow `r`, which is read
                // as [E-Var] says; a name that is not a borrow is assigned.
                let through = matches!(var_ty, Type::Ref(_, _));
                let (scope_id, slot, owner_tag) = self.find_local_slot(*var).map_err(|_| Fail {
                    state: 2,
                    clause: if through { "E-Var" } else { "E-Assign" },
                    detail: format!("`{var_name}` has no slot on this history"),
                })?;
                if through {
                    let Slot::Available(Value::Ref { place, tag, .. }) = slot else {
                        return fail(
                            2,
                            "E-Var",
                            format!("`{var_name}` has been moved on this history"),
                        );
                    };
                    self.write_runtime_place(&place, tag, value, true, Access::Assign)?;
                } else {
                    let own_place = RuntimePlace::root(scope_id, *var);
                    self.write_runtime_place(&own_place, owner_tag, value, true, Access::Assign)?;
                }
                self.scope().pc += 1;
                self.count("E-Assign");
            }
            Command::AssignPlace { target, value } => {
                let value = self.eval_expr(value, true)?;
                let (rplace, tag) = self.resolve_place(target)?;
                self.write_runtime_place(&rplace, tag, value, true, Access::Assign)?;
                self.scope().pc += 1;
                self.count("E-Assign");
            }
            Command::Oblige(formula) => {
                if !self.formula(formula)? {
                    return fail(7, "E-Oblige", "the obligation is false");
                }
                self.scope().pc += 1;
                self.count("E-Oblige");
            }
            Command::Test { site, condition } => {
                let value = self.eval_expr(condition, false)?;
                let alternative = if boolean(value)? { 0 } else { 1 };
                let scope = self.scope();
                scope.history.push((*site, alternative));
                scope.pc += 1;
                self.count("E-Test");
            }
            Command::First { operands, .. } => return self.await_first(operands),
            Command::Decide {
                op_kind, arguments, ..
            } => {
                if let Some(answered) = self.execute_operation(op_kind, arguments)? {
                    match answered {
                        Answered::Fault(message) => return self.receive_host_fault(message),
                        Answered::Ended(end) => return Ok(Some(end)),
                        Answered::Completed(alternative, payload) => {
                            self.complete(alternative, payload)?;
                        }
                    }
                }
            }
            Command::Loop {
                body: inner,
                initial,
                ..
            } => {
                let values = self.eval_operands(initial)?;
                if let Err(stuck) = self.enter(*inner, values, "E-Loop") {
                    if let Some(popped) = self.stack.last_mut().expect("an activation").scopes.pop()
                    {
                        for (_, _, tag) in &popped.slots {
                            self.tags.kill_with_descendants(*tag, Death::ScopeEnd);
                        }
                    }
                    return Err(stuck);
                }
                self.count("E-Loop");
            }
            Command::Boundary {
                site,
                body: b1,
                captures,
                contingency_vars,
                message_var,
                contingency: b2,
            } => {
                let mut cap_values = Vec::with_capacity(captures.len());
                for &cvar in captures {
                    let cty = self.body().vars[cvar].ty.clone();
                    let val = self.eval_expr(&Expr::Var(VarRef::Local(cvar), cty), true)?;
                    cap_values.push(val);
                }
                let parent_pc = self.scope().pc;
                let scope_id = self.alloc_scope_id();
                self.stack
                    .last_mut()
                    .expect("an activation")
                    .scopes
                    .push(Scope {
                        id: scope_id,
                        body: *b1,
                        pc: 0,
                        slots: Vec::new(),
                        history: Vec::new(),
                        kind: ScopeKind::LexicalBoundary {
                            site: *site,
                            parent_pc,
                            captures: cap_values,
                            contingency_body: *b2,
                            contingency_vars: contingency_vars.clone(),
                            message_var: *message_var,
                        },
                    });
                self.count("E-Boundary");
            }
            Command::Supervise {
                boundary,
                arguments,
            } => {
                let values = self.eval_operands(arguments)?;
                let scope_id = self.alloc_scope_id();
                let mut slots = Vec::with_capacity(values.len());
                for (i, v) in values.into_iter().enumerate() {
                    let tag = self.tags.new_owner(scope_id, i);
                    slots.push((i, Slot::Available(v), tag));
                }
                self.stack.push(Activation {
                    kind: ActivationKind::Boundary {
                        id: *boundary,
                        in_contingency: None,
                    },
                    arguments: Vec::new(),
                    borrowed: Vec::new(),
                    scopes: vec![Scope {
                        id: scope_id,
                        body: 0,
                        pc: 0,
                        slots,
                        history: Vec::new(),
                        kind: ScopeKind::Normal,
                    }],
                    watches: Vec::new(),
                });
                self.count("E-Supervise");
            }
            Command::Spawn {
                control,
                arguments,
                set,
            } => {
                let arg_values = self.eval_operands(arguments)?;
                let (scope_id, slot, owner_tag) = self.find_local_slot(*set)?;
                let Slot::Available(Value::TaskSet(set_id)) = slot else {
                    let var_name = &self.body().vars[*set].name;
                    return fail(
                        2,
                        "E-Var",
                        format!("`{var_name}` has been moved on this history"),
                    );
                };
                self.access_tag(
                    owner_tag,
                    &RuntimePlace::root(scope_id, *set),
                    Access::Shape,
                )?;
                let entry_snapshots = self.entry_values(*control, &arg_values)?;
                let callee = &self.program.controls[*control];
                if let Some(precondition) = &callee.precondition {
                    let env = SignatureEnv {
                        parameters: &entry_snapshots,
                        old_parameters: &entry_snapshots,
                        fields: &[],
                    };
                    if !self.evaluator().holds(precondition, &env)? {
                        return fail(
                            7,
                            "E-Spawn",
                            format!(
                                "the precondition of `{}` is false for ({})",
                                callee.name,
                                list(&entry_snapshots)
                            ),
                        );
                    }
                }
                self.begin(Watched::Control(*control), &entry_snapshots)?;
                if self
                    .config
                    .exhausts(self.task_sets[set_id as usize].members.len())
                {
                    return self.exhaust("`spawn` into a set at its capacity");
                }
                let allowances = self.collect_allowances();
                let watches = self.watching_members();
                let member_act =
                    self.make_control_activation(*control, arg_values, entry_snapshots)?;
                let tid = self.tasks.len();
                self.tasks.push(Task {
                    stack: vec![member_act],
                    state: TaskState::Ready,
                    member_of: Some(set_id),
                    cancelled: false,
                    parent_allowances: allowances,
                    watches,
                });
                self.task_sets[set_id as usize].members.push(tid);
                self.runs.last_mut().expect("a run").tasks.push(tid);
                self.step_policies(Watched::Spawn(*control), Completed::With(0), &[])?;
                self.scope().pc += 1;
                self.count("E-Spawn");
            }
            Command::Cancel { set } => {
                let (scope_id, slot, owner_tag) = self.find_local_slot(*set)?;
                let Slot::Available(Value::TaskSet(set_id)) = slot else {
                    let var_name = &self.body().vars[*set].name;
                    return fail(
                        2,
                        "E-Var",
                        format!("`{var_name}` has been moved on this history"),
                    );
                };
                self.access_tag(owner_tag, &RuntimePlace::root(scope_id, *set), Access::Read)?;
                let members = self.task_sets[set_id as usize].members.clone();
                for mid in members {
                    self.tasks[mid].cancelled = true;
                }
                self.withdraw_cancelled_host_waits()?;
                if let Type::Tasks(member, _) = self.body().vars[*set].ty {
                    self.step_policies(Watched::Cancel(member), Completed::With(0), &[])?;
                }
                self.scope().pc += 1;
                self.count("E-Cancel");
            }
            Command::Again {
                body: target,
                arguments,
            } => {
                let values = self.eval_operands(arguments)?;
                while let Some(scope) = self.stack.last_mut().expect("an activation").scopes.pop() {
                    let done = scope.body == *target;
                    self.end_scope(&scope)?;
                    if done {
                        break;
                    }
                }
                self.enter(*target, values, "E-Again")?;
                self.count("E-Again");
            }
            Command::Leave {
                alternative,
                payload,
            } => {
                let values = self.eval_operands(payload)?;
                loop {
                    let scope = self
                        .stack
                        .last_mut()
                        .expect("an activation")
                        .scopes
                        .pop()
                        .expect("a loop scope");
                    let is_loop = matches!(scope.kind, ScopeKind::Loop);
                    self.end_scope(&scope)?;
                    if is_loop {
                        break;
                    }
                }
                let body = self.body();
                let scope = self.scope();
                let Command::Loop { site, arms, .. } =
                    &body.bodies[scope.body].statements[scope.pc].command
                else {
                    return fail(
                        10,
                        "E-Leave",
                        "a loop is left where no loop statement waits",
                    );
                };
                let site = *site;
                let arm_vars = arms[*alternative].clone();
                scope.history.push((site, *alternative));
                scope.pc += 1;
                for (var, value) in arm_vars.iter().zip(values) {
                    self.bind(*var, value)?;
                }
                self.count("E-Leave");
            }
            Command::Exit {
                alternative,
                payload,
            } => {
                let values = self.eval_operands(payload)?;
                let act = self.stack.last().expect("an activation");
                let ActivationKind::Control(control_id) = act.kind else {
                    return fail(10, "E-Exit", "`■` inside a named boundary");
                };
                let control = &self.program.controls[control_id];
                let entry = &control.contract[*alternative];
                if let Some(condition) = &entry.condition {
                    // A parameter that is or holds a borrow stands for the
                    // value at completion, read through the borrow as it was
                    // passed: the body may have passed the parameter on.
                    // The condition reads what it mentions and no more:
                    // a borrow that it does not mention may be dead.
                    let mut final_params = act.arguments.clone();
                    for (index, borrow) in act.borrowed.iter().enumerate() {
                        if let Some(borrow) = borrow
                            && typed::mentions(condition, VarRef::Parameter(index))
                        {
                            final_params[index] = self.deref_formula(borrow)?;
                        }
                    }
                    let mut concrete_fields = Vec::with_capacity(values.len());
                    for (index, v) in values.iter().enumerate() {
                        concrete_fields.push(match self.deref_formula(v) {
                            Ok(value) => value,
                            Err(stuck) if typed::mentions(condition, VarRef::Field(index)) => {
                                return Err(stuck);
                            }
                            Err(_) => Value::Vector(Vec::new()),
                        });
                    }
                    let env = SignatureEnv {
                        parameters: &final_params,
                        old_parameters: &act.arguments,
                        fields: &concrete_fields,
                    };
                    if !self.evaluator().holds(condition, &env)? {
                        return fail(
                            7,
                            "E-Exit",
                            format!(
                                "the condition of `{}` is false for the payload {{{}}}",
                                entry.name,
                                list(&concrete_fields)
                            ),
                        );
                    }
                }
                let watches = act.watches.clone();
                self.settle(&watches, *alternative)?;
                // [E-Scope], [B4] for every scope of the activation, innermost first.
                let mut scopes =
                    std::mem::take(&mut self.stack.last_mut().expect("an activation").scopes);
                while let Some(scope) = scopes.pop() {
                    self.end_scope(&scope)?;
                }
                let popped = self.stack.pop().expect("an activation");
                self.count("E-Exit");
                let completed = Completed::With(*alternative);
                self.step_popped(control_id, completed, &popped.arguments)?;
                if self.stack.is_empty() {
                    let cur = self.current_task;
                    if let Some(set_id) = self.tasks[cur].member_of {
                        // [E-Done]: member finishes and keeps payload until `[E-Next]`.
                        self.tasks[cur].state = TaskState::Done {
                            alternative: *alternative,
                            payload: values,
                        };
                        self.task_sets[set_id as usize].done_queue.push_back(cur);
                        self.has_turn = false;
                        self.count("E-Done");
                        return Ok(None);
                    }
                    if self.runs.len() > 1 {
                        // Nested `run` root finishes: deliver outcome to caller waiting at `run` ([E-Run]).
                        let finished_run = self.runs.pop().expect("nested run");
                        self.tasks[cur].state = TaskState::Stopped;
                        let caller = finished_run.caller_task.expect("nested run has caller");
                        self.activate_task(caller);
                        self.locate();
                        self.complete(*alternative, values)?;
                        self.count("E-Done");
                        return Ok(None);
                    }
                    // Materialize final observable payload after scope-end tag kills
                    // so returning a dangling borrow of a local triggers X4 B1.
                    let mut observable = Vec::with_capacity(values.len());
                    for v in &values {
                        observable.push(self.deref_checked(v)?);
                    }
                    let alt_name = self.program.controls[control_id].contract[*alternative]
                        .name
                        .clone();
                    return Ok(Some(End::Done {
                        alternative: alt_name,
                        payload: observable,
                    }));
                }
                self.locate();
                self.complete(*alternative, values)?;
            }
            Command::Fault { message, .. } => {
                let Value::String(msg) = self.eval_expr(message, false)? else {
                    return fail(10, "E-Fault", "fault message is not a string");
                };
                self.count("E-Fault");
                // [E-Supervise]: a new `fault` is one of the ends of the
                // contingency of a named boundary, and leaves it. Anywhere
                // else the control permits `faults` or a boundary of the
                // activation encloses the statement; the boundary of a
                // contingency no longer does ([F5]).
                if !self.in_named_contingency() && !self.current_permits_faults() {
                    return fail(
                        8,
                        "E-Fault",
                        format!(
                            "`{}` does not permit `faults` and no boundary encloses this statement",
                            self.current_name()
                        ),
                    );
                }
                return self.unwind(msg);
            }
            Command::Impossible => return fail(6, "E-Impossible", "`⊥` runs"),
            Command::Terminate(None) => {
                // [E-Supervise]: the body of a named boundary ends, and the
                // supervising control goes on with its next statement.
                if !matches!(
                    self.stack.last().expect("an activation").kind,
                    ActivationKind::Boundary { .. }
                ) || self.stack.len() < 2
                {
                    return fail(
                        10,
                        "E-Supervise",
                        "`terminate` outside a body of a named boundary",
                    );
                }
                let mut scopes =
                    std::mem::take(&mut self.stack.last_mut().expect("an activation").scopes);
                while let Some(scope) = scopes.pop() {
                    self.end_scope(&scope)?;
                }
                self.stack.pop();
                self.scope().pc += 1;
                self.count("E-Supervise");
            }
            Command::Terminate(Some(status)) => {
                // [E-Contingency]: in the entry control only. Every scope of
                // the activation ends by [E-Scope], and the execution is
                // final with the status.
                let entry = self.stack.len() == 1
                    && self.runs.len() == 1
                    && self.tasks[self.current_task].member_of.is_none()
                    && matches!(
                        self.stack.last().expect("an activation").kind,
                        ActivationKind::Control(_)
                    );
                if !entry {
                    return fail(
                        10,
                        "E-Contingency",
                        "`terminate n` outside the entry control",
                    );
                }
                let mut scopes =
                    std::mem::take(&mut self.stack.last_mut().expect("an activation").scopes);
                while let Some(scope) = scopes.pop() {
                    self.end_scope(&scope)?;
                }
                self.stack.pop();
                self.count("E-Contingency");
                return Ok(Some(End::Terminated(*status)));
            }
            Command::Escalate => {
                // [E-Contingency], [E-Supervise]: the original fault goes on
                // outward from the contingency.
                let lexical = self
                    .stack
                    .last()
                    .expect("an activation")
                    .scopes
                    .iter()
                    .rev()
                    .find_map(|scope| match &scope.kind {
                        ScopeKind::LexicalContingency { fault_message } => {
                            Some(fault_message.clone())
                        }
                        _ => None,
                    });
                let message = match lexical {
                    Some(message) => {
                        if !self.current_permits_faults() {
                            return fail(
                                8,
                                "E-Unwind",
                                format!(
                                    "`{}` does not permit `faults` and no boundary encloses the one that escalates",
                                    self.current_name()
                                ),
                            );
                        }
                        message
                    }
                    None => {
                        let ActivationKind::Boundary {
                            in_contingency: Some(message),
                            ..
                        } = self.stack.last().expect("an activation").kind.clone()
                        else {
                            return fail(10, "E-Contingency", "`escalate` outside contingency");
                        };
                        message
                    }
                };
                return self.unwind(message);
            }
            Command::Recover { body: target } => {
                // [E-Contingency]: the loop starts again with its own
                // parameters, read as operands are ([E-Var]): [F5] keeps
                // them as they were when the boundary was entered.
                let operands: Vec<Expr> = body.bodies[*target]
                    .head
                    .as_ref()
                    .expect("a loop body")
                    .parameters
                    .iter()
                    .map(|var| Expr::Var(VarRef::Local(*var), body.vars[*var].ty.clone()))
                    .collect();
                let values = self.eval_operands(&operands)?;
                let activation = self.stack.last_mut().expect("an activation");
                if !activation.scopes.iter().any(|scope| scope.body == *target) {
                    return fail(10, "E-Contingency", "`recover` names no loop that runs");
                }
                while let Some(scope) = self.stack.last_mut().expect("an activation").scopes.pop() {
                    let done = scope.body == *target;
                    self.end_scope(&scope)?;
                    if done {
                        break;
                    }
                }
                self.enter(*target, values, "E-Again")?;
                self.count("E-Contingency");
            }
        }
        Ok(None)
    }

    fn make_control_activation(
        &mut self,
        control: ControlId,
        arguments: Vec<Value>,
        entry_snapshots: Vec<Value>,
    ) -> Result<Activation, Fail> {
        if self.frames.denies(&self.program.controls[control].name) {
            return fail(0, "E-Exhaust", "control frame refused");
        }
        let scope_id = self.alloc_scope_id();
        let parameters = &self.program.controls[control].parameters;
        let borrowed = arguments
            .iter()
            .zip(parameters)
            .map(|(value, parameter)| {
                self.program
                    .contains_borrow_or_view(&parameter.ty)
                    .then(|| value.clone())
            })
            .collect();
        let mut slots = Vec::with_capacity(arguments.len());
        for (i, v) in arguments.into_iter().enumerate() {
            let tag = self.tags.new_owner(scope_id, i);
            slots.push((i, Slot::Available(v), tag));
        }
        let scope = Scope {
            id: scope_id,
            body: 0,
            pc: 0,
            slots,
            history: Vec::new(),
            kind: ScopeKind::Normal,
        };
        Ok(Activation {
            kind: ActivationKind::Control(control),
            arguments: entry_snapshots,
            borrowed,
            scopes: vec![scope],
            watches: self.watches_of(control),
        })
    }

    fn push_control(
        &mut self,
        control: ControlId,
        arguments: Vec<Value>,
        entry_snapshots: Vec<Value>,
    ) -> Result<(), Fail> {
        if self.stack.try_reserve(1).is_err() {
            return self.exhaust("no room for a control frame");
        }
        let act = self.make_control_activation(control, arguments, entry_snapshots)?;
        self.stack.push(act);
        Ok(())
    }

    /// Completes one `WaitingHost` task chosen by the host ([E-Turn], [E-AwaitHost]).
    fn complete_waiting_host(&mut self, tid: usize) -> Result<Option<End>, Fail> {
        let prev = std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready);
        let TaskState::WaitingHost {
            callee,
            arguments,
            concrete_args,
            consumed_resources,
        } = prev
        else {
            unreachable!();
        };
        // Swap `tid`'s stack in so `deref_formula`, `complete`, and `locate` see `tid`.
        // The root of a run of an extern control has none ([E-Run]).
        let extern_root = self.tasks[tid].stack.is_empty();
        self.stack = std::mem::take(&mut self.tasks[tid].stack);
        self.current_task = tid;
        if !extern_root {
            self.locate();
        }

        let subjects = self.subjects(&concrete_args);
        let operation = Watched::Control(callee);
        match self.host_completion(callee, &arguments, concrete_args, consumed_resources)? {
            Answered::Ended(end) => return Ok(Some(end)),
            Answered::Fault(message) if extern_root => {
                self.resume_run_caller(tid);
                self.step_policies(operation, Completed::Fault, &subjects)?;
                return self.receive_host_fault(message);
            }
            Answered::Fault(message) => {
                self.step_policies(operation, Completed::Fault, &subjects)?;
                self.tasks[tid].stack = std::mem::take(&mut self.stack);
                self.tasks[tid].state = TaskState::HostFault(message);
                return Ok(None);
            }
            Answered::Completed(index, payload) if extern_root => {
                self.finish_extern_root(tid, callee, &subjects, index, payload)?;
                return Ok(None);
            }
            Answered::Completed(index, payload) => {
                self.step_policies(operation, Completed::With(index), &subjects)?;
                self.complete(index, payload)?;
            }
        }
        self.tasks[tid].stack = std::mem::take(&mut self.stack);
        self.tasks[tid].state = TaskState::Ready;
        Ok(None)
    }

    /// Top-level step with cooperative task scheduling ([E-Turn]).
    fn step_scheduler(&mut self) -> Result<Option<End>, Fail> {
        if self.has_turn {
            return self.step();
        }
        let top_run_root = self.runs.last().expect("a run").root_task;
        self.turns_taken += 1;
        if !self.is_task_cancelled(top_run_root) && self.host.should_cancel_root(self.turns_taken) {
            self.tasks[top_run_root].cancelled = true;
            self.withdraw_cancelled_host_waits()?;
            if self.has_turn {
                // The withdrawal ended the run of an extern root, and its
                // caller goes on ([E-Run]).
                return Ok(None);
            }
        }

        let run_tasks = self.runs.last().expect("a run").tasks.clone();
        let mut ready = Vec::new();
        for &tid in &run_tasks {
            // [E-First]: the task is ready from the first step at which an
            // operand is complete or it is cancelled, and at that step the
            // host withdraws every operation of the form that it started.
            if let TaskState::WaitingFirst { parts } = &self.tasks[tid].state
                && (self.first_complete(parts) || self.is_task_cancelled(tid))
            {
                let TaskState::WaitingFirst { mut parts } =
                    std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
                else {
                    unreachable!();
                };
                self.withdraw_first(&mut parts, "E-First")?;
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
                    let open = matches!(self.links.get(link as usize), Some(Some(Link::Open)));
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
            self.count("E-Turn");
            if let TaskState::HostFault(message) = &self.tasks[tid].state {
                let message = message.clone();
                self.activate_task(tid);
                self.locate();
                return self.receive_host_fault(message);
            }
            if matches!(self.tasks[tid].state, TaskState::FirstReady { .. }) {
                return self.first_turn(tid);
            }
            if let TaskState::WaitingTake { place, tag, .. } = &self.tasks[tid].state {
                // [E-Take]: the task has the turn again and reads the
                // future through the borrow ([B1]).
                let (place, tag) = (place.clone(), *tag);
                self.activate_task(tid);
                self.locate();
                self.access_tag(tag, &place, Access::Read)?;
                let Value::Future(link) = self.read_place(&place)? else {
                    return fail(10, "E-Take", "`take` on a place that holds no future");
                };
                let state = self.link(link, "E-Take")?;
                let (alternative, payload) = match state.take() {
                    Some(Link::Full(value)) => {
                        *state = Some(Link::Spent);
                        (0, vec![value])
                    }
                    Some(Link::Spent) => {
                        *state = Some(Link::Spent);
                        (1, Vec::new())
                    }
                    // Nothing was given: the task is cancelled, and the
                    // link stays open for a later `give` and `take`.
                    Some(Link::Open) => {
                        *state = Some(Link::Open);
                        (2, Vec::new())
                    }
                    _ => {
                        return fail(
                            10,
                            "E-Take",
                            format!("the link {link} has no future, and one is taken from"),
                        );
                    }
                };
                self.complete(alternative, payload)?;
                return Ok(None);
            }
            if let TaskState::WaitingNext {
                set_id,
                set_var,
                prod_id,
            } = self.tasks[tid].state
            {
                self.activate_task(tid);
                self.locate();
                if self.task_sets[set_id as usize].members.is_empty() {
                    // Mark `x`'s slot moved (`◌`) and complete with `empty` ([E-Next]).
                    let (scope_id, _, _) = self.find_local_slot(set_var)?;
                    if let Some(slot_ref) = self.slot_mut(scope_id, set_var) {
                        *slot_ref = Slot::Moved;
                    }
                    let empty_idx = self.program.controls[prod_id].contract.len();
                    let with = Completed::With(empty_idx);
                    self.step_policies(Watched::Next(prod_id), with, &[])?;
                    self.complete(empty_idx, Vec::new())?;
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
                    let with = Completed::With(alternative);
                    self.step_policies(Watched::Next(prod_id), with, &[])?;
                    self.complete(alternative, payload)?;
                }
                return Ok(None);
            }
            self.activate_task(tid);
            return Ok(None);
        }

        // No task is ready: let the host complete a waiting extern async
        // operation ([E-Turn]): that of a task at an await, or one that a
        // task at `await first` waits for, by task and in written order.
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
            // [E-Rest]: no task of the run is ready and none waits for the
            // host, and the host, asked above, cancelled no root. Only a
            // promise brings a run to rest: one of its tasks waits for a
            // link, at `take` or at `await first`.
            if run_tasks.iter().any(|&tid| {
                matches!(
                    self.tasks[tid].state,
                    TaskState::WaitingTake { .. } | TaskState::WaitingFirst { .. }
                )
            }) {
                self.count("E-Rest");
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
        self.count("E-Turn");
        match operand {
            None => self.complete_waiting_host(chosen),
            Some(index) => self.complete_first_host(chosen, index),
        }
    }

    /// [E-First]: the host completes the operation of the operand `index`
    /// of the `await first` at which `tid` waits, and withdraws every
    /// other operation of the form that it started. The task is ready.
    fn complete_first_host(&mut self, tid: usize, index: usize) -> Result<Option<End>, Fail> {
        let TaskState::WaitingFirst { mut parts } =
            std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
        else {
            unreachable!();
        };
        let FirstPart::Host {
            callee,
            arguments,
            concrete_args,
            consumed_resources,
        } = std::mem::replace(
            &mut parts[index],
            FirstPart::Withdrawn {
                subjects: Vec::new(),
            },
        )
        else {
            unreachable!();
        };
        let subjects = self.subjects(&concrete_args);
        parts[index] = FirstPart::Withdrawn {
            subjects: subjects.clone(),
        };
        self.stack = std::mem::take(&mut self.tasks[tid].stack);
        self.current_task = tid;
        self.locate();
        let answered =
            self.host_completion(callee, &arguments, concrete_args, consumed_resources)?;
        self.withdraw_first(&mut parts, "E-First")?;
        let then = match answered {
            Answered::Ended(end) => return Ok(Some(end)),
            Answered::Fault(message) => {
                self.step_policies(Watched::Control(callee), Completed::Fault, &subjects)?;
                FirstThen::Fault(message)
            }
            Answered::Completed(alternative, payload) => {
                self.complete_first(&parts, Some(index), alternative, payload)?;
                FirstThen::Completed
            }
        };
        self.tasks[tid].stack = std::mem::take(&mut self.stack);
        self.tasks[tid].state = TaskState::FirstReady { parts, then };
        Ok(None)
    }

    /// [E-First]: a task whose `await first` is ready has the turn. It reads
    /// the futures of its `take` operands through their borrows once more
    /// ([B1]); then exactly one site completes: that of an operation the
    /// host completed, or else the first complete operand in written
    /// order, or else the form's own, with `cancelled`.
    fn first_turn(&mut self, tid: usize) -> Result<Option<End>, Fail> {
        let TaskState::FirstReady { parts, then } =
            std::mem::replace(&mut self.tasks[tid].state, TaskState::Ready)
        else {
            unreachable!();
        };
        self.activate_task(tid);
        self.locate();
        let mut links = Vec::with_capacity(parts.len());
        for part in &parts {
            links.push(match part {
                FirstPart::Take { place, tag, .. } => {
                    self.access_tag(*tag, place, Access::Read)?;
                    let Value::Future(link) = self.read_place(place)? else {
                        return fail(10, "E-First", "`take` on a place that holds no future");
                    };
                    Some(link)
                }
                _ => None,
            });
        }
        match then {
            FirstThen::Completed => return Ok(None),
            FirstThen::Fault(message) => return self.receive_host_fault(message),
            FirstThen::Select => {}
        }
        for (index, (part, link)) in parts.iter().zip(links).enumerate() {
            match part {
                FirstPart::Take { .. } => {
                    let link = link.expect("a `take` reads its link");
                    let state = self.link(link, "E-First")?;
                    let taken = match state.take() {
                        Some(Link::Full(value)) => {
                            *state = Some(Link::Spent);
                            Some((0, vec![value]))
                        }
                        Some(Link::Spent) => {
                            *state = Some(Link::Spent);
                            Some((1, Vec::new()))
                        }
                        Some(Link::Open) => {
                            *state = Some(Link::Open);
                            None
                        }
                        _ => {
                            return fail(
                                10,
                                "E-First",
                                format!("the link {link} has no future, and one is taken from"),
                            );
                        }
                    };
                    if let Some((alternative, payload)) = taken {
                        self.complete_first(&parts, Some(index), alternative, payload)?;
                        return Ok(None);
                    }
                }
                FirstPart::Next {
                    set_id,
                    set_var,
                    prod_id,
                } => {
                    let set = *set_id as usize;
                    if self.task_sets[set].members.is_empty() {
                        // The slot of the set becomes `◌` ([E-Next]).
                        let (scope_id, _, _) = self.find_local_slot(*set_var)?;
                        if let Some(slot_ref) = self.slot_mut(scope_id, *set_var) {
                            *slot_ref = Slot::Moved;
                        }
                        let empty_idx = self.program.controls[*prod_id].contract.len();
                        self.complete_first(&parts, Some(index), empty_idx, Vec::new())?;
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
                        self.complete_first(&parts, Some(index), alternative, payload)?;
                        return Ok(None);
                    }
                }
                FirstPart::Host { .. } | FirstPart::Withdrawn { .. } => {}
            }
        }
        if !self.is_task_cancelled(tid) {
            return fail(
                10,
                "E-First",
                "`await first` has the turn, no operand is complete and the task is not cancelled",
            );
        }
        self.complete_first(&parts, None, 0, Vec::new())?;
        Ok(None)
    }

    /// Wraps top-level entry arguments that have borrow or view types in
    /// synthetic `ScopeId = 0` owner slots + live `Value::Ref` borrows.
    fn wrap_entry_arg(&mut self, value: Value, ty: &Type) -> Result<Value, Fail> {
        match ty {
            Type::Ref(mode, _) => {
                let slot_idx = self.entry_slots.len();
                let owner_tag = self.tags.new_owner(0, slot_idx);
                self.entry_slots
                    .push((slot_idx, Slot::Available(value), owner_tag));
                let place = RuntimePlace::root(0, slot_idx);
                let tag = self.create_borrow_tag(owner_tag, place.clone(), *mode)?;
                Ok(Value::Ref {
                    mode: *mode,
                    place,
                    tag,
                })
            }
            Type::Struct(sid, _) if self.program.structs[*sid].is_view => {
                let Value::Struct { ty, name, fields } = value else {
                    return Ok(value);
                };
                let fdefs: Vec<Type> = self.program.structs[*sid]
                    .fields
                    .iter()
                    .map(|f| f.ty.clone())
                    .collect();
                let mut wrapped = Vec::with_capacity(fields.len());
                for (fval, fty) in fields.into_iter().zip(&fdefs) {
                    wrapped.push(self.wrap_entry_arg(fval, fty)?);
                }
                Ok(Value::Struct {
                    ty,
                    name,
                    fields: wrapped,
                })
            }
            _ => Ok(value),
        }
    }
}

fn update_nested(
    current: &mut Value,
    steps: &[RuntimeStep],
    new_val: Value,
) -> Result<Value, Fail> {
    let (first, rest) = steps.split_first().expect("non-empty steps");
    match first {
        RuntimeStep::Field(fidx) => {
            let Value::Struct { fields, .. } = current else {
                return fail(10, "E-Assign", "field assignment on non-struct");
            };
            if rest.is_empty() {
                Ok(std::mem::replace(&mut fields[*fidx], new_val))
            } else {
                update_nested(&mut fields[*fidx], rest, new_val)
            }
        }
        RuntimeStep::Index(idx) => {
            let Value::Vector(items) = current else {
                return fail(10, "E-Assign", "index assignment on non-vector");
            };
            let len = items.len();
            let Some(elem) = items.get_mut(*idx) else {
                return fail(
                    7,
                    "E-Index",
                    format!("index {idx} is out of bounds for length {len}"),
                );
            };
            if rest.is_empty() {
                Ok(std::mem::replace(elem, new_val))
            } else {
                update_nested(elem, rest, new_val)
            }
        }
        RuntimeStep::VariantField(cidx, fidx) => {
            let Value::Variant {
                constructor,
                fields,
                ..
            } = current
            else {
                return fail(10, "E-Assign", "variant field assignment on non-variant");
            };
            if *constructor != *cidx || *fidx >= fields.len() {
                return fail(4, "B1", "variant constructor changed under borrow");
            }
            if rest.is_empty() {
                Ok(std::mem::replace(&mut fields[*fidx], new_val))
            } else {
                update_nested(&mut fields[*fidx], rest, new_val)
            }
        }
        RuntimeStep::MapValue(key) => {
            let Value::Map(entries) = current else {
                return fail(10, "E-Assign", "map value assignment on non-map");
            };
            let Some(val) = entries.get_mut(key) else {
                return fail(4, "B1", "map key removed under borrow");
            };
            if rest.is_empty() {
                Ok(std::mem::replace(val, new_val))
            } else {
                update_nested(val, rest, new_val)
            }
        }
        RuntimeStep::MapKey(_) => fail(4, "B1", "cannot assign through a map key borrow"),
        RuntimeStep::Range(_, _) => fail(4, "B1", "cannot assign through a slice"),
        // A cell is the value it holds ([E-Cell]).
        RuntimeStep::Contents => {
            if rest.is_empty() {
                Ok(std::mem::replace(current, new_val))
            } else {
                update_nested(current, rest, new_val)
            }
        }
    }
}

/// Whether `formula`, over the parameters of a signature and the fields of one
/// alternative, holds for `arguments` and `payload` ([E-Formula]).
pub fn signature_holds(
    program: &Program,
    config: &Config,
    formula: &Expr,
    arguments: &[Value],
    payload: &[Value],
) -> bool {
    let env = SignatureEnv {
        parameters: arguments,
        old_parameters: arguments,
        fields: payload,
    };
    let frames = StorageRequests::new(config);
    let evaluator = Evaluator {
        program,
        config,
        frames: &frames,
    };
    evaluator.holds(formula, &env).unwrap_or(false)
}

/// Runs the control `entry` on `arguments` until the execution ends, is
/// stuck, or the fuel runs out.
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
    let frames = StorageRequests::new(config);
    let mut machine = Machine {
        frames: &frames,
        program,
        config,
        host,
        entry_slots: Vec::new(),
        tags: TagTable::new(),
        next_scope_id: 1,
        stack: Vec::new(),
        tasks: vec![Task {
            stack: Vec::new(),
            state: TaskState::Ready,
            member_of: None,
            cancelled: false,
            parent_allowances: Vec::new(),
            watches: Vec::new(),
        }],
        task_sets: Vec::new(),
        links: Vec::new(),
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
        steps: 0,
        rules: BTreeMap::new(),
        answers: HashMap::new(),
        resources: BTreeMap::new(),
        policed: program.has_policies_in_force(),
        location: (String::new(), 0),
    };
    let refuse = |detail: String| Run {
        end: End::NotAnExecution(detail),
        trace: Vec::new(),
        steps: 0,
        links: 0,
        left: Vec::new(),
        rules: BTreeMap::new(),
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
    if let Some(found) = entry_link_end(program, control) {
        return refuse(found);
    }
    let typed = arguments.len() == control.parameters.len()
        && arguments
            .iter()
            .zip(&control.parameters)
            .all(|(value, parameter)| config.fits_in_program(program, value, &parameter.ty));
    if !typed {
        return refuse(format!(
            "({}) are not arguments of `{entry}`",
            list(&arguments)
        ));
    }
    if let Some(precondition) = &control.precondition {
        let env = SignatureEnv {
            parameters: &arguments,
            old_parameters: &arguments,
            fields: &[],
        };
        match machine.evaluator().holds(precondition, &env) {
            Ok(true) => {}
            _ => return refuse(format!("the precondition of `{entry}` is false")),
        }
    }
    // Any resource passed as an initial argument to `entry` starts open.
    for arg in &arguments {
        let mut res = Vec::new();
        collect_resources(arg, &mut res);
        for (rid, handle_id) in res {
            machine
                .resources
                .insert((rid, handle_id), Record::open(program, rid));
        }
    }
    let entry_snapshots = arguments.clone();
    let mut wrapped_args = Vec::with_capacity(arguments.len());
    for (arg, param) in arguments.into_iter().zip(&control.parameters) {
        match machine.wrap_entry_arg(arg, &param.ty) {
            Ok(v) => wrapped_args.push(v),
            Err(stuck) => {
                return Run {
                    end: End::Stuck(Stuck {
                        state: stuck.state,
                        clause: stuck.clause,
                        control: entry.to_string(),
                        line: 0,
                        detail: stuck.detail,
                    }),
                    trace: machine.trace,
                    steps: machine.steps,
                    links: 0,
                    left: Vec::new(),
                    rules: machine.rules,
                };
            }
        }
    }
    let entry_frame = machine.push_control(id, wrapped_args, entry_snapshots);
    let end = if entry_frame.is_err() {
        if frames.refused() {
            machine.count("E-Exhaust");
        }
        End::Exhausted
    } else {
        loop {
            if machine.steps >= config.fuel {
                break End::OutOfFuel;
            }
            machine.steps += 1;
            match machine.step_scheduler() {
                Ok(None) => {}
                Ok(Some(end)) => break end,
                Err(_) if frames.refused() => {
                    machine.count("E-Exhaust");
                    break End::Exhausted;
                }
                Err(_) if machine.exhausted => break End::Exhausted,
                Err(stuck) => {
                    break End::Stuck(Stuck {
                        state: stuck.state,
                        clause: stuck.clause,
                        control: machine.location.0.clone(),
                        line: machine.location.1,
                        detail: stuck.detail,
                    });
                }
            }
        }
    };
    let left = machine
        .entry_slots
        .iter()
        .map(|(_, slot, _)| match slot {
            Slot::Available(value) => Some(value.clone()),
            Slot::Moved => None,
        })
        .collect();
    Run {
        end,
        trace: machine.trace,
        steps: machine.steps,
        links: machine.links.iter().flatten().count(),
        left,
        rules: machine.rules,
    }
}

/// Why no execution starts with `control`, where a type in its signature
/// holds a promise or a future (core, section 8, [W17]): an end that the
/// execution was handed, or handed back, would have its other end outside
/// it.
pub(crate) fn entry_link_end(program: &Program, control: &Control) -> Option<String> {
    let parameters = control
        .parameters
        .iter()
        .map(|parameter| ("parameter", parameter));
    let payloads = control
        .contract
        .iter()
        .flat_map(|alternative| alternative.fields.iter())
        .map(|field| ("payload field", field));
    let (what, found) = parameters
        .chain(payloads)
        .find(|(_, field)| program.link_end_occurs(&field.ty))?;
    Some(format!(
        "the {what} `{}` of `{}` has the type `{}`, which holds a promise or a future: no execution starts with such a control ([W17])",
        found.name, control.name, found.ty
    ))
}

/// The semantics runs the closed program (section 4.3 of the core), in
/// which no body calls a callable parameter ([`crate::closing`]).
fn closed_away() -> ! {
    unreachable!("a run is of the closed program")
}

/// The site of an `await first` that the completion of the operand
/// `operand` with `alternative` selects ([E-First]): its own, but where a
/// host operation completes with `cancelled`, which its site does not
/// list ([W18]): that is the form's own `cancelled`, as it is at a single
/// await of the operation (RO27). `None` is the form's own site.
pub(crate) fn first_site(
    program: &Program,
    operands: &[FirstOperand],
    operand: Option<usize>,
    alternative: usize,
) -> (Option<usize>, usize) {
    match operand {
        // `resolve` refuses `cancelled` among the arms of an operation of
        // the host ([W18]), so its site never lists it; a member's own
        // `cancelled`, which a `next` may list, is no completion of the
        // host and selects as its other alternatives do.
        Some(index)
            if matches!(operands[index].op_kind, Operation::AwaitControl(_))
                && operands[index].op_kind.contract(program)[alternative].name == "cancelled" =>
        {
            (None, 0)
        }
        other => (other, alternative),
    }
}
