//! A generated float vector holds values of its declared precision.
use villanelle_v2::{
    check, differential, fuzz, generate::Coverage, host::Script, oracle::Config, resolve, syntax,
    text,
};

fn vector_counts(source: &syntax::Program) -> [u64; 2] {
    let mut coverage = Coverage::new();
    coverage.observe(source);
    ["float-vector-f32", "float-vector-f64"]
        .map(|key| coverage.counts.get(key).copied().unwrap_or(0))
}

#[test]
fn generation_constructs_nonempty_vectors_at_both_precisions() {
    let source = fuzz::program_in(43, 5);
    let program = resolve::resolve(&source).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let [single, double] = vector_counts(&source);
    assert!(
        single > 0 && double > 0,
        "missing a generated construction: {single} f32, {double} f64"
    );
}

#[test]
fn a_float_vector_in_a_signature_or_an_empty_literal_holds_no_float() {
    let source = text::parse(
        "control data() ■ { values {single : [f32], double : [f64]} }\n⊤ ▷ ■ values {[], []}",
    )
    .unwrap();
    assert_eq!(vector_counts(&source), [0, 0]);

    let filled = text::parse("control data() ■ { values {single : [f32], double : [f64]} }\n⊤ ▷ ■ values {[f32(1.0), f32(2.5)], [3.25]}").unwrap();
    assert_eq!(vector_counts(&filled), [1, 1]);
    for (tree, end) in [
        (source, "done values {[], []}"),
        (filled, "done values {[1.0, 2.5], [3.25]}"),
    ] {
        let program = resolve::resolve(&tree).unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
        let run = differential::compare(
            &program,
            "data",
            vec![],
            &mut Script::default(),
            &Config::default(),
        );
        assert_eq!(run.verdict, differential::Verdict::Same);
        assert_eq!(run.oracle.end.to_string(), end);
    }
}
