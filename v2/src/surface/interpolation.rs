//! Rails string boundaries, shared by the lexer and the layout reader.

use super::{Error, Expr, FORMAT_SOURCE, Parser, Tok, fail, lex_fragment};

pub(super) const TEXT_JOIN: &str = "$text_join";
/// Only the formatter's second parse produces this node. Its argument carries
/// the exact spelling of this occurrence, including the expressions' layout.
pub(super) const WRITTEN_INTERPOLATION: &str = "$written_interpolation";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Literal(String),
    Expression { source: String, line: u32 },
}

#[derive(Default)]
pub(super) struct Quotes {
    // Each entry is one open string. In its text the count is zero; inside a
    // placeholder it is the number of unclosed braces, including its opener.
    braces: Vec<usize>,
    escaped: bool,
    comment: bool,
}

enum Edge {
    Interior,
    Open,
    Close,
    End,
    Unmatched,
}

impl Quotes {
    pub(super) fn outside(&mut self, ch: char, next: Option<char>) -> bool {
        if self.braces.is_empty() {
            if ch != '"' {
                return true;
            }
            self.braces.push(0);
        } else {
            self.step(ch, next);
        }
        false
    }

    /// Advance over the source and expose names in program text, including
    /// expressions inside strings. Comments and literal text contain no
    /// binders or variable references.
    pub(super) fn program_text(&mut self, ch: char, next: Option<char>) -> bool {
        if self.braces.is_empty() && (self.comment || starts_comment(ch, next)) {
            self.comment = ch != '\n';
            return false;
        }
        let in_hole = !self.comment && self.braces.last().is_some_and(|depth| *depth != 0);
        self.outside(ch, next) || in_hole
    }

    fn step(&mut self, ch: char, next: Option<char>) -> Edge {
        let outer = self.braces.len() == 1;
        let depth = self.braces.last_mut().expect("inside a string");
        if *depth == 0 {
            if self.escaped {
                self.escaped = false;
            } else {
                match ch {
                    '\\' => self.escaped = true,
                    '"' => {
                        self.braces.pop();
                        if outer {
                            return Edge::End;
                        }
                    }
                    '{' => {
                        *depth = 1;
                        if outer {
                            return Edge::Open;
                        }
                    }
                    '}' if outer => return Edge::Unmatched,
                    _ => {}
                }
            }
        } else if self.comment {
            self.comment = ch != '\n';
        } else {
            match ch {
                _ if starts_comment(ch, next) => self.comment = true,
                '"' => self.braces.push(0),
                '{' => *depth += 1,
                '}' => {
                    *depth -= 1;
                    if outer && *depth == 0 {
                        return Edge::Close;
                    }
                }
                _ => {}
            }
        }
        Edge::Interior
    }
}

fn starts_comment(ch: char, next: Option<char>) -> bool {
    ch == '┄' || ch == '/' && next == Some('/')
}

/// A newline inside a braced statement's literal cannot be written as a
/// physical, rail-less line when the statement is drawn as Rails. Preserve
/// literal newlines as escapes, and join expression lines at token boundaries.
/// A comment inside a hole is returned for placement beside the statement.
pub(super) fn on_one_rail(line: &str) -> (String, Vec<String>) {
    let mut quotes = Quotes::default();
    let mut chars = line.char_indices().peekable();
    let mut out = String::new();
    let mut comments = Vec::new();
    while let Some((at, ch)) = chars.next() {
        let next = chars.peek().map(|(_, next)| *next);
        if quotes.braces.is_empty() && starts_comment(ch, next) {
            out.push_str(&line[at..]);
            break;
        }
        let in_hole = quotes.braces.last().is_some_and(|depth| *depth != 0);
        if in_hole && starts_comment(ch, next) {
            if ch == '/' {
                chars.next();
            }
            let mut comment = String::new();
            for (_, c) in chars.by_ref() {
                if c == '\n' {
                    break;
                }
                comment.push(c);
            }
            comments.push(comment.trim_end().to_owned());
            out.push(' ');
            continue;
        }
        if ch == '\n' && !quotes.braces.is_empty() {
            if in_hole {
                out.push(' ');
            } else {
                if !quotes.escaped {
                    out.push('\\');
                }
                out.push('n');
            }
        } else {
            out.push(ch);
        }
        quotes.outside(ch, next);
    }
    (out, comments)
}

fn decode(text: &[char]) -> String {
    let mut value = String::new();
    let mut chars = text.iter().copied();
    while let Some(ch) = chars.next() {
        value.push(if ch == '\\' {
            match chars.next().expect("string has a closing delimiter") {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                escaped => escaped,
            }
        } else {
            ch
        });
    }
    value
}

/// Reads the string at its opening quote. Token offsets in a Rails fragment
/// count characters. The expression's line is the line just after its opener.
pub(super) fn literal(chars: &[char], index: &mut usize, line: &mut u32) -> Result<Tok, Error> {
    let mut quotes = Quotes::default();
    quotes.braces.push(0);
    *index += 1;
    let opened = *index;
    let mut begin = opened;
    let mut expression_line = *line;
    let mut parts = Vec::new();
    while let Some(&ch) = chars.get(*index) {
        let pos = *index;
        *index += 1;
        let edge = quotes.step(ch, chars.get(*index).copied());
        if ch == '\n' {
            *line += 1;
        }
        match edge {
            Edge::Interior => {}
            Edge::Unmatched => {
                return fail(*line, "G8", "a literal closing brace is written `\\}`");
            }
            Edge::Open => {
                if begin < pos {
                    parts.push(Part::Literal(decode(&chars[begin..pos])));
                }
                expression_line = *line;
                begin = *index;
            }
            Edge::Close => {
                parts.push(Part::Expression {
                    source: chars[begin..pos].iter().collect(),
                    line: expression_line,
                });
                begin = *index;
            }
            Edge::End => {
                if parts.is_empty() {
                    let value = decode(&chars[opened..pos]);
                    FORMAT_SOURCE.with(|source| {
                        if let Some(source) = source.borrow_mut().as_mut() {
                            source
                                .strings
                                .push((value.clone(), chars[opened..pos].iter().collect()));
                        }
                    });
                    return Ok(Tok::StringLit(value));
                }
                if begin < pos {
                    parts.push(Part::Literal(decode(&chars[begin..pos])));
                }
                let written = FORMAT_SOURCE.with(|source| {
                    source
                        .borrow()
                        .is_some()
                        .then(|| chars[opened..pos].iter().collect())
                });
                return Ok(Tok::Interpolation { parts, written });
            }
        }
    }
    fail(*line, "G8", "unterminated string or interpolation")
}

pub(super) fn expression(
    parts: Vec<Part>,
    written: Option<String>,
    nesting: usize,
) -> Result<Expr, Error> {
    let mut operands = Vec::with_capacity(parts.len());
    for part in parts {
        operands.push(match part {
            Part::Literal(value) => Expr::String(value),
            Part::Expression { source, line } => {
                let mut parser = Parser::new(lex_fragment(&source, line)?);
                if parser.peek() == &Tok::End {
                    return fail(line, "G8", "an interpolation requires an expression");
                }
                parser.nesting = nesting;
                let expression = parser.expr()?;
                parser.expect(Tok::End, "G8", "the end of the interpolated expression")?;
                expression
            }
        });
    }
    if let Some(written) = written {
        Ok(Expr::Call(
            WRITTEN_INTERPOLATION.into(),
            vec![Expr::String(written)],
        ))
    } else {
        Ok(Expr::Call(TEXT_JOIN.into(), operands))
    }
}
