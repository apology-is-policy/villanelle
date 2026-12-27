//! The reader of the core text form.
//!
//! The form is the notation of `docs/v2/core.md`: guarded statements,
//! `selector ▷ command`, with the glyphs of Rails and no sugar. Every glyph
//! has a spelling in ASCII, the one the surface document gives it ([G8])
//! where it has one. `docs/v2/oracle.md` states the grammar.

use crate::int::Int;
use crate::syntax::{
    Alternative, Arm, BehaviorDecl, BehaviorLine, BehaviorRule, BehaviorState, BehaviorStep,
    Binary, BoundaryDecl, CallMode, Command, Control, Declaration, Expr, FirstOperand, Function,
    LocalCalls, LoopParameter, OutcomeDecl, Parameter, Place, PlaceStep, PolicyDecl, PolicyEvent,
    PolicyLine, PolicyRule, PolicyState, PolicyStep, PolicySubject, Program, RequireDecl,
    ResourceDecl, Selector, Statement, StructDecl, TRIM_METHOD, Unary, VariantConstructor,
    VariantDecl,
};
use crate::typed::{BorrowMode, Callable, CallableResult, Choice, Kind, Type};
use std::fmt;

#[derive(Clone, Debug)]
pub struct ParseError {
    pub line: u32,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Name(String),
    TextJoin,
    TextStep,
    Number(String),
    /// A float literal: digits with a decimal point, an exponent or both.
    Float(String),
    String(String),
    Top,
    Guard,
    Arms,
    Arrow,
    Delta,
    Exit,
    Leave,
    Loop,
    Again,
    Test,
    /// `‽`, the select: a conditional that evaluates both branches ([E-Select]).
    Select,
    Oblige,
    When,
    Impossible,
    Assign,
    Bind,
    Bar,
    Colon,
    Comma,
    Dot,
    /// `..`, between the bounds of a slice ([E-Slice]).
    Range,
    Tilde,
    Amp,
    Move,
    EmptyMap,
    MapArrow,
    /// `↦` of a lambda ([W15]).
    MapsTo,
    In,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    LeftAngle,
    RightAngle,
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
    Function,
    Pub,
    Uses,
    Faults,
    Fault,
    Assume,
    Struct,
    Variant,
    Outcome,
    Resource,
    Boundary,
    Contingency,
    Supervise,
    Terminate,
    Escalate,
    Recover,
    Capture,
    Contingent,
    Async,
    Await,
    Run,
    Spawn,
    Cancel,
    Mod,
    True,
    False,
    End,
}

#[derive(Clone, Debug)]
struct Token {
    tok: Tok,
    line: u32,
    first_on_line: bool,
}

fn word(text: &str) -> Tok {
    match text {
        "delta" => Tok::Delta,
        "exit" | "exits" => Tok::Exit,
        "leave" => Tok::Leave,
        "loop" => Tok::Loop,
        "again" => Tok::Again,
        "if" => Tok::Test,
        "where" => Tok::Oblige,
        "when" => Tok::When,
        "impossible" => Tok::Impossible,
        "mutable" => Tok::Tilde,
        "ref" => Tok::Amp,
        "move" => Tok::Move,
        "control" => Tok::Control,
        "extern" => Tok::Extern,
        "function" => Tok::Function,
        "pub" => Tok::Pub,
        "uses" => Tok::Uses,
        "faults" => Tok::Faults,
        "fault" => Tok::Fault,
        "assume" => Tok::Assume,
        "struct" => Tok::Struct,
        "variant" => Tok::Variant,
        "outcome" => Tok::Outcome,
        "resource" => Tok::Resource,
        "boundary" => Tok::Boundary,
        "contingency" => Tok::Contingency,
        "supervise" => Tok::Supervise,
        "terminate" => Tok::Terminate,
        "escalate" => Tok::Escalate,
        "recover" => Tok::Recover,
        "capture" => Tok::Capture,
        "contingent" => Tok::Contingent,
        "async" => Tok::Async,
        "await" => Tok::Await,
        "run" => Tok::Run,
        "spawn" => Tok::Spawn,
        "cancel" => Tok::Cancel,
        "mod" => Tok::Mod,
        "true" => Tok::True,
        "false" => Tok::False,
        _ => Tok::Name(text.to_string()),
    }
}

fn lex(source: &str) -> Result<Vec<Token>, ParseError> {
    lex_with(source, false)
}

/// [`lex`], and with `stands` the name of a type that stands for a type
/// parameter too (`‹f.p›`), which no program writes ([T1a]).
fn lex_with(source: &str, stands: bool) -> Result<Vec<Token>, ParseError> {
    let characters: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = 1u32;
    let mut first_on_line = true;
    while index < characters.len() {
        let character = characters[index];
        let following = characters.get(index + 1).copied();
        if character == '\n' {
            line += 1;
            first_on_line = true;
            index += 1;
            continue;
        }
        if character.is_whitespace() {
            index += 1;
            continue;
        }
        if character == '┄' || (character == '/' && following == Some('/')) {
            while index < characters.len() && characters[index] != '\n' {
                index += 1;
            }
            continue;
        }
        if character == '"' {
            let start_line = line;
            index += 1;
            let mut value = String::new();
            let mut closed = false;
            while index < characters.len() {
                let ch = characters[index];
                if ch == '"' {
                    index += 1;
                    closed = true;
                    break;
                }
                if ch == '\n' {
                    line += 1;
                }
                if ch == '\\' {
                    index += 1;
                    let Some(&esc) = characters.get(index) else {
                        return Err(ParseError {
                            line: start_line,
                            message: "unterminated string escape".to_string(),
                        });
                    };
                    match esc {
                        '"' => value.push('"'),
                        '\\' => value.push('\\'),
                        'n' => value.push('\n'),
                        'r' => value.push('\r'),
                        't' => value.push('\t'),
                        '{' => value.push('{'),
                        '}' => value.push('}'),
                        other => {
                            return Err(ParseError {
                                line,
                                message: format!("unknown escape `\\{other}` in string literal"),
                            });
                        }
                    }
                    index += 1;
                } else {
                    value.push(ch);
                    index += 1;
                }
            }
            if !closed {
                return Err(ParseError {
                    line: start_line,
                    message: "unterminated string literal".to_string(),
                });
            }
            tokens.push(Token {
                tok: Tok::String(value),
                line: start_line,
                first_on_line,
            });
            first_on_line = false;
            continue;
        }
        let start = index;
        let tok = if character == '$' {
            index += 1;
            while characters
                .get(index)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                index += 1;
            }
            let name: String = characters[start..index].iter().collect();
            match name.as_str() {
                "$text_join" => Tok::TextJoin,
                "$text_step" => Tok::TextStep,
                _ => {
                    return Err(ParseError {
                        line,
                        message: format!("unknown core operation `{name}`"),
                    });
                }
            }
        } else if character.is_ascii_alphabetic() || character == '_' {
            while index < characters.len()
                && (characters[index].is_ascii_alphanumeric() || characters[index] == '_')
            {
                index += 1;
            }
            word(&characters[start..index].iter().collect::<String>())
        } else if stands && character == '‹' && characters[index..].contains(&'›') {
            while characters[index] != '›' {
                index += 1;
            }
            index += 1;
            Tok::Name(characters[start..index].iter().collect())
        } else if character.is_ascii_digit() {
            let digits = |index: &mut usize| {
                while *index < characters.len() && characters[*index].is_ascii_digit() {
                    *index += 1;
                }
            };
            digits(&mut index);
            let digit_at = |at: usize| characters.get(at).is_some_and(char::is_ascii_digit);
            let mut float = false;
            // [E-Float]: `1.5`, `1e9`, `2.5e-3`. A decimal point is part of
            // the literal only before a digit.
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
            let pair = |second: char| following == Some(second);
            let (tok, length) = match character {
                '⊤' => (Tok::Top, 1),
                '▷' => (Tok::Guard, 1),
                '▸' => (Tok::Arms, 1),
                'Δ' => (Tok::Delta, 1),
                '→' => (Tok::Arrow, 1),
                '■' => (Tok::Exit, 1),
                '□' => (Tok::Leave, 1),
                '↻' => (Tok::Loop, 1),
                '↑' => (Tok::Again, 1),
                '?' => (Tok::Test, 1),
                '‽' => (Tok::Select, 1),
                '⊢' => (Tok::Oblige, 1),
                '⇐' => (Tok::When, 1),
                '⊥' => (Tok::Impossible, 1),
                '←' => (Tok::Assign, 1),
                '│' => (Tok::Bar, 1),
                '≠' => (Tok::NotEqual, 1),
                '≤' => (Tok::LessEqual, 1),
                '≥' => (Tok::GreaterEqual, 1),
                '∧' => (Tok::And, 1),
                '∨' => (Tok::Or, 1),
                '¬' => (Tok::Not, 1),
                '÷' => (Tok::Slash, 1),
                '~' => (Tok::Tilde, 1),
                '▾' => (Tok::Move, 1),
                '∅' => (Tok::EmptyMap, 1),
                '⇀' => (Tok::MapArrow, 1),
                '↦' => (Tok::MapsTo, 1),
                '∈' => (Tok::In, 1),
                '⟨' => (Tok::LeftAngle, 1),
                '⟩' => (Tok::RightAngle, 1),
                ',' => (Tok::Comma, 1),
                '.' if pair('.') => (Tok::Range, 2),
                '.' => (Tok::Dot, 1),
                '(' => (Tok::LeftParen, 1),
                ')' => (Tok::RightParen, 1),
                '{' => (Tok::LeftBrace, 1),
                '}' => (Tok::RightBrace, 1),
                '[' => (Tok::LeftBracket, 1),
                ']' => (Tok::RightBracket, 1),
                '+' if pair('%') => (Tok::WrapPlus, 2),
                '+' if pair('|') => (Tok::SatPlus, 2),
                '+' => (Tok::Plus, 1),
                '-' if pair('%') => (Tok::WrapMinus, 2),
                '-' if pair('|') => (Tok::SatMinus, 2),
                '-' => (Tok::Minus, 1),
                '*' if pair('%') => (Tok::WrapStar, 2),
                '*' if pair('|') => (Tok::SatStar, 2),
                '*' => (Tok::Star, 1),
                '/' => (Tok::Slash, 1),
                ':' if pair('=') => (Tok::Bind, 2),
                ':' => (Tok::Colon, 1),
                '|' if pair('>') => (Tok::Guard, 2),
                '|' if pair('|') => (Tok::Or, 2),
                '|' if pair('=') && characters.get(index + 2) == Some(&'>') => (Tok::MapArrow, 3),
                '|' if pair('-') && characters.get(index + 2) == Some(&'>') => (Tok::MapsTo, 3),
                '|' => (Tok::Bar, 1),
                '&' if pair('&') => (Tok::And, 2),
                '&' => (Tok::Amp, 1),
                '>' if pair('>') => (Tok::Arms, 2),
                '>' if pair('=') => (Tok::GreaterEqual, 2),
                '>' => (Tok::Greater, 1),
                '<' if pair('-') => (Tok::Assign, 2),
                '<' if pair('=') => (Tok::LessEqual, 2),
                '<' => (Tok::Less, 1),
                '!' if pair('?') => (Tok::Select, 2),
                '!' if pair('=') => (Tok::NotEqual, 2),
                '!' => (Tok::Not, 1),
                '=' if pair('=') => (Tok::Equal, 2),
                '=' if pair('>') => (Tok::Arrow, 2),
                '=' => (Tok::Equal, 1),
                other => {
                    return Err(ParseError {
                        line,
                        message: format!("the character `{other}` is not part of the core text"),
                    });
                }
            };
            index += length;
            tok
        };
        tokens.push(Token {
            tok,
            line,
            first_on_line,
        });
        first_on_line = false;
    }
    tokens.push(Token {
        tok: Tok::End,
        line,
        first_on_line: true,
    });
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    calls: LocalCalls,
}

type Parsed<T> = Result<T, ParseError>;

impl Parser {
    fn peek(&self) -> &Tok {
        &self.tokens[self.position].tok
    }

    fn peek_at(&self, offset: usize) -> &Tok {
        self.tokens
            .get(self.position + offset)
            .map(|t| &t.tok)
            .unwrap_or(&Tok::End)
    }

    fn line(&self) -> u32 {
        self.tokens[self.position].line
    }

    fn first_on_line(&self) -> bool {
        self.tokens[self.position].first_on_line
    }

    fn advance(&mut self) -> Tok {
        let tok = self.tokens[self.position].tok.clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        tok
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        if self.peek() == tok {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error<T>(&self, message: impl Into<String>) -> Parsed<T> {
        Err(ParseError {
            line: self.line(),
            message: message.into(),
        })
    }

    fn expect(&mut self, tok: Tok, what: &str) -> Parsed<()> {
        if self.eat(&tok) {
            Ok(())
        } else {
            self.error(format!("expected {what}, found {}", describe(self.peek())))
        }
    }

    /// The rest of the name of a closed instance ([U24] of the surface):
    /// `⟨τ, …⟩` right after `name`, as the printer writes it
    /// (`pair⟨u8, bool⟩`). Only `⟨` opens it, so `<` stays a comparison.
    fn instance_suffix(&mut self, name: String) -> Parsed<String> {
        if self.peek() != &Tok::LeftAngle || self.first_on_line() {
            return Ok(name);
        }
        self.advance();
        let mut arguments = Vec::new();
        loop {
            arguments.push(self.ty()?.to_string());
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        if !self.eat(&Tok::RightAngle) {
            return self.error(format!(
                "expected `⟩` after the types of `{name}⟨…`, found {}",
                describe(self.peek())
            ));
        }
        Ok(format!("{name}⟨{}⟩", arguments.join(", ")))
    }

    /// A name, which may be that of a closed instance (`f⟨τ̄⟩`).
    fn instance_name(&mut self, what: &str) -> Parsed<String> {
        let name = self.name(what)?;
        self.instance_suffix(name)
    }

    /// The name of an operation: a name or that of a closed instance, and
    /// after an instance name `.m`, the control `m` of an implementation
    /// (`t⟨τ⟩.m`, [U25]).
    fn operation_name(&mut self, what: &str) -> Parsed<String> {
        let name = self.instance_name(what)?;
        if name.ends_with('⟩')
            && self.peek() == &Tok::Dot
            && matches!(self.peek_at(1), Tok::Name(_))
        {
            self.advance();
            let member = self.name("a control of an implementation")?;
            return Ok(format!("{name}.{member}"));
        }
        Ok(name)
    }

    fn name(&mut self, what: &str) -> Parsed<String> {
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
            // Allow `outcome` as an operation name (`Δ outcome(x)`).
            Tok::TextStep if what == "an operation" => {
                self.advance();
                Ok("$text_step".to_string())
            }
            Tok::Outcome if what == "an operation" => {
                self.advance();
                Ok("outcome".to_string())
            }
            other => self.error(format!("expected {what}, found {}", describe(&other))),
        }
    }

    fn effect_name(&mut self) -> Parsed<String> {
        let mut out = self.name("an effect")?;
        while self.eat(&Tok::Dot) {
            out.push('.');
            out.push_str(&self.name("an effect")?);
        }
        Ok(out)
    }

    fn eat_open_angle(&mut self) -> bool {
        self.eat(&Tok::LeftAngle) || self.eat(&Tok::Less)
    }

    fn expect_close_angle(&mut self) -> Parsed<()> {
        if self.eat(&Tok::RightAngle) || self.eat(&Tok::Greater) {
            Ok(())
        } else {
            self.error(format!(
                "expected `⟩` or `>`, found {}",
                describe(self.peek())
            ))
        }
    }

    fn ty(&mut self) -> Parsed<Type> {
        if self.peek() == &Tok::LeftParen {
            return self.callable_ty();
        }
        if self.eat(&Tok::And) {
            let mode = if self.eat(&Tok::Tilde) {
                BorrowMode::Exclusive
            } else {
                BorrowMode::Shared
            };
            let inner = self.ty()?;
            return Ok(Type::Ref(
                BorrowMode::Shared,
                Box::new(Type::Ref(mode, Box::new(inner))),
            ));
        }
        if self.eat(&Tok::Amp) {
            let mode = if self.eat(&Tok::Tilde) {
                BorrowMode::Exclusive
            } else {
                BorrowMode::Shared
            };
            let inner = self.ty()?;
            return Ok(Type::Ref(mode, Box::new(inner)));
        }
        let left = self.base_ty()?;
        if self.eat(&Tok::MapArrow) {
            let right = self.base_ty()?;
            return Ok(Type::Map(Box::new(left), Box::new(right)));
        }
        Ok(left)
    }

    /// `(τ̄) → τ` or `(τ̄) ■ K`, a callable type ([W14]).
    fn callable_ty(&mut self) -> Parsed<Type> {
        self.expect(Tok::LeftParen, "`(`")?;
        let mut parameters = Vec::new();
        while !self.eat(&Tok::RightParen) {
            if !parameters.is_empty() {
                self.expect(Tok::Comma, "`,`")?;
            }
            parameters.push(self.ty()?);
        }
        let result = if self.eat(&Tok::Arrow) {
            CallableResult::Function(self.ty()?)
        } else if self.eat(&Tok::Exit) {
            let mut alternatives = Vec::new();
            for alternative in self.contract_alternatives(false)? {
                if alternative.condition.is_some() {
                    return self.error("a callable type has no condition ([W14])");
                }
                let fields = alternative
                    .fields
                    .into_iter()
                    .map(|field| (field.name, field.ty))
                    .collect();
                alternatives.push((alternative.name, fields));
            }
            CallableResult::Control(alternatives)
        } else {
            return self.error("expected `→` or `■` after the parameter types of a callable type");
        };
        Ok(Type::Callable(Box::new(Callable { parameters, result })))
    }

    fn base_ty(&mut self) -> Parsed<Type> {
        if self.eat(&Tok::LeftBracket) {
            let elem = self.ty()?;
            self.expect(Tok::RightBracket, "`]`")?;
            return Ok(Type::Vector(Box::new(elem)));
        }
        if self.eat(&Tok::Outcome) {
            if !self.eat_open_angle() {
                return self.error("expected `⟨` or `<` after `outcome`");
            }
            let name = self.operation_name("an outcome or control name")?;
            self.expect_close_angle()?;
            return Ok(Type::OutcomeNamed(name));
        }
        let name = self.name("a type")?;
        if name == "vector" && self.eat_open_angle() {
            let elem = self.ty()?;
            self.expect_close_angle()?;
            return Ok(Type::Vector(Box::new(elem)));
        }
        if name == "map" && self.eat_open_angle() {
            let k = self.ty()?;
            self.expect(Tok::Comma, "`,`")?;
            let v = self.ty()?;
            self.expect_close_angle()?;
            return Ok(Type::Map(Box::new(k), Box::new(v)));
        }
        if name == "tasks" && self.eat_open_angle() {
            let producer = self.operation_name("a producer control name")?;
            self.expect_close_angle()?;
            return Ok(Type::TasksNamed(producer));
        }
        if name == "box" && self.eat_open_angle() {
            let inner = self.ty()?;
            self.expect_close_angle()?;
            return Ok(Type::Box(Box::new(inner)));
        }
        if name == "cell" && self.eat_open_angle() {
            let inner = self.ty()?;
            self.expect_close_angle()?;
            return Ok(Type::Cell(Box::new(inner)));
        }
        if (name == "promise" || name == "future") && self.eat_open_angle() {
            let inner = Box::new(self.ty()?);
            self.expect_close_angle()?;
            return Ok(if name == "promise" {
                Type::Promise(inner)
            } else {
                Type::Future(inner)
            });
        }
        let name = self.instance_suffix(name)?;
        Ok(Type::from_name(&name).unwrap_or(Type::Named(name)))
    }

    fn field_list(&mut self, open: Tok, close: Tok) -> Parsed<Vec<Parameter>> {
        self.field_list_impl(open, close, false)
    }

    fn eat_origin_keyword(&mut self) -> bool {
        if self.eat(&Tok::In) {
            return true;
        }
        if matches!(self.peek(), Tok::Name(w) if w == "in" || w == "from") {
            self.advance();
            return true;
        }
        false
    }

    fn field_list_impl(
        &mut self,
        open: Tok,
        close: Tok,
        allow_origins: bool,
    ) -> Parsed<Vec<Parameter>> {
        let mut out = Vec::new();
        self.expect(open, "an opening delimiter")?;
        while !self.eat(&close) {
            if !out.is_empty() {
                self.expect(Tok::Comma, "`,`")?;
            }
            let name = self.name("a field or parameter name")?;
            self.expect(Tok::Colon, "`:`")?;
            let ty = self.ty()?;
            let mut origins = Vec::new();
            if allow_origins && self.eat_origin_keyword() {
                origins.push(self.origin_name()?);
                while self.peek() == &Tok::Comma
                    && matches!(self.peek_at(1), Tok::Name(_))
                    && self.peek_at(2) != &Tok::Colon
                {
                    self.advance();
                    origins.push(self.origin_name()?);
                }
            }
            out.push(Parameter { name, ty, origins });
        }
        Ok(out)
    }

    fn parameters(&mut self) -> Parsed<Vec<Parameter>> {
        self.field_list(Tok::LeftParen, Tok::RightParen)
    }

    /// An origin of a payload field: a parameter `y`, or `y.*`, the shared
    /// borrows of the view behind `y` ([T4]).
    fn origin_name(&mut self) -> Parsed<String> {
        let name = self.name("an origin parameter name")?;
        if self.peek() == &Tok::Dot && self.peek_at(1) == &Tok::Star {
            self.advance();
            self.advance();
            return Ok(format!("{name}.*"));
        }
        Ok(name)
    }

    fn contract_alternatives(&mut self, allow_origins: bool) -> Parsed<Vec<Alternative>> {
        self.expect(Tok::LeftBrace, "`{` to open the contract")?;
        let mut contract = Vec::new();
        loop {
            let name = self.name("an alternative")?;
            let fields = if self.peek() == &Tok::LeftBrace {
                self.field_list_impl(Tok::LeftBrace, Tok::RightBrace, allow_origins)?
            } else {
                Vec::new()
            };
            let condition = if self.eat(&Tok::When) {
                Some(self.expr()?)
            } else {
                None
            };
            contract.push(Alternative {
                name,
                fields,
                condition,
            });
            if !self.eat(&Tok::Bar) {
                break;
            }
        }
        self.expect(Tok::RightBrace, "`}` to close the contract")?;
        Ok(contract)
    }

    fn at_copy_word(&self) -> bool {
        matches!(self.peek(), Tok::Name(w) if w == "copy")
    }

    fn is_view_struct_start(&self) -> bool {
        matches!(self.peek(), Tok::Name(w) if w == "view") && self.peek_at(1) == &Tok::Struct
    }

    /// Whether the next word is `word`, which is a name everywhere else, and
    /// a name follows it: no statement begins with two names.
    fn at_word_and_name(&self, word: &str) -> bool {
        matches!(self.peek(), Tok::Name(w) if w == word) && matches!(self.peek_at(1), Tok::Name(_))
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let is = matches!(self.peek(), Tok::Name(w) if w == word);
        if is {
            self.advance();
        }
        is
    }

    fn is_declaration_start(&self) -> bool {
        matches!(
            self.peek(),
            Tok::End
                | Tok::Function
                | Tok::Pub
                | Tok::Extern
                | Tok::Async
                | Tok::Control
                | Tok::Contingent
                | Tok::Struct
                | Tok::Variant
                | Tok::Outcome
                | Tok::Boundary
        ) || self.is_view_struct_start()
            || self.at_word_and_name("policy")
            || self.at_word_and_name("require")
            || self.at_word_and_name("behavior")
            || (self.at_copy_word() && matches!(self.peek_at(1), Tok::Struct | Tok::Variant))
    }

    fn program(&mut self) -> Parsed<Program> {
        let mut declarations = Vec::new();
        loop {
            let line = self.line();
            if self.is_view_struct_start() {
                self.advance();
                self.advance();
                declarations.push(Declaration::Struct(
                    self.struct_decl(false, false, true, line)?,
                ));
                continue;
            }
            if self.peek() == &Tok::Boundary
                || (self.peek() == &Tok::Async && self.peek_at(1) == &Tok::Boundary)
            {
                let is_async = self.eat(&Tok::Async);
                self.advance();
                declarations.push(Declaration::Boundary(self.boundary_decl(line, is_async)?));
                continue;
            }
            match self.peek() {
                Tok::End => return Ok(Program { declarations }),
                Tok::Function => {
                    self.advance();
                    declarations.push(Declaration::Function(self.function(line)?));
                }
                _ if self.at_word_and_name("require") => {
                    self.advance();
                    declarations.push(Declaration::Require(self.require_decl(line)?));
                }
                _ if self.at_word_and_name("behavior") => {
                    self.advance();
                    declarations.push(Declaration::Behavior(self.behavior_decl(line)?));
                }
                _ if self.is_declaration_start() || self.at_copy_word() => {
                    let public = self.eat(&Tok::Pub);
                    if self.at_word_and_name("policy") {
                        self.advance();
                        declarations.push(Declaration::Policy(self.policy_decl(public, line)?));
                        continue;
                    }
                    if self.eat(&Tok::Function) {
                        declarations.push(Declaration::Function(self.function(line)?));
                        continue;
                    }
                    if self.eat(&Tok::Outcome) {
                        declarations.push(Declaration::Outcome(self.outcome_decl(public, line)?));
                        continue;
                    }
                    if self.is_view_struct_start() {
                        self.advance();
                        self.advance();
                        declarations.push(Declaration::Struct(
                            self.struct_decl(public, false, true, line)?,
                        ));
                        continue;
                    }
                    let is_copy = self.at_copy_word();
                    if is_copy {
                        self.advance();
                    }
                    if self.eat(&Tok::Struct) {
                        declarations.push(Declaration::Struct(
                            self.struct_decl(public, is_copy, false, line)?,
                        ));
                        continue;
                    }
                    if self.eat(&Tok::Variant) {
                        declarations.push(Declaration::Variant(
                            self.variant_decl(public, is_copy, line)?,
                        ));
                        continue;
                    }
                    if is_copy {
                        return self.error("`copy` is only allowed before `struct` or `variant`");
                    }
                    let mut contingent = self.eat(&Tok::Contingent);
                    let external = self.eat(&Tok::Extern);
                    if !contingent {
                        contingent = self.eat(&Tok::Contingent);
                    }
                    let is_async = self.eat(&Tok::Async);
                    if external && !public && !contingent && !is_async && self.eat(&Tok::Resource) {
                        declarations.push(Declaration::Resource(self.resource_decl(line)?));
                        continue;
                    }
                    declarations.push(Declaration::Control(
                        self.control(public, external, is_async, contingent, line)?,
                    ));
                }
                other => {
                    return self
                        .error(format!("expected a declaration, found {}", describe(other)));
                }
            }
        }
    }

    fn struct_decl(
        &mut self,
        public: bool,
        is_copy: bool,
        is_view: bool,
        line: u32,
    ) -> Parsed<StructDecl> {
        let name = self.instance_name("a struct name")?;
        let fields = self.field_list(Tok::LeftBrace, Tok::RightBrace)?;
        Ok(StructDecl {
            name,
            public,
            is_copy,
            is_view,
            fields,
            line,
        })
    }

    fn variant_decl(&mut self, public: bool, is_copy: bool, line: u32) -> Parsed<VariantDecl> {
        let name = self.instance_name("a variant name")?;
        self.expect(Tok::LeftBrace, "`{` to open the variant")?;
        let mut constructors = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            if !constructors.is_empty() && !self.eat(&Tok::Bar) {
                self.expect(Tok::Comma, "`│` or `,` between variant constructors")?;
            }
            let ctor_name = self.name("a constructor name")?;
            let fields = if self.peek() == &Tok::LeftBrace {
                self.field_list(Tok::LeftBrace, Tok::RightBrace)?
            } else {
                Vec::new()
            };
            constructors.push(VariantConstructor {
                name: ctor_name,
                fields,
            });
        }
        Ok(VariantDecl {
            name,
            public,
            is_copy,
            constructors,
            line,
        })
    }

    fn outcome_decl(&mut self, public: bool, line: u32) -> Parsed<OutcomeDecl> {
        let name = self.name("an outcome name")?;
        let alternatives = self.contract_alternatives(false)?;
        Ok(OutcomeDecl {
            name,
            public,
            alternatives,
            line,
        })
    }

    fn resource_decl(&mut self, line: u32) -> Parsed<ResourceDecl> {
        let name = self.name("a resource name")?;
        let keeps = if self.eat_word("keeps") {
            self.policy_names()?
        } else {
            Vec::new()
        };
        let on_fault_release = if matches!(self.peek(), Tok::Name(w) if w == "on") {
            self.advance();
            self.expect(Tok::Fault, "`fault` after `on`")?;
            let rel = self.name("`release`")?;
            if rel != "release" {
                return self.error("expected `release` after `on fault`");
            }
            true
        } else {
            false
        };
        Ok(ResourceDecl {
            name,
            on_fault_release,
            kind: Kind::Must,
            keeps,
            line,
        })
    }

    fn policy_names(&mut self) -> Parsed<Vec<String>> {
        let mut names = vec![self.name("a policy name")?];
        while self.eat(&Tok::Comma) {
            names.push(self.name("a policy name")?);
        }
        Ok(names)
    }

    /// `require f satisfies p̄` after its first word ([W20]).
    fn require_decl(&mut self, line: u32) -> Parsed<RequireDecl> {
        let control = self.operation_name("the name of a control")?;
        if !self.eat_word("satisfies") {
            return self.error(format!(
                "expected `satisfies` and the names of policies, found {}",
                describe(self.peek())
            ));
        }
        Ok(RequireDecl {
            control,
            policies: self.policy_names()?,
            line,
        })
    }

    /// A policy after the word `policy` ([W19], [W21]).
    fn policy_decl(&mut self, public: bool, line: u32) -> Parsed<PolicyDecl> {
        let name = self.name("a policy name")?;
        let subject = if self.eat(&Tok::LeftParen) {
            let name = self.name("the subject of the policy")?;
            self.expect(Tok::Colon, "`:` and the resource type of the subject")?;
            let resource = self.name("a resource type")?;
            self.expect(Tok::RightParen, "`)` after the subject")?;
            Some((name, resource))
        } else {
            None
        };
        self.expect(Tok::LeftBrace, "`{` to open the policy")?;
        let mut states = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            let line = self.line();
            let name = self.name("a state of the policy")?;
            self.expect(Tok::LeftBrace, "`{` to open the lines of the state")?;
            let mut lines = Vec::new();
            while !self.eat(&Tok::RightBrace) {
                lines.push(PolicyLine {
                    line: self.line(),
                    rule: self.policy_rule()?,
                });
            }
            states.push(PolicyState { name, lines, line });
        }
        Ok(PolicyDecl {
            name,
            public,
            subject,
            states,
            line,
        })
    }

    fn policy_rule(&mut self) -> Parsed<PolicyRule> {
        if self.eat(&Tok::Uses) {
            let effect = self.effect_name()?;
            self.forbidden()?;
            return Ok(PolicyRule::Effect(effect));
        }
        if self.eat(&Tok::Exit) {
            let alternative = if self.peek() == &Tok::Arrow {
                None
            } else {
                Some(self.name("an alternative")?)
            };
            self.forbidden()?;
            return Ok(PolicyRule::Exit(alternative));
        }
        let operation = self.operation_name("the name of an operation")?;
        let subject = if self.eat(&Tok::LeftParen) {
            let first = self.name("the subject of the policy")?;
            let (parameter, name) = if self.eat(&Tok::Colon) {
                (Some(first), self.name("the subject of the policy")?)
            } else {
                (None, first)
            };
            self.expect(Tok::RightParen, "`)` after the subject")?;
            Some(PolicySubject { parameter, name })
        } else {
            None
        };
        let event = PolicyEvent { operation, subject };
        if !self.eat(&Tok::Arms) {
            self.forbidden()?;
            return Ok(PolicyRule::Forbidden(event));
        }
        let mut steps = Vec::new();
        loop {
            let alternative = if self.eat(&Tok::Fault) {
                "fault".to_string()
            } else {
                self.name("an alternative")?
            };
            self.expect(Tok::Arrow, "`→` and the state that follows")?;
            let target = if self.eat(&Tok::Impossible) {
                None
            } else {
                Some(self.name("a state of the policy or `⊥`")?)
            };
            steps.push(PolicyStep {
                alternative,
                target,
            });
            if !self.eat(&Tok::Bar) {
                return Ok(PolicyRule::Steps(event, steps));
            }
        }
    }

    /// A behavior after the word `behavior` ([W22]).
    fn behavior_decl(&mut self, line: u32) -> Parsed<BehaviorDecl> {
        let control = self.operation_name("the name of a control")?;
        self.expect(Tok::LeftBrace, "`{` to open the behavior")?;
        let mut states = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            let line = self.line();
            let name = self.name("a state of the behavior")?;
            self.expect(Tok::LeftBrace, "`{` to open the lines of the state")?;
            let mut lines = Vec::new();
            while !self.eat(&Tok::RightBrace) {
                lines.push(BehaviorLine {
                    line: self.line(),
                    rule: self.behavior_rule()?,
                });
            }
            states.push(BehaviorState { name, lines, line });
        }
        Ok(BehaviorDecl {
            control,
            states,
            line,
        })
    }

    fn behavior_rule(&mut self) -> Parsed<BehaviorRule> {
        if self.eat(&Tok::Exit) {
            return Ok(BehaviorRule::Exit(self.name("an alternative")?));
        }
        for (word, rule) in [
            (
                Tok::Spawn,
                BehaviorRule::Spawn as fn(String, String) -> BehaviorRule,
            ),
            (Tok::Cancel, BehaviorRule::Cancel),
        ] {
            if self.eat(&word) {
                let member = self.operation_name("the name of a control")?;
                self.expect(Tok::Arrow, "`→` and the state that follows")?;
                return Ok(rule(member, self.name("a state of the behavior")?));
            }
        }
        // An operation can have the name `next`, and `▸` follows it then.
        if self.at_word_and_name("next") {
            self.advance();
            let member = self.operation_name("the name of a control")?;
            return Ok(BehaviorRule::Next(member, self.behavior_steps()?));
        }
        let operation = self.operation_name("the name of an operation")?;
        Ok(BehaviorRule::Operation(operation, self.behavior_steps()?))
    }

    fn behavior_steps(&mut self) -> Parsed<Vec<BehaviorStep>> {
        self.expect(Tok::Arms, "`▸` and the ways in which it completes")?;
        let mut steps = Vec::new();
        loop {
            let alternative = if self.eat(&Tok::Fault) {
                "fault".to_string()
            } else {
                self.name("an alternative")?
            };
            self.expect(Tok::Arrow, "`→` and the state that follows")?;
            let target = self.name("a state of the behavior")?;
            steps.push(BehaviorStep {
                alternative,
                target,
            });
            if !self.eat(&Tok::Bar) {
                return Ok(steps);
            }
        }
    }

    fn forbidden(&mut self) -> Parsed<()> {
        self.expect(Tok::Arrow, "`→ ⊥`")?;
        self.expect(Tok::Impossible, "`⊥` after `→`")
    }

    fn boundary_decl(&mut self, line: u32, is_async: bool) -> Parsed<BoundaryDecl> {
        let name = self.name("a boundary name")?;
        let mut parameters = Vec::new();
        let mut mutable = Vec::new();
        self.expect(Tok::LeftParen, "`(`")?;
        while !self.eat(&Tok::RightParen) {
            if !parameters.is_empty() {
                self.expect(Tok::Comma, "`,` or `)`")?;
            }
            let marked = self.eat(&Tok::Tilde);
            let name = self.name("a parameter name")?;
            self.expect(Tok::Colon, "`:`")?;
            let ty = self.ty()?;
            if marked {
                mutable.push(name.clone());
            }
            parameters.push(Parameter {
                name,
                ty,
                origins: Vec::new(),
            });
        }
        let mut retains = Vec::new();
        if self.eat_word("retains") {
            loop {
                retains.push(self.name("a retained parameter name")?);
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
        }
        self.expect(Tok::LeftBrace, "`{` to open the boundary body")?;
        let body = self.statements(true)?;
        self.expect(Tok::RightBrace, "`}` to close the boundary body")?;
        self.expect(Tok::Contingency, "`contingency`")?;
        self.expect(Tok::LeftParen, "`(`")?;
        let message = self.name("the fault message parameter")?;
        if self.eat(&Tok::Colon) {
            let ty = self.ty()?;
            if ty != Type::String {
                return self.error("the fault message parameter of a contingency must be `string`");
            }
        }
        self.expect(Tok::RightParen, "`)`")?;
        self.expect(Tok::LeftBrace, "`{` to open the contingency body")?;
        let contingency = self.statements(true)?;
        self.expect(Tok::RightBrace, "`}` to close the contingency body")?;
        Ok(BoundaryDecl {
            is_async,
            name,
            parameters,
            mutable,
            retains,
            body,
            message,
            contingency,
            line,
        })
    }

    fn function(&mut self, line: u32) -> Parsed<Function> {
        let name = self.instance_name("a function name")?;
        let parameters = self.parameters()?;
        let precondition = if self.eat(&Tok::Oblige) {
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(Tok::Colon, "`:` and the result type")?;
        let result = self.ty()?;
        self.expect(Tok::Bind, "`:=`")?;
        let body = self.expr()?;
        Ok(Function {
            name,
            parameters,
            precondition,
            result,
            body,
            line,
        })
    }

    fn control(
        &mut self,
        public: bool,
        external: bool,
        is_async: bool,
        contingent: bool,
        line: u32,
    ) -> Parsed<Control> {
        self.expect(Tok::Control, "`control`")?;
        let name = self.operation_name("a control name")?;
        let parameters = self.parameters()?;
        let global = self.calls;
        self.calls = global.with_parameters(&parameters);
        let precondition = if self.eat(&Tok::Oblige) {
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(Tok::Exit, "`■` and the contract")?;
        let contract = self.contract_alternatives(true)?;
        let faults = self.eat(&Tok::Faults);
        let mut uses = Vec::new();
        if self.eat(&Tok::Uses) {
            loop {
                uses.push(self.effect_name()?);
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
        }
        self.eat(&Tok::Bind);
        let body = if external {
            Vec::new()
        } else {
            self.statements(false)?
        };
        self.calls = global;
        Ok(Control {
            name,
            public,
            external,
            is_async,
            contingent,
            faults,
            parameters,
            precondition,
            contract,
            uses,
            body,
            line,
        })
    }

    /// The statements of a body. A control body ends at the next declaration;
    /// a loop or boundary body ends at its closing brace.
    fn statements(&mut self, braced: bool) -> Parsed<Vec<Statement>> {
        let mut out = Vec::new();
        loop {
            if braced && self.peek() == &Tok::RightBrace {
                return Ok(out);
            }
            if !braced && self.is_declaration_start() {
                return Ok(out);
            }
            if matches!(self.peek(), Tok::Number(_)) && self.first_on_line() {
                self.advance();
            }
            let line = self.line();
            let selector = self.selector()?;
            self.expect(Tok::Guard, "`▷` after the selector")?;
            let command = self.command()?;
            out.push(Statement {
                selector,
                command,
                line,
            });
        }
    }

    fn selector(&mut self) -> Parsed<Selector> {
        let mut left = self.selector_and()?;
        while self.eat(&Tok::Or) {
            left = Selector::Or(Box::new(left), Box::new(self.selector_and()?));
        }
        Ok(left)
    }

    fn selector_and(&mut self) -> Parsed<Selector> {
        let mut left = self.selector_unary()?;
        while self.eat(&Tok::And) {
            left = Selector::And(Box::new(left), Box::new(self.selector_unary()?));
        }
        Ok(left)
    }

    fn selector_unary(&mut self) -> Parsed<Selector> {
        if self.eat(&Tok::Not) {
            return Ok(Selector::Not(Box::new(self.selector_unary()?)));
        }
        // The word is no reserved one: `top.a` is an atom of the site `top`.
        let is_word = matches!(self.peek(), Tok::Name(word) if word == "top");
        if is_word && self.peek_at(1) != &Tok::Dot {
            self.advance();
            return Ok(Selector::Top);
        }
        if self.eat(&Tok::Top) {
            return Ok(Selector::Top);
        }
        if self.eat(&Tok::LeftParen) {
            let inner = self.selector()?;
            self.expect(Tok::RightParen, "`)`")?;
            return Ok(inner);
        }
        let site = self.name("a selector")?;
        self.expect(Tok::Dot, "`.` and an alternative")?;
        let alternative = self.name("an alternative")?;
        Ok(Selector::Atom(site, alternative))
    }

    fn arms(&mut self) -> Parsed<Vec<Arm>> {
        let mut out = Vec::new();
        if !self.eat(&Tok::Arms) {
            return Ok(out);
        }
        loop {
            let alternative = self.name("an alternative")?;
            let mut names = Vec::new();
            if self.eat(&Tok::LeftBrace) {
                while !self.eat(&Tok::RightBrace) {
                    if !names.is_empty() {
                        self.expect(Tok::Comma, "`,`")?;
                    }
                    let mutable = self.eat(&Tok::Tilde);
                    let pat_name = self.name("a payload name")?;
                    if mutable {
                        names.push(format!("~{pat_name}"));
                    } else {
                        names.push(pat_name);
                    }
                }
            }
            out.push(Arm { alternative, names });
            if !self.eat(&Tok::Bar) {
                return Ok(out);
            }
        }
    }

    fn payload(&mut self) -> Parsed<Vec<Expr>> {
        let mut out = Vec::new();
        if self.eat(&Tok::LeftBrace) {
            while !self.eat(&Tok::RightBrace) {
                if !out.is_empty() {
                    self.expect(Tok::Comma, "`,`")?;
                }
                out.push(self.expr()?);
            }
        }
        Ok(out)
    }

    fn arguments(&mut self) -> Parsed<Vec<Expr>> {
        let mut out = Vec::new();
        self.expect(Tok::LeftParen, "`(`")?;
        while !self.eat(&Tok::RightParen) {
            if !out.is_empty() {
                self.expect(Tok::Comma, "`,`")?;
            }
            out.push(self.argument()?);
        }
        Ok(out)
    }

    /// An argument: an expression, or a lambda `x ↦ e` or `(x̄) ↦ e` ([W15]).
    fn argument(&mut self) -> Parsed<Expr> {
        if matches!(self.peek(), Tok::Name(_)) && self.peek_at(1) == &Tok::MapsTo {
            let parameter = self.name("a parameter of the lambda")?;
            self.advance();
            return Ok(Expr::Lambda(vec![parameter], Box::new(self.expr()?)));
        }
        if self.peek() == &Tok::LeftParen {
            let mut offset = 1;
            let mut names = 0;
            loop {
                match self.peek_at(offset) {
                    Tok::Name(_) if offset == 1 || self.peek_at(offset - 1) == &Tok::Comma => {
                        names += 1;
                        offset += 1;
                    }
                    Tok::Comma if names > 0 && matches!(self.peek_at(offset - 1), Tok::Name(_)) => {
                        offset += 1;
                    }
                    Tok::RightParen if self.peek_at(offset + 1) == &Tok::MapsTo => {
                        self.advance();
                        let mut parameters = Vec::new();
                        while !self.eat(&Tok::RightParen) {
                            if !parameters.is_empty() {
                                self.expect(Tok::Comma, "`,`")?;
                            }
                            parameters.push(self.name("a parameter of the lambda")?);
                        }
                        self.expect(Tok::MapsTo, "`↦`")?;
                        return Ok(Expr::Lambda(parameters, Box::new(self.expr()?)));
                    }
                    _ => break,
                }
            }
        }
        self.expr()
    }

    fn command(&mut self) -> Parsed<Command> {
        match self.peek().clone() {
            Tok::Oblige => {
                self.advance();
                Ok(Command::Oblige(self.expr()?))
            }
            Tok::Impossible => {
                self.advance();
                Ok(Command::Impossible)
            }
            Tok::Fault => {
                self.advance();
                Ok(Command::Fault {
                    message: self.expr()?,
                    assumed: false,
                })
            }
            Tok::Assume => {
                self.advance();
                self.expect(Tok::Impossible, "`⊥` after `assume`")?;
                Ok(Command::Fault {
                    message: self.expr()?,
                    assumed: true,
                })
            }
            Tok::Supervise => {
                self.advance();
                let boundary = self.name("a boundary name")?;
                let arguments = self.arguments()?;
                Ok(Command::Supervise {
                    boundary,
                    arguments,
                })
            }
            Tok::Spawn => {
                self.advance();
                let control = self.operation_name("an async control name")?;
                let arguments = self.arguments()?;
                let into_word = self.name("`into`")?;
                if into_word != "into" {
                    return self.error(format!("expected `into`, found `{into_word}`"));
                }
                let set = self.name("a task set name")?;
                Ok(Command::Spawn {
                    control,
                    arguments,
                    set,
                })
            }
            Tok::Cancel => {
                self.advance();
                let set = self.name("a task set name")?;
                Ok(Command::Cancel { set })
            }
            Tok::Terminate => {
                self.advance();
                let status = if !self.first_on_line()
                    && !matches!(self.peek(), Tok::RightBrace | Tok::End)
                {
                    Some(self.expr()?)
                } else {
                    None
                };
                Ok(Command::Terminate(status))
            }
            Tok::Escalate => {
                self.advance();
                Ok(Command::Escalate)
            }
            Tok::Recover => {
                self.advance();
                self.expect(Tok::Again, "`↑` after `recover`")?;
                let loop_name = self.name("the name of a loop")?;
                Ok(Command::Recover { loop_name })
            }
            Tok::Exit => {
                self.advance();
                let alternative = self.name("an alternative")?;
                Ok(Command::Exit {
                    alternative,
                    payload: self.payload()?,
                })
            }
            Tok::Leave => {
                self.advance();
                let alternative = self.name("an alternative")?;
                Ok(Command::Leave {
                    alternative,
                    payload: self.payload()?,
                })
            }
            Tok::Again => {
                self.advance();
                let name = self.name("the name of a loop")?;
                let arguments = if self.peek() == &Tok::LeftParen {
                    self.arguments()?
                } else {
                    Vec::new()
                };
                Ok(Command::Again { name, arguments })
            }
            Tok::Tilde => {
                self.advance();
                let name = self.name("a name")?;
                self.bind_or_capture(true, name)
            }
            Tok::Name(name) => {
                self.advance();
                let name = self.instance_suffix(name)?;
                match self.peek() {
                    Tok::LeftBrace => {
                        self.advance();
                        let mut names = Vec::new();
                        while !self.eat(&Tok::RightBrace) {
                            if !names.is_empty() {
                                self.expect(Tok::Comma, "`,`")?;
                            }
                            let mutable = self.eat(&Tok::Tilde);
                            let field_var = self.name("a variable name")?;
                            if mutable {
                                names.push(format!("~{field_var}"));
                            } else {
                                names.push(field_var);
                            }
                        }
                        self.expect(Tok::Bind, "`:=` after struct pattern")?;
                        let value = self.expr()?;
                        Ok(Command::Unpack {
                            struct_name: name,
                            names,
                            value,
                        })
                    }
                    Tok::Dot | Tok::LeftBracket => {
                        let mut steps = Vec::new();
                        while matches!(self.peek(), Tok::Dot | Tok::LeftBracket) {
                            if self.eat(&Tok::Dot) {
                                steps.push(PlaceStep::Field(self.name("a field name")?));
                            } else if self.eat(&Tok::LeftBracket) {
                                let idx = self.expr()?;
                                self.expect(Tok::RightBracket, "`]`")?;
                                steps.push(PlaceStep::Index(idx));
                            }
                        }
                        self.expect(Tok::Assign, "`←` after place")?;
                        let value = self.expr()?;
                        Ok(Command::AssignPlace {
                            target: Place { root: name, steps },
                            value,
                        })
                    }
                    Tok::Assign => {
                        self.advance();
                        Ok(Command::Assign {
                            name,
                            value: self.expr()?,
                        })
                    }
                    Tok::Bind => self.bind_or_capture(false, name),
                    Tok::Colon => match self.peek_at(1) {
                        Tok::Test => {
                            self.position += 2;
                            Ok(Command::Test {
                                site: name,
                                condition: self.expr()?,
                            })
                        }
                        Tok::Delta => {
                            self.position += 2;
                            if self.peek() == &Tok::Await
                                && matches!(self.peek_at(1), Tok::Name(w) if w == "first")
                                && self.peek_at(2) == &Tok::LeftBrace
                            {
                                self.position += 3;
                                return self.first_form(name);
                            }
                            let (mode, operation, arguments) = self.operation_call()?;
                            Ok(Command::Decide {
                                site: name,
                                mode,
                                operation,
                                arguments,
                                arms: self.arms()?,
                            })
                        }
                        Tok::Loop => {
                            self.position += 2;
                            self.loop_statement(name)
                        }
                        Tok::Boundary => {
                            self.position += 2;
                            self.lexical_boundary(name)
                        }
                        _ => self.bind_or_capture(false, name),
                    },
                    other => self.error(format!(
                        "expected `:=`, `←` or `:` after `{name}`, found {}",
                        describe(other)
                    )),
                }
            }
            other => self.error(format!("expected a command, found {}", describe(&other))),
        }
    }

    fn operation_call(&mut self) -> Parsed<(CallMode, String, Vec<Expr>)> {
        if self.eat(&Tok::Await) {
            if matches!(self.peek(), Tok::Name(w) if w == "next")
                && (self.peek_at(1) == &Tok::LeftParen || matches!(self.peek_at(1), Tok::Name(_)))
            {
                self.advance();
                let set = if self.eat(&Tok::LeftParen) {
                    let s = self.name("a task set name")?;
                    self.expect(Tok::RightParen, "`)`")?;
                    s
                } else {
                    self.name("a task set name")?
                };
                return Ok((CallMode::AwaitNext, set, Vec::new()));
            }
            let operation = self.operation_name("an async control name")?;
            let arguments = self.arguments()?;
            return Ok((CallMode::Await, operation, arguments));
        }
        if self.eat(&Tok::Run) {
            let operation = self.operation_name("an async control name")?;
            let arguments = self.arguments()?;
            return Ok((CallMode::Run, operation, arguments));
        }
        let operation = self.operation_name("an operation")?;
        let arguments = self.arguments()?;
        Ok((CallMode::Sync, operation, arguments))
    }

    /// `d : Δ await first {F₁ … Fₙ} ▸ ā`, after the `{`. Each operand is
    /// `dⱼ : ωⱼ(ōⱼ) ▸ āⱼ`, with its operation written without `await`
    /// ([W18]); `resolve` asks what the operations and the arms may be.
    fn first_form(&mut self, site: String) -> Parsed<Command> {
        let mut operands = Vec::new();
        while !self.eat(&Tok::RightBrace) {
            let operand_site = self.name("the site of an operand of `await first`")?;
            self.expect(Tok::Colon, "`:` after the site of an operand")?;
            let (mode, operation, arguments) = if matches!(self.peek(), Tok::Name(w) if w == "next")
                && self.peek_at(1) == &Tok::LeftParen
            {
                self.position += 2;
                let set = self.name("a task set name")?;
                self.expect(Tok::RightParen, "`)`")?;
                (CallMode::AwaitNext, set, Vec::new())
            } else {
                let operation = self.operation_name("an operation")?;
                let arguments = self.arguments()?;
                (CallMode::Await, operation, arguments)
            };
            operands.push(FirstOperand {
                site: operand_site,
                mode,
                operation,
                arguments,
                arms: self.arms()?,
            });
        }
        Ok(Command::First {
            site,
            operands,
            arms: self.arms()?,
        })
    }

    fn bind_or_capture(&mut self, mutable: bool, name: String) -> Parsed<Command> {
        let ty = if self.eat(&Tok::Colon) {
            Some(self.ty()?)
        } else {
            None
        };
        self.expect(Tok::Bind, "`:=`")?;
        if self.eat(&Tok::Capture) {
            let (mode, operation, arguments) = self.operation_call()?;
            return Ok(Command::Capture {
                mutable,
                name,
                ty,
                mode,
                operation,
                arguments,
            });
        }
        // The value of a bind is an operand: a lambda reads here, and
        // `resolve` refuses it ([W15]).
        Ok(Command::Bind {
            mutable,
            name,
            ty,
            value: self.argument()?,
        })
    }

    fn lexical_boundary(&mut self, site: String) -> Parsed<Command> {
        self.expect(Tok::LeftBrace, "`{` to open the boundary body")?;
        let body = self.statements(true)?;
        self.expect(Tok::RightBrace, "`}` to close the boundary body")?;
        self.expect(Tok::Contingency, "`contingency`")?;
        let mut captures = Vec::new();
        if self.eat(&Tok::LeftBracket) {
            while !self.eat(&Tok::RightBracket) {
                if !captures.is_empty() {
                    self.expect(Tok::Comma, "`,`")?;
                }
                captures.push(self.name("a captured variable name")?);
            }
        }
        let message = if self.eat(&Tok::LeftParen) {
            let msg = self.name("the fault message parameter")?;
            if self.eat(&Tok::Colon) {
                let ty = self.ty()?;
                if ty != Type::String {
                    return self.error("the fault message parameter must have type `string`");
                }
            }
            self.expect(Tok::RightParen, "`)`")?;
            Some(msg)
        } else {
            None
        };
        self.expect(Tok::LeftBrace, "`{` to open the contingency body")?;
        let contingency = self.statements(true)?;
        self.expect(Tok::RightBrace, "`}` to close the contingency body")?;
        Ok(Command::Boundary {
            site,
            body,
            captures,
            message,
            contingency,
        })
    }

    fn loop_statement(&mut self, site: String) -> Parsed<Command> {
        let name = self.name("the name of the loop")?;
        let mut parameters = Vec::new();
        if self.eat(&Tok::LeftParen) {
            while !self.eat(&Tok::RightParen) {
                if !parameters.is_empty() {
                    self.expect(Tok::Comma, "`,`")?;
                }
                let mutable = self.eat(&Tok::Tilde);
                let parameter = self.name("a loop parameter")?;
                self.expect(Tok::Colon, "`:`")?;
                let ty = self.ty()?;
                self.expect(Tok::Bind, "`:=`")?;
                parameters.push(LoopParameter {
                    mutable,
                    name: parameter,
                    ty,
                    initial: self.expr()?,
                });
            }
        }
        self.expect(Tok::LeftBrace, "`{` to open the loop body")?;
        let invariant = if self.eat(&Tok::Oblige) {
            Some(self.expr()?)
        } else {
            None
        };
        let body = self.statements(true)?;
        self.expect(Tok::RightBrace, "`}` to close the loop body")?;
        Ok(Command::Loop {
            site,
            name,
            parameters,
            invariant,
            body,
            arms: self.arms()?,
        })
    }

    /// An expression: a conditional `? e₁ → e₂ │ e₃` ([E-Cond]), or an
    /// operator expression. A conditional in the condition or the first
    /// branch is bracketed; the second branch may be one, which chains.
    fn expr(&mut self) -> Parsed<Expr> {
        let choice = if self.eat(&Tok::Test) {
            Some(Choice::Branch)
        } else if self.eat(&Tok::Select) {
            Some(Choice::Select)
        } else {
            None
        };
        if let Some(choice) = choice {
            let condition = self.binary(1)?;
            self.expect(Tok::Arrow, "`→` after the condition")?;
            let chosen = self.binary(1)?;
            self.expect(Tok::Bar, "`│` before the other branch")?;
            let other = self.expr()?;
            return Ok(Expr::Cond(
                choice,
                Box::new(condition),
                Box::new(chosen),
                Box::new(other),
            ));
        }
        self.binary(1)
    }

    fn binary_operator(&self) -> Option<Binary> {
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

    fn binary(&mut self, level: u8) -> Parsed<Expr> {
        if level > 5 {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(operator) = self.binary_operator() {
            if operator.level() != level {
                break;
            }
            self.advance();
            let right = self.binary(level + 1)?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
            if level == 3 {
                if self.binary_operator().is_some_and(|next| next.level() == 3) {
                    return self.error("comparisons do not chain; use `∧`");
                }
                break;
            }
        }
        Ok(left)
    }

    fn unary(&mut self) -> Parsed<Expr> {
        if self.eat(&Tok::Not) {
            return Ok(Expr::Unary(Unary::Not, Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Minus) {
            return Ok(Expr::Unary(Unary::Negate, Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Move) {
            return Ok(Expr::Move(Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Amp) {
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
        self.postfix()
    }

    fn postfix(&mut self) -> Parsed<Expr> {
        let mut left = self.primary()?;
        loop {
            if !self.first_on_line() && self.eat(&Tok::Dot) {
                let member = self.name("a field or constructor name")?;
                if !self.first_on_line()
                    && self.peek() == &Tok::LeftBrace
                    && let Expr::Name(type_name) = left
                {
                    let fields = self.payload()?;
                    left = Expr::Variant(type_name, member, fields);
                    continue;
                }
                if !self.first_on_line() && self.peek() == &Tok::LeftParen {
                    let args = self.arguments()?;
                    if member == "len" && args.is_empty() {
                        left = Expr::Len(Box::new(left));
                    } else if member == "clone" && args.is_empty() {
                        left = Expr::Clone(Box::new(left));
                    } else if member == "trim" && args.is_empty() && self.calls.trim {
                        left = Expr::Call(TRIM_METHOD.to_string(), vec![left]);
                    } else if member == "count" && args.is_empty() {
                        if let Expr::Name(set) = left {
                            left = Expr::Count(set);
                        } else {
                            return self.error("`count()` applies directly to a task set name");
                        }
                    } else {
                        let mut all_args = Vec::with_capacity(args.len() + 1);
                        all_args.push(left);
                        all_args.extend(args);
                        left = Expr::Call(member, all_args);
                    }
                    continue;
                }
                left = Expr::Field(Box::new(left), member);
                continue;
            }
            if !self.first_on_line() && self.eat(&Tok::LeftBracket) {
                let index = self.expr()?;
                if self.eat(&Tok::Range) {
                    let to = self.expr()?;
                    self.expect(Tok::RightBracket, "`]`")?;
                    left = Expr::Slice(Box::new(left), Box::new(index), Box::new(to));
                    continue;
                }
                self.expect(Tok::RightBracket, "`]`")?;
                left = Expr::Index(Box::new(left), Box::new(index));
                continue;
            }
            break;
        }
        Ok(left)
    }

    fn primary(&mut self) -> Parsed<Expr> {
        match self.peek().clone() {
            Tok::Number(digits) => {
                self.advance();
                Ok(Expr::Integer(Int::parse(&digits).expect("digits")))
            }
            Tok::Float(text) => {
                self.advance();
                Ok(Expr::Float(text))
            }
            Tok::String(text) => {
                self.advance();
                Ok(Expr::String(text))
            }
            Tok::True => {
                self.advance();
                Ok(Expr::Boolean(true))
            }
            Tok::False => {
                self.advance();
                Ok(Expr::Boolean(false))
            }
            Tok::EmptyMap => {
                self.advance();
                Ok(Expr::EmptyMap)
            }
            Tok::LeftBracket => {
                self.advance();
                let mut items = Vec::new();
                while !self.eat(&Tok::RightBracket) {
                    if !items.is_empty() {
                        self.expect(Tok::Comma, "`,`")?;
                    }
                    items.push(self.expr()?);
                }
                Ok(Expr::Vector(items))
            }
            Tok::LeftParen => {
                self.advance();
                let inner = self.expr()?;
                self.expect(Tok::RightParen, "`)`")?;
                Ok(inner)
            }
            Tok::TextJoin => {
                self.advance();
                Ok(Expr::Call("$text_join".into(), self.arguments()?))
            }
            Tok::Name(name) => {
                self.advance();
                if name == "map"
                    && !self.first_on_line()
                    && self.peek() == &Tok::LeftBrace
                    && self.peek_at(1) == &Tok::RightBrace
                {
                    self.advance();
                    self.advance();
                    return Ok(Expr::EmptyMap);
                }
                if name == "tasks" && !self.first_on_line() && self.eat_open_angle() {
                    let producer = self.operation_name("a producer control name")?;
                    self.expect_close_angle()?;
                    self.expect(Tok::LeftParen, "`(` after `tasks⟨…⟩`")?;
                    self.expect(Tok::RightParen, "`)` after `tasks⟨…⟩(`")?;
                    return Ok(Expr::TasksEmpty(producer));
                }
                let name = self.instance_suffix(name)?;
                if !self.first_on_line() && self.peek() == &Tok::LeftParen {
                    let mut args = self.arguments()?;
                    if name == "len" && args.len() == 1 && !self.calls.len {
                        return Ok(Expr::Len(Box::new(args.remove(0))));
                    }
                    if name == "clone" && args.len() == 1 && !self.calls.clone {
                        return Ok(Expr::Clone(Box::new(args.remove(0))));
                    }
                    if name == "box" && args.len() == 1 {
                        return Ok(Expr::Box(Box::new(args.remove(0))));
                    }
                    if name == "count" && args.len() == 1 && !self.calls.count {
                        if let Expr::Name(set) = args.remove(0) {
                            return Ok(Expr::Count(set));
                        }
                        return self.error("`count(…)` takes a task set name directly");
                    }
                    if name == "old" && args.len() == 1 {
                        if let Expr::Name(inner) = args.remove(0) {
                            return Ok(Expr::Old(inner));
                        }
                        return self.error("`old(…)` takes a parameter name");
                    }
                    return Ok(Expr::Call(name, args));
                }
                if !self.first_on_line() && self.peek() == &Tok::LeftBrace {
                    let fields = self.payload()?;
                    return Ok(Expr::Struct(name, fields));
                }
                Ok(Expr::Name(name))
            }
            other => self.error(format!(
                "expected an expression, found {}",
                describe(&other)
            )),
        }
    }
}

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Name(name) => format!("`{name}`"),
        Tok::Number(digits) | Tok::Float(digits) => format!("`{digits}`"),
        Tok::String(s) => format!("\"{s}\""),
        Tok::End => "the end of the text".to_string(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// Reads one type in the core text form, and nothing after it: the type
/// that the operation `promise⟨τ⟩` is written with, which the name of the
/// operation keeps as it is printed ([E-Promise]). In an abstract instance
/// it can name the type that stands for a type parameter.
pub(crate) fn parse_type(source: &str) -> Result<Type, ParseError> {
    let mut parser = Parser {
        tokens: lex_with(source, true)?,
        position: 0,
        calls: LocalCalls::default(),
    };
    let ty = parser.ty()?;
    if parser.peek() != &Tok::End {
        return parser.error(format!(
            "expected the end of the type, found {}",
            describe(parser.peek())
        ));
    }
    Ok(ty)
}

/// Reads a program in the core text form.
pub fn parse(source: &str) -> Result<Program, ParseError> {
    let tokens = lex(source)?;
    let mut calls = LocalCalls::default();
    // A function can follow its callers. Only a declaration
    // starts with this keyword. A name with type arguments
    // (an instance) does not hide a bare name.
    for head in tokens.windows(3) {
        if let (Tok::Function, Tok::Name(name), Tok::LeftParen) =
            (&head[0].tok, &head[1].tok, &head[2].tok)
        {
            calls.hide(name);
        }
    }
    Parser {
        tokens,
        position: 0,
        calls,
    }
    .program()
}
