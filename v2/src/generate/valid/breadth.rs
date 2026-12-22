//! The forms of phase 5 that the corpus uses, in generated programs
//! (`vn2 fuzz --slice 5`): the limits of an integer type ([E-Limit]), the
//! checked arithmetic of the prelude (section 6.6) and the equality of two
//! values of data ([E-Compare]).
//!
//! Each feature has its own draws within slice 5, so that the programs of
//! slices 1 to 4 are the programs they were. Slice 5 takes the seeds of
//! slice 4, but a statement of phase 5 is among the choices of every
//! statement, so its programs are others from the first statement on.
//!
//! - A limit `τ.min` or `τ.max` is an atom of an integer expression. Those
//!   of the fixed widths are constants; `usize.max` is `2³² - 1` on a 32-bit
//!   target and `2⁶⁴ - 1` on a 64-bit one, so its interval is the two and
//!   what lies between, and an operator takes it only where the result is a
//!   value on every target ([A2]): `usize.max mod 9`, not `usize.max - 1`.
//! - `d : Δ checked_add(a, b) ▸ sum {v} │ overflow` decides on the operation.
//!   Its first alternative gives the result: the checker knows `v = a + b`
//!   and `v = a - b` of a sum and a difference, and the type alone of a
//!   product and a quotient. It knows nothing on `overflow`, so that
//!   alternative is always taken to be reachable, and the first one is not
//!   only where the result lies outside the type. A divisor is known not to
//!   be zero ([P3]).
//! - `p = q` and `p ≠ q` compare two places of one type whose components all
//!   compare ([C1]): a string, a struct or a variant, two places where there
//!   are two of the type. Both are read and stay where they are, and a
//!   borrow name is compared as what it refers to. Its truth is unknown, so it
//!   stands where a Boolean may have either value: a test, a Boolean bound
//!   to a name, an argument.
//! - An interpolation can stand wherever a string is constructed. String
//!   and integer places that it reads remain live ([E-Text]).
//! - In the programs that `Generator.changes` names, a copy of a map is bound
//!   and changed: inserts, removals of keys that it holds, `pop_first` and
//!   seeks by position (`changes.rs`).
//! - In the programs that `Generator.moves` names, elements of a vector are
//!   exchanged and moved, `swap` and `slide` (`moves.rs`).
//! - In the programs that `Generator.slices` names, a slice `&p[a..b]` of a
//!   vector is bound to a name (`slices.rs`).

use super::{
    CallMode, Command, Env, Expr, Generator, IntType, Know, MAX_HISTORIES, POS, Range, Selector,
    Type, Val, add, fit_range, name, subtract, value_range,
};
use crate::syntax::Binary;

/// The four operations of checked arithmetic, with the name of the
/// alternative that gives the result.
const CHECKED: [(&str, &str); 4] = [
    ("checked_add", "sum"),
    ("checked_sub", "difference"),
    ("checked_mul", "product"),
    ("checked_div", "quotient"),
];

/// The integer type and the end that `base.field` names, where it is a limit
/// `τ.min` or `τ.max`. No name of a generated program is that of a type.
pub(super) fn limit_of(base: &Expr, field: &str) -> Option<(IntType, bool)> {
    let Expr::Name(ty) = base else {
        return None;
    };
    let max = match field {
        "max" => true,
        "min" => false,
        _ => return None,
    };
    Some((IntType::from_name(ty)?, max))
}

/// What is known of a limit ([E-Limit]): a constant, but for `usize.max`,
/// which lies between its values on the two targets.
pub(super) fn limit_val(ty: IntType, max: bool) -> Val {
    let range = value_range(ty);
    match (ty, max) {
        (IntType::Usize, true) => {
            let least = fit_range(IntType::Usize).hi;
            Val {
                flow: Range::new(least, range.hi),
                declared: Range::new(least, range.hi),
                constant: None,
            }
        }
        (_, true) => Val::constant(range.hi),
        (_, false) => Val::constant(range.lo),
    }
}

impl Generator<'_> {
    /// `τ.min` or `τ.max`.
    pub(super) fn limit_atom(&mut self, ty: IntType) -> Expr {
        let field = if self.wide.chance(1, 2) { "max" } else { "min" };
        Expr::Field(Box::new(name(ty.name())), field.to_string())
    }

    /// A statement of phase 5, or `false` where none could be written. The
    /// elements of a vector may be moved before it (`moves.rs`).
    pub(super) fn breadth_step(&mut self, selector: &Selector, running: &[usize]) -> bool {
        if self.moves && self.turns.chance(2, 3) && self.move_elements(selector, running) {
            let running = self.running(selector);
            if !running.is_empty() && self.scope().live.len() < MAX_HISTORIES {
                self.breadth_form(selector, &running);
            }
            return true;
        }
        self.breadth_form(selector, running)
    }

    /// One of the forms of phase 5, or `false` where none could be written.
    fn breadth_form(&mut self, selector: &Selector, running: &[usize]) -> bool {
        if self.float_slices
            && self.float_cuts.chance(1, 4)
            && self.bind_float_slice(selector, running)
        {
            return true;
        }
        if self.slices && self.cuts.chance(1, 3) && self.bind_slice(selector, running) {
            return true;
        }
        if self.byte_views && self.octets.chance(1, 3) && self.byte_step(selector, running) {
            return true;
        }
        if let Some(shared) = self.shared
            && self.shares.chance(1, 2)
        {
            if self.asynchronous && self.cell_tasks.chance(1, 2) && self.stoppable(running) {
                return self.lend_cell(shared, selector);
            }
            self.cell_step(shared, selector, running);
            return true;
        }
        if let Some(promised) = self.promised
            && self.promises.chance(1, 2)
        {
            self.promise_step(promised, selector, running);
            return true;
        }
        if let Some(firsts) = self.firsts
            && self.races.chance(1, 2)
            && self.first_step(firsts, selector, running)
        {
            return true;
        }
        if let Some(view) = self.view
            && self.view_draws.chance(1, 3)
            && self.read_view(view, selector, running)
        {
            return true;
        }
        if self.changes && self.edits.chance(2, 3) && self.change_map(selector, running) {
            return true;
        }
        if self.floats && self.fractions.chance(1, 3) {
            return self.float_step(selector, running);
        }
        if let Some(tree) = self.tree
            && self.wide.chance(1, 3)
        {
            self.boxed_step(tree, selector, running);
            return true;
        }
        self.checked_op(selector, running)
    }

    /// `d : Δ checked_op(a, b) ▸ first {v} │ overflow`.
    fn checked_op(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let env = self.running_env(running);
        let ty = *self.wide.pick(&self.palette);
        let which = self.wide.index(CHECKED.len());
        let (operation, first) = CHECKED[which];
        let left = self.gen_int(&env, ty, 2).0;
        let right = if operation == "checked_div" {
            let fit = fit_range(ty);
            let divisor = if ty.is_signed() && self.wide.chance(1, 3) {
                Range::new(fit.lo, -1)
            } else {
                Range::new(1, fit.hi)
            };
            match self.gen_int_in(&env, ty, divisor) {
                Some((expr, _)) => expr,
                None => return false,
            }
        } else {
            self.gen_int(&env, ty, 2).0
        };
        // Operands that are literals alone are `u32` ([C1]).
        let lib = self.lib();
        if ty != IntType::U32
            && lib.anchor(&left, &env).is_none()
            && lib.anchor(&right, &env).is_none()
        {
            return false;
        }
        // What each history knows of the result where it fits the type.
        let mut outcomes = Vec::new();
        for &index in running {
            let here = &self.scope().live[index].env;
            let (Some(a), Some(b)) = (lib.int(&left, here, None), lib.int(&right, here, None))
            else {
                return false;
            };
            let flow = match operation {
                "checked_add" => add(a.flow, b.flow),
                "checked_sub" => subtract(a.flow, b.flow),
                _ => Range::ALL,
            };
            // A result of `usize` past 32 bits lies within the type on a
            // 64-bit target only, and is no literal of it ([A2]).
            let flow = if ty == IntType::Usize && flow.hi > fit_range(ty).hi {
                Range::new(0, POS)
            } else {
                flow
            };
            let first_env = (!flow.meet(value_range(ty)).is_empty()).then(|| here.clone());
            outcomes.push((first_env, flow, here.clone()));
        }
        let value = self.fresh("v");
        let site = self.fresh("d");
        self.push(
            selector,
            Command::Decide {
                site: site.clone(),
                mode: CallMode::Sync,
                operation: operation.to_string(),
                arguments: vec![left, right],
                arms: vec![
                    super::data::arm(first, &[&value]),
                    super::data::arm("overflow", &[]),
                ],
            },
        );
        let outcomes = outcomes
            .into_iter()
            .map(|(first_env, flow, overflow_env)| {
                let first_env = first_env.map(|mut env| {
                    let know = Know::Int(Val::value(ty, flow));
                    env.insert(value.clone(), self.slot(&Type::Int(ty), false, know));
                    env
                });
                vec![first_env, Some(overflow_env)]
            })
            .collect();
        self.split(selector, running, &site, &[first, "overflow"], outcomes);
        true
    }

    /// Build a string at an ordinary data-expression site. A join can observe
    /// a live integer or string without moving it. Use at most one string
    /// place per join so loops can extend their strings without doubling them.
    pub(super) fn string_expression(&mut self, ctx: &super::Ctx, literal: String) -> Expr {
        let Some(draws) = self.text_draws.as_mut() else {
            return Expr::String(literal);
        };
        if !draws.chance(1, 2) {
            return Expr::String(literal);
        }
        let mut available: Vec<_> = ctx
            .env
            .iter()
            .filter(|(name, slot)| {
                !slot.gone
                    && slot.lent.is_none()
                    && !ctx.lent.contains(*name)
                    && matches!(slot.ty, Type::String | Type::Int(_))
            })
            .collect();
        let count = draws.index(6);
        let mut parts = Vec::with_capacity(count);
        for _ in 0..count {
            let part = if !available.is_empty() && draws.chance(1, 2) {
                let (variable, slot) = *draws.pick(&available);
                if slot.ty == Type::String {
                    available.retain(|(_, slot)| slot.ty != Type::String);
                }
                name(variable)
            } else if draws.chance(1, 2) {
                let ty = *draws.pick(&IntType::ALL);
                if draws.chance(1, 2) {
                    let end = if draws.chance(1, 2) { "min" } else { "max" };
                    Expr::Field(Box::new(name(ty.name())), end.to_string())
                } else {
                    let low = if ty.is_signed() { -16 } else { 0 };
                    Expr::Call(ty.name().into(), vec![super::int(draws.range(low, 16))])
                }
            } else {
                let text = *draws.pick(&[literal.as_str(), "", "é", " {x} ", "→"]);
                Expr::String(text.to_owned())
            };
            parts.push(part);
        }
        Expr::Call("$text_join".into(), parts)
    }

    /// `p = q` or `p ≠ q` for two places of one type of data whose
    /// components all compare, where `env` has such places.
    pub(super) fn data_equality(&mut self, env: &Env) -> Option<Expr> {
        let spots = self.places(env, &|ty| !ty.is_scalar() && self.types.comparable(ty));
        if spots.is_empty() {
            return None;
        }
        let left = self.wide.pick(&spots).clone();
        let others: Vec<Expr> = spots
            .iter()
            .filter(|spot| spot.ty == left.ty && spot.expr.to_string() != left.expr.to_string())
            .map(|spot| spot.expr.clone())
            .collect();
        // A place compared with itself now and then, where it is the only
        // one of its type most often.
        let right = if others.is_empty() || self.wide.chance(1, 8) {
            left.expr.clone()
        } else {
            self.wide.pick(&others).clone()
        };
        let operator = if self.wide.chance(1, 2) {
            Binary::Equal
        } else {
            Binary::NotEqual
        };
        Some(Expr::Binary(operator, Box::new(left.expr), Box::new(right)))
    }
}
