//! The fact logic (`docs/v2/facts.md`): linear integer arithmetic, equality,
//! uninterpreted symbols, axiom instantiation (`[A1]` to `[A9]`, `[I10]`),
//! the decision procedure (`[J1]` to `[J6]`) and counterexamples (`[M1]` to
//! `[M6]`).
//!
//! A [`Solver`] is two things. It is the store that the checker writes: the
//! terms, the rows, `Ω` and `Ψ`. And it is the search, which decides a query
//! and returns, for a yes, a [`Certificate`] that names what it used. The
//! kernel ([`crate::kernel`]) reads the store and trusts nothing of the
//! search: it makes the formula of every instance again, by its own
//! statement of the axioms.

mod completion;

use crate::bdd::{self, Bdd, Formula};
use crate::counts;
use crate::int::Int;
use crate::kernel::Query;
use crate::lia;
use crate::reads::Reads;
pub use crate::terms::{
    AtomTerm, Certificate, End, Instance, LinearTerm, Part, Proof, Row, SortTag, Step, TermId,
    TheoryAtomId, TheoryLemma, div_ceil, div_floor, gcd,
};
use crate::typed::{Arithmetic, IntType, Overflow, StructId, Type};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

/// An instance of the theory that the search has made for a query ([J3]).
/// The formula is the search's own. The certificate carries the name alone,
/// and the kernel makes its formula again ([V2]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AxiomInstance {
    pub name: Instance,
    pub formula: Formula,
}

/// A validated counterexample model when an entailment fails ([M1] to [M7]).
#[derive(Clone, Debug)]
pub struct Counterexample {
    /// The history atoms that hold in the counterexample (`(site_name, alt_name)`).
    pub history: Vec<(String, String)>,
    /// Values of program names in the counterexample (`name -> value`).
    pub values: BTreeMap<String, String>,
    /// Remark when the failure depends on an operator the logic does not
    /// interpret completely ([M3]).
    pub assumed_remark: Option<String>,
    /// Note when two collections or strings agree on length and mentioned
    /// elements but are assigned different values by the model ([M7]).
    pub extensionality_note: Option<String>,
    /// Whether the obligation is inside a loop body ([M4]).
    pub in_loop: bool,
    /// Raw Boolean assignment `h` and integer valuation `ν`.
    pub bool_model: BTreeMap<usize, bool>,
    pub int_model: BTreeMap<TermId, Int>,
}

impl fmt::Display for Counterexample {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.history.is_empty() {
            let path: Vec<String> = self
                .history
                .iter()
                .map(|(site, alt)| format!("{site}.{alt}"))
                .collect();
            let _ = write!(formatter, "on history [{}]", path.join(", "));
        } else {
            let _ = write!(formatter, "on the entry history");
        }
        if !self.values.is_empty() {
            let bindings: Vec<String> = self
                .values
                .iter()
                .map(|(name, val)| format!("{name} = {val}"))
                .collect();
            let _ = write!(formatter, " with {}", bindings.join(", "));
        }
        if let Some(remark) = &self.assumed_remark {
            let _ = write!(formatter, " ({remark})");
        }
        if let Some(note) = &self.extensionality_note {
            let _ = write!(formatter, " [{note}]");
        }
        if self.in_loop {
            let _ = write!(
                formatter,
                " [values at the start of an iteration; the loop states nothing that excludes them]"
            );
        }
        Ok(())
    }
}

/// A name of the program that a counterexample can show ([M2]).
#[derive(Clone, Debug)]
pub struct Shown {
    pub name: String,
    pub term: TermId,
    pub is_bool: bool,
    /// The histories on which the name has a value.
    pub on: Formula,
}

/// The answer to a query. Only the first two are verdicts ([J5], [J6]).
pub enum Decision {
    Proved(Certificate),
    Refuted(Box<Counterexample>),
    /// The count of steps ran out: the limit of the compiler ([J6]). It is
    /// neither a yes nor a counterexample.
    Limit {
        steps: u64,
    },
    /// The procedure contradicted itself: a model that fails what it was
    /// found for ([M1]). A defect of the compiler, reported as one.
    Fault(String),
}

/// The count of steps that one query may take ([J6]): candidates, exchanges
/// of the simplex method and splits together. It is a count, so the answer
/// does not depend on the machine.
pub const STEP_LIMIT: u64 = 2_000_000;

thread_local! {
    static STEP_LIMIT_HERE: std::cell::Cell<u64> = const { std::cell::Cell::new(STEP_LIMIT) };
}

/// Runs `work` with another count of steps for each query. The tests use it
/// to reach the limit of [J6] on a small program.
pub fn with_step_limit<T>(steps: u64, work: impl FnOnce() -> T) -> T {
    let before = STEP_LIMIT_HERE.with(|limit| limit.replace(steps));
    let result = work();
    STEP_LIMIT_HERE.with(|limit| limit.set(before));
    result
}

#[derive(Clone, Debug)]
pub enum DefRhs {
    Linear(LinearTerm),
    BoolFormula(Formula),
}

thread_local! {
    static PROFILE: std::cell::RefCell<BTreeMap<String, (usize, usize)>> =
        const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// EXPERIMENT. Which premises are rows where they leave a candidate no
/// choice. 0: none, 1: facts, 2: all, before the others, 3: all, with them.
fn units() -> u8 {
    static UNITS: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *UNITS.get_or_init(|| {
        let units = std::env::var("VN2_UNITS").ok();
        units.and_then(|u| u.parse().ok()).unwrap_or(2)
    })
}

/// The rows of a candidate, by the position of their atom: whether the atom
/// holds, and the premise that says so with the rows of other premises that
/// it needed, unless the candidate itself chose the row.
type Chosen = BTreeMap<usize, (bool, Option<(usize, Vec<usize>)>)>;

/// What a premise says of a candidate.
enum Says {
    /// Each of these rows holds, by those rows of other premises. With no
    /// row the premise holds as it is.
    Rows(Vec<(usize, bool)>, Vec<usize>),
    /// The premise fails, by those rows of other premises.
    Never(Vec<usize>),
    /// More than one way is left to satisfy it.
    Choice,
}

/// The truth of the diagram variables in a model: the history atoms as the
/// candidate has them, and each row as the integers make it, worked out when
/// it is first asked for.
struct Truth<'a> {
    assignment: &'a BTreeMap<usize, bool>,
    int_model: &'a BTreeMap<TermId, Int>,
    atoms: Vec<Option<bool>>,
}

impl<'a> Truth<'a> {
    fn new(
        assignment: &'a BTreeMap<usize, bool>,
        int_model: &'a BTreeMap<TermId, Int>,
        atoms: usize,
    ) -> Truth<'a> {
        Truth {
            assignment,
            int_model,
            atoms: vec![None; atoms],
        }
    }
}

/// The solver state for one control body.
#[derive(Clone, Debug)]
pub struct Solver {
    pub bdd: Bdd,
    /// History atom BDD variables `0..first_theory_var`, named `(site, alt)`.
    pub history_names: Vec<(String, String)>,
    /// History variables in program order, for the witness of [M2].
    history_report_order: Vec<usize>,
    pub first_theory_var: usize,
    /// Interned atomic integer terms.
    pub terms: Vec<AtomTerm>,
    /// Whether the checker wrote each term ([`Solver::intern_term`]). The
    /// others are terms that an instance speaks of, added by the search.
    /// What stands beside a term (a type, a declared interval, the number of
    /// constructors) is the checker's to say, and the kernel grants what
    /// rests on it only for a term that the checker wrote.
    pub given: Vec<bool>,
    term_ids: HashMap<AtomTerm, TermId>,
    pub term_sorts: BTreeMap<TermId, SortTag>,
    pub struct_arities: BTreeMap<StructId, usize>,
    pub usize_max_term: TermId,
    /// Canonical positive linear inequality rows, each mapped to BDD variable
    /// `first_theory_var + id`.
    pub theory_atoms: Vec<Row>,
    atom_ids: HashMap<Row, TheoryAtomId>,
    /// Structural formula `Ω` ([K4], [K5], [K8]).
    pub structure: Vec<Formula>,
    /// Conditional facts `G ⇒ φ` in `Ψ` ([N4]).
    pub facts: Vec<Formula>,
    /// Conditional definitions `G ⇒ u_id = rhs` for model completion.
    pub definitions: Vec<(Formula, TermId, DefRhs)>,
    /// Axiom instances instantiated so far ([J3]).
    pub instances: Vec<AxiomInstance>,
    /// The index in `instances` of the instance of each term that has one
    /// ([`Instance::Term`]).
    term_instances: HashMap<TermId, usize>,
    instantiated_terms: HashSet<TermId>,
    /// Whether one of the first `lengths_read` terms is the length of
    /// something that may be a text ([`Solver::asks_a_text_length`]).
    text_length_asked: bool,
    lengths_read: usize,
    /// Every pair of terms `i < j` below this count has had its pairwise
    /// instances made. Terms are only appended, so the pairs still to make
    /// are those whose second term is at or past it.
    paired: usize,
    /// The pairs of terms walked so far, each once (RC52).
    pair_steps: u64,
    instantiated_ext: HashSet<(TermId, TermId)>,
    /// The terms that are no constructor terms and have a field term for
    /// every field of their struct, with those field terms: the sides of
    /// the instances of extensionality, which model completion reads too.
    whole: BTreeMap<TermId, (StructId, Vec<TermId>)>,
    instantiated_update_frames: HashSet<(TermId, LinearTerm)>,
    /// Theory lemmas learned across queries of this body.
    pub lemmas: Vec<TheoryLemma>,
    /// The count of steps that one query may take ([J6]).
    pub step_limit: u64,
    /// The nodes of the diagram that the counts have ([`counts::Counts`]).
    counted_nodes: usize,
    /// The name of each conditional term that the checker wrote, by its
    /// condition and its branches ([`Solver::conditional`]).
    pub(crate) conditionals: HashMap<(Formula, LinearTerm, LinearTerm), TermId>,
    /// What a component of a name is ([`crate::reads`]).
    pub(crate) reads: Reads,
}

impl Solver {
    pub fn new(history_names: Vec<(String, String)>) -> Solver {
        let report_order = (0..history_names.len()).collect();
        Self::with_history_order(history_names, report_order)
    }

    pub(crate) fn with_history_order(
        history_names: Vec<(String, String)>,
        history_report_order: Vec<usize>,
    ) -> Solver {
        let first_theory_var = history_names.len();
        let mut solver = Solver {
            bdd: Bdd::with_witness_lengths(first_theory_var),
            history_names,
            history_report_order,
            first_theory_var,
            terms: Vec::new(),
            given: Vec::new(),
            term_ids: HashMap::new(),
            term_sorts: BTreeMap::new(),
            struct_arities: BTreeMap::new(),
            usize_max_term: 0,
            theory_atoms: Vec::new(),
            atom_ids: HashMap::new(),
            structure: Vec::new(),
            facts: Vec::new(),
            definitions: Vec::new(),
            instances: Vec::new(),
            term_instances: HashMap::new(),
            instantiated_terms: HashSet::new(),
            text_length_asked: false,
            lengths_read: 0,
            paired: 0,
            pair_steps: 0,
            instantiated_ext: HashSet::new(),
            whole: BTreeMap::new(),
            instantiated_update_frames: HashSet::new(),
            lemmas: Vec::new(),
            step_limit: STEP_LIMIT_HERE.with(std::cell::Cell::get),
            counted_nodes: 0,
            conditionals: HashMap::new(),
            reads: Reads::default(),
        };
        solver.usize_max_term = solver.intern_term(AtomTerm::UsizeMax);
        solver
    }

    pub fn register_sort(&mut self, id: TermId, ty: &Type) {
        if let Some(tag) = SortTag::from_type(ty) {
            self.term_sorts.insert(id, tag);
        }
    }

    pub fn register_struct_arity(&mut self, sid: StructId, arity: usize) {
        self.struct_arities.insert(sid, arity);
    }

    pub fn term_sort(&self, term: &LinearTerm) -> Option<&SortTag> {
        term.as_var().and_then(|id| self.term_sorts.get(&id))
    }

    pub fn is_value_term_linear(&self, term: &LinearTerm) -> bool {
        let Some(id) = term.as_var() else {
            return false;
        };
        matches!(
            self.terms[id],
            AtomTerm::Var {
                is_value_term: true,
                ..
            } | AtomTerm::Field {
                is_value_term: true,
                ..
            } | AtomTerm::Index {
                is_value_term: true,
                ..
            }
        )
    }

    pub fn sorts_compatible(a: Option<&SortTag>, b: Option<&SortTag>) -> bool {
        match (a, b) {
            (Some(x), Some(y)) => x == y,
            _ => true,
        }
    }

    /// The position of a term that the checker writes. This is the
    /// checker's entry: it marks the term as given.
    pub fn intern_term(&mut self, term: AtomTerm) -> TermId {
        let id = self.intern_derived(term);
        self.given[id] = true;
        id
    }

    /// The position of `term`, where the checker or an instance wrote it.
    pub(crate) fn interned(&self, term: &AtomTerm) -> Option<TermId> {
        self.term_ids.get(term).copied()
    }

    /// The position of a term that an instance speaks of. The search adds
    /// such a term as a name and no more.
    fn intern_derived(&mut self, term: AtomTerm) -> TermId {
        if let Some(id) = self.term_ids.get(&term) {
            return *id;
        }
        let id = self.terms.len();
        self.terms.push(term.clone());
        self.given.push(false);
        self.term_ids.insert(term, id);
        id
    }

    /// What the kernel is asked about `negated_goal` ([V1]): the goal, and
    /// the lists that the checker wrote.
    pub fn query(&self, negated_goal: Formula) -> Query<'_> {
        Query {
            diagram: &self.bdd,
            first_theory_var: self.first_theory_var,
            terms: &self.terms,
            given: &self.given,
            arities: &self.struct_arities,
            atoms: &self.theory_atoms,
            structure: &self.structure,
            facts: &self.facts,
            goal: negated_goal,
        }
    }

    /// Whether `base` is a term that was made and not held: a constructor
    /// term, a literal or an update term. A part of one is whatever was put
    /// there, and [A1] gives it no range.
    fn is_made(&self, base: &LinearTerm) -> bool {
        base.as_var().is_some_and(|id| {
            matches!(
                self.terms[id],
                AtomTerm::StructCtor(_, _)
                    | AtomTerm::VariantCtor { .. }
                    | AtomTerm::VecLit(_, _)
                    | AtomTerm::EmptyMap(_, _)
                    | AtomTerm::Update { .. }
            )
        })
    }

    pub fn fresh_var(&mut self, name: String, ty: Option<IntType>, is_value_term: bool) -> TermId {
        let unique = format!("{name}#{}", self.terms.len());
        let id = self.intern_term(AtomTerm::Var {
            name: unique,
            ty,
            is_value_term,
        });
        self.instantiate_all();
        id
    }

    /// Returns the BDD formula for `row` (`Σ a_i · u_i ≤ rhs`), interning its
    /// canonical positive form as a theory atom.
    pub fn row_formula(&mut self, row: Row) -> Formula {
        if row.coeffs.is_empty() {
            return if row.rhs >= Int::zero() {
                bdd::TRUE
            } else {
                bdd::FALSE
            };
        }
        let (norm, _) = row.normalize();
        let first_coeff = norm.coeffs.values().next().expect("non-empty");
        let (canonical, positive) = if !first_coeff.is_negative() {
            (norm, true)
        } else {
            (norm.complement(), false)
        };
        let atom_id = if let Some(id) = self.atom_ids.get(&canonical) {
            *id
        } else {
            let id = self.theory_atoms.len();
            self.theory_atoms.push(canonical.clone());
            self.atom_ids.insert(canonical, id);
            id
        };
        let bdd_var = self.first_theory_var + atom_id;
        self.bdd.literal(bdd_var, positive)
    }

    pub fn le(&mut self, left: &LinearTerm, right: &LinearTerm) -> Formula {
        self.row_formula(Row::le(left, right))
    }

    pub fn lt(&mut self, left: &LinearTerm, right: &LinearTerm) -> Formula {
        self.row_formula(Row::lt(left, right))
    }

    pub fn eq(&mut self, left: &LinearTerm, right: &LinearTerm) -> Formula {
        let a = self.le(left, right);
        let b = self.le(right, left);
        self.bdd.and(a, b)
    }

    pub fn ne(&mut self, left: &LinearTerm, right: &LinearTerm) -> Formula {
        let eq = self.eq(left, right);
        self.bdd.not(eq)
    }

    pub fn add_structure(&mut self, formula: Formula) {
        self.structure.push(formula);
    }

    pub fn add_fact(&mut self, guard: Formula, fact: Formula) {
        let imp = self.bdd.implies(guard, fact);
        self.facts.push(imp);
    }

    pub fn add_def_linear(&mut self, guard: Formula, var_id: TermId, rhs: LinearTerm) {
        let eq = self.eq(&LinearTerm::var(var_id), &rhs);
        self.add_fact(guard, eq);
        self.definitions.push((guard, var_id, DefRhs::Linear(rhs)));
    }

    /// The term of a conditional that is not a formula ([I14]): a name,
    /// equal to `then` where `holds` and to `otherwise` where it does not.
    /// The definition is a function of the condition and the two branches,
    /// so the same condition and branches are one name: a conditional
    /// written twice, in a bind and in an obligation that repeats it, needs
    /// no arithmetic to be the same value (RC56). The type adds nothing to
    /// the key: what the name has of it is a sort, which is `Int` for every
    /// integer type and the sort of the branches for any other.
    pub fn conditional(
        &mut self,
        holds: Formula,
        then: LinearTerm,
        otherwise: LinearTerm,
        ty: &Type,
    ) -> LinearTerm {
        let key = (holds, then.clone(), otherwise.clone());
        if let Some(id) = self.conditionals.get(&key) {
            return LinearTerm::var(*id);
        }
        let id = self.fresh_var("_cond".to_string(), None, false);
        self.register_sort(id, ty);
        self.instantiate_all();
        let fails = self.bdd.not(holds);
        self.name_stands_for(id, vec![(holds, then.clone()), (fails, otherwise.clone())]);
        self.add_def_linear(holds, id, then);
        self.add_def_linear(fails, id, otherwise);
        self.conditionals.insert(key, id);
        LinearTerm::var(id)
    }

    pub fn add_def_bool(&mut self, guard: Formula, var_id: TermId, phi: Formula) {
        let is_one = self.le(&LinearTerm::from_i128(1), &LinearTerm::var(var_id));
        let iff = self.bdd.iff(is_one, phi);
        self.add_fact(guard, iff);
        self.definitions
            .push((guard, var_id, DefRhs::BoolFormula(phi)));
    }

    fn int_range_formula(&mut self, u: &LinearTerm, int_ty: IntType) -> Formula {
        if int_ty == IntType::Usize {
            let low = self.le(&LinearTerm::from_i128(0), u);
            let umax = LinearTerm::var(self.usize_max_term);
            let high = self.le(u, &umax);
            self.bdd.and(low, high)
        } else {
            let (lo, hi) = int_ty.literal_bounds();
            let low = self.le(&LinearTerm::constant(lo), u);
            let high = self.le(u, &LinearTerm::constant(hi));
            self.bdd.and(low, high)
        }
    }

    /// Whether a term is the length of something that may be a text: of a
    /// term of the sort `string`, or of one whose sort the checker did not
    /// say. Lengths of vectors, maps and task sets are none. Terms are only
    /// added and a sort is not taken back, so the answer `true` stays.
    fn asks_a_text_length(&mut self) -> bool {
        while !self.text_length_asked && self.lengths_read < self.terms.len() {
            if let AtomTerm::Len(base) = &self.terms[self.lengths_read] {
                let other = base.as_var().is_some_and(
                    |id| matches!(self.term_sorts.get(&id), Some(sort) if *sort != SortTag::String),
                );
                self.text_length_asked = !other;
            }
            self.lengths_read += 1;
        }
        self.text_length_asked
    }

    fn usize_range_formula(&mut self, u: &LinearTerm) -> Formula {
        let low = self.le(&LinearTerm::from_i128(0), u);
        let umax = LinearTerm::var(self.usize_max_term);
        let high = self.le(u, &umax);
        self.bdd.and(low, high)
    }

    /// Instantiates `[A1]`–`[A9]` and congruence (`[I10]`, `[J3]`) for all terms
    /// currently in `self.terms`.
    pub fn instantiate_all(&mut self) {
        let mut idx = 0;
        // Whether a string literal was passed over because no term asked the
        // length of a text yet.
        let mut waiting = false;
        loop {
            let prev_len = self.terms.len();
            while idx < self.terms.len() {
                // [A3] says the length of a string literal, and only the
                // length of a text can meet it. Most literals are messages
                // and keys whose length nothing asks, and the term of each
                // length would be paired with every other length ([S5]). So
                // a literal waits for its instance until a term is the
                // length of something that may be a text (review RC54).
                if matches!(self.terms[idx], AtomTerm::StrLit(_))
                    && !self.instantiated_terms.contains(&idx)
                    && !self.asks_a_text_length()
                {
                    waiting = true;
                    idx += 1;
                    continue;
                }
                // An instance that rests on what the checker wrote beside a
                // term waits until the checker has written the term.
                let rests_on_checker = matches!(
                    self.terms[idx],
                    AtomTerm::Var { .. }
                        | AtomTerm::Field { .. }
                        | AtomTerm::Index { .. }
                        | AtomTerm::Mul { .. }
                        | AtomTerm::Total { .. }
                        | AtomTerm::VariantCtor { .. }
                );
                if (self.given[idx] || !rests_on_checker) && self.instantiated_terms.insert(idx) {
                    let term = self.terms[idx].clone();
                    if let Some(formula) = self.instantiate_term(idx, term) {
                        self.term_instances.insert(idx, self.instances.len());
                        self.instances.push(AxiomInstance {
                            name: Instance::Term(idx),
                            formula,
                        });
                    }
                }
                idx += 1;
            }
            // A length of a text that came after a literal that waits: the
            // terms are walked again, and the literal has its instance.
            if waiting && self.asks_a_text_length() {
                waiting = false;
                idx = 0;
                continue;
            }

            // [A6] frame axiom for every `Update` together with every index `j`
            // used on a vector of the same sort ([J3]).
            let mut updates = Vec::new();
            let mut indices = Vec::new();
            for (tid, term) in self.terms.iter().enumerate() {
                match term {
                    AtomTerm::Update { base, index, .. } => {
                        updates.push((
                            tid,
                            base.clone(),
                            index.clone(),
                            self.term_sorts.get(&tid).cloned(),
                        ));
                    }
                    AtomTerm::Index {
                        base,
                        index,
                        int_ty,
                        is_bool,
                        ..
                    } => {
                        indices.push((
                            index.clone(),
                            self.term_sort(base).cloned(),
                            *int_ty,
                            *is_bool,
                        ));
                    }
                    _ => {}
                }
            }
            for (upd_id, base, i_term, upd_sort) in updates {
                let u_upd = LinearTerm::var(upd_id);
                let base_is_val = self.is_value_term_linear(&base);
                for (j_term, vec_sort, elem_int_ty, elem_is_bool) in &indices {
                    if *j_term == i_term {
                        continue;
                    }
                    if !Solver::sorts_compatible(upd_sort.as_ref(), vec_sort.as_ref()) {
                        continue;
                    }
                    if !self
                        .instantiated_update_frames
                        .insert((upd_id, j_term.clone()))
                    {
                        continue;
                    }
                    let u_at_j = self.intern_derived(AtomTerm::Index {
                        base: u_upd.clone(),
                        index: j_term.clone(),
                        int_ty: None,
                        is_bool: false,
                        is_value_term: false,
                    });
                    let b_at_j = self.intern_derived(AtomTerm::Index {
                        base: base.clone(),
                        index: j_term.clone(),
                        int_ty: *elem_int_ty,
                        is_bool: *elem_is_bool,
                        is_value_term: base_is_val,
                    });
                    let j_neq_i = self.ne(j_term, &i_term);
                    let eq_frame = self.eq(&LinearTerm::var(u_at_j), &LinearTerm::var(b_at_j));
                    let formula = self.bdd.implies(j_neq_i, eq_frame);
                    self.instances.push(AxiomInstance {
                        name: Instance::Frame {
                            update: upd_id,
                            element: u_at_j,
                            original: b_at_j,
                        },
                        formula,
                    });
                }
            }

            // Pairwise theory and congruence instances ([A3], [A4], [A5], [I10]).
            // The pairs are made in the order of `i`, then of `j`, as a
            // walk of every pair would make them.
            let len = self.terms.len();
            for i in 0..len {
                for j in (i + 1).max(self.paired)..len {
                    self.pair_steps += 1;
                    self.instantiate_term_pair(i, j);
                }
            }
            self.paired = len;

            // [A4] struct extensionality across pairs where both have full fields.
            self.instantiate_struct_extensionality();

            if self.terms.len() == prev_len {
                break;
            }
        }
    }

    /// The search's formula for what the theory says of one term by itself
    /// ([`Instance::Term`]), if it says anything. It adds the terms that the
    /// instance speaks of.
    fn instantiate_term(&mut self, idx: TermId, term: AtomTerm) -> Option<Formula> {
        let u = LinearTerm::var(idx);
        match term {
            AtomTerm::Var {
                ty: Some(int_ty),
                is_value_term: true,
                ..
            } => Some(self.int_range_formula(&u, int_ty)),
            AtomTerm::Field {
                base,
                int_ty,
                is_bool,
                is_value_term: true,
                ..
            }
            | AtomTerm::Index {
                base,
                int_ty,
                is_bool,
                is_value_term: true,
                ..
            } => {
                if self.is_made(&base) {
                    return None;
                }
                match (int_ty, is_bool) {
                    (Some(int_ty), _) => Some(self.int_range_formula(&u, int_ty)),
                    (None, true) => {
                        let lo = self.le(&LinearTerm::from_i128(0), &u);
                        let hi = self.le(&u, &LinearTerm::from_i128(1));
                        Some(self.bdd.and(lo, hi))
                    }
                    (None, false) => None,
                }
            }
            AtomTerm::UsizeMax => {
                let lo = Int::power_of_two(32).minus(&Int::from_u64(1));
                let hi = Int::power_of_two(64).minus(&Int::from_u64(1));
                let low = self.le(&LinearTerm::constant(lo), &u);
                let high = self.le(&u, &LinearTerm::constant(hi));
                Some(self.bdd.and(low, high))
            }
            AtomTerm::Len(_) => Some(self.usize_range_formula(&u)),
            AtomTerm::VecLit(element, items) => {
                self.term_sorts.insert(idx, SortTag::Vector(element));
                let len_id = self.intern_derived(AtomTerm::Len(u));
                Some(self.eq(
                    &LinearTerm::var(len_id),
                    &LinearTerm::from_i128(items.len() as i128),
                ))
            }
            AtomTerm::EmptyMap(key, value) => {
                self.term_sorts.insert(idx, SortTag::Map(key, value));
                let len_id = self.intern_derived(AtomTerm::Len(u));
                Some(self.eq(&LinearTerm::var(len_id), &LinearTerm::from_i128(0)))
            }
            // [A3]: a string literal has the length that it shows, in bytes.
            // A numeral at which the query asks the predicate of some text
            // is asked of the literal too ([J3]), so that a text equal to
            // the literal has the literal's answer by [S5].
            AtomTerm::StrLit(text) => {
                let asked: Vec<LinearTerm> = self
                    .terms
                    .iter()
                    .filter_map(|term| match term {
                        AtomTerm::ScalarBoundary(_, index) if index.as_constant().is_some() => {
                            Some(index.clone())
                        }
                        _ => None,
                    })
                    .collect();
                for index in asked {
                    self.intern_derived(AtomTerm::ScalarBoundary(u.clone(), index));
                }
                let len_id = self.intern_derived(AtomTerm::Len(u));
                Some(self.eq(
                    &LinearTerm::var(len_id),
                    &LinearTerm::from_i128(text.len() as i128),
                ))
            }
            // [A3]: at a numeral, the predicate of a string literal is what
            // its bytes say. The term stands for the answer between the ends
            // of the text (`scalar_boundary` of the checker).
            AtomTerm::ScalarBoundary(text, index) => {
                if let Some(holds) = literal_boundary(&self.terms, &text, &index) {
                    return Some(if holds {
                        self.le(&LinearTerm::from_i128(1), &u)
                    } else {
                        self.le(&u, &LinearTerm::from_i128(0))
                    });
                }
                if index.as_constant().is_some() {
                    let literals: Vec<TermId> = (0..self.terms.len())
                        .filter(|id| matches!(self.terms[*id], AtomTerm::StrLit(_)))
                        .collect();
                    for literal in literals {
                        self.intern_derived(AtomTerm::ScalarBoundary(
                            LinearTerm::var(literal),
                            index.clone(),
                        ));
                    }
                }
                None
            }
            AtomTerm::VariantCtor {
                variant_id,
                ctor_idx,
                num_ctors,
                ..
            } => {
                self.term_sorts.insert(idx, SortTag::Variant(variant_id));
                let tag_id = self.intern_derived(AtomTerm::VariantTag {
                    base: u,
                    variant_id,
                    num_ctors,
                });
                Some(self.eq(
                    &LinearTerm::var(tag_id),
                    &LinearTerm::from_i128(ctor_idx as i128),
                ))
            }
            AtomTerm::VariantTag { num_ctors, .. } => {
                let max_tag = (num_ctors.saturating_sub(1)) as i128;
                let lo = self.le(&LinearTerm::from_i128(0), &u);
                let hi = self.le(&u, &LinearTerm::from_i128(max_tag));
                Some(self.bdd.and(lo, hi))
            }
            AtomTerm::StructCtor(sid, _) => {
                self.term_sorts.insert(idx, SortTag::Struct(sid));
                None
            }
            AtomTerm::Update { base, index, value } => {
                if let Some(sort) = self.term_sort(&base).cloned() {
                    self.term_sorts.insert(idx, sort);
                }
                let len_u_id = self.intern_derived(AtomTerm::Len(u.clone()));
                let len_b_id = self.intern_derived(AtomTerm::Len(base));
                let len_eq = self.eq(&LinearTerm::var(len_u_id), &LinearTerm::var(len_b_id));

                let at_i_id = self.intern_derived(AtomTerm::Index {
                    base: u,
                    index: index.clone(),
                    int_ty: None,
                    is_bool: false,
                    is_value_term: false,
                });
                let zero = LinearTerm::from_i128(0);
                let ge_zero = self.le(&zero, &index);
                let lt_len = self.lt(&index, &LinearTerm::var(len_b_id));
                let in_range = self.bdd.and(ge_zero, lt_len);
                let eq_val = self.eq(&LinearTerm::var(at_i_id), &value);
                let rw_formula = self.bdd.implies(in_range, eq_val);
                Some(self.bdd.and(len_eq, rw_formula))
            }
            AtomTerm::DivConst(t, k) => {
                // [A7]:
                // t ≥ 0 ⇒ k·q ≤ t ≤ k·q + (k - 1)
                // t < 0 ⇒ k·q - (k - 1) ≤ t ≤ k·q
                // One row decides the case. With a second row for `t ≤ 0`
                // the diagram kept both open for every name that several
                // quotients divide, and it doubled with each (RC35).
                let zero = LinearTerm::from_i128(0);
                let kq = u.scale(&k);
                let slack = LinearTerm::constant(k.minus(&Int::from_u64(1)));

                let t_ge_0 = self.le(&zero, &t);
                let pos_lo = self.le(&kq, &t);
                let pos_hi = self.le(&t, &kq.add(&slack));
                let pos_both = self.bdd.and(pos_lo, pos_hi);
                let pos_imp = self.bdd.implies(t_ge_0, pos_both);

                let t_lt_0 = self.bdd.not(t_ge_0);
                let neg_lo = self.le(&kq.sub(&slack), &t);
                let neg_hi = self.le(&t, &kq);
                let neg_both = self.bdd.and(neg_lo, neg_hi);
                let neg_imp = self.bdd.implies(t_lt_0, neg_both);

                Some(self.bdd.and(pos_imp, neg_imp))
            }
            AtomTerm::Div(s, t) => Some(self.instantiate_a8_div(&u, &s, &t)),
            AtomTerm::Rem(s, t) => Some(self.instantiate_a8_rem(&u, &s, &t)),
            AtomTerm::Mul {
                left: s,
                right: t,
                left_bounds: (a, big_a),
                right_bounds: (b, big_b),
            } => {
                let mut conj = bdd::TRUE;
                // w ≥ a·t + b·s - a·b
                if let (Some(a), Some(b)) = (&a, &b) {
                    let plane = t
                        .scale(a)
                        .add(&s.scale(b))
                        .sub(&LinearTerm::constant(a.times(b)));
                    let c = self.le(&plane, &u);
                    conj = self.bdd.and(conj, c);
                }
                // w ≥ A·t + B·s - A·B
                if let (Some(big_a), Some(big_b)) = (&big_a, &big_b) {
                    let plane = t
                        .scale(big_a)
                        .add(&s.scale(big_b))
                        .sub(&LinearTerm::constant(big_a.times(big_b)));
                    let c = self.le(&plane, &u);
                    conj = self.bdd.and(conj, c);
                }
                // w ≤ A·t + b·s - A·b
                if let (Some(big_a), Some(b)) = (&big_a, &b) {
                    let plane = t
                        .scale(big_a)
                        .add(&s.scale(b))
                        .sub(&LinearTerm::constant(big_a.times(b)));
                    let c = self.le(&u, &plane);
                    conj = self.bdd.and(conj, c);
                }
                // w ≤ a·t + B·s - a·B
                if let (Some(a), Some(big_b)) = (&a, &big_b) {
                    let plane = t
                        .scale(a)
                        .add(&s.scale(big_b))
                        .sub(&LinearTerm::constant(a.times(big_b)));
                    let c = self.le(&u, &plane);
                    conj = self.bdd.and(conj, c);
                }
                Some(conj)
            }
            AtomTerm::Total {
                overflow,
                op,
                left,
                right,
                ty,
            } => Some(self.instantiate_a11(&u, overflow, op, &left, &right, ty)),
            AtomTerm::Var { .. }
            | AtomTerm::Field { .. }
            | AtomTerm::Index { .. }
            | AtomTerm::PureAlt(_, _)
            | AtomTerm::PurePay(_, _, _, _)
            | AtomTerm::Trim(_)
            | AtomTerm::Decimal(_)
            | AtomTerm::TextJoin(_)
            | AtomTerm::Float { .. }
            | AtomTerm::Parameter(_, _) => None,
        }
    }

    /// The least and the greatest value of `ty` as terms, and the number of
    /// its values ([A1], [A2], [A11]).
    fn type_ends(&self, ty: IntType) -> (LinearTerm, LinearTerm, LinearTerm) {
        if ty == IntType::Usize {
            let greatest = LinearTerm::var(self.usize_max_term);
            let count = greatest.add(&LinearTerm::from_i128(1));
            (LinearTerm::from_i128(0), greatest, count)
        } else {
            let (least, greatest) = ty.literal_bounds();
            let count = greatest.minus(&least).plus(&Int::from_u64(1));
            (
                LinearTerm::constant(least),
                LinearTerm::constant(greatest),
                LinearTerm::constant(count),
            )
        }
    }

    /// [A1] and [A11] for `u = s op t`, a total operator at `ty`. With
    /// operands in the range of `ty`, the result is in it, and a wrapping
    /// sum or difference is `s ± t + j·m` for one `j` among `-1`, `0` and
    /// `1`. A saturating sum or difference, for any operands, is `s ± t`
    /// where that is in the range and the bound that it passes otherwise.
    /// Kept row for row as `Kernel::of_total`.
    fn instantiate_a11(
        &mut self,
        u: &LinearTerm,
        overflow: Overflow,
        op: Arithmetic,
        s: &LinearTerm,
        t: &LinearTerm,
        ty: IntType,
    ) -> Formula {
        let (least, greatest, count) = self.type_ends(ty);
        let exact = if op == Arithmetic::Add {
            s.add(t)
        } else {
            s.sub(t)
        };
        if overflow == Overflow::Saturate && op != Arithmetic::Multiply {
            let from_least = self.le(&least, &exact);
            let to_greatest = self.le(&exact, &greatest);
            let fits = self.bdd.and(from_least, to_greatest);
            let same = self.eq(u, &exact);
            let kept = self.bdd.implies(fits, same);
            let above = self.lt(&greatest, &exact);
            let at_greatest = self.eq(u, &greatest);
            let high = self.bdd.implies(above, at_greatest);
            let below = self.lt(&exact, &least);
            let at_least = self.eq(u, &least);
            let low = self.bdd.implies(below, at_least);
            let ends = self.bdd.and(high, low);
            return self.bdd.and(kept, ends);
        }
        let left = self.int_range_formula(s, ty);
        let right = self.int_range_formula(t, ty);
        let operands = self.bdd.and(left, right);
        let mut then = self.int_range_formula(u, ty);
        if op != Arithmetic::Multiply {
            let same = self.eq(u, &exact);
            let down = self.eq(u, &exact.sub(&count));
            let up = self.eq(u, &exact.add(&count));
            let one = self.bdd.or(same, down);
            let one = self.bdd.or(one, up);
            then = self.bdd.and(then, one);
        }
        self.bdd.implies(operands, then)
    }

    fn instantiate_term_pair(&mut self, i: TermId, j: TermId) {
        enum PairRule {
            Congruence {
                args1: Vec<LinearTerm>,
                args2: Vec<LinearTerm>,
                iff: bool,
            },
            Distinct,
            FieldOfCtor {
                base: LinearTerm,
                field_idx: usize,
                ctor_id: TermId,
                fields: Vec<LinearTerm>,
            },
        }

        let rule = match (&self.terms[i], &self.terms[j]) {
            (AtomTerm::ScalarBoundary(s1, t1), AtomTerm::ScalarBoundary(s2, t2))
            | (AtomTerm::Div(s1, t1), AtomTerm::Div(s2, t2))
            | (AtomTerm::Rem(s1, t1), AtomTerm::Rem(s2, t2))
            | (
                AtomTerm::Mul {
                    left: s1,
                    right: t1,
                    ..
                },
                AtomTerm::Mul {
                    left: s2,
                    right: t2,
                    ..
                },
            ) => Some(PairRule::Congruence {
                args1: vec![s1.clone(), t1.clone()],
                args2: vec![s2.clone(), t2.clone()],
                iff: false,
            }),
            (AtomTerm::TextJoin(a), AtomTerm::TextJoin(b)) if a.len() == b.len() => {
                Some(PairRule::Congruence {
                    args1: a.clone(),
                    args2: b.clone(),
                    iff: false,
                })
            }
            (AtomTerm::Trim(a1), AtomTerm::Trim(a2))
            | (AtomTerm::Decimal(a1), AtomTerm::Decimal(a2)) => Some(PairRule::Congruence {
                args1: vec![a1.clone()],
                args2: vec![a2.clone()],
                iff: false,
            }),
            // [S5]: a float operation is a function of its arguments.
            (AtomTerm::Float { op: o1, args: a1 }, AtomTerm::Float { op: o2, args: a2 })
                if o1 == o2 =>
            {
                Some(PairRule::Congruence {
                    args1: a1.clone(),
                    args2: a2.clone(),
                    iff: false,
                })
            }
            (
                AtomTerm::Total {
                    overflow: o1,
                    op: p1,
                    left: s1,
                    right: t1,
                    ty: y1,
                },
                AtomTerm::Total {
                    overflow: o2,
                    op: p2,
                    left: s2,
                    right: t2,
                    ty: y2,
                },
            ) if o1 == o2 && p1 == p2 && y1 == y2 => Some(PairRule::Congruence {
                args1: vec![s1.clone(), t1.clone()],
                args2: vec![s2.clone(), t2.clone()],
                iff: false,
            }),
            (AtomTerm::PureAlt(c1, a1), AtomTerm::PureAlt(c2, a2)) if c1 == c2 => {
                Some(PairRule::Congruence {
                    args1: a1.clone(),
                    args2: a2.clone(),
                    iff: false,
                })
            }
            (AtomTerm::PurePay(c1, alt1, f1, a1), AtomTerm::PurePay(c2, alt2, f2, a2))
                if c1 == c2 && alt1 == alt2 && f1 == f2 =>
            {
                Some(PairRule::Congruence {
                    args1: a1.clone(),
                    args2: a2.clone(),
                    iff: false,
                })
            }
            // [S5]: a symbol of a callable parameter is a function ([I8],
            // [I10]).
            (AtomTerm::Parameter(s1, a1), AtomTerm::Parameter(s2, a2)) if s1 == s2 => {
                Some(PairRule::Congruence {
                    args1: a1.clone(),
                    args2: a2.clone(),
                    iff: false,
                })
            }
            (AtomTerm::Len(b1), AtomTerm::Len(b2)) => Some(PairRule::Congruence {
                args1: vec![b1.clone()],
                args2: vec![b2.clone()],
                iff: false,
            }),
            (AtomTerm::StrLit(s1), AtomTerm::StrLit(s2)) if s1 != s2 => Some(PairRule::Distinct),
            (AtomTerm::StructCtor(sid1, f1), AtomTerm::StructCtor(sid2, f2)) if sid1 == sid2 => {
                Some(PairRule::Congruence {
                    args1: f1.clone(),
                    args2: f2.clone(),
                    iff: true,
                })
            }
            (
                AtomTerm::Field {
                    base: b1,
                    struct_id: sid1,
                    field_idx: fidx1,
                    ..
                },
                AtomTerm::Field {
                    base: b2,
                    struct_id: sid2,
                    field_idx: fidx2,
                    ..
                },
            ) if sid1 == sid2 && fidx1 == fidx2 => Some(PairRule::Congruence {
                args1: vec![b1.clone()],
                args2: vec![b2.clone()],
                iff: false,
            }),
            (
                AtomTerm::Field {
                    base,
                    struct_id,
                    field_idx,
                    ..
                },
                AtomTerm::StructCtor(sid2, fields),
            ) if struct_id == sid2 && *field_idx < fields.len() => Some(PairRule::FieldOfCtor {
                base: base.clone(),
                field_idx: *field_idx,
                ctor_id: j,
                fields: fields.clone(),
            }),
            (
                AtomTerm::StructCtor(sid2, fields),
                AtomTerm::Field {
                    base,
                    struct_id,
                    field_idx,
                    ..
                },
            ) if struct_id == sid2 && *field_idx < fields.len() => Some(PairRule::FieldOfCtor {
                base: base.clone(),
                field_idx: *field_idx,
                ctor_id: i,
                fields: fields.clone(),
            }),
            (
                AtomTerm::VariantCtor {
                    variant_id: v1,
                    ctor_idx: c1,
                    fields: f1,
                    ..
                },
                AtomTerm::VariantCtor {
                    variant_id: v2,
                    ctor_idx: c2,
                    fields: f2,
                    ..
                },
            ) if v1 == v2 => {
                if c1 == c2 {
                    Some(PairRule::Congruence {
                        args1: f1.clone(),
                        args2: f2.clone(),
                        iff: true,
                    })
                } else {
                    Some(PairRule::Distinct)
                }
            }
            (
                AtomTerm::VariantTag {
                    base: b1,
                    variant_id: v1,
                    ..
                },
                AtomTerm::VariantTag {
                    base: b2,
                    variant_id: v2,
                    ..
                },
            ) if v1 == v2 => Some(PairRule::Congruence {
                args1: vec![b1.clone()],
                args2: vec![b2.clone()],
                iff: false,
            }),
            (
                AtomTerm::Index {
                    base: b1,
                    index: idx1,
                    ..
                },
                AtomTerm::Index {
                    base: b2,
                    index: idx2,
                    ..
                },
            ) if Solver::sorts_compatible(self.term_sort(b1), self.term_sort(b2)) => {
                Some(PairRule::Congruence {
                    args1: vec![b1.clone(), idx1.clone()],
                    args2: vec![b2.clone(), idx2.clone()],
                    iff: false,
                })
            }
            (
                AtomTerm::Update {
                    base: b1,
                    index: i1,
                    value: v1,
                },
                AtomTerm::Update {
                    base: b2,
                    index: i2,
                    value: v2,
                },
            ) if Solver::sorts_compatible(self.term_sort(b1), self.term_sort(b2)) => {
                Some(PairRule::Congruence {
                    args1: vec![b1.clone(), i1.clone(), v1.clone()],
                    args2: vec![b2.clone(), i2.clone(), v2.clone()],
                    iff: false,
                })
            }
            _ => None,
        };

        let Some(rule) = rule else {
            return;
        };

        match rule {
            PairRule::Congruence { args1, args2, iff } => {
                // Two applications of one symbol have one number of
                // arguments. Terms that do not are not paired.
                if args1.len() != args2.len() {
                    return;
                }
                let mut eq_args = bdd::TRUE;
                for (a, b) in args1.iter().zip(&args2) {
                    let e = self.eq(a, b);
                    eq_args = self.bdd.and(eq_args, e);
                }
                let eq_res = self.eq(&LinearTerm::var(i), &LinearTerm::var(j));
                let formula = if iff {
                    self.bdd.iff(eq_args, eq_res)
                } else {
                    self.bdd.implies(eq_args, eq_res)
                };
                self.instances.push(AxiomInstance {
                    name: Instance::Pair(i, j),
                    formula,
                });
            }
            PairRule::Distinct => {
                let formula = self.ne(&LinearTerm::var(i), &LinearTerm::var(j));
                self.instances.push(AxiomInstance {
                    name: Instance::Pair(i, j),
                    formula,
                });
            }
            PairRule::FieldOfCtor {
                base,
                field_idx,
                ctor_id,
                fields,
            } => {
                let is_ctor = self.eq(&base, &LinearTerm::var(ctor_id));
                let field_tid = if ctor_id == j { i } else { j };
                let eq_val = self.eq(&LinearTerm::var(field_tid), &fields[field_idx]);
                let formula = self.bdd.implies(is_ctor, eq_val);
                self.instances.push(AxiomInstance {
                    name: Instance::Pair(i, j),
                    formula,
                });
            }
        }
    }

    fn instantiate_struct_extensionality(&mut self) {
        // The field terms of every term that is not a constructor term: for
        // each field, the first term that the checker wrote.
        let mut fields_by_base_struct: BTreeMap<(TermId, StructId), Vec<Option<TermId>>> =
            BTreeMap::new();
        for (tid, term) in self.terms.iter().enumerate() {
            if let AtomTerm::Field {
                base,
                struct_id,
                field_idx,
                ..
            } = term
                && self.given[tid]
                && let Some(base_id) = base.as_var()
                && !matches!(self.terms[base_id], AtomTerm::StructCtor(_, _))
                && let Some(&arity) = self.struct_arities.get(struct_id)
                && *field_idx < arity
            {
                let slot = &mut fields_by_base_struct
                    .entry((base_id, *struct_id))
                    .or_insert_with(|| vec![None; arity])[*field_idx];
                if slot.is_none() {
                    *slot = Some(tid);
                }
            }
        }
        // A side of an instance: the term, the field terms that name its
        // fields (none for a constructor term), and the fields.
        type Side = (TermId, Vec<TermId>, Vec<LinearTerm>);
        let mut by_struct: BTreeMap<StructId, Vec<Side>> = BTreeMap::new();
        self.whole.clear();
        for ((base_id, sid), slots) in fields_by_base_struct {
            if slots.iter().all(Option::is_some) {
                let named: Vec<TermId> = slots.into_iter().flatten().collect();
                self.whole.insert(base_id, (sid, named.clone()));
                let fields = named.iter().map(|id| LinearTerm::var(*id)).collect();
                by_struct
                    .entry(sid)
                    .or_default()
                    .push((base_id, named, fields));
            }
        }
        for (tid, term) in self.terms.iter().enumerate() {
            if let AtomTerm::StructCtor(sid, fields) = term
                && self.struct_arities.get(sid) == Some(&fields.len())
            {
                by_struct
                    .entry(*sid)
                    .or_default()
                    .push((tid, Vec::new(), fields.clone()));
            }
        }

        for (sid, mut entries) in by_struct {
            entries.sort_by_key(|(id, _, _)| *id);
            for idx_a in 0..entries.len() {
                for idx_b in (idx_a + 1)..entries.len() {
                    let (id_a, named_a, f_a) = entries[idx_a].clone();
                    let (id_b, named_b, f_b) = entries[idx_b].clone();
                    if matches!(self.terms[id_a], AtomTerm::StructCtor(_, _))
                        && matches!(self.terms[id_b], AtomTerm::StructCtor(_, _))
                    {
                        continue;
                    }
                    if !self.instantiated_ext.insert((id_a, id_b)) {
                        continue;
                    }
                    let mut eq_fields = bdd::TRUE;
                    for (fa, fb) in f_a.iter().zip(&f_b) {
                        let e = self.eq(fa, fb);
                        eq_fields = self.bdd.and(eq_fields, e);
                    }
                    let eq_whole = self.eq(&LinearTerm::var(id_a), &LinearTerm::var(id_b));
                    let formula = self.bdd.implies(eq_fields, eq_whole);
                    self.instances.push(AxiomInstance {
                        name: Instance::Extension {
                            structure: sid,
                            left: id_a,
                            left_fields: named_a,
                            right: id_b,
                            right_fields: named_b,
                        },
                        formula,
                    });
                }
            }
        }
    }

    fn instantiate_a8_div(&mut self, q: &LinearTerm, s: &LinearTerm, t: &LinearTerm) -> Formula {
        let zero = LinearTerm::from_i128(0);
        let one = LinearTerm::from_i128(1);
        let neg_one = LinearTerm::from_i128(-1);
        let neg_s = s.negate();

        let t_ge_1 = self.le(&one, t);
        let t_le_neg1 = self.le(t, &neg_one);
        let s_ge_0 = self.le(&zero, s);
        let s_le_0 = self.le(s, &zero);

        // Row 1: t ≥ 1 ∧ s ≥ 0 ⇒ 0 ≤ q ≤ s
        let c1 = self.bdd.and(t_ge_1, s_ge_0);
        let r1_a = self.le(&zero, q);
        let r1_b = self.le(q, s);
        let r1 = self.bdd.and(r1_a, r1_b);
        let imp1 = self.bdd.implies(c1, r1);

        // Row 2: t ≥ 1 ∧ s ≤ 0 ⇒ s ≤ q ≤ 0
        let c2 = self.bdd.and(t_ge_1, s_le_0);
        let r2_a = self.le(s, q);
        let r2_b = self.le(q, &zero);
        let r2 = self.bdd.and(r2_a, r2_b);
        let imp2 = self.bdd.implies(c2, r2);

        // Row 3: t ≤ -1 ∧ s ≥ 0 ⇒ -s ≤ q ≤ 0
        let c3 = self.bdd.and(t_le_neg1, s_ge_0);
        let r3_a = self.le(&neg_s, q);
        let r3_b = self.le(q, &zero);
        let r3 = self.bdd.and(r3_a, r3_b);
        let imp3 = self.bdd.implies(c3, r3);

        // Row 4: t ≤ -1 ∧ s ≤ 0 ⇒ 0 ≤ q ≤ -s
        let c4 = self.bdd.and(t_le_neg1, s_le_0);
        let r4_a = self.le(&zero, q);
        let r4_b = self.le(q, &neg_s);
        let r4 = self.bdd.and(r4_a, r4_b);
        let imp4 = self.bdd.implies(c4, r4);

        let a = self.bdd.and(imp1, imp2);
        let b = self.bdd.and(imp3, imp4);
        self.bdd.and(a, b)
    }

    fn instantiate_a8_rem(&mut self, r: &LinearTerm, s: &LinearTerm, t: &LinearTerm) -> Formula {
        let zero = LinearTerm::from_i128(0);
        let one = LinearTerm::from_i128(1);
        let neg_one = LinearTerm::from_i128(-1);
        let t_minus_1 = t.sub(&one);
        let one_minus_t = one.sub(t);
        let neg_t_minus_1 = t.negate().sub(&one);
        let t_plus_1 = t.add(&one);

        let t_ge_1 = self.le(&one, t);
        let t_le_neg1 = self.le(t, &neg_one);
        let s_ge_0 = self.le(&zero, s);
        let s_le_0 = self.le(s, &zero);

        // Row 1: t ≥ 1 ∧ s ≥ 0 ⇒ 0 ≤ r ≤ t - 1 ∧ r ≤ s
        let c1 = self.bdd.and(t_ge_1, s_ge_0);
        let r1_a = self.le(&zero, r);
        let r1_b = self.le(r, &t_minus_1);
        let r1_c = self.le(r, s);
        let r1_ab = self.bdd.and(r1_a, r1_b);
        let r1 = self.bdd.and(r1_ab, r1_c);
        let imp1 = self.bdd.implies(c1, r1);

        // Row 2: t ≥ 1 ∧ s ≤ 0 ⇒ -(t - 1) ≤ r ≤ 0 ∧ r ≥ s
        let c2 = self.bdd.and(t_ge_1, s_le_0);
        let r2_a = self.le(&one_minus_t, r);
        let r2_b = self.le(r, &zero);
        let r2_c = self.le(s, r);
        let r2_ab = self.bdd.and(r2_a, r2_b);
        let r2 = self.bdd.and(r2_ab, r2_c);
        let imp2 = self.bdd.implies(c2, r2);

        // Row 3: t ≤ -1 ∧ s ≥ 0 ⇒ 0 ≤ r ≤ -t - 1
        let c3 = self.bdd.and(t_le_neg1, s_ge_0);
        let r3_a = self.le(&zero, r);
        let r3_b = self.le(r, &neg_t_minus_1);
        let r3 = self.bdd.and(r3_a, r3_b);
        let imp3 = self.bdd.implies(c3, r3);

        // Row 4: t ≤ -1 ∧ s ≤ 0 ⇒ t + 1 ≤ r ≤ 0
        let c4 = self.bdd.and(t_le_neg1, s_le_0);
        let r4_a = self.le(&t_plus_1, r);
        let r4_b = self.le(r, &zero);
        let r4 = self.bdd.and(r4_a, r4_b);
        let imp4 = self.bdd.implies(c4, r4);

        let a = self.bdd.and(imp1, imp2);
        let b = self.bdd.and(imp3, imp4);
        self.bdd.and(a, b)
    }

    pub fn lemma_formula(&mut self, lemma: &TheoryLemma) -> Formula {
        let mut conj = bdd::TRUE;
        for &(atom_id, polarity) in &lemma.literals {
            let lit = self.bdd.literal(self.first_theory_var + atom_id, polarity);
            conj = self.bdd.and(conj, lit);
        }
        self.bdd.not(conj)
    }

    /// Whether `formula` holds in a model. The truth of a row is worked out
    /// when the formula first asks for it: a formula reads the variables of
    /// one path, and a body has many more rows than that.
    fn holds_in(&self, formula: Formula, truth: &mut Truth) -> bool {
        self.bdd.evaluate_with(formula, |var| {
            if var < self.first_theory_var {
                truth.assignment.get(&var).copied().unwrap_or(false)
            } else {
                let atom = var - self.first_theory_var;
                *truth.atoms[atom]
                    .get_or_insert_with(|| self.theory_atoms[atom].holds(truth.int_model))
            }
        })
    }

    fn complete_bool_model(
        &self,
        assignment: &BTreeMap<usize, bool>,
        int_model: &BTreeMap<TermId, Int>,
    ) -> BTreeMap<usize, bool> {
        let mut full = BTreeMap::new();
        for var in 0..self.first_theory_var {
            full.insert(var, assignment.get(&var).copied().unwrap_or(false));
        }
        for (atom_id, atom) in self.theory_atoms.iter().enumerate() {
            let var = self.first_theory_var + atom_id;
            let holds = atom.holds(int_model);
            full.insert(var, holds);
        }
        full
    }

    /// Decides whether `negated_goal` (`¬F` for [N1], `G ∧ ¬φ` for [N2]) is
    /// unsatisfiable under `Ω` and `Ψ` (`docs/v2/facts.md`, section 7).
    pub fn decide(
        &mut self,
        negated_goal: Formula,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Decision {
        let decision = self.search(negated_goal, visible_vars, in_loop);
        let nodes = self.bdd.nodes_made();
        let made = (nodes - self.counted_nodes) as u64;
        self.counted_nodes = nodes;
        counts::count(|counts| counts.nodes += made);
        decision
    }

    /// Conjoins `formula` with the formula of the search so far. A node that
    /// the diagram grows by is a step of [J6]: a conjunction can be far
    /// larger than what it is made of, and a search that is bounded in its
    /// candidates alone is not bounded in its memory. `None` where the
    /// steps are spent.
    fn conjoin(&mut self, working: Formula, formula: Formula, budget: &mut u64) -> Option<Formula> {
        self.bdd.and_with_budget(working, formula, budget)
    }

    fn search(&mut self, negated_goal: Formula, visible_vars: &[Shown], in_loop: bool) -> Decision {
        self.instantiate_all();
        PROFILE.with_borrow_mut(BTreeMap::clear);
        let made = self.bdd.nodes_made();
        let decision = self.search_twice(negated_goal, visible_vars, in_loop);
        let made = self.bdd.nodes_made() - made;
        if std::env::var_os("VN2_PROFILE").is_some() && made > 200_000 {
            let mut kinds = PROFILE.with_borrow(|p| p.clone().into_iter().collect::<Vec<_>>());
            kinds.sort_by_key(|(_, (_, nodes))| std::cmp::Reverse(*nodes));
            eprintln!(
                "PROFILE {made} nodes, {} terms, {} facts, {} instances: {}",
                self.terms.len(),
                self.facts.len(),
                self.instances.len(),
                kinds
                    .iter()
                    .take(9)
                    .map(|(k, (n, nodes))| format!("{k} {n} {nodes}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
        }
        decision
    }

    fn search_twice(
        &mut self,
        negated_goal: Formula,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Decision {
        counts::count(|counts| counts.queries += 1);
        let mut budget = self.step_limit;
        let allowance = usize::try_from(budget / 16).unwrap_or(usize::MAX);
        let end = self.bdd.nodes_made().saturating_add(allowance);
        let decision =
            self.search_premises(negated_goal, visible_vars, in_loop, &mut budget, Some(end));
        if matches!(decision, Decision::Limit { .. }) && budget > 0 && self.bdd.nodes_made() >= end
        {
            self.search_premises(negated_goal, visible_vars, in_loop, &mut budget, None)
        } else {
            decision
        }
    }

    /// EXPERIMENT: what the premises that join a diagram cost, by kind.
    fn profile(&self, at: usize, nodes: usize) {
        if std::env::var_os("VN2_PROFILE").is_none() {
            return;
        }
        let kind = |id: TermId| {
            let text = format!("{:?}", self.terms[id]);
            text.split([' ', '(', '{'])
                .next()
                .unwrap_or_default()
                .to_string()
        };
        let name = match at.checked_sub(self.facts.len()) {
            None => "fact".to_string(),
            Some(instance) => match &self.instances[instance].name {
                Instance::Term(id) => format!("term {}", kind(*id)),
                Instance::Pair(a, b) => format!("pair {} {}", kind(*a), kind(*b)),
                Instance::Frame { .. } => "frame".to_string(),
                Instance::Extension { .. } => "extension".to_string(),
            },
        };
        PROFILE.with_borrow_mut(|profile| {
            let entry = profile.entry(name).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += nodes;
        });
    }

    /// The premise at the position `at`: the facts come first, then the
    /// instances.
    fn premise(&self, at: usize) -> Formula {
        match at.checked_sub(self.facts.len()) {
            Some(instance) => self.instances[instance].formula,
            None => self.facts[at],
        }
    }

    fn part(&self, at: usize) -> Part {
        match at.checked_sub(self.facts.len()) {
            Some(instance) => Part::Instance(self.instances[instance].name.clone()),
            None => Part::Fact(at),
        }
    }

    /// Follows `formula` through the variables that have a value: a history
    /// atom has that of the candidate, false where it says nothing, and a
    /// row that of `chosen`. Notes in `used` the rows that a premise gave.
    fn follow(
        &self,
        mut formula: Formula,
        assignment: &BTreeMap<usize, bool>,
        chosen: &Chosen,
        used: &mut Vec<usize>,
    ) -> Formula {
        while formula >= 2 {
            let node = self.bdd.node(formula);
            let holds = match node.var.checked_sub(self.first_theory_var) {
                None => assignment.get(&node.var).copied().unwrap_or(false),
                Some(atom) => match chosen.get(&atom) {
                    None => break,
                    Some((holds, from)) => {
                        if from.is_some() {
                            used.push(atom);
                        }
                        *holds
                    }
                },
            };
            formula = if holds { node.high } else { node.low };
        }
        formula
    }

    /// What the premise says of a candidate that has chosen its histories
    /// and some rows.
    fn says(&self, premise: Formula, assignment: &BTreeMap<usize, bool>, chosen: &Chosen) -> Says {
        let mut rows = Vec::new();
        let mut used = Vec::new();
        let mut formula = self.follow(premise, assignment, chosen, &mut used);
        while formula >= 2 {
            let node = self.bdd.node(formula);
            let low = self.follow(node.low, assignment, chosen, &mut used);
            let high = self.follow(node.high, assignment, chosen, &mut used);
            let holds = low == bdd::FALSE;
            if !holds && high != bdd::FALSE {
                return Says::Choice;
            }
            rows.push((node.var - self.first_theory_var, holds));
            formula = if holds { high } else { low };
        }
        match formula {
            bdd::TRUE => Says::Rows(rows, used),
            _ => Says::Never(used),
        }
    }

    /// The premises that gave the rows `atoms`, each with those that it
    /// needed to give them.
    fn behind(chosen: &Chosen, atoms: impl IntoIterator<Item = usize>) -> Vec<usize> {
        let mut open: Vec<usize> = atoms.into_iter().collect();
        let mut seen = HashSet::new();
        let mut premises = Vec::new();
        while let Some(atom) = open.pop() {
            if seen.insert(atom)
                && let Some((_, Some((premise, used)))) = chosen.get(&atom)
            {
                premises.push(*premise);
                open.extend(used);
            }
        }
        premises.sort_unstable();
        premises.dedup();
        premises
    }

    /// Start by adding every failed premise of a model. If that diagram
    /// grows large, retry from the original goal, adding one failed premise
    /// at a time on paths with the fewest selected outcomes, then the fewest
    /// variables. Both attempts spend the same question's steps and can reuse
    /// the lemmas already proved. In either order a model must satisfy all
    /// premises and the kernel checks every part of a proof.
    ///
    /// A premise that leaves a candidate no choice, an equation of its
    /// history, say, or the range of a term, is a few more rows of its
    /// theory check. It joins the diagram once a refutation rests on it.
    fn search_premises(
        &mut self,
        negated_goal: Formula,
        visible_vars: &[Shown],
        in_loop: bool,
        budget: &mut u64,
        node_end: Option<usize>,
    ) -> Decision {
        let mode = units();
        let mut working = negated_goal;
        let mut added = vec![false; self.facts.len() + self.instances.len()];
        let mut added_lemmas = vec![false; self.lemmas.len()];
        // The premises that a model failed, or whose term a row has, and
        // that the diagram does not have.
        let mut taken: Vec<usize> = Vec::new();
        // What the certificate of a yes names, in the order of the search.
        let mut parts = Vec::new();
        let one_at_a_time = node_end.is_none();
        let conjoin = |solver: &mut Solver, left, right, remaining: &mut u64| {
            let node_room = node_end.map_or(*remaining, |end| {
                end.saturating_sub(solver.bdd.nodes_made()) as u64
            });
            let mut share = (*remaining).min(node_room);
            let before = share;
            let result = solver.conjoin(left, right, &mut share);
            *remaining -= before - share;
            result
        };
        let join = |solver: &mut Solver,
                    working: Formula,
                    premises: Vec<usize>,
                    (added, parts): (&mut Vec<bool>, &mut Vec<Part>),
                    budget: &mut u64| {
            let mut working = working;
            for at in premises {
                if !std::mem::replace(&mut added[at], true) {
                    counts::count(|counts| counts.premises += 1);
                    parts.push(solver.part(at));
                    let nodes = solver.bdd.nodes_made();
                    let joined = conjoin(solver, working, solver.premise(at), budget);
                    solver.profile(at, solver.bdd.nodes_made() - nodes);
                    working = joined?;
                }
            }
            Some(working)
        };
        let limit = Decision::Limit {
            steps: self.step_limit,
        };

        for idx in 0..self.structure.len() {
            let Some(both) = conjoin(self, working, self.structure[idx], budget) else {
                return limit;
            };
            working = both;
            parts.push(Part::Structure(idx));
        }

        'search: while let Some(assignment) = if one_at_a_time {
            self.bdd.shortest_witness(working)
        } else {
            self.bdd.witness(working)
        } {
            if *budget == 0 {
                return Decision::Limit {
                    steps: self.step_limit,
                };
            }
            *budget -= 1;
            counts::count(|counts| counts.candidates += 1);
            // The rows that the candidate chose, and those that the taken
            // premises give it, with the premise that gave each.
            let mut chosen: Chosen = assignment
                .iter()
                .filter_map(|(var, &holds)| {
                    Some((var.checked_sub(self.first_theory_var)?, (holds, None)))
                })
                .collect();
            let mut open = taken.clone();
            let mut seen_terms = HashSet::new();
            loop {
                // The instance of every term that the rows mention is taken
                // before they are checked: its range, the band of a
                // quotient, the planes of a product. Without them the rows
                // of a candidate can leave a term unbounded, and the theory
                // check can spend the steps of the question looking for an
                // integer point that the next instance would have excluded
                // or bounded at once (RC35). They are true, and a model
                // fails most of them anyway.
                let mut mentioned = Vec::new();
                for &atom in chosen.keys() {
                    for &term in self.theory_atoms[atom].coeffs.keys() {
                        if seen_terms.insert(term)
                            && let Some(&idx) = self.term_instances.get(&term)
                            && idx < self.instances.len()
                            && !added[self.facts.len() + idx]
                            && !taken.contains(&(self.facts.len() + idx))
                        {
                            mentioned.push(self.facts.len() + idx);
                        }
                    }
                }
                if mode < 2 && !mentioned.is_empty() {
                    let Some(both) =
                        join(self, working, mentioned, (&mut added, &mut parts), budget)
                    else {
                        return limit;
                    };
                    working = both;
                    continue 'search;
                }
                taken.extend(&mentioned);
                open.extend(&mentioned);
                let before = chosen.len();
                let mut left = Vec::new();
                for at in open {
                    if added[at] {
                        continue;
                    }
                    match self.says(self.premise(at), &assignment, &chosen) {
                        Says::Choice => left.push(at),
                        Says::Rows(rows, used) => {
                            for (atom, holds) in rows {
                                chosen.insert(atom, (holds, Some((at, used.clone()))));
                            }
                        }
                        Says::Never(used) => {
                            let mut premises = Self::behind(&chosen, used);
                            premises.push(at);
                            let Some(both) =
                                join(self, working, premises, (&mut added, &mut parts), budget)
                            else {
                                return limit;
                            };
                            working = both;
                            continue 'search;
                        }
                    }
                }
                open = left;
                if chosen.len() == before {
                    break;
                }
            }
            // An instance that leaves a choice for a term of the rows is
            // not waited for: nothing would bound the term (RC35).
            open.retain(|at| {
                at.checked_sub(self.facts.len())
                    .is_some_and(|at| matches!(self.instances[at].name, Instance::Term(_)))
            });
            if !open.is_empty() {
                let Some(both) = join(self, working, open, (&mut added, &mut parts), budget) else {
                    return limit;
                };
                working = both;
                continue 'search;
            }

            for (idx, seen) in added_lemmas.iter_mut().enumerate() {
                if *seen {
                    continue;
                }
                let matches_all = self.lemmas[idx]
                    .literals
                    .iter()
                    .all(|(atom, holds)| chosen.get(atom).is_some_and(|(said, _)| said == holds));
                if matches_all {
                    *seen = true;
                    counts::count(|counts| counts.lemmas_reused += 1);
                    let lemma = self.lemmas[idx].clone();
                    let behind = Self::behind(&chosen, lemma.literals.iter().map(|l| l.0));
                    let lf = self.lemma_formula(&lemma);
                    let Some(both) = conjoin(self, working, lf, budget) else {
                        return limit;
                    };
                    parts.push(Part::Lemma(lemma));
                    let Some(both) = join(self, both, behind, (&mut added, &mut parts), budget)
                    else {
                        return limit;
                    };
                    working = both;
                    continue 'search;
                }
            }

            let candidate_literals: Vec<(usize, bool)> = chosen
                .iter()
                .map(|(&atom, &(holds, _))| (atom, holds))
                .collect();
            let rows: Vec<Row> = candidate_literals
                .iter()
                .map(|&(atom_id, polarity)| {
                    let atom = &self.theory_atoms[atom_id];
                    if polarity {
                        atom.clone()
                    } else {
                        atom.complement()
                    }
                })
                .collect();
            counts::count(|counts| {
                counts.theory_checks += 1;
                counts.rows += rows.len() as u64;
            });
            match lia::solve(&rows, budget) {
                lia::Outcome::Limit => {
                    return Decision::Limit {
                        steps: self.step_limit,
                    };
                }
                lia::Outcome::Unsat { proof, literals } => {
                    counts::count(|counts| counts.refuted += 1);
                    let lemma = TheoryLemma {
                        literals: literals
                            .iter()
                            .map(|index| candidate_literals[*index])
                            .collect(),
                        proof,
                    };
                    let behind = Self::behind(&chosen, lemma.literals.iter().map(|l| l.0));
                    let lf = self.lemma_formula(&lemma);
                    self.lemmas.push(lemma.clone());
                    added_lemmas.push(true);
                    parts.push(Part::Lemma(lemma));
                    let Some(both) = conjoin(self, working, lf, budget) else {
                        return limit;
                    };
                    let Some(both) = join(self, both, behind, (&mut added, &mut parts), budget)
                    else {
                        return limit;
                    };
                    working = both;
                }
                lia::Outcome::Sat(mut int_model) => {
                    counts::count(|counts| counts.models += 1);
                    if let Some(row) = rows.iter().find(|row| !row.holds(&int_model)) {
                        return Decision::Fault(format!(
                            "the theory check gave a model that fails the row {row:?}"
                        ));
                    }
                    self.complete_int_model(&rows, &assignment, &mut int_model);
                    // The completion numbers terms of the rows anew, so the
                    // rows are evaluated again: every premise that the
                    // search has conjoined holds in the model by them.
                    if let Some(row) = rows.iter().find(|row| !row.holds(&int_model)) {
                        return Decision::Fault(format!(
                            "the completed model of a candidate fails the row {row:?}"
                        ));
                    }
                    let mut truth = Truth::new(&assignment, &int_model, self.theory_atoms.len());

                    // The failed premises that leave no choice are rows of
                    // the next check. Where there is none, the first attempt
                    // learns all the failed premises. On a retry, let the
                    // first failure exclude this model before adding a
                    // premise that the next model may satisfy.
                    let mut failed = Vec::new();
                    let before = taken.len();
                    for at in 0..self.facts.len() + self.instances.len() {
                        if added.get(at) == Some(&true)
                            || self.holds_in(self.premise(at), &mut truth)
                        {
                            continue;
                        }
                        if std::env::var("VN2_PROFILE").as_deref() == Ok("2")
                            && let Some(instance) = at.checked_sub(self.facts.len())
                            && let Instance::Extension {
                                left,
                                right,
                                left_fields,
                                right_fields,
                                ..
                            } = &self.instances[instance].name
                        {
                            let named = |id: &TermId| match &self.terms[*id] {
                                AtomTerm::Var { name, .. } => format!("t{id}:{name}"),
                                AtomTerm::Field {
                                    base, field_idx, ..
                                } => format!("t{id}={:?}.{field_idx}", base.as_var()),
                                other => format!("t{id}:{other:?}").chars().take(160).collect(),
                            };
                            let in_rows =
                                |id: &TermId| rows.iter().any(|row| row.coeffs.contains_key(id));
                            let value = |id: &TermId| {
                                format!(
                                    "{}={}{}",
                                    named(id),
                                    int_model.get(id).cloned().unwrap_or_default(),
                                    if in_rows(id) { "*" } else { "" }
                                )
                            };
                            eprintln!(
                                "EXT {} | {} || {} | {}",
                                value(left),
                                left_fields.iter().map(value).collect::<Vec<_>>().join(" "),
                                value(right),
                                right_fields.iter().map(value).collect::<Vec<_>>().join(" ")
                            );
                        }
                        let as_rows = mode > 1 || mode == 1 && at < self.facts.len();
                        let says = self.says(self.premise(at), &assignment, &chosen);
                        if as_rows && !matches!(says, Says::Choice) {
                            taken.push(at);
                        } else if !one_at_a_time || failed.is_empty() {
                            failed.push(at);
                        }
                    }
                    if taken.len() > before && mode != 3 {
                        continue 'search;
                    }
                    if !failed.is_empty() || taken.len() > before {
                        let Some(both) =
                            join(self, working, failed, (&mut added, &mut parts), budget)
                        else {
                            return limit;
                        };
                        working = both;
                        continue 'search;
                    }

                    // [M1]: the query is evaluated in the model before it
                    // is shown: the goal, and every premise, whether the
                    // search added it or not.
                    let holds = self.holds_in(negated_goal, &mut truth)
                        && self
                            .structure
                            .iter()
                            .chain(&self.facts)
                            .all(|premise| self.holds_in(*premise, &mut truth));
                    if !holds {
                        return Decision::Fault(
                            "the model of a counterexample fails the query".to_string(),
                        );
                    }
                    let full_bool_model = self.complete_bool_model(&assignment, &int_model);
                    return match self.build_counterexample(
                        full_bool_model,
                        int_model,
                        visible_vars,
                        in_loop,
                    ) {
                        Ok(cex) => Decision::Refuted(Box::new(cex)),
                        Err(fault) => Decision::Fault(fault),
                    };
                }
            }
        }

        Decision::Proved(Certificate { parts })
    }

    fn build_counterexample(
        &self,
        bool_model: BTreeMap<usize, bool>,
        int_model: BTreeMap<TermId, Int>,
        visible_vars: &[Shown],
        in_loop: bool,
    ) -> Result<Counterexample, String> {
        for (&bdd_var, &polarity) in &bool_model {
            if bdd_var >= self.first_theory_var {
                let atom = &self.theory_atoms[bdd_var - self.first_theory_var];
                if atom.holds(&int_model) != polarity {
                    return Err(format!(
                        "the model of a counterexample disagrees with itself on the row {atom:?}"
                    ));
                }
            }
        }

        let mut history = Vec::new();
        for &idx in &self.history_report_order {
            let (site, alt) = &self.history_names[idx];
            if bool_model.get(&idx).copied().unwrap_or(false) && !site.starts_with('_') {
                history.push((site.clone(), alt.clone()));
            }
        }

        // A name has no value on a history that gave it none.
        let shown = visible_vars.iter().filter(|shown| {
            let holds = |var| bool_model.get(&var).copied().unwrap_or(false);
            !shown.name.starts_with('_') && self.bdd.evaluate_with(shown.on, holds)
        });
        let shown: Vec<&Shown> = shown.collect();
        let mut values = BTreeMap::new();
        for Shown {
            name,
            term: term_id,
            is_bool,
            ..
        } in shown.iter().copied()
        {
            // [M2], [M7]: a name of a data type has no number to show, and
            // the report prints no contents that the model does not have.
            // What the model says of such a name is its length, where the
            // query has one.
            if self
                .term_sorts
                .get(term_id)
                .is_some_and(|sort| !matches!(sort, SortTag::Bool | SortTag::Int))
            {
                let length = self
                    .length_read(*term_id)
                    .and_then(|id| int_model.get(&id).cloned());
                if let Some(length) = length {
                    values.insert(format!("len({name})"), length.to_string());
                }
                continue;
            }
            let val = int_model.get(term_id).cloned().unwrap_or_default();
            let shown = if *is_bool {
                (!val.is_zero()).to_string()
            } else {
                val.to_string()
            };
            values.insert(name.clone(), shown);
        }

        // [M3]: Check if any nonlinear symbol (`Mul`, `Div`, `Rem`) was given
        // an assumed value in `int_model` that differs from the real operation
        // on the model's arguments.
        let mut assumed_remark = None;
        for (id, term) in self.terms.iter().enumerate() {
            let Some(chosen) = int_model.get(&id) else {
                continue;
            };
            match term {
                AtomTerm::Mul { left, right, .. } => {
                    let real = left.eval(&int_model).times(&right.eval(&int_model));
                    if *chosen != real {
                        assumed_remark = Some(
                            "depends on `*`, which the linear logic bounds only by declared intervals"
                                .to_string(),
                        );
                        break;
                    }
                }
                AtomTerm::Total {
                    overflow,
                    op: Arithmetic::Multiply,
                    left,
                    right,
                    ty,
                } => {
                    let usize_max = int_model
                        .get(&self.usize_max_term)
                        .cloned()
                        .unwrap_or_else(|| Int::power_of_two(32).minus(&Int::from_u64(1)));
                    let real = overflow.apply(
                        Arithmetic::Multiply,
                        &left.eval(&int_model),
                        &right.eval(&int_model),
                        *ty,
                        &usize_max,
                    );
                    if *chosen != real {
                        assumed_remark = Some(format!(
                            "depends on `{}`, which the logic bounds only by the range of its type",
                            overflow.glyph(Arithmetic::Multiply)
                        ));
                        break;
                    }
                }
                AtomTerm::Div(s, t) => {
                    let denom = t.eval(&int_model);
                    if let Some((q, _)) = s.eval(&int_model).divide(&denom)
                        && *chosen != q
                    {
                        assumed_remark = Some(
                            "depends on `÷` by a variable, which the linear logic bounds only by sign and magnitude"
                                .to_string(),
                        );
                        break;
                    }
                }
                AtomTerm::Rem(s, t) => {
                    let denom = t.eval(&int_model);
                    if let Some((_, r)) = s.eval(&int_model).divide(&denom)
                        && *chosen != r
                    {
                        assumed_remark = Some(
                            "depends on `mod` by a variable, which the linear logic bounds only by sign and magnitude"
                                .to_string(),
                        );
                        break;
                    }
                }
                _ => {}
            }
        }

        // [M7]: Check if two vectors, strings, or maps have distinct model values
        // although they agree in length and every mentioned element.
        let mut extensionality_note = None;
        let len_for_val = |v: &Int| -> Option<Int> {
            for (tid, term) in self.terms.iter().enumerate() {
                if let AtomTerm::Len(base) = term
                    && base.eval(&int_model) == *v
                {
                    return Some(int_model.get(&tid).cloned().unwrap_or_default());
                }
            }
            None
        };
        let mut idx_entries: Vec<(Int, Int, Int)> = Vec::new();
        for (tid, term) in self.terms.iter().enumerate() {
            if let AtomTerm::Index { base, index, .. } = term {
                idx_entries.push((
                    base.eval(&int_model),
                    index.eval(&int_model),
                    int_model.get(&tid).cloned().unwrap_or_default(),
                ));
            }
        }
        'm7: for (i, first) in shown.iter().enumerate() {
            let (name1, tid1) = (&first.name, first.term);
            let Some(sort1) = self.term_sorts.get(&tid1) else {
                continue;
            };
            if !sort1.is_extensional_collection() {
                continue;
            }
            let val1 = int_model.get(&tid1).cloned().unwrap_or_default();
            for second in &shown[i + 1..] {
                let (name2, tid2) = (&second.name, &second.term);
                if tid1 == *tid2 {
                    continue;
                }
                if self.term_sorts.get(tid2) != Some(sort1) {
                    continue;
                }
                let val2 = int_model.get(tid2).cloned().unwrap_or_default();
                if val1 == val2 {
                    continue;
                }
                let queried_together = bool_model.iter().any(|(&bdd_var, _)| {
                    bdd_var >= self.first_theory_var && {
                        let row = &self.theory_atoms[bdd_var - self.first_theory_var];
                        row.coeffs.contains_key(&tid1) && row.coeffs.contains_key(tid2)
                    }
                });
                if !queried_together {
                    continue;
                }
                let lens_disagree = match (len_for_val(&val1), len_for_val(&val2)) {
                    (Some(l1), Some(l2)) => l1 != l2,
                    _ => false,
                };
                if lens_disagree {
                    continue;
                }
                let mut elem_disagrees = false;
                for (b1, j1, e1) in &idx_entries {
                    if *b1 != val1 {
                        continue;
                    }
                    for (b2, j2, e2) in &idx_entries {
                        if *b2 == val2 && j1 == j2 && e1 != e2 {
                            elem_disagrees = true;
                            break;
                        }
                    }
                    if elem_disagrees {
                        break;
                    }
                }
                if !elem_disagrees {
                    extensionality_note = Some(format!(
                        "the checker cannot conclude `{name1}` and `{name2}` are equal from their length and elements alone"
                    ));
                    break 'm7;
                }
            }
        }

        Ok(Counterexample {
            history,
            values,
            assumed_remark,
            extensionality_note,
            in_loop,
            bool_model,
            int_model,
        })
    }
}

/// [A3]: whether a scalar of the string literal `text` begins at the numeral
/// `index`, or the literal ends there. `None` where the text is no literal
/// or the position no numeral: the theory says nothing of the predicate
/// there. Past the end no scalar begins. The kernel has its own.
fn literal_boundary(terms: &[AtomTerm], text: &LinearTerm, index: &LinearTerm) -> Option<bool> {
    let AtomTerm::StrLit(literal) = terms.get(text.as_var()?)? else {
        return None;
    };
    let position = index.as_constant()?.to_i128()?;
    Some(usize::try_from(position).is_ok_and(|position| literal.is_char_boundary(position)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learning_one_failed_premise_at_a_time_checks_the_whole_model() {
        let mut solver = Solver::new(vec![("a".into(), "yes".into()), ("b".into(), "yes".into())]);
        let a = solver.bdd.variable(0);
        let b = solver.bdd.variable(1);
        solver.add_fact(bdd::TRUE, a);
        solver.add_fact(bdd::TRUE, b);
        solver.instantiate_all();
        let Decision::Refuted(model) =
            solver.search_premises(bdd::TRUE, &[], false, &mut 1000, None)
        else {
            panic!("a model exists");
        };
        assert_eq!(model.bool_model.get(&0), Some(&true));
        assert_eq!(model.bool_model.get(&1), Some(&true));

        let both = solver.bdd.and(a, b);
        let missing = solver.bdd.not(both);
        let Decision::Proved(proof) = solver.search_premises(missing, &[], false, &mut 1000, None)
        else {
            panic!("both facts hold in every model");
        };
        crate::kernel::validate(&solver.query(missing), &proof).expect("a proof of both facts");
        assert!(matches!(
            solver.search_premises(missing, &[], false, &mut 1, None),
            Decision::Limit { .. }
        ));
    }

    #[test]
    fn a_single_conjunction_stops_when_it_spends_the_node_budget() {
        let mut solver = Solver::new(Vec::new());
        let mut even = solver.bdd.variable(8);
        let mut odd = solver.bdd.variable(9);
        for index in (0..4).rev() {
            let x = solver.bdd.variable(2 * index);
            let y = solver.bdd.variable(2 * index + 1);
            even = solver.bdd.iff(x, even);
            odd = solver.bdd.iff(y, odd);
        }
        let before = solver.bdd.nodes_made();
        let mut budget = 3;
        assert_eq!(solver.conjoin(even, odd, &mut budget), None);
        assert_eq!(budget, 0);
        assert_eq!(solver.bdd.nodes_made() - before, 3);

        // Completed subdiagrams from the interrupted operation can be reused.
        let both = solver.conjoin(even, odd, &mut 100).unwrap();
        for assignment in 0u32..1024 {
            let bit = |var: usize| assignment & (1 << var) != 0;
            assert_eq!(
                solver.bdd.evaluate_with(both, bit),
                solver.bdd.evaluate_with(even, bit) && solver.bdd.evaluate_with(odd, bit)
            );
        }
        let mut cached = 1;
        assert_eq!(solver.conjoin(even, odd, &mut cached), Some(both));
        assert_eq!(cached, 1);
        assert_eq!(solver.conjoin(even, odd, &mut 0), None);
    }

    /// RC52: the pairwise instances are made once for each pair of terms, and
    /// a later call walks only the pairs that a new term makes. Walking every
    /// pair again on each call, and skipping those done through a set of the
    /// pairs, made the program of slice-5 seed 1861 take more than ten
    /// seconds with the generator of float-valued maps.
    #[test]
    fn each_pair_of_terms_is_walked_once_across_calls() {
        let mut solver = Solver::new(Vec::new());
        let var = |n: usize| AtomTerm::Var {
            name: format!("x{n}"),
            ty: None,
            is_value_term: false,
        };
        for n in 0..6 {
            solver.intern_term(var(n));
        }
        solver.instantiate_all();
        let first = solver.terms.len() as u64;
        assert_eq!(solver.pair_steps, first * (first - 1) / 2);
        let instances = solver.instances.len();
        solver.instantiate_all();
        assert_eq!(solver.pair_steps, first * (first - 1) / 2);
        assert_eq!(solver.instances.len(), instances);
        solver.intern_term(var(6));
        solver.instantiate_all();
        let second = solver.terms.len() as u64;
        assert_eq!(solver.pair_steps, second * (second - 1) / 2);
    }
}
