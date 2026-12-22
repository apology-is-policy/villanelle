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

use super::equations::Equations;
use super::{Decision, Shown, Solver, Truth};
use crate::bdd::{self, Formula};
use crate::counts;
use crate::int::Int;
use crate::lia;
use crate::terms::{Certificate, Instance, Part, Row, TermId, TheoryAtomId, TheoryLemma};
use std::collections::{BTreeMap, HashSet};

/// What a query asks: whether `goal` has a model, and what a report of one
/// shows.
#[derive(Clone, Copy)]
pub(super) struct Question<'a> {
    pub goal: Formula,
    pub shown: &'a [Shown],
    pub in_loop: bool,
}

/// Why an attempt ends without an answer.
enum Stop {
    /// The steps of the question are spent, or those of its first attempt.
    Spent,
    /// The procedure contradicted itself.
    Fault(String),
}

/// What the search does with a premise.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// No model has failed it yet, and no row has its term.
    None,
    /// It is asked what it says of each candidate.
    Asked,
    /// The diagram has it.
    Joined,
}

/// What a premise says of a candidate.
#[derive(Debug, PartialEq, Eq)]
enum Says {
    /// Each of these rows holds. With no row the premise holds as it is.
    Rows(Vec<(TheoryAtomId, bool)>, Trail),
    /// The premise fails.
    Never(Trail),
    /// More than one way is left to satisfy it.
    Choice,
}

/// The rows by which a premise was followed.
#[derive(Debug, Default, PartialEq, Eq)]
struct Trail {
    /// Those that the path of the candidate does not have.
    used: Vec<TheoryAtomId>,
    /// Those that the candidate did not have, but that its rows give: the
    /// row, whether it holds, and the rows that say so.
    implied: Vec<(TheoryAtomId, bool, Vec<TheoryAtomId>)>,
}

/// Why a candidate has a row.
enum Reason {
    /// Its path tests the row.
    Path,
    /// The premise says so, by those rows of other premises.
    Premise(usize, Vec<TheoryAtomId>),
    /// Those rows give it ([`Equations`]).
    Implied(Vec<TheoryAtomId>),
}

struct Literal {
    holds: bool,
    reason: Reason,
}

/// A path of the diagram, with the rows that the premises add to it.
struct Candidate {
    /// The variables on the path.
    path: BTreeMap<usize, bool>,
    literals: BTreeMap<TheoryAtomId, Literal>,
    equations: Equations,
}

impl Candidate {
    fn new(solver: &Solver, path: BTreeMap<usize, bool>) -> Candidate {
        let mut candidate = Candidate {
            path: BTreeMap::new(),
            literals: BTreeMap::new(),
            equations: Equations::default(),
        };
        for (var, &holds) in &path {
            if let Some(atom) = var.checked_sub(solver.first_theory_var) {
                candidate.add(solver, atom, holds, Reason::Path);
            }
        }
        candidate.path = path;
        candidate
    }

    fn add(&mut self, solver: &Solver, atom: TheoryAtomId, holds: bool, reason: Reason) {
        if !matches!(reason, Reason::Implied(_)) {
            let row = &solver.theory_atoms[atom];
            self.equations.add(atom, row, holds);
        }
        self.literals.insert(atom, Literal { holds, reason });
    }

    /// Follows `formula` through the variables that have a value here. A
    /// history atom that the path does not test is false, as it is in the
    /// model of the candidate.
    fn follow(&self, solver: &Solver, mut formula: Formula, trail: &mut Trail) -> Formula {
        while formula >= 2 {
            let node = solver.bdd.node(formula);
            let holds = match node.var.checked_sub(solver.first_theory_var) {
                None => self.path.get(&node.var).copied().unwrap_or(false),
                Some(atom) => {
                    if let Some(literal) = self.literals.get(&atom) {
                        if !matches!(literal.reason, Reason::Path) {
                            trail.used.push(atom);
                        }
                        literal.holds
                    } else if let Some((holds, by)) =
                        self.equations.decide(&solver.theory_atoms[atom])
                    {
                        trail.used.push(atom);
                        trail.implied.push((atom, holds, by));
                        holds
                    } else {
                        break;
                    }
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
        let mut trail = Trail::default();
        let mut formula = self.follow(solver, premise, &mut trail);
        while formula >= 2 {
            let node = solver.bdd.node(formula);
            let low = self.follow(solver, node.low, &mut trail);
            let high = self.follow(solver, node.high, &mut trail);
            let holds = low == bdd::FALSE;
            if !holds && high != bdd::FALSE {
                return Says::Choice;
            }
            rows.push((node.var - solver.first_theory_var, holds));
            formula = if holds { high } else { low };
        }
        if formula == bdd::TRUE {
            Says::Rows(rows, trail)
        } else {
            Says::Never(trail)
        }
    }

    /// Adds the rows that the premise at a position says, and gives the rows
    /// of its trail their reasons.
    fn give(
        &mut self,
        solver: &Solver,
        premise: usize,
        rows: Vec<(TheoryAtomId, bool)>,
        trail: Trail,
    ) {
        let used = self.note(solver, trail);
        for (atom, holds) in rows {
            self.add(solver, atom, holds, Reason::Premise(premise, used.clone()));
        }
    }

    /// Adds the rows of a trail that the candidate did not have.
    fn note(&mut self, solver: &Solver, trail: Trail) -> Vec<TheoryAtomId> {
        for (atom, holds, by) in trail.implied {
            self.add(solver, atom, holds, Reason::Implied(by));
        }
        trail.used
    }

    /// The premises on which the rows `atoms` rest, and those of the rows
    /// behind them that others imply.
    fn behind(
        &self,
        atoms: impl IntoIterator<Item = TheoryAtomId>,
    ) -> (Vec<usize>, Vec<TheoryAtomId>) {
        let mut open: Vec<TheoryAtomId> = atoms.into_iter().collect();
        let mut seen = HashSet::new();
        let (mut premises, mut implied) = (Vec::new(), Vec::new());
        while let Some(atom) = open.pop() {
            if !seen.insert(atom) {
                continue;
            }
            match self.literals.get(&atom).map(|literal| &literal.reason) {
                Some(Reason::Premise(premise, used)) => {
                    premises.push(*premise);
                    open.extend(used);
                }
                Some(Reason::Implied(by)) => {
                    implied.push(atom);
                    open.extend(by);
                }
                Some(Reason::Path) | None => {}
            }
        }
        premises.sort_unstable();
        premises.dedup();
        (premises, implied)
    }

    /// Whether the candidate has every row that the lemma excludes together.
    fn meets(&self, lemma: &TheoryLemma) -> bool {
        lemma.literals.iter().all(|(atom, holds)| {
            let literal = self.literals.get(atom);
            literal.is_some_and(|literal| literal.holds == *holds)
        })
    }

    /// The rows that the theory check decides. It needs none that others
    /// imply.
    fn chosen(&self) -> Vec<(TheoryAtomId, bool)> {
        let of_its_own = |(_, literal): &(&TheoryAtomId, &Literal)| {
            !matches!(literal.reason, Reason::Implied(_))
        };
        let literals = self.literals.iter().filter(of_its_own);
        literals
            .map(|(&atom, literal)| (atom, literal.holds))
            .collect()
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
        attempt.run().unwrap_or_else(|stop| match stop {
            Stop::Spent => Decision::Limit { steps },
            Stop::Fault(fault) => Decision::Fault(fault),
        })
    }

    fn rows(&self, literals: &[(TheoryAtomId, bool)]) -> Vec<Row> {
        let row = |&(atom, holds): &(TheoryAtomId, bool)| {
            let row = &self.theory_atoms[atom];
            if holds { row.clone() } else { row.complement() }
        };
        literals.iter().map(row).collect()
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

    fn run(mut self) -> Result<Decision, Stop> {
        for at in 0..self.solver.structure.len() {
            self.conjoin(self.solver.structure[at])?;
            self.parts.push(Part::Structure(at));
        }
        while let Some(path) = self.path() {
            if *self.budget == 0 {
                return Err(Stop::Spent);
            }
            *self.budget -= 1;
            counts::count(|counts| counts.candidates += 1);
            let Some(candidate) = self.candidate(path)? else {
                continue;
            };
            if self.meets_a_lemma(&candidate)? {
                continue;
            }
            let chosen = candidate.chosen();
            let rows = self.solver.rows(&chosen);
            counts::count(|counts| {
                counts.theory_checks += 1;
                counts.rows += rows.len() as u64;
            });
            match lia::solve(&rows, self.budget) {
                lia::Outcome::Limit => return Err(Stop::Spent),
                lia::Outcome::Unsat { proof, literals } => {
                    counts::count(|counts| counts.refuted += 1);
                    let literals = literals.iter().map(|&at| chosen[at]).collect();
                    let lemma = TheoryLemma { literals, proof };
                    self.learned.push(true);
                    self.solver.lemmas.push(lemma.clone());
                    self.learn(lemma, &candidate)?;
                }
                lia::Outcome::Sat(model) => {
                    counts::count(|counts| counts.models += 1);
                    if let Some(decision) = self.answer(&candidate, &rows, model)? {
                        return Ok(decision);
                    }
                }
            }
        }
        Ok(Decision::Proved(Certificate { parts: self.parts }))
    }

    fn path(&self) -> Option<BTreeMap<usize, bool>> {
        match self.node_end {
            Some(_) => self.solver.bdd.witness(self.working),
            None => self.solver.bdd.shortest_witness(self.working),
        }
    }

    /// Conjoins `formula` with the diagram, within the steps left.
    fn conjoin(&mut self, formula: Formula) -> Result<(), Stop> {
        let nodes = self.solver.bdd.nodes_made();
        let room = self.node_end.map(|end| end.saturating_sub(nodes) as u64);
        let given = room.map_or(*self.budget, |room| room.min(*self.budget));
        let mut share = given;
        let both = self.solver.conjoin(self.working, formula, &mut share);
        *self.budget -= given - share;
        self.working = both.ok_or(Stop::Spent)?;
        Ok(())
    }

    /// Conjoins those of `premises` that the diagram does not have.
    fn join(&mut self, premises: Vec<usize>) -> Result<(), Stop> {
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

    /// Conjoins a lemma that excludes the candidate, and what the rows of the
    /// lemma rest on.
    fn learn(&mut self, lemma: TheoryLemma, candidate: &Candidate) -> Result<(), Stop> {
        let atoms: Vec<_> = lemma.literals.iter().map(|(atom, _)| *atom).collect();
        let formula = self.solver.lemma_formula(&lemma);
        self.parts.push(Part::Lemma(lemma));
        self.conjoin(formula)?;
        self.join_behind(candidate, atoms)
    }

    /// Conjoins what the rows `atoms` of the candidate rest on: premises, and
    /// a lemma for each row that others imply.
    fn join_behind(&mut self, candidate: &Candidate, atoms: Vec<TheoryAtomId>) -> Result<(), Stop> {
        let (premises, implied) = candidate.behind(atoms);
        for atom in implied {
            self.learn_implied(candidate, atom)?;
        }
        self.join(premises)
    }

    /// Conjoins the lemma that the rows behind an implied row give it.
    fn learn_implied(&mut self, candidate: &Candidate, atom: TheoryAtomId) -> Result<(), Stop> {
        let literals = &candidate.literals;
        let Reason::Implied(by) = &literals[&atom].reason else {
            return Ok(());
        };
        let mut apart: Vec<_> = by.iter().map(|at| (*at, literals[at].holds)).collect();
        apart.push((atom, !literals[&atom].holds));
        let excluded =
            |lemma: &TheoryLemma| lemma.literals.iter().all(|literal| apart.contains(literal));
        let at = match self.solver.lemmas.iter().position(excluded) {
            Some(known) => known,
            None => {
                let rows = self.solver.rows(&apart);
                let (proof, literals) = match lia::solve(&rows, self.budget) {
                    lia::Outcome::Unsat { proof, literals } => (proof, literals),
                    lia::Outcome::Limit => return Err(Stop::Spent),
                    lia::Outcome::Sat(_) => {
                        return Err(Stop::Fault(format!("{rows:?} do not exclude each other")));
                    }
                };
                let literals = literals.iter().map(|&at| apart[at]).collect();
                self.learned.push(false);
                self.solver.lemmas.push(TheoryLemma { literals, proof });
                self.learned.len() - 1
            }
        };
        if !std::mem::replace(&mut self.learned[at], true) {
            let lemma = self.solver.lemmas[at].clone();
            let formula = self.solver.lemma_formula(&lemma);
            self.parts.push(Part::Lemma(lemma));
            self.conjoin(formula)?;
        }
        Ok(())
    }

    /// Learns the first lemma of the body that excludes the candidate, and
    /// says whether there is one.
    fn meets_a_lemma(&mut self, candidate: &Candidate) -> Result<bool, Stop> {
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
    fn candidate(&mut self, path: BTreeMap<usize, bool>) -> Result<Option<Candidate>, Stop> {
        let mut candidate = Candidate::new(self.solver, path);
        self.asked.retain(|at| self.uses[*at] != Use::Joined);
        let mut open = self.asked.clone();
        let mut mentioned = HashSet::new();
        loop {
            open.extend(self.ask_of_terms(&candidate, &mut mentioned));
            let rows = candidate.literals.len();
            let mut choices = Vec::new();
            for at in open {
                match candidate.says(self.solver, self.solver.premise(at)) {
                    Says::Choice => choices.push(at),
                    Says::Rows(rows, trail) => candidate.give(self.solver, at, rows, trail),
                    Says::Never(trail) => {
                        let used = candidate.note(self.solver, trail);
                        self.join_behind(&candidate, used)?;
                        self.join(vec![at])?;
                        return Ok(None);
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
            return Ok(Some(candidate));
        }
        self.join(open)?;
        Ok(None)
    }

    /// Asks the instances of the terms that the rows of the candidate
    /// mention, where the search has no use of them yet.
    fn ask_of_terms(
        &mut self,
        candidate: &Candidate,
        mentioned: &mut HashSet<TermId>,
    ) -> Vec<usize> {
        let mut asked = Vec::new();
        for &atom in candidate.literals.keys() {
            for &term in self.solver.theory_atoms[atom].coeffs.keys() {
                if mentioned.insert(term)
                    && let Some(instance) = self.solver.term_instances.get(&term)
                    && self.uses[self.solver.facts.len() + instance] == Use::None
                {
                    asked.push(self.solver.facts.len() + instance);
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
        candidate: &Candidate,
        rows: &[Row],
        mut model: BTreeMap<TermId, Int>,
    ) -> Result<Option<Decision>, Stop> {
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
            self.uses[*at] != Use::Joined
                && !self.solver.holds_in(self.solver.premise(*at), &mut truth)
        };
        let failed: Vec<usize> = (0..self.uses.len()).filter(fails).collect();
        if !failed.is_empty() {
            self.use_failed(candidate, failed)?;
            return Ok(None);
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

    /// The premises that a model failed are asked from now on where they
    /// leave this candidate no choice. Only where none does, the diagram
    /// gets them: all in the first attempt, and in the second the first,
    /// which can exclude the model before a premise is added that the next
    /// model may satisfy.
    fn use_failed(&mut self, candidate: &Candidate, failed: Vec<usize>) -> Result<(), Stop> {
        let (mut choices, rows): (Vec<usize>, Vec<usize>) = failed.into_iter().partition(|at| {
            let premise = self.solver.premise(*at);
            candidate.says(self.solver, premise) == Says::Choice
        });
        for &at in &rows {
            self.ask(at);
        }
        if !rows.is_empty() {
            return Ok(());
        }
        if self.node_end.is_none() {
            choices.truncate(1);
        }
        self.join(choices)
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
        assert_eq!(
            off.says(&solver, where_a),
            Says::Rows(vec![], Trail::default())
        );

        // On it an equation is two rows, and a choice is none.
        let mut candidate = on_a(&[]);
        let mut both = vec![row(&solver, up_to), row(&solver, from)];
        let Says::Rows(mut rows, trail) = candidate.says(&solver, where_a) else {
            panic!("an equation leaves no choice");
        };
        rows.sort_unstable();
        both.sort_unstable();
        assert_eq!((rows, trail), (both, Trail::default()));
        assert_eq!(candidate.says(&solver, either), Says::Choice);

        // Where the path excludes one of two, the other is left, and it
        // rests on no premise.
        let path = on_a(&[above_row]);
        let left = Says::Rows(vec![below_row], Trail::default());
        assert_eq!(path.says(&solver, either), left);
        assert_eq!(path.says(&solver, where_a), Says::Never(Trail::default()));
        assert_eq!(path.behind([above_row.0]), (vec![], vec![]));

        // Where another premise excludes it, that premise is behind it.
        candidate.give(&solver, 7, vec![above_row], Trail::default());
        let by = |used: TheoryAtomId| Trail {
            used: vec![used],
            implied: Vec::new(),
        };
        let left = Says::Rows(vec![below_row], by(above_row.0));
        assert_eq!(candidate.says(&solver, either), left);
        let fails = Says::Never(by(above_row.0));
        assert_eq!(candidate.says(&solver, up_to), fails);
        candidate.give(&solver, 9, vec![below_row], by(above_row.0));
        assert_eq!(candidate.behind([below_row.0]), (vec![7, 9], vec![]));
        assert_eq!(candidate.behind([above_row.0]), (vec![7], vec![]));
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
