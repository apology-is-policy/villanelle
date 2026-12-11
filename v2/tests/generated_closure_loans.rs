//! A generated lambda reads a different string from an exclusive operand.
use villanelle_v2::{
    check, differential, fuzz,
    host::{Arithmetic, Seeded},
    int::Int,
    mutate::{self, Kind},
    oracle::{Config, End, Value},
    resolve,
};

#[test]
fn the_mutator_can_redirect_a_generated_capture_to_the_exclusively_lent_text() {
    let source = fuzz::program_in(5084, 5);
    let valid = resolve::resolve(&source).unwrap();
    check::check(&valid).unwrap().revalidate().unwrap();

    let mut changes = mutate::mutate(&source)
        .into_iter()
        .filter(|m| m.kind == Kind::CaptureLent);
    let change = changes
        .next()
        .expect("a lambda beside an exclusive string operand");
    assert!(changes.next().is_none());
    let wrong = resolve::resolve(&change.program).unwrap();
    assert_eq!(check::check(&wrong).err().unwrap().clause, "L3");

    for greatest in [u64::from(u32::MAX), u64::MAX] {
        let args = [
            Value::Int(Int::from_u64(88)),
            Value::Bool(true),
            Value::Int(Int::from_u64(greatest - 1)),
            Value::Int(Int::from_u64(1)),
        ];
        let config = Config {
            usize_max: Int::from_u64(greatest),
            ..Config::default()
        };
        let run = |program| {
            let mut host = Arithmetic(Seeded::new(program, 6944));
            differential::compare(program, "c1", args.to_vec(), &mut host, &config)
        };
        let good = run(&valid);
        assert_eq!(good.verdict, differential::Verdict::Same);
        assert_eq!(
            good.oracle.end.to_string(),
            "done done {[st0 {true}, st0 {true}]}"
        );
        let bad = run(&wrong);
        let End::Stuck(stuck) = bad.oracle.end else {
            panic!("expected a dead loan, got {}", bad.oracle.end);
        };
        assert_eq!((stuck.state, stuck.clause), (4, "B1"));
    }
}
