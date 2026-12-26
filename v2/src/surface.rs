//! The Rails surface syntax (`docs/v2/surface.md`) for slice 1: layout,
//! grammar and elaboration into the core text tree ([`crate::syntax::Program`]).
//!
//! Every error names the clause of `docs/v2/surface.md` (or `docs/v2/core.md`)
//! that refuses the program: layout (`[Y1]` to `[Y10]`), grammar (`[G1]` to
//! `[G9]`) or elaboration (`[U1]` to `[U15]`).

use crate::int::Int;
use crate::origins::Origins;
use crate::resolve;
use crate::syntax::{
    Alternative, Arm, Binary, BoundaryDecl, CallMode, Command, Control, Declaration, Expr,
    FirstOperand, Function, LocalCalls, LoopParameter, OutcomeDecl as CoreOutcomeDecl, Parameter,
    Place, PlaceStep, Program, ResourceDecl, Selector, Statement, StructDecl, TRIM_METHOD, Unary,
    VariantConstructor, VariantDecl,
};
use crate::typed::{BorrowMode, Callable, CallableResult, FloatType, IntType, Kind, Type};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

mod closed;
mod generics;
mod interpolation;
mod modules;
mod policies;

pub use generics::ITERATOR_TRAIT;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub control: String,
    pub line: u32,
    pub clause: &'static str,
    pub message: String,
}

impl fmt::Display for Warning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}:{}: warning: {} [{}]",
            self.control, self.line, self.message, self.clause
        )
    }
}

#[derive(Clone, Debug)]
pub struct Elaborated {
    pub program: Program,
    /// Where the program has generic declarations, the program with the
    /// abstract instance of each, by which it is checked once against its
    /// bounds (section 4 of the core, [T1a]); it does not run.
    pub templates: Option<Program>,
    pub warnings: Vec<Warning>,
    /// The controls of the entry file that have another name in the core
    /// program, by their names in the file: one with the name of a built-in
    /// operation ([U12]).
    pub renamed: HashMap<String, String>,
    interface_aliases: HashMap<String, String>,
    /// The generic declarations of the program and their instances ([U24]).
    instances: generics::Instances,
    guarded_merges: crate::typed::guarded_merge::GuardedMerges,
    process_statuses: crate::typed::ProcessStatuses,
    /// How the files of the program write its names.
    pub(crate) origins: Arc<Origins>,
}

impl Elaborated {
    fn resolved(
        &self,
        program: &Program,
        instances: &dyn resolve::Instances,
    ) -> Result<crate::typed::Program, resolve::Error> {
        let at = std::cell::Cell::new("");
        match resolve::resolve_noting(program, instances, &at) {
            Ok(mut resolved) => {
                resolved.origins = Arc::clone(&self.origins);
                Ok(resolved)
            }
            Err(error) => {
                let message = self.origins.shown_about(&error.message, at.get());
                Err(resolve::Error {
                    message: match self.origins.imported_from(at.get()) {
                        Some(path) => format!("in `{path}`: {message}"),
                        None => message,
                    },
                    ..error
                })
            }
        }
    }

    /// The program resolved to the typed core, each use of a generic
    /// declaration naming its instance ([U24]).
    pub fn resolve(&self) -> Result<crate::typed::Program, resolve::Error> {
        let mut program = self.resolved(&self.program, &self.instances)?;
        modules::interface_names(&mut program, &self.interface_aliases);
        program.guarded_merges = self.guarded_merges.clone();
        program.process_statuses = self.process_statuses.clone();
        Ok(program)
    }

    /// The core program in which each use of a generic declaration names its
    /// instance ([U24]): the program that `vn2 print` and `vn2 expand` write,
    /// which the core reader reads back. A program without generic
    /// declarations is itself.
    pub fn closed_program(&self) -> Result<Program, resolve::Error> {
        let mut program = self.program.clone();
        if self.instances.is_empty() {
            return Ok(program);
        }
        let recorder = closed::Recorder::new(&self.instances);
        self.resolved(&program, &recorder)?;
        closed::rename(&mut program, recorder).map_err(|unnamed| resolve::Error {
            line: unnamed.line,
            clause: "U24",
            message: format!(
                "the use of the generic declaration `{}` names no instance that the core text can write",
                unnamed.name
            ),
        })?;
        Ok(program)
    }

    /// The program of the abstract instances resolved to the typed core,
    /// where the program has generic declarations.
    pub fn resolve_templates(&self) -> Option<Result<crate::typed::Program, resolve::Error>> {
        self.templates
            .as_ref()
            .map(|templates| self.resolved(templates, &self.instances))
    }
}

impl Error {
    /// The error as a file of the program reports it: one of a file that
    /// another imports names that file ([U21]).
    fn within(self, file: Option<&str>) -> Error {
        match file {
            Some(file) => Error {
                message: format!("in `{file}`: {}", self.message),
                ..self
            },
            None => self,
        }
    }
}

fn fail<T>(line: u32, clause: &'static str, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        line,
        clause,
        message: message.into(),
    })
}

// ---------------------------------------------------------------------------
// Depth ([G13], review finding RS10)
// ---------------------------------------------------------------------------

/// The most blocks that a statement stands in ([G13]).
pub const MAX_BLOCKS: usize = 64;
/// The deepest tree of an expression ([G13]).
pub const MAX_EXPRESSION_DEPTH: usize = 256;
/// The most brackets and prefix operators nested in one another in an
/// expression ([G13]).
pub const MAX_BRACKETS: usize = 1024;
/// The stack on which the reader and the formatter run, and on which `vn2`
/// runs each command: a program within the limits of [G13] needs no more.
pub const STACK_BYTES: usize = 64 << 20;

/// Runs `work` on a thread of its own with a stack of [`STACK_BYTES`], and
/// gives what it gives; a panic of `work` goes on in the caller. On
/// `wasm32`, where OS threads are unavailable and the linear-memory stack is
/// sized at link time, `work` runs on the calling stack.
pub fn on_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    #[cfg(target_arch = "wasm32")]
    {
        work()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, work)
                .expect("a thread for the reader");
            match worker.join() {
                Ok(value) => value,
                Err(panic) => std::panic::resume_unwind(panic),
            }
        })
    }
}

thread_local! {
    /// How many statements that hold statements the reader is within.
    static NESTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One more statement that the reader is within, for as long as it lives.
/// A block costs the reader at most two of them and a statement one more,
/// so more than four times [`MAX_BLOCKS`] is a statement in more blocks
/// than [G13] allows, refused before the reader's recursion goes further;
/// `check_block_depth` counts the blocks exactly on what the reader made.
struct Nest;

impl Nest {
    fn enter(line: u32) -> Result<Nest, Error> {
        let depth = NESTING.with(|nesting| {
            nesting.set(nesting.get() + 1);
            nesting.get()
        });
        let nest = Nest;
        if depth > 4 * MAX_BLOCKS {
            return fail(line, "G13", too_many_blocks());
        }
        Ok(nest)
    }
}

impl Drop for Nest {
    fn drop(&mut self) {
        NESTING.with(|nesting| nesting.set(nesting.get() - 1));
    }
}

fn too_many_blocks() -> String {
    format!("a statement stands in more than {MAX_BLOCKS} blocks")
}

/// The depth of the tree of `expr`: 1 for a literal or a name, and one more
/// than its deepest operand for any other expression ([G13]).
fn expr_depth(expr: &Expr) -> usize {
    1 + match expr {
        Expr::Integer(_)
        | Expr::Float(_)
        | Expr::Boolean(_)
        | Expr::String(_)
        | Expr::Name(_)
        | Expr::Old(_)
        | Expr::EmptyMap
        | Expr::TasksEmpty(_)
        | Expr::Count(_) => 0,
        Expr::Move(inner)
        | Expr::Borrow(_, inner)
        | Expr::Field(inner, _)
        | Expr::Len(inner)
        | Expr::Clone(inner)
        | Expr::Box(inner)
        | Expr::Unary(_, inner) => expr_depth(inner),
        Expr::Index(left, right) | Expr::Binary(_, left, right) => {
            expr_depth(left).max(expr_depth(right))
        }
        Expr::Cond(_, condition, chosen, other) | Expr::Slice(condition, chosen, other) => {
            expr_depth(condition)
                .max(expr_depth(chosen))
                .max(expr_depth(other))
        }
        Expr::Lambda(_, body) => expr_depth(body),
        Expr::Struct(_, items)
        | Expr::Variant(_, _, items)
        | Expr::Vector(items)
        | Expr::Call(_, items) => items.iter().map(expr_depth).max().unwrap_or(0),
    }
}

/// No statement of `decls` stands in more than [`MAX_BLOCKS`] blocks
/// ([G13]): one in the body of a control or a boundary stands in one, and
/// one in the block of a label, a test or an arm, or in the body of a loop,
/// in one more than what holds it.
fn check_block_depth(decls: &[TopDecl]) -> Result<(), Error> {
    fn items(items: &[SurfaceItem], depth: usize, line: u32) -> Result<(), Error> {
        for item in items {
            match item {
                SurfaceItem::Stmt(stmt) => statement(stmt, depth, line)?,
                SurfaceItem::Label { body, .. } => {
                    for stmt in body {
                        statement(stmt, depth + 1, line)?;
                    }
                }
                SurfaceItem::Blank | SurfaceItem::Comment(_) => {}
            }
        }
        Ok(())
    }
    fn statement(stmt: &SurfaceStmt, depth: usize, line: u32) -> Result<(), Error> {
        if depth > MAX_BLOCKS {
            return fail(line, "G13", too_many_blocks());
        }
        match stmt {
            SurfaceStmt::Test { body, line, .. } => {
                for inner in body {
                    statement(inner, depth + 1, *line)?;
                }
            }
            SurfaceStmt::Decide { operand, arms, .. } => {
                for arm in written_arms(operand, arms) {
                    match &arm.target {
                        ArmTarget::Stmt(inner) => statement(inner, depth + 1, arm.line)?,
                        ArmTarget::Block(block) => {
                            for inner in block {
                                statement(inner, depth + 1, arm.line)?;
                            }
                        }
                        _ => {}
                    }
                }
            }
            SurfaceStmt::Loop { body, line, .. } | SurfaceStmt::ForAll { body, line, .. } => {
                items(body, depth + 1, *line)?;
            }
            _ => {}
        }
        Ok(())
    }
    for decl in decls {
        match decl {
            TopDecl::Control(control) => items(&control.body, 1, control.line)?,
            TopDecl::Boundary(boundary) => {
                items(&boundary.body, 1, boundary.line)?;
                items(&boundary.contingency, 1, boundary.contingency_line)?;
            }
            TopDecl::Implement(implementation) => {
                for item in &implementation.items {
                    if let TraitItem::Control(control) = item {
                        items(&control.body, 1, control.line)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Stage 1: Layout ([Y1] to [Y10]) and line structure
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seg {
    /// `│ `
    Bar,
    /// `║ `
    Loop,
    /// `┆ `
    Dash,
    /// Two spaces `  ` standing for a finished `└ ` arm rail before `┆ `.
    Blank,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    None,
    /// `╞═` on a control rail.
    ControlLabel,
    /// `╠═` on a loop rail.
    LoopLabel,
    /// `├ ` vertical arm.
    ArmMid,
    /// `└ ` last vertical arm.
    ArmLast,
}

#[derive(Clone, Debug)]
struct SourceComment {
    line: u32,
    text: String,
}

#[derive(Clone, Debug)]
struct RailLine {
    line: u32,
    segments: Vec<Seg>,
    marker: Marker,
    /// Whether the content after the prefix and marker began with whitespace.
    indented: bool,
    /// Trimmed content with trailing comments stripped.
    content: String,
    /// Comment text on this line (after `┄` or `//`), if any.
    comment: Option<String>,
}

/// Byte positions of punctuation outside string literals. Layout and the
/// lexer agree that a backslash quotes the next character in a string.
fn unquoted(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut quotes = interpolation::Quotes::default();
    let mut chars = text.char_indices().peekable();
    std::iter::from_fn(move || {
        while let Some((pos, ch)) = chars.next() {
            if quotes.outside(ch, chars.peek().map(|(_, next)| *next)) {
                return Some((pos, ch));
            }
        }
        None
    })
}

fn split_comment(text: &str) -> (&str, Option<&str>) {
    for (pos, _) in unquoted(text) {
        let tail = &text[pos..];
        if let Some(comment) = tail.strip_prefix('┄').or_else(|| tail.strip_prefix("//")) {
            return (&text[..pos], Some(comment.trim_end()));
        }
    }
    (text, None)
}

fn brace_balance(text: &str) -> i32 {
    unquoted(text)
        .map(|(_, ch)| match ch {
            '{' => 1,
            '}' => -1,
            _ => 0,
        })
        .sum()
}

fn short_statements(text: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    unquoted(text)
        .filter_map(|(i, ch)| (ch == ';').then_some(i))
        .chain([text.len()])
        .map(move |end| {
            let stmt = &text[start..end];
            start = end + 1;
            stmt
        })
}

fn strip_comment(text: &str) -> &str {
    split_comment(text).0
}

/// Whether `rest` starts with zero or more `  ` / `│ ` segments followed by `┆`.
fn leads_to_dash(mut rest: &str) -> bool {
    loop {
        if rest.starts_with('┆') {
            return true;
        }
        if let Some(after) = rest.strip_prefix("  ").or_else(|| rest.strip_prefix("│ ")) {
            rest = after;
        } else {
            return false;
        }
    }
}

/// Parses one line inside a Rails control body (before the closing `╵`).
fn parse_rail_line(line_no: u32, raw: &str) -> Result<RailLine, Error> {
    if raw.trim().is_empty() {
        return fail(
            line_no,
            "Y9",
            "a blank line in a body must carry its rail prefix",
        );
    }
    let mut rest = raw;
    let mut segments = Vec::new();
    let mut marker = Marker::None;

    loop {
        if rest.is_empty() {
            break;
        }
        if let Some(after) = rest.strip_prefix('╞') {
            let Some(after_eq) = after.strip_prefix('═') else {
                return fail(line_no, "Y2", "`╞` must be followed by `═`");
            };
            if !after_eq.is_empty() && !after_eq.starts_with(' ') {
                return fail(line_no, "Y2", "`╞═` must be followed by a space");
            }
            marker = Marker::ControlLabel;
            rest = after_eq.strip_prefix(' ').unwrap_or(after_eq);
            break;
        }
        if let Some(after) = rest.strip_prefix('╠') {
            let Some(after_eq) = after.strip_prefix('═') else {
                return fail(line_no, "Y2", "`╠` must be followed by `═`");
            };
            if !after_eq.is_empty() && !after_eq.starts_with(' ') {
                return fail(line_no, "Y2", "`╠═` must be followed by a space");
            }
            marker = Marker::LoopLabel;
            rest = after_eq.strip_prefix(' ').unwrap_or(after_eq);
            break;
        }
        if let Some(after) = rest.strip_prefix('├') {
            if !after.starts_with(' ') {
                return fail(line_no, "Y2", "`├` must be followed by a space");
            }
            marker = Marker::ArmMid;
            rest = &after[1..];
            break;
        }
        if let Some(after) = rest.strip_prefix('└') {
            if !after.starts_with(' ') {
                return fail(line_no, "Y2", "`└` must be followed by a space");
            }
            marker = Marker::ArmLast;
            rest = &after[1..];
            break;
        }
        if let Some((ch, seg)) = [('│', Seg::Bar), ('║', Seg::Loop), ('┆', Seg::Dash)]
            .into_iter()
            .find(|(ch, _)| rest.starts_with(*ch))
        {
            let after = &rest[ch.len_utf8()..];
            if after.trim().is_empty() {
                segments.push(seg);
                rest = "";
                break;
            }
            if !after.starts_with(' ') {
                return fail(
                    line_no,
                    "Y2",
                    format!("`{ch}` in a rail prefix must be followed by a space"),
                );
            }
            segments.push(seg);
            rest = &after[1..];
            continue;
        }
        if !segments.is_empty()
            && let Some(after) = rest.strip_prefix("  ")
            && leads_to_dash(after)
        {
            segments.push(Seg::Blank);
            rest = after;
            continue;
        }
        break;
    }

    if segments.is_empty() && marker == Marker::None {
        return fail(
            line_no,
            "Y3",
            "a line of a control body must start with a rail or close with `╵`",
        );
    }

    let (without_comment, comment) = split_comment(rest);
    let indented = without_comment.starts_with(' ') || without_comment.starts_with('\t');
    let content = without_comment.trim().to_string();

    Ok(RailLine {
        line: line_no,
        segments,
        marker,
        indented,
        content,
        comment: comment.map(str::to_owned),
    })
}

#[derive(Clone, Debug)]
enum RawItem {
    Blank,
    Comment(SourceComment),
    Simple {
        line: u32,
        text: String,
    },
    Label {
        line: u32,
        inline: bool,
        mask: String,
        body: Vec<RawItem>,
    },
    Test {
        line: u32,
        inline: bool,
        condition: String,
        body: Vec<RawItem>,
    },
    Decision {
        line: u32,
        header: String,
        arms: Vec<RawArm>,
    },
    Loop {
        line: u32,
        header: String,
        body: Vec<RawItem>,
    },
}

impl RawItem {
    fn line(&self) -> u32 {
        match self {
            RawItem::Blank | RawItem::Comment(_) => 0,
            RawItem::Simple { line, .. }
            | RawItem::Label { line, .. }
            | RawItem::Test { line, .. }
            | RawItem::Decision { line, .. }
            | RawItem::Loop { line, .. } => *line,
        }
    }
}

#[derive(Clone, Debug)]
struct RawArm {
    line: u32,
    header: String,
    block: Option<Vec<RawItem>>,
}

#[derive(Clone, Debug)]
enum Frame {
    Control {
        items: Vec<RawItem>,
    },
    Loop {
        line: u32,
        header: String,
        items: Vec<RawItem>,
    },
    Label {
        line: u32,
        mask: String,
        items: Vec<RawItem>,
    },
    Test {
        line: u32,
        condition: String,
        items: Vec<RawItem>,
    },
    Decision {
        line: u32,
        header: String,
        saw_last: bool,
        arms: Vec<RawArm>,
    },
    ArmBlock {
        line: u32,
        header: String,
        is_last: bool,
        items: Vec<RawItem>,
    },
}

impl Frame {
    fn segments(&self) -> &'static [Seg] {
        match self {
            Frame::Control { .. } => &[Seg::Bar],
            Frame::Loop { .. } => &[Seg::Loop],
            Frame::Label { .. } | Frame::Test { .. } => &[Seg::Dash],
            Frame::Decision { .. } => &[],
            Frame::ArmBlock { is_last: false, .. } => &[Seg::Bar, Seg::Dash],
            Frame::ArmBlock { is_last: true, .. } => &[Seg::Blank, Seg::Dash],
        }
    }

    fn items_mut(&mut self) -> Option<&mut Vec<RawItem>> {
        match self {
            Frame::Control { items }
            | Frame::Loop { items, .. }
            | Frame::Label { items, .. }
            | Frame::Test { items, .. }
            | Frame::ArmBlock { items, .. } => Some(items),
            Frame::Decision { .. } => None,
        }
    }
}

fn expected_segments(frames: &[Frame]) -> Vec<Seg> {
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(frame.segments());
    }
    out
}

fn strip_trailing_arrow(text: &str) -> Option<&str> {
    let trimmed = text.trim_end();
    trimmed
        .strip_suffix('→')
        .or_else(|| trimmed.strip_suffix("=>"))
        .or_else(|| trimmed.strip_suffix("->"))
        .map(str::trim_end)
}

fn starts_loop(text: &str) -> bool {
    text.starts_with('↻')
        || text == "loop"
        || text.starts_with("loop ")
        || text.starts_with("loop(")
        || text.starts_with('∀')
        || text.starts_with("for ")
}

fn starts_test(text: &str) -> Option<&str> {
    if let Some(rest) = text.strip_prefix('?') {
        return Some(rest.trim_start());
    }
    if let Some(rest) = text.strip_prefix("if ") {
        return Some(rest.trim_start());
    }
    if text.starts_with("if(") {
        return Some(&text[2..]);
    }
    None
}

/// Whether `text` is a decision header without horizontal `: arms`.
/// What follows the top-level `:=` or `←` of a statement, where it comes
/// before any `Δ`: the decision of one that gives a value ([U26]).
fn after_value_slot(text: &str) -> Option<&str> {
    let mut depth = 0i32;
    for (index, ch) in unquoted(text) {
        match ch {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            'Δ' if depth == 0 => return None,
            'd' if depth == 0
                && text[index..].starts_with("delta")
                && !text[..index].ends_with(|c: char| c.is_alphanumeric() || c == '_')
                && !text[index + 5..].starts_with(|c: char| c.is_alphanumeric() || c == '_') =>
            {
                return None;
            }
            ':' if depth == 0 && text[index..].starts_with(":=") => {
                return Some(text[index + 2..].trim_start());
            }
            '←' if depth == 0 => return Some(text[index + '←'.len_utf8()..].trim_start()),
            '<' if depth == 0 && text[index..].starts_with("<-") => {
                return Some(text[index + 2..].trim_start());
            }
            _ => {}
        }
    }
    None
}

fn is_vertical_decision(text: &str) -> bool {
    fn word<'a>(s: &'a str, name: &str) -> Option<&'a str> {
        s.strip_prefix(name)
            .filter(|rest| !rest.starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '_'))
    }
    // A decision that gives a value has its slot before it ([U26]).
    let text = after_value_slot(text).unwrap_or(text);
    let operand = if let Some(rest) = text
        .strip_prefix('■')
        .or_else(|| word(text, "exit"))
        .or_else(|| word(text, "exits"))
    {
        rest.trim_start()
    } else if let Some((site, rest)) = text.split_once(':')
        && !site.trim().is_empty()
        && site
            .trim()
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && site.trim() != "delta"
    {
        rest.trim_start()
    } else {
        text
    };
    let Some(after_delta) = operand.strip_prefix('Δ').or_else(|| word(operand, "delta")) else {
        return false;
    };
    let mut depth = 0i32;
    for (_, ch) in unquoted(after_delta) {
        match ch {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ':' if depth == 0 => return false,
            _ => {}
        }
    }
    true
}

fn has_real_items(items: &[RawItem]) -> bool {
    items
        .iter()
        .any(|item| !matches!(item, RawItem::Blank | RawItem::Comment(_)))
}

fn check_not_empty_frame(frame: &Frame) -> Result<(), Error> {
    match frame {
        Frame::Control { .. } => Ok(()),
        Frame::Loop { line, items, .. } if !has_real_items(items) => {
            fail(*line, "Y4", "a loop must be followed by its `║` body lines")
        }
        Frame::Label { line, items, .. } if !has_real_items(items) => fail(
            *line,
            "Y5",
            "a label without `:` must be followed by its `┆` block",
        ),
        Frame::Test { line, items, .. } if !has_real_items(items) => fail(
            *line,
            "Y6",
            "a test ending in `→` must be followed by its `┆` block",
        ),
        Frame::Decision {
            line,
            arms,
            saw_last,
            ..
        } => {
            if arms.is_empty() {
                return fail(
                    *line,
                    "Y7",
                    "a decision without `:` must be followed by `├` and `└` arms",
                );
            }
            if !*saw_last {
                return fail(*line, "Y7", "vertical arms must end with `└`");
            }
            Ok(())
        }
        Frame::ArmBlock { line, items, .. } if !has_real_items(items) => fail(
            *line,
            "Y7",
            "an arm ending in `→` must be followed by its `┆` block",
        ),
        _ => Ok(()),
    }
}

fn pop_one_frame(frames: &mut Vec<Frame>) -> Result<(), Error> {
    let popped = frames.pop().expect("a frame to pop");
    check_not_empty_frame(&popped)?;
    match popped {
        Frame::Control { .. } => unreachable!(),
        Frame::Loop {
            line,
            header,
            items,
        } => {
            frames
                .last_mut()
                .and_then(Frame::items_mut)
                .expect("a parent block")
                .push(RawItem::Loop {
                    line,
                    header,
                    body: items,
                });
        }
        Frame::Label { line, mask, items } => {
            frames
                .last_mut()
                .and_then(Frame::items_mut)
                .expect("a parent block")
                .push(RawItem::Label {
                    line,
                    inline: false,
                    mask,
                    body: items,
                });
        }
        Frame::Test {
            line,
            condition,
            items,
        } => {
            frames
                .last_mut()
                .and_then(Frame::items_mut)
                .expect("a parent block")
                .push(RawItem::Test {
                    line,
                    inline: false,
                    condition,
                    body: items,
                });
        }
        Frame::Decision {
            line, header, arms, ..
        } => {
            frames
                .last_mut()
                .and_then(Frame::items_mut)
                .expect("a parent block")
                .push(RawItem::Decision { line, header, arms });
        }
        Frame::ArmBlock {
            line,
            header,
            items,
            ..
        } => {
            let Frame::Decision { arms, .. } = frames.last_mut().expect("a decision frame") else {
                unreachable!();
            };
            arms.push(RawArm {
                line,
                header,
                block: Some(items),
            });
        }
    }
    Ok(())
}

/// Joins `[Y8]` continuation lines and builds the block tree of a Rails
/// control body.
fn build_rails_body(raw_lines: &[RailLine]) -> Result<Vec<RawItem>, Error> {
    // First pass: join [Y8] continuation lines into their preceding line when
    // the preceding line has the exact same rail prefix and can be continued.
    let mut joined: Vec<RailLine> = Vec::new();
    for line in raw_lines {
        if line.content.is_empty() && line.marker == Marker::None {
            joined.push(line.clone());
            continue;
        }
        if line.indented {
            if line.marker != Marker::None {
                return fail(line.line, "Y8", "a marker line cannot be a continuation");
            }
            let Some(prev) = joined.last_mut() else {
                return fail(
                    line.line,
                    "Y8",
                    "a continuation line has no statement above it",
                );
            };
            if prev.content.is_empty()
                || prev.segments != line.segments
                || strip_trailing_arrow(&prev.content).is_some()
                || starts_loop(&prev.content)
            {
                return fail(
                    line.line,
                    "Y8",
                    "a continuation line does not match a statement on the line above",
                );
            }
            // A test keeps the line breaks of its condition, which the
            // formatter keeps (section 3); any other statement is read as
            // one line.
            prev.content.push(if starts_test(&prev.content).is_some() {
                '\n'
            } else {
                ' '
            });
            prev.content.push_str(&line.content);
            continue;
        }
        joined.push(line.clone());
    }

    let mut frames = vec![Frame::Control { items: Vec::new() }];

    for line in joined {
        // Blank or comment rail line ([Y9]).
        if line.content.is_empty() && line.marker == Marker::None {
            let expected = expected_segments(&frames);
            let matches_prefix = line.segments.len() <= expected.len()
                && line.segments.as_slice() == &expected[..line.segments.len()];
            if !matches_prefix {
                return fail(
                    line.line,
                    "Y10",
                    "the rail prefix of this blank line does not fit the open blocks",
                );
            }
            let mut target_depth = None;
            for depth in (1..=frames.len()).rev() {
                if !matches!(frames[depth - 1], Frame::Decision { .. })
                    && expected_segments(&frames[..depth]) == line.segments
                {
                    target_depth = Some(depth);
                    break;
                }
            }
            if let Some(depth) = target_depth
                && (depth..frames.len()).all(|d| check_not_empty_frame(&frames[d]).is_ok())
            {
                while frames.len() > depth {
                    pop_one_frame(&mut frames)?;
                }
                let item = match line.comment {
                    Some(text) => RawItem::Comment(SourceComment {
                        line: line.line,
                        text,
                    }),
                    None => RawItem::Blank,
                };
                frames
                    .last_mut()
                    .and_then(Frame::items_mut)
                    .expect("a body frame")
                    .push(item);
            }
            continue;
        }

        match line.marker {
            Marker::ControlLabel | Marker::LoopLabel => {
                if line.content.is_empty() {
                    return fail(line.line, "Y5", "a label junction needs a mask");
                }
                // A label stands directly on the rail of a control (`╞═`) or of
                // a loop (`╠═`), never inside a `┆` block ([Y5]).
                let mut target_depth = None;
                for depth in (1..=frames.len()).rev() {
                    let parent_segs = expected_segments(&frames[..depth - 1]);
                    if parent_segs == line.segments {
                        match &frames[depth - 1] {
                            Frame::Control { .. } | Frame::Loop { .. } => {
                                target_depth = Some(depth);
                                break;
                            }
                            Frame::Label { .. } | Frame::Test { .. } | Frame::ArmBlock { .. } => {
                                return fail(
                                    line.line,
                                    "Y5",
                                    "a label cannot stand inside a `┆` block",
                                );
                            }
                            Frame::Decision { .. } => {}
                        }
                    }
                }
                let Some(depth) = target_depth else {
                    return fail(
                        line.line,
                        "Y5",
                        "a label must stand directly on the rail of a control or a loop",
                    );
                };
                let is_control = matches!(frames[depth - 1], Frame::Control { .. });
                if is_control && line.marker != Marker::ControlLabel {
                    return fail(line.line, "Y5", "use `╞═` on a control's rail");
                }
                if !is_control && line.marker != Marker::LoopLabel {
                    return fail(line.line, "Y5", "use `╠═` on a loop's rail");
                }
                while frames.len() > depth {
                    pop_one_frame(&mut frames)?;
                }
                if let Some((mask, inline)) = split_short_label(&line.content) {
                    let mut body = Vec::new();
                    for part in short_statements(inline) {
                        let trimmed = part.trim();
                        if !trimmed.is_empty() {
                            if is_vertical_decision(trimmed)
                                || starts_loop(trimmed)
                                || (starts_test(trimmed).is_some()
                                    && strip_trailing_arrow(trimmed).is_some())
                            {
                                return fail(
                                    line.line,
                                    "Y5",
                                    "a short label on one line takes simple statements only",
                                );
                            }
                            body.push(RawItem::Simple {
                                line: line.line,
                                text: trimmed.to_string(),
                            });
                        }
                    }
                    if body.is_empty() {
                        return fail(line.line, "Y5", "expected a statement after `:` in label");
                    }
                    frames
                        .last_mut()
                        .and_then(Frame::items_mut)
                        .expect("a body frame")
                        .push(RawItem::Label {
                            line: line.line,
                            inline: true,
                            mask: mask.to_string(),
                            body,
                        });
                } else {
                    frames.push(Frame::Label {
                        line: line.line,
                        mask: line.content,
                        items: Vec::new(),
                    });
                }
            }
            Marker::ArmMid | Marker::ArmLast => {
                // Find the open Decision frame at `line.segments`.
                let mut decision_depth = None;
                for depth in (1..=frames.len()).rev() {
                    if matches!(frames[depth - 1], Frame::Decision { .. })
                        && expected_segments(&frames[..depth]) == line.segments
                    {
                        decision_depth = Some(depth);
                        break;
                    }
                }
                let Some(depth) = decision_depth else {
                    return fail(
                        line.line,
                        "Y7",
                        "an arm marker `├` or `└` does not match an open vertical decision",
                    );
                };
                while frames.len() > depth {
                    pop_one_frame(&mut frames)?;
                }
                let is_last = line.marker == Marker::ArmLast;
                let Frame::Decision { saw_last, arms, .. } = frames.last_mut().unwrap() else {
                    unreachable!();
                };
                if *saw_last {
                    return fail(line.line, "Y7", "no arm may follow the last arm `└`");
                }
                if is_last {
                    *saw_last = true;
                }
                if line.content.is_empty() {
                    return fail(line.line, "Y7", "expected an arm after `├` or `└`");
                }
                if let Some(arm_header) = strip_trailing_arrow(&line.content) {
                    frames.push(Frame::ArmBlock {
                        line: line.line,
                        header: arm_header.to_string(),
                        is_last,
                        items: Vec::new(),
                    });
                } else {
                    arms.push(RawArm {
                        line: line.line,
                        header: line.content,
                        block: None,
                    });
                }
            }
            Marker::None => {
                // Find the open non-Decision frame whose expected prefix matches
                // `line.segments`.
                let mut target_depth = None;
                for depth in (1..=frames.len()).rev() {
                    if !matches!(frames[depth - 1], Frame::Decision { .. })
                        && expected_segments(&frames[..depth]) == line.segments
                    {
                        target_depth = Some(depth);
                        break;
                    }
                }
                let Some(depth) = target_depth else {
                    // Check if the top frame was an empty mandatory block so we
                    // report its specific clause ([Y4], [Y5], [Y6], [Y7]).
                    check_not_empty_frame(frames.last().unwrap())?;
                    return fail(
                        line.line,
                        "Y10",
                        "the rail prefix of this line does not fit the open blocks",
                    );
                };
                while frames.len() > depth {
                    pop_one_frame(&mut frames)?;
                }

                if starts_loop(&line.content) {
                    frames.push(Frame::Loop {
                        line: line.line,
                        header: line.content,
                        items: Vec::new(),
                    });
                } else if let Some(after_q) = starts_test(&line.content) {
                    if let Some(cond) = strip_trailing_arrow(after_q) {
                        frames.push(Frame::Test {
                            line: line.line,
                            condition: cond.to_string(),
                            items: Vec::new(),
                        });
                    } else if let Some((cond, simple)) = split_top_arrow(after_q) {
                        if is_vertical_decision(simple) || starts_loop(simple) {
                            return fail(
                                line.line,
                                "Y6",
                                "a test on one line takes a simple statement after `→`",
                            );
                        }
                        let body = parse_inline_test_chain(line.line, simple)?;
                        frames
                            .last_mut()
                            .and_then(Frame::items_mut)
                            .expect("a body frame")
                            .push(RawItem::Test {
                                line: line.line,
                                inline: true,
                                condition: cond.to_string(),
                                body,
                            });
                    } else {
                        return fail(line.line, "Y6", "a test `?` requires `→`");
                    }
                } else if is_vertical_decision(&line.content) {
                    frames.push(Frame::Decision {
                        line: line.line,
                        header: line.content,
                        saw_last: false,
                        arms: Vec::new(),
                    });
                } else {
                    frames
                        .last_mut()
                        .and_then(Frame::items_mut)
                        .expect("a body frame")
                        .push(RawItem::Simple {
                            line: line.line,
                            text: line.content,
                        });
                }
            }
        }
    }

    while frames.len() > 1 {
        pop_one_frame(&mut frames)?;
    }
    let Frame::Control { items } = frames.pop().unwrap() else {
        unreachable!();
    };
    Ok(items)
}

fn parse_inline_test_chain(line: u32, text: &str) -> Result<Vec<RawItem>, Error> {
    let _nest = Nest::enter(line)?;
    if let Some(after_q) = starts_test(text) {
        let Some((cond, rest)) = split_top_arrow(after_q) else {
            return fail(line, "Y6", "a test `?` requires `→`");
        };
        let inner = parse_inline_test_chain(line, rest)?;
        return Ok(vec![RawItem::Test {
            line,
            inline: true,
            condition: cond.to_string(),
            body: inner,
        }]);
    }
    Ok(vec![RawItem::Simple {
        line,
        text: text.to_string(),
    }])
}

/// Splits `mask : statements` at the first top-level `:`.
fn split_short_label(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    for (idx, ch) in unquoted(text) {
        match ch {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ':' if depth == 0 => {
                let after = &text[idx + 1..];
                if !after.starts_with('=') {
                    return Some((text[..idx].trim(), after.trim()));
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits `left → right` (or `=>` / `->`) at top-level.
fn split_top_arrow(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    for (byte_pos, ch) in unquoted(text) {
        match ch {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            '→' if depth == 0 => {
                return Some((
                    text[..byte_pos].trim(),
                    text[byte_pos + '→'.len_utf8()..].trim(),
                ));
            }
            '=' | '-' if depth == 0 && text[byte_pos + 1..].starts_with('>') => {
                return Some((text[..byte_pos].trim(), text[byte_pos + 2..].trim()));
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Stage 2: Surface tokens, grammar ([G1] to [G9]) and AST
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Name(String),
    Number(String),
    /// A float literal ([E-Float]): `1.5`, `1e9`, `2.5e-3`.
    Float(String),
    StringLit(String),
    Interpolation {
        parts: Vec<interpolation::Part>,
        written: Option<String>,
    },
    Delta,
    Arrow,
    Exit,
    Leave,
    Loop,
    Again,
    ForAll,
    In,
    Move,
    Ref,
    MapArrow,
    EmptyMap,
    Test,
    /// `‽`, or `!?`: the select ([G8], core [E-Select]).
    Select,
    Oblige,
    When,
    Impossible,
    Assign,
    Bind,
    MapsTo,
    Ellipsis,
    Bar,
    Colon,
    Semi,
    Comma,
    Dot,
    Tilde,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Plus,
    Minus,
    Star,
    Slash,
    /// `+%`, `-%`, `*%` and `+|`, `-|`, `*|` ([E-Arith]).
    WrapPlus,
    WrapMinus,
    WrapStar,
    SatPlus,
    SatMinus,
    SatStar,
    And,
    Or,
    Not,
    Control,
    Extern,
    Async,
    Await,
    Run,
    Spawn,
    Cancel,
    Function,
    Outcome,
    Struct,
    Variant,
    Resource,
    Boundary,
    Contingency,
    Contingent,
    Supervise,
    Terminate,
    Escalate,
    Recover,
    Capture,
    Fault,
    Assume,
    Forward,
    Auto,
    Pub,
    Uses,
    Faults,
    Mod,
    True,
    False,
    End,
}

#[derive(Clone, Debug)]
struct Token {
    /// Character offset within the fragment being read.
    start: usize,
    tok: Tok,
    line: u32,
    first_on_line: bool,
}

fn word_token(word: &str) -> Tok {
    match word {
        "delta" => Tok::Delta,
        "exit" | "exits" => Tok::Exit,
        "leave" => Tok::Leave,
        "loop" => Tok::Loop,
        "again" => Tok::Again,
        "for" => Tok::ForAll,
        "in" => Tok::In,
        "move" => Tok::Move,
        "ref" => Tok::Ref,
        "if" => Tok::Test,
        "where" => Tok::Oblige,
        "when" => Tok::When,
        "impossible" => Tok::Impossible,
        "mutable" => Tok::Tilde,
        "control" => Tok::Control,
        "extern" => Tok::Extern,
        "async" => Tok::Async,
        "await" => Tok::Await,
        "run" => Tok::Run,
        "spawn" => Tok::Spawn,
        "cancel" => Tok::Cancel,
        "function" => Tok::Function,
        "outcome" => Tok::Outcome,
        "struct" => Tok::Struct,
        "variant" => Tok::Variant,
        "resource" => Tok::Resource,
        "boundary" => Tok::Boundary,
        "contingency" => Tok::Contingency,
        "contingent" => Tok::Contingent,
        "supervise" => Tok::Supervise,
        "terminate" => Tok::Terminate,
        "escalate" => Tok::Escalate,
        "recover" => Tok::Recover,
        "capture" => Tok::Capture,
        "fault" => Tok::Fault,
        "assume" => Tok::Assume,
        "forward" => Tok::Forward,
        "auto" => Tok::Auto,
        "pub" => Tok::Pub,
        "uses" => Tok::Uses,
        "faults" => Tok::Faults,
        "mod" => Tok::Mod,
        "true" => Tok::True,
        "false" => Tok::False,
        _ => Tok::Name(word.to_string()),
    }
}

fn lex_fragment(source: &str, base_line: u32) -> Result<Vec<Token>, Error> {
    let characters: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = base_line;
    let mut first_on_line = true;
    while index < characters.len() {
        let ch = characters[index];
        let next = characters.get(index + 1).copied();
        let third = characters.get(index + 2).copied();
        if ch == '\n' {
            line += 1;
            first_on_line = true;
            index += 1;
            continue;
        }
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch == '┄' || (ch == '/' && next == Some('/')) {
            while index < characters.len() && characters[index] != '\n' {
                index += 1;
            }
            continue;
        }
        let start = index;
        if ch == '"' {
            let tok = interpolation::literal(&characters, &mut index, &mut line)?;
            tokens.push(Token {
                start,
                tok,
                line,
                first_on_line,
            });
            first_on_line = false;
            continue;
        }
        if matches!(ch, '│' | '║' | '┆' | '╞' | '╠' | '├' | '└' | '╵') {
            if ch == '│' {
                tokens.push(Token {
                    start,
                    tok: Tok::Bar,
                    line,
                    first_on_line,
                });
                first_on_line = false;
                index += 1;
                continue;
            }
            return fail(
                line,
                "G9",
                format!("rail character `{ch}` cannot appear inside content or plain form"),
            );
        }
        let tok = if ch.is_ascii_alphabetic() || ch == '_' {
            while index < characters.len()
                && (characters[index].is_ascii_alphanumeric() || characters[index] == '_')
            {
                index += 1;
            }
            word_token(&characters[start..index].iter().collect::<String>())
        } else if ch.is_ascii_digit() {
            let digits = |index: &mut usize| {
                while *index < characters.len() && characters[*index].is_ascii_digit() {
                    *index += 1;
                }
            };
            digits(&mut index);
            let digit_at = |at: usize| characters.get(at).is_some_and(char::is_ascii_digit);
            let mut float = false;
            // [E-Float]: `1.5`, `1e9`, `2.5e-3`, as in the core text. A
            // decimal point is part of the literal only before a digit.
            if characters.get(index) == Some(&'.') && digit_at(index + 1) {
                index += 1;
                digits(&mut index);
                float = true;
            }
            if matches!(characters.get(index), Some('e' | 'E')) {
                let sign = usize::from(matches!(characters.get(index + 1), Some('+' | '-')));
                if digit_at(index + 1 + sign) {
                    index += 1 + sign;
                    digits(&mut index);
                    float = true;
                }
            }
            let text: String = characters[start..index].iter().collect();
            if float {
                Tok::Float(text)
            } else {
                Tok::Number(text)
            }
        } else {
            let pair = |c: char| next == Some(c);
            let (tok, len) = match ch {
                'Δ' => (Tok::Delta, 1),
                '→' => (Tok::Arrow, 1),
                '■' => (Tok::Exit, 1),
                '□' => (Tok::Leave, 1),
                '↻' => (Tok::Loop, 1),
                '↑' => (Tok::Again, 1),
                '∀' => (Tok::ForAll, 1),
                '∈' => (Tok::In, 1),
                '▾' => (Tok::Move, 1),
                '⇀' => (Tok::MapArrow, 1),
                '∅' => (Tok::EmptyMap, 1),
                '?' => (Tok::Test, 1),
                '⊢' => (Tok::Oblige, 1),
                '⇐' => (Tok::When, 1),
                '⊥' => (Tok::Impossible, 1),
                '←' => (Tok::Assign, 1),
                '↦' => (Tok::MapsTo, 1),
                '…' => (Tok::Ellipsis, 1),
                '≠' => (Tok::NotEqual, 1),
                '≤' => (Tok::LessEqual, 1),
                '≥' => (Tok::GreaterEqual, 1),
                '∧' => (Tok::And, 1),
                '∨' => (Tok::Or, 1),
                '¬' => (Tok::Not, 1),
                '‽' => (Tok::Select, 1),
                '÷' => (Tok::Slash, 1),
                '~' => (Tok::Tilde, 1),
                ',' => (Tok::Comma, 1),
                ';' => (Tok::Semi, 1),
                '(' => (Tok::LeftParen, 1),
                ')' => (Tok::RightParen, 1),
                '{' => (Tok::LeftBrace, 1),
                '}' => (Tok::RightBrace, 1),
                '[' => (Tok::LeftBracket, 1),
                ']' => (Tok::RightBracket, 1),
                '+' if pair('%') => (Tok::WrapPlus, 2),
                '+' if pair('|') => (Tok::SatPlus, 2),
                '+' => (Tok::Plus, 1),
                '-' if pair('>') => (Tok::Arrow, 2),
                '-' if pair('%') => (Tok::WrapMinus, 2),
                '-' if pair('|') => (Tok::SatMinus, 2),
                '-' => (Tok::Minus, 1),
                '*' if pair('%') => (Tok::WrapStar, 2),
                '*' if pair('|') => (Tok::SatStar, 2),
                '*' => (Tok::Star, 1),
                '/' => (Tok::Slash, 1),
                '.' if pair('.') => (Tok::Ellipsis, 2),
                '.' => (Tok::Dot, 1),
                ':' if pair('=') => (Tok::Bind, 2),
                ':' => (Tok::Colon, 1),
                '|' if pair('-') && third == Some('>') => (Tok::MapsTo, 3),
                '|' if pair('|') => (Tok::Or, 2),
                '|' => (Tok::Bar, 1),
                '&' if pair('&') => (Tok::And, 2),
                '&' => (Tok::Ref, 1),
                '=' if pair('>') => (Tok::Arrow, 2),
                '=' if pair('=') => (Tok::Equal, 2),
                '=' => (Tok::Equal, 1),
                '>' if pair('=') => (Tok::GreaterEqual, 2),
                '>' => (Tok::Greater, 1),
                '<' if pair('-') => (Tok::Assign, 2),
                '<' if pair('=') => (Tok::LessEqual, 2),
                '<' => (Tok::Less, 1),
                '!' if pair('?') => (Tok::Select, 2),
                '!' if pair('=') => (Tok::NotEqual, 2),
                '!' => (Tok::Not, 1),
                other => {
                    return fail(
                        line,
                        "G8",
                        format!("`{other}` is not a token of the surface language"),
                    );
                }
            };
            index += len;
            tok
        };
        tokens.push(Token {
            start,
            tok,
            line,
            first_on_line,
        });
        first_on_line = false;
    }
    tokens.push(Token {
        start: index,
        tok: Tok::End,
        line,
        first_on_line: true,
    });
    Ok(tokens)
}

#[derive(Clone, Debug)]
struct OutcomeAlt {
    line: u32,
    continued: bool,
    layout: FieldListLayout,
    alt: Alternative,
    status: Option<String>,
    status_arrow: Option<u32>,
    status_number: Option<u32>,
}

#[derive(Clone, Debug)]
struct OutcomeDecl {
    head: DeclarationHead,
    colon: Option<u32>,
    public: bool,
    vertical: bool,
    name: String,
    alternatives: Vec<OutcomeAlt>,
    line: u32,
}

#[derive(Clone, Debug)]
enum SurfaceContractEntry {
    Alt(Alternative, u32),
    Group(String, u32),
    /// [G2] A sole name resolved to an outcome in the file that
    /// uses it. Unlike an explicit group it can receive an own
    /// alternative of a forwarded control ([U14]).
    Named(String, u32),
}

#[derive(Clone, Debug)]
enum SurfaceContract {
    Auto,
    Entries(Vec<SurfaceContractEntry>),
}

#[derive(Clone, Debug)]
struct SurfaceVariantDecl {
    head: DeclarationHead,
    colon: Option<u32>,
    public: bool,
    is_copy: bool,
    vertical: bool,
    name: String,
    generics: Vec<Generic>,
    constructors: Vec<SurfaceConstructor>,
    line: u32,
}

/// Written continuations within a typed input or field ([Y1]).
#[derive(Clone, Copy, Debug, Default)]
struct ParameterLayout {
    line: u32,
    name: Option<u32>,
    colon: Option<u32>,
    ty: Option<u32>,
}

impl ParameterLayout {
    fn is_wrapped(&self) -> bool {
        self.name.is_some() || self.colon.is_some() || self.ty.is_some()
    }
}

/// Written line starts among the modifiers, keyword and name of a declaration.
#[derive(Clone, Debug, Default)]
struct DeclarationHead {
    /// Index of the word and the source line where it starts.
    breaks: Vec<(usize, u32)>,
}

impl DeclarationHead {
    fn format(&self, words: String, lines: &mut FormatLines) -> String {
        if self.breaks.is_empty() && words.chars().count() <= lines.width() {
            return words;
        }
        let mut words = words.split_whitespace();
        let mut head = SignatureLines::new(
            lines,
            words
                .next()
                .expect("a declaration has a keyword")
                .to_owned(),
        );
        let mut breaks = self.breaks.iter().copied().peekable();
        for (index, word) in words.enumerate() {
            let source = breaks
                .next_if(|&(at, _)| at == index + 1)
                .map(|(_, line)| line);
            head.part(word, source);
        }
        head.current
    }
}

#[derive(Clone, Debug, Default)]
struct StructLayout {
    head: DeclarationHead,
    fields: FieldListLayout,
}

#[derive(Clone, Debug, Default)]
struct FieldListLayout {
    open: Option<u32>,
    fields: Vec<ParameterLayout>,
    /// Entries align with result fields when their grammar permits origins.
    origins: Vec<OriginLayout>,
    close_line: Option<u32>,
    close_starts_line: bool,
}

#[derive(Clone, Debug, Default)]
struct OriginLayout {
    marker: Option<u32>,
    names: Vec<Option<u32>>,
}

impl OriginLayout {
    fn is_wrapped(&self) -> bool {
        self.marker.is_some() || self.names.iter().any(Option::is_some)
    }
}

impl FieldListLayout {
    fn is_wrapped(&self) -> bool {
        self.open.is_some()
            || self.close_starts_line
            || self.fields.iter().any(ParameterLayout::is_wrapped)
            || self.origins.iter().any(OriginLayout::is_wrapped)
    }
}

#[derive(Clone, Debug)]
struct SurfaceConstructor {
    line: u32,
    continued: bool,
    ctor: VariantConstructor,
    layout: FieldListLayout,
}

/// Physical continuations inside one dotted name, indexed by UTF-8 byte
/// offset in its canonical spelling. Whitespace around a dot is not a token.
#[derive(Clone, Debug, Default)]
struct NameLayout {
    start: Option<u32>,
    breaks: Vec<(usize, u32)>,
}

impl NameLayout {
    fn first<'n>(&self, name: &'n str) -> &'n str {
        self.breaks
            .first()
            .map_or(name, |&(end, _)| name[..end].trim_end())
    }

    /// The caller placed the first fragment. Continue from each written dot
    /// or member, marking its source line for comments.
    fn finish(&self, name: &str, head: &mut String, lines: &mut FormatLines, indent: usize) {
        for (index, &(offset, source)) in self.breaks.iter().enumerate() {
            lines.push(std::mem::take(head));
            lines.mark(source);
            let end = self.breaks.get(index + 1).map_or(name.len(), |&(at, _)| at);
            head.push_str(&" ".repeat(indent));
            head.push_str(name[offset..end].trim_end());
        }
    }
}

/// Where the author broke the head of a named boundary ([Y1]).
#[derive(Clone, Debug, Default)]
struct BoundaryLayout {
    head: DeclarationHead,
    parameter_close_line: u32,
    header_end_line: u32,
    parameter_open: Option<u32>,
    /// The `)` that closes the parameters began a line.
    parameters: bool,
    /// For each parameter, whether it began a line.
    parameter_breaks: Vec<ParameterLayout>,
    /// The contingency parameter or its closing parenthesis began a line.
    message_wrapped: bool,
    message_close_line: u32,
    message_open: Option<u32>,
    message_parameter: ParameterLayout,
    /// `retains` began a line.
    retains: Option<u32>,
    /// Source line of a retained name that begins a physical line.
    retained_names: Vec<NameLayout>,
}

#[derive(Clone, Debug)]
struct SurfaceBoundaryDecl {
    is_async: bool,
    body_end: u32,
    contingency_line: u32,
    end_line: u32,
    name: String,
    parameters: Vec<Parameter>,
    /// The parameters that are marked `~` ([G12]).
    mutable: Vec<String>,
    layout: BoundaryLayout,
    retains: Vec<String>,
    body: Vec<SurfaceItem>,
    message: Parameter,
    contingency: Vec<SurfaceItem>,
    line: u32,
}

#[derive(Clone, Debug)]
struct SurfaceControl {
    end_line: u32,
    name: String,
    generics: Vec<Generic>,
    public: bool,
    external: bool,
    is_async: bool,
    contingent: bool,
    faults: bool,
    layout: SignatureLayout,
    parameters: Vec<Parameter>,
    precondition: Option<Expr>,
    contract: SurfaceContract,
    uses: Vec<String>,
    body: Vec<SurfaceItem>,
    line: u32,
}

#[derive(Clone, Debug, Default)]
struct PreconditionLayout {
    end_line: u32,
    marker: Option<u32>,
    predicate: Option<u32>,
}

#[derive(Clone, Debug, Default)]
struct ContractEntryLayout {
    end_line: u32,
    qualified: NameLayout,
    name: Option<u32>,
    group_name: Option<u32>,
    exit: bool,
    starts_line: bool,
    condition_arrow: Option<u32>,
    condition_value: Option<u32>,
    fields: FieldListLayout,
}

/// Which parts of a control's signature began a line where it was written
/// ([Y1]). The formatter keeps those breaks, and breaks further only where a
/// line does not fit (section 3).
#[derive(Clone, Debug, Default)]
struct SignatureLayout {
    head: DeclarationHead,
    end_line: u32,
    parameter_close_line: u32,
    parameter_open: Option<u32>,
    /// The `)` that closes the parameters began a line.
    parameters: bool,
    /// For each parameter, whether it began a line.
    parameter_breaks: Vec<ParameterLayout>,
    precondition: PreconditionLayout,
    /// For each entry of the contract: whether a `■` comes before it, and
    /// whether it began a line (its `■`, or the `│` before it).
    entries: Vec<ContractEntryLayout>,
    /// `faults` began a line.
    faults: Option<u32>,
    /// `uses` began a line.
    uses: Option<u32>,
    /// Source line of an effect that begins a physical line.
    effects: Vec<NameLayout>,
}

impl SignatureLayout {
    /// Whether the signature was written on one line.
    fn on_one_line(&self) -> bool {
        !self.parameters
            && self.precondition.marker.is_none()
            && self.precondition.predicate.is_none()
            && self.faults.is_none()
            && self.uses.is_none()
            && self
                .effects
                .iter()
                .all(|effect| effect.start.is_none() && effect.breaks.is_empty())
            && self.entries.iter().enumerate().all(|(index, entry)| {
                !entry.starts_line
                    && entry.name.is_none()
                    && entry.qualified.breaks.is_empty()
                    && entry.group_name.is_none()
                    && entry.condition_arrow.is_none()
                    && entry.condition_value.is_none()
                    && !entry.fields.is_wrapped()
                    && (index == 0 || !entry.exit)
            })
    }
}

#[derive(Clone, Debug)]
enum SurfaceCall {
    Direct {
        mode: CallMode,
        operation: String,
        arguments: Vec<Expr>,
    },
    Method {
        receiver: Expr,
        method: String,
        arguments: Vec<Expr>,
        site: usize,
    },
    /// `await p.m(ā)`: the method form of an awaited operation ([U12]),
    /// which `take` of a future is. It is kept apart, so that a call is
    /// no larger for it.
    AwaitMethod(Box<AwaitedMethod>),
}

/// The parts of `await p.m(ā)`.
#[derive(Clone, Debug)]
struct AwaitedMethod {
    receiver: Expr,
    method: String,
    arguments: Vec<Expr>,
}

#[derive(Clone, Debug)]
enum SurfaceOperand {
    Call(SurfaceCall),
    AwaitNext(String),
    Expr(Expr),
    /// `Δ await first` and the lines of its operands ([U28]); the arms of
    /// the decision are the form's own, `cancelled`.
    First(Vec<FirstLine>),
}

/// The line of an operand of `await first` ([U28]): its site as written,
/// its operation, written without `await` (a `Call` of the mode `Await`
/// or `AwaitNext`), and its arms, on the line.
#[derive(Clone, Debug)]
struct FirstLine {
    line: u32,
    site: Option<String>,
    operand: SurfaceOperand,
    arms: Vec<SurfaceArm>,
}

impl SurfaceOperand {
    /// The lines of the operands of `await first`, and none for any other
    /// operand.
    fn first_lines(&self) -> &[FirstLine] {
        match self {
            Self::First(lines) => lines,
            _ => &[],
        }
    }
}

/// The arms of a decision in the order written: those of the operands of
/// `await first` ([U28]) before the decision's own.
fn written_arms<'a>(
    operand: &'a SurfaceOperand,
    arms: &'a [SurfaceArm],
) -> impl Iterator<Item = &'a SurfaceArm> {
    operand
        .first_lines()
        .iter()
        .flat_map(|first| &first.arms)
        .chain(arms)
}

/// The name of the site of an operand of `await first` that names none
/// ([U28], [U1]): that of its operation, `next` or `take`.
fn first_site(operand: &SurfaceOperand) -> String {
    match operand {
        SurfaceOperand::Call(SurfaceCall::Direct { operation, .. }) => operation.clone(),
        SurfaceOperand::Call(SurfaceCall::Method { method, .. }) => method.clone(),
        SurfaceOperand::Call(SurfaceCall::AwaitMethod(awaited)) => awaited.method.clone(),
        SurfaceOperand::AwaitNext(_) => "next".to_string(),
        SurfaceOperand::Expr(_) | SurfaceOperand::First(_) => {
            unreachable!("an operand of `await first` is a call or `next`")
        }
    }
}

#[derive(Clone, Debug)]
enum SurfaceItem {
    Blank,
    Comment(SourceComment),
    Stmt(SurfaceStmt),
    Label {
        inline: bool,
        mask: Mask,
        body: Vec<SurfaceStmt>,
    },
}

#[derive(Clone, Debug)]
enum Mask {
    Path {
        site: Option<String>,
        name: String,
        line: u32,
    },
    Not {
        site: Option<String>,
        name: String,
        line: u32,
    },
    And(Box<Mask>, Box<Mask>),
    Or(Box<Mask>, Box<Mask>),
}

impl Mask {
    fn line(&self) -> u32 {
        match self {
            Self::Path { line, .. } | Self::Not { line, .. } => *line,
            Self::And(left, _) | Self::Or(left, _) => left.line(),
        }
    }
}

#[derive(Clone, Debug)]
struct Pattern {
    mutable: bool,
    name: String,
    ty: Option<Type>,
}

#[derive(Clone, Debug)]
enum ArmTarget {
    None,
    /// `→ name` in a normal decision (`[U2]`), or `→ name` without payload in an adapter (`[U13]`).
    Name(String),
    /// `→ name { args }` in an adapter (`[U13]`).
    AdaptExit(String, Vec<Expr>),
    /// `→ ■` alone (`[U8]`).
    SameExit,
    /// `→ Terminator` or `→ forward ...` (`[U8]`).
    Stmt(Box<SurfaceStmt>),
    /// `→ { Stmt* }` (`[U8]`).
    Block(Vec<SurfaceStmt>),
    /// `→ e` in a decision that gives a value (`[U26]`).
    Value(Expr),
}

/// What a decision that gives a value writes (`[U26]`): `[~] x [: τ] := Δ …`,
/// `x ← Δ …` or `p ← Δ …`.
#[derive(Clone, Debug)]
enum ValueSlot {
    Bind {
        mutable: bool,
        name: String,
        ty: Option<Type>,
    },
    Assign(String),
    AssignPlace(Place),
}

impl ValueSlot {
    /// The statement that an arm giving `value` stands for, under the
    /// alternative of its arm.
    fn statement(&self, line: u32, value: Expr) -> SurfaceStmt {
        match self {
            Self::Bind { mutable, name, ty } => SurfaceStmt::Bind {
                line,
                mutable: *mutable,
                name: name.clone(),
                ty: ty.clone(),
                value,
            },
            Self::Assign(name) => SurfaceStmt::Assign {
                line,
                name: name.clone(),
                value,
            },
            Self::AssignPlace(target) => SurfaceStmt::AssignPlace {
                line,
                target: target.clone(),
                value,
            },
        }
    }
}

#[derive(Clone, Debug)]
struct SurfaceArm {
    line: u32,
    written_head: Option<String>,
    written: Option<String>,
    is_group: bool,
    name: String,
    patterns: Option<Vec<Pattern>>,
    target: ArmTarget,
}

#[derive(Clone, Debug)]
struct LeaveOut {
    name: String,
    value: Expr,
}

#[derive(Clone, Debug)]
struct LoopInvariant {
    /// Number of leading blank lines and comments before the obligation.
    leading: usize,
    line: u32,
    formula: Expr,
    written: Option<String>,
}

#[derive(Clone, Debug)]
enum SurfaceStmt {
    /// A multiline statement in a braced body, retained by the formatting parse.
    Written {
        line: u32,
        text: String,
        stmt: Box<SurfaceStmt>,
    },
    Blank,
    Comment(SourceComment),
    Bind {
        line: u32,
        mutable: bool,
        name: String,
        ty: Option<Type>,
        value: Expr,
    },
    Unpack {
        line: u32,
        struct_name: String,
        names: Vec<String>,
        value: Expr,
    },
    Capture {
        line: u32,
        mutable: bool,
        name: String,
        ty: Option<Type>,
        call: SurfaceCall,
    },
    Assign {
        line: u32,
        name: String,
        value: Expr,
    },
    AssignPlace {
        line: u32,
        target: Place,
        value: Expr,
    },
    Oblige {
        line: u32,
        formula: Expr,
    },
    Test {
        line: u32,
        inline: bool,
        condition: Expr,
        written_condition: Option<String>,
        written_inline: Option<String>,
        /// Where the condition is a chain of `∨` (or of `∧`): for each of
        /// its operators, whether it began a line of the text ([Y8]).
        breaks: Vec<bool>,
        body: Vec<SurfaceStmt>,
    },
    Decide {
        line: u32,
        vertical: bool,
        site: Option<String>,
        adapter: bool,
        operand: SurfaceOperand,
        // Only the formatter keeps this fragment. It never needs a growth capacity.
        written_operand: Option<Box<str>>,
        arms: Vec<SurfaceArm>,
        /// The name or place that the decision gives a value to (`[U26]`).
        gives: Option<ValueSlot>,
    },
    Forward {
        line: u32,
        call: SurfaceCall,
    },
    Call {
        line: u32,
        mode: CallMode,
        operation: String,
        arguments: Vec<Expr>,
    },
    Spawn {
        line: u32,
        operation: String,
        arguments: Vec<Expr>,
        set: String,
    },
    Cancel {
        line: u32,
        set: String,
    },
    MethodCall {
        line: u32,
        /// The slot takes the single result when this is a whole
        /// binding or assignment [U6, U20].
        gives: Option<ValueSlot>,
        receiver: Expr,
        method: String,
        arguments: Vec<Expr>,
        site: usize,
    },
    Loop {
        line: u32,
        name: String,
        parameters: Vec<LoopParameter>,
        invariant: Option<LoopInvariant>,
        body: Vec<SurfaceItem>,
    },
    /// `∀ x ∈ p`, `∀ i, x ∈ p`, `∀ k, v ∈ m`, `∀ x ∈ ▾v` and `∀ i ∈ a..b`
    /// ([U10]): one name or two, the collection (the start of a range), and
    /// the end of a range.
    ForAll {
        line: u32,
        names: Vec<String>,
        collection: Expr,
        until: Option<Expr>,
        body: Vec<SurfaceItem>,
    },
    Supervise {
        line: u32,
        boundary: String,
        arguments: Vec<Expr>,
    },
    Again {
        line: u32,
        name: String,
        arguments: Vec<Expr>,
    },
    Leave {
        line: u32,
        alternative: Option<String>,
        outputs: Vec<LeaveOut>,
    },
    Exit {
        line: u32,
        alternative: String,
        payload: Vec<Expr>,
    },
    ExitOutcome {
        line: u32,
        name: String,
    },
    Fault {
        line: u32,
        message: Expr,
        assumed: bool,
    },
    Terminate {
        line: u32,
        value: Option<Expr>,
    },
    Escalate {
        line: u32,
    },
    Recover {
        line: u32,
        loop_name: String,
    },
    Impossible {
        line: u32,
    },
}

struct Parser {
    plain_text: Option<Vec<char>>,
    tokens: Vec<Token>,
    pos: usize,
    allow_brace_literal: bool,
    /// Physical breaks within the input list read most recently ([Y1]).
    parameter_breaks: Vec<ParameterLayout>,
    /// The expressions, brackets and prefix operators that the parser is
    /// within ([G13]).
    nesting: usize,
    /// Whether the arms being read belong to a decision that gives a value,
    /// so that `→ e` is a value and not a route (`[U26]`).
    giving: bool,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Parser {
        Parser {
            plain_text: None,
            tokens,
            pos: 0,
            allow_brace_literal: true,
            parameter_breaks: Vec::new(),
            nesting: 0,
            giving: false,
        }
    }

    /// Keep a formatting buffer for braced statements in this declaration.
    fn declaration(text: &str, line: u32) -> Result<Self, Error> {
        let mut parser = Self::new(lex_fragment(text, line)?);
        if FORMAT_SOURCE.with(|source| source.borrow().is_some()) && text.contains('\n') {
            parser.plain_text = Some(text.chars().collect());
        }
        Ok(parser)
    }

    fn peek(&self) -> &Tok {
        &self.tokens[self.pos].tok
    }

    fn peek_next(&self) -> &Tok {
        &self.tokens[(self.pos + 1).min(self.tokens.len() - 1)].tok
    }

    fn line(&self) -> u32 {
        self.tokens[self.pos].line
    }

    /// Whether the next token begins a line of the text.
    fn starts_line(&self) -> bool {
        self.pos > 0 && self.tokens[self.pos].line != self.tokens[self.pos - 1].line
    }

    fn line_break(&self) -> Option<u32> {
        self.starts_line().then(|| self.line())
    }

    /// Source line of the last token consumed by a successful grammar rule.
    fn previous_line(&self) -> u32 {
        self.tokens[self.pos - 1].line
    }

    /// Whether the token just taken began a line of the text.
    fn previous_starts_line(&self) -> bool {
        self.pos > 1 && self.tokens[self.pos - 1].line != self.tokens[self.pos - 2].line
    }

    fn advance(&mut self) -> Tok {
        let tok = self.tokens[self.pos].tok.clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn eat(&mut self, expected: &Tok) -> bool {
        if self.peek() == expected {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: Tok, clause: &'static str, what: &str) -> Result<(), Error> {
        if self.eat(&expected) {
            Ok(())
        } else {
            fail(
                self.line(),
                clause,
                format!("expected {what}, found {}", describe_tok(self.peek())),
            )
        }
    }

    fn name(&mut self, clause: &'static str, what: &str) -> Result<String, Error> {
        match self.peek().clone() {
            Tok::Name(name) => {
                self.advance();
                Ok(name)
            }
            Tok::True if what == "an alternative" => {
                self.advance();
                Ok("true".to_string())
            }
            Tok::False if what == "an alternative" => {
                self.advance();
                Ok("false".to_string())
            }
            other => fail(
                self.line(),
                clause,
                format!("expected {what}, found {}", describe_tok(&other)),
            ),
        }
    }

    fn ty(&mut self, clause: &'static str) -> Result<Type, Error> {
        if self.eat(&Tok::Ref) {
            let mode = if self.eat(&Tok::Tilde) {
                BorrowMode::Exclusive
            } else {
                BorrowMode::Shared
            };
            let inner = self.map_ty(clause)?;
            return Ok(Type::Ref(mode, Box::new(inner)));
        }
        self.map_ty(clause)
    }

    fn map_ty(&mut self, clause: &'static str) -> Result<Type, Error> {
        let base = self.atom_ty(clause)?;
        if self.eat(&Tok::MapArrow) {
            let value = self.atom_ty(clause)?;
            return Ok(Type::Map(Box::new(base), Box::new(value)));
        }
        Ok(base)
    }

    fn atom_ty(&mut self, clause: &'static str) -> Result<Type, Error> {
        if self.eat(&Tok::LeftBracket) {
            let elem = self.map_ty(clause)?;
            self.expect(Tok::RightBracket, clause, "`]`")?;
            return Ok(Type::Vector(Box::new(elem)));
        }
        if self.eat(&Tok::Outcome) {
            self.expect(Tok::Less, clause, "`<` after `outcome`")?;
            let name = self.qname(clause, "an outcome name")?;
            self.expect(Tok::Greater, clause, "`>`")?;
            return Ok(Type::OutcomeNamed(name));
        }
        if let Tok::Name(name) = self.peek().clone() {
            if name == "vector" && self.peek_next() == &Tok::Less {
                self.advance();
                self.advance();
                let elem = self.map_ty(clause)?;
                self.expect(Tok::Greater, clause, "`>`")?;
                return Ok(Type::Vector(Box::new(elem)));
            }
            if name == "map" && self.peek_next() == &Tok::Less {
                self.advance();
                self.advance();
                let key = self.map_ty(clause)?;
                self.expect(Tok::Comma, clause, "`,`")?;
                let value = self.map_ty(clause)?;
                self.expect(Tok::Greater, clause, "`>`")?;
                return Ok(Type::Map(Box::new(key), Box::new(value)));
            }
            if name == "tasks" && self.peek_next() == &Tok::Less {
                self.advance();
                self.advance();
                let prod = self.qname(clause, "an async control name")?;
                self.expect(Tok::Greater, clause, "`>`")?;
                return Ok(Type::TasksNamed(prod));
            }
            if name == "box" && self.peek_next() == &Tok::Less {
                self.advance();
                self.advance();
                let inner = self.map_ty(clause)?;
                self.expect(Tok::Greater, clause, "`>`")?;
                return Ok(Type::Box(Box::new(inner)));
            }
            if name == "cell" && self.peek_next() == &Tok::Less {
                self.advance();
                self.advance();
                let inner = self.map_ty(clause)?;
                self.expect(Tok::Greater, clause, "`>`")?;
                return Ok(Type::Cell(Box::new(inner)));
            }
            // The two ends of a link (core, [E-Promise]): types only
            // before `<`, as `cell` and `box` are.
            if (name == "promise" || name == "future") && self.peek_next() == &Tok::Less {
                let promise = name == "promise";
                self.advance();
                self.advance();
                let inner = Box::new(self.map_ty(clause)?);
                self.expect(Tok::Greater, clause, "`>`")?;
                return Ok(if promise {
                    Type::Promise(inner)
                } else {
                    Type::Future(inner)
                });
            }
        }
        let name = self.name(clause, "a type")?;
        if let Some(ty) = Type::from_name(&name) {
            return Ok(ty);
        }
        // `a.t`, a type of the module imported as `a` ([U22]); the reading of
        // the qualified name is left to the modules of the program.
        let name = if self.peek() == &Tok::Dot && matches!(self.peek_next(), Tok::Name(_)) {
            self.advance();
            let member = self.name(clause, "a type")?;
            format!("{name}.{member}")
        } else {
            name
        };
        if self.eat(&Tok::Less) {
            return self.type_arguments(name, clause);
        }
        Ok(Type::Named(name))
    }

    /// `< (name [: Bound]),* >` after the name of a declaration, or nothing
    /// ([U24], [U29]).
    fn generics(&mut self) -> Result<Vec<Generic>, Error> {
        let mut out: Vec<Generic> = Vec::new();
        let mut open_break = self.line_break();
        if !self.eat(&Tok::Less) {
            return Ok(out);
        }
        loop {
            let line = self.line();
            let name_break = self.line_break();
            let name = self.name("U24", "a type parameter")?;
            if Type::from_name(&name).is_some() {
                return fail(
                    line,
                    "U24",
                    format!("`{name}` is a built-in type, not a parameter"),
                );
            }
            if out.iter().any(|generic| generic.name == name) {
                return fail(
                    line,
                    "U24",
                    format!("the type parameter `{name}` is listed twice"),
                );
            }
            let colon_break = (self.peek() == &Tok::Colon)
                .then(|| self.line_break())
                .flatten();
            let (kind, bound, bound_layout) = if self.eat(&Tok::Colon) {
                self.bound()?
            } else {
                (None, None, NameLayout::default())
            };
            out.push(Generic {
                name,
                kind,
                bound,
                name_break,
                open_break: open_break.take(),
                colon_break,
                bound_layout,
                end_break: self.line_break(),
            });
            if self.eat(&Tok::Greater) {
                return Ok(out);
            }
            self.expect(Tok::Comma, "U24", "`,` or `>`")?;
        }
    }

    /// `Bound ::= Kind | [Kind +] QName` ([U29]), with the line of each part
    /// that begins one.
    fn bound(&mut self) -> Result<(Option<Kind>, Option<String>, NameLayout), Error> {
        let start = self.pos;
        let kind = self.kind_bound();
        let bound = if kind.is_none() || self.eat(&Tok::Plus) {
            if kind.is_some() && self.peek_kind().is_some() {
                return fail(self.line(), "U29", "a bound names one kind");
            }
            Some(self.qname("U24", "a trait")?)
        } else {
            None
        };
        if self.peek() == &Tok::Plus {
            return fail(
                self.line(),
                "U29",
                "a bound is a kind, a trait, or a kind before one trait: `copy + t`",
            );
        }
        let mut layout = NameLayout {
            start: (self.tokens[start - 1].line != self.tokens[start].line)
                .then_some(self.tokens[start].line),
            breaks: Vec::new(),
        };
        // The parts as `written_bound` writes them: a space on both sides of
        // the `+`, and none at a dot.
        let mut at = 0;
        for pair in self.tokens[start..self.pos].windows(2) {
            at += match &pair[0].tok {
                Tok::Name(name) => name.len(),
                _ => 1,
            };
            if pair[0].tok == Tok::Plus || pair[1].tok == Tok::Plus {
                at += 1;
            }
            if pair[0].line != pair[1].line {
                layout.breaks.push((at, pair[1].line));
            }
        }
        Ok((kind, bound, layout))
    }

    /// The kind that the next token names in a bound: `copy` or `drop`,
    /// which are no reserved words, where no dot follows ([U29]).
    fn peek_kind(&self) -> Option<Kind> {
        match self.peek() {
            Tok::Name(word) if self.peek_next() != &Tok::Dot => bound_kind(word),
            _ => None,
        }
    }

    fn kind_bound(&mut self) -> Option<Kind> {
        let kind = self.peek_kind();
        if kind.is_some() {
            self.advance();
        }
        kind
    }

    /// `< Type,* >` after the name of a generic struct or variant ([U24]).
    fn type_arguments(&mut self, name: String, clause: &'static str) -> Result<Type, Error> {
        let mut arguments = Vec::new();
        loop {
            arguments.push(self.ty(clause)?);
            if self.eat(&Tok::Greater) {
                return Ok(Type::Applied(name, arguments));
            }
            self.expect(Tok::Comma, clause, "`,` or `>`")?;
        }
    }

    /// Match each dot in a formatted name or type with its parsed dot. Type
    /// constructors and delimiters can precede or separate qualified names.
    fn name_layout(&self, start: usize, name: &str) -> NameLayout {
        let tokens = &self.tokens[start..self.pos];
        let first = tokens[0].line;
        let dots = tokens.windows(3).filter(|triple| triple[1].tok == Tok::Dot);
        let mut breaks = Vec::new();
        for ((at, _), triple) in name.match_indices('.').zip(dots) {
            if triple[0].line != triple[1].line {
                breaks.push((at, triple[1].line));
            }
            if triple[1].line != triple[2].line {
                breaks.push((at + 1, triple[2].line));
            }
        }
        NameLayout {
            start: (start > 0 && self.tokens[start - 1].line != first).then_some(first),
            breaks,
        }
    }

    fn qname(&mut self, clause: &'static str, what: &str) -> Result<String, Error> {
        let mut out = self.name(clause, what)?;
        while self.eat(&Tok::Dot) {
            let part = self.name(clause, what)?;
            out.push('.');
            out.push_str(&part);
        }
        Ok(out)
    }

    fn parameters(&mut self, clause: &'static str) -> Result<Vec<Parameter>, Error> {
        Ok(self.marked_parameters(clause, false)?.0)
    }

    /// Parameters, and the names of those that are marked `~`, which a named
    /// boundary alone may mark ([G12]).
    fn marked_parameters(
        &mut self,
        clause: &'static str,
        may_mark: bool,
    ) -> Result<(Vec<Parameter>, Vec<String>), Error> {
        let mut out = Vec::new();
        let mut marked = Vec::new();
        let mut breaks = Vec::new();
        self.expect(Tok::LeftParen, clause, "`(`")?;
        while !self.eat(&Tok::RightParen) {
            if !out.is_empty() {
                self.expect(Tok::Comma, clause, "`,`")?;
            }
            // A mark that begins a line begins it for its name.
            let (line, started) = (self.line(), self.line_break());
            let mark = may_mark && self.eat(&Tok::Tilde);
            if !mark && self.peek() == &Tok::Tilde {
                return fail(
                    line,
                    "W4",
                    "only a parameter of a named boundary may be marked `~`",
                );
            }
            let (name, mut written) = self.typed_name(clause, "a parameter name")?;
            if mark {
                written.line = line;
                written.name = started;
                marked.push(name.clone());
            }
            breaks.push(written);
            let ty = self.parameter_ty(clause)?;
            out.push(Parameter {
                name,
                ty,
                origins: Vec::new(),
            });
        }
        self.parameter_breaks = breaks;
        Ok((out, marked))
    }

    /// The type of a parameter: a type, or a callable type ([U27]), `τ → τ`
    /// with one parameter, `(τ̄) → τ` with several or none, or `(τ̄) ■ K`.
    /// Which parameters may have a callable type is the core's ([W14]).
    fn parameter_ty(&mut self, clause: &'static str) -> Result<Type, Error> {
        let line = self.line();
        if self.eat(&Tok::LeftParen) {
            let mut parameters = Vec::new();
            while !self.eat(&Tok::RightParen) {
                if !parameters.is_empty() {
                    self.expect(Tok::Comma, "U27", "`,`")?;
                }
                parameters.push(self.ty("U27")?);
            }
            let result = if self.eat(&Tok::Arrow) {
                CallableResult::Function(self.ty("U27")?)
            } else if self.eat(&Tok::Exit) {
                CallableResult::Control(self.callable_contract()?)
            } else {
                return fail(
                    line,
                    "U27",
                    "expected `→` or `■` after the parameter types of a callable type",
                );
            };
            return Ok(Type::Callable(Box::new(Callable { parameters, result })));
        }
        let ty = self.ty(clause)?;
        if self.eat(&Tok::Arrow) {
            let result = CallableResult::Function(self.ty("U27")?);
            return Ok(Type::Callable(Box::new(Callable {
                parameters: vec![ty],
                result,
            })));
        }
        if self.peek() == &Tok::Exit {
            return fail(
                line,
                "U27",
                "a control type writes its parameter types in brackets: `(τ̄) ■ K`",
            );
        }
        Ok(ty)
    }

    /// The contract of a control type after its `■`: its alternatives, each
    /// with the names and the types of its payload, and nothing else ([U27],
    /// [W14]): no condition, no outcome group and no declared outcome.
    fn callable_contract(&mut self) -> Result<CallableAlternatives, Error> {
        let mut alternatives: CallableAlternatives = Vec::new();
        loop {
            let line = self.line();
            if self.peek() == &Tok::Ellipsis {
                return fail(
                    line,
                    "U27",
                    "a control type lists its alternatives; it includes no outcome group",
                );
            }
            let name = self.name("U27", "an alternative")?;
            if alternatives.iter().any(|(listed, _)| *listed == name) {
                return fail(
                    line,
                    "U27",
                    format!("the control type lists `{name}` twice"),
                );
            }
            let (fields, _) = self.fields_with_origins("U27", false)?;
            if self.peek() == &Tok::When {
                return fail(self.line(), "W14", "a control type has no condition");
            }
            alternatives.push((
                name,
                fields
                    .into_iter()
                    .map(|field| (field.name, field.ty))
                    .collect(),
            ));
            if !self.eat(&Tok::Bar) {
                break;
            }
        }
        Ok(alternatives)
    }

    /// Called just after `parameters` has consumed its closing parenthesis.
    fn parameters_wrapped(&self) -> bool {
        self.previous_starts_line()
            || self
                .parameter_breaks
                .iter()
                .any(ParameterLayout::is_wrapped)
    }

    fn contingency_parameter(&mut self, layout: &mut BoundaryLayout) -> Result<Parameter, Error> {
        let line = self.line();
        layout.message_open = self.line_break();
        let parameters = self.parameters("G12")?;
        layout.message_close_line = self.previous_line();
        let Ok([message]) = <[Parameter; 1]>::try_from(parameters) else {
            return fail(
                line,
                "G12",
                "`contingency` takes exactly one message parameter `(m: string)`",
            );
        };
        if message.ty != Type::String {
            return fail(
                line,
                "G12",
                format!(
                    "the message parameter of a `contingency` must have type `string`, found `{}`",
                    format_surface_type(&message.ty)
                ),
            );
        }
        layout.message_parameter = self.parameter_breaks[0];
        layout.message_wrapped = self.parameters_wrapped();
        Ok(message)
    }

    fn is_field_list_ahead(&self) -> bool {
        if self.peek() != &Tok::LeftBrace {
            return false;
        }
        let get = |offset: usize| &self.tokens[(self.pos + offset).min(self.tokens.len() - 1)].tok;
        if get(1) == &Tok::RightBrace {
            return true;
        }
        matches!(get(1), Tok::Name(_)) && get(2) == &Tok::Colon
    }

    /// An origin of a payload field: a parameter `y`, or `y.*`, the shared
    /// borrows of the view behind `y` ([T4]).
    fn origin_name(&mut self, clause: &'static str) -> Result<String, Error> {
        let name = self.name(clause, "an origin parameter name")?;
        if self.peek() == &Tok::Dot
            && self.tokens.get(self.pos + 1).map(|t| &t.tok) == Some(&Tok::Star)
        {
            self.advance();
            self.advance();
            return Ok(format!("{name}.*"));
        }
        Ok(name)
    }

    fn eat_origin_keyword(&mut self) -> bool {
        if self.eat(&Tok::In) {
            return true;
        }
        if matches!(self.peek(), Tok::Name(w) if w == "from") {
            self.advance();
            return true;
        }
        false
    }

    /// A separator at the start of a line belongs to the following alternative.
    fn alternative_starts_line(&self) -> bool {
        self.starts_line()
            || (self.previous_starts_line()
                && matches!(self.tokens[self.pos - 1].tok, Tok::Bar | Tok::Comma))
    }

    fn variant_constructor(&mut self) -> Result<SurfaceConstructor, Error> {
        let line = self.line();
        let continued = self.alternative_starts_line();
        let name = self.name("G4b", "a constructor name")?;
        let (fields, layout) = self.fields_with_origins("G4b", false)?;
        Ok(SurfaceConstructor {
            line,
            continued,
            ctor: VariantConstructor { name, fields },
            layout,
        })
    }

    /// Called just after the declaration name, before parameters and delimiters.
    fn declaration_head(&self) -> DeclarationHead {
        let breaks = self.tokens[..self.pos]
            .windows(2)
            .enumerate()
            .filter(|(_, words)| words[0].line != words[1].line)
            .map(|(index, words)| (index + 1, words[1].line))
            .collect();
        DeclarationHead { breaks }
    }

    /// Read the name and colon shared by typed fields, up to the start of the type.
    fn typed_name(
        &mut self,
        clause: &'static str,
        expected: &str,
    ) -> Result<(String, ParameterLayout), Error> {
        let line = self.line();
        let name_break = self.line_break();
        let name = self.name(clause, expected)?;
        let colon = self.line_break();
        self.expect(Tok::Colon, clause, "`:`")?;
        Ok((
            name,
            ParameterLayout {
                line,
                name: name_break,
                colon,
                ty: self.line_break(),
            },
        ))
    }

    fn fields_with_origins(
        &mut self,
        clause: &'static str,
        allow_origins: bool,
    ) -> Result<(Vec<Parameter>, FieldListLayout), Error> {
        let mut out = Vec::new();
        let mut layout = FieldListLayout::default();
        if self.is_field_list_ahead() && self.eat(&Tok::LeftBrace) {
            layout.open = self
                .previous_starts_line()
                .then(|| self.tokens[self.pos - 1].line);
            while !self.eat(&Tok::RightBrace) {
                if !out.is_empty() {
                    self.expect(Tok::Comma, clause, "`,`")?;
                }
                let (name, written) = self.typed_name(clause, "a field name")?;
                layout.fields.push(written);
                let ty = self.ty(clause)?;
                let mut origins = Vec::new();
                let mut origin_layout = OriginLayout::default();
                let marker = self.line_break();
                if allow_origins && self.eat_origin_keyword() {
                    origin_layout.marker = marker;
                    origin_layout.names.push(self.line_break());
                    origins.push(self.origin_name(clause)?);
                    while self.peek() == &Tok::Comma {
                        let next1 = &self.tokens[(self.pos + 1).min(self.tokens.len() - 1)].tok;
                        let next2 = &self.tokens[(self.pos + 2).min(self.tokens.len() - 1)].tok;
                        if matches!(next1, Tok::Name(_)) && next2 != &Tok::Colon {
                            self.advance();
                            origin_layout.names.push(self.line_break());
                            origins.push(self.origin_name(clause)?);
                        } else {
                            break;
                        }
                    }
                }
                if allow_origins {
                    layout.origins.push(origin_layout);
                }
                out.push(Parameter { name, ty, origins });
            }
            layout.close_line = Some(self.previous_line());
            layout.close_starts_line = self.previous_starts_line();
        }
        Ok((out, layout))
    }

    fn outcome_alt(&mut self) -> Result<OutcomeAlt, Error> {
        let line = self.line();
        let continued = self.alternative_starts_line();
        let name = self.name("G2", "an alternative")?;
        let (fields, layout) = self.fields_with_origins("G2", false)?;
        let status_arrow = (self.peek() == &Tok::MapsTo)
            .then(|| self.line_break())
            .flatten();
        let mut status_number = None;
        let status = if self.eat(&Tok::MapsTo) {
            status_number = self.line_break();
            match self.peek().clone() {
                Tok::Number(digits) => {
                    self.advance();
                    Some(digits)
                }
                _ => {
                    return fail(
                        self.line(),
                        "G4",
                        "`↦` on an outcome alternative requires an exit status number",
                    );
                }
            }
        } else {
            None
        };
        Ok(OutcomeAlt {
            line,
            continued,
            layout,
            alt: Alternative {
                name,
                fields,
                condition: None,
            },
            status,
            status_arrow,
            status_number,
        })
    }

    /// The entries after a `■`, and for each whether a `■` comes before it
    /// and whether it began a line ([`SignatureLayout`]); `opens_line` says
    /// whether the `■` did.
    fn contract_entries(
        &mut self,
        into: &mut Vec<SurfaceContractEntry>,
        layout: &mut Vec<ContractEntryLayout>,
        opens_line: bool,
    ) -> Result<(), Error> {
        let braced = self.eat(&Tok::LeftBrace);
        let mut opens = (true, opens_line);
        loop {
            let mut written = ContractEntryLayout {
                name: self.line_break(),
                exit: opens.0,
                starts_line: opens.1,
                ..Default::default()
            };
            let line = self.line();
            if self.eat(&Tok::Ellipsis) {
                written.group_name = self.line_break();
                let start = self.pos;
                let group = self.qname("G2", "an outcome group name")?;
                written.qualified = self.name_layout(start, &group);
                into.push(SurfaceContractEntry::Group(group, line));
            } else {
                let start = self.pos;
                let mut name = self.name("G1", "an alternative")?;
                // `■ a.o`: the outcome `o` of the module imported as `a`
                // ([G2], [U22]).
                if self.peek() == &Tok::Dot && matches!(self.peek_next(), Tok::Name(_)) {
                    self.advance();
                    name = format!("{name}.{}", self.name("G1", "an outcome name")?);
                    written.qualified = self.name_layout(start, &name);
                }
                let (fields, field_layout) = self.fields_with_origins("G1", true)?;
                written.fields = field_layout;
                if self.eat(&Tok::MapsTo) {
                    return fail(
                        self.line(),
                        "G4",
                        "`↦` belongs on an `outcome` declaration, not a control contract",
                    );
                }
                let condition = if self.peek() == &Tok::When {
                    written.condition_arrow = self.line_break();
                    self.advance();
                    written.condition_value = self.line_break();
                    Some(self.expr()?)
                } else {
                    None
                };
                into.push(SurfaceContractEntry::Alt(
                    Alternative {
                        name,
                        fields,
                        condition,
                    },
                    line,
                ));
            }
            written.end_line = self.previous_line();
            layout.push(written);
            opens = (false, self.starts_line());
            if !self.eat(&Tok::Bar) {
                break;
            }
        }
        if braced {
            self.expect(Tok::RightBrace, "G1", "`}`")?;
        }
        Ok(())
    }

    fn precondition(&mut self) -> Result<(Option<Expr>, PreconditionLayout), Error> {
        let marker = self.line_break();
        if !self.eat(&Tok::Oblige) {
            return Ok((None, PreconditionLayout::default()));
        }
        let predicate = self.line_break();
        let expression = self.expr()?;
        Ok((
            Some(expression),
            PreconditionLayout {
                marker,
                predicate,
                end_line: self.previous_line(),
            },
        ))
    }

    fn mask(&mut self) -> Result<Mask, Error> {
        let mut left = self.mask_and()?;
        while self.eat(&Tok::Or) {
            left = Mask::Or(Box::new(left), Box::new(self.mask_and()?));
        }
        Ok(left)
    }

    fn mask_and(&mut self) -> Result<Mask, Error> {
        let mut left = self.mask_atom()?;
        while self.eat(&Tok::And) {
            left = Mask::And(Box::new(left), Box::new(self.mask_atom()?));
        }
        Ok(left)
    }

    fn mask_atom(&mut self) -> Result<Mask, Error> {
        let line = self.line();
        if self.eat(&Tok::Not) {
            if self.peek() == &Tok::LeftParen {
                return fail(
                    line,
                    "G5",
                    "`¬` in a mask applies to a single path, not a parenthesized mask",
                );
            }
            let (site, name) = self.path_atom()?;
            return Ok(Mask::Not { site, name, line });
        }
        if self.eat(&Tok::LeftParen) {
            let inner = self.mask()?;
            self.expect(Tok::RightParen, "G5", "`)`")?;
            return Ok(inner);
        }
        let (site, name) = self.path_atom()?;
        Ok(Mask::Path { site, name, line })
    }

    fn path_atom(&mut self) -> Result<(Option<String>, String), Error> {
        let first = self.name("G5", "a path name")?;
        if self.eat(&Tok::Dot) {
            let second = self.name("G5", "an alternative name")?;
            Ok((Some(first), second))
        } else {
            Ok((None, first))
        }
    }

    fn expr(&mut self) -> Result<Expr, Error> {
        self.nesting += 1;
        let expr = self.nested(|parser| parser.conditional());
        self.nesting -= 1;
        let expr = expr?;
        if self.nesting == 0 {
            self.within_depth(&expr)?;
        }
        Ok(expr)
    }

    /// `read` within one more level of [`MAX_BRACKETS`], counted in
    /// `nesting` by the caller ([G13]).
    fn nested(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        if self.nesting > MAX_BRACKETS + 1 {
            return fail(
                self.line(),
                "G13",
                format!(
                    "an expression holds more than {MAX_BRACKETS} brackets and prefix operators nested in one another"
                ),
            );
        }
        read(self)
    }

    /// The tree of `expr` is at most [`MAX_EXPRESSION_DEPTH`] deep ([G13]).
    fn within_depth(&self, expr: &Expr) -> Result<(), Error> {
        if expr_depth(expr) > MAX_EXPRESSION_DEPTH {
            return fail(
                self.line(),
                "G13",
                format!("an expression is a tree more than {MAX_EXPRESSION_DEPTH} deep"),
            );
        }
        Ok(())
    }

    /// For an expression read from the token at `start` that is a chain of
    /// `∨` (or of `∧`), whether each operator of the chain began a line of
    /// the text. The operators of the chain are those outside brackets:
    /// `∨` binds least, and `∧` is the chain only where no `∨` stands there.
    fn chain_breaks(&self, start: usize, expr: &Expr) -> Vec<bool> {
        let operator = match expr {
            Expr::Binary(Binary::Or, _, _) => Tok::Or,
            Expr::Binary(Binary::And, _, _) => Tok::And,
            _ => return Vec::new(),
        };
        let mut depth = 0usize;
        let mut breaks = Vec::new();
        for index in start..self.pos {
            match &self.tokens[index].tok {
                Tok::LeftParen | Tok::LeftBracket | Tok::LeftBrace => depth += 1,
                Tok::RightParen | Tok::RightBracket | Tok::RightBrace => {
                    depth = depth.saturating_sub(1);
                }
                tok if depth == 0 && *tok == operator => {
                    breaks
                        .push(index > 0 && self.tokens[index].line != self.tokens[index - 1].line);
                }
                _ => {}
            }
        }
        breaks
    }

    fn binary_op(&self) -> Option<Binary> {
        Some(match self.peek() {
            Tok::Or => Binary::Or,
            Tok::And => Binary::And,
            Tok::Equal => Binary::Equal,
            Tok::NotEqual => Binary::NotEqual,
            Tok::Less => Binary::Less,
            Tok::LessEqual => Binary::LessEqual,
            Tok::Greater => Binary::Greater,
            Tok::GreaterEqual => Binary::GreaterEqual,
            Tok::Plus => Binary::Add,
            Tok::Minus => Binary::Subtract,
            Tok::Star => Binary::Multiply,
            Tok::Slash => Binary::Divide,
            Tok::Mod => Binary::Remainder,
            Tok::WrapPlus => Binary::WrapAdd,
            Tok::WrapMinus => Binary::WrapSubtract,
            Tok::WrapStar => Binary::WrapMultiply,
            Tok::SatPlus => Binary::SatAdd,
            Tok::SatMinus => Binary::SatSubtract,
            Tok::SatStar => Binary::SatMultiply,
            _ => return None,
        })
    }

    /// `? e₁ → e₂ │ e₃` ([G8], core [E-Cond]), the select `‽ e₁ → e₂ │ e₃`
    /// (core [E-Select]), or an operator expression. A conditional or a
    /// select in the condition or the first branch is bracketed; the second
    /// branch may be one, which chains. One in an operand of an operator is
    /// bracketed too.
    fn conditional(&mut self) -> Result<Expr, Error> {
        let choice = if self.eat(&Tok::Test) {
            crate::typed::Choice::Branch
        } else if self.eat(&Tok::Select) {
            crate::typed::Choice::Select
        } else {
            return self.binary(1);
        };
        let condition = self.binary(1)?;
        self.expect(Tok::Arrow, "G8", "`→` after the condition of a conditional")?;
        let chosen = self.binary(1)?;
        self.expect(
            Tok::Bar,
            "G8",
            "`│` before the second branch of a conditional",
        )?;
        let other = self.nested(|parser| parser.conditional())?;
        let expr = Expr::Cond(
            choice,
            Box::new(condition),
            Box::new(chosen),
            Box::new(other),
        );
        self.within_depth(&expr)?;
        Ok(expr)
    }

    fn binary(&mut self, level: u8) -> Result<Expr, Error> {
        if level > 5 {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(op) = self.binary_op() {
            if op.level() != level {
                break;
            }
            self.advance();
            let right = self.binary(level + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
            // A chain grows without the parser's recursion: its depth is
            // held to [G13] as it grows, so that no tree is built deeper.
            self.within_depth(&left)?;
            if level == 3 {
                if self.binary_op().is_some_and(|next| next.level() == 3) {
                    return fail(self.line(), "G8", "comparisons do not chain; use `∧`");
                }
                break;
            }
        }
        Ok(left)
    }

    fn brace_looks_like_arms(&self) -> bool {
        if self.peek() != &Tok::LeftBrace {
            return false;
        }
        let mut depth = 0i32;
        for tok in &self.tokens[self.pos..] {
            match tok.tok {
                Tok::LeftBrace | Tok::LeftParen | Tok::LeftBracket => depth += 1,
                Tok::RightBrace | Tok::RightParen | Tok::RightBracket => {
                    depth -= 1;
                    if depth == 0 {
                        return false;
                    }
                }
                // A conditional or a select opens an expression in a
                // field. Its arrow and bar belong to that expression.
                Tok::Test | Tok::Select if depth == 1 => return false,
                Tok::Arrow | Tok::Bar | Tok::Ellipsis if depth == 1 => return true,
                Tok::End => return false,
                _ => {}
            }
        }
        false
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        if matches!(
            self.peek(),
            Tok::Not | Tok::Minus | Tok::Move | Tok::Ref | Tok::Tilde
        ) {
            self.nesting += 1;
            let expr = self.nested(Self::prefixed);
            self.nesting -= 1;
            return expr;
        }
        self.operand()
    }

    /// A prefix operator and its operand.
    fn prefixed(&mut self) -> Result<Expr, Error> {
        if self.eat(&Tok::Not) {
            return Ok(Expr::Unary(Unary::Not, Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Minus) {
            return Ok(Expr::Unary(Unary::Negate, Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Move) {
            return Ok(Expr::Move(Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Ref) {
            let mode = if self.eat(&Tok::Tilde) {
                BorrowMode::Exclusive
            } else {
                BorrowMode::Shared
            };
            return Ok(Expr::Borrow(mode, Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Tilde) {
            return Ok(Expr::Borrow(BorrowMode::Exclusive, Box::new(self.unary()?)));
        }
        unreachable!("a prefix operator")
    }

    /// An expression without a prefix operator.
    fn operand(&mut self) -> Result<Expr, Error> {
        let base = match self.peek().clone() {
            Tok::Number(digits) => {
                self.advance();
                Expr::Integer(Int::parse(&digits).expect("digits"))
            }
            Tok::Float(text) => {
                self.advance();
                Expr::Float(text)
            }
            Tok::True => {
                self.advance();
                Expr::Boolean(true)
            }
            Tok::False => {
                self.advance();
                Expr::Boolean(false)
            }
            Tok::StringLit(s) => {
                self.advance();
                Expr::String(s)
            }
            Tok::Interpolation { parts, written } => {
                self.advance();
                interpolation::expression(parts, written, self.nesting)?
            }
            Tok::EmptyMap => {
                self.advance();
                Expr::EmptyMap
            }
            Tok::LeftBracket => {
                self.advance();
                let mut items = Vec::new();
                while !self.eat(&Tok::RightBracket) {
                    if !items.is_empty() {
                        self.expect(Tok::Comma, "G8", "`,`")?;
                    }
                    items.push(self.expr()?);
                }
                Expr::Vector(items)
            }
            Tok::LeftParen => {
                self.advance();
                let inner = self.expr()?;
                self.expect(Tok::RightParen, "G8", "`)`")?;
                inner
            }
            Tok::Name(name) => {
                self.advance();
                let next = &self.tokens[self.pos];
                if name == "map"
                    && next.tok == Tok::LeftBrace
                    && !next.first_on_line
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .is_some_and(|t| t.tok == Tok::RightBrace)
                {
                    self.advance();
                    self.advance();
                    Expr::EmptyMap
                } else if name == "box" && next.tok == Tok::LeftParen && !next.first_on_line {
                    self.advance();
                    let arg = self.expr()?;
                    self.expect(Tok::RightParen, "G8", "`)`")?;
                    Expr::Box(Box::new(arg))
                } else if name == "old" && next.tok == Tok::LeftParen && !next.first_on_line {
                    self.advance();
                    let var = self.name("W7", "a parameter name")?;
                    self.expect(Tok::RightParen, "G8", "`)`")?;
                    Expr::Old(var)
                } else if name == "tasks" && next.tok == Tok::LeftParen && !next.first_on_line {
                    self.advance();
                    self.expect(Tok::RightParen, "G8", "`)`")?;
                    Expr::TasksEmpty(String::new())
                } else if next.tok == Tok::LeftParen && !next.first_on_line {
                    Expr::Call(name, self.arguments()?)
                } else if self.allow_brace_literal
                    && next.tok == Tok::LeftBrace
                    && !next.first_on_line
                    && !self.brace_looks_like_arms()
                {
                    Expr::Struct(name, self.payload()?)
                } else {
                    Expr::Name(name)
                }
            }
            other => {
                return fail(
                    self.line(),
                    "G8",
                    format!("expected an expression, found {}", describe_tok(&other)),
                );
            }
        };
        self.postfix(base)
    }

    fn postfix(&mut self, mut base: Expr) -> Result<Expr, Error> {
        loop {
            let tok = &self.tokens[self.pos];
            if tok.first_on_line {
                break;
            }
            if tok.tok == Tok::Dot {
                self.advance();
                let line = self.line();
                let field = self.name("G8", "a field or method name")?;
                let next = &self.tokens[self.pos];
                if next.tok == Tok::LeftParen && !next.first_on_line {
                    let args = self.arguments()?;
                    if field == "len" && args.is_empty() {
                        base = Expr::Len(Box::new(base));
                    } else if field == "clone" && args.is_empty() {
                        base = Expr::Clone(Box::new(base));
                    } else if field == "trim" && args.is_empty() {
                        base = Expr::Call(TRIM_METHOD.to_string(), vec![base]);
                    } else if field == "count" && args.is_empty() {
                        let Expr::Name(var) = base else {
                            return fail(line, "U19", "`count()` applies to a task set variable");
                        };
                        base = Expr::Count(var);
                    } else if let Expr::Name(head) = &base {
                        // `a.f(ē)`: a function of the module imported as `a`
                        // ([U22]). Where `a` is no import, the modules of the
                        // program refuse it by [U12].
                        base = Expr::Call(format!("{head}.{field}"), args);
                    } else {
                        return fail(
                            line,
                            "U12",
                            format!("`{field}` is not a built-in method callable in an expression"),
                        );
                    }
                } else if self.allow_brace_literal
                    && next.tok == Tok::LeftBrace
                    && !next.first_on_line
                    && !self.brace_looks_like_arms()
                    && let Expr::Name(vname) = base
                {
                    let args = self.payload()?;
                    base = Expr::Variant(vname, field, args);
                } else if self.allow_brace_literal
                    && next.tok == Tok::LeftBrace
                    && !next.first_on_line
                    && !self.brace_looks_like_arms()
                    && let Expr::Field(inner, variant) = &base
                    && let Expr::Name(head) = inner.as_ref()
                {
                    // `a.V.c {ē}`: a constructor of a variant of the module
                    // imported as `a` ([U22]).
                    let qualified = format!("{head}.{variant}");
                    let args = self.payload()?;
                    base = Expr::Variant(qualified, field, args);
                } else {
                    base = Expr::Field(Box::new(base), field);
                }
            } else if tok.tok == Tok::LeftBracket {
                self.advance();
                let idx = self.expr()?;
                // `p[e₁..e₂]`, the range of a slice ([E-Slice] of the core).
                if self.eat(&Tok::Ellipsis) {
                    let to = self.expr()?;
                    self.expect(Tok::RightBracket, "G8", "`]`")?;
                    base = Expr::Slice(Box::new(base), Box::new(idx), Box::new(to));
                } else {
                    self.expect(Tok::RightBracket, "G8", "`]`")?;
                    base = Expr::Index(Box::new(base), Box::new(idx));
                }
            } else {
                break;
            }
            // Fields and indexes grow a tree as a chain of operators does.
            self.within_depth(&base)?;
        }
        Ok(base)
    }

    fn try_parse_method_call(&mut self) -> Result<Option<SurfaceCall>, Error> {
        self.method_from(self.nesting)
    }

    /// Keep a whole call as a method even with parentheses around
    /// the receiver or the call. A suffix such as in `(v.len()) + 1`
    /// sends the entire expression back to the expression reader.
    fn whole_method(&mut self) -> Result<Option<SurfaceCall>, Error> {
        if self.peek() != &Tok::LeftParen {
            return self.try_parse_method_call();
        }
        let saved = self.pos;
        let outer = self.nesting;
        while self.eat(&Tok::LeftParen) {
            self.nesting += 1;
        }
        // Leave deeper trees to the ordinary [G13] check. A name
        // followed by `(` may be a special form such as `old`.
        let call = if self.nesting <= MAX_BRACKETS
            && matches!(self.peek(), Tok::Name(_))
            && matches!(
                self.peek_next(),
                Tok::Dot | Tok::LeftBracket | Tok::RightParen
            ) {
            self.method_from(outer)
        } else {
            Ok(None)
        };
        self.nesting = outer;
        if !matches!(call, Ok(Some(_))) {
            self.pos = saved;
        }
        call
    }

    fn close_groups(&mut self, outer: usize) {
        while self.nesting > outer && self.eat(&Tok::RightParen) {
            self.nesting -= 1;
        }
    }

    fn method_from(&mut self, outer: usize) -> Result<Option<SurfaceCall>, Error> {
        let saved = self.pos;
        if !matches!(self.peek(), Tok::Name(_)) {
            return Ok(None);
        }
        let Tok::Name(first) = self.advance() else {
            unreachable!();
        };
        let mut base = Expr::Name(first.clone());
        // A receiver that is a call, as a conversion `u64(w)` is: the grammar
        // takes any expression before `.m(ā)` ([U12]).
        if self.peek() == &Tok::LeftParen && !self.tokens[self.pos].first_on_line {
            let args = self.arguments()?;
            if self.peek() != &Tok::Dot || self.tokens[self.pos].first_on_line {
                self.pos = saved;
                return Ok(None);
            }
            base = Expr::Call(first, args);
        }
        loop {
            self.close_groups(outer);
            if self.tokens[self.pos].first_on_line {
                break;
            }
            if self.eat(&Tok::Dot) {
                let Ok(member) = self.name("G8", "a field or method name") else {
                    self.pos = saved;
                    return Ok(None);
                };
                if self.peek() == &Tok::LeftParen && !self.tokens[self.pos].first_on_line {
                    let args = self.arguments()?;
                    self.close_groups(outer);
                    if self.nesting == outer
                        && matches!(
                            self.peek(),
                            Tok::Colon
                                | Tok::LeftBrace
                                | Tok::Semi
                                | Tok::RightBrace
                                | Tok::End
                                | Tok::Bar
                                | Tok::Comma
                        )
                    {
                        return Ok(Some(SurfaceCall::Method {
                            site: 0,
                            receiver: base,
                            method: member,
                            arguments: args,
                        }));
                    }
                    self.pos = saved;
                    return Ok(None);
                }
                base = Expr::Field(Box::new(base), member);
            } else if self.eat(&Tok::LeftBracket) {
                let Ok(idx) = self.expr() else {
                    self.pos = saved;
                    return Ok(None);
                };
                if self.eat(&Tok::Ellipsis) {
                    let Ok(to) = self.expr() else {
                        self.pos = saved;
                        return Ok(None);
                    };
                    if !self.eat(&Tok::RightBracket) {
                        self.pos = saved;
                        return Ok(None);
                    }
                    base = Expr::Slice(Box::new(base), Box::new(idx), Box::new(to));
                    self.within_depth(&base)?;
                    continue;
                }
                if !self.eat(&Tok::RightBracket) {
                    self.pos = saved;
                    return Ok(None);
                }
                base = Expr::Index(Box::new(base), Box::new(idx));
            } else {
                break;
            }
            self.within_depth(&base)?;
        }
        self.pos = saved;
        Ok(None)
    }

    /// `p.m(ā)` after `await`: the method form of an awaited operation
    /// ([U12]), as in `await f.take()`. Where `p` names an imported file
    /// the call is of its control `m`, which the files of the program
    /// tell apart where they are joined ([U22]).
    fn try_parse_awaited_method(&mut self) -> Result<Option<SurfaceCall>, Error> {
        let Some(SurfaceCall::Method {
            receiver,
            method,
            arguments,
            ..
        }) = self.try_parse_method_call()?
        else {
            return Ok(None);
        };
        Ok(Some(SurfaceCall::AwaitMethod(Box::new(AwaitedMethod {
            receiver,
            method,
            arguments,
        }))))
    }

    fn parse_call(&mut self, clause: &'static str) -> Result<SurfaceCall, Error> {
        if self.at_await_first() {
            return fail(
                self.line(),
                "U28",
                "`await first` is a decision, written `Δ await first` with a line for each operand",
            );
        }
        let mode = if self.eat(&Tok::Await) {
            if matches!(self.peek(), Tok::Name(w) if w == "next")
                && matches!(self.peek_next(), Tok::Name(_) | Tok::LeftParen)
            {
                return fail(
                    self.line(),
                    "W11",
                    "`await next` may only appear in a decision, not in `capture`",
                );
            }
            CallMode::Await
        } else if self.eat(&Tok::Run) {
            CallMode::Run
        } else {
            CallMode::Sync
        };
        if mode == CallMode::Sync
            && let Some(method_call) = self.try_parse_method_call()?
        {
            return Ok(method_call);
        }
        if mode == CallMode::Await
            && let Some(awaited) = self.try_parse_awaited_method()?
        {
            return Ok(awaited);
        }
        let operation = self.qname(clause, "an operation name")?;
        let arguments = self.arguments()?;
        Ok(SurfaceCall::Direct {
            mode,
            operation,
            arguments,
        })
    }

    fn parse_operand(&mut self, allow_braced_arms: bool) -> Result<SurfaceOperand, Error> {
        if self.eat(&Tok::Await) {
            if matches!(self.peek(), Tok::Name(w) if w == "next") {
                let saved = self.pos;
                self.advance();
                if matches!(self.peek(), Tok::Name(_)) {
                    let set = self.name("U19", "a task set name")?;
                    return Ok(SurfaceOperand::AwaitNext(set));
                }
                if self.eat(&Tok::LeftParen)
                    && matches!(self.peek(), Tok::Name(_))
                    && self.peek_next() == &Tok::RightParen
                {
                    let set = self.name("U19", "a task set name")?;
                    self.advance();
                    return Ok(SurfaceOperand::AwaitNext(set));
                }
                self.pos = saved;
            }
            if let Some(awaited) = self.try_parse_awaited_method()? {
                return Ok(SurfaceOperand::Call(awaited));
            }
            let operation = self.qname("U19", "an async control name")?;
            let arguments = self.arguments()?;
            return Ok(SurfaceOperand::Call(SurfaceCall::Direct {
                mode: CallMode::Await,
                operation,
                arguments,
            }));
        }
        if self.eat(&Tok::Run) {
            let operation = self.qname("U19", "an async control name")?;
            let arguments = self.arguments()?;
            return Ok(SurfaceOperand::Call(SurfaceCall::Direct {
                mode: CallMode::Run,
                operation,
                arguments,
            }));
        }
        if let Some(method_call) = self.whole_method()? {
            return Ok(SurfaceOperand::Call(method_call));
        }
        let prev = self.allow_brace_literal;
        if allow_braced_arms {
            self.allow_brace_literal = false;
        }
        let expr = self.expr();
        self.allow_brace_literal = prev;
        match expr? {
            Expr::Call(operation, arguments)
                if operation != interpolation::TEXT_JOIN
                    && operation != interpolation::WRITTEN_INTERPOLATION
                    && operation != TRIM_METHOD =>
            {
                Ok(SurfaceOperand::Call(SurfaceCall::Direct {
                    mode: CallMode::Sync,
                    operation,
                    arguments,
                }))
            }
            expr => Ok(SurfaceOperand::Expr(expr)),
        }
    }

    fn arguments(&mut self) -> Result<Vec<Expr>, Error> {
        let mut out = Vec::new();
        self.expect(Tok::LeftParen, "G8", "`(`")?;
        let prev = self.allow_brace_literal;
        self.allow_brace_literal = true;
        let res = (|| {
            while !self.eat(&Tok::RightParen) {
                if !out.is_empty() {
                    self.expect(Tok::Comma, "G8", "`,`")?;
                }
                out.push(self.argument()?);
            }
            Ok(out)
        })();
        self.allow_brace_literal = prev;
        res
    }

    /// An argument: an expression, or a lambda `x ↦ e` or `(x̄) ↦ e`, whose
    /// body runs to the `,` or `)` that ends the argument ([U27]). Where a
    /// lambda may stand is the core's ([W14], [W15]).
    fn argument(&mut self) -> Result<Expr, Error> {
        fn token(parser: &Parser, offset: usize) -> &Tok {
            &parser.tokens[(parser.pos + offset).min(parser.tokens.len() - 1)].tok
        }
        if matches!(self.peek(), Tok::Name(_)) && token(self, 1) == &Tok::MapsTo {
            let parameter = self.name("U27", "a parameter of the lambda")?;
            self.advance();
            return Ok(Expr::Lambda(vec![parameter], Box::new(self.expr()?)));
        }
        if self.peek() == &Tok::LeftParen {
            // `(` name,* `)` `↦`: the parameters of a lambda.
            let mut offset = 1;
            loop {
                match token(self, offset) {
                    Tok::Name(_) if matches!(token(self, offset + 1), Tok::Comma) => offset += 2,
                    Tok::Name(_) if token(self, offset + 1) == &Tok::RightParen => offset += 1,
                    _ => break,
                }
            }
            if token(self, offset) == &Tok::RightParen && token(self, offset + 1) == &Tok::MapsTo {
                self.advance();
                let mut parameters = Vec::new();
                while !self.eat(&Tok::RightParen) {
                    if !parameters.is_empty() {
                        self.expect(Tok::Comma, "U27", "`,`")?;
                    }
                    parameters.push(self.name("U27", "a parameter of the lambda")?);
                }
                self.advance();
                return Ok(Expr::Lambda(parameters, Box::new(self.expr()?)));
            }
        }
        self.expr()
    }

    fn payload(&mut self) -> Result<Vec<Expr>, Error> {
        let mut out = Vec::new();
        if self.eat(&Tok::LeftBrace) {
            while !self.eat(&Tok::RightBrace) {
                if !out.is_empty() {
                    self.expect(Tok::Comma, "G8", "`,`")?;
                }
                out.push(self.expr()?);
            }
        }
        Ok(out)
    }

    fn leave_outputs(&mut self) -> Result<Vec<LeaveOut>, Error> {
        let mut out = Vec::new();
        if self.eat(&Tok::LeftBrace) {
            while !self.eat(&Tok::RightBrace) {
                if !out.is_empty() {
                    self.expect(Tok::Comma, "U9", "`,`")?;
                }
                let field = self.name("U9", "a leave field name")?;
                let value = if self.eat(&Tok::Colon) {
                    self.expr()?
                } else {
                    Expr::Name(field.clone())
                };
                out.push(LeaveOut { name: field, value });
            }
        }
        Ok(out)
    }

    fn patterns(&mut self) -> Result<Option<Vec<Pattern>>, Error> {
        if !self.eat(&Tok::LeftBrace) {
            return Ok(None);
        }
        let mut out = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            if !out.is_empty() {
                self.expect(Tok::Comma, "U8", "`,`")?;
            }
            let mutable = self.eat(&Tok::Tilde);
            let name = self.name("U8", "a payload name")?;
            let ty = if self.eat(&Tok::Colon) {
                Some(self.ty("U8")?)
            } else {
                None
            };
            out.push(Pattern { mutable, name, ty });
        }
        Ok(Some(out))
    }

    #[allow(clippy::type_complexity)]
    fn arm_head(&mut self) -> Result<(u32, bool, String, Option<Vec<Pattern>>), Error> {
        let line = self.line();
        if self.eat(&Tok::Ellipsis) {
            let group = self.qname("U7", "an outcome group name")?;
            return Ok((line, true, group, None));
        }
        let name = self.name("U7", "an alternative")?;
        let patterns = self.patterns()?;
        Ok((line, false, name, patterns))
    }

    fn arm_after_arrow(&mut self, adapter: bool, allow_block: bool) -> Result<ArmTarget, Error> {
        let line = self.line();
        // In a decision that gives a value, an arm gives one expression or
        // ends with a terminator (`[U26]`).
        if self.giving
            && !adapter
            && !matches!(
                self.peek(),
                Tok::LeftBrace
                    | Tok::Exit
                    | Tok::Impossible
                    | Tok::Leave
                    | Tok::Again
                    | Tok::Fault
                    | Tok::Assume
                    | Tok::Terminate
                    | Tok::Escalate
                    | Tok::Recover
            )
        {
            return Ok(ArmTarget::Value(self.expr()?));
        }
        if self.peek() == &Tok::LeftBrace {
            if !allow_block {
                return fail(
                    line,
                    "Y7",
                    "an arm in the horizontal form cannot open a block",
                );
            }
            if adapter {
                return fail(
                    line,
                    "U13",
                    "an adapter arm must exit and cannot open a block",
                );
            }
            return Ok(ArmTarget::Block(self.plain_stmts_braced()?));
        }
        if self.eat(&Tok::Exit) {
            if self.eat(&Tok::Move) {
                let name = self.name("U14", "a captured outcome name")?;
                return Ok(ArmTarget::Stmt(Box::new(SurfaceStmt::ExitOutcome {
                    line,
                    name,
                })));
            }
            if matches!(
                self.peek(),
                Tok::Bar | Tok::Comma | Tok::RightBrace | Tok::Semi | Tok::End
            ) {
                return Ok(ArmTarget::SameExit);
            }
            let alt = self.name("U15", "an alternative")?;
            let payload = self.payload()?;
            return Ok(ArmTarget::Stmt(Box::new(SurfaceStmt::Exit {
                line,
                alternative: alt,
                payload,
            })));
        }
        if self.eat(&Tok::Impossible) {
            return Ok(ArmTarget::Stmt(Box::new(SurfaceStmt::Impossible { line })));
        }
        if adapter {
            let alt = self.name("U13", "an exit alternative")?;
            if self.peek() == &Tok::LeftBrace {
                let payload = self.payload()?;
                return Ok(ArmTarget::AdaptExit(alt, payload));
            }
            return Ok(ArmTarget::Name(alt));
        }
        match self.peek() {
            Tok::Leave
            | Tok::Again
            | Tok::Forward
            | Tok::Await
            | Tok::Run
            | Tok::Spawn
            | Tok::Cancel
            | Tok::Fault
            | Tok::Assume
            | Tok::Supervise
            | Tok::Terminate
            | Tok::Escalate
            | Tok::Recover => Ok(ArmTarget::Stmt(Box::new(self.simple_stmt()?))),
            Tok::Name(_) => {
                if matches!(
                    self.peek_next(),
                    Tok::Assign
                        | Tok::Bind
                        | Tok::Colon
                        | Tok::LeftParen
                        | Tok::Dot
                        | Tok::LeftBracket
                ) {
                    return Ok(ArmTarget::Stmt(Box::new(self.simple_stmt()?)));
                }
                let route = self.name("U2", "a route name")?;
                if self.peek() == &Tok::LeftBrace {
                    return fail(
                        line,
                        "U8",
                        "an exit in a decision arm requires `■`; only an adapter `■ Δ` omits `■`",
                    );
                }
                Ok(ArmTarget::Name(route))
            }
            _ => Ok(ArmTarget::Stmt(Box::new(self.simple_stmt()?))),
        }
    }

    fn horizontal_arms(&mut self, adapter: bool, braced: bool) -> Result<Vec<SurfaceArm>, Error> {
        let mut arms = Vec::new();
        loop {
            if braced && self.eat(&Tok::RightBrace) {
                break;
            }
            let start = self.pos;
            let (line, is_group, name, patterns) = self.arm_head()?;
            let head_end = self.pos;
            let target = if self.eat(&Tok::Arrow) {
                let start = self.pos;
                match self.arm_after_arrow(adapter, braced)? {
                    ArmTarget::Stmt(stmt) => {
                        ArmTarget::Stmt(Box::new(self.keep_simple_text(start, *stmt)))
                    }
                    other => other,
                }
            } else {
                ArmTarget::None
            };
            let end = if matches!(target, ArmTarget::Block(_)) {
                head_end
            } else {
                self.pos
            };
            arms.push(SurfaceArm {
                line,
                written_head: self.written_fragment(start, head_end),
                written: self.written_fragment(start, end),
                is_group,
                name,
                patterns,
                target,
            });
            if self.eat(&Tok::Bar) || (braced && self.eat(&Tok::Comma)) {
                continue;
            }
            if braced {
                self.expect(Tok::RightBrace, "G9", "`}`")?;
            }
            break;
        }
        Ok(arms)
    }

    fn decision_after_prefix(
        &mut self,
        line: u32,
        site: Option<String>,
        adapter: bool,
        allow_braced_arms: bool,
    ) -> Result<SurfaceStmt, Error> {
        if self.at_await_first() {
            return self.plain_first(line, site, adapter);
        }
        let start = self.pos;
        let operand = self.parse_operand(allow_braced_arms)?;
        let written_operand = self
            .written_fragment(start, self.pos)
            .map(String::into_boxed_str);
        let (vertical, arms) = if self.eat(&Tok::Colon) {
            (false, self.horizontal_arms(adapter, false)?)
        } else if allow_braced_arms && self.eat(&Tok::LeftBrace) {
            let arms = self.horizontal_arms(adapter, true)?;
            let has_block = arms
                .iter()
                .any(|arm| matches!(arm.target, ArmTarget::Block(_)));
            (has_block, arms)
        } else {
            return fail(
                line,
                "Y7",
                "a decision requires `: arms` or vertical `├` and `└` arms",
            );
        };
        Ok(SurfaceStmt::Decide {
            line,
            vertical,
            site,
            adapter,
            operand,
            written_operand,
            arms,
            gives: None,
        })
    }

    /// Whether `await first` begins here as the form ([U28]), and not as a
    /// call of a control named `first` or the method form on a future of
    /// that name: the two words end the statement or open the braces of
    /// the plain form ([G9]), or a colon follows them, which the form does
    /// not take.
    fn at_await_first(&self) -> bool {
        self.peek() == &Tok::Await
            && matches!(self.peek_next(), Tok::Name(word) if word == "first")
            && matches!(
                self.tokens.get(self.pos + 2).map(|token| &token.tok),
                Some(Tok::End | Tok::LeftBrace | Tok::Colon | Tok::Semi | Tok::RightBrace)
            )
    }

    /// The words `await first` of the form, where the decision is neither
    /// an adapter nor gives a value ([U28]).
    fn first_head(&mut self, line: u32, adapter: bool) -> Result<(), Error> {
        if adapter {
            return fail(
                line,
                "U28",
                "`■ Δ` does not take `await first`, which gives no value",
            );
        }
        if self.giving {
            return fail(line, "U28", "`await first` gives no value");
        }
        self.advance();
        self.advance();
        Ok(())
    }

    /// `Δ await first {F, …, cancelled → t}` in the plain form ([G9],
    /// [U28]): in braces, the operands with their arms, each followed by a
    /// comma, and the arm `cancelled`.
    fn plain_first(
        &mut self,
        line: u32,
        site: Option<String>,
        adapter: bool,
    ) -> Result<SurfaceStmt, Error> {
        self.first_head(line, adapter)?;
        if !self.eat(&Tok::LeftBrace) {
            return fail(
                line,
                "U28",
                "`Δ await first` is followed by a line for each operand",
            );
        }
        let mut lines = Vec::new();
        while !self.at_cancelled_arm() {
            lines.push(self.first_line()?);
            self.expect(Tok::Comma, "G9", "`,` after the arms of an operand")?;
        }
        let arms = self.horizontal_arms(false, true)?;
        if arms.len() != 1 {
            return fail(
                line,
                "U28",
                "`cancelled` is the last arm of `await first`, and the only one of its own",
            );
        }
        Ok(SurfaceStmt::Decide {
            line,
            vertical: true,
            site,
            adapter: false,
            operand: SurfaceOperand::First(lines),
            written_operand: None,
            arms,
            gives: None,
        })
    }

    /// Whether the arm `cancelled` begins here, and not an operand: a call
    /// of a control named `cancelled`, or the site of an operand.
    fn at_cancelled_arm(&self) -> bool {
        matches!(self.peek(), Tok::Name(word) if word == "cancelled")
            && !matches!(self.peek_next(), Tok::LeftParen | Tok::Colon | Tok::Dot)
    }

    /// An operand of `await first` and its arms ([U28]): `[name :] ω(ā):
    /// arms`, `[name :] p.take(): arms` or `[name :] next x: arms`, the
    /// operation written without `await`.
    fn first_line(&mut self) -> Result<FirstLine, Error> {
        let line = self.line();
        if self.at_cancelled_arm() {
            return fail(
                line,
                "U28",
                "`cancelled` is the last line of `await first`, marked `└`",
            );
        }
        let site = if let Tok::Name(name) = self.peek().clone()
            && self.peek_next() == &Tok::Colon
        {
            self.advance();
            self.advance();
            Some(name)
        } else {
            None
        };
        if matches!(self.peek(), Tok::Await | Tok::Run) {
            return fail(
                self.line(),
                "U28",
                "an operand of `await first` is written without `await` or `run`",
            );
        }
        let operand = if let Some(set) = self.next_of_set()? {
            SurfaceOperand::AwaitNext(set)
        } else if let Some(awaited) = self.try_parse_awaited_method()? {
            SurfaceOperand::Call(awaited)
        } else {
            let operation = self.qname("U28", "an operation of `await first`")?;
            let arguments = self.arguments()?;
            SurfaceOperand::Call(SurfaceCall::Direct {
                mode: CallMode::Await,
                operation,
                arguments,
            })
        };
        self.expect(Tok::Colon, "U28", "`:` and the arms of the operand")?;
        let arms = self.horizontal_arms(false, false)?;
        Ok(FirstLine {
            line,
            site,
            operand,
            arms,
        })
    }

    /// `next x` or `next(x)` with the name of a set, as after `await`
    /// ([U19]); the position is left as it was otherwise.
    fn next_of_set(&mut self) -> Result<Option<String>, Error> {
        if !matches!(self.peek(), Tok::Name(word) if word == "next") {
            return Ok(None);
        }
        let saved = self.pos;
        self.advance();
        if matches!(self.peek(), Tok::Name(_)) {
            return Ok(Some(self.name("U19", "a task set name")?));
        }
        if self.eat(&Tok::LeftParen)
            && matches!(self.peek(), Tok::Name(_))
            && self.peek_next() == &Tok::RightParen
        {
            let set = self.name("U19", "a task set name")?;
            self.advance();
            return Ok(Some(set));
        }
        self.pos = saved;
        Ok(None)
    }

    /// Whether a decision begins here: `Δ`, or `name : Δ` for a named site.
    fn at_decision(&self) -> bool {
        self.peek() == &Tok::Delta
            || (matches!(self.peek(), Tok::Name(_))
                && self.peek_next() == &Tok::Colon
                && self.tokens.get(self.pos + 2).map(|t| &t.tok) == Some(&Tok::Delta))
    }

    /// The name or place that a decision gives a value to, read with its
    /// `:=` or `←` where a decision follows them (`[U26]`); the position is
    /// left as it was otherwise.
    fn value_slot(&mut self) -> Option<ValueSlot> {
        let saved = self.pos;
        match self.slot_prefix() {
            Ok(Some(slot)) if self.at_decision() => Some(slot),
            _ => {
                self.pos = saved;
                None
            }
        }
    }

    /// [U6, U20, U26] Keep a whole method call until we know the
    /// receiver's type. A method inside a larger expression still
    /// follows the expression rules.
    fn giving_statement(&mut self, line: u32) -> Result<Option<SurfaceStmt>, Error> {
        let saved = self.pos;
        if let Ok(Some(slot)) = self.slot_prefix() {
            if self.at_decision() {
                return self.value_decision(line, slot).map(Some);
            }
            if (matches!(self.peek(), Tok::Name(_))
                && matches!(self.peek_next(), Tok::Dot | Tok::LeftBracket)
                || self.peek() == &Tok::LeftParen)
                && let Ok(Some(SurfaceCall::Method {
                    receiver,
                    site,
                    method,
                    arguments,
                })) = self.whole_method()
            {
                return Ok(Some(SurfaceStmt::MethodCall {
                    line,
                    receiver,
                    site,
                    method,
                    arguments,
                    gives: Some(slot),
                }));
            }
        }
        self.pos = saved;
        Ok(None)
    }

    fn slot_prefix(&mut self) -> Result<Option<ValueSlot>, Error> {
        let mutable = self.eat(&Tok::Tilde);
        let Tok::Name(name) = self.peek().clone() else {
            return Ok(None);
        };
        self.advance();
        if self.eat(&Tok::Bind) {
            return Ok(Some(ValueSlot::Bind {
                mutable,
                name,
                ty: None,
            }));
        }
        if self.peek() == &Tok::Colon && self.peek_next() != &Tok::Delta {
            self.advance();
            let ty = self.ty("G8")?;
            if !self.eat(&Tok::Bind) {
                return Ok(None);
            }
            return Ok(Some(ValueSlot::Bind {
                mutable,
                name,
                ty: Some(ty),
            }));
        }
        if mutable {
            return Ok(None);
        }
        if self.eat(&Tok::Assign) {
            return Ok(Some(ValueSlot::Assign(name)));
        }
        let mut steps = Vec::new();
        loop {
            if self.eat(&Tok::Dot) {
                steps.push(PlaceStep::Field(self.name("G8", "a field name")?));
            } else if self.eat(&Tok::LeftBracket) {
                let index = self.expr()?;
                self.expect(Tok::RightBracket, "G8", "`]`")?;
                steps.push(PlaceStep::Index(index));
            } else {
                break;
            }
        }
        if !steps.is_empty() && self.eat(&Tok::Assign) {
            return Ok(Some(ValueSlot::AssignPlace(Place { root: name, steps })));
        }
        Ok(None)
    }

    /// The site name and `Δ` of a decision, after the slot that it gives a
    /// value to.
    fn decision_site(&mut self) -> Result<Option<String>, Error> {
        let site = if let Tok::Name(name) = self.peek().clone()
            && self.peek_next() == &Tok::Colon
        {
            self.advance();
            self.advance();
            Some(name)
        } else {
            None
        };
        self.expect(Tok::Delta, "Y7", "`Δ`")?;
        Ok(site)
    }

    /// `x := Δ ω(ā): a {p} → e │ …` and the forms with `←`, on one line or
    /// in braces (`[U26]`).
    fn value_decision(&mut self, line: u32, slot: ValueSlot) -> Result<SurfaceStmt, Error> {
        let site = self.decision_site()?;
        let giving = std::mem::replace(&mut self.giving, true);
        let decision = self.decision_after_prefix(line, site, false, true);
        self.giving = giving;
        let mut decision = decision?;
        if let SurfaceStmt::Decide { arms, gives, .. } = &mut decision {
            check_value_arms(line, arms)?;
            *gives = Some(slot);
        }
        Ok(decision)
    }

    fn simple_stmt(&mut self) -> Result<SurfaceStmt, Error> {
        let _nest = Nest::enter(self.line())?;
        let line = self.line();
        if matches!(self.peek(), Tok::Name(_) | Tok::Tilde)
            && let Some(stmt) = self.giving_statement(line)?
        {
            return Ok(stmt);
        }
        match self.peek().clone() {
            Tok::Oblige => {
                self.advance();
                Ok(SurfaceStmt::Oblige {
                    line,
                    formula: self.expr()?,
                })
            }
            Tok::Impossible => {
                self.advance();
                Ok(SurfaceStmt::Impossible { line })
            }
            Tok::Fault => {
                self.advance();
                Ok(SurfaceStmt::Fault {
                    line,
                    message: self.expr()?,
                    assumed: false,
                })
            }
            Tok::Assume => {
                self.advance();
                self.expect(Tok::Impossible, "F4", "`⊥` after `assume`")?;
                Ok(SurfaceStmt::Fault {
                    line,
                    message: self.expr()?,
                    assumed: true,
                })
            }
            Tok::Supervise => {
                self.advance();
                let boundary = self.name("G12", "a boundary name")?;
                let arguments = self.arguments()?;
                Ok(SurfaceStmt::Supervise {
                    line,
                    boundary,
                    arguments,
                })
            }
            Tok::Terminate => {
                self.advance();
                let value = if matches!(
                    self.peek(),
                    Tok::End | Tok::Semi | Tok::RightBrace | Tok::Bar
                ) {
                    None
                } else {
                    Some(self.expr()?)
                };
                Ok(SurfaceStmt::Terminate { line, value })
            }
            Tok::Escalate => {
                self.advance();
                Ok(SurfaceStmt::Escalate { line })
            }
            Tok::Recover => {
                self.advance();
                self.expect(Tok::Again, "G8", "`↑` after `recover`")?;
                let loop_name = self.name("G8", "a loop name")?;
                Ok(SurfaceStmt::Recover { line, loop_name })
            }
            Tok::Exit => {
                self.advance();
                if self.eat(&Tok::Delta) {
                    return self.decision_after_prefix(line, None, true, true);
                }
                if self.eat(&Tok::Move) {
                    let name = self.name("U14", "a captured outcome name")?;
                    return Ok(SurfaceStmt::ExitOutcome { line, name });
                }
                let alternative = self.name("U15", "an alternative")?;
                let payload = self.payload()?;
                Ok(SurfaceStmt::Exit {
                    line,
                    alternative,
                    payload,
                })
            }
            Tok::Leave => {
                self.advance();
                let alternative = match self.peek() {
                    Tok::Name(_) => Some(self.name("U9", "an alternative")?),
                    _ => None,
                };
                let outputs = if alternative.is_some() {
                    self.leave_outputs()?
                } else {
                    Vec::new()
                };
                Ok(SurfaceStmt::Leave {
                    line,
                    alternative,
                    outputs,
                })
            }
            Tok::Again => {
                self.advance();
                let name = self.name("W3", "a loop name")?;
                let arguments = if self.peek() == &Tok::LeftParen {
                    self.arguments()?
                } else {
                    Vec::new()
                };
                Ok(SurfaceStmt::Again {
                    line,
                    name,
                    arguments,
                })
            }
            Tok::Forward => {
                self.advance();
                Ok(SurfaceStmt::Forward {
                    line,
                    call: self.parse_call("U14")?,
                })
            }
            Tok::Await => {
                if self.at_await_first() {
                    return fail(
                        line,
                        "U28",
                        "`await first` is a decision, written `Δ await first` with a line for each operand",
                    );
                }
                self.advance();
                let operation = self.qname("U19", "an async control name")?;
                let arguments = self.arguments()?;
                Ok(SurfaceStmt::Call {
                    line,
                    mode: CallMode::Await,
                    operation,
                    arguments,
                })
            }
            Tok::Run => {
                self.advance();
                let operation = self.qname("U19", "an async control name")?;
                let arguments = self.arguments()?;
                Ok(SurfaceStmt::Call {
                    line,
                    mode: CallMode::Run,
                    operation,
                    arguments,
                })
            }
            Tok::Spawn => {
                self.advance();
                let operation = self.qname("U19", "an async control name")?;
                let arguments = self.arguments()?;
                let into_kw = self.name("U19", "`into`")?;
                if into_kw != "into" {
                    return fail(line, "U19", format!("expected `into`, found `{into_kw}`"));
                }
                let set = self.name("U19", "a task set name")?;
                Ok(SurfaceStmt::Spawn {
                    line,
                    operation,
                    arguments,
                    set,
                })
            }
            Tok::Cancel => {
                self.advance();
                let set = self.name("U19", "a task set name")?;
                Ok(SurfaceStmt::Cancel { line, set })
            }
            Tok::Delta => {
                self.advance();
                self.decision_after_prefix(line, None, false, true)
            }
            Tok::Test => {
                self.advance();
                let start = self.pos;
                let condition = self.expr()?;
                let breaks = self.chain_breaks(start, &condition);
                let written_condition = self.written_fragment(start, self.pos);
                self.expect(Tok::Arrow, "Y6", "`→` after test condition")?;
                let (inline, body) = if self.peek() == &Tok::LeftBrace {
                    (false, self.plain_stmts_braced()?)
                } else {
                    (true, vec![self.written_simple_stmt()?])
                };
                Ok(SurfaceStmt::Test {
                    line,
                    inline,
                    condition,
                    written_condition,
                    written_inline: if inline {
                        self.written_fragment(start, self.pos)
                    } else {
                        None
                    },
                    breaks,
                    body,
                })
            }
            Tok::Tilde => {
                self.advance();
                let name = self.name("G8", "a variable name")?;
                let ty = if self.eat(&Tok::Colon) {
                    Some(self.ty("G8")?)
                } else {
                    None
                };
                self.expect(Tok::Bind, "G8", "`:=`")?;
                if self.eat(&Tok::Capture) {
                    let call = self.parse_call("G8")?;
                    return Ok(SurfaceStmt::Capture {
                        line,
                        mutable: true,
                        name,
                        ty,
                        call,
                    });
                }
                let value = self.expr()?;
                Ok(SurfaceStmt::Bind {
                    line,
                    mutable: true,
                    name,
                    ty,
                    value,
                })
            }
            Tok::Name(_) => {
                // First check method-call statement `p.m(ā)` ([U12]).
                if let Some(SurfaceCall::Method {
                    receiver,
                    site,
                    method,
                    arguments,
                }) = self.try_parse_method_call()?
                {
                    return Ok(SurfaceStmt::MethodCall {
                        line,
                        gives: None,
                        site,
                        receiver,
                        method,
                        arguments,
                    });
                }
                let Tok::Name(first) = self.advance() else {
                    unreachable!();
                };
                // A field assignment also starts with `a.S`. Only try a
                // qualified unpacking when the binders follow ([U22]).
                let qualified = self.peek() == &Tok::Dot
                    && matches!(self.peek_next(), Tok::Name(_))
                    && self
                        .tokens
                        .get(self.pos + 2)
                        .is_some_and(|t| t.tok == Tok::LeftBrace);
                if self.peek() == &Tok::LeftBrace || qualified {
                    let saved = self.pos;
                    let struct_name = if self.eat(&Tok::Dot) {
                        format!("{first}.{}", self.name("G8", "a struct name")?)
                    } else {
                        first.clone()
                    };
                    self.advance();
                    let mut names = Vec::new();
                    let mut ok = true;
                    while !self.eat(&Tok::RightBrace) {
                        if !names.is_empty() && !self.eat(&Tok::Comma) {
                            ok = false;
                            break;
                        }
                        if let Ok(field_var) = self.name("G8", "a variable name") {
                            names.push(field_var);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok && self.eat(&Tok::Bind) {
                        let value = self.expr()?;
                        return Ok(SurfaceStmt::Unpack {
                            line,
                            struct_name,
                            names,
                            value,
                        });
                    }
                    self.pos = saved;
                }
                // Place assignment `p.f ← e` or `p[i] ← e` ([E-Assign]).
                if matches!(self.peek(), Tok::Dot | Tok::LeftBracket) {
                    let mut steps = Vec::new();
                    while !self.tokens[self.pos].first_on_line {
                        if self.eat(&Tok::Dot) {
                            let field = self.name("G8", "a field name")?;
                            steps.push(PlaceStep::Field(field));
                        } else if self.eat(&Tok::LeftBracket) {
                            let idx = self.expr()?;
                            self.expect(Tok::RightBracket, "G8", "`]`")?;
                            steps.push(PlaceStep::Index(idx));
                        } else {
                            break;
                        }
                    }
                    self.expect(Tok::Assign, "G8", "`←` after place")?;
                    let value = self.expr()?;
                    return Ok(SurfaceStmt::AssignPlace {
                        line,
                        target: Place { root: first, steps },
                        value,
                    });
                }
                if self.eat(&Tok::Assign) {
                    return Ok(SurfaceStmt::Assign {
                        line,
                        name: first,
                        value: self.expr()?,
                    });
                }
                if self.eat(&Tok::Bind) {
                    if self.eat(&Tok::Capture) {
                        let call = self.parse_call("G8")?;
                        return Ok(SurfaceStmt::Capture {
                            line,
                            mutable: false,
                            name: first,
                            ty: None,
                            call,
                        });
                    }
                    return Ok(SurfaceStmt::Bind {
                        line,
                        mutable: false,
                        name: first,
                        ty: None,
                        value: self.expr()?,
                    });
                }
                if self.eat(&Tok::Colon) {
                    if self.eat(&Tok::Delta) {
                        return self.decision_after_prefix(line, Some(first), false, true);
                    }
                    let ty = self.ty("G8")?;
                    self.expect(Tok::Bind, "G8", "`:=`")?;
                    if self.eat(&Tok::Capture) {
                        let call = self.parse_call("G8")?;
                        return Ok(SurfaceStmt::Capture {
                            line,
                            mutable: false,
                            name: first,
                            ty: Some(ty),
                            call,
                        });
                    }
                    let value = self.expr()?;
                    return Ok(SurfaceStmt::Bind {
                        line,
                        mutable: false,
                        name: first,
                        ty: Some(ty),
                        value,
                    });
                }
                if self.peek() == &Tok::LeftParen {
                    let arguments = self.arguments()?;
                    return Ok(SurfaceStmt::Call {
                        line,
                        mode: CallMode::Sync,
                        operation: first,
                        arguments,
                    });
                }
                fail(
                    line,
                    "G8",
                    format!(
                        "expected `:=`, `←`, `:` or `(` after `{first}`, found {}",
                        describe_tok(self.peek())
                    ),
                )
            }
            other => fail(
                line,
                "G8",
                format!("expected a statement, found {}", describe_tok(&other)),
            ),
        }
    }

    fn forall_header(&mut self) -> Result<ForAllHeader, Error> {
        let line = self.line();
        self.expect(Tok::ForAll, "Y4", "`∀`")?;
        let mut names = vec![self.name("U10", "an element name")?];
        if self.eat(&Tok::Comma) {
            names.push(self.name("U10", "a second name")?);
        }
        self.expect(Tok::In, "U10", "`∈`")?;
        let collection = self.expr()?;
        let until = if self.eat(&Tok::Ellipsis) {
            Some(self.expr()?)
        } else {
            None
        };
        Ok((line, names, collection, until))
    }

    /// A braced body can begin just where a constructor could have its fields:
    /// `for x in c { ... }` or `for x in cursor {values, 0} { ... }`.
    fn plain_forall_header(&mut self) -> Result<ForAllHeader, Error> {
        let start = self.pos;
        let header = self.forall_header();
        if header.is_ok() && self.peek() == &Tok::LeftBrace {
            return header;
        }

        // If the expression reader took the body for a payload, retry up to
        // that opening brace. Braces inside arguments belong to the expression.
        let mut depth = 0usize;
        let mut last_brace = None;
        for index in start..self.pos {
            match self.tokens[index].tok {
                Tok::LeftBrace | Tok::LeftBracket | Tok::LeftParen => {
                    if depth == 0 && self.tokens[index].tok == Tok::LeftBrace {
                        last_brace = Some(index);
                    }
                    depth += 1;
                }
                Tok::RightBrace | Tok::RightBracket | Tok::RightParen => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
        }
        let Some(body) = last_brace else {
            return header;
        };
        self.pos = start;
        self.tokens[body].tok = Tok::End;
        let header = self.forall_header();
        self.tokens[body].tok = Tok::LeftBrace;
        header
    }

    fn loop_header(&mut self) -> Result<(u32, String, Vec<LoopParameter>), Error> {
        let line = self.line();
        self.expect(Tok::Loop, "Y4", "`↻`")?;
        let name = self.name("Y4", "a loop name")?;
        let mut parameters = Vec::new();
        if self.eat(&Tok::LeftParen) {
            while !self.eat(&Tok::RightParen) {
                if !parameters.is_empty() {
                    self.expect(Tok::Comma, "Y4", "`,`")?;
                }
                let mutable = self.eat(&Tok::Tilde);
                let param_name = self.name("Y4", "a loop parameter")?;
                self.expect(Tok::Colon, "Y4", "`:`")?;
                let ty = self.ty("Y4")?;
                self.expect(Tok::Bind, "Y4", "`:=`")?;
                let initial = self.expr()?;
                parameters.push(LoopParameter {
                    mutable,
                    name: param_name,
                    ty,
                    initial,
                });
            }
        }
        Ok((line, name, parameters))
    }

    fn plain_stmts_braced(&mut self) -> Result<Vec<SurfaceStmt>, Error> {
        self.expect(Tok::LeftBrace, "G9", "`{`")?;
        let mut out = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            if self.eat(&Tok::Semi) {
                continue;
            }
            if self.peek() == &Tok::End {
                return fail(self.line(), "G9", "unclosed `{` block");
            }
            if self.peek() == &Tok::LeftBracket {
                return fail(
                    self.line(),
                    "Y5",
                    "a label `[mask]:` cannot stand inside a test, arm or label block",
                );
            }
            out.push(self.plain_stmt()?);
        }
        Ok(out)
    }

    fn plain_body_items(&mut self) -> Result<Vec<SurfaceItem>, Error> {
        self.expect(Tok::LeftBrace, "G9", "`{`")?;
        let mut items = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            if self.eat(&Tok::Semi) {
                continue;
            }
            if self.peek() == &Tok::End {
                return fail(self.line(), "G9", "unclosed `{` body");
            }
            if self.eat(&Tok::LeftBracket) {
                let _ = self.line();
                let mask = self.mask()?;
                self.expect(Tok::RightBracket, "G9", "`]`")?;
                self.expect(Tok::Colon, "G9", "`:` after `[mask]`")?;
                let (inline, body) = if self.peek() == &Tok::LeftBrace {
                    (false, self.plain_stmts_braced()?)
                } else {
                    let mut inline_stmts = Vec::new();
                    let label_line = self.line();
                    while self.peek() != &Tok::RightBrace
                        && self.peek() != &Tok::LeftBracket
                        && self.peek() != &Tok::End
                    {
                        inline_stmts.push(self.plain_stmt()?);
                        if self.eat(&Tok::Semi) {
                            if self.line() != label_line {
                                break;
                            }
                            continue;
                        }
                        if self.line() != label_line {
                            break;
                        }
                    }
                    (true, inline_stmts)
                };
                items.push(SurfaceItem::Label { inline, mask, body });
            } else {
                items.push(SurfaceItem::Stmt(self.plain_stmt()?));
            }
        }
        Ok(items)
    }

    /// Original text between two token boundaries in a multiline plain declaration.
    fn written_fragment(&self, first: usize, end: usize) -> Option<String> {
        let text = self.plain_text.as_ref()?;
        let head = &self.tokens[first];
        if first >= end || head.line == self.tokens[end - 1].line {
            return None;
        }
        Some(text[head.start..self.tokens[end].start].iter().collect())
    }

    fn plain_stmt(&mut self) -> Result<SurfaceStmt, Error> {
        let _nest = Nest::enter(self.line())?;
        if self.peek() == &Tok::Loop {
            let (line, name, parameters) = self.loop_header()?;
            let mut raw_items = self.plain_body_items()?;
            let invariant = extract_loop_invariant(&mut raw_items);
            return Ok(SurfaceStmt::Loop {
                line,
                name,
                parameters,
                invariant,
                body: raw_items,
            });
        }
        if self.peek() == &Tok::ForAll {
            let (line, names, collection, until) = self.plain_forall_header()?;
            let body = self.plain_body_items()?;
            return Ok(SurfaceStmt::ForAll {
                line,
                names,
                collection,
                until,
                body,
            });
        }
        self.written_simple_stmt()
    }

    fn written_simple_stmt(&mut self) -> Result<SurfaceStmt, Error> {
        let first = self.pos;
        let stmt = self.simple_stmt()?;
        Ok(self.keep_simple_text(first, stmt))
    }

    fn keep_simple_text(&self, first: usize, stmt: SurfaceStmt) -> SurfaceStmt {
        let head = &self.tokens[first];
        if is_short_inline_stmt(&stmt)
            && let Some(text) = self.written_fragment(first, self.pos)
        {
            return SurfaceStmt::Written {
                line: head.line,
                text,
                stmt: Box::new(stmt),
            };
        }
        stmt
    }
}

fn describe_tok(tok: &Tok) -> String {
    match tok {
        Tok::Name(name) => format!("`{name}`"),
        Tok::Number(digits) | Tok::Float(digits) => format!("`{digits}`"),
        Tok::End => "the end of the line".to_string(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// `[G6]`: A `⊢` line that is the first statement of a loop body is the
/// loop's invariant.
fn extract_loop_invariant(items: &mut Vec<SurfaceItem>) -> Option<LoopInvariant> {
    let index = items
        .iter()
        .position(|item| !matches!(item, SurfaceItem::Blank | SurfaceItem::Comment(_)))?;
    let SurfaceItem::Stmt(stmt) = &items[index] else {
        return None;
    };
    let inner = match stmt {
        SurfaceStmt::Written { stmt, .. } => stmt.as_ref(),
        other => other,
    };
    if !matches!(inner, SurfaceStmt::Oblige { .. }) {
        return None;
    }
    let SurfaceItem::Stmt(stmt) = items.remove(index) else {
        unreachable!()
    };
    let (stmt, written) = match stmt {
        SurfaceStmt::Written { stmt, text, .. } => (*stmt, Some(text)),
        other => (other, None),
    };
    let SurfaceStmt::Oblige { line, formula } = stmt else {
        unreachable!()
    };
    Some(LoopInvariant {
        leading: index,
        line,
        formula,
        written,
    })
}

/// Each arm of a decision that gives a value gives one expression or ends
/// with a terminator, and one arm at least gives a value (`[U26]`).
fn check_value_arms(line: u32, arms: &[SurfaceArm]) -> Result<(), Error> {
    fn ends(stmt: &SurfaceStmt) -> bool {
        match stmt {
            SurfaceStmt::Written { stmt, .. } => ends(stmt),
            SurfaceStmt::Exit { .. }
            | SurfaceStmt::ExitOutcome { .. }
            | SurfaceStmt::Leave { .. }
            | SurfaceStmt::Again { .. }
            | SurfaceStmt::Fault { .. }
            | SurfaceStmt::Terminate { .. }
            | SurfaceStmt::Escalate { .. }
            | SurfaceStmt::Recover { .. }
            | SurfaceStmt::Impossible { .. } => true,
            _ => false,
        }
    }
    let mut gives = false;
    for arm in arms {
        match &arm.target {
            ArmTarget::Value(_) => gives = true,
            ArmTarget::SameExit => {}
            ArmTarget::Stmt(stmt) if ends(stmt) => {}
            ArmTarget::None => {
                return fail(
                    arm.line,
                    "U26",
                    format!(
                        "the arm `{}` of a decision that gives a value gives none: write `→ e`, or end it with a terminator",
                        arm.name
                    ),
                );
            }
            ArmTarget::Block(_) => {
                return fail(
                    arm.line,
                    "U26",
                    "an arm of a decision that gives a value gives one expression; one that needs statements first belongs to a decision with paths",
                );
            }
            _ => {
                return fail(
                    arm.line,
                    "U26",
                    "an arm of a decision that gives a value gives one expression or ends with a terminator",
                );
            }
        }
    }
    if !gives {
        return fail(
            line,
            "U26",
            "no arm of a decision that gives a value gives one",
        );
    }
    Ok(())
}

fn parse_raw_stmt(item: RawItem) -> Result<SurfaceStmt, Error> {
    let _nest = Nest::enter(item.line())?;
    match item {
        RawItem::Blank => Ok(SurfaceStmt::Blank),
        RawItem::Comment(text) => Ok(SurfaceStmt::Comment(text)),
        RawItem::Simple { line, text } => {
            let mut parser = Parser::new(lex_fragment(&text, line)?);
            let stmt = parser.simple_stmt()?;
            if parser.peek() != &Tok::End {
                return fail(
                    line,
                    "G8",
                    format!("unexpected {} after statement", describe_tok(parser.peek())),
                );
            }
            Ok(stmt)
        }
        RawItem::Test {
            line,
            inline,
            condition,
            body,
        } => {
            let mut parser = Parser::new(lex_fragment(&condition, line)?);
            let cond = parser.expr()?;
            let breaks = parser.chain_breaks(0, &cond);
            if parser.peek() != &Tok::End {
                return fail(line, "Y6", "unexpected tokens in test condition");
            }
            let mut stmts = Vec::new();
            for child in body {
                if matches!(child, RawItem::Label { .. }) {
                    return fail(line, "Y5", "a label cannot stand inside a test block");
                }
                stmts.push(parse_raw_stmt(child)?);
            }
            Ok(SurfaceStmt::Test {
                line,
                inline,
                condition: cond,
                written_condition: None,
                written_inline: None,
                breaks,
                body: stmts,
            })
        }
        RawItem::Decision { line, header, arms } => {
            let mut parser = Parser::new(lex_fragment(&header, line)?);
            let adapter = parser.eat(&Tok::Exit);
            let gives = if adapter { None } else { parser.value_slot() };
            let site = if adapter {
                parser.expect(Tok::Delta, "Y7", "`Δ`")?;
                None
            } else {
                parser.decision_site()?
            };
            if parser.at_await_first() {
                parser.giving = gives.is_some();
                parser.first_head(line, adapter)?;
                if parser.peek() != &Tok::End {
                    return fail(
                        line,
                        "U28",
                        "`Δ await first` is followed by a line for each operand",
                    );
                }
                return first_from_lines(line, site, arms);
            }
            let operand = parser.parse_operand(false)?;
            if parser.peek() != &Tok::End {
                return fail(line, "Y7", "unexpected tokens in decision header");
            }
            let mut parsed_arms = Vec::new();
            for raw_arm in arms {
                parsed_arms.push(parse_raw_arm(raw_arm, adapter, gives.is_some())?);
            }
            if gives.is_some() {
                check_value_arms(line, &parsed_arms)?;
            }
            Ok(SurfaceStmt::Decide {
                line,
                vertical: true,
                site,
                adapter,
                operand,
                written_operand: None,
                arms: parsed_arms,
                gives,
            })
        }
        RawItem::Loop { line, header, body } => {
            let mut parser = Parser::new(lex_fragment(&header, line)?);
            if parser.peek() == &Tok::ForAll {
                let (_, names, collection, until) = parser.forall_header()?;
                if parser.peek() != &Tok::End {
                    return fail(line, "Y4", "unexpected tokens after `∀` header");
                }
                let items = parse_raw_items(body)?;
                return Ok(SurfaceStmt::ForAll {
                    line,
                    names,
                    collection,
                    until,
                    body: items,
                });
            }
            let (_, name, parameters) = parser.loop_header()?;
            if parser.peek() != &Tok::End {
                return fail(line, "Y4", "unexpected tokens after loop header");
            }
            let mut items = parse_raw_items(body)?;
            let invariant = extract_loop_invariant(&mut items);
            Ok(SurfaceStmt::Loop {
                line,
                name,
                parameters,
                invariant,
                body: items,
            })
        }
        RawItem::Label { line, .. } => fail(line, "Y5", "a label cannot stand inside a `┆` block"),
    }
}

/// An arm of a vertical decision, `├` or `└` and what follows on its line,
/// with the block below it.
fn parse_raw_arm(raw_arm: RawArm, adapter: bool, giving: bool) -> Result<SurfaceArm, Error> {
    let mut arm_parser = Parser::new(lex_fragment(&raw_arm.header, raw_arm.line)?);
    arm_parser.giving = giving;
    let (arm_line, is_group, name, patterns) = arm_parser.arm_head()?;
    let target = if let Some(block_items) = raw_arm.block {
        if arm_parser.peek() != &Tok::End {
            return fail(arm_line, "Y7", "unexpected tokens before arm block");
        }
        if adapter {
            return fail(
                arm_line,
                "U13",
                "an adapter arm must exit and cannot open a block",
            );
        }
        let mut stmts = Vec::new();
        for child in block_items {
            stmts.push(parse_raw_stmt(child)?);
        }
        ArmTarget::Block(stmts)
    } else if arm_parser.eat(&Tok::Arrow) {
        let target = arm_parser.arm_after_arrow(adapter, false)?;
        if arm_parser.peek() != &Tok::End {
            return fail(arm_line, "U8", "unexpected tokens after arm target");
        }
        target
    } else {
        if arm_parser.peek() != &Tok::End {
            return fail(arm_line, "U8", "unexpected tokens in arm");
        }
        ArmTarget::None
    };
    Ok(SurfaceArm {
        line: arm_line,
        written_head: None,
        written: None,
        is_group,
        name,
        patterns,
        target,
    })
}

/// `Δ await first` and its lines in Rails ([U28]): a line for each
/// operand, marked `├`, and the last, `└ cancelled`, which may open a
/// block as the last arm of a decision does.
fn first_from_lines(
    line: u32,
    site: Option<String>,
    mut raw_arms: Vec<RawArm>,
) -> Result<SurfaceStmt, Error> {
    let last = raw_arms
        .pop()
        .expect("a vertical decision has its arms ([Y7])");
    let mut lines = Vec::new();
    for raw in raw_arms {
        if raw.block.is_some() {
            return fail(
                raw.line,
                "U28",
                "the arms of an operand of `await first` stand on its line, and none opens a block",
            );
        }
        let mut parser = Parser::new(lex_fragment(&raw.header, raw.line)?);
        lines.push(parser.first_line()?);
        if parser.peek() != &Tok::End {
            return fail(
                raw.line,
                "U28",
                format!(
                    "unexpected {} after the arms of an operand of `await first`",
                    describe_tok(parser.peek())
                ),
            );
        }
    }
    if !Parser::new(lex_fragment(&last.header, last.line)?).at_cancelled_arm() {
        return fail(
            last.line,
            "U28",
            "the last line of `await first` is `└ cancelled`",
        );
    }
    let cancelled = parse_raw_arm(last, false, false)?;
    Ok(SurfaceStmt::Decide {
        line,
        vertical: true,
        site,
        adapter: false,
        operand: SurfaceOperand::First(lines),
        written_operand: None,
        arms: vec![cancelled],
        gives: None,
    })
}

fn parse_raw_items(raw: Vec<RawItem>) -> Result<Vec<SurfaceItem>, Error> {
    let mut out = Vec::new();
    for item in raw {
        match item {
            RawItem::Blank => out.push(SurfaceItem::Blank),
            RawItem::Comment(text) => out.push(SurfaceItem::Comment(text)),
            RawItem::Label {
                line,
                inline,
                mask,
                body,
            } => {
                let mut parser = Parser::new(lex_fragment(&mask, line)?);
                let parsed_mask = parser.mask()?;
                if parser.peek() != &Tok::End {
                    return fail(line, "G5", "unexpected tokens in label mask");
                }
                let mut stmts = Vec::new();
                for child in body {
                    stmts.push(parse_raw_stmt(child)?);
                }
                out.push(SurfaceItem::Label {
                    inline,
                    mask: parsed_mask,
                    body: stmts,
                });
            }
            other => out.push(SurfaceItem::Stmt(parse_raw_stmt(other)?)),
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
struct FunctionLayout {
    head: DeclarationHead,
    before_result_line: u32,
    result_end_line: u32,
    precondition: PreconditionLayout,
    binding: Option<u32>,
    expression: Option<u32>,
    result_colon: Option<u32>,
    result_type: Option<u32>,
    parameter_open: Option<u32>,
    parameters: Option<Vec<ParameterLayout>>,
    /// Physical lines from the body's `:=` through its last token, inclusive.
    body: std::ops::RangeInclusive<u32>,
}

#[derive(Clone, Debug)]
enum TopDecl {
    Blank,
    Comment(SourceComment),
    /// `import "path" as name` ([U21]).
    Import(ImportDecl),
    Variant(SurfaceVariantDecl),
    Resource(ResourceDecl, ResourceLayout),
    /// `[pub] policy p` and its states ([U30], [Y13]).
    Policy(policies::SurfacePolicy),
    /// `require f satisfies p̄` ([U31]).
    Require(policies::SurfaceRequire),
    Boundary(SurfaceBoundaryDecl),
    Outcome(OutcomeDecl),
    /// A struct or view struct and its type parameters ([U24]).
    Struct(StructDecl, Vec<Generic>, StructLayout),
    /// A function, whether it is `pub` (RS5): the core form of a function
    /// has no visibility, and [U22] needs it; its type parameters; and,
    /// where the `)` of its parameters began a line, whether each parameter
    /// began one ([Y1]).
    Function(Function, bool, Vec<Generic>, FunctionLayout),
    Control(SurfaceControl),
    /// `[pub] trait name` and its items ([G11], [Y11]).
    Trait(TraitDecl),
    /// `implement t for τ` and its items ([G11], [Y11], [U25]).
    Implement(ImplementDecl),
    /// `type name` in a trait, `type name := Type` in an implementation:
    /// read only within one.
    AssociatedType(AssociatedType),
}

/// An item of a trait or of an implementation ([G11]).
#[derive(Clone, Debug)]
enum TraitItem {
    Blank,
    Comment(SourceComment),
    /// `type name` in a trait, `type name := Type` in an implementation.
    Type(AssociatedType),
    /// The signature of a control of a trait, or a control of an
    /// implementation with its body.
    Control(Box<SurfaceControl>),
}

#[derive(Clone, Debug)]
struct AssociatedType {
    name: String,
    /// The kind that a trait bounds it by ([U29]).
    kind: Option<Kind>,
    value: Option<Type>,
    line: u32,
    name_break: Option<u32>,
    colon_break: Option<u32>,
    kind_break: Option<u32>,
    bind_break: Option<u32>,
    value_layout: NameLayout,
}

#[derive(Clone, Debug)]
struct TraitDecl {
    public: bool,
    head: DeclarationHead,
    name: String,
    items: Vec<TraitItem>,
    line: u32,
}

#[derive(Clone, Debug, Default)]
struct ResourceLayout {
    head: DeclarationHead,
    /// Where `keeps` and the names after it began a line.
    keeps: Option<u32>,
    kept: Vec<NameLayout>,
    on: Option<u32>,
    fault: Option<u32>,
    release: Option<u32>,
}

#[derive(Clone, Debug)]
struct ImplementDecl {
    trait_layout: NameLayout,
    for_break: Option<u32>,
    target_layout: NameLayout,
    trait_name: String,
    ty: Type,
    items: Vec<TraitItem>,
    line: u32,
}

/// What a written type is asked for where a trait takes none that holds
/// it: a cell (core, [W16]), or a promise or a future ([W17]).
enum Held {
    Cell,
    Link,
    Contract(String),
}

/// A captured type asks for the final payloads of its control.
/// They include inferred contracts (and their closed instances).
struct TraitUse {
    file: usize,
    line: u32,
    what: String,
    ty: Type,
    scope: Vec<String>,
}

struct TraitTypes {
    data: HashMap<String, WrittenFields>,
    later: Vec<TraitUse>,
    captures: Vec<(String, usize, u32)>,
}

fn missing_contract(line: u32, name: &str) -> Error {
    Error {
        line,
        clause: "C1",
        message: format!("`{name}` is not a declared outcome or control"),
    }
}

impl Held {
    fn error(self, line: u32, what: &str) -> Error {
        let (clause, why) = match self {
            Self::Cell => ("W16", OPENS_NO_CELL),
            Self::Link => ("W17", GIVES_NO_PROMISE),
            Self::Contract(name) => return missing_contract(line, &name),
        };
        Error {
            line,
            clause,
            message: format!("{what}, {why}"),
        }
    }
}

/// All the components of a written type, including its arguments.
/// This visits syntax only. A declaration has its own scope.
fn written_components(ty: &Type) -> impl Iterator<Item = &Type> {
    written_depths(ty).map(|(_, part)| part)
}

fn written_depths(ty: &Type) -> impl Iterator<Item = (usize, &Type)> {
    let mut pending = vec![(0, ty)];
    std::iter::from_fn(move || {
        let (level, ty) = pending.pop()?;
        let child = |ty| (level + 1, ty);
        match ty {
            Type::Ref(_, inner)
            | Type::Cell(inner)
            | Type::Box(inner)
            | Type::Vector(inner)
            | Type::Promise(inner)
            | Type::Future(inner) => pending.push(child(inner.as_ref())),
            Type::Map(key, value) => {
                pending.push(child(value.as_ref()));
                pending.push(child(key.as_ref()));
            }
            Type::Applied(_, arguments) => pending.extend(arguments.iter().rev().map(child)),
            _ => {}
        }
        Some((level, ty))
    })
}

impl TraitTypes {
    /// [T6] A capture has to be a type even if no value of it
    /// will be stored. Remember all occurrences in the written
    /// type, including unused arguments and associated types.
    fn remember_captures(&mut self, ty: &Type, file: usize, line: u32) {
        for component in written_components(ty) {
            if let Type::OutcomeNamed(name) = component {
                self.captures.push((name.clone(), file, line));
            }
        }
    }

    /// Preserve the original type, location and scope where a
    /// signature reaches a contract that has yet to be elaborated.
    fn check(
        &mut self,
        ty: &Type,
        scope: &[String],
        file: usize,
        line: u32,
        what: impl FnOnce() -> String,
    ) -> Result<(), Error> {
        // [W14] A trait has only signatures, and a bound calls the
        // control it finds there: no defined control takes the operand.
        if written_components(ty).any(|part| matches!(part, Type::Callable(_))) {
            let what = format!("{} `{}`", what(), format_surface_type(ty));
            return fail(line, "W14", format!("{what}, {TAKES_NO_CALLABLE}"));
        }
        self.remember_captures(ty, file, line);
        let Some(held) = written_type_holds(ty, &self.data, scope, None) else {
            return Ok(());
        };
        let what = format!("{} `{}`", what(), format_surface_type(ty));
        if let Held::Contract(_) = held {
            self.later.push(TraitUse {
                file,
                line,
                what,
                ty: ty.clone(),
                scope: scope.to_vec(),
            });
            Ok(())
        } else {
            Err(held.error(line, &what))
        }
    }

    /// [W16], [W17] A declared outcome takes precedence over
    /// a control of that name, just as in `resolve`. A payload
    /// can now name a concrete instance of a struct or variant.
    fn finish(
        mut self,
        declarations: &[Declaration],
        files: &[Option<String>],
        elaborator: &Elaborator,
    ) -> Result<(), Error> {
        if self.later.is_empty() && self.captures.is_empty() {
            return Ok(());
        }
        let mut contracts = HashMap::new();
        for decl in declarations {
            match decl {
                Declaration::Outcome(o) => {
                    contracts.insert(o.name.as_str(), o.alternatives.as_slice());
                }
                Declaration::Control(c) => {
                    contracts
                        .entry(c.name.as_str())
                        .or_insert(c.contract.as_slice());
                }
                Declaration::Struct(s) => {
                    self.data
                        .entry(s.name.clone())
                        .or_insert_with(|| WrittenFields {
                            fields: s.fields.iter().map(|f| f.ty.clone()).collect(),
                            ..WrittenFields::default()
                        });
                }
                Declaration::Variant(v) => {
                    self.data
                        .entry(v.name.clone())
                        .or_insert_with(|| WrittenFields {
                            fields: v
                                .constructors
                                .iter()
                                .flat_map(|c| &c.fields)
                                .map(|f| f.ty.clone())
                                .collect(),
                            ..WrittenFields::default()
                        });
                }
                _ => {}
            }
        }
        for (name, file, line) in self.captures {
            let Some(payloads) = contracts.get(name.as_str()) else {
                return Err(missing_contract(line, &name).within(files[file].as_deref()));
            };
            if payloads
                .iter()
                .flat_map(|alt| &alt.fields)
                .any(|field| elaborator.is_borrow_or_view(&field.ty))
            {
                return Err(Error {
                    line,
                    clause: "T6",
                    message: format!("`outcome⟨{name}⟩` is no type: a payload of `{name}` holds a borrow or a view"),
                }.within(files[file].as_deref()));
            }
        }
        for item in self.later {
            if let Some(held) =
                written_type_holds(&item.ty, &self.data, &item.scope, Some(&contracts))
            {
                return Err(held
                    .error(item.line, &item.what)
                    .within(files[item.file].as_deref()));
            }
        }
        Ok(())
    }
}

/// A name in a type parameter list is local to the declaration.
/// In a trait, the receiver and the associated types are local too.
fn trait_parameters(items: &[TraitItem]) -> Vec<String> {
    let mut parameters = vec!["self".to_string()];
    for item in items {
        if let TraitItem::Type(AssociatedType { name, .. }) = item {
            parameters.push(name.clone());
        }
    }
    parameters
}

#[derive(Default)]
struct WrittenFields {
    parameters: Vec<String>,
    fields: Vec<Type>,
    stored: Vec<bool>,
}

/// An instance stores an argument only where a field eventually
/// uses it. In `pair<a, b> { v: tag<b> }`, `b` matters only if
/// `tag` stores its argument. Start at the fields. Set arguments
/// aside until their parameters are reached. Each occurrence
/// is followed at most once, even in mutually recursive types.
fn mark_stored(fields: &mut HashMap<String, WrittenFields>) {
    let mut stored = HashMap::new();
    let mut pending = Vec::new();
    for (name, data) in fields.iter().filter(|(_, d)| !d.parameters.is_empty()) {
        stored.insert(name.clone(), vec![false; data.parameters.len()]);
        pending.extend(data.fields.iter().map(|ty| (name.as_str(), ty)));
    }
    let mut waiting: HashMap<(&str, usize), Vec<_>> = HashMap::new();
    while let Some((owner, ty)) = pending.pop() {
        match ty {
            Type::Named(name) => {
                let Some(i) = fields[owner].parameters.iter().position(|p| p == name) else {
                    continue;
                };
                stored.get_mut(owner).expect("a template")[i] = true;
                if let Some(uses) = waiting.remove(&(owner, i)) {
                    pending.extend(uses);
                }
            }
            Type::Applied(name, arguments) => {
                if let Some(slots) = stored.get(name) {
                    for (i, (used, arg)) in slots.iter().zip(arguments).enumerate() {
                        if *used {
                            pending.push((owner, arg));
                        } else {
                            waiting
                                .entry((name.as_str(), i))
                                .or_default()
                                .push((owner, arg));
                        }
                    }
                }
            }
            Type::Ref(_, inner) | Type::Vector(inner) | Type::Box(inner) => {
                pending.push((owner, inner));
            }
            Type::Map(key, value) => {
                pending.push((owner, key));
                pending.push((owner, value));
            }
            // A cell, promise or future already suffices on its own.
            _ => {}
        }
    }
    for (name, slots) in stored {
        fields.get_mut(&name).expect("a template").stored = slots;
    }
}

/// Keep the arguments of a generic field before [U24] replaces
/// it by an instance name. At that point the instance need not
/// have been declared yet.
fn written_fields(decls: &[TopDecl]) -> HashMap<String, WrittenFields> {
    let names = |generics: &[Generic]| generics.iter().map(|g| g.name.clone()).collect();
    let mut fields = decls
        .iter()
        .filter_map(|decl| match decl {
            TopDecl::Struct(st, parameters, _) => Some((
                st.name.clone(),
                WrittenFields {
                    stored: Vec::new(),
                    parameters: names(parameters),
                    fields: st.fields.iter().map(|field| field.ty.clone()).collect(),
                },
            )),
            TopDecl::Variant(variant) => Some((
                variant.name.clone(),
                WrittenFields {
                    stored: Vec::new(),
                    parameters: names(&variant.generics),
                    fields: variant
                        .constructors
                        .iter()
                        .flat_map(|constructor| constructor.ctor.fields.iter())
                        .map(|field| field.ty.clone())
                        .collect(),
                },
            )),
            _ => None,
        })
        .collect();
    mark_stored(&mut fields);
    fields
}

/// [W16], [W17] Follow fields (including those of a template)
/// in their own scope. Visit a declaration once. Arguments that
/// reach fields still need checking at every use of a template.
fn written_type_holds(
    ty: &Type,
    fields_of: &HashMap<String, WrittenFields>,
    parameters: &[String],
    contracts: Option<&HashMap<&str, &[Alternative]>>,
) -> Option<Held> {
    let mut seen_outcomes = HashSet::new();
    let mut pending = vec![(ty, parameters)];
    let mut seen = HashSet::new();
    while let Some((ty, scope)) = pending.pop() {
        match ty {
            Type::Cell(_) => return Some(Held::Cell),
            Type::Promise(_) | Type::Future(_) => return Some(Held::Link),
            Type::Ref(_, inner) | Type::Vector(inner) | Type::Box(inner) => {
                pending.push((inner, scope));
            }
            Type::Map(key, value) => {
                pending.push((value, scope));
                pending.push((key, scope));
            }
            Type::OutcomeNamed(name) => {
                if seen_outcomes.insert(name) {
                    let Some(contract) = contracts.and_then(|known| known.get(name.as_str()))
                    else {
                        return Some(Held::Contract(name.clone()));
                    };
                    for field in contract
                        .iter()
                        .rev()
                        .flat_map(|alt| alt.fields.iter().rev())
                    {
                        pending.push((&field.ty, &[]));
                    }
                }
            }
            Type::Named(name) if scope.contains(name) => {}
            Type::Named(name) | Type::Applied(name, _) => {
                let Some(data) = fields_of.get(name) else {
                    continue;
                };
                if seen.insert(name) {
                    for field in data.fields.iter().rev() {
                        pending.push((field, &data.parameters));
                    }
                }
                if let Type::Applied(_, arguments) = ty {
                    for (used, argument) in data.stored.iter().zip(arguments).rev() {
                        if *used {
                            pending.push((argument, scope));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Why no trait takes a type that holds a cell, and why none takes one
/// that holds a promise or a future (core, [W16], [W17]).
const TAKES_NO_CALLABLE: &str =
    "which is callable: only a defined control takes a callable parameter";
const OPENS_NO_CELL: &str = "which holds a cell: a control of a trait opens no cell";
const GIVES_NO_PROMISE: &str = "which holds a promise or a future: what `give` selects is no function of what a control of a trait is given";

/// What a list of lines holds: the declarations of a file, or the items of
/// a trait or of an implementation, read without their rail ([Y11]).
#[derive(Clone, Copy, PartialEq)]
enum Block {
    File,
    Trait,
    Implement,
}

/// The kind that `word` names in a bound ([U29]).
fn bound_kind(word: &str) -> Option<Kind> {
    [Kind::Copy, Kind::Drop]
        .into_iter()
        .find(|kind| kind.name() == word)
}

/// A type parameter of a generic declaration, and the kind and the trait that
/// bound it ([G11], [U24], [U29]).
#[derive(Clone, Debug)]
struct Generic {
    /// On the first parameter, a written break before the opening angle.
    open_break: Option<u32>,
    /// Source line when this parameter starts a continuation.
    name_break: Option<u32>,
    colon_break: Option<u32>,
    bound_layout: NameLayout,
    /// A comma or closing angle starting its own continuation.
    end_break: Option<u32>,
    name: String,
    kind: Option<Kind>,
    bound: Option<String>,
}

impl Generic {
    /// The bound as the formatter writes it.
    fn written_bound(&self) -> Option<String> {
        match (self.kind, &self.bound) {
            (Some(kind), Some(bound)) => Some(format!("{} + {bound}", kind.name())),
            (Some(kind), None) => Some(kind.name().to_string()),
            (None, bound) => bound.clone(),
        }
    }
}

#[derive(Clone, Debug)]
struct ImportDecl {
    path_break: Option<u32>,
    as_break: Option<u32>,
    alias_break: Option<u32>,
    path: String,
    alias: String,
    line: u32,
}

fn starts_top_decl(trimmed: &str) -> bool {
    [
        "import ",
        "pub ",
        "copy ",
        "view ",
        "struct ",
        "variant ",
        "outcome ",
        "function ",
        "extern ",
        "async ",
        "contingent ",
        "control ",
        "boundary ",
        "trait ",
        "implement ",
        "type ",
        "policy ",
        "require ",
    ]
    .iter()
    .any(|prefix| trimmed == prefix.trim_end() || trimmed.starts_with(prefix))
}

/// The lines on the rail of a trait, of an implementation or of a policy,
/// without the rail `│ `, up to the `╵` in the first column that closes it
/// ([Y11], [Y13]).
fn rail_block<'s>(
    lines: &[(u32, &'s str)],
    index: &mut usize,
    owner: &str,
    owner_line: u32,
    clause: &'static str,
) -> Result<Vec<(u32, &'s str)>, Error> {
    let mut out = Vec::new();
    while *index < lines.len() {
        let (line, raw) = lines[*index];
        *index += 1;
        if let Some(after) = raw.strip_prefix('╵') {
            if !strip_comment(after).trim().is_empty() {
                return fail(line, clause, "`╵` must stand alone on its line");
            }
            return Ok(out);
        }
        if raw.trim().is_empty() {
            out.push((line, ""));
            continue;
        }
        if let Some(rest) = raw.strip_prefix('│') {
            if rest.is_empty() {
                out.push((line, ""));
                continue;
            }
            if let Some(rest) = rest.strip_prefix(' ') {
                out.push((line, rest));
                continue;
            }
        }
        return fail(
            line,
            clause,
            format!(
                "the items of `{owner}` stand on its rail `│ `, which `╵` in the first column closes"
            ),
        );
    }
    fail(
        owner_line,
        clause,
        format!("the rail of `{owner}` is not closed with `╵`"),
    )
}

/// The items of a trait or of an implementation.
fn trait_items(decls: Vec<TopDecl>, what: &str) -> Result<Vec<TraitItem>, Error> {
    let mut items = Vec::new();
    for decl in decls {
        items.push(match decl {
            TopDecl::Blank => TraitItem::Blank,
            TopDecl::Comment(comment) => TraitItem::Comment(comment),
            TopDecl::AssociatedType(item) => TraitItem::Type(item),
            TopDecl::Control(control) => TraitItem::Control(Box::new(control)),
            other => {
                return fail(
                    modules::line_of(&other),
                    "G11",
                    format!("{what} holds associated types and controls only"),
                );
            }
        });
    }
    Ok(items)
}

fn read_rails_body_lines(
    lines: &[(u32, &str)],
    index: &mut usize,
    owner_name: &str,
    owner_line: u32,
    clause_close: &'static str,
) -> Result<Vec<SurfaceItem>, Error> {
    let mut rail_lines = Vec::new();
    let mut closed = false;
    while *index < lines.len() {
        let (body_line, body_raw) = lines[*index];
        let body_stripped = strip_comment(body_raw);
        if let Some(after) = body_stripped.strip_prefix('╵') {
            if !after.trim().is_empty() {
                return fail(body_line, "Y3", "`╵` must stand alone on its line");
            }
            *index += 1;
            closed = true;
            break;
        }
        let trimmed = body_stripped.trim();
        if starts_top_decl(trimmed) || trimmed.starts_with("contingency") {
            return fail(
                body_line,
                clause_close,
                format!("the body of `{owner_name}` is not closed with `╵`"),
            );
        }
        rail_lines.push(parse_rail_line(body_line, body_raw)?);
        *index += 1;
    }
    if !closed {
        return fail(
            owner_line,
            clause_close,
            format!("the body of `{owner_name}` is not closed with `╵`"),
        );
    }
    let raw_items = build_rails_body(&rail_lines)?;
    parse_raw_items(raw_items)
}

fn parse_surface_file(source: &str) -> Result<Vec<TopDecl>, Error> {
    if let Some(pos) = source.find('\r') {
        let line = 1 + source[..pos].bytes().filter(|b| *b == b'\n').count() as u32;
        return fail(
            line,
            "Y1",
            "lines must end with a line feed `\\n`, not `\\r`",
        );
    }
    let lines: Vec<(u32, &str)> = source
        .lines()
        .enumerate()
        .map(|(idx, line)| (idx as u32 + 1, line))
        .collect();
    let decls = parse_lines(&lines, Block::File)?;
    check_block_depth(&decls)?;
    Ok(decls)
}

/// The next physical signature line, including an indented comment ([Y1]).
fn signature_continuation(line: u32, raw: &str) -> Result<Option<&str>, Error> {
    let (code, comment) = split_comment(raw);
    if code.trim().is_empty() {
        return Ok((raw.starts_with("    ") && comment.is_some()).then_some(""));
    }
    if code.starts_with("    ") || code.starts_with(')') {
        return Ok(Some(code));
    }
    if code.starts_with(' ') || code.starts_with('\t') {
        return fail(
            line,
            "Y1",
            "a signature continuation line must be indented by at least four spaces",
        );
    }
    Ok(None)
}

/// Read the continuations of a declaration or contingency signature ([Y1]).
fn signature_text(lines: &[(u32, &str)], index: &mut usize, first: &str) -> Result<String, Error> {
    let mut header = first.to_owned();
    *index += 1;
    while let Some(&(line, raw)) = lines.get(*index) {
        let Some(code) = signature_continuation(line, raw)? else {
            break;
        };
        header.push('\n');
        header.push_str(code);
        *index += 1;
    }
    Ok(header)
}

/// Once the opening brace has been read, the body uses plain statement layout.
fn extend_braced_body(text: &mut String, lines: &[(u32, &str)], index: &mut usize) {
    let mut balance = brace_balance(text);
    while balance > 0 && *index < lines.len() {
        let code = strip_comment(lines[*index].1);
        balance += brace_balance(code);
        text.push('\n');
        text.push_str(code);
        *index += 1;
    }
}

fn braced_contingency_text(
    mut text: String,
    lines: &[(u32, &str)],
    index: &mut usize,
) -> Result<String, Error> {
    let opens_body = |code: &str| unquoted(code).any(|(_, ch)| ch == '{');
    if !opens_body(&text) {
        while let Some(&(line, raw)) = lines.get(*index) {
            let Some(code) = signature_continuation(line, raw)? else {
                break;
            };
            text.push('\n');
            text.push_str(code);
            *index += 1;
            if opens_body(code) {
                break;
            }
        }
    }
    extend_braced_body(&mut text, lines, index);
    Ok(text)
}

fn parse_lines(lines: &[(u32, &str)], block: Block) -> Result<Vec<TopDecl>, Error> {
    let mut index = 0usize;
    let mut decls = Vec::new();

    while index < lines.len() {
        let (line_no, raw) = lines[index];
        if raw.trim().is_empty() {
            decls.push(TopDecl::Blank);
            index += 1;
            continue;
        }
        if raw.trim_start().starts_with("//!") {
            decls.push(TopDecl::Comment(SourceComment {
                line: line_no,
                text: raw.to_string(),
            }));
            index += 1;
            continue;
        }
        let (stripped, comment) = split_comment(raw);
        if stripped.trim().is_empty() {
            if let Some(c) = comment {
                decls.push(TopDecl::Comment(SourceComment {
                    line: line_no,
                    text: format!("┄{c}"),
                }));
            }
            index += 1;
            continue;
        }
        // [Y1]: A declaration starts in the first column.
        if stripped.starts_with(' ') || stripped.starts_with('\t') {
            return fail(
                line_no,
                "Y1",
                "a declaration must start in the first column",
            );
        }
        let trimmed = stripped.trim();
        if !starts_top_decl(trimmed) {
            return fail(
                line_no,
                "Y1",
                format!("expected a declaration in column 1, found `{trimmed}`"),
            );
        }

        let mut header = signature_text(lines, &mut index, stripped)?;

        extend_braced_body(&mut header, lines, &mut index);

        let mut parser = Parser::declaration(&header, line_no)?;

        // `import "path" as name` ([U21]). `import` and `as` are words only
        // here.
        if matches!(parser.peek(), Tok::Name(word) if word == "import") {
            parser.advance();
            let path_break = parser.line_break();
            let Tok::StringLit(path) = parser.peek().clone() else {
                return fail(
                    line_no,
                    "U21",
                    "`import` takes the path of a file in quotes",
                );
            };
            parser.advance();
            let as_break = parser.line_break();
            if !matches!(parser.peek(), Tok::Name(word) if word == "as") {
                return fail(line_no, "U21", "expected `as` and a name after the path");
            }
            parser.advance();
            let alias_break = parser.line_break();
            let alias = parser.name("U21", "the name of the import")?;
            if parser.peek() != &Tok::End {
                return fail(line_no, "U21", "unexpected tokens after `import … as name`");
            }
            decls.push(TopDecl::Import(ImportDecl {
                path_break,
                as_break,
                alias_break,
                path,
                alias,
                line: line_no,
            }));
            continue;
        }

        let public = parser.eat(&Tok::Pub);

        // `[pub] trait name` and `implement t for τ`, each with its items on
        // a rail ([G11], [Y11]).
        if block == Block::File
            && let Tok::Name(word) = parser.peek()
            && (word == "trait" || word == "implement")
        {
            let is_trait = word == "trait";
            parser.advance();
            if is_trait {
                let name = parser.name("G11", "the name of a trait")?;
                if bound_kind(&name).is_some() {
                    return fail(
                        line_no,
                        "U29",
                        format!("`{name}` names a kind in a bound, and no trait has the name"),
                    );
                }
                let head = parser.declaration_head();
                if parser.peek() != &Tok::End {
                    return fail(
                        line_no,
                        "G11",
                        "unexpected tokens after the name of a trait",
                    );
                }
                let sub = rail_block(lines, &mut index, &name, line_no, "Y11")?;
                let items = trait_items(parse_lines(&sub, Block::Trait)?, "a trait")?;
                decls.push(TopDecl::Trait(TraitDecl {
                    public,
                    head,
                    name,
                    items,
                    line: line_no,
                }));
            } else {
                if public {
                    return fail(line_no, "G11", "an implementation is not `pub`");
                }
                let start = parser.pos;
                let trait_name = parser.qname("G11", "the name of a trait")?;
                let trait_layout = parser.name_layout(start, &trait_name);
                let for_break = parser.line_break();
                parser.expect(Tok::ForAll, "G11", "`for` and a type")?;
                let start = parser.pos;
                let ty = parser.ty("G11")?;
                let target_layout = parser.name_layout(start, &format_surface_type(&ty));
                if parser.peek() != &Tok::End {
                    return fail(
                        line_no,
                        "G11",
                        "unexpected tokens after the type of an implementation",
                    );
                }
                let sub = rail_block(lines, &mut index, &trait_name, line_no, "Y11")?;
                let items = trait_items(parse_lines(&sub, Block::Implement)?, "an implementation")?;
                decls.push(TopDecl::Implement(ImplementDecl {
                    trait_layout,
                    for_break,
                    target_layout,
                    trait_name,
                    ty,
                    items,
                    line: line_no,
                }));
            }
            continue;
        }
        // A name follows each of the two words, as in no other declaration.
        if block == Block::File && matches!(parser.peek(), Tok::Name(word) if word == "policy") {
            parser.advance();
            decls.push(TopDecl::Policy(policies::read_policy(
                &mut parser,
                public,
                lines,
                &mut index,
                line_no,
            )?));
            continue;
        }
        if block == Block::File && matches!(parser.peek(), Tok::Name(word) if word == "require") {
            if public {
                return fail(line_no, "U31", "a requirement is not `pub`");
            }
            parser.advance();
            decls.push(TopDecl::Require(policies::read_require(
                &mut parser,
                line_no,
            )?));
            continue;
        }
        if block != Block::File
            && !public
            && let Tok::Name(word) = parser.peek()
            && word == "type"
        {
            parser.advance();
            let name_break = parser.line_break();
            let name = parser.name("G11", "the name of an associated type")?;
            let mut kind = None;
            let (mut colon_break, mut kind_break) = (None, None);
            if parser.peek() == &Tok::Colon {
                if block == Block::Implement {
                    return fail(
                        line_no,
                        "U29",
                        format!(
                            "the trait bounds the type `{name}`, and an implementation gives it"
                        ),
                    );
                }
                colon_break = parser.line_break();
                parser.advance();
                kind_break = parser.line_break();
                kind = parser.kind_bound();
                if kind.is_none() {
                    return fail(
                        line_no,
                        "U29",
                        format!(
                            "the associated type `{name}` is bound by a kind, `copy` or `drop`"
                        ),
                    );
                }
            }
            let bind_break = parser.line_break();
            let (value, value_layout) = if block == Block::Implement {
                parser.expect(Tok::Bind, "G11", "`:=` and the type")?;
                let start = parser.pos;
                let ty = parser.ty("G11")?;
                let layout = parser.name_layout(start, &format_surface_type(&ty));
                (Some(ty), layout)
            } else {
                (None, NameLayout::default())
            };
            if parser.peek() != &Tok::End {
                return fail(line_no, "G11", "unexpected tokens after an associated type");
            }
            decls.push(TopDecl::AssociatedType(AssociatedType {
                name,
                kind,
                value,
                line: line_no,
                name_break,
                colon_break,
                kind_break,
                bind_break,
                value_layout,
            }));
            continue;
        }

        // `[pub] [copy | view] struct name { Field,* }` ([G4b])
        let is_view = if let Tok::Name(word) = parser.peek()
            && word == "view"
            && parser.peek_next() == &Tok::Struct
        {
            parser.advance();
            true
        } else {
            false
        };
        let is_copy = if !is_view
            && let Tok::Name(word) = parser.peek()
            && word == "copy"
            && matches!(parser.peek_next(), Tok::Struct | Tok::Variant)
        {
            parser.advance();
            true
        } else {
            false
        };

        if parser.eat(&Tok::Struct) {
            let name = parser.name("G4b", "a struct name")?;
            let head = parser.declaration_head();
            let generics = parser.generics()?;
            let mut layout = FieldListLayout {
                open: parser.line_break(),
                ..Default::default()
            };
            parser.expect(Tok::LeftBrace, "G4b", "`{`")?;
            let mut fields = Vec::new();
            while !parser.eat(&Tok::RightBrace) {
                if !fields.is_empty() {
                    parser.expect(Tok::Comma, "G4b", "`,`")?;
                    if parser.eat(&Tok::RightBrace) {
                        break;
                    }
                }
                let (fname, written) = parser.typed_name("G4b", "a field name")?;
                layout.fields.push(written);
                let fty = parser.ty("G4b")?;
                fields.push(Parameter {
                    name: fname,
                    ty: fty,
                    origins: Vec::new(),
                });
            }
            layout.close_line = Some(parser.previous_line());
            layout.close_starts_line = parser.previous_starts_line();
            if parser.peek() != &Tok::End {
                return fail(line_no, "G4b", "unexpected tokens in `struct` declaration");
            }
            decls.push(TopDecl::Struct(
                StructDecl {
                    name,
                    public,
                    is_copy,
                    is_view,
                    fields,
                    line: line_no,
                },
                generics,
                StructLayout {
                    head,
                    fields: layout,
                },
            ));
            continue;
        }

        if parser.eat(&Tok::Variant) {
            let name = parser.name("G4b", "a variant name")?;
            let head = parser.declaration_head();
            let generics = parser.generics()?;
            let mut constructors = Vec::new();
            let mut vertical = false;
            let colon = (parser.peek() == &Tok::Colon)
                .then(|| parser.line_break())
                .flatten();
            if parser.eat(&Tok::Colon) {
                loop {
                    constructors.push(parser.variant_constructor()?);
                    if !parser.eat(&Tok::Bar) {
                        break;
                    }
                }
            } else if parser.eat(&Tok::LeftBrace) {
                while !parser.eat(&Tok::RightBrace) {
                    constructors.push(parser.variant_constructor()?);
                    if !parser.eat(&Tok::Bar) && !parser.eat(&Tok::Comma) {
                        parser.expect(Tok::RightBrace, "G9", "`}`")?;
                        break;
                    }
                }
            } else {
                vertical = true;
                let mut saw_last = false;
                while index < lines.len() {
                    let (alt_line, alt_raw) = lines[index];
                    let alt_stripped = strip_comment(alt_raw);
                    if alt_stripped.trim().is_empty() {
                        index += 1;
                        continue;
                    }
                    let (is_last, rest) = if let Some(after) = alt_stripped.strip_prefix('├') {
                        if !after.starts_with(' ') {
                            return fail(alt_line, "Y2", "`├` must be followed by a space");
                        }
                        (false, after[1..].trim())
                    } else if let Some(after) = alt_stripped.strip_prefix('└') {
                        if !after.starts_with(' ') {
                            return fail(alt_line, "Y2", "`└` must be followed by a space");
                        }
                        (true, after[1..].trim())
                    } else {
                        break;
                    };
                    if saw_last {
                        return fail(alt_line, "Y7", "no constructor may follow `└`");
                    }
                    let mut alt_parser = Parser::new(lex_fragment(rest, alt_line)?);
                    let ctor = alt_parser.variant_constructor()?;
                    if alt_parser.peek() != &Tok::End {
                        return fail(alt_line, "G4b", "unexpected tokens in variant constructor");
                    }
                    constructors.push(ctor);
                    index += 1;
                    if is_last {
                        saw_last = true;
                        break;
                    }
                }
                if constructors.is_empty() || !saw_last {
                    return fail(
                        line_no,
                        "Y7",
                        "vertical variant constructors must use `├` and end with `└`",
                    );
                }
            }
            if parser.peek() != &Tok::End {
                return fail(line_no, "G4b", "unexpected tokens in `variant` declaration");
            }
            if constructors.is_empty() {
                return fail(line_no, "G4b", "a `variant` declaration needs constructors");
            }
            decls.push(TopDecl::Variant(SurfaceVariantDecl {
                head,
                colon,
                public,
                is_copy,
                vertical,
                name,
                generics,
                constructors,
                line: line_no,
            }));
            continue;
        }

        let async_boundary = parser.peek() == &Tok::Async && parser.peek_next() == &Tok::Boundary;
        if async_boundary {
            parser.advance();
        }
        if parser.eat(&Tok::Boundary) {
            if public {
                return fail(line_no, "G12", "a named `boundary` is not `pub`");
            }
            let name = parser.name("G12", "a boundary name")?;
            let head = parser.declaration_head();
            let parameter_open = parser.line_break();
            let (parameters, mutable) = parser.marked_parameters("G12", true)?;
            let mut layout = BoundaryLayout {
                head,
                parameter_close_line: parser.previous_line(),
                parameter_open,
                parameters: parser.parameters_wrapped(),
                parameter_breaks: parser.parameter_breaks.clone(),
                ..BoundaryLayout::default()
            };
            let mut retains = Vec::new();
            if let Tok::Name(word) = parser.peek()
                && word == "retains"
            {
                layout.retains = parser.line_break();
                parser.advance();
                loop {
                    let start = parser.pos;
                    let name = parser.name("G12", "a retained parameter name")?;
                    layout.retained_names.push(parser.name_layout(start, &name));
                    retains.push(name);
                    if !parser.eat(&Tok::Comma) {
                        break;
                    }
                }
            }
            layout.header_end_line = parser.previous_line();
            if parser.peek() == &Tok::LeftBrace {
                // Plain form ([G9]): `boundary name(...) { ... } contingency (m: string) { ... }`.
                let body = parser.plain_body_items()?;
                let body_end = parser.tokens[parser.pos - 1].line;
                let (cont_line, first) = if parser.peek() == &Tok::End {
                    // `contingency` may begin on the next line in plain form.
                    while index < lines.len() && strip_comment(lines[index].1).trim().is_empty() {
                        index += 1;
                    }
                    if index >= lines.len() {
                        return fail(
                            line_no,
                            "Y12",
                            format!("boundary `{name}` must be followed at once by `contingency`"),
                        );
                    }
                    let (cont_line, cont_raw) = lines[index];
                    let cont_stripped = strip_comment(cont_raw);
                    if cont_stripped.starts_with(' ') || cont_stripped.starts_with('\t') {
                        return fail(
                            cont_line,
                            "Y12",
                            "`contingency` must start in the first column",
                        );
                    }
                    index += 1;
                    (cont_line, cont_stripped.to_owned())
                } else {
                    // The work body's closing brace and the contingency share
                    // a line. Keep the text already read, starting at its token.
                    let start = parser.tokens[parser.pos].start;
                    (parser.line(), header.chars().skip(start).collect())
                };
                let cont_src = braced_contingency_text(first, lines, &mut index)?;
                let mut cparser = Parser::declaration(&cont_src, cont_line)?;
                cparser.expect(Tok::Contingency, "Y12", "`contingency`")?;
                let message = cparser.contingency_parameter(&mut layout)?;
                let contingency = cparser.plain_body_items()?;
                if cparser.peek() != &Tok::End {
                    return fail(
                        cparser.line(),
                        "G12",
                        "unexpected tokens after `contingency` body",
                    );
                }
                decls.push(TopDecl::Boundary(SurfaceBoundaryDecl {
                    is_async: async_boundary,
                    body_end,
                    contingency_line: cont_line,
                    end_line: lines[index - 1].0,
                    name,
                    parameters,
                    mutable,
                    layout,
                    retains,
                    body,
                    message,
                    contingency,
                    line: line_no,
                }));
                continue;
            }
            if parser.peek() != &Tok::End {
                return fail(
                    parser.line(),
                    "G12",
                    "unexpected tokens in `boundary` header",
                );
            }
            let body = read_rails_body_lines(lines, &mut index, &name, line_no, "Y12")?;
            let body_end = lines[index - 1].0;
            // [Y12]: `contingency` follows at once, starting in column 1.
            if index >= lines.len() {
                return fail(
                    line_no,
                    "Y12",
                    format!("boundary `{name}` must be followed at once by `contingency`"),
                );
            }
            let (cont_line, cont_raw) = lines[index];
            let cont_stripped = strip_comment(cont_raw);
            if cont_stripped.trim().is_empty() {
                return fail(
                    cont_line,
                    "Y12",
                    format!(
                        "`contingency` of boundary `{name}` must follow at once without blank lines"
                    ),
                );
            }
            if cont_stripped.starts_with(' ') || cont_stripped.starts_with('\t') {
                return fail(
                    cont_line,
                    "Y12",
                    "`contingency` must start in the first column",
                );
            }
            let header = signature_text(lines, &mut index, cont_stripped)?;
            let mut cparser = Parser::new(lex_fragment(&header, cont_line)?);
            cparser.expect(Tok::Contingency, "Y12", "`contingency`")?;
            let message = cparser.contingency_parameter(&mut layout)?;
            if cparser.peek() != &Tok::End {
                return fail(
                    cparser.line(),
                    "G12",
                    "unexpected tokens in `contingency` header",
                );
            }
            let contingency = read_rails_body_lines(
                lines,
                &mut index,
                &format!("{name} contingency"),
                cont_line,
                "Y12",
            )?;
            decls.push(TopDecl::Boundary(SurfaceBoundaryDecl {
                is_async: async_boundary,
                body_end,
                contingency_line: cont_line,
                end_line: lines[index - 1].0,
                name,
                parameters,
                mutable,
                layout,
                retains,
                body,
                message,
                contingency,
                line: line_no,
            }));
            continue;
        }

        if parser.eat(&Tok::Outcome) {
            let name = parser.name("G2", "an outcome name")?;
            let head = parser.declaration_head();
            let mut alternatives = Vec::new();
            let mut vertical = false;
            let colon = (parser.peek() == &Tok::Colon)
                .then(|| parser.line_break())
                .flatten();
            if parser.eat(&Tok::Colon) {
                loop {
                    alternatives.push(parser.outcome_alt()?);
                    if !parser.eat(&Tok::Bar) {
                        break;
                    }
                }
            } else if parser.eat(&Tok::LeftBrace) {
                while !parser.eat(&Tok::RightBrace) {
                    alternatives.push(parser.outcome_alt()?);
                    if !parser.eat(&Tok::Bar) && !parser.eat(&Tok::Comma) {
                        parser.expect(Tok::RightBrace, "G9", "`}`")?;
                        break;
                    }
                }
            } else {
                vertical = true;
                // Vertical outcome alternatives: `├ ` and `└ ` in column 1.
                let mut saw_last = false;
                while index < lines.len() {
                    let (alt_line, alt_raw) = lines[index];
                    let alt_stripped = strip_comment(alt_raw);
                    if alt_stripped.trim().is_empty() {
                        index += 1;
                        continue;
                    }
                    let (is_last, rest) = if let Some(after) = alt_stripped.strip_prefix('├') {
                        if !after.starts_with(' ') {
                            return fail(alt_line, "Y2", "`├` must be followed by a space");
                        }
                        (false, after[1..].trim())
                    } else if let Some(after) = alt_stripped.strip_prefix('└') {
                        if !after.starts_with(' ') {
                            return fail(alt_line, "Y2", "`└` must be followed by a space");
                        }
                        (true, after[1..].trim())
                    } else {
                        break;
                    };
                    if saw_last {
                        return fail(alt_line, "Y7", "no alternative may follow `└`");
                    }
                    let mut alt_parser = Parser::new(lex_fragment(rest, alt_line)?);
                    alternatives.push(alt_parser.outcome_alt()?);
                    if alt_parser.peek() != &Tok::End {
                        return fail(alt_line, "G2", "unexpected tokens in outcome alternative");
                    }
                    index += 1;
                    if is_last {
                        saw_last = true;
                        break;
                    }
                }
                if alternatives.is_empty() || !saw_last {
                    return fail(
                        line_no,
                        "Y7",
                        "vertical outcome alternatives must use `├` and end with `└`",
                    );
                }
            }
            if parser.peek() != &Tok::End {
                return fail(line_no, "G2", "unexpected tokens in `outcome` declaration");
            }
            if alternatives.is_empty() {
                return fail(line_no, "G2", "an `outcome` declaration needs alternatives");
            }
            decls.push(TopDecl::Outcome(OutcomeDecl {
                head,
                colon,
                public,
                vertical,
                name,
                alternatives,
                line: line_no,
            }));
            continue;
        }

        if parser.eat(&Tok::Function) {
            let name = parser.name("G8", "a function name")?;
            let head = parser.declaration_head();
            let generics = parser.generics()?;
            let parameter_open = parser.line_break();
            let parameters = parser.parameters("G8")?;
            let breaks = parser
                .parameters_wrapped()
                .then(|| parser.parameter_breaks.clone());
            let (precondition, pre_layout) = parser.precondition()?;
            let before_result_line = parser.previous_line();
            let result_colon = parser.line_break();
            parser.expect(Tok::Colon, "G8", "`:` and result type")?;
            let result_type = parser.line_break();
            let result = parser.ty("G8")?;
            let result_end_line = parser.previous_line();
            let bind_line = parser.line();
            let binding = parser.line_break();
            parser.expect(Tok::Bind, "G8", "`:=`")?;
            let expression = parser.line_break();
            let body = parser.expr()?;
            if parser.peek() != &Tok::End {
                return fail(line_no, "G8", "unexpected tokens after function body");
            }
            decls.push(TopDecl::Function(
                Function {
                    name,
                    parameters,
                    precondition,
                    result,
                    body,
                    line: line_no,
                },
                public,
                generics,
                FunctionLayout {
                    head,
                    before_result_line,
                    result_end_line,
                    precondition: pre_layout,
                    binding,
                    expression,
                    result_colon,
                    result_type,
                    parameter_open,
                    parameters: breaks,
                    body: bind_line..=parser.tokens[parser.pos - 1].line,
                },
            ));
            continue;
        }

        let external = parser.eat(&Tok::Extern);
        if public && external {
            return fail(
                line_no,
                "U23",
                "an `extern` declaration belongs to the whole program and cannot be `pub`",
            );
        }
        if external && parser.eat(&Tok::Resource) {
            let name = parser.name("G8", "a resource name")?;
            let mut layout = ResourceLayout {
                head: parser.declaration_head(),
                ..ResourceLayout::default()
            };
            let mut keeps = Vec::new();
            if matches!(parser.peek(), Tok::Name(word) if word == "keeps") {
                layout.keeps = parser.line_break();
                parser.advance();
                (keeps, layout.kept) = policies::policy_names(&mut parser)?;
            }
            let on_fault_release = if let Tok::Name(word) = parser.peek()
                && word == "on"
            {
                layout.on = parser.line_break();
                parser.advance();
                layout.fault = parser.line_break();
                parser.expect(Tok::Fault, "G8", "`fault` after `on`")?;
                layout.release = parser.line_break();
                let rel = parser.name("G8", "`release` after `on fault`")?;
                if rel != "release" {
                    return fail(line_no, "G8", "expected `release` after `on fault`");
                }
                true
            } else {
                false
            };
            if parser.peek() != &Tok::End {
                return fail(
                    parser.line(),
                    "G8",
                    "unexpected tokens in `extern resource` declaration",
                );
            }
            decls.push(TopDecl::Resource(
                ResourceDecl {
                    name,
                    on_fault_release,
                    kind: Kind::Must,
                    keeps,
                    line: line_no,
                },
                layout,
            ));
            continue;
        }
        let contingent = parser.eat(&Tok::Contingent);
        let is_async = parser.eat(&Tok::Async);
        parser.expect(Tok::Control, "G8", "`control`")?;
        let name = parser.name("G8", "a control name")?;
        let head = parser.declaration_head();
        if is_async && name == "next" {
            // `await next` takes the next member of a task set ([G7b]), so
            // no `await` could reach such a control.
            return fail(
                line_no,
                "G7b",
                "an async control is not named `next`: `await next` takes the next member of a task set",
            );
        }
        let generics = parser.generics()?;
        if external && !generics.is_empty() {
            return fail(line_no, "U24", "a host declaration has no type parameters");
        }
        let parameter_open = parser.line_break();
        let parameters = parser.parameters("G8")?;
        let mut layout = SignatureLayout {
            head,
            parameter_close_line: parser.previous_line(),
            parameter_open,
            parameters: parser.parameters_wrapped(),
            parameter_breaks: parser.parameter_breaks.clone(),
            ..SignatureLayout::default()
        };
        let (precondition, pre_layout) = parser.precondition()?;
        layout.precondition = pre_layout;
        let exit_breaks = parser.starts_line();
        parser.expect(Tok::Exit, "G1", "`■` and the contract")?;
        let entry_start = parser.line_break();
        let contract = if parser.eat(&Tok::Auto) {
            layout.entries.push(ContractEntryLayout {
                end_line: parser.previous_line(),
                name: entry_start,
                exit: true,
                starts_line: exit_breaks,
                ..Default::default()
            });
            SurfaceContract::Auto
        } else {
            let mut entries = Vec::new();
            parser.contract_entries(&mut entries, &mut layout.entries, exit_breaks)?;
            while parser.peek() == &Tok::Exit {
                let exit_breaks = parser.starts_line();
                parser.advance();
                parser.contract_entries(&mut entries, &mut layout.entries, exit_breaks)?;
            }
            if entries.is_empty() {
                return fail(line_no, "G1", "a contract must list at least one entry");
            }
            SurfaceContract::Entries(entries)
        };
        if parser.peek() == &Tok::Faults {
            layout.faults = parser.line_break();
        }
        let faults = parser.eat(&Tok::Faults);
        if parser.peek() == &Tok::Uses {
            layout.uses = parser.line_break();
        }
        let mut uses = Vec::new();
        if parser.eat(&Tok::Uses) {
            loop {
                let start = parser.pos;
                let name = parser.qname("G8", "an effect")?;
                layout.effects.push(parser.name_layout(start, &name));
                uses.push(name);
                if !parser.eat(&Tok::Comma) {
                    break;
                }
            }
        }

        layout.end_line = parser.previous_line();

        if external || block == Block::Trait {
            if block == Block::Trait && (external || public || !generics.is_empty()) {
                return fail(
                    line_no,
                    "G11",
                    "a control of a trait is a signature, without `extern`, `pub` or type parameters",
                );
            }
            if parser.peek() != &Tok::End {
                return fail(line_no, "G8", "an extern control has no body");
            }
            decls.push(TopDecl::Control(SurfaceControl {
                end_line: lines[index - 1].0,
                name,
                generics: generics.clone(),
                public,
                external,
                is_async,
                contingent,
                faults,
                layout: layout.clone(),
                parameters,
                precondition,
                contract,
                uses,
                body: Vec::new(),
                line: line_no,
            }));
            continue;
        }

        // Plain form ([G9]) if the body opens with `{` on the signature line.
        if parser.peek() == &Tok::LeftBrace {
            let body = parser.plain_body_items()?;
            if parser.peek() != &Tok::End {
                return fail(parser.line(), "G9", "unexpected tokens after `}`");
            }
            decls.push(TopDecl::Control(SurfaceControl {
                end_line: lines[index - 1].0,
                name,
                generics: generics.clone(),
                public,
                external: false,
                is_async,
                contingent,
                faults,
                layout: layout.clone(),
                parameters,
                precondition,
                contract,
                uses,
                body,
                line: line_no,
            }));
            continue;
        }

        if parser.peek() != &Tok::End {
            return fail(
                parser.line(),
                "G1",
                format!(
                    "unexpected {} in control signature",
                    describe_tok(parser.peek())
                ),
            );
        }

        // Rails form ([Y3]): read lines until `╵` in column 1.
        let body = read_rails_body_lines(lines, &mut index, &name, line_no, "Y3")?;
        decls.push(TopDecl::Control(SurfaceControl {
            end_line: lines[index - 1].0,
            name,
            generics,
            public,
            external: false,
            is_async,
            contingent,
            faults,
            layout,
            parameters,
            precondition,
            contract,
            uses,
            body,
            line: line_no,
        }));
    }

    Ok(decls)
}

// ---------------------------------------------------------------------------
// Stage 3: Elaboration ([G2], [G3], [U1] to [U15]) into syntax::Program
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ResolvedContract {
    alternatives: Vec<Alternative>,
    /// Outcome groups included by name (`…g` or `■ g`).
    groups: Vec<String>,
    /// Alternatives listed directly outside any group.
    own_alternatives: Vec<String>,
}

/// What a decision is read against: the line it is written on, the site
/// that it names or the name of its operation, the operation of the core,
/// the operands and the contract of the operation ([U7]).
#[derive(Clone, Copy)]
struct DecisionSite<'a> {
    line: u32,
    explicit: Option<&'a str>,
    default: &'a str,
    operation: &'a str,
    arguments: &'a [Expr],
    callee: &'a ResolvedContract,
}

/// An arm of a decision for one alternative: the arm of an outcome group
/// stands for each alternative that it covers ([U7]).
struct ExpandedArm {
    line: u32,
    alternative: String,
    patterns: Option<Vec<Pattern>>,
    target: ArmTarget,
    from_group: Option<String>,
}

/// An arm read against its contract, with the names that the arm of the
/// core binds and those bound `~` again under it, each with its type and
/// the name that the core binds.
struct PendingArm {
    arm: ExpandedArm,
    names: Vec<String>,
    rebinds: Vec<(String, Type, String)>,
}

/// The arms of a decision read against the contract of its operation.
struct DecidedArms {
    site: String,
    core: Vec<Arm>,
    pending: Vec<PendingArm>,
    callee: ResolvedContract,
    /// Whether the operation is a generic control, whose payload has the
    /// types of its instance ([U24]).
    generic: bool,
}

#[derive(Clone, Debug)]
struct SiteRecord {
    surface_name: String,
    core_name: String,
    alternatives: Vec<String>,
}

#[derive(Clone, Debug)]
struct PathEntry {
    core_site: String,
    alternative: String,
    path_name: String,
    is_route: bool,
}

#[derive(Clone, Debug)]
struct BodyScope {
    sites: Vec<SiteRecord>,
    paths: Vec<PathEntry>,
    /// Alternative names that had a route, terminator or block and therefore
    /// have no default unqualified path name ([U2]).
    suppressed_defaults: HashSet<String>,
    /// Variable types known in this body, for `■ auto` ([G3]), `Δ bool` ([U6]),
    /// variant decisions, method dispatch (`[U12]`) and move marks (`[U11]`).
    vars: HashMap<String, Type>,
    /// Captured outcome contracts keyed by variable name (`[U6]`, `[U14]`).
    captured_contracts: HashMap<String, ResolvedContract>,
    /// Borrow origin parameter names for each local variable (`[G3]` `■ auto`).
    var_origins: HashMap<String, Vec<String>>,
    /// Declared parameter types of enclosing loops keyed by loop name (`[U11]` on `↑`).
    loop_params: HashMap<String, Vec<Type>>,
}

#[derive(Clone, Debug)]
struct AutoExit {
    line: u32,
    alternative: String,
    field_names: Vec<String>,
    field_types: Vec<AutoField>,
    field_origins: Vec<Vec<String>>,
}

#[derive(Clone, Debug)]
enum AutoField {
    Typed(Type),
    Literal(Int),
    /// A float literal, or its negation ([G3]).
    FloatLiteral,
    NeedsContext,
}

impl AutoField {
    fn from_exit(ty: Option<Type>, expr: &Expr) -> Self {
        if let Some(ty) = ty {
            return Self::Typed(ty);
        }
        match expr {
            Expr::Integer(n) => Self::Literal(n.clone()),
            Expr::Unary(Unary::Negate, inner) if let Expr::Integer(n) = &**inner => {
                Self::Literal(n.negate())
            }
            Expr::Float(_) => Self::FloatLiteral,
            Expr::Unary(Unary::Negate, inner) if matches!(**inner, Expr::Float(_)) => {
                Self::FloatLiteral
            }
            _ => Self::NeedsContext,
        }
    }
}

/// The alternatives of a control type, each with the names and the types of
/// its payload ([W14]).
type CallableAlternatives = Vec<(String, Vec<(String, Type)>)>;

#[derive(Clone)]
struct Elaborator {
    source_names: Rc<HashSet<String>>,
    /// The name as its file writes it of each declaration that has another
    /// in the core program ([U21], [U12]): a decision on one is a site named
    /// after it ([U1]).
    surface_names: HashMap<String, String>,
    structs: HashMap<String, StructDecl>,
    variants: HashMap<String, Vec<VariantConstructor>>,
    resources: HashSet<String>,
    boundaries: HashMap<String, SurfaceBoundaryDecl>,
    outcomes: HashMap<String, Vec<Alternative>>,
    outcome_statuses: HashMap<String, Vec<(String, u8)>>,
    process_statuses: crate::typed::ProcessStatuses,
    functions: HashMap<String, Type>,
    controls: HashMap<String, SurfaceControl>,
    contracts: HashMap<String, ResolvedContract>,
    resolving_auto: HashSet<String>,
    elaborated_controls: HashMap<String, Control>,
    warnings: Vec<Warning>,
    /// The type parameters of each instance that a trait bounds ([U20]),
    /// by the name of the instance.
    bounds: HashMap<String, generics::Bounds>,
    /// A parameter's position in those bounds, or an ordinary method, by
    /// the number of the call in the merged source ([U20], RS58).
    method_bounds: HashMap<usize, Option<usize>>,
    /// The instances at types that the program writes: their text is their
    /// template's, which its abstract instance holds to the marks of [U11],
    /// so an instance is not held to them again (RS19).
    unmarked: HashSet<String>,
    /// The generic declarations of the program and their instances ([U24]).
    instances: Rc<generics::Instances>,
    /// The instances made and declared while the bodies are elaborated, for
    /// the types of the binders of a generic callee (RS19): each with the
    /// index of its template, to be elaborated into the program.
    early: Vec<(usize, TopDecl)>,
}

impl Elaborator {
    /// The name of the site of a decision on `operation` by default ([U1]):
    /// the operation as its file names it.
    fn site_base(&self, operation: &str) -> String {
        self.surface_names
            .get(operation)
            .cloned()
            .unwrap_or_else(|| operation.to_string())
    }

    fn resolve_written_contract(
        &self,
        entries: &[SurfaceContractEntry],
        line: u32,
    ) -> Result<ResolvedContract, Error> {
        let mut alternatives: Vec<Alternative> = Vec::new();
        let mut groups = Vec::new();
        let mut own_alternatives = Vec::new();

        for entry in entries {
            match entry {
                SurfaceContractEntry::Group(group, entry_line)
                | SurfaceContractEntry::Named(group, entry_line) => {
                    let Some(group_alts) = self.outcomes.get(group) else {
                        return fail(
                            *entry_line,
                            "G2",
                            format!("`{group}` is not a declared outcome"),
                        );
                    };
                    if !groups.contains(group) {
                        groups.push(group.clone());
                    }
                    for alt in group_alts {
                        if alternatives.iter().any(|a| a.name == alt.name) {
                            return fail(
                                *entry_line,
                                "W7",
                                format!("the contract lists `{}` twice", alt.name),
                            );
                        }
                        alternatives.push(alt.clone());
                    }
                }
                SurfaceContractEntry::Alt(alt, _) => {
                    if alternatives.iter().any(|a| a.name == alt.name) {
                        return fail(
                            line,
                            "W7",
                            format!("the contract lists `{}` twice", alt.name),
                        );
                    }
                    own_alternatives.push(alt.name.clone());
                    alternatives.push(alt.clone());
                }
            }
        }

        Ok(ResolvedContract {
            alternatives,
            groups,
            own_alternatives,
        })
    }

    /// The callable type of `name` where it is a parameter of callable type
    /// of the control being elaborated ([U27]).
    fn callable_parameter<'s>(name: &str, scopes: &'s [BodyScope]) -> Option<&'s Callable> {
        match scopes.iter().rev().find_map(|scope| scope.vars.get(name))? {
            Type::Callable(callable) => Some(callable),
            _ => None,
        }
    }

    /// The types of the parameters and the contract of `operation` where it
    /// is a parameter of control type ([U27]), which a control of that name
    /// does not hide, or a defined control; `None` otherwise. The contract
    /// of a generic control has the payload types of the instance that the
    /// types of `arguments` give ([`Elaborator::contract_at`], RS19).
    fn defined_signature(
        &mut self,
        operation: &str,
        arguments: &[Expr],
        scopes: &[BodyScope],
        line: u32,
    ) -> Result<Option<(Vec<Type>, ResolvedContract)>, Error> {
        if let Some(callable) = Self::callable_parameter(operation, scopes) {
            // A call of a parameter of function type is an expression.
            let CallableResult::Control(alternatives) = &callable.result else {
                return Ok(None);
            };
            let contract = ResolvedContract {
                alternatives: alternatives
                    .iter()
                    .map(|(name, fields)| Alternative {
                        name: name.clone(),
                        fields: fields
                            .iter()
                            .map(|(field, ty)| Parameter {
                                name: field.clone(),
                                ty: ty.clone(),
                                origins: Vec::new(),
                            })
                            .collect(),
                        condition: None,
                    })
                    .collect(),
                groups: Vec::new(),
                own_alternatives: alternatives.iter().map(|(name, _)| name.clone()).collect(),
            };
            return Ok(Some((callable.parameters.clone(), contract)));
        }
        if !self.controls.contains_key(operation) {
            return Ok(None);
        }
        let contract = self.ensure_contract(operation, line)?;
        let contract = self.contract_at(operation, arguments, scopes, contract, line)?;
        let parameters = self.controls[operation]
            .parameters
            .iter()
            .map(|p| p.ty.clone())
            .collect();
        Ok(Some((parameters, contract)))
    }

    /// The contract of a call of the generic control `operation` with
    /// `arguments`, its payload types those of the instance that the types
    /// of the arguments give, so that the caller's binders hold the values as
    /// the instance gives them ([U24], RS19); any other contract as it is.
    /// The instances that those types name are made and declared here, and
    /// elaborated into the program with the others.
    fn contract_at(
        &mut self,
        operation: &str,
        arguments: &[Expr],
        scopes: &[BodyScope],
        mut contract: ResolvedContract,
        line: u32,
    ) -> Result<ResolvedContract, Error> {
        if self.controls[operation].generics.is_empty() {
            return Ok(contract);
        }
        let given: Vec<Option<Type>> = arguments
            .iter()
            .map(|argument| match argument {
                Expr::Move(inner) => self.expr_type(inner, scopes),
                other => self.expr_type(other, scopes),
            })
            .collect();
        let mut types: Vec<&mut Type> = contract
            .alternatives
            .iter_mut()
            .flat_map(|alternative| alternative.fields.iter_mut().map(|field| &mut field.ty))
            .collect();
        self.instances
            .instance_types(operation, &given, &mut types, line)?;
        let instances = Rc::clone(&self.instances);
        let made = declare_pending(self, &instances, &[], &|_, error| error)?;
        self.early.extend(made);
        Ok(contract)
    }

    fn ensure_contract(&mut self, name: &str, call_line: u32) -> Result<ResolvedContract, Error> {
        if let Some(contract) = self.contracts.get(name) {
            return Ok(contract.clone());
        }
        let Some(control) = self.controls.get(name).cloned() else {
            return fail(call_line, "C1", format!("`{name}` is not a control"));
        };
        if !self.resolving_auto.insert(name.to_string()) {
            return fail(
                control.line,
                "G3",
                format!(
                    "`{name}` has `■ auto` and reaches itself through `■ auto` controls; write its contract"
                ),
            );
        }
        if !control.generics.is_empty() {
            // [G3] Infer on the abstract instance, where trait methods
            // and associated types are available. Callers need an open
            // signature just as for a written contract ([U24], RS60).
            let Some(instance) = self.instances.inferred_instance(&control) else {
                return fail(
                    control.line,
                    "G3",
                    format!("no abstract instance for `{name}`"),
                );
            };
            let mut contract = self.ensure_contract(&instance, call_line)?;
            for field in contract
                .alternatives
                .iter_mut()
                .flat_map(|alt| &mut alt.fields)
            {
                self.instances
                    .inferred_field(name, &mut field.ty, control.line)?;
            }
            self.resolving_auto.remove(name);
            self.contracts.insert(name.to_owned(), contract.clone());
            return Ok(contract);
        }
        let elaborated = self.elaborate_control(&control)?;
        self.resolving_auto.remove(name);
        self.elaborated_controls
            .insert(name.to_string(), elaborated);
        Ok(self.contracts.get(name).expect("inferred contract").clone())
    }

    /// Infer a value for a binding or a field, including through containers. A
    /// borrowed place gives its contents. A constructor gives its instance.
    /// Neither a borrow nor a bare template can stand in for the value in
    /// the enclosing constructor's type arguments [U24, W6].
    fn inferred_value_type(
        &mut self,
        field: &Expr,
        scopes: &[BodyScope],
    ) -> Result<Option<Type>, Error> {
        Ok(match field {
            Expr::Struct(name, _) | Expr::Variant(name, _, _)
                if resolve::Instances::generic_at(
                    &*self.instances,
                    name,
                    resolve::TemplateUse::Data(None),
                ) =>
            {
                return self.constructed_type(field, scopes);
            }
            Expr::Vector(items) => {
                for item in items {
                    if let Some(ty) = self.inferred_value_type(item, scopes)? {
                        return Ok(Some(Type::Vector(Box::new(ty))));
                    }
                }
                None
            }
            Expr::Box(inner) => self
                .inferred_value_type(inner, scopes)?
                .map(|ty| Type::Box(Box::new(ty.deref_type().clone()))),
            Expr::Call(_, args) if self.is_cell_form(field, "cell", scopes) => self
                .inferred_value_type(&args[0], scopes)?
                .map(|ty| Type::Cell(Box::new(ty.deref_type().clone()))),
            Expr::Cond(_, _, chosen, other) => match self.inferred_value_type(chosen, scopes)? {
                Some(ty) => Some(ty),
                None => self.inferred_value_type(other, scopes)?,
            },
            Expr::Field(base, name) => {
                if let Some(ty) = self.member_value_type(base, name, scopes) {
                    return Ok(Some(ty));
                }
                let Some(ty) = self.inferred_value_type(base, scopes)? else {
                    return Ok(None);
                };
                let Type::Named(owner) = ty.deref_type().unboxed() else {
                    return Ok(None);
                };
                self.structs
                    .get(owner)
                    .and_then(|st| st.fields.iter().find(|f| f.name == *name))
                    .map(|f| f.ty.deref_type().clone())
            }
            Expr::Index(base, _) => match self
                .inferred_value_type(base, scopes)?
                .as_ref()
                .map(|ty| ty.deref_type().unboxed())
            {
                Some(Type::Vector(elem)) => Some((**elem).clone()),
                _ => None,
            },
            Expr::Call(_, args)
                if self.is_cell_form(field, "contents", scopes)
                    || self.is_cell_form(field, "open", scopes) =>
            {
                match self
                    .inferred_value_type(&args[0], scopes)?
                    .as_ref()
                    .map(|ty| ty.deref_type().unboxed())
                {
                    Some(Type::Cell(contents)) => Some((**contents).clone()),
                    _ => None,
                }
            }
            Expr::Name(_) | Expr::Old(_) => self
                .expr_type(field, scopes)
                .map(|ty| ty.deref_type().clone()),
            _ => self.expr_type(field, scopes),
        })
    }

    /// A constructor with no written type can still give a known data
    /// instance. Use the same template and argument rules as the resolver,
    /// so unpacking and decisions see the fields at the supplied types [U24].
    fn constructed_type(
        &mut self,
        value: &Expr,
        scopes: &[BodyScope],
    ) -> Result<Option<Type>, Error> {
        let (name, member, fields) = match value {
            Expr::Struct(name, fields) => (name, None, fields),
            Expr::Variant(name, member, fields) => (name, Some(member.as_str()), fields),
            _ => return Ok(None),
        };
        let at = resolve::TemplateUse::Data(member);
        if !resolve::Instances::generic_at(&*self.instances, name, at) {
            return Ok(None);
        }
        let mut given = Vec::with_capacity(fields.len());
        for field in fields {
            given.push(self.inferred_value_type(field, scopes)?);
        }
        let Ok(instance) = resolve::Instances::instance_for(&*self.instances, name, at, &given)
        else {
            // Resolution supplies any missing types and diagnoses a bad use.
            return Ok(None);
        };
        let instances = Rc::clone(&self.instances);
        let made = declare_pending(self, &instances, &[], &|_, error| error)?;
        self.early.extend(made);
        Ok(Some(Type::Named(instance)))
    }

    /// Whether a value of `ty` moves only with the mark `▾` ([U11]). The
    /// resource that stands for a type parameter in an abstract instance does
    /// not count, as the parameter does not.
    fn holds_obligation(&self, ty: &Type) -> bool {
        fn inner(elab: &Elaborator, ty: &Type, seen: &mut HashSet<String>) -> bool {
            match ty {
                // A promise is consumed by `give` or `abandon` and by
                // nothing else ([TK8] of the core).
                Type::Resource(_, _)
                | Type::Outcome(_, _)
                | Type::OutcomeNamed(_)
                | Type::Promise(_) => true,
                Type::Ref(_, _)
                | Type::Bool
                | Type::Int(_)
                | Type::Float(_)
                | Type::String
                | Type::TasksNamed(_)
                | Type::Tasks(_, _)
                | Type::Future(_)
                | Type::Callable(_) => false,
                Type::Vector(elem) | Type::Box(elem) | Type::Cell(elem) => inner(elab, elem, seen),
                Type::Map(k, v) => inner(elab, k, seen) || inner(elab, v, seen),
                Type::Named(name) => {
                    if elab.resources.contains(name) && !generics::stands_for_parameter(name) {
                        return true;
                    }
                    if !seen.insert(name.clone()) {
                        return false;
                    }
                    if let Some(st) = elab.structs.get(name) {
                        return st.fields.iter().any(|f| inner(elab, &f.ty, seen));
                    }
                    if let Some(ctors) = elab.variants.get(name) {
                        return ctors
                            .iter()
                            .any(|c| c.fields.iter().any(|f| inner(elab, &f.ty, seen)));
                    }
                    false
                }
                Type::Struct(_, _) | Type::Variant(_, _) | Type::Applied(..) => false,
            }
        }
        inner(self, ty, &mut HashSet::new())
    }

    /// Whether the slot of type `expected` takes `expr` with the mark `▾`
    /// ([U11]): by the type of the slot, or, where it names a type parameter
    /// of a generic callee, by the type of the value given, since the call
    /// that instantiates the declaration carries the mark (RS19).
    fn slot_holds_obligation(&self, expr: &Expr, expected: &Type, scopes: &[BodyScope]) -> bool {
        if !self.names_type_parameter(expected) {
            return self.holds_obligation(expected);
        }
        let given = match expr {
            Expr::Move(inner) => self.expr_type(inner, scopes),
            other => self.expr_type(other, scopes),
        };
        given.is_some_and(|ty| self.holds_obligation(&ty))
    }

    /// Whether `ty`, a type of a parameter or a field as a generic
    /// declaration writes it, names one of its type parameters: a name that
    /// no declaration of the program declares, or a generic struct or
    /// variant with its types (`S<τ̄>`), which only a template still writes
    /// so ([U24]).
    fn names_type_parameter(&self, ty: &Type) -> bool {
        match ty {
            Type::Named(name) => {
                !(self.structs.contains_key(name)
                    || self.variants.contains_key(name)
                    || self.resources.contains(name))
            }
            Type::Applied(..) => true,
            Type::Ref(_, inner)
            | Type::Vector(inner)
            | Type::Box(inner)
            | Type::Cell(inner)
            | Type::Promise(inner)
            | Type::Future(inner) => self.names_type_parameter(inner),
            Type::Map(key, value) => {
                self.names_type_parameter(key) || self.names_type_parameter(value)
            }
            _ => false,
        }
    }

    /// A fieldless constructor (surface section 4) and an integer limit ([E-Limit])
    /// have the syntax of a field. A value in scope hides the type name.
    fn member_value_type(&self, base: &Expr, field: &str, scopes: &[BodyScope]) -> Option<Type> {
        let Expr::Name(name) = base else {
            return None;
        };
        if scopes.iter().any(|scope| scope.vars.contains_key(name)) {
            return None;
        }
        if matches!(field, "min" | "max")
            && let Some(ty) = IntType::from_name(name)
        {
            return Some(Type::Int(ty));
        }
        self.variants
            .contains_key(name)
            .then(|| Type::Named(name.clone()))
    }

    fn is_place_expr(&self, expr: &Expr, scopes: &[BodyScope]) -> bool {
        match expr {
            Expr::Name(_) | Expr::Index(_, _) => true,
            Expr::Field(base, field) => self.member_value_type(base, field, scopes).is_none(),
            _ => false,
        }
    }

    /// Whether `expr` is the byte view `bytes(p)` of the core ([E-Bytes],
    /// [U11]): a call of `bytes` with one argument, where the program
    /// declares no function and no control of that name and no callable
    /// parameter has it.
    fn is_byte_view(&self, expr: &Expr, scopes: &[BodyScope]) -> bool {
        matches!(expr, Expr::Call(func, arguments)
            if func == "bytes"
                && arguments.len() == 1
                && !self.functions.contains_key(func)
                && !self.controls.contains_key(func)
                && Self::callable_parameter(func, scopes).is_none())
    }

    /// Whether `expr` is the form `form` of a cell of the core: `cell(e)`,
    /// `open(p)` or `contents(e)` ([E-Cell], [E-Open], [U11]). It is a call
    /// of that name with one argument, where the program declares no
    /// function of the name and no callable parameter has it, as in the
    /// core. A control of the name does not hide the form: a control is
    /// called by a decision, and by the bind or the assignment whose whole
    /// value it is ([U6], `is_operation`), which is read before any
    /// expression is.
    fn is_cell_form(&self, expr: &Expr, form: &str, scopes: &[BodyScope]) -> bool {
        matches!(expr, Expr::Call(func, arguments)
            if func == form
                && arguments.len() == 1
                && !self.functions.contains_key(func)
                && Self::callable_parameter(func, scopes).is_none())
    }

    fn place_last_name(expr: &Expr) -> Option<String> {
        match expr {
            Expr::Move(inner) | Expr::Borrow(_, inner) => Self::place_last_name(inner),
            Expr::Name(n) => Some(n.clone()),
            Expr::Field(_, f) => Some(f.clone()),
            Expr::Index(base, _) | Expr::Slice(base, _, _) => Self::place_last_name(base),
            _ => None,
        }
    }

    fn is_borrow_or_view(&self, ty: &Type) -> bool {
        match ty {
            Type::Ref(_, _) => true,
            Type::Named(name) => self.structs.get(name).is_some_and(|s| s.is_view),
            _ => false,
        }
    }

    fn expr_origins(&self, expr: &Expr, scopes: &[BodyScope]) -> Vec<String> {
        let mut out = Vec::new();
        fn collect(elab: &Elaborator, expr: &Expr, scopes: &[BodyScope], out: &mut Vec<String>) {
            match expr {
                Expr::Name(n) => {
                    if let Some(origins) = scopes.iter().rev().find_map(|s| s.var_origins.get(n)) {
                        for o in origins {
                            if !out.contains(o) {
                                out.push(o.clone());
                            }
                        }
                    }
                }
                Expr::Borrow(_, inner)
                | Expr::Move(inner)
                | Expr::Field(inner, _)
                | Expr::Index(inner, _)
                | Expr::Slice(inner, _, _) => collect(elab, inner, scopes, out),
                // An opening holds what the name of its cell holds.
                Expr::Call(_, arguments)
                    if elab.is_byte_view(expr, scopes)
                        || elab.is_cell_form(expr, "open", scopes) =>
                {
                    collect(elab, &arguments[0], scopes, out)
                }
                Expr::Struct(sname, fields)
                    if elab.structs.get(sname).is_some_and(|s| s.is_view) =>
                {
                    for f in fields {
                        collect(elab, f, scopes, out);
                    }
                }
                _ => {}
            }
        }
        collect(self, expr, scopes, &mut out);
        out
    }

    #[allow(clippy::only_used_in_recursion)]
    fn check_arg_into(
        &self,
        expr: &Expr,
        expected: &Type,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
        line: u32,
    ) -> Result<Expr, Error> {
        match expected {
            Type::Ref(BorrowMode::Exclusive, _) => match expr {
                Expr::Borrow(BorrowMode::Exclusive, inner) => {
                    Ok(Expr::Borrow(BorrowMode::Exclusive, inner.clone()))
                }
                Expr::Name(n)
                    if matches!(
                        self.expr_type(expr, &ctx.scopes),
                        Some(Type::Ref(BorrowMode::Exclusive, _))
                    ) =>
                {
                    fail(
                        line,
                        "U11",
                        format!(
                            "an `&~` borrow argument must be marked with `~` (write `~{n}` to reborrow)"
                        ),
                    )
                }
                _ => fail(
                    line,
                    "U11",
                    "an `&~` borrow argument must be marked with `~`",
                ),
            },
            Type::Ref(BorrowMode::Shared, inner_ty) => match expr {
                Expr::Move(_) => fail(line, "U11", "`▾` cannot be used for a `&` borrow argument"),
                Expr::Borrow(BorrowMode::Exclusive, _) => {
                    fail(line, "U11", "`~` cannot be used for a `&` borrow argument")
                }
                Expr::Borrow(BorrowMode::Shared, inner) => {
                    Ok(Expr::Borrow(BorrowMode::Shared, inner.clone()))
                }
                Expr::Name(n)
                    if matches!(
                        self.expr_type(expr, &ctx.scopes),
                        Some(Type::Ref(BorrowMode::Shared, _))
                    ) =>
                {
                    Ok(Expr::Name(n.clone()))
                }
                Expr::Field(_, _)
                    if matches!(
                        self.expr_type(expr, &ctx.scopes),
                        Some(Type::Ref(BorrowMode::Shared, _))
                    ) =>
                {
                    Ok(expr.clone())
                }
                // A range is lent as a slice ([E-Slice] of the core), and
                // the bytes of a text as a byte view ([E-Bytes]).
                other
                    if self.is_place_expr(other, &ctx.scopes)
                        || matches!(other, Expr::Slice(..))
                        || self.is_byte_view(other, &ctx.scopes) =>
                {
                    Ok(Expr::Borrow(BorrowMode::Shared, Box::new(other.clone())))
                }
                other => {
                    // [U11]: a non-place expression passed to `&τ` is first bound to a hidden name,
                    // of the type of the parameter, or of its own type where the parameter's names
                    // a type parameter of a generic callee, which the instance gives (RS19).
                    let checked =
                        self.check_arg_into(other, inner_ty, selection, ctx, out, line)?;
                    let bound = if self.names_type_parameter(inner_ty) {
                        self.expr_type(other, &ctx.scopes)
                    } else {
                        Some((**inner_ty).clone())
                    };
                    let tmp = ctx.fresh_hidden_var();
                    ctx.current_scope_mut().vars.insert(
                        tmp.clone(),
                        bound.clone().unwrap_or_else(|| (**inner_ty).clone()),
                    );
                    out.push(Statement {
                        selector: selection.clone(),
                        command: Command::Bind {
                            mutable: false,
                            name: tmp.clone(),
                            ty: bound,
                            value: checked,
                        },
                        line,
                    });
                    Ok(Expr::Borrow(BorrowMode::Shared, Box::new(Expr::Name(tmp))))
                }
            },
            _ => {
                let ob = self.slot_holds_obligation(expr, expected, &ctx.scopes);
                let marks = !self.unmarked.contains(&ctx.control_name);
                match expr {
                    Expr::Borrow(BorrowMode::Exclusive, _) => {
                        fail(line, "U11", "`~` is only written for an `&~` borrow slot")
                    }
                    Expr::Move(inner) => {
                        if !ob && marks {
                            return fail(
                                line,
                                "U11",
                                "`▾` is only written when moving a value whose type holds an obligation",
                            );
                        }
                        Ok(Expr::Move(inner.clone()))
                    }
                    Expr::Struct(sname, args) => {
                        if let Some(st) = self.structs.get(sname) {
                            let mut checked = Vec::with_capacity(args.len());
                            for (arg, field) in args.iter().zip(&st.fields) {
                                checked.push(
                                    self.check_arg_into(arg, &field.ty, selection, ctx, out, line)?,
                                );
                            }
                            for arg in args.iter().skip(st.fields.len()) {
                                checked.push(arg.clone());
                            }
                            return Ok(Expr::Struct(sname.clone(), checked));
                        }
                        Ok(expr.clone())
                    }
                    Expr::Variant(vname, cname, args) => {
                        if let Some(ctors) = self.variants.get(vname)
                            && let Some(ctor) = ctors.iter().find(|c| c.name == *cname)
                        {
                            let mut checked = Vec::with_capacity(args.len());
                            for (arg, field) in args.iter().zip(&ctor.fields) {
                                checked.push(
                                    self.check_arg_into(arg, &field.ty, selection, ctx, out, line)?,
                                );
                            }
                            for arg in args.iter().skip(ctor.fields.len()) {
                                checked.push(arg.clone());
                            }
                            return Ok(Expr::Variant(vname.clone(), cname.clone(), checked));
                        }
                        Ok(expr.clone())
                    }
                    Expr::Vector(items) => {
                        if let Type::Vector(elem_ty) = expected {
                            let mut checked = Vec::with_capacity(items.len());
                            for item in items {
                                checked.push(
                                    self.check_arg_into(item, elem_ty, selection, ctx, out, line)?,
                                );
                            }
                            return Ok(Expr::Vector(checked));
                        }
                        Ok(expr.clone())
                    }
                    // `cell(e)` and `contents(e)` consume their operand
                    // ([E-Cell]), which is marked as the value of a slot of
                    // its type is.
                    Expr::Call(func, arguments) if self.is_cell_form(expr, "cell", &ctx.scopes) => {
                        let Type::Cell(contents) = expected else {
                            return Ok(expr.clone());
                        };
                        let operand = self.check_arg_into(
                            &arguments[0],
                            contents,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Expr::Call(func.clone(), vec![operand]))
                    }
                    Expr::Call(func, arguments)
                        if self.is_cell_form(expr, "contents", &ctx.scopes) =>
                    {
                        let cell = Type::Cell(Box::new(expected.clone()));
                        let operand =
                            self.check_arg_into(&arguments[0], &cell, selection, ctx, out, line)?;
                        Ok(Expr::Call(func.clone(), vec![operand]))
                    }
                    other => {
                        if ob && marks && self.is_place_expr(other, &ctx.scopes) {
                            return fail(
                                line,
                                "U11",
                                "moving a value whose type holds an obligation requires the move mark `▾`",
                            );
                        }
                        Ok(other.clone())
                    }
                }
            }
        }
    }

    fn check_untyped_value_into(
        &self,
        expr: &Expr,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
        line: u32,
    ) -> Result<Expr, Error> {
        match expr {
            Expr::Move(inner) => {
                if let Some(ty) = self.expr_type(inner, &ctx.scopes)
                    && !self.holds_obligation(&ty)
                {
                    return fail(
                        line,
                        "U11",
                        "`▾` is only written when moving a value whose type holds an obligation",
                    );
                }
                Ok(expr.clone())
            }
            Expr::Borrow(BorrowMode::Exclusive, _) => fail(
                line,
                "U11",
                "`~` requires an `&~` borrow type annotation on a bind",
            ),
            other => {
                if let Some(ty) = self.expr_type(other, &ctx.scopes) {
                    let target_ty = ty.deref_type().clone();
                    return self.check_arg_into(other, &target_ty, selection, ctx, out, line);
                }
                Ok(other.clone())
            }
        }
    }

    fn check_args_against_into(
        &self,
        arguments: &[Expr],
        param_types: &[Type],
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
        line: u32,
    ) -> Result<Vec<Expr>, Error> {
        let mut checked = Vec::with_capacity(arguments.len());
        for (idx, arg) in arguments.iter().enumerate() {
            if let Some(expected) = param_types.get(idx) {
                checked.push(self.check_arg_into(arg, expected, selection, ctx, out, line)?);
            } else {
                checked.push(arg.clone());
            }
        }
        Ok(checked)
    }

    fn lookup_captured_contract(
        &self,
        name: &str,
        scopes: &[BodyScope],
    ) -> Option<ResolvedContract> {
        if let Some(contract) = scopes
            .iter()
            .rev()
            .find_map(|s| s.captured_contracts.get(name).cloned())
        {
            return Some(contract);
        }
        let ty = scopes.iter().rev().find_map(|s| s.vars.get(name))?;
        match ty {
            // `outcome<f>` names a declared outcome or the contract of a
            // control (RS13).
            Type::OutcomeNamed(o) => self
                .outcomes
                .get(o)
                .map(|alts| ResolvedContract {
                    alternatives: alts.clone(),
                    groups: vec![o.clone()],
                    own_alternatives: Vec::new(),
                })
                .or_else(|| self.contracts.get(o).cloned()),
            _ => None,
        }
    }

    fn place_type(&self, place: &Place, scopes: &[BodyScope]) -> Option<Type> {
        let mut ty = scopes
            .iter()
            .rev()
            .find_map(|s| s.vars.get(&place.root).cloned())?
            .deref_type()
            .clone();
        for step in &place.steps {
            match step {
                PlaceStep::Field(fname) => {
                    let Type::Named(sname) = ty else {
                        return None;
                    };
                    let st = self.structs.get(&sname)?;
                    ty = st
                        .fields
                        .iter()
                        .find(|f| f.name == *fname)?
                        .ty
                        .deref_type()
                        .clone();
                }
                PlaceStep::Index(_) => {
                    let Type::Vector(elem) = ty else {
                        return None;
                    };
                    ty = *elem;
                }
            }
        }
        Some(ty)
    }

    fn expr_type(&self, expr: &Expr, scopes: &[BodyScope]) -> Option<Type> {
        match expr {
            Expr::Integer(_) | Expr::Float(_) | Expr::EmptyMap => None,
            Expr::Boolean(_) => Some(Type::Bool),
            Expr::String(_) => Some(Type::String),
            Expr::Call(name, _) if name == interpolation::TEXT_JOIN => Some(Type::String),
            Expr::Name(name) | Expr::Old(name) => scopes
                .iter()
                .rev()
                .find_map(|scope| scope.vars.get(name).cloned()),
            Expr::Move(inner) | Expr::Clone(inner) => self
                .expr_type(inner, scopes)
                .map(|t| t.deref_type().clone()),
            Expr::Box(inner) => self
                .expr_type(inner, scopes)
                .map(|t| Type::Box(Box::new(t.deref_type().clone()))),
            Expr::Borrow(mode, inner) => self
                .expr_type(inner, scopes)
                .map(|t| Type::Ref(*mode, Box::new(t.deref_type().clone()))),
            Expr::Len(_) | Expr::Count(_) => Some(Type::Int(IntType::Usize)),
            Expr::Lambda(_, _) => None,
            Expr::TasksEmpty(prod) => {
                if prod.is_empty() {
                    None
                } else {
                    Some(Type::TasksNamed(prod.clone()))
                }
            }
            Expr::Struct(name, _) => Some(Type::Named(name.clone())),
            Expr::Variant(name, _, _) => Some(Type::Named(name.clone())),
            // A vector stores values. Reading a borrowed place supplies
            // its contents even when the element type is inferred [U11].
            // Leave an explicit loan for the ordinary refusal [W6].
            Expr::Vector(items) => items.iter().find_map(|item| {
                let ty = self.expr_type(item, scopes)?;
                let element = match item {
                    Expr::Borrow(_, _) => ty,
                    _ => ty.deref_type().clone(),
                };
                Some(Type::Vector(Box::new(element)))
            }),
            Expr::Field(base, field) => {
                if let Some(ty) = self.member_value_type(base, field, scopes) {
                    return Some(ty);
                }
                let base_ty = self.expr_type(base, scopes)?.deref_type().clone();
                let Type::Named(sname) = base_ty else {
                    return None;
                };
                self.structs
                    .get(&sname)?
                    .fields
                    .iter()
                    .find(|f| f.name == *field)
                    .map(|f| f.ty.clone())
            }
            Expr::Index(base, _) => {
                let base_ty = self.expr_type(base, scopes)?.deref_type().clone();
                match base_ty {
                    Type::Vector(elem) => Some(*elem),
                    _ => None,
                }
            }
            // A range has the type of its vector or string ([E-Slice]).
            Expr::Slice(base, _, _) => {
                let base_ty = self.expr_type(base, scopes)?.deref_type().unboxed().clone();
                matches!(base_ty, Type::Vector(_) | Type::String).then_some(base_ty)
            }
            Expr::Unary(Unary::Not, _) => Some(Type::Bool),
            Expr::Unary(Unary::Negate, inner) => self
                .expr_type(inner, scopes)
                .map(|t| t.deref_type().clone()),
            Expr::Binary(op, left, right) => {
                if op.level() <= 3 {
                    Some(Type::Bool)
                } else {
                    self.expr_type(left, scopes)
                        .or_else(|| self.expr_type(right, scopes))
                        .map(|t| t.deref_type().clone())
                }
            }
            Expr::Cond(_, _, chosen, other) => self
                .expr_type(chosen, scopes)
                .or_else(|| self.expr_type(other, scopes)),
            Expr::Call(func, arguments) => {
                // A call of a parameter of function type has its result
                // type ([U27]).
                if let Some(callable) = Self::callable_parameter(func, scopes) {
                    return match &callable.result {
                        CallableResult::Function(result) => Some(result.clone()),
                        CallableResult::Control(_) => None,
                    };
                }
                // The bytes of a text have the type of a vector of `u8`
                // ([E-Bytes]).
                if self.is_byte_view(expr, scopes) {
                    return Some(Type::Vector(Box::new(Type::Int(IntType::U8))));
                }
                // `cell(e)` is a cell of what `e` is, and `open(p)` and
                // `contents(e)` are what the cell holds ([E-Cell]).
                if self.is_cell_form(expr, "cell", scopes) {
                    return self
                        .expr_type(&arguments[0], scopes)
                        .map(|ty| Type::Cell(Box::new(ty.deref_type().clone())));
                }
                if self.is_cell_form(expr, "open", scopes)
                    || self.is_cell_form(expr, "contents", scopes)
                {
                    return match self
                        .expr_type(&arguments[0], scopes)
                        .as_ref()
                        .map(|ty| ty.deref_type().unboxed())
                    {
                        Some(Type::Cell(contents)) => Some((**contents).clone()),
                        _ => None,
                    };
                }
                if !self.functions.contains_key(func) {
                    if func == "is_scalar_boundary" {
                        return Some(Type::Bool);
                    }
                    if func == "trim" {
                        return Some(Type::String);
                    }
                    // A call of a number type with no function of that name
                    // is a conversion to it ([E-Convert], [E-Float]).
                    if arguments.len() == 1
                        && let Some(ty @ (Type::Int(_) | Type::Float(_))) = Type::from_name(func)
                    {
                        return Some(ty);
                    }
                }
                self.functions.get(func).cloned()
            }
        }
    }

    /// The call of an implementation's control that the method call
    /// `r.m(ā)` is, in an instance where the type of `r`, or the type that it
    /// borrows, is a type parameter that a trait with a control `m` bounds
    /// ([U12], [U20]). The receiver is the first argument, lent exclusively
    /// where the receiver of `m` is `&~self`, as [U12] lends it.
    fn trait_call(
        &mut self,
        call: &SurfaceCall,
        ctx: &ControlElab,
        line: u32,
    ) -> Result<Option<SurfaceCall>, Error> {
        let SurfaceCall::Method {
            receiver,
            method,
            arguments,
            site,
        } = call
        else {
            return Ok(None);
        };
        let Some(bounds) = self.bounds.get(&ctx.control_name) else {
            return Ok(None);
        };
        // [U20] Only the original receiver can select a bound. Its
        // position, unlike its instantiated type, identifies the parameter.
        // None records an ordinary method, even if a bound in a later
        // instance has both its name and its concrete receiver type.
        let choice = if let Some(recorded) = self.method_bounds.get(site) {
            *recorded
        } else {
            if self.unmarked.contains(&ctx.control_name) {
                return fail(
                    line,
                    "U20",
                    format!("no abstract receiver for method `{method}`"),
                );
            }
            let choice = self.expr_type(receiver, &ctx.scopes).and_then(|ty| {
                bounds.iter().position(|(bound, name)| {
                    bound == ty.deref_type()
                        && self
                            .controls
                            .contains_key(&generics::implementation_control(name, bound, method))
                })
            });
            self.method_bounds.insert(*site, choice);
            choice
        };
        let Some(i) = choice else { return Ok(None) };
        let (bound, trait_name) = &bounds[i];
        let operation = generics::implementation_control(trait_name, bound, method);
        let Some(control) = self.controls.get(&operation) else {
            return fail(
                line,
                "U20",
                format!("no implementation of `{method}` for `{bound}`"),
            );
        };
        let lends = control
            .parameters
            .first()
            .is_some_and(|parameter| matches!(parameter.ty, Type::Ref(BorrowMode::Exclusive, _)));
        let receiver = if lends {
            Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone()))
        } else {
            receiver.clone()
        };
        let mut all = vec![receiver];
        all.extend(arguments.iter().cloned());
        Ok(Some(SurfaceCall::Direct {
            mode: CallMode::Sync,
            operation,
            arguments: all,
        }))
    }

    /// The control of an implementation has the signature that the trait
    /// gives it once `self` and the associated types are replaced ([U25]):
    /// the types of the parameters in their order; the alternatives of the
    /// contract in any order, each with the types of its payload in their
    /// order and a borrow derived from the parameters at the same places;
    /// `async` where the trait's is; `faults` only where the trait's may;
    /// no effect that the trait's does not use; and the precondition and
    /// the conditions of the trait's, the same formulas once its parameters
    /// and payload fields are named as here, by position.
    fn check_conformance(
        &self,
        signature: &SurfaceControl,
        control: &SurfaceControl,
    ) -> Result<(), Error> {
        let line = control.line;
        let name = &signature.name;
        let types = |parameters: &[Parameter]| -> Vec<String> {
            parameters
                .iter()
                .map(|parameter| format_surface_type(&parameter.ty))
                .collect()
        };
        let (want, have) = (types(&signature.parameters), types(&control.parameters));
        if want != have {
            return fail(
                line,
                "U25",
                format!(
                    "the parameters of `{name}` have the types ({}), and the trait gives ({})",
                    have.join(", "),
                    want.join(", ")
                ),
            );
        }
        let SurfaceContract::Entries(entries) = &control.contract else {
            return fail(
                line,
                "U25",
                format!("`{name}` writes the contract of the trait"),
            );
        };
        let SurfaceContract::Entries(declared) = &signature.contract else {
            unreachable!("a control of a trait writes its contract")
        };
        let have = self.resolve_written_contract(entries, line)?;
        let want = self.resolve_written_contract(declared, signature.line)?;
        let payload = |alternative: &Alternative, parameters: &[Parameter]| -> Vec<String> {
            alternative
                .fields
                .iter()
                .map(|field| {
                    let origins: Vec<String> = field
                        .origins
                        .iter()
                        .map(|origin| {
                            let (base, suffix) = match origin.strip_suffix(".*") {
                                Some(base) => (base, ".*"),
                                None => (origin.as_str(), ""),
                            };
                            match parameters.iter().position(|p| p.name == base) {
                                Some(index) => format!("parameter {}{suffix}", index + 1),
                                None => origin.clone(),
                            }
                        })
                        .collect();
                    if origins.is_empty() {
                        format_surface_type(&field.ty)
                    } else {
                        format!(
                            "{} ∈ {}",
                            format_surface_type(&field.ty),
                            origins.join(", ")
                        )
                    }
                })
                .collect()
        };
        let mut names: Vec<&str> = have.alternatives.iter().map(|a| a.name.as_str()).collect();
        let mut wanted: Vec<&str> = want.alternatives.iter().map(|a| a.name.as_str()).collect();
        names.sort_unstable();
        wanted.sort_unstable();
        if names != wanted {
            return fail(
                line,
                "U25",
                format!(
                    "the contract of `{name}` has the alternatives {}, and the trait gives {}",
                    names.join(", "),
                    wanted.join(", ")
                ),
            );
        }
        for alternative in &want.alternatives {
            let given = have
                .alternatives
                .iter()
                .find(|a| a.name == alternative.name)
                .expect("the same names");
            let (want, have) = (
                payload(alternative, &signature.parameters),
                payload(given, &control.parameters),
            );
            if want != have {
                return fail(
                    line,
                    "U25",
                    format!(
                        "the payload of `{}` of `{name}` has the types ({}), and the trait gives ({})",
                        alternative.name,
                        have.join(", "),
                        want.join(", ")
                    ),
                );
            }
        }
        if control.is_async != signature.is_async {
            return fail(
                line,
                "U25",
                format!("`{name}` is `async` exactly where the control of the trait is"),
            );
        }
        if control.faults && !signature.faults {
            return fail(
                line,
                "U25",
                format!("`{name}` may fault, and the control of the trait may not"),
            );
        }
        if let Some(effect) = control
            .uses
            .iter()
            .find(|effect| !signature.uses.contains(effect))
        {
            return fail(
                line,
                "U25",
                format!("`{name}` uses `{effect}`, which the control of the trait does not use"),
            );
        }
        // A generic declaration is checked once ([U24]), against the
        // precondition and the conditions of the trait's control: each
        // instance calls a control with the same ones. The trait's formulas
        // name the parameters and the fields of each payload as this control
        // does, by position.
        let renames: HashMap<String, String> = signature
            .parameters
            .iter()
            .zip(&control.parameters)
            .map(|(declared, given)| (declared.name.clone(), given.name.clone()))
            .collect();
        let named_here = |formula: &Option<Expr>, renames: &HashMap<String, String>| {
            formula.as_ref().map(|formula| {
                let mut formula = formula.clone();
                rename_expr(&mut formula, renames);
                formula.to_string()
            })
        };
        let written = |formula: &Option<Expr>| formula.as_ref().map(ToString::to_string);
        match (
            named_here(&signature.precondition, &renames),
            written(&control.precondition),
        ) {
            (None, Some(_)) => {
                return fail(
                    line,
                    "U25",
                    format!("`{name}` has a precondition, and the control of the trait has none"),
                );
            }
            (Some(want), None) => {
                return fail(
                    line,
                    "U25",
                    format!(
                        "`{name}` has no precondition, and the trait's is `{want}` in the names of this control"
                    ),
                );
            }
            (Some(want), Some(have)) if want != have => {
                return fail(
                    line,
                    "U25",
                    format!(
                        "`{name}` has the precondition `{have}`, and the trait's is `{want}` in the names of this control"
                    ),
                );
            }
            _ => {}
        }
        for alternative in &want.alternatives {
            let given = have
                .alternatives
                .iter()
                .find(|a| a.name == alternative.name)
                .expect("the same names");
            let mut renames = renames.clone();
            renames.extend(
                alternative
                    .fields
                    .iter()
                    .zip(&given.fields)
                    .map(|(declared, given)| (declared.name.clone(), given.name.clone())),
            );
            let label = &alternative.name;
            match (
                named_here(&alternative.condition, &renames),
                written(&given.condition),
            ) {
                (None, Some(_)) => {
                    return fail(
                        line,
                        "U25",
                        format!("`{label}` of `{name}` has a condition, and the trait's has none"),
                    );
                }
                (Some(want), None) => {
                    return fail(
                        line,
                        "U25",
                        format!(
                            "`{label}` of `{name}` has no condition, and the trait's is `{want}` in the names of this control"
                        ),
                    );
                }
                (Some(want), Some(have)) if want != have => {
                    return fail(
                        line,
                        "U25",
                        format!(
                            "`{label}` of `{name}` has the condition `{have}`, and the trait's is `{want}` in the names of this control"
                        ),
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn resolve_surface_call(
        &mut self,
        call: &SurfaceCall,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
        line: u32,
    ) -> Result<(CallMode, String, Vec<Expr>, ResolvedContract), Error> {
        let rewritten = self.trait_call(call, ctx, line)?;
        let call = rewritten.as_ref().unwrap_or(call);
        let mode = match call {
            SurfaceCall::Direct { mode, .. } => *mode,
            SurfaceCall::Method { .. } => CallMode::Sync,
            SurfaceCall::AwaitMethod(_) => CallMode::Await,
        };
        let signature = match call {
            SurfaceCall::Direct {
                operation,
                arguments,
                ..
            } => self.defined_signature(operation, arguments, &ctx.scopes, line)?,
            SurfaceCall::Method { .. } | SurfaceCall::AwaitMethod(_) => None,
        };
        let (op_name, core_args, contract) = match (call, signature) {
            (
                SurfaceCall::Direct {
                    operation,
                    arguments,
                    ..
                },
                Some((param_types, callee)),
            ) => {
                let checked = self.check_args_against_into(
                    arguments,
                    &param_types,
                    selection,
                    ctx,
                    out,
                    line,
                )?;
                (operation.clone(), checked, callee)
            }
            (other, _) => {
                // `capture` and `forward` on `await take(~f)` and on
                // `await f.take()`.
                if let Some(future) = self.awaited_take(other, line)? {
                    let (core_args, contract) = self.take_of(&future, selection, ctx, out, line)?;
                    return Ok((CallMode::Await, "take".to_string(), core_args, contract));
                }
                let Some(res) = self.resolve_builtin_call(other, selection, ctx, out, line)? else {
                    let SurfaceCall::Direct { operation, .. } = other else {
                        unreachable!();
                    };
                    return fail(line, "C1", format!("`{operation}` is not a control"));
                };
                res
            }
        };
        Ok((mode, op_name, core_args, contract))
    }

    /// The operand of `take` where `call` is `await take(~f)` (core,
    /// [E-Take]) or its method form `await f.take()` ([U12]). A control
    /// `take` that the program declares is what the call form names, and
    /// its signature is found before this is asked. The method form
    /// lends its receiver exclusively, as the operation declares, and of
    /// the operations that are awaited `take` of a future is the one
    /// that has it: another method is refused.
    fn awaited_take(&self, call: &SurfaceCall, line: u32) -> Result<Option<Expr>, Error> {
        match call {
            SurfaceCall::Direct {
                mode: CallMode::Await,
                operation,
                arguments,
            } if operation == "take" => {
                if arguments.len() != 1 {
                    return fail(line, "C1", "`await take` takes 1 argument");
                }
                Ok(Some(arguments[0].clone()))
            }
            SurfaceCall::AwaitMethod(awaited) => {
                let AwaitedMethod {
                    receiver,
                    method,
                    arguments,
                } = &**awaited;
                if method != "take" {
                    return fail(
                        line,
                        "U12",
                        format!(
                            "`{method}` is not awaited in the method form: `await p.take()` waits on a future, and an `async` control is awaited as `await {method}(…)`"
                        ),
                    );
                }
                if !arguments.is_empty() {
                    return fail(line, "C1", "`take` takes 0 arguments");
                }
                Ok(Some(Expr::Borrow(
                    BorrowMode::Exclusive,
                    Box::new(receiver.clone()),
                )))
            }
            _ => Ok(None),
        }
    }

    /// `await take` of `operand` (core, [E-Take]): the core arguments and
    /// the contract, whose `given` has what was promised. The operand is
    /// an exclusive borrow of a future, written `~f` for a mutable place
    /// of the type `future<t>` or for a name of the type `&~future<t>`
    /// ([U11]).
    fn take_of(
        &self,
        operand: &Expr,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
        line: u32,
    ) -> Result<(Vec<Expr>, ResolvedContract), Error> {
        let place = match operand {
            Expr::Borrow(_, place) => place,
            other => other,
        };
        let Some(Type::Future(promised)) = self
            .expr_type(place, &ctx.scopes)
            .map(|ty| ty.deref_type().clone())
        else {
            return fail(
                line,
                "C1",
                "`await take` requires a future, which it is lent exclusively: `await take(~f)`",
            );
        };
        let lent = self.check_arg_into(
            operand,
            &Type::Ref(
                BorrowMode::Exclusive,
                Box::new(Type::Future(promised.clone())),
            ),
            selection,
            ctx,
            out,
            line,
        )?;
        let alternative = |name: &str, fields: Vec<Parameter>| Alternative {
            name: name.to_string(),
            fields,
            condition: None,
        };
        let names = ["given", "abandoned", "cancelled"];
        Ok((
            vec![lent],
            ResolvedContract {
                alternatives: vec![
                    alternative(
                        "given",
                        vec![Parameter {
                            name: "value".to_string(),
                            ty: *promised,
                            origins: Vec::new(),
                        }],
                    ),
                    alternative("abandoned", Vec::new()),
                    alternative("cancelled", Vec::new()),
                ],
                groups: Vec::new(),
                own_alternatives: names.iter().map(|name| name.to_string()).collect(),
            },
        ))
    }

    /// `Δ promise()` (core, [E-Promise]), where the program declares no
    /// function and no callable parameter of the name, whose call is
    /// decided as a `bool`: the core operation `promise⟨τ⟩`, which keeps
    /// its type in its name, and its contract `made {giver: promise<τ>,
    /// taker: future<τ>}`. A control of the name, declared or given for a
    /// parameter, is what the call names, and its signature is found
    /// before this is asked. A call has no type arguments in Rails
    /// ([U20]), so `τ` comes from the type written for one of the two
    /// names of an arm, which [U7] holds to be `made`.
    fn resolve_promise(
        &self,
        call: &SurfaceCall,
        arms: &[SurfaceArm],
        scopes: &[BodyScope],
        line: u32,
    ) -> Result<Option<(String, ResolvedContract)>, Error> {
        let SurfaceCall::Direct {
            mode: CallMode::Sync,
            operation,
            arguments,
        } = call
        else {
            return Ok(None);
        };
        if operation != "promise"
            || self.functions.contains_key("promise")
            || Self::callable_parameter("promise", scopes).is_some()
        {
            return Ok(None);
        }
        if !arguments.is_empty() {
            return fail(line, "C1", "`promise` takes 0 arguments");
        }
        let written = arms
            .iter()
            .filter_map(|arm| arm.patterns.as_deref())
            .find_map(|patterns| match patterns {
                [
                    Pattern {
                        ty: Some(Type::Promise(promised)),
                        ..
                    },
                    _,
                ]
                | [
                    _,
                    Pattern {
                        ty: Some(Type::Future(promised)),
                        ..
                    },
                ] => Some((**promised).clone()),
                _ => None,
            });
        let Some(promised) = written else {
            return fail(
                line,
                "U20",
                "`promise()` has the type of what is promised from a written type: `made {giver: promise<t>, taker}` or `made {giver, taker: future<t>}`",
            );
        };
        let end = |name: &str, ty: Type| Parameter {
            name: name.to_string(),
            ty,
            origins: Vec::new(),
        };
        Ok(Some((
            format!("promise⟨{promised}⟩"),
            ResolvedContract {
                alternatives: vec![Alternative {
                    name: "made".to_string(),
                    fields: vec![
                        end("giver", Type::Promise(Box::new(promised.clone()))),
                        end("taker", Type::Future(Box::new(promised))),
                    ],
                    condition: None,
                }],
                groups: Vec::new(),
                own_alternatives: vec!["made".to_string()],
            },
        )))
    }

    #[allow(clippy::type_complexity)]
    fn resolve_builtin_call(
        &self,
        call: &SurfaceCall,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
        line: u32,
    ) -> Result<Option<(String, Vec<Expr>, ResolvedContract)>, Error> {
        let single_alt = |name: &str, fields: Vec<Parameter>| ResolvedContract {
            alternatives: vec![Alternative {
                name: name.to_string(),
                fields,
                condition: None,
            }],
            groups: Vec::new(),
            own_alternatives: vec![name.to_string()],
        };
        let two_alts = |a: (&str, Vec<Parameter>), b: (&str, Vec<Parameter>)| ResolvedContract {
            alternatives: vec![
                Alternative {
                    name: a.0.to_string(),
                    fields: a.1,
                    condition: None,
                },
                Alternative {
                    name: b.0.to_string(),
                    fields: b.1,
                    condition: None,
                },
            ],
            groups: Vec::new(),
            own_alternatives: vec![a.0.to_string(), b.0.to_string()],
        };
        let p = |name: &str, ty: Type| Parameter {
            name: name.to_string(),
            ty,
            origins: Vec::new(),
        };
        let p_orig = |name: &str, ty: Type, origin: &str| Parameter {
            name: name.to_string(),
            ty,
            origins: vec![origin.to_string()],
        };

        match call {
            // The one built-in operation that is awaited in the method
            // form is `take` of a future, which `awaited_take` reads.
            SurfaceCall::AwaitMethod(_) => Ok(None),
            SurfaceCall::Method {
                receiver,
                method,
                arguments,
                ..
            } => {
                if self.controls.contains_key(method) {
                    return fail(
                        line,
                        "U12",
                        format!(
                            "`{method}` is a control of this module and cannot be called in method form; call `{method}(…)` instead"
                        ),
                    );
                }
                let rec_ty = self
                    .expr_type(receiver, &ctx.scopes)
                    .map(|t| t.deref_type().clone());
                match (method.as_str(), rec_ty) {
                    ("push", Some(Type::Vector(elem))) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`push` takes 1 argument");
                        }
                        let val =
                            self.check_arg_into(&arguments[0], &elem, selection, ctx, out, line)?;
                        Ok(Some((
                            "push".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone())),
                                val,
                            ],
                            single_alt("done", Vec::new()),
                        )))
                    }
                    ("pop", Some(Type::Vector(elem))) => {
                        if !arguments.is_empty() {
                            return fail(line, "C1", "`pop` takes 0 arguments");
                        }
                        Ok(Some((
                            "pop".to_string(),
                            vec![Expr::Borrow(
                                BorrowMode::Exclusive,
                                Box::new(receiver.clone()),
                            )],
                            two_alts(("item", vec![p("value", *elem)]), ("empty", Vec::new())),
                        )))
                    }
                    ("take", Some(Type::Vector(elem))) => {
                        if !arguments.is_empty() {
                            return fail(line, "C1", "`take` takes 0 arguments");
                        }
                        let vec_ty = Type::Vector(elem.clone());
                        Ok(Some((
                            "take".to_string(),
                            vec![receiver.clone()],
                            two_alts(
                                ("item", vec![p("head", *elem), p("tail", vec_ty)]),
                                ("empty", Vec::new()),
                            ),
                        )))
                    }
                    ("swap" | "slide", Some(Type::Vector(_))) => {
                        let [left, right] = arguments.as_slice() else {
                            return fail(line, "C1", format!("`{method}` takes 2 index arguments"));
                        };
                        let index = Type::Int(IntType::Usize);
                        let left = self.check_arg_into(left, &index, selection, ctx, out, line)?;
                        let right =
                            self.check_arg_into(right, &index, selection, ctx, out, line)?;
                        let hit = if method == "swap" { "swapped" } else { "moved" };
                        Ok(Some((
                            method.to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone())),
                                left,
                                right,
                            ],
                            two_alts((hit, Vec::new()), ("out_of_bounds", Vec::new())),
                        )))
                    }
                    ("split_off", Some(Type::Vector(elem))) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`split_off` takes 1 argument");
                        }
                        let at = self.check_arg_into(
                            &arguments[0],
                            &Type::Int(IntType::Usize),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "split_off".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone())),
                                at,
                            ],
                            two_alts(
                                ("split", vec![p("tail", Type::Vector(elem))]),
                                ("out_of_bounds", Vec::new()),
                            ),
                        )))
                    }
                    ("append", Some(Type::Vector(elem))) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`append` takes 1 argument");
                        }
                        let other = self.check_arg_into(
                            &arguments[0],
                            &Type::Vector(elem),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "append".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone())),
                                other,
                            ],
                            single_alt("done", Vec::new()),
                        )))
                    }
                    ("pop_first", Some(Type::Map(k, v))) => {
                        if !arguments.is_empty() {
                            return fail(line, "C1", "`pop_first` takes 0 arguments");
                        }
                        Ok(Some((
                            "pop_first".to_string(),
                            vec![Expr::Borrow(
                                BorrowMode::Exclusive,
                                Box::new(receiver.clone()),
                            )],
                            two_alts(
                                ("item", vec![p("key", *k), p("value", *v)]),
                                ("empty", Vec::new()),
                            ),
                        )))
                    }
                    ("get", Some(Type::Map(k, v))) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`get` takes 1 argument");
                        }
                        let k_ref = Type::Ref(BorrowMode::Shared, k);
                        let key =
                            self.check_arg_into(&arguments[0], &k_ref, selection, ctx, out, line)?;
                        Ok(Some((
                            "get".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Shared, Box::new(receiver.clone())),
                                key,
                            ],
                            two_alts(
                                (
                                    "found",
                                    vec![p_orig("value", Type::Ref(BorrowMode::Shared, v), "map")],
                                ),
                                ("missing", Vec::new()),
                            ),
                        )))
                    }
                    ("insert", Some(Type::Map(k, v))) => {
                        if arguments.len() != 2 {
                            return fail(line, "C1", "`insert` takes 2 arguments");
                        }
                        let key =
                            self.check_arg_into(&arguments[0], &k, selection, ctx, out, line)?;
                        let val =
                            self.check_arg_into(&arguments[1], &v, selection, ctx, out, line)?;
                        Ok(Some((
                            "insert".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone())),
                                key,
                                val,
                            ],
                            two_alts(
                                ("inserted", Vec::new()),
                                ("replaced", vec![p("previous", *v)]),
                            ),
                        )))
                    }
                    ("remove", Some(Type::Map(k, v))) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`remove` takes 1 argument");
                        }
                        let k_ref = Type::Ref(BorrowMode::Shared, k);
                        let key =
                            self.check_arg_into(&arguments[0], &k_ref, selection, ctx, out, line)?;
                        Ok(Some((
                            "remove".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Exclusive, Box::new(receiver.clone())),
                                key,
                            ],
                            two_alts(
                                ("removed", vec![p("previous", *v)]),
                                ("missing", Vec::new()),
                            ),
                        )))
                    }
                    // [E-AsText]: the receiver is lent shared, and the text
                    // holds its loan.
                    ("as_text", Some(Type::Vector(elem))) if *elem == Type::Int(IntType::U8) => {
                        if !arguments.is_empty() {
                            return fail(line, "C1", "`as_text` takes 0 arguments");
                        }
                        Ok(Some((
                            "as_text".to_string(),
                            vec![Expr::Borrow(BorrowMode::Shared, Box::new(receiver.clone()))],
                            two_alts(
                                (
                                    "text",
                                    vec![p_orig(
                                        "value",
                                        Type::Ref(BorrowMode::Shared, Box::new(Type::String)),
                                        "bytes",
                                    )],
                                ),
                                ("invalid", vec![p("at", Type::Int(IntType::Usize))]),
                            ),
                        )))
                    }
                    ("entry_at", Some(Type::Map(k, v))) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`entry_at` takes 1 argument");
                        }
                        let pos = self.check_arg_into(
                            &arguments[0],
                            &Type::Int(IntType::Usize),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "entry_at".to_string(),
                            vec![
                                Expr::Borrow(BorrowMode::Shared, Box::new(receiver.clone())),
                                pos,
                            ],
                            two_alts(
                                (
                                    "item",
                                    vec![
                                        p_orig("key", Type::Ref(BorrowMode::Shared, k), "map"),
                                        p_orig("value", Type::Ref(BorrowMode::Shared, v), "map"),
                                        p("next", Type::Int(IntType::Usize)),
                                    ],
                                ),
                                ("finished", Vec::new()),
                            ),
                        )))
                    }
                    (
                        "checked_add" | "checked_sub" | "checked_mul" | "checked_div",
                        Some(ty @ Type::Int(_)),
                    ) => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", format!("`{method}` takes 1 argument"));
                        }
                        let b =
                            self.check_arg_into(&arguments[0], &ty, selection, ctx, out, line)?;
                        let fits = match method.as_str() {
                            "checked_add" => "sum",
                            "checked_sub" => "difference",
                            "checked_mul" => "product",
                            _ => "quotient",
                        };
                        Ok(Some((
                            method.clone(),
                            vec![receiver.clone(), b],
                            two_alts((fits, vec![p("value", ty)]), ("overflow", Vec::new())),
                        )))
                    }
                    (_, other) => fail(
                        line,
                        "U12",
                        format!(
                            "`{method}` is not a built-in method of {}",
                            other
                                .map(|t| format!("`{t}`"))
                                .unwrap_or_else(|| "this receiver".to_string())
                        ),
                    ),
                }
            }
            SurfaceCall::Direct {
                mode,
                operation,
                arguments,
            } => {
                // [U27] A function parameter can supply the Boolean
                // operand of a decision, even for an integer type
                // name or total_order. Its call is an expression.
                if *mode != CallMode::Sync
                    || self.controls.contains_key(operation)
                    || Self::callable_parameter(operation, &ctx.scopes).is_some()
                {
                    return Ok(None);
                }
                match operation.as_str() {
                    "emit" => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`emit` takes 1 argument");
                        }
                        let s_ref = Type::Ref(BorrowMode::Shared, Box::new(Type::String));
                        let text =
                            self.check_arg_into(&arguments[0], &s_ref, selection, ctx, out, line)?;
                        Ok(Some((
                            "emit".to_string(),
                            vec![text],
                            single_alt("done", Vec::new()),
                        )))
                    }
                    "push" => {
                        if arguments.len() != 2 {
                            return fail(line, "C1", "`push` takes 2 arguments");
                        }
                        let Some(Type::Vector(elem)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`push` requires a vector place");
                        };
                        let rec = self.check_arg_into(
                            &arguments[0],
                            &Type::Ref(BorrowMode::Exclusive, Box::new(Type::Vector(elem.clone()))),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        let val =
                            self.check_arg_into(&arguments[1], &elem, selection, ctx, out, line)?;
                        Ok(Some((
                            "push".to_string(),
                            vec![rec, val],
                            single_alt("done", Vec::new()),
                        )))
                    }
                    "pop" => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`pop` takes 1 argument");
                        }
                        let Some(Type::Vector(elem)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`pop` requires a vector place");
                        };
                        let rec = self.check_arg_into(
                            &arguments[0],
                            &Type::Ref(BorrowMode::Exclusive, Box::new(Type::Vector(elem.clone()))),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "pop".to_string(),
                            vec![rec],
                            two_alts(("item", vec![p("value", *elem)]), ("empty", Vec::new())),
                        )))
                    }
                    // `give(▾g, e)` and `abandon(▾g)` consume a promise
                    // (core, [E-Give], [E-Abandon]), which carries its
                    // mark since it holds an obligation ([U11]).
                    "give" | "abandon" => {
                        let arity = if operation == "give" { 2 } else { 1 };
                        if arguments.len() != arity {
                            return fail(
                                line,
                                "C1",
                                format!(
                                    "`{operation}` takes {arity} argument{}",
                                    if arity == 1 { "" } else { "s" }
                                ),
                            );
                        }
                        let Some(Type::Promise(promised)) =
                            self.expr_type(&arguments[0], &ctx.scopes)
                        else {
                            return fail(
                                line,
                                "C1",
                                format!("`{operation}` requires a promise, which it consumes"),
                            );
                        };
                        let giver = self.check_arg_into(
                            &arguments[0],
                            &Type::Promise(promised.clone()),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        if operation == "abandon" {
                            return Ok(Some((
                                "abandon".to_string(),
                                vec![giver],
                                single_alt("done", Vec::new()),
                            )));
                        }
                        let value = self.check_arg_into(
                            &arguments[1],
                            &promised,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "give".to_string(),
                            vec![giver, value],
                            two_alts(("given", Vec::new()), ("gone", vec![p("value", *promised)])),
                        )))
                    }
                    "take" => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`take` takes 1 argument");
                        }
                        let Some(Type::Vector(elem)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`take` requires a vector");
                        };
                        let vec_ty = Type::Vector(elem.clone());
                        let rec =
                            self.check_arg_into(&arguments[0], &vec_ty, selection, ctx, out, line)?;
                        Ok(Some((
                            "take".to_string(),
                            vec![rec],
                            two_alts(
                                ("item", vec![p("head", *elem), p("tail", vec_ty)]),
                                ("empty", Vec::new()),
                            ),
                        )))
                    }
                    "split_off" | "append" | "swap" | "slide" => {
                        let indexed = operation == "swap" || operation == "slide";
                        let arity = if indexed { 3 } else { 2 };
                        if arguments.len() != arity {
                            return fail(
                                line,
                                "C1",
                                format!("`{operation}` takes {arity} arguments"),
                            );
                        }
                        let Some(Type::Vector(elem)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(
                                line,
                                "C1",
                                format!("`{operation}` requires a vector place"),
                            );
                        };
                        let vec_ty = Type::Vector(elem);
                        let rec = self.check_arg_into(
                            &arguments[0],
                            &Type::Ref(BorrowMode::Exclusive, Box::new(vec_ty.clone())),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        if indexed {
                            let index = Type::Int(IntType::Usize);
                            let left = self.check_arg_into(
                                &arguments[1],
                                &index,
                                selection,
                                ctx,
                                out,
                                line,
                            )?;
                            let right = self.check_arg_into(
                                &arguments[2],
                                &index,
                                selection,
                                ctx,
                                out,
                                line,
                            )?;
                            let hit = if operation == "swap" {
                                "swapped"
                            } else {
                                "moved"
                            };
                            return Ok(Some((
                                operation.to_string(),
                                vec![rec, left, right],
                                two_alts((hit, Vec::new()), ("out_of_bounds", Vec::new())),
                            )));
                        }
                        if operation == "append" {
                            let other = self.check_arg_into(
                                &arguments[1],
                                &vec_ty,
                                selection,
                                ctx,
                                out,
                                line,
                            )?;
                            return Ok(Some((
                                "append".to_string(),
                                vec![rec, other],
                                single_alt("done", Vec::new()),
                            )));
                        }
                        let at = self.check_arg_into(
                            &arguments[1],
                            &Type::Int(IntType::Usize),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "split_off".to_string(),
                            vec![rec, at],
                            two_alts(
                                ("split", vec![p("tail", vec_ty)]),
                                ("out_of_bounds", Vec::new()),
                            ),
                        )))
                    }
                    "pop_first" => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`pop_first` takes 1 argument");
                        }
                        let Some(Type::Map(k, v)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`pop_first` requires a map place");
                        };
                        let map_ref = Type::Ref(
                            BorrowMode::Exclusive,
                            Box::new(Type::Map(k.clone(), v.clone())),
                        );
                        let m = self.check_arg_into(
                            &arguments[0],
                            &map_ref,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "pop_first".to_string(),
                            vec![m],
                            two_alts(
                                ("item", vec![p("key", *k), p("value", *v)]),
                                ("empty", Vec::new()),
                            ),
                        )))
                    }
                    "get" => {
                        if arguments.len() != 2 {
                            return fail(line, "C1", "`get` takes 2 arguments");
                        }
                        let Some(Type::Map(k, v)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`get` requires a map");
                        };
                        let map_ref = Type::Ref(
                            BorrowMode::Shared,
                            Box::new(Type::Map(k.clone(), v.clone())),
                        );
                        let k_ref = Type::Ref(BorrowMode::Shared, k);
                        let m = self.check_arg_into(
                            &arguments[0],
                            &map_ref,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        let key =
                            self.check_arg_into(&arguments[1], &k_ref, selection, ctx, out, line)?;
                        Ok(Some((
                            "get".to_string(),
                            vec![m, key],
                            two_alts(
                                (
                                    "found",
                                    vec![p_orig("value", Type::Ref(BorrowMode::Shared, v), "map")],
                                ),
                                ("missing", Vec::new()),
                            ),
                        )))
                    }
                    "insert" => {
                        if arguments.len() != 3 {
                            return fail(line, "C1", "`insert` takes 3 arguments");
                        }
                        let Some(Type::Map(k, v)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`insert` requires a map place");
                        };
                        let map_ref = Type::Ref(
                            BorrowMode::Exclusive,
                            Box::new(Type::Map(k.clone(), v.clone())),
                        );
                        let m = self.check_arg_into(
                            &arguments[0],
                            &map_ref,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        let key =
                            self.check_arg_into(&arguments[1], &k, selection, ctx, out, line)?;
                        let val =
                            self.check_arg_into(&arguments[2], &v, selection, ctx, out, line)?;
                        Ok(Some((
                            "insert".to_string(),
                            vec![m, key, val],
                            two_alts(
                                ("inserted", Vec::new()),
                                ("replaced", vec![p("previous", *v)]),
                            ),
                        )))
                    }
                    "remove" => {
                        if arguments.len() != 2 {
                            return fail(line, "C1", "`remove` takes 2 arguments");
                        }
                        let Some(Type::Map(k, v)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`remove` requires a map place");
                        };
                        let map_ref = Type::Ref(
                            BorrowMode::Exclusive,
                            Box::new(Type::Map(k.clone(), v.clone())),
                        );
                        let k_ref = Type::Ref(BorrowMode::Shared, k);
                        let m = self.check_arg_into(
                            &arguments[0],
                            &map_ref,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        let key =
                            self.check_arg_into(&arguments[1], &k_ref, selection, ctx, out, line)?;
                        Ok(Some((
                            "remove".to_string(),
                            vec![m, key],
                            two_alts(
                                ("removed", vec![p("previous", *v)]),
                                ("missing", Vec::new()),
                            ),
                        )))
                    }
                    "as_text" => {
                        if arguments.len() != 1 {
                            return fail(line, "C1", "`as_text` takes 1 argument");
                        }
                        let lent = Type::Ref(
                            BorrowMode::Shared,
                            Box::new(Type::Vector(Box::new(Type::Int(IntType::U8)))),
                        );
                        let bytes =
                            self.check_arg_into(&arguments[0], &lent, selection, ctx, out, line)?;
                        Ok(Some((
                            "as_text".to_string(),
                            vec![bytes],
                            two_alts(
                                (
                                    "text",
                                    vec![p_orig(
                                        "value",
                                        Type::Ref(BorrowMode::Shared, Box::new(Type::String)),
                                        "bytes",
                                    )],
                                ),
                                ("invalid", vec![p("at", Type::Int(IntType::Usize))]),
                            ),
                        )))
                    }
                    "entry_at" => {
                        if arguments.len() != 2 {
                            return fail(line, "C1", "`entry_at` takes 2 arguments");
                        }
                        let Some(Type::Map(k, v)) = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        else {
                            return fail(line, "C1", "`entry_at` requires a map");
                        };
                        let map_ref = Type::Ref(
                            BorrowMode::Shared,
                            Box::new(Type::Map(k.clone(), v.clone())),
                        );
                        let m = self.check_arg_into(
                            &arguments[0],
                            &map_ref,
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        let pos = self.check_arg_into(
                            &arguments[1],
                            &Type::Int(IntType::Usize),
                            selection,
                            ctx,
                            out,
                            line,
                        )?;
                        Ok(Some((
                            "entry_at".to_string(),
                            vec![m, pos],
                            two_alts(
                                (
                                    "item",
                                    vec![
                                        p_orig("key", Type::Ref(BorrowMode::Shared, k), "map"),
                                        p_orig("value", Type::Ref(BorrowMode::Shared, v), "map"),
                                        p("next", Type::Int(IntType::Usize)),
                                    ],
                                ),
                                ("finished", Vec::new()),
                            ),
                        )))
                    }
                    "checked_add" | "checked_sub" | "checked_mul" | "checked_div" => {
                        if arguments.len() != 2 {
                            return fail(line, "C1", format!("`{operation}` takes 2 arguments"));
                        }
                        // [C1]: one integer type for both operands, as for
                        // an arithmetic operator; `u32` for literals alone.
                        let left = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone());
                        let right = self
                            .expr_type(&arguments[1], &ctx.scopes)
                            .map(|t| t.deref_type().clone());
                        let ty = match (left, right) {
                            (Some(a), Some(b)) if a != b => {
                                return fail(
                                    line,
                                    "C1",
                                    format!(
                                        "the operands of `{operation}` have the types {a} and {b}"
                                    ),
                                );
                            }
                            (Some(a), _) | (_, Some(a)) => a,
                            (None, None) => Type::Int(IntType::U32),
                        };
                        if !matches!(ty, Type::Int(_)) {
                            return fail(
                                line,
                                "C1",
                                format!(
                                    "`{operation}` takes integers, and its operands have the type {ty}"
                                ),
                            );
                        }
                        let a =
                            self.check_arg_into(&arguments[0], &ty, selection, ctx, out, line)?;
                        let b =
                            self.check_arg_into(&arguments[1], &ty, selection, ctx, out, line)?;
                        let fits = match operation.as_str() {
                            "checked_add" => "sum",
                            "checked_sub" => "difference",
                            "checked_mul" => "product",
                            _ => "quotient",
                        };
                        Ok(Some((
                            operation.clone(),
                            vec![a, b],
                            two_alts((fits, vec![p("value", ty)]), ("overflow", Vec::new())),
                        )))
                    }
                    "total_order" => {
                        // Section 6.6 of the core: two floats of one type,
                        // `f64` for literals alone.
                        if arguments.len() != 2 {
                            return fail(line, "C1", "`total_order` takes 2 arguments");
                        }
                        let left = self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone());
                        let right = self
                            .expr_type(&arguments[1], &ctx.scopes)
                            .map(|t| t.deref_type().clone());
                        let ty = match (left, right) {
                            (Some(a), Some(b)) if a != b => {
                                return fail(
                                    line,
                                    "C1",
                                    format!(
                                        "the operands of `total_order` have the types {a} and {b}"
                                    ),
                                );
                            }
                            (Some(a), _) | (_, Some(a)) => a,
                            (None, None) => Type::Float(FloatType::F64),
                        };
                        if !matches!(ty, Type::Float(_)) {
                            return fail(
                                line,
                                "C1",
                                format!(
                                    "`total_order` takes floats, and its operands have the type {ty}"
                                ),
                            );
                        }
                        let a =
                            self.check_arg_into(&arguments[0], &ty, selection, ctx, out, line)?;
                        let b =
                            self.check_arg_into(&arguments[1], &ty, selection, ctx, out, line)?;
                        let alternatives: Vec<Alternative> = ["before", "equal", "after"]
                            .into_iter()
                            .map(|name| Alternative {
                                name: name.to_string(),
                                fields: Vec::new(),
                                condition: None,
                            })
                            .collect();
                        let own_alternatives =
                            alternatives.iter().map(|alt| alt.name.clone()).collect();
                        Ok(Some((
                            operation.clone(),
                            vec![a, b],
                            ResolvedContract {
                                alternatives,
                                groups: Vec::new(),
                                own_alternatives,
                            },
                        )))
                    }
                    name if let Some(target) = IntType::from_name(name) => {
                        // Section 6.6 of the core: a float becomes an integer
                        // only by this decision; a conversion between
                        // integer types is an expression ([E-Convert]).
                        if arguments.len() != 1 {
                            return fail(line, "C1", format!("`{name}` takes 1 argument"));
                        }
                        let ty = match self
                            .expr_type(&arguments[0], &ctx.scopes)
                            .map(|t| t.deref_type().clone())
                        {
                            Some(ty @ Type::Float(_)) => ty,
                            None if resolve::float_literal(&arguments[0]) => {
                                Type::Float(FloatType::F64)
                            }
                            _ => {
                                return fail(
                                    line,
                                    "C1",
                                    format!(
                                        "only a float is decided into `{name}`; a conversion between integer types is an expression"
                                    ),
                                );
                            }
                        };
                        let x =
                            self.check_arg_into(&arguments[0], &ty, selection, ctx, out, line)?;
                        Ok(Some((
                            operation.clone(),
                            vec![x],
                            two_alts(
                                ("truncated", vec![p("value", Type::Int(target))]),
                                ("outside", Vec::new()),
                            ),
                        )))
                    }
                    _ => Ok(None),
                }
            }
        }
    }

    fn elaborate_control(&mut self, control: &SurfaceControl) -> Result<Control, Error> {
        let is_auto = matches!(control.contract, SurfaceContract::Auto);
        if is_auto {
            if control.public {
                return fail(
                    control.line,
                    "G3",
                    "`■ auto` is not allowed on a `pub` control",
                );
            }
            if control.external {
                return fail(
                    control.line,
                    "G3",
                    "`■ auto` is not allowed on an `extern` control",
                );
            }
        } else if !self.contracts.contains_key(&control.name) {
            let SurfaceContract::Entries(entries) = &control.contract else {
                unreachable!();
            };
            let resolved = self.resolve_written_contract(entries, control.line)?;
            self.contracts.insert(control.name.clone(), resolved);
        }

        if control.external {
            let contract = self.contracts[&control.name].alternatives.clone();
            return Ok(Control {
                name: control.name.clone(),
                public: control.public,
                external: true,
                is_async: control.is_async,
                contingent: control.contingent,
                faults: control.faults,
                parameters: control.parameters.clone(),
                precondition: control.precondition.clone(),
                contract,
                uses: control.uses.clone(),
                body: Vec::new(),
                line: control.line,
            });
        }

        let mut root_scope = BodyScope {
            sites: Vec::new(),
            paths: Vec::new(),
            suppressed_defaults: HashSet::new(),
            vars: HashMap::new(),
            captured_contracts: HashMap::new(),
            var_origins: HashMap::new(),
            loop_params: HashMap::new(),
        };
        for param in &control.parameters {
            root_scope.vars.insert(param.name.clone(), param.ty.clone());
            if self.is_borrow_or_view(&param.ty) {
                root_scope
                    .var_origins
                    .insert(param.name.clone(), vec![param.name.clone()]);
            }
        }

        let mut ctx = ControlElab {
            source_names: Rc::clone(&self.source_names),
            control_name: control.name.clone(),
            is_auto,
            used_core_sites: HashSet::new(),
            explicit_sites: HashSet::new(),
            all_declared_sites: HashSet::new(),
            all_declared_paths: HashSet::new(),
            next_hidden: 0,
            scopes: vec![root_scope],
            auto_exits: Vec::new(),
            auto_groups: Vec::new(),
            declared_routes: Vec::new(),
            used_unqualified_paths: HashSet::new(),
        };
        collect_declared_paths(
            &control.body,
            &mut ctx.all_declared_sites,
            &mut ctx.all_declared_paths,
        );

        let statements = self.elaborate_items(&control.body, &mut ctx)?;

        // [U17]: Warn when an arm introduces a route `→ name` and no later
        // label in the body mentions `name`.
        let mut warned_routes = HashSet::new();
        for (route_line, route_name) in &ctx.declared_routes {
            if !ctx.used_unqualified_paths.contains(route_name)
                && warned_routes.insert((*route_line, route_name.clone()))
            {
                self.warnings.push(Warning {
                    control: control.name.clone(),
                    line: *route_line,
                    clause: "U17",
                    message: format!(
                        "the route `{route_name}` is never mentioned in a later label mask"
                    ),
                });
            }
        }

        if is_auto {
            let inferred =
                self.build_auto_contract(control.line, &ctx.auto_exits, &ctx.auto_groups)?;
            self.contracts.insert(control.name.clone(), inferred);
        }

        let contract = self.contracts[&control.name].alternatives.clone();
        Ok(Control {
            name: control.name.clone(),
            public: control.public,
            external: false,
            is_async: control.is_async,
            contingent: control.contingent,
            faults: control.faults,
            parameters: control.parameters.clone(),
            precondition: control.precondition.clone(),
            contract,
            uses: control.uses.clone(),
            body: statements,
            line: control.line,
        })
    }

    fn elaborate_boundary(
        &mut self,
        boundary: &SurfaceBoundaryDecl,
    ) -> Result<BoundaryDecl, Error> {
        let mut body_scope = BodyScope {
            sites: Vec::new(),
            paths: Vec::new(),
            suppressed_defaults: HashSet::new(),
            vars: HashMap::new(),
            captured_contracts: HashMap::new(),
            var_origins: HashMap::new(),
            loop_params: HashMap::new(),
        };
        for param in &boundary.parameters {
            body_scope.vars.insert(param.name.clone(), param.ty.clone());
        }
        let mut body_ctx = ControlElab {
            source_names: Rc::clone(&self.source_names),
            control_name: boundary.name.clone(),
            is_auto: false,
            used_core_sites: HashSet::new(),
            explicit_sites: HashSet::new(),
            all_declared_sites: HashSet::new(),
            all_declared_paths: HashSet::new(),
            next_hidden: 0,
            scopes: vec![body_scope],
            auto_exits: Vec::new(),
            auto_groups: Vec::new(),
            declared_routes: Vec::new(),
            used_unqualified_paths: HashSet::new(),
        };
        collect_declared_paths(
            &boundary.body,
            &mut body_ctx.all_declared_sites,
            &mut body_ctx.all_declared_paths,
        );
        let body = self.elaborate_items(&boundary.body, &mut body_ctx)?;

        let mut cont_scope = BodyScope {
            sites: Vec::new(),
            paths: Vec::new(),
            suppressed_defaults: HashSet::new(),
            vars: HashMap::new(),
            captured_contracts: HashMap::new(),
            var_origins: HashMap::new(),
            loop_params: HashMap::new(),
        };
        for retained in &boundary.retains {
            if let Some(param) = boundary.parameters.iter().find(|p| &p.name == retained) {
                cont_scope.vars.insert(param.name.clone(), param.ty.clone());
            }
        }
        cont_scope
            .vars
            .insert(boundary.message.name.clone(), boundary.message.ty.clone());
        let mut cont_ctx = ControlElab {
            source_names: Rc::clone(&self.source_names),
            control_name: format!("{}.contingency", boundary.name),
            is_auto: false,
            used_core_sites: HashSet::new(),
            explicit_sites: HashSet::new(),
            all_declared_sites: HashSet::new(),
            all_declared_paths: HashSet::new(),
            next_hidden: 0,
            scopes: vec![cont_scope],
            auto_exits: Vec::new(),
            auto_groups: Vec::new(),
            declared_routes: Vec::new(),
            used_unqualified_paths: HashSet::new(),
        };
        collect_declared_paths(
            &boundary.contingency,
            &mut cont_ctx.all_declared_sites,
            &mut cont_ctx.all_declared_paths,
        );
        let contingency = self.elaborate_items(&boundary.contingency, &mut cont_ctx)?;

        Ok(BoundaryDecl {
            is_async: boundary.is_async,
            name: boundary.name.clone(),
            parameters: boundary.parameters.clone(),
            mutable: boundary.mutable.clone(),
            retains: boundary.retains.clone(),
            body,
            message: boundary.message.name.clone(),
            contingency,
            line: boundary.line,
        })
    }

    fn build_auto_contract(
        &self,
        line: u32,
        exits: &[AutoExit],
        groups: &[String],
    ) -> Result<ResolvedContract, Error> {
        if exits.is_empty() {
            return fail(
                line,
                "G3",
                "a control with `■ auto` must have at least one exit",
            );
        }
        let mut order: Vec<String> = Vec::new();
        let mut by_alt: HashMap<String, Vec<&AutoExit>> = HashMap::new();
        for exit in exits {
            if !by_alt.contains_key(&exit.alternative) {
                order.push(exit.alternative.clone());
            }
            by_alt
                .entry(exit.alternative.clone())
                .or_default()
                .push(exit);
        }

        let mut alternatives = Vec::new();
        for alt_name in &order {
            let group = &by_alt[alt_name];
            let arity = group[0].field_types.len();
            for item in group.iter().skip(1) {
                if item.field_types.len() != arity {
                    return fail(
                        item.line,
                        "G3",
                        format!("exits for `{alt_name}` differ in payload field count"),
                    );
                }
            }
            let mut fields = Vec::new();
            for field_idx in 0..arity {
                let mut decided: Option<Type> = None;
                for item in group {
                    match (&decided, &item.field_types[field_idx]) {
                        (Some(a), AutoField::Typed(b)) if a != b => {
                            return fail(
                                item.line,
                                "G3",
                                format!(
                                    "exits for `{alt_name}` differ in payload type: {a} and {b}"
                                ),
                            );
                        }
                        (None, AutoField::Typed(b)) => decided = Some(b.clone()),
                        _ => {}
                    }
                }
                let ty = match decided {
                    Some(ty) => ty,
                    None if group.iter().all(|item| {
                        matches!(item.field_types[field_idx], AutoField::Literal(_))
                    }) =>
                    {
                        Type::Int(IntType::U32)
                    }
                    None if group.iter().all(|item| {
                        matches!(item.field_types[field_idx], AutoField::FloatLiteral)
                    }) =>
                    {
                        Type::Float(FloatType::F64)
                    }
                    None => {
                        return fail(
                            group[0].line,
                            "G3",
                            format!(
                                "cannot infer payload field {} of `{alt_name}`",
                                field_idx + 1
                            ),
                        );
                    }
                };
                for item in group {
                    if matches!(item.field_types[field_idx], AutoField::FloatLiteral)
                        && !matches!(ty, Type::Float(_))
                    {
                        return fail(
                            item.line,
                            "G3",
                            format!(
                                "a float literal does not fit the inferred payload type `{ty}`"
                            ),
                        );
                    }
                    if let AutoField::Literal(n) = &item.field_types[field_idx] {
                        let fits = matches!(&ty, Type::Int(t) if {
                            let (min, max) = t.literal_bounds();
                            &min <= n && n <= &max
                        });
                        if !fits {
                            return fail(
                                item.line,
                                "G3",
                                format!(
                                    "integer literal {n} does not fit the inferred payload type `{ty}`"
                                ),
                            );
                        }
                    }
                }
                let name = group[0]
                    .field_names
                    .get(field_idx)
                    .cloned()
                    .unwrap_or_else(|| format!("v{field_idx}"));
                let mut origins = Vec::new();
                if self.is_borrow_or_view(&ty) {
                    for item in group {
                        if let Some(item_origins) = item.field_origins.get(field_idx) {
                            for o in item_origins {
                                if !origins.contains(o) {
                                    origins.push(o.clone());
                                }
                            }
                        }
                    }
                }
                fields.push(Parameter { name, ty, origins });
            }
            alternatives.push(Alternative {
                name: alt_name.clone(),
                fields,
                condition: None,
            });
        }

        let mut kept_groups = Vec::new();
        for group_name in groups {
            if let Some(group_alts) = self.outcomes.get(group_name)
                && group_alts
                    .iter()
                    .all(|ga| alternatives.iter().any(|a| a.name == ga.name))
                && !kept_groups.contains(group_name)
            {
                kept_groups.push(group_name.clone());
            }
        }
        let own_alternatives = order
            .into_iter()
            .filter(|alt_name| {
                !kept_groups
                    .iter()
                    .any(|g| self.outcomes[g].iter().any(|ga| &ga.name == alt_name))
            })
            .collect();

        Ok(ResolvedContract {
            alternatives,
            groups: kept_groups,
            own_alternatives,
        })
    }

    /// [G3] An unnamed arm still forwards its fields. Give its hidden
    /// binders the same origins as an explicit pattern, in the caller's
    /// names. An inferred origin of an item is the parameter itself [T4].
    fn bind_origins(
        &self,
        ctx: &mut ControlElab,
        name: &str,
        field: &Parameter,
        operation: &str,
        arguments: &[Expr],
    ) {
        let mut origins = Vec::new();
        for origin in &field.origins {
            let parameter = origin.strip_suffix(".*").unwrap_or(origin);
            let position = if let Some(decl) = self.controls.get(operation) {
                decl.parameters.iter().position(|p| p.name == parameter)
            } else {
                // A borrowed variant field or a built-in names its receiver.
                match (operation, parameter) {
                    (_, "_self") | ("get" | "entry_at", "map") | ("as_text", "bytes") => Some(0),
                    _ => None,
                }
            };
            if let Some(argument) = position.and_then(|i| arguments.get(i)) {
                for value in self.expr_origins(argument, &ctx.scopes) {
                    if !origins.contains(&value) {
                        origins.push(value);
                    }
                }
            }
        }
        if !origins.is_empty() {
            ctx.current_scope_mut()
                .var_origins
                .insert(name.to_string(), origins);
        }
    }

    fn record_exit(
        &self,
        ctx: &mut ControlElab,
        line: u32,
        alternative: &str,
        payload: &[Expr],
        field_names: Option<Vec<String>>,
        field_types: Option<Vec<Option<Type>>>,
    ) -> Result<(), Error> {
        let types = match field_types {
            Some(types) => types,
            None => payload
                .iter()
                .map(|e| self.expr_type(e, &ctx.scopes))
                .collect(),
        };
        let names =
            field_names.unwrap_or_else(|| (0..types.len()).map(|idx| format!("v{idx}")).collect());
        if ctx.is_auto {
            let field_origins: Vec<Vec<String>> = payload
                .iter()
                .map(|e| self.expr_origins(e, &ctx.scopes))
                .collect();
            ctx.auto_exits.push(AutoExit {
                line,
                alternative: alternative.to_string(),
                field_names: names,
                field_types: types
                    .into_iter()
                    .zip(payload)
                    .map(|(ty, expr)| AutoField::from_exit(ty, expr))
                    .collect(),
                field_origins,
            });
            return Ok(());
        }
        let caller = &self.contracts[&ctx.control_name];
        let Some(entry) = caller.alternatives.iter().find(|a| a.name == alternative) else {
            return fail(
                line,
                "U15",
                format!(
                    "`{alternative}` is not an alternative of `{}`",
                    ctx.control_name
                ),
            );
        };
        if entry.fields.len() != types.len() {
            return fail(
                line,
                "U15",
                format!(
                    "`{alternative}` takes {} payload values, and {} are given",
                    entry.fields.len(),
                    types.len()
                ),
            );
        }
        Ok(())
    }

    fn elaborate_items(
        &mut self,
        items: &[SurfaceItem],
        ctx: &mut ControlElab,
    ) -> Result<Vec<Statement>, Error> {
        let mut out = Vec::new();
        for item in items {
            match item {
                SurfaceItem::Blank | SurfaceItem::Comment(_) => {}
                SurfaceItem::Stmt(stmt) => {
                    self.elaborate_stmt(stmt, &Selector::Top, ctx, &mut out)?;
                }
                SurfaceItem::Label { mask, body, .. } => {
                    let selector = self.elaborate_mask(mask, ctx)?;
                    for stmt in body {
                        self.elaborate_stmt(stmt, &selector, ctx, &mut out)?;
                    }
                }
            }
        }
        Ok(out)
    }

    fn elaborate_mask(&mut self, mask: &Mask, ctx: &mut ControlElab) -> Result<Selector, Error> {
        match mask {
            Mask::And(left, right) => Ok(Selector::And(
                Box::new(self.elaborate_mask(left, ctx)?),
                Box::new(self.elaborate_mask(right, ctx)?),
            )),
            Mask::Or(left, right) => Ok(Selector::Or(
                Box::new(self.elaborate_mask(left, ctx)?),
                Box::new(self.elaborate_mask(right, ctx)?),
            )),
            Mask::Not { site, name, line } => {
                let resolved = self.resolve_path(site.as_deref(), name, *line, ctx)?;
                // [U5] / [U18]: Warn when `¬` is applied to a path of a decision
                // that has only one other continuing path, and suggest that path.
                if let Some(other_path) =
                    self.single_other_continuing_path(site.as_deref(), name, &resolved, ctx)
                {
                    self.warnings.push(Warning {
                        control: ctx.control_name.clone(),
                        line: *line,
                        clause: "U5",
                        message: format!(
                            "`¬{}` on a two-path decision can be written directly as `{other_path}`",
                            match site {
                                Some(s) => format!("{s}.{name}"),
                                None => name.clone(),
                            }
                        ),
                    });
                }
                Ok(Selector::Not(Box::new(resolved)))
            }
            Mask::Path { site, name, line } => self.resolve_path(site.as_deref(), name, *line, ctx),
        }
    }

    fn single_other_continuing_path(
        &self,
        site: Option<&str>,
        negated_name: &str,
        resolved: &Selector,
        ctx: &ControlElab,
    ) -> Option<String> {
        let Selector::Atom(core_site, negated_alt) = resolved else {
            return None;
        };
        // Find all continuing paths in scope for `core_site` whose alternative != `negated_alt`.
        let mut other_paths: Vec<&PathEntry> = ctx
            .scopes
            .iter()
            .flat_map(|scope| &scope.paths)
            .filter(|entry| &entry.core_site == core_site && &entry.alternative != negated_alt)
            .collect();
        other_paths.dedup_by(|a, b| a.path_name == b.path_name && a.alternative == b.alternative);
        if other_paths.len() != 1 {
            return None;
        }
        let other = other_paths[0];
        if other.path_name == negated_name {
            return None;
        }
        if let Some(site_name) = site
            && !other.is_route
        {
            return Some(format!("{site_name}.{}", other.path_name));
        }
        Some(other.path_name.clone())
    }

    fn resolve_path(
        &self,
        site: Option<&str>,
        name: &str,
        line: u32,
        ctx: &mut ControlElab,
    ) -> Result<Selector, Error> {
        if let Some(site_name) = site {
            let matching_sites: Vec<&SiteRecord> = ctx
                .scopes
                .iter()
                .flat_map(|scope| &scope.sites)
                .filter(|record| record.surface_name == site_name)
                .collect();
            if matching_sites.is_empty() {
                if ctx
                    .all_declared_sites
                    .iter()
                    .any(|declared| self.site_base(declared) == site_name)
                {
                    return fail(
                        line,
                        "U4",
                        format!("the site `{site_name}` does not precede this label"),
                    );
                }
                return fail(
                    line,
                    "U3",
                    format!("no site `{site_name}` is in scope here"),
                );
            }
            if matching_sites.len() > 1 {
                return fail(
                    line,
                    "U1",
                    format!(
                        "two decisions in scope are named `{site_name}`; give each an explicit site name `name : Δ`"
                    ),
                );
            }
            let record = matching_sites[0];
            if !record.alternatives.iter().any(|alt| alt == name) {
                return fail(
                    line,
                    "U3",
                    format!("the site `{site_name}` has no alternative `{name}`"),
                );
            }
            return Ok(Selector::Atom(record.core_name.clone(), name.to_string()));
        }

        let entries: Vec<&PathEntry> = ctx
            .scopes
            .iter()
            .flat_map(|scope| &scope.paths)
            .filter(|entry| entry.path_name == name)
            .collect();
        if entries.is_empty() {
            let was_suppressed = ctx
                .scopes
                .iter()
                .any(|scope| scope.suppressed_defaults.contains(name));
            if was_suppressed {
                return fail(
                    line,
                    "U2",
                    format!(
                        "`{name}` was renamed by a route or ended in a terminator or block, so it is not a path name"
                    ),
                );
            }
            if ctx.all_declared_paths.contains(name) {
                return fail(
                    line,
                    "U4",
                    format!("the path `{name}` does not precede this label"),
                );
            }
            return fail(line, "U3", format!("`{name}` is not a path name here"));
        }
        let default_count = entries.iter().filter(|e| !e.is_route).count();
        if entries.len() > 1 && default_count > 1 {
            return fail(
                line,
                "U3",
                format!(
                    "`{name}` is the default name of more than one arm; qualify it as `site.{name}`"
                ),
            );
        }
        let mut iter = entries
            .into_iter()
            .map(|e| Selector::Atom(e.core_site.clone(), e.alternative.clone()));
        let first = iter.next().expect("at least one entry");
        ctx.used_unqualified_paths.insert(name.to_string());
        Ok(iter.fold(first, |acc, atom| {
            Selector::Or(Box::new(acc), Box::new(atom))
        }))
    }

    /// Whether `ω(ā)` in `x := ω(ā)` is an operation, which the bind
    /// decides, and not an expression ([U6]).
    fn is_operation(&self, operation: &str, arguments: &[Expr], scopes: &[BodyScope]) -> bool {
        // [U27] The same parameter that gives defined_signature its
        // contract decides whether this is an operation at all.
        if let Some(callable) = Self::callable_parameter(operation, scopes) {
            return matches!(callable.result, CallableResult::Control(_));
        }
        // A control of the file or of the host comes before a built-in
        // expression of its name, whichever that is.
        if self.controls.contains_key(operation) {
            return true;
        }
        if self.functions.contains_key(operation)
            || matches!(operation, "trim" | "is_scalar_boundary")
        {
            return false;
        }
        if arguments.len() == 1
            && matches!(
                Type::from_name(operation),
                Some(Type::Int(_) | Type::Float(_))
            )
        {
            return false;
        }
        modules::BUILTIN_OPERATIONS.contains(&operation) || operation == "total_order"
    }

    /// [U6] A control supplying the whole value has one alternative with
    /// one field. Bind the field directly or assign it under that arm.
    #[allow(clippy::too_many_arguments)]
    fn elaborate_short_call(
        &mut self,
        line: u32,
        slot: ValueSlot,
        operation: &str,
        arguments: &[Expr],
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let (core_operation, checked, contract) = if let Some((param_types, contract)) =
            self.defined_signature(operation, arguments, &ctx.scopes, line)?
        {
            let checked =
                self.check_args_against_into(arguments, &param_types, selection, ctx, out, line)?;
            (operation.to_string(), checked, contract)
        } else if let Some(resolved) = self.resolve_builtin_call(
            &SurfaceCall::Direct {
                mode: CallMode::Sync,
                operation: operation.to_string(),
                arguments: arguments.to_vec(),
            },
            selection,
            ctx,
            out,
            line,
        )? {
            resolved
        } else {
            return fail(line, "C1", format!("`{operation}` is not a control"));
        };
        let description = || match &slot {
            ValueSlot::Bind { name, .. } => format!("`{name} := {operation}(…)` binds"),
            ValueSlot::Assign(name) => format!("`{name} ← {operation}(…)` assigns"),
            ValueSlot::AssignPlace(place) => {
                format!("`{} ← {operation}(…)` assigns", format_place_inline(place))
            }
        };
        let [alternative] = contract.alternatives.as_slice() else {
            return fail(
                line,
                "U6",
                format!(
                    "{} the one field of the one alternative of an operation that has exactly that, and `{operation}` has {} alternatives; decide it with `Δ`",
                    description(),
                    contract.alternatives.len()
                ),
            );
        };
        let [field] = alternative.fields.as_slice() else {
            return fail(
                line,
                "U6",
                format!(
                    "{} the one field of the one alternative of an operation that has exactly that, and `{}` of `{operation}` has {} fields; decide it with `Δ`",
                    description(),
                    alternative.name,
                    alternative.fields.len()
                ),
            );
        };
        let (pattern, body) = match slot {
            ValueSlot::Bind { mutable, name, ty } => (Pattern { mutable, name, ty }, Vec::new()),
            slot => {
                // The caller supplies no name for this field. Transfer it
                // once, using the same assignment checks as in [U26].
                let name = ctx.fresh_hidden_var();
                let mut value = Expr::Name(name.clone());
                if self.holds_obligation(&field.ty) {
                    value = Expr::Move(Box::new(value));
                }
                (
                    Pattern {
                        mutable: false,
                        name,
                        ty: None,
                    },
                    vec![slot.statement(line, value)],
                )
            }
        };
        let arm = SurfaceArm {
            line,
            written_head: None,
            written: None,
            is_group: false,
            name: alternative.name.clone(),
            patterns: Some(vec![pattern]),
            // No path name: the history goes on, as after a call statement.
            target: ArmTarget::Block(body),
        };
        let core_operation = core_operation.as_str();
        self.elaborate_resolved_decision(
            line,
            None,
            false,
            CallMode::Sync,
            core_operation,
            core_operation,
            &checked,
            &contract,
            &[arm],
            selection,
            ctx,
            out,
        )
    }

    /// The binds that the arms of a decision giving a value to `name` make
    /// ([U26]) give it one type, as the core asks of every binder ([W4]):
    /// an arm that gives only literals takes the type of the other arms,
    /// as a field of an inferred contract does ([G3]).
    fn type_value_binds(
        &self,
        line: u32,
        name: &str,
        start: usize,
        ctx: &mut ControlElab,
        out: &mut [Statement],
    ) -> Result<(), Error> {
        fn literal_only(expr: &Expr) -> bool {
            match expr {
                Expr::Integer(_) | Expr::Float(_) => true,
                Expr::Unary(Unary::Negate, inner) => literal_only(inner),
                Expr::Binary(operator, left, right) if operator.level() > 3 => {
                    literal_only(left) && literal_only(right)
                }
                Expr::Cond(_, _, chosen, other) => literal_only(chosen) && literal_only(other),
                _ => false,
            }
        }
        let binds: Vec<usize> = (start..out.len())
            .filter(|&index| {
                matches!(&out[index].command, Command::Bind { name: bound, ty: None, .. } if bound == name)
            })
            .collect();
        let mut known: Option<Type> = None;
        for &index in &binds {
            let Command::Bind { value, .. } = &out[index].command else {
                unreachable!()
            };
            if literal_only(value) {
                continue;
            }
            let Some(ty) = self.expr_type(value, &ctx.scopes) else {
                continue;
            };
            let ty = if matches!(value, Expr::Borrow(_, _)) {
                ty
            } else {
                ty.deref_type().clone()
            };
            match &known {
                None => known = Some(ty),
                Some(first) if *first != ty => {
                    return fail(
                        line,
                        "U26",
                        format!(
                            "the arms of the decision give `{name}` values of the types {} and {}",
                            format_surface_type(first),
                            format_surface_type(&ty)
                        ),
                    );
                }
                Some(_) => {}
            }
        }
        let literals: Vec<usize> = binds
            .iter()
            .copied()
            .filter(|&index| {
                matches!(&out[index].command, Command::Bind { value, .. } if literal_only(value))
            })
            .collect();
        if let Some(ty) = known {
            for index in literals {
                if let Command::Bind { ty: bound, .. } = &mut out[index].command {
                    *bound = Some(ty.clone());
                }
            }
            ctx.current_scope_mut().vars.insert(name.to_string(), ty);
        } else {
            let floats = literals
                .iter()
                .filter(|&&index| {
                    matches!(&out[index].command, Command::Bind { value, .. } if resolve::float_literal(value))
                })
                .count();
            if floats != 0 && floats != literals.len() {
                return fail(
                    line,
                    "U26",
                    format!(
                        "the arms of the decision give `{name}` only literals, of integers and of floats; write its type"
                    ),
                );
            }
        }
        Ok(())
    }

    fn elaborate_stmt(
        &mut self,
        stmt: &SurfaceStmt,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        match stmt {
            SurfaceStmt::Written { stmt, .. } => {
                return self.elaborate_stmt(stmt, selection, ctx, out);
            }
            SurfaceStmt::Blank | SurfaceStmt::Comment(_) => {}
            SurfaceStmt::Bind {
                line,
                mutable,
                name,
                ty,
                value: Expr::Call(operation, arguments),
            } if self.is_operation(operation, arguments, &ctx.scopes) => {
                self.elaborate_short_call(
                    *line,
                    ValueSlot::Bind {
                        mutable: *mutable,
                        name: name.clone(),
                        ty: ty.clone(),
                    },
                    operation,
                    arguments,
                    selection,
                    ctx,
                    out,
                )?;
            }
            SurfaceStmt::Assign {
                line,
                name,
                value: Expr::Call(operation, arguments),
            } if self.is_operation(operation, arguments, &ctx.scopes) => {
                self.elaborate_short_call(
                    *line,
                    ValueSlot::Assign(name.clone()),
                    operation,
                    arguments,
                    selection,
                    ctx,
                    out,
                )?;
            }
            SurfaceStmt::AssignPlace {
                line,
                target,
                value: Expr::Call(operation, arguments),
            } if self.is_operation(operation, arguments, &ctx.scopes) => {
                self.elaborate_short_call(
                    *line,
                    ValueSlot::AssignPlace(target.clone()),
                    operation,
                    arguments,
                    selection,
                    ctx,
                    out,
                )?;
            }
            SurfaceStmt::Decide {
                line,
                gives: Some(slot),
                ..
            } => {
                // [U26]: the decision, then one guarded bind or assignment
                // for each arm that gives a value.
                let mut lowered = stmt.clone();
                let SurfaceStmt::Decide { arms, gives, .. } = &mut lowered else {
                    unreachable!()
                };
                *gives = None;
                for arm in arms {
                    if let ArmTarget::Value(value) = &arm.target {
                        // [U26]: the value of an arm is one expression, and
                        // the call of an operation is none.
                        if let Expr::Call(operation, arguments) = value
                            && self.is_operation(operation, arguments, &ctx.scopes)
                        {
                            return fail(
                                arm.line,
                                "U26",
                                format!(
                                    "the value of an arm is one expression, and `{operation}(…)` is an operation; decide it with paths"
                                ),
                            );
                        }
                        arm.target =
                            ArmTarget::Block(vec![slot.statement(arm.line, value.clone())]);
                    }
                }
                let start = out.len();
                self.elaborate_stmt(&lowered, selection, ctx, out)?;
                if let ValueSlot::Bind { name, ty: None, .. } = slot {
                    self.type_value_binds(*line, name, start, ctx, out)?;
                }
            }
            SurfaceStmt::Bind {
                line,
                mutable,
                name,
                ty,
                value,
            } => {
                let value_with_prod = match (value, ty) {
                    (Expr::TasksEmpty(prod), Some(Type::TasksNamed(f))) if prod.is_empty() => {
                        Expr::TasksEmpty(f.clone())
                    }
                    (Expr::TasksEmpty(prod), _) if prod.is_empty() => {
                        return fail(
                            *line,
                            "U19",
                            "`tasks()` requires a `: tasks<f>` type annotation",
                        );
                    }
                    _ => value.clone(),
                };
                let checked_value = if let Some(declared_ty) = ty {
                    self.check_arg_into(&value_with_prod, declared_ty, selection, ctx, out, *line)?
                } else {
                    self.check_untyped_value_into(&value_with_prod, selection, ctx, out, *line)?
                };
                let written_or_constructed = match ty {
                    Some(written) => Some(written.clone()),
                    None => self.inferred_value_type(&checked_value, &ctx.scopes)?,
                };
                let inferred = written_or_constructed
                    .or_else(|| {
                        self.expr_type(&checked_value, &ctx.scopes).map(|t| {
                            if matches!(checked_value, Expr::Borrow(_, _)) {
                                t
                            } else {
                                t.deref_type().clone()
                            }
                        })
                    })
                    .or_else(|| {
                        // [G3]: a float literal that nothing else types is
                        // an `f64`, as the core takes it ([E-Float]).
                        fn of_literals(value: &Expr) -> Option<Type> {
                            match value {
                                value if resolve::float_literal(value) => {
                                    Some(Type::Float(FloatType::F64))
                                }
                                Expr::Vector(items)
                                    if items.first().is_some_and(resolve::float_literal) =>
                                {
                                    Some(Type::Vector(Box::new(Type::Float(FloatType::F64))))
                                }
                                Expr::Integer(_)
                                | Expr::Unary(Unary::Negate, _)
                                | Expr::Binary(_, _, _) => Some(Type::Int(IntType::U32)),
                                Expr::Vector(items) if !items.is_empty() => {
                                    Some(Type::Vector(Box::new(Type::Int(IntType::U32))))
                                }
                                _ => None,
                            }
                        }
                        match &checked_value {
                            // A cell of literals is a cell of the type
                            // that they have where nothing types them.
                            Expr::Call(_, arguments)
                                if self.is_cell_form(&checked_value, "cell", &ctx.scopes) =>
                            {
                                of_literals(&arguments[0]).map(|ty| Type::Cell(Box::new(ty)))
                            }
                            value => of_literals(value),
                        }
                    });
                let origins = self.expr_origins(&checked_value, &ctx.scopes);
                if let Some(inferred) = inferred {
                    ctx.current_scope_mut().vars.insert(name.clone(), inferred);
                }
                if !origins.is_empty() {
                    ctx.current_scope_mut()
                        .var_origins
                        .insert(name.clone(), origins);
                }
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Bind {
                        mutable: *mutable,
                        name: name.clone(),
                        ty: ty.clone(),
                        value: checked_value,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Unpack {
                line,
                struct_name,
                names,
                value,
            } => {
                // The unpacking names the template. The value identifies the
                // instance whose obligations and field types apply [U11, U24].
                // Keep the written name for the resolver's independent check.
                let supplied = self
                    .constructed_type(value, &ctx.scopes)?
                    .or_else(|| self.expr_type(value, &ctx.scopes));
                let actual = match supplied {
                    Some(Type::Named(name))
                        if resolve::Instances::instance_of(
                            &*self.instances,
                            &name,
                            struct_name,
                        ) =>
                    {
                        name
                    }
                    _ => struct_name.clone(),
                };
                let checked_value = self.check_arg_into(
                    value,
                    &Type::Named(actual.clone()),
                    selection,
                    ctx,
                    out,
                    *line,
                )?;
                let val_origins = self.expr_origins(&checked_value, &ctx.scopes);
                if let Some(st) = self.structs.get(&actual).cloned() {
                    for (var_name, field) in names.iter().zip(&st.fields) {
                        ctx.current_scope_mut()
                            .vars
                            .insert(var_name.clone(), field.ty.clone());
                        if !val_origins.is_empty() && self.is_borrow_or_view(&field.ty) {
                            ctx.current_scope_mut()
                                .var_origins
                                .insert(var_name.clone(), val_origins.clone());
                        }
                    }
                }
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Unpack {
                        struct_name: struct_name.clone(),
                        names: names.clone(),
                        value: checked_value,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Capture {
                line,
                mutable,
                name,
                ty,
                call,
            } => {
                let (call_mode, op_name, core_args, contract) =
                    self.resolve_surface_call(call, selection, ctx, out, *line)?;
                let outcome_ty = ty
                    .clone()
                    .unwrap_or_else(|| Type::OutcomeNamed(op_name.clone()));
                ctx.current_scope_mut()
                    .vars
                    .insert(name.clone(), outcome_ty);
                ctx.current_scope_mut()
                    .captured_contracts
                    .insert(name.clone(), contract);
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Capture {
                        mutable: *mutable,
                        name: name.clone(),
                        ty: ty.clone(),
                        mode: call_mode,
                        operation: op_name,
                        arguments: core_args,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Assign { line, name, value } => {
                let checked_value = if let Some(var_ty) = ctx
                    .scopes
                    .iter()
                    .rev()
                    .find_map(|s| s.vars.get(name).cloned())
                {
                    self.check_arg_into(value, var_ty.deref_type(), selection, ctx, out, *line)?
                } else {
                    self.check_untyped_value_into(value, selection, ctx, out, *line)?
                };
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Assign {
                        name: name.clone(),
                        value: checked_value,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::AssignPlace {
                line,
                target,
                value,
            } => {
                let checked_value = if let Some(place_ty) = self.place_type(target, &ctx.scopes) {
                    self.check_arg_into(value, &place_ty, selection, ctx, out, *line)?
                } else {
                    self.check_untyped_value_into(value, selection, ctx, out, *line)?
                };
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::AssignPlace {
                        target: target.clone(),
                        value: checked_value,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Oblige { line, formula } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Oblige(formula.clone()),
                    line: *line,
                });
            }
            SurfaceStmt::Impossible { line } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Impossible,
                    line: *line,
                });
            }
            SurfaceStmt::Fault {
                line,
                message,
                assumed,
            } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Fault {
                        message: message.clone(),
                        assumed: *assumed,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Terminate { line, value } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Terminate(value.clone()),
                    line: *line,
                });
            }
            SurfaceStmt::Escalate { line } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Escalate,
                    line: *line,
                });
            }
            SurfaceStmt::Recover { line, loop_name } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Recover {
                        loop_name: loop_name.clone(),
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Supervise {
                line,
                boundary,
                arguments,
            } => {
                let checked_args = if let Some(bdef) = self.boundaries.get(boundary) {
                    let param_types: Vec<Type> =
                        bdef.parameters.iter().map(|p| p.ty.clone()).collect();
                    self.check_args_against_into(
                        arguments,
                        &param_types,
                        selection,
                        ctx,
                        out,
                        *line,
                    )?
                } else {
                    arguments.clone()
                };
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Supervise {
                        boundary: boundary.clone(),
                        arguments: checked_args,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Again {
                line,
                name,
                arguments,
            } => {
                let checked_args = if let Some(param_types) = ctx
                    .scopes
                    .iter()
                    .rev()
                    .find_map(|s| s.loop_params.get(name).cloned())
                {
                    self.check_args_against_into(
                        arguments,
                        &param_types,
                        selection,
                        ctx,
                        out,
                        *line,
                    )?
                } else {
                    arguments.clone()
                };
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Again {
                        name: name.clone(),
                        arguments: checked_args,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Leave {
                line,
                alternative,
                outputs,
            } => {
                // [U9]: a name of borrow or view type leaves as the borrow or view it is.
                let alt_name = alternative.clone().unwrap_or_default();
                let mut payload = Vec::with_capacity(outputs.len());
                for item in outputs {
                    let val = match &item.value {
                        Expr::Borrow(_, _) => item.value.clone(),
                        Expr::Name(_)
                            if self
                                .expr_type(&item.value, &ctx.scopes)
                                .is_some_and(|t| matches!(t, Type::Ref(_, _))) =>
                        {
                            item.value.clone()
                        }
                        Expr::Field(_, _)
                            if self
                                .expr_type(&item.value, &ctx.scopes)
                                .is_some_and(|t| matches!(t, Type::Ref(_, _))) =>
                        {
                            item.value.clone()
                        }
                        other => {
                            self.check_untyped_value_into(other, selection, ctx, out, *line)?
                        }
                    };
                    payload.push(val);
                }
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Leave {
                        alternative: alt_name,
                        payload,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Exit {
                line,
                alternative,
                payload,
            } => {
                let checked_payload = if !ctx.is_auto
                    && let Some(caller) = self.contracts.get(&ctx.control_name)
                    && let Some(entry) = caller.alternatives.iter().find(|a| a.name == *alternative)
                {
                    let field_types: Vec<Type> =
                        entry.fields.iter().map(|f| f.ty.clone()).collect();
                    self.check_args_against_into(payload, &field_types, selection, ctx, out, *line)?
                } else {
                    let mut out_p = Vec::with_capacity(payload.len());
                    for item in payload {
                        let v = match item {
                            Expr::Borrow(_, _) => item.clone(),
                            Expr::Name(_)
                                if self
                                    .expr_type(item, &ctx.scopes)
                                    .is_some_and(|t| matches!(t, Type::Ref(_, _))) =>
                            {
                                item.clone()
                            }
                            other => {
                                self.check_untyped_value_into(other, selection, ctx, out, *line)?
                            }
                        };
                        out_p.push(v);
                    }
                    out_p
                };
                self.record_exit(ctx, *line, alternative, &checked_payload, None, None)?;
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Exit {
                        alternative: alternative.clone(),
                        payload: checked_payload,
                    },
                    line: *line,
                });
            }
            SurfaceStmt::ExitOutcome { line, name } => {
                // [U14]: `■ ▾x` forwards a captured outcome under each alternative's own name.
                let Some(callee) = self.lookup_captured_contract(name, &ctx.scopes) else {
                    return fail(
                        *line,
                        "U14",
                        format!("`{name}` is not a captured outcome here"),
                    );
                };
                self.check_forward_compatibility(&format!("■ ▾{name}"), &callee, &[], ctx, *line)?;
                let core_site = ctx.allocate_site(None, name, *line)?;
                let mut core_arms = Vec::new();
                let mut exits = Vec::new();
                for alt in &callee.alternatives {
                    let vars: Vec<String> = (0..alt.fields.len())
                        .map(|_| ctx.fresh_hidden_var())
                        .collect();
                    let payload: Vec<Expr> = vars.iter().cloned().map(Expr::Name).collect();
                    let field_names = Some(alt.fields.iter().map(|f| f.name.clone()).collect());
                    let field_types = Some(alt.fields.iter().map(|f| Some(f.ty.clone())).collect());
                    self.record_exit(ctx, *line, &alt.name, &payload, field_names, field_types)?;
                    core_arms.push(Arm {
                        alternative: alt.name.clone(),
                        names: vars,
                    });
                    exits.push((alt.name.clone(), payload));
                }
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Decide {
                        site: core_site.clone(),
                        mode: CallMode::Sync,
                        operation: "outcome".to_string(),
                        arguments: vec![Expr::Name(name.clone())],
                        arms: core_arms,
                    },
                    line: *line,
                });
                for (alt_name, payload) in exits {
                    out.push(Statement {
                        selector: Selector::Atom(core_site.clone(), alt_name.clone()),
                        command: Command::Exit {
                            alternative: alt_name,
                            payload,
                        },
                        line: *line,
                    });
                }
            }
            SurfaceStmt::Test {
                line,
                condition,
                body,
                ..
            } => {
                let site = ctx.fresh_test_site();
                ctx.current_scope_mut().sites.push(SiteRecord {
                    surface_name: site.clone(),
                    core_name: site.clone(),
                    alternatives: vec!["true".to_string(), "false".to_string()],
                });
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Test {
                        site: site.clone(),
                        condition: condition.clone(),
                    },
                    line: *line,
                });
                let inner_sel = Selector::Atom(site, "true".to_string());
                for child in body {
                    self.elaborate_stmt(child, &inner_sel, ctx, out)?;
                }
            }
            SurfaceStmt::MethodCall {
                line,
                gives,
                receiver,
                site,
                method,
                arguments,
            } => {
                let call = SurfaceCall::Method {
                    receiver: receiver.clone(),
                    site: *site,
                    method: method.clone(),
                    arguments: arguments.clone(),
                };
                if let Some(SurfaceCall::Direct {
                    mode,
                    operation,
                    arguments,
                }) = self.trait_call(&call, ctx, *line)?
                {
                    if let Some(slot) = gives {
                        return self.elaborate_short_call(
                            *line,
                            slot.clone(),
                            &operation,
                            &arguments,
                            selection,
                            ctx,
                            out,
                        );
                    }
                    let direct = SurfaceStmt::Call {
                        line: *line,
                        mode,
                        operation,
                        arguments,
                    };
                    return self.elaborate_stmt(&direct, selection, ctx, out);
                }
                if let Some(slot) = gives {
                    // Without a trait method the built-in expressions
                    // retain their ordinary meaning and arity [U12].
                    let value = match (method.as_str(), arguments.as_slice()) {
                        ("len", []) => Expr::Len(Box::new(receiver.clone())),
                        ("clone", []) => Expr::Clone(Box::new(receiver.clone())),
                        ("count", []) => {
                            let Expr::Name(name) = receiver else {
                                return fail(
                                    *line,
                                    "U19",
                                    "`count()` applies to a task set variable",
                                );
                            };
                            Expr::Count(name.clone())
                        }
                        // The module pass has already separated user calls
                        // and callable parameters from this built-in.
                        ("trim", []) => Expr::Call("trim".into(), vec![receiver.clone()]),
                        _ => {
                            return fail(
                                *line,
                                "U12",
                                format!(
                                    "`{method}` is not a built-in method callable in an expression"
                                ),
                            );
                        }
                    };
                    return self.elaborate_stmt(&slot.statement(*line, value), selection, ctx, out);
                }
                let (op_name, core_args, contract) = self
                    .resolve_builtin_call(&call, selection, ctx, out, *line)?
                    .expect("method call resolves or errors");
                if contract.alternatives.len() != 1 {
                    return fail(
                        *line,
                        "U6",
                        format!(
                            "`{method}` has {} alternatives and must be decided with `Δ`",
                            contract.alternatives.len()
                        ),
                    );
                }
                let single = &contract.alternatives[0];
                let core_site = ctx.allocate_site(None, &self.site_base(&op_name), *line)?;
                let hidden_names: Vec<String> = (0..single.fields.len())
                    .map(|_| ctx.fresh_hidden_var())
                    .collect();
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Decide {
                        site: core_site,
                        mode: CallMode::Sync,
                        operation: op_name,
                        arguments: core_args,
                        arms: vec![Arm {
                            alternative: single.name.clone(),
                            names: hidden_names,
                        }],
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Spawn {
                line,
                operation,
                arguments,
                set,
            } => {
                if !self.controls.contains_key(operation) {
                    return fail(*line, "C1", format!("`{operation}` is not a control"));
                }
                let _ = self.ensure_contract(operation, *line)?;
                let param_types: Vec<Type> = self.controls[operation]
                    .parameters
                    .iter()
                    .map(|p| p.ty.clone())
                    .collect();
                let checked = self.check_args_against_into(
                    arguments,
                    &param_types,
                    selection,
                    ctx,
                    out,
                    *line,
                )?;
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Spawn {
                        control: operation.clone(),
                        arguments: checked,
                        set: set.clone(),
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Cancel { line, set } => {
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Cancel { set: set.clone() },
                    line: *line,
                });
            }
            SurfaceStmt::Call {
                line,
                mode,
                operation,
                arguments,
            } => {
                // [U6]: ω(ā) is a decision on an operation that has exactly one
                // alternative, and its payload, if any, is dropped.
                let (core_op, core_args, contract) = if let Some((param_types, contract)) =
                    self.defined_signature(operation, arguments, &ctx.scopes, *line)?
                {
                    let checked = self.check_args_against_into(
                        arguments,
                        &param_types,
                        selection,
                        ctx,
                        out,
                        *line,
                    )?;
                    (operation.clone(), checked, contract)
                } else if *mode == CallMode::Sync
                    && let Some(res) = self.resolve_builtin_call(
                        &SurfaceCall::Direct {
                            mode: CallMode::Sync,
                            operation: operation.clone(),
                            arguments: arguments.clone(),
                        },
                        selection,
                        ctx,
                        out,
                        *line,
                    )?
                {
                    res
                } else {
                    return fail(*line, "C1", format!("`{operation}` is not a control"));
                };
                if contract.alternatives.len() != 1 {
                    return fail(
                        *line,
                        "U6",
                        format!(
                            "`{operation}` has {} alternatives and must be decided with `Δ`",
                            contract.alternatives.len()
                        ),
                    );
                }
                let single = &contract.alternatives[0];
                let core_site = ctx.allocate_site(None, &self.site_base(&core_op), *line)?;
                let hidden_names: Vec<String> = (0..single.fields.len())
                    .map(|_| ctx.fresh_hidden_var())
                    .collect();
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Decide {
                        site: core_site,
                        mode: *mode,
                        operation: core_op,
                        arguments: core_args,
                        arms: vec![Arm {
                            alternative: single.name.clone(),
                            names: hidden_names,
                        }],
                    },
                    line: *line,
                });
            }
            SurfaceStmt::Forward { line, call } => {
                let (mode, operation, checked_args, callee) =
                    self.resolve_surface_call(call, selection, ctx, out, *line)?;
                // A generic callee's payload types hold its type parameters,
                // which its instance replaces ([U24]).
                let parameters: Vec<String> = self
                    .controls
                    .get(&operation)
                    .map(|control| control.generics.iter().map(|g| g.name.clone()).collect())
                    .unwrap_or_default();
                self.check_forward_compatibility(
                    &format!("forward {operation}"),
                    &callee,
                    &parameters,
                    ctx,
                    *line,
                )?;

                let core_site = ctx.allocate_site(None, &self.site_base(&operation), *line)?;
                let mut core_arms = Vec::new();
                let mut exits = Vec::new();
                for alt in &callee.alternatives {
                    let vars: Vec<String> = (0..alt.fields.len())
                        .map(|_| ctx.fresh_hidden_var())
                        .collect();
                    let payload: Vec<Expr> = vars.iter().cloned().map(Expr::Name).collect();
                    let field_names = Some(alt.fields.iter().map(|f| f.name.clone()).collect());
                    let field_types = Some(alt.fields.iter().map(|f| Some(f.ty.clone())).collect());
                    if ctx.is_auto {
                        for (name, field) in vars.iter().zip(&alt.fields) {
                            self.bind_origins(ctx, name, field, &operation, &checked_args);
                        }
                    }
                    self.record_exit(ctx, *line, &alt.name, &payload, field_names, field_types)?;
                    core_arms.push(Arm {
                        alternative: alt.name.clone(),
                        names: vars,
                    });
                    exits.push((alt.name.clone(), payload));
                }
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Decide {
                        site: core_site.clone(),
                        mode,
                        operation,
                        arguments: checked_args,
                        arms: core_arms,
                    },
                    line: *line,
                });
                for (alt_name, payload) in exits {
                    out.push(Statement {
                        selector: Selector::Atom(core_site.clone(), alt_name.clone()),
                        command: Command::Exit {
                            alternative: alt_name,
                            payload,
                        },
                        line: *line,
                    });
                }
            }
            SurfaceStmt::Decide {
                line,
                site,
                adapter,
                operand,
                arms,
                ..
            } => match operand {
                SurfaceOperand::First(_) => self.elaborate_first(stmt, selection, ctx, out)?,
                SurfaceOperand::AwaitNext(set_name) => {
                    let next_contract = self.next_contract(set_name, ctx, *line)?;
                    self.elaborate_resolved_decision(
                        *line,
                        site.as_deref(),
                        *adapter,
                        CallMode::AwaitNext,
                        "next",
                        set_name,
                        &[],
                        &next_contract,
                        arms,
                        selection,
                        ctx,
                        out,
                    )?;
                }
                SurfaceOperand::Call(call) => {
                    let rewritten = self.trait_call(call, ctx, *line)?;
                    let call = rewritten.as_ref().unwrap_or(call);
                    let signature = match call {
                        SurfaceCall::Direct {
                            operation,
                            arguments,
                            ..
                        } => self.defined_signature(operation, arguments, &ctx.scopes, *line)?,
                        SurfaceCall::Method { .. } | SurfaceCall::AwaitMethod(_) => None,
                    };
                    if let SurfaceCall::Direct {
                        mode,
                        operation,
                        arguments,
                    } = call
                        && let Some((param_types, callee)) = signature
                    {
                        let checked_args = self.check_args_against_into(
                            arguments,
                            &param_types,
                            selection,
                            ctx,
                            out,
                            *line,
                        )?;
                        self.elaborate_resolved_decision(
                            *line,
                            site.as_deref(),
                            *adapter,
                            *mode,
                            operation,
                            operation,
                            &checked_args,
                            &callee,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else if let Some(future) = self.awaited_take(call, *line)? {
                        let (core_args, contract) =
                            self.take_of(&future, selection, ctx, out, *line)?;
                        self.elaborate_resolved_decision(
                            *line,
                            site.as_deref(),
                            *adapter,
                            CallMode::Await,
                            "take",
                            "take",
                            &core_args,
                            &contract,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else if let Some((core_operation, contract)) =
                        self.resolve_promise(call, arms, &ctx.scopes, *line)?
                    {
                        self.elaborate_resolved_decision(
                            *line,
                            site.as_deref(),
                            *adapter,
                            CallMode::Sync,
                            "promise",
                            &core_operation,
                            &[],
                            &contract,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else if let SurfaceCall::Method {
                        receiver,
                        method,
                        arguments,
                        ..
                    } = call
                        && method == "clone"
                        && arguments.is_empty()
                    {
                        // [U12] A trait call, if any, has already been
                        // resolved. This is the same expression as in
                        // `Δ (flag.clone())`, including for a local clone.
                        if *adapter {
                            return fail(
                                *line,
                                "U13",
                                "`■ Δ` requires a control or operation call as its operand",
                            );
                        }
                        self.elaborate_bool_decision(
                            *line,
                            site.as_deref(),
                            &Expr::Clone(Box::new(receiver.clone())),
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else if let Some((op_name, core_args, contract)) =
                        self.resolve_builtin_call(call, selection, ctx, out, *line)?
                    {
                        self.elaborate_resolved_decision(
                            *line,
                            site.as_deref(),
                            *adapter,
                            CallMode::Sync,
                            &op_name,
                            &op_name,
                            &core_args,
                            &contract,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else if let SurfaceCall::Direct {
                        mode: CallMode::Sync,
                        operation,
                        arguments,
                    } = call
                        && (self.functions.contains_key(operation)
                            || Self::callable_parameter(operation, &ctx.scopes).is_some())
                    {
                        if *adapter {
                            return fail(
                                *line,
                                "U13",
                                "`■ Δ` requires a control or operation call as its operand",
                            );
                        }
                        self.elaborate_bool_decision(
                            *line,
                            site.as_deref(),
                            &Expr::Call(operation.clone(), arguments.clone()),
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else {
                        let op_name = match call {
                            SurfaceCall::Direct { operation, .. } => operation.as_str(),
                            SurfaceCall::Method { method, .. } => method.as_str(),
                            SurfaceCall::AwaitMethod(awaited) => awaited.method.as_str(),
                        };
                        return fail(*line, "C1", format!("`{op_name}` is not a control"));
                    }
                }
                SurfaceOperand::Expr(expr) => {
                    // Check captured outcome (`Δ ▾x` [U6]) first.
                    if let Expr::Move(inner) = expr
                        && let Expr::Name(var_name) = &**inner
                        && let Some(contract) = self.lookup_captured_contract(var_name, &ctx.scopes)
                    {
                        self.elaborate_resolved_decision(
                            *line,
                            site.as_deref(),
                            *adapter,
                            CallMode::Sync,
                            var_name,
                            "outcome",
                            &[Expr::Name(var_name.clone())],
                            &contract,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else if let Expr::Name(var_name) = expr
                        && self
                            .lookup_captured_contract(var_name, &ctx.scopes)
                            .is_some()
                    {
                        return fail(
                            *line,
                            "U11",
                            format!(
                                "deciding on a captured outcome requires `▾` (`Δ ▾{var_name}`)"
                            ),
                        );
                    } else if let Some(Type::Named(vname)) = self
                        .expr_type(
                            match expr {
                                Expr::Move(inner) | Expr::Borrow(_, inner) => inner,
                                other => other,
                            },
                            &ctx.scopes,
                        )
                        .map(|t| t.deref_type().unboxed().clone())
                        && let Some(ctors) = self.variants.get(&vname).cloned()
                    {
                        // Variant decision (`Δ p` shared, `Δ ~p` exclusive, `Δ ▾p` by value [U6]).
                        let default_site = match expr {
                            Expr::Field(_, _) if !self.is_place_expr(expr, &ctx.scopes) => {
                                vname.clone()
                            }
                            _ => Self::place_last_name(expr).unwrap_or_else(|| vname.clone()),
                        };
                        let (core_arg, borrow_mode) = match expr {
                            Expr::Move(_) => (expr.clone(), None),
                            Expr::Borrow(mode, _) => (expr.clone(), Some(*mode)),
                            other if self.is_place_expr(other, &ctx.scopes) => {
                                if matches!(
                                    self.expr_type(other, &ctx.scopes),
                                    Some(Type::Ref(BorrowMode::Shared, _))
                                ) {
                                    (other.clone(), Some(BorrowMode::Shared))
                                } else {
                                    (
                                        Expr::Borrow(BorrowMode::Shared, Box::new(other.clone())),
                                        Some(BorrowMode::Shared),
                                    )
                                }
                            }
                            other => (other.clone(), None),
                        };
                        let contract = ResolvedContract {
                            alternatives: ctors
                                .iter()
                                .map(|c| Alternative {
                                    name: c.name.clone(),
                                    fields: c
                                        .fields
                                        .iter()
                                        .map(|f| match borrow_mode {
                                            None => f.clone(),
                                            // A box is lent as the value inside it
                                            // ([C1]).
                                            Some(mode) => Parameter {
                                                name: f.name.clone(),
                                                ty: Type::Ref(
                                                    mode,
                                                    Box::new(f.ty.unboxed().clone()),
                                                ),
                                                origins: vec!["_self".to_string()],
                                            },
                                        })
                                        .collect(),
                                    condition: None,
                                })
                                .collect(),
                            groups: Vec::new(),
                            own_alternatives: ctors.iter().map(|c| c.name.clone()).collect(),
                        };
                        self.elaborate_resolved_decision(
                            *line,
                            site.as_deref(),
                            *adapter,
                            CallMode::Sync,
                            &default_site,
                            &vname,
                            &[core_arg],
                            &contract,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    } else {
                        if *adapter {
                            return fail(
                                *line,
                                "U13",
                                "`■ Δ` requires a control, outcome or variant as its operand",
                            );
                        }
                        self.elaborate_bool_decision(
                            *line,
                            site.as_deref(),
                            expr,
                            arms,
                            selection,
                            ctx,
                            out,
                        )?;
                    }
                }
            },
            SurfaceStmt::Loop {
                line,
                name,
                parameters,
                invariant,
                body,
            } => {
                self.elaborate_loop(
                    *line,
                    name,
                    parameters,
                    invariant.as_ref().map(|inv| &inv.formula),
                    body,
                    selection,
                    ctx,
                    out,
                )?;
            }
            SurfaceStmt::ForAll {
                line,
                names,
                collection,
                until,
                body,
            } => {
                let each = ForEach {
                    line: *line,
                    names,
                    collection,
                    until: until.as_ref(),
                    body,
                };
                self.elaborate_forall(&each, selection, ctx, out)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn elaborate_bool_decision(
        &mut self,
        line: u32,
        explicit_site: Option<&str>,
        operand: &Expr,
        arms: &[SurfaceArm],
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let default_name = match operand {
            Expr::Name(var) => var.as_str(),
            _ => "_bool",
        };
        let surface_site = explicit_site.unwrap_or(default_name).to_string();
        let core_site = if default_name == "_bool" && explicit_site.is_none() {
            ctx.fresh_test_site()
        } else {
            ctx.allocate_site(explicit_site, default_name, line)?
        };

        // [U6], [U7]: A decision on a `bool` has the alternatives `true` and
        // `false`, and each needs a target.
        let mut saw_true = false;
        let mut saw_false = false;
        for arm in arms {
            if arm.is_group {
                return fail(arm.line, "U7", "a Boolean decision has no outcome group");
            }
            if arm.patterns.as_ref().is_some_and(|p| !p.is_empty()) {
                return fail(arm.line, "U8", "a Boolean alternative has no payload");
            }
            match arm.name.as_str() {
                "true" if !saw_true => saw_true = true,
                "false" if !saw_false => saw_false = true,
                "true" | "false" => {
                    return fail(
                        arm.line,
                        "U7",
                        format!("the alternative `{}` is listed twice", arm.name),
                    );
                }
                other => {
                    return fail(
                        arm.line,
                        "U7",
                        format!("`{other}` is not an alternative of `bool` (`true` or `false`)"),
                    );
                }
            }
            if matches!(arm.target, ArmTarget::None) {
                return fail(
                    arm.line,
                    "U6",
                    "each arm of a decision on a `bool` needs a target (`→`)",
                );
            }
        }
        if !saw_true || !saw_false {
            return fail(
                line,
                "U7",
                "a decision on a `bool` must list both `true` and `false`",
            );
        }

        ctx.current_scope_mut().sites.push(SiteRecord {
            surface_name: surface_site,
            core_name: core_site.clone(),
            alternatives: vec!["true".to_string(), "false".to_string()],
        });
        out.push(Statement {
            selector: selection.clone(),
            command: Command::Test {
                site: core_site.clone(),
                condition: operand.clone(),
            },
            line,
        });

        for arm in arms {
            let arm_sel = Selector::Atom(core_site.clone(), arm.name.clone());
            match &arm.target {
                ArmTarget::Name(route) => {
                    ctx.declared_routes.push((arm.line, route.clone()));
                    ctx.current_scope_mut().paths.push(PathEntry {
                        core_site: core_site.clone(),
                        alternative: arm.name.clone(),
                        path_name: route.clone(),
                        is_route: true,
                    });
                }
                ArmTarget::SameExit => {
                    self.record_exit(ctx, arm.line, &arm.name, &[], None, None)?;
                    out.push(Statement {
                        selector: arm_sel,
                        command: Command::Exit {
                            alternative: arm.name.clone(),
                            payload: Vec::new(),
                        },
                        line: arm.line,
                    });
                }
                ArmTarget::Stmt(stmt) => {
                    self.elaborate_stmt(stmt, &arm_sel, ctx, out)?;
                }
                ArmTarget::Block(stmts) => {
                    for stmt in stmts {
                        self.elaborate_stmt(stmt, &arm_sel, ctx, out)?;
                    }
                }
                ArmTarget::None | ArmTarget::AdaptExit(_, _) => unreachable!(),
                ArmTarget::Value(_) => unreachable!("a value arm is lowered first ([U26])"),
            }
        }
        Ok(())
    }

    fn check_forward_compatibility(
        &self,
        label: &str,
        callee: &ResolvedContract,
        parameters: &[String],
        ctx: &mut ControlElab,
        line: u32,
    ) -> Result<(), Error> {
        if ctx.is_auto {
            for group in &callee.groups {
                if !ctx.auto_groups.contains(group) {
                    ctx.auto_groups.push(group.clone());
                }
            }
            return Ok(());
        }
        let caller = &self.contracts[&ctx.control_name];
        for group in &callee.groups {
            if !caller.groups.contains(group) {
                return fail(
                    line,
                    "U14",
                    format!(
                        "`{label}` requires `{}` to include the outcome group `…{group}`",
                        ctx.control_name
                    ),
                );
            }
        }
        let named_contract = matches!(&self.controls[&ctx.control_name].contract,
            SurfaceContract::Entries(entries) if matches!(entries.as_slice(),
                [SurfaceContractEntry::Named(_, _)]));
        for own in &callee.own_alternatives {
            if !named_contract && !caller.own_alternatives.contains(own) {
                return fail(
                    line,
                    "U14",
                    format!(
                        "`{label}` requires `{own}` to be an own entry of `{}`",
                        ctx.control_name
                    ),
                );
            }
        }
        for callee_alt in &callee.alternatives {
            let Some(caller_alt) = caller
                .alternatives
                .iter()
                .find(|a| a.name == callee_alt.name)
            else {
                return fail(
                    line,
                    "U14",
                    format!(
                        "`{}` is not an alternative of `{}`",
                        callee_alt.name, ctx.control_name
                    ),
                );
            };
            let same_types = caller_alt.fields.len() == callee_alt.fields.len()
                && caller_alt
                    .fields
                    .iter()
                    .zip(&callee_alt.fields)
                    .all(|(a, b)| same_up_to_parameters(&a.ty, &b.ty, parameters));
            if !same_types {
                return fail(
                    line,
                    "U14",
                    format!(
                        "the payload of `{}` in `{label}` does not match `{}`",
                        callee_alt.name, ctx.control_name
                    ),
                );
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn elaborate_resolved_decision(
        &mut self,
        line: u32,
        explicit_site: Option<&str>,
        adapter: bool,
        mode: CallMode,
        default_site: &str,
        core_operation: &str,
        arguments: &[Expr],
        callee: &ResolvedContract,
        arms: &[SurfaceArm],
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let mut decided = self.decision_arms(
            &DecisionSite {
                line,
                explicit: explicit_site,
                default: default_site,
                operation: core_operation,
                arguments,
                callee,
            },
            arms,
            ctx,
        )?;
        out.push(Statement {
            selector: selection.clone(),
            command: Command::Decide {
                site: decided.site.clone(),
                mode,
                operation: core_operation.to_string(),
                arguments: arguments.to_vec(),
                arms: std::mem::take(&mut decided.core),
            },
            line,
        });
        self.arm_targets(decided, adapter, ctx, out)
    }

    /// The contract of `next` of the set `set` ([U19]): the alternatives of
    /// its producer, and `empty`.
    fn next_contract(
        &mut self,
        set: &str,
        ctx: &ControlElab,
        line: u32,
    ) -> Result<ResolvedContract, Error> {
        let Some(Type::TasksNamed(producer)) = ctx
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.vars.get(set).cloned())
        else {
            return fail(
                line,
                "U19",
                format!("`{set}` is not a task set of type `tasks<f>`"),
            );
        };
        let mut contract = self.ensure_contract(&producer, line)?;
        contract.alternatives.push(Alternative {
            name: "empty".to_string(),
            fields: Vec::new(),
            condition: None,
        });
        contract.own_alternatives.push("empty".to_string());
        Ok(contract)
    }

    /// `Δ await first` ([U28]; core [W18], [E-First]). Each operand is read
    /// as a decision on its operation, which names every alternative of it
    /// but the `cancelled` of an operation of the host and of `take`, which
    /// is the form's; the arguments of the operands are evaluated before
    /// the form, in the order written; and the arms do what they do under
    /// their alternatives after it, those of the operands in their order
    /// and then `cancelled`.
    fn elaborate_first(
        &mut self,
        stmt: &SurfaceStmt,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let SurfaceStmt::Decide {
            line,
            site,
            operand: SurfaceOperand::First(firsts),
            arms,
            ..
        } = stmt
        else {
            unreachable!("`await first` is a decision");
        };
        let line = *line;
        let form = ResolvedContract {
            alternatives: vec![Alternative {
                name: "cancelled".to_string(),
                fields: Vec::new(),
                condition: None,
            }],
            groups: Vec::new(),
            own_alternatives: vec!["cancelled".to_string()],
        };
        let mut own = self.decision_arms(
            &DecisionSite {
                line,
                explicit: site.as_deref(),
                default: "first",
                operation: "first",
                arguments: &[],
                callee: &form,
            },
            arms,
            ctx,
        )?;
        // The operations and their arguments, all before the arms of any
        // operand bind their names: an operand reads no name that another
        // binds ([E-First]).
        let mut operations = Vec::new();
        for first in firsts {
            let at = first.line;
            let (mode, default, operation, arguments, mut contract) = match &first.operand {
                SurfaceOperand::AwaitNext(set) => (
                    CallMode::AwaitNext,
                    "next".to_string(),
                    set.clone(),
                    Vec::new(),
                    self.next_contract(set, ctx, at)?,
                ),
                SurfaceOperand::Call(call) => {
                    let signature = match call {
                        SurfaceCall::Direct {
                            operation,
                            arguments,
                            ..
                        } => self.defined_signature(operation, arguments, &ctx.scopes, at)?,
                        _ => None,
                    };
                    if let Some(future) = self.awaited_take(call, at)? {
                        let (arguments, contract) =
                            self.take_of(&future, selection, ctx, out, at)?;
                        (
                            CallMode::Await,
                            "take".to_string(),
                            "take".to_string(),
                            arguments,
                            contract,
                        )
                    } else if let SurfaceCall::Direct {
                        operation,
                        arguments,
                        ..
                    } = call
                        && let Some((parameters, contract)) = signature
                    {
                        let arguments = self.check_args_against_into(
                            arguments,
                            &parameters,
                            selection,
                            ctx,
                            out,
                            at,
                        )?;
                        (
                            CallMode::Await,
                            operation.clone(),
                            operation.clone(),
                            arguments,
                            contract,
                        )
                    } else {
                        let name = match call {
                            SurfaceCall::Direct { operation, .. } => operation,
                            SurfaceCall::Method { method, .. } => method,
                            SurfaceCall::AwaitMethod(awaited) => &awaited.method,
                        };
                        return fail(
                            at,
                            "W18",
                            format!(
                                "`{name}` is no operand of `await first`: an operand is a call of a cancellable `extern async control`, `take` of a future, or `next` of a set"
                            ),
                        );
                    }
                }
                SurfaceOperand::Expr(_) | SurfaceOperand::First(_) => {
                    unreachable!("an operand of `await first` is a call or `next`")
                }
            };
            // The `cancelled` of an operation of the host and of `take` is
            // the form's ([W18]): no arm names it, by itself or in a group.
            if mode == CallMode::Await
                && contract
                    .alternatives
                    .iter()
                    .any(|alternative| alternative.name == "cancelled")
            {
                let names_cancelled = first.arms.iter().any(|arm| {
                    if arm.is_group {
                        self.outcomes
                            .get(&arm.name)
                            .is_some_and(|group| group.iter().any(|a| a.name == "cancelled"))
                    } else {
                        arm.name == "cancelled"
                    }
                });
                if names_cancelled {
                    return fail(
                        at,
                        "W18",
                        format!(
                            "`cancelled` of `{}` is not written in `await first`: the form has a `cancelled` of its own",
                            self.site_base(&default)
                        ),
                    );
                }
                contract
                    .alternatives
                    .retain(|alternative| alternative.name != "cancelled");
            }
            operations.push((mode, default, operation, arguments, contract));
        }
        let mut operands = Vec::new();
        let mut decided = Vec::new();
        for (first, (mode, default, operation, arguments, contract)) in
            firsts.iter().zip(operations)
        {
            let mut arms = self.decision_arms(
                &DecisionSite {
                    line: first.line,
                    explicit: first.site.as_deref(),
                    default: &default,
                    operation: &operation,
                    arguments: &arguments,
                    callee: &contract,
                },
                &first.arms,
                ctx,
            )?;
            operands.push(FirstOperand {
                site: arms.site.clone(),
                mode,
                operation,
                arguments,
                arms: std::mem::take(&mut arms.core),
            });
            decided.push(arms);
        }
        out.push(Statement {
            selector: selection.clone(),
            command: Command::First {
                site: own.site.clone(),
                operands,
                arms: std::mem::take(&mut own.core),
            },
            line,
        });
        for arms in decided {
            self.arm_targets(arms, false, ctx, out)?;
        }
        self.arm_targets(own, false, ctx, out)
    }

    /// The arms of a decision read against the contract of its operation
    /// ([U7], [U8]): the site of the core, the arms of the core, and what
    /// each arm does under its alternative, which `arm_targets` lowers.
    fn decision_arms(
        &mut self,
        at: &DecisionSite,
        arms: &[SurfaceArm],
        ctx: &mut ControlElab,
    ) -> Result<DecidedArms, Error> {
        let DecisionSite {
            line,
            explicit: explicit_site,
            default: default_site,
            operation: core_operation,
            arguments,
            callee,
        } = *at;
        let default_site = &self.site_base(default_site);
        let operation = default_site.as_str();
        let surface_site = explicit_site.unwrap_or(default_site).to_string();
        let core_site = ctx.allocate_site(explicit_site, default_site, line)?;

        // [U7] Acknowledgement: check explicit arms first, then expand group arms.
        let mut explicit_names = HashSet::new();
        for arm in arms {
            if !arm.is_group {
                if !callee.alternatives.iter().any(|a| a.name == arm.name) {
                    return fail(
                        arm.line,
                        "U7",
                        format!("`{}` is not an alternative of `{operation}`", arm.name),
                    );
                }
                if !explicit_names.insert(arm.name.clone()) {
                    return fail(
                        arm.line,
                        "U7",
                        format!("the alternative `{}` is listed twice", arm.name),
                    );
                }
            }
        }

        let mut expanded = Vec::new();
        let mut covered = HashSet::new();
        for arm in arms {
            if arm.is_group {
                if !callee.groups.contains(&arm.name) {
                    return fail(
                        arm.line,
                        "U7",
                        format!(
                            "`{operation}` does not include the outcome group `{}` in its contract",
                            arm.name
                        ),
                    );
                }
                let group_alts = &self.outcomes[&arm.name];
                let mut any_in_group = false;
                for group_alt in group_alts {
                    if explicit_names.contains(&group_alt.name) {
                        continue;
                    }
                    if !covered.insert(group_alt.name.clone()) {
                        return fail(
                            arm.line,
                            "U7",
                            format!(
                                "the alternative `{}` is covered by more than one group arm",
                                group_alt.name
                            ),
                        );
                    }
                    any_in_group = true;
                    expanded.push(ExpandedArm {
                        line: arm.line,
                        alternative: group_alt.name.clone(),
                        patterns: None,
                        target: arm.target.clone(),
                        from_group: Some(arm.name.clone()),
                    });
                }
                if !any_in_group {
                    return fail(
                        arm.line,
                        "U7",
                        format!(
                            "every alternative of `…{}` is already listed explicitly",
                            arm.name
                        ),
                    );
                }
            } else {
                covered.insert(arm.name.clone());
                expanded.push(ExpandedArm {
                    line: arm.line,
                    alternative: arm.name.clone(),
                    patterns: arm.patterns.clone(),
                    target: arm.target.clone(),
                    from_group: None,
                });
            }
        }

        for alt in &callee.alternatives {
            if !covered.contains(&alt.name) {
                return fail(
                    line,
                    "U7",
                    format!(
                        "the decision on `{operation}` does not acknowledge `{}`",
                        alt.name
                    ),
                );
            }
        }

        ctx.current_scope_mut().sites.push(SiteRecord {
            surface_name: surface_site,
            core_name: core_site.clone(),
            alternatives: expanded.iter().map(|a| a.alternative.clone()).collect(),
        });

        let mut core_arms = Vec::new();
        let mut post_actions = Vec::new();

        for exp in expanded {
            let contract_alt = callee
                .alternatives
                .iter()
                .find(|a| a.name == exp.alternative)
                .expect("a contract alternative");
            let mut arm_vars = Vec::new();
            let mut mutable_rebinds = Vec::new();

            if let Some(patterns) = &exp.patterns {
                if patterns.len() != contract_alt.fields.len() {
                    return fail(
                        exp.line,
                        "U8",
                        format!(
                            "`{}` has {} payload fields, and {} patterns are given",
                            exp.alternative,
                            contract_alt.fields.len(),
                            patterns.len()
                        ),
                    );
                }
                for (pat, field) in patterns.iter().zip(&contract_alt.fields) {
                    if let Some(written_ty) = &pat.ty
                        && *written_ty != field.ty
                    {
                        return fail(
                            exp.line,
                            "U8",
                            format!(
                                "`{}` has type {} in the contract of `{operation}`, not {written_ty}",
                                pat.name, field.ty
                            ),
                        );
                    }
                    ctx.current_scope_mut()
                        .vars
                        .insert(pat.name.clone(), field.ty.clone());
                    self.bind_origins(ctx, &pat.name, field, core_operation, arguments);
                    if pat.mutable {
                        let raw = ctx.fresh_hidden_var();
                        if ctx.is_auto {
                            self.bind_origins(ctx, &raw, field, core_operation, arguments);
                        }
                        arm_vars.push(raw.clone());
                        mutable_rebinds.push((pat.name.clone(), field.ty.clone(), raw));
                    } else {
                        arm_vars.push(pat.name.clone());
                    }
                }
            } else {
                for field in &contract_alt.fields {
                    let name = ctx.fresh_hidden_var();
                    if ctx.is_auto {
                        self.bind_origins(ctx, &name, field, core_operation, arguments);
                    }
                    arm_vars.push(name);
                }
            }

            core_arms.push(Arm {
                alternative: exp.alternative.clone(),
                names: arm_vars.clone(),
            });
            post_actions.push(PendingArm {
                arm: exp,
                names: arm_vars,
                rebinds: mutable_rebinds,
            });
        }

        // The payload of a generic callee has the types of its instance,
        // which `resolve` names ([U24]): a name bound `~` from it takes the
        // type of its value there.
        let generic_callee = self
            .controls
            .get(core_operation)
            .is_some_and(|control| !control.generics.is_empty());
        Ok(DecidedArms {
            site: core_site,
            core: core_arms,
            pending: post_actions,
            callee: callee.clone(),
            generic: generic_callee,
        })
    }

    /// What the arms of a decision do under their alternatives ([U2],
    /// [U8], [U13]): a payload bound `~` again, an exit, a route or a path
    /// that continues, a statement or a block.
    fn arm_targets(
        &mut self,
        decided: DecidedArms,
        adapter: bool,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let DecidedArms {
            site: core_site,
            pending,
            callee,
            generic: generic_callee,
            ..
        } = decided;
        let callee = &callee;
        for PendingArm {
            arm: exp,
            names: arm_vars,
            rebinds: mutable_rebinds,
        } in pending
        {
            let arm_sel = Selector::Atom(core_site.clone(), exp.alternative.clone());
            for (user_name, ty, raw_name) in mutable_rebinds {
                out.push(Statement {
                    selector: arm_sel.clone(),
                    command: Command::Bind {
                        mutable: true,
                        name: user_name,
                        ty: (!generic_callee).then_some(ty),
                        value: Expr::Name(raw_name),
                    },
                    line: exp.line,
                });
            }

            let contract_alt = callee
                .alternatives
                .iter()
                .find(|a| a.name == exp.alternative)
                .unwrap();

            if adapter {
                // [U13]: Every arm of `■ Δ` exits.
                match exp.target {
                    ArmTarget::None | ArmTarget::SameExit => {
                        if let Some(group) = &exp.from_group
                            && !ctx.auto_groups.contains(group)
                        {
                            ctx.auto_groups.push(group.clone());
                        }
                        let payload: Vec<Expr> = arm_vars.iter().cloned().map(Expr::Name).collect();
                        let field_names =
                            Some(contract_alt.fields.iter().map(|f| f.name.clone()).collect());
                        let field_types = Some(
                            contract_alt
                                .fields
                                .iter()
                                .map(|f| Some(f.ty.clone()))
                                .collect(),
                        );
                        self.record_exit(
                            ctx,
                            exp.line,
                            &exp.alternative,
                            &payload,
                            field_names,
                            field_types,
                        )?;
                        out.push(Statement {
                            selector: arm_sel,
                            command: Command::Exit {
                                alternative: exp.alternative,
                                payload,
                            },
                            line: exp.line,
                        });
                    }
                    ArmTarget::Name(target_alt) => {
                        self.record_exit(ctx, exp.line, &target_alt, &[], None, None)?;
                        out.push(Statement {
                            selector: arm_sel,
                            command: Command::Exit {
                                alternative: target_alt,
                                payload: Vec::new(),
                            },
                            line: exp.line,
                        });
                    }
                    ArmTarget::AdaptExit(target_alt, payload) => {
                        self.record_exit(ctx, exp.line, &target_alt, &payload, None, None)?;
                        out.push(Statement {
                            selector: arm_sel,
                            command: Command::Exit {
                                alternative: target_alt,
                                payload,
                            },
                            line: exp.line,
                        });
                    }
                    ArmTarget::Stmt(stmt) => {
                        if !matches!(
                            *stmt,
                            SurfaceStmt::Exit { .. } | SurfaceStmt::Impossible { .. }
                        ) {
                            return fail(exp.line, "U13", "an adapter arm must exit or be `⊥`");
                        }
                        self.elaborate_stmt(&stmt, &arm_sel, ctx, out)?;
                    }
                    ArmTarget::Block(_) => {
                        return fail(exp.line, "U13", "an adapter arm cannot open a block");
                    }
                    ArmTarget::Value(_) => unreachable!("a value arm is lowered first ([U26])"),
                }
                continue;
            }

            // Normal decision ([U2], [U8]).
            match exp.target {
                ArmTarget::None => {
                    ctx.current_scope_mut().paths.push(PathEntry {
                        core_site: core_site.clone(),
                        alternative: exp.alternative.clone(),
                        path_name: exp.alternative,
                        is_route: false,
                    });
                }
                ArmTarget::Name(route) => {
                    ctx.declared_routes.push((exp.line, route.clone()));
                    if route != exp.alternative {
                        ctx.current_scope_mut()
                            .suppressed_defaults
                            .insert(exp.alternative.clone());
                    }
                    ctx.current_scope_mut().paths.push(PathEntry {
                        core_site: core_site.clone(),
                        alternative: exp.alternative,
                        path_name: route,
                        is_route: true,
                    });
                }
                ArmTarget::SameExit => {
                    ctx.current_scope_mut()
                        .suppressed_defaults
                        .insert(exp.alternative.clone());
                    if let Some(group) = &exp.from_group
                        && !ctx.auto_groups.contains(group)
                    {
                        ctx.auto_groups.push(group.clone());
                    }
                    let payload: Vec<Expr> = arm_vars.iter().cloned().map(Expr::Name).collect();
                    let field_names =
                        Some(contract_alt.fields.iter().map(|f| f.name.clone()).collect());
                    let field_types = Some(
                        contract_alt
                            .fields
                            .iter()
                            .map(|f| Some(f.ty.clone()))
                            .collect(),
                    );
                    self.record_exit(
                        ctx,
                        exp.line,
                        &exp.alternative,
                        &payload,
                        field_names,
                        field_types,
                    )?;
                    out.push(Statement {
                        selector: arm_sel,
                        command: Command::Exit {
                            alternative: exp.alternative,
                            payload,
                        },
                        line: exp.line,
                    });
                }
                ArmTarget::Stmt(stmt) => {
                    ctx.current_scope_mut()
                        .suppressed_defaults
                        .insert(exp.alternative);
                    self.elaborate_stmt(&stmt, &arm_sel, ctx, out)?;
                }
                ArmTarget::Block(stmts) => {
                    ctx.current_scope_mut()
                        .suppressed_defaults
                        .insert(exp.alternative);
                    for stmt in stmts {
                        self.elaborate_stmt(&stmt, &arm_sel, ctx, out)?;
                    }
                }
                ArmTarget::AdaptExit(_, _) => unreachable!(),
                ArmTarget::Value(_) => unreachable!("a value arm is lowered first ([U26])"),
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn elaborate_loop(
        &mut self,
        line: u32,
        name: &str,
        parameters: &[LoopParameter],
        invariant: Option<&Expr>,
        body: &[SurfaceItem],
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let core_site = ctx.allocate_site(Some(name), name, line)?;

        // Collect all `□` (`Leave`) statements of this loop (not inside nested
        // loops) and check [U9].
        let mut leaves = Vec::new();
        collect_loop_leaves(body, &mut leaves);

        let mut bare_count = 0usize;
        let mut named_order: Vec<String> = Vec::new();
        let mut named_fields: HashMap<String, Vec<String>> = HashMap::new();

        for (leave_line, alt, outputs) in &leaves {
            match alt {
                None => bare_count += 1,
                Some(alt_name) => {
                    let field_names: Vec<String> = outputs.iter().map(|o| o.name.clone()).collect();
                    for (idx, field) in field_names.iter().enumerate() {
                        if field_names[..idx].contains(field) {
                            return fail(
                                *leave_line,
                                "U9",
                                format!("`□ {alt_name}` lists the field `{field}` twice"),
                            );
                        }
                    }
                    if let Some(existing) = named_fields.get(alt_name) {
                        if *existing != field_names {
                            return fail(
                                *leave_line,
                                "U9",
                                format!(
                                    "all `□ {alt_name}` of the loop `{name}` must give the same field names"
                                ),
                            );
                        }
                    } else {
                        named_order.push(alt_name.clone());
                        named_fields.insert(alt_name.clone(), field_names);
                    }
                }
            }
        }

        if bare_count > 0 && !named_order.is_empty() {
            return fail(
                line,
                "U9",
                format!(
                    "the loop `{name}` mixes bare `□` with named `□`; either every `□` has a name or none does"
                ),
            );
        }

        // Check `[U11]` on loop initial parameter expressions.
        let mut checked_params = Vec::with_capacity(parameters.len());
        let mut param_origins: Vec<(String, Vec<String>)> = Vec::new();
        for param in parameters {
            let checked_init =
                self.check_arg_into(&param.initial, &param.ty, selection, ctx, out, line)?;
            let origins = self.expr_origins(&checked_init, &ctx.scopes);
            if !origins.is_empty() {
                param_origins.push((param.name.clone(), origins));
            }
            checked_params.push(LoopParameter {
                mutable: param.mutable,
                name: param.name.clone(),
                ty: param.ty.clone(),
                initial: checked_init,
            });
        }

        // Open the loop's scope.
        let mut loop_scope = BodyScope {
            sites: Vec::new(),
            paths: Vec::new(),
            suppressed_defaults: HashSet::new(),
            vars: HashMap::new(),
            captured_contracts: HashMap::new(),
            var_origins: HashMap::new(),
            loop_params: HashMap::new(),
        };
        let loop_param_types: Vec<Type> = parameters.iter().map(|p| p.ty.clone()).collect();
        loop_scope
            .loop_params
            .insert(name.to_string(), loop_param_types);
        for param in &checked_params {
            loop_scope.vars.insert(param.name.clone(), param.ty.clone());
        }
        for (pname, origs) in param_origins {
            loop_scope.var_origins.insert(pname, origs);
        }
        ctx.scopes.push(loop_scope);

        let mut core_body = self.elaborate_items(body, ctx)?;
        let finished_loop_scope = ctx.scopes.pop().expect("a loop scope");

        // Determine the core loop arms and rename any inner variable of the
        // loop body that collides with a loop output field name ([U9], [W4]).
        let mut core_arms = Vec::new();
        if bare_count > 0 {
            let hidden_alt = if ctx.source_names.contains("_done") {
                ctx.fresh_name("_done_")
            } else {
                "_done".to_string()
            };
            replace_bare_leaves(&mut core_body, &hidden_alt);
            core_arms.push(Arm {
                alternative: hidden_alt,
                names: Vec::new(),
            });
        } else {
            for alt_name in &named_order {
                let fields = &named_fields[alt_name];
                core_arms.push(Arm {
                    alternative: alt_name.clone(),
                    names: fields.clone(),
                });
            }
        }

        // Infer types and origins of exported loop fields and record them in the outer scope ([U9]).
        let mut check_scopes = ctx.scopes.clone();
        check_scopes.push(finished_loop_scope);
        for (_, alt, outputs) in &leaves {
            if alt.is_some() {
                for output in outputs {
                    if let Some(ty) = self.expr_type(&output.value, &check_scopes) {
                        ctx.current_scope_mut().vars.insert(output.name.clone(), ty);
                    }
                    let origs = self.expr_origins(&output.value, &check_scopes);
                    if !origs.is_empty() {
                        ctx.current_scope_mut()
                            .var_origins
                            .insert(output.name.clone(), origs);
                    }
                }
            }
        }

        let mut core_params = checked_params;
        let mut core_invariant = invariant.cloned();
        ctx.rename_loop_exports(
            &core_arms,
            &mut core_params,
            &mut core_invariant,
            &mut core_body,
        );

        // [U2]: Each named `□ a` gives the alternative `a` of its loop the path
        // name `a` in the body that contains the loop.
        ctx.current_scope_mut().sites.push(SiteRecord {
            surface_name: name.to_string(),
            core_name: core_site.clone(),
            alternatives: named_order.clone(),
        });
        for alt_name in &named_order {
            ctx.current_scope_mut().paths.push(PathEntry {
                core_site: core_site.clone(),
                alternative: alt_name.clone(),
                path_name: alt_name.clone(),
                is_route: false,
            });
        }

        out.push(Statement {
            selector: selection.clone(),
            command: Command::Loop {
                site: core_site,
                name: name.to_string(),
                parameters: core_params,
                invariant: core_invariant,
                body: core_body,
                arms: core_arms,
            },
            line,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    /// Which of the forms of [U10] a `∀` is, from its names, its collection
    /// and the type of the collection.
    fn walk_of(&self, each: &ForEach, ctx: &ControlElab) -> Result<Walk, Error> {
        let line = each.line;
        let names = each.names;
        if let Some(until) = each.until {
            if names.len() != 1 {
                return fail(line, "U10", "`∀ i ∈ a..b` names one integer");
            }
            let ty = self.range_type(line, each.collection, until, ctx)?;
            return Ok(Walk::Range(ty));
        }
        if let Expr::Move(inner) = each.collection {
            let ty = self.expr_type(inner, &ctx.scopes);
            if ty
                .as_ref()
                .is_some_and(|ty| self.iterator_next(ty).is_some())
            {
                return fail(
                    line,
                    "U10",
                    format!(
                        "`∀ {} ∈ …` walks an iterator by value without `▾`: write `∀ {} ∈ {}`",
                        names[0],
                        names[0],
                        format_surface_expr(inner)
                    ),
                );
            }
            let Some(Type::Vector(elem)) = ty else {
                return fail(
                    line,
                    "U10",
                    format!(
                        "`∀ {} ∈ ▾…` takes the elements of a vector by value, found {}",
                        names[0],
                        described(ty.as_ref())
                    ),
                );
            };
            if names.len() != 1 {
                return fail(
                    line,
                    "U10",
                    "`∀ x ∈ ▾v` names one element; it gives no position",
                );
            }
            return Ok(Walk::Values(*elem));
        }
        let written = self.expr_type(each.collection, &ctx.scopes);
        if let Some(written) = &written {
            if let Some((operation, item)) = self.iterator_next(written) {
                if names.len() != 1 {
                    return fail(
                        line,
                        "U10",
                        format!(
                            "`∀ x ∈ {}` names one item of an iterator; it gives no position",
                            format_surface_expr(each.collection)
                        ),
                    );
                }
                return Ok(Walk::Iterator {
                    view: written.clone(),
                    operation,
                    item,
                });
            }
            if let Type::Ref(_, behind) = written
                && self.iterator_next(behind).is_some()
            {
                return fail(
                    line,
                    "U10",
                    format!(
                        "`∀ x ∈ e` copies or moves the iterator `e`, and `{}` is a borrow of one; \
                         decide on its `next` in a loop",
                        format_surface_expr(each.collection)
                    ),
                );
            }
        }
        let ty = written.map(|t| t.deref_type().clone());
        match (ty, names.len()) {
            (Some(Type::String), _) => Ok(Walk::Scalars),
            (Some(Type::Vector(elem)), 1) => Ok(Walk::Elements(*elem)),
            (Some(Type::Vector(elem)), _) => Ok(Walk::Positions(*elem)),
            (Some(Type::Map(key, value)), 2) => Ok(Walk::Entries(*key, *value)),
            (Some(Type::Map(..)), _) => fail(
                line,
                "U10",
                format!(
                    "`∀ … ∈ {}` names a key and a value: `∀ k, v ∈ m`",
                    format_surface_expr(each.collection)
                ),
            ),
            (other, _) => fail(
                line,
                "U10",
                format!(
                    "`∀ {} ∈ …` requires a string, a vector, a map or an iterator, found {}",
                    names.join(", "),
                    described(other.as_ref())
                ),
            ),
        }
    }

    /// The type of the integers of `a..b`: the type of either end, which the
    /// other has too; `u32` where both are literals ([G3]).
    fn range_type(
        &self,
        line: u32,
        from: &Expr,
        until: &Expr,
        ctx: &ControlElab,
    ) -> Result<Type, Error> {
        let literal = |e: &Expr| match e {
            Expr::Integer(_) => true,
            Expr::Unary(Unary::Negate, inner) => matches!(**inner, Expr::Integer(_)),
            _ => false,
        };
        let end_type = |e: &Expr| -> Result<Option<Type>, Error> {
            if literal(e) {
                return Ok(None);
            }
            match self.expr_type(e, &ctx.scopes) {
                Some(ty @ Type::Int(_)) => Ok(Some(ty)),
                other => fail(
                    line,
                    "U10",
                    format!(
                        "`∀ i ∈ a..b` takes a range of integers; `{}` is {}",
                        format_surface_expr(e),
                        match e {
                            Expr::Float(_) => "a float".to_string(),
                            _ => described(other.as_ref()),
                        }
                    ),
                ),
            }
        };
        match (end_type(from)?, end_type(until)?) {
            (Some(a), Some(b)) if a != b => fail(
                line,
                "U10",
                format!("the ends of `∀ i ∈ a..b` have one type, not `{a}` and `{b}`"),
            ),
            (Some(ty), _) | (None, Some(ty)) => Ok(ty),
            (None, None) => Ok(Type::Int(IntType::U32)),
        }
    }

    /// The control `next` of the implementation of `iterator` for `ty`, and
    /// the type of the item that it gives, where `ty` implements it: a view
    /// of the program, or in generic code a type parameter that `iterator`
    /// bounds ([U10], [U25]).
    fn iterator_next(&self, ty: &Type) -> Option<(String, Type)> {
        let operation = generics::implementation_control(generics::ITERATOR, ty, "next");
        let found = self
            .contracts
            .get(&operation)?
            .alternatives
            .iter()
            .find(|alternative| alternative.name == "found")?;
        let item = found.fields.first()?.ty.clone();
        Some((operation, item))
    }

    /// [U10]: each form of `∀` elaborates into a loop of the core whose
    /// hidden parameter is an index, the integer of a range or the vector
    /// left to take, with a hidden alternative that ends it; a walk of an
    /// iterator lends a hidden mutable name bound before the loop instead.
    fn elaborate_forall(
        &mut self,
        each: &ForEach,
        selection: &Selector,
        ctx: &mut ControlElab,
        out: &mut Vec<Statement>,
    ) -> Result<(), Error> {
        let line = each.line;
        let collection = each.collection;
        let walk = self.walk_of(each, ctx)?;

        // Keep one shared loan for the whole text walk. The ordinary borrow
        // slot also gives an expression such as a string literal an owner.
        let text;
        let collection = if matches!(walk, Walk::Scalars) {
            let ty = Type::Ref(BorrowMode::Shared, Box::new(Type::String));
            let value = self.check_arg_into(collection, &ty, selection, ctx, out, line)?;
            let name = ctx.fresh_hidden_var();
            out.push(Statement {
                selector: selection.clone(),
                command: Command::Bind {
                    mutable: false,
                    name: name.clone(),
                    ty: Some(ty),
                    value,
                },
                line,
            });
            text = Expr::Name(name);
            &text
        } else {
            collection
        };
        let loop_name = ctx.fresh_hidden_var();
        let core_site = ctx.allocate_site(None, &loop_name, line)?;
        let param = match walk {
            Walk::Positions(_) | Walk::Range(_) => each.names[0].clone(),
            Walk::Scalars if each.names.len() == 2 => each.names[0].clone(),
            _ => ctx.fresh_hidden_var(),
        };
        let end_site = ctx.fresh_test_site();
        let done_alt = ctx.fresh_name("_done_");

        // Collect user `□` leaves in `body` so `B` may leave with named alternatives ([U10]).
        let mut leaves = Vec::new();
        collect_loop_leaves(each.body, &mut leaves);
        let mut named_order: Vec<String> = Vec::new();
        let mut named_fields: HashMap<String, Vec<String>> = HashMap::new();
        for (leave_line, alt, outputs) in &leaves {
            let Some(alt_name) = alt else {
                return fail(
                    *leave_line,
                    "U10",
                    "a `□` inside `∀` must name its alternative",
                );
            };
            let field_names: Vec<String> = outputs.iter().map(|o| o.name.clone()).collect();
            if let Some(existing) = named_fields.get(alt_name) {
                if *existing != field_names {
                    return fail(
                        *leave_line,
                        "U9",
                        format!("all `□ {alt_name}` of `∀` must give the same field names"),
                    );
                }
            } else {
                named_order.push(alt_name.clone());
                named_fields.insert(alt_name.clone(), field_names);
            }
        }

        let coll_origins = match walk {
            Walk::Range(_) | Walk::Values(_) => Vec::new(),
            _ => self.expr_origins(collection, &ctx.scopes),
        };
        let mut loop_scope = BodyScope {
            sites: Vec::new(),
            paths: Vec::new(),
            suppressed_defaults: HashSet::new(),
            vars: HashMap::new(),
            captured_contracts: HashMap::new(),
            var_origins: HashMap::new(),
            loop_params: HashMap::new(),
        };
        let usize_ty = Type::Int(IntType::Usize);
        let shared = |ty: &Type| Type::Ref(BorrowMode::Shared, Box::new(ty.clone()));
        // The names that the loop binds besides `param`, with their types:
        // the element (a borrow, or the value taken), or the key and the value
        // of an entry, then the hidden position after an entry or the rest of
        // the vector after the element taken.
        let mut bound: Vec<(String, Type)> = Vec::new();
        let (param_ty, initial, mut invariant) = match &walk {
            Walk::Elements(elem) | Walk::Positions(elem) => {
                bound.push((each.names[each.names.len() - 1].clone(), shared(elem)));
                (
                    usize_ty.clone(),
                    Expr::Integer(Int::zero()),
                    Some(at_most_len(&param, collection)),
                )
            }
            Walk::Entries(key, value) => {
                bound.push((each.names[0].clone(), shared(key)));
                bound.push((each.names[1].clone(), shared(value)));
                bound.push((ctx.fresh_hidden_var(), usize_ty.clone()));
                (
                    usize_ty.clone(),
                    Expr::Integer(Int::zero()),
                    Some(at_most_len(&param, collection)),
                )
            }
            Walk::Scalars => {
                bound.push((
                    each.names.last().expect("a scalar name").clone(),
                    Type::Int(IntType::U32),
                ));
                bound.push((ctx.fresh_hidden_var(), usize_ty.clone()));
                // The step accepts every byte position; its found outcome
                // establishes the bounds in the body that uses them.
                (usize_ty.clone(), Expr::Integer(Int::zero()), None)
            }
            Walk::Values(elem) => {
                let rest = Type::Vector(Box::new(elem.clone()));
                bound.push((each.names[0].clone(), elem.clone()));
                bound.push((ctx.fresh_hidden_var(), rest.clone()));
                (rest, collection.clone(), None)
            }
            Walk::Iterator { view, item, .. } => {
                // The iterator is copied or moved into a hidden mutable name,
                // which the loop lends to `next` each round.
                out.push(Statement {
                    selector: selection.clone(),
                    command: Command::Bind {
                        mutable: true,
                        name: param.clone(),
                        ty: None,
                        value: collection.clone(),
                    },
                    line,
                });
                bound.push((each.names[0].clone(), item.clone()));
                (view.clone(), Expr::Name(param.clone()), None)
            }
            Walk::Range(ty) => {
                // The ends are evaluated once, before the loop, the start first.
                let from = ctx.fresh_hidden_var();
                let until = ctx.fresh_hidden_var();
                for (name, value) in [(&from, collection), (&until, each.until.expect("a range"))] {
                    out.push(Statement {
                        selector: selection.clone(),
                        command: Command::Bind {
                            mutable: false,
                            name: name.clone(),
                            ty: Some(ty.clone()),
                            value: value.clone(),
                        },
                        line,
                    });
                    ctx.current_scope_mut()
                        .vars
                        .insert(name.clone(), ty.clone());
                }
                bound.push((until, ty.clone()));
                (
                    ty.clone(),
                    Expr::Name(from.clone()),
                    Some(Expr::Binary(
                        Binary::LessEqual,
                        Box::new(Expr::Name(from)),
                        Box::new(Expr::Name(param.clone())),
                    )),
                )
            }
        };
        loop_scope.vars.insert(param.clone(), param_ty.clone());
        for (name, ty) in &bound {
            loop_scope.vars.insert(name.clone(), ty.clone());
        }
        if !coll_origins.is_empty() {
            for (name, ty) in &bound {
                if matches!(ty, Type::Ref(..)) {
                    loop_scope
                        .var_origins
                        .insert(name.clone(), coll_origins.clone());
                }
            }
        }
        ctx.scopes.push(loop_scope);

        let user_stmts = self.elaborate_items(each.body, ctx)?;
        let finished_loop_scope = ctx.scopes.pop().expect("a forall loop scope");

        let ends = |alternative: &str| Statement {
            selector: Selector::Atom(end_site.clone(), alternative.to_string()),
            command: Command::Leave {
                alternative: done_alt.clone(),
                payload: Vec::new(),
            },
            line,
        };
        let name = |n: &String| Expr::Name(n.clone());
        let (mut core_body, next): (Vec<Statement>, Option<Expr>) = match &walk {
            Walk::Elements(_) | Walk::Positions(_) => (
                vec![
                    Statement {
                        selector: Selector::Top,
                        command: Command::Test {
                            site: end_site.clone(),
                            condition: Expr::Binary(
                                Binary::Equal,
                                Box::new(name(&param)),
                                Box::new(Expr::Len(Box::new(collection.clone()))),
                            ),
                        },
                        line,
                    },
                    ends("true"),
                    Statement {
                        selector: Selector::Top,
                        command: Command::Bind {
                            mutable: false,
                            name: bound[0].0.clone(),
                            ty: None,
                            value: Expr::Borrow(
                                BorrowMode::Shared,
                                Box::new(Expr::Index(
                                    Box::new(collection.clone()),
                                    Box::new(name(&param)),
                                )),
                            ),
                        },
                        line,
                    },
                ],
                Some(increment(&param)),
            ),
            Walk::Entries(..) | Walk::Scalars => {
                let (operation, found, lent) = match walk {
                    Walk::Scalars => ("$text_step", "found", collection.clone()),
                    _ => {
                        let lent = match collection {
                            Expr::Borrow(..) => collection.clone(),
                            _ => Expr::Borrow(BorrowMode::Shared, Box::new(collection.clone())),
                        };
                        ("entry_at", "item", lent)
                    }
                };
                (
                    vec![
                        Statement {
                            selector: Selector::Top,
                            command: Command::Decide {
                                site: end_site.clone(),
                                mode: CallMode::Sync,
                                operation: operation.to_string(),
                                arguments: vec![lent, name(&param)],
                                arms: vec![
                                    Arm {
                                        alternative: found.to_string(),
                                        names: bound.iter().map(|(n, _)| n.clone()).collect(),
                                    },
                                    Arm {
                                        alternative: "finished".to_string(),
                                        names: Vec::new(),
                                    },
                                ],
                            },
                            line,
                        },
                        ends("finished"),
                    ],
                    Some(name(&bound.last().expect("the next position").0)),
                )
            }
            Walk::Values(_) => (
                vec![
                    Statement {
                        selector: Selector::Top,
                        command: Command::Decide {
                            site: end_site.clone(),
                            mode: CallMode::Sync,
                            operation: "take".to_string(),
                            arguments: vec![Expr::Move(Box::new(name(&param)))],
                            arms: vec![
                                Arm {
                                    alternative: "item".to_string(),
                                    names: bound.iter().map(|(n, _)| n.clone()).collect(),
                                },
                                Arm {
                                    alternative: "empty".to_string(),
                                    names: Vec::new(),
                                },
                            ],
                        },
                        line,
                    },
                    ends("empty"),
                ],
                Some(Expr::Move(Box::new(name(&bound[1].0)))),
            ),
            Walk::Iterator { operation, .. } => (
                vec![
                    Statement {
                        selector: Selector::Top,
                        command: Command::Decide {
                            site: end_site.clone(),
                            mode: CallMode::Sync,
                            operation: operation.clone(),
                            arguments: vec![Expr::Borrow(
                                BorrowMode::Exclusive,
                                Box::new(name(&param)),
                            )],
                            arms: vec![
                                Arm {
                                    alternative: "found".to_string(),
                                    names: vec![bound[0].0.clone()],
                                },
                                Arm {
                                    alternative: "finished".to_string(),
                                    names: Vec::new(),
                                },
                            ],
                        },
                        line,
                    },
                    ends("finished"),
                ],
                None,
            ),
            Walk::Range(_) => (
                vec![
                    Statement {
                        selector: Selector::Top,
                        command: Command::Test {
                            site: end_site.clone(),
                            condition: Expr::Binary(
                                Binary::GreaterEqual,
                                Box::new(name(&param)),
                                Box::new(name(&bound[0].0)),
                            ),
                        },
                        line,
                    },
                    ends("true"),
                ],
                Some(increment(&param)),
            ),
        };
        core_body.extend(user_stmts);
        core_body.push(Statement {
            selector: Selector::Top,
            command: Command::Again {
                name: loop_name.clone(),
                arguments: next.into_iter().collect(),
            },
            line,
        });

        let mut core_arms = vec![Arm {
            alternative: done_alt,
            names: Vec::new(),
        }];
        for alt_name in &named_order {
            core_arms.push(Arm {
                alternative: alt_name.clone(),
                names: named_fields[alt_name].clone(),
            });
            ctx.current_scope_mut().paths.push(PathEntry {
                core_site: core_site.clone(),
                alternative: alt_name.clone(),
                path_name: alt_name.clone(),
                is_route: false,
            });
        }
        let mut check_scopes = ctx.scopes.clone();
        check_scopes.push(finished_loop_scope);
        for (_, alt, outputs) in &leaves {
            if alt.is_some() {
                for output in outputs {
                    if let Some(ty) = self.expr_type(&output.value, &check_scopes) {
                        ctx.current_scope_mut().vars.insert(output.name.clone(), ty);
                    }
                    let origs = self.expr_origins(&output.value, &check_scopes);
                    if !origs.is_empty() {
                        ctx.current_scope_mut()
                            .var_origins
                            .insert(output.name.clone(), origs);
                    }
                }
            }
        }
        if !named_order.is_empty() {
            ctx.current_scope_mut().sites.push(SiteRecord {
                surface_name: loop_name.clone(),
                core_name: core_site.clone(),
                alternatives: named_order,
            });
        }

        // A walk of an iterator carries nothing round: the hidden name that
        // it lends is bound before the loop.
        let mut parameters = match walk {
            Walk::Iterator { .. } => Vec::new(),
            _ => vec![LoopParameter {
                mutable: false,
                name: param,
                ty: param_ty,
                initial,
            }],
        };
        ctx.rename_loop_exports(&core_arms, &mut parameters, &mut invariant, &mut core_body);
        out.push(Statement {
            selector: selection.clone(),
            command: Command::Loop {
                site: core_site,
                name: loop_name,
                parameters,
                invariant,
                body: core_body,
                arms: core_arms,
            },
            line,
        });
        Ok(())
    }
}

/// The header of a `∀` as it is read: its line, its names, its collection
/// (the start of a range) and the end of a range ([U10]).
type ForAllHeader = (u32, Vec<String>, Expr, Option<Expr>);

/// A `∀` statement as the elaborator takes it ([U10]).
struct ForEach<'a> {
    line: u32,
    names: &'a [String],
    collection: &'a Expr,
    until: Option<&'a Expr>,
    body: &'a [SurfaceItem],
}

/// The form of a `∀` ([U10]), with the types that it binds.
enum Walk {
    /// `∀ x ∈ p`: a shared borrow of each element.
    Elements(Type),
    /// `∀ i, x ∈ p`: the position of each element and a borrow of it.
    Positions(Type),
    /// `∀ x ∈ s` or `∀ i, x ∈ s`: a scalar value and optionally its byte position.
    Scalars,
    /// `∀ k, v ∈ m`: borrows of the key and the value of each entry.
    Entries(Type, Type),
    /// `∀ x ∈ ▾v`: each element by value.
    Values(Type),
    /// `∀ i ∈ a..b`: each integer from `a` up to `b`, without `b`.
    Range(Type),
    /// `∀ x ∈ e` over a view that implements `iterator`: each item that
    /// the control `next` of the implementation gives, from a hidden
    /// mutable copy of `e` or `e` moved.
    Iterator {
        view: Type,
        operation: String,
        item: Type,
    },
}

/// `i ≤ len(p)`, the invariant of a walk by position.
fn at_most_len(index: &str, collection: &Expr) -> Expr {
    Expr::Binary(
        Binary::LessEqual,
        Box::new(Expr::Name(index.to_string())),
        Box::new(Expr::Len(Box::new(collection.clone()))),
    )
}

/// `i + 1`.
fn increment(name: &str) -> Expr {
    Expr::Binary(
        Binary::Add,
        Box::new(Expr::Name(name.to_string())),
        Box::new(Expr::Integer(Int::from_u64(1))),
    )
}

/// A type as an error message names it.
fn described(ty: Option<&Type>) -> String {
    ty.map(|t| format!("`{t}`"))
        .unwrap_or_else(|| "an unknown type".to_string())
}

struct ControlElab {
    source_names: Rc<HashSet<String>>,
    control_name: String,
    is_auto: bool,
    used_core_sites: HashSet<String>,
    explicit_sites: HashSet<String>,
    all_declared_sites: HashSet<String>,
    all_declared_paths: HashSet<String>,
    next_hidden: usize,
    scopes: Vec<BodyScope>,
    auto_exits: Vec<AutoExit>,
    auto_groups: Vec<String>,
    declared_routes: Vec<(u32, String)>,
    used_unqualified_paths: HashSet<String>,
}

impl ControlElab {
    fn current_scope_mut(&mut self) -> &mut BodyScope {
        self.scopes.last_mut().expect("an open body scope")
    }

    fn allocate_site(
        &mut self,
        explicit: Option<&str>,
        default_name: &str,
        line: u32,
    ) -> Result<String, Error> {
        if let Some(name) = explicit
            && !self.explicit_sites.insert(name.to_string())
        {
            return fail(
                line,
                "U1",
                format!(
                    "the site name `{name}` is used twice in `{}`",
                    self.control_name
                ),
            );
        }
        let base = explicit.unwrap_or(default_name);
        if self.used_core_sites.insert(base.to_string()) {
            return Ok(base.to_string());
        }
        loop {
            self.next_hidden += 1;
            let candidate = format!("{base}_{}", self.next_hidden);
            if !self.source_names.contains(&candidate)
                && self.used_core_sites.insert(candidate.clone())
            {
                return Ok(candidate);
            }
        }
    }

    fn fresh_test_site(&mut self) -> String {
        loop {
            let candidate = self.fresh_name("_t");
            if self.used_core_sites.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    fn fresh_name(&mut self, prefix: &str) -> String {
        loop {
            let name = format!("{prefix}{}", self.next_hidden);
            self.next_hidden += 1;
            if !self.source_names.contains(&name) {
                return name;
            }
        }
    }

    fn fresh_hidden_var(&mut self) -> String {
        self.fresh_name("_v")
    }

    /// A named leave binds its fields in the enclosing body. Rename any
    /// binders of the loop with the same names so the core scopes obey [W4].
    fn rename_loop_exports(
        &mut self,
        arms: &[Arm],
        parameters: &mut [LoopParameter],
        invariant: &mut Option<Expr>,
        body: &mut [Statement],
    ) {
        let exports: BTreeSet<_> = arms.iter().flat_map(|arm| &arm.names).collect();
        if exports.is_empty() {
            return;
        }
        let mut local: HashSet<_> = parameters.iter().map(|p| p.name.clone()).collect();
        collect_inner_declarations(body, &mut local);
        let renames: HashMap<_, _> = exports
            .into_iter()
            .filter(|name| local.contains(*name))
            .map(|name| (name.clone(), self.fresh_renamed_var(name)))
            .collect();
        if !renames.is_empty() {
            for parameter in parameters {
                rename_var(&mut parameter.name, &renames);
            }
            if let Some(invariant) = invariant {
                rename_expr(invariant, &renames);
            }
            rename_statements(body, &renames);
        }
    }

    fn fresh_renamed_var(&mut self, original: &str) -> String {
        self.fresh_name(&format!("_inner_{original}_"))
    }
}

fn collect_declared_paths(
    items: &[SurfaceItem],
    sites: &mut HashSet<String>,
    paths: &mut HashSet<String>,
) {
    for item in items {
        match item {
            SurfaceItem::Blank | SurfaceItem::Comment(_) => {}
            SurfaceItem::Stmt(stmt) => collect_stmt_paths(stmt, sites, paths),
            SurfaceItem::Label { body, .. } => {
                for stmt in body {
                    collect_stmt_paths(stmt, sites, paths);
                }
            }
        }
    }
}

fn collect_stmt_paths(
    stmt: &SurfaceStmt,
    sites: &mut HashSet<String>,
    paths: &mut HashSet<String>,
) {
    match stmt {
        SurfaceStmt::Written { stmt, .. } => collect_stmt_paths(stmt, sites, paths),
        SurfaceStmt::Decide {
            site,
            operand,
            arms,
            ..
        } => {
            if let Some(s) = site {
                sites.insert(s.clone());
            } else {
                match operand {
                    SurfaceOperand::Call(SurfaceCall::Direct { operation, .. }) => {
                        sites.insert(operation.clone());
                    }
                    SurfaceOperand::Call(SurfaceCall::Method { method, .. }) => {
                        sites.insert(method.clone());
                    }
                    SurfaceOperand::Call(SurfaceCall::AwaitMethod(awaited)) => {
                        sites.insert(awaited.method.clone());
                    }
                    SurfaceOperand::AwaitNext(_) => {
                        sites.insert("next".to_string());
                    }
                    SurfaceOperand::Expr(expr) => {
                        if let Some(n) = Elaborator::place_last_name(expr) {
                            sites.insert(n);
                        }
                    }
                    SurfaceOperand::First(_) => {
                        sites.insert("first".to_string());
                    }
                }
            }
            // The sites of the operands of `await first` ([U28]).
            for first in operand.first_lines() {
                sites.insert(
                    first
                        .site
                        .clone()
                        .unwrap_or_else(|| first_site(&first.operand)),
                );
            }
            for arm in written_arms(operand, arms) {
                match &arm.target {
                    ArmTarget::None => {
                        paths.insert(arm.name.clone());
                    }
                    ArmTarget::Name(route) => {
                        paths.insert(route.clone());
                    }
                    ArmTarget::Stmt(inner) => collect_stmt_paths(inner, sites, paths),
                    ArmTarget::Block(stmts) => {
                        for s in stmts {
                            collect_stmt_paths(s, sites, paths);
                        }
                    }
                    _ => {}
                }
            }
        }
        SurfaceStmt::Test { body, .. } => {
            for s in body {
                collect_stmt_paths(s, sites, paths);
            }
        }
        SurfaceStmt::Loop { name, body, .. } => {
            sites.insert(name.clone());
            collect_declared_paths(body, sites, paths);
        }
        SurfaceStmt::ForAll { body, .. } => {
            collect_declared_paths(body, sites, paths);
        }
        SurfaceStmt::Leave {
            alternative: Some(alt),
            ..
        } => {
            paths.insert(alt.clone());
        }
        _ => {}
    }
}

fn collect_loop_leaves(items: &[SurfaceItem], out: &mut Vec<(u32, Option<String>, Vec<LeaveOut>)>) {
    for item in items {
        match item {
            SurfaceItem::Blank | SurfaceItem::Comment(_) => {}
            SurfaceItem::Stmt(stmt) => collect_stmt_leaves(stmt, out),
            SurfaceItem::Label { body, .. } => {
                for stmt in body {
                    collect_stmt_leaves(stmt, out);
                }
            }
        }
    }
}

fn collect_stmt_leaves(stmt: &SurfaceStmt, out: &mut Vec<(u32, Option<String>, Vec<LeaveOut>)>) {
    match stmt {
        SurfaceStmt::Written { stmt, .. } => collect_stmt_leaves(stmt, out),
        SurfaceStmt::Leave {
            line,
            alternative,
            outputs,
        } => {
            out.push((*line, alternative.clone(), outputs.clone()));
        }
        SurfaceStmt::Test { body, .. } => {
            for child in body {
                collect_stmt_leaves(child, out);
            }
        }
        SurfaceStmt::Decide { operand, arms, .. } => {
            for arm in written_arms(operand, arms) {
                match &arm.target {
                    ArmTarget::Stmt(inner) => collect_stmt_leaves(inner, out),
                    ArmTarget::Block(stmts) => {
                        for child in stmts {
                            collect_stmt_leaves(child, out);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Do not recurse into a nested loop: its `□` statements belong to it ([W3]).
        SurfaceStmt::Loop { .. } | SurfaceStmt::ForAll { .. } => {}
        _ => {}
    }
}

fn replace_bare_leaves(statements: &mut [Statement], hidden_alt: &str) {
    for statement in statements {
        if let Command::Leave { alternative, .. } = &mut statement.command
            && alternative.is_empty()
        {
            *alternative = hidden_alt.to_string();
        }
    }
}

fn collect_inner_declarations(statements: &[Statement], out: &mut HashSet<String>) {
    for statement in statements {
        match &statement.command {
            Command::Bind { name, .. } | Command::Capture { name, .. } => {
                out.insert(name.clone());
            }
            Command::Unpack { names, .. } => out.extend(names.iter().cloned()),
            Command::Decide { arms, .. } | Command::Loop { arms, .. } => {
                for arm in arms {
                    out.extend(arm.names.iter().cloned());
                }
            }
            _ => {}
        }
    }
}

fn rename_var(name: &mut String, renames: &HashMap<String, String>) {
    if let Some(replacement) = renames.get(name) {
        name.clone_from(replacement);
    }
}

fn rename_expr(expr: &mut Expr, renames: &HashMap<String, String>) {
    match expr {
        Expr::Integer(_)
        | Expr::Float(_)
        | Expr::Boolean(_)
        | Expr::String(_)
        | Expr::EmptyMap
        | Expr::TasksEmpty(_) => {}
        Expr::Name(name) | Expr::Old(name) | Expr::Count(name) => {
            if let Some(new_name) = renames.get(name) {
                *name = new_name.clone();
            }
        }
        Expr::Unary(_, inner)
        | Expr::Move(inner)
        | Expr::Borrow(_, inner)
        | Expr::Field(inner, _)
        | Expr::Len(inner)
        | Expr::Clone(inner)
        | Expr::Box(inner) => rename_expr(inner, renames),
        Expr::Binary(_, left, right) | Expr::Index(left, right) => {
            rename_expr(left, renames);
            rename_expr(right, renames);
        }
        Expr::Cond(_, condition, chosen, other) | Expr::Slice(condition, chosen, other) => {
            rename_expr(condition, renames);
            rename_expr(chosen, renames);
            rename_expr(other, renames);
        }
        // The parameters of a lambda are its own names ([W15]).
        Expr::Lambda(parameters, body) => {
            let outer: HashMap<String, String> = renames
                .iter()
                .filter(|(name, _)| !parameters.contains(name))
                .map(|(name, renamed)| (name.clone(), renamed.clone()))
                .collect();
            rename_expr(body, &outer);
        }
        Expr::Call(_, args)
        | Expr::Struct(_, args)
        | Expr::Variant(_, _, args)
        | Expr::Vector(args) => {
            for arg in args {
                rename_expr(arg, renames);
            }
        }
    }
}

fn rename_statements(statements: &mut [Statement], renames: &HashMap<String, String>) {
    for statement in statements {
        match &mut statement.command {
            Command::Bind { name, value, .. } | Command::Assign { name, value } => {
                rename_var(name, renames);
                rename_expr(value, renames);
            }
            Command::AssignPlace { target, value } => {
                rename_var(&mut target.root, renames);
                for step in &mut target.steps {
                    if let PlaceStep::Index(index) = step {
                        rename_expr(index, renames);
                    }
                }
                rename_expr(value, renames);
            }
            Command::Unpack { names, value, .. } => {
                for name in names {
                    rename_var(name, renames);
                }
                rename_expr(value, renames);
            }
            Command::Capture {
                name, arguments, ..
            } => {
                rename_var(name, renames);
                for argument in arguments {
                    rename_expr(argument, renames);
                }
            }
            Command::Oblige(expr)
            | Command::Test {
                condition: expr, ..
            }
            | Command::Fault { message: expr, .. }
            | Command::Terminate(Some(expr)) => {
                rename_expr(expr, renames);
            }
            Command::Decide {
                mode,
                operation,
                arguments,
                arms,
                ..
            } => {
                // The core stores the set variable in the operation slot of next.
                if *mode == CallMode::AwaitNext {
                    rename_var(operation, renames);
                }
                for arg in arguments {
                    rename_expr(arg, renames);
                }
                for arm in arms {
                    for name in &mut arm.names {
                        rename_var(name, renames);
                    }
                }
            }
            Command::First { operands, .. } => {
                for operand in operands {
                    if operand.mode == CallMode::AwaitNext {
                        rename_var(&mut operand.operation, renames);
                    }
                    for arg in &mut operand.arguments {
                        rename_expr(arg, renames);
                    }
                    for arm in &mut operand.arms {
                        for name in &mut arm.names {
                            rename_var(name, renames);
                        }
                    }
                }
            }
            Command::Loop {
                parameters,
                invariant,
                body,
                arms,
                ..
            } => {
                for param in parameters {
                    rename_expr(&mut param.initial, renames);
                    rename_var(&mut param.name, renames);
                }
                if let Some(inv) = invariant {
                    rename_expr(inv, renames);
                }
                rename_statements(body, renames);
                for arm in arms {
                    for name in &mut arm.names {
                        rename_var(name, renames);
                    }
                }
            }
            Command::Again { arguments, .. }
            | Command::Supervise { arguments, .. }
            | Command::Leave {
                payload: arguments, ..
            }
            | Command::Exit {
                payload: arguments, ..
            } => {
                for arg in arguments {
                    rename_expr(arg, renames);
                }
            }
            Command::Spawn { arguments, set, .. } => {
                for arg in arguments {
                    rename_expr(arg, renames);
                }
                rename_var(set, renames);
            }
            Command::Cancel { set } => rename_var(set, renames),
            Command::Boundary {
                body,
                captures,
                contingency,
                ..
            } => {
                rename_statements(body, renames);
                // Only the captured names cross into the contingency.
                let mut captured = HashMap::new();
                for name in captures {
                    if let Some(new_name) = renames.get(name) {
                        captured.insert(name.clone(), new_name.clone());
                        name.clone_from(new_name);
                    }
                }
                rename_statements(contingency, &captured);
            }
            Command::Impossible
            | Command::Escalate
            | Command::Terminate(None)
            | Command::Recover { .. } => {}
        }
    }
}

// A free reference, including one in a string interpolation, must stay
// unbound when the elaborator chooses a temporary's name.
fn source_identifiers(source: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut quotes = interpolation::Quotes::default();
    let mut chars = source.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let next = chars.peek().map(|(_, next)| *next);
        if quotes.program_text(ch, next) && (ch == '_' || ch.is_ascii_alphabetic()) {
            while chars
                .peek()
                .is_some_and(|(_, next)| *next == '_' || next.is_ascii_alphanumeric())
            {
                chars.next();
            }
            let end = chars.peek().map_or(source.len(), |(pos, _)| *pos);
            names.insert(source[start..end].to_owned());
        }
    }
    names
}

/// Reads a Rails (or plain-form) surface program, elaborates it into the
/// core text tree ([`syntax::Program`]), and collects surface warnings
/// (`[U5]`, `[U17]`, `[U18]`). The program is one file: an `import` needs the
/// path of the file that holds it ([`elaborate_file`]).
pub fn elaborate_with_warnings(source: &str) -> Result<Elaborated, Error> {
    elaborate_with_files("", &mut |path: &str| {
        if path.is_empty() {
            Ok(source.to_string())
        } else {
            Err("a program read from a text alone has no files to import".to_string())
        }
    })
}

/// Reads the Rails program whose entry file is `path`, with every file it
/// imports ([U21]), and elaborates it into one core program.
pub fn elaborate_file(path: &str) -> Result<Elaborated, Error> {
    elaborate_at(
        std::env::current_dir().ok().as_deref(),
        path,
        &mut |file: &str| std::fs::read_to_string(file).map_err(|error| error.to_string()),
    )
}

/// Elaborates the entry text the caller already read. Imports still
/// resolve against the entry path and come from their own files ([U21]).
pub(crate) fn elaborate_file_source(path: &str, source: &str) -> Result<Elaborated, Error> {
    elaborate_at(std::env::current_dir().ok().as_deref(), path, &mut |file| {
        if file == path {
            Ok(source.to_string())
        } else {
            std::fs::read_to_string(file).map_err(|error| error.to_string())
        }
    })
}

/// [`elaborate_file`] with the files read by `read`, which is given the path
/// of each file as [U21] makes it from the entry and the imports.
/// The reader runs on a stack of its own ([`on_stack`], [G13]).
pub fn elaborate_with_files(
    entry: &str,
    read: &mut (dyn FnMut(&str) -> Result<String, String> + Send),
) -> Result<Elaborated, Error> {
    elaborate_at(None, entry, read)
}

fn elaborate_at(
    directory: Option<&std::path::Path>,
    entry: &str,
    read: &mut (dyn FnMut(&str) -> Result<String, String> + Send),
) -> Result<Elaborated, Error> {
    on_stack(|| {
        let files = modules::load(directory, entry, read)?;
        let merged = modules::merge(files)?;
        let origins = merged.origins.clone();
        elaborate_decls(merged).map_err(|error| Error {
            message: origins.shown_message(&error.message),
            ..error
        })
    })
}

fn elaborate_decls(merged: modules::Merged) -> Result<Elaborated, Error> {
    let modules::Merged {
        decls: placed,
        ordering_modules,
        source_names,
        renamed,
        interface_aliases,
        surface_names,
        mut origins,
    } = merged;
    let (mut files, mut top_decls): (Vec<Option<String>>, Vec<TopDecl>) =
        placed.into_iter().unzip();
    let mut surface_names = surface_names;
    let mut trait_types = TraitTypes {
        data: written_fields(&top_decls),
        later: Vec::new(),
        captures: Vec::new(),
    };
    let payloads_of: HashMap<String, Vec<Parameter>> = top_decls
        .iter()
        .filter_map(|decl| match decl {
            TopDecl::Outcome(outcome) => Some((
                outcome.name.clone(),
                outcome
                    .alternatives
                    .iter()
                    .flat_map(|alternative| alternative.alt.fields.iter())
                    .cloned()
                    .collect(),
            )),
            _ => None,
        })
        .collect();

    // [U24]: a generic declaration is a template, which only its instances
    // elaborate; a written type `S<τ̄>` of any other names an instance.
    let mut instances = generics::Instances::default();
    let mut templates = generics::take_templates(&mut instances, &top_decls, &files)?;
    // Before indexed exchange joined the prelude, an entry template named
    // swap already emitted swap⟨τ⟩. Its internal template must now be
    // qualified for method lookup, but its closed names stay distinct.
    if let Some(local) = renamed.get("swap") {
        instances.keep_instance_base(local, "swap");
    }
    let within_files = |files: &[Option<String>], index: usize, error: Error| {
        error.within(files[index].as_deref())
    };
    for (index, decl) in top_decls.iter_mut().enumerate() {
        if !templates[index] {
            instances
                .close(decl)
                .map_err(|error| within_files(&files, index, error))?;
        }
    }

    // [G11], [U25]: the trait of the prelude and those of the program, then
    // the implementations, each of whose controls is a control of the
    // program, `t⟨τ⟩.m`, in the file of the implementation. A decision on
    // one is a site named `m` ([U1]).
    instances.add_prelude()?;
    let names = generics::TraitNames::collect(&top_decls);
    for (index, decl) in top_decls.iter().enumerate() {
        if let TopDecl::Trait(declaration) = decl {
            instances
                .add_trait(declaration, &names)
                .map_err(|error| within_files(&files, index, error))?;
        }
    }
    // [W16]: and no signature of a control of a trait holds a cell, in a
    // parameter or in a payload, a payload of an outcome it names
    // included: generic code takes such a control for a function of the
    // values it is given, which one that opened a cell would not be.
    for (index, decl) in top_decls.iter().enumerate() {
        let TopDecl::Trait(declaration) = decl else {
            continue;
        };
        let parameters = trait_parameters(&declaration.items);
        for item in &declaration.items {
            let TraitItem::Control(control) = item else {
                continue;
            };
            let mut signature: Vec<(&str, &Parameter, &[String])> = control
                .parameters
                .iter()
                .map(|parameter| ("parameter", parameter, parameters.as_slice()))
                .collect();
            if let SurfaceContract::Entries(entries) = &control.contract {
                for entry in entries {
                    match entry {
                        SurfaceContractEntry::Alt(alternative, _) => signature.extend(
                            alternative
                                .fields
                                .iter()
                                .map(|field| ("payload field", field, parameters.as_slice())),
                        ),
                        SurfaceContractEntry::Group(group, _)
                        | SurfaceContractEntry::Named(group, _) => signature.extend(
                            payloads_of
                                .get(group.as_str())
                                .into_iter()
                                .flatten()
                                .map(|field| ("payload field", field, &[][..])),
                        ),
                    }
                }
            }
            for (what, held, local) in signature {
                trait_types
                    .check(&held.ty, local, index, control.line, || {
                        format!(
                            "the {what} `{}` of the control `{}` of the trait `{}` has the type",
                            held.name, control.name, declaration.name,
                        )
                    })
                    .map_err(|error| within_files(&files, index, error))?;
            }
        }
    }
    // Check implementations against the declarations in their
    // files before appending any generated method to the program.
    let mut methods = Vec::new();
    for (index, decl) in top_decls.iter().enumerate() {
        if let TopDecl::Implement(implementation) = decl {
            let made = instances
                .add_implementation(implementation, &names, |what, ty, line| {
                    trait_types.check(ty, &[], index, line, || what.to_string())
                })
                .map_err(|error| within_files(&files, index, error))?;
            methods.push((index, made));
        }
    }
    for (index, decl) in top_decls.iter().enumerate() {
        if let TopDecl::Implement(implementation) = decl {
            instances
                .check_associated_kinds(implementation)
                .map_err(|error| within_files(&files, index, error))?;
        }
    }
    let mut conformance = Vec::new();
    for (index, made) in methods {
        for (signature, control) in made {
            let written = signature.name.clone();
            origins.implemented_in(&control.name, files[index].as_deref());
            surface_names.insert(control.name.clone(), written);
            conformance.push((top_decls.len(), signature, control.clone()));
            files.push(files[index].clone());
            templates.push(false);
            top_decls.push(TopDecl::Control(control));
        }
    }
    let within = |index: usize, error: Error| error.within(files[index].as_deref());

    let instances = Rc::new(instances);
    let mut elaborator = Elaborator {
        source_names: Rc::new(source_names),
        surface_names,
        structs: HashMap::new(),
        variants: HashMap::new(),
        resources: HashSet::new(),
        boundaries: HashMap::new(),
        outcomes: HashMap::new(),
        outcome_statuses: HashMap::new(),
        process_statuses: HashMap::new(),
        functions: HashMap::new(),
        controls: HashMap::new(),
        contracts: HashMap::new(),
        resolving_auto: HashSet::new(),
        elaborated_controls: HashMap::new(),
        warnings: Vec::new(),
        bounds: HashMap::new(),
        method_bounds: HashMap::new(),
        unmarked: HashSet::new(),
        instances: Rc::clone(&instances),
        early: Vec::new(),
    };
    for (index, decl) in top_decls.iter().enumerate() {
        elaborator
            .declare(decl)
            .map_err(|error| within(index, error))?;
    }

    // Resolve all written contracts first so callers see them regardless of
    // declaration order.
    for (index, decl) in top_decls.iter().enumerate() {
        elaborator
            .declare_contract(decl)
            .map_err(|error| within(index, error))?;
    }
    for (index, signature, control) in &conformance {
        elaborator
            .check_conformance(signature, control)
            .map_err(|error| within(*index, error))?;
    }
    // The instances that the written types of the declarations name are
    // declared before any body is elaborated, so that a body reads a value
    // of one as the struct or variant it is (RS21).
    let named = declare_pending(&mut elaborator, &instances, &[], &within)?;
    infer_templates(&top_decls, &mut elaborator, &within)?;

    let policies = policies::declared(&top_decls);
    let mut declarations = Vec::new();
    let bodies = top_decls
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !templates[*index])
        .chain(named);
    for (index, decl) in bodies {
        if let Some(declaration) = elaborator
            .elaborate_top(decl)
            .map_err(|error| within(index, error))?
        {
            declarations.push(declaration);
        }
    }
    for (index, decl) in std::mem::take(&mut elaborator.early) {
        if let Some(declaration) = elaborator
            .elaborate_top(decl)
            .map_err(|error| within(index, error))?
        {
            declarations.push(declaration);
        }
    }

    if instances.is_empty() {
        trait_types.finish(&declarations, &files, &elaborator)?;
        // [F3]: The effect of a private defined control is inferred as the
        // union of the effects of the operations it calls.
        infer_private_effects(&mut declarations, &HashMap::new());
        let mut program = Program { declarations };
        elaborator.elaborate_policies(policies, &mut program, &instances, &within)?;
        let warnings = shown_warnings(&mut elaborator, &origins);
        let process_statuses = std::mem::take(&mut elaborator.process_statuses);
        drop(elaborator);
        return Ok(Elaborated {
            process_statuses,
            program,
            templates: None,
            guarded_merges: Default::default(),
            warnings,
            renamed,
            interface_aliases,
            instances: sole(instances),
            origins: Arc::new(origins),
        });
    }

    // The instances that the uses of the generic declarations name ([U24]).
    let (mut program, resolved) =
        make_instances(&mut elaborator, &instances, declarations, &within)?;
    trait_types.finish(&program.declarations, &files, &elaborator)?;
    // Capture the closed controls before either the surface tree or a typed
    // copy is exposed. make_instances already resolves this exact program.
    let guarded_merges = resolved
        .map(|resolved| {
            let names = ordering_modules
                .iter()
                .flat_map(|module| instances.merge_instances(module));
            crate::typed::guarded_merge::GuardedMerges::from_standard(&resolved, names)
        })
        .unwrap_or_default();
    // Section 4 of the core: each generic declaration is checked once,
    // against its bounds, as its abstract instance, in a program of its own
    // beside the one that runs ([T1a]).
    elaborator.instances = Rc::default();
    let mut instances = sole(instances);
    let (types, witnesses) = instances.abstract_instances()?;
    let instances = Rc::new(instances);
    elaborator.instances = Rc::clone(&instances);
    // Policies are of the closed program (section 7.9), and have no part in
    // that one.
    let mut base = program.declarations.clone();
    elaborator.elaborate_policies(policies, &mut program, &instances, &within)?;
    for decl in types
        .into_iter()
        .chain(witnesses.into_iter().map(TopDecl::Control))
    {
        elaborator.declare(&decl)?;
        elaborator.declare_contract(&decl)?;
        base.extend(elaborator.elaborate_top(decl)?);
    }
    let (templates, _) = make_instances(&mut elaborator, &instances, base, &within)?;
    let warnings = shown_warnings(&mut elaborator, &origins);
    let process_statuses = std::mem::take(&mut elaborator.process_statuses);
    drop(elaborator);
    Ok(Elaborated {
        process_statuses,
        program,
        templates: Some(templates),
        guarded_merges,
        warnings,
        renamed,
        interface_aliases,
        instances: sole(instances),
        origins: Arc::new(origins),
    })
}

/// The warnings of the reader, each once and about the control as the entry
/// file names it. A generic control is read once for each of its instances
/// ([U24]) and gives its warnings each time.
fn shown_warnings(elaborator: &mut Elaborator, origins: &Origins) -> Vec<Warning> {
    let mut shown: Vec<Warning> = Vec::new();
    for mut warning in std::mem::take(&mut elaborator.warnings) {
        let name = &warning.control;
        let template = match name.ends_with('⟩') {
            true => name.split('⟨').next().unwrap_or(name),
            false => name,
        };
        warning.control = origins.shown(template);
        if !shown.contains(&warning) {
            shown.push(warning);
        }
    }
    shown
}

/// Bind the receiver of each method before two parameters can become
/// the same type ([U20], RS58). Use the same abstract bodies and witnesses
/// as [T1a]. Carry out the method choices and the inferred signatures
/// in terms of the declared parameters. Keep the instances private.
fn infer_templates(
    declarations: &[TopDecl],
    elaborator: &mut Elaborator,
    within: &dyn Fn(usize, Error) -> Error,
) -> Result<(), Error> {
    let mut inferred = declarations
        .iter()
        .enumerate()
        .filter_map(|(index, decl)| match decl {
            TopDecl::Control(c)
                if !c.generics.is_empty() && matches!(c.contract, SurfaceContract::Auto) =>
            {
                Some((index, c))
            }
            _ => None,
        })
        .peekable();
    if inferred.peek().is_none() && !elaborator.instances.has_bounded_controls() {
        return Ok(());
    }
    let mut trial = elaborator.clone();
    let mut instances = (*trial.instances).clone();
    let (types, witnesses) = instances.abstract_instances()?;
    let instances = Rc::new(instances);
    trial.instances = Rc::clone(&instances);
    for decl in types
        .into_iter()
        .chain(witnesses.into_iter().map(TopDecl::Control))
    {
        trial.declare(&decl)?;
        trial.declare_contract(&decl)?;
    }
    let pending = declare_pending(&mut trial, &instances, &[], within)?;
    for (index, control) in inferred {
        let signature = trial
            .ensure_contract(&control.name, control.line)
            .map_err(|error| within(index, error))?;
        elaborator.contracts.insert(control.name.clone(), signature);
    }
    for (index, decl) in pending {
        if let TopDecl::Control(c) = &decl
            && !matches!(c.contract, SurfaceContract::Auto)
            && trial.bounds.contains_key(&c.name)
            && !trial.unmarked.contains(&c.name)
        {
            trial
                .elaborate_top(decl)
                .map_err(|error| within(index, error))?;
        }
    }
    elaborator.method_bounds = trial.method_bounds;
    Ok(())
}

/// The instances of a program that only one holder holds now.
fn sole(instances: Rc<generics::Instances>) -> generics::Instances {
    Rc::try_unwrap(instances).unwrap_or_else(|shared| (*shared).clone())
}

/// The program of `declarations` with the instances that its uses of the
/// generic declarations name, made until `resolve` names no new one
/// ([U24]). A resolution that fails for another reason is reported by the
/// caller's.
fn make_instances(
    elaborator: &mut Elaborator,
    instances: &generics::Instances,
    declarations: Vec<Declaration>,
    within: &dyn Fn(usize, Error) -> Error,
) -> Result<(Program, Option<crate::typed::Program>), Error> {
    let mut made = Vec::new();
    loop {
        // Every instance named so far is declared before any is elaborated,
        // so that one names the structs and variants of the others.
        let declared = declare_pending(elaborator, instances, &declarations, within)?;
        for (index, decl) in declared {
            if let Some(declaration) = elaborator
                .elaborate_top(decl)
                .map_err(|error| within(index, error))?
            {
                made.push(declaration);
            }
        }
        for (index, decl) in std::mem::take(&mut elaborator.early) {
            if let Some(declaration) = elaborator
                .elaborate_top(decl)
                .map_err(|error| within(index, error))?
            {
                made.push(declaration);
            }
        }
        let mut all = declarations.clone();
        all.extend(made.iter().cloned());
        infer_private_effects(&mut all, &instances.aliases());
        let program = Program { declarations: all };
        let resolved = resolve::resolve_with(&program, instances);
        if !instances.has_pending() {
            #[cfg(debug_assertions)]
            if let Ok(resolved) = &resolved {
                instances.assert_kinds(resolved);
            }
            return Ok((program, resolved.ok()));
        }
    }
}

/// Makes and declares every instance named so far and not yet made ([U24]),
/// each with its contract, before any of them is elaborated, so that one
/// names the structs and variants of the others. Gives each with the index
/// of its template.
fn declare_pending(
    elaborator: &mut Elaborator,
    instances: &generics::Instances,
    declarations: &[Declaration],
    within: &dyn Fn(usize, Error) -> Error,
) -> Result<Vec<(usize, TopDecl)>, Error> {
    let mut declared = Vec::new();
    while let Some((name, definition, arguments)) = instances.next_pending() {
        let index = definition.index;
        let template = definition.name();
        if instances.count() > generics::MAX_INSTANCES {
            return Err(within(
                index,
                Error {
                    line: line_of_decl(template, declarations),
                    clause: "U24",
                    message: format!(
                        "the program needs more than {} instances of generic declarations, the last of `{template}`",
                        generics::MAX_INSTANCES
                    ),
                },
            ));
        }
        let (decl, bounds) = instances
            .instantiate(&name, definition, &arguments)
            .map_err(|error| within(index, error))?;
        if definition.callable() {
            if !generics::is_abstract(template, &arguments) {
                elaborator.unmarked.insert(name.clone());
            }
            if !bounds.is_empty() {
                elaborator.bounds.insert(name.clone(), bounds);
            }
        }
        elaborator
            .declare(&decl)
            .and_then(|()| elaborator.declare_contract(&decl))
            .map_err(|error| within(index, error))?;
        declared.push((index, decl));
    }
    Ok(declared)
}

/// Whether the type `caller` can be the type `callee` of a declaration with
/// the type parameters `parameters` once they are replaced ([U24]): each
/// parameter, and each associated type `p.x` of one ([U20]), stands for any
/// type, and `S<τ̄>` for any instance of `S`.
fn same_up_to_parameters(caller: &Type, callee: &Type, parameters: &[String]) -> bool {
    match (caller, callee) {
        (_, Type::Named(name)) if parameters.iter().any(|p| p == name) => true,
        (_, Type::Named(name))
            if name
                .split_once('.')
                .is_some_and(|(head, _)| parameters.iter().any(|p| p == head)) =>
        {
            true
        }
        (Type::Named(instance), Type::Applied(name, _)) => {
            instance.starts_with(&format!("{name}⟨"))
        }
        (Type::Vector(a), Type::Vector(b)) => same_up_to_parameters(a, b, parameters),
        (Type::Ref(m, a), Type::Ref(n, b)) => m == n && same_up_to_parameters(a, b, parameters),
        (Type::Map(ak, av), Type::Map(bk, bv)) => {
            same_up_to_parameters(ak, bk, parameters) && same_up_to_parameters(av, bv, parameters)
        }
        _ => caller == callee,
    }
}

/// The line of the first declaration that calls `template`, for an error
/// about its instances; 1 where there is none.
fn line_of_decl(template: &str, declarations: &[Declaration]) -> u32 {
    declarations
        .iter()
        .find_map(|declaration| match declaration {
            Declaration::Control(control) => {
                let mut callees = Vec::new();
                collect_called_operations(&control.body, &mut callees);
                callees
                    .iter()
                    .any(|callee| callee == template)
                    .then_some(control.line)
            }
            _ => None,
        })
        .unwrap_or(1)
}

impl Elaborator {
    /// Records a declaration of the program, so that the elaboration of any
    /// other sees it.
    fn declare(&mut self, decl: &TopDecl) -> Result<(), Error> {
        match decl {
            TopDecl::Blank
            | TopDecl::Comment(_)
            | TopDecl::Import(_)
            | TopDecl::Trait(_)
            | TopDecl::Implement(_)
            | TopDecl::AssociatedType(..)
            | TopDecl::Policy(_)
            | TopDecl::Require(_) => {}
            TopDecl::Struct(st, ..) => {
                self.structs.insert(st.name.clone(), st.clone());
            }
            TopDecl::Variant(var) => {
                self.variants.insert(
                    var.name.clone(),
                    var.constructors.iter().map(|c| c.ctor.clone()).collect(),
                );
            }
            TopDecl::Resource(res, _) => {
                self.resources.insert(res.name.clone());
            }
            TopDecl::Boundary(bnd) => {
                self.boundaries.insert(bnd.name.clone(), bnd.clone());
            }
            TopDecl::Outcome(outcome) => {
                let mut seen = HashSet::new();
                for oa in &outcome.alternatives {
                    if !seen.insert(&oa.alt.name) {
                        return fail(
                            outcome.line,
                            "G2",
                            format!(
                                "the outcome `{}` lists `{}` twice",
                                outcome.name, oa.alt.name
                            ),
                        );
                    }
                }
                for oa in &outcome.alternatives {
                    if let Some(digits) = &oa.status {
                        let status = digits.parse::<u8>().map_err(|_| Error {
                            line: oa.line,
                            clause: "G4",
                            message: "a process exit status must be between 0 and 255".into(),
                        })?;
                        self.outcome_statuses
                            .entry(outcome.name.clone())
                            .or_default()
                            .push((oa.alt.name.clone(), status));
                    }
                }
                let alts: Vec<Alternative> = outcome
                    .alternatives
                    .iter()
                    .map(|oa| oa.alt.clone())
                    .collect();
                if self.outcomes.insert(outcome.name.clone(), alts).is_some() {
                    return fail(
                        outcome.line,
                        "G2",
                        format!("the outcome `{}` is declared twice", outcome.name),
                    );
                }
            }
            TopDecl::Function(function, ..) => {
                self.functions
                    .insert(function.name.clone(), function.result.clone());
            }
            TopDecl::Control(control) => {
                self.controls.insert(control.name.clone(), control.clone());
            }
        }
        Ok(())
    }

    /// Resolves the written contract of a control.
    fn declare_contract(&mut self, decl: &TopDecl) -> Result<(), Error> {
        if let TopDecl::Control(control) = decl
            && let SurfaceContract::Entries(entries) = &control.contract
        {
            let resolved = self.resolve_written_contract(entries, control.line)?;
            // Defaults come from the groups named by the final written contract.
            // A nested call, including one forwarded by an auto control, is independent.
            let statuses: HashMap<_, _> = resolved
                .groups
                .iter()
                .filter_map(|group| self.outcome_statuses.get(group))
                .flatten()
                .cloned()
                .collect();
            if !statuses.is_empty() {
                self.process_statuses.insert(control.name.clone(), statuses);
            }
            self.contracts.insert(control.name.clone(), resolved);
        }
        Ok(())
    }

    /// The core declaration of a declaration that is not generic.
    fn elaborate_top(&mut self, decl: TopDecl) -> Result<Option<Declaration>, Error> {
        Ok(Some(match decl {
            TopDecl::Blank
            | TopDecl::Comment(_)
            | TopDecl::Import(_)
            | TopDecl::Trait(_)
            | TopDecl::Implement(_)
            | TopDecl::AssociatedType(..)
            // [`Elaborator::elaborate_policies`] reads them, and what a
            // resource keeps, once every instance is made.
            | TopDecl::Policy(_)
            | TopDecl::Require(_) => return Ok(None),
            TopDecl::Struct(st, ..) => Declaration::Struct(st),
            TopDecl::Variant(var) => Declaration::Variant(VariantDecl {
                name: var.name,
                public: var.public,
                is_copy: var.is_copy,
                constructors: var.constructors.into_iter().map(|c| c.ctor).collect(),
                line: var.line,
            }),
            TopDecl::Resource(res, _) => Declaration::Resource(ResourceDecl {
                keeps: Vec::new(),
                ..res
            }),
            TopDecl::Outcome(outcome) => Declaration::Outcome(CoreOutcomeDecl {
                name: outcome.name,
                public: outcome.public,
                alternatives: outcome.alternatives.into_iter().map(|oa| oa.alt).collect(),
                line: outcome.line,
            }),
            TopDecl::Boundary(bnd) => Declaration::Boundary(self.elaborate_boundary(&bnd)?),
            TopDecl::Function(function, ..) => Declaration::Function(function),
            TopDecl::Control(control) => {
                Declaration::Control(match self.elaborated_controls.remove(&control.name) {
                    Some(cached) => cached,
                    None => self.elaborate_control(&control)?,
                })
            }
        }))
    }
}

/// Reads a Rails (or plain-form) surface program and elaborates it into the
/// core text tree ([`syntax::Program`]).
pub fn elaborate(source: &str) -> Result<Program, Error> {
    Ok(elaborate_with_warnings(source)?.program)
}

// ---------------------------------------------------------------------------
// Stage 4: Canonical Rails formatter ([G10])
// ---------------------------------------------------------------------------

// The semantic tree drops trailing comments and trivia between arms. Keep the
// source positions of printed nodes so this trivia follows its syntax when
// plain braces become rails or a header changes its number of lines.
#[derive(Default)]
struct FormatLines<'s> {
    source: &'s [&'s str],
    text: Vec<String>,
    // Pairs of zero-based source and output lines, in print order.
    starts: Vec<(usize, usize)>,
    // The columns that stand before each line where it is printed: the rail
    // of a trait or an implementation and its space.
    inset: usize,
    // The output lines after the first line of a statement the formatter
    // wrapped: no comment goes before one of them.
    continued: BTreeSet<usize>,
}

impl FormatLines<'_> {
    /// The width of a line here (section 3).
    fn width(&self) -> usize {
        WIDTH - self.inset
    }

    /// Continue a declaration head at an authored or width-induced break.
    fn continue_head(&mut self, current: &mut String, written: Option<u32>) {
        self.push(std::mem::take(current));
        if let Some(line) = written {
            self.mark(line);
        } else {
            self.continued.insert(self.text.len());
        }
        current.push_str("    ");
    }

    fn extend_wrapped(&mut self, wrapped: Vec<String>) {
        self.continued
            .extend(self.text.len() + 1..self.text.len() + wrapped.len());
        self.text.extend(wrapped);
    }

    /// The head of a declaration whose parameter list does not fit in `width`
    /// columns, as the corpus writes it ([Y1]): `open` ends with `(`, the
    /// parameters fill lines indented by four spaces, and the caller goes on
    /// from a `)` in the first column. A parameter whose entry in `breaks` is
    /// true, as its author wrote it, begins a line.
    fn wrapped_params(
        &mut self,
        open: &str,
        parameters: &[Parameter],
        width: usize,
        breaks: &[ParameterLayout],
    ) -> Vec<String> {
        let mut lines = vec![open.to_string()];
        let mut current = String::new();
        for (index, parameter) in parameters.iter().enumerate() {
            let mut piece = format_param(parameter);
            if index + 1 < parameters.len() {
                piece.push(',');
            }
            let layout = breaks.get(index);
            let written_name = layout.and_then(|part| part.name).is_some();
            let split_field = layout.is_some_and(|part| part.colon.is_some() || part.ty.is_some())
                || 4 + piece.chars().count() > width;
            let fits_current = !current.is_empty()
                && !written_name
                && !split_field
                && current.chars().count() + 1 + piece.chars().count() <= width;
            let position =
                self.text.len() + lines.len() + usize::from(!current.is_empty() && !fits_current);
            if let Some(part) = layout {
                self.mark_at(part.line, position);
            }
            if split_field {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                for (offset, (line, source)) in continued_field(
                    parameter,
                    index + 1 < parameters.len(),
                    4,
                    width,
                    layout,
                    None,
                )
                .into_iter()
                .enumerate()
                {
                    if let Some(line) = source {
                        self.mark_at(line, position + offset);
                    } else if offset > 0 {
                        self.continued.insert(position + offset);
                    }
                    lines.push(line);
                }
            } else if current.is_empty() {
                current = format!("    {piece}");
            } else if fits_current {
                current.push(' ');
                current.push_str(&piece);
            } else {
                lines.push(std::mem::take(&mut current));
                current = format!("    {piece}");
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        lines
    }

    /// Keep a call argument that began a [Y8] continuation at the start of
    /// a line. Read only the physical lines belonging to this statement.
    fn push_statement(&mut self, line: u32, prefix: &str, content: &str, written: Option<&str>) {
        let mut wrapped = wrap_line(prefix, content, self.width());
        if let Some(source) = written {
            keep_list_breaks(source, prefix, &mut wrapped, self.width());
        } else {
            self.keep_written(line, Marker::None, prefix, &mut wrapped);
        }
        self.extend_wrapped(wrapped);
    }

    fn keep_written(&self, line: u32, marker: Marker, prefix: &str, wrapped: &mut Vec<String>) {
        let start = line as usize - 1;
        if let Some((raw, tail)) = self
            .source
            .get(start..)
            .and_then(|lines| lines.split_first())
            && let Some(next) = tail.first()
            && let Ok(next) = parse_rail_line(line + 1, next)
            && next.indented
            && !next.content.is_empty()
            && let Ok(head) = parse_rail_line(line, raw)
            && head.marker == marker
            && head.segments == next.segments
        {
            let mut written = format!("{}\n{}", head.content, next.content);
            for (offset, raw) in tail[1..].iter().enumerate() {
                let Ok(part) = parse_rail_line(line + 2 + offset as u32, raw) else {
                    break;
                };
                if !part.indented
                    || part.content.is_empty()
                    || part.segments != head.segments
                    || part.marker != Marker::None
                {
                    break;
                }
                written.push('\n');
                written.push_str(&part.content);
            }
            keep_list_breaks(&written, prefix, wrapped, self.width());
        }
    }

    /// Keep the junction on the first physical line. A continuation uses the
    /// same body rail, with spaces in the junction's columns ([Y7], [Y8]).
    fn arm_lines(
        &self,
        arm: &SurfaceArm,
        prefix: &str,
        marker: &str,
        head: &str,
        tail: &str,
    ) -> Vec<String> {
        let indent = format!("{prefix}  ");
        let mut wrapped = wrap_content(&indent, &format!("{head}{tail}"), self.width(), true);
        if tail.trim_start().starts_with("→ ")
            && wrapped
                .iter()
                .any(|line| line.chars().count() > self.width())
        {
            wrapped = wrap_content(&indent, head, self.width(), true);
            wrapped.extend(wrap_content(
                &format!("{indent}    "),
                tail.trim_start(),
                self.width(),
                true,
            ));
        }
        let junction = if marker == "└" {
            Marker::ArmLast
        } else {
            Marker::ArmMid
        };
        let written = if tail.trim() == "→" {
            &arm.written_head
        } else {
            &arm.written
        };
        if let Some(source) = written {
            keep_list_breaks(source, &indent, &mut wrapped, self.width());
        } else {
            self.keep_written(arm.line, junction, &indent, &mut wrapped);
        }
        wrapped[0].replace_range(prefix.len()..indent.len(), &format!("{marker} "));
        wrapped
    }

    fn mark(&mut self, line: u32) {
        self.mark_at(line, self.text.len());
    }

    fn mark_at(&mut self, line: u32, output_line: usize) {
        let start = (line as usize - 1, output_line);
        if let Some(last) = self.starts.last_mut() {
            if start.0 == last.0 && start.1 > last.1 {
                // A trailing comment follows the last construct on its source line.
                *last = start;
                return;
            }
            if start.0 <= last.0 || start.1 <= last.1 {
                return;
            }
        }
        self.starts.push(start);
    }

    /// The source line marked last goes on to the line about to be pushed,
    /// so that its trailing comment follows its last construct there.
    fn carry_trailing(&mut self) {
        if let Some(&(source, _)) = self.starts.last() {
            self.mark_at(source as u32 + 1, self.text.len());
        }
    }

    fn push(&mut self, text: String) {
        self.text.push(text);
    }

    fn with_comments(mut self) -> Vec<String> {
        let source = self.source;
        let end = self.text.len();
        if self.starts.first() != Some(&(0, 0)) {
            self.starts.insert(0, (0, 0));
        }
        self.starts.push((source.len(), end));
        let mut before = vec![Vec::new(); end + 1];
        for pair in self.starts.windows(2) {
            let ((first, mut out), (until, limit)) = (pair[0], pair[1]);
            for (offset, raw) in source[first..until].iter().enumerate() {
                let (code, comment) = split_comment(raw);
                if let Some(comment) = comment {
                    let own_line = empty_rail(code);
                    if own_line && out < limit && split_comment(&self.text[out]).1 == Some(comment)
                    {
                        // A comment represented by its own tree node, including //! directives.
                        out += 1;
                        continue;
                    }
                    if own_line || out == limit {
                        // A statement that the formatter wrapped is printed on
                        // more lines than it was written on: the comment goes
                        // after it.
                        while out < limit && self.continued.contains(&out) {
                            out += 1;
                        }
                        let next = self.text.get(out).map(String::as_str).unwrap_or("");
                        before[out].push(format!("{}┄{comment}", comment_prefix(next)));
                        continue;
                    }
                    // A final trailing comment belongs after the last token
                    // of a statement even if the formatter introduces lines.
                    let final_token = source[first + offset + 1..until]
                        .iter()
                        .all(|raw| empty_rail(strip_comment(raw)));
                    if final_token && out + 1 < limit && self.continued.contains(&(out + 1)) {
                        while out + 1 < limit && self.continued.contains(&(out + 1)) {
                            out += 1;
                        }
                    }
                    if final_token
                        && self.continued.contains(&out)
                        && self.text[out].chars().count() + 2 + comment.chars().count()
                            > self.width()
                    {
                        let next = self.text.get(out + 1).map(String::as_str).unwrap_or("");
                        before[out + 1].push(format!("{}┄{comment}", comment_prefix(next)));
                        out += 1;
                        continue;
                    }
                    self.text[out].push_str(" ┄");
                    self.text[out].push_str(comment);
                }
                out = (out + 1).min(limit);
            }
        }
        // [Y12] requires the two bodies of a named boundary to touch.
        // Plain form permits comments between them. Keep those comments at
        // the end of the work body, after any comment on its closing brace.
        for header in 1..end {
            if !before[header].is_empty() && self.text[header].starts_with("contingency(") {
                let close = header - 1;
                if let Some(comment) = split_comment(&self.text[close]).1 {
                    before[close].push(format!("│ ┄{comment}"));
                    self.text[close] = "╵".to_owned();
                }
                for comment in std::mem::take(&mut before[header]) {
                    before[close].push(format!("│ {comment}"));
                }
            }
        }
        let mut result = Vec::new();
        for (mut comments, line) in before
            .into_iter()
            .zip(self.text.into_iter().map(Some).chain([None]))
        {
            result.append(&mut comments);
            if let Some(line) = line {
                if line.contains('\n') && line.starts_with(['│', '║', '┆', '╞', '╠', '├', '└'])
                {
                    let (joined, inner_comments) = interpolation::on_one_rail(&line);
                    for comment in inner_comments {
                        result.push(format!("{}┄{comment}", comment_prefix(&joined)));
                    }
                    result.push(joined);
                } else {
                    result.push(line);
                }
            }
        }
        result
    }
}

fn empty_rail(code: &str) -> bool {
    code.chars()
        .all(|c| c.is_whitespace() || matches!(c, '│' | '║' | '┆'))
}

/// The prefix of a comment line before the line `next`: the rails of `next`,
/// and where its content begins with white space (a continuation, [Y8]),
/// that white space too. A rail is `│`, `║` or `┆` and a space, and two
/// spaces stand for a finished arm rail only before `┆` ([Y2]); so the `│`
/// of a signature's line `    │ cancelled` is content, and the comment stands
/// at its indentation.
fn comment_prefix(next: &str) -> String {
    let chars: Vec<char> = next.chars().collect();
    let mut at = 0;
    loop {
        if at < chars.len()
            && matches!(chars[at], '│' | '║' | '┆')
            && chars.get(at + 1).is_none_or(|c| *c == ' ')
        {
            at = (at + 2).min(chars.len());
        } else if chars.get(at..at + 3) == Some(&[' ', ' ', '┆']) {
            at += 2;
        } else {
            break;
        }
    }
    while chars.get(at) == Some(&' ') {
        at += 1;
    }
    let n: usize = chars[..at].iter().map(|c| c.len_utf8()).sum();
    let (rail, rest) = next.split_at(n);
    if rail.is_empty() && (rest.starts_with(')') || rest == "}") {
        // A closing delimiter in the first column goes on with a head whose fields are
        // wrapped ([Y1]); a comment in the first column would end the head
        // ([Y8]), so it stands where the parameters do.
        "    ".to_string()
    } else if rest.starts_with('╵') || rest.starts_with("╞═") {
        format!("{rail}│ ")
    } else if rest.starts_with("╠═") {
        format!("{rail}║ ")
    } else if !rail.is_empty() && !rail.ends_with(' ') {
        format!("{rail} ")
    } else {
        rail.to_string()
    }
}

/// Formats a Rails, word-form or plain-form surface program into canonical
/// Rails glyph text ([G10]).
pub fn format(source: &str) -> Result<String, Error> {
    // Reject invalid programs before formatting so `format` only formats valid
    // surface text. The formatter runs on a stack of its own, as the reader
    // does ([G13]).
    let _ = elaborate(source)?;
    on_stack(|| format_checked(source, LocalCalls::default()))
}

/// [`format`] for the entry file of a program at `path`, which may import
/// others ([U21]); the program is read whole before the file is formatted.
pub fn format_file(path: &str) -> Result<String, Error> {
    format_at(std::env::current_dir().ok().as_deref(), path, &mut |file| {
        std::fs::read_to_string(file).map_err(|error| error.to_string())
    })
}

/// Formats a file whose entry text the caller already has. Its imports
/// are read relative to `path`, as for [`format_file`].
pub fn format_file_source(path: &str, source: &str) -> Result<String, Error> {
    let hosts = LocalCalls::hosts(&elaborate_file_source(path, source)?.program);
    on_stack(|| format_checked(source, hosts))
}

/// Formats the entry of a program with files supplied by its caller. The
/// formatter uses the same entry text that was elaborated with its imports.
pub fn format_with_files(
    entry: &str,
    read: &mut (dyn FnMut(&str) -> Result<String, String> + Send),
) -> Result<String, Error> {
    format_at(None, entry, read)
}

fn format_at(
    directory: Option<&std::path::Path>,
    entry: &str,
    read: &mut (dyn FnMut(&str) -> Result<String, String> + Send),
) -> Result<String, Error> {
    let mut entry_source = None;
    let elaborated = elaborate_at(directory, entry, &mut |path| {
        let text = read(path)?;
        if path == entry {
            entry_source = Some(text.clone());
        }
        Ok(text)
    })?;
    let source = entry_source.expect("the module reader read the entry");
    let hosts = LocalCalls::hosts(&elaborated.program);
    drop(elaborated);
    on_stack(|| format_checked(&source, hosts))
}

#[derive(Default)]
struct FormatSource {
    /// Each string literal's value and the spelling between its quotes.
    strings: Vec<(String, String)>,
}

thread_local! {
    static LOCAL_CALLS: std::cell::Cell<LocalCalls> = std::cell::Cell::default();
    static FORMAT_IMPORTS: std::cell::RefCell<HashSet<String>> = std::cell::RefCell::default();
    static FORMAT_SOURCE: std::cell::RefCell<Option<FormatSource>> = const { std::cell::RefCell::new(None) };
    /// The text to write for a string's value, where its author wrote it
    /// otherwise than [`syntax::escape_string`] would, and wrote it so each
    /// time: `\{` and `\}` keep a brace from the interpolation that comes
    /// with the library (section 11), and the formatter keeps them (RS3,
    /// section 3).
    static KEEP_STRINGS: std::cell::RefCell<HashMap<String, Option<String>>> =
        std::cell::RefCell::new(HashMap::new());
}

/// The literal of a string as the formatter writes it: as its author wrote
/// it where [`KEEP_STRINGS`] has it, and escaped as the core text is
/// otherwise.
fn string_literal(value: &str) -> String {
    KEEP_STRINGS.with(|keep| match keep.borrow().get(value) {
        Some(Some(written)) => format!("\"{written}\""),
        _ => format!(
            "\"{}\"",
            crate::syntax::escape_string(value)
                .replace('{', "\\{")
                .replace('}', "\\}")
        ),
    })
}

impl LocalCalls {
    /// [U23] A host control in a different file hides a bare
    /// spelling throughout the program. Use the same declarations
    /// as the reader, without reopening an import.
    fn hosts(program: &Program) -> Self {
        let mut calls = Self::default();
        for decl in &program.declarations {
            if let Declaration::Control(c) = decl
                && c.external
            {
                calls.hide(&c.name);
            }
        }
        calls
    }
}

fn format_value_method(out: &mut String, receiver: &Expr, name: &str, hidden: bool) {
    if hidden
        || matches!(receiver,Expr::Name(head) if FORMAT_IMPORTS.with_borrow(|names| names.contains(head)))
    {
        format_surface_expr_prec(out, receiver, 7);
        out.push('.');
        out.push_str(name);
        out.push_str("()");
    } else {
        out.push_str(name);
        out.push('(');
        format_surface_expr_prec(out, receiver, 0);
        out.push(')');
    }
}

/// [U27] A callable parameter hides a bare spelling in its own
/// declaration only, including the body of an implementation item.
fn format_with_parameters(parameters: &[Parameter], write: impl FnOnce()) {
    LOCAL_CALLS.with(|cell| {
        let outer = cell.get();
        cell.set(outer.with_parameters(parameters));
        write();
        cell.set(outer);
    });
}

fn format_checked(source: &str, mut local: LocalCalls) -> Result<String, Error> {
    FORMAT_SOURCE.with(|source| *source.borrow_mut() = Some(FormatSource::default()));
    let parsed = parse_surface_file(source);
    let written = FORMAT_SOURCE.with(|source| {
        source
            .borrow_mut()
            .take()
            .expect("formatting the parsed source")
    });
    let parsed = parsed?;
    let mut keep: HashMap<String, Option<String>> = HashMap::new();
    for (value, text) in written.strings {
        let entry = keep.entry(value).or_insert_with(|| Some(text.clone()));
        if entry.as_deref() != Some(text.as_str()) {
            *entry = None;
        }
    }
    KEEP_STRINGS.with(|strings| *strings.borrow_mut() = keep);
    let mut aliases = HashSet::new();
    for decl in &parsed {
        match decl {
            TopDecl::Import(import) => {
                aliases.insert(import.alias.clone());
            }
            TopDecl::Function(f, ..) => local.hide(&f.name),
            TopDecl::Control(c) => local.hide(&c.name),
            _ => {}
        }
    }
    let imports = FORMAT_IMPORTS.replace(aliases);
    let outer = LOCAL_CALLS.replace(local);
    let formatted = format_parsed(source, parsed);
    LOCAL_CALLS.set(outer);
    FORMAT_IMPORTS.set(imports);
    KEEP_STRINGS.with(|strings| strings.borrow_mut().clear());
    formatted
}

fn format_parsed(source: &str, top_decls: Vec<TopDecl>) -> Result<String, Error> {
    let source_lines: Vec<_> = source.lines().collect();
    let mut lines = FormatLines {
        source: &source_lines,
        ..FormatLines::default()
    };

    for decl in &top_decls {
        match decl {
            TopDecl::Blank => {
                if lines.text.last().is_some_and(|l| !l.is_empty()) {
                    lines.push(String::new());
                }
            }
            TopDecl::Comment(c) => {
                lines.mark(c.line);
                lines.push(c.text.clone());
            }
            TopDecl::Struct(st, generics, layout) => {
                format_struct(st, generics, layout, &mut lines);
            }
            TopDecl::Variant(var) => {
                format_variant(var, &mut lines);
            }
            TopDecl::Resource(res, layout) => {
                format_resource(res, layout, &mut lines);
            }
            TopDecl::Policy(policy) => policies::format_policy(policy, &mut lines),
            TopDecl::Require(require) => policies::format_require(require, &mut lines),
            TopDecl::Boundary(bnd) => {
                format_with_parameters(&bnd.parameters, || format_boundary(bnd, &mut lines));
            }
            TopDecl::Outcome(outcome) => {
                format_outcome(outcome, &mut lines);
            }
            TopDecl::Import(import) => {
                lines.mark(import.line);
                let path = string_literal(&import.path);
                let mut head = SignatureLines::new(&mut lines, "import".to_owned());
                head.part(&path, import.path_break);
                head.pair("as", &import.alias, import.as_break, import.alias_break);
                head.finish();
            }
            TopDecl::Function(function, public, generics, layout) => {
                format_with_parameters(&function.parameters, || {
                    format_function(function, *public, generics, layout, &mut lines)
                });
            }
            TopDecl::Control(control) => {
                // A method can be a control of an imported bound [U20].
                // Keep its spelling even when the file declares no function
                // of that name.
                format_with_parameters(&control.parameters, || {
                    if control.generics.iter().any(|g| g.bound.is_some()) {
                        LOCAL_CALLS.set(LocalCalls {
                            len: true,
                            clone: true,
                            trim: true,
                            count: true,
                        });
                    }
                    format_control(control, &mut lines)
                });
            }
            TopDecl::Trait(declaration) => {
                lines.mark(declaration.line);
                let keyword = if declaration.public {
                    "pub trait"
                } else {
                    "trait"
                };
                let head = declaration
                    .head
                    .format(format!("{keyword} {}", declaration.name), &mut lines);
                lines.push(head);
                format_trait_items(&declaration.items, false, &mut lines);
                lines.push("╵".to_string());
            }
            TopDecl::Implement(implementation) => {
                lines.mark(implementation.line);
                let mut head = SignatureLines::new(&mut lines, "implement".to_owned());
                head.qualified(&implementation.trait_name, &implementation.trait_layout);
                let ty = format_surface_type(&implementation.ty);
                let layout = &implementation.target_layout;
                head.pair(
                    "for",
                    layout.first(&ty),
                    implementation.for_break,
                    layout.start,
                );
                layout.finish(&ty, &mut head.current, head.lines, 4);
                head.finish();
                format_trait_items(&implementation.items, true, &mut lines);
                lines.push("╵".to_string());
            }
            TopDecl::AssociatedType(..) => {
                unreachable!("an associated type is read within a trait or an implementation")
            }
        }
    }

    while lines.text.last().is_some_and(|l| l.is_empty()) {
        lines.text.pop();
    }
    let mut out = lines.with_comments().join("\n");
    out.push('\n');
    Ok(out)
}

/// Type and optional origins following a field's colon.
fn format_param_type(p: &Parameter) -> String {
    let mut value = format_surface_type(&p.ty);
    if !p.origins.is_empty() {
        value.push_str(" ∈ ");
        value.push_str(&p.origins.join(", "));
    }
    value
}

fn format_param(p: &Parameter) -> String {
    format!("{}: {}", p.name, format_param_type(p))
}

/// A field that cannot fit on its own line. Keep its separator with its type.
/// Prefer another four spaces for the type when the available width permits.
fn continued_field(
    field: &Parameter,
    comma: bool,
    indent: usize,
    width: usize,
    layout: Option<&ParameterLayout>,
    origins_layout: Option<&OriginLayout>,
) -> Vec<(String, Option<u32>)> {
    let separator = if comma { "," } else { "" };
    let pad = " ".repeat(indent);
    let inner = " ".repeat(indent + 4);
    let continuation = |text: &str| {
        if indent + 4 + text.chars().count() <= width {
            &inner
        } else {
            &pad
        }
    };
    let type_break = layout.and_then(|part| part.ty);
    let typed_lines = |ty: &str, keep_together: bool| {
        if let Some(line) = layout.and_then(|part| part.colon) {
            let mut parts = vec![(format!("{pad}{}", field.name), None)];
            let annotated = format!(": {ty}");
            if type_break.is_none() && indent + annotated.chars().count() <= width {
                parts.push((
                    format!("{}{annotated}", continuation(&annotated)),
                    Some(line),
                ));
            } else {
                parts.push((format!("{inner}:"), Some(line)));
                parts.push((format!("{}{ty}", continuation(ty)), type_break));
            }
            return parts;
        }
        let typed = format!("{pad}{}: {ty}", field.name);
        if keep_together && type_break.is_none() && typed.chars().count() <= width {
            vec![(typed, None)]
        } else {
            vec![
                (format!("{pad}{}:", field.name), None),
                (format!("{}{ty}", continuation(ty)), type_break),
            ]
        }
    };
    let type_and_origins = format!("{}{separator}", format_param_type(field));
    let marker = origins_layout.and_then(|layout| layout.marker);
    if !origins_layout.is_some_and(OriginLayout::is_wrapped)
        && (field.origins.is_empty() || indent + type_and_origins.chars().count() <= width)
    {
        return typed_lines(&type_and_origins, false);
    }

    let mut lines = typed_lines(&format_surface_type(&field.ty), true);
    let mut origins = format!("{inner}∈");
    let mut origin_line = marker;
    if marker.is_none()
        && origins_layout.is_some_and(OriginLayout::is_wrapped)
        && lines
            .last()
            .is_some_and(|(line, _)| line.chars().count() + 2 <= width)
    {
        let (typed, source) = lines.pop().expect("the field has a type");
        origins = format!("{typed} ∈");
        origin_line = source;
    }
    for (index, name) in field.origins.iter().enumerate() {
        let comma = if index + 1 < field.origins.len() {
            ","
        } else {
            separator
        };
        let piece = format!("{name}{comma}");
        let start = origins_layout
            .and_then(|layout| layout.names.get(index))
            .copied()
            .flatten();
        if start.is_none() && origins.chars().count() + 1 + piece.chars().count() <= width {
            origins.push(' ');
            origins.push_str(&piece);
        } else {
            lines.push((origins, origin_line.take()));
            let name_pad = continuation(&piece);
            origins = format!("{name_pad}{piece}");
            origin_line = start;
        }
    }
    lines.push((origins, origin_line));
    lines
}

fn format_params(parameters: &[Parameter]) -> String {
    let items: Vec<String> = parameters.iter().map(format_param).collect();
    items.join(", ")
}

/// The formatter's line width (section 3).
const WIDTH: usize = 100;

/// Item boundaries in one printed list. A call is identified by its name,
/// and a bracketed or braced list by its opening delimiter. Parentheses used
/// only for grouping have no items.
struct WrittenList<'s> {
    name: &'s str,
    parent: Option<usize>,
    items: Vec<usize>,
}

fn written_lists(text: &str) -> Vec<WrittenList<'_>> {
    let mut lists: Vec<WrittenList<'_>> = Vec::new();
    let mut scopes = Vec::new();
    for (at, ch) in unquoted(text) {
        match ch {
            '(' | '[' | '{' => {
                let name = if ch == '(' {
                    let before = text[..at].trim_end();
                    let head = before.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
                    &before[head.len()..]
                } else {
                    &text[at..at + 1]
                };
                if name.is_empty() {
                    scopes.push(None);
                } else {
                    let parent = scopes.iter().rev().flatten().next().copied();
                    scopes.push(Some(lists.len()));
                    let empty = text[at + 1..].trim_start().starts_with([')', ']', '}']);
                    let items = if empty { Vec::new() } else { vec![at + 1] };
                    lists.push(WrittenList {
                        name,
                        parent,
                        items,
                    });
                }
            }
            ',' => {
                if let Some(&Some(owner)) = scopes.last() {
                    lists[owner].items.push(at + 1);
                }
            }
            ')' | ']' | '}' => {
                scopes.pop();
            }
            _ => {}
        }
    }
    lists
}

/// Match occurrences of each name and arity in source order. A rewrite
/// such as `trim(s)` to `s.trim()` has no corresponding argument, but
/// leaves the breaks of other calls in the same expression intact.
fn list_occurrences<'s>(lists: &[WrittenList<'s>]) -> HashMap<(&'s str, usize), Vec<usize>> {
    let mut index: HashMap<_, Vec<_>> = HashMap::new();
    for (i, list) in lists.iter().enumerate() {
        index
            .entry((list.name, list.items.len()))
            .or_default()
            .push(i);
    }
    index
}

fn keep_list_breaks(written: &str, prefix: &str, wrapped: &mut Vec<String>, width: usize) {
    let printed = wrapped
        .iter()
        .map(|line| line.strip_prefix(prefix).unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let source = written_lists(written);
    let output = written_lists(&printed);
    let occurrences = list_occurrences(&output);
    let mut broken: Vec<_> = output
        .iter()
        .map(|list| list.items.iter().any(|&at| printed[at..].starts_with('\n')))
        .collect();
    let mut breaks = BTreeMap::new();
    for (shape, originals) in list_occurrences(&source) {
        let Some(matches) = occurrences
            .get(&shape)
            .filter(|m| m.len() == originals.len())
        else {
            continue;
        };
        for (src, &dst) in originals.into_iter().zip(matches) {
            for (&from, &to) in source[src].items.iter().zip(&output[dst].items) {
                if written[from..]
                    .trim_start_matches([' ', '\t'])
                    .starts_with('\n')
                    && !printed[to..].starts_with('\n')
                {
                    broken[dst] = true;
                    breaks.insert(to, dst);
                }
            }
        }
    }
    if breaks.is_empty() {
        return;
    }
    // Only enclosing lists with continued items add indentation.
    let mut depths = Vec::with_capacity(output.len());
    for (list, split) in output.iter().zip(broken) {
        depths.push(list.parent.map_or(0, |parent| depths[parent]) + usize::from(split));
    }
    let mut result = String::new();
    let mut start = 0;
    for (at, owner) in breaks {
        result.push_str(&printed[start..at]);
        result.push('\n');
        result.push_str(&"    ".repeat(depths[owner]));
        start = printed.len() - printed[at..].trim_start().len();
    }
    result.push_str(&printed[start..]);
    wrapped.clear();
    let mut start = 0;
    for end in unquoted(&result)
        .filter_map(|(pos, ch)| (ch == '\n').then_some(pos))
        .chain(std::iter::once(result.len()))
    {
        wrapped.extend(wrap_line(prefix, &result[start..end], width));
        start = end + 1;
    }
}

/// The lines of `content`, a statement or an expression, after `prefix`, in
/// at most `width` columns where its lists allow (section 3). A line that
/// does not fit breaks after the opening bracket of a list: of the lists
/// that hold a comma and open within the width, the outermost, and of
/// those the last. Its items fill lines that stand four spaces in from
/// `prefix`; the closing bracket and what follows it go on after the last
/// item, and an item line that does not fit is wrapped in the same way, four
/// spaces further in. A break stands only where the line has a space or
/// after an opening bracket. Where no list can break, binary operators
/// provide the breaks. Each line after the first begins with
/// white space ([Y1], [Y8]), so the lines read as the one line.
fn wrap_line(prefix: &str, content: &str, width: usize) -> Vec<String> {
    wrap_content(prefix, content, width, false)
}

fn wrap_content(prefix: &str, content: &str, width: usize, single_item: bool) -> Vec<String> {
    let line = format!("{prefix}{content}");
    if line.chars().count() <= width {
        return vec![line];
    }
    struct List {
        open: usize,
        close: Option<usize>,
        depth: usize,
        commas: Vec<usize>,
    }
    let chars: Vec<char> = content.chars().collect();
    let mut lists: Vec<List> = Vec::new();
    let mut operators = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut quotes = interpolation::Quotes::default();
    for (index, &ch) in chars.iter().enumerate() {
        if !quotes.outside(ch, chars.get(index + 1).copied()) {
            continue;
        }
        match ch {
            '(' | '[' | '{' => {
                open.push(lists.len());
                lists.push(List {
                    open: index,
                    close: None,
                    depth: open.len(),
                    commas: Vec::new(),
                });
            }
            ')' | ']' | '}' => {
                if let Some(list) = open.pop() {
                    lists[list].close = Some(index);
                }
            }
            ',' => {
                if let Some(&list) = open.last() {
                    lists[list].commas.push(index);
                }
            }
            ' ' => {
                // The expression printer puts a space on each side of a
                // binary operator. A unary minus stays beside its operand.
                if matches!(
                    &chars[index + 1..],
                    [
                        '∨' | '∧' | '=' | '≠' | '<' | '≤' | '>' | '≥' | '+' | '-' | '*' | '÷',
                        ' ',
                        ..
                    ] | ['m', 'o', 'd', ' ', ..]
                ) {
                    operators.push(index + 1);
                }
            }
            _ => {}
        }
    }
    let lead = prefix.chars().count();
    let breakable = |list: &&List| {
        list.close.is_some_and(|close| close > list.open + 1)
            && (single_item || !list.commas.is_empty())
            && list
                .commas
                .iter()
                .all(|&comma| chars.get(comma + 1) == Some(&' '))
            && lead + list.open < width
    };
    let Some(depth) = lists.iter().filter(breakable).map(|list| list.depth).min() else {
        if operators.is_empty() {
            return vec![line];
        }
        // Fill the first line from its own prefix and each continuation
        // four spaces further in. Every new line starts with an operator.
        let mut lines = Vec::new();
        let mut start = 0;
        let mut indent = prefix.to_owned();
        let mut available = width.saturating_sub(lead);
        for (i, &op) in operators.iter().enumerate() {
            let end = operators.get(i + 1).map_or(chars.len(), |next| next - 1);
            if end - start > available {
                let part: String = chars[start..op - 1].iter().collect();
                lines.push(format!("{indent}{part}"));
                start = op;
                indent = format!("{prefix}    ");
                available = width.saturating_sub(lead + 4);
            }
        }
        let last: String = chars[start..].iter().collect();
        lines.push(format!("{indent}{last}"));
        return lines;
    };
    let Some(list) = lists
        .iter()
        .filter(breakable)
        .rfind(|list| list.depth == depth)
    else {
        return vec![line];
    };
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    // The items, each with its comma; the last with the closing bracket and
    // the rest of the line.
    let mut pieces = Vec::new();
    let mut start = list.open + 1;
    for &comma in &list.commas {
        pieces.push(text(start, comma + 1));
        start = comma + 2;
    }
    pieces.push(text(start, chars.len()));
    let mut out = vec![format!("{prefix}{}", text(0, list.open + 1))];
    let inner = format!("{prefix}    ");
    let inner_lead = inner.chars().count();
    let mut current = String::new();
    for piece in pieces {
        if current.is_empty() {
            current = piece;
        } else if inner_lead + current.chars().count() + 1 + piece.chars().count() <= width {
            current.push(' ');
            current.push_str(&piece);
        } else {
            out.extend(wrap_content(
                &inner,
                &std::mem::take(&mut current),
                width,
                single_item,
            ));
            current = piece;
        }
    }
    out.extend(wrap_content(&inner, &current, width, single_item));
    out
}

fn format_fields(fields: &[Parameter]) -> String {
    if fields.is_empty() {
        String::new()
    } else {
        format!(" {{{}}}", format_params(fields))
    }
}

fn format_outcome_alt(oa: &OutcomeAlt) -> String {
    let mut s = format!("{}{}", oa.alt.name, format_fields(&oa.alt.fields));
    if let Some(status) = &oa.status {
        s.push_str(&format!(" ↦ {status}"));
    }
    s
}

/// Append the delimiter that introduces the next part of a declaration.
fn declaration_suffix(
    mut head: String,
    suffix: &str,
    written: Option<u32>,
    lines: &mut FormatLines,
) -> String {
    if written.is_some()
        || (!suffix.is_empty() && head.chars().count() + suffix.chars().count() > lines.width())
    {
        lines.continue_head(&mut head, written);
        head.push_str(suffix.trim_start());
    } else {
        head.push_str(suffix);
    }
    head
}

/// Write the completed lines of a generic declaration head. Return the last
/// line, including the punctuation that introduces its fields or parameters.
fn generic_head(
    mut head: String,
    parameters: &[Generic],
    suffix: &str,
    suffix_break: Option<u32>,
    lines: &mut FormatLines,
) -> String {
    if let Some(first) = parameters.first() {
        if first.open_break.is_some() || head.chars().count() + 1 > lines.width() {
            lines.continue_head(&mut head, first.open_break);
        }
        head.push('<');
    }
    for (index, parameter) in parameters.iter().enumerate() {
        let last = index + 1 == parameters.len();
        let end = if last { '>' } else { ',' };
        let reserved = if parameter.end_break.is_some() || !parameter.bound_layout.breaks.is_empty()
        {
            0
        } else {
            1 + if last && suffix_break.is_none() {
                suffix.chars().count()
            } else {
                0
            }
        };
        let written = parameter.written_bound();
        let first = written
            .as_deref()
            .map(|bound| parameter.bound_layout.first(bound));
        let split_bound = parameter.bound_layout.start.is_some()
            || first.is_some_and(|bound| {
                4 + if parameter.colon_break.is_some() {
                    0
                } else {
                    parameter.name.chars().count()
                } + 2
                    + bound.chars().count()
                    + reserved
                    > lines.width()
            });
        let mut item = parameter.name.clone();
        if let Some(bound) = first.filter(|_| parameter.colon_break.is_none()) {
            item.push(':');
            if !split_bound {
                item.push(' ');
                item.push_str(bound);
            }
        }
        let width = head.chars().count()
            + usize::from(index > 0)
            + item.chars().count()
            + if split_bound || parameter.colon_break.is_some() {
                0
            } else {
                reserved
            };
        if width > lines.width() || parameter.name_break.is_some() {
            lines.continue_head(&mut head, parameter.name_break);
        } else if index > 0 {
            head.push(' ');
        }
        head.push_str(&item);
        if let Some(line) = parameter.colon_break {
            lines.continue_head(&mut head, Some(line));
            head.push(':');
            if let Some(bound) = first.filter(|_| !split_bound) {
                head.push(' ');
                head.push_str(bound);
            }
        }
        if let Some(bound) = first.filter(|_| split_bound) {
            lines.continue_head(&mut head, parameter.bound_layout.start);
            head.push_str(bound);
        }
        if let Some(bound) = &written {
            parameter.bound_layout.finish(bound, &mut head, lines, 4);
        }
        if parameter.end_break.is_some() || head.chars().count() + 1 > lines.width() {
            lines.continue_head(&mut head, parameter.end_break);
        }
        head.push(end);
    }
    declaration_suffix(head, suffix, suffix_break, lines)
}

fn format_struct(
    st: &StructDecl,
    generics: &[Generic],
    layout: &StructLayout,
    lines: &mut FormatLines,
) {
    lines.mark(st.line);
    let mut head = String::new();
    if st.public {
        head.push_str("pub ");
    }
    if st.is_copy {
        head.push_str("copy ");
    }
    if st.is_view {
        head.push_str("view ");
    }
    head.push_str(&format!("struct {}", st.name));
    let head = layout.head.format(head, lines);
    let layout = &layout.fields;
    let head = generic_head(head, generics, " {", layout.open, lines);
    let one_line = format!("{head}{}}}", format_params(&st.fields));
    let written = layout.close_starts_line || layout.fields.iter().any(ParameterLayout::is_wrapped);
    if !written && one_line.chars().count() <= WIDTH {
        lines.push(one_line);
        return;
    }
    // Fields that do not fit fill lines four spaces in, and `}` closes them
    // in the first column, as the parameters of a head do ([Y1], section 3).
    for line in lines.wrapped_params(
        &head,
        &st.fields,
        WIDTH,
        if written { &layout.fields } else { &[] },
    ) {
        lines.push(line);
    }
    if let Some(close) = layout.close_line {
        lines.mark(close);
    }
    lines.push("}".to_string());
}

/// A marked alternative has only one physical line ([Y7]). When even
/// that line is too wide, use the colon form of the declaration: its
/// alternatives and their fields can continue under the head ([Y1]).
fn format_wide_alternative(
    first: bool,
    name: &str,
    fields: &[Parameter],
    suffix: &str,
    layout: &FieldListLayout,
    lines: &mut FormatLines,
) {
    let bar = if first { "" } else { "│ " };
    let complete = format!("    {bar}{name}{}{suffix}", format_fields(fields));
    if fields.is_empty() || (!layout.is_wrapped() && complete.chars().count() <= lines.width()) {
        lines.push(complete);
        return;
    }
    let start = lines.text.len();
    let head = if let Some(line) = layout.open {
        lines.push(format!("    {bar}{name}"));
        lines.mark(line);
        "{".to_owned()
    } else {
        format!("{bar}{name} {{")
    };
    for line in lines.wrapped_params(
        &head,
        fields,
        lines.width() - 4,
        if layout.is_wrapped() {
            &layout.fields
        } else {
            &[]
        },
    ) {
        lines.push(format!("    {line}"));
    }
    if let Some(close) = layout.close_line {
        lines.mark(close);
    }
    lines.push(format!("    }}{suffix}"));
    if !layout.is_wrapped() {
        lines.continued.extend(start + 1..lines.text.len());
    }
}

fn format_variant(var: &SurfaceVariantDecl, lines: &mut FormatLines) {
    lines.mark(var.line);
    let mut prefix = String::new();
    if var.public {
        prefix.push_str("pub ");
    }
    if var.is_copy {
        prefix.push_str("copy ");
    }
    let ctors: Vec<String> = var
        .constructors
        .iter()
        .map(|c| format!("{}{}", c.ctor.name, format_fields(&c.ctor.fields)))
        .collect();
    let colon_layout = var.constructors.iter().zip(&ctors).any(|(ctor, text)| {
        ctor.continued
            || ctor.layout.is_wrapped()
            || (!ctor.ctor.fields.is_empty() && text.chars().count() + 2 > lines.width())
    });
    let colon_form = colon_layout || var.colon.is_some();
    let keyword_and_name = var
        .head
        .format(format!("{prefix}variant {}", var.name), lines);
    let head = generic_head(
        keyword_and_name,
        &var.generics,
        if colon_form { ":" } else { "" },
        var.colon,
        lines,
    );
    let separator = if colon_form { " " } else { ": " };
    let one_line = format!("{head}{separator}{}", ctors.join(" │ "));
    if !colon_layout && !var.vertical && one_line.chars().count() <= lines.width() {
        lines.push(one_line);
    } else if colon_form {
        lines.push(head);
        for (i, ctor) in var.constructors.iter().enumerate() {
            lines.mark(ctor.line);
            format_wide_alternative(
                i == 0,
                &ctor.ctor.name,
                &ctor.ctor.fields,
                "",
                &ctor.layout,
                lines,
            );
        }
    } else {
        lines.push(head);
        for (idx, c) in ctors.iter().enumerate() {
            let marker = if idx + 1 == ctors.len() { "└" } else { "├" };
            lines.mark(var.constructors[idx].line);
            lines.push(format!("{marker} {c}"));
        }
    }
}

fn format_resource(res: &ResourceDecl, layout: &ResourceLayout, lines: &mut FormatLines) {
    lines.mark(res.line);
    let named = layout
        .head
        .format(format!("extern resource {}", res.name), lines);
    let mut head = SignatureLines::new(lines, named);
    if !res.keeps.is_empty() {
        head.names("keeps", &res.keeps, layout.keeps, &layout.kept);
    }
    if res.on_fault_release {
        if layout.fault.is_some() || layout.release.is_some() {
            head.part("on", layout.on);
            head.part("fault", layout.fault);
            head.part("release", layout.release);
        } else {
            head.part("on fault release", layout.on);
        }
    }
    head.finish();
}

fn format_boundary(bnd: &SurfaceBoundaryDecl, lines: &mut FormatLines) {
    lines.mark(bnd.line);
    let keyword = if bnd.is_async {
        "async boundary"
    } else {
        "boundary"
    };
    let head = bnd
        .layout
        .head
        .format(format!("{keyword} {}", bnd.name), lines);
    let open = declaration_suffix(head, "(", bnd.layout.parameter_open, lines);
    // A mark stands with its name wherever the line breaks.
    let mut parameters = bnd.parameters.clone();
    for parameter in &mut parameters {
        if bnd.mutable.contains(&parameter.name) {
            parameter.name.insert(0, '~');
        }
    }
    let one_line = format!("{open}{})", format_params(&parameters));
    let mut head = if one_line.chars().count() <= WIDTH && !bnd.layout.parameters {
        vec![one_line]
    } else {
        let breaks: &[ParameterLayout] = if bnd.layout.parameters {
            &bnd.layout.parameter_breaks
        } else {
            &[]
        };
        let mut wrapped = lines.wrapped_params(&open, &parameters, WIDTH, breaks);
        wrapped.push(")".to_string());
        wrapped
    };
    let current = head.pop().expect("a boundary has a head");
    for line in head {
        lines.push(line);
    }
    lines.mark(bnd.layout.parameter_close_line);
    let mut out = SignatureLines {
        lines,
        current,
        width: WIDTH,
    };
    if !bnd.retains.is_empty() {
        out.names(
            "retains",
            &bnd.retains,
            bnd.layout.retains,
            &bnd.layout.retained_names,
        );
    }
    let current = out.current;
    lines.mark(bnd.layout.header_end_line);
    lines.push(current);
    format_items(&bnd.body, "│ ", false, lines);
    lines.mark(bnd.body_end);
    lines.push("╵".to_string());
    lines.mark(bnd.contingency_line);
    let message = format_param(&bnd.message);
    let open = declaration_suffix(
        "contingency".to_owned(),
        "(",
        bnd.layout.message_open,
        lines,
    );
    let header = format!("{open}{message})");
    if !bnd.layout.message_wrapped && header.chars().count() <= lines.width() {
        lines.push(header);
    } else {
        let mut wrapped = lines.wrapped_params(
            &open,
            std::slice::from_ref(&bnd.message),
            lines.width(),
            std::slice::from_ref(&bnd.layout.message_parameter),
        );
        wrapped.push(")".to_owned());
        if bnd.layout.message_wrapped {
            lines.text.extend(wrapped);
        } else {
            lines.extend_wrapped(wrapped);
        }
    }
    lines.mark_at(bnd.layout.message_close_line, lines.text.len() - 1);
    format_items(&bnd.contingency, "│ ", false, lines);
    lines.mark(bnd.end_line);
    lines.push("╵".to_string());
}

fn format_outcome(outcome: &OutcomeDecl, lines: &mut FormatLines) {
    lines.mark(outcome.line);
    let pub_prefix = if outcome.public { "pub " } else { "" };
    let alts: Vec<String> = outcome
        .alternatives
        .iter()
        .map(format_outcome_alt)
        .collect();
    let header = outcome
        .head
        .format(format!("{pub_prefix}outcome {}", outcome.name), lines);
    let colon_layout = outcome.alternatives.iter().zip(&alts).any(|(entry, text)| {
        entry.continued
            || entry.status_arrow.is_some()
            || entry.status_number.is_some()
            || entry.layout.is_wrapped()
            || (!entry.alt.fields.is_empty() && text.chars().count() + 2 > lines.width())
    });
    // Only the colon form emits this delimiter. A marked declaration keeps
    // the whole width for its name.
    let head = if colon_layout || outcome.colon.is_some() {
        declaration_suffix(header.clone(), ":", outcome.colon, lines)
    } else {
        format!("{header}:")
    };
    let one_line = format!("{head} {}", alts.join(" │ "));
    if !colon_layout && !outcome.vertical && one_line.chars().count() <= lines.width() {
        lines.push(one_line);
    } else if colon_layout || outcome.colon.is_some() {
        lines.push(head);
        for (i, entry) in outcome.alternatives.iter().enumerate() {
            lines.mark(entry.line);
            let suffix = match &entry.status {
                Some(status) if entry.status_arrow.is_none() && entry.status_number.is_none() => {
                    format!(" ↦ {status}")
                }
                Some(_) if entry.status_arrow.is_none() => " ↦".to_owned(),
                _ => String::new(),
            };
            format_wide_alternative(
                i == 0,
                &entry.alt.name,
                &entry.alt.fields,
                &suffix,
                &entry.layout,
                lines,
            );
            if let Some(status) = &entry.status {
                if let Some(line) = entry.status_arrow {
                    lines.mark(line);
                    if entry.status_number.is_some() {
                        lines.push("        ↦".to_owned());
                    } else {
                        lines.push(format!("        ↦ {status}"));
                    }
                }
                if let Some(line) = entry.status_number {
                    lines.mark(line);
                    lines.push(format!("        {status}"));
                }
            }
        }
    } else {
        lines.push(header);
        for (idx, alt) in alts.iter().enumerate() {
            lines.mark(outcome.alternatives[idx].line);
            let marker = if idx + 1 == alts.len() { "└" } else { "├" };
            lines.push(format!("{marker} {alt}"));
        }
    }
}

fn format_function(
    function: &Function,
    public: bool,
    generics: &[Generic],
    layout: &FunctionLayout,
    lines: &mut FormatLines,
) {
    let breaks = layout.parameters.as_deref();
    lines.mark(function.line);
    let name = format!(
        "{}function {}",
        if public { "pub " } else { "" },
        function.name
    );
    let name = layout.head.format(name, lines);
    let open = generic_head(name, generics, "(", layout.parameter_open, lines);
    let fits = |line: &str| line.chars().count() <= WIDTH;
    let predicate = function.precondition.as_ref().map(format_surface_expr);
    let pre = predicate.as_ref().map(|value| format!("⊢ {value}"));
    let ty = format_surface_type(&function.result);
    let continued_result = layout.result_colon.is_some() || layout.result_type.is_some();
    let binding_suffix = if layout.binding.is_some() { "" } else { " :=" };
    let result = if continued_result {
        String::new()
    } else {
        format!(": {ty}{binding_suffix}")
    };
    let with_pre = |lead: &str| match &pre {
        Some(pre) => format!("{lead} {pre}{result}"),
        None => format!("{lead}{result}"),
    };
    let params = format!("{open}{})", format_params(&function.parameters));
    // The signature on one line where it fits. Otherwise a precondition goes
    // on a line of its own, as a control's does, and the parameters are
    // wrapped only where they do not fit themselves ([Y1]).
    // Parameters that their author wrapped stay wrapped, with the author's
    // breaks, as a control's do.
    let mut signature = Vec::new();
    if let Some(value) = predicate
        .as_ref()
        .filter(|_| layout.precondition.marker.is_some() || layout.precondition.predicate.is_some())
    {
        let lead = if breaks.is_none() && fits(&params) {
            params
        } else {
            for line in lines.wrapped_params(
                &open,
                &function.parameters,
                lines.width(),
                breaks.unwrap_or(&[]),
            ) {
                lines.push(line);
            }
            ")".to_owned()
        };
        let mut tail = SignatureLines::new(lines, lead);
        tail.precondition(value, &layout.precondition, false);
        tail.current.push_str(&result);
        tail.wrap_expression();
        signature.push(tail.current);
    } else if breaks.is_none() && fits(&with_pre(&params)) {
        signature.push(with_pre(&params));
    } else if let Some(pre) = pre.as_ref().filter(|_| breaks.is_none() && fits(&params)) {
        signature.push(params);
        signature.extend(wrap_line("    ", &format!("{pre}{result}"), lines.width()));
    } else {
        signature = lines.wrapped_params(&open, &function.parameters, WIDTH, breaks.unwrap_or(&[]));
        match &pre {
            Some(pre) if !fits(&with_pre(")")) => {
                signature.push(")".to_string());
                signature.extend(wrap_line("    ", &format!("{pre}{result}"), lines.width()));
            }
            _ => signature.push(with_pre(")")),
        }
    }
    if continued_result || layout.binding.is_some() {
        let last = signature.pop().expect("a function signature has a head");
        for line in signature.drain(..) {
            lines.push(line);
        }
        let mut tail = SignatureLines::new(lines, last);
        if continued_result {
            if layout.result_colon.is_some() {
                tail.lines.mark(layout.before_result_line);
                tail.part(":", layout.result_colon);
            } else {
                tail.current.push(':');
            }
            tail.part(&ty, layout.result_type);
        }
        if layout.binding.is_some() {
            tail.lines.mark(layout.result_end_line);
        }
        tail.part(":=", layout.binding);
        signature.push(tail.current);
    }
    if layout.expression.is_some() {
        lines.mark_at(*layout.body.start(), lines.text.len() + signature.len() - 1);
    }
    // The expression after `:=` where everything fits on one line, and on a
    // line of its own otherwise.
    let body = format_surface_expr(&function.body);
    let mut wrapped = wrap_line("    ", &body, lines.width());
    let first = *layout.body.start() as usize - 1;
    let last = *layout.body.end() as usize - 1;
    if first < last {
        let binding = strip_comment(lines.source[first]);
        if let Some((at, _)) =
            unquoted(binding).find(|&(at, ch)| ch == ':' && binding[at..].starts_with(":="))
        {
            let written = std::iter::once(binding[at + 2..].trim())
                .chain(
                    lines.source[first + 1..=last]
                        .iter()
                        .map(|line| strip_comment(line).trim()),
                )
                .collect::<Vec<_>>()
                .join("\n");
            keep_list_breaks(&written, "    ", &mut wrapped, lines.width());
        }
    }
    if layout.expression.is_none()
        && wrapped.len() == 1
        && let [line] = signature.as_slice()
        && fits(&format!("{line} {body}"))
    {
        lines.push(format!("{line} {body}"));
    } else {
        for line in signature {
            lines.push(line);
        }
        if let Some(source) = layout.expression {
            lines.mark(source);
        }
        lines.extend_wrapped(wrapped);
    }
    lines.mark_at(*layout.body.end(), lines.text.len() - 1);
}

fn format_contract_entry(entry: &SurfaceContractEntry) -> String {
    match entry {
        SurfaceContractEntry::Group(group, _) => format!("…{group}"),
        SurfaceContractEntry::Named(group, _) => group.clone(),
        SurfaceContractEntry::Alt(alt, _) => {
            let mut s = format!("{}{}", alt.name, format_fields(&alt.fields));
            if let Some(cond) = &alt.condition {
                s.push_str(&format!(" ⇐ {}", format_surface_expr(cond)));
            }
            s
        }
    }
}

fn format_surface_type(ty: &Type) -> String {
    match ty {
        Type::TasksNamed(name) | Type::Tasks(_, name) => format!("tasks<{name}>"),
        Type::Ref(BorrowMode::Shared, inner) => format!("&{}", format_surface_type(inner)),
        Type::Ref(BorrowMode::Exclusive, inner) => format!("&~{}", format_surface_type(inner)),
        Type::Vector(elem) => format!("[{}]", format_surface_type(elem)),
        Type::Box(inner) => format!("box<{}>", format_surface_type(inner)),
        Type::Cell(inner) => format!("cell<{}>", format_surface_type(inner)),
        Type::Promise(inner) => format!("promise<{}>", format_surface_type(inner)),
        Type::Future(inner) => format!("future<{}>", format_surface_type(inner)),
        Type::Map(k, v) => format!("{} ⇀ {}", format_surface_type(k), format_surface_type(v)),
        Type::OutcomeNamed(name) | Type::Outcome(_, name) => format!("outcome<{name}>"),
        Type::Applied(name, arguments) => {
            let arguments: Vec<String> = arguments.iter().map(format_surface_type).collect();
            format!("{name}<{}>", arguments.join(", "))
        }
        // `τ → τ` with one parameter, `(τ̄) → τ` and `(τ̄) ■ K` ([U27]).
        Type::Callable(callable) => {
            let parameters: Vec<String> = callable
                .parameters
                .iter()
                .map(format_surface_type)
                .collect();
            match &callable.result {
                CallableResult::Function(result) if parameters.len() == 1 => {
                    format!("{} → {}", parameters[0], format_surface_type(result))
                }
                CallableResult::Function(result) => {
                    format!(
                        "({}) → {}",
                        parameters.join(", "),
                        format_surface_type(result)
                    )
                }
                CallableResult::Control(alternatives) => {
                    let alternatives: Vec<String> = alternatives
                        .iter()
                        .map(|(name, fields)| {
                            if fields.is_empty() {
                                return name.clone();
                            }
                            let fields: Vec<String> = fields
                                .iter()
                                .map(|(field, ty)| format!("{field}: {}", format_surface_type(ty)))
                                .collect();
                            format!("{name} {{{}}}", fields.join(", "))
                        })
                        .collect();
                    format!("({}) ■ {}", parameters.join(", "), alternatives.join(" │ "))
                }
            }
        }
        other => other.to_string(),
    }
}

/// The items of a trait or of an implementation on its rail `│ ` ([Y11]),
/// each formatted as a declaration of a file is, with its marks.
fn format_trait_items(items: &[TraitItem], bodies: bool, lines: &mut FormatLines) {
    let mut inner = FormatLines {
        source: lines.source,
        inset: lines.inset + 2,
        ..FormatLines::default()
    };
    for item in items {
        match item {
            TraitItem::Blank => {
                if inner.text.last().is_some_and(|l| !l.is_empty()) {
                    inner.push(String::new());
                }
            }
            TraitItem::Comment(comment) => {
                inner.mark(comment.line);
                inner.push(comment.text.clone());
            }
            TraitItem::Type(item) => {
                inner.mark(item.line);
                let mut head = SignatureLines::new(&mut inner, "type".to_owned());
                match item.kind {
                    Some(kind) if item.colon_break.is_none() => {
                        head.part(&format!("{}:", item.name), item.name_break);
                        head.part(kind.name(), item.kind_break);
                    }
                    Some(kind) => {
                        head.part(&item.name, item.name_break);
                        head.pair(":", kind.name(), item.colon_break, item.kind_break);
                    }
                    None => head.part(&item.name, item.name_break),
                }
                if let Some(ty) = &item.value {
                    head.part(":=", item.bind_break);
                    head.qualified(&format_surface_type(ty), &item.value_layout);
                }
                head.finish();
            }
            TraitItem::Control(control) => {
                let width = inner.width();
                format_with_parameters(&control.parameters, || {
                    format_control_as(control, bodies, width, &mut inner)
                })
            }
        }
    }
    while inner.text.last().is_some_and(|l| l.is_empty()) {
        inner.text.pop();
    }
    let base = lines.text.len();
    lines
        .continued
        .extend(inner.continued.iter().map(|line| base + line));
    for (source, out) in inner.starts {
        let start = (source, base + out);
        if lines
            .starts
            .last()
            .is_none_or(|&(s, d)| start.0 > s && start.1 > d)
        {
            lines.starts.push(start);
        }
    }
    for text in inner.text {
        lines.push(if text.is_empty() {
            "│".to_string()
        } else {
            format!("│ {text}")
        });
    }
}

fn format_control(control: &SurfaceControl, lines: &mut FormatLines) {
    format_control_as(control, !control.external, WIDTH, lines);
}

/// A control, with its body where `body` (a control of a trait is a
/// signature), in lines of at most `width` columns where its parts allow.
fn format_control_as(control: &SurfaceControl, body: bool, width: usize, lines: &mut FormatLines) {
    lines.mark(control.line);
    let mut open = String::new();
    if control.public {
        open.push_str("pub ");
    }
    if control.external {
        open.push_str("extern ");
    }
    if control.contingent {
        open.push_str("contingent ");
    }
    if control.is_async {
        open.push_str("async ");
    }
    open.push_str(&format!("control {}", control.name));
    let open = control.layout.head.format(open, lines);
    let open = generic_head(
        open,
        &control.generics,
        "(",
        control.layout.parameter_open,
        lines,
    );
    let mut head = format!("{open}{})", format_params(&control.parameters));
    // A head that does not fit, or that was written wrapped, is wrapped
    // ([Y1]), and the signature goes on from its `)` as it would from the
    // head.
    if head.chars().count() > width || control.layout.parameters {
        let breaks: &[ParameterLayout] = if control.layout.parameters {
            &control.layout.parameter_breaks
        } else {
            &[]
        };
        for line in lines.wrapped_params(&open, &control.parameters, width, breaks) {
            lines.push(line);
        }
        lines.mark(control.layout.parameter_close_line);
        head = ")".to_string();
    }

    let pre_part = control.precondition.as_ref().map(format_surface_expr);
    let mut tail_parts = Vec::new();
    if control.faults {
        tail_parts.push("faults".to_string());
    }
    if !control.uses.is_empty() {
        tail_parts.push(format!("uses {}", control.uses.join(", ")));
    }
    let uses_part = if tail_parts.is_empty() {
        None
    } else {
        Some(tail_parts.join(" "))
    };

    match &control.contract {
        SurfaceContract::Auto => {
            let mut single = head.clone();
            if let Some(pre) = &pre_part {
                single.push_str(" ⊢ ");
                single.push_str(pre);
            }
            single.push_str(" ■ auto");
            if let Some(uses) = &uses_part {
                single.push(' ');
                single.push_str(uses);
            }
            let layout = &control.layout;
            if layout.on_one_line() && single.chars().count() <= width {
                lines.push(single);
            } else {
                let as_written = !layout.on_one_line();
                let mut out = SignatureLines {
                    lines,
                    current: head,
                    width,
                };
                if let Some(pre) = &pre_part {
                    out.precondition(pre, &layout.precondition, !as_written);
                }
                let entry = &layout.entries[0];
                if entry.name.is_some() {
                    out.place("■", !as_written || entry.starts_line, None);
                    out.part("auto", entry.name);
                } else {
                    out.place("■ auto", !as_written || entry.starts_line, None);
                }
                out.lines.mark(entry.end_line);
                if control.faults {
                    out.part("faults", layout.faults);
                }
                if !control.uses.is_empty() {
                    out.names("uses", &control.uses, layout.uses, &layout.effects);
                }
                let current = out.current;
                lines.push(current);
            }
        }
        SurfaceContract::Entries(entries) => {
            let layout = &control.layout;
            // An entry with a condition among others is alone on its line.
            let each_alone = entries.len() > 1
                && entries.iter().any(|entry| {
                    matches!(
                        entry,
                        SurfaceContractEntry::Alt(
                            Alternative {
                                condition: Some(_),
                                ..
                            },
                            _
                        )
                    )
                });
            let formatted: Vec<String> = entries.iter().map(format_contract_entry).collect();
            let mut single = head.clone();
            if let Some(pre) = &pre_part {
                single.push_str(" ⊢ ");
                single.push_str(pre);
            }
            single.push_str(&format!(" ■ {}", formatted.join(" │ ")));
            if let Some(tail) = &uses_part {
                single.push(' ');
                single.push_str(tail);
            }
            if layout.on_one_line() && !each_alone && single.chars().count() <= width {
                lines.push(single);
            } else {
                // A signature written on several lines keeps its breaks; one
                // written on one line that does not fit has its precondition
                // and each entry on a line of its own. Either way a part
                // that does not fit where it stands begins a line.
                let as_written = !layout.on_one_line();
                let several = layout.entries.iter().skip(1).any(|entry| entry.exit);
                let mut out = SignatureLines {
                    lines,
                    current: head,
                    width,
                };
                if let Some(pre) = &pre_part {
                    out.precondition(pre, &layout.precondition, !as_written);
                }
                for (index, entry) in entries.iter().enumerate() {
                    let written = &layout.entries[index];
                    let (exit, breaks) = (written.exit, written.starts_line);
                    // Where a contract has several `■`, each begins a line.
                    let (exit, breaks) = if as_written && !each_alone {
                        (exit, breaks || (exit && several))
                    } else {
                        (true, true)
                    };
                    let (SurfaceContractEntry::Alt(_, line)
                    | SurfaceContractEntry::Group(_, line)
                    | SurfaceContractEntry::Named(_, line)) = entry;
                    out.entry(if exit { "■" } else { "│" }, entry, breaks, *line, written);
                    out.lines.mark(written.end_line);
                }
                if control.faults {
                    out.part("faults", layout.faults);
                }
                if !control.uses.is_empty() {
                    out.names("uses", &control.uses, layout.uses, &layout.effects);
                }
                let current = out.current;
                lines.push(current);
            }
        }
    }

    lines.mark_at(control.layout.end_line, lines.text.len() - 1);

    if body {
        format_items(&control.body, "│ ", false, lines);
        lines.mark(control.end_line);
        lines.push("╵".to_string());
    }
}

/// The lines of a control's signature as they are laid out ([Y1], section
/// 3): the line being written, which the head begins, and the parts placed
/// after it.
struct SignatureLines<'l, 's> {
    lines: &'l mut FormatLines<'s>,
    current: String,
    width: usize,
}

impl<'l, 's> SignatureLines<'l, 's> {
    fn new(lines: &'l mut FormatLines<'s>, current: String) -> Self {
        Self {
            width: lines.width(),
            lines,
            current,
        }
    }

    /// Keep a written break, or wrap the part and carry a trailing comment
    /// through the new continuation.
    fn part(&mut self, text: &str, written: Option<u32>) {
        if self.place(text, written.is_some(), written) && written.is_none() {
            self.lines.continued.insert(self.lines.text.len());
        }
    }

    fn qualified(&mut self, name: &str, layout: &NameLayout) {
        self.part(layout.first(name), layout.start);
        layout.finish(name, &mut self.current, self.lines, 4);
    }

    /// Keep a clause such as `for T` together where it fits on a
    /// continuation. A written break before the value takes precedence.
    fn pair(&mut self, word: &str, value: &str, word_break: Option<u32>, value_break: Option<u32>) {
        let clause = format!("{word} {value}");
        if value_break.is_some() || 4 + clause.chars().count() > self.width {
            self.part(word, word_break);
            self.part(value, value_break);
        } else {
            self.part(&clause, word_break);
        }
    }

    fn precondition(&mut self, value: &str, layout: &PreconditionLayout, force: bool) {
        let breaks = force || layout.marker.is_some();
        let value_width = 4 + value.chars().count();
        if layout.predicate.is_some() || (value_width <= self.width && value_width + 2 > self.width)
        {
            self.place("⊢", breaks, layout.marker);
            self.part(value, layout.predicate);
        } else {
            self.place(&format!("⊢ {value}"), breaks, layout.marker);
        }
        self.wrap_expression();
        self.lines.mark(layout.end_line);
    }

    fn finish(self) {
        self.lines.push(self.current);
    }

    /// Places `text` after what the line holds, or, where it begins a line or
    /// does not fit, on a line of its own four spaces in, which the source
    /// line `mark` begins. Says whether it began a line.
    fn place(&mut self, text: &str, breaks: bool, mark: Option<u32>) -> bool {
        if breaks || self.current.chars().count() + 1 + text.chars().count() > self.width {
            self.lines.push(std::mem::take(&mut self.current));
            if let Some(line) = mark {
                self.lines.mark(line);
            }
            self.current = format!("    {text}");
            true
        } else {
            self.current.push(' ');
            self.current.push_str(text);
            false
        }
    }

    /// Wrap the expression on the current signature line. Keep its last
    /// line open for subsequent clauses and for trailing comments.
    fn wrap_expression(&mut self) {
        if self.current.chars().count() <= self.width {
            return;
        }
        let content = self.current.trim_start();
        let indent = &self.current[..self.current.len() - content.len()];
        let mut wrapped = wrap_line(indent, content, self.width);
        if wrapped.len() > 1 {
            self.current = wrapped.pop().expect("a continuation");
            self.lines.extend_wrapped(wrapped);
            self.lines.continued.insert(self.lines.text.len());
        }
    }

    /// Keep a list of names together when it fits. A written continuation
    /// ends the group whose width we reserve on the keyword's line.
    fn names(
        &mut self,
        keyword: &str,
        names: &[String],
        start: Option<u32>,
        layouts: &[NameLayout],
    ) {
        let mut group_width = keyword.len();
        for (index, (name, layout)) in names.iter().zip(layouts).enumerate() {
            if layout.start.is_some() {
                break;
            }
            group_width += 1 + layout.first(name).chars().count();
            if !layout.breaks.is_empty() {
                break;
            }
            group_width += usize::from(index + 1 < names.len());
        }
        self.place(
            keyword,
            start.is_some() || self.current.chars().count() + 1 + group_width > self.width,
            start,
        );
        for (index, (name, layout)) in names.iter().zip(layouts).enumerate() {
            let first = layout.first(name);
            let comma = index + 1 < names.len();
            let reserved = usize::from(comma && layout.breaks.is_empty());
            if layout.start.is_some()
                || self.current.chars().count() + 1 + first.chars().count() + reserved > self.width
            {
                if layout.start.is_some() {
                    // The line being ended holds the last construct of the
                    // source line before the written break, perhaps after
                    // a break the width made: its trailing comment follows
                    // the comma here, not the line where the signature began.
                    self.lines.carry_trailing();
                }
                self.lines.push(std::mem::take(&mut self.current));
                if let Some(line) = layout.start {
                    self.lines.mark(line);
                }
                self.current.push_str("        ");
            } else {
                self.current.push(' ');
            }
            self.current.push_str(first);
            layout.finish(name, &mut self.current, self.lines, 8);
            if comma {
                self.current.push(',');
            }
        }
    }

    /// Places an entry of the contract after `exit` (`■`, or `│` within the
    /// entries of one `■`). An alternative that does not fit on a line of its
    /// own has its fields one to a line, four spaces in from its name, and
    /// `}` below its name, as the corpus writes them.
    fn entry(
        &mut self,
        exit: &str,
        entry: &SurfaceContractEntry,
        breaks: bool,
        line: u32,
        layout: &ContractEntryLayout,
    ) {
        let written = layout.fields.is_wrapped();
        let condition_break = layout.condition_arrow.is_some() || layout.condition_value.is_some();
        let split_name = layout.name.is_some()
            || matches!(entry, SurfaceContractEntry::Alt(alt, _)
                if 4 + exit.chars().count() + 1 + layout.qualified.first(&alt.name).chars().count() > self.width);
        let prefix = if split_name {
            self.place(exit, breaks, None);
            String::new()
        } else {
            format!("{exit} ")
        };
        // A single, fieldless outcome reference denotes its named contract ([G2]).
        if let SurfaceContractEntry::Alt(alt, _) = entry
            && !layout.qualified.breaks.is_empty()
            && alt.fields.is_empty()
            && alt.condition.is_none()
        {
            self.place(
                &format!("{prefix}{}", layout.qualified.first(&alt.name)),
                breaks || split_name,
                Some(line),
            );
            layout
                .qualified
                .finish(&alt.name, &mut self.current, self.lines, 4);
            return;
        }
        if let SurfaceContractEntry::Group(name, _) = entry {
            let first = layout.qualified.first(name);
            let split_group = layout.group_name.is_some()
                || 4 + prefix.chars().count() + 1 + first.chars().count() > self.width;
            if split_group {
                self.place(
                    &format!("{prefix}…"),
                    breaks || layout.name.is_some(),
                    Some(line),
                );
                self.part(first, layout.group_name);
            } else {
                self.place(
                    &format!("{prefix}…{first}"),
                    breaks || layout.name.is_some(),
                    Some(line),
                );
            }
            layout
                .qualified
                .finish(name, &mut self.current, self.lines, 4);
            return;
        }
        let text = match entry {
            SurfaceContractEntry::Alt(alt, _) if condition_break => {
                format!("{prefix}{}{}", alt.name, format_fields(&alt.fields))
            }
            _ => format!("{prefix}{}", format_contract_entry(entry)),
        };
        let alone = self.place(&text, breaks || written || split_name, Some(line));
        let SurfaceContractEntry::Alt(alternative, _) = entry else {
            return;
        };
        if !written && (!alone || self.current.chars().count() <= self.width) {
            if condition_break {
                self.postcondition(alternative, layout);
            }
            return;
        }
        if alternative.fields.is_empty() {
            if condition_break {
                self.postcondition(alternative, layout);
            }
            self.wrap_expression();
            return;
        }
        let name_column = 4 + prefix.chars().count();
        self.current = if layout.fields.open.is_some()
            || name_column + alternative.name.chars().count() + 2 > self.width
        {
            self.lines.push(format!("    {prefix}{}", alternative.name));
            if let Some(line) = layout.fields.open {
                self.lines.mark(line);
            } else {
                self.lines.continued.insert(self.lines.text.len());
            }
            format!("{}{{", " ".repeat(name_column))
        } else {
            format!("    {prefix}{} {{", alternative.name)
        };
        for (index, field) in alternative.fields.iter().enumerate() {
            self.lines.push(std::mem::take(&mut self.current));
            let position = &layout.fields.fields[index];
            self.lines.mark(position.line);
            let comma = index + 1 < alternative.fields.len();
            let indent = name_column + 4;
            let separator = if comma { "," } else { "" };
            let text = format!("{}{}{separator}", " ".repeat(indent), format_param(field));
            let origins = &layout.fields.origins[index];
            if position.colon.is_none()
                && position.ty.is_none()
                && !origins.is_wrapped()
                && text.chars().count() <= self.width
            {
                self.current = text;
            } else {
                let field_lines = continued_field(
                    field,
                    comma,
                    indent,
                    self.width,
                    Some(position),
                    Some(origins),
                );
                for (offset, (part, source)) in field_lines.into_iter().enumerate() {
                    if offset > 0 {
                        self.lines.push(std::mem::take(&mut self.current));
                        if let Some(line) = source {
                            self.lines.mark(line);
                        } else {
                            self.lines.continued.insert(self.lines.text.len());
                        }
                    }
                    self.current = part;
                }
            }
        }
        self.lines.push(std::mem::take(&mut self.current));
        if let Some(line) = layout.fields.close_line {
            self.lines.mark(line);
        }
        self.current = format!("{}}}", " ".repeat(name_column));
        self.postcondition(alternative, layout);
    }

    fn postcondition(&mut self, alternative: &Alternative, layout: &ContractEntryLayout) {
        if let Some(condition) = &alternative.condition {
            let expression = format_surface_expr(condition);
            if layout.condition_arrow.is_some() || layout.condition_value.is_some() {
                self.pair(
                    "⇐",
                    &expression,
                    layout.condition_arrow,
                    layout.condition_value,
                );
            } else {
                self.current.push_str(&format!(" ⇐ {expression}"));
            }
            self.wrap_expression();
        }
    }
}

fn format_mask(mask: &Mask) -> String {
    format_mask_prec(mask, 0)
}

fn format_mask_prec(mask: &Mask, parent_prec: u8) -> String {
    match mask {
        Mask::Path { site, name, .. } => match site {
            Some(s) => format!("{s}.{name}"),
            None => name.clone(),
        },
        Mask::Not { site, name, .. } => match site {
            Some(s) => format!("¬{s}.{name}"),
            None => format!("¬{name}"),
        },
        Mask::And(l, r) => {
            let s = format!("{} ∧ {}", format_mask_prec(l, 2), format_mask_prec(r, 2));
            if parent_prec > 2 { format!("({s})") } else { s }
        }
        Mask::Or(l, r) => {
            let s = format!("{} ∨ {}", format_mask_prec(l, 1), format_mask_prec(r, 1));
            if parent_prec > 1 { format!("({s})") } else { s }
        }
    }
}

fn format_pattern(p: &Pattern) -> String {
    let mut s = String::new();
    if p.mutable {
        s.push('~');
    }
    s.push_str(&p.name);
    if let Some(ty) = &p.ty {
        s.push_str(&format!(": {}", format_surface_type(ty)));
    }
    s
}

fn format_arm_head(arm: &SurfaceArm) -> String {
    if arm.is_group {
        return format!("…{}", arm.name);
    }
    let mut s = arm.name.clone();
    if let Some(patterns) = &arm.patterns
        && !patterns.is_empty()
    {
        let pats: Vec<String> = patterns.iter().map(format_pattern).collect();
        s.push_str(&format!(" {{{}}}", pats.join(", ")));
    }
    s
}

fn surface_expr_level(expr: &Expr) -> u8 {
    match expr {
        Expr::Binary(op, _, _) => op.level(),
        Expr::Unary(_, _) | Expr::Move(_) | Expr::Borrow(_, _) => 6,
        Expr::Integer(v) if v.is_negative() => 6,
        Expr::Field(_, _) | Expr::Index(_, _) | Expr::Slice(_, _, _) => 7,
        Expr::Cond(_, _, _, _) | Expr::Lambda(_, _) => 0,
        _ => 8,
    }
}

/// Formats an expression in canonical Rails surface syntax (`~p` for exclusive
/// borrow marks instead of core `&~p`, `[G10]`).
fn format_surface_expr_prec(out: &mut String, expr: &Expr, minimum: u8) {
    let level = surface_expr_level(expr);
    if level < minimum {
        out.push('(');
    }
    match expr {
        Expr::Borrow(BorrowMode::Exclusive, inner) => {
            out.push('~');
            format_surface_expr_prec(out, inner, 6);
        }
        Expr::Borrow(BorrowMode::Shared, inner) => {
            out.push('&');
            format_surface_expr_prec(out, inner, 6);
        }
        Expr::Move(inner) => {
            out.push('▾');
            format_surface_expr_prec(out, inner, 6);
        }
        Expr::Field(base, field) => {
            format_surface_expr_prec(out, base, 7);
            out.push('.');
            out.push_str(field);
        }
        Expr::Index(base, idx) => {
            format_surface_expr_prec(out, base, 7);
            out.push('[');
            format_surface_expr_prec(out, idx, 0);
            out.push(']');
        }
        Expr::Slice(base, from, to) => {
            format_surface_expr_prec(out, base, 7);
            out.push('[');
            format_surface_expr_prec(out, from, 0);
            out.push_str("..");
            format_surface_expr_prec(out, to, 0);
            out.push(']');
        }
        Expr::Struct(name, fields) => {
            out.push_str(name);
            out.push_str(" {");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                format_surface_expr_prec(out, f, 0);
            }
            out.push('}');
        }
        Expr::Variant(vname, cname, fields) => {
            out.push_str(vname);
            out.push('.');
            out.push_str(cname);
            out.push_str(" {");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                format_surface_expr_prec(out, f, 0);
            }
            out.push('}');
        }
        Expr::Vector(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                format_surface_expr_prec(out, item, 0);
            }
            out.push(']');
        }
        Expr::Call(name, args) if name == interpolation::WRITTEN_INTERPOLATION => {
            let [Expr::String(written)] = args.as_slice() else {
                unreachable!("the formatter keeps one source string")
            };
            out.push('"');
            out.push_str(written);
            out.push('"');
        }
        // A bare call can name a function or parameter. A control
        // can also supply the whole value of a binding or assignment.
        Expr::Call(name, args)
            if name == "count"
                && !LOCAL_CALLS.get().count
                && matches!(args.as_slice(), [Expr::Name(_)]) =>
        {
            format_surface_expr_prec(out, &args[0], 7);
            out.push_str(".count()");
        }
        Expr::Call(name, args)
            if args.len() == 1
                && (name == TRIM_METHOD || (name == "trim" && !LOCAL_CALLS.get().trim)) =>
        {
            format_surface_expr_prec(out, &args[0], 7);
            out.push_str(".trim()");
        }
        Expr::Call(name, args) => {
            out.push_str(name);
            out.push('(');
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                format_surface_expr_prec(out, arg, 0);
            }
            out.push(')');
        }
        Expr::Len(inner) => format_value_method(out, inner, "len", LOCAL_CALLS.get().len),
        Expr::Clone(inner) => format_value_method(out, inner, "clone", LOCAL_CALLS.get().clone),
        Expr::Box(inner) => {
            out.push_str("box(");
            format_surface_expr_prec(out, inner, 0);
            out.push(')');
        }
        Expr::Unary(op, inner) => {
            out.push_str(match op {
                Unary::Negate => "-",
                Unary::Not => "¬",
            });
            format_surface_expr_prec(out, inner, 6);
        }
        Expr::Binary(op, left, right) => {
            let left_min = if level == 3 { level + 1 } else { level };
            format_surface_expr_prec(out, left, left_min);
            out.push(' ');
            out.push_str(op.glyph());
            out.push(' ');
            format_surface_expr_prec(out, right, level + 1);
        }
        Expr::TasksEmpty(_) => out.push_str("tasks()"),
        Expr::Count(name) => {
            out.push_str(name);
            out.push_str(".count()");
        }
        Expr::Cond(choice, condition, chosen, other) => {
            out.push_str(match choice {
                crate::typed::Choice::Branch => "? ",
                crate::typed::Choice::Select => "‽ ",
            });
            format_surface_expr_prec(out, condition, 1);
            out.push_str(" → ");
            format_surface_expr_prec(out, chosen, 1);
            out.push_str(" │ ");
            format_surface_expr_prec(out, other, 0);
        }
        // `x ↦ e`, and `(x̄) ↦ e` with several parameters or none ([U27]).
        Expr::Lambda(parameters, body) => {
            if let [parameter] = parameters.as_slice() {
                out.push_str(parameter);
            } else {
                out.push('(');
                out.push_str(&parameters.join(", "));
                out.push(')');
            }
            out.push_str(" ↦ ");
            format_surface_expr_prec(out, body, 0);
        }
        Expr::String(value) => out.push_str(&string_literal(value)),
        other => out.push_str(&other.to_string()),
    }
    if level < minimum {
        out.push(')');
    }
}

/// The lines of a test `? condition` followed by `tail` ([Y8]). A condition
/// that is a chain of `∨` (or of `∧`) breaks before an operator where its
/// author broke it, and where a line would pass the width; a line that goes
/// on with the condition stands two spaces in from the `?`. A line is at
/// most `width` columns where the chain allows.
fn test_lines(
    prefix: &str,
    condition: &Expr,
    breaks: &[bool],
    tail: &str,
    width: usize,
) -> Vec<String> {
    let one_line = format!("{prefix}? {}{tail}", format_surface_expr(condition));
    let Expr::Binary(operator @ (Binary::Or | Binary::And), _, _) = condition else {
        return vec![one_line];
    };
    fn spine<'e>(expr: &'e Expr, operator: Binary, out: &mut Vec<&'e Expr>) {
        match expr {
            Expr::Binary(op, left, right) if *op == operator => {
                spine(left, operator, out);
                out.push(right);
            }
            other => out.push(other),
        }
    }
    let mut operands = Vec::new();
    spine(condition, *operator, &mut operands);
    let written = breaks.len() + 1 == operands.len() && breaks.iter().any(|b| *b);
    if !written && one_line.chars().count() <= width {
        return vec![one_line];
    }
    let texts: Vec<String> = operands
        .iter()
        .enumerate()
        .map(|(index, operand)| {
            let mut text = String::new();
            let minimum = operator.level() + u8::from(index > 0);
            format_surface_expr_prec(&mut text, operand, minimum);
            text
        })
        .collect();
    let mut out = Vec::new();
    let mut current = format!("{prefix}? {}", texts[0]);
    for (index, text) in texts.iter().enumerate().skip(1) {
        let piece = format!("{} {text}", operator.glyph());
        let after = if index + 1 == texts.len() {
            tail.chars().count()
        } else {
            0
        };
        let wide = current.chars().count() + 1 + piece.chars().count() + after > width;
        if (written && breaks[index - 1]) || wide {
            out.push(std::mem::take(&mut current));
            current = format!("{prefix}  {piece}");
        } else {
            current.push(' ');
            current.push_str(&piece);
        }
    }
    current.push_str(tail);
    out.push(current);
    out
}

fn format_surface_expr(expr: &Expr) -> String {
    let mut s = String::new();
    format_surface_expr_prec(&mut s, expr, 0);
    s
}

fn format_expr_list(exprs: &[Expr]) -> String {
    let items: Vec<String> = exprs.iter().map(format_surface_expr).collect();
    items.join(", ")
}

fn format_payload(payload: &[Expr]) -> String {
    if payload.is_empty() {
        String::new()
    } else {
        format!(" {{{}}}", format_expr_list(payload))
    }
}

fn format_leave_outputs(outputs: &[LeaveOut]) -> String {
    if outputs.is_empty() {
        return String::new();
    }
    let items: Vec<String> = outputs
        .iter()
        .map(|o| match &o.value {
            Expr::Name(n) if n == &o.name => o.name.clone(),
            other => format!("{}: {}", o.name, format_surface_expr(other)),
        })
        .collect();
    format!(" {{{}}}", items.join(", "))
}

fn format_arm_target_inline(target: &ArmTarget) -> Option<String> {
    match target {
        ArmTarget::None => None,
        ArmTarget::Name(name) => Some(name.clone()),
        ArmTarget::AdaptExit(alt, payload) => Some(format!("{alt}{}", format_payload(payload))),
        ArmTarget::SameExit => Some("■".to_string()),
        ArmTarget::Stmt(stmt) => Some(format_simple_stmt_inline(stmt)),
        ArmTarget::Block(_) => None,
        ArmTarget::Value(value) => Some(format_surface_expr(value)),
    }
}

/// `x := `, `~x: τ := `, `x ← ` or `p ← ` before a decision that gives a
/// value ([U26]).
fn format_value_slot(slot: &ValueSlot) -> String {
    match slot {
        ValueSlot::Bind { mutable, name, ty } => {
            let mut text = String::new();
            if *mutable {
                text.push('~');
            }
            text.push_str(name);
            if let Some(ty) = ty {
                text.push_str(&format!(": {}", format_surface_type(ty)));
            }
            text.push_str(" := ");
            text
        }
        ValueSlot::Assign(name) => format!("{name} ← "),
        ValueSlot::AssignPlace(target) => format!("{} ← ", format_place_inline(target)),
    }
}

/// The head of a decision: what it gives a value to, `■`, its site and its
/// operand.
fn decision_head(
    gives: Option<&ValueSlot>,
    site: Option<&String>,
    adapter: bool,
    operand: &SurfaceOperand,
) -> String {
    let mut head = gives.map(format_value_slot).unwrap_or_default();
    if adapter {
        head.push_str("■ ");
    } else if let Some(site) = site {
        head.push_str(&format!("{site}: "));
    }
    head.push_str(&format!("Δ {}", format_surface_operand(operand)));
    head
}

fn format_surface_call(call: &SurfaceCall) -> String {
    match call {
        SurfaceCall::Direct {
            mode,
            operation,
            arguments,
        } => {
            let prefix = match mode {
                CallMode::Sync => "",
                CallMode::Await => "await ",
                CallMode::Run => "run ",
                CallMode::AwaitNext => "await next ",
            };
            format!("{prefix}{operation}({})", format_expr_list(arguments))
        }
        SurfaceCall::Method {
            receiver,
            method,
            arguments,
            ..
        } => format!(
            "{}.{method}({})",
            format_surface_expr(receiver),
            format_expr_list(arguments)
        ),
        SurfaceCall::AwaitMethod(awaited) => format!(
            "await {}.{}({})",
            format_surface_expr(&awaited.receiver),
            awaited.method,
            format_expr_list(&awaited.arguments)
        ),
    }
}

fn format_surface_operand(operand: &SurfaceOperand) -> String {
    match operand {
        SurfaceOperand::Call(call) => format_surface_call(call),
        SurfaceOperand::AwaitNext(set) => format!("await next {set}"),
        SurfaceOperand::Expr(expr) => format_surface_expr(expr),
        SurfaceOperand::First(_) => "await first".to_string(),
    }
}

/// The operation of an operand of `await first` as its line writes it,
/// without `await` ([U28]).
fn format_first_operation(operand: &SurfaceOperand) -> String {
    match operand {
        SurfaceOperand::Call(SurfaceCall::Direct {
            operation,
            arguments,
            ..
        }) => format!("{operation}({})", format_expr_list(arguments)),
        SurfaceOperand::Call(SurfaceCall::AwaitMethod(awaited)) => format!(
            "{}.{}({})",
            format_surface_expr(&awaited.receiver),
            awaited.method,
            format_expr_list(&awaited.arguments)
        ),
        SurfaceOperand::AwaitNext(set) => format!("next {set}"),
        SurfaceOperand::Call(SurfaceCall::Method { .. })
        | SurfaceOperand::Expr(_)
        | SurfaceOperand::First(_) => {
            unreachable!("an operand of `await first` is awaited or `next`")
        }
    }
}

/// An arm on one line: its head, and its target after `→`.
fn format_arm_inline(arm: &SurfaceArm) -> String {
    let head = format_arm_head(arm);
    match format_arm_target_inline(&arm.target) {
        Some(target) => format!("{head} → {target}"),
        None => head,
    }
}

/// `Δ await first` and its lines ([U28], surface section 3): the arms of
/// every operand begin at one column, after the longest operation and its
/// colon; an operand whose line passes the width goes on before the `│` of
/// the first arm that does not fit, on a line that begins with that `│`
/// in the column of the arms; and the last line, `└ cancelled`, is the last
/// arm of a vertical decision, whose statement goes to its block where it
/// does not fit after the arrow.
fn format_first(
    line: u32,
    site: Option<&String>,
    firsts: &[FirstLine],
    arms: &[SurfaceArm],
    prefix: &str,
    lines: &mut FormatLines,
) {
    let head = decision_head(None, site, false, &SurfaceOperand::First(Vec::new()));
    lines.push_statement(line, prefix, &head, None);
    let operations: Vec<String> = firsts
        .iter()
        .map(|first| {
            let site = first
                .site
                .as_ref()
                .map_or_else(String::new, |site| format!("{site}: "));
            format!("{site}{}:", format_first_operation(&first.operand))
        })
        .collect();
    let column = operations
        .iter()
        .map(|operation| operation.chars().count())
        .max()
        .unwrap_or(0);
    let width = lines.width();
    for (first, operation) in firsts.iter().zip(&operations) {
        lines.mark(first.line);
        let lead = format!(
            "{prefix}├ {operation}{} ",
            " ".repeat(column - operation.chars().count())
        );
        let under = format!(
            "{prefix}{}",
            " ".repeat(lead.chars().count() - prefix.chars().count())
        );
        let mut wrapped = Vec::new();
        let mut current = lead;
        for (index, arm) in first.arms.iter().enumerate() {
            let arm = format_arm_inline(arm);
            if index == 0 {
                current.push_str(&arm);
            } else if current.chars().count() + 3 + arm.chars().count() <= width {
                current.push_str(&format!(" │ {arm}"));
            } else {
                wrapped.push(std::mem::replace(&mut current, format!("{under}│ {arm}")));
            }
        }
        wrapped.push(current);
        lines.extend_wrapped(wrapped);
    }
    for arm in arms {
        lines.mark(arm.line);
        let arm_head = format_arm_head(arm);
        let block: Option<&[SurfaceStmt]> = match &arm.target {
            ArmTarget::Block(block) => Some(block),
            ArmTarget::Stmt(stmt)
                if format!("{prefix}└ {}", format_arm_inline(arm))
                    .chars()
                    .count()
                    > width =>
            {
                Some(std::slice::from_ref(&**stmt))
            }
            _ => None,
        };
        let Some(block) = block else {
            let tail = format_arm_target_inline(&arm.target)
                .map_or_else(String::new, |target| format!(" → {target}"));
            lines.extend_wrapped(lines.arm_lines(arm, prefix, "└", &arm_head, &tail));
            continue;
        };
        lines.extend_wrapped(lines.arm_lines(arm, prefix, "└", &arm_head, " →"));
        let first = lines.text.len();
        for child in block {
            format_stmt(child, &format!("{prefix}  ┆ "), lines);
        }
        // A statement moved below its arm was written on the arm's line:
        // no comment goes between them.
        if !matches!(arm.target, ArmTarget::Block(_)) {
            lines.continued.extend(first..lines.text.len());
        }
    }
}

fn format_place_inline(place: &Place) -> String {
    let mut s = place.root.clone();
    for step in &place.steps {
        match step {
            PlaceStep::Field(f) => {
                s.push('.');
                s.push_str(f);
            }
            PlaceStep::Index(idx) => {
                s.push_str(&format!("[{idx}]"));
            }
        }
    }
    s
}

fn format_simple_stmt_inline(stmt: &SurfaceStmt) -> String {
    match stmt {
        SurfaceStmt::Written { stmt, .. } => format_simple_stmt_inline(stmt),
        SurfaceStmt::Bind {
            mutable,
            name,
            ty,
            value,
            ..
        } => {
            let mut s = String::new();
            if *mutable {
                s.push('~');
            }
            s.push_str(name);
            if let Some(ty) = ty {
                s.push_str(&format!(": {}", format_surface_type(ty)));
            }
            s.push_str(&format!(" := {}", format_surface_expr(value)));
            s
        }
        SurfaceStmt::Unpack {
            struct_name,
            names,
            value,
            ..
        } => format!(
            "{struct_name} {{{}}} := {}",
            names.join(", "),
            format_surface_expr(value)
        ),
        SurfaceStmt::Capture {
            mutable,
            name,
            ty,
            call,
            ..
        } => {
            let mut s = String::new();
            if *mutable {
                s.push('~');
            }
            s.push_str(name);
            if let Some(ty) = ty {
                s.push_str(&format!(": {}", format_surface_type(ty)));
            }
            s.push_str(&format!(" := capture {}", format_surface_call(call)));
            s
        }
        SurfaceStmt::Assign { name, value, .. } => {
            format!("{name} ← {}", format_surface_expr(value))
        }
        SurfaceStmt::AssignPlace { target, value, .. } => {
            format!(
                "{} ← {}",
                format_place_inline(target),
                format_surface_expr(value)
            )
        }
        SurfaceStmt::Oblige { formula, .. } => format!("⊢ {}", format_surface_expr(formula)),
        SurfaceStmt::Forward { call, .. } => format!("forward {}", format_surface_call(call)),
        SurfaceStmt::Call {
            mode,
            operation,
            arguments,
            ..
        } => {
            let prefix = match mode {
                CallMode::Sync => "",
                CallMode::Await => "await ",
                CallMode::Run => "run ",
                CallMode::AwaitNext => "await next ",
            };
            format!("{prefix}{operation}({})", format_expr_list(arguments))
        }
        SurfaceStmt::Spawn {
            operation,
            arguments,
            set,
            ..
        } => format!(
            "spawn {operation}({}) into {set}",
            format_expr_list(arguments)
        ),
        SurfaceStmt::Cancel { set, .. } => format!("cancel {set}"),
        SurfaceStmt::MethodCall {
            gives,
            receiver,
            method,
            arguments,
            ..
        } => {
            let mut text = gives.as_ref().map(format_value_slot).unwrap_or_default();
            if gives.is_some() && arguments.is_empty() && matches!(method.as_str(), "len" | "clone")
            {
                let local = LOCAL_CALLS.get();
                format_value_method(
                    &mut text,
                    receiver,
                    method,
                    if method == "len" {
                        local.len
                    } else {
                        local.clone
                    },
                );
            } else {
                format_surface_expr_prec(&mut text, receiver, 7);
                text.push_str(&format!(".{method}({})", format_expr_list(arguments)));
            }
            text
        }
        SurfaceStmt::Supervise {
            boundary,
            arguments,
            ..
        } => format!("supervise {boundary}({})", format_expr_list(arguments)),
        SurfaceStmt::Again {
            name, arguments, ..
        } => {
            if arguments.is_empty() {
                format!("↑ {name}")
            } else {
                format!("↑ {name}({})", format_expr_list(arguments))
            }
        }
        SurfaceStmt::Leave {
            alternative,
            outputs,
            ..
        } => match alternative {
            Some(alt) => format!("□ {alt}{}", format_leave_outputs(outputs)),
            None => "□".to_string(),
        },
        SurfaceStmt::Exit {
            alternative,
            payload,
            ..
        } => format!("■ {alternative}{}", format_payload(payload)),
        SurfaceStmt::ExitOutcome { name, .. } => format!("■ ▾{name}"),
        SurfaceStmt::Fault {
            message, assumed, ..
        } => {
            if *assumed {
                format!("assume ⊥ {message}")
            } else {
                format!("fault {message}")
            }
        }
        SurfaceStmt::Terminate { value, .. } => match value {
            Some(v) => format!("terminate {v}"),
            None => "terminate".to_string(),
        },
        SurfaceStmt::Escalate { .. } => "escalate".to_string(),
        SurfaceStmt::Recover { loop_name, .. } => format!("recover ↑ {loop_name}"),
        SurfaceStmt::Impossible { .. } => "⊥".to_string(),
        SurfaceStmt::Test {
            condition, body, ..
        } => {
            let inner = format_simple_stmt_inline(&body[0]);
            format!("? {} → {inner}", format_surface_expr(condition))
        }
        SurfaceStmt::Decide {
            site,
            adapter,
            operand,
            arms,
            gives,
            ..
        } => {
            let head = decision_head(gives.as_ref(), site.as_ref(), *adapter, operand);
            let arm_strs: Vec<String> = arms
                .iter()
                .map(|arm| {
                    let h = format_arm_head(arm);
                    if let Some(t) = format_arm_target_inline(&arm.target) {
                        format!("{h} → {t}")
                    } else {
                        h
                    }
                })
                .collect();
            format!("{head}: {}", arm_strs.join(" │ "))
        }
        SurfaceStmt::Loop { .. }
        | SurfaceStmt::ForAll { .. }
        | SurfaceStmt::Blank
        | SurfaceStmt::Comment(_) => String::new(),
    }
}

fn is_short_inline_stmt(stmt: &SurfaceStmt) -> bool {
    if let SurfaceStmt::Decide { vertical, .. } = stmt {
        if *vertical {
            return false;
        }
        // Render the decision with its own operand and arm breaks. The label
        // checks its prefix and alignment against the final width separately.
        let mut lines = FormatLines::default();
        format_stmt(stmt, "", &mut lines);
        return lines.text.len() == 1;
    }
    if let SurfaceStmt::Written { text, stmt, .. } = stmt {
        // Grouping can disappear when the expression is printed. Only a
        // surviving list break requires the statements below their label.
        let mut printed = vec![format_simple_stmt_inline(stmt)];
        keep_list_breaks(text, "", &mut printed, usize::MAX);
        return printed.len() == 1;
    }
    matches!(
        stmt,
        SurfaceStmt::Bind { .. }
            | SurfaceStmt::Unpack { .. }
            | SurfaceStmt::Capture { .. }
            | SurfaceStmt::Assign { .. }
            | SurfaceStmt::AssignPlace { .. }
            | SurfaceStmt::Oblige { .. }
            | SurfaceStmt::Forward { .. }
            | SurfaceStmt::Call { .. }
            | SurfaceStmt::Spawn { .. }
            | SurfaceStmt::Cancel { .. }
            | SurfaceStmt::MethodCall { .. }
            | SurfaceStmt::Supervise { .. }
            | SurfaceStmt::Again { .. }
            | SurfaceStmt::Leave { .. }
            | SurfaceStmt::Exit { .. }
            | SurfaceStmt::ExitOutcome { .. }
            | SurfaceStmt::Fault { .. }
            | SurfaceStmt::Terminate { .. }
            | SurfaceStmt::Escalate { .. }
            | SurfaceStmt::Recover { .. }
            | SurfaceStmt::Impossible { .. }
    )
}

fn is_inline_test_stmt(stmt: &SurfaceStmt) -> bool {
    match stmt {
        SurfaceStmt::Written { stmt, .. } => is_inline_test_stmt(stmt),
        SurfaceStmt::Test { inline, body, .. } => {
            *inline && body.len() == 1 && is_inline_test_stmt(&body[0])
        }
        SurfaceStmt::Decide { vertical, arms, .. } => {
            !*vertical
                && !arms
                    .iter()
                    .any(|arm| matches!(arm.target, ArmTarget::Block(_)))
        }
        other => is_short_inline_stmt(other),
    }
}

fn format_items(items: &[SurfaceItem], prefix: &str, in_loop: bool, lines: &mut FormatLines) {
    let mut idx = 0usize;
    while idx < items.len() {
        match &items[idx] {
            SurfaceItem::Blank => {
                lines.push(prefix.trim_end().to_string());
                idx += 1;
            }
            SurfaceItem::Comment(c) => {
                lines.mark(c.line);
                lines.push(format!("{prefix}┄{}", c.text));
                idx += 1;
            }
            SurfaceItem::Stmt(stmt) => {
                format_stmt(stmt, prefix, lines);
                idx += 1;
            }
            SurfaceItem::Label { mask, body, .. } => {
                let label_prefix = replace_last_segment_with_label(prefix, in_loop);
                let width = lines.width();
                // The short form of a label, its mask padded to `column`
                // columns, where it fits; a label whose short form does not
                // fit has its statements below it (section 3).
                let short = |item: &SurfaceItem, column: usize| -> Option<String> {
                    let SurfaceItem::Label {
                        inline, mask, body, ..
                    } = item
                    else {
                        return None;
                    };
                    if !*inline
                        || body.is_empty()
                        || body.len() > 2
                        || !body.iter().all(is_short_inline_stmt)
                    {
                        return None;
                    }
                    let mask = format_mask(mask);
                    let pad = " ".repeat(column.saturating_sub(mask.chars().count()));
                    let stmts: Vec<String> = body.iter().map(format_simple_stmt_inline).collect();
                    let line = format!("{label_prefix}{mask}:{pad} {}", stmts.join("; "));
                    (line.chars().count() <= width).then_some(line)
                };
                let mask_width = |item: &SurfaceItem| match item {
                    SurfaceItem::Label { mask, .. } => format_mask(mask).chars().count(),
                    _ => 0,
                };
                if let Some(line) = short(&items[idx], 0).filter(|_| !names_one_alternative(mask)) {
                    // A label that names several alternatives is not aligned
                    // with the labels beside it (section 3).
                    lines.mark(mask.line());
                    lines.push(line);
                    idx += 1;
                } else if short(&items[idx], 0).is_some() {
                    // Align consecutive short inline labels (`[G10]`) where
                    // each still fits.
                    let start = idx;
                    let mut end = idx + 1;
                    let mut column = mask_width(&items[idx]);
                    while let Some(
                        next @ SurfaceItem::Label {
                            mask: next_mask, ..
                        },
                    ) = items.get(end)
                    {
                        let widest = column.max(mask_width(next));
                        if names_one_alternative(next_mask)
                            && items[start..=end]
                                .iter()
                                .all(|item| short(item, widest).is_some())
                        {
                            column = widest;
                            end += 1;
                        } else {
                            break;
                        }
                    }
                    for item in &items[start..end] {
                        let SurfaceItem::Label { mask, .. } = item else {
                            unreachable!();
                        };
                        lines.mark(mask.line());
                        lines.push(short(item, column).expect("each label of the run fits"));
                    }
                    idx = end;
                } else {
                    lines.mark(mask.line());
                    let mask_str = format_mask(mask);
                    lines.push(format!("{label_prefix}{mask_str}"));
                    let dash_prefix = format!("{prefix}┆ ");
                    for stmt in body {
                        format_stmt(stmt, &dash_prefix, lines);
                    }
                    idx += 1;
                }
            }
        }
    }
}

/// Whether a label's mask names one alternative: the bodies of a run of such
/// labels are aligned (section 3).
fn names_one_alternative(mask: &Mask) -> bool {
    matches!(mask, Mask::Path { .. } | Mask::Not { .. })
}

fn replace_last_segment_with_label(prefix: &str, in_loop: bool) -> String {
    if in_loop && let Some(before) = prefix.strip_suffix("║ ") {
        return format!("{before}╠═ ");
    }
    if let Some(before) = prefix.strip_suffix("│ ") {
        return format!("{before}╞═ ");
    }
    format!("{prefix}╞═ ")
}

fn format_stmt(stmt: &SurfaceStmt, prefix: &str, lines: &mut FormatLines) {
    let line = match stmt {
        SurfaceStmt::Written { line, text, stmt } => {
            lines.mark(*line);
            let mut wrapped = wrap_line(prefix, &format_simple_stmt_inline(stmt), lines.width());
            keep_list_breaks(text, prefix, &mut wrapped, lines.width());
            lines.extend_wrapped(wrapped);
            return;
        }
        SurfaceStmt::Bind { line, .. }
        | SurfaceStmt::Unpack { line, .. }
        | SurfaceStmt::Capture { line, .. }
        | SurfaceStmt::Assign { line, .. }
        | SurfaceStmt::AssignPlace { line, .. }
        | SurfaceStmt::Oblige { line, .. }
        | SurfaceStmt::Test { line, .. }
        | SurfaceStmt::Decide { line, .. }
        | SurfaceStmt::Forward { line, .. }
        | SurfaceStmt::Call { line, .. }
        | SurfaceStmt::Spawn { line, .. }
        | SurfaceStmt::Cancel { line, .. }
        | SurfaceStmt::MethodCall { line, .. }
        | SurfaceStmt::Loop { line, .. }
        | SurfaceStmt::ForAll { line, .. }
        | SurfaceStmt::Supervise { line, .. }
        | SurfaceStmt::Again { line, .. }
        | SurfaceStmt::Leave { line, .. }
        | SurfaceStmt::Exit { line, .. }
        | SurfaceStmt::ExitOutcome { line, .. }
        | SurfaceStmt::Fault { line, .. }
        | SurfaceStmt::Terminate { line, .. }
        | SurfaceStmt::Escalate { line, .. }
        | SurfaceStmt::Recover { line, .. }
        | SurfaceStmt::Impossible { line, .. } => *line,
        SurfaceStmt::Blank => {
            lines.push(prefix.trim_end().to_string());
            return;
        }
        SurfaceStmt::Comment(c) => {
            lines.mark(c.line);
            lines.push(format!("{prefix}┄{}", c.text));
            return;
        }
    };
    lines.mark(line);
    match stmt {
        SurfaceStmt::Test {
            inline,
            condition,
            breaks,
            body,
            written_condition,
            written_inline,
            ..
        } => {
            let width = lines.width();
            // A line of the condition that does not fit is wrapped at its
            // lists.
            let push = |lines: &mut FormatLines, test: Vec<String>, tail: &str| {
                let mut wrapped = test
                    .iter()
                    .flat_map(|part| {
                        wrap_line(prefix, part.strip_prefix(prefix).unwrap_or(part), width)
                    })
                    .collect();
                if let Some(source) = written_inline.as_ref().filter(|_| tail != " →") {
                    keep_list_breaks(source, prefix, &mut wrapped, width);
                } else if let Some(condition) = written_condition {
                    keep_list_breaks(&format!("{condition}{tail}"), prefix, &mut wrapped, width);
                } else {
                    lines.keep_written(line, Marker::None, prefix, &mut wrapped);
                }
                lines.extend_wrapped(wrapped);
            };
            if *inline && body.len() == 1 && is_inline_test_stmt(&body[0]) {
                let tail = format!(" → {}", format_simple_stmt_inline(&body[0]));
                let test = test_lines(prefix, condition, breaks, &tail, width);
                // A body that does not fit after the condition goes below it.
                if test
                    .last()
                    .is_some_and(|line| line.chars().count() <= width)
                {
                    push(lines, test, &tail);
                    return;
                }
            }
            push(
                lines,
                test_lines(prefix, condition, breaks, " →", width),
                " →",
            );
            let dash_prefix = format!("{prefix}┆ ");
            for child in body {
                format_stmt(child, &dash_prefix, lines);
            }
        }
        SurfaceStmt::Decide {
            vertical,
            site,
            adapter,
            operand,
            arms,
            line,
            written_operand,
            gives,
        } => {
            if let SurfaceOperand::First(firsts) = operand {
                format_first(*line, site.as_ref(), firsts, arms, prefix, lines);
                return;
            }
            let head = decision_head(gives.as_ref(), site.as_ref(), *adapter, operand);

            let has_block = arms
                .iter()
                .any(|arm| matches!(arm.target, ArmTarget::Block(_)));
            if !*vertical && !has_block {
                let arm_strs: Vec<String> = arms
                    .iter()
                    .map(|arm| {
                        let h = format_arm_head(arm);
                        if let Some(t) = format_arm_target_inline(&arm.target) {
                            format!("{h} → {t}")
                        } else {
                            h
                        }
                    })
                    .collect();
                let one_line = format!("{prefix}{head}: {}", arm_strs.join(" │ "));
                if one_line.chars().count() <= lines.width() {
                    let written = (written_operand.is_some()
                        || arms.iter().any(|arm| arm.written.is_some()))
                    .then(|| {
                        let operand = written_operand.as_deref().unwrap_or(&head);
                        let arms = arms
                            .iter()
                            .zip(&arm_strs)
                            .map(|(arm, canonical)| {
                                arm.written.as_ref().unwrap_or(canonical).as_str()
                            })
                            .collect::<Vec<_>>();
                        format!("{operand}: {}", arms.join(" │ "))
                    });
                    lines.push_statement(
                        *line,
                        prefix,
                        &one_line[prefix.len()..],
                        written.as_deref(),
                    );
                    return;
                }
            }

            // Vertical decision (`├ ` / `└ `) with aligned `→` arrows. An
            // ordinary statement that does not fit moves to a block. Other
            // arms continue on the same rail ([Y7], [Y8], [U13]).
            lines.push_statement(*line, prefix, &head, written_operand.as_deref());
            let arm_heads: Vec<String> = arms.iter().map(format_arm_head).collect();
            let targets: Vec<Option<String>> = arms
                .iter()
                .map(|arm| format_arm_target_inline(&arm.target))
                .collect();
            let marker = |index: usize| {
                if index + 1 == arms.len() {
                    "└"
                } else {
                    "├"
                }
            };
            let mut unaligned: Vec<_> = arms
                .iter()
                .enumerate()
                .map(|(index, arm)| {
                    let tail = targets[index]
                        .as_ref()
                        .map_or_else(String::new, |target| format!(" → {target}"));
                    lines.arm_lines(arm, prefix, marker(index), &arm_heads[index], &tail)
                })
                .collect();
            // A continued arrow has no column on the junction line. It cannot
            // determine the alignment of the neighboring single-line arms.
            let first_line_arrow: Vec<_> =
                unaligned.iter().map(|arm| arm[0].contains(" → ")).collect();
            let mut below = vec![false; arms.len()];
            // The arms that do not fit even without the alignment move first;
            // the arrows of the rest are aligned again, which can only narrow
            // their column, and the arms that do not fit then move too.
            let max_head = loop {
                let max_head = (0..arms.len())
                    .filter(|&index| first_line_arrow[index] && !below[index])
                    .map(|index| arm_heads[index].chars().count())
                    .max()
                    .unwrap_or(0);
                let movable = |index: usize| {
                    !below[index] && !*adapter && matches!(arms[index].target, ArmTarget::Stmt(_))
                };
                let fits = |index: usize, column: usize| {
                    let target = targets[index].as_deref().unwrap_or_default();
                    let head = arm_heads[index].chars().count().max(column);
                    prefix.chars().count() + 2 + head + 3 + target.chars().count() <= lines.width()
                };
                let mut moving: Vec<usize> = (0..arms.len())
                    .filter(|&index| movable(index) && !fits(index, 0))
                    .collect();
                if moving.is_empty() {
                    moving = (0..arms.len())
                        .filter(|&index| movable(index) && !fits(index, max_head))
                        .collect();
                }
                if moving.is_empty() {
                    break max_head;
                }
                for index in moving {
                    below[index] = true;
                }
            };

            for (idx, (arm, arm_head)) in arms.iter().zip(&arm_heads).enumerate() {
                lines.mark(arm.line);
                let is_last = idx + 1 == arms.len();
                let marker = marker(idx);
                let block: Option<&[SurfaceStmt]> = match &arm.target {
                    ArmTarget::Block(block_stmts) => Some(block_stmts),
                    ArmTarget::Stmt(stmt) if below[idx] => Some(std::slice::from_ref(&**stmt)),
                    _ => None,
                };
                if let Some(block_stmts) = block {
                    lines.extend_wrapped(lines.arm_lines(arm, prefix, marker, arm_head, " →"));
                    let first = lines.text.len();
                    let block_prefix = if is_last {
                        format!("{prefix}  ┆ ")
                    } else {
                        format!("{prefix}│ ┆ ")
                    };
                    for child in block_stmts {
                        format_stmt(child, &block_prefix, lines);
                    }
                    // A statement moved below its arm was written on the
                    // arm's line: no comment goes between them.
                    if below[idx] {
                        lines.continued.extend(first..lines.text.len());
                    }
                    continue;
                }
                let padding = max_head.saturating_sub(arm_head.chars().count());
                if padding > 0 && first_line_arrow[idx] {
                    let target = targets[idx]
                        .as_deref()
                        .expect("an inline arrow has a target");
                    let tail = format!("{} → {target}", " ".repeat(padding));
                    lines.extend_wrapped(lines.arm_lines(arm, prefix, marker, arm_head, &tail));
                } else {
                    lines.extend_wrapped(std::mem::take(&mut unaligned[idx]));
                }
            }
        }
        SurfaceStmt::Loop {
            name,
            parameters,
            invariant,
            body,
            ..
        } => {
            if parameters.is_empty() {
                lines.push(format!("{prefix}↻ {name}"));
            } else {
                let params: Vec<String> = parameters
                    .iter()
                    .map(|p| {
                        let tilde = if p.mutable { "~" } else { "" };
                        format!(
                            "{tilde}{}: {} := {}",
                            p.name,
                            format_surface_type(&p.ty),
                            format_surface_expr(&p.initial)
                        )
                    })
                    .collect();
                lines.push(format!("{prefix}↻ {name}({})", params.join(", ")));
            }
            let loop_prefix = format!("{prefix}║ ");
            let rest = if let Some(inv) = invariant {
                let (leading, rest) = body.split_at(inv.leading);
                format_items(leading, &loop_prefix, true, lines);
                lines.mark(inv.line);
                lines.push_statement(
                    inv.line,
                    &loop_prefix,
                    &format!("⊢ {}", format_surface_expr(&inv.formula)),
                    inv.written.as_deref(),
                );
                rest
            } else {
                body
            };
            format_items(rest, &loop_prefix, true, lines);
        }
        SurfaceStmt::ForAll {
            names,
            collection,
            until,
            body,
            ..
        } => {
            let until = until
                .as_ref()
                .map(|end| format!("..{}", format_surface_expr(end)))
                .unwrap_or_default();
            lines.push(format!(
                "{prefix}∀ {} ∈ {}{until}",
                names.join(", "),
                format_surface_expr(collection)
            ));
            let loop_prefix = format!("{prefix}║ ");
            format_items(body, &loop_prefix, true, lines);
        }
        other => {
            lines.push_statement(line, prefix, &format_simple_stmt_inline(other), None);
        }
    }
}

fn collect_called_operations(statements: &[Statement], callees: &mut Vec<String>) {
    for statement in statements {
        match &statement.command {
            Command::Decide { operation, .. }
            | Command::Capture { operation, .. }
            | Command::Spawn {
                control: operation, ..
            } => {
                // [F3]: a member's effects count toward the control that
                // spawns it, as a callee's do.
                if !callees.contains(operation) {
                    callees.push(operation.clone());
                }
            }
            Command::Loop { body, .. } => collect_called_operations(body, callees),
            Command::Boundary {
                body, contingency, ..
            } => {
                collect_called_operations(body, callees);
                collect_called_operations(contingency, callees);
            }
            Command::Supervise { boundary, .. } => {
                let tag = format!("@boundary:{boundary}");
                if !callees.contains(&tag) {
                    callees.push(tag);
                }
            }
            _ => {}
        }
    }
}

/// `aliases` gives the instances of each generic declaration, which a call
/// names by the name of the declaration ([U24]).
fn infer_private_effects(declarations: &mut [Declaration], aliases: &HashMap<String, Vec<String>>) {
    let mut boundary_callees: HashMap<String, Vec<String>> = HashMap::new();
    for declaration in declarations.iter() {
        if let Declaration::Boundary(bnd) = declaration {
            let mut cs = Vec::new();
            collect_called_operations(&bnd.body, &mut cs);
            collect_called_operations(&bnd.contingency, &mut cs);
            boundary_callees.insert(bnd.name.clone(), cs);
        }
    }
    let declared_controls: HashSet<String> = declarations
        .iter()
        .filter_map(|d| match d {
            Declaration::Control(c) => Some(c.name.clone()),
            _ => None,
        })
        .collect();
    loop {
        let mut known_uses: HashMap<String, Vec<String>> = HashMap::new();
        for declaration in declarations.iter() {
            if let Declaration::Control(control) = declaration {
                known_uses.insert(control.name.clone(), control.uses.clone());
            }
        }
        if !declared_controls.contains("emit") {
            known_uses.insert(
                "emit".to_string(),
                vec![crate::typed::BuiltinOp::EMIT_EFFECT.to_string()],
            );
        }
        for (template, instances) in aliases {
            let mut effects: Vec<String> = Vec::new();
            for instance in instances {
                for effect in known_uses.get(instance).into_iter().flatten() {
                    if !effects.contains(effect) {
                        effects.push(effect.clone());
                    }
                }
            }
            known_uses.insert(template.clone(), effects);
        }
        for (bname, cs) in &boundary_callees {
            let mut b_effects = Vec::new();
            for c in cs {
                if let Some(effs) = known_uses.get(c) {
                    for e in effs {
                        if !b_effects.contains(e) {
                            b_effects.push(e.clone());
                        }
                    }
                }
            }
            known_uses.insert(format!("@boundary:{bname}"), b_effects);
        }
        let mut changed = false;
        for declaration in declarations.iter_mut() {
            if let Declaration::Control(control) = declaration
                && !control.public
                && !control.external
            {
                let mut callees = Vec::new();
                collect_called_operations(&control.body, &mut callees);
                for callee in callees {
                    if let Some(effects) = known_uses.get(&callee) {
                        for effect in effects {
                            if !control.uses.contains(effect) {
                                control.uses.push(effect.clone());
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}
