//! Predicate decisions are visited in order and a found item borrows its source.
use std::fmt::Write;
use villanelle_v2::{check, codegen, load_surface_file_with_templates, script, surface};

const SOURCE: &str = include_str!("library_support/linear_search.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/linear_search.rails"
);

#[test]
fn the_first_decision_visits_only_its_slice_and_keeps_the_first_original_row() {
    let keys = [2, 0, 2, 1];
    let input = r#"[row {2, "a"}, row {0, "b"}, row {2, "c"}, row {1, "d"}]"#;
    let labels = ["a", "b", "c", "d"];
    let mut cases = String::new();
    let mut native = String::new();
    let mut targets = Vec::new();
    let mut count = 0;
    for start in 0..=keys.len() {
        for end in start..=keys.len() {
            for target in 0..=3 {
                // Infallible, disjoint failure, and both outcomes possible at one row.
                for stop in [None, Some(1), Some(target)] {
                    let args = match stop {
                        None => format!("first_in({input}, {start}, {end}, {target})"),
                        Some(stop) => format!("try_in({input}, {start}, {end}, {target}, {stop})"),
                    };
                    let answer = (start..end)
                        .find_map(|i| {
                            if Some(keys[i]) == stop {
                                Some(format!("done failed {{{:?}}}", labels[i]))
                            } else if keys[i] == target {
                                Some(format!("done found {{{:?}}}", labels[i]))
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| "done missing {}".into());
                    writeln!(cases, "//! run {args} => {answer}").unwrap();
                    count += 1;
                    if target == 2 && (start == 0 || end == keys.len()) {
                        writeln!(native, "//! run {args} => {answer}").unwrap();
                        targets.push(answer);
                    }
                }
            }
        }
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (180, 180));
    assert_eq!(count, 180);
    let (typed, abstract_types) = load_surface_file_with_templates(FILE).unwrap();
    for program in [&typed, &abstract_types.unwrap()] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, runs) = script::native_runs(&format!("{core}\n{native}")).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), targets.len());
            for ((end, trace), target) in results.iter().zip(&targets) {
                assert_eq!(&end.to_string(), target);
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn a_hit_depends_on_the_source_and_releases_the_predicate_loan() {
    let call = r#"after_search([row {2, "a"}, row {2, "b"}], 2)"#;
    for (consumer, end, clause) in [
        (SOURCE.to_owned(), "done read {2}", None),
        (
            SOURCE.replace("rule.key ← 9", r#"source.push(row {9, "later"})"#),
            "stuck X4 B1",
            Some("L3"),
        ),
    ] {
        let source = format!("{consumer}\n//! run {call} => {end}\n");
        let report = script::check_surface_entry(FILE, &source);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert_eq!(
            report.stuck_in.contains_key("after_search"),
            clause.is_some()
        );
        let program = surface::elaborate_with_files(FILE, &mut |path| {
            if path == FILE {
                Ok(consumer.clone())
            } else {
                std::fs::read_to_string(path).map_err(|e| e.to_string())
            }
        })
        .unwrap()
        .resolve()
        .unwrap();
        let checked = check::check(&program);
        if let Some(clause) = clause {
            let error = checked.unwrap_err();
            assert_eq!(
                (error.control.as_str(), error.clause),
                ("after_search", clause)
            );
        } else {
            checked.unwrap().revalidate().unwrap();
        }
    }
}

struct Observations {
    ranks: Vec<String>,
    answers: villanelle_v2::host::Script,
}

impl villanelle_v2::host::Host for Observations {
    fn call(
        &mut self,
        control: &villanelle_v2::typed::Control,
        args: &[villanelle_v2::oracle::Value],
        config: &villanelle_v2::oracle::Config,
    ) -> Result<villanelle_v2::host::Answer, String> {
        assert_eq!(control.name, "observe");
        let [rank] = args else {
            panic!("expected exactly one rank")
        };
        self.ranks.push(rank.to_string());
        self.answers.call(control, args, config)
    }
}

#[test]
fn the_predicate_stops_at_the_first_answer_and_receives_the_original_ranks() {
    use villanelle_v2::{differential, host};
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let rows = r#"[row {3, "a"}, row {2, "b"}, row {1, "c"}]"#;
    for (input, answers, end, ranks) in [
        (
            rows,
            "observe -> skipped; observe -> matched",
            r#"done found {"b"}"#,
            vec!["3", "2"],
        ),
        (
            rows,
            r#"observe -> failed {"stop"}"#,
            r#"done failed {"stop"}"#,
            vec!["3"],
        ),
        ("[]", "", "done missing {}", vec![]),
    ] {
        let directive = format!("//! run watched({input}) with [{answers}] => {end}");
        let (typed, runs) = script::native_runs(&format!("{core}\n{directive}\n")).unwrap();
        assert_eq!(runs.len(), 1);
        let run = &runs[0];
        for bits in [32, 64] {
            let mut observed = Observations {
                answers: host::Script {
                    answers: run.answers.clone().into(),
                },
                ranks: Vec::new(),
            };
            let result = differential::compare(
                &typed,
                &run.entry,
                run.arguments.clone(),
                &mut observed,
                &run.config(bits),
            );
            assert_eq!(result.verdict, differential::Verdict::Same);
            assert_eq!(result.oracle.end.to_string(), end);
            assert_eq!(observed.ranks, ranks);
            assert!(observed.answers.answers.is_empty());
            for opt in [0, 2] {
                let native = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
                assert_eq!(native.len(), 1);
                assert_eq!(native[0].0.to_string(), end);
            }
        }
    }
}
