//! The formulas by which a scope ends its names, shortened by their meaning.
//!
//! A name ends where it is available, `D(x) ∧ ¬M(x)` ([R4], [R5]). The layout
//! writes both parts as they arise, so a value that one arm made and moved
//! has `b ∧ ¬b` from there on. No run has such a history, and the code that
//! would test it, the bit it would read and the slot it would destroy are for
//! nothing: LLVM removes the test, but a frame of a task has kept its fields
//! by then.

use super::{BTreeMap, HashMap, Selector, SiteId};
use crate::bdd::{Bdd, FALSE, Formula, TRUE};

/// The nodes that the diagrams of one unit may take. The formulas of a unit
/// are small, and one that is not stays as the layout wrote it.
const NODES: usize = 1 << 18;

pub(super) struct Formulas {
    diagrams: Bdd,
    /// The variable of each atom, in the order of the sites.
    atoms: BTreeMap<(SiteId, usize), usize>,
    known: HashMap<Selector, Option<Selector>>,
}

fn bottom() -> Selector {
    Selector::Not(Box::new(Selector::Top))
}

fn negated(formula: Selector) -> Selector {
    match formula {
        Selector::Not(inner) => *inner,
        other => Selector::Not(Box::new(other)),
    }
}

fn atoms_of(formula: &Selector, atoms: &mut BTreeMap<(SiteId, usize), usize>) {
    match formula {
        Selector::Top => {}
        Selector::Atom(site, index) => {
            atoms.insert((*site, *index), 0);
        }
        Selector::Not(inner) => atoms_of(inner, atoms),
        Selector::And(left, right) | Selector::Or(left, right) => {
            atoms_of(left, atoms);
            atoms_of(right, atoms);
        }
    }
}

impl Formulas {
    /// For the formulas `all` of a unit.
    pub(super) fn of<'a>(all: impl Iterator<Item = &'a Selector>) -> Self {
        let mut atoms = BTreeMap::new();
        for formula in all {
            atoms_of(formula, &mut atoms);
        }
        for (variable, number) in atoms.values_mut().enumerate() {
            *number = variable;
        }
        Self {
            diagrams: Bdd::new(),
            atoms,
            known: HashMap::new(),
        }
    }

    /// A formula that holds on the same histories as `formula` and names no
    /// other atoms, or `None` where it holds on none. It is `⊤` where
    /// `formula` holds on every history.
    pub(super) fn shortened(&mut self, formula: &Selector) -> Option<Selector> {
        if let Some(known) = self.known.get(formula) {
            return known.clone();
        }
        let short = if self.diagrams.nodes_made() < NODES {
            let short = self.within(formula, TRUE);
            (short != bottom()).then_some(short)
        } else {
            Some(formula.clone())
        };
        self.known.insert(formula.clone(), short.clone());
        short
    }

    fn meaning(&mut self, formula: &Selector) -> Formula {
        match formula {
            Selector::Top => TRUE,
            Selector::Atom(site, index) => {
                let variable = self.atoms[&(*site, *index)];
                self.diagrams.variable(variable)
            }
            Selector::Not(inner) => {
                let inner = self.meaning(inner);
                self.diagrams.not(inner)
            }
            Selector::And(left, right) => {
                let left = self.meaning(left);
                let right = self.meaning(right);
                self.diagrams.and(left, right)
            }
            Selector::Or(left, right) => {
                let left = self.meaning(left);
                let right = self.meaning(right);
                self.diagrams.or(left, right)
            }
        }
    }

    /// A formula that agrees with `formula` on every history on which
    /// `given` holds.
    fn within(&mut self, formula: &Selector, given: Formula) -> Selector {
        let meaning = self.meaning(formula);
        let both = self.diagrams.and(given, meaning);
        if both == FALSE {
            return bottom();
        }
        if both == given {
            return Selector::Top;
        }
        match formula {
            Selector::Top | Selector::Atom(..) => formula.clone(),
            Selector::Not(inner) => negated(self.within(inner, given)),
            // Each part is asked only where the other one holds.
            Selector::And(left, right) => {
                let left = self.within(left, given);
                let on_left = self.meaning(&left);
                let on_left = self.diagrams.and(given, on_left);
                let right = self.within(right, on_left);
                let on_right = self.meaning(&right);
                let on_right = self.diagrams.and(given, on_right);
                match (self.within(&left, on_right), right) {
                    (Selector::Top, part) | (part, Selector::Top) => part,
                    (left, right) => Selector::And(Box::new(left), Box::new(right)),
                }
            }
            // And here only where the other one does not.
            Selector::Or(left, right) => {
                let left = self.within(left, given);
                let off_left = self.meaning(&left);
                let off_left = self.diagrams.minus(given, off_left);
                let right = self.within(right, off_left);
                let off_right = self.meaning(&right);
                let off_right = self.diagrams.minus(given, off_right);
                let left = self.within(&left, off_right);
                if left == bottom() {
                    right
                } else if right == bottom() {
                    left
                } else {
                    Selector::Or(Box::new(left), Box::new(right))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn atom(site: SiteId, index: usize) -> Selector {
        Selector::Atom(site, index)
    }

    fn and(left: Selector, right: Selector) -> Selector {
        Selector::And(Box::new(left), Box::new(right))
    }

    fn or(left: Selector, right: Selector) -> Selector {
        Selector::Or(Box::new(left), Box::new(right))
    }

    fn not(inner: Selector) -> Selector {
        Selector::Not(Box::new(inner))
    }

    fn holds(formula: &Selector, history: u32) -> bool {
        match formula {
            Selector::Top => true,
            Selector::Atom(site, index) => history >> (2 * site + index) & 1 == 1,
            Selector::Not(inner) => !holds(inner, history),
            Selector::And(left, right) => holds(left, history) && holds(right, history),
            Selector::Or(left, right) => holds(left, history) || holds(right, history),
        }
    }

    fn drawn(rng: &mut Rng, depth: usize) -> Selector {
        match rng.below(if depth == 0 { 9 } else { 24 }) {
            0 => Selector::Top,
            1..=8 => atom(rng.index(3), rng.index(2)),
            9..=13 => not(drawn(rng, depth - 1)),
            14..=18 => and(drawn(rng, depth - 1), drawn(rng, depth - 1)),
            _ => or(drawn(rng, depth - 1), drawn(rng, depth - 1)),
        }
    }

    fn size(formula: &Selector) -> usize {
        match formula {
            Selector::Top | Selector::Atom(..) => 1,
            Selector::Not(inner) => 1 + size(inner),
            Selector::And(left, right) | Selector::Or(left, right) => 1 + size(left) + size(right),
        }
    }

    fn shortened(formula: &Selector) -> Option<Selector> {
        Formulas::of(std::iter::once(formula)).shortened(formula)
    }

    #[test]
    fn a_value_that_its_arm_moved_is_available_on_no_history() {
        let made = atom(0, 1);
        assert_eq!(shortened(&and(made.clone(), not(made.clone()))), None);
        // Moved in the arm that made it, under a later choice or its other
        // side.
        let later = or(
            and(made.clone(), atom(1, 0)),
            and(made.clone(), not(atom(1, 0))),
        );
        assert_eq!(shortened(&and(made, not(later))), None);
    }

    #[test]
    fn a_part_that_the_other_part_decides_is_not_asked() {
        // The value that arm 1 of site 0 made and that arm 0 of site 1 moved.
        let made = atom(0, 1);
        let moved = and(atom(1, 0), made.clone());
        assert_eq!(
            shortened(&and(made.clone(), not(moved))),
            Some(and(made.clone(), not(atom(1, 0))))
        );
        assert_eq!(
            shortened(&or(made.clone(), not(made.clone()))),
            Some(Selector::Top)
        );
        assert_eq!(
            shortened(&and(or(made.clone(), atom(1, 0)), made.clone())),
            Some(made)
        );
    }

    #[test]
    fn a_shortened_formula_holds_on_the_same_histories() {
        let mut rng = Rng::new(640);
        let (mut never, mut always, mut shorter) = (0, 0, 0);
        for _ in 0..4_000 {
            let formula = drawn(&mut rng, 5);
            let short = shortened(&formula);
            let expected: Vec<bool> = (0..64).map(|history| holds(&formula, history)).collect();
            match &short {
                None => {
                    assert!(!expected.contains(&true), "{formula:?}");
                    never += 1;
                }
                Some(short) => {
                    let got: Vec<bool> = (0..64).map(|history| holds(short, history)).collect();
                    assert_eq!(got, expected, "{formula:?} shortened to {short:?}");
                    assert!(expected.contains(&true), "{formula:?} holds on no history");
                    assert_eq!(
                        *short == Selector::Top,
                        !expected.contains(&false),
                        "{formula:?}"
                    );
                    assert!(
                        size(short) <= size(&formula),
                        "{formula:?} grew to {short:?}"
                    );
                    let (mut before, mut after) = (BTreeMap::new(), BTreeMap::new());
                    atoms_of(&formula, &mut before);
                    atoms_of(short, &mut after);
                    assert!(after.keys().all(|atom| before.contains_key(atom)));
                    always += usize::from(*short == Selector::Top);
                    shorter += usize::from(size(short) < size(&formula));
                }
            }
        }
        // The draw reaches each of the three.
        assert!(
            never > 100 && always > 100 && shorter > 1_000,
            "{never} {always} {shorter}"
        );
    }
}
