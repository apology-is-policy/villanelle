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

#[test]
fn writing_the_owner_invalidates_the_exclusive_float_loan() {
    let (source, changed) = paired_programs(78764, "r3 ← 0.5", "v2 ← 0.5");
    check::check(&source).unwrap().revalidate().unwrap();
    assert_eq!(check::check(&changed).unwrap_err().clause, "L3");

    for bits in [32, 64] {
        let run = |program| compare(program, "g0", vec![Value::Int(Int::from_u64(1))], bits, 3);
        let good = run(&source);
        assert_eq!(good.verdict, differential::Verdict::Same);
        assert!(matches!(good.oracle.end, End::Faulted(ref message) if message.is_empty()));
        assert_eq!(good.oracle.trace[0].to_string(), "q0(3) -> cancelled {}");
        assert_eq!(good.oracle.trace[1].to_string(), "q0(6) -> high {}");

        let bad = run(&changed);
        let End::Stuck(stuck) = bad.oracle.end else {
            panic!(
                "expected a dead loan at the reborrow, got {}",
                bad.oracle.end
            );
        };
        assert_eq!((stuck.state, stuck.clause), (4, "B1"));
        assert_eq!(bad.oracle.trace, good.oracle.trace[..2]);
    }
}

#[test]
fn a_shared_float_loan_contributes_its_value_to_a_generated_vector_result() {
    let (source, negated) = paired_programs(83, "r19 * 5.0e-324", "-r19 * 5.0e-324");
    for program in [&source, &negated] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    // The source borrows the integer quotient i32.max / 3 converted to f64.
    let magnitude = f64::from(i32::MAX / 3) * f64::from_bits(1);
    let float = |value| Value::Float(FloatType::F64, Float::new(value));
    for bits in [32, 64] {
        for (program, expected) in [(&source, magnitude), (&negated, -magnitude)] {
            let result = compare(program, "c0", vec![Value::Bool(false)], bits, 0);
            assert_eq!(result.verdict, differential::Verdict::Same);
            let End::Done {
                alternative,
                payload,
            } = result.oracle.end
            else {
                panic!("expected a high result, got {}", result.oracle.end);
            };
            assert_eq!(alternative, "high");
            assert_eq!(
                payload,
                vec![Value::Vector(vec![float(expected)]), float(0.0)]
            );
        }
    }
}
