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

use super::borrows::Step;
use super::{BorrowMode, Expr, Generator, Know, Range, Selector, Type, int};

/// The largest end of a slice: its ends are drawn from `0..=MOST`, below
/// the length known.
const MOST: i128 = 4;

impl Generator<'_> {
    /// `r : &[τ] := &p[a..b]`.
    pub(super) fn bind_slice(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let mut candidates: Vec<_> = self
            .lendable(running, BorrowMode::Shared)
            .into_iter()
            .filter_map(|spot| match (&spot.ty, &spot.know) {
                (Type::Vector(_), Know::Sized(length)) => Some((length.lo.clamp(0, MOST), spot)),
                _ => None,
            })
            .collect();
        if candidates.is_empty() {
            return false;
        }
        let (most, mut spot) = candidates.swap_remove(self.cuts.index(candidates.len()));
        let from = self.cuts.index(most as usize + 1) as i128;
        let to = from + self.cuts.index((most - from) as usize + 1) as i128;
        spot.expr = Expr::Slice(Box::new(spot.expr), Box::new(int(from)), Box::new(int(to)));
        spot.path.push(Step::Index);
        spot.know = Know::Sized(Range::new(to - from, to - from));
        self.bind_lent_spot(selector, running, BorrowMode::Shared, spot);
        true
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
}
