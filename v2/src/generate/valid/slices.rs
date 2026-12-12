//! The slices of phase 5 in generated programs (`vn2 fuzz --slice 5`):
//! `r : &[τ] := &p[a..b]`, a shared borrow of part of a vector ([E-Slice]).
//!
//! They are written in some programs of slice 5 only: `Generator.slices`
//! says which, and every choice of them comes from a random source of its
//! own, `Generator.cuts`. A program without slices draws nothing more from
//! the other sources, so it is the program it was before slices were
//! written, and so are the explanations of its mutants in
//! `tests/audit/slice5.txt`.
//!
//! A slice is made of a vector place that may be lent shared ([L3]) and
//! whose length is known to be at least `n`: its ends `a ≤ b ≤ n` are
//! literals, so the checker proves `0 ≤ a ≤ b ≤ len(p)` ([P5]) from the
//! length that it knows ([A3]). The name holds a shared loan on the
//! elements of the place, and the loans of a borrow name that the place is
//! behind ([L1]); what is known of it is its length, `b - a`. The steps of
//! slices 2 and 3 read it as any vector behind a shared borrow: its length,
//! an element at a guarded index, and an operand for a parameter of its
//! type.
//!
//! Vectors of floats seldom have a known length where a slice is drawn. In
//! one program in two of those with slices and floats
//! (`Generator.float_slices`, drawn from `float_cuts`), a step binds a
//! fresh vector of one to four floats, slices it, and where the slice is
//! not empty reads one of its elements at a literal index below its length.

use super::borrows::{Spot, Step};
use super::{BorrowMode, Command, Expr, Generator, Know, Range, Selector, Type, int, name};
use crate::typed::FloatType;

/// The largest end of a slice: its ends are drawn from `0..=MOST`, below
/// the length known.
const MOST: i128 = 4;

impl Generator<'_> {
    /// `r : &[τ] := &p[a..b]`.
    pub(super) fn bind_slice(&mut self, selector: &Selector, running: &[usize]) -> bool {
        self.bind_slice_of(selector, running, |_| true).is_some()
    }

    /// `v : [τ] := [e̅]` of one to four floats of one type, a slice of it,
    /// and where the slice is not empty a read of one of its elements at a
    /// literal index below its length, `x : τ := r[i]` ([P5] by [A3]). Every
    /// choice of the vector and of the index comes from `float_cuts`; the
    /// floats are drawn as any.
    pub(super) fn bind_float_slice(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let precision = if self.float_cuts.chance(2, 3) {
            FloatType::F64
        } else {
            FloatType::F32
        };
        let count = 1 + self.float_cuts.index(4);
        let env = self.running_env(running);
        let items = (0..count)
            .map(|_| self.gen_float(&env, precision, 1))
            .collect();
        let ty = Type::Vector(Box::new(Type::Float(precision)));
        let owner = self.fresh("v");
        self.push(
            selector,
            Command::Bind {
                mutable: false,
                name: owner.clone(),
                ty: Some(ty.clone()),
                value: Expr::Vector(items),
            },
        );
        let slot = self.slot(&ty, false, Know::Sized(Range::point(count as i128)));
        self.bind_name(running, &owner, &slot);
        let Some((slice, length)) = self.bind_slice_of(
            selector,
            running,
            |spot| matches!(&spot.expr, Expr::Name(name) if *name == owner),
        ) else {
            return false;
        };
        if length >= 1 {
            let index = self.float_cuts.index(length as usize);
            let read = self.fresh("v");
            let element = Type::Float(precision);
            self.push(
                selector,
                Command::Bind {
                    mutable: false,
                    name: read.clone(),
                    ty: Some(element.clone()),
                    value: Expr::Index(Box::new(name(&slice)), Box::new(int(index as i128))),
                },
            );
            let slot = self.slot(&element, false, Know::Opaque);
            self.bind_name(running, &read, &slot);
        }
        true
    }

    /// A slice of a place that `keep` admits, with the name bound and its
    /// length.
    fn bind_slice_of(
        &mut self,
        selector: &Selector,
        running: &[usize],
        keep: impl Fn(&Spot) -> bool,
    ) -> Option<(String, i128)> {
        let mut candidates: Vec<_> = self
            .lendable(running, BorrowMode::Shared)
            .into_iter()
            .filter(|spot| keep(spot))
            .filter_map(|spot| match (&spot.ty, &spot.know) {
                (Type::Vector(_), Know::Sized(length)) => Some((length.lo.clamp(0, MOST), spot)),
                _ => None,
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let (most, mut spot) = candidates.swap_remove(self.cuts.index(candidates.len()));
        let from = self.cuts.index(most as usize + 1) as i128;
        let to = from + self.cuts.index((most - from) as usize + 1) as i128;
        spot.expr = Expr::Slice(Box::new(spot.expr), Box::new(int(from)), Box::new(int(to)));
        spot.path.push(Step::Index);
        spot.know = Know::Sized(Range::new(to - from, to - from));
        let bound = self.bind_lent_spot(selector, running, BorrowMode::Shared, spot);
        Some((bound, to - from))
    }
}

#[cfg(test)]
mod tests {
    use super::super::borrows::Loan;
    use super::super::{Command, Env, IntType, Path, Scope, data_generator};
    use super::*;
    use crate::{check, rng::Rng, script};

    /// Isolate the draw on a borrowed vector. The generated statement must
    /// retain its parent's loan, and its values and exact length must agree
    /// with the corresponding Rust subslice, including empty ranges.
    #[test]
    fn drawing_a_slice_reborrows_the_source_and_keeps_its_values() {
        let mut ranges = std::collections::BTreeSet::new();
        for seed in 1..=64 {
            let mut rng = Rng::new(seed);
            let mut generator = data_generator(&mut rng, true, true, true);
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
            let vector = Type::Vector(Box::new(Type::Int(IntType::U8)));
            let ty = Type::Ref(BorrowMode::Exclusive, Box::new(vector));
            let mut parent = generator.slot(&ty, false, Know::Sized(Range::new(3, 5)));
            let inherited = Loan {
                root: "v".to_string(),
                path: Vec::new(),
                mode: BorrowMode::Exclusive,
            };
            parent.loans.push(inherited.clone());
            generator.bind_name(&[0], "xs", &parent);
            assert!(generator.bind_slice(&Selector::Top, &[0]));

            let scope = generator.scope();
            let Command::Bind {
                name,
                value: Expr::Borrow(BorrowMode::Shared, place),
                ..
            } = &scope.statements[0].command
            else {
                panic!("expected a shared borrow")
            };
            let Expr::Slice(base, from, to) = place.as_ref() else {
                panic!("expected a range")
            };
            assert!(matches!(base.as_ref(), Expr::Name(root) if root == "xs"));
            let literal = |bound: &Expr| match bound {
                Expr::Integer(n) => usize::try_from(n.to_i128().unwrap()).unwrap(),
                _ => panic!("expected a literal bound, got {bound}"),
            };
            let (from, to) = (literal(from), literal(to));
            assert!(
                from <= to && to <= 3,
                "{from}..{to} exceeds the known length"
            );
            let bound = &scope.live[0].env[name];
            let length = (to - from) as i128;
            assert!(matches!(bound.know, Know::Sized(r) if r.lo == length && r.hi == length));
            assert_eq!(
                bound.loans,
                [
                    inherited,
                    Loan {
                        root: "xs".to_string(),
                        path: vec![Step::Index],
                        mode: BorrowMode::Shared
                    }
                ]
            );
            if ranges.insert((from, to)) {
                let expected = &[10, 20, 30][from..to];
                let source = format!(
                    "control sample() ■ {{ got {{ values: [u8], n: usize }} }}
                     ⊤ ▷ ~v: [u8] := [10, 20, 30]
                     ⊤ ▷ xs: &~[u8] := &~v
                     ⊤ ▷ {name}: &[u8] := &{place}
                     ⊤ ▷ ■ got {{clone({name}), len({name})}}
//! run sample() => done got {{{expected:?}, {length}}}"
                );
                let program = crate::load(&source).expect("resolves");
                check::check(&program).unwrap_or_else(|e| panic!("{e}\n{source}"));
                let run = script::check(&source);
                assert!(run.failures.is_empty(), "{:?}\n{source}", run.failures);
                assert_eq!((run.runs, run.compared), (1, 1));
            }
        }
        // Every possible pair of ends in a three-element vector.
        assert_eq!(ranges.len(), 10, "{ranges:?}");
    }

    /// The step that slices a fresh vector of floats: the vector literal,
    /// a slice of it within its length, and where the slice is not empty an
    /// element read below the slice's length. Each drawn step, as a
    /// program, is accepted by the checker and gives the element and the
    /// length that the same Rust slice gives.
    #[test]
    fn a_fresh_float_vector_is_sliced_and_an_element_read_through_the_slice() {
        let (mut read, mut empty) = (0, 0);
        let mut precisions = std::collections::BTreeSet::new();
        for seed in 1..=64 {
            let mut rng = Rng::new(seed);
            let mut generator = data_generator(&mut rng, true, true, true);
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
            assert!(generator.bind_float_slice(&Selector::Top, &[0]));
            let statements: Vec<Command> = generator
                .scope()
                .statements
                .iter()
                .map(|statement| statement.command.clone())
                .collect();
            let Command::Bind {
                name: owner,
                ty: Some(Type::Vector(element)),
                value: Expr::Vector(items),
                ..
            } = &statements[0]
            else {
                panic!("expected a vector of floats, got {:?}", statements[0])
            };
            let Type::Float(precision) = element.as_ref() else {
                panic!("expected floats")
            };
            precisions.insert(precision.name());
            assert!((1..=4).contains(&items.len()));
            let Command::Bind {
                name: slice,
                value: Expr::Borrow(BorrowMode::Shared, place),
                ..
            } = &statements[1]
            else {
                panic!("expected a shared borrow")
            };
            let Expr::Slice(base, from, to) = place.as_ref() else {
                panic!("expected a range")
            };
            assert!(matches!(base.as_ref(), Expr::Name(root) if root == owner));
            let literal = |bound: &Expr| match bound {
                Expr::Integer(n) => usize::try_from(n.to_i128().unwrap()).unwrap(),
                _ => panic!("expected a literal, got {bound}"),
            };
            let (from, to) = (literal(from), literal(to));
            assert!(from <= to && to <= items.len(), "{from}..{to}");
            let ty = precision.name();
            let shown: Vec<String> = items.iter().map(ToString::to_string).collect();
            let mut source = format!(
                "control sample() ■ {{ got {{ n : usize }} │ element {{ n : usize, x : {ty} }} }}
⊤ ▷ {owner} : [{ty}] := [{}]
⊤ ▷ {slice} : &[{ty}] := &{place}
",
                shown.join(", ")
            );
            let expected = if from == to {
                assert_eq!(statements.len(), 2);
                empty += 1;
                source.push_str(&format!("⊤ ▷ ■ got {{len({slice})}}\n"));
                "done got {0}".to_string()
            } else {
                let Command::Bind {
                    name: element,
                    value: Expr::Index(through, index),
                    ..
                } = &statements[2]
                else {
                    panic!("expected an element read, got {:?}", statements[2])
                };
                assert!(matches!(through.as_ref(), Expr::Name(name) if name == slice));
                let index = literal(index);
                assert!(index < to - from);
                read += 1;
                source.push_str(&format!(
                    "⊤ ▷ {element} : {ty} := {slice}[{index}]\n⊤ ▷ ■ element {{len({slice}), {element}}}\n"
                ));
                // The element is the item at `from + index` of the vector,
                // evaluated alone.
                let item = &shown[from + index];
                let probe = format!(
                    "control probe() ■ {{ value {{ x : {ty} }} }}\n⊤ ▷ x : {ty} := {item}\n⊤ ▷ ■ value {{x}}\n"
                );
                let program = crate::load(&probe).expect("resolves");
                let ran = crate::oracle::run(
                    &program,
                    "probe",
                    Vec::new(),
                    &mut crate::host::Script::default(),
                    &crate::oracle::Config::default(),
                );
                let crate::oracle::End::Done { payload, .. } = ran.end else {
                    panic!("{}", ran.end)
                };
                format!("done element {{{}, {}}}", to - from, payload[0])
            };
            source.push_str(&format!("//! run sample() => {expected}\n"));
            let program = crate::load(&source).unwrap_or_else(|e| panic!("{e}\n{source}"));
            check::check(&program).unwrap_or_else(|e| panic!("{e}\n{source}"));
            let run = script::check(&source);
            assert!(run.failures.is_empty(), "{:?}\n{source}", run.failures);
            assert_eq!((run.runs, run.compared), (1, 1));
        }
        assert!(read >= 16 && empty >= 1, "{read} reads, {empty} empty");
        assert_eq!(precisions.len(), 2, "{precisions:?}");
    }
}
