//! Typed recursive inputs for the differential harness ([E-Box], [I12]).

use std::collections::BTreeSet;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::fuzz;
use villanelle_v2::generate::entry_runs;
use villanelle_v2::host::{Arithmetic, draw_outcome, draw_value_in_program};
use villanelle_v2::oracle::{Config, End, Value};
use villanelle_v2::rng::Rng;
use villanelle_v2::{resolve, text};

const SOURCE: &str = r#"
variant chain {link {next : box⟨chain⟩} │ leaf {flag : bool}}
variant endless {link {next : box⟨endless⟩}}
outcome pending {next {more : box⟨outcome⟨pending⟩⟩}}
extern control source() ■ { built {tree : box⟨chain⟩} }

control inspect(tree : box⟨chain⟩) ■ { kept {tree : box⟨chain⟩} }
    ⊤ ▷ ■ kept {▾tree}

control sample() ■ { kept {tree : box⟨chain⟩} }
    ⊤ ▷ s : Δ source() ▸ built {tree}
    ⊤ ▷ ■ kept {▾tree}

control no_input(tree : endless) ■ { returned }
    ⊤ ▷ ■ returned
"#;

fn depth(tree: &Value) -> usize {
    match tree {
        Value::Variant {
            constructor_name,
            fields,
            ..
        } => match (constructor_name.as_str(), fields.as_slice()) {
            ("leaf", [Value::Bool(_)]) => 0,
            ("link", [next]) => 1 + depth(next),
            _ => panic!("bad chain constructor: {tree:?}"),
        },
        _ => panic!("expected a chain, got {tree:?}"),
    }
}

#[test]
fn boxed_entries_and_extern_results_contain_finite_values_of_the_declared_type() {
    let program = resolve::resolve(&text::parse(SOURCE).unwrap()).unwrap();
    let config = Config::default();
    let mut entry_depths = BTreeSet::new();
    let mut host_depths = BTreeSet::new();
    for seed in 1..=32 {
        for (entry, args) in entry_runs(&mut Rng::new(seed), &program, &config, 1) {
            assert_ne!(entry, "no_input");
            let mut host = Arithmetic(fuzz::host_of(&program, seed, 5));
            let result = compare(&program, &entry, args.clone(), &mut host, &config);
            assert_eq!(result.verdict, Verdict::Same);
            let End::Done {
                alternative,
                payload,
            } = result.oracle.end
            else {
                panic!("{entry} seed {seed}: {}", result.oracle.end);
            };
            assert_eq!(alternative, "kept");
            let [tree] = &payload[..] else {
                panic!("expected one tree")
            };
            if entry == "inspect" {
                assert_eq!(args, payload);
                entry_depths.insert(depth(tree));
            } else {
                assert_eq!(entry, "sample");
                host_depths.insert(depth(tree));
            }
        }
    }
    for depths in [entry_depths, host_depths] {
        assert!(
            depths.contains(&0) && depths.iter().any(|d| *d >= 2),
            "{depths:?}"
        );
    }
}

#[test]
fn a_box_cycle_without_a_leaf_supplies_no_entry() {
    let program = resolve::resolve(&text::parse(SOURCE).unwrap()).unwrap();
    let control = program
        .controls
        .iter()
        .find(|c| c.name == "no_input")
        .unwrap();
    let mut resources = 0;
    let value = draw_value_in_program(
        &program,
        &mut Rng::new(1),
        &control.parameters[0].ty,
        &[],
        &Config::default(),
        &mut resources,
    );
    assert_eq!(value, None);
    let id = program
        .outcomes
        .iter()
        .position(|o| o.name == "pending")
        .unwrap();
    assert_eq!(
        draw_outcome(
            &program,
            &mut Rng::new(1),
            id,
            &Config::default(),
            &mut resources
        ),
        None
    );
}
