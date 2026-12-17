//! The mutants aimed at an opening of a cell (`src/mutate.rs`,
//! `SecondOpening` and `AccessOpened`), in a program written by hand and in
//! generated ones (`src/generate/valid/cells.rs`, oracle section 16.223),
//! and the cells that the harness draws for a run.

use villanelle_v2::generate::{self, Coverage};
use villanelle_v2::int::Int;
use villanelle_v2::mutate::{Class, Kind, Mutant, classify, mutate};
use villanelle_v2::oracle::{Config, Value};
use villanelle_v2::rng::Rng;
use villanelle_v2::{check, fuzz, resolve, script, text};

/// A control that is lent a cell and opens it; a cell that a name owns,
/// opened and written; a struct of two cells, one of them opened twice.
const OPENINGS: &str = r#"
struct pair {first : cell⟨u32⟩, second : cell⟨u32⟩}

control lent(held : &cell⟨u32⟩) ■ { done {} }
    ⊤ ▷ q : &~u32 := &~open(held)
    ⊤ ▷ q ← q +% 1
    ⊤ ▷ ■ done {}

control sample() ■ { got {x : u32, y : u32} }
    ⊤ ▷ c : cell⟨u32⟩ := cell(4)
    ⊤ ▷ q : &~u32 := &~open(c)
    ⊤ ▷ q ← q +% 1
    ⊤ ▷ p : pair := pair {cell(1), cell(2)}
    ⊤ ▷ a : &~u32 := &~open(p.first)
    ⊤ ▷ a ← a +% 7
    ⊤ ▷ g : &~u32 := &~open(p.first)
    ⊤ ▷ y : u32 := g
    ⊤ ▷ ■ got {contents(▾c), y}
//! run lent(3) => done done {} leaves (4)
//! run sample() => done got {5, 8}
"#;

fn of_the_openings(mutants: &[Mutant]) -> Vec<&Mutant> {
    mutants
        .iter()
        .filter(|mutant| matches!(mutant.kind, Kind::SecondOpening | Kind::AccessOpened))
        .collect()
}

/// Each name bound to an opening has, before each statement that mentions
/// it, a second opening of its cell, and the root of the cell's place
/// bound to a fresh name where the root is no borrow name: the parameter
/// `held` is one, and has no such mutant. Every one of the seven is stuck
/// where the name is used after its opening ended (X4 [B1]): a second
/// opening ends the first, and so does the move of the cell or of the
/// struct that holds it ([B6]). The checker rejects each, by [L3] or,
/// where a later statement reads what moved, by [O2], as it rejects every
/// stuck mutant of the program. An opening has no mutant of
/// the kinds of another borrow: a shared opening is no form of the core.
#[test]
fn a_second_opening_or_a_move_under_an_opening_is_stuck_and_rejected_l3() {
    let original = script::check(OPENINGS);
    assert!(original.failures.is_empty(), "{:?}", original.failures);
    assert_eq!((original.runs, original.compared), (2, 2));
    let tree = text::parse(OPENINGS).expect("reads");
    check::check(&resolve::resolve(&tree).expect("resolves")).expect("accepts");

    let mutants = mutate(&tree);
    let made: Vec<(Kind, &str, &str)> = of_the_openings(&mutants)
        .into_iter()
        .map(|mutant| (mutant.kind, mutant.control.as_str(), mutant.detail.as_str()))
        .collect();
    assert_eq!(
        made,
        [
            (
                Kind::SecondOpening,
                "lent",
                "`&~open(held)` before statement 1, which mentions `q`"
            ),
            (
                Kind::SecondOpening,
                "sample",
                "`&~open(c)` before statement 2, which mentions `q`"
            ),
            (
                Kind::AccessOpened,
                "sample",
                "`c` before statement 2, which mentions `q`"
            ),
            (
                Kind::SecondOpening,
                "sample",
                "`&~open(p.first)` before statement 5, which mentions `a`"
            ),
            (
                Kind::AccessOpened,
                "sample",
                "`p` before statement 5, which mentions `a`"
            ),
            (
                Kind::SecondOpening,
                "sample",
                "`&~open(p.first)` before statement 7, which mentions `g`"
            ),
            (
                Kind::AccessOpened,
                "sample",
                "`p` before statement 7, which mentions `g`"
            ),
        ]
    );
    assert!(
        mutants
            .iter()
            .all(|mutant| !matches!(mutant.kind, Kind::ConflictingBorrow | Kind::AccessLent)),
        "an opening has a mutant of the kinds of another borrow"
    );

    let runs = [
        ("lent".to_string(), vec![Value::Int(Int::from_u64(3))]),
        ("sample".to_string(), Vec::new()),
    ];
    let config = Config::default();
    // A second opening conflicts with the loan of the first ([L3]), and
    // so does the move of the struct before the last use of an opening of
    // one of its cells ([L3] (c)). A root that a later statement reads is
    // read after it moved, which is what the checker says first ([O2]).
    let clauses = ["L3", "L3", "O2", "L3", "O2", "L3", "L3"];
    for (mutant, clause) in of_the_openings(&mutants).into_iter().zip(clauses) {
        let Class::Stuck(stuck) = classify(mutant, &runs, 1, &config) else {
            panic!("{} is not stuck", mutant.detail);
        };
        assert_eq!((stuck.state, stuck.clause), (4, "B1"), "{}", mutant.detail);
        let typed = resolve::resolve(&mutant.program).expect("the mutant resolves");
        let refused = check::check(&typed).expect_err("the dead opening is rejected");
        assert_eq!(refused.clause, clause, "{}", mutant.detail);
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
    assert!(stuck >= 7, "{stuck} stuck mutants");
}

/// The coverage of the program above counts each form of a cell: the
/// three cells made, the four openings, and the contents taken once.
#[test]
fn the_coverage_counts_the_forms_of_a_cell() {
    let tree = text::parse(OPENINGS).expect("reads");
    let mut coverage = Coverage::new();
    coverage.observe(&tree);
    for (name, count) in [
        ("cell-made", Some(3)),
        ("cell-opened", Some(4)),
        ("cell-contents", Some(1)),
        ("byte-view", None),
    ] {
        assert_eq!(coverage.counts.get(name).copied(), count, "{name}");
    }
    // What `cell(e)` holds and what `contents(e)` consumes are walked too.
    let within = "control inner() ■ { got {x : u32} }\n    ⊤ ▷ ■ got {contents(cell(4 +% 1))}\n";
    let mut coverage = Coverage::new();
    coverage.observe(&text::parse(within).expect("reads"));
    for name in ["cell-contents", "cell-made", "wrap-add"] {
        assert_eq!(coverage.counts.get(name).copied(), Some(1), "{name}");
    }
}

/// RG20. The harness draws the arguments of a run by the types of the
/// parameters, and a cell has the values of what it holds ([E-Cell]): a
/// `cell⟨[u32]⟩` is given vectors, some with elements, and a `cell⟨u32⟩`
/// numbers other than 0. Before, every cell was given 0, which is no
/// vector, so every run of a control with a cell of a vector among its
/// parameters was no execution, and the campaign reported each.
#[test]
fn a_run_is_given_cells_that_hold_values_of_their_types_rg20() {
    let source = r#"
control takes(queue : &cell⟨[u32]⟩, count : cell⟨u32⟩) ■ { done {n : usize, c : u32} }
    ⊤ ▷ q : &~[u32] := &~open(queue)
    ⊤ ▷ n : usize := len(q)
    ⊤ ▷ ■ done {n, contents(▾count)}
"#;
    let program = villanelle_v2::load(source).expect("resolves");
    let config = Config::default();
    let mut rng = Rng::new(7);
    let runs = generate::entry_runs(&mut rng, &program, &config, 24);
    assert_eq!(runs.len(), 24);
    let (mut longest, mut greatest) = (0, 0u64);
    for (control, arguments) in &runs {
        assert_eq!(control, "takes");
        assert!(config.fits_in_program(
            &program,
            &arguments[0],
            &program.controls[0].parameters[0].ty
        ));
        let Value::Vector(items) = &arguments[0] else {
            panic!("a cell of a vector was given {:?}", arguments[0]);
        };
        longest = longest.max(items.len());
        let Value::Int(count) = &arguments[1] else {
            panic!("a cell of a number was given {:?}", arguments[1]);
        };
        greatest = greatest.max(count.to_i128().and_then(|n| u64::try_from(n).ok()).unwrap());
    }
    assert!(longest >= 1, "every vector drawn is empty");
    assert!(greatest >= 1, "every number drawn is 0");
}

/// Generated programs with an episode (seeds 19 and 94 of slice 5; seed
/// 18, with three episodes, takes ten times as long; seed 94 stands for
/// seed 32 since 17 December 2026, whose program gained an episode of
/// `await first` and has no episode of a cell since, oracle section
/// 16.239): the campaign of
/// each, with its mutants, has no finding, so no mutant with a stuck run
/// is accepted; its second openings and its moves under an opening, of
/// the four controls that a program with cells declares and of its
/// episode, are each rejected with a stuck run; and its runs evaluate the
/// rules of a cell.
#[test]
fn the_mutants_of_generated_openings_are_rejected_with_their_stuck_runs() {
    let options = fuzz::Options {
        mutants: true,
        slice: 5,
        seconds: 60,
        ..fuzz::Options::default()
    };
    for (seed, second, moved) in [(19, 12, 1), (94, 12, 2)] {
        let report = fuzz::campaign(seed, 1, &options);
        assert!(
            report.findings.is_empty(),
            "seed {seed}: {:#?}",
            report.findings
        );
        assert_eq!(report.accepted, 1, "seed {seed}");
        for rule in ["E-Cell", "E-Open", "B6"] {
            assert!(report.rules.contains(rule), "seed {seed}: no run by {rule}");
        }
        for name in ["cell-made", "cell-opened", "cell-contents"] {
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
            count(Kind::SecondOpening),
            Some((second, 0, second, second)),
            "seed {seed}"
        );
        assert_eq!(
            count(Kind::AccessOpened),
            Some((moved, 0, moved, moved)),
            "seed {seed}"
        );
    }
}

/// One program of slice 5 in four has cells, and a statement of phase 5
/// in such a program is an episode one time in two: of the first 900
/// programs, 225 declare the struct of two cells and the four controls,
/// and 142 of those have an episode besides (an opening that no declared
/// control makes: the four have four between them). The five declarations
/// stand after every other declaration of their program, in one order, so
/// that the controls before them, and the runs that the harness draws for
/// those, are what they were; since 16 December 2026 the four controls of
/// a program with promises stand after them, for the same reason (oracle
/// section 16.232). A program without them holds no cell. Of the
/// programs with cells, 142 had an episode until then; five of those
/// with promises too changed from their first episode of a promise on,
/// and of them seeds 200 and 426 have no episode of a cell any more, and
/// seeds 206, 702 and 823 have one now. Since 17 December 2026 the three
/// controls of a program in which an episode of `await first` began stand
/// last (oracle section 16.239), and the programs of seeds 32, 142 and 199,
/// changed from their first episode of the form on, have no episode of a
/// cell any more, and that of seed 220 has one now: 143 became 141.
#[test]
fn one_program_in_four_has_cells_declared_after_every_other_declaration() {
    use villanelle_v2::syntax::Declaration;
    const DECLARED: [&str; 5] = [
        "shared_pair",
        "bump_shared",
        "exchange_shared",
        "refill_shared",
        "append_shared",
    ];
    let (mut with_cells, mut with_an_episode) = (0, 0);
    let (mut sharing, mut members, mut sets) = (0, 0, 0);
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
        let spawns = counted("spawn-borrowed-cell");
        assert_eq!(spawns > 0, names.contains(&"update_shared"), "seed {seed}");
        if spawns > 0 {
            assert!(names.contains(&DECLARED[0]), "seed {seed}");
            let source = program.print();
            let written = source.matches("spawn update_shared(&").count() as u64;
            let pools = source.matches("tasks⟨update_shared⟩ :=").count() as u64;
            assert_eq!(spawns, written, "seed {seed}");
            assert!(
                pools > 0 && (pools..=2 * pools).contains(&spawns),
                "seed {seed}"
            );
            sharing += 1;
            members += spawns;
            sets += pools;
        }
        if !names.contains(&DECLARED[0]) {
            for name in ["cell-made", "cell-opened", "cell-contents"] {
                assert_eq!(counted(name), 0, "seed {seed}: {name}");
            }
            assert!(
                DECLARED.iter().all(|declared| !names.contains(declared)),
                "seed {seed}"
            );
            continue;
        }
        with_cells += 1;
        // The four controls of a program with promises come last, and
        // after them the three of a program with `await first`.
        let names = match names
            .iter()
            .position(|name| *name == "give_promised" || *name == "gives_first")
        {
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
        assert!(counted("cell-opened") >= 4, "seed {seed}");
        if counted("cell-opened") > 4 {
            with_an_episode += 1;
        }
    }
    assert_eq!((with_cells, with_an_episode), (225, 141));
    assert_eq!((sharing, sets, members), (45, 54, 80));
}
