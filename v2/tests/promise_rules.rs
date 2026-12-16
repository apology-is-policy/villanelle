//! The checker's rules for a promise and its future ([TK8] of the core):
//! the promise is an obligation that a fault or a stop releases ([O5],
//! [T3]), the future is `drop`, `await take` is an `await` for every rule
//! that names one ([TK4], [TK5], [L3] (a)) and a write to the future
//! ([L3]), and the fact logic knows nothing of a link ([S3], [I10]): not
//! what `give` selects, nor what `take` gives. They are held against the
//! oracle on the clause file `promises/e_promise.core`, control by
//! control, and on programs of their own, each of which the oracle runs
//! too. That a run does not come to rest ([E-Rest]) is no claim of the
//! checker: programs that end `deadlocked` are accepted here.

use villanelle_v2::check::{self, CheckedProgram};
use villanelle_v2::{expand, load, resolve, script, text};

const CLAUSES: &str = include_str!("promises/e_promise.core");
const RAILS: &str = include_str!("promises/promises.rails");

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
fn done_and_accepted(label: &str, source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "[{label}] the oracle does not run the program to its end: {:?}\n{source}",
        report.failures
    );
    assert_eq!(report.compared, report.runs, "[{label}]\n{source}");
    accept_core(label, source);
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

const UNCONSUMED: &str = "holds an unconsumed obligation when its scope ends";
const LENT: &str = "is lent and its borrow is still used";
const AT_AN_AWAIT: &str = "an `await` writes the contents of every cell";
const MAY_BE_REACHED: &str = "`⊥` may be reachable on this history";
const MAY_OVERFLOW: &str = "arithmetic result may overflow `u32`";

/// The controls of the clause file in which a run is stuck and which the
/// checker refuses, each with the clause and the words of its message.
const REFUSED: &[(&str, &str, &[&str])] = &[
    ("forgotten", "O5", &["`g`", UNCONSUMED]),
    (
        "promise_overwritten",
        "O4",
        &["`g` holds an unconsumed `must` value and cannot be overwritten"],
    ),
    (
        "promise_read_and_dropped",
        "O3a",
        &["temporary value of kind `must` cannot be discarded"],
    ),
    ("forgotten_in_a_struct", "O5", &["`pair`", UNCONSUMED]),
    (
        "given_twice",
        "O2",
        &["`g` may not be available (unbound or already moved)"],
    ),
    (
        "taken_after_it_moved",
        "O2",
        &["`f` may not be available (unbound or already moved)"],
    ),
    (
        "dead_at_the_await",
        "L3",
        &["cannot write `f` while `f`", LENT],
    ),
];

/// The run that is stuck in a control that the checker accepts, because
/// another control broke the rule and the checker refuses that one: the
/// member waits through a borrow of the future, and its owner assigns to
/// the place while the set holds the loan.
const STUCK_BY_ANOTHER: (&str, &str, &str, &[&str]) = (
    "takes_through",
    "ended_while_waiting",
    "L3",
    &["cannot write `f` while `f`", LENT],
);

/// Whether a clause of the checker is the one that excludes a stuck state
/// of the oracle.
fn excludes(clause: &str, state: &str) -> bool {
    match state {
        "X2 E-Var" => clause == "O2",
        "X4 B1" => clause.starts_with('L'),
        "X5 E-Scope" => clause == "O5",
        "X5 E-Assign" => clause == "O4",
        "X5 E-Temp" => clause == "O3a",
        _ => false,
    }
}

/// The checker held against the oracle on the clause file, control by
/// control: a control in which a run is stuck is refused, by a clause that
/// excludes the stuck state and in the words written for it, and every
/// other is accepted, apart from the pair of `STUCK_BY_ANOTHER`. The six
/// runs that end `deadlocked` are runs of controls that are accepted.
#[test]
fn the_clause_file_is_refused_exactly_where_a_run_is_stuck() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    let program = load(CLAUSES).expect("resolves");
    // The seven named boundaries are checked first, and each is accepted:
    // an error in one would be the error of the whole.
    assert_eq!(program.boundaries.len(), 7);
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(verdicts.len(), 74);
    let (stuck_in, culprit, culprit_clause, culprit_words) = STUCK_BY_ANOTHER;
    let mut failures = Vec::new();
    let (mut refused, mut paired, mut accepted) = (0, 0, 0);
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
    assert_eq!((refused, paired, accepted), (REFUSED.len(), 2, 65));
    assert_eq!(REFUSED.len(), 7);
    // Every control with a stuck run is in the table or is the one of the
    // pair.
    assert_eq!(report.stuck_in.len(), REFUSED.len() + 1);
    // The file whole is refused, for the first of them.
    let whole = check::check(&program).expect_err("a control is refused");
    assert_eq!((whole.control.as_str(), whole.clause), ("forgotten", "O5"));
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

/// Without the eight controls that the checker refuses, the clause file
/// is checked whole, with certificates that the kernel validates, and so
/// is its expansion (Theorem 4), which keeps each decision on a callee
/// that binds a future (`promises.rs`): a `give`, an `abandon` and an
/// `await take` in a callee are checked where the callee is put in place.
#[test]
fn the_clause_file_without_what_is_refused_is_checked_and_so_is_its_expansion() {
    let mut refused: Vec<&str> = REFUSED.iter().map(|(name, _, _)| *name).collect();
    refused.push(STUCK_BY_ANOTHER.1);
    assert_eq!(refused.len(), 8);
    let kept = without(&refused);
    let report = script::check(&kept);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    // The seven runs of the seven refused controls of the table and the
    // run of the owner that ends its member's borrow are gone, and no
    // run that is left is stuck.
    assert_eq!((report.runs, report.compared), (63, 62));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    // The 66 controls that are left, and the two bodies of each of the
    // seven named boundaries.
    let checked = accept_core("the clause file", &kept);
    assert_eq!(checked.bodies.len(), 66 + 2 * 7);
    let tree = text::parse(&kept).expect("reads");
    let expansion = expand::expansion(&tree).expect("it expands");
    assert!(!expansion.kept.is_empty());
    let expanded = resolve::resolve(&expansion.program).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&expanded).unwrap_or_else(|error| panic!("expanded: {error}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("the kernel rejected {error}"));
}

const HOLDS: &str = "
struct pair {g : promise⟨u32⟩, n : u32}
variant perhaps {some {g : promise⟨u32⟩} │ nothing {}}

control drops(f : future⟨u32⟩) ■ { done {} }
    ⊤ ▷ ■ done {}
";

/// [TK8], [T1]: a promise is `must` in whatever holds it. A vector, a
/// map, a box, a cell, a variant and a captured outcome with a promise in
/// it are obligations of the scope that holds them (X5), as a struct is
/// in the clause file, and so is a promise that an iteration of a loop
/// leaves behind. Each is accepted where the promise is taken out and
/// abandoned, or passed on.
#[test]
fn a_promise_is_an_obligation_in_whatever_holds_it_tk8() {
    let forgotten = |name: &str, held: &str| {
        format!(
            "{HOLDS}
control in_it() ■ {{ done {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
{held}
    ⊤ ▷ ■ done {{}}

//! run in_it() => stuck X5 E-Scope
// {name}
"
        )
    };
    for (name, holder, held) in [
        ("a vector", "gs", "    ⊤ ▷ gs : [promise⟨u32⟩] := [g]"),
        (
            "a map",
            "m",
            "    ⊤ ▷ ~m : u32 ⇀ promise⟨u32⟩ := ∅
    ⊤ ▷ i : Δ insert(&~m, 1, g) ▸ inserted {} │ replaced {old}
    i.replaced ▷ a : Δ abandon(old) ▸ done {}",
        ),
        ("a box", "b", "    ⊤ ▷ b : box⟨promise⟨u32⟩⟩ := box(g)"),
        ("a cell", "c", "    ⊤ ▷ c : cell⟨promise⟨u32⟩⟩ := cell(g)"),
        ("a variant", "v", "    ⊤ ▷ v : perhaps := perhaps.some {g}"),
        ("a struct", "s", "    ⊤ ▷ s : pair := pair {g, 4}"),
        ("a captured outcome", "r", "    ⊤ ▷ r := capture give(g, 7)"),
    ] {
        let error = stuck_and_rejected("O5", UNCONSUMED, "X5 E-Scope", &forgotten(name, held));
        assert!(
            error.message.starts_with(&format!("`{holder}` ")),
            "{name}: {error}"
        );
        assert_eq!(error.control, "in_it", "{name}");
    }
    // The outcome of a captured `promise` holds both ends.
    let error = stuck_and_rejected(
        "O5",
        UNCONSUMED,
        "X5 E-Scope",
        "
control never_decided() ■ { done {} }
    ⊤ ▷ m := capture promise⟨u32⟩()
    ⊤ ▷ ■ done {}

//! run never_decided() => stuck X5 E-Scope
",
    );
    assert!(error.message.starts_with("`m` "), "{error}");
    // Each taken out of what holds it, and abandoned.
    done_and_accepted(
        "TK8",
        &format!(
            "{HOLDS}
control each_abandoned() ■ {{ done {{}} }}
    ⊤ ▷ o : Δ promise⟨u32⟩() ▸ made {{e, n}}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {{h, k}}
    ⊤ ▷ r : Δ promise⟨u32⟩() ▸ made {{i, l}}
    ⊤ ▷ s : Δ promise⟨u32⟩() ▸ made {{j, m}}
    ⊤ ▷ b : box⟨perhaps⟩ := box(perhaps.some {{g}})
    ⊤ ▷ c : cell⟨promise⟨u32⟩⟩ := cell(h)
    ⊤ ▷ v : perhaps := perhaps.some {{i}}
    ⊤ ▷ gs : [promise⟨u32⟩] := [j]
    ⊤ ▷ both : pair := pair {{e, 4}}
    ⊤ ▷ pair {{mine, count}} := both
    ⊤ ▷ a0 : Δ abandon(mine) ▸ done {{}}
    ⊤ ▷ x : Δ perhaps(b) ▸ some {{boxed}} │ nothing {{}}
    x.some ▷ a1 : Δ abandon(boxed) ▸ done {{}}
    ⊤ ▷ a2 : Δ abandon(contents(c)) ▸ done {{}}
    ⊤ ▷ d : Δ perhaps(v) ▸ some {{inside}} │ nothing {{}}
    d.some ▷ a3 : Δ abandon(inside) ▸ done {{}}
    ⊤ ▷ t : Δ take(gs) ▸ item {{first, rest}} │ empty {{}}
    t.empty ▷ ⊥
    t.item ▷ a4 : Δ abandon(first) ▸ done {{}}
    t.item ▷ u : Δ take(rest) ▸ item {{second, more}} │ empty {{}}
    u.item ▷ ⊥
    ⊤ ▷ ■ done {{}}

//! run each_abandoned() => done done
"
        ),
    );
    // The operations captured, and their outcomes decided.
    done_and_accepted(
        "TK8",
        &format!(
            "{HOLDS}
control captured_give() ■ {{ left {{}} │ back {{v : u32}} }}
    ⊤ ▷ m := capture promise⟨u32⟩()
    ⊤ ▷ p : Δ outcome(▾m) ▸ made {{g, f}}
    ⊤ ▷ r := capture give(g, 7)
    ⊤ ▷ x : Δ drops(f) ▸ done {{}}
    ⊤ ▷ d : Δ outcome(▾r) ▸ given {{}} │ gone {{back}}
    d.given ▷ ■ left {{}}
    d.gone ▷ ■ back {{back}}

//! run captured_give() => done left
"
        ),
    );
    // In a loop ([I9]): a promise that an iteration makes is given or
    // abandoned before the next, or passed on to it.
    let rounds = |given: &str, run: &str| {
        format!(
            "
async control rounds() ■ {{ sum {{v : u32}} }}
    ⊤ ▷ ~fs : [future⟨u32⟩] := []
    ⊤ ▷ lp : ↻ go(i : u32 := 0) {{
          ⊤ ▷ c : ? i < 3
          c.false ▷ □ out {{}}
          c.true ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
          c.true ▷ a : Δ push(&~fs, f) ▸ done {{}}
{given}          c.true ▷ ↑ go(i + 1)
      }} ▸ out {{}}
    ⊤ ▷ lq : ↻ each(total : u32 := 0) {{
          ⊤ ▷ x : Δ pop(&~fs) ▸ item {{~one}} │ empty {{}}
          x.empty ▷ □ out {{total}}
          x.item ▷ t : Δ await take(&~one) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
          t.given ▷ ↑ each(total +% value)
          x.item ∧ ¬t.given ▷ ↑ each(total)
      }} ▸ out {{sum}}
    ⊤ ▷ ■ sum {{sum}}

//! run rounds() => {run}
"
        )
    };
    done_and_accepted(
        "TK8",
        &rounds(
            "          c.true ▷ d : Δ give(g, i) ▸ given {} │ gone {back}\n",
            "done sum {3}",
        ),
    );
    let error = stuck_and_rejected(
        "O5",
        UNCONSUMED,
        "X5 E-Scope",
        &rounds("", "stuck X5 E-Scope"),
    );
    assert!(error.message.starts_with("`g` "), "{error}");
    done_and_accepted(
        "TK8",
        "
control carried() ■ { left {} │ back {v : u32} }
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}
    ⊤ ▷ lp : ↻ go(i : u32 := 0, mine : promise⟨u32⟩ := g) {
          ⊤ ▷ c : ? i < 3
          c.false ▷ □ out {mine}
          c.true ▷ ↑ go(i + 1, mine)
      } ▸ out {last}
    ⊤ ▷ d : Δ give(last, 7) ▸ given {} │ gone {back}
    d.given ▷ ■ left {}
    d.gone ▷ ■ back {back}

//! run carried() => done left
",
    );
}

/// A named boundary owns what it is given ([F6]): a promise among its
/// parameters is an obligation of its work, and one that it retains is an
/// obligation of its contingency.
#[test]
fn a_named_boundary_owns_the_promise_it_is_given_f6() {
    let supervised = |boundary: &str, body: &str, run: &str| {
        format!(
            "
{boundary}

async control c() ■ {{ got {{v : u32}} │ none {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ supervise b(g)
{body}

//! run c() => {run}
"
        )
    };
    let takes = "    ⊤ ▷ t : Δ await take(&~f) ▸ given {value} │ abandoned {} │ cancelled {}
    t.given ▷ ■ got {value}
    ¬t.given ▷ ■ none {}";
    let ends = "    ⊤ ▷ ■ none {}";
    let work = |work: &str| {
        format!(
            "boundary b(g : promise⟨u32⟩) {{
{work}    ⊤ ▷ terminate
}} contingency (m : string) {{
    ⊤ ▷ terminate
}}"
        )
    };
    let error = stuck_and_rejected(
        "O5",
        UNCONSUMED,
        "X5 E-Scope",
        &supervised(&work(""), ends, "stuck X5 E-Scope"),
    );
    assert_eq!(error.control, "b");
    done_and_accepted(
        "F6",
        &supervised(
            &work("    ⊤ ▷ a : Δ abandon(g) ▸ done {}\n"),
            takes,
            "done none",
        ),
    );
    let retains = |contingency: &str| {
        format!(
            "boundary b(g : promise⟨u32⟩) retains g {{
    ⊤ ▷ fault \"late\"
}} contingency (m : string) {{
{contingency}    ⊤ ▷ terminate
}}"
        )
    };
    done_and_accepted(
        "F6",
        &supervised(
            &retains("    ⊤ ▷ d : Δ give(g, 7) ▸ given {} │ gone {back}\n"),
            takes,
            "done got {7}",
        ),
    );
    let error = stuck_and_rejected(
        "O5",
        UNCONSUMED,
        "X5 E-Scope",
        &supervised(&retains(""), ends, "stuck X5 E-Scope"),
    );
    assert_eq!(error.control, "b contingency");
}

const HOST: &str = "
extern resource lock
extern resource lease on fault release
extern control open_lock(id : u32) ■ { ok {k : lock} } uses io
extern control close_lock(k : lock) ■ { ok {} } uses io
extern control open_lease(id : u32) ■ { ok {k : lease} } uses io
extern control close_lease(k : lease) ■ { ok {} } uses io
extern control risky() ■ { ok {} } faults uses io
extern async control pulse() ■ { ok {} } uses io

struct locked {g : promise⟨u32⟩, k : lock}
struct counted {g : promise⟨u32⟩, n : u32}

async control fails() ■ { done {} } faults
    ⊤ ▷ fault \"the member fails\"
";

/// [T3]: a promise is fault-releasable, since a fault or a stop abandons
/// it. It is held where a call may fault ([F2]), by itself and in a
/// struct; a struct of a promise and a resource that is not `on fault
/// release` is not, and the fault finds its lock held (X8).
#[test]
fn a_promise_is_held_where_a_statement_may_fault_t3_f2() {
    done_and_accepted(
        "F2",
        &format!(
            "{HOST}
control held_in_a_struct() ■ {{ left {{}} │ back {{v : u32}} }} faults uses io
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ both : counted := counted {{g, 4}}
    ⊤ ▷ c : Δ risky() ▸ ok {{}}
    ⊤ ▷ counted {{mine, n}} := both
    ⊤ ▷ d : Δ give(mine, n) ▸ given {{}} │ gone {{back}}
    d.given ▷ ■ left {{}}
    d.gone ▷ ■ back {{back}}

//! run held_in_a_struct() with [risky -> fault \"no\"] => faulted \"no\"
//! run held_in_a_struct() with [risky -> ok] => done left
"
        ),
    );
    done_and_accepted(
        "F2",
        &format!(
            "{HOST}
control held_at_a_fault() ■ {{ done {{}} }} faults uses io
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ c : Δ risky() ▸ ok {{}}
    ⊤ ▷ a : Δ abandon(g) ▸ done {{}}
    ⊤ ▷ ■ done {{}}

//! run held_at_a_fault() with [risky -> fault \"no\"] => faulted \"no\"
//! run held_at_a_fault() with [risky -> ok] => done done
"
        ),
    );
    let error = stuck_and_rejected(
        "F2",
        "`both` holds a non-fault-releasable value where a fault can occur",
        "X8 E-Unwind",
        &format!(
            "{HOST}
control held_at_a_fault() ■ {{ done {{}} }} faults uses io
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ o : Δ open_lock(1) ▸ ok {{k}}
    ⊤ ▷ both : locked := locked {{g, k}}
    ⊤ ▷ c : Δ risky() ▸ ok {{}}
    ⊤ ▷ locked {{mine, key}} := both
    ⊤ ▷ a : Δ abandon(mine) ▸ done {{}}
    ⊤ ▷ z : Δ close_lock(key) ▸ ok {{}}
    ⊤ ▷ ■ done {{}}

//! run held_at_a_fault() with [open_lock -> ok {{lock#1}}; risky -> fault \"no\"] => stuck X8 E-Unwind
"
        ),
    );
    assert_eq!(error.control, "held_at_a_fault");
}

/// A member that holds a resource where it awaits `take`, an owner that
/// faults while the member waits, and the run of the owner.
fn held_at_a_take(resource: &str, awaited: &str, run: &str) -> String {
    format!(
        "{HOST}
async control holds_and_waits(f : future⟨u32⟩) ■ {{ ok {{}} }} uses io
    ⊤ ▷ ~mine : future⟨u32⟩ := f
    ⊤ ▷ o : Δ open_{resource}(1) ▸ ok {{k}}
{awaited}
    ⊤ ▷ c : Δ close_{resource}(k) ▸ ok {{}}
    ⊤ ▷ ■ ok {{}}

async control owner() ■ {{ ok {{}} }} faults uses io
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ ~pool : tasks⟨holds_and_waits⟩ := tasks⟨holds_and_waits⟩()
    ⊤ ▷ spawn holds_and_waits(f) into pool
    ⊤ ▷ w : Δ await pulse() ▸ ok {{}}
    ⊤ ▷ fault \"owner\"

control runs_owner() ■ {{ ok {{}} }} faults uses io
    ⊤ ▷ d : Δ run owner() ▸ ok {{}}
    d.ok ▷ ■ ok {{}}

//! run runs_owner() with [open_{resource} -> ok {{{resource}#1}}; pulse -> ok] => {run}
"
    )
}

const DECIDED: &str =
    "    ⊤ ▷ t : Δ await take(&~mine) ▸ given {value} │ abandoned {} │ cancelled {}";
const CAPTURED: &str = "    ⊤ ▷ r := capture await take(&~mine)
    ⊤ ▷ t : Δ outcome(▾r) ▸ given {value} │ abandoned {} │ cancelled {}";

/// [TK8], [TK4]: a task can be stopped where it waits for a link, so no
/// name in scope holds a value that is not fault-releasable there. The
/// member waits with a lock and is stopped when its owner faults (X8);
/// with a lease, which the stop releases, the run ends by the owner's
/// fault. The same where `take` is captured.
#[test]
fn a_task_can_be_stopped_where_it_awaits_take_tk4() {
    for awaited in [DECIDED, CAPTURED] {
        let error = stuck_and_rejected(
            "TK4",
            "`k` holds a value that is not fault-releasable at an `await`, where the task can be stopped",
            "X8 E-Stop",
            &held_at_a_take("lock", awaited, "stuck X8 E-Stop"),
        );
        assert_eq!(error.control, "holds_and_waits");
        done_and_accepted(
            "TK4",
            &held_at_a_take("lease", awaited, "faulted \"owner\""),
        );
    }
}

/// [TK8], [TK5]: the fault of a member arrives where its owner awaits
/// `take`, as at any `await`, so the owner permits it ([F1]) or the fault
/// has nowhere to go (X8).
#[test]
fn the_fault_of_a_member_arrives_where_its_owner_awaits_take_tk5() {
    let owner_with = |faults: &str, awaited: &str, run: &str| {
        format!(
            "{HOST}
async control waits_with_a_member() ■ {{ done {{}} }}{faults}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~mine}}
    ⊤ ▷ ~pool : tasks⟨fails⟩ := tasks⟨fails⟩()
    ⊤ ▷ spawn fails() into pool
{awaited}
    ⊤ ▷ a : Δ abandon(g) ▸ done {{}}
    ⊤ ▷ n : Δ await next(pool) ▸ done {{}} │ empty {{}}
    n.empty ▷ ⊥
    n.done ▷ e : Δ await next(pool) ▸ done {{}} │ empty {{}}
    n.done ∧ e.done ▷ ⊥
    ⊤ ▷ ■ done {{}}

//! run waits_with_a_member() => {run}
"
        )
    };
    let owner = |faults: &str, run: &str| owner_with(faults, DECIDED, run);
    for awaited in [DECIDED, CAPTURED] {
        let error = stuck_and_rejected(
            "F1",
            "`waits_with_a_member` may fault here without declaring `faults`",
            "X8 E-Unwind",
            &owner_with("", awaited, "stuck X8 E-Unwind"),
        );
        // The statement is the one that awaits `take`.
        let source = owner_with("", awaited, "");
        let at = source
            .lines()
            .position(|line| line.contains("await take"))
            .expect("the await");
        assert_eq!(error.line as usize, at + 1);
        done_and_accepted(
            "TK5",
            &owner_with(" faults", awaited, "faulted \"the member fails\""),
        );
    }
    done_and_accepted("TK5", &owner(" faults", "faulted \"the member fails\""));
}

/// A member that opens the cell it is lent and gives, and an owner that
/// opens the cell and awaits `take`: `held` is what the owner does with
/// its opening before the await, `awaited` the await, `read` what it
/// reads after it.
fn across_a_take(held: &str, awaited: &str, read: &str, run: &str) -> String {
    format!(
        "
async control opens(c : &cell⟨u32⟩, g : promise⟨u32⟩) ■ {{ done {{}} }}
    ⊤ ▷ o : &~u32 := &~open(c)
    ⊤ ▷ o ← 5
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    ⊤ ▷ ■ done {{}}

async control across_a_take() ■ {{ got {{n : u32}} }}
    ⊤ ▷ c : cell⟨u32⟩ := cell(1)
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~mine}}
    ⊤ ▷ ~pool : tasks⟨opens⟩ := tasks⟨opens⟩()
    ⊤ ▷ spawn opens(&c, g) into pool
    ⊤ ▷ o : &~u32 := &~open(c)
{held}{awaited}
{read}
    ⊤ ▷ x : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.empty ▷ ⊥
    x.done ▷ y : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.done ∧ y.done ▷ ⊥
    ⊤ ▷ ■ got {{n}}

//! run across_a_take() => {run}
"
    )
}

/// [TK8], [L3] (a): `await take` is a write to the contents of every
/// cell, as every `await` is. The member opens the cell while its owner
/// waits for the link, and the owner's opening is dead where it reads
/// through it (X4). An opening that is not used after the await is ended
/// by nothing that matters, and the cell is opened again. The same where
/// `take` is captured.
#[test]
fn an_await_of_take_writes_the_contents_of_every_cell_l3() {
    for awaited in [DECIDED, CAPTURED] {
        let error = stuck_and_rejected(
            "L3",
            "cannot `await` while `open(c)` is lent and its borrow is still used",
            "X4 B1",
            &across_a_take("", awaited, "    ⊤ ▷ n : u32 := o", "stuck X4 B1"),
        );
        assert_eq!(error.control, "across_a_take");
        assert!(error.message.contains(AT_AN_AWAIT), "{error}");
        done_and_accepted(
            "L3",
            &across_a_take(
                "    ⊤ ▷ o ← 2\n",
                awaited,
                "    ⊤ ▷ later : &~u32 := &~open(c)\n    ⊤ ▷ n : u32 := later",
                "done got {5}",
            ),
        );
    }
    // A future in a cell is not taken where it stands: the borrow from
    // the opening would be an operand of the await, which ends it. The
    // member puts another future there while the owner waits (X4).
    let error = stuck_and_rejected(
        "L3",
        "cannot `await` while `open(c)` is lent and its borrow is still used",
        "X4 B1",
        "
async control gives(c : &cell⟨future⟨u32⟩⟩, g : promise⟨u32⟩) ■ { done {} }
    ⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {h, k}
    ⊤ ▷ o : &~future⟨u32⟩ := &~open(c)
    ⊤ ▷ o ← k
    ⊤ ▷ d : Δ give(g, 7) ▸ given {} │ gone {back}
    ⊤ ▷ e : Δ give(h, 8) ▸ given {} │ gone {other}
    ⊤ ▷ ■ done {}

async control in_a_cell() ■ { got {n : u32} │ none {} }
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, f}
    ⊤ ▷ c : cell⟨future⟨u32⟩⟩ := cell(f)
    ⊤ ▷ ~pool : tasks⟨gives⟩ := tasks⟨gives⟩()
    ⊤ ▷ spawn gives(&c, g) into pool
    ⊤ ▷ o : &~future⟨u32⟩ := &~open(c)
    ⊤ ▷ t : Δ await take(o) ▸ given {value} │ abandoned {} │ cancelled {}
    ⊤ ▷ x : Δ await next(pool) ▸ done {} │ empty {}
    x.empty ▷ ⊥
    x.done ▷ y : Δ await next(pool) ▸ done {} │ empty {}
    x.done ∧ y.done ▷ ⊥
    t.given ▷ ■ got {value}
    ¬t.given ▷ ■ none {}

//! run in_a_cell() => stuck X4 B1
",
    );
    assert_eq!(error.control, "in_a_cell");
}

const THROUGH: &str = "
control looks(f : &future⟨u32⟩) ■ { ok {} }
    ⊤ ▷ ■ ok {}

async control takes_through(r : &~future⟨u32⟩) ■ { got {v : u32} │ none {} │ stopped {} }
    ⊤ ▷ t : Δ await take(r) ▸ given {value} │ abandoned {} │ cancelled {}
    t.given ▷ ■ got {value}
    t.abandoned ▷ ■ none {}
    t.cancelled ▷ ■ stopped {}
";

/// [TK8], [L3]: the operand of `take` is an exclusive borrow, so the
/// await is a write to the future. It ends a borrow of the future that
/// was made before it, and a `take` through that borrow is stuck (X4);
/// and where a set holds an exclusive loan on the future, the owner does
/// not take from it: the member would read through a borrow that the
/// owner's ended.
#[test]
fn an_await_of_take_is_a_write_to_the_future_l3() {
    let two = |first: &str, second: &str, run: &str| {
        format!(
            "{THROUGH}
async control ended_by_a_take() ■ {{ done {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ r : &~future⟨u32⟩ := &~f
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    ⊤ ▷ t : Δ await take({first}) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
    ⊤ ▷ u : Δ await take({second}) ▸ given {{later}} │ abandoned {{}} │ cancelled {{}}
    ⊤ ▷ ■ done {{}}

//! run ended_by_a_take() => {run}
"
        )
    };
    let error = stuck_and_rejected(
        "L3",
        "cannot write `f` while `f` is lent and its borrow is still used",
        "X4 B1",
        &two("&~f", "r", "stuck X4 B1"),
    );
    assert_eq!(error.control, "ended_by_a_take");
    // The borrow used before the place is taken from again.
    done_and_accepted("L3", &two("r", "&~f", "done done"));
    // The set holds the loan of the borrow that its member waits
    // through. The run is stuck in the member, and the checker refuses
    // the owner.
    let error = stuck_and_rejected(
        "L3",
        "cannot write `f` while `f` is lent and its borrow is still used",
        "X4 B1",
        &format!(
            "{THROUGH}
async control owner_takes_too() ■ {{ done {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ ~pool : tasks⟨takes_through⟩ := tasks⟨takes_through⟩()
    ⊤ ▷ spawn takes_through(&~f) into pool
    ⊤ ▷ t : Δ await take(&~f) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
    ⊤ ▷ d : Δ abandon(g) ▸ done {{}}
    ⊤ ▷ a : Δ await next(pool) ▸ got {{v}} │ none {{}} │ stopped {{}} │ empty {{}}
    a.empty ▷ ⊥
    ¬a.empty ▷ b : Δ await next(pool) ▸ got {{w}} │ none {{}} │ stopped {{}} │ empty {{}}
    ¬a.empty ∧ ¬b.empty ▷ ⊥
    ⊤ ▷ ■ done {{}}

//! run owner_takes_too() cancel_at 1 => stuck X4 B1
"
        ),
    );
    assert_eq!(error.control, "owner_takes_too");
    // A shared borrow of a future reads nothing, since no operation reads
    // a future through one: the run that passes it on after the `take`
    // ends, and the checker refuses it all the same, as it refuses the
    // use of any shared borrow after a write to its place.
    let shared = |before: &str, after: &str| {
        format!(
            "{THROUGH}
async control reads() ■ {{ done {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ r : &future⟨u32⟩ := &f
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
{before}    ⊤ ▷ t : Δ await take(&~f) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
{after}    ⊤ ▷ ■ done {{}}

//! run reads() => done done
"
        )
    };
    let looks = "    ⊤ ▷ k : Δ looks(r) ▸ ok {}\n";
    done_and_rejected(
        "L3",
        "cannot write `f` while `f` is lent and its borrow is still used",
        &shared("", looks),
    );
    done_and_accepted("L3", &shared(looks, ""));
}

/// [TK8], [S3]: no fact is known of what `give` selects, nor of what
/// `take` gives. An alternative that no run of a program takes is one of
/// its histories all the same, so `⊥` stands on none; and where a run
/// takes it, the run is stuck (X6).
#[test]
fn nothing_is_known_of_what_give_and_take_select_tk8() {
    let gives = |dropped: &str, impossible: &str, run: &str| {
        format!(
            "{HOLDS}
control gives() ■ {{ done {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
{dropped}    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    d.{impossible} ▷ ⊥
    ¬d.{impossible} ▷ ■ done {{}}

//! run gives() => {run}
"
        )
    };
    let drops = "    ⊤ ▷ x : Δ drops(f) ▸ done {}\n";
    // The future is held, and `gone` is not selected in any run; it is
    // dropped, and `given` is not.
    done_and_rejected("P6", MAY_BE_REACHED, &gives("", "gone", "done done"));
    done_and_rejected("P6", MAY_BE_REACHED, &gives(drops, "given", "done done"));
    stuck_and_rejected(
        "P6",
        MAY_BE_REACHED,
        "X6 E-Impossible",
        &gives("", "given", "stuck X6 E-Impossible"),
    );
    stuck_and_rejected(
        "P6",
        MAY_BE_REACHED,
        "X6 E-Impossible",
        &gives(drops, "gone", "stuck X6 E-Impossible"),
    );
    let takes = |settled: &str, impossible: &str, run: &str| {
        format!(
            "
async control takes() ■ {{ done {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {{h, k}}
    ⊤ ▷ d : Δ give(h, 7) ▸ given {{}} │ gone {{back}}
{settled}
    ⊤ ▷ t : Δ await take(&~f) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
    t.{impossible} ▷ ⊥
    ¬t.{impossible} ▷ e : Δ abandon(g) ▸ done {{}}
    ¬t.{impossible} ▷ ■ done {{}}

//! run takes() {run}
"
        )
    };
    let given = "    ⊤ ▷ f ← k";
    let nothing = "    ⊤ ▷ kept : future⟨u32⟩ := k";
    // What was given is taken: `abandoned` and `cancelled` are selected
    // in no run of the first program, and `given` in none of the second,
    // whose task waits until the host cancels it.
    done_and_rejected(
        "P6",
        MAY_BE_REACHED,
        &takes(given, "abandoned", "=> done done"),
    );
    done_and_rejected(
        "P6",
        MAY_BE_REACHED,
        &takes(given, "cancelled", "cancel_at 1 => done done"),
    );
    done_and_rejected(
        "P6",
        MAY_BE_REACHED,
        &takes(nothing, "given", "cancel_at 1 => done done"),
    );
    stuck_and_rejected(
        "P6",
        MAY_BE_REACHED,
        "X6 E-Impossible",
        &takes(given, "given", "=> stuck X6 E-Impossible"),
    );
    stuck_and_rejected(
        "P6",
        MAY_BE_REACHED,
        "X6 E-Impossible",
        &takes(nothing, "cancelled", "cancel_at 1 => stuck X6 E-Impossible"),
    );
    // With every alternative written out, each program is accepted, the
    // one that ends `deadlocked` where the host does not cancel among
    // them: that a run does not come to rest is no claim of the checker.
    let written_out = |settled: &str, runs: &str| {
        format!(
            "
async control takes() ■ {{ got {{v : u32}} │ none {{}} │ stopped {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ q : Δ promise⟨u32⟩() ▸ made {{h, k}}
    ⊤ ▷ d : Δ give(h, 7) ▸ given {{}} │ gone {{back}}
{settled}
    ⊤ ▷ t : Δ await take(&~f) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
    ⊤ ▷ e : Δ abandon(g) ▸ done {{}}
    t.given ▷ ■ got {{value}}
    t.abandoned ▷ ■ none {{}}
    t.cancelled ▷ ■ stopped {{}}

{runs}
"
        )
    };
    done_and_accepted(
        "TK8",
        &written_out(
            given,
            "//! run takes() => done got {7}\n//! run takes() cancel_at 1 => done got {7}",
        ),
    );
    let at_rest = written_out(
        nothing,
        "//! run takes() => deadlocked\n//! run takes() cancel_at 1 => done stopped",
    );
    done_and_accepted("E-Rest", &at_rest);
    // What `take` gives is a value of its type and nothing more, and so
    // is what `gone` gives back, although it is the value that was given:
    // the contract of `give` has no condition (section 3 of the core).
    let one_more = |sum: &str| {
        format!(
            "
async control one_more() ■ {{ got {{v : u32}} │ none {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    ⊤ ▷ t : Δ await take(&~f) ▸ given {{value}} │ abandoned {{}} │ cancelled {{}}
    t.given ▷ ■ got {{value {sum} 1}}
    ¬t.given ▷ ■ none {{}}

//! run one_more() => done got {{8}}
"
        )
    };
    let error = done_and_rejected("P5", MAY_OVERFLOW, &one_more("+"));
    assert!(
        error
            .to_string()
            .ends_with("with back = 0, value = 4294967295"),
        "{error}"
    );
    done_and_accepted("P5", &one_more("+%"));
    let came_back = |sum: &str| {
        format!(
            "{HOLDS}
control came_back() ■ {{ back {{v : u32}} │ left {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ x : Δ drops(f) ▸ done {{}}
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    d.gone ▷ ■ back {{back {sum} 1}}
    d.given ▷ ■ left {{}}

//! run came_back() => done back {{8}}
"
        )
    };
    let error = done_and_rejected("P5", MAY_OVERFLOW, &came_back("+"));
    assert!(
        error.to_string().ends_with("with back = 4294967295"),
        "{error}"
    );
    done_and_accepted("P5", &came_back("+%"));
}

/// [I10]: a control whose signature holds a promise or a future is not
/// pure. What `give` selects depends on the link, of which no term
/// speaks, so two decisions on such a control may differ where the logic
/// has one name for their operands: `makes` has no operand, and its two
/// promises would be one term (X6). [W14] takes only a pure control for a
/// parameter of control type, so none that is given an end of a link is
/// given for one.
#[test]
fn a_control_whose_signature_holds_an_end_of_a_link_is_not_pure_i10() {
    let twice = |arm: &str, contract: &str, run: &str| {
        format!(
            "{HOLDS}
control makes() ■ {{ made {{g : promise⟨u32⟩, f : future⟨u32⟩}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ ■ made {{g, f}}

control relays(g : promise⟨u32⟩) ■ {{ given {{}} │ gone {{}} }}
    ⊤ ▷ d : Δ give(g, 7) ▸ given {{}} │ gone {{back}}
    d.given ▷ ■ given {{}}
    d.gone ▷ ■ gone {{}}

control twice() ■ {{ ok {{}}{contract} }}
    ⊤ ▷ m : Δ makes() ▸ made {{g1, f1}}
    ⊤ ▷ n : Δ makes() ▸ made {{g2, f2}}
    ⊤ ▷ x : Δ drops(f1) ▸ done {{}}
    ⊤ ▷ a : Δ relays(g1) ▸ given {{}} │ gone {{}}
    ⊤ ▷ b : Δ relays(g2) ▸ given {{}} │ gone {{}}
    a.gone ∧ b.given ▷ {arm}
    ¬(a.gone ∧ b.given) ▷ ■ ok {{}}

//! run twice() => {run}
"
        )
    };
    let error = stuck_and_rejected(
        "P6",
        MAY_BE_REACHED,
        "X6 E-Impossible",
        &twice("⊥", "", "stuck X6 E-Impossible"),
    );
    assert_eq!(error.control, "twice");
    // Where the arm is written out, the two answers may differ.
    done_and_accepted("I10", &twice("■ differ {}", " │ differ {}", "done differ"));
    // The same two decisions on a control with no end of a link in its
    // signature are decisions on a pure operation, and the arm is
    // impossible.
    done_and_accepted(
        "I10",
        "
control makes() ■ { made {n : u32} }
    ⊤ ▷ ■ made {4}

control relays(n : u32) ■ { given {} │ gone {} }
    ⊤ ▷ t : ? n = 0
    t.true ▷ ■ gone {}
    t.false ▷ ■ given {}

control twice() ■ { ok {} }
    ⊤ ▷ m : Δ makes() ▸ made {g1}
    ⊤ ▷ n : Δ makes() ▸ made {g2}
    ⊤ ▷ a : Δ relays(g1) ▸ given {} │ gone {}
    ⊤ ▷ b : Δ relays(g2) ▸ given {} │ gone {}
    a.gone ∧ b.given ▷ ⊥
    ¬(a.gone ∧ b.given) ▷ ■ ok {}

//! run twice() => done ok
",
    );
    for (given, parameter, operand) in [
        (
            "control relays(g : promise⟨u32⟩) ■ { yes {} │ no {} }
    ⊤ ▷ d : Δ give(g, 7) ▸ given {} │ gone {back}
    d.given ▷ ■ yes {}
    d.gone ▷ ■ no {}",
            "promise⟨u32⟩",
            "g",
        ),
        (
            "control relays(f : &future⟨u32⟩) ■ { yes {} │ no {} }
    ⊤ ▷ ■ yes {}",
            "&future⟨u32⟩",
            "&f",
        ),
    ] {
        let source = format!(
            "{given}

control asks(how : ({parameter}) ■ {{ yes {{}} │ no {{}} }}, x : {parameter}) ■ {{ ok {{}} }}
    ⊤ ▷ a : Δ how(x) ▸ yes {{}} │ no {{}}
    ⊤ ▷ ■ ok {{}}

control gives() ■ {{ ok {{}} }}
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, f}}
    ⊤ ▷ d : Δ asks(relays, {operand}) ▸ ok {{}}
    ⊤ ▷ ■ ok {{}}
"
        );
        let error =
            load(&source).expect_err("a control that is given an end of a link is not pure");
        assert!(
            error.contains(
                "`relays` is given for a parameter of control type, and is not pure [W14]"
            ),
            "{error}"
        );
    }
}

/// [S3]: a promise and a future are uninterpreted sorts, each of the type
/// written, so a counterexample shows no number for a name of one.
#[test]
fn a_promise_and_a_future_have_sorts_of_their_own_s3() {
    use villanelle_v2::terms::SortTag;
    let program = load(
        "control c(g : promise⟨u32⟩, f : future⟨u32⟩, r : &~future⟨bool⟩, n : u32) ■ { ok {} }\n⊤ ▷ a : Δ abandon(g) ▸ done {}\n⊤ ▷ ■ ok {}\n",
    )
    .expect("resolves");
    let sort = |index: usize| SortTag::from_type(&program.controls[0].parameters[index].ty);
    assert_eq!(sort(0), Some(SortTag::Promise("u32".to_string())));
    assert_eq!(sort(1), Some(SortTag::Future("u32".to_string())));
    assert_eq!(sort(2), Some(SortTag::Future("bool".to_string())));
    assert_eq!(sort(3), Some(SortTag::Int));
    let error = reject_core(
        "P5",
        MAY_OVERFLOW,
        "
control shows(g : promise⟨u32⟩, f : future⟨u32⟩, n : u32) ■ { ok {m : u32} }
    ⊤ ▷ a : Δ abandon(g) ▸ done {}
    ⊤ ▷ ■ ok {n + 1}
",
    );
    assert!(
        error
            .to_string()
            .ends_with("on history [a.done] with n = 4294967295"),
        "{error}"
    );
}

/// The Rails file is accepted whole, with the abstract instances of its
/// generic declarations, and the kernel validates its certificates.
/// Generic code holds no value of a parameter type where it awaits, since
/// such a value is not fault-releasable ([TK4], [T1a]): a generic control
/// that awaits `take` with one in scope is refused in its abstract
/// instance, though each of its instances at a type that is
/// fault-releasable would be accepted.
#[test]
fn the_promises_of_the_rails_file_are_checked_with_its_generic_declarations() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (18, 18));
    let (program, templates) =
        villanelle_v2::load_surface_with_templates(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let templates = templates.expect("the file has generic declarations");
    let checked = villanelle_v2::check_with_templates(&program, Some(&templates))
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.len(), 2);
    for checked in &checked {
        assert!(!checked.certificates.is_empty());
        checked
            .revalidate()
            .unwrap_or_else(|error| panic!("the kernel rejected {error}"));
    }
    let abstracted: Vec<&str> = templates
        .controls
        .iter()
        .filter(|control| control.name.contains('‹'))
        .map(|control| control.name.as_str())
        .collect();
    assert_eq!(
        abstracted,
        [
            "hold⟨‹hold.t›⟩",
            "owe⟨‹owe.t›⟩",
            "pass⟨‹pass.t›⟩",
            "relay⟨‹relay.t›⟩",
            "settle⟨‹settle.t›⟩",
            "wait⟨‹wait.t›⟩"
        ]
    );
    let held = "
struct waiting<t> {f: future<u32>, tag: t}

async control wait<t>(w: waiting<t>) ■ out {n: u32, tag: t}
│ waiting {f, tag} := w
│ ~mine := f
│ Δ await take(~mine)
│ ├ given {value} → ■ out {value, tag}
│ ├ abandoned     → ■ out {0, tag}
│ └ cancelled     → ■ out {1, tag}
╵

async control c() ■ out {n: u32, flag: bool}
│ Δ promise(): made {giver: promise<u32>, taker}
│ Δ give(▾giver, 9): given │ gone {back}
│ forward await wait(waiting {taker, true})
╵

//! run c() => done out {9, true}
";
    let report = script::check_surface(held);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let (program, templates) =
        villanelle_v2::load_surface_with_templates(held).unwrap_or_else(|error| panic!("{error}"));
    // The program, which has the instance at `bool`, is accepted, and the
    // abstract instance is refused.
    check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    let error = villanelle_v2::check_with_templates(&program, templates.as_ref())
        .expect_err("the abstract instance holds a value of its parameter type at an await");
    assert_eq!(
        (error.control.as_str(), error.clause),
        ("wait⟨‹wait.t›⟩", "TK4")
    );
    assert!(
        error.message.contains(
            "`tag` holds a value that is not fault-releasable at an `await`, where the task can be stopped"
        ),
        "{error}"
    );
}
