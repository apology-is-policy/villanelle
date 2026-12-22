//! Model completion: the values of the terms that a candidate leaves open,
//! and of the terms whose values have no arithmetic
//! (`docs/v2/facts.md`, section 7, the note on the search of the crate).
//!
//! The theory check answers a candidate with integers for the terms of its
//! rows. Every premise and every instance is then evaluated in that model,
//! and what the model fails is added to the search. A model that fails an
//! instance for no reason of the program costs a premise, its rows and the
//! lemmas about them, so the completion makes the model as real values are:
//! a quotient is the quotient of its operands, a constructor term is its
//! content, two constructor terms are one value exactly where their contents
//! are, and a vector with one element written is the vector before the write
//! but for that element. Nothing here decides an answer: a model is what the
//! premises and the instances hold in, and they are all evaluated after it.

use super::{DefRhs, Solver, Truth};
use crate::int::Int;
use crate::terms::{AtomTerm, LinearTerm, Row, SortTag, TermId};
use crate::typed::{StructId, VariantId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What a value of a sort without arithmetic is made of in a model: its
/// constructor and the values of the arguments.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Content {
    Struct(StructId, Vec<Int>),
    Variant(VariantId, usize, Vec<Int>),
    /// The type of the elements, and the elements.
    Vector(String, Vec<Int>),
    Text(String),
    /// The types of the keys and of the values.
    EmptyMap(String, String),
    Written(Write),
}

/// What a write makes of a vector: the vector before it, the position, and
/// the element there after it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Write {
    vector: Int,
    index: Int,
    value: Int,
}

/// A part of a vector or a map that a term can name.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Slot {
    Len,
    Element(Int),
}

/// The numbers of the contents that no row of the candidate speaks of. A
/// model is a structure of [J1]: a value of a sort without arithmetic is a
/// number that says only which value it is. A content has one number, and
/// the numbers are beyond those of the classes of a candidate.
struct Contents {
    made: HashMap<Content, Int>,
}

impl Contents {
    fn number(&mut self, known: &HashMap<Content, Int>, content: Content) -> Int {
        if let Some(value) = known.get(&content) {
            return value.clone();
        }
        let next = Int::power_of_two(96).plus(&Int::from_u64(self.made.len() as u64));
        self.made.entry(content).or_insert(next).clone()
    }
}

/// The terms of a candidate whose values have no arithmetic: the rows
/// say of them only that two are equal, or which of two is the smaller.
struct Symbolic {
    /// The terms that the rows make equal, each class in the order of the
    /// terms, and the classes in the order of their first terms.
    classes: Vec<Vec<TermId>>,
    /// `low ≤ high` between two classes, or `low < high` where the flag is
    /// set.
    order: Vec<(usize, usize, bool)>,
}

/// What the terms of the candidate's rows fix of the symbols: the number of
/// a content, the constructor term or the variant constructor behind a
/// number, and the field, the length, the elements and the tag of a number.
/// The first term in the order of the terms speaks for the others.
#[derive(Default)]
struct Fixed {
    known: HashMap<Content, Int>,
    structs: HashMap<(StructId, Int), TermId>,
    ctors: HashMap<(VariantId, Int), usize>,
    fields: HashMap<(StructId, usize, Int), Int>,
    slots: HashMap<(Int, Slot), Int>,
    /// The write that made the vector of a number.
    writes: HashMap<Int, Write>,
    tags: HashMap<(VariantId, Int), Int>,
}

impl Fixed {
    /// The vector whose slot is that of `vector`, where a write made
    /// `vector` and left the slot as it was.
    fn before(&self, vector: &Int, slot: &Slot) -> Option<Int> {
        let write = self.writes.get(vector)?;
        let is_written = matches!(slot, Slot::Element(index) if *index == write.index);
        (!is_written).then(|| write.vector.clone())
    }

    /// Notes the value of a slot of a vector, and of every vector before it
    /// that has the same slot. A row that makes a vector a write of itself
    /// has no first one, so the steps are counted.
    fn say(&mut self, mut vector: Int, slot: &Slot, value: &Int) {
        for _ in 0..=self.writes.len() {
            let key = (vector.clone(), slot.clone());
            self.slots.entry(key).or_insert_with(|| value.clone());
            match self.before(&vector, slot) {
                Some(earlier) => vector = earlier,
                None => break,
            }
        }
    }

    /// The value of a slot of a vector, as it is said of the vector, of one
    /// before it that has the same slot, or by the write between them.
    fn slot(&self, mut vector: Int, slot: &Slot) -> Option<Int> {
        for _ in 0..=self.writes.len() {
            if let Some(value) = self.slots.get(&(vector.clone(), slot.clone())) {
                return Some(value.clone());
            }
            match self.before(&vector, slot) {
                Some(earlier) => vector = earlier,
                None => return Some(self.writes.get(&vector)?.value.clone()),
            }
        }
        None
    }

    /// Notes the length and the elements of a vector literal.
    fn say_literal(&mut self, vector: &Int, items: &[LinearTerm], model: &BTreeMap<TermId, Int>) {
        self.say(
            vector.clone(),
            &Slot::Len,
            &Int::from_u64(items.len() as u64),
        );
        for (index, item) in (0..).zip(items) {
            let slot = Slot::Element(Int::from_u64(index));
            self.say(vector.clone(), &slot, &item.eval(model));
        }
    }
}

fn eval_all(terms: &[LinearTerm], model: &BTreeMap<TermId, Int>) -> Vec<Int> {
    terms.iter().map(|term| term.eval(model)).collect()
}

/// The root of `item` in a forest of classes.
fn root(parent: &mut [usize], mut item: usize) -> usize {
    while parent[item] != item {
        parent[item] = parent[parent[item]];
        item = parent[item];
    }
    item
}

impl Solver {
    fn content_of(&self, id: TermId, model: &BTreeMap<TermId, Int>) -> Option<Content> {
        match &self.terms[id] {
            AtomTerm::StructCtor(sid, args) => Some(Content::Struct(*sid, eval_all(args, model))),
            AtomTerm::VariantCtor {
                variant_id,
                ctor_idx,
                fields,
                ..
            } => Some(Content::Variant(
                *variant_id,
                *ctor_idx,
                eval_all(fields, model),
            )),
            AtomTerm::VecLit(element, items) => {
                Some(Content::Vector(element.clone(), eval_all(items, model)))
            }
            AtomTerm::EmptyMap(key, value) => Some(Content::EmptyMap(key.clone(), value.clone())),
            AtomTerm::StrLit(text) => Some(Content::Text(text.clone())),
            AtomTerm::Update { base, index, value } => Some(Content::Written(Write {
                vector: base.eval(model),
                index: index.eval(model),
                value: value.eval(model),
            })),
            // A struct of which every field is a term is made of them, as
            // [A4] says.
            _ => {
                let (struct_id, named) = self.whole.get(&id)?;
                let value = |field| model.get(field).cloned().unwrap_or_default();
                let fields = named.iter().map(value).collect();
                Some(Content::Struct(*struct_id, fields))
            }
        }
    }

    /// Whether the values of a term have no arithmetic, as far as its form
    /// or the sort that the checker wrote beside it says.
    fn has_no_arithmetic(&self, id: TermId) -> bool {
        matches!(
            self.terms[id],
            AtomTerm::StructCtor(_, _)
                | AtomTerm::VariantCtor { .. }
                | AtomTerm::VecLit(_, _)
                | AtomTerm::EmptyMap(_, _)
                | AtomTerm::StrLit(_)
                | AtomTerm::Update { .. }
        ) || matches!(
            self.term_sorts.get(&id),
            Some(
                SortTag::String
                    | SortTag::Struct(_)
                    | SortTag::Variant(_)
                    | SortTag::Resource(_)
                    | SortTag::Outcome(_)
                    | SortTag::Vector(_)
                    | SortTag::Map(_, _)
                    | SortTag::Tasks(_)
                    | SortTag::Float(_)
            )
        )
    }

    /// The terms of the candidate's rows whose values have no arithmetic.
    /// A row `s - t ≤ 0` or `s - t ≤ -1` links two terms. Terms that such
    /// rows link, of which one is without arithmetic by its form or sort
    /// and none stands in a row of another form, are taken together.
    fn symbolic(&self, rows: &[Row]) -> Symbolic {
        let zero = Int::zero();
        let one = Int::from_u64(1);
        let minus_one = one.negate();
        let mut links: Vec<(TermId, TermId, bool)> = Vec::new();
        let mut mixed: BTreeSet<TermId> = BTreeSet::new();
        for row in rows {
            let strict = row.rhs == minus_one;
            let mut link = None;
            if row.coeffs.len() == 2 && (strict || row.rhs == zero) {
                let mut pair = row.coeffs.iter();
                if let (Some((first, by_first)), Some((second, by_second))) =
                    (pair.next(), pair.next())
                {
                    if *by_first == one && *by_second == minus_one {
                        link = Some((*first, *second, strict));
                    } else if *by_first == minus_one && *by_second == one {
                        link = Some((*second, *first, strict));
                    }
                }
            }
            match link {
                Some(link) => links.push(link),
                None => mixed.extend(row.coeffs.keys().copied()),
            }
        }
        let mut symbolic = Symbolic {
            classes: Vec::new(),
            order: Vec::new(),
        };
        if links.is_empty() {
            return symbolic;
        }

        let mut index: BTreeMap<TermId, usize> = BTreeMap::new();
        for (low, high, _) in &links {
            let next = index.len();
            index.entry(*low).or_insert(next);
            let next = index.len();
            index.entry(*high).or_insert(next);
        }
        // The terms that the rows link, and among them those that the rows
        // make equal: `s ≤ t` with `t ≤ s`.
        let mut linked: Vec<usize> = (0..index.len()).collect();
        let mut equal: Vec<usize> = (0..index.len()).collect();
        let weak: BTreeSet<(TermId, TermId)> = links
            .iter()
            .filter(|(_, _, strict)| !strict)
            .map(|(low, high, _)| (*low, *high))
            .collect();
        for (low, high, strict) in &links {
            let (a, b) = (index[low], index[high]);
            let (ra, rb) = (root(&mut linked, a), root(&mut linked, b));
            linked[ra.max(rb)] = ra.min(rb);
            if !strict && weak.contains(&(*high, *low)) {
                let (ra, rb) = (root(&mut equal, a), root(&mut equal, b));
                equal[ra.max(rb)] = ra.min(rb);
            }
        }
        let mut seeded = vec![false; index.len()];
        let mut spoiled = vec![false; index.len()];
        for (&term, &at) in &index {
            let group = root(&mut linked, at);
            if self.has_no_arithmetic(term) {
                seeded[group] = true;
            }
            if mixed.contains(&term) {
                spoiled[group] = true;
            }
        }

        let mut class_of: BTreeMap<usize, usize> = BTreeMap::new();
        let mut class_of_term: BTreeMap<TermId, usize> = BTreeMap::new();
        for (&term, &at) in &index {
            let group = root(&mut linked, at);
            if !seeded[group] || spoiled[group] {
                continue;
            }
            let class = root(&mut equal, at);
            let next = symbolic.classes.len();
            let class = *class_of.entry(class).or_insert(next);
            if class == next {
                symbolic.classes.push(Vec::new());
            }
            symbolic.classes[class].push(term);
            class_of_term.insert(term, class);
        }
        for (low, high, strict) in &links {
            if let (Some(&low), Some(&high)) = (class_of_term.get(low), class_of_term.get(high))
                && (low != high || *strict)
            {
                symbolic.order.push((low, high, *strict));
            }
        }
        symbolic
    }

    /// Gives the classes of `symbolic` their numbers: one number for the
    /// classes of one content where the rows allow that, a number of its
    /// own for every other class, and the numbers in an order that the rows
    /// of the candidate hold in. Where the rows order two classes of one
    /// content, every class has its own number. Returns whether a value
    /// changed.
    fn number_symbolic(&self, symbolic: &Symbolic, model: &mut BTreeMap<TermId, Int>) -> bool {
        if symbolic.classes.is_empty() {
            return false;
        }
        let mut merged_of: Vec<usize> = Vec::with_capacity(symbolic.classes.len());
        let mut by_content: HashMap<Content, usize> = HashMap::new();
        let mut merged = 0;
        for members in &symbolic.classes {
            let content = members.iter().find_map(|id| self.content_of(*id, model));
            let group = match content {
                Some(content) => *by_content.entry(content).or_insert_with(|| {
                    merged += 1;
                    merged - 1
                }),
                None => {
                    merged += 1;
                    merged - 1
                }
            };
            merged_of.push(group);
        }

        'attempt: for by_content in [true, false] {
            let count = if by_content {
                merged
            } else {
                symbolic.classes.len()
            };
            let group = |class: usize| {
                if by_content { merged_of[class] } else { class }
            };
            let mut after: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
            let mut waits = vec![0usize; count];
            for &(low, high, strict) in &symbolic.order {
                let (low, high) = (group(low), group(high));
                if low == high {
                    if strict {
                        continue 'attempt;
                    }
                } else if after[low].insert(high) {
                    waits[high] += 1;
                }
            }
            let mut ready: BTreeSet<usize> = (0..count).filter(|at| waits[*at] == 0).collect();
            let mut place = vec![0usize; count];
            let mut placed = 0;
            while let Some(at) = ready.pop_first() {
                place[at] = placed;
                placed += 1;
                for &next in &after[at] {
                    waits[next] -= 1;
                    if waits[next] == 0 {
                        ready.insert(next);
                    }
                }
            }
            if placed < count {
                continue;
            }
            let base = Int::power_of_two(95);
            let mut changed = false;
            for (class, members) in symbolic.classes.iter().enumerate() {
                let value = base.plus(&Int::from_u64(place[group(class)] as u64));
                for id in members {
                    if model.get(id) != Some(&value) {
                        model.insert(*id, value.clone());
                        changed = true;
                    }
                }
            }
            return changed;
        }
        false
    }

    fn fixed(&self, constrained: &HashSet<TermId>, model: &BTreeMap<TermId, Int>) -> Fixed {
        let mut fixed = Fixed::default();
        // Every write that has a number, also from the round before: what
        // the rows say of a vector they say of those before it.
        for id in 0..self.terms.len() {
            if let Some(number) = model.get(&id)
                && let AtomTerm::Update { .. } = self.terms[id]
                && let Some(Content::Written(write)) = self.content_of(id, model)
            {
                fixed.writes.entry(number.clone()).or_insert(write);
            }
        }
        for (id, term) in self.terms.iter().enumerate() {
            if !constrained.contains(&id) {
                continue;
            }
            let value = model.get(&id).cloned().unwrap_or_default();
            if let Some(content) = self.content_of(id, model) {
                fixed.known.entry(content).or_insert_with(|| value.clone());
            }
            match term {
                AtomTerm::StructCtor(sid, _) => {
                    fixed.structs.entry((*sid, value)).or_insert(id);
                }
                AtomTerm::VariantCtor {
                    variant_id,
                    ctor_idx,
                    ..
                } => {
                    fixed.ctors.entry((*variant_id, value)).or_insert(*ctor_idx);
                }
                AtomTerm::VecLit(_, items) => fixed.say_literal(&value, items, model),
                AtomTerm::EmptyMap(_, _) => fixed.say(value, &Slot::Len, &Int::zero()),
                AtomTerm::Field {
                    base,
                    struct_id,
                    field_idx,
                    ..
                } => {
                    fixed
                        .fields
                        .entry((*struct_id, *field_idx, base.eval(model)))
                        .or_insert(value);
                }
                AtomTerm::Len(base) => fixed.say(base.eval(model), &Slot::Len, &value),
                AtomTerm::Index { base, index, .. } => {
                    let slot = Slot::Element(index.eval(model));
                    fixed.say(base.eval(model), &slot, &value);
                }
                AtomTerm::VariantTag {
                    base, variant_id, ..
                } => {
                    fixed
                        .tags
                        .entry((*variant_id, base.eval(model)))
                        .or_insert(value);
                }
                _ => {}
            }
        }
        fixed
    }

    /// Completes the model that the theory check gave for the rows of a
    /// candidate, which are `rows` as they hold.
    pub(super) fn complete_int_model(
        &self,
        rows: &[Row],
        assignment: &BTreeMap<usize, bool>,
        int_model: &mut BTreeMap<TermId, Int>,
    ) {
        let mut constrained = HashSet::new();
        for row in rows {
            for &var in row.coeffs.keys() {
                constrained.insert(var);
            }
        }
        let u32_max = Int::power_of_two(32).minus(&Int::from_u64(1));
        let zero = Int::zero();
        let symbolic = self.symbolic(rows);
        let mut contents = Contents {
            made: HashMap::new(),
        };

        // A name of a sort without arithmetic that no row of the candidate
        // speaks of is a value of its own, as a fresh name of [J1] may be:
        // two such names are not one value, and an instance of [S5] over
        // them holds because its premise is false. Before, every such name
        // was zero, so that `len` of two versions of a task set with
        // different counts failed [S5], for every two versions (RC34). A
        // definition below, or the content of a struct named by its fields,
        // still makes a name the value it says.
        let apart = Int::power_of_two(97);
        for (id, term) in self.terms.iter().enumerate() {
            if !constrained.contains(&id)
                && matches!(term, AtomTerm::Var { .. })
                && self.has_no_arithmetic(id)
            {
                int_model.insert(id, apart.plus(&Int::from_u64(id as u64)));
            }
        }

        for _ in 0..8 {
            let mut changed = self.number_symbolic(&symbolic, int_model);
            let mut fixed = self.fixed(&constrained, int_model);

            for (id, term) in self.terms.iter().enumerate() {
                if constrained.contains(&id) {
                    continue;
                }
                let val = match term {
                    AtomTerm::UsizeMax => Some(u32_max.clone()),
                    AtomTerm::DivConst(t, k) => {
                        Some(t.eval(int_model).divide(k).map_or(Int::zero(), |p| p.0))
                    }
                    AtomTerm::Div(s, t) => Some(
                        s.eval(int_model)
                            .divide(&t.eval(int_model))
                            .map_or(Int::zero(), |p| p.0),
                    ),
                    AtomTerm::Rem(s, t) => Some(
                        s.eval(int_model)
                            .divide(&t.eval(int_model))
                            .map_or(Int::zero(), |p| p.1),
                    ),
                    AtomTerm::Mul { left, right, .. } => {
                        Some(left.eval(int_model).times(&right.eval(int_model)))
                    }
                    // [A11]: the value that the operator gives its operands.
                    AtomTerm::Total {
                        overflow,
                        op,
                        left,
                        right,
                        ty,
                    } => {
                        let usize_max = int_model
                            .get(&self.usize_max_term)
                            .cloned()
                            .unwrap_or_else(|| u32_max.clone());
                        Some(overflow.apply(
                            *op,
                            &left.eval(int_model),
                            &right.eval(int_model),
                            *ty,
                            &usize_max,
                        ))
                    }
                    AtomTerm::Len(base) => base
                        .as_var()
                        .and_then(|bid| match &self.terms[bid] {
                            AtomTerm::VecLit(_, items) => Some(Int::from_u64(items.len() as u64)),
                            AtomTerm::EmptyMap(_, _) => Some(Int::zero()),
                            _ => None,
                        })
                        .or_else(|| fixed.slot(base.eval(int_model), &Slot::Len)),
                    AtomTerm::VariantTag {
                        base, variant_id, ..
                    } => base
                        .as_var()
                        .and_then(|bid| match &self.terms[bid] {
                            AtomTerm::VariantCtor { ctor_idx, .. } => Some(*ctor_idx),
                            _ => None,
                        })
                        .or_else(|| {
                            fixed
                                .ctors
                                .get(&(*variant_id, base.eval(int_model)))
                                .copied()
                        })
                        .map(|ctor| Int::from_u64(ctor as u64))
                        .or_else(|| {
                            fixed
                                .tags
                                .get(&(*variant_id, base.eval(int_model)))
                                .cloned()
                        }),
                    // A constructor term is the number of its content.
                    AtomTerm::StructCtor(sid, _) => {
                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        fixed.structs.entry((*sid, value.clone())).or_insert(id);
                        Some(value)
                    }
                    AtomTerm::VariantCtor {
                        variant_id,
                        ctor_idx,
                        ..
                    } => {
                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        fixed
                            .ctors
                            .entry((*variant_id, value.clone()))
                            .or_insert(*ctor_idx);
                        Some(value)
                    }
                    AtomTerm::VecLit(_, items) => {
                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        fixed.say_literal(&value, items, int_model);
                        Some(value)
                    }
                    AtomTerm::EmptyMap(_, _) => {
                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        fixed.say(value.clone(), &Slot::Len, &zero);
                        Some(value)
                    }
                    AtomTerm::Update { .. } => {
                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        if let Some(Content::Written(write)) = self.content_of(id, int_model) {
                            fixed.writes.entry(value.clone()).or_insert(write);
                        }
                        Some(value)
                    }
                    // An element is what the vector of that number has at
                    // that position, and of a vector of which nothing says
                    // it, what the first term that names it is.
                    AtomTerm::Index { base, index, .. } => {
                        let vector = base.eval(int_model);
                        let slot = Slot::Element(index.eval(int_model));
                        let known = fixed.slot(vector.clone(), &slot);
                        Some(known.unwrap_or_else(|| {
                            let own = self.own_value(id, &mut contents, &fixed, int_model);
                            fixed.say(vector, &slot, &own);
                            own
                        }))
                    }
                    AtomTerm::StrLit(_) => {
                        Some(self.number_of(id, &mut contents, &fixed, int_model))
                    }
                    // A field of a number that a constructor term has is the
                    // argument of that term; of any other number, what the
                    // first field term of that number is.
                    AtomTerm::Field {
                        base,
                        struct_id,
                        field_idx,
                        ..
                    } => {
                        let value_of_base = base.eval(int_model);
                        let argument = fixed
                            .structs
                            .get(&(*struct_id, value_of_base.clone()))
                            .and_then(|ctor| match &self.terms[*ctor] {
                                AtomTerm::StructCtor(_, args) => args.get(*field_idx),
                                _ => None,
                            })
                            .map(|argument| argument.eval(int_model));
                        Some(argument.unwrap_or_else(|| {
                            let own = self.own_value(id, &mut contents, &fixed, int_model);
                            fixed
                                .fields
                                .entry((*struct_id, *field_idx, value_of_base))
                                .or_insert(own)
                                .clone()
                        }))
                    }
                    AtomTerm::Var { .. }
                    | AtomTerm::PureAlt(_, _)
                    | AtomTerm::PurePay(_, _, _, _)
                    | AtomTerm::ScalarBoundary(_, _)
                    | AtomTerm::Trim(_)
                    | AtomTerm::Decimal(_)
                    | AtomTerm::TextJoin(_)
                    | AtomTerm::Float { .. }
                    | AtomTerm::Parameter(_, _) => None,
                };
                if let Some(v) = val
                    && int_model.get(&id) != Some(&v)
                {
                    int_model.insert(id, v);
                    changed = true;
                }
            }

            // The guards are read in the values as they are here, whatever
            // the definitions below then change.
            let values = int_model.clone();
            let mut truth = Truth::new(assignment, &values, self.theory_atoms.len());
            let mut defined = HashSet::new();
            for (guard, var_id, rhs) in &self.definitions {
                if constrained.contains(var_id) || !self.holds_in(*guard, &mut truth) {
                    continue;
                }
                defined.insert(*var_id);
                let v = match rhs {
                    DefRhs::Linear(term) => term.eval(int_model),
                    DefRhs::BoolFormula(phi) => {
                        let b = self.holds_in(*phi, &mut truth);
                        Int::from_u64(u64::from(b))
                    }
                };
                if int_model.get(var_id) != Some(&v) {
                    int_model.insert(*var_id, v);
                    changed = true;
                }
            }

            // A struct of which nothing is said but its fields is the
            // number of its content, as a constructor term of those fields
            // would be.
            for base in self.whole.keys() {
                if constrained.contains(base)
                    || defined.contains(base)
                    || !matches!(self.terms[*base], AtomTerm::Var { .. })
                {
                    continue;
                }
                let v = self.number_of(*base, &mut contents, &fixed, int_model);
                if int_model.get(base) != Some(&v) {
                    int_model.insert(*base, v);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// The number of the content of the term `id`, which is a constructor
    /// term or a struct of which every field is a term.
    fn number_of(
        &self,
        id: TermId,
        contents: &mut Contents,
        fixed: &Fixed,
        model: &BTreeMap<TermId, Int>,
    ) -> Int {
        match self.content_of(id, model) {
            Some(content) => contents.number(&fixed.known, content),
            None => model.get(&id).cloned().unwrap_or_default(),
        }
    }

    /// The value of a field or an element that nothing speaks of. A struct
    /// within a struct or a vector is the number of its content, as a name of
    /// one is.
    fn own_value(
        &self,
        id: TermId,
        contents: &mut Contents,
        fixed: &Fixed,
        model: &BTreeMap<TermId, Int>,
    ) -> Int {
        if self.whole.contains_key(&id) {
            self.number_of(id, contents, fixed, model)
        } else {
            Int::zero()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terms::TheoryAtomId;

    const INNER: StructId = 0;
    const OUTER: StructId = 1;

    fn field(solver: &mut Solver, base: TermId, struct_id: StructId, field_idx: usize) -> TermId {
        let id = solver.intern_term(AtomTerm::Field {
            base: LinearTerm::var(base),
            struct_id,
            field_idx,
            int_ty: None,
            is_bool: false,
            is_value_term: true,
        });
        if (struct_id, field_idx) == (OUTER, 0) {
            solver.term_sorts.insert(id, SortTag::Struct(INNER));
        }
        id
    }

    /// The rows of an equation.
    fn equal(solver: &mut Solver, left: &LinearTerm, right: &LinearTerm) -> Vec<Row> {
        let mut rows = Vec::new();
        for (low, high) in [(left, right), (right, left)] {
            let node = solver.le(low, high);
            let node = solver.bdd.node(node);
            let atom: TheoryAtomId = node.var - solver.first_theory_var;
            let row = &solver.theory_atoms[atom];
            rows.push(if node.high == crate::bdd::TRUE {
                row.clone()
            } else {
                row.complement()
            });
        }
        rows
    }

    /// A struct of which every field is known is its content, as a
    /// constructor term is: a name of one, also where rows say that it is
    /// another name, and a struct within a struct. With another number for
    /// each of them a model failed [A4] for every two of one content.
    #[test]
    fn a_struct_of_known_fields_has_the_number_of_its_content() {
        let mut solver = Solver::new(Vec::new());
        solver.register_struct_arity(INNER, 2);
        solver.register_struct_arity(OUTER, 2);
        let mut name = |name: &str, sort: StructId| {
            let id = solver.fresh_var(name.to_string(), None, true);
            solver.term_sorts.insert(id, SortTag::Struct(sort));
            id
        };
        let [alone, first, second, other] =
            ["alone", "first", "second", "other"].map(|text| name(text, INNER));
        let outer = name("outer", OUTER);
        let within = field(&mut solver, outer, OUTER, 0);
        field(&mut solver, outer, OUTER, 1);
        let mut rows = Vec::new();
        for (base, last) in [(alone, 2), (first, 2), (within, 2), (other, 3)] {
            for (field_idx, value) in [(0, 1), (1, last)] {
                let part = field(&mut solver, base, INNER, field_idx);
                let value = LinearTerm::from_i128(value);
                rows.extend(equal(&mut solver, &LinearTerm::var(part), &value));
            }
        }
        let [left, right] = [first, second].map(LinearTerm::var);
        rows.extend(equal(&mut solver, &left, &right));
        let fields = [1, 2].map(LinearTerm::from_i128).to_vec();
        let made = solver.intern_term(AtomTerm::StructCtor(INNER, fields));
        solver.instantiate_all();

        let crate::lia::Outcome::Sat(mut model) = crate::lia::solve(&rows, &mut 1000) else {
            panic!("the rows have a model");
        };
        solver.complete_int_model(&rows, &BTreeMap::new(), &mut model);
        for same in [alone, first, second, within] {
            assert_eq!(model[&same], model[&made], "{:?}", solver.terms[same]);
        }
        assert_ne!(model[&other], model[&made]);
        assert!(rows.iter().all(|row| row.holds(&model)));
    }

    /// The instances that the completed model of some rows fails.
    fn failed_instances(solver: &mut Solver, rows: &[Row]) -> Vec<String> {
        solver.instantiate_all();
        let crate::lia::Outcome::Sat(mut model) = crate::lia::solve(rows, &mut 1000) else {
            panic!("the rows have a model");
        };
        let assignment = BTreeMap::new();
        solver.complete_int_model(rows, &assignment, &mut model);
        assert!(rows.iter().all(|row| row.holds(&model)));
        let mut truth = Truth::new(&assignment, &model, solver.theory_atoms.len());
        let fails = |instance: &&crate::facts::AxiomInstance| {
            !solver.holds_in(instance.formula, &mut truth)
        };
        let failed = solver.instances.iter().filter(fails);
        failed
            .map(|instance| format!("{:?}", instance.name))
            .collect()
    }

    /// The name `x` of a vector of bytes, and the vectors that `count` writes
    /// make of it one after the other: at 1, 0, 1, and so on, the elements 5,
    /// 6, 7, and so on.
    fn written(solver: &mut Solver, count: i128) -> Vec<LinearTerm> {
        let bytes = SortTag::Vector("u8".to_string());
        let x = solver.fresh_var("x".to_string(), None, true);
        solver.term_sorts.insert(x, bytes.clone());
        let mut vectors = vec![LinearTerm::var(x)];
        for at in 0..count {
            let made = solver.intern_term(AtomTerm::Update {
                base: vectors[vectors.len() - 1].clone(),
                index: LinearTerm::from_i128((at + 1) % 2),
                value: LinearTerm::from_i128(at + 5),
            });
            solver.term_sorts.insert(made, bytes.clone());
            vectors.push(LinearTerm::var(made));
        }
        vectors
    }

    fn len(solver: &mut Solver, vector: &LinearTerm) -> LinearTerm {
        LinearTerm::var(solver.intern_term(AtomTerm::Len(vector.clone())))
    }

    /// RC58: a vector that a write made is the vector before it but for one
    /// element, also where no row speaks of either. With one number for all
    /// of them a model failed what [A6] says of each write, and the
    /// congruence of their elements for every two.
    #[test]
    fn a_written_vector_differs_in_one_element_rc58() {
        let mut solver = Solver::new(Vec::new());
        let vectors = written(&mut solver, 4);
        let len = len(&mut solver, &vectors[0]);
        let rows = equal(&mut solver, &len, &LinearTerm::from_i128(2));
        assert_eq!(failed_instances(&mut solver, &rows), [""; 0]);
    }

    /// What the rows say of the last of the vectors, its length and an
    /// element that no write changed, they say of the first.
    #[test]
    fn a_row_of_a_written_vector_speaks_of_those_before_it_rc58() {
        let mut solver = Solver::new(Vec::new());
        let vectors = written(&mut solver, 3);
        let last = solver.fresh_var("last".to_string(), None, true);
        let sort = SortTag::Vector("u8".to_string());
        solver.term_sorts.insert(last, sort);
        let last = LinearTerm::var(last);
        let element = LinearTerm::var(solver.intern_term(AtomTerm::Index {
            base: last.clone(),
            index: LinearTerm::from_i128(2),
            int_ty: None,
            is_bool: false,
            is_value_term: true,
        }));
        let len = len(&mut solver, &last);
        let mut rows = equal(&mut solver, &last, &vectors[3]);
        rows.extend(equal(&mut solver, &len, &LinearTerm::from_i128(3)));
        rows.extend(equal(&mut solver, &element, &LinearTerm::from_i128(9)));
        assert_eq!(failed_instances(&mut solver, &rows), [""; 0]);
    }

    /// An element of a vector literal is the item, and a write to a literal
    /// leaves the others.
    #[test]
    fn a_literal_has_its_elements_in_a_model_rc58() {
        let mut solver = Solver::new(Vec::new());
        let items = [3, 4].map(LinearTerm::from_i128).to_vec();
        let literal = solver.intern_term(AtomTerm::VecLit("u8".to_string(), items));
        let sort = SortTag::Vector("u8".to_string());
        solver.term_sorts.insert(literal, sort.clone());
        let made = solver.intern_term(AtomTerm::Update {
            base: LinearTerm::var(literal),
            index: LinearTerm::from_i128(1),
            value: LinearTerm::from_i128(8),
        });
        solver.term_sorts.insert(made, sort);
        assert_eq!(failed_instances(&mut solver, &[]), [""; 0]);
    }

    /// Two element reads at one position are one struct, though the rows
    /// speak of a field of only one of them.
    #[test]
    fn elements_at_one_position_are_one_struct_rc58() {
        let mut solver = Solver::new(Vec::new());
        solver.register_struct_arity(INNER, 2);
        let x = solver.fresh_var("x".to_string(), None, true);
        let sort = SortTag::Vector("inner".to_string());
        solver.term_sorts.insert(x, sort);
        let mut rows = Vec::new();
        let mut counts = Vec::new();
        for name in ["i", "j"] {
            let index = solver.fresh_var(name.to_string(), None, true);
            let index = LinearTerm::var(index);
            rows.extend(equal(&mut solver, &index, &LinearTerm::from_i128(1)));
            let element = solver.intern_term(AtomTerm::Index {
                base: LinearTerm::var(x),
                index,
                int_ty: None,
                is_bool: false,
                is_value_term: true,
            });
            solver.term_sorts.insert(element, SortTag::Struct(INNER));
            field(&mut solver, element, INNER, 0);
            counts.push(LinearTerm::var(field(&mut solver, element, INNER, 1)));
        }
        rows.extend(equal(&mut solver, &counts[0], &LinearTerm::from_i128(3)));
        assert_eq!(failed_instances(&mut solver, &rows), [""; 0]);
    }
}
