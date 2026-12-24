//! How far a number can be from what it was, where several conditions may
//! each change it (finding RC64). The checker says it of the number once,
//! so a program takes no more for each further condition than for the
//! first. It took twice as much, and twelve were past its limit ([J6]).

use villanelle_v2::{check, counts, script, surface, typed::Program};

/// The nodes of diagrams that the checker may make for a program here. One
/// question may take ten times as many steps.
const NODES: u64 = 200_000;

fn program(source: &str) -> Program {
    surface::elaborate_with_warnings(source)
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
        .resolve()
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
}

fn within_bound(source: &str) -> Result<check::CheckedProgram, check::Error> {
    let before = counts::now();
    let result = check::check(&program(source));
    let made = counts::now().since(&before).nodes;
    assert!(made <= NODES, "{source}\n{made} nodes");
    result
}

/// The program runs as its directives say, and the checker accepts it with
/// a bound of some number, which the kernel has validated.
fn done_and_accepted(source: &str) {
    let report = script::check_surface(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "{source}\n{:?}",
        report.failures
    );
    assert_eq!(report.compared, report.runs);
    let checked = within_bound(source).unwrap_or_else(|error| panic!("{source}\n{error}"));
    checked.revalidate().unwrap();
    let is_bound = |proved: &check::Proved| proved.clause == "I1";
    assert!(
        checked.certificates.iter().any(is_bound),
        "{source}\nno number has a bound"
    );
}

/// A run of the program gets stuck, and the checker refuses it for that and
/// not at its limit.
fn stuck_and_rejected(source: &str, clause: &str) {
    let report = script::check_surface(source);
    assert!(
        report.failures.is_empty() && report.stuck.len() == 1,
        "{source}\n{:?} {:?}",
        report.stuck,
        report.failures
    );
    match within_bound(source) {
        Ok(_) => panic!("{source}\nis accepted"),
        Err(error) => {
            assert_eq!(error.clause, clause, "{source}\n{error}");
            assert!(error.counterexample.is_some(), "{source}\n{error}");
        }
    }
}

/// `n` conditions, and under the `i`-th of them the line `line(i)`, between
/// `first` and `last`. The run makes each condition true.
fn chain(n: usize, first: &str, line: impl Fn(usize) -> String, last: &str, end: &str) -> String {
    let flags: Vec<String> = (1..=n).map(|i| format!("b{i}: bool")).collect();
    let body: String = (1..=n).map(|i| format!("│ {}\n", line(i))).collect();
    format!(
        "pub control tally(a: usize, {flags}) ■ sum {{value: u8}} │ large
{first}{body}{last}╵

//! run tally(7{given}) => {end}
",
        flags = flags.join(", "),
        given = ", true".repeat(n),
    )
}

#[test]
fn conditional_additions_to_a_count_are_bounded_rc64() {
    let from = |start: usize, end: &str| {
        let first = format!("│ ~x: u8 := {start}\n");
        chain(
            24,
            &first,
            |i| format!("? b{i} → x ← x + 1"),
            "│ ■ sum {x}\n",
            end,
        )
    };
    done_and_accepted(&from(0, "done sum {24}"));
    done_and_accepted(&from(231, "done sum {255}"));
    stuck_and_rejected(&from(232, "stuck X7 E-Arith"), "P5");
}

/// The search asks the bound of a number with the range of its type, before a
/// model has to fail it.
#[test]
fn a_bound_is_asked_with_the_range_of_its_number_rc64() {
    let line = |i: usize| format!("? b{i} → x ← x + 1");
    let source = chain(
        24,
        "│ ~x: u8 := 0\n",
        line,
        "│ ■ sum {x}\n",
        "done sum {24}",
    );
    let before = counts::now();
    within_bound(&source).unwrap_or_else(|error| panic!("{source}\n{error}"));
    let checks = counts::now().since(&before).theory_checks;
    assert!(checks <= 200, "{checks} theory checks");
}

#[test]
fn conditional_subtractions_from_a_count_are_bounded_rc64() {
    let from = |start: usize, end: &str| {
        let first = format!("│ ~x: u8 := {start}\n");
        chain(
            24,
            &first,
            |i| format!("? b{i} → x ← x - 1"),
            "│ ■ sum {x}\n",
            end,
        )
    };
    done_and_accepted(&from(24, "done sum {0}"));
    stuck_and_rejected(&from(23, "stuck X7 E-Arith"), "P5");
}

/// Two counts have the combinations of both. Their sum is as far from its
/// start as the two together.
#[test]
fn the_sum_of_two_counts_is_bounded_rc64() {
    let from = |start: usize, end: &str| {
        let first = format!("│ ~x: u8 := {start}\n│ ~y: u8 := 0\n");
        let line = |i: usize| {
            format!(
                "? b{i} → {0} ← {0} + 1",
                if i.is_multiple_of(2) { "x" } else { "y" }
            )
        };
        chain(20, &first, line, "│ ■ sum {x + y}\n", end)
    };
    done_and_accepted(&from(235, "done sum {255}"));
    stuck_and_rejected(&from(236, "stuck X7 E-Arith"), "P5");
}

/// The start need not be a constant: the count is bounded by the number
/// that it began as.
#[test]
fn a_count_is_bounded_by_the_input_it_began_as_rc64() {
    let from = |most: usize, given: &str, end: &str| {
        let first = format!("│ ? a > {most} → ■ large\n│ ~x: u8 := u8(a)\n");
        let line = |i: usize| format!("? b{i} → x ← x + 1");
        chain(24, &first, line, "│ ■ sum {x}\n", end).replace("tally(7", &format!("tally({given}"))
    };
    done_and_accepted(&from(231, "231", "done sum {255}"));
    stuck_and_rejected(&from(232, "232", "stuck X7 E-Arith"), "P5");

    // The greatest `usize` is no constant either.
    let far = |less: usize| {
        let first = format!("│ ? a > usize.max - {less} → ■ large\n│ ~x := a\n");
        chain(
            24,
            &first,
            |i| format!("? b{i} → x ← x + 1"),
            "│ ■ sum {u8(x mod 200)}\n",
            "done sum {31}",
        )
    };
    done_and_accepted(&far(24));
    let error = within_bound(&far(23)).expect_err("a sum past the greatest number");
    assert_eq!(error.clause, "P5", "{error}");
    assert!(error.counterexample.is_some(), "{error}");
}

/// Every range of a `usize` speaks of the greatest one, which brings no two
/// counts nearer to each other.
#[test]
fn a_chain_of_usize_counts_is_refused_step_by_step_rc64() {
    let from = |start: usize, end: &str| {
        let first = format!("│ ~x: usize := {start}\n");
        let line = |i: usize| format!("? b{i} → x ← x - 1");
        chain(20, &first, line, "│ ■ sum {u8(x)}\n", end)
    };
    done_and_accepted(&from(20, "done sum {0}"));
    stuck_and_rejected(&from(19, "stuck X7 E-Arith"), "P5");
}

/// The greatest `usize` is no constant: a number that may be one can be past
/// every `u32`. Where a bound says otherwise the program would be accepted.
#[test]
fn a_usize_may_be_greater_than_a_constant_rc64() {
    let source = |most: &str| {
        format!(
            "pub control narrow(a: usize, left: bool) ■ number {{value: u32}} │ large
│ ? a > {most} → ■ large
│ ~x := u64(a)
│ ? left → x ← 5
│ ■ number {{u32(x)}}
╵

//! run narrow(4294967295, false) => done number {{4294967295}}
"
        )
    };
    let limited = source("4294967295");
    let report = script::check_surface(&limited);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    within_bound(&limited).unwrap_or_else(|error| panic!("{limited}\n{error}"));
    let run = "narrow(4294967295, false) => done number {4294967295}";
    let past = "narrow(4294967296, false) => stuck X7 E-Convert";
    stuck_and_rejected(&source("usize.max - 1").replace(run, past), "P5");
}

/// A name has its value on the histories that reach it, and what follows
/// from the value follows on those alone.
#[test]
fn a_bound_rests_on_names_where_they_are_current_rc64() {
    let source = |last: usize| {
        format!(
            "pub control pick(a: u8, there: bool, left: bool) ■ number {{value: u8}} │ none
│ ? a > {last} → ■ none
│ ? there →
│ ┆ x := a + 1
│ ┆ y := ? left → x │ 0
│ ┆ ■ number {{y + 5}}
│ ■ none
╵

//! run pick({last}, true, true) => {end}
",
            end = if last < 250 {
                "done number {255}"
            } else {
                "stuck X7 E-Arith"
            },
        )
    };
    done_and_accepted(&source(249));
    stuck_and_rejected(&source(250), "P5");
}

/// A field has the bounds of what was written to it, and the length of a
/// vector those of what was added.
#[test]
fn a_field_and_a_length_are_bounded_rc64() {
    let field = |start: usize, end: &str| {
        let first = format!("│ ~s := seen {{{start}, a}}\n");
        let line = |i: usize| format!("? b{i} → s.x ← s.x + 1");
        let source = chain(20, &first, line, "│ ■ sum {s.x}\n", end);
        format!("struct seen {{x: u8, y: usize}}\n\n{source}")
    };
    done_and_accepted(&field(235, "done sum {255}"));
    stuck_and_rejected(&field(236, "stuck X7 E-Arith"), "P5");

    let length = |most: usize, end: &str| {
        let line = |i: usize| format!("? b{i} → v.push({i})");
        let last = format!("│ x: u8 := {most} - u8(len(v))\n│ ■ sum {{x}}\n");
        chain(16, "│ ~v: [u8] := []\n", line, &last, end)
    };
    done_and_accepted(&length(16, "done sum {0}"));
    stuck_and_rejected(&length(15, "stuck X7 E-Arith"), "P5");
}

/// Each operation says by how much it changes the length.
#[test]
fn a_length_is_bounded_under_each_operation_rc64() {
    let append = |most: usize, end: &str| {
        let line = |i: usize| format!("? b{i} → v.append([1, 2])");
        let last = format!("│ x: u8 := {most} - u8(len(v))\n│ ■ sum {{x}}\n");
        chain(16, "│ ~v: [u8] := []\n", line, &last, end)
    };
    done_and_accepted(&append(32, "done sum {0}"));
    stuck_and_rejected(&append(31, "stuck X7 E-Arith"), "P5");

    // Sixteen elements are there, and each condition takes one of them away.
    let pop = |least: usize, end: &str| {
        let elements = ["1"; 16].join(", ");
        let first = format!("│ ~v: [u8] := [{elements}]\n");
        let line = |i: usize| format!("? b{i} →\n│ ┆ Δ v.pop(): item {{x{i}}} │ empty → ■ large");
        let last = format!("│ x: u8 := u8(len(v)) - {least}\n│ ■ sum {{x}}\n");
        chain(14, &first, line, &last, end)
    };
    done_and_accepted(&pop(2, "done sum {0}"));
    stuck_and_rejected(&pop(3, "stuck X7 E-Arith"), "P5");
}

/// A conditional value lies between its two branches.
#[test]
fn a_sum_of_conditional_values_is_bounded_rc64() {
    let from = |start: usize, end: &str| {
        let first = format!("│ ~x: u8 := {start}\n");
        let line = |i: usize| format!("x ← x + (? b{i} → 3 │ 1)");
        chain(16, &first, line, "│ ■ sum {x - 16}\n", end)
    };
    done_and_accepted(&from(207, "done sum {239}"));
    stuck_and_rejected(&from(208, "stuck X7 E-Arith"), "P5");
}

/// Where the values are no one sum but for a constant, each is bounded by
/// its type.
#[test]
fn a_choice_between_two_inputs_is_bounded_by_their_types_rc64() {
    let source = |ty: &str| {
        format!(
            "pub control sum(a: {ty}, b: {ty}, c: {ty}, left: bool, right: bool) ■ sum {{value: u16}}
│ ~x := u16(a)
│ ? left → x ← u16(b)
│ ~y := u16(b)
│ ? right → y ← u16(c)
│ ■ sum {{x + y}}
╵

//! run sum(255, 254, 253, true, false) => done sum {{508}}
"
        )
    };
    done_and_accepted(&source("u8"));
    let error = within_bound(&source("u16")).expect_err("a sum past the greatest number");
    assert_eq!(error.clause, "P5", "{error}");
    assert!(error.counterexample.is_some(), "{error}");
}
