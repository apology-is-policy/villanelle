//! The `await first` that the generator of slice 5 writes
//! (`src/generate/valid/firsts.rs`, oracle section 16.239): the rate and
//! the place of the declarations of a program with the form, the operands
//! of each kind, the campaigns of programs with forms in the two semantics,
//! the checker, their mutants and compiled code, the runs that come to rest,
//! and RO27, which the first campaign found: an operation of the host that
//! completes with `cancelled` selects the form's own.

use villanelle_v2::fuzz;
use villanelle_v2::generate::{self, Coverage};
use villanelle_v2::oracle::Config;
use villanelle_v2::rng::Rng;
use villanelle_v2::syntax::Declaration;

/// The three controls that a program with the form declares, in order.
const DECLARED: [&str; 3] = ["gives_first", "exits_first", "waits_first"];

fn names(program: &villanelle_v2::syntax::Program) -> Vec<&str> {
    program
        .declarations
        .iter()
        .map(|declaration| match declaration {
            Declaration::Struct(declared) => declared.name.as_str(),
            Declaration::Variant(declared) => declared.name.as_str(),
            Declaration::Outcome(declared) => declared.name.as_str(),
            Declaration::Resource(declared) => declared.name.as_str(),
            Declaration::Boundary(declared) => declared.name.as_str(),
            Declaration::Function(declared) => declared.name.as_str(),
            Declaration::Control(declared) => declared.name.as_str(),
        })
        .collect()
}

/// One program of slice 5 in four may have the form, and declares the
/// three controls where an episode began: of the first 1,000 programs, 74
/// declare them, after every other declaration and in one order, so that
/// the controls before them, and the runs that the harness draws for
/// those, are what they were; each of the 74 has a form that no declared
/// control writes, and among them operations of the host, `take` and
/// `next`. A program without the declarations has no form.
#[test]
fn the_programs_with_an_episode_declare_await_first_after_every_other_declaration() {
    let (mut with_forms, mut with_an_episode) = (0, 0);
    let mut kinds = Coverage::new();
    // Seed 752 lost its episode to cell sharing. The next hundred
    // programs have eight more (review, generated cell sharing).
    for seed in 1..=1000 {
        let program = fuzz::program_in(seed, 5);
        let names = names(&program);
        let mut coverage = Coverage::new();
        coverage.observe(&program);
        let counted = |name: &str| coverage.counts.get(name).copied().unwrap_or(0);
        let forms = counted("first-host") + counted("first-take") + counted("first-next");
        if !names.contains(&DECLARED[0]) {
            assert_eq!(forms, 0, "seed {seed}");
            assert!(
                DECLARED.iter().all(|declared| !names.contains(declared)),
                "seed {seed}"
            );
            continue;
        }
        with_forms += 1;
        assert_eq!(
            names[names.len() - DECLARED.len()..],
            DECLARED,
            "seed {seed}: {names:?}"
        );
        // `waits_first` has a form of its own, with one `take`.
        assert!(counted("first-take") >= 1, "seed {seed}");
        if forms > 1 {
            with_an_episode += 1;
            kinds.observe(&program);
        }
    }
    assert_eq!((with_forms, with_an_episode), (74, 74));
    for name in ["first-host", "first-take", "first-next"] {
        assert!(kinds.counts.contains_key(name), "no {name}");
    }
}

/// [W17]: no run of the harness starts at a control whose signature holds
/// an end of a link: of a program with the form it starts runs at its other
/// controls, and at neither `gives_first` nor `waits_first`.
#[test]
fn no_run_of_the_harness_starts_at_a_declared_control_that_holds_a_link_w17() {
    let program = villanelle_v2::load(&fuzz::program_in(23, 5).print()).expect("resolves");
    let mut rng = Rng::new(23);
    let runs = generate::entry_runs(&mut rng, &program, &Config::default(), 6);
    assert!(!runs.is_empty());
    for (control, _) in &runs {
        assert!(
            control != "gives_first" && control != "waits_first",
            "a run starts at `{control}`"
        );
    }
}

/// RO27: in the first campaign of the form, four programs had stuck runs,
/// each where the host completed an operation of a form with `cancelled`,
/// which [E-Extern] allows and the operand does not list. The form selects
/// its own `cancelled` since: the campaign of each, in the two semantics
/// and the checker, has no finding, and its runs evaluate [E-First].
#[test]
fn a_host_that_completes_an_operation_of_a_form_with_cancelled_selects_the_forms_ro27() {
    let options = fuzz::Options {
        slice: 5,
        seconds: 60,
        ..fuzz::Options::default()
    };
    for seed in [105, 181, 186, 212] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        assert!(report.rules.contains("E-First"), "seed {seed}");
    }
}

/// Two programs whose episode depends on what is done before its form, as
/// before an `await`: in that of seed 7211 a value that a fault does not
/// release (`v5`, given to `k0`) is ended before the form, where the task
/// can be stopped ([TK4], `Generator::wait`), and in that of seed 3259 the
/// host operation of the form takes `v3`, which the statements after it
/// no longer read (`Generator::apply`). The campaign of each, in the two
/// semantics and the checker, has no finding.
#[test]
fn an_episode_ends_and_moves_names_as_an_await_does() {
    let options = fuzz::Options {
        slice: 5,
        seconds: 60,
        ..fuzz::Options::default()
    };
    for seed in [7211, 3259] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        assert!(report.rules.contains("E-First"), "seed {seed}");
    }
    let ended = fuzz::program_in(7211, 5).print();
    assert!(ended.contains("Δ k0(▾v5)"), "{ended}");
    let moved = fuzz::program_in(3259, 5).print();
    assert!(moved.contains("r27 : &~u64 := &~v1"), "{moved}");
}

/// Generated programs with episodes (seeds 23 and 28 of slice 5): the
/// campaign of each, with its mutants and its compiled code at `-O0` and
/// at `-O2`, has no finding, so no mutant with a stuck run is accepted and
/// every compiled run ends as the oracle's does, and the runs evaluate
/// [E-First].
#[test]
fn the_campaigns_of_generated_forms_have_no_finding_in_compiled_code_and_mutants() {
    let options = fuzz::Options {
        slice: 5,
        seconds: 60,
        mutants: true,
        native: true,
        ..fuzz::Options::default()
    };
    for seed in [23, 28] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        assert!(report.rules.contains("E-First"), "seed {seed}");
        assert!(report.native_runs > 0, "seed {seed}");
    }
}

/// In the generated forms every take is an explicit exclusive borrow
/// and each form has at most one host operation. Thus the typed coverage
/// gives an independent count of each new mutation kind. Check the same
/// seeds as the campaign with mutants, including the forms of members.
#[test]
fn each_kind_of_operand_has_its_mutant_after_the_earlier_kinds() {
    use villanelle_v2::mutate::{Kind, mutate};

    let kinds = [
        ("first-host", Kind::DenyFirstCancellation),
        ("first-take", Kind::TakeTwice),
        ("first-next", Kind::CountEmptied),
    ];
    let mut totals = [0; 3];
    for seed in 1..=40 {
        let program = fuzz::program_in(seed, 5);
        let mut coverage = Coverage::new();
        coverage.observe(&program);
        let mutants = mutate(&program);
        let is_form = |kind| kinds.iter().any(|(_, k)| *k == kind);
        let forms = &mutants[mutants.iter().take_while(|m| !is_form(m.kind)).count()..];
        assert!(forms.iter().all(|m| is_form(m.kind)), "seed {seed}");
        for (index, (name, kind)) in kinds.iter().enumerate() {
            let count = forms.iter().filter(|m| m.kind == *kind).count() as u64;
            assert_eq!(
                count,
                coverage.counts.get(*name).copied().unwrap_or(0),
                "seed {seed}: {name}"
            );
            totals[index] += count;
        }
    }
    assert!(totals.into_iter().all(|n| n > 0), "{totals:?}");
}

/// The first forty programs have no reachable empty arm in a form.
/// Include a generated set for which the read really runs. For each
/// kind require a stuck run in the mutated control and rejection of
/// the printed program. The duplicated site can also leave a name
/// unbound, as it does at seed 5.
#[test]
fn generated_operands_reach_all_three_failures() {
    use villanelle_v2::mutate::{Class, Kind, classify, mutate};

    for (seed, kind, state, rule, clause) in [
        (5, Kind::TakeTwice, 4, "B1", "O2"),
        (105, Kind::DenyFirstCancellation, 6, "E-Impossible", "P6"),
        (142, Kind::CountEmptied, 2, "E-Var", "O2"),
    ] {
        let options = fuzz::Options {
            slice: 5,
            seconds: 60,
            ..fuzz::Options::default()
        };
        let report = fuzz::campaign(seed, 1, &options);
        assert_eq!(report.accepted, 1, "seed {seed}");
        assert!(report.findings.is_empty(), "{:?}", report.findings);
        let program = fuzz::program_in(seed, 5);
        let typed = villanelle_v2::load(&program.print()).expect("the original resolves");
        let config = Config::default();
        let runs = generate::entry_runs(&mut Rng::new(seed), &typed, &config, 6);
        let found = mutate(&program)
            .into_iter()
            .filter(|m| m.kind == kind)
            .any(|m| {
                let Class::Stuck(at) = classify(&m, &runs, seed, &config) else {
                    return false;
                };
                if at.control != m.control || at.state != state || at.clause != rule {
                    return false;
                }
                let changed = villanelle_v2::load(&m.program.print()).expect("the mutant resolves");
                let error =
                    villanelle_v2::check::check(&changed).expect_err("stuck mutant accepted");
                assert_eq!(error.control, m.control);
                assert_eq!(error.clause, clause);
                true
            });
        assert!(
            found,
            "seed {seed} needs a {kind:?} stuck at X{state} {rule}"
        );
    }
}
