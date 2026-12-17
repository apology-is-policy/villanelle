//! The checker's rules for `await first` ([TK9] of the core): the form is
//! an `await` for every rule that names one ([TK4], [TK5], [L3] (a)); the
//! operands of its operations are those of the statement, each checked as
//! its own await would check it ([TK1], [TK8], [P3], [F3], [TK2]) and all
//! lent together while the task waits ([L2], [L3]); and it is one decision
//! with the sites of its operands and its own (section 7.1, [K3], [K4]),
//! each operand listing the alternatives of [W18] ([C2]) with the facts of
//! its operation ([N4], [TK6], none for `take`). They are held against the
//! oracle on the clause file `first/e_first.core`, control by control, on
//! the Rails file `first/first.rails`, and on programs of their own, each
//! of which the oracle runs too.

use villanelle_v2::check::{self, CheckedProgram};
use villanelle_v2::{expand, load, load_surface, resolve, script, text};

const CLAUSES: &str = include_str!("first/e_first.core");
const RAILS: &str = include_str!("first/first.rails");

fn check_core(source: &str) -> Result<CheckedProgram, check::Error> {
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    check::check(&program)
}

fn accept_core(label: &str, source: &str) -> CheckedProgram {
    let checked = match check_core(source) {
        Ok(checked) => checked,
        Err(error) => panic!("[{label}] expected acceptance, got: {error}\n{source}"),
    };
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("[{label}] the kernel rejected {error}"));
    checked
}

fn reject_core(clause: &str, words: &str, source: &str) -> check::Error {
    match check_core(source) {
        Ok(_) => panic!("expected rejection by [{clause}], but accepted:\n{source}"),
        Err(error) => {
            assert!(
                error.clause == clause && error.message.contains(words),
                "expected [{clause}] `{words}`, got {error}\n{source}"
            );
            error
        }
    }
}

/// The program is stuck in the oracle in the state `state`, as its
/// directive says, and the checker refuses it by `clause`, in `words`.
fn stuck_and_rejected(clause: &str, words: &str, state: &str, source: &str) -> check::Error {
    let report = script::check(source);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert!(
        report.failures.is_empty() && report.runs > 0 && stuck == [state],
        "[{clause}] the oracle does not find the program stuck by {state}: {stuck:?} {:?}\n{source}",
        report.failures
    );
    reject_core(clause, words, source)
}

/// The program runs to its end in the oracle, as its directive says, and
/// the checker accepts it, with certificates that the kernel validates.
fn done_and_accepted(label: &str, source: &str) -> CheckedProgram {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "[{label}] the oracle does not run the program to its end: {:?}\n{source}",
        report.failures
    );
    assert_eq!(report.compared, report.runs, "[{label}]\n{source}");
    accept_core(label, source)
}

/// The program runs to its end in the oracle, as its directive says, and
/// the checker refuses it by `clause`: a rule that asks more than the runs
/// need.
fn done_and_rejected(clause: &str, words: &str, source: &str) -> check::Error {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "[{clause}] the oracle does not run the program to its end: {:?}\n{source}",
        report.failures
    );
    reject_core(clause, words, source)
}

const LENT: &str = "is lent and its borrow is still used";

/// The controls of the clause file in which a run is stuck and which the
/// checker refuses, each with the clause and the words of its message.
const REFUSED: &[(&str, &str, &[&str])] = &[
    ("too_soon", "P3", &["precondition of `timer` may not hold"]),
    ("not_allowed", "F3", &["`recv`"]),
    (
        "partial",
        "C2",
        &["the operand `recv` of `await first` lists 1 of 2 alternatives"],
    ),
    ("dead_at_first", "L3", &["cannot write `f` while `f`", LENT]),
    (
        "empty_twice",
        "O2",
        &["`pool` may not be available (unbound or already moved)"],
    ),
];

const BOTTOM: &str = "`⊥` may be reachable on this history";

/// The controls of the clause file whose runs all end and which the
/// checker refuses: each states, by `⊥` or by what it leaves to the end of
/// its scope, what only a run knows. Which alternative a member exits with
/// is no fact of the checker ([TK6]), nor is an operand complete where the
/// form is entered ([E-First]): an empty set makes `next` complete, and the
/// operation of the host and the form's `cancelled` cannot win, but the
/// checker takes every alternative of the form for possible, and the set
/// is held on theirs where the control ends.
const DONE_AND_REFUSED: &[(&str, &str, &str)] = &[
    ("cancels_its_member", "P6", BOTTOM),
    (
        "none_to_wait_for",
        "O5",
        "`mine` holds an unconsumed obligation when its scope ends",
    ),
    ("complete_at_entry", "P6", BOTTOM),
    ("cancelled_at_entry", "P6", BOTTOM),
];

/// The run that is stuck in a control that the checker accepts, because
/// another control broke the rule and the checker refuses that one: the
/// member waits through a borrow of the future, and its owner assigns to
/// the place while the set holds the loan.
const STUCK_BY_ANOTHER: (&str, &str, &str, &[&str]) = (
    "first_through",
    "ended_while_first",
    "L3",
    &["cannot write `f` while `f`", LENT],
);

/// Whether a clause of the checker is the one that excludes a stuck state
/// of the oracle.
fn excludes(clause: &str, state: &str) -> bool {
    match state {
        "X2 E-Var" => clause == "O2",
        "X4 B1" => clause.starts_with('L'),
        "X7 E-Extern" => clause == "P3",
        "X9 E-Effect" => clause == "F3",
        "X10 E-Decide" => clause == "C2",
        _ => false,
    }
}

/// The checker held against the oracle on the clause file, control by
/// control: a control in which a run is stuck is refused, by a clause that
/// excludes the stuck state and in the words written for it, and every
/// other is accepted, apart from the pair of `STUCK_BY_ANOTHER` and the
/// controls of `DONE_AND_REFUSED`, whose runs all end. The run that ends
/// `deadlocked` is a run of a control that is accepted.
#[test]
fn the_clause_file_is_refused_exactly_where_a_run_is_stuck() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    let program = load(CLAUSES).expect("resolves");
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    let (stuck_in, culprit, culprit_clause, culprit_words) = STUCK_BY_ANOTHER;
    let mut failures = Vec::new();
    let (mut refused, mut paired, mut more, mut accepted) = (0, 0, 0, 0);
    for (control, verdict) in &verdicts {
        let stuck = report.stuck_in.get(control);
        let said = |clause: &str, words: &[&str]| match verdict {
            Some(error)
                if error.clause == clause
                    && words.iter().all(|words| error.message.contains(words)) =>
            {
                None
            }
            Some(error) => Some(format!(
                "`{control}`: [{clause}] {words:?} is expected, and {error}"
            )),
            None => Some(format!(
                "`{control}` is accepted, and [{clause}] is expected"
            )),
        };
        if let Some((_, clause, words)) = REFUSED.iter().find(|(name, _, _)| name == control) {
            match stuck {
                Some(states) if states.iter().any(|state| excludes(clause, state)) => {
                    refused += 1;
                    failures.extend(said(clause, words));
                }
                other => failures.push(format!(
                    "`{control}`: no run is stuck by what [{clause}] excludes: {other:?}"
                )),
            }
        } else if let Some((_, clause, words)) =
            DONE_AND_REFUSED.iter().find(|(name, _, _)| name == control)
        {
            if stuck.is_some() {
                failures.push(format!("`{control}` is to have no run stuck: {stuck:?}"));
            }
            more += 1;
            failures.extend(said(clause, &[words]));
        } else if control == culprit {
            assert!(stuck.is_none(), "{control}: {stuck:?}");
            paired += 1;
            failures.extend(said(culprit_clause, culprit_words));
        } else if control == stuck_in {
            paired += 1;
            if stuck.is_none() || verdict.is_some() {
                failures.push(format!(
                    "`{control}` is to be stuck and accepted: {stuck:?}, {verdict:?}"
                ));
            }
        } else {
            match (stuck, verdict) {
                (None, None) => accepted += 1,
                (stuck, verdict) => failures.push(format!(
                    "`{control}` is to be accepted with no run stuck: {stuck:?}, {verdict:?}"
                )),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        (refused, paired, more),
        (REFUSED.len(), 2, DONE_AND_REFUSED.len())
    );
    assert_eq!(
        accepted,
        verdicts.len() - REFUSED.len() - 2 - DONE_AND_REFUSED.len()
    );
    assert_eq!((verdicts.len(), accepted), (37, 26));
    // Every control with a stuck run is in the table or is the one of the
    // pair.
    assert_eq!(report.stuck_in.len(), REFUSED.len() + 1);
    // The file whole is refused, for the first of them.
    let whole = check::check(&program).expect_err("a control is refused");
    assert_eq!((whole.control.as_str(), whole.clause), ("too_soon", "P3"));
}

/// The clause file without the controls of `names` and their runs.
fn without(names: &[&str]) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in CLAUSES.lines() {
        let declares = |name: &&str| {
            line.starts_with(&format!("control {name}("))
                || line.starts_with(&format!("async control {name}("))
        };
        let runs = |name: &&str| line.starts_with(&format!("//! run {name}("));
        if names.iter().any(declares) {
            skipping = true;
        } else if !line.starts_with(' ') && !line.is_empty() {
            skipping = false;
        }
        if !skipping && !names.iter().any(runs) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Without the ten controls that the checker refuses, the clause file is
/// checked whole, with certificates that the kernel validates, and so is
/// its expansion (Theorem 4): the forms stay in the `async` controls,
/// which no expansion puts in place ([W10]).
#[test]
fn the_clause_file_without_what_is_refused_is_checked_and_so_is_its_expansion() {
    let mut refused: Vec<&str> = REFUSED.iter().map(|(name, _, _)| *name).collect();
    refused.push(STUCK_BY_ANOTHER.1);
    refused.extend(DONE_AND_REFUSED.iter().map(|(name, _, _)| *name));
    assert_eq!(refused.len(), 10);
    let kept = without(&refused);
    let report = script::check(&kept);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    let checked = accept_core("the clause file", &kept);
    assert!(!checked.bodies.is_empty());
    let tree = text::parse(&kept).expect("reads");
    let expansion = expand::expansion(&tree).expect("it expands");
    let expanded = resolve::resolve(&expansion.program).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&expanded).unwrap_or_else(|error| panic!("expanded: {error}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("the kernel rejected {error}"));
}

/// The Rails file of `await first` is checked whole, with certificates
/// that the kernel validates.
#[test]
fn the_rails_file_is_checked_whole() {
    let program = load_surface(RAILS).expect("resolves");
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("the kernel rejected {error}"));
}

/// The operations of the programs below.
const HOST: &str = "
extern resource lease on fault release
extern resource lock
extern control acquire(id : u32) ■ { ok {l : lease} } uses io
extern control open_lock(id : u32) ■ { ok {k : lock} } uses io
extern control close_lock(k : lock) ■ { ok {} } uses io
extern control keep(l : lease) ■ { ok {} } uses io
extern async control recv() ■ { got {n : u32} ⇐ n < 100 │ closed {} │ cancelled {} } uses io
extern async control read() ■ { got {n : u32} │ closed {} │ cancelled {} } uses io
extern async control timer(ms : u32) ⊢ ms > 0 ■ { fired {} ⇐ ms < 1000 │ cancelled {} } uses io
extern async control hold(l : lease) ■ { ok {} │ cancelled {} } uses io
extern async control hold_lock(k : lock) ■ { ok {} │ cancelled {} } uses io
extern async control lend_lock() ■ { ok {k : lock} │ cancelled {} } uses io
extern async control risky() ■ { ok {} │ cancelled {} } faults uses io
extern async control pulse() ■ { ok {} } uses io

async control worker(n : u32) ■ { done {m : u32} } uses io
    ⊤ ▷ ■ done {n}

async control fails() ■ { done {} } faults uses io
    ⊤ ▷ fault \"the member fails\"
";

/// A control `c` of `HOST` with the body `body`, the alternatives
/// `out {n : u32}` and `other {}`, the effects `io` and the marks `marks`,
/// and the run `run`.
fn program(marks: &str, body: &str, run: &str) -> String {
    format!(
        "{HOST}
async control c() ■ {{ out {{n : u32}} │ other {{}} }}{marks} uses io
{body}
//! run c() {run}
"
    )
}

const TWO: &str = "    ⊤ ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
";

/// [C2]: each operand lists the alternatives of [W18], every one of its
/// operation but the `cancelled` of an operation of the host and of
/// `take`, and `next` all of its producer's and `empty`; the form lists
/// its `cancelled`. An alternative that the form does not list is stuck
/// where it is selected (X10).
#[test]
fn each_operand_lists_the_alternatives_of_w18_c2() {
    let refused = [
        (
            "    ⊤ ▷ w : Δ await first {
            r : recv() ▸ got {n}
        } ▸ cancelled {}
    r.got ▷ ■ out {n}
    ⊤ ▷ ■ other {}
",
            "with [recv -> closed]",
            "the operand `recv` of `await first` lists 1 of 2 alternatives",
        ),
        (
            "    ⊤ ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
        }
    r.got ▷ ■ out {n}
    ⊤ ▷ ■ other {}
",
            "cancel_at 1",
            "`await first` does not list its alternative `cancelled`",
        ),
        (
            "    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
    ⊤ ▷ w : Δ await first {
            x : next(pool) ▸ done {m}
        } ▸ cancelled {}
    x.done ▷ ⊥
    ⊤ ▷ ■ other {}
",
            "",
            "the operand `next` of `await first` lists 1 of 2 alternatives",
        ),
        (
            "    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}
    ⊤ ▷ a : Δ abandon(g) ▸ done {}
    ⊤ ▷ w : Δ await first {
            s : take(&~f) ▸ given {v}
        } ▸ cancelled {}
    s.given ▷ ■ out {v}
    ⊤ ▷ ■ other {}
",
            "",
            "the operand `take` of `await first` lists 1 of 2 alternatives",
        ),
    ];
    for (body, run, words) in refused {
        let error = stuck_and_rejected(
            "C2",
            words,
            "X10 E-Decide",
            &program("", body, &format!("{run} => stuck X10 E-Decide")),
        );
        assert_eq!(error.control, "c");
    }
    let listed = format!(
        "{TWO}    r.got ▷ ■ out {{n}}
    ⊤ ▷ ■ other {{}}
"
    );
    done_and_accepted(
        "C2",
        &program("", &listed, "with [recv -> got {5}] => done out {5}"),
    );
}

/// [K3], [K4] (section 7.1): the form is one decision with the sites of
/// its operands and its own. Each alternative holds only on the histories
/// that run the statement, and no two hold together, of one site or of
/// two; a history goes on after the form only on one of them, and each
/// needs a disposition ([K7]). A statement that names two alternatives of
/// two sites, or one and the histories on which the form did not run, is
/// `⊥` (X6 where a run reaches one).
#[test]
fn the_form_is_one_decision_of_all_its_sites_k3_k4() {
    let guarded = "    ⊤ ▷ q : Δ await read() ▸ got {k} │ closed {} │ cancelled {}
    q.got ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    r.got ∧ t.fired ▷ ⊥
    r.got ∧ w.cancelled ▷ ⊥
    r.closed ∧ t.fired ▷ ⊥
    t.fired ∧ w.cancelled ▷ ⊥
    r.got ∧ ¬q.got ▷ ⊥
    w.cancelled ∧ q.closed ▷ ⊥
    r.got ▷ ■ out {n}
    ⊤ ▷ ■ other {}
";
    for run in [
        "with [read -> got {1}; recv -> got {5}] => done out {5}",
        "with [read -> got {1}; timer -> fired] => done other",
        "with [read -> got {1}] cancel_at 2 => done other",
        "with [read -> closed] => done other",
    ] {
        done_and_accepted("K4", &program("", guarded, run));
    }
    // A history that the form leaves on an alternative with no
    // disposition reaches the end of the body.
    let uncovered = format!(
        "{TWO}    r.got ▷ ■ out {{n}}
    r.closed ▷ ■ other {{}}
    t.fired ▷ ■ other {{}}
"
    );
    done_and_rejected(
        "K7",
        "a feasible history reaches the end of the body without a disposition",
        &program("", &uncovered, "with [recv -> got {5}] => done out {5}"),
    );
    // One alternative of a site and another of a site after the form are
    // not exclusive.
    let after = format!(
        "{TWO}    ⊤ ▷ e : ? 1 = 1
    r.got ∧ e.true ▷ ⊥
    r.got ▷ ■ out {{n}}
    ⊤ ▷ ■ other {{}}
"
    );
    stuck_and_rejected(
        "P6",
        BOTTOM,
        "X6 E-Impossible",
        &program(
            "",
            &after,
            "with [recv -> got {5}] => stuck X6 E-Impossible",
        ),
    );
}

/// A member that holds a lock or a lease across the form, an owner that
/// faults while the member waits, and the run of the owner.
fn held_at_the_form(lock: bool, run: &str) -> String {
    let (open, close, given) = if lock {
        ("open_lock(1)", "close_lock(k)", "open_lock -> ok {lock#1}")
    } else {
        ("acquire(1)", "keep(k)", "acquire -> ok {lease#1}")
    };
    format!(
        "{HOST}
async control holds_and_waits() ■ {{ ok {{}} }} uses io
    ⊤ ▷ o : Δ {open} ▸ ok {{k}}
    ⊤ ▷ w : Δ await first {{
            r : recv() ▸ got {{n}} │ closed {{}}
            t : timer(5) ▸ fired {{}}
        }} ▸ cancelled {{}}
    ⊤ ▷ x : Δ {close} ▸ ok {{}}
    ⊤ ▷ ■ ok {{}}

async control owner() ■ {{ ok {{}} }} faults uses io
    ⊤ ▷ ~pool : tasks⟨holds_and_waits⟩ := tasks⟨holds_and_waits⟩()
    ⊤ ▷ spawn holds_and_waits() into pool
    ⊤ ▷ w : Δ await pulse() ▸ ok {{}}
    ⊤ ▷ fault \"owner\"

control runs_owner() ■ {{ ok {{}} }} faults uses io
    ⊤ ▷ d : Δ run owner() ▸ ok {{}}
    d.ok ▷ ■ ok {{}}

//! run runs_owner() with [{given}; pulse -> ok] => {run}
"
    )
}

/// [TK9], [TK4]: the form is an `await`, where a task can be stopped, so
/// no name in scope holds a value that is not fault-releasable there. A
/// member that holds a lock where it waits is stopped when its owner
/// faults (X8); with a lease, which the stop releases, the run ends by the
/// owner's fault. The host holds what an operation is given by value, and
/// a payload reaches a task that can be stopped, so their types are
/// fault-releasable too.
#[test]
fn a_task_can_be_stopped_where_it_waits_at_the_form_tk4() {
    let error = stuck_and_rejected(
        "TK4",
        "`k` holds a value that is not fault-releasable at an `await`, where the task can be stopped",
        "X8 E-Stop",
        &held_at_the_form(true, "stuck X8 E-Stop"),
    );
    assert_eq!(error.control, "holds_and_waits");
    done_and_accepted("TK4", &held_at_the_form(false, "faulted \"owner\""));

    // What an operation of the host is given by value: a lock, which the
    // host cannot release where the operation loses (X8).
    let given = "    ⊤ ▷ o : Δ open_lock(1) ▸ ok {k}
    ⊤ ▷ w : Δ await first {
            h : hold_lock(k) ▸ ok {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    ⊤ ▷ ■ other {}
";
    let error = stuck_and_rejected(
        "TK4",
        "`await hold_lock` gives `k` of type `lock` by value, which is not fault-releasable",
        "X8 E-First",
        &program(
            "",
            given,
            "with [open_lock -> ok {lock#1}; timer -> fired] => stuck X8 E-First",
        ),
    );
    assert_eq!(error.control, "c");
    // And a payload of an operation of the host.
    let lent = "    ⊤ ▷ w : Δ await first {
            l : lend_lock() ▸ ok {k}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    l.ok ▷ x : Δ close_lock(k) ▸ ok {}
    ⊤ ▷ ■ other {}
";
    done_and_rejected(
        "TK4",
        "the payload `k` of `ok` in `lend_lock` reaches a task that can be stopped",
        &program("", lent, "with [timer -> fired] => done other"),
    );
}

/// [TK9], [TK5]: the fault of a member arrives where its owner waits at
/// the form, as at any `await`, so the owner permits it ([F1]) or the fault
/// has nowhere to go (X8). An operation of the host that may fault asks the
/// same of the statement.
#[test]
fn the_fault_of_a_member_arrives_where_its_owner_waits_at_the_form_tk5() {
    let owner = |faults: &str, run: &str| {
        program(
            faults,
            &format!(
                "    ⊤ ▷ ~pool : tasks⟨fails⟩ := tasks⟨fails⟩()
    ⊤ ▷ spawn fails() into pool
{TWO}    ⊤ ▷ x : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.done ▷ y : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.done ∧ y.done ▷ ⊥
    r.got ▷ ■ out {{n}}
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    let error = stuck_and_rejected(
        "F1",
        "`c` may fault here without declaring `faults`",
        "X8 E-Unwind",
        &owner("", "=> stuck X8 E-Unwind"),
    );
    let source = owner("", "");
    let at = source
        .lines()
        .position(|line| line.contains("await first"))
        .expect("the form");
    assert_eq!(error.line as usize, at + 1);
    done_and_accepted("TK5", &owner(" faults", "=> faulted \"the member fails\""));

    let risky = "    ⊤ ▷ w : Δ await first {
            r : risky() ▸ ok {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    r.ok ▷ ■ out {1}
    ⊤ ▷ ■ other {}
";
    stuck_and_rejected(
        "F1",
        "`c` may fault here without declaring `faults`",
        "X8 E-Unwind",
        &program(
            "",
            risky,
            "with [risky -> fault \"lost\"] => stuck X8 E-Unwind",
        ),
    );
    done_and_accepted(
        "F1",
        &program(
            " faults",
            risky,
            "with [risky -> fault \"lost\"] => faulted \"lost\"",
        ),
    );
}

/// [TK9], [N4]: an alternative of an operation of the host says what its
/// condition says, on the histories of its site and only there. `recv`
/// gives less than 100, which keeps the sum in `u32`; `read` says nothing,
/// and the sum may overflow (X7 where the host gives a large number). An
/// alternative whose condition cannot hold here is warned of ([U16]).
#[test]
fn an_operand_gives_the_facts_of_its_operation_n4() {
    let summed = |operation: &str, run: &str| {
        program(
            "",
            &format!(
                "    ⊤ ▷ w : Δ await first {{
            r : {operation}() ▸ got {{n}} │ closed {{}}
            t : timer(5) ▸ fired {{}}
        }} ▸ cancelled {{}}
    r.got ▷ m : u32 := n + 4294967000
    r.got ▷ ■ out {{m}}
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    let checked = done_and_accepted(
        "N4",
        &summed("recv", "with [recv -> got {5}] => done out {4294967005}"),
    );
    assert!(checked.warnings.is_empty(), "{:?}", checked.warnings);
    stuck_and_rejected(
        "P5",
        "arithmetic result may overflow `u32`",
        "X7 E-Arith",
        &summed("read", "with [read -> got {400}] => stuck X7 E-Arith"),
    );
    // The condition of `fired` holds for no wait of a second or more.
    let late = "    ⊤ ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
            t : timer(5000) ▸ fired {}
        } ▸ cancelled {}
    r.got ▷ ■ out {n}
    ⊤ ▷ ■ other {}
";
    let checked = done_and_accepted(
        "U16",
        &program("", late, "with [recv -> got {5}] => done out {5}"),
    );
    let warned: Vec<String> = checked
        .warnings
        .iter()
        .map(|warning| format!("{} [{}]", warning.message, warning.clause))
        .collect();
    assert_eq!(
        warned,
        ["the alternative `fired` of `timer` cannot happen here; mark its arm `→ ⊥` [U16]"]
    );
}

/// [TK9], [TK6]: `next` among the operands takes one member out of the set
/// on each alternative of the producer, and on `empty` the set has none
/// and is gone. With one member, after the form has taken it a second
/// `next` finds the set empty; with two it may not.
#[test]
fn next_among_the_operands_counts_the_members_tk6() {
    let counted = |spawns: &str, run: &str| {
        program(
            "",
            &format!(
                "    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
{spawns}    ⊤ ▷ w : Δ await first {{
            x : next(pool) ▸ done {{m}} │ empty {{}}
            t : timer(5) ▸ fired {{}}
        }} ▸ cancelled {{}}
    x.empty ▷ ⊥
    ⊤ ▷ y : Δ await next(pool) ▸ done {{k}} │ empty {{}}
    x.done ∧ y.done ▷ ⊥
    y.done ▷ z : Δ await next(pool) ▸ done {{j}} │ empty {{}}
    y.done ∧ z.done ▷ ⊥
    x.done ▷ ■ out {{m}}
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    let one = "    ⊤ ▷ spawn worker(1) into pool\n";
    done_and_accepted("TK6", &counted(one, "=> done out {1}"));
    let two = "    ⊤ ▷ spawn worker(1) into pool\n    ⊤ ▷ spawn worker(2) into pool\n";
    stuck_and_rejected(
        "P6",
        BOTTOM,
        "X6 E-Impossible",
        &counted(two, "=> stuck X6 E-Impossible"),
    );
    // With no member, `next` takes none: `empty` is the only alternative
    // of the producer's set that can hold, and it moves the set.
    let none = "    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
    ⊤ ▷ w : Δ await first {
            x : next(pool) ▸ done {m} │ empty {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    x.done ▷ ⊥
    x.empty ▷ ■ other {}
    ⊤ ▷ y : Δ await next(pool) ▸ done {k} │ empty {}
    y.done ▷ ⊥
    ⊤ ▷ ■ other {}
";
    done_and_accepted("TK6", &program("", none, "=> done other"));
}

/// [TK9], [O1]: the names that an operand binds are bound on the histories
/// of its alternative alone. A payload of one operand read where another
/// won is not available (X2).
#[test]
fn the_payload_of_an_operand_is_bound_on_its_alternative_alone_o1() {
    let read = |guard: &str, run: &str| {
        program(
            "",
            &format!("{TWO}    {guard} ▷ ■ out {{n}}\n    ⊤ ▷ ■ other {{}}\n"),
            run,
        )
    };
    stuck_and_rejected(
        "O2",
        "`n` may not be bound on this history",
        "X2 E-Var",
        &read("r.got ∨ t.fired", "with [timer -> fired] => stuck X2 E-Var"),
    );
    done_and_accepted("O1", &read("r.got", "with [timer -> fired] => done other"));
}

/// [TK9], [TK8], [L2], [L3]: the operands of all the operations are those
/// of the statement and are lent together while the task waits, and the
/// operand of `take` is an exclusive borrow, so the form writes the
/// future. One future is not taken by two operands, and an exclusive
/// borrow of it that was made before the form is dead after it (X4 where
/// a `take` reads through it).
#[test]
fn the_operands_are_lent_together_and_take_writes_the_future_l2_l3() {
    let taken = |operands: &str, after: &str, run: &str| {
        program(
            "",
            &format!(
                "    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {{h, ~k}}
    ⊤ ▷ r : &~future⟨u32⟩ := &~f
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    ⊤ ▷ e : Δ abandon(h) ▸ done {{}}
    ⊤ ▷ w : Δ await first {{
{operands}        }} ▸ cancelled {{}}
{after}    s.given ▷ ■ out {{v}}
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    let two = "            s : take(&~f) ▸ given {v} │ abandoned {}
            t : take(&~f) ▸ given {u} │ abandoned {}
";
    let error = stuck_and_rejected(
        "L3",
        "cannot write `f` while `f` is lent and its borrow is still used",
        "X4 B1",
        &taken(two, "", "=> stuck X4 B1"),
    );
    let source = taken(two, "", "");
    let at = source
        .lines()
        .position(|line| line.contains("await first"))
        .expect("the form");
    assert_eq!(error.line as usize, at + 1);
    let apart = "            s : take(&~f) ▸ given {v} │ abandoned {}
            t : take(&~k) ▸ given {u} │ abandoned {}
";
    done_and_accepted("L2", &taken(apart, "", "=> done out {7}"));
    let through = "    ⊤ ▷ a : Δ await take(r) ▸ given {x} │ abandoned {} │ cancelled {}\n";
    stuck_and_rejected(
        "L3",
        "cannot write `f` while `f`",
        "X4 B1",
        &taken(apart, through, "=> stuck X4 B1"),
    );
}

/// A member that opens the cell it is lent and gives the promise, and an
/// owner that opens the cell and waits at the form: `held` is what the
/// owner does with its opening before the form, `read` what it reads
/// after it.
fn across_the_form(held: &str, read: &str, run: &str) -> String {
    format!(
        "{HOST}
async control opens(c : &cell⟨u32⟩, g : promise⟨u32⟩) ■ {{ done {{}} }}
    ⊤ ▷ o : &~u32 := &~open(c)
    ⊤ ▷ o ← 5
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    ⊤ ▷ ■ done {{}}

async control across_the_form() ■ {{ got {{n : u32}} }} uses io
    ⊤ ▷ c : cell⟨u32⟩ := cell(1)
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~mine}}
    ⊤ ▷ ~pool : tasks⟨opens⟩ := tasks⟨opens⟩()
    ⊤ ▷ spawn opens(&c, g) into pool
    ⊤ ▷ o : &~u32 := &~open(c)
{held}    ⊤ ▷ w : Δ await first {{
            s : take(&~mine) ▸ given {{value}} │ abandoned {{}}
            t : timer(5) ▸ fired {{}}
        }} ▸ cancelled {{}}
{read}
    ⊤ ▷ x : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.empty ▷ ⊥
    x.done ▷ y : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.done ∧ y.done ▷ ⊥
    ⊤ ▷ ■ got {{n}}

//! run across_the_form() => {run}
"
    )
}

/// [TK9], [L3] (a): the form is a write to the contents of every cell, as
/// every `await` is. The member opens the cell while its owner waits at
/// the form, and the owner's opening is dead where it reads through it
/// (X4). An opening that is not used after the form is ended by nothing
/// that matters, and the cell is opened again.
#[test]
fn the_form_writes_the_contents_of_every_cell_l3() {
    let error = stuck_and_rejected(
        "L3",
        "cannot `await` while `open(c)` is lent and its borrow is still used",
        "X4 B1",
        &across_the_form("", "    ⊤ ▷ n : u32 := o", "stuck X4 B1"),
    );
    assert_eq!(error.control, "across_the_form");
    assert!(
        error
            .message
            .contains("an `await` writes the contents of every cell"),
        "{error}"
    );
    done_and_accepted(
        "L3",
        &across_the_form(
            "    ⊤ ▷ o ← 2\n",
            "    ⊤ ▷ later : &~u32 := &~open(c)\n    ⊤ ▷ n : u32 := later",
            "done got {5}",
        ),
    );
}

const ACCESS: &str = "
extern async control access(cell : &~u32) ■ { slot {p : &~u32 ∈ cell} │ cancelled {} } uses io

struct cells {left : u32, right : u32}

async control choose(a : &u32, b : &u32, second : bool) ■ { item {out : &u32 ∈ a, b} }
    ⊤ ▷ s : ? second
    s.false ▷ ■ item {a}
    s.true ▷ ■ item {b}
";

/// [TK9], [L3]: a payload of an operand that borrows from the operation's
/// operands or from the set of `next` holds that loan on the histories of
/// its alternative, as it would after the operation's own await. The
/// owner that writes the place while the payload is still used is refused
/// (X4 where the payload is used); without the write the run ends. The
/// operand of `access` is the second, after one with an operand of its own.
#[test]
fn a_payload_of_an_operand_holds_the_loans_of_its_origins_l3() {
    let accessed = |write: &str, run: &str| {
        format!(
            "{ACCESS}{}",
            program(
                "",
                &format!(
                    "    ⊤ ▷ ~value : u32 := 7
    ⊤ ▷ w : Δ await first {{
            t : timer(5) ▸ fired {{}}
            a : access(&~value) ▸ slot {{p}}
        }} ▸ cancelled {{}}
{write}    a.slot ▷ p ← 41
    ⊤ ▷ ■ out {{value}}
"
                ),
                run,
            )
        )
    };
    stuck_and_rejected(
        "L3",
        "cannot write `value` while `value` is lent and its borrow is still used",
        "X4 B1",
        &accessed(
            "    a.slot ▷ value ← 3\n",
            "with [access -> slot {&~cell} ~cell <- 32] => stuck X4 B1",
        ),
    );
    done_and_accepted(
        "L3",
        &accessed(
            "",
            "with [access -> slot {&~cell} ~cell <- 32] => done out {41}",
        ),
    );
    let chosen = |write: &str, run: &str| {
        format!(
            "{ACCESS}{}",
            program(
                "",
                &format!(
                    "    ⊤ ▷ ~x : cells := cells {{17, 83}}
    ⊤ ▷ ~pool : tasks⟨choose⟩ := tasks⟨choose⟩()
    ⊤ ▷ spawn choose(&x.left, &x.right, false) into pool
    ⊤ ▷ w : Δ await first {{
            n : next(pool) ▸ item {{first}} │ empty {{}}
            t : timer(5) ▸ fired {{}}
        }} ▸ cancelled {{}}
    n.empty ▷ ⊥
    ⊤ ▷ e : Δ await next(pool) ▸ item {{extra}} │ empty {{}}
    n.item ∧ e.item ▷ ⊥
    e.item ▷ f : Δ await next(pool) ▸ item {{more}} │ empty {{}}
    e.item ∧ f.item ▷ ⊥
{write}    n.item ▷ ■ out {{first}}
    ⊤ ▷ ■ other {{}}
"
                ),
                run,
            )
        )
    };
    stuck_and_rejected(
        "L3",
        "cannot write `x.left` while `x.left` is lent and its borrow is still used",
        "X4 B1",
        &chosen("    ⊤ ▷ x.left ← 5\n", "=> stuck X4 B1"),
    );
    done_and_accepted("L3", &chosen("", "=> done out {17}"));
}

/// [TK9], [L3] in a loop: the payload of an operand that a parameter of
/// the loop receives through `↑` holds its loan from the start of the
/// next iteration, where the form borrows the place again and ends it. A
/// write through the parameter after the form is refused (X4 where the
/// run makes it); where the parameter is passed on as it was, it borrows
/// another place and is not.
#[test]
fn a_loan_of_a_payload_goes_round_a_loop_l3() {
    let looped = |again: &str, run: &str| {
        format!(
            "{ACCESS}{}",
            program(
                "",
                &format!(
                    "    ⊤ ▷ ~value : u32 := 7
    ⊤ ▷ ~spare : u32 := 1
    ⊤ ▷ l : ↻ l(q : &~u32 := &~spare, i : u32 := 0) {{
        ⊢ i ≤ 2
        ⊤ ▷ w : Δ await first {{
                t : timer(5) ▸ fired {{}}
                a : access(&~value) ▸ slot {{p}}
            }} ▸ cancelled {{}}
        ⊤ ▷ q ← 4
        ⊤ ▷ e : ? i ≥ 1
        e.true ∨ ¬a.slot ▷ □ done {{}}
        e.false ∧ a.slot ▷ ↑ l({again}, i + 1)
    }} ▸ done {{}}
    ⊤ ▷ ■ out {{value}}
"
                ),
                run,
            )
        )
    };
    const HOST_GIVES: &str =
        "with [access -> slot {&~cell} ~cell <- 32; access -> slot {&~cell} ~cell <- 33]";
    stuck_and_rejected(
        "L3",
        "cannot write `value` while `value` is lent and its borrow is still used",
        "X4 B1",
        &looped("p", &format!("{HOST_GIVES} => stuck X4 B1")),
    );
    done_and_accepted(
        "L3",
        &looped("q", &format!("{HOST_GIVES} => done out {{33}}")),
    );
}

/// [TK9], [O0], [TK2]: an operand is checked as its own await checks it.
/// The future of `take` and the set of `next` are available where the
/// form is: one that moved is not (X2). `take` of the name that the
/// future moved to is.
#[test]
fn the_operands_of_take_and_next_are_available_o0_tk2() {
    let taken = |name: &str, run: &str| {
        program(
            "",
            &format!(
                "    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    ⊤ ▷ ~moved : future⟨u32⟩ := f
    ⊤ ▷ w : Δ await first {{
            s : take(&~{name}) ▸ given {{v}} │ abandoned {{}}
        }} ▸ cancelled {{}}
    s.given ▷ ■ out {{v}}
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    stuck_and_rejected(
        "O2",
        "`f` may not be available (unbound or already moved)",
        "X2 E-Var",
        &taken("f", "=> stuck X2 E-Var"),
    );
    done_and_accepted("O0", &taken("moved", "=> done out {7}"));
    let gone = |guard: &str, run: &str| {
        program(
            "",
            &format!(
                "    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
    ⊤ ▷ x : Δ await next(pool) ▸ done {{m}} │ empty {{}}
    x.done ▷ ⊥
    {guard} ▷ w : Δ await first {{
            n : next(pool) ▸ done {{k}} │ empty {{}}
        }} ▸ cancelled {{}}
    n.done ▷ ⊥
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    let error = check_core(&gone("⊤", "")).expect_err("the set is gone");
    assert_eq!(error.clause, "O2", "{error}");
    stuck_and_rejected(
        "O2",
        &error.message,
        "X2 E-Var",
        &gone("⊤", "=> stuck X2 E-Var"),
    );
    done_and_accepted("TK2", &gone("¬x.empty", "=> done other"));
}

/// [TK9], [I9] in a loop: what the form changes, the set of `next` and a
/// place that an operation of the host writes through its operand, is
/// changed by the body of a loop that holds it, so nothing known of it
/// before the loop is known at the start of an iteration. A body that
/// leans on it is refused (X6 where a run reaches its `⊥`); one that does
/// not is checked.
#[test]
fn a_loop_body_changes_what_the_form_changes_i9() {
    let drained = |empty: &str, exits: &str, run: &str| {
        program(
            "",
            &format!(
                "    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
    ⊤ ▷ spawn worker(1) into pool
    ⊤ ▷ spawn worker(2) into pool
    ⊤ ▷ l : ↻ l() {{
        ⊤ ▷ w : Δ await first {{
                x : next(pool) ▸ done {{m}} │ empty {{}}
            }} ▸ cancelled {{}}
        x.done ▷ ↑ l()
        x.empty ▷ {empty}
        w.cancelled ▷ □ stop {{}}
    }} ▸ {exits}
    l.stop ▷ d : ↻ d() {{
        ⊤ ▷ y : Δ await next(pool) ▸ done {{k}} │ empty {{}}
        y.done ▷ ↑ d()
        y.empty ▷ □ drained {{}}
    }} ▸ drained {{}}
    ⊤ ▷ ■ other {{}}
"
            ),
            run,
        )
    };
    stuck_and_rejected(
        "P6",
        BOTTOM,
        "X6 E-Impossible",
        &drained("⊥", "stop {}", "=> stuck X6 E-Impossible"),
    );
    done_and_accepted(
        "I9",
        &drained("□ gone {}", "gone {} │ stop {}", "=> done other"),
    );
    let written = |changed: &str, exits: &str, run: &str| {
        format!(
            "{ACCESS}{}",
            program(
                "",
                &format!(
                    "    ⊤ ▷ ~value : u32 := 7
    ⊤ ▷ l : ↻ l(i : u32 := 0) {{
        ⊢ i ≤ 1
        ⊤ ▷ e : ? value = 7
        e.false ▷ {changed}
        ⊤ ▷ w : Δ await first {{
                t : timer(5) ▸ fired {{}}
                a : access(&~value) ▸ slot {{p}}
            }} ▸ cancelled {{}}
        ⊤ ▷ f : ? i ≥ 1
        f.true ∨ ¬a.slot ▷ □ done {{}}
        f.false ∧ a.slot ▷ ↑ l(i + 1)
    }} ▸ {exits}
    ⊤ ▷ ■ out {{value}}
"
                ),
                run,
            )
        )
    };
    stuck_and_rejected(
        "P6",
        BOTTOM,
        "X6 E-Impossible",
        &written(
            "⊥",
            "done {}",
            "with [access -> slot {&~cell} ~cell <- 32] => stuck X6 E-Impossible",
        ),
    );
    done_and_accepted(
        "I9",
        &written(
            "□ changed {}",
            "done {} │ changed {}",
            "with [access -> slot {&~cell} ~cell <- 32] => done out {32}",
        ),
    );
}

/// [TK9], [L3]: `next` among the operands uses its set, which holds the
/// loans of its members. An owner that writes a place it lent to a member
/// before the form, where the set is used for the last time, is refused
/// (X4 where the member reads through its borrow); without the write the
/// run ends.
#[test]
fn next_among_the_operands_uses_the_loans_of_its_set_l3() {
    let lent = |write: &str, run: &str| {
        format!(
            "
async control reads(v : &u32) ■ {{ done {{m : u32}} }}
    ⊤ ▷ ■ done {{v}}
{}",
            program(
                " faults",
                &format!(
                    "    ⊤ ▷ ~x : u32 := 1
    ⊤ ▷ ~pool : tasks⟨reads⟩ := tasks⟨reads⟩()
    ⊤ ▷ spawn reads(&x) into pool
{write}    ⊤ ▷ w : Δ await first {{
            n : next(pool) ▸ done {{m}} │ empty {{}}
        }} ▸ cancelled {{}}
    n.empty ▷ ■ other {{}}
    ⊤ ▷ fault \"left\"
"
                ),
                run,
            )
        )
    };
    stuck_and_rejected(
        "L3",
        "cannot write `x` while `x` is lent and its borrow is still used",
        "X4 B1",
        &lent("    ⊤ ▷ x ← 2\n", "=> stuck X4 B1"),
    );
    done_and_accepted("L3", &lent("", "=> faulted \"left\""));
}

/// A mutant of a host pair denies the form's cancellation. A mutant of a
/// ready future takes it twice, and one of an empty set counts the set
/// after the winning operand consumes it. Hold the edits to the oracle's
/// failing step as well as the checker's clause.
#[test]
fn the_mutants_of_a_form_are_stuck_and_rejected_at_the_operand_or_the_form() {
    use villanelle_v2::mutate::{Kind, mutate};

    let host = format!("{TWO}    ⊤ ▷ ■ other {{}}\n");
    let take = "    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}
    ⊤ ▷ d : Δ give(g, 7) ▸ given {} │ gone {back}
    ⊤ ▷ w : Δ await first {
            s : take(&~f) ▸ given {v} │ abandoned {}
        } ▸ cancelled {}
    s.given ▷ ■ out {v}
    ⊤ ▷ ■ other {}
";
    let next = "    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
    ⊤ ▷ w : Δ await first {
            x : next(pool) ▸ done {m} │ empty {}
        } ▸ cancelled {}
    ¬x.empty ▷ a : Δ await next(pool) ▸ done {late} │ empty {}
    ¬x.empty ∧ a.done ▷ ⊥
    ⊤ ▷ ■ other {}
";
    for (body, stimulus, answer, kind, clause, words, state) in [
        (
            host.as_str(),
            "with [recv -> cancelled]",
            "other",
            Kind::DenyFirstCancellation,
            "P6",
            BOTTOM,
            "X6 E-Impossible",
        ),
        (
            take,
            "",
            "out {7}",
            Kind::TakeTwice,
            "L3",
            "cannot write `f`",
            "X4 B1",
        ),
        (
            next,
            "",
            "other",
            Kind::CountEmptied,
            "O2",
            "`pool` may not be available",
            "X2 E-Var",
        ),
    ] {
        let source = program("", body, &format!("{stimulus} => done {answer}"));
        done_and_accepted(clause, &source);
        let tree = text::parse(&source).expect("reads");
        let mutants = mutate(&tree);
        let mut last = mutants.iter().rev();
        let mutant = last.next().expect("a mutant of the form");
        assert_eq!(mutant.kind, kind);
        assert!(last.all(|m| !matches!(
            m.kind,
            Kind::DenyFirstCancellation | Kind::TakeTwice | Kind::CountEmptied
        )));
        let changed = format!(
            "{}\n//! run c() {stimulus} => stuck {state}\n",
            mutant.program.print()
        );
        let error = stuck_and_rejected(clause, words, state, &changed);
        assert_eq!(error.control, "c");
    }
}

/// Host operations named `take` resolve before the built-in. The only
/// operand here is a host wait, so its form gets the cancellation mutant.
#[test]
fn a_declared_take_in_a_form_has_the_host_mutant() {
    use villanelle_v2::mutate::{Kind, mutate};

    let source = "extern async control take() ■ { ok {} │ cancelled {} } uses io
async control c() ■ { done {} } uses io
    ⊤ ▷ w : Δ await first {
            h : take() ▸ ok {}
        } ▸ cancelled {}
    ⊤ ▷ ■ done {}
";
    let run = "//! run c() with [take -> cancelled]";
    done_and_accepted("P6", &format!("{source}{run} => done done\n"));
    let mutants = mutate(&text::parse(source).expect("reads"));
    let last = mutants.last().expect("host mutant");
    assert_eq!(last.kind, Kind::DenyFirstCancellation);
    stuck_and_rejected(
        "P6",
        BOTTOM,
        "X6 E-Impossible",
        &format!("{}\n{run} => stuck X6 E-Impossible\n", last.program.print()),
    );
}
