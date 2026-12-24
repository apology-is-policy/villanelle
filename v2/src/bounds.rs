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
use crate::terms::{AtomTerm, Certificate, LinearTerm, SortTag, TermId};
use crate::typed::IntType;
use std::collections::{HashMap, HashSet, VecDeque};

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
    /// How near each number is to others, and the histories on which that
    /// follows from its values.
    near: HashMap<TermId, (Formula, Near)>,
    /// The premises that say it of the numbers with several values. The
    /// checker has them proved in this order before it states them.
    waiting: VecDeque<(TermId, Formula)>,
    /// The fact that bounds a number, by its position.
    stated: HashMap<TermId, usize>,
    /// The facts that say what the values of a term are, by their positions.
    given: HashMap<TermId, Vec<usize>>,
    /// The terms that the values of a number mention.
    mentions: HashMap<TermId, Vec<TermId>>,
}

impl Bounds {
    /// The fact at a position says what a value of `id` is.
    pub(crate) fn given_by(&mut self, id: TermId, fact: usize) {
        self.given.entry(id).or_default().push(fact);
    }

    /// The facts on which the bound of `id` rests: those that give its
    /// values, and of each term in them the bound, or the facts that give
    /// it where it has none.
    fn premises_of(&self, id: TermId) -> Vec<usize> {
        let mut open = vec![id];
        let mut seen = HashSet::from([id]);
        let mut premises = Vec::new();
        while let Some(term) = open.pop() {
            if let Some(stated) = self.stated.get(&term) {
                premises.push(*stated);
                continue;
            }
            premises.extend(self.given.get(&term).into_iter().flatten());
            let mentioned = self.mentions.get(&term).into_iter().flatten();
            open.extend(mentioned.filter(|term| seen.insert(**term)));
        }
        premises
    }
}

impl Solver {
    /// The number `id` is each of `values` on the histories beside it. Works
    /// out how far it can be from what the values have in common, where its
    /// type does not say as much.
    ///
    /// A term with one value is as near to other terms as the value is, and
    /// the search needs no fact to find that. For one with several values the
    /// checker states it, once it is proved ([`Solver::next_bound`]).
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
        let histories = self.follows_on(values);
        self.bounds.near.insert(id, (histories, near));
        let terms = values.iter().flat_map(|(_, value)| value.coeffs.keys());
        self.bounds.mentions.insert(id, terms.copied().collect());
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
        let premise = self.bdd.implies(histories, says);
        self.bounds.waiting.push_back((id, premise));
    }

    /// The histories on which a number is one of `values` and what is known
    /// of the names in that value holds. A name says nothing of the
    /// histories on which it is not current ([I1]).
    fn follows_on(&mut self, values: &[(Formula, LinearTerm)]) -> Formula {
        let mut histories = bdd::FALSE;
        for (there, value) in values {
            let mut follows = *there;
            for id in value.coeffs.keys() {
                if let Some((on, _)) = self.bounds.near.get(id) {
                    follows = self.bdd.and(follows, *on);
                }
            }
            histories = self.bdd.or(histories, follows);
        }
        histories
    }

    /// The next number with several values, and the premise that bounds it.
    pub(crate) fn next_bound(&mut self) -> Option<(TermId, Formula)> {
        self.bounds.waiting.pop_front()
    }

    /// A proof that `goal`, which says that `premise` does not hold, has no
    /// model. It uses the few facts that the bound rests on, since a body can
    /// have many others. The checker states the premise with
    /// [`Solver::state_bound`] once the kernel has validated the proof, so an
    /// error here can cost an answer and cannot change one.
    pub(crate) fn prove_bound(&mut self, id: TermId, goal: Formula) -> Option<Certificate> {
        let premises = self.bounds.premises_of(id);
        self.prove_from(goal, &premises)
    }

    pub(crate) fn state_bound(&mut self, id: TermId, premise: Formula) {
        self.bounds.stated.insert(id, self.facts.len());
        self.add_fact(bdd::TRUE, premise);
    }

    /// The position of the fact that bounds a term.
    pub(crate) fn bound_of(&self, id: TermId) -> Option<usize> {
        self.bounds.stated.get(&id).copied()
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
            let known = self.bounds.near.get(id).map(|(_, near)| near.clone());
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

/// The premise of a bound has to follow from the values of its number.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Decision;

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
    fn name(solver: &mut Solver, values: &[(Formula, LinearTerm)]) -> LinearTerm {
        let x = number(solver, "x");
        let id = x.as_var().unwrap();
        solver.name_stands_for(id, values.to_vec());
        for (histories, value) in values {
            solver.add_def_linear(*histories, id, value.clone());
        }
        x
    }

    fn plus(term: &LinearTerm, more: i128) -> LinearTerm {
        term.add(&LinearTerm::from_i128(more))
    }

    /// `x` is from the first end to the second, on `histories`.
    fn between(
        solver: &mut Solver,
        histories: Formula,
        x: &LinearTerm,
        ends: [&LinearTerm; 2],
    ) -> Formula {
        let (low, high) = (solver.le(ends[0], x), solver.le(x, ends[1]));
        let both = solver.bdd.and(low, high);
        solver.bdd.implies(histories, both)
    }

    fn follows(solver: &mut Solver, premise: Formula) -> bool {
        let goal = solver.bdd.not(premise);
        matches!(solver.decide(goal, &[], false), Decision::Proved(_))
    }

    /// The bound that waits is `premise`, and it follows. It is stated.
    fn bounded(solver: &mut Solver, x: &LinearTerm, premise: Formula) {
        let (id, waiting) = solver.next_bound().expect("a bound");
        assert_eq!((Some(id), waiting), (x.as_var(), premise));
        assert!(solver.next_bound().is_none());
        assert_eq!(solver.bound_of(id), None);
        let goal = solver.bdd.not(waiting);
        let proof = solver.prove_bound(id, goal).expect("it follows");
        crate::kernel::validate(&solver.query(goal), &proof).expect("a proof of the bound");
        solver.state_bound(id, waiting);
        let at = solver.bound_of(id).expect("it is stated");
        assert_eq!(solver.facts[at], waiting);
    }

    #[test]
    fn a_name_lies_between_its_least_and_its_greatest_value_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let x = name(&mut solver, &[(there, plus(&a, 2)), (fails, plus(&a, -3))]);
        let says = between(&mut solver, bdd::TRUE, &x, [&plus(&a, -3), &plus(&a, 2)]);
        bounded(&mut solver, &x, says);
        // Nothing nearer follows.
        for ends in [[-2, 2], [-3, 1]] {
            let ends = ends.map(|end| plus(&a, end));
            let nearer = between(&mut solver, bdd::TRUE, &x, [&ends[0], &ends[1]]);
            assert!(!follows(&mut solver, nearer));
        }
        // The next name goes through this one.
        let y = name(&mut solver, &[(there, plus(&x, 1)), (fails, x)]);
        let says = between(&mut solver, bdd::TRUE, &y, [&plus(&a, -3), &plus(&a, 3)]);
        bounded(&mut solver, &y, says);
    }

    #[test]
    fn a_negative_factor_exchanges_the_ends_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let x = name(&mut solver, &[(there, plus(&a, 5)), (fails, a.clone())]);
        let says = between(&mut solver, bdd::TRUE, &x, [&a, &plus(&a, 5)]);
        bounded(&mut solver, &x, says);
        let less = LinearTerm::from_i128(100).sub(&x);
        let y = name(
            &mut solver,
            &[(there, less.clone()), (fails, plus(&less, 1))],
        );
        let from = |constant| LinearTerm::from_i128(constant).sub(&a);
        let says = between(&mut solver, bdd::TRUE, &y, [&from(95), &from(101)]);
        bounded(&mut solver, &y, says);
    }

    #[test]
    fn a_type_that_says_as_much_and_a_single_value_need_no_fact_rc64() {
        let (mut solver, there, a) = body();
        let fails = solver.bdd.not(there);
        let b = number(&mut solver, "b");
        name(&mut solver, &[(there, a.clone()), (fails, b)]);
        name(&mut solver, &[(there, plus(&a, 1))]);
        assert!(solver.next_bound().is_none());
    }

    /// The name `x` has a value on `there` alone. A number that is `x` or 0 is
    /// bounded where `x` is current, and could be anything elsewhere.
    #[test]
    fn a_bound_speaks_of_the_histories_of_the_names_it_rests_on_rc64() {
        let (mut solver, there, a) = body();
        let small = solver.le(&a, &LinearTerm::from_i128(9));
        let large = solver.bdd.not(small);
        let x = name(&mut solver, &[(there, LinearTerm::from_i128(7))]);
        let y = name(
            &mut solver,
            &[(small, x), (large, LinearTerm::from_i128(0))],
        );
        let ends = [0, 7].map(LinearTerm::from_i128);
        let where_x_is = solver.bdd.or(there, large);
        let (id, waiting) = solver.next_bound().expect("a bound");
        assert_eq!(Some(id), y.as_var());
        let above = solver.le(&y, &ends[1]);
        assert_eq!(waiting, solver.bdd.implies(where_x_is, above));
        assert!(follows(&mut solver, waiting));
        let everywhere = between(&mut solver, bdd::TRUE, &y, [&ends[0], &ends[1]]);
        assert!(!follows(&mut solver, everywhere));
        // What does not follow gets no proof, so it is never stated.
        for (premise, proved) in [(waiting, true), (everywhere, false)] {
            let goal = solver.bdd.not(premise);
            assert_eq!(solver.prove_bound(id, goal).is_some(), proved);
        }
    }
}
