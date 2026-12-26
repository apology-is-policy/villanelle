//! The certificate of a policy ([V6] of `docs/v2/facts.md`) and its text (the
//! format is in `docs/v2/oracle.md`). `policy_rules.rs` validates that of each
//! program it accepts, and refuses each without any of its entries. Here one
//! text is written by hand and then changed: each change breaks one rule that
//! the kernel holds, or one of the text.

use std::collections::HashMap;
use villanelle_v2::bdd::{self, Bdd, Formula};
use villanelle_v2::kernel::{Kernel, NESTED_BLOCKS, validate_policies};
use villanelle_v2::skeleton::{Act, Skeleton, States, Table};
use villanelle_v2::{certificate, check, load};

/// `f` pings until it comes through, which opens the policy. Then it calls
/// `g`, which marks, and `quiet`, supervises `b`, which marks in both of its
/// bodies, marks itself and exits. Here `c7` is the ping, `c9` the mark, and
/// `c8` an operation that no line speaks of. The two alternatives of the ping
/// exclude each other: that is the question.
const BY_HAND: &str = r#"villanelle certificates 1
body
history h0 "m" "done"
history h1 "p" "ok"
history h2 "p" "late"
history h3 "g" "ok"
history h4 "q" "ok"
term u0 written usize-max
row a0 {1*u0} <= 0
node n2 h1 n0 n1
node n3 h2 n0 n1
node n4 h1 n0 n3
node n5 h2 n1 n0
node n6 h1 n1 n5
node n7 a0 n0 n1
node n8 h0 n2 n1
skeleton s0 control "f"
block
 loop 1 n1 1 [h1 h2]
 run 5 n1 - s1 [h3] faults
 run 6 n1 - s2 [h4] faults
 supervise 7 n1 s3 s4 faults
 boundary 8 n1 2 3
 run 11 n1 c9 - [h0] sure
 exit 12 n1 0
block
 run 2 n1 c7 - [h1 h2] sure
 again 3 n3 1
 leave 4 n2
block
 run 9 n1 c8 - [h0] faults
block
 terminate 10 n1
skeleton s1 control "g"
block
 run 20 n1 c9 - [h0] faults
 exit 21 n6 0
 fault 22 n2
 never 23 n3
skeleton s2 control "quiet"
block
 run 30 n1 c8 - [h0] sure
 exit 31 n1 0
skeleton s3 boundary "b"
block
 run 40 n1 c9 - [h0] faults
 terminate 41 n1
skeleton s4 boundary "b contingency"
block
 run 50 n1 c9 - [h0] faults
 terminate 51 n1
question "f" 3 "PL3"
goal n4
structure n6
end
policy s0 "opens"
state q0 "shut"
 line c7 steps [q1 q0] none
 line c9 forbidden
 no-exit 0
state q1 "open"
silent s2
begin s0 q0
 head 1 q0 n1
begin s1 q1
 exits 0 q1
 faults q1
begin s3 q1
 goes-on q1
 faults q1
begin s4 q1
 goes-on q1
 faults q1
end
"#;

/// The text with one piece of it changed, which it has once.
#[track_caller]
fn with(from: &str, to: &str) -> String {
    assert_eq!(BY_HAND.matches(from).count(), 1, "{from}");
    BY_HAND.replacen(from, to, 1)
}

#[track_caller]
fn refused(cases: &[(&str, &str, &str)]) {
    for (from, to, says) in cases {
        let error = certificate::validate(&with(from, to)).expect_err(from);
        assert!(error.contains(says), "{from:?} by {to:?}: {error}");
    }
}

/// A table that holds more than the rules give is one too: here a beginning
/// that nothing leads to, and a state that no history of the loop has.
#[test]
fn the_text_written_by_hand_validates() {
    assert_eq!(certificate::validate(BY_HAND), Ok(2));
    let read = certificate::read(BY_HAND).expect("a text");
    assert_eq!((read.bodies.len(), read.policies.len()), (1, 1));
    let more = with(
        "begin s3 q1\n",
        "begin s1 q0\n exits 0 q0\n faults q0\nbegin s3 q1\n",
    );
    let error = certificate::validate(&more).expect_err("`g` marks in the state `shut`");
    assert!(error.contains("`g`:20: a forbidden operation"), "{error}");
    let more = with(" line c9 forbidden\n no-exit 0\n", " no-exit 0\n")
        .replace("silent s2\n", "")
        .replace(
            "begin s3 q1\n",
            "begin s2 q1\n exits 0 q1\n faults q1\nbegin s3 q1\n",
        );
    assert_eq!(certificate::validate(&more), Ok(2));
}

/// The rules of [V6], each broken once.
#[test]
fn the_kernel_refuses_a_table_that_a_rule_adds_to() {
    refused(&[
        // The beginnings.
        (
            "begin s0 q0\n",
            "begin s0 q1\n",
            "does not begin in the first state",
        ),
        (
            "begin s0 q0\n head",
            "begin s1 q0\n head",
            "does not begin in the first state",
        ),
        (
            "begin s3 q1\n",
            "begin s1 q1\nbegin s3 q1\n",
            "body 1 begins twice",
        ),
        (
            "begin s1 q1\n",
            "begin s1 q0\n",
            "`f`:5: body 1 is entered and does not begin in the state `open`",
        ),
        ("begin s3 q1\n", "begin s3 q0\n", "`f`:7: body 3 is entered"),
        ("begin s4 q1\n", "begin s4 q0\n", "`f`:7: body 4 is entered"),
        // The loops.
        (
            " head 1 q0 n1\n",
            "",
            "`f`:1: the loop has not all its histories in the state `shut`",
        ),
        (
            " head 1 q0 n1\n",
            " head 1 q0 n0\n",
            "has not all its histories in the state `shut`",
        ),
        (
            " head 1 q0 n1\n",
            " head 1 q0 n2\n",
            "names what is known within it",
        ),
        (
            " head 1 q0 n1\n",
            " head 1 q0 n8\n",
            "names what is known within it",
        ),
        (
            " head 1 q0 n1\n",
            " head 1 q0 n7\n",
            "names what is known within it",
        ),
        (
            " again 3 n3 1\n",
            " again 3 n1 1\n",
            "`f`:3: the loop has not all its histories in the state `open`",
        ),
        // Without the question, that it can go round in the other state.
        (
            "goal n4\nstructure n6\n",
            "goal n0\n",
            "`f`:3: the loop has not all its histories in the state `open`",
        ),
        // The summaries.
        (
            "begin s1 q1\n exits 0 q1\n",
            "begin s1 q1\n",
            "`g`:21: the summary has not an exit with alternative 0 in the state `open`",
        ),
        (
            " exits 0 q1\n faults q1\n",
            " exits 0 q1\n",
            "`g`:20: the summary has not a fault in the state `open`",
        ),
        (
            "begin s3 q1\n goes-on q1\n",
            "begin s3 q1\n",
            "`b`:41: the summary has not an end in the state `open`",
        ),
        (
            "goes-on q1\n faults q1\nbegin s4",
            "goes-on q1\nbegin s4",
            "`b`:40: the summary has not a fault",
        ),
        (
            "begin s4 q1\n goes-on q1\n",
            "begin s4 q1\n",
            "`b contingency`:51: the summary has not an end",
        ),
        // The silent bodies.
        (
            "silent s2\n",
            "",
            "`f`:6: body 2 is entered and does not begin",
        ),
        (
            " run 30 n1 c8 -",
            " run 30 n1 c9 -",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 -",
            " run 30 n1 c8 s1",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 - [h0] sure",
            " await 30 n1 c9 - [h0] sure n0 n0",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 - [h0] sure",
            " await 30 n1 - s1 [h0] sure n0 n0",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 - [h0] sure",
            " supervise 30 n1 s3 s4 sure",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 - [h0] sure",
            " first 30 n1 [- [h1] sure c9 [h0 -] sure] h2 n0 n0",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 - [h0] sure",
            " spawn 30 n1 c9 -",
            "`quiet`:30: the body is not silent",
        ),
        (
            " run 30 n1 c8 - [h0] sure",
            " spawn 30 n1 - s1",
            "`quiet`:30: the body is not silent",
        ),
        (
            "silent s2\n",
            "silent s2\nsilent s9\n",
            "there is no body 9",
        ),
    ]);
}

/// `g` runs under two named boundaries. The work of `b` faults in the state
/// `one`, and its contingency goes on in `two`. Nothing in `quiet` is a step, and it
/// may fault.
const BOUNDARIES: &str = r#"villanelle certificates 1
body
history h0 "c" "done"
history h1 "m" "done"
history h2 "g" "ok"
node n2 h0 n1 n0
skeleton s0 control "f"
block
 run 1 n1 c5 s1 [h2] sure
 exit 2 n1 0
skeleton s1 control "g"
block
 supervise 10 n1 s2 s3 faults
 supervise 11 n1 s4 s5 faults
 exit 12 n1 0
skeleton s2 boundary "b"
block
 run 20 n1 c9 - [h1] faults
 terminate 21 n1
skeleton s3 boundary "b contingency"
block
 run 30 n1 c7 - [h0] sure
 fault 31 n0
 terminate 32 n1
skeleton s4 boundary "quiet"
block
 run 40 n1 c8 - [h0] faults
 terminate 41 n1
skeleton s5 boundary "quiet contingency"
block
 terminate 50 n1
skeleton s6 control "h"
block
 run 60 n1 c9 - [h1] faults
 exit 61 n1 0
end
policy s0 "p"
state q0 "one"
 line c7 steps [q1] none
 line c9 steps [q0] q0
state q1 "two"
silent s4
silent s5
begin s0 q0
begin s1 q0
 exits 0 q0>q1
 exits 0 q0
 faults q0>q1
 faults q0
begin s2 q0
 goes-on q0
 faults q0
begin s3 q0
 goes-on q0>q1
end
"#;

/// What a boundary and a call leave to the body around them ([PL2], [PL4]).
#[test]
fn a_body_ends_as_what_it_enters_does() {
    let changed = |changes: &[(&str, &str)]| {
        let mut text = BOUNDARIES.to_string();
        for (from, to) in changes {
            assert_eq!(text.matches(from).count(), 1, "{from}");
            text = text.replacen(from, to, 1);
        }
        certificate::validate(&text)
    };
    let refused = |changes: &[(&str, &str)], says: &str| {
        let error = changed(changes).expect_err(says);
        assert!(error.contains(says), "{error}");
    };
    assert_eq!(changed(&[]), Ok(1));
    // The end of the contingency.
    refused(
        &[("state q1 \"two\"\n", "state q1 \"two\"\n no-exit 0\n")],
        "`f`:2: the control may exit in the state `two`",
    );
    refused(
        &[(" exits 0 q0>q1\n", "")],
        "`g`:12: the summary has not an exit with alternative 0 in the state `two`",
    );
    // The faults of a silent boundary, of a contingency, and of a call.
    let sure = (
        " supervise 11 n1 s4 s5 faults\n",
        " supervise 11 n1 s4 s5 sure\n",
    );
    let none = (" faults q0>q1\n faults q0\n", "");
    refused(
        &[none],
        "`g`:11: the summary has not a fault in the state `one`",
    );
    assert_eq!(changed(&[none, sure]), Ok(1));
    let faults = (" fault 31 n0\n", " fault 31 n2\n");
    let known = ("begin s3 q0\n", "begin s3 q0\n faults q0>q1\n");
    // The step before leads on where `h0` holds, so nothing faults here.
    assert_eq!(changed(&[none, sure, faults]), Ok(1));
    let faults = (" fault 31 n0\n", " fault 31 n1\n");
    refused(
        &[none, sure, faults],
        "`b contingency`:31: the summary has not a fault in the state `two`",
    );
    refused(
        &[none, sure, faults, known],
        "`g`:10: the summary has not a fault in the state `two`",
    );
    let calls = (
        " supervise 11 n1 s4 s5 faults\n",
        " run 11 n1 - s6 [h1] sure\n",
    );
    let begins = (
        "begin s2 q0\n",
        "begin s6 q0\n exits 0 q0\n faults q0\nbegin s6 q1\n exits 0 q1\n faults q1\nbegin s2 q0\n",
    );
    assert_eq!(changed(&[calls, begins]), Ok(1));
    refused(
        &[none, calls, begins],
        "`g`:11: the summary has not a fault in the state `one`",
    );
    // `f` calls `g` in `one`, and `g` completes in `two`: that line counts.
    refused(
        &[(
            "state q1 \"two\"\n",
            "state q1 \"two\"\n line c5 steps [bottom] none\n",
        )],
        "`f`:1: an operation may complete as it must not in the state `two`",
    );
    // An alternative that the guard excludes is none.
    let again = |guard: &str| {
        let line = format!(" run 2 {guard} c6 - [h0] sure\n exit 3 n1 0\n");
        changed(&[
            (" exit 2 n1 0\n", &line),
            (
                "state q0 \"one\"\n",
                "state q0 \"one\"\n line c6 steps [bottom] none\n",
            ),
            (
                "state q1 \"two\"\n",
                "state q1 \"two\"\n line c6 steps [bottom] none\n",
            ),
        ])
    };
    assert_eq!(again("n2"), Ok(1));
    let error = again("n1").expect_err("the operation can complete");
    assert!(
        error.contains("`f`:2: an operation may complete"),
        "{error}"
    );
}

/// `f` spawns `g`, waits, marks, waits for the first of two operations and
/// supervises an async boundary. `g` waits and marks. A mark shuts the policy.
/// So the member shuts it while `f` waits, and `f` while the member does.
const TASKS: &str = r#"villanelle certificates 1
body
history h0 "w" "ok"
history h1 "w" "cancelled"
history h2 "m" "done"
history h3 "a" "ok"
history h4 "b" "done"
history h5 "o" "cancelled"
skeleton s0 control "f"
block
 spawn 1 n1 c5 s1
 await 2 n1 c7 - [h0 h1] sure n1 n0
 run 3 n1 c9 - [h2] sure
 first 4 n1 [c7 [h3 -] sure - [h4] sure] h5 n1 n0
 supervise-async 5 n1 s2 s3 faults n1 n1
 exit 6 n1 0
skeleton s1 control "g"
block
 await 10 n1 c7 - [h0 h1] sure n0 n0
 run 11 n1 c9 - [h2] sure
 exit 12 n1 0
skeleton s2 boundary "b"
block
 await 20 n1 - - [h0] sure n0 n0
 run 21 n1 c9 - [h2] sure
 terminate 22 n1
skeleton s3 boundary "b contingency"
block
 terminate 30 n1
end
policy s0 "p"
state q0 "open"
 line c9 steps [q1] none
state q1 "shut"
turn spawned q0 q1
turn roots q0 q1
begin s0 q0
begin s1 with-anyone q0
 exits 0 q0>q1
 exits 0 q1
begin s1 with-anyone q1
 exits 0 q1
begin s2 with-spawned q1
 goes-on q1
end
"#;

/// What the rule for tasks asks of a table ([PL5]), each broken once.
#[test]
fn the_kernel_holds_the_turns_of_tasks() {
    let changed = |changes: &[(&str, &str)]| {
        let mut text = TASKS.to_string();
        for (from, to) in changes {
            assert_eq!(text.matches(from).count(), 1, "{from}");
            text = text.replacen(from, to, 1);
        }
        certificate::validate(&text)
    };
    assert_eq!(changed(&[]), Ok(1));
    let shut = "state q1 \"shut\"\n";
    let line = |line: &str| format!("{shut} line {line}\n");
    let (never_ends, never_undo) = (line("c5 steps [bottom] none"), line("c8 forbidden"));
    let cancels = line("c7 steps [q1 bottom] none");
    let of_spawned = "the table has not the turn of a spawned thread from `open` to `shut`";
    let of_roots =
        "the table has not the turn of a thread that is not spawned from `open` to `shut`";
    let cases: &[(&[(&str, &str)], &str)] = &[
        // The turns, and who has them.
        (&[("turn spawned q0 q1\n", "")], of_spawned),
        (&[("turn roots q0 q1\n", "")], of_roots),
        (
            &[("begin s2 with-spawned q1\n", "begin s2 q1\n")],
            "`f`:5: body 2 is entered and does not begin",
        ),
        (
            &[("begin s2 with-spawned q1\n", "begin s2 with-anyone q1\n")],
            "`f`:5: body 2 is entered and does not begin",
        ),
        // A member begins in each state that a turn of another leads to.
        (
            &[("begin s1 with-anyone q1\n exits 0 q1\n", "")],
            "`f`:1: body 1 is entered and does not begin in the state `shut`",
        ),
        // Where its turn began is a part of how a body ends.
        (
            &[(" exits 0 q0>q1\n", "")],
            "`g`:12: the summary has not an exit with alternative 0 in the state `shut`, in a turn from `open`",
        ),
        // The end of a member, and the steps of `await first`.
        (
            &[(shut, &never_ends)],
            "`f`:1: an operation may complete as it must not in the state `shut`",
        ),
        (
            &[("[h3 -]", "[h3 h1]")],
            "`f`:4: an operand has no `cancelled`",
        ),
        (
            &[(shut, &cancels)],
            "`f`:2: an operation may complete as it must not in the state `shut`",
        ),
        (
            &[
                (shut, &cancels),
                (" await 2 n1 c7 -", " await 2 n1 - -"),
                (" await 10 n1 c7 -", " await 10 n1 - -"),
            ],
            "`f`:4: an operation may complete as it must not in the state `shut`",
        ),
        // Others have turns before the member and before `f` go on.
        (
            &[(shut, &never_undo), (" run 3 n1 c9", " run 3 n1 c8")],
            "`f`:3: a forbidden operation may begin in the state `shut`",
        ),
        (
            &[(shut, &never_undo), (" run 11 n1 c9", " run 11 n1 c8")],
            "a forbidden operation may begin in the state `shut`",
        ),
        // The fault of a member of `g` leaves it.
        (
            &[(
                " await 10 n1 c7 - [h0 h1] sure n0 n0",
                " await 10 n1 c7 - [h0 h1] sure n1 n1",
            )],
            "`g`:10: the summary has not a fault in the state",
        ),
        // The text.
        (
            &[("turn roots q0 q1\n", "turn spawned q0 q1\n")],
            "this `turn` is there twice",
        ),
        (
            &[("turn roots q0 q1\n", "turn others q0 q1\n")],
            "`spawned` or `roots` belongs",
        ),
        (
            &[(" goes-on q1\n", " goes-on q1>\n")],
            "`q1>` is not a state in a turn",
        ),
        (
            &[(" spawn 1 n1 c5 s1\n", " spawn 1 n1 c5\n")],
            "the line ends too soon",
        ),
    ];
    for (changes, says) in cases {
        let error = changed(changes).expect_err(says);
        assert!(error.contains(says), "{changes:?}: {error}");
    }
    // A member in which nothing is a step has an end that can be one.
    let silent = [
        (" spawn 1 n1 c5 s1\n", " spawn 1 n1 c5 -\n"),
        (
            "state q0 \"open\"\n",
            "state q0 \"open\"\n line c5 steps [q1] none\n",
        ),
    ];
    assert_eq!(changed(&silent), Ok(1));
    let [spawn, line] = silent;
    let error = changed(&[spawn, line, ("turn spawned q0 q1\n", "")]).expect_err("a turn");
    assert!(error.contains(of_spawned), "{error}");
}

/// A kernel knows only what it has a proof of: an entailment that it refused
/// excludes nothing.
#[test]
fn what_was_refused_excludes_nothing() {
    let read = certificate::read(&with("goal n4\nstructure n6\n", "goal n4\n")).expect("a text");
    let body = &read.bodies[0];
    let question = &body.questions[0];
    let query = body.query(question);
    let mut kernel = Kernel::new();
    let refused = kernel.validate(&query, &question.certificate);
    refused.expect_err("nothing says that the two exclude each other");
    let error = validate_policies(&read.policies[0], &[query], &mut [kernel]);
    let error = error.expect_err("the state goes round");
    assert!(
        error.contains("the loop has not all its histories"),
        "{error}"
    );
}

/// The check that is asked again asks for the policies too.
#[test]
fn a_check_with_a_changed_table_is_refused() {
    let source = "\
extern control mark(n: u8) ■ {done} uses log
control g(n: u8) ■ {ok} uses log
  ⊤ ▷ d : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
control f(n: u8) ■ {ok} uses log
  ⊤ ▷ d : Δ g(n) ▸ ok
  ⊤ ▷ ■ ok
policy once { fresh { mark ▸ done → spent } spent { mark → ⊥ } }
require f satisfies once
";
    let program = load(source).unwrap_or_else(|error| panic!("{error}"));
    let mut checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    checked.revalidate().expect("a valid check");
    checked.policies.proofs[0].table.beginnings.pop();
    let error = checked.revalidate().expect_err("`g` does not begin");
    assert!(error.contains("body 1 is entered"), "{error}");
}

/// A fault that is stated is an end of the body too, unless its histories lie
/// within those that the question excludes. As the text is written they do:
/// the statement is left with both alternatives of the ping, after the mark.
/// They are fewer than the question speaks of, and none of them can happen
/// either.
#[test]
fn a_stated_fault_is_in_the_summary() {
    let sure = with(
        " run 20 n1 c9 - [h0] faults\n",
        " run 20 n1 c9 - [h0] sure\n",
    );
    let no_fault = |text: &str| text.replacen(" exits 0 q1\n faults q1\n", " exits 0 q1\n", 1);
    assert_eq!(certificate::validate(&sure), Ok(2));
    assert_eq!(certificate::validate(&no_fault(&sure)), Ok(2));
    // Here it is left with one of them, which can.
    let stated = sure.replacen(
        " exit 21 n6 0\n fault 22 n2\n",
        " exit 21 n5 0\n fault 22 n1\n",
        1,
    );
    assert_ne!(stated, sure);
    assert_eq!(certificate::validate(&stated), Ok(2));
    let less = no_fault(&stated);
    let error = certificate::validate(&less).expect_err("a fault that is not there");
    let says = "`g`:22: the summary has not a fault in the state `open`";
    assert!(error.contains(says), "{error}");
}

/// The obligations of [PL6].
#[test]
fn the_kernel_refuses_a_step_that_the_policy_forbids() {
    refused(&[
        (
            "state q1 \"open\"\n",
            "state q1 \"open\"\n line c9 forbidden\n",
            "`f`:11: a forbidden operation may begin in the state `open`",
        ),
        (
            "steps [q1 q0] none",
            "steps [q1 bottom] none",
            "`f`:2: an operation may complete as it must not in the state `shut`",
        ),
        (
            "state q1 \"open\"\n",
            "state q1 \"open\"\n no-exit 0\n",
            "`f`:12: the control may exit in the state `open`",
        ),
        (
            "state q1 \"open\"\n",
            "state q1 \"open\"\n line c9 steps [q1] bottom\n",
            "`g`:20: an operation may complete as it must not in the state `open`",
        ),
        // The fault of an operation is one of its ends.
        (
            " line c7 steps [q1 q0] none\n line c9 forbidden\n no-exit 0\nstate q1 \"open\"\n",
            " line c7 steps [q1 q0] none\n line c9 forbidden\n no-exit 0\nstate q1 \"open\"\n line c9 steps [q1] q0\n",
            "`g`:20: the summary has not a fault in the state `shut`",
        ),
    ]);
    // An exit with another alternative is not the one that is forbidden, and
    // a line for another operation says nothing here.
    for line in [
        " no-exit 1\n",
        " line c5 forbidden\n",
        " line emit forbidden\n",
        " line c9.0 forbidden\n",
    ] {
        let text = with("state q1 \"open\"\n", &format!("state q1 \"open\"\n{line}"));
        assert_eq!(certificate::validate(&text), Ok(2), "{line}");
    }
}

/// A skeleton that is none: the kernel ends, and says so.
#[test]
fn the_kernel_refuses_a_skeleton_that_is_none() {
    refused(&[
        (
            "policy s0 ",
            "policy s8 ",
            "does not begin in the first state",
        ),
        (
            "begin s4 q1\n",
            "begin s8 q0\nbegin s4 q1\n",
            "there is no body 8",
        ),
        (
            "begin s4 q1\n",
            "begin s1 q5\nbegin s4 q1\n",
            "the policy has no state 5",
        ),
        (
            " boundary 8 n1 2 3",
            " boundary 8 n1 0 3",
            "`f`:8: block 0 is entered twice",
        ),
        (
            " boundary 8 n1 2 3",
            " boundary 8 n1 2 2",
            "block 2 is entered twice",
        ),
        (
            " boundary 8 n1 2 3",
            " boundary 8 n1 2 7",
            "there is no block 7",
        ),
        (
            " again 3 n3 1\n",
            " again 3 n3 2\n",
            "no loop around has block 2",
        ),
        (
            " run 9 n1 c8 - [h0] faults",
            " leave 9 n1",
            "`□` outside of a loop",
        ),
        (
            " terminate 41 n1",
            " exit 41 n1 0",
            "`■` in a body of a named boundary",
        ),
        (
            " run 5 n1 - s1 [h3]",
            " run 5 n1 - s1 []",
            "alternative 0 has no history atom",
        ),
        (
            " run 5 n1 - s1 [h3]",
            " run 5 n1 - s1 [h5]",
            "alternative 0 has no history atom",
        ),
        (
            "steps [q1 q0] none",
            "steps [q1] none",
            "alternative 1 leads nowhere",
        ),
        (
            " run 2 n1 c7 - [h1 h2] sure",
            " run 2 n1 c7 - [h1 h2] faults",
            "a fault leads nowhere",
        ),
        (
            "steps [q1 q0] none",
            "steps [q1 q6] none",
            "has not all its histories in the state 6, which the policy has not",
        ),
    ]);
    let nested = |depth: usize| {
        let mut out = String::from("villanelle certificates 1\nbody\nskeleton s0 control \"f\"\n");
        for block in 1..depth {
            out.push_str(&format!("block\n boundary 1 n1 {block} {depth}\n"));
        }
        out.push_str(
            "block\n exit 1 n1 0\nend\npolicy s0 \"p\"\nstate q0 \"q\"\nbegin s0 q0\nend\n",
        );
        out
    };
    assert_eq!(certificate::validate(&nested(NESTED_BLOCKS)), Ok(1));
    let error = certificate::validate(&nested(NESTED_BLOCKS + 1)).expect_err("too deep");
    assert!(error.contains("blocks nest"), "{error}");
    // As many blocks as there are, one after another.
    let mut row =
        String::from("villanelle certificates 1\nbody\nskeleton s0 control \"f\"\nblock\n");
    for block in 0..2 * NESTED_BLOCKS {
        row.push_str(&format!(" boundary 1 n1 {} 1\n", block + 1));
    }
    row.push_str(&"block\n".repeat(2 * NESTED_BLOCKS));
    row.push_str("end\npolicy s0 \"p\"\nstate q0 \"q\"\nbegin s0 q0\nend\n");
    assert_eq!(certificate::validate(&row), Ok(1));
}

/// What is no text of a policy.
#[test]
fn the_reader_refuses_what_is_no_policy() {
    refused(&[
        (
            " line c7 steps [q1 q0] none\n",
            " line c7 steps [q1 q0]\n",
            "the line ends too soon",
        ),
        (
            " line c7 steps [q1 q0] none\n",
            " line c7 goes [q1 q0] none\n",
            "`forbidden` or `steps` belongs",
        ),
        (
            " line c7 steps [q1 q0] none\n",
            " line p7 forbidden\n",
            "is not an operation of a policy",
        ),
        (
            " line c7 steps [q1 q0] none\n",
            " line c7. forbidden\n",
            "is not an operation of a policy",
        ),
        (
            " line c9 forbidden\n",
            " line c7 forbidden\n",
            "this `line` is there twice",
        ),
        (
            " no-exit 0\n",
            " no-exit 0\n no-exit 0\n",
            "this `no-exit` is there twice",
        ),
        ("state q0 \"shut\"\n", "", "`line` is where `state` belongs"),
        (
            "state q1 \"open\"\n",
            "state q2 \"open\"\n",
            "the states are not in their order",
        ),
        (
            "silent s2\n",
            "silent s2\nsilent s2\n",
            "this `silent` is there twice",
        ),
        (
            " head 1 q0 n1\n",
            " head 1 q0 n1\n head 1 q0 n1\n",
            "this `head` is there twice",
        ),
        (
            " head 1 q0 n1\n",
            " head 1 q0 n9\n",
            "the node n9 is named before it is there",
        ),
        (
            " exits 0 q1\n",
            " exits 0 q1\n exits 0 q1\n",
            "this `exits` is there twice",
        ),
        (
            "begin s0 q0\n head 1 q0 n1\n",
            " head 1 q0 n1\n",
            "`head` is where `begin` belongs",
        ),
        ("begin s0 q0\n", "begin s9 q0\n", "there is no skeleton s9"),
        (
            "silent s2\n",
            "quiet s2\n",
            "`quiet` is not a line of a policy",
        ),
        (
            "skeleton s1 control \"g\"",
            "skeleton s0 control \"g\"",
            "the skeleton s0 is there twice",
        ),
        (
            "skeleton s1 control \"g\"",
            "skeleton s1 trait \"g\"",
            "`boundary` or `control` belongs",
        ),
        (
            "skeleton s1 control \"g\"\nblock\n",
            "skeleton s1 control \"g\"\n",
            "`run` is where `block` belongs",
        ),
        (
            " leave 4 n2\n",
            " leave 4 n2 n3\n",
            "the line goes on after its end",
        ),
        (
            " leave 4 n2\n",
            " leave 4 n9\n",
            "the node n9 is named before it is there",
        ),
        (
            " leave 4 n2\n",
            " left 4 n2\n",
            "`left` is not a step of a skeleton",
        ),
        (
            "structure n6\n",
            "structure n6\nskeleton s6 control \"h\"\n",
            "comes before the lines after it",
        ),
        (
            "end\npolicy",
            "end\nbody\nend\npolicies",
            "a body begins with `body`",
        ),
    ]);
    let cut = BY_HAND.strip_suffix("end\n").expect("an end");
    let error = certificate::validate(cut).expect_err("no end");
    assert!(error.contains("the policy has no end"), "{error}");
}

/// A text can have several programs, and the skeletons of each have numbers
/// of their own.
#[test]
fn a_text_can_have_several_programs() {
    let (header, program) = BY_HAND.split_once('\n').expect("a header");
    let quiet = "body\nend\n";
    let text = format!("{header}\n{program}{quiet}{program}");
    assert_eq!(certificate::validate(&text), Ok(4));
    let read = certificate::read(&text).expect("a text");
    assert_eq!((read.bodies.len(), read.policies.len()), (3, 2));
    let tables = |program: usize| {
        let skeletons = read.policies[program].skeletons.values();
        skeletons.map(|one| one.tables).collect::<Vec<_>>()
    };
    assert_eq!((tables(0), tables(1)), (vec![0; 5], vec![2; 5]));
}

/// Copies a formula of `from` into `into`, where formulas over the same
/// variables are equivalent exactly when they are one node.
fn copy(into: &mut Bdd, from: &Bdd, formula: Formula) -> Formula {
    fn go(
        into: &mut Bdd,
        seen: &mut HashMap<Formula, Formula>,
        from: &Bdd,
        formula: Formula,
    ) -> Formula {
        if formula == bdd::FALSE || formula == bdd::TRUE {
            return formula;
        }
        if let Some(copied) = seen.get(&formula) {
            return *copied;
        }
        let node = from.node(formula);
        let low = go(into, seen, from, node.low);
        let high = go(into, seen, from, node.high);
        let test = into.variable(node.var);
        let when = into.and(test, high);
        let unless = into.minus(low, test);
        let copied = into.or(when, unless);
        seen.insert(formula, copied);
        copied
    }
    go(into, &mut HashMap::new(), from, formula)
}

/// The text of a program that has every step and every entry but those of
/// the tasks: what is read is what the check found.
#[test]
fn the_text_reads_back_what_was_found() {
    let source = "\
extern control mark(n: u8) ■ {done │ not} faults uses log
extern control ping(n: u8) ■ {ok │ late} uses net
extern control say(n: u8) ■ {done} faults uses log
contingent extern control undo(n: u8) ■ {done} uses log
boundary b(n: u8) {
  ⊤ ▷ d : Δ mark(n) ▸ done │ not
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ d : Δ undo(1) ▸ done
  ⊤ ▷ terminate
}
boundary c(n: u8) {
  ⊤ ▷ d : Δ say(n) ▸ done
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
control quiet(n: u8) ■ {ok} faults uses log
  ⊤ ▷ d : Δ say(n) ▸ done
  ⊤ ▷ ■ ok
control g(n: u8) ■ {ok │ no} faults uses log
  ⊤ ▷ d : Δ mark(n) ▸ done │ not
  d.not ▷ ■ no
  d.done ▷ ■ ok
control f(n: u8) ■ {ok │ no} faults uses log, net
  ⊤ ▷ l : ↻ open(i: u8 := n) {
    ⊤ ▷ p : Δ ping(n) ▸ ok │ late
    p.late ▷ ↑ open(i)
    p.ok ▷ □ out
  } ▸ out
  ⊤ ▷ e : Δ g(n) ▸ ok │ no
  e.no ▷ ■ no
  e.ok ▷ q : Δ quiet(n) ▸ ok
  e.ok ▷ supervise b(n)
  e.ok ▷ supervise c(n)
  e.ok ▷ ■ ok
policy opens { shut { ping ▸ ok → open │ late → shut mark → ⊥ ■ ok → ⊥ } open {} }
require f satisfies opens
";
    let program = load(source).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("a text");
    assert_eq!(certificate::validate(&text), Ok(checked.count()));
    let read = certificate::read(&text).expect("a text");
    let [policed] = &read.policies[..] else {
        panic!("one program");
    };
    let found = &checked.policies;
    let numbers: Vec<_> = found.skeletons.keys().collect();
    assert_eq!(policed.skeletons.keys().collect::<Vec<_>>(), numbers);
    // Every formula of the two, body by body, in one diagram.
    let mut diagram = Bdd::new();
    let mut same = |ours: (&Skeleton, Formula), theirs: (&Skeleton, Formula)| {
        let ours = copy(&mut diagram, &checked.bodies[ours.0.tables].bdd, ours.1);
        let theirs = copy(
            &mut diagram,
            &read.bodies[theirs.0.tables].diagram,
            theirs.1,
        );
        assert_eq!(ours, theirs);
    };
    let mut kinds = [false; 9];
    for (ours, theirs) in found.skeletons.values().zip(policed.skeletons.values()) {
        assert_eq!(
            (&ours.name, ours.is_boundary),
            (&theirs.name, theirs.is_boundary)
        );
        assert_eq!(ours.blocks.len(), theirs.blocks.len());
        for (one, other) in ours.blocks.iter().zip(&theirs.blocks) {
            assert_eq!(one.len(), other.len());
            for (one, other) in one.iter().zip(other) {
                assert_eq!((one.line, &one.act), (other.line, &other.act));
                same((ours, one.guard), (theirs, other.guard));
                let kind = match one.act {
                    Act::Run { .. } => 0,
                    Act::Supervise { .. } => 1,
                    Act::Loop { .. } => 2,
                    Act::Again(_) => 3,
                    Act::Leave => 4,
                    Act::Exit(_) => 5,
                    Act::End => 6,
                    _ => 7,
                };
                kinds[kind] = true;
            }
        }
    }
    assert_eq!(
        kinds,
        [true, true, true, true, true, true, true, false, false]
    );
    let ([one], [other]) = (&found.proofs[..], &policed.proofs[..]) else {
        panic!("one policy");
    };
    assert_eq!((&one.machine, one.root), (&other.machine, other.root));
    let (one, other) = (&one.table, &other.table);
    assert_eq!(one.silent, other.silent);
    assert_eq!(one.silent.len(), 3);
    assert_eq!(one.beginnings.len(), other.beginnings.len());
    let mut heads = 0;
    for (one, other) in one.beginnings.iter().zip(&other.beginnings) {
        assert_eq!((one.body, one.state), (other.body, other.state));
        assert_eq!(one.summary, other.summary);
        assert_eq!(
            one.heads.keys().collect::<Vec<_>>(),
            other.heads.keys().collect::<Vec<_>>()
        );
        let (ours, theirs) = (&found.skeletons[&one.body], &policed.skeletons[&other.body]);
        for (one, other) in one.heads.values().zip(other.heads.values()) {
            let keys = |states: &States| states.keys().copied().collect::<Vec<_>>();
            assert_eq!(keys(one), keys(other));
            for (one, other) in one.values().zip(other.values()) {
                same((ours, *one), (theirs, *other));
                heads += 1;
            }
        }
    }
    assert_eq!(heads, 1);
}

/// The same for the steps of the tasks: what is said of the sets is over the
/// nodes of the text, and is the same formula there.
#[test]
fn the_text_reads_back_the_tasks_that_were_found() {
    let source = "\
extern control mark(n: u8) ■ {done} uses log
extern async control tick(n: u8) ■ {ok │ cancelled} uses net
async control job() ■ {ok} faults uses log, net
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  t.cancelled ▷ fault \"m\"
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ ■ ok
async control other() ■ {ok} uses net
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
async boundary b() {
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ m : Δ mark(1) ▸ done
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
async control f() ■ {ok} faults uses log, net
  ⊤ ▷ ~others : tasks⟨other⟩ := tasks⟨other⟩()
  ⊤ ▷ c : Δ await tick(1) ▸ ok │ cancelled
  c.ok ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
  c.ok ▷ spawn job() into jobs
  ⊤ ▷ spawn other() into others
  ⊤ ▷ d : Δ await first { a : tick(1) ▸ ok } ▸ cancelled
  ⊤ ▷ supervise b()
  c.ok ▷ l : ↻ go() {
    ⊤ ▷ e : Δ await next(jobs) ▸ ok │ empty
    e.ok ▷ ↑ go()
    ⊤ ▷ □ out
  } ▸ out
  ⊤ ▷ k : ↻ on() {
    ⊤ ▷ o : Δ await next(others) ▸ ok │ empty
    o.ok ▷ ↑ on()
    ⊤ ▷ □ out
  } ▸ out
  ⊤ ▷ ■ ok
policy marks { none { mark ▸ done → some } some {} }
require f satisfies marks
";
    let program = load(source).unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("a text");
    assert_eq!(certificate::validate(&text), Ok(checked.count()));
    let read = certificate::read(&text).expect("a text");
    let (found, policed) = (&checked.policies, &read.policies[0]);
    let mut diagram = Bdd::new();
    let mut differ = 0;
    for (ours, theirs) in found.skeletons.values().zip(policed.skeletons.values()) {
        let steps = ours
            .blocks
            .iter()
            .flatten()
            .zip(theirs.blocks.iter().flatten());
        for (one, other) in steps {
            let around = |act: &Act| match act {
                Act::Await { around, .. } | Act::First { around, .. } => Some(*around),
                Act::Supervise { around, .. } => *around,
                _ => None,
            };
            let (Some(one), Some(other)) = (around(&one.act), around(&other.act)) else {
                assert_eq!(one.act, other.act);
                continue;
            };
            let mut copied = |ours_, theirs_| {
                let from = &checked.bodies[ours.tables].bdd;
                let to = &read.bodies[theirs.tables].diagram;
                (
                    copy(&mut diagram, from, ours_),
                    copy(&mut diagram, to, theirs_),
                )
            };
            let sets = copied(one.sets, other.sets);
            let faults = copied(one.faults, other.faults);
            assert_eq!((sets.0, faults.0), (sets.1, faults.1));
            differ += u64::from(sets.0 != faults.0 && faults.0 != bdd::FALSE);
        }
    }
    // The set `jobs` is there on some histories alone, and `others` on all.
    assert!(differ >= 2, "{differ}");
    let (one, other) = (&found.proofs[0].table, &policed.proofs[0].table);
    assert_eq!((&one.turns, &one.silent), (&other.turns, &other.silent));
    assert!(!one.turns.spawned.is_empty() && !one.turns.roots.is_empty());
    let begins = |table: &Table| -> Vec<_> {
        let all = table.beginnings.iter();
        all.map(|one| (one.body, one.others, one.state, one.summary.clone()))
            .collect()
    };
    assert_eq!(begins(one), begins(other));
}
