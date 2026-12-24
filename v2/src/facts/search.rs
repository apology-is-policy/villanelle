//! The search for a proof or a model of a query (`docs/v2/facts.md`,
//! section 7, the note on the search of the crate).
//!
//! A diagram has the goal, `Ω` and what the search has learned. Each path
//! to true is a candidate: some alternatives, and rows of integers. The
//! theory check refutes the rows or gives a model of them, and a model is
//! an answer once every premise holds in it. A premise that a model fails
//! can leave a candidate no choice. It is then a few more rows of the
//! theory check, and joins the diagram only when a refutation rests on it.
//! Any other premise joins the diagram, which divides its cases.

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
}

/// The steps of the question are spent, or those of its first attempt.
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

/// What a premise says of a candidate. The atoms at the end of the first
/// two are rows that other premises gave, on which the answer rests.
#[derive(Debug, PartialEq, Eq)]
enum Says {
    /// Each of these rows holds. With no row the premise holds as it is.
    Rows(Vec<(TheoryAtomId, bool)>, Vec<TheoryAtomId>),
    /// The premise fails.
    Never(Vec<TheoryAtomId>),
    /// More than one way is left to satisfy it.
    Choice,
}

/// Whether a row of a candidate holds, and why.
struct Literal {
    holds: bool,
    /// The premise that says so, and the rows of other premises on which
    /// that rests. The path of the candidate has a row without a premise.
    from: Option<(usize, Vec<TheoryAtomId>)>,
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
    /// model of the candidate. Notes in `used` the rows of premises that
    /// it went by.
    fn follow(
        &self,
        solver: &Solver,
        mut formula: Formula,
        used: &mut Vec<TheoryAtomId>,
    ) -> Formula {
        while formula >= 2 {
            let node = solver.bdd.node(formula);
            let holds = match node.var.checked_sub(solver.first_theory_var) {
                None => self.path.get(&node.var).copied().unwrap_or(false),
                Some(atom) => {
                    let Some(literal) = self.literals.get(&atom) else {
                        break;
                    };
                    if literal.from.is_some() {
                        used.push(atom);
                    }
                    literal.holds
                }
            };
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
    /// rows `used` of other premises.
    fn give(&mut self, premise: usize, rows: Vec<(TheoryAtomId, bool)>, used: &[TheoryAtomId]) {
        for (atom, holds) in rows {
            let from = Some((premise, used.to_vec()));
            self.literals.insert(atom, Literal { holds, from });
        }
    }

    /// The premises on which the rows `atoms` rest.
    fn behind(&self, atoms: impl IntoIterator<Item = TheoryAtomId>) -> Vec<usize> {
        let mut open: Vec<TheoryAtomId> = atoms.into_iter().collect();
        let mut seen = HashSet::new();
        let mut premises = Vec::new();
        while let Some(atom) = open.pop() {
            if seen.insert(atom)
                && let Some(literal) = self.literals.get(&atom)
                && let Some((premise, used)) = &literal.from
            {
                premises.push(*premise);
                open.extend(used);
            }
        }
        premises.sort_unstable();
        premises.dedup();
        premises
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
    /// The count of nodes at which the first attempt ends. The second has
    /// none: it adds one failed premise at a time and prefers short paths.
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

impl Solver {
    /// Two attempts share the steps of the question. The first adds every
    /// failed premise of a model. If its diagram grows large, the second
    /// begins at the goal again, with the lemmas already proved, and adds
    /// one failed premise at a time on paths with the fewest selected
    /// outcomes, then the fewest variables. In either order a model must
    /// satisfy all premises, and the kernel checks every part of a proof.
    pub(super) fn search(&mut self, question: Question) -> Decision {
        self.instantiate_all();
        counts::count(|counts| counts.queries += 1);
        let mut budget = self.step_limit;
        let allowance = usize::try_from(budget / 16).unwrap_or(usize::MAX);
        let end = self.bdd.nodes_made().saturating_add(allowance);
        let decision = self.attempt(question, &mut budget, Some(end));
        if matches!(decision, Decision::Limit { .. }) && budget > 0 && self.bdd.nodes_made() >= end
        {
            self.attempt(question, &mut budget, None)
        } else {
            decision
        }
    }

    fn attempt(
        &mut self,
        question: Question,
        budget: &mut u64,
        node_end: Option<usize>,
    ) -> Decision {
        let steps = self.step_limit;
        let attempt = Attempt::new(self, question, budget, node_end);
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
        };
        let count = self.facts.len() + self.instances.len();
        let of_a_term: Vec<bool> = (0..count).map(|at| self.is_of_a_term(at)).collect();
        let mut attempt = Attempt::new(self, question, &mut budget, Some(usize::MAX));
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
        node_end: Option<usize>,
    ) -> Attempt<'a> {
        Attempt {
            question,
            budget,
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
        for at in 0..self.solver.structure.len() {
            self.conjoin(self.solver.structure[at])?;
            self.parts.push(Part::Structure(at));
        }
        self.search()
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
                    self.learned.push(true);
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

    fn path(&self) -> Option<BTreeMap<usize, bool>> {
        match self.node_end {
            Some(_) => self.solver.bdd.witness(self.working),
            None => self.solver.bdd.shortest_witness(self.working),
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
        let premises = candidate.behind(lemma.literals.iter().map(|(atom, _)| *atom));
        let formula = self.solver.lemma_formula(&lemma);
        self.parts.push(Part::Lemma(lemma));
        self.conjoin(formula)?;
        self.join(premises)
    }

    /// Learns the first lemma of the body that excludes the candidate, and
    /// says whether there is one.
    fn meets_a_lemma(&mut self, candidate: &Candidate) -> Result<bool, Spent> {
        let met = |at: &usize| !self.learned[*at] && candidate.meets(&self.solver.lemmas[*at]);
        let Some(at) = (0..self.learned.len()).find(met) else {
            return Ok(false);
        };
        self.learned[at] = true;
        counts::count(|counts| counts.lemmas_reused += 1);
        self.learn(self.solver.lemmas[at].clone(), candidate)?;
        Ok(true)
    }

    fn ask(&mut self, at: usize) {
        self.uses[at] = Use::Asked;
        self.asked.push(at);
    }

    /// The candidate of a path, with the rows that the premises give it, or
    /// nothing where the diagram has got a premise that divides or excludes
    /// it.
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
                        let mut premises = candidate.behind(used);
                        premises.push(at);
                        self.join(premises)?;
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
        let Decision::Refuted(model) = solver.attempt(ALL, &mut 1000, None) else {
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
        let Decision::Proved(proof) = solver.attempt(question, &mut 1000, None) else {
            panic!("both facts hold in every model");
        };
        crate::kernel::validate(&solver.query(missing), &proof).expect("a proof of both facts");
        assert!(matches!(
            solver.attempt(question, &mut 1, None),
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
            let Decision::Proved(proof) = solver.attempt(question, &mut 1000, None) else {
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
            let mut attempt = Attempt::new(&mut solver, ALL, &mut steps_left, None);
            let Ok((_, literals)) = attempt.nearest(&candidate, &rows, proof, literals) else {
                panic!("the steps suffice");
            };
            candidate.behind(literals.into_iter().map(|at| atoms[at]))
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

        // Off its history a premise says nothing.
        let off = Candidate::new(&solver, BTreeMap::new());
        assert_eq!(off.says(&solver, where_a), Says::Rows(vec![], vec![]));

        // On it an equation is two rows, and a choice is none.
        let mut candidate = on_a(&[]);
        let mut both = vec![row(&solver, up_to), row(&solver, from)];
        let Says::Rows(mut rows, used) = candidate.says(&solver, where_a) else {
            panic!("an equation leaves no choice");
        };
        rows.sort_unstable();
        both.sort_unstable();
        assert_eq!((rows, used), (both, vec![]));
        assert_eq!(candidate.says(&solver, either), Says::Choice);

        // Where the path excludes one of two, the other is left, and it
        // rests on no premise.
        let path = on_a(&[above_row]);
        let left = Says::Rows(vec![below_row], vec![]);
        assert_eq!(path.says(&solver, either), left);
        assert_eq!(path.says(&solver, where_a), Says::Never(vec![]));
        assert_eq!(path.behind([above_row.0]), [0usize; 0]);

        // Where another premise excludes it, that premise is behind it.
        candidate.give(7, vec![above_row], &[]);
        let left = Says::Rows(vec![below_row], vec![above_row.0]);
        assert_eq!(candidate.says(&solver, either), left);
        let fails = Says::Never(vec![above_row.0]);
        assert_eq!(candidate.says(&solver, up_to), fails);
        candidate.give(9, vec![below_row], &[above_row.0]);
        assert_eq!(candidate.behind([below_row.0]), [7, 9]);
        assert_eq!(candidate.behind([above_row.0]), [7]);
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
        for node_end in [Some(usize::MAX), None] {
            let question = Question { goal, ..ALL };
            let Decision::Proved(proof) = solver.attempt(question, &mut 1000, node_end) else {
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
        let mut attempt = Attempt::new(&mut solver, question, &mut budget, None);
        let path = attempt.path().expect("the row alone has a path");
        let candidate = attempt.candidate(path);
        assert!(matches!(candidate, Ok(None)), "the quotient is a choice");
        assert!(attempt.uses[of_quotient] == Use::Joined);
        assert!(attempt.uses[of_x] == Use::None, "no row has x yet");
    }
}
