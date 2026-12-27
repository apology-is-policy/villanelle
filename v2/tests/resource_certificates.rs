//! The certificate of a policy that a type of resource keeps ([V6] of
//! `docs/v2/facts.md`, for [PL7] of `docs/v2/core.md`) and its text.
//! `policy_resources.rs` validates that of each program it accepts, and
//! refuses each without any of its entries. Here two texts are written by
//! hand and then changed: each change breaks one rule that the kernel holds,
//! or one of the text.

use villanelle_v2::certificate;
use villanelle_v2::kernel::NESTED_BLOCKS;

/// `f` dials, and lends the link to `g` in a loop: where `g` faults, the
/// contingency reads the link and the loop begins again. It sends the link and
/// has it back or not, and asks for it where it is lost, which cannot be. Then
/// `keep` puts it into a store and gives what comes out of one, and `b`
/// is supervised with that. Here `c1` reads, `c2` sends and `c3` asks.
const BY_HAND: &str = r#"villanelle certificates 1
body
history h0 "o" "up"
history h1 "d" "ok"
history h2 "s" "sent"
history h3 "s" "lost"
history h4 "k" "kept"
history h5 "r" "done"
history h6 "c" "done"
term u0 written usize-max
row a0 {1*u0} <= 0
node n2 h1 n0 n1
node n3 h3 n0 n1
node n4 h2 n0 n3
node n5 h3 n1 n0
node n6 h2 n1 n5
flow r0 s0 control bare [s1 s2 s3 s4] "f"
place p1 0
place p2 0
place p3 0
place p4 0
block
 run 1 n1 [] host [] [h0 [new>p1] [p1] takes []] sure
 go 2 n1 [p1>p2]
 loop 3 n1 [] 1 [h1 h6]
 run 8 n1 [] host [x0 c2.0 value [p2]] [h2 [new>p3] [p3] takes [] h3 [] [] takes []] sure
 run 9 n3 [] host [x0 c3.0 shared [p3]] [h5 [] [] takes []] sure
 exit 10 n3 [] 0 []
 run 11 n1 [] s2 [x0 c7.0 value [p3]] [h4 [] [p4] takes []] sure
 supervise 12 n1 [] s3 s4 [x0 - value [p4]] [x0>x0] faults
 exit 13 n1 [] 0 []
block
 boundary 4 n1 [] 2 3 []
 leave 7 n1 []
block
 run 5 n1 [] s1 [x0 c6.0 exclusive [p2]] [h1 [] [] takes []] faults
block
 run 6 n1 [] host [x0 c1.0 exclusive [p2]] [h6 [] [] takes []] sure
 again 6 n1 [] 1
flow r0 s1 control bare [] "g"
place p1 -
slot p1 c6.0
block
 run 20 n1 [] host [x0 c1.0 exclusive [p1]] [h5 [] [] takes []] faults
 exit 21 n1 [] 0 []
flow r0 s2 control bare [] "keep"
place p1 0
slot p1 c7.0
block
 go 30 n1 [p1>store]
 exit 31 n1 [] 0 [store]
flow r0 s3 work bare [] "b"
place p1 0
slot p1 -
block
 run 40 n1 [] host [x0 c8.0 shared [p1]] [h5 [] [] takes []] faults
 end-of-run 41 n1 []
flow r0 s4 contingency bare [] "b contingency"
place p1 0
slot p1 -
block
 end-of-run 50 n1 []
question "f" 9 "PL6"
goal n4
structure n6
end
resource r0 "link"
keeps "p"
state q0 "new"
 line c1.0 steps [q1] q0
state q1 "used"
 line c1.0 steps [q1] q1
 line c3.0 forbidden
stores q0
stores q1
begin s0
 head 1 p0 q0 n1
 head 1 p2 q0 n1
 head 1 p2 q1 n1
begin s2
 exits 0 y0 q0
 exits 0 y0 q1
begin s1 x0 q0
 exits 0 behind q1
 faults q0
begin s1 x0 q1
 exits 0 behind q1
 faults q1
begin s2 x0 q0
 stored
begin s2 x0 q1
 stored
begin s3 x0 q0
 retains x0 q0
begin s3 x0 q1
 retains x0 q1
begin s4 x0 q0
begin s4 x0 q1
end
"#;

/// `f` is given a link, which it lends to a member of its set, whose end is a
/// step of the link. It waits for something else and then for the member. The
/// member leads the link twice, and each time may fault.
const WITH_TASKS: &str = r#"villanelle certificates 1
body
history h0 "t" "ok"
history h1 "n" "ok"
history h2 "n" "empty"
history h3 "a" "got"
history h4 "b" "got"
history h5 "l" "lost"
flow r0 s0 control bare [s1] "f"
place p1 -
place p2 0 lent p1
slot p1 -
block
 spawn 1 n1 [] s1 [x0 c5.0 exclusive [p1]] [[]] [p1>p2]
 await 2 n1 [] [host [] [h0 [] [] takes []] sure] - n1 n1
 await 3 n1 [] [itself [] [h1 [] [] shares [] h2 [] [] takes [p2]] sure] - n1 n1
 exit 4 n1 [] 0 []
flow r0 s1 control bare [] "member"
place p1 -
slot p1 c5.0
block
 await 10 n1 [] [host [x0 c1.0 exclusive [p1]] [h3 [] [] takes []] faults] - n0 n0
 await 11 n1 [] [host [x0 c1.0 exclusive [p1]] [h4 [] [] takes [] - [] [] takes []] sure] h5 n0 n0
 exit 12 n1 [] 0 []
end
resource r0 "link"
keeps "p"
state q0 "home"
 line c1.0 steps [q1] q2
state q1 "out"
 line c1.0 steps [q3 q4] none
state q2 "broken"
 line c5.0 steps [q2] q5
state q3 "back"
 line c5.0 steps [q6] q3
state q4 "lost"
state q5 "failed"
state q6 "done"
begin s0 x0 q0
 exits 0 behind q4
 exits 0 behind q6
 faults q0
 faults q1
 faults q2
 faults q3
 faults q4
 faults q5
 faults q6
 stops q0
 stops q1
 stops q2
 stops q3
 stops q4
 stops q5
 stops q6
begin s1 x0 q0
 exits 0 behind q3
 exits 0 behind q4
 faults q2
 stops q0
 stops q1
 stops q2
 stops q3
 stops q4
end
"#;

#[test]
fn the_texts_written_by_hand_validate() {
    assert_eq!(certificate::validate(BY_HAND), Ok(2));
    assert_eq!(certificate::validate(WITH_TASKS), Ok(1));
}

/// The text with one piece of it changed, which it has once.
#[track_caller]
fn with(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replacen(from, to, 1)
}

/// Each change is refused with an error that says this.
#[track_caller]
fn refused(text: &str, cases: &[(&str, &str, &str)]) {
    assert!(certificate::validate(text).is_ok());
    let mut wrong = Vec::new();
    for (from, to, says) in cases {
        if text.matches(from).count() != 1 {
            wrong.push(format!("{from:?} is not there once"));
            continue;
        }
        match certificate::validate(&text.replacen(from, to, 1)) {
            Ok(_) => wrong.push(format!("{from:?} by {to:?} validates")),
            Err(error) if error.contains(says) => {}
            Err(error) => wrong.push(format!("{from:?} by {to:?}: {error}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The rules of [V6] for [PL7], each broken once. That no entry of a table can
/// be left out is asked in `policy_resources.rs`, of the tables of the search.
#[test]
fn the_kernel_refuses_a_table_that_a_rule_adds_to() {
    refused(
        BY_HAND,
        &[
            // Where the program begins, and what comes from outside.
            (
                "flow r0 s0 control bare [s1 s2 s3 s4]",
                "flow r0 s0 control bare [s2 s3 s4]",
                "`f`: 5: body 1 is not one that is entered so",
            ),
            (
                "begin s0\n",
                "begin s0 x0 q0\n",
                "`f` does not begin for what comes into it",
            ),
            (
                "begin s2\n exits 0 y0 q0\n exits 0 y0 q1\n",
                "",
                "`keep` does not begin for what comes into it",
            ),
            // The states of the stores.
            (
                "stores q1\n",
                "",
                "`keep`:30: the table has not a store in the state `used`",
            ),
            // What a loop goes round with.
            (
                " head 1 p2 q1 n1\n",
                "",
                "`f`:6: the loop has not all its histories for place 2 in the state `used`",
            ),
            (
                " head 1 p2 q0 n1\n",
                " head 1 p2 q0 n2\n",
                "a formula of a loop names what is known within it",
            ),
            (
                " head 1 p2 q0 n1\n",
                " head 1 p2 q0 n3\n",
                "`f`:3: the loop has not all its histories for place 2 in the state `new`",
            ),
            (" head 1 p0 q0 n1\n", "", "for place 0 in the state `new`"),
            (
                " head 1 p0 q0 n1\n",
                " head 1 p0 q1 n1\n",
                "a loop has no place 0",
            ),
            (
                " head 1 p0 q0 n1\n",
                " head 1 p9 q0 n1\n",
                "a loop has no place 9",
            ),
            // The summaries.
            (
                "begin s1 x0 q1\n exits 0 behind q1\n",
                "begin s1 x0 q1\n exits 0 behind q0\n",
                "`g`:21: the table has not an exit with alternative 0 in the state `used`",
            ),
            (
                " faults q1\n",
                "",
                "`g`:20: the table has not a fault in the state `used`",
            ),
            (
                "begin s2 x0 q1\n stored\n",
                "begin s2 x0 q1\n",
                "`keep`:30: the table has not that the body stores what it was given",
            ),
            (
                " retains x0 q1\n",
                "",
                "`b`:40: the table has not what a boundary keeps in the state `used`",
            ),
            (
                "begin s4 x0 q1\n",
                "",
                "`b contingency` does not begin with a resource in its place 0 in the state `used`",
            ),
            (
                "begin s3 x0 q0\n retains x0 q0\n",
                "",
                "`b` does not begin with a resource in its place 0 in the state `new`",
            ),
            // The obligations.
            (
                "begin s0\n",
                "begin s3 x0 q0\nbegin s0\n",
                "body 3 begins twice",
            ),
            (
                " line c1.0 steps [q1] q1\n",
                " line c1.0 forbidden\n",
                "a forbidden operation may begin in the state `used`",
            ),
            (
                " line c1.0 steps [q1] q1\n",
                " line c1.0 steps [bottom] q1\n",
                "an operation may complete as it must not in the state `used`",
            ),
            (
                " line c1.0 steps [q1] q1\n",
                " line c1.0 steps [q1] bottom\n",
                "`g`:20: an operation may complete as it must not in the state `used`",
            ),
            (
                " run 9 n3 [] host [x0 c3.0",
                " run 9 n1 [] host [x0 c3.0",
                "`f`:9: a forbidden operation may begin in the state `used`",
            ),
            (
                "question \"f\" 9 \"PL6\"\ngoal n4\nstructure n6\n",
                "",
                "`f`:9: a forbidden operation may begin in the state `used`",
            ),
            (
                " line c3.0 forbidden\n",
                " line c3.0 forbidden\n line c7.0 steps [q1] none\n",
                "`keep`:30: a control whose end is a step of it stores what it was given",
            ),
            // The steps of a policy.
            (
                " line c1.0 steps [q1] q1\n",
                " line c1.0 steps [] q1\n",
                "alternative 0 leads nowhere",
            ),
            (
                " line c1.0 steps [q1] q1\n",
                " line c1.0 steps [q1] none\n",
                "a fault leads nowhere",
            ),
            (
                " line c1.0 steps [q1] q1\n",
                " line c1.0 steps [q7] q1\n",
                "7, which the policy has not",
            ),
            (
                " line c3.0 forbidden\n",
                " line c3.0 forbidden\n line emit forbidden\n",
                "speaks of more than the resource",
            ),
            (
                " line c3.0 forbidden\n",
                " line c3.0 forbidden\n line c3 forbidden\n",
                "speaks of more than the resource",
            ),
            (
                " line c3.0 forbidden\n",
                " line c3.0 forbidden\n no-exit 0\n",
                "speaks of more than the resource",
            ),
        ],
    );
}

/// The entries: a control that nobody else runs is given its resources in the
/// first state, and so are its stores.
#[test]
fn the_kernel_finds_where_the_program_begins() {
    // Nothing enters `g` now.
    let alone = with(BY_HAND, "[s1 s2 s3 s4]", "[s2 s3 s4]");
    let alone = with(
        &alone,
        " run 5 n1 [] s1 [x0 c6.0 exclusive [p2]] [h1 [] [] takes []] faults\n",
        " run 5 n1 [] host [x0 c1.0 exclusive [p2]] [h1 [] [] takes []] faults\n",
    );
    assert_eq!(certificate::validate(&alone), Ok(2));
    let without = with(
        &alone,
        "begin s1 x0 q0\n exits 0 behind q1\n faults q0\n",
        "",
    );
    let error = certificate::validate(&without).expect_err("`g` is an entry");
    let says = "`g` does not begin with a resource in its place 0";
    assert!(error.ends_with(says), "{error}");
    // It needs no other beginning.
    let one = with(
        &alone,
        "begin s1 x0 q1\n exits 0 behind q1\n faults q1\n",
        "",
    );
    assert_eq!(certificate::validate(&one), Ok(2));

    // `g` and `f` run each other, so both are entries.
    let both = with(
        BY_HAND,
        "flow r0 s1 control bare []",
        "flow r0 s1 control bare [s0]",
    );
    assert_eq!(certificate::validate(&both), Ok(2));
    let without = with(
        &both,
        "begin s1 x0 q0\n exits 0 behind q1\n faults q0\n",
        "",
    );
    let error = certificate::validate(&without).expect_err("`g` is an entry");
    assert!(error.ends_with(says), "{error}");

    // The stores that an entry is given.
    let stores = with(BY_HAND, "s0 control bare", "s0 control stores");
    assert_eq!(certificate::validate(&stores), Ok(2));
    let error = certificate::validate(&with(&stores, "stores q0\n", ""));
    let error = error.expect_err("the stores have the first state");
    let says = "`f` is given stores, and they have not the first state";
    assert!(error.contains(says), "{error}");
}

/// A walk follows what one parameter gives, and no other. A loop could say
/// that something is behind another one.
#[test]
fn the_kernel_follows_one_parameter_at_a_time() {
    let text = with(
        BY_HAND,
        "place p1 -\nslot p1 c6.0\nblock\n",
        "place p1 -\nplace p2 -\nslot p1 c6.0\nslot p2 -\nblock\n loop 19 n1 [] 1 []\n exit 21 n1 [] 0 []\nblock\n",
    );
    let text = with(
        &text,
        "takes []] faults\n exit 21 n1 [] 0 []",
        "takes []] faults\n leave 21 n1 []",
    );
    let head = |state: u8, more: &str| {
        let begins = format!("begin s1 x0 q{state}\n");
        (
            begins.clone(),
            format!("{begins} head 1 p1 q{state} n1\n{more}"),
        )
    };
    let begins = |more: &str| {
        let ((from, to), (from2, to2)) = (head(0, more), head(1, ""));
        with(&with(&text, &from, &to), &from2, &to2)
    };
    assert_eq!(certificate::validate(&begins("")), Ok(2));
    let error = certificate::validate(&begins(" head 1 p2 q0 n1\n")).expect_err("another one");
    let says = "`g`:20: place 2 is of a parameter that is not followed";
    assert!(error.contains(says), "{error}");
}

/// What a stop and the fault of a member find.
#[test]
fn the_kernel_holds_what_tasks_leave() {
    refused(
        WITH_TASKS,
        &[
            (
                " stops q0\n stops q1\n stops q2\n stops q3\n stops q4\nend",
                " stops q0\n stops q2\n stops q3\n stops q4\nend",
                "`member`:10: the table has not a stop in the state `out`",
            ),
            (
                " stops q0\n stops q1\n stops q2\n stops q3\n stops q4\nend",
                " stops q0\n stops q1\n stops q2\n stops q3\nend",
                "`member`:11: the table has not a stop in the state `lost`",
            ),
            (
                " exits 0 behind q3\n",
                "",
                "`member`:12: the table has not an exit with alternative 0 in the state `back`",
            ),
            (
                " faults q2\n stops q0\n",
                " stops q0\n",
                "`member`:10: the table has not a fault in the state `broken`",
            ),
            (
                " exits 0 behind q6\n",
                "",
                "`f`:4: the table has not an exit with alternative 0 in the state `done`",
            ),
            // The step of the member's own end, by a fault and by an exit.
            (
                " faults q5\n",
                "",
                "`f`:2: the table has not a fault in the state `failed`",
            ),
            (
                " stops q5\n",
                "",
                "`f`:2: the table has not a stop in the state `failed`",
            ),
            (
                " stops q6\n",
                "",
                "`f`:2: the table has not a stop in the state `done`",
            ),
            (
                " line c5.0 steps [q6] q3\n",
                " line c5.0 forbidden\n",
                "`f`:1: an operation may complete as it must not in the state `back`",
            ),
            (
                " line c5.0 steps [q2] q5\n",
                " line c5.0 steps [q2] bottom\n",
                "`f`:1: an operation may complete as it must not in the state `broken`",
            ),
            (
                " line c1.0 steps [q1] q2\n",
                " line c1.0 steps [q1] q2\n line c5.0 forbidden\n",
                "`f`:1: a forbidden operation may begin in the state `home`",
            ),
            (
                " line c1.0 steps [q3 q4] none\n",
                " line c1.0 steps [q3 bottom] none\n",
                "`member`:11: an operation may complete as it must not in the state `out`",
            ),
        ],
    );
    // A fault while a member has the link finds it as the member left it.
    let faults = with(
        WITH_TASKS,
        " await 3 n1 [] [itself",
        " fault 3 n1 []\n await 3 n1 [] [itself",
    );
    assert_eq!(certificate::validate(&faults), Ok(1));
    let faults = with(&faults, "sure] - n1 n1\n fault", "sure] - n0 n0\n fault");
    let less = with(&faults, " faults q1\n", "");
    let error = certificate::validate(&less).expect_err("the member is stopped");
    let says = "`f`:3: the table has not a fault in the state `out`";
    assert!(error.contains(says), "{error}");
}

/// A flow that names what is not there is none.
#[test]
fn the_kernel_refuses_a_flow_that_is_none() {
    refused(
        BY_HAND,
        &[
            ("place p4 0\n", "place p4 7\n", "place 4 is in no block"),
            (
                "place p1 -\nslot p1 c6.0",
                "place p1 - in-store\nslot p1 c6.0",
                "place 1 is in a store and behind a parameter",
            ),
            (
                "place p4 0\n",
                "place p4 0 lent p9\n",
                "there is no place 9",
            ),
            (
                "place p4 0\n",
                "place p4 0 lent p0\n",
                "there is no place 0",
            ),
            (
                "place p4 0\n",
                "place p4 - lent p1\n",
                "place 4 stands for no place that is lent",
            ),
            (
                "place p4 0\n",
                "place p4 0 lent p4\n",
                "place 4 stands for no place that is lent",
            ),
            ("slot p1 c6.0", "slot p0 c6.0", "there is no place 0"),
            ("slot p1 c6.0", "slot p2 c6.0", "there is no place 2"),
            (
                "slot p1 c6.0",
                "slot p1 c6.0\nslot p1 -",
                "place 1 is not of one parameter",
            ),
            ("[s1 s2 s3 s4]", "[s1 s2 s3 s4 s8]", "there is no body 8"),
            (
                " go 2 n1 [p1>p2]",
                " go 2 n1 [p1>p5]",
                "there is no place 5",
            ),
            (
                " go 2 n1 [p1>p2]",
                " go 2 n1 [p0>p2]",
                "there is no place 0",
            ),
            (
                " go 30 n1 [p1>store]",
                " go 30 n1 [store>p1]",
                "`keep`: 30: place 1 is of a parameter",
            ),
            (
                " run 6 n1 [] host",
                " run 6 n1 [] itself",
                "an operation that nobody runs is given one",
            ),
            (
                "[x0 c2.0 value [p2]]",
                "[x0 c2.0 value [new]]",
                "an operand that the host makes",
            ),
            (
                " run 5 n1 [] s1 [x0 ",
                " run 5 n1 [] s1 [x1 ",
                "there is no parameter place 1",
            ),
            (
                " run 5 n1 [] s1 ",
                " run 5 n1 [] s3 ",
                "body 3 is not one that is entered so",
            ),
            (
                "[h1 [] [] takes []]",
                "[h7 [] [] takes []]",
                "there is no history atom 7",
            ),
            (
                "[h1 [] [] takes []]",
                "[h1 [] [] takes [p7]]",
                "there is no place 7",
            ),
            (
                "[h4 [] [p4] takes []]",
                "[h4 [] [p5] takes []]",
                "there is no place 5",
            ),
            (
                "[h4 [] [p4] takes []]",
                "[h4 [] [] takes []]",
                "the payload has no place 0",
            ),
            ("[h4 [] [p4] takes []]", "[]", "there is no alternative 0"),
            (
                "s3 s4 [x0 - value [p4]]",
                "s3 s4 [x0 - shared [p4]]",
                "a borrow that crosses into a boundary",
            ),
            (
                "supervise 12 n1 [] s3 s4",
                "supervise 12 n1 [] s4 s3",
                "body 4 is not one that is entered so",
            ),
            (
                "[x0>x0]",
                "[x0>x1]",
                "a boundary retains what it was not given",
            ),
            (
                " end-of-run 41 n1 []",
                " exit 41 n1 [] 0 []",
                "`■` in a body of a named boundary",
            ),
            (
                " exit 13 n1 [] 0 []",
                " exit 13 n1 [] 0 [p7]",
                "there is no place 7",
            ),
            // The blocks.
            (
                " boundary 4 n1 [] 2 3 []",
                " boundary 4 n1 [] 2 2 []",
                "block 2 is entered twice",
            ),
            (
                " boundary 4 n1 [] 2 3 []",
                " boundary 4 n1 [] 2 0 []",
                "block 0 is entered twice",
            ),
            (
                " boundary 4 n1 [] 2 3 []",
                " boundary 4 n1 [] 2 9 []",
                "there is no block 9",
            ),
            (
                " boundary 4 n1 [] 2 3 []",
                " go 4 n1 []",
                "nothing enters block 2",
            ),
            (
                " boundary 4 n1 [] 2 3 []",
                " boundary 4 n1 [] 2 3 [p2>p9]",
                "there is no place 9",
            ),
            (
                " boundary 4 n1 [] 2 3 []",
                " boundary 4 n1 [] 2 3 [p9>p2]",
                "there is no place 9",
            ),
            (
                " again 6 n1 [] 1",
                " again 6 n1 [] 2",
                "no loop around has block 2",
            ),
            (
                " exit 13 n1 [] 0 []",
                " leave 13 n1 []",
                "`□` outside of a loop",
            ),
            // The table.
            (
                "begin s4 x0 q1\n",
                "begin s4 x0 q1\nbegin s9\n",
                "there is no body 9",
            ),
            (
                "begin s4 x0 q1\n",
                "begin s4 x0 q1\nbegin s0 x0 q0\n",
                "`f` has no place 0",
            ),
        ],
    );
    refused(
        WITH_TASKS,
        &[
            (
                "[p1>p2]\n await 2",
                "[]\n await 2",
                "nothing stands for place 1 while it is lent",
            ),
            (
                "place p2 0 lent p1",
                "place p2 0",
                "place 2 does not stand for 1",
            ),
            (
                " exits 0 behind q3\n",
                " exits 0 behind q3\n exits 0 y0 q3\n",
                "`f`:1: the payload 0 has no place 0",
            ),
            (
                " - [] [] takes []] sure] h5",
                "] sure] h5",
                "an operand has no `cancelled`",
            ),
            (
                " sure] h5 n0 n0",
                " sure] h9 n0 n0",
                "there is no history atom 9",
            ),
        ],
    );
    let nested = |depth: usize| {
        let mut blocks = String::new();
        for block in 1..depth {
            blocks.push_str(&format!(" loop 60 n1 [] {block} []\nblock\n"));
        }
        with(
            BY_HAND,
            " end-of-run 50 n1 []\n",
            &format!("{blocks} end-of-run 50 n1 []\n"),
        )
    };
    let depth = NESTED_BLOCKS;
    // A loop has what is held where it begins.
    let error = certificate::validate(&nested(depth)).expect_err("no heads");
    assert!(error.contains("the loop has not all"), "{error}");
    let error = certificate::validate(&nested(depth + 1)).expect_err("too deep");
    assert!(error.contains("more than 256 blocks nest"), "{error}");
}

/// What the reader does not take for a flow or a policy.
#[test]
fn the_reader_refuses_what_is_none() {
    refused(
        BY_HAND,
        &[
            // The lines of a flow.
            (
                "flow r0 s1 control bare",
                "flow r0 s1 robot bare",
                "`robot` is not a word",
            ),
            (
                "flow r0 s1 control bare",
                "flow r0 s1 control full",
                "`stores` or `bare`",
            ),
            (
                "flow r0 s1 control bare",
                "flow r0 s0 control bare",
                "the flow r0 s0 is there twice",
            ),
            (
                "flow r0 s1 control bare",
                "flow s1 control bare",
                "where `r` and a number belong",
            ),
            ("place p3 0\n", "", "the places are not in their order"),
            (
                "place p4 0\n",
                "place p4 0 behind\n",
                "the line goes on after its end",
            ),
            (
                "slot p1 c6.0\nblock\n",
                "block\nslot p1 c6.0\n",
                "`slot` comes after a block",
            ),
            (
                "slot p1 c6.0\nblock\n",
                "slot p1 c6.0\n",
                "`run` is where `block` belongs",
            ),
            (
                " go 2 n1 [p1>p2]",
                " walk 2 n1 [p1>p2]",
                "`walk` is not a step of a flow",
            ),
            (" go 2 n1 [p1>p2]", " go 2 n9 [p1>p2]", "n9"),
            (
                " go 2 n1 [p1>p2]",
                " go 2 n1 [p1>new]",
                "`p1>new` is not a move",
            ),
            (" go 2 n1 [p1>p2]", " go 2 n1 [p1]", "`p1` is not a move"),
            (" go 2 n1 [p1>p2]", " go 2 n1", "the line ends too soon"),
            (
                " go 2 n1 [p1>p2]",
                " go 2 n1 [p1>p2] 1",
                "the line goes on after its end",
            ),
            ("exclusive [p1]", "gladly [p1]", "`gladly` is not a word"),
            (
                "exclusive [p1]",
                "exclusive [q1]",
                "`q1` is not where a resource comes from",
            ),
            (
                "[h4 [] [p4] takes []]",
                "[h4 [] [new] takes []]",
                "`new` is not where a resource goes",
            ),
            (
                "[h4 [] [p4] takes []]",
                "[h4 [] [p4] gives []]",
                "`shares` or `takes`",
            ),
            ("[x0>x0]", "[x0>p0]", "`x0>p0` is not a pair"),
            // The lines of a policy.
            (
                "resource r0 \"link\"\n",
                "",
                "`keeps` is where `resource` belongs",
            ),
            (
                "resource r0",
                "resource r1",
                "the resources are not in their order",
            ),
            ("begin s0\n", "begin s0\nbegin\n", "the line ends too soon"),
            (
                "begin s0\n",
                " stored\nbegin s0\n",
                "`stored` is where `begin` belongs",
            ),
            (
                "begin s0\n",
                "turn roots q0 q1\nbegin s0\n",
                "`turn` is not a line of a policy",
            ),
            (
                "stores q1\n",
                "stores q1\nstores q1\n",
                "this `stores` is there twice",
            ),
            (
                " retains x0 q1\n",
                " retains x0 q1\n retains x0 q1\n",
                "this `retains` is there twice",
            ),
            (
                " exits 0 y0 q1\n",
                " exits 0 y0 q1\n exits 0 y0 q1\n",
                "this `exits` is there twice",
            ),
            (
                "begin s2 x0 q1\n stored\n",
                "begin s2 x0 q1\n stored\n stored\n",
                "this `stored` is there twice",
            ),
            (
                " head 1 p0 q0 n1\n",
                " head 1 p0 q0 n1\n head 1 p0 q0 n1\n",
                "this `head` is there twice",
            ),
            (
                "begin s4 x0 q1\n",
                "begin s4 x0 q1\nbegin s9\n head 1 p1 q0 n1\n",
                "there is no flow of s9",
            ),
            (
                " retains x0 q1\n",
                " retains x0 q1\nkeeps \"r\"\n",
                "the policy has no end",
            ),
        ],
    );
    refused(
        WITH_TASKS,
        &[("[p1>p2]\n", "[p1>p2 p1>p2]\n", "a place is lent twice")],
    );
    let no_end = BY_HAND.trim_end().strip_suffix("end").expect("an end");
    let error = certificate::validate(no_end).expect_err("no end");
    assert!(error.contains("the policy has no end"), "{error}");
}

/// A text can have several programs. The flows of each go with the types of
/// resources that come next, and one that none comes after says nothing.
#[test]
fn a_text_can_have_several_programs() {
    let header = "villanelle certificates 1\n";
    let more = |text: &str| text.strip_prefix(header).expect("the header").to_string();
    let both = format!("{BY_HAND}{}", more(WITH_TASKS));
    assert_eq!(certificate::validate(&both), Ok(3));
    let read = certificate::read(&both).expect("a text");
    let bodies = |program: usize| -> Vec<(usize, usize)> {
        let followed = &read.policies[program].followed;
        assert_eq!(followed.len(), 1);
        let flows = followed[0].flows.iter();
        flows.map(|(body, flow)| (*body, flow.tables)).collect()
    };
    assert_eq!(read.policies.len(), 2);
    assert_eq!(bodies(0), [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0)]);
    assert_eq!(bodies(1), [(0, 1), (1, 1)]);

    let (flows, _) = WITH_TASKS.split_once("resource r0").expect("a resource");
    assert_eq!(certificate::validate(flows), Ok(0));
}
