//! The tasks of slice 4 in the generator of valid programs: `async control`
//! and `extern async control`, `await` of either in the body of an async
//! control, and `run` of either from a control that is not async or the work
//! of a named boundary ([W10]).
//!
//! An async control is a callable of its own kind: it is invoked only by
//! `await`, `run` and `spawn`, so its signature is kept apart from those that
//! a decision calls ([`Generator::asyncs`]). Every async signature is one
//! that [TK4] lets a task hold while it waits: the parameters it takes by
//! value and the fields of its payloads hold no obligation, so their types
//! are fault-releasable ([T3]) and a task that receives one has nothing to
//! end. A defined async control borrows some of its parameters now and then,
//! `&τ` or `&~τ` ([`Generator::lend_to_tasks`]), and may then give a borrow
//! of a place behind one of them in a payload, as a control does
//! ([`Generator::lend_from_control`]); an extern one takes no borrow, and no
//! payload of it holds one. An `extern async control` lists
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
//! conditions ([`Generator::expose`]). Their borrowed operands are those of a
//! call, and what they lend is lent until the decision.
//!
//! A borrow among the operands of `spawn` is held by the set ([TK3]). The
//! slot of the set holds the loans of the borrowed operands, so that the
//! steps of slices 1 to 3 see the places lent for as long as the set is
//! available, whether or not a later statement names it, and the loans end
//! where the set is drained. The lender outlives the set:
//!
//! - A spawn into a set of the body being written lends any name it sees,
//!   and a value bound to a name of its own to be lent ends with that body,
//!   after the drain.
//! - A spawn into a set of a body around the innermost loop is written with
//!   borrowed operands only at the start of the loop body, one loop in from
//!   the body of the set, and lends shared, and only names of that body or
//!   of the bodies around it. What one iteration lends is held through the
//!   iterations after it, where another shared loan of the place does not
//!   conflict with it, and after the loop.
//!
//! A payload name of `await next` of borrow type holds every loan of the
//! set, since any member may be the one that delivers ([TK3]).

use super::data::{Due, Kind};
use super::faults::Route;
use super::{
    Arm, CallMode, Command, Control, Expr, Generator, IntType, Know, POS, Range, Selector, Sig,
    SiteInfo, Unit, Val, add, stmt,
};
use crate::typed::{BorrowMode, Type};

/// How a callable is invoked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// By a decision or a capture.
    Sync,
    /// A defined `async control`: by `await`, `run` and `spawn`.
    Defined,
    /// An `extern async control`: by `await` and `run`. With the flag, it is
    /// cancellable ([W12]).
    Host(bool),
}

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
    /// asks of what an async control takes by value and gives. A borrowed
    /// parameter comes after, from [`Generator::lend_to_tasks`], and a
    /// payload field that borrows from one after that.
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

    /// Now and then a defined async control borrows a parameter of data,
    /// `&τ` to read it or `&~τ` to write it, as a control does ([TK3]). The
    /// choice is drawn from a source of its own, so that the programs in
    /// which no async control borrows are those that were written before.
    pub(super) fn lend_to_tasks(&mut self, params: &mut [(String, Type)]) {
        for (_, ty) in params.iter_mut() {
            // An outcome is decided by the body that owns it.
            if ty.is_scalar() || matches!(ty, Type::OutcomeNamed(_)) {
                continue;
            }
            match self.side.below(6) {
                0 | 1 => *ty = Type::Ref(BorrowMode::Shared, Box::new(ty.clone())),
                2 => *ty = Type::Ref(BorrowMode::Exclusive, Box::new(ty.clone())),
                _ => {}
            }
        }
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
    pub(super) fn stoppable(&self, running: &[usize]) -> bool {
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

    /// `d : Δ run f(ō) ▸ …` in a control that is not async, or in the work of
    /// a named boundary, which is not async whatever control supervises it
    /// ([W10]), with `f` a defined or an extern async control ([E-Run]). The
    /// root of the run is never stopped, so [TK4] asks nothing of the names
    /// here. A contingency calls only what is `contingent` ([F5]), and no
    /// async control is. In a named boundary one `run` in eight is written,
    /// as a source of randomness of its own says, so that the programs
    /// without one are those written before. False where none can be
    /// written.
    pub(super) fn run_op(&mut self, selector: &Selector, running: &[usize]) -> bool {
        match self.unit {
            Unit::Control => {}
            Unit::Named if self.named.chance(1, 8) => {}
            _ => return false,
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

    /// The signature of the producer `name`, a defined async control.
    fn producer(&self, name: &str) -> Option<&Sig> {
        self.asyncs
            .iter()
            .find(|sig| sig.name == name && sig.mode == Mode::Defined)
    }

    /// Whether a history of `running` holds an available task set: no
    /// lexical boundary stands there ([TK5]).
    pub(super) fn holds_set(&self, running: &[usize]) -> bool {
        running.iter().any(|&index| {
            self.scope().live[index]
                .env
                .values()
                .any(|slot| !slot.gone && matches!(slot.ty, Type::TasksNamed(_)))
        })
    }

    /// Whether a history of `running` holds an available set whose
    /// producer says `faults`: an `await` there may then fault ([TK5]).
    fn member_faults(&self, running: &[usize]) -> bool {
        running.iter().any(|&index| {
            self.scope().live[index]
                .env
                .values()
                .any(|slot| match &slot.ty {
                    Type::TasksNamed(producer) if !slot.gone => {
                        self.producer(producer).is_some_and(|sig| sig.faults)
                    }
                    _ => false,
                })
        })
    }

    /// The sets available on every history of `running`, with `consumed`
    /// only those that a statement here may move ([O6]).
    fn sets_on(&self, running: &[usize], consumed: bool) -> Vec<String> {
        let Some(&first) = running.first() else {
            return Vec::new();
        };
        let scope = self.scope();
        scope.live[first]
            .env
            .iter()
            .filter(|(name, slot)| {
                matches!(slot.ty, Type::TasksNamed(_))
                    && (!consumed || self.consumable(name, slot))
                    && running.iter().all(|&index| {
                        scope.live[index]
                            .env
                            .get(*name)
                            .is_some_and(|slot| !slot.gone)
                    })
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The count of members of the set `set` on the history `index`, as an
    /// interval ([TK6]). A loop whose body spawns into a set of a body
    /// around, or awaits its next member, renames it, and nothing is known
    /// of its count at the start of an iteration ([I9]). A drain before a
    /// terminator may do that anywhere in the body, so in the body of a loop
    /// the count of such a set is known by its type alone.
    fn count_of(&self, index: usize, set: &str) -> Range {
        let slot = &self.scope().live[index].env[set];
        match &slot.know {
            Know::Count(range) if slot.home >= self.floor() => *range,
            _ => Range::new(0, POS),
        }
    }

    /// Records that a statement here changes `set`: each loop between the
    /// body that binds it and this one changes it too ([I9]), and after the
    /// loop its count is known by its type alone.
    fn touch_set(&mut self, set: &str, home: usize) {
        for scope in &mut self.scopes[home + 1..] {
            if let Some(info) = &mut scope.looping {
                info.assignable.insert(set.to_string());
            }
        }
    }

    /// A step on the task sets of an async control. False where none can
    /// be written.
    pub(super) fn set_step(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let sets = self.sets_on(running, false);
        let mut choices: Vec<(u64, u8)> = Vec::new();
        if sets.len() < 2 {
            choices.push((3, 0));
        }
        if !sets.is_empty() {
            choices.extend([(5, 1), (2, 2), (2, 3), (1, 4), (2, 5)]);
        }
        let total: u64 = choices.iter().map(|(weight, _)| weight).sum();
        if total == 0 {
            return false;
        }
        let mut drawn = self.rng.below(total);
        let mut chosen = 0;
        for (weight, choice) in choices {
            if drawn < weight {
                chosen = choice;
                break;
            }
            drawn -= weight;
        }
        match chosen {
            0 => self.bind_set(selector, running),
            1 => self.spawn(selector, running),
            2 => self.next(selector, running),
            3 => {
                let sets = self.sets_on(running, true);
                if sets.is_empty() || !self.stoppable(running) {
                    return false;
                }
                let set = self.rng.pick(&sets).clone();
                self.drain_set(selector, running, &set)
            }
            4 => {
                let set = self.rng.pick(&sets).clone();
                self.push(selector, Command::Cancel { set });
                true
            }
            _ => self.count_op(selector, running, &sets),
        }
    }

    /// `~u : tasks⟨g⟩ := tasks⟨g⟩()` ([W11]). The set is drained by `await
    /// next` before the end of its scope ([TK2], [O5]), where no name that a
    /// fault does not release is held ([TK4]); so it is bound only where an
    /// `await` could be written now. A name of a body around the innermost
    /// loop cannot be ended in the loop, and the bodies around gain no name
    /// while the set lives, so none of them stands in the way of a drain
    /// later; a drain before a terminator that ends those bodies ends what
    /// it must of them, as the terminator would. A producer that says `faults` makes
    /// every `await` of the owner fault while the set is available ([TK5]);
    /// its set is bound only where a fault leaves the control, outside the
    /// works of boundaries.
    fn bind_set(&mut self, selector: &Selector, running: &[usize]) -> bool {
        if !matches!(self.unit, Unit::Control) {
            return false;
        }
        let out = matches!(self.route(), Some(Route::Out));
        let producers: Vec<Sig> = self
            .asyncs
            .iter()
            .filter(|sig| sig.mode == Mode::Defined && (!sig.faults || out))
            .cloned()
            .collect();
        if producers.is_empty() {
            return false;
        }
        if !self.stoppable(running) {
            return false;
        }
        let producer = self.rng.pick(&producers).name.clone();
        let set = self.fresh("u");
        let ty = Type::TasksNamed(producer.clone());
        self.push(
            selector,
            Command::Bind {
                mutable: true,
                name: set.clone(),
                ty: Some(ty.clone()),
                value: Expr::TasksEmpty(producer),
            },
        );
        let slot = self.slot(&ty, true, Know::Count(Range::point(0)));
        self.bind_name(running, &set, &slot);
        // Most sets get members at once.
        if self.rng.chance(3, 4) {
            for _ in 0..1 + self.rng.index(2) {
                self.spawn_into(selector, running, &set, false);
            }
        }
        true
    }

    /// `spawn g(ō) into u` ([E-Spawn]): the operands as for a call, with
    /// the precondition of the producer; one member more ([TK6]).
    fn spawn(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let sets: Vec<String> = self
            .sets_on(running, false)
            .into_iter()
            .filter(|set| self.scope().live[running[0]].env[set].mutable)
            .collect();
        if sets.is_empty() {
            return false;
        }
        let set = self.rng.pick(&sets).clone();
        self.spawn_into(selector, running, &set, false)
    }

    /// `spawn g(ō) into set`, where `set` is available and may change on
    /// every history of `running`; with `carrying`, at the start of the
    /// body of a loop. The set holds what the operands borrow ([TK3]).
    /// False where the operands cannot be written.
    fn spawn_into(
        &mut self,
        selector: &Selector,
        running: &[usize],
        set: &str,
        carrying: bool,
    ) -> bool {
        let Type::TasksNamed(producer) = self.scope().live[running[0]].env[set].ty.clone() else {
            return false;
        };
        let Some(producer) = self.producer(&producer).cloned() else {
            return false;
        };
        let borrowed: Vec<usize> = (0..producer.params.len())
            .filter(|&position| matches!(producer.params[position].1, Type::Ref(_, _)))
            .collect();
        let home = self.scope().live[running[0]].env[set].home;
        let mut ctx = self.ctx(running);
        if !borrowed.is_empty() && home != self.here() {
            // The set outlives this iteration with what it holds: a shared
            // loan of a name that outlives the set, one loop in.
            let floor = self.floor();
            let one_loop = carrying && home + 1 == floor && floor == self.here();
            let shared = borrowed.iter().all(|&position| {
                matches!(
                    producer.params[position].1,
                    Type::Ref(BorrowMode::Shared, _)
                )
            });
            if !one_loop || !shared {
                return false;
            }
            ctx.lenders = Some(home);
        }
        let before = self.merged_env(running);
        let Some(arguments) = self.operands(&mut ctx, &producer) else {
            return false;
        };
        self.apply(running, &ctx);
        self.touch_set(set, home);
        let loans = Self::derived_loans(&before, &arguments, &borrowed);
        // The effects of a member count toward the control that spawns it
        // ([F3]).
        self.effects.extend(producer.uses.iter().cloned());
        self.bind_hidden(selector, &mut ctx);
        self.push(
            selector,
            Command::Spawn {
                control: producer.name.clone(),
                arguments,
                set: set.to_string(),
            },
        );
        let last = self.here();
        for &index in running {
            if let Some(slot) = self.scopes[last].live[index].env.get_mut(set) {
                if let Know::Count(range) = &mut slot.know {
                    *range = add(*range, Range::point(1));
                }
                for loan in &loans {
                    if !slot.loans.contains(loan) {
                        slot.loans.push(loan.clone());
                    }
                }
            }
        }
        if carrying && let Some(info) = &mut self.scopes[last].looping {
            info.carried
                .extend(loans.into_iter().map(|loan| (set.to_string(), loan)));
        }
        true
    }

    /// At the start of the body of a loop of an async control: a spawn into
    /// a set of a body around, as a pool of workers is filled one member an
    /// iteration. The loop renames the set ([I9]), so in the body and after
    /// the loop its count is known by its type alone. What the operands
    /// borrow, the set holds in the iterations after this one and after the
    /// loop ([TK3]). Where a set of the body around has a producer that
    /// borrows, one such set is chosen, as `prepared` says there is.
    pub(super) fn spawn_in_loop(&mut self, prepared: bool) {
        let running = self.running(&Selector::Top);
        let floor = self.floor();
        let mut sets: Vec<String> = self
            .sets_on(&running, false)
            .into_iter()
            .filter(|set| {
                let slot = &self.scope().live[running[0]].env[set];
                slot.mutable && slot.home < floor
            })
            .collect();
        if prepared {
            let lending: Vec<String> = sets
                .iter()
                .filter(|set| {
                    let slot = &self.scope().live[running[0]].env[*set];
                    let Type::TasksNamed(producer) = &slot.ty else {
                        return false;
                    };
                    slot.home + 1 == floor
                        && self.producer(producer).is_some_and(|sig| {
                            sig.params
                                .iter()
                                .any(|(_, ty)| matches!(ty, Type::Ref(_, _)))
                        })
                })
                .cloned()
                .collect();
            if !lending.is_empty() {
                sets = lending;
            }
        }
        if sets.is_empty() {
            return;
        }
        let set = self.rng.pick(&sets).clone();
        self.spawn_into(&Selector::Top, &running, &set, true);
    }

    /// Before a loop of an async control: for each set of this body whose
    /// producer borrows only shared, a value of each type it borrows bound
    /// to a name of this body. A spawn at the start of the loop body may lend
    /// that name, which outlives the set ([TK3]); a value bound to a name of
    /// its own in the loop body would end with the iteration. Nothing is
    /// drawn where no set of this body has such a producer. Whether there
    /// is one.
    pub(super) fn prepare_lenders(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let here = self.here();
        let mut wanted: Vec<Type> = Vec::new();
        for set in self.sets_on(running, false) {
            let slot = &self.scope().live[running[0]].env[&set];
            if slot.home != here || !slot.mutable {
                continue;
            }
            let Type::TasksNamed(producer) = &slot.ty else {
                continue;
            };
            let Some(sig) = self.producer(producer) else {
                continue;
            };
            let borrowed: Vec<&Type> = sig
                .params
                .iter()
                .filter_map(|(_, ty)| match ty {
                    Type::Ref(_, _) => Some(ty),
                    _ => None,
                })
                .collect();
            if borrowed.is_empty()
                || borrowed
                    .iter()
                    .any(|ty| matches!(ty, Type::Ref(BorrowMode::Exclusive, _)))
            {
                continue;
            }
            for ty in borrowed {
                if let Type::Ref(_, inner) = ty
                    && !wanted.contains(inner)
                {
                    wanted.push((**inner).clone());
                }
            }
        }
        let prepared = !wanted.is_empty();
        for ty in wanted {
            self.bind_data(selector, running, ty);
        }
        prepared
    }

    /// The arms of `await next` on a set of `producer`: its alternatives
    /// with fresh payload names, and `empty` ([TK1]).
    fn next_arms(&mut self, producer: &Sig) -> Vec<Arm> {
        let mut arms: Vec<Arm> = producer
            .alts
            .iter()
            .map(|alternative| Arm {
                alternative: alternative.name.clone(),
                names: alternative.fields.iter().map(|_| self.fresh("v")).collect(),
            })
            .collect();
        arms.push(Arm {
            alternative: "empty".to_string(),
            names: Vec::new(),
        });
        arms
    }

    /// Makes `running` fit for an `await` of the owner of the sets they
    /// hold: what [TK4] forbids there is ended, and where a member may
    /// fault, what [F2] asks before a fault ([TK5]). The histories that run
    /// the `await` afterwards, or `None` where it cannot be written.
    pub(super) fn wait(&mut self, selector: &Selector) -> Option<Vec<usize>> {
        self.discharge(selector, &Due::Stop);
        let running = self.running(selector);
        if running.is_empty() || !self.member_faults(&running) {
            return Some(running);
        }
        let ctx = self.ctx(&running);
        if !self.expose(selector, &running, &ctx, false) {
            return None;
        }
        Some(self.running(selector))
    }

    /// `d : Δ await next(u) ▸ a {x̄} │ … │ empty {}` ([E-Next]). On a
    /// history whose set has a member, an alternative of the producer with
    /// one member fewer and the condition of the alternative over its
    /// payload ([TK6]); on one whose set may have none, `empty`, which moves
    /// the set ([TK2]).
    fn next(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let sets = self.sets_on(running, true);
        if sets.is_empty() || !self.stoppable(running) {
            return false;
        }
        let set = self.rng.pick(&sets).clone();
        let Some(running) = self.wait(selector) else {
            return false;
        };
        if running.is_empty() {
            return true;
        }
        self.next_on(selector, &running, &set);
        true
    }

    /// The decision of [`Generator::next`] on `set`, written for `running`.
    fn next_on(&mut self, selector: &Selector, running: &[usize], set: &str) {
        let Type::TasksNamed(producer) = self.scope().live[running[0]].env[set].ty.clone() else {
            return;
        };
        let Some(producer) = self.producer(&producer).cloned() else {
            return;
        };
        let home = self.scope().live[running[0]].env[set].home;
        self.touch_set(set, home);
        let site = self.fresh("d");
        let arms = self.next_arms(&producer);
        self.push(
            selector,
            Command::Decide {
                site: site.clone(),
                mode: CallMode::AwaitNext,
                operation: set.to_string(),
                arguments: Vec::new(),
                arms: arms.clone(),
            },
        );
        let mut outcomes = Vec::new();
        for &index in running {
            let count = self.count_of(index, set);
            let env = self.scope().live[index].env.clone();
            // A payload name of borrow type holds every loan of the set
            // ([TK3]): any member may be the one that delivers.
            let held = env
                .get(set)
                .map(|slot| slot.loans.clone())
                .unwrap_or_default();
            let mut per = Vec::new();
            for (alternative, arm) in producer.alts.iter().zip(&arms) {
                if count.hi < 1 {
                    per.push(None);
                    continue;
                }
                let mut env = env.clone();
                if let Some(slot) = env.get_mut(set) {
                    let fewer = add(count, Range::point(-1));
                    slot.know = Know::Count(Range::new(fewer.lo.max(0), fewer.hi));
                }
                let mut possible = true;
                for (field, bound) in alternative.fields.iter().zip(&arm.names) {
                    // The condition holds over fresh names for the
                    // parameters of the producer ([TK6]).
                    let Some(know) = self.payload_know(field, &|_| Range::ALL) else {
                        possible = false;
                        break;
                    };
                    let mut slot = self.slot(&field.ty, false, know);
                    if matches!(field.ty, Type::Ref(_, _)) {
                        slot.loans = held.clone();
                    }
                    env.insert(bound.clone(), slot);
                }
                per.push(possible.then_some(env));
            }
            if count.lo > 0 {
                per.push(None);
            } else {
                let mut env = env;
                if let Some(slot) = env.get_mut(set) {
                    slot.gone = true;
                    slot.know = Know::Count(Range::point(0));
                }
                per.push(Some(env));
            }
            outcomes.push(per);
        }
        let alternatives: Vec<String> = arms.iter().map(|arm| arm.alternative.clone()).collect();
        let alternatives: Vec<&str> = alternatives.iter().map(String::as_str).collect();
        self.split(selector, running, &site, &alternatives, outcomes);
    }

    /// Drains `set` on the histories of `selector` that hold it: a loop
    /// that awaits the next member until the set is `empty`, which moves
    /// it ([TK2]). With a known count of no member or one, now and then
    /// that many decisions instead, the last of which can only be `empty`
    /// ([TK6]). This is how [`Generator::discharge`] ends a set. False, with
    /// no `await` written, where none can be written here.
    pub(super) fn drain_set(&mut self, selector: &Selector, running: &[usize], set: &str) -> bool {
        let _ = running;
        let Some(running) = self.wait(selector) else {
            return false;
        };
        if running.is_empty() {
            return true;
        }
        let exact: Option<i128> = {
            let first = self.count_of(running[0], set);
            let same = running
                .iter()
                .all(|&index| self.count_of(index, set) == first);
            (same && first.lo == first.hi && first.hi <= 1).then_some(first.hi)
        };
        if let Some(count) = exact
            && self.rng.chance(1, 2)
        {
            for _ in 0..=count {
                let running = self.running(selector);
                let holders: Vec<usize> = running
                    .iter()
                    .copied()
                    .filter(|&index| {
                        self.scope().live[index]
                            .env
                            .get(set)
                            .is_some_and(|slot| !slot.gone)
                    })
                    .collect();
                if holders.is_empty() {
                    return true;
                }
                let (under, picked) = self.selector_of(selector, &running, &holders);
                self.next_on(&under, &picked, set);
            }
            return true;
        }
        let Type::TasksNamed(producer) = self.scope().live[running[0]].env[set].ty.clone() else {
            return false;
        };
        let Some(producer) = self.producer(&producer).cloned() else {
            return false;
        };
        let home = self.scope().live[running[0]].env[set].home;
        self.touch_set(set, home);
        let site = self.fresh("s");
        let loop_name = self.fresh("l");
        let decision = self.fresh("d");
        let arms = self.next_arms(&producer);
        let body = vec![
            stmt(
                Selector::Top,
                Command::Decide {
                    site: decision.clone(),
                    mode: CallMode::AwaitNext,
                    operation: set.to_string(),
                    arguments: Vec::new(),
                    arms,
                },
            ),
            stmt(
                Selector::Atom(decision, "empty".to_string()),
                Command::Leave {
                    alternative: "drained".to_string(),
                    payload: Vec::new(),
                },
            ),
            stmt(
                Selector::Top,
                Command::Again {
                    name: loop_name.clone(),
                    arguments: Vec::new(),
                },
            ),
        ];
        self.push(
            selector,
            Command::Loop {
                site: site.clone(),
                name: loop_name,
                parameters: Vec::new(),
                invariant: None,
                body,
                arms: vec![Arm {
                    alternative: "drained".to_string(),
                    names: Vec::new(),
                }],
            },
        );
        let site_index = self.scope().sites.len();
        self.scope_mut().sites.push(SiteInfo {
            name: site,
            alternatives: vec!["drained".to_string()],
        });
        let mut children = Vec::new();
        for &index in &running {
            let mut path = self.scope().live[index].clone();
            if let Some(slot) = path.env.get_mut(set) {
                slot.gone = true;
                slot.know = Know::Count(Range::point(0));
            }
            path.atoms.push((site_index, 0));
            children.push(path);
        }
        self.replace(&running, children);
        true
    }

    /// `v : usize := count(u)` ([TK1], [TK6]), with the interval of the
    /// count on each history.
    fn count_op(&mut self, selector: &Selector, running: &[usize], sets: &[String]) -> bool {
        let set = self.rng.pick(sets).clone();
        let bound = self.fresh("v");
        self.push(
            selector,
            Command::Bind {
                mutable: false,
                name: bound.clone(),
                ty: Some(Type::Int(IntType::Usize)),
                value: Expr::Count(set.clone()),
            },
        );
        let last = self.here();
        for &index in running {
            let count = self.count_of(index, &set);
            let slot = self.slot(
                &Type::Int(IntType::Usize),
                false,
                Know::Int(Val::value(IntType::Usize, count)),
            );
            self.scopes[last].live[index]
                .env
                .insert(bound.clone(), slot);
        }
        true
    }
}
