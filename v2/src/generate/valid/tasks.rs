//! The tasks of slice 4 in the generator of valid programs: `async control`
//! and `extern async control`, `await` of either in the body of an async
//! control, and `run` of either from a control that is not async ([W10]).
//!
//! An async control is a callable of its own kind: it is invoked only by
//! `await`, `run` and `spawn`, so its signature is kept apart from those that
//! a decision calls ([`Generator::asyncs`]). Every async signature is one
//! that [TK4] lets a task hold while it waits: the parameters it takes by
//! value and the fields of its payloads hold no obligation, so their types
//! are fault-releasable ([T3]) and a task that receives one has nothing to
//! end, and it takes no borrow. An `extern async control` lists
//! `cancelled` half of the time, and is then cancellable ([W12]): the
//! alternative has no payload and no condition. A defined async control may
//! list `cancelled` too, as an alternative like any other.
//!
//! A task can be stopped wherever it waits ([E-Stop]), so at every `await`
//! no name in scope whose type is not fault-releasable is available, and no
//! lexical boundary around the `await` has such a name in its care ([TK4]).
//! Before an `await` the generator ends every such name on the histories
//! that run it, as it ends obligations before a terminator
//! ([`Generator::discharge`] with [`Due::Stop`]). It writes the `await` only
//! where it can: a name of a body around the innermost loop cannot be ended
//! in the loop ([O6]), and a name in the care of a boundary is out of reach.
//!
//! An `await` and a `run` may fault where their callee says `faults` ([F1]),
//! as a decision on a sync control does, and they are written under the same
//! conditions ([`Generator::expose`]).

use super::data::{Due, Kind};
use super::{CallMode, Control, Generator, Range, Selector, Sig, Unit};
use crate::typed::Type;

impl Generator<'_> {
    /// A defined `async control`, written as [`Generator::control`] writes a
    /// control, with an async signature.
    pub(super) fn async_control(&mut self, index: usize) -> Control {
        self.asynchronous = true;
        let control = self.control(index);
        self.asynchronous = false;
        control
    }

    /// An `extern async control`, written as [`Generator::external`] writes
    /// an extern control, with an async signature.
    pub(super) fn host_async(&mut self, index: usize) -> Control {
        self.asynchronous = true;
        let control = self.external(index);
        self.asynchronous = false;
        control
    }

    /// Whether a value of the type may be taken by value or given in a
    /// payload by an async control: it holds no obligation and no borrow. A
    /// type of kind `copy` or `drop` is fault-releasable ([T3]), as [TK4]
    /// asks of what an async control takes by value and gives.
    pub(super) fn task_safe(&self, ty: &Type) -> bool {
        self.types.kind(ty) != Kind::Must && !matches!(ty, Type::Ref(_, _))
    }

    /// The parameters of an async signature: those of a type that
    /// [`Generator::task_safe`] admits, with their intervals.
    pub(super) fn task_parameters(&self, params: &mut Vec<(String, Type)>, pre: &mut Vec<Range>) {
        let kept: Vec<bool> = params.iter().map(|(_, ty)| self.task_safe(ty)).collect();
        let mut flags = kept.iter();
        params.retain(|_| *flags.next().expect("a flag for each parameter"));
        let mut flags = kept.iter();
        pre.retain(|_| *flags.next().expect("a flag for each interval"));
    }

    /// The contract of the async control being written: every payload field
    /// of a type that [`Generator::task_safe`] admits, and now and then the
    /// alternative `cancelled`, with which the body passes on the
    /// `cancelled` of an operation it awaited ([W12]).
    pub(super) fn task_contract(&mut self) {
        let mut contract = std::mem::take(&mut self.contract);
        for (_, fields) in &mut contract {
            for (_, ty) in fields.iter_mut() {
                if !self.task_safe(ty) {
                    *ty = self.random_type();
                }
            }
        }
        if self.rng.chance(1, 4) {
            contract.push(("cancelled".to_string(), Vec::new()));
        }
        self.contract = contract;
    }

    /// Whether the histories `running` can wait at an `await` here once the
    /// names that [TK4] forbids there are ended: each such name can be ended
    /// here, and no boundary around has one in its care.
    fn stoppable(&self, running: &[usize]) -> bool {
        if matches!(self.unit, Unit::Contingency(_) | Unit::Named) {
            return false;
        }
        if self
            .scopes
            .iter()
            .any(|scope| scope.work.as_ref().is_some_and(|work| !work.stops))
        {
            return false;
        }
        running.iter().all(|&index| {
            self.scope().live[index].env.iter().all(|(name, slot)| {
                slot.gone
                    || self.types.kind(&slot.ty) != Kind::Must
                    || self.releasable(&slot.ty)
                    || self.consumable(name, slot)
            })
        })
    }

    /// `d : Δ await f(ō) ▸ …` in the body of an async control, with `f` a
    /// defined or an extern async control. False where none can be written.
    pub(super) fn await_op(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let permitted = self.route().is_some();
        let callees: Vec<Sig> = self
            .asyncs
            .iter()
            .filter(|sig| !sig.faults || permitted)
            .cloned()
            .collect();
        if callees.is_empty() || !self.stoppable(running) {
            return false;
        }
        let callee = self.rng.pick(&callees).clone();
        // [TK4]: what may not be held where the task waits is ended first.
        self.discharge(selector, &Due::Stop);
        let running = self.running(selector);
        if running.is_empty() {
            return true;
        }
        let faults = callee.faults;
        self.call_op(selector, &running, &callee, CallMode::Await, faults)
    }

    /// `d : Δ run f(ō) ▸ …` in a control that is not async, with `f` a
    /// defined or an extern async control ([E-Run]). The root of the run is
    /// never stopped, so [TK4] asks nothing of the names here. False where
    /// none can be written.
    pub(super) fn run_op(&mut self, selector: &Selector, running: &[usize]) -> bool {
        if !matches!(self.unit, Unit::Control) {
            return false;
        }
        let permitted = self.route().is_some();
        let callees: Vec<Sig> = self
            .asyncs
            .iter()
            .filter(|sig| !sig.faults || permitted)
            .cloned()
            .collect();
        if callees.is_empty() {
            return false;
        }
        let callee = self.rng.pick(&callees).clone();
        let faults = callee.faults;
        self.call_op(selector, running, &callee, CallMode::Run, faults)
    }
}
