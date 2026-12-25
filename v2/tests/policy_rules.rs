//! The checker's rules for policies ([PL1] to [PL4] and [PL6] of
//! `docs/v2/core.md`, section 7.9). Every program runs in the oracle too: one
//! that is refused has a run that its policy stops, unless the test says that
//! the refusal is one of a policy that holds ("What is lost").

use std::collections::BTreeSet;
use villanelle_v2::bdd;
use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::kernel::{Kernel, Query, validate_policy};
use villanelle_v2::skeleton::{PolicyProof, Table};
use villanelle_v2::{
    certificate, check_with_templates, codegen, load, load_surface_with_templates, script, surface,
};

/// What the host of these programs offers.
const HOST: &str = "\
contingent extern control mark(n: u8) ■ {done} uses log
contingent extern control undo(n: u8) ■ {done} uses log
extern control ping(n: u8) ■ {ok │ late} uses net
extern control risk(n: u8) ■ {ok │ late} faults uses net
";

/// One `mark`, and no other after it.
const ONCE: &str = "policy once { fresh { mark ▸ done → spent } spent { mark → ⊥ } }";
/// `mark` after a `ping` that came through, and not before.
const OPENS: &str = "policy opens { shut { ping ▸ ok → open │ late → shut mark → ⊥ } open {} }";

fn program(force: &str, code: &str) -> String {
    format!("{HOST}{code}\n{ONCE}\n{OPENS}\n{force}\n")
}

/// `f` with every effect, and what stands before it.
fn f(statements: &str) -> String {
    let lines: Vec<String> = statements.lines().map(|line| format!("  {line}")).collect();
    format!(
        "control f(n: u8) ■ {{ok │ no}} faults uses log, net\n{}",
        lines.join("\n")
    )
}

/// The run ends as the directive says. Gives what the oracle says of a stuck
/// one.
#[track_caller]
fn runs(force: &str, code: &str, run: &str, end: &str) -> Vec<String> {
    let source = format!("{}//! run {run} => {end}\n", program(force, code));
    let report = script::check(&source);
    assert_eq!(report.failures, Vec::<String>::new(), "{code}");
    assert_eq!(report.runs, 1, "{code}");
    report.stuck_details.into_values().flatten().collect()
}

#[track_caller]
fn verdict(force: &str, code: &str) -> Result<CheckedProgram, Error> {
    let source = program(force, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{code}"));
    check::check(&program).map_err(|mut error| {
        let host = HOST.lines().count() as u32;
        assert!(error.line > host, "{error}\n{code}");
        error.line -= host;
        error
    })
}

/// The runs end under the policies that `force` requires, and the checker
/// accepts the program. A kernel of its own validates every certificate, in
/// memory and as text, and no table of a policy can do without an entry.
#[track_caller]
fn accepted(force: &str, code: &str, all: &[(&str, &str)]) {
    for (run, end) in all {
        runs(force, code, run, end);
    }
    let checked = verdict(force, code).unwrap_or_else(|error| panic!("{error}\n{code}"));
    checked.revalidate().expect("the certificates are valid");
    let text = checked.certificate_text().expect("a text");
    let count = certificate::validate(&text).expect("the text is valid");
    assert_eq!(count, checked.count());
    every_entry_is_needed(&checked, code);
}

/// The tables with one entry less, each with what is missing.
fn with_one_entry_less(table: &Table) -> Vec<(String, Table)> {
    let mut out = Vec::new();
    let mut less = |what: String, change: &dyn Fn(&mut Table)| {
        let mut table = table.clone();
        change(&mut table);
        out.push((what, table));
    };
    for body in &table.silent {
        less(format!("silent {body}"), &|table| {
            table.silent.remove(body);
        });
    }
    for (at, beginning) in table.beginnings.iter().enumerate() {
        less(format!("beginning {at}"), &|table| {
            table.beginnings.remove(at);
        });
        for (block, head) in &beginning.heads {
            for state in head.keys() {
                less(format!("beginning {at}, loop {block}, {state}"), &|table| {
                    let heads = &mut table.beginnings[at].heads;
                    heads.get_mut(block).expect("a loop").remove(state);
                });
            }
        }
        for exit in &beginning.summary.exits {
            less(format!("beginning {at}, exit {exit:?}"), &|table| {
                table.beginnings[at].summary.exits.remove(exit);
            });
        }
        for state in &beginning.summary.on {
            less(format!("beginning {at}, on in {state}"), &|table| {
                table.beginnings[at].summary.on.remove(state);
            });
        }
        for state in &beginning.summary.faults {
            less(format!("beginning {at}, fault in {state}"), &|table| {
                table.beginnings[at].summary.faults.remove(state);
            });
        }
    }
    out
}

/// [V6]: the search gives the least table, so the kernel refuses it without
/// any of its entries, and without the entailments that the pass over the
/// policies had proved, if there are some.
#[track_caller]
fn every_entry_is_needed(checked: &CheckedProgram, code: &str) {
    let tables: Vec<Query> = checked
        .bodies
        .iter()
        .map(|solver| solver.query(bdd::TRUE))
        .collect();
    let kernels = |takes: &dyn Fn(&str) -> bool| {
        let mut kernels: Vec<Kernel> = tables.iter().map(|_| Kernel::new()).collect();
        for proved in &checked.certificates {
            if takes(proved.clause) {
                let query = checked.bodies[proved.body].query(proved.goal);
                let valid = kernels[proved.body].validate(&query, &proved.certificate);
                valid.expect("a valid certificate");
            }
        }
        kernels
    };
    let policed = &checked.policies;
    let validate = |proof: &PolicyProof, kernels: &mut [Kernel]| {
        validate_policy(&policed.skeletons, proof, &tables, kernels)
    };
    let mut all = kernels(&|_| true);
    let mut named = BTreeSet::new();
    for proof in &policed.proofs {
        named.extend(&proof.table.silent);
        named.extend(proof.table.beginnings.iter().map(|one| one.body));
        validate(proof, &mut all).expect("a valid table");
        for (what, table) in with_one_entry_less(&proof.table) {
            let less = PolicyProof {
                table,
                ..proof.clone()
            };
            assert!(validate(&less, &mut all).is_err(), "{what}\n{code}");
        }
    }
    // No other body is told of.
    let told: BTreeSet<usize> = policed.skeletons.keys().copied().collect();
    assert_eq!(told, named, "{code}");
    let asked = |clause: &str| clause.starts_with("PL");
    if checked
        .certificates
        .iter()
        .any(|proved| asked(proved.clause))
    {
        let mut without = kernels(&|clause| !asked(clause));
        let mut proofs = policed.proofs.iter();
        let refused = proofs.any(|proof| validate(proof, &mut without).is_err());
        assert!(refused, "nothing rests on a proof\n{code}");
    }
}

/// The run ends without the policies that `force` requires, and is stuck with
/// them. The checker accepts the program without them. With them it says of
/// what the run did that it may happen, at the place and on the history `at`,
/// with lines counted from the first one of `code`. Gives the way there.
#[track_caller]
fn refused(force: &str, code: &str, (run, end): (&str, &str), at: &str) -> String {
    let (message, way) = refused_though_it_holds(force, code, at);
    let ways = [
        (" may begin ", " begins ", "E-Begin"),
        (" may complete ", " completes ", "E-Step"),
        (" may exit ", " exits ", "E-Settle"),
    ];
    let (may, does, clause) = ways
        .into_iter()
        .find(|(way, ..)| message.contains(way))
        .expect("an obligation of a policy");
    runs("", code, run, end);
    let said = runs(force, code, run, &format!("stuck X11 {clause}"));
    assert_eq!(said, [message.replacen(may, does, 1)], "{code}");
    way
}

/// The same for a policy that no run breaks: gives the message and the way
/// there.
#[track_caller]
fn refused_though_it_holds(force: &str, code: &str, at: &str) -> (String, String) {
    verdict("", code).unwrap_or_else(|error| panic!("refused without a policy: {error}\n{code}"));
    let Err(error) = verdict(force, code) else {
        panic!("accepted though it must not be:\n{code}");
    };
    assert_eq!(error.clause, "PL6", "{error}\n{code}");
    let mut model = error.counterexample.expect("a history");
    model.in_loop = false;
    let said = format!("{}:{} {model}", error.control, error.line);
    if std::env::var("SHOW").is_ok() {
        println!("SAID {said}");
    } else {
        assert_eq!(said, at, "{code}");
    }
    match error.message.split_once(" (`") {
        Some((message, way)) => (message.to_string(), format!("(`{way}")),
        None => (error.message, String::new()),
    }
}

const F_ONCE: &str = "require f satisfies once";
const F_OPENS: &str = "require f satisfies opens";

/// [PL1]: the state goes with the alternative that the operation completed
/// with.
#[test]
fn pl1_a_state_goes_with_an_alternative() {
    let after = |guard: &str| {
        f(&format!(
            "⊤ ▷ d : Δ ping(n) ▸ ok │ late\n{guard} ▷ m : Δ mark(n) ▸ done\n⊤ ▷ ■ ok"
        ))
    };
    accepted(
        F_OPENS,
        &after("d.ok"),
        &[
            ("f(1) with [ping -> ok; mark -> done]", "done ok"),
            ("f(1) with [ping -> late]", "done ok"),
        ],
    );
    for guard in ["d.late", "⊤"] {
        let run = ("f(1) with [ping -> late; mark -> done]", "done ok");
        refused(
            F_OPENS,
            &after(guard),
            run,
            "f:3 on history [d.late] with n = 0",
        );
    }
}

/// [PL1]: the arms of a decision stand in the order of the program, and the
/// states of a line in that of the contract.
#[test]
fn pl1_the_arms_can_stand_in_another_order() {
    let code = |guard: &str| {
        f(&format!(
            "⊤ ▷ d : Δ ping(n) ▸ late │ ok\n{guard} ▷ m : Δ mark(n) ▸ done\n⊤ ▷ ■ ok"
        ))
    };
    let run = ("f(1) with [ping -> ok; mark -> done]", "done ok");
    accepted(F_OPENS, &code("d.ok"), &[run]);
    let run = ("f(1) with [ping -> late; mark -> done]", "done ok");
    refused(
        F_OPENS,
        &code("d.late"),
        run,
        "f:3 on history [d.late] with n = 0",
    );
}

/// [PL1]: a history that the facts exclude has no state.
#[test]
fn pl1_the_facts_exclude_a_history() {
    let twice = |second: &str| {
        f(&format!(
            "⊤ ▷ a : ? n > 5
a.true ▷ x : Δ mark(1) ▸ done
⊤ ▷ b : ? n < {second}
b.true ▷ y : Δ mark(2) ▸ done
⊤ ▷ ■ ok"
        ))
    };
    accepted(
        F_ONCE,
        &twice("6"),
        &[
            ("f(5) with [mark -> done]", "done ok"),
            ("f(6) with [mark -> done]", "done ok"),
        ],
    );
    let run = ("f(6) with [mark -> done; mark -> done]", "done ok");
    refused(
        F_ONCE,
        &twice("7"),
        run,
        "f:5 on history [a.true, x.done, b.true] with n = 6",
    );
}

/// [PL1]: a decision that is no step still selects one of its alternatives,
/// here before a statement that no history reaches, and before one that needs
/// what each alternative says.
#[test]
fn pl1_a_decision_that_is_no_step_selects_an_alternative() {
    let ends = "⊤ ▷ a : Δ mark(1) ▸ done\n⊤ ▷ d : Δ ping(n) ▸ ok │ late\nd.ok ▷ ■ ok";
    accepted(
        F_ONCE,
        &f(&format!(
            "{ends}\nd.late ▷ ■ no\n⊤ ▷ b : Δ mark(2) ▸ done\n⊤ ▷ ■ ok"
        )),
        &[("f(1) with [mark -> done; ping -> late]", "done no")],
    );
    let small = |limit: u8| {
        format!(
            "control small(n: u8) ■ {{low {{k: u8}} ⇐ k < {limit} │ high {{k: u8}} ⇐ k < 4}}
  ⊤ ▷ t : ? n < 4
  t.true ▷ ■ low {{n}}
  ⊤ ▷ ■ high {{0}}
{}",
            f("⊤ ▷ a : Δ mark(1) ▸ done
⊤ ▷ d : Δ small(n) ▸ low {k} │ high {j}
d.low ▷ s : ? k < 5
s.false ▷ b : Δ mark(2) ▸ done
⊤ ▷ ■ ok")
        )
    };
    accepted(
        F_ONCE,
        &small(5),
        &[("f(1) with [mark -> done]", "done ok")],
    );
    refused_though_it_holds(
        F_ONCE,
        &small(6),
        "f:9 on history [a.done, d.low, s.false] with k = 5, n = 0",
    );
}

/// [PL1]: a capture is a step, with a hidden atom for each alternative that a
/// decision on the outcome implies.
#[test]
fn pl1_a_capture_is_a_step() {
    let decided = |between: &str, name: &str, guard: &str| {
        f(&format!(
            "⊤ ▷ kept := capture ping(n)
{between}⊤ ▷ d : Δ outcome({name}) ▸ ok │ late
{guard} ▷ m : Δ mark(n) ▸ done
⊤ ▷ ■ ok"
        ))
    };
    let good = ("f(1) with [ping -> ok; mark -> done]", "done ok");
    let quiet = ("f(1) with [ping -> late]", "done ok");
    let bad = ("f(1) with [ping -> late; mark -> done]", "done ok");
    accepted(F_OPENS, &decided("", "kept", "d.ok"), &[good, quiet]);
    refused(
        F_OPENS,
        &decided("", "kept", "d.late"),
        bad,
        "f:4 on history [kept.late, d.late] with n = 0",
    );
    // The facts of a capture go with its value to another name.
    let named = "⊤ ▷ other := kept\n";
    accepted(F_OPENS, &decided(named, "other", "d.ok"), &[good, quiet]);
    // Before the decision nothing says which alternative it was.
    let early = "⊤ ▷ m : Δ mark(n) ▸ done\n";
    refused(
        F_OPENS,
        &decided(early, "kept", "d.ok").replace("d.ok ▷ m : ", "d.ok ▷ k : "),
        bad,
        "f:3 on history [kept.late] with n = 0",
    );
    // One name with two captures, each on its histories.
    let two = f("⊤ ▷ t : ? n = 0
t.true ▷ kept := capture ping(1)
t.false ▷ kept := capture ping(2)
⊤ ▷ d : Δ outcome(kept) ▸ ok │ late
d.ok ▷ m : Δ mark(n) ▸ done
⊤ ▷ ■ ok");
    accepted(F_OPENS, &two, &[good, quiet]);
}

/// [PL1], [I12]: what the condition of a captured alternative says of the
/// operands holds from the capture on, as after a decision. The part that
/// speaks of the payload is left out.
#[test]
fn pl1_a_capture_knows_the_condition_of_its_alternative() {
    let program = |policy: &str, statements: &str| {
        let pick =
            "extern control pick(n: u8) ■ {low {k: u8} ⇐ k ≤ n ∧ n < 5 │ high ⇐ n ≥ 5} uses net";
        let policy = format!("policy p {{ start {{ {policy} }} no {{ mark → ⊥ }} }}");
        format!("{pick}\n{}\n{policy}", f(statements))
    };
    let force = "require f satisfies p";
    let steps = |operand: &str| {
        format!(
            "⊤ ▷ kept := capture pick({operand})\n⊤ ▷ m : Δ mark(n) ▸ done\n⊤ ▷ d : Δ outcome(kept) ▸ low {{k}} │ high\n⊤ ▷ ■ ok"
        )
    };
    let no_low = "pick ▸ low → no │ high → start";
    let no_high = "pick ▸ low → start │ high → no";
    let high = ("f(9) with [pick -> high; mark -> done]", "done ok");
    let low = ("f(1) with [pick -> low {0}; mark -> done]", "done ok");
    accepted(force, &program(no_low, &steps("7")), &[high]);
    accepted(force, &program(no_high, &steps("3")), &[low]);
    refused(
        force,
        &program(no_low, &steps("n")),
        low,
        "f:4 on history [kept.low] with n = 0",
    );
    refused(
        force,
        &program(no_high, &steps("n")),
        high,
        "f:4 on history [kept.high] with n = 5",
    );
}

/// [PL1], [P4]: the condition speaks of what the operation left behind an
/// argument that it was lent, and with `old` of what was there.
#[test]
fn pl1_a_captured_condition_tells_the_old_value_from_the_new_one() {
    let program = |condition: &str| {
        let empty =
            format!("extern control empty(xs: &~[u8]) ■ {{some │ none ⇐ {condition}}} uses net");
        let policy = "policy p { start { empty ▸ some → start │ none → no } no { mark → ⊥ } }";
        let code = f("⊤ ▷ ~xs : [u8] := [1]
⊤ ▷ kept := capture empty(&~xs)
⊤ ▷ m : Δ mark(n) ▸ done
⊤ ▷ d : Δ outcome(kept) ▸ some │ none
⊤ ▷ ■ ok");
        format!("{empty}\n{code}\n{policy}")
    };
    let force = "require f satisfies p";
    let some = ("f(1) with [empty -> some; mark -> done]", "done ok");
    accepted(force, &program("len(old(xs)) = 0"), &[some]);
    let none = (
        "f(1) with [empty -> none ~xs <- []; mark -> done]",
        "done ok",
    );
    refused(
        force,
        &program("len(xs) = 0"),
        none,
        "f:5 on history [kept.none] with n = 0",
    );
}

/// [PL1], [I12]: where the capture is not seen, a decision on the outcome says
/// nothing of the state.
#[test]
fn pl1_an_outcome_whose_capture_is_not_seen_says_nothing() {
    let code = f("⊤ ▷ kept := capture ping(n)
⊤ ▷ l : ↻ go(o: outcome⟨ping⟩ := kept) {
  ⊤ ▷ d : Δ outcome(o) ▸ ok │ late
  d.ok ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ □ out
} ▸ out
⊤ ▷ ■ ok");
    runs(F_OPENS, &code, "f(1) with [ping -> late]", "done ok");
    refused_though_it_holds(
        F_OPENS,
        &code,
        "f:5 on history [kept.late, d.ok] with n = 0",
    );
}

/// [PL2]: a fault of the host is a step, as is each of its alternatives.
#[test]
fn pl2_an_operation_of_the_host_completes_in_every_way() {
    let code = f("⊤ ▷ d : Δ risk(n) ▸ ok │ late\n⊤ ▷ ■ ok");
    for (with, answer, end, on) in [
        ("ok", "ok", "done ok", "history [d.ok]"),
        ("late", "late", "done ok", "history [d.late]"),
        ("fault", "fault \"x\"", "faulted \"x\"", "the entry history"),
    ] {
        let targets = ["ok", "late", "fault"]
            .map(|name| format!("{name} → {}", if name == with { "⊥" } else { "on" }));
        let policy = format!("policy p {{ on {{ risk ▸ {} }} }}", targets.join(" │ "));
        let run = format!("f(1) with [risk -> {answer}]");
        let code = format!("{code}\n{policy}");
        let at = format!("f:2 on {on} with n = 0");
        refused("require f satisfies p", &code, (&run, end), &at);
    }
    let emits = f("⊤ ▷ text : string := \"a\"\n⊤ ▷ e : Δ emit(&text) ▸ done\n⊤ ▷ ■ ok")
        .replace("uses log", "uses console.write, log");
    for (rule, accepts) in [("done → on", true), ("done → ⊥", false)] {
        let code = format!("{emits}\npolicy p {{ on {{ emit ▸ {rule} }} }}");
        if accepts {
            accepted("require f satisfies p", &code, &[("f(1)", "done ok")]);
        } else {
            let at = "f:3 on history [e.done] with n = 0";
            refused("require f satisfies p", &code, ("f(1)", "done ok"), at);
        }
    }
}

/// [PL2]: what a control emits, or does in a named boundary, is a step of its
/// caller's policy too.
#[test]
fn pl2_a_call_does_what_its_body_does() {
    let twice = "⊤ ▷ a : Δ g(1) ▸ ok\n⊤ ▷ b : Δ g(2) ▸ ok\n⊤ ▷ ■ ok";
    let once = "⊤ ▷ a : Δ g(1) ▸ ok\n⊤ ▷ ■ ok";
    let emits = |calls: &str| {
        format!(
            "control g(n: u8) ■ {{ok}} uses console.write
  ⊤ ▷ text : string := \"a\"
  ⊤ ▷ e : Δ emit(&text) ▸ done
  ⊤ ▷ ■ ok
{}
policy p {{ fresh {{ emit ▸ done → spent }} spent {{ emit → ⊥ }} }}",
            f(calls).replace("uses log", "uses console.write, log")
        )
    };
    let force = "require f satisfies p";
    accepted(force, &emits(once), &[("f(1)", "done ok")]);
    let at = "g:3 on the entry history with n = 0";
    refused(force, &emits(twice), ("f(1)", "done ok"), at);
    let supervises = |calls: &str| {
        format!(
            "boundary guard(n: u8) {{
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ terminate
}} contingency (m: string) {{
  ⊤ ▷ terminate
}}
control g(n: u8) ■ {{ok}} uses log
  ⊤ ▷ supervise guard(n)
  ⊤ ▷ ■ ok
{}",
            f(calls)
        )
    };
    accepted(
        F_ONCE,
        &supervises(once),
        &[("f(1) with [mark -> done]", "done ok")],
    );
    let run = ("f(1) with [mark -> done; mark -> done]", "done ok");
    let at = "guard:2 on the entry history with n = 0";
    refused(F_ONCE, &supervises(twice), run, at);
}

/// `g` marks where `n` is 0 and says so by its alternative.
const MARKS_AT_0: &str = "\
control g(n: u8) ■ {marked │ not} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ m : Δ mark(n) ▸ done
  t.true ▷ ■ marked
  ⊤ ▷ ■ not
";

/// [PL2]: a summary keeps the states apart by the alternatives.
#[test]
fn pl2_a_summary_has_a_state_for_each_alternative() {
    let after = |guard: &str| {
        format!(
            "{MARKS_AT_0}{}",
            f(&format!(
                "⊤ ▷ d : Δ g(n) ▸ marked │ not\n{guard} ▷ m : Δ mark(1) ▸ done\n⊤ ▷ ■ ok"
            ))
        )
    };
    accepted(
        F_ONCE,
        &after("d.not"),
        &[
            ("f(1) with [mark -> done]", "done ok"),
            ("f(0) with [mark -> done]", "done ok"),
        ],
    );
    let run = ("f(0) with [mark -> done; mark -> done]", "done ok");
    refused(
        F_ONCE,
        &after("d.marked"),
        run,
        "f:8 on history [d.marked] with n = 0",
    );
}

/// [PL2]: one alternative can end in two states, which then both hold on one
/// history.
#[test]
fn pl2_one_alternative_can_end_in_two_states() {
    let g = MARKS_AT_0.replace("▷ ■ not", "▷ ■ marked");
    let code = |rest: &str| format!("{g}{}", f(rest));
    let twice = "⊤ ▷ d : Δ g(n) ▸ marked │ not\n⊤ ▷ m : Δ mark(1) ▸ done\n⊤ ▷ ■ ok";
    let run = ("f(0) with [mark -> done; mark -> done]", "done ok");
    refused(
        F_ONCE,
        &code(twice),
        run,
        "f:8 on history [d.marked] with n = 0",
    );
    // The state in which nothing was marked goes on beside the other.
    let must = "policy must { none { mark ▸ done → some ■ ok → ⊥ } some {} }";
    let once = "⊤ ▷ d : Δ g(n) ▸ marked │ not\n⊤ ▷ ■ ok";
    refused(
        "require f satisfies must",
        &format!("{}\n{must}", code(once)),
        ("f(1)", "done ok"),
        "f:8 on history [d.marked] with n = 0",
    );
}

/// [PL2]: a body is checked in each state in which a call can begin, and in no
/// other.
#[test]
fn pl2_a_body_is_checked_in_the_states_of_its_calls() {
    // `a` leads from `one` to `two`, and may not run in `two`.
    let policy = "policy p { one { mark ▸ done → two } two { undo ▸ done → one mark → ⊥ } }";
    let force = "require f satisfies p";
    let marks = "control g(n: u8) ■ {ok} uses log\n  ⊤ ▷ m : Δ mark(n) ▸ done\n  ⊤ ▷ ■ ok\n";
    let twice = |between: &str| {
        let calls = format!("⊤ ▷ a : Δ g(1) ▸ ok\n{between}⊤ ▷ b : Δ g(2) ▸ ok\n⊤ ▷ ■ ok");
        format!("{marks}{}\n{policy}", f(&calls))
    };
    accepted(
        force,
        &twice("⊤ ▷ u : Δ undo(1) ▸ done\n"),
        &[(
            "f(1) with [mark -> done; undo -> done; mark -> done]",
            "done ok",
        )],
    );
    let run = ("f(1) with [mark -> done; mark -> done]", "done ok");
    refused(
        force,
        &twice(""),
        run,
        "g:2 on the entry history with n = 0",
    );
    // The second call begins on no history that can happen.
    let never = "⊤ ▷ t : ? n > 5\nt.true ▷ s : ? n > 4\nt.true ▷ s2 : ? n < 5\n";
    let guarded = twice(never).replace("⊤ ▷ b : ", "s2.true ▷ b : ");
    accepted(force, &guarded, &[("f(9) with [mark -> done]", "done ok")]);
}

/// [PL2]: an exit that no history of the body reaches is no triple.
#[test]
fn pl2_an_exit_that_cannot_happen_is_left_out() {
    let code = |precondition: &str| {
        format!(
            "control g(n: u8){precondition} ■ {{ok}} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ ■ ok
{}
policy must {{ none {{ mark ▸ done → some ■ ok → ⊥ }} some {{}} }}",
            f("⊤ ▷ t : ? n > 0
t.false ▷ ■ no
⊤ ▷ d : Δ g(n) ▸ ok
⊤ ▷ ■ ok")
        )
    };
    let force = "require f satisfies must";
    let runs = [("f(1) with [mark -> done]", "done ok"), ("f(0)", "done no")];
    accepted(force, &code(" ⊢ n > 0"), &runs);
    // A summary does not say which operands go with a state.
    refused_though_it_holds(
        force,
        &code(""),
        "f:10 on history [t.true, d.ok] with n = 1",
    );
}

/// [PL2]: the summaries of controls that call themselves are the least that
/// the bodies give.
#[test]
fn pl2_a_control_may_call_itself() {
    let down = |last: &str, again: &str| {
        format!(
            "control down(n: u8) ■ {{ok}} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ m : Δ mark(n) ▸ done
  t.true ▷ ■ ok
{again}  ⊤ ▷ d : Δ down(n - 1) ▸ ok
{last}  ⊤ ▷ ■ ok
{}",
            f("⊤ ▷ d : Δ down(n) ▸ ok\n⊤ ▷ ■ ok")
        )
    };
    accepted(
        F_ONCE,
        &down("", ""),
        &[("f(3) with [mark -> done]", "done ok")],
    );
    let more = "  ⊤ ▷ x : Δ mark(n) ▸ done\n";
    let run = ("f(1) with [mark -> done; mark -> done]", "done ok");
    refused(
        F_ONCE,
        &down(more, ""),
        run,
        "down:6 on history [t.false, d.ok] with n = 1",
    );
    refused(
        F_ONCE,
        &down("", more),
        run,
        "down:3 on history [t.true] with n = 0",
    );
    // Each run of the control has a policy of its own, and that of the caller
    // sees the marks of the callee.
    let all = "require down satisfies once";
    accepted(
        all,
        &down("", ""),
        &[("f(3) with [mark -> done]", "done ok")],
    );
    refused(
        all,
        &down("", more),
        run,
        "down:3 on history [t.true] with n = 0",
    );
}

/// [PL2]: two controls that call each other, where the second call of a cycle
/// begins in a state that the first one brings.
#[test]
fn pl2_a_cycle_of_controls_brings_new_states() {
    let code = |rule: &str| {
        format!(
            "control even(n: u8) ■ {{ok}} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ m : Δ mark(n) ▸ done
  ⊤ ▷ d : Δ odd(n - 1) ▸ ok
  ⊤ ▷ ■ ok
control odd(n: u8) ■ {{ok}} uses log
  ⊤ ▷ t : ? n = 0
  t.true ▷ ■ ok
  ⊤ ▷ d : Δ even(n - 1) ▸ ok
  ⊤ ▷ ■ ok
{}
policy p {{ none {{ mark ▸ done → one }} one {{ mark ▸ done → two }} two {{ mark {rule} }} }}",
            f("⊤ ▷ d : Δ even(n) ▸ ok\n⊤ ▷ ■ ok")
        )
    };
    let force = "require f satisfies p";
    let run = "f(5) with [mark -> done; mark -> done; mark -> done]";
    accepted(force, &code("▸ done → two"), &[(run, "done ok")]);
    let at = "even:4 on history [t.false] with n = 1";
    let way = refused(force, &code("→ ⊥"), (run, "done ok"), at);
    // Each step is the first one found that leads to the next.
    let steps = [
        "(`f`:17 calls `even` in the state `none` on the entry history with n = 0",
        "`even`:9 calls `odd` in the state `one` on history [t.false, m.done] with n = 1",
        "`odd`:14 calls `even` in the state `one` on history [t.false] with n = 1",
        "`even`:9 calls `odd` in the state `two` on history [t.false, m.done] with n = 1",
        "`odd`:14 calls `even` in the state `two` on history [t.false] with n = 1)",
    ];
    assert_eq!(way.split("; ").collect::<Vec<_>>(), steps);
}

/// [PL2]: a control in which nothing is a step has the triples of its
/// signature. Its body never exits with `no`, and is not asked.
#[test]
fn pl2_a_silent_control_is_read_from_its_signature() {
    let code = |more: &str| {
        format!(
            "control g(n: u8) ■ {{ok │ no}} uses log, net
{more}  ⊤ ▷ p : Δ ping(n) ▸ ok │ late
  ⊤ ▷ ■ ok
{}",
            f("⊤ ▷ d : Δ g(n) ▸ ok │ no
d.no ▷ a : Δ mark(1) ▸ done
⊤ ▷ b : Δ mark(2) ▸ done
⊤ ▷ ■ ok")
        )
    };
    let silent = code("");
    runs(
        F_ONCE,
        &silent,
        "f(1) with [ping -> ok; mark -> done]",
        "done ok",
    );
    refused_though_it_holds(F_ONCE, &silent, "f:7 on history [d.no, a.done] with n = 0");
    // With a step in its body it is walked, and `no` is no exit of it.
    let walked = code("  ⊤ ▷ t : ? n = 0\n  t.true ▷ m : Δ mark(3) ▸ done\n");
    let run = (
        "f(0) with [mark -> done; ping -> ok; mark -> done]",
        "done ok",
    );
    refused(F_ONCE, &walked, run, "f:9 on history [d.ok] with n = 0");
    let walked = walked.replace("⊤ ▷ b : Δ mark(2) ▸ done", "⊤ ▷ b : Δ ping(2) ▸ ok │ late");
    accepted(
        F_ONCE,
        &walked,
        &[(
            "f(0) with [mark -> done; ping -> ok; ping -> ok]",
            "done ok",
        )],
    );
}

/// [PL2]: a silent control that `faults` faults in the state in which it was
/// called.
#[test]
fn pl2_a_silent_control_can_fault() {
    let code = |signature: &str| {
        format!(
            "control g(n: u8) ■ {{ok}} faults uses net
  ⊤ ▷ d : Δ risk(n) ▸ ok │ late
  ⊤ ▷ ■ ok
{}
policy p {{ on {{ g ▸ ok → on │ fault → {signature} }} }}",
            f("⊤ ▷ d : Δ g(n) ▸ ok\n⊤ ▷ ■ ok")
        )
    };
    let force = "require f satisfies p";
    let run = ("f(1) with [risk -> fault \"x\"]", "faulted \"x\"");
    accepted(force, &code("on"), &[run]);
    refused(
        force,
        &code("⊥"),
        run,
        "f:5 on the entry history with n = 0",
    );
}

/// [PL2], section 4.3: a control parameter stands for the control that the
/// instance was given.
#[test]
fn pl2_an_instance_calls_what_it_was_given() {
    let code = |given: &str| {
        let pure = |name: &str| format!("control {name}(n: u8) ■ {{ok}}\n  ⊤ ▷ ■ ok\n");
        format!(
            "{}{}control twice(x: (u8) ■ {{ok}}) ■ {{ok}}
  ⊤ ▷ a : Δ x(1) ▸ ok
  ⊤ ▷ b : Δ x(2) ▸ ok
  ⊤ ▷ ■ ok
{}
policy p {{ one {{ seen ▸ ok → two }} two {{ seen → ⊥ }} }}",
            pure("seen"),
            pure("other"),
            f(&format!("⊤ ▷ d : Δ twice({given}) ▸ ok\n⊤ ▷ ■ ok"))
        )
    };
    let force = "require f satisfies p";
    accepted(force, &code("other"), &[("f(1)", "done ok")]);
    refused(
        force,
        &code("seen"),
        ("f(1)", "done ok"),
        "twice:7 on history [a.ok]",
    );
    // What is required of the control is required of each instance.
    refused(
        "require twice satisfies p",
        &code("seen"),
        ("f(1)", "done ok"),
        "twice:7 on history [a.ok]",
    );
}

fn looping(body: &str, after: &str) -> String {
    f(&format!(
        "⊤ ▷ l : ↻ go(i: u8 := 0) {{\n{body}\n}} ▸ out │ gone\n{after}\n⊤ ▷ ■ ok"
    ))
}

/// [PL3]: a state goes round with the histories that reach `↑`, and with no
/// other.
#[test]
fn pl3_a_state_goes_round() {
    let tries = |again: &str, leaves: &str| {
        looping(
            &format!(
                "  ⊤ ▷ d : Δ ping(i) ▸ ok │ late
  d.ok ▷ m : Δ mark(i) ▸ done
  ⊤ ▷ t : ? i < 9
  t.false ▷ □ gone
  {leaves} ▷ □ out
  {again} ▷ ↑ go(i + 1)"
            ),
            "l.gone ▷ ■ no",
        )
    };
    accepted(
        F_ONCE,
        &tries("d.late", "d.ok"),
        &[(
            "f(1) with [ping -> late; ping -> late; ping -> ok; mark -> done]",
            "done ok",
        )],
    );
    let run = "f(1) with [ping -> ok; mark -> done; ping -> ok; mark -> done; ping -> late]";
    refused(
        F_ONCE,
        &tries("d.ok", "d.late"),
        (run, "done ok"),
        "f:4 on history [d.ok] with i = 0, n = 0",
    );
}

/// [PL3]: what an iteration knows is not known of the next one: `d.late` in
/// the last does not say that no `ping` came through before.
#[test]
fn pl3_the_atoms_of_an_iteration_do_not_go_round() {
    let code = |decides: &str| {
        let body = format!("{decides}\n  ⊤ ▷ ↑ go(0)");
        let policy = "policy p { shut { ping ▸ ok → open │ late → shut }
open { ping ▸ ok → open │ late → open mark → ⊥ } }";
        let code = looping(&body, "l.out ▷ z : Δ mark(n) ▸ done");
        format!("{}\n{policy}", code.replace(" │ gone", ""))
    };
    let decision = "  ⊤ ▷ d : Δ ping(i) ▸ ok │ late\n  d.late ▷ □ out";
    // The capture has atoms of its own,
    let capture =
        "  ⊤ ▷ kept := capture ping(i)\n  ⊤ ▷ d : Δ outcome(kept) ▸ ok │ late\n  d.late ▷ □ out";
    // and a block within the body has the atoms of its statements.
    let within = "  ⊤ ▷ b : boundary {
    ⊤ ▷ d : Δ ping(i) ▸ ok │ late
    d.late ▷ □ out
  } contingency (m: string) {
    ⊤ ▷ escalate
  }";
    let force = "require f satisfies p";
    let run = "f(1) with [ping -> ok; ping -> late; mark -> done]";
    for (decides, at) in [
        (decision, "f:7 on history [l.out, d.late] with n = 0"),
        (
            capture,
            "f:8 on history [l.out, kept.late, d.late] with n = 0",
        ),
        (within, "f:11 on history [l.out, d.late] with n = 0"),
    ] {
        let early = "f(1) with [ping -> late; mark -> done]";
        runs(force, &code(decides), early, "done ok");
        refused(force, &code(decides), (run, "done ok"), at);
    }
}

/// [PL3]: what was known before the loop goes round with the state.
#[test]
fn pl3_what_is_known_around_the_loop_stays() {
    let code = |guard: &str| {
        f(&format!(
            "⊤ ▷ d : Δ ping(n) ▸ ok │ late
⊤ ▷ l : ↻ go(i: u8 := 0) {{
  ⊤ ▷ t : ? i < 3
  t.false ▷ □ out
  ⊤ ▷ ↑ go(i + 1)
}} ▸ out
{guard} ▷ m : Δ mark(n) ▸ done
⊤ ▷ ■ ok"
        ))
    };
    let run = ("f(1) with [ping -> ok; mark -> done]", "done ok");
    accepted(F_OPENS, &code("d.ok"), &[run]);
    let run = ("f(1) with [ping -> late; mark -> done]", "done ok");
    let at = "f:8 on history [d.late, l.out, t.false] with n = 0";
    refused(F_OPENS, &code("d.late"), run, at);
}

/// [PL3]: after the loop the state is that of the `□` that left it, with what
/// is known there.
#[test]
fn pl3_a_state_leaves_by_an_alternative() {
    let code = |guard: &str| {
        looping(
            "  ⊤ ▷ t : ? i < 3
  t.false ▷ □ out
  ⊤ ▷ d : Δ ping(i) ▸ ok │ late
  d.ok ▷ m : Δ mark(i) ▸ done
  d.ok ▷ □ gone
  ⊤ ▷ ↑ go(i + 1)",
            &format!("{guard} ▷ z : Δ mark(n) ▸ done"),
        )
    };
    let marked = "f(1) with [ping -> late; ping -> ok; mark -> done";
    accepted(
        F_ONCE,
        &code("l.out"),
        &[
            (&format!("{marked}]"), "done ok"),
            (
                "f(1) with [ping -> late; ping -> late; ping -> late; mark -> done]",
                "done ok",
            ),
        ],
    );
    let run = format!("{marked}; mark -> done]");
    refused(
        F_ONCE,
        &code("l.gone"),
        (&run, "done ok"),
        "f:10 on history [l.gone, t.true, d.ok, m.done] with n = 0",
    );
}

/// [PL3]: `↑` of a loop around, from a loop within it, takes the atoms of both
/// bodies away.
#[test]
fn pl3_an_inner_loop_goes_round_the_outer_one() {
    let nested = |inner: &str| {
        looping(
            &format!(
                "  ⊤ ▷ t : ? i < 3
  t.false ▷ □ out
  ⊤ ▷ k : ↻ inner(j: u8 := 0) {{
    ⊤ ▷ d : Δ ping(j) ▸ ok │ late
    d.late ▷ ↑ go(i + 1)
    ⊤ ▷ s : ? j < 2
    s.false ▷ □ over
{inner}    ⊤ ▷ ↑ inner(j + 1)
  }} ▸ over
  ⊤ ▷ □ gone"
            ),
            "l.out ▷ z : Δ mark(n) ▸ done",
        )
    };
    let late = "ping -> late; ping -> late; ping -> late";
    accepted(
        F_ONCE,
        &nested(""),
        &[(&format!("f(1) with [{late}; mark -> done]"), "done ok")],
    );
    let run = format!("f(1) with [ping -> ok; mark -> done; {late}; mark -> done]");
    let marks = nested("    ⊤ ▷ m : Δ mark(j) ▸ done\n");
    refused(
        F_ONCE,
        &marks,
        (&run, "done ok"),
        "f:10 on history [t.true, d.ok, s.true] with i = 0, j = 0, n = 0",
    );
}

/// [PL3]: nothing ties the value of a loop parameter to the state.
#[test]
fn pl3_a_parameter_does_not_say_the_state() {
    let code = f("⊤ ▷ l : ↻ go(i: u8 := 0, done: bool := false) {
  ⊤ ▷ t : ? i < 3
  t.false ▷ □ out {done}
  ⊤ ▷ d : Δ ping(i) ▸ ok │ late
  d.ok ▷ ↑ go(i + 1, true)
  ⊤ ▷ ↑ go(i + 1, done)
} ▸ out {opened}
⊤ ▷ u : ? opened
u.true ▷ m : Δ mark(n) ▸ done
⊤ ▷ ■ ok");
    let run = "f(1) with [ping -> late; ping -> late; ping -> late]";
    runs(F_OPENS, &code, run, "done ok");
    refused_though_it_holds(
        F_OPENS,
        &code,
        "f:10 on history [l.out, t.false, u.true] with n = 0, opened = true",
    );
}

/// [PL3]: `recover ↑` goes round from the state in which the work faulted.
#[test]
fn pl3_a_recovery_goes_round() {
    let code = |before: &str| {
        looping(
            &format!(
                "  ⊤ ▷ b : boundary {{
{before}    ⊤ ▷ d : Δ risk(n) ▸ ok │ late
  }} contingency (m: string) {{
    ⊤ ▷ recover ↑ go
  }}
  ⊤ ▷ □ out"
            ),
            "l.out ▷ z : Δ mark(n) ▸ done",
        )
        .replace(" │ gone", "")
    };
    let fault = "risk -> fault \"x\"";
    accepted(
        F_ONCE,
        &code(""),
        &[(
            &format!("f(1) with [{fault}; risk -> ok; mark -> done]"),
            "done ok",
        )],
    );
    let marks =
        code("    ⊤ ▷ a : Δ mark(n) ▸ done\n").replace("l.out ▷ z : Δ mark", "l.out ▷ z : Δ undo");
    let run = format!("f(1) with [mark -> done; {fault}; mark -> done; risk -> ok; undo -> done]");
    refused(
        F_ONCE,
        &marks,
        (&run, "done ok"),
        "f:4 on the entry history with i = 0, n = 0",
    );
}

fn bounded(work: &str, contingency: &str, after: &str) -> String {
    f(&format!(
        "⊤ ▷ b : boundary {{\n{work}\n}} contingency (m: string) {{\n{contingency}\n}}\n{after}⊤ ▷ ■ ok"
    ))
}

/// [PL4]: the contingency of a lexical boundary begins in the states in which
/// its work may fault.
#[test]
fn pl4_a_contingency_begins_where_the_work_faults() {
    let mark = "  ⊤ ▷ a : Δ mark(1) ▸ done\n  ⊤ ▷ escalate";
    let before = "  ⊤ ▷ d : Δ risk(n) ▸ ok │ late\n  ⊤ ▷ e : Δ mark(2) ▸ done";
    let after = "  ⊤ ▷ e : Δ mark(2) ▸ done\n  ⊤ ▷ d : Δ risk(n) ▸ ok │ late";
    accepted(
        F_ONCE,
        &bounded(before, mark, ""),
        &[
            (
                "f(1) with [risk -> fault \"x\"; mark -> done]",
                "faulted \"x\"",
            ),
            ("f(1) with [risk -> ok; mark -> done]", "done ok"),
        ],
    );
    let run = "f(1) with [mark -> done; risk -> fault \"x\"; mark -> done]";
    refused(
        F_ONCE,
        &bounded(after, mark, ""),
        (run, "faulted \"x\""),
        "f:6 on history [e.done] with n = 0",
    );
    // The end of the work goes on in its own state.
    let undo = "  ⊤ ▷ a : Δ undo(1) ▸ done\n  ⊤ ▷ escalate";
    let run = "f(1) with [risk -> ok; mark -> done; mark -> done]";
    refused(
        F_ONCE,
        &bounded(before, undo, "⊤ ▷ z : Δ mark(3) ▸ done\n"),
        (run, "done ok"),
        "f:9 on history [b.done, d.late, e.done] with n = 0",
    );
    // A statement that states its fault.
    let says = "  ⊤ ▷ e : Δ mark(2) ▸ done\n  ⊤ ▷ t : ? n = 0\n  t.true ▷ fault \"zero\"";
    let run = "f(0) with [mark -> done; mark -> done]";
    refused(
        F_ONCE,
        &bounded(says, mark, ""),
        (run, "faulted \"zero\""),
        "f:7 on history [e.done, t.true] with n = 0",
    );
}

/// [PL4], [PL2]: the fault of a control comes in the states in which its body
/// faults.
#[test]
fn pl4_a_call_faults_in_the_states_of_its_body() {
    let code = |body: &str| {
        format!(
            "control g(n: u8) ■ {{ok}} faults uses log, net\n{body}  ⊤ ▷ ■ ok\n{}",
            bounded(
                "  ⊤ ▷ d : Δ g(n) ▸ ok",
                "  ⊤ ▷ a : Δ mark(1) ▸ done\n  ⊤ ▷ escalate",
                ""
            )
        )
    };
    let (risk, mark) = (
        "  ⊤ ▷ d : Δ risk(n) ▸ ok │ late\n",
        "  ⊤ ▷ m : Δ mark(2) ▸ done\n",
    );
    accepted(
        F_ONCE,
        &code(&format!("{risk}{mark}")),
        &[(
            "f(1) with [risk -> fault \"x\"; mark -> done]",
            "faulted \"x\"",
        )],
    );
    let run = "f(1) with [mark -> done; risk -> fault \"x\"; mark -> done]";
    refused(
        F_ONCE,
        &code(&format!("{mark}{risk}")),
        (run, "faulted \"x\""),
        "f:9 on the entry history with n = 0",
    );
    // A fault that cannot happen.
    let never = format!("{mark}  ⊤ ▷ t : ? n > 255\n  t.true ▷ fault \"never\"\n");
    accepted(
        F_ONCE,
        &code(&never),
        &[("f(1) with [mark -> done]", "done ok")],
    );
}

/// [PL4]: a fault in a contingency reaches the boundary around it.
#[test]
fn pl4_a_contingency_can_fault() {
    let code = |inner: &str| {
        let work = format!(
            "  ⊤ ▷ c : boundary {{
    ⊤ ▷ d : Δ risk(n) ▸ ok │ late
  }} contingency (k: string) {{
{inner}    ⊤ ▷ escalate
  }}"
        );
        bounded(&work, "  ⊤ ▷ a : Δ mark(1) ▸ done\n  ⊤ ▷ escalate", "")
    };
    accepted(
        F_ONCE,
        &code("    ⊤ ▷ u : Δ undo(1) ▸ done\n"),
        &[(
            "f(1) with [risk -> fault \"x\"; undo -> done; mark -> done]",
            "faulted \"x\"",
        )],
    );
    let run = "f(1) with [risk -> fault \"x\"; mark -> done; mark -> done]";
    refused(
        F_ONCE,
        &code("    ⊤ ▷ u : Δ mark(1) ▸ done\n"),
        (run, "faulted \"x\""),
        "f:10 on history [u.done] with n = 0",
    );
}

/// A named boundary with `mark` where the arguments say.
fn named(in_work: &str, in_contingency: &str, end: &str) -> String {
    let after = "⊤ ▷ z : Δ mark(9) ▸ done\n⊤ ▷ ■ ok";
    format!(
        "boundary guard(n: u8) {{
{in_work}  ⊤ ▷ d : Δ risk(n) ▸ ok │ late
  ⊤ ▷ terminate
}} contingency (m: string) {{
{in_contingency}  ⊤ ▷ {end}
}}
{}",
        f(&format!("⊤ ▷ supervise guard(n)\n{after}"))
    )
}

/// [PL4]: what is after `supervise` goes on in the states in which the work or
/// the contingency ends.
#[test]
fn pl4_a_named_boundary_has_a_summary() {
    let mark = "  ⊤ ▷ a : Δ mark(1) ▸ done\n";
    let undo = "  ⊤ ▷ a : Δ undo(1) ▸ done\n";
    let fault = "risk -> fault \"x\"";
    accepted(
        F_ONCE,
        &named("", undo, "terminate"),
        &[
            ("f(1) with [risk -> ok; mark -> done]", "done ok"),
            (
                &format!("f(1) with [{fault}; undo -> done; mark -> done]"),
                "done ok",
            ),
        ],
    );
    let run = "f(1) with [mark -> done; risk -> ok; mark -> done]";
    refused(
        F_ONCE,
        &named(mark, undo, "terminate"),
        (run, "done ok"),
        "f:11 on the entry history with n = 0",
    );
    let run = format!("f(1) with [{fault}; mark -> done; mark -> done]");
    refused(
        F_ONCE,
        &named("", mark, "terminate"),
        (&run, "done ok"),
        "f:10 on the entry history with n = 0",
    );
    // The contingency begins in the state in which the work faulted.
    let run = format!("f(1) with [mark -> done; {fault}; mark -> done]");
    let twice = named(mark, mark, "terminate").replace("Δ mark(9)", "Δ undo(9)");
    let run = run.replace("]", "; undo -> done]");
    let at = "guard contingency:6 on the entry history";
    let way = refused(F_ONCE, &twice, (&run, "done ok"), at);
    assert_eq!(
        way,
        "(`f`:14 supervises `guard` in the state `fresh`, and its contingency begins in the state `spent` on the entry history with n = 0)"
    );
    // A contingency that faults does not go on, so `mark` comes once.
    accepted(
        F_ONCE,
        &named("", mark, "escalate"),
        &[
            (
                &format!("f(1) with [{fault}; mark -> done]"),
                "faulted \"x\"",
            ),
            ("f(1) with [risk -> ok; mark -> done]", "done ok"),
        ],
    );
}

/// [PL2], [PL4]: the fault of a named boundary, silent or not, comes to the
/// contingency around it.
#[test]
fn pl4_a_named_boundary_can_fault() {
    let mark = "  ⊤ ▷ a : Δ mark(1) ▸ done\n";
    let around = |guard: String, before: &str| {
        let (declared, _) = guard.split_once("control f").expect("the boundary");
        let work = format!("{before}  ⊤ ▷ supervise guard(n)");
        format!(
            "{declared}{}",
            bounded(&work, &format!("{mark}  ⊤ ▷ escalate"), "")
        )
    };
    let fault = "risk -> fault \"x\"";
    let silent = |before: &str| around(named("", "", "escalate"), before);
    accepted(
        F_ONCE,
        &silent(""),
        &[(
            &format!("f(1) with [{fault}; mark -> done]"),
            "faulted \"x\"",
        )],
    );
    let run = format!("f(1) with [mark -> done; {fault}; mark -> done]");
    refused(
        F_ONCE,
        &silent(&mark.replace("a : ", "c : ")),
        (&run, "faulted \"x\""),
        "f:12 on history [b.done, c.done] with n = 0",
    );
    let run = format!("f(1) with [{fault}; mark -> done; mark -> done]");
    refused(
        F_ONCE,
        &around(named("", mark, "escalate"), ""),
        (&run, "faulted \"x\""),
        "f:12 on history [b.done] with n = 0",
    );
}

/// [PL6]: a defined control may complete in another state than it began in,
/// and it is asked there.
#[test]
fn pl6_a_control_completes_in_the_state_of_its_end() {
    let code = |line: &str| {
        format!(
            "{MARKS_AT_0}{}
policy p {{ fresh {{ mark ▸ done → spent }} spent {{ {line} }} }}",
            f("⊤ ▷ d : Δ g(n) ▸ marked │ not\n⊤ ▷ ■ ok")
        )
    };
    let force = "require f satisfies p";
    let run = "f(0) with [mark -> done]";
    accepted(
        force,
        &code("g ▸ marked → spent │ not → ⊥"),
        &[(run, "done ok"), ("f(1)", "done ok")],
    );
    refused(
        force,
        &code("g ▸ marked → ⊥ │ not → spent"),
        (run, "done ok"),
        "f:7 on history [d.marked] with n = 0",
    );
    refused(
        force,
        &code("g → ⊥"),
        (run, "done ok"),
        "f:7 on history [d.marked] with n = 0",
    );
    // In the state in which it begins, the line that forbids it is asked
    // before the control runs.
    let begins = code("").replace("fresh { mark", "fresh { g → ⊥ mark");
    refused(
        force,
        &begins,
        (run, "done ok"),
        "f:7 on the entry history with n = 0",
    );
}

/// [PL6]: an exit of the control that the policy is required of is asked, and
/// that of a control that it calls is not.
#[test]
fn pl6_an_exit_is_asked_of_the_state() {
    let code = |lines: &str| {
        format!(
            "{MARKS_AT_0}{}
policy p {{ none {{ mark ▸ done → some {lines} }} some {{}} }}",
            f("⊤ ▷ d : Δ g(n) ▸ marked │ not
d.not ▷ ■ no
⊤ ▷ ■ ok")
        )
    };
    let force = "require f satisfies p";
    let marked = ("f(0) with [mark -> done]", "done ok");
    accepted(force, &code("■ ok → ⊥"), &[marked, ("f(1)", "done no")]);
    refused(
        force,
        &code("■ no → ⊥"),
        ("f(1)", "done no"),
        "f:8 on history [d.not] with n = 0",
    );
    refused(
        force,
        &code("■ → ⊥"),
        ("f(1)", "done no"),
        "f:8 on history [d.not] with n = 0",
    );
    let g = "require g satisfies p";
    let exits = code("■ not → ⊥");
    let run = ("g(1)", "done not");
    refused(g, &exits, run, "g:5 on history [t.false] with n = 1");
    accepted(g, &code("■ marked → ⊥"), &[marked, ("g(1)", "done not")]);
}

/// [PL6]: an end that is no exit is asked nothing.
#[test]
fn pl6_a_fault_leaves_nothing_owed() {
    let code = |end: &str| {
        format!(
            "{}\npolicy p {{ none {{ mark ▸ done → some ■ → ⊥ }} some {{}} }}",
            f(&format!(
                "⊤ ▷ t : ? n = 0\nt.true ▷ {end}\n⊤ ▷ m : Δ mark(1) ▸ done\n⊤ ▷ ■ ok"
            ))
        )
    };
    let force = "require f satisfies p";
    let marked = ("f(1) with [mark -> done]", "done ok");
    accepted(
        force,
        &code("fault \"none\""),
        &[marked, ("f(0)", "faulted \"none\"")],
    );
    refused(
        force,
        &code("■ no"),
        ("f(0)", "done no"),
        "f:3 on history [t.true] with n = 0",
    );
}

/// [PL6]: a line `uses ε → ⊥` forbids each operation of the host with this
/// effect, and the refusal says which line it was.
#[test]
fn pl6_an_effect_is_forbidden_under_a_control() {
    let code = |calls: &str| {
        format!(
            "{MARKS_AT_0}{}
policy p {{ on {{ uses net → ⊥ }} }}",
            f(&format!("{calls}\n⊤ ▷ ■ ok"))
        )
    };
    let force = "require f satisfies p";
    let run = "f(0) with [mark -> done]";
    accepted(
        force,
        &code("⊤ ▷ d : Δ g(n) ▸ marked │ not"),
        &[(run, "done ok")],
    );
    let run = ("f(1) with [ping -> ok]", "done ok");
    refused(
        force,
        &code("⊤ ▷ d : Δ ping(n) ▸ ok │ late"),
        run,
        "f:7 on the entry history with n = 0",
    );
}

/// Each policy of a control is checked, and each control of which one is
/// required.
#[test]
fn each_policy_in_force_is_checked() {
    let code = |guard: &str| {
        f(&format!(
            "⊤ ▷ d : Δ ping(n) ▸ ok │ late
d.ok ▷ a : Δ mark(1) ▸ done
{guard} ▷ b : Δ mark(2) ▸ done
⊤ ▷ ■ ok"
        ))
    };
    let both = "require f satisfies opens, once";
    accepted(
        F_OPENS,
        &code("d.ok"),
        &[(
            "f(1) with [ping -> ok; mark -> done; mark -> done]",
            "done ok",
        )],
    );
    let run = (
        "f(1) with [ping -> ok; mark -> done; mark -> done]",
        "done ok",
    );
    refused(
        both,
        &code("d.ok"),
        run,
        "f:4 on history [d.ok, a.done] with n = 0",
    );
    let run = ("f(1) with [ping -> late; mark -> done]", "done ok");
    refused(
        both,
        &code("d.late"),
        run,
        "f:4 on history [d.late] with n = 0",
    );
    accepted(F_ONCE, &code("d.late"), &[run]);
}

/// `check_each` gives the verdict on a policy to the control that it is
/// required of, and none where a body under it is refused by itself.
#[test]
fn check_each_judges_the_control_that_the_policy_is_required_of() {
    let each = |code: &str| {
        let force = "require f satisfies once\nrequire h satisfies once";
        let program = load(&program(force, code)).expect("reads");
        let verdicts = check::check_each(&program).expect("the verdicts");
        let said = |(name, error): (String, Option<Error>)| {
            let clause = error.map_or("accepted".to_string(), |error| {
                format!("{} {}", error.clause, error.control)
            });
            format!("{name}: {clause}")
        };
        verdicts.into_iter().map(said).collect::<Vec<_>>()
    };
    let code = |mark: &str| {
        format!(
            "control g(n: u8) ■ {{ok}} uses log
  ⊤ ▷ a : Δ mark(n{mark}) ▸ done
  ⊤ ▷ ■ ok
{}
control h(n: u8) ■ {{ok}} uses log
  ⊤ ▷ a : Δ g(1) ▸ ok
  ⊤ ▷ ■ ok",
            f("⊤ ▷ a : Δ mark(1) ▸ done\n⊤ ▷ d : Δ g(2) ▸ ok\n⊤ ▷ ■ ok")
        )
    };
    assert_eq!(each(&code("")), ["g: accepted", "f: PL6 g", "h: accepted"]);
    // `n + 1` may not fit, so `g` is refused, and what it does is not known.
    let refused = each(&code(" + 1"));
    assert_eq!(refused, ["g: P5 g", "f: accepted", "h: accepted"]);
    // What the kernel read of a refused body is nothing to the next one.
    let after = |first: &str| {
        format!(
            "control g(n: u8, k: u8) ■ {{ok}} uses log
  ⊤ ▷ t : ? n > 3 ∧ k > n
  t.true ▷ a : Δ mark({first}) ▸ done
  ⊤ ▷ ■ ok
{}
control h(n: u8) ■ {{ok}}
  ⊤ ▷ ■ ok",
            f("⊤ ▷ a : ? n > 5
a.true ▷ x : Δ mark(n - 6) ▸ done
⊤ ▷ b : ? n < 6
b.true ▷ y : Δ mark(n + 1) ▸ done
⊤ ▷ ■ ok")
        )
    };
    let accepted = ["g: accepted", "f: accepted", "h: accepted"];
    assert_eq!(each(&after("k - n")), accepted);
    let refused = each(&after("k + n"));
    assert_eq!(refused, ["g: P5 g", "f: accepted", "h: accepted"]);
}

/// The rules for tasks are not written yet ([PL5]): a statement that needs
/// them is refused by its name, where it stands in a body that is walked.
#[test]
fn pl5_a_task_under_a_policy_is_refused_by_name() {
    let jobs = "async control job() ■ {ok} uses log\n  ⊤ ▷ m : Δ mark(1) ▸ done\n  ⊤ ▷ ■ ok\n";
    let set = "⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()\n";
    let drain = "⊤ ▷ l : ↻ go() {
  ⊤ ▷ d : Δ await next(jobs) ▸ ok │ empty
  d.ok ▷ ↑ go()
  ⊤ ▷ □ out
} ▸ out
";
    let guard = "async boundary guard(n: u8) {
  ⊤ ▷ d : Δ await job() ▸ ok
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
";
    for (head, more, statements, line) in [
        (
            "async control",
            "",
            "⊤ ▷ d : Δ await job() ▸ ok\n".to_string(),
            5,
        ),
        (
            "async control",
            "",
            "⊤ ▷ kept := capture await job()\n⊤ ▷ d : Δ outcome(kept) ▸ ok\n".to_string(),
            5,
        ),
        ("control", "", "⊤ ▷ d : Δ run job() ▸ ok\n".to_string(), 5),
        (
            "async control",
            "",
            format!("{set}⊤ ▷ spawn job() into jobs\n{drain}"),
            6,
        ),
        (
            "async control",
            "",
            format!("{set}⊤ ▷ cancel jobs\n{drain}"),
            6,
        ),
        ("async control", "", format!("{set}{drain}"), 7),
        (
            "async control",
            guard,
            "⊤ ▷ supervise guard(1)\n".to_string(),
            11,
        ),
    ] {
        let code = format!(
            "{jobs}{more}{}",
            f(&format!("{statements}⊤ ▷ ■ ok")).replacen("control", head, 1)
        );
        let why = format!(
            "f:{line}: the policy `once` of `f` is checked here, and the checker has no rule for tasks under a policy yet [PL5]"
        );
        verdict("", &code).unwrap_or_else(|error| panic!("{error}\n{code}"));
        let error = verdict(F_ONCE, &code).expect_err(&code);
        assert_eq!(error.to_string(), why, "{code}");
    }
}

/// [PL2]: a body is not silent where a task in it runs what the policy has a
/// line for, in whichever way the task is begun. Here `f` calls `h`, which
/// runs `g`, and the task is in `g`. No statement of `f` is one of the tasks.
#[test]
fn pl2_what_a_task_runs_is_not_silent() {
    let set = "  ⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()\n";
    let drain = "  ⊤ ▷ l : ↻ go() {
    ⊤ ▷ d : Δ await next(jobs) ▸ ok │ empty
    d.ok ▷ ↑ go()
    ⊤ ▷ □ out
  } ▸ out
";
    for task in [
        "  ⊤ ▷ a : Δ await tick(1) ▸ ok │ cancelled\n".to_string(),
        "  ⊤ ▷ a : Δ await job() ▸ ok\n".to_string(),
        "  ⊤ ▷ a : Δ await first { b : tick(1) ▸ ok } ▸ cancelled\n".to_string(),
        format!("{set}  ⊤ ▷ spawn job() into jobs\n{drain}"),
        "  ⊤ ▷ supervise guard()\n".to_string(),
    ] {
        let code = format!(
            "extern async control tick(n: u8) ■ {{ok │ cancelled}} uses net
extern async control tock(n: u8) ■ {{ok │ cancelled}} uses net
async control job() ■ {{ok}} uses net
  ⊤ ▷ a : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
async boundary guard() {{
  ⊤ ▷ a : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ terminate
}} contingency (m: string) {{
  ⊤ ▷ terminate
}}
async control g() ■ {{ok}} uses net
{task}  ⊤ ▷ ■ ok
control h() ■ {{ok}} uses net
  ⊤ ▷ a : Δ run g() ▸ ok
  ⊤ ▷ ■ ok
{}
policy no_tick {{ one {{ tick → ⊥ }} }}
policy no_tock {{ one {{ tock → ⊥ }} }}",
            f("⊤ ▷ a : Δ h() ▸ ok\n⊤ ▷ ■ ok")
        );
        let ticks = "require f satisfies no_tick";
        let said = runs(ticks, &code, "f(1)", "stuck X11 E-Begin");
        assert_eq!(
            said,
            ["`tick` begins in the state `one` of the policy `no_tick` of `f`, which forbids it"]
        );
        let Err(error) = verdict(ticks, &code) else {
            panic!("accepted though it must not be:\n{code}");
        };
        assert_eq!(
            (error.clause, error.control.as_str()),
            ("PL5", "h"),
            "{code}"
        );
        let ends = [("f(1) with [tick -> ok]", "done ok")];
        accepted("require f satisfies no_tock", &code, &ends);
    }
}

/// [PL2]: so it is where a body begins the task and faults before it takes a
/// member out of the set. Nothing but the `spawn` names what runs there.
#[test]
fn pl2_a_task_that_nothing_waits_for_is_not_silent() {
    let code = "\
extern async control tick(n: u8) ■ {ok │ cancelled} uses net
extern async control tock(n: u8) ■ {ok │ cancelled} uses net
async control job() ■ {ok} uses net
  ⊤ ▷ a : Δ await tick(1) ▸ ok │ cancelled
  ⊤ ▷ ■ ok
async control g() ■ {ok} faults uses net
  ⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
  ⊤ ▷ spawn job() into jobs
  ⊤ ▷ a : Δ await tock(1) ▸ ok │ cancelled
  ⊤ ▷ fault \"stop\"
control h() ■ {ok} faults uses net
  ⊤ ▷ a : Δ run g() ▸ ok
  ⊤ ▷ ■ ok
control f() ■ {ok} faults uses net
  ⊤ ▷ a : Δ h() ▸ ok
  ⊤ ▷ ■ ok
policy no_tick { one { tick → ⊥ } }
policy no_ping { one { ping → ⊥ } }";
    let ticks = "require f satisfies no_tick";
    let said = runs(ticks, code, "f()", "stuck X11 E-Begin");
    assert_eq!(
        said,
        ["`tick` begins in the state `one` of the policy `no_tick` of `f`, which forbids it"]
    );
    let Err(error) = verdict(ticks, code) else {
        panic!("accepted though it must not be:\n{code}");
    };
    assert_eq!((error.clause, error.control.as_str()), ("PL5", "h"));
    accepted("require f satisfies no_ping", code, &[]);
}

/// The way there goes through the work of a named boundary too.
#[test]
fn the_way_to_a_refusal_is_told() {
    let code = format!(
        "{MARKS_AT_0}boundary guard(n: u8) {{
  ⊤ ▷ d : Δ g(n) ▸ marked │ not
  ⊤ ▷ terminate
}} contingency (m: string) {{
  ⊤ ▷ terminate
}}
{}",
        f("⊤ ▷ t : ? n < 7\nt.true ▷ m : Δ mark(1) ▸ done\n⊤ ▷ supervise guard(n)\n⊤ ▷ ■ ok")
    );
    let run = ("f(0) with [mark -> done; mark -> done]", "done ok");
    let way = refused(F_ONCE, &code, run, "g:3 on history [t.true] with n = 0");
    let steps = [
        "(`f`:19 supervises `guard` in the state `spent` on history [t.true, m.done] with n = 0",
        "`guard`:11 calls `g` in the state `spent` on the entry history with n = 0)",
    ];
    assert_eq!(way.split("; ").collect::<Vec<_>>(), steps);
}

/// An edit of a file of an application: the changes, and what is added at the
/// end.
type Edit<'e> = (&'e str, &'e [(&'e str, &'e str)], &'e str);

/// The verdict on an application whose files are changed so.
fn application(entry: &str, edits: &[Edit]) -> Result<CheckedProgram, Error> {
    let read = surface::elaborate_with_files(entry, &mut |path| {
        let mut source = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        for (_, changes, added) in edits.iter().filter(|(file, ..)| path.ends_with(file)) {
            for (from, to) in *changes {
                assert_eq!(source.matches(from).count(), 1, "{from}");
                source = source.replace(from, to);
            }
            source.push_str(added);
        }
        Ok(source)
    })
    .unwrap_or_else(|error| panic!("{error}"));
    check::check(&read.resolve().unwrap_or_else(|error| panic!("{error}")))
}

/// The block of `docs/v2/policies.md` with the policy `name`.
fn on_the_page(name: &str) -> String {
    let page = include_str!("../../docs/v2/policies.md");
    let blocks = page.split("```text\n").skip(1);
    let mut blocks = blocks.map(|rest| rest.split("```").next().expect("a block"));
    let block = blocks.find(|block| block.contains(&format!("policy {name}\n")));
    format!("\n{}", block.expect("the policy is on the page"))
}

/// Policy 1 of the page holds for the settings server, and the change that it
/// would catch is refused.
#[test]
fn the_settings_file_is_not_replaced_unless_it_was_read() {
    let policy = on_the_page("reads_before_replacing");
    let require = "
require set satisfies json_file.reads_before_replacing
require remove satisfies json_file.reads_before_replacing
";
    let settings = |changes: &[(&str, &str)]| {
        application(
            "applications/settings/settings.rails",
            &[
                ("json_file.rails", &[], &policy),
                ("settings.rails", changes, require),
            ],
        )
    };
    settings(&[]).unwrap_or_else(|error| panic!("{error}"));
    // A file that could not be read is taken for one that is not there.
    let error = settings(&[(
        "read_failed {message} → storage_failed {message}",
        "read_failed           → loaded {∅}",
    )])
    .expect_err("the next edit replaces every setting with one");
    let says = "json_file.replace:42: `file_replace` may begin in the state `unread` of the policy `reads_before_replacing` of `set`, which forbids it (`set`:28 calls `replace` in the state `unread` on history [load.loaded, insert.replaced]) [PL6] — on history [json_encode.encoded] with byte_limit = 0";
    assert_eq!(error.to_string(), says);
}

/// Policy 6 of the page holds for the server of the queue.
#[test]
fn no_log_file_is_removed_after_one_that_stayed() {
    let policy = on_the_page("stops_at_the_first_refusal");
    let retire = |changes: &[(&str, &str)]| {
        application(
            "applications/beanstalkd/log_retire.rails",
            &[("log_retire.rails", changes, &policy)],
        )
    };
    retire(&[]).unwrap_or_else(|error| panic!("{error}"));
    let error = retire(&[("└ failed → ■ failed {number, count}", "└ failed")])
        .expect_err("the loop goes on after a refusal");
    let says = "retire:23: `queue_retire` may begin in the state `refused` of the policy `stops_at_the_first_refusal` of `retire`, which forbids it [PL6]";
    let said = error.to_string();
    assert_eq!(said.split(" — ").next(), Some(says));
}

/// Policy 7 of the page holds and is refused, and the program that the page
/// describes in its place is accepted.
#[test]
fn a_flag_that_says_what_the_state_says_is_not_seen() {
    let policy = on_the_page("names_after_contents");
    let settle = |changes: &[(&str, &str)]| {
        application(
            "applications/beanstalkd/log_sync.rails",
            &[("log_sync.rails", changes, &policy)],
        )
    };
    let error = settle(&[]).expect_err("nothing ties `ok` to the state");
    let says = "settle:61: `queue_directory_sync` may begin in the state `doubtful` of the policy `names_after_contents` of `settle`, which forbids it [PL6] — on history [reach.synced, copies.waiting] with current = 0, ok = true, oldest = 0";
    assert_eq!(error.to_string(), says);
    let one_loop = "\
│ ↻ closed(at: u32 := first, ok: bool := true)
│ ║ ? waiting ∧ at < current →
│ ║ ┆ Δ queue_segment_sync(at): synced → ↑ closed(at + 1, ok) │ failed → ↑ closed(at + 1, false)
│ ║ Δ queue_writer_sync(file)
│ ║ ├ synced
│ ║ └ failed → ■ failed
│ ║ ? ok → ■ synced
│ ║ ■ failed
";
    let two_loops = "\
│ ↻ closed(at: u32 := first)
│ ║ ? waiting ∧ at < current →
│ ║ ┆ Δ queue_segment_sync(at): synced → ↑ closed(at + 1) │ failed
│ ║ ┆ from := at + 1
│ ║ ┆ □ broken {from}
│ ║ Δ queue_writer_sync(file): synced → ■ synced │ failed → ■ failed
│ ↻ rest(at: u32 := from)
│ ║ ? at < current →
│ ║ ┆ Δ queue_segment_sync(at): synced │ failed
│ ║ ┆ ↑ rest(at + 1)
│ ║ Δ queue_writer_sync(file): synced │ failed
│ ║ ■ failed
";
    settle(&[(one_loop, two_loops)]).unwrap_or_else(|error| panic!("{error}"));
}

/// Section 7.9: a policy is checked in the instances that run. The abstract
/// instance of a generic control has operations of its type parameter, of
/// which nothing says what they do, and no policy is asked of it.
#[test]
fn a_policy_is_checked_in_the_instances_that_run() {
    let source = |given: &str| {
        format!(
            "\
extern control mark(n: u8) ■ done uses log

extern control undo(n: u8) ■ done uses log

trait step
│ control act(it: &self) ■ done uses log
╵

struct marks {{n: u8}}

struct quiet {{n: u8}}

implement step for marks
│ control act(it: &self) ■ done uses log
│ │ Δ mark(it.n): done
│ │ ■ done
│ ╵
╵

implement step for quiet
│ control act(it: &self) ■ done uses log
│ │ ■ done
│ ╵
╵

control goes<k: step>(it: &k) ■ done uses log
│ Δ it.act(): done
│ Δ undo(1): done
│ ■ done
╵

control main() ■ done uses log
│ it := {given} {{1}}
│ Δ goes(&it): done
│ ■ done
╵

policy marks_first
│ before
│ ├ mark: done → after
│ └ undo → ⊥
│ after
╵

require goes satisfies marks_first
"
        )
    };
    let read = |given: &str| {
        let (program, templates) = load_surface_with_templates(&source(given)).expect("reads");
        (program, templates.expect("the abstract instances"))
    };
    let (program, templates) = read("marks");
    check_with_templates(&program, Some(&templates)).unwrap_or_else(|error| panic!("{error}"));
    assert!(!templates.has_policies_in_force());
    let (program, templates) = read("quiet");
    let Err(error) = check_with_templates(&program, Some(&templates)) else {
        panic!("`quiet` marks nothing");
    };
    let says = "goes⟨quiet⟩:28: `undo` may begin in the state `before` of the policy `marks_first` of `goes⟨quiet⟩`, which forbids it [PL6] — on history [act.done]";
    assert_eq!(error.to_string(), says);
    let end = "┄! run main() with [mark -> done; undo -> done] => done done\n";
    let report = script::check_surface(&format!("{}\n{end}", source("marks")));
    assert_eq!(report.failures, Vec::<String>::new());
    let end = "┄! run main() with [undo -> done] => stuck X11 E-Begin\n";
    let report = script::check_surface(&format!("{}\n{end}", source("quiet")));
    assert_eq!(report.failures, Vec::<String>::new());
}

/// A policy is nothing to compiled code.
#[test]
fn a_policy_leaves_compiled_code_as_it_is() {
    let code = format!(
        "{MARKS_AT_0}{}",
        f("⊤ ▷ kept := capture ping(n)
⊤ ▷ d : Δ outcome(kept) ▸ ok │ late
d.ok ▷ m : Δ mark(1) ▸ done
⊤ ▷ e : Δ g(n) ▸ marked │ not
⊤ ▷ ■ ok")
    );
    let emitted = |force: &str| {
        let program = load(&program(force, &code)).expect("reads");
        codegen::emit_llvm(&program, 64).expect("compiles")
    };
    assert_eq!(
        emitted("require f satisfies once\nrequire g satisfies once"),
        emitted("")
    );
}
