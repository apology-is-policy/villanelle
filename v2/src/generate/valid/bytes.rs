//! The two views between text and bytes in generated programs (`vn2 fuzz
//! --slice 5`): `r : &[u8] := &bytes(p)`, the bytes of a text ([E-Bytes]),
//! and `d : Δ as_text(b) ▸ text {t} │ invalid {at}`, bytes read as text
//! ([E-AsText]).
//!
//! They are written in some programs of slice 5 only: `Generator.byte_views`
//! says which, and every choice of them comes from a random source of its
//! own, `Generator.octets`. A program without them draws nothing more from
//! the other sources, so it is the program it was before they were written,
//! and so are the explanations of its mutants in `tests/audit/slice5.txt`.
//!
//! A byte view is made of a text that may be lent shared ([L3]): one that a
//! name or a place within a name holds, one behind a borrow name, or a
//! fresh literal. The name bound holds a shared loan on the text and the
//! loans of a borrow name that the text is behind ([L1]); what is known of
//! it is the length of the text ([I7]), which the checker knows of a
//! literal ([A3]): where a fresh literal has a byte, one of its bytes may
//! be read at a literal index below its length ([P5]). The steps of slices
//! 2 and 3 read the view as any vector behind a shared borrow.
//!
//! Bytes are read as text through a shared borrow of a vector of `u8` that
//! may be lent: an owned vector, one behind a borrow name, a byte view, or
//! a fresh vector made of scalars of one to four bytes and of sequences
//! that no text has, so that both alternatives occur. The generator does
//! not say which occurs: the fact logic has no term for well-formed bytes,
//! so the statements of both arms are checked, but for `invalid` where the
//! vector is known to be empty, since `at < len(b)` has no value then. The
//! text holds the loans of the operand ([L4]) and has the length of the
//! bytes. On `invalid` the byte at `at` may be read ([P5] by `at <
//! len(b)`). On `text` one statement more may measure the text, clone it,
//! take its bytes again, or step over its first scalar, which a text of at
//! least one byte has (`finished` cannot occur there, by `len(t) =
//! len(b)`).

use super::borrows::{Loan, Spot};
use super::data::arm;
use super::{
    BorrowMode, Command, Expr, Generator, IntType, Know, Range, Selector, Type, Val, and_selector,
    int, name,
};

/// Texts for a fresh string: none, and scalars of one to four bytes.
const TEXTS: [&str; 6] = ["", "a", "né", "€5", "🦊", "héllo→"];

/// Scalars of one to four bytes, the last of a row of the table of
/// [E-AsText] among them.
const WELL_FORMED: [&[u8]; 6] = [
    &[0x61],
    &[0xc3, 0xa9],
    &[0xe2, 0x82, 0xac],
    &[0xed, 0x9f, 0xbf],
    &[0xf0, 0x9f, 0xa6, 0x8a],
    &[0xf4, 0x8f, 0xbf, 0xbf],
];

/// Bytes that no text has: no lead byte, a continuation alone, scalars cut
/// short, an overlong form, a surrogate and a scalar past U+10FFFF.
const ILL_FORMED: [&[u8]; 8] = [
    &[0xff],
    &[0x80],
    &[0xc3],
    &[0xc0, 0xaf],
    &[0xe2, 0x82],
    &[0xed, 0xa0, 0x80],
    &[0xf0, 0x9f, 0xa6],
    &[0xf4, 0x90, 0x80, 0x80],
];

/// The greatest literal index at which a byte of a fresh text is read.
const MOST: i128 = 3;

fn bytes_type() -> Type {
    Type::Vector(Box::new(Type::Int(IntType::U8)))
}

impl Generator<'_> {
    /// A byte view, or bytes read as text. False when none could be written.
    pub(super) fn byte_step(&mut self, selector: &Selector, running: &[usize]) -> bool {
        if self.octets.chance(1, 3) {
            self.bind_bytes(selector, running)
        } else {
            self.read_as_text(selector, running)
        }
    }

    /// The place that the name `owner`, bound just now, may lend shared.
    fn fresh_spot(&self, running: &[usize], owner: &str) -> Option<Spot> {
        self.lendable(running, BorrowMode::Shared)
            .into_iter()
            .find(|spot| matches!(&spot.expr, Expr::Name(root) if root == owner))
    }

    /// `r : &[u8] := &bytes(p)`, and where `p` is a fresh literal with a
    /// byte, now and then `x : u8 := r[i]` for a literal `i` below its
    /// length.
    fn bind_bytes(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let mut candidates: Vec<Spot> = self
            .lendable(running, BorrowMode::Shared)
            .into_iter()
            .filter(|spot| spot.ty == Type::String && matches!(spot.know, Know::Sized(_)))
            .collect();
        let mut spot = if candidates.is_empty() || self.octets.chance(1, 3) {
            let text = *self.octets.pick(&TEXTS);
            let owner = self.fresh("v");
            let mutable = self.octets.chance(1, 2);
            self.push(
                selector,
                Command::Bind {
                    mutable,
                    name: owner.clone(),
                    ty: Some(Type::String),
                    value: Expr::String(text.to_string()),
                },
            );
            let length = Range::point(text.len() as i128);
            let slot = self.slot(&Type::String, mutable, Know::Sized(length));
            self.bind_name(running, &owner, &slot);
            let Some(spot) = self.fresh_spot(running, &owner) else {
                return true;
            };
            spot
        } else {
            candidates.swap_remove(self.octets.index(candidates.len()))
        };
        let Know::Sized(length) = spot.know else {
            return false;
        };
        spot.expr = Expr::Call("bytes".to_string(), vec![spot.expr]);
        spot.ty = bytes_type();
        let view = self.bind_lent_spot(selector, running, BorrowMode::Shared, spot);
        if length.lo >= 1 && self.octets.chance(1, 2) {
            let index = self.octets.index(length.lo.min(MOST + 1) as usize);
            let read = self.fresh("v");
            let byte = Type::Int(IntType::U8);
            self.push(
                selector,
                Command::Bind {
                    mutable: false,
                    name: read.clone(),
                    ty: Some(byte.clone()),
                    value: Expr::Index(Box::new(name(&view)), Box::new(int(index as i128))),
                },
            );
            let slot = self.slot(&byte, false, self.types.top(&byte));
            self.bind_name(running, &read, &slot);
        }
        // The bytes of a text are text: half of the views are read back.
        if self.octets.chance(1, 2)
            && let Some(spot) = self.fresh_spot(running, &view)
        {
            self.decide_as_text(selector, running, spot);
        }
        true
    }

    /// `v : [u8] := [b̅]`: up to three scalars or sequences that no text
    /// has. The name bound.
    fn fresh_bytes(&mut self, selector: &Selector, running: &[usize]) -> String {
        let mut bytes: Vec<u8> = Vec::new();
        for _ in 0..self.octets.index(4) {
            bytes.extend_from_slice(if self.octets.chance(2, 3) {
                self.octets.pick(&WELL_FORMED)
            } else {
                self.octets.pick(&ILL_FORMED)
            });
        }
        let owner = self.fresh("v");
        let mutable = self.octets.chance(1, 2);
        let ty = bytes_type();
        self.push(
            selector,
            Command::Bind {
                mutable,
                name: owner.clone(),
                ty: Some(ty.clone()),
                value: Expr::Vector(bytes.iter().map(|&byte| int(i128::from(byte))).collect()),
            },
        );
        let length = Range::point(bytes.len() as i128);
        let slot = self.slot(&ty, mutable, Know::Sized(length));
        self.bind_name(running, &owner, &slot);
        owner
    }

    /// Bytes read as text: those of a place that may be lent, or of a
    /// fresh vector.
    fn read_as_text(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let wanted = bytes_type();
        let mut candidates: Vec<Spot> = self
            .lendable(running, BorrowMode::Shared)
            .into_iter()
            .filter(|spot| spot.ty == wanted && matches!(spot.know, Know::Sized(_)))
            .collect();
        let spot = if candidates.is_empty() || self.octets.chance(1, 3) {
            let owner = self.fresh_bytes(selector, running);
            let Some(spot) = self.fresh_spot(running, &owner) else {
                return true;
            };
            spot
        } else {
            candidates.swap_remove(self.octets.index(candidates.len()))
        };
        self.decide_as_text(selector, running, spot);
        true
    }

    /// `d : Δ as_text(b) ▸ text {t} │ invalid {at}` on the bytes at `spot`,
    /// and what its arms read.
    fn decide_as_text(&mut self, selector: &Selector, running: &[usize], spot: Spot) {
        let Know::Sized(length) = spot.know else {
            return;
        };
        // The operand: a borrow of the place, or a shared borrow name as it
        // is, whose loans the text then holds ([L1]).
        let env = self.merged_env(running);
        let shared_name = spot.path.is_empty()
            && env
                .get(&spot.root)
                .is_some_and(|slot| matches!(slot.ty, Type::Ref(BorrowMode::Shared, _)));
        let (operand, loans) = if shared_name && self.octets.chance(1, 2) {
            (name(&spot.root), env[&spot.root].loans.clone())
        } else {
            (
                Expr::Borrow(BorrowMode::Shared, Box::new(spot.expr.clone())),
                self.spot_loans(running, BorrowMode::Shared, &spot),
            )
        };
        let (text, at) = (self.fresh("r"), self.fresh("v"));
        let arms = vec![arm("text", &[&text]), arm("invalid", &[&at])];
        let site = self.operation(selector, "as_text", vec![operand], arms);
        let text_ty = Type::Ref(BorrowMode::Shared, Box::new(Type::String));
        let mut held = self.slot(&text_ty, false, Know::Sized(length));
        held.loans = loans;
        // `at < len(b)`: no vector of no bytes is `invalid`.
        let position = (length.hi >= 1).then(|| {
            let below = Range::new(0, length.hi - 1);
            self.slot(
                &Type::Int(IntType::Usize),
                false,
                Know::Int(Val::value(IntType::Usize, below)),
            )
        });
        let outcomes = running
            .iter()
            .map(|&index| {
                let env = self.scope().live[index].env.clone();
                let mut read = env.clone();
                read.insert(text.clone(), held.clone());
                let unread = position.as_ref().map(|slot| {
                    let mut env = env;
                    env.insert(at.clone(), slot.clone());
                    env
                });
                vec![Some(read), unread]
            })
            .collect();
        self.split(selector, running, &site, &["text", "invalid"], outcomes);

        let on = |alternative: &str| {
            and_selector(
                selector,
                Selector::Atom(site.clone(), alternative.to_string()),
            )
        };
        // The byte that ends the well-formed prefix.
        let invalid = on("invalid");
        let taken = self.running(&invalid);
        if !taken.is_empty() && self.octets.chance(2, 3) {
            let read = self.fresh("v");
            let byte = Type::Int(IntType::U8);
            self.push(
                &invalid,
                Command::Bind {
                    mutable: false,
                    name: read.clone(),
                    ty: Some(byte.clone()),
                    value: Expr::Index(Box::new(spot.expr.clone()), Box::new(name(&at))),
                },
            );
            let slot = self.slot(&byte, false, self.types.top(&byte));
            self.bind_name(&taken, &read, &slot);
        }
        let read = on("text");
        let taken = self.running(&read);
        if taken.is_empty() {
            return;
        }
        match self.octets.below(6) {
            // The text is left to the statements that follow.
            0 => {}
            1 => {
                let measure = self.fresh("v");
                let ty = Type::Int(IntType::Usize);
                self.push(
                    &read,
                    Command::Bind {
                        mutable: false,
                        name: measure.clone(),
                        ty: Some(ty.clone()),
                        value: Expr::Len(Box::new(name(&text))),
                    },
                );
                let know = Know::Int(Val::value(IntType::Usize, length));
                let slot = self.slot(&ty, false, know);
                self.bind_name(&taken, &measure, &slot);
            }
            2 => {
                let copy = self.fresh("v");
                self.push(
                    &read,
                    Command::Bind {
                        mutable: false,
                        name: copy.clone(),
                        ty: Some(Type::String),
                        value: Expr::Clone(Box::new(name(&text))),
                    },
                );
                let slot = self.slot(&Type::String, false, Know::Sized(length));
                self.bind_name(&taken, &copy, &slot);
            }
            3 => {
                let again = self.fresh("r");
                let ty = Type::Ref(BorrowMode::Shared, Box::new(bytes_type()));
                let place = Expr::Call("bytes".to_string(), vec![name(&text)]);
                self.push(
                    &read,
                    Command::Bind {
                        mutable: false,
                        name: again.clone(),
                        ty: Some(ty.clone()),
                        value: Expr::Borrow(BorrowMode::Shared, Box::new(place)),
                    },
                );
                let mut slot = self.slot(&ty, false, Know::Sized(length));
                slot.loans = held.loans.clone();
                slot.loans.push(Loan {
                    root: text.clone(),
                    path: Vec::new(),
                    mode: BorrowMode::Shared,
                });
                self.bind_name(&taken, &again, &slot);
            }
            _ => self.first_scalar(&read, &taken, &text, length),
        }
    }

    /// `e : Δ $text_step(t, 0) ▸ found {value, next} │ finished`
    /// ([E-TextStep]): the first scalar of a text of `length` bytes and the
    /// position after it. A text with a byte has one, and one with none has
    /// none.
    fn first_scalar(&mut self, selector: &Selector, running: &[usize], text: &str, length: Range) {
        let (value, next) = (self.fresh("v"), self.fresh("v"));
        let arms = vec![arm("found", &[&value, &next]), arm("finished", &[])];
        let arguments = vec![name(text), int(0)];
        let site = self.operation(selector, "$text_step", arguments, arms);
        let scalar = Know::Int(Val::value(IntType::U32, Range::new(0, 0x10_ffff)));
        let after = Know::Int(Val::value(IntType::Usize, Range::new(1, length.hi)));
        let outcomes = running
            .iter()
            .map(|&index| {
                let env = self.scope().live[index].env.clone();
                let found = (length.hi >= 1).then(|| {
                    let mut env = env.clone();
                    let slot = self.slot(&Type::Int(IntType::U32), false, scalar.clone());
                    env.insert(value.clone(), slot);
                    let slot = self.slot(&Type::Int(IntType::Usize), false, after.clone());
                    env.insert(next.clone(), slot);
                    env
                });
                let finished = (length.lo == 0).then_some(env);
                vec![found, finished]
            })
            .collect();
        self.split(selector, running, &site, &["found", "finished"], outcomes);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Env, POS, Path, Scope, data_generator};
    use super::*;
    use crate::syntax::{Alternative, Control, Declaration, Parameter, Program, Statement};
    use crate::{check, rng::Rng, script};
    use std::collections::BTreeMap;

    /// What a name holds while the statements of a step are followed by
    /// hand, with the conversions of the Rust library.
    #[derive(Clone, Debug, PartialEq)]
    enum Held {
        Bytes(Vec<u8>),
        Text(String),
        Int(usize),
    }

    impl Held {
        fn bytes(&self) -> Vec<u8> {
            match self {
                Held::Bytes(bytes) => bytes.clone(),
                Held::Text(text) => text.as_bytes().to_vec(),
                Held::Int(_) => panic!("an integer has no bytes"),
            }
        }

        fn shown(&self) -> String {
            match self {
                Held::Bytes(bytes) => format!("{bytes:?}"),
                Held::Text(text) => format!("\"{text}\""),
                Held::Int(value) => value.to_string(),
            }
        }
    }

    /// The names of one execution and the alternative taken at each site.
    #[derive(Default)]
    struct Followed {
        names: BTreeMap<String, Held>,
        taken: BTreeMap<String, String>,
    }

    impl Followed {
        fn holds(&self, selector: &Selector) -> bool {
            match selector {
                Selector::Top => true,
                Selector::Atom(site, alternative) => self.taken.get(site) == Some(alternative),
                Selector::And(left, right) => self.holds(left) && self.holds(right),
                other => panic!("no step writes the selector {other:?}"),
            }
        }

        fn value(&self, expr: &Expr) -> Held {
            match expr {
                Expr::Vector(items) => Held::Bytes(
                    items
                        .iter()
                        .map(|item| match self.value(item) {
                            Held::Int(byte) => u8::try_from(byte).expect("a byte"),
                            other => panic!("expected a byte, got {other:?}"),
                        })
                        .collect(),
                ),
                Expr::Integer(value) => {
                    Held::Int(usize::try_from(value.to_i128().unwrap()).unwrap())
                }
                Expr::String(text) => Held::Text(text.clone()),
                Expr::Name(held) => self.names[held].clone(),
                Expr::Borrow(BorrowMode::Shared, place) | Expr::Clone(place) => self.value(place),
                Expr::Call(operation, arguments) if operation == "bytes" => {
                    Held::Bytes(self.value(&arguments[0]).bytes())
                }
                Expr::Index(base, index) => {
                    let Held::Int(index) = self.value(index) else {
                        panic!("expected a position")
                    };
                    Held::Int(usize::from(self.value(base).bytes()[index]))
                }
                Expr::Len(inner) => Held::Int(self.value(inner).bytes().len()),
                other => panic!("no step writes the expression {other}"),
            }
        }

        /// The statements of a step, in their order.
        fn follow(&mut self, statements: &[Statement]) {
            for statement in statements {
                if !self.holds(&statement.selector) {
                    continue;
                }
                match &statement.command {
                    Command::Bind { name, value, .. } => {
                        let value = self.value(value);
                        self.names.insert(name.clone(), value);
                    }
                    Command::Decide {
                        site,
                        operation,
                        arguments,
                        arms,
                        ..
                    } if operation == "as_text" => {
                        let bytes = self.value(&arguments[0]).bytes();
                        let taken = match String::from_utf8(bytes) {
                            Ok(text) => {
                                self.names
                                    .insert(arms[0].names[0].clone(), Held::Text(text));
                                "text"
                            }
                            Err(error) => {
                                let at = error.utf8_error().valid_up_to();
                                self.names.insert(arms[1].names[0].clone(), Held::Int(at));
                                "invalid"
                            }
                        };
                        self.taken.insert(site.clone(), taken.to_string());
                    }
                    Command::Decide {
                        site,
                        operation,
                        arguments,
                        arms,
                        ..
                    } if operation == "$text_step" => {
                        assert_eq!(arguments[1].to_string(), "0");
                        let Held::Text(text) = self.value(&arguments[0]) else {
                            panic!("a step over what is no text")
                        };
                        let taken = match text.chars().next() {
                            Some(scalar) => {
                                let [value, next] = arms[0].names.as_slice() else {
                                    panic!("found has two names")
                                };
                                self.names.insert(value.clone(), Held::Int(scalar as usize));
                                self.names
                                    .insert(next.clone(), Held::Int(scalar.len_utf8()));
                                "found"
                            }
                            None => "finished",
                        };
                        self.taken.insert(site.clone(), taken.to_string());
                    }
                    Command::Impossible => panic!("`⊥` is reached: {:?}", self.taken),
                    other => panic!("no step writes the statement {other:?}"),
                }
            }
        }
    }

    /// The arm that a `⊥` under `selector` excludes.
    fn excluded(selector: &Selector) -> &'static str {
        match selector {
            Selector::Atom(_, alternative) => match alternative.as_str() {
                "invalid" => "no invalid",
                "found" => "no found",
                "finished" => "no finished",
                other => panic!("`⊥` on {other}"),
            },
            Selector::And(_, last) => excluded(last),
            other => panic!("no step writes the selector {other:?}"),
        }
    }

    fn started<'a>(rng: &'a mut Rng, parameter: &str, ty: &Type) -> Generator<'a> {
        let mut generator = data_generator(rng, true, true, true);
        generator.scopes.push(Scope {
            sites: Vec::new(),
            live: vec![Path {
                atoms: Vec::new(),
                env: Env::new(),
            }],
            statements: Vec::new(),
            looping: None,
            work: None,
            outer_atoms: Vec::new(),
        });
        let slot = generator.slot(ty, false, Know::Sized(Range::new(0, POS)));
        generator.bind_name(&[0], parameter, &slot);
        generator
    }

    /// The statements of the step as a control `sample(parameter)`: every
    /// history that the generator goes on with ends in an alternative of
    /// its own, `e0`, `e1` and so on, with every name that the step bound
    /// there. The program, and for each input the alternative and the
    /// payload that following the statements by hand gives.
    fn sampled(
        generator: &Generator<'_>,
        parameter: (&str, &Type),
        inputs: &[Held],
    ) -> (String, Vec<Followed>) {
        let scope = generator.scope();
        let statements: Vec<Statement> = scope.statements.clone();
        let mut body = statements.clone();
        let mut contract = Vec::new();
        let mut ends = Vec::new();
        for (which, path) in scope.live.iter().enumerate() {
            let mut selector = Selector::Top;
            let mut atoms = Vec::new();
            for &(site, alternative) in &path.atoms {
                let info = &scope.sites[site];
                let atom = (info.name.clone(), info.alternatives[alternative].clone());
                selector = and_selector(&selector, Selector::Atom(atom.0.clone(), atom.1.clone()));
                atoms.push(atom);
            }
            let mut fields = Vec::new();
            let mut payload = Vec::new();
            let mut shown = Vec::new();
            for (held, slot) in &path.env {
                if held == parameter.0 {
                    continue;
                }
                let (ty, expr) = match &slot.ty {
                    Type::Int(_) => (slot.ty.clone(), name(held)),
                    Type::Ref(_, inner) => ((**inner).clone(), Expr::Clone(Box::new(name(held)))),
                    other => (other.clone(), Expr::Clone(Box::new(name(held)))),
                };
                fields.push(Parameter {
                    name: format!("f{}", fields.len()),
                    ty,
                    origins: Vec::new(),
                });
                payload.push(expr);
                shown.push(held.clone());
            }
            let alternative = format!("e{which}");
            contract.push(Alternative {
                name: alternative.clone(),
                fields,
                condition: None,
            });
            body.push(Statement {
                selector,
                command: Command::Exit {
                    alternative: alternative.clone(),
                    payload,
                },
                line: 1,
            });
            ends.push((alternative, atoms, shown, which));
        }
        let control = Control {
            name: "sample".to_string(),
            public: false,
            external: false,
            is_async: false,
            contingent: false,
            faults: false,
            parameters: vec![Parameter {
                name: parameter.0.to_string(),
                ty: parameter.1.clone(),
                origins: Vec::new(),
            }],
            precondition: None,
            contract,
            uses: Vec::new(),
            body,
            line: 1,
        };
        let mut source = Program {
            declarations: vec![Declaration::Control(control)],
        }
        .print();
        let mut followed = Vec::new();
        for input in inputs {
            let mut run = Followed::default();
            run.names.insert(parameter.0.to_string(), input.clone());
            run.follow(&statements);
            let mut reached = ends.iter().filter(|(_, atoms, _, _)| {
                atoms
                    .iter()
                    .all(|(site, alternative)| run.taken.get(site) == Some(alternative))
            });
            let (alternative, _, shown, which) = reached.next().expect("a history for the run");
            assert!(reached.next().is_none(), "two histories for one run");
            // What the generator knows of a name on that history holds of
            // what following the statements gives it.
            for (held, slot) in &scope.live[*which].env {
                let (known, given) = match (&slot.know, run.names.get(held)) {
                    (Know::Sized(length), Some(value @ (Held::Bytes(_) | Held::Text(_)))) => {
                        (*length, value.bytes().len())
                    }
                    (Know::Int(known), Some(Held::Int(value))) => (known.flow, *value),
                    _ => continue,
                };
                assert!(
                    known.lo <= given as i128 && given as i128 <= known.hi,
                    "`{held}` is known within {}..={} and is {given}\n{source}",
                    known.lo,
                    known.hi
                );
            }
            let payload: Vec<String> = shown.iter().map(|held| run.names[held].shown()).collect();
            source.push_str(&format!(
                "//! run sample({}) => done {alternative} {{{}}}\n",
                input.shown(),
                payload.join(", ")
            ));
            followed.push(run);
        }
        (source, followed)
    }

    fn accepted_and_as_followed(source: &str, runs: usize) {
        let program = crate::load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
        check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
        let run = script::check(source);
        assert!(run.failures.is_empty(), "{:?}\n{source}", run.failures);
        assert_eq!((run.runs, run.compared), (runs, runs), "{source}");
    }

    /// The step that reads bytes as text, on a parameter `xs : [u8]` of
    /// which nothing is known, or on a fresh vector: each drawn step, as a
    /// program, is accepted by the checker and gives, for bytes that are
    /// text and for bytes that are not, the alternative and the values that
    /// `String::from_utf8` and the scalars of Rust give. Every form that
    /// the step writes is among the 256 drawn.
    #[test]
    fn bytes_read_as_text_give_what_the_rust_library_gives() {
        let ty = bytes_type();
        let inputs = [
            Held::Bytes(Vec::new()),
            Held::Bytes(vec![104, 105]),
            Held::Bytes(vec![0xf0, 0x9f, 0xa6, 0x8a, 0x61]),
            Held::Bytes(vec![0x61, 0xc3]),
            Held::Bytes(vec![0xed, 0xa0, 0x80]),
        ];
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for seed in 1..=256 {
            let mut rng = Rng::new(seed);
            let mut generator = started(&mut rng, "xs", &ty);
            assert!(generator.read_as_text(&Selector::Top, &[0]));
            let (source, followed) = sampled(&generator, ("xs", &ty), &inputs);
            accepted_and_as_followed(&source, inputs.len());
            let statements = &generator.scope().statements;
            let fresh = matches!(statements[0].command, Command::Bind { .. });
            let decided = &statements[usize::from(fresh)];
            let Command::Decide {
                operation,
                arguments,
                arms,
                ..
            } = &decided.command
            else {
                panic!("expected the decision, got {:?}", decided.command)
            };
            assert_eq!(operation, "as_text");
            assert_eq!(
                arguments[0].to_string(),
                if fresh { "&v1" } else { "&xs" },
                "the operand is a shared borrow of the bytes"
            );
            let at = &arms[1].names[0];
            let mut forms = vec![if fresh { "fresh" } else { "lent" }];
            for statement in statements {
                forms.push(match &statement.command {
                    Command::Bind { value, .. } => match value {
                        Expr::Index(_, index) => {
                            // The byte that ends the well-formed prefix.
                            assert_eq!(index.to_string(), *at);
                            "byte at the prefix"
                        }
                        Expr::Len(_) => "measure",
                        Expr::Clone(_) => "clone",
                        Expr::Borrow(..) => "bytes again",
                        _ => continue,
                    },
                    Command::Decide { operation, .. } if operation == "$text_step" => "step",
                    Command::Impossible => excluded(&statement.selector),
                    _ => continue,
                });
            }
            for run in &followed {
                for alternative in run.taken.values() {
                    forms.push(match (alternative.as_str(), fresh) {
                        ("text", true) => "text of fresh bytes",
                        ("invalid", true) => "fresh bytes invalid",
                        ("text", false) => "text",
                        ("invalid", false) => "invalid",
                        ("found", _) => "found",
                        _ => "finished",
                    });
                }
            }
            // A scalar of the table at the head of a fresh vector: no row
            // of `ILL_FORMED`, and no two of them joined, begin with one.
            let head = followed[0].names.get("v1").map(Held::bytes);
            if fresh && head.is_some_and(|head| WELL_FORMED.iter().any(|row| head.starts_with(row)))
            {
                forms.push("fresh bytes that begin with a scalar");
            }
            for form in forms {
                *seen.entry(form).or_default() += 1;
            }
        }
        for form in [
            "fresh",
            "lent",
            "byte at the prefix",
            "measure",
            "clone",
            "bytes again",
            "step",
            "no invalid",
            "no found",
            "no finished",
            "text of fresh bytes",
            "fresh bytes that begin with a scalar",
            "fresh bytes invalid",
            "text",
            "invalid",
            "found",
            "finished",
        ] {
            assert!(
                seen.get(form).is_some_and(|&count| count >= 2),
                "{form}: {seen:?}"
            );
        }
    }

    /// The step that binds a byte view, on a parameter `s : string` of
    /// which nothing is known, or on a fresh literal: each drawn step, as a
    /// program, is accepted by the checker and gives the bytes that
    /// `str::as_bytes` gives, the byte at a literal index of a fresh
    /// literal, and `text` where the view is read back.
    #[test]
    fn a_byte_view_gives_the_bytes_of_its_text() {
        let inputs = [
            Held::Text(String::new()),
            Held::Text("a".to_string()),
            Held::Text("né🦊".to_string()),
        ];
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for seed in 1..=96 {
            let mut rng = Rng::new(seed);
            let mut generator = started(&mut rng, "s", &Type::String);
            assert!(generator.bind_bytes(&Selector::Top, &[0]));
            let (source, followed) = sampled(&generator, ("s", &Type::String), &inputs);
            accepted_and_as_followed(&source, inputs.len());
            let statements = &generator.scope().statements;
            let fresh = matches!(
                statements[0].command,
                Command::Bind {
                    value: Expr::String(_),
                    ..
                }
            );
            *seen
                .entry(if fresh { "fresh" } else { "lent" })
                .or_default() += 1;
            let view = &statements[usize::from(fresh)];
            let Command::Bind {
                ty: Some(Type::Ref(BorrowMode::Shared, viewed)),
                value: Expr::Borrow(BorrowMode::Shared, place),
                ..
            } = &view.command
            else {
                panic!("expected a byte view, got {:?}", view.command)
            };
            assert_eq!(**viewed, bytes_type());
            assert!(matches!(&**place, Expr::Call(operation, _) if operation == "bytes"));
            for statement in statements {
                let form = match &statement.command {
                    Command::Bind {
                        value: Expr::Index(_, index),
                        ..
                    } if matches!(**index, Expr::Integer(_)) => "byte at a literal",
                    Command::Decide {
                        operation,
                        arguments,
                        ..
                    } if operation == "as_text" => match &arguments[0] {
                        Expr::Name(_) => "read back by name",
                        _ => "read back by a borrow",
                    },
                    Command::Impossible => excluded(&statement.selector),
                    _ => continue,
                };
                *seen.entry(form).or_default() += 1;
            }
            for run in &followed {
                assert!(
                    run.taken.values().all(|taken| taken != "invalid"),
                    "the bytes of a text are text\n{source}"
                );
            }
        }
        for form in [
            "fresh",
            "lent",
            "byte at a literal",
            "read back by name",
            "read back by a borrow",
            "no invalid",
        ] {
            assert!(
                seen.get(form).is_some_and(|&count| count >= 2),
                "{form}: {seen:?}"
            );
        }
    }

    /// A view of a text behind a borrow name holds the loans of that name
    /// and a shared loan on what is behind it, and knows the length known
    /// of the text.
    #[test]
    fn a_byte_view_of_a_borrowed_text_keeps_the_loans_of_the_borrow() {
        let mut views = 0;
        for seed in 1..=32 {
            let mut rng = Rng::new(seed);
            let ty = Type::Ref(BorrowMode::Exclusive, Box::new(Type::String));
            let mut generator = started(&mut rng, "xs", &ty);
            let mut parent = generator.slot(&ty, false, Know::Sized(Range::new(2, 7)));
            let inherited = Loan {
                root: "v".to_string(),
                path: Vec::new(),
                mode: BorrowMode::Exclusive,
            };
            parent.loans.push(inherited.clone());
            generator.bind_name(&[0], "xs", &parent);
            assert!(generator.bind_bytes(&Selector::Top, &[0]));
            let scope = generator.scope();
            let Command::Bind {
                name: view,
                value: Expr::Borrow(BorrowMode::Shared, place),
                ..
            } = &scope.statements[0].command
            else {
                // A fresh literal was drawn.
                continue;
            };
            assert_eq!(place.to_string(), "bytes(xs)");
            let bound = &scope.live[0].env[view];
            assert!(matches!(bound.know, Know::Sized(length) if (length.lo, length.hi) == (2, 7)));
            assert_eq!(
                bound.loans,
                [
                    inherited,
                    Loan {
                        root: "xs".to_string(),
                        path: Vec::new(),
                        mode: BorrowMode::Shared
                    }
                ]
            );
            views += 1;
        }
        assert!(views >= 8, "{views} views of the borrowed text");
    }

    /// Bytes behind an exclusive borrow name are read through a shared
    /// borrow of them. The name itself is no operand: a slot of the type
    /// `&[u8]` takes `&p` or a name of that type ([C1]). The text holds a
    /// shared loan on the name, and the checker accepts the step.
    #[test]
    fn bytes_behind_an_exclusive_borrow_are_read_through_a_shared_borrow() {
        let mut read = 0;
        for seed in 1..=48 {
            let mut rng = Rng::new(seed);
            let ty = Type::Ref(BorrowMode::Exclusive, Box::new(bytes_type()));
            let mut generator = started(&mut rng, "xs", &ty);
            assert!(generator.read_as_text(&Selector::Top, &[0]));
            let (source, _) = sampled(&generator, ("xs", &ty), &[]);
            accepted_and_as_followed(&source, 0);
            let scope = generator.scope();
            let Command::Decide {
                arguments, arms, ..
            } = &scope.statements[0].command
            else {
                // A fresh vector was drawn.
                continue;
            };
            assert_eq!(arguments[0].to_string(), "&xs", "{source}");
            let text = &arms[0].names[0];
            let held = scope
                .live
                .iter()
                .find_map(|path| path.env.get(text))
                .expect("a history on which the bytes are text");
            assert_eq!(
                held.loans,
                [Loan {
                    root: "xs".to_string(),
                    path: Vec::new(),
                    mode: BorrowMode::Shared
                }]
            );
            read += 1;
        }
        assert!(read >= 8, "{read} steps on the borrowed bytes");
    }

    /// The text that `as_text` gives holds the loans of its operand ([L4]):
    /// those of a borrow name given as it is, and a shared loan on the name
    /// besides where the operand borrows through it. The bytes taken of the
    /// text again hold the loans of the text and a shared loan on it. Both
    /// know the length known of the bytes.
    #[test]
    fn the_text_read_from_borrowed_bytes_keeps_the_loans_of_its_operand() {
        let (mut by_name, mut by_borrow, mut again) = (0, 0, 0);
        for seed in 1..=96 {
            let mut rng = Rng::new(seed);
            let ty = Type::Ref(BorrowMode::Shared, Box::new(bytes_type()));
            let mut generator = started(&mut rng, "xs", &ty);
            let mut parent = generator.slot(&ty, false, Know::Sized(Range::new(2, 7)));
            let inherited = Loan {
                root: "v".to_string(),
                path: Vec::new(),
                mode: BorrowMode::Shared,
            };
            parent.loans.push(inherited.clone());
            generator.bind_name(&[0], "xs", &parent);
            assert!(generator.read_as_text(&Selector::Top, &[0]));
            let scope = generator.scope();
            let Command::Decide {
                arguments, arms, ..
            } = &scope.statements[0].command
            else {
                // A fresh vector was drawn.
                continue;
            };
            let through = Loan {
                root: "xs".to_string(),
                path: Vec::new(),
                mode: BorrowMode::Shared,
            };
            let expected = match arguments[0].to_string().as_str() {
                "xs" => {
                    by_name += 1;
                    vec![inherited]
                }
                "&xs" => {
                    by_borrow += 1;
                    vec![inherited, through]
                }
                other => panic!("the operand {other}"),
            };
            let text = &arms[0].names[0];
            let read = scope
                .live
                .iter()
                .find(|path| path.env.contains_key(text))
                .expect("a history on which the bytes are text");
            let held = &read.env[text];
            assert_eq!(held.loans, expected);
            assert!(matches!(held.know, Know::Sized(length) if (length.lo, length.hi) == (2, 7)));
            for (taken, slot) in &read.env {
                if taken == "xs" || slot.ty != ty {
                    continue;
                }
                let mut expected = expected.clone();
                expected.push(Loan {
                    root: text.clone(),
                    path: Vec::new(),
                    mode: BorrowMode::Shared,
                });
                assert_eq!(slot.loans, expected);
                assert!(
                    matches!(slot.know, Know::Sized(length) if (length.lo, length.hi) == (2, 7))
                );
                again += 1;
            }
        }
        assert!(
            by_name >= 8 && by_borrow >= 8 && again >= 2,
            "{by_name} by name, {by_borrow} by a borrow, {again} taken again"
        );
    }
}
