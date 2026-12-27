//! Reduced ordered binary decision diagrams (ROBDDs).
//!
//! History formulas (`[K1]` to `[K8]`) and the Boolean structure of fact-logic
//! queries (`docs/v2/facts.md`, section 7) are represented as interned nodes
//! in a [`Bdd`]. `FALSE` is `0` and `TRUE` is `1`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

pub type Formula = usize;

/// The hasher of the two tables: a rotation and a multiplication for each
/// word of a key. A key is a few small numbers, the tables are read for
/// every node that an operation meets, and the hasher of the standard
/// library, which is made to resist chosen keys, took most of that time.
/// A hasher decides where an entry lies and never what a table answers.
#[derive(Clone, Copy, Default)]
pub struct WordHasher(u64);

impl Hasher for WordHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }

    fn write_u8(&mut self, word: u8) {
        self.write_u64(u64::from(word));
    }

    fn write_usize(&mut self, word: usize) {
        self.write_u64(word as u64);
    }

    fn write_u64(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type Words = BuildHasherDefault<WordHasher>;

pub const FALSE: Formula = 0;
pub const TRUE: Formula = 1;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Node {
    pub var: usize,
    pub low: Formula,
    pub high: Formula,
}

/// The distance from a node to TRUE, ordered by the number of selected
/// history outcomes first and the number of tested variables second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PathLength {
    outcomes: usize,
    variables: usize,
}

#[derive(Clone, Debug)]
struct WitnessLengths {
    history_variables: usize,
    paths: Vec<PathLength>,
}

impl WitnessLengths {
    /// The low edge selects no outcome. The high edge selects one exactly
    /// when the variable is a history atom. FALSE stays unreachable.
    fn children(&self, node: Node) -> (PathLength, PathLength) {
        let low = self.paths[node.low];
        let mut high = self.paths[node.high];
        if node.var < self.history_variables && node.high != FALSE {
            high.outcomes += 1;
        }
        (low, high)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Bdd {
    nodes: Vec<Node>,
    unique: HashMap<Node, Formula, Words>,
    cache: HashMap<(u8, Formula, Formula), Formula, Words>,
    /// Distances to TRUE for diagrams that the search asks for witnesses.
    /// A proof kernel only applies Boolean operations and leaves this absent.
    witness_lengths: Option<WitnessLengths>,
}

impl Bdd {
    pub fn new() -> Bdd {
        Bdd::default()
    }

    pub(crate) fn with_witness_lengths(history_variables: usize) -> Self {
        Self {
            witness_lengths: Some(WitnessLengths {
                history_variables,
                paths: vec![
                    PathLength {
                        outcomes: usize::MAX,
                        variables: usize::MAX,
                    },
                    PathLength {
                        outcomes: 0,
                        variables: 0,
                    },
                ],
            }),
            ..Self::default()
        }
    }

    pub fn node(&self, formula: Formula) -> Node {
        if formula < 2 {
            Node {
                var: usize::MAX,
                low: formula,
                high: formula,
            }
        } else {
            self.nodes[formula - 2]
        }
    }

    fn make(&mut self, var: usize, low: Formula, high: Formula) -> Formula {
        if low == high {
            return low;
        }
        let node = Node { var, low, high };
        if let Some(existing) = self.unique.get(&node) {
            return *existing;
        }
        let id = self.nodes.len() + 2;
        if let Some(lengths) = &mut self.witness_lengths {
            // Every child is interned before its parent. Different children
            // cannot both be FALSE, so the shorter distance is finite.
            let (low, high) = lengths.children(node);
            let mut shortest = low.min(high);
            shortest.variables += 1;
            lengths.paths.push(shortest);
        }
        self.nodes.push(node);
        self.unique.insert(node, id);
        // A diagram that grows takes time and memory that no count of the
        // search shows; a check that has a time to end by asks here.
        if id.is_multiple_of(16_384) {
            crate::counts::keep_time();
        }
        id
    }

    pub fn variable(&mut self, var: usize) -> Formula {
        self.make(var, FALSE, TRUE)
    }

    pub fn literal(&mut self, var: usize, positive: bool) -> Formula {
        if positive {
            self.make(var, FALSE, TRUE)
        } else {
            self.make(var, TRUE, FALSE)
        }
    }

    fn apply<const BOUNDED: bool>(
        &mut self,
        op: u8,
        mut a: Formula,
        mut b: Formula,
        end: usize,
    ) -> Option<Formula> {
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        if op == 0 {
            if a == FALSE {
                return Some(FALSE);
            }
            if a == TRUE || a == b {
                return Some(b);
            }
        } else if op == 1 {
            if a == FALSE || a == b {
                return Some(b);
            }
            if a == TRUE {
                return Some(TRUE);
            }
        }
        if let Some(cached) = self.cache.get(&(op, a, b)) {
            return Some(*cached);
        }
        let na = self.node(a);
        let nb = self.node(b);
        let var = na.var.min(nb.var);
        let (al, ah) = if na.var == var {
            (na.low, na.high)
        } else {
            (a, a)
        };
        let (bl, bh) = if nb.var == var {
            (nb.low, nb.high)
        } else {
            (b, b)
        };
        let low = self.apply::<BOUNDED>(op, al, bl, end)?;
        let high = self.apply::<BOUNDED>(op, ah, bh, end)?;
        let result = self.make(var, low, high);
        self.cache.insert((op, a, b), result);
        if BOUNDED && self.nodes.len() >= end {
            return None;
        }
        Some(result)
    }

    /// How many nodes the diagram holds.
    pub fn nodes_made(&self) -> usize {
        self.nodes.len()
    }

    pub fn and(&mut self, a: Formula, b: Formula) -> Formula {
        self.apply::<false>(0, a, b, 0)
            .expect("unbounded conjunction")
    }

    /// Stop at the node that spends the last step. Only completed
    /// subdiagrams enter the cache, so an interrupted conjunction can be retried.
    pub(crate) fn and_with_budget(
        &mut self,
        a: Formula,
        b: Formula,
        budget: &mut u64,
    ) -> Option<Formula> {
        if *budget == 0 {
            return None;
        }
        let before = self.nodes.len();
        let end = before.saturating_add(usize::try_from(*budget).unwrap_or(usize::MAX));
        let both = self.apply::<true>(0, a, b, end);
        *budget -= (self.nodes.len() - before) as u64;
        both
    }

    pub fn or(&mut self, a: Formula, b: Formula) -> Formula {
        self.apply::<false>(1, a, b, 0)
            .expect("unbounded disjunction")
    }

    pub fn not(&mut self, a: Formula) -> Formula {
        if a < 2 {
            return 1 - a;
        }
        if let Some(cached) = self.cache.get(&(2, a, 0)) {
            return *cached;
        }
        let node = self.node(a);
        let low = self.not(node.low);
        let high = self.not(node.high);
        let result = self.make(node.var, low, high);
        self.cache.insert((2, a, 0), result);
        result
    }

    pub fn minus(&mut self, a: Formula, b: Formula) -> Formula {
        let not_b = self.not(b);
        self.and(a, not_b)
    }

    pub fn implies(&mut self, a: Formula, b: Formula) -> Formula {
        let not_a = self.not(a);
        self.or(not_a, b)
    }

    pub fn iff(&mut self, a: Formula, b: Formula) -> Formula {
        let ab = self.implies(a, b);
        let ba = self.implies(b, a);
        self.and(ab, ba)
    }

    /// `∃ v̄. f` for the variables `gone`: what `f` says of the others.
    /// The variables that a formula reads.
    pub(crate) fn support(&self, formula: Formula) -> BTreeSet<usize> {
        let mut names = BTreeSet::new();
        let mut seen = BTreeSet::from([FALSE, TRUE]);
        let mut pending = vec![formula];
        while let Some(next) = pending.pop() {
            if seen.insert(next) {
                let node = self.node(next);
                names.insert(node.var);
                pending.extend([node.low, node.high]);
            }
        }
        names
    }

    pub(crate) fn exists(&mut self, formula: Formula, gone: &BTreeSet<usize>) -> Formula {
        self.without(formula, gone, &mut HashMap::default())
    }

    fn without(
        &mut self,
        formula: Formula,
        gone: &BTreeSet<usize>,
        known: &mut HashMap<Formula, Formula, Words>,
    ) -> Formula {
        let node = self.node(formula);
        if gone.last().is_none_or(|last| node.var > *last) {
            return formula;
        }
        if let Some(known) = known.get(&formula) {
            return *known;
        }
        let low = self.without(node.low, gone, known);
        let high = self.without(node.high, gone, known);
        let result = if gone.contains(&node.var) {
            self.or(low, high)
        } else {
            self.make(node.var, low, high)
        };
        known.insert(formula, result);
        result
    }

    /// Returns a deterministic satisfying assignment for `formula`, preferring
    /// `false` on variables where the low branch can reach `TRUE` so that
    /// counterexample histories stay short ([M6]).
    pub fn witness(&self, formula: Formula) -> Option<BTreeMap<usize, bool>> {
        self.witness_by(formula, |node| node.low == FALSE)
    }

    /// A satisfying path that takes the value `like` gives a variable
    /// wherever both of its edges can reach TRUE.
    pub(crate) fn witness_like(
        &self,
        formula: Formula,
        like: impl Fn(usize) -> bool,
    ) -> Option<BTreeMap<usize, bool>> {
        self.witness_by(formula, |node| {
            node.low == FALSE || node.high != FALSE && like(node.var)
        })
    }

    /// A satisfying path with the fewest selected history outcomes, then
    /// the fewest variables. Equal lengths retain the ordinary low edge.
    pub(crate) fn shortest_witness(&self, formula: Formula) -> Option<BTreeMap<usize, bool>> {
        let lengths = self.witness_lengths.as_ref().expect("a search diagram");
        self.witness_by(formula, |node| {
            let (low, high) = lengths.children(node);
            high < low
        })
    }

    fn witness_by(
        &self,
        mut formula: Formula,
        prefer_high: impl Fn(Node) -> bool,
    ) -> Option<BTreeMap<usize, bool>> {
        if formula == FALSE {
            return None;
        }
        let mut out = BTreeMap::new();
        while formula >= 2 {
            let node = self.node(formula);
            let value = prefer_high(node);
            formula = if value { node.high } else { node.low };
            out.insert(node.var, value);
        }
        Some(out)
    }

    /// The value of `formula` where `value` gives that of a variable. Only
    /// the variables on one path are asked for.
    pub fn evaluate_with(
        &self,
        mut formula: Formula,
        mut value: impl FnMut(usize) -> bool,
    ) -> bool {
        while formula >= 2 {
            let node = self.node(formula);
            formula = if value(node.var) { node.high } else { node.low };
        }
        formula == TRUE
    }

    pub fn evaluate(&self, mut formula: Formula, assignment: &BTreeMap<usize, bool>) -> bool {
        while formula >= 2 {
            let node = self.node(formula);
            formula = if assignment.get(&node.var).copied().unwrap_or(false) {
                node.high
            } else {
                node.low
            };
        }
        formula == TRUE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Held to the definition on every assignment, for each set of variables.
    #[test]
    fn exists_holds_where_some_value_of_the_variables_does() {
        let mut diagram = Bdd::new();
        let [a, b, c, d] = [0, 1, 2, 3].map(|var| diagram.variable(var));
        let (left, right) = (diagram.iff(a, c), diagram.minus(b, d));
        let mixed = diagram.or(left, right);
        let narrow = diagram.and(left, right);
        for formula in [mixed, narrow, a, d, TRUE, FALSE] {
            for chosen in 0..16_usize {
                let gone = (0..4).filter(|var| chosen >> var & 1 == 1).collect();
                let result = diagram.exists(formula, &gone);
                for values in 0..16_usize {
                    let holds = |formula, bits: usize| {
                        diagram.evaluate_with(formula, |var| bits >> var & 1 == 1)
                    };
                    let expected = (0..16)
                        .filter(|other| (other ^ values) & !chosen == 0)
                        .any(|other| holds(formula, other));
                    assert_eq!(
                        holds(result, values),
                        expected,
                        "{formula} {chosen} {values}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_retry_minimizes_history_outcomes_before_the_number_of_literals() {
        let mut diagram = Bdd::with_witness_lengths(1);
        let history = diagram.variable(0);
        let a = diagram.variable(1);
        let b = diagram.variable(2);
        let c = diagram.variable(3);
        let both = diagram.and(b, c);

        // A shorter path selecting an outcome loses to leaving it unselected.
        let goal = diagram.or(history, both);
        assert_eq!(
            diagram.shortest_witness(goal),
            Some(BTreeMap::from([(0, false), (2, true), (3, true)]))
        );
        // With the same history the one-row model wins over following low.
        let goal = diagram.or(a, both);
        assert_eq!(
            diagram.shortest_witness(goal),
            Some(BTreeMap::from([(1, true)]))
        );
        // A tie retains low. TRUE has an empty witness and FALSE has none.
        let goal = diagram.iff(a, b);
        assert_eq!(
            diagram.shortest_witness(goal),
            Some(BTreeMap::from([(1, false), (2, false)]))
        );
        assert_eq!(diagram.shortest_witness(TRUE), Some(BTreeMap::new()));
        assert_eq!(diagram.shortest_witness(FALSE), None);
    }
}
