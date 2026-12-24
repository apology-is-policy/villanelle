//! The search for a proof or a model of a query (`docs/v2/facts.md`,
//! section 7, the note on the search of the crate).
//!
//! A diagram has the goal, `Ω` and what the search has learned. Each path
//! to true is a candidate: some alternatives, and rows of integers. The
//! theory check refutes the rows or gives a model of them, and a model is
//! an answer once every premise holds in it. A premise that a model fails
//! gives the candidate a few more rows of the theory check. Where it leaves
//! the candidate a choice, the candidate takes the other rows of the premise
//! as they are in the model. A premise joins the diagram, which divides its
//! cases, only when a refutation rests on it.
//!
//! A question whose model no report shows is first a search for a model
//! alone. It begins near a model of the body, and a refutation excludes the
//! alternatives and the rows it rests on, and nothing else joins.

use super::{Decision, Shown, Solver, Truth};
use crate::bdd::{self, Formula};
use crate::counts;
use crate::int::Int;
use crate::lia;
use crate::terms::{Certificate, Instance, Part, Proof, Row, TermId, TheoryAtomId, TheoryLemma};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// What a query asks: whether `goal` has a model, and what a report of one
/// shows.
#[derive(Clone, Copy)]
pub(super) struct Question<'a> {
    pub goal: Formula,
    pub shown: &'a [Shown],
    pub in_loop: bool,
    /// Whether a report shows the model. One that nobody sees need not
    /// have a short history ([M6]).
    pub reported: bool,
}

/// The steps of the question are spent, or those of the attempt.
struct Spent;

/// What the search does with a premise.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// No model has failed it yet, and no row has its term.
    None,
    /// It is asked what it says of each candidate.
    Asked,
    /// The diagram has it.
    Joined,
    /// The question is asked without it ([`Solver::prove_from`]).
    Left,
}

/// What a premise says of a candidate. The variables at the end of the first
/// two are those that it tested, on which the answer rests.
#[derive(Debug, PartialEq, Eq)]
enum Says {
    /// Each of these rows holds. With no row the premise holds as it is.
    Rows(Vec<(TheoryAtomId, bool)>, Vec<usize>),
    /// The premise fails.
    Never(Vec<usize>),
    /// More than one way is left to satisfy it.
    Choice,
}

/// Whether a row of a candidate holds, and why.
struct Literal {
    holds: bool,
    /// The premise that says so, and the variables on which that rests. A
    /// row of the path, or one chosen by a model, has no premise.
    from: Option<(usize, Vec<usize>)>,
}

/// What a part of a candidate rests on: the premises that say it, and the
/// alternatives and rows that no premise says.
#[derive(Debug, Default, PartialEq, Eq)]
struct Behind {
    premises: Vec<usize>,
    chosen: Vec<(usize, bool)>,
}

/// A path of the diagram, with the rows that the premises add to it.
struct Candidate {
    /// The variables on the path.
    path: BTreeMap<usize, bool>,
    literals: BTreeMap<TheoryAtomId, Literal>,
}

impl Candidate {
    fn new(solver: &Solver, path: BTreeMap<usize, bool>) -> Candidate {
        let on_path = |(var, &holds): (&usize, &bool)| {
            let atom = var.checked_sub(solver.first_theory_var)?;
            Some((atom, Literal { holds, from: None }))
        };
        let literals = path.iter().filter_map(on_path).collect();
        Candidate { path, literals }
    }

    /// Follows `formula` through the variables that have a value here. A
    /// history atom that the path does not test is false, as it is in the
    /// model of the candidate. Notes in `tested` the variables that it went
    /// by.
    fn follow(&self, solver: &Solver, mut formula: Formula, tested: &mut Vec<usize>) -> Formula {
        while formula >= 2 {
            let node = solver.bdd.node(formula);
            let holds = match node.var.checked_sub(solver.first_theory_var) {
                None => self.path.get(&node.var).copied().unwrap_or(false),
                Some(atom) => match self.literals.get(&atom) {
                    Some(literal) => literal.holds,
                    None => break,
                },
            };
            tested.push(node.var);
            formula = if holds { node.high } else { node.low };
        }
        formula
    }

    /// What `premise` says of this candidate. It leaves no choice where all
    /// but one end of every row that it still tests are false.
    fn says(&self, solver: &Solver, premise: Formula) -> Says {
        let mut rows = Vec::new();
        let mut used = Vec::new();
        let mut formula = self.follow(solver, premise, &mut used);
        while formula >= 2 {
            let node = solver.bdd.node(formula);
            let low = self.follow(solver, node.low, &mut used);
            let high = self.follow(solver, node.high, &mut used);
            let holds = low == bdd::FALSE;
            if !holds && high != bdd::FALSE {
                return Says::Choice;
            }
            rows.push((node.var - solver.first_theory_var, holds));
            formula = if holds { high } else { low };
        }
        if formula == bdd::TRUE {
            Says::Rows(rows, used)
        } else {
            Says::Never(used)
        }
    }

    /// Takes the rows that `premise` tests as they are in the model, one
    /// after the other, until it leaves no choice.
    fn choose(&mut self, solver: &Solver, premise: Formula, model: &BTreeMap<TermId, Int>) {
        while self.says(solver, premise) == Says::Choice {
            let left = self.follow(solver, premise, &mut Vec::new());
            let atom = solver.bdd.node(left).var - solver.first_theory_var;
            let holds = solver.theory_atoms[atom].holds(model);
            self.literals.insert(atom, Literal { holds, from: None });
        }
    }

    /// Adds the rows that the premise at a position says, which rest on the
    /// variables `used`.
    fn give(&mut self, premise: usize, rows: Vec<(TheoryAtomId, bool)>, used: &[usize]) {
        for (atom, holds) in rows {
            let from = Some((premise, used.to_vec()));
            self.literals.insert(atom, Literal { holds, from });
        }
    }

    /// What the values of the variables `open` rest on.
    fn behind(&self, solver: &Solver, mut open: Vec<usize>) -> Behind {
        let mut seen = HashSet::new();
        let mut behind = Behind::default();
        while let Some(var) = open.pop() {
            if !seen.insert(var) {
                continue;
            }
            let atom = var.checked_sub(solver.first_theory_var);
            match atom.map(|atom| self.literals.get(&atom)) {
                None => {
                    let holds = self.path.get(&var).copied().unwrap_or(false);
                    behind.chosen.push((var, holds));
                }
                Some(Some(Literal { holds, from: None })) => behind.chosen.push((var, *holds)),
                Some(Some(Literal {
                    from: Some((premise, used)),
                    ..
                })) => {
                    behind.premises.push(*premise);
                    open.extend(used);
                }
                // What a premise tested has a value.
                Some(None) => {}
            }
        }
        behind.premises.sort_unstable();
        behind.premises.dedup();
        behind.chosen.sort_unstable();
        behind
    }

    /// Whether the candidate has every row that the lemma excludes together.
    fn meets(&self, lemma: &TheoryLemma) -> bool {
        lemma.literals.iter().all(|(atom, holds)| {
            let literal = self.literals.get(atom);
            literal.is_some_and(|literal| literal.holds == *holds)
        })
    }

    fn rows(&self, solver: &Solver) -> Vec<Row> {
        let row = |(&atom, literal): (&TheoryAtomId, &Literal)| {
            let row = &solver.theory_atoms[atom];
            if literal.holds {
                row.clone()
            } else {
                row.complement()
            }
        };
        self.literals.iter().map(row).collect()
    }
}

/// One attempt at a question.
struct Attempt<'a> {
    solver: &'a mut Solver,
    question: Question<'a>,
    /// The steps that the question has left ([J6]).
    budget: &'a mut u64,
    way: Way,
    /// The count of nodes at which the attempt ends, where it has one.
    node_end: Option<usize>,
    /// The diagram.
    working: Formula,
    /// The premises by position: the facts, then the instances.
    uses: Vec<Use>,
    /// The premises that are asked, in the order in which they came.
    asked: Vec<usize>,
    /// Whether the diagram has each lemma of the body.
    learned: Vec<bool>,
    /// What the certificate of a yes names, in the order of the search.
    parts: Vec<Part>,
}

/// The way of an attempt.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// It looks for a model, near to one of an earlier question where there
    /// is one. What refutes a candidate excludes it. That the diagram has no
    /// path left is then no proof, since it does not name what it rests on.
    Model(Option<usize>),
    /// It takes the first path and joins what the refutations rest on.
    Proof,
    /// It does the same with the shortest paths.
    Short,
}

impl Solver {
    /// The attempts share the steps of the question. Where no report shows
    /// a model, the first looks for one alone, with half of the steps. The
    /// next proves that there is none, or finds one. If its diagram grows
    /// large, the last begins at the goal again, with the lemmas already
    /// proved, on paths with the fewest selected outcomes, then the fewest
    /// variables. In any of them a model must satisfy all premises, and the
    /// kernel checks every part of a proof.
    pub(super) fn search(&mut self, question: Question) -> Decision {
        self.instantiate_all();
        counts::count(|counts| counts.queries += 1);
        let mut budget = self.step_limit;
        let allowance = usize::try_from(budget / 16).unwrap_or(usize::MAX);
        if !question.reported {
            // A model that satisfies the goal is on its histories.
            let last = self.models.found.len().checked_sub(1);
            let near = Way::Model(self.model_of(question.goal).or(last));
            let end = self.bdd.nodes_made().saturating_add(allowance / 2);
            let half = budget / 2;
            let mut left = half;
            let decision = self.attempt(question, &mut left, near, Some(end));
            if matches!(decision, Decision::Refuted(_) | Decision::Fault(_)) {
                return decision;
            }
            budget -= half - left;
        }
        let end = self.bdd.nodes_made().saturating_add(allowance);
        let decision = self.attempt(question, &mut budget, Way::Proof, Some(end));
        if matches!(decision, Decision::Limit { .. }) && budget > 0 && self.bdd.nodes_made() >= end
        {
            self.attempt(question, &mut budget, Way::Short, None)
        } else {
            decision
        }
    }

    fn attempt(
        &mut self,
        question: Question,
        budget: &mut u64,
        way: Way,
        node_end: Option<usize>,
    ) -> Decision {
        let steps = self.step_limit;
        let attempt = Attempt::new(self, question, budget, way, node_end);
        attempt.run().unwrap_or(Decision::Limit { steps })
    }

    /// A proof that `goal` has no model, from the facts at the positions
    /// `from` and what the theory says of single terms. Where they do not
    /// give one there is no answer, whatever the other premises say.
    pub(crate) fn prove_from(&mut self, goal: Formula, from: &[usize]) -> Option<Certificate> {
        self.instantiate_all();
        counts::count(|counts| counts.queries += 1);
        let mut budget = self.step_limit;
        let question = Question {
            goal,
            shown: &[],
            in_loop: false,
            reported: false,
        };
        let count = self.facts.len() + self.instances.len();
        let of_a_term: Vec<bool> = (0..count).map(|at| self.is_of_a_term(at)).collect();
        let mut attempt = Attempt::new(self, question, &mut budget, Way::Proof, None);
        for (at, of_a_term) in of_a_term.into_iter().enumerate() {
            if !of_a_term && !from.contains(&at) {
                attempt.uses[at] = Use::Left;
            }
        }
        match attempt.search() {
            Ok(Decision::Proved(certificate)) => Some(certificate),
            _ => None,
        }
    }

    /// The premise at a position: the facts come first, then the instances.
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

    /// Whether the premise is what the theory says of one term by itself.
    fn is_of_a_term(&self, at: usize) -> bool {
        at.checked_sub(self.facts.len())
            .is_some_and(|instance| matches!(self.instances[instance].name, Instance::Term(_)))
    }
}

impl<'a> Attempt<'a> {
    fn new(
        solver: &'a mut Solver,
        question: Question<'a>,
        budget: &'a mut u64,
        way: Way,
        node_end: Option<usize>,
    ) -> Attempt<'a> {
        Attempt {
            question,
            budget,
            way,
            node_end,
            working: question.goal,
            uses: vec![Use::None; solver.facts.len() + solver.instances.len()],
            asked: Vec::new(),
            learned: vec![false; solver.lemmas.len()],
            parts: Vec::new(),
            solver,
        }
    }

    fn run(mut self) -> Result<Decision, Spent> {
        self.conjoin_structure()?;
        self.search()
    }

    /// Conjoins `Ω`, as one formula where the body has it.
    fn conjoin_structure(&mut self) -> Result<(), Spent> {
        let formulas = self.solver.structure.len();
        if let Some(omega) = self.solver.whole_structure(self.budget) {
            self.conjoin(omega)?;
        } else {
            let before = self.solver.bdd.nodes_made();
            for at in 0..formulas {
                self.conjoin(self.solver.structure[at])?;
            }
            let made = self.solver.bdd.nodes_made() - before;
            self.solver.omega.credit += made as u64;
        }
        self.parts.extend((0..formulas).map(Part::Structure));
        Ok(())
    }

    fn search(mut self) -> Result<Decision, Spent> {
        let mut next = None;
        loop {
            // A candidate that a model does not answer goes on with more
            // rows. Else the diagram has another path, or none.
            let mut candidate = match next.take() {
                Some(candidate) => candidate,
                None => match self.path() {
                    Some(path) => Candidate::new(self.solver, path),
                    None => break,
                },
            };
            if *self.budget == 0 {
                return Err(Spent);
            }
            *self.budget -= 1;
            counts::count(|counts| counts.candidates += 1);
            if !self.complete(&mut candidate)? || self.meets_a_lemma(&candidate)? {
                continue;
            }
            let rows = candidate.rows(self.solver);
            match self.check(&rows) {
                lia::Outcome::Limit => return Err(Spent),
                lia::Outcome::Unsat { proof, literals } => {
                    counts::count(|counts| counts.refuted += 1);
                    let (proof, literals) = self.nearest(&candidate, &rows, proof, literals)?;
                    let of_rows: Vec<_> = candidate.literals.iter().collect();
                    let literal = |&at: &usize| (*of_rows[at].0, of_rows[at].1.holds);
                    let literals = literals.iter().map(literal).collect();
                    let lemma = TheoryLemma { literals, proof };
                    self.solver.lemmas.push(lemma.clone());
                    self.learned.push(self.proves());
                    self.learn(lemma, &candidate)?;
                }
                lia::Outcome::Sat(model) => {
                    counts::count(|counts| counts.models += 1);
                    if let Some(decision) = self.answer(&mut candidate, &rows, model)? {
                        return Ok(decision);
                    }
                    next = Some(candidate);
                }
            }
        }
        Ok(Decision::Proved(Certificate { parts: self.parts }))
    }

    fn check(&mut self, rows: &[Row]) -> lia::Outcome {
        counts::count(|counts| {
            counts.theory_checks += 1;
            counts.rows += rows.len() as u64;
        });
        lia::solve(rows, self.budget)
    }

    /// The refutation of a candidate that stays nearest to its path, with
    /// the rows that it uses.
    ///
    /// Rows can be refuted in several ways. In a chain of definitions with a
    /// bound of each name, every bound refutes them with the definitions up
    /// to it. The lemma brings the definitions that it rests on into the
    /// diagram, and one from the far end excludes a single combination of
    /// their histories, where the nearest bound excludes them all (RC64).
    fn nearest(
        &mut self,
        candidate: &Candidate,
        rows: &[Row],
        mut proof: Proof,
        mut literals: Vec<usize>,
    ) -> Result<(Proof, Vec<usize>), Spent> {
        let distances = self.distances(candidate, rows);
        let of = |literals: &[usize]| literals.iter().map(|&at| distances[at]).max();
        let mut far = of(&literals).unwrap_or(0);
        // The neighbours of the path are near enough.
        if far < 2 || far == usize::MAX {
            return Ok((proof, literals));
        }
        let mut near = 0;
        while near < far {
            let middle = near.midpoint(far);
            let within = (0..rows.len()).filter(|&at| distances[at] <= middle);
            let within: Vec<usize> = within.collect();
            let some: Vec<Row> = within.iter().map(|&at| rows[at].clone()).collect();
            match self.check(&some) {
                lia::Outcome::Limit => return Err(Spent),
                lia::Outcome::Sat(_) => near = middle + 1,
                lia::Outcome::Unsat {
                    proof: nearer,
                    literals: used,
                } => {
                    proof = nearer;
                    literals = used.into_iter().map(|at| within[at]).collect();
                    far = middle;
                }
            }
        }
        Ok((proof, literals))
    }

    /// How far each row of a candidate is from the rows on its path, where
    /// two rows that mention one term are neighbours. The range of every
    /// `usize` mentions the greatest one, which makes no neighbours.
    fn distances(&self, candidate: &Candidate, rows: &[Row]) -> Vec<usize> {
        let mut mention: BTreeMap<TermId, Vec<usize>> = BTreeMap::new();
        for (at, row) in rows.iter().enumerate() {
            for &term in row.coeffs.keys() {
                if term != self.solver.usize_max_term {
                    mention.entry(term).or_default().push(at);
                }
            }
        }
        let mut distances = vec![usize::MAX; rows.len()];
        let mut open = VecDeque::new();
        for (at, literal) in candidate.literals.values().enumerate() {
            if literal.from.is_none() {
                distances[at] = 0;
                open.push_back(at);
            }
        }
        while let Some(at) = open.pop_front() {
            for term in rows[at].coeffs.keys() {
                for next in mention.remove(term).unwrap_or_default() {
                    if distances[next] == usize::MAX {
                        distances[next] = distances[at] + 1;
                        open.push_back(next);
                    }
                }
            }
        }
        distances
    }

    /// Whether the diagram gets the lemmas and the premises that a proof
    /// names.
    fn proves(&self) -> bool {
        !matches!(self.way, Way::Model(_))
    }

    /// The next path. A search for a model stays as near to an earlier one
    /// as the diagram lets it: a statement adds a few premises, and the
    /// model of the statement before it holds in all others.
    fn path(&self) -> Option<BTreeMap<usize, bool>> {
        let solver = &*self.solver;
        match self.way {
            Way::Model(Some(at)) => {
                let model = &solver.models.found[at];
                let as_before = |var| solver.value_in(model, var);
                solver.bdd.witness_like(self.working, as_before)
            }
            Way::Model(None) | Way::Proof => solver.bdd.witness(self.working),
            Way::Short => solver.bdd.shortest_witness(self.working),
        }
    }

    /// Conjoins `formula` with the diagram, within the steps left.
    fn conjoin(&mut self, formula: Formula) -> Result<(), Spent> {
        let nodes = self.solver.bdd.nodes_made();
        let room = self.node_end.map(|end| end.saturating_sub(nodes) as u64);
        let given = room.map_or(*self.budget, |room| room.min(*self.budget));
        let mut share = given;
        let both = self.solver.conjoin(self.working, formula, &mut share);
        *self.budget -= given - share;
        self.working = both.ok_or(Spent)?;
        Ok(())
    }

    /// Conjoins those of `premises` that the diagram does not have.
    fn join(&mut self, premises: Vec<usize>) -> Result<(), Spent> {
        for at in premises {
            if self.uses[at] != Use::Joined {
                self.uses[at] = Use::Joined;
                counts::count(|counts| counts.premises += 1);
                self.parts.push(self.solver.part(at));
                self.conjoin(self.solver.premise(at))?;
            }
        }
        Ok(())
    }

    /// Conjoins a lemma that excludes the candidate, and the premises on
    /// which the rows of the lemma rest.
    fn learn(&mut self, lemma: TheoryLemma, candidate: &Candidate) -> Result<(), Spent> {
        let var = |(atom, _): &(TheoryAtomId, bool)| self.solver.first_theory_var + atom;
        let rows = lemma.literals.iter().map(var).collect();
        let behind = candidate.behind(self.solver, rows);
        if !self.proves() {
            return self.exclude(behind);
        }
        let formula = self.solver.lemma_formula(&lemma);
        self.parts.push(Part::Lemma(lemma));
        self.conjoin(formula)?;
        self.join(behind.premises)
    }

    /// Conjoins that what a refutation rests on does not hold together. The
    /// premises and the theory say so, and with it the diagram needs none
    /// of them to exclude the candidate.
    fn exclude(&mut self, behind: Behind) -> Result<(), Spent> {
        let mut other = bdd::FALSE;
        for (var, holds) in behind.chosen.into_iter().rev() {
            let differs = self.solver.bdd.literal(var, !holds);
            other = self.solver.bdd.or(differs, other);
        }
        self.conjoin(other)
    }

    /// Learns the first lemma of the body that excludes the candidate, and
    /// says whether there is one.
    fn meets_a_lemma(&mut self, candidate: &Candidate) -> Result<bool, Spent> {
        let met = |at: &usize| !self.learned[*at] && candidate.meets(&self.solver.lemmas[*at]);
        let Some(at) = (0..self.learned.len()).find(met) else {
            return Ok(false);
        };
        self.learned[at] = self.proves();
        counts::count(|counts| counts.lemmas_reused += 1);
        self.learn(self.solver.lemmas[at].clone(), candidate)?;
        Ok(true)
    }

    fn ask(&mut self, at: usize) {
        self.uses[at] = Use::Asked;
        self.asked.push(at);
    }

    /// Gives the candidate the rows that the premises say of it, and says
    /// whether it stands. It does not where the diagram has got a premise
    /// that divides it or something that excludes it.
    ///
    /// The instance of every term that a row mentions is asked, or joins
    /// the diagram, before the rows are checked: the range of the term, the
    /// band of a quotient, the planes of a product. Without it the rows can
    /// leave the term unbounded, and the theory check can spend the steps
    /// of the question looking for an integer point that the next instance
    /// would have excluded or bounded at once (RC35).
    fn complete(&mut self, candidate: &mut Candidate) -> Result<bool, Spent> {
        self.asked.retain(|at| self.uses[*at] != Use::Joined);
        let mut open = self.asked.clone();
        let mut mentioned = HashSet::new();
        loop {
            open.extend(self.ask_of_terms(candidate, &mut mentioned));
            let rows = candidate.literals.len();
            let mut choices = Vec::new();
            for at in open {
                match candidate.says(self.solver, self.solver.premise(at)) {
                    Says::Choice => choices.push(at),
                    Says::Rows(rows, used) => candidate.give(at, rows, &used),
                    Says::Never(used) => {
                        let mut behind = candidate.behind(self.solver, used);
                        if self.proves() {
                            behind.premises.push(at);
                            self.join(behind.premises)?;
                        } else {
                            self.exclude(behind)?;
                        }
                        return Ok(false);
                    }
                }
            }
            open = choices;
            if candidate.literals.len() == rows {
                break;
            }
        }
        open.retain(|at| self.solver.is_of_a_term(*at));
        if open.is_empty() {
            return Ok(true);
        }
        self.join(open)?;
        Ok(false)
    }

    /// Asks the instances of the terms that the rows of the candidate
    /// mention, and the facts that bound them, where the search has no use
    /// of them yet.
    fn ask_of_terms(
        &mut self,
        candidate: &Candidate,
        mentioned: &mut HashSet<TermId>,
    ) -> Vec<usize> {
        let mut asked = Vec::new();
        for &atom in candidate.literals.keys() {
            for &term in self.solver.theory_atoms[atom].coeffs.keys() {
                if mentioned.insert(term) {
                    let instance = self.solver.term_instances.get(&term);
                    let instance = instance.map(|at| self.solver.facts.len() + at);
                    let of_term = self.solver.bound_of(term).into_iter().chain(instance);
                    asked.extend(of_term.filter(|&at| self.uses[at] == Use::None));
                }
            }
        }
        for &at in &asked {
            self.ask(at);
        }
        asked
    }

    /// The answer that a model of the candidate's rows gives: a
    /// counterexample where every premise holds in it, and nothing where
    /// the search has a use of what it fails.
    fn answer(
        &mut self,
        candidate: &mut Candidate,
        rows: &[Row],
        mut model: BTreeMap<TermId, Int>,
    ) -> Result<Option<Decision>, Spent> {
        if let Some(row) = rows.iter().find(|row| !row.holds(&model)) {
            return Ok(Some(Decision::Fault(format!(
                "the theory check gave a model that fails the row {row:?}"
            ))));
        }
        self.solver
            .complete_int_model(rows, &candidate.path, &mut model);
        // The completion numbers terms of the rows anew, so the rows are
        // evaluated again: what the diagram has and what the premises say
        // of the candidate holds in the model by them.
        if let Some(row) = rows.iter().find(|row| !row.holds(&model)) {
            return Ok(Some(Decision::Fault(format!(
                "the completed model of a candidate fails the row {row:?}"
            ))));
        }
        let mut truth = Truth::new(&candidate.path, &model, self.solver.theory_atoms.len());
        let fails = |at: &usize| {
            !matches!(self.uses[*at], Use::Joined | Use::Left)
                && !self.solver.holds_in(self.solver.premise(*at), &mut truth)
        };
        let failed: Vec<usize> = (0..self.uses.len()).filter(fails).collect();
        if !failed.is_empty() {
            self.use_failed(candidate, failed, &model);
            return Ok(None);
        }
        if self.uses.contains(&Use::Left) {
            return Err(Spent);
        }

        // [M1]: the query is evaluated in the model before it is shown: the
        // goal, and every premise, whether the search used it or not.
        let solver = &*self.solver;
        let mut holds = |formula: Formula| solver.holds_in(formula, &mut truth);
        if !holds(self.question.goal)
            || !solver.structure.iter().all(|&premise| holds(premise))
            || !solver.facts.iter().all(|&premise| holds(premise))
        {
            return Ok(Some(Decision::Fault(
                "the model of a counterexample fails the query".to_string(),
            )));
        }
        let found = (candidate.path.clone(), model.clone());
        self.solver.keep_model(found);
        let solver = &*self.solver;
        let atoms = solver.complete_bool_model(&candidate.path, &model);
        let Question { shown, in_loop, .. } = self.question;
        let found = solver.build_counterexample(atoms, model, shown, in_loop);
        Ok(Some(match found {
            Ok(counterexample) => Decision::Refuted(Box::new(counterexample)),
            Err(fault) => Decision::Fault(fault),
        }))
    }

    /// The premises that a model failed are asked from now on. One that
    /// leaves the candidate a choice has it from the model: the candidate
    /// takes the rows of the premise as they are in the model until the
    /// premise says the rest.
    fn use_failed(
        &mut self,
        candidate: &mut Candidate,
        failed: Vec<usize>,
        model: &BTreeMap<TermId, Int>,
    ) {
        let says = |candidate: &Candidate, solver: &Solver, at| {
            candidate.says(solver, solver.premise(at)) == Says::Choice
        };
        let (choices, rows): (Vec<usize>, Vec<usize>) = failed
            .into_iter()
            .partition(|at| says(candidate, self.solver, *at));
        let some = if rows.is_empty() { choices } else { rows };
        for at in some {
            if self.uses[at] == Use::None {
                self.ask(at);
            }
            candidate.choose(self.solver, self.solver.premise(at), model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terms::{AtomTerm, LinearTerm};
    use crate::typed::IntType;

    const ALL: Question = Question {
        goal: bdd::TRUE,
        shown: &[],
        in_loop: false,
        reported: true,
    };

    /// A body with the alternatives `yes` of the sites `a` and `b`, and the
    /// names `x` and `y` of the type `i32`.
    fn body() -> (Solver, [Formula; 2], [LinearTerm; 2]) {
        let site = |name: &str| (name.to_string(), "yes".to_string());
        let mut solver = Solver::new(vec![site("a"), site("b")]);
        let atoms = [0, 1].map(|var| solver.bdd.variable(var));
        let ty = Some(IntType::I32);
        let names =
            ["x", "y"].map(|name| LinearTerm::var(solver.fresh_var(name.to_string(), ty, true)));
        (solver, atoms, names)
    }

    fn number(value: i128) -> LinearTerm {
        LinearTerm::from_i128(value)
    }

    /// The row of a comparison, and whether it holds where the comparison
    /// does.
    fn row(solver: &Solver, comparison: Formula) -> (TheoryAtomId, bool) {
        let node = solver.bdd.node(comparison);
        (node.var - solver.first_theory_var, node.high == bdd::TRUE)
    }

    #[test]
    fn learning_one_failed_premise_at_a_time_checks_the_whole_model() {
        let mut solver = Solver::new(vec![("a".into(), "yes".into()), ("b".into(), "yes".into())]);
        let a = solver.bdd.variable(0);
        let b = solver.bdd.variable(1);
        solver.add_fact(bdd::TRUE, a);
        solver.add_fact(bdd::TRUE, b);
        solver.instantiate_all();
        let Decision::Refuted(model) = solver.attempt(ALL, &mut 1000, Way::Short, None) else {
            panic!("a model exists");
        };
        assert_eq!(model.bool_model.get(&0), Some(&true));
        assert_eq!(model.bool_model.get(&1), Some(&true));

        let both = solver.bdd.and(a, b);
        let missing = solver.bdd.not(both);
        let question = Question {
            goal: missing,
            ..ALL
        };
        let Decision::Proved(proof) = solver.attempt(question, &mut 1000, Way::Short, None) else {
            panic!("both facts hold in every model");
        };
        crate::kernel::validate(&solver.query(missing), &proof).expect("a proof of both facts");
        assert!(matches!(
            solver.attempt(question, &mut 1, Way::Short, None),
            Decision::Limit { .. }
        ));
    }

    #[test]
    fn a_lemma_that_one_question_learned_serves_the_next() {
        let (mut solver, _, [x, _]) = body();
        let from_five = solver.le(&number(5), &x);
        solver.add_fact(bdd::TRUE, from_five);
        solver.instantiate_all();
        // A goal is what no model may satisfy: `¬ 4 ≤ x`.
        let from_four = solver.le(&number(4), &x);
        let goal = solver.bdd.not(from_four);
        let mut asked = || {
            let before = counts::now();
            let question = Question { goal, ..ALL };
            let Decision::Proved(proof) = solver.attempt(question, &mut 1000, Way::Short, None)
            else {
                panic!("5 ≤ x gives 4 ≤ x");
            };
            crate::kernel::validate(&solver.query(goal), &proof).expect("a proof");
            let made = counts::now().since(&before);
            (made.refuted, made.lemmas_reused)
        };
        assert_eq!([asked(), asked()], [(1, 0), (0, 1)]);
    }

    /// `z ≤ 0` is refuted by a bound of `z`, by one of `y`, which is at
    /// most one more, and by one of `x`, which is at most one more again.
    #[test]
    fn a_candidate_is_refuted_as_near_to_its_path_as_can_be_rc64() {
        let (mut solver, _, [x, y]) = body();
        let ty = Some(IntType::I32);
        let z = LinearTerm::var(solver.fresh_var("z".to_string(), ty, true));
        let below = solver.le(&z, &number(0));
        let steps = [(&y, &z), (&x, &y)];
        let steps = steps.map(|(from, to)| solver.le(from, &to.add(&number(1))));
        // `1 ≤ z` would be the row of the path itself, the other way round.
        let bounds = [(2, &z), (2, &y), (3, &x)];
        let bounds = bounds.map(|(least, of)| solver.le(&number(least), of));

        // Refutes with `far` and says which of `given` the nearest rests on.
        let mut rests_on = |given: &[Formula], far: &[Formula]| {
            let (goal, holds) = row(&solver, below);
            let mut candidate =
                Candidate::new(&solver, [(solver.first_theory_var + goal, holds)].into());
            for (premise, &formula) in given.iter().enumerate() {
                candidate.give(premise, vec![row(&solver, formula)], &[]);
            }
            let rows = candidate.rows(&solver);
            let atoms: Vec<TheoryAtomId> = candidate.literals.keys().copied().collect();
            let far: Vec<TheoryAtomId> = far.iter().map(|&of| row(&solver, of).0).collect();
            let chosen =
                (0..rows.len()).filter(|&at| atoms[at] == goal || far.contains(&atoms[at]));
            let chosen: Vec<usize> = chosen.collect();
            let some: Vec<Row> = chosen.iter().map(|&at| rows[at].clone()).collect();
            let mut steps_left = 1000;
            let lia::Outcome::Unsat { proof, literals } = lia::solve(&some, &mut steps_left) else {
                panic!("the far rows have no model");
            };
            let literals = literals.into_iter().map(|at| chosen[at]).collect();
            let mut attempt = Attempt::new(&mut solver, ALL, &mut steps_left, Way::Short, None);
            let Ok((_, literals)) = attempt.nearest(&candidate, &rows, proof, literals) else {
                panic!("the steps suffice");
            };
            let rows = literals
                .into_iter()
                .map(|at| solver.first_theory_var + atoms[at]);
            candidate.behind(&solver, rows.collect()).premises
        };
        let [first, second] = steps;
        let [of_z, of_y, of_x] = bounds;
        let far = [first, second, of_x];
        assert_eq!(rests_on(&[first, second, of_x, of_y, of_z], &far), [4]);
        assert_eq!(rests_on(&[first, second, of_x, of_y], &far), [0, 3]);
        assert_eq!(rests_on(&[first, second, of_x], &far), [0, 1, 2]);
    }

    #[test]
    fn a_premise_gives_rows_where_it_leaves_no_choice() {
        let (mut solver, [a, _], [x, y]) = body();
        let up_to = solver.le(&x, &number(3));
        let from = solver.le(&number(3), &x);
        let is_three = solver.bdd.and(up_to, from);
        let where_a = solver.bdd.implies(a, is_three);
        let below = solver.le(&y, &number(0));
        let either = solver.bdd.or(up_to, below);
        let above = solver.bdd.not(up_to);
        let on_a = |rows: &[(TheoryAtomId, bool)]| {
            let on_path = |&(atom, holds)| (solver.first_theory_var + atom, holds);
            let path = rows.iter().map(on_path).chain([(0, true)]);
            Candidate::new(&solver, path.collect())
        };
        let above_row = row(&solver, above);
        let below_row = row(&solver, below);

        let var = |(atom, _): (TheoryAtomId, bool)| solver.first_theory_var + atom;
        let of_a = 0;

        // Off its history a premise says nothing.
        let off = Candidate::new(&solver, BTreeMap::new());
        assert_eq!(off.says(&solver, where_a), Says::Rows(vec![], vec![of_a]));

        // On it an equation is two rows, and a choice is none.
        let mut candidate = on_a(&[]);
        let mut both = vec![row(&solver, up_to), row(&solver, from)];
        let Says::Rows(mut rows, used) = candidate.says(&solver, where_a) else {
            panic!("an equation leaves no choice");
        };
        rows.sort_unstable();
        both.sort_unstable();
        assert_eq!((rows, used), (both, vec![of_a]));
        assert_eq!(candidate.says(&solver, either), Says::Choice);

        // Where the path excludes one of two, the other is left, and it
        // rests on the path alone.
        let path = on_a(&[above_row]);
        let left = Says::Rows(vec![below_row], vec![var(above_row)]);
        assert_eq!(path.says(&solver, either), left);
        let fails = Says::Never(vec![of_a, var(above_row)]);
        assert_eq!(path.says(&solver, where_a), fails);
        let above_holds = (var(above_row), above_row.1);
        let of_the_path = Behind {
            premises: vec![],
            chosen: vec![(of_a, true), above_holds],
        };
        let behind = path.behind(&solver, vec![of_a, var(above_row)]);
        assert_eq!(behind, of_the_path);

        // Where another premise excludes it, that premise is behind it, and
        // what that premise tested.
        candidate.give(7, vec![above_row], &[of_a]);
        assert_eq!(candidate.says(&solver, either), left);
        let fails = Says::Never(vec![var(above_row)]);
        assert_eq!(candidate.says(&solver, up_to), fails);
        candidate.give(9, vec![below_row], &[var(above_row)]);
        let behind = |row, premises: &[usize]| {
            let expected = Behind {
                premises: premises.to_vec(),
                chosen: vec![(of_a, true)],
            };
            assert_eq!(candidate.behind(&solver, vec![var(row)]), expected);
        };
        behind(below_row, &[7, 9]);
        behind(above_row, &[7]);
        // An alternative that the path does not have is false there.
        let off_a = off.behind(&solver, vec![of_a]).chosen;
        assert_eq!(off_a, [(of_a, false)]);
    }

    /// Equal positions have equal elements: the model says that the
    /// positions are equal, and the premise says the rest (RC60).
    #[test]
    fn a_premise_that_leaves_a_choice_has_it_from_the_model_rc60() {
        let (mut solver, _, [x, y]) = body();
        let x_is_low = solver.le(&x, &number(3));
        let y_is_low = solver.le(&y, &number(0));
        let not_x = solver.bdd.not(x_is_low);
        let premise = solver.bdd.or(not_x, y_is_low);
        let [of_x, of_y] = [x_is_low, y_is_low].map(|formula| row(&solver, formula));
        let model = |x_is: i128, y_is: i128| {
            let value =
                |term: &LinearTerm, is| (term.as_var().expect("a name"), Int::from_i128(is));
            BTreeMap::from([value(&x, x_is), value(&y, y_is)])
        };
        let chosen = |model| {
            let mut candidate = Candidate::new(&solver, BTreeMap::new());
            assert_eq!(candidate.says(&solver, premise), Says::Choice);
            candidate.choose(&solver, premise, &model);
            let taken = candidate.literals.iter();
            let taken = taken.map(|(atom, literal)| (*atom, literal.holds));
            (taken.collect::<Vec<_>>(), candidate.says(&solver, premise))
        };
        let on_x = vec![solver.first_theory_var + of_x.0];
        // The model has `x ≤ 3`, so the premise says `y ≤ 0`.
        let says = Says::Rows(vec![of_y], on_x.clone());
        assert_eq!(chosen(model(2, 5)), (vec![of_x], says));
        // The model has `x > 3`, so the premise has nothing more to say.
        let other = (of_x.0, !of_x.1);
        let says = Says::Rows(vec![], on_x);
        assert_eq!(chosen(model(4, 5)), (vec![other], says));
    }

    /// A question whose model nobody sees excludes what a refutation rests
    /// on. Its yes names no part of a proof, and the proof is made after it.
    #[test]
    fn a_search_for_a_model_excludes_what_a_refutation_rests_on_rc60() {
        let (mut solver, [a, b], [x, _]) = body();
        let low = solver.le(&x, &number(3));
        let high = solver.le(&number(5), &x);
        solver.add_fact(a, low);
        solver.add_fact(b, high);
        let both = solver.bdd.and(a, b);
        let question = |goal| Question {
            goal,
            reported: false,
            ..ALL
        };
        solver.instantiate_all();
        let way = Way::Model(None);
        let Decision::Proved(empty) = solver.attempt(question(both), &mut 1000, way, None) else {
            panic!("no x is at most 3 and at least 5");
        };
        assert!(empty.parts.is_empty(), "it is no proof");
        let Decision::Proved(proof) = solver.search(question(both)) else {
            panic!("the search proves what it found");
        };
        crate::kernel::validate(&solver.query(both), &proof).expect("a proof");
        let decision = solver.search(question(b));
        assert!(matches!(decision, Decision::Refuted(_)), "b alone can hold");
    }

    /// The first path has `a` and `5 ≤ x`. What excludes the two together
    /// leaves `a` by itself.
    #[test]
    fn a_search_for_a_model_excludes_no_more_than_a_refutation_does_rc60() {
        let (mut solver, [a, b], [x, _]) = body();
        let low = solver.le(&x, &number(3));
        let high = solver.le(&number(5), &x);
        solver.add_fact(a, low);
        let high_or_b = solver.bdd.or(high, b);
        let question = Question {
            goal: solver.bdd.and(a, high_or_b),
            reported: false,
            ..ALL
        };
        solver.instantiate_all();
        let before = counts::now();
        let decision = solver.attempt(question, &mut 1000, Way::Model(None), None);
        let Decision::Refuted(model) = decision else {
            panic!("a and b can hold");
        };
        assert_eq!(counts::now().since(&before).refuted, 1);
        assert_eq!([0, 1].map(|var| model.bool_model[&var]), [true, true]);
    }

    /// A lemma can refute each candidate for another reason, and the search
    /// for a model excludes each reason by itself.
    #[test]
    fn a_search_for_a_model_uses_a_lemma_for_every_reason_rc60() {
        let site = |name: &str| (name.to_string(), "yes".to_string());
        let mut solver = Solver::new(["a", "b", "c"].map(site).to_vec());
        let x = solver.fresh_var("x".to_string(), Some(IntType::I32), true);
        let x = LinearTerm::var(x);
        let low = solver.le(&x, &number(3));
        let mut any = bdd::FALSE;
        for of in [0, 1, 2].map(|var| solver.bdd.variable(var)) {
            solver.add_fact(of, low);
            any = solver.bdd.or(any, of);
        }
        let high = solver.le(&number(5), &x);
        let goal = solver.bdd.and(any, high);
        solver.instantiate_all();
        let before = counts::now();
        let question = Question {
            goal,
            reported: false,
            ..ALL
        };
        let decision = solver.attempt(question, &mut 1000, Way::Model(None), None);
        assert!(matches!(decision, Decision::Proved(_)));
        let made = counts::now().since(&before);
        assert_eq!((made.refuted, made.lemmas_reused), (1, 2));
    }

    /// The paths of a search for a model follow the last model that is on
    /// the histories of the goal. Without one they would select as little as
    /// can be.
    #[test]
    fn a_search_for_a_model_begins_near_an_earlier_one_rc60() {
        let site = |name: &str| (name.to_string(), "yes".to_string());
        let mut solver = Solver::new(["a", "b", "c"].map(site).to_vec());
        let [a, b, c] = [0, 1, 2].map(|var| solver.bdd.variable(var));
        let [not_a, not_b] = [a, b].map(|of| solver.bdd.not(of));
        let found = |solver: &mut Solver, goal| {
            assert!(solver.decide_unreported(goal).is_none(), "it has a model");
            // With a new premise no earlier model answers a question.
            solver.add_fact(c, bdd::TRUE);
            let (path, _) = solver.models.found.last().expect("the model");
            [0, 1].map(|var| path.get(&var).copied().unwrap_or(false))
        };
        let only_a = solver.bdd.and(a, not_b);
        let only_b = solver.bdd.and(not_a, b);
        let one = solver.bdd.or(only_a, only_b);
        assert_eq!(found(&mut solver, one), [false, true]);
        assert_eq!(found(&mut solver, only_a), [true, false]);
        assert_eq!(found(&mut solver, one), [true, false]);
        // The last model does not have `a`, and one before it answers.
        let a_and_c = solver.bdd.and(a, c);
        assert_eq!(found(&mut solver, a_and_c), [true, false]);
        assert_eq!(found(&mut solver, only_b), [false, true]);
        let b_or_c = solver.bdd.or(b, c);
        let goal = solver.bdd.and(a, b_or_c);
        assert_eq!(found(&mut solver, goal), [true, false]);
    }

    /// The last model has `a`, and beside it are rows without an integer
    /// point, which no search ends on within the steps. The search near that
    /// model has half of them, and the next one finds the model without `a`.
    #[test]
    fn a_search_for_a_model_takes_half_of_the_steps_rc60() {
        let (mut solver, [a, b], [x, y]) = body();
        assert!(solver.decide_unreported(a).is_none());
        // `1 ≤ m·x - (m - 1)·y ≤ 3` and `4 ≤ y ≤ m`.
        let many = Int::from_i128(1_000_000);
        let fewer = Int::from_i128(-999_999);
        let between = x.scale(&many).add(&y.scale(&fewer));
        let wedge = [
            solver.le(&number(1), &between),
            solver.le(&between, &number(3)),
            solver.le(&number(4), &y),
            solver.le(&y, &number(1_000_000)),
        ];
        let not_a = solver.bdd.not(a);
        let with_a = wedge
            .into_iter()
            .fold(a, |all, row| solver.bdd.and(all, row));
        let without = solver.bdd.and(not_a, b);
        let goal = solver.bdd.or(with_a, without);
        solver.step_limit = 10_000;
        let before = counts::now();
        assert!(solver.decide_unreported(goal).is_none(), "b alone can hold");
        assert_eq!(counts::now().since(&before).candidates, 2);
    }

    /// Each of 2⁹ combinations fails the premise by itself. The search for a
    /// model ends at its count of nodes, and the proof takes the premise
    /// whole.
    #[test]
    fn a_search_for_a_model_leaves_steps_for_the_proof_rc60() {
        let site = |n: usize| (format!("s{n}"), "yes".to_string());
        let mut solver = Solver::new((0..10).map(site).collect());
        let mut odd = bdd::FALSE;
        for var in (0..10).rev() {
            let atom = solver.bdd.variable(var);
            let same = solver.bdd.iff(atom, odd);
            odd = solver.bdd.not(same);
        }
        let even = solver.bdd.not(odd);
        solver.add_fact(bdd::TRUE, odd);
        solver.step_limit = 400;
        let before = counts::now();
        let decision = solver.decide_unreported(even);
        let Some(Decision::Proved(proof)) = decision else {
            panic!("no number of alternatives is odd and even");
        };
        let tried = counts::now().since(&before).candidates;
        assert!(tried < 8, "{tried} candidates");
        crate::kernel::validate(&solver.query(even), &proof).expect("a proof");
    }

    /// The premises that leave no choice are rows of the theory check. The
    /// proof names those on which a refutation rests, and no other premise
    /// that a model failed.
    #[test]
    fn a_proof_names_the_premises_that_its_refutations_rest_on() {
        let (mut solver, [a, b], [x, y]) = body();
        let x_is_three = solver.eq(&x, &number(3));
        let y_is_four = solver.eq(&y, &number(4));
        let y_is_five = solver.eq(&y, &number(5));
        solver.add_fact(b, y_is_five);
        solver.add_fact(a, x_is_three);
        solver.add_fact(a, y_is_four);
        let small = solver.lt(&x, &number(3));
        let on_a = solver.bdd.and(a, small);
        let off_b = solver.bdd.not(b);
        let goal = solver.bdd.and(on_a, off_b);
        solver.instantiate_all();
        for way in [Way::Proof, Way::Short] {
            let question = Question { goal, ..ALL };
            let Decision::Proved(proof) = solver.attempt(question, &mut 1000, way, None) else {
                panic!("x is 3 where a holds");
            };
            let is_fact = |part: &&Part| matches!(part, Part::Fact(_));
            let facts: Vec<&Part> = proof.parts.iter().filter(is_fact).collect();
            assert_eq!(facts, [&Part::Fact(1)]);
            crate::kernel::validate(&solver.query(goal), &proof).expect("a proof");
        }
    }

    /// RC35: a term of a row has its instance before the rows are checked,
    /// also where the instance leaves a choice.
    #[test]
    fn a_term_of_a_row_has_its_instance_before_the_check() {
        let (mut solver, _, [x, y]) = body();
        let quotient = AtomTerm::Div(x.clone(), y.clone());
        let quotient = LinearTerm::var(solver.intern_term(quotient));
        let goal = solver.le(&number(1), &quotient);
        solver.instantiate_all();
        let instance = |term: &LinearTerm| {
            let instance = solver.term_instances[&term.as_var().expect("a term")];
            solver.facts.len() + instance
        };
        let (of_quotient, of_x) = (instance(&quotient), instance(&x));
        let mut budget = 1000;
        let question = Question { goal, ..ALL };
        let mut attempt = Attempt::new(&mut solver, question, &mut budget, Way::Short, None);
        let path = attempt.path().expect("the row alone has a path");
        let mut candidate = Candidate::new(attempt.solver, path);
        let whole = attempt.complete(&mut candidate);
        assert!(matches!(whole, Ok(false)), "the quotient is a choice");
        assert!(attempt.uses[of_quotient] == Use::Joined);
        assert!(attempt.uses[of_x] == Use::None, "no row has x yet");
    }
}
