//! Promises in generated programs (`vn2 fuzz --slice 5`): the types
//! `promise⟨τ⟩` and `future⟨τ⟩`, `promise⟨τ⟩()`, `give`, `abandon` and
//! `await take` ([E-Promise], [E-Give], [E-Abandon], [E-Take], [E-Rest]).
//!
//! They are written in some programs of slice 5 only: `Generator.promised`
//! says which, and that choice and every choice of a step come from a
//! random source of its own, `Generator.promises`. A program without them
//! draws nothing from it, so it is the program it was before they were
//! written.
//!
//! A step is an **episode**, as for cells (`cells.rs`): statements written
//! together, whose links, ends and sets are names that the environment of
//! the generator never holds. Each promise that an episode makes is given
//! or abandoned in it, or passed to a member that gives or abandons it
//! ([TK8], [O5]); each set that it binds is drained in it ([TK2]); and a
//! future is left to the end of its scope or passed on, where it leaves
//! its link ([E-Take]). What an episode gives the statements that follow
//! is at most one plain name, bound on every arm of its last decision, of
//! which the generator knows what its type says and no more: nothing is
//! known of what `give` selects or of what `take` gives ([TK8]). The values
//! given are literals that every integer type has and names of the body,
//! and what a member computes it computes by `+%`, so no run of an episode
//! is stuck.
//!
//! A program with promises declares four controls (`Promised::declarations`)
//! of one integer type, after every other declaration: a member that is
//! given a promise and gives, one that is given a future and takes, one
//! that takes from one link and gives to another, and a control that is
//! given a future and lets it go. No execution starts at one of them: each
//! holds an end of a link in its signature ([W17]).
//!
//! An episode that awaits is written in the body of an async control only,
//! where an `await` can be ([TK4]): the names that may not be held where a
//! task waits are ended first, as before any `await`. One that does not
//! await is written anywhere. Now and then an episode in an async control
//! takes before anyone can give, and a run that reaches it comes to rest
//! and ends `deadlocked` ([E-Rest]), unless the host cancels the root,
//! which wakes the task with `cancelled`.

use super::data::Due;
use super::{
    Alternative, Arm, CallMode, Command, Control, Declaration, Env, Expr, Generator, IntType,
    Parameter, Selector, Statement, Type, and_selector, bin, int, name, parameter, stmt,
};
use crate::syntax::Binary;

/// The links of one program hold values of one integer type.
#[derive(Clone, Copy)]
pub(super) struct Promised {
    scalar: IntType,
}

/// A member that is given a promise and gives.
pub(super) const GIVER: &str = "give_promised";
/// A member that is given a future and takes.
pub(super) const TAKER: &str = "take_promised";
/// A member that takes from one link and gives one more to another.
pub(super) const RELAY: &str = "relay_promised";
/// A control that is given a future and lets it go, so that its link is
/// `gone` when the call is done ([E-Take]).
pub(super) const FORGET: &str = "forget_promised";

/// The greatest literal given: a value of every integer type.
const MOST: u64 = 100;

pub(super) fn promise_of(ty: &Type) -> Type {
    Type::Promise(Box::new(ty.clone()))
}

pub(super) fn future_of(ty: &Type) -> Type {
    Type::Future(Box::new(ty.clone()))
}

pub(super) fn atom(site: &str, alternative: &str) -> Selector {
    Selector::Atom(site.to_string(), alternative.to_string())
}

pub(super) fn not(selector: Selector) -> Selector {
    Selector::Not(Box::new(selector))
}

pub(super) fn arm(alternative: &str, names: &[&str]) -> Arm {
    Arm {
        alternative: alternative.to_string(),
        names: names.iter().map(|bound| (*bound).to_string()).collect(),
    }
}

pub(super) fn decide(
    site: &str,
    mode: CallMode,
    operation: &str,
    arguments: Vec<Expr>,
    arms: Vec<Arm>,
) -> Command {
    Command::Decide {
        site: site.to_string(),
        mode,
        operation: operation.to_string(),
        arguments,
        arms,
    }
}

/// `d : Δ promise⟨τ⟩() ▸ made {g, f}`, with `~f` where the future is lent
/// to `take`.
pub(super) fn make(site: &str, ty: &Type, giver: &str, future: &str, mutable: bool) -> Command {
    let future = if mutable {
        format!("~{future}")
    } else {
        future.to_string()
    };
    decide(
        site,
        CallMode::Sync,
        &format!("promise⟨{ty}⟩"),
        Vec::new(),
        vec![arm("made", &[giver, &future])],
    )
}

/// `d : Δ give(g, e) ▸ given {} │ gone {b}`.
pub(super) fn give(site: &str, giver: &str, value: Expr, back: &str) -> Command {
    decide(
        site,
        CallMode::Sync,
        "give",
        vec![name(giver), value],
        vec![arm("given", &[]), arm("gone", &[back])],
    )
}

/// `d : Δ abandon(g) ▸ done {}`.
pub(super) fn abandon(site: &str, giver: &str) -> Command {
    decide(
        site,
        CallMode::Sync,
        "abandon",
        vec![name(giver)],
        vec![arm("done", &[])],
    )
}

/// `t : Δ await take(&~f) ▸ given {v} │ abandoned {} │ cancelled {}`.
fn take(site: &str, future: &str, value: &str) -> Command {
    decide(
        site,
        CallMode::Await,
        "take",
        vec![Expr::Borrow(
            crate::typed::BorrowMode::Exclusive,
            Box::new(name(future)),
        )],
        vec![
            arm("given", &[value]),
            arm("abandoned", &[]),
            arm("cancelled", &[]),
        ],
    )
}

pub(super) fn bind(mutable: bool, bound: &str, ty: &Type, value: Expr) -> Command {
    Command::Bind {
        mutable,
        name: bound.to_string(),
        ty: Some(ty.clone()),
        value,
    }
}

pub(super) fn exit(alternative: &str, payload: Vec<Expr>) -> Command {
    Command::Exit {
        alternative: alternative.to_string(),
        payload,
    }
}

pub(super) fn helper(
    called: &str,
    is_async: bool,
    parameters: Vec<Parameter>,
    contract: Vec<(&str, Vec<Parameter>)>,
    body: Vec<Statement>,
) -> Declaration {
    Declaration::Control(Control {
        name: called.to_string(),
        public: false,
        external: false,
        is_async,
        contingent: !is_async,
        faults: false,
        uses: vec![],
        line: 1,
        parameters,
        precondition: None,
        contract: contract
            .into_iter()
            .map(|(alternative, fields)| Alternative {
                name: alternative.to_string(),
                fields,
                condition: None,
            })
            .collect(),
        body,
    })
}

/// The statements of a task that takes from the future `f`, a parameter,
/// through a mutable name of its own: `~mine := f` and the `take`.
fn taking(ty: &Type) -> Vec<Statement> {
    vec![
        stmt(Selector::Top, bind(true, "mine", &future_of(ty), name("f"))),
        stmt(Selector::Top, take("t", "mine", "v")),
    ]
}

impl Promised {
    fn scalar(self) -> Type {
        Type::Int(self.scalar)
    }

    /// The four controls that episodes spawn and call.
    fn declarations(self) -> Vec<Declaration> {
        let scalar = self.scalar();
        let top = |command| stmt(Selector::Top, command);
        let value = |field: &str| parameter(field, &scalar);
        let mut taker = taking(&scalar);
        taker.extend([
            stmt(atom("t", "given"), exit("got", vec![name("v")])),
            stmt(atom("t", "abandoned"), exit("none", Vec::new())),
            stmt(atom("t", "cancelled"), exit("stopped", Vec::new())),
        ]);
        let mut relay = taking(&scalar);
        relay.extend([
            stmt(
                atom("t", "given"),
                give("d", "g", bin(Binary::WrapAdd, name("v"), int(1)), "back"),
            ),
            stmt(not(atom("t", "given")), abandon("a", "g")),
            stmt(atom("t", "given"), exit("passed", vec![name("v")])),
            stmt(atom("t", "abandoned"), exit("none", Vec::new())),
            stmt(atom("t", "cancelled"), exit("stopped", Vec::new())),
        ]);
        vec![
            // A member is given a promise and gives what it is given.
            helper(
                GIVER,
                true,
                vec![
                    parameter("g", &promise_of(&scalar)),
                    parameter("x", &scalar),
                ],
                vec![("gave", Vec::new()), ("back", vec![value("v")])],
                vec![
                    top(give("d", "g", name("x"), "v")),
                    stmt(atom("d", "given"), exit("gave", Vec::new())),
                    stmt(atom("d", "gone"), exit("back", vec![name("v")])),
                ],
            ),
            // A member is given a future and takes.
            helper(
                TAKER,
                true,
                vec![parameter("f", &future_of(&scalar))],
                vec![
                    ("got", vec![value("v")]),
                    ("none", Vec::new()),
                    ("stopped", Vec::new()),
                ],
                taker,
            ),
            // A member takes from one link and gives one more to another.
            helper(
                RELAY,
                true,
                vec![
                    parameter("f", &future_of(&scalar)),
                    parameter("g", &promise_of(&scalar)),
                ],
                vec![
                    ("passed", vec![value("v")]),
                    ("none", Vec::new()),
                    ("stopped", Vec::new()),
                ],
                relay,
            ),
            // A future given to a control is destroyed at its end, and
            // leaves its link ([E-Take]).
            helper(
                FORGET,
                false,
                vec![parameter("f", &future_of(&scalar))],
                vec![("done", Vec::new())],
                vec![top(exit("done", Vec::new()))],
            ),
        ]
    }
}

/// How an episode that awaits goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Awaiting {
    /// The task gives or abandons, and takes, perhaps twice.
    Alone,
    /// A member is given the promise and gives; the task takes.
    MemberGives,
    /// A member is given the future and takes; the task gives or abandons.
    MemberTakes,
    /// A member takes what the task gives and gives one more back.
    Relay,
    /// The task takes before anyone can give: the run comes to rest.
    Rests,
}

impl Generator<'_> {
    /// Makes the program one with promises, and gives its declarations.
    pub(super) fn choose_promised(&mut self) -> Vec<Declaration> {
        let promised = Promised {
            scalar: *self.promises.pick(&self.palette),
        };
        self.promised = Some(promised);
        promised.declarations()
    }

    /// A value of the integer type `ty` that no evaluation is stuck on: a
    /// literal that every integer type has, or a name of the body that
    /// holds one and is not lent.
    fn promised_value(&mut self, env: &Env, ty: IntType) -> Expr {
        let wanted = Type::Int(ty);
        let names: Vec<&String> = env
            .iter()
            .filter(|(_, slot)| slot.ty == wanted && !slot.gone && slot.lent.is_none())
            .map(|(held, _)| held)
            .collect();
        if !names.is_empty() && self.promises.chance(1, 2) {
            name(self.promises.pick(&names))
        } else {
            int(i128::from(self.promises.below(MOST + 1)))
        }
    }

    fn promised_literal(&mut self) -> Expr {
        int(i128::from(self.promises.below(MOST + 1)))
    }

    /// The name `bound` holds a value of `ty` that a link carried: what the
    /// type says of it is all that is known.
    pub(super) fn read_from_a_link(&mut self, running: &[usize], bound: &str, ty: &Type) {
        let slot = self.slot(ty, false, self.types.top(ty));
        self.bind_name(running, bound, &slot);
    }

    /// An episode. Where an `await` can be written, three in four await.
    pub(super) fn promise_step(
        &mut self,
        promised: Promised,
        selector: &Selector,
        running: &[usize],
    ) {
        // `stoppable` is false in a contingency and in the work of a named
        // boundary, where no `await` can be.
        let awaits = self.asynchronous && self.stoppable(running) && self.promises.chance(3, 4);
        if !awaits {
            let env = self.running_env(running);
            self.promise_alone(promised, &env, selector, running);
            return;
        }
        // [TK4]: what may not be held where the task waits is ended first.
        self.discharge(selector, &Due::Stop);
        let running = self.running(selector);
        if running.is_empty() {
            return;
        }
        let env = self.running_env(&running);
        let how = match self.promises.below(8) {
            0 | 1 => Awaiting::Alone,
            2 | 3 => Awaiting::MemberGives,
            4 | 5 => Awaiting::MemberTakes,
            6 => Awaiting::Relay,
            _ => Awaiting::Rests,
        };
        self.promise_awaited(promised, how, &env, selector, &running);
    }

    /// An episode that does not await: a promise made, and given or
    /// abandoned, with its future alive or let go before.
    fn promise_alone(
        &mut self,
        promised: Promised,
        env: &Env,
        selector: &Selector,
        running: &[usize],
    ) {
        let scalar = promised.scalar();
        let (made, giver, future) = (self.fresh("d"), self.fresh("v"), self.fresh("v"));
        self.push(selector, make(&made, &scalar, &giver, &future, false));
        // Half of the time the future goes first, and the link with it.
        if self.promises.chance(1, 2) {
            let site = self.fresh("d");
            self.push(
                selector,
                decide(
                    &site,
                    CallMode::Sync,
                    FORGET,
                    vec![name(&future)],
                    vec![arm("done", &[])],
                ),
            );
        }
        if self.promises.chance(1, 4) {
            let site = self.fresh("d");
            self.push(selector, abandon(&site, &giver));
            return;
        }
        let site = self.fresh("d");
        let back = self.fresh("v");
        let value = self.promised_value(env, promised.scalar);
        self.push(selector, give(&site, &giver, value, &back));
        let out = self.fresh("v");
        let given = self.promised_literal();
        self.push(
            &and_selector(selector, atom(&site, "given")),
            bind(false, &out, &scalar, given),
        );
        self.push(
            &and_selector(selector, atom(&site, "gone")),
            bind(false, &out, &scalar, name(&back)),
        );
        self.read_from_a_link(running, &out, &scalar);
    }

    /// The arms of `take` at `site`, which gave `value` on `given`, made one
    /// name: `value` where it was given, a literal on each other arm.
    fn taken_once(
        &mut self,
        selector: &Selector,
        running: &[usize],
        site: &str,
        value: &str,
        ty: &Type,
    ) {
        let out = self.fresh("v");
        self.push(
            &and_selector(selector, atom(site, "given")),
            bind(false, &out, ty, name(value)),
        );
        for other in ["abandoned", "cancelled"] {
            let literal = self.promised_literal();
            self.push(
                &and_selector(selector, atom(site, other)),
                bind(false, &out, ty, literal),
            );
        }
        self.read_from_a_link(running, &out, ty);
    }

    /// `~u : tasks⟨p⟩ := tasks⟨p⟩()` and `spawn p(ō) into u`.
    fn promise_set(&mut self, selector: &Selector, producer: &str, arguments: Vec<Expr>) -> String {
        let set = self.fresh("u");
        let ty = Type::TasksNamed(producer.to_string());
        self.push(
            selector,
            bind(true, &set, &ty, Expr::TasksEmpty(producer.to_string())),
        );
        self.push(
            selector,
            Command::Spawn {
                control: producer.to_string(),
                arguments,
                set: set.clone(),
            },
        );
        set
    }

    /// Drains the set `u` of one member, whose alternatives have payloads
    /// of the sizes `alternatives` gives: two `await next(u)`, the first of
    /// which finds the member and the second `empty`, where `⊥` stands on
    /// the other arm of each ([E-Next], [TK2], [TK6]). The site of the
    /// first and its arms.
    pub(super) fn drain_one(
        &mut self,
        selector: &Selector,
        set: &str,
        alternatives: &[(&str, usize)],
    ) -> (String, Vec<Arm>) {
        let next = |generator: &mut Self| {
            let site = generator.fresh("d");
            let mut arms: Vec<Arm> = alternatives
                .iter()
                .map(|(alternative, size)| Arm {
                    alternative: (*alternative).to_string(),
                    names: (0..*size).map(|_| generator.fresh("v")).collect(),
                })
                .collect();
            arms.push(arm("empty", &[]));
            (site, arms)
        };
        let (first, arms) = next(self);
        self.push(
            selector,
            decide(&first, CallMode::AwaitNext, set, Vec::new(), arms.clone()),
        );
        self.push(
            &and_selector(selector, atom(&first, "empty")),
            Command::Impossible,
        );
        let (second, later) = next(self);
        let found = and_selector(selector, not(atom(&first, "empty")));
        self.push(
            &found,
            decide(&second, CallMode::AwaitNext, set, Vec::new(), later),
        );
        self.push(
            &and_selector(&found, not(atom(&second, "empty"))),
            Command::Impossible,
        );
        (first, arms)
    }

    /// An episode that awaits.
    fn promise_awaited(
        &mut self,
        promised: Promised,
        how: Awaiting,
        env: &Env,
        selector: &Selector,
        running: &[usize],
    ) {
        let scalar = promised.scalar();
        let (made, giver, future) = (self.fresh("d"), self.fresh("v"), self.fresh("v"));
        match how {
            Awaiting::Alone => {
                self.push(selector, make(&made, &scalar, &giver, &future, true));
                let site = self.fresh("d");
                if self.promises.chance(3, 4) {
                    let back = self.fresh("v");
                    let value = self.promised_value(env, promised.scalar);
                    self.push(selector, give(&site, &giver, value, &back));
                } else {
                    self.push(selector, abandon(&site, &giver));
                }
                // A second `take` finds nothing more ([E-Take]).
                if self.promises.chance(1, 3) {
                    let (first, value) = (self.fresh("d"), self.fresh("v"));
                    self.push(selector, take(&first, &future, &value));
                }
                let (site, value) = (self.fresh("d"), self.fresh("v"));
                self.push(selector, take(&site, &future, &value));
                self.taken_once(selector, running, &site, &value, &scalar);
            }
            Awaiting::MemberGives => {
                self.push(selector, make(&made, &scalar, &giver, &future, true));
                let value = self.promised_value(env, promised.scalar);
                let set = self.promise_set(selector, GIVER, vec![name(&giver), value]);
                let (site, value) = (self.fresh("d"), self.fresh("v"));
                self.push(selector, take(&site, &future, &value));
                self.drain_one(selector, &set, &[("gave", 0), ("back", 1)]);
                self.taken_once(selector, running, &site, &value, &scalar);
            }
            Awaiting::MemberTakes => {
                self.push(selector, make(&made, &scalar, &giver, &future, false));
                let set = self.promise_set(selector, TAKER, vec![name(&future)]);
                let site = self.fresh("d");
                if self.promises.chance(3, 4) {
                    let back = self.fresh("v");
                    let value = self.promised_value(env, promised.scalar);
                    self.push(selector, give(&site, &giver, value, &back));
                } else {
                    self.push(selector, abandon(&site, &giver));
                }
                let (first, arms) =
                    self.drain_one(selector, &set, &[("got", 1), ("none", 0), ("stopped", 0)]);
                self.delivered(selector, running, &first, &arms, &scalar);
            }
            Awaiting::Relay => {
                self.push(selector, make(&made, &scalar, &giver, &future, false));
                let (back_made, back_giver, back_future) =
                    (self.fresh("d"), self.fresh("v"), self.fresh("v"));
                self.push(
                    selector,
                    make(&back_made, &scalar, &back_giver, &back_future, true),
                );
                let set = self.promise_set(selector, RELAY, vec![name(&future), name(&back_giver)]);
                let site = self.fresh("d");
                if self.promises.chance(3, 4) {
                    let back = self.fresh("v");
                    let value = self.promised_value(env, promised.scalar);
                    self.push(selector, give(&site, &giver, value, &back));
                } else {
                    self.push(selector, abandon(&site, &giver));
                }
                let (site, value) = (self.fresh("d"), self.fresh("v"));
                self.push(selector, take(&site, &back_future, &value));
                self.drain_one(
                    selector,
                    &set,
                    &[("passed", 1), ("none", 0), ("stopped", 0)],
                );
                self.taken_once(selector, running, &site, &value, &scalar);
            }
            Awaiting::Rests => {
                self.push(selector, make(&made, &scalar, &giver, &future, true));
                let (site, value) = (self.fresh("d"), self.fresh("v"));
                self.push(selector, take(&site, &future, &value));
                let given = self.fresh("d");
                let back = self.fresh("v");
                let later = self.promised_value(env, promised.scalar);
                self.push(selector, give(&given, &giver, later, &back));
                self.taken_once(selector, running, &site, &value, &scalar);
            }
        }
    }

    /// The arms of the first `next` at `site` of a set of one member made
    /// one name: what the member gave where its first alternative has a
    /// payload, a literal on each other; `empty` is `⊥` there.
    fn delivered(
        &mut self,
        selector: &Selector,
        running: &[usize],
        site: &str,
        arms: &[Arm],
        ty: &Type,
    ) {
        let out = self.fresh("v");
        for delivered in arms.iter().filter(|arm| arm.alternative != "empty") {
            let value = match delivered.names.first() {
                Some(payload) => name(payload),
                None => self.promised_literal(),
            };
            self.push(
                &and_selector(selector, atom(site, &delivered.alternative)),
                bind(false, &out, ty, value),
            );
        }
        self.read_from_a_link(running, &out, ty);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Know, Path, Scope, data_generator, value_range};
    use super::*;
    use crate::syntax::Program;
    use crate::{check, rng::Rng, script};
    use std::collections::{BTreeMap, BTreeSet};

    /// What a name holds while the statements of an episode are followed
    /// by hand: a number, an end of the link with an index into
    /// `Followed.links`, or a set of members.
    #[derive(Clone, Debug)]
    enum Held {
        Int(i128),
        Promise(usize),
        Future(usize),
        Set(Vec<Member>),
    }

    /// A link ([E-Promise]); `None` in `Followed.links` is one that is no
    /// more.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Link {
        Open,
        Full(i128),
        Spent,
        Gone,
    }

    /// A member of a set: the control it runs, what it was given, and the
    /// alternative it ended with and its payload, once it is done.
    #[derive(Clone, Debug)]
    struct Member {
        control: String,
        given: Vec<Held>,
        done: Option<(&'static str, Option<i128>)>,
    }

    /// Why following stopped short of the end of the episode.
    #[derive(Debug)]
    struct Rest;

    struct Followed {
        ty: IntType,
        names: BTreeMap<String, Held>,
        links: Vec<Option<Link>>,
        /// The alternative that each site selected.
        sites: BTreeMap<String, String>,
        /// The payload of the arm that each site selected.
        payloads: BTreeMap<String, Vec<Held>>,
        /// Whether the host has asked the root to stop.
        cancelled: bool,
        /// The forms that the statements followed had.
        seen: BTreeSet<&'static str>,
    }

    /// What the arithmetic of `ty` keeps of `value` ([E-Arith], `+%`).
    fn wrapped(ty: IntType, value: i128) -> i128 {
        let range = value_range(ty);
        range.lo + (value - range.lo).rem_euclid(range.hi - range.lo + 1)
    }

    impl Followed {
        fn int(&self, expr: &Expr) -> i128 {
            match expr {
                Expr::Integer(value) => value.to_i128().unwrap(),
                Expr::Name(held) => match &self.names[held] {
                    Held::Int(value) => *value,
                    other => panic!("`{held}` is {other:?}, no number"),
                },
                other => panic!("no episode gives the expression {other}"),
            }
        }

        fn link_of(&self, held: &str) -> usize {
            match &self.names[held] {
                Held::Promise(link) | Held::Future(link) => *link,
                other => panic!("`{held}` is {other:?}, no end of a link"),
            }
        }

        fn link(&self, link: usize) -> Link {
            self.links[link].expect("a link that is still there")
        }

        /// `give` on the link ([E-Give]): `given` where it is open, `gone`
        /// where its future is no more.
        fn give(&mut self, link: usize, value: i128) -> &'static str {
            match self.link(link) {
                Link::Open => {
                    self.links[link] = Some(Link::Full(value));
                    "given"
                }
                Link::Gone => {
                    self.links[link] = None;
                    "gone"
                }
                other => panic!("a promise given twice: {other:?}"),
            }
        }

        /// `abandon` on the link ([E-Abandon]).
        fn abandon(&mut self, link: usize) {
            match self.link(link) {
                Link::Open => self.links[link] = Some(Link::Spent),
                Link::Gone => self.links[link] = None,
                other => panic!("a promise abandoned once given: {other:?}"),
            }
        }

        /// A future destroyed leaves its link ([E-Take]).
        fn leave(&mut self, link: usize) {
            self.links[link] = match self.link(link) {
                Link::Open => Some(Link::Gone),
                _ => None,
            };
        }

        /// `take` on the link, where it is not open or the task is
        /// cancelled ([E-Take]): the arm and what it gives.
        fn taken(&mut self, link: usize, cancelled: bool) -> Option<(&'static str, Option<i128>)> {
            match self.link(link) {
                Link::Full(value) => {
                    self.links[link] = Some(Link::Spent);
                    Some(("given", Some(value)))
                }
                Link::Spent => Some(("abandoned", None)),
                Link::Open if cancelled => Some(("cancelled", None)),
                Link::Open => None,
                Link::Gone => panic!("a take on a link whose future is no more"),
            }
        }

        /// Runs the members of every set, in the order of their spawns,
        /// until none can go on: each of the three helpers waits at most
        /// at its one `take`, and is done after it.
        fn run_members(&mut self) {
            let sets: Vec<String> = self
                .names
                .iter()
                .filter(|(_, held)| matches!(held, Held::Set(_)))
                .map(|(set, _)| set.clone())
                .collect();
            for set in sets {
                let Held::Set(mut members) = self.names[&set].clone() else {
                    unreachable!()
                };
                for member in members.iter_mut().filter(|member| member.done.is_none()) {
                    member.done = self.step(member);
                }
                self.names.insert(set, Held::Set(members));
            }
        }

        /// One member run as far as it goes: its end, or `None` where it
        /// waits for a link.
        fn step(&mut self, member: &Member) -> Option<(&'static str, Option<i128>)> {
            match (member.control.as_str(), member.given.as_slice()) {
                (GIVER, [Held::Promise(link), Held::Int(value)]) => {
                    Some(match self.give(*link, *value) {
                        "given" => ("gave", None),
                        _ => ("back", Some(*value)),
                    })
                }
                (TAKER, [Held::Future(link)]) => {
                    let (arm, value) = self.taken(*link, false)?;
                    self.leave(*link);
                    Some(match arm {
                        "given" => ("got", value),
                        _ => ("none", None),
                    })
                }
                (RELAY, [Held::Future(link), Held::Promise(onward)]) => {
                    let (arm, value) = self.taken(*link, false)?;
                    self.leave(*link);
                    Some(match (arm, value) {
                        ("given", Some(value)) => {
                            self.give(*onward, wrapped(self.ty, value + 1));
                            ("passed", Some(value))
                        }
                        _ => {
                            self.abandon(*onward);
                            ("none", None)
                        }
                    })
                }
                other => panic!("no member runs {other:?}"),
            }
        }

        fn holds(&self, selector: &Selector) -> bool {
            match selector {
                Selector::Top => true,
                Selector::Atom(site, alternative) => self.sites.get(site) == Some(alternative),
                Selector::Not(inner) => !self.holds(inner),
                Selector::And(left, right) => self.holds(left) && self.holds(right),
                Selector::Or(left, right) => self.holds(left) || self.holds(right),
            }
        }

        /// Binds the names of the arm `alternative` of `arms` to `payload`
        /// and records the choice of the site.
        fn select(&mut self, site: &str, arms: &[Arm], alternative: &str, payload: &[Held]) {
            let arm = arms
                .iter()
                .find(|arm| arm.alternative == alternative)
                .unwrap_or_else(|| panic!("no arm `{alternative}` at `{site}`"));
            assert_eq!(
                arm.names.len(),
                payload.len(),
                "the payload of `{alternative}`"
            );
            for (bound, value) in arm.names.iter().zip(payload) {
                self.names
                    .insert(bound.trim_start_matches('~').to_string(), value.clone());
            }
            self.sites.insert(site.to_string(), alternative.to_string());
            self.payloads.insert(site.to_string(), payload.to_vec());
        }

        fn follow(&mut self, statements: &[Statement]) -> Result<(), Rest> {
            for statement in statements {
                if !self.holds(&statement.selector) {
                    continue;
                }
                self.command(&statement.command)?;
            }
            Ok(())
        }

        fn command(&mut self, command: &Command) -> Result<(), Rest> {
            match command {
                Command::Bind {
                    name: bound,
                    value: Expr::TasksEmpty(_),
                    ..
                } => {
                    self.names.insert(bound.clone(), Held::Set(Vec::new()));
                }
                Command::Bind {
                    name: bound, value, ..
                } => {
                    let value = Held::Int(self.int(value));
                    self.names.insert(bound.clone(), value);
                }
                Command::Spawn {
                    control,
                    arguments,
                    set,
                } => {
                    self.seen.insert(match control.as_str() {
                        GIVER => "a member that gives",
                        TAKER => "a member that takes",
                        _ => "a member that relays",
                    });
                    let given = arguments
                        .iter()
                        .map(|argument| match argument {
                            Expr::Name(held) if !matches!(self.names[held], Held::Int(_)) => {
                                self.names[held].clone()
                            }
                            other => Held::Int(self.int(other)),
                        })
                        .collect();
                    let Some(Held::Set(members)) = self.names.get_mut(set) else {
                        panic!("a spawn into `{set}`, which is no set")
                    };
                    members.push(Member {
                        control: control.clone(),
                        given,
                        done: None,
                    });
                }
                Command::Decide {
                    site,
                    mode,
                    operation,
                    arguments,
                    arms,
                } => {
                    self.decide(site, *mode, operation, arguments, arms)?;
                }
                other => panic!("no episode writes {other:?}"),
            }
            Ok(())
        }

        fn decide(
            &mut self,
            site: &str,
            mode: CallMode,
            operation: &str,
            arguments: &[Expr],
            arms: &[Arm],
        ) -> Result<(), Rest> {
            match (mode, operation, arguments) {
                (CallMode::Sync, made, []) if made.starts_with("promise⟨") => {
                    self.seen.insert("promise⟨τ⟩()");
                    self.links.push(Some(Link::Open));
                    let link = self.links.len() - 1;
                    self.select(
                        site,
                        arms,
                        "made",
                        &[Held::Promise(link), Held::Future(link)],
                    );
                }
                (CallMode::Sync, "give", [Expr::Name(giver), value]) => {
                    let value = self.int(value);
                    let link = self.link_of(giver);
                    let arm = self.give(link, value);
                    self.seen.insert(if arm == "given" {
                        "give: given"
                    } else {
                        "give: gone"
                    });
                    let payload = if arm == "gone" {
                        vec![Held::Int(value)]
                    } else {
                        Vec::new()
                    };
                    self.select(site, arms, arm, &payload);
                }
                (CallMode::Sync, "abandon", [Expr::Name(giver)]) => {
                    self.seen.insert("abandon");
                    let link = self.link_of(giver);
                    self.abandon(link);
                    self.select(site, arms, "done", &[]);
                }
                (CallMode::Sync, FORGET, [Expr::Name(future)]) => {
                    self.seen.insert("a future let go");
                    let link = self.link_of(future);
                    self.leave(link);
                    self.select(site, arms, "done", &[]);
                }
                (CallMode::Await, "take", [Expr::Borrow(_, future)]) => {
                    let Expr::Name(future) = &**future else {
                        panic!("a take through {future}")
                    };
                    let link = self.link_of(future);
                    let taken = match self.taken(link, self.cancelled) {
                        Some(taken) => taken,
                        None => {
                            self.run_members();
                            match self.taken(link, self.cancelled) {
                                Some(taken) => taken,
                                None => {
                                    self.seen.insert("at rest");
                                    return Err(Rest);
                                }
                            }
                        }
                    };
                    let seen = match taken.0 {
                        "given" => "take: given",
                        "abandoned" => "take: abandoned",
                        _ => "take: cancelled",
                    };
                    if self.seen.contains("take: given") || self.seen.contains("take: abandoned") {
                        self.seen.insert("a second take");
                    }
                    self.seen.insert(seen);
                    let payload: Vec<Held> = taken.1.into_iter().map(Held::Int).collect();
                    self.select(site, arms, taken.0, &payload);
                }
                (CallMode::AwaitNext, set, []) => {
                    self.run_members();
                    let Some(Held::Set(members)) = self.names.get_mut(set) else {
                        panic!("a `next` of `{set}`, which is no set")
                    };
                    if members.is_empty() {
                        self.select(site, arms, "empty", &[]);
                        return Ok(());
                    }
                    let Some((alternative, value)) = members[0].done else {
                        self.seen.insert("at rest");
                        return Err(Rest);
                    };
                    members.remove(0);
                    self.seen.insert(match alternative {
                        "gave" => "next: gave",
                        "back" => "next: back",
                        "got" => "next: got",
                        "passed" => "next: passed",
                        _ => "next: none",
                    });
                    let payload: Vec<Held> = value.into_iter().map(Held::Int).collect();
                    self.select(site, arms, alternative, &payload);
                }
                other => panic!("no episode decides {other:?}"),
            }
            Ok(())
        }
    }

    /// Names in the environment of the generator that no episode may
    /// read: one whose value has moved, one that is lent, and one of
    /// another integer type than the links carry. The program binds none
    /// of them, so an episode that read one would not resolve, and the
    /// test asks of each source that it holds none of the three.
    const MOVED: &str = "moved_n";
    const LENT: &str = "lent_n";
    const OTHER: &str = "other_n";

    /// A generator at the start of the body of a control, async or not,
    /// with one parameter `n` of the type that the links carry, of which
    /// the type alone is known, and the three names that no episode may
    /// read.
    fn started(rng: &mut Rng, promised: Promised, asynchronous: bool) -> Generator<'_> {
        let mut generator = data_generator(rng, true, true, true);
        generator.promised = Some(promised);
        generator.asynchronous = asynchronous;
        generator.scopes.push(Scope {
            sites: Vec::new(),
            live: vec![Path {
                atoms: Vec::new(),
                env: Env::new(),
            }],
            statements: Vec::new(),
            looping: None,
            work: None,
            outer_atoms: Vec::new(),
        });
        let ty = promised.scalar();
        let slot = generator.slot(&ty, false, generator.types.top(&ty));
        generator.bind_name(&[0], "n", &slot);
        let mut moved = slot.clone();
        moved.gone = true;
        generator.bind_name(&[0], MOVED, &moved);
        let mut lent = slot.clone();
        lent.lent = Some(crate::typed::BorrowMode::Shared);
        generator.bind_name(&[0], LENT, &lent);
        let other = Type::Int(if promised.scalar == IntType::I64 {
            IntType::U8
        } else {
            IntType::I64
        });
        let slot = generator.slot(&other, false, generator.types.top(&other));
        generator.bind_name(&[0], OTHER, &slot);
        generator
    }

    /// The episode as a control `sample(n)` after the declarations of a
    /// program with promises, async where the episode awaits, which ends in
    /// `done` with the name that the episode gave the body, if any; for
    /// each input a run with what following the statements by hand gives,
    /// and one more with the root cancelled at its first turn. The forms
    /// followed are added to `seen`. The source and its count of runs.
    fn sampled(
        generator: &Generator<'_>,
        promised: Promised,
        asynchronous: bool,
        seen: &mut BTreeSet<&'static str>,
    ) -> (String, usize) {
        let scope = generator.scope();
        let [path] = scope.live.as_slice() else {
            panic!("an episode splits no history")
        };
        assert!(
            scope.sites.is_empty(),
            "an episode leaves no site to choose"
        );
        let given: Vec<(&String, &super::super::Slot)> = path
            .env
            .iter()
            .filter(|(held, _)| !["n", MOVED, LENT, OTHER].contains(&held.as_str()))
            .collect();
        let read = match given.as_slice() {
            [] => None,
            [(read, slot)] => {
                // Of what a link carried the type says all that is known.
                let (Know::Int(known), Type::Int(ty)) = (&slot.know, &slot.ty) else {
                    panic!("`{read}` is known as {:?}", slot.know)
                };
                let Know::Int(all) = generator.types.top(&Type::Int(*ty)) else {
                    unreachable!()
                };
                assert_eq!((known.flow.lo, known.flow.hi), (all.flow.lo, all.flow.hi));
                assert_eq!(known.constant, None);
                assert!(slot.loans.is_empty() && !slot.mutable);
                Some((*read).clone())
            }
            more => panic!("an episode gives the body one name, not {}", more.len()),
        };
        let statements = scope.statements.clone();
        let mut body = statements.clone();
        body.push(stmt(
            Selector::Top,
            exit("done", read.iter().map(|read| name(read)).collect()),
        ));
        let control = Control {
            name: "sample".to_string(),
            public: false,
            external: false,
            is_async: asynchronous,
            contingent: false,
            faults: false,
            parameters: vec![parameter("n", &promised.scalar())],
            precondition: None,
            contract: vec![Alternative {
                name: "done".to_string(),
                fields: read
                    .iter()
                    .map(|_| parameter("read", &promised.scalar()))
                    .collect(),
                condition: None,
            }],
            uses: Vec::new(),
            body,
            line: 1,
        };
        let mut declarations = promised.declarations();
        declarations.push(Declaration::Control(control));
        let mut source = Program { declarations }.print();
        for unread in [MOVED, LENT, OTHER] {
            assert!(!source.contains(unread), "`{unread}` is read:\n{source}");
        }
        let mut runs = 0;
        for (input, cancelled) in INPUTS
            .iter()
            .map(|input| (*input, false))
            .chain([(7, true)])
        {
            let mut run = Followed {
                ty: promised.scalar,
                names: BTreeMap::from([("n".to_string(), Held::Int(input))]),
                links: Vec::new(),
                sites: BTreeMap::new(),
                payloads: BTreeMap::new(),
                cancelled,
                seen: BTreeSet::new(),
            };
            let end = match run.follow(&statements) {
                Ok(()) => match &read {
                    Some(read) => match &run.names[read] {
                        Held::Int(value) => {
                            carries_the_payload(&run, &statements, read, *value);
                            format!("done done {{{value}}}")
                        }
                        other => panic!("`{read}` is {other:?}"),
                    },
                    None => "done done".to_string(),
                },
                Err(Rest) => "deadlocked".to_string(),
            };
            let cancel = if cancelled { " cancel_at 1" } else { "" };
            source.push_str(&format!("//! run sample({input}){cancel} => {end}\n"));
            runs += 1;
            if !cancelled {
                seen.append(&mut run.seen);
            }
        }
        (source, runs)
    }

    /// The name `read` that an episode gives the body holds `value`, bound
    /// on the arm that a site selected: where that arm has a payload, what
    /// the link or the member carried, `value` is its first value.
    fn carries_the_payload(run: &Followed, statements: &[Statement], read: &str, value: i128) {
        fn site_of(selector: &Selector) -> Option<&str> {
            match selector {
                Selector::Atom(site, _) => Some(site),
                Selector::And(left, right) => site_of(right).or_else(|| site_of(left)),
                _ => None,
            }
        }
        let bound: Vec<&Statement> = statements
            .iter()
            .filter(|statement| {
                matches!(&statement.command, Command::Bind { name, .. } if name == read)
                    && run.holds(&statement.selector)
            })
            .collect();
        let [binding] = bound.as_slice() else {
            panic!("`{read}` is bound {} times", bound.len())
        };
        let site = site_of(&binding.selector)
            .unwrap_or_else(|| panic!("`{read}` is bound on no arm of a site"));
        if let Some(Held::Int(carried)) = run.payloads[site].first() {
            assert_eq!(value, *carried, "`{read}` holds what `{site}` carried");
        }
    }

    fn accepted_and_as_followed(source: &str, runs: usize) {
        let program = crate::load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
        check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
        let run = script::check(source);
        assert!(run.failures.is_empty(), "{:?}\n{source}", run.failures);
        assert_eq!((run.runs, run.compared), (runs, runs), "{source}");
    }

    /// The values of `n` that a run is given: values of every integer
    /// type.
    const INPUTS: [i128; 4] = [0, 1, 7, 100];

    /// Each of the six episodes, drawn 64 times for links of each integer
    /// type: the checker accepts the program, with the declarations that a
    /// program with promises has, and its runs give in the oracle and in
    /// the erased semantics what following the statements by hand gives,
    /// with members that run whenever the task waits; a run that comes to
    /// rest ends `deadlocked` ([E-Rest]). The name that the episode gives
    /// the body is known by its type alone, and the episode reads no name
    /// of the body whose value has moved, that is lent, or that is of
    /// another integer type. Every form that an episode writes is among
    /// those drawn.
    #[test]
    fn each_episode_is_accepted_and_gives_what_following_it_gives() {
        let episodes: [(&str, Option<Awaiting>, &[&str]); 6] = [
            (
                "a promise in a body that does not await",
                None,
                &[
                    "promise⟨τ⟩()",
                    "give: given",
                    "give: gone",
                    "abandon",
                    "a future let go",
                ],
            ),
            (
                "a task that gives and takes",
                Some(Awaiting::Alone),
                &[
                    "promise⟨τ⟩()",
                    "give: given",
                    "abandon",
                    "take: given",
                    "take: abandoned",
                    "a second take",
                ],
            ),
            (
                "a member that gives",
                Some(Awaiting::MemberGives),
                &[
                    "promise⟨τ⟩()",
                    "a member that gives",
                    "take: given",
                    "next: gave",
                ],
            ),
            (
                "a member that takes",
                Some(Awaiting::MemberTakes),
                &[
                    "promise⟨τ⟩()",
                    "a member that takes",
                    "give: given",
                    "abandon",
                    "next: got",
                    "next: none",
                ],
            ),
            (
                "a member that relays",
                Some(Awaiting::Relay),
                &[
                    "promise⟨τ⟩()",
                    "a member that relays",
                    "give: given",
                    "abandon",
                    "take: given",
                    "take: abandoned",
                    "next: passed",
                    "next: none",
                ],
            ),
            (
                "a task that takes first",
                Some(Awaiting::Rests),
                &["promise⟨τ⟩()", "at rest"],
            ),
        ];
        for (label, how, forms) in episodes {
            let mut seen = BTreeSet::new();
            let mut sources = BTreeSet::new();
            for scalar in IntType::ALL {
                let promised = Promised { scalar };
                for seed in 1..=64 {
                    let mut rng = Rng::new(seed);
                    let mut generator = started(&mut rng, promised, how.is_some());
                    let env = generator.running_env(&[0]);
                    let (top, running) = (Selector::Top, [0]);
                    match how {
                        None => generator.promise_alone(promised, &env, &top, &running),
                        Some(how) => generator.promise_awaited(promised, how, &env, &top, &running),
                    }
                    let (source, runs) = sampled(&generator, promised, how.is_some(), &mut seen);
                    accepted_and_as_followed(&source, runs);
                    sources.insert(source);
                }
            }
            for form in forms {
                assert!(seen.contains(form), "{label}: no {form} among those drawn");
            }
            assert_eq!(
                seen.len(),
                forms.len(),
                "{label}: the forms drawn are {seen:?}"
            );
            assert!(sources.len() > 100, "{label}: {} programs", sources.len());
        }
    }
}
