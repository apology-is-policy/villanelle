//! The core language as it is written: the syntax tree of the core text form
//! and its printer.
//!
//! This is the grammar of section 3 of `docs/v2/core.md`, covering slices 1
//! and 2. Names are still text here; `resolve` turns the tree into the typed
//! core.

use crate::int::Int;
use crate::typed::{BorrowMode, Choice, Kind, Type};
use std::fmt::Write;

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub declarations: Vec<Declaration>,
}

#[derive(Clone, Debug)]
pub enum Declaration {
    Struct(StructDecl),
    Variant(VariantDecl),
    Outcome(OutcomeDecl),
    Resource(ResourceDecl),
    Boundary(BoundaryDecl),
    Function(Function),
    Control(Control),
    Policy(PolicyDecl),
    Require(RequireDecl),
    Behavior(BehaviorDecl),
}

impl Declaration {
    /// The name that it declares, or the control that a requirement or a
    /// behavior is of.
    pub fn name(&self) -> &str {
        match self {
            Declaration::Struct(declared) => &declared.name,
            Declaration::Variant(declared) => &declared.name,
            Declaration::Outcome(declared) => &declared.name,
            Declaration::Resource(declared) => &declared.name,
            Declaration::Boundary(declared) => &declared.name,
            Declaration::Function(declared) => &declared.name,
            Declaration::Control(declared) => &declared.name,
            Declaration::Policy(declared) => &declared.name,
            Declaration::Require(require) => &require.control,
            Declaration::Behavior(behavior) => &behavior.control,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: String,
    pub ty: Type,
    /// Borrow origin parameter names (`∈ y₁, y₂`, `[T4]`, `[W9]`), non-empty only
    /// on borrowed/view payload fields of control contracts.
    pub origins: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct StructDecl {
    pub name: String,
    pub public: bool,
    pub is_copy: bool,
    pub is_view: bool,
    pub fields: Vec<Parameter>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct VariantConstructor {
    pub name: String,
    pub fields: Vec<Parameter>,
}

#[derive(Clone, Debug)]
pub struct VariantDecl {
    pub name: String,
    pub public: bool,
    pub is_copy: bool,
    pub constructors: Vec<VariantConstructor>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct OutcomeDecl {
    pub name: String,
    pub public: bool,
    pub alternatives: Vec<Alternative>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct ResourceDecl {
    pub name: String,
    pub on_fault_release: bool,
    /// `must`, but for the resource that stands for a type parameter whose
    /// bound names a kind ([T1a]). No program writes one, and it is only
    /// checked.
    pub kind: Kind,
    /// The policies that each resource of the type keeps ([W21]).
    pub keeps: Vec<String>,
    pub line: u32,
}

/// `policy p {…}`, or `policy p(x : R) {…}` with a subject ([W19], [W21]).
#[derive(Clone, Debug)]
pub struct PolicyDecl {
    pub name: String,
    pub public: bool,
    /// The name of the subject and its resource type.
    pub subject: Option<(String, String)>,
    /// The states, the first one first.
    pub states: Vec<PolicyState>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct PolicyState {
    pub name: String,
    pub lines: Vec<PolicyLine>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct PolicyLine {
    pub rule: PolicyRule,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub enum PolicyRule {
    /// `v → ⊥`: the operation may neither begin nor complete.
    Forbidden(PolicyEvent),
    /// `v ▸ a → q │ …`: where each alternative leads.
    Steps(PolicyEvent, Vec<PolicyStep>),
    /// `uses ε → ⊥`.
    Effect(String),
    /// `■ → ⊥`, or `■ a → ⊥`.
    Exit(Option<String>),
}

/// The operation of a line: `f`, or `f([y :] x)` in a policy with a subject.
#[derive(Clone, Debug)]
pub struct PolicyEvent {
    pub operation: String,
    pub subject: Option<PolicySubject>,
}

/// `(x)` or `(y : x)`: the subject, and the parameter that it is given in.
#[derive(Clone, Debug)]
pub struct PolicySubject {
    pub parameter: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct PolicyStep {
    /// An alternative of the operation, or `fault`, which is no name.
    pub alternative: String,
    /// The state that follows; `None` is `⊥`.
    pub target: Option<String>,
}

/// `require f satisfies p̄` ([W20]).
#[derive(Clone, Debug)]
pub struct RequireDecl {
    pub control: String,
    pub policies: Vec<String>,
    pub line: u32,
}

/// `behavior f {…}` ([W22]): all that the thread of `f` may do.
#[derive(Clone, Debug)]
pub struct BehaviorDecl {
    pub control: String,
    /// The states, the first one first.
    pub states: Vec<BehaviorState>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct BehaviorState {
    pub name: String,
    pub lines: Vec<BehaviorLine>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct BehaviorLine {
    pub rule: BehaviorRule,
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BehaviorRule {
    /// `f ▸ a → q │ …`: an operation of the host, or `emit`.
    Operation(String, Vec<BehaviorStep>),
    /// `next f ▸ a → q │ …`: an `await next(x)` on a set of members of `f`.
    Next(String, Vec<BehaviorStep>),
    /// `spawn f → q`.
    Spawn(String, String),
    /// `cancel f → q`.
    Cancel(String, String),
    /// `■ a`.
    Exit(String),
}

/// A way in which an operation may complete, and the state that follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BehaviorStep {
    /// An alternative of the operation, or `fault`, which is no name.
    pub alternative: String,
    pub target: String,
}

#[derive(Clone, Debug)]
pub struct BoundaryDecl {
    pub is_async: bool,
    pub name: String,
    pub parameters: Vec<Parameter>,
    /// The parameters that are marked `~` ([W4], [E-Supervise]).
    pub mutable: Vec<String>,
    pub retains: Vec<String>,
    pub body: Vec<Statement>,
    pub message: String,
    pub contingency: Vec<Statement>,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub precondition: Option<Expr>,
    pub result: Type,
    pub body: Expr,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Alternative {
    pub name: String,
    pub fields: Vec<Parameter>,
    pub condition: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct Control {
    pub name: String,
    pub public: bool,
    pub external: bool,
    pub is_async: bool,
    pub contingent: bool,
    pub faults: bool,
    pub parameters: Vec<Parameter>,
    pub precondition: Option<Expr>,
    pub contract: Vec<Alternative>,
    pub uses: Vec<String>,
    pub body: Vec<Statement>,
    pub line: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CallMode {
    #[default]
    Sync,
    Await,
    AwaitNext,
    Run,
}

#[derive(Clone, Debug)]
pub struct Statement {
    pub selector: Selector,
    pub command: Command,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub enum Selector {
    Top,
    Atom(String, String),
    Not(Box<Selector>),
    And(Box<Selector>, Box<Selector>),
    Or(Box<Selector>, Box<Selector>),
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub alternative: String,
    pub names: Vec<String>,
}

/// An operand `dⱼ : ωⱼ(ōⱼ) ▸ āⱼ` of `await first` ([W18]), whose
/// operation is awaited and written without `await`: `mode` is
/// `CallMode::Await` for an `extern async control` and for `take`, and
/// `CallMode::AwaitNext` for `next(x)`, whose set `x` is `operation`.
#[derive(Clone, Debug)]
pub struct FirstOperand {
    pub site: String,
    pub mode: CallMode,
    pub operation: String,
    pub arguments: Vec<Expr>,
    pub arms: Vec<Arm>,
}

#[derive(Clone, Debug)]
pub struct LoopParameter {
    pub mutable: bool,
    pub name: String,
    pub ty: Type,
    pub initial: Expr,
}

/// A place `p ::= x | p.x | p[e]`.
#[derive(Clone, Debug)]
pub struct Place {
    pub root: String,
    pub steps: Vec<PlaceStep>,
}

#[derive(Clone, Debug)]
pub enum PlaceStep {
    Field(String),
    Index(Expr),
}

#[derive(Clone, Debug)]
pub enum Command {
    Bind {
        mutable: bool,
        name: String,
        ty: Option<Type>,
        value: Expr,
    },
    /// `S {x̄} := e` ([E-Unpack]).
    Unpack {
        struct_name: String,
        names: Vec<String>,
        value: Expr,
    },
    /// `[~]x [: τ] := capture [await | run] ω(ō)` ([E-Capture]).
    Capture {
        mutable: bool,
        name: String,
        ty: Option<Type>,
        mode: CallMode,
        operation: String,
        arguments: Vec<Expr>,
    },
    Assign {
        name: String,
        value: Expr,
    },
    /// `p ← e` where `p` has field or index steps ([E-Assign]).
    AssignPlace {
        target: Place,
        value: Expr,
    },
    Oblige(Expr),
    Test {
        site: String,
        condition: Expr,
    },
    Decide {
        site: String,
        mode: CallMode,
        operation: String,
        arguments: Vec<Expr>,
        arms: Vec<Arm>,
    },
    /// `d : Δ await first {F₁ … Fₙ} ▸ cancelled {}` ([E-First], [W18]):
    /// `arms` are those of the form's own site.
    First {
        site: String,
        operands: Vec<FirstOperand>,
        arms: Vec<Arm>,
    },
    Loop {
        site: String,
        name: String,
        parameters: Vec<LoopParameter>,
        invariant: Option<Expr>,
        body: Vec<Statement>,
        arms: Vec<Arm>,
    },
    /// `d : boundary {B₁} contingency [x̄] [(m : string)] {B₂}` ([E-Boundary]).
    Boundary {
        site: String,
        body: Vec<Statement>,
        captures: Vec<String>,
        message: Option<String>,
        contingency: Vec<Statement>,
    },
    /// `supervise b(ō)` ([E-Supervise]).
    Supervise {
        boundary: String,
        arguments: Vec<Expr>,
    },
    /// `spawn f(ō) into x` ([E-Spawn]).
    Spawn {
        control: String,
        arguments: Vec<Expr>,
        set: String,
    },
    /// `cancel x` ([E-Cancel]).
    Cancel {
        set: String,
    },
    Again {
        name: String,
        arguments: Vec<Expr>,
    },
    Leave {
        alternative: String,
        payload: Vec<Expr>,
    },
    Exit {
        alternative: String,
        payload: Vec<Expr>,
    },
    /// `fault e` or `assume ⊥ "reason"` ([E-Fault], [F4]).
    Fault {
        message: Expr,
        assumed: bool,
    },
    Impossible,
    Terminate(Option<Expr>),
    Escalate,
    Recover {
        loop_name: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    /// `+%`, `-%`, `*%`: the result modulo the number of values of the type
    /// ([E-Arith], [A11]).
    WrapAdd,
    WrapSubtract,
    WrapMultiply,
    /// `+|`, `-|`, `*|`: the result, or the bound of the type that it passes
    /// ([E-Arith], [A11]).
    SatAdd,
    SatSubtract,
    SatMultiply,
}

impl Binary {
    /// Loosest first, as section 4.3 of the surface document orders them.
    pub fn level(self) -> u8 {
        match self {
            Binary::Or => 1,
            Binary::And => 2,
            Binary::Equal
            | Binary::NotEqual
            | Binary::Less
            | Binary::LessEqual
            | Binary::Greater
            | Binary::GreaterEqual => 3,
            Binary::Add
            | Binary::Subtract
            | Binary::WrapAdd
            | Binary::WrapSubtract
            | Binary::SatAdd
            | Binary::SatSubtract => 4,
            Binary::Multiply
            | Binary::Divide
            | Binary::Remainder
            | Binary::WrapMultiply
            | Binary::SatMultiply => 5,
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Binary::Or => "∨",
            Binary::And => "∧",
            Binary::Equal => "=",
            Binary::NotEqual => "≠",
            Binary::Less => "<",
            Binary::LessEqual => "≤",
            Binary::Greater => ">",
            Binary::GreaterEqual => "≥",
            Binary::Add => "+",
            Binary::Subtract => "-",
            Binary::Multiply => "*",
            Binary::Divide => "÷",
            Binary::Remainder => "mod",
            Binary::WrapAdd => "+%",
            Binary::WrapSubtract => "-%",
            Binary::WrapMultiply => "*%",
            Binary::SatAdd => "+|",
            Binary::SatSubtract => "-|",
            Binary::SatMultiply => "*|",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Expr {
    Integer(Int),
    /// A float literal as written: digits with a decimal point, an
    /// exponent or both ([E-Float]). Its type, and so its value, come from
    /// its place ([C1]).
    Float(String),
    Boolean(bool),
    String(String),
    Name(String),
    /// `old(name)` in a contract postcondition ([W7]).
    Old(String),
    /// `▾e` move mark ([U11], [G7a]).
    Move(Box<Expr>),
    /// `&p` or `&~p` borrow operand ([E-Borrow], [U11]).
    Borrow(BorrowMode, Box<Expr>),
    /// `e.field` ([E-Field]).
    Field(Box<Expr>, String),
    /// `p[index]` ([E-Index]).
    Index(Box<Expr>, Box<Expr>),
    /// `p[from..to]`, the range of a slice, which only a shared borrow
    /// takes: `&p[from..to]` ([E-Slice], [C1]).
    Slice(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `S {ē}` ([E-Build]).
    Struct(String, Vec<Expr>),
    /// `V.c {ē}` ([E-Build]).
    Variant(String, String, Vec<Expr>),
    /// `[ē]` ([E-Build]).
    Vector(Vec<Expr>),
    /// `∅` ([E-Build]).
    EmptyMap,
    /// `len(p)` ([A3]).
    Len(Box<Expr>),
    /// `clone(p)` ([E-Build]).
    Clone(Box<Expr>),
    /// `box(e)` ([E-Box]).
    Box(Box<Expr>),
    Unary(Unary, Box<Expr>),
    Binary(Binary, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// `tasks⟨f⟩()` empty task set constructor ([W11]).
    TasksEmpty(String),
    /// `count(x)` member count of a task set ([W11], [TK1]).
    Count(String),
    /// `? e₁ → e₂ │ e₃`: the value of `e₂` where `e₁` is true and of `e₃`
    /// where it is false; only that branch is evaluated ([E-Cond]). With
    /// `‽`, both branches are evaluated and then one is chosen ([E-Select]).
    Cond(Choice, Box<Expr>, Box<Expr>, Box<Expr>),
    /// `x̄ ↦ e`: a lambda, written only as the operand for a callable
    /// parameter ([W15]).
    Lambda(Vec<String>, Box<Expr>),
}

// Printing. The output is the glyph form, and reading it back gives the same
// tree.

const CONDITIONAL_LEVEL: u8 = 0;
const UNARY_LEVEL: u8 = 6;
const POSTFIX_LEVEL: u8 = 7;

fn expr_level(expr: &Expr) -> u8 {
    match expr {
        Expr::Binary(operator, _, _) => operator.level(),
        Expr::Unary(_, _) | Expr::Move(_) | Expr::Borrow(_, _) => UNARY_LEVEL,
        Expr::Integer(value) if value.is_negative() => UNARY_LEVEL,
        Expr::Field(_, _) | Expr::Index(_, _) | Expr::Slice(_, _, _) => POSTFIX_LEVEL,
        Expr::Cond(_, _, _, _) | Expr::Lambda(_, _) => CONDITIONAL_LEVEL,
        _ => 8,
    }
}

pub fn escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

/// The four methods with a bare expression spelling that can
/// refer to a declared function or a callable parameter instead.
#[derive(Clone, Copy, Default)]
pub(crate) struct LocalCalls {
    pub(crate) len: bool,
    pub(crate) clone: bool,
    pub(crate) count: bool,
    pub(crate) trim: bool,
}

impl LocalCalls {
    pub(crate) fn hide(&mut self, name: &str) {
        match name {
            "len" => self.len = true,
            "clone" => self.clone = true,
            "count" => self.count = true,
            "trim" => self.trim = true,
            _ => {}
        }
    }

    pub(crate) fn with_parameters(mut self, parameters: &[Parameter]) -> Self {
        for p in parameters {
            if matches!(p.ty, Type::Callable(_)) {
                self.hide(&p.name);
            }
        }
        self
    }
}

/// Keep a method distinct until name resolution. The leading
/// dot cannot start a declared name.
pub(crate) const TRIM_METHOD: &str = ".trim";

#[derive(Default)]
struct CoreText {
    text: String,
    calls: LocalCalls,
}

impl CoreText {
    fn push(&mut self, c: char) {
        self.text.push(c);
    }

    fn push_str(&mut self, s: &str) {
        self.text.push_str(s);
    }
}

impl std::fmt::Write for CoreText {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.text.write_str(s)
    }
}

fn print_place(out: &mut CoreText, place: &Place) {
    out.push_str(&place.root);
    for step in &place.steps {
        match step {
            PlaceStep::Field(field) => {
                out.push('.');
                out.push_str(field);
            }
            PlaceStep::Index(idx) => {
                out.push('[');
                print_expr(out, idx, 0);
                out.push(']');
            }
        }
    }
}

fn print_expr(out: &mut CoreText, expr: &Expr, minimum: u8) {
    let level = expr_level(expr);
    if level < minimum {
        out.push('(');
    }
    match expr {
        Expr::Integer(value) => {
            let _ = write!(out, "{value}");
        }
        Expr::Float(text) => out.push_str(text),
        Expr::Boolean(value) => {
            let _ = write!(out, "{value}");
        }
        Expr::String(value) => {
            let _ = write!(out, "\"{}\"", escape_string(value));
        }
        Expr::Name(name) => out.push_str(name),
        Expr::Old(name) => {
            let _ = write!(out, "old({name})");
        }
        Expr::Move(inner) => {
            out.push('▾');
            print_expr(out, inner, UNARY_LEVEL);
        }
        Expr::Borrow(mode, inner) => {
            out.push_str(match mode {
                BorrowMode::Shared => "&",
                BorrowMode::Exclusive => "&~",
            });
            print_expr(out, inner, UNARY_LEVEL);
        }
        Expr::Field(base, field) => {
            print_expr(out, base, POSTFIX_LEVEL);
            out.push('.');
            out.push_str(field);
        }
        Expr::Index(base, index) => {
            print_expr(out, base, POSTFIX_LEVEL);
            out.push('[');
            print_expr(out, index, 0);
            out.push(']');
        }
        Expr::Slice(base, from, to) => {
            print_expr(out, base, POSTFIX_LEVEL);
            out.push('[');
            print_expr(out, from, 0);
            out.push_str("..");
            print_expr(out, to, 0);
            out.push(']');
        }
        Expr::Struct(name, fields) => {
            let _ = write!(out, "{name} {{");
            print_list(out, fields);
            out.push('}');
        }
        Expr::Variant(ty_name, ctor_name, fields) => {
            let _ = write!(out, "{ty_name}.{ctor_name} {{");
            print_list(out, fields);
            out.push('}');
        }
        Expr::Vector(items) => {
            out.push('[');
            print_list(out, items);
            out.push(']');
        }
        Expr::EmptyMap => out.push('∅'),
        Expr::Len(place) if out.calls.len => {
            print_expr(out, place, POSTFIX_LEVEL);
            out.push_str(".len()");
        }
        Expr::Len(place) => {
            out.push_str("len(");
            print_expr(out, place, 0);
            out.push(')');
        }
        Expr::Clone(place) if out.calls.clone => {
            print_expr(out, place, POSTFIX_LEVEL);
            out.push_str(".clone()");
        }
        Expr::Clone(place) => {
            out.push_str("clone(");
            print_expr(out, place, 0);
            out.push(')');
        }
        Expr::Box(inner) => {
            out.push_str("box(");
            print_expr(out, inner, 0);
            out.push(')');
        }
        Expr::Unary(operator, operand) => {
            out.push_str(match operator {
                Unary::Negate => "-",
                Unary::Not => "¬",
            });
            print_expr(out, operand, UNARY_LEVEL);
        }
        Expr::Binary(operator, left, right) => {
            // Comparisons do not associate, so both sides bind tighter. The
            // other operators associate to the left.
            let left_minimum = if level == 3 { level + 1 } else { level };
            print_expr(out, left, left_minimum);
            let _ = write!(out, " {} ", operator.glyph());
            print_expr(out, right, level + 1);
        }
        Expr::Call(name, arguments) if name == TRIM_METHOD && arguments.len() == 1 => {
            print_expr(out, &arguments[0], POSTFIX_LEVEL);
            out.push_str(".trim()");
        }
        Expr::Call(name, arguments) => {
            out.push_str(name);
            out.push('(');
            print_list(out, arguments);
            out.push(')');
        }
        Expr::TasksEmpty(producer) => {
            let _ = write!(out, "tasks⟨{producer}⟩()");
        }
        Expr::Count(set) if out.calls.count => {
            let _ = write!(out, "{set}.count()");
        }
        Expr::Count(set) => {
            let _ = write!(out, "count({set})");
        }
        // The condition and the first branch are written above the level of
        // a conditional, so that a conditional within them is bracketed; the
        // second branch may be one, which chains.
        Expr::Cond(choice, condition, chosen, other) => {
            out.push_str(match choice {
                Choice::Branch => "? ",
                Choice::Select => "‽ ",
            });
            print_expr(out, condition, 1);
            out.push_str(" → ");
            print_expr(out, chosen, 1);
            out.push_str(" │ ");
            print_expr(out, other, CONDITIONAL_LEVEL);
        }
        Expr::Lambda(parameters, body) => {
            if let [one] = parameters.as_slice() {
                out.push_str(one);
            } else {
                out.push('(');
                out.push_str(&parameters.join(", "));
                out.push(')');
            }
            out.push_str(" ↦ ");
            print_expr(out, body, CONDITIONAL_LEVEL);
        }
    }
    if level < minimum {
        out.push(')');
    }
}

impl std::fmt::Display for Expr {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = CoreText::default();
        print_expr(&mut s, self, 0);
        formatter.write_str(&s.text)
    }
}

fn print_list(out: &mut CoreText, items: &[Expr]) {
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        print_expr(out, item, 0);
    }
}

fn selector_level(selector: &Selector) -> u8 {
    match selector {
        Selector::Or(_, _) => 1,
        Selector::And(_, _) => 2,
        Selector::Not(_) => 3,
        Selector::Top | Selector::Atom(_, _) => 4,
    }
}

fn print_selector(out: &mut CoreText, selector: &Selector, minimum: u8) {
    let level = selector_level(selector);
    if level < minimum {
        out.push('(');
    }
    match selector {
        Selector::Top => out.push('⊤'),
        Selector::Atom(site, alternative) => {
            let _ = write!(out, "{site}.{alternative}");
        }
        Selector::Not(inner) => {
            out.push('¬');
            print_selector(out, inner, 3);
        }
        Selector::And(left, right) => {
            print_selector(out, left, 2);
            out.push_str(" ∧ ");
            print_selector(out, right, 3);
        }
        Selector::Or(left, right) => {
            print_selector(out, left, 1);
            out.push_str(" ∨ ");
            print_selector(out, right, 2);
        }
    }
    if level < minimum {
        out.push(')');
    }
}

fn print_parameters(out: &mut CoreText, parameters: &[Parameter]) {
    for (index, parameter) in parameters.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{} : {}", parameter.name, parameter.ty);
        if !parameter.origins.is_empty() {
            let _ = write!(out, " ∈ {}", parameter.origins.join(", "));
        }
    }
}

fn print_arms(out: &mut CoreText, arms: &[Arm]) {
    for (index, arm) in arms.iter().enumerate() {
        out.push_str(if index == 0 { " ▸ " } else { " │ " });
        let _ = write!(out, "{} {{{}}}", arm.alternative, arm.names.join(", "));
    }
}

fn print_payload(out: &mut CoreText, payload: &[Expr]) {
    out.push_str(" {");
    print_list(out, payload);
    out.push('}');
}

fn print_statements(out: &mut CoreText, statements: &[Statement], indent: usize) {
    for statement in statements {
        let pad = " ".repeat(indent);
        out.push_str(&pad);
        print_selector(out, &statement.selector, 0);
        out.push_str(" ▷ ");
        match &statement.command {
            Command::Bind {
                mutable,
                name,
                ty,
                value,
            } => {
                if *mutable {
                    out.push('~');
                }
                out.push_str(name);
                if let Some(ty) = ty {
                    let _ = write!(out, " : {ty}");
                }
                out.push_str(" := ");
                print_expr(out, value, 0);
            }
            Command::Unpack {
                struct_name,
                names,
                value,
            } => {
                let _ = write!(out, "{struct_name} {{{}}} := ", names.join(", "));
                print_expr(out, value, 0);
            }
            Command::Capture {
                mutable,
                name,
                ty,
                mode,
                operation,
                arguments,
            } => {
                if *mutable {
                    out.push('~');
                }
                out.push_str(name);
                if let Some(ty) = ty {
                    let _ = write!(out, " : {ty}");
                }
                out.push_str(" := capture ");
                match mode {
                    CallMode::Sync => {}
                    CallMode::Await => out.push_str("await "),
                    CallMode::AwaitNext => out.push_str("await next "),
                    CallMode::Run => out.push_str("run "),
                }
                let _ = write!(out, "{operation}(");
                print_list(out, arguments);
                out.push(')');
            }
            Command::Assign { name, value } => {
                let _ = write!(out, "{name} ← ");
                print_expr(out, value, 0);
            }
            Command::AssignPlace { target, value } => {
                print_place(out, target);
                out.push_str(" ← ");
                print_expr(out, value, 0);
            }
            Command::Oblige(formula) => {
                out.push_str("⊢ ");
                print_expr(out, formula, 0);
            }
            Command::Test { site, condition } => {
                let _ = write!(out, "{site} : ? ");
                print_expr(out, condition, 0);
            }
            Command::Decide {
                site,
                mode,
                operation,
                arguments,
                arms,
            } => {
                let _ = write!(out, "{site} : Δ ");
                match mode {
                    CallMode::Sync => {
                        let _ = write!(out, "{operation}(");
                        print_list(out, arguments);
                        out.push(')');
                    }
                    CallMode::Await => {
                        let _ = write!(out, "await {operation}(");
                        print_list(out, arguments);
                        out.push(')');
                    }
                    CallMode::AwaitNext => {
                        let _ = write!(out, "await next({operation})");
                    }
                    CallMode::Run => {
                        let _ = write!(out, "run {operation}(");
                        print_list(out, arguments);
                        out.push(')');
                    }
                }
                print_arms(out, arms);
            }
            Command::First {
                site,
                operands,
                arms,
            } => {
                let _ = writeln!(out, "{site} : Δ await first {{");
                for operand in operands {
                    let _ = write!(out, "{pad}    {} : ", operand.site);
                    if operand.mode == CallMode::AwaitNext {
                        let _ = write!(out, "next({})", operand.operation);
                    } else {
                        let _ = write!(out, "{}(", operand.operation);
                        print_list(out, &operand.arguments);
                        out.push(')');
                    }
                    print_arms(out, &operand.arms);
                    out.push('\n');
                }
                let _ = write!(out, "{pad}}}");
                print_arms(out, arms);
            }
            Command::Loop {
                site,
                name,
                parameters,
                invariant,
                body,
                arms,
            } => {
                let _ = write!(out, "{site} : ↻ {name}(");
                for (index, parameter) in parameters.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    if parameter.mutable {
                        out.push('~');
                    }
                    let _ = write!(out, "{} : {} := ", parameter.name, parameter.ty);
                    print_expr(out, &parameter.initial, 0);
                }
                out.push_str(") {\n");
                if let Some(invariant) = invariant {
                    let _ = write!(out, "{pad}    ⊢ ");
                    print_expr(out, invariant, 0);
                    out.push('\n');
                }
                print_statements(out, body, indent + 4);
                let _ = write!(out, "{pad}}}");
                print_arms(out, arms);
            }
            Command::Boundary {
                site,
                body,
                captures,
                message,
                contingency,
            } => {
                let _ = writeln!(out, "{site} : boundary {{");
                print_statements(out, body, indent + 4);
                let _ = write!(out, "{pad}}} contingency");
                if !captures.is_empty() {
                    let _ = write!(out, " [{}]", captures.join(", "));
                }
                if let Some(msg) = message {
                    let _ = write!(out, " ({msg} : string)");
                }
                out.push_str(" {\n");
                print_statements(out, contingency, indent + 4);
                let _ = write!(out, "{pad}}}");
            }
            Command::Supervise {
                boundary,
                arguments,
            } => {
                let _ = write!(out, "supervise {boundary}(");
                print_list(out, arguments);
                out.push(')');
            }
            Command::Spawn {
                control,
                arguments,
                set,
            } => {
                let _ = write!(out, "spawn {control}(");
                print_list(out, arguments);
                let _ = write!(out, ") into {set}");
            }
            Command::Cancel { set } => {
                let _ = write!(out, "cancel {set}");
            }
            Command::Again { name, arguments } => {
                let _ = write!(out, "↑ {name}(");
                print_list(out, arguments);
                out.push(')');
            }
            Command::Leave {
                alternative,
                payload,
            } => {
                let _ = write!(out, "□ {alternative}");
                print_payload(out, payload);
            }
            Command::Exit {
                alternative,
                payload,
            } => {
                let _ = write!(out, "■ {alternative}");
                print_payload(out, payload);
            }
            Command::Fault { message, assumed } => {
                if *assumed {
                    out.push_str("assume ⊥ ");
                } else {
                    out.push_str("fault ");
                }
                print_expr(out, message, 0);
            }
            Command::Impossible => out.push('⊥'),
            Command::Terminate(status) => {
                out.push_str("terminate");
                if let Some(expr) = status {
                    out.push(' ');
                    print_expr(out, expr, 0);
                }
            }
            Command::Escalate => out.push_str("escalate"),
            Command::Recover { loop_name } => {
                let _ = write!(out, "recover ↑ {loop_name}");
            }
        }
        out.push('\n');
    }
}

fn print_contract(out: &mut CoreText, contract: &[Alternative]) {
    out.push('{');
    for (index, alternative) in contract.iter().enumerate() {
        out.push_str(if index == 0 { " " } else { " │ " });
        let _ = write!(out, "{} {{", alternative.name);
        print_parameters(out, &alternative.fields);
        out.push('}');
        if let Some(condition) = &alternative.condition {
            out.push_str(" ⇐ ");
            print_expr(out, condition, 0);
        }
    }
    out.push_str(" }");
}

fn print_signature(out: &mut CoreText, control: &Control) {
    if let Some(precondition) = &control.precondition {
        out.push_str(" ⊢ ");
        print_expr(out, precondition, 0);
    }
    out.push_str(" ■ ");
    print_contract(out, &control.contract);
    if control.faults {
        out.push_str(" faults");
    }
    if !control.uses.is_empty() {
        let _ = write!(out, " uses {}", control.uses.join(", "));
    }
}

fn print_policy(out: &mut CoreText, policy: &PolicyDecl) {
    if policy.public {
        out.push_str("pub ");
    }
    let _ = write!(out, "policy {}", policy.name);
    if let Some((name, resource)) = &policy.subject {
        let _ = write!(out, "({name} : {resource})");
    }
    out.push_str(" {\n");
    for state in &policy.states {
        let _ = write!(out, "    {} {{", state.name);
        if state.lines.is_empty() {
            out.push_str("}\n");
            continue;
        }
        out.push('\n');
        for line in &state.lines {
            out.push_str("        ");
            match &line.rule {
                PolicyRule::Forbidden(event) => {
                    print_event(out, event);
                    out.push_str(" → ⊥");
                }
                PolicyRule::Steps(event, steps) => {
                    print_event(out, event);
                    for (index, step) in steps.iter().enumerate() {
                        let _ = write!(
                            out,
                            " {} {} → {}",
                            if index == 0 { '▸' } else { '│' },
                            step.alternative,
                            step.target.as_deref().unwrap_or("⊥")
                        );
                    }
                }
                PolicyRule::Effect(effect) => {
                    let _ = write!(out, "uses {effect} → ⊥");
                }
                PolicyRule::Exit(None) => out.push_str("■ → ⊥"),
                PolicyRule::Exit(Some(alternative)) => {
                    let _ = write!(out, "■ {alternative} → ⊥");
                }
            }
            out.push('\n');
        }
        out.push_str("    }\n");
    }
    out.push_str("}\n");
}

fn print_behavior(out: &mut CoreText, behavior: &BehaviorDecl) {
    let _ = writeln!(out, "behavior {} {{", behavior.control);
    for state in &behavior.states {
        let _ = write!(out, "    {} {{", state.name);
        if state.lines.is_empty() {
            out.push_str("}\n");
            continue;
        }
        out.push('\n');
        for line in &state.lines {
            out.push_str("        ");
            match &line.rule {
                BehaviorRule::Operation(operation, steps) => {
                    out.push_str(operation);
                    print_steps(out, steps);
                }
                BehaviorRule::Next(member, steps) => {
                    let _ = write!(out, "next {member}");
                    print_steps(out, steps);
                }
                BehaviorRule::Spawn(member, target) => {
                    let _ = write!(out, "spawn {member} → {target}");
                }
                BehaviorRule::Cancel(member, target) => {
                    let _ = write!(out, "cancel {member} → {target}");
                }
                BehaviorRule::Exit(alternative) => {
                    let _ = write!(out, "■ {alternative}");
                }
            }
            out.push('\n');
        }
        out.push_str("    }\n");
    }
    out.push_str("}\n");
}

impl BehaviorDecl {
    /// The behavior in the glyph form of the core text.
    pub fn print(&self) -> String {
        let mut out = CoreText::default();
        print_behavior(&mut out, self);
        out.text
    }

    /// The behavior without one of the things that it lists, for each of them,
    /// and what that is. A test takes these for behaviors that are too small.
    pub fn with_one_less(&self) -> Vec<(String, BehaviorDecl)> {
        let steps_of = |rule: &BehaviorRule| match rule {
            BehaviorRule::Operation(_, steps) | BehaviorRule::Next(_, steps) => steps.len(),
            _ => 0,
        };
        let mut out = Vec::new();
        for (at, state) in self.states.iter().enumerate() {
            for (line, one) in state.lines.iter().enumerate() {
                let mut less = self.clone();
                less.states[at].lines.remove(line);
                out.push((format!("`{}` without {:?}", state.name, one.rule), less));
                // A line with one way to complete is gone with it.
                for step in (0..steps_of(&one.rule)).skip_while(|_| steps_of(&one.rule) < 2) {
                    let mut less = self.clone();
                    let (BehaviorRule::Operation(name, steps) | BehaviorRule::Next(name, steps)) =
                        &mut less.states[at].lines[line].rule
                    else {
                        unreachable!("a line with steps");
                    };
                    let gone = steps.remove(step);
                    let what = format!("`{}` without {name} ▸ {}", state.name, gone.alternative);
                    out.push((what, less));
                }
            }
        }
        out
    }
}

fn print_steps(out: &mut CoreText, steps: &[BehaviorStep]) {
    for (index, step) in steps.iter().enumerate() {
        let mark = if index == 0 { '▸' } else { '│' };
        let _ = write!(out, " {mark} {} → {}", step.alternative, step.target);
    }
}

fn print_event(out: &mut CoreText, event: &PolicyEvent) {
    out.push_str(&event.operation);
    if let Some(subject) = &event.subject {
        out.push('(');
        if let Some(parameter) = &subject.parameter {
            let _ = write!(out, "{parameter}: ");
        }
        let _ = write!(out, "{})", subject.name);
    }
}

impl Program {
    /// The program in the glyph form of the core text.
    pub fn print(&self) -> String {
        let mut global = LocalCalls::default();
        for decl in &self.declarations {
            if let Declaration::Function(f) = decl {
                global.hide(&f.name);
            }
        }
        let mut out = CoreText::default();
        for (index, declaration) in self.declarations.iter().enumerate() {
            out.calls = match declaration {
                Declaration::Control(c) => global.with_parameters(&c.parameters),
                _ => global,
            };
            if index > 0 {
                out.push('\n');
            }
            match declaration {
                Declaration::Struct(st) => {
                    if st.public {
                        out.push_str("pub ");
                    }
                    if st.is_copy {
                        out.push_str("copy ");
                    }
                    if st.is_view {
                        out.push_str("view ");
                    }
                    let _ = write!(out, "struct {} {{", st.name);
                    print_parameters(&mut out, &st.fields);
                    out.push_str("}\n");
                }
                Declaration::Variant(var) => {
                    if var.public {
                        out.push_str("pub ");
                    }
                    if var.is_copy {
                        out.push_str("copy ");
                    }
                    let _ = write!(out, "variant {} {{", var.name);
                    for (i, ctor) in var.constructors.iter().enumerate() {
                        out.push_str(if i == 0 { " " } else { " │ " });
                        let _ = write!(out, "{} {{", ctor.name);
                        print_parameters(&mut out, &ctor.fields);
                        out.push('}');
                    }
                    out.push_str(" }\n");
                }
                Declaration::Outcome(oc) => {
                    if oc.public {
                        out.push_str("pub ");
                    }
                    let _ = write!(out, "outcome {} ", oc.name);
                    print_contract(&mut out, &oc.alternatives);
                    out.push('\n');
                }
                Declaration::Resource(res) => {
                    let _ = write!(out, "extern resource {}", res.name);
                    if !res.keeps.is_empty() {
                        let _ = write!(out, " keeps {}", res.keeps.join(", "));
                    }
                    if res.on_fault_release {
                        out.push_str(" on fault release");
                    }
                    out.push('\n');
                }
                Declaration::Boundary(b) => {
                    if b.is_async {
                        out.push_str("async ");
                    }
                    let _ = write!(out, "boundary {}(", b.name);
                    for (index, parameter) in b.parameters.iter().enumerate() {
                        if index > 0 {
                            out.push_str(", ");
                        }
                        if b.mutable.contains(&parameter.name) {
                            out.push('~');
                        }
                        print_parameters(&mut out, std::slice::from_ref(parameter));
                    }
                    out.push(')');
                    if !b.retains.is_empty() {
                        let _ = write!(out, " retains {}", b.retains.join(", "));
                    }
                    out.push_str(" {\n");
                    print_statements(&mut out, &b.body, 4);
                    let _ = writeln!(out, "}} contingency({} : string) {{", b.message);
                    print_statements(&mut out, &b.contingency, 4);
                    out.push_str("}\n");
                }
                Declaration::Function(function) => {
                    let _ = write!(out, "function {}(", function.name);
                    print_parameters(&mut out, &function.parameters);
                    out.push(')');
                    if let Some(precondition) = &function.precondition {
                        out.push_str(" ⊢ ");
                        print_expr(&mut out, precondition, 0);
                    }
                    let _ = write!(out, " : {} := ", function.result);
                    print_expr(&mut out, &function.body, 0);
                    out.push('\n');
                }
                Declaration::Control(control) => {
                    if control.public {
                        out.push_str("pub ");
                    }
                    if control.contingent {
                        out.push_str("contingent ");
                    }
                    if control.external {
                        out.push_str("extern ");
                    }
                    if control.is_async {
                        out.push_str("async ");
                    }
                    let _ = write!(out, "control {}(", control.name);
                    print_parameters(&mut out, &control.parameters);
                    out.push(')');
                    print_signature(&mut out, control);
                    out.push('\n');
                    print_statements(&mut out, &control.body, 0);
                }
                Declaration::Policy(policy) => print_policy(&mut out, policy),
                Declaration::Require(require) => {
                    let _ = writeln!(
                        out,
                        "require {} satisfies {}",
                        require.control,
                        require.policies.join(", ")
                    );
                }
                Declaration::Behavior(behavior) => print_behavior(&mut out, behavior),
            }
        }
        out.text
    }
}
