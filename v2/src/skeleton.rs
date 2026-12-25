//! What a policy sees of a program, and what the check of one finds
//! (`docs/v2/facts.md`, [V6]; the rules are in `docs/v2/core.md`, section
//! 7.9).
//!
//! The checker writes a [`Skeleton`] of each body and the [`Machine`] of each
//! policy. The search walks the skeletons and gives a [`Table`], and the
//! kernel holds that table to the same skeletons. This file is their data
//! and has no rule in it.

use crate::bdd::Formula;
use crate::typed::{PolicyEvent, PolicyRule, StateId};
use std::collections::{BTreeMap, BTreeSet};

/// For each state in which a policy may be, the histories on which it may.
pub type States = BTreeMap<StateId, Formula>;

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
    /// `supervise b`, for a boundary that is not async.
    Supervise {
        work: usize,
        contingency: usize,
        faults: bool,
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
    /// A statement of the tasks, with what it names. The rules for it ([PL5])
    /// are not written yet, so a body that has one can only be silent.
    Task(Vec<Enters>),
}

/// What a statement runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enters {
    /// The lines that a policy can have for it, where it can have some.
    pub event: Option<PolicyEvent>,
    /// The body that it runs, where that is one of the program.
    pub body: Option<usize>,
}

/// A policy, as it is required of a control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub name: String,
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

/// What the search finds for a policy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// The bodies that are entered and have nothing that is a step ([PL2]).
    pub silent: BTreeSet<usize>,
    /// The other bodies that are entered, each with a state in which it can
    /// begin. The control that the policy is required of comes first.
    pub beginnings: Vec<Beginning>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginning {
    pub body: usize,
    pub state: StateId,
    /// `H` of each loop, by its block ([PL3]).
    pub heads: BTreeMap<usize, States>,
    /// Nothing is said for the control that the policy is required of: its
    /// ends are asked, and nothing goes on after them.
    pub summary: Summary,
}

/// The ways in which a body can end when it begins in one state, each with
/// the state in which it does ([PL2], [PL4]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub exits: BTreeSet<(usize, StateId)>,
    /// Where a body of a named boundary ends by `terminate`.
    pub on: BTreeSet<StateId>,
    pub faults: BTreeSet<StateId>,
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
}
