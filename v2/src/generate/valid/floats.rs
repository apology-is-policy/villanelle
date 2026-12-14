//! The floats of phase 5 in generated programs (`vn2 fuzz --slice 5`):
//! values of `f32` and `f64` ([E-Float]), their arithmetic, comparisons and
//! conversions, `Δ total_order(a, b)`, and the conversion of a float to an
//! integer decided by `Δ τ(x)` (section 6.6).
//!
//! They are written in half of the programs that have the numbers of phase
//! 5 (`numbers.rs`): `Generator.floats` says which, and every choice of a
//! float, of its type and of its form comes from a random source of its own,
//! `Generator.fractions`. A program in which no float is chosen draws
//! nothing more from the other sources, so it is the program it was before
//! floats were written, and so are the explanations of its mutants in
//! `tests/audit/slice5.txt`.
//!
//! A float is opaque to the fact logic ([S3], [I6]). The generator knows
//! nothing of its value (`Know::Opaque`) and nothing of a comparison of two
//! floats, which is a symbol even where it compares a value with itself
//! (`x = x` is false of a NaN). Float arithmetic asks for nothing
//! ([E-Float]: it is total); an integer converted to a float is evaluated
//! with the obligations of its own type. Every alternative of a decision on
//! floats is taken to be reachable: the checker knows nothing of `before`,
//! `equal` and `after`, nor of `truncated` and `outside`, and the value that
//! `truncated` gives lies in its type ([A9]).
//!
//! A float enters a program as the type of a name, a parameter or a payload
//! field (`Generator::value_type`), including the parameters and results of
//! some pure functions. Vectors, map values and named data fields may hold
//! floats, function types take and give them and lambdas capture them. A
//! float place may be lent shared, or exclusively when writable. Where the
//! program has conditionals, a float expression may be one
//! (`Generator.float_conditionals`, drawn from `float_choices`), and where
//! it has slices, a fresh vector of floats may be sliced and read
//! (`slices.rs`); its view may borrow floats (`views.rs`), and its boxed
//! tree hold float leaves (`boxes.rs`). Map keys still receive the earlier
//! types. Literals alone are `f64` ([C1]); a name,
//! a conversion or the result of a function gives a term the type `f32`.

use super::{
    Binary, CallMode, Command, Env, Expr, Generator, IntType, Know, Lib, Range, Selector, Tri,
    Type, Unary, Val, bin, name,
};
use crate::typed::FloatType;

/// Literals of `f64`: small and exact ones, an inexact one, a value past the
/// significand of `f32` and one past that of `f64`, one near the greatest
/// value and a subnormal one.
const F64_LITERALS: [&str; 12] = [
    "0.0",
    "1.0",
    "0.5",
    "2.5",
    "0.1",
    "100.0",
    "3.0e-5",
    "1.0e10",
    "16777217.0",
    "9007199254740993.0",
    "1.0e300",
    "5.0e-324",
];

/// Literals of `f32`, each a finite value of it.
const F32_LITERALS: [&str; 11] = [
    "0.0",
    "1.0",
    "0.5",
    "2.5",
    "0.1",
    "100.0",
    "3.0e-5",
    "1.0e10",
    "16777217.0",
    "3.0e38",
    "1.0e-45",
];

/// The alternatives of `total_order` (section 6.6).
const ORDER: [&str; 3] = ["before", "equal", "after"];

fn literals(ty: FloatType) -> &'static [&'static str] {
    match ty {
        FloatType::F32 => &F32_LITERALS,
        FloatType::F64 => &F64_LITERALS,
    }
}

fn other(ty: FloatType) -> FloatType {
    match ty {
        FloatType::F32 => FloatType::F64,
        FloatType::F64 => FloatType::F32,
    }
}

impl Lib<'_> {
    /// Whether `expr` is a float expression whose obligations hold on `env`,
    /// as [`Lib::int`] asks them of an integer, and its type where a name or
    /// a conversion gives it one: `Some(None)` for literals alone, which take
    /// the type of their place ([C1]).
    pub(super) fn float(
        &self,
        expr: &Expr,
        env: &Env,
        evaluated: bool,
    ) -> Option<Option<FloatType>> {
        match expr {
            Expr::Float(_) => Some(None),
            Expr::Name(name) => {
                let slot = env.get(name)?;
                match slot.ty.deref_type() {
                    Type::Float(ty) if !slot.gone => Some(Some(*ty)),
                    _ => None,
                }
            }
            Expr::Unary(Unary::Negate, inner) => self.float(inner, env, evaluated),
            // [E-Cond], [C1], [P7]: the condition is evaluated, and each
            // branch where the condition chooses it; the branches have one
            // type, which a literal takes.
            // A select evaluates both branches wherever it is ([E-Select]).
            Expr::Cond(choice, condition, chosen, other) => {
                self.boolean(condition, env, evaluated)?;
                let then = self.branch_env(*choice, condition, true, env);
                let otherwise = self.branch_env(*choice, condition, false, env);
                let a = self.float(chosen, &then, evaluated)?;
                let b = self.float(other, &otherwise, evaluated)?;
                match (a, b) {
                    (Some(x), Some(y)) if x != y => None,
                    _ => Some(a.or(b)),
                }
            }
            Expr::Binary(
                Binary::Add | Binary::Subtract | Binary::Multiply | Binary::Divide,
                left,
                right,
            ) => {
                let a = self.float(left, env, evaluated)?;
                let b = self.float(right, env, evaluated)?;
                match (a, b) {
                    (Some(x), Some(y)) if x != y => None,
                    _ => Some(a.or(b)),
                }
            }
            Expr::Call(function, arguments) if let Some(sig) = self.function(function) => {
                let Type::Float(ty) = sig.result else {
                    return None;
                };
                self.bind_arguments(sig, arguments, env, evaluated)?;
                Some(Some(ty))
            }
            // [E-Float]: `τ(e)` of a float, or of an integer evaluated at its
            // own type.
            Expr::Call(function, arguments) => {
                let target = FloatType::from_name(function)?;
                let [operand] = arguments.as_slice() else {
                    return None;
                };
                if self.float(operand, env, evaluated).is_none() {
                    let ty = self.anchor(operand, env).unwrap_or(IntType::U32);
                    self.int(operand, env, evaluated.then_some(ty))?;
                }
                Some(Some(target))
            }
            _ => None,
        }
    }

    /// What is known of a comparison of two floats ([E-Float]): nothing,
    /// where its operands are floats of one type whose obligations hold.
    /// `None` where it compares no float.
    pub(super) fn float_comparison(
        &self,
        left: &Expr,
        right: &Expr,
        env: &Env,
        evaluated: bool,
    ) -> Option<Option<Tri>> {
        if self.float(left, env, false).is_none() && self.float(right, env, false).is_none() {
            return None;
        }
        let known = match (
            self.float(left, env, evaluated),
            self.float(right, env, evaluated),
        ) {
            (Some(Some(a)), Some(Some(b))) if a != b => None,
            (Some(_), Some(_)) => Some(Tri::Unknown),
            _ => None,
        };
        Some(known)
    }
}

impl Generator<'_> {
    /// `f64` two times in three, `f32` otherwise.
    pub(super) fn float_type(&mut self) -> FloatType {
        if self.fractions.chance(2, 3) {
            FloatType::F64
        } else {
            FloatType::F32
        }
    }

    /// A float expression of `ty` whose obligations hold on `env`.
    pub(super) fn gen_float(&mut self, env: &Env, ty: FloatType, depth: u8) -> Expr {
        let expr = self.propose_float(env, ty, depth);
        // Literals alone are `f64` ([C1]); a conversion makes them `f32`.
        if ty == FloatType::F32 && self.lib().float(&expr, env, false) == Some(None) {
            return Expr::Call(ty.name().to_string(), vec![expr]);
        }
        expr
    }

    fn float_atom(&mut self, env: &Env, ty: FloatType) -> Expr {
        let names = self.readable(env, &Type::Float(ty));
        if !names.is_empty() && self.fractions.chance(2, 3) {
            name(self.fractions.pick(&names))
        } else {
            Expr::Float(self.fractions.pick(literals(ty)).to_string())
        }
    }

    fn propose_float(&mut self, env: &Env, ty: FloatType, depth: u8) -> Expr {
        if depth == 0 || self.fractions.chance(1, 4) {
            return self.float_atom(env, ty);
        }
        if self.float_conditionals && self.float_choices.chance(1, 6) {
            return self.float_conditional(env, ty, depth);
        }
        if self.float_calls
            && self
                .functions
                .iter()
                .any(|sig| sig.result == Type::Float(ty))
            && self.fractions.chance(1, 4)
            && let Some(call) = self.call(env, &Type::Float(ty), depth)
        {
            return call;
        }
        match self.fractions.below(8) {
            0..=3 => {
                let operator = *self.fractions.pick(&[
                    Binary::Add,
                    Binary::Subtract,
                    Binary::Multiply,
                    Binary::Divide,
                ]);
                let left = self.propose_float(env, ty, depth - 1);
                let right = self.propose_float(env, ty, depth - 1);
                bin(operator, left, right)
            }
            4 => Expr::Unary(
                Unary::Negate,
                Box::new(self.propose_float(env, ty, depth - 1)),
            ),
            5 | 6 => {
                let operand = self.integer_operand(env, depth - 1);
                Expr::Call(ty.name().to_string(), vec![operand])
            }
            _ => {
                // From the other float type: an expression that has that
                // type of its own, so that no literal of it is read as one
                // of `ty`.
                let source = other(ty);
                let inner = self.gen_float(env, source, depth - 1);
                if self.lib().float(&inner, env, false) == Some(Some(source)) {
                    Expr::Call(ty.name().to_string(), vec![inner])
                } else {
                    self.float_atom(env, ty)
                }
            }
        }
    }

    /// `? c → a │ b` of the float type `ty`, each branch drawn on the
    /// history that the condition chooses it on (`conditionals.rs`).
    fn float_conditional(&mut self, env: &Env, ty: FloatType, depth: u8) -> Expr {
        let choice = self.choice();
        let condition = self.gen_bool(env, depth - 1).0;
        let lib = self.lib();
        let then = lib.branch_env(choice, &condition, true, env);
        let otherwise = lib.branch_env(choice, &condition, false, env);
        let chosen = self.propose_float(&then, ty, depth - 1);
        let other = self.propose_float(&otherwise, ty, depth - 1);
        Expr::Cond(
            choice,
            Box::new(condition),
            Box::new(chosen),
            Box::new(other),
        )
    }

    /// An integer to convert to a float, of the type of a name most often;
    /// literals alone are `u32` ([C1]).
    fn integer_operand(&mut self, env: &Env, depth: u8) -> Expr {
        let typed: Vec<IntType> = env
            .values()
            .filter(|slot| !slot.gone)
            .filter_map(|slot| match slot.ty.deref_type() {
                Type::Int(ty) => Some(*ty),
                _ => None,
            })
            .collect();
        let ty = if !typed.is_empty() && self.fractions.chance(3, 4) {
            *self.fractions.pick(&typed)
        } else {
            *self.fractions.pick(&IntType::ALL)
        };
        let (expr, _) = self.gen_int(env, ty, depth.min(2));
        if ty != IntType::U32 && self.lib().anchor(&expr, env).is_none() {
            return self.gen_int(&Env::new(), IntType::U32, 1).0;
        }
        expr
    }

    /// A comparison of two floats, of the type of a name where there is one,
    /// or `None`, most often where there is none.
    pub(super) fn compare_floats(&mut self, env: &Env, depth: u8) -> Option<Expr> {
        let typed: Vec<FloatType> = env
            .values()
            .filter(|slot| !slot.gone)
            .filter_map(|slot| match slot.ty.deref_type() {
                Type::Float(ty) => Some(*ty),
                _ => None,
            })
            .collect();
        let ty = if !typed.is_empty() {
            *self.fractions.pick(&typed)
        } else if self.fractions.chance(1, 3) {
            self.float_type()
        } else {
            return None;
        };
        let left = self.gen_float(env, ty, depth.min(2));
        let right = self.gen_float(env, ty, depth.min(2));
        Some(bin(*self.fractions.pick(&super::COMPARISONS), left, right))
    }

    /// `Δ total_order(a, b) ▸ before │ equal │ after` or `Δ τ(x) ▸ truncated
    /// {v} │ outside` (section 6.6), with every alternative reachable.
    pub(super) fn float_step(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let env = self.running_env(running);
        let ty = self.float_type();
        let site = self.fresh("d");
        if self.fractions.chance(1, 2) {
            let left = self.gen_float(&env, ty, 2);
            let right = self.gen_float(&env, ty, 2);
            self.push(
                selector,
                Command::Decide {
                    site: site.clone(),
                    mode: CallMode::Sync,
                    operation: "total_order".to_string(),
                    arguments: vec![left, right],
                    arms: ORDER
                        .iter()
                        .map(|alternative| super::data::arm(alternative, &[]))
                        .collect(),
                },
            );
            let outcomes = running
                .iter()
                .map(|&index| vec![Some(self.scope().live[index].env.clone()); ORDER.len()])
                .collect();
            self.split(selector, running, &site, &ORDER, outcomes);
        } else {
            let target = if self.fractions.chance(3, 4) {
                *self.fractions.pick(&self.palette)
            } else {
                *self.fractions.pick(&IntType::ALL)
            };
            let operand = self.gen_float(&env, ty, 2);
            let value = self.fresh("v");
            self.push(
                selector,
                Command::Decide {
                    site: site.clone(),
                    mode: CallMode::Sync,
                    operation: target.name().to_string(),
                    arguments: vec![operand],
                    arms: vec![
                        super::data::arm("truncated", &[&value]),
                        super::data::arm("outside", &[]),
                    ],
                },
            );
            let outcomes = running
                .iter()
                .map(|&index| {
                    let here = self.scope().live[index].env.clone();
                    let mut truncated = here.clone();
                    let know = Know::Int(Val::value(target, Range::ALL));
                    truncated.insert(value.clone(), self.slot(&Type::Int(target), false, know));
                    vec![Some(truncated), Some(here)]
                })
                .collect();
            self.split(
                selector,
                running,
                &site,
                &["truncated", "outside"],
                outcomes,
            );
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every literal that the generator writes is a finite value of its
    /// type, as [C1] asks of a float literal, and the literals of `f32` are
    /// read in `f64` too.
    #[test]
    fn every_float_literal_of_the_generator_is_a_finite_value_of_its_type() {
        for ty in FloatType::ALL {
            for text in literals(ty) {
                assert!(ty.literal(text).is_some(), "{text} as {}", ty.name());
                assert!(FloatType::F64.literal(text).is_some(), "{text} as f64");
            }
        }
    }

    /// [E-Float], [I6]: a comparison of floats is unknown, that of a value
    /// with itself too, since a NaN is not equal to itself, and it refines
    /// nothing. Its integers ask what an integer asks, at its own type
    /// ([P3], [P5]); floats of two types do not compare ([C1]); and a
    /// comparison of integers keeps what is known of it.
    #[test]
    fn a_comparison_of_floats_is_unknown_and_asks_what_its_integers_ask_i6() {
        use super::super::{Slot, Types, int};
        let types = Types::default();
        let lib = Lib {
            functions: &[],
            types: &types,
        };
        let slot = |ty: Type, know: Know| Slot {
            ty,
            mutable: false,
            know,
            definition: None,
            gone: false,
            turned: false,
            home: 0,
            loans: Vec::new(),
            lent: None,
        };
        let mut env = Env::new();
        env.insert(
            "x".to_string(),
            slot(Type::Float(FloatType::F64), Know::Opaque),
        );
        env.insert(
            "y".to_string(),
            slot(Type::Float(FloatType::F32), Know::Opaque),
        );
        let small = Know::Int(Val::value(IntType::U8, Range::new(0, 3)));
        env.insert("n".to_string(), slot(Type::Int(IntType::U8), small));
        let compare = |operator, left, right| lib.boolean(&bin(operator, left, right), &env, true);
        let x = || name("x");
        let literal = |text: &str| Expr::Float(text.to_string());
        let to_f64 = |operand| Expr::Call("f64".to_string(), vec![operand]);
        assert_eq!(compare(Binary::Equal, x(), x()), Some(Tri::Unknown));
        assert_eq!(
            compare(Binary::Less, literal("1.5"), literal("2.5")),
            Some(Tri::Unknown)
        );
        assert_eq!(compare(Binary::Less, x(), name("y")), None);
        // `10 ÷ n` divides by zero where `n` is 0.
        let quotient = to_f64(bin(Binary::Divide, int(10), name("n")));
        assert_eq!(compare(Binary::Less, x(), quotient), None);
        let divisor = bin(Binary::Add, name("n"), int(1));
        let quotient = to_f64(bin(Binary::Divide, int(10), divisor));
        assert_eq!(compare(Binary::Less, x(), quotient), Some(Tri::Unknown));
        // `n + 253` is a `u8`, which it passes where `n` is 3.
        let sum = to_f64(bin(Binary::Add, name("n"), int(253)));
        assert_eq!(compare(Binary::GreaterEqual, sum, x()), None);
        assert_eq!(compare(Binary::Less, name("n"), int(4)), Some(Tri::True));
        let mut after = env.clone();
        assert!(lib.refine(&bin(Binary::Less, x(), x()), false, &mut after));
        assert!(lib.refine(&bin(Binary::Equal, x(), x()), false, &mut after));
    }
}
