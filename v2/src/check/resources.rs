//! The policies of resources ([PL7] of `docs/v2/core.md`, section 7.9).
//!
//! Each policy that a type of resource keeps is checked for the program as a
//! whole. A body is walked once for the resources that come from outside it,
//! those that it takes out of a store and those that an operation makes, and
//! once for each place of its parameters and each state in which it is given
//! one there. As for the policy of a control, walks that ask only whether a
//! history can happen come first, until nothing new is found. Then each body
//! is walked once more, and the obligations are asked there.

use super::flows::Flows;
use super::policies::Judge;
use super::skeletons;
use super::{Error, StatementPlace, kernel_message};
use crate::bdd::{self, Bdd, Formula};
use crate::flow::{
    Act, Beginning, By, Ends, Flow, Followed, From, Gift, Given, Held, Holding, How, Kind, Move,
    PlaceId, Protocol, RUN, Runs, Step, Summary, Table, To,
};
use crate::skeleton::{Around, Machine};
use crate::typed::{
    ControlId, PolicyDef, PolicyEvent, PolicyId, PolicyRule, PolicyTarget, ResourceDef, ResourceId,
    StateId,
};
use std::collections::{BTreeMap, BTreeSet};

/// The first statement found that leads to a beginning.
#[derive(Clone, Copy)]
struct Way {
    from: usize,
    line: u32,
    place: StatementPlace,
    histories: Formula,
    does: &'static str,
}

/// A body with what it is given.
struct Found {
    beginning: Beginning,
    way: Option<Way>,
    /// The bodies whose walk reads the summary.
    users: BTreeSet<usize>,
}

/// The walk of a body.
struct Walk<'f> {
    from: usize,
    body: usize,
    gift: Option<Gift>,
    flow: &'f Flow,
    parents: &'f [Option<usize>],
    /// Whether the obligations are asked.
    asks: bool,
    place: StatementPlace,
    line: u32,
    summary: Summary,
    /// For each lexical boundary whose work is walked, innermost last, what
    /// is held where a statement of it may fault ([PL4]).
    faults: Vec<Holding>,
    /// What goes round in each loop whose body is walked ([PL3]).
    rounds: BTreeMap<usize, Holding>,
    /// The atoms of the body of each of these loops.
    inside: BTreeMap<usize, &'f BTreeSet<usize>>,
    /// For each of these loops, innermost last, its block and what its `□`
    /// leave with.
    leaves: Vec<(usize, Holding)>,
    /// `H` of each loop, for what was held where it began.
    heads: BTreeMap<(usize, Holding), Holding>,
}

/// A way in which an operation completes: an alternative, or a fault.
type Completes = Option<usize>;

struct Check<'f, 'p> {
    judge: &'f mut Judge<'p>,
    flows: &'f Flows,
    machine: Machine,
    policy: &'p PolicyDef,
    resource: ResourceId,
    table: Table,
    found: Vec<Found>,
    places: BTreeMap<(usize, Option<Gift>), usize>,
    /// Those to walk again: what they read has grown.
    pending: BTreeSet<usize>,
    /// The states that no store is said to have.
    without: &'f BTreeSet<StateId>,
    /// Where the stores have their states from.
    sources: Vec<(StateId, Source)>,
}

/// Where stores have a state from.
#[derive(Clone, Copy)]
enum Source {
    /// The host gives them to this control, at which the program begins.
    Given(usize),
    /// The first statement found that leaves a resource there.
    Left(Way),
}

/// Checks the policies of a type of resource, and has the kernel hold what it
/// finds to the rule ([V6]).
pub(super) fn check_all(
    judge: &mut Judge,
    flows: Flows,
    resource: ResourceId,
) -> Result<Followed, Error> {
    let program = judge.program;
    let ResourceDef { name, keeps, .. } = &program.resources[resource];
    let (entries, run) = entries(&flows, program.controls.len());
    let mut proofs = Vec::new();
    for &policy in keeps {
        let asked = Asked {
            flows: &flows,
            entries: &entries,
            run: &run,
            resource,
            policy,
        };
        let proof = search(judge, asked, &BTreeSet::new());
        proofs.push(proof.map_err(|refused| least(judge, asked, refused))?);
    }
    // The kernel is given every body, and finds itself which are run.
    let followed = Followed {
        resource: name.clone(),
        flows: flows.bodies,
        proofs,
    };
    judge.validate_followed(&followed).map_err(|error| Error {
        control: name.clone(),
        line: 0,
        clause: "V1",
        message: kernel_message(&error),
        counterexample: None,
    })?;
    Ok(followed)
}

/// One policy of a type of resource, and what it is asked of.
#[derive(Clone, Copy)]
struct Asked<'a> {
    flows: &'a Flows,
    /// The controls at which the program can begin.
    entries: &'a [usize],
    /// The bodies that are run from one of them.
    run: &'a BTreeSet<usize>,
    resource: ResourceId,
    policy: PolicyId,
}

/// A refusal, and what it says of each state that stores had, in the order in
/// which they came to have them.
struct Refused {
    error: Error,
    stores: Vec<(StateId, String)>,
}

/// The refusal that needs no state of the stores that it does not name
/// ([PL7]). The search is made again as if stores never had some of the states
/// that it found, and each that a refusal is left without is out. The verdict
/// stands: this finds only what the refusal says.
fn least(judge: &mut Judge, asked: Asked, refused: Refused) -> Error {
    let clause = refused.error.clause;
    let found: Vec<StateId> = refused.stores.iter().map(|(state, _)| *state).collect();
    if !matches!(clause, "PL6" | "PL7") || found.is_empty() {
        return refused.error;
    }
    let mut again = |without: &BTreeSet<StateId>| {
        let refused = search(judge, asked, without).err();
        refused.filter(|refused| refused.error.clause == clause)
    };
    if let Some(alone) = again(&found.iter().copied().collect()) {
        return alone.error;
    }
    let mut refused = refused;
    let mut without = BTreeSet::new();
    for state in found {
        without.insert(state);
        match again(&without) {
            Some(less) => refused = less,
            None => {
                without.remove(&state);
            }
        }
    }
    let Refused { mut error, stores } = refused;
    let stores: Vec<String> = stores.into_iter().map(|(_, says)| says).collect();
    error.message.push_str(&format!(
        ", where stores have these states ({})",
        stores.join("; ")
    ));
    error
}

/// Looks for a refusal of a policy, as if no store had a state of `without`.
/// With none left out this is the check of the policy, and gives its
/// certificate.
fn search(
    judge: &mut Judge,
    asked: Asked,
    without: &BTreeSet<StateId>,
) -> Result<Protocol, Refused> {
    let Asked {
        flows, resource, ..
    } = asked;
    let policy = &judge.program.policies[asked.policy];
    let mut check = Check {
        machine: skeletons::machine(policy, &[]),
        policy,
        resource,
        table: Table::default(),
        found: Vec::new(),
        places: BTreeMap::new(),
        pending: BTreeSet::new(),
        without,
        sources: Vec::new(),
        flows,
        judge,
    };
    if let Err(error) = check.walk_all(asked.entries, asked.run) {
        let stores = check.told();
        return Err(Refused { error, stores });
    }
    let found = check.found.into_iter();
    check.table.beginnings = found.map(|one| one.beginning).collect();
    Ok(Protocol {
        machine: check.machine,
        table: check.table,
    })
}

/// The bodies with a statement at which a resource comes from outside.
fn makes(flows: &Flows) -> BTreeSet<usize> {
    let is_new = |moves: &[Move]| {
        let mut from = moves.iter().map(|one| one.from);
        from.any(|from| matches!(from, From::Store | From::New))
    };
    let is_taken = |given: &[Given]| given.iter().any(|one| one.from.contains(&From::Store));
    let runs = |runs: &Runs| {
        let gives = runs.ways.iter().any(|way| !way.payload.is_empty());
        is_taken(&runs.given)
            || runs.ways.iter().any(|way| is_new(&way.moves))
            || (gives && matches!(runs.by, By::Body(_)))
    };
    let does = |step: &Step| {
        is_new(&step.moves)
            || match &step.act {
                Act::Run(one) => runs(one),
                Act::Await(all, ..) => all.iter().any(runs),
                Act::Spawn { given, payload, .. } => {
                    is_taken(given) || payload.iter().any(|to| !to.is_empty())
                }
                Act::Supervise { given, .. } => is_taken(given),
                Act::Exit(_, from) => from.contains(&Some(From::Store)),
                _ => false,
            }
    };
    let bodies = flows.bodies.iter();
    let bodies = bodies.filter(|(_, flow)| flow.blocks.iter().flatten().any(does));
    bodies.map(|(body, _)| *body).collect()
}

/// The controls at which a program can begin: every control that runs one,
/// itself or through others, is run from it too. And the bodies that are run
/// from one of them. A boundary that no control supervises is never run, and
/// what it names can still be where the program begins.
fn entries(flows: &Flows, controls: ControlId) -> (Vec<usize>, BTreeSet<usize>) {
    let reached: BTreeMap<usize, BTreeSet<usize>> = flows
        .bodies
        .keys()
        .map(|&body| {
            let mut reached = BTreeSet::new();
            let mut pending = vec![body];
            while let Some(next) = pending.pop() {
                let below = flows.bodies.get(&next).into_iter();
                let below = below.flat_map(|flow| &flow.runs);
                pending.extend(below.filter(|below| reached.insert(**below)));
            }
            (body, reached)
        })
        .collect();
    let mut entries = Vec::new();
    for (body, below) in reached.range(..controls) {
        let above = reached.range(..controls);
        let mut above = above.filter(|(_, below)| below.contains(body));
        if above.all(|(above, _)| below.contains(above)) {
            entries.push(*body);
        }
    }
    let below = entries.iter().flat_map(|body| &reached[body]);
    let run = entries.iter().chain(below).copied().collect();
    (entries, run)
}

/// Adds histories to those of a place. One that no history has is left out.
fn add(diagram: &mut Bdd, holding: &mut Holding, held: Held, histories: Formula) {
    if histories != bdd::FALSE {
        let known = holding.entry(held).or_insert(bdd::FALSE);
        *known = diagram.or(*known, histories);
    }
}

/// What is held on the histories of `guard`.
fn within(diagram: &mut Bdd, holding: &Holding, guard: Formula) -> Holding {
    let both = holding
        .iter()
        .map(|(&held, &histories)| (held, diagram.and(histories, guard)));
    both.filter(|(_, histories)| *histories != bdd::FALSE)
        .collect()
}

/// Whether the block `at` is `block` or lies in it.
fn is_inside(parents: &[Option<usize>], mut at: usize, block: usize) -> bool {
    loop {
        if at == block {
            return true;
        }
        match parents[at] {
            Some(parent) => at = parent,
            None => return false,
        }
    }
}

/// Whether a name of `block`, or of one within it, holds this place.
fn ends_with(walk: &Walk, place: PlaceId, block: usize) -> bool {
    let scope = walk.flow.places[place].scope;
    scope.is_some_and(|scope| is_inside(walk.parents, scope, block))
}

/// The one that a place stands for while it is lent.
fn lent_back(flow: &Flow, place: PlaceId) -> PlaceId {
    flow.places[place].lent.unwrap_or(place)
}

/// Where an operation leaves a resource that it was given, and the state.
type Left = (Completes, Ends, StateId);

impl<'f> Check<'f, '_> {
    fn walk_all(&mut self, entries: &[usize], run: &BTreeSet<usize>) -> Result<(), Error> {
        for body in makes(self.flows).intersection(run) {
            self.begin(*body, None, None);
        }
        // The host gives a resource in the first state to the control that it
        // starts.
        for &body in entries {
            let flow = &self.flows.bodies[&body];
            for slot in 0..flow.slots.len() {
                self.begin(body, Some((slot, 0)), None);
            }
            if flow.given_stores {
                self.stores_have(0, Source::Given(body));
            }
        }
        while let Some(next) = self.pending.pop_last() {
            self.walk(next, false)?;
        }
        for next in 0..self.found.len() {
            self.walk(next, true)?;
        }
        Ok(())
    }

    /// What is in a store can have this state.
    fn stores_have(&mut self, state: StateId, source: Source) {
        if self.without.contains(&state) || !self.table.stores.insert(state) {
            return;
        }
        self.sources.push((state, source));
        let found = self.found.iter().enumerate();
        let reads = found.filter(|(_, one)| one.beginning.gift.is_none());
        self.pending.extend(reads.map(|(at, _)| at));
    }

    /// What a refusal says of the states that stores have.
    fn told(&mut self) -> Vec<(StateId, String)> {
        let mut out = Vec::new();
        for (state, source) in self.sources.clone() {
            let named = &self.policy.states[state].name;
            let one = format!("a `{}` in the state `{named}`", self.name());
            let says = match source {
                Source::Given(body) => {
                    let name = &self.flows.bodies[&body].name;
                    format!("the host gives `{name}` a store with {one}")
                }
                Source::Left(way) => {
                    let body = self.found[way.from].beginning.body;
                    let flow = &self.flows.bodies[&body];
                    let history = self.judge.history(flow.tables, way.place, way.histories);
                    let there = self.way_there(way.from);
                    let (name, line) = (&flow.name, way.line);
                    format!(
                        "`{name}`:{line} {} {one} in a store{history}{there}",
                        way.does
                    )
                }
            };
            out.push((state, says));
        }
        out
    }

    fn begin(&mut self, body: usize, gift: Option<Gift>, way: Option<Way>) -> usize {
        let at = self.found.len();
        self.found.push(Found {
            beginning: Beginning {
                body,
                gift,
                heads: BTreeMap::new(),
                summary: Summary::default(),
            },
            way,
            users: BTreeSet::new(),
        });
        self.places.insert((body, gift), at);
        self.pending.insert(at);
        at
    }

    /// What a body does with what it is given.
    fn summary(&mut self, walk: &Walk, body: usize, gift: Option<Gift>, way: Way) -> Summary {
        let at = match self.places.get(&(body, gift)) {
            Some(at) => *at,
            // It gives nothing of its own.
            None if gift.is_none() => return Summary::default(),
            None => self.begin(body, gift, Some(way)),
        };
        self.found[at].users.insert(walk.from);
        self.found[at].beginning.summary.clone()
    }

    fn walk(&mut self, from: usize, asks: bool) -> Result<(), Error> {
        let (body, gift) = {
            let beginning = &self.found[from].beginning;
            (beginning.body, beginning.gift)
        };
        let flow = &self.flows.bodies[&body];
        let mut walk = Walk {
            from,
            body,
            gift,
            flow,
            parents: &self.flows.parents[&body],
            asks,
            place: (0, 0),
            line: 0,
            summary: Summary::default(),
            faults: Vec::new(),
            rounds: BTreeMap::new(),
            inside: BTreeMap::new(),
            leaves: Vec::new(),
            heads: BTreeMap::new(),
        };
        let held = match gift {
            Some((slot, state)) => Held {
                place: flow.slots[slot].place,
                state,
            },
            None => Held {
                place: RUN,
                state: 0,
            },
        };
        self.block(&mut walk, 0, Holding::from([(held, bdd::TRUE)]))?;
        let found = &mut self.found[from];
        if walk.summary != found.beginning.summary {
            found.beginning.summary = walk.summary;
            self.pending.extend(&found.users);
        }
        Ok(())
    }

    fn diagram(&mut self, walk: &Walk) -> &mut Bdd {
        &mut self.judge.solvers[walk.flow.tables].bdd
    }

    fn block(
        &mut self,
        walk: &mut Walk<'f>,
        block: usize,
        mut live: Holding,
    ) -> Result<Holding, Error> {
        for (index, step) in walk.flow.blocks[block].iter().enumerate() {
            let reach = within(self.diagram(walk), &live, step.guard);
            if reach.is_empty() {
                continue;
            }
            walk.place = (block, self.flows.places[&walk.body][block][index]);
            walk.line = step.line;
            let after = self.step(walk, step, &reach)?;
            let diagram = self.diagram(walk);
            let not_run = diagram.not(step.guard);
            live = within(diagram, &live, not_run);
            for (held, histories) in after {
                add(diagram, &mut live, held, histories);
            }
        }
        Ok(live)
    }

    /// What is held after the statement. Nothing is after a terminator.
    fn step(
        &mut self,
        walk: &mut Walk<'f>,
        step: &'f Step,
        reach: &Holding,
    ) -> Result<Holding, Error> {
        let reach = self.moved(walk, &step.moves, reach)?;
        let flow = walk.flow;
        match &step.act {
            Act::Go => return Ok(reach),
            Act::Run(runs) => {
                return self.operation(walk, std::slice::from_ref(runs), None, None, &reach);
            }
            Act::Await(all, cancelled, around) => {
                return self.operation(walk, all, *cancelled, Some(*around), &reach);
            }
            Act::Spawn {
                body,
                given,
                payload,
                lent,
            } => return self.spawn(walk, *body, given, (payload, lent), &reach),
            Act::Supervise { .. } => return self.supervise(walk, &step.act, &reach),
            Act::Loop { block, inside } => return self.loop_leaves(walk, *block, inside, &reach),
            Act::Boundary {
                work,
                contingency,
                care,
            } => {
                walk.faults.push(Holding::new());
                let mut end = self.block(walk, *work, reach)?;
                let faulted = walk.faults.pop().expect("what faults in this boundary");
                let mut begins = Holding::new();
                for (held, histories) in faulted {
                    let taken = care.iter().find(|(from, _)| *from == held.place);
                    let place = match taken {
                        Some((_, to)) => *to,
                        None if ends_with(walk, held.place, *work) => continue,
                        None => held.place,
                    };
                    let diagram = self.diagram(walk);
                    add(diagram, &mut begins, Held { place, ..held }, histories);
                }
                if !begins.is_empty() {
                    self.block(walk, *contingency, begins)?;
                }
                end.retain(|held, _| {
                    let in_care = care.iter().any(|(from, _)| *from == held.place);
                    !in_care && !ends_with(walk, held.place, *work)
                });
                return Ok(end);
            }
            Act::Again(block) => {
                for (held, histories) in reach {
                    let is_given = step.moves.iter().any(|one| one.to == To::Place(held.place));
                    let goes = is_given || !ends_with(walk, held.place, *block);
                    if goes && self.happens(walk, histories)? {
                        let place = (flow.tables, &*flow.name, walk.line);
                        let inside = walk.inside[block];
                        let histories = self.judge.goes_round(place, histories, inside)?;
                        let rounds = walk.rounds.get_mut(block).expect("a loop around `↑`");
                        let diagram = &mut self.judge.solvers[flow.tables].bdd;
                        add(diagram, rounds, held, histories);
                    }
                }
            }
            Act::Leave => {
                let (block, mut leaves) = walk.leaves.pop().expect("`□` in a loop");
                for (held, histories) in reach {
                    if !ends_with(walk, held.place, block) {
                        add(self.diagram(walk), &mut leaves, held, histories);
                    }
                }
                walk.leaves.push((block, leaves));
            }
            Act::Exit(alternative, gives) => {
                for (held, histories) in reach {
                    self.exit(walk, *alternative, gives, held, histories)?;
                }
            }
            Act::Fault => {
                for (held, histories) in reach {
                    self.fault(walk, held, histories)?;
                }
            }
            Act::End => {}
        }
        Ok(Holding::new())
    }

    /// What is held once the operands have moved, all at once.
    fn moved(
        &mut self,
        walk: &mut Walk<'f>,
        moves: &[Move],
        reach: &Holding,
    ) -> Result<Holding, Error> {
        let mut after = Holding::new();
        for (&held, &histories) in reach {
            let from = From::Place(held.place);
            let is_moved = moves.iter().any(|one| one.from == from);
            if !is_moved {
                add(self.diagram(walk), &mut after, held, histories);
            }
            for one in moves {
                if one.from == from {
                    self.put(walk, &mut after, one.to, held.state, histories)?;
                } else if held.place == RUN {
                    for state in self.outside(one.from) {
                        self.put(walk, &mut after, one.to, state, histories)?;
                    }
                }
            }
        }
        Ok(after)
    }

    /// The states of what comes from outside the body. A walk of a resource
    /// that the body is given has none.
    fn outside(&self, from: From) -> Vec<StateId> {
        match from {
            From::Place(_) => Vec::new(),
            From::Store => self.table.stores.iter().copied().collect(),
            From::New => vec![0],
        }
    }

    /// A resource comes to a place.
    fn put(
        &mut self,
        walk: &mut Walk<'f>,
        after: &mut Holding,
        to: To,
        state: StateId,
        histories: Formula,
    ) -> Result<(), Error> {
        match to {
            To::Place(place) => {
                add(self.diagram(walk), after, Held { place, state }, histories);
            }
            To::Store => {
                self.goes_in(walk, histories)?;
                self.store(walk, state, histories)?;
            }
        }
        Ok(())
    }

    /// One is in a store in this state.
    fn store(&mut self, walk: &Walk, state: StateId, histories: Formula) -> Result<(), Error> {
        if !self.table.stores.contains(&state) && self.happens(walk, histories)? {
            self.stores_have(state, Source::Left(way(walk, histories, "leaves")));
        }
        Ok(())
    }

    /// The resource that the body was given goes into a store. Where the end
    /// of this control is a step of it, nobody could say which one takes the
    /// step.
    fn goes_in(&mut self, walk: &mut Walk<'f>, histories: Formula) -> Result<(), Error> {
        let Some((slot, _)) = walk.gift else {
            return Ok(());
        };
        let has_line = |event: &PolicyEvent| {
            let mut states = self.machine.states.iter();
            states.any(|state| state.lines.contains_key(event))
        };
        if walk.flow.slots[slot].event.as_ref().is_some_and(has_line) {
            let control = &self.judge.program.controls[walk.body].name;
            let message = format!(
                "`{control}` may put the `{}` that it is given into a store, and the policy `{}` has a line for its completion: it could not be said which one takes that step",
                self.name(),
                self.policy.name
            );
            return self.forbid(walk, histories, "PL7", || message);
        }
        if !walk.summary.stored && self.happens(walk, histories)? {
            walk.summary.stored = true;
        }
        Ok(())
    }

    fn name(&self) -> &str {
        &self.judge.program.resources[self.resource].name
    }

    /// `R ∧ d.a`.
    fn on(&mut self, walk: &Walk, histories: Formula, atom: usize) -> Formula {
        let diagram = self.diagram(walk);
        let atom = diagram.variable(atom);
        diagram.and(histories, atom)
    }

    /// An operation, or the operands of `await first` with the atom of the
    /// form's own `cancelled`. The task waits where `around` is said.
    fn operation(
        &mut self,
        walk: &mut Walk<'f>,
        all: &'f [Runs],
        cancelled: Option<usize>,
        around: Option<Around>,
        reach: &Holding,
    ) -> Result<Holding, Error> {
        let mut after = Holding::new();
        for (&held, &histories) in reach {
            if held.place == RUN {
                add(self.diagram(walk), &mut after, held, histories);
                self.stays(walk, (all, around), held, histories)?;
                for runs in all {
                    self.bring(walk, (runs, around), histories, &mut after)?;
                }
                continue;
            }
            let here = From::Place(held.place);
            let given = |runs: &'f Runs| runs.given.iter().filter(move |one| takes(one, here));
            let is_apart = |runs: &Runs| {
                let mut ways = runs.ways.iter();
                ways.any(|way| {
                    way.back.contains(&held.place) || way.moves.iter().any(|one| one.from == here)
                })
            };
            if !all
                .iter()
                .any(|runs| is_apart(runs) || given(runs).next().is_some())
            {
                add(self.diagram(walk), &mut after, held, histories);
                self.stays(walk, (all, around), held, histories)?;
                continue;
            }
            let all_given: Vec<&Given> = all.iter().flat_map(given).collect();
            // The host releases what it is given by value where it does not
            // complete the operation.
            let is_lost = all_given.iter().any(|one| one.how == How::ByValue);
            if all_given.is_empty() {
                self.stays(walk, (all, around), held, histories)?;
            }
            for runs in all {
                for one in given(runs) {
                    let (from, state) = (here, held.state);
                    self.given(walk, runs, one, (from, state), histories, &mut after)?;
                    if let (Some(around), false) = (around, one.how == How::ByValue) {
                        self.waits(walk, (runs, around), one, (from, state), histories)?;
                    }
                }
                let is_given = given(runs).next().is_some();
                // Nothing completes for an operand where another one faults.
                if runs.faults && !is_given && !all_given.is_empty() && !is_lost {
                    self.fault(walk, held, histories)?;
                }
                for way in &runs.ways {
                    let Some(atom) = way.atom else { continue };
                    let on = self.on(walk, histories, atom);
                    let mut stays = !is_given && !is_lost;
                    if is_apart(runs) {
                        let moves = way.moves.iter().filter(|one| one.from == here);
                        for one in moves {
                            self.put(walk, &mut after, one.to, held.state, on)?;
                        }
                        let is_back = runs.ways.iter().any(|way| way.back.contains(&held.place));
                        stays = way.shares || (is_back && !way.back.contains(&held.place));
                    }
                    if stays {
                        add(self.diagram(walk), &mut after, held, on);
                    }
                }
            }
            if let Some(atom) = cancelled {
                let on = self.on(walk, histories, atom);
                if all_given.is_empty() {
                    add(self.diagram(walk), &mut after, held, on);
                }
                for runs in all {
                    let with = runs.ways.iter().position(|way| way.atom.is_none());
                    for one in given(runs) {
                        let next = self.completes(walk, one, with, held.state, on)?;
                        if let (Some(state), false) = (next, is_lost) {
                            self.is_now(walk, &mut after, here, state, on)?;
                        }
                    }
                }
            }
            // Another place may have been meant.
            if all_given.iter().any(|one| one.from.len() > 1) {
                add(self.diagram(walk), &mut after, held, histories);
                self.stays(walk, (all, around), held, histories)?;
            }
        }
        Ok(after)
    }

    /// What no operation of the statement is given stays as it is, where the
    /// statement faults or the task is stopped too.
    fn stays(
        &mut self,
        walk: &mut Walk<'f>,
        (all, around): (&[Runs], Option<Around>),
        held: Held,
        histories: Formula,
    ) -> Result<(), Error> {
        if all.iter().any(|runs| runs.faults) {
            self.fault(walk, held, histories)?;
        }
        if let Some(around) = around {
            let on = self.diagram(walk).and(histories, around.faults);
            self.fault(walk, held, on)?;
            self.stop(walk, held, histories)?;
        }
        Ok(())
    }

    /// The resources that come from outside the body at an operation: what
    /// it is lent from a store, and what it makes.
    fn bring(
        &mut self,
        walk: &mut Walk<'f>,
        (runs, around): (&'f Runs, Option<Around>),
        histories: Formula,
        after: &mut Holding,
    ) -> Result<(), Error> {
        for one in runs.given.iter().filter(|one| takes(one, From::Store)) {
            for state in self.outside(From::Store) {
                let from = (From::Store, state);
                self.given(walk, runs, one, from, histories, after)?;
                if let (Some(around), false) = (around, one.how == How::ByValue) {
                    self.waits(walk, (runs, around), one, from, histories)?;
                }
            }
        }
        for way in &runs.ways {
            let Some(atom) = way.atom else { continue };
            let on = self.on(walk, histories, atom);
            for one in &way.moves {
                for state in self.outside(one.from) {
                    self.put(walk, after, one.to, state, on)?;
                }
            }
        }
        if let By::Body(body) = runs.by
            && runs.ways.iter().any(|way| !way.payload.is_empty())
        {
            let way = way(walk, histories, "runs");
            for (with, ends, state) in self.summary(walk, body, None, way).exits {
                if let (Ends::Payload(at), Some(atom)) = (ends, runs.ways[with].atom) {
                    let on = self.on(walk, histories, atom);
                    self.put(walk, after, runs.ways[with].payload[at], state, on)?;
                }
            }
        }
        Ok(())
    }

    /// The ways in which an operation can end with a resource that it is
    /// given in this state, before its own step.
    fn ends(
        &mut self,
        walk: &mut Walk<'f>,
        runs: &Runs,
        one: &Given,
        state: StateId,
        histories: Formula,
    ) -> Result<Vec<Left>, Error> {
        if let By::Body(body) = runs.by {
            return self.ends_in(walk, body, one, state, histories, "runs");
        }
        let ways = runs.ways.iter().enumerate();
        let ways = ways.filter(|(_, way)| way.atom.is_some());
        let all = ways.map(|(with, _)| (Some(with), Ends::Behind, state));
        let fault = (None, Ends::Behind, state);
        Ok(all.chain(runs.faults.then_some(fault)).collect())
    }

    /// The same of a body of the program.
    fn ends_in(
        &mut self,
        walk: &mut Walk<'f>,
        body: usize,
        one: &Given,
        state: StateId,
        histories: Formula,
        does: &'static str,
    ) -> Result<Vec<Left>, Error> {
        if !self.happens(walk, histories)? {
            return Ok(Vec::new());
        }
        let way = way(walk, histories, does);
        let summary = self.summary(walk, body, Some((one.slot, state)), way);
        if summary.stored {
            self.goes_in(walk, histories)?;
        }
        let exits = summary.exits.into_iter();
        let exits = exits.map(|(with, ends, state)| (Some(with), ends, state));
        let faults = summary.faults.into_iter();
        let faults = faults.map(|state| (None, Ends::Behind, state));
        Ok(exits.chain(faults).collect())
    }

    /// An operation is given a resource that is at `from`, in this state.
    fn given(
        &mut self,
        walk: &mut Walk<'f>,
        runs: &Runs,
        one: &Given,
        (from, state): (From, StateId),
        histories: Formula,
        after: &mut Holding,
    ) -> Result<(), Error> {
        if self.is_forbidden(walk, one, state, histories)? {
            return Ok(());
        }
        for (with, ends, state) in self.ends(walk, runs, one, state, histories)? {
            let way = with.map(|with| &runs.ways[with]);
            let on = match way.map(|way| way.atom) {
                Some(Some(atom)) => self.on(walk, histories, atom),
                Some(None) => continue,
                None => histories,
            };
            let Some(state) = self.completes(walk, one, with, state, on)? else {
                continue;
            };
            match (ends, way) {
                (Ends::Payload(at), Some(way)) => {
                    self.put(walk, after, way.payload[at], state, on)?;
                }
                (Ends::Payload(_), None) => unreachable!("a payload of a fault"),
                // The host has it, and may give it back.
                (Ends::Behind, _) if one.how == How::ByValue => {
                    for &to in way.into_iter().flat_map(|way| &way.payload) {
                        self.put(walk, after, to, state, on)?;
                    }
                }
                (Ends::Behind, Some(_)) => self.is_now(walk, after, from, state, on)?,
                (Ends::Behind, None) => self.fault_at(walk, from, state, on)?,
            }
        }
        Ok(())
    }

    /// The states in which a stop can find what an operation was lent, while
    /// the task waits for it, and in which the fault of a member arrives.
    fn waits(
        &mut self,
        walk: &mut Walk<'f>,
        (runs, around): (&Runs, Around),
        one: &Given,
        (from, state): (From, StateId),
        histories: Formula,
    ) -> Result<(), Error> {
        if !self.happens(walk, histories)? {
            return Ok(());
        }
        let mut states = BTreeSet::from([state]);
        if let By::Body(body) = runs.by {
            let way = way(walk, histories, "runs");
            let summary = self.summary(walk, body, Some((one.slot, state)), way);
            states.extend(summary.stops);
        } else {
            // The host may have completed it.
            let faults = runs.faults.then_some(None);
            let ways = (0..runs.ways.len()).map(Some).chain(faults);
            states.extend(ways.filter_map(|with| self.target(state, one, with).ok()));
        }
        for state in states {
            match from {
                From::Place(place) => {
                    let held = Held { place, state };
                    let on = self.diagram(walk).and(histories, around.faults);
                    self.fault(walk, held, on)?;
                    self.stop(walk, held, histories)?;
                    if walk.flow.places[place].in_store {
                        self.store(walk, state, histories)?;
                    }
                }
                _ => self.store(walk, state, histories)?,
            }
        }
        Ok(())
    }

    /// `spawn`. What the member is given by value is in its payload, or gone.
    /// What it is lent exclusively has two places from here on: one as it is
    /// when the member has ended, and one as it is until then.
    fn spawn(
        &mut self,
        walk: &mut Walk<'f>,
        body: usize,
        given: &[Given],
        (payload, lent): (&[Vec<To>], &BTreeMap<PlaceId, PlaceId>),
        reach: &Holding,
    ) -> Result<Holding, Error> {
        let mut after = Holding::new();
        for (&held, &histories) in reach {
            if held.place == RUN {
                add(self.diagram(walk), &mut after, held, histories);
                let way = way(walk, histories, "spawns");
                for (with, ends, state) in self.summary(walk, body, None, way).exits {
                    if let Ends::Payload(at) = ends {
                        self.put(walk, &mut after, payload[with][at], state, histories)?;
                    }
                }
                for one in given.iter().filter(|one| takes(one, From::Store)) {
                    for state in self.outside(From::Store) {
                        let from = (From::Store, state);
                        self.member(
                            walk,
                            body,
                            one,
                            (from, payload, None),
                            histories,
                            &mut after,
                        )?;
                    }
                }
                continue;
            }
            let here = From::Place(held.place);
            let mut stays = true;
            for one in given.iter().filter(|one| takes(one, here)) {
                let from = (here, held.state);
                let lent = lent.get(&held.place).copied();
                self.member(
                    walk,
                    body,
                    one,
                    (from, payload, lent),
                    histories,
                    &mut after,
                )?;
                stays = one.how == How::Shared || one.from.len() > 1;
            }
            if stays {
                add(self.diagram(walk), &mut after, held, histories);
            }
        }
        Ok(after)
    }

    /// A member is given a resource. Its end is the completion of its
    /// control.
    fn member(
        &mut self,
        walk: &mut Walk<'f>,
        body: usize,
        one: &Given,
        ((from, state), payload, lent): ((From, StateId), &[Vec<To>], Option<PlaceId>),
        histories: Formula,
        after: &mut Holding,
    ) -> Result<(), Error> {
        if self.is_forbidden(walk, one, state, histories)? || !self.happens(walk, histories)? {
            return Ok(());
        }
        let mut states = BTreeSet::from([state]);
        for (with, ends, state) in self.ends_in(walk, body, one, state, histories, "spawns")? {
            let Some(state) = self.completes(walk, one, with, state, histories)? else {
                continue;
            };
            match (ends, with) {
                (Ends::Payload(at), Some(with)) => {
                    self.put(walk, after, payload[with][at], state, histories)?;
                }
                (Ends::Behind, Some(_)) if one.how == How::Exclusive => {
                    states.insert(state);
                    self.is_now(walk, after, from, state, histories)?;
                }
                _ => {
                    states.insert(state);
                }
            }
        }
        if one.how != How::Exclusive {
            return Ok(());
        }
        let way = way(walk, histories, "spawns");
        let summary = self.summary(walk, body, Some((one.slot, state)), way);
        states.extend(summary.stops);
        for state in states {
            if let Some(place) = lent {
                let held = Held { place, state };
                add(self.diagram(walk), after, held, histories);
            }
            let is_stored = match from {
                From::Place(place) => walk.flow.places[place].in_store,
                _ => true,
            };
            if is_stored {
                self.store(walk, state, histories)?;
            }
        }
        Ok(())
    }

    /// `supervise b`: the work is given its resources by value, and the
    /// contingency what the work had where it faulted.
    fn supervise(
        &mut self,
        walk: &mut Walk<'f>,
        act: &'f Act,
        reach: &Holding,
    ) -> Result<Holding, Error> {
        let Act::Supervise {
            work,
            contingency,
            given,
            retained,
            faults,
            around,
        } = act
        else {
            unreachable!("the supervision of a boundary");
        };
        let mut after = Holding::new();
        for (&held, &histories) in reach {
            let here = if held.place == RUN {
                From::Store
            } else {
                From::Place(held.place)
            };
            let states = match here {
                From::Store => self.outside(here),
                _ => vec![held.state],
            };
            let taken = given.iter().filter(|one| takes(one, here));
            let slots: Vec<usize> = taken.map(|one| one.slot).collect();
            for &slot in &slots {
                for &state in &states {
                    if !self.happens(walk, histories)? {
                        continue;
                    }
                    let way = way(walk, histories, "supervises");
                    let summary = self.summary(walk, *work, Some((slot, state)), way);
                    if summary.stored {
                        self.goes_in(walk, histories)?;
                    }
                    let there = |at| retained.iter().find(|(here, _)| *here == at);
                    for &(at, state) in &summary.kept {
                        if let Some(&(_, there)) = there(at) {
                            let gift = Some((there, state));
                            let end = self.summary(walk, *contingency, gift, way);
                            if end.stored {
                                self.goes_in(walk, histories)?;
                            }
                        }
                    }
                    // What the work has got itself can be in a marked
                    // parameter where it faults.
                    let own = self.summary(walk, *work, None, way);
                    for &(at, state) in &own.kept {
                        if let Some(&(_, there)) = there(at) {
                            self.summary(walk, *contingency, Some((there, state)), way);
                        }
                    }
                }
            }
            if held.place != RUN && !slots.is_empty() {
                continue;
            }
            add(self.diagram(walk), &mut after, held, histories);
            if *faults {
                self.fault(walk, held, histories)?;
            }
            self.stays(walk, (&[], *around), held, histories)?;
        }
        Ok(after)
    }

    /// The resource at `from` is in this state now.
    fn is_now(
        &mut self,
        walk: &mut Walk<'f>,
        after: &mut Holding,
        from: From,
        state: StateId,
        histories: Formula,
    ) -> Result<(), Error> {
        if let From::Place(place) = from {
            let held = Held { place, state };
            add(self.diagram(walk), after, held, histories);
            if !walk.flow.places[place].in_store {
                return Ok(());
            }
        }
        self.store(walk, state, histories)
    }

    /// The same where the statement faults.
    fn fault_at(
        &mut self,
        walk: &mut Walk<'f>,
        from: From,
        state: StateId,
        histories: Formula,
    ) -> Result<(), Error> {
        if let From::Place(place) = from {
            self.fault(walk, Held { place, state }, histories)?;
            if !walk.flow.places[place].in_store {
                return Ok(());
            }
        }
        self.store(walk, state, histories)
    }

    /// A statement that may fault: the contingency around it begins there, or
    /// the body ends.
    fn fault(&mut self, walk: &mut Walk<'f>, held: Held, histories: Formula) -> Result<(), Error> {
        let flow = walk.flow;
        let held = Held {
            place: lent_back(flow, held.place),
            ..held
        };
        if let Some(faults) = walk.faults.last_mut() {
            let diagram = &mut self.judge.solvers[flow.tables].bdd;
            add(diagram, faults, held, histories);
            return Ok(());
        }
        let mut slots = flow.slots.iter();
        let kept = slots.position(|slot| slot.place == held.place);
        let kept = kept.filter(|_| flow.kind == Kind::Work);
        let is_behind = held.place != RUN && flow.places[held.place].scope.is_none();
        if (kept.is_some() || is_behind)
            && histories != bdd::FALSE
            && self.happens(walk, histories)?
        {
            let summary = &mut walk.summary;
            if is_behind {
                summary.faults.insert(held.state);
            } else if let Some(slot) = kept {
                summary.kept.insert((slot, held.state));
            }
        }
        Ok(())
    }

    /// The task can be stopped at this statement.
    fn stop(&mut self, walk: &mut Walk<'f>, held: Held, histories: Formula) -> Result<(), Error> {
        let place = lent_back(walk.flow, held.place);
        let is_behind = place != RUN && walk.flow.places[place].scope.is_none();
        if is_behind && self.happens(walk, histories)? {
            walk.summary.stops.insert(held.state);
        }
        Ok(())
    }

    fn exit(
        &mut self,
        walk: &mut Walk<'f>,
        alternative: usize,
        gives: &[Option<From>],
        held: Held,
        histories: Formula,
    ) -> Result<(), Error> {
        let mut exits = Vec::new();
        for (at, from) in gives.iter().enumerate() {
            let Some(from) = *from else { continue };
            if from == From::Place(held.place) {
                exits.push((alternative, Ends::Payload(at), held.state));
            } else if held.place == RUN {
                let states = self.outside(from).into_iter();
                exits.extend(states.map(|state| (alternative, Ends::Payload(at), state)));
            }
        }
        if held.place != RUN && walk.flow.places[held.place].scope.is_none() {
            exits.push((alternative, Ends::Behind, held.state));
        }
        if !exits.is_empty() && self.happens(walk, histories)? {
            walk.summary.exits.extend(exits);
        }
        Ok(())
    }

    /// Finds `H` of a loop, and gives what leaves it ([PL3]).
    fn loop_leaves(
        &mut self,
        walk: &mut Walk<'f>,
        block: usize,
        inside: &'f BTreeSet<usize>,
        reach: &Holding,
    ) -> Result<Holding, Error> {
        walk.inside.insert(block, inside);
        let begins = (block, reach.clone());
        if !walk.heads.contains_key(&begins) {
            let asks = std::mem::replace(&mut walk.asks, false);
            let mut head = reach.clone();
            loop {
                let (rounds, _) = self.iteration(walk, block, &head)?;
                let mut next = head.clone();
                for (held, histories) in rounds {
                    add(self.diagram(walk), &mut next, held, histories);
                }
                if next == head {
                    break;
                }
                head = next;
            }
            walk.heads.insert(begins.clone(), head);
            walk.asks = asks;
        }
        let head = walk.heads[&begins].clone();
        if walk.asks {
            let heads = &mut self.found[walk.from].beginning.heads;
            heads.insert(block, head.clone());
        }
        Ok(self.iteration(walk, block, &head)?.1)
    }

    /// Walks the body of a loop from `head`: what goes round, and what
    /// leaves.
    fn iteration(
        &mut self,
        walk: &mut Walk<'f>,
        block: usize,
        head: &Holding,
    ) -> Result<(Holding, Holding), Error> {
        walk.rounds.insert(block, Holding::new());
        walk.leaves.push((block, Holding::new()));
        self.block(walk, block, head.clone())?;
        let (_, leaves) = walk.leaves.pop().expect("the leaves of this loop");
        let rounds = walk.rounds.remove(&block);
        Ok((rounds.expect("the rounds of this loop"), leaves))
    }

    /// The line that a state has for an operation that is given a resource.
    fn rule(&self, state: StateId, one: &Given) -> Option<&PolicyRule> {
        self.machine.states[state].lines.get(&one.event?)
    }

    fn because(&self, state: StateId, one: &Given) -> String {
        let line = one.event.and_then(|event| self.policy.line(state, event));
        match line.and_then(|line| line.effect.as_ref()) {
            Some(effect) => format!(": `uses {effect} → ⊥`"),
            None => ", which forbids it".to_string(),
        }
    }

    /// `δ(q, f(x), a)`, or why the policy forbids it.
    fn target(&self, state: StateId, one: &Given, with: Completes) -> Result<StateId, String> {
        let Some(rule) = self.rule(state, one) else {
            return Ok(state);
        };
        let target = match (rule, with) {
            (PolicyRule::Forbidden, _) => return Err(self.because(state, one)),
            (PolicyRule::Steps { alternatives, .. }, Some(with)) => alternatives[with],
            (PolicyRule::Steps { fault, .. }, None) => {
                fault.expect("the line of an operation that faults")
            }
        };
        match target {
            PolicyTarget::State(next) => Ok(next),
            PolicyTarget::Forbidden => Err(", which leads to `⊥`".to_string()),
        }
    }

    /// Whether the policy forbids that the operation begins ([PL6]).
    fn is_forbidden(
        &mut self,
        walk: &Walk<'f>,
        one: &Given,
        state: StateId,
        histories: Formula,
    ) -> Result<bool, Error> {
        if self.rule(state, one) != Some(&PolicyRule::Forbidden) {
            return Ok(false);
        }
        let (name, at) = (self.event(one, None).0, self.at(state));
        let why = self.because(state, one);
        self.forbid(walk, histories, "PL6", || {
            format!("`{name}` may begin {at}{why}")
        })?;
        Ok(true)
    }

    /// The operation completes with a resource in this state: the state that
    /// this step leads to, or nothing where the policy forbids it ([PL6]).
    fn completes(
        &mut self,
        walk: &Walk<'f>,
        one: &Given,
        with: Completes,
        state: StateId,
        on: Formula,
    ) -> Result<Option<StateId>, Error> {
        let why = match self.target(state, one, with) {
            Ok(next) => return Ok(Some(next)),
            Err(why) => why,
        };
        let ((name, with), at) = (self.event(one, with), self.at(state));
        self.forbid(walk, on, "PL6", || {
            format!("`{name}` may complete with `{with}` {at}{why}")
        })?;
        Ok(None)
    }

    /// The names of an operation and of the way in which it completes.
    fn event(&self, one: &Given, with: Completes) -> (String, String) {
        let Some(PolicyEvent::Given(id, _)) = one.event else {
            unreachable!("a line for an operation that is given a resource");
        };
        let control = &self.judge.program.controls[id];
        let with = with.map_or("fault", |with| &control.contract[with].name);
        (control.name.clone(), with.to_string())
    }

    fn at(&self, state: StateId) -> String {
        format!(
            "in the state `{}` of the policy `{}` of `{}`",
            self.policy.states[state].name,
            self.policy.name,
            self.name()
        )
    }

    fn happens(&mut self, walk: &Walk, histories: Formula) -> Result<bool, Error> {
        let at = (walk.flow.tables, &*walk.flow.name, walk.line);
        self.judge.happens(at, histories, "PL7")
    }

    /// An obligation, asked once the summaries are known.
    fn forbid(
        &mut self,
        walk: &Walk,
        histories: Formula,
        clause: &'static str,
        message: impl FnOnce() -> String,
    ) -> Result<(), Error> {
        if !walk.asks {
            return Ok(());
        }
        let at = (walk.flow.tables, &*walk.flow.name, walk.line);
        let asked = (walk.place, !walk.leaves.is_empty(), clause);
        let verdict = self.judge.forbid(at, asked, histories, message);
        verdict.map_err(|mut error| {
            if error.clause == clause {
                error.message.push_str(&self.way_there(walk.from));
            }
            error
        })
    }

    /// The statements that lead to a body, each with a history on which it
    /// does.
    fn way_there(&mut self, mut to: usize) -> String {
        let mut steps = Vec::new();
        while let Some(way) = self.found[to].way {
            let Beginning { body, gift, .. } = self.found[to].beginning;
            let caller = &self.flows.bodies[&self.found[way.from].beginning.body];
            let history = self.judge.history(caller.tables, way.place, way.histories);
            let callee = &self.flows.bodies[&body].name;
            let with = gift.map_or(String::new(), |(_, state)| {
                format!(
                    " with a `{}` in the state `{}`",
                    self.name(),
                    self.policy.states[state].name
                )
            });
            steps.push(format!(
                "`{}`:{} {} `{callee}`{with}{history}",
                caller.name, way.line, way.does
            ));
            to = way.from;
        }
        if steps.is_empty() {
            return String::new();
        }
        steps.reverse();
        format!(" ({})", steps.join("; "))
    }
}

/// Whether the operand may be what is at `from`, or a borrow of it.
fn takes(one: &Given, from: From) -> bool {
    one.from.contains(&from)
}

/// How the statement of a walk leads to another body.
fn way(walk: &Walk, histories: Formula, does: &'static str) -> Way {
    Way {
        from: walk.from,
        line: walk.line,
        place: walk.place,
        histories,
        does,
    }
}
