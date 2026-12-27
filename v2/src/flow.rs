//! What the policies of a resource see of a program, and what the check of
//! one finds (`docs/v2/facts.md`, [V6]; the rule is [PL7] of
//! `docs/v2/core.md`, section 7.9).
//!
//! The checker writes a [`Flow`] of each body for each type of resource that
//! keeps a policy. It says how the resources of this type go from place to
//! place in the body, and which operations are given them. Like
//! `skeleton.rs`, this file is data and has no rule in it.

use crate::bdd::Formula;
use crate::skeleton::{Around, Machine};
use crate::typed::{PolicyEvent, StateId};
use std::collections::{BTreeMap, BTreeSet};

/// A place of a body, by its position in [`Flow::places`].
pub type PlaceId = usize;

/// The place that stands for the run itself. What is found there, in the
/// state 0, are the histories on which the run is at a statement, for the
/// resources that come from outside the body: those that it takes out of a
/// store, and those that an operation makes.
pub const RUN: PlaceId = 0;

/// Where a resource may be, and the state of its policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Held {
    pub place: PlaceId,
    pub state: StateId,
}

/// For each place and state, the histories on which a resource may be there
/// in this state.
pub type Holding = BTreeMap<Held, Formula>;

/// A body, as the policies of one type of resource see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flow {
    /// The declaration that the body belongs to.
    pub name: String,
    /// The position of the tables of the body, whose history atoms its
    /// formulas are over.
    pub tables: usize,
    pub kind: Kind,
    /// The first is [`RUN`].
    pub places: Vec<Spot>,
    /// The followed places of the parameters, in their order.
    pub slots: Vec<Slot>,
    /// Whether a parameter can hold a resource in a store.
    pub given_stores: bool,
    /// The bodies that a statement of this one enters. A named boundary is
    /// both of its bodies.
    pub runs: BTreeSet<usize>,
    /// The first block is that of the whole body.
    pub blocks: Vec<Vec<Step>>,
}

/// What a body is the body of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Control,
    /// The two of a named boundary.
    Work,
    Contingency,
}

/// A followed place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    /// The block whose end ends the name of the place. What is behind a
    /// parameter has none.
    pub scope: Option<usize>,
    /// Whether this is what a borrow refers to in a store.
    pub in_store: bool,
    /// The place that this one is while it is lent to the members of a set.
    pub lent: Option<PlaceId>,
}

/// A followed place of a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub place: PlaceId,
    /// The lines for the completion of this control that are steps of a
    /// resource here, where the parameter is the resource itself, by value.
    pub event: Option<PolicyEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub line: u32,
    pub guard: Formula,
    /// The moves that the operands make, all at once.
    pub moves: Vec<Move>,
    pub act: Act,
}

/// A resource goes from one place to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Move {
    pub from: From,
    pub to: To,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum From {
    Place(PlaceId),
    /// A store: any that the program puts a resource into.
    Store,
    /// The host has just made it.
    New,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum To {
    Place(PlaceId),
    Store,
}

/// What a statement does beside its moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Nothing.
    Go,
    Run(Runs),
    /// An operation that the task waits for, or the operands of `await
    /// first` with the atom of the form's own `cancelled`.
    Await(Vec<Runs>, Option<usize>, Around),
    /// `spawn`. What the member gives in its payload goes to places of the
    /// set.
    Spawn {
        body: usize,
        given: Vec<Given>,
        /// For each alternative, where each resource of its payload goes.
        payload: Vec<Vec<To>>,
        /// For each place that is lent exclusively, the one that it is
        /// while the member has it.
        lent: BTreeMap<PlaceId, PlaceId>,
    },
    /// `supervise b`. The turn can pass in an async boundary.
    Supervise {
        work: usize,
        contingency: usize,
        given: Vec<Given>,
        /// For each followed place that the boundary retains, the slot of the
        /// work and that of the contingency.
        retained: Vec<(usize, usize)>,
        faults: bool,
        around: Option<Around>,
    },
    /// A loop, with the history atoms of its body and of the blocks within.
    Loop {
        block: usize,
        inside: BTreeSet<usize>,
    },
    /// A lexical boundary, and the names in its care, each with the name that
    /// the contingency has for it.
    Boundary {
        work: usize,
        contingency: usize,
        care: Vec<(PlaceId, PlaceId)>,
    },
    /// `↑ ℓ` or `recover ↑ ℓ`, with the block of the loop.
    Again(usize),
    /// `□` of the innermost loop.
    Leave,
    /// `■` with this alternative. The resources of its payload come from
    /// here, in their order.
    Exit(usize, Vec<Option<From>>),
    /// `fault` or `escalate`.
    Fault,
    /// `terminate` and `⊥`: the run does not go on in this body.
    End,
}

/// An operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runs {
    pub given: Vec<Given>,
    pub by: By,
    /// The ways in which it completes, by the alternatives of its contract.
    pub ways: Vec<Way>,
    pub faults: bool,
}

/// Who runs an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// A body of the program.
    Body(usize),
    /// The host, which can give back what it is given by value.
    Host,
    /// It is built in, or a member is waited for. What it does with its
    /// operands is in the moves.
    Itself,
}

/// A resource that an operation is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    /// The place in the parameters of the body, by its position in
    /// [`Flow::slots`]. It is 0 where the host runs the operation.
    pub slot: usize,
    /// The lines for the operation where it is given the resource itself.
    pub event: Option<PolicyEvent>,
    /// The places that the operand may be, or be a borrow of.
    pub from: Vec<From>,
    pub how: How,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    ByValue,
    Exclusive,
    Shared,
}

/// One way in which an operation completes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// The history atom. The `cancelled` of an operand of `await first` has
    /// none, since it is the one of the form.
    pub atom: Option<usize>,
    pub moves: Vec<Move>,
    /// Where the resources of the payload go, in their order. The host may
    /// give in each what it was given.
    pub payload: Vec<To>,
    /// One of several members is delivered: what is in the places of the set
    /// can be of another one, and stays too.
    pub shares: bool,
    /// The set is drained: what these places stood for is not lent now.
    pub back: Vec<PlaceId>,
}

/// Where a resource is when a body ends that was given it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ends {
    /// Behind the borrow by which it was lent.
    Behind,
    /// In the payload, by its position among the followed places there.
    Payload(usize),
}

/// What a body does with a resource that it was given, or with those that
/// come from outside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub exits: BTreeSet<(usize, Ends, StateId)>,
    /// The states behind the borrow where a fault leaves the body.
    pub faults: BTreeSet<StateId>,
    /// Those in which a stop can find it.
    pub stops: BTreeSet<StateId>,
    /// For a work of a named boundary, the slot whose parameter holds it
    /// where the work faults, and its state there. What is assigned to a
    /// marked parameter was not given in that slot.
    pub kept: BTreeSet<Gift>,
    /// Whether the body puts it into a store.
    pub stored: bool,
}

/// A resource that a body is given: in this slot, in this state.
pub type Gift = (usize, StateId);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginning {
    pub body: usize,
    /// Nothing, where the resources that come from outside are followed.
    pub gift: Option<Gift>,
    /// `H` of each loop, by its block ([PL3]).
    pub heads: BTreeMap<usize, Holding>,
    pub summary: Summary,
}

/// What the search finds for a policy of a type of resource.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// The states in which the program has a resource in a store.
    pub stores: BTreeSet<StateId>,
    pub beginnings: Vec<Beginning>,
}

/// The certificate of one policy that a type of resource keeps, but for the
/// entailments, which are among those of the bodies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protocol {
    pub machine: Machine,
    pub table: Table,
}

/// A type of resource that keeps policies, with the bodies that the program
/// runs, by the numbers that the skeletons have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Followed {
    pub resource: String,
    pub flows: BTreeMap<usize, Flow>,
    pub proofs: Vec<Protocol>,
}
