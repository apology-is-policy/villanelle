//! [U10] in the normal slice-5 campaign, in the original Rails source and
//! against an explicit indexed loop on the original vector.

use villanelle_v2::{fuzz, script};

#[test]
fn the_seeded_rails_source_varies_the_walk_and_the_ordered_observations() {
    let sources: Vec<_> = (1..=512)
        .filter_map(|seed| fuzz::rails_walk_source(seed, 200_000))
        .collect();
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
        assert_eq!((report.runs, report.compared), (3, 3));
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
fn an_ordinary_native_campaign_checks_the_rails_walk_on_both_widths() {
    let seed = (1..=100)
        .find(|&seed| fuzz::rails_walk_source(seed, 200_000).is_some())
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
