//! Call expansion: Theorem 4 of `docs/v2/core.md`.
//!
//! > **Theorem 4 (expansion).** Expanding a decision on a defined control in
//! > place (the control's body with fresh names and sites, its parameters bound
//! > to the arguments, and each exit replaced by the caller's continuation for
//! > that alternative) yields a checked program with the same observations.
//!
//! [`expand`] takes a [`syntax::Program`], resolves it to check well-formedness,
//! and expands every decision on a defined control that is not `async` in place
//! across all control bodies and named boundaries. `await f` and `run f` are not
//! expanded, nor is a decision in an `async` control on a control whose body
//! contains `run` ([W10] keeps `run` out of async bodies): Theorem 4 does not
//! cover them (finding RT4). Any `■` (`Exit`) inside a loop of a callee is
//! first lifted out of the loop through a fresh `□` (`Leave`) alternative so
//! that all exits of a callee stand at the top level of its body before
//! inlining. Slice 2 support also handles `&τ`/`&~τ` borrow substitution,
//! `old(y)` snapshots, `struct`/`variant`/collection/resource constructs, and
//! lexical/named boundaries.
//!
//! Three kinds of plain decision are kept as they are, and [`expansion`] names
//! each one it kept (finding RB8): a decision on a control that reaches itself
//! through plain decisions, which no number of expansions removes; a decision
//! on a control with an exit inside a boundary, since the caller's
//! continuation cannot stand inside the callee's boundary; and a decision in
//! an `async` control on a control whose body holds `run`. Every name and site
//! that an expansion makes begins with a stem that begins no word of the
//! program (`Fresh`), so a name that the program writes cannot meet one the
//! expansion makes ([O1]).

use crate::int::Int;
use crate::resolve;
use crate::syntax::{
    Alternative, Arm, CallMode, Command, Control, Declaration, Expr, FirstOperand, LoopParameter,
    Place, PlaceStep, Program, Selector, Statement,
};
use crate::typed::{BorrowMode, IntType, Type};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The expansion of a program, and the decisions on defined controls that it
/// kept as they are.
#[derive(Clone, Debug)]
pub struct Expansion {
    pub program: Program,
    pub kept: Vec<Kept>,
}

/// A decision on a defined control that the expansion kept: in the body of
/// `holder` (a control or a named boundary), at the line of the decision as
/// written, on `callee`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub holder: String,
    pub line: u32,
    pub callee: String,
    pub reason: Reason,
}

/// Why a decision is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The callee reaches itself through plain decisions.
    Recursive,
    /// The callee has an exit inside a boundary.
    ExitInBoundary,
    /// The decision is in an `async` control and the callee holds `run`
    /// ([W10]).
    RunIntoAsync,
    /// The callee takes a callable parameter: it runs as the closed instance
    /// that the operands give ([W14], section 4.3 of the core).
    Callable,
    /// The callee decides on a control that a callable parameter of the
    /// caller names: put in place, the parameter would take that decision.
    Hidden,
    /// The callee binds a name whose type holds a future ([W17]): its scope
    /// ends with the call, and put in place it would end with the scope
    /// around the decision, where a `give` between the two selects another
    /// alternative (Theorem 4, [T2]).
    Future,
}

impl std::fmt::Display for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let why = match self.reason {
            Reason::Recursive => "it reaches itself through decisions",
            Reason::ExitInBoundary => "it has an exit inside a boundary",
            Reason::RunIntoAsync => "it holds `run` and the decision is in an async control",
            Reason::Callable => "it takes a callable parameter",
            Reason::Future => "it binds a name whose type holds a future",
            Reason::Hidden => {
                "it decides on a control that a callable parameter of the caller names"
            }
        };
        write!(
            f,
            "the decision on `{}` at line {} of `{}` is kept: {why}",
            self.callee, self.line, self.holder
        )
    }
}

/// The names that one expansion makes: each begins with `stem`, which begins
/// no word of the program, followed by the number of a call or of a lifted
/// exit. A renamed name of a callee continues with `_` and the name; the
/// names that a call or a lift adds continue with a letter (`t`, `o`, `l`,
/// `e`, `v`, `u`), so that no two are equal.
struct Fresh {
    stem: String,
    next: usize,
}

impl Fresh {
    fn for_program(program: &Program) -> Fresh {
        let text = program.print();
        let words: BTreeSet<&str> = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|word| !word.is_empty())
            .collect();
        let mut stem = String::from("_exp");
        while words.iter().any(|word| word.starts_with(stem.as_str())) {
            stem.push('_');
        }
        Fresh { stem, next: 0 }
    }

    /// A number not given before, and the base of the names made with it.
    fn base(&mut self) -> String {
        let id = self.next;
        self.next += 1;
        format!("{}{id}", self.stem)
    }
}

/// Expands every decision on a defined control in `program` in place, but
/// those that [`expansion`] keeps.
pub fn expand(program: &Program) -> Result<Program, resolve::Error> {
    expansion(program).map(|expansion| expansion.program)
}

/// Expands every decision on a defined control in `program` in place, and
/// names the decisions it kept.
pub fn expansion(program: &Program) -> Result<Expansion, resolve::Error> {
    // Ensure the input program is well-resolved before expanding.
    let typed = resolve::resolve(program)?;
    // A callee that binds a name whose type holds a future is kept, as one
    // that reaches itself is (Theorem 4).
    let binds_future: HashSet<String> = typed
        .controls
        .iter()
        .filter(|control| {
            control
                .body
                .as_ref()
                .is_some_and(|body| body.vars.iter().any(|var| typed.holds_future(&var.ty)))
        })
        .map(|control| control.name.clone())
        .collect();

    let mut controls_by_name: HashMap<String, Control> = HashMap::new();
    let mut defined = Vec::new();
    for decl in &program.declarations {
        if let Declaration::Control(control) = decl {
            controls_by_name.insert(control.name.clone(), control.clone());
            if !control.external {
                defined.push(control.name.as_str());
            }
        }
    }
    // A control that reaches itself is left out of the controls that are put
    // in place, so the decisions that are expanded make no cycle, and each
    // round below puts in place bodies with fewer decisions to expand.
    let recursive = recursive_controls(&controls_by_name);

    let mut fresh = Fresh::for_program(program);
    // Expand defined controls iteratively until no defined control body contains
    // a decision on a defined control.
    let max_rounds = controls_by_name.len().max(1) + 1;
    for _ in 0..max_rounds {
        let mut snapshot = controls_by_name.clone();
        snapshot.retain(|name, _| !recursive.contains(name) && !binds_future.contains(name));
        let mut any_expanded = false;
        // Fresh names are visible in printed core. Allocate them in declaration
        // order in every round, independently of the lookup table's hash seed.
        for &name in &defined {
            let hidden = hidden_by(&controls_by_name[name], &controls_by_name);
            let visible = visible_to(&hidden, &snapshot);
            let control = controls_by_name.get_mut(name).expect("a defined control");
            if has_defined_call(&control.body, &visible, control.is_async) {
                control.body = expand_body(
                    &control.body,
                    &visible,
                    &program.declarations,
                    &mut fresh,
                    control.is_async,
                );
                any_expanded = true;
            }
        }
        if !any_expanded {
            break;
        }
    }

    // Now also expand any defined control calls inside named boundaries.
    let mut final_controls = controls_by_name.clone();
    final_controls.retain(|name, _| !recursive.contains(name) && !binds_future.contains(name));
    let mut declarations = Vec::new();
    for decl in &program.declarations {
        match decl {
            Declaration::Function(f) => declarations.push(Declaration::Function(f.clone())),
            Declaration::Control(c) => {
                declarations.push(Declaration::Control(controls_by_name[&c.name].clone()));
            }
            Declaration::Boundary(b) => {
                let mut nb = b.clone();
                if has_defined_call(&nb.body, &final_controls, nb.is_async) {
                    nb.body = expand_body(
                        &nb.body,
                        &final_controls,
                        &program.declarations,
                        &mut fresh,
                        nb.is_async,
                    );
                }
                if has_defined_call(&nb.contingency, &final_controls, false) {
                    nb.contingency = expand_body(
                        &nb.contingency,
                        &final_controls,
                        &program.declarations,
                        &mut fresh,
                        false,
                    );
                }
                declarations.push(Declaration::Boundary(nb));
            }
            // The expanded program has no policies and no behaviors: they were
            // checked before (Theorem 4).
            Declaration::Policy(_) | Declaration::Require(_) | Declaration::Behavior(_) => {}
            Declaration::Resource(resource) => {
                let mut resource = resource.clone();
                resource.keeps.clear();
                declarations.push(Declaration::Resource(resource));
            }
            other => declarations.push(other.clone()),
        }
    }
    let program = Program { declarations };
    let mut kept = Vec::new();
    for decl in &program.declarations {
        match decl {
            Declaration::Control(c) if !c.external => {
                kept_decisions(
                    &c.name,
                    &c.body,
                    c.is_async,
                    &controls_by_name,
                    &hidden_by(c, &controls_by_name),
                    &recursive,
                    &binds_future,
                    &mut kept,
                );
            }
            Declaration::Boundary(b) => {
                for (body, is_async) in [(&b.body, b.is_async), (&b.contingency, false)] {
                    kept_decisions(
                        &b.name,
                        body,
                        is_async,
                        &controls_by_name,
                        &[],
                        &recursive,
                        &binds_future,
                        &mut kept,
                    );
                }
            }
            _ => {}
        }
    }
    Ok(Expansion { program, kept })
}

/// The defined controls that reach themselves through the plain decisions
/// that would be expanded.
fn recursive_controls(controls: &HashMap<String, Control>) -> HashSet<String> {
    let mut callees: HashMap<&str, Vec<String>> = HashMap::new();
    for (name, control) in controls {
        if control.external {
            continue;
        }
        let mut out = Vec::new();
        let visible = visible_to(&hidden_by(control, controls), controls);
        decided_controls(&control.body, &visible, control.is_async, &mut out);
        callees.insert(name.as_str(), out);
    }
    let mut recursive = HashSet::new();
    for name in callees.keys() {
        let mut seen = HashSet::new();
        let mut stack: Vec<&str> = callees[name].iter().map(String::as_str).collect();
        while let Some(at) = stack.pop() {
            if at == *name {
                recursive.insert(name.to_string());
                break;
            }
            if seen.insert(at)
                && let Some(next) = callees.get(at)
            {
                stack.extend(next.iter().map(String::as_str));
            }
        }
    }
    recursive
}

/// The callees of the plain decisions in `statements` that would be expanded.
fn decided_controls(
    statements: &[Statement],
    controls: &HashMap<String, Control>,
    into_async: bool,
    out: &mut Vec<String>,
) {
    for stmt in statements {
        match &stmt.command {
            Command::Decide {
                mode: CallMode::Sync,
                operation,
                ..
            } if is_expandable_callee(controls, operation, into_async) => {
                out.push(operation.clone());
            }
            Command::Loop { body, .. } => decided_controls(body, controls, into_async, out),
            Command::Boundary {
                body, contingency, ..
            } => {
                decided_controls(body, controls, into_async, out);
                decided_controls(contingency, controls, into_async, out);
            }
            _ => {}
        }
    }
}

/// The plain decisions on defined controls left in `statements`, with the
/// reason each was kept.
#[allow(clippy::too_many_arguments)]
fn kept_decisions(
    holder: &str,
    statements: &[Statement],
    into_async: bool,
    controls: &HashMap<String, Control>,
    hidden: &[String],
    recursive: &HashSet<String>,
    binds_future: &HashSet<String>,
    kept: &mut Vec<Kept>,
) {
    for stmt in statements {
        match &stmt.command {
            Command::Decide {
                mode: CallMode::Sync,
                operation,
                ..
            } => {
                // A decision on a callable parameter of the holder.
                if hidden.contains(operation) {
                    continue;
                }
                let Some(callee) = controls
                    .get(operation)
                    .filter(|c| !c.external && !c.is_async)
                else {
                    continue;
                };
                let reason = if recursive.contains(operation) {
                    Reason::Recursive
                } else if binds_future.contains(operation) {
                    Reason::Future
                } else if has_exit_in_boundary(&callee.body) {
                    Reason::ExitInBoundary
                } else if into_async && contains_run(&callee.body) {
                    Reason::RunIntoAsync
                } else if takes_callable(callee) {
                    Reason::Callable
                } else if decides_on(&callee.body, hidden) {
                    Reason::Hidden
                } else {
                    unreachable!("the decision on `{operation}` in `{holder}` is expanded")
                };
                kept.push(Kept {
                    holder: holder.to_string(),
                    line: stmt.line,
                    callee: operation.clone(),
                    reason,
                });
            }
            Command::Loop { body, .. } => {
                kept_decisions(
                    holder,
                    body,
                    into_async,
                    controls,
                    hidden,
                    recursive,
                    binds_future,
                    kept,
                );
            }
            Command::Boundary {
                body, contingency, ..
            } => {
                for part in [body, contingency] {
                    kept_decisions(
                        holder,
                        part,
                        into_async,
                        controls,
                        hidden,
                        recursive,
                        binds_future,
                        kept,
                    );
                }
            }
            _ => {}
        }
    }
}

fn has_exit_in_stmts(statements: &[Statement]) -> bool {
    statements.iter().any(|stmt| match &stmt.command {
        Command::Exit { .. } => true,
        Command::Loop { body, .. } => has_exit_in_stmts(body),
        Command::Boundary {
            body, contingency, ..
        } => has_exit_in_stmts(body) || has_exit_in_stmts(contingency),
        _ => false,
    })
}

fn has_exit_in_boundary(statements: &[Statement]) -> bool {
    statements.iter().any(|stmt| match &stmt.command {
        Command::Boundary {
            body, contingency, ..
        } => has_exit_in_stmts(body) || has_exit_in_stmts(contingency),
        Command::Loop { body, .. } => has_exit_in_boundary(body),
        _ => false,
    })
}

/// Whether a plain decision on `operation`, in a control that is `async`
/// where `into_async` is set, is expanded.
fn is_expandable_callee(
    controls: &HashMap<String, Control>,
    operation: &str,
    into_async: bool,
) -> bool {
    controls.get(operation).is_some_and(|c| {
        !c.external
            && !c.is_async
            && !has_exit_in_boundary(&c.body)
            && !(into_async && contains_run(&c.body))
            && !takes_callable(c)
    })
}

/// Whether a control takes a callable parameter ([W14]).
fn takes_callable(control: &Control) -> bool {
    control
        .parameters
        .iter()
        .any(|parameter| matches!(parameter.ty, Type::Callable(_)))
}

/// The callable parameters of `control` that have the name of a control:
/// in its body a decision on such a name decides the parameter ([W14]).
fn hidden_by(control: &Control, controls: &HashMap<String, Control>) -> Vec<String> {
    control
        .parameters
        .iter()
        .filter(|parameter| {
            matches!(parameter.ty, Type::Callable(_)) && controls.contains_key(&parameter.name)
        })
        .map(|parameter| parameter.name.clone())
        .collect()
}

/// The controls of `controls` that a decision in a body where callable
/// parameters hide the controls `hidden` ([`hidden_by`], of every control of
/// the program) puts in place: neither a hidden one, nor one whose body
/// decides on a hidden name, where the parameter would take the decision
/// once the body is in place ([`Reason::Hidden`]).
fn visible_to<'c>(
    hidden: &[String],
    controls: &'c HashMap<String, Control>,
) -> Cow<'c, HashMap<String, Control>> {
    if hidden.is_empty() {
        return Cow::Borrowed(controls);
    }
    let mut visible = controls.clone();
    visible.retain(|name, callee| !hidden.contains(name) && !decides_on(&callee.body, hidden));
    Cow::Owned(visible)
}

/// Whether `statements` decide or capture an operation named in `names`.
fn decides_on(statements: &[Statement], names: &[String]) -> bool {
    statements.iter().any(|stmt| match &stmt.command {
        Command::Decide { operation, .. } | Command::Capture { operation, .. } => {
            names.contains(operation)
        }
        Command::Loop { body, .. } => decides_on(body, names),
        Command::Boundary {
            body, contingency, ..
        } => decides_on(body, names) || decides_on(contingency, names),
        _ => false,
    })
}

/// Whether `statements` contain `run`, as a decision or a capture.
fn contains_run(statements: &[Statement]) -> bool {
    statements.iter().any(|stmt| match &stmt.command {
        Command::Decide {
            mode: CallMode::Run,
            ..
        }
        | Command::Capture {
            mode: CallMode::Run,
            ..
        } => true,
        Command::Loop { body, .. } => contains_run(body),
        Command::Boundary {
            body, contingency, ..
        } => contains_run(body) || contains_run(contingency),
        _ => false,
    })
}

fn has_defined_call(
    statements: &[Statement],
    controls: &HashMap<String, Control>,
    into_async: bool,
) -> bool {
    for stmt in statements {
        match &stmt.command {
            Command::Decide {
                mode: CallMode::Sync,
                operation,
                ..
            } if is_expandable_callee(controls, operation, into_async) => {
                return true;
            }
            Command::Loop { body, .. } if has_defined_call(body, controls, into_async) => {
                return true;
            }
            Command::Boundary {
                body, contingency, ..
            } if has_defined_call(body, controls, into_async)
                || has_defined_call(contingency, controls, into_async) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

fn expand_body(
    statements: &[Statement],
    controls: &HashMap<String, Control>,
    decls: &[Declaration],
    fresh: &mut Fresh,
    into_async: bool,
) -> Vec<Statement> {
    let mut current: Vec<Statement> = statements
        .iter()
        .map(|stmt| match &stmt.command {
            Command::Loop {
                site,
                name,
                parameters,
                invariant,
                body,
                arms,
            } => Statement {
                selector: stmt.selector.clone(),
                command: Command::Loop {
                    site: site.clone(),
                    name: name.clone(),
                    parameters: parameters.clone(),
                    invariant: invariant.clone(),
                    body: expand_body(body, controls, decls, fresh, into_async),
                    arms: arms.clone(),
                },
                line: stmt.line,
            },
            Command::Boundary {
                site,
                body,
                captures,
                message,
                contingency,
            } => Statement {
                selector: stmt.selector.clone(),
                command: Command::Boundary {
                    site: site.clone(),
                    body: expand_body(body, controls, decls, fresh, into_async),
                    captures: captures.clone(),
                    message: message.clone(),
                    contingency: expand_body(contingency, controls, decls, fresh, into_async),
                },
                line: stmt.line,
            },
            _ => stmt.clone(),
        })
        .collect();

    let mut idx = 0usize;
    while idx < current.len() {
        let is_defined_decide = match &current[idx].command {
            Command::Decide {
                mode: CallMode::Sync,
                operation,
                ..
            } => is_expandable_callee(controls, operation, into_async),
            _ => false,
        };
        if !is_defined_decide {
            idx += 1;
            continue;
        }

        let call_stmt = current.remove(idx);
        let call_guard = call_stmt.selector;
        let call_line = call_stmt.line;
        let Command::Decide {
            site: call_site,
            mode: CallMode::Sync,
            operation,
            arguments,
            arms: caller_arms,
        } = call_stmt.command
        else {
            unreachable!();
        };

        let callee = &controls[&operation];

        let (inlined_stmts, alt_selectors, dead_vars) = inline_callee(
            callee,
            &call_guard,
            call_line,
            &arguments,
            &caller_arms,
            decls,
            fresh,
        );

        let mut count = inlined_stmts.len();
        for (offset, s) in inlined_stmts.into_iter().enumerate() {
            current.insert(idx + offset, s);
        }

        // Substitute `Selector::Atom(call_site, alt)` in all subsequent
        // statements of this body (and inside nested loops/boundaries that
        // follow), simplifying booleans and pruning unreachable `¬⊤` blocks.
        let mut alt_map = alt_selectors;
        for later in &mut current[(idx + count)..] {
            substitute_site_in_stmt(later, &call_site, &alt_map);
        }
        prune_dead_statements(&mut current, idx + count, &mut alt_map);

        // Emit `¬⊤ ▷ y_i : ty := default` only for unreachable alternative
        // payload vars that still appear referenced in surviving statements.
        let false_sel = Selector::Not(Box::new(Selector::Top));
        let mut dead_binds = Vec::new();
        for (raw_name, field_ty) in dead_vars {
            let (is_mut, clean_name) = match raw_name.strip_prefix('~') {
                Some(s) => (true, s.to_string()),
                None => (false, raw_name),
            };
            if is_var_used_in_stmts(&current[(idx + count)..], &clean_name)
                && let Some(def_val) = default_expr_for_decls(&field_ty, decls)
            {
                dead_binds.push(Statement {
                    selector: false_sel.clone(),
                    command: Command::Bind {
                        mutable: is_mut,
                        name: clean_name,
                        ty: Some(field_ty),
                        value: def_val,
                    },
                    line: call_line,
                });
            }
        }
        let dead_count = dead_binds.len();
        for (offset, s) in dead_binds.into_iter().enumerate() {
            current.insert(idx + count + offset, s);
        }
        count += dead_count;

        idx += count;
    }

    current
}

fn is_false_selector(sel: &Selector) -> bool {
    matches!(sel, Selector::Not(inner) if matches!(&**inner, Selector::Top))
}

fn simplify_selector(sel: Selector) -> Selector {
    match sel {
        Selector::Top | Selector::Atom(_, _) => sel,
        Selector::Not(inner) => match simplify_selector(*inner) {
            Selector::Top => Selector::Not(Box::new(Selector::Top)),
            Selector::Not(twice) => *twice,
            other => Selector::Not(Box::new(other)),
        },
        Selector::And(l, r) => {
            let sl = simplify_selector(*l);
            let sr = simplify_selector(*r);
            if is_false_selector(&sl) || is_false_selector(&sr) {
                Selector::Not(Box::new(Selector::Top))
            } else if matches!(sl, Selector::Top) {
                sr
            } else if matches!(sr, Selector::Top) {
                sl
            } else {
                Selector::And(Box::new(sl), Box::new(sr))
            }
        }
        Selector::Or(l, r) => {
            let sl = simplify_selector(*l);
            let sr = simplify_selector(*r);
            if matches!(sl, Selector::Top) || matches!(sr, Selector::Top) {
                Selector::Top
            } else if is_false_selector(&sl) {
                sr
            } else if is_false_selector(&sr) {
                sl
            } else {
                Selector::Or(Box::new(sl), Box::new(sr))
            }
        }
    }
}

fn collect_sites_in_command(command: &Command, out: &mut HashSet<String>) {
    match command {
        Command::Test { site, .. } | Command::Decide { site, .. } => {
            out.insert(site.clone());
        }
        Command::First { site, operands, .. } => {
            out.insert(site.clone());
            out.extend(operands.iter().map(|operand| operand.site.clone()));
        }
        Command::Loop { site, body, .. } => {
            out.insert(site.clone());
            for s in body {
                collect_sites_in_command(&s.command, out);
            }
        }
        Command::Boundary {
            site,
            body,
            contingency,
            ..
        } => {
            out.insert(site.clone());
            for s in body {
                collect_sites_in_command(&s.command, out);
            }
            for s in contingency {
                collect_sites_in_command(&s.command, out);
            }
        }
        _ => {}
    }
}

fn replace_sites_with_false(sel: Selector, dropped_sites: &HashSet<String>) -> Selector {
    let rewritten = match sel {
        Selector::Atom(ref site, _) if dropped_sites.contains(site) => {
            Selector::Not(Box::new(Selector::Top))
        }
        Selector::Not(inner) => {
            Selector::Not(Box::new(replace_sites_with_false(*inner, dropped_sites)))
        }
        Selector::And(l, r) => Selector::And(
            Box::new(replace_sites_with_false(*l, dropped_sites)),
            Box::new(replace_sites_with_false(*r, dropped_sites)),
        ),
        Selector::Or(l, r) => Selector::Or(
            Box::new(replace_sites_with_false(*l, dropped_sites)),
            Box::new(replace_sites_with_false(*r, dropped_sites)),
        ),
        other => other,
    };
    simplify_selector(rewritten)
}

fn prune_dead_statements(
    stmts: &mut Vec<Statement>,
    start_idx: usize,
    _alt_map: &mut HashMap<String, Selector>,
) {
    loop {
        let mut dropped_sites = HashSet::new();
        for stmt in &stmts[start_idx..] {
            if is_false_selector(&stmt.selector) {
                collect_sites_in_command(&stmt.command, &mut dropped_sites);
            }
        }
        let prev_len = stmts.len();
        let mut i = start_idx;
        while i < stmts.len() {
            if is_false_selector(&stmts[i].selector) {
                stmts.remove(i);
            } else {
                match &mut stmts[i].command {
                    Command::Loop { body, .. } => prune_dead_statements(body, 0, _alt_map),
                    Command::Boundary {
                        body, contingency, ..
                    } => {
                        prune_dead_statements(body, 0, _alt_map);
                        prune_dead_statements(contingency, 0, _alt_map);
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        if dropped_sites.is_empty() && stmts.len() == prev_len {
            break;
        }
        if dropped_sites.is_empty() {
            break;
        }
        for stmt in &mut stmts[start_idx..] {
            stmt.selector = replace_sites_with_false(stmt.selector.clone(), &dropped_sites);
        }
    }
}

fn expr_to_place(expr: &Expr) -> Option<Place> {
    let inner = match expr {
        Expr::Borrow(_, p) => &**p,
        other => other,
    };
    match inner {
        Expr::Name(root) => Some(Place {
            root: root.clone(),
            steps: Vec::new(),
        }),
        Expr::Field(base, field) => {
            let mut place = expr_to_place(base)?;
            place.steps.push(PlaceStep::Field(field.clone()));
            Some(place)
        }
        Expr::Index(base, idx) => {
            let mut place = expr_to_place(base)?;
            place.steps.push(PlaceStep::Index((**idx).clone()));
            Some(place)
        }
        _ => None,
    }
}

fn collect_old_uses(expr: &Expr, len_old: &mut HashSet<String>, val_old: &mut HashSet<String>) {
    match expr {
        Expr::Len(inner) => {
            if let Expr::Old(name) = &**inner {
                len_old.insert(name.clone());
            } else {
                collect_old_uses(inner, len_old, val_old);
            }
        }
        Expr::Old(name) => {
            val_old.insert(name.clone());
        }
        Expr::Unary(_, e)
        | Expr::Move(e)
        | Expr::Borrow(_, e)
        | Expr::Field(e, _)
        | Expr::Clone(e)
        | Expr::Box(e) => collect_old_uses(e, len_old, val_old),
        Expr::Binary(_, l, r) | Expr::Index(l, r) => {
            collect_old_uses(l, len_old, val_old);
            collect_old_uses(r, len_old, val_old);
        }
        Expr::Cond(_, c, l, r) | Expr::Slice(c, l, r) => {
            collect_old_uses(c, len_old, val_old);
            collect_old_uses(l, len_old, val_old);
            collect_old_uses(r, len_old, val_old);
        }
        Expr::Lambda(_, body) => collect_old_uses(body, len_old, val_old),
        Expr::Call(_, args)
        | Expr::Struct(_, args)
        | Expr::Variant(_, _, args)
        | Expr::Vector(args) => {
            for a in args {
                collect_old_uses(a, len_old, val_old);
            }
        }
        Expr::Integer(_)
        | Expr::Float(_)
        | Expr::Boolean(_)
        | Expr::String(_)
        | Expr::Name(_)
        | Expr::EmptyMap
        | Expr::TasksEmpty(_)
        | Expr::Count(_) => {}
    }
}

fn is_copy_type_syntax(ty: &Type, decls: &[Declaration]) -> bool {
    match ty {
        Type::Bool | Type::Int(_) | Type::Ref(BorrowMode::Shared, _) => true,
        Type::Named(name) => decls.iter().any(|d| match d {
            Declaration::Struct(s) if s.name == *name => s.is_copy,
            Declaration::Variant(v) if v.name == *name => v.is_copy,
            _ => false,
        }),
        _ => false,
    }
}

fn expr_lends_syntax(expr: &Expr, decls: &[Declaration]) -> bool {
    match expr {
        Expr::Borrow(_, _) => true,
        Expr::Move(inner) => expr_lends_syntax(inner, decls),
        Expr::Struct(name, fields) => {
            let is_view = decls
                .iter()
                .any(|d| matches!(d, Declaration::Struct(s) if s.name == *name && s.is_view));
            is_view && fields.iter().any(|f| expr_lends_syntax(f, decls))
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn inline_callee(
    callee: &Control,
    call_guard: &Selector,
    call_line: u32,
    arguments: &[Expr],
    caller_arms: &[Arm],
    decls: &[Declaration],
    fresh: &mut Fresh,
) -> (
    Vec<Statement>,
    HashMap<String, Selector>,
    Vec<(String, Type)>,
) {
    // 1. Lift any `Command::Exit` inside loops of `callee` to the top level of
    //    `callee.body`.
    let lifted_body = lift_exits_in_body(&callee.body, &callee.contract, decls, fresh);

    // 2. Build injective renamings for all variables (including borrow and view
    //    parameters), sites, and loop names in `lifted_body` and
    //    `callee.parameters`.
    let mut var_names = HashSet::new();
    let mut site_names = HashSet::new();
    let mut loop_names = HashSet::new();
    let mut exc_params = HashSet::new();
    for param in &callee.parameters {
        var_names.insert(param.name.clone());
        if matches!(param.ty, Type::Ref(BorrowMode::Exclusive, _)) {
            exc_params.insert(param.name.clone());
        }
    }
    collect_callee_names(
        &lifted_body,
        &mut var_names,
        &mut site_names,
        &mut loop_names,
    );

    let base = fresh.base();
    let prefix = format!("{base}_");
    let var_map: HashMap<String, String> = var_names
        .into_iter()
        .map(|v| (v.clone(), format!("{prefix}{v}")))
        .collect();
    let site_map: HashMap<String, String> = site_names
        .into_iter()
        .map(|s| (s.clone(), format!("{prefix}{s}")))
        .collect();
    let loop_map: HashMap<String, String> = loop_names
        .into_iter()
        .map(|l| (l.clone(), format!("{prefix}{l}")))
        .collect();

    let mut out = Vec::new();

    // Detect `old(param)` and `len(old(param))` in `callee.contract`.
    let mut len_old_params = HashSet::new();
    let mut val_old_params = HashSet::new();
    for alt in &callee.contract {
        if let Some(cond) = &alt.condition {
            collect_old_uses(cond, &mut len_old_params, &mut val_old_params);
        }
    }

    // 3. Evaluate & bind parameters in `[E-Operands]` order: non-lending first
    //    (including owned temp materialization for non-place `&τ` rvalues),
    //    then lending operands (and `&` borrows of those temps), then
    //    `old(...)` snapshots through the local exclusive borrow parameters.
    let mut rvalue_temps: HashMap<String, String> = HashMap::new();
    for (param, arg_expr) in callee.parameters.iter().zip(arguments) {
        if expr_lends_syntax(arg_expr, decls) {
            continue;
        }
        if let Type::Ref(BorrowMode::Shared, inner_ty) = &param.ty
            && expr_to_place(arg_expr).is_none()
        {
            let tmp_name = format!("{base}t_{}", param.name);
            out.push(Statement {
                selector: call_guard.clone(),
                command: Command::Bind {
                    mutable: false,
                    name: tmp_name.clone(),
                    ty: Some((**inner_ty).clone()),
                    value: arg_expr.clone(),
                },
                line: call_line,
            });
            rvalue_temps.insert(param.name.clone(), tmp_name);
        } else {
            out.push(Statement {
                selector: call_guard.clone(),
                command: Command::Bind {
                    mutable: false,
                    name: var_map[&param.name].clone(),
                    ty: Some(param.ty.clone()),
                    value: arg_expr.clone(),
                },
                line: call_line,
            });
        }
    }
    for (param, arg_expr) in callee.parameters.iter().zip(arguments) {
        if expr_lends_syntax(arg_expr, decls) {
            out.push(Statement {
                selector: call_guard.clone(),
                command: Command::Bind {
                    mutable: false,
                    name: var_map[&param.name].clone(),
                    ty: Some(param.ty.clone()),
                    value: arg_expr.clone(),
                },
                line: call_line,
            });
        } else if let Some(tmp_name) = rvalue_temps.get(&param.name) {
            out.push(Statement {
                selector: call_guard.clone(),
                command: Command::Bind {
                    mutable: false,
                    name: var_map[&param.name].clone(),
                    ty: Some(param.ty.clone()),
                    value: Expr::Borrow(BorrowMode::Shared, Box::new(Expr::Name(tmp_name.clone()))),
                },
                line: call_line,
            });
        }
    }
    for param in &callee.parameters {
        if let Type::Ref(BorrowMode::Exclusive, inner_ty) = &param.ty {
            let p_var = &var_map[&param.name];
            if len_old_params.contains(&param.name) {
                out.push(Statement {
                    selector: call_guard.clone(),
                    command: Command::Bind {
                        mutable: false,
                        name: format!("{base}l_{}", param.name),
                        ty: Some(Type::Int(IntType::Usize)),
                        value: Expr::Len(Box::new(Expr::Name(p_var.clone()))),
                    },
                    line: call_line,
                });
            }
            if val_old_params.contains(&param.name) {
                let snap_val = if is_copy_type_syntax(inner_ty, decls) {
                    Expr::Name(p_var.clone())
                } else {
                    Expr::Clone(Box::new(Expr::Name(p_var.clone())))
                };
                out.push(Statement {
                    selector: call_guard.clone(),
                    command: Command::Bind {
                        mutable: false,
                        name: format!("{base}o_{}", param.name),
                        ty: Some((**inner_ty).clone()),
                        value: snap_val,
                    },
                    line: call_line,
                });
            }
        }
    }

    // 4. If `callee` has a precondition `⊢ φ`, emit it as an obligation on
    //    `call_guard` so `[P3]` is preserved as `[P1]`.
    if let Some(pre) = &callee.precondition {
        let mut renamed_pre = pre.clone();
        subst_and_rename_expr(&mut renamed_pre, &var_map, None);
        out.push(Statement {
            selector: call_guard.clone(),
            command: Command::Oblige(renamed_pre),
            line: call_line,
        });
    }

    // 5. Walk top-level statements of `lifted_body`, tracking relative
    //    selectors on which `callee` has already terminated.
    let mut terminated: Vec<Selector> = Vec::new();
    let mut alt_reach: HashMap<String, Vec<Selector>> = HashMap::new();
    for alt in &callee.contract {
        alt_reach.insert(alt.name.clone(), Vec::new());
    }

    let renamed_exclusive: HashSet<String> = exc_params
        .iter()
        .map(|param| var_map[param].clone())
        .collect();
    for stmt in &lifted_body {
        let mut rel_sel = stmt.selector.clone();
        rename_selector(&mut rel_sel, &site_map);
        let active = simplify_selector(build_active_selector(call_guard, &terminated, &rel_sel));

        match &stmt.command {
            Command::Exit {
                alternative,
                payload,
            } => {
                let contract_alt = callee
                    .contract
                    .iter()
                    .find(|a| &a.name == alternative)
                    .expect("a contract alternative");
                let caller_arm = caller_arms
                    .iter()
                    .find(|a| &a.alternative == alternative)
                    .expect("a caller arm");

                let renamed_payload: Vec<Expr> = payload
                    .iter()
                    .map(|e| {
                        let mut c = e.clone();
                        subst_and_rename_expr(&mut c, &var_map, None);
                        c
                    })
                    .collect();

                // Bind the caller's arm variables `[~]y_i : field.ty := val_i`
                // on `active` in `[E-Operands]` order (non-lending before lending).
                let emit_arm_bind = |out: &mut Vec<Statement>,
                                     y_raw: &str,
                                     field_param: &crate::syntax::Parameter,
                                     val_expr: &Expr| {
                    let (y_mut, y_clean) = match y_raw.strip_prefix('~') {
                        Some(s) => (true, s.to_string()),
                        None => (false, y_raw.to_string()),
                    };
                    out.push(Statement {
                        selector: active.clone(),
                        command: Command::Bind {
                            mutable: y_mut,
                            name: y_clean,
                            ty: Some(field_param.ty.clone()),
                            value: val_expr.clone(),
                        },
                        line: call_line,
                    });
                };
                for ((y_raw, field_param), val_expr) in caller_arm
                    .names
                    .iter()
                    .zip(&contract_alt.fields)
                    .zip(&renamed_payload)
                {
                    if !expr_lends_syntax(val_expr, decls) {
                        emit_arm_bind(&mut out, y_raw, field_param, val_expr);
                    }
                }
                for ((y_raw, field_param), val_expr) in caller_arm
                    .names
                    .iter()
                    .zip(&contract_alt.fields)
                    .zip(&renamed_payload)
                {
                    if expr_lends_syntax(val_expr, decls) {
                        emit_arm_bind(&mut out, y_raw, field_param, val_expr);
                    }
                }

                // If the contract alternative has `⇐ cond`, check it as an
                // obligation on `active` (`[P4]` -> `[P1]`), resolving `old(y)`.
                if let Some(cond) = &contract_alt.condition {
                    let mut cond_map = var_map.clone();
                    for (field_param, y_raw) in contract_alt.fields.iter().zip(&caller_arm.names) {
                        let clean = y_raw.strip_prefix('~').unwrap_or(y_raw).to_string();
                        cond_map.insert(field_param.name.clone(), clean);
                    }
                    let mut renamed_cond = cond.clone();
                    subst_and_rename_expr(&mut renamed_cond, &cond_map, Some((&exc_params, &base)));
                    out.push(Statement {
                        selector: active.clone(),
                        command: Command::Oblige(renamed_cond),
                        line: call_line,
                    });
                }

                alt_reach
                    .get_mut(alternative)
                    .expect("known alternative")
                    .push(active);
                terminated.push(rel_sel);
            }
            Command::Impossible => {
                out.push(Statement {
                    selector: active,
                    command: Command::Impossible,
                    line: call_line,
                });
                terminated.push(rel_sel);
            }
            Command::Fault { .. }
            | Command::Terminate(_)
            | Command::Escalate
            | Command::Recover { .. } => {
                let renamed_cmd = rename_command(&stmt.command, &var_map, &site_map, &loop_map);
                out.push(Statement {
                    selector: active,
                    command: renamed_cmd,
                    line: call_line,
                });
                terminated.push(rel_sel);
            }
            other => {
                let mut renamed_cmd = rename_command(other, &var_map, &site_map, &loop_map);
                reborrow_exclusive_operands(&mut renamed_cmd, &renamed_exclusive);
                if let Command::Loop { arms, .. } = &renamed_cmd
                    && arms.is_empty()
                {
                    terminated.push(rel_sel);
                }
                out.push(Statement {
                    selector: active,
                    command: renamed_cmd,
                    line: call_line,
                });
            }
        }
    }

    // 6. Collect exit selectors for every alternative and note dead arm variables
    //    that may need default bindings after dead-statement pruning.
    let false_sel = Selector::Not(Box::new(Selector::Top));
    let mut alt_selectors = HashMap::new();
    let mut dead_vars = Vec::new();
    for contract_alt in &callee.contract {
        let reaches = &alt_reach[&contract_alt.name];
        if reaches.is_empty() {
            if let Some(caller_arm) = caller_arms
                .iter()
                .find(|a| a.alternative == contract_alt.name)
            {
                for (y_name, field_param) in caller_arm.names.iter().zip(&contract_alt.fields) {
                    dead_vars.push((y_name.clone(), field_param.ty.clone()));
                }
            }
            alt_selectors.insert(contract_alt.name.clone(), false_sel.clone());
        } else {
            let mut iter = reaches.iter().cloned();
            let first = iter.next().unwrap();
            let disj = iter.fold(first, |acc, s| Selector::Or(Box::new(acc), Box::new(s)));
            alt_selectors.insert(contract_alt.name.clone(), disj);
        }
    }

    (out, alt_selectors, dead_vars)
}

/// An operand of an operation that moves an exclusive borrow parameter of the
/// callee becomes a reborrow of it. A run does not tell the two apart, and
/// the parameter then stays available to the end of the body put in place,
/// where the conditions of the contract read it, as they read the parameter
/// of the callee's activation at its completion ([E-Exit]). Before, the
/// obligation of such a condition read a moved name ([O2]).
fn reborrow_exclusive_operands(command: &mut Command, names: &HashSet<String>) {
    match command {
        Command::Decide { arguments, .. } | Command::Capture { arguments, .. } => {
            for argument in arguments {
                let moved = match argument {
                    Expr::Name(name) => Some(name.clone()),
                    Expr::Move(inner) => match &**inner {
                        Expr::Name(name) => Some(name.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(name) = moved.filter(|name| names.contains(name)) {
                    *argument = Expr::Borrow(BorrowMode::Exclusive, Box::new(Expr::Name(name)));
                }
            }
        }
        Command::Loop { body, .. } => {
            for stmt in body {
                reborrow_exclusive_operands(&mut stmt.command, names);
            }
        }
        Command::Boundary {
            body, contingency, ..
        } => {
            for stmt in body.iter_mut().chain(contingency.iter_mut()) {
                reborrow_exclusive_operands(&mut stmt.command, names);
            }
        }
        _ => {}
    }
}

fn default_expr_for_decls(ty: &Type, decls: &[Declaration]) -> Option<Expr> {
    match ty {
        Type::Bool => Some(Expr::Boolean(false)),
        Type::Int(_) => Some(Expr::Integer(Int::from_u64(0))),
        Type::String => Some(Expr::String(String::new())),
        Type::Vector(_) => Some(Expr::Vector(Vec::new())),
        Type::Map(_, _) => Some(Expr::EmptyMap),
        Type::Named(name) => {
            for d in decls {
                match d {
                    Declaration::Struct(s) if s.name == *name => {
                        let fields: Option<Vec<Expr>> = s
                            .fields
                            .iter()
                            .map(|f| default_expr_for_decls(&f.ty, decls))
                            .collect();
                        return fields.map(|fs| Expr::Struct(name.clone(), fs));
                    }
                    Declaration::Variant(v) if v.name == *name => {
                        let ctor = v.constructors.first()?;
                        let fields: Option<Vec<Expr>> = ctor
                            .fields
                            .iter()
                            .map(|f| default_expr_for_decls(&f.ty, decls))
                            .collect();
                        return fields.map(|fs| Expr::Variant(name.clone(), ctor.name.clone(), fs));
                    }
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}

fn is_var_used_in_expr(expr: &Expr, name: &str) -> bool {
    match expr {
        Expr::Name(n) | Expr::Old(n) => n == name,
        Expr::Unary(_, e)
        | Expr::Move(e)
        | Expr::Borrow(_, e)
        | Expr::Field(e, _)
        | Expr::Len(e)
        | Expr::Clone(e)
        | Expr::Box(e) => is_var_used_in_expr(e, name),
        Expr::Binary(_, l, r) | Expr::Index(l, r) => {
            is_var_used_in_expr(l, name) || is_var_used_in_expr(r, name)
        }
        Expr::Cond(_, c, l, r) | Expr::Slice(c, l, r) => {
            is_var_used_in_expr(c, name)
                || is_var_used_in_expr(l, name)
                || is_var_used_in_expr(r, name)
        }
        Expr::Lambda(parameters, body) => {
            !parameters.iter().any(|parameter| parameter == name) && is_var_used_in_expr(body, name)
        }
        Expr::Call(_, args)
        | Expr::Struct(_, args)
        | Expr::Variant(_, _, args)
        | Expr::Vector(args) => args.iter().any(|a| is_var_used_in_expr(a, name)),
        Expr::Integer(_)
        | Expr::Float(_)
        | Expr::Boolean(_)
        | Expr::String(_)
        | Expr::EmptyMap
        | Expr::TasksEmpty(_)
        | Expr::Count(_) => false,
    }
}

fn is_var_used_in_place(place: &Place, name: &str) -> bool {
    place.root == name
        || place.steps.iter().any(|step| match step {
            PlaceStep::Field(_) => false,
            PlaceStep::Index(e) => is_var_used_in_expr(e, name),
        })
}

fn is_var_used_in_stmts(stmts: &[Statement], name: &str) -> bool {
    stmts.iter().any(|stmt| match &stmt.command {
        Command::Bind { value, .. } | Command::Unpack { value, .. } => {
            is_var_used_in_expr(value, name)
        }
        Command::Assign {
            name: target,
            value,
        } => target == name || is_var_used_in_expr(value, name),
        Command::AssignPlace { target, value } => {
            is_var_used_in_place(target, name) || is_var_used_in_expr(value, name)
        }
        Command::Oblige(e) | Command::Test { condition: e, .. } => is_var_used_in_expr(e, name),
        Command::Capture { arguments, .. }
        | Command::Decide { arguments, .. }
        | Command::Supervise { arguments, .. }
        | Command::Again { arguments, .. } => {
            arguments.iter().any(|a| is_var_used_in_expr(a, name))
        }
        Command::Spawn { arguments, set, .. } => {
            set == name || arguments.iter().any(|a| is_var_used_in_expr(a, name))
        }
        Command::Cancel { set } => set == name,
        Command::First { operands, .. } => operands.iter().any(|operand| {
            (operand.mode == CallMode::AwaitNext && operand.operation == name)
                || operand
                    .arguments
                    .iter()
                    .any(|a| is_var_used_in_expr(a, name))
        }),
        Command::Leave { payload, .. } | Command::Exit { payload, .. } => {
            payload.iter().any(|a| is_var_used_in_expr(a, name))
        }
        Command::Loop {
            parameters,
            invariant,
            body,
            ..
        } => {
            parameters
                .iter()
                .any(|p| is_var_used_in_expr(&p.initial, name))
                || invariant
                    .as_ref()
                    .is_some_and(|i| is_var_used_in_expr(i, name))
                || is_var_used_in_stmts(body, name)
        }
        Command::Boundary {
            body,
            captures,
            contingency,
            ..
        } => {
            captures.iter().any(|c| c == name)
                || is_var_used_in_stmts(body, name)
                || is_var_used_in_stmts(contingency, name)
        }
        Command::Fault { message, .. } => is_var_used_in_expr(message, name),
        Command::Terminate(Some(e)) => is_var_used_in_expr(e, name),
        Command::Terminate(None)
        | Command::Impossible
        | Command::Escalate
        | Command::Recover { .. } => false,
    })
}

/// Lifts any `Command::Exit` inside any `Command::Loop` of `statements` out to
/// the top level of `statements`.
fn lift_exits_in_body(
    statements: &[Statement],
    contract: &[Alternative],
    decls: &[Declaration],
    fresh: &mut Fresh,
) -> Vec<Statement> {
    let mut out = Vec::new();
    for stmt in statements {
        match &stmt.command {
            Command::Loop {
                site,
                name,
                parameters,
                invariant,
                body,
                arms,
            } => {
                // First lift exits inside any nested loops of `body`.
                let inner_lifted = lift_exits_in_body(body, contract, decls, fresh);
                let mut new_loop_body = Vec::new();
                let mut new_arms = arms.clone();
                let mut post_exits: Vec<(String, String, Vec<String>)> = Vec::new();

                for inner_stmt in inner_lifted {
                    if let Command::Exit {
                        alternative,
                        payload,
                    } = inner_stmt.command
                    {
                        let contract_alt = contract
                            .iter()
                            .find(|a| a.name == alternative)
                            .expect("a contract alternative");
                        let lift = fresh.base();
                        let lift_alt = format!("{lift}e");

                        let items: Vec<(usize, Expr, &crate::syntax::Parameter)> = payload
                            .into_iter()
                            .zip(&contract_alt.fields)
                            .enumerate()
                            .map(|(field_idx, (expr, field_param))| (field_idx, expr, field_param))
                            .collect();
                        let mut leave_payload = Vec::with_capacity(items.len());
                        let mut arm_vars = Vec::with_capacity(items.len());
                        for (field_idx, _, _) in &items {
                            leave_payload.push(Expr::Name(format!("{lift}v_{field_idx}")));
                            arm_vars.push(format!("{lift}u_{field_idx}"));
                        }
                        // Bind the lifted values in `[E-Operands]` order (non-lending before lending).
                        for &(field_idx, ref expr, field_param) in &items {
                            if !expr_lends_syntax(expr, decls) {
                                new_loop_body.push(Statement {
                                    selector: inner_stmt.selector.clone(),
                                    command: Command::Bind {
                                        mutable: false,
                                        name: format!("{lift}v_{field_idx}"),
                                        ty: Some(field_param.ty.clone()),
                                        value: expr.clone(),
                                    },
                                    line: inner_stmt.line,
                                });
                            }
                        }
                        for (field_idx, expr, field_param) in items {
                            if expr_lends_syntax(&expr, decls) {
                                new_loop_body.push(Statement {
                                    selector: inner_stmt.selector.clone(),
                                    command: Command::Bind {
                                        mutable: false,
                                        name: format!("{lift}v_{field_idx}"),
                                        ty: Some(field_param.ty.clone()),
                                        value: expr,
                                    },
                                    line: inner_stmt.line,
                                });
                            }
                        }
                        new_loop_body.push(Statement {
                            selector: inner_stmt.selector,
                            command: Command::Leave {
                                alternative: lift_alt.clone(),
                                payload: leave_payload,
                            },
                            line: inner_stmt.line,
                        });
                        new_arms.push(Arm {
                            alternative: lift_alt.clone(),
                            names: arm_vars.clone(),
                        });
                        post_exits.push((lift_alt, alternative, arm_vars));
                    } else {
                        new_loop_body.push(inner_stmt);
                    }
                }

                out.push(Statement {
                    selector: stmt.selector.clone(),
                    command: Command::Loop {
                        site: site.clone(),
                        name: name.clone(),
                        parameters: parameters.clone(),
                        invariant: invariant.clone(),
                        body: new_loop_body,
                        arms: new_arms,
                    },
                    line: stmt.line,
                });

                for (lift_alt, orig_alt, arm_vars) in post_exits {
                    out.push(Statement {
                        selector: Selector::Atom(site.clone(), lift_alt),
                        command: Command::Exit {
                            alternative: orig_alt,
                            payload: arm_vars.into_iter().map(Expr::Name).collect(),
                        },
                        line: stmt.line,
                    });
                }
            }
            Command::Boundary {
                site,
                body,
                captures,
                message,
                contingency,
            } => {
                out.push(Statement {
                    selector: stmt.selector.clone(),
                    command: Command::Boundary {
                        site: site.clone(),
                        body: lift_exits_in_body(body, contract, decls, fresh),
                        captures: captures.clone(),
                        message: message.clone(),
                        contingency: lift_exits_in_body(contingency, contract, decls, fresh),
                    },
                    line: stmt.line,
                });
            }
            _ => out.push(stmt.clone()),
        }
    }
    out
}

fn build_active_selector(
    call_guard: &Selector,
    terminated: &[Selector],
    rel_sel: &Selector,
) -> Selector {
    let mut acc = call_guard.clone();
    for term in terminated {
        let not_term = match term {
            Selector::Top => Selector::Not(Box::new(Selector::Top)),
            other => Selector::Not(Box::new(other.clone())),
        };
        acc = and_sel(acc, not_term);
    }
    and_sel(acc, rel_sel.clone())
}

fn and_sel(left: Selector, right: Selector) -> Selector {
    match (&left, &right) {
        (Selector::Top, _) => right,
        (_, Selector::Top) => left,
        _ => Selector::And(Box::new(left), Box::new(right)),
    }
}

fn strip_tilde(name: &str) -> String {
    name.strip_prefix('~').unwrap_or(name).to_string()
}

fn collect_callee_names(
    statements: &[Statement],
    vars: &mut HashSet<String>,
    sites: &mut HashSet<String>,
    loops: &mut HashSet<String>,
) {
    for stmt in statements {
        match &stmt.command {
            Command::Bind { name, .. }
            | Command::Capture { name, .. }
            | Command::Assign { name, .. } => {
                vars.insert(strip_tilde(name));
            }
            Command::Unpack { names, .. } => {
                for n in names {
                    vars.insert(strip_tilde(n));
                }
            }
            Command::Test { site, .. } => {
                sites.insert(site.clone());
            }
            Command::Decide { site, arms, .. } => {
                sites.insert(site.clone());
                for arm in arms {
                    for v in &arm.names {
                        vars.insert(strip_tilde(v));
                    }
                }
            }
            // A callee put in place is not `async`, and the program was
            // resolved before it was expanded: [W10] keeps the form out of
            // the body of a callee.
            Command::First { .. } => {
                unreachable!("an `await first` in the body of a callee put in place")
            }
            Command::Loop {
                site,
                name,
                parameters,
                body,
                arms,
                ..
            } => {
                sites.insert(site.clone());
                loops.insert(name.clone());
                for p in parameters {
                    vars.insert(strip_tilde(&p.name));
                }
                for arm in arms {
                    for v in &arm.names {
                        vars.insert(strip_tilde(v));
                    }
                }
                collect_callee_names(body, vars, sites, loops);
            }
            Command::Boundary {
                site,
                body,
                message,
                contingency,
                ..
            } => {
                sites.insert(site.clone());
                if let Some(m) = message {
                    vars.insert(strip_tilde(m));
                }
                collect_callee_names(body, vars, sites, loops);
                collect_callee_names(contingency, vars, sites, loops);
            }
            _ => {}
        }
    }
}

fn rename_selector(selector: &mut Selector, site_map: &HashMap<String, String>) {
    match selector {
        Selector::Top => {}
        Selector::Atom(site, _) => {
            if let Some(new_site) = site_map.get(site) {
                *site = new_site.clone();
            }
        }
        Selector::Not(inner) => rename_selector(inner, site_map),
        Selector::And(l, r) | Selector::Or(l, r) => {
            rename_selector(l, site_map);
            rename_selector(r, site_map);
        }
    }
}

fn subst_and_rename_expr(
    expr: &mut Expr,
    var_map: &HashMap<String, String>,
    old_exc: Option<(&HashSet<String>, &str)>,
) {
    match expr {
        Expr::Integer(_)
        | Expr::Float(_)
        | Expr::Boolean(_)
        | Expr::String(_)
        | Expr::EmptyMap
        | Expr::TasksEmpty(_) => {}
        Expr::Count(name) => {
            if let Some(new_name) = var_map.get(name) {
                *name = new_name.clone();
            }
        }
        Expr::Len(inner) => {
            if let Expr::Old(name) = &**inner
                && let Some((exc_params, base)) = old_exc
                && exc_params.contains(name)
            {
                *expr = Expr::Name(format!("{base}l_{name}"));
                return;
            }
            subst_and_rename_expr(inner, var_map, old_exc);
        }
        Expr::Old(name) => {
            if let Some((exc_params, base)) = old_exc
                && exc_params.contains(name)
            {
                *expr = Expr::Name(format!("{base}o_{name}"));
                return;
            }
            if let Some(new_name) = var_map.get(name) {
                *name = new_name.clone();
            }
        }
        Expr::Name(name) => {
            if let Some(new_name) = var_map.get(name) {
                *name = new_name.clone();
            }
        }
        Expr::Unary(_, inner)
        | Expr::Move(inner)
        | Expr::Borrow(_, inner)
        | Expr::Field(inner, _)
        | Expr::Clone(inner)
        | Expr::Box(inner) => subst_and_rename_expr(inner, var_map, old_exc),
        Expr::Binary(_, l, r) | Expr::Index(l, r) => {
            subst_and_rename_expr(l, var_map, old_exc);
            subst_and_rename_expr(r, var_map, old_exc);
        }
        Expr::Cond(_, c, l, r) | Expr::Slice(c, l, r) => {
            subst_and_rename_expr(c, var_map, old_exc);
            subst_and_rename_expr(l, var_map, old_exc);
            subst_and_rename_expr(r, var_map, old_exc);
        }
        // The parameters of a lambda are its own names ([W15]).
        Expr::Lambda(parameters, body) => {
            let outer: HashMap<String, String> = var_map
                .iter()
                .filter(|(name, _)| !parameters.contains(name))
                .map(|(name, renamed)| (name.clone(), renamed.clone()))
                .collect();
            subst_and_rename_expr(body, &outer, old_exc);
        }
        Expr::Call(_, args)
        | Expr::Struct(_, args)
        | Expr::Variant(_, _, args)
        | Expr::Vector(args) => {
            for arg in args {
                subst_and_rename_expr(arg, var_map, old_exc);
            }
        }
    }
}

fn rename_place(place: &Place, var_map: &HashMap<String, String>) -> Place {
    let root = var_map
        .get(&place.root)
        .cloned()
        .unwrap_or_else(|| place.root.clone());
    let mut new_steps = Vec::with_capacity(place.steps.len());
    for step in &place.steps {
        match step {
            PlaceStep::Field(f) => new_steps.push(PlaceStep::Field(f.clone())),
            PlaceStep::Index(idx) => {
                let mut e = idx.clone();
                subst_and_rename_expr(&mut e, var_map, None);
                new_steps.push(PlaceStep::Index(e));
            }
        }
    }
    Place {
        root,
        steps: new_steps,
    }
}

fn rename_arm_name(raw: &str, var_map: &HashMap<String, String>) -> String {
    if let Some(stripped) = raw.strip_prefix('~') {
        let mapped = var_map
            .get(stripped)
            .cloned()
            .unwrap_or_else(|| stripped.to_string());
        format!("~{mapped}")
    } else {
        var_map.get(raw).cloned().unwrap_or_else(|| raw.to_string())
    }
}

fn rename_command(
    command: &Command,
    var_map: &HashMap<String, String>,
    site_map: &HashMap<String, String>,
    loop_map: &HashMap<String, String>,
) -> Command {
    match command {
        Command::Bind {
            mutable,
            name,
            ty,
            value,
        } => {
            let mut v = value.clone();
            subst_and_rename_expr(&mut v, var_map, None);
            Command::Bind {
                mutable: *mutable,
                name: var_map.get(name).cloned().unwrap_or_else(|| name.clone()),
                ty: ty.clone(),
                value: v,
            }
        }
        Command::Unpack {
            struct_name,
            names,
            value,
        } => {
            let mut v = value.clone();
            subst_and_rename_expr(&mut v, var_map, None);
            Command::Unpack {
                struct_name: struct_name.clone(),
                names: names
                    .iter()
                    .map(|n| var_map.get(n).cloned().unwrap_or_else(|| n.clone()))
                    .collect(),
                value: v,
            }
        }
        Command::Capture {
            mutable,
            name,
            ty,
            mode,
            operation,
            arguments,
        } => Command::Capture {
            mutable: *mutable,
            name: var_map.get(name).cloned().unwrap_or_else(|| name.clone()),
            ty: ty.clone(),
            mode: *mode,
            operation: operation.clone(),
            arguments: arguments
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect(),
        },
        Command::Assign { name, value } => {
            let mut v = value.clone();
            subst_and_rename_expr(&mut v, var_map, None);
            Command::Assign {
                name: var_map.get(name).cloned().unwrap_or_else(|| name.clone()),
                value: v,
            }
        }
        Command::AssignPlace { target, value } => {
            let mut v = value.clone();
            subst_and_rename_expr(&mut v, var_map, None);
            Command::AssignPlace {
                target: rename_place(target, var_map),
                value: v,
            }
        }
        Command::Oblige(formula) => {
            let mut f = formula.clone();
            subst_and_rename_expr(&mut f, var_map, None);
            Command::Oblige(f)
        }
        Command::Test { site, condition } => {
            let mut c = condition.clone();
            subst_and_rename_expr(&mut c, var_map, None);
            Command::Test {
                site: site_map.get(site).cloned().unwrap_or_else(|| site.clone()),
                condition: c,
            }
        }
        Command::Decide {
            site,
            mode,
            operation,
            arguments,
            arms,
        } => {
            let new_args = arguments
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect();
            let new_arms = arms
                .iter()
                .map(|arm| Arm {
                    alternative: arm.alternative.clone(),
                    names: arm
                        .names
                        .iter()
                        .map(|n| rename_arm_name(n, var_map))
                        .collect(),
                })
                .collect();
            Command::Decide {
                site: site_map.get(site).cloned().unwrap_or_else(|| site.clone()),
                mode: *mode,
                operation: operation.clone(),
                arguments: new_args,
                arms: new_arms,
            }
        }
        Command::First {
            site,
            operands,
            arms,
        } => Command::First {
            site: site_map.get(site).cloned().unwrap_or_else(|| site.clone()),
            operands: operands
                .iter()
                .map(|operand| FirstOperand {
                    site: site_map
                        .get(&operand.site)
                        .cloned()
                        .unwrap_or_else(|| operand.site.clone()),
                    mode: operand.mode,
                    // The set of `next` is a name.
                    operation: if operand.mode == CallMode::AwaitNext {
                        var_map
                            .get(&operand.operation)
                            .cloned()
                            .unwrap_or_else(|| operand.operation.clone())
                    } else {
                        operand.operation.clone()
                    },
                    arguments: operand
                        .arguments
                        .iter()
                        .map(|a| {
                            let mut c = a.clone();
                            subst_and_rename_expr(&mut c, var_map, None);
                            c
                        })
                        .collect(),
                    arms: operand
                        .arms
                        .iter()
                        .map(|arm| Arm {
                            alternative: arm.alternative.clone(),
                            names: arm
                                .names
                                .iter()
                                .map(|n| rename_arm_name(n, var_map))
                                .collect(),
                        })
                        .collect(),
                })
                .collect(),
            arms: arms.clone(),
        },
        Command::Spawn {
            control,
            arguments,
            set,
        } => Command::Spawn {
            control: control.clone(),
            arguments: arguments
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect(),
            set: var_map.get(set).cloned().unwrap_or_else(|| set.clone()),
        },
        Command::Cancel { set } => Command::Cancel {
            set: var_map.get(set).cloned().unwrap_or_else(|| set.clone()),
        },
        Command::Loop {
            site,
            name,
            parameters,
            invariant,
            body,
            arms,
        } => {
            let new_params = parameters
                .iter()
                .map(|p| {
                    let mut init = p.initial.clone();
                    subst_and_rename_expr(&mut init, var_map, None);
                    LoopParameter {
                        mutable: p.mutable,
                        name: var_map
                            .get(&p.name)
                            .cloned()
                            .unwrap_or_else(|| p.name.clone()),
                        ty: p.ty.clone(),
                        initial: init,
                    }
                })
                .collect();
            let new_inv = invariant.as_ref().map(|inv| {
                let mut c = inv.clone();
                subst_and_rename_expr(&mut c, var_map, None);
                c
            });
            let new_body = body
                .iter()
                .map(|s| {
                    let mut sel = s.selector.clone();
                    rename_selector(&mut sel, site_map);
                    Statement {
                        selector: sel,
                        command: rename_command(&s.command, var_map, site_map, loop_map),
                        line: s.line,
                    }
                })
                .collect();
            let new_arms = arms
                .iter()
                .map(|arm| Arm {
                    alternative: arm.alternative.clone(),
                    names: arm
                        .names
                        .iter()
                        .map(|n| rename_arm_name(n, var_map))
                        .collect(),
                })
                .collect();
            Command::Loop {
                site: site_map.get(site).cloned().unwrap_or_else(|| site.clone()),
                name: loop_map.get(name).cloned().unwrap_or_else(|| name.clone()),
                parameters: new_params,
                invariant: new_inv,
                body: new_body,
                arms: new_arms,
            }
        }
        Command::Boundary {
            site,
            body,
            captures,
            message,
            contingency,
        } => {
            let new_body = body
                .iter()
                .map(|s| {
                    let mut sel = s.selector.clone();
                    rename_selector(&mut sel, site_map);
                    Statement {
                        selector: sel,
                        command: rename_command(&s.command, var_map, site_map, loop_map),
                        line: s.line,
                    }
                })
                .collect();
            let new_contingency = contingency
                .iter()
                .map(|s| {
                    let mut sel = s.selector.clone();
                    rename_selector(&mut sel, site_map);
                    Statement {
                        selector: sel,
                        command: rename_command(&s.command, var_map, site_map, loop_map),
                        line: s.line,
                    }
                })
                .collect();
            Command::Boundary {
                site: site_map.get(site).cloned().unwrap_or_else(|| site.clone()),
                body: new_body,
                captures: captures
                    .iter()
                    .map(|c| var_map.get(c).cloned().unwrap_or_else(|| c.clone()))
                    .collect(),
                message: message
                    .as_ref()
                    .map(|m| var_map.get(m).cloned().unwrap_or_else(|| m.clone())),
                contingency: new_contingency,
            }
        }
        Command::Supervise {
            boundary,
            arguments,
        } => Command::Supervise {
            boundary: boundary.clone(),
            arguments: arguments
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect(),
        },
        Command::Again { name, arguments } => Command::Again {
            name: loop_map.get(name).cloned().unwrap_or_else(|| name.clone()),
            arguments: arguments
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect(),
        },
        Command::Leave {
            alternative,
            payload,
        } => Command::Leave {
            alternative: alternative.clone(),
            payload: payload
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect(),
        },
        Command::Exit {
            alternative,
            payload,
        } => Command::Exit {
            alternative: alternative.clone(),
            payload: payload
                .iter()
                .map(|a| {
                    let mut c = a.clone();
                    subst_and_rename_expr(&mut c, var_map, None);
                    c
                })
                .collect(),
        },
        Command::Fault { message, assumed } => {
            let mut m = message.clone();
            subst_and_rename_expr(&mut m, var_map, None);
            Command::Fault {
                message: m,
                assumed: *assumed,
            }
        }
        Command::Terminate(status) => Command::Terminate(status.as_ref().map(|e| {
            let mut c = e.clone();
            subst_and_rename_expr(&mut c, var_map, None);
            c
        })),
        Command::Escalate => Command::Escalate,
        Command::Recover { loop_name } => Command::Recover {
            loop_name: loop_map
                .get(loop_name)
                .cloned()
                .unwrap_or_else(|| loop_name.clone()),
        },
        Command::Impossible => Command::Impossible,
    }
}

fn substitute_site_in_stmt(
    stmt: &mut Statement,
    site: &str,
    alt_selectors: &HashMap<String, Selector>,
) {
    stmt.selector = simplify_selector(substitute_site_in_selector(
        &stmt.selector,
        site,
        alt_selectors,
    ));
    match &mut stmt.command {
        Command::Loop { body, .. } => {
            for child in body {
                substitute_site_in_stmt(child, site, alt_selectors);
            }
        }
        Command::Boundary {
            body, contingency, ..
        } => {
            for child in body {
                substitute_site_in_stmt(child, site, alt_selectors);
            }
            for child in contingency {
                substitute_site_in_stmt(child, site, alt_selectors);
            }
        }
        _ => {}
    }
}

fn substitute_site_in_selector(
    selector: &Selector,
    site: &str,
    alt_selectors: &HashMap<String, Selector>,
) -> Selector {
    match selector {
        Selector::Top => Selector::Top,
        Selector::Atom(s, alt) => {
            if s == site {
                alt_selectors
                    .get(alt)
                    .cloned()
                    .unwrap_or_else(|| Selector::Not(Box::new(Selector::Top)))
            } else {
                Selector::Atom(s.clone(), alt.clone())
            }
        }
        Selector::Not(inner) => Selector::Not(Box::new(substitute_site_in_selector(
            inner,
            site,
            alt_selectors,
        ))),
        Selector::And(l, r) => Selector::And(
            Box::new(substitute_site_in_selector(l, site, alt_selectors)),
            Box::new(substitute_site_in_selector(r, site, alt_selectors)),
        ),
        Selector::Or(l, r) => Selector::Or(
            Box::new(substitute_site_in_selector(l, site, alt_selectors)),
            Box::new(substitute_site_in_selector(r, site, alt_selectors)),
        ),
    }
}
