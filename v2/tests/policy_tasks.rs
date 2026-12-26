//! The rule for tasks under a policy ([PL5] of `docs/v2/core.md`, section
//! 7.9). Each program is run in the oracle in every way: every answer of the
//! host, every order of the turns and of the completions, and a cancellation
//! at every turn. One that the checker accepts has no run that its policy
//! stops. One that it refuses has a run that is stuck for the reason that the
//! refusal gives, unless the test says that the policy holds.

mod policy_tables;

use policy_tables::{every_entry_is_needed, rests_on_proofs};
use std::collections::BTreeSet;
use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::host::{Answer, Completion, Host};
use villanelle_v2::oracle::{self, Config, End, Value};
use villanelle_v2::typed::Control;
use villanelle_v2::{certificate, load};

/// What the host of these programs offers.
const HOST: &str = "\
contingent extern control mark(n: u8) ■ {done} uses log
contingent extern control undo(n: u8) ■ {done} uses log
extern async control tick(n: u8) ■ {ok │ cancelled} uses clock
extern async control tock(n: u8) ■ {ok │ cancelled} uses clock
extern async control shaky(n: u8) ■ {ok} faults uses clock
extern async control risky(n: u8) ■ {ok │ cancelled} faults uses clock
extern async control poll(n: u8) ■ {ok │ late │ cancelled} uses clock
";

/// `mark` goes in, and `undo` out again. One at a time is in.
const ONE_IN: &str =
    "policy one_in { out { mark ▸ done → in undo → ⊥ } in { mark → ⊥ undo ▸ done → out } }";
/// No `undo` after a `mark`.
const SEALED: &str = "policy sealed { open { mark ▸ done → shut } shut { undo → ⊥ } }";
/// No `undo` before a `mark`.
const STARTED: &str = "policy started { not { mark ▸ done → yes undo → ⊥ } yes {} }";

fn program(force: &str, code: &str) -> String {
    format!("{HOST}{code}\n{ONE_IN}\n{SEALED}\n{STARTED}\n{force}\n")
}

/// `async control name() ■ {ok}` with every effect. A line of `statements`
/// that begins with a sign of a history is a statement.
fn control(head: &str, name: &str, faults: &str, statements: &str) -> String {
    let lines: Vec<String> = statements.lines().map(|line| format!("  {line}")).collect();
    format!(
        "{head} {name}() ■ {{ok}} {faults} uses log, clock\n{}\n",
        lines.join("\n")
    )
}

/// An async control without a fault.
fn task(name: &str, statements: &str) -> String {
    control("async control", name, "", statements)
}

/// A set `jobs` of the control `name`.
fn set(name: &str) -> String {
    format!("⊤ ▷ ~jobs : tasks⟨{name}⟩ := tasks⟨{name}⟩()")
}

/// Takes the members out of `jobs` until there is none.
const DRAIN: &str = "\
⊤ ▷ l : ↻ go() {
  ⊤ ▷ d : Δ await next(jobs) ▸ ok │ empty
  d.ok ▷ ↑ go()
  ⊤ ▷ □ out
} ▸ out";
const TICK: &str = "⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled";
const MARK: &str = "⊤ ▷ m : Δ mark(1) ▸ done";
const UNDO: &str = "⊤ ▷ u : Δ undo(1) ▸ done";
const SPAWN: &str = "⊤ ▷ spawn job() into jobs";
const OK: &str = "⊤ ▷ ■ ok";

fn lines(all: &[&str]) -> String {
    all.join("\n")
}

/// A host that makes the choices it is given, and after them the first of
/// each. It writes down how many there were at each.
#[derive(Default)]
struct Chosen {
    choices: Vec<(usize, usize)>,
    made: usize,
}

/// A run makes no more choices than this in another way than the first.
const CHOICES: usize = 14;

impl Chosen {
    fn choose(&mut self, count: usize) -> usize {
        let at = self.made;
        self.made += 1;
        match self.choices.get(at) {
            Some((chosen, _)) => *chosen,
            None if at < CHOICES => {
                self.choices.push((0, count));
                0
            }
            None => 0,
        }
    }

    /// Goes on to the choices of the next run, if there is one.
    fn next(&mut self) -> bool {
        self.made = 0;
        while let Some((chosen, count)) = self.choices.pop() {
            if chosen + 1 < count {
                self.choices.push((chosen + 1, count));
                return true;
            }
        }
        false
    }
}

impl Host for Chosen {
    fn call(&mut self, control: &Control, _: &[Value], _: &Config) -> Result<Answer, String> {
        let count = control.contract.len();
        let with = self.choose(count + usize::from(control.faults));
        Ok(match control.contract.get(with) {
            Some(with) => Answer::returned(with.name.clone(), Vec::new()),
            None => Answer {
                completion: Completion::Fault("m".to_string()),
                writes: Vec::new(),
            },
        })
    }

    fn pick_turn(&mut self, ready: usize) -> usize {
        self.choose(ready)
    }

    fn pick_waiting(&mut self, waiting: &[(&Control, &[Value])]) -> usize {
        self.choose(waiting.len())
    }

    fn should_cancel_root(&mut self, _: u64) -> bool {
        self.choose(2) == 1
    }
}

/// What the oracle says of each run of `f` that is stuck, and that some run
/// is not.
#[track_caller]
fn stuck(force: &str, code: &str) -> BTreeSet<String> {
    let source = program(force, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{code}"));
    let config = Config {
        fuel: 2_000,
        ..Config::default()
    };
    let mut host = Chosen::default();
    let (mut said, mut ended, mut runs) = (BTreeSet::new(), 0, 0);
    loop {
        match oracle::run(&program, "f", Vec::new(), &mut host, &config).end {
            End::Stuck(stuck) => {
                assert_eq!(stuck.state, 11, "{}\n{code}", stuck.detail);
                said.insert(stuck.detail);
            }
            End::Done { .. } | End::Faulted(_) | End::Terminated(_) => ended += 1,
            End::OutOfFuel => {}
            other => panic!("{other}\n{code}"),
        }
        runs += 1;
        assert!(runs < 40_000, "more runs than a test has time for\n{code}");
        if !host.next() {
            break;
        }
    }
    assert!(ended > 0 || !said.is_empty(), "no run ends\n{code}");
    said
}

#[track_caller]
fn verdict(force: &str, code: &str) -> Result<CheckedProgram, Error> {
    let source = program(force, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{code}"));
    check::check(&program).map_err(|mut error| {
        error.line = error.line.saturating_sub(HOST.lines().count() as u32);
        error
    })
}

/// No run breaks the policy, and the checker accepts the program. A kernel of
/// its own validates the certificates, in memory and as text, and no table can
/// do without one of its entries.
#[track_caller]
fn accepted(force: &str, code: &str) -> CheckedProgram {
    assert_eq!(stuck(force, code), BTreeSet::new(), "{code}");
    let checked = verdict(force, code).unwrap_or_else(|error| panic!("{error}\n{code}"));
    checked.revalidate().expect("the certificates are valid");
    let text = checked.certificate_text().expect("a text");
    let count = certificate::validate(&text).unwrap_or_else(|error| panic!("{error}\n{code}"));
    assert_eq!(count, checked.count());
    every_entry_is_needed(&checked, code);
    checked
}

/// What stands before the turns that a refusal needs.
const TURNS: &str = ", after these turns of tasks (";

/// The refusal, without its counterexample: where it is and what it says.
#[track_caller]
fn refusal(force: &str, code: &str) -> (String, String) {
    verdict("", code).unwrap_or_else(|error| panic!("refused without a policy: {error}\n{code}"));
    let Err(error) = verdict(force, code) else {
        panic!("accepted though it must not be:\n{code}");
    };
    assert_eq!(error.clause, "PL6", "{error}\n{code}");
    let message = error.message.split(TURNS).next().expect("a message");
    let message = message.split(" (`").next().expect("a message");
    (
        format!("{}:{}", error.control, error.line),
        message.to_string(),
    )
}

/// The refusal needs these turns, no more and no fewer. A line is one of the
/// code.
#[track_caller]
fn needs(force: &str, code: &str, turns: &[&str]) {
    let Err(error) = verdict(force, code) else {
        panic!("accepted though it must not be:\n{code}");
    };
    let named = error.message.split_once(TURNS).map_or("", |(_, all)| {
        all.strip_suffix(')').expect("the turns stand at the end")
    });
    let turns: Vec<String> = turns
        .iter()
        .map(|turn| {
            let (body, rest) = turn.split_once(':').expect("`body:line` leads");
            let (line, rest) = rest.split_once(' ').expect("what it does");
            let line = line.parse::<usize>().expect("a line") + HOST.lines().count();
            format!("`{body}`:{line} {rest}")
        })
        .collect();
    assert_eq!(named, turns.join("; "), "{error}\n{code}");
}

/// A run is stuck for what the checker says, which refuses the program at
/// this place.
#[track_caller]
fn refused(force: &str, code: &str, at: &str) {
    let (place, message) = refusal(force, code);
    let said = stuck(force, code);
    let does = message
        .replacen(" may begin ", " begins ", 1)
        .replacen(" may complete ", " completes ", 1)
        .replacen(" may exit ", " exits ", 1);
    assert!(said.contains(&does), "{does}\nis none of {said:#?}\n{code}");
    assert_eq!(place, at, "{message}\n{code}");
}

/// The same where every run that would get to what the checker says is
/// stuck before: the policy is broken, and another reason is given.
#[track_caller]
fn refused_for_what_follows(force: &str, code: &str, at: &str) {
    let (place, message) = refusal(force, code);
    assert_ne!(stuck(force, code), BTreeSet::new(), "{code}");
    assert_eq!(place, at, "{message}\n{code}");
}

/// No run breaks the policy, and the checker refuses the program at this place
/// all the same ("What is lost").
#[track_caller]
fn refused_though_it_holds(force: &str, code: &str, at: &str) {
    let (place, message) = refusal(force, code);
    assert_eq!(stuck(force, code), BTreeSet::new(), "{code}");
    assert_eq!(place, at, "{message}\n{code}");
}

const F_ONE_IN: &str = "require f satisfies one_in";
const F_SEALED: &str = "require f satisfies sealed";
const F_STARTED: &str = "require f satisfies started";

/// The member `job` marks after its first `tick`.
fn marks_later() -> String {
    task("job", &lines(&[TICK, MARK, OK]))
}

const TOCK: &str = "⊤ ▷ w : Δ await tock(1) ▸ ok │ cancelled";

/// `f`, whose body is `statements`, after `before`.
fn f(before: &str, statements: &[&str]) -> String {
    format!("{before}{}", task("f", &lines(statements)))
}

/// `f` with `work` in a lexical boundary, whose contingency does `then`.
fn guarded(before: &str, work: &[&str], then: &str) -> String {
    let body = format!(
        "⊤ ▷ guard : boundary {{
{}
}} contingency (m: string) {{
  {then}
  ⊤ ▷ terminate 3
}}
⊤ ▷ ■ ok",
        lines(work)
    );
    format!("{before}{}", control("async control", "f", "faults", &body))
}

/// While a task waits, a member of its set has turns, whatever the task waits
/// for. Where there is no set yet nobody has, and what the task does before it
/// waits comes first.
#[test]
fn pl5_others_have_turns_while_a_task_waits() {
    let before = marks_later() + &task("g", &lines(&[TOCK, OK]));
    let taken = "⊤ ▷ p : Δ promise⟨u8⟩() ▸ made {g, ~v}
⊤ ▷ e : Δ give(g, 1) ▸ given │ gone {back}
⊤ ▷ w : Δ await take(&~v) ▸ given {x} │ abandoned │ cancelled";
    let first = "⊤ ▷ w : Δ await first { a : tock(1) ▸ ok } ▸ cancelled";
    let kept = "⊤ ▷ w := capture await tock(1)\n⊤ ▷ o : Δ outcome(w) ▸ ok │ cancelled";
    let awaited = "⊤ ▷ w : Δ await g() ▸ ok";
    let jobs = set("job");
    for waits in [TOCK, awaited, taken, first, kept, DRAIN] {
        let drain = if waits == DRAIN { "" } else { DRAIN };
        let code = f(&before, &[&jobs, SPAWN, waits, UNDO, drain, OK]);
        let at = 11 + waits.lines().count();
        refused(F_SEALED, &code, &format!("f:{at}"));
        accepted(
            F_SEALED,
            &f(&before, &[&jobs, SPAWN, UNDO, waits, drain, OK]),
        );
        // Nobody is there before the member is.
        if waits != DRAIN {
            accepted(
                F_SEALED,
                &f(&before, &[waits, UNDO, &jobs, SPAWN, DRAIN, OK]),
            );
        }
    }
    // What the member does is no step where the request to end is made.
    let code = f(&before, &[&jobs, SPAWN, "⊤ ▷ cancel jobs", UNDO, DRAIN, OK]);
    accepted(F_SEALED, &code);
}

/// A turn is not interrupted: what a task is in the middle of, no other sees.
/// Members are not counted, so one is taken for two.
#[test]
fn pl5_a_turn_is_one_step_for_the_others() {
    let jobs = set("job");
    let whole = task("job", &lines(&[TICK, MARK, UNDO, OK]));
    accepted(F_ONE_IN, &f(&whole, &[&jobs, SPAWN, SPAWN, DRAIN, OK]));
    let broken = task("job", &lines(&[MARK, TICK, UNDO, OK]));
    let two = f(&broken, &[&jobs, SPAWN, SPAWN, DRAIN, OK]);
    refused_for_what_follows(F_ONE_IN, &two, "job:4");
    let one = f(&broken, &[&jobs, SPAWN, DRAIN, OK]);
    refused_though_it_holds(F_ONE_IN, &one, "job:4");
    // The task that owns the set is one of those that others see.
    accepted(
        F_ONE_IN,
        &f(&whole, &[&jobs, SPAWN, TOCK, MARK, UNDO, DRAIN, OK]),
    );
    refused(
        F_ONE_IN,
        &f(&whole, &[&jobs, SPAWN, MARK, TOCK, UNDO, DRAIN, OK]),
        "job:3",
    );
    // Before the set is there, and after it is empty, it is alone.
    accepted(
        F_ONE_IN,
        &f(&whole, &[MARK, TOCK, UNDO, &jobs, SPAWN, DRAIN, OK]),
    );
    accepted(
        F_ONE_IN,
        &f(&whole, &[&jobs, SPAWN, DRAIN, MARK, TOCK, UNDO, OK]),
    );
}

/// That no set is available, and that a history cannot happen, is asked of
/// the facts, and the kernel has the proof.
#[test]
fn pl5_the_facts_say_who_is_there() {
    let jobs = set("job");
    let whole = task("job", &lines(&[TICK, MARK, UNDO, OK]));
    let alone = f(&whole, &[&jobs, SPAWN, DRAIN, MARK, TOCK, UNDO, OK]);
    let never = "⊤ ▷ c : ? 1 = 2
c.true ▷ m : Δ mark(1) ▸ done
c.true ▷ w : Δ await tock(1) ▸ ok │ cancelled
c.true ▷ u : Δ undo(1) ▸ done";
    let excluded = f(&whole, &[&jobs, SPAWN, never, DRAIN, OK]);
    for code in [alone, excluded] {
        assert_eq!(rests_on_proofs(&accepted(F_ONE_IN, &code)), Some(true));
    }
    let can = never.replace("? 1 = 2", "? 1 = 1");
    refused(
        F_ONE_IN,
        &f(&whole, &[&jobs, SPAWN, &can, DRAIN, OK]),
        "job:3",
    );
}

/// [V6]: what the check of a body proves is known where its policy is
/// validated again. That a set is there is one such thing, and what is left
/// without the other histories is excluded as they were with them.
#[test]
fn v6_what_the_body_has_proved_takes_nothing_from_a_policy() {
    let quiet = task("job", &lines(&[TICK, OK]));
    let [first, second] = [
        DRAIN.replacen("⊤", "x.ok", 1),
        DRAIN_REST
            .replace("next(rest)", "next(jobs)")
            .replacen("⊤", "y.ok", 1),
    ];
    let one_way_or_the_other = |never: &str| {
        let statements = [
            &set("job"),
            SPAWN,
            "⊤ ▷ c : Δ await tock(1) ▸ ok │ cancelled",
            "c.ok ▷ x : Δ await next(jobs) ▸ ok │ empty",
            &first,
            "c.cancelled ▷ y : Δ await next(jobs) ▸ ok │ empty",
            &second,
            &format!("⊤ ▷ z : ? {never}"),
            "z.true ▷ u : Δ undo(1) ▸ done",
            OK,
        ];
        f(&quiet, &statements)
    };
    accepted(F_STARTED, &one_way_or_the_other("1 = 2"));
    refused(F_STARTED, &one_way_or_the_other("1 = 1"), "f:21");
}

/// The exit of a control that a task awaited passes no turn, so what the
/// control did last and what the task does next are one turn.
#[test]
fn pl5_a_turn_goes_on_after_an_awaited_control() {
    let jobs = set("job");
    let whole = task("job", &lines(&[TICK, MARK, UNDO, OK]));
    let before = whole + &task("g", &lines(&[TOCK, MARK, OK]));
    let awaits = "⊤ ▷ a : Δ await g() ▸ ok";
    accepted(
        F_ONE_IN,
        &f(&before, &[&jobs, SPAWN, awaits, UNDO, DRAIN, OK]),
    );
    refused(
        F_ONE_IN,
        &f(&before, &[&jobs, SPAWN, awaits, TOCK, UNDO, DRAIN, OK]),
        "job:3",
    );
}

/// The tasks around a run stand still until it ends. Those that it has
/// itself do not.
#[test]
fn pl5_the_others_stand_still_in_a_run() {
    let jobs = set("job");
    let whole = task("job", &lines(&[TICK, MARK, UNDO, OK]));
    let g = task("g", &lines(&[TOCK, OK]));
    let h = control("control", "h", "", "⊤ ▷ r : Δ run g() ▸ ok\n⊤ ▷ ■ ok");
    let before = format!("{whole}{g}{h}");
    let calls = "⊤ ▷ a : Δ h() ▸ ok";
    accepted(
        F_ONE_IN,
        &f(&before, &[&jobs, SPAWN, MARK, calls, UNDO, DRAIN, OK]),
    );
    let awaits = "⊤ ▷ a : Δ await g() ▸ ok";
    refused(
        F_ONE_IN,
        &f(&before, &[&jobs, SPAWN, MARK, awaits, UNDO, DRAIN, OK]),
        "job:3",
    );
    // They do in the run of a member, whose own turn is not over.
    let again = TOCK.replace("w :", "x :");
    let g = task("g", &lines(&[TOCK, UNDO, &again, MARK, OK]));
    let job = task("job", &lines(&[TICK, MARK, calls, UNDO, OK]));
    accepted(
        F_ONE_IN,
        &f(&format!("{g}{h}{job}"), &[&jobs, SPAWN, DRAIN, OK]),
    );
    let in_run = task("g", &lines(&[&jobs, SPAWN, TOCK, UNDO, DRAIN, OK]));
    let before = format!("{}{in_run}{h}", marks_later());
    refused(F_SEALED, &f(&before, &[calls, OK]), "g:9");
}

/// A member has its first turn after the one that spawned it, and that one
/// goes on after the `spawn`. What it does there is not taken together with
/// the `spawn`: a member is taken to begin at any time from there on.
#[test]
fn pl5_a_member_begins_after_the_turn_that_spawned_it() {
    let jobs = set("job");
    let undoes = task("job", &lines(&[UNDO, OK]));
    refused(
        F_SEALED,
        &f(&undoes, &[&jobs, SPAWN, MARK, DRAIN, OK]),
        "job:2",
    );
    refused(
        F_SEALED,
        &f(&undoes, &[&jobs, MARK, SPAWN, DRAIN, OK]),
        "job:2",
    );
    accepted(F_SEALED, &f(&undoes, &[&jobs, SPAWN, DRAIN, MARK, OK]));
    accepted(F_STARTED, &f(&undoes, &[&jobs, MARK, SPAWN, DRAIN, OK]));
    refused(F_STARTED, &f(&undoes, &[&jobs, SPAWN, DRAIN, OK]), "job:2");
    refused_though_it_holds(
        F_STARTED,
        &f(&undoes, &[&jobs, SPAWN, MARK, DRAIN, OK]),
        "job:2",
    );
}

/// The end of a member is the completion of its control: a step, and an
/// obligation of the statement that spawned it.
#[test]
fn pl5_the_end_of_a_member_is_a_step() {
    let jobs = set("job");
    let silent = task("job", &lines(&[TICK, OK]));
    let loud = task("job", &lines(&[TICK, UNDO, OK]));
    let body = [&jobs, SPAWN, TOCK, MARK, DRAIN, OK];
    let policy = |lines: &str| format!("policy ends {{ {lines} }}\nrequire f satisfies ends");
    for (job, more) in [(&silent, ""), (&loud, "undo ▸ done → on")] {
        let code = f(job, &body);
        let at = if more.is_empty() { 8 } else { 9 };
        let over = policy(&format!(
            "on {{ job ▸ ok → over {more} }} over {{ mark → ⊥ }}"
        ));
        refused(&over, &code, &format!("f:{at}"));
        let never = policy(&format!("on {{ job ▸ ok → ⊥ {more} }}"));
        refused(&never, &code, &format!("f:{}", at - 2));
        let not = policy(&format!("on {{ job → ⊥ {more} }}"));
        refused(&not, &code, &format!("f:{}", at - 2));
        let later = policy(&format!("on {{ job ▸ ok → on {more} }}"));
        accepted(&later, &code);
    }
    // So is its fault.
    let shakes = "⊤ ▷ s : Δ await shaky(1) ▸ ok\n⊤ ▷ ■ ok";
    let job = control("async control", "job", "faults", shakes);
    let code = guarded(&job, &[&jobs, SPAWN, DRAIN], UNDO);
    let never = policy("on { job ▸ ok → on │ fault → ⊥ }");
    refused(&never, &code, "f:7");
    let over = policy("on { job ▸ ok → on │ fault → over } over { undo → ⊥ }");
    refused(&over, &code, "f:14");
    let good = policy("on { job ▸ ok → over │ fault → on } over { mark → ⊥ }");
    accepted(&good, &code);
}

/// A task that was spawned is never alone: the one that owns its set has
/// turns, and so has every other member, also while it awaits a control.
#[test]
fn pl5_a_member_is_never_alone() {
    let jobs = set("job");
    let undoes = task("job", &lines(&[TICK, UNDO, OK]));
    refused(
        F_SEALED,
        &f(&undoes, &[&jobs, SPAWN, TOCK, MARK, DRAIN, OK]),
        "job:3",
    );
    accepted(
        F_SEALED,
        &f(&undoes, &[&jobs, SPAWN, TOCK, DRAIN, MARK, OK]),
    );
    let deep =
        task("g", &lines(&[TICK, UNDO, OK])) + &task("job", "⊤ ▷ a : Δ await g() ▸ ok\n⊤ ▷ ■ ok");
    refused(
        F_SEALED,
        &f(&deep, &[&jobs, SPAWN, TOCK, MARK, DRAIN, OK]),
        "g:3",
    );
    let other = undoes + &task("other", &lines(&[TOCK, MARK, OK]));
    let others = "⊤ ▷ ~others : tasks⟨other⟩ := tasks⟨other⟩()\n⊤ ▷ spawn other() into others";
    let drain = DRAIN.replace("jobs", "others").replace("d.ok", "e.ok");
    let drain = drain.replace("l :", "k :").replace("d :", "e :");
    refused(
        F_SEALED,
        &f(&other, &[&jobs, others, SPAWN, DRAIN, &drain, OK]),
        "job:3",
    );
}

/// The fault of a member arrives while its owner waits ([TK5]). A control
/// that the owner awaits has had turns of its own by then.
#[test]
fn pl5_the_fault_of_a_member_arrives_in_the_state_of_all_turns() {
    let jobs = set("job");
    let shakes = "⊤ ▷ s : Δ await shaky(1) ▸ ok\n⊤ ▷ ■ ok";
    let job = control("async control", "job", "faults", shakes);
    let awaits = "⊤ ▷ a : Δ await g() ▸ ok";
    let marks = format!("{job}{}", task("g", &lines(&[MARK, TOCK, OK])));
    refused(
        F_SEALED,
        &guarded(&marks, &[&jobs, SPAWN, awaits, DRAIN], UNDO),
        "f:19",
    );
    let waits = format!("{job}{}", task("g", &lines(&[TOCK, OK])));
    accepted(
        F_SEALED,
        &guarded(&waits, &[&jobs, SPAWN, awaits, DRAIN], UNDO),
    );
    // `g` marks and undoes: in between the fault can arrive.
    let both = format!("{job}{}", task("g", &lines(&[MARK, TOCK, UNDO, OK])));
    refused(
        F_ONE_IN,
        &guarded(&both, &[&jobs, SPAWN, awaits, DRAIN], MARK),
        "f:20",
    );
}

/// The host completes the operation of a task, and a member faults before the
/// task has its turn: the step was taken, and the `await` ends in a fault.
#[test]
fn pl5_a_fault_can_come_after_the_step_of_what_was_awaited() {
    let fails =
        "⊤ ▷ w : Δ await tock(1) ▸ ok │ cancelled\nw.cancelled ▷ fault \"m\"\n¬w.cancelled ▷ ■ ok";
    let job = control("async control", "job", "faults", fails);
    let policy = "policy ticks {
  no { tick ▸ ok → yes │ cancelled → no }
  yes { mark ▸ done → no undo → ⊥ tick → ⊥ }
}
require f satisfies ticks";
    let back = "t.ok ▷ m : Δ mark(1) ▸ done";
    let code = guarded(&job, &[&set("job"), SPAWN, TICK, back, DRAIN], UNDO);
    refused(policy, &code, "f:17");
}

/// `await first`: one operand completes and takes its step, and the others
/// take none. Where the form is cancelled each operation of the host completes
/// with `cancelled`, in the order in which they are written.
#[test]
fn pl5_one_operand_of_await_first_completes() {
    let policy = |lines: &str| format!("policy p {{ {lines} }}\nrequire f satisfies p");
    let tick_or_tock = "⊤ ▷ w : Δ await first { a : tick(1) ▸ ok b : tock(1) ▸ ok } ▸ cancelled";
    let tock_or_tick = "⊤ ▷ w : Δ await first { b : tock(1) ▸ ok a : tick(1) ▸ ok } ▸ cancelled";
    let shuts = policy(
        "on { tick ▸ ok → off │ cancelled → on tock ▸ ok → on │ cancelled → on } off { undo → ⊥ }",
    );
    for form in [tick_or_tock, tock_or_tick] {
        accepted(&shuts, &f("", &[form, "b.ok ▷ u : Δ undo(1) ▸ done", OK]));
        accepted(
            &shuts,
            &f("", &[form, "w.cancelled ▷ u : Δ undo(1) ▸ done", OK]),
        );
        refused(
            &shuts,
            &f("", &[form, "a.ok ▷ u : Δ undo(1) ▸ done", OK]),
            "f:3",
        );
    }
    let in_order = policy(
        "start { tick ▸ ok → start │ cancelled → between tock ▸ ok → start │ cancelled → ⊥ }
  between { tick → ⊥ tock ▸ ok → ⊥ │ cancelled → over }
  over { undo → ⊥ }",
    );
    accepted(&in_order, &f("", &[tick_or_tock, OK]));
    refused(&in_order, &f("", &[tock_or_tick, OK]), "f:2");
    let then = "w.cancelled ▷ u : Δ undo(1) ▸ done";
    refused(&in_order, &f("", &[tick_or_tock, then, OK]), "f:3");
    // Both begin.
    for never in ["tick → ⊥", "tock → ⊥"] {
        let never = policy(&format!("on {{ {never} }}"));
        refused(&never, &f("", &[tick_or_tock, OK]), "f:2");
    }
    // Each arm of an operand is an alternative of its own.
    let poll = "⊤ ▷ w : Δ await first { a : poll(1) ▸ ok │ late } ▸ cancelled";
    let late = policy("on { poll ▸ ok → on │ late → off │ cancelled → on } off { undo → ⊥ }");
    let undoes = |after: &str| f("", &[poll, &format!("{after} ▷ u : Δ undo(1) ▸ done"), OK]);
    accepted(&late, &undoes("a.ok"));
    accepted(&late, &undoes("w.cancelled"));
    refused(&late, &undoes("a.late"), "f:3");
    // One faults.
    let form = "⊤ ▷ w : Δ await first { a : risky(1) ▸ ok b : tock(1) ▸ ok } ▸ cancelled";
    let fault = |fault: &str, more: &str| {
        policy(&format!(
            "on {{ risky ▸ ok → on │ cancelled → on │ fault → {fault} }} {more}"
        ))
    };
    let code = guarded("", &[form], UNDO);
    refused(&fault("off", "off { undo → ⊥ }"), &code, "f:5");
    refused(&fault("⊥", ""), &code, "f:3");
    accepted(&fault("off", "off { mark → ⊥ }"), &code);
}

/// A member that is taken out by `await first`, and one that has its turns
/// while the form waits.
#[test]
fn pl5_others_have_turns_while_await_first_waits() {
    let job = marks_later();
    let form = "⊤ ▷ w : Δ await first { a : next(jobs) ▸ ok │ empty b : tock(1) ▸ ok } ▸ cancelled";
    let drain = |rest: &str| {
        let lines = DRAIN.lines();
        let lines: Vec<String> = lines
            .map(|line| line.replacen("⊤ ▷", "¬a.empty ▷", 1))
            .collect();
        // Only the statement of the loop has the guard.
        let mut out = DRAIN.lines().map(str::to_string).collect::<Vec<_>>();
        out[0].clone_from(&lines[0]);
        format!("{}{rest}", out.join("\n"))
    };
    let jobs = set("job");
    let code = f(&job, &[&jobs, SPAWN, form, UNDO, &drain(""), OK]);
    refused(F_SEALED, &code, "f:9");
    let code = f(&job, &[&jobs, SPAWN, UNDO, form, &drain(""), OK]);
    accepted(F_SEALED, &code);
    // The host completes an operand after them too.
    let late = "policy late {
  open { mark ▸ done → shut }
  shut { tock ▸ ok → ⊥ │ cancelled → shut }
}
require f satisfies late";
    let form = "⊤ ▷ w : Δ await first { a : tock(1) ▸ ok } ▸ cancelled";
    refused(late, &f(&job, &[&jobs, SPAWN, form, DRAIN, OK]), "f:8");
    accepted(late, &f(&job, &[form, &jobs, SPAWN, DRAIN, OK]));
}

/// An async boundary whose work is `work`, and whose contingency does `then`.
fn boundary(work: &[&str], then: &str) -> String {
    let work: Vec<String> = lines(work)
        .lines()
        .map(|line| format!("  {line}"))
        .collect();
    format!(
        "async boundary b() {{
{}
  ⊤ ▷ terminate
}} contingency (m: string) {{
  {then}
  ⊤ ▷ terminate
}}
",
        work.join("\n")
    )
}

/// The turn passes in an async boundary. The end of its work, or of its
/// contingency, passes none.
#[test]
fn pl5_the_turn_passes_in_an_async_boundary() {
    let supervise = "⊤ ▷ supervise b()";
    let jobs = set("job");
    let whole = task("job", &lines(&[TICK, MARK, UNDO, OK]));
    let holds = boundary(&[MARK, TOCK, UNDO], "⊤ ▷ t : ? 1 = 1");
    accepted(F_ONE_IN, &f(&holds, &[supervise, OK]));
    let before = format!("{whole}{holds}");
    refused(
        F_ONE_IN,
        &f(&before, &[&jobs, SPAWN, supervise, DRAIN, OK]),
        "job:3",
    );
    accepted(F_ONE_IN, &f(&before, &[supervise, &jobs, SPAWN, DRAIN, OK]));
    // The work marks last, or the contingency does, and `f` undoes.
    let shake = "⊤ ▷ s : Δ await shaky(1) ▸ ok";
    let before = format!(
        "{whole}{}",
        boundary(&[shake, MARK], "⊤ ▷ c : Δ mark(1) ▸ done")
    );
    accepted(
        F_ONE_IN,
        &f(&before, &[&jobs, SPAWN, supervise, UNDO, DRAIN, OK]),
    );
    let code = f(&before, &[&jobs, SPAWN, supervise, TOCK, UNDO, DRAIN, OK]);
    refused(F_ONE_IN, &code, "job:3");
    // What the work does before it waits is seen by the member.
    let undoes = task("job", &lines(&[TICK, UNDO, OK]));
    let before = format!("{undoes}{}", boundary(&[MARK, TOCK], "⊤ ▷ t : ? 1 = 1"));
    refused(
        F_SEALED,
        &f(&before, &[&jobs, SPAWN, supervise, DRAIN, OK]),
        "job:3",
    );
    // A boundary in which nothing is a step is read from its signature: the
    // others have turns, whether it waits or not.
    let quiet = |work: &[&str]| format!("{whole}{}", boundary(work, "⊤ ▷ t : ? 1 = 1"));
    let body = [&jobs, SPAWN, MARK, supervise, UNDO, DRAIN, OK];
    refused(F_ONE_IN, &f(&quiet(&[TOCK]), &body), "job:3");
    refused_though_it_holds(F_ONE_IN, &f(&quiet(&[]), &body), "job:3");
}

/// The fault of a member arrives at the `supervise` of an async boundary, in
/// a state that the work has made.
#[test]
fn pl5_the_fault_of_a_member_arrives_at_an_async_boundary() {
    let jobs = set("job");
    let shakes = "⊤ ▷ s : Δ await shaky(1) ▸ ok\n⊤ ▷ ■ ok";
    let job = control("async control", "job", "faults", shakes);
    let supervise = "⊤ ▷ supervise b()";
    let body = [&jobs, SPAWN, supervise, DRAIN];
    let nothing = "⊤ ▷ t : ? 1 = 1";
    let marks = job.clone() + &boundary(&[MARK, TOCK], nothing);
    refused(F_SEALED, &guarded(&marks, &body, UNDO), "f:23");
    let waits = job.clone() + &boundary(&[TOCK], nothing);
    accepted(F_SEALED, &guarded(&waits, &body, UNDO));
    // It arrives while the work of the boundary waits, and not after it alone:
    // once the work has marked, no turn leads back.
    let later = job.clone() + &boundary(&[TOCK, MARK], nothing);
    refused(F_STARTED, &guarded(&later, &body, UNDO), "f:23");
    let before = [&jobs, SPAWN, MARK, supervise, DRAIN];
    let waits = job + &boundary(&[TOCK], nothing);
    accepted(F_STARTED, &guarded(&waits, &before, UNDO));
}

/// A server: it takes a request, spawns a member for it, and goes round until
/// it is asked to stop.
#[test]
fn pl5_a_loop_spawns_its_members() {
    let policy =
        "policy stops { on { tick ▸ ok → on │ cancelled → stopping } stopping { tick → ⊥ } }
require f satisfies stops";
    let serve = |job: &str| {
        let admit = "\
⊤ ▷ s : ↻ admit() {
  ⊤ ▷ t : Δ await tick(1) ▸ ok │ cancelled
  t.cancelled ▷ □ stopped
  ⊤ ▷ spawn job() into jobs
  ⊤ ▷ ↑ admit()
} ▸ stopped";
        f(job, &[&set("job"), admit, DRAIN, OK])
    };
    accepted(policy, &serve(&task("job", &lines(&[TOCK, MARK, OK]))));
    refused(policy, &serve(&task("job", &lines(&[TICK, OK]))), "f:7");
    // Each member is in and out in one turn, and the loop is too.
    let whole = task("job", &lines(&[TOCK, MARK, UNDO, OK]));
    accepted(F_ONE_IN, &serve(&whole));
}

/// A member has members of its own, of the same control.
#[test]
fn pl5_a_member_can_spawn_its_own_control() {
    let again = |last: &str| {
        let jobs = set("job");
        let body = lines(&[TICK, "t.cancelled ▷ ■ ok", &jobs, SPAWN, DRAIN, last, OK]);
        task("job", &body)
    };
    let body = [&set("job"), SPAWN, DRAIN, OK].map(str::to_string);
    let body: Vec<&str> = body.iter().map(String::as_str).collect();
    let whole = "⊤ ▷ m : Δ mark(1) ▸ done\n⊤ ▷ u : Δ undo(1) ▸ done";
    accepted(F_ONE_IN, &f(&again(whole), &body));
    refused(F_SEALED, &f(&again(whole), &body), "job:12");
}

/// A second set, and what takes the members out of it.
const REST: &str = "⊤ ▷ ~rest : tasks⟨other⟩ := tasks⟨other⟩()";
const DRAIN_REST: &str = "\
⊤ ▷ k : ↻ more() {
  ⊤ ▷ e : Δ await next(rest) ▸ ok │ empty
  e.ok ▷ ↑ more()
  ⊤ ▷ □ out
} ▸ out";

/// [PL6]: a refusal names the turns that it needs, and no other that threads
/// have.
#[test]
fn pl6_a_refusal_names_the_turns_that_it_needs() {
    let marks = marks_later();
    let jobs = set("job");
    let other = |statements: &[&str]| marks.clone() + &task("other", &lines(statements));
    let both = [&jobs, REST, SPAWN, "⊤ ▷ spawn other() into rest"];
    let two = |before: &str, then: &[&str]| {
        f(
            before,
            &[&both[..], then, &[DRAIN, DRAIN_REST, OK]].concat(),
        )
    };

    // One leads to `b` and one on to `c`. That a `tick` or a `tock` can be
    // cancelled is a turn as well, which leads elsewhere.
    let relay = "policy relay {
  a { mark ▸ done → b tick ▸ ok → a │ cancelled → d tock ▸ ok → a │ cancelled → d }
  b { undo ▸ done → c }
  c { mark → ⊥ }
  d {}
}
require f satisfies relay";
    let code = two(&other(&[TICK, UNDO, OK]), &[TOCK, MARK]);
    refused(relay, &code, "f:15");
    needs(
        relay,
        &code,
        &[
            "f:12 spawns `job`, whose last turn leads from `a` to `b`",
            "f:13 spawns `other`, whose last turn leads from `b` to `c`",
        ],
    );

    // The first `undo` needs a turn of the member. The second needs none, and
    // is the one that is reported.
    let code = f(
        &marks,
        &[
            &jobs,
            SPAWN,
            TOCK,
            UNDO,
            "⊤ ▷ n : Δ mark(2) ▸ done",
            "⊤ ▷ v : Δ undo(2) ▸ done",
            DRAIN,
            OK,
        ],
    );
    refused(F_SEALED, &code, "f:11");
    needs(F_SEALED, &code, &[]);
    let code = f(&marks, &[&jobs, SPAWN, TOCK, UNDO, DRAIN, OK]);
    refused(F_SEALED, &code, "f:9");
    needs(
        F_SEALED,
        &code,
        &["f:7 spawns `job`, whose last turn leads from `open` to `shut`"],
    );
}

/// The same for each way in which a turn comes to be one.
#[test]
fn pl6_a_refusal_says_how_a_turn_came() {
    let jobs = set("job");
    let undoes = task("job", &lines(&[TICK, UNDO, OK]));
    // It ends where the task waits.
    let code = f(&undoes, &[&jobs, SPAWN, MARK, TOCK, DRAIN, OK]);
    refused(F_SEALED, &code, "job:3");
    needs(
        F_SEALED,
        &code,
        &["f:9 leads from `open` to `shut` before it waits"],
    );
    // The host completes what the task awaits.
    let stops = "policy stops { on { tock ▸ ok → on │ cancelled → off } off { undo → ⊥ } }
require f satisfies stops";
    let code = f(&undoes, &[&jobs, SPAWN, TOCK, DRAIN, OK]);
    refused(stops, &code, "job:3");
    needs(
        stops,
        &code,
        &["f:8 leads from `on` to `off` when `tock` completes with `cancelled`"],
    );
    // All operands of `await first` are cancelled.
    let first = "⊤ ▷ w : Δ await first { a : tock(1) ▸ ok } ▸ cancelled";
    let code = f(&undoes, &[&jobs, SPAWN, first, DRAIN, OK]);
    refused(stops, &code, "job:3");
    needs(
        stops,
        &code,
        &["f:8 leads from `on` to `off` when it is cancelled"],
    );
    // A turn is cut where a member is spawned ("What is lost").
    let before = undoes.clone() + &task("other", OK);
    let spawns = [
        &jobs,
        REST,
        SPAWN,
        MARK,
        "⊤ ▷ spawn other() into rest",
        "⊤ ▷ v : Δ mark(2) ▸ done",
    ];
    let goes_back = "policy goes_back { a { mark ▸ done → b } b { mark ▸ done → a undo → ⊥ } }
require f satisfies goes_back";
    let code = f(&before, &[&spawns[..], &[DRAIN, DRAIN_REST, OK]].concat());
    refused_though_it_holds(goes_back, &code, "job:3");
    needs(
        goes_back,
        &code,
        &["f:12 leads from `a` to `b` before it spawns a task"],
    );
    // And where an async boundary is supervised.
    let code = f(
        &(undoes + &boundary(&[TOCK], "")),
        &[&jobs, SPAWN, MARK, "⊤ ▷ supervise b()", DRAIN, OK],
    );
    refused(F_SEALED, &code, "job:3");
    needs(
        F_SEALED,
        &code,
        &["f:16 leads from `open` to `shut` before it supervises a boundary"],
    );
}
