//! Only a closed merge from the complete, reviewed ordering module qualifies.
use villanelle_v2::{load, script, surface, syntax, typed};

const ORDERING: &str = include_str!("../library/ordering.rails");
const CONSUMER: &str = r#"
import "unexpected-name.rails" as chosen

struct ascending {}
struct descending {}

implement chosen.comparator for ascending
│ type item := u8
│ control compare(rule: &self, left: &u8, right: &u8) ■ before │ equal │ after
│ │ ? left < right → ■ before
│ │ ? left = right → ■ equal
│ │ ■ after
│ ╵
╵

implement chosen.comparator for descending
│ type item := u8
│ control compare(rule: &self, left: &u8, right: &u8) ■ before │ equal │ after
│ │ ? left > right → ■ before
│ │ ? left = right → ■ equal
│ │ ■ after
│ ╵
╵

control up(input: [u8]) ■ result {output: [u8]}
│ rule := ascending {}
│ Δ chosen.sort(input, &rule): sorted {values}
│ ■ result {values}
╵

control down(input: [u8]) ■ result {output: [u8]}
│ rule := descending {}
│ Δ chosen.sort(input, &rule): sorted {values}
│ ■ result {values}
╵

//! run up([4, 2, 3]) => done result {[2, 3, 4]}
//! run down([2, 4, 3]) => done result {[4, 3, 2]}
"#;

fn elaborate(consumer: &str, module: &str) -> surface::Elaborated {
    surface::elaborate_with_files("app.rails", &mut |path| match path {
        "app.rails" => Ok(consumer.to_owned()),
        "unexpected-name.rails" | "ordering.rails" => Ok(module.to_owned()),
        _ => Err(format!("missing module {path}")),
    })
    .unwrap()
}

fn candidates(program: &typed::Program) -> Vec<(usize, usize)> {
    (0..program.controls.len())
        .filter_map(|id| {
            program
                .guarded_merge_comparator(id)
                .map(|compare| (id, compare))
        })
        .collect()
}

#[test]
fn the_complete_standard_module_binds_each_closed_merge_to_its_comparator() {
    let source = elaborate(CONSUMER, ORDERING);
    let program = source.resolve().unwrap();
    let pairs = candidates(&program);
    assert_eq!(pairs.len(), 2);
    assert_ne!(pairs[0].1, pairs[1].1);
    for (merge, compare) in pairs {
        assert_eq!(
            program.controls[merge].parameters[5].ty,
            program.controls[compare].parameters[0].ty
        );
    }
    let printed = source.closed_program().unwrap().print();
    assert!(candidates(&load(&printed).unwrap()).is_empty());
    let report = script::check(&format!(
        "{printed}\n//! run up([4, 2, 3]) => done result {{[2, 3, 4]}}\n"
    ));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}

#[test]
fn changing_the_module_or_supplying_its_usual_filename_retains_the_reference_body() {
    let near = format!("{ORDERING}\n┄ A private copy.\n");
    let usual = CONSUMER.replace("unexpected-name.rails", "ordering.rails");
    let program = elaborate(&usual, &near).resolve().unwrap();
    assert!(candidates(&program).is_empty());
    let report = script::check_surface_with_files("app.rails", &usual, &mut |path| {
        assert_eq!(path, "ordering.rails");
        Ok(near.clone())
    });
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}

#[test]
fn the_live_signatures_and_bodies_must_still_match_the_trusted_instances() {
    let mut source = elaborate(CONSUMER, ORDERING);
    let program = source.resolve().unwrap();
    let (merge, compare) = candidates(&program)[0];
    let slide = program.controls[merge]
        .body
        .as_ref()
        .unwrap()
        .bodies
        .iter()
        .flat_map(|b| &b.statements)
        .find_map(|s| match s.command {
            typed::Command::Decide {
                op_kind: typed::Operation::Control(id),
                ..
            } if id != compare => Some(id),
            _ => None,
        })
        .unwrap();
    for changed in [merge, slide, compare] {
        let mut edited = program.clone();
        let body = edited.controls[changed].body.as_mut().unwrap();
        body.bodies[0].statements[0].command = typed::Command::Impossible;
        assert_eq!(edited.guarded_merge_comparator(merge), None);
        let mut edited = program.clone();
        edited.controls[changed].parameters[0].ty = typed::Type::Bool;
        assert_eq!(edited.guarded_merge_comparator(merge), None);
    }
    let name = &program.controls[merge].name;
    let control = source
        .program
        .declarations
        .iter_mut()
        .find_map(|decl| match decl {
            syntax::Declaration::Control(control) if control.name == *name => Some(control),
            _ => None,
        })
        .unwrap();
    control.body = vec![syntax::Statement {
        selector: syntax::Selector::Top,
        command: syntax::Command::Exit {
            alternative: "merged".into(),
            payload: Vec::new(),
        },
        line: control.line,
    }];
    let edited = source.resolve().unwrap();
    assert_eq!(edited.guarded_merge_comparator(merge), None);
}
