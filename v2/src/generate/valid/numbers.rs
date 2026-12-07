//! The numbers of phase 5 in generated programs (`vn2 fuzz --slice 5`): the
//! conversions between integer types ([E-Convert]) and the wrapping and
//! saturating operators ([E-Arith]).
//!
//! They are written in some programs of slice 5 only: `Generator.numbers`
//! says which, and whether and which one is written where an integer
//! expression is proposed comes from a random source of its own,
//! `Generator.figures`; its operands are drawn as those of any expression.
//! A program without them draws nothing more from the other sources, so it
//! is the program it was before they were written, and so are the
//! explanations of its mutants in `tests/audit/slice5.txt`.
//!
//! What the generator knows of each is what the fact logic knows:
//!
//! - `τ(e)` is the term of `e` ([I6]), so it has the value of `e`, and its
//!   declared interval ([A9]). `e` is an integer of its own type and is
//!   evaluated with the obligations of that type; the conversion is written
//!   only where the value of `e` is known to lie in `τ` on every target
//!   ([P5]). An operand of literals alone is a literal of `τ` ([C1]).
//! - A wrapping `+%` or `-%` is the exact result where that is known to lie
//!   in the type ([A11]: the other two of `s ± t + j·m` lie outside it), and
//!   otherwise somewhere in the type ([A1]). A saturating `+|` or `-|` is the
//!   exact result moved into the type, for any operands. `*%` and `*|` lie
//!   in the type. Where the operands are not known to lie in the type, the
//!   logic knows nothing of a wrapping result or a product, and neither does
//!   the generator. The result of a total operator has no declared interval
//!   ([A9]) and is no constant ([I3]); it needs no proof that it fits.

use super::{Binary, Env, Expr, Generator, IntType, Range, Type, Val};
use super::{add, bin, fit_range, subtract, value_range};

/// The six total operators.
const TOTAL: [Binary; 6] = [
    Binary::WrapAdd,
    Binary::WrapSubtract,
    Binary::WrapMultiply,
    Binary::SatAdd,
    Binary::SatSubtract,
    Binary::SatMultiply,
];

/// Whether `operator` is one of the wrapping or saturating operators.
pub(super) fn is_total(operator: Binary) -> bool {
    TOTAL.contains(&operator)
}

/// The integer type to which a call of `function` converts its operand,
/// where no function of that name is declared: a name of an integer type
/// ([E-Convert]). No function of a generated program has such a name.
pub(super) fn conversion(function: &str) -> Option<IntType> {
    IntType::from_name(function)
}

/// What is known of `a ⊕ b` for a total operator of type `ty`, from what is
/// known of its operands.
pub(super) fn total(operator: Binary, a: Val, b: Val, ty: IntType) -> Val {
    let fit = fit_range(ty);
    let value = value_range(ty);
    // [A11] and [A1] for a wrapping result and a product ask for operands
    // known to lie in the type. A `usize` known to lie within 32 bits does
    // on every target.
    let operands = a.flow.within(fit) && b.flow.within(fit);
    let exact = match operator {
        Binary::WrapAdd | Binary::SatAdd => add(a.flow, b.flow),
        Binary::WrapSubtract | Binary::SatSubtract => subtract(a.flow, b.flow),
        _ => Range::ALL,
    };
    let flow = match operator {
        Binary::SatAdd | Binary::SatSubtract => {
            // The least end of the type is a literal; the greatest end of
            // `usize` is `usize.max`, at least `fit.hi`.
            let least = exact.lo.max(value.lo).min(fit.hi);
            let most = exact.hi.max(value.lo).min(value.hi);
            Range::new(least, most)
        }
        _ if !operands => Range::ALL,
        Binary::WrapAdd | Binary::WrapSubtract if exact.within(fit) => exact,
        _ => value,
    };
    Val {
        flow,
        declared: Range::ALL,
        constant: None,
    }
}

impl Generator<'_> {
    /// A conversion or a total operator of type `ty`, or `None` where
    /// neither is written.
    pub(super) fn number(&mut self, env: &Env, ty: IntType, depth: u8) -> Option<Expr> {
        if self.figures.chance(1, 2) {
            self.conversion_of(env, ty)
        } else {
            let operator = *self.figures.pick(&TOTAL);
            let left = self.operand(env, ty, depth);
            let right = self.operand(env, ty, depth);
            Some(bin(operator, left, right))
        }
    }

    /// `ty(e)` for an integer `e` of another type that is known to lie in
    /// `ty`: of the type of a name where there is one, so that a name is
    /// often converted.
    fn conversion_of(&mut self, env: &Env, ty: IntType) -> Option<Expr> {
        let mut sources: Vec<IntType> = env
            .values()
            .filter(|slot| !slot.gone)
            .filter_map(|slot| match slot.ty.deref_type() {
                Type::Int(source) if *source != ty => Some(*source),
                _ => None,
            })
            .collect();
        if sources.is_empty() || self.figures.chance(1, 4) {
            sources.extend(IntType::ALL.iter().filter(|&&source| source != ty));
        }
        let source = *self.figures.pick(&sources);
        let target = fit_range(ty).meet(fit_range(source));
        let (operand, _) = self.gen_int_in(env, source, target)?;
        Some(Expr::Call(ty.name().to_string(), vec![operand]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::int::Int;
    use crate::typed::{Arithmetic, Overflow};

    fn known(flow: Range) -> Val {
        Val {
            flow,
            declared: Range::ALL,
            constant: None,
        }
    }

    fn semantics(operator: Binary) -> (Overflow, Arithmetic) {
        match operator {
            Binary::WrapAdd => (Overflow::Wrap, Arithmetic::Add),
            Binary::WrapSubtract => (Overflow::Wrap, Arithmetic::Subtract),
            Binary::WrapMultiply => (Overflow::Wrap, Arithmetic::Multiply),
            Binary::SatAdd => (Overflow::Saturate, Arithmetic::Add),
            Binary::SatSubtract => (Overflow::Saturate, Arithmetic::Subtract),
            _ => (Overflow::Saturate, Arithmetic::Multiply),
        }
    }

    /// Every value that a total operator gives, on a 32-bit and a 64-bit
    /// target, for operands in the intervals that the generator knows, lies
    /// in the interval that `total` gives it: near the ends of every type,
    /// with `usize` past 32 bits, and with operands of which nothing is known.
    #[test]
    fn the_interval_of_a_total_operator_holds_for_its_values_on_both_targets() {
        for usize_max in [
            Int::power_of_two(32).minus(&Int::from_u64(1)),
            Int::power_of_two(64).minus(&Int::from_u64(1)),
        ] {
            for ty in IntType::ALL {
                let (least, greatest) = ty.bounds(&usize_max);
                let (least, greatest) = (least.to_i128().unwrap(), greatest.to_i128().unwrap());
                let mut points = vec![
                    least,
                    least + 1,
                    greatest - 1,
                    greatest,
                    (least + greatest) / 2,
                ];
                points.extend([-1, 0, 1, 7, 1 << 32, (1 << 32) - 1]);
                points.retain(|point| (least..=greatest).contains(point));
                points.sort_unstable();
                points.dedup();
                let mut ranges: Vec<Range> = Vec::new();
                for (index, &lo) in points.iter().enumerate() {
                    for &hi in &points[index..] {
                        ranges.push(Range::new(lo, hi));
                    }
                }
                ranges.push(Range::ALL);
                for operator in TOTAL {
                    let (overflow, op) = semantics(operator);
                    for &a in &ranges {
                        for &b in &ranges {
                            let flow = total(operator, known(a), known(b), ty).flow;
                            let samples = |range: Range| {
                                let range = range.meet(Range::new(least, greatest));
                                [range.lo, range.hi, range.lo + (range.hi - range.lo) / 2]
                            };
                            for x in samples(a) {
                                for y in samples(b) {
                                    let value = overflow.apply(
                                        op,
                                        &Int::from_i128(x),
                                        &Int::from_i128(y),
                                        ty,
                                        &usize_max,
                                    );
                                    let value = value.to_i128().unwrap();
                                    assert!(
                                        flow.lo <= value && value <= flow.hi,
                                        "{x} {} {y} of {} with usize.max {usize_max} is {value}, not in {flow:?}",
                                        overflow.glyph(op),
                                        ty.name(),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// [E-Convert], [I6], [P5]: `τ(e)` has the type `τ` (`Lib::anchor`), and
    /// it is the value of `e` evaluated at the type of `e`, with the
    /// obligations of that type, where that value is known to lie in `τ`; as
    /// a term of a formula it is the value of `e` and asks nothing. A literal
    /// alone is one of `τ` ([C1]).
    #[test]
    fn a_conversion_is_evaluated_at_its_operands_type_and_proved_to_fit_p5() {
        use super::super::{Env, Know, Lib, Slot, Types, int, name};
        let types = Types::default();
        let lib = Lib {
            functions: &[],
            types: &types,
        };
        let slot = |ty: IntType, lo, hi| Slot {
            ty: Type::Int(ty),
            mutable: false,
            know: Know::Int(Val::value(ty, Range::new(lo, hi))),
            definition: None,
            gone: false,
            turned: false,
            home: 0,
            loans: Vec::new(),
            lent: None,
        };
        let mut env = Env::new();
        env.insert("wide".to_string(), slot(IntType::U16, 0, 300));
        env.insert("narrow".to_string(), slot(IntType::U16, 0, 200));
        env.insert("small".to_string(), slot(IntType::U8, 0, 100));
        let convert = |ty: IntType, operand: Expr| Expr::Call(ty.name().to_string(), vec![operand]);
        let flow = |expr: &Expr, fit| lib.int(expr, &env, fit).map(|val| val.flow);
        assert_eq!(
            lib.anchor(&convert(IntType::U64, name("small")), &env),
            Some(IntType::U64)
        );
        // 300 is no `u8`: the conversion is not proved to fit.
        let wide = convert(IntType::U8, name("wide"));
        assert_eq!(flow(&wide, Some(IntType::U8)), None);
        assert_eq!(flow(&wide, None), Some(Range::new(0, 300)));
        let narrow = convert(IntType::U8, name("narrow"));
        assert_eq!(flow(&narrow, Some(IntType::U8)), Some(Range::new(0, 200)));
        // `small + 200` is evaluated as a `u8`, where it may pass 255, even
        // though every value of it is a `u16`.
        let sum = convert(IntType::U16, bin(Binary::Add, name("small"), int(200)));
        assert_eq!(flow(&sum, Some(IntType::U16)), None);
        let sum = convert(IntType::U16, bin(Binary::Add, name("small"), int(100)));
        assert_eq!(flow(&sum, Some(IntType::U16)), Some(Range::new(100, 200)));
        // A literal alone is a `u64` here, though no `u32`.
        let literal = convert(IntType::U64, int(1 << 40));
        assert_eq!(
            lib.int(&literal, &env, Some(IntType::U64))
                .and_then(|val| val.constant),
            Some(1 << 40)
        );
    }

    /// What `total` knows where the fact logic does: the exact result of a
    /// wrapping sum that fits, a saturating difference moved to the bound,
    /// the type of a product, a `usize` past 32 bits that is `usize.max` on
    /// a 32-bit target, and nothing of a wrapping sum of unknown operands.
    #[test]
    fn a_total_operator_is_known_as_the_fact_logic_knows_it_a11() {
        let u8_ = IntType::U8;
        let of = |operator, a, b, ty| total(operator, known(a), known(b), ty).flow;
        assert_eq!(
            of(Binary::WrapAdd, Range::new(1, 2), Range::new(3, 4), u8_),
            Range::new(4, 6)
        );
        assert_eq!(
            of(Binary::WrapAdd, Range::new(250, 255), Range::new(3, 4), u8_),
            Range::new(0, 255)
        );
        assert_eq!(
            of(Binary::SatSubtract, Range::new(0, 3), Range::new(5, 9), u8_),
            Range::new(0, 0)
        );
        assert_eq!(
            of(
                Binary::SatAdd,
                Range::new(100, 200),
                Range::new(50, 60),
                u8_
            ),
            Range::new(150, 255)
        );
        assert_eq!(
            of(
                Binary::WrapMultiply,
                Range::new(1, 2),
                Range::new(3, 4),
                u8_
            ),
            Range::new(0, 255)
        );
        let past = Range::new(1 << 40, 1 << 41);
        assert_eq!(
            of(Binary::SatAdd, past, Range::new(0, 0), IntType::Usize),
            Range::new((1 << 32) - 1, 1 << 41)
        );
        assert_eq!(
            of(Binary::WrapAdd, Range::ALL, Range::new(0, 0), u8_),
            Range::ALL
        );
        let val = total(Binary::SatAdd, Val::constant(1), Val::constant(2), u8_);
        assert_eq!((val.declared, val.constant), (Range::ALL, None));
    }
}
