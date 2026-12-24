//! The formulas by which a scope ends its names, shortened by their meaning.
//!
//! A name ends where it is available, `D(x) ∧ ¬M(x)` ([R4], [R5]). The layout
//! writes both parts as they arise, so a value that one arm made and moved
//! has `b ∧ ¬b` from there on. No run has such a history, and the code that
//! would test it, the bit it would read and the slot it would destroy are for
//! nothing: LLVM removes the test, but a frame of a task has kept its fields
//! by then.

use super::{HashMap, Selector, SiteId};
use crate::bdd::{Bdd, FALSE, Formula, TRUE};

/// The nodes that the diagram of one formula may have. The formulas of a unit
/// are small. One that reaches the limit is shortened by its parts alone.
const NODES: u64 = 1 << 14;

/// The formulas of a unit that have been shortened, since the same one stands
/// at many statements.
#[derive(Default)]
pub(super) struct Formulas {
    known: HashMap<Selector, Option<Selector>>,
}

impl Formulas {
    /// A formula that holds on the same histories as `formula` and names no
    /// other atoms, or `None` where it holds on none. It is `⊤` where
    /// `formula` holds on every history. Past the limit of a diagram a
    /// formula of either kind may stay.
    pub(super) fn shortened(&mut self, formula: &Selector) -> Option<Selector> {
        if let Some(known) = self.known.get(formula) {
            return known.clone();
        }
        let short = Diagram::default().shortened(formula).unwrap_or_else(|| {
            let mut part = |part: &Selector| self.shortened(part).unwrap_or_else(bottom);
            match formula {
                Selector::Top | Selector::Atom(..) => formula.clone(),
                Selector::Not(inner) => negated(part(inner)),
                Selector::And(left, right) => both(part(left), part(right)),
                Selector::Or(left, right) => either(part(left), part(right)),
            }
        });
        let short = (short != bottom()).then_some(short);
        self.known.insert(formula.clone(), short.clone());
        short
    }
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

fn both(left: Selector, right: Selector) -> Selector {
    if left == Selector::Top || right == bottom() {
        right
    } else if right == Selector::Top || left == bottom() {
        left
    } else {
        Selector::And(Box::new(left), Box::new(right))
    }
}

fn either(left: Selector, right: Selector) -> Selector {
    if left == bottom() || right == Selector::Top {
        right
    } else if right == bottom() || left == Selector::Top {
        left
    } else {
        Selector::Or(Box::new(left), Box::new(right))
    }
}

/// A formula with the meaning of each of its parts.
struct Read<'a> {
    formula: &'a Selector,
    meaning: Formula,
    parts: Vec<Read<'a>>,
}

/// The diagram of one formula. An operation gives `None` once the diagram has
/// had [`NODES`] nodes.
struct Diagram {
    nodes: Bdd,
    left: u64,
    /// The variables, by the last atom that the formula names first. The
    /// choice that a `□` belongs to then stands beside it: with all of the one
    /// before all of the other, a diagram doubles with every pair. And what is
    /// added to a chain, `(… ∨ c) ∨ d`, stands above it and leaves its nodes
    /// as they are.
    atoms: HashMap<(SiteId, usize), usize>,
}

impl Default for Diagram {
    fn default() -> Self {
        Self {
            nodes: Bdd::new(),
            left: NODES,
            atoms: HashMap::new(),
        }
    }
}

impl Diagram {
    fn shortened(&mut self, formula: &Selector) -> Option<Selector> {
        self.name(formula);
        let read = self.read(formula)?;
        Some(self.within(&read, TRUE)?.0)
    }

    fn name(&mut self, formula: &Selector) {
        match formula {
            Selector::Top => {}
            Selector::Atom(site, index) => {
                let next = self.atoms.len();
                self.atoms.entry((*site, *index)).or_insert(next);
            }
            Selector::Not(inner) => self.name(inner),
            Selector::And(left, right) | Selector::Or(left, right) => {
                self.name(right);
                self.name(left);
            }
        }
    }

    fn and(&mut self, left: Formula, right: Formula) -> Option<Formula> {
        self.nodes.and_with_budget(left, right, &mut self.left)
    }

    fn read<'a>(&mut self, formula: &'a Selector) -> Option<Read<'a>> {
        let (meaning, parts) = match formula {
            Selector::Top => (TRUE, Vec::new()),
            Selector::Atom(site, index) => {
                let variable = self.atoms[&(*site, *index)];
                (self.nodes.variable(variable), Vec::new())
            }
            Selector::Not(inner) => {
                let inner = self.read(inner)?;
                (self.nodes.not(inner.meaning), vec![inner])
            }
            Selector::And(left, right) => {
                let (left, right) = (self.read(left)?, self.read(right)?);
                (self.and(left.meaning, right.meaning)?, vec![left, right])
            }
            Selector::Or(left, right) => {
                let (left, right) = (self.read(left)?, self.read(right)?);
                let off_left = self.nodes.not(left.meaning);
                let off_right = self.nodes.not(right.meaning);
                let off = self.and(off_left, off_right)?;
                (self.nodes.not(off), vec![left, right])
            }
        };
        Some(Read {
            formula,
            meaning,
            parts,
        })
    }

    /// A formula that agrees with that of `read` on every history on which
    /// `given` holds, and its own meaning.
    fn within(&mut self, read: &Read<'_>, given: Formula) -> Option<(Selector, Formula)> {
        let holds = self.and(given, read.meaning)?;
        if holds == FALSE {
            return Some((bottom(), FALSE));
        }
        if holds == given {
            return Some((Selector::Top, TRUE));
        }
        let [left, right] = read.parts.as_slice() else {
            return match read.parts.as_slice() {
                [inner] => {
                    let (inner, meaning) = self.within(inner, given)?;
                    Some((negated(inner), self.nodes.not(meaning)))
                }
                _ => Some((read.formula.clone(), read.meaning)),
            };
        };
        // A part of a conjunction is asked only where the other one holds,
        // and a part of a disjunction only where the other one does not.
        let conjunction = matches!(read.formula, Selector::And(..));
        let asked = |diagram: &mut Self, other: Formula| {
            let at = if conjunction {
                other
            } else {
                diagram.nodes.not(other)
            };
            diagram.and(given, at)
        };
        let (first, of_first) = self.within(left, given)?;
        let on_left = asked(self, left.meaning)?;
        let (second, of_second) = self.within(right, on_left)?;
        // The first part was shortened without the second one, which may
        // decide it. What decides is the second part as it is now: that one
        // may be shorter because the first one is asked. The first part is
        // not shortened again, which would double the work at each level of
        // a chain.
        let on_right = asked(self, of_second)?;
        let decided = self.and(on_right, of_first)?;
        let (first, of_first) = if decided == on_right {
            (Selector::Top, TRUE)
        } else if decided == FALSE {
            (bottom(), FALSE)
        } else {
            (first, of_first)
        };
        if conjunction {
            Some((both(first, second), self.and(of_first, of_second)?))
        } else {
            let off_first = self.nodes.not(of_first);
            let off_second = self.nodes.not(of_second);
            let off = self.and(off_first, off_second)?;
            Some((either(first, second), self.nodes.not(off)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use std::collections::BTreeSet;

    fn atoms_of(formula: &Selector, atoms: &mut BTreeSet<(SiteId, usize)>) {
        match formula {
            Selector::Top => {}
            Selector::Atom(site, index) => {
                atoms.insert((*site, *index));
            }
            Selector::Not(inner) => atoms_of(inner, atoms),
            Selector::And(left, right) | Selector::Or(left, right) => {
                atoms_of(left, atoms);
                atoms_of(right, atoms);
            }
        }
    }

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
        Formulas::default().shortened(formula)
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
                    let (mut before, mut after) = (BTreeSet::new(), BTreeSet::new());
                    atoms_of(&formula, &mut before);
                    atoms_of(short, &mut after);
                    assert!(after.is_subset(&before));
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

    /// Whether two formulas agree on histories drawn at random.
    fn agree(left: &Selector, right: &Selector, sites: usize) {
        fn holds(formula: &Selector, history: &[bool]) -> bool {
            match formula {
                Selector::Top => true,
                Selector::Atom(site, index) => history[2 * site + index],
                Selector::Not(inner) => !holds(inner, history),
                Selector::And(left, right) => holds(left, history) && holds(right, history),
                Selector::Or(left, right) => holds(left, history) || holds(right, history),
            }
        }
        let mut rng = Rng::new(30_208);
        let (mut on, mut off) = (0, 0);
        for round in 0..2_000_u64 {
            // From one atom in two hundred to three in ten.
            let history: Vec<bool> = (0..2 * sites)
                .map(|_| rng.chance(1 + round % 60, 200))
                .collect();
            let expected = holds(left, &history);
            assert_eq!(holds(right, &history), expected);
            *(if expected { &mut on } else { &mut off }) += 1;
        }
        assert!(on > 20 && off > 20, "{on} histories on, {off} off");
    }

    /// The name was moved at one of the `□` that end a loop, each under a
    /// choice of its own: `(□0 ∧ c0) ∨ (□1 ∧ c1) ∨ …`, a chain to the left.
    fn moved_at_leaves(leaves: usize) -> Selector {
        (0..leaves)
            .map(|leave| and(atom(leave, 1), atom(leave, 0)))
            .reduce(or)
            .unwrap()
    }

    #[test]
    fn a_long_chain_is_shortened_in_little_time() {
        // One more level must not double the work, nor one more pair the
        // diagram. A chain of 400 would need more time than there is.
        let chain = moved_at_leaves(400);
        let short = shortened(&chain).unwrap();
        assert_eq!(short, chain);
        agree(&chain, &short, 400);
        assert_eq!(shortened(&and(chain.clone(), not(chain))), None);
    }

    #[test]
    fn a_formula_past_the_limit_is_shortened_by_its_parts() {
        // The last part names all atoms of one kind before any of the other,
        // so the diagram doubles with each pair.
        let pairs = 40;
        let first = (0..pairs).map(|leave| atom(leave, 1)).reduce(or).unwrap();
        let whole = and(moved_at_leaves(pairs), first);
        assert!(Diagram::default().shortened(&whole).is_none());
        let spare = atom(0, 0);
        let formula = and(
            or(whole.clone(), and(spare.clone(), not(spare))),
            Selector::Top,
        );
        let short = shortened(&formula).unwrap();
        assert_eq!(short, whole, "the parts that are decided have gone");
        agree(&formula, &short, pairs);
    }
}
