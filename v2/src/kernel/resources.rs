//! The certificate of a policy that a type of resource keeps
//! (`docs/v2/facts.md`, [V6]; the rule is [PL7] of `docs/v2/core.md`, section
//! 7.9).
//!
//! The kernel is given how the resources go through each body that the program
//! runs. It finds the controls at which the program can begin, and the bodies
//! in which a resource comes from outside, and the table must have a beginning
//! for each of these. It walks each body once for each of its beginnings. A
//! statement is asked what it does with one resource at a time, wherever that
//! one is, and what follows from the rule has to be in the table.
//!
//! It shares no code with the search (`check/resources.rs`).

use super::policies::{NESTED_BLOCKS, name_of, rule_of, target};
use super::{Kernel, Query};
use crate::bdd::{self, Formula};
use crate::flow::{
    Act, Beginning, By, Ends, Flow, Followed, From, Gift, Given, Held, Holding, How, Kind, Move,
    PlaceId, Protocol, RUN, Runs, Spot, Step, Summary, To, Way,
};
use crate::skeleton::{Around, Machine};
use crate::typed::{PolicyEvent, PolicyRule, PolicyTarget, StateId};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Validates the tables of the policies that a type of resource keeps.
/// `tables` and `kernels` have the tables of each body, and the kernel that
/// has validated the entailments of that body.
pub fn validate_followed(
    followed: &Followed,
    tables: &[Query],
    kernels: &mut [Kernel],
) -> Result<(), String> {
    let name = &followed.resource;
    let bodies = Bodies::of(&followed.flows, tables)
        .map_err(|error| format!("the bodies that `{name}` goes through: {error}"))?;
    for proof in &followed.proofs {
        validate_protocol(&bodies, proof, tables, kernels)
            .map_err(|error| format!("the policy `{}` of `{name}`: {error}", proof.machine.name))?;
    }
    Ok(())
}

// Part 1. The bodies.

/// The bodies of a program, once it is seen that each names only what is there.
struct Bodies<'a> {
    flows: &'a BTreeMap<usize, Flow>,
    /// The block around each block.
    parents: BTreeMap<usize, Vec<Option<usize>>>,
    /// The controls at which the program can begin.
    entries: Vec<usize>,
    /// The bodies that are run from one of these, and into which a resource
    /// comes from outside. The question has those that are never run too.
    makes: Vec<usize>,
}

impl<'a> Bodies<'a> {
    fn of(flows: &'a BTreeMap<usize, Flow>, tables: &[Query]) -> Result<Self, String> {
        let mut parents = BTreeMap::new();
        for (&body, flow) in flows {
            let Some(query) = tables.get(flow.tables) else {
                return Err(format!("there are no tables {}", flow.tables));
            };
            let atoms = query.first_theory_var;
            let of = |error| format!("`{}`: {error}", flow.name);
            parents.insert(body, nested(flow).map_err(of)?);
            Shape { flows, flow, atoms }.check().map_err(of)?;
        }
        let below: BTreeMap<usize, BTreeSet<usize>> = flows
            .keys()
            .map(|&body| (body, below(flows, body)))
            .collect();
        // A control that runs an entry is run from it too. A boundary that runs
        // one says nothing: it may never be supervised.
        let controls = flows.iter().filter(|(_, flow)| flow.kind == Kind::Control);
        let controls: Vec<usize> = controls.map(|(body, _)| *body).collect();
        let is_entry = |body: &usize| {
            let mut above = controls.iter().filter(|above| below[above].contains(body));
            above.all(|above| below[body].contains(above))
        };
        let entries: Vec<usize> = controls.iter().copied().filter(is_entry).collect();
        let is_run = |body: &usize| {
            entries.contains(body) || entries.iter().any(|entry| below[entry].contains(body))
        };
        let makes = flows.iter().filter(|(_, flow)| brings(flow));
        let makes = makes.map(|(body, _)| *body).filter(is_run).collect();
        Ok(Self {
            flows,
            parents,
            entries,
            makes,
        })
    }
}

/// The bodies that are run where this one is.
fn below(flows: &BTreeMap<usize, Flow>, body: usize) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let mut open = vec![body];
    while let Some(next) = open.pop() {
        let runs = flows.get(&next).into_iter().flat_map(|flow| &flow.runs);
        open.extend(runs.filter(|body| out.insert(**body)));
    }
    out
}

/// The block around each block. Each but the first is entered by one
/// statement.
fn nested(flow: &Flow) -> Result<Vec<Option<usize>>, String> {
    let mut parents = vec![None; flow.blocks.len()];
    let mut entered = BTreeSet::from([0]);
    let mut open = vec![(0, 1)];
    while let Some((block, depth)) = open.pop() {
        if depth > NESTED_BLOCKS {
            return Err(format!("more than {NESTED_BLOCKS} blocks nest"));
        }
        let Some(steps) = flow.blocks.get(block) else {
            return Err(format!("there is no block {block}"));
        };
        for step in steps {
            let inner = match step.act {
                Act::Loop { block, .. } => vec![block],
                Act::Boundary {
                    work, contingency, ..
                } => vec![work, contingency],
                _ => continue,
            };
            for inner in inner {
                if !entered.insert(inner) {
                    return Err(format!("block {inner} is entered twice"));
                }
                if let Some(parent) = parents.get_mut(inner) {
                    *parent = Some(block);
                }
                open.push((inner, depth + 1));
            }
        }
    }
    match (0..flow.blocks.len()).find(|block| !entered.contains(block)) {
        Some(block) => Err(format!("nothing enters block {block}")),
        None => Ok(parents),
    }
}

/// Whether a resource can come into the body at one of its statements: out of
/// a store, from the host, or in the payload of a body that it runs.
fn brings(flow: &Flow) -> bool {
    let steps = flow.blocks.iter().flatten();
    let mut steps = steps.flat_map(|step| sources(step).into_iter().map(move |from| (step, from)));
    steps.any(|(_, from)| !matches!(from, Some(From::Place(_))))
}

/// Where the resources come from that a statement has to do with. One in the
/// payload of a body comes from nowhere that this body knows.
fn sources(step: &Step) -> Vec<Option<From>> {
    fn of_moves(moves: &[Move]) -> impl Iterator<Item = Option<From>> + '_ {
        moves.iter().map(|one| Some(one.from))
    }
    fn of_given(given: &[Given]) -> impl Iterator<Item = Option<From>> + '_ {
        given.iter().flat_map(|one| &one.from).copied().map(Some)
    }
    let mut out: Vec<Option<From>> = of_moves(&step.moves).collect();
    match &step.act {
        Act::Run(_) | Act::Await(..) => {
            for runs in operations(&step.act) {
                out.extend(of_given(&runs.given));
                out.extend(runs.ways.iter().flat_map(|way| of_moves(&way.moves)));
                if let By::Body(_) = runs.by {
                    let payload = runs.ways.iter().flat_map(|way| &way.payload);
                    out.extend(payload.map(|_| None));
                }
            }
        }
        Act::Spawn { given, payload, .. } => {
            out.extend(of_given(given));
            out.extend(payload.iter().flatten().map(|_| None));
        }
        Act::Supervise { given, .. } => out.extend(of_given(given)),
        Act::Exit(_, gives) => out.extend(gives.iter().flatten().copied().map(Some)),
        _ => {}
    }
    out
}

fn operations(act: &Act) -> &[Runs] {
    match act {
        Act::Run(one) => std::slice::from_ref(one),
        Act::Await(all, ..) => all,
        _ => &[],
    }
}

/// A flow whose names are looked at.
struct Shape<'a> {
    flows: &'a BTreeMap<usize, Flow>,
    flow: &'a Flow,
    /// The number of the history atoms.
    atoms: usize,
}

impl<'a> Shape<'a> {
    fn check(&self) -> Result<(), String> {
        let flow = self.flow;
        if flow.places.first() != Some(&Spot::default()) {
            return Err("the first place is not the run".to_string());
        }
        for (at, spot) in flow.places.iter().enumerate() {
            if spot.scope.is_some_and(|scope| scope >= flow.blocks.len()) {
                return Err(format!("place {at} is in no block"));
            }
            if spot.in_store && spot.scope.is_none() {
                return Err(format!("place {at} is in a store and behind a parameter"));
            }
            if let Some(of) = spot.lent {
                self.place(of)?;
                if flow.places[of].lent.is_some() || spot.scope.is_none() {
                    return Err(format!("place {at} stands for no place that is lent"));
                }
            }
        }
        let mut slots = BTreeSet::new();
        for slot in &flow.slots {
            self.place(slot.place)?;
            if !slots.insert(slot.place) || flow.places[slot.place].lent.is_some() {
                return Err(format!("place {} is not of one parameter", slot.place));
            }
        }
        if let Some(body) = flow.runs.iter().find(|body| !self.flows.contains_key(body)) {
            return Err(format!("there is no body {body}"));
        }
        for step in flow.blocks.iter().flatten() {
            self.step(step)
                .map_err(|error| format!("{}: {error}", step.line))?;
        }
        Ok(())
    }

    fn place(&self, place: PlaceId) -> Result<(), String> {
        if place == RUN || place >= self.flow.places.len() {
            return Err(format!("there is no place {place}"));
        }
        Ok(())
    }

    fn from(&self, from: From) -> Result<(), String> {
        match from {
            From::Place(place) => self.place(place),
            From::Store | From::New => Ok(()),
        }
    }

    /// Nothing moves behind a parameter, nor into one but for those of a named
    /// boundary, which can be marked `~` ([W4]).
    fn to(&self, to: To) -> Result<(), String> {
        let To::Place(place) = to else {
            return Ok(());
        };
        self.place(place)?;
        let is_of_parameter = self.flow.kind == Kind::Control
            && self.flow.slots.iter().any(|slot| slot.place == place);
        if is_of_parameter || self.flow.places[place].scope.is_none() {
            return Err(format!("place {place} is of a parameter"));
        }
        Ok(())
    }

    fn moves(&self, moves: &[Move]) -> Result<(), String> {
        moves.iter().try_for_each(|one| {
            self.from(one.from)?;
            self.to(one.to)
        })
    }

    fn atom(&self, atom: usize) -> Result<(), String> {
        if atom >= self.atoms {
            return Err(format!("there is no history atom {atom}"));
        }
        Ok(())
    }

    /// A body that this one enters.
    fn body(&self, body: usize, kind: Kind) -> Result<&'a Flow, String> {
        let known = self.flows.get(&body).filter(|flow| flow.kind == kind);
        let known = known.filter(|_| self.flow.runs.contains(&body));
        known.ok_or(format!("body {body} is not one that is entered so"))
    }

    fn given(&self, given: &[Given], to: Option<&Flow>) -> Result<(), String> {
        for one in given {
            if to.is_some_and(|flow| one.slot >= flow.slots.len()) {
                return Err(format!("there is no parameter place {}", one.slot));
            }
            for &from in &one.from {
                self.from(from)?;
                if from == From::New {
                    return Err("an operand that the host makes".to_string());
                }
            }
        }
        Ok(())
    }

    fn step(&self, step: &Step) -> Result<(), String> {
        self.moves(&step.moves)?;
        match &step.act {
            Act::Run(_) => {}
            Act::Await(_, cancelled, _) => {
                cancelled.map_or(Ok(()), |atom| self.atom(atom))?;
            }
            Act::Spawn {
                body,
                given,
                payload,
                lent,
            } => {
                self.given(given, Some(self.body(*body, Kind::Control)?))?;
                payload.iter().flatten().try_for_each(|to| self.to(*to))?;
                for (&place, &while_lent) in lent {
                    self.place(place)?;
                    self.place(while_lent)?;
                    if self.flow.places[while_lent].lent != Some(place) {
                        return Err(format!("place {while_lent} does not stand for {place}"));
                    }
                }
                let lends = given.iter().filter(|one| one.how == How::Exclusive);
                for from in lends.flat_map(|one| &one.from) {
                    if let From::Place(place) = from
                        && !lent.contains_key(place)
                    {
                        return Err(format!("nothing stands for place {place} while it is lent"));
                    }
                }
            }
            Act::Supervise {
                work,
                contingency,
                given,
                retained,
                ..
            } => {
                let work = self.body(*work, Kind::Work)?;
                let contingency = self.body(*contingency, Kind::Contingency)?;
                self.given(given, Some(work))?;
                if given.iter().any(|one| one.how != How::ByValue) {
                    return Err("a borrow that crosses into a boundary".to_string());
                }
                let is_there = |(here, there): &(usize, usize)| {
                    *here < work.slots.len() && *there < contingency.slots.len()
                };
                if !retained.iter().all(is_there) {
                    return Err("a boundary retains what it was not given".to_string());
                }
            }
            Act::Boundary { care, .. } => {
                for &(from, to) in care {
                    self.place(from)?;
                    self.to(To::Place(to))?;
                }
            }
            Act::Exit(_, gives) => {
                if self.flow.kind != Kind::Control {
                    return Err("`■` in a body of a named boundary".to_string());
                }
                let mut gives = gives.iter().flatten();
                gives.try_for_each(|from| self.from(*from))?;
            }
            Act::Go | Act::Loop { .. } | Act::Again(_) | Act::Leave | Act::Fault | Act::End => {}
        }
        for runs in operations(&step.act) {
            match runs.by {
                By::Body(body) => {
                    self.given(&runs.given, Some(self.body(body, Kind::Control)?))?;
                }
                By::Host => self.given(&runs.given, None)?,
                By::Itself if runs.given.is_empty() => {}
                By::Itself => return Err("an operation that nobody runs is given one".to_string()),
            }
            for way in &runs.ways {
                way.atom.map_or(Ok(()), |atom| self.atom(atom))?;
                self.moves(&way.moves)?;
                way.payload.iter().try_for_each(|to| self.to(*to))?;
                way.back.iter().try_for_each(|place| self.place(*place))?;
            }
        }
        Ok(())
    }
}

// Part 2. The table.

type Summaries<'a> = HashMap<(usize, Option<Gift>), &'a Summary>;

fn validate_protocol(
    bodies: &Bodies,
    proof: &Protocol,
    tables: &[Query],
    kernels: &mut [Kernel],
) -> Result<(), String> {
    let Protocol { machine, table } = proof;
    if machine.states.is_empty() || machine.is_behavior {
        return Err("it is no policy with states".to_string());
    }
    for state in &machine.states {
        let mut events = state.lines.keys();
        if !state.no_exit.is_empty() || events.any(|event| !matches!(event, PolicyEvent::Given(..)))
        {
            return Err(format!(
                "the state `{}` speaks of more than the resource",
                state.name
            ));
        }
    }
    let mut summaries = Summaries::new();
    for one in &table.beginnings {
        if summaries
            .insert((one.body, one.gift), &one.summary)
            .is_some()
        {
            return Err(format!(
                "body {} begins twice with {:?}",
                one.body, one.gift
            ));
        }
    }
    // What the host gives to the control that it starts is in the first state.
    for body in &bodies.entries {
        let flow = &bodies.flows[body];
        for slot in 0..flow.slots.len() {
            if !summaries.contains_key(&(*body, Some((slot, 0)))) {
                return Err(format!(
                    "`{}` does not begin with a resource in its place {slot}",
                    flow.name
                ));
            }
        }
        if flow.given_stores && !table.stores.contains(&0) {
            return Err(format!(
                "`{}` is given stores, and they have not the first state",
                flow.name
            ));
        }
    }
    for body in &bodies.makes {
        if !summaries.contains_key(&(*body, None)) {
            let name = &bodies.flows[body].name;
            return Err(format!("`{name}` does not begin for what comes into it"));
        }
    }
    for beginning in &table.beginnings {
        let Some(flow) = bodies.flows.get(&beginning.body) else {
            return Err(format!("there is no body {}", beginning.body));
        };
        let gives = match beginning.gift {
            None => None,
            Some((slot, state)) => match flow.slots.get(slot) {
                Some(slot) => Some((slot.place, state)),
                None => return Err(format!("`{}` has no place {slot}", flow.name)),
            },
        };
        let mut walk = Walk {
            bodies,
            machine,
            stores: &table.stores,
            summaries: &summaries,
            flow,
            parents: &bodies.parents[&beginning.body],
            query: &tables[flow.tables],
            kernel: &mut kernels[flow.tables],
            beginning,
            line: 0,
            faults: Vec::new(),
            loops: Vec::new(),
            named: BTreeSet::new(),
        };
        let (place, state) = gives.unwrap_or((RUN, 0));
        let begins = Holding::from([(Held { place, state }, bdd::TRUE)]);
        if let Err(error) = walk.block(0, begins) {
            return Err(format!("`{}`:{}: {error}", flow.name, walk.line));
        }
    }
    Ok(())
}

/// A resource, as a statement finds it.
#[derive(Clone, Copy)]
struct Found {
    from: From,
    state: StateId,
    /// The histories on which it is there.
    on: Formula,
}

impl Found {
    fn is_from(&self, given: &Given) -> bool {
        given.from.contains(&self.from)
    }

    fn is_moved_by(&self, way: &Way) -> bool {
        let is_back = matches!(self.from, From::Place(place) if way.back.contains(&place));
        is_back || way.moves.iter().any(|one| one.from == self.from)
    }
}

/// Whether the operand may be a borrow of another place.
fn is_unsure(given: &Given) -> bool {
    given.from.len() > 1
}

/// How an operation ends: with an alternative, or with a fault.
type With = Option<usize>;

/// A loop whose body is walked.
struct Open {
    block: usize,
    /// `H`, in the diagram of the kernel.
    head: Holding,
    /// What its `□` leave with.
    leaves: Holding,
}

/// The walk of a body from one of its beginnings.
struct Walk<'a> {
    bodies: &'a Bodies<'a>,
    machine: &'a Machine,
    stores: &'a BTreeSet<StateId>,
    summaries: &'a Summaries<'a>,
    flow: &'a Flow,
    parents: &'a [Option<usize>],
    query: &'a Query<'a>,
    kernel: &'a mut Kernel,
    beginning: &'a Beginning,
    line: u32,
    /// For each lexical boundary whose work is walked, innermost last, what is
    /// held where a statement of it may fault ([PL4]).
    faults: Vec<Holding>,
    /// The loops around, innermost last.
    loops: Vec<Open>,
    /// The atoms that are decided by now, as far as the statements so far name
    /// them, whether they can run or not.
    named: BTreeSet<usize>,
}

impl<'a> Walk<'a> {
    fn add(&mut self, holding: &mut Holding, held: Held, on: Formula) {
        if on != bdd::FALSE {
            let known = holding.entry(held).or_insert(bdd::FALSE);
            *known = self.kernel.diagram.or(*known, on);
        }
    }

    fn within(&mut self, holding: &Holding, guard: Formula) -> Holding {
        let mut out = Holding::new();
        for (&held, &histories) in holding {
            let both = self.kernel.diagram.and(histories, guard);
            self.add(&mut out, held, both);
        }
        out
    }

    fn name(&self, state: StateId) -> String {
        name_of(self.machine, state)
    }

    /// An obligation: these histories cannot happen.
    fn forbid(&mut self, on: Formula, what: &str, state: StateId) -> Result<(), String> {
        if self.kernel.is_excluded(on) {
            return Ok(());
        }
        Err(format!("{what} in the state {}", self.name(state)))
    }

    /// What the table has not is needed, unless these histories cannot happen.
    fn needs(&mut self, on: Formula, what: &str, state: StateId) -> Result<(), String> {
        if self.kernel.is_excluded(on) {
            return Ok(());
        }
        let state = self.name(state);
        Err(format!("the table has not {what} in the state {state}"))
    }

    /// Whether a name of `block`, or of a block within, has this place.
    fn is_of(&self, place: PlaceId, block: usize) -> bool {
        let mut at = self.flow.places[place].scope;
        while let Some(scope) = at {
            if scope == block {
                return true;
            }
            at = self.parents[scope];
        }
        false
    }

    /// Walks a block from what is held before its first step, and gives what is
    /// after the last ([PL1]).
    fn block(&mut self, block: usize, mut live: Holding) -> Result<Holding, String> {
        let flow = self.flow;
        for step in &flow.blocks[block] {
            let guard = self.kernel.import(self.query, step.guard);
            let mut named = std::mem::take(&mut self.named);
            self.names_before(step, &mut named);
            self.named = named;
            let reach = self.within(&live, guard);
            let after = match reach.is_empty() {
                true => None,
                false => {
                    self.line = step.line;
                    let moved = self.moved(&step.moves, &reach)?;
                    Some(self.act(step, moved)?)
                }
            };
            let mut named = std::mem::take(&mut self.named);
            self.names_in(step, &mut named);
            self.named = named;
            let Some(after) = after else {
                continue;
            };
            let not_run = self.kernel.diagram.not(guard);
            live = self.within(&live, not_run);
            for (held, on) in after {
                self.add(&mut live, held, on);
            }
        }
        Ok(live)
    }

    /// The resources that a statement can find: those in the places, and where
    /// the run is followed those that come from outside.
    fn found(&self, reach: &Holding) -> Vec<Found> {
        let mut out = Vec::new();
        for (held, &on) in reach {
            if held.place != RUN {
                let (from, state) = (From::Place(held.place), held.state);
                out.push(Found { from, state, on });
                continue;
            }
            let stored = self.stores.iter().map(|&state| (From::Store, state));
            let all = stored.chain([(From::New, 0)]);
            out.extend(all.map(|(from, state)| Found { from, state, on }));
        }
        out
    }

    /// The histories on which the run is here, where it is followed.
    fn run_goes_on(&mut self, reach: &Holding, after: &mut Holding) -> Option<Formula> {
        const HERE: Held = Held {
            place: RUN,
            state: 0,
        };
        let on = *reach.get(&HERE)?;
        self.add(after, HERE, on);
        Some(on)
    }

    /// The resource stays in its place. What is in no place of this body is
    /// known by the table alone.
    fn stays(&mut self, after: &mut Holding, one: Found) {
        if let From::Place(place) = one.from {
            let held = Held {
                place,
                state: one.state,
            };
            self.add(after, held, one.on);
        }
    }

    fn moved(&mut self, moves: &[Move], reach: &Holding) -> Result<Holding, String> {
        let mut after = Holding::new();
        self.run_goes_on(reach, &mut after);
        for one in self.found(reach) {
            let mut goes = moves.iter().filter(|it| it.from == one.from).peekable();
            if goes.peek().is_none() {
                self.stays(&mut after, one);
            }
            for it in goes {
                self.arrives(&mut after, it.to, one.state, one.on)?;
            }
        }
        Ok(after)
    }

    /// A resource comes to a place, or into a store.
    fn arrives(
        &mut self,
        after: &mut Holding,
        to: To,
        state: StateId,
        on: Formula,
    ) -> Result<(), String> {
        match to {
            To::Place(place) => self.add(after, Held { place, state }, on),
            To::Store => {
                self.goes_in(on)?;
                self.is_stored(state, on)?;
            }
        }
        Ok(())
    }

    /// That the stores have a state.
    fn is_stored(&mut self, state: StateId, on: Formula) -> Result<(), String> {
        if self.stores.contains(&state) {
            return Ok(());
        }
        self.needs(on, "a store", state)
    }

    /// The resource that the body was given goes into a store. The end of the
    /// body may not be a step of it then.
    fn goes_in(&mut self, on: Formula) -> Result<(), String> {
        let Some((slot, state)) = self.beginning.gift else {
            return Ok(());
        };
        if let Some(event) = self.flow.slots[slot].event {
            let mut states = self.machine.states.iter();
            if states.any(|state| state.lines.contains_key(&event)) {
                let what = "a control whose end is a step of it stores what it was given";
                return self.forbid(on, what, state);
            }
        }
        if self.beginning.summary.stored {
            return Ok(());
        }
        self.needs(on, "that the body stores what it was given", state)
    }

    /// A resource has this state from now on, where it is.
    fn is_now(
        &mut self,
        after: &mut Holding,
        from: From,
        state: StateId,
        on: Formula,
    ) -> Result<(), String> {
        self.stays(after, Found { from, state, on });
        self.is_seen_in_store(from, state, on)
    }

    /// What lies in a store and is led by a borrow is led there.
    fn is_seen_in_store(&mut self, from: From, state: StateId, on: Formula) -> Result<(), String> {
        let is_in_store = match from {
            From::Place(place) => self.flow.places[place].in_store,
            From::Store | From::New => true,
        };
        if is_in_store {
            self.is_stored(state, on)?;
        }
        Ok(())
    }

    /// The place that is behind the borrow, or the slot, by which the body was
    /// given its resource.
    fn is_own(&self, place: PlaceId) -> Result<(), String> {
        let gift = self.beginning.gift.map(|(slot, _)| slot);
        if gift.map(|slot| self.flow.slots[slot].place) == Some(place) {
            return Ok(());
        }
        Err(format!(
            "place {place} is of a parameter that is not followed"
        ))
    }

    /// A statement faults while the resource is there: the contingency around
    /// it begins, or the body ends.
    fn fault(&mut self, from: From, state: StateId, on: Formula) -> Result<(), String> {
        let From::Place(place) = from else {
            return Ok(());
        };
        let place = self.flow.places[place].lent.unwrap_or(place);
        self.faults_with(Held { place, state }, on)
    }

    fn faults_with(&mut self, held: Held, on: Formula) -> Result<(), String> {
        if let Some(mut faults) = self.faults.pop() {
            self.add(&mut faults, held, on);
            self.faults.push(faults);
            return Ok(());
        }
        let Held { place, state } = held;
        if place == RUN {
            return Ok(());
        }
        let summary = &self.beginning.summary;
        let mut slots = self.flow.slots.iter();
        let (is_known, what) = if self.flow.places[place].scope.is_none() {
            self.is_own(place)?;
            (summary.faults.contains(&state), "a fault")
        } else if self.flow.kind == Kind::Work
            && let Some(slot) = slots.position(|slot| slot.place == place)
        {
            let is_known = summary.kept.contains(&(slot, state));
            (is_known, "what a boundary keeps")
        } else {
            return Ok(());
        };
        if is_known {
            return Ok(());
        }
        self.needs(on, what, state)
    }

    /// The task waits while the resource is there: it can be stopped, and the
    /// fault of a member can arrive ([E-Stop], [TK5]).
    fn waits(
        &mut self,
        around: Around,
        from: From,
        state: StateId,
        on: Formula,
    ) -> Result<(), String> {
        let faults = self.kernel.import(self.query, around.faults);
        let arrives = self.kernel.diagram.and(on, faults);
        self.fault(from, state, arrives)?;
        let From::Place(place) = from else {
            return Ok(());
        };
        let place = self.flow.places[place].lent.unwrap_or(place);
        if self.flow.places[place].scope.is_some() {
            return Ok(());
        }
        self.is_own(place)?;
        if self.beginning.summary.stops.contains(&state) {
            return Ok(());
        }
        self.needs(on, "a stop", state)
    }

    /// The statement does nothing with the resource, but it may fault, and the
    /// task may wait at it.
    fn passes(
        &mut self,
        after: &mut Holding,
        faults: bool,
        around: Option<Around>,
        one: Found,
    ) -> Result<(), String> {
        self.stays(after, one);
        if faults {
            self.fault(one.from, one.state, one.on)?;
        }
        if let Some(around) = around {
            self.waits(around, one.from, one.state, one.on)?;
        }
        Ok(())
    }

    /// The same of the run.
    fn run_passes(
        &mut self,
        reach: &Holding,
        after: &mut Holding,
        faults: bool,
        around: Option<Around>,
    ) -> Result<Option<Formula>, String> {
        let Some(on) = self.run_goes_on(reach, after) else {
            return Ok(None);
        };
        let held = Held {
            place: RUN,
            state: 0,
        };
        if faults {
            self.faults_with(held, on)?;
        }
        if let Some(around) = around {
            let faults = self.kernel.import(self.query, around.faults);
            let arrives = self.kernel.diagram.and(on, faults);
            self.faults_with(held, arrives)?;
        }
        Ok(Some(on))
    }

    fn act(&mut self, step: &'a Step, reach: Holding) -> Result<Holding, String> {
        match &step.act {
            Act::Go => return Ok(reach),
            Act::Run(one) => {
                return self.operation(std::slice::from_ref(one), None, None, &reach);
            }
            Act::Await(all, cancelled, around) => {
                return self.operation(all, *cancelled, Some(*around), &reach);
            }
            Act::Spawn {
                body,
                given,
                payload,
                lent,
            } => return self.spawn(*body, given, payload, lent, &reach),
            Act::Supervise {
                work,
                contingency,
                given,
                retained,
                faults,
                around,
            } => {
                let mut after = Holding::new();
                self.run_passes(&reach, &mut after, *faults, *around)?;
                for one in self.found(&reach) {
                    let given: Vec<&Given> = given.iter().filter(|it| one.is_from(it)).collect();
                    if given.is_empty() {
                        self.passes(&mut after, *faults, *around, one)?;
                    }
                    for it in given {
                        self.supervised((*work, *contingency), it.slot, retained, one)?;
                    }
                }
                return Ok(after);
            }
            Act::Loop { block, inside } => return self.go_in(*block, inside, &reach),
            Act::Boundary {
                work,
                contingency,
                care,
            } => return self.boundary((*work, *contingency), care, reach),
            Act::Again(block) => {
                let Some(open) = self.loops.iter().rfind(|open| open.block == *block) else {
                    return Err(format!("no loop around has block {block}"));
                };
                let head = open.head.clone();
                for (held, on) in reach {
                    // The parameters of the loop have what this statement
                    // gives them.
                    let is_given = step.moves.iter().any(|one| one.to == To::Place(held.place));
                    let goes = is_given || !self.is_of(held.place, *block);
                    // Those that are not in `H` cannot happen.
                    let known = head.get(&held).copied().unwrap_or(bdd::FALSE);
                    let others = self.kernel.diagram.minus(on, known);
                    if goes && !self.kernel.is_excluded(others) {
                        self.is_in_head(&head, held, others)?;
                    }
                }
            }
            Act::Leave => {
                let Some(mut open) = self.loops.pop() else {
                    return Err("`□` outside of a loop".to_string());
                };
                for (held, on) in reach {
                    if !self.is_of(held.place, open.block) {
                        self.add(&mut open.leaves, held, on);
                    }
                }
                self.loops.push(open);
            }
            Act::Exit(alternative, gives) => {
                for one in self.found(&reach) {
                    self.exit(*alternative, gives, one)?;
                }
            }
            Act::Fault => {
                for (held, on) in reach {
                    let place = self.flow.places[held.place].lent.unwrap_or(held.place);
                    self.faults_with(Held { place, ..held }, on)?;
                }
            }
            Act::End => {}
        }
        Ok(Holding::new())
    }

    // Operations.

    /// The line for an operation that is given a resource in a state.
    fn rule(&self, given: &Given, state: StateId) -> Result<Option<&'a PolicyRule>, String> {
        rule_of(self.machine, given.event, state)
    }

    /// Whether the policy forbids that the operation begins, which is an
    /// obligation then ([PL6]).
    fn may_not_begin(&mut self, given: &Given, one: Found) -> Result<bool, String> {
        let is_forbidden = self.rule(given, one.state)? == Some(&PolicyRule::Forbidden);
        if is_forbidden {
            self.forbid(one.on, "a forbidden operation may begin", one.state)?;
        }
        Ok(is_forbidden)
    }

    /// The state after an operation that was given the resource ends so. There
    /// is none where the policy forbids it, and that is an obligation.
    fn led(
        &mut self,
        given: &Given,
        with: With,
        state: StateId,
        on: Formula,
    ) -> Result<Option<StateId>, String> {
        match target(self.rule(given, state)?, with, state)? {
            PolicyTarget::State(next) => Ok(Some(next)),
            PolicyTarget::Forbidden => {
                self.forbid(on, "an operation may complete as it must not", state)?;
                Ok(None)
            }
        }
    }

    /// The summary of a body for a resource that it is given.
    fn summary(&self, body: usize, gift: Gift) -> Result<&'a Summary, String> {
        let summary = self.summaries.get(&(body, Some(gift))).copied();
        summary.ok_or_else(|| {
            let (slot, state) = (gift.0, self.name(gift.1));
            let name = &self.bodies.flows[&body].name;
            format!(
                "`{name}` does not begin with a resource in its place {slot} in the state {state}"
            )
        })
    }

    /// What a body gives in its payloads that it was not given itself.
    /// A body that is run has a beginning for it, unless nothing comes into it.
    fn made(&self, body: usize) -> Vec<(usize, usize, StateId)> {
        let summary = self.summaries.get(&(body, None)).into_iter();
        let exits = summary.flat_map(|summary| &summary.exits);
        let exits = exits.filter_map(|&(with, ends, state)| match ends {
            Ends::Payload(at) => Some((with, at, state)),
            Ends::Behind => None,
        });
        exits.collect()
    }

    /// `on ∧ d.a`.
    fn with(&mut self, on: Formula, atom: usize) -> Formula {
        let atom = self.kernel.diagram.variable(atom);
        self.kernel.diagram.and(on, atom)
    }

    /// An operation, or the operands of `await first` with the atom of the
    /// form's own `cancelled`. The task waits where `around` is said.
    fn operation(
        &mut self,
        all: &'a [Runs],
        cancelled: Option<usize>,
        around: Option<Around>,
        reach: &Holding,
    ) -> Result<Holding, String> {
        let mut after = Holding::new();
        let may_fault = all.iter().any(|runs| runs.faults);
        if let Some(on) = self.run_passes(reach, &mut after, may_fault, around)? {
            for runs in all {
                let By::Body(body) = runs.by else { continue };
                for (with, at, state) in self.made(body) {
                    if let Some((atom, to)) = place_of(runs, with, at)? {
                        let on = self.with(on, atom);
                        self.arrives(&mut after, to, state, on)?;
                    }
                }
            }
        }
        for one in self.found(reach) {
            let given = all.iter().flat_map(|runs| &runs.given);
            let given: Vec<&Given> = given.filter(|it| one.is_from(it)).collect();
            let mut ways = all.iter().flat_map(|runs| &runs.ways);
            let is_moved = ways.any(|way| one.is_moved_by(way));
            if given.is_empty() && !is_moved || given.iter().any(|it| is_unsure(it)) {
                self.passes(&mut after, may_fault, around, one)?;
            }
            if given.is_empty() && !is_moved {
                continue;
            }
            // The host releases what it was given by value and does not
            // give back.
            let is_gone = given.iter().any(|it| it.how == How::ByValue);
            for runs in all {
                self.operand(&mut after, runs, one, is_gone)?;
                if let Some(around) = around {
                    self.waits_with(runs, around, one)?;
                }
            }
            if let (Some(around), true) = (around, given.is_empty()) {
                self.waits(around, one.from, one.state, one.on)?;
            }
            if let Some(atom) = cancelled {
                let on = self.with(one.on, atom);
                if given.is_empty() {
                    self.stays(&mut after, Found { on, ..one });
                }
                self.cancelled(&mut after, all, Found { on, ..one }, is_gone)?;
            }
        }
        Ok(after)
    }

    /// One operation is the one that ends. It was given the resource, or takes
    /// it from its place, or another operand has it.
    fn operand(
        &mut self,
        after: &mut Holding,
        runs: &'a Runs,
        one: Found,
        is_gone: bool,
    ) -> Result<(), String> {
        let mut is_given = false;
        for given in runs.given.iter().filter(|it| one.is_from(it)) {
            is_given = true;
            self.given(after, runs, given, one)?;
        }
        if runs.faults && !is_given && !is_gone {
            self.fault(one.from, one.state, one.on)?;
        }
        let takes = runs.ways.iter().any(|way| {
            let mut moves = way.moves.iter();
            moves.any(|it| it.from == one.from)
        });
        for way in &runs.ways {
            // The `cancelled` of an operand is the one of the form.
            let Some(atom) = way.atom else { continue };
            let on = self.with(one.on, atom);
            for it in way.moves.iter().filter(|it| it.from == one.from) {
                self.arrives(after, it.to, one.state, on)?;
            }
            let is_back = matches!(one.from, From::Place(place) if way.back.contains(&place));
            // What one alternative takes from its place is not there with
            // another one, unless it is of another member.
            let is_elsewhere = is_given || is_gone || is_back || (takes && !way.shares);
            if !is_elsewhere {
                self.stays(after, Found { on, ..one });
            }
        }
        Ok(())
    }

    /// The operation is given the resource: how it ends with it.
    fn given(
        &mut self,
        after: &mut Holding,
        runs: &'a Runs,
        given: &Given,
        one: Found,
    ) -> Result<(), String> {
        if self.may_not_begin(given, one)? || self.kernel.is_excluded(one.on) {
            return Ok(());
        }
        let mut ends: Vec<(With, Ends, StateId)> = Vec::new();
        if let By::Body(body) = runs.by {
            let summary = self.summary(body, (given.slot, one.state))?;
            if summary.stored {
                self.goes_in(one.on)?;
            }
            let exits = summary.exits.iter();
            ends.extend(exits.map(|&(with, ends, state)| (Some(with), ends, state)));
            let faults = summary.faults.iter();
            ends.extend(faults.map(|&state| (None, Ends::Behind, state)));
        } else {
            let all = (0..runs.ways.len()).map(Some);
            let all = all.chain(runs.faults.then_some(None));
            ends.extend(all.map(|with| (with, Ends::Behind, one.state)));
        }
        for (with, ends, state) in ends {
            let Some(with) = with else {
                if let Some(state) = self.led(given, None, state, one.on)?
                    && given.how != How::ByValue
                {
                    self.fault(one.from, state, one.on)?;
                    self.is_seen_in_store(one.from, state, one.on)?;
                }
                continue;
            };
            let Some(way) = runs.ways.get(with) else {
                return Err(format!("there is no alternative {with}"));
            };
            let Some(atom) = way.atom else { continue };
            let on = self.with(one.on, atom);
            let Some(state) = self.led(given, Some(with), state, on)? else {
                continue;
            };
            match ends {
                Ends::Payload(at) => match way.payload.get(at) {
                    Some(to) => self.arrives(after, *to, state, on)?,
                    None => return Err(format!("the payload has no place {at}")),
                },
                Ends::Behind if given.how != How::ByValue => {
                    self.is_now(after, one.from, state, on)?;
                }
                // The host can give it back in any place of the payload.
                Ends::Behind => {
                    for to in &way.payload {
                        self.arrives(after, *to, state, on)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The task waits for an operation that was lent the resource. It is found
    /// as it was, as a stop finds the body that has it, or as a completion by
    /// the host has left it.
    fn waits_with(&mut self, runs: &Runs, around: Around, one: Found) -> Result<(), String> {
        for given in runs.given.iter().filter(|it| one.is_from(it)) {
            let is_forbidden = self.rule(given, one.state)? == Some(&PolicyRule::Forbidden);
            if given.how == How::ByValue || self.kernel.is_excluded(one.on) {
                continue;
            }
            let mut states = BTreeSet::from([one.state]);
            if let By::Body(body) = runs.by {
                if !is_forbidden {
                    let summary = self.summary(body, (given.slot, one.state))?;
                    states.extend(&summary.stops);
                }
            } else {
                let all = (0..runs.ways.len()).map(Some);
                for with in all.chain(runs.faults.then_some(None)) {
                    let rule = self.rule(given, one.state)?;
                    if let PolicyTarget::State(next) = target(rule, with, one.state)? {
                        states.insert(next);
                    }
                }
            }
            for state in states {
                self.waits(around, one.from, state, one.on)?;
                self.is_seen_in_store(one.from, state, one.on)?;
            }
        }
        Ok(())
    }

    /// The form's own `cancelled`: each operation of the host completes so.
    fn cancelled(
        &mut self,
        after: &mut Holding,
        all: &[Runs],
        one: Found,
        is_gone: bool,
    ) -> Result<(), String> {
        for runs in all {
            for given in runs.given.iter().filter(|it| one.is_from(it)) {
                let Some(with) = runs.ways.iter().position(|way| way.atom.is_none()) else {
                    return Err("an operand has no `cancelled`".to_string());
                };
                if let Some(state) = self.led(given, Some(with), one.state, one.on)?
                    && !is_gone
                {
                    self.is_now(after, one.from, state, one.on)?;
                }
            }
        }
        Ok(())
    }

    /// `spawn`. What is lent exclusively has two places from here on: one as it
    /// is once the set is drained, and one as it is until then.
    fn spawn(
        &mut self,
        body: usize,
        given: &[Given],
        payload: &[Vec<To>],
        lent: &BTreeMap<PlaceId, PlaceId>,
        reach: &Holding,
    ) -> Result<Holding, String> {
        let place_of = |with: usize, at: usize| {
            let to = payload.get(with).and_then(|to| to.get(at)).copied();
            to.ok_or(format!("the payload {with} has no place {at}"))
        };
        let mut after = Holding::new();
        if let Some(on) = self.run_goes_on(reach, &mut after) {
            for (with, at, state) in self.made(body) {
                self.arrives(&mut after, place_of(with, at)?, state, on)?;
            }
        }
        for one in self.found(reach) {
            let given = given.iter().filter(|it| one.is_from(it));
            let given: Vec<&Given> = given.collect();
            if given
                .iter()
                .all(|it| it.how == How::Shared || is_unsure(it))
            {
                self.stays(&mut after, one);
            }
            for it in given {
                if self.may_not_begin(it, one)? || self.kernel.is_excluded(one.on) {
                    continue;
                }
                let summary = self.summary(body, (it.slot, one.state))?;
                if summary.stored {
                    self.goes_in(one.on)?;
                }
                // As it was, as a stop finds it, and as the member ended.
                let mut until = BTreeSet::from([one.state]);
                until.extend(&summary.stops);
                for &(with, ends, state) in &summary.exits {
                    let Some(state) = self.led(it, Some(with), state, one.on)? else {
                        continue;
                    };
                    match ends {
                        Ends::Payload(at) => {
                            self.arrives(&mut after, place_of(with, at)?, state, one.on)?;
                        }
                        Ends::Behind => {
                            until.insert(state);
                            if it.how == How::Exclusive {
                                self.is_now(&mut after, one.from, state, one.on)?;
                            }
                        }
                    }
                }
                for &state in &summary.faults {
                    until.extend(self.led(it, None, state, one.on)?);
                }
                if it.how != How::Exclusive {
                    continue;
                }
                for state in until {
                    if let From::Place(place) = one.from {
                        let place = lent[&place];
                        self.add(&mut after, Held { place, state }, one.on);
                    }
                    self.is_seen_in_store(one.from, state, one.on)?;
                }
            }
        }
        Ok(after)
    }

    /// A named boundary is given the resource by value: its work begins with
    /// it, and its contingency with what the parameters of the work had where
    /// it faulted. That can be one that the work has got itself.
    fn supervised(
        &mut self,
        (work, contingency): (usize, usize),
        slot: usize,
        retained: &[(usize, usize)],
        one: Found,
    ) -> Result<(), String> {
        if self.kernel.is_excluded(one.on) {
            return Ok(());
        }
        let own = self.summaries.get(&(work, None)).copied();
        let work = self.summary(work, (slot, one.state))?;
        if work.stored {
            self.goes_in(one.on)?;
        }
        for (here, there) in retained {
            for &(_, state) in work.kept.iter().filter(|(at, _)| at == here) {
                if self.summary(contingency, (*there, state))?.stored {
                    self.goes_in(one.on)?;
                }
            }
            let own = own.iter().flat_map(|own| &own.kept);
            for &(_, state) in own.filter(|(at, _)| at == here) {
                self.summary(contingency, (*there, state))?;
            }
        }
        Ok(())
    }

    fn exit(
        &mut self,
        alternative: usize,
        gives: &[Option<From>],
        one: Found,
    ) -> Result<(), String> {
        let mut ends = Vec::new();
        for (at, from) in gives.iter().enumerate() {
            if *from == Some(one.from) {
                ends.push(Ends::Payload(at));
            }
        }
        if let From::Place(place) = one.from
            && self.flow.places[place].scope.is_none()
        {
            self.is_own(place)?;
            ends.push(Ends::Behind);
        }
        for ends in ends {
            let exits = &self.beginning.summary.exits;
            if !exits.contains(&(alternative, ends, one.state)) {
                let what = format!("an exit with alternative {alternative}");
                self.needs(one.on, &what, one.state)?;
            }
        }
        Ok(())
    }

    /// A lexical boundary ([PL4]). A name of its work holds nothing after it,
    /// and what is in its care has a name in the contingency.
    fn boundary(
        &mut self,
        (work, contingency): (usize, usize),
        care: &[(PlaceId, PlaceId)],
        reach: Holding,
    ) -> Result<Holding, String> {
        self.faults.push(Holding::new());
        let mut after = self.block(work, reach)?;
        let faulted = self.faults.pop().expect("the faults of this boundary");
        let mut begins = Holding::new();
        for (held, on) in faulted {
            let mut names = care
                .iter()
                .filter(|(from, _)| *from == held.place)
                .peekable();
            if names.peek().is_none() && !self.is_of(held.place, work) {
                self.add(&mut begins, held, on);
            }
            for &(_, place) in names {
                self.add(&mut begins, Held { place, ..held }, on);
            }
        }
        if !begins.is_empty() {
            self.block(contingency, begins)?;
        }
        after.retain(|held, _| {
            let is_in_care = care.iter().any(|(from, _)| *from == held.place);
            !is_in_care && !self.is_of(held.place, work)
        });
        Ok(after)
    }

    /// A loop ([PL3]): what is held after it.
    fn go_in(
        &mut self,
        block: usize,
        inside: &BTreeSet<usize>,
        reach: &Holding,
    ) -> Result<Holding, String> {
        let mut head = Holding::new();
        for (&held, &on) in self.beginning.heads.get(&block).into_iter().flatten() {
            if held.place >= self.flow.places.len() || (held.place == RUN && held.state != 0) {
                return Err(format!("a loop has no place {}", held.place));
            }
            let on = self.kernel.import(self.query, on);
            self.kernel.is_around(self.query, on, inside)?;
            self.add(&mut head, held, on);
        }
        for (&held, &on) in reach {
            self.is_in_head(&head, held, on)?;
        }
        let mut named = self.named.clone();
        self.names_within(block, &mut named);
        self.kernel.is_known_before(head.values(), &named)?;
        self.loops.push(Open {
            block,
            head: head.clone(),
            leaves: Holding::new(),
        });
        self.block(block, head)?;
        Ok(self.loops.pop().expect("this loop").leaves)
    }

    /// The atoms that a statement decides, and those that are decided or named in
    /// the blocks within it.
    fn names_in(&mut self, step: &Step, named: &mut BTreeSet<usize>) {
        self.names_of(step, named);
        for block in blocks_of(step) {
            self.names_within(block, named);
        }
    }

    fn names_of(&self, step: &Step, named: &mut BTreeSet<usize>) {
        let runs = match &step.act {
            Act::Run(runs) => std::slice::from_ref(runs),
            Act::Await(runs, cancelled, _) => {
                named.extend(cancelled);
                runs
            }
            _ => &[],
        };
        let ways = runs.iter().flat_map(|runs| &runs.ways);
        named.extend(ways.filter_map(|way| way.atom));
    }

    /// The atoms that a statement reads: those of its selector, and those that
    /// its task sets speak of.
    fn names_before(&mut self, step: &Step, named: &mut BTreeSet<usize>) {
        let around = match &step.act {
            Act::Await(_, _, around) => Some(*around),
            Act::Supervise { around, .. } => *around,
            _ => None,
        };
        let sets = around.map(|around| [around.sets, around.faults]);
        for formula in sets.into_iter().flatten().chain([step.guard]) {
            let formula = self.kernel.import(self.query, formula);
            self.kernel.names(formula, named);
        }
    }

    /// All of these of a block and of those within it. The walk says what is
    /// wrong with how they nest.
    fn names_within(&mut self, block: usize, named: &mut BTreeSet<usize>) {
        let flow = self.flow;
        let mut seen = BTreeSet::new();
        let mut open = vec![block];
        while let Some(block) = open.pop() {
            let steps = flow.blocks.get(block).filter(|_| seen.insert(block));
            for step in steps.into_iter().flatten() {
                self.names_before(step, named);
                self.names_of(step, named);
                open.extend(blocks_of(step));
            }
        }
    }

    /// `R(π, q) → H(π, q)`.
    fn is_in_head(&mut self, head: &Holding, held: Held, on: Formula) -> Result<(), String> {
        let known = head.get(&held).copied().unwrap_or(bdd::FALSE);
        if self.kernel.diagram.minus(on, known) == bdd::FALSE {
            return Ok(());
        }
        let state = self.name(held.state);
        Err(format!(
            "the loop has not all its histories for place {} in the state {state}",
            held.place
        ))
    }
}

/// The blocks that a statement has.
fn blocks_of(step: &Step) -> Vec<usize> {
    match &step.act {
        Act::Loop { block, .. } => vec![*block],
        Act::Boundary {
            work, contingency, ..
        } => vec![*work, *contingency],
        _ => Vec::new(),
    }
}

/// The atom of an alternative, and where a resource of its payload goes. The
/// `cancelled` of an operand of `await first` has no atom, and gives nothing.
fn place_of(runs: &Runs, with: usize, at: usize) -> Result<Option<(usize, To)>, String> {
    let Some(way) = runs.ways.get(with) else {
        return Err(format!("there is no alternative {with}"));
    };
    let Some(atom) = way.atom else {
        return Ok(None);
    };
    match way.payload.get(at) {
        Some(to) => Ok(Some((atom, *to))),
        None => Err(format!("the payload has no place {at}")),
    }
}
