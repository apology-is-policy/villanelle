use villanelle_v2::{check, codegen, differential, host, script, surface};

pub fn check_native_cases(file: &str, source: &str, cases: &str, count: usize) {
    let report = script::check_surface_entry(file, &format!("{source}\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    let elaborated = surface::elaborate_file(file).unwrap();
    let (typed, runs) = script::native_surface_runs(&elaborated, cases).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    assert_eq!(runs.len(), count);
    for bits in [32, 64] {
        let expected: Vec<_> = runs
            .iter()
            .map(|run| {
                let mut replies = host::Script {
                    answers: run.answers.clone().into(),
                };
                let result = differential::compare(
                    &typed,
                    &run.entry,
                    run.arguments.clone(),
                    &mut replies,
                    &run.config(bits),
                );
                assert_eq!(result.verdict, differential::Verdict::Same);
                assert!(replies.answers.is_empty());
                (result.oracle.end.to_string(), result.oracle.trace)
            })
            .collect();
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(actual.len(), expected.len());
            for ((end, trace), (want, events)) in actual.iter().zip(&expected) {
                assert_eq!((&end.to_string(), trace), (want, events));
            }
        }
    }
}
