//! [U10] in the normal slice-5 campaign, from the original Rails source
//! through the checker and execution, with an independent loop and expected output.

use villanelle_v2::{fuzz, script};

#[test]
fn the_seeded_rails_source_varies_the_walk_and_the_ordered_observations() {
    let sources: Vec<_> = (1..=512)
        .filter_map(|seed| fuzz::rails_walk_source(seed, 200_000))
        .collect();
    let iterators: Vec<_> = sources
        .iter()
        .filter(|s| s.contains("implement iterator"))
        .collect();
    let maps: Vec<_> = sources
        .iter()
        .filter(|s| s.contains("∀ key, value ∈ table"))
        .collect();
    let vectors = sources
        .iter()
        .filter(|s| s.starts_with("control walk(values:"))
        .count();
    let ranges = sources
        .iter()
        .filter(|s| s.starts_with("control walk(low:"))
        .count();
    let owned: Vec<_> = sources
        .iter()
        .filter(|s| s.contains("∀ row ∈ ▾rows"))
        .collect();
    let texts: Vec<_> = sources
        .iter()
        .filter(|s| s.starts_with("control walk(text:"))
        .collect();
    assert_eq!(
        (vectors, iterators.len(), ranges, maps.len(), owned.len()),
        (29, 23, 37, 32, 32)
    );
    assert_eq!(
        sources.len(),
        vectors + iterators.len() + ranges + maps.len() + owned.len() + texts.len()
    );
    assert_eq!(texts.len(), 21);
    for form in [
        "text: string",
        "text: &string",
        "∀ item ∈",
        "∀ byte, item ∈",
        "text[a..b]",
        "║ ? item =",
        "■ auto",
    ] {
        assert!(texts.iter().any(|source| source.contains(form)), "{form}");
    }
    for fragment in [
        "■ auto",
        "■ seen {out: [[",
        "║ ? len(row) = 0",
        "║ ? len(row) = 1",
        "║ payload.push(",
        "║ out.push(row)",
        "walk([[]])",
    ] {
        assert!(
            owned.iter().any(|source| source.contains(fragment)),
            "{fragment}"
        );
    }
    for fragment in [
        "■ auto",
        "table: &u8 ⇀",
        "table: u8 ⇀",
        "║ ? value =",
        "║ position ←",
        "run walk(∅)",
        "run walk({255 ↦",
    ] {
        assert!(
            maps.iter().any(|source| source.contains(fragment)),
            "{fragment}"
        );
    }
    for fragment in [
        "■ auto",
        "it.source[it.at]",
        "it.source[len(it.source) - 1 - it.at]",
        "cursor {values, 0",
        "cursor {values, 3",
        "∀ item1 ∈ iter",
        "it.seen.push(value)",
    ] {
        assert!(
            iterators.iter().any(|source| source.contains(fragment)),
            "{fragment}"
        );
    }
    for fragment in [
        "∀ item ∈ values",
        "∀ i, item ∈ tail",
        "values: &[",
        "values: [",
        "tail := &values",
        "tail: &[",
        "■ auto",
        "■ seen {out: [u64]}",
        "║ ? item =",
        "out.push(u64(i))",
        " +| ",
        "//! run walk([])",
    ] {
        assert!(
            sources.iter().any(|source| source.contains(fragment)),
            "{fragment}"
        );
    }
    for source in &sources {
        let report = script::check_surface(source);
        assert!(
            report.failures.is_empty(),
            "{}\n{source}",
            report.failures.join("\n")
        );
        let inputs = if source.starts_with("control walk(low:") {
            4
        } else if source.starts_with("control walk(text:") && source.contains("text[a..b]") {
            9
        } else {
            3
        };
        assert_eq!((report.runs, report.compared), (inputs, inputs));
    }

    // Substituting an element for its position still checks and usually
    // returns the same length of vector. Its observable contents differ.
    let original = sources
        .iter()
        .find(|source| source.contains("out.push(u64(i))"))
        .unwrap();
    let wrong = original.replace("out.push(u64(i))", "out.push(u64(item))");
    assert!(
        !script::check_surface(&wrong).failures.is_empty(),
        "{wrong}"
    );
}

#[test]
fn generated_text_walks_visit_scalars_and_compare_with_every_byte() {
    let options = fuzz::Options {
        slice: 5,
        native: true,
        entries: 1,
        hosts: 1,
        ..Default::default()
    };
    for (seed, inputs) in [(26, 3), (184, 9)] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:?}",
            report.findings
        );
        let counts = report.rails_walks;
        assert_eq!((counts.text_programs, counts.accepted_pairs), (1, 1));
        assert_eq!(
            (counts.compared_pairs, counts.native_runs),
            (2 * inputs, 4 * inputs)
        );
        assert!(
            counts.reference_text_steps > counts.text_steps,
            "{counts:?}"
        );
        if seed == 26 {
            // Empty, a four-byte scalar, and a 14-byte string with six scalars.
            // The walk makes a final step at the end of each of the three inputs.
            assert_eq!((counts.text_steps, counts.reference_text_steps), (20, 36));
        }
    }

    let source = fuzz::rails_walk_source(184, options.fuel).unwrap();
    assert!(source.contains("∀ byte, item ∈ text[a..b]"));
    let wrong = source.replace("∀ byte, item ∈ text[a..b]", "∀ byte, item ∈ text");
    let report = script::check_surface(&wrong);
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    assert_eq!(report.runs, 9);
    assert!(
        report
            .failures
            .iter()
            .any(|line| line.contains("run walk: expected done seen")),
        "{:?}",
        report.failures
    );
}

#[test]
fn a_generated_text_walk_needs_boundaries_at_both_ends_of_its_slice() {
    let source = fuzz::rails_walk_source(184, 200_000).unwrap();
    let (body, _) = source.split_once("//! check").unwrap();
    let guard = "│ ? ¬is_scalar_boundary(text, a) ∨ ¬is_scalar_boundary(text, b) → ■ invalid\n";
    assert_eq!(body.matches(guard).count(), 1);
    let unchecked = body.replace(guard, "");
    let program = villanelle_v2::load_surface(&unchecked).unwrap();
    let error =
        villanelle_v2::check::check(&program).expect_err("the bound can be an interior byte");
    assert_eq!(error.clause, "P5");
    let cases = "//! run walk(\"é\", 1, 2) => stuck X7 E-Slice
//! run walk(\"é\", 0, 1) => stuck X7 E-Slice
//! run walk(\"é\", 0, 2) => done seen {[0, 233]}
";
    let report = script::check_surface(&format!("{unchecked}{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (3, 1));
}

#[test]
fn an_ordinary_native_campaign_checks_the_rails_walk_on_both_widths() {
    let seed = (1..=100)
        .find(|&seed| {
            fuzz::rails_walk_source(seed, 200_000)
                .is_some_and(|s| s.starts_with("control walk(values:"))
        })
        .expect("one of the first hundred seeds draws a walk");
    let options = fuzz::Options {
        slice: 5,
        native: true,
        entries: 1,
        hosts: 1,
        ..Default::default()
    };
    let report = fuzz::campaign(seed, 1, &options);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.programs, 1);
    let walks = report.rails_walks;
    assert_eq!(
        (
            walks.programs,
            walks.accepted_pairs,
            walks.compared_pairs,
            walks.native_runs
        ),
        (1, 1, 6, 12)
    );

    // The same seed has no surface companion on an earlier slice, and a
    // core-only replay is exactly the core program the caller supplied.
    let options = fuzz::Options {
        slice: 1,
        native: false,
        checker: false,
        ..options
    };
    let mut report = fuzz::campaign(seed, 1, &options);
    let options = fuzz::Options {
        slice: 5,
        ..options
    };
    fuzz::one_of(seed, fuzz::program_in(seed, 5), &options, &mut report);
    assert_eq!(report.rails_walks.programs, 0);
    assert!(!report.summary().contains("generated Rails walks"));
}

#[test]
fn generated_walks_of_an_iterator_copy_or_move_the_view_and_use_its_shared_items() {
    // Seed 28 walks a reverse shared cursor twice. Seed 125 moves a reverse
    // cursor that logs each call of next, including the item that exits early.
    for seed in [28, 125] {
        let options = fuzz::Options {
            slice: 5,
            native: true,
            entries: 1,
            hosts: 1,
            ..Default::default()
        };
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:?}",
            report.findings
        );
        let counts = report.rails_walks;
        assert_eq!(
            (
                counts.programs,
                counts.iterator_programs,
                counts.accepted_pairs,
                counts.compared_pairs,
                counts.native_runs
            ),
            (1, 1, 1, 6, 12)
        );
        let source = fuzz::rails_walk_source(seed, 200_000).unwrap();
        assert!(source.contains("implement iterator for cursor"));
        assert!(source.contains("value: &u16 ∈ it.*") || source.contains("value: &u8 ∈ it.*"));
        let wrong = if seed == 28 {
            assert!(source.contains("∀ item1 ∈ iter"));
            source.replace("it.source[len(it.source) - 1 - it.at]", "it.source[it.at]")
        } else {
            assert!(source.contains("■ seen {out, log}"));
            source.replace("it.seen.push(value)", "it.seen.push(0)")
        };
        // Both wrong implementations type-check and terminate. The first
        // changes traversal order, the second writes different observed values.
        let outcomes = script::check_surface(&wrong);
        assert!(outcomes.stuck.is_empty(), "{:?}", outcomes.stuck);
        assert_eq!(outcomes.runs, 3);
        assert!(
            outcomes
                .failures
                .iter()
                .any(|error| error.contains("run walk: expected")),
            "{:?}",
            outcomes.failures
        );
    }
}

#[test]
fn walking_a_generated_moved_cursor_twice_is_stuck_and_rejected_o2() {
    let source = fuzz::rails_walk_source(125, 200_000).unwrap();
    let (program, _) = source.split_once("//! check").unwrap();
    let wrong = program.replace(
        "│ ■ seen {out, log}\n╵",
        "│ ∀ extra ∈ iter\n│ ║ out.push(u64(extra))\n│ ■ seen {out, log}\n╵",
    );
    stuck_and_rejected_o2(&wrong, "[]");
}

fn stuck_and_rejected_o2(wrong: &str, input: &str) {
    let script = format!("{wrong}//! run walk({input}) => stuck X2 E-Var\n");
    let report = script::check_surface(&script);
    assert!(
        report.failures.is_empty(),
        "{}\n{script}",
        report.failures.join("\n")
    );
    assert_eq!(report.runs, 1);
    assert!(report.stuck_in.contains_key("walk"));
    let typed = villanelle_v2::load_surface(wrong).expect("the reused name still resolves");
    let error =
        villanelle_v2::check::check(&typed).expect_err("the original name moved into the walk");
    assert_eq!(error.clause, "O2");
}

#[test]
fn ordered_map_walks_match_sorted_entries_and_exhaustive_key_lookup_at_both_widths() {
    // Seed 12 exits in the middle of a 72-entry map held by value. Seed 116
    // walks all 67 entries of a shared map. Both input maps start with keys
    // 255 and 0, and the other keys arrive in the order of the seed's draw.
    for (seed, size) in [(12, 72), (116, 67)] {
        let options = fuzz::Options {
            slice: 5,
            native: true,
            entries: 1,
            hosts: 1,
            ..Default::default()
        };
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:?}",
            report.findings
        );
        let counts = report.rails_walks;
        assert_eq!(
            (
                counts.map_programs,
                counts.accepted_pairs,
                counts.compared_pairs,
                counts.native_runs
            ),
            (1, 1, 6, 12)
        );
        let source = fuzz::rails_walk_source(seed, 200_000).unwrap();
        let data = source
            .lines()
            .rfind(|line| line.starts_with("//! run"))
            .unwrap();
        let (_, literal) = data.split_once("walk({").unwrap();
        let (literal, _) = literal.split_once("})").unwrap();
        let keys: Vec<u8> = literal
            .split(',')
            .map(|entry| {
                let (key, _) = entry.split_once('↦').unwrap();
                key.trim().parse().unwrap()
            })
            .collect();
        assert_eq!(&keys[..2], &[255, 0]);
        assert_eq!(keys.len(), size);
        assert_eq!(
            keys.into_iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            size
        );
        assert!(source.contains("out.push(u64(key))"));
        let wrong = source.replace("out.push(u64(key))", "out.push(u64(value))");
        let result = script::check_surface(&wrong);
        assert_eq!(result.runs, 3);
        assert!(result.stuck.is_empty());
        assert!(
            result
                .failures
                .iter()
                .any(|message| message.contains("run walk: expected")),
            "{:?}",
            result.failures
        );
    }
}

#[test]
fn generated_integer_ranges_freeze_their_end_and_exclude_it() {
    let source_for = |seed| fuzz::rails_walk_source(seed, 200_000);
    let extreme = |fragment: &str| {
        (1..=16_384)
            .filter_map(source_for)
            .find(|s| s.starts_with("control walk(low:") && s.contains(fragment))
            .expect("an integer extreme exercised as a range bound")
    };
    for fragment in ["-9223372036854775808", "18446744073709551615"] {
        let report = script::check_surface(&extreme(fragment));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (4, 4));
    }
    let seed = (1..=1024)
        .find(|&seed| {
            source_for(seed).is_some_and(|s| s.contains("limit ← low") && !s.contains("→ ■ seen"))
        })
        .expect("a range whose bound changes on every iteration");
    let source = source_for(seed).unwrap();
    let options = fuzz::Options {
        slice: 5,
        entries: 1,
        hosts: 1,
        native: true,
        ..Default::default()
    };
    let report = fuzz::campaign(seed, 1, &options);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    let counts = report.rails_walks;
    assert_eq!(
        (
            counts.range_programs,
            counts.accepted_pairs,
            counts.compared_pairs,
            counts.native_runs
        ),
        (1, 1, 8, 16)
    );

    // The wrong program still accepts every input but loses the singleton
    // and longer ranges. The equal and reversed cases stay empty.
    let wrong = source.replace("low..limit", "low..low");
    let changed = script::check_surface(&wrong);
    assert!(changed.stuck.is_empty(), "{:?}", changed.stuck);
    assert_eq!(changed.runs, 4);
    assert_eq!(changed.failures.len(), 2, "{:?}", changed.failures);
    assert!(
        changed
            .failures
            .iter()
            .all(|msg| msg.contains("run walk: expected")),
        "{:?}",
        changed.failures
    );
}

#[test]
fn consuming_nested_vectors_preserves_each_moved_row_up_to_the_exit() {
    // Seed 39 moves each row into the output, including an empty inner row.
    // Seed 87 appends a marker to each moved row and exits before a length-one row.
    for seed in [39, 87] {
        let options = fuzz::Options {
            slice: 5,
            native: true,
            entries: 1,
            hosts: 1,
            ..Default::default()
        };
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:?}",
            report.findings
        );
        let counts = report.rails_walks;
        assert_eq!(
            (
                counts.owned_vector_programs,
                counts.accepted_pairs,
                counts.compared_pairs,
                counts.native_runs
            ),
            (1, 1, 6, 12)
        );
        let source = fuzz::rails_walk_source(seed, 200_000).unwrap();
        assert!(source.contains("∀ row ∈ ▾rows"));
        assert_eq!(counts.owned_mutants, 0);
        if seed == 39 {
            assert!(source.contains("out.push(row)"));
            let (program, _) = source.split_once("//! check").unwrap();
            let reused =
                program.replace("│ ■ seen {out}\n╵", "│ reuse := rows\n│ ■ seen {reuse}\n╵");
            stuck_and_rejected_o2(&reused, "[]");
            let reused_row =
                program.replace("║ out.push(row)", "║ out.push(row)\n│ ║ out.push(row)");
            stuck_and_rejected_o2(&reused_row, "[[3]]");
        } else {
            assert!(source.contains("║ ? len(row) = 1"));
            let wrong = source.replace("payload.push(242)", "payload.push(241)");
            let result = script::check_surface(&wrong);
            assert_eq!(result.runs, 3);
            assert!(result.stuck.is_empty());
            assert!(
                result
                    .failures
                    .iter()
                    .any(|error| error.contains("run walk: expected")),
                "{:?}",
                result.failures
            );
        }
    }
}

#[test]
fn the_mutant_campaign_counts_moved_rows_and_sources_at_both_widths() {
    // Includes both the mutable row that receives the marker and an early
    // exit. The witness for row reuse must reach the first push.
    let options = fuzz::Options {
        slice: 5,
        mutants: true,
        entries: 1,
        hosts: 1,
        ..Default::default()
    };
    let report = fuzz::campaign(87, 1, &options);
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    let walks = &report.rails_walks;
    assert_eq!(
        (
            walks.owned_vector_programs,
            walks.owned_mutants,
            walks.owned_rejected,
            walks.owned_stuck_runs
        ),
        (1, 2, 2, 4)
    );
    assert_eq!(walks.native_runs, 0);
    assert_eq!(
        report.mutants,
        report.kinds.values().map(|kind| kind.mutants).sum::<u64>()
    );
}

#[test]
fn a_walk_mutant_that_runs_out_of_fuel_saves_its_original_rails_and_inputs() {
    let dir = std::env::temp_dir().join(format!("vn2-owned-walk-replay-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_vn2"))
        .args([
            "fuzz",
            "--slice",
            "5",
            "--seed",
            "39",
            "--count",
            "1",
            "--mutants",
            "--mutant-fuel",
            "0",
            "--out",
        ])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    let summary = String::from_utf8(result.stdout).unwrap();
    assert!(
        summary.contains(
            "2 owned walk mutants, 2 rejected by O2, 0 inputs and widths stuck at X2 E-Var"
        ),
        "{summary}"
    );
    let mut kinds = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let file = entry.unwrap();
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.starts_with("seed39-rails-reuse-") {
            continue;
        }
        let source = std::fs::read_to_string(file.path()).unwrap();
        let kind = if source.contains("│ reuse := rows") {
            "vector"
        } else {
            "row"
        };
        assert!(
            name.starts_with(&format!("seed39-rails-reuse-{kind}-")) && name.ends_with(".rails"),
            "{name}"
        );
        assert!(source.contains("--mutants --mutant-fuel 0"));
        assert!(source.contains("∀ row ∈ ▾rows"));
        assert!(source.contains("usize 32 fuel 0 => stuck X2 E-Var"));
        assert!(source.contains("usize 64 fuel 0 => stuck X2 E-Var"));
        let replay = script::check_surface(&source);
        assert_eq!(replay.runs, 2);
        assert_eq!(replay.failures.len(), 2, "{:?}", replay.failures);
        let witnessed = script::check_surface(&source.replace("fuel 0 =>", "fuel 20000 =>"));
        assert!(witnessed.failures.is_empty(), "{:?}", witnessed.failures);
        assert_eq!(witnessed.runs, 2);
        kinds.push(kind);
    }
    kinds.sort_unstable();
    assert_eq!(kinds, ["row", "vector"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_mutant_campaign_checks_reuse_and_interference_only_for_the_moved_iterator() {
    let options = fuzz::Options {
        slice: 5,
        mutants: true,
        entries: 1,
        hosts: 1,
        ..Default::default()
    };
    // These copy and move witnesses also draw small ordinary core programs.
    // The full-size seed 125 is exercised directly in the iterator module.
    for (seed, expected) in [(253, (0, 0, 0)), (718, (1, 1, 2))] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:?}",
            report.findings
        );
        let walks = &report.rails_walks;
        assert_eq!(walks.iterator_programs, 1);
        for counts in [&walks.reused_cursors, &walks.read_logs] {
            assert_eq!(
                (counts.programs, counts.rejected, counts.stuck_runs),
                expected
            );
        }
        assert_eq!((walks.owned_mutants, walks.native_runs), (0, 0));
        assert_eq!(
            report.mutants,
            report.kinds.values().map(|kind| kind.mutants).sum::<u64>()
        );
    }
}
