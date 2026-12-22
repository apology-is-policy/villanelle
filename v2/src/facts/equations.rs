//! What the rows of a candidate say of the difference of two terms, or of
//! one term: its bounds, and through equations also the difference of terms
//! that no row has together. The search asks it for the rows that it does
//! not have, so that a premise about `x = z` leaves a candidate with `x = y`
//! and `y = z` no choice.

use crate::int::Int;
use crate::terms::{Row, TermId, TheoryAtomId};
use std::collections::{HashMap, HashSet, VecDeque};

/// A term, or the number 0.
type Node = Option<TermId>;

/// The least upper and the greatest lower bound of a difference, each with
/// the row that says it.
#[derive(Default)]
struct Bounds {
    upper: Option<(Int, TheoryAtomId)>,
    lower: Option<(Int, TheoryAtomId)>,
}

#[derive(Default)]
pub(super) struct Equations {
    bounds: HashMap<(Node, Node), Bounds>,
    /// The first term of the class of each term that has an equation, and
    /// how much more the term is.
    places: HashMap<Node, (Node, Int)>,
    /// The terms of a class, by its first term.
    classes: HashMap<Node, Vec<Node>>,
    /// The equations of each term, with the two rows of each.
    links: HashMap<Node, Vec<(Node, [TheoryAtomId; 2])>>,
}

/// The two sides of a row `left - right ≤ rhs`, where it has that form.
fn sides(row: &Row) -> Option<(Node, Node)> {
    let one = Int::from_u64(1);
    let mut terms = row.coeffs.iter();
    match (terms.next(), terms.next(), terms.next()) {
        (Some((left, by)), None, None) if *by == one => Some((Some(*left), None)),
        (Some((left, by)), Some((right, other)), None) if *by == one && *other == one.negate() => {
            Some((Some(*left), Some(*right)))
        }
        _ => None,
    }
}

impl Equations {
    /// Adds the row `atom`, or its negation.
    pub fn add(&mut self, atom: TheoryAtomId, row: &Row, holds: bool) {
        let Some(sides) = sides(row) else {
            return;
        };
        let bounds = self.bounds.entry(sides).or_default();
        if holds {
            if bounds.upper.as_ref().is_none_or(|(old, _)| row.rhs < *old) {
                bounds.upper = Some((row.rhs.clone(), atom));
            }
        } else {
            let least = row.rhs.plus(&Int::from_u64(1));
            if bounds.lower.as_ref().is_none_or(|(old, _)| least > *old) {
                bounds.lower = Some((least, atom));
            }
        }
        if let (Some((upper, by)), Some((lower, and))) = (&bounds.upper, &bounds.lower)
            && upper == lower
        {
            let (difference, rows) = (upper.clone(), [*by, *and]);
            self.link(sides, &difference, rows);
        }
    }

    fn place(&self, node: Node) -> (Node, Int) {
        let own = || (node, Int::zero());
        self.places.get(&node).cloned().unwrap_or_else(own)
    }

    /// `left` is `right` and `difference` more.
    fn link(&mut self, (left, right): (Node, Node), difference: &Int, rows: [TheoryAtomId; 2]) {
        let (first, more) = self.place(left);
        let (other, less) = self.place(right);
        if first == other {
            return;
        }
        let shift = less.plus(difference).minus(&more);
        let moved = self.classes.remove(&first).unwrap_or_else(|| vec![first]);
        for node in &moved {
            let (_, more) = self.place(*node);
            self.places.insert(*node, (other, more.plus(&shift)));
        }
        let class = self.classes.entry(other).or_insert_with(|| vec![other]);
        class.extend(moved);
        self.links.entry(left).or_default().push((right, rows));
        self.links.entry(right).or_default().push((left, rows));
    }

    /// Whether `row` holds, where the rows that were added say so, and the
    /// rows that say it.
    pub fn decide(&self, row: &Row) -> Option<(bool, Vec<TheoryAtomId>)> {
        let sides = sides(row)?;
        if let Some(bounds) = self.bounds.get(&sides) {
            if let Some((upper, atom)) = &bounds.upper
                && *upper <= row.rhs
            {
                return Some((true, vec![*atom]));
            }
            if let Some((lower, atom)) = &bounds.lower
                && *lower > row.rhs
            {
                return Some((false, vec![*atom]));
            }
        }
        let (first, more) = self.place(sides.0);
        let (other, less) = self.place(sides.1);
        (first == other).then(|| (more.minus(&less) <= row.rhs, self.between(sides)))
    }

    /// The rows of the equations that lead from one term to another of its
    /// class.
    fn between(&self, (left, right): (Node, Node)) -> Vec<TheoryAtomId> {
        let mut before: HashMap<Node, (Node, [TheoryAtomId; 2])> = HashMap::new();
        let mut seen = HashSet::from([left]);
        let mut next = VecDeque::from([left]);
        while let Some(node) = next.pop_front() {
            if node == right {
                break;
            }
            for (to, rows) in self.links.get(&node).into_iter().flatten() {
                if seen.insert(*to) {
                    before.insert(*to, (node, *rows));
                    next.push_back(*to);
                }
            }
        }
        let mut found = Vec::new();
        let mut at = right;
        while let Some((node, rows)) = before.get(&at) {
            found.extend(rows);
            at = *node;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terms::LinearTerm;

    /// `left - right ≤ rhs`, where 0 stands for no term.
    fn row(left: TermId, right: TermId, rhs: i128) -> Row {
        let term = |id| match id {
            0 => LinearTerm::from_i128(0),
            id => LinearTerm::var(id),
        };
        let bound = term(right).add(&LinearTerm::from_i128(rhs));
        Row::le(&term(left), &bound)
    }

    #[test]
    fn rows_decide_the_differences_that_they_imply() {
        let mut known = Equations::default();
        // 1 = 2 + 3, 2 = 4, 5 = 7.
        let rows = [
            (row(1, 2, 3), true),
            (row(1, 2, 2), false),
            (row(2, 4, 0), true),
            (row(2, 4, -1), false),
            (row(5, 0, 7), true),
            (row(5, 0, 6), false),
        ];
        for (atom, (row, holds)) in rows.iter().enumerate() {
            known.add(atom, row, *holds);
        }
        let sorted = |decided: Option<(bool, Vec<usize>)>| {
            decided.map(|(holds, mut rows)| {
                rows.sort_unstable();
                (holds, rows)
            })
        };
        let decide = |row: Row| sorted(known.decide(&row));
        assert_eq!(decide(row(1, 4, 3)), Some((true, vec![0, 1, 2, 3])));
        assert_eq!(decide(row(1, 4, 2)), Some((false, vec![0, 1, 2, 3])));
        // A bound of the same difference is reason enough.
        assert_eq!(decide(row(1, 2, 9)), Some((true, vec![0])));
        assert_eq!(decide(row(1, 2, 0)), Some((false, vec![1])));
        assert_eq!(decide(row(5, 0, 8)), Some((true, vec![4])));
        // Nothing links these.
        assert_eq!(decide(row(1, 5, 0)), None);
        assert_eq!(decide(row(3, 0, 0)), None);
    }

    #[test]
    fn terms_that_are_equal_to_one_number_are_equal() {
        let mut known = Equations::default();
        for (atom, term) in [(0, 1), (2, 2)] {
            known.add(atom, &row(term, 0, 4), true);
            known.add(atom + 1, &row(term, 0, 3), false);
        }
        let (holds, mut rows) = known.decide(&row(1, 2, 0)).expect("both are 4");
        rows.sort_unstable();
        assert_eq!((holds, rows), (true, vec![0, 1, 2, 3]));
        // A bound alone is no equation.
        let mut known = Equations::default();
        known.add(0, &row(1, 2, 0), true);
        known.add(1, &row(2, 3, 0), true);
        assert!(known.decide(&row(1, 3, 0)).is_none());
    }
}
