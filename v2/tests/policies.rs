//! Policies (phase 6; section 6.13 of `docs/v2/core.md`): how the core text
//! writes them, and what [W19], [W20] and [W21] ask of one.

use villanelle_v2::typed::{PolicyDef, PolicyEvent, PolicyLine, PolicyRule, PolicyTarget, Program};
use villanelle_v2::{check, closing, expand, resolve, script, text};

/// The operations that the policies of this file speak of.
const HOST: &str = "\
extern resource link on fault release
extern control dial(host: &string) ■ {up {to: link} │ down} faults uses net.open
extern control read(from: &~link) ■ {some {byte: u8} │ closed} faults uses net.read
extern control peek(from: &link) ■ {ready │ quiet} uses net.read
extern control copy_all(from: &~link, to: &~link) ■ {done} uses net.read, net.write
extern control hang_up(which: link) ■ {done} uses net.close
extern control pause(turns: u8) ■ {done} uses clock
extern control probe(at: &link) ■ {done} faults
boundary guard(held: u8) {
  ⊤ ▷ same := held
  ⊤ ▷ terminate
} contingency (why: string) {
  ⊤ ▷ escalate
}
control tick(turns: u8) ■ {ok │ late} uses clock
  ⊤ ▷ p: Δ pause(turns) ▸ done
  ⊤ ▷ ■ ok
control nap(turns: u8) ■ {ok} uses clock
  ⊤ ▷ p: Δ pause(turns) ▸ done
  ⊤ ▷ ■ ok
";

/// The whole program with every form of a line, the first state first.
const EVERY_LINE: &str = "\
pub policy polite {
  closed {
    dial ▸ up → open │ down → closed │ fault → ⊥
    tick ▸ ok → closed │ late → ⊥
    emit ▸ done → open
    uses clock → ⊥
    uses net.read → ⊥
    ■ late → ⊥
  }
  open {
    emit → ⊥
    peek ▸ ready → open │ quiet → closed
    uses net.read → ⊥
    uses console.write → ⊥
    ■ → ⊥
  }
  over { uses net.write → ⊥ uses nothing.has → ⊥ }
}
require tick satisfies polite
";

fn read(source: &str) -> Program {
    let tree = text::parse(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    resolve::resolve(&tree).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// The program is read, and refused by `clause` with `words` in the reason.
fn refused(clause: &str, words: &str, source: &str) {
    let tree = text::parse(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    match resolve::resolve(&tree) {
        Ok(_) => panic!("[{clause}] nothing refuses the program\n{source}"),
        Err(error) => assert!(
            error.clause == clause && error.message.contains(words),
            "[{clause}] {words}: {error}\n{source}"
        ),
    }
}

/// The lines of a state as `event rule`, by the names of the program.
fn lines(program: &Program, policy: &PolicyDef, state: usize) -> Vec<String> {
    let target = |target: &PolicyTarget| match target {
        PolicyTarget::State(id) => policy.states[*id].name.clone(),
        PolicyTarget::Forbidden => "⊥".to_string(),
    };
    let line = |line: &PolicyLine| {
        let event = match line.event {
            PolicyEvent::Emit => "emit".to_string(),
            PolicyEvent::Control(id) => program.controls[id].name.clone(),
            PolicyEvent::Given(id, parameter) => {
                let control = &program.controls[id];
                format!("{}({})", control.name, control.parameters[parameter].name)
            }
        };
        let rule = match &line.rule {
            PolicyRule::Forbidden => "⊥".to_string(),
            PolicyRule::Steps {
                alternatives,
                fault,
            } => {
                let mut all: Vec<String> = alternatives.iter().map(target).collect();
                all.extend(
                    fault
                        .as_ref()
                        .map(|fault| format!("fault {}", target(fault))),
                );
                all.join(", ")
            }
        };
        let effect = line.effect.as_ref().map(|effect| format!(" by {effect}"));
        format!("{event}: {rule}{}", effect.unwrap_or_default())
    };
    policy.states[state].lines.iter().map(line).collect()
}

/// [W19]: each line has the state that every alternative of the contract
/// leads to, in the order of the contract. A line `uses ε → ⊥` stands for the
/// operations of the host with that effect, `emit` among them, that have no
/// line of their own, and for no defined control, whose own operations are
/// seen one by one.
#[test]
fn a_policy_is_read_line_by_line() {
    let program = read(&format!("{HOST}{EVERY_LINE}"));
    let [policy] = &program.policies[..] else {
        panic!("{:?}", program.policies);
    };
    assert!(policy.public && policy.subject.is_none());
    let names: Vec<&str> = policy.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["closed", "open", "over"]);
    assert_eq!(
        lines(&program, policy, 0),
        [
            "dial: open, closed, fault ⊥",
            "tick: closed, ⊥",
            "emit: open",
            "pause: ⊥ by clock",
            "read: ⊥ by net.read",
            "peek: ⊥ by net.read",
            "copy_all: ⊥ by net.read",
        ]
    );
    assert_eq!(
        lines(&program, policy, 1),
        [
            "emit: ⊥",
            "peek: open, closed",
            "read: ⊥ by net.read",
            "copy_all: ⊥ by net.read",
        ]
    );
    assert_eq!(lines(&program, policy, 2), ["copy_all: ⊥ by net.write"]);
    let exits: Vec<(bool, &[String])> = policy
        .states
        .iter()
        .map(|state| (state.no_exit, &state.no_exit_with[..]))
        .collect();
    assert_eq!(
        exits,
        [
            (false, &["late".to_string()][..]),
            (true, &[]),
            (false, &[])
        ]
    );
    let tick = program.control("tick").expect("a control");
    for (id, control) in program.controls.iter().enumerate() {
        let expected: &[usize] = if id == tick { &[0] } else { &[] };
        assert_eq!(control.satisfies, expected, "{}", control.name);
    }
}

/// [W21]: a line names the parameter that the subject is given in, where the
/// operation has more than one of its type, and `uses ε` stands for each
/// parameter in which an operation with this effect is given a resource.
#[test]
fn a_policy_with_a_subject_is_read_by_parameter() {
    let program = read(&format!(
        "{HOST}
policy listens(c: link) {{
  up {{
    read(c) ▸ some → up │ closed → down │ fault → down
    peek(c) ▸ ready → up │ quiet → up
    copy_all(to: c) ▸ done → down
    uses net.write → ⊥
  }}
  down {{
    peek(c) → ⊥
    uses net.read → ⊥
    uses clock → ⊥
  }}
}}
policy waits(c: link) {{ idle {{}} }}
extern resource wire keeps hums
policy hums(w: wire) {{ on {{}} }}
"
    ));
    let listens = &program.policies[0];
    assert_eq!(listens.subject, Some(0));
    assert_eq!(
        lines(&program, listens, 0),
        [
            "read(from): up, down, fault down",
            "peek(from): up, up",
            "copy_all(to): down",
            "copy_all(from): ⊥ by net.write",
        ]
    );
    assert_eq!(
        lines(&program, listens, 1),
        [
            "peek(from): ⊥",
            "read(from): ⊥ by net.read",
            "copy_all(from): ⊥ by net.read",
            "copy_all(to): ⊥ by net.read",
        ]
    );
    let keeps: Vec<&[usize]> = program.resources.iter().map(|r| &r.keeps[..]).collect();
    assert_eq!(keeps, [&[][..], &[2]]);
}

/// The print reads as the same program, and its print is the same text.
#[test]
fn the_print_of_a_policy_reads_as_the_same_one() {
    let source = format!(
        "{HOST}{EVERY_LINE}
policy listens(c: wire) {{
  up {{
    mix(b: c) ▸ done → down
    hum(c) → ⊥
  }}
  down {{}}
}}
policy quiet {{ on {{ hum ▸ done → on }} }}
extern resource wire keeps listens on fault release
extern control mix(a: &wire, b: &~wire) ■ {{done}}
extern control hum(w: &wire) ■ {{done}}
require guarded satisfies quiet, polite
control guarded(policy: u8, require: u8) ■ {{ok │ late}}
  ⊤ ▷ keeps := policy + require
  ⊤ ▷ satisfies: ? keeps = 0
  satisfies.true ▷ ■ late
  ⊤ ▷ ■ ok
control named(n: u8) ■ {{ok}}
  ⊤ ▷ policy: ? n = 0
  policy.true ▷ ■ ok
  ⊤ ▷ require: ? n = 1
  require.true ▷ ■ ok
  ⊤ ▷ ■ ok
"
    );
    let first = text::parse(&source).expect("reads");
    let printed = first.print();
    let second = text::parse(&printed).unwrap_or_else(|error| panic!("{error}\n{printed}"));
    assert_eq!(second.print(), printed);
    let first = resolve::resolve(&first).expect("resolves");
    let second = resolve::resolve(&second).expect("resolves");
    assert_eq!(first.policies, second.policies);
    let keeps = |program: &Program| -> Vec<Vec<usize>> {
        program.resources.iter().map(|r| r.keeps.clone()).collect()
    };
    assert_eq!(keeps(&first), [vec![], vec![1]]);
    assert_eq!(keeps(&second), keeps(&first));
    for program in [&first, &second] {
        let required: Vec<(&str, &[usize])> = program
            .controls
            .iter()
            .filter(|control| !control.satisfies.is_empty())
            .map(|control| (control.name.as_str(), &control.satisfies[..]))
            .collect();
        assert_eq!(required, [("tick", &[0][..]), ("guarded", &[2, 0])]);
    }
}

/// What the reader says where a policy is not written as the grammar has it.
#[test]
fn a_policy_that_is_no_text_is_refused() {
    for (words, source) in [
        ("expected `{` to open the policy", "policy p on {}"),
        ("expected a state of the policy", "policy p { ⊤ {} }"),
        ("expected `{` to open the lines", "policy p { on, off }"),
        (
            "expected the name of an operation",
            "policy p { on { ⊤ → ⊥ } }",
        ),
        ("expected `→ ⊥`", "policy p { on { emit } }"),
        ("expected `⊥` after `→`", "policy p { on { emit → on } }"),
        ("expected `⊥` after `→`", "policy p { on { ■ → on } }"),
        (
            "expected `⊥` after `→`",
            "policy p { on { uses log → on } }",
        ),
        (
            "expected `→` and the state",
            "policy p { on { emit ▸ done } }",
        ),
        (
            "a state of the policy or `⊥`",
            "policy p { on { emit ▸ done → } }",
        ),
        ("a resource type", "policy p(c: &link) { on {} }"),
        ("expected `satisfies`", "require f keeps p"),
        ("expected a policy name", "require f satisfies"),
        (
            "expected a policy name",
            "extern resource r keeps on, fault",
        ),
    ] {
        match text::parse(source) {
            Ok(_) => panic!("{words}: the text reads\n{source}"),
            Err(error) => assert!(error.message.contains(words), "{words}: {error}\n{source}"),
        }
    }
}

/// `HOST` with a policy `p` of one or two states, whose first one has
/// `lines`.
fn with_lines(lines: &str) -> String {
    format!("{HOST}policy p {{ on {{ {lines} }} off {{}} }}\n")
}

#[test]
fn w19_a_policy_names_operations_and_all_their_alternatives() {
    // Each is refused for the one thing that it changes in these.
    for accepted in [
        "peek ▸ ready → on │ quiet → off",
        "dial ▸ up → on │ down → off │ fault → ⊥",
        "peek → ⊥ read → ⊥ uses net.read → ⊥ ■ → ⊥ ■ ok → ⊥",
        "emit → ⊥",
        "tick ▸ ok → off │ late → ⊥",
        "uses nothing.has → ⊥",
    ] {
        read(&with_lines(accepted));
    }
    for (words, lines) in [
        ("`quiet` leads", "peek ▸ ready → on"),
        ("`ready` leads", "peek ▸ quiet → on"),
        (
            "has `ready` twice",
            "peek ▸ ready → on │ quiet → on │ ready → off",
        ),
        (
            "`loud` is no alternative of `peek`",
            "peek ▸ ready → on │ quiet → on │ loud → on",
        ),
        (
            "has `fault`, which its signature does not say",
            "peek ▸ ready → on │ quiet → on │ fault → on",
        ),
        ("where its `fault` leads", "dial ▸ up → on │ down → on"),
        (
            "has `fault` twice",
            "dial ▸ up → on │ down → on │ fault → on │ fault → off",
        ),
        ("`up` is no state of the policy `p`", "emit ▸ done → up"),
        ("two lines for `peek`", "peek → ⊥ peek → ⊥"),
        (
            "two lines for `peek`",
            "peek → ⊥ peek ▸ ready → on │ quiet → on",
        ),
        ("two lines for `emit`", "emit ▸ done → on emit → ⊥"),
        (
            "two lines for `uses clock`",
            "uses clock → ⊥ uses clock → ⊥",
        ),
        ("two lines for `■`", "■ → ⊥ ■ → ⊥"),
        ("two lines for `■ ok`", "■ ok → ⊥ ■ ok → ⊥"),
        ("`knock` is no control of the program", "knock → ⊥"),
        ("`push` is no control of the program", "push → ⊥"),
        ("`guard` is a named boundary", "guard → ⊥"),
        ("a control of a capability", "iterator⟨u8⟩.next → ⊥"),
    ] {
        refused("W19", words, &with_lines(lines));
    }
    refused("W19", "has no state", "policy p {}");
    refused("W19", "two states `on`", "policy p { on {} off {} on {} }");
    refused(
        "C1",
        "policy `p` is declared twice",
        "policy p { on {} } policy p { on {} }",
    );
}

/// A control named `emit` stands before the built-in operation, as in a
/// decision.
#[test]
fn a_control_named_emit_is_the_event() {
    let program = read(
        "control emit(n: u8) ■ {ok}\n  ⊤ ▷ ■ ok\n\
         policy p { on { emit ▸ ok → on } off { uses console.write → ⊥ } }\n",
    );
    let policy = &program.policies[0];
    assert_eq!(policy.states[0].lines[0].event, PolicyEvent::Control(0));
    assert_eq!(policy.states[1].lines[0].event, PolicyEvent::Emit);
}

#[test]
fn w20_a_policy_is_required_of_a_control_that_the_program_defines() {
    let program = |rest: &str| {
        format!(
            "{HOST}policy p {{ on {{ ■ late → ⊥ }} }}\npolicy q {{ on {{}} }}\n\
             policy s(c: link) {{ on {{}} }}\n\
             control other(n: u8) ■ {{ok}}\n  ⊤ ▷ ■ ok\n{rest}\n"
        )
    };
    let read = read(&program(
        "require tick satisfies p, q require other satisfies q",
    ));
    let of = |name: &str| read.controls[read.control(name).unwrap()].satisfies.clone();
    assert_eq!((of("tick"), of("other")), (vec![0, 1], vec![1]));
    for (words, rest) in [
        (
            "`pause` is no control that the program defines",
            "require pause satisfies q",
        ),
        (
            "`emit` is no control that the program defines",
            "require emit satisfies q",
        ),
        (
            "`guard` is no control that the program defines",
            "require guard satisfies q",
        ),
        (
            "`r` is no policy of the program",
            "require tick satisfies r",
        ),
        ("the policy `s` has a subject", "require tick satisfies s"),
        ("is required of `tick` twice", "require tick satisfies q, q"),
        (
            "is required of `tick` twice",
            "require tick satisfies q require tick satisfies p, q",
        ),
        (
            "the exit `late`, which `other` does not have",
            "require other satisfies p",
        ),
    ] {
        refused("W20", words, &program(rest));
    }
}

#[test]
fn w21_a_policy_with_a_subject_speaks_of_one_resource() {
    let program =
        |lines: &str| format!("{HOST}policy p(c: link) {{ on {{ {lines} }} off {{}} }}\n");
    for accepted in [
        // By value and exclusively, an operation may change the state.
        "hang_up(c) ▸ done → off",
        "read(c) ▸ some → on │ closed → off │ fault → off",
        // A shared borrow is enough to stay, and to be forbidden.
        "peek(c) ▸ ready → on │ quiet → ⊥",
        "peek(c) → ⊥",
        "copy_all(from: c) → ⊥ copy_all(to: c) ▸ done → off",
    ] {
        read(&program(accepted));
    }
    for (words, lines) in [
        (
            "`peek` leads to another state and has only a shared borrow",
            "peek(c) ▸ ready → on │ quiet → off",
        ),
        (
            "`probe` leads to another state and has only a shared borrow",
            "probe(c) ▸ done → on │ fault → off",
        ),
        ("`peek` is written without it", "peek → ⊥"),
        ("`d` is not the subject", "peek(d) → ⊥"),
        (
            "`pause` has no parameter of the type `link`",
            "pause(c) → ⊥",
        ),
        ("`emit` has no parameter of the type `link`", "emit(c) → ⊥"),
        ("`copy_all` has more than one parameter", "copy_all(c) → ⊥"),
        (
            "no parameter `into` of the type `link`",
            "copy_all(into: c) → ⊥",
        ),
        (
            "no parameter `turns` of the type `link`",
            "pause(turns: c) → ⊥",
        ),
        ("speaks of the exits of a control", "■ → ⊥"),
        ("speaks of the exits of a control", "■ ok → ⊥"),
    ] {
        refused("W21", words, &program(lines));
    }
    refused(
        "W19",
        "two lines for `copy_all`",
        &program("copy_all(to: c) → ⊥ copy_all(to: c) → ⊥"),
    );
    for (words, rest) in [
        ("which is no resource", "policy p(c: wire) { on {} }"),
        ("which is no resource", "policy p(c: string) { on {} }"),
        ("the policy `p` has none", "policy p { on { peek(c) → ⊥ } }"),
        (
            "`peek` has no parameter of the type `wire`",
            "extern resource wire policy p(c: wire) { on { peek(c) → ⊥ } }",
        ),
        (
            "`p` is no policy of the program",
            "extern resource wire keeps p",
        ),
        (
            "has no subject of the type `wire`",
            "extern resource wire keeps p policy p { on {} }",
        ),
        (
            "has no subject of the type `wire`",
            "extern resource wire keeps p policy p(c: link) { on {} }",
        ),
        (
            "keeps the policy `p` twice",
            "extern resource wire keeps p, p policy p(c: wire) { on {} }",
        ),
    ] {
        refused("W21", words, &format!("{HOST}{rest}\n"));
    }
}

/// [W19], section 4.3: a control with callable parameters runs as its
/// closed instances, and a line for the control is one for each of them.
/// What is required of it is required of them.
#[test]
fn a_line_stands_for_each_closed_instance() {
    let program = read(
        "function twice(n: u8) : u8 := n + n
control apply(n: u8, f: (u8) → u8) ■ {ok}
  ⊤ ▷ m := f(n)
  ⊤ ▷ ■ ok
control main() ■ {ok}
  ⊤ ▷ a: Δ apply(1, twice) ▸ ok
  ⊤ ▷ b: Δ apply(1, x ↦ x) ▸ ok
  ⊤ ▷ ■ ok
policy p { on { apply ▸ ok → off } off { apply → ⊥ } }
require main satisfies p
require apply satisfies p
",
    );
    let closed = closing::closed(&program);
    let instances: Vec<usize> = (0..closed.controls.len())
        .filter(|&id| closed.controls[id].name.starts_with("apply{"))
        .collect();
    assert_eq!(instances.len(), 2);
    let policy = &closed.policies[0];
    for &id in &instances {
        assert_eq!(closed.controls[id].satisfies, [0]);
        let rule = |state| &policy.line(state, PolicyEvent::Control(id)).unwrap().rule;
        assert_eq!(
            *rule(0),
            PolicyRule::Steps {
                alternatives: vec![PolicyTarget::State(1)],
                fault: None
            }
        );
        assert_eq!(*rule(1), PolicyRule::Forbidden);
    }
}

/// Theorem 4: the expanded program has no policies.
#[test]
fn an_expanded_program_has_no_policy() {
    let source = format!(
        "{HOST}{EVERY_LINE}extern resource wire keeps hums\npolicy hums(w: wire) {{ on {{}} }}\n"
    );
    let tree = text::parse(&source).expect("reads");
    let expanded = expand::expand(&tree).expect("expands");
    let resolved = resolve::resolve(&expanded).expect("resolves");
    assert!(resolved.policies.is_empty() && !resolved.has_policies_in_force());
    assert!(read(&source).has_policies_in_force());
}

/// The checker has no rule for the policy of a resource yet, nor for tasks
/// under a policy, and refuses a program that needs one by its name. The oracle
/// holds both (`policy_runs.rs`).
#[test]
fn a_policy_without_a_rule_is_refused_by_name() {
    let kept = "`wire` keeps the policy `p`, and the checker has no rule for the policies of resources yet";
    let tasks = "the policy `p` of `f` is checked here, and the checker has no rule for tasks under a policy yet";
    let in_task = |form: &str| {
        format!(
            "async control job() ■ {{ok}}
  ⊤ ▷ ■ ok
{form}
policy p {{ on {{}} }}
require f satisfies p"
        )
    };
    for (clause, refusal, rest) in [
        (
            "PL7",
            kept,
            "policy p(w: wire) { on {} } extern resource wire keeps p".to_string(),
        ),
        (
            "PL5",
            tasks,
            in_task("async control f() ■ {ok}\n  ⊤ ▷ d : Δ await job() ▸ ok\n  ⊤ ▷ ■ ok"),
        ),
        (
            "PL5",
            tasks,
            in_task("control f() ■ {ok}\n  ⊤ ▷ d : Δ run job() ▸ ok\n  ⊤ ▷ ■ ok"),
        ),
    ] {
        let program = read(&format!("{HOST}{rest}\n"));
        assert!(program.has_policies_in_force(), "{rest}");
        let error = check::check(&program).expect_err("no rule");
        assert_eq!((error.clause, error.message.as_str()), (clause, refusal));
        let error = match check::check_each(&program) {
            Err(error) => error,
            Ok(verdicts) => {
                let refused = verdicts.into_iter().find(|(name, _)| name == "f");
                refused.and_then(|(_, error)| error).expect("a verdict")
            }
        };
        assert_eq!((error.clause, error.message.as_str()), (clause, refusal));
    }
}

/// A policy that nothing requires or keeps asks nothing.
#[test]
fn a_policy_that_is_not_in_force_asks_nothing() {
    let idle = "control main() ■ {ok}\n  ⊤ ▷ ■ ok\npolicy p { on { ■ → ⊥ } }\n";
    check::check(&read(idle)).expect("nothing requires the policy");
    let directive = "//! run main() => done ok\n";
    let report = script::check(&format!("{idle}{directive}"));
    assert_eq!(report.failures, Vec::<String>::new());
    let in_force = format!("{idle}require main satisfies p\n");
    let error = check::check(&read(&in_force)).expect_err("a policy in force");
    assert_eq!((error.clause, error.line), ("PL6", 2), "{error}");
    let report = script::check(&format!("{in_force}//! run main() => stuck X11 E-Settle\n"));
    assert_eq!(report.failures, Vec::<String>::new());
}
