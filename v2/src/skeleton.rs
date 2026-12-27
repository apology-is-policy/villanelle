//! What a policy sees of a program, and what the check of one finds
//! (`docs/v2/facts.md`, [V6]; the rules are in `docs/v2/core.md`, section
//! 7.9).
//!
//! The checker writes a [`Skeleton`] of each body and the [`Machine`] of each
//! policy. The search walks the skeletons and gives a [`Table`], and the
//! kernel holds that table to the same skeletons. This file is their data
//! and has no rule in it.

use crate::bdd::Formula;
use crate::flow::Followed;
use crate::typed::{PolicyEvent, PolicyRule, StateId};
use std::collections::{BTreeMap, BTreeSet};

/// Where a policy is within a turn ([PL5]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct At {
    /// The state in which the turn began, or the part of it since a cut. In a
    /// body that is not async this is the state in which the body began.
    pub since: StateId,
    pub now: StateId,
}

impl At {
    /// Where a turn begins.
    pub fn new(state: StateId) -> Self {
        Self {
            since: state,
            now: state,
        }
    }

    /// The same turn, in another state.
    pub fn to(self, now: StateId) -> Self {
        Self { now, ..self }
    }
}

/// For each place in which a policy may be, the histories on which it may.
pub type States = BTreeMap<At, Formula>;

/// A body as a policy sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skeleton {
    /// The declaration that the body belongs to.
    pub name: String,
    /// The position of the tables of the body. The formulas of its steps, and
    /// those that a table has for it, are over their history atoms.
    pub tables: usize,
    /// Whether it is one of the two bodies of a named boundary.
    pub is_boundary: bool,
    /// The statements that matter to a policy, by block. The first block is
    /// that of the whole body.
    pub blocks: Vec<Vec<Step>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub line: u32,
    pub guard: Formula,
    pub act: Act,
}

/// What a statement does. A block is named by its position, and another body
/// by its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// An operation runs. It completes with one of its alternatives, each
    /// with its history atom, or it faults.
    Run {
        enters: Enters,
        atoms: Vec<usize>,
        faults: bool,
    },
    /// The task waits for an operation: one of the host, a control of the
    /// program, a member, for which only a behavior has a line, or a link,
    /// for which there is none. The last two have no body.
    Await {
        enters: Enters,
        atoms: Vec<usize>,
        faults: bool,
        around: Around,
    },
    /// `await first`, with its operands in their order and the atom of its own
    /// `cancelled`.
    First {
        operands: Vec<Operand>,
        cancelled: usize,
        around: Around,
    },
    /// `spawn`. It has no alternatives.
    Spawn(Enters),
    /// `cancel` of a set of members of this control, for which only a behavior
    /// has a line.
    Cancel(usize),
    /// `supervise b`. The turn can pass in an async boundary.
    Supervise {
        work: usize,
        contingency: usize,
        faults: bool,
        around: Option<Around>,
    },
    /// A loop, with the history atoms of its body and of the blocks within.
    Loop {
        block: usize,
        inside: BTreeSet<usize>,
    },
    /// A lexical boundary.
    Boundary { work: usize, contingency: usize },
    /// `↑ ℓ` or `recover ↑ ℓ`, with the block of the loop.
    Again(usize),
    /// `□` of the innermost loop.
    Leave,
    /// `■` with this alternative.
    Exit(usize),
    /// `fault` or `escalate`.
    Fault,
    /// `terminate`.
    End,
    /// `⊥`.
    Never,
}

/// What the task sets of a body say at a statement where the turn can pass
/// ([PL5]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Around {
    /// The histories on which one of its sets is available.
    pub sets: Formula,
    /// Those on which one is whose members may fault ([TK5]).
    pub faults: Formula,
}

/// An operand of `await first`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operand {
    /// The lines for an operation of the host, or for the `next` of a
    /// behavior. A `take` has none.
    pub event: Option<PolicyEvent>,
    /// The history atom of each alternative. The `cancelled` of an operation
    /// of the host has none, since it is the one of the form.
    pub atoms: Vec<Option<usize>>,
    pub faults: bool,
}

/// What a statement runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enters {
    /// The lines that a policy can have for it, where it can have some.
    pub event: Option<PolicyEvent>,
    /// The body that it runs, where that is one of the program.
    pub body: Option<usize>,
}

/// A policy, as it is required of a control, or the behavior of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub name: String,
    /// Whether it is a behavior ([PL8]): what has no line is forbidden, and it
    /// is of one thread.
    pub is_behavior: bool,
    /// The first is the one in which the policy begins.
    pub states: Vec<MachineState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineState {
    pub name: String,
    pub lines: BTreeMap<PolicyEvent, PolicyRule>,
    /// The alternatives with which the control may not exit here.
    pub no_exit: BTreeSet<usize>,
}

/// Who else can have a turn while a body waits ([PL5]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Others {
    /// Nobody. A body that is not async is here too, since no turn passes in
    /// it.
    Nobody,
    /// Threads that were spawned. The body runs in the thread of the control
    /// that the policy is required of, or in the root of a run.
    Spawned,
    /// Any thread. The body runs in one that was spawned.
    Anyone,
}

/// The ways in which turns lead from one state to another ([PL5]). One that
/// ends in the state in which it began is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turns {
    /// Those of the threads that were spawned.
    pub spawned: BTreeSet<(StateId, StateId)>,
    /// Those of the others.
    pub roots: BTreeSet<(StateId, StateId)>,
}

/// What the search finds for a policy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub turns: Turns,
    /// The bodies that are entered and have nothing that is a step ([PL2]).
    pub silent: BTreeSet<usize>,
    /// The other bodies that are entered, each with a state in which it can
    /// begin. The control that the policy is required of comes first.
    pub beginnings: Vec<Beginning>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginning {
    pub body: usize,
    pub others: Others,
    pub state: StateId,
    /// `H` of each loop, by its block ([PL3]).
    pub heads: BTreeMap<usize, States>,
    /// Nothing is said for the control that the policy is required of: its
    /// ends are asked, and nothing goes on after them.
    pub summary: Summary,
}

/// The ways in which a body can end when it begins in one state, each with
/// where the policy is then ([PL2], [PL4], [PL5]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub exits: BTreeSet<(usize, At)>,
    /// Where a body of a named boundary ends by `terminate`.
    pub on: BTreeSet<At>,
    pub faults: BTreeSet<At>,
    /// The states in which it may wait at an `await`, for a behavior: there the
    /// fault of a member can arrive ([PL8]).
    pub waits: BTreeSet<StateId>,
}

/// The certificate of one policy of one control, but for the entailments,
/// which are among those of the bodies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyProof {
    pub machine: Machine,
    /// The control that the policy is required of.
    pub root: usize,
    pub table: Table,
}

/// The certificates of the policies of a program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policed {
    /// The bodies that the tables name, by their numbers.
    pub skeletons: BTreeMap<usize, Skeleton>,
    pub proofs: Vec<PolicyProof>,
    /// The types of resources that keep policies ([PL7]).
    pub followed: Vec<Followed>,
}

impl Policed {
    /// The number of the policies.
    pub fn count(&self) -> usize {
        let kept = self.followed.iter().map(|one| one.proofs.len());
        self.proofs.len() + kept.sum::<usize>()
    }

    /// Whether a body that the certificates name has its tables here.
    pub fn names(&self, tables: usize) -> bool {
        let skeletons = self.skeletons.values().map(|body| body.tables);
        let flows = self.followed.iter().flat_map(|one| one.flows.values());
        let mut all = skeletons.chain(flows.map(|body| body.tables));
        all.any(|at| at == tables)
    }
}
