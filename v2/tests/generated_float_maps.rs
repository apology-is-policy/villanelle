//! A generated insert must make an observable row of the chosen precision.
use villanelle_v2::{
    check,
    codegen::run_native_batch,
    differential::{self, Verdict},
    fuzz,
    generate::Coverage,
    host::Script,
    script, text,
};

#[test]
fn the_map_counter_requires_an_insert_of_a_float() {
    // Declarations, an empty map, a lookup, and an owning string row all
    // use map machinery. Only the float written by insert earns a counter.
    let before = r#"
control probe(input : i32 ⇀ f32, key : i32) ■ { ok {} }
    ⊤ ▷ ~owners : i32 ⇀ string := ∅
    ⊤ ▷ s : Δ insert(&~owners, key, "owned") ▸ inserted {} │ replaced {old}
    ⊤ ▷ g : Δ get(&input, &key) ▸ found {seen} │ missing {}
    ⊤ ▷ ~out : i32 ⇀ f64 := ∅
"#;
    let end = "    ⊤ ▷ ■ ok {}";
    for (extra, expected) in [
        ("", 0),
        (
            "    ⊤ ▷ i : Δ insert(&~out, key, 1.25) ▸ inserted {} │ replaced {previous}",
            1,
        ),
    ] {
        let source =
            format!("{before}{extra}\n{end}\n//! run probe({{7 ↦ 0.5}}, 7) => done ok {{}}");
        let tree = text::parse(&source).unwrap();
        let runs = script::check(&source);
        assert!(runs.failures.is_empty(), "{:?}", runs.failures);
        assert_eq!((runs.runs, runs.compared), (1, 1));
        let program = villanelle_v2::resolve::resolve(&tree).unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
        let mut coverage = Coverage::new();
        coverage.observe(&tree);
        assert_eq!(
            coverage
                .counts
                .get("float-map-insert-f64")
                .copied()
                .unwrap_or(0),
            expected
        );
        assert!(!coverage.counts.contains_key("float-map-insert-f32"));
    }
}

#[test]
fn generated_controls_return_the_inserted_float_row() {
    for (seed, invocation, expected) in [
        (
            37143,
            "c0(0, 0)",
            "done some {{\"key\" ↦ 140737490000000.0}}",
        ),
        (9053, "g0(-0.0, -55, \"key\")", "done none {{-5 ↦ -0.0}}"),
        (2195, "g1()", "done left {{4 ↦ 0.1}}"),
        (
            14798,
            "g0(38, NaN, 255)",
            "done none {-18446744073709550, {5 ↦ NaN}}",
        ),
    ] {
        let source = format!(
            "{}\n//! run {invocation} => {expected}\n",
            fuzz::program_in(seed, 5).print()
        );
        let (program, specs) = script::native_runs(&source).unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
        let [spec] = specs.as_slice() else {
            panic!("seed {seed}: one entry run")
        };
        for bits in [32, 64] {
            let comparison = differential::compare(
                &program,
                &spec.entry,
                spec.arguments.clone(),
                &mut Script {
                    answers: spec.answers.clone().into(),
                },
                &spec.config(bits),
            );
            assert_eq!(
                comparison.verdict,
                Verdict::Same,
                "seed {seed}, usize{bits}"
            );
            assert_eq!(
                comparison.oracle.end.to_string(),
                expected,
                "seed {seed}, usize{bits}"
            );
            for opt in [0, 2] {
                let mut native = run_native_batch(&program, &specs, bits, opt).unwrap();
                let (end, trace) = native.pop().unwrap();
                assert_eq!(
                    end.to_string(),
                    expected,
                    "seed {seed}, usize{bits} -O{opt}"
                );
                assert_eq!(
                    trace, comparison.oracle.trace,
                    "seed {seed}, usize{bits} -O{opt}"
                );
            }
        }
    }
}
