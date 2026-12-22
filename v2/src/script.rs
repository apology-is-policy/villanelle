//! Test directives: runs written beside a program, and what each must yield.

use crate::codegen::NativeRunSpec;
use crate::differential::{Verdict, compare};
use crate::host::{Answer, Arithmetic, Completion, Host, Scheduled, Script};
use crate::int::Int;
use crate::oracle::{Config, End, Event, RuntimeStep, Value, lent};
use crate::origins::Origins;
use crate::typed::{BorrowMode, Control, Float, FloatType, Program, Type};
use crate::{erased, resolve, surface, text};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Word(String),
    Str(String),
    Mark(&'static str),
}

fn pieces(text: &str) -> Result<Vec<Piece>, String> {
    const MARKS: [&str; 18] = [
        "->", "=>", "|->", "↦", "(", ")", "{", "}", "[", "]", ",", ";", ".", "#", "&~", "&", "<-",
        "~",
    ];
    let characters: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;
    'next: while index < characters.len() {
        if characters[index].is_whitespace() {
            index += 1;
            continue;
        }
        if characters[index] == '∅' {
            out.push(Piece::Mark("∅"));
            index += 1;
            continue;
        }
        if characters[index] == '"' {
            index += 1;
            let mut s = String::new();
            let mut closed = false;
            while index < characters.len() {
                let ch = characters[index];
                if ch == '"' {
                    index += 1;
                    closed = true;
                    break;
                }
                if ch == '\\' {
                    index += 1;
                    let Some(&esc) = characters.get(index) else {
                        return Err("unterminated escape in directive string".to_string());
                    };
                    match esc {
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        other => s.push(other),
                    }
                    index += 1;
                } else {
                    s.push(ch);
                    index += 1;
                }
            }
            if !closed {
                return Err("unterminated string in directive".to_string());
            }
            out.push(Piece::Str(s));
            continue;
        }
        let rest: String = characters[index..].iter().take(3).collect();
        for mark in MARKS {
            if rest.starts_with(mark) {
                out.push(Piece::Mark(mark));
                index += mark.chars().count();
                continue 'next;
            }
        }
        let start = index;
        while index < characters.len() {
            let character = characters[index];
            let inner_dash = character == '-'
                && characters
                    .get(index + 1)
                    .is_some_and(|next| next.is_ascii_alphanumeric());
            if character.is_ascii_alphanumeric() || character == '_' || inner_dash {
                index += 1;
            } else {
                break;
            }
        }
        if index == start {
            return Err(format!(
                "`{}` is not part of a directive",
                characters[index]
            ));
        }
        // A float, `1.5` or `-2.5e-3`, is one word with its point.
        let integral = {
            let digits = characters[start..index]
                .strip_prefix(&['-'])
                .unwrap_or(&characters[start..index]);
            !digits.is_empty() && digits.iter().all(char::is_ascii_digit)
        };
        if integral
            && characters.get(index) == Some(&'.')
            && characters.get(index + 1).is_some_and(char::is_ascii_digit)
        {
            index += 1;
            while index < characters.len() {
                let character = characters[index];
                let sign =
                    matches!(character, '-' | '+') && matches!(characters[index - 1], 'e' | 'E');
                if character.is_ascii_alphanumeric() || sign {
                    index += 1;
                } else {
                    break;
                }
            }
        }
        // The name of an instance, `pair⟨u32, u8⟩`, is one word with its
        // types, as the core text writes it (oracle section 3).
        if characters.get(index) == Some(&'⟨') {
            let mut depth = 0usize;
            loop {
                match characters.get(index) {
                    Some('⟨') => depth += 1,
                    Some('⟩') => depth -= 1,
                    Some(_) => {}
                    None => {
                        return Err(format!(
                            "the types of `{}` are not closed with `⟩`",
                            characters[start..].iter().collect::<String>()
                        ));
                    }
                }
                index += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        out.push(Piece::Word(characters[start..index].iter().collect()));
    }
    Ok(out)
}

#[derive(Clone, Debug)]
enum RawValue {
    Bool(bool),
    Int(Int),
    /// A float as written (`1.5`, `-2.5e-3`, `NaN`, `inf`, `-inf`), read at
    /// the type that the signature gives it.
    Float(String),
    String(String),
    Vector(Vec<RawValue>),
    Map(Vec<(RawValue, RawValue)>),
    Struct {
        name: String,
        fields: Vec<RawValue>,
    },
    Variant {
        name: String,
        ctor: String,
        fields: Vec<RawValue>,
    },
    Resource {
        name: String,
        id: u64,
    },
    /// `&x.a[0]` or `&~x.a[0]` in the answer of an extern control: the place
    /// within its parameter `x` that a borrow of the payload refers to
    /// ([E-Extern]).
    Within {
        exclusive: bool,
        parameter: String,
        steps: Vec<RawStep>,
    },
}

/// One step of a place that an answer names: `.field`, or `[value]` for an
/// element of a vector or the value at a key of a map.
#[derive(Clone, Debug)]
enum RawStep {
    Field(String),
    At(RawValue),
}

/// A value of the payload that answers `control`. A borrow is written as the
/// place it refers to, `&x…` or `&~x…` with `x` a parameter of the control,
/// alone or as a field of a view.
fn resolve_answer_value(
    program: &Program,
    control: Option<&Control>,
    raw: &RawValue,
    expected: Option<&Type>,
) -> Result<Value, String> {
    match raw {
        RawValue::Within {
            exclusive,
            parameter,
            steps,
        } => {
            let Some(control) = control else {
                return Err(format!(
                    "`&{parameter}` names a parameter of a control that this program does not have"
                ));
            };
            let Some(index) = control
                .parameters
                .iter()
                .position(|candidate| candidate.name == *parameter)
            else {
                return Err(format!(
                    "`{parameter}` is not a parameter of `{}`",
                    control.name
                ));
            };
            let mut ty = control.parameters[index].ty.deref_type().clone();
            let mut path = Vec::with_capacity(steps.len());
            for step in steps {
                // A step into a box is a step into what it holds ([C1]),
                // and a path takes no step for the box itself (section 6.1).
                ty = ty.unboxed().clone();
                match (step, &ty) {
                    (RawStep::Field(name), Type::Struct(id, struct_name)) => {
                        let Some(position) = program.structs[*id]
                            .fields
                            .iter()
                            .position(|field| field.name == *name)
                        else {
                            return Err(format!("struct `{struct_name}` has no field `{name}`"));
                        };
                        path.push(RuntimeStep::Field(position));
                        ty = program.structs[*id].fields[position]
                            .ty
                            .deref_type()
                            .clone();
                    }
                    (RawStep::Field(name), other) => {
                        return Err(format!(
                            "`.{name}` is no place within a value of type {other}"
                        ));
                    }
                    (RawStep::At(position), Type::Vector(element)) => {
                        let Value::Int(number) = resolve_raw_value(program, position)? else {
                            return Err("the position in a vector is an integer".to_string());
                        };
                        let Some(position) = number.to_i128().and_then(|n| usize::try_from(n).ok())
                        else {
                            return Err(format!("{number} is not a position in a vector"));
                        };
                        path.push(RuntimeStep::Index(position));
                        ty = (**element).clone();
                    }
                    (RawStep::At(key), Type::Map(key_ty, value)) => {
                        let key = resolve_raw_value_typed(program, key, Some(key_ty))?;
                        path.push(RuntimeStep::MapValue(key));
                        ty = (**value).clone();
                    }
                    (RawStep::At(_), other) => {
                        return Err(format!("`[…]` is no place within a value of type {other}"));
                    }
                }
            }
            let mode = if *exclusive {
                BorrowMode::Exclusive
            } else {
                BorrowMode::Shared
            };
            Ok(Value::within(mode, index, path))
        }
        RawValue::Struct { name, fields }
            if program
                .structs
                .iter()
                .any(|definition| definition.name == *name && definition.is_view) =>
        {
            let id = program
                .structs
                .iter()
                .position(|definition| definition.name == *name)
                .expect("the view was found");
            Ok(Value::Struct {
                ty: id,
                name: name.clone(),
                fields: fields
                    .iter()
                    .enumerate()
                    .map(|(i, field)| {
                        resolve_answer_value(
                            program,
                            control,
                            field,
                            program.structs[id].fields.get(i).map(|f| &f.ty),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            })
        }
        other => resolve_raw_value_typed(program, other, expected),
    }
}

fn resolve_raw_value(program: &Program, raw: &RawValue) -> Result<Value, String> {
    match raw {
        RawValue::Within { parameter, .. } => Err(format!(
            "`&{parameter}` names a place within an argument, which only the answer of an extern control does"
        )),
        RawValue::Bool(b) => Ok(Value::Bool(*b)),
        RawValue::Int(i) => Ok(Value::Int(i.clone())),
        RawValue::Float(text) => float_value(text, FloatType::F64),
        RawValue::String(s) => Ok(Value::String(s.clone())),
        RawValue::Vector(items) => Ok(Value::Vector(
            items
                .iter()
                .map(|i| resolve_raw_value(program, i))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        RawValue::Map(entries) => {
            let mut map = BTreeMap::new();
            for (k, v) in entries {
                map.insert(
                    resolve_raw_value(program, k)?,
                    resolve_raw_value(program, v)?,
                );
            }
            Ok(Value::Map(map))
        }
        RawValue::Struct { name, fields } => {
            let Some(sid) = program.structs.iter().position(|s| s.name == *name) else {
                return Err(format!("`{name}` is not a struct in this program"));
            };
            let vals = fields
                .iter()
                .map(|f| resolve_raw_value(program, f))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Struct {
                ty: sid,
                name: name.clone(),
                fields: vals,
            })
        }
        RawValue::Variant { name, ctor, fields } => {
            if name == "outcome" {
                return resolve_outcome_raw(program, ctor, fields, None);
            }
            let Some(vid) = program.variants.iter().position(|v| v.name == *name) else {
                return Err(format!("`{name}` is not a variant in this program"));
            };
            let Some(cidx) = program.variants[vid]
                .constructors
                .iter()
                .position(|c| c.name == *ctor)
            else {
                return Err(format!("`{name}` has no constructor `{ctor}`"));
            };
            let field_tys: Vec<Type> = program.variants[vid].constructors[cidx]
                .fields
                .iter()
                .map(|f| f.ty.clone())
                .collect();
            let vals = fields
                .iter()
                .enumerate()
                .map(|(i, f)| resolve_raw_value_typed(program, f, field_tys.get(i)))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Variant {
                ty: vid,
                name: name.clone(),
                constructor: cidx,
                constructor_name: ctor.clone(),
                fields: vals,
            })
        }
        RawValue::Resource { name, id } => {
            let Some(rid) = program.resources.iter().position(|r| r.name == *name) else {
                return Err(format!("`{name}` is not a resource in this program"));
            };
            Ok(Value::Resource {
                ty: rid,
                name: name.clone(),
                id: *id,
            })
        }
    }
}

fn resolve_outcome_raw(
    program: &Program,
    alt_name: &str,
    fields: &[RawValue],
    expected: Option<&Type>,
) -> Result<Value, String> {
    let oid = match expected.map(written_as) {
        Some(Type::Outcome(id, _)) => Some(*id),
        _ => program.outcomes.iter().position(|o| {
            o.alternatives
                .iter()
                .any(|a| a.name == alt_name && a.fields.len() == fields.len())
        }),
    }
    .ok_or_else(|| format!("no outcome in this program has alternative `{alt_name}`"))?;
    let oc = &program.outcomes[oid];
    let alt_idx = oc
        .alternatives
        .iter()
        .position(|a| a.name == alt_name)
        .ok_or_else(|| format!("outcome `{}` has no alternative `{alt_name}`", oc.name))?;
    let field_tys: Vec<Type> = oc.alternatives[alt_idx]
        .fields
        .iter()
        .map(|f| f.ty.clone())
        .collect();
    let payload = fields
        .iter()
        .enumerate()
        .map(|(i, f)| resolve_raw_value_typed(program, f, field_tys.get(i)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Outcome {
        ty: oid,
        alternative: alt_idx,
        alternative_name: alt_name.to_string(),
        payload,
    })
}

/// A float of a directive at the type `ty`: a literal's value ([E-Float]),
/// or NaN or an infinity; or, as compiled code writes it, `f64x` or `f32x`
/// and the bits of its binary64 form, which must be a value of `ty`.
fn float_value(text: &str, ty: FloatType) -> Result<Value, String> {
    if let Some(bits) = text
        .strip_prefix(match ty {
            FloatType::F32 => "f32x",
            FloatType::F64 => "f64x",
        })
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
    {
        let value = Float::from_bits(bits);
        if ty.round(value) != value {
            return Err(format!("`{text}` is no value of {}", ty.name()));
        }
        return Ok(Value::Float(ty, value));
    }
    let value = match text {
        "NaN" => Float::NAN,
        "inf" => Float::new(f64::INFINITY),
        "-inf" => Float::new(f64::NEG_INFINITY),
        _ => ty
            .literal(text)
            .ok_or_else(|| format!("`{text}` is no finite value of {}", ty.name()))?,
    };
    Ok(Value::Float(ty, value))
}

/// The type as whose value a directive writes a value of `ty`: what a
/// borrow refers to, and what a box or a cell holds, since the values of
/// `box⟨τ⟩` and of `cell⟨τ⟩` are those of `τ` ([E-Box], [E-Cell]).
fn written_as(ty: &Type) -> &Type {
    ty.deref_type().held()
}

fn resolve_raw_value_typed(
    program: &Program,
    raw: &RawValue,
    expected: Option<&Type>,
) -> Result<Value, String> {
    match raw {
        RawValue::Float(text) => match expected.map(written_as) {
            Some(Type::Float(ty)) => float_value(text, *ty),
            Some(other) => Err(format!("`{text}` is no value of {other}")),
            None => float_value(text, FloatType::F64),
        },
        RawValue::Variant { name, ctor, fields } if name == "outcome" => {
            resolve_outcome_raw(program, ctor, fields, expected)
        }
        RawValue::Vector(items) => {
            let elem_ty = match expected.map(written_as) {
                Some(Type::Vector(inner)) => Some(&**inner),
                _ => None,
            };
            Ok(Value::Vector(
                items
                    .iter()
                    .map(|i| resolve_raw_value_typed(program, i, elem_ty))
                    .collect::<Result<Vec<_>, _>>()?,
            ))
        }
        RawValue::Map(entries) => {
            let (k_ty, v_ty) = match expected.map(written_as) {
                Some(Type::Map(k, v)) => (Some(&**k), Some(&**v)),
                _ => (None, None),
            };
            let mut map = BTreeMap::new();
            for (k, v) in entries {
                map.insert(
                    resolve_raw_value_typed(program, k, k_ty)?,
                    resolve_raw_value_typed(program, v, v_ty)?,
                );
            }
            Ok(Value::Map(map))
        }
        RawValue::Struct { name, fields } => {
            let Some(sid) = program.structs.iter().position(|s| s.name == *name) else {
                return Err(format!("`{name}` is not a struct in this program"));
            };
            let field_tys: Vec<Type> = program.structs[sid]
                .fields
                .iter()
                .map(|f| f.ty.clone())
                .collect();
            let vals = fields
                .iter()
                .enumerate()
                .map(|(i, f)| resolve_raw_value_typed(program, f, field_tys.get(i)))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Struct {
                ty: sid,
                name: name.clone(),
                fields: vals,
            })
        }
        RawValue::Variant { name, ctor, fields } => {
            let Some(vid) = program.variants.iter().position(|v| v.name == *name) else {
                return Err(format!("`{name}` is not a variant in this program"));
            };
            let Some(cidx) = program.variants[vid]
                .constructors
                .iter()
                .position(|c| c.name == *ctor)
            else {
                return Err(format!("`{name}` has no constructor `{ctor}`"));
            };
            let field_tys: Vec<Type> = program.variants[vid].constructors[cidx]
                .fields
                .iter()
                .map(|f| f.ty.clone())
                .collect();
            let vals = fields
                .iter()
                .enumerate()
                .map(|(i, f)| resolve_raw_value_typed(program, f, field_tys.get(i)))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Variant {
                ty: vid,
                name: name.clone(),
                constructor: cidx,
                constructor_name: ctor.clone(),
                fields: vals,
            })
        }
        _ => resolve_raw_value(program, raw),
    }
}

fn resolve_arguments(
    program: &Program,
    control: Option<&Control>,
    arguments: &[RawValue],
) -> Result<Vec<Value>, String> {
    arguments
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let expected = control.and_then(|c| c.parameters.get(i)).map(|p| &p.ty);
            resolve_raw_value_typed(program, value, expected)
        })
        .collect()
}

fn payload_type<'a>(control: Option<&'a Control>, alternative: &str, i: usize) -> Option<&'a Type> {
    control?
        .contract
        .iter()
        .find(|a| a.name == alternative)?
        .fields
        .get(i)
        .map(|f| &f.ty)
}

pub(crate) fn parse_native_event(program: &Program, text: &str) -> Result<Event, String> {
    let mut reader = Reader {
        pieces: pieces(text)?,
        at: 0,
    };
    let control = reader.dotted_word("a control")?;
    reader.need("(")?;
    let raw_args = reader.values(")")?;
    reader.need("->")?;
    let raw_completion = reader.completion()?;
    if reader.at != reader.pieces.len() {
        return Err("trailing tokens in native event".to_string());
    }
    RawEvent {
        control,
        arguments: raw_args,
        completion: raw_completion,
    }
    .resolve(program)
}

fn resolve_payload(
    program: &Program,
    entry: &str,
    alternative: &str,
    raw: &[RawValue],
) -> Result<Vec<Value>, String> {
    let control = program.control(entry).map(|id| &program.controls[id]);
    raw.iter()
        .enumerate()
        .map(|(i, value)| {
            resolve_raw_value_typed(program, value, payload_type(control, alternative, i))
        })
        .collect()
}

pub(crate) fn parse_native_end(
    program: &Program,
    entry: &str,
    text: &str,
) -> Result<erased::End, String> {
    let mut reader = Reader {
        pieces: pieces(text)?,
        at: 0,
    };
    let kind = reader.word("`done` or `faulted`")?;
    match kind.as_str() {
        "done" => {
            let (alternative, raw_payload) = reader.outcome()?;
            if reader.at != reader.pieces.len() {
                return Err("trailing tokens in native done outcome".to_string());
            }
            let payload = resolve_payload(program, entry, &alternative, &raw_payload)?;
            Ok(erased::End::Done {
                alternative,
                payload,
            })
        }
        "faulted" => {
            let msg = reader.string_lit("a fault message string")?;
            if reader.at != reader.pieces.len() {
                return Err("trailing tokens in native faulted message".to_string());
            }
            Ok(erased::End::Faulted(msg))
        }
        "terminated" => {
            let status = status(&reader.word("a status from 0 to 255")?)?;
            if reader.at != reader.pieces.len() {
                return Err("trailing tokens in native terminated status".to_string());
            }
            Ok(erased::End::Terminated(status))
        }
        "exhausted" if reader.at == reader.pieces.len() => Ok(erased::End::Exhausted),
        "deadlocked" if reader.at == reader.pieces.len() => Ok(erased::End::Deadlocked),
        other => Err(format!("unexpected native end kind `{other}`")),
    }
}

/// What a compiled run says that it leaves in the places it was lent, the
/// text of a `LEFT` line after the index of the run: `(v̄)`, with a value
/// of the type of each place of `places`.
pub(crate) fn parse_native_left(
    program: &Program,
    places: &[Type],
    text: &str,
) -> Result<Vec<Value>, String> {
    let mut reader = Reader {
        pieces: pieces(text)?,
        at: 0,
    };
    reader.need("(")?;
    let raw = reader.values(")")?;
    if reader.at != reader.pieces.len() {
        return Err("trailing tokens after what a native run leaves".to_string());
    }
    if raw.len() != places.len() {
        return Err(format!(
            "{} values are left, and {} places were lent",
            raw.len(),
            places.len()
        ));
    }
    raw.iter()
        .zip(places)
        .map(|(raw, ty)| resolve_raw_value_typed(program, raw, Some(ty)))
        .collect()
}

/// The status of `terminated n`.
fn status(word: &str) -> Result<u8, String> {
    word.parse()
        .map_err(|_| format!("`{word}` is not a status from 0 to 255"))
}

struct Reader {
    pieces: Vec<Piece>,
    at: usize,
}

impl Reader {
    fn mark(&mut self, mark: &str) -> bool {
        let found = matches!(self.pieces.get(self.at), Some(Piece::Mark(found)) if *found == mark);
        if found {
            self.at += 1;
        }
        found
    }

    fn peek_mark(&self, mark: &str) -> bool {
        matches!(self.pieces.get(self.at), Some(Piece::Mark(found)) if *found == mark)
    }

    fn need(&mut self, mark: &str) -> Result<(), String> {
        if self.mark(mark) {
            Ok(())
        } else {
            Err(format!("expected `{mark}`"))
        }
    }

    fn peek_word(&self) -> Option<&str> {
        match self.pieces.get(self.at) {
            Some(Piece::Word(word)) => Some(word),
            _ => None,
        }
    }

    fn word(&mut self, what: &str) -> Result<String, String> {
        match self.pieces.get(self.at) {
            Some(Piece::Word(word)) => {
                self.at += 1;
                Ok(word.clone())
            }
            _ => Err(format!("expected {what}")),
        }
    }

    fn dotted_word(&mut self, what: &str) -> Result<String, String> {
        let mut out = self.word(what)?;
        while self.mark(".") {
            out.push('.');
            out.push_str(&self.word(what)?);
        }
        Ok(out)
    }

    fn string_lit(&mut self, what: &str) -> Result<String, String> {
        match self.pieces.get(self.at) {
            Some(Piece::Str(s)) => {
                self.at += 1;
                Ok(s.clone())
            }
            _ => Err(format!("expected {what}")),
        }
    }

    /// `&x`, `&x.a`, `&~x[0]`: a place within a parameter, after its sign.
    fn within(&mut self, exclusive: bool) -> Result<RawValue, String> {
        let parameter = self.word("the name of a parameter")?;
        let mut steps = Vec::new();
        loop {
            if self.mark(".") {
                steps.push(RawStep::Field(self.word("the name of a field")?));
            } else if self.mark("[") {
                steps.push(RawStep::At(self.value()?));
                self.need("]")?;
            } else {
                break;
            }
        }
        Ok(RawValue::Within {
            exclusive,
            parameter,
            steps,
        })
    }

    fn value(&mut self) -> Result<RawValue, String> {
        if self.mark("&~") {
            return self.within(true);
        }
        if self.mark("&") {
            return self.within(false);
        }
        if let Some(Piece::Str(s)) = self.pieces.get(self.at).cloned() {
            self.at += 1;
            return Ok(RawValue::String(s));
        }
        if self.mark("∅") {
            return Ok(RawValue::Map(Vec::new()));
        }
        if self.mark("[") {
            let items = self.values("]")?;
            return Ok(RawValue::Vector(items));
        }
        if self.mark("{") {
            let mut entries = Vec::new();
            while !self.mark("}") {
                if !entries.is_empty() {
                    self.need(",")?;
                }
                let k = self.value()?;
                if !self.mark("↦") && !self.mark("|->") && !self.mark("->") {
                    return Err("expected `↦` or `->` in map literal".to_string());
                }
                let v = self.value()?;
                entries.push((k, v));
            }
            return Ok(RawValue::Map(entries));
        }
        let word = self.word("a value")?;
        if word == "map" && self.peek_mark("{") {
            self.need("{")?;
            let mut entries = Vec::new();
            while !self.mark("}") {
                if !entries.is_empty() {
                    self.need(",")?;
                }
                let k = self.value()?;
                if !self.mark("↦") && !self.mark("|->") && !self.mark("->") {
                    return Err("expected `↦` or `->` in map literal".to_string());
                }
                let v = self.value()?;
                entries.push((k, v));
            }
            return Ok(RawValue::Map(entries));
        }
        if self.mark("#") {
            let id_str = self.word("a resource handle id")?;
            let id: u64 = id_str
                .parse()
                .map_err(|_| format!("`{id_str}` is not a resource id"))?;
            return Ok(RawValue::Resource { name: word, id });
        }
        if self.mark(".") {
            let ctor = self.word("a variant constructor")?;
            let fields = if self.mark("{") {
                self.values("}")?
            } else {
                Vec::new()
            };
            return Ok(RawValue::Variant {
                name: word,
                ctor,
                fields,
            });
        }
        if self.mark("{") {
            let fields = self.values("}")?;
            return Ok(RawValue::Struct { name: word, fields });
        }
        match word.as_str() {
            "true" => Ok(RawValue::Bool(true)),
            "false" => Ok(RawValue::Bool(false)),
            "NaN" | "inf" | "-inf" => Ok(RawValue::Float(word)),
            // Compiled code writes a float as the bits of its binary64 form.
            bits if bits.starts_with("f32x") || bits.starts_with("f64x") => {
                Ok(RawValue::Float(word))
            }
            number
                if number.contains(['.', 'e', 'E'])
                    && number
                        .trim_start_matches('-')
                        .starts_with(|c: char| c.is_ascii_digit()) =>
            {
                Ok(RawValue::Float(word))
            }
            digits => Int::parse(digits)
                .map(RawValue::Int)
                .ok_or(format!("`{digits}` is not a value")),
        }
    }

    fn values(&mut self, close: &str) -> Result<Vec<RawValue>, String> {
        let mut out = Vec::new();
        while !self.mark(close) {
            if !out.is_empty() {
                self.need(",")?;
            }
            out.push(self.value()?);
        }
        Ok(out)
    }

    fn completion(&mut self) -> Result<Completion<RawValue>, String> {
        if self.peek_word() == Some("fault")
            && matches!(self.pieces.get(self.at + 1), Some(Piece::Str(_)))
        {
            self.at += 1;
            return Ok(Completion::Fault(self.string_lit("a host fault message")?));
        }
        let (alternative, payload) = self.outcome()?;
        Ok(Completion::Returned {
            alternative,
            payload,
        })
    }

    /// `alternative [{values}]`
    fn outcome(&mut self) -> Result<(String, Vec<RawValue>), String> {
        let alternative = self.word("an alternative")?;
        let payload = if self.mark("{") {
            self.values("}")?
        } else {
            Vec::new()
        };
        Ok((alternative, payload))
    }
}

/// An answer of a script as a directive writes it.
type RawAnswer = (String, Completion<RawValue>, Vec<(String, RawValue)>);

impl Completion<RawValue> {
    fn resolve(
        &self,
        mut value: impl FnMut(&str, usize, &RawValue) -> Result<Value, String>,
    ) -> Result<Completion<Value>, String> {
        match self {
            Self::Fault(message) => Ok(Completion::Fault(message.clone())),
            Self::Returned {
                alternative,
                payload,
            } => Ok(Completion::Returned {
                alternative: alternative.clone(),
                payload: payload
                    .iter()
                    .enumerate()
                    .map(|(i, v)| value(alternative, i, v))
                    .collect::<Result<_, _>>()?,
            }),
        }
    }
}

#[derive(Clone, Debug)]
enum RawExpect {
    Done {
        alternative: String,
        payload: Vec<RawValue>,
    },
    Faulted(String),
    /// `terminated n`: the entry control ended the execution with a status.
    Terminated(u8),
    Stuck {
        state: String,
        clause: String,
    },
    Other(&'static str),
}

#[derive(Clone, Debug)]
enum Expect {
    Done {
        alternative: String,
        payload: Vec<Value>,
    },
    Faulted(String),
    /// `terminated n`: the entry control ended the execution with a status.
    Terminated(u8),
    Stuck {
        state: String,
        clause: String,
    },
    Other(&'static str),
}

impl std::fmt::Display for Expect {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Expect::Done {
                alternative,
                payload,
            } => {
                write!(
                    formatter,
                    "done {alternative} {{{}}}",
                    crate::oracle::list(payload)
                )
            }
            Expect::Faulted(msg) => write!(formatter, "faulted \"{msg}\""),
            Expect::Terminated(status) => write!(formatter, "terminated {status}"),
            Expect::Stuck { state, clause } => write!(formatter, "stuck {state} {clause}"),
            Expect::Other(kind) => formatter.write_str(kind),
        }
    }
}

#[derive(Clone, Debug)]
struct RawEvent {
    control: String,
    arguments: Vec<RawValue>,
    completion: Completion<RawValue>,
}

impl RawEvent {
    fn resolve(&self, program: &Program) -> Result<Event, String> {
        let control = program
            .control(&self.control)
            .map(|id| &program.controls[id]);
        Ok(Event {
            control: self.control.clone(),
            arguments: resolve_arguments(program, control, &self.arguments)?,
            completion: self.completion.resolve(|alternative, i, value| {
                resolve_raw_value_typed(program, value, payload_type(control, alternative, i))
            })?,
        })
    }
}

#[derive(Clone, Debug)]
struct RawRunSpec {
    line: usize,
    erased: bool,
    entry: String,
    arguments: Vec<RawValue>,
    arithmetic: bool,
    /// Each answer names the control, its completion, and any writes behind
    /// parameters lent exclusively (`~x <- v`).
    answers: Vec<RawAnswer>,
    turns: Vec<usize>,
    /// Which waiting operation the host completes, each time no task is
    /// ready, as an index among those that wait ([E-Turn]).
    waiting: Vec<usize>,
    cancel_at_turn: Option<u64>,
    config: Config,
    expect: RawExpect,
    /// `leaves (v̄)`: what stands behind each borrow among the arguments
    /// of the entry when the run ends, in the order of [`lent`]. A
    /// directive without it says that each is left as it was given.
    leaves: Option<Vec<RawValue>>,
    trace: Option<Vec<RawEvent>>,
}

#[derive(Clone, Debug)]
enum Directive {
    Run(Box<RawRunSpec>),
    Reject { line: usize, clause: String },
    Check { line: usize },
    Warn { line: usize, clause: String },
}

fn directive(line: usize, text: &str) -> Result<Directive, String> {
    let mut reader = Reader {
        pieces: pieces(text)?,
        at: 0,
    };
    let kind = reader.word("`run`, `erased`, `check`, `warn` or `reject`")?;
    if kind == "check" {
        if reader.at != reader.pieces.len() {
            return Err("text after `check`".to_string());
        }
        return Ok(Directive::Check { line });
    }
    if kind == "warn" {
        let clause = reader.word("a warning clause")?;
        if reader.at != reader.pieces.len() {
            return Err("text after `warn` clause".to_string());
        }
        return Ok(Directive::Warn { line, clause });
    }
    if kind == "reject" {
        return Ok(Directive::Reject {
            line,
            clause: reader.word("a clause")?,
        });
    }
    if kind != "run" && kind != "erased" {
        return Err(format!("`{kind}` is not a directive"));
    }
    let entry = reader.word("an entry control")?;
    reader.need("(")?;
    let arguments = reader.values(")")?;
    let mut spec = RawRunSpec {
        line,
        erased: kind == "erased",
        entry,
        arguments,
        arithmetic: false,
        answers: Vec::new(),
        turns: Vec::new(),
        waiting: Vec::new(),
        cancel_at_turn: None,
        config: Config::default(),
        expect: RawExpect::Other("fuel"),
        leaves: None,
        trace: None,
    };
    while !reader.mark("=>") {
        match reader.word("an option or `=>`")?.as_str() {
            "with" if reader.peek_word() == Some("arithmetic") => {
                reader.at += 1;
                spec.arithmetic = true;
            }
            "with" => {
                reader.need("[")?;
                while !reader.mark("]") {
                    if !spec.answers.is_empty() {
                        reader.need(";")?;
                    }
                    let control = reader.word("a control")?;
                    reader.need("->")?;
                    let completion = reader.completion()?;
                    let mut writes = Vec::new();
                    while reader.mark("~") {
                        let parameter = reader.word("a parameter")?;
                        reader.need("<-")?;
                        writes.push((parameter, reader.value()?));
                    }
                    spec.answers.push((control, completion, writes));
                }
            }
            "turns" => {
                reader.need("[")?;
                while !reader.mark("]") {
                    if !spec.turns.is_empty() {
                        reader.need(",")?;
                    }
                    let t_str = reader.word("a turn index")?;
                    let t: usize = t_str
                        .parse()
                        .map_err(|_| format!("`{t_str}` is not a turn index"))?;
                    spec.turns.push(t);
                }
            }
            "waiting" => {
                reader.need("[")?;
                while !reader.mark("]") {
                    if !spec.waiting.is_empty() {
                        reader.need(",")?;
                    }
                    let w_str = reader.word("an index among the waiting operations")?;
                    let w: usize = w_str
                        .parse()
                        .map_err(|_| format!("`{w_str}` is not an index"))?;
                    spec.waiting.push(w);
                }
            }
            "cancel_at" => {
                let t_str = reader.word("a turn number")?;
                let t: u64 = t_str
                    .parse()
                    .map_err(|_| format!("`{t_str}` is not a turn number"))?;
                spec.cancel_at_turn = Some(t);
            }
            "capacity" => {
                let n = reader.word("the largest length and count")?;
                let n: u64 = n.parse().map_err(|_| format!("`{n}` is not a capacity"))?;
                spec.config.capacity = Some(Int::from_u64(n));
            }
            "usize" => {
                let bits = reader.word("32 or 64")?;
                let bits: u32 = bits.parse().map_err(|_| "expected 32 or 64".to_string())?;
                spec.config.usize_max = Int::power_of_two(bits).minus(&Int::from_u64(1));
            }
            "fuel" => {
                let fuel = reader.word("a number of steps")?;
                spec.config.fuel = fuel.parse().map_err(|_| "expected a number".to_string())?;
            }
            other => return Err(format!("`{other}` is not an option")),
        }
    }
    spec.expect = match reader.word("the expected end")?.as_str() {
        "done" => {
            let (alternative, payload) = reader.outcome()?;
            RawExpect::Done {
                alternative,
                payload,
            }
        }
        "faulted" => RawExpect::Faulted(reader.string_lit("a fault message string")?),
        "terminated" => RawExpect::Terminated(status(&reader.word("a status from 0 to 255")?)?),
        "stuck" if !spec.erased => RawExpect::Stuck {
            state: reader.word("a stuck state, X1 to X10")?,
            clause: reader.word("a clause")?,
        },
        "undefined" if spec.erased => RawExpect::Other("undefined"),
        "violation" => RawExpect::Other("violation"),
        "host-failed" => RawExpect::Other("host-failed"),
        "fuel" => RawExpect::Other("fuel"),
        "exhausted" => RawExpect::Other("exhausted"),
        "deadlocked" => RawExpect::Other("deadlocked"),
        "not-an-execution" => RawExpect::Other("not-an-execution"),
        other => return Err(format!("`{other}` is not an end of a run")),
    };
    if reader.peek_word() == Some("leaves") {
        if !matches!(spec.expect, RawExpect::Done { .. } | RawExpect::Faulted(_)) {
            return Err(
                "`leaves` follows `done` or `faulted`: no other end has a caller that goes on"
                    .to_string(),
            );
        }
        reader.at += 1;
        reader.need("(")?;
        spec.leaves = Some(reader.values(")")?);
    }
    if reader.peek_word() == Some("trace") {
        reader.at += 1;
        reader.need("[")?;
        let mut events = Vec::new();
        while !reader.mark("]") {
            if !events.is_empty() {
                reader.need(";")?;
            }
            let control = reader.dotted_word("a control")?;
            reader.need("(")?;
            let arguments = reader.values(")")?;
            reader.need("->")?;
            let completion = reader.completion()?;
            events.push(RawEvent {
                control,
                arguments,
                completion,
            });
        }
        spec.trace = Some(events);
    }
    if reader.at != reader.pieces.len() {
        return Err("text after the end of the directive".to_string());
    }
    Ok(Directive::Run(Box::new(spec)))
}

fn directives(source: &str) -> Result<Vec<Directive>, String> {
    let mut joined: Vec<(usize, String)> = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("//!").or(trimmed.strip_prefix("┄!")) else {
            continue;
        };
        let rest = rest.trim();
        let starts = ["run ", "erased ", "reject ", "warn ", "check"]
            .iter()
            .any(|word| rest.starts_with(word));
        match joined.last_mut() {
            Some((_, text)) if !starts => {
                text.push(' ');
                text.push_str(rest);
            }
            _ => joined.push((index + 1, rest.to_string())),
        }
    }
    joined
        .into_iter()
        .map(|(line, text)| directive(line, &text).map_err(|error| format!("line {line}: {error}")))
        .collect()
}

/// The arguments of the entry of a run, and the answers of its script.
type Call = (Vec<Value>, Vec<(String, Answer)>);

/// The call of a run, as values of the program.
fn call_of(program: &Program, raw_spec: &RawRunSpec) -> Result<Call, String> {
    let entry = program
        .control(&raw_spec.entry)
        .map(|id| &program.controls[id]);
    let arguments = resolve_arguments(program, entry, &raw_spec.arguments)?;
    let mut answers = Vec::with_capacity(raw_spec.answers.len());
    for (ctrl, raw_completion, raw_writes) in &raw_spec.answers {
        let answered = program
            .controls
            .iter()
            .find(|control| control.name == *ctrl);
        let completion = raw_completion.resolve(|alternative, i, v| {
            resolve_answer_value(program, answered, v, payload_type(answered, alternative, i))
        })?;
        let mut writes = Vec::with_capacity(raw_writes.len());
        for (parameter, raw) in raw_writes {
            let found = answered.and_then(|control| {
                control
                    .parameters
                    .iter()
                    .position(|candidate| candidate.name == *parameter)
                    .map(|index| (index, control.parameters[index].ty.deref_type()))
            });
            let Some((index, ty)) = found else {
                return Err(format!("`~{parameter}` names no parameter of `{ctrl}`"));
            };
            writes.push((index, resolve_raw_value_typed(program, raw, Some(ty))?));
        }
        answers.push((ctrl.clone(), Answer { completion, writes }));
    }
    Ok((arguments, answers))
}

/// The runs of the directives of a core text file as the compiled program
/// takes them: the entry, its arguments and the answers of the script, in the
/// order of the file. A run is left out where compiled code has no behavior
/// to compare: one that expects a stuck state or a host that fails, or one with
/// another configuration than the default.
pub fn native_runs(source: &str) -> Result<(Program, Vec<NativeRunSpec>), String> {
    let directives = directives(source)?;
    let tree = text::parse(source).map_err(|error| error.to_string())?;
    let program = resolve::resolve(&tree).map_err(|error| error.to_string())?;
    native_specs(program, &directives)
}

/// Prepare native cases from Rails directives against the module that the
/// caller actually elaborated. Keep its closed controls and source provenance.
pub fn native_surface_runs(
    elaborated: &surface::Elaborated,
    source: &str,
) -> Result<(Program, Vec<NativeRunSpec>), String> {
    let mut cases = directives(source)?;
    rename_run_entries(&mut cases, elaborated);
    let program = elaborated.resolve().map_err(|error| error.to_string())?;
    native_specs(program, &cases)
}

fn rename_run_entries(cases: &mut [Directive], elaborated: &surface::Elaborated) {
    for case in cases {
        if let Directive::Run(spec) = case
            && let Some(core) = elaborated.renamed.get(&spec.entry)
        {
            spec.entry.clone_from(core);
        }
    }
}

fn native_specs(
    program: Program,
    directives: &[Directive],
) -> Result<(Program, Vec<NativeRunSpec>), String> {
    let mut specs = Vec::new();
    for directive in directives {
        let Directive::Run(raw_spec) = directive else {
            continue;
        };
        // A run that ends is one for compiled code, `exhausted` among them:
        // the harness has the capacity that a script gives ([E-Exhaust]).
        // So is a run at rest, which ends the execution ([E-Rest]).
        let ends = matches!(
            raw_spec.expect,
            RawExpect::Done { .. }
                | RawExpect::Faulted(_)
                | RawExpect::Terminated(_)
                | RawExpect::Other("exhausted" | "deadlocked")
        );
        if !ends || raw_spec.config.usize_max != Config::default().usize_max {
            continue;
        }
        let capacity = match &raw_spec.config.capacity {
            Some(capacity) => Some(
                capacity
                    .to_i128()
                    .and_then(|capacity| u64::try_from(capacity).ok())
                    .ok_or_else(|| format!("line {}: a capacity past 2^64", raw_spec.line))?,
            ),
            None => None,
        };
        let (arguments, answers) =
            call_of(&program, raw_spec).map_err(|err| format!("line {}: {err}", raw_spec.line))?;
        // A compiled run is held to what its directive says that it leaves
        // behind its borrowed arguments, as the oracle's run is.
        let leaves = if matches!(
            raw_spec.expect,
            RawExpect::Done { .. } | RawExpect::Faulted(_)
        ) {
            let given = places_given(&program, &raw_spec.entry, &arguments);
            Some(
                stated_leaves(&program, raw_spec, &given)
                    .map_err(|err| format!("line {}: {err}", raw_spec.line))?,
            )
        } else {
            None
        };
        specs.push(NativeRunSpec {
            entry: raw_spec.entry.clone(),
            arguments,
            arithmetic: raw_spec.arithmetic,
            turns: raw_spec.turns.clone(),
            waiting: raw_spec.waiting.clone(),
            cancel_at_turn: raw_spec.cancel_at_turn,
            capacity,
            refusal: None,
            answers,
            leaves,
        });
    }
    Ok((program, specs))
}

/// The places that a run of `entry` on `arguments` is lent, each with its
/// type and the value given ([`lent`]).
fn places_given(program: &Program, entry: &str, arguments: &[Value]) -> Vec<(Type, Value)> {
    program
        .control(entry)
        .map(|id| {
            let parameters: Vec<Type> = program.controls[id]
                .parameters
                .iter()
                .map(|parameter| parameter.ty.clone())
                .collect();
            lent(program, &parameters, arguments)
        })
        .unwrap_or_default()
}

/// What a directive says that its run leaves in the places `given`: the
/// list after `leaves`, and without one what each place was given.
fn stated_leaves(
    program: &Program,
    raw_spec: &RawRunSpec,
    given: &[(Type, Value)],
) -> Result<Vec<Value>, String> {
    match &raw_spec.leaves {
        None => Ok(given.iter().map(|(_, value)| value.clone()).collect()),
        Some(written) if written.len() != given.len() => Err(format!(
            "`leaves` has {} values, and {} borrows are among the arguments of `{}`",
            written.len(),
            given.len(),
            raw_spec.entry
        )),
        Some(written) => written
            .iter()
            .zip(given)
            .map(|(raw, (ty, _))| resolve_raw_value_typed(program, raw, Some(ty)))
            .collect(),
    }
}

/// What the directives of one file came to.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub runs: usize,
    pub compared: usize,
    /// The runs that end `done` or `faulted` with a borrow among the
    /// arguments of their entry, and those of them that leave a place with
    /// another value than it was given (core, section 6.11).
    pub lent_runs: usize,
    pub left_changed: usize,
    pub failures: Vec<String>,
    pub rules: BTreeMap<&'static str, u64>,
    pub stuck: BTreeSet<String>,
    /// The controls in which a run was stuck, each with the states it was
    /// stuck in (`X2 E-Var`).
    pub stuck_in: BTreeMap<String, BTreeSet<String>>,
    /// What the oracle said of each stuck run, by the control it was stuck
    /// in: a borrow that is dead says what ended it ([B2], [B4]).
    pub stuck_details: BTreeMap<String, BTreeSet<String>>,
    pub rejected: Option<String>,
}

fn kind(end: &End) -> &'static str {
    match end {
        End::Done { .. } => "done",
        End::Faulted(_) => "faulted",
        End::Terminated(_) => "terminated",
        End::Stuck(_) => "stuck",
        End::HostViolation(_) => "violation",
        End::HostFailed(_) => "host-failed",
        End::OutOfFuel => "fuel",
        End::Exhausted => "exhausted",
        End::Deadlocked => "deadlocked",
        End::NotAnExecution(_) => "not-an-execution",
    }
}

fn events(trace: &[Event]) -> String {
    let shown: Vec<String> = trace.iter().map(Event::to_string).collect();
    shown.join("; ")
}

/// Reads a core text file and carries out its directives.
pub fn check(source: &str) -> Report {
    check_with(source, || None)
}

/// Reads a Rails surface file, elaborates it into the core form, and carries
/// out its directives.
pub fn check_surface(source: &str) -> Report {
    check_with(source, || Some(surface::elaborate_with_warnings(source)))
}

/// Runs the directives in `script` against the Rails program at `path`.
/// The corpus uses this form to keep its observation scripts outside the
/// program. For directives embedded in an entry already read by the
/// caller, use [`check_surface_entry`].
pub fn check_surface_file(path: &str, script: &str) -> Report {
    check_with(script, || Some(surface::elaborate_file(path)))
}

/// Runs the directives from the supplied entry text against that same
/// revision, resolving its imports relative to `path` ([U21]).
pub fn check_surface_entry(path: &str, source: &str) -> Report {
    check_with(source, || {
        Some(surface::elaborate_file_source(path, source))
    })
}

/// Runs the directives from `source` against an in-memory module reader,
/// always supplying `source` when `path` itself is requested ([U21]).
pub fn check_surface_with_files(
    path: &str,
    source: &str,
    read: &mut (dyn FnMut(&str) -> Result<String, String> + Send),
) -> Report {
    let mut read_with_entry = |requested: &str| {
        if requested == path {
            Ok(source.to_string())
        } else {
            read(requested)
        }
    };
    check_with(source, || {
        Some(surface::elaborate_with_files(path, &mut read_with_entry))
    })
}

/// Parses a single directive value expression (such as `42`, `"notes.txt"`,
/// `handle#1`, `[1, 2]`, `{ "k" ↦ 1 }`, or `policy {4, 200, 5000, 3000}`)
/// against `program` and an optional expected type.
pub fn parse_value(
    program: &Program,
    text: &str,
    expected: Option<&Type>,
) -> Result<Value, String> {
    let mut reader = Reader {
        pieces: pieces(text)?,
        at: 0,
    };
    let raw = reader.value()?;
    if reader.at != reader.pieces.len() {
        return Err("unexpected trailing tokens after value".to_string());
    }
    resolve_raw_value_typed(program, &raw, expected)
}

/// Parses a single host-answer payload or write value against `control`
/// (allowing borrow places like `&x[0]` or `&~p.left` in addition to plain
/// values).
pub fn parse_answer_value(
    program: &Program,
    control: Option<&Control>,
    text: &str,
    expected: Option<&Type>,
) -> Result<Value, String> {
    let mut reader = Reader {
        pieces: pieces(text)?,
        at: 0,
    };
    let raw = reader.value()?;
    if reader.at != reader.pieces.len() {
        return Err("unexpected trailing tokens after answer value".to_string());
    }
    resolve_answer_value(program, control, &raw, expected)
}

fn check_with(
    source: &str,
    read_surface: impl FnOnce() -> Option<Result<surface::Elaborated, surface::Error>>,
) -> Report {
    let mut origins = Arc::default();
    let mut report = check_named(source, read_surface, &mut origins);
    for failure in &mut report.failures {
        *failure = origins.shown(failure);
    }
    report
}

/// [`check_with`], with the names of the core in the ends of the runs, and
/// the names of the files in `origins`.
fn check_named(
    source: &str,
    read_surface: impl FnOnce() -> Option<Result<surface::Elaborated, surface::Error>>,
    origins: &mut Arc<Origins>,
) -> Report {
    let mut report = Report::default();
    let mut directives = match directives(source) {
        Ok(directives) => directives,
        Err(error) => {
            report.failures.push(error);
            return report;
        }
    };
    let rejection = directives.iter().find_map(|directive| match directive {
        Directive::Reject { line, clause } => Some((*line, clause.clone())),
        Directive::Run(_) | Directive::Check { .. } | Directive::Warn { .. } => None,
    });
    let mut all_warnings: Vec<surface::Warning> = Vec::new();
    // A surface program with generic declarations resolves with their
    // instances ([U24] of the surface).
    let mut elaborated_program: Option<surface::Elaborated> = None;
    let tree = if let Some(elaborated) = read_surface() {
        match (elaborated, &rejection) {
            (Ok(elaborated), _) => {
                all_warnings.extend(elaborated.warnings.iter().cloned());
                // A run names a control as its file does; the core program
                // may have another name for it ([U12] of the surface).
                rename_run_entries(&mut directives, &elaborated);
                origins.clone_from(&elaborated.origins);
                let tree = elaborated.program.clone();
                elaborated_program = Some(elaborated);
                tree
            }
            (Err(error), Some((_, clause))) if error.clause == *clause => {
                report.rejected = Some(clause.clone());
                if directives.len() > 1 {
                    report
                        .failures
                        .push("a refused program has no runs".to_string());
                }
                return report;
            }
            (Err(error), Some((line, clause))) => {
                report.failures.push(format!(
                    "line {line}: expected a refusal by [{clause}], got: {error}"
                ));
                return report;
            }
            (Err(error), None) => {
                report
                    .failures
                    .push(format!("the program is refused: {error}"));
                return report;
            }
        }
    } else {
        match text::parse(source) {
            Ok(tree) => tree,
            Err(error) => {
                report
                    .failures
                    .push(format!("the text is not read: {error}"));
                return report;
            }
        }
    };
    // The program of the abstract instances of its generic declarations is
    // resolved and checked with it (section 4 of the core).
    let resolved = match &elaborated_program {
        Some(elaborated) => elaborated
            .resolve()
            .and_then(|program| Ok((program, elaborated.resolve_templates().transpose()?))),
        None => resolve::resolve(&tree).map(|program| (program, None)),
    };
    let (program, templates) = match (resolved, rejection) {
        (Err(error), Some((_, clause))) if error.clause == clause => {
            report.rejected = Some(clause);
            if directives.len() > 1 {
                report
                    .failures
                    .push("a refused program has no runs".to_string());
            }
            return report;
        }
        (Err(error), Some((line, clause))) => {
            report.failures.push(format!(
                "line {line}: expected a refusal by [{clause}], got: {error}"
            ));
            return report;
        }
        (Err(error), None) => {
            report
                .failures
                .push(format!("the program is refused: {error}"));
            return report;
        }
        (Ok((program, templates)), Some((line, clause))) => {
            match crate::check_with_templates(&program, templates.as_ref()) {
                Err(error) if error.clause == clause => {
                    report.rejected = Some(clause);
                    if directives.len() > 1 {
                        report
                            .failures
                            .push("a refused program has no runs".to_string());
                    }
                    return report;
                }
                Err(error) => {
                    report.failures.push(format!(
                        "line {line}: expected a refusal by [{clause}], got: {error}"
                    ));
                    return report;
                }
                Ok(_) => {
                    report.failures.push(format!(
                        "line {line}: expected a refusal by [{clause}], and the program is accepted"
                    ));
                    return report;
                }
            }
        }
        (Ok(programs), None) => programs,
    };
    let needs_checker = directives
        .iter()
        .any(|d| matches!(d, Directive::Check { .. } | Directive::Warn { .. }));
    if needs_checker {
        match crate::check_with_templates(&program, templates.as_ref()) {
            Ok(mut checked) => {
                all_warnings.extend(checked.swap_remove(0).warnings);
            }
            Err(error) => {
                for directive in &directives {
                    if let Directive::Check { line } | Directive::Warn { line, .. } = directive {
                        report
                            .failures
                            .push(format!("line {line}: check failed: {error}"));
                    }
                }
            }
        }
    }
    for directive in &directives {
        if let Directive::Warn { line, clause } = directive {
            let matched = all_warnings.iter().any(|w| {
                w.clause == clause.as_str()
                    || (clause == "U18" && w.clause == "U5")
                    || (clause == "U5" && w.clause == "U18")
            });
            if !matched {
                report.failures.push(format!(
                    "line {line}: expected a warning by [{clause}], got {:?}",
                    all_warnings
                ));
            }
        }
    }
    for directive in directives {
        let Directive::Run(raw_spec) = directive else {
            continue;
        };
        report.runs += 1;
        let (arguments, answers) = match call_of(&program, &raw_spec) {
            Ok(call) => call,
            Err(err) => {
                report
                    .failures
                    .push(format!("line {}: {err}", raw_spec.line));
                continue;
            }
        };
        let expect = match &raw_spec.expect {
            RawExpect::Done {
                alternative,
                payload,
            } => match resolve_payload(&program, &raw_spec.entry, alternative, payload) {
                Ok(p) => Expect::Done {
                    alternative: alternative.clone(),
                    payload: p,
                },
                Err(err) => {
                    report
                        .failures
                        .push(format!("line {}: {err}", raw_spec.line));
                    continue;
                }
            },
            RawExpect::Faulted(m) => Expect::Faulted(m.clone()),
            RawExpect::Terminated(status) => Expect::Terminated(*status),
            RawExpect::Stuck { state, clause } => Expect::Stuck {
                state: state.clone(),
                clause: clause.clone(),
            },
            RawExpect::Other(s) => Expect::Other(s),
        };
        // What the run is to leave behind the borrows among its arguments:
        // what the directive says, and without `leaves` what it was given.
        let given = places_given(&program, &raw_spec.entry, &arguments);
        let as_given: Vec<Value> = given.iter().map(|(_, value)| value.clone()).collect();
        let leaves = match stated_leaves(&program, &raw_spec, &given) {
            Ok(leaves) => leaves,
            Err(error) => {
                report
                    .failures
                    .push(format!("line {}: {error}", raw_spec.line));
                continue;
            }
        };
        let trace = match raw_spec
            .trace
            .as_ref()
            .map(|events| {
                events
                    .iter()
                    .map(|event| event.resolve(&program))
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()
        {
            Ok(trace) => trace,
            Err(error) => {
                report
                    .failures
                    .push(format!("line {}: {error}", raw_spec.line));
                continue;
            }
        };

        let mut scheduled = Scheduled {
            inner: Arithmetic(Script {
                answers: answers.into_iter().collect(),
            }),
            turns: raw_spec.turns.iter().copied().collect(),
            waiting: raw_spec.waiting.iter().copied().collect(),
            cancel_at_turn: raw_spec.cancel_at_turn,
            cancel_decisions: std::collections::VecDeque::new(),
        };
        let mut plain_scheduled = Scheduled {
            inner: Script {
                answers: scheduled.inner.0.answers.clone(),
            },
            turns: raw_spec.turns.iter().copied().collect(),
            waiting: raw_spec.waiting.iter().copied().collect(),
            cancel_at_turn: raw_spec.cancel_at_turn,
            cancel_decisions: std::collections::VecDeque::new(),
        };
        let host: &mut dyn Host = if raw_spec.arithmetic {
            &mut scheduled
        } else {
            &mut plain_scheduled
        };
        if raw_spec.erased {
            let outcome = erased::run(&program, &raw_spec.entry, arguments, host, &raw_spec.config);
            if !as_given.is_empty()
                && matches!(
                    outcome.end,
                    erased::End::Done { .. } | erased::End::Faulted(_)
                )
            {
                report.lent_runs += 1;
                report.left_changed += usize::from(outcome.left != as_given);
            }
            let as_expected = match (&expect, &outcome.end) {
                (
                    Expect::Done {
                        alternative,
                        payload,
                    },
                    erased::End::Done {
                        alternative: a,
                        payload: p,
                    },
                ) => alternative == a && payload == p,
                (Expect::Faulted(m1), erased::End::Faulted(m2)) => m1 == m2,
                (Expect::Terminated(n1), erased::End::Terminated(n2)) => n1 == n2,
                (Expect::Other(expected), end) => {
                    *expected
                        == match end {
                            erased::End::Done { .. } => "done",
                            erased::End::Faulted(_) => "faulted",
                            erased::End::Terminated(_) => "terminated",
                            erased::End::Undefined(_) => "undefined",
                            erased::End::HostFailed(_) => "host-failed",
                            erased::End::OutOfFuel => "fuel",
                            erased::End::Exhausted => "exhausted",
                            erased::End::Deadlocked => "deadlocked",
                            erased::End::NotAnExecution(_) => "not-an-execution",
                        }
                }
                _ => false,
            };
            if !as_expected {
                report.failures.push(format!(
                    "line {}: erased {}: expected {}, got: {}",
                    raw_spec.line, raw_spec.entry, expect, outcome.end
                ));
            } else if matches!(
                outcome.end,
                erased::End::Done { .. } | erased::End::Faulted(_)
            ) && outcome.left != leaves
            {
                report.failures.push(format!(
                    "line {}: erased {}: leaves ({}), expected ({})",
                    raw_spec.line,
                    raw_spec.entry,
                    crate::oracle::list(&outcome.left),
                    crate::oracle::list(&leaves)
                ));
            } else if let Some(expected) = &trace
                && *expected != outcome.trace
            {
                report.failures.push(format!(
                    "line {}: erased {}: the trace is [{}]",
                    raw_spec.line,
                    raw_spec.entry,
                    events(&outcome.trace)
                ));
            }
            continue;
        }
        let compared = compare(&program, &raw_spec.entry, arguments, host, &raw_spec.config);
        match &compared.verdict {
            Verdict::Same => report.compared += 1,
            Verdict::NotCompared => {}
            Verdict::Differ(difference) => report.failures.push(format!(
                "line {}: run {}: {difference}",
                raw_spec.line, raw_spec.entry
            )),
        }
        let outcome = compared.oracle;
        for (clause, count) in &outcome.rules {
            *report.rules.entry(clause).or_insert(0) += count;
        }
        if !as_given.is_empty() && matches!(outcome.end, End::Done { .. } | End::Faulted(_)) {
            report.lent_runs += 1;
            let unchanged = outcome
                .left
                .iter()
                .map(Option::as_ref)
                .eq(as_given.iter().map(Some));
            report.left_changed += usize::from(!unchanged);
        }
        let as_expected = match (&expect, &outcome.end) {
            (
                Expect::Done {
                    alternative,
                    payload,
                },
                End::Done {
                    alternative: a,
                    payload: p,
                },
            ) => alternative == a && payload == p,
            (Expect::Faulted(m1), End::Faulted(m2)) => m1 == m2,
            (Expect::Terminated(n1), End::Terminated(n2)) => n1 == n2,
            (Expect::Stuck { state, clause }, End::Stuck(stuck)) => {
                let label = format!("X{} {}", stuck.state, stuck.clause);
                report
                    .stuck_in
                    .entry(stuck.control.clone())
                    .or_default()
                    .insert(label.clone());
                report.stuck.insert(label);
                report
                    .stuck_details
                    .entry(stuck.control.clone())
                    .or_default()
                    .insert(stuck.detail.clone());
                *state == format!("X{}", stuck.state) && clause == stuck.clause
            }
            (Expect::Other(expected), end) => *expected == kind(end),
            _ => false,
        };
        if !as_expected {
            report.failures.push(format!(
                "line {}: run {}: expected {}, got: {}",
                raw_spec.line, raw_spec.entry, expect, outcome.end
            ));
            continue;
        }
        if matches!(outcome.end, End::Done { .. } | End::Faulted(_))
            && !outcome
                .left
                .iter()
                .map(Option::as_ref)
                .eq(leaves.iter().map(Some))
        {
            let left: Vec<String> = outcome
                .left
                .iter()
                .map(|left| match left {
                    Some(value) => value.to_string(),
                    None => "moved".to_string(),
                })
                .collect();
            report.failures.push(format!(
                "line {}: run {}: leaves ({}), expected ({})",
                raw_spec.line,
                raw_spec.entry,
                left.join(", "),
                crate::oracle::list(&leaves)
            ));
            continue;
        }
        if let Some(expected) = &trace
            && *expected != outcome.trace
        {
            report.failures.push(format!(
                "line {}: run {}: the trace is [{}]",
                raw_spec.line,
                raw_spec.entry,
                events(&outcome.trace)
            ));
        }
    }
    report
}
