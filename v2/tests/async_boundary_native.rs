//! Native supervision keeps the member, its owned request and its scheduling turn.
use villanelle_v2::{check, codegen, script};

fn compare_runs(source: &str) {
    let (program, specs) = script::native_runs(source).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let expected: Vec<_> = source
        .lines()
        .filter_map(|line| {
            let (_, outcome) = line.strip_prefix("//! run ")?.split_once(" => ")?;
            let (end, trace) = outcome.split_once(" trace [").unwrap();
            Some((end, trace.strip_suffix(']').unwrap()))
        })
        .collect();
    assert_eq!(expected.len(), specs.len());
    assert!(!specs.is_empty());
    for bits in [32, 64] {
        for opt in [0, 2] {
            let batch = codegen::run_native_counted(&program, &specs, bits, opt).unwrap();
            assert_eq!(batch.runs.len(), expected.len());
            for ((result, events), &(end, trace)) in batch.runs.iter().zip(&expected) {
                let events: Vec<_> = events.iter().map(ToString::to_string).collect();
                assert_eq!(result.to_string(), end, "usize{bits} -O{opt}");
                assert_eq!(events.join("; "), trace, "usize{bits} -O{opt}");
            }
        }
    }
}

#[test]
fn two_supervised_members_share_the_ready_pool_and_keep_their_owners() {
    compare_runs(include_str!("async_boundary_native/protected_members.core"));
}
