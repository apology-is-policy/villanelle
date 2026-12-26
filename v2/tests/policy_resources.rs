//! The policies of resources ([PL7] of `docs/v2/core.md`, section 7.9). Each
//! program is run in the oracle in every way (`every_run`).

mod every_run;

use std::collections::BTreeSet;
use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::load;

/// What the host of these programs offers. `pull` leads a link to and fro,
/// `use_up` once and for all, and `probe` asks in which state it is.
const HOST: &str = "\
struct pair {a: link, b: link}
struct parcel {n: u8, l: link}
extern control dial() ■ {up {to: link}} uses net
extern control read(from: &~link) ■ {done} uses net
extern control bump(at: &~link) ■ {done} faults uses net
extern control send(to: link) ■ {sent {back: link} │ lost} uses net
extern control post(it: parcel) ■ {back {to: link}} uses net
extern control pick(of: &~pair) ■ {one {it: &~link ∈ of}} uses net
extern control scrap(all: [link]) ■ {done} uses net
contingent extern control probe(at: &link) ■ {done} uses net
contingent extern control hang_up(which: link) ■ {done} uses net
extern async control tick() ■ {ok} uses net
extern async control shaky() ■ {ok} faults uses net
extern async control pull(from: &~link) ■ {got} uses net
";

/// A link is read once at most, and is asked for before that alone.
const ONCE: &str = "\
policy p(l: link) {
  new { read(l) ▸ done → used }
  used { probe(l) → ⊥ }
}";

/// `pull` leads out and back again, and nobody asks while it is out.
const TO_AND_FRO: &str = "\
policy p(l: link) {
  home { pull(l) ▸ got → out }
  out { pull(l) ▸ got → home probe(l) → ⊥ }
}";

/// The program in which each link keeps `policy`, or has no policy.
fn program(policy: &str, code: &str) -> String {
    let keeps = if policy.is_empty() { "" } else { "keeps p " };
    format!("{HOST}extern resource link {keeps}on fault release\n{code}\n{policy}\n")
}

/// `head f() ■ {ok}`, whose body is `statements`.
fn f(head: &str, statements: &str) -> String {
    let lines: Vec<String> = statements.lines().map(|line| format!("  {line}")).collect();
    format!(
        "{head} f() ■ {{ok}} faults uses net\n{}\n  ⊤ ▷ ■ ok\n",
        lines.join("\n")
    )
}

/// A link `l` that can be lent exclusively.
const DIAL: &str = "⊤ ▷ o : Δ dial() ▸ up {first}\n⊤ ▷ ~l : link := first";
const HANG_UP: &str = "⊤ ▷ h : Δ hang_up(l) ▸ done";

#[track_caller]
fn verdict(policy: &str, code: &str) -> Result<CheckedProgram, Error> {
    let source = program(policy, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{code}"));
    check::check(&program)
}

/// What the oracle says of each run of `f` that is stuck.
#[track_caller]
fn stuck(policy: &str, code: &str) -> BTreeSet<String> {
    let source = program(policy, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{code}"));
    every_run::stuck(&program, code)
}

/// Some run breaks the policy, each that does for a reason that begins so, and
/// the checker accepts the program without the policy alone.
#[track_caller]
fn broken(policy: &str, code: &str, why: &str) {
    let said = stuck(policy, code);
    assert!(!said.is_empty(), "no run is stuck\n{code}");
    for said in said {
        assert!(said.starts_with(why), "{said}\nis not\n{why}\n{code}");
    }
    verdict("", code).unwrap_or_else(|error| panic!("refused without a policy: {error}\n{code}"));
    let error = verdict(policy, code).expect_err("a run breaks the policy");
    // The rule is not built yet, and the refusal says so.
    assert_eq!(error.clause, "PL7", "{error}\n{code}");
}

const PROBE_IN_USED: &str = "`probe` begins in the state `used` of the policy `p` of `link#";
const PROBE_OUT: &str = "`probe` begins in the state `out` of the policy `p` of `link#";

/// A loop that asks for `l` in its first statement and lends it by `lends`,
/// with a set of `member`s, in a boundary that begins the loop again after a
/// fault.
fn again(member: &str, lends: &str) -> String {
    f(
        "async control",
        &format!(
            "{DIAL}
⊤ ▷ x : ↻ once() {{
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ w : boundary {{
    ⊤ ▷ ~jobs : tasks⟨{member}⟩ := tasks⟨{member}⟩()
    {lends}
    ⊤ ▷ all : ↻ drain() {{
      ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
      n.ok ▷ ↑ drain()
      n.empty ▷ □ over
    }} ▸ over
  }} contingency (m : string) {{
    ⊤ ▷ recover ↑ once
  }}
  ⊤ ▷ □ over
}} ▸ over
{HANG_UP}"
        ),
    )
}

/// Two `pull`s, after which the link is `home` again.
const TWICE: &str = "\
async control twice(at: &~link) ■ {ok} uses net
  ⊤ ▷ a : Δ await pull(&~at) ▸ got
  ⊤ ▷ b : Δ await pull(&~at) ▸ got
  ⊤ ▷ ■ ok
";
const FAILS: &str = "\
async control fails() ■ {ok} faults uses net
  ⊤ ▷ t : Δ await shaky() ▸ ok
  ⊤ ▷ ■ ok
";

/// [E-Stop], [E-MemberFault]: a control that is stopped neither exits nor
/// faults, and what it was lent stays as it was.
#[test]
fn a_stop_leaves_what_was_lent_as_it_is() {
    // The control that is awaited is stopped by the fault of a member.
    let awaited = "⊤ ▷ spawn fails() into jobs\n    ⊤ ▷ d : Δ await twice(&~l) ▸ ok";
    let code = again("fails", awaited);
    broken(TO_AND_FRO, &format!("{TWICE}{FAILS}{code}"), PROBE_OUT);

    // A member is stopped by the fault of the control that lent it the link.
    let lent = "⊤ ▷ spawn twice(&~l) into jobs\n    ⊤ ▷ d : Δ await shaky() ▸ ok";
    let code = again("twice", lent);
    broken(TO_AND_FRO, &format!("{TWICE}{code}"), PROBE_OUT);

    // The host has completed the operation, and the fault of a member comes
    // before the task has its turn.
    let policy = "\
policy p(l: link) {
  home { pull(l) ▸ got → out }
  out { probe(l) → ⊥ }
}";
    let completed = "⊤ ▷ spawn fails() into jobs\n    ⊤ ▷ d : Δ await pull(&~l) ▸ got";
    let code = again("fails", completed);
    broken(policy, &format!("{FAILS}{code}"), PROBE_OUT);
}

/// [E-Resource]: the host closes what it is given by value, or gives it back.
/// It can make another one in either case. What is a part of a struct comes
/// back in the state that it had.
#[test]
fn the_host_gives_back_what_it_was_given_or_another_one() {
    let sends = format!(
        "{DIAL}
⊤ ▷ s : Δ send(l) ▸ sent {{back}} │ lost
s.lost ▷ ■ ok
⊤ ▷ q : Δ probe(&back) ▸ done
⊤ ▷ h : Δ hang_up(back) ▸ done"
    );
    let code = f("control", &sends);
    let new = "\
policy p(l: link) {
  new { send(l) ▸ sent → known │ lost → known probe(l) → ⊥ }
  known {}
}";
    let why = "`probe` begins in the state `new` of the policy `p` of `link#2`";
    broken(new, &code, why);
    let old = "\
policy p(l: link) {
  new { send(l) ▸ sent → known │ lost → known }
  known { probe(l) → ⊥ }
}";
    let why = "`probe` begins in the state `known` of the policy `p` of `link#1`";
    broken(old, &code, why);

    let posts = format!(
        "{DIAL}
⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ s : Δ post(parcel {{1, l}}) ▸ back {{to}}
⊤ ▷ q : Δ probe(&to) ▸ done
⊤ ▷ h : Δ hang_up(to) ▸ done"
    );
    broken(ONCE, &f("control", &posts), PROBE_IN_USED);
}

/// [E-Step]: the completion of a control that was given a resource by value is
/// a step of it wherever it is then.
#[test]
fn a_control_completes_after_it_stored_what_it_was_given() {
    let policy = "\
policy p(l: link) {
  new { keep(l) ▸ kept → parked }
  parked { probe(l) → ⊥ }
}";
    let parked = "`probe` begins in the state `parked` of the policy `p` of `link#1`";
    // It lies in the vector.
    let keep = "\
control keep(l: link, shelf: &~[link]) ■ {kept}
  ⊤ ▷ u : Δ push(&~shelf, l) ▸ done
  ⊤ ▷ ■ kept
";
    let code = f(
        "control",
        "⊤ ▷ o : Δ dial() ▸ up {first}
⊤ ▷ ~shelf : [link] := []
⊤ ▷ s : Δ keep(first, &~shelf) ▸ kept
⊤ ▷ t : Δ pop(&~shelf) ▸ item {it} │ empty
⊤ ▷ z : Δ scrap(shelf) ▸ done
t.empty ▷ ■ ok
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done",
    );
    broken(policy, &format!("{keep}{code}"), parked);

    // The control has taken it out again, and gives it back by another name.
    let keep = "\
control keep(l: link) ■ {kept {back: link}} uses net
  ⊤ ▷ ~shelf : [link] := []
  ⊤ ▷ u : Δ push(&~shelf, l) ▸ done
  ⊤ ▷ t : Δ pop(&~shelf) ▸ item {it} │ empty
  ⊤ ▷ z : Δ scrap(shelf) ▸ done
  t.empty ▷ e : Δ dial() ▸ up {other}
  t.empty ▷ ■ kept {other}
  ⊤ ▷ ■ kept {it}
";
    let code = f(
        "control",
        "⊤ ▷ o : Δ dial() ▸ up {first}
⊤ ▷ s : Δ keep(first) ▸ kept {it}
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done",
    );
    broken(policy, &format!("{keep}{code}"), parked);

    // Another task holds it by then.
    let shared = "\
async control keep(l: link, shelf: &cell⟨[link]⟩) ■ {kept} uses net
  ⊤ ▷ u : Δ push(&~open(shelf), l) ▸ done
  ⊤ ▷ w : Δ await tick() ▸ ok
  ⊤ ▷ ■ kept
async control taker(shelf: &cell⟨[link]⟩) ■ {ok} uses net
  ⊤ ▷ w : Δ await tick() ▸ ok
  ⊤ ▷ t : Δ pop(&~open(shelf)) ▸ item {it} │ empty
  t.empty ▷ ■ ok
  ⊤ ▷ v : Δ await tick() ▸ ok
  ⊤ ▷ q : Δ probe(&it) ▸ done
  ⊤ ▷ h : Δ hang_up(it) ▸ done
  ⊤ ▷ ■ ok
";
    let code = f(
        "async control",
        "⊤ ▷ o : Δ dial() ▸ up {first}
⊤ ▷ none : [link] := []
⊤ ▷ shelf : cell⟨[link]⟩ := cell(none)
⊤ ▷ ~jobs : tasks⟨taker⟩ := tasks⟨taker⟩()
⊤ ▷ spawn taker(&shelf) into jobs
⊤ ▷ s : Δ await keep(first, &shelf) ▸ kept
⊤ ▷ all : ↻ drain() {
  ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
  n.ok ▷ ↑ drain()
  n.empty ▷ □ over
} ▸ over
⊤ ▷ z : Δ scrap(contents(shelf)) ▸ done",
    );
    broken(policy, &format!("{shared}{code}"), parked);
}

/// [PL7]: the signature of a control that is given a link and gives one does
/// not say that it is the same one, although nothing in it is a step.
#[test]
fn a_silent_control_can_give_another_resource() {
    let passes = "\
control passes(at: link) ■ {ok {back: link}} uses net
  ⊤ ▷ ■ ok {at}
";
    let changes = "\
control passes(at: link) ■ {ok {back: link}} uses net
  ⊤ ▷ o : Δ dial() ▸ up {new}
  ⊤ ▷ h : Δ hang_up(at) ▸ done
  ⊤ ▷ ■ ok {new}
";
    let code = f(
        "control",
        &format!(
            "{DIAL}
⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ s : Δ passes(l) ▸ ok {{it}}
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done"
        ),
    );
    let (same, other) = (format!("{passes}{code}"), format!("{changes}{code}"));
    broken(ONCE, &same, PROBE_IN_USED);
    assert_eq!(stuck(ONCE, &other), BTreeSet::new());

    let read_first = "\
policy p(l: link) {
  new { read(l) ▸ done → used probe(l) → ⊥ }
  used {}
}";
    let new = "`probe` begins in the state `new` of the policy `p` of `link#2`";
    broken(read_first, &other, new);
    assert_eq!(stuck(read_first, &same), BTreeSet::new());
}

/// [E-Extern]: a borrow that the host gives can be of either link of a pair.
#[test]
fn a_borrow_can_be_of_one_of_two_places() {
    let code = |asks: &str| {
        f(
            "control",
            &format!(
                "⊤ ▷ o : Δ dial() ▸ up {{first}}
⊤ ▷ o2 : Δ dial() ▸ up {{second}}
⊤ ▷ ~both : pair := pair {{first, second}}
⊤ ▷ c : Δ pick(&~both) ▸ one {{it}}
⊤ ▷ r : Δ read(it) ▸ done
⊤ ▷ q : Δ probe(&both.{asks}) ▸ done
⊤ ▷ pair {{a, b}} := both
⊤ ▷ h : Δ hang_up(a) ▸ done
⊤ ▷ h2 : Δ hang_up(b) ▸ done"
            ),
        )
    };
    let used = |id: u32| format!("{PROBE_IN_USED}{id}`");
    broken(ONCE, &code("a"), &used(1));
    broken(ONCE, &code("b"), &used(2));
}
