//! Exchanges and block moves in the programs of slice 5
//! (`src/generate/valid/moves.rs`, oracle section 16.637). The module's own
//! tests hold what each step leaves in a vector to the Rust library, and a
//! program without its moves to the one that was written before them.

use villanelle_v2::fuzz;
use villanelle_v2::generate::Coverage;

/// Of the first 900 programs of slice 5, 137 move elements, by both
/// operations, and none of slices 1 to 4 does. The counts were 131, 346 and 370
/// until 27 December 2026, when one program in four got a boundary with marked
/// parameters (oracle section 16.695). Some of these move elements too.
#[test]
fn programs_of_slice_five_alone_exchange_and_move_elements() {
    let counted = |slice: u8, seeds: std::ops::RangeInclusive<u64>| {
        let (mut programs, mut swaps, mut slides) = (0, 0, 0);
        for seed in seeds {
            let mut coverage = Coverage::new();
            coverage.observe(&fuzz::program_in(seed, slice));
            let count = |name: &str| coverage.counts.get(name).copied().unwrap_or(0);
            programs += usize::from(count("swap") + count("slide") > 0);
            swaps += count("swap");
            slides += count("slide");
        }
        (programs, swaps, slides)
    };
    assert_eq!(counted(5, 1..=900), (137, 375, 400));
    for slice in 1..=4 {
        assert_eq!(counted(slice, 1..=100), (0, 0, 0), "slice {slice}");
    }
}

/// The programs of seeds 14 and 19, with their mutants and their compiled
/// code: the checker accepts both, every mutant with a stuck run is refused,
/// and every compiled run ends as the oracle's does and leaves what it leaves.
#[test]
fn the_campaigns_of_generated_moves_have_no_finding_in_compiled_code_and_mutants() {
    let options = fuzz::Options {
        slice: 5,
        seconds: 60,
        mutants: true,
        native: true,
        ..fuzz::Options::default()
    };
    for seed in [14, 19] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        let count = |name: &str| report.coverage.counts.get(name).copied().unwrap_or(0);
        assert!(count("swap") + count("slide") > 0, "seed {seed}");
        assert!(report.native_runs > 0, "seed {seed}");
    }
}
