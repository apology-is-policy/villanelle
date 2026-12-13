//! Review finding RB30: compiled code checks the stack on a call within a
//! cycle of the call graph, and nowhere else (the author's choice of
//! 13 December 2026).

use std::collections::BTreeSet;

use villanelle_v2::codegen::{Unit, units_in_cycles};
use villanelle_v2::{resolve, script, text};

const CYCLES: &str = include_str!("native_stack/cycles.core");

/// Each kind of edge closes a cycle: a decision (`count`, `even` and `odd`),
/// a capture (`captured`), an `await` (`descend`), a `spawn` (`fan`) and the
/// supervision of a named boundary (`layer` and `nested`). A unit that calls
/// into a cycle (`entry`, `run_descend`, `run_fan`), or that a unit on one
/// calls (`leaf`, the function `twice`), is on none.
#[test]
fn the_units_on_a_cycle_are_those_that_reach_themselves_rb30() {
    let report = script::check(CYCLES);
    assert_eq!(report.runs, 7);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let program = resolve::resolve(&text::parse(CYCLES).unwrap()).unwrap();
    let control = |name: &str| {
        Unit::Control(
            program
                .controls
                .iter()
                .position(|control| control.name == name)
                .unwrap_or_else(|| panic!("no control {name}")),
        )
    };
    let boundary = |name: &str| {
        Unit::Boundary(
            program
                .boundaries
                .iter()
                .position(|boundary| boundary.name == name)
                .unwrap_or_else(|| panic!("no boundary {name}")),
        )
    };
    let expected: BTreeSet<Unit> = [
        control("count"),
        control("even"),
        control("odd"),
        control("captured"),
        control("descend"),
        control("fan"),
        control("nested"),
        boundary("layer"),
    ]
    .into_iter()
    .collect();
    let found = units_in_cycles(&program);
    assert_eq!(found, expected);
    for name in ["leaf", "entry", "run_descend", "run_fan"] {
        assert!(!found.contains(&control(name)), "{name} is on no cycle");
    }
    assert!(!found.contains(&Unit::Function(0)), "twice is on no cycle");
}
