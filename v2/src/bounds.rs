//! How far a number can be from what it was, where several histories give
//! it a value ([I1], [N5]).
//!
//! Each history gives such a name a value of its own. Where the values are
//! one sum but for a constant, the least and the greatest constant bound
//! the name on all of them: a count to which ten conditions may each add
//! one is at most ten more than it was. Without this the search has to
//! find that out for every combination of the histories that met.

use crate::bdd::{self, Formula};
use crate::facts::Solver;
use crate::int::Int;
use crate::reads::prove_without_model;
use crate::terms::{AtomTerm, LinearTerm, SortTag, TermId};
use crate::typed::IntType;
use std::collections::HashMap;

/// A number is `base` and something between `low` and `high`, where there
/// is such a constant. The constant of `base` is zero.
#[derive(Clone, Debug, Default)]
struct Near {
    base: LinearTerm,
    low: Option<Int>,
    high: Option<Int>,
}

impl Near {
    fn constant(value: &Int) -> Near {
        Near {
            base: LinearTerm::default(),
            low: Some(value.clone()),
            high: Some(value.clone()),
        }
    }

    fn plus(self, other: Near, times: &Int) -> Near {
        let (low, high) = if times.is_negative() {
            (other.high, other.low)
        } else {
            (other.low, other.high)
        };
        let sum = |end: Option<Int>, add: Option<Int>| Some(end?.plus(&add?.times(times)));
        Near {
            base: self.base.add(&other.base.scale(times)),
            low: sum(self.low, low),
            high: sum(self.high, high),
        }
    }

    /// Between the ends of either, for one base.
    fn or(self, other: Near) -> Near {
        Near {
            low: self.low.zip(other.low).map(|(a, b)| a.min(b)),
            high: self.high.zip(other.high).map(|(a, b)| a.max(b)),
            base: self.base,
        }
    }
}

/// What is known of the numbers of this body.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bounds {
    near: HashMap<TermId, Near>,
    /// The fact that bounds a term with several values, by its position.
    stated: HashMap<TermId, usize>,
}

impl Solver {
    /// The number `id` is each of `values` on the histories beside it, and
    /// has several of them. States how far it can be from what the values
    /// have in common, where its type does not say as much.
    ///
    /// A term with one value is as near to other terms as the value is, and
    /// the search needs no fact to find that.
    pub(crate) fn bound(&mut self, id: TermId, values: &[(Formula, LinearTerm)]) {
        let is_length = matches!(self.terms[id], AtomTerm::Len(_));
        if !is_length && self.term_sorts.get(&id) != Some(&SortTag::Int) {
            return;
        }
        let mut near: Vec<Near> = values.iter().map(|(_, value)| self.near(value)).collect();
        if near.iter().any(|value| value.base != near[0].base) {
            near = near.into_iter().map(|value| self.between(value)).collect();
        }
        let Some(mut near) = near.into_iter().reduce(Near::or) else {
            return;
        };
        // An end that the type has too is not worth a fact.
        let of_type = if near.base.coeffs.is_empty() {
            self.range_of_type(id)
        } else {
            Near::default()
        };
        let low = near
            .low
            .filter(|low| of_type.low.as_ref().is_none_or(|ty| low > ty));
        let high = near
            .high
            .filter(|high| of_type.high.as_ref().is_none_or(|ty| high < ty));
        if low.is_none() && high.is_none() {
            return;
        }
        near.low = low.clone().or(of_type.low);
        near.high = high.clone().or(of_type.high);
        let base = near.base.clone();
        self.bounds.near.insert(id, near);
        if values.len() < 2 {
            return;
        }
        let own = LinearTerm::var(id);
        let mut says = bdd::TRUE;
        if let Some(low) = low {
            says = self.le(&base.add(&LinearTerm::constant(low)), &own);
        }
        if let Some(high) = high {
            let below = self.le(&own, &base.add(&LinearTerm::constant(high)));
            says = self.bdd.and(says, below);
        }
        let mut histories = bdd::FALSE;
        for (there, _) in values {
            histories = self.bdd.or(histories, *there);
        }
        self.bounds.stated.insert(id, self.facts.len());
        self.add_fact(histories, says);
    }

    /// The position of the fact that bounds a term.
    pub(crate) fn bound_of(&self, id: TermId) -> Option<usize> {
        self.bounds.stated.get(&id).copied()
    }

    /// Proves each bound that was stated from the other facts of the body and
    /// the bounds before it, with a certificate that the kernel validates,
    /// and says how many there were.
    pub(crate) fn prove_bounds(&self) -> Result<usize, String> {
        let mut stated: Vec<(usize, TermId)> = self
            .bounds
            .stated
            .iter()
            .map(|(&id, &at)| (at, id))
            .collect();
        stated.sort_unstable();
        let mut solver = self.clone();
        solver.bounds = Bounds::default();
        solver.lemmas.clear();
        for &(at, _) in &stated {
            solver.facts[at] = bdd::TRUE;
        }
        for &(at, id) in &stated {
            let fails = solver.bdd.not(self.facts[at]);
            prove_without_model(&mut solver, fails)
                .map_err(|error| format!("the bound of {id} = {:?} {error}", self.terms[id]))?;
            solver.facts[at] = self.facts[at];
            solver.bounds.stated.insert(id, at);
        }
        Ok(stated.len())
    }

    /// Without the bounds, for the proof of what must not rest on them.
    pub(crate) fn unbounded(&self) -> Solver {
        let mut solver = self.clone();
        for &at in self.bounds.stated.values() {
            solver.facts[at] = bdd::TRUE;
        }
        solver.bounds = Bounds::default();
        solver
    }

    fn near(&self, term: &LinearTerm) -> Near {
        let sum = Near::constant(&term.constant);
        term.coeffs.iter().fold(sum, |sum, (id, times)| {
            let itself = || Near {
                base: LinearTerm::var(*id),
                ..Near::constant(&Int::zero())
            };
            let known = self.bounds.near.get(id).cloned();
            let known = known.or_else(|| Some(Near::constant(&self.length_of_literal(*id)?)));
            sum.plus(known.unwrap_or_else(itself), times)
        })
    }

    /// The length of a literal is a constant ([A3]).
    fn length_of_literal(&self, id: TermId) -> Option<Int> {
        let AtomTerm::Len(of) = &self.terms[id] else {
            return None;
        };
        let length = match &self.terms[of.as_var()?] {
            AtomTerm::VecLit(_, elements) => elements.len(),
            AtomTerm::StrLit(text) => text.len(),
            AtomTerm::EmptyMap(_, _) => 0,
            _ => return None,
        };
        Some(Int::from_u64(length as u64))
    }

    /// The constants between which `near` is, by the types of what its base
    /// is made of.
    fn between(&self, near: Near) -> Near {
        let rest = Near {
            base: LinearTerm::default(),
            ..near
        };
        near.base.coeffs.iter().fold(rest, |sum, (id, times)| {
            sum.plus(self.range_of_type(*id), times)
        })
    }

    /// What [A1] and [A3] say of the term by itself. The greatest `usize`
    /// is no constant ([A2]).
    fn range_of_type(&self, id: TermId) -> Near {
        let ty = match &self.terms[id] {
            AtomTerm::Var {
                ty,
                is_value_term: true,
                ..
            } => *ty,
            AtomTerm::Field {
                int_ty,
                is_value_term: true,
                ..
            }
            | AtomTerm::Index {
                int_ty,
                is_value_term: true,
                ..
            } => *int_ty,
            AtomTerm::Len(_) => Some(IntType::Usize),
            _ => None,
        };
        let ends = ty.map(IntType::literal_bounds);
        Near {
            base: LinearTerm::default(),
            low: ends.as_ref().map(|(low, _)| low.clone()),
            high: ends
                .map(|(_, high)| high)
                .filter(|_| ty != Some(IntType::Usize)),
        }
    }
}

/// The proof of the bounds has to fail for a bound that is not so.
#[cfg(test)]
mod tests {
    use super::*;

    /// A body with one history atom and the name `a` of the type `u8`.
    fn body() -> (Solver, Formula, LinearTerm) {
        let mut solver = Solver::new(vec![("t".to_string(), "true".to_string())]);
        let there = solver.bdd.variable(0);
        let a = number(&mut solver, "a");
        (solver, there, a)
    }

    fn number(solver: &mut Solver, name: &str) -> LinearTerm {
        let id = solver.fresh_var(name.to_string(), Some(IntType::U8), true);
        solver.term_sorts.insert(id, SortTag::Int);
        LinearTerm::var(id)
    }

    /// The name `x` with its values, as the checker gives them.
    fn name(solver: &mut Solver, values: &[(Formula, LinearTerm)]) -> TermId {
        let x = number(solver, "x").as_var().unwrap();
        solver.name_stands_for(x, values.to_vec());
        for (histories, value) in values {
            solver.add_def_linear(*histories, x, value.clone());
        }
        x
    }

    fn plus(term: &LinearTerm, more: i128) -> LinearTerm {
        term.add(&LinearTerm::from_i128(more))
    }

    /// The fact that `x` is from `low` to `high`, on `histories`.
    fn between(
        solver: &mut Solver,
        histories: Formula,
        x: TermId,
        ends: [&LinearTerm; 2],
    ) -> Formula {
        let x = LinearTerm::var(x);
        let (low, high) = (solver.le(ends[0], &x), solver.le(&x, ends[1]));
        let both = solver.bdd.and(low, high);
        solver.bdd.implies(histories, both)
    }

    #[test]
    fn a_name_lies_between_its_least_and_its_greatest_value_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let x = name(&mut solver, &[(there, plus(&a, 2)), (fails, plus(&a, -3))]);
        let at = solver.bound_of(x).expect("a bound");
        let says = between(&mut solver, bdd::TRUE, x, [&plus(&a, -3), &plus(&a, 2)]);
        assert_eq!(solver.facts[at], says);
        // The next name goes through this one.
        let own = LinearTerm::var(x);
        let y = name(&mut solver, &[(there, plus(&own, 1)), (fails, own)]);
        let at = solver.bound_of(y).expect("a bound");
        let says = between(&mut solver, bdd::TRUE, y, [&plus(&a, -3), &plus(&a, 3)]);
        assert_eq!(solver.facts[at], says);
        assert_eq!(solver.prove_bounds(), Ok(2));
    }

    #[test]
    fn a_negative_factor_exchanges_the_ends_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let x = name(&mut solver, &[(there, plus(&a, 5)), (fails, a.clone())]);
        let less = LinearTerm::from_i128(100).sub(&LinearTerm::var(x));
        let y = name(
            &mut solver,
            &[(there, less.clone()), (fails, plus(&less, 1))],
        );
        let at = solver.bound_of(y).expect("a bound");
        let from = |constant| LinearTerm::from_i128(constant).sub(&a);
        let says = between(&mut solver, bdd::TRUE, y, [&from(95), &from(101)]);
        assert_eq!(solver.facts[at], says);
        assert_eq!(solver.prove_bounds(), Ok(2));
    }

    #[test]
    fn a_bound_speaks_of_the_histories_of_the_name_and_of_more_than_its_type_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let b = number(&mut solver, "b");
        // Two numbers of the type `u8` say no more than the type does.
        let x = name(&mut solver, &[(there, a.clone()), (fails, b)]);
        assert_eq!(solver.bound_of(x), None);
        // Nor does a name with one value need a fact.
        let y = name(&mut solver, &[(there, plus(&a, 1))]);
        assert_eq!(solver.bound_of(y), None);
        // With two constants the name is current where one of them is.
        let and_small = solver.le(&a, &LinearTerm::from_i128(9));
        let (one, two) = (
            solver.bdd.and(there, and_small),
            solver.bdd.minus(there, and_small),
        );
        let ends = [1, 2].map(LinearTerm::from_i128);
        let z = name(
            &mut solver,
            &[(one, ends[0].clone()), (two, ends[1].clone())],
        );
        let at = solver.bound_of(z).expect("a bound");
        let says = between(&mut solver, there, z, [&ends[0], &ends[1]]);
        assert_eq!(solver.facts[at], says);
        assert_eq!(solver.prove_bounds(), Ok(1));
    }

    #[test]
    fn a_bound_that_one_value_does_not_have_is_not_proved_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let x = name(&mut solver, &[(there, plus(&a, 1)), (fails, a.clone())]);
        let at = solver.bound_of(x).expect("a bound");
        solver.facts[at] = between(&mut solver, bdd::TRUE, x, [&a, &a]);
        let error = solver.prove_bounds().expect_err("a false bound");
        assert!(error.contains("is not so"), "{error}");
        // It holds on the histories of the other value.
        solver.facts[at] = between(&mut solver, fails, x, [&a, &a]);
        assert_eq!(solver.prove_bounds(), Ok(1));
    }
}
