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
    kinds: HashMap<FieldAt, FieldKind>,
    /// What [`Solver::settle`] gave. The terms and the values of a name
    /// never change, so neither does the answer.
    settled: RefCell<HashMap<Reading, Component>>,
    /// The components, or lengths of components, of a name with several
    /// values that have their definition ([`Solver::define_component`]).
    defined: HashSet<Reading>,
    /// The lengths that [`Solver::tie_length`] has tied.
    tied: HashSet<TermId>,
}

impl Solver {
    /// The name `id` is each of `values` on the histories beside it, and is
    /// current on no others.
    pub(crate) fn name_stands_for(&mut self, id: TermId, values: Vec<(Formula, LinearTerm)>) {
        self.reads.values.insert(id, values);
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
            self.add_def_linear(bdd::TRUE, own, LinearTerm::var(read));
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
        for (histories, value) in values {
            let there = self.settle(&value, &component.path, length);
            let term = self.component_term(there.clone());
            let term = self.measured(term, length);
            self.define_component(&there, length);
            self.add_def_linear(histories, own, term);
        }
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
    /// asked for, and says how many there were. The premises are the
    /// definitions of the names and no other fact of the body: what this
    /// module stated of a component is left out. A reading that is proved
    /// is a fact for those that rest on it. It holds on the histories on
    /// which its term is current: those of the definitions of a name, and
    /// for a field or a write to an element those of the term it is made
    /// of. For the tests.
    pub(crate) fn prove_readings(&self) -> Result<usize, String> {
        let mut solver = self.clone();
        solver.facts.clear();
        for (guard, id, value) in std::mem::take(&mut solver.definitions) {
            if let (AtomTerm::Var { .. }, DefRhs::Linear(value)) = (&self.terms[id], value) {
                solver.add_def_linear(guard, id, value);
            }
        }
        let readings: Vec<Reading> = self.reads.settled.borrow().keys().cloned().collect();
        let (mut met, mut proved) = (HashMap::new(), 0);
        for reading in readings {
            solver.prove_reading(reading, &mut met, &mut proved)?;
        }
        Ok(proved)
    }

    /// The histories on which the reading is proved.
    fn prove_reading(
        &mut self,
        reading: Reading,
        met: &mut HashMap<Reading, Formula>,
        proved: &mut usize,
    ) -> Result<Formula, String> {
        if let Some(histories) = met.get(&reading) {
            return Ok(*histories);
        }
        let (id, path, length) = reading.clone();
        let Some(found) = self.reads.settled.borrow().get(&reading).cloned() else {
            return Ok(bdd::TRUE);
        };
        let here = Component {
            base: LinearTerm::var(id),
            path: path.clone(),
        };
        if found == here {
            return Ok(bdd::TRUE);
        }
        // Those of the definitions, for a name. Each of its values has to
        // have the reading on all the histories on which it is the value.
        let mut defined = None;
        let mut parts = Vec::new();
        match (&self.terms[id], path.as_slice()) {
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
                parts.push((base.clone(), whole));
            }
            (AtomTerm::StructCtor(_, fields), [first, rest @ ..]) => {
                parts.push((fields[first.1].clone(), rest.to_vec()));
            }
            (AtomTerm::Update { base, .. }, []) => parts.push((base.clone(), Vec::new())),
            _ => {
                let values = self.reads.values.get(&id).cloned().unwrap_or_default();
                let mut histories = bdd::FALSE;
                for (there, value) in values {
                    histories = self.bdd.or(histories, there);
                    parts.push((value, path.clone()));
                }
                defined = Some(histories);
            }
        }
        let mut current = bdd::TRUE;
        for (part, path) in parts {
            if let Some(part) = part.as_var() {
                current = self.prove_reading((part, path, length), met, proved)?;
            }
        }
        let histories = defined.unwrap_or(current);
        let own = self.component_term(here);
        let own = self.measured(own, length);
        let term = self.component_term(found);
        let term = self.measured(term, length);
        let equal = self.eq(&own, &term);
        let differs = self.bdd.not(equal);
        let goal = self.bdd.and(histories, differs);
        match self.decide(goal, &[], false) {
            Decision::Proved(certificate) => {
                Kernel::new().validate(&self.query(goal), &certificate)?;
            }
            Decision::Limit { steps } => {
                return Err(format!("{own:?} as {term:?} takes more than {steps} steps"));
            }
            _ => return Err(format!("{own:?} is not {term:?}")),
        }
        self.add_fact(histories, equal);
        met.insert(reading, histories);
        *proved += 1;
        Ok(histories)
    }
}
