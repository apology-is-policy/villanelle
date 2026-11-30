//! The constructs of the tasks of slice 4 that a program reaches.

use super::Coverage;
use crate::syntax::{CallMode, Command, Control, Declaration, Program, Statement};
use crate::typed::Type;
use std::collections::{BTreeMap, BTreeSet};

/// The constructs that slice 4 adds: async controls, defined and extern,
/// cancellable ones among them, awaited and run, in the bodies of loops and
/// the works of boundaries. `stop-release` is an `await` straight after the
/// operation that ends a resource that is not `on fault release`, which is
/// how a body gives up what [TK4] forbids where a task waits.
pub const TASK_CONSTRUCTS: [&str; 16] = [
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
];

/// What the observer needs to know of a callable.
struct Callee {
    external: bool,
    cancellable: bool,
    faults: bool,
    /// Whether it is an extern control that takes a resource that is not
    /// `on fault release` by value, and so ends it.
    releases: bool,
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
                },
            );
        }
        for declaration in &program.declarations {
            if let Declaration::Control(control) = declaration {
                self.observe_task_body(&callees, control, &control.body, 0, 0);
            }
        }
    }

    fn observe_task_body(
        &mut self,
        callees: &BTreeMap<String, Callee>,
        control: &Control,
        body: &[Statement],
        loops: usize,
        works: usize,
    ) {
        let mut released = false;
        for statement in body {
            let releases = matches!(
                &statement.command,
                Command::Decide { mode: CallMode::Sync, operation, .. }
                    if callees.get(operation).is_some_and(|callee| callee.releases)
            );
            let follows = std::mem::replace(&mut released, releases);
            match &statement.command {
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
                        }
                        CallMode::Sync if control.is_async => self.hit("call-in-async"),
                        _ => {}
                    }
                }
                Command::Loop { body, .. } => {
                    self.observe_task_body(callees, control, body, loops + 1, works);
                }
                Command::Boundary {
                    body, contingency, ..
                } => {
                    self.observe_task_body(callees, control, body, loops, works + 1);
                    self.observe_task_body(callees, control, contingency, loops, works);
                }
                _ => {}
            }
        }
    }
}
