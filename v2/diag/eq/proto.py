# proto.py CHECKOUT : the completion gives updates and element reads their values; switches VN2_UPD (0/1) and VN2_ROUNDS (8)
import sys
p = sys.argv[1] + "/v2/src/facts/completion.rs"
s = open(p).read()
def rep(old, new, count=1):
    global s
    assert s.count(old) == count, (s.count(old), old)
    s = s.replace(old, new)

rep("""    /// The types of the keys and of the values.
    EmptyMap(String, String),
}
""", """    /// The types of the keys and of the values.
    EmptyMap(String, String),
    /// The vector, the position and the element written there.
    Update(Int, Int, Int),
}

fn switch(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|text| text.parse().ok()).unwrap_or(default)
}
fn upd() -> bool {
    static ON: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ON.get_or_init(|| switch("VN2_UPD", 1)) != 0
}
fn rounds() -> usize {
    static ON: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ON.get_or_init(|| switch("VN2_ROUNDS", 8))
}
""")
rep("""    tags: HashMap<(VariantId, Int), Int>,
}
""", """    tags: HashMap<(VariantId, Int), Int>,
    /// The vector literal behind a number.
    vectors: HashMap<Int, TermId>,
    /// The update behind a number: the vector, the position, the element.
    updates: HashMap<Int, (Int, Int, Int)>,
    /// The element of a vector at a position.
    elements: HashMap<(Int, Int), Int>,
}

impl Fixed {
    fn len_of(&self, vector: &Int) -> Option<Int> {
        let mut at = vector;
        for _ in 0..=self.updates.len() {
            if let Some(len) = self.lens.get(at) {
                return Some(len.clone());
            }
            at = &self.updates.get(at)?.0;
        }
        None
    }
}
""")
rep("""            AtomTerm::StrLit(text) => Some(Content::Text(text.clone())),
""", """            AtomTerm::StrLit(text) => Some(Content::Text(text.clone())),
            AtomTerm::Update { base, index, value } if upd() => Some(Content::Update(
                base.eval(model),
                index.eval(model),
                value.eval(model),
            )),
""")
rep("""        let mut fixed = Fixed::default();
        for (id, term) in self.terms.iter().enumerate() {
            if !constrained.contains(&id) {
                continue;
            }
""", """        let mut fixed = Fixed::default();
        let mut elements = Vec::new();
        for (id, term) in self.terms.iter().enumerate() {
            if upd()
                && let AtomTerm::Update { base, index, value } = term
                && let Some(number) = model.get(&id)
            {
                let made = (base.eval(model), index.eval(model), value.eval(model));
                fixed.updates.entry(number.clone()).or_insert(made);
            }
            if !constrained.contains(&id) {
                continue;
            }
""")
rep("""                AtomTerm::VecLit(_, items) => {
                    fixed
                        .lens
                        .entry(value)
""", """                AtomTerm::Index { base, index, .. } if upd() => {
                    let at = (base.eval(model), index.eval(model));
                    fixed.elements.entry(at.clone()).or_insert(value.clone());
                    elements.push((at, value));
                }
                AtomTerm::VecLit(_, items) => {
                    fixed.vectors.entry(value.clone()).or_insert(id);
                    fixed
                        .lens
                        .entry(value)
""")
rep("""                _ => {}
            }
        }
        fixed
    }
""", """                _ => {}
            }
        }
        // What the rows say of a vector that an update made they say of the
        // vector it was made from: every other element, and the length.
        for ((mut vector, index), value) in elements {
            for _ in 0..=fixed.updates.len() {
                let Some((base, at, _)) = fixed.updates.get(&vector) else {
                    break;
                };
                if *at == index {
                    break;
                }
                vector = base.clone();
                let place = (vector.clone(), index.clone());
                fixed.elements.entry(place).or_insert(value.clone());
            }
        }
        if upd() {
            for (id, term) in self.terms.iter().enumerate() {
                let AtomTerm::Len(base) = term else { continue };
                if !constrained.contains(&id) {
                    continue;
                }
                let value = model.get(&id).cloned().unwrap_or_default();
                let mut vector = base.eval(model);
                for _ in 0..=fixed.updates.len() {
                    let Some((base, _, _)) = fixed.updates.get(&vector) else {
                        break;
                    };
                    vector = base.clone();
                    fixed.lens.entry(vector.clone()).or_insert(value.clone());
                }
            }
        }
        fixed
    }

    /// The element at a position of the vector with a number, where a term
    /// of the rows, a literal or an update says it.
    fn element(
        &self,
        fixed: &Fixed,
        vector: &Int,
        index: &Int,
        model: &BTreeMap<TermId, Int>,
    ) -> Option<Int> {
        let mut at = vector.clone();
        for _ in 0..=fixed.updates.len() {
            if let Some(value) = fixed.elements.get(&(at.clone(), index.clone())) {
                return Some(value.clone());
            }
            if let Some(literal) = fixed.vectors.get(&at)
                && let AtomTerm::VecLit(_, items) = &self.terms[*literal]
                && let Some(item) = (0u64..).zip(items).find(|(k, _)| Int::from_u64(*k) == *index)
            {
                return Some(item.1.eval(model));
            }
            let (base, place, value) = fixed.updates.get(&at)?;
            if place == index {
                return Some(value.clone());
            }
            at = base.clone();
        }
        None
    }
""")
rep("        for _ in 0..8 {\n", "        for _ in 0..rounds() {\n")
rep("""                        .or_else(|| fixed.lens.get(&base.eval(int_model)).cloned()),
""", """                        .or_else(|| fixed.len_of(&base.eval(int_model))),
""")
rep("""                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        fixed
                            .lens
                            .entry(value.clone())
                            .or_insert_with(|| Int::from_u64(items.len() as u64));
                        Some(value)
""", """                        let value = self.number_of(id, &mut contents, &fixed, int_model);
                        fixed.vectors.entry(value.clone()).or_insert(id);
                        fixed
                            .lens
                            .entry(value.clone())
                            .or_insert_with(|| Int::from_u64(items.len() as u64));
                        Some(value)
""")
rep("""                    AtomTerm::Var { .. }
                    | AtomTerm::PureAlt(_, _)
""", """                    AtomTerm::Update { base, index, value } if upd() => {
                        let number = self.number_of(id, &mut contents, &fixed, int_model);
                        let made = (
                            base.eval(int_model),
                            index.eval(int_model),
                            value.eval(int_model),
                        );
                        fixed.updates.entry(number.clone()).or_insert(made);
                        Some(number)
                    }
                    AtomTerm::Index { base, index, .. } if upd() => {
                        let at = (base.eval(int_model), index.eval(int_model));
                        let known = self.element(&fixed, &at.0, &at.1, int_model);
                        Some(known.unwrap_or_else(|| {
                            let own = if self.whole.contains_key(&id) {
                                self.number_of(id, &mut contents, &fixed, int_model)
                            } else {
                                zero.clone()
                            };
                            fixed.elements.entry(at).or_insert(own).clone()
                        }))
                    }
                    AtomTerm::Var { .. }
                    | AtomTerm::PureAlt(_, _)
""")
open(p, "w").write(s)
