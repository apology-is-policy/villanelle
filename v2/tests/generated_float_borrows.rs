//! A generated writer lends an f64 and passes the written value to an awaited call.
use villanelle_v2::{
    check, differential, fuzz,
    host::{Arithmetic, Seeded},
    oracle::{Config, End, Value},
    resolve, text,
    typed::{Float, FloatType},
};

#[test]
fn the_await_observes_the_write_through_the_float_loan() {
    let source = fuzz::program_in(9904, 5);
    let printed = source.print();
    let assignment = "r25 ← 0.5";
    assert_eq!(printed.matches(assignment).count(), 1);
    let changed = |statement| text::parse(&printed.replace(assignment, statement)).unwrap();
    let good = resolve::resolve(&source).unwrap();
    let another_value = resolve::resolve(&changed("r25 ← 2.5")).unwrap();
    let owner_write = resolve::resolve(&changed("v2 ← 0.5")).unwrap();

    for program in [&good, &another_value] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    assert_eq!(check::check(&owner_write).unwrap_err().clause, "L3");

    for width in [32, 64] {
        let run = |program| {
            let mut host = Arithmetic(Seeded::new(program, 0));
            let args = vec![
                Value::Float(FloatType::F64, Float::new(1.0)),
                Value::Vector(vec![]),
            ];
            differential::compare(
                program,
                "g0",
                args,
                &mut host,
                &Config::with_usize_bits(width),
            )
        };
        for (program, expected_call) in [
            (&good, r#"q0("key", 0.5, 32) -> ok {0}"#),
            (&another_value, r#"q0("key", 2.5, 32) -> ok {0}"#),
        ] {
            let result = run(program);
            assert_eq!(result.verdict, differential::Verdict::Same);
            assert_eq!(
                result.oracle.end.to_string(),
                r#"done high {2147483647, "hello"}"#
            );
            assert_eq!(
                result.oracle.trace.last().unwrap().to_string(),
                expected_call
            );
        }
        let result = run(&owner_write);
        let End::Stuck(stuck) = result.oracle.end else {
            panic!(
                "expected the read of a dead loan, got {}",
                result.oracle.end
            );
        };
        assert_eq!((stuck.state, stuck.clause), (4, "B1"));
        assert_eq!(
            result.oracle.trace.last().unwrap().to_string(),
            "q1(7.0, []) -> done {}"
        );
    }
}
