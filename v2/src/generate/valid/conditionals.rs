//! The conditional expression of phase 5 in generated programs (`vn2 fuzz
//! --slice 5`): `? c → a │ b` of an integer type ([E-Cond]).
//!
//! It is written in some programs of slice 5 only: `Generator.conditionals`
//! says which, and whether one is written where an integer expression is
//! proposed comes from a random source of its own, `Generator.choices`; its
//! condition and branches are drawn as any expression. A program without it
//! draws nothing more from the other sources, so it is the program it was
//! before conditionals were written, and so are the explanations of its
//! mutants in `tests/audit/slice5.txt`.
//!
//! What the generator knows of it is what the fact logic knows ([I14]): the
//! conditional is a fresh term defined as its first branch where the
//! condition holds and as its second where it does not, with no interval of
//! its type, and it is no constant ([I3]) even where both branches are the
//! same literal: a remainder or a product by it is one by a term ([A8],
//! [A9]), not by a literal.
//! Each branch is drawn, and evaluated with its obligations, on the history
//! narrowed by the condition having the value that chooses it, so a branch
//! may rely on its condition ([P7]: the checker owes a branch's obligations
//! only under it). Where the narrowing finds that the condition cannot have
//! that value, the branch is drawn and evaluated on the history as it is,
//! which asks more than [P7] does. What is known of the value is the hull
//! of what is known of the two branches, wherever the condition goes.
//!
//! In one program with conditionals in two, one conditional in three is a
//! select `‽ c → a │ b` ([E-Select]), chosen from a source of its own,
//! `Generator.picks`. Both of its branches are evaluated, so each is drawn
//! and evaluated on the history as it is, where the select is. A program in
//! which no select is chosen draws nothing more from the other sources, so
//! it is the program it was.

use super::{Env, Expr, Generator, IntType, Lib, Range, Val};
use crate::typed::Choice;

impl Generator<'_> {
    /// `? c → a │ b` of type `ty`, each branch drawn where the condition
    /// chooses it; or, in a program with selects, sometimes `‽ c → a │ b`,
    /// each branch drawn where the select is evaluated.
    pub(super) fn conditional(&mut self, env: &Env, ty: IntType, depth: u8) -> Expr {
        let choice = self.choice();
        let condition = self.gen_bool(env, depth - 1).0;
        let lib = self.lib();
        let then = lib.branch_env(choice, &condition, true, env);
        let otherwise = lib.branch_env(choice, &condition, false, env);
        let chosen = self.operand(&then, ty, depth);
        let other = self.operand(&otherwise, ty, depth);
        Expr::Cond(
            choice,
            Box::new(condition),
            Box::new(chosen),
            Box::new(other),
        )
    }

    /// Whether the conditional being written is a select ([E-Select]): one in
    /// three in a program with selects, drawn from a source of their own.
    pub(super) fn choice(&mut self) -> Choice {
        if self.selects && self.picks.chance(1, 3) {
            Choice::Select
        } else {
            Choice::Branch
        }
    }
}

impl Lib<'_> {
    /// The history on which a branch of a conditional or a select is drawn
    /// and evaluated: the one that the condition chooses it on, or for a
    /// select, which evaluates both branches, `env` itself ([E-Select]).
    pub(super) fn branch_env(
        &self,
        choice: Choice,
        condition: &Expr,
        polarity: bool,
        env: &Env,
    ) -> Env {
        match choice {
            Choice::Branch => self.chosen_by(condition, polarity, env),
            Choice::Select => env.clone(),
        }
    }

    /// The history on which the branch that the condition chooses with the
    /// value `polarity` is evaluated: `env` narrowed by that value, or `env`
    /// itself where the condition cannot have it.
    pub(super) fn chosen_by(&self, condition: &Expr, polarity: bool, env: &Env) -> Env {
        let mut within = env.clone();
        if self.refine(condition, polarity, &mut within) {
            within
        } else {
            env.clone()
        }
    }

    /// What is known of `? condition → chosen │ other`, as [`Lib::int`]
    /// gives it: the condition is evaluated with its obligations, and so is
    /// each branch where the condition chooses it, or wherever the select
    /// is evaluated.
    pub(super) fn conditional(
        &self,
        choice: Choice,
        condition: &Expr,
        chosen: &Expr,
        other: &Expr,
        env: &Env,
        fit: Option<IntType>,
    ) -> Option<Val> {
        self.boolean(condition, env, fit.is_some())?;
        let a = self.int(chosen, &self.branch_env(choice, condition, true, env), fit)?;
        let b = self.int(other, &self.branch_env(choice, condition, false, env), fit)?;
        Some(Val {
            flow: a.flow.hull(b.flow),
            // [I14]: the term of a conditional has no interval of its type,
            // and it is no literal ([I3]).
            declared: Range::ALL,
            constant: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Binary, Know, Slot, Type, Types, bin, int, name};
    use super::*;

    fn slot(lo: i128, hi: i128) -> Slot {
        Slot {
            ty: Type::Int(IntType::U8),
            mutable: false,
            know: Know::Int(Val::value(IntType::U8, Range::new(lo, hi))),
            definition: None,
            gone: false,
            turned: false,
            home: 0,
            loans: Vec::new(),
            lent: None,
        }
    }

    fn cond(condition: Expr, chosen: Expr, other: Expr) -> Expr {
        Expr::Cond(
            crate::typed::Choice::Branch,
            Box::new(condition),
            Box::new(chosen),
            Box::new(other),
        )
    }

    /// [E-Select], [P7], [I14]: a select owes both branches' obligations
    /// wherever it is evaluated, so a branch cannot rely on its condition;
    /// its value is the hull of the branches, as a conditional's is.
    #[test]
    fn a_select_owes_both_branches_on_the_history_as_it_is_e_select() {
        let types = Types::default();
        let lib = Lib {
            functions: &[],
            types: &types,
        };
        let mut env = Env::new();
        env.insert("x".to_string(), slot(0, 255));
        let u8_ = Some(IntType::U8);
        let small = bin(Binary::Less, name("x"), int(10));
        let select = |condition: Expr, chosen: Expr, other: Expr| {
            Expr::Cond(
                Choice::Select,
                Box::new(condition),
                Box::new(chosen),
                Box::new(other),
            )
        };
        // `x + 200` fits a `u8` only where `x < 10`: a conditional may rely
        // on that, a select may not.
        let relying = select(small.clone(), bin(Binary::Add, name("x"), int(200)), int(3));
        assert!(lib.int(&relying, &env, u8_).is_none());
        assert!(
            lib.int(
                &cond(small.clone(), bin(Binary::Add, name("x"), int(200)), int(3)),
                &env,
                u8_
            )
            .is_some()
        );
        let total = select(small.clone(), bin(Binary::Add, name("x"), int(0)), int(3));
        let val = lib
            .int(&total, &env, u8_)
            .expect("both branches fit everywhere");
        assert_eq!(val.flow, Range::new(0, 255));
        assert_eq!((val.declared, val.constant), (Range::ALL, None));
        // The history on which a branch is drawn is the one as it is.
        let narrowed = lib.branch_env(Choice::Branch, &small, true, &env);
        let whole = lib.branch_env(Choice::Select, &small, true, &env);
        assert_ne!(
            format!("{:?}", narrowed.get("x").map(|slot| &slot.know)),
            format!("{:?}", whole.get("x").map(|slot| &slot.know))
        );
        assert_eq!(
            format!("{:?}", whole.get("x").map(|slot| &slot.know)),
            format!("{:?}", env.get("x").map(|slot| &slot.know))
        );
    }

    /// [E-Cond], [P7], [I14]: a branch owes its obligations only where its
    /// condition chooses it; the value is the hull of the branches, with no
    /// declared interval and no constant, even where both branches are one
    /// literal ([I3]; seeds 454 and 484 of slice 5 were refused by [P5] while
    /// it was one); a condition that cannot choose a branch leaves that
    /// branch to be evaluated on the history as it is.
    #[test]
    fn a_conditional_is_known_as_the_hull_of_its_branches_each_under_its_condition_i14() {
        let types = Types::default();
        let lib = Lib {
            functions: &[],
            types: &types,
        };
        let mut env = Env::new();
        env.insert("x".to_string(), slot(0, 255));
        let u8_ = Some(IntType::U8);
        let small = bin(Binary::Less, name("x"), int(10));
        // `x + 200` fits a `u8` only where `x < 10` holds.
        let guarded = cond(small.clone(), bin(Binary::Add, name("x"), int(200)), int(3));
        let val = lib
            .int(&guarded, &env, u8_)
            .expect("the branch relies on x < 10");
        assert_eq!(val.flow, Range::new(3, 209));
        assert_eq!((val.declared, val.constant), (Range::ALL, None));
        // The other branch does not have the condition.
        let unguarded = cond(small.clone(), int(3), bin(Binary::Add, name("x"), int(200)));
        assert!(lib.int(&unguarded, &env, u8_).is_none());
        // As a term of a formula it owes nothing.
        assert_eq!(
            lib.int(&unguarded, &env, None).map(|val| val.flow),
            Some(Range::new(3, 455))
        );
        let same = cond(small.clone(), int(4), int(4));
        let val = lib.int(&same, &env, u8_).expect("both branches fit");
        assert_eq!((val.flow, val.constant), (Range::point(4), None));
        // `200 mod (? x < 10 → 4 │ 4)` is a remainder by a term ([A8]).
        let by_term = bin(Binary::Remainder, int(200), same);
        assert_eq!(
            lib.int(&by_term, &env, u8_).map(|val| val.flow),
            Some(Range::new(0, 3))
        );
        assert_eq!(
            lib.anchor(&cond(small.clone(), int(1), name("x")), &env),
            Some(IntType::U8)
        );
        // The condition is evaluated with its obligations: `x + 200` may
        // pass 255 there.
        let overflowing = cond(
            bin(Binary::Less, bin(Binary::Add, name("x"), int(200)), int(3)),
            int(1),
            int(2),
        );
        assert!(lib.int(&overflowing, &env, u8_).is_none());
        // `x < 10` cannot hold where `x` lies in 20 to 30: the first branch
        // is evaluated where `x` is as it is, and `x + 240` does not fit.
        env.insert("x".to_string(), slot(20, 30));
        let never = cond(small, bin(Binary::Add, name("x"), int(240)), int(0));
        assert!(lib.int(&never, &env, u8_).is_none());
    }

    /// [C1], [E-Cond], [P7] for floats: a conditional has the float type of
    /// a typed branch, a literal branch takes it, literals alone are of no
    /// type yet, branches of two float types are refused, and so is a
    /// condition whose obligations do not hold.
    #[test]
    fn a_float_conditional_has_the_type_of_its_branches_c1() {
        use crate::typed::FloatType;
        let types = Types::default();
        let lib = Lib {
            functions: &[],
            types: &types,
        };
        let mut env = Env::new();
        env.insert("x".to_string(), slot(0, 255));
        for (name_, ty) in [("a", FloatType::F32), ("b", FloatType::F64)] {
            let mut float = slot(0, 0);
            float.ty = Type::Float(ty);
            float.know = Know::Opaque;
            env.insert(name_.to_string(), float);
        }
        let small = bin(Binary::Less, name("x"), int(10));
        let literal = || Expr::Float("0.5".to_string());
        assert_eq!(
            lib.float(&cond(small.clone(), name("a"), literal()), &env, true),
            Some(Some(FloatType::F32))
        );
        assert_eq!(
            lib.float(&cond(small.clone(), literal(), name("b")), &env, true),
            Some(Some(FloatType::F64))
        );
        assert_eq!(
            lib.float(&cond(small.clone(), literal(), literal()), &env, true),
            Some(None)
        );
        assert_eq!(
            lib.float(&cond(small, name("a"), name("b")), &env, true),
            None
        );
        let overflowing = bin(Binary::Less, bin(Binary::Add, name("x"), int(200)), int(3));
        assert_eq!(
            lib.float(
                &cond(overflowing.clone(), name("a"), literal()),
                &env,
                false
            ),
            Some(Some(FloatType::F32))
        );
        assert_eq!(
            lib.float(&cond(overflowing, name("a"), literal()), &env, true),
            None
        );
    }

    /// A Boolean name keeps the expression it is bound to as its definition
    /// only where every name in it is never assigned, a conditional's
    /// condition and branches included.
    #[test]
    fn a_conditional_that_names_a_mutable_name_changes_with_it() {
        let mut env = Env::new();
        env.insert("x".to_string(), slot(0, 255));
        let mut counter = slot(0, 255);
        counter.mutable = true;
        env.insert("n".to_string(), counter);
        let small = |operand: &str| bin(Binary::Less, name(operand), int(10));
        let fixed = cond(small("x"), name("x"), int(1));
        assert!(Generator::unchanging(&small("x"), &env));
        assert!(Generator::unchanging(&fixed, &env));
        for changing in [
            cond(small("n"), int(1), int(2)),
            cond(small("x"), name("n"), int(2)),
            cond(small("x"), int(1), name("n")),
        ] {
            let test = bin(Binary::Less, changing, int(2));
            assert!(!Generator::unchanging(&test, &env));
        }
    }
}
