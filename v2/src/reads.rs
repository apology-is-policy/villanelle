//! What a component of a value is, and what its length is, where the text
//! says so of every value that a name can have ([I1], [I9]).
//!
//! A change to a place gives its root a new name, and where histories meet
//! a name gets another one, which stands for the name that each history
//! has ([N5]). A field that none of the changes touched is then the same
//! term on all of those histories, and [I1], which reads a formula once for
//! each name that is current, gives the same formula for each of them. So
//! is the length of a vector of which only elements were changed ([A6]).
//! Without this the search would have to find that out for every
//! combination of the histories that met (RC58).

use crate::bdd::{self, Formula};
use crate::facts::{Decision, DefRhs, Solver};
use crate::kernel::Kernel;
use crate::terms::{AtomTerm, LinearTerm, SortTag, TermId};
use crate::typed::{IntType, StructId, Type};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// A field of a struct, by its position.
pub(crate) type FieldAt = (StructId, usize);

/// A component of a value: the term it is read from, which is no field of
/// another, and the fields on the way to it, the outermost first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Component {
    pub base: LinearTerm,
    pub path: Vec<FieldAt>,
}

/// What a field term says beside its base ([A1], [A4]).
#[derive(Clone, Debug)]
struct FieldKind {
    int_ty: Option<IntType>,
    is_bool: bool,
    sort: Option<SortTag>,
}

/// What was read: the component at the end of a path of fields from a term,
/// or with `true` the length of that component.
type Reading = (TermId, Vec<FieldAt>, bool);

/// The values of the names of this body, and what was read of them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Reads {
    /// The values that a name stands for, one for each history or set of
    /// histories that its definitions tell apart. The name is current on
    /// those histories alone.
    values: HashMap<TermId, Vec<(Formula, LinearTerm)>>,
    /// The names that an operation gave a vector whose length it keeps: the
    /// histories on which the name is current, and the vector as it was.
    kept: HashMap<TermId, (Formula, LinearTerm)>,
    kinds: HashMap<FieldAt, FieldKind>,
    /// What [`Solver::settle`] gave. The terms and the values of a name
    /// never change, so neither does the answer.
    settled: RefCell<HashMap<Reading, Component>>,
    /// The components, or lengths of components, of a name with several
    /// values that have their definition ([`Solver::define_component`]).
    defined: HashSet<Reading>,
    /// The lengths that [`Solver::tie_length`] has tied.
    tied: HashSet<TermId>,
    /// The facts and the definitions that this module stated, by their
    /// positions. The proof of the readings leaves them out.
    stated: HashSet<(usize, usize)>,
}

impl Solver {
    /// The name `id` is each of `values` on the histories beside it, and is
    /// current on no others.
    pub(crate) fn name_stands_for(&mut self, id: TermId, values: Vec<(Formula, LinearTerm)>) {
        self.bound(id, &values);
        self.reads.values.insert(id, values);
    }

    /// The name `id` is a vector as an operation left it that keeps the
    /// length of `before`. It is current on `histories` alone.
    pub(crate) fn length_is_kept(&mut self, id: TermId, histories: Formula, before: &LinearTerm) {
        self.reads.kept.insert(id, (histories, before.clone()));
    }

    /// The term of the field `at` of `base`, with the type `ty`.
    pub(crate) fn read_field(&mut self, base: &LinearTerm, at: FieldAt, ty: &Type) -> LinearTerm {
        let deref = ty.deref_type();
        self.reads.kinds.entry(at).or_insert_with(|| FieldKind {
            int_ty: match deref {
                Type::Int(int) => Some(*int),
                _ => None,
            },
            is_bool: *deref == Type::Bool,
            sort: SortTag::from_type(deref),
        });
        let component = self.settle(base, &[at], false);
        let term = self.component_term(component.clone());
        self.define_component(&component, false);
        term
    }

    /// The term of the length of `of`. A text keeps its own: what is known
    /// of its scalar boundaries is said of the text and of its length
    /// ([E-Text]).
    pub(crate) fn read_length(&mut self, of: &LinearTerm) -> TermId {
        if self.term_sort(of) == Some(&SortTag::String) {
            return self.intern_term(AtomTerm::Len(of.clone()));
        }
        let component = self.settle(of, &[], true);
        let base = self.component_term(component.clone());
        self.define_component(&component, true);
        self.intern_term(AtomTerm::Len(base))
    }

    /// The instance of a write to an element speaks of the length of the
    /// vector as it was ([A6]). It is the length that [`Solver::read_length`]
    /// gives.
    pub(crate) fn tie_length(&mut self, before: &LinearTerm) {
        let read = self.read_length(before);
        let own = self.intern_term(AtomTerm::Len(before.clone()));
        if own != read && self.reads.tied.insert(own) {
            self.state(bdd::TRUE, own, LinearTerm::var(read));
        }
    }

    /// The values of a name that has several say what each of its
    /// components is, and so does the value of a name whose component has
    /// no range of its own. Stated for the component, the search needs no
    /// equality of two structs to find it.
    fn define_component(&mut self, component: &Component, length: bool) {
        if component.path.is_empty() && !length {
            return;
        }
        let Some(id) = component.base.as_var() else {
            return;
        };
        let Some(values) = self.reads.values.get(&id).cloned() else {
            return;
        };
        if !self
            .reads
            .defined
            .insert((id, component.path.clone(), length))
        {
            return;
        }
        let own = self.component_term(component.clone());
        let own = self.measured(own, length);
        let own = own.as_var().expect("a field or a length is a term");
        let mut parts = Vec::new();
        for (histories, value) in values {
            let there = self.settle(&value, &component.path, length);
            let term = self.component_term(there.clone());
            let term = self.measured(term, length);
            self.define_component(&there, length);
            self.state(histories, own, term.clone());
            parts.push((histories, term));
        }
        self.bound(own, &parts);
    }

    /// States on `histories` what a component or a length is.
    fn state(&mut self, histories: Formula, of: TermId, is: LinearTerm) {
        let at = (self.facts.len(), self.definitions.len());
        self.reads.stated.insert(at);
        self.add_def_linear(histories, of, is);
    }

    fn measured(&mut self, term: LinearTerm, length: bool) -> LinearTerm {
        if length {
            LinearTerm::var(self.intern_term(AtomTerm::Len(term)))
        } else {
            term
        }
    }

    /// The position of the length of `of` as [`Solver::read_length`] reads
    /// it, where some formula has asked for it.
    pub(crate) fn length_read(&self, of: TermId) -> Option<TermId> {
        let own = LinearTerm::var(of);
        let component = self.settle(&own, &[], true);
        let mut base = component.base;
        for at in component.path {
            base = LinearTerm::var(self.interned(&self.field_of(base, at))?);
        }
        self.interned(&AtomTerm::Len(base))
            .or_else(|| self.interned(&AtomTerm::Len(own)))
    }

    fn field_of(&self, base: LinearTerm, at: FieldAt) -> AtomTerm {
        let kind = &self.reads.kinds[&at];
        AtomTerm::Field {
            is_value_term: self.is_value_term_linear(&base),
            base,
            struct_id: at.0,
            field_idx: at.1,
            int_ty: kind.int_ty,
            is_bool: kind.is_bool,
        }
    }

    fn component_term(&mut self, component: Component) -> LinearTerm {
        let mut base = component.base;
        for at in component.path {
            let term = self.field_of(base, at);
            let id = self.intern_term(term);
            if let Some(sort) = self.reads.kinds[&at].sort.clone() {
                self.term_sorts.insert(id, sort);
            }
            base = LinearTerm::var(id);
        }
        base
    }

    /// The component of `base` at the end of `path`. With `length` it is a
    /// component of the same length, which can be another vector.
    fn settle(&self, base: &LinearTerm, path: &[FieldAt], length: bool) -> Component {
        let here = || Component {
            base: base.clone(),
            path: path.to_vec(),
        };
        let Some(id) = base.as_var() else {
            return here();
        };
        let key = (id, path.to_vec(), length);
        if let Some(known) = self.reads.settled.borrow().get(&key) {
            return known.clone();
        }
        let found = match (&self.terms[id], path) {
            (
                AtomTerm::Field {
                    base: outer,
                    struct_id,
                    field_idx,
                    ..
                },
                _,
            ) => {
                let mut whole = vec![(*struct_id, *field_idx)];
                whole.extend(path);
                self.settle(outer, &whole, length)
            }
            (AtomTerm::StructCtor(_, fields), [first, rest @ ..]) => {
                self.settle(&fields[first.1], rest, length)
            }
            // [A6]: a write to an element keeps the length.
            (AtomTerm::Update { base: before, .. }, []) if length => self.settle(before, &[], true),
            (_, []) if !length => here(),
            // [B5]: so does an exchange or a block move that hits.
            (_, []) if self.reads.kept.contains_key(&id) => {
                self.settle(&self.reads.kept[&id].1, &[], true)
            }
            _ => self.agreed(id, path, length).unwrap_or_else(here),
        };
        self.reads.settled.borrow_mut().insert(key, found.clone());
        found
    }

    /// The one component that every value of the name `id` has there. One
    /// that has no range of its own is not taken: the field of the name has
    /// the range of its type ([A1]), and a sum that was stored there does
    /// not.
    fn agreed(&self, id: TermId, path: &[FieldAt], length: bool) -> Option<Component> {
        let mut values = self.reads.values.get(&id)?.iter();
        let first = self.settle(&values.next()?.1, path, length);
        let ranged = length
            || first.path.is_empty() && first.base.as_constant().is_some()
            || self.is_value_term_linear(&first.base);
        (ranged && values.all(|(_, value)| self.settle(value, path, length) == first))
            .then_some(first)
    }

    /// Proves each reading that gave another term than the one that was
    /// asked for, and says how many there were ([`ReadingProof`]).
    pub(crate) fn prove_readings(&self) -> Result<usize, String> {
        let (facts, given): (HashSet<_>, HashSet<_>) = self.reads.stated.iter().copied().unzip();
        let without = |stated: &HashSet<usize>, all: usize| {
            let kept = (0..all).filter(|at| !stated.contains(at));
            kept.collect::<Vec<_>>()
        };
        let facts = without(&facts, self.facts.len());
        let given = without(&given, self.definitions.len());
        let given: Vec<_> = given
            .iter()
            .map(|&at| self.definitions[at].clone())
            .collect();
        let mut definitions: HashMap<TermId, Vec<(Formula, LinearTerm)>> = HashMap::new();
        for (guard, id, value) in &given {
            if let (AtomTerm::Var { .. }, DefRhs::Linear(value)) = (&self.terms[*id], value) {
                let values = definitions.entry(*id).or_default();
                values.push((*guard, value.clone()));
            }
        }
        // A bound rests on readings, so no reading may rest on a bound.
        let body = self.unbounded();
        let mut proof = ReadingProof {
            facts: facts.iter().map(|&at| body.facts[at]).collect(),
            solver: body,
            given,
            definitions,
            conditionals: self.conditionals.values().copied().collect(),
            proved: HashMap::new(),
        };
        let readings: Vec<Reading> = self.reads.settled.borrow().keys().cloned().collect();
        for reading in readings {
            proof.prove(reading)?;
        }
        Ok(proof.proved.len())
    }
}

/// The proof of the readings of a body, for the tests. The premises of a
/// reading are the definitions of its name, or what was proved of the term
/// that it is made of. No fact that this module stated is among them.
struct ReadingProof {
    solver: Solver,
    /// The facts of the body and its definitions, without those that this
    /// module stated.
    facts: Vec<Formula>,
    given: Vec<(Formula, TermId, DefRhs)>,
    /// What each name was defined as.
    definitions: HashMap<TermId, Vec<(Formula, LinearTerm)>>,
    /// The names of conditional terms.
    conditionals: HashSet<TermId>,
    /// The readings that are proved: the histories on which each holds,
    /// and what it says there.
    proved: HashMap<Reading, (Formula, Formula)>,
}

impl ReadingProof {
    /// A reading holds on the histories on which its term is current. For
    /// a name these are the histories of its definitions, and each value of
    /// the name has to have the reading on all the histories on which it is
    /// the value, but for those that the facts of the body exclude: a value
    /// is read where the checker has proved that it is there ([N2]). For a
    /// field, a constructor term or a write to an element they are those of
    /// the term it is made of, and for a conditional those of the branch
    /// that is taken.
    fn prove(&mut self, reading: Reading) -> Result<(Formula, Formula), String> {
        if let Some(known) = self.proved.get(&reading) {
            return Ok(*known);
        }
        let (id, path, length) = reading.clone();
        let here = Component {
            base: LinearTerm::var(id),
            path: path.clone(),
        };
        let found = self.solver.reads.settled.borrow().get(&reading).cloned();
        let Some(found) = found.filter(|found| *found != here) else {
            return Ok((bdd::TRUE, bdd::TRUE));
        };
        let mut parts = Vec::new();
        // What the contract of the operation says of its vector.
        let mut kept = None;
        match (&self.solver.terms[id], path.as_slice()) {
            (
                AtomTerm::Field {
                    base,
                    struct_id,
                    field_idx,
                    ..
                },
                _,
            ) => {
                let mut whole = vec![(*struct_id, *field_idx)];
                whole.extend(&path);
                parts.push((bdd::TRUE, base.clone(), whole));
            }
            (AtomTerm::StructCtor(_, fields), [first, rest @ ..]) => {
                parts.push((bdd::TRUE, fields[first.1].clone(), rest.to_vec()));
            }
            (AtomTerm::Update { base, .. }, []) => {
                parts.push((bdd::TRUE, base.clone(), Vec::new()));
            }
            _ if length && path.is_empty() && self.solver.reads.kept.contains_key(&id) => {
                let (there, before) = self.solver.reads.kept[&id].clone();
                let raw = |solver: &mut Solver, of: &LinearTerm| solver.measured(of.clone(), true);
                let own = raw(&mut self.solver, &here.base);
                let was = raw(&mut self.solver, &before);
                kept = Some((there, self.solver.eq(&own, &was)));
                parts.push((there, before, Vec::new()));
            }
            _ => {
                let values = self.definitions.get(&id).cloned().unwrap_or_default();
                for (there, value) in values {
                    parts.push((there, value, path.clone()));
                }
                // Otherwise there would be nothing to prove.
                if parts.is_empty() {
                    return Err(format!("{:?} has no value to read", self.solver.terms[id]));
                }
            }
        }
        let is_name = matches!(self.solver.terms[id], AtomTerm::Var { .. })
            && !self.conditionals.contains(&id);
        let mut histories = bdd::FALSE;
        let mut premises = Vec::from_iter(kept);
        for (there, part, path) in parts {
            let mut current = there;
            if let Some(part) = part.as_var() {
                let (holds, says) = self.prove((part, path, length))?;
                premises.push((holds, says));
                if is_name {
                    let never = self.solver.bdd.minus(there, holds);
                    self.exclude(never).map_err(|error| {
                        format!("a value of {:?}: {error}", self.solver.terms[id])
                    })?;
                    premises.push((never, bdd::FALSE));
                } else {
                    current = self.solver.bdd.and(there, holds);
                }
            }
            histories = self.solver.bdd.or(histories, current);
        }
        let solver = &mut self.solver;
        solver.facts.clear();
        solver.definitions.clear();
        for (holds, says) in premises {
            solver.add_fact(holds, says);
        }
        for (guard, value) in self.definitions.get(&id).cloned().unwrap_or_default() {
            solver.add_def_linear(guard, id, value);
        }
        let own = solver.component_term(here);
        let own = solver.measured(own, length);
        let term = solver.component_term(found);
        let term = solver.measured(term, length);
        let equal = solver.eq(&own, &term);
        let differs = solver.bdd.not(equal);
        let goal = solver.bdd.and(histories, differs);
        let shown = |of: &LinearTerm| match of.as_var() {
            Some(id) => format!("{id} = {:?}", solver.terms[id]),
            None => format!("{of:?}"),
        };
        let what = format!("{} read as {}", shown(&own), shown(&term));
        prove_without_model(solver, goal).map_err(|error| format!("{what}: {error}"))?;
        self.proved.insert(reading, (histories, equal));
        Ok((histories, equal))
    }

    /// Proves from the facts of the body that a run has none of `histories`.
    fn exclude(&mut self, histories: Formula) -> Result<(), String> {
        if histories == bdd::FALSE {
            return Ok(());
        }
        self.solver.facts.clone_from(&self.facts);
        self.solver.definitions.clone_from(&self.given);
        prove_without_model(&mut self.solver, histories)
            .map_err(|error| format!("is read where it may not be: {error}"))
    }
}

/// Proves with the solver, and validates in the kernel, that `goal` has no
/// model.
pub(crate) fn prove_without_model(solver: &mut Solver, goal: Formula) -> Result<(), String> {
    match solver.decide(goal, &[], false) {
        Decision::Proved(certificate) => Kernel::new().validate(&solver.query(goal), &certificate),
        Decision::Limit { steps } => Err(format!("past {steps} steps")),
        Decision::Refuted(_) => Err("is not so".to_string()),
        Decision::Fault(fault) => Err(fault),
    }
}

/// The proof of the readings has to fail for a reading that is not so.
#[cfg(test)]
mod tests {
    use super::*;

    const COUNT: FieldAt = (0, 0);

    /// A body with the rows `a` and `b`, of which nothing is known.
    fn body() -> (Solver, LinearTerm, LinearTerm) {
        let mut solver = Solver::new(Vec::new());
        let (a, b) = (row(&mut solver, "a"), row(&mut solver, "b"));
        for row in [&a, &b] {
            solver.read_field(row, COUNT, &Type::Int(IntType::U8));
        }
        (solver, a, b)
    }

    fn row(solver: &mut Solver, name: &str) -> LinearTerm {
        let id = solver.fresh_var(name.to_string(), None, false);
        solver.register_sort(id, &Type::Struct(0, "row".to_string()));
        LinearTerm::var(id)
    }

    /// The name `x` with a value on each of some histories.
    fn name(solver: &mut Solver, values: &[(Formula, &LinearTerm)]) -> LinearTerm {
        let x = row(solver, "x");
        for (histories, value) in values {
            solver.add_def_linear(*histories, x.as_var().unwrap(), (*value).clone());
        }
        x
    }

    /// Says that the count of `x` was read as that of `of`.
    fn claim(solver: &Solver, x: &LinearTerm, of: &LinearTerm) {
        let found = Component {
            base: of.clone(),
            path: vec![COUNT],
        };
        let reading = (x.as_var().unwrap(), vec![COUNT], false);
        solver.reads.settled.borrow_mut().insert(reading, found);
    }

    fn refused(solver: &Solver, because: &str) {
        let error = solver.prove_readings().expect_err("a false reading");
        assert!(error.contains(because), "{error}");
    }

    #[test]
    fn a_reading_that_one_value_does_not_have_is_not_proved_rc58() {
        let (mut solver, a, b) = body();
        let left = solver.bdd.variable(0);
        let right = solver.bdd.not(left);
        let x = name(&mut solver, &[(left, &a), (right, &b)]);
        claim(&solver, &x, &a);
        refused(&solver, "is not so");

        // With `b := a` it is so, but nothing says that `b` was read.
        solver.add_def_linear(bdd::TRUE, b.as_var().unwrap(), a.clone());
        refused(&solver, "is not so");
        claim(&solver, &b, &a);
        assert_eq!(solver.prove_readings(), Ok(2));
    }

    #[test]
    fn a_reading_of_a_name_without_a_value_is_not_proved_rc58() {
        let (mut solver, a, _) = body();
        let x = row(&mut solver, "x");
        claim(&solver, &x, &a);
        refused(&solver, "has no value to read");

        // `x` has a value on some histories, and `y` is `x` on all of them.
        let there = solver.bdd.variable(0);
        solver.add_def_linear(there, x.as_var().unwrap(), a.clone());
        let y = name(&mut solver, &[(bdd::TRUE, &x)]);
        claim(&solver, &y, &a);
        refused(&solver, "is read where it may not be");

        // What this module stated is no reason: here it says that a name has
        // two counts at once.
        let z = row(&mut solver, "z");
        let counts = [1, 2].map(|count| {
            let one = AtomTerm::StructCtor(0, vec![LinearTerm::from_i128(count)]);
            (bdd::TRUE, LinearTerm::var(solver.intern_term(one)))
        });
        solver.name_stands_for(z.as_var().unwrap(), counts.to_vec());
        solver.read_field(&z, COUNT, &Type::Int(IntType::U8));
        refused(&solver, "is read where it may not be");

        // A fact of the body is one.
        solver.add_fact(bdd::TRUE, there);
        assert_eq!(solver.prove_readings(), Ok(4));
    }

    #[test]
    fn a_definition_of_the_body_excludes_histories_of_a_reading_rc58() {
        let (mut solver, a, _) = body();
        let n = solver.fresh_var("n".to_string(), None, false);
        let there = solver.le(&LinearTerm::var(n), &LinearTerm::from_i128(3));
        let x = name(&mut solver, &[(there, &a)]);
        let y = name(&mut solver, &[(bdd::TRUE, &x)]);
        claim(&solver, &x, &a);
        claim(&solver, &y, &a);
        refused(&solver, "is read where it may not be");

        // The proof for `x` rests on the definitions of `x` alone, and the next
        // question takes those of the body again.
        solver.add_def_linear(bdd::TRUE, n, LinearTerm::from_i128(3));
        assert_eq!(solver.prove_readings(), Ok(2));
    }
}
