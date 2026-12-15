//! The checker's rules for a cell: the loan of an opening ([L1] of the
//! core), the three writes to the contents of cells that [L3] counts, when
//! the contents of two cells are one place (section 7.5), [L4] for a
//! borrow from an opening, and what the fact logic says of a cell ([S3],
//! [I7], [I10]). They are held against the oracle on the clause file
//! `cells/e_cell.core`, control by control, and on programs of their own,
//! each of which the oracle runs too.

use villanelle_v2::check::{self, CheckedProgram};
use villanelle_v2::{codegen, load, script};

const CLAUSES: &str = include_str!("cells/e_cell.core");
const RAILS: &str = include_str!("cells/cells.rails");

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

const OVERFLOW: &str = "arithmetic result may overflow `u32`";
const LENT: &str = "is lent and its borrow is still used";
const EVERY_CELL_IN_IT: &str = "a write to a place writes the contents of every cell in it";
const AT_AN_AWAIT: &str = "an `await` writes the contents of every cell";
const MAY_OPEN: &str = "the operation may open the cell";

/// The controls of the clause file in which a run is stuck, each with the
/// clause by which the checker refuses it and the words of its message:
/// what is done, and the loan that it meets.
const REFUSED: &[(&str, &str, &[&str])] = &[
    // An opening against an opening of what may be the same cell.
    (
        "two_elements",
        "L3",
        &["cannot write `open(cells[…])` while `open(cells[…])`", LENT],
    ),
    (
        "second_ends_first",
        "L3",
        &["cannot write `open(common)` while `open(common)`", LENT],
    ),
    (
        "second_ends_what_the_first_lent",
        "L3",
        &["cannot write `open(common)` while `open(common)`", LENT],
    ),
    (
        "outer_ends_inner",
        "L3",
        &["cannot write `open(common)` while `open(common)`", LENT],
    ),
    (
        "two_ways",
        "L3",
        &["cannot write `open(*b)` while `open(*a)`", LENT],
    ),
    (
        "borrowed_and_owned",
        "L3",
        &["cannot write `open(common)` while `open(*r)`", LENT],
    ),
    // [L3] (c): a write to a place that holds the cell.
    (
        "assigned_under",
        "L3",
        &[
            "cannot write `common` while `open(common)`",
            EVERY_CELL_IN_IT,
        ],
    ),
    (
        "moved_under",
        "L3",
        &[
            "cannot write `common` while `open(common)`",
            EVERY_CELL_IN_IT,
        ],
    ),
    (
        "taken_under",
        "L3",
        &[
            "cannot write `common` while `open(common)`",
            EVERY_CELL_IN_IT,
        ],
    ),
    (
        "lent_exclusively_under",
        "L3",
        &[
            "cannot write `common` while `open(common)`",
            EVERY_CELL_IN_IT,
        ],
    ),
    (
        "grown_under",
        "L3",
        &[
            "cannot write `*all` while `open(*all[…])`",
            EVERY_CELL_IN_IT,
        ],
    ),
    // The end of an iteration is a write to the names of its scope.
    (
        "goes_round_with_a_cell",
        "L3",
        &["cannot write `local` while `open(local)`", EVERY_CELL_IN_IT],
    ),
    // [L3] (a): an `await`.
    (
        "member",
        "L3",
        &["cannot `await` while `open(*common)`", AT_AN_AWAIT],
    ),
    (
        "waits_for_a_member",
        "L3",
        &["cannot `await` while `open(common)`", AT_AN_AWAIT],
    ),
    (
        "waits_in_a_control",
        "L3",
        &["cannot `await` while `open(common)`", AT_AN_AWAIT],
    ),
    // [L3] (b): an operand that gives a way to a cell.
    (
        "lent_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(common)`",
            MAY_OPEN,
        ],
    ),
    (
        "passed_on_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(common)`",
            MAY_OPEN,
        ],
    ),
    (
        "sliced_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(cells[…])`",
            MAY_OPEN,
        ],
    ),
    (
        "seen_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(common)`",
            MAY_OPEN,
        ],
    ),
    (
        "spawned_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨[u32]⟩` while `open(common)`",
            MAY_OPEN,
        ],
    ),
    (
        "run_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨[u32]⟩` while `open(common)`",
            MAY_OPEN,
        ],
    ),
    (
        "captured_under",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(common)`",
            MAY_OPEN,
        ],
    ),
    // In the contents of a cell too: a way to a cell of `outer` is a way
    // to the cell in it.
    (
        "inner_and_outer",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(*r)`",
            MAY_OPEN,
        ],
    ),
    // [L1]: an opening reads its cell, and holds the loans of the borrow
    // through which the cell is reached.
    (
        "read_ends_exclusive",
        "L3",
        &["cannot read `common` while `common`", LENT],
    ),
    (
        "opened_through_dead",
        "L3",
        &["cannot write `common` while `common`", LENT],
    ),
    (
        "opened_under_exclusive",
        "L3",
        &["cannot read `common` while `common`", LENT],
    ),
    (
        "written_beside",
        "L3",
        &["cannot write `both.count` while `both`", LENT],
    ),
    // A cell has the kind of what it holds, and `cell` and `contents`
    // consume.
    (
        "kept",
        "O5",
        &["`common` holds an unconsumed obligation when its scope ends"],
    ),
    (
        "read_and_dropped",
        "O3a",
        &["temporary value of kind `must` cannot be discarded"],
    ),
    ("consumed", "O2", &["`xs` may not be available"]),
    ("taken_twice", "O2", &["`common` may not be available"]),
];

/// The controls of the clause file that the checker refuses although no
/// run is stuck in them, with the clause, the words of the message and the
/// reason.
const ASKS_MORE: &[(&str, &str, &[&str], &str)] = &[
    (
        "another_of_the_type",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(common)`",
            MAY_OPEN,
        ],
        "[L3] (b) goes by the type of the cell: the cell that is given is taken for the one that is open",
    ),
    (
        "another_assigned",
        "L3",
        &["cannot write `other` while `open(*r)`", EVERY_CELL_IN_IT],
        "[L3] (c): a cell behind a borrow name and a cell of a name that owns are taken for one (section 7.5)",
    ),
    (
        "gives_both",
        "L3",
        &[
            "cannot give a way to a cell of the type `cell⟨outer⟩` while `open(common)`",
            MAY_OPEN,
        ],
        "its run is stuck in `inner_and_outer`, which it gives a borrow from an opening together with a way to its cell",
    ),
];

/// The run that is stuck in a control that the checker accepts, because
/// another control broke the rule and the checker refuses that one: the
/// control in which the run is stuck, the control that broke the rule, its
/// clause and the words of the message.
const STUCK_BY_ANOTHER: (&str, &str, &str, &[&str]) = (
    "takes_a_leak",
    "leaks",
    "L4",
    &["borrowed payload `x` in exit `got` holds a loan on `open(*common)`"],
);

/// Whether a clause of the checker is the one that excludes a stuck state
/// of the oracle.
fn excludes(clause: &str, state: &str) -> bool {
    match state {
        "X2 E-Var" => clause == "O2",
        "X4 B1" => clause.starts_with('L'),
        "X5 E-Scope" => clause == "O5",
        "X5 E-Temp" => clause == "O3a",
        _ => false,
    }
}

/// The checker held against the oracle on the clause file, control by
/// control: a control in which a run is stuck is refused, by a clause that
/// excludes the stuck state and in the words written for it, and every
/// other is accepted, apart from the three of `ASKS_MORE` and the pair of
/// `STUCK_BY_ANOTHER`.
#[test]
fn the_clause_file_is_refused_exactly_where_a_run_is_stuck() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    let program = load(CLAUSES).expect("resolves");
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(verdicts.len(), 70);
    let (stuck_in, culprit, culprit_clause, culprit_words) = STUCK_BY_ANOTHER;
    let mut failures = Vec::new();
    let (mut refused, mut asked_more, mut paired, mut accepted) = (0, 0, 0, 0);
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
        } else if let Some((_, clause, words, _)) =
            ASKS_MORE.iter().find(|(name, _, _, _)| name == control)
        {
            assert!(stuck.is_none(), "{control}: {stuck:?}");
            asked_more += 1;
            failures.extend(said(clause, words));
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
        (refused, asked_more, paired, accepted),
        (REFUSED.len(), ASKS_MORE.len(), 2, 34)
    );
    assert_eq!(REFUSED.len(), 31);
    // Every control with a stuck run is in the two tables.
    assert_eq!(report.stuck_in.len(), REFUSED.len() + 1);
    // The file whole is refused, for the first of them.
    let whole = check::check(&program).expect_err("a control is refused");
    assert_eq!(
        (whole.control.as_str(), whole.clause),
        ("two_elements", "L3")
    );
}

const BUMP_AND_RAISE: &str = "
struct outer {inner : cell⟨u32⟩, count : u32}

control bump(common : &cell⟨u32⟩)
    ■ { done {} }
    ⊤ ▷ q : &~u32 := &~open(common)
    ⊤ ▷ q ← q +% 1
    ⊤ ▷ ■ done {}

control raise(common : &cell⟨u32⟩)
    ■ { done {} }
    ⊤ ▷ q : &~u32 := &~open(common)
    ⊤ ▷ q ← u32.max
    ⊤ ▷ ■ done {}

control set(slot : &~u32)
    ■ { done {} }
    ⊤ ▷ slot ← 7
    ⊤ ▷ ■ done {}
";

/// [I7]: an opening is a logical name of its own for the contents of the
/// cell where it is made. Nothing is known of them there: not what
/// `cell(e)` was given, and not what an earlier opening learned or wrote,
/// which another holder of the cell may have changed since.
#[test]
fn nothing_is_known_of_the_contents_at_an_opening_i7() {
    let control = |body: &str, run: &str| {
        format!(
            "{BUMP_AND_RAISE}
control c()
    ■ {{ ok {{x : u32}} }}
    ⊤ ▷ common : cell⟨u32⟩ := cell(4)
{body}
//! run c() => {run}
"
        )
    };
    // The contents are 4 in the one run, and no term says so.
    done_and_rejected(
        "P5",
        OVERFLOW,
        &control(
            "    ⊤ ▷ q : &~u32 := &~open(common)\n    ⊤ ▷ ■ ok {q + 1}",
            "done ok {5}",
        ),
    );
    // While the name of an opening lives it is read and written as a
    // borrow that arrives as a parameter is: a test of the contents is a
    // fact of it, and so is a write through it.
    done_and_accepted(
        "I7",
        &control(
            "    ⊤ ▷ q : &~u32 := &~open(common)\n    ⊤ ▷ t : ? q < 9\n    t.true ▷ ■ ok {q + 1}\n    t.false ▷ ■ ok {0}",
            "done ok {5}",
        ),
    );
    done_and_accepted(
        "I7",
        &control(
            "    ⊤ ▷ q : &~u32 := &~open(common)\n    ⊤ ▷ q ← 4\n    ⊤ ▷ ■ ok {q + 1}",
            "done ok {5}",
        ),
    );
    // The next opening is another name. What the first wrote is not
    // known of it,
    done_and_rejected(
        "P5",
        OVERFLOW,
        &control(
            "    ⊤ ▷ q : &~u32 := &~open(common)\n    ⊤ ▷ q ← 4\n    ⊤ ▷ r : &~u32 := &~open(common)\n    ⊤ ▷ ■ ok {r + 1}",
            "done ok {5}",
        ),
    );
    // and need not hold of it: a control that was lent the cell wrote the
    // contents in between (X7).
    stuck_and_rejected(
        "P5",
        OVERFLOW,
        "X7 E-Arith",
        &control(
            "    ⊤ ▷ q : &~u32 := &~open(common)\n    ⊤ ▷ q ← 4\n    ⊤ ▷ d : Δ raise(&common) ▸ done {}\n    ⊤ ▷ r : &~u32 := &~open(common)\n    ⊤ ▷ ■ ok {r + 1}",
            "stuck X7 E-Arith",
        ),
    );
    // Neither does what the first learned by a test.
    stuck_and_rejected(
        "P5",
        OVERFLOW,
        "X7 E-Arith",
        &control(
            "    ⊤ ▷ q : &~u32 := &~open(common)\n    ⊤ ▷ t : ? q < 9\n    t.false ▷ ■ ok {0}\n    t.true ▷ d : Δ raise(&common) ▸ done {}\n    t.true ▷ r : &~u32 := &~open(common)\n    t.true ▷ ■ ok {r + 1}",
            "stuck X7 E-Arith",
        ),
    );
    // `contents(e)` is a name of which nothing is known, the value that
    // `cell(e)` was given included: an opening may have written the
    // contents since (X7).
    done_and_rejected(
        "P5",
        OVERFLOW,
        &control("    ⊤ ▷ ■ ok {contents(▾common) + 1}", "done ok {5}"),
    );
    done_and_accepted(
        "I7",
        &control("    ⊤ ▷ ■ ok {contents(▾common) +% 1}", "done ok {5}"),
    );
    stuck_and_rejected(
        "P5",
        OVERFLOW,
        "X7 E-Arith",
        &control(
            "    ⊤ ▷ d : Δ raise(&common) ▸ done {}\n    ⊤ ▷ ■ ok {contents(▾common) + 1}",
            "stuck X7 E-Arith",
        ),
    );
}

/// [I7], [I9]: a write through an opening gives the cell no new logical
/// name, nor the name that holds the cell: what is known beside the cell
/// stays known. So it is where the opening is lent to an operation, and
/// where the cell is behind a borrow that arrived as a parameter.
#[test]
fn a_write_through_an_opening_renames_nothing_i7() {
    let control = |opened: &str| {
        format!(
            "{BUMP_AND_RAISE}
control c()
    ■ {{ ok {{x : u32}} }}
    ⊤ ▷ both : outer := outer {{cell(1), 250}}
{opened}
    ⊤ ▷ ■ ok {{both.count + 1}}

//! run c() => done ok {{251}}
"
        )
    };
    done_and_accepted(
        "I7",
        &control("    ⊤ ▷ q : &~u32 := &~open(both.inner)\n    ⊤ ▷ q ← 9"),
    );
    done_and_accepted(
        "I7",
        &control("    ⊤ ▷ s : Δ set(&~open(both.inner)) ▸ done {}"),
    );
    done_and_accepted("I7", &control("    ⊤ ▷ b : Δ bump(&both.inner) ▸ done {}"));
    let behind = format!(
        "{BUMP_AND_RAISE}
control d(both : &outer) ⊢ both.count < 9
    ■ {{ ok {{x : u32}} }}
    ⊤ ▷ q : &~u32 := &~open(both.inner)
    ⊤ ▷ q ← 9
    ⊤ ▷ s : Δ set(&~open(both.inner)) ▸ done {{}}
    ⊤ ▷ ■ ok {{both.count + 1}}

control c()
    ■ {{ ok {{x : u32}} }}
    ⊤ ▷ both : outer := outer {{cell(1), 3}}
    ⊤ ▷ e : Δ d(&both) ▸ ok {{x}}
    ⊤ ▷ ■ ok {{x}}

//! run c() => done ok {{4}}
"
    );
    done_and_accepted("I7", &behind);
    // The fact is one of the name and not of the opening: without it the
    // sum is refused.
    done_and_rejected(
        "P5",
        OVERFLOW,
        &behind.replace(" ⊢ both.count < 9", "").replace(
            "⊤ ▷ both : outer := outer {cell(1), 3}",
            "⊤ ▷ both : outer := outer {cell(1), 3}\n    ⊤ ▷ ⊢ both.count = 3",
        ),
    );
}

/// [I10]: a control whose signature holds a cell is not pure. What it
/// does with the cell depends on the contents, of which no term speaks,
/// so two decisions on it with equal arguments may differ (X6). [W14]
/// takes only a pure control for a parameter of control type, so none
/// that is lent a cell is given for one.
#[test]
fn a_control_whose_signature_holds_a_cell_is_not_pure_i10() {
    let peek = "
control peek(c : &cell⟨u32⟩)
    ■ { zero {} │ other {} }
    ⊤ ▷ q : &~u32 := &~open(c)
    ⊤ ▷ t : ? q = 0
    t.true ▷ ■ zero {}
    t.false ▷ ■ other {}
";
    let twice = format!(
        "{BUMP_AND_RAISE}{peek}
control twice()
    ■ {{ ok {{}} }}
    ⊤ ▷ common : cell⟨u32⟩ := cell(0)
    ⊤ ▷ a : Δ peek(&common) ▸ zero {{}} │ other {{}}
    ⊤ ▷ u : Δ bump(&common) ▸ done {{}}
    ⊤ ▷ b : Δ peek(&common) ▸ zero {{}} │ other {{}}
    a.zero ∧ b.other ▷ ⊥
    ¬(a.zero ∧ b.other) ▷ ■ ok {{}}

//! run twice() => stuck X6 E-Impossible
"
    );
    stuck_and_rejected("P6", "`⊥` may be reachable", "X6 E-Impossible", &twice);
    // Where the two answers agree in every run, the arm is written out.
    done_and_accepted(
        "I10",
        &twice
            .replace("⊤ ▷ u : Δ bump(&common) ▸ done {}\n", "")
            .replace("a.zero ∧ b.other ▷ ⊥", "a.zero ∧ b.other ▷ ■ ok {}")
            .replace("stuck X6 E-Impossible", "done ok"),
    );
    // The same two decisions on a control that is lent a number and no
    // cell are decisions on a pure operation, and the arm is impossible.
    done_and_accepted(
        "I10",
        "
control look(c : &u32)
    ■ { zero {} │ other {} }
    ⊤ ▷ t : ? c = 0
    t.true ▷ ■ zero {}
    t.false ▷ ■ other {}

control twice()
    ■ { ok {} }
    ⊤ ▷ common : u32 := 0
    ⊤ ▷ a : Δ look(&common) ▸ zero {} │ other {}
    ⊤ ▷ b : Δ look(&common) ▸ zero {} │ other {}
    a.zero ∧ b.other ▷ ⊥
    ¬(a.zero ∧ b.other) ▷ ■ ok {}

//! run twice() => done ok
",
    );
    // A control of a control type is decided as a pure operation, so it
    // is given none that is lent a cell: this program would be stuck as
    // the first is.
    let given = format!(
        "{BUMP_AND_RAISE}{peek}
control asks(g : (&cell⟨u32⟩) ■ {{ zero {{}} │ other {{}} }}, common : &cell⟨u32⟩)
    ■ {{ ok {{}} }}
    ⊤ ▷ a : Δ g(common) ▸ zero {{}} │ other {{}}
    ⊤ ▷ u : Δ bump(common) ▸ done {{}}
    ⊤ ▷ b : Δ g(common) ▸ zero {{}} │ other {{}}
    a.zero ∧ b.other ▷ ⊥
    ¬(a.zero ∧ b.other) ▷ ■ ok {{}}

control gives()
    ■ {{ ok {{}} }}
    ⊤ ▷ common : cell⟨u32⟩ := cell(0)
    ⊤ ▷ d : Δ asks(peek, &common) ▸ ok {{}}
    ⊤ ▷ ■ ok {{}}
"
    );
    let error = load(&given).expect_err("a control that is lent a cell is not pure");
    assert!(
        error.contains("`peek` is given for a parameter of control type, and is not pure [W14]"),
        "{error}"
    );
}

const TASKS: &str = "
extern async control pulse() ■ { ok {} } uses io

async control steady(common : &cell⟨[u32]⟩, id : u32) ⊢ id < 100
    ■ { done {} }
    uses io
    ⊤ ▷ q : &~[u32] := &~open(common)
    ⊤ ▷ a : Δ push(&~q, id) ▸ done {}
    ⊤ ▷ w : Δ await pulse() ▸ ok {}
    ⊤ ▷ r : &~[u32] := &~open(common)
    ⊤ ▷ c : Δ push(&~r, id + 10) ▸ done {}
    ⊤ ▷ ■ done {}

async control holds(slot : &~[u32])
    ■ { done {} }
    uses io
    ⊤ ▷ a : Δ push(&~slot, 1) ▸ done {}
    ⊤ ▷ w : Δ await pulse() ▸ ok {}
    ⊤ ▷ c : Δ push(&~slot, 2) ▸ done {}
    ⊤ ▷ ■ done {}
";

/// [L3] (a): the supervision of an `async boundary` is a write to the
/// contents of every cell, as an `await` is. The body of the boundary
/// waits in the task that supervises it ([E-Supervise]), and a member that
/// runs in the meantime opens the cell (X4).
#[test]
fn the_supervision_of_an_async_boundary_writes_the_contents_of_every_cell_l3() {
    let program = |boundary: &str, held: &str, read: &str, run: &str| {
        format!(
            "{TASKS}
{boundary} waits() {{
    ⊤ ▷ {held}
    ⊤ ▷ terminate
}} contingency (m : string) {{
    ⊤ ▷ terminate
}}

async control across()
    ■ {{ ok {{n : usize}} }}
    uses io
    ⊤ ▷ common : cell⟨[u32]⟩ := cell([])
    ⊤ ▷ ~pool : tasks⟨steady⟩ := tasks⟨steady⟩()
    ⊤ ▷ spawn steady(&common, 1) into pool
    ⊤ ▷ q : &~[u32] := &~open(common)
    ⊤ ▷ supervise waits()
    ⊤ ▷ n : usize := {read}
    ⊤ ▷ x : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.done ▷ y : Δ await next(pool) ▸ done {{}} │ empty {{}}
    y.empty ▷ ■ ok {{n}}
    y.done ▷ ⊥
    x.empty ▷ ⊥

//! run across() with [pulse -> ok; pulse -> ok] => {run}
"
        )
    };
    let waits = "p : Δ await pulse() ▸ ok {}";
    let error = stuck_and_rejected(
        "L3",
        "cannot supervise an `async boundary`, whose body waits, while `open(common)` is lent and its borrow is still used",
        "X4 B1",
        &program("async boundary", waits, "len(q)", "stuck X4 B1"),
    );
    assert_eq!(error.control, "across");
    assert!(error.message.contains(AT_AN_AWAIT), "{error}");
    // The opening that is not used after the supervision is ended by
    // nothing that matters.
    done_and_accepted("L3", &program("async boundary", waits, "7", "done ok {7}"));
    // A boundary that is not `async` does not wait: the opening lives
    // across its supervision.
    done_and_accepted(
        "L3",
        &program("boundary", "v : u32 := 1", "len(q)", "done ok {0}"),
    );
}

/// The loan of an opening is held wherever its borrow is ([L1], [L2]): by
/// the set of a member that was given it, by a view, and by the payload of
/// a loop that it leaves. Each is stuck where the cell is opened again
/// while the holder is used (X4).
#[test]
fn the_loan_of_an_opening_goes_where_its_borrow_goes_l3() {
    let drained = "    ⊤ ▷ x : Δ await next(pool) ▸ done {} │ empty {}
    x.done ▷ x2 : Δ await next(pool) ▸ done {} │ empty {}
    x2.empty ▷ y : Δ await next(others) ▸ done {} │ empty {}
    y.done ▷ y2 : Δ await next(others) ▸ done {} │ empty {}
    y2.empty ▷ ■ ok {}
    y2.done ▷ ⊥
    y.empty ▷ ⊥
    x2.done ▷ ⊥
    x.empty ▷ ⊥";
    // A member is given the opening and keeps it while it waits. Another
    // member, given a way to the cell before the opening was made, opens
    // it in the meantime. The owner is refused where it first waits: the
    // set holds the loan of the opening for as long as it has members.
    let owner = format!(
        "{TASKS}
async control owner()
    ■ {{ ok {{}} }}
    uses io
    ⊤ ▷ common : cell⟨[u32]⟩ := cell([])
    ⊤ ▷ ~others : tasks⟨steady⟩ := tasks⟨steady⟩()
    ⊤ ▷ ~pool : tasks⟨holds⟩ := tasks⟨holds⟩()
    ⊤ ▷ spawn steady(&common, 1) into others
    ⊤ ▷ spawn holds(&~open(common)) into pool
{drained}

//! run owner() with [pulse -> ok; pulse -> ok] => stuck X4 B1
"
    );
    let error = stuck_and_rejected(
        "L3",
        "cannot `await` while `open(common)` is lent and its borrow is still used",
        "X4 B1",
        &owner,
    );
    // The run is stuck in the member, which is checked and accepted: the
    // owner broke the rule.
    assert_eq!(error.control, "owner");
    let report = script::check(&owner);
    assert_eq!(
        report.stuck_in.keys().collect::<Vec<_>>(),
        ["holds"],
        "{:?}",
        report.stuck_in
    );
    // With no other way to the cell given, the member that holds the
    // opening is alone with it. The rule still refuses the wait: an
    // `await` writes the contents of every cell.
    done_and_rejected(
        "L3",
        "cannot `await` while `open(common)` is lent and its borrow is still used",
        &owner
            .replace("    ⊤ ▷ ~others : tasks⟨steady⟩ := tasks⟨steady⟩()\n", "")
            .replace("    ⊤ ▷ spawn steady(&common, 1) into others\n", "")
            .replace(
                "x2.empty ▷ y : Δ await next(others) ▸ done {} │ empty {}\n    y.done ▷ y2 : Δ await next(others) ▸ done {} │ empty {}\n    y2.empty ▷ ■ ok {}\n    y2.done ▷ ⊥\n    y.empty ▷ ⊥",
                "x2.empty ▷ ■ ok {}",
            )
            .replace("[pulse -> ok; pulse -> ok] => stuck X4 B1", "[pulse -> ok] => done ok"),
    );
    // The owner opens the cell itself while the set holds the opening.
    stuck_and_rejected(
        "L3",
        "cannot write `open(common)` while `open(common)` is lent and its borrow is still used",
        "X4 B1",
        &format!(
            "{TASKS}
async control owner()
    ■ {{ ok {{n : usize}} }}
    uses io
    ⊤ ▷ common : cell⟨[u32]⟩ := cell([])
    ⊤ ▷ ~pool : tasks⟨holds⟩ := tasks⟨holds⟩()
    ⊤ ▷ spawn holds(&~open(common)) into pool
    ⊤ ▷ q : &~[u32] := &~open(common)
    ⊤ ▷ n : usize := len(q)
    ⊤ ▷ x : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x.done ▷ x2 : Δ await next(pool) ▸ done {{}} │ empty {{}}
    x2.empty ▷ ■ ok {{n}}
    x2.done ▷ ⊥
    x.empty ▷ ⊥

//! run owner() with [pulse -> ok] => stuck X4 B1
"
        ),
    );
    // A view holds an opening, and the payload of a loop that an opening
    // leaves holds it: the cell is opened again, and the first borrow used.
    let held = |made: &str, used: &str, run: &str| {
        format!(
            "
view struct lent {{slot : &~u32}}

control c()
    ■ {{ ok {{v : u32}} }}
    ⊤ ▷ seed : cell⟨u32⟩ := cell(7)
{made}
    ⊤ ▷ s : &~u32 := &~open(seed)
    ⊤ ▷ s ← 1
    ⊤ ▷ ■ ok {{{used}}}

//! run c() => {run}
"
        )
    };
    let in_a_view = "    ⊤ ▷ w : lent := lent {&~open(seed)}";
    let out_of_a_loop = "    ⊤ ▷ l : ↻ l(i : u32 := 0) {
        ⊢ i ≤ 1
        ⊤ ▷ t : ? i = 1
        t.true ▷ □ out {&~open(seed)}
        t.false ▷ ↑ l(i + 1)
    } ▸ out {r}";
    for (made, used) in [(in_a_view, "w.slot"), (out_of_a_loop, "r")] {
        stuck_and_rejected(
            "L3",
            "cannot write `open(seed)` while `open(seed)` is lent and its borrow is still used",
            "X4 B1",
            &held(made, used, "stuck X4 B1"),
        );
        done_and_accepted("L3", &held(made, "s", "done ok {1}"));
    }
}

/// [L4]: no borrow from an opening leaves the control that made it, by an
/// exclusive borrow of the cell either, where no run is stuck: the rule
/// asks more than these runs need. A borrow of the cell leaves as a borrow
/// of any place does.
#[test]
fn no_borrow_from_an_opening_leaves_its_control_l4() {
    let program = |gives: &str, payload: &str, taken: &str| {
        format!(
            "
view struct lent {{slot : &~u32}}

control gives(common : &~cell⟨u32⟩)
    ■ {{ got {{{payload} ∈ common}} }}
    ⊤ ▷ ■ got {{{gives}}}

control takes()
    ■ {{ ok {{v : u32}} }}
    ⊤ ▷ ~seed : cell⟨u32⟩ := cell(7)
    ⊤ ▷ d : Δ gives(&~seed) ▸ got {{x}}
{taken}

//! run takes() => done ok {{3}}
"
        )
    };
    let through = "    ⊤ ▷ x ← 3\n    ⊤ ▷ ■ ok {x}";
    for (gives, payload, taken) in [
        ("&~open(common)", "x : &~u32", through),
        (
            "lent {&~open(common)}",
            "x : lent",
            "    ⊤ ▷ x.slot ← 3\n    ⊤ ▷ ■ ok {x.slot}",
        ),
    ] {
        let error = done_and_rejected(
            "L4",
            "borrowed payload `x` in exit `got` holds a loan on `open(*common)`",
            &program(gives, payload, taken),
        );
        assert_eq!(error.control, "gives");
    }
    // The cell itself is lent on, and its holder opens it.
    done_and_accepted(
        "L4",
        &program(
            "&~common",
            "x : &~cell⟨u32⟩",
            "    ⊤ ▷ q : &~u32 := &~open(x)\n    ⊤ ▷ q ← 3\n    ⊤ ▷ ■ ok {q}",
        ),
    );
}

/// [S3]: a cell has a sort of its own, which is not the sort of what it
/// holds, and the cells of two types have two sorts. No formula mentions a
/// cell ([C1]), so no verdict of the checker shows the sort: the test asks
/// for it.
#[test]
fn a_cell_has_a_sort_of_its_own_s3() {
    use villanelle_v2::terms::SortTag;
    let program = load(
        "control c(number : &cell⟨u32⟩, flag : &cell⟨bool⟩, plain : u32) ■ { ok {} }\n⊤ ▷ ■ ok {}\n",
    )
    .expect("resolves");
    let sort = |index: usize| SortTag::from_type(&program.controls[0].parameters[index].ty);
    assert_eq!(sort(0), Some(SortTag::Cell("u32".to_string())));
    assert_eq!(sort(1), Some(SortTag::Cell("bool".to_string())));
    assert_eq!(sort(2), Some(SortTag::Int));
}

/// `cell(e)` and `contents(e)` consume their operand, with or without the
/// move mark ([E-Cell]): of a name that is not `copy` a move, which is a
/// write to it, and of a cell a write to its contents ([L3] (c)). Each
/// ends a borrow that is used after it (X4).
#[test]
fn cell_and_contents_move_what_they_are_given_l3() {
    let made = |used: &str, run: &str| {
        format!(
            "
control c()
    ■ {{ ok {{n : usize}} }}
    ⊤ ▷ xs : [u32] := [1, 2]
    ⊤ ▷ r : &[u32] := &xs
    ⊤ ▷ n : usize := len(r)
    ⊤ ▷ common : cell⟨[u32]⟩ := cell(xs)
    ⊤ ▷ ■ ok {{{used}}}

//! run c() => {run}
"
        )
    };
    stuck_and_rejected(
        "L3",
        "cannot write `xs` while `xs` is lent and its borrow is still used",
        "X4 B1",
        &made("len(r)", "stuck X4 B1"),
    );
    done_and_accepted("L3", &made("n", "done ok {2}"));
    let taken = |used: &str, run: &str| {
        format!(
            "
control c()
    ■ {{ ok {{x : u32, y : u32}} }}
    ⊤ ▷ common : cell⟨u32⟩ := cell(4)
    ⊤ ▷ q : &~u32 := &~open(common)
    ⊤ ▷ x : u32 := q
    ⊤ ▷ y : u32 := contents(common)
    ⊤ ▷ ■ ok {{{used}, y}}

//! run c() => {run}
"
        )
    };
    let error = stuck_and_rejected(
        "L3",
        "cannot write `common` while `open(common)` is lent and its borrow is still used",
        "X4 B1",
        &taken("q", "stuck X4 B1"),
    );
    assert!(error.message.contains(EVERY_CELL_IN_IT), "{error}");
    done_and_accepted("L3", &taken("x", "done ok {4, 4}"));
}

/// [L2a]: the contents of a cell are outside a loop where the cell is. An
/// opening of such a cell that a parameter of the loop receives through
/// `↑` is held from the start of the next iteration, where another
/// opening of the cell ends it (X4).
#[test]
fn an_opening_of_a_cell_outside_a_loop_outlives_the_iteration_l2a() {
    let program = |again: &str, run: &str| {
        format!(
            "
control c()
    ■ {{ ok {{v : u32}} }}
    ⊤ ▷ seed : cell⟨u32⟩ := cell(7)
    ⊤ ▷ other : cell⟨u32⟩ := cell(1)
    ⊤ ▷ l : ↻ l(r : &~u32 := &~open(other), i : u32 := 0) {{
        ⊢ i ≤ 1
        ⊤ ▷ s : &~u32 := &~open(seed)
        ⊤ ▷ s ← 3
        ⊤ ▷ v : u32 := r
        ⊤ ▷ t : ? i = 1
        t.true ▷ □ out {{v}}
        t.false ▷ ↑ l({again}, i + 1)
    }} ▸ out {{n}}
    ⊤ ▷ ■ ok {{n}}

//! run c() => {run}
"
        )
    };
    stuck_and_rejected(
        "L3",
        "cannot write `open(seed)` while `open(seed)` is lent and its borrow is still used",
        "X4 B1",
        &program("&~open(seed)", "stuck X4 B1"),
    );
    // The parameter that is passed on keeps the opening it has, of the
    // other cell.
    done_and_accepted("L2a", &program("r", "done ok {1}"));
}

/// [L3] (b) counts an operand of every operation, a built-in one too,
/// which opens no cell: a second `get` on a map of cells while a cell of
/// it is open is refused though the run ends. The rule asks more here. A
/// function is given the map all the same ([W5a]).
#[test]
fn a_built_in_operation_is_given_no_way_to_an_open_cell_l3() {
    let program = |again: &str, exits: &str| {
        format!(
            "
control c()
    ■ {{ ok {{x : u32, n : usize}} │ other {{}} }}
    ⊤ ▷ ~m : u32 ⇀ cell⟨u32⟩ := ∅
    ⊤ ▷ i : Δ insert(&~m, 1, cell(5)) ▸ inserted {{}} │ replaced {{old}}
    i.replaced ▷ ■ other {{}}
    ⊤ ▷ one : u32 := 1
    ⊤ ▷ g : Δ get(&m, &one) ▸ found {{v}} │ missing {{}}
    g.missing ▷ ■ other {{}}
    g.found ▷ q : &~u32 := &~open(v)
{again}
{exits}

//! run c() => done ok {{6, 1}}
"
        )
    };
    done_and_rejected(
        "L3",
        "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(*v)` is lent and its borrow is still used: the operation may open the cell",
        &program(
            "    g.found ▷ h : Δ get(&m, &one) ▸ found {w} │ missing {}",
            "    g.found ∧ h.missing ▷ ■ other {}\n    g.found ∧ h.found ▷ q ← 6\n    g.found ∧ h.found ▷ ■ ok {q, len(m)}",
        ),
    );
    done_and_accepted(
        "L3",
        &program(
            "    g.found ▷ n : usize := len(m)",
            "    g.found ▷ q ← 6\n    g.found ▷ ■ ok {q, n}",
        ),
    );
}

/// What is no write to the contents of a cell ([L3] (b), (c)): an
/// exclusive borrow of another cell that a name owns, which is a write to
/// that cell alone, and a move of a view that holds a shared borrow of a
/// cell, which is a write to the view and to no cell.
#[test]
fn a_write_beside_a_cell_leaves_its_opening_l3() {
    done_and_accepted(
        "L3",
        "
control reset(common : &~cell⟨u32⟩)
    ■ { done {} }
    ⊤ ▷ common ← cell(100)
    ⊤ ▷ ■ done {}

control c()
    ■ { ok {x : u32, y : u32} }
    ⊤ ▷ common : cell⟨u32⟩ := cell(5)
    ⊤ ▷ ~other : cell⟨u32⟩ := cell(6)
    ⊤ ▷ q : &~u32 := &~open(common)
    ⊤ ▷ d : Δ reset(&~other) ▸ done {}
    ⊤ ▷ ■ ok {q, contents(▾other)}

//! run c() => done ok {5, 100}
",
    );
    done_and_accepted(
        "L3",
        "
view struct marked {slot : &cell⟨u32⟩, mark : &~u32}

control c()
    ■ { ok {x : u32} }
    ⊤ ▷ common : cell⟨u32⟩ := cell(5)
    ⊤ ▷ other : cell⟨u32⟩ := cell(6)
    ⊤ ▷ ~n : u32 := 0
    ⊤ ▷ r : &cell⟨u32⟩ := &common
    ⊤ ▷ w : marked := marked {&other, &~n}
    ⊤ ▷ q : &~u32 := &~open(r)
    ⊤ ▷ v : marked := ▾w
    ⊤ ▷ ■ ok {q}

//! run c() => done ok {5}
",
    );
}

/// Section 7.5: two cell types are taken for one unless they differ and
/// neither mentions a type parameter. A generic control is checked once,
/// for every type of its parameter ([U24]), and at `u32` the two cells of
/// these may be one cell (X4): the abstract instance is refused, where
/// the instance at `string`, which has two cell types, is accepted.
#[test]
fn a_cell_of_a_parameter_type_may_be_a_cell_of_any_type_7_5() {
    let verdicts = |source: &str| {
        let report = script::check_surface(source);
        assert!(
            report.failures.is_empty() && report.runs == 1,
            "{:?}\n{source}",
            report.failures
        );
        let (program, templates) = villanelle_v2::load_surface_with_templates(source)
            .unwrap_or_else(|error| panic!("{error}\n{source}"));
        let templates = templates.expect("the program has generic declarations");
        // The program of the abstract instances holds the instances too:
        // the verdict on the generic declarations is that on the controls
        // of a parameter type.
        let abstracted = check::check_each(&templates)
            .unwrap_or_else(|error| panic!("{error}"))
            .into_iter()
            .filter(|(control, _)| control.contains('‹'))
            .find_map(|(_, verdict)| verdict)
            .map_or(Ok(()), Err);
        let instance = check::check(&program).map(|checked| checked.revalidate());
        if instance.is_ok() && abstracted.is_ok() {
            for checked in villanelle_v2::check_with_templates(&program, Some(&templates))
                .unwrap_or_else(|error| panic!("{error}"))
            {
                checked
                    .revalidate()
                    .unwrap_or_else(|error| panic!("the kernel rejected {error}"));
            }
        }
        (
            report.stuck.into_iter().collect::<Vec<_>>(),
            instance,
            abstracted,
        )
    };
    let program = |name: &str, body: &str, call: &str, run: &str| {
        format!(
            "control keep<t>(x: &~t) ■ done\n│ ■ done\n╵\n\n\
             control touch<t>(a: &cell<t>) ■ done\n│ p: &~t := ~open(a)\n│ Δ keep(~p): done\n│ ■ done\n╵\n\n\
             control bump(c: &cell<u32>) ■ done\n│ q: &~u32 := ~open(c)\n│ q ← q +% 1\n│ ■ done\n╵\n\n\
             control {name}<t>(a: &cell<t>, b: &cell<u32>) ■ done\n{body}╵\n\n\
             control caller() ■ ok {{n: u32}}\n│ text: cell<string> := cell(\"a\")\n\
             │ number: cell<u32> := cell(0)\n│ Δ {name}({call}): done\n│ ■ ok {{contents(number)}}\n╵\n\n\
             //! run caller() => {run}\n"
        )
    };
    for (name, wrong, right, words) in [
        // Two openings live together: the cell of the parameter type is
        // opened first,
        (
            "both",
            "│ p: &~t := ~open(a)\n│ q: &~u32 := ~open(b)\n│ q ← 1\n│ Δ keep(~p): done\n│ ■ done\n",
            "│ p: &~t := ~open(a)\n│ Δ keep(~p): done\n│ q: &~u32 := ~open(b)\n│ q ← 1\n│ ■ done\n",
            "cannot write `open(*b)` while `open(*a)` is lent and its borrow is still used",
        ),
        // or second.
        (
            "both",
            "│ q: &~u32 := ~open(b)\n│ p: &~t := ~open(a)\n│ Δ keep(~p): done\n│ q ← 1\n│ ■ done\n",
            "│ q: &~u32 := ~open(b)\n│ q ← 1\n│ p: &~t := ~open(a)\n│ Δ keep(~p): done\n│ ■ done\n",
            "cannot write `open(*a)` while `open(*b)` is lent and its borrow is still used",
        ),
        // A way to a cell is given while another is open ([L3] (b)): a
        // way to the cell of the parameter type,
        (
            "gives",
            "│ q: &~u32 := ~open(b)\n│ Δ touch(a): done\n│ q ← 1\n│ ■ done\n",
            "│ Δ touch(a): done\n│ q: &~u32 := ~open(b)\n│ q ← 1\n│ ■ done\n",
            "cannot give a way to a cell of the type `cell⟨‹gives.t›⟩` while `open(*b)` is lent and its borrow is still used: the operation may open the cell",
        ),
        // or while that cell is open.
        (
            "gives",
            "│ p: &~t := ~open(a)\n│ Δ bump(b): done\n│ Δ keep(~p): done\n│ ■ done\n",
            "│ Δ bump(b): done\n│ p: &~t := ~open(a)\n│ Δ keep(~p): done\n│ ■ done\n",
            "cannot give a way to a cell of the type `cell⟨u32⟩` while `open(*a)` is lent and its borrow is still used: the operation may open the cell",
        ),
    ] {
        // At two types the run ends and the instance is accepted, and the
        // abstract instance is refused.
        let (stuck, instance, abstracted) =
            verdicts(&program(name, wrong, "text, number", "done ok {1}"));
        assert!(stuck.is_empty(), "{stuck:?}");
        assert_eq!(instance.expect("the instance is accepted"), Ok(()));
        let error = abstracted.expect_err("the abstract instance is refused");
        assert_eq!(error.clause, "L3", "{error}");
        assert!(error.message.contains(words), "{error}");
        assert_eq!(error.control, format!("{name}⟨‹{name}.t›⟩"));
        // At one type, given one cell twice, the run is stuck, and the
        // instance is refused as well.
        let (stuck, instance, abstracted) =
            verdicts(&program(name, wrong, "number, number", "stuck X4 B1"));
        assert_eq!(stuck, ["X4 B1"]);
        let error = instance.expect_err("the instance is refused");
        assert_eq!(
            (error.clause, error.control.as_str()),
            ("L3", format!("{name}⟨u32⟩").as_str()),
            "{error}"
        );
        assert!(abstracted.is_err());
        // Where the first borrow is not used after the second is made, or
        // the way is given before the opening, every instance is right.
        for call in ["text, number", "number, number"] {
            let (stuck, instance, abstracted) =
                verdicts(&program(name, right, call, "done ok {1}"));
            assert!(stuck.is_empty(), "{stuck:?}");
            assert_eq!(instance.expect("the instance is accepted"), Ok(()));
            abstracted.expect("every instance is accepted");
        }
    }
    // A type parameter by itself holds no cell: no generic code opens one
    // through it, so the abstract instance of `beside` is accepted. Its
    // instance at a cell type is held to the rules as written, which go by
    // the types of the instance, and is refused though its run ends: the
    // rule asks more there than the check of the generic declaration did.
    let beside = |call: &str| {
        format!(
            "control pass<t>(x: &t) ■ done\n│ ■ done\n╵\n\n\
             control beside<t>(x: &t, c: &cell<u32>) ■ done {{n: u32}}\n\
             │ q: &~u32 := ~open(c)\n│ Δ pass(x): done\n│ ■ done {{q}}\n╵\n\n\
             control caller() ■ ok {{n: u32}}\n│ one: cell<u32> := cell(5)\n│ other: cell<u32> := cell(6)\n\
             │ text := \"a\"\n│ Δ beside({call}, one): done {{n}}\n│ ■ ok {{n}}\n╵\n\n\
             //! run caller() => done ok {{5}}\n"
        )
    };
    let (stuck, instance, abstracted) = verdicts(&beside("text"));
    assert!(stuck.is_empty(), "{stuck:?}");
    assert_eq!(
        instance.expect("the instance at a text is accepted"),
        Ok(())
    );
    abstracted.expect("the declaration is accepted");
    for call in ["other", "one"] {
        let (stuck, instance, abstracted) = verdicts(&beside(call));
        assert!(stuck.is_empty(), "{stuck:?}");
        abstracted.expect("the declaration is accepted");
        let error = instance.expect_err("the instance at a cell type is refused");
        assert_eq!(
            (error.clause, error.control.as_str()),
            ("L3", "beside⟨cell⟨u32⟩⟩"),
            "{error}"
        );
        assert!(
            error
                .message
                .contains("cannot give a way to a cell of the type `cell⟨u32⟩` while `open(*c)`"),
            "{error}"
        );
    }
}

/// The Rails file is accepted whole, with the abstract instances of its
/// generic declarations, and the kernel validates its certificates.
/// Compiled code does not have cells yet.
#[test]
fn the_cells_of_the_rails_file_are_checked_with_its_generic_declarations() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (4, 4));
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
    // The abstract instances are those of the three generic controls.
    let abstracted: Vec<&str> = templates
        .controls
        .iter()
        .filter(|control| control.name.contains('‹'))
        .map(|control| control.name.as_str())
        .collect();
    assert_eq!(
        abstracted,
        [
            "count_in⟨‹count_in.t›⟩",
            "store⟨‹store.t›⟩",
            "trim_to⟨‹trim_to.t›⟩"
        ]
    );
    assert!(codegen::emit_llvm(&program, 64).is_err());
}

/// A named boundary that owns a cell is checked: in a parameter, in its
/// body and in its contingency.
#[test]
fn a_named_boundary_that_owns_a_cell_is_checked() {
    for (parameters, arguments, body, contingency) in [
        (
            "k : cell⟨u32⟩",
            "▾held",
            "⊤ ▷ q : &~u32 := &~open(k)\n⊤ ▷ q ← 2\n",
            "",
        ),
        (
            "",
            "",
            "⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &~u32 := &~open(k)\n⊤ ▷ q ← 2\n",
            "",
        ),
        ("", "", "", "⊤ ▷ k : u32 := contents(cell(1))\n"),
    ] {
        let held = if arguments.is_empty() {
            ""
        } else {
            "⊤ ▷ held : cell⟨u32⟩ := cell(1)\n"
        };
        let source = format!(
            "boundary guarded({parameters}) {{\n{body}⊤ ▷ terminate\n}} contingency(m : string) {{\n\
             {contingency}⊤ ▷ terminate\n}}\n\
             control runs() ■ {{ ok }}\n{held}⊤ ▷ supervise guarded({arguments})\n⊤ ▷ ■ ok\n\
             //! run runs() => done ok\n"
        );
        done_and_accepted("E-Supervise", &source);
    }
    // The cell that a boundary is given is moved into its care: a write
    // to its place, and to its contents ([L3] (c)).
    stuck_and_rejected(
        "L3",
        "cannot write `held` while `open(held)` is lent and its borrow is still used: a write to a place writes the contents of every cell in it",
        "X4 B1",
        "boundary guarded(k : cell⟨u32⟩) {\n⊤ ▷ terminate\n} contingency(m : string) {\n⊤ ▷ terminate\n}\n\
         control runs() ■ { ok {x : u32} }\n⊤ ▷ held : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &~u32 := &~open(held)\n\
         ⊤ ▷ supervise guarded(▾held)\n⊤ ▷ ■ ok {q}\n\
         //! run runs() => stuck X4 B1\n",
    );
}
