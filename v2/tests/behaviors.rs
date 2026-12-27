//! Behaviors ([W22] of `docs/v2/core.md`): how the core text writes them, and
//! what the clause asks of one. `tests/behavior_runs.rs` has what they mean.

use villanelle_v2::typed::{PolicyEvent, PolicyRule, PolicyTarget, Program};
use villanelle_v2::{resolve, text};

const HOST: &str = "\
extern control next(n: u8) ■ {ok │ late} faults uses clock
extern control ping(n: u8) ■ {ok │ late} faults uses net.ping
extern control mark(n: u8) ■ {done} uses log
boundary guard(held: u8) {
  ⊤ ▷ same := held
  ⊤ ▷ terminate
} contingency (why: string) {
  ⊤ ▷ escalate
}
async control job(n: u8) ■ {ok │ no}
  ⊤ ▷ ■ ok
control tick(turns: u8) ■ {ok │ late}
  ⊤ ▷ ■ ok
";

/// Every form of a line. An operation of the host has the name `next` here.
const EVERY_LINE: &str = "\
behavior tick {
    fresh {
        ping ▸ ok → used │ fault → over
        emit ▸ done → fresh
        next ▸ late → used
        next job ▸ ok → used │ empty → fresh
        spawn job → used
        cancel job → over
        ■ ok
    }
    used {
        ■ late
        ■ ok
    }
    over {}
}
";

fn read(source: &str) -> Program {
    let tree = text::parse(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    resolve::resolve(&tree).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// The program is read, and refused by [W22] with `words` in the reason.
#[track_caller]
fn refused(words: &str, behavior: &str) {
    let source = format!("{HOST}{behavior}");
    let tree = text::parse(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    match resolve::resolve(&tree) {
        Ok(_) => panic!("nothing refuses the program\n{behavior}"),
        Err(error) => assert!(
            error.clause == "W22" && error.message.contains(words),
            "{words}: {error}\n{behavior}"
        ),
    }
}

/// [W22]: a line leads each way that it lists to a state, and what it does not
/// list is forbidden: a way to complete, the fault of an operation that can
/// fault, an exit.
#[test]
fn a_behavior_is_read_line_by_line() {
    let program = read(&format!("{HOST}{EVERY_LINE}"));
    let id = program.control("tick").expect("the control");
    let behavior = &program.policies[program.controls[id].behavior.expect("its behavior")];
    assert!(behavior.is_behavior && behavior.name == "tick");
    let names: Vec<&str> = behavior.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["fresh", "used", "over"]);
    let [next, ping] = ["next", "ping"].map(|name| program.control(name).expect("a control"));
    let job = program.control("job").expect("the member");
    let target = |target: &PolicyTarget| match target {
        PolicyTarget::State(id) => names[*id],
        PolicyTarget::Forbidden => "⊥",
    };
    let lines: Vec<(PolicyEvent, Vec<&str>, Option<&str>)> = behavior.states[0]
        .lines
        .iter()
        .map(|line| match &line.rule {
            PolicyRule::Forbidden => panic!("a behavior lists what may happen"),
            PolicyRule::Steps {
                alternatives,
                fault,
            } => {
                let all = alternatives.iter().map(target).collect();
                (line.event, all, fault.as_ref().map(target))
            }
        })
        .collect();
    assert_eq!(
        lines,
        [
            (PolicyEvent::Control(ping), vec!["used", "⊥"], Some("over")),
            (PolicyEvent::Emit, vec!["fresh"], None),
            (PolicyEvent::Control(next), vec!["⊥", "used"], Some("⊥")),
            // The alternatives of the member, and `empty` after them.
            (PolicyEvent::Next(job), vec!["used", "⊥", "fresh"], None),
            (PolicyEvent::Spawn(job), vec!["used"], None),
            (PolicyEvent::Cancel(job), vec!["over"], None),
        ]
    );
    let exits: Vec<Vec<String>> = behavior
        .states
        .iter()
        .map(|state| state.no_exit_with.clone())
        .collect();
    assert_eq!(exits, [vec!["late"], vec![], vec!["ok", "late"]]);
}

/// What the core prints is read again as the same behavior.
#[test]
fn a_behavior_is_printed_as_it_is_read() {
    let source = format!("{HOST}{EVERY_LINE}");
    let first = text::parse(&source).expect("the source").print();
    assert!(first.ends_with(EVERY_LINE), "{first}");
    let second = text::parse(&first).expect("what was printed").print();
    assert_eq!(first, second);
}

/// [W22]: what a behavior is of, and its states.
#[test]
fn a_behavior_is_of_one_defined_control() {
    let of = |name: &str| format!("behavior {name} {{ on {{}} }}\n");
    read(&format!("{HOST}{}", of("tick")));
    refused("`ping` is no control that the program defines", &of("ping"));
    refused(
        "`guard` is no control that the program defines",
        &of("guard"),
    );
    refused(
        "`other` is no control that the program defines",
        &of("other"),
    );
    refused(
        "`tick` has two behaviors",
        &format!("{}{}", of("tick"), of("tick")),
    );
    refused("has no state", "behavior tick {}\n");
    refused("two states `on`", "behavior tick { on {} on {} }\n");
}

/// [W22]: what a line names, and what it may say.
#[test]
fn a_line_names_what_the_thread_can_do() {
    let one = |line: &str| format!("behavior tick {{ on {{ {line} }} }}\n");
    for line in ["ping ▸ ok → on", "spawn job → on", "■ ok"] {
        read(&format!("{HOST}{}", one(line)));
    }
    let cases = [
        ("other ▸ ok → on", "`other` is no control of the program"),
        ("guard ▸ ok → on", "`guard` is no control of the program"),
        ("job ▸ ok → on", "the program defines `job`"),
        ("tick ▸ ok → on", "the program defines `tick`"),
        ("ping ▸ gone → on", "`ping` does not complete with `gone`"),
        ("mark ▸ fault → on", "`mark` does not complete with `fault`"),
        ("emit ▸ fault → on", "`emit` does not complete with `fault`"),
        ("ping ▸ ok → on │ ok → on", "has `ok` twice"),
        ("ping ▸ fault → on │ fault → on", "has `fault` twice"),
        ("ping ▸ ok → off", "`off` is no state of the behavior"),
        ("spawn job → off", "`off` is no state of the behavior"),
        ("spawn tick → on", "`tick` is no `async` control"),
        ("spawn ping → on", "`ping` is no `async` control"),
        ("cancel other → on", "`other` is no `async` control"),
        ("next tick ▸ ok → on", "`tick` is no `async` control"),
        ("next job ▸ gone → on", "`next job` does not complete with"),
        ("next job ▸ fault → on", "`next job` does not complete with"),
        ("■ gone", "`gone` is no alternative of `tick`"),
        ("■ ok ■ ok", "two lines for `■ ok`"),
        ("ping ▸ ok → on ping ▸ late → on", "two lines for `ping`"),
        ("spawn job → on spawn job → on", "two lines for `spawn job`"),
        ("cancel job → on cancel job → on", "for `cancel job`"),
        (
            "next job ▸ ok → on next job ▸ no → on",
            "two lines for `next job`",
        ),
    ];
    for (line, words) in cases {
        refused(words, &one(line));
    }
}

/// A policy and a behavior are two things: no requirement names a behavior,
/// and a policy may have the name of a control that has one.
#[test]
fn a_behavior_is_no_policy() {
    let behavior = "behavior tick { on { ■ ok ■ late } }\n";
    let source = format!("{HOST}{behavior}require job satisfies tick\n");
    let tree = text::parse(&source).expect("the source");
    let error = resolve::resolve(&tree).expect_err("no policy has that name");
    assert_eq!(error.clause, "W20", "{error}");
    let program = read(&format!(
        "{HOST}{behavior}policy tick {{ on {{ emit → ⊥ }} }}\nrequire job satisfies tick\n"
    ));
    let job = program.control("job").expect("the control");
    let [policy] = program.controls[job].satisfies[..] else {
        panic!("one policy is required of `job`");
    };
    assert!(!program.policies[policy].is_behavior);
}

/// What is no line of a behavior is no text.
#[test]
fn a_line_that_forbids_is_no_text() {
    for line in [
        "ping → ⊥",
        "ping ▸ ok → ⊥",
        "uses clock → ⊥",
        "■",
        "■ ok → ⊥",
        "ping ▸ ok",
        "spawn job",
        "spawn job ▸ ok → on",
    ] {
        let source = format!("{HOST}behavior tick {{ on {{ {line} }} }}\n");
        assert!(text::parse(&source).is_err(), "{line}");
    }
}
