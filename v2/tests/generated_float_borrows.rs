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

/// Seed 74244 binds `v1 := f64(f32(0.5 ÷ (0.5 - 1.0e-45)))`, lends it as
/// `r4 : &f64`, and its control `g2` ends `right {r4}`. Negating the read of
/// the loan flips the sign of the result.
#[test]
fn a_shared_float_loan_contributes_its_value_to_a_generated_result() {
    let (source, negated) = paired_programs(74244, "■ right {r4}", "■ right {(-r4)}");
    for program in [&source, &negated] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    // 1.0e-45 is far below half an ulp of 0.5 in f64.
    let value = f64::from((0.5f64 / (0.5 - 1.0e-45)) as f32);
    assert_eq!(value, 1.0);
    let float = |value| Value::Float(FloatType::F64, Float::new(value));
    for bits in [32, 64] {
        for (program, expected) in [(&source, value), (&negated, -value)] {
            let result = compare(program, "g2", vec![Value::Int(Int::from_u64(1))], bits, 0);
            assert_eq!(result.verdict, differential::Verdict::Same);
            let End::Done {
                alternative,
                payload,
            } = result.oracle.end
            else {
                panic!("expected a right result, got {}", result.oracle.end);
            };
            assert_eq!(alternative, "right");
            assert_eq!(payload, vec![float(expected)]);
        }
    }
}
