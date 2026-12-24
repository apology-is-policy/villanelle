//! Promises (the author's choices of 14 and 15 December 2026 for the port
//! of phase 8, `docs/v2/sharing-proposal.md` section 3.2): `promise⟨τ⟩()`
//! makes a link and its two ends, a `promise⟨τ⟩` that gives and a
//! `future⟨τ⟩` that waits ([E-Promise], [E-Give], [E-Abandon], [E-Take],
//! [E-Rest], [W17], [T2], [C1] of the core), in the core text, the oracle
//! and the erased semantics. The checker's rules for them are held in
//! `promise_rules.rs`, and compiled code in `promises_native.rs`. The C
//! header of a program that uses one is not written yet: `vn2 emit-c`
//! refuses such a program, by name, and the refusal is a stand-in that the
//! last test of this file holds.

use std::collections::{BTreeMap, BTreeSet};

use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::expand::{self, Reason};
use villanelle_v2::host::Script;
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, FrameRefusal, Value, run};
use villanelle_v2::{check, codegen, erased, script, text};

const CLAUSES: &str = include_str!("promises/e_promise.core");

/// The controls of the clause file in which a run is stuck, each with the
/// state it is stuck in. A promise is an obligation ([E-Scope],
/// [E-Assign], [E-Temp]), an end that has moved is no operand ([E-Var]),
/// and `take` reads the future through its borrow, where it is awaited
/// and where the task has the turn again ([B1]).
const STUCK: &[(&str, &str)] = &[
    ("dead_at_the_await", "X4 B1"),
    ("forgotten", "X5 E-Scope"),
    ("forgotten_in_a_struct", "X5 E-Scope"),
    ("given_twice", "X2 E-Var"),
    ("promise_overwritten", "X5 E-Assign"),
    ("promise_read_and_dropped", "X5 E-Temp"),
    ("taken_after_it_moved", "X2 E-Var"),
    // The member of `ended_while_waiting`, where it has the turn again.
    ("takes_through", "X4 B1"),
];

/// How often each rule of a link is applied in the runs of the clause
/// file, counted by hand from the file, run by run: the links made, the
/// promises given (to the link or back to the giver), the promises
/// abandoned (by `abandon`, by a fault and by a stop), the `take`s at
/// which a task gave up its turn, and the runs that came to rest with no
/// request of the host to stop.
const RULES: &[(&str, u64)] = &[
    ("E-Promise", 96),
    ("E-Give", 67),
    ("E-Abandon", 14),
    ("E-Take", 44),
    ("E-Rest", 6),
];

#[test]
fn a_link_has_two_ends_e_promise_e_give_e_abandon_e_take_e_rest() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 71);
    // Every run that is not stuck, and the one that is no execution apart,
    // ends in the erased semantics as in the oracle, the six that end
    // `deadlocked` among them, with the same events and in as many steps;
    // and where every scope has ended neither run has a link left.
    assert_eq!(report.compared, 62);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(
        stuck,
        [
            "X2 E-Var",
            "X4 B1",
            "X5 E-Assign",
            "X5 E-Scope",
            "X5 E-Temp"
        ]
    );
    let expected: BTreeMap<String, BTreeSet<String>> = STUCK
        .iter()
        .map(|(control, stuck)| (control.to_string(), BTreeSet::from([stuck.to_string()])))
        .collect();
    assert_eq!(expected.len(), STUCK.len());
    assert_eq!(report.stuck_in, expected);
    for control in ["dead_at_the_await", "takes_through"] {
        let said = &report.stuck_details[control];
        assert!(
            said.iter()
                .all(|detail| detail.contains("an assignment to its place ended it ([B2], [B4])"))
                && !said.is_empty(),
            "{control}: {said:?}"
        );
    }
    for (rule, count) in RULES {
        assert_eq!(
            report.rules.get(rule),
            Some(count),
            "{rule}: {:?}",
            report.rules
        );
    }
    // None of the four steps is an event: the clause file states the trace
    // of `quiet`, which has the two operations of its host and no other.
    assert!(CLAUSES.contains(
        "//! run quiet() with [note -> ok; note -> ok] => done got {7} trace [note(1) -> ok; note(2) -> ok]"
    ));
}

#[test]
fn the_core_text_of_a_promise_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    for written in [
        "struct both {g : promise⟨u32⟩, f : future⟨u32⟩}",
        "p : Δ promise⟨u32⟩() ▸ made {g, ~f}",
        "p : Δ promise⟨future⟨u32⟩⟩() ▸ made {g, f}",
        "d : Δ give(g, 7) ▸ given {} │ gone {value}",
        "d : Δ abandon(g) ▸ done {}",
        "t : Δ await take(&~f) ▸ given {value} │ abandoned {} │ cancelled {}",
        "t : Δ await take(r) ▸ given {value} │ abandoned {} │ cancelled {}",
        "t : Δ await take(&~s.f) ▸ given {value} │ abandoned {} │ cancelled {}",
        "async control takes_through(r : &~future⟨u32⟩)",
        "control drops_all(fs : [future⟨u32⟩])",
        "boundary gives_up(g : promise⟨u32⟩)",
    ] {
        assert!(first.contains(written), "{written}\n{first}");
    }
    // The program that was printed resolves, and runs as the file does.
    let again = format!(
        "{first}\n{}",
        CLAUSES
            .lines()
            .filter(|line| line.starts_with("//! run"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let report = script::check(&again);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (71, 62));
}

fn clauses() -> villanelle_v2::typed::Program {
    villanelle_v2::load(CLAUSES).expect("resolves")
}

/// The two ends of a link differ in what a scope owes them ([TK8]): a
/// promise is `must`, and holds an obligation that a fault or a stop
/// meets by abandoning it ([T3]); a future is `drop`. Neither is cloned
/// or compared, since there is one of each ([C1]). What holds one has its
/// kind ([T1]): a struct with a promise is `must`, and a struct or a
/// variant with a future alone is `drop`.
#[test]
fn a_promise_is_must_and_a_future_is_drop_tk8() {
    use villanelle_v2::typed::{Kind, Type};
    let program = clauses();
    let of = |name: &str| {
        program
            .structs
            .iter()
            .find(|declared| declared.name == name)
            .unwrap_or_else(|| panic!("no struct {name}"))
    };
    let both = of("both");
    let (promise, future) = (&both.fields[0].ty, &both.fields[1].ty);
    assert!(matches!(promise, Type::Promise(_)), "{promise}");
    assert!(matches!(future, Type::Future(_)), "{future}");
    // kind, holds an obligation, fault-releasable, compared
    let properties = |ty: &Type| {
        (
            program.kind(ty),
            program.holds_obligation(ty),
            program.is_fault_releasable(ty),
            program.is_comparable(ty),
        )
    };
    assert_eq!(properties(promise), (Kind::Must, true, true, false));
    assert_eq!(properties(future), (Kind::Drop, false, true, false));
    // Inside a vector the kind and the obligation are the element's.
    let vector = |ty: &Type| Type::Vector(Box::new(ty.clone()));
    assert_eq!(
        properties(&vector(promise)),
        (Kind::Must, true, true, false)
    );
    assert_eq!(
        properties(&vector(future)),
        (Kind::Drop, false, true, false)
    );
    // What the reader computed for each declaration.
    let declared: Vec<(&str, Kind, bool, bool, bool, bool)> = program
        .structs
        .iter()
        .map(|s| {
            (
                s.name.as_str(),
                s.kind,
                s.holds_obligation,
                s.fault_releasable,
                s.clonable,
                s.comparable,
            )
        })
        .chain(program.variants.iter().map(|v| {
            (
                v.name.as_str(),
                v.kind,
                v.holds_obligation,
                v.fault_releasable,
                v.clonable,
                v.comparable,
            )
        }))
        .collect();
    assert_eq!(
        declared,
        [
            ("both", Kind::Must, true, true, false, false),
            ("holder", Kind::Drop, false, true, false, false),
            ("inner", Kind::Drop, false, true, false, false),
            ("maybe", Kind::Drop, false, true, false, false),
        ]
    );
}

/// A run says how many links are when it ends. Where every scope has
/// ended there is none: every promise was given or abandoned and every
/// future has left its link. A run at rest ends the execution, and
/// releases nothing: its links stay (core, section 8, [E-Rest]). The two
/// semantics agree on each run, and the comparison holds them to the
/// count where every scope has ended.
#[test]
fn a_run_that_ends_leaves_no_link_and_a_run_at_rest_leaves_its_links() {
    let program = clauses();
    for (entry, links, rest) in [
        ("kept", 0, false),
        ("left_at_the_link", 0, false),
        ("gone_each_round", 0, false),
        ("faults_with_both", 0, false),
        // `terminate n` ends every scope of the entry's activation.
        ("ends_early", 0, false),
        ("alone", 1, true),
        ("waits_at_run", 1, true),
        ("each_waits_for_the_other", 2, true),
    ] {
        let outcome = compare(
            &program,
            entry,
            Vec::new(),
            &mut Script::default(),
            &Config::default(),
        );
        assert_eq!(outcome.verdict, Verdict::Same, "{entry}");
        let erased = outcome.erased.expect("the erased run");
        assert_eq!(
            (outcome.oracle.links, erased.links),
            (links, links),
            "{entry}"
        );
        assert_eq!(
            matches!(outcome.oracle.end, End::Deadlocked),
            rest,
            "{entry}: {}",
            outcome.oracle.end
        );
        assert_eq!(
            matches!(erased.end, erased::End::Deadlocked),
            rest,
            "{entry}: {}",
            erased.end
        );
        assert_eq!(
            outcome.oracle.rules.get("E-Rest").copied().unwrap_or(0),
            u64::from(rest),
            "{entry}"
        );
    }
}

/// Erased code has no behavior for a program that the ownership rules
/// refuse: the theorems of section 9 are of checked programs. Here the
/// work of a boundary in a loop moves a name of the body around the loop,
/// and the contingency restarts the loop, so that the name is not at the
/// `↑` as it was at the entry of the loop ([O6]). The oracle keeps what
/// has moved, and its run ends `done`. The erased run goes by the formulas
/// of [R3], whose bits the restart cleared: it finds the name available
/// where its scope ends, and destroys a future that left its link before.
/// It says so and ends `undefined`, and the comparison reports the two
/// ends. The first clause file of the promise had four programs of this
/// shape, which the comparison of the links found.
#[test]
fn a_program_that_breaks_o6_has_no_erased_behavior() {
    let source = "extern control tick() ■ { more {} │ enough {} } uses io\n\
        control drops(f : future⟨u32⟩) ■ { done {} }\n\
        ⊤ ▷ ■ done {}\n\
        control restarts_after_a_move() ■ { done {} } uses io\n\
        ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}\n\
        ⊤ ▷ a : Δ abandon(g) ▸ done {}\n\
        ⊤ ▷ lp : ↻ go() {\n\
        ⊤ ▷ t : Δ tick() ▸ more {} │ enough {}\n\
        t.enough ▷ □ out {}\n\
        t.more ▷ b : boundary {\n\
        ⊤ ▷ x : Δ drops(f) ▸ done {}\n\
        ⊤ ▷ fault \"again\"\n\
        } contingency (m : string) {\n\
        ⊤ ▷ recover ↑ go\n\
        }\n\
        t.more ▷ ↑ go()\n\
        } ▸ out {}\n\
        ⊤ ▷ ■ done {}\n\
        //! run restarts_after_a_move() with [tick -> more; tick -> enough] => done done\n";
    let report = script::check(source);
    assert_eq!(report.runs, 1);
    assert_eq!(report.compared, 0);
    assert_eq!(
        report.failures,
        [
            "line 19: run restarts_after_a_move: the oracle ends in `done done {}` and the erased run in `undefined: the end of a future on the link 0, which has no such end`"
        ]
    );
    // With the future moved before the loop, the program keeps [O6] and
    // the two runs agree.
    let kept = source
        .replace(
            "⊤ ▷ lp : ↻ go() {",
            "⊤ ▷ x : Δ drops(f) ▸ done {}\n⊤ ▷ lp : ↻ go() {",
        )
        .replace(
            "t.more ▷ b : boundary {\n⊤ ▷ x : Δ drops(f) ▸ done {}",
            "t.more ▷ b : boundary {",
        );
    assert_ne!(kept, source);
    let report = script::check(&kept);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
}

/// A link is storage that the execution asks for: where the host refuses
/// it, [E-Promise] is not applied and the execution ends `exhausted`
/// ([E-Exhaust]), in both semantics, in the instrumented run profile.
#[test]
fn a_link_that_the_host_refuses_ends_the_execution_exhausted_e_exhaust() {
    let program = clauses();
    let refused_after = |entry: &str, after: u64| {
        let config = Config {
            frame_refusal: Some(FrameRefusal {
                callee: "promise".to_string(),
                after,
            }),
            ..Config::default()
        };
        let outcome = compare(&program, entry, Vec::new(), &mut Script::default(), &config);
        assert_eq!(outcome.verdict, Verdict::Same, "{entry} after {after}");
        outcome
    };
    for (entry, after, made) in [("kept", 0, None), ("overwritten", 1, Some(&1))] {
        let outcome = refused_after(entry, after);
        assert!(
            matches!(outcome.oracle.end, End::Exhausted),
            "{entry}: {}",
            outcome.oracle.end
        );
        assert!(matches!(
            outcome.erased.expect("the erased run").end,
            erased::End::Exhausted
        ));
        assert_eq!(outcome.oracle.rules.get("E-Exhaust"), Some(&1), "{entry}");
        assert_eq!(outcome.oracle.rules.get("E-Promise"), made, "{entry}");
    }
    // Granted both of its links, the run ends as it does with no refusal.
    let outcome = refused_after("overwritten", 2);
    assert!(
        matches!(
            &outcome.oracle.end,
            End::Done { alternative, payload }
                if alternative == "first_gone" && payload == &[Value::Int(Int::from_u64(7))]
        ),
        "{}",
        outcome.oracle.end
    );
    assert_eq!(outcome.oracle.rules.get("E-Promise"), Some(&2));
    assert_eq!(outcome.oracle.rules.get("E-Exhaust"), None);
}

/// No execution starts with a control whose signature holds a promise or
/// a future, in a parameter, behind a borrow or in a payload: the other
/// end would be outside the execution (section 8, [W17]). Both semantics
/// refuse it before they look at the arguments.
#[test]
fn no_execution_starts_with_an_end_of_a_link_w17() {
    let program = clauses();
    for (entry, said) in [
        (
            "drops",
            "the parameter `f` of `drops` has the type `future⟨u32⟩`",
        ),
        (
            "giver",
            "the parameter `g` of `giver` has the type `promise⟨u32⟩`",
        ),
        (
            "takes_through",
            "the parameter `r` of `takes_through` has the type `&~future⟨u32⟩`",
        ),
        (
            "drops_all",
            "the parameter `fs` of `drops_all` has the type `[future⟨u32⟩]`",
        ),
        (
            "makes",
            "the payload field `g` of `makes` has the type `promise⟨u32⟩`",
        ),
    ] {
        let wanted = format!(
            "{said}, which holds a promise or a future: no execution starts with such a control ([W17])"
        );
        let ran = run(
            &program,
            entry,
            Vec::new(),
            &mut Script::default(),
            &Config::default(),
        );
        assert!(
            matches!(&ran.end, End::NotAnExecution(why) if *why == wanted),
            "{entry}: {}",
            ran.end
        );
        let ran = erased::run(
            &program,
            entry,
            Vec::new(),
            &mut Script::default(),
            &Config::default(),
        );
        assert!(
            matches!(&ran.end, erased::End::NotAnExecution(why) if *why == wanted),
            "{entry}: {}",
            ran.end
        );
    }
    // A control that makes its links itself is an entry.
    let ran = run(
        &program,
        "kept",
        Vec::new(),
        &mut Script::default(),
        &Config::default(),
    );
    assert!(matches!(ran.end, End::Done { .. }), "{}", ran.end);
}

const HANDLE: &str = "extern resource handle\n";
const SYNC: &str = "control c() ■ { out }\n";
const ASYNC: &str = "async control c() ■ { out }\n";
const OUT: &str = "⊤ ▷ ■ out\n";
const MADE: &str = "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}\n";
const MADE_TOO: &str = "⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {h, ~k}\n";
const TAKEN: &str = "▸ given {value} │ abandoned {} │ cancelled {}\n";
const MUST: &str = "is of a type of the kind `must`: what is promised is `copy` or `drop`, since what was given and is not taken is destroyed with the future";

/// What is refused where a program is read: its clause, its words, and
/// the program as the pieces that are put together.
fn refused() -> Vec<(&'static str, String, String)> {
    let must = |ty: &str| format!("`{ty}` {MUST}");
    let key = |ty: &str| {
        format!("the key type {ty} of a map holds a promise or a future, which are not compared")
    };
    let host = |what: &str, ty: &str| {
        format!(
            "{what} has the type `{ty}`, which holds a promise or a future: a host knows nothing of a link"
        )
    };
    let take = "`await take` takes an exclusive borrow of a future: `&~p`, or a name of the type `&~future⟨τ⟩`";
    let inside = "borrow types `&τ` and `&~τ` may not occur inside another type";
    let own = |text: &str| text.to_string();
    let cases: Vec<(&'static str, String, Vec<&str>)> = vec![
        // [W17]: what is promised has the kind `copy` or `drop`. A promise
        // is `must` itself, and so are a resource and what holds one, in a
        // parameter, behind a borrow, in a payload, in a field, and in a
        // struct that is declared after the one that promises it.
        (
            "W17",
            must("promise⟨promise⟨u32⟩⟩"),
            vec![
                SYNC,
                "⊤ ▷ p : Δ promise⟨promise⟨u32⟩⟩() ▸ made {g, f}\n",
                OUT,
            ],
        ),
        (
            "W17",
            must("future⟨handle⟩"),
            vec![HANDLE, "control c(f : future⟨handle⟩) ■ { out }\n", OUT],
        ),
        (
            "W17",
            must("future⟨b⟩"),
            vec![
                HANDLE,
                "struct a {f : future⟨b⟩}\nstruct b {h : handle}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            must("promise⟨[handle]⟩"),
            vec![HANDLE, "control c(f : &promise⟨[handle]⟩) ■ { out }\n", OUT],
        ),
        (
            "W17",
            must("future⟨cell⟨handle⟩⟩"),
            vec![
                HANDLE,
                "control c(f : &future⟨cell⟨handle⟩⟩) ■ { out }\n",
                OUT,
            ],
        ),
        (
            "W17",
            must("future⟨handle⟩"),
            vec![
                HANDLE,
                "control c() ■ { out {f : future⟨handle⟩} }\n⊤ ▷ ⊥\n",
            ],
        ),
        (
            "W17",
            must("future⟨handle⟩"),
            vec![
                HANDLE,
                "variant v {one {f : [future⟨handle⟩]} │ two {}}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            must("promise⟨b⟩"),
            vec![
                HANDLE,
                "struct b {h : handle}\n",
                SYNC,
                "⊤ ▷ p : Δ promise⟨b⟩() ▸ made {g, f}\n",
                OUT,
            ],
        ),
        (
            "W17",
            must("promise⟨box⟨handle⟩⟩"),
            vec![
                HANDLE,
                SYNC,
                "⊤ ▷ p : Δ promise⟨box⟨handle⟩⟩() ▸ made {g, f}\n",
                OUT,
            ],
        ),
        // A struct that promises a vector of itself holds its own promise.
        (
            "W17",
            must("promise⟨[s]⟩"),
            vec!["struct s {g : promise⟨[s]⟩}\n", SYNC, OUT],
        ),
        // [W17]: no key of a map holds a promise or a future.
        (
            "W17",
            key("future⟨u32⟩"),
            vec![SYNC, "⊤ ▷ m : future⟨u32⟩ ⇀ u32 := ∅\n", OUT],
        ),
        (
            "W17",
            key("b"),
            vec![
                "struct a {m : b ⇀ u32}\nstruct b {f : future⟨u32⟩}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            key("[promise⟨u32⟩]"),
            vec!["control c(m : &[[promise⟨u32⟩] ⇀ u32]) ■ { out }\n", OUT],
        ),
        // [W17]: no signature of an extern control holds one.
        (
            "W17",
            host(
                "the parameter `f` of the extern control `host`",
                "&~future⟨u32⟩",
            ),
            vec![
                "extern control host(f : &~future⟨u32⟩) ■ { done }\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            host(
                "the payload field `g` of the extern control `host`",
                "promise⟨u32⟩",
            ),
            vec![
                "extern control host() ■ { done {g : promise⟨u32⟩} }\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            host("the parameter `k` of the extern control `wait`", "&s"),
            vec![
                "struct s {inside : box⟨future⟨u32⟩⟩}\nextern async control wait(k : &s) ■ { done }\n",
                SYNC,
                OUT,
            ],
        ),
        // [W6]: no borrow and no view is promised.
        (
            "W6",
            own(inside),
            vec!["control c(f : future⟨&u32⟩) ■ { out }\n", OUT],
        ),
        (
            "W6",
            own(inside),
            vec![SYNC, "⊤ ▷ p : Δ promise⟨&~u32⟩() ▸ made {g, f}\n", OUT],
        ),
        (
            "W6",
            own(inside),
            vec!["control c(f : future⟨&[u8]⟩) ■ { out }\n", OUT],
        ),
        (
            "W6",
            own(inside),
            vec!["control c(f : future⟨&string⟩) ■ { out }\n", OUT],
        ),
        (
            "W6",
            own("view type `span` may not occur inside another type or borrow"),
            vec![
                "view struct span {first : &u32, last : &u32}\ncontrol c(f : future⟨span⟩) ■ { out }\n",
                OUT,
            ],
        ),
        // [T1]: an end of a link is never `copy`, and a struct does not
        // contain itself in what it waits for.
        (
            "T1",
            own("type `s` contains itself by value"),
            vec!["struct s {f : future⟨s⟩}\n", SYNC, OUT],
        ),
        (
            "T1",
            own("`copy struct s` has a field whose type is not `copy`"),
            vec!["copy struct s {f : future⟨u32⟩}\n", SYNC, OUT],
        ),
        (
            "T1",
            own("`copy struct s` has a field whose type is not `copy`"),
            vec!["copy struct s {g : promise⟨u32⟩}\n", SYNC, OUT],
        ),
        // [C1]: the operands of the four forms.
        (
            "C1",
            own("`promise⟨τ⟩` takes no operand"),
            vec![SYNC, "⊤ ▷ p : Δ promise⟨u32⟩(1) ▸ made {g, f}\n", OUT],
        ),
        (
            "C1",
            own("`promise` is written with the type of what it gives: `promise⟨τ⟩()`"),
            vec![SYNC, "⊤ ▷ p : Δ promise() ▸ made {g, f}\n", OUT],
        ),
        (
            "C1",
            own("`nosuch` is not a declared type"),
            vec![SYNC, "⊤ ▷ p : Δ promise⟨nosuch⟩() ▸ made {g, f}\n", OUT],
        ),
        (
            "C1",
            own("`give` takes 2 operands, the promise and the value"),
            vec![
                SYNC,
                MADE,
                "⊤ ▷ d : Δ give(g) ▸ given {} │ gone {value}\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("`give` takes a promise, found u32"),
            vec![
                SYNC,
                "⊤ ▷ d : Δ give(1, 2) ▸ given {} │ gone {value}\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("`give` takes a promise, found future⟨u32⟩"),
            vec![
                SYNC,
                MADE,
                "⊤ ▷ d : Δ give(f, 1) ▸ given {} │ gone {value}\n",
                OUT,
            ],
        ),
        // The promise is consumed: a borrow of one gives nothing.
        (
            "C1",
            own("`give` takes a promise, found &promise⟨u32⟩"),
            vec![
                SYNC,
                MADE,
                "⊤ ▷ d : Δ give(&g, 1) ▸ given {} │ gone {value}\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("a bool stands where u32 is expected"),
            vec![
                SYNC,
                MADE,
                "⊤ ▷ d : Δ give(g, true) ▸ given {} │ gone {value}\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("`abandon` takes 1 operand, the promise"),
            vec![SYNC, MADE, "⊤ ▷ d : Δ abandon(g, g) ▸ done {}\n", OUT],
        ),
        (
            "C1",
            own("`abandon` takes a promise, found future⟨u32⟩"),
            vec![SYNC, MADE, "⊤ ▷ d : Δ abandon(f) ▸ done {}\n", OUT],
        ),
        // `take` has an exclusive borrow of a future: no value, no shared
        // borrow, no place that is not mutable, and no promise.
        (
            "C1",
            own(take),
            vec![ASYNC, MADE, "⊤ ▷ t : Δ await take(f) ", TAKEN, OUT],
        ),
        (
            "C1",
            own(take),
            vec![ASYNC, MADE, "⊤ ▷ t : Δ await take(&f) ", TAKEN, OUT],
        ),
        (
            "C1",
            own("`f` is not a mutable place"),
            vec![
                ASYNC,
                "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}\n",
                "⊤ ▷ t : Δ await take(&~f) ",
                TAKEN,
                OUT,
            ],
        ),
        (
            "C1",
            format!("{take}, and the place has the type promise⟨u32⟩"),
            vec![
                ASYNC,
                "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {~g, f}\n",
                "⊤ ▷ t : Δ await take(&~g) ",
                TAKEN,
                OUT,
            ],
        ),
        (
            "C1",
            own("`await take` takes 1 operand, the future"),
            vec![ASYNC, MADE, "⊤ ▷ t : Δ await take(&~f, 1) ", TAKEN, OUT],
        ),
        // `take` on a future is awaited: the decision that is not awaited
        // takes from a vector, as before.
        (
            "C1",
            own("`take` requires a vector argument"),
            vec![ASYNC, MADE, "⊤ ▷ t : Δ take(&~f) ", TAKEN, OUT],
        ),
        // And it is awaited where a task may give up its turn ([W10]).
        (
            "W10",
            own("`await` occurs only in the body of an `async control`"),
            vec![SYNC, MADE, "⊤ ▷ t : Δ await take(&~f) ", TAKEN, OUT],
        ),
        // The other three are decided at once, and are no expressions.
        (
            "C1",
            own("`give` is not a control"),
            vec![
                ASYNC,
                MADE,
                "⊤ ▷ d : Δ await give(g, 1) ▸ given {} │ gone {value}\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("`abandon` is not a control"),
            vec![ASYNC, MADE, "⊤ ▷ d : Δ await abandon(g) ▸ done {}\n", OUT],
        ),
        (
            "C1",
            own("`promise⟨u32⟩` is not a control"),
            vec![ASYNC, "⊤ ▷ p : Δ await promise⟨u32⟩() ▸ made {g, f}\n", OUT],
        ),
        (
            "C1",
            own("`promise⟨u32⟩` is not a function"),
            vec![SYNC, "⊤ ▷ p : promise⟨u32⟩ := promise⟨u32⟩()\n", OUT],
        ),
        (
            "C1",
            own("`give` is not a function"),
            vec![
                "control c() ■ { out {x : u32} }\n",
                MADE,
                "⊤ ▷ ■ out {give(g, 1)}\n",
            ],
        ),
        // The alternatives are those of the contracts of section 3.
        (
            "C2",
            own("`made` has 2 payload fields, and 1 names are given"),
            vec![SYNC, "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g}\n", OUT],
        ),
        (
            "C2",
            own("`given` is not an alternative of `promise⟨u32⟩`"),
            vec![SYNC, "⊤ ▷ p : Δ promise⟨u32⟩() ▸ given {}\n", OUT],
        ),
        // A promise and a future have no field and no element, and are not
        // measured, compared, ordered or cloned; no formula mentions one.
        (
            "C1",
            own("`=` cannot compare values of type promise⟨u32⟩"),
            vec![
                "control c() ■ { out {x : bool} }\n",
                MADE,
                MADE_TOO,
                "⊤ ▷ ■ out {g = h}\n",
            ],
        ),
        (
            "C1",
            own("`=` cannot compare values of type future⟨u32⟩"),
            vec![
                "control c() ■ { out {x : bool} }\n",
                MADE,
                MADE_TOO,
                "⊤ ▷ ■ out {f = k}\n",
            ],
        ),
        (
            "C1",
            own("`<` does not order future⟨u32⟩s"),
            vec![
                "control c() ■ { out {x : bool} }\n",
                MADE,
                "⊤ ▷ ■ out {f < f}\n",
            ],
        ),
        (
            "C1",
            own("type `future⟨u32⟩` cannot be cloned"),
            vec![SYNC, MADE, "⊤ ▷ j : future⟨u32⟩ := clone(f)\n", OUT],
        ),
        (
            "C1",
            own("type `promise⟨u32⟩` cannot be cloned"),
            vec![SYNC, MADE, "⊤ ▷ j : promise⟨u32⟩ := clone(g)\n", OUT],
        ),
        (
            "C1",
            own("type `s` cannot be cloned"),
            vec![
                "struct s {f : future⟨u32⟩}\n",
                SYNC,
                MADE,
                "⊤ ▷ a : s := s {f}\n⊤ ▷ b : s := clone(a)\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("type `[future⟨u32⟩]` cannot be cloned"),
            vec![
                SYNC,
                MADE,
                "⊤ ▷ a : [future⟨u32⟩] := [f]\n⊤ ▷ b : [future⟨u32⟩] := clone(a)\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("type `[promise⟨u32⟩]` cannot be cloned"),
            vec![
                SYNC,
                MADE,
                "⊤ ▷ a : [promise⟨u32⟩] := [g]\n⊤ ▷ b : [promise⟨u32⟩] := clone(a)\n",
                OUT,
            ],
        ),
        (
            "C1",
            own("`len(…)` applies to vectors, strings and maps, not future⟨u32⟩"),
            vec![
                "control c() ■ { out {x : usize} }\n",
                MADE,
                "⊤ ▷ ■ out {len(f)}\n",
            ],
        ),
        (
            "C1",
            own("cannot access field `value` on `future⟨u32⟩`"),
            vec![
                "control c() ■ { out {x : u32} }\n",
                MADE,
                "⊤ ▷ ■ out {f.value}\n",
            ],
        ),
        (
            "C1",
            own("cannot index value of type `future⟨u32⟩`"),
            vec![
                "control c() ■ { out {x : u32} }\n",
                MADE,
                "⊤ ▷ ■ out {f[0]}\n",
            ],
        ),
        (
            "C1",
            own("`=` cannot compare values of type future⟨u32⟩"),
            vec!["control c(f : future⟨u32⟩) ⊢ f = f ■ { out }\n", OUT],
        ),
        // A function is given no end of a link by value, and gives none
        // ([W5a], [C1]).
        (
            "W5a",
            own("function parameter `x` has type `future⟨u32⟩`, which is not `copy` or `&τ`"),
            vec!["function f(x : future⟨u32⟩) : u32 := 1\n", SYNC, OUT],
        ),
        (
            "W5a",
            own("function parameter `x` has type `promise⟨u32⟩`, which is not `copy` or `&τ`"),
            vec!["function f(x : promise⟨u32⟩) : u32 := 1\n", SYNC, OUT],
        ),
        // A temporary is no operand for a parameter that borrows, of a
        // function or of a control. So what reads a temporary with a
        // future in it, and destroys it ([E-Temp]), is a field, an element
        // or `len`, and no call.
        (
            "C1",
            own("the argument of `n_of` for a parameter of type &holder is a place"),
            vec![
                "struct holder {f : future⟨u32⟩, n : u32}\nfunction n_of(h : &holder) : u32 := h.n\n",
                "control c() ■ { out {n : u32} }\n",
                MADE,
                "⊤ ▷ ■ out {n_of(holder {f, 4})}\n",
            ],
        ),
        (
            "C1",
            own("a slot of type &holder takes `&p` or a name of that type"),
            vec![
                "struct holder {f : future⟨u32⟩, n : u32}\n",
                "control reads(h : &holder) ■ { done {n : u32} }\n⊤ ▷ ■ done {h.n}\n",
                "control c() ■ { out {n : u32} }\n",
                MADE,
                "⊤ ▷ d : Δ reads(holder {f, 4}) ▸ done {n}\n⊤ ▷ ■ out {n}\n",
            ],
        ),
        // The same in the payloads of a declared outcome, whose kinds are
        // known after it is read, and in the keys there and in a variant.
        (
            "W17",
            must("future⟨handle⟩"),
            vec![
                HANDLE,
                "outcome seen {zero {f : future⟨handle⟩} │ other {}}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            must("future⟨b⟩"),
            vec![
                HANDLE,
                "outcome seen {zero {f : future⟨b⟩} │ other {}}\nstruct b {h : handle}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            key("b"),
            vec![
                "outcome seen {zero {m : b ⇀ u32} │ other {}}\nstruct b {f : future⟨u32⟩}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            key("b"),
            vec![
                "variant a {one {m : [b ⇀ u32]} │ two {}}\nstruct b {f : future⟨u32⟩}\n",
                SYNC,
                OUT,
            ],
        ),
        // A key that is declared after the map: its fields are not known
        // where the type of the map is read, so each kind of declaration
        // is asked again when all are. A variant after a variant; and a
        // key that holds a future through an outcome declared after the
        // payload, by itself and as the field of a struct.
        (
            "W17",
            key("b"),
            vec![
                "variant a {one {m : [b ⇀ u32]} │ two {}}\nvariant b {three {f : future⟨u32⟩} │ four {}}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            key("outcome⟨later⟩"),
            vec![
                "outcome seen {zero {m : outcome⟨later⟩ ⇀ u32} │ other {}}\noutcome later {two {f : future⟨u32⟩} │ three {}}\n",
                SYNC,
                OUT,
            ],
        ),
        (
            "W17",
            key("k"),
            vec![
                "outcome seen {zero {m : k ⇀ u32} │ other {}}\nstruct k {o : outcome⟨later⟩}\noutcome later {two {f : future⟨u32⟩} │ three {}}\n",
                SYNC,
                OUT,
            ],
        ),
        // A control with an end of a link in its signature is not pure
        // (fact logic, [I10]): what `give` selects depends on the link. So
        // it is given for no parameter of control type ([W14]).
        (
            "W14",
            own("`gives` is given for a parameter of control type, and is not pure"),
            vec![
                "control gives(g : promise⟨u32⟩) ■ { done {} }\n⊤ ▷ d : Δ give(g, 1) ▸ given {} │ gone {value}\n⊤ ▷ ■ done {}\n",
                "control apply(f : (promise⟨u32⟩) ■ {done {}}, g : promise⟨u32⟩) ■ { out }\n⊤ ▷ d : Δ f(g) ▸ done {}\n⊤ ▷ ■ out\n",
                SYNC,
                "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}\n⊤ ▷ a : Δ apply(gives, g) ▸ out {}\n",
                OUT,
            ],
        ),
        // Where a control named `promise` is declared, the form is not
        // read: `promise⟨u32⟩` names no control.
        (
            "C1",
            own("`promise⟨u32⟩` is not a control"),
            vec![
                "control promise(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n}\n",
                SYNC,
                "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}\n",
                OUT,
            ],
        ),
    ];
    cases
        .into_iter()
        .map(|(clause, message, pieces)| (clause, message, pieces.concat()))
        .collect()
}

#[test]
fn each_misuse_of_a_promise_is_refused_where_the_program_is_read() {
    let mut failures = Vec::new();
    let cases = refused();
    assert_eq!(cases.len(), 73);
    for (clause, message, source) in &cases {
        match villanelle_v2::load(source) {
            Ok(_) => failures.push(format!(
                "accepted, `{message}` [{clause}] expected:\n{source}"
            )),
            Err(error) if !error.contains(&format!("[{clause}]")) || !error.contains(message) => {
                failures.push(format!(
                    "{error}, `{message}` [{clause}] expected:\n{source}"
                ));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    // What each program is refused for is what it has too much: without
    // the resource, a future of the struct is taken, and a function reads
    // a future through a shared borrow.
    for source in [
        "struct a {f : future⟨b⟩}\nstruct b {h : u32}\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
        "struct a {m : u32 ⇀ b}\nstruct b {f : future⟨u32⟩}\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
        "struct s {f : future⟨[u32]⟩}\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
        "function f(x : &future⟨u32⟩) : u32 := 1\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
        "control host(f : &~future⟨u32⟩) ■ { done }\n⊤ ▷ ■ done\n",
        "variant a {one {m : [u32 ⇀ b]} │ two {}}\nvariant b {three {f : future⟨u32⟩} │ four {}}\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
        "outcome seen {zero {m : outcome⟨later⟩ ⇀ u32} │ other {}}\noutcome later {two {f : u32} │ three {}}\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
        "outcome seen {zero {m : u32 ⇀ k} │ other {}}\nstruct k {o : outcome⟨later⟩}\noutcome later {two {f : future⟨u32⟩} │ three {}}\ncontrol c() ■ { out }\n⊤ ▷ ■ out\n",
    ] {
        villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    }
}

/// `promise` and `future` are types only before `⟨`, and `give`, `abandon`
/// and `take` are no reserved names. A struct, a local, a function and a
/// control may have any of them: a declared control of the name is what a
/// decision calls, and a function of the name is called in an expression,
/// where none of the forms stands.
#[test]
fn a_declared_control_of_the_name_of_a_form_is_called() {
    let named = "struct future {n : u32}\n\
        struct promise {n : u32}\n\
        control c() ■ { out {a : u32} }\n\
        ⊤ ▷ give : future := future {1}\n\
        ⊤ ▷ abandon : promise := promise {2}\n\
        ⊤ ▷ take : u32 := 4\n\
        ⊤ ▷ ■ out {give.n + abandon.n + take}\n\
        //! run c() => done out {7}\n";
    let controls = "control promise(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 1}\n\
        control give(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 2}\n\
        control abandon(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 3}\n\
        async control take(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 4}\n\
        async control c() ■ { out {a : u32, b : u32, c : u32, d : u32} }\n\
        ⊤ ▷ w : Δ promise(10) ▸ done {a}\n\
        ⊤ ▷ x : Δ give(10) ▸ done {b}\n\
        ⊤ ▷ y : Δ abandon(10) ▸ done {c}\n\
        ⊤ ▷ z : Δ await take(10) ▸ done {d}\n\
        ⊤ ▷ ■ out {a, b, c, d}\n\
        //! run c() => done out {11, 12, 13, 14}\n";
    let functions = "function give(n : u32) : u32 := n +% 1\n\
        function abandon(n : u32) : u32 := n +% 2\n\
        function take(n : u32) : u32 := n +% 3\n\
        function promise(n : u32) : u32 := n +% 4\n\
        async control c() ■ { out {a : u32} }\n\
        ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}\n\
        ⊤ ▷ d : Δ give(g, give(7)) ▸ given {} │ gone {value}\n\
        ⊤ ▷ t : Δ await take(&~f) ▸ given {v} │ abandoned {} │ cancelled {}\n\
        t.given ▷ ■ out {promise(take(abandon(v)))}\n\
        ¬t.given ▷ ■ out {0}\n\
        //! run c() => done out {17}\n";
    for source in [named, controls, functions] {
        let report = script::check(source);
        assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
        assert_eq!((report.runs, report.compared), (1, 1), "{source}");
    }
    // The checker accepts each.
    for source in [named, controls, functions] {
        let program = villanelle_v2::load(source).expect("resolves");
        check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    }
}

/// A decision on a control that binds a name whose type holds a future is
/// not expanded (Theorem 4, [T2]): the scope of the name ends with the
/// call, and put in place it would end with the scope around the
/// decision, where a `give` between the two selects another alternative.
/// The expansion of the clause file keeps each such decision and names
/// it, and runs as the file does: expanded, `gone_with_its_scope` would
/// end `left`.
#[test]
fn a_callee_that_binds_a_future_is_not_expanded_theorem_4() {
    let program = text::parse(CLAUSES).expect("reads");
    let expansion = expand::expansion(&program).expect("it expands");
    let line = |holder: &str, decision: &str| -> u32 {
        let from = CLAUSES
            .lines()
            .position(|line| line.contains(&format!("control {holder}(")))
            .expect("the control");
        let at = CLAUSES
            .lines()
            .skip(from)
            .position(|line| line.contains(decision))
            .expect("the decision");
        (from + at) as u32 + 1
    };
    let kept: Vec<(String, u32, String, Reason)> = expansion
        .kept
        .iter()
        .map(|kept| {
            (
                kept.holder.clone(),
                kept.line,
                kept.callee.clone(),
                kept.reason,
            )
        })
        .collect();
    let expected: Vec<(String, u32, String, Reason)> = [
        ("gone_with_its_scope", "Δ drops(f)", "drops"),
        (
            "overwritten_through_a_borrow",
            "Δ slot_overwritten(&~f, k)",
            "slot_overwritten",
        ),
        ("gone_with_its_holder", "Δ drops_all([f, k])", "drops_all"),
        (
            "gone_with_each_holder",
            "Δ drops_a_variant(maybe.some {f1})",
            "drops_a_variant",
        ),
        (
            "gone_with_each_holder",
            "Δ drops_a_box(box(f2))",
            "drops_a_box",
        ),
        (
            "gone_with_each_holder",
            "Δ drops_a_cell(cell(f3))",
            "drops_a_cell",
        ),
        ("gone_with_each_holder", "Δ drops_a_map(m)", "drops_a_map"),
        ("gone_each_round", "Δ drops(f)", "drops"),
        ("given_a_future", "Δ drops_outer(f)", "drops_outer"),
        ("taken_after_it_moved", "Δ drops(f)", "drops"),
        ("handed_out", "Δ makes()", "makes"),
        ("gives_a_vector", "Δ drops_a_vector(f)", "drops_a_vector"),
    ]
    .into_iter()
    .map(|(holder, decision, callee)| {
        (
            holder.to_string(),
            line(holder, decision),
            callee.to_string(),
            Reason::Future,
        )
    })
    .collect();
    assert_eq!(kept, expected);
    assert_eq!(
        expansion.kept[0].to_string(),
        format!(
            "the decision on `drops` at line {} of `gone_with_its_scope` is kept: it binds a name whose type holds a future",
            line("gone_with_its_scope", "Δ drops(f)")
        )
    );
    let printed = expansion.program.print();
    for decision in ["Δ drops(f)", "Δ makes()", "Δ drops_all([f, k])"] {
        assert!(printed.contains(decision), "{decision}\n{printed}");
    }
    let runs: Vec<&str> = CLAUSES
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    let report = script::check(&format!("{printed}\n{}", runs.join("\n")));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (71, 62));
    // A callee that binds a promise and no future is put in place: what
    // the end of a scope does to a promise is no different a step later,
    // since a scope that ends with one is stuck.
    let gives = "control gives(g : promise⟨u32⟩, n : u32) ■ { done {} }\n\
        ⊤ ▷ d : Δ give(g, n) ▸ given {} │ gone {value}\n\
        ⊤ ▷ ■ done {}\n\
        async control c() ■ { got {v : u32} │ other {} }\n\
        ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}\n\
        ⊤ ▷ e : Δ gives(g, 7) ▸ done {}\n\
        ⊤ ▷ t : Δ await take(&~f) ▸ given {value} │ abandoned {} │ cancelled {}\n\
        t.given ▷ ■ got {value}\n\
        ¬t.given ▷ ■ other {}\n";
    let run = "//! run c() => done got {7}";
    let expansion = expand::expansion(&text::parse(gives).expect("reads")).expect("it expands");
    assert!(expansion.kept.is_empty(), "{:?}", expansion.kept);
    let printed = expansion.program.print();
    assert!(!printed.contains("Δ gives("), "{printed}");
    for source in [gives.to_string(), printed] {
        let report = script::check(&format!("{source}\n{run}"));
        assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
        assert_eq!((report.runs, report.compared), (1, 1));
    }
    // A callee that binds a borrow of a future and no future is kept too:
    // the theorem excepts every name whose type holds one ([W17]), which a
    // borrow of one does.
    let looks = "control looks(r : &future⟨u32⟩) ■ { done {} }\n⊤ ▷ ■ done {}\n\
        control c() ■ { out }\n\
        ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}\n\
        ⊤ ▷ e : Δ looks(&f) ▸ done {}\n\
        ⊤ ▷ d : Δ abandon(g) ▸ done {}\n\
        ⊤ ▷ ■ out\n";
    let expansion = expand::expansion(&text::parse(looks).expect("reads")).expect("it expands");
    let kept: Vec<(&str, Reason)> = expansion
        .kept
        .iter()
        .map(|kept| (kept.callee.as_str(), kept.reason))
        .collect();
    assert_eq!(kept, [("looks", Reason::Future)]);
}

/// The names of the entries that a C header declares (`vn2_call_<name>`).
fn entries(header: &str) -> BTreeSet<String> {
    header
        .lines()
        .filter_map(|line| line.strip_prefix("int32_t vn2_call_"))
        .map(|rest| rest[..rest.find('(').expect("a declaration")].to_string())
        .collect()
}

/// The C header of a program with a promise is written, and no declaration
/// of it holds a link: no host holds a promise or a future ([W17] of the
/// core, oracle section 16.231). A control whose signature holds an end of
/// a link starts no execution, so it has no entry, in the header or in the
/// code (`vn2_call_<name>`); a control that only uses one in its body has
/// one. A struct, a variant or an outcome type with a field or a payload
/// that holds one is in no signature of the header, which leaves it out.
///
/// From 16 December 2026, until the header had this rule, `vn2 emit-c`
/// refused such a program by a stand-in
/// (`codegen::promises_have_no_header`), and this test held the refusal;
/// before that the stand-in was `codegen::promises_not_compiled` and the
/// test asked `emit_llvm` and the harness for it. Both expectations were
/// right while the code or the header had no link, and are wrong since
/// (review section 7).
#[test]
fn the_c_header_of_a_program_with_a_promise_leaves_out_what_holds_a_link() {
    let plain = "control plain(n : u32) ■ { out {m : u32} }\n⊤ ▷ ■ out {n}\n";
    let in_a_body = "control makes_one() ■ { out }\n\
        ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}\n\
        ⊤ ▷ d : Δ abandon(g) ▸ done {}\n\
        ⊤ ▷ ■ out\n";
    // A decision that lists no alternative binds no name of the type.
    let by_an_operation = "control makes_none() ■ { out }\n⊤ ▷ p : Δ promise⟨u32⟩()\n⊤ ▷ ■ out\n";
    let in_a_signature = "control lent(f : &future⟨u32⟩) ■ { out }\n⊤ ▷ ■ out\n";
    let in_a_payload = "control never() ■ { out {f : [future⟨u32⟩]} }\n⊤ ▷ ⊥\n";
    let in_a_boundary = "boundary gives_up(g : promise⟨u32⟩) {\n    ⊤ ▷ fault \"gone\"\n} contingency (m : string) {\n    ⊤ ▷ terminate\n}\n";
    let in_a_struct = "struct held {n : u32, inside : [promise⟨u32⟩]}\n\
        control holds_one(h : held) ■ { out {h : held} }\n⊤ ▷ ■ out {h}\n";
    let in_a_variant = "variant kept {none {} │ one {f : box⟨future⟨u32⟩⟩}}\n\
        control keeps_one() ■ { out {k : kept} }\n⊤ ▷ ■ out {kept.none {}}\n";
    let in_an_outcome = "outcome sent {done {} │ owed {g : promise⟨u32⟩}}\n";
    let in_a_function = "function seen(f : &future⟨u32⟩) : u32 := 1\n";
    // A source, the controls with an entry beside `plain`, those without
    // one, and the declared types that the header leaves out.
    struct Case {
        source: &'static str,
        with: &'static [&'static str],
        without: &'static [&'static str],
        types: &'static [&'static str],
    }
    let case = |source, with, without, types| Case {
        source,
        with,
        without,
        types,
    };
    let cases = [
        case(in_a_body, &["makes_one"], &[], &[]),
        case(by_an_operation, &["makes_none"], &[], &[]),
        case(in_a_signature, &[], &["lent"], &[]),
        case(in_a_payload, &[], &["never"], &["vn2_outcome_never"]),
        case(in_a_boundary, &[], &[], &[]),
        case(in_a_struct, &[], &["holds_one"], &["vn2_struct_held"]),
        case(in_a_variant, &[], &["keeps_one"], &["vn2_variant_kept"]),
        case(in_an_outcome, &[], &[], &["vn2_outcome_sent"]),
        case(in_a_function, &[], &[], &[]),
    ];
    for Case {
        source,
        with,
        without,
        types,
    } in cases
    {
        // Beside a control that uses none, before it and after it.
        for source in [format!("{plain}{source}"), format!("{source}{plain}")] {
            let program = villanelle_v2::load(&source).unwrap_or_else(|error| panic!("{error}"));
            let mut wanted: BTreeSet<String> = with.iter().map(|name| name.to_string()).collect();
            wanted.insert("plain".to_string());
            for bits in [32, 64] {
                let header = codegen::emit_c_header(&program, bits);
                assert_eq!(entries(&header), wanted, "{source}");
                let code = codegen::emit_llvm(&program, bits)
                    .unwrap_or_else(|error| panic!("{source}, {bits} bits: {error}"));
                codegen::emit_native_harness_llvm(&program, &[], bits)
                    .unwrap_or_else(|error| panic!("{source}, {bits} bits: {error}"));
                for name in &wanted {
                    assert!(
                        code.contains(&format!("define i32 @vn2_call_{name}(")),
                        "{name}"
                    );
                }
                for name in without {
                    assert!(!code.contains(&format!("@vn2_call_{name}(")), "{name}");
                    let upper = name.to_ascii_uppercase();
                    assert!(!header.contains(&format!("VN2_{upper}_")), "{header}");
                    assert!(!header.contains(&format!("vn2_call_{name}")), "{header}");
                }
                for ty in types {
                    assert!(!header.contains(ty), "{ty}: {header}");
                }
            }
        }
    }
    // A type that holds no link stays, beside one that does.
    let both = format!(
        "{in_a_struct}{in_a_variant}struct bare {{n : u32}}\nvariant open {{none {{}} │ one {{n : u32}}}}\ncontrol uses_both(b : bare, o : open) ■ {{ out }}\n⊤ ▷ ■ out\n"
    );
    let program = villanelle_v2::load(&both).unwrap_or_else(|error| panic!("{error}"));
    let header = codegen::emit_c_header(&program, 64);
    assert!(header.contains("} vn2_struct_bare;"), "{header}");
    assert!(header.contains("} vn2_variant_open;"), "{header}");
    assert!(header.contains("int32_t vn2_call_uses_both("), "{header}");
    // The clause file: its 74 controls but the 15 whose signatures hold a
    // link have an entry, and of its types the header has none, since each
    // holds a link.
    let program = clauses();
    let left_out = [
        "drops",
        "drops_a_box",
        "drops_a_cell",
        "drops_a_map",
        "drops_a_variant",
        "drops_a_vector",
        "drops_all",
        "drops_outer",
        "giver",
        "makes",
        "slot_overwritten",
        "takes",
        "takes_then_gives",
        "takes_through",
        "waiter",
    ];
    let defined: BTreeSet<String> = program
        .controls
        .iter()
        .filter(|control| control.body.is_some())
        .map(|control| control.name.clone())
        .collect();
    assert_eq!(defined.len(), 74);
    let wanted: BTreeSet<String> = defined
        .iter()
        .filter(|name| !left_out.contains(&name.as_str()))
        .cloned()
        .collect();
    for bits in [32, 64] {
        let header = codegen::emit_c_header(&program, bits);
        assert_eq!(entries(&header), wanted, "{bits} bits");
        assert!(!header.contains("vn2_struct_"), "{header}");
    }
    // The commands on the clause file: its code and its header are written.
    let directory = std::env::temp_dir().join(format!("vn2-promises-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("promises.core"), CLAUSES).expect("written");
    let vn2 = |command: &str, flags: &[&str]| {
        let ran = std::process::Command::new(env!("CARGO_BIN_EXE_vn2"))
            .args([command, "promises.core"])
            .args(flags)
            .current_dir(&directory)
            .output()
            .expect("vn2 runs");
        (
            ran.status.success(),
            String::from_utf8_lossy(&ran.stdout).into_owned(),
            String::from_utf8_lossy(&ran.stderr).into_owned(),
        )
    };
    let (written, out, error) = vn2("emit-llvm", &["--align-loops", "no"]);
    assert!(written, "emit-llvm: {error}");
    assert_eq!(out, codegen::emit_llvm(&clauses(), 64).expect("emitted"));
    assert!(out.contains("%vn2.link = type { i32, ptr, ptr }"));
    let (written, out, error) = vn2("emit-c", &[]);
    assert!(written, "emit-c: {error}");
    assert_eq!(out, codegen::emit_c_header(&clauses(), 64));
    std::fs::remove_dir_all(&directory).expect("removed");
}
