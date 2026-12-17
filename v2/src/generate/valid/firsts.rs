//! `await first` in generated programs (`vn2 fuzz --slice 5`): the form
//! `d : Δ await first {F₁ … Fₙ} ▸ cancelled {}`, whose operands are a
//! cancellable `extern async control`, `take` of a future and `next` of a
//! task set ([W18], [E-First], [TK9]).
//!
//! The form is written in some programs of slice 5 only: `Generator.firsts`
//! says which, and that choice and every choice of a step but the operands
//! of a host operation come from a random source of its own,
//! `Generator.races`. A program without the form draws nothing from it, so
//! it is the program it was before the form was written.
//!
//! A step is an **episode**, as for cells and promises (`cells.rs`,
//! `promises.rs`): statements written together, whose links, ends and sets
//! are names that the environment of the generator never holds. An episode
//! writes one form of one to three operands, at most one of each kind, in
//! an order it draws, and what each operand waits for before it:
//!
//! - **a host operation**, a cancellable `extern async control` of the
//!   program, with operands drawn as for its `await` (`Generator::operands`);
//! - **`take`** of a future whose promise the task gives or abandons before
//!   the form, a member gives, or the task gives or abandons after it, so
//!   that the operand is complete where the form is entered, becomes
//!   complete while the task waits, or never is;
//! - **`next`** of a set of one member that exits at once, of one member
//!   that waits at a form of its own for a link that the task gives or
//!   abandons before or gives after, or that the task cancels first, or of
//!   no member, so that the operand is complete where the form is entered.
//!
//! After the form each promise of the episode that is not given yet is
//! given or abandoned, and each set is drained, with `⊥` on the arms that
//! the count of the set rules out ([TK6]): where the `next` of the form
//! took the member of its set, one `await next` finds the set empty, and
//! elsewhere two drain it. What the episode gives the statements after it
//! is one plain name of its integer type, bound on every arm of every site
//! of the form, of which the generator knows what its type says and no
//! more: which site completes is no fact ([TK9]).
//!
//! The form is written where an `await` can be ([W10], [TK4]): in the body
//! of an async control, outside a contingency and the work of a named
//! boundary, after the names that may not be held where a task waits are
//! ended (`Generator::wait`). A run that reaches a form none of whose
//! operands can complete comes to rest and ends `deadlocked` ([E-Rest]),
//! unless the host cancels the root, which selects `cancelled`.
//!
//! A program in which an episode began declares three async controls
//! (`Firsts::declarations`) of one integer type, after every other
//! declaration (and a program in which none began is the program it was): a member that is given a promise and gives, one that exits
//! at once with what it is given, and one that waits at a form of its own
//! for the link of the future it is given. No execution starts at the first
//! or the third: each holds an end of a link in its signature ([W17]).

use super::promises::{
    abandon, arm, atom, bind, exit, future_of, give, helper, make, not, promise_of,
};
use super::tasks::Mode;
use super::{
    Arm, CallMode, Command, Declaration, Env, Expr, Generator, IntType, Selector, Sig, Type,
    and_selector, int, name, parameter, stmt,
};
use crate::syntax::FirstOperand;
use crate::typed::BorrowMode;

/// The links and the members of the forms of one program hold values of one
/// integer type.
#[derive(Clone, Copy)]
pub(super) struct Firsts {
    scalar: IntType,
}

/// A member that is given a promise and gives.
pub(super) const GIVES: &str = "gives_first";
/// A member that exits at once with what it is given.
pub(super) const EXITS: &str = "exits_first";
/// A member that waits at a form of its own for the link of the future it
/// is given.
pub(super) const WAITS: &str = "waits_first";

/// The greatest literal given: a value of every integer type.
const MOST: u64 = 100;

/// How the link of a `take` operand is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Given {
    /// By the task, before the form: the operand is complete there.
    Before,
    /// Abandoned by the task before the form: complete there too.
    AbandonedBefore,
    /// By a member, which the task drains after the form.
    ByMember,
    /// By the task after the form: the operand is never complete.
    After,
}

/// What the set of a `next` operand holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Member {
    /// One member that exits at once.
    Exits,
    /// One member that waits at a form of its own: its link is given or
    /// abandoned before the form of the task, or it is cancelled before, or
    /// its link is given after.
    Waits(Waits),
    /// No member: the operand is complete where the form is entered.
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waits {
    GivenBefore,
    Cancelled,
    /// The member finds its link abandoned: `none`.
    AbandonedBefore,
    GivenAfter,
}

/// The `take` operand of an episode.
struct Take {
    site: String,
    giver: String,
    future: String,
    value: String,
    given: Given,
    set: Option<String>,
}

/// The `next` operand of an episode.
struct Next {
    site: String,
    set: String,
    member: Member,
    /// The promise of the link the member waits for.
    giver: Option<String>,
    producer: &'static str,
}

/// An operand in the order written.
enum Operand {
    Host,
    Take,
    Next,
}

/// The alternatives of a member and the sizes of their payloads.
fn alternatives(producer: &str) -> &'static [(&'static str, usize)] {
    match producer {
        GIVES => &[("gave", 0), ("back", 1)],
        WAITS => &[("got", 1), ("none", 0), ("stopped", 0)],
        _ => &[("done", 1)],
    }
}

/// `true` where the selector of one of `atoms` holds.
fn any_of(site: &str, atoms: &[&str]) -> Selector {
    let mut atoms = atoms.iter().map(|alternative| atom(site, alternative));
    let first = atoms.next().expect("one alternative at least");
    atoms.fold(first, |left, right| {
        Selector::Or(Box::new(left), Box::new(right))
    })
}

impl Firsts {
    fn scalar(self) -> Type {
        Type::Int(self.scalar)
    }

    /// The three controls that episodes spawn.
    fn declarations(self) -> Vec<Declaration> {
        let scalar = self.scalar();
        let top = |command| stmt(Selector::Top, command);
        let value = |field: &str| parameter(field, &scalar);
        vec![
            // A member is given a promise and gives what it is given.
            helper(
                GIVES,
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
            // A member exits at once.
            helper(
                EXITS,
                true,
                vec![parameter("x", &scalar)],
                vec![("done", vec![value("v")])],
                vec![top(exit("done", vec![name("x")]))],
            ),
            // A member waits at a form of its own, and is cancelled there
            // where its set is.
            helper(
                WAITS,
                true,
                vec![parameter("f", &future_of(&scalar))],
                vec![
                    ("got", vec![value("v")]),
                    ("none", Vec::new()),
                    ("stopped", Vec::new()),
                ],
                vec![
                    top(bind(true, "mine", &future_of(&scalar), name("f"))),
                    top(Command::First {
                        site: "t".to_string(),
                        operands: vec![FirstOperand {
                            site: "s".to_string(),
                            mode: CallMode::Await,
                            operation: "take".to_string(),
                            arguments: vec![Expr::Borrow(
                                BorrowMode::Exclusive,
                                Box::new(name("mine")),
                            )],
                            arms: vec![arm("given", &["v"]), arm("abandoned", &[])],
                        }],
                        arms: vec![arm("cancelled", &[])],
                    }),
                    stmt(atom("s", "given"), exit("got", vec![name("v")])),
                    stmt(atom("s", "abandoned"), exit("none", Vec::new())),
                    stmt(atom("t", "cancelled"), exit("stopped", Vec::new())),
                ],
            ),
        ]
    }
}

impl Generator<'_> {
    /// Makes the program one with the form, and gives its declarations.
    pub(super) fn choose_firsts(&mut self) -> Vec<Declaration> {
        let firsts = Firsts {
            scalar: *self.races.pick(&self.palette),
        };
        self.firsts = Some(firsts);
        firsts.declarations()
    }

    /// A value of the integer type `ty` that no evaluation is stuck on: a
    /// literal that every integer type has, or a name of the body that holds
    /// one and is not lent.
    fn raced_value(&mut self, env: &Env, ty: IntType) -> Expr {
        let wanted = Type::Int(ty);
        let names: Vec<&String> = env
            .iter()
            .filter(|(_, slot)| slot.ty == wanted && !slot.gone && slot.lent.is_none())
            .map(|(held, _)| held)
            .collect();
        if !names.is_empty() && self.races.chance(1, 2) {
            name(self.races.pick(&names))
        } else {
            self.raced_literal()
        }
    }

    fn raced_literal(&mut self) -> Expr {
        int(i128::from(self.races.below(MOST + 1)))
    }

    /// `~u : tasks⟨p⟩ := tasks⟨p⟩()`, and `spawn p(ō) into u` where there
    /// are operands.
    fn raced_set(
        &mut self,
        selector: &Selector,
        producer: &str,
        arguments: Option<Vec<Expr>>,
    ) -> String {
        let set = self.fresh("u");
        let ty = Type::TasksNamed(producer.to_string());
        self.push(
            selector,
            bind(true, &set, &ty, Expr::TasksEmpty(producer.to_string())),
        );
        if let Some(arguments) = arguments {
            self.push(
                selector,
                Command::Spawn {
                    control: producer.to_string(),
                    arguments,
                    set: set.clone(),
                },
            );
        }
        set
    }

    /// Gives the promise `giver` three times in four, or abandons it.
    fn give_or_abandon(&mut self, selector: &Selector, env: &Env, ty: IntType, giver: &str) {
        let site = self.fresh("d");
        if self.races.chance(3, 4) {
            let back = self.fresh("v");
            let value = self.raced_value(env, ty);
            self.push(selector, give(&site, giver, value, &back));
        } else {
            self.push(selector, abandon(&site, giver));
        }
    }

    /// The arms of `next` on a set of `producer`, with fresh payload names.
    fn member_arms(&mut self, producer: &str) -> Vec<Arm> {
        let mut arms: Vec<Arm> = alternatives(producer)
            .iter()
            .map(|(alternative, size)| Arm {
                alternative: (*alternative).to_string(),
                names: (0..*size).map(|_| self.fresh("v")).collect(),
            })
            .collect();
        arms.push(arm("empty", &[]));
        arms
    }

    /// An episode with one form. False where none can be written here.
    pub(super) fn first_step(
        &mut self,
        firsts: Firsts,
        selector: &Selector,
        running: &[usize],
    ) -> bool {
        // `stoppable` is false in a contingency and in the work of a named
        // boundary, where no `await` can be.
        if !self.asynchronous || !self.stoppable(running) {
            return false;
        }
        let permitted = self.route().is_some();
        let hosts: Vec<Sig> = self
            .asyncs
            .iter()
            .filter(|sig| sig.mode == Mode::Host(true) && (!sig.faults || permitted))
            .cloned()
            .collect();
        let with_host = !hosts.is_empty() && self.races.chance(2, 3);
        let with_take = self.races.chance(2, 3);
        let with_next = self.races.chance(1, 2);
        // [TK4], [TK5]: what may not be held where the task waits is ended
        // first, and what a fault asks where a member may fault. The
        // program changes from here, and declares the three controls.
        self.raced = true;
        let Some(mut running) = self.wait(selector) else {
            return false;
        };
        if running.is_empty() {
            return true;
        }
        // The operands of the host operation, as for its `await`.
        let mut host = None;
        if with_host {
            let callee = self.races.pick(&hosts).clone();
            let faults = callee.faults;
            self.ending = faults;
            let mut ctx = self.ctx(&running);
            let arguments = self.operands(&mut ctx, &callee);
            self.ending = false;
            if let Some(arguments) = arguments {
                // A fault of the operation occurs at the form ([F1]).
                let written = if faults {
                    let exposed = self.expose(selector, &running, &ctx, false);
                    if exposed {
                        running = self.running(selector);
                    }
                    exposed
                } else {
                    self.apply(&running, &ctx);
                    true
                };
                if written {
                    self.effects.extend(callee.uses.iter().cloned());
                    self.bind_hidden(selector, &mut ctx);
                    host = Some((callee, arguments));
                }
            }
        }
        if running.is_empty() {
            return true;
        }
        let with_take = with_take || (host.is_none() && !with_next);
        let firsts_ty = firsts.scalar;
        let scalar = firsts.scalar();
        let env = self.running_env(&running);
        let take = if with_take {
            let (made, giver, future) = (self.fresh("d"), self.fresh("v"), self.fresh("v"));
            self.push(selector, make(&made, &scalar, &giver, &future, true));
            let given = match self.races.below(8) {
                0 | 1 => Given::Before,
                2 => Given::AbandonedBefore,
                3..=5 => Given::ByMember,
                _ => Given::After,
            };
            let mut set = None;
            match given {
                Given::Before => {
                    let (site, back) = (self.fresh("d"), self.fresh("v"));
                    let value = self.raced_value(&env, firsts_ty);
                    self.push(selector, give(&site, &giver, value, &back));
                }
                Given::AbandonedBefore => {
                    let site = self.fresh("d");
                    self.push(selector, abandon(&site, &giver));
                }
                Given::ByMember => {
                    let value = self.raced_value(&env, firsts_ty);
                    set = Some(self.raced_set(selector, GIVES, Some(vec![name(&giver), value])));
                }
                Given::After => {}
            }
            Some(Take {
                site: self.fresh("d"),
                giver,
                future,
                value: self.fresh("v"),
                given,
                set,
            })
        } else {
            None
        };
        let next = if with_next {
            let member = match self.races.below(6) {
                0..=2 => Member::Exits,
                3 | 4 => Member::Waits(match self.races.below(4) {
                    0 => Waits::GivenBefore,
                    1 => Waits::Cancelled,
                    2 => Waits::AbandonedBefore,
                    _ => Waits::GivenAfter,
                }),
                _ => Member::Not,
            };
            let mut giver = None;
            let (producer, set) = match member {
                Member::Exits => {
                    let value = self.raced_value(&env, firsts_ty);
                    (EXITS, self.raced_set(selector, EXITS, Some(vec![value])))
                }
                Member::Waits(waits) => {
                    let (made, promise, future) =
                        (self.fresh("d"), self.fresh("v"), self.fresh("v"));
                    self.push(selector, make(&made, &scalar, &promise, &future, false));
                    let set = self.raced_set(selector, WAITS, Some(vec![name(&future)]));
                    match waits {
                        Waits::GivenBefore => {
                            let (site, back) = (self.fresh("d"), self.fresh("v"));
                            let value = self.raced_value(&env, firsts_ty);
                            self.push(selector, give(&site, &promise, value, &back));
                        }
                        Waits::Cancelled => {
                            self.push(selector, Command::Cancel { set: set.clone() });
                            giver = Some(promise);
                        }
                        Waits::AbandonedBefore => {
                            let site = self.fresh("d");
                            self.push(selector, abandon(&site, &promise));
                        }
                        Waits::GivenAfter => giver = Some(promise),
                    }
                    (WAITS, set)
                }
                Member::Not => (EXITS, self.raced_set(selector, EXITS, None)),
            };
            Some(Next {
                site: self.fresh("d"),
                set,
                member,
                giver,
                producer,
            })
        } else {
            None
        };
        // The operands in an order drawn.
        let mut order: Vec<Operand> = Vec::new();
        if host.is_some() {
            order.push(Operand::Host);
        }
        if take.is_some() {
            order.push(Operand::Take);
        }
        if next.is_some() {
            order.push(Operand::Next);
        }
        for last in (1..order.len()).rev() {
            let other = self.races.index(last + 1);
            order.swap(last, other);
        }
        let form = self.fresh("d");
        let mut operands = Vec::new();
        // The type of the payload of each arm of each operand.
        let mut typed: Vec<Vec<Option<Type>>> = Vec::new();
        for operand in &order {
            match operand {
                Operand::Host => {
                    let (callee, arguments) = host.as_ref().expect("a host operation");
                    let mut arms = Vec::new();
                    let mut types = Vec::new();
                    for alternative in callee.alts.iter().filter(|alt| alt.name != "cancelled") {
                        arms.push(Arm {
                            alternative: alternative.name.clone(),
                            names: alternative.fields.iter().map(|_| self.fresh("v")).collect(),
                        });
                        types.push(alternative.fields.first().map(|field| field.ty.clone()));
                    }
                    operands.push(FirstOperand {
                        site: self.fresh("d"),
                        mode: CallMode::Await,
                        operation: callee.name.clone(),
                        arguments: arguments.clone(),
                        arms,
                    });
                    typed.push(types);
                }
                Operand::Take => {
                    let take = take.as_ref().expect("a take");
                    operands.push(FirstOperand {
                        site: take.site.clone(),
                        mode: CallMode::Await,
                        operation: "take".to_string(),
                        arguments: vec![Expr::Borrow(
                            BorrowMode::Exclusive,
                            Box::new(name(&take.future)),
                        )],
                        arms: vec![arm("given", &[&take.value]), arm("abandoned", &[])],
                    });
                    typed.push(vec![Some(scalar.clone()), None]);
                }
                Operand::Next => {
                    let next = next.as_ref().expect("a next");
                    let arms = self.member_arms(next.producer);
                    typed.push(
                        arms.iter()
                            .map(|arm| (!arm.names.is_empty()).then(|| scalar.clone()))
                            .collect(),
                    );
                    operands.push(FirstOperand {
                        site: next.site.clone(),
                        mode: CallMode::AwaitNext,
                        operation: next.set.clone(),
                        arguments: Vec::new(),
                        arms,
                    });
                }
            }
        }
        self.push(
            selector,
            Command::First {
                site: form.clone(),
                operands: operands.clone(),
                arms: vec![arm("cancelled", &[])],
            },
        );
        // One name made of every arm: a payload of the integer type where
        // the arm has one first, a literal elsewhere.
        let out = self.fresh("v");
        for (operand, types) in operands.iter().zip(&typed) {
            for (selected, ty) in operand.arms.iter().zip(types) {
                let value = match (selected.names.first(), ty) {
                    (Some(payload), Some(ty)) if *ty == scalar => name(payload),
                    _ => self.raced_literal(),
                };
                self.push(
                    &and_selector(selector, atom(&operand.site, &selected.alternative)),
                    bind(false, &out, &scalar, value),
                );
            }
        }
        let literal = self.raced_literal();
        self.push(
            &and_selector(selector, atom(&form, "cancelled")),
            bind(false, &out, &scalar, literal),
        );
        // What the form leaves: promises to give, sets to drain.
        if let Some(take) = &take {
            match take.given {
                Given::After => self.give_or_abandon(selector, &env, firsts_ty, &take.giver),
                Given::ByMember => {
                    let set = take.set.as_ref().expect("the set of the giver");
                    self.drain_one(selector, set, alternatives(GIVES));
                }
                Given::Before | Given::AbandonedBefore => {}
            }
        }
        if let Some(next) = &next {
            // The link a member waits for is given before its set is
            // drained, or the drain waits for ever.
            if let Some(giver) = &next.giver {
                self.give_or_abandon(selector, &env, firsts_ty, giver);
            }
            let members: Vec<&str> = alternatives(next.producer)
                .iter()
                .map(|(alternative, _)| *alternative)
                .collect();
            let delivered = and_selector(selector, any_of(&next.site, &members));
            let mut all = members.clone();
            all.push("empty");
            let elsewhere = and_selector(selector, not(any_of(&next.site, &all)));
            if next.member == Member::Not {
                // The set has no member: `next` finds it empty ([TK6]).
                self.push(&delivered, Command::Impossible);
                self.drain_empty(&elsewhere, &next.set, next.producer);
            } else {
                // The set has its member until `next` takes it.
                self.push(
                    &and_selector(selector, atom(&next.site, "empty")),
                    Command::Impossible,
                );
                self.drain_empty(&delivered, &next.set, next.producer);
                self.drain_one(&elsewhere, &next.set, alternatives(next.producer));
            }
        }
        self.read_from_a_link(&running, &out, &scalar);
        true
    }

    /// `await next(u)` on a set with no member: `empty`, and `⊥` on every
    /// other arm ([TK6]).
    fn drain_empty(&mut self, selector: &Selector, set: &str, producer: &str) {
        let site = self.fresh("d");
        let arms = self.member_arms(producer);
        self.push(
            selector,
            Command::Decide {
                site: site.clone(),
                mode: CallMode::AwaitNext,
                operation: set.to_string(),
                arguments: Vec::new(),
                arms,
            },
        );
        self.push(
            &and_selector(selector, not(atom(&site, "empty"))),
            Command::Impossible,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Path, Scope, data_generator};
    use super::*;
    use crate::int::Int;
    use crate::oracle::{self, Config, End, Value};
    use crate::syntax::{Alternative, Control, Program, Statement};
    use crate::{check, fuzz, rng::Rng};
    use std::collections::BTreeSet;

    /// A generator at the start of the body of an async control, with one
    /// parameter `n` of the type that the links carry and the extern async
    /// controls that it declared, one of them cancellable at least.
    fn started(rng: &mut Rng, firsts: Firsts) -> (Generator<'_>, Vec<Declaration>) {
        let mut generator = data_generator(rng, true, true, true);
        generator.firsts = Some(firsts);
        let mut hosts = Vec::new();
        while !generator
            .asyncs
            .iter()
            .any(|sig| sig.mode == Mode::Host(true))
        {
            let index = hosts.len();
            hosts.push(Declaration::Control(generator.host_async(index)));
        }
        generator.asynchronous = true;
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
        let ty = firsts.scalar();
        let slot = generator.slot(&ty, false, generator.types.top(&ty));
        generator.bind_name(&[0], "n", &slot);
        (generator, hosts)
    }

    /// What a site of a form is: an operand of one of the three kinds, or
    /// the form's own.
    fn kind(operand: &FirstOperand) -> &'static str {
        match (operand.mode, operand.operation.as_str()) {
            (CallMode::AwaitNext, _) => "next",
            (_, "take") => "take",
            _ => "host",
        }
    }

    /// The episode as a control `sample(n)` after the declarations, which
    /// ends with an alternative of its own for each alternative of each site
    /// of the form, `kind_alternative`, and the name that the episode gave
    /// the body: a run says which site completed. The name holds, on each
    /// arm whose first payload is of the type that the links carry, that
    /// payload. The source, and the kinds of the operands in written order.
    fn sampled(
        generator: &Generator<'_>,
        firsts: Firsts,
        hosts: &[Declaration],
    ) -> (String, Vec<&'static str>) {
        let scope = generator.scope();
        let [path] = scope.live.as_slice() else {
            panic!("an episode splits no history")
        };
        let given: Vec<&String> = path.env.keys().filter(|held| *held != "n").collect();
        let [read] = given.as_slice() else {
            panic!("an episode gives the body one name, not {given:?}")
        };
        let mut body: Vec<Statement> = scope.statements.clone();
        let forms: Vec<(String, Vec<FirstOperand>)> = body
            .iter()
            .filter_map(|statement| match &statement.command {
                Command::First { site, operands, .. } => Some((site.clone(), operands.clone())),
                _ => None,
            })
            .collect();
        let [(form, operands)]: [(String, Vec<FirstOperand>); 1] =
            forms.try_into().unwrap_or_else(|forms: Vec<_>| {
                panic!("an episode writes one form, not {}", forms.len())
            });
        let mut exits = vec![(atom(&form, "cancelled"), "form_cancelled".to_string())];
        let program = crate::load(&{
            let mut declarations = hosts.to_vec();
            declarations.extend(firsts.declarations());
            Program { declarations }.print()
        })
        .expect("the declarations resolve");
        for operand in operands.iter() {
            for selected in &operand.arms {
                // What the arm binds the name to.
                let bound: Vec<&Expr> = body
                    .iter()
                    .filter_map(|statement| {
                        // The arm's atom, alone at the top of the body or
                        // after the selector where the episode began.
                        let last = match &statement.selector {
                            Selector::And(_, right) => &**right,
                            other => other,
                        };
                        match (last, &statement.command) {
                            (
                                Selector::Atom(site, alternative),
                                Command::Bind { name, value, .. },
                            ) if name == *read
                                && *site == operand.site
                                && *alternative == selected.alternative =>
                            {
                                Some(value)
                            }
                            _ => None,
                        }
                    })
                    .collect();
                let [value] = bound.as_slice() else {
                    panic!(
                        "`{read}` is bound {} times on {}.{}",
                        bound.len(),
                        operand.site,
                        selected.alternative
                    )
                };
                let payload_type = match kind(operand) {
                    "host" => {
                        let callee = program.control(&operand.operation).expect("declared");
                        program.controls[callee]
                            .contract
                            .iter()
                            .find(|alternative| alternative.name == selected.alternative)
                            .and_then(|alternative| alternative.fields.first())
                            .map(|field| field.ty.clone())
                    }
                    _ => (!selected.names.is_empty()).then(|| firsts.scalar()),
                };
                if let (Some(payload), Some(ty)) = (selected.names.first(), payload_type)
                    && ty == firsts.scalar()
                {
                    assert!(
                        matches!(value, Expr::Name(held) if held == payload),
                        "`{read}` holds {value} on {}.{}, not `{payload}`",
                        operand.site,
                        selected.alternative
                    );
                }
                exits.push((
                    atom(&operand.site, &selected.alternative),
                    format!("{}_{}", kind(operand), selected.alternative),
                ));
            }
        }
        let contract = exits
            .iter()
            .map(|(_, alternative)| Alternative {
                name: alternative.clone(),
                fields: vec![parameter("read", &firsts.scalar())],
                condition: None,
            })
            .collect();
        for (selector, alternative) in exits {
            body.push(stmt(selector, exit(&alternative, vec![name(read)])));
        }
        let control = Control {
            name: "sample".to_string(),
            public: false,
            external: false,
            is_async: true,
            contingent: false,
            faults: false,
            parameters: vec![parameter("n", &firsts.scalar())],
            precondition: None,
            contract,
            uses: generator.effects.iter().cloned().collect(),
            body,
            line: 1,
        };
        let mut declarations = hosts.to_vec();
        declarations.extend(firsts.declarations());
        declarations.push(Declaration::Control(control));
        let order = operands.iter().map(kind).collect();
        (Program { declarations }.print(), order)
    }

    /// What an episode wrote around its form, read from its statements: how
    /// the link of its `take` is given, how many sets it cancels, and the
    /// sites of `next`, at the form or after it, with no `⊥` that the count
    /// of their set lets them be written on ([TK6]).
    struct Shape {
        given: Option<&'static str>,
        cancels: usize,
        unbounded: Vec<String>,
    }

    /// `true` where an atom of `site` is among those of `selector`.
    fn mentions(selector: &Selector, site: &str) -> bool {
        match selector {
            Selector::Top => false,
            Selector::Atom(at, _) => at == site,
            Selector::Not(inner) => mentions(inner, site),
            Selector::And(left, right) | Selector::Or(left, right) => {
                mentions(left, site) || mentions(right, site)
            }
        }
    }

    /// `true` where the last condition of `selector`, after the history in
    /// which the episode began, is one of the alternatives of `site`: a
    /// `⊥` there is one on arms of that site.
    fn on_arms_of(selector: &Selector, site: &str) -> bool {
        let last = match selector {
            Selector::And(_, right) => &**right,
            other => other,
        };
        mentions(last, site)
    }

    fn shape(body: &[Statement]) -> Shape {
        let at = body
            .iter()
            .position(|statement| matches!(statement.command, Command::First { .. }))
            .expect("a form");
        let Command::First { operands, .. } = &body[at].command else {
            unreachable!("the form")
        };
        let held = |argument: Option<&Expr>, wanted: &str| matches!(argument, Some(Expr::Name(held)) if held == wanted);
        // The promise of the future that the `take` of the form reads.
        let future = operands
            .iter()
            .find(|operand| operand.mode == CallMode::Await && operand.operation == "take")
            .map(|operand| match operand.arguments.as_slice() {
                [Expr::Borrow(_, inner)] => match &**inner {
                    Expr::Name(future) => format!("~{future}"),
                    other => panic!("`take` of {other:?}"),
                },
                other => panic!("`take` of {other:?}"),
            });
        let giver = future.map(|future| {
            body.iter()
                .find_map(|statement| match &statement.command {
                    Command::Decide {
                        operation, arms, ..
                    } if operation.starts_with("promise⟨") && arms[0].names[1] == future => {
                        Some(arms[0].names[0].clone())
                    }
                    _ => None,
                })
                .expect("the promise of the future")
        });
        let decides = |statement: &Statement, what: &str, giver: &str| {
            matches!(&statement.command, Command::Decide { operation, arguments, .. }
                if operation == what && held(arguments.first(), giver))
        };
        let given = giver.map(|giver| {
            let (before, after) = body.split_at(at);
            if before
                .iter()
                .any(|statement| decides(statement, "give", &giver))
            {
                "before"
            } else if before
                .iter()
                .any(|statement| decides(statement, "abandon", &giver))
            {
                "abandoned_before"
            } else if before.iter().any(|statement| {
                matches!(&statement.command, Command::Spawn { control, arguments, .. }
                    if control == GIVES && held(arguments.first(), &giver))
            }) {
                "by_member"
            } else if after.iter().any(|statement| {
                decides(statement, "give", &giver) || decides(statement, "abandon", &giver)
            }) {
                "after"
            } else {
                panic!("the link of `take` is never given")
            }
        });
        let cancels = body
            .iter()
            .filter(|statement| matches!(statement.command, Command::Cancel { .. }))
            .count();
        let mut sites: Vec<&String> = operands
            .iter()
            .filter(|operand| operand.mode == CallMode::AwaitNext)
            .map(|operand| &operand.site)
            .collect();
        sites.extend(
            body.iter()
                .filter_map(|statement| match &statement.command {
                    Command::Decide {
                        site,
                        mode: CallMode::AwaitNext,
                        ..
                    } => Some(site),
                    _ => None,
                }),
        );
        let unbounded = sites
            .into_iter()
            .filter(|site| {
                !body.iter().any(|statement| {
                    matches!(statement.command, Command::Impossible)
                        && on_arms_of(&statement.selector, site)
                })
            })
            .cloned()
            .collect();
        Shape {
            given,
            cancels,
            unbounded,
        }
    }

    /// Episodes drawn 48 times for links of four integer types: the
    /// checker accepts each program; the oracle and the erased semantics
    /// agree on every run of the harness (`fuzz::one_of`, no finding); the
    /// runs of `sample` with 24 hosts of slice 5 select, among them, every
    /// alternative that a site of a form can select: an operation of the
    /// host, `take` given and abandoned, a member done, one that took,
    /// found its link abandoned or was stopped at a form of its own
    /// (`waits_first`, whose set the task cancelled), a set with no member,
    /// and the form's own `cancelled`, both where the host cancelled the
    /// root and where it completed an operation with `cancelled` (RO27);
    /// and some come to rest. The operands are written in more than one
    /// order, and a form has no `take` in some; the link of a `take` is
    /// given before the form, abandoned there, given by a member and given
    /// or abandoned after it; some episodes cancel a set; and every `next`,
    /// at the form and after it, has a `⊥` on the arms that the count of
    /// its set rules out ([TK6]).
    #[test]
    fn each_site_of_a_generated_form_completes_and_the_semantics_agree() {
        let mut selected: BTreeSet<String> = BTreeSet::new();
        let mut orders: BTreeSet<Vec<&'static str>> = BTreeSet::new();
        let (mut by_the_host, mut by_cancelling, mut at_rest, mut programs) = (0, 0, 0, 0);
        let (mut givens, mut cancels): (BTreeSet<&'static str>, usize) = (BTreeSet::new(), 0);
        for (index, scalar) in [IntType::U8, IntType::I16, IntType::U32, IntType::I64]
            .into_iter()
            .enumerate()
        {
            let firsts = Firsts { scalar };
            // Seeds of their own for each type, so that the 192 episodes
            // are drawn apart.
            for seed in (1..=48).map(|seed| seed + 48 * index as u64) {
                let mut rng = Rng::new(seed);
                let (mut generator, hosts) = started(&mut rng, firsts);
                assert!(generator.first_step(firsts, &Selector::Top, &[0]));
                let (source, order) = sampled(&generator, firsts, &hosts);
                let shape = shape(&generator.scope().statements);
                assert!(
                    shape.unbounded.is_empty(),
                    "no `⊥` on the arms of {:?}\n{source}",
                    shape.unbounded
                );
                givens.extend(shape.given);
                cancels += shape.cancels;
                orders.insert(order);
                let tree = crate::text::parse(&source).expect("reads");
                let program =
                    crate::load(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
                check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
                let mut report = fuzz::Report::default();
                let options = fuzz::Options {
                    slice: 5,
                    ..fuzz::Options::default()
                };
                fuzz::one_of(seed, tree, &options, &mut report);
                assert!(report.findings.is_empty(), "{:#?}", report.findings);
                assert_eq!(report.accepted, 1);
                programs += 1;
                for host_seed in 0..24 {
                    let mut host = fuzz::host_of(&program, host_seed, 5);
                    let input = Value::Int(Int::from_i128(i128::from(host_seed % 5)));
                    let run = oracle::run(
                        &program,
                        "sample",
                        vec![input],
                        &mut host,
                        &Config::default(),
                    );
                    match run.end {
                        End::Done { alternative, .. } => {
                            if alternative == "form_cancelled" {
                                if host.cancelled() {
                                    by_cancelling += 1;
                                } else {
                                    by_the_host += 1;
                                }
                            }
                            selected.insert(alternative);
                        }
                        End::Deadlocked => at_rest += 1,
                        other => panic!("{other:?}\n{source}"),
                    }
                }
            }
        }
        let expected: BTreeSet<String> = [
            "form_cancelled",
            "take_given",
            "take_abandoned",
            "next_done",
            "next_got",
            "next_none",
            "next_stopped",
            "next_empty",
        ]
        .iter()
        .map(|alternative| (*alternative).to_string())
        .collect();
        let missing: Vec<&String> = expected.difference(&selected).collect();
        assert!(
            missing.is_empty(),
            "never selected: {missing:?}; selected {selected:?}"
        );
        assert!(
            selected
                .iter()
                .any(|alternative| alternative.starts_with("host_")),
            "no operation of the host selected: {selected:?}"
        );
        assert!(
            by_the_host > 0 && by_cancelling > 0,
            "{by_the_host} {by_cancelling}"
        );
        assert!(at_rest > 0);
        assert_eq!(programs, 192);
        assert_eq!(
            givens,
            BTreeSet::from(["abandoned_before", "after", "before", "by_member"])
        );
        assert!(cancels > 0);
        assert!(
            orders.iter().any(|written| !written.contains(&"take")),
            "every form has a `take`: {orders:?}"
        );
        // The operands are written in more than one order.
        for order in [
            vec!["host", "take"],
            vec!["take", "host"],
            vec!["next", "take"],
        ] {
            assert!(
                orders.iter().any(|written| written
                    .iter()
                    .filter(|kind| order.contains(kind))
                    .eq(order.iter())),
                "never written in the order {order:?}: {orders:?}"
            );
        }
    }
}
