//! A port script fixes the end and all payloads. The oracle, erased semantics
//! and native runs must give that end with no host events at either width.
use villanelle_v2::{check, codegen, differential, host, script, surface};

pub fn check_cases(path: &str, cases: &str, count: usize) {
    let report = script::check_surface_file(path, cases);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    let module = surface::elaborate_file(path).unwrap();
    let (program, runs) = script::native_surface_runs(&module, cases).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    assert_eq!(runs.len(), count);
    for bits in [32, 64] {
        let mut expected = Vec::new();
        for (run, case) in runs.iter().zip(cases.lines()) {
            let result = differential::compare(
                &program,
                &run.entry,
                run.arguments.clone(),
                &mut host::Script::default(),
                &run.config(bits),
            );
            assert_eq!(result.verdict, differential::Verdict::Same, "{case}");
            let end = case.split_once(" => ").unwrap().1;
            assert_eq!(result.oracle.end.to_string(), end, "{bits} bits, {case}");
            assert!(result.oracle.trace.is_empty(), "{case}");
            expected.push(end);
        }
        for level in [0, 2] {
            let native = codegen::run_native_batch(&program, &runs, bits, level).unwrap();
            assert_eq!(native.len(), count);
            for (i, ((end, trace), want)) in native.iter().zip(&expected).enumerate() {
                assert_eq!(&end.to_string(), want, "case {i}, {bits} bits, -O{level}");
                assert!(trace.is_empty(), "case {i}, {bits} bits, -O{level}");
            }
        }
    }
}
