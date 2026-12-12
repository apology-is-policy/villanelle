//! Observable reads and overlapping writes at generated floating-point loans.
use villanelle_v2::{
    check, differential, fuzz,
    host::{Arithmetic, Seeded},
    int::Int,
    oracle::{Config, End, Value},
    resolve, text,
    typed::{Float, FloatType, Program},
};

fn paired_programs(seed: u64, before: &str, after: &str) -> (Program, Program) {
    let source = fuzz::program_in(seed, 5);
    let printed = source.print();
    assert_eq!(printed.matches(before).count(), 1);
    let change = text::parse(&printed.replace(before, after)).unwrap();
    (
        resolve::resolve(&source).unwrap(),
        resolve::resolve(&change).unwrap(),
    )
}

fn compare(
    program: &Program,
    entry: &str,
    args: Vec<Value>,
    bits: u32,
    host_seed: u64,
) -> differential::Outcome {
    let mut host = Arithmetic(Seeded::tasking(program, host_seed));
    differential::compare(
        program,
        entry,
        args,
        &mut host,
        &Config::with_usize_bits(bits),
    )
}

/// Seed 5544 lends `v1 : f32` exclusively as `r2`, writes through the loan,
/// reborrows it as `r4` and writes again, and its control `g1` ends
/// `miss {"key", st1 {0}}` with no host event. Writing the first value to the
/// owner instead ends the loan before the reborrow.
#[test]
fn writing_the_owner_invalidates_the_exclusive_float_loan() {
    let (source, changed) = paired_programs(5544, "r2 ← f32(7 ÷ 7)", "v1 ← f32(7 ÷ 7)");
    check::check(&source).unwrap().revalidate().unwrap();
    assert_eq!(check::check(&changed).unwrap_err().clause, "L3");

    for bits in [32, 64] {
        let run = |program| compare(program, "g1", vec![], bits, 0);
        let good = run(&source);
        assert_eq!(good.verdict, differential::Verdict::Same);
        assert_eq!(good.oracle.end.to_string(), r#"done miss {"key", st1 {0}}"#);
        assert!(good.oracle.trace.is_empty());

        let bad = run(&changed);
        let End::Stuck(stuck) = bad.oracle.end else {
            panic!(
                "expected a dead loan at the reborrow, got {}",
                bad.oracle.end
            );
        };
        assert_eq!(
            (stuck.state, stuck.clause, stuck.control.as_str()),
            (4, "B1", "g1")
        );
        assert!(bad.oracle.trace.is_empty());
    }
}

/// Seed 45950 binds `v2 := f0(0.1)` with `f0` the identity, lends it as
/// `r7 : &f64`, and its control `c2` ends `miss {7, f0(5.0e-324) - 0.1 ÷ r7}`.
/// Negating the read of the loan flips the sign of the quotient.
#[test]
fn a_shared_float_loan_contributes_its_value_to_a_generated_result() {
    let (source, negated) = paired_programs(45950, "0.1 ÷ r7}", "0.1 ÷ (-r7)}");
    for program in [&source, &negated] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    let tiny = f64::from_bits(1);
    let float = |value| Value::Float(FloatType::F64, Float::new(value));
    for bits in [32, 64] {
        for (program, expected) in [(&source, tiny - 0.1 / 0.1), (&negated, tiny - 0.1 / -0.1)] {
            let result = compare(program, "c2", vec![], bits, 0);
            assert_eq!(result.verdict, differential::Verdict::Same);
            let End::Done {
                alternative,
                payload,
            } = result.oracle.end
            else {
                panic!("expected a miss result, got {}", result.oracle.end);
            };
            assert_eq!(alternative, "miss");
            assert_eq!(payload, vec![Value::Int(Int::from_u64(7)), float(expected)]);
        }
    }
    assert_eq!((tiny - 0.1 / 0.1, tiny - 0.1 / -0.1), (-1.0, 1.0));
}
