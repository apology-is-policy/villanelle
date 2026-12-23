//! Phase 4: The typed LLVM IR and C ABI backend (`docs/redesign-plan.md` Phase 4;
//! `docs/v2/core.md` section 9, `[R1]`–`[R5]`).
//!
//! Compiles a checked [`typed::Program`] directly to textual LLVM IR (and C ABI
//! declarations for `extern` host adapters, `on fault release` hooks, and
//! public controls) under the erased semantics:
//!
//! - **[R1]** Every variable slot holds its flat native representation (`i1`,
//!   integers, `ptr` resources/borrows, `%vn2.string`, `%vn2.vec`, `%vn2.map`,
//!   `%vn2.struct.*`, `%vn2.variant.*`, `%vn2.outcome.*`). There are no dynamic
//!   value wrappers, no moved marks, and no borrow tags.
//! - **[R2]** `⊢` (`Oblige`), loop invariants, preconditions, outcome
//!   conditions `⇐`, and effect allowances emit zero code. Arithmetic and
//!   indexing (`v[i]`) are unchecked machine operations. `⊥` (`Impossible`) and
//!   decision arms guarded by `⊥` emit `unreachable`.
//! - **[R3]** Only `(site, alternative)` atoms mentioned in some reachable
//!   selector or runtime destruction/fault-release condition allocate an `i1`
//!   history bit.
//! - **[R4], [R5]** At assignments, loop transitions (`↑`, `□`, `recover`),
//!   exits (`■`), lexical boundaries, and fault unwinding, live owned slots are
//!   destroyed (`Drop`) and `on fault release` resources are released strictly
//!   from the static formulas of `erased::layout` (`D(x) ∧ ¬M(x)`) over
//!   history bits, with zero runtime moved flags. The formulas of a statement
//!   cover the names of the bodies around it, so every scope that ends at a
//!   statement is ended by the formulas of that statement.

mod as_text;
mod cycles;
mod first;
mod guarded_merge;
mod host_wait;
mod links;
mod loops;
mod root_cancel;
mod tasks;
mod text_join;
mod text_step;
mod text_view;
mod text_view_abi;

use crate::erased;
use crate::host::{Answer, Completion};
use crate::int::Int;
use crate::oracle::{Config, Event, HOST_SCOPE, RuntimePlace, RuntimeStep, Value};
use crate::script;
use crate::typed::{
    Arithmetic, BodyId, BorrowMode, BoundaryId, BuiltinOp, Choice, Command, Comparison, Control,
    ControlBody, ControlId, Expr, Float, FloatType, Function, FunctionId, IntType, Kind, Operation,
    Overflow, Parameter, Place, PlaceStep, Program, Selector, SiteId, Type, VarId, VarRef,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::process::Command as ProcessCommand;
use std::sync::atomic::{AtomicU64, Ordering};

pub use cycles::{Unit, units_in_cycles};

/// The identifier that the name of a declaration has in the symbols of the
/// module and of its C interface (`vn2_call_<name>`, `vn2_struct_<name>`, ...):
/// a letter, a digit or `_` of ASCII stays as it is, and any other character
/// is written `_`, its code point in lowercase hexadecimal, and `_`. The name
/// of an instance, `pair⟨u32⟩`, is so `pair_27e8_u32_27e9_` (oracle section
/// 16.19); a name of the core text is itself.
pub fn symbol_name(name: &str) -> std::borrow::Cow<'_, str> {
    if name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return std::borrow::Cow::Borrowed(name);
    }
    let mut out = String::with_capacity(name.len() + 8);
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            let _ = write!(out, "_{:x}_", u32::from(c));
        }
    }
    std::borrow::Cow::Owned(out)
}

/// A surface decision can need a name that the C caller has
/// never seen. Keep the original interface on declarations,
/// their instances and any map accessors that use their types.
fn interface_symbol<'a>(program: &'a Program, name: &'a str) -> std::borrow::Cow<'a, str> {
    symbol_name(
        program
            .interface_names
            .get(name)
            .map_or(name, String::as_str),
    )
}

/// Refuses a program in which two controls, structs, variants, outcome types
/// or resources would have one identifier by [`symbol_name`], since their
/// symbols would be one symbol.
pub fn check_symbol_names(program: &Program) -> Result<(), String> {
    fn distinct<'a>(
        program: &Program,
        kind: &str,
        names: impl Iterator<Item = &'a str>,
    ) -> Result<(), String> {
        let mut seen: HashMap<String, &str> = HashMap::new();
        for name in names {
            let symbol = interface_symbol(program, name).into_owned();
            if let Some(other) = seen.insert(symbol.clone(), name) {
                return Err(format!(
                    "the {kind} `{other}` and `{name}` have one symbol name, `{symbol}`"
                ));
            }
        }
        Ok(())
    }
    distinct(
        program,
        "controls",
        program.controls.iter().map(|c| c.name.as_str()),
    )?;
    distinct(
        program,
        "structs",
        program.structs.iter().map(|s| s.name.as_str()),
    )?;
    distinct(
        program,
        "variants",
        program.variants.iter().map(|v| v.name.as_str()),
    )?;
    distinct(
        program,
        "outcome types",
        program.outcomes.iter().map(|o| o.name.as_str()),
    )?;
    distinct(
        program,
        "resources",
        program.resources.iter().map(|r| r.name.as_str()),
    )?;
    // The accessor functions of two maps of the C interface would be one
    // function (oracle section 16.46).
    let mut seen: HashMap<String, String> = HashMap::new();
    for (k, v) in c_map_types(program) {
        let prefix = map_accessor_prefix(program, &k, &v);
        let ty = Type::Map(Box::new(k), Box::new(v)).to_string();
        if let Some(other) = seen.insert(prefix.clone(), ty.clone()) {
            return Err(format!(
                "the maps `{other}` and `{ty}` have one name of their accessor functions, `{prefix}`"
            ));
        }
    }
    Ok(())
}

/// The words of C (C11 and C23), which are no names of a C program.
const C_WORDS: &[&str] = &[
    "alignas",
    "alignof",
    "auto",
    "bool",
    "break",
    "case",
    "char",
    "const",
    "constexpr",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "false",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "nullptr",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_assert",
    "struct",
    "switch",
    "thread_local",
    "true",
    "typedef",
    "typeof",
    "typeof_unqual",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
];

/// The name in the C interface of a field of a struct or of a parameter of a
/// control (oracle section 16.22). A name of the core is a word of ASCII
/// letters, digits and `_`, and is written as it is but for three kinds of
/// name that C does not take as a name of the program there. A name that
/// begins with `_`, which C reserves or an implementation may use
/// (`__attribute__`, `_Bool`), is written after `vn2` (`vn2__x`, `vn2_Y`); a
/// word of C (`default`) and a name of capitals, digits and `_`, the spelling
/// of a macro (`NULL`, `SIZE_MAX`, `VN2_FAULT`), are written with `_` after
/// them. Two names that still meet are refused by [`check_c_names`].
pub fn c_name(name: &str) -> std::borrow::Cow<'_, str> {
    let bytes = name.as_bytes();
    let macro_like =
        bytes.iter().any(u8::is_ascii_uppercase) && !bytes.iter().any(u8::is_ascii_lowercase);
    if name.starts_with('_') {
        std::borrow::Cow::Owned(format!("vn2{name}"))
    } else if C_WORDS.contains(&name) || macro_like {
        std::borrow::Cow::Owned(format!("{name}_"))
    } else {
        std::borrow::Cow::Borrowed(name)
    }
}

/// The macros that every header of [`emit_c_header`] may define beside the
/// tag constants of the controls.
const HEADER_MACROS: &[&str] = &[
    "VN2_RUNTIME_TYPES_DEFINED",
    "VN2_FAULT",
    "VN2_TERMINATED",
    "VN2_VEC_TAIL",
];

/// Refuses a program whose C interface would name two things alike (review
/// finding RB16): two fields of a struct, or two parameters of the entry of a
/// control (its own, by [`c_name`], and the slots of its results,
/// `out_<alternative index>_<alternative>_<field index>`, `out_fault` and
/// `out_terminated`), or two tag constants `VN2_<CONTROL>_<ALTERNATIVE>`,
/// which are written in capitals, or one of them and a macro of the header
/// itself. `vn2 emit-c` asks it before [`emit_c_header`]; the module itself
/// does not depend on these names.
pub fn check_c_names(program: &Program) -> Result<(), String> {
    for s in &program.structs {
        let mut seen: HashMap<String, &str> = HashMap::new();
        for f in &s.fields {
            let c = c_name(&f.name).into_owned();
            if let Some(other) = seen.insert(c.clone(), &f.name) {
                return Err(format!(
                    "the fields `{other}` and `{}` of the struct `{}` have one name in C, `{c}`",
                    f.name, s.name
                ));
            }
        }
    }
    let term_tys = compute_control_terminate_tys(program);
    let mut constants: HashMap<String, String> = HEADER_MACROS
        .iter()
        .map(|m| (m.to_string(), format!("the header's own `{m}`")))
        .collect();
    let mut add_constant = |constant: String, what: String| {
        if let Some(other) = constants.insert(constant.clone(), what.clone()) {
            return Err(format!(
                "{other} and {what} are one macro of C, `{constant}`"
            ));
        }
        Ok(())
    };
    for (cid, control) in program.controls.iter().enumerate() {
        if control.takes_callable() {
            continue;
        }
        let mut seen: HashMap<String, String> = HashMap::new();
        let mut slots: Vec<(String, String)> = control
            .parameters
            .iter()
            .map(|p| {
                (
                    c_name(&p.name).into_owned(),
                    format!("the parameter `{}`", p.name),
                )
            })
            .collect();
        for (alt_idx, alt) in control.contract.iter().enumerate() {
            for field_idx in 0..alt.fields.len() {
                slots.push((
                    format!("out_{alt_idx}_{}_{field_idx}", alt.name),
                    format!("the slot of the field {field_idx} of `{}`", alt.name),
                ));
            }
        }
        if control.faults {
            slots.push(("out_fault".to_string(), "the slot of the fault".to_string()));
        }
        if term_tys[cid].is_some() {
            slots.push((
                "out_terminated".to_string(),
                "the slot of `terminate`".to_string(),
            ));
        }
        for (c, what) in slots {
            if let Some(other) = seen.insert(c.clone(), what.clone()) {
                return Err(format!(
                    "{other} and {what} of `{}` have one name in C, `{c}`",
                    control.name
                ));
            }
        }
        let upper_ctrl = interface_symbol(program, &control.name).to_ascii_uppercase();
        for alt in &control.contract {
            let upper_alt = alt.name.to_ascii_uppercase();
            let constant = format!("VN2_{upper_ctrl}_{upper_alt}");
            let what = format!("the constant of `{}`'s `{}`", control.name, alt.name);
            add_constant(constant, what)?;
            if program
                .process_statuses
                .get(&control.name)
                .is_some_and(|s| s.contains_key(&alt.name))
            {
                add_constant(
                    format!("VN2_STATUS_{upper_ctrl}_{upper_alt}"),
                    format!("the process status of `{}`'s `{}`", control.name, alt.name),
                )?;
            }
        }
    }
    Ok(())
}

/// A single native test run specification for [`run_native_batch`].
#[derive(Clone, Debug)]
pub struct NativeRunSpec {
    pub entry: String,
    pub arguments: Vec<Value>,
    pub arithmetic: bool,
    /// Ready-task indices offered by the host, then zero after the script ends.
    pub turns: Vec<usize>,
    /// Pending-operation indices, then selection by the next scripted answer.
    pub waiting: Vec<usize>,
    /// First scheduling turn at which the host requests cancellation of the active root.
    pub cancel_at_turn: Option<u64>,
    /// The largest length of a collection and count of a set that a step
    /// may make in the run, where the script gives one; `usize.max`
    /// otherwise ([E-Exhaust], `Config::capacity`).
    pub capacity: Option<u64>,
    /// In the native harness only: the request for storage of the run,
    /// counted from 0, that the host refuses ([E-Exhaust], at the host's
    /// choice), where a test gives one. The oracle counts no allocations, so
    /// such a run is held against the trace of the run without it.
    pub refusal: Option<u64>,
    pub answers: Vec<(String, Answer)>,
    /// What the run is to leave behind the borrows among its arguments
    /// where it ends `done` or `faulted`, in the order of
    /// [`crate::oracle::lent`], where the maker of the run states it (core,
    /// section 6.11). A compiled run that leaves another list ends
    /// `Undefined`, as one that does not free what it allocated does.
    pub leaves: Option<Vec<Value>>,
}

impl NativeRunSpec {
    /// This run, held to what `run`, the oracle's execution of it, leaves
    /// behind the borrows among its arguments. A place whose value has
    /// moved states nothing, and then neither does the run.
    pub fn held_to(mut self, run: &crate::oracle::Run) -> Self {
        self.leaves = run.left.iter().cloned().collect();
        self
    }

    /// The configuration of the oracle for this run at `usize_bits`: the
    /// greatest `usize` of the width and the capacity of the run.
    pub fn config(&self, usize_bits: u32) -> Config {
        Config {
            capacity: self.capacity.map(Int::from_u64),
            ..Config::with_usize_bits(usize_bits)
        }
    }
}

// ---------------------------------------------------------------------------
// Static history-bit plan ([R2], [R3], [R4], [R5])
// ---------------------------------------------------------------------------

struct HistoryPlan {
    bit: Vec<Vec<Option<usize>>>,
    bits: usize,
    own: Vec<Vec<usize>>,
    avail_at: Vec<Vec<Vec<Option<Selector>>>>,
    /// [O6](b): the bit that a `□` sets, by its body and position, where a
    /// formula asks which `□` ended the loop.
    leave_bit: HashMap<(BodyId, usize), usize>,
    /// [F5]: the bit that a statement of the work of a boundary sets when a
    /// fault occurs at it, by its body and position, where a formula asks
    /// at which statement the work faulted.
    fault_bit: HashMap<(BodyId, usize), usize>,
    /// The names that read the message of a fault without owning it: the
    /// message of a contingency that no statement consumes. No scope ends
    /// them.
    borrowed: Vec<bool>,
    stmt_sel: Vec<Vec<Selector>>,
    stmt_next: Vec<Vec<String>>,
    skip_target: Vec<Vec<String>>,
    branch_targets: Vec<Vec<Option<Vec<String>>>>,
}

/// The operands of the statements `↑ ℓ` of `body` whose loop ℓ is the body
/// `target` that compute a value from parameters of ℓ that are not `~` (so no
/// statement of the loop changes them, [W8]) and literals only, by the body
/// and position of the `↑` and the position of the operand. Computed at the
/// entry of ℓ's body, which comes before every `↑ ℓ`, such an operand has the
/// value it would have at the `↑`, and it neither traps nor allocates
/// (`cheap`). LLVM sinks an operand computed in the block before the `↑`
/// into the block of the `↑`, but not one computed at the entry: the block
/// of the `↑` then holds only the stores of the parameters and the branch
/// back, which LLVM folds into the block before it, so the latch of the loop
/// exits and LLVM leaves the loop as written instead of rotating it, as it
/// leaves the loops of Rust's iterators. A loop that ends at a test on its
/// first turn then ends by falling through, not by a taken branch (review
/// RB6, `owned_fold`).
fn loop_invariant_operands(
    body: &ControlBody,
    target: BodyId,
) -> Vec<((BodyId, usize, usize), &Expr)> {
    let Some(head) = &body.bodies[target].head else {
        return Vec::new();
    };
    let fixed = |var: VarId| head.parameters.contains(&var) && !body.vars[var].mutable;
    let mut out = Vec::new();
    for (b_id, each) in body.bodies.iter().enumerate() {
        for (s_idx, stmt) in each.statements.iter().enumerate() {
            let Command::Again {
                body: aimed,
                arguments,
            } = &stmt.command
            else {
                continue;
            };
            if *aimed != target {
                continue;
            }
            for (position, operand) in arguments.iter().enumerate() {
                if computes(operand) && cheap(operand, &fixed) {
                    out.push(((b_id, s_idx, position), operand));
                }
            }
        }
    }
    out
}

/// Whether `expr` is more than a name or a literal: whether it computes.
fn computes(expr: &Expr) -> bool {
    !matches!(
        expr,
        Expr::Boolean(_) | Expr::Integer(..) | Expr::UsizeMax | Expr::Var(..) | Expr::Move(..)
    )
}

/// A scalar computed from the names that `fixed` accepts and literals, by
/// arithmetic that neither traps nor calls: no division or remainder, no
/// element, no call.
fn cheap(expr: &Expr, fixed: &dyn Fn(VarId) -> bool) -> bool {
    let scalar = |ty: &Type| matches!(ty, Type::Int(_) | Type::Bool);
    match expr {
        Expr::Boolean(_) | Expr::Integer(..) | Expr::UsizeMax => true,
        Expr::Var(VarRef::Local(var), ty) => scalar(ty) && fixed(*var),
        Expr::Negate(inner, _) | Expr::Convert(inner, _) | Expr::Not(inner) => cheap(inner, fixed),
        Expr::Total(_, _, left, right, _) => cheap(left, fixed) && cheap(right, fixed),
        Expr::Arithmetic(op, left, right, _) => {
            matches!(
                op,
                Arithmetic::Add | Arithmetic::Subtract | Arithmetic::Multiply
            ) && cheap(left, fixed)
                && cheap(right, fixed)
        }
        Expr::Compare(_, left, right) => {
            scalar(&left.ty()) && cheap(left, fixed) && cheap(right, fixed)
        }
        Expr::And(left, right) | Expr::Or(left, right) => cheap(left, fixed) && cheap(right, fixed),
        Expr::Cond(_, condition, chosen, other, ty) => {
            scalar(ty) && cheap(condition, fixed) && cheap(chosen, fixed) && cheap(other, fixed)
        }
        _ => false,
    }
}

fn mentions_site(sel: &Selector, site: SiteId) -> bool {
    match sel {
        Selector::Top => false,
        Selector::Atom(s, _) => *s == site,
        Selector::Not(inner) => mentions_site(inner, site),
        Selector::And(l, r) | Selector::Or(l, r) => {
            mentions_site(l, site) || mentions_site(r, site)
        }
    }
}

fn extract_site_arm(
    sel: &Selector,
    site: SiteId,
    allow_not_arm0: bool,
) -> Option<(usize, Selector)> {
    match sel {
        Selector::Atom(s, arm) if *s == site => Some((*arm, Selector::Top)),
        Selector::Not(inner) if allow_not_arm0 => match &**inner {
            Selector::Atom(s, 0) if *s == site => Some((1, Selector::Top)),
            _ => None,
        },
        Selector::And(l, r) => {
            if let Some((arm, lrem)) = extract_site_arm(l, site, allow_not_arm0)
                && !mentions_site(r, site)
            {
                let rem = if matches!(lrem, Selector::Top) {
                    (**r).clone()
                } else {
                    Selector::And(Box::new(lrem), r.clone())
                };
                return Some((arm, rem));
            }
            if let Some((arm, rrem)) = extract_site_arm(r, site, allow_not_arm0)
                && !mentions_site(l, site)
            {
                let rem = if matches!(rrem, Selector::Top) {
                    (**l).clone()
                } else {
                    Selector::And(l.clone(), Box::new(rrem))
                };
                return Some((arm, rem));
            }
            None
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn plan_structured_flow(
    b_id: BodyId,
    stmts: &[crate::typed::Statement],
    indices: &[usize],
    after_lbl: &str,
    stmt_sel: &mut [Selector],
    stmt_next: &mut [String],
    skip_target: &mut [String],
    branch_targets: &mut [Option<Vec<String>>],
) {
    let mut pos = 0;
    while pos < indices.len() {
        let s_idx = indices[pos];
        let default_next = if pos + 1 < indices.len() {
            format!("b{b_id}_s{}", indices[pos + 1])
        } else {
            after_lbl.to_string()
        };

        let branch_info = match &stmts[s_idx].command {
            Command::Decide { site, arms, .. } => Some((*site, arms.len(), false)),
            Command::Test { site, .. } => Some((*site, 2, true)),
            _ => None,
        };

        if let Some((site, num_arms, is_test)) = branch_info {
            let allow_not_arm0 = is_test && matches!(stmt_sel[s_idx], Selector::Top);
            let mut end = pos + 1;
            let mut matches_in_span: Vec<(usize, usize, Selector)> = Vec::new();
            while end < indices.len() {
                let k = indices[end];
                if matches!(stmts[k].command, Command::Oblige(_)) {
                    end += 1;
                    continue;
                }
                if let Some((arm_idx, rem)) = extract_site_arm(&stmt_sel[k], site, allow_not_arm0)
                    && arm_idx < num_arms
                {
                    matches_in_span.push((k, arm_idx, rem));
                    end += 1;
                } else {
                    break;
                }
            }

            let mut arm_buckets: Vec<Vec<usize>> = vec![Vec::new(); num_arms];
            for &(k, arm_idx, _) in &matches_in_span {
                arm_buckets[arm_idx].push(k);
            }

            // For `Command::Test`, only collapse into a direct structured branch
            // when both arms have statements (preserving single-arm guard
            // semantics and tests). For `Command::Decide`, collapse whenever any
            // arm has statements in the immediately following span.
            let should_collapse = if is_test {
                !arm_buckets[0].is_empty() && !arm_buckets[1].is_empty()
            } else {
                !matches_in_span.is_empty()
            };

            if should_collapse {
                let span_after = if end < indices.len() {
                    format!("b{b_id}_s{}", indices[end])
                } else {
                    after_lbl.to_string()
                };
                for (k, _, rem) in matches_in_span {
                    stmt_sel[k] = rem;
                }
                let mut targets = Vec::with_capacity(num_arms);
                for bucket in &arm_buckets {
                    if let Some(&first_k) = bucket.first() {
                        targets.push(format!("b{b_id}_s{first_k}"));
                        plan_structured_flow(
                            b_id,
                            stmts,
                            bucket,
                            &span_after,
                            stmt_sel,
                            stmt_next,
                            skip_target,
                            branch_targets,
                        );
                    } else {
                        targets.push(span_after.clone());
                    }
                }
                stmt_next[s_idx] = span_after.clone();
                skip_target[s_idx] = span_after;
                branch_targets[s_idx] = Some(targets);
                pos = end;
                continue;
            }
        }

        stmt_next[s_idx] = default_next.clone();
        skip_target[s_idx] = default_next;
        pos += 1;
    }
}

fn mention(selector: &Selector, plan: &mut HistoryPlan) {
    match selector {
        Selector::Top => {}
        Selector::Atom(site, alternative) => {
            // The atoms of the `□` statements of a loop and of the
            // statements of a boundary that fault follow the alternatives
            // of their site.
            if plan.bit[*site].len() <= *alternative {
                plan.bit[*site].resize(*alternative + 1, None);
            }
            if plan.bit[*site][*alternative].is_none() {
                plan.bit[*site][*alternative] = Some(plan.bits);
                plan.bits += 1;
            }
        }
        Selector::Not(inner) => mention(inner, plan),
        Selector::And(left, right) | Selector::Or(left, right) => {
            mention(left, plan);
            mention(right, plan);
        }
    }
}

fn simplify_selector(sel: Selector) -> Selector {
    fn is_false(s: &Selector) -> bool {
        matches!(s, Selector::Not(inner) if matches!(&**inner, Selector::Top))
    }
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
            if is_false(&sl) || is_false(&sr) {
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
            } else if is_false(&sl) {
                sr
            } else if is_false(&sr) {
                sl
            } else {
                Selector::Or(Box::new(sl), Box::new(sr))
            }
        }
    }
}

fn simplify_opt_selector(sel: Option<&Selector>) -> Option<Selector> {
    let raw = sel?;
    let simp = simplify_selector(raw.clone());
    if matches!(&simp, Selector::Not(inner) if matches!(&**inner, Selector::Top)) {
        None
    } else {
        Some(simp)
    }
}

/// Whether `expr` is a name or a component of one: what it reads stays where
/// it is. Any other value read is a temporary ([E-Temp]).
fn rooted_in_name(expr: &Expr) -> bool {
    match expr {
        Expr::Var(..) => true,
        Expr::Field(base, ..) | Expr::Index(base, ..) | Expr::Unbox(base, _) => {
            rooted_in_name(base)
        }
        _ => false,
    }
}

/// Compiled code is emitted for the closed program (section 4.3 of the
/// core), in which no control that is emitted takes a callable parameter
/// and no expression calls one ([`crate::closing`]).
fn closed_away() -> ! {
    unreachable!("compiled code is emitted for the closed program")
}

/// Whether a control is in the C interface, as an entry `vn2_call_<name>`
/// that a host may call or as an operation of the host. A control that
/// takes a callable is not: it runs as its instances (section 4.3 of the
/// core). Nor is one whose signature holds an end of a link: it starts no
/// execution ([W17], core section 8), and no extern control has one. So no
/// host holds a promise or a future, and no declaration of the C header
/// holds one (oracle section 16.231).
pub fn in_the_c_interface(program: &Program, control: &Control) -> bool {
    !control.takes_callable()
        && !control
            .parameters
            .iter()
            .any(|parameter| program.link_end_occurs(&parameter.ty))
        && !control
            .contract
            .iter()
            .flat_map(|alternative| &alternative.fields)
            .any(|field| program.link_end_occurs(&field.ty))
}

/// Whether a declared type has a field or a payload that holds an end of a
/// link. No signature of the C interface names such a type
/// ([`in_the_c_interface`]), and the header leaves it out.
fn holds_a_link(program: &Program, fields: &[Parameter]) -> bool {
    fields
        .iter()
        .any(|field| program.link_end_occurs(&field.ty))
}

/// No declaration of the C header holds a promise or a future
/// ([`in_the_c_interface`], [`holds_a_link`]).
fn no_link_in_the_header() -> ! {
    unreachable!("no declaration of the C header holds a promise or a future ([W17])")
}

fn needs_drop(program: &Program, ty: &Type) -> bool {
    match ty {
        // A promise is an obligation: no scope that ends otherwise than by
        // a fault or a stop holds one ([O5]), and those release it
        // (`needs_runtime_cleanup`). A future leaves its link where it is
        // destroyed ([E-Take], [T2]).
        Type::Promise(_) => false,
        Type::Future(_) => true,
        Type::Cell(inner) => needs_drop(program, inner),
        Type::Callable(_) => closed_away(),
        Type::Bool | Type::Int(_) | Type::Float(_) | Type::Ref(_, _) | Type::Resource(_, _) => {
            false
        }
        Type::String | Type::Vector(_) | Type::Map(_, _) | Type::Box(_) => true,
        Type::Struct(sid, _) => program.structs[*sid]
            .fields
            .iter()
            .any(|f| needs_drop(program, &f.ty)),
        Type::Variant(vid, _) => program.variants[*vid]
            .constructors
            .iter()
            .any(|c| c.fields.iter().any(|f| needs_drop(program, &f.ty))),
        Type::Outcome(oid, _) => program.outcomes[*oid]
            .alternatives
            .iter()
            .any(|a| a.fields.iter().any(|f| needs_drop(program, &f.ty))),
        Type::Named(_)
        | Type::Applied(..)
        | Type::OutcomeNamed(_)
        | Type::TasksNamed(_)
        | Type::Tasks(_, _) => false,
    }
}

fn needs_runtime_cleanup(program: &Program, ty: &Type) -> bool {
    matches!(ty, Type::Tasks(_, _)) || needs_drop(program, ty) || program.holds_obligation(ty)
}

fn build_plan(program: &Program, body: &ControlBody, param_count: usize) -> HistoryPlan {
    let erased::Layout {
        avail_at,
        leaves,
        faults,
        ..
    } = erased::layout(program, body, param_count);
    let mut stmt_sel = Vec::with_capacity(body.bodies.len());
    let mut stmt_next = Vec::with_capacity(body.bodies.len());
    let mut skip_target = Vec::with_capacity(body.bodies.len());
    let mut branch_targets = Vec::with_capacity(body.bodies.len());

    for (b_id, inner) in body.bodies.iter().enumerate() {
        let n = inner.statements.len();
        let mut sels: Vec<Selector> = inner
            .statements
            .iter()
            .map(|s| s.selector.clone())
            .collect();
        let end_lbl = format!("b{b_id}_end");
        let mut nexts = vec![end_lbl.clone(); n];
        let mut skips = vec![end_lbl.clone(); n];
        let mut branches = vec![None; n];
        let all_indices: Vec<usize> = (0..n).collect();
        plan_structured_flow(
            b_id,
            &inner.statements,
            &all_indices,
            &end_lbl,
            &mut sels,
            &mut nexts,
            &mut skips,
            &mut branches,
        );
        stmt_sel.push(sels);
        stmt_next.push(nexts);
        skip_target.push(skips);
        branch_targets.push(branches);
    }

    let mut plan = HistoryPlan {
        bit: body
            .sites
            .iter()
            .map(|site| vec![None; site.alternatives.len()])
            .collect(),
        bits: 0,
        own: vec![Vec::new(); body.bodies.len()],
        avail_at,
        leave_bit: HashMap::new(),
        fault_bit: HashMap::new(),
        borrowed: vec![false; body.vars.len()],
        stmt_sel,
        stmt_next,
        skip_target,
        branch_targets,
    };
    for (b_id, inner) in body.bodies.iter().enumerate() {
        for (s_idx, statement) in inner.statements.iter().enumerate() {
            // Structured branches already remove the selecting history from
            // their statements. An unstructured guard still needs its bit,
            // including when it guards an impossible statement.
            if matches!(statement.command, Command::Oblige(_)) {
                continue;
            }
            let eff_sel = plan.stmt_sel[b_id][s_idx].clone();
            mention(&eff_sel, &mut plan);
        }
    }
    let cleanup_vars: Vec<bool> = body
        .vars
        .iter()
        .map(|v| needs_runtime_cleanup(program, &v.ty))
        .collect();
    if cleanup_vars.iter().any(|&c| c) {
        let mut avail_sels = Vec::new();
        for body_snaps in &plan.avail_at {
            for snap in body_snaps {
                for (var_id, sel) in snap.iter().enumerate() {
                    if cleanup_vars[var_id]
                        && let Some(s) = simplify_opt_selector(sel.as_ref())
                    {
                        avail_sels.push(s);
                    }
                }
            }
        }
        for s in &avail_sels {
            mention(s, &mut plan);
        }
    }
    // A `□` or a statement that faults sets a bit only where a formula
    // that some scope end evaluates names it.
    for (leave_body, pc, site, index) in leaves {
        if let Some(Some(bit)) = plan.bit[site].get(index) {
            plan.leave_bit.insert((leave_body, pc), *bit);
        }
    }
    for (fault_body, pc, site, index) in faults {
        if let Some(Some(bit)) = plan.bit[site].get(index) {
            plan.fault_bit.insert((fault_body, pc), *bit);
        }
    }
    for (site, bits) in body.sites.iter().zip(&plan.bit) {
        plan.own[site.body].extend(bits.iter().flatten());
    }
    plan
}

// ---------------------------------------------------------------------------
// Types, layouts, and C ABI
// ---------------------------------------------------------------------------

fn int_bits(ty: IntType, usize_bits: u32) -> u32 {
    match ty {
        IntType::U8 | IntType::I8 => 8,
        IntType::U16 | IntType::I16 => 16,
        IntType::U32 | IntType::I32 => 32,
        IntType::U64 | IntType::I64 => 64,
        IntType::Usize => usize_bits,
    }
}

fn llvm_int_ty(ty: IntType, usize_bits: u32) -> &'static str {
    match int_bits(ty, usize_bits) {
        8 => "i8",
        16 => "i16",
        32 => "i32",
        _ => "i64",
    }
}

fn is_unit_variant(program: &Program, vid: usize) -> bool {
    program.variants[vid]
        .constructors
        .iter()
        .all(|c| c.fields.is_empty())
}

fn is_unit_outcome(program: &Program, oid: usize) -> bool {
    program.outcomes[oid]
        .alternatives
        .iter()
        .all(|a| a.fields.is_empty())
}

/// The LLVM type of a float type: binary32 and binary64 ([E-Float]).
fn llvm_float_ty(ty: FloatType) -> &'static str {
    match ty {
        FloatType::F32 => "float",
        FloatType::F64 => "double",
    }
}

/// A float as a constant of LLVM: the hexadecimal binary64 form, which LLVM
/// takes for a `float` too where binary32 holds the value, as it holds every
/// value of `f32` ([E-Float]).
fn llvm_float_constant(value: Float) -> String {
    format!("0x{:016X}", value.bits())
}

/// Shared ranges keep the first byte (or element) and their length by value.
/// Neither a vector nor a string needs to own the exact range being lent.
fn is_slice(ty: &Type) -> bool {
    matches!(ty, Type::Ref(BorrowMode::Shared, inner)
        if matches!(**inner, Type::Vector(_) | Type::String))
}

fn is_text_span(ty: &Type) -> bool {
    matches!(ty, Type::Ref(BorrowMode::Shared, inner) if **inner == Type::String)
}

fn llvm_ty(program: &Program, ty: &Type, usize_bits: u32) -> String {
    match ty {
        // Each end is the address of its link ([R1]).
        Type::Promise(_) | Type::Future(_) => "ptr".to_string(),
        Type::Cell(inner) => llvm_ty(program, inner, usize_bits),
        Type::Callable(_) => closed_away(),
        _ if is_slice(ty) => "%vn2.slice".to_string(),
        Type::Float(float_ty) => llvm_float_ty(*float_ty).to_string(),
        Type::Bool => "i1".to_string(),
        Type::Int(int_ty) => llvm_int_ty(*int_ty, usize_bits).to_string(),
        Type::String => "%vn2.string".to_string(),
        Type::Vector(_) => "%vn2.vec".to_string(),
        Type::Map(_, _) => "%vn2.map".to_string(),
        Type::Box(_) => "ptr".to_string(),
        Type::Struct(sid, _) => format!("%vn2.struct.{sid}"),
        Type::Variant(vid, _) => {
            if is_unit_variant(program, *vid) {
                "i32".to_string()
            } else {
                format!("%vn2.variant.{vid}")
            }
        }
        Type::Outcome(oid, _) => {
            if is_unit_outcome(program, *oid) {
                "i32".to_string()
            } else {
                format!("%vn2.outcome.{oid}")
            }
        }
        Type::Resource(_, _)
        | Type::Ref(_, _)
        | Type::Named(_)
        | Type::Applied(..)
        | Type::OutcomeNamed(_)
        | Type::TasksNamed(_)
        | Type::Tasks(_, _) => "ptr".to_string(),
    }
}

fn is_c_scalar_by_val(program: &Program, ty: &Type) -> bool {
    // A slice is two words, which a C host gives and takes by address as
    // it does every aggregate.
    !is_slice(ty)
        && matches!(
            ty,
            Type::Bool | Type::Int(_) | Type::Float(_) | Type::Resource(_, _) | Type::Ref(_, _)
        )
        || matches!(ty, Type::Variant(vid, _) if is_unit_variant(program, *vid))
        || matches!(ty, Type::Outcome(oid, _) if is_unit_outcome(program, *oid))
}

/// The attributes of a parameter of a control that holds a borrow (`&τ` or
/// `&~τ`) of a scalar, a string, a vector, a map or a value of data: `align`
/// and `dereferenceable` of the borrowed value. The value it borrows is a place
/// that outlives the call, and no statement of the call frees it, since what
/// the callee may do to it goes through the borrow ([B1]): a write or a push
/// changes it in place. LLVM may then load from it ahead of a test, as it
/// hoists the data and the length of a borrowed vector out of a loop whose
/// body is not sure to run (review RB6), and a field of a borrowed struct
/// out of a loop that reads it behind a test (oracle section 16.211). A
/// variant and an outcome have room for the payload of each alternative,
/// whichever they hold, so the whole of one may be read (16.638). Sizes
/// are those of the layout of the crate (`type_size_align`), which takes a
/// pointer for eight bytes.
fn borrow_attributes(program: &Program, ty: &Type, usize_bits: u32) -> String {
    let Type::Ref(_, inner) = ty else {
        return String::new();
    };
    if is_slice(ty) {
        // Its data and its length are given, not an address.
        return String::new();
    }
    // A cell is where its value is ([E-Cell]), so a borrow of one is a
    // borrow of that storage. What an opening writes, it writes in place.
    match inner.uncelled() {
        Type::Bool
        | Type::Int(_)
        | Type::Float(_)
        | Type::String
        | Type::Vector(_)
        | Type::Map(..)
        | Type::Struct(..)
        | Type::Variant(..)
        | Type::Outcome(..) => {
            let (size, align) = type_size_align(program, inner, usize_bits);
            format!("align {align} dereferenceable({size}) ")
        }
        _ => String::new(),
    }
}

fn c_abi_llvm_ty(program: &Program, ty: &Type, usize_bits: u32) -> String {
    if *ty == Type::Bool {
        "i8".to_string()
    } else if is_c_scalar_by_val(program, ty) {
        llvm_ty(program, ty, usize_bits)
    } else {
        "ptr".to_string()
    }
}

/// How a function of C finds a value narrower than 32 bits: widened by its
/// caller (RB4). The convention of Apple silicon asks for it, and Clang and
/// GCC rely on it on x86-64. LLVM widens only where the call says so.
fn widened_for_c(ty: &Type) -> &'static str {
    match ty {
        Type::Bool | Type::Int(IntType::U8 | IntType::U16) => " zeroext",
        Type::Int(IntType::I8 | IntType::I16) => " signext",
        _ => "",
    }
}

fn c_header_scalar_ty(ty: &Type, usize_bits: u32) -> &'static str {
    match ty {
        Type::Bool | Type::Int(IntType::U8) => "uint8_t",
        Type::Int(IntType::U16) => "uint16_t",
        Type::Int(IntType::U32) => "uint32_t",
        Type::Int(IntType::U64) => "uint64_t",
        Type::Int(IntType::I8) => "int8_t",
        Type::Int(IntType::I16) => "int16_t",
        Type::Int(IntType::I32) => "int32_t",
        Type::Int(IntType::I64) => "int64_t",
        Type::Int(IntType::Usize) => {
            if usize_bits <= 32 {
                "uint32_t"
            } else {
                "uint64_t"
            }
        }
        Type::Float(FloatType::F32) => "float",
        Type::Float(FloatType::F64) => "double",
        Type::Resource(_, _) | Type::Ref(_, _) => "void *",
        Type::Variant(_, _) | Type::Outcome(_, _) => "int32_t",
        _ => "void *",
    }
}

fn c_header_value_ty(program: &Program, ty: &Type, usize_bits: u32) -> String {
    match ty {
        Type::Promise(_) | Type::Future(_) => no_link_in_the_header(),
        Type::Cell(inner) => c_header_value_ty(program, inner, usize_bits),
        Type::Callable(_) => closed_away(),
        Type::Bool
        | Type::Int(_)
        | Type::Float(_)
        | Type::Resource(_, _)
        | Type::Variant(_, _)
        | Type::Outcome(_, _) => {
            if let Type::Variant(vid, _) = ty
                && !is_unit_variant(program, *vid)
            {
                return format!(
                    "struct vn2_variant_{}",
                    interface_symbol(program, &program.variants[*vid].name)
                );
            }
            if let Type::Outcome(oid, _) = ty
                && !is_unit_outcome(program, *oid)
            {
                return format!(
                    "struct vn2_outcome_{}",
                    interface_symbol(program, &program.outcomes[*oid].name)
                );
            }
            c_header_scalar_ty(ty, usize_bits).to_string()
        }
        Type::String => "struct vn2_string".to_string(),
        Type::Vector(_) => "struct vn2_vec".to_string(),
        Type::Map(_, _) => "struct vn2_map".to_string(),
        Type::Box(inner) => format!("{} *", c_header_value_ty(program, inner, usize_bits)),
        Type::Struct(sid, _) => format!(
            "struct vn2_struct_{}",
            interface_symbol(program, &program.structs[*sid].name)
        ),
        _ if is_text_span(ty) => "struct vn2_text_span".to_string(),
        _ if is_slice(ty) => "struct vn2_slice".to_string(),
        Type::Ref(BorrowMode::Shared, inner) => {
            if **inner == Type::Bool {
                "const uint8_t *".to_string()
            } else if program.cells_within(inner).is_empty() {
                format!("const {} *", c_header_value_ty(program, inner, usize_bits))
            } else {
                // An opening writes the contents of a cell through a shared
                // borrow of it ([E-Open]): what the borrow refers to is
                // not `const` for the caller.
                format!("{} *", c_header_value_ty(program, inner, usize_bits))
            }
        }
        Type::Ref(BorrowMode::Exclusive, inner) => {
            if **inner == Type::Bool {
                "uint8_t *".to_string()
            } else {
                format!("{} *", c_header_value_ty(program, inner, usize_bits))
            }
        }
        Type::Named(_)
        | Type::Applied(..)
        | Type::OutcomeNamed(_)
        | Type::TasksNamed(_)
        | Type::Tasks(_, _) => "void *".to_string(),
    }
}

fn c_header_param_ty(program: &Program, ty: &Type, usize_bits: u32) -> String {
    match ty {
        _ if is_text_span(ty) => "const struct vn2_string *".to_string(),
        Type::Ref(_, _) if !is_slice(ty) => c_header_value_ty(program, ty, usize_bits),
        other if is_c_scalar_by_val(program, other) => c_header_scalar_ty(other, usize_bits).into(),
        other => format!("const {} *", c_header_value_ty(program, other, usize_bits)),
    }
}

fn c_header_out_ty(program: &Program, ty: &Type, usize_bits: u32) -> String {
    if matches!(ty, Type::Ref(_, _)) && !is_slice(ty) {
        format!("{}*", c_header_value_ty(program, ty, usize_bits))
    } else {
        format!(
            "{} *",
            text_view_abi::returned_field(program, ty, usize_bits)
        )
    }
}

fn align_up(offset: usize, align: usize) -> usize {
    let a = align.max(1);
    (offset + a - 1) & !(a - 1)
}

fn type_size_align(program: &Program, ty: &Type, usize_bits: u32) -> (usize, usize) {
    let u_bytes = if usize_bits <= 32 { 4 } else { 8 };
    match ty {
        Type::Promise(_) | Type::Future(_) => (8, 8),
        Type::Cell(inner) => type_size_align(program, inner, usize_bits),
        Type::Callable(_) => closed_away(),
        Type::Float(FloatType::F32) => (4, 4),
        Type::Float(FloatType::F64) => (8, 8),
        Type::Bool => (1, 1),
        Type::Int(it) => {
            let b = (int_bits(*it, usize_bits) as usize) / 8;
            (b, b)
        }
        // The data and the length of a slice.
        _ if is_slice(ty) => (align_up(8 + u_bytes, 8), 8),
        Type::Resource(_, _)
        | Type::Ref(_, _)
        | Type::Box(_)
        | Type::Named(_)
        | Type::Applied(..)
        | Type::OutcomeNamed(_)
        | Type::TasksNamed(_)
        | Type::Tasks(_, _) => (8, 8),
        Type::String | Type::Vector(_) | Type::Map(_, _) => {
            let off1 = align_up(8, u_bytes);
            let off2 = off1 + u_bytes;
            let end = off2 + u_bytes;
            (align_up(end, 8), 8)
        }
        Type::Struct(sid, _) => {
            let fields = &program.structs[*sid].fields;
            if fields.is_empty() {
                (1, 1)
            } else {
                struct_size_align(program, fields.iter().map(|f| &f.ty), usize_bits)
            }
        }
        Type::Variant(vid, _) => {
            if is_unit_variant(program, *vid) {
                (4, 4)
            } else {
                let words = variant_payload_words(program, *vid, usize_bits);
                (8 + words * 8, 8)
            }
        }
        Type::Outcome(oid, _) => {
            if is_unit_outcome(program, *oid) {
                (4, 4)
            } else {
                let words = outcome_payload_words(program, *oid, usize_bits);
                (8 + words * 8, 8)
            }
        }
    }
}

fn struct_size_align<'a>(
    program: &Program,
    fields: impl Iterator<Item = &'a Type>,
    usize_bits: u32,
) -> (usize, usize) {
    let mut size = 0usize;
    let mut max_align = 1usize;
    for ty in fields {
        let (fs, fa) = type_size_align(program, ty, usize_bits);
        size = align_up(size, fa) + fs;
        max_align = max_align.max(fa);
    }
    (align_up(size.max(1), max_align), max_align)
}

fn variant_payload_words(program: &Program, vid: usize, usize_bits: u32) -> usize {
    let max_bytes = program.variants[vid]
        .constructors
        .iter()
        .filter(|c| !c.fields.is_empty())
        .map(|c| struct_size_align(program, c.fields.iter().map(|f| &f.ty), usize_bits).0)
        .max()
        .unwrap_or(0);
    max_bytes.div_ceil(8).max(1)
}

fn outcome_payload_words(program: &Program, oid: usize, usize_bits: u32) -> usize {
    let max_bytes = program.outcomes[oid]
        .alternatives
        .iter()
        .filter(|a| !a.fields.is_empty())
        .map(|a| struct_size_align(program, a.fields.iter().map(|f| &f.ty), usize_bits).0)
        .max()
        .unwrap_or(0);
    max_bytes.div_ceil(8).max(1)
}

/// Operations in decisions and captures, including loop and contingency bodies.
fn operations(program: &Program) -> impl Iterator<Item = &Operation> {
    program
        .controls
        .iter()
        .filter_map(|c| c.body.as_ref())
        .chain(
            program
                .boundaries
                .iter()
                .flat_map(|b| [&b.body, &b.contingency]),
        )
        .flat_map(|body| &body.bodies)
        .flat_map(|body| &body.statements)
        .flat_map(|statement| command_operations(&statement.command))
}

fn operation(command: &Command) -> Option<&Operation> {
    match command {
        Command::Decide { op_kind, .. }
        | Command::Capture {
            operation: op_kind, ..
        } => Some(op_kind),
        _ => None,
    }
}

/// The operations of a statement: that of a decision or a capture, or those
/// of the operands of an `await first` ([W18]), in written order.
fn command_operations(command: &Command) -> Vec<&Operation> {
    match command {
        Command::First { operands, .. } => {
            operands.iter().map(|operand| &operand.op_kind).collect()
        }
        _ => operation(command).into_iter().collect(),
    }
}

fn has_emit_builtin(program: &Program) -> bool {
    operations(program).any(|op| {
        matches!(
            op,
            Operation::Builtin {
                op: BuiltinOp::Emit,
                ..
            }
        )
    })
}

/// Whether a task of the program gives up its turn at an await of a
/// control or of `take`: the host then chooses among the ready tasks.
fn has_await(program: &Program) -> bool {
    operations(program)
        .any(|op| matches!(op, Operation::AwaitControl(_) | Operation::AwaitTake { .. }))
}

fn defined_await_targets(program: &Program) -> impl Iterator<Item = ControlId> + '_ {
    operations(program).filter_map(|op| match op {
        Operation::AwaitControl(id) if program.controls[*id].body.is_some() => Some(*id),
        _ => None,
    })
}

/// The type of the status of `terminate n` (if any) for each control in
/// `program`. A control that holds one is an entry control ([F5]), so the
/// closure over callers below finds nothing more.
fn compute_control_terminate_tys(program: &Program) -> Vec<Option<Type>> {
    fn scan_body(body: &ControlBody) -> Option<Type> {
        for b in &body.bodies {
            for s in &b.statements {
                if let Command::Terminate(Some(_)) = &s.command {
                    return Some(Type::Int(IntType::U8));
                }
            }
        }
        None
    }
    let mut tys: Vec<Option<Type>> = program
        .controls
        .iter()
        .map(|c| c.body.as_ref().and_then(scan_body))
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for (cid, ctrl) in program.controls.iter().enumerate() {
            if tys[cid].is_some() {
                continue;
            }
            let Some(body) = &ctrl.body else {
                continue;
            };
            for b in &body.bodies {
                for s in &b.statements {
                    if let Command::Decide {
                        op_kind:
                            Operation::Control(callee)
                            | Operation::RunControl(callee)
                            | Operation::AwaitControl(callee),
                        ..
                    }
                    | Command::Capture {
                        operation:
                            Operation::Control(callee)
                            | Operation::RunControl(callee)
                            | Operation::AwaitControl(callee),
                        ..
                    } = &s.command
                        && let Some(t) = &tys[*callee]
                    {
                        tys[cid] = Some(t.clone());
                        changed = true;
                        break;
                    }
                }
                if tys[cid].is_some() {
                    break;
                }
            }
        }
    }
    tys
}

/// Emits the typed C header for `program`, declaring outcome tag constants,
/// `vn2.string`/`vec`/`map`/aggregate structs, `extern` host adapters, fault
/// release hooks, and public defined control entry points.
pub fn emit_c_header(program: &Program, usize_bits: u32) -> String {
    // Compiled code is that of the closed program (section 4.3 of the core).
    let closed = crate::closing::closed(program);
    let program = &*closed;
    let usize_c = if usize_bits <= 32 {
        "uint32_t"
    } else {
        "uint64_t"
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "/* Generated by Villanelle v2 (Phase 4 typed C ABI). */"
    );
    out.push_str(
        "/* C callers must follow Villanelle ownership and borrowing rules.
 * Supply valid, suitably aligned pointers wherever a signature requires storage.
 * Passing an owning value transfers its storage and elements to the callee.
 * Shared borrows may overlap for reads and must remain valid throughout their use.
 * Keep a shared argument outside storage the call consumes or mutates.
 * Access an exclusive borrow only through that argument and its reborrows.
 * In particular, keep the comparator outside any collection being sorted or merged.
 * A shared borrow of a cell, or of a value that holds one, is declared without
 * const: the callee may write the value that a cell holds through it.
 */
",
    );
    let _ = writeln!(out, "#pragma once");
    let _ = writeln!(out, "#include <stddef.h>");
    let _ = writeln!(out, "#include <stdint.h>");
    let _ = writeln!(out);

    let uses_slice2_data = !program.structs.is_empty()
        || !program.variants.is_empty()
        || !program.resources.is_empty()
        || !program.outcomes.is_empty()
        || !program.boundaries.is_empty()
        || program.controls.iter().any(|c| {
            c.faults
                || c.parameters.iter().any(|p| !p.ty.is_scalar())
                || c.contract
                    .iter()
                    .any(|a| a.fields.iter().any(|f| !f.ty.is_scalar()))
        });

    let host_waits = host_wait::targets(program);
    let stop = tasks::StopTargets::new(program);
    if root_cancel::needed(program) {
        out.push_str("uint8_t vn2_should_cancel_root(uint64_t turn);\n");
    }
    if !host_waits.is_empty() {
        let _ = writeln!(
            out,
            "uint64_t vn2_pick_waiting(void *const *states, uint64_t count);"
        );
    }
    if has_await(program) || tasks::uses_sets(program) {
        let _ = writeln!(out, "uint64_t vn2_pick_turn(uint64_t ready_count);");
    }
    if uses_slice2_data {
        let _ = writeln!(out, "#ifndef VN2_RUNTIME_TYPES_DEFINED");
        let _ = writeln!(out, "#define VN2_RUNTIME_TYPES_DEFINED");
        let _ = writeln!(out, "#define VN2_FAULT (-1)");
        let _ = writeln!(out, "#define VN2_TERMINATED (-2)");
        let _ = writeln!(
            out,
            "typedef struct vn2_string {{ const char *data; {usize_c} len; {usize_c} cap; }} vn2_string;"
        );
        let _ = writeln!(
            out,
            "typedef struct vn2_vec {{ void *data; {usize_c} len; {usize_c} cap; }} vn2_vec;"
        );
        let _ = writeln!(
            out,
            "typedef struct vn2_slice {{ const void *data; {usize_c} len; }} vn2_slice;"
        );
        let _ = writeln!(
            out,
            "typedef struct vn2_map {{ void *data; {usize_c} len; {usize_c} cap; }} vn2_map;"
        );
        let _ = writeln!(out, "#endif");
        let _ = writeln!(
            out,
            "#ifndef VILLANELLE_TEXT_SPAN_DEFINED\n#define VILLANELLE_TEXT_SPAN_DEFINED\n/* Borrowed UTF-8 bytes. The caller supplies the result slot; its source owns the data. */\ntypedef struct vn2_text_span {{ const char *data; {usize_c} len; }} vn2_text_span;\n#endif"
        );
        // A host that frees a vector or a map the module gave it frees its
        // storage, which is not `data` for a tail (review finding RB15).
        let _ = writeln!(out, "#ifndef VN2_VEC_TAIL");
        let _ = writeln!(
            out,
            "/* A vector whose cap has this bit is a tail, the rest of a buffer that `take`\n   consumed from the front: its storage begins cap & ~VN2_VEC_TAIL elements\n   before data. vn2_vec_storage gives the pointer to free (NULL for none). */"
        );
        let _ = writeln!(
            out,
            "#define VN2_VEC_TAIL (({usize_c})1 << {})",
            usize_bits - 1
        );
        let _ = writeln!(
            out,
            "static inline void *vn2_vec_storage(const vn2_vec *v, size_t element) {{\n    if (v->cap & VN2_VEC_TAIL) {{\n        return (char *)v->data - (size_t)(v->cap & ~VN2_VEC_TAIL) * element;\n    }}\n    return v->cap != 0 ? v->data : NULL;\n}}"
        );
        let _ = writeln!(out, "#endif");
        // A variant or an outcome is its tag and its words, whatever it holds,
        // and a struct may hold one by value: they are defined first (review
        // RB32).
        for (vid, v) in program.variants.iter().enumerate() {
            let linked = v
                .constructors
                .iter()
                .any(|constructor| holds_a_link(program, &constructor.fields));
            if !is_unit_variant(program, vid) && !linked {
                let words = variant_payload_words(program, vid, usize_bits);
                let _ = writeln!(
                    out,
                    "typedef struct vn2_variant_{name} {{ int32_t tag; uint64_t payload[{words}]; }} vn2_variant_{name};",
                    name = interface_symbol(program, &v.name)
                );
            }
        }
        for (oid, o) in program.outcomes.iter().enumerate() {
            let linked = o
                .alternatives
                .iter()
                .any(|alternative| holds_a_link(program, &alternative.fields));
            if !is_unit_outcome(program, oid) && !linked {
                let words = outcome_payload_words(program, oid, usize_bits);
                let _ = writeln!(
                    out,
                    "typedef struct vn2_outcome_{name} {{ int32_t tag; uint64_t payload[{words}]; }} vn2_outcome_{name};",
                    name = interface_symbol(program, &o.name)
                );
            }
        }
        let mut visited = vec![false; program.structs.len()];
        let mut struct_order = Vec::with_capacity(program.structs.len());
        fn visit_struct(
            program: &Program,
            sid: usize,
            visited: &mut [bool],
            order: &mut Vec<usize>,
        ) {
            if visited[sid] {
                return;
            }
            visited[sid] = true;
            for f in &program.structs[sid].fields {
                // A cell of a struct holds it by value, as the field does.
                if let Type::Struct(dep, _) = f.ty.deref_type().uncelled() {
                    visit_struct(program, *dep, visited, order);
                }
            }
            order.push(sid);
        }
        for sid in 0..program.structs.len() {
            visit_struct(program, sid, &mut visited, &mut struct_order);
        }
        for sid in struct_order {
            let s = &program.structs[sid];
            if holds_a_link(program, &s.fields) {
                continue;
            }
            let _ = write!(
                out,
                "typedef struct vn2_struct_{} {{ ",
                interface_symbol(program, &s.name)
            );
            if s.fields.is_empty() {
                let _ = write!(out, "uint8_t _empty; ");
            } else {
                for f in &s.fields {
                    let fty = if is_text_span(&f.ty) {
                        "const struct vn2_string *".into()
                    } else {
                        c_header_value_ty(program, &f.ty, usize_bits)
                    };
                    let fname = c_name(&f.name);
                    if matches!(f.ty, Type::Ref(_, _)) && (!is_slice(&f.ty) || is_text_span(&f.ty))
                    {
                        let _ = write!(out, "{fty}{fname}; ");
                    } else {
                        let _ = write!(out, "{fty} {fname}; ");
                    }
                }
            }
            let _ = writeln!(out, "}} vn2_struct_{};", interface_symbol(program, &s.name));
            text_view_abi::write_returned_declaration(&mut out, program, sid, usize_bits);
        }
        for r in &program.resources {
            if r.on_fault_release {
                let _ = writeln!(
                    out,
                    "void vn2_release_{}(void *handle);",
                    symbol_name(&r.name)
                );
            }
        }
        if has_emit_builtin(program) {
            let _ = writeln!(out, "void vn2_builtin_emit(const struct vn2_string *text);");
        }
        // A host gives a map as a sorted array of entries (data, len and
        // cap as a vector's), and reads and drops a map the module gives it
        // only through the accessor functions of its type, since the module
        // holds a map past one leaf as a tree (oracle section 16.46).
        let maps = c_map_types(program);
        if !maps.is_empty() {
            let _ = writeln!(
                out,
                "/* A host gives a map as a sorted array of its entries in data, len and cap, as\n   a vector, and reads and drops a map the module gives only by the functions of\n   its type: <prefix>_entry_at gives the entry at a position the map has, and\n   <prefix>_drop drops the map, its keys and values and its storage. */"
            );
        }
        for (k, v) in &maps {
            let prefix = map_accessor_prefix(program, k, v);
            let _ = writeln!(
                out,
                "typedef struct {prefix}_entry {{ {} key; {} value; }} {prefix}_entry;",
                c_header_value_ty(program, k, usize_bits),
                c_header_value_ty(program, v, usize_bits)
            );
            let _ = writeln!(
                out,
                "const {prefix}_entry *{prefix}_entry_at(const vn2_map *m, {usize_c} position);"
            );
            let _ = writeln!(out, "void {prefix}_drop(vn2_map *m);");
        }
        let _ = writeln!(out);
    }

    let term_tys = compute_control_terminate_tys(program);
    for (cid, control) in program.controls.iter().enumerate() {
        if !in_the_c_interface(program, control) {
            continue;
        }
        let upper_ctrl = interface_symbol(program, &control.name).to_ascii_uppercase();
        for (alt_idx, alt) in control.contract.iter().enumerate() {
            let upper_alt = alt.name.to_ascii_uppercase();
            let _ = writeln!(out, "#define VN2_{upper_ctrl}_{upper_alt} {alt_idx}");
            if let Some(status) = program
                .process_statuses
                .get(&control.name)
                .and_then(|s| s.get(&alt.name))
            {
                let _ = writeln!(out, "#define VN2_STATUS_{upper_ctrl}_{upper_alt} {status}");
            }
        }
        let mut params = Vec::new();
        for param in &control.parameters {
            params.push(format!(
                "{} {}",
                c_header_param_ty(program, &param.ty, usize_bits),
                c_name(&param.name)
            ));
        }
        for (alt_idx, alt) in control.contract.iter().enumerate() {
            for (field_idx, field) in alt.fields.iter().enumerate() {
                params.push(format!(
                    "{}out_{}_{}_{}",
                    c_header_out_ty(program, &field.ty, usize_bits),
                    alt_idx,
                    alt.name,
                    field_idx
                ));
            }
        }
        if control.faults {
            params.push("struct vn2_string *out_fault".to_string());
        }
        if let Some(tty) = &term_tys[cid] {
            params.push(format!(
                "{}out_terminated",
                c_header_out_ty(program, tty, usize_bits)
            ));
        }
        if host_waits.contains(&cid) {
            host_wait::emit_header(
                &mut out,
                program,
                control,
                usize_bits,
                &params[control.parameters.len()..],
                stop.hosts.contains(&cid),
            );
        }
        let param_list = if params.is_empty() {
            "void".to_string()
        } else {
            params.join(", ")
        };
        let prefix = if control.body.is_none() {
            "vn2_ext"
        } else {
            "vn2_call"
        };
        let _ = writeln!(
            out,
            "int32_t {prefix}_{}({param_list});",
            interface_symbol(program, &control.name)
        );
        let _ = writeln!(out);
    }
    out
}

/// The word of a type in the names of the C interface that are made of
/// types, the accessor functions of a map ([`map_accessor_prefix`]): a
/// scalar or `string` as it is written, `vec_<τ>`, `box_<τ>`, `cell_<τ>`
/// and `map_<k>_<v>`, and a declared type by [`symbol_name`] of its name.
fn type_word(program: &Program, ty: &Type) -> String {
    match ty {
        Type::Bool => "bool".to_string(),
        Type::Int(t) => t.name().to_string(),
        Type::Float(f) => f.name().to_string(),
        Type::String => "string".to_string(),
        Type::Vector(e) => format!("vec_{}", type_word(program, e)),
        Type::Box(e) => format!("box_{}", type_word(program, e)),
        Type::Cell(e) => format!("cell_{}", type_word(program, e)),
        Type::Map(k, v) => format!("map_{}_{}", type_word(program, k), type_word(program, v)),
        Type::Ref(_, inner) => format!("ref_{}", type_word(program, inner)),
        Type::Struct(sid, _) => interface_symbol(program, &program.structs[*sid].name).into_owned(),
        Type::Variant(vid, _) => {
            interface_symbol(program, &program.variants[*vid].name).into_owned()
        }
        Type::Outcome(oid, _) => {
            interface_symbol(program, &program.outcomes[*oid].name).into_owned()
        }
        Type::Resource(rid, _) => symbol_name(&program.resources[*rid].name).into_owned(),
        other => symbol_name(&other.to_string()).into_owned(),
    }
}

/// The prefix of the accessor functions of the map `k ⇀ v` in the C
/// interface: `vn2_map_<k>_<v>` by [`type_word`].
fn map_accessor_prefix(program: &Program, k: &Type, v: &Type) -> String {
    format!(
        "vn2_map_{}_{}",
        type_word(program, k),
        type_word(program, v)
    )
}

/// The map types that a C host can meet, in the order in which the
/// parameters and the fields of the results of the controls (defined and
/// extern, in the order of the program) name them, through vectors, boxes,
/// maps and the fields of structs, variants and outcome types. Each has
/// accessor functions in the module and the header (oracle section 16.46):
/// a host reads a map by them and releases one by them, since a map past
/// one leaf is a tree.
pub fn c_map_types(program: &Program) -> Vec<(Type, Type)> {
    fn visit(program: &Program, ty: &Type, seen: &mut HashSet<Type>, maps: &mut Vec<(Type, Type)>) {
        let ty = ty.deref_type();
        if !seen.insert(ty.clone()) {
            return;
        }
        match ty {
            Type::Vector(e) | Type::Box(e) | Type::Cell(e) | Type::Ref(_, e) => {
                visit(program, e, seen, maps)
            }
            Type::Map(k, v) => {
                visit(program, k, seen, maps);
                visit(program, v, seen, maps);
                maps.push(((**k).clone(), (**v).clone()));
            }
            Type::Struct(sid, _) => {
                for f in &program.structs[*sid].fields {
                    visit(program, &f.ty, seen, maps);
                }
            }
            Type::Variant(vid, _) => {
                for c in &program.variants[*vid].constructors {
                    for f in &c.fields {
                        visit(program, &f.ty, seen, maps);
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &program.outcomes[*oid].alternatives {
                    for f in &a.fields {
                        visit(program, &f.ty, seen, maps);
                    }
                }
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    let mut maps = Vec::new();
    for control in program
        .controls
        .iter()
        .filter(|control| in_the_c_interface(program, control))
    {
        for p in &control.parameters {
            visit(program, &p.ty, &mut seen, &mut maps);
        }
        for alt in &control.contract {
            for f in &alt.fields {
                visit(program, &f.ty, &mut seen, &mut maps);
            }
        }
    }
    maps
}

/// The accessor functions of the maps of [`c_map_types`] (oracle section
/// 16.46), with the C calling convention, for a host: `<prefix>_entry_at`
/// gives the address of the entry at a position, which the map has (a
/// tree descends to it, and moves its finger, as `entry_at` does), and
/// `<prefix>_drop` drops a map as the module drops one, its keys and values
/// and its storage. They are `weak_odr`: every module of a host that names
/// the map defines them alike, and the linker keeps one.
fn emit_map_accessors(out: &mut String, reg: &mut RuntimeRegistry<'_>) {
    let program = reg.program;
    let u = reg.usize_ty;
    for (k, v) in c_map_types(program) {
        let prefix = map_accessor_prefix(program, &k, &v);
        let ty = Type::Map(Box::new(k.clone()), Box::new(v.clone()));
        let tid = reg.intern_type(&ty);
        reg.require_drop(tid);
        let mid = reg.map_ids[&(k.clone(), v.clone())];
        let _ = writeln!(
            out,
            "define weak_odr ptr @{prefix}_entry_at(ptr %m, {u} %pos) nounwind {{\nentry:"
        );
        if reg.map_tree.is_some() {
            let _ = writeln!(
                out,
                "  %e = call fastcc ptr @vn2_map_entry_at_any_{mid}(ptr %m, {u} %pos)"
            );
        } else {
            let _ = writeln!(out, "  %data = load ptr, ptr %m");
            let _ = writeln!(
                out,
                "  %e = getelementptr %vn2.map_entry.{mid}, ptr %data, {u} %pos"
            );
        }
        let _ = writeln!(out, "  ret ptr %e\n}}\n");
        let _ = writeln!(
            out,
            "define weak_odr void @{prefix}_drop(ptr %m) nounwind {{\nentry:\n  call fastcc void @vn2_drop_{tid}(ptr %m)\n  ret void\n}}\n"
        );
    }
}

// ---------------------------------------------------------------------------
// Type / runtime helper registry
// ---------------------------------------------------------------------------

/// The order of the counted B+tree of a map `k ⇀ v` (oracle section
/// 16.45): the most and the fewest entries of a leaf, and the most and the
/// fewest children of an inner node. A map of at most `leaf_max` entries
/// is a sorted array; one more makes it a tree.
#[derive(Clone, Copy)]
struct MapOrder {
    leaf_max: u32,
    leaf_min: u32,
    inner_max: u32,
    inner_min: u32,
}

/// The order of a program and of the C interface (oracle section 16.47):
/// leaves of 64 entries, inner nodes of 32 children, and the fewest a
/// quarter of either, the author's choice of 7 December 2026.
const PRODUCTION_MAP_ORDER: MapOrder = MapOrder {
    leaf_max: 64,
    leaf_min: 16,
    inner_max: 32,
    inner_min: 8,
};

/// The order of the native harness: small, so that a map of five entries
/// is a tree and one of nineteen has three levels, in every native test
/// and campaign; and the fewest half the most (the author's order has a
/// quarter), so that a child that falls short both merges with a
/// neighbour and shares with one.
const HARNESS_MAP_ORDER: MapOrder = MapOrder {
    leaf_max: 4,
    leaf_min: 2,
    inner_max: 4,
    inner_min: 2,
};

/// Whether the native harness gives a map of `len` entries that a host
/// or an entry passes as a tree: one of more than one leaf of
/// [`HARNESS_MAP_ORDER`] with an odd number of entries. Any other is a
/// sorted array, as a C host gives a map, so that the helpers meet arrays
/// longer than a leaf as well as trees (oracle section 16.45).
pub fn harness_holds_as_tree(len: usize) -> bool {
    len > HARNESS_MAP_ORDER.leaf_max as usize && len % 2 == 1
}

/// Whether a map of `len` entries is longer than one leaf of the native
/// harness, a tree or an array ([`harness_holds_as_tree`]).
pub fn harness_passes_a_leaf(len: usize) -> bool {
    len > HARNESS_MAP_ORDER.leaf_max as usize
}

struct RuntimeRegistry<'a> {
    program: &'a Program,
    usize_bits: u32,
    usize_ty: &'static str,
    next_str_id: usize,
    str_literals: Vec<(String, Vec<u8>)>,
    str_literal_map: HashMap<Vec<u8>, String>,
    registered_types: Vec<Type>,
    type_ids: HashMap<Type, usize>,
    registered_maps: Vec<(Type, Type)>,
    map_ids: HashMap<(Type, Type), usize>,
    has_task_sets: bool,
    stop: tasks::StopTargets,
    has_root_cancel: bool,
    /// The instrumented profile of the native harness: a step that makes a
    /// length or a count asks the capacity of the run, and storage that the
    /// host refuses ends the run and not the process ([E-Exhaust]).
    instrumented: bool,
    /// The named frame for a deterministic host refusal in the native harness.
    refused_frame: Option<String>,
    /// The order of the counted B+tree that a map becomes past one leaf
    /// (oracle section 16.45), or none where a map stays a sorted array.
    map_tree: Option<MapOrder>,
    needed_libc: bool,
    /// The helpers of a link (`links::emit_support`), and among them the
    /// wait of a task that is alone in its run.
    needed_links: bool,
    needed_take_alone: bool,
    /// The wait of `await first` in a task that is not a member
    /// (`first::emit_support`).
    needed_first: bool,
    needed_str: bool,
    needed_text_join: bool,
    /// `@vn2_utf8_prefix`, the validation that `as_text` asks ([E-AsText]).
    needed_utf8_prefix: bool,
    needed_vec_grow: bool,
    /// `@vn2_vec_release`, which frees the storage of a vector, a tail
    /// ([`vector_tail_bit`]) among them.
    needed_vec_release: bool,
    needed_eq: BTreeSet<usize>,
    needed_cmp: BTreeSet<usize>,
    needed_clone: BTreeSet<usize>,
    needed_drop: BTreeSet<usize>,
    needed_release: BTreeSet<usize>,
    /// The declarations of the intrinsics of LLVM that the code calls.
    needed_intrinsics: BTreeSet<String>,
    /// The units on a cycle of the call graph, whose calls among themselves
    /// check the stack (review finding RB30).
    cyclic: BTreeSet<cycles::Unit>,
}

impl<'a> RuntimeRegistry<'a> {
    fn request_frame(&self, out: &mut String, callee: &str) {
        if self.refused_frame.as_deref() == Some(callee) {
            out.push_str("  call fastcc void @vn2_request_frame()\n");
        }
    }

    /// Whether the defined control `id` takes the limit of the stack from
    /// its caller as its last argument (RB30): a synchronous control on a
    /// cycle whose body is written as a unit. It then checks against that
    /// value, and asks its thread for nothing.
    fn takes_limit(&self, id: ControlId) -> bool {
        let control = &self.program.controls[id];
        self.cyclic.contains(&cycles::Unit::Control(id))
            && control.body.is_some()
            && !control.is_async
            && !control.takes_callable()
            && !(self.program.guarded_merge_comparator(id).is_some()
                && self.refused_frame.is_none())
    }

    fn new(program: &'a Program, usize_bits: u32) -> Self {
        Self {
            program,
            usize_bits,
            usize_ty: if usize_bits <= 32 { "i32" } else { "i64" },
            next_str_id: 0,
            str_literals: Vec::new(),
            str_literal_map: HashMap::new(),
            registered_types: Vec::new(),
            type_ids: HashMap::new(),
            registered_maps: Vec::new(),
            map_ids: HashMap::new(),
            has_task_sets: tasks::uses_sets(program),
            stop: tasks::StopTargets::new(program),
            has_root_cancel: root_cancel::needed(program),
            instrumented: false,
            refused_frame: None,
            map_tree: None,
            needed_libc: false,
            needed_links: false,
            needed_take_alone: false,
            needed_first: false,
            needed_str: false,
            needed_text_join: false,
            needed_utf8_prefix: false,
            needed_vec_grow: false,
            needed_vec_release: false,
            needed_eq: BTreeSet::new(),
            needed_cmp: BTreeSet::new(),
            needed_clone: BTreeSet::new(),
            needed_drop: BTreeSet::new(),
            needed_release: BTreeSet::new(),
            needed_intrinsics: BTreeSet::new(),
            cyclic: cycles::units_in_cycles(program),
        }
    }

    fn intern_bytes(&mut self, bytes: &[u8]) -> String {
        if let Some(name) = self.str_literal_map.get(bytes) {
            return name.clone();
        }
        let name = format!("@.str.{}", self.next_str_id);
        self.next_str_id += 1;
        self.str_literals.push((name.clone(), bytes.to_vec()));
        self.str_literal_map.insert(bytes.to_vec(), name.clone());
        name
    }

    fn intern_type(&mut self, ty: &Type) -> usize {
        let clean = ty.deref_type().clone();
        if let Some(&id) = self.type_ids.get(&clean) {
            return id;
        }
        let id = self.registered_types.len();
        self.registered_types.push(clean.clone());
        self.type_ids.insert(clean.clone(), id);
        match &clean {
            Type::Vector(elem) | Type::Box(elem) => {
                self.intern_type(elem);
            }
            Type::Map(k, v) => {
                self.intern_type(k);
                self.intern_type(v);
                self.intern_map(k, v);
            }
            Type::Struct(sid, _) => {
                for f in &self.program.structs[*sid].fields {
                    self.intern_type(&f.ty);
                }
            }
            Type::Variant(vid, _) => {
                for c in &self.program.variants[*vid].constructors {
                    for f in &c.fields {
                        self.intern_type(&f.ty);
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &self.program.outcomes[*oid].alternatives {
                    for f in &a.fields {
                        self.intern_type(&f.ty);
                    }
                }
            }
            _ => {}
        }
        id
    }

    fn intern_map(&mut self, k: &Type, v: &Type) -> usize {
        let key = (k.clone(), v.clone());
        if let Some(&id) = self.map_ids.get(&key) {
            return id;
        }
        let kt = self.intern_type(k);
        self.require_cmp(kt);
        // A map that `pop_first` leaves is a tail ([`vector_tail_bit`]):
        // insert and drop release its storage through `@vn2_vec_release`.
        self.needed_vec_release = true;
        // The separators of a tree are copies of keys, and a key that owns
        // storage is cloned into one and dropped with it.
        if self.map_tree.is_some() && needs_drop(self.program, k) {
            self.require_clone(kt);
            self.require_drop(kt);
        }
        let id = self.registered_maps.len();
        self.registered_maps.push(key.clone());
        self.map_ids.insert(key, id);
        id
    }

    fn require_eq(&mut self, tid: usize) {
        if !self.needed_eq.insert(tid) {
            return;
        }
        let ty = self.registered_types[tid].clone();
        match ty {
            Type::String => {
                self.needed_str = true;
                self.needed_libc = true;
            }
            Type::Vector(e) | Type::Box(e) => {
                let et = self.intern_type(&e);
                self.require_eq(et);
            }
            Type::Map(k, v) => {
                let kt = self.intern_type(&k);
                let vt = self.intern_type(&v);
                self.require_eq(kt);
                self.require_eq(vt);
            }
            Type::Struct(sid, _) => {
                for f in &self.program.structs[sid].fields {
                    let ft = self.intern_type(&f.ty);
                    self.require_eq(ft);
                }
            }
            Type::Variant(vid, _) => {
                for c in &self.program.variants[vid].constructors {
                    for f in &c.fields {
                        let ft = self.intern_type(&f.ty);
                        self.require_eq(ft);
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &self.program.outcomes[oid].alternatives {
                    for f in &a.fields {
                        let ft = self.intern_type(&f.ty);
                        self.require_eq(ft);
                    }
                }
            }
            _ => {}
        }
    }

    fn require_cmp(&mut self, tid: usize) {
        if !self.needed_cmp.insert(tid) {
            return;
        }
        let ty = self.registered_types[tid].clone();
        match ty {
            Type::String => {
                self.needed_str = true;
                self.needed_libc = true;
            }
            Type::Vector(e) | Type::Box(e) => {
                let et = self.intern_type(&e);
                self.require_cmp(et);
            }
            Type::Map(k, v) => {
                let kt = self.intern_type(&k);
                let vt = self.intern_type(&v);
                self.require_cmp(kt);
                self.require_cmp(vt);
            }
            Type::Struct(sid, _) => {
                for f in &self.program.structs[sid].fields {
                    let ft = self.intern_type(&f.ty);
                    self.require_cmp(ft);
                }
            }
            Type::Variant(vid, _) => {
                for c in &self.program.variants[vid].constructors {
                    for f in &c.fields {
                        let ft = self.intern_type(&f.ty);
                        self.require_cmp(ft);
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &self.program.outcomes[oid].alternatives {
                    for f in &a.fields {
                        let ft = self.intern_type(&f.ty);
                        self.require_cmp(ft);
                    }
                }
            }
            _ => {}
        }
    }

    fn require_clone(&mut self, tid: usize) {
        if !self.needed_clone.insert(tid) {
            return;
        }
        let ty = self.registered_types[tid].clone();
        match ty {
            Type::String => {
                self.needed_str = true;
                self.needed_libc = true;
            }
            Type::Vector(e) | Type::Box(e) => {
                self.needed_libc = true;
                let et = self.intern_type(&e);
                self.require_clone(et);
            }
            Type::Map(k, v) => {
                self.needed_libc = true;
                let kt = self.intern_type(&k);
                let vt = self.intern_type(&v);
                self.require_clone(kt);
                self.require_clone(vt);
            }
            Type::Struct(sid, _) => {
                for f in &self.program.structs[sid].fields {
                    let ft = self.intern_type(&f.ty);
                    self.require_clone(ft);
                }
            }
            Type::Variant(vid, _) => {
                for c in &self.program.variants[vid].constructors {
                    for f in &c.fields {
                        let ft = self.intern_type(&f.ty);
                        self.require_clone(ft);
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &self.program.outcomes[oid].alternatives {
                    for f in &a.fields {
                        let ft = self.intern_type(&f.ty);
                        self.require_clone(ft);
                    }
                }
            }
            _ => {}
        }
    }

    fn require_drop(&mut self, tid: usize) {
        if !self.needed_drop.insert(tid) {
            return;
        }
        let ty = self.registered_types[tid].clone();
        if !needs_drop(self.program, &ty) {
            return;
        }
        match ty {
            Type::String => {
                self.needed_str = true;
                self.needed_libc = true;
            }
            Type::Vector(e) => {
                self.needed_libc = true;
                self.needed_vec_release = true;
                if needs_drop(self.program, &e) {
                    let et = self.intern_type(&e);
                    self.require_drop(et);
                }
            }
            Type::Box(e) => {
                self.needed_libc = true;
                if needs_drop(self.program, &e) {
                    let et = self.intern_type(&e);
                    self.require_drop(et);
                }
            }
            // A cell is dropped as what it holds ([E-Cell]), which needs a
            // drop where the cell does.
            Type::Cell(e) => {
                let et = self.intern_type(&e);
                self.require_drop(et);
            }
            // A future leaves its link, and what was given and not taken
            // is destroyed with it ([E-Take]).
            Type::Future(e) => {
                self.needed_libc = true;
                self.needed_links = true;
                if needs_drop(self.program, &e) {
                    let et = self.intern_type(&e);
                    self.require_drop(et);
                }
            }
            Type::Map(k, v) => {
                self.needed_libc = true;
                if needs_drop(self.program, &k) {
                    let kt = self.intern_type(&k);
                    self.require_drop(kt);
                }
                if needs_drop(self.program, &v) {
                    let vt = self.intern_type(&v);
                    self.require_drop(vt);
                }
            }
            Type::Struct(sid, _) => {
                for f in &self.program.structs[sid].fields {
                    if needs_drop(self.program, &f.ty) {
                        let ft = self.intern_type(&f.ty);
                        self.require_drop(ft);
                    }
                }
            }
            Type::Variant(vid, _) => {
                for c in &self.program.variants[vid].constructors {
                    for f in &c.fields {
                        if needs_drop(self.program, &f.ty) {
                            let ft = self.intern_type(&f.ty);
                            self.require_drop(ft);
                        }
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &self.program.outcomes[oid].alternatives {
                    for f in &a.fields {
                        if needs_drop(self.program, &f.ty) {
                            let ft = self.intern_type(&f.ty);
                            self.require_drop(ft);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn require_release(&mut self, tid: usize) {
        if !self.needed_release.insert(tid) {
            return;
        }
        let ty = self.registered_types[tid].clone();
        if !needs_runtime_cleanup(self.program, &ty) {
            return;
        }
        match ty {
            Type::Tasks(id, _) => {
                for alt in &self.program.controls[id].contract {
                    for f in &alt.fields {
                        if needs_runtime_cleanup(self.program, &f.ty) {
                            let ft = self.intern_type(&f.ty);
                            self.require_release(ft);
                        }
                    }
                }
            }
            Type::String => {
                self.needed_str = true;
                self.needed_libc = true;
            }
            Type::Vector(e) => {
                self.needed_libc = true;
                self.needed_vec_release = true;
                if needs_runtime_cleanup(self.program, &e) {
                    let et = self.intern_type(&e);
                    self.require_release(et);
                }
            }
            Type::Box(e) => {
                self.needed_libc = true;
                if needs_runtime_cleanup(self.program, &e) {
                    let et = self.intern_type(&e);
                    self.require_release(et);
                }
            }
            // A cell is released as what it holds ([E-Cell]), which needs
            // a release where the cell does.
            Type::Cell(e) => {
                let et = self.intern_type(&e);
                self.require_release(et);
            }
            // A promise that is released is abandoned ([E-Abandon]), and a
            // future leaves its link as where it is dropped.
            Type::Promise(_) => {
                self.needed_libc = true;
                self.needed_links = true;
            }
            Type::Future(e) => {
                self.needed_libc = true;
                self.needed_links = true;
                if needs_runtime_cleanup(self.program, &e) {
                    let et = self.intern_type(&e);
                    self.require_release(et);
                }
            }
            Type::Map(k, v) => {
                self.needed_libc = true;
                if needs_runtime_cleanup(self.program, &k) {
                    let kt = self.intern_type(&k);
                    self.require_release(kt);
                }
                if needs_runtime_cleanup(self.program, &v) {
                    let vt = self.intern_type(&v);
                    self.require_release(vt);
                }
            }
            Type::Struct(sid, _) => {
                for f in &self.program.structs[sid].fields {
                    if needs_runtime_cleanup(self.program, &f.ty) {
                        let ft = self.intern_type(&f.ty);
                        self.require_release(ft);
                    }
                }
            }
            Type::Variant(vid, _) => {
                for c in &self.program.variants[vid].constructors {
                    for f in &c.fields {
                        if needs_runtime_cleanup(self.program, &f.ty) {
                            let ft = self.intern_type(&f.ty);
                            self.require_release(ft);
                        }
                    }
                }
            }
            Type::Outcome(oid, _) => {
                for a in &self.program.outcomes[oid].alternatives {
                    for f in &a.fields {
                        if needs_runtime_cleanup(self.program, &f.ty) {
                            let ft = self.intern_type(&f.ty);
                            self.require_release(ft);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn format_llvm_cbytes(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        if (0x20..0x7f).contains(&b) && b != b'\\' && b != b'"' {
            out.push(b as char);
        } else {
            let _ = write!(out, "\\{:02X}", b);
        }
    }
    out.push_str("\\00");
    out
}

/// The type declarations of a module; `include_slice2` declares the
/// aggregates whatever the registry holds.
fn emit_type_decls(out: &mut String, reg: &RuntimeRegistry<'_>, include_slice2: bool) {
    let program = reg.program;
    let u = reg.usize_ty;
    let emit_agg = include_slice2
        || !program.structs.is_empty()
        || !program.variants.is_empty()
        || !program.outcomes.is_empty()
        || !program.boundaries.is_empty()
        || reg.needed_libc
        || reg.needed_str
        || reg.needed_vec_grow
        || reg.needed_vec_release
        || !reg.registered_maps.is_empty()
        || !reg.registered_types.is_empty();
    if emit_agg {
        let _ = writeln!(out, "%vn2.string = type {{ ptr, {u}, {u} }}");
        let _ = writeln!(out, "%vn2.vec = type {{ ptr, {u}, {u} }}");
        let _ = writeln!(out, "%vn2.map = type {{ ptr, {u}, {u} }}");
        let _ = writeln!(out, "%vn2.slice = type {{ ptr, {u} }}");
    }
    for (sid, s) in program.structs.iter().enumerate() {
        if s.fields.is_empty() {
            let _ = writeln!(out, "%vn2.struct.{sid} = type {{ i8 }}");
        } else {
            let ftys: Vec<String> = s
                .fields
                .iter()
                .map(|f| llvm_ty(program, &f.ty, reg.usize_bits))
                .collect();
            let _ = writeln!(out, "%vn2.struct.{sid} = type {{ {} }}", ftys.join(", "));
        }
    }
    for (vid, v) in program.variants.iter().enumerate() {
        if !is_unit_variant(program, vid) {
            let words = variant_payload_words(program, vid, reg.usize_bits);
            let _ = writeln!(out, "%vn2.variant.{vid} = type {{ i32, [{words} x i64] }}");
            for (k, c) in v.constructors.iter().enumerate() {
                if !c.fields.is_empty() {
                    let ftys: Vec<String> = c
                        .fields
                        .iter()
                        .map(|f| llvm_ty(program, &f.ty, reg.usize_bits))
                        .collect();
                    let _ = writeln!(
                        out,
                        "%vn2.variant.{vid}.c{k} = type {{ {} }}",
                        ftys.join(", ")
                    );
                }
            }
        }
    }
    for (oid, o) in program.outcomes.iter().enumerate() {
        if !is_unit_outcome(program, oid) {
            let words = outcome_payload_words(program, oid, reg.usize_bits);
            let _ = writeln!(out, "%vn2.outcome.{oid} = type {{ i32, [{words} x i64] }}");
            for (k, a) in o.alternatives.iter().enumerate() {
                if !a.fields.is_empty() {
                    let ftys: Vec<String> = a
                        .fields
                        .iter()
                        .map(|f| llvm_ty(program, &f.ty, reg.usize_bits))
                        .collect();
                    let _ = writeln!(
                        out,
                        "%vn2.outcome.{oid}.a{k} = type {{ {} }}",
                        ftys.join(", ")
                    );
                }
            }
        }
    }
    for (mid, (k, v)) in reg.registered_maps.iter().enumerate() {
        let k_ll = llvm_ty(program, k, reg.usize_bits);
        let v_ll = llvm_ty(program, v, reg.usize_bits);
        let _ = writeln!(out, "%vn2.map_entry.{mid} = type {{ {k_ll}, {v_ll} }}");
        // A node of the tree (`codegen/map_tree.ll`): the finger, the number
        // of children, the separators and the children, with room for one
        // more child and separator while it splits; and the record of a
        // split.
        if let Some(order) = reg.map_tree {
            let (most, room) = (order.inner_max, order.inner_max + 1);
            let _ = writeln!(
                out,
                "%vn2.map_node.{mid} = type {{ ptr, {u}, {u}, {u}, [{most} x {k_ll}], [{room} x ptr], [{room} x {u}], [{room} x {u}] }}"
            );
            let _ = writeln!(
                out,
                "%vn2.map_split.{mid} = type {{ {k_ll}, ptr, {u}, {u} }}"
            );
        }
    }
    text_view_abi::write_input_types(out, program, reg.usize_bits);
    if emit_agg || !reg.str_literals.is_empty() {
        let _ = writeln!(out);
    }
    for (name, bytes) in &reg.str_literals {
        let len = bytes.len() + 1;
        let escaped = format_llvm_cbytes(bytes);
        let _ = writeln!(
            out,
            "{name} = private unnamed_addr constant [{len} x i8] c\"{escaped}\""
        );
    }
    if !reg.str_literals.is_empty() {
        let _ = writeln!(out);
    }
    if reg.needed_libc
        || reg.needed_str
        || reg.needed_vec_grow
        || reg.needed_vec_release
        || !reg.registered_maps.is_empty()
    {
        let _ = writeln!(out, "declare ptr @malloc(i64)");
        let _ = writeln!(out, "declare ptr @realloc(ptr, i64)");
        let _ = writeln!(out, "declare void @free(ptr)");
        let _ = writeln!(out, "declare ptr @memcpy(ptr, ptr, i64)");
        let _ = writeln!(out, "declare ptr @memmove(ptr, ptr, i64)");
        let _ = writeln!(out, "declare i32 @memcmp(ptr, ptr, i64)");
        let _ = writeln!(out);
    }
}

/// [E-Exhaust]: asks whether `malloc` or `realloc` gave the `bytes` bytes of
/// storage at `ptr`. A null pointer for a size that is not zero is storage
/// the host refused, and the execution ends `exhausted` in `@vn2_exhaust`,
/// which traps in a program and goes back to `@main` in the native harness
/// (RB17). A null pointer for no bytes is storage too: C lets `malloc(0)`
/// give one, and `realloc(p, 0)` free `p`. The code goes on in the block
/// `{label}_given`; `label` names the registers and blocks of the check.
fn emit_storage_check(out: &mut String, ptr: &str, bytes: &str, label: &str) {
    let _ = writeln!(
        out,
        "  %{label}_null = icmp eq ptr {ptr}, null\n  %{label}_sized = icmp ne i64 {bytes}, 0\n  %{label}_refused = and i1 %{label}_null, %{label}_sized\n  br i1 %{label}_refused, label %{label}_exhausted, label %{label}_given\n{label}_exhausted:\n  call void @vn2_exhaust()\n  unreachable\n{label}_given:"
    );
}

/// The capacity that a vector or a map of `u` lengths grows to, and its size
/// in bytes for elements of `stride` bytes (RB17, [E-Exhaust]): twice `held`,
/// or `need` where that is more, but never past `isize.max`, whose bit marks
/// a tail ([`vector_tail_bit`]). Where `need` passes `isize.max`, or the size
/// passes what an `i64` holds, the execution ends `exhausted`, at the host's
/// choice, before anything changes. Gives the registers of the capacity and
/// of the size; `label` names the registers and blocks, and the code goes
/// on in the block `{label}_sized`.
fn emit_grown_capacity(
    out: &mut String,
    u: &str,
    held: &str,
    need: &str,
    stride: &str,
    label: &str,
) -> (String, String) {
    let max = if u == "i64" {
        i64::MAX.to_string()
    } else {
        i32::MAX.to_string()
    };
    let _ = writeln!(
        out,
        "  %{label}_twice = shl {u} {held}, 1\n  %{label}_wide = icmp ugt {u} {need}, %{label}_twice\n  %{label}_want = select i1 %{label}_wide, {u} {need}, {u} %{label}_twice\n  %{label}_past = icmp slt {u} %{label}_want, 0\n  %{label}_cap = select i1 %{label}_past, {u} {max}, {u} %{label}_want\n  %{label}_short = icmp slt {u} {need}, 0\n  %{label}_cap128 = zext {u} %{label}_cap to i128\n  %{label}_stride128 = zext i64 {stride} to i128\n  %{label}_wbytes = mul i128 %{label}_cap128, %{label}_stride128\n  %{label}_huge = icmp ugt i128 %{label}_wbytes, {}\n  %{label}_fail = or i1 %{label}_short, %{label}_huge\n  br i1 %{label}_fail, label %{label}_exhausted, label %{label}_sized\n{label}_exhausted:\n  call void @vn2_exhaust()\n  unreachable\n{label}_sized:\n  %{label}_bytes = trunc i128 %{label}_wbytes to i64",
        u64::MAX
    );
    (format!("%{label}_cap"), format!("%{label}_bytes"))
}

/// The limit of the stack of each thread and the check of a call within a
/// cycle of the call graph (review finding RB30, the author's choice of
/// 13 December 2026). The first entry on a thread, a `vn2_call_*` or the
/// harness's `main`, asks the system for the bounds of the thread's stack,
/// and the limit is its lowest address plus a reserve: an eighth of the
/// stack, at least 64 KiB and at most half of it, for what runs below a
/// check (the calls of a chain without a cycle and the host's controls).
/// Where the bounds cannot be had the limit stays 0, and no check fails.
/// The check reads the address of the frame that calls, which a sanitizer
/// that moves locals to the heap leaves on the stack.
/// The module is compiled for the system the compiler runs on, as it
/// already is, since it names no target; the bounds are asked of Darwin
/// with `pthread_get_stackaddr_np` and `pthread_get_stacksize_np`, and of
/// Linux with `pthread_getattr_np` and `pthread_attr_getstack`.
fn stack_support() -> String {
    let find = if cfg!(target_os = "macos") {
        "declare ptr @pthread_self()
declare ptr @pthread_get_stackaddr_np(ptr)
declare i64 @pthread_get_stacksize_np(ptr)

define internal void @vn2_stack_enter() noinline nounwind {
entry:
  %old = load i64, ptr @vn2_stack_limit
  %known = icmp ne i64 %old, 0
  br i1 %known, label %done, label %find
find:
  %self = call ptr @pthread_self()
  %high = call ptr @pthread_get_stackaddr_np(ptr %self)
  %size = call i64 @pthread_get_stacksize_np(ptr %self)
  %top = ptrtoint ptr %high to i64
  %low = sub i64 %top, %size
"
    } else {
        "declare i64 @pthread_self()
declare i32 @pthread_getattr_np(i64, ptr)
declare i32 @pthread_attr_getstack(ptr, ptr, ptr)
declare i32 @pthread_attr_destroy(ptr)

define internal void @vn2_stack_enter() noinline nounwind {
entry:
  %attr = alloca [128 x i8], align 16
  %addr = alloca ptr, align 8
  %bytes = alloca i64, align 8
  %old = load i64, ptr @vn2_stack_limit
  %known = icmp ne i64 %old, 0
  br i1 %known, label %done, label %ask
ask:
  %self = call i64 @pthread_self()
  %asked = call i32 @pthread_getattr_np(i64 %self, ptr %attr)
  %given = icmp eq i32 %asked, 0
  br i1 %given, label %find, label %done
find:
  %read = call i32 @pthread_attr_getstack(ptr %attr, ptr %addr, ptr %bytes)
  %freed = call i32 @pthread_attr_destroy(ptr %attr)
  %base = load ptr, ptr %addr
  %size = load i64, ptr %bytes
  %low = ptrtoint ptr %base to i64
"
    };
    format!(
        "@vn2_stack_limit = internal thread_local global i64 0
{find}  %eighth = lshr i64 %size, 3
  %small = icmp ult i64 %eighth, 65536
  %floor = select i1 %small, i64 65536, i64 %eighth
  %half = lshr i64 %size, 1
  %over = icmp ugt i64 %floor, %half
  %reserve = select i1 %over, i64 %half, i64 %floor
  %limit = add i64 %low, %reserve
  store i64 %limit, ptr @vn2_stack_limit
  br label %done
done:
  ret void
}}

declare ptr @llvm.frameaddress.p0(i32)

define internal fastcc void @vn2_stack_check_at(i64 %limit) alwaysinline nounwind {{
entry:
  %frame = call ptr @llvm.frameaddress.p0(i32 0)
  %at = ptrtoint ptr %frame to i64
  %past = icmp ult i64 %at, %limit
  br i1 %past, label %exhausted, label %room, !prof !{{!\"branch_weights\", i32 1, i32 1048575}}
exhausted:
  call void @vn2_exhaust()
  unreachable
room:
  ret void
}}

define internal fastcc void @vn2_stack_check() alwaysinline nounwind {{
entry:
  %frame = call ptr @llvm.frameaddress.p0(i32 0)
  %at = ptrtoint ptr %frame to i64
  %limit = load i64, ptr @vn2_stack_limit
  %past = icmp ult i64 %at, %limit
  br i1 %past, label %exhausted, label %room, !prof !{{!\"branch_weights\", i32 1, i32 1048575}}
exhausted:
  call void @vn2_exhaust()
  unreachable
room:
  ret void
}}

"
    )
}

fn emit_runtime_helpers(out: &mut String, reg: &RuntimeRegistry<'_>) {
    if !reg.cyclic.is_empty() {
        out.push_str(&stack_support());
    }
    let program = reg.program;
    let u = reg.usize_ty;
    let ub = reg.usize_bits;

    for declaration in &reg.needed_intrinsics {
        let _ = writeln!(out, "{declaration}");
    }
    if !reg.needed_intrinsics.is_empty() {
        let _ = writeln!(out);
    }

    if !reg.instrumented {
        // [E-Exhaust] in a program: storage that the host refuses ends the
        // execution as its system ends a process, and leaves what it holds
        // to the host. The native harness defines its own, which ends the
        // run and goes on with the next.
        let _ = writeln!(
            out,
            "declare void @llvm.trap()\n\ndefine internal void @vn2_exhaust() cold noreturn nounwind {{\n  call void @llvm.trap()\n  unreachable\n}}\n"
        );
        // [E-Rest] in a program ([R7]): the scheduler has no task to give
        // the turn and no operation of the host to wait for, and the host,
        // asked in that turn, cancelled no root. The execution ends
        // `deadlocked` as its system ends a process. The native harness
        // defines its own, which ends the run and goes on with the next.
        if reg.has_task_sets || reg.needed_take_alone || reg.needed_first {
            let _ = writeln!(
                out,
                "define internal void @vn2_deadlock() cold noreturn nounwind {{\n  call void @llvm.trap()\n  unreachable\n}}\n"
            );
        }
    }
    links::emit_support(out, reg);
    first::emit_support(out, reg);

    let zext_u_to_64 = |val: &str, tmp: &mut String, out_buf: &mut String| -> String {
        if u == "i64" {
            val.to_string()
        } else {
            let _ = writeln!(out_buf, "  {tmp} = zext i32 {val} to i64");
            tmp.clone()
        }
    };
    let trunc_64_to_u = |val: &str, tmp: &mut String, out_buf: &mut String| -> String {
        if u == "i64" {
            val.to_string()
        } else {
            let _ = writeln!(out_buf, "  {tmp} = trunc i64 {val} to i32");
            tmp.clone()
        }
    };

    if reg.needed_text_join {
        text_join::runtime(out, u);
    }
    if reg.needed_utf8_prefix {
        as_text::runtime(out, u);
    }

    if reg.needed_str {
        // @vn2_str_drop(ptr %s)
        let _ = writeln!(
            out,
            "define internal fastcc void @vn2_str_drop(ptr %s) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(
            out,
            "  %p_p = getelementptr %vn2.string, ptr %s, i32 0, i32 0"
        );
        let _ = writeln!(
            out,
            "  %c_p = getelementptr %vn2.string, ptr %s, i32 0, i32 2"
        );
        let _ = writeln!(out, "  %cap = load {u}, ptr %c_p");
        let _ = writeln!(out, "  %owned = icmp ne {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %owned, label %do_free, label %done");
        let _ = writeln!(out, "do_free:");
        let _ = writeln!(out, "  %p = load ptr, ptr %p_p");
        let _ = writeln!(out, "  call void @free(ptr %p)");
        let _ = writeln!(out, "  br label %done");
        let _ = writeln!(out, "done:");
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "}}\n");

        // @vn2_str_clone(ptr %s) -> %vn2.string
        let _ = writeln!(
            out,
            "define internal fastcc %vn2.string @vn2_str_clone(ptr %s) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %v = load %vn2.string, ptr %s");
        let _ = writeln!(out, "  %len = extractvalue %vn2.string %v, 1");
        let _ = writeln!(out, "  %is_empty = icmp eq {u} %len, 0");
        let _ = writeln!(out, "  br i1 %is_empty, label %ret_empty, label %nonempty");
        let _ = writeln!(out, "ret_empty:");
        let _ = writeln!(out, "  ret %vn2.string zeroinitializer");
        let _ = writeln!(out, "nonempty:");
        let _ = writeln!(out, "  %cap = extractvalue %vn2.string %v, 2");
        let _ = writeln!(out, "  %static = icmp eq {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %static, label %ret_static, label %copy");
        let _ = writeln!(out, "ret_static:");
        let _ = writeln!(out, "  ret %vn2.string %v");
        let _ = writeln!(out, "copy:");
        let _ = writeln!(out, "  %p = extractvalue %vn2.string %v, 0");
        let _ = writeln!(out, "  %new_cap = add {u} %len, 1");
        let _ = writeln!(out, "  %over = icmp eq {u} %new_cap, 0");
        let _ = writeln!(out, "  br i1 %over, label %exhausted, label %alloc");
        let _ = writeln!(out, "exhausted:");
        let _ = writeln!(out, "  call void @vn2_exhaust()");
        let _ = writeln!(out, "  unreachable");
        let _ = writeln!(out, "alloc:");
        let mut l64 = "%l64".to_string();
        let mut nc64 = "%nc64".to_string();
        let len64 = zext_u_to_64("%len", &mut l64, out);
        let ncap64 = zext_u_to_64("%new_cap", &mut nc64, out);
        let _ = writeln!(out, "  %buf = call ptr @malloc(i64 {ncap64})");
        emit_storage_check(out, "%buf", &ncap64, "buf");
        let _ = writeln!(out, "  call ptr @memcpy(ptr %buf, ptr %p, i64 {len64})");
        let _ = writeln!(out, "  %nul = getelementptr i8, ptr %buf, i64 {len64}");
        let _ = writeln!(out, "  store i8 0, ptr %nul");
        let _ = writeln!(out, "  %s0 = insertvalue %vn2.string undef, ptr %buf, 0");
        let _ = writeln!(out, "  %s1 = insertvalue %vn2.string %s0, {u} %len, 1");
        let _ = writeln!(out, "  %s2 = insertvalue %vn2.string %s1, {u} %new_cap, 2",);
        let _ = writeln!(out, "  ret %vn2.string %s2");
        let _ = writeln!(out, "}}\n");

        // @vn2_str_eq(ptr %a, ptr %b) -> i1
        let _ = writeln!(
            out,
            "define internal fastcc i1 @vn2_str_eq(ptr %a, ptr %b) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %va = load %vn2.string, ptr %a");
        let _ = writeln!(out, "  %vb = load %vn2.string, ptr %b");
        let _ = writeln!(out, "  %la = extractvalue %vn2.string %va, 1");
        let _ = writeln!(out, "  %lb = extractvalue %vn2.string %vb, 1");
        let _ = writeln!(out, "  %same_len = icmp eq {u} %la, %lb");
        let _ = writeln!(out, "  br i1 %same_len, label %chk_zero, label %diff");
        let _ = writeln!(out, "chk_zero:");
        let _ = writeln!(out, "  %is_z = icmp eq {u} %la, 0");
        let _ = writeln!(out, "  br i1 %is_z, label %same, label %cmp_bytes");
        let _ = writeln!(out, "cmp_bytes:");
        let _ = writeln!(out, "  %pa = extractvalue %vn2.string %va, 0");
        let _ = writeln!(out, "  %pb = extractvalue %vn2.string %vb, 0");
        let mut la64 = "%la64".to_string();
        let l_arg = zext_u_to_64("%la", &mut la64, out);
        let _ = writeln!(
            out,
            "  %rc = call i32 @memcmp(ptr %pa, ptr %pb, i64 {l_arg})"
        );
        let _ = writeln!(out, "  %eq = icmp eq i32 %rc, 0");
        let _ = writeln!(out, "  ret i1 %eq");
        let _ = writeln!(out, "same:");
        let _ = writeln!(out, "  ret i1 true");
        let _ = writeln!(out, "diff:");
        let _ = writeln!(out, "  ret i1 false");
        let _ = writeln!(out, "}}\n");

        // @vn2_str_cmp(ptr %a, ptr %b) -> i32
        let _ = writeln!(
            out,
            "define internal fastcc i32 @vn2_str_cmp(ptr %a, ptr %b) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %va = load %vn2.string, ptr %a");
        let _ = writeln!(out, "  %vb = load %vn2.string, ptr %b");
        let _ = writeln!(out, "  %la = extractvalue %vn2.string %va, 1");
        let _ = writeln!(out, "  %lb = extractvalue %vn2.string %vb, 1");
        let _ = writeln!(out, "  %a_lt = icmp ult {u} %la, %lb");
        let _ = writeln!(out, "  %minl = select i1 %a_lt, {u} %la, {u} %lb");
        let _ = writeln!(out, "  %has = icmp ne {u} %minl, 0");
        let _ = writeln!(out, "  br i1 %has, label %do_memcmp, label %cmp_len");
        let _ = writeln!(out, "do_memcmp:");
        let _ = writeln!(out, "  %pa = extractvalue %vn2.string %va, 0");
        let _ = writeln!(out, "  %pb = extractvalue %vn2.string %vb, 0");
        let mut m64 = "%m64".to_string();
        let m_arg = zext_u_to_64("%minl", &mut m64, out);
        let _ = writeln!(
            out,
            "  %mc = call i32 @memcmp(ptr %pa, ptr %pb, i64 {m_arg})"
        );
        let _ = writeln!(out, "  %nz = icmp ne i32 %mc, 0");
        let _ = writeln!(out, "  br i1 %nz, label %ret_mc, label %cmp_len");
        let _ = writeln!(out, "ret_mc:");
        let _ = writeln!(out, "  ret i32 %mc");
        let _ = writeln!(out, "cmp_len:");
        let _ = writeln!(out, "  %eq = icmp eq {u} %la, %lb");
        let _ = writeln!(out, "  br i1 %eq, label %ret_zero, label %not_eq");
        let _ = writeln!(out, "ret_zero:");
        let _ = writeln!(out, "  ret i32 0");
        let _ = writeln!(out, "not_eq:");
        let _ = writeln!(out, "  %res = select i1 %a_lt, i32 -1, i32 1");
        let _ = writeln!(out, "  ret i32 %res");
        let _ = writeln!(out, "}}\n");

        out.push_str(&include_str!("codegen/string_trim.ll").replace("USIZE", u));
        let mut leading = String::new();
        let mut trailing = String::new();
        let first = zext_u_to_64("%fs", &mut "%first.offset".into(), &mut leading);
        let past = zext_u_to_64("%fe", &mut "%past.offset".into(), &mut trailing);
        let _ = writeln!(
            out,
            r#"
define internal fastcc %vn2.string @vn2_str_trim(ptr %s) nounwind {{
entry:
  %v = load %vn2.string, ptr %s
  %p = extractvalue %vn2.string %v, 0
  %len = extractvalue %vn2.string %v, 1
  br label %leading
leading:
  %fs = phi {u} [ 0, %entry ], [ %advanced, %lead.next ]
  %remaining = sub {u} %len, %fs
  %empty = icmp eq {u} %remaining, 0
  br i1 %empty, label %ret_z, label %lead.check
lead.check:
{leading}  %first = getelementptr i8, ptr %p, i64 {first}
  %left.width = call fastcc {u} @vn2_trim_width(ptr %first, {u} %remaining, i1 false)
  %keep.first = icmp eq {u} %left.width, 0
  br i1 %keep.first, label %trailing, label %lead.next
lead.next:
  %advanced = add {u} %fs, %left.width
  br label %leading
trailing:
  %fe = phi {u} [ %len, %lead.check ], [ %retreated, %trail.next ]
  %nlen = sub {u} %fe, %fs
{trailing}  %past = getelementptr i8, ptr %p, i64 {past}
  %right.width = call fastcc {u} @vn2_trim_width(ptr %past, {u} %nlen, i1 true)
  %keep.last = icmp eq {u} %right.width, 0
  br i1 %keep.last, label %do_alloc, label %trail.next
trail.next:
  %retreated = sub {u} %fe, %right.width
  br label %trailing
ret_z:
  ret %vn2.string zeroinitializer"#
        );
        let _ = writeln!(out, "do_alloc:");
        let _ = writeln!(out, "  %cap = add {u} %nlen, 1");
        let _ = writeln!(out, "  %over = icmp eq {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %over, label %exhausted, label %alloc");
        let _ = writeln!(out, "exhausted:");
        let _ = writeln!(out, "  call void @vn2_exhaust()");
        let _ = writeln!(out, "  unreachable");
        let _ = writeln!(out, "alloc:");
        let mut nl64 = "%nl64".to_string();
        let mut cp64 = "%cp64".to_string();
        let nlen64 = zext_u_to_64("%nlen", &mut nl64, out);
        let ncap64 = zext_u_to_64("%cap", &mut cp64, out);
        let _ = writeln!(out, "  %dst = call ptr @malloc(i64 {ncap64})");
        emit_storage_check(out, "%dst", &ncap64, "dst");
        let _ = writeln!(
            out,
            "  call ptr @memcpy(ptr %dst, ptr %first, i64 {nlen64})"
        );
        let _ = writeln!(out, "  %zpos = getelementptr i8, ptr %dst, i64 {nlen64}");
        let _ = writeln!(out, "  store i8 0, ptr %zpos");
        let _ = writeln!(out, "  %r0 = insertvalue %vn2.string undef, ptr %dst, 0");
        let _ = writeln!(out, "  %r1 = insertvalue %vn2.string %r0, {u} %nlen, 1");
        let _ = writeln!(out, "  %r2 = insertvalue %vn2.string %r1, {u} %cap, 2");
        let _ = writeln!(out, "  ret %vn2.string %r2");
        let _ = writeln!(out, "}}\n");
    }

    if reg.needed_vec_grow || reg.needed_vec_release {
        // @vn2_vec_release(ptr %data, usize %cap, i64 %stride): frees the
        // storage of a vector: none for capacity 0 (empty, or a static
        // vector of the host), the buffer at `data` for a vector of its own,
        // and for a tail the buffer that begins `cap & ~tail` elements
        // before `data`.
        let tail = vector_tail_bit(ub);
        let _ = writeln!(
            out,
            "define internal fastcc void @vn2_vec_release(ptr %data, {u} %cap, i64 %stride) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %none = icmp eq {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %none, label %done, label %some");
        let _ = writeln!(out, "some:");
        let _ = writeln!(out, "  %is_tail = icmp slt {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %is_tail, label %rest, label %whole");
        let _ = writeln!(out, "whole:");
        let _ = writeln!(out, "  call void @free(ptr %data)");
        let _ = writeln!(out, "  br label %done");
        let _ = writeln!(out, "rest:");
        let _ = writeln!(out, "  %off = xor {u} %cap, {tail}");
        let mut off_tmp = "%off64".to_string();
        let off64 = zext_u_to_64("%off", &mut off_tmp, out);
        let _ = writeln!(out, "  %back = mul i64 {off64}, %stride");
        let _ = writeln!(out, "  %neg = sub i64 0, %back");
        let _ = writeln!(out, "  %base = getelementptr i8, ptr %data, i64 %neg");
        let _ = writeln!(out, "  call void @free(ptr %base)");
        let _ = writeln!(out, "  br label %done");
        let _ = writeln!(out, "done:");
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "}}\n");

        // @vn2_vec_grow(ptr %v, i64 %stride): makes room for one element
        // more. A vector with a buffer of its own doubles it in place. A
        // tail moves its elements to the front of its storage, which holds
        // `offset + len` of them, and owns it then, with room for `offset`
        // more (at least one). Any other (empty, or static) moves its
        // elements into a new buffer of twice its length, or of four
        // elements, and releases what it had. No capacity passes
        // `isize.max` (`emit_grown_capacity`).
        let _ = writeln!(
            out,
            "define internal fastcc void @vn2_vec_grow(ptr %v, i64 %stride) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %dp = getelementptr %vn2.vec, ptr %v, i32 0, i32 0");
        let _ = writeln!(out, "  %lp = getelementptr %vn2.vec, ptr %v, i32 0, i32 1");
        let _ = writeln!(out, "  %cp = getelementptr %vn2.vec, ptr %v, i32 0, i32 2");
        let _ = writeln!(out, "  %data = load ptr, ptr %dp");
        let _ = writeln!(out, "  %len = load {u}, ptr %lp");
        let _ = writeln!(out, "  %cap = load {u}, ptr %cp");
        let _ = writeln!(out, "  %own = icmp sgt {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %own, label %double, label %other");
        let _ = writeln!(out, "other:");
        let _ = writeln!(out, "  %is_tail = icmp slt {u} %cap, 0");
        let _ = writeln!(out, "  br i1 %is_tail, label %front, label %fresh");
        let _ = writeln!(out, "front:");
        let _ = writeln!(
            out,
            "  call fastcc void @vn2_vec_front(ptr %v, i64 %stride)"
        );
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "double:");
        let _ = writeln!(out, "  %dneed = add {u} %len, 1");
        let (dcap, dbytes) = emit_grown_capacity(out, u, "%cap", "%dneed", "%stride", "vec_double");
        let _ = writeln!(out, "  %nd = call ptr @realloc(ptr %data, i64 {dbytes})");
        emit_storage_check(out, "%nd", &dbytes, "nd");
        let _ = writeln!(out, "  store ptr %nd, ptr %dp");
        let _ = writeln!(out, "  store {u} {dcap}, ptr %cp");
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "fresh:");
        let _ = writeln!(out, "  %is_z = icmp eq {u} %len, 0");
        let _ = writeln!(out, "  %fheld = select i1 %is_z, {u} 2, {u} %len");
        let _ = writeln!(out, "  %fneed = add {u} %len, 1");
        let (ncap, fbytes) =
            emit_grown_capacity(out, u, "%fheld", "%fneed", "%stride", "vec_fresh");
        let _ = writeln!(out, "  %fresh_data = call ptr @malloc(i64 {fbytes})");
        emit_storage_check(out, "%fresh_data", &fbytes, "fresh_data");
        let _ = writeln!(out, "  br i1 %is_z, label %moved, label %copy");
        let _ = writeln!(out, "copy:");
        let mut len_tmp = "%len64".to_string();
        let len64 = zext_u_to_64("%len", &mut len_tmp, out);
        let _ = writeln!(out, "  %lbytes = mul i64 {len64}, %stride");
        let _ = writeln!(
            out,
            "  call ptr @memcpy(ptr %fresh_data, ptr %data, i64 %lbytes)"
        );
        let _ = writeln!(out, "  br label %moved");
        let _ = writeln!(out, "moved:");
        let _ = writeln!(
            out,
            "  call fastcc void @vn2_vec_release(ptr %data, {u} %cap, i64 %stride)"
        );
        let _ = writeln!(out, "  store ptr %fresh_data, ptr %dp");
        let _ = writeln!(out, "  store {u} {ncap}, ptr %cp");
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "}}\n");

        // @vn2_vec_grown(ptr %data, usize %len, usize %cap, i64 %stride):
        // `@vn2_vec_grow` on a vector given by its fields, which returns
        // the new data and capacity (the length is as it was). It is cold
        // and out of line, so that a loop that pushes keeps its vector in
        // registers: a vector whose address went to a call would live in
        // memory, and each push would load the capacity and store the
        // length (measured on `experiments/sequence_storage`), while the
        // whole of growing inlined into each push made the loop too large
        // to be inlined into its caller.
        let _ = writeln!(
            out,
            "define internal fastcc {{ ptr, {u} }} @vn2_vec_grown(ptr %data, {u} %len, {u} %cap, i64 %stride) cold noinline nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %v = alloca %vn2.vec");
        let _ = writeln!(out, "  %dp = getelementptr %vn2.vec, ptr %v, i32 0, i32 0");
        let _ = writeln!(out, "  %lp = getelementptr %vn2.vec, ptr %v, i32 0, i32 1");
        let _ = writeln!(out, "  %cp = getelementptr %vn2.vec, ptr %v, i32 0, i32 2");
        let _ = writeln!(out, "  store ptr %data, ptr %dp");
        let _ = writeln!(out, "  store {u} %len, ptr %lp");
        let _ = writeln!(out, "  store {u} %cap, ptr %cp");
        let _ = writeln!(out, "  call fastcc void @vn2_vec_grow(ptr %v, i64 %stride)");
        let _ = writeln!(out, "  %nd = load ptr, ptr %dp");
        let _ = writeln!(out, "  %nc = load {u}, ptr %cp");
        let _ = writeln!(out, "  %r0 = insertvalue {{ ptr, {u} }} poison, ptr %nd, 0");
        let _ = writeln!(out, "  %r1 = insertvalue {{ ptr, {u} }} %r0, {u} %nc, 1");
        let _ = writeln!(out, "  ret {{ ptr, {u} }} %r1");
        let _ = writeln!(out, "}}\n");

        // @vn2_vec_front(ptr %v, i64 %stride): a tail (of a vector, or of a
        // map, which has the same layout) moves its elements to the front of
        // its storage and owns it. The storage holds `offset + len` of them,
        // since a `take` or a `pop_first` only moves `data` on, so the tail
        // has room for `offset` more, at least one, and nothing is allocated.
        let _ = writeln!(
            out,
            "define internal fastcc void @vn2_vec_front(ptr %v, i64 %stride) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %dp = getelementptr %vn2.vec, ptr %v, i32 0, i32 0");
        let _ = writeln!(out, "  %lp = getelementptr %vn2.vec, ptr %v, i32 0, i32 1");
        let _ = writeln!(out, "  %cp = getelementptr %vn2.vec, ptr %v, i32 0, i32 2");
        let _ = writeln!(out, "  %data = load ptr, ptr %dp");
        let _ = writeln!(out, "  %len = load {u}, ptr %lp");
        let _ = writeln!(out, "  %cap = load {u}, ptr %cp");
        let _ = writeln!(out, "  %off = xor {u} %cap, {tail}");
        let mut toff_tmp = "%toff64".to_string();
        let toff64 = zext_u_to_64("%off", &mut toff_tmp, out);
        let _ = writeln!(out, "  %back = mul i64 {toff64}, %stride");
        let _ = writeln!(out, "  %neg = sub i64 0, %back");
        let _ = writeln!(out, "  %base = getelementptr i8, ptr %data, i64 %neg");
        let mut tlen_tmp = "%tlen64".to_string();
        let tlen64 = zext_u_to_64("%len", &mut tlen_tmp, out);
        let _ = writeln!(out, "  %tbytes = mul i64 {tlen64}, %stride");
        let _ = writeln!(
            out,
            "  call ptr @memmove(ptr %base, ptr %data, i64 %tbytes)"
        );
        let _ = writeln!(out, "  %held = add {u} %off, %len");
        let _ = writeln!(out, "  store ptr %base, ptr %dp");
        let _ = writeln!(out, "  store {u} %held, ptr %cp");
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "}}\n");

        // @vn2_vec_own(ptr %data, usize %len, i64 %stride): a buffer of its
        // own with a copy of the `len` elements at `data`, for a static
        // vector or map that `take` or `pop_first` is given. Out of line and
        // cold, so that a loop that consumes a vector keeps no count of bytes
        // and no registers for the copy that it makes at most once.
        let _ = writeln!(
            out,
            "define internal preserve_mostcc ptr @vn2_vec_own(ptr %data, {u} %len, i64 %stride) cold noinline nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let mut olen_tmp = "%olen64".to_string();
        let olen64 = zext_u_to_64("%len", &mut olen_tmp, out);
        let _ = writeln!(out, "  %bytes = mul i64 {olen64}, %stride");
        let _ = writeln!(out, "  %copy = call ptr @malloc(i64 %bytes)");
        emit_storage_check(out, "%copy", "%bytes", "copy");
        let _ = writeln!(out, "  call ptr @memcpy(ptr %copy, ptr %data, i64 %bytes)");
        let _ = writeln!(out, "  ret ptr %copy");
        let _ = writeln!(out, "}}\n");
    }

    // Iterate registered type helpers cleanly. Notice we collect snapshots in
    // fixed order since all transitive requirements were registered beforehand.
    let eq_ids: Vec<usize> = reg.needed_eq.iter().copied().collect();
    for tid in eq_ids {
        emit_type_eq(out, reg, tid);
    }
    let cmp_ids: Vec<usize> = reg.needed_cmp.iter().copied().collect();
    for tid in cmp_ids {
        emit_type_cmp(out, reg, tid);
    }
    let clone_ids: Vec<usize> = reg.needed_clone.iter().copied().collect();
    for tid in clone_ids {
        emit_type_clone(out, reg, tid);
    }
    let drop_ids: Vec<usize> = reg.needed_drop.iter().copied().collect();
    for tid in drop_ids {
        emit_type_cleanup(out, reg, tid, false);
    }
    let rel_ids: Vec<usize> = reg.needed_release.iter().copied().collect();
    for tid in rel_ids {
        emit_type_cleanup(out, reg, tid, true);
    }
    for mid in 0..reg.registered_maps.len() {
        emit_map_ops(out, reg, mid, &trunc_64_to_u, &zext_u_to_64);
        let _ = (program, ub);
    }
}

fn emit_type_eq(out: &mut String, reg: &RuntimeRegistry<'_>, tid: usize) {
    let program = reg.program;
    let ty = &reg.registered_types[tid];
    let u = reg.usize_ty;
    let ll = llvm_ty(program, ty, reg.usize_bits);
    let _ = writeln!(
        out,
        "define internal fastcc i1 @vn2_eq_{tid}(ptr %a, ptr %b) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    match ty {
        Type::Bool | Type::Int(_) | Type::Resource(_, _) => {
            let _ = writeln!(out, "  %va = load {ll}, ptr %a");
            let _ = writeln!(out, "  %vb = load {ll}, ptr %b");
            let _ = writeln!(out, "  %r = icmp eq {ll} %va, %vb");
            let _ = writeln!(out, "  ret i1 %r");
        }
        Type::String => {
            let _ = writeln!(out, "  %r = call fastcc i1 @vn2_str_eq(ptr %a, ptr %b)");
            let _ = writeln!(out, "  ret i1 %r");
        }
        Type::Struct(sid, _) => {
            let fields = &program.structs[*sid].fields;
            for (fi, f) in fields.iter().enumerate() {
                let ftid = reg.type_ids[f.ty.deref_type()];
                let _ = writeln!(
                    out,
                    "  %fa_{fi} = getelementptr {ll}, ptr %a, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  %fb_{fi} = getelementptr {ll}, ptr %b, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  %ok_{fi} = call fastcc i1 @vn2_eq_{ftid}(ptr %fa_{fi}, ptr %fb_{fi})"
                );
                let _ = writeln!(out, "  br i1 %ok_{fi}, label %next_{fi}, label %ret_false");
                let _ = writeln!(out, "next_{fi}:");
            }
            let _ = writeln!(out, "  ret i1 true");
            let _ = writeln!(out, "ret_false:");
            let _ = writeln!(out, "  ret i1 false");
        }
        Type::Variant(vid, _) => {
            if is_unit_variant(program, *vid) {
                let _ = writeln!(out, "  %ta = load i32, ptr %a");
                let _ = writeln!(out, "  %tb = load i32, ptr %b");
                let _ = writeln!(out, "  %r = icmp eq i32 %ta, %tb");
                let _ = writeln!(out, "  ret i1 %r");
            } else {
                emit_tagged_eq(
                    out,
                    reg,
                    tid,
                    &ll,
                    |k| format!("%vn2.variant.{vid}.c{k}"),
                    program.variants[*vid]
                        .constructors
                        .iter()
                        .map(|c| &c.fields),
                );
            }
        }
        Type::Outcome(oid, _) => {
            if is_unit_outcome(program, *oid) {
                let _ = writeln!(out, "  %ta = load i32, ptr %a");
                let _ = writeln!(out, "  %tb = load i32, ptr %b");
                let _ = writeln!(out, "  %r = icmp eq i32 %ta, %tb");
                let _ = writeln!(out, "  ret i1 %r");
            } else {
                emit_tagged_eq(
                    out,
                    reg,
                    tid,
                    &ll,
                    |k| format!("%vn2.outcome.{oid}.a{k}"),
                    program.outcomes[*oid]
                        .alternatives
                        .iter()
                        .map(|a| &a.fields),
                );
            }
        }
        // [E-Compare]: two boxes are equal where what they hold is.
        Type::Box(inner) => {
            let itid = reg.type_ids[inner.deref_type()];
            let _ = writeln!(out, "  %ia = load ptr, ptr %a");
            let _ = writeln!(out, "  %ib = load ptr, ptr %b");
            let _ = writeln!(
                out,
                "  %r = call fastcc i1 @vn2_eq_{itid}(ptr %ia, ptr %ib)"
            );
            let _ = writeln!(out, "  ret i1 %r");
        }
        Type::Vector(elem) => {
            let etid = reg.type_ids[elem.deref_type()];
            let e_ll = llvm_ty(program, elem, reg.usize_bits);
            let _ = writeln!(out, "  %va = load %vn2.vec, ptr %a");
            let _ = writeln!(out, "  %vb = load %vn2.vec, ptr %b");
            let _ = writeln!(out, "  %la = extractvalue %vn2.vec %va, 1");
            let _ = writeln!(out, "  %lb = extractvalue %vn2.vec %vb, 1");
            let _ = writeln!(out, "  %sl = icmp eq {u} %la, %lb");
            let _ = writeln!(out, "  br i1 %sl, label %chk, label %ret_f");
            let _ = writeln!(out, "chk:");
            let _ = writeln!(out, "  %da = extractvalue %vn2.vec %va, 0");
            let _ = writeln!(out, "  %db = extractvalue %vn2.vec %vb, 0");
            let _ = writeln!(out, "  %i_s = alloca {u}");
            let _ = writeln!(out, "  store {u} 0, ptr %i_s");
            let _ = writeln!(out, "  br label %lp");
            let _ = writeln!(out, "lp:");
            let _ = writeln!(out, "  %i = load {u}, ptr %i_s");
            let _ = writeln!(out, "  %more = icmp ult {u} %i, %la");
            let _ = writeln!(out, "  br i1 %more, label %elem, label %ret_t");
            let _ = writeln!(out, "elem:");
            let _ = writeln!(out, "  %ea = getelementptr {e_ll}, ptr %da, {u} %i");
            let _ = writeln!(out, "  %eb = getelementptr {e_ll}, ptr %db, {u} %i");
            let _ = writeln!(
                out,
                "  %eq = call fastcc i1 @vn2_eq_{etid}(ptr %ea, ptr %eb)"
            );
            let _ = writeln!(out, "  br i1 %eq, label %step, label %ret_f");
            let _ = writeln!(out, "step:");
            let _ = writeln!(out, "  %ni = add {u} %i, 1");
            let _ = writeln!(out, "  store {u} %ni, ptr %i_s");
            let _ = writeln!(out, "  br label %lp");
            let _ = writeln!(out, "ret_t:");
            let _ = writeln!(out, "  ret i1 true");
            let _ = writeln!(out, "ret_f:");
            let _ = writeln!(out, "  ret i1 false");
        }
        Type::Map(k, v) => {
            let ktid = reg.type_ids[k.deref_type()];
            let vtid = reg.type_ids[v.deref_type()];
            let mid = reg.map_ids[&((**k).clone(), (**v).clone())];
            let entry_ty = format!("%vn2.map_entry.{mid}");
            let _ = writeln!(out, "  %ma = load %vn2.map, ptr %a");
            let _ = writeln!(out, "  %mb = load %vn2.map, ptr %b");
            let _ = writeln!(out, "  %la = extractvalue %vn2.map %ma, 1");
            let _ = writeln!(out, "  %lb = extractvalue %vn2.map %mb, 1");
            let _ = writeln!(out, "  %sl = icmp eq {u} %la, %lb");
            let _ = writeln!(out, "  br i1 %sl, label %chk, label %ret_f");
            let _ = writeln!(out, "chk:");
            let _ = writeln!(out, "  %da = extractvalue %vn2.map %ma, 0");
            let _ = writeln!(out, "  %db = extractvalue %vn2.map %mb, 0");
            let _ = writeln!(out, "  %i_s = alloca {u}");
            let _ = writeln!(out, "  store {u} 0, ptr %i_s");
            let _ = writeln!(out, "  br label %lp");
            let _ = writeln!(out, "lp:");
            let _ = writeln!(out, "  %i = load {u}, ptr %i_s");
            let _ = writeln!(out, "  %more = icmp ult {u} %i, %la");
            let _ = writeln!(out, "  br i1 %more, label %elem, label %ret_t");
            let _ = writeln!(out, "elem:");
            if reg.map_tree.is_some() {
                // Two maps are equal where their entries are, in order,
                // whatever the shapes of their trees.
                let _ = writeln!(
                    out,
                    "  %ea = call fastcc ptr @vn2_map_entry_at_any_{mid}(ptr %a, {u} %i)"
                );
                let _ = writeln!(
                    out,
                    "  %eb = call fastcc ptr @vn2_map_entry_at_any_{mid}(ptr %b, {u} %i)"
                );
            } else {
                let _ = writeln!(out, "  %ea = getelementptr {entry_ty}, ptr %da, {u} %i");
                let _ = writeln!(out, "  %eb = getelementptr {entry_ty}, ptr %db, {u} %i");
            }
            let _ = writeln!(
                out,
                "  %ka = getelementptr {entry_ty}, ptr %ea, i32 0, i32 0"
            );
            let _ = writeln!(
                out,
                "  %kb = getelementptr {entry_ty}, ptr %eb, i32 0, i32 0"
            );
            let _ = writeln!(
                out,
                "  %keq = call fastcc i1 @vn2_eq_{ktid}(ptr %ka, ptr %kb)"
            );
            let _ = writeln!(out, "  br i1 %keq, label %chk_v, label %ret_f");
            let _ = writeln!(out, "chk_v:");
            let _ = writeln!(
                out,
                "  %va = getelementptr {entry_ty}, ptr %ea, i32 0, i32 1"
            );
            let _ = writeln!(
                out,
                "  %vb = getelementptr {entry_ty}, ptr %eb, i32 0, i32 1"
            );
            let _ = writeln!(
                out,
                "  %veq = call fastcc i1 @vn2_eq_{vtid}(ptr %va, ptr %vb)"
            );
            let _ = writeln!(out, "  br i1 %veq, label %step, label %ret_f");
            let _ = writeln!(out, "step:");
            let _ = writeln!(out, "  %ni = add {u} %i, 1");
            let _ = writeln!(out, "  store {u} %ni, ptr %i_s");
            let _ = writeln!(out, "  br label %lp");
            let _ = writeln!(out, "ret_t:");
            let _ = writeln!(out, "  ret i1 true");
            let _ = writeln!(out, "ret_f:");
            let _ = writeln!(out, "  ret i1 false");
        }
        _ => {
            let _ = writeln!(out, "  ret i1 false");
        }
    }
    let _ = writeln!(out, "}}\n");
}

fn emit_tagged_eq<'a>(
    out: &mut String,
    reg: &RuntimeRegistry<'_>,
    _tid: usize,
    ll: &str,
    sub_ty: impl Fn(usize) -> String,
    ctors: impl Iterator<Item = &'a Vec<crate::typed::Parameter>>,
) {
    let ctors_vec: Vec<&Vec<crate::typed::Parameter>> = ctors.collect();
    let _ = writeln!(out, "  %ta_p = getelementptr {ll}, ptr %a, i32 0, i32 0");
    let _ = writeln!(out, "  %tb_p = getelementptr {ll}, ptr %b, i32 0, i32 0");
    let _ = writeln!(out, "  %ta = load i32, ptr %ta_p");
    let _ = writeln!(out, "  %tb = load i32, ptr %tb_p");
    let _ = writeln!(out, "  %same_t = icmp eq i32 %ta, %tb");
    let _ = writeln!(out, "  br i1 %same_t, label %chk_pay, label %ret_false");
    let _ = writeln!(out, "chk_pay:");
    let mut cases = String::new();
    for (k, fields) in ctors_vec.iter().enumerate() {
        if fields.is_empty() {
            let _ = write!(cases, " i32 {k}, label %ret_true");
        } else {
            let _ = write!(cases, " i32 {k}, label %arm_{k}");
        }
    }
    let _ = writeln!(out, "  switch i32 %ta, label %ret_true [ {cases} ]");
    let _ = writeln!(out, "ret_true:");
    let _ = writeln!(out, "  ret i1 true");
    let _ = writeln!(out, "ret_false:");
    let _ = writeln!(out, "  ret i1 false");
    for (k, fields) in ctors_vec.iter().enumerate() {
        if fields.is_empty() {
            continue;
        }
        let s_ll = sub_ty(k);
        let _ = writeln!(out, "arm_{k}:");
        // A name of the function is written once: each arm has its own.
        let _ = writeln!(out, "  %pa_{k} = getelementptr {ll}, ptr %a, i32 0, i32 1");
        let _ = writeln!(out, "  %pb_{k} = getelementptr {ll}, ptr %b, i32 0, i32 1");
        for (fi, f) in fields.iter().enumerate() {
            let ftid = reg.type_ids[f.ty.deref_type()];
            let _ = writeln!(
                out,
                "  %fa_{k}_{fi} = getelementptr {s_ll}, ptr %pa_{k}, i32 0, i32 {fi}"
            );
            let _ = writeln!(
                out,
                "  %fb_{k}_{fi} = getelementptr {s_ll}, ptr %pb_{k}, i32 0, i32 {fi}"
            );
            let _ = writeln!(
                out,
                "  %ok_{k}_{fi} = call fastcc i1 @vn2_eq_{ftid}(ptr %fa_{k}_{fi}, ptr %fb_{k}_{fi})"
            );
            let _ = writeln!(
                out,
                "  br i1 %ok_{k}_{fi}, label %next_{k}_{fi}, label %ret_false"
            );
            let _ = writeln!(out, "next_{k}_{fi}:");
        }
        let _ = writeln!(out, "  ret i1 true");
    }
}

fn emit_type_cmp(out: &mut String, reg: &RuntimeRegistry<'_>, tid: usize) {
    let program = reg.program;
    let ty = &reg.registered_types[tid];
    let ll = llvm_ty(program, ty, reg.usize_bits);
    let _ = writeln!(
        out,
        "define internal fastcc i32 @vn2_cmp_{tid}(ptr %a, ptr %b) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    match ty {
        Type::Bool => {
            let _ = writeln!(out, "  %va = load i1, ptr %a");
            let _ = writeln!(out, "  %vb = load i1, ptr %b");
            let _ = writeln!(out, "  %ia = zext i1 %va to i32");
            let _ = writeln!(out, "  %ib = zext i1 %vb to i32");
            let _ = writeln!(out, "  %r = sub i32 %ia, %ib");
            let _ = writeln!(out, "  ret i32 %r");
        }
        Type::Int(it) => {
            let lt = if it.is_signed() { "slt" } else { "ult" };
            let gt = if it.is_signed() { "sgt" } else { "ugt" };
            let _ = writeln!(out, "  %va = load {ll}, ptr %a");
            let _ = writeln!(out, "  %vb = load {ll}, ptr %b");
            let _ = writeln!(out, "  %is_lt = icmp {lt} {ll} %va, %vb");
            let _ = writeln!(out, "  %is_gt = icmp {gt} {ll} %va, %vb");
            let _ = writeln!(out, "  %r0 = select i1 %is_gt, i32 1, i32 0");
            let _ = writeln!(out, "  %r1 = select i1 %is_lt, i32 -1, i32 %r0");
            let _ = writeln!(out, "  ret i32 %r1");
        }
        // Boxes are ordered as what they hold.
        Type::Box(inner) => {
            let itid = reg.type_ids[inner.deref_type()];
            let _ = writeln!(out, "  %ia = load ptr, ptr %a");
            let _ = writeln!(out, "  %ib = load ptr, ptr %b");
            let _ = writeln!(
                out,
                "  %r = call fastcc i32 @vn2_cmp_{itid}(ptr %ia, ptr %ib)"
            );
            let _ = writeln!(out, "  ret i32 %r");
        }
        Type::Resource(_, _) => {
            let _ = writeln!(out, "  %va = load ptr, ptr %a");
            let _ = writeln!(out, "  %vb = load ptr, ptr %b");
            let _ = writeln!(out, "  %ia = ptrtoint ptr %va to i64");
            let _ = writeln!(out, "  %ib = ptrtoint ptr %vb to i64");
            let _ = writeln!(out, "  %is_lt = icmp ult i64 %ia, %ib");
            let _ = writeln!(out, "  %is_gt = icmp ugt i64 %ia, %ib");
            let _ = writeln!(out, "  %r0 = select i1 %is_gt, i32 1, i32 0");
            let _ = writeln!(out, "  %r1 = select i1 %is_lt, i32 -1, i32 %r0");
            let _ = writeln!(out, "  ret i32 %r1");
        }
        Type::String => {
            let _ = writeln!(out, "  %r = call fastcc i32 @vn2_str_cmp(ptr %a, ptr %b)");
            let _ = writeln!(out, "  ret i32 %r");
        }
        Type::Struct(sid, _) => {
            for (fi, f) in program.structs[*sid].fields.iter().enumerate() {
                let ftid = reg.type_ids[f.ty.deref_type()];
                let _ = writeln!(
                    out,
                    "  %fa_{fi} = getelementptr {ll}, ptr %a, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  %fb_{fi} = getelementptr {ll}, ptr %b, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  %c_{fi} = call fastcc i32 @vn2_cmp_{ftid}(ptr %fa_{fi}, ptr %fb_{fi})"
                );
                let _ = writeln!(out, "  %nz_{fi} = icmp ne i32 %c_{fi}, 0");
                let _ = writeln!(out, "  br i1 %nz_{fi}, label %ret_{fi}, label %next_{fi}");
                let _ = writeln!(out, "ret_{fi}:");
                let _ = writeln!(out, "  ret i32 %c_{fi}");
                let _ = writeln!(out, "next_{fi}:");
            }
            let _ = writeln!(out, "  ret i32 0");
        }
        Type::Variant(vid, _) => {
            if is_unit_variant(program, *vid) {
                let _ = writeln!(out, "  %ta = load i32, ptr %a");
                let _ = writeln!(out, "  %tb = load i32, ptr %b");
                let _ = writeln!(out, "  %lt = icmp ult i32 %ta, %tb");
                let _ = writeln!(out, "  %gt = icmp ugt i32 %ta, %tb");
                let _ = writeln!(out, "  %r0 = select i1 %gt, i32 1, i32 0");
                let _ = writeln!(out, "  %r1 = select i1 %lt, i32 -1, i32 %r0");
                let _ = writeln!(out, "  ret i32 %r1");
            } else {
                let _ = writeln!(out, "  %ta_p = getelementptr {ll}, ptr %a, i32 0, i32 0");
                let _ = writeln!(out, "  %tb_p = getelementptr {ll}, ptr %b, i32 0, i32 0");
                let _ = writeln!(out, "  %ta = load i32, ptr %ta_p");
                let _ = writeln!(out, "  %tb = load i32, ptr %tb_p");
                let _ = writeln!(out, "  %same = icmp eq i32 %ta, %tb");
                let _ = writeln!(out, "  br i1 %same, label %chk_pay, label %diff_t");
                let _ = writeln!(out, "diff_t:");
                let _ = writeln!(out, "  %lt = icmp ult i32 %ta, %tb");
                let _ = writeln!(out, "  %rt = select i1 %lt, i32 -1, i32 1");
                let _ = writeln!(out, "  ret i32 %rt");
                let _ = writeln!(out, "chk_pay:");
                let mut cases = String::new();
                for (k, c) in program.variants[*vid].constructors.iter().enumerate() {
                    if c.fields.is_empty() {
                        let _ = write!(cases, " i32 {k}, label %ret_z");
                    } else {
                        let _ = write!(cases, " i32 {k}, label %arm_{k}");
                    }
                }
                let _ = writeln!(out, "  switch i32 %ta, label %ret_z [ {cases} ]");
                let _ = writeln!(out, "ret_z:");
                let _ = writeln!(out, "  ret i32 0");
                for (k, c) in program.variants[*vid].constructors.iter().enumerate() {
                    if c.fields.is_empty() {
                        continue;
                    }
                    let s_ll = format!("%vn2.variant.{vid}.c{k}");
                    let _ = writeln!(out, "arm_{k}:");
                    let _ = writeln!(out, "  %pa_{k} = getelementptr {ll}, ptr %a, i32 0, i32 1");
                    let _ = writeln!(out, "  %pb_{k} = getelementptr {ll}, ptr %b, i32 0, i32 1");
                    for (fi, f) in c.fields.iter().enumerate() {
                        let ftid = reg.type_ids[f.ty.deref_type()];
                        let _ = writeln!(
                            out,
                            "  %fa_{k}_{fi} = getelementptr {s_ll}, ptr %pa_{k}, i32 0, i32 {fi}"
                        );
                        let _ = writeln!(
                            out,
                            "  %fb_{k}_{fi} = getelementptr {s_ll}, ptr %pb_{k}, i32 0, i32 {fi}"
                        );
                        let _ = writeln!(
                            out,
                            "  %c_{k}_{fi} = call fastcc i32 @vn2_cmp_{ftid}(ptr %fa_{k}_{fi}, ptr %fb_{k}_{fi})"
                        );
                        let _ = writeln!(out, "  %nz_{k}_{fi} = icmp ne i32 %c_{k}_{fi}, 0");
                        let _ = writeln!(
                            out,
                            "  br i1 %nz_{k}_{fi}, label %ret_{k}_{fi}, label %next_{k}_{fi}"
                        );
                        let _ = writeln!(out, "ret_{k}_{fi}:");
                        let _ = writeln!(out, "  ret i32 %c_{k}_{fi}");
                        let _ = writeln!(out, "next_{k}_{fi}:");
                    }
                    let _ = writeln!(out, "  ret i32 0");
                }
            }
        }
        _ => {
            let _ = writeln!(out, "  ret i32 0");
        }
    }
    let _ = writeln!(out, "}}\n");
}

fn emit_type_clone(out: &mut String, reg: &RuntimeRegistry<'_>, tid: usize) {
    let program = reg.program;
    let ty = &reg.registered_types[tid];
    let u = reg.usize_ty;
    let ll = llvm_ty(program, ty, reg.usize_bits);
    // Functions that follow this one: the copy of one leaf of a map.
    let mut after = String::new();
    let _ = writeln!(
        out,
        "define internal fastcc {ll} @vn2_clone_{tid}(ptr %p) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    match ty {
        Type::String => {
            let _ = writeln!(out, "  %r = call fastcc %vn2.string @vn2_str_clone(ptr %p)");
            let _ = writeln!(out, "  ret %vn2.string %r");
        }
        // A clone of a box is a box of a clone, in storage of its own.
        Type::Box(inner) => {
            let itid = reg.type_ids[inner.deref_type()];
            let i_ll = llvm_ty(program, inner, reg.usize_bits);
            let _ = writeln!(out, "  %held = load ptr, ptr %p");
            let _ = writeln!(out, "  %sp = getelementptr {i_ll}, ptr null, i32 1");
            let _ = writeln!(out, "  %bytes = ptrtoint ptr %sp to i64");
            let _ = writeln!(out, "  %nbox = call ptr @malloc(i64 %bytes)");
            emit_storage_check(out, "%nbox", "%bytes", "nbox");
            let _ = writeln!(
                out,
                "  %cv = call fastcc {i_ll} @vn2_clone_{itid}(ptr %held)"
            );
            let _ = writeln!(out, "  store {i_ll} %cv, ptr %nbox");
            let _ = writeln!(out, "  ret ptr %nbox");
        }
        Type::Vector(elem) => {
            let etid = reg.type_ids[elem.deref_type()];
            let e_ll = llvm_ty(program, elem, reg.usize_bits);
            let _ = writeln!(out, "  %v = load %vn2.vec, ptr %p");
            let _ = writeln!(out, "  %data = extractvalue %vn2.vec %v, 0");
            let _ = writeln!(out, "  %len = extractvalue %vn2.vec %v, 1");
            let _ = writeln!(out, "  %is_z = icmp eq {u} %len, 0");
            let _ = writeln!(out, "  br i1 %is_z, label %ret_z, label %do_alloc");
            let _ = writeln!(out, "ret_z:");
            let _ = writeln!(out, "  ret %vn2.vec zeroinitializer");
            let _ = writeln!(out, "do_alloc:");
            let _ = writeln!(out, "  %sp = getelementptr {e_ll}, ptr null, i32 1");
            let _ = writeln!(out, "  %stride = ptrtoint ptr %sp to i64");
            let len64 = if u == "i64" {
                "%len".to_string()
            } else {
                let _ = writeln!(out, "  %len64 = zext i32 %len to i64");
                "%len64".to_string()
            };
            let _ = writeln!(out, "  %bytes = mul i64 {len64}, %stride");
            let _ = writeln!(out, "  %nbuf = call ptr @malloc(i64 %bytes)");
            emit_storage_check(out, "%nbuf", "%bytes", "nbuf");
            if needs_drop(program, elem) {
                let _ = writeln!(out, "  %i_slot = alloca {u}");
                let _ = writeln!(out, "  store {u} 0, ptr %i_slot");
                let _ = writeln!(out, "  br label %cl_loop");
                let _ = writeln!(out, "cl_loop:");
                let _ = writeln!(out, "  %i = load {u}, ptr %i_slot");
                let _ = writeln!(out, "  %cont = icmp ult {u} %i, %len");
                let _ = writeln!(out, "  br i1 %cont, label %cl_body, label %cl_done");
                let _ = writeln!(out, "cl_body:");
                let _ = writeln!(out, "  %src_p = getelementptr {e_ll}, ptr %data, {u} %i");
                let _ = writeln!(out, "  %dst_p = getelementptr {e_ll}, ptr %nbuf, {u} %i");
                let _ = writeln!(
                    out,
                    "  %cv = call fastcc {e_ll} @vn2_clone_{etid}(ptr %src_p)"
                );
                let _ = writeln!(out, "  store {e_ll} %cv, ptr %dst_p");
                let _ = writeln!(out, "  %ni = add {u} %i, 1");
                let _ = writeln!(out, "  store {u} %ni, ptr %i_slot");
                let _ = writeln!(out, "  br label %cl_loop");
                let _ = writeln!(out, "cl_done:");
            } else {
                let _ = writeln!(out, "  call ptr @memcpy(ptr %nbuf, ptr %data, i64 %bytes)");
            }
            let _ = writeln!(out, "  %v0 = insertvalue %vn2.vec undef, ptr %nbuf, 0");
            let _ = writeln!(out, "  %v1 = insertvalue %vn2.vec %v0, {u} %len, 1");
            let _ = writeln!(out, "  %v2 = insertvalue %vn2.vec %v1, {u} %len, 2");
            let _ = writeln!(out, "  ret %vn2.vec %v2");
        }
        Type::Map(k, v) => {
            let ktid = reg.type_ids[k.deref_type()];
            let vtid = reg.type_ids[v.deref_type()];
            let k_ll = llvm_ty(program, k, reg.usize_bits);
            let v_ll = llvm_ty(program, v, reg.usize_bits);
            let mid = reg.map_ids[&((**k).clone(), (**v).clone())];
            let entry_ty = format!("%vn2.map_entry.{mid}");
            let _ = writeln!(out, "  %m = load %vn2.map, ptr %p");
            let _ = writeln!(out, "  %data = extractvalue %vn2.map %m, 0");
            let _ = writeln!(out, "  %len = extractvalue %vn2.map %m, 1");
            if let Some(order) = reg.map_tree {
                // A tree is copied node by node, each leaf into storage for
                // a leaf (`codegen/map_tree.ll`).
                let tree = vector_tail_bit(reg.usize_bits);
                let _ = writeln!(
                    out,
                    "  %cap = extractvalue %vn2.map %m, 2\n  %is_tree = icmp eq {u} %cap, {tree}\n  br i1 %is_tree, label %tree, label %flat\ntree:\n  %copy = call fastcc ptr @vn2_map_clone_node_{mid}(ptr %data, ptr @vn2_clone_mapleaf_{tid})\n  %t0 = insertvalue %vn2.map undef, ptr %copy, 0\n  %t1 = insertvalue %vn2.map %t0, {u} %len, 1\n  %t2 = insertvalue %vn2.map %t1, {u} {tree}, 2\n  ret %vn2.map %t2\nflat:"
                );
                let most = order.leaf_max;
                let _ = writeln!(
                    after,
                    "define internal fastcc ptr @vn2_clone_mapleaf_{tid}(ptr %data, {u} %len) nounwind {{\nentry:\n  %sp = getelementptr {entry_ty}, ptr null, {u} {most}\n  %bytes = ptrtoint ptr %sp to i64\n  %nbuf = call ptr @malloc(i64 %bytes)"
                );
                emit_storage_check(&mut after, "%nbuf", "%bytes", "nbuf");
                if needs_drop(program, k) || needs_drop(program, v) {
                    let _ = writeln!(
                        after,
                        "  br label %cl_loop\ncl_loop:\n  %i = phi {u} [ 0, %nbuf_given ], [ %ni, %cl_body ]\n  %cont = icmp ult {u} %i, %len\n  br i1 %cont, label %cl_body, label %cl_done\ncl_body:\n  %sk = getelementptr {entry_ty}, ptr %data, {u} %i, i32 0\n  %sv = getelementptr {entry_ty}, ptr %data, {u} %i, i32 1\n  %dk = getelementptr {entry_ty}, ptr %nbuf, {u} %i, i32 0\n  %dv = getelementptr {entry_ty}, ptr %nbuf, {u} %i, i32 1\n  %ck = call fastcc {k_ll} @vn2_clone_{ktid}(ptr %sk)\n  %cv = call fastcc {v_ll} @vn2_clone_{vtid}(ptr %sv)\n  store {k_ll} %ck, ptr %dk\n  store {v_ll} %cv, ptr %dv\n  %ni = add {u} %i, 1\n  br label %cl_loop\ncl_done:"
                    );
                } else {
                    let _ = writeln!(
                        after,
                        "  %lsp = getelementptr {entry_ty}, ptr null, {u} %len\n  %lbytes = ptrtoint ptr %lsp to i64\n  call ptr @memcpy(ptr %nbuf, ptr %data, i64 %lbytes)"
                    );
                }
                let _ = writeln!(after, "  ret ptr %nbuf\n}}\n");
            }
            let _ = writeln!(out, "  %is_z = icmp eq {u} %len, 0");
            let _ = writeln!(out, "  br i1 %is_z, label %ret_z, label %do_alloc");
            let _ = writeln!(out, "ret_z:");
            let _ = writeln!(out, "  ret %vn2.map zeroinitializer");
            let _ = writeln!(out, "do_alloc:");
            let _ = writeln!(out, "  %sp = getelementptr {entry_ty}, ptr null, i32 1");
            let _ = writeln!(out, "  %stride = ptrtoint ptr %sp to i64");
            let len64 = if u == "i64" {
                "%len".to_string()
            } else {
                let _ = writeln!(out, "  %len64 = zext i32 %len to i64");
                "%len64".to_string()
            };
            let _ = writeln!(out, "  %bytes = mul i64 {len64}, %stride");
            let _ = writeln!(out, "  %nbuf = call ptr @malloc(i64 %bytes)");
            emit_storage_check(out, "%nbuf", "%bytes", "nbuf");
            if needs_drop(program, k) || needs_drop(program, v) {
                let _ = writeln!(out, "  %i_slot = alloca {u}");
                let _ = writeln!(out, "  store {u} 0, ptr %i_slot");
                let _ = writeln!(out, "  br label %cl_loop");
                let _ = writeln!(out, "cl_loop:");
                let _ = writeln!(out, "  %i = load {u}, ptr %i_slot");
                let _ = writeln!(out, "  %cont = icmp ult {u} %i, %len");
                let _ = writeln!(out, "  br i1 %cont, label %cl_body, label %cl_done");
                let _ = writeln!(out, "cl_body:");
                let _ = writeln!(out, "  %se = getelementptr {entry_ty}, ptr %data, {u} %i");
                let _ = writeln!(out, "  %de = getelementptr {entry_ty}, ptr %nbuf, {u} %i");
                let _ = writeln!(
                    out,
                    "  %sk = getelementptr {entry_ty}, ptr %se, i32 0, i32 0"
                );
                let _ = writeln!(
                    out,
                    "  %sv = getelementptr {entry_ty}, ptr %se, i32 0, i32 1"
                );
                let _ = writeln!(
                    out,
                    "  %dk = getelementptr {entry_ty}, ptr %de, i32 0, i32 0"
                );
                let _ = writeln!(
                    out,
                    "  %dv = getelementptr {entry_ty}, ptr %de, i32 0, i32 1"
                );
                let _ = writeln!(out, "  %ck = call fastcc {k_ll} @vn2_clone_{ktid}(ptr %sk)");
                let _ = writeln!(out, "  %cv = call fastcc {v_ll} @vn2_clone_{vtid}(ptr %sv)");
                let _ = writeln!(out, "  store {k_ll} %ck, ptr %dk");
                let _ = writeln!(out, "  store {v_ll} %cv, ptr %dv");
                let _ = writeln!(out, "  %ni = add {u} %i, 1");
                let _ = writeln!(out, "  store {u} %ni, ptr %i_slot");
                let _ = writeln!(out, "  br label %cl_loop");
                let _ = writeln!(out, "cl_done:");
            } else {
                let _ = writeln!(out, "  call ptr @memcpy(ptr %nbuf, ptr %data, i64 %bytes)");
            }
            let _ = writeln!(out, "  %m0 = insertvalue %vn2.map undef, ptr %nbuf, 0");
            let _ = writeln!(out, "  %m1 = insertvalue %vn2.map %m0, {u} %len, 1");
            let _ = writeln!(out, "  %m2 = insertvalue %vn2.map %m1, {u} %len, 2");
            let _ = writeln!(out, "  ret %vn2.map %m2");
        }
        Type::Struct(sid, _) if needs_drop(program, ty) => {
            let fields = &program.structs[*sid].fields;
            let _ = writeln!(out, "  %dst = alloca {ll}");
            for (fi, f) in fields.iter().enumerate() {
                let ftid = reg.type_ids[f.ty.deref_type()];
                let f_ll = llvm_ty(program, &f.ty, reg.usize_bits);
                let _ = writeln!(
                    out,
                    "  %sf_{fi} = getelementptr {ll}, ptr %p, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  %df_{fi} = getelementptr {ll}, ptr %dst, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  %cv_{fi} = call fastcc {f_ll} @vn2_clone_{ftid}(ptr %sf_{fi})"
                );
                let _ = writeln!(out, "  store {f_ll} %cv_{fi}, ptr %df_{fi}");
            }
            let _ = writeln!(out, "  %res = load {ll}, ptr %dst");
            let _ = writeln!(out, "  ret {ll} %res");
        }
        Type::Variant(vid, _) if needs_drop(program, ty) => {
            let _ = writeln!(out, "  %dst = alloca {ll}");
            let _ = writeln!(out, "  store {ll} zeroinitializer, ptr %dst");
            let _ = writeln!(out, "  %tp = getelementptr {ll}, ptr %p, i32 0, i32 0");
            let _ = writeln!(out, "  %tag = load i32, ptr %tp");
            let _ = writeln!(out, "  %dp_t = getelementptr {ll}, ptr %dst, i32 0, i32 0");
            let _ = writeln!(out, "  store i32 %tag, ptr %dp_t");
            let mut cases = String::new();
            for (k, c) in program.variants[*vid].constructors.iter().enumerate() {
                if !c.fields.is_empty() {
                    let _ = write!(cases, " i32 {k}, label %arm_{k}");
                }
            }
            let _ = writeln!(out, "  switch i32 %tag, label %done [ {cases} ]");
            for (k, c) in program.variants[*vid].constructors.iter().enumerate() {
                if c.fields.is_empty() {
                    continue;
                }
                let s_ll = format!("%vn2.variant.{vid}.c{k}");
                let _ = writeln!(out, "arm_{k}:");
                let _ = writeln!(out, "  %sp_{k} = getelementptr {ll}, ptr %p, i32 0, i32 1");
                let _ = writeln!(
                    out,
                    "  %dp_{k} = getelementptr {ll}, ptr %dst, i32 0, i32 1"
                );
                for (fi, f) in c.fields.iter().enumerate() {
                    let ftid = reg.type_ids[f.ty.deref_type()];
                    let f_ll = llvm_ty(program, &f.ty, reg.usize_bits);
                    let _ = writeln!(
                        out,
                        "  %sf_{k}_{fi} = getelementptr {s_ll}, ptr %sp_{k}, i32 0, i32 {fi}"
                    );
                    let _ = writeln!(
                        out,
                        "  %df_{k}_{fi} = getelementptr {s_ll}, ptr %dp_{k}, i32 0, i32 {fi}"
                    );
                    let _ = writeln!(
                        out,
                        "  %cv_{k}_{fi} = call fastcc {f_ll} @vn2_clone_{ftid}(ptr %sf_{k}_{fi})"
                    );
                    let _ = writeln!(out, "  store {f_ll} %cv_{k}_{fi}, ptr %df_{k}_{fi}");
                }
                let _ = writeln!(out, "  br label %done");
            }
            let _ = writeln!(out, "done:");
            let _ = writeln!(out, "  %res = load {ll}, ptr %dst");
            let _ = writeln!(out, "  ret {ll} %res");
        }
        _ => {
            let _ = writeln!(out, "  %v = load {ll}, ptr %p");
            let _ = writeln!(out, "  ret {ll} %v");
        }
    }
    let _ = writeln!(out, "}}\n");
    out.push_str(&after);
}

fn emit_type_cleanup(out: &mut String, reg: &RuntimeRegistry<'_>, tid: usize, is_release: bool) {
    let program = reg.program;
    let ty = &reg.registered_types[tid];
    let u = reg.usize_ty;
    let ll = llvm_ty(program, ty, reg.usize_bits);
    let fname = if is_release { "release" } else { "drop" };
    // Functions that follow this one: the release of one leaf of a map.
    let mut after = String::new();
    let _ = writeln!(
        out,
        "define internal fastcc void @vn2_{fname}_{tid}(ptr %p) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    let predicate = if is_release {
        needs_runtime_cleanup
    } else {
        needs_drop
    };
    if !predicate(program, ty) {
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "}}\n");
        return;
    }
    match ty {
        Type::Tasks(id, _) => tasks::release_set(out, reg, *id),
        Type::Resource(rid, _) => {
            if is_release && program.resources[*rid].on_fault_release {
                let rname = symbol_name(&program.resources[*rid].name);
                let _ = writeln!(out, "  %h = load ptr, ptr %p");
                let _ = writeln!(out, "  call void @vn2_release_{rname}(ptr %h)");
            }
            let _ = writeln!(out, "  ret void");
        }
        Type::String => {
            let _ = writeln!(out, "  call fastcc void @vn2_str_drop(ptr %p)");
            let _ = writeln!(out, "  ret void");
        }
        // What the box holds, then its storage ([T2]).
        Type::Box(inner) => {
            let _ = writeln!(out, "  %held = load ptr, ptr %p");
            if predicate(program, inner) {
                let itid = reg.type_ids[inner.deref_type()];
                let _ = writeln!(out, "  call fastcc void @vn2_{fname}_{itid}(ptr %held)");
            }
            let _ = writeln!(out, "  call void @free(ptr %held)");
            let _ = writeln!(out, "  ret void");
        }
        // A cell is the value it holds, where the cell is ([E-Cell]).
        Type::Cell(inner) => {
            let itid = reg.type_ids[inner.deref_type()];
            let _ = writeln!(out, "  call fastcc void @vn2_{fname}_{itid}(ptr %p)");
            let _ = writeln!(out, "  ret void");
        }
        Type::Promise(_) => links::cleanup_promise(out, is_release),
        Type::Future(promised) => {
            let inner = predicate(program, promised)
                .then(|| format!("vn2_{fname}_{}", reg.type_ids[promised.deref_type()]));
            links::cleanup_future(
                out,
                &links::layout(program, promised, reg.usize_bits),
                inner.as_deref(),
            );
        }
        Type::Vector(elem) => {
            let e_ll = llvm_ty(program, elem, reg.usize_bits);
            let _ = writeln!(out, "  %v = load %vn2.vec, ptr %p");
            let _ = writeln!(out, "  %data = extractvalue %vn2.vec %v, 0");
            let _ = writeln!(out, "  %len = extractvalue %vn2.vec %v, 1");
            let _ = writeln!(out, "  %cap = extractvalue %vn2.vec %v, 2");
            if predicate(program, elem) {
                let etid = reg.type_ids[elem.deref_type()];
                let _ = writeln!(out, "  %i_slot = alloca {u}");
                let _ = writeln!(out, "  store {u} 0, ptr %i_slot");
                let _ = writeln!(out, "  br label %d_loop");
                let _ = writeln!(out, "d_loop:");
                let _ = writeln!(out, "  %i = load {u}, ptr %i_slot");
                let _ = writeln!(out, "  %cont = icmp ult {u} %i, %len");
                let _ = writeln!(out, "  br i1 %cont, label %d_body, label %d_free");
                let _ = writeln!(out, "d_body:");
                let _ = writeln!(out, "  %ep = getelementptr {e_ll}, ptr %data, {u} %i");
                let _ = writeln!(out, "  call fastcc void @vn2_{fname}_{etid}(ptr %ep)");
                let _ = writeln!(out, "  %ni = add {u} %i, 1");
                let _ = writeln!(out, "  store {u} %ni, ptr %i_slot");
                let _ = writeln!(out, "  br label %d_loop");
                let _ = writeln!(out, "d_free:");
            }
            // The storage, of a tail too (RB15).
            let _ = writeln!(out, "  %esp = getelementptr {e_ll}, ptr null, i32 1");
            let _ = writeln!(out, "  %stride = ptrtoint ptr %esp to i64");
            let _ = writeln!(
                out,
                "  call fastcc void @vn2_vec_release(ptr %data, {u} %cap, i64 %stride)"
            );
            let _ = writeln!(out, "  ret void");
        }
        Type::Map(k, v) => {
            let mid = reg.map_ids[&((**k).clone(), (**v).clone())];
            let entry_ty = format!("%vn2.map_entry.{mid}");
            let _ = writeln!(out, "  %m = load %vn2.map, ptr %p");
            let _ = writeln!(out, "  %data = extractvalue %vn2.map %m, 0");
            let _ = writeln!(out, "  %len = extractvalue %vn2.map %m, 1");
            let _ = writeln!(out, "  %cap = extractvalue %vn2.map %m, 2");
            // The entries and storage of an array, from %data, %len, %cap.
            let mut leaf = String::new();
            if predicate(program, k) || predicate(program, v) {
                let _ = writeln!(leaf, "  %i_slot = alloca {u}");
                let _ = writeln!(leaf, "  store {u} 0, ptr %i_slot");
                let _ = writeln!(leaf, "  br label %d_loop");
                let _ = writeln!(leaf, "d_loop:");
                let _ = writeln!(leaf, "  %i = load {u}, ptr %i_slot");
                let _ = writeln!(leaf, "  %cont = icmp ult {u} %i, %len");
                let _ = writeln!(leaf, "  br i1 %cont, label %d_body, label %d_free");
                let _ = writeln!(leaf, "d_body:");
                let _ = writeln!(leaf, "  %ep = getelementptr {entry_ty}, ptr %data, {u} %i");
                if predicate(program, k) {
                    let ktid = reg.type_ids[k.deref_type()];
                    let _ = writeln!(
                        leaf,
                        "  %kp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 0"
                    );
                    let _ = writeln!(leaf, "  call fastcc void @vn2_{fname}_{ktid}(ptr %kp)");
                }
                if predicate(program, v) {
                    let vtid = reg.type_ids[v.deref_type()];
                    let _ = writeln!(
                        leaf,
                        "  %vp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 1"
                    );
                    let _ = writeln!(leaf, "  call fastcc void @vn2_{fname}_{vtid}(ptr %vp)");
                }
                let _ = writeln!(leaf, "  %ni = add {u} %i, 1");
                let _ = writeln!(leaf, "  store {u} %ni, ptr %i_slot");
                let _ = writeln!(leaf, "  br label %d_loop");
                let _ = writeln!(leaf, "d_free:");
            }
            // The storage, of a tail too (`pop_first`).
            let _ = writeln!(leaf, "  %esp = getelementptr {entry_ty}, ptr null, i32 1");
            let _ = writeln!(leaf, "  %stride = ptrtoint ptr %esp to i64");
            let _ = writeln!(
                leaf,
                "  call fastcc void @vn2_vec_release(ptr %data, {u} %cap, i64 %stride)"
            );
            let _ = writeln!(leaf, "  ret void");
            if reg.map_tree.is_some() {
                // A tree releases each leaf by the function of an array's
                // entries and storage, and each separator as a key
                // (`codegen/map_tree.ll`).
                let tree = vector_tail_bit(reg.usize_bits);
                let key = if predicate(program, k) {
                    format!("@vn2_{fname}_{}", reg.type_ids[k.deref_type()])
                } else {
                    "null".to_string()
                };
                // The harness checks the shape of a tree before it releases
                // it, as before it prints one, so that a change that left a
                // tree of another shape than the helpers keep ends the run
                // otherwise, though no run prints the tree (review RG17).
                // A program does not.
                let check = if reg.instrumented {
                    format!(
                        "  %valid = call fastcc i1 @vn2_map_valid_{mid}(ptr %p)\n  br i1 %valid, label %well, label %malformed\nmalformed:\n  call void @vn2_h_malformed()\n  unreachable\nwell:\n"
                    )
                } else {
                    String::new()
                };
                let _ = writeln!(
                    out,
                    "  %is_tree = icmp eq {u} %cap, {tree}\n  br i1 %is_tree, label %tree, label %flat\ntree:\n{check}  call fastcc void @vn2_map_free_{mid}(ptr %data, ptr @vn2_{fname}_mapleaf_{tid}, ptr {key})\n  ret void\nflat:\n  call fastcc void @vn2_{fname}_mapleaf_{tid}(ptr %data, {u} %len, {u} %cap)\n  ret void"
                );
                let _ = write!(
                    after,
                    "define internal fastcc void @vn2_{fname}_mapleaf_{tid}(ptr %data, {u} %len, {u} %cap) nounwind {{\nentry:\n{leaf}}}\n\n"
                );
            } else {
                out.push_str(&leaf);
            }
        }
        Type::Struct(sid, _) => {
            for (fi, f) in program.structs[*sid].fields.iter().enumerate() {
                if predicate(program, &f.ty) {
                    let ftid = reg.type_ids[f.ty.deref_type()];
                    let _ = writeln!(
                        out,
                        "  %fp_{fi} = getelementptr {ll}, ptr %p, i32 0, i32 {fi}"
                    );
                    let _ = writeln!(out, "  call fastcc void @vn2_{fname}_{ftid}(ptr %fp_{fi})");
                }
            }
            let _ = writeln!(out, "  ret void");
        }
        // A variant or an outcome with no component anywhere is a number.
        Type::Variant(vid, _) if is_unit_variant(program, *vid) => {
            let _ = writeln!(out, "  ret void");
        }
        Type::Outcome(oid, _) if is_unit_outcome(program, *oid) => {
            let _ = writeln!(out, "  ret void");
        }
        Type::Variant(vid, _) => {
            emit_tagged_cleanup(
                out,
                reg,
                &ll,
                fname,
                predicate,
                |k| format!("%vn2.variant.{vid}.c{k}"),
                program.variants[*vid]
                    .constructors
                    .iter()
                    .map(|c| &c.fields),
            );
        }
        Type::Outcome(oid, _) => {
            emit_tagged_cleanup(
                out,
                reg,
                &ll,
                fname,
                predicate,
                |k| format!("%vn2.outcome.{oid}.a{k}"),
                program.outcomes[*oid]
                    .alternatives
                    .iter()
                    .map(|a| &a.fields),
            );
        }
        _ => {
            let _ = writeln!(out, "  ret void");
        }
    }
    let _ = writeln!(out, "}}\n");
    out.push_str(&after);
}

fn emit_tagged_cleanup<'a>(
    out: &mut String,
    reg: &RuntimeRegistry<'_>,
    ll: &str,
    fname: &str,
    predicate: fn(&Program, &Type) -> bool,
    sub_ty: impl Fn(usize) -> String,
    ctors: impl Iterator<Item = &'a Vec<crate::typed::Parameter>>,
) {
    let ctors_vec: Vec<&Vec<crate::typed::Parameter>> = ctors.collect();
    let _ = writeln!(out, "  %tp = getelementptr {ll}, ptr %p, i32 0, i32 0");
    let _ = writeln!(out, "  %tag = load i32, ptr %tp");
    let mut cases = String::new();
    for (k, fields) in ctors_vec.iter().enumerate() {
        if fields.iter().any(|f| predicate(reg.program, &f.ty)) {
            let _ = write!(cases, " i32 {k}, label %arm_{k}");
        }
    }
    let _ = writeln!(out, "  switch i32 %tag, label %done [ {cases} ]");
    for (k, fields) in ctors_vec.iter().enumerate() {
        if !fields.iter().any(|f| predicate(reg.program, &f.ty)) {
            continue;
        }
        let s_ll = sub_ty(k);
        let _ = writeln!(out, "arm_{k}:");
        let _ = writeln!(out, "  %pay_{k} = getelementptr {ll}, ptr %p, i32 0, i32 1");
        for (fi, f) in fields.iter().enumerate() {
            if predicate(reg.program, &f.ty) {
                let ftid = reg.type_ids[f.ty.deref_type()];
                let _ = writeln!(
                    out,
                    "  %f_{k}_{fi} = getelementptr {s_ll}, ptr %pay_{k}, i32 0, i32 {fi}"
                );
                let _ = writeln!(
                    out,
                    "  call fastcc void @vn2_{fname}_{ftid}(ptr %f_{k}_{fi})"
                );
            }
        }
        let _ = writeln!(out, "  br label %done");
    }
    let _ = writeln!(out, "done:");
    let _ = writeln!(out, "  ret void");
}

fn emit_map_ops(
    out: &mut String,
    reg: &RuntimeRegistry<'_>,
    mid: usize,
    _trunc_64_to_u: &dyn Fn(&str, &mut String, &mut String) -> String,
    zext_u_to_64: &dyn Fn(&str, &mut String, &mut String) -> String,
) {
    let program = reg.program;
    let (ref k, ref v) = reg.registered_maps[mid];
    let ktid = reg.type_ids[k.deref_type()];
    let _vtid = reg.type_ids[v.deref_type()];
    let k_ll = llvm_ty(program, k, reg.usize_bits);
    let v_ll = llvm_ty(program, v, reg.usize_bits);
    let entry_ty = format!("%vn2.map_entry.{mid}");
    let u = reg.usize_ty;
    // Where a map may be a tree, these are the helpers of a sorted array,
    // which those of the tree (`codegen/map_tree.ll`) call for one.
    let p = if reg.map_tree.is_some() {
        "vn2_map_flat_"
    } else {
        "vn2_map_"
    };

    // @vn2_map_find_<mid>(ptr %m, ptr %key, ptr %out_found) -> <u_ty> (index where key is or belongs)
    let _ = writeln!(
        out,
        "define internal fastcc {u} @{p}find_{mid}(ptr %m, ptr %k, ptr %found) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    let _ = writeln!(out, "  %dp = getelementptr %vn2.map, ptr %m, i32 0, i32 0");
    let _ = writeln!(out, "  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1");
    let _ = writeln!(out, "  %data = load ptr, ptr %dp");
    let _ = writeln!(out, "  %len = load {u}, ptr %lp");
    let _ = writeln!(out, "  %lo = alloca {u}");
    let _ = writeln!(out, "  %hi = alloca {u}");
    let _ = writeln!(out, "  store {u} 0, ptr %lo");
    let _ = writeln!(out, "  store {u} %len, ptr %hi");
    let _ = writeln!(out, "  store i1 false, ptr %found");
    let _ = writeln!(out, "  br label %bs_loop");
    let _ = writeln!(out, "bs_loop:");
    let _ = writeln!(out, "  %lv = load {u}, ptr %lo");
    let _ = writeln!(out, "  %hv = load {u}, ptr %hi");
    let _ = writeln!(out, "  %cont = icmp ult {u} %lv, %hv");
    let _ = writeln!(out, "  br i1 %cont, label %bs_mid, label %bs_miss");
    let _ = writeln!(out, "bs_mid:");
    let _ = writeln!(out, "  %diff = sub {u} %hv, %lv");
    let _ = writeln!(out, "  %half = lshr {u} %diff, 1");
    let _ = writeln!(out, "  %mid = add {u} %lv, %half");
    let _ = writeln!(out, "  %ep = getelementptr {entry_ty}, ptr %data, {u} %mid");
    let _ = writeln!(
        out,
        "  %kp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 0"
    );
    let _ = writeln!(
        out,
        "  %c = call fastcc i32 @vn2_cmp_{ktid}(ptr %kp, ptr %k)"
    );
    let _ = writeln!(out, "  %is_eq = icmp eq i32 %c, 0");
    let _ = writeln!(out, "  br i1 %is_eq, label %bs_hit, label %bs_step");
    let _ = writeln!(out, "bs_hit:");
    let _ = writeln!(out, "  store i1 true, ptr %found");
    let _ = writeln!(out, "  ret {u} %mid");
    let _ = writeln!(out, "bs_step:");
    let _ = writeln!(out, "  %is_lt = icmp slt i32 %c, 0");
    let _ = writeln!(out, "  br i1 %is_lt, label %go_right, label %go_left");
    let _ = writeln!(out, "go_right:");
    let _ = writeln!(out, "  %mp1 = add {u} %mid, 1");
    let _ = writeln!(out, "  store {u} %mp1, ptr %lo");
    let _ = writeln!(out, "  br label %bs_loop");
    let _ = writeln!(out, "go_left:");
    let _ = writeln!(out, "  store {u} %mid, ptr %hi");
    let _ = writeln!(out, "  br label %bs_loop");
    let _ = writeln!(out, "bs_miss:");
    let _ = writeln!(out, "  ret {u} %lv");
    let _ = writeln!(out, "}}\n");

    // @vn2_map_get_<mid>(ptr %m, ptr %k, ptr %v_out) -> i32 (0 = found, 1 = missing);
    // a tree's is `@vn2_map_lookup_<mid>`'s.
    if reg.map_tree.is_none() {
        let _ = writeln!(
            out,
            "define internal fastcc i32 @{p}get_{mid}(ptr %m, ptr %k, ptr %v_out) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        let _ = writeln!(out, "  %found = alloca i1");
        let _ = writeln!(
            out,
            "  %idx = call fastcc {u} @{p}find_{mid}(ptr %m, ptr %k, ptr %found)"
        );
        let _ = writeln!(out, "  %ok = load i1, ptr %found");
        let _ = writeln!(out, "  br i1 %ok, label %hit, label %miss");
        let _ = writeln!(out, "hit:");
        let _ = writeln!(out, "  %dp = getelementptr %vn2.map, ptr %m, i32 0, i32 0");
        let _ = writeln!(out, "  %data = load ptr, ptr %dp");
        let _ = writeln!(out, "  %ep = getelementptr {entry_ty}, ptr %data, {u} %idx");
        let _ = writeln!(
            out,
            "  %vp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 1"
        );
        let _ = writeln!(out, "  store ptr %vp, ptr %v_out");
        let _ = writeln!(out, "  ret i32 0");
        let _ = writeln!(out, "miss:");
        let _ = writeln!(out, "  ret i32 1");
        let _ = writeln!(out, "}}\n");
    }

    // @vn2_map_insert_<mid>(ptr %m, ptr %k, ptr %v, ptr %prev_out) -> i32 (0 = inserted, 1 = replaced)
    let _ = writeln!(
        out,
        "define internal fastcc i32 @{p}insert_{mid}(ptr %m, ptr %k, ptr %v, ptr %prev_out) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    let _ = writeln!(out, "  %found = alloca i1");
    let _ = writeln!(
        out,
        "  %idx = call fastcc {u} @{p}find_{mid}(ptr %m, ptr %k, ptr %found)"
    );
    let _ = writeln!(out, "  %ok = load i1, ptr %found");
    let _ = writeln!(out, "  br i1 %ok, label %replace, label %insert_new");
    let _ = writeln!(out, "replace:");
    let _ = writeln!(out, "  %dp0 = getelementptr %vn2.map, ptr %m, i32 0, i32 0");
    let _ = writeln!(out, "  %d0 = load ptr, ptr %dp0");
    let _ = writeln!(out, "  %ep0 = getelementptr {entry_ty}, ptr %d0, {u} %idx");
    let _ = writeln!(
        out,
        "  %vp0 = getelementptr {entry_ty}, ptr %ep0, i32 0, i32 1"
    );
    let _ = writeln!(out, "  %old_v = load {v_ll}, ptr %vp0");
    let _ = writeln!(out, "  store {v_ll} %old_v, ptr %prev_out");
    let _ = writeln!(out, "  %new_v = load {v_ll}, ptr %v");
    let _ = writeln!(out, "  store {v_ll} %new_v, ptr %vp0");
    if needs_drop(program, k) && reg.needed_drop.contains(&ktid) {
        let _ = writeln!(out, "  call fastcc void @vn2_drop_{ktid}(ptr %k)");
    }
    let _ = writeln!(out, "  ret i32 1");
    let _ = writeln!(out, "insert_new:");
    let _ = writeln!(out, "  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1");
    let _ = writeln!(out, "  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2");
    let _ = writeln!(out, "  %len = load {u}, ptr %lp");
    // In the instrumented profile, a key that is not there is not inserted
    // into a map at the capacity of the run ([E-Exhaust],
    // `IrEmitter::exhaust_past_capacity`).
    if reg.instrumented {
        let _ = writeln!(
            out,
            "  %wide_len = zext {u} %len to i128\n  %need = add i128 %wide_len, 1\n  %capacity = load i64, ptr @vn2_capacity\n  %wide_capacity = zext i64 %capacity to i128\n  %over = icmp ugt i128 %need, %wide_capacity\n  br i1 %over, label %exhausted, label %room\nexhausted:\n  call void @vn2_exhaust()\n  unreachable\nroom:"
        );
    }
    let _ = writeln!(out, "  %cap = load {u}, ptr %cp");
    // Signed: a tail that `pop_first` left has a negative capacity
    // ([`vector_tail_bit`]), and a tail, like a static map, has no room of
    // its own.
    let _ = writeln!(out, "  %full = icmp sge {u} %len, %cap");
    let _ = writeln!(out, "  br i1 %full, label %grow, label %shift");
    let _ = writeln!(out, "grow:");
    let _ = writeln!(out, "  %dp1 = getelementptr %vn2.map, ptr %m, i32 0, i32 0");
    let _ = writeln!(out, "  %d1 = load ptr, ptr %dp1");
    let _ = writeln!(out, "  %esp0 = getelementptr {entry_ty}, ptr null, i32 1");
    let _ = writeln!(out, "  %estr0 = ptrtoint ptr %esp0 to i64");
    let _ = writeln!(out, "  %own = icmp sgt {u} %cap, 0");
    let _ = writeln!(out, "  br i1 %own, label %double, label %other");
    // A tail moves its entries to the front of its storage, where it has
    // room ([`vector_tail_bit`]).
    let _ = writeln!(out, "other:");
    let _ = writeln!(out, "  %is_tail = icmp slt {u} %cap, 0");
    let _ = writeln!(out, "  br i1 %is_tail, label %front, label %fresh");
    let _ = writeln!(out, "front:");
    let _ = writeln!(out, "  call fastcc void @vn2_vec_front(ptr %m, i64 %estr0)");
    let _ = writeln!(out, "  br label %shift");
    // A map with a buffer of its own doubles it in place.
    let _ = writeln!(out, "double:");
    let _ = writeln!(out, "  %dneed = add {u} %len, 1");
    let (dcap, gbytes) = emit_grown_capacity(out, u, "%cap", "%dneed", "%estr0", "map_double");
    let _ = writeln!(out, "  %nd = call ptr @realloc(ptr %d1, i64 {gbytes})");
    emit_storage_check(out, "%nd", &gbytes, "nd");
    let _ = writeln!(out, "  store ptr %nd, ptr %dp1");
    let _ = writeln!(out, "  store {u} {dcap}, ptr %cp");
    let _ = writeln!(out, "  br label %shift");
    // A static map (capacity 0) moves its entries into a buffer of twice
    // its length, or of four entries, and releases what it had (nothing).
    let _ = writeln!(out, "fresh:");
    let _ = writeln!(out, "  %is_z = icmp eq {u} %len, 0");
    let _ = writeln!(out, "  %fheld = select i1 %is_z, {u} 2, {u} %len");
    let _ = writeln!(out, "  %fneed = add {u} %len, 1");
    let (ncap, fbytes) = emit_grown_capacity(out, u, "%fheld", "%fneed", "%estr0", "map_fresh");
    let _ = writeln!(out, "  %fd = call ptr @malloc(i64 {fbytes})");
    emit_storage_check(out, "%fd", &fbytes, "fd");
    let mut len_tmp = "%len64".to_string();
    let len64 = zext_u_to_64("%len", &mut len_tmp, out);
    let _ = writeln!(out, "  %lbytes = mul i64 {len64}, %estr0");
    let _ = writeln!(out, "  call ptr @memcpy(ptr %fd, ptr %d1, i64 %lbytes)");
    let _ = writeln!(
        out,
        "  call fastcc void @vn2_vec_release(ptr %d1, {u} %cap, i64 %estr0)"
    );
    let _ = writeln!(out, "  store ptr %fd, ptr %dp1");
    let _ = writeln!(out, "  store {u} {ncap}, ptr %cp");
    let _ = writeln!(out, "  br label %shift");
    let _ = writeln!(out, "shift:");
    let _ = writeln!(out, "  %dp2 = getelementptr %vn2.map, ptr %m, i32 0, i32 0");
    let _ = writeln!(out, "  %d2 = load ptr, ptr %dp2");
    let _ = writeln!(out, "  %tail = sub {u} %len, %idx");
    let _ = writeln!(out, "  %has_tail = icmp ne {u} %tail, 0");
    let _ = writeln!(out, "  br i1 %has_tail, label %do_move, label %put_entry");
    let _ = writeln!(out, "do_move:");
    let _ = writeln!(out, "  %esp1 = getelementptr {entry_ty}, ptr null, i32 1");
    let _ = writeln!(out, "  %estr1 = ptrtoint ptr %esp1 to i64");
    let mut t_tmp = "%tail64".to_string();
    let tail64 = zext_u_to_64("%tail", &mut t_tmp, out);
    let _ = writeln!(out, "  %mbytes = mul i64 {tail64}, %estr1");
    let _ = writeln!(
        out,
        "  %src_m = getelementptr {entry_ty}, ptr %d2, {u} %idx"
    );
    let _ = writeln!(out, "  %ip1 = add {u} %idx, 1");
    let _ = writeln!(
        out,
        "  %dst_m = getelementptr {entry_ty}, ptr %d2, {u} %ip1"
    );
    let _ = writeln!(
        out,
        "  call ptr @memmove(ptr %dst_m, ptr %src_m, i64 %mbytes)"
    );
    let _ = writeln!(out, "  br label %put_entry");
    let _ = writeln!(out, "put_entry:");
    let _ = writeln!(out, "  %slot = getelementptr {entry_ty}, ptr %d2, {u} %idx");
    let _ = writeln!(
        out,
        "  %sk = getelementptr {entry_ty}, ptr %slot, i32 0, i32 0"
    );
    let _ = writeln!(
        out,
        "  %sv = getelementptr {entry_ty}, ptr %slot, i32 0, i32 1"
    );
    let _ = writeln!(out, "  %kv = load {k_ll}, ptr %k");
    let _ = writeln!(out, "  %vv = load {v_ll}, ptr %v");
    let _ = writeln!(out, "  store {k_ll} %kv, ptr %sk");
    let _ = writeln!(out, "  store {v_ll} %vv, ptr %sv");
    let _ = writeln!(out, "  %nlen = add {u} %len, 1");
    let _ = writeln!(out, "  store {u} %nlen, ptr %lp");
    let _ = writeln!(out, "  ret i32 0");
    let _ = writeln!(out, "}}\n");

    // @vn2_map_remove_<mid>(ptr %m, ptr %k, ptr %prev_out) -> i32 (0 = removed, 1 = missing)
    let _ = writeln!(
        out,
        "define internal fastcc i32 @{p}remove_{mid}(ptr %m, ptr %k, ptr %prev_out) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    let _ = writeln!(out, "  %found = alloca i1");
    let _ = writeln!(
        out,
        "  %idx = call fastcc {u} @{p}find_{mid}(ptr %m, ptr %k, ptr %found)"
    );
    let _ = writeln!(out, "  %ok = load i1, ptr %found");
    let _ = writeln!(out, "  br i1 %ok, label %do_rem, label %miss");
    let _ = writeln!(out, "do_rem:");
    let _ = writeln!(out, "  %dp = getelementptr %vn2.map, ptr %m, i32 0, i32 0");
    let _ = writeln!(out, "  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1");
    let _ = writeln!(out, "  %data = load ptr, ptr %dp");
    let _ = writeln!(out, "  %len = load {u}, ptr %lp");
    let _ = writeln!(out, "  %ep = getelementptr {entry_ty}, ptr %data, {u} %idx");
    let _ = writeln!(
        out,
        "  %kp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 0"
    );
    let _ = writeln!(
        out,
        "  %vp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 1"
    );
    let _ = writeln!(out, "  %old_v = load {v_ll}, ptr %vp");
    let _ = writeln!(out, "  store {v_ll} %old_v, ptr %prev_out");
    if needs_drop(program, k) && reg.needed_drop.contains(&ktid) {
        let _ = writeln!(out, "  call fastcc void @vn2_drop_{ktid}(ptr %kp)");
    }
    let _ = writeln!(out, "  %nlen = sub {u} %len, 1");
    let _ = writeln!(out, "  %tail = sub {u} %nlen, %idx");
    let _ = writeln!(out, "  %has_tail = icmp ne {u} %tail, 0");
    let _ = writeln!(out, "  br i1 %has_tail, label %do_shift, label %finish");
    let _ = writeln!(out, "do_shift:");
    let _ = writeln!(out, "  %esp = getelementptr {entry_ty}, ptr null, i32 1");
    let _ = writeln!(out, "  %estr = ptrtoint ptr %esp to i64");
    let mut tr_tmp = "%tr64".to_string();
    let tail64 = zext_u_to_64("%tail", &mut tr_tmp, out);
    let _ = writeln!(out, "  %bytes = mul i64 {tail64}, %estr");
    let _ = writeln!(out, "  %ip1 = add {u} %idx, 1");
    let _ = writeln!(
        out,
        "  %src = getelementptr {entry_ty}, ptr %data, {u} %ip1"
    );
    let _ = writeln!(out, "  call ptr @memmove(ptr %ep, ptr %src, i64 %bytes)");
    let _ = writeln!(out, "  br label %finish");
    let _ = writeln!(out, "finish:");
    let _ = writeln!(out, "  store {u} %nlen, ptr %lp");
    let _ = writeln!(out, "  ret i32 0");
    let _ = writeln!(out, "miss:");
    let _ = writeln!(out, "  ret i32 1");
    let _ = writeln!(out, "}}\n");
    if let Some(order) = reg.map_tree {
        emit_map_tree(out, reg, mid, order);
    }
}

/// The counted B+tree of map `mid` (oracle section 16.45): the hooks that
/// the template `codegen/map_tree.ll` calls, and the template instantiated
/// for the map's types and `order`. The helpers named as those of a sorted
/// array (`@vn2_map_get_<mid>`, `@vn2_map_insert_<mid>`,
/// `@vn2_map_remove_<mid>`) are the template's, and call the array's
/// (`@vn2_map_flat_*`) for a map that is one.
fn emit_map_tree(out: &mut String, reg: &RuntimeRegistry<'_>, mid: usize, order: MapOrder) {
    let program = reg.program;
    let (ref k, _) = reg.registered_maps[mid];
    let (k_ll, v_ll) = {
        let (k, v) = &reg.registered_maps[mid];
        (
            llvm_ty(program, k, reg.usize_bits),
            llvm_ty(program, v, reg.usize_bits),
        )
    };
    let ktid = reg.type_ids[k.deref_type()];
    let u = reg.usize_ty;
    let owned = needs_drop(program, k);

    // A separator is a copy of a key: a clone where the key owns storage.
    let _ = writeln!(
        out,
        "define internal fastcc {k_ll} @vn2_map_key_copy_{mid}(ptr %k) nounwind {{\nentry:"
    );
    if owned {
        let _ = writeln!(
            out,
            "  %c = call fastcc {k_ll} @vn2_clone_{ktid}(ptr %k)\n  ret {k_ll} %c"
        );
    } else {
        let _ = writeln!(out, "  %c = load {k_ll}, ptr %k\n  ret {k_ll} %c");
    }
    let _ = writeln!(out, "}}\n");
    let _ = writeln!(
        out,
        "define internal fastcc void @vn2_map_key_drop_{mid}(ptr %k) nounwind {{\nentry:"
    );
    if owned {
        let _ = writeln!(out, "  call fastcc void @vn2_drop_{ktid}(ptr %k)");
    }
    let _ = writeln!(out, "  ret void\n}}\n");
    // In the instrumented profile, a key that is not there is not added to
    // a map at the capacity of the run ([E-Exhaust],
    // `IrEmitter::exhaust_past_capacity`), as the array's insert asks.
    let _ = writeln!(
        out,
        "define internal fastcc void @vn2_map_room_{mid}(ptr %m, ptr %k) nounwind {{\nentry:"
    );
    if reg.instrumented {
        let _ = writeln!(
            out,
            "  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1\n  %len = load {u}, ptr %lp\n  %wide_len = zext {u} %len to i128\n  %need = add i128 %wide_len, 1\n  %capacity = load i64, ptr @vn2_capacity\n  %wide_capacity = zext i64 %capacity to i128\n  %over = icmp ugt i128 %need, %wide_capacity\n  br i1 %over, label %ask, label %room\nask:\n  %at = call fastcc ptr @vn2_map_lookup_{mid}(ptr %m, ptr %k)\n  %absent = icmp eq ptr %at, null\n  br i1 %absent, label %exhausted, label %room\nexhausted:\n  call void @vn2_exhaust()\n  unreachable\nroom:"
        );
    }
    let _ = writeln!(out, "  ret void\n}}\n");

    let tree = vector_tail_bit(reg.usize_bits);
    let tail1 = format!("-{}", (1u64 << (reg.usize_bits - 1)) - 1);
    let template = include_str!("codegen/map_tree.ll");
    let mut text = String::with_capacity(template.len());
    for line in template.lines() {
        // The check of a tree's shape, from `; @harness` to the end, is the
        // native harness's alone.
        if line.trim() == "; @harness" && !reg.instrumented {
            break;
        }
        // The comments are the template's, once.
        if line.trim_start().starts_with(';') {
            continue;
        }
        text.push_str(line);
        text.push('\n');
    }
    let replacements = [
        ("$IMAX1", (order.inner_max + 1).to_string()),
        ("$IMAX", order.inner_max.to_string()),
        ("$IMIN", order.inner_min.to_string()),
        ("$IHALF", (order.inner_max / 2).to_string()),
        ("$LMAX", order.leaf_max.to_string()),
        ("$LMIN", order.leaf_min.to_string()),
        ("$LHALF", (order.leaf_max / 2).to_string()),
        ("$TAIL1", tail1),
        ("$TREE", tree),
        ("$MID", mid.to_string()),
        ("$KT", ktid.to_string()),
        ("$K", k_ll),
        ("$V", v_ll),
        ("$U", u.to_string()),
        ("$E", format!("%vn2.map_entry.{mid}")),
        ("$N", format!("%vn2.map_node.{mid}")),
        ("$S", format!("%vn2.map_split.{mid}")),
    ];
    for (name, value) in &replacements {
        text = text.replace(name, value);
    }
    debug_assert!(
        !text.contains('$'),
        "a name of the map template was not replaced"
    );
    out.push_str(&text);
}

// ---------------------------------------------------------------------------
// Body classification & unwind planning
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum BodyRole {
    Root,
    Loop {
        parent_body: BodyId,
        stmt_idx: usize,
        site: SiteId,
        arms: Vec<Vec<VarId>>,
    },
    LexicalB1 {
        parent_body: BodyId,
        stmt_idx: usize,
        site: SiteId,
        b2: BodyId,
        contingency_vars: Vec<VarId>,
        message_var: Option<VarId>,
    },
    LexicalB2 {
        parent_body: BodyId,
        stmt_idx: usize,
    },
}

enum UnwindTarget {
    LexicalCatch {
        b2: BodyId,
        message_var: Option<VarId>,
        frames_to_unwind: Vec<(BodyId, usize)>,
    },
    RootFault {
        frames_to_unwind: Vec<(BodyId, usize)>,
    },
    NamedBoundaryB1Fault {
        frames_to_unwind: Vec<(BodyId, usize)>,
    },
}

#[derive(Clone, Copy)]
enum UnitKind {
    Control {
        id: ControlId,
        frame: Option<tasks::Frame>,
    },
    NamedBoundaryB1 {
        id: BoundaryId,
        nested: bool,
    },
    NamedBoundaryB2,
}

// ---------------------------------------------------------------------------
// IR emitter
// ---------------------------------------------------------------------------

struct IrEmitter<'a, 'r> {
    program: &'a Program,
    reg: &'r mut RuntimeRegistry<'a>,
    slots: Vec<(String, String)>,
    /// Resume labels within one activation of a spawned task.
    resume_points: Option<Vec<String>>,
    can_stop: bool,
    /// Whether a member's fault can reach this activation of a root task at
    /// its waits ([E-MemberFault], `tasks::member_fault`).
    member_faults: bool,
    /// Whether the unit being written may lie on a cycle of the call graph:
    /// its calls to units on a cycle check the stack (RB30).
    on_cycle: bool,
    /// The limit of the stack that the unit was given by its caller.
    limit: Option<String>,
    /// The names of `bool` that a select may read through the tag of the
    /// decision that binds them (`decided_flags`, review finding RB31), and
    /// the sites whose tag the unit has stored so far.
    decided: HashMap<VarId, DecidedFlag>,
    tags_stored: BTreeSet<SiteId>,
    code: String,
    next_reg: usize,
    next_label: usize,
}

/// A name of `bool` bound once in each arm of one decision, to a literal or
/// to a parameter that is not `~` ([`decided_flags`]).
#[derive(Clone, Debug)]
struct DecidedFlag {
    site: SiteId,
    /// The tag of each arm and what the name is bound to there.
    arms: Vec<(usize, DecidedValue)>,
}

#[derive(Clone, Copy, Debug)]
enum DecidedValue {
    Literal(bool),
    Parameter(VarId),
}

/// The names of `bool` in `body`, not `~`, that the statements bind exactly
/// once in each arm of one decision of `body`, guarded by that arm alone, to
/// a literal or to a parameter of the unit (the first `parameters` names)
/// that is not `~`. A select whose condition is such a name reads it as
/// selects on the decided tag: as a load of a slot stored in each arm it
/// becomes a phi, which LLVM's InstCombine distributes the select over,
/// dropping its `!unpredictable` (review finding RB31, oracle section
/// 16.206). The value is the same: on each history through the decision
/// the tag names the arm that bound the name, and a parameter that is not
/// `~` keeps the value it had there.
fn decided_flags(body: &ControlBody, parameters: usize) -> HashMap<VarId, DecidedFlag> {
    let mut decisions: HashMap<SiteId, Vec<usize>> = HashMap::new();
    let mut binds: HashMap<VarId, Vec<(SiteId, usize, DecidedValue)>> = HashMap::new();
    let mut refused: HashSet<VarId> = HashSet::new();
    for inner in &body.bodies {
        for statement in &inner.statements {
            match &statement.command {
                Command::Decide { site, arms, .. } => {
                    decisions.insert(*site, arms.iter().map(|arm| arm.alternative).collect());
                }
                Command::Bind { var, value } => {
                    let value = match value {
                        Expr::Boolean(b) => Some(DecidedValue::Literal(*b)),
                        Expr::Var(VarRef::Local(source), Type::Bool)
                            if *source < parameters && !body.vars[*source].mutable =>
                        {
                            Some(DecidedValue::Parameter(*source))
                        }
                        _ => None,
                    };
                    match (&statement.selector, value) {
                        (Selector::Atom(site, arm), Some(value)) => {
                            binds.entry(*var).or_default().push((*site, *arm, value));
                        }
                        _ => {
                            refused.insert(*var);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = HashMap::new();
    for (var, mut bound) in binds {
        if refused.contains(&var) || body.vars[var].mutable || body.vars[var].ty != Type::Bool {
            continue;
        }
        let site = bound[0].0;
        let Some(tags) = decisions.get(&site) else {
            continue;
        };
        bound.sort_by_key(|(_, arm, _)| *arm);
        let once_each = bound.len() == tags.len()
            && bound
                .iter()
                .enumerate()
                .all(|(index, (s, arm, _))| *s == site && *arm == index);
        if once_each {
            let arms = bound
                .iter()
                .map(|(_, arm, value)| (tags[*arm], *value))
                .collect();
            out.insert(var, DecidedFlag { site, arms });
        }
    }
    out
}

enum VarAccess<'b> {
    DirectParams(&'b Function),
    ControlSlots(&'b ControlBody),
}

/// Where a reader finds an operand that it does not consume.
enum ReadOperand {
    PlacePtr(String),
    /// A value that no name holds, or a component of one ([E-Temp]): the
    /// reader finds its operand at `ptr`, and when it is done the value at
    /// `owner`, of the type `ty`, is destroyed, once and whole.
    OwnedTemp {
        ptr: String,
        owner: String,
        ty: Type,
    },
}

impl<'a, 'r> IrEmitter<'a, 'r> {
    fn new(program: &'a Program, reg: &'r mut RuntimeRegistry<'a>) -> Self {
        Self {
            program,
            reg,
            slots: Vec::new(),
            resume_points: None,
            can_stop: false,
            member_faults: false,
            on_cycle: false,
            limit: None,
            decided: HashMap::new(),
            tags_stored: BTreeSet::new(),
            code: String::new(),
            next_reg: 0,
            next_label: 0,
        }
    }

    /// A name of [`decided_flags`] as selects on its decision's tag, stored in
    /// `%sitetag_<site>` where the decision is made.
    fn decided_condition(&mut self, flag: &DecidedFlag) -> String {
        let tag = self.fresh_reg();
        let _ = writeln!(self.code, "  {tag} = load i32, ptr %sitetag_{}", flag.site);
        let value = |em: &mut Self, value: DecidedValue| match value {
            DecidedValue::Literal(b) => b.to_string(),
            DecidedValue::Parameter(var) => {
                let reg = em.fresh_reg();
                let _ = writeln!(em.code, "  {reg} = load i1, ptr %slot_{var}");
                reg
            }
        };
        let (_, last) = flag.arms[flag.arms.len() - 1];
        let mut result = value(self, last);
        for &(arm_tag, arm_value) in flag.arms[..flag.arms.len() - 1].iter().rev() {
            let chosen = value(self, arm_value);
            let is = self.fresh_reg();
            let _ = writeln!(self.code, "  {is} = icmp eq i32 {tag}, {arm_tag}");
            let next = self.fresh_reg();
            let _ = writeln!(
                self.code,
                "  {next} = select i1 {is}, i1 {chosen}, i1 {result}"
            );
            result = next;
        }
        result
    }

    /// A call within a cycle of the call graph asks, once its operands are
    /// evaluated and before the callee starts, whether the stack of the
    /// thread can hold another frame; past the limit the run ends
    /// `exhausted` ([E-Call], [E-Exhaust]; the author's choice of
    /// 13 December 2026 for RB30).
    fn check_stack(&mut self, callee: cycles::Unit) {
        if self.on_cycle && self.reg.cyclic.contains(&callee) {
            match &self.limit {
                Some(limit) => {
                    let _ = writeln!(
                        self.code,
                        "  call fastcc void @vn2_stack_check_at(i64 {limit})"
                    );
                }
                None => self
                    .code
                    .push_str("  call fastcc void @vn2_stack_check()\n"),
            }
        }
    }

    /// The last argument of a call of `callee` where it takes the limit of
    /// the stack: the limit this unit was given, or else the thread's.
    fn limit_argument(&mut self, callee: ControlId) -> Option<String> {
        if !self.reg.takes_limit(callee) {
            return None;
        }
        let limit = match &self.limit {
            Some(limit) => limit.clone(),
            None => {
                let limit = self.fresh_reg();
                let _ = writeln!(self.code, "  {limit} = load i64, ptr @vn2_stack_limit");
                limit
            }
        };
        Some(format!("i64 {limit}"))
    }

    fn fresh_reg(&mut self) -> String {
        let r = format!("%r{}", self.next_reg);
        self.next_reg += 1;
        r
    }

    fn fresh_label(&mut self, prefix: &str) -> String {
        let l = format!("{prefix}_{}", self.next_label);
        self.next_label += 1;
        l
    }

    fn alloc_temp(&mut self, ty: &str) -> String {
        let ptr = format!("%tmp{}", self.next_reg);
        self.next_reg += 1;
        self.slots.push((ptr.clone(), ty.to_string()));
        ptr
    }

    fn emit_stack_slots(&self, out: &mut String) {
        for (name, ty) in &self.slots {
            let _ = writeln!(out, "  {name} = alloca {ty}");
        }
    }

    fn llvm_ty(&self, ty: &Type) -> String {
        llvm_ty(self.program, ty, self.reg.usize_bits)
    }

    fn usize_ty(&self) -> &'static str {
        self.reg.usize_ty
    }

    /// Addressable storage for reads of a span. Only its data and byte/element
    /// count are available. The read header never owns or releases its range.
    /// Its capacity equals the readable extent: a nonempty text borrow must
    /// take the copy path if cloned, even when it began at an immortal literal.
    fn slice_header(&mut self, slice: &str, text: bool) -> String {
        let u = self.usize_ty();
        let ty = if text { "%vn2.string" } else { "%vn2.vec" };
        let header = self.alloc_temp(ty);
        let len = self.fresh_reg();
        let at_cap = self.fresh_reg();
        let _ = writeln!(
            self.code,
            "  store %vn2.slice {slice}, ptr {header}\n  {len} = extractvalue %vn2.slice {slice}, 1\n  {at_cap} = getelementptr {ty}, ptr {header}, i32 0, i32 2\n  store {u} {len}, ptr {at_cap}"
        );
        header
    }

    /// The foreign argument is explicitly borrowed. Its temporary C header
    /// advertises no owned allocation, including when a host request suspends.
    fn host_text_header(&mut self, slice: &str) -> String {
        let header = self.alloc_temp("%vn2.string");
        let at_cap = self.fresh_reg();
        let u = self.usize_ty();
        let _ = writeln!(
            self.code,
            "  store %vn2.slice {slice}, ptr {header}\n  {at_cap} = getelementptr %vn2.string, ptr {header}, i32 0, i32 2\n  store {u} 0, ptr {at_cap}"
        );
        header
    }

    /// The span is the common data/length prefix of the vector and text owners.
    fn slice_of(&mut self, header: &str) -> String {
        let slice = self.fresh_reg();
        let _ = writeln!(self.code, "  {slice} = load %vn2.slice, ptr {header}");
        slice
    }

    /// What the borrow `value` of type `ty` refers to, as an address: a
    /// borrow is one, and a slice is given a header ([`Self::slice_header`]).
    fn borrow_target(&mut self, value: &str, ty: &Type) -> String {
        if is_slice(ty) {
            self.slice_header(value, is_text_span(ty))
        } else {
            value.to_string()
        }
    }

    /// What the borrow of type `ty` that is stored at `at` refers to, as
    /// an address.
    fn load_borrow_target(&mut self, at: &str, ty: &Type) -> String {
        let ll = self.llvm_ty(ty);
        let value = self.fresh_reg();
        let _ = writeln!(self.code, "  {value} = load {ll}, ptr {at}");
        self.borrow_target(&value, ty)
    }

    /// The borrow of type `ty` of what is at the address `target`: the
    /// address, or for a slice the data and length of the vector there.
    fn borrow_at(&mut self, target: &str, ty: &Type) -> String {
        if is_slice(ty) {
            self.slice_of(target)
        } else {
            target.to_string()
        }
    }

    /// In the instrumented profile of the harness, a step that would make a
    /// length or a count of `len + extra` (`extra` is one where `None`)
    /// greater than the capacity of the run ends the execution `exhausted`
    /// before it changes anything ([E-Exhaust]): no scope ends and nothing
    /// is released, and the harness takes back what the run holds. Outside
    /// the harness the capacity is `usize.max`, and compiled code asks
    /// nothing here.
    fn exhaust_past_capacity(&mut self, len: (&str, &str), extra: Option<(&str, &str)>) {
        if !self.reg.instrumented {
            return;
        }
        let wide = self.fresh_reg();
        let _ = writeln!(self.code, "  {wide} = zext {} {} to i128", len.0, len.1);
        let added = match extra {
            Some((ty, value)) => {
                let wide_extra = self.fresh_reg();
                let _ = writeln!(self.code, "  {wide_extra} = zext {ty} {value} to i128");
                wide_extra
            }
            None => "1".to_string(),
        };
        let need = self.fresh_reg();
        let _ = writeln!(self.code, "  {need} = add i128 {wide}, {added}");
        let capacity = self.fresh_reg();
        let _ = writeln!(self.code, "  {capacity} = load i64, ptr @vn2_capacity");
        let wide_capacity = self.fresh_reg();
        let _ = writeln!(self.code, "  {wide_capacity} = zext i64 {capacity} to i128");
        let over = self.fresh_reg();
        let _ = writeln!(
            self.code,
            "  {over} = icmp ugt i128 {need}, {wide_capacity}"
        );
        let exhausted = self.fresh_label("exhausted");
        let room = self.fresh_label("room");
        let _ = writeln!(
            self.code,
            "  br i1 {over}, label %{exhausted}, label %{room}\n{exhausted}:\n  call void @vn2_exhaust()\n  unreachable\n{room}:"
        );
    }

    /// LLVM sign-extends a narrow GEP index to the native pointer width. The
    /// source index is an unsigned usize even on a 64-bit target using usize32.
    fn vector_element_ptr(&mut self, header: &str, index: &str, element: &Type) -> String {
        let offset = self.emit_zext_usize_to_i64(index);
        let element_ty = self.llvm_ty(element);
        let data = self.fresh_reg();
        let pointer = self.fresh_reg();
        let _ = writeln!(
            self.code,
            "  {data} = load ptr, ptr {header}\n  {pointer} = getelementptr {element_ty}, ptr {data}, i64 {offset}"
        );
        pointer
    }

    fn emit_zext_usize_to_i64(&mut self, val: &str) -> String {
        if self.reg.usize_bits > 32 {
            val.to_string()
        } else {
            let r = self.fresh_reg();
            let _ = writeln!(self.code, "  {r} = zext i32 {val} to i64");
            r
        }
    }

    // A detached member receives a null scheduler. Each activation releases
    // what it still owns and returns to the stop path in its caller.
    fn on_member_stop(&mut self, cleanup: impl FnOnce(&mut Self)) {
        if !self.can_stop {
            return;
        }
        let stopping = self.fresh_reg();
        let stop = self.fresh_label("stop_member");
        let ready = self.fresh_label("resume_member");
        let _ = writeln!(
            self.code,
            "  {stopping} = icmp eq ptr %task_scheduler, null\n  br i1 {stopping}, label %{stop}, label %{ready}\n{stop}:"
        );
        cleanup(self);
        let _ = writeln!(self.code, "  ret i32 -3\n{ready}:");
    }

    fn emit_drop_ptr(&mut self, ptr: &str, ty: &Type) {
        if needs_drop(self.program, ty) {
            let tid = self.reg.intern_type(ty);
            self.reg.require_drop(tid);
            let _ = writeln!(self.code, "  call fastcc void @vn2_drop_{tid}(ptr {ptr})");
        }
    }

    fn emit_release_ptr(&mut self, ptr: &str, ty: &Type) {
        if needs_runtime_cleanup(self.program, ty) {
            let tid = self.reg.intern_type(ty);
            self.reg.require_release(tid);
            let _ = writeln!(
                self.code,
                "  call fastcc void @vn2_release_{tid}(ptr {ptr})"
            );
        }
    }

    /// A copy of the string at `ptr`, which owns its text.
    fn emit_string_copy(&mut self, ptr: &str) -> String {
        let tid = self.reg.intern_type(&Type::String);
        self.reg.require_clone(tid);
        let copy = self.fresh_reg();
        let _ = writeln!(
            self.code,
            "  {copy} = call fastcc %vn2.string @vn2_clone_{tid}(ptr {ptr})"
        );
        copy
    }

    /// The value that the boxes `val` of type `ty` hold, one inside the
    /// other: a decision by value takes a box apart as what it holds
    /// ([C1]), and the storage of each box is released as the value leaves
    /// it ([T2]). Another value is given back as it is.
    fn out_of_boxes(&mut self, val: String, ty: &Type) -> String {
        let mut val = val;
        let mut ty = ty;
        while let Type::Box(inner) = ty {
            let ll = self.llvm_ty(inner);
            let held = self.fresh_reg();
            let _ = writeln!(self.code, "  {held} = load {ll}, ptr {val}");
            self.reg.needed_libc = true;
            let _ = writeln!(self.code, "  call void @free(ptr {val})");
            val = held;
            ty = inner;
        }
        val
    }

    fn finish_read_operand(&mut self, op: ReadOperand) {
        if let ReadOperand::OwnedTemp { owner, ty, .. } = op {
            self.emit_drop_ptr(&owner, &ty);
        }
    }

    fn read_operand_ptr<'b>(&mut self, op: &'b ReadOperand) -> &'b str {
        match op {
            ReadOperand::PlacePtr(p) | ReadOperand::OwnedTemp { ptr: p, .. } => p,
        }
    }

    fn emit_place_ptr(&mut self, place: &Place, access: &VarAccess<'_>) -> String {
        let mut cur_ptr = match access {
            VarAccess::ControlSlots(body) => {
                let root_ty = &body.vars[place.root].ty;
                if matches!(root_ty, Type::Ref(_, _)) {
                    self.load_borrow_target(&format!("%slot_{}", place.root), root_ty)
                } else {
                    format!("%slot_{}", place.root)
                }
            }
            VarAccess::DirectParams(_) => unreachable!("Place only exists inside ControlBody"),
        };
        let mut cur_ty = place.root_ty.deref_type().clone();
        for step in &place.steps {
            match step {
                // [E-Open]: the contents of a cell are where the cell is
                // ([E-Cell]), so the opening is made at the address of the
                // cell, through whatever borrow led to it. The step ends
                // its place, but for the step into a box that the contents
                // are ([C1]).
                PlaceStep::Open(_) => {}
                PlaceStep::Field(sid, fidx, fty) => {
                    let s_ll = self.llvm_ty(&Type::Struct(*sid, String::new()));
                    let gep = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {gep} = getelementptr {s_ll}, ptr {cur_ptr}, i32 0, i32 {fidx}"
                    );
                    if matches!(fty, Type::Ref(_, _)) {
                        cur_ptr = self.load_borrow_target(&gep, fty);
                    } else {
                        cur_ptr = gep;
                    }
                    cur_ty = fty.deref_type().clone();
                }
                PlaceStep::Index(idx_expr, elem_ty) => {
                    let idx_val = self.emit_expr(idx_expr, access);
                    cur_ptr = self.vector_element_ptr(&cur_ptr, &idx_val, elem_ty);
                    cur_ty = elem_ty.clone();
                }
                // [E-Box]: the place of what a box holds is its storage.
                PlaceStep::Unbox(inner) => {
                    let held = self.fresh_reg();
                    let _ = writeln!(self.code, "  {held} = load ptr, ptr {cur_ptr}");
                    cur_ptr = held;
                    cur_ty = inner.clone();
                }
                // A proved range projects the current vector's elements or
                // the current string's UTF-8 bytes. The type of the range
                // stays that of its container for a following projection.
                PlaceStep::Range(from, to, _) => {
                    let from = self.emit_expr(from, access);
                    let to = self.emit_expr(to, access);
                    let u = self.usize_ty();
                    let address_offset = self.emit_zext_usize_to_i64(&from);
                    let text = cur_ty == Type::String;
                    let element = match &cur_ty {
                        Type::String => "i8".to_string(),
                        Type::Vector(inner) => self.llvm_ty(inner),
                        _ => unreachable!("a resolved range has a vector or string container"),
                    };
                    let data = self.fresh_reg();
                    let first = self.fresh_reg();
                    let len = self.fresh_reg();
                    let half = self.fresh_reg();
                    let slice = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {data} = load ptr, ptr {cur_ptr}\n  {first} = getelementptr {element}, ptr {data}, i64 {address_offset}\n  {len} = sub {u} {to}, {from}\n  {half} = insertvalue %vn2.slice poison, ptr {first}, 0\n  {slice} = insertvalue %vn2.slice {half}, {u} {len}, 1"
                    );
                    cur_ptr = self.slice_header(&slice, text);
                }
                // [E-Bytes]: a text and a vector have their data and their
                // length in the same two words, so the bytes of a text are
                // at its own address; the borrow made there takes those two
                // words and nothing reads the third through it. The step
                // ends its place.
                PlaceStep::Bytes => {}
            }
        }
        let _ = cur_ty;
        cur_ptr
    }

    fn emit_expr_ptr_if_place(&mut self, expr: &Expr, access: &VarAccess<'_>) -> Option<String> {
        match expr {
            Expr::Var(VarRef::Local(id), _) => {
                let VarAccess::ControlSlots(body) = access else {
                    return None;
                };
                let ty = &body.vars[*id].ty;
                if matches!(ty, Type::Ref(_, _)) {
                    Some(self.load_borrow_target(&format!("%slot_{id}"), ty))
                } else {
                    Some(format!("%slot_{id}"))
                }
            }
            Expr::Var(VarRef::Parameter(idx), _) => {
                let VarAccess::DirectParams(func) = access else {
                    return None;
                };
                let ty = &func.parameters[*idx].ty;
                if matches!(ty, Type::Ref(_, _)) {
                    Some(self.borrow_target(&format!("%p{idx}"), ty))
                } else {
                    None
                }
            }
            Expr::Move(inner, _) => self.emit_expr_ptr_if_place(inner, access),
            Expr::Borrow(_, place, _) => Some(self.emit_place_ptr(place, access)),
            // What a box that is a place holds is in the box's storage.
            Expr::Unbox(inner, _) => {
                let at = self.emit_expr_ptr_if_place(inner, access)?;
                let held = self.fresh_reg();
                let _ = writeln!(self.code, "  {held} = load ptr, ptr {at}");
                Some(held)
            }
            Expr::Field(base, sid, fidx, _) => {
                let decl_fty = self.program.structs[*sid].fields[*fidx].ty.clone();
                let s_ll = self.llvm_ty(&Type::Struct(*sid, String::new()));
                if matches!(decl_fty, Type::Ref(_, _)) {
                    if let Some(base_ptr) = self.emit_expr_ptr_if_place(base, access) {
                        let gep = self.fresh_reg();
                        let _ = writeln!(
                            self.code,
                            "  {gep} = getelementptr {s_ll}, ptr {base_ptr}, i32 0, i32 {fidx}"
                        );
                        Some(self.load_borrow_target(&gep, &decl_fty))
                    } else {
                        let b_val = self.emit_expr(base, access);
                        let deref = self.fresh_reg();
                        let _ =
                            writeln!(self.code, "  {deref} = extractvalue {s_ll} {b_val}, {fidx}");
                        Some(self.borrow_target(&deref, &decl_fty))
                    }
                } else {
                    let base_ptr = self.emit_expr_ptr_if_place(base, access)?;
                    let gep = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {gep} = getelementptr {s_ll}, ptr {base_ptr}, i32 0, i32 {fidx}"
                    );
                    Some(gep)
                }
            }
            Expr::Index(base, idx_expr, elem_ty) => {
                let base_ptr = self.emit_expr_ptr_if_place(base, access)?;
                let idx_val = self.emit_expr(idx_expr, access);
                Some(self.vector_element_ptr(&base_ptr, &idx_val, elem_ty))
            }
            _ => None,
        }
    }

    fn emit_read_operand(&mut self, expr: &Expr, access: &VarAccess<'_>) -> ReadOperand {
        if let Some(p) = self.emit_expr_ptr_if_place(expr, access) {
            return ReadOperand::PlacePtr(p);
        }
        if matches!(expr.ty(), Type::Ref(_, _)) {
            let value = self.emit_expr(expr, access);
            return ReadOperand::PlacePtr(self.borrow_target(&value, &expr.ty()));
        }
        // A component of a value that no name holds is read where that
        // value is, and the value is destroyed once, when the reader of
        // the component is done ([E-Field], [E-Index], [E-Temp]). Taken
        // out as a value first, the component would be read in a value
        // already destroyed, and destroyed again by its own reader (RB34).
        let component = match expr {
            Expr::Field(base, sid, fidx, _) => {
                let whole = self.emit_read_operand(base, access);
                let s_ll = self.llvm_ty(&Type::Struct(*sid, String::new()));
                let from = self.read_operand_ptr(&whole).to_string();
                let at = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {at} = getelementptr {s_ll}, ptr {from}, i32 0, i32 {fidx}"
                );
                Some((whole, at))
            }
            Expr::Index(base, idx_expr, elem_ty) => {
                let whole = self.emit_read_operand(base, access);
                let idx_val = self.emit_expr(idx_expr, access);
                let from = self.read_operand_ptr(&whole).to_string();
                let at = self.vector_element_ptr(&from, &idx_val, elem_ty);
                Some((whole, at))
            }
            // What a box holds is in the box's storage ([E-Box]).
            Expr::Unbox(inner, _) => {
                let whole = self.emit_read_operand(inner, access);
                let from = self.read_operand_ptr(&whole).to_string();
                let at = self.fresh_reg();
                let _ = writeln!(self.code, "  {at} = load ptr, ptr {from}");
                Some((whole, at))
            }
            _ => None,
        };
        if let Some((whole, at)) = component {
            return match whole {
                ReadOperand::PlacePtr(_) => ReadOperand::PlacePtr(at),
                ReadOperand::OwnedTemp { owner, ty, .. } => {
                    ReadOperand::OwnedTemp { ptr: at, owner, ty }
                }
            };
        }
        let val = self.emit_expr(expr, access);
        let ty = expr.ty().deref_type().clone();
        let ll = self.llvm_ty(&ty);
        let tmp = self.alloc_temp(&ll);
        let _ = writeln!(self.code, "  store {ll} {val}, ptr {tmp}");
        ReadOperand::OwnedTemp {
            ptr: tmp.clone(),
            owner: tmp,
            ty,
        }
    }

    fn emit_exprs_ordered(&mut self, exprs: &[Expr], access: &VarAccess<'_>) -> Vec<String> {
        let mut results: Vec<Option<String>> = vec![None; exprs.len()];
        for (i, expr) in exprs.iter().enumerate() {
            if !expr.lends() {
                results[i] = Some(self.emit_expr(expr, access));
            }
        }
        for (i, expr) in exprs.iter().enumerate() {
            if expr.lends() {
                results[i] = Some(self.emit_expr(expr, access));
            }
        }
        results.into_iter().map(|r| r.unwrap()).collect()
    }

    fn emit_expr(&mut self, expr: &Expr, access: &VarAccess<'_>) -> String {
        match expr {
            // [E-Cell]: a cell is the value it is made of, and its contents
            // are that value.
            Expr::Cell(inner, _) | Expr::Contents(inner, _) => self.emit_expr(inner, access),
            Expr::Apply(..) | Expr::Lambda(..) | Expr::Callee(..) => closed_away(),
            // [E-Float]: IEEE 754 at the type's width, with no flag that
            // lets LLVM reassociate, contract or assume ([R2]).
            Expr::Float(value, _) => llvm_float_constant(*value),
            Expr::FloatArithmetic(op, left, right, float_ty) => {
                let l = self.emit_expr(left, access);
                let r = self.emit_expr(right, access);
                let instr = match op {
                    Arithmetic::Add => "fadd",
                    Arithmetic::Subtract => "fsub",
                    Arithmetic::Multiply => "fmul",
                    Arithmetic::Divide => "fdiv",
                    Arithmetic::Remainder => unreachable!("no remainder of floats ([C1])"),
                };
                let reg = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {reg} = {instr} {} {l}, {r}",
                    llvm_float_ty(*float_ty)
                );
                reg
            }
            Expr::FloatNegate(inner, float_ty) => {
                let v = self.emit_expr(inner, access);
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = fneg {} {v}", llvm_float_ty(*float_ty));
                reg
            }
            Expr::ToFloat(inner, target) => {
                let v = self.emit_expr(inner, access);
                let to = llvm_float_ty(*target);
                let (instr, from) = match inner.ty().deref_type() {
                    Type::Int(source) => (
                        if source.is_signed() {
                            "sitofp"
                        } else {
                            "uitofp"
                        },
                        llvm_int_ty(*source, self.reg.usize_bits),
                    ),
                    Type::Float(source) if source == target => return v,
                    Type::Float(FloatType::F32) => ("fpext", "float"),
                    Type::Float(FloatType::F64) => ("fptrunc", "double"),
                    other => unreachable!("a conversion to a float of a value of type {other}"),
                };
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = {instr} {from} {v} to {to}");
                reg
            }
            // [E-Box]: the value in storage of its own, asked of the host.
            Expr::Box(inner, _) => {
                let held_ty = inner.ty().deref_type().clone();
                let val = self.emit_expr(inner, access);
                self.reg.needed_libc = true;
                let ll = self.llvm_ty(&held_ty);
                let sp = self.fresh_reg();
                let bytes = self.fresh_reg();
                let storage = self.fresh_reg();
                let _ = writeln!(self.code, "  {sp} = getelementptr {ll}, ptr null, i32 1");
                let _ = writeln!(self.code, "  {bytes} = ptrtoint ptr {sp} to i64");
                let _ = writeln!(self.code, "  {storage} = call ptr @malloc(i64 {bytes})");
                let given = self.fresh_label("boxed");
                emit_storage_check(&mut self.code, &storage, &bytes, &given);
                let _ = writeln!(self.code, "  store {ll} {val}, ptr {storage}");
                storage
            }
            // What a box holds, read where the box is. A box that is no
            // place is a temporary: its storage is released once the value
            // is out of it.
            Expr::Unbox(inner, held_ty) => {
                let ll = self.llvm_ty(held_ty);
                if let Some(at) = self.emit_expr_ptr_if_place(expr, access) {
                    let r = self.fresh_reg();
                    let _ = writeln!(self.code, "  {r} = load {ll}, ptr {at}");
                    return r;
                }
                let storage = self.emit_expr(inner, access);
                let r = self.fresh_reg();
                let _ = writeln!(self.code, "  {r} = load {ll}, ptr {storage}");
                if !rooted_in_name(inner) {
                    self.reg.needed_libc = true;
                    let _ = writeln!(self.code, "  call void @free(ptr {storage})");
                }
                r
            }
            Expr::Boolean(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Expr::TasksEmpty(id, _) => tasks::new_set(self, *id),
            Expr::Count(set) => tasks::count(self, *set),
            // [E-Limit]: the greatest `usize` of the target.
            Expr::UsizeMax => {
                let bits = self.reg.usize_bits;
                let max = if bits >= 64 {
                    u64::MAX
                } else {
                    (1u64 << bits) - 1
                };
                format!("{max}")
            }
            Expr::Integer(val, int_ty) => {
                let bits = int_bits(*int_ty, self.reg.usize_bits);
                let raw = val.to_i128().unwrap_or(0) as u128;
                let masked = if bits >= 64 {
                    raw as u64
                } else {
                    (raw as u64) & ((1u64 << bits) - 1)
                };
                format!("{masked}")
            }
            Expr::String(s) => {
                let bytes = s.as_bytes();
                let g = self.reg.intern_bytes(bytes);
                let len = bytes.len();
                let u = self.usize_ty();
                let t = self.alloc_temp("%vn2.string");
                let p0 = self.fresh_reg();
                let p1 = self.fresh_reg();
                let p2 = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {p0} = getelementptr %vn2.string, ptr {t}, i32 0, i32 0"
                );
                let _ = writeln!(
                    self.code,
                    "  {p1} = getelementptr %vn2.string, ptr {t}, i32 0, i32 1"
                );
                let _ = writeln!(
                    self.code,
                    "  {p2} = getelementptr %vn2.string, ptr {t}, i32 0, i32 2"
                );
                let _ = writeln!(self.code, "  store ptr {g}, ptr {p0}");
                let _ = writeln!(self.code, "  store {u} {len}, ptr {p1}");
                let _ = writeln!(self.code, "  store {u} 0, ptr {p2}");
                let res = self.fresh_reg();
                let _ = writeln!(self.code, "  {res} = load %vn2.string, ptr {t}");
                res
            }
            Expr::EmptyMap(_) => "zeroinitializer".to_string(),
            Expr::Var(var_ref, var_ty) => match (var_ref, access) {
                (VarRef::Parameter(idx), VarAccess::DirectParams(func)) => {
                    let param_ty = &func.parameters[*idx].ty;
                    if matches!(param_ty, Type::Ref(_, _)) && !matches!(var_ty, Type::Ref(_, _)) {
                        let at = self.borrow_target(&format!("%p{idx}"), param_ty);
                        let ll = self.llvm_ty(var_ty);
                        let reg = self.fresh_reg();
                        let _ = writeln!(self.code, "  {reg} = load {ll}, ptr {at}");
                        reg
                    } else {
                        format!("%p{idx}")
                    }
                }
                (VarRef::Local(id), VarAccess::ControlSlots(body)) => {
                    let slot_ty = &body.vars[*id].ty;
                    if matches!(slot_ty, Type::Ref(_, _)) {
                        if matches!(var_ty, Type::Ref(_, _)) {
                            let ll = self.llvm_ty(slot_ty);
                            let borrow = self.fresh_reg();
                            let _ = writeln!(self.code, "  {borrow} = load {ll}, ptr %slot_{id}");
                            borrow
                        } else {
                            let at = self.load_borrow_target(&format!("%slot_{id}"), slot_ty);
                            let ll = self.llvm_ty(var_ty);
                            let val_r = self.fresh_reg();
                            let _ = writeln!(self.code, "  {val_r} = load {ll}, ptr {at}");
                            val_r
                        }
                    } else {
                        let ll = self.llvm_ty(var_ty);
                        let reg = self.fresh_reg();
                        let _ = writeln!(self.code, "  {reg} = load {ll}, ptr %slot_{id}");
                        reg
                    }
                }
                _ => unreachable!("resolved body/function variable access mismatch"),
            },
            Expr::Move(inner, _) => self.emit_expr(inner, access),
            Expr::Borrow(_, place, ty) => {
                let target = self.emit_place_ptr(place, access);
                self.borrow_at(&target, ty)
            }
            Expr::Field(base, sid, fidx, fty) => {
                let decl_fty = self.program.structs[*sid].fields[*fidx].ty.clone();
                let s_ll = self.llvm_ty(&Type::Struct(*sid, String::new()));
                let raw_val = if let Some(p) = self.emit_expr_ptr_if_place(base, access) {
                    let gep = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {gep} = getelementptr {s_ll}, ptr {p}, i32 0, i32 {fidx}"
                    );
                    let f_ll = self.llvm_ty(&decl_fty);
                    let r = self.fresh_reg();
                    let _ = writeln!(self.code, "  {r} = load {f_ll}, ptr {gep}");
                    r
                } else if rooted_in_name(base) || matches!(base.ty(), Type::Ref(_, _)) {
                    let b_val = self.emit_expr(base, access);
                    let r = self.fresh_reg();
                    let _ = writeln!(self.code, "  {r} = extractvalue {s_ll} {b_val}, {fidx}");
                    r
                } else {
                    // A field of a temporary, or of a component of one,
                    // which is destroyed once the field is read ([E-Temp]);
                    // the field is a copy ([O3]).
                    let whole = self.emit_read_operand(base, access);
                    let from = self.read_operand_ptr(&whole).to_string();
                    let gep = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {gep} = getelementptr {s_ll}, ptr {from}, i32 0, i32 {fidx}"
                    );
                    let f_ll = self.llvm_ty(&decl_fty);
                    let r = self.fresh_reg();
                    let _ = writeln!(self.code, "  {r} = load {f_ll}, ptr {gep}");
                    self.finish_read_operand(whole);
                    r
                };
                if matches!(decl_fty, Type::Ref(_, _)) && !matches!(fty, Type::Ref(_, _)) {
                    let at = self.borrow_target(&raw_val, &decl_fty);
                    let v_ll = self.llvm_ty(fty);
                    let deref = self.fresh_reg();
                    let _ = writeln!(self.code, "  {deref} = load {v_ll}, ptr {at}");
                    deref
                } else {
                    raw_val
                }
            }
            Expr::Index(base, idx_expr, elem_ty) => {
                let op = self.emit_read_operand(base, access);
                let idx_val = self.emit_expr(idx_expr, access);
                let bp = self.read_operand_ptr(&op).to_string();
                let e_ll = self.llvm_ty(elem_ty);
                let gep = self.vector_element_ptr(&bp, &idx_val, elem_ty);
                let r = self.fresh_reg();
                let _ = writeln!(self.code, "  {r} = load {e_ll}, ptr {gep}");
                self.finish_read_operand(op);
                r
            }
            Expr::Struct(sid, fields, _) => {
                let s_ll = self.llvm_ty(&Type::Struct(*sid, String::new()));
                if fields.is_empty() {
                    return "zeroinitializer".to_string();
                }
                let raw_vals = if self.program.structs[*sid].is_view {
                    self.emit_exprs_ordered(fields, access)
                } else {
                    fields.iter().map(|f| self.emit_expr(f, access)).collect()
                };
                let f_vals: Vec<(String, Type)> = raw_vals
                    .into_iter()
                    .zip(fields)
                    .map(|(val, f)| (val, f.ty()))
                    .collect();
                let tmp = self.alloc_temp(&s_ll);
                for (fi, (val, fty)) in f_vals.into_iter().enumerate() {
                    let f_ll = self.llvm_ty(&fty);
                    let gep = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {gep} = getelementptr {s_ll}, ptr {tmp}, i32 0, i32 {fi}"
                    );
                    let _ = writeln!(self.code, "  store {f_ll} {val}, ptr {gep}");
                }
                let r = self.fresh_reg();
                let _ = writeln!(self.code, "  {r} = load {s_ll}, ptr {tmp}");
                r
            }
            Expr::Variant(vid, cidx, fields, _) => {
                if is_unit_variant(self.program, *vid) {
                    return format!("{cidx}");
                }
                let v_ll = self.llvm_ty(&Type::Variant(*vid, String::new()));
                let mut f_vals = Vec::with_capacity(fields.len());
                for f in fields {
                    f_vals.push((self.emit_expr(f, access), f.ty()));
                }
                let tmp = self.alloc_temp(&v_ll);
                let _ = writeln!(self.code, "  store {v_ll} zeroinitializer, ptr {tmp}");
                let tp = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {tp} = getelementptr {v_ll}, ptr {tmp}, i32 0, i32 0"
                );
                let _ = writeln!(self.code, "  store i32 {cidx}, ptr {tp}");
                if !f_vals.is_empty() {
                    let sub_ll = format!("%vn2.variant.{vid}.c{cidx}");
                    let pp = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {pp} = getelementptr {v_ll}, ptr {tmp}, i32 0, i32 1"
                    );
                    for (fi, (val, fty)) in f_vals.into_iter().enumerate() {
                        let f_ll = self.llvm_ty(&fty);
                        let gp = self.fresh_reg();
                        let _ = writeln!(
                            self.code,
                            "  {gp} = getelementptr {sub_ll}, ptr {pp}, i32 0, i32 {fi}"
                        );
                        let _ = writeln!(self.code, "  store {f_ll} {val}, ptr {gp}");
                    }
                }
                let r = self.fresh_reg();
                let _ = writeln!(self.code, "  {r} = load {v_ll}, ptr {tmp}");
                r
            }
            Expr::Vector(items, vec_ty) => {
                if items.is_empty() {
                    return "zeroinitializer".to_string();
                }
                self.reg.needed_libc = true;
                let Type::Vector(elem_ty) = vec_ty.deref_type() else {
                    unreachable!();
                };
                let e_ll = self.llvm_ty(elem_ty);
                let u = self.usize_ty();
                let mut vals = Vec::with_capacity(items.len());
                for item in items {
                    vals.push(self.emit_expr(item, access));
                }
                let n = vals.len();
                let sp = self.fresh_reg();
                let stride = self.fresh_reg();
                let bytes = self.fresh_reg();
                let buf = self.fresh_reg();
                let _ = writeln!(self.code, "  {sp} = getelementptr {e_ll}, ptr null, i32 1");
                let _ = writeln!(self.code, "  {stride} = ptrtoint ptr {sp} to i64");
                let _ = writeln!(self.code, "  {bytes} = mul i64 {n}, {stride}");
                let _ = writeln!(self.code, "  {buf} = call ptr @malloc(i64 {bytes})");
                let given = self.fresh_label("storage");
                emit_storage_check(&mut self.code, &buf, &bytes, &given);
                for (i, v) in vals.into_iter().enumerate() {
                    let ep = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {ep} = getelementptr {e_ll}, ptr {buf}, i64 {i}"
                    );
                    let _ = writeln!(self.code, "  store {e_ll} {v}, ptr {ep}");
                }
                let tmp = self.alloc_temp("%vn2.vec");
                let p0 = self.fresh_reg();
                let p1 = self.fresh_reg();
                let p2 = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {p0} = getelementptr %vn2.vec, ptr {tmp}, i32 0, i32 0"
                );
                let _ = writeln!(
                    self.code,
                    "  {p1} = getelementptr %vn2.vec, ptr {tmp}, i32 0, i32 1"
                );
                let _ = writeln!(
                    self.code,
                    "  {p2} = getelementptr %vn2.vec, ptr {tmp}, i32 0, i32 2"
                );
                let _ = writeln!(self.code, "  store ptr {buf}, ptr {p0}");
                let _ = writeln!(self.code, "  store {u} {n}, ptr {p1}");
                let _ = writeln!(self.code, "  store {u} {n}, ptr {p2}");
                let r = self.fresh_reg();
                let _ = writeln!(self.code, "  {r} = load %vn2.vec, ptr {tmp}");
                r
            }
            Expr::ScalarBoundary(text, position) => {
                text_view::scalar_boundary(self, text, position, access)
            }
            Expr::Len(arg) => {
                let op = self.emit_read_operand(arg, access);
                let ptr = self.read_operand_ptr(&op).to_string();
                let ll = self.llvm_ty(arg.ty().deref_type());
                let u = self.usize_ty();
                let lp = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {lp} = getelementptr {ll}, ptr {ptr}, i32 0, i32 1"
                );
                let len = self.fresh_reg();
                let _ = writeln!(self.code, "  {len} = load {u}, ptr {lp}");
                self.finish_read_operand(op);
                len
            }
            Expr::Clone(arg, out_ty) => {
                let tid = self.reg.intern_type(out_ty);
                self.reg.require_clone(tid);
                let op = self.emit_read_operand(arg, access);
                let ptr = self.read_operand_ptr(&op).to_string();
                let ll = self.llvm_ty(out_ty);
                let r = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {r} = call fastcc {ll} @vn2_clone_{tid}(ptr {ptr})"
                );
                self.finish_read_operand(op);
                r
            }
            Expr::TextJoin(parts) => text_join::emit(self, parts, access),
            Expr::Trim(arg) => {
                self.reg.needed_str = true;
                self.reg.needed_libc = true;
                let op = self.emit_read_operand(arg, access);
                let ptr = self.read_operand_ptr(&op).to_string();
                let r = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {r} = call fastcc %vn2.string @vn2_str_trim(ptr {ptr})"
                );
                self.finish_read_operand(op);
                r
            }
            Expr::Not(inner) => {
                let v = self.emit_expr(inner, access);
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = xor i1 {v}, true");
                reg
            }
            Expr::Total(overflow, op, left, right, int_ty) => {
                let l = self.emit_expr(left, access);
                let r = self.emit_expr(right, access);
                self.emit_total(*overflow, *op, &l, &r, *int_ty)
            }
            Expr::Convert(inner, target) => {
                let v = self.emit_expr(inner, access);
                let source = match inner.ty().deref_type() {
                    Type::Int(source) => *source,
                    other => unreachable!("a conversion of a value of type {other}"),
                };
                let bits = self.reg.usize_bits;
                let (from, to) = (int_bits(source, bits), int_bits(*target, bits));
                // [E-Convert]: the checker proved that the value fits, so a
                // narrower target keeps its low bits and loses nothing.
                let instr = if to > from {
                    if source.is_signed() { "sext" } else { "zext" }
                } else if to < from {
                    "trunc"
                } else {
                    return v;
                };
                let reg = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {reg} = {instr} {} {v} to {}",
                    llvm_int_ty(source, bits),
                    llvm_int_ty(*target, bits)
                );
                reg
            }
            Expr::Negate(inner, int_ty) => {
                let v = self.emit_expr(inner, access);
                let ll_ty = llvm_int_ty(*int_ty, self.reg.usize_bits);
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = sub {ll_ty} 0, {v}");
                reg
            }
            Expr::Arithmetic(op, left, right, int_ty) => {
                let l = self.emit_expr(left, access);
                let r = self.emit_expr(right, access);
                let ll_ty = llvm_int_ty(*int_ty, self.reg.usize_bits);
                // LLVM srem is undefined on signed MIN % -1. Villanelle's
                // remainder is zero for every dividend with divisor -1.
                let r = if *op == Arithmetic::Remainder && int_ty.is_signed() {
                    let minus_one = self.fresh_reg();
                    let divisor = self.fresh_reg();
                    let _ = writeln!(self.code, "  {minus_one} = icmp eq {ll_ty} {r}, -1");
                    let _ = writeln!(
                        self.code,
                        "  {divisor} = select i1 {minus_one}, {ll_ty} 1, {ll_ty} {r}"
                    );
                    divisor
                } else {
                    r
                };
                let instr = match op {
                    Arithmetic::Add => "add",
                    Arithmetic::Subtract => "sub",
                    Arithmetic::Multiply => "mul",
                    Arithmetic::Divide => {
                        if int_ty.is_signed() {
                            "sdiv"
                        } else {
                            "udiv"
                        }
                    }
                    Arithmetic::Remainder => {
                        if int_ty.is_signed() {
                            "srem"
                        } else {
                            "urem"
                        }
                    }
                };
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = {instr} {ll_ty} {l}, {r}");
                reg
            }
            Expr::Compare(cmp, left, right) => {
                let op_ty = left.ty();
                let deref = op_ty.deref_type().clone();
                if let Type::Float(float_ty) = deref {
                    // [E-Float]: ordered comparisons, false where either is
                    // NaN, and `≠` the negation of `=`, true for NaN.
                    let l = self.emit_expr(left, access);
                    let r = self.emit_expr(right, access);
                    let pred = match cmp {
                        Comparison::Equal => "oeq",
                        Comparison::NotEqual => "une",
                        Comparison::Less => "olt",
                        Comparison::LessEqual => "ole",
                        Comparison::Greater => "ogt",
                        Comparison::GreaterEqual => "oge",
                    };
                    let reg = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {reg} = fcmp {pred} {} {l}, {r}",
                        llvm_float_ty(float_ty)
                    );
                    return reg;
                }
                if deref.is_scalar() {
                    let l = self.emit_expr(left, access);
                    let r = self.emit_expr(right, access);
                    let ll_ty = self.llvm_ty(&deref);
                    let signed = matches!(deref, Type::Int(int_ty) if int_ty.is_signed());
                    let pred = match (cmp, signed) {
                        (Comparison::Equal, _) => "eq",
                        (Comparison::NotEqual, _) => "ne",
                        (Comparison::Less, true) => "slt",
                        (Comparison::Less, false) => "ult",
                        (Comparison::LessEqual, true) => "sle",
                        (Comparison::LessEqual, false) => "ule",
                        (Comparison::Greater, true) => "sgt",
                        (Comparison::Greater, false) => "ugt",
                        (Comparison::GreaterEqual, true) => "sge",
                        (Comparison::GreaterEqual, false) => "uge",
                    };
                    let reg = self.fresh_reg();
                    let _ = writeln!(self.code, "  {reg} = icmp {pred} {ll_ty} {l}, {r}");
                    reg
                } else {
                    let tid = self.reg.intern_type(&deref);
                    self.reg.require_eq(tid);
                    let lo = self.emit_read_operand(left, access);
                    let ro = self.emit_read_operand(right, access);
                    let lp = self.read_operand_ptr(&lo).to_string();
                    let rp = self.read_operand_ptr(&ro).to_string();
                    let eq = self.fresh_reg();
                    let _ = writeln!(
                        self.code,
                        "  {eq} = call fastcc i1 @vn2_eq_{tid}(ptr {lp}, ptr {rp})"
                    );
                    self.finish_read_operand(ro);
                    self.finish_read_operand(lo);
                    if *cmp == Comparison::NotEqual {
                        let ne = self.fresh_reg();
                        let _ = writeln!(self.code, "  {ne} = xor i1 {eq}, true");
                        ne
                    } else {
                        eq
                    }
                }
            }
            // [E-Bool]: short-circuit evaluation.
            Expr::And(left, right) => {
                let tmp = self.alloc_temp("i1");
                let _ = writeln!(self.code, "  store i1 false, ptr {tmp}");
                let l = self.emit_expr(left, access);
                let rhs_lbl = self.fresh_label("and_rhs");
                let end_lbl = self.fresh_label("and_end");
                let _ = writeln!(self.code, "  br i1 {l}, label %{rhs_lbl}, label %{end_lbl}");
                let _ = writeln!(self.code, "{rhs_lbl}:");
                let r = self.emit_expr(right, access);
                let _ = writeln!(self.code, "  store i1 {r}, ptr {tmp}");
                let _ = writeln!(self.code, "  br label %{end_lbl}");
                let _ = writeln!(self.code, "{end_lbl}:");
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = load i1, ptr {tmp}");
                reg
            }
            // [E-Select]: the condition and both branches are evaluated, and
            // `select` chooses, marked `!unpredictable` so that the backend
            // keeps it free of a branch where it can (x86's conversion of
            // `cmov` to a jump honours the mark). Its type is `copy` ([C1]).
            // The mark is a hint: nothing promises code without a branch.
            Expr::Cond(Choice::Select, condition, chosen, other, ty) => {
                let ll = self.llvm_ty(ty.deref_type());
                let c = match condition.as_ref() {
                    Expr::Var(VarRef::Local(var), _)
                        if matches!(access, VarAccess::ControlSlots(_))
                            && self
                                .decided
                                .get(var)
                                .is_some_and(|flag| self.tags_stored.contains(&flag.site)) =>
                    {
                        let flag = self.decided[var].clone();
                        self.decided_condition(&flag)
                    }
                    _ => self.emit_expr(condition, access),
                };
                let first = self.emit_expr(chosen, access);
                let second = self.emit_expr(other, access);
                let reg = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {reg} = select i1 {c}, {ll} {first}, {ll} {second}, !unpredictable !{{}}"
                );
                reg
            }
            // [E-Cond]: only the branch that the condition chooses is
            // evaluated, so a branch whose obligation holds only under its
            // condition is never executed outside it. A branch of a type
            // that is not copy is a value built for the conditional ([C1]),
            // which the conditional's reader consumes or destroys.
            Expr::Cond(_, condition, chosen, other, ty) => {
                let ll = self.llvm_ty(ty.deref_type());
                let tmp = self.alloc_temp(&ll);
                let c = self.emit_expr(condition, access);
                let then_lbl = self.fresh_label("cond_then");
                let else_lbl = self.fresh_label("cond_else");
                let end_lbl = self.fresh_label("cond_end");
                let _ = writeln!(
                    self.code,
                    "  br i1 {c}, label %{then_lbl}, label %{else_lbl}"
                );
                let _ = writeln!(self.code, "{then_lbl}:");
                let first = self.emit_expr(chosen, access);
                let _ = writeln!(self.code, "  store {ll} {first}, ptr {tmp}");
                let _ = writeln!(self.code, "  br label %{end_lbl}");
                let _ = writeln!(self.code, "{else_lbl}:");
                let second = self.emit_expr(other, access);
                let _ = writeln!(self.code, "  store {ll} {second}, ptr {tmp}");
                let _ = writeln!(self.code, "  br label %{end_lbl}");
                let _ = writeln!(self.code, "{end_lbl}:");
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = load {ll}, ptr {tmp}");
                reg
            }
            Expr::Or(left, right) => {
                let tmp = self.alloc_temp("i1");
                let _ = writeln!(self.code, "  store i1 true, ptr {tmp}");
                let l = self.emit_expr(left, access);
                let rhs_lbl = self.fresh_label("or_rhs");
                let end_lbl = self.fresh_label("or_end");
                let _ = writeln!(self.code, "  br i1 {l}, label %{end_lbl}, label %{rhs_lbl}");
                let _ = writeln!(self.code, "{rhs_lbl}:");
                let r = self.emit_expr(right, access);
                let _ = writeln!(self.code, "  store i1 {r}, ptr {tmp}");
                let _ = writeln!(self.code, "  br label %{end_lbl}");
                let _ = writeln!(self.code, "{end_lbl}:");
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = load i1, ptr {tmp}");
                reg
            }
            Expr::Call(fn_id, args, ret_ty) => {
                let callee = &self.program.functions[*fn_id];
                let mut arg_pieces = Vec::new();
                let mut temp_ops = Vec::new();
                for (arg, param) in args.iter().zip(&callee.parameters) {
                    if matches!(param.ty, Type::Ref(_, _)) {
                        let op = self.emit_read_operand(arg, access);
                        let ptr = self.read_operand_ptr(&op).to_string();
                        let borrow = self.borrow_at(&ptr, &param.ty);
                        let p_ll = self.llvm_ty(&param.ty);
                        arg_pieces.push(format!("{p_ll} {borrow}"));
                        temp_ops.push(op);
                    } else {
                        let v = self.emit_expr(arg, access);
                        let p_ll = self.llvm_ty(&param.ty);
                        arg_pieces.push(format!("{p_ll} {v}"));
                    }
                }
                self.reg.request_frame(&mut self.code, &callee.name);
                let ret_ll = self.llvm_ty(ret_ty);
                let reg = self.fresh_reg();
                let _ = writeln!(
                    self.code,
                    "  {reg} = call fastcc {ret_ll} @vn2_fn_{fn_id}({})",
                    arg_pieces.join(", ")
                );
                for op in temp_ops.into_iter().rev() {
                    self.finish_read_operand(op);
                }
                reg
            }
            Expr::Old(_, _) => "zeroinitializer".to_string(),
        }
    }

    fn emit_selector(&mut self, selector: &Selector, plan: &HistoryPlan) -> String {
        match selector {
            Selector::Top => "true".to_string(),
            Selector::Atom(site, alt_pos) => {
                let bit = plan.bit[*site][*alt_pos].expect("mentioned atom has a bit");
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = load i1, ptr %bit_{bit}");
                reg
            }
            Selector::Not(inner) => {
                let v = self.emit_selector(inner, plan);
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = xor i1 {v}, true");
                reg
            }
            Selector::And(l, r) => {
                let lv = self.emit_selector(l, plan);
                let rv = self.emit_selector(r, plan);
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = and i1 {lv}, {rv}");
                reg
            }
            Selector::Or(l, r) => {
                let lv = self.emit_selector(l, plan);
                let rv = self.emit_selector(r, plan);
                let reg = self.fresh_reg();
                let _ = writeln!(self.code, "  {reg} = or i1 {lv}, {rv}");
                reg
            }
        }
    }

    /// Emits `[R4]` destruction or `[R5]` fault release for variables belonging
    /// to `target_body`, checked against static `avail_at[lookup_body][lookup_pc]`.
    #[allow(clippy::too_many_arguments)]
    fn emit_scope_cleanup(
        &mut self,
        body: &ControlBody,
        plan: &HistoryPlan,
        target_body: BodyId,
        lookup_body: BodyId,
        lookup_pc: usize,
        exclude: &[VarId],
        is_fault: bool,
    ) {
        let Some(snap) = plan.avail_at[lookup_body].get(lookup_pc) else {
            return;
        };
        for var_id in (0..body.vars.len()).rev() {
            let var = &body.vars[var_id];
            if var.body != target_body || exclude.contains(&var_id) || plan.borrowed[var_id] {
                continue;
            }
            let applicable = if is_fault {
                needs_runtime_cleanup(self.program, &var.ty)
            } else {
                needs_drop(self.program, &var.ty)
            };
            if !applicable {
                continue;
            }
            let Some(sel) = simplify_opt_selector(snap[var_id].as_ref()) else {
                continue;
            };
            let var_ty = var.ty.clone();
            if matches!(sel, Selector::Top) {
                if is_fault {
                    self.emit_release_ptr(&format!("%slot_{var_id}"), &var_ty);
                } else {
                    self.emit_drop_ptr(&format!("%slot_{var_id}"), &var_ty);
                }
            } else {
                let cond = self.emit_selector(&sel, plan);
                let do_lbl = self.fresh_label("cln_do");
                let after_lbl = self.fresh_label("cln_after");
                let _ = writeln!(
                    self.code,
                    "  br i1 {cond}, label %{do_lbl}, label %{after_lbl}"
                );
                let _ = writeln!(self.code, "{do_lbl}:");
                if is_fault {
                    self.emit_release_ptr(&format!("%slot_{var_id}"), &var_ty);
                } else {
                    self.emit_drop_ptr(&format!("%slot_{var_id}"), &var_ty);
                }
                let _ = writeln!(self.code, "  br label %{after_lbl}");
                let _ = writeln!(self.code, "{after_lbl}:");
            }
        }
    }
}

fn classify_body_roles(body: &ControlBody) -> Vec<BodyRole> {
    let mut roles = vec![BodyRole::Root; body.bodies.len()];
    for (pb_id, pb) in body.bodies.iter().enumerate() {
        for (s_idx, stmt) in pb.statements.iter().enumerate() {
            match &stmt.command {
                Command::Loop {
                    site,
                    body: inner,
                    arms,
                    ..
                } => {
                    roles[*inner] = BodyRole::Loop {
                        parent_body: pb_id,
                        stmt_idx: s_idx,
                        site: *site,
                        arms: arms.clone(),
                    };
                }
                Command::Boundary {
                    site,
                    body: b1,
                    contingency_vars,
                    message_var,
                    contingency: b2,
                    ..
                } => {
                    roles[*b1] = BodyRole::LexicalB1 {
                        parent_body: pb_id,
                        stmt_idx: s_idx,
                        site: *site,
                        b2: *b2,
                        contingency_vars: contingency_vars.clone(),
                        message_var: *message_var,
                    };
                    roles[*b2] = BodyRole::LexicalB2 {
                        parent_body: pb_id,
                        stmt_idx: s_idx,
                    };
                }
                _ => {}
            }
        }
    }
    roles
}

fn ancestor_chain_to_root(
    roles: &[BodyRole],
    start: BodyId,
    start_pc: usize,
) -> Vec<(BodyId, usize)> {
    let mut chain = vec![(start, start_pc)];
    let mut cur = start;
    while cur != 0 {
        match &roles[cur] {
            BodyRole::Root => break,
            BodyRole::Loop {
                parent_body,
                stmt_idx,
                ..
            }
            | BodyRole::LexicalB1 {
                parent_body,
                stmt_idx,
                ..
            }
            | BodyRole::LexicalB2 {
                parent_body,
                stmt_idx,
                ..
            } => {
                chain.push((*parent_body, *stmt_idx));
                cur = *parent_body;
            }
        }
    }
    chain
}

fn compute_unwind_target(
    body: &ControlBody,
    roles: &[BodyRole],
    fail_body: BodyId,
    fail_pc: usize,
) -> UnwindTarget {
    let mut frames_to_unwind = Vec::new();
    let mut cur = fail_body;
    let mut cur_pc = fail_pc;
    loop {
        frames_to_unwind.push((cur, cur_pc));
        match &roles[cur] {
            BodyRole::LexicalB1 {
                b2, message_var, ..
            } => {
                return UnwindTarget::LexicalCatch {
                    b2: *b2,
                    message_var: *message_var,
                    frames_to_unwind,
                };
            }
            BodyRole::Root => break,
            BodyRole::Loop {
                parent_body,
                stmt_idx,
                ..
            }
            | BodyRole::LexicalB2 {
                parent_body,
                stmt_idx,
                ..
            } => {
                cur = *parent_body;
                cur_pc = *stmt_idx;
            }
        }
    }
    let _ = body;
    // If Root was reached without catching:
    UnwindTarget::RootFault { frames_to_unwind }
}

fn adjust_unwind_for_named_b1(unit: UnitKind, target: UnwindTarget) -> UnwindTarget {
    match (unit, target) {
        (UnitKind::NamedBoundaryB1 { .. }, UnwindTarget::RootFault { frames_to_unwind }) => {
            UnwindTarget::NamedBoundaryB1Fault { frames_to_unwind }
        }
        (_, other) => other,
    }
}

/// The message that a fault carries on from the contingency it leaves.
#[derive(Clone, Copy, PartialEq)]
enum Carried {
    /// A new fault: its message is its own.
    Nothing,
    /// `escalate` in the contingency of a lexical boundary: the message that
    /// the contingency was entered with.
    Lexical(BodyId),
    /// `escalate` in the contingency of a named boundary.
    Unit,
}

/// Whether `body` is `home` or lies inside it.
fn is_within(roles: &[BodyRole], mut body: BodyId, home: BodyId) -> bool {
    loop {
        if body == home {
            return true;
        }
        body = match &roles[body] {
            BodyRole::Root => return false,
            BodyRole::Loop { parent_body, .. }
            | BodyRole::LexicalB1 { parent_body, .. }
            | BodyRole::LexicalB2 { parent_body, .. } => *parent_body,
        };
    }
}

/// Whether some statement consumes the name `var` of the body `home`: its
/// formula is other than `⊤` at some statement that has the name in scope.
fn is_consumed(plan: &HistoryPlan, roles: &[BodyRole], home: BodyId, var: VarId) -> bool {
    plan.avail_at.iter().enumerate().any(|(inner, snaps)| {
        is_within(roles, inner, home)
            && snaps
                .iter()
                .any(|snap| !matches!(snap[var], Some(Selector::Top)))
    })
}

/// Emits `[R2]`/`[R1]`/`[R3]`/`[R4]`/`[R5]` LLVM IR for any `ControlBody`
/// (defined control, named boundary B1, or named boundary B2).
#[allow(clippy::too_many_arguments)]
fn emit_body_unit<'a>(
    out: &mut String,
    program: &'a Program,
    reg: &mut RuntimeRegistry<'a>,
    term_tys: &[Option<Type>],
    unit: UnitKind,
    fn_name: &str,
    params_sig: &[(String, Type)],
    body: &ControlBody,
    unit_out_fault: Option<String>,
    unit_out_term: Option<(String, Type)>,
    pre_bound_var_count: usize,
) -> Result<(), String> {
    let mut plan = build_plan(program, body, pre_bound_var_count);
    let roles = classify_body_roles(body);
    // The message of a fault has one owner. A contingency holds it for
    // `escalate` in a slot of its own (`%lex_fault_<body>`, `%unit_fault`);
    // the name that the contingency gives it reads that slot where no
    // statement consumes the name, and owns a copy otherwise.
    for role in &roles {
        if let BodyRole::LexicalB1 {
            b2,
            message_var: Some(message),
            ..
        } = role
        {
            plan.borrowed[*message] = !is_consumed(&plan, &roles, *b2, *message);
        }
    }
    let unit_message: Option<VarId> = match unit {
        UnitKind::NamedBoundaryB2 => Some(params_sig.len() - 1),
        UnitKind::Control { .. } | UnitKind::NamedBoundaryB1 { .. } => None,
    };
    if let Some(message) = unit_message {
        plan.borrowed[message] = !is_consumed(&plan, &roles, 0, message);
    }
    let plan = plan;
    let mut emitter = IrEmitter::new(program, reg);
    // A contingency names no boundary here, so it is taken to be on a cycle
    // where the program has one.
    emitter.on_cycle = match unit {
        UnitKind::Control { id, .. } => emitter.reg.cyclic.contains(&cycles::Unit::Control(id)),
        UnitKind::NamedBoundaryB1 { id, .. } => {
            emitter.reg.cyclic.contains(&cycles::Unit::Boundary(id))
        }
        UnitKind::NamedBoundaryB2 => !emitter.reg.cyclic.is_empty(),
    };
    if let UnitKind::Control { id, frame: None } = unit
        && emitter.reg.takes_limit(id)
    {
        emitter.limit = Some("%vn2_limit".to_string());
    }

    emitter.can_stop = match unit {
        UnitKind::Control {
            id,
            frame: Some(tasks::Frame::Member),
        } => emitter.reg.stop.members.contains(&id),
        UnitKind::Control {
            id,
            frame: Some(tasks::Frame::Nested),
        } => emitter
            .reg
            .stop
            .nested
            .contains(&tasks::TaskBody::Control(id)),
        UnitKind::NamedBoundaryB1 { id, nested: true } => emitter
            .reg
            .stop
            .nested
            .contains(&tasks::TaskBody::Boundary(id)),
        _ => false,
    };
    emitter.member_faults = match unit {
        UnitKind::Control { id, .. } => emitter
            .reg
            .stop
            .fault_units
            .contains(&tasks::TaskBody::Control(id)),
        UnitKind::NamedBoundaryB1 { id, .. } => emitter
            .reg
            .stop
            .fault_units
            .contains(&tasks::TaskBody::Boundary(id)),
        UnitKind::NamedBoundaryB2 => false,
    };
    if matches!(
        unit,
        UnitKind::Control { frame: Some(_), .. } | UnitKind::NamedBoundaryB1 { nested: true, .. }
    ) {
        emitter.resume_points = Some(Vec::new());
    } else {
        let is_control = matches!(unit, UnitKind::Control { .. });
        let mut sig_parts: Vec<String> = params_sig
            .iter()
            .map(|(n, ty)| {
                if is_control && matches!(ty, Type::Ref(..)) && !is_slice(ty) {
                    // Nothing writes what a shared borrow refers to while the
                    // control runs, unless a cell is in it: an opening
                    // writes there ([L3]). So LLVM may keep what it has read
                    // (RB39).
                    let alias = if matches!(ty, Type::Ref(BorrowMode::Exclusive, _)) {
                        "noalias "
                    } else if program.cell_occurs(ty) {
                        ""
                    } else {
                        "noalias readonly "
                    };
                    let usize_bits = emitter.reg.usize_bits;
                    let attributes = borrow_attributes(program, ty, usize_bits);
                    format!("ptr {alias}{attributes}{n}")
                } else {
                    format!("{} {n}", emitter.llvm_ty(ty))
                }
            })
            .collect();
        if let UnitKind::Control { id, .. } = unit {
            for (alt_idx, alt) in program.controls[id].contract.iter().enumerate() {
                for (field_idx, _) in alt.fields.iter().enumerate() {
                    sig_parts.push(format!("ptr %out_{alt_idx}_{field_idx}"));
                }
            }
        }
        if let Some(ref fptr) = unit_out_fault {
            sig_parts.push(format!("ptr {fptr}"));
        }
        if let Some((ref tptr, _)) = unit_out_term {
            sig_parts.push(format!("ptr {tptr}"));
        }

        if matches!(unit, UnitKind::Control { id, .. } if program.controls[id].is_async)
            || matches!(unit, UnitKind::NamedBoundaryB1 { id, .. } if program.boundaries[id].is_async)
        {
            sig_parts.push("ptr %owner_scheduler".into());
        }
        if let Some(limit) = &emitter.limit {
            sig_parts.push(format!("i64 {limit}"));
        }
        let _ = writeln!(
            out,
            "define internal fastcc i32 @{fn_name}({}) nounwind {{",
            sig_parts.join(", ")
        );
    }

    // [R1]: Allocate flat native slots for all variables of `body.vars`.
    for (var_id, var) in body.vars.iter().enumerate() {
        let ll_ty = emitter.llvm_ty(&var.ty);
        emitter.slots.push((format!("%slot_{var_id}"), ll_ty));
    }
    // RB31: the tags that a select reads its condition through. Only in a
    // unit whose slots live for the whole call: no frame of a task.
    if matches!(unit, UnitKind::Control { id, frame: None } if !program.controls[id].is_async) {
        emitter.decided = decided_flags(body, params_sig.len());
        let sites: BTreeSet<SiteId> = emitter.decided.values().map(|flag| flag.site).collect();
        for site in sites {
            emitter
                .slots
                .push((format!("%sitetag_{site}"), "i32".into()));
        }
    }
    // [R3]: Allocate `i1` history bits ONLY for atoms mentioned in reachable selectors / cleanup.
    for bit_id in 0..plan.bits {
        emitter.slots.push((format!("%bit_{bit_id}"), "i1".into()));
    }
    // Allocate lexical boundary fault message buffers and loop recover param snapshots.
    for (bid, role) in roles.iter().enumerate() {
        if matches!(role, BodyRole::LexicalB2 { .. }) {
            emitter
                .slots
                .push((format!("%lex_fault_{bid}"), "%vn2.string".into()));
        }
    }

    tasks::init_owner(&mut emitter, body);

    // A newly bound nested activation is at PC zero. Its caller may have
    // yielded to a faulted owner before this callee ran its first statement.
    if let UnitKind::Control {
        id,
        frame: Some(tasks::Frame::Nested),
    } = unit
    {
        emitter.on_member_stop(|em| tasks::release_bound_inputs(em, id, "%frame"));
        // Or its caller yielded and a member's fault arrived for this task
        // ([E-MemberFault]): this activation owns no set yet, so it is above
        // the owner and stops, and its caller asks at its await.
        if emitter.member_faults {
            let pool = emitter.fresh_reg();
            let arrived = emitter.fresh_reg();
            let stop = emitter.fresh_label("member_fault_start");
            let on = emitter.fresh_label("member_start");
            let _ = writeln!(
                emitter.code,
                "  {pool} = call fastcc ptr @vn2_member_fault(ptr %task_scheduler)\n  {arrived} = icmp ne ptr {pool}, null\n  br i1 {arrived}, label %{stop}, label %{on}\n{stop}:"
            );
            tasks::release_bound_inputs(&mut emitter, id, "%frame");
            let _ = writeln!(emitter.code, "  ret i32 -4\n{on}:");
        }
    }
    // So is a member that has not had its first turn, when its owner unwinds.
    if let UnitKind::Control {
        id,
        frame: Some(tasks::Frame::Member),
    } = unit
    {
        emitter.on_member_stop(|em| tasks::release_member_inputs(em, id));
    }

    // Store entry parameters and zero remaining slots.
    for (idx, (pname, pty)) in params_sig.iter().enumerate() {
        let ll = emitter.llvm_ty(pty);
        let _ = writeln!(emitter.code, "  store {ll} {pname}, ptr %slot_{idx}");
    }
    for var_id in params_sig.len()..body.vars.len() {
        let ll = emitter.llvm_ty(&body.vars[var_id].ty);
        let zero = if body.vars[var_id].ty == Type::Bool {
            "false"
        } else {
            "zeroinitializer"
        };
        let _ = writeln!(emitter.code, "  store {ll} {zero}, ptr %slot_{var_id}");
    }
    for bit_id in 0..plan.bits {
        let _ = writeln!(emitter.code, "  store i1 false, ptr %bit_{bit_id}");
    }
    if let Some(message) = unit_message {
        emitter
            .slots
            .push(("%unit_fault".into(), "%vn2.string".into()));
        let _ = writeln!(emitter.code, "  store %vn2.string %m_in, ptr %unit_fault");
        if !plan.borrowed[message] {
            let copy = emitter.emit_string_copy("%unit_fault");
            let _ = writeln!(
                emitter.code,
                "  store %vn2.string {copy}, ptr %slot_{message}"
            );
        }
    }
    let _ = writeln!(emitter.code, "  br label %b0_entry");

    // [E-Unwind], [R5]: a fault at the statement `fail_pc` of `fail_body`
    // ends every scope up to the boundary that takes it, each by the
    // formulas of that statement.
    let emit_unwind = |em: &mut IrEmitter<'_, '_>,
                       fail_body: BodyId,
                       fail_pc: usize,
                       msg_reg: &str,
                       carried: Carried| {
        let raw_target = compute_unwind_target(body, &roles, fail_body, fail_pc);
        let target = adjust_unwind_for_named_b1(unit, raw_target);
        let end = |em: &mut IrEmitter<'_, '_>, frames: &[(BodyId, usize)], kept: &[VarId]| {
            for &(fb, _) in frames {
                let excl: &[VarId] = if fb == 0 { kept } else { &[] };
                em.emit_scope_cleanup(body, &plan, fb, fail_body, fail_pc, excl, true);
                // The message of a contingency that the fault leaves ends
                // with its scope, unless the fault carries it on.
                if matches!(roles[fb], BodyRole::LexicalB2 { .. })
                    && carried != Carried::Lexical(fb)
                {
                    em.emit_drop_ptr(&format!("%lex_fault_{fb}"), &Type::String);
                }
            }
        };
        match target {
            UnwindTarget::LexicalCatch {
                b2,
                message_var,
                frames_to_unwind,
                ..
            } => {
                end(em, &frames_to_unwind, &[]);
                // [F5]: the contingency reads the names around the
                // boundary as this statement left them.
                if let Some(bit_id) = plan.fault_bit.get(&(fail_body, fail_pc)) {
                    let _ = writeln!(em.code, "  store i1 true, ptr %bit_{bit_id}");
                }
                let _ = writeln!(
                    em.code,
                    "  store %vn2.string {msg_reg}, ptr %lex_fault_{b2}"
                );
                if let Some(mvar) = message_var {
                    if plan.borrowed[mvar] {
                        let _ =
                            writeln!(em.code, "  store %vn2.string {msg_reg}, ptr %slot_{mvar}");
                    } else {
                        let copy = em.emit_string_copy(&format!("%lex_fault_{b2}"));
                        let _ = writeln!(em.code, "  store %vn2.string {copy}, ptr %slot_{mvar}");
                    }
                }
                let _ = writeln!(em.code, "  br label %b{b2}_entry");
            }
            UnwindTarget::NamedBoundaryB1Fault { frames_to_unwind } => {
                let UnitKind::NamedBoundaryB1 { id: bid, .. } = unit else {
                    unreachable!();
                };
                let bdef = &program.boundaries[bid];
                let retains = &bdef.retains;
                end(em, &frames_to_unwind, retains);
                let mut call_args = Vec::new();
                for &ridx in retains {
                    let r_ll = em.llvm_ty(&bdef.parameters[ridx].ty);
                    let rv = em.fresh_reg();
                    let _ = writeln!(em.code, "  {rv} = load {r_ll}, ptr %slot_{ridx}");
                    call_args.push(format!("{r_ll} {rv}"));
                }
                call_args.push(format!("%vn2.string {msg_reg}"));
                if bdef.may_fault {
                    call_args.push(format!("ptr {}", unit_out_fault.as_deref().unwrap()));
                }
                let ret_r = em.fresh_reg();
                let _ = writeln!(
                    em.code,
                    "  {ret_r} = call fastcc i32 @vn2_boundary_b2_{bid}({})",
                    call_args.join(", ")
                );
                let _ = writeln!(em.code, "  ret i32 {ret_r}");
            }
            UnwindTarget::RootFault { frames_to_unwind } => {
                end(em, &frames_to_unwind, &[]);
                if unit_message.is_some() && carried != Carried::Unit {
                    em.emit_drop_ptr("%unit_fault", &Type::String);
                }
                if let Some(ref fptr) = unit_out_fault {
                    let _ = writeln!(em.code, "  store %vn2.string {msg_reg}, ptr {fptr}");
                    let _ = writeln!(em.code, "  ret i32 -1");
                } else {
                    let _ = writeln!(em.code, "  unreachable");
                }
            }
        }
    };
    let emit_fault = |em: &mut IrEmitter<'_, '_>, fail_body: BodyId, fail_pc: usize, msg: &str| {
        emit_unwind(em, fail_body, fail_pc, msg, Carried::Nothing);
    };

    let stop_activation = |em: &mut IrEmitter<'_, '_>, from: BodyId, pc: usize| {
        for (scope, _) in ancestor_chain_to_root(&roles, from, pc) {
            em.emit_scope_cleanup(body, &plan, scope, from, pc, &[], true);
            // [E-Stop] ends the work's locals before the values in its care.
            // The contingency's slots follow the written capture list.
            if let BodyRole::LexicalB1 {
                contingency_vars, ..
            } = &roles[scope]
            {
                for &var in contingency_vars {
                    em.emit_release_ptr(&format!("%slot_{var}"), &body.vars[var].ty);
                }
            }
        }
    };

    // [E-Scope], [R4]: a terminator at the statement `pc` of `from` ends the
    // scopes from its own outward, through that of `through` or all of them,
    // each by the formulas of that statement. The names `kept` of the last
    // one stay.
    let end_scopes = |em: &mut IrEmitter<'_, '_>,
                      from: BodyId,
                      pc: usize,
                      through: Option<BodyId>,
                      kept: &[VarId]| {
        for (fb, _) in ancestor_chain_to_root(&roles, from, pc) {
            let last = through == Some(fb);
            let excl: &[VarId] = if last { kept } else { &[] };
            em.emit_scope_cleanup(body, &plan, fb, from, pc, excl, false);
            match &roles[fb] {
                // What a boundary has in its care ends with the scope of
                // its work ([E-Boundary]).
                BodyRole::LexicalB1 {
                    contingency_vars, ..
                } => {
                    for &cv in contingency_vars {
                        let cty = body.vars[cv].ty.clone();
                        em.emit_drop_ptr(&format!("%slot_{cv}"), &cty);
                    }
                }
                // The message of the fault ends with the contingency.
                BodyRole::LexicalB2 { .. } => {
                    em.emit_drop_ptr(&format!("%lex_fault_{fb}"), &Type::String);
                }
                BodyRole::Root | BodyRole::Loop { .. } => {}
            }
            if last {
                break;
            }
        }
    };

    // The operands of each `↑` computed at the entry of its loop's body
    // (`loop_invariant_operands`), by the body and position of the `↑` and
    // the position of the operand. Not in a unit with a frame of its own: it
    // returns at each await and comes back through a resume label within the
    // body, which the entry of the body does not dominate.
    let mut at_entry: HashMap<(BodyId, usize, usize), String> = HashMap::new();
    let hoists = emitter.resume_points.is_none();
    // Emit each body `0..body.bodies.len()`.
    for (b_id, b) in body.bodies.iter().enumerate() {
        let _ = writeln!(emitter.code, "b{b_id}_entry:");
        if b_id > 0 {
            // [R3]: Entering a loop / boundary body clears its own history bits.
            for &bit_id in &plan.own[b_id] {
                let _ = writeln!(emitter.code, "  store i1 false, ptr %bit_{bit_id}");
            }
        }
        if hoists {
            for (key, operand) in loop_invariant_operands(body, b_id) {
                let value = emitter.emit_expr(operand, &VarAccess::ControlSlots(body));
                at_entry.insert(key, value);
            }
        }
        if b.statements.is_empty() {
            let _ = writeln!(emitter.code, "  br label %b{b_id}_end");
        } else {
            let _ = writeln!(emitter.code, "  br label %b{b_id}_s0");
        }

        for (s_idx, stmt) in b.statements.iter().enumerate() {
            let next_lbl = plan.stmt_next[b_id][s_idx].clone();
            let skip_lbl = plan.skip_target[b_id][s_idx].clone();
            let eff_sel = &plan.stmt_sel[b_id][s_idx];

            let _ = writeln!(emitter.code, "b{b_id}_s{s_idx}:");

            // [R2]: a proof obligation has no runtime behavior.
            if matches!(stmt.command, Command::Oblige(_)) {
                let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                continue;
            }

            if !matches!(eff_sel, Selector::Top) {
                let sel_reg = emitter.emit_selector(eff_sel, &plan);
                let run_lbl = format!("b{b_id}_run{s_idx}");
                let _ = writeln!(
                    emitter.code,
                    "  br i1 {sel_reg}, label %{run_lbl}, label %{skip_lbl}"
                );
                let _ = writeln!(emitter.code, "{run_lbl}:");
            }

            match &stmt.command {
                Command::First {
                    site,
                    operands,
                    arms,
                } => first::emit(
                    &mut emitter,
                    body,
                    &first::Form {
                        site: *site,
                        operands,
                        arms,
                        next: &next_lbl,
                    },
                    &plan.bit,
                    &|em, message| emit_fault(em, b_id, s_idx, message),
                    &|em| stop_activation(em, b_id, s_idx),
                ),
                Command::Spawn {
                    control,
                    arguments,
                    set,
                } => {
                    // Only body zero runs at most once per owner invocation.
                    tasks::spawn(&mut emitter, body, *set, *control, arguments, b_id != 0);
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::Cancel { set } => {
                    tasks::cancel(&mut emitter, *set);
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::Bind { var, value } => {
                    let val = emitter.emit_expr(value, &VarAccess::ControlSlots(body));
                    let ll_ty = emitter.llvm_ty(&body.vars[*var].ty);
                    let _ = writeln!(emitter.code, "  store {ll_ty} {val}, ptr %slot_{var}");
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::Unpack { vars, value, .. } => {
                    let s_val = emitter.emit_expr(value, &VarAccess::ControlSlots(body));
                    let s_ll = emitter.llvm_ty(&value.ty());
                    for (fi, &var_id) in vars.iter().enumerate() {
                        let f_ll = emitter.llvm_ty(&body.vars[var_id].ty);
                        let fv = emitter.fresh_reg();
                        let _ =
                            writeln!(emitter.code, "  {fv} = extractvalue {s_ll} {s_val}, {fi}");
                        let _ = writeln!(emitter.code, "  store {f_ll} {fv}, ptr %slot_{var_id}");
                    }
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::Assign { var, value } => {
                    let val = emitter.emit_expr(value, &VarAccess::ControlSlots(body));
                    let vty = body.vars[*var].ty.clone();
                    if let Type::Ref(_, inner) = &vty {
                        let dst_ptr = emitter.fresh_reg();
                        let _ = writeln!(emitter.code, "  {dst_ptr} = load ptr, ptr %slot_{var}");
                        emitter.emit_drop_ptr(&dst_ptr, inner);
                        let ill = emitter.llvm_ty(inner);
                        let _ = writeln!(emitter.code, "  store {ill} {val}, ptr {dst_ptr}");
                    } else {
                        if needs_drop(program, &vty)
                            && let Some(sel) =
                                simplify_opt_selector(plan.avail_at[b_id][s_idx][*var].as_ref())
                        {
                            if matches!(sel, Selector::Top) {
                                emitter.emit_drop_ptr(&format!("%slot_{var}"), &vty);
                            } else {
                                let cond = emitter.emit_selector(&sel, &plan);
                                let d_lbl = emitter.fresh_label("asgn_d");
                                let a_lbl = emitter.fresh_label("asgn_a");
                                let _ = writeln!(
                                    emitter.code,
                                    "  br i1 {cond}, label %{d_lbl}, label %{a_lbl}"
                                );
                                let _ = writeln!(emitter.code, "{d_lbl}:");
                                emitter.emit_drop_ptr(&format!("%slot_{var}"), &vty);
                                let _ = writeln!(emitter.code, "  br label %{a_lbl}");
                                let _ = writeln!(emitter.code, "{a_lbl}:");
                            }
                        }
                        let ll = emitter.llvm_ty(&vty);
                        let _ = writeln!(emitter.code, "  store {ll} {val}, ptr %slot_{var}");
                    }
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::AssignPlace { target, value } => {
                    let val = emitter.emit_expr(value, &VarAccess::ControlSlots(body));
                    let dst_ptr = emitter.emit_place_ptr(target, &VarAccess::ControlSlots(body));
                    emitter.emit_drop_ptr(&dst_ptr, &target.ty);
                    let t_ll = emitter.llvm_ty(&target.ty);
                    let _ = writeln!(emitter.code, "  store {t_ll} {val}, ptr {dst_ptr}");
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::Oblige(_) => unreachable!("handled above"),
                Command::Test { site, condition } => {
                    let cond = emitter.emit_expr(condition, &VarAccess::ControlSlots(body));
                    if let Some(b_true) = plan.bit[*site][0] {
                        let _ = writeln!(emitter.code, "  store i1 {cond}, ptr %bit_{b_true}");
                    }
                    if let Some(b_false) = plan.bit[*site][1] {
                        let not_reg = emitter.fresh_reg();
                        let _ = writeln!(emitter.code, "  {not_reg} = xor i1 {cond}, true");
                        let _ = writeln!(emitter.code, "  store i1 {not_reg}, ptr %bit_{b_false}");
                    }
                    if let Some(targets) = &plan.branch_targets[b_id][s_idx] {
                        let _ = writeln!(
                            emitter.code,
                            "  br i1 {cond}, label %{}, label %{}",
                            targets[0], targets[1]
                        );
                    } else {
                        let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                    }
                }
                Command::Capture {
                    var,
                    outcome_id,
                    operation,
                    arguments,
                } => {
                    emit_operation_call(
                        &mut emitter,
                        program,
                        term_tys,
                        body,
                        b_id,
                        s_idx,
                        operation,
                        arguments,
                        None,
                        |em, tag_reg, out_slots, temp_drops| {
                            for td in temp_drops {
                                em.finish_read_operand(td);
                            }
                            let oid = *outcome_id;
                            if is_unit_outcome(program, oid) {
                                let _ = writeln!(em.code, "  store i32 {tag_reg}, ptr %slot_{var}");
                            } else {
                                let oc_ll = format!("%vn2.outcome.{oid}");
                                let _ = writeln!(
                                    em.code,
                                    "  store {oc_ll} zeroinitializer, ptr %slot_{var}"
                                );
                                let tp = em.fresh_reg();
                                let _ = writeln!(
                                    em.code,
                                    "  {tp} = getelementptr {oc_ll}, ptr %slot_{var}, i32 0, i32 0"
                                );
                                let _ = writeln!(em.code, "  store i32 {tag_reg}, ptr {tp}");
                                let alts = &program.outcomes[oid].alternatives;
                                let mut cases = String::new();
                                let done_lbl = em.fresh_label("cap_done");
                                for (k, a) in alts.iter().enumerate() {
                                    if a.fields.is_empty() {
                                        let _ = write!(cases, " i32 {k}, label %{done_lbl}");
                                    } else {
                                        let _ = write!(cases, " i32 {k}, label %{done_lbl}_a{k}");
                                    }
                                }
                                let _ = writeln!(
                                    em.code,
                                    "  switch i32 {tag_reg}, label %{done_lbl} [ {cases} ]"
                                );
                                for (k, a) in alts.iter().enumerate() {
                                    if a.fields.is_empty() {
                                        continue;
                                    }
                                    let _ = writeln!(em.code, "{done_lbl}_a{k}:");
                                    let sub_ll = format!("%vn2.outcome.{oid}.a{k}");
                                    let pp = em.fresh_reg();
                                    let _ = writeln!(
                                        em.code,
                                        "  {pp} = getelementptr {oc_ll}, ptr %slot_{var}, i32 0, i32 1"
                                    );
                                    for (fi, f) in a.fields.iter().enumerate() {
                                        let f_ll = em.llvm_ty(&f.ty);
                                        let gp = em.fresh_reg();
                                        let _ = writeln!(
                                            em.code,
                                            "  {gp} = getelementptr {sub_ll}, ptr {pp}, i32 0, i32 {fi}"
                                        );
                                        let loaded =
                                            load_result(em, operation, &f.ty, &out_slots[k][fi]);
                                        let _ =
                                            writeln!(em.code, "  store {f_ll} {loaded}, ptr {gp}");
                                    }
                                    let _ = writeln!(em.code, "  br label %{done_lbl}");
                                }
                                let _ = writeln!(em.code, "{done_lbl}:");
                            }
                            let _ = writeln!(em.code, "  br label %{next_lbl}");
                        },
                        &emit_fault,
                        &stop_activation,
                        unit_out_term.as_ref().map(|(t, _)| t.as_str()),
                    )?;
                }
                Command::Decide {
                    site,
                    operation: _,
                    op_kind,
                    arguments,
                    arms,
                } => {
                    // This is a layout choice for a miss which already leads directly to ⊥.
                    // Keep the normal result for all other dispositions and history writes.
                    let swap_miss = if matches!(
                        op_kind,
                        Operation::Builtin {
                            op: BuiltinOp::Swap | BuiltinOp::Slide,
                            ..
                        }
                    ) && let Some(next) = b.statements.get(s_idx + 1)
                        && matches!(next.command, Command::Impossible)
                        && plan.stmt_sel[b_id][s_idx + 1] == Selector::Top
                        && let Some(targets) = &plan.branch_targets[b_id][s_idx]
                        && let Some(pos) = arms
                            .iter()
                            .position(|a| a.alternative == 1 && a.vars.is_empty())
                        && plan.bit[*site][pos].is_none()
                        && targets[pos] == format!("b{b_id}_s{}", s_idx + 1)
                    {
                        Some(targets[pos].as_str())
                    } else {
                        None
                    };
                    emit_operation_call(
                        &mut emitter,
                        program,
                        term_tys,
                        body,
                        b_id,
                        s_idx,
                        op_kind,
                        arguments,
                        swap_miss,
                        |em, tag_reg, out_slots, temp_drops| {
                            for td in temp_drops {
                                em.finish_read_operand(td);
                            }
                            let unreach_lbl = em.fresh_label(&format!("b{b_id}_s{s_idx}_unreach"));
                            let mut arm_labels = Vec::new();
                            let mut switch_cases = Vec::new();
                            let contract = op_kind.contract(program);

                            for (pos, arm) in arms.iter().enumerate() {
                                let arm_lbl = em.fresh_label(&format!("b{b_id}_s{s_idx}_arm{pos}"));
                                switch_cases
                                    .push(format!("i32 {}, label %{arm_lbl}", arm.alternative));
                                arm_labels.push(arm_lbl);
                            }

                            if em.decided.values().any(|flag| flag.site == *site) {
                                let _ =
                                    writeln!(em.code, "  store i32 {tag_reg}, ptr %sitetag_{site}");
                                em.tags_stored.insert(*site);
                            }
                            let _ = writeln!(
                                em.code,
                                "  switch i32 {tag_reg}, label %{unreach_lbl} [ {} ]",
                                switch_cases.join(" ")
                            );
                            let _ = writeln!(em.code, "{unreach_lbl}:");
                            let _ = writeln!(em.code, "  unreachable");

                            for (pos, arm) in arms.iter().enumerate() {
                                let arm_lbl = &arm_labels[pos];
                                let _ = writeln!(em.code, "{arm_lbl}:");
                                if let Some(bit_id) = plan.bit[*site][pos] {
                                    let _ = writeln!(em.code, "  store i1 true, ptr %bit_{bit_id}");
                                }
                                let contract_alt = &contract[arm.alternative];
                                for (field_idx, &var_id) in arm.vars.iter().enumerate() {
                                    let field_ty = &contract_alt.fields[field_idx].ty;
                                    let ptr = &out_slots[arm.alternative][field_idx];
                                    let ll = em.llvm_ty(field_ty);
                                    let value = load_result(em, op_kind, field_ty, ptr);
                                    let _ = writeln!(
                                        em.code,
                                        "  store {ll} {value}, ptr %slot_{var_id}"
                                    );
                                }
                                let arm_next = plan.branch_targets[b_id][s_idx]
                                    .as_ref()
                                    .map(|ts| ts[pos].as_str())
                                    .unwrap_or(next_lbl.as_str());
                                let _ = writeln!(em.code, "  br label %{arm_next}");
                            }
                        },
                        &emit_fault,
                        &stop_activation,
                        unit_out_term.as_ref().map(|(t, _)| t.as_str()),
                    )?;
                }
                Command::Loop {
                    body: inner,
                    initial,
                    ..
                } => {
                    let head = body.bodies[*inner].head.as_ref().expect("a loop head");
                    let init_vals =
                        emitter.emit_exprs_ordered(initial, &VarAccess::ControlSlots(body));
                    for (&param_var, val) in head.parameters.iter().zip(init_vals) {
                        let pty = body.vars[param_var].ty.clone();
                        let ll_ty = emitter.llvm_ty(&pty);
                        let _ =
                            writeln!(emitter.code, "  store {ll_ty} {val}, ptr %slot_{param_var}");
                    }
                    let _ = writeln!(emitter.code, "  br label %b{inner}_entry");
                }
                Command::Boundary {
                    body: inner_b1,
                    captures,
                    contingency_vars,
                    ..
                } => {
                    for (&cap_var, &c_var) in captures.iter().zip(contingency_vars) {
                        let ll = emitter.llvm_ty(&body.vars[cap_var].ty);
                        let cv = emitter.fresh_reg();
                        let _ = writeln!(emitter.code, "  {cv} = load {ll}, ptr %slot_{cap_var}");
                        let _ = writeln!(emitter.code, "  store {ll} {cv}, ptr %slot_{c_var}");
                    }
                    let _ = writeln!(emitter.code, "  br label %b{inner_b1}_entry");
                }
                Command::Supervise {
                    boundary: bid,
                    arguments,
                } => {
                    let bdef = &program.boundaries[*bid];
                    let mut call_args = Vec::new();
                    let mut temp_drops = Vec::new();
                    for (arg, param) in arguments.iter().zip(&bdef.parameters) {
                        if matches!(param.ty, Type::Ref(_, _)) {
                            let op = emitter.emit_read_operand(arg, &VarAccess::ControlSlots(body));
                            let ptr = emitter.read_operand_ptr(&op).to_string();
                            let borrow = emitter.borrow_at(&ptr, &param.ty);
                            let ll = emitter.llvm_ty(&param.ty);
                            call_args.push(format!("{ll} {borrow}"));
                            temp_drops.push(op);
                        } else {
                            let v = emitter.emit_expr(arg, &VarAccess::ControlSlots(body));
                            let ll = emitter.llvm_ty(&param.ty);
                            call_args.push(format!("{ll} {v}"));
                        }
                    }
                    let fslot = if bdef.may_fault {
                        let p = emitter.alloc_temp("%vn2.string");
                        call_args.push(format!("ptr {p}"));
                        Some(p)
                    } else {
                        None
                    };
                    emitter.check_stack(cycles::Unit::Boundary(*bid));
                    let tag_reg = emitter.fresh_reg();
                    if bdef.is_async {
                        let stop = |em: &mut IrEmitter<'_, '_>| stop_activation(em, b_id, s_idx);
                        let deliver = |em: &mut IrEmitter<'_, '_>, message: &str| {
                            emit_fault(em, b_id, s_idx, message)
                        };
                        let scheduler = if emitter.resume_points.is_some() {
                            let name = format!("boundary_{bid}");
                            let frame = emitter.alloc_temp(&format!("%vn2.await.{name}"));
                            for (i, arg) in call_args.iter().enumerate() {
                                let slot = emitter.fresh_reg();
                                let _ = writeln!(
                                    emitter.code,
                                    "  {slot} = getelementptr %vn2.await.{name}, ptr {frame}, i32 0, i32 {i}\n  store {arg}, ptr {slot}"
                                );
                            }
                            let activation = tasks::start_activation(&mut emitter, &name);
                            let points = emitter.resume_points.as_mut().unwrap();
                            let pc = points.len() + 1;
                            let label = format!("supervise_resume_{pc}");
                            points.push(label.clone());
                            // Enter on this turn. Only an await in the work can make
                            // the member ready or park it, and only that returns -3.
                            let _ = writeln!(
                                emitter.code,
                                "  store i32 {pc}, ptr %member_state\n  br label %{label}\n{label}:"
                            );
                            tasks::resume_activation(
                                &mut emitter,
                                &name,
                                &frame,
                                &activation,
                                &tag_reg,
                                &stop,
                            );
                            "%task_scheduler"
                        } else {
                            let scheduler = tasks::owner_scheduler(body);
                            call_args.push(format!("ptr {scheduler}"));
                            let _ = writeln!(
                                emitter.code,
                                "  {tag_reg} = call fastcc i32 @vn2_boundary_{bid}({})",
                                call_args.join(", ")
                            );
                            scheduler
                        };
                        if emitter.member_faults {
                            tasks::member_fault(
                                &mut emitter,
                                body,
                                scheduler,
                                Some(&tag_reg),
                                &|_| {},
                                &deliver,
                                &stop,
                            );
                        }
                    } else {
                        let _ = writeln!(
                            emitter.code,
                            "  {tag_reg} = call fastcc i32 @vn2_boundary_{bid}({})",
                            call_args.join(", ")
                        );
                    }
                    for td in temp_drops.into_iter().rev() {
                        emitter.finish_read_operand(td);
                    }
                    if let Some(fp) = fslot {
                        let is_f = emitter.fresh_reg();
                        let ok_lbl = emitter.fresh_label("sup_ok");
                        let f_lbl = emitter.fresh_label("sup_fault");
                        let _ = writeln!(emitter.code, "  {is_f} = icmp eq i32 {tag_reg}, -1");
                        let _ = writeln!(
                            emitter.code,
                            "  br i1 {is_f}, label %{f_lbl}, label %{ok_lbl}"
                        );
                        let _ = writeln!(emitter.code, "{f_lbl}:");
                        let fmsg = emitter.fresh_reg();
                        let _ = writeln!(emitter.code, "  {fmsg} = load %vn2.string, ptr {fp}");
                        emit_fault(&mut emitter, b_id, s_idx, &fmsg);
                        let _ = writeln!(emitter.code, "{ok_lbl}:");
                    }
                    let _ = writeln!(emitter.code, "  br label %{next_lbl}");
                }
                Command::Again {
                    body: target,
                    arguments,
                } => {
                    let head = body.bodies[*target].head.as_ref().expect("a loop head");
                    let ahead: Vec<Option<String>> = (0..arguments.len())
                        .map(|position| at_entry.get(&(b_id, s_idx, position)).cloned())
                        .collect();
                    let rest: Vec<Expr> = arguments
                        .iter()
                        .zip(&ahead)
                        .filter(|(_, value)| value.is_none())
                        .map(|(operand, _)| operand.clone())
                        .collect();
                    let mut rest = emitter
                        .emit_exprs_ordered(&rest, &VarAccess::ControlSlots(body))
                        .into_iter();
                    let arg_vals: Vec<String> = ahead
                        .into_iter()
                        .map(|value| value.unwrap_or_else(|| rest.next().expect("an operand")))
                        .collect();
                    end_scopes(&mut emitter, b_id, s_idx, Some(*target), &[]);
                    for (&param_var, val) in head.parameters.iter().zip(arg_vals) {
                        let ll_ty = emitter.llvm_ty(&body.vars[param_var].ty);
                        let _ =
                            writeln!(emitter.code, "  store {ll_ty} {val}, ptr %slot_{param_var}");
                    }
                    let _ = writeln!(emitter.code, "  br label %b{target}_entry");
                }
                Command::Leave {
                    alternative,
                    payload,
                } => {
                    let pay_vals =
                        emitter.emit_exprs_ordered(payload, &VarAccess::ControlSlots(body));
                    // The scopes end from this one through that of the loop.
                    let loop_body = ancestor_chain_to_root(&roles, b_id, s_idx)
                        .into_iter()
                        .map(|(fb, _)| fb)
                        .find(|fb| matches!(roles[*fb], BodyRole::Loop { .. }))
                        .expect("loop parent for leave");
                    end_scopes(&mut emitter, b_id, s_idx, Some(loop_body), &[]);
                    let BodyRole::Loop {
                        parent_body,
                        stmt_idx: loop_stmt_idx,
                        site: loop_site,
                        arms: loop_arms,
                    } = roles[loop_body].clone()
                    else {
                        unreachable!("a loop body");
                    };
                    // [O6](b): which `□` ended the loop, where a formula asks.
                    if let Some(bit_id) = plan.leave_bit.get(&(b_id, s_idx)) {
                        let _ = writeln!(emitter.code, "  store i1 true, ptr %bit_{bit_id}");
                    }
                    if let Some(bit_id) = plan.bit[loop_site][*alternative] {
                        let _ = writeln!(emitter.code, "  store i1 true, ptr %bit_{bit_id}");
                    }
                    for (&var_id, val) in loop_arms[*alternative].iter().zip(pay_vals) {
                        let ll_ty = emitter.llvm_ty(&body.vars[var_id].ty);
                        let _ = writeln!(emitter.code, "  store {ll_ty} {val}, ptr %slot_{var_id}");
                    }
                    let resume_lbl = &plan.stmt_next[parent_body][loop_stmt_idx];
                    let _ = writeln!(emitter.code, "  br label %{resume_lbl}");
                }
                Command::Exit {
                    alternative,
                    payload,
                } => {
                    let UnitKind::Control { id: cid, .. } = unit else {
                        unreachable!("boundary cannot exit as control");
                    };
                    let pay_vals =
                        emitter.emit_exprs_ordered(payload, &VarAccess::ControlSlots(body));
                    end_scopes(&mut emitter, b_id, s_idx, None, &[]);
                    let contract_alt = &program.controls[cid].contract[*alternative];
                    for (field_idx, (field, val)) in
                        contract_alt.fields.iter().zip(pay_vals).enumerate()
                    {
                        let ll_ty = emitter.llvm_ty(&field.ty);
                        let _ = writeln!(
                            emitter.code,
                            "  store {ll_ty} {val}, ptr %out_{alternative}_{field_idx}"
                        );
                    }
                    let _ = writeln!(emitter.code, "  ret i32 {alternative}");
                }
                Command::Fault { message, .. } => {
                    let msg_val = emitter.emit_expr(message, &VarAccess::ControlSlots(body));
                    emit_fault(&mut emitter, b_id, s_idx, &msg_val);
                }
                Command::Escalate => {
                    // The original fault goes on with its message, which
                    // the contingency has held since it was entered.
                    let mut cur = b_id;
                    while !matches!(roles[cur], BodyRole::LexicalB2 { .. } | BodyRole::Root) {
                        cur = match &roles[cur] {
                            BodyRole::Loop { parent_body, .. }
                            | BodyRole::LexicalB1 { parent_body, .. } => *parent_body,
                            _ => 0,
                        };
                    }
                    let (held, carried) = if matches!(roles[cur], BodyRole::LexicalB2 { .. }) {
                        (format!("%lex_fault_{cur}"), Carried::Lexical(cur))
                    } else {
                        assert!(unit_message.is_some(), "`escalate` outside a contingency");
                        ("%unit_fault".to_string(), Carried::Unit)
                    };
                    let msg_val = emitter.fresh_reg();
                    let _ = writeln!(emitter.code, "  {msg_val} = load %vn2.string, ptr {held}");
                    emit_unwind(&mut emitter, b_id, s_idx, &msg_val, carried);
                }
                Command::Terminate(opt_expr) => {
                    end_scopes(&mut emitter, b_id, s_idx, None, &[]);
                    if let Some(status) = opt_expr {
                        // [E-Contingency]: the execution ends with a status.
                        let val = status.to_string();
                        if let Some((ref tptr, ref tty)) = unit_out_term {
                            let t_ll = emitter.llvm_ty(tty);
                            let _ = writeln!(emitter.code, "  store {t_ll} {val}, ptr {tptr}");
                        }
                        let _ = writeln!(emitter.code, "  ret i32 -2");
                    } else {
                        // [E-Supervise]: a body of a named boundary ends.
                        if unit_message.is_some() {
                            emitter.emit_drop_ptr("%unit_fault", &Type::String);
                        }
                        let _ = writeln!(emitter.code, "  ret i32 0");
                    }
                }
                Command::Recover { body: target_loop } => {
                    // [E-Contingency]: the loop starts again with its own
                    // parameters, which stay in their slots. Everything
                    // else of the scopes up to the loop ends.
                    let parameters: Vec<VarId> = body.bodies[*target_loop]
                        .head
                        .as_ref()
                        .map(|head| head.parameters.clone())
                        .unwrap_or_default();
                    end_scopes(&mut emitter, b_id, s_idx, Some(*target_loop), &parameters);
                    let _ = writeln!(emitter.code, "  br label %b{target_loop}_entry");
                }
                Command::Impossible => {
                    // [R2]: `⊥` has no behavior and emits `unreachable`.
                    let _ = writeln!(emitter.code, "  unreachable");
                }
            }
        }

        // End of body `b{b_id}_end:`:
        // For a lexical boundary body (`LexicalB1`), falling off the end completes cleanly!
        let _ = writeln!(emitter.code, "b{b_id}_end:");
        if let BodyRole::LexicalB1 {
            parent_body,
            stmt_idx,
            site,
            contingency_vars,
            ..
        } = &roles[b_id]
        {
            // Drop B1's remaining Drop locals at end of B1 using the post-end snapshot.
            emitter.emit_scope_cleanup(body, &plan, b_id, b_id, b.statements.len(), &[], false);
            // Drop captured values prepared for B2 since no fault occurred.
            for &cv in contingency_vars {
                let cty = body.vars[cv].ty.clone();
                emitter.emit_drop_ptr(&format!("%slot_{cv}"), &cty);
            }
            if let Some(bit_id) = plan.bit[*site][0] {
                let _ = writeln!(emitter.code, "  store i1 true, ptr %bit_{bit_id}");
            }
            let resume_lbl = &plan.stmt_next[*parent_body][*stmt_idx];
            let _ = writeln!(emitter.code, "  br label %{resume_lbl}");
        } else {
            // [K7], [R2]: Reaching the end of any control/loop/contingency body is impossible.
            let _ = writeln!(emitter.code, "  unreachable");
        }
    }

    if let (
        UnitKind::Control {
            id,
            frame: Some(frame),
        },
        Some(points),
    ) = (unit, &emitter.resume_points)
    {
        match frame {
            tasks::Frame::Member => {
                tasks::emit_member_entry(out, emitter.reg, id, &emitter.slots, points);
            }
            tasks::Frame::Nested => {
                let fields =
                    await_fields(program, id, term_tys[id].is_some(), emitter.reg.usize_bits);
                tasks::emit_nested_entry(out, id, &fields, &emitter.slots, points);
            }
        }
    } else if let (UnitKind::NamedBoundaryB1 { id, nested: true }, Some(points)) =
        (unit, &emitter.resume_points)
    {
        let name = format!("boundary_{id}");
        let mut fields: Vec<_> = params_sig
            .iter()
            .map(|(n, t)| (emitter.llvm_ty(t), n.clone()))
            .collect();
        if let Some(ptr) = unit_out_fault {
            fields.push(("ptr".into(), ptr));
        }
        tasks::emit_nested_entry(out, name.as_str(), &fields, &emitter.slots, points);
    } else {
        let _ = writeln!(out, "entry:");
        emitter.emit_stack_slots(out);
    }
    out.push_str(&emitter.code);
    let _ = writeln!(out, "}}\n");
    Ok(())
}

fn uses_host_abi(program: &Program, op: &Operation) -> bool {
    matches!(op, Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) if program.controls[*id].body.is_none())
}

/// Releases the payload of the alternative that `tag` names, from the
/// result slots of the call: its last field first, as [E-Unwind] releases
/// the names that the text bound last.
fn release_alternative_fields(
    em: &mut IrEmitter<'_, '_>,
    tag: &str,
    contract: &[crate::typed::Alternative],
    slots: &[Vec<String>],
) {
    let program = em.program;
    let owned: Vec<usize> = contract
        .iter()
        .enumerate()
        .filter(|(_, alt)| {
            alt.fields
                .iter()
                .any(|f| needs_runtime_cleanup(program, &f.ty))
        })
        .map(|(k, _)| k)
        .collect();
    if owned.is_empty() {
        return;
    }
    let done = em.fresh_label("payload_released");
    let labels: Vec<String> = owned
        .iter()
        .map(|_| em.fresh_label("release_payload"))
        .collect();
    let mut cases = String::new();
    for (k, label) in owned.iter().zip(&labels) {
        let _ = write!(cases, " i32 {k}, label %{label}");
    }
    let _ = writeln!(em.code, "  switch i32 {tag}, label %{done} [{cases} ]");
    for (&k, label) in owned.iter().zip(&labels) {
        let _ = writeln!(em.code, "{label}:");
        for (field, slot) in contract[k].fields.iter().zip(&slots[k]).rev() {
            em.emit_release_ptr(slot, &field.ty);
        }
        let _ = writeln!(em.code, "  br label %{done}");
    }
    let _ = writeln!(em.code, "{done}:");
}

fn load_result(em: &mut IrEmitter<'_, '_>, op: &Operation, ty: &Type, ptr: &str) -> String {
    let value = em.fresh_reg();
    if *ty == Type::Bool && uses_host_abi(em.program, op) {
        let byte = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {byte} = load i8, ptr {ptr}\n  {value} = icmp ne i8 {byte}, 0"
        );
    } else {
        let ll = em.llvm_ty(ty);
        let _ = writeln!(em.code, "  {value} = load {ll}, ptr {ptr}");
    }
    value
}

/// The operands of a call of `cid` with `arguments`, as the call is given
/// them: evaluated in the order of [E-Operands], and passed as its
/// parameters' types and, for a control of the host, the C interface ask.
/// With them, the temporaries that the call reads (destroyed after it) and
/// the views that a host may change, which are written back after it.
fn emit_call_arguments(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    cid: ControlId,
    arguments: &[Expr],
) -> (Vec<String>, Vec<ReadOperand>, text_view_abi::HostInputs) {
    let program = em.program;
    let callee = &program.controls[cid];
    let is_extern = callee.body.is_none();
    let mut results: Vec<Option<String>> = vec![None; arguments.len()];
    let mut temp_drops = Vec::new();
    let is_lending = |i: usize, e: &Expr| -> bool {
        e.lends()
            || callee
                .parameters
                .get(i)
                .is_some_and(|p| matches!(p.ty, Type::Ref(_, _)))
    };
    // [E-Operands]: non-lending operands first, then lending operands.
    for (i, arg) in arguments.iter().enumerate() {
        if !is_lending(i, arg) {
            results[i] = Some(em.emit_expr(arg, &VarAccess::ControlSlots(body)));
        }
    }
    for (i, arg) in arguments.iter().enumerate() {
        if is_lending(i, arg) {
            if callee
                .parameters
                .get(i)
                .is_some_and(|p| matches!(p.ty, Type::Ref(_, _)))
            {
                let op = em.emit_read_operand(arg, &VarAccess::ControlSlots(body));
                let ptr = em.read_operand_ptr(&op).to_string();
                results[i] = Some(ptr);
                temp_drops.push(op);
            } else {
                results[i] = Some(em.emit_expr(arg, &VarAccess::ControlSlots(body)));
            }
        }
    }

    let mut call_args = Vec::new();
    let mut host_views = text_view_abi::HostInputs::default();
    for (i, param) in callee.parameters.iter().enumerate() {
        let raw = results[i].take().unwrap();
        if is_slice(&param.ty) {
            // A slice is its data and its length, which a host is
            // given at an address, as any aggregate (review RB23).
            let slice = em.borrow_at(&raw, &param.ty);
            if is_extern && is_text_span(&param.ty) {
                let header = em.host_text_header(&slice);
                call_args.push(format!("ptr {header}"));
            } else if is_extern {
                let tmp = em.alloc_temp("%vn2.slice");
                let _ = writeln!(em.code, "  store %vn2.slice {slice}, ptr {tmp}");
                call_args.push(format!("ptr {tmp}"));
            } else {
                call_args.push(format!("%vn2.slice {slice}"));
            }
        } else if is_extern
            && let Some(sid) = text_view_abi::changed_view(program, param.ty.deref_type())
        {
            let exclusive = matches!(param.ty, Type::Ref(BorrowMode::Exclusive, _));
            call_args.push(host_views.argument(em, sid, &raw, exclusive));
        } else if matches!(param.ty, Type::Ref(_, _)) {
            // A borrow is the place itself, a `bool` among the
            // rest: a byte that holds 0 or 1. A host writes behind
            // it, and what it lends from it is that place ([E-Extern]).
            call_args.push(format!("ptr {raw}"));
        } else if is_extern && param.ty == Type::Bool {
            let ext = em.fresh_reg();
            let _ = writeln!(em.code, "  {ext} = zext i1 {raw} to i8");
            call_args.push(format!("i8 {ext}"));
        } else {
            let ll = em.llvm_ty(&param.ty);
            if is_extern && !is_c_scalar_by_val(program, &param.ty) {
                let tmp = em.alloc_temp(&ll);
                let _ = writeln!(em.code, "  store {ll} {raw}, ptr {tmp}");
                call_args.push(format!("ptr {tmp}"));
            } else {
                call_args.push(format!("{ll} {raw}"));
            }
        }
    }
    (call_args, temp_drops, host_views)
}

#[allow(clippy::too_many_arguments)]
fn emit_operation_call(
    em: &mut IrEmitter<'_, '_>,
    program: &Program,
    term_tys: &[Option<Type>],
    body: &ControlBody,
    b_id: BodyId,
    s_idx: usize,
    op_kind: &Operation,
    arguments: &[Expr],
    swap_miss: Option<&str>,
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
    emit_unwind: &impl Fn(&mut IrEmitter<'_, '_>, BodyId, usize, &str),
    stop_activation: &impl Fn(&mut IrEmitter<'_, '_>, BodyId, usize),
    caller_out_term: Option<&str>,
) -> Result<(), String> {
    if let Operation::AwaitNext(set, id) = op_kind {
        let (tag, slots) = tasks::next(
            em,
            *set,
            *id,
            |em| {
                if em.member_faults {
                    tasks::member_fault(
                        em,
                        body,
                        "%task_scheduler",
                        None,
                        &|_| {},
                        &|em, message| emit_unwind(em, b_id, s_idx, message),
                        &|em| stop_activation(em, b_id, s_idx),
                    );
                }
            },
            &|em| stop_activation(em, b_id, s_idx),
        );
        on_done(em, &tag, &slots, Vec::new());
        return Ok(());
    }
    let contract = op_kind.contract(program);
    let mut out_slots: Vec<Vec<String>> = Vec::new();
    let is_extern_ctrl = uses_host_abi(program, op_kind);

    for alt in &contract {
        let mut alt_slots = Vec::new();
        for f in &alt.fields {
            let slot_ty = if is_extern_ctrl && f.ty == Type::Bool {
                "i8".to_string()
            } else {
                em.llvm_ty(&f.ty)
            };
            alt_slots.push(em.alloc_temp(&slot_ty));
        }
        out_slots.push(alt_slots);
    }

    match op_kind {
        Operation::Parameter { .. } => closed_away(),
        // The promise, by the type that its contract has for what is
        // promised (`codegen/links.rs`).
        Operation::Builtin {
            op: BuiltinOp::Promise,
            ..
        } => {
            let Type::Promise(promised) = &contract[0].fields[0].ty else {
                unreachable!("`promise` makes a promise ([C1])");
            };
            links::promise(em, promised, &out_slots);
            on_done(em, "0", &out_slots, Vec::new());
        }
        Operation::Builtin {
            op: BuiltinOp::Give,
            ..
        } => {
            let promised = &contract[1].fields[0].ty;
            let tag = links::give(em, body, arguments, promised, &out_slots);
            on_done(em, &tag, &out_slots, Vec::new());
        }
        Operation::Builtin {
            op: BuiltinOp::Abandon,
            ..
        } => {
            links::abandon(em, body, arguments);
            on_done(em, "0", &out_slots, Vec::new());
        }
        Operation::AwaitTake { .. } => {
            let promised = &contract[0].fields[0].ty;
            let tag = links::take(
                em,
                body,
                arguments,
                promised,
                &out_slots,
                &|em| stop_activation(em, b_id, s_idx),
                &|em, scheduler| {
                    if em.member_faults {
                        tasks::member_fault(
                            em,
                            body,
                            scheduler,
                            None,
                            &|_| {},
                            &|em, message| emit_unwind(em, b_id, s_idx, message),
                            &|em| stop_activation(em, b_id, s_idx),
                        );
                    }
                },
            );
            on_done(em, &tag, &out_slots, Vec::new());
        }
        Operation::AwaitNext(_, _) => unreachable!("handled before allocating output slots"),
        Operation::Control(cid) | Operation::RunControl(cid) | Operation::AwaitControl(cid) => {
            let callee = &program.controls[*cid];
            let is_extern = callee.body.is_none();
            let (mut call_args, mut temp_drops, host_views) =
                emit_call_arguments(em, body, *cid, arguments);
            for alt_slots in &out_slots {
                for slot in alt_slots {
                    call_args.push(format!("ptr {slot}"));
                }
            }
            let fslot = if callee.faults {
                let p = em.alloc_temp("%vn2.string");
                call_args.push(format!("ptr {p}"));
                Some(p)
            } else {
                None
            };
            let tslot = if !is_extern && term_tys[*cid].is_some() {
                if let Some(ct) = caller_out_term {
                    call_args.push(format!("ptr {ct}"));
                    Some(ct.to_string())
                } else {
                    let t_ll = em.llvm_ty(term_tys[*cid].as_ref().unwrap());
                    let p = em.alloc_temp(&t_ll);
                    call_args.push(format!("ptr {p}"));
                    Some(p)
                }
            } else {
                None
            };

            if !is_extern {
                em.check_stack(cycles::Unit::Control(*cid));
                em.reg.request_frame(&mut em.code, &callee.name);
            }
            let tag_reg = em.fresh_reg();
            let awaits = matches!(op_kind, Operation::AwaitControl(_));
            let caller_flag =
                if em.reg.has_root_cancel && matches!(op_kind, Operation::RunControl(_)) {
                    let flag = em.fresh_reg();
                    let _ = writeln!(em.code, "  {flag} = load i1, ptr @vn2_root_cancelled");
                    Some(flag)
                } else {
                    None
                };
            let stop_call = |em: &mut IrEmitter<'_, '_>| {
                host_views.finish(em, callee, None, &out_slots);
                for op in &temp_drops {
                    if let ReadOperand::OwnedTemp { owner, ty, .. } = op {
                        em.emit_drop_ptr(owner, ty);
                    }
                }
                stop_activation(em, b_id, s_idx);
            };
            // [E-MemberFault]: the await completes with no alternative, and
            // the owner goes on in mode `fault`, as when a callee faults.
            let deliver = |em: &mut IrEmitter<'_, '_>, message: &str| {
                host_views.finish(em, callee, None, &out_slots);
                for op in temp_drops.iter().rev() {
                    if let ReadOperand::OwnedTemp { owner, ty, .. } = op {
                        em.emit_drop_ptr(owner, ty);
                    }
                }
                emit_unwind(em, b_id, s_idx, message);
            };
            let member_fault =
                |em: &mut IrEmitter<'_, '_>,
                 scheduler: &str,
                 stopped: Option<&str>,
                 release: &dyn Fn(&mut IrEmitter<'_, '_>)| {
                    if em.member_faults {
                        tasks::member_fault(
                            em, body, scheduler, stopped, release, &deliver, &stop_call,
                        );
                    }
                };
            // A result that the host has given and the owner has not yet
            // bound, where the fault arrives while the owner is ready.
            let release_payload = |em: &mut IrEmitter<'_, '_>| {
                // A committed host fault also has an owner. If this task is
                // stopped before its turn, nobody will take the message.
                if let Some(ptr) = &fslot {
                    let fault = em.fresh_reg();
                    let discard = em.fresh_label("discard_host_fault");
                    let done = em.fresh_label("host_result");
                    let _ = writeln!(
                        em.code,
                        "  {fault} = icmp eq i32 {tag_reg}, -1\n  br i1 {fault}, label %{discard}, label %{done}\n{discard}:"
                    );
                    em.emit_drop_ptr(ptr, &Type::String);
                    let _ = writeln!(em.code, "  br label %{done}\n{done}:");
                }
                release_alternative_fields(em, &tag_reg, &contract, &out_slots);
            };
            if is_extern && (awaits || matches!(op_kind, Operation::RunControl(_))) {
                host_wait::emit_request(
                    em,
                    body,
                    *cid,
                    &call_args,
                    &tag_reg,
                    awaits,
                    stop_call,
                    &|em, scheduler, release| member_fault(em, scheduler, None, release),
                    &release_payload,
                );
            } else if awaits {
                // [E-Await] Bind the inputs and the caller's result slots before
                // the turn ends. The frame lives until the continuation returns.
                let ty = format!("%vn2.await.{cid}");
                let frame = em.alloc_temp(&ty);
                for (index, arg) in call_args.iter().enumerate() {
                    let slot = em.fresh_reg();
                    let _ = writeln!(
                        em.code,
                        "  {slot} = getelementptr {ty}, ptr {frame}, i32 0, i32 {index}"
                    );
                    let _ = writeln!(em.code, "  store {arg}, ptr {slot}");
                }
                if em.resume_points.is_some() {
                    tasks::await_in_member(
                        em,
                        *cid,
                        &frame,
                        &tag_reg,
                        &stop_call,
                        &|em, stopped, release| {
                            member_fault(em, "%task_scheduler", stopped, release)
                        },
                    );
                } else {
                    let scheduler = tasks::choose_owner(em, body);
                    // Before its first turn the callee owns its bound inputs.
                    member_fault(em, scheduler, None, &|em| {
                        tasks::release_bound_inputs(em, *cid, &frame);
                    });
                    let _ = writeln!(
                        em.code,
                        "  {tag_reg} = call fastcc i32 @vn2_resume_{cid}(ptr {frame}, ptr {scheduler})"
                    );
                    // A callee above the owner has stopped itself.
                    member_fault(em, scheduler, Some(&tag_reg), &|_| {});
                }
            } else if is_extern {
                for (arg, param) in call_args.iter_mut().zip(&callee.parameters) {
                    let wish = widened_for_c(&param.ty);
                    if let Some((ll, value)) = arg.split_once(' ').filter(|_| !wish.is_empty()) {
                        *arg = format!("{ll}{wish} {value}");
                    }
                }
                let _ = writeln!(
                    em.code,
                    "  {tag_reg} = call i32 @vn2_ext_{}({})",
                    symbol_name(&callee.name),
                    call_args.join(", ")
                );
            } else {
                if matches!(op_kind, Operation::RunControl(_)) {
                    call_args.push("ptr null".into());
                }
                call_args.extend(em.limit_argument(*cid));
                let _ = writeln!(
                    em.code,
                    "  {tag_reg} = call fastcc i32 @vn2_ctrl_{cid}({})",
                    call_args.join(", ")
                );
            }

            host_views.finish(em, callee, Some(&tag_reg), &out_slots);
            if let Some(flag) = caller_flag {
                let _ = writeln!(em.code, "  store i1 {flag}, ptr @vn2_root_cancelled");
            }

            if fslot.is_some() || tslot.is_some() {
                for td in temp_drops.iter().rev() {
                    if let ReadOperand::OwnedTemp { owner, ty, .. } = td {
                        em.emit_drop_ptr(owner, ty);
                    }
                }
                temp_drops.clear();
            }

            if let Some(fp) = fslot {
                let is_f = em.fresh_reg();
                let f_lbl = em.fresh_label("op_fault");
                let ok_lbl = em.fresh_label("op_no_fault");
                let _ = writeln!(em.code, "  {is_f} = icmp eq i32 {tag_reg}, -1");
                let _ = writeln!(em.code, "  br i1 {is_f}, label %{f_lbl}, label %{ok_lbl}");
                let _ = writeln!(em.code, "{f_lbl}:");
                let fmsg = em.fresh_reg();
                let _ = writeln!(em.code, "  {fmsg} = load %vn2.string, ptr {fp}");
                emit_unwind(em, b_id, s_idx, &fmsg);
                let _ = writeln!(em.code, "{ok_lbl}:");
            }
            if tslot.is_some() {
                let is_t = em.fresh_reg();
                let t_lbl = em.fresh_label("op_term");
                let ok_lbl = em.fresh_label("op_no_term");
                let _ = writeln!(em.code, "  {is_t} = icmp eq i32 {tag_reg}, -2");
                let _ = writeln!(em.code, "  br i1 {is_t}, label %{t_lbl}, label %{ok_lbl}");
                let _ = writeln!(em.code, "{t_lbl}:");
                let _ = writeln!(em.code, "  ret i32 -2");
                let _ = writeln!(em.code, "{ok_lbl}:");
            }
            on_done(em, &tag_reg, &out_slots, temp_drops);
        }
        Operation::Builtin { op, .. } => {
            emit_builtin_call(em, body, *op, arguments, &out_slots, swap_miss, on_done);
        }
        Operation::Outcome(oid) => {
            let oc_val = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
            let oc_val = em.out_of_boxes(oc_val, &arguments[0].ty());
            if is_unit_outcome(program, *oid) {
                on_done(em, &oc_val, &out_slots, Vec::new());
            } else {
                let oc_ll = format!("%vn2.outcome.{oid}");
                let tmp = em.alloc_temp(&oc_ll);
                let _ = writeln!(em.code, "  store {oc_ll} {oc_val}, ptr {tmp}");
                let tp = em.fresh_reg();
                let _ = writeln!(
                    em.code,
                    "  {tp} = getelementptr {oc_ll}, ptr {tmp}, i32 0, i32 0"
                );
                let tag_reg = em.fresh_reg();
                let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tp}");
                let done_lbl = em.fresh_label("oc_done");
                let mut cases = String::new();
                for (k, alt) in program.outcomes[*oid].alternatives.iter().enumerate() {
                    if alt.fields.is_empty() {
                        let _ = write!(cases, " i32 {k}, label %{done_lbl}");
                    } else {
                        let _ = write!(cases, " i32 {k}, label %{done_lbl}_a{k}");
                    }
                }
                let _ = writeln!(
                    em.code,
                    "  switch i32 {tag_reg}, label %{done_lbl} [ {cases} ]"
                );
                for (k, alt) in program.outcomes[*oid].alternatives.iter().enumerate() {
                    if alt.fields.is_empty() {
                        continue;
                    }
                    let _ = writeln!(em.code, "{done_lbl}_a{k}:");
                    let sub_ll = format!("%vn2.outcome.{oid}.a{k}");
                    let pp = em.fresh_reg();
                    let _ = writeln!(
                        em.code,
                        "  {pp} = getelementptr {oc_ll}, ptr {tmp}, i32 0, i32 1"
                    );
                    for (fi, f) in alt.fields.iter().enumerate() {
                        let f_ll = em.llvm_ty(&f.ty);
                        let gp = em.fresh_reg();
                        let _ = writeln!(
                            em.code,
                            "  {gp} = getelementptr {sub_ll}, ptr {pp}, i32 0, i32 {fi}"
                        );
                        let fv = em.fresh_reg();
                        let _ = writeln!(em.code, "  {fv} = load {f_ll}, ptr {gp}");
                        let dst_s = &out_slots[k][fi];
                        let _ = writeln!(em.code, "  store {f_ll} {fv}, ptr {dst_s}");
                    }
                    let _ = writeln!(em.code, "  br label %{done_lbl}");
                }
                let _ = writeln!(em.code, "{done_lbl}:");
                on_done(em, &tag_reg, &out_slots, Vec::new());
            }
        }
        Operation::Variant { id: vid, borrow } => {
            if is_unit_variant(program, *vid) {
                let tag_reg = if borrow.is_some() {
                    let op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
                    let p = em.read_operand_ptr(&op).to_string();
                    let r = em.fresh_reg();
                    let _ = writeln!(em.code, "  {r} = load i32, ptr {p}");
                    r
                } else {
                    let val = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
                    em.out_of_boxes(val, &arguments[0].ty())
                };
                on_done(em, &tag_reg, &out_slots, Vec::new());
            } else {
                let v_ll = format!("%vn2.variant.{vid}");
                let (v_ptr, temp_drops) = if borrow.is_none() {
                    let val = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
                    let val = em.out_of_boxes(val, &arguments[0].ty());
                    let tmp = em.alloc_temp(&v_ll);
                    let _ = writeln!(em.code, "  store {v_ll} {val}, ptr {tmp}");
                    (tmp, Vec::new())
                } else {
                    let op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
                    let p = em.read_operand_ptr(&op).to_string();
                    (p, vec![op])
                };
                let tp = em.fresh_reg();
                let _ = writeln!(
                    em.code,
                    "  {tp} = getelementptr {v_ll}, ptr {v_ptr}, i32 0, i32 0"
                );
                let tag_reg = em.fresh_reg();
                let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tp}");
                let done_lbl = em.fresh_label("var_done");
                let mut cases = String::new();
                for (k, ctor) in program.variants[*vid].constructors.iter().enumerate() {
                    if ctor.fields.is_empty() {
                        let _ = write!(cases, " i32 {k}, label %{done_lbl}");
                    } else {
                        let _ = write!(cases, " i32 {k}, label %{done_lbl}_c{k}");
                    }
                }
                let _ = writeln!(
                    em.code,
                    "  switch i32 {tag_reg}, label %{done_lbl} [ {cases} ]"
                );
                for (k, ctor) in program.variants[*vid].constructors.iter().enumerate() {
                    if ctor.fields.is_empty() {
                        continue;
                    }
                    let _ = writeln!(em.code, "{done_lbl}_c{k}:");
                    let sub_ll = format!("%vn2.variant.{vid}.c{k}");
                    let pp = em.fresh_reg();
                    let _ = writeln!(
                        em.code,
                        "  {pp} = getelementptr {v_ll}, ptr {v_ptr}, i32 0, i32 1"
                    );
                    for (fi, f) in ctor.fields.iter().enumerate() {
                        let gp = em.fresh_reg();
                        let _ = writeln!(
                            em.code,
                            "  {gp} = getelementptr {sub_ll}, ptr {pp}, i32 0, i32 {fi}"
                        );
                        let dst_s = &out_slots[k][fi];
                        if let Some(mode) = borrow {
                            // A boxed field is lent as what the box holds
                            // ([C1]).
                            let mut at = gp;
                            let mut held = &f.ty;
                            while let Type::Box(inner) = held {
                                let r = em.fresh_reg();
                                let _ = writeln!(em.code, "  {r} = load ptr, ptr {at}");
                                at = r;
                                held = inner;
                            }
                            let lent = Type::Ref(*mode, Box::new(held.clone()));
                            let value = em.borrow_at(&at, &lent);
                            let ll = em.llvm_ty(&lent);
                            let _ = writeln!(em.code, "  store {ll} {value}, ptr {dst_s}");
                        } else {
                            let f_ll = em.llvm_ty(&f.ty);
                            let fv = em.fresh_reg();
                            let _ = writeln!(em.code, "  {fv} = load {f_ll}, ptr {gp}");
                            let _ = writeln!(em.code, "  store {f_ll} {fv}, ptr {dst_s}");
                        }
                    }
                    let _ = writeln!(em.code, "  br label %{done_lbl}");
                }
                let _ = writeln!(em.code, "{done_lbl}:");
                on_done(em, &tag_reg, &out_slots, temp_drops);
            }
        }
    }
    Ok(())
}

fn emit_builtin_call(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    op: BuiltinOp,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    swap_miss: Option<&str>,
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    let u = em.usize_ty();
    match op {
        BuiltinOp::Promise | BuiltinOp::Give | BuiltinOp::Abandon => {
            unreachable!("`emit_operation_call` gives the forms of a promise to `links`")
        }
        BuiltinOp::TextStep => text_step::emit(em, body, arguments, out_slots, on_done),
        BuiltinOp::AsText => as_text::emit(em, body, arguments, out_slots, on_done),
        BuiltinOp::TotalOrder => emit_total_order(em, body, arguments, out_slots, on_done),
        BuiltinOp::Truncate(target) => {
            emit_truncate(em, body, target, arguments, out_slots, on_done)
        }
        BuiltinOp::Push => {
            em.reg.needed_vec_grow = true;
            em.reg.needed_libc = true;
            let val = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
            let elem_ty = arguments[1].ty();
            let e_ll = em.llvm_ty(&elem_ty);
            let v_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let v_ptr = em.read_operand_ptr(&v_op).to_string();
            let lp = em.fresh_reg();
            let cp = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {lp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 1"
            );
            let _ = writeln!(
                em.code,
                "  {cp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 2"
            );
            let len = em.fresh_reg();
            let cap = em.fresh_reg();
            let _ = writeln!(em.code, "  {len} = load {u}, ptr {lp}");
            em.exhaust_past_capacity((u, &len), None);
            let _ = writeln!(em.code, "  {cap} = load {u}, ptr {cp}");
            // Signed: a tail's capacity is negative ([`vector_tail_bit`]), and
            // a tail, like a static vector, is full until `@vn2_vec_grow`
            // moves it to the front of its storage.
            let full = em.fresh_reg();
            let _ = writeln!(em.code, "  {full} = icmp sge {u} {len}, {cap}");
            let grow_lbl = em.fresh_label("push_grow");
            let put_lbl = em.fresh_label("push_put");
            let _ = writeln!(
                em.code,
                "  br i1 {full}, label %{grow_lbl}, label %{put_lbl}"
            );
            let _ = writeln!(em.code, "{grow_lbl}:");
            let sp = em.fresh_reg();
            let stride = em.fresh_reg();
            let _ = writeln!(em.code, "  {sp} = getelementptr {e_ll}, ptr null, i32 1");
            let _ = writeln!(em.code, "  {stride} = ptrtoint ptr {sp} to i64");
            let gdp = em.fresh_reg();
            let gdata = em.fresh_reg();
            let grown = em.fresh_reg();
            let ndata = em.fresh_reg();
            let ncap = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {gdp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 0"
            );
            let _ = writeln!(em.code, "  {gdata} = load ptr, ptr {gdp}");
            let _ = writeln!(
                em.code,
                "  {grown} = call fastcc {{ ptr, {u} }} @vn2_vec_grown(ptr {gdata}, {u} {len}, {u} {cap}, i64 {stride})"
            );
            let _ = writeln!(
                em.code,
                "  {ndata} = extractvalue {{ ptr, {u} }} {grown}, 0"
            );
            let _ = writeln!(em.code, "  {ncap} = extractvalue {{ ptr, {u} }} {grown}, 1");
            let _ = writeln!(em.code, "  store ptr {ndata}, ptr {gdp}");
            let _ = writeln!(em.code, "  store {u} {ncap}, ptr {cp}");
            let _ = writeln!(em.code, "  br label %{put_lbl}");
            let _ = writeln!(em.code, "{put_lbl}:");
            let dp = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {dp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 0"
            );
            let data = em.fresh_reg();
            let _ = writeln!(em.code, "  {data} = load ptr, ptr {dp}");
            let dst = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {dst} = getelementptr {e_ll}, ptr {data}, {u} {len}"
            );
            let _ = writeln!(em.code, "  store {e_ll} {val}, ptr {dst}");
            let nlen = em.fresh_reg();
            let _ = writeln!(em.code, "  {nlen} = add {u} {len}, 1");
            let _ = writeln!(em.code, "  store {u} {nlen}, ptr {lp}");
            on_done(em, "0", out_slots, vec![v_op]);
        }
        BuiltinOp::Pop => {
            let v_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let v_ptr = em.read_operand_ptr(&v_op).to_string();
            let Type::Vector(elem_ty) = arguments[0].ty().deref_type().clone() else {
                unreachable!();
            };
            let e_ll = em.llvm_ty(&elem_ty);
            let lp = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {lp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 1"
            );
            let len = em.fresh_reg();
            let _ = writeln!(em.code, "  {len} = load {u}, ptr {lp}");
            let is_z = em.fresh_reg();
            let _ = writeln!(em.code, "  {is_z} = icmp eq {u} {len}, 0");
            let emp_lbl = em.fresh_label("pop_empty");
            let item_lbl = em.fresh_label("pop_item");
            let done_lbl = em.fresh_label("pop_done");
            let tag_slot = em.alloc_temp("i32");
            let _ = writeln!(
                em.code,
                "  br i1 {is_z}, label %{emp_lbl}, label %{item_lbl}"
            );
            let _ = writeln!(em.code, "{emp_lbl}:");
            let _ = writeln!(em.code, "  store i32 1, ptr {tag_slot}");
            let _ = writeln!(em.code, "  br label %{done_lbl}");
            let _ = writeln!(em.code, "{item_lbl}:");
            let nlen = em.fresh_reg();
            let _ = writeln!(em.code, "  {nlen} = sub {u} {len}, 1");
            let _ = writeln!(em.code, "  store {u} {nlen}, ptr {lp}");
            let dp = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {dp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 0"
            );
            let data = em.fresh_reg();
            let _ = writeln!(em.code, "  {data} = load ptr, ptr {dp}");
            let ep = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {ep} = getelementptr {e_ll}, ptr {data}, {u} {nlen}"
            );
            let ev = em.fresh_reg();
            let _ = writeln!(em.code, "  {ev} = load {e_ll}, ptr {ep}");
            let out_p = &out_slots[0][0];
            let _ = writeln!(em.code, "  store {e_ll} {ev}, ptr {out_p}");
            let _ = writeln!(em.code, "  store i32 0, ptr {tag_slot}");
            let _ = writeln!(em.code, "  br label %{done_lbl}");
            let _ = writeln!(em.code, "{done_lbl}:");
            let tag_reg = em.fresh_reg();
            let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tag_slot}");
            on_done(em, &tag_reg, out_slots, vec![v_op]);
        }
        BuiltinOp::Swap => emit_swap(em, body, arguments, out_slots, swap_miss, on_done),
        BuiltinOp::Slide => emit_slide(em, body, arguments, out_slots, swap_miss, on_done),
        BuiltinOp::Take => emit_take(em, body, arguments, out_slots, on_done),
        BuiltinOp::SplitOff => emit_split_off(em, body, arguments, out_slots, on_done),
        BuiltinOp::Append => emit_append(em, body, arguments, out_slots, on_done),
        BuiltinOp::PopFirst => emit_pop_first(em, body, arguments, out_slots, on_done),
        BuiltinOp::CheckedAdd
        | BuiltinOp::CheckedSub
        | BuiltinOp::CheckedMul
        | BuiltinOp::CheckedDiv => {
            emit_checked_arithmetic(em, body, op, arguments, out_slots, on_done)
        }
        BuiltinOp::Get => {
            em.reg.needed_libc = true;
            let k_op = em.emit_read_operand(&arguments[1], &VarAccess::ControlSlots(body));
            let m_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let k_ptr = em.read_operand_ptr(&k_op).to_string();
            let m_ptr = em.read_operand_ptr(&m_op).to_string();
            let Type::Map(k_ty, v_ty) = arguments[0].ty().deref_type().clone() else {
                unreachable!();
            };
            let mid = em.reg.intern_map(&k_ty, &v_ty);
            let out_p = &out_slots[0][0];
            let lent = Type::Ref(BorrowMode::Shared, v_ty.clone());
            // The helper gives the address of the value; a vector is lent
            // as a slice of it (review RB23).
            let given = if is_slice(&lent) {
                em.alloc_temp("ptr")
            } else {
                out_p.clone()
            };
            let tag_reg = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {tag_reg} = call fastcc i32 @vn2_map_get_{mid}(ptr {m_ptr}, ptr {k_ptr}, ptr {given})"
            );
            if is_slice(&lent) {
                let found = em.fresh_reg();
                let slice_lbl = em.fresh_label("get_slice");
                let on_lbl = em.fresh_label("get_on");
                let at = em.fresh_reg();
                let _ = writeln!(
                    em.code,
                    "  {found} = icmp eq i32 {tag_reg}, 0\n  br i1 {found}, label %{slice_lbl}, label %{on_lbl}\n{slice_lbl}:\n  {at} = load ptr, ptr {given}"
                );
                let slice = em.slice_of(&at);
                let _ = writeln!(
                    em.code,
                    "  store %vn2.slice {slice}, ptr {out_p}\n  br label %{on_lbl}\n{on_lbl}:"
                );
            }
            on_done(em, &tag_reg, out_slots, vec![m_op, k_op]);
        }
        BuiltinOp::Insert => {
            em.reg.needed_libc = true;
            let k_val = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
            let v_val = em.emit_expr(&arguments[2], &VarAccess::ControlSlots(body));
            let m_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let m_ptr = em.read_operand_ptr(&m_op).to_string();
            let Type::Map(k_ty, v_ty) = arguments[0].ty().deref_type().clone() else {
                unreachable!();
            };
            let k_ll = em.llvm_ty(&k_ty);
            let v_ll = em.llvm_ty(&v_ty);
            let k_tmp = em.alloc_temp(&k_ll);
            let v_tmp = em.alloc_temp(&v_ll);
            let _ = writeln!(em.code, "  store {k_ll} {k_val}, ptr {k_tmp}");
            let _ = writeln!(em.code, "  store {v_ll} {v_val}, ptr {v_tmp}");
            let mid = em.reg.intern_map(&k_ty, &v_ty);
            if needs_drop(em.program, &k_ty) {
                let ktid = em.reg.intern_type(&k_ty);
                em.reg.require_drop(ktid);
            }
            let out_p = &out_slots[1][0];
            let tag_reg = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {tag_reg} = call fastcc i32 @vn2_map_insert_{mid}(ptr {m_ptr}, ptr {k_tmp}, ptr {v_tmp}, ptr {out_p})"
            );
            on_done(em, &tag_reg, out_slots, vec![m_op]);
        }
        BuiltinOp::Remove => {
            em.reg.needed_libc = true;
            let k_op = em.emit_read_operand(&arguments[1], &VarAccess::ControlSlots(body));
            let m_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let k_ptr = em.read_operand_ptr(&k_op).to_string();
            let m_ptr = em.read_operand_ptr(&m_op).to_string();
            let Type::Map(k_ty, v_ty) = arguments[0].ty().deref_type().clone() else {
                unreachable!();
            };
            let mid = em.reg.intern_map(&k_ty, &v_ty);
            if needs_drop(em.program, &k_ty) {
                let ktid = em.reg.intern_type(&k_ty);
                em.reg.require_drop(ktid);
            }
            let out_p = &out_slots[0][0];
            let tag_reg = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {tag_reg} = call fastcc i32 @vn2_map_remove_{mid}(ptr {m_ptr}, ptr {k_ptr}, ptr {out_p})"
            );
            on_done(em, &tag_reg, out_slots, vec![m_op, k_op]);
        }
        BuiltinOp::EntryAt => {
            em.reg.needed_libc = true;
            let pos = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
            let m_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let m_ptr = em.read_operand_ptr(&m_op).to_string();
            let Type::Map(k_ty, v_ty) = arguments[0].ty().deref_type().clone() else {
                unreachable!();
            };
            let k_ll = em.llvm_ty(&k_ty);
            let v_ll = em.llvm_ty(&v_ty);
            let mid = em.reg.intern_map(&k_ty, &v_ty);
            let entry_ty = format!("%vn2.map_entry.{mid}");
            let lp = em.fresh_reg();
            let dp = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {lp} = getelementptr %vn2.map, ptr {m_ptr}, i32 0, i32 1"
            );
            let _ = writeln!(
                em.code,
                "  {dp} = getelementptr %vn2.map, ptr {m_ptr}, i32 0, i32 0"
            );
            let len = em.fresh_reg();
            let data = em.fresh_reg();
            let _ = writeln!(em.code, "  {len} = load {u}, ptr {lp}");
            let _ = writeln!(em.code, "  {data} = load ptr, ptr {dp}");
            let in_b = em.fresh_reg();
            let _ = writeln!(em.code, "  {in_b} = icmp ult {u} {pos}, {len}");
            let hit_lbl = em.fresh_label("eat_hit");
            let end_lbl = em.fresh_label("eat_end");
            let fin_lbl = em.fresh_label("eat_fin");
            let tag_slot = em.alloc_temp("i32");
            let _ = writeln!(
                em.code,
                "  br i1 {in_b}, label %{hit_lbl}, label %{end_lbl}"
            );
            let _ = writeln!(em.code, "{end_lbl}:");
            let _ = writeln!(em.code, "  store i32 1, ptr {tag_slot}");
            let _ = writeln!(em.code, "  br label %{fin_lbl}");
            let _ = writeln!(em.code, "{hit_lbl}:");
            let ep = em.fresh_reg();
            if em.reg.map_tree.is_some() {
                // A tree reads the position through its finger, or descends
                // to it by the counts (`codegen/map_tree.ll`).
                let cp = em.fresh_reg();
                let cap = em.fresh_reg();
                let is_tree = em.fresh_reg();
                let tree_lbl = em.fresh_label("eat_tree");
                let flat_lbl = em.fresh_label("eat_flat");
                let entry_lbl = em.fresh_label("eat_entry");
                let tep = em.fresh_reg();
                let fep = em.fresh_reg();
                let tree = vector_tail_bit(em.reg.usize_bits);
                let _ = writeln!(
                    em.code,
                    "  {cp} = getelementptr %vn2.map, ptr {m_ptr}, i32 0, i32 2\n  {cap} = load {u}, ptr {cp}\n  {is_tree} = icmp eq {u} {cap}, {tree}\n  br i1 {is_tree}, label %{tree_lbl}, label %{flat_lbl}\n{tree_lbl}:\n  {tep} = call fastcc ptr @vn2_map_entry_at_{mid}(ptr {data}, {u} {pos})\n  br label %{entry_lbl}\n{flat_lbl}:\n  {fep} = getelementptr {entry_ty}, ptr {data}, {u} {pos}\n  br label %{entry_lbl}\n{entry_lbl}:\n  {ep} = phi ptr [ {tep}, %{tree_lbl} ], [ {fep}, %{flat_lbl} ]"
                );
            } else {
                let _ = writeln!(
                    em.code,
                    "  {ep} = getelementptr {entry_ty}, ptr {data}, {u} {pos}"
                );
            }
            let kp = em.fresh_reg();
            let vp = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {kp} = getelementptr {entry_ty}, ptr {ep}, i32 0, i32 0"
            );
            let _ = writeln!(
                em.code,
                "  {vp} = getelementptr {entry_ty}, ptr {ep}, i32 0, i32 1"
            );
            for (at, ty, out) in [
                (&kp, &k_ty, &out_slots[0][0]),
                (&vp, &v_ty, &out_slots[0][1]),
            ] {
                let lent = Type::Ref(BorrowMode::Shared, ty.clone());
                let value = em.borrow_at(at, &lent);
                let ll = em.llvm_ty(&lent);
                let _ = writeln!(em.code, "  store {ll} {value}, ptr {out}");
            }
            let _ = (&k_ll, &v_ll);
            let next_p = em.fresh_reg();
            let _ = writeln!(em.code, "  {next_p} = add {u} {pos}, 1");
            let _ = writeln!(em.code, "  store {u} {next_p}, ptr {}", out_slots[0][2]);
            let _ = writeln!(em.code, "  store i32 0, ptr {tag_slot}");
            let _ = writeln!(em.code, "  br label %{fin_lbl}");
            let _ = writeln!(em.code, "{fin_lbl}:");
            let tag_reg = em.fresh_reg();
            let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tag_slot}");
            on_done(em, &tag_reg, out_slots, vec![m_op]);
        }
        BuiltinOp::Emit => {
            let s_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
            let s_ptr = em.read_operand_ptr(&s_op).to_string();
            let _ = writeln!(em.code, "  call void @vn2_builtin_emit(ptr {s_ptr})");
            on_done(em, "0", out_slots, vec![s_op]);
        }
    }
}

/// The bit of a vector's `cap` that marks a tail (review finding RB15): the
/// rest of a buffer that `take` consumed from the front. A tail's storage
/// begins `cap & !tail` elements before its `data`, and holds `offset +
/// len` of them, so where `push`, `append` or map insert needs room the tail
/// moves its elements to the front of its storage (`@vn2_vec_front`) and owns
/// it, with room for `offset` more.
/// As a signed number a tail's capacity is negative. The C interface says
/// so (`VN2_VEC_TAIL`, `vn2_vec_storage`).
fn vector_tail_bit(usize_bits: u32) -> String {
    format!("-{}", 1u64 << (usize_bits - 1))
}

/// `take(values: [t]) ■ item {head: t, tail: [t]} │ empty` (section 6.6 of
/// the core): the head is moved out and the tail is the rest of the same
/// buffer, in O(1) (review finding RB15): its `data` one element on, its
/// capacity a tail's ([`vector_tail_bit`]) one element further from the
/// storage. A static vector (capacity 0) is copied into a buffer of its own
/// on its first `take` (`@vn2_vec_own`), so the capacity is one select. The
/// tail of the last element keeps the storage, as `pop` does, and the empty
/// vector that `take` is given is released: one test of the length for each
/// element, as Rust's `IntoIter` has.
/// Checked arithmetic (section 6.6): the result goes to the slot of `value`
/// and the alternative is `overflow` (1) where it does not fit the type.
/// Sums, differences and products by the intrinsics of LLVM; a quotient
/// overflows only as `min / -1` of a signed type, and the divisor is never
/// zero, since the checker requires it ([P3]).
impl IrEmitter<'_, '_> {
    /// `l op r` by a total operator at `int_ty` ([E-Arith], [A11]): the
    /// machine's own wrapping instruction, `llvm.{s,u}{add,sub}.sat`, or a
    /// product with its overflow bit and the bound that the signs of the
    /// operands choose.
    fn emit_total(
        &mut self,
        overflow: Overflow,
        op: Arithmetic,
        l: &str,
        r: &str,
        int_ty: IntType,
    ) -> String {
        let ll = llvm_int_ty(int_ty, self.reg.usize_bits);
        let signed = int_ty.is_signed();
        let sign = if signed { "s" } else { "u" };
        let reg = self.fresh_reg();
        match (overflow, op) {
            (Overflow::Wrap, _) => {
                let instr = match op {
                    Arithmetic::Add => "add",
                    Arithmetic::Subtract => "sub",
                    _ => "mul",
                };
                let _ = writeln!(self.code, "  {reg} = {instr} {ll} {l}, {r}");
            }
            (Overflow::Saturate, Arithmetic::Add | Arithmetic::Subtract) => {
                let name = if op == Arithmetic::Add { "add" } else { "sub" };
                let intrinsic = format!("@llvm.{sign}{name}.sat.{ll}");
                self.reg
                    .needed_intrinsics
                    .insert(format!("declare {ll} {intrinsic}({ll}, {ll})"));
                let _ = writeln!(
                    self.code,
                    "  {reg} = call {ll} {intrinsic}({ll} {l}, {ll} {r})"
                );
            }
            (Overflow::Saturate, _) => {
                let intrinsic = format!("@llvm.{sign}mul.with.overflow.{ll}");
                self.reg
                    .needed_intrinsics
                    .insert(format!("declare {{{ll}, i1}} {intrinsic}({ll}, {ll})"));
                let (pair, value, overflowed) =
                    (self.fresh_reg(), self.fresh_reg(), self.fresh_reg());
                let _ = writeln!(
                    self.code,
                    "  {pair} = call {{{ll}, i1}} {intrinsic}({ll} {l}, {ll} {r})"
                );
                let _ = writeln!(self.code, "  {value} = extractvalue {{{ll}, i1}} {pair}, 0");
                let _ = writeln!(
                    self.code,
                    "  {overflowed} = extractvalue {{{ll}, i1}} {pair}, 1"
                );
                let bound = if signed {
                    // The product is negative where the signs differ.
                    let bits: u32 = ll[1..].parse().expect("an integer type of LLVM");
                    let least = format!("-{}", 1u128 << (bits - 1));
                    let greatest = (1u128 << (bits - 1)) - 1;
                    let (signs, negative, bound) =
                        (self.fresh_reg(), self.fresh_reg(), self.fresh_reg());
                    let _ = writeln!(self.code, "  {signs} = xor {ll} {l}, {r}");
                    let _ = writeln!(self.code, "  {negative} = icmp slt {ll} {signs}, 0");
                    let _ = writeln!(
                        self.code,
                        "  {bound} = select i1 {negative}, {ll} {least}, {ll} {greatest}"
                    );
                    bound
                } else {
                    "-1".to_string()
                };
                let _ = writeln!(
                    self.code,
                    "  {reg} = select i1 {overflowed}, {ll} {bound}, {ll} {value}"
                );
            }
        }
        reg
    }
}

fn emit_checked_arithmetic(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    op: BuiltinOp,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    let Type::Int(int_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!("checked arithmetic of a value that is no integer");
    };
    let ll = llvm_int_ty(int_ty, em.reg.usize_bits);
    let left = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
    let right = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
    let signed = int_ty.is_signed();
    let (value, overflow) = if op == BuiltinOp::CheckedDiv {
        let (value, overflow) = (em.fresh_reg(), em.fresh_reg());
        if signed {
            let bits: u32 = ll[1..].parse().expect("an integer type of LLVM");
            let least = format!("-{}", 1u128 << (bits - 1));
            let (at_least, minus_one, divisor) = (em.fresh_reg(), em.fresh_reg(), em.fresh_reg());
            let _ = writeln!(em.code, "  {at_least} = icmp eq {ll} {left}, {least}");
            let _ = writeln!(em.code, "  {minus_one} = icmp eq {ll} {right}, -1");
            let _ = writeln!(em.code, "  {overflow} = and i1 {at_least}, {minus_one}");
            let _ = writeln!(
                em.code,
                "  {divisor} = select i1 {overflow}, {ll} 1, {ll} {right}"
            );
            let _ = writeln!(em.code, "  {value} = sdiv {ll} {left}, {divisor}");
        } else {
            let _ = writeln!(em.code, "  {value} = udiv {ll} {left}, {right}");
            let _ = writeln!(em.code, "  {overflow} = add i1 0, 0");
        }
        (value, overflow)
    } else {
        let name = match (op, signed) {
            (BuiltinOp::CheckedAdd, true) => "sadd",
            (BuiltinOp::CheckedAdd, false) => "uadd",
            (BuiltinOp::CheckedSub, true) => "ssub",
            (BuiltinOp::CheckedSub, false) => "usub",
            (_, true) => "smul",
            (_, false) => "umul",
        };
        let intrinsic = format!("@llvm.{name}.with.overflow.{ll}");
        em.reg
            .needed_intrinsics
            .insert(format!("declare {{{ll}, i1}} {intrinsic}({ll}, {ll})"));
        let (pair, value, overflow) = (em.fresh_reg(), em.fresh_reg(), em.fresh_reg());
        let _ = writeln!(
            em.code,
            "  {pair} = call {{{ll}, i1}} {intrinsic}({ll} {left}, {ll} {right})"
        );
        let _ = writeln!(em.code, "  {value} = extractvalue {{{ll}, i1}} {pair}, 0");
        let _ = writeln!(
            em.code,
            "  {overflow} = extractvalue {{{ll}, i1}} {pair}, 1"
        );
        (value, overflow)
    };
    let _ = writeln!(em.code, "  store {ll} {value}, ptr {}", out_slots[0][0]);
    let tag = em.fresh_reg();
    let _ = writeln!(em.code, "  {tag} = zext i1 {overflow} to i32");
    on_done(em, &tag, out_slots, Vec::new());
}

/// The bits of a float as an integer of its width, with every NaN the one
/// NaN of the core ([E-Float]): the machine may give a NaN another sign or
/// payload (x86 gives `0/0` the sign), which no step of the core tells.
fn emit_float_bits(em: &mut IrEmitter<'_, '_>, value: &str, float_ty: FloatType) -> String {
    let (fty, ity, nan) = match float_ty {
        FloatType::F32 => ("float", "i32", "2143289344"),
        FloatType::F64 => ("double", "i64", "9221120237041090560"),
    };
    let (bits, is_nan, canonical) = (em.fresh_reg(), em.fresh_reg(), em.fresh_reg());
    let _ = writeln!(em.code, "  {bits} = bitcast {fty} {value} to {ity}");
    let _ = writeln!(em.code, "  {is_nan} = fcmp uno {fty} {value}, {value}");
    let _ = writeln!(
        em.code,
        "  {canonical} = select i1 {is_nan}, {ity} {nan}, {ity} {bits}"
    );
    canonical
}

/// `total_order(a, b)` (section 6.6): the total order of IEEE 754 on the
/// bits, each NaN taken as the one NaN of the core, of positive sign, which
/// comes after every number. A negative value's bits other than the sign
/// are flipped, and the keys compare as signed integers.
fn emit_total_order(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    let Type::Float(float_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!("`total_order` of a value that is no float");
    };
    let (ity, shift) = match float_ty {
        FloatType::F32 => ("i32", 31),
        FloatType::F64 => ("i64", 63),
    };
    let left = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
    let right = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
    let mut keys = Vec::new();
    for value in [left, right] {
        let bits = emit_float_bits(em, &value, float_ty);
        let (sign, rest, key) = (em.fresh_reg(), em.fresh_reg(), em.fresh_reg());
        let _ = writeln!(em.code, "  {sign} = ashr {ity} {bits}, {shift}");
        let _ = writeln!(em.code, "  {rest} = lshr {ity} {sign}, 1");
        let _ = writeln!(em.code, "  {key} = xor {ity} {bits}, {rest}");
        keys.push(key);
    }
    let (less, equal, later, tag) = (
        em.fresh_reg(),
        em.fresh_reg(),
        em.fresh_reg(),
        em.fresh_reg(),
    );
    let _ = writeln!(
        em.code,
        "  {less} = icmp slt {ity} {}, {}",
        keys[0], keys[1]
    );
    let _ = writeln!(
        em.code,
        "  {equal} = icmp eq {ity} {}, {}",
        keys[0], keys[1]
    );
    let _ = writeln!(em.code, "  {later} = select i1 {equal}, i32 1, i32 2");
    let _ = writeln!(em.code, "  {tag} = select i1 {less}, i32 0, i32 {later}");
    on_done(em, &tag, out_slots, Vec::new());
}

/// The decision `Δ τ(x)` of a float (section 6.6): `truncated` where the
/// float truncated toward zero lies between the powers of two that bound
/// `τ`, which are exact in both widths, and `outside` otherwise, NaN
/// included, since it fails both comparisons. The conversion saturates, so
/// that it has a value on the path that does not take it.
fn emit_truncate(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    target: IntType,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    let Type::Float(float_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!("a decided conversion of a value that is no float");
    };
    let fty = llvm_float_ty(float_ty);
    let bits = int_bits(target, em.reg.usize_bits) as i32;
    let ity = llvm_int_ty(target, em.reg.usize_bits);
    // The float truncated toward zero is a value of the type exactly where
    // `least - 1 < x < past` (both ends integers), so no truncation is
    // computed: `llvm.trunc` is a call of libm's `trunc` on a target
    // without an instruction for it (x86-64 before SSE4.1), and a module
    // asks for nothing of libm. `least - 1` is odd, so it is a value of
    // the float type where it has at most as many bits as the significand;
    // where it is not, no float lies strictly between it and `least`, and
    // `x >= least` says the same.
    let precision = match float_ty {
        FloatType::F32 => 24,
        FloatType::F64 => 53,
    };
    let past = if target.is_signed() {
        2f64.powi(bits - 1)
    } else {
        2f64.powi(bits)
    };
    let (above_op, bound) = if !target.is_signed() {
        ("ogt", -1.0)
    } else if bits <= precision {
        ("ogt", -(2f64.powi(bits - 1)) - 1.0)
    } else {
        ("oge", -(2f64.powi(bits - 1)))
    };
    let (bound, past) = (
        llvm_float_constant(Float::new(bound)),
        llvm_float_constant(Float::new(past)),
    );
    let suffix = match float_ty {
        FloatType::F32 => "f32",
        FloatType::F64 => "f64",
    };
    let convert = format!(
        "@llvm.fpto{}i.sat.{ity}.{suffix}",
        if target.is_signed() { "s" } else { "u" }
    );
    em.reg
        .needed_intrinsics
        .insert(format!("declare {ity} {convert}({fty})"));
    let x = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
    let (above, below, inside, value, tag) = (
        em.fresh_reg(),
        em.fresh_reg(),
        em.fresh_reg(),
        em.fresh_reg(),
        em.fresh_reg(),
    );
    let _ = writeln!(em.code, "  {above} = fcmp {above_op} {fty} {x}, {bound}");
    let _ = writeln!(em.code, "  {below} = fcmp olt {fty} {x}, {past}");
    let _ = writeln!(em.code, "  {inside} = and i1 {above}, {below}");
    // The saturating conversion truncates toward zero.
    let _ = writeln!(em.code, "  {value} = call {ity} {convert}({fty} {x})");
    let _ = writeln!(em.code, "  store {ity} {value}, ptr {}", out_slots[0][0]);
    let _ = writeln!(em.code, "  {tag} = select i1 {inside}, i32 0, i32 1");
    on_done(em, &tag, out_slots, Vec::new());
}

/// Exchange the two owners in their existing slots. A tail's data pointer
/// already addresses its first visible element. Its descriptor stays intact.
fn emit_swap(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    miss_arm: Option<&str>,
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    let operands = em.emit_exprs_ordered(arguments, &VarAccess::ControlSlots(body));
    let [vector_ptr, left, right] = operands.as_slice() else {
        unreachable!("resolved swap takes a vector borrow and two indices");
    };
    let Type::Vector(element) = arguments[0].ty().deref_type().clone() else {
        unreachable!();
    };
    let element = em.llvm_ty(&element);
    let u = em.usize_ty();
    let length_ptr = em.fresh_reg();
    let length = em.fresh_reg();
    let left_ok = em.fresh_reg();
    let right_ok = em.fresh_reg();
    let valid = em.fresh_reg();
    let tag = em.fresh_reg();
    let distinct = em.fresh_reg();
    let within_label = em.fresh_label("swap_in_bounds");
    let missed_label = em.fresh_label("swap_out_of_bounds");
    let move_label = em.fresh_label("swap_items");
    let done_label = em.fresh_label("swap_done");
    let _ = writeln!(
        em.code,
        "  {length_ptr} = getelementptr %vn2.vec, ptr {vector_ptr}, i32 0, i32 1"
    );
    let _ = writeln!(em.code, "  {length} = load {u}, ptr {length_ptr}");
    let _ = writeln!(em.code, "  {left_ok} = icmp ult {u} {left}, {length}");
    let _ = writeln!(em.code, "  {right_ok} = icmp ult {u} {right}, {length}");
    let _ = writeln!(em.code, "  {valid} = and i1 {left_ok}, {right_ok}");
    let _ = writeln!(em.code, "  {distinct} = icmp ne {u} {left}, {right}");
    let _ = writeln!(
        em.code,
        "  br i1 {valid}, label %{within_label}, label %{missed_label}"
    );
    // A forwarded miss has no arm bindings or history writes before its successor.
    // Swap has evaluated every operand and has no result fields or pending drops.
    let miss_next = miss_arm.unwrap_or(&done_label);
    let _ = writeln!(em.code, "{missed_label}:");
    let _ = writeln!(em.code, "  br label %{miss_next}");
    let _ = writeln!(em.code, "{within_label}:");
    let _ = writeln!(
        em.code,
        "  br i1 {distinct}, label %{move_label}, label %{done_label}"
    );
    let _ = writeln!(em.code, "{move_label}:");
    let data = em.fresh_reg();
    let _ = writeln!(em.code, "  {data} = load ptr, ptr {vector_ptr}");
    let left_index = em.emit_zext_usize_to_i64(left);
    let right_index = em.emit_zext_usize_to_i64(right);
    let left_ptr = em.fresh_reg();
    let right_ptr = em.fresh_reg();
    let left_value = em.fresh_reg();
    let right_value = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {left_ptr} = getelementptr {element}, ptr {data}, i64 {left_index}"
    );
    let _ = writeln!(
        em.code,
        "  {right_ptr} = getelementptr {element}, ptr {data}, i64 {right_index}"
    );
    let _ = writeln!(em.code, "  {left_value} = load {element}, ptr {left_ptr}");
    let _ = writeln!(em.code, "  {right_value} = load {element}, ptr {right_ptr}");
    let _ = writeln!(em.code, "  store {element} {right_value}, ptr {left_ptr}");
    let _ = writeln!(em.code, "  store {element} {left_value}, ptr {right_ptr}");
    let _ = writeln!(em.code, "  br label %{done_label}");
    let _ = writeln!(em.code, "{done_label}:");
    if miss_arm.is_some() {
        on_done(em, "0", out_slots, Vec::new());
    } else {
        let _ = writeln!(
            em.code,
            "  {tag} = phi i32 [ 1, %{missed_label} ], [ 0, %{within_label} ], [ 0, %{move_label} ]"
        );
        on_done(em, &tag, out_slots, Vec::new());
    }
}

/// Move the owner at `from` to `to` in the existing buffer: the owner is
/// read, the owners between the two indices are moved by one element toward
/// `from` in one block, and the owner is written at `to` (section 6.6). A
/// tail's data pointer already addresses its first visible element.
fn emit_slide(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    miss_arm: Option<&str>,
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    em.reg
        .needed_intrinsics
        .insert("declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1 immarg)".into());
    let operands = em.emit_exprs_ordered(arguments, &VarAccess::ControlSlots(body));
    let [vector_ptr, from, to] = operands.as_slice() else {
        unreachable!("resolved slide takes a vector borrow and two indices");
    };
    let Type::Vector(element) = arguments[0].ty().deref_type().clone() else {
        unreachable!();
    };
    let element = em.llvm_ty(&element);
    let u = em.usize_ty();
    let length_ptr = em.fresh_reg();
    let length = em.fresh_reg();
    let from_ok = em.fresh_reg();
    let to_ok = em.fresh_reg();
    let valid = em.fresh_reg();
    let distinct = em.fresh_reg();
    let within_label = em.fresh_label("slide_in_bounds");
    let missed_label = em.fresh_label("slide_out_of_bounds");
    let move_label = em.fresh_label("slide_items");
    let down_label = em.fresh_label("slide_down");
    let up_label = em.fresh_label("slide_up");
    let place_label = em.fresh_label("slide_place");
    let done_label = em.fresh_label("slide_done");
    let _ = writeln!(
        em.code,
        "  {length_ptr} = getelementptr %vn2.vec, ptr {vector_ptr}, i32 0, i32 1"
    );
    let _ = writeln!(em.code, "  {length} = load {u}, ptr {length_ptr}");
    let _ = writeln!(em.code, "  {from_ok} = icmp ult {u} {from}, {length}");
    let _ = writeln!(em.code, "  {to_ok} = icmp ult {u} {to}, {length}");
    let _ = writeln!(em.code, "  {valid} = and i1 {from_ok}, {to_ok}");
    let _ = writeln!(em.code, "  {distinct} = icmp ne {u} {from}, {to}");
    let _ = writeln!(
        em.code,
        "  br i1 {valid}, label %{within_label}, label %{missed_label}"
    );
    // A forwarded miss has no arm bindings or history writes before its successor.
    // Slide has evaluated every operand and has no result fields or pending drops.
    let miss_next = miss_arm.unwrap_or(&done_label);
    let _ = writeln!(em.code, "{missed_label}:");
    let _ = writeln!(em.code, "  br label %{miss_next}");
    let _ = writeln!(em.code, "{within_label}:");
    let _ = writeln!(
        em.code,
        "  br i1 {distinct}, label %{move_label}, label %{done_label}"
    );
    let _ = writeln!(em.code, "{move_label}:");
    let data = em.fresh_reg();
    let _ = writeln!(em.code, "  {data} = load ptr, ptr {vector_ptr}");
    let from_index = em.emit_zext_usize_to_i64(from);
    let to_index = em.emit_zext_usize_to_i64(to);
    let from_ptr = em.fresh_reg();
    let to_ptr = em.fresh_reg();
    let item = em.fresh_reg();
    let forward = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {from_ptr} = getelementptr {element}, ptr {data}, i64 {from_index}"
    );
    let _ = writeln!(
        em.code,
        "  {to_ptr} = getelementptr {element}, ptr {data}, i64 {to_index}"
    );
    let _ = writeln!(em.code, "  {item} = load {element}, ptr {from_ptr}");
    let _ = writeln!(
        em.code,
        "  {forward} = icmp ult i64 {from_index}, {to_index}"
    );
    let _ = writeln!(
        em.code,
        "  br i1 {forward}, label %{down_label}, label %{up_label}"
    );
    // With `from < to` the owners at `from + 1` through `to` go one index
    // down, and with `to < from` those at `to` through `from - 1` one up.
    for (label, low, high, down) in [
        (&down_label, &from_index, &to_index, true),
        (&up_label, &to_index, &from_index, false),
    ] {
        let low_ptr = if down { &from_ptr } else { &to_ptr };
        let above = em.fresh_reg();
        let count = em.fresh_reg();
        let end = em.fresh_reg();
        let bytes = em.fresh_reg();
        let (destination, source) = if down {
            (low_ptr, &above)
        } else {
            (&above, low_ptr)
        };
        let _ = writeln!(em.code, "{label}:");
        let _ = writeln!(
            em.code,
            "  {above} = getelementptr {element}, ptr {low_ptr}, i64 1"
        );
        let _ = writeln!(em.code, "  {count} = sub i64 {high}, {low}");
        let _ = writeln!(
            em.code,
            "  {end} = getelementptr {element}, ptr null, i64 {count}"
        );
        let _ = writeln!(em.code, "  {bytes} = ptrtoint ptr {end} to i64");
        let _ = writeln!(
            em.code,
            "  call void @llvm.memmove.p0.p0.i64(ptr {destination}, ptr {source}, i64 {bytes}, i1 false)"
        );
        let _ = writeln!(em.code, "  br label %{place_label}");
    }
    let _ = writeln!(em.code, "{place_label}:");
    let _ = writeln!(em.code, "  store {element} {item}, ptr {to_ptr}");
    let _ = writeln!(em.code, "  br label %{done_label}");
    let _ = writeln!(em.code, "{done_label}:");
    if miss_arm.is_some() {
        on_done(em, "0", out_slots, Vec::new());
    } else {
        let tag = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {tag} = phi i32 [ 1, %{missed_label} ], [ 0, %{within_label} ], [ 0, %{place_label} ]"
        );
        on_done(em, &tag, out_slots, Vec::new());
    }
}

fn emit_take(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    em.reg.needed_libc = true;
    em.reg.needed_vec_release = true;
    let u = em.usize_ty();
    // The tail bit with an offset of one element.
    let first_tail = format!("-{}", (1u64 << (em.reg.usize_bits - 1)) - 1);
    let vec_val = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
    let Type::Vector(elem_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!();
    };
    let e_ll = em.llvm_ty(&elem_ty);
    let data_in = em.fresh_reg();
    let len = em.fresh_reg();
    let cap_in = em.fresh_reg();
    let _ = writeln!(em.code, "  {data_in} = extractvalue %vn2.vec {vec_val}, 0");
    let _ = writeln!(em.code, "  {len} = extractvalue %vn2.vec {vec_val}, 1");
    let _ = writeln!(em.code, "  {cap_in} = extractvalue %vn2.vec {vec_val}, 2");
    let data = em.fresh_reg();
    let stride = emit_stride(em, &e_ll);
    let is_z = em.fresh_reg();
    let _ = writeln!(em.code, "  {is_z} = icmp eq {u} {len}, 0");
    let emp_lbl = em.fresh_label("take_empty");
    let item_lbl = em.fresh_label("take_item");
    let done_lbl = em.fresh_label("take_done");
    let tag_slot = em.alloc_temp("i32");
    let _ = writeln!(
        em.code,
        "  br i1 {is_z}, label %{emp_lbl}, label %{item_lbl}"
    );
    let _ = writeln!(em.code, "{emp_lbl}:");
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_vec_release(ptr {data_in}, {u} {cap_in}, i64 {stride})"
    );
    let _ = writeln!(em.code, "  store i32 1, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{item_lbl}:");
    // The rest that `take` leaves is a tail of the source's buffer. A source
    // that is a tail already (a negative capacity, which every step after the
    // first gives) is the hot case of a loop: its storage is its own, and the
    // new tail steps one element on with a capacity one closer to zero, so
    // this path has no further work. A whole vector takes the other branch,
    // where a static one (capacity 0, which only a host gives) is copied into
    // a buffer of its own first (oracle section 16.21); its tail then starts
    // one element from the buffer with the capacity of a first tail. Keeping
    // the tail case off the whole-vector path leaves the loop a pointer step
    // with no select (review, RB38). The weights keep the tail's path in line:
    // without them LLVM set it apart, and each element took three jumps.
    let rest_lbl = em.fresh_label("take_rest");
    let whole_lbl = em.fresh_label("take_whole");
    let own_lbl = em.fresh_label("take_own");
    let first_lbl = em.fresh_label("take_first");
    let go_lbl = em.fresh_label("take_go");
    let is_tail = em.fresh_reg();
    let _ = writeln!(em.code, "  {is_tail} = icmp slt {u} {cap_in}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {is_tail}, label %{rest_lbl}, label %{whole_lbl}, !prof !{{!\"branch_weights\", i32 1023, i32 1}}"
    );
    // A tail: its data is its own and the next capacity is one closer to zero.
    let _ = writeln!(em.code, "{rest_lbl}:");
    let further = em.fresh_reg();
    let _ = writeln!(em.code, "  {further} = add {u} {cap_in}, 1");
    let _ = writeln!(em.code, "  br label %{go_lbl}");
    // A whole vector: copy a static one, then leave a first tail.
    let _ = writeln!(em.code, "{whole_lbl}:");
    let is_static = em.fresh_reg();
    let _ = writeln!(em.code, "  {is_static} = icmp eq {u} {cap_in}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {is_static}, label %{own_lbl}, label %{first_lbl}, !prof !{{!\"branch_weights\", i32 1, i32 1023}}"
    );
    let _ = writeln!(em.code, "{own_lbl}:");
    let copy = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {copy} = call preserve_mostcc ptr @vn2_vec_own(ptr {data_in}, {u} {len}, i64 {stride})"
    );
    let _ = writeln!(em.code, "  br label %{first_lbl}");
    let _ = writeln!(em.code, "{first_lbl}:");
    let whole_data = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {whole_data} = phi ptr [ {data_in}, %{whole_lbl} ], [ {copy}, %{own_lbl} ]"
    );
    let _ = writeln!(em.code, "  br label %{go_lbl}");
    let _ = writeln!(em.code, "{go_lbl}:");
    let _ = writeln!(
        em.code,
        "  {data} = phi ptr [ {data_in}, %{rest_lbl} ], [ {whole_data}, %{first_lbl} ]"
    );
    let ncap = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {ncap} = phi {u} [ {further}, %{rest_lbl} ], [ {first_tail}, %{first_lbl} ]"
    );
    let head = em.fresh_reg();
    let _ = writeln!(em.code, "  {head} = load {e_ll}, ptr {data}");
    let head_out = out_slots[0][0].clone();
    let tail_out = out_slots[0][1].clone();
    let _ = writeln!(em.code, "  store {e_ll} {head}, ptr {head_out}");
    let rem = em.fresh_reg();
    let _ = writeln!(em.code, "  {rem} = sub {u} {len}, 1");
    let next = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {next} = getelementptr {e_ll}, ptr {data}, i64 1"
    );
    let t0 = em.fresh_reg();
    let t1 = em.fresh_reg();
    let t2 = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {t0} = insertvalue %vn2.vec undef, ptr {next}, 0"
    );
    let _ = writeln!(em.code, "  {t1} = insertvalue %vn2.vec {t0}, {u} {rem}, 1");
    let _ = writeln!(em.code, "  {t2} = insertvalue %vn2.vec {t1}, {u} {ncap}, 2");
    let _ = writeln!(em.code, "  store %vn2.vec {t2}, ptr {tail_out}");
    let _ = writeln!(em.code, "  store i32 0, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{done_lbl}:");
    let tag_reg = em.fresh_reg();
    let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tag_slot}");
    on_done(em, &tag_reg, out_slots, Vec::new());
}

/// The size in bytes of a value of the LLVM type `ll`, as an i64 register.
fn emit_stride(em: &mut IrEmitter<'_, '_>, ll: &str) -> String {
    let sp = em.fresh_reg();
    let stride = em.fresh_reg();
    let _ = writeln!(em.code, "  {sp} = getelementptr {ll}, ptr null, i32 1");
    let _ = writeln!(em.code, "  {stride} = ptrtoint ptr {sp} to i64");
    stride
}

/// `count` elements of `stride` bytes, as an i64 register of bytes.
fn emit_bytes(em: &mut IrEmitter<'_, '_>, count: &str, stride: &str) -> String {
    let count64 = em.emit_zext_usize_to_i64(count);
    let bytes = em.fresh_reg();
    let _ = writeln!(em.code, "  {bytes} = mul i64 {count64}, {stride}");
    bytes
}

/// `split_off(values: &~[t], at: usize) ■ split {tail: [t]} │ out_of_bounds`
/// (section 6.6 of the core): the elements from `at` on go to a new buffer
/// of their number, copied at once; with `at` zero the whole buffer goes to
/// the tail and `values` is left empty, with no request.
fn emit_split_off(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    em.reg.needed_libc = true;
    let u = em.usize_ty();
    let at = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
    let v_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
    let v_ptr = em.read_operand_ptr(&v_op).to_string();
    let Type::Vector(elem_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!();
    };
    let e_ll = em.llvm_ty(&elem_ty);
    let tail_out = out_slots[0][0].clone();
    let lp = em.fresh_reg();
    let len = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {lp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 1"
    );
    let _ = writeln!(em.code, "  {len} = load {u}, ptr {lp}");
    let within = em.fresh_reg();
    let _ = writeln!(em.code, "  {within} = icmp ule {u} {at}, {len}");
    let oob_lbl = em.fresh_label("split_oob");
    let split_lbl = em.fresh_label("split_at");
    let whole_lbl = em.fresh_label("split_whole");
    let part_lbl = em.fresh_label("split_part");
    let none_lbl = em.fresh_label("split_none");
    let copy_lbl = em.fresh_label("split_copy");
    let cut_lbl = em.fresh_label("split_cut");
    let done_lbl = em.fresh_label("split_done");
    let tag_slot = em.alloc_temp("i32");
    let _ = writeln!(
        em.code,
        "  br i1 {within}, label %{split_lbl}, label %{oob_lbl}"
    );
    let _ = writeln!(em.code, "{oob_lbl}:");
    let _ = writeln!(em.code, "  store i32 1, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{split_lbl}:");
    let at_z = em.fresh_reg();
    let _ = writeln!(em.code, "  {at_z} = icmp eq {u} {at}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {at_z}, label %{whole_lbl}, label %{part_lbl}"
    );
    // The whole vector is the tail.
    let _ = writeln!(em.code, "{whole_lbl}:");
    let whole = em.fresh_reg();
    let _ = writeln!(em.code, "  {whole} = load %vn2.vec, ptr {v_ptr}");
    let _ = writeln!(em.code, "  store %vn2.vec {whole}, ptr {tail_out}");
    let _ = writeln!(em.code, "  store %vn2.vec zeroinitializer, ptr {v_ptr}");
    let _ = writeln!(em.code, "  store i32 0, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{part_lbl}:");
    let rest = em.fresh_reg();
    let _ = writeln!(em.code, "  {rest} = sub {u} {len}, {at}");
    let rest_z = em.fresh_reg();
    let _ = writeln!(em.code, "  {rest_z} = icmp eq {u} {rest}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {rest_z}, label %{none_lbl}, label %{copy_lbl}"
    );
    let _ = writeln!(em.code, "{none_lbl}:");
    let _ = writeln!(em.code, "  store %vn2.vec zeroinitializer, ptr {tail_out}");
    let _ = writeln!(em.code, "  br label %{cut_lbl}");

    let _ = writeln!(em.code, "{copy_lbl}:");
    let stride = emit_stride(em, &e_ll);
    let bytes = emit_bytes(em, &rest, &stride);
    let buf = em.fresh_reg();
    let _ = writeln!(em.code, "  {buf} = call ptr @malloc(i64 {bytes})");
    let given = em.fresh_label("storage");
    emit_storage_check(&mut em.code, &buf, &bytes, &given);
    let dp = em.fresh_reg();
    let data = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {dp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 0"
    );
    let _ = writeln!(em.code, "  {data} = load ptr, ptr {dp}");
    let src = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {src} = getelementptr {e_ll}, ptr {data}, {u} {at}"
    );
    let _ = writeln!(
        em.code,
        "  call ptr @memcpy(ptr {buf}, ptr {src}, i64 {bytes})"
    );
    let t0 = em.fresh_reg();
    let t1 = em.fresh_reg();
    let t2 = em.fresh_reg();
    let _ = writeln!(em.code, "  {t0} = insertvalue %vn2.vec undef, ptr {buf}, 0");
    let _ = writeln!(em.code, "  {t1} = insertvalue %vn2.vec {t0}, {u} {rest}, 1");
    let _ = writeln!(em.code, "  {t2} = insertvalue %vn2.vec {t1}, {u} {rest}, 2");
    let _ = writeln!(em.code, "  store %vn2.vec {t2}, ptr {tail_out}");
    let _ = writeln!(em.code, "  br label %{cut_lbl}");

    let _ = writeln!(em.code, "{cut_lbl}:");
    let _ = writeln!(em.code, "  store {u} {at}, ptr {lp}");
    let _ = writeln!(em.code, "  store i32 0, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{done_lbl}:");
    let tag_reg = em.fresh_reg();
    let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tag_slot}");
    on_done(em, &tag_reg, out_slots, vec![v_op]);
}

/// `append(values: &~[t], other: [t]) ■ done` (section 6.6 of the core): the
/// elements of `other` are moved after those of `values`, with at most one
/// request to grow `values` (to twice its capacity, or to the length needed
/// where that is more), and the storage of `other` is released. Where
/// `values` is empty it takes the buffer of `other` instead.
fn emit_append(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    em.reg.needed_libc = true;
    em.reg.needed_vec_release = true;
    let u = em.usize_ty();
    let other = em.emit_expr(&arguments[1], &VarAccess::ControlSlots(body));
    let v_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
    let v_ptr = em.read_operand_ptr(&v_op).to_string();
    let Type::Vector(elem_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!();
    };
    let e_ll = em.llvm_ty(&elem_ty);
    let odata = em.fresh_reg();
    let olen = em.fresh_reg();
    let ocap = em.fresh_reg();
    let _ = writeln!(em.code, "  {odata} = extractvalue %vn2.vec {other}, 0");
    let _ = writeln!(em.code, "  {olen} = extractvalue %vn2.vec {other}, 1");
    let _ = writeln!(em.code, "  {ocap} = extractvalue %vn2.vec {other}, 2");
    let dp = em.fresh_reg();
    let lp = em.fresh_reg();
    let cp = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {dp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 0"
    );
    let _ = writeln!(
        em.code,
        "  {lp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 1"
    );
    let _ = writeln!(
        em.code,
        "  {cp} = getelementptr %vn2.vec, ptr {v_ptr}, i32 0, i32 2"
    );
    let len = em.fresh_reg();
    let cap_v = em.fresh_reg();
    let _ = writeln!(em.code, "  {len} = load {u}, ptr {lp}");
    em.exhaust_past_capacity((u, &len), Some((u, &olen)));
    let _ = writeln!(em.code, "  {cap_v} = load {u}, ptr {cp}");
    let more_lbl = em.fresh_label("append_more");
    let steal_lbl = em.fresh_label("append_steal");
    let copy_lbl = em.fresh_label("append_copy");
    let grow_lbl = em.fresh_label("append_grow");
    let fresh_lbl = em.fresh_label("append_fresh");
    let re_lbl = em.fresh_label("append_realloc");
    let put_lbl = em.fresh_label("append_put");
    let release_lbl = em.fresh_label("append_release");
    let done_lbl = em.fresh_label("append_done");
    let stride = emit_stride(em, &e_ll);
    let olen_z = em.fresh_reg();
    let _ = writeln!(em.code, "  {olen_z} = icmp eq {u} {olen}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {olen_z}, label %{release_lbl}, label %{more_lbl}"
    );

    let _ = writeln!(em.code, "{more_lbl}:");
    let len_z = em.fresh_reg();
    let _ = writeln!(em.code, "  {len_z} = icmp eq {u} {len}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {len_z}, label %{steal_lbl}, label %{copy_lbl}"
    );
    // `values` is empty: it takes the buffer of `other`, and releases its
    // own storage (none for capacity 0).
    let _ = writeln!(em.code, "{steal_lbl}:");
    let data_v = em.fresh_reg();
    let _ = writeln!(em.code, "  {data_v} = load ptr, ptr {dp}");
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_vec_release(ptr {data_v}, {u} {cap_v}, i64 {stride})"
    );
    let _ = writeln!(em.code, "  store %vn2.vec {other}, ptr {v_ptr}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    // A tail (negative, [`vector_tail_bit`]) moves its elements to the front
    // of its storage first, and owns it then. Only a buffer of its own has
    // room: a static vector (capacity 0) has its length as capacity.
    let _ = writeln!(em.code, "{copy_lbl}:");
    let front_lbl = em.fresh_label("append_front");
    let check_lbl = em.fresh_label("append_check");
    let is_tail = em.fresh_reg();
    let _ = writeln!(em.code, "  {is_tail} = icmp slt {u} {cap_v}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {is_tail}, label %{front_lbl}, label %{check_lbl}"
    );
    let _ = writeln!(em.code, "{front_lbl}:");
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_vec_front(ptr {v_ptr}, i64 {stride})"
    );
    let _ = writeln!(em.code, "  br label %{check_lbl}");
    let _ = writeln!(em.code, "{check_lbl}:");
    let cap = em.fresh_reg();
    let _ = writeln!(em.code, "  {cap} = load {u}, ptr {cp}");
    let need = em.fresh_reg();
    let _ = writeln!(em.code, "  {need} = add {u} {len}, {olen}");
    let own = em.fresh_reg();
    let room = em.fresh_reg();
    let fits = em.fresh_reg();
    let _ = writeln!(em.code, "  {own} = icmp sgt {u} {cap}, 0");
    let _ = writeln!(em.code, "  {room} = icmp ule {u} {need}, {cap}");
    let _ = writeln!(em.code, "  {fits} = and i1 {own}, {room}");
    let _ = writeln!(
        em.code,
        "  br i1 {fits}, label %{put_lbl}, label %{grow_lbl}"
    );
    let _ = writeln!(em.code, "{grow_lbl}:");
    let held = em.fresh_reg();
    let _ = writeln!(em.code, "  {held} = select i1 {own}, {u} {cap}, {u} {len}");
    // Two lengths of at most `isize.max` add up to less than `usize.max`.
    let growth = em.fresh_label("append_grow");
    let (ncap, nbytes) = emit_grown_capacity(&mut em.code, u, &held, &need, &stride, &growth);
    let data_g = em.fresh_reg();
    let _ = writeln!(em.code, "  {data_g} = load ptr, ptr {dp}");
    let _ = writeln!(
        em.code,
        "  br i1 {own}, label %{re_lbl}, label %{fresh_lbl}"
    );
    // A static vector is copied into a buffer of its own (it has no storage
    // to release, but the release is the same for every vector).
    let _ = writeln!(em.code, "{fresh_lbl}:");
    let fresh = em.fresh_reg();
    let _ = writeln!(em.code, "  {fresh} = call ptr @malloc(i64 {nbytes})");
    let given = em.fresh_label("storage");
    emit_storage_check(&mut em.code, &fresh, &nbytes, &given);
    let lbytes = emit_bytes(em, &len, &stride);
    let _ = writeln!(
        em.code,
        "  call ptr @memcpy(ptr {fresh}, ptr {data_g}, i64 {lbytes})"
    );
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_vec_release(ptr {data_g}, {u} {cap}, i64 {stride})"
    );
    let _ = writeln!(em.code, "  store ptr {fresh}, ptr {dp}");
    let _ = writeln!(em.code, "  store {u} {ncap}, ptr {cp}");
    let _ = writeln!(em.code, "  br label %{put_lbl}");
    let _ = writeln!(em.code, "{re_lbl}:");
    let grown = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {grown} = call ptr @realloc(ptr {data_g}, i64 {nbytes})"
    );
    let given = em.fresh_label("storage");
    emit_storage_check(&mut em.code, &grown, &nbytes, &given);
    let _ = writeln!(em.code, "  store ptr {grown}, ptr {dp}");
    let _ = writeln!(em.code, "  store {u} {ncap}, ptr {cp}");
    let _ = writeln!(em.code, "  br label %{put_lbl}");

    let _ = writeln!(em.code, "{put_lbl}:");
    let data = em.fresh_reg();
    let _ = writeln!(em.code, "  {data} = load ptr, ptr {dp}");
    let dst = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {dst} = getelementptr {e_ll}, ptr {data}, {u} {len}"
    );
    let obytes = emit_bytes(em, &olen, &stride);
    let _ = writeln!(
        em.code,
        "  call ptr @memcpy(ptr {dst}, ptr {odata}, i64 {obytes})"
    );
    let _ = writeln!(em.code, "  store {u} {need}, ptr {lp}");
    let _ = writeln!(em.code, "  br label %{release_lbl}");

    // The storage of `other`, whose elements have moved or which had none.
    let _ = writeln!(em.code, "{release_lbl}:");
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_vec_release(ptr {odata}, {u} {ocap}, i64 {stride})"
    );
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{done_lbl}:");
    on_done(em, "0", out_slots, vec![v_op]);
}

/// `pop_first(map: &~k ⇀ v) ■ item {key: k, value: v} │ empty` (section 6.6
/// of the core): the map is a sorted array of entries, so the first entry
/// is moved out and the map is the rest of its buffer, in O(1): its `data`
/// one entry on and its capacity a tail's ([`vector_tail_bit`]), as `take`
/// leaves a vector, and a static map is copied into a buffer of its own
/// first, as `take` copies a static vector. Map insert moves a tail to the
/// front of its storage before it adds an entry, and the drop of a map
/// releases its storage.
fn emit_pop_first(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    em.reg.needed_libc = true;
    em.reg.needed_vec_release = true;
    let u = em.usize_ty();
    let m_op = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
    let m_ptr = em.read_operand_ptr(&m_op).to_string();
    let Type::Map(k_ty, v_ty) = arguments[0].ty().deref_type().clone() else {
        unreachable!();
    };
    let k_ll = em.llvm_ty(&k_ty);
    let v_ll = em.llvm_ty(&v_ty);
    let mid = em.reg.intern_map(&k_ty, &v_ty);
    let entry_ty = format!("%vn2.map_entry.{mid}");
    // The tail bit with an offset of one entry.
    let first_tail = format!("-{}", (1u64 << (em.reg.usize_bits - 1)) - 1);
    let lp = em.fresh_reg();
    let dp = em.fresh_reg();
    let cp = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {lp} = getelementptr %vn2.map, ptr {m_ptr}, i32 0, i32 1"
    );
    let _ = writeln!(
        em.code,
        "  {dp} = getelementptr %vn2.map, ptr {m_ptr}, i32 0, i32 0"
    );
    let _ = writeln!(
        em.code,
        "  {cp} = getelementptr %vn2.map, ptr {m_ptr}, i32 0, i32 2"
    );
    let len = em.fresh_reg();
    let _ = writeln!(em.code, "  {len} = load {u}, ptr {lp}");
    let is_z = em.fresh_reg();
    let _ = writeln!(em.code, "  {is_z} = icmp eq {u} {len}, 0");
    let empty_lbl = em.fresh_label("pop_first_empty");
    let item_lbl = em.fresh_label("pop_first_item");
    let done_lbl = em.fresh_label("pop_first_done");
    let tag_slot = em.alloc_temp("i32");
    let _ = writeln!(
        em.code,
        "  br i1 {is_z}, label %{empty_lbl}, label %{item_lbl}"
    );
    let _ = writeln!(em.code, "{empty_lbl}:");
    let _ = writeln!(em.code, "  store i32 1, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{item_lbl}:");
    // A static map (capacity 0, which only a host gives) is copied into a
    // buffer of its own first, once, as `take` copies a static vector.
    let cap0 = em.fresh_reg();
    let is_static = em.fresh_reg();
    let own_lbl = em.fresh_label("pop_first_own");
    let go_lbl = em.fresh_label("pop_first_go");
    let _ = writeln!(em.code, "  {cap0} = load {u}, ptr {cp}");
    if em.reg.map_tree.is_some() {
        // A tree takes its least entry out of its first leaf, which becomes
        // a tail as an array does (`codegen/map_tree.ll`).
        let is_tree = em.fresh_reg();
        let tree_lbl = em.fresh_label("pop_first_tree");
        let flat_lbl = em.fresh_label("pop_first_flat");
        let tree = vector_tail_bit(em.reg.usize_bits);
        let _ = writeln!(
            em.code,
            "  {is_tree} = icmp eq {u} {cap0}, {tree}\n  br i1 {is_tree}, label %{tree_lbl}, label %{flat_lbl}\n{tree_lbl}:\n  call fastcc void @vn2_map_pop_tree_{mid}(ptr {m_ptr}, ptr {}, ptr {})\n  store i32 0, ptr {tag_slot}\n  br label %{done_lbl}\n{flat_lbl}:",
            out_slots[0][0], out_slots[0][1]
        );
    }
    let _ = writeln!(em.code, "  {is_static} = icmp eq {u} {cap0}, 0");
    let _ = writeln!(
        em.code,
        "  br i1 {is_static}, label %{own_lbl}, label %{go_lbl}"
    );
    let _ = writeln!(em.code, "{own_lbl}:");
    let estride = emit_stride(em, &entry_ty);
    let shared = em.fresh_reg();
    let copy = em.fresh_reg();
    let _ = writeln!(em.code, "  {shared} = load ptr, ptr {dp}");
    let _ = writeln!(
        em.code,
        "  {copy} = call preserve_mostcc ptr @vn2_vec_own(ptr {shared}, {u} {len}, i64 {estride})"
    );
    let _ = writeln!(em.code, "  store ptr {copy}, ptr {dp}");
    let _ = writeln!(em.code, "  store {u} {len}, ptr {cp}");
    let _ = writeln!(em.code, "  br label %{go_lbl}");
    let _ = writeln!(em.code, "{go_lbl}:");
    let data = em.fresh_reg();
    let _ = writeln!(em.code, "  {data} = load ptr, ptr {dp}");
    let kp = em.fresh_reg();
    let vp = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {kp} = getelementptr {entry_ty}, ptr {data}, i32 0, i32 0"
    );
    let _ = writeln!(
        em.code,
        "  {vp} = getelementptr {entry_ty}, ptr {data}, i32 0, i32 1"
    );
    let key = em.fresh_reg();
    let value = em.fresh_reg();
    let _ = writeln!(em.code, "  {key} = load {k_ll}, ptr {kp}");
    let _ = writeln!(em.code, "  {value} = load {v_ll}, ptr {vp}");
    let _ = writeln!(em.code, "  store {k_ll} {key}, ptr {}", out_slots[0][0]);
    let _ = writeln!(em.code, "  store {v_ll} {value}, ptr {}", out_slots[0][1]);
    let nlen = em.fresh_reg();
    let _ = writeln!(em.code, "  {nlen} = sub {u} {len}, 1");
    // The other entries stay where they are: the map is the rest of its
    // buffer, a tail as `take` makes one of a vector.
    let cap = em.fresh_reg();
    let is_tail = em.fresh_reg();
    let further = em.fresh_reg();
    let ncap = em.fresh_reg();
    let _ = writeln!(em.code, "  {cap} = load {u}, ptr {cp}");
    let _ = writeln!(em.code, "  {is_tail} = icmp slt {u} {cap}, 0");
    let _ = writeln!(em.code, "  {further} = add {u} {cap}, 1");
    let _ = writeln!(
        em.code,
        "  {ncap} = select i1 {is_tail}, {u} {further}, {u} {first_tail}"
    );
    let next = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {next} = getelementptr {entry_ty}, ptr {data}, i64 1"
    );
    let _ = writeln!(em.code, "  store ptr {next}, ptr {dp}");
    let _ = writeln!(em.code, "  store {u} {nlen}, ptr {lp}");
    let _ = writeln!(em.code, "  store {u} {ncap}, ptr {cp}");
    let _ = writeln!(em.code, "  store i32 0, ptr {tag_slot}");
    let _ = writeln!(em.code, "  br label %{done_lbl}");

    let _ = writeln!(em.code, "{done_lbl}:");
    let tag_reg = em.fresh_reg();
    let _ = writeln!(em.code, "  {tag_reg} = load i32, ptr {tag_slot}");
    on_done(em, &tag_reg, out_slots, vec![m_op]);
}

// ---------------------------------------------------------------------------
// Module-level LLVM IR emission (`emit_llvm`)
// ---------------------------------------------------------------------------

/// The module `ir` with a wish on each loop to begin at a multiple of 32 bytes
/// in the machine code (review finding RB37). It is for x86-64: on the Arm
/// processors that were timed it makes small loops 1 to 4 % slower.
pub fn align_loops(ir: &str) -> String {
    loops::aligned(ir)
}

/// Emits the textual LLVM IR module for all functions, boundaries, and controls
/// of `program`.
pub fn emit_llvm(program: &Program, usize_bits: u32) -> Result<String, String> {
    // Compiled code is that of the closed program (section 4.3 of the core).
    let closed = crate::closing::closed(program);
    let program = &*closed;
    check_symbol_names(program)?;
    let mut reg = RuntimeRegistry::new(program, usize_bits);
    // A map past one leaf is a counted B+tree (oracle section 16.47).
    reg.map_tree = Some(PRODUCTION_MAP_ORDER);
    let term_tys = compute_control_terminate_tys(program);

    let mut decls_out = String::new();
    let mut body_out = String::new();

    // 1. Extern controls, fault-release callbacks, and emit builtin declarations.
    for control in &program.controls {
        if control.body.is_none() {
            let mut sig = c_abi_signature_types(program, control, usize_bits);
            for (ll, param) in sig.iter_mut().zip(&control.parameters) {
                ll.push_str(widened_for_c(&param.ty));
            }
            let _ = writeln!(
                decls_out,
                "declare i32 @vn2_ext_{}({})",
                symbol_name(&control.name),
                sig.join(", ")
            );
        }
    }
    for res in &program.resources {
        if res.on_fault_release {
            let _ = writeln!(
                decls_out,
                "declare void @vn2_release_{}(ptr)",
                symbol_name(&res.name)
            );
        }
    }
    if has_emit_builtin(program) {
        let _ = writeln!(decls_out, "declare void @vn2_builtin_emit(ptr)");
    }
    if !decls_out.is_empty() {
        let _ = writeln!(decls_out);
    }

    // 2. Named boundaries, pure functions, and defined controls.
    let awaited = defined_await_targets(program).collect::<BTreeSet<_>>();
    emit_await_continuations(&mut body_out, program, &term_tys, usize_bits, &awaited);
    emit_program_bodies(&mut body_out, program, &mut reg, &term_tys, usize_bits)?;
    emit_map_accessors(&mut body_out, &mut reg);

    let host_waits = host_wait::targets(program);
    host_wait::emit_support(
        &mut decls_out,
        program,
        &host_waits,
        &reg.stop.hosts,
        usize_bits,
        false,
    );
    root_cancel::emit_support(&mut decls_out, &mut reg, false);
    first::emit_type(&mut decls_out, program);
    if has_await(program) || reg.has_task_sets {
        let _ = writeln!(decls_out, "declare i64 @vn2_pick_turn(i64)");
    }
    let mut type_out = String::new();
    let _ = writeln!(
        type_out,
        "; Villanelle v2 Phase 4 typed LLVM IR (usize_bits = {usize_bits})\n"
    );
    let mut helpers_out = String::new();
    emit_runtime_helpers(&mut helpers_out, &reg);
    // The aggregate types are declared wherever the module names one (review
    // finding RB14: a vector read only through a borrow registers nothing).
    let names_aggregate = [&decls_out, &body_out, &helpers_out].iter().any(|text| {
        text.contains("%vn2.vec")
            || text.contains("%vn2.string")
            || text.contains("%vn2.map")
            || text.contains("%vn2.slice")
    });
    emit_type_decls(&mut type_out, &reg, names_aggregate);

    let mut out = String::new();
    out.push_str(&type_out);
    out.push_str(&decls_out);
    out.push_str(&body_out);
    out.push_str(&helpers_out);
    Ok(loops::hidden(&out, usize_bits))
}

fn control_parameters(control: &Control) -> Vec<(String, Type)> {
    control
        .parameters
        .iter()
        .enumerate()
        .map(|(i, p)| (format!("%p{i}"), p.ty.clone()))
        .collect()
}

fn emit_boundary_work<'a>(
    out: &mut String,
    program: &'a Program,
    reg: &mut RuntimeRegistry<'a>,
    term_tys: &[Option<Type>],
    bid: BoundaryId,
    nested: bool,
) -> Result<(), String> {
    let bdef = &program.boundaries[bid];
    let b1_params: Vec<(String, Type)> = bdef
        .parameters
        .iter()
        .enumerate()
        .map(|(i, p)| (format!("%p{i}"), p.ty.clone()))
        .collect();
    let b1_fault = if bdef.may_fault {
        Some("%out_fault".to_string())
    } else {
        None
    };
    emit_body_unit(
        out,
        program,
        reg,
        term_tys,
        UnitKind::NamedBoundaryB1 { id: bid, nested },
        &format!("vn2_boundary_{bid}"),
        &b1_params,
        &bdef.body,
        b1_fault,
        None,
        bdef.parameters.len(),
    )
    .map_err(|e| format!("boundary `{}`: {e}", bdef.name))
}

fn emit_program_bodies<'a>(
    body_out: &mut String,
    program: &'a Program,
    reg: &mut RuntimeRegistry<'a>,
    term_tys: &[Option<Type>],
    usize_bits: u32,
) -> Result<(), String> {
    // LLVM needs the full operand layout before a containing member's GEP,
    // including across recursive supervision edges.
    for (id, boundary) in program
        .boundaries
        .iter()
        .enumerate()
        .filter(|(_, b)| b.is_async)
    {
        let mut fields: Vec<_> = boundary
            .parameters
            .iter()
            .map(|p| llvm_ty(program, &p.ty, usize_bits))
            .collect();
        if boundary.may_fault {
            fields.push("ptr".into());
        }
        let _ = writeln!(
            body_out,
            "%vn2.await.boundary_{id} = type {{ {} }}",
            fields.join(", ")
        );
    }
    tasks::emit_support(body_out, program, reg, term_tys)?;
    // Named boundaries (`@vn2_boundary_<id>` + `@vn2_boundary_b2_<id>`).
    for (bid, bdef) in program.boundaries.iter().enumerate() {
        emit_boundary_work(body_out, program, reg, term_tys, bid, false)?;

        let mut b2_params: Vec<(String, Type)> = bdef
            .retains
            .iter()
            .enumerate()
            .map(|(i, &ridx)| (format!("%p{i}"), bdef.parameters[ridx].ty.clone()))
            .collect();
        b2_params.push(("%m_in".to_string(), Type::String));
        let b2_fault = if bdef.may_fault {
            Some("%out_fault".to_string())
        } else {
            None
        };
        emit_body_unit(
            body_out,
            program,
            reg,
            term_tys,
            UnitKind::NamedBoundaryB2,
            &format!("vn2_boundary_b2_{bid}"),
            &b2_params,
            &bdef.contingency,
            b2_fault,
            None,
            b2_params.len(),
        )
        .map_err(|e| format!("contingency of `{}`: {e}", bdef.name))?;
    }

    // Pure functions (`@vn2_fn_<id>`).
    for (id, function) in program.functions.iter().enumerate() {
        emit_function(body_out, program, reg, id, function);
    }

    // Defined controls (`@vn2_ctrl_<id>`) and C-ABI wrappers (`@vn2_call_<name>`).
    for (id, control) in program.controls.iter().enumerate() {
        if let Some(body) = control.body.as_ref().filter(|_| !control.takes_callable()) {
            let params = control_parameters(control);
            let fslot = if control.faults {
                Some("%out_fault".to_string())
            } else {
                None
            };
            let tslot = term_tys[id]
                .as_ref()
                .map(|t| ("%out_term".to_string(), t.clone()));
            // A request to refuse a particular source call frame observes even
            // the reference's adjacent-move calls. Keep that instrumented path.
            if let Some(compare) = program.guarded_merge_comparator(id)
                && reg.refused_frame.is_none()
            {
                guarded_merge::emit(body_out, program, reg, id, compare, term_tys);
            } else {
                emit_body_unit(
                    body_out,
                    program,
                    reg,
                    term_tys,
                    UnitKind::Control { id, frame: None },
                    &format!("vn2_ctrl_{id}"),
                    &params,
                    body,
                    fslot,
                    tslot,
                    control.parameters.len(),
                )
                .map_err(|e| format!("control `{}`: {e}", control.name))?;
            }
            if in_the_c_interface(program, control) {
                emit_control_c_wrapper(
                    body_out,
                    program,
                    id,
                    control,
                    term_tys[id].as_ref(),
                    usize_bits,
                    WrapperEntry {
                        tracks_cancel: reg.has_root_cancel,
                        checks_stack: !reg.cyclic.is_empty(),
                        passes_limit: reg.takes_limit(id),
                    },
                );
            }
        }
    }
    Ok(())
}

// Layout shared by the ordinary continuation and a resumable member callee.
fn await_fields(
    program: &Program,
    id: ControlId,
    terminates: bool,
    bits: u32,
) -> Vec<(String, String)> {
    let control = &program.controls[id];
    let mut fields: Vec<_> = control
        .parameters
        .iter()
        .enumerate()
        .map(|(i, p)| (llvm_ty(program, &p.ty, bits), format!("%p{i}")))
        .collect();
    for (a, alt) in control.contract.iter().enumerate() {
        for f in 0..alt.fields.len() {
            fields.push(("ptr".into(), format!("%out_{a}_{f}")));
        }
    }
    if control.faults {
        fields.push(("ptr".into(), "%out_fault".into()));
    }
    if terminates {
        fields.push(("ptr".into(), "%out_term".into()));
    }
    fields
}

fn load_await_fields(out: &mut String, id: impl std::fmt::Display, fields: &[(String, String)]) {
    for (i, (ll, name)) in fields.iter().enumerate() {
        let _ = writeln!(
            out,
            "  %bound{i} = getelementptr %vn2.await.{id}, ptr %frame, i32 0, i32 {i}\n  {name} = load {ll}, ptr %bound{i}"
        );
    }
}

/// Enter an awaited control on its chosen turn with the bound operands and
/// its owner’s ready queue. A fresh run starts without inherited children.
fn emit_await_continuations(
    out: &mut String,
    program: &Program,
    term_tys: &[Option<Type>],
    usize_bits: u32,
    awaited: &BTreeSet<ControlId>,
) {
    for &id in awaited {
        let fields = await_fields(program, id, term_tys[id].is_some(), usize_bits);
        let types: Vec<_> = fields.iter().map(|(ll, _)| ll.as_str()).collect();
        let _ = writeln!(out, "%vn2.await.{id} = type {{ {} }}", types.join(", "));
        let _ = writeln!(
            out,
            "define internal fastcc i32 @vn2_resume_{id}(ptr %frame, ptr %owner_scheduler) nounwind {{"
        );
        load_await_fields(out, id, &fields);
        let mut arguments: Vec<_> = fields
            .iter()
            .map(|(ll, name)| format!("{ll} {name}"))
            .collect();
        arguments.push("ptr %owner_scheduler".into());
        let _ = writeln!(
            out,
            "  %tag = call fastcc i32 @vn2_ctrl_{id}({})",
            arguments.join(", ")
        );
        out.push_str("  ret i32 %tag\n}\n\n");
    }
}

fn c_abi_signature_types(program: &Program, control: &Control, usize_bits: u32) -> Vec<String> {
    let mut sig = Vec::new();
    for param in &control.parameters {
        sig.push(c_abi_llvm_ty(program, &param.ty, usize_bits));
    }
    for alt in &control.contract {
        for _ in &alt.fields {
            sig.push("ptr".to_string());
        }
    }
    if control.faults {
        sig.push("ptr".to_string());
    }
    sig
}

fn emit_function<'a>(
    out: &mut String,
    program: &'a Program,
    reg: &mut RuntimeRegistry<'a>,
    id: FunctionId,
    function: &Function,
) {
    let mut params = Vec::new();
    for (idx, param) in function.parameters.iter().enumerate() {
        let ll = llvm_ty(program, &param.ty, reg.usize_bits);
        params.push(format!("{ll} %p{idx}"));
    }
    let ret_ll = llvm_ty(program, &function.result, reg.usize_bits);
    let _ = writeln!(
        out,
        "define internal fastcc {ret_ll} @vn2_fn_{id}({}) alwaysinline nounwind {{",
        params.join(", ")
    );
    let _ = writeln!(out, "entry:");
    let mut emitter = IrEmitter::new(program, reg);
    let res = emitter.emit_expr(&function.body, &VarAccess::DirectParams(function));
    emitter.emit_stack_slots(out);
    out.push_str(&emitter.code);
    let _ = writeln!(out, "  ret {ret_ll} {res}");
    let _ = writeln!(out, "}}\n");
}

/// What a C entry saves and records before the control runs: the
/// cancellation state of the enclosing run, and the limit of the thread's
/// stack where the program has a cycle (RB30).
#[derive(Clone, Copy)]
struct WrapperEntry {
    tracks_cancel: bool,
    checks_stack: bool,
    /// The control takes the limit of the stack as its last argument.
    passes_limit: bool,
}

fn emit_control_c_wrapper(
    out: &mut String,
    program: &Program,
    id: ControlId,
    control: &Control,
    term_ty: Option<&Type>,
    usize_bits: u32,
    entry: WrapperEntry,
) {
    let WrapperEntry {
        tracks_cancel,
        checks_stack,
        passes_limit,
    } = entry;
    let mut c_params = Vec::new();
    for (idx, param) in control.parameters.iter().enumerate() {
        c_params.push(format!(
            "{} {}%p{idx}",
            c_abi_llvm_ty(program, &param.ty, usize_bits),
            borrow_attributes(program, &param.ty, usize_bits)
        ));
    }
    for (alt_idx, alt) in control.contract.iter().enumerate() {
        for (field_idx, _) in alt.fields.iter().enumerate() {
            c_params.push(format!("ptr %c_out_{alt_idx}_{field_idx}"));
        }
    }
    if control.faults {
        c_params.push("ptr %c_out_fault".to_string());
    }
    if term_ty.is_some() {
        c_params.push("ptr %c_out_term".to_string());
    }

    let _ = writeln!(
        out,
        "define i32 @vn2_call_{}({}) nounwind {{",
        interface_symbol(program, &control.name),
        c_params.join(", ")
    );
    let _ = writeln!(out, "entry:");
    // The first entry on a thread records the limit of its stack (RB30).
    if checks_stack {
        out.push_str("  call void @vn2_stack_enter()\n");
    }

    if tracks_cancel {
        out.push_str("  %saved_turn = load i64, ptr @vn2_turn_number\n  %saved_cancel = load i1, ptr @vn2_root_cancelled\n  store i64 0, ptr @vn2_turn_number\n  store i1 false, ptr @vn2_root_cancelled\n");
    }
    let mut view_inputs = text_view_abi::Inputs::new(program, usize_bits, "text_view".into());
    let mut internal_args = Vec::new();
    let mut bool_outs = Vec::new();
    let mut bool_ref_writebacks = Vec::new();
    let mut origin_params: HashSet<usize> = HashSet::new();
    for alt in &control.contract {
        for field in &alt.fields {
            for &op in &field.origins {
                origin_params.insert(op);
            }
        }
    }

    for (idx, param) in control.parameters.iter().enumerate() {
        match &param.ty {
            Type::Bool => {
                let _ = writeln!(out, "  %b_in_{idx} = icmp ne i8 %p{idx}, 0");
                internal_args.push(format!("i1 %b_in_{idx}"));
            }
            Type::Ref(_, inner) if **inner == Type::Bool && origin_params.contains(&idx) => {
                internal_args.push(format!("ptr %p{idx}"));
            }
            Type::Ref(mode, inner) if **inner == Type::Bool => {
                let _ = writeln!(out, "  %br_raw_{idx} = load i8, ptr %p{idx}");
                let _ = writeln!(out, "  %br_b_{idx} = icmp ne i8 %br_raw_{idx}, 0");
                let _ = writeln!(out, "  %br_tmp_{idx} = alloca i1");
                let _ = writeln!(out, "  store i1 %br_b_{idx}, ptr %br_tmp_{idx}");
                internal_args.push(format!("ptr %br_tmp_{idx}"));
                if *mode == BorrowMode::Exclusive {
                    bool_ref_writebacks.push(idx);
                }
            }
            ty if text_view_abi::changed_view(program, ty.deref_type()).is_some() => {
                let sid = text_view_abi::changed_view(program, ty.deref_type()).expect("view");
                let exclusive = matches!(ty, Type::Ref(BorrowMode::Exclusive, _));
                internal_args.push(view_inputs.import(out, sid, &format!("%p{idx}"), exclusive));
            }
            other if is_c_scalar_by_val(program, other) => {
                internal_args.push(format!("{} %p{idx}", llvm_ty(program, other, usize_bits)));
            }
            other => {
                let ll = llvm_ty(program, other, usize_bits);
                let _ = writeln!(out, "  %agg_{idx} = load {ll}, ptr %p{idx}");
                internal_args.push(format!("{ll} %agg_{idx}"));
            }
        }
    }

    for (alt_idx, alt) in control.contract.iter().enumerate() {
        for (field_idx, field) in alt.fields.iter().enumerate() {
            if field.ty == Type::Bool {
                let tmp = format!("%b_out_{alt_idx}_{field_idx}");
                let _ = writeln!(out, "  {tmp} = alloca i1");
                internal_args.push(format!("ptr {tmp}"));
                bool_outs.push((alt_idx, field_idx, tmp));
            } else {
                internal_args.push(format!("ptr %c_out_{alt_idx}_{field_idx}"));
            }
        }
    }
    if control.faults {
        internal_args.push("ptr %c_out_fault".to_string());
    }
    if term_ty.is_some() {
        internal_args.push("ptr %c_out_term".to_string());
    }

    if control.is_async {
        internal_args.push("ptr null".into());
    }
    if passes_limit {
        out.push_str("  %vn2_limit = load i64, ptr @vn2_stack_limit\n");
        internal_args.push("i64 %vn2_limit".into());
    }

    let _ = writeln!(
        out,
        "  %tag = call fastcc i32 @vn2_ctrl_{id}({})",
        internal_args.join(", ")
    );

    if tracks_cancel {
        out.push_str("  store i64 %saved_turn, ptr @vn2_turn_number\n  store i1 %saved_cancel, ptr @vn2_root_cancelled\n");
    }
    for idx in bool_ref_writebacks {
        let _ = writeln!(out, "  %bw_b_{idx} = load i1, ptr %br_tmp_{idx}");
        let _ = writeln!(out, "  %bw_i_{idx} = zext i1 %bw_b_{idx} to i8");
        let _ = writeln!(out, "  store i8 %bw_i_{idx}, ptr %p{idx}");
    }
    // The caller's place is written where the alternative was taken (RB5).
    let mut taken = None;
    for (alt_idx, field_idx, tmp) in bool_outs {
        if taken != Some(alt_idx) {
            if let Some(last) = taken.replace(alt_idx) {
                let _ = writeln!(out, "  br label %after_{last}\nafter_{last}:");
            }
            let _ = writeln!(
                out,
                "  %took_{alt_idx} = icmp eq i32 %tag, {alt_idx}\n  br i1 %took_{alt_idx}, label %gives_{alt_idx}, label %after_{alt_idx}\ngives_{alt_idx}:"
            );
        }
        let _ = writeln!(out, "  %bv_{alt_idx}_{field_idx} = load i1, ptr {tmp}");
        let _ = writeln!(
            out,
            "  %bi_{alt_idx}_{field_idx} = zext i1 %bv_{alt_idx}_{field_idx} to i8"
        );
        let _ = writeln!(
            out,
            "  store i8 %bi_{alt_idx}_{field_idx}, ptr %c_out_{alt_idx}_{field_idx}"
        );
    }
    if let Some(last) = taken {
        let _ = writeln!(out, "  br label %after_{last}\nafter_{last}:");
    }

    view_inputs.finish(out, control, Some("%tag"), |a, f| format!("%c_out_{a}_{f}"));
    let _ = writeln!(out, "  ret i32 %tag");
    let _ = writeln!(out, "}}\n");
}

// ---------------------------------------------------------------------------
// Complete standalone native harness & printer (`emit_native_harness_llvm`)
// ---------------------------------------------------------------------------

fn checked_arith_kind(name: &str) -> Option<&'static str> {
    [
        "checked_add",
        "checked_sub",
        "checked_mul",
        "checked_div",
        "checked_rem",
    ]
    .into_iter()
    .find(|prefix| name.starts_with(*prefix))
}

fn next_tmp(tmp_id: &mut usize) -> usize {
    let id = *tmp_id;
    *tmp_id += 1;
    id
}

/// What a borrow in a value that the harness writes refers to.
#[derive(Clone, Copy)]
enum Refs<'a> {
    /// A slot of `main`, which holds what the borrow refers to: the
    /// arguments of the entry are given as values. Each slot is recorded
    /// here in the order made, with the type of what it holds.
    Slots(&'a std::cell::RefCell<Vec<(String, Type)>>),
    /// A place within an argument of the host of this extern control: a
    /// borrow in a payload is a reborrow of one ([E-Extern], [E-Host]).
    Within(&'a Control),
    /// None: a key of a map, or what a host leaves behind an argument.
    Nothing,
}

/// The data and length of the vector at `header`, as a slice, in harness
/// code (as [`IrEmitter::slice_of`]); `name` is a fresh prefix of names.
fn harness_slice_of(ir: &mut String, header: &str, u: &str, name: &str) -> String {
    let _ = writeln!(
        ir,
        "  {name}.ad = getelementptr %vn2.vec, ptr {header}, i32 0, i32 0\n  {name}.al = getelementptr %vn2.vec, ptr {header}, i32 0, i32 1\n  {name}.d = load ptr, ptr {name}.ad\n  {name}.l = load {u}, ptr {name}.al\n  {name}.h = insertvalue %vn2.slice poison, ptr {name}.d, 0\n  {name}.s = insertvalue %vn2.slice {name}.h, {u} {name}.l, 1"
    );
    format!("{name}.s")
}

/// A vector at a fresh address that holds what the slice `slice` borrows,
/// in harness code (as [`IrEmitter::slice_header`]).
fn harness_slice_header(ir: &mut String, slice: &str, u: &str, name: &str, text: bool) -> String {
    let ty = if text { "%vn2.string" } else { "%vn2.vec" };
    let _ = writeln!(
        ir,
        "  {name} = alloca {ty}\n  {name}.d = extractvalue %vn2.slice {slice}, 0\n  {name}.l = extractvalue %vn2.slice {slice}, 1\n  {name}.ad = getelementptr {ty}, ptr {name}, i32 0, i32 0\n  {name}.al = getelementptr {ty}, ptr {name}, i32 0, i32 1\n  {name}.ac = getelementptr {ty}, ptr {name}, i32 0, i32 2\n  store ptr {name}.d, ptr {name}.ad\n  store {u} {name}.l, ptr {name}.al\n  store {u} {name}.l, ptr {name}.ac"
    );
    name.to_string()
}

/// What the borrow of type `ty` stored at `at` refers to, as an address, in
/// harness code: the borrow, or a header for a slice.
fn harness_borrow_target(ir: &mut String, at: &str, ty: &Type, u: &str, name: &str) -> String {
    if is_slice(ty) {
        let _ = writeln!(ir, "  {name}.v = load %vn2.slice, ptr {at}");
        harness_slice_header(ir, &format!("{name}.v"), u, name, is_text_span(ty))
    } else {
        let _ = writeln!(ir, "  {name} = load ptr, ptr {at}");
        name.to_string()
    }
}

/// Stores at `dst` the borrow of type `ty` of what is at `target`, in
/// harness code.
fn harness_store_borrow(ir: &mut String, target: &str, ty: &Type, dst: &str, u: &str, name: &str) {
    if is_slice(ty) {
        let slice = harness_slice_of(ir, target, u, name);
        let _ = writeln!(ir, "  store %vn2.slice {slice}, ptr {dst}");
    } else {
        let _ = writeln!(ir, "  store ptr {target}, ptr {dst}");
    }
}

/// Writes `val` to `dst_ptr`, with the borrows in it as `refs` says.
#[allow(clippy::too_many_arguments)]
fn emit_harness_value_into(
    ir: &mut String,
    program: &Program,
    reg: &mut RuntimeRegistry<'_>,
    val: &Value,
    ty: &Type,
    dst_ptr: &str,
    tmp_id: &mut usize,
    refs: Refs<'_>,
) {
    let u = reg.usize_ty;
    if let Type::Ref(_, inner) = ty {
        match (refs, val) {
            (Refs::Within(control), Value::Ref { place, .. }) if place.scope == HOST_SCOPE => {
                let at = emit_host_place(ir, program, reg, control, place, tmp_id);
                let name = format!("%hsl_{}", next_tmp(tmp_id));
                harness_store_borrow(ir, &at, ty, dst_ptr, u, &name);
            }
            (Refs::Slots(slots), _) => {
                let inner_ll = llvm_ty(program, inner, reg.usize_bits);
                let slot = format!("%href_{}", next_tmp(tmp_id));
                let zero = if **inner == Type::Bool {
                    "false"
                } else {
                    "zeroinitializer"
                };
                let _ = writeln!(ir, "  {slot} = alloca {inner_ll}");
                let _ = writeln!(ir, "  store {inner_ll} {zero}, ptr {slot}");
                slots.borrow_mut().push((slot.clone(), (**inner).clone()));
                emit_harness_value_into(ir, program, reg, val, inner, &slot, tmp_id, refs);
                let name = format!("%hsl_{}", next_tmp(tmp_id));
                harness_store_borrow(ir, &slot, ty, dst_ptr, u, &name);
            }
            // The oracle accepts no other answer, and the native driver is
            // given only the runs that the oracle ends.
            (Refs::Within(control), _) => panic!(
                "a host of `{}` answered {val} for a borrow, which names no place within an argument",
                control.name
            ),
            (Refs::Nothing, _) => panic!("{val} stands where no borrow is written"),
        }
        return;
    }
    match (val, ty.deref_type()) {
        (Value::Bool(b), Type::Bool) => {
            let _ = writeln!(
                ir,
                "  store i1 {}, ptr {dst_ptr}",
                if *b { "true" } else { "false" }
            );
        }
        (Value::Int(v), Type::Int(it)) => {
            let bits = int_bits(*it, reg.usize_bits);
            let raw = v.to_i128().unwrap_or(0) as u128;
            let masked = if bits >= 64 {
                raw as u64
            } else {
                (raw as u64) & ((1u64 << bits) - 1)
            };
            let ll = llvm_int_ty(*it, reg.usize_bits);
            let _ = writeln!(ir, "  store {ll} {masked}, ptr {dst_ptr}");
        }
        (Value::Int(v), Type::Bool) => {
            let _ = writeln!(
                ir,
                "  store i1 {}, ptr {dst_ptr}",
                if v.is_zero() { "false" } else { "true" }
            );
        }
        (Value::Float(_, value), Type::Float(float_ty)) => {
            let _ = writeln!(
                ir,
                "  store {} {}, ptr {dst_ptr}",
                llvm_float_ty(*float_ty),
                llvm_float_constant(*value)
            );
        }
        // Storage of its own, as a vector has, which the host does not refuse:
        // a string that is destroyed twice or never is seen (review, RB7).
        (Value::String(s), Type::String) => {
            if s.is_empty() {
                let _ = writeln!(ir, "  store %vn2.string zeroinitializer, ptr {dst_ptr}");
            } else {
                reg.needed_libc = true;
                let g = reg.intern_bytes(s.as_bytes());
                let n = s.len();
                let id = next_tmp(tmp_id);
                let _ = writeln!(
                    ir,
                    "  %hbuf_{id} = call ptr @vn2_h_host_malloc(i64 {n})\n  %hs_{id} = load [{n} x i8], ptr {g}\n  store [{n} x i8] %hs_{id}, ptr %hbuf_{id}"
                );
                for (at, held) in [
                    format!("ptr %hbuf_{id}"),
                    format!("{u} {n}"),
                    format!("{u} {n}"),
                ]
                .iter()
                .enumerate()
                {
                    let _ = writeln!(
                        ir,
                        "  %hp{at}_{id} = getelementptr %vn2.string, ptr {dst_ptr}, i32 0, i32 {at}\n  store {held}, ptr %hp{at}_{id}"
                    );
                }
            }
        }
        (Value::Resource { id, .. }, Type::Resource(_, _)) => {
            let idn = next_tmp(tmp_id);
            let _ = writeln!(ir, "  %hr_{idn} = inttoptr i64 {id} to ptr");
            let _ = writeln!(ir, "  store ptr %hr_{idn}, ptr {dst_ptr}");
        }
        (Value::Struct { fields, .. }, Type::Struct(sid, _)) => {
            let ll = format!("%vn2.struct.{sid}");
            for (fi, (fval, fparam)) in fields.iter().zip(&program.structs[*sid].fields).enumerate()
            {
                let id = next_tmp(tmp_id);
                let _ = writeln!(
                    ir,
                    "  %hsf_{id} = getelementptr {ll}, ptr {dst_ptr}, i32 0, i32 {fi}"
                );
                emit_harness_value_into(
                    ir,
                    program,
                    reg,
                    fval,
                    &fparam.ty,
                    &format!("%hsf_{id}"),
                    tmp_id,
                    refs,
                );
            }
        }
        (
            Value::Variant {
                constructor,
                fields,
                ..
            },
            Type::Variant(vid, _),
        ) => {
            if is_unit_variant(program, *vid) {
                let _ = writeln!(ir, "  store i32 {constructor}, ptr {dst_ptr}");
            } else {
                let ll = format!("%vn2.variant.{vid}");
                let _ = writeln!(ir, "  store {ll} zeroinitializer, ptr {dst_ptr}");
                let tid = next_tmp(tmp_id);
                let _ = writeln!(
                    ir,
                    "  %hv_t_{tid} = getelementptr {ll}, ptr {dst_ptr}, i32 0, i32 0"
                );
                let _ = writeln!(ir, "  store i32 {constructor}, ptr %hv_t_{tid}");
                if !fields.is_empty() {
                    let sub_ll = format!("%vn2.variant.{vid}.c{constructor}");
                    let _ = writeln!(
                        ir,
                        "  %hv_p_{tid} = getelementptr {ll}, ptr {dst_ptr}, i32 0, i32 1"
                    );
                    for (fi, (fval, fparam)) in fields
                        .iter()
                        .zip(&program.variants[*vid].constructors[*constructor].fields)
                        .enumerate()
                    {
                        let fid = next_tmp(tmp_id);
                        let _ = writeln!(
                            ir,
                            "  %hvf_{fid} = getelementptr {sub_ll}, ptr %hv_p_{tid}, i32 0, i32 {fi}"
                        );
                        emit_harness_value_into(
                            ir,
                            program,
                            reg,
                            fval,
                            &fparam.ty,
                            &format!("%hvf_{fid}"),
                            tmp_id,
                            refs,
                        );
                    }
                }
            }
        }
        // [E-Cell]: a value of a cell is the value it holds, where the
        // cell is.
        (_, Type::Cell(inner)) => {
            emit_harness_value_into(ir, program, reg, val, inner, dst_ptr, tmp_id, refs);
        }
        // [E-Box]: a value of a box is the value it holds, which the host
        // keeps in storage of its own.
        (_, Type::Box(inner)) => {
            let i_ll = llvm_ty(program, inner, reg.usize_bits);
            let bid = next_tmp(tmp_id);
            let _ = writeln!(ir, "  %hbs_{bid} = getelementptr {i_ll}, ptr null, i32 1");
            let _ = writeln!(ir, "  %hbn_{bid} = ptrtoint ptr %hbs_{bid} to i64");
            let _ = writeln!(
                ir,
                "  %hbb_{bid} = call ptr @vn2_h_host_malloc(i64 %hbn_{bid})"
            );
            emit_harness_value_into(
                ir,
                program,
                reg,
                val,
                inner,
                &format!("%hbb_{bid}"),
                tmp_id,
                refs,
            );
            let _ = writeln!(ir, "  store ptr %hbb_{bid}, ptr {dst_ptr}");
        }
        (Value::Vector(items), Type::Vector(elem_ty)) => {
            if items.is_empty() {
                let _ = writeln!(ir, "  store %vn2.vec zeroinitializer, ptr {dst_ptr}");
            } else {
                reg.needed_libc = true;
                let e_ll = llvm_ty(program, elem_ty, reg.usize_bits);
                let n = items.len();
                let vid = next_tmp(tmp_id);
                let _ = writeln!(ir, "  %hsp_{vid} = getelementptr {e_ll}, ptr null, i32 1");
                let _ = writeln!(ir, "  %hst_{vid} = ptrtoint ptr %hsp_{vid} to i64");
                let _ = writeln!(ir, "  %hby_{vid} = mul i64 {n}, %hst_{vid}");
                // The host's own storage, which it does not refuse.
                let _ = writeln!(
                    ir,
                    "  %hbuf_{vid} = call ptr @vn2_h_host_malloc(i64 %hby_{vid})"
                );
                for (i, item) in items.iter().enumerate() {
                    let eid = next_tmp(tmp_id);
                    let _ = writeln!(
                        ir,
                        "  %he_{eid} = getelementptr {e_ll}, ptr %hbuf_{vid}, i64 {i}"
                    );
                    emit_harness_value_into(
                        ir,
                        program,
                        reg,
                        item,
                        elem_ty,
                        &format!("%he_{eid}"),
                        tmp_id,
                        refs,
                    );
                }
                let _ = writeln!(
                    ir,
                    "  %hp0_{vid} = getelementptr %vn2.vec, ptr {dst_ptr}, i32 0, i32 0"
                );
                let _ = writeln!(
                    ir,
                    "  %hp1_{vid} = getelementptr %vn2.vec, ptr {dst_ptr}, i32 0, i32 1"
                );
                let _ = writeln!(
                    ir,
                    "  %hp2_{vid} = getelementptr %vn2.vec, ptr {dst_ptr}, i32 0, i32 2"
                );
                let _ = writeln!(ir, "  store ptr %hbuf_{vid}, ptr %hp0_{vid}");
                let _ = writeln!(ir, "  store {u} {n}, ptr %hp1_{vid}");
                let _ = writeln!(ir, "  store {u} {n}, ptr %hp2_{vid}");
            }
        }
        (Value::Map(entries), Type::Map(k_ty, v_ty)) => {
            if entries.is_empty() {
                let _ = writeln!(ir, "  store %vn2.map zeroinitializer, ptr {dst_ptr}");
            } else {
                reg.needed_libc = true;
                let mid = reg.intern_map(k_ty, v_ty);
                let entry_ty = format!("%vn2.map_entry.{mid}");
                let n = entries.len();
                let did = next_tmp(tmp_id);
                let _ = writeln!(
                    ir,
                    "  %msp_{did} = getelementptr {entry_ty}, ptr null, i32 1"
                );
                let _ = writeln!(ir, "  %mst_{did} = ptrtoint ptr %msp_{did} to i64");
                let _ = writeln!(ir, "  %mby_{did} = mul i64 {n}, %mst_{did}");
                let _ = writeln!(
                    ir,
                    "  %mbuf_{did} = call ptr @vn2_h_host_malloc(i64 %mby_{did})"
                );
                for (i, (k, v)) in entries.iter().enumerate() {
                    let eid = next_tmp(tmp_id);
                    let _ = writeln!(
                        ir,
                        "  %me_{eid} = getelementptr {entry_ty}, ptr %mbuf_{did}, i64 {i}"
                    );
                    let _ = writeln!(
                        ir,
                        "  %mk_{eid} = getelementptr {entry_ty}, ptr %me_{eid}, i32 0, i32 0"
                    );
                    let _ = writeln!(
                        ir,
                        "  %mv_{eid} = getelementptr {entry_ty}, ptr %me_{eid}, i32 0, i32 1"
                    );
                    emit_harness_value_into(
                        ir,
                        program,
                        reg,
                        k,
                        k_ty,
                        &format!("%mk_{eid}"),
                        tmp_id,
                        refs,
                    );
                    emit_harness_value_into(
                        ir,
                        program,
                        reg,
                        v,
                        v_ty,
                        &format!("%mv_{eid}"),
                        tmp_id,
                        refs,
                    );
                }
                let _ = writeln!(
                    ir,
                    "  %mp0_{did} = getelementptr %vn2.map, ptr {dst_ptr}, i32 0, i32 0"
                );
                let _ = writeln!(
                    ir,
                    "  %mp1_{did} = getelementptr %vn2.map, ptr {dst_ptr}, i32 0, i32 1"
                );
                let _ = writeln!(
                    ir,
                    "  %mp2_{did} = getelementptr %vn2.map, ptr {dst_ptr}, i32 0, i32 2"
                );
                let _ = writeln!(ir, "  store ptr %mbuf_{did}, ptr %mp0_{did}");
                let _ = writeln!(ir, "  store {u} {n}, ptr %mp1_{did}");
                let _ = writeln!(ir, "  store {u} {n}, ptr %mp2_{did}");
                // A map of more than one leaf is given as a tree where its
                // number of entries is odd, and as a sorted array otherwise,
                // so that the helpers meet both (`harness_holds_as_tree`).
                // The tree is made by the host: its storage is never refused.
                if reg.map_tree.is_some() && harness_holds_as_tree(n) {
                    let _ = writeln!(ir, "  store i1 true, ptr @vn2_h_hosting");
                    let _ = writeln!(
                        ir,
                        "  call fastcc void @vn2_map_branch_{mid}(ptr {dst_ptr})"
                    );
                    let _ = writeln!(ir, "  store i1 false, ptr @vn2_h_hosting");
                }
            }
        }
        // A value of an outcome type that an entry is given or a host
        // answers with: the alternative and its payload, laid out as a
        // capture lays them out.
        (
            Value::Outcome {
                alternative,
                payload,
                ..
            },
            Type::Outcome(oid, _),
        ) => {
            if is_unit_outcome(program, *oid) {
                let _ = writeln!(ir, "  store i32 {alternative}, ptr {dst_ptr}");
            } else {
                let ll = format!("%vn2.outcome.{oid}");
                let _ = writeln!(ir, "  store {ll} zeroinitializer, ptr {dst_ptr}");
                let tid = next_tmp(tmp_id);
                let _ = writeln!(
                    ir,
                    "  %ho_t_{tid} = getelementptr {ll}, ptr {dst_ptr}, i32 0, i32 0"
                );
                let _ = writeln!(ir, "  store i32 {alternative}, ptr %ho_t_{tid}");
                if !payload.is_empty() {
                    let sub_ll = format!("%vn2.outcome.{oid}.a{alternative}");
                    let _ = writeln!(
                        ir,
                        "  %ho_p_{tid} = getelementptr {ll}, ptr {dst_ptr}, i32 0, i32 1"
                    );
                    for (fi, (fval, fparam)) in payload
                        .iter()
                        .zip(&program.outcomes[*oid].alternatives[*alternative].fields)
                        .enumerate()
                    {
                        let fid = next_tmp(tmp_id);
                        let _ = writeln!(
                            ir,
                            "  %hof_{fid} = getelementptr {sub_ll}, ptr %ho_p_{tid}, i32 0, i32 {fi}"
                        );
                        emit_harness_value_into(
                            ir,
                            program,
                            reg,
                            fval,
                            &fparam.ty,
                            &format!("%hof_{fid}"),
                            tmp_id,
                            refs,
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

/// The address of the place that a host names within one of the arguments
/// of `control` ([E-Extern], `Value::within`), in its stub, whose arguments
/// are `%p0`, `%p1`, …. As `oracle::lent_within` takes them, the steps go
/// through the fields of a view to a borrow that it holds, and from there
/// into what the borrow refers to: a step from a place that holds a borrow
/// goes through the borrow. Only an answer that the oracle accepts reaches
/// the native driver, so every step is one that the place has.
fn emit_host_place(
    ir: &mut String,
    program: &Program,
    reg: &mut RuntimeRegistry<'_>,
    control: &Control,
    place: &RuntimePlace,
    tmp_id: &mut usize,
) -> String {
    let u = reg.usize_ty;
    // A borrow is passed as the place itself, and a view by its address.
    let mut at = format!("%p{}", place.var);
    let mut ty = control.parameters[place.var].ty.deref_type().clone();
    // A box is lent, and stepped into, as what it holds ([C1]).
    fn unbox(ir: &mut String, at: &mut String, ty: &mut Type, tmp_id: &mut usize) {
        while let Type::Box(inner) = ty.clone() {
            let id = next_tmp(tmp_id);
            let _ = writeln!(ir, "  %hpx_{id} = load ptr, ptr {at}");
            *at = format!("%hpx_{id}");
            *ty = *inner;
        }
    }
    for step in &place.steps {
        if let Type::Ref(_, referent) = &ty {
            let id = next_tmp(tmp_id);
            at = harness_borrow_target(ir, &at, &ty, u, &format!("%hpr_{id}"));
            ty = (**referent).clone();
        }
        unbox(ir, &mut at, &mut ty, tmp_id);
        let id = next_tmp(tmp_id);
        ty = match (step, &ty) {
            (RuntimeStep::Field(index), Type::Struct(sid, _)) => {
                let _ = writeln!(
                    ir,
                    "  %hpf_{id} = getelementptr %vn2.struct.{sid}, ptr {at}, i32 0, i32 {index}"
                );
                program.structs[*sid].fields[*index].ty.clone()
            }
            (RuntimeStep::VariantField(constructor, index), Type::Variant(vid, _)) => {
                let _ = writeln!(
                    ir,
                    "  %hpp_{id} = getelementptr %vn2.variant.{vid}, ptr {at}, i32 0, i32 1"
                );
                let _ = writeln!(
                    ir,
                    "  %hpf_{id} = getelementptr %vn2.variant.{vid}.c{constructor}, ptr %hpp_{id}, i32 0, i32 {index}"
                );
                program.variants[*vid].constructors[*constructor].fields[*index]
                    .ty
                    .clone()
            }
            (RuntimeStep::Index(index), Type::Vector(element)) => {
                let e_ll = llvm_ty(program, element, reg.usize_bits);
                let _ = writeln!(
                    ir,
                    "  %hpd_{id} = getelementptr %vn2.vec, ptr {at}, i32 0, i32 0"
                );
                let _ = writeln!(ir, "  %hpb_{id} = load ptr, ptr %hpd_{id}");
                let _ = writeln!(
                    ir,
                    "  %hpf_{id} = getelementptr {e_ll}, ptr %hpb_{id}, i64 {index}"
                );
                (**element).clone()
            }
            (RuntimeStep::Range(from, to), Type::String | Type::Vector(_)) => {
                let element = match &ty {
                    Type::Vector(inner) => llvm_ty(program, inner, reg.usize_bits),
                    _ => "i8".into(),
                };
                let length = to - from;
                let _ = writeln!(
                    ir,
                    "  %hp_data_{id} = load ptr, ptr {at}\n  %hp_start_{id} = getelementptr {element}, ptr %hp_data_{id}, i64 {from}\n  %hp_first_{id} = insertvalue %vn2.slice poison, ptr %hp_start_{id}, 0\n  %hp_range_{id} = insertvalue %vn2.slice %hp_first_{id}, {u} {length}, 1"
                );
                harness_slice_header(
                    ir,
                    &format!("%hp_range_{id}"),
                    u,
                    &format!("%hpf_{id}"),
                    ty == Type::String,
                );
                ty
            }
            (RuntimeStep::MapValue(key) | RuntimeStep::MapKey(key), Type::Map(k_ty, v_ty)) => {
                let mid = reg.intern_map(k_ty, v_ty);
                let k_ll = llvm_ty(program, k_ty, reg.usize_bits);
                let _ = writeln!(ir, "  %hpk_{id} = alloca {k_ll}");
                emit_harness_value_into(
                    ir,
                    program,
                    reg,
                    key,
                    k_ty,
                    &format!("%hpk_{id}"),
                    tmp_id,
                    Refs::Nothing,
                );
                if reg.map_tree.is_some() {
                    // The entry of the key, in a tree or an array.
                    let _ = writeln!(
                        ir,
                        "  %hpe_{id} = call fastcc ptr @vn2_map_lookup_{mid}(ptr {at}, ptr %hpk_{id})"
                    );
                } else {
                    let _ = writeln!(ir, "  %hpq_{id} = alloca i1");
                    let _ = writeln!(
                        ir,
                        "  %hpi_{id} = call fastcc {u} @vn2_map_find_{mid}(ptr {at}, ptr %hpk_{id}, ptr %hpq_{id})"
                    );
                    let _ = writeln!(
                        ir,
                        "  %hpd_{id} = getelementptr %vn2.map, ptr {at}, i32 0, i32 0"
                    );
                    let _ = writeln!(ir, "  %hpb_{id} = load ptr, ptr %hpd_{id}");
                    let _ = writeln!(
                        ir,
                        "  %hpe_{id} = getelementptr %vn2.map_entry.{mid}, ptr %hpb_{id}, {u} %hpi_{id}"
                    );
                }
                if needs_drop(program, k_ty) {
                    let ktid = reg.intern_type(k_ty);
                    reg.require_drop(ktid);
                    let _ = writeln!(ir, "  call fastcc void @vn2_drop_{ktid}(ptr %hpk_{id})");
                }
                let (field, ty) = match step {
                    RuntimeStep::MapKey(_) => (0, k_ty),
                    _ => (1, v_ty),
                };
                let _ = writeln!(
                    ir,
                    "  %hpf_{id} = getelementptr %vn2.map_entry.{mid}, ptr %hpe_{id}, i32 0, i32 {field}"
                );
                (**ty).clone()
            }
            (step, ty) => panic!(
                "a host named the step {step:?} within argument {} of `{}`, where the place has the type {ty}",
                place.var, control.name
            ),
        };
        at = format!("%hpf_{id}");
    }
    unbox(ir, &mut at, &mut ty, tmp_id);
    at
}

fn emit_printers(
    out: &mut String,
    program: &Program,
    reg: &RuntimeRegistry<'_>,
    used_print_types: &BTreeSet<usize>,
) {
    let u = reg.usize_ty;
    let _ = writeln!(out, "declare i32 @printf(ptr, ...)");
    let _ = writeln!(out, "declare i32 @fflush(ptr)");
    let _ = writeln!(out, "declare i32 @putchar(i32)");
    let _ = writeln!(out, "declare void @exit(i32)");
    if reg.map_tree.is_some() {
        // A tree of another shape than the helpers keep, found where it is
        // released: the run ends at once, with no end that the oracle gives.
        let _ = writeln!(
            out,
            "@h_fmt_malformed = private unnamed_addr constant [16 x i8] c\"MALFORMED TREE\\0A\\00\"\n\ndefine internal void @vn2_h_malformed() cold noreturn nounwind {{\n  call i32 (ptr, ...) @printf(ptr @h_fmt_malformed)\n  call void @exit(i32 87)\n  unreachable\n}}"
        );
    }
    let _ = writeln!(
        out,
        "@h_fmt_true = private unnamed_addr constant [5 x i8] c\"true\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_false = private unnamed_addr constant [6 x i8] c\"false\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_u64 = private unnamed_addr constant [5 x i8] c\"%llu\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_i64 = private unnamed_addr constant [5 x i8] c\"%lld\\00\""
    );
    // A float is written as the bits of its binary64 form, which
    // `script::parse_native_end` reads back ([E-Float]).
    let _ = writeln!(
        out,
        "@h_fmt_f32 = private unnamed_addr constant [12 x i8] c\"f32x%016llx\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_f64 = private unnamed_addr constant [12 x i8] c\"f64x%016llx\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_sep = private unnamed_addr constant [3 x i8] c\", \\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_map_sep = private unnamed_addr constant [6 x i8] c\" |-> \\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_res = private unnamed_addr constant [8 x i8] c\"%s#%llu\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_rel_line = private unnamed_addr constant [39 x i8] c\"EVENT %s.release(%s#%llu) -> released\\0A\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_s = private unnamed_addr constant [3 x i8] c\"%s\\00\""
    );
    let _ = writeln!(
        out,
        "@h_fmt_host_fail = private unnamed_addr constant [13 x i8] c\"HOST_FAILED\\0A\\00\""
    );
    let _ = writeln!(out);

    // @vn2_print_escaped_str(ptr %s)
    let _ = writeln!(
        out,
        "define internal void @vn2_print_escaped_str(ptr %s) nounwind {{"
    );
    let _ = writeln!(out, "entry:");
    let _ = writeln!(out, "  call i32 @putchar(i32 34)");
    let _ = writeln!(out, "  %v = load %vn2.string, ptr %s");
    let _ = writeln!(out, "  %p = extractvalue %vn2.string %v, 0");
    let _ = writeln!(out, "  %len = extractvalue %vn2.string %v, 1");
    let _ = writeln!(out, "  %i_slot = alloca {u}");
    let _ = writeln!(out, "  store {u} 0, ptr %i_slot");
    let _ = writeln!(out, "  br label %lp");
    let _ = writeln!(out, "lp:");
    let _ = writeln!(out, "  %i = load {u}, ptr %i_slot");
    let _ = writeln!(out, "  %more = icmp ult {u} %i, %len");
    let _ = writeln!(out, "  br i1 %more, label %body, label %done");
    let _ = writeln!(out, "body:");
    let _ = writeln!(out, "  %cp = getelementptr i8, ptr %p, {u} %i");
    let _ = writeln!(out, "  %c8 = load i8, ptr %cp");
    let _ = writeln!(out, "  %c = zext i8 %c8 to i32");
    let _ = writeln!(
        out,
        "  switch i32 %c, label %normal [ i32 34, label %eq i32 92, label %eb i32 10, label %en i32 13, label %er i32 9, label %et ]"
    );
    let _ = writeln!(out, "eq:");
    let _ = writeln!(out, "  call i32 @putchar(i32 92)");
    let _ = writeln!(out, "  call i32 @putchar(i32 34)");
    let _ = writeln!(out, "  br label %inc");
    let _ = writeln!(out, "eb:");
    let _ = writeln!(out, "  call i32 @putchar(i32 92)");
    let _ = writeln!(out, "  call i32 @putchar(i32 92)");
    let _ = writeln!(out, "  br label %inc");
    let _ = writeln!(out, "en:");
    let _ = writeln!(out, "  call i32 @putchar(i32 92)");
    let _ = writeln!(out, "  call i32 @putchar(i32 110)");
    let _ = writeln!(out, "  br label %inc");
    let _ = writeln!(out, "er:");
    let _ = writeln!(out, "  call i32 @putchar(i32 92)");
    let _ = writeln!(out, "  call i32 @putchar(i32 114)");
    let _ = writeln!(out, "  br label %inc");
    let _ = writeln!(out, "et:");
    let _ = writeln!(out, "  call i32 @putchar(i32 92)");
    let _ = writeln!(out, "  call i32 @putchar(i32 116)");
    let _ = writeln!(out, "  br label %inc");
    let _ = writeln!(out, "normal:");
    let _ = writeln!(out, "  call i32 @putchar(i32 %c)");
    let _ = writeln!(out, "  br label %inc");
    let _ = writeln!(out, "inc:");
    let _ = writeln!(out, "  %ni = add {u} %i, 1");
    let _ = writeln!(out, "  store {u} %ni, ptr %i_slot");
    let _ = writeln!(out, "  br label %lp");
    let _ = writeln!(out, "done:");
    let _ = writeln!(out, "  call i32 @putchar(i32 34)");
    let _ = writeln!(out, "  ret void");
    let _ = writeln!(out, "}}\n");

    for &tid in used_print_types {
        let ty = &reg.registered_types[tid];
        let ll = llvm_ty(program, ty, reg.usize_bits);
        let _ = writeln!(
            out,
            "define internal void @vn2_print_val_{tid}(ptr %p) nounwind {{"
        );
        let _ = writeln!(out, "entry:");
        match ty {
            Type::Bool => {
                let _ = writeln!(out, "  %v = load i1, ptr %p");
                let _ = writeln!(
                    out,
                    "  %s = select i1 %v, ptr @h_fmt_true, ptr @h_fmt_false"
                );
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_s, ptr %s)");
            }
            Type::Int(it) => {
                let _ = writeln!(out, "  %v = load {ll}, ptr %p");
                let ext = if it.is_signed() { "sext" } else { "zext" };
                let val64 = if ll == "i64" {
                    "%v".to_string()
                } else {
                    let _ = writeln!(out, "  %v64 = {ext} {ll} %v to i64");
                    "%v64".to_string()
                };
                let fmt = if it.is_signed() {
                    "@h_fmt_i64"
                } else {
                    "@h_fmt_u64"
                };
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr {fmt}, i64 {val64})");
            }
            Type::Float(float_ty) => {
                // Any NaN the machine gave reads back as the one NaN of the
                // core (`Float::from_bits`).
                let (fmt, wide) = match float_ty {
                    FloatType::F32 => {
                        let _ = writeln!(out, "  %v = load float, ptr %p");
                        let _ = writeln!(out, "  %w = fpext float %v to double");
                        ("@h_fmt_f32", "%w")
                    }
                    FloatType::F64 => {
                        let _ = writeln!(out, "  %v = load double, ptr %p");
                        ("@h_fmt_f64", "%v")
                    }
                };
                let _ = writeln!(out, "  %bits = bitcast double {wide} to i64");
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr {fmt}, i64 %bits)");
            }
            Type::String => {
                let _ = writeln!(out, "  call void @vn2_print_escaped_str(ptr %p)");
            }
            Type::Resource(_, rname) => {
                let g = &reg.str_literal_map[rname.as_bytes()];
                let _ = writeln!(out, "  %h = load ptr, ptr %p");
                let _ = writeln!(out, "  %id = ptrtoint ptr %h to i64");
                let _ = writeln!(
                    out,
                    "  call i32 (ptr, ...) @printf(ptr @h_fmt_res, ptr {g}, i64 %id)"
                );
            }
            Type::Struct(sid, sname) => {
                let g = &reg.str_literal_map[sname.as_bytes()];
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_s, ptr {g})");
                let _ = writeln!(out, "  call i32 @putchar(i32 32)");
                let _ = writeln!(out, "  call i32 @putchar(i32 123)");
                for (fi, f) in program.structs[*sid].fields.iter().enumerate() {
                    if fi > 0 {
                        let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                    }
                    let ftid = reg.type_ids[f.ty.deref_type()];
                    let _ = writeln!(
                        out,
                        "  %fp_{fi} = getelementptr {ll}, ptr %p, i32 0, i32 {fi}"
                    );
                    if matches!(f.ty, Type::Ref(_, _)) {
                        let at = harness_borrow_target(
                            out,
                            &format!("%fp_{fi}"),
                            &f.ty,
                            reg.usize_ty,
                            &format!("%fpd_{fi}"),
                        );
                        let _ = writeln!(out, "  call void @vn2_print_val_{ftid}(ptr {at})");
                    } else {
                        let _ = writeln!(out, "  call void @vn2_print_val_{ftid}(ptr %fp_{fi})");
                    }
                }
                let _ = writeln!(out, "  call i32 @putchar(i32 125)");
            }
            Type::Variant(vid, vname) => {
                let vg = &reg.str_literal_map[vname.as_bytes()];
                let unit = is_unit_variant(program, *vid);
                if unit {
                    let _ = writeln!(out, "  %tag = load i32, ptr %p");
                } else {
                    let _ = writeln!(out, "  %tp = getelementptr {ll}, ptr %p, i32 0, i32 0");
                    let _ = writeln!(out, "  %tag = load i32, ptr %tp");
                }
                let mut cases = String::new();
                for k in 0..program.variants[*vid].constructors.len() {
                    let _ = write!(cases, " i32 {k}, label %c_{k}");
                }
                let _ = writeln!(out, "  switch i32 %tag, label %done [ {cases} ]");
                for (k, c) in program.variants[*vid].constructors.iter().enumerate() {
                    let cg = &reg.str_literal_map[c.name.as_bytes()];
                    let _ = writeln!(out, "c_{k}:");
                    let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_s, ptr {vg})");
                    let _ = writeln!(out, "  call i32 @putchar(i32 46)");
                    let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_s, ptr {cg})");
                    if !c.fields.is_empty() {
                        let _ = writeln!(out, "  call i32 @putchar(i32 32)");
                        let _ = writeln!(out, "  call i32 @putchar(i32 123)");
                        let sub_ll = format!("%vn2.variant.{vid}.c{k}");
                        let _ =
                            writeln!(out, "  %pp_{k} = getelementptr {ll}, ptr %p, i32 0, i32 1");
                        for (fi, f) in c.fields.iter().enumerate() {
                            if fi > 0 {
                                let _ =
                                    writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                            }
                            let ftid = reg.type_ids[f.ty.deref_type()];
                            let _ = writeln!(
                                out,
                                "  %cf_{k}_{fi} = getelementptr {sub_ll}, ptr %pp_{k}, i32 0, i32 {fi}"
                            );
                            let _ = writeln!(
                                out,
                                "  call void @vn2_print_val_{ftid}(ptr %cf_{k}_{fi})"
                            );
                        }
                        let _ = writeln!(out, "  call i32 @putchar(i32 125)");
                    }
                    let _ = writeln!(out, "  br label %done");
                }
                let _ = writeln!(out, "done:");
            }
            Type::Outcome(oid, _) => {
                let og = &reg.str_literal_map[b"outcome".as_slice()];
                let unit = is_unit_outcome(program, *oid);
                if unit {
                    let _ = writeln!(out, "  %tag = load i32, ptr %p");
                } else {
                    let _ = writeln!(out, "  %tp = getelementptr {ll}, ptr %p, i32 0, i32 0");
                    let _ = writeln!(out, "  %tag = load i32, ptr %tp");
                }
                let mut cases = String::new();
                for k in 0..program.outcomes[*oid].alternatives.len() {
                    let _ = write!(cases, " i32 {k}, label %a_{k}");
                }
                let _ = writeln!(out, "  switch i32 %tag, label %done [ {cases} ]");
                for (k, a) in program.outcomes[*oid].alternatives.iter().enumerate() {
                    let ag = &reg.str_literal_map[a.name.as_bytes()];
                    let _ = writeln!(out, "a_{k}:");
                    let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_s, ptr {og})");
                    let _ = writeln!(out, "  call i32 @putchar(i32 46)");
                    let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_s, ptr {ag})");
                    let _ = writeln!(out, "  call i32 @putchar(i32 32)");
                    let _ = writeln!(out, "  call i32 @putchar(i32 123)");
                    if !a.fields.is_empty() {
                        let sub_ll = format!("%vn2.outcome.{oid}.a{k}");
                        let _ =
                            writeln!(out, "  %pp_{k} = getelementptr {ll}, ptr %p, i32 0, i32 1");
                        for (fi, f) in a.fields.iter().enumerate() {
                            if fi > 0 {
                                let _ =
                                    writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                            }
                            let ftid = reg.type_ids[f.ty.deref_type()];
                            let _ = writeln!(
                                out,
                                "  %af_{k}_{fi} = getelementptr {sub_ll}, ptr %pp_{k}, i32 0, i32 {fi}"
                            );
                            let _ = writeln!(
                                out,
                                "  call void @vn2_print_val_{ftid}(ptr %af_{k}_{fi})"
                            );
                        }
                    }
                    let _ = writeln!(out, "  call i32 @putchar(i32 125)");
                    let _ = writeln!(out, "  br label %done");
                }
                let _ = writeln!(out, "done:");
            }
            // A box is printed as what it holds, as the oracle writes it.
            Type::Box(inner) => {
                let itid = reg.type_ids[inner.deref_type()];
                let _ = writeln!(out, "  %held = load ptr, ptr %p");
                let _ = writeln!(out, "  call void @vn2_print_val_{itid}(ptr %held)");
            }
            // So is a cell, which is where its value is ([E-Cell]).
            Type::Cell(inner) => {
                let itid = reg.type_ids[inner.deref_type()];
                let _ = writeln!(out, "  call void @vn2_print_val_{itid}(ptr %p)");
            }
            Type::Vector(elem) => {
                let etid = reg.type_ids[elem.deref_type()];
                let e_ll = llvm_ty(program, elem, reg.usize_bits);
                let _ = writeln!(out, "  call i32 @putchar(i32 91)");
                let _ = writeln!(out, "  %v = load %vn2.vec, ptr %p");
                let _ = writeln!(out, "  %data = extractvalue %vn2.vec %v, 0");
                let _ = writeln!(out, "  %len = extractvalue %vn2.vec %v, 1");
                let _ = writeln!(out, "  %i_s = alloca {u}");
                let _ = writeln!(out, "  store {u} 0, ptr %i_s");
                let _ = writeln!(out, "  br label %lp");
                let _ = writeln!(out, "lp:");
                let _ = writeln!(out, "  %i = load {u}, ptr %i_s");
                let _ = writeln!(out, "  %more = icmp ult {u} %i, %len");
                let _ = writeln!(out, "  br i1 %more, label %elem, label %done");
                let _ = writeln!(out, "elem:");
                let _ = writeln!(out, "  %nz = icmp ne {u} %i, 0");
                let _ = writeln!(out, "  br i1 %nz, label %sep, label %pr");
                let _ = writeln!(out, "sep:");
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                let _ = writeln!(out, "  br label %pr");
                let _ = writeln!(out, "pr:");
                let _ = writeln!(out, "  %ep = getelementptr {e_ll}, ptr %data, {u} %i");
                let _ = writeln!(out, "  call void @vn2_print_val_{etid}(ptr %ep)");
                let _ = writeln!(out, "  %ni = add {u} %i, 1");
                let _ = writeln!(out, "  store {u} %ni, ptr %i_s");
                let _ = writeln!(out, "  br label %lp");
                let _ = writeln!(out, "done:");
                let _ = writeln!(out, "  call i32 @putchar(i32 93)");
            }
            Type::Map(k, v) => {
                let ktid = reg.type_ids[k.deref_type()];
                let vtid = reg.type_ids[v.deref_type()];
                let mid = reg.map_ids[&((**k).clone(), (**v).clone())];
                let entry_ty = format!("%vn2.map_entry.{mid}");
                if reg.map_tree.is_some() {
                    // A tree of another shape than the helpers keep prints
                    // as no value, so that the run differs from the
                    // oracle's (oracle section 16.45).
                    let _ = writeln!(
                        out,
                        "  %valid = call fastcc i1 @vn2_map_valid_{mid}(ptr %p)\n  br i1 %valid, label %well, label %malformed\nmalformed:\n  call i32 @putchar(i32 63)\n  ret void\nwell:"
                    );
                }
                let _ = writeln!(out, "  call i32 @putchar(i32 123)");
                let _ = writeln!(out, "  %m = load %vn2.map, ptr %p");
                let _ = writeln!(out, "  %data = extractvalue %vn2.map %m, 0");
                let _ = writeln!(out, "  %len = extractvalue %vn2.map %m, 1");
                let _ = writeln!(out, "  %i_s = alloca {u}");
                let _ = writeln!(out, "  store {u} 0, ptr %i_s");
                let _ = writeln!(out, "  br label %lp");
                let _ = writeln!(out, "lp:");
                let _ = writeln!(out, "  %i = load {u}, ptr %i_s");
                let _ = writeln!(out, "  %more = icmp ult {u} %i, %len");
                let _ = writeln!(out, "  br i1 %more, label %elem, label %done");
                let _ = writeln!(out, "elem:");
                let _ = writeln!(out, "  %nz = icmp ne {u} %i, 0");
                let _ = writeln!(out, "  br i1 %nz, label %sep, label %pr");
                let _ = writeln!(out, "sep:");
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                let _ = writeln!(out, "  br label %pr");
                let _ = writeln!(out, "pr:");
                if reg.map_tree.is_some() {
                    let _ = writeln!(
                        out,
                        "  %ep = call fastcc ptr @vn2_map_entry_at_any_{mid}(ptr %p, {u} %i)"
                    );
                } else {
                    let _ = writeln!(out, "  %ep = getelementptr {entry_ty}, ptr %data, {u} %i");
                }
                let _ = writeln!(
                    out,
                    "  %kp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 0"
                );
                let _ = writeln!(
                    out,
                    "  %vp = getelementptr {entry_ty}, ptr %ep, i32 0, i32 1"
                );
                let _ = writeln!(out, "  call void @vn2_print_val_{ktid}(ptr %kp)");
                let _ = writeln!(out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_map_sep)");
                let _ = writeln!(out, "  call void @vn2_print_val_{vtid}(ptr %vp)");
                let _ = writeln!(out, "  %ni = add {u} %i, 1");
                let _ = writeln!(out, "  store {u} %ni, ptr %i_s");
                let _ = writeln!(out, "  br label %lp");
                let _ = writeln!(out, "done:");
                let _ = writeln!(out, "  call i32 @putchar(i32 125)");
            }
            _ => {}
        }
        let _ = writeln!(out, "  ret void");
        let _ = writeln!(out, "}}\n");
    }
}

fn register_print_type(reg: &mut RuntimeRegistry<'_>, ty: &Type, used: &mut BTreeSet<usize>) {
    let tid = reg.intern_type(ty);
    if !used.insert(tid) {
        return;
    }
    let program = reg.program;
    match ty.deref_type() {
        Type::Resource(_, name) => {
            reg.intern_bytes(name.as_bytes());
        }
        Type::Struct(sid, name) => {
            reg.intern_bytes(name.as_bytes());
            for f in &program.structs[*sid].fields {
                register_print_type(reg, &f.ty, used);
            }
        }
        Type::Variant(vid, name) => {
            reg.intern_bytes(name.as_bytes());
            for c in &program.variants[*vid].constructors {
                reg.intern_bytes(c.name.as_bytes());
                for f in &c.fields {
                    register_print_type(reg, &f.ty, used);
                }
            }
        }
        Type::Outcome(oid, _) => {
            reg.intern_bytes(b"outcome");
            for a in &program.outcomes[*oid].alternatives {
                reg.intern_bytes(a.name.as_bytes());
                for f in &a.fields {
                    register_print_type(reg, &f.ty, used);
                }
            }
        }
        Type::Vector(elem) | Type::Box(elem) | Type::Cell(elem) => {
            register_print_type(reg, elem, used);
        }
        Type::Map(k, v) => {
            reg.intern_map(k, v);
            register_print_type(reg, k, used);
            register_print_type(reg, v, used);
        }
        _ => {}
    }
}

/// Initialize one schedule for this run, including when its predecessor left unused choices.
fn emit_run_choices(
    globals: &mut String,
    main: &mut String,
    kind: &str,
    run: usize,
    choices: &[usize],
) {
    let initial = if choices.is_empty() {
        "zeroinitializer".to_owned()
    } else {
        let len = choices.len();
        let values = choices
            .iter()
            .map(|i| format!("i64 {i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let name = format!("@vn2_{kind}_choices_{run}");
        let _ = writeln!(
            globals,
            "{name} = private constant [{len} x i64] [{values}]"
        );
        format!("{{ ptr {name}, i64 {len} }}")
    };
    let _ = writeln!(
        main,
        "  store %vn2.choices {initial}, ptr @vn2_{kind}_choices"
    );
}

/// Emits a complete runnable LLVM IR program that executes `specs` natively
/// and prints each run's trace and outcome in Villanelle syntax.
pub fn emit_native_harness_llvm(
    program: &Program,
    specs: &[NativeRunSpec],
    usize_bits: u32,
) -> Result<String, String> {
    emit_native_harness_with_frame_refusal(program, specs, usize_bits, None)
}

/// As [`emit_native_harness_llvm`], with an optional refusal of a named
/// call frame. Each run starts with the same grant count. The emitted
/// calls occur after operand evaluation and before the callee starts.
pub fn emit_native_harness_with_frame_refusal(
    program: &Program,
    specs: &[NativeRunSpec],
    usize_bits: u32,
    refusal: Option<&crate::oracle::FrameRefusal>,
) -> Result<String, String> {
    // Compiled code is that of the closed program (section 4.3 of the core).
    let closed = crate::closing::closed(program);
    let program = &*closed;
    if let Some(spec) = specs.iter().find(|spec| {
        program
            .control(&spec.entry)
            .is_some_and(|id| program.controls[id].takes_callable())
    }) {
        return Err(format!(
            "`{}` takes a callable parameter, and is invoked only by a decision or a capture in a defined control ([W14])",
            spec.entry
        ));
    }
    check_symbol_names(program)?;
    let mut reg = RuntimeRegistry::new(program, usize_bits);
    reg.instrumented = true;
    reg.map_tree = Some(HARNESS_MAP_ORDER);
    reg.refused_frame = refusal.map(|frame| frame.callee.clone());
    let term_tys = compute_control_terminate_tys(program);
    let mut body_out = String::new();

    // 1. Named boundaries, functions, and defined controls into `body_out`, sharing `reg`.
    let awaited = defined_await_targets(program).collect::<BTreeSet<_>>();
    emit_await_continuations(&mut body_out, program, &term_tys, usize_bits, &awaited);
    emit_program_bodies(&mut body_out, program, &mut reg, &term_tys, usize_bits)?;

    // 2. Register harness print types & string literals into the SAME `reg`.
    let mut used_print = BTreeSet::new();
    for ctrl in program.controls.iter().filter(|c| !c.takes_callable()) {
        reg.intern_bytes(ctrl.name.as_bytes());
        for p in &ctrl.parameters {
            register_print_type(&mut reg, &p.ty, &mut used_print);
        }
        for a in &ctrl.contract {
            reg.intern_bytes(a.name.as_bytes());
            for f in &a.fields {
                register_print_type(&mut reg, &f.ty, &mut used_print);
            }
        }
    }
    for tty in term_tys.iter().flatten() {
        register_print_type(&mut reg, tty, &mut used_print);
    }
    for res in &program.resources {
        if res.on_fault_release {
            reg.intern_bytes(res.name.as_bytes());
        }
    }
    register_print_type(&mut reg, &Type::String, &mut used_print);

    // 3. Build harness externs & `@main`.
    let mut flat_ctrl_ids: Vec<i64> = Vec::new();
    let mut per_ctrl_answers: HashMap<ControlId, Vec<(usize, &Answer)>> = HashMap::new();
    let mut run_offsets: Vec<(usize, usize)> = Vec::new();
    for spec in specs {
        let start = flat_ctrl_ids.len();
        for (ctrl_name, ans) in &spec.answers {
            let cid = program.control(ctrl_name).expect("known extern control");
            let idx = flat_ctrl_ids.len();
            flat_ctrl_ids.push(cid as i64);
            per_ctrl_answers.entry(cid).or_default().push((idx, ans));
        }
        run_offsets.push((start, flat_ctrl_ids.len()));
    }

    let mut h_tmp = 0usize;
    let mut ext_code = String::new();
    let host_waits = host_wait::targets(program);
    host_wait::emit_support(
        &mut ext_code,
        program,
        &host_waits,
        &reg.stop.hosts,
        usize_bits,
        true,
    );
    root_cancel::emit_support(&mut ext_code, &mut reg, true);
    first::emit_type(&mut ext_code, program);
    let picks_turns = has_await(program) || reg.has_task_sets;
    if picks_turns || !host_waits.is_empty() {
        ext_code.push_str(
            "%vn2.choices = type { ptr, i64 }

define internal ptr @vn2_take_choice(ptr %cursor) {
  %count = getelementptr %vn2.choices, ptr %cursor, i32 0, i32 1
  %left = load i64, ptr %count
  %empty = icmp eq i64 %left, 0
  br i1 %empty, label %exhausted, label %take
exhausted:
  ret ptr null
take:
  %slot = load ptr, ptr %cursor
  %next = getelementptr i64, ptr %slot, i64 1
  %remaining = sub i64 %left, 1
  store ptr %next, ptr %cursor
  store i64 %remaining, ptr %count
  ret ptr %slot
}

",
        );
    }
    if !host_waits.is_empty() {
        host_wait::emit_script_picker(&mut ext_code, &flat_ctrl_ids);
    }
    if picks_turns {
        ext_code.push_str(
            "@vn2_turn_choices = internal global %vn2.choices zeroinitializer

define i64 @vn2_pick_turn(i64 %ready_count) {
  %slot = call ptr @vn2_take_choice(ptr @vn2_turn_choices)
  %empty = icmp eq ptr %slot, null
  br i1 %empty, label %first, label %scripted
first:
  ret i64 0
scripted:
  %choice = load i64, ptr %slot
  ret i64 %choice
}

",
        );
    }
    for res in &program.resources {
        if res.on_fault_release {
            let rg = reg.str_literal_map[res.name.as_bytes()].clone();
            let _ = writeln!(
                ext_code,
                "define void @vn2_release_{}(ptr %h) nounwind {{",
                symbol_name(&res.name)
            );
            let _ = writeln!(ext_code, "entry:");
            let _ = writeln!(ext_code, "  %id = ptrtoint ptr %h to i64");
            let _ = writeln!(
                ext_code,
                "  call i32 (ptr, ...) @printf(ptr @h_fmt_rel_line, ptr {rg}, ptr {rg}, i64 %id)"
            );
            let _ = writeln!(ext_code, "  ret void");
            let _ = writeln!(ext_code, "}}\n");
        }
    }
    if has_emit_builtin(program) {
        let _ = writeln!(
            ext_code,
            "define void @vn2_builtin_emit(ptr %s) nounwind {{"
        );
        let _ = writeln!(ext_code, "entry:");
        let _ = writeln!(
            ext_code,
            "  call i32 (ptr, ...) @printf(ptr @h_fmt_emit_pre)"
        );
        let _ = writeln!(ext_code, "  call void @vn2_print_escaped_str(ptr %s)");
        let _ = writeln!(
            ext_code,
            "  call i32 (ptr, ...) @printf(ptr @h_fmt_emit_suf)"
        );
        let _ = writeln!(ext_code, "  ret void");
        let _ = writeln!(ext_code, "}}\n");
    }

    for (ctrl_id, control) in program.controls.iter().enumerate() {
        if control.body.is_some() {
            continue;
        }
        let mut params = Vec::new();
        for (idx, param) in control.parameters.iter().enumerate() {
            // A slice is given at an address; the stub reads it at `%p`
            // as a vector, the place that it lends from (review RB23).
            let name = if is_slice(&param.ty) {
                format!("%ps{idx}")
            } else {
                format!("%p{idx}")
            };
            params.push(format!(
                "{} {name}",
                c_abi_llvm_ty(program, &param.ty, usize_bits)
            ));
        }
        for (alt_idx, alt) in control.contract.iter().enumerate() {
            for (field_idx, _) in alt.fields.iter().enumerate() {
                params.push(format!("ptr %out_{alt_idx}_{field_idx}"));
            }
        }
        if control.faults {
            params.push("ptr %out_fault".to_string());
        }
        let symbol = format!("vn2_ext_{}", symbol_name(&control.name));
        let definition = text_view_abi::script_body(
            &mut ext_code,
            program,
            control,
            usize_bits,
            &params,
            &symbol,
        );
        let _ = writeln!(
            ext_code,
            "define i32 @{definition}({}) nounwind {{",
            params.join(", ")
        );
        let _ = writeln!(ext_code, "entry:");
        for (idx, param) in control.parameters.iter().enumerate() {
            if is_slice(&param.ty) {
                harness_borrow_target(
                    &mut ext_code,
                    &format!("%ps{idx}"),
                    &param.ty,
                    reg.usize_ty,
                    &format!("%p{idx}"),
                );
            }
        }

        if let Some(op_kind) = checked_arith_kind(&control.name)
            && control.parameters.len() == 2
            && control.contract.len() == 2
            && control.contract[0].fields.len() == 1
            && control.contract[1].fields.is_empty()
            && let Type::Int(res_int_ty) = control.contract[0].fields[0].ty
        {
            let _ = writeln!(ext_code, "  %arith_on = load i1, ptr @use_arith");
            let _ = writeln!(
                ext_code,
                "  br i1 %arith_on, label %do_arith, label %from_script"
            );
            let _ = writeln!(ext_code, "do_arith:");
            let p0_ty = &control.parameters[0].ty;
            let p1_ty = &control.parameters[1].ty;
            let p0_ll = c_abi_llvm_ty(program, p0_ty, usize_bits);
            let p1_ll = c_abi_llvm_ty(program, p1_ty, usize_bits);
            let ext0 = if matches!(p0_ty, Type::Int(t) if t.is_signed()) {
                "sext"
            } else {
                "zext"
            };
            let ext1 = if matches!(p1_ty, Type::Int(t) if t.is_signed()) {
                "sext"
            } else {
                "zext"
            };
            let _ = writeln!(ext_code, "  %a128 = {ext0} {p0_ll} %p0 to i128");
            let _ = writeln!(ext_code, "  %b128 = {ext1} {p1_ll} %p1 to i128");
            if op_kind == "checked_div" || op_kind == "checked_rem" {
                let _ = writeln!(ext_code, "  %z = icmp eq i128 %b128, 0");
                let _ = writeln!(ext_code, "  br i1 %z, label %host_fail, label %div_ok");
                let _ = writeln!(ext_code, "div_ok:");
            }
            let arith_instr = match op_kind {
                "checked_add" => "add",
                "checked_sub" => "sub",
                "checked_mul" => "mul",
                "checked_div" => "sdiv",
                "checked_rem" => "srem",
                _ => unreachable!(),
            };
            let _ = writeln!(ext_code, "  %res128 = {arith_instr} i128 %a128, %b128");
            let usize_max = Int::power_of_two(usize_bits).minus(&Int::from_u64(1));
            let (lo, hi) = res_int_ty.bounds(&usize_max);
            let lo_i128 = lo.to_i128().unwrap();
            let hi_i128 = hi.to_i128().unwrap();
            let _ = writeln!(ext_code, "  %ge_lo = icmp sge i128 %res128, {lo_i128}");
            let _ = writeln!(ext_code, "  %le_hi = icmp sle i128 %res128, {hi_i128}");
            let _ = writeln!(ext_code, "  %fits = and i1 %ge_lo, %le_hi");
            let _ = writeln!(
                ext_code,
                "  br i1 %fits, label %arith_fits, label %arith_fails"
            );
            let _ = writeln!(ext_code, "arith_fits:");
            let res_ll = c_abi_llvm_ty(program, &Type::Int(res_int_ty), usize_bits);
            let _ = writeln!(ext_code, "  %trunc_res = trunc i128 %res128 to {res_ll}");
            let _ = writeln!(ext_code, "  store {res_ll} %trunc_res, ptr %out_0_0");
            let _ = writeln!(ext_code, "  ret i32 0");
            let _ = writeln!(ext_code, "arith_fails:");
            let _ = writeln!(ext_code, "  ret i32 1");
            let _ = writeln!(ext_code, "from_script:");
        }

        let _ = writeln!(ext_code, "  %pos = load i64, ptr @script_pos");
        let _ = writeln!(ext_code, "  %end = load i64, ptr @script_end");
        let _ = writeln!(ext_code, "  %has = icmp slt i64 %pos, %end");
        let _ = writeln!(ext_code, "  br i1 %has, label %dispatch, label %host_fail");
        let _ = writeln!(ext_code, "host_fail:");
        let _ = writeln!(
            ext_code,
            "  call i32 (ptr, ...) @printf(ptr @h_fmt_host_fail)"
        );
        let _ = writeln!(ext_code, "  call void @exit(i32 0)");
        let _ = writeln!(ext_code, "  unreachable");
        let _ = writeln!(ext_code, "dispatch:");
        let answers = per_ctrl_answers
            .get(&ctrl_id)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let mut sw = String::new();
        for (idx, _) in answers {
            let _ = write!(sw, " i64 {idx}, label %ans_{idx}");
        }
        let _ = writeln!(ext_code, "  switch i64 %pos, label %host_fail [ {sw} ]");

        let pure = control.is_pure(program);
        let ctrl_g = reg.str_literal_map[control.name.as_bytes()].clone();
        for (idx, ans) in answers {
            let _ = writeln!(ext_code, "ans_{idx}:");
            let _ = writeln!(ext_code, "  %npos_{idx} = add i64 %pos, 1");
            let _ = writeln!(ext_code, "  store i64 %npos_{idx}, ptr @script_pos");
            // The event holds the arguments as they were at the call, so
            // they are written out before the host writes behind any.
            if !pure {
                let _ = writeln!(
                    ext_code,
                    "  call i32 (ptr, ...) @printf(ptr @h_fmt_ev_hdr, ptr {ctrl_g})"
                );
                for (pi, param) in control.parameters.iter().enumerate() {
                    if pi > 0 {
                        let _ = writeln!(ext_code, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                    }
                    let ptid = reg.type_ids[param.ty.deref_type()];
                    if matches!(param.ty, Type::Ref(_, _)) {
                        // The place itself, a `bool` among the rest.
                        let _ = writeln!(ext_code, "  call void @vn2_print_val_{ptid}(ptr %p{pi})");
                    } else if param.ty == Type::Bool {
                        let id = h_tmp;
                        h_tmp += 1;
                        let _ = writeln!(ext_code, "  %pb_{id} = icmp ne i8 %p{pi}, 0");
                        let _ = writeln!(ext_code, "  %pbt_{id} = alloca i1");
                        let _ = writeln!(ext_code, "  store i1 %pb_{id}, ptr %pbt_{id}");
                        let _ =
                            writeln!(ext_code, "  call void @vn2_print_val_{ptid}(ptr %pbt_{id})");
                    } else if is_c_scalar_by_val(program, &param.ty) {
                        let ll = llvm_ty(program, &param.ty, usize_bits);
                        let id = h_tmp;
                        h_tmp += 1;
                        let _ = writeln!(ext_code, "  %pt_{id} = alloca {ll}");
                        let _ = writeln!(ext_code, "  store {ll} %p{pi}, ptr %pt_{id}");
                        let _ =
                            writeln!(ext_code, "  call void @vn2_print_val_{ptid}(ptr %pt_{id})");
                    } else {
                        // An aggregate, passed by its address.
                        let _ = writeln!(ext_code, "  call void @vn2_print_val_{ptid}(ptr %p{pi})");
                    }
                }
            }
            // [E-Extern]: what the host leaves behind each argument lent
            // exclusively is written there, the value it replaces released,
            // before the borrows of the payload are made. Nothing is written
            // behind a value of kind `must`: the host leaves it as it was.
            for (position, value) in &ans.writes {
                let Type::Ref(BorrowMode::Exclusive, referent) = &control.parameters[*position].ty
                else {
                    panic!("a host writes only behind an argument lent exclusively");
                };
                if program.kind(referent) == Kind::Must {
                    continue;
                }
                let behind = format!("%p{position}");
                if !needs_drop(program, referent) {
                    emit_harness_value_into(
                        &mut ext_code,
                        program,
                        &mut reg,
                        value,
                        referent,
                        &behind,
                        &mut h_tmp,
                        Refs::Nothing,
                    );
                    continue;
                }
                // The new value is made while the old one is still held,
                // so that the two never share an address: a borrow left
                // pointing into the old one does not find the new one there.
                let ll = llvm_ty(program, referent, usize_bits);
                let id = next_tmp(&mut h_tmp);
                let _ = writeln!(ext_code, "  %hwn_{id} = alloca {ll}");
                emit_harness_value_into(
                    &mut ext_code,
                    program,
                    &mut reg,
                    value,
                    referent,
                    &format!("%hwn_{id}"),
                    &mut h_tmp,
                    Refs::Nothing,
                );
                let rtid = reg.intern_type(referent);
                reg.require_drop(rtid);
                let _ = writeln!(
                    ext_code,
                    "  call fastcc void @vn2_drop_{rtid}(ptr {behind})"
                );
                let _ = writeln!(ext_code, "  %hwv_{id} = load {ll}, ptr %hwn_{id}");
                let _ = writeln!(ext_code, "  store {ll} %hwv_{id}, ptr {behind}");
            }
            let tag = match &ans.completion {
                Completion::Fault(message) => {
                    if !control.faults {
                        return Err(format!(
                            "scripted fault for nonfaulting host control `{}`",
                            control.name
                        ));
                    }
                    emit_harness_value_into(
                        &mut ext_code,
                        program,
                        &mut reg,
                        &Value::String(message.clone()),
                        &Type::String,
                        "%out_fault",
                        &mut h_tmp,
                        Refs::Nothing,
                    );
                    if !pure {
                        let label = reg.intern_bytes(b"fault ");
                        let _ = writeln!(
                            ext_code,
                            "  call i32 (ptr, ...) @printf(ptr @h_fmt_ev_mid, ptr {label})"
                        );
                        ext_code.push_str("  call void @vn2_print_escaped_str(ptr %out_fault)\n  call i32 @putchar(i32 10)\n");
                    }
                    -1
                }
                Completion::Returned {
                    alternative,
                    payload,
                } => {
                    let alt_idx = control
                        .contract
                        .iter()
                        .position(|a| a.name == *alternative)
                        .expect("known alternative");
                    let alt = &control.contract[alt_idx];
                    for (fi, (val, field)) in payload.iter().zip(&alt.fields).enumerate() {
                        if field.ty == Type::Bool {
                            let b = matches!(val, Value::Bool(true));
                            let _ = writeln!(
                                ext_code,
                                "  store i8 {}, ptr %out_{alt_idx}_{fi}",
                                i32::from(b)
                            );
                        } else {
                            emit_harness_value_into(
                                &mut ext_code,
                                program,
                                &mut reg,
                                val,
                                &field.ty,
                                &format!("%out_{alt_idx}_{fi}"),
                                &mut h_tmp,
                                Refs::Within(control),
                            );
                        }
                    }
                    if !pure {
                        let alt_g = reg.str_literal_map[alt.name.as_bytes()].clone();
                        let _ = writeln!(
                            ext_code,
                            "  call i32 (ptr, ...) @printf(ptr @h_fmt_ev_mid, ptr {alt_g})"
                        );
                        let _ = writeln!(ext_code, "  call i32 @putchar(i32 32)");
                        let _ = writeln!(ext_code, "  call i32 @putchar(i32 123)");
                        for (fi, field) in alt.fields.iter().enumerate() {
                            if fi > 0 {
                                let _ = writeln!(
                                    ext_code,
                                    "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)"
                                );
                            }
                            let ftid = reg.type_ids[field.ty.deref_type()];
                            let out_p = format!("%out_{alt_idx}_{fi}");
                            if matches!(field.ty, Type::Ref(_, _)) {
                                let id = next_tmp(&mut h_tmp);
                                harness_borrow_target(
                                    &mut ext_code,
                                    &out_p,
                                    &field.ty,
                                    reg.usize_ty,
                                    &format!("%fvp_{id}"),
                                );
                                if *field.ty.deref_type() == Type::Bool {
                                    let _ =
                                        writeln!(ext_code, "  %fb8_{id} = load i8, ptr %fvp_{id}");
                                    let _ =
                                        writeln!(ext_code, "  %fb_{id} = icmp ne i8 %fb8_{id}, 0");
                                    let _ = writeln!(ext_code, "  %fbt_{id} = alloca i1");
                                    let _ =
                                        writeln!(ext_code, "  store i1 %fb_{id}, ptr %fbt_{id}");
                                    let _ = writeln!(
                                        ext_code,
                                        "  call void @vn2_print_val_{ftid}(ptr %fbt_{id})"
                                    );
                                } else {
                                    let _ = writeln!(
                                        ext_code,
                                        "  call void @vn2_print_val_{ftid}(ptr %fvp_{id})"
                                    );
                                }
                            } else if field.ty == Type::Bool {
                                let id = h_tmp;
                                h_tmp += 1;
                                let _ = writeln!(ext_code, "  %fb8_{id} = load i8, ptr {out_p}");
                                let _ = writeln!(ext_code, "  %fb_{id} = icmp ne i8 %fb8_{id}, 0");
                                let _ = writeln!(ext_code, "  %fbt_{id} = alloca i1");
                                let _ = writeln!(ext_code, "  store i1 %fb_{id}, ptr %fbt_{id}");
                                let _ = writeln!(
                                    ext_code,
                                    "  call void @vn2_print_val_{ftid}(ptr %fbt_{id})"
                                );
                            } else {
                                let _ = writeln!(
                                    ext_code,
                                    "  call void @vn2_print_val_{ftid}(ptr {out_p})"
                                );
                            }
                        }
                        let _ = writeln!(ext_code, "  call i32 @putchar(i32 125)");
                        let _ = writeln!(ext_code, "  call i32 @putchar(i32 10)");
                    }
                    alt_idx as i32
                }
            };
            // A host has consumed what it was given by value.
            for (pi, param) in control.parameters.iter().enumerate() {
                if needs_drop(program, &param.ty) {
                    let ptid = reg.intern_type(&param.ty);
                    reg.require_drop(ptid);
                    let _ = writeln!(ext_code, "  call fastcc void @vn2_drop_{ptid}(ptr %p{pi})");
                }
            }
            let _ = writeln!(ext_code, "  ret i32 {tag}");
        }
        let _ = writeln!(ext_code, "}}\n");
    }

    let mut main_out = String::new();
    let _ = writeln!(main_out, "define i32 @main() nounwind {{");
    let _ = writeln!(main_out, "entry:");
    if !reg.cyclic.is_empty() {
        main_out.push_str("  call void @vn2_stack_enter()\n");
    }
    for (run_idx, spec) in specs.iter().enumerate() {
        if reg.has_root_cancel {
            let _ = writeln!(
                main_out,
                "  store i64 0, ptr @vn2_turn_number\n  store i1 false, ptr @vn2_root_cancelled"
            );
            let _ = writeln!(
                main_out,
                "  store i1 {}, ptr @vn2_cancel_scheduled\n  store i64 {}, ptr @vn2_cancel_at",
                spec.cancel_at_turn.is_some(),
                spec.cancel_at_turn.unwrap_or(0)
            );
        }
        if picks_turns {
            emit_run_choices(&mut ext_code, &mut main_out, "turn", run_idx, &spec.turns);
        }
        if !host_waits.is_empty() {
            emit_run_choices(&mut ext_code, &mut main_out, "wait", run_idx, &spec.waiting);
        }
        // The capacity of the run: what its script gives, and never more
        // than `usize.max` ([E-Exhaust]).
        let usize_max = if usize_bits == 32 {
            u64::from(u32::MAX)
        } else {
            u64::MAX
        };
        let capacity = spec.capacity.unwrap_or(usize_max).min(usize_max);
        let _ = writeln!(main_out, "  store i64 {capacity}, ptr @vn2_capacity");
        let (start, end) = run_offsets[run_idx];
        let _ = writeln!(main_out, "  store i64 {start}, ptr @script_pos");
        let _ = writeln!(main_out, "  store i64 {end}, ptr @script_end");
        let _ = writeln!(
            main_out,
            "  store i1 {}, ptr @use_arith",
            if spec.arithmetic { "true" } else { "false" }
        );

        let cid = program.control(&spec.entry).expect("known entry control");
        let control = &program.controls[cid];
        let mut call_args = Vec::new();
        // The places that the run is lent, in the order of `oracle::lent`:
        // one for a parameter of borrow type, one for each borrow of a view.
        // The harness says what stands in each when the run ends `done` or
        // `faulted` (core, section 6.11). `slots` are those of `main` behind
        // the borrows in the arguments, which the harness frees.
        let slots = std::cell::RefCell::new(Vec::new());
        let mut lent_places: Vec<(String, Type)> = Vec::new();
        for (pi, (val, param)) in spec.arguments.iter().zip(&control.parameters).enumerate() {
            if matches!(param.ty, Type::Ref(_, _)) {
                let inner_ll = llvm_ty(program, param.ty.deref_type(), usize_bits);
                let islot = format!("%r{run_idx}_rin_{pi}");
                let _ = writeln!(main_out, "  {islot} = alloca {inner_ll}");
                let _ = writeln!(
                    main_out,
                    "  store {inner_ll} {}, ptr {islot}",
                    if *param.ty.deref_type() == Type::Bool {
                        "false"
                    } else {
                        "zeroinitializer"
                    }
                );
                // A slot made here is behind a borrow in what the
                // parameter borrows (`&~V` of a view `V`), and no place of
                // its own.
                emit_harness_value_into(
                    &mut main_out,
                    program,
                    &mut reg,
                    val,
                    param.ty.deref_type(),
                    &islot,
                    &mut h_tmp,
                    Refs::Slots(&slots),
                );
                lent_places.push((islot.clone(), param.ty.deref_type().clone()));
                if is_slice(&param.ty) {
                    let name = format!("%r{run_idx}_rsl_{pi}");
                    let slice = harness_slice_of(&mut main_out, &islot, reg.usize_ty, &name);
                    call_args.push(format!("%vn2.slice {slice}"));
                } else {
                    call_args.push(format!("ptr {islot}"));
                }
            } else {
                let ll = llvm_ty(program, &param.ty, usize_bits);
                let slot = format!("%r{run_idx}_in_{pi}");
                let _ = writeln!(main_out, "  {slot} = alloca {ll}");
                let _ = writeln!(
                    main_out,
                    "  store {ll} {}, ptr {slot}",
                    if param.ty == Type::Bool {
                        "false"
                    } else {
                        "zeroinitializer"
                    }
                );
                // A view holds no borrow of a view ([W6]), so each slot
                // made for an argument given by value is a place of its
                // own.
                let first = slots.borrow().len();
                emit_harness_value_into(
                    &mut main_out,
                    program,
                    &mut reg,
                    val,
                    &param.ty,
                    &slot,
                    &mut h_tmp,
                    Refs::Slots(&slots),
                );
                lent_places.extend(slots.borrow()[first..].iter().cloned());
                let lr = format!("%r{run_idx}_iv_{pi}");
                let _ = writeln!(main_out, "  {lr} = load {ll}, ptr {slot}");
                call_args.push(format!("{ll} {lr}"));
            }
        }

        for (alt_idx, alt) in control.contract.iter().enumerate() {
            for (field_idx, field) in alt.fields.iter().enumerate() {
                let ll = llvm_ty(program, &field.ty, usize_bits);
                let slot = format!("%r{run_idx}_out_{alt_idx}_{field_idx}");
                let _ = writeln!(main_out, "  {slot} = alloca {ll}");
                let zero = if field.ty == Type::Bool {
                    "false"
                } else {
                    "zeroinitializer"
                };
                let _ = writeln!(main_out, "  store {ll} {zero}, ptr {slot}");
                call_args.push(format!("ptr {slot}"));
            }
        }
        let fault_slot = if control.faults {
            let fs = format!("%r{run_idx}_fault");
            let _ = writeln!(main_out, "  {fs} = alloca %vn2.string");
            let _ = writeln!(main_out, "  store %vn2.string zeroinitializer, ptr {fs}");
            call_args.push(format!("ptr {fs}"));
            Some(fs)
        } else {
            None
        };
        let term_slot = term_tys[cid].as_ref().map(|tty| {
            let ll = llvm_ty(program, tty, usize_bits);
            let ts = format!("%r{run_idx}_term");
            let _ = writeln!(main_out, "  {ts} = alloca {ll}");
            let _ = writeln!(
                main_out,
                "  store {ll} {}, ptr {ts}",
                if *tty == Type::Bool {
                    "false"
                } else {
                    "zeroinitializer"
                }
            );
            call_args.push(format!("ptr {ts}"));
            (ts, tty.clone())
        });

        if control.is_async {
            call_args.push("ptr null".into());
        }
        // A run that ends `exhausted` comes back here from `@vn2_exhaust`,
        // and one that ends `deadlocked` from `@vn2_deadlock`, and the
        // harness goes on with the next run. What the run holds is the
        // harness's now: nothing is released and nothing is counted live
        // ([E-Exhaust], [E-Rest]).
        let _ = writeln!(
            main_out,
            "  %r{run_idx}_jumped = call i32 @_setjmp(ptr @vn2_h_jmp) returns_twice\n  %r{run_idx}_back = icmp ne i32 %r{run_idx}_jumped, 0\n  br i1 %r{run_idx}_back, label %r{run_idx}_exh, label %r{run_idx}_call\nr{run_idx}_exh:\n  %r{run_idx}_rest = icmp eq i32 %r{run_idx}_jumped, 2\n  %r{run_idx}_how = select i1 %r{run_idx}_rest, ptr @h_fmt_deadlocked, ptr @h_fmt_exhausted\n  call i32 (ptr, ...) @printf(ptr %r{run_idx}_how, i32 {run_idx})\n  store i64 0, ptr @vn2_h_live\n  br label %r{run_idx}_next\nr{run_idx}_call:"
        );
        if let Some(refusal) = spec.refusal {
            // The host refuses the request for storage of the run that
            // `refusal` counts from 0, made by the program or by the host's
            // own answers while it runs; the arguments are made before.
            let _ = writeln!(
                main_out,
                "  %r{run_idx}_asked = load i64, ptr @vn2_h_asked\n  %r{run_idx}_refuse = add i64 %r{run_idx}_asked, {refusal}\n  store i64 %r{run_idx}_refuse, ptr @vn2_h_refuse"
            );
        }
        if let Some(frame) = refusal {
            let _ = writeln!(
                main_out,
                "  store i64 {}, ptr @vn2_frame_grants",
                frame.after
            );
            reg.request_frame(&mut main_out, &control.name);
        }
        let tag = format!("%r{run_idx}_tag");
        if reg.takes_limit(cid) {
            let _ = writeln!(
                main_out,
                "  %r{run_idx}_limit = load i64, ptr @vn2_stack_limit"
            );
            call_args.push(format!("i64 %r{run_idx}_limit"));
        }
        let _ = writeln!(
            main_out,
            "  {tag} = call fastcc i32 @vn2_ctrl_{cid}({})",
            call_args.join(", ")
        );

        let end_lbl = format!("r{run_idx}_end");
        // `LEFT n (v̄)` after the end of run `n`: what stands in each place
        // that the run was lent. A run that is lent none writes no such
        // line.
        let mut left_line = String::new();
        if !lent_places.is_empty() {
            let _ = writeln!(
                left_line,
                "  call i32 (ptr, ...) @printf(ptr @h_fmt_left_hdr, i32 {run_idx})"
            );
            for (at, (place, ty)) in lent_places.iter().enumerate() {
                if at > 0 {
                    let _ = writeln!(left_line, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                }
                let tid = reg.type_ids[ty];
                let _ = writeln!(left_line, "  call void @vn2_print_val_{tid}(ptr {place})");
            }
            let _ = writeln!(left_line, "  call i32 @putchar(i32 41)");
            let _ = writeln!(left_line, "  call i32 @putchar(i32 10)");
        }
        let mut sw = String::new();
        for alt_idx in 0..control.contract.len() {
            let _ = write!(sw, " i32 {alt_idx}, label %r{run_idx}_a{alt_idx}");
        }
        if fault_slot.is_some() {
            let _ = write!(sw, " i32 -1, label %r{run_idx}_flt");
        }
        if term_slot.is_some() {
            let _ = write!(sw, " i32 -2, label %r{run_idx}_trm");
        }
        let _ = writeln!(main_out, "  switch i32 {tag}, label %{end_lbl} [ {sw} ]");

        for (alt_idx, alt) in control.contract.iter().enumerate() {
            let _ = writeln!(main_out, "r{run_idx}_a{alt_idx}:");
            let alt_g = reg.str_literal_map[alt.name.as_bytes()].clone();
            let _ = writeln!(
                main_out,
                "  call i32 (ptr, ...) @printf(ptr @h_fmt_done_hdr, i32 {run_idx}, ptr {alt_g})"
            );
            let _ = writeln!(main_out, "  call i32 @putchar(i32 123)");
            for (fi, field) in alt.fields.iter().enumerate() {
                if fi > 0 {
                    let _ = writeln!(main_out, "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)");
                }
                let ftid = reg.type_ids[field.ty.deref_type()];
                let slot = format!("%r{run_idx}_out_{alt_idx}_{fi}");
                if matches!(field.ty, Type::Ref(_, _)) {
                    let dp = harness_borrow_target(
                        &mut main_out,
                        &slot,
                        &field.ty,
                        reg.usize_ty,
                        &format!("%r{run_idx}_dp_{alt_idx}_{fi}"),
                    );
                    let _ = writeln!(main_out, "  call void @vn2_print_val_{ftid}(ptr {dp})");
                } else {
                    let _ = writeln!(main_out, "  call void @vn2_print_val_{ftid}(ptr {slot})");
                }
                if needs_drop(program, &field.ty) {
                    reg.require_drop(ftid);
                    let _ = writeln!(main_out, "  call fastcc void @vn2_drop_{ftid}(ptr {slot})");
                }
            }
            let _ = writeln!(main_out, "  call i32 @putchar(i32 125)");
            let _ = writeln!(main_out, "  call i32 @putchar(i32 10)");
            main_out.push_str(&left_line);
            let _ = writeln!(main_out, "  br label %{end_lbl}");
        }
        if let Some(ref fs) = fault_slot {
            let _ = writeln!(main_out, "r{run_idx}_flt:");
            let _ = writeln!(
                main_out,
                "  call i32 (ptr, ...) @printf(ptr @h_fmt_fault_hdr, i32 {run_idx})"
            );
            let _ = writeln!(main_out, "  call void @vn2_print_escaped_str(ptr {fs})");
            let _ = writeln!(main_out, "  call i32 @putchar(i32 10)");
            let stid = reg.intern_type(&Type::String);
            reg.require_drop(stid);
            let _ = writeln!(main_out, "  call fastcc void @vn2_str_drop(ptr {fs})");
            main_out.push_str(&left_line);
            let _ = writeln!(main_out, "  br label %{end_lbl}");
        }
        if let Some((ref ts, ref tty)) = term_slot {
            let _ = writeln!(main_out, "r{run_idx}_trm:");
            let _ = writeln!(
                main_out,
                "  call i32 (ptr, ...) @printf(ptr @h_fmt_term_hdr, i32 {run_idx})"
            );
            let ttid = reg.type_ids[tty.deref_type()];
            let _ = writeln!(main_out, "  call void @vn2_print_val_{ttid}(ptr {ts})");
            let _ = writeln!(main_out, "  call i32 @putchar(i32 10)");
            let _ = writeln!(main_out, "  br label %{end_lbl}");
        }
        let _ = writeln!(main_out, "{end_lbl}:");
        // The harness frees what it kept: the places it lent to the entry
        // control. Then every allocation of the run has been freed ([R4]),
        // and a count that is not zero is written for the reader of the
        // output.
        for (pi, param) in control.parameters.iter().enumerate() {
            if let Type::Ref(_, inner) = &param.ty
                && needs_drop(program, inner)
            {
                let tid = reg.intern_type(inner);
                reg.require_drop(tid);
                let _ = writeln!(
                    main_out,
                    "  call fastcc void @vn2_drop_{tid}(ptr %r{run_idx}_rin_{pi})"
                );
            }
        }
        // And the slots behind the borrows in its arguments.
        for (slot, ty) in slots.borrow().iter() {
            if needs_drop(program, ty) {
                let tid = reg.intern_type(ty);
                reg.require_drop(tid);
                let _ = writeln!(main_out, "  call fastcc void @vn2_drop_{tid}(ptr {slot})");
            }
        }
        let _ = writeln!(main_out, "  %r{run_idx}_live = load i64, ptr @vn2_h_live");
        let _ = writeln!(
            main_out,
            "  %r{run_idx}_even = icmp eq i64 %r{run_idx}_live, 0"
        );
        let _ = writeln!(
            main_out,
            "  br i1 %r{run_idx}_even, label %r{run_idx}_next, label %r{run_idx}_uneven"
        );
        let _ = writeln!(main_out, "r{run_idx}_uneven:");
        let _ = writeln!(
            main_out,
            "  call i32 (ptr, ...) @printf(ptr @h_fmt_live, i64 %r{run_idx}_live)"
        );
        let _ = writeln!(main_out, "  store i64 0, ptr @vn2_h_live");
        let _ = writeln!(main_out, "  br label %r{run_idx}_next");
        let _ = writeln!(main_out, "r{run_idx}_next:");
        if spec.refusal.is_some() {
            let _ = writeln!(main_out, "  store i64 -1, ptr @vn2_h_refuse");
        }
        // What a run wrote is there if a later run ends the process.
        let _ = writeln!(main_out, "  call i32 @fflush(ptr null)");
    }
    let _ = writeln!(main_out, "  %made = load i64, ptr @vn2_h_made");
    let _ = writeln!(
        main_out,
        "  call i32 (ptr, ...) @printf(ptr @h_fmt_made, i64 %made)"
    );
    let _ = writeln!(main_out, "  %asked = load i64, ptr @vn2_h_asked");
    let _ = writeln!(
        main_out,
        "  call i32 (ptr, ...) @printf(ptr @h_fmt_asked, i64 %asked)"
    );
    let _ = writeln!(main_out, "  ret i32 0");
    let _ = writeln!(main_out, "}}\n");

    let mut out = String::new();
    let _ = writeln!(
        out,
        "; Villanelle v2 Phase 4 native harness (usize_bits = {usize_bits})\n"
    );
    // The harness counts allocations, so the allocator is always declared.
    reg.needed_libc = true;
    emit_type_decls(&mut out, &reg, true);

    let mut helpers = String::new();
    emit_runtime_helpers(&mut helpers, &reg);
    let mut printers = String::new();
    emit_printers(&mut printers, program, &reg, &used_print);

    let mut harness_globals = String::new();
    let _ = writeln!(harness_globals, "@script_pos = internal global i64 0");
    let _ = writeln!(harness_globals, "@script_end = internal global i64 0");
    let _ = writeln!(harness_globals, "@use_arith = internal global i1 false");
    if refusal.is_some() {
        harness_globals.push_str(
            "@vn2_frame_grants = internal global i64 0
define internal fastcc void @vn2_request_frame() nounwind {
entry:
  %left = load i64, ptr @vn2_frame_grants
  %empty = icmp eq i64 %left, 0
  br i1 %empty, label %refused, label %grant
refused:
  call void @vn2_exhaust()
  unreachable
grant:
  %next = sub i64 %left, 1
  store i64 %next, ptr @vn2_frame_grants
  ret void
}
",
        );
    }
    // The instrumented profile ([E-Exhaust]): the capacity of the run, and
    // the place in `@main` where a run that ends `exhausted` comes back to.
    // A buffer of 512 bytes holds a `jmp_buf` of every target the backend
    // is tested on.
    harness_globals.push_str(
        "@vn2_capacity = internal global i64 -1
@vn2_h_jmp = internal global [64 x i64] zeroinitializer, align 16
@h_fmt_exhausted = private unnamed_addr constant [19 x i8] c\"DONE %d exhausted\\0A\\00\"
@h_fmt_deadlocked = private unnamed_addr constant [20 x i8] c\"DONE %d deadlocked\\0A\\00\"
declare i32 @_setjmp(ptr) returns_twice
declare void @_longjmp(ptr, i32) noreturn

define internal void @vn2_exhaust() cold noreturn nounwind {
  call void @_longjmp(ptr @vn2_h_jmp, i32 1)
  unreachable
}

define internal void @vn2_deadlock() cold noreturn nounwind {
  call void @_longjmp(ptr @vn2_h_jmp, i32 2)
  unreachable
}
",
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_ev_hdr = private unnamed_addr constant [10 x i8] c\"EVENT %s(\\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_ev_mid = private unnamed_addr constant [8 x i8] c\") -> %s\\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_done_hdr = private unnamed_addr constant [17 x i8] c\"DONE %d done %s \\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_fault_hdr = private unnamed_addr constant [17 x i8] c\"DONE %d faulted \\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_term_hdr = private unnamed_addr constant [20 x i8] c\"DONE %d terminated \\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_left_hdr = private unnamed_addr constant [10 x i8] c\"LEFT %d (\\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_emit_pre = private unnamed_addr constant [12 x i8] c\"EVENT emit(\\00\""
    );
    let _ = writeln!(
        harness_globals,
        "@h_fmt_emit_suf = private unnamed_addr constant [11 x i8] c\") -> done\\0A\\00\""
    );
    let _ = writeln!(harness_globals);

    out.push_str(&printers);
    out.push_str(&harness_globals);
    out.push_str(&ext_code);
    out.push_str(&body_out);
    out.push_str(&helpers);
    out.push_str(&main_out);
    Ok(loops::hidden(&count_allocations(&out), usize_bits))
}

/// The module `ir` with every allocation counted: the calls of `malloc`,
/// `realloc` and `free` go through functions that keep in `@vn2_h_live` how
/// many allocations are live, in `@vn2_h_made` how many were made, and in
/// `@vn2_h_asked` how many requests for storage compiled code made. `main`
/// reads the first where a run has ended and the others at its end. The
/// request whose number is `@vn2_h_refuse` is refused, as a host may refuse
/// storage ([E-Exhaust], [`NativeRunSpec::refusal`]): it gives a null
/// pointer and makes nothing, and `realloc` keeps the old storage as it
/// was. The host's own values, which the harness makes as arguments and
/// answers, are counted as allocations and are never refused
/// (`@vn2_h_host_malloc`).
fn count_allocations(ir: &str) -> String {
    let mut out = ir
        .replace("call ptr @malloc(", "call ptr @vn2_h_malloc(")
        .replace("call ptr @realloc(", "call ptr @vn2_h_realloc(")
        .replace("call void @free(", "call void @vn2_h_free(");
    out.push_str(
        "@vn2_h_live = internal global i64 0
@vn2_h_made = internal global i64 0
@vn2_h_asked = internal global i64 0
@vn2_h_refuse = internal global i64 -1
@vn2_h_hosting = internal global i1 false
@h_fmt_live = private unnamed_addr constant [11 x i8] c\"LIVE %lld\\0A\\00\"
@h_fmt_made = private unnamed_addr constant [11 x i8] c\"MADE %lld\\0A\\00\"
@h_fmt_asked = private unnamed_addr constant [12 x i8] c\"ASKED %lld\\0A\\00\"

define internal i1 @vn2_h_refused() nounwind {
entry:
  %asked = load i64, ptr @vn2_h_asked
  %next = add i64 %asked, 1
  store i64 %next, ptr @vn2_h_asked
  %refuse = load i64, ptr @vn2_h_refuse
  %refused = icmp eq i64 %asked, %refuse
  ret i1 %refused
}

define internal ptr @vn2_h_malloc(i64 %n) nounwind {
entry:
  %hosting = load i1, ptr @vn2_h_hosting
  br i1 %hosting, label %ask, label %check
check:
  %refused = call i1 @vn2_h_refused()
  br i1 %refused, label %none, label %ask
none:
  ret ptr null
ask:
  %p = call ptr @vn2_h_host_malloc(i64 %n)
  ret ptr %p
}

define internal ptr @vn2_h_host_malloc(i64 %n) nounwind {
entry:
  %p = call ptr @malloc(i64 %n)
  %some = icmp ne ptr %p, null
  %one = zext i1 %some to i64
  %live = load i64, ptr @vn2_h_live
  %next = add i64 %live, %one
  store i64 %next, ptr @vn2_h_live
  %made = load i64, ptr @vn2_h_made
  %more = add i64 %made, %one
  store i64 %more, ptr @vn2_h_made
  ret ptr %p
}

define internal ptr @vn2_h_realloc(ptr %old, i64 %n) nounwind {
entry:
  %refused = call i1 @vn2_h_refused()
  br i1 %refused, label %none, label %ask
none:
  ret ptr null
ask:
  %p = call ptr @realloc(ptr %old, i64 %n)
  %fresh = icmp eq ptr %old, null
  %some = icmp ne ptr %p, null
  %both = and i1 %fresh, %some
  %one = zext i1 %both to i64
  %live = load i64, ptr @vn2_h_live
  %next = add i64 %live, %one
  store i64 %next, ptr @vn2_h_live
  %made = load i64, ptr @vn2_h_made
  %more = add i64 %made, %one
  store i64 %more, ptr @vn2_h_made
  ret ptr %p
}

define internal void @vn2_h_free(ptr %p) nounwind {
entry:
  %some = icmp ne ptr %p, null
  %one = zext i1 %some to i64
  %live = load i64, ptr @vn2_h_live
  %next = sub i64 %live, %one
  store i64 %next, ptr @vn2_h_live
  call void @free(ptr %p)
  ret void
}
",
    );
    out
}

/// The seconds a compiled batch of runs may take. A run of a checked program
/// ends ([K7] with the fuel of the oracle's run), so a batch that takes
/// longer is a difference, and is reported as one.
const NATIVE_SECONDS: u64 = 60;

/// Runs the binary at `bin_path` with its output in the file `out_path`, and
/// ends it after [`NATIVE_SECONDS`].
fn run_with_limit(
    bin_path: &std::path::Path,
    out_path: &std::path::Path,
) -> Result<std::process::ExitStatus, String> {
    let out_file = std::fs::File::create(out_path)
        .map_err(|e| format!("write {}: {e}", out_path.display()))?;
    let mut child = ProcessCommand::new(bin_path)
        .stdin(std::process::Stdio::null())
        .stdout(out_file)
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to run {}: {e}", bin_path.display()))?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(e) => return Err(format!("failed to wait for {}: {e}", bin_path.display())),
        }
        if started.elapsed().as_secs() >= NATIVE_SECONDS {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "native binary did not end in {NATIVE_SECONDS} seconds"
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// What a compiled batch of runs gave.
#[derive(Debug, Default)]
pub struct NativeBatch {
    /// The end and the trace of each run.
    pub runs: Vec<(erased::End, Vec<Event>)>,
    /// What each run left behind the borrows among its arguments, in the
    /// order of [`crate::oracle::lent`]: empty for a run that is lent no
    /// place, and for one that ends otherwise than `done` or `faulted`.
    pub left: Vec<Vec<Value>>,
    /// How many allocations the runs made together.
    pub allocations: u64,
    /// How many requests for storage the harness and the runs made
    /// together, those refused among them.
    pub asked: u64,
}

/// Compiles `program` with `clang -x ir` at optimization level `opt_level`
/// (`0`, `2`, or `3`), executes all `specs` natively in a single process, and
/// returns the `(erased::End, Vec<Event>)` of each run. A run that ends with
/// an allocation it did not free, or that frees more than it allocated, ends
/// `Undefined` ([R4]).
pub fn run_native_batch(
    program: &Program,
    specs: &[NativeRunSpec],
    usize_bits: u32,
    opt_level: u8,
) -> Result<Vec<(erased::End, Vec<Event>)>, String> {
    run_native_counted(program, specs, usize_bits, opt_level).map(|batch| batch.runs)
}

/// As [`run_native_batch`], with the number of allocations the runs made.
pub fn run_native_counted(
    program: &Program,
    specs: &[NativeRunSpec],
    usize_bits: u32,
    opt_level: u8,
) -> Result<NativeBatch, String> {
    if specs.is_empty() {
        return Ok(NativeBatch::default());
    }
    let ir = emit_native_harness_llvm(program, specs, usize_bits)?;
    run_native_ir(program, specs, &ir, opt_level)
}

/// Compiles and runs `ir`, the text that [`emit_native_harness_llvm`] gave
/// for `specs` or a change of it, as [`run_native_counted`] does.
pub fn run_native_ir(
    program: &Program,
    specs: &[NativeRunSpec],
    ir: &str,
    opt_level: u8,
) -> Result<NativeBatch, String> {
    // Compiled code is that of the closed program (section 4.3 of the core).
    let closed = crate::closing::closed(program);
    let program = &*closed;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_dir = std::env::temp_dir();
    let ll_path = tmp_dir.join(format!("vn2_native_{pid}_{id}.ll"));
    let bin_path = tmp_dir.join(format!("vn2_native_{pid}_{id}.bin"));

    std::fs::write(&ll_path, ir).map_err(|e| format!("write {}: {e}", ll_path.display()))?;
    // For looking at what was compiled: `VN2_KEEP_IR` names a directory
    // that gets a copy of the text.
    if let Some(keep) = std::env::var_os("VN2_KEEP_IR") {
        let kept =
            std::path::Path::new(&keep).join(format!("vn2_native_{pid}_{id}_O{opt_level}.ll"));
        let _ = std::fs::write(kept, ir);
    }

    let opt_flag = format!("-O{}", opt_level.min(3));
    let compile = ProcessCommand::new("clang")
        .arg("-x")
        .arg("ir")
        .arg(&ll_path)
        .arg(&opt_flag)
        .arg("-Wno-override-module")
        .arg("-o")
        .arg(&bin_path)
        .output();
    let _ = std::fs::remove_file(&ll_path);

    let compile_out = compile.map_err(|e| format!("failed to invoke clang: {e}"))?;
    if !compile_out.status.success() {
        let _ = std::fs::remove_file(&bin_path);
        return Err(format!(
            "clang {} failed:\n{}\n--- LLVM IR ---\n{ir}",
            opt_flag,
            String::from_utf8_lossy(&compile_out.stderr)
        ));
    }

    let out_path = tmp_dir.join(format!("vn2_native_{pid}_{id}.out"));
    let ran = run_with_limit(&bin_path, &out_path);
    let _ = std::fs::remove_file(&bin_path);
    let written = std::fs::read(&out_path);
    let _ = std::fs::remove_file(&out_path);
    let status = ran?;
    let written = written.map_err(|e| format!("read {}: {e}", out_path.display()))?;
    if !status.success() {
        return Err(format!(
            "native binary exited with {:?} after {} of {} runs",
            status.code(),
            written
                .split(|byte| *byte == b'\n')
                .filter(|line| line.starts_with(b"DONE ") || line == b"HOST_FAILED")
                .count(),
            specs.len()
        ));
    }

    native_results(program, specs, &String::from_utf8_lossy(&written))
}

/// The end and the trace of each run in what a compiled harness wrote, and
/// the allocations it counted.
fn native_results(
    program: &Program,
    specs: &[NativeRunSpec],
    stdout: &str,
) -> Result<NativeBatch, String> {
    let mut results: Vec<(erased::End, Vec<Event>)> = Vec::new();
    // What each run left, and the run of `specs` that each result is of,
    // where its line says so.
    let mut left: Vec<Vec<Value>> = Vec::new();
    let mut run_of: Vec<Option<usize>> = Vec::new();
    let mut current_events = Vec::new();
    let mut allocations = 0;
    let mut asked = 0;

    for line in stdout.lines() {
        if let Some(ev_text) = line.strip_prefix("EVENT ") {
            let ev = script::parse_native_event(program, ev_text)
                .map_err(|e| format!("native event `{ev_text}`: {e}"))?;
            current_events.push(ev);
        } else if let Some(rest) = line.strip_prefix("DONE ") {
            let (idx_str, end_text) = rest
                .split_once(' ')
                .ok_or_else(|| format!("malformed DONE line: {line}"))?;
            let run_idx: usize = idx_str
                .parse()
                .map_err(|_| format!("bad run index in `{line}`"))?;
            let end = script::parse_native_end(program, &specs[run_idx].entry, end_text)
                .map_err(|e| format!("native end `{end_text}`: {e}"))?;
            let events = std::mem::take(&mut current_events);
            results.push((end, events));
            left.push(Vec::new());
            run_of.push(Some(run_idx));
        } else if let Some(rest) = line.strip_prefix("LEFT ") {
            // The places of the run that has just ended.
            let (idx_str, text) = rest
                .split_once(' ')
                .ok_or_else(|| format!("malformed LEFT line: {line}"))?;
            let run_idx: usize = idx_str
                .parse()
                .map_err(|_| format!("bad run index in `{line}`"))?;
            if run_of.last() != Some(&Some(run_idx)) {
                return Err(format!("`{line}` does not follow the end of run {run_idx}"));
            }
            let spec = &specs[run_idx];
            let parameters: Vec<Type> = program
                .control(&spec.entry)
                .map(|cid| {
                    program.controls[cid]
                        .parameters
                        .iter()
                        .map(|parameter| parameter.ty.clone())
                        .collect()
                })
                .unwrap_or_default();
            let places: Vec<Type> = crate::oracle::lent(program, &parameters, &spec.arguments)
                .into_iter()
                .map(|(ty, _)| ty)
                .collect();
            *left.last_mut().expect("a run that ended") =
                script::parse_native_left(program, &places, text)
                    .map_err(|e| format!("native `{line}`: {e}"))?;
        } else if line == "HOST_FAILED" {
            let events = std::mem::take(&mut current_events);
            results.push((
                erased::End::HostFailed("native script exhausted or mismatched".to_string()),
                events,
            ));
            left.push(Vec::new());
            run_of.push(None);
        } else if let Some(count) = line.strip_prefix("LIVE ") {
            // The count of the run that has just ended.
            let run = results
                .last_mut()
                .ok_or_else(|| format!("`{line}` before the end of a run"))?;
            run.0 = erased::End::Undefined(format!(
                "the run ended as `{}` with {count} allocations live",
                run.0
            ));
        } else if let Some(count) = line.strip_prefix("MADE ") {
            allocations = count
                .parse()
                .map_err(|_| format!("bad count in `{line}`"))?;
        } else if let Some(count) = line.strip_prefix("ASKED ") {
            asked = count
                .parse()
                .map_err(|_| format!("bad count in `{line}`"))?;
        }
    }

    // A run that is held to what it leaves ([`NativeRunSpec::leaves`]) and
    // leaves another list did what no execution of the program does (core,
    // section 6.11). The values are compared as the ends are, as written.
    for (((end, _), run), left) in results.iter_mut().zip(&run_of).zip(&left) {
        let Some(stated) = run.and_then(|run| specs[run].leaves.as_ref()) else {
            continue;
        };
        if !matches!(end, erased::End::Done { .. } | erased::End::Faulted(_)) {
            continue;
        }
        let (left, stated) = (crate::oracle::list(left), crate::oracle::list(stated));
        if left != stated {
            *end = erased::End::Undefined(format!(
                "the run ended as `{end}` and leaves ({left}) behind its borrowed arguments, where ({stated}) is to be left"
            ));
        }
    }

    Ok(NativeBatch {
        runs: results,
        left,
        allocations,
        asked,
    })
}
