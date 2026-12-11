use villanelle_v2::{check, codegen, script};

#[test]
fn the_completed_host_result_remains_the_owner_in_the_event_log() {
    let source = include_str!("host_stop_committed/stop.core");
    let (program, specs) = script::native_runs(source).unwrap();
    let proof = check::check(&program).unwrap();
    proof.revalidate().unwrap();
    let report = script::check(source);
    assert_eq!((report.runs, report.compared), (4, 4));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let old = std::env::var("RB27_VERSION").unwrap() == "old";
    for bits in [32, 64] {
        for level in [0, 2] {
            let counted = codegen::run_native_counted(&program, &specs[..1], bits, level).unwrap();
            let [(end, events)] = counted.runs.as_slice() else { panic!("one run") };
            let trace = events.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
            println!("usize{bits} -O{level} {end} trace [{trace}]");
            let id = if old {1} else {2};
            assert_eq!(trace,format!("swap_lease(lease#1) -> ok {{lease#2}}; lease.release(lease#{id}) -> released {{}}"));
        }
    }
}
