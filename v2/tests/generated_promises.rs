//! The promises that the generator of slice 5 writes
//! (`src/generate/valid/promises.rs`, oracle section 16.232): the mutants
//! aimed at a promise and at `take` (`src/mutate.rs`, `AbandonGiven` and
//! `MoveTaken`) in a program written by hand and in generated ones, the
//! rate and the place of the declarations of a program with promises, the
//! runs of the harness, none of which starts at a control that holds an
//! end of a link, and the runs that come to rest.

use villanelle_v2::generate::{self, Coverage};
use villanelle_v2::int::Int;
use villanelle_v2::mutate::{Class, Kind, Mutant, classify, mutate};
use villanelle_v2::oracle::{Config, Value};
use villanelle_v2::rng::Rng;
use villanelle_v2::{check, fuzz, resolve, script, text};

/// A member that is given a promise and gives; a member that takes, and
/// gives what it took or abandons, under the arms of its `take`; a task
/// that gives and takes on one link, and takes on another what a member
/// gives.
const LINKS: &str = r#"
async control giver(g : promise⟨u32⟩, x : u32) ■ { gave {} │ back {v : u32} }
    ⊤ ▷ d : Δ give(g, x) ▸ given {} │ gone {v}
    d.given ▷ ■ gave {}
    d.gone ▷ ■ back {v}

async control passer(f : future⟨u32⟩, g : promise⟨u32⟩) ■ { done {} }
    ⊤ ▷ ~mine : future⟨u32⟩ := f
    ⊤ ▷ t : Δ await take(&~mine) ▸ given {v} │ abandoned {} │ cancelled {}
    t.given ▷ d : Δ give(g, v) ▸ given {} │ gone {b}
    ¬t.given ▷ a : Δ abandon(g) ▸ done {}
    ⊤ ▷ ■ done {}

async control sample(n : u32) ■ { got {x : u32} }
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}
    ⊤ ▷ d : Δ give(g, n) ▸ given {} │ gone {b}
    ⊤ ▷ t : Δ await take(&~f) ▸ given {v} │ abandoned {} │ cancelled {}
    t.given ▷ x : u32 := v
    ¬t.given ▷ x : u32 := 0
    ⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {h, ~k}
    ⊤ ▷ ~pool : tasks⟨giver⟩ := tasks⟨giver⟩()
    ⊤ ▷ spawn giver(h, x +% 1) into pool
    ⊤ ▷ s : Δ await take(&~k) ▸ given {w} │ abandoned {} │ cancelled {}
    ⊤ ▷ a : Δ await next(pool) ▸ gave {} │ back {u} │ empty {}
    a.empty ▷ ⊥
    ¬a.empty ▷ e : Δ await next(pool) ▸ gave {} │ back {r} │ empty {}
    ¬a.empty ∧ ¬e.empty ▷ ⊥
    s.given ▷ ■ got {w}
    ¬s.given ▷ ■ got {x}
//! run sample(3) => done got {4}
"#;

fn of_the_promises(mutants: &[Mutant]) -> Vec<&Mutant> {
    mutants
        .iter()
        .filter(|mutant| matches!(mutant.kind, Kind::AbandonGiven | Kind::MoveTaken))
        .collect()
}

/// After each `give` or `abandon` of a promise held by a name, an
/// `abandon` of the name, under the guard of the statement; before each
/// `take` through a name, the name moved to a fresh one, under the guard
/// of the `take`. The four of `giver` and `sample` are stuck where the
/// consumed name is read (X2 [O2]): the second `abandon` reads a promise
/// that the `give` consumed, in the member too, which the run spawns, and
/// the `take` borrows a future that moved. No run spawns `passer`, whose
/// three are rejected all the same. The checker rejects each of the
/// seven by [O2], as it rejects every stuck mutant of the program. They
/// come after every other mutant of the program.
#[test]
fn a_promise_consumed_twice_or_a_future_moved_before_its_take_is_stuck_and_rejected_o2() {
    let original = script::check(LINKS);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    assert_eq!((original.runs, original.compared), (1, 1));
    let tree = text::parse(LINKS).expect("reads");
    check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");

    let mutants = mutate(&tree);
    let made: Vec<(Kind, &str, &str)> = of_the_promises(&mutants)
        .into_iter()
        .map(|mutant| (mutant.kind, mutant.control.as_str(), mutant.detail.as_str()))
        .collect();
    assert_eq!(
        made,
        [
            (
                Kind::AbandonGiven,
                "giver",
                "`abandon(g)` after statement 0, which consumes it"
            ),
            (
                Kind::MoveTaken,
                "passer",
                "`mine` before statement 1, which takes through it"
            ),
            (
                Kind::AbandonGiven,
                "passer",
                "`abandon(g)` after statement 2, which consumes it"
            ),
            (
                Kind::AbandonGiven,
                "passer",
                "`abandon(g)` after statement 3, which consumes it"
            ),
            (
                Kind::AbandonGiven,
                "sample",
                "`abandon(g)` after statement 1, which consumes it"
            ),
            (
                Kind::MoveTaken,
                "sample",
                "`f` before statement 2, which takes through it"
            ),
            (
                Kind::MoveTaken,
                "sample",
                "`k` before statement 8, which takes through it"
            ),
        ]
    );
    let first = mutants
        .iter()
        .position(|mutant| matches!(mutant.kind, Kind::AbandonGiven | Kind::MoveTaken))
        .expect("a mutant of a promise");
    assert!(
        mutants[first..]
            .iter()
            .all(|mutant| matches!(mutant.kind, Kind::AbandonGiven | Kind::MoveTaken)),
        "the mutants of a promise come after every other"
    );

    // Each statement made stands where its detail says, under the guard of
    // the statement it is made for.
    let printed = |program: &villanelle_v2::syntax::Program| -> Vec<String> {
        program.print().lines().map(str::to_string).collect()
    };
    let lines = printed(&tree);
    for mutant in of_the_promises(&mutants) {
        let changed = printed(&mutant.program);
        let at = (0..changed.len())
            .find(|&line| lines.get(line) != changed.get(line))
            .expect("a line made");
        assert_eq!(changed[at + 1..], lines[at..], "{}", mutant.detail);
        let (made, next) = (&changed[at], &lines[at]);
        let guard = |line: &str| line.split(" ▷ ").next().unwrap().to_string();
        match mutant.kind {
            Kind::AbandonGiven => {
                let given = &lines[at - 1];
                assert!(
                    given.contains("Δ give(g") || given.contains("Δ abandon(g"),
                    "{}: after {given}",
                    mutant.detail
                );
                assert!(made.ends_with("Δ abandon(g) ▸ done {}"), "{made}");
                assert_eq!(guard(made), guard(given), "{}", mutant.detail);
            }
            _ => {
                assert!(
                    next.contains("await take(&~"),
                    "{}: before {next}",
                    mutant.detail
                );
                assert!(made.contains(" := "), "{made}");
                assert_eq!(guard(made), guard(next), "{}", mutant.detail);
            }
        }
    }

    let runs = [("sample".to_string(), vec![Value::Int(Int::from_u64(3))])];
    let config = Config::default();
    for mutant in of_the_promises(&mutants) {
        let typed = resolve::resolve(&mutant.program).expect("the mutant resolves");
        if mutant.control == "passer" {
            let refused = check::check(&typed).expect_err("the consumed name is rejected");
            assert_eq!(refused.clause, "O2", "{}", mutant.detail);
            continue;
        }
        let Class::Stuck(stuck) = classify(mutant, &runs, 1, &config) else {
            panic!("{} is not stuck", mutant.detail);
        };
        assert_eq!(stuck.state, 2, "{}: {stuck:?}", mutant.detail);
        let refused = check::check(&typed).expect_err("the consumed name is rejected");
        assert_eq!(refused.clause, "O2", "{}", mutant.detail);
    }
    let mut stuck = 0;
    for mutant in &mutants {
        if let Class::Stuck(_) = classify(mutant, &runs, 1, &config) {
            let typed = resolve::resolve(&mutant.program).expect("a stuck mutant resolves");
            assert!(
                check::check(&typed).is_err(),
                "accepted with a stuck run: {:?} {}",
                mutant.kind,
                mutant.detail
            );
            stuck += 1;
        }
    }
    assert!(stuck >= 4, "{stuck} stuck mutants");
}

/// A `give` in the body of a loop, a `take` in the work of a boundary, and
/// a `take` through a borrow name.
const NESTED: &str = r#"
async control looped(n : u32) ■ { done {} }
    ⊤ ▷ s : ↻ l(~i : u8 := 0) {
        ⊢ i ≤ 2
        ⊤ ▷ t : ? i < 2
        t.true ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}
        t.true ▷ d : Δ give(g, n) ▸ given {} │ gone {b}
        t.true ▷ ↑ l(i + 1)
        t.false ▷ □ out {}
    } ▸ out {}
    ⊤ ▷ ■ done {}

async control bounded(n : u32) ■ { got {x : u32} │ none {} }
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}
    ⊤ ▷ d : Δ give(g, n) ▸ given {} │ gone {b}
    ⊤ ▷ w : boundary {
        ⊤ ▷ t : Δ await take(&~f) ▸ given {v} │ abandoned {} │ cancelled {}
        t.given ▷ ■ got {v}
        ¬t.given ▷ ■ none {}
    } contingency (m : string) {
        ⊤ ▷ ⊥
    }
    w.done ▷ ⊥

async control through(r : &~future⟨u32⟩) ■ { got {x : u32} │ none {} }
    ⊤ ▷ t : Δ await take(&~r) ▸ given {v} │ abandoned {} │ cancelled {}
    t.given ▷ ■ got {v}
    ¬t.given ▷ ■ none {}

//! run looped(3) => done done {}
//! run bounded(3) => done got {3}
"#;

/// The two kinds reach a statement in the body of a loop and in the work
/// of a boundary, where each mutant is stuck X2 and rejected by [O2], and
/// leave alone a `take` through a borrow name: moving the borrow would
/// move no future.
#[test]
fn a_promise_in_a_loop_or_a_boundary_is_mutated_there_and_a_borrowed_future_is_not_o2() {
    let original = script::check(NESTED);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    assert_eq!((original.runs, original.compared), (2, 2));
    let tree = text::parse(NESTED).expect("reads");
    check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");

    let mutants = mutate(&tree);
    let made: Vec<(Kind, &str, &str)> = of_the_promises(&mutants)
        .into_iter()
        .map(|mutant| (mutant.kind, mutant.control.as_str(), mutant.detail.as_str()))
        .collect();
    assert_eq!(
        made,
        [
            (
                Kind::AbandonGiven,
                "looped",
                "`abandon(g)` after statement 2, which consumes it"
            ),
            (
                Kind::AbandonGiven,
                "bounded",
                "`abandon(g)` after statement 1, which consumes it"
            ),
            (
                Kind::MoveTaken,
                "bounded",
                "`f` before statement 0, which takes through it"
            ),
        ]
    );
    let lines: Vec<String> = tree.print().lines().map(str::to_string).collect();
    let config = Config::default();
    for (mutant, (inside, entry)) in of_the_promises(&mutants).into_iter().zip([
        (Some("↻ l("), "looped"),
        (None, "bounded"),
        (Some("boundary {"), "bounded"),
    ]) {
        // The statement made stands within the loop or the boundary where
        // the statement it is made for does.
        let changed: Vec<String> = mutant.program.print().lines().map(str::to_string).collect();
        let at = (0..changed.len())
            .find(|&line| lines.get(line) != changed.get(line))
            .expect("a line made");
        if let Some(inside) = inside {
            let opened = lines[..at]
                .iter()
                .rposition(|line| line.contains(inside))
                .unwrap_or_else(|| panic!("{}: not within `{inside}`", mutant.detail));
            let closed = lines[opened..at]
                .iter()
                .any(|line| line.trim_start().starts_with('}'));
            assert!(!closed, "{}: after the end of `{inside}`", mutant.detail);
        }
        let runs = [(entry.to_string(), vec![Value::Int(Int::from_u64(3))])];
        let Class::Stuck(stuck) = classify(mutant, &runs, 1, &config) else {
            panic!("{} is not stuck", mutant.detail);
        };
        assert_eq!(stuck.state, 2, "{}: {stuck:?}", mutant.detail);
        let typed = resolve::resolve(&mutant.program).expect("the mutant resolves");
        let refused = check::check(&typed).expect_err("the consumed name is rejected");
        assert_eq!(refused.clause, "O2", "{}", mutant.detail);
    }
}

/// Before an episode that awaits, the generator ends what a task may not
/// hold where it can be stopped ([TK4], `Generator::discharge`). In the
/// program of seed 709 of slice 5, `v10`, which a stop does not release,
/// is given to `k0` before the first `await` of the episode in `g0`, and
/// the checker accepts the program; written without that, the program
/// holds `v10` at the `await` and the checker refuses it by [TK4].
#[test]
fn an_episode_that_awaits_ends_first_what_a_stop_cannot_release_tk4() {
    let source = fuzz::program_in(709, 5).print();
    let ended = source
        .find("d5.miss ▷ d11 : Δ k0(▾v10) ▸ done {}")
        .expect("`v10` is ended");
    let awaited = source
        .find("Δ await take(&~v17)")
        .expect("the episode awaits");
    assert!(ended < awaited, "`v10` is ended before the `await`");
    assert_eq!(fuzz::checker(&source, 60), fuzz::Checked::Accepted);
}

/// The coverage of the program above counts each form of a promise: two
/// made, three given, one abandoned, three taken; and that of a control
/// that abandons the one promise it makes.
#[test]
fn the_coverage_counts_the_forms_of_a_promise() {
    let tree = text::parse(LINKS).expect("reads");
    let mut coverage = Coverage::new();
    coverage.observe(&tree);
    for (name, count) in [
        ("promise-made", Some(2)),
        ("promise-given", Some(3)),
        ("promise-abandoned", Some(1)),
        ("promise-taken", Some(3)),
        ("cell-made", None),
    ] {
        assert_eq!(coverage.counts.get(name).copied(), count, "{name}");
    }
    let abandons = "control drops() ■ { done {} }\n    ⊤ ▷ p : Δ promise⟨u8⟩() ▸ made {g, f}\n    ⊤ ▷ a : Δ abandon(g) ▸ done {}\n    ⊤ ▷ ■ done {}\n";
    let mut coverage = Coverage::new();
    coverage.observe(&text::parse(abandons).expect("reads"));
    for name in ["promise-made", "promise-abandoned"] {
        assert_eq!(coverage.counts.get(name).copied(), Some(1), "{name}");
    }
}

/// Generated programs with episodes that await (seeds 3 and 8 of slice
/// 5; seed 8 has one that comes to rest): the
/// campaign of each, with its mutants, has no finding, so no mutant with
/// a stuck run is accepted; every `abandon` after a `give` or an
/// `abandon` and every future moved before its `take`, of the four
/// controls that a program with promises declares and of its episodes,
/// is rejected, those that a run reaches with a stuck run; and its runs
/// evaluate the rules of a promise. The mutants with no stuck run are of
/// a member that no episode of the program spawns, or of a statement
/// after a `take` that no run gets past: of seed 8, every `abandon` after
/// a `give` (one of its episode, after a `take` at rest, and three of
/// the members, which it spawns none of), and two of its three futures
/// moved (those of the two members that take).
#[test]
fn the_mutants_of_generated_promises_are_rejected_with_their_stuck_runs() {
    let options = fuzz::Options {
        mutants: true,
        slice: 5,
        seconds: 60,
        ..fuzz::Options::default()
    };
    for (seed, again, moved) in [(3, (5, 3), (5, 4)), (8, (4, 0), (3, 1))] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        for rule in ["E-Promise", "E-Give", "E-Take"] {
            assert!(report.rules.contains(rule), "seed {seed}: no run by {rule}");
        }
        for name in ["promise-made", "promise-given", "promise-taken"] {
            assert!(
                report.coverage.counts.contains_key(name),
                "seed {seed}: no {name}"
            );
        }
        let count = |kind| {
            report.kinds.get(&kind).map(|count| {
                (
                    count.mutants,
                    count.refused,
                    count.rejected,
                    count.rejected_stuck,
                )
            })
        };
        assert_eq!(
            count(Kind::AbandonGiven),
            Some((again.0, 0, again.0, again.1)),
            "seed {seed}"
        );
        assert_eq!(
            count(Kind::MoveTaken),
            Some((moved.0, 0, moved.0, moved.1)),
            "seed {seed}"
        );
    }
}

/// One program of slice 5 in four has promises: of the first 900
/// programs, 225 declare the four controls, and 131 of those have an
/// episode besides (a promise that no declared control makes). The four
/// declarations stand after every other declaration of their program, in
/// one order, so that the controls before them, and the runs that the
/// harness draws for those, are what they were. A program without them
/// holds no promise, but where an episode of `await first` makes one: the
/// three controls of the form stand after the four since 17 December 2026
/// (oracle section 16.239). The programs of seeds 317 and 703 have no
/// episode of a promise and make one in an episode of the form, so they
/// are counted with those that have: 131 became 133. Cell sharing
/// removed the promise at seed 309 and added promises at seeds 633 and
/// 839, bringing the count to 134 (review, generated cell sharing).
#[test]
fn one_program_in_four_has_promises_declared_after_every_other_declaration() {
    use villanelle_v2::syntax::Declaration;
    const DECLARED: [&str; 4] = [
        "give_promised",
        "take_promised",
        "relay_promised",
        "forget_promised",
    ];
    let (mut with_promises, mut with_an_episode) = (0, 0);
    for seed in 1..=900 {
        let program = fuzz::program_in(seed, 5);
        let names: Vec<&str> = program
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
            .collect();
        let mut coverage = Coverage::new();
        coverage.observe(&program);
        let counted = |name: &str| coverage.counts.get(name).copied().unwrap_or(0);
        let raced = names.contains(&"gives_first");
        if !names.contains(&DECLARED[0]) {
            for name in [
                "promise-made",
                "promise-given",
                "promise-abandoned",
                "promise-taken",
            ] {
                assert!(raced || counted(name) == 0, "seed {seed}: {name}");
            }
            assert!(
                DECLARED.iter().all(|declared| !names.contains(declared)),
                "seed {seed}"
            );
            continue;
        }
        with_promises += 1;
        let names = match names.iter().position(|name| *name == "gives_first") {
            Some(first) => &names[..first],
            None => &names[..],
        };
        assert_eq!(
            names[names.len() - DECLARED.len()..],
            DECLARED,
            "seed {seed}: {names:?}"
        );
        let declared = names.iter().filter(|name| DECLARED.contains(name)).count();
        assert_eq!(declared, DECLARED.len(), "seed {seed}: {names:?}");
        if counted("promise-made") > 0 {
            with_an_episode += 1;
        }
    }
    assert_eq!((with_promises, with_an_episode), (225, 134));
}

/// [W17]: no execution starts at a control whose signature holds an end
/// of a link, and the harness draws no value of one (`host.rs`): of a
/// program with promises it starts runs at its other controls, and at
/// none of the four that a program with promises declares.
#[test]
fn no_run_of_the_harness_starts_at_a_control_that_holds_an_end_of_a_link_w17() {
    let program = villanelle_v2::load(&fuzz::program_in(8, 5).print()).expect("resolves");
    let mut rng = Rng::new(8);
    let runs = generate::entry_runs(&mut rng, &program, &Config::default(), 6);
    assert!(!runs.is_empty());
    for (control, _) in &runs {
        let id = program.control(control).expect("a control");
        assert!(
            !program.controls[id]
                .parameters
                .iter()
                .any(|parameter| program.link_end_occurs(&parameter.ty)),
            "a run starts at `{control}`"
        );
    }
    let linked = program
        .controls
        .iter()
        .filter(|control| {
            control
                .parameters
                .iter()
                .any(|parameter| program.link_end_occurs(&parameter.ty))
        })
        .count();
    assert_eq!(linked, 4);
}

/// A run that comes to rest ends `deadlocked` ([E-Rest]), in the oracle,
/// in the erased semantics and in compiled code, and is no finding: seed 8
/// of slice 5 has an episode that takes before anyone can give. Its
/// campaign counts 16 such runs, and 32 compiled runs (each at `-O0` and
/// at `-O2`) that end so too, as the oracle's do.
#[test]
fn a_run_at_rest_ends_deadlocked_in_every_semantics_and_is_no_finding() {
    let options = fuzz::Options {
        slice: 5,
        native: true,
        seconds: 60,
        ..fuzz::Options::default()
    };
    let report = fuzz::campaign(8, 1, &options);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    assert_eq!(report.deadlocked, 16);
    assert_eq!(report.native_deadlocked, 32);
    assert!(report.rules.contains("E-Rest"));
    assert!(
        report
            .summary()
            .contains("16 of the runs come to rest and end `deadlocked`\n"),
        "{}",
        report.summary()
    );
}
