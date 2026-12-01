//! The constructs of the tasks of slice 4 that a program reaches.

use super::Coverage;
use crate::syntax::{CallMode, Command, Control, Declaration, Expr, Program, Selector, Statement};
use crate::typed::{BorrowMode, Type};
use std::collections::{BTreeMap, BTreeSet};

/// The constructs that slice 4 adds: async controls, defined and extern,
/// cancellable ones among them, awaited and run, in the bodies of loops and
/// the works of boundaries; and task sets, bound, spawned into, awaited,
/// drained, cancelled and counted.
///
/// - `stop-release` is an `await` straight after the operation that ends a
///   resource that is not `on fault release`, which is how a body gives up
///   what [TK4] forbids where a task waits.
/// - `set-in-loop` and `set-in-work` are sets bound in the body of a loop
///   and in the work of a boundary; `two-sets` is a control that binds two;
///   `member-set` is a set bound by a control that is itself the producer of
///   a set, so that a member owns a set.
/// - `spawn-in-loop` and `next-in-loop` spawn into and await the next member
///   of a set of a body around the innermost loop, which the loop renames
///   ([I9]); `drain-loop` leaves a loop on the `empty` of an `await next`.
/// - `next-excluded` is `⊥` on an alternative of an `await next` that the
///   count of the set excludes ([TK6]); `next-faults` awaits the next member
///   of a set whose producer says `faults` ([TK5]).
/// - `borrowed-parameter` is a defined async control that borrows a
///   parameter; `spawn-lends` and `spawn-lends-exclusive` are spawns whose
///   set holds a shared or an exclusive loan of an operand ([TK3]), and
///   `spawn-lends-in-loop` one into a set of a body around the innermost
///   loop, whose loan the later iterations see held; `await-lends` and
///   `run-lends` lend to the task that runs the callee until it ends.
/// - `next-gives-borrow`, `await-gives-borrow` and `run-gives-borrow` take
///   the payload of a defined async control that gives a borrow of a place
///   behind a borrowed parameter ([L4]); a payload name of `await next`
///   holds every loan of the set ([TK3]).
/// - `run-in-named-boundary` is a `run` in the work of a named boundary,
///   which is not async whatever control supervises it ([W10]).
/// - `capture-await` and `capture-run` capture the outcome of an `await` or
///   of a `run` ([E-Capture]), which a decision on it takes later.
pub const TASK_CONSTRUCTS: [&str; 43] = [
    "async-control",
    "extern-async",
    "cancellable-extern",
    "cancelled-alternative",
    "await-defined",
    "await-extern",
    "await-cancellable",
    "await-faults",
    "await-in-loop",
    "await-in-work",
    "stop-release",
    "call-in-async",
    "run-defined",
    "run-extern",
    "run-faults",
    "run-in-loop",
    "task-set",
    "set-in-loop",
    "set-in-work",
    "two-sets",
    "member-set",
    "spawn",
    "spawn-in-loop",
    "spawn-faults",
    "await-next",
    "next-in-loop",
    "next-excluded",
    "next-faults",
    "drain-loop",
    "cancel",
    "count",
    "borrowed-parameter",
    "spawn-lends",
    "spawn-lends-exclusive",
    "spawn-lends-in-loop",
    "await-lends",
    "run-lends",
    "next-gives-borrow",
    "await-gives-borrow",
    "run-gives-borrow",
    "run-in-named-boundary",
    "capture-await",
    "capture-run",
];

/// What the observer needs to know of a callable.
struct Callee {
    external: bool,
    cancellable: bool,
    faults: bool,
    /// Whether it is an extern control that takes a resource that is not
    /// `on fault release` by value, and so ends it.
    releases: bool,
    /// Whether it borrows a parameter shared, and one exclusively.
    shared: bool,
    exclusive: bool,
    /// Whether a payload field of it is a borrow.
    gives: bool,
}

/// What the observer has seen of the body of one control.
#[derive(Default)]
struct Walk {
    /// The sets bound so far, each with the number of loops around its
    /// binding and its producer.
    sets: BTreeMap<String, (usize, String)>,
    /// The sites of the `await next` decisions so far.
    next_sites: BTreeSet<String>,
}

impl Coverage {
    /// Observes the constructs of [`TASK_CONSTRUCTS`] in `program`.
    pub(super) fn observe_tasks(&mut self, program: &Program) {
        let held: BTreeSet<&str> = program
            .declarations
            .iter()
            .filter_map(|declaration| match declaration {
                Declaration::Resource(resource) if !resource.on_fault_release => {
                    Some(resource.name.as_str())
                }
                _ => None,
            })
            .collect();
        let mut callees = BTreeMap::new();
        for declaration in &program.declarations {
            let Declaration::Control(control) = declaration else {
                continue;
            };
            let cancellable = control
                .contract
                .iter()
                .any(|alternative| alternative.name == "cancelled");
            let borrows = |wanted: BorrowMode| {
                control
                    .parameters
                    .iter()
                    .any(|parameter| matches!(&parameter.ty, Type::Ref(mode, _) if *mode == wanted))
            };
            let (shared, exclusive) = (borrows(BorrowMode::Shared), borrows(BorrowMode::Exclusive));
            if control.is_async && !control.external && (shared || exclusive) {
                self.hit("borrowed-parameter");
            }
            if control.is_async {
                match (control.external, cancellable) {
                    (true, true) => {
                        self.hit("extern-async");
                        self.hit("cancellable-extern");
                    }
                    (true, false) => self.hit("extern-async"),
                    (false, true) => {
                        self.hit("async-control");
                        self.hit("cancelled-alternative");
                    }
                    (false, false) => self.hit("async-control"),
                }
            }
            callees.insert(
                control.name.clone(),
                Callee {
                    external: control.external,
                    cancellable: control.is_async && control.external && cancellable,
                    faults: control.faults,
                    releases: control.external
                        && control.parameters.iter().any(|parameter| {
                            matches!(&parameter.ty, Type::Named(name) if held.contains(name.as_str()))
                        }),
                    shared,
                    exclusive,
                    gives: control
                        .contract
                        .iter()
                        .flat_map(|alternative| &alternative.fields)
                        .any(|field| matches!(field.ty, Type::Ref(_, _))),
                },
            );
        }
        let mut owners = BTreeSet::new();
        let mut producers = BTreeSet::new();
        for declaration in &program.declarations {
            if let Declaration::Control(control) = declaration {
                let mut walk = Walk::default();
                self.observe_task_body(&callees, control, &control.body, 0, 0, &mut walk);
                if walk.sets.len() >= 2 {
                    self.hit("two-sets");
                }
                if !walk.sets.is_empty() {
                    owners.insert(control.name.clone());
                }
                producers.extend(walk.sets.into_values().map(|(_, producer)| producer));
            }
        }
        if owners.intersection(&producers).next().is_some() {
            self.hit("member-set");
        }
        let named_runs = program.declarations.iter().any(|declaration| {
            matches!(declaration, Declaration::Boundary(boundary) if runs_in(&boundary.body))
        });
        if named_runs {
            self.hit("run-in-named-boundary");
        }
    }

    fn observe_task_body(
        &mut self,
        callees: &BTreeMap<String, Callee>,
        control: &Control,
        body: &[Statement],
        loops: usize,
        works: usize,
        walk: &mut Walk,
    ) {
        let mut released = false;
        for statement in body {
            let releases = matches!(
                &statement.command,
                Command::Decide { mode: CallMode::Sync, operation, .. }
                    if callees.get(operation).is_some_and(|callee| callee.releases)
            );
            let follows = std::mem::replace(&mut released, releases);
            let on_next = names_site(&statement.selector, &walk.next_sites, None);
            let on_empty = names_site(&statement.selector, &walk.next_sites, Some("empty"));
            match &statement.command {
                Command::Bind {
                    name,
                    value: Expr::TasksEmpty(producer),
                    ..
                } => {
                    self.hit("task-set");
                    if loops > 0 {
                        self.hit("set-in-loop");
                    }
                    if works > 0 {
                        self.hit("set-in-work");
                    }
                    walk.sets.insert(name.clone(), (loops, producer.clone()));
                }
                Command::Bind {
                    value: Expr::Count(_),
                    ..
                } => self.hit("count"),
                Command::Spawn { control, set, .. } => {
                    self.hit("spawn");
                    let outer = walk.sets.get(set).is_some_and(|(home, _)| *home < loops);
                    if outer {
                        self.hit("spawn-in-loop");
                    }
                    if let Some(callee) = callees.get(control) {
                        if callee.faults {
                            self.hit("spawn-faults");
                        }
                        if callee.shared {
                            self.hit("spawn-lends");
                        }
                        if callee.exclusive {
                            self.hit("spawn-lends-exclusive");
                        }
                        if outer && (callee.shared || callee.exclusive) {
                            self.hit("spawn-lends-in-loop");
                        }
                    }
                }
                Command::Cancel { .. } => self.hit("cancel"),
                Command::Impossible if on_next => self.hit("next-excluded"),
                Command::Leave { .. } if on_empty && loops > 0 => self.hit("drain-loop"),
                Command::Decide {
                    site,
                    mode: CallMode::AwaitNext,
                    operation,
                    ..
                } => {
                    self.hit("await-next");
                    walk.next_sites.insert(site.clone());
                    if let Some((home, producer)) = walk.sets.get(operation) {
                        if *home < loops {
                            self.hit("next-in-loop");
                        }
                        if callees.get(producer).is_some_and(|callee| callee.faults) {
                            self.hit("next-faults");
                        }
                        if callees.get(producer).is_some_and(|callee| callee.gives) {
                            self.hit("next-gives-borrow");
                        }
                    }
                }
                Command::Decide {
                    mode, operation, ..
                } => {
                    let Some(callee) = callees.get(operation) else {
                        continue;
                    };
                    match mode {
                        CallMode::Await => {
                            self.hit(if callee.external {
                                "await-extern"
                            } else {
                                "await-defined"
                            });
                            if callee.cancellable {
                                self.hit("await-cancellable");
                            }
                            if callee.faults {
                                self.hit("await-faults");
                            }
                            if loops > 0 {
                                self.hit("await-in-loop");
                            }
                            if works > 0 {
                                self.hit("await-in-work");
                            }
                            if follows {
                                self.hit("stop-release");
                            }
                            if callee.shared || callee.exclusive {
                                self.hit("await-lends");
                            }
                            if callee.gives && !callee.external {
                                self.hit("await-gives-borrow");
                            }
                        }
                        CallMode::Run => {
                            self.hit(if callee.external {
                                "run-extern"
                            } else {
                                "run-defined"
                            });
                            if callee.faults {
                                self.hit("run-faults");
                            }
                            if loops > 0 {
                                self.hit("run-in-loop");
                            }
                            if callee.shared || callee.exclusive {
                                self.hit("run-lends");
                            }
                            if callee.gives && !callee.external {
                                self.hit("run-gives-borrow");
                            }
                        }
                        CallMode::Sync if control.is_async => self.hit("call-in-async"),
                        _ => {}
                    }
                }
                Command::Capture {
                    mode: CallMode::Await,
                    ..
                } => self.hit("capture-await"),
                Command::Capture {
                    mode: CallMode::Run,
                    ..
                } => self.hit("capture-run"),
                Command::Loop { body, .. } => {
                    self.observe_task_body(callees, control, body, loops + 1, works, walk);
                }
                Command::Boundary {
                    body, contingency, ..
                } => {
                    self.observe_task_body(callees, control, body, loops, works + 1, walk);
                    self.observe_task_body(callees, control, contingency, loops, works, walk);
                }
                _ => {}
            }
        }
    }
}

/// Whether `selector` names an atom of one of `sites` outside a negation,
/// of the alternative `alternative` where one is given: the statement runs
/// only on an alternative of one of them.
fn names_site(selector: &Selector, sites: &BTreeSet<String>, alternative: Option<&str>) -> bool {
    match selector {
        Selector::Atom(site, name) => {
            sites.contains(site) && alternative.is_none_or(|wanted| wanted == name)
        }
        Selector::And(left, right) => {
            names_site(left, sites, alternative) || names_site(right, sites, alternative)
        }
        Selector::Top | Selector::Not(_) | Selector::Or(_, _) => false,
    }
}

/// Whether `body`, or a body within it, has a `run`.
fn runs_in(body: &[Statement]) -> bool {
    body.iter().any(|statement| match &statement.command {
        Command::Decide {
            mode: CallMode::Run,
            ..
        } => true,
        Command::Loop { body, .. } => runs_in(body),
        Command::Boundary { body, .. } => runs_in(body),
        _ => false,
    })
}
