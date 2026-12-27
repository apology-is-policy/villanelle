//! The policies of resources ([PL7] of `docs/v2/core.md`, section 7.9). Each
//! program is run in the oracle in every way (`every_run`).

mod every_run;
mod policy_tables;

use std::collections::{BTreeMap, BTreeSet};
use villanelle_v2::bdd::{self, Bdd, Formula};
use villanelle_v2::check::{self, CheckedProgram, Error};
use villanelle_v2::flow::{Act, Followed};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::Value;
use villanelle_v2::{certificate, load};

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
extern control peek(at: &link) ■ {done} uses net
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

/// What a refusal says before the states of stores that it needs.
const STORES: &str = ", where stores have these states (";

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

/// What it says of those that begin at `entry`, which is given a link.
#[track_caller]
fn stuck_from(policy: &str, code: &str, entry: &str) -> BTreeSet<String> {
    let source = program(policy, code);
    let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{code}"));
    let (ty, name) = (0, "link".to_string());
    let link = Value::Resource { ty, name, id: 7 };
    every_run::stuck_from(&program, entry, &[link], code)
}

/// Some run breaks the policy, each that does for a reason that begins so. The
/// checker accepts the program without the policy alone, and refuses it with the
/// policy at this place, for a reason that some run gives.
#[track_caller]
fn broken(policy: &str, code: &str, why: &str, at: &str) {
    let said = stuck(policy, code);
    assert!(!said.is_empty(), "no run is stuck\n{code}");
    for said in &said {
        assert!(said.starts_with(why), "{said}\nis not\n{why}\n{code}");
    }
    let (place, message) = refusal(policy, code, "PL6");
    // The checker knows no numbers of links.
    let said: BTreeSet<String> = said.iter().map(|said| without_number(said)).collect();
    let does =
        message
            .replacen(" may begin ", " begins ", 1)
            .replacen(" may complete ", " completes ", 1);
    assert!(said.contains(&does), "{does}\nis none of {said:#?}\n{code}");
    assert_eq!(place, at, "{message}\n{code}");
}

/// Some run breaks the policy because a control completes after it stored the
/// link, and the checker refuses the program where it does that.
#[track_caller]
fn stored(policy: &str, code: &str, why: &str, at: &str) {
    let said = stuck(policy, code);
    assert!(!said.is_empty(), "no run is stuck\n{code}");
    for said in &said {
        assert!(said.starts_with(why), "{said}\nis not\n{why}\n{code}");
    }
    let (place, message) = refusal(policy, code, "PL7");
    let says = "may put the `link` that it is given into a store";
    assert!(message.contains(says), "{message}\n{code}");
    assert_eq!(place, at, "{message}\n{code}");
}

/// `link#1` as `link`.
fn without_number(said: &str) -> String {
    let (before, after) = said.split_once('#').expect("the number of a link");
    let after = after.trim_start_matches(|at: char| at.is_ascii_digit());
    format!("{before}{after}")
}

/// The refusal, without its counterexample: where it is and what it says.
#[track_caller]
fn refusal(policy: &str, code: &str, clause: &str) -> (String, String) {
    verdict("", code).unwrap_or_else(|error| panic!("refused without a policy: {error}\n{code}"));
    let error = verdict(policy, code).expect_err("the policy is not kept");
    assert_eq!(error.clause, clause, "{error}\n{code}");
    let message = error.message.split(STORES).next().expect("a message");
    let message = message.split(" (`").next().expect("a message");
    let line = error.line as usize - HOST.lines().count() - 1;
    (format!("{}:{line}", error.control), message.to_string())
}

/// No run breaks the policy, and the checker accepts it with a certificate that
/// needs each of its entries.
#[track_caller]
fn kept(policy: &str, code: &str) {
    assert_eq!(stuck(policy, code), BTreeSet::new(), "{code}");
    let checked = verdict(policy, code).unwrap_or_else(|error| panic!("{error}\n{code}"));
    checked.revalidate().expect("valid certificates");
    policy_tables::every_entry_is_needed(&checked, code);
    let [followed] = &checked.policies.followed[..] else {
        panic!("one type of resource\n{code}");
    };
    assert_eq!(
        (followed.resource.as_str(), followed.proofs.len()),
        ("link", 1)
    );
    reads_back(&checked);
}

/// The text of the certificates validates, and says what the checker found.
#[track_caller]
fn reads_back(checked: &CheckedProgram) {
    let text = checked.certificate_text().expect("a text");
    assert_eq!(certificate::validate(&text), Ok(checked.count()), "{text}");
    let read = certificate::read(&text).expect("a text");
    let [policed] = &read.policies[..] else {
        panic!("one program\n{text}");
    };
    // Every formula of the two, body by body, in one diagram.
    let mut one = Bdd::new();
    let ours = in_one(&mut one, &checked.policies.followed[0], &|tables| {
        &checked.bodies[tables].bdd
    });
    let theirs = in_one(&mut one, &policed.followed[0], &|tables| {
        &read.bodies[tables].diagram
    });
    assert_eq!(ours, theirs, "{text}");
}

/// The flows and the tables with their formulas in the diagram `one`, where
/// formulas are equivalent exactly when they are one node.
fn in_one<'d>(one: &mut Bdd, of: &Followed, diagram: &dyn Fn(usize) -> &'d Bdd) -> Followed {
    let mut out = of.clone();
    for flow in out.flows.values_mut() {
        let from = diagram(flow.tables);
        for step in flow.blocks.iter_mut().flatten() {
            step.guard = copy(one, from, step.guard);
            let around = match &mut step.act {
                Act::Await(_, _, around) => Some(around),
                Act::Supervise { around, .. } => around.as_mut(),
                _ => None,
            };
            if let Some(around) = around {
                around.sets = copy(one, from, around.sets);
                around.faults = copy(one, from, around.faults);
            }
        }
    }
    let beginnings = out.proofs.iter_mut();
    for beginning in beginnings.flat_map(|proof| &mut proof.table.beginnings) {
        let from = diagram(of.flows[&beginning.body].tables);
        for histories in beginning.heads.values_mut().flat_map(BTreeMap::values_mut) {
            *histories = copy(one, from, *histories);
        }
    }
    for flow in out.flows.values_mut() {
        flow.tables = 0;
    }
    out
}

/// Copies a formula of `from` into `into`.
fn copy(into: &mut Bdd, from: &Bdd, formula: Formula) -> Formula {
    if formula == bdd::FALSE || formula == bdd::TRUE {
        return formula;
    }
    let node = from.node(formula);
    let (low, high) = (copy(into, from, node.low), copy(into, from, node.high));
    let test = into.variable(node.var);
    let when = into.and(test, high);
    let unless = into.minus(low, test);
    into.or(when, unless)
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
    broken(
        TO_AND_FRO,
        &format!("{TWICE}{FAILS}{code}"),
        PROBE_OUT,
        "f:12",
    );

    // A member is stopped by the fault of the control that lent it the link.
    let lent = "⊤ ▷ spawn twice(&~l) into jobs\n    ⊤ ▷ d : Δ await shaky() ▸ ok";
    let code = again("twice", lent);
    broken(TO_AND_FRO, &format!("{TWICE}{code}"), PROBE_OUT, "f:9");

    // The host has completed the operation, and the fault of a member comes
    // before the task has its turn.
    let policy = "\
policy p(l: link) {
  home { pull(l) ▸ got → out }
  out { probe(l) → ⊥ }
}";
    let completed = "⊤ ▷ spawn fails() into jobs\n    ⊤ ▷ d : Δ await pull(&~l) ▸ got";
    let code = again("fails", completed);
    broken(policy, &format!("{FAILS}{code}"), PROBE_OUT, "f:8");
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
    broken(new, &code, why, "f:6");
    let old = "\
policy p(l: link) {
  new { send(l) ▸ sent → known │ lost → known }
  known { probe(l) → ⊥ }
}";
    let why = "`probe` begins in the state `known` of the policy `p` of `link#1`";
    broken(old, &code, why, "f:6");

    let posts = format!(
        "{DIAL}
⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ s : Δ post(parcel {{1, l}}) ▸ back {{to}}
⊤ ▷ q : Δ probe(&to) ▸ done
⊤ ▷ h : Δ hang_up(to) ▸ done"
    );
    broken(ONCE, &f("control", &posts), PROBE_IN_USED, "f:6");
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
    stored(policy, &format!("{keep}{code}"), parked, "keep:2");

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
    stored(policy, &format!("{keep}{code}"), parked, "keep:3");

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
    stored(policy, &format!("{shared}{code}"), parked, "keep:2");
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
    broken(ONCE, &same, PROBE_IN_USED, "f:8");
    kept(ONCE, &other);

    let read_first = "\
policy p(l: link) {
  new { read(l) ▸ done → used probe(l) → ⊥ }
  used {}
}";
    let new = "`probe` begins in the state `new` of the policy `p` of `link#2`";
    broken(read_first, &other, new, "f:10");
    kept(read_first, &same);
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
    broken(ONCE, &code("a"), &used(1), "f:7");
    broken(ONCE, &code("b"), &used(2), "f:7");
}

/// Reads `l` and then does `rest`, which asks for the same link in its last `probe`. The
/// program that only looks at `l` first is accepted.
#[track_caller]
fn follows(head: &str, more: &str, rest: &str) {
    let code = |read: &str| {
        let body = format!("{DIAL}\n⊤ ▷ r : Δ {read} ▸ done\n{rest}");
        format!("{}{more}", f(head, &body))
    };
    kept(ONCE, &code("peek(&l)"));
    let code = code("read(&~l)");
    let mut asks = code.lines().rev();
    let after = asks.position(|line| line.contains("probe("));
    let line = code.lines().count() - after.expect("a `probe`");
    broken(ONCE, &code, PROBE_IN_USED, &format!("f:{line}"));
}

/// [PL7]: a value that moves takes the states of its resources along, through
/// names, structs, variants, captured outcomes and loops.
#[test]
fn a_resource_is_followed_where_it_moves() {
    let ends = "\n⊤ ▷ q : Δ probe(&it) ▸ done\n⊤ ▷ h : Δ hang_up(it) ▸ done";
    let moves = [
        "⊤ ▷ it : link := l",
        "⊤ ▷ ~it : link := l\n⊤ ▷ x : link := it\n⊤ ▷ it ← x",
        "⊤ ▷ p : parcel := parcel {1, l}\n⊤ ▷ parcel {n, it} := p",
        "⊤ ▷ s : slot := slot.full {l}\n⊤ ▷ t : Δ slot(s) ▸ full {it} │ free\nt.free ▷ ■ ok",
        "⊤ ▷ o3 : Δ dial() ▸ up {x}
⊤ ▷ s : slot := slot.full {l}
⊤ ▷ d : deep := deep.two {parcel {2, x}, s}
⊤ ▷ t : Δ deep(d) ▸ one │ two {p, it2}
t.one ▷ ■ ok
⊤ ▷ parcel {n, y} := p
⊤ ▷ h2 : Δ hang_up(y) ▸ done
⊤ ▷ t2 : Δ slot(it2) ▸ full {it} │ free
t2.free ▷ ■ ok",
        "⊤ ▷ o2 := capture passes(l)\n⊤ ▷ t : Δ outcome(o2) ▸ ok {it}",
        "⊤ ▷ t : ↻ round(c : link := l, n : u8 := 2) {
  ⊤ ▷ z : ? n = 0
  z.true ▷ □ out {c}
  ⊤ ▷ ↑ round(c, n - 1)
} ▸ out {it}",
    ];
    let more = "\
variant slot {full {to: link} │ free}
variant deep {one │ two {p: parcel, s: slot}}
control passes(at: link) ■ {ok {back: link}} uses net
  ⊤ ▷ ■ ok {at}
";
    for rest in moves {
        follows("control", more, &format!("{rest}{ends}"));
    }
}

/// [PL7]: a store has the states of every resource that the program puts into
/// one, and what comes out of one, or is lent from it, can be in each.
#[test]
fn a_store_has_the_states_of_all_that_is_put_in_one() {
    let ends = "\n⊤ ▷ h : Δ hang_up(it) ▸ done";
    let ways = [
        "⊤ ▷ ~v : [link] := [l]
⊤ ▷ t : Δ pop(&~v) ▸ item {it} │ empty
⊤ ▷ z : Δ scrap(v) ▸ done
t.empty ▷ ■ ok
⊤ ▷ q : Δ probe(&it) ▸ done",
        "⊤ ▷ ~v : [link] := []
⊤ ▷ u : Δ push(&~v, l) ▸ done
⊤ ▷ ⊢ len(v) = 1
⊤ ▷ q : Δ probe(&v[0]) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {it}",
        "⊤ ▷ v : [link] := [l]
⊤ ▷ r := &v[0]
⊤ ▷ q : Δ probe(r) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {it}",
        "⊤ ▷ c : cell⟨link⟩ := cell(l)
⊤ ▷ it : link := contents(c)
⊤ ▷ q : Δ probe(&it) ▸ done",
        "⊤ ▷ v : [parcel] := [parcel {1, l}]
⊤ ▷ q : Δ probe(&v[0].l) ▸ done
⊤ ▷ z : Δ scrap_all(v) ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {it}",
        "⊤ ▷ v : [slot] := [slot.full {l}]
⊤ ▷ t : Δ slot(&v[0]) ▸ full {r} │ free
t.full ▷ q : Δ probe(r) ▸ done
⊤ ▷ z : Δ scrap_slots(v) ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {it}",
        "⊤ ▷ b : box⟨slot⟩ := box(slot.full {l})
⊤ ▷ t : Δ slot(b) ▸ full {it} │ free
t.free ▷ ■ ok
⊤ ▷ q : Δ probe(&it) ▸ done",
        "⊤ ▷ t : Δ slot(box(slot.full {l})) ▸ full {it} │ free
t.free ▷ ■ ok
⊤ ▷ q : Δ probe(&it) ▸ done",
        "⊤ ▷ b : box⟨slot⟩ := box(slot.full {l})
⊤ ▷ t : Δ slot(&b) ▸ full {r} │ free
t.full ▷ q : Δ probe(r) ▸ done
⊤ ▷ t2 : Δ slot(b) ▸ full {it} │ free
t2.free ▷ ■ ok",
        "⊤ ▷ ~m : u8 ⇀ link := ∅
⊤ ▷ u : Δ insert(&~m, 1, l) ▸ inserted │ replaced {old}
u.replaced ▷ h2 : Δ hang_up(old) ▸ done
⊤ ▷ k : u8 := 1
⊤ ▷ t : Δ get(&m, &k) ▸ found {r} │ missing
t.found ▷ q : Δ probe(r) ▸ done
⊤ ▷ z : Δ scrap_map(m) ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {it}",
    ];
    let more = "\
variant slot {full {to: link} │ free}
extern control scrap_all(all: [parcel]) ■ {done} uses net
extern control scrap_slots(all: [slot]) ■ {done} uses net
extern control scrap_map(all: u8 ⇀ link) ■ {done} uses net
";
    for rest in ways {
        follows("control", more, &format!("{rest}{ends}"));
    }
}

/// [PL7]: an operation through a borrow leads what lies in the store. The
/// borrow has one state from its binding on, and the store has them all.
#[test]
fn what_is_lent_from_a_store_is_led_there() {
    let code = |reads: &str, asks: &str| {
        f(
            "control",
            &format!(
                "⊤ ▷ o : Δ dial() ▸ up {{first}}
⊤ ▷ ~v : [link] := [first]
⊤ ▷ r := &~v[0]
⊤ ▷ a : Δ {reads} ▸ done
⊤ ▷ q : Δ probe({asks}) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done"
            ),
        )
    };
    for reads in ["read(&~r)", "reads(&~r)"] {
        for asks in ["&r", "&v[0]"] {
            let reads_it = "\
control reads(at: &~link) ■ {done} uses net
  ⊤ ▷ r : Δ read(&~at) ▸ done
  ⊤ ▷ ■ done
";
            broken(
                ONCE,
                &format!("{reads_it}{}", code(reads, asks)),
                PROBE_IN_USED,
                "f:9",
            );
        }
    }
    // It is asked in the state that the operation led to, and in no other.
    let read_first = "\
policy p(l: link) {
  new { read(l) ▸ done → used probe(l) → ⊥ }
  used {}
}";
    kept(read_first, &code("read(&~r)", "&r"));
    // Another borrow of the store may be of another link, for all that the
    // checker knows.
    let code = code("read(&~r)", "&v[0]");
    assert_eq!(stuck(read_first, &code), BTreeSet::new());
    let (place, message) = refusal(read_first, &code, "PL6");
    assert_eq!(place, "f:6");
    assert!(
        message.starts_with("`probe` may begin in the state `new`"),
        "{message}"
    );
}

/// Some run breaks the policy, and the refusal is at this place and needs these
/// states of stores, no more and no fewer. A line is one of the code.
#[track_caller]
fn needs((entry, given): (&str, &[Value]), code: &str, at: &str, stores: &[&str]) {
    let whole = load(&program(ONCE, code)).unwrap_or_else(|error| panic!("{error}\n{code}"));
    let said = every_run::stuck_from(&whole, entry, given, code);
    assert!(!said.is_empty(), "no run is stuck\n{code}");
    let error = verdict(ONCE, code).expect_err("the policy is not kept");
    let host = HOST.lines().count() + 1;
    let place = format!("{}:{}", error.control, error.line as usize - host);
    assert_eq!(
        error.message.contains(STORES),
        !stores.is_empty(),
        "{error}"
    );
    let named = error.message.split_once(STORES).map_or("", |(_, all)| {
        all.strip_suffix(')').expect("the states stand at the end")
    });
    // `f`:3 of the code is a later line of the program.
    let mut lines = String::new();
    let mut rest = named;
    while let Some((before, after)) = rest.split_once("`:") {
        let end = after.find(' ').expect("what it does");
        let line = after[..end].parse::<usize>().expect("a line") - host;
        lines.push_str(&format!("{before}`:{line}"));
        rest = &after[end..];
    }
    lines.push_str(rest);
    assert_eq!(
        (&*place, &*lines),
        (at, &*stores.join("; ")),
        "{error}\n{code}"
    );
}

/// [PL7]: a refusal names the states of stores that it needs, each with the
/// first statement that leaves a resource there so, and no other.
#[test]
fn a_refusal_says_where_stores_have_a_state_from() {
    let put = "⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ v : [link] := [l]
⊤ ▷ q : Δ probe(&v[0]) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done";
    let used = "`f`:5 leaves a `link` in the state `used` in a store on history [o.up, r.done]";
    let code = f("control", &format!("{DIAL}\n{put}"));
    needs(("f", &[]), &code, "f:6", &[used]);
    // Another one is there in the first state, and has nothing to do with it.
    let new = "⊤ ▷ o2 : Δ dial() ▸ up {l2}\n⊤ ▷ w : [link] := [l2]\n⊤ ▷ z2 : Δ scrap(w) ▸ done";
    let code = f("control", &format!("{DIAL}\n{put}\n{new}"));
    needs(("f", &[]), &code, "f:6", &[used]);
    // It is led where it lies, and was put there before.
    let code = f(
        "control",
        &format!(
            "{DIAL}
⊤ ▷ ~v : [link] := [l]
⊤ ▷ r : Δ read(&~v[0]) ▸ done
⊤ ▷ q : Δ probe(&v[0]) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done"
        ),
    );
    let both = [
        "`f`:4 leaves a `link` in the state `new` in a store on history [o.up]",
        "`f`:5 leaves a `link` in the state `used` in a store on history [o.up, r.done] with len(v) = 1",
    ];
    needs(("f", &[]), &code, "f:6", &both);
    // A control that is given it puts it there.
    let keep = "\
control keep(l: link) ■ {ok} uses net
  ⊤ ▷ v : [link] := [l]
  ⊤ ▷ q : Δ probe(&v[0]) ▸ done
  ⊤ ▷ z : Δ scrap(v) ▸ done
  ⊤ ▷ ■ ok
";
    let code = f(
        "control",
        &format!("{DIAL}\n⊤ ▷ r : Δ read(&~l) ▸ done\n⊤ ▷ k : Δ keep(l) ▸ ok"),
    );
    let kept = "`keep`:2 leaves a `link` in the state `used` in a store on the entry history (`f`:10 runs `keep` with a `link` in the state `used` on history [o.up, r.done])";
    needs(("f", &[]), &format!("{keep}{code}"), "keep:3", &[kept]);
    // The host starts the control with stores.
    let given = "\
control g(v: [link]) ■ {ok} uses net
  ⊤ ▷ ~w : [link] := v
  ⊤ ▷ t : Δ pop(&~w) ▸ item {first} │ empty
  t.item ▷ ~it : link := first
  t.item ▷ r : Δ read(&~it) ▸ done
  t.item ▷ q : Δ probe(&it) ▸ done
  t.item ▷ h : Δ hang_up(it) ▸ done
  ⊤ ▷ z : Δ scrap(w) ▸ done
  ⊤ ▷ ■ ok
";
    let (ty, name) = (0, "link".to_string());
    let link = Value::Resource { ty, name, id: 7 };
    let host = "the host gives `g` a store with a `link` in the state `new`";
    needs(("g", &[Value::Vector(vec![link])]), given, "g:6", &[host]);
    // The second refusal needs no store, and is the one that is given.
    let alone = "⊤ ▷ o2 : Δ dial() ▸ up {second}
⊤ ▷ ~l2 : link := second
⊤ ▷ r2 : Δ read(&~l2) ▸ done
⊤ ▷ q2 : Δ probe(&l2) ▸ done
⊤ ▷ h2 : Δ hang_up(l2) ▸ done";
    let code = f("control", &format!("{DIAL}\n{put}\n{alone}"));
    needs(("f", &[]), &code, "f:11", &[]);
}

/// Ends a set `jobs` whose members exit with `ok`.
const DRAIN: &str = "\
⊤ ▷ all : ↻ drain() {
  ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
  n.ok ▷ ↑ drain()
  n.empty ▷ □ over
} ▸ over";

/// [PL2], [PL7]: the summary of a control says for each alternative in which
/// state the link is that it was lent, or was given and gives back.
#[test]
fn a_summary_has_the_states_by_alternative() {
    let tries = "\
control tries(at: &~link, n: u8) ■ {did │ did_not} uses net
  ⊤ ▷ z : ? n = 0
  z.true ▷ ■ did_not
  ⊤ ▷ r : Δ read(&~at) ▸ done
  ⊤ ▷ ■ did
control takes(it: link, n: u8) ■ {same {back: link} │ other {new: link} │ none} uses net
  ⊤ ▷ ~l : link := it
  ⊤ ▷ r : Δ tries(&~l, n) ▸ did │ did_not
  r.did_not ▷ ■ same {l}
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ z : ? n = 1
  z.true ▷ ■ none
  ⊤ ▷ o : Δ dial() ▸ up {new}
  ⊤ ▷ ■ other {new}
";
    let tried = |asks: &str| {
        let body = format!("{DIAL}\n⊤ ▷ t : Δ tries(&~l, 7) ▸ did │ did_not\n{asks}{HANG_UP}");
        format!("{tries}{}", f("control", &body))
    };
    kept(ONCE, &tried("t.did_not ▷ q : Δ probe(&l) ▸ done\n"));
    broken(
        ONCE,
        &tried("⊤ ▷ q : Δ probe(&l) ▸ done\n"),
        PROBE_IN_USED,
        "f:19",
    );

    // Both links that come back can be asked for, and read.
    let taken = "\
⊤ ▷ t : Δ takes(l, 7) ▸ same {a} │ other {a} │ none
t.none ▷ ■ ok
⊤ ▷ q : Δ probe(&a) ▸ done
⊤ ▷ ~b : link := a
⊤ ▷ r : Δ read(&~b) ▸ done
⊤ ▷ h : Δ hang_up(b) ▸ done";
    kept(
        ONCE,
        &format!("{tries}{}", f("control", &format!("{DIAL}\n{taken}"))),
    );
    let read_before = format!(
        "{DIAL}\n⊤ ▷ r : Δ read(&~l) ▸ done\n⊤ ▷ t : Δ tries(&~l, 7) ▸ did │ did_not\n{HANG_UP}"
    );
    let code = format!("{tries}{}", f("control", &read_before));
    let twice = "\
policy p(l: link) {
  new { read(l) ▸ done → used }
  used { read(l) → ⊥ }
}";
    let why = "`read` begins in the state `used` of the policy `p` of `link#1`";
    broken(twice, &code, why, "tries:4");
}

/// [PL6]: the completion of an operation, and of a control of the program, is
/// asked for each way in which it can end.
#[test]
fn a_completion_can_be_forbidden() {
    let uses = "\
control wraps(at: &~link) ■ {ok │ no} faults uses net
  ⊤ ▷ b : Δ bump(&~at) ▸ done
  ⊤ ▷ ■ ok
";
    let code = |operation: &str| {
        let with = if operation == "wraps" {
            "ok │ no"
        } else {
            "done"
        };
        let body = format!("{DIAL}\n⊤ ▷ u : Δ {operation}(&~l) ▸ {with}\n{HANG_UP}");
        format!("{uses}{}", f("control", &body))
    };
    let line = |operation: &str, steps: &str| {
        format!("policy p(l: link) {{ on {{ {operation}(l) ▸ {steps} }} }}")
    };
    let why = |operation: &str, with: &str| {
        format!(
            "`{operation}` completes with `{with}` in the state `on` of the policy `p` of `link#1`"
        )
    };
    let cases = [
        ("bump", "done → on │ fault → ⊥", Some("fault")),
        ("bump", "done → ⊥ │ fault → on", Some("done")),
        ("wraps", "ok → ⊥ │ no → on │ fault → on", Some("ok")),
        ("wraps", "ok → on │ no → on │ fault → ⊥", Some("fault")),
        // Its body never gives this one.
        ("wraps", "ok → on │ no → ⊥ │ fault → on", None),
    ];
    for (operation, steps, with) in cases {
        match with {
            Some(with) => {
                let why = why(operation, with);
                broken(&line(operation, steps), &code(operation), &why, "f:7");
            }
            None => kept(&line(operation, steps), &code(operation)),
        }
    }
    let effect = "policy p(l: link) { on { read(l) ▸ done → on uses net → ⊥ } }";
    let why = "`bump` begins in the state `on` of the policy `p` of `link#1`: `uses net → ⊥`";
    broken(effect, &code("bump"), why, "f:7");
}

/// [E-Step]: a control that gives back what it was given by value leads it by
/// its completion. Another link that it gives takes no step.
#[test]
fn a_control_leads_what_it_gives_back() {
    let passes = |gives: &str| {
        format!(
            "\
control passes(at: link) ■ {{ok {{back: link}}}} uses net
  ⊤ ▷ o : Δ dial() ▸ up {{new}}
  ⊤ ▷ h : Δ hang_up({}) ▸ done
  ⊤ ▷ ■ ok {{{gives}}}
{}",
            if gives == "at" { "new" } else { "at" },
            f(
                "control",
                &format!(
                    "{DIAL}
⊤ ▷ s : Δ passes(l) ▸ ok {{it}}
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done"
                )
            )
        )
    };
    let policy = "\
policy p(l: link) {
  new { passes(l) ▸ ok → passed }
  passed { probe(l) → ⊥ }
}";
    kept(policy, &passes("new"));
    let why = "`probe` begins in the state `passed` of the policy `p` of `link#1`";
    broken(policy, &passes("at"), why, "f:9");
}

/// [PL7]: what a member was given comes back in its payload, and what it was
/// lent is back once the set is drained, in a state in which it can end.
#[test]
fn a_member_gives_back_what_it_had() {
    let job = |does: &str| {
        format!(
            "\
async control job(at: link) ■ {{ok {{back: link}}}} uses net
  ⊤ ▷ ~l : link := at
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ r : Δ {does} ▸ done
  ⊤ ▷ ■ ok {{l}}
async control lent(l: &~link) ■ {{ok}} uses net
  ⊤ ▷ a : Δ await pull(&~l) ▸ got
  ⊤ ▷ b : Δ await pull(&~l) ▸ got
  ⊤ ▷ r : Δ {does} ▸ done
  ⊤ ▷ ■ ok
"
        )
    };
    let given = f(
        "async control",
        &format!(
            "{DIAL}
⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
⊤ ▷ spawn job(l) into jobs
⊤ ▷ all : ↻ drain() {{
  ⊤ ▷ n : Δ await next(jobs) ▸ ok {{it}} │ empty
  n.empty ▷ □ over
  ⊤ ▷ q : Δ probe(&it) ▸ done
  ⊤ ▷ h : Δ hang_up(it) ▸ done
  ⊤ ▷ ↑ drain()
}} ▸ over"
        ),
    );
    kept(ONCE, &format!("{}{given}", job("peek(&l)")));
    broken(
        ONCE,
        &format!("{}{given}", job("read(&~l)")),
        PROBE_IN_USED,
        "f:19",
    );

    let lent = f(
        "async control",
        &format!(
            "{DIAL}
⊤ ▷ ~jobs : tasks⟨lent⟩ := tasks⟨lent⟩()
⊤ ▷ spawn lent(&~l) into jobs
{DRAIN}
⊤ ▷ q : Δ probe(&l) ▸ done
{HANG_UP}"
        ),
    );
    kept(ONCE, &format!("{}{lent}", job("peek(&l)")));
    broken(
        ONCE,
        &format!("{}{lent}", job("read(&~l)")),
        PROBE_IN_USED,
        "f:21",
    );
    // The member leaves the state in which nobody may ask before it ends.
    kept(TO_AND_FRO, &format!("{}{lent}", job("peek(&l)")));
}

/// [PL7]: a link that is lent shared stays with its owner too.
#[test]
fn a_member_that_only_looks_changes_nothing() {
    let code = |before: &str| {
        let body = format!(
            "{DIAL}
⊤ ▷ r : Δ {before} ▸ done
⊤ ▷ ~jobs : tasks⟨looks⟩ := tasks⟨looks⟩()
⊤ ▷ spawn looks(&l) into jobs
⊤ ▷ spawn looks(&l) into jobs
⊤ ▷ q : Δ peek(&l) ▸ done
{DRAIN}
{HANG_UP}"
        );
        let looks = "\
async control looks(at: &link) ■ {ok} uses net
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ q : Δ probe(&at) ▸ done
  ⊤ ▷ ■ ok
";
        format!("{looks}{}", f("async control", &body))
    };
    kept(ONCE, &code("peek(&l)"));
    broken(ONCE, &code("read(&~l)"), PROBE_IN_USED, "looks:3");
}

/// [E-First]: the operation that completes leads its link, one that is
/// withdrawn does not, and the form's `cancelled` leads each.
#[test]
fn await_first_leads_what_completes() {
    let host = "\
extern async control ask(from: &~link) ■ {got │ cancelled} uses net
extern async control pass(to: link) ■ {ok {back: link} │ cancelled} uses net
";
    let code = |asks: &str| {
        let body = format!(
            "{DIAL}
⊤ ▷ o2 : Δ dial() ▸ up {{second}}
⊤ ▷ ~k : link := second
⊤ ▷ d : Δ await first {{ a : ask(&~l) ▸ got b : ask(&~k) ▸ got }} ▸ cancelled
{asks}
⊤ ▷ h2 : Δ hang_up(k) ▸ done
{HANG_UP}"
        );
        format!("{host}{}", f("async control", &body))
    };
    let policy = |cancelled: &str| {
        format!(
            "\
policy p(l: link) {{
  new {{ ask(l) ▸ got → used │ cancelled → {cancelled} }}
  used {{ probe(l) → ⊥ }}
}}"
        )
    };
    kept(&policy("new"), &code("a.got ▷ q : Δ probe(&k) ▸ done"));
    kept(
        &policy("new"),
        &code("d.cancelled ▷ q : Δ probe(&k) ▸ done"),
    );
    broken(
        &policy("new"),
        &code("a.got ▷ q : Δ probe(&l) ▸ done"),
        PROBE_IN_USED,
        "f:9",
    );
    broken(
        &policy("used"),
        &code("d.cancelled ▷ q : Δ probe(&k) ▸ done"),
        PROBE_IN_USED,
        "f:9",
    );

    // What is given by value comes back, or is released.
    let body = format!(
        "{DIAL}
⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ d : Δ await first {{ a : pass(l) ▸ ok {{it}} }} ▸ cancelled
d.cancelled ▷ ■ ok
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done"
    );
    let code = format!("{host}{}", f("async control", &body));
    broken(ONCE, &code, PROBE_IN_USED, "f:9");
}

/// [V6]: a resource is not asked for on a history that cannot happen, and the
/// certificate rests on the proof of that.
#[test]
fn a_history_that_cannot_happen_asks_nothing() {
    let code = |n: u8| {
        let body = format!(
            "{DIAL}
⊤ ▷ n : u8 := {n}
⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ z : ? n = 0
z.true ▷ q : Δ probe(&l) ▸ done
{HANG_UP}"
        );
        f("control", &body)
    };
    broken(ONCE, &code(0), PROBE_IN_USED, "f:7");
    kept(ONCE, &code(3));
    let checked = verdict(ONCE, &code(3)).expect("accepted");
    assert_eq!(policy_tables::rests_on_proofs(&checked), Some(true));
}

/// Reads `l`, and does `lends` in a boundary that begins the loop again after
/// a fault, where `probe` asks for `l` first.
fn once_more(before: &str, lends: &str) -> String {
    f(
        "async control",
        &format!(
            "{DIAL}{before}
⊤ ▷ x : ↻ once() {{
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ w : boundary {{
    {lends}
  }} contingency (m : string) {{
    ⊤ ▷ recover ↑ once
  }}
  ⊤ ▷ □ over
}} ▸ over
{HANG_UP}"
        ),
    )
}

/// [E-First], [E-Fault]: an operand faults, and what another one was lent is
/// as it was, since nothing completed for it.
#[test]
fn an_operand_faults_beside_the_one_that_has_the_link() {
    let host = "\
extern async control ask(from: &~link) ■ {got │ cancelled} uses net
extern async control frail() ■ {ok │ cancelled} faults uses net
";
    let policy = |asked: &str| {
        format!(
            "\
policy p(l: link) {{
  new {{ read(l) ▸ done → used }}
  used {{ ask(l) ▸ got → asked │ cancelled → asked{asked} }}
  asked {{}}
}}"
        )
    };
    let lends = "⊤ ▷ d : Δ await first { a : ask(&~l) ▸ got b : frail() ▸ ok } ▸ cancelled";
    let code = format!("{host}{}", once_more("", lends));
    broken(&policy(" probe(l) → ⊥"), &code, PROBE_IN_USED, "f:7");
    kept(&policy(""), &code);
}

/// [PL7]: an operation faults that was lent one of two places, and the other
/// one is as it was.
#[test]
fn an_operation_faults_with_a_borrow_of_one_of_two_places() {
    let coin = "extern control coin() ■ {heads │ tails} uses net\n";
    let before = "
⊤ ▷ o2 : Δ dial() ▸ up {second}
⊤ ▷ ~k : link := second
⊤ ▷ b : Δ coin() ▸ heads │ tails";
    let lends = "b.heads ▷ z := &~l
    b.tails ▷ z := &~k
    ⊤ ▷ d : Δ bump(z) ▸ done";
    let policy = |asked: &str| {
        format!(
            "\
policy p(l: link) {{
  new {{ read(l) ▸ done → used }}
  used {{ bump(l) ▸ done → led │ fault → led{asked} }}
  led {{}}
}}"
        )
    };
    let code = once_more(before, lends)
        .replace(HANG_UP, &format!("⊤ ▷ h2 : Δ hang_up(k) ▸ done\n{HANG_UP}"));
    let code = format!("{coin}{code}");
    broken(&policy(" probe(l) → ⊥"), &code, PROBE_IN_USED, "f:9");
    kept(&policy(""), &code);
}

/// [PL3]: a loop holds a link in each state in which an iteration can leave
/// it, and an outer name as well as a parameter.
#[test]
fn a_loop_goes_round_with_the_states() {
    let around = |does: &str, asks: &str| {
        f(
            "control",
            &format!(
                "{DIAL}
⊤ ▷ t : ↻ round(n : u8 := 2) {{
  ⊤ ▷ z : ? n = 0
  z.true ▷ □ out
  {asks}⊤ ▷ r : Δ {does} ▸ done
  ⊤ ▷ ↑ round(n - 1)
}} ▸ out
{HANG_UP}"
            ),
        )
    };
    let asks = "⊤ ▷ q : Δ probe(&l) ▸ done\n  ";
    kept(ONCE, &around("peek(&l)", asks));
    broken(ONCE, &around("read(&~l)", asks), PROBE_IN_USED, "f:7");
    kept(ONCE, &around("read(&~l)", ""));

    let parameter = |does: &str| {
        f(
            "control",
            &format!(
                "{DIAL}
⊤ ▷ t : ↻ round(~c : link := l, n : u8 := 2) {{
  ⊤ ▷ z : ? n = 0
  z.true ▷ □ out {{c}}
  ⊤ ▷ q : Δ probe(&c) ▸ done
  ⊤ ▷ r : Δ {does} ▸ done
  ⊤ ▷ ↑ round(c, n - 1)
}} ▸ out {{it}}
⊤ ▷ h : Δ hang_up(it) ▸ done"
            ),
        )
    };
    kept(ONCE, &parameter("peek(&c)"));
    broken(ONCE, &parameter("read(&~c)"), PROBE_IN_USED, "f:7");

    // Each iteration has a link of its own under one name.
    let own = f(
        "control",
        "⊤ ▷ t : ↻ round(n : u8 := 2) {
  ⊤ ▷ z : ? n = 0
  z.true ▷ □ out
  ⊤ ▷ o : Δ dial() ▸ up {first}
  ⊤ ▷ ~l : link := first
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ ↑ round(n - 1)
} ▸ out",
    );
    kept(ONCE, &own);
}

/// [PL7], [W4]: a marked parameter of a boundary has another link where the
/// work faults than the one that was given for it: one that the work has
/// dialled, or one that another parameter was given. The contingency can put
/// one there too.
#[test]
fn a_marked_parameter_has_the_link_that_was_assigned_to_it() {
    let program = |head: &str, work: &str, contingency: &str, before: &str| {
        let boundary = format!(
            "\
boundary guards({head} {{
{work}
  ⊤ ▷ fault \"x\"
}} contingency (m : string) {{
{contingency}  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ terminate
}}
"
        );
        let body = format!(
            "{DIAL}
⊤ ▷ o2 : Δ dial() ▸ up {{other}}
⊤ ▷ ~second : link := other
⊤ ▷ r : Δ {before} ▸ done
⊤ ▷ supervise guards(l, second)"
        );
        format!("{boundary}{}", f("control", &body))
    };
    let own = |does: &str| {
        let work = format!(
            "\
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ h2 : Δ hang_up(k) ▸ done
  ⊤ ▷ o : Δ dial() ▸ up {{first}}
  ⊤ ▷ ~mine : link := first
  ⊤ ▷ r : Δ {does} ▸ done
  ⊤ ▷ l ← mine"
        );
        program("~l: link, k: link) retains l", &work, "", "peek(&l)")
    };
    kept(ONCE, &own("peek(&mine)"));
    broken(
        ONCE,
        &own("read(&~mine)"),
        PROBE_IN_USED,
        "guards contingency:10",
    );

    let given = |before: &str| {
        let work = "  ⊤ ▷ h : Δ hang_up(l) ▸ done\n  ⊤ ▷ l ← k";
        program("~l: link, k: link) retains l", work, "", before)
    };
    kept(ONCE, &given("read(&~l)"));
    broken(
        ONCE,
        &given("read(&~second)"),
        PROBE_IN_USED,
        "guards contingency:6",
    );

    let after = |before: &str| {
        let puts = "  ⊤ ▷ h0 : Δ hang_up(l) ▸ done\n  ⊤ ▷ l ← k\n";
        let work = "  ⊤ ▷ p : Δ peek(&l) ▸ done";
        program("~l: link, k: link) retains l, k", work, puts, before)
    };
    kept(ONCE, &after("read(&~l)"));
    broken(
        ONCE,
        &after("read(&~second)"),
        PROBE_IN_USED,
        "guards contingency:7",
    );
}

/// [PL4], [PL7]: a contingency has the link in the states in which a
/// statement of the work may fault. What is in the care of a lexical boundary
/// stays as it was, and so does what a named boundary retains.
#[test]
fn a_contingency_has_what_the_work_had() {
    let care = |before: &str| {
        f(
            "control",
            &format!(
                "{DIAL}
⊤ ▷ r : Δ {before} ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {{second}}
⊤ ▷ ~k : link := second
⊤ ▷ w : boundary {{
  ⊤ ▷ b : Δ bump(&~k) ▸ done
  ⊤ ▷ fault \"x\"
}} contingency [l] (m : string) {{
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ escalate
}}"
            ),
        )
    };
    kept(ONCE, &care("peek(&l)"));
    broken(ONCE, &care("read(&~l)"), PROBE_IN_USED, "f:11");

    let named = |before: &str| {
        let boundary = "\
boundary guards(l: link, k: link) retains l {
  ⊤ ▷ ~mine : link := k
  ⊤ ▷ b : Δ bump(&~mine) ▸ done
  ⊤ ▷ h : Δ hang_up(mine) ▸ done
  ⊤ ▷ h2 : Δ hang_up(l) ▸ done
  ⊤ ▷ terminate
} contingency (m : string) {
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ terminate
}
";
        let body = format!(
            "{DIAL}
⊤ ▷ r : Δ {before} ▸ done
⊤ ▷ o2 : Δ dial() ▸ up {{second}}
⊤ ▷ supervise guards(l, second)"
        );
        format!("{boundary}{}", f("control", &body))
    };
    kept(ONCE, &named("peek(&l)"));
    broken(
        ONCE,
        &named("read(&~l)"),
        PROBE_IN_USED,
        "guards contingency:8",
    );

    // A fault goes through a control, and begins the loop again.
    let again = |does: &str| {
        let fails = format!(
            "\
control fails(at: &~link) ■ {{ok}} faults uses net
  ⊤ ▷ r : Δ {does} ▸ done
  ⊤ ▷ b : Δ bump(&~at) ▸ done
  ⊤ ▷ ■ ok
"
        );
        let body = format!(
            "{DIAL}
⊤ ▷ x : ↻ once() {{
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ w : boundary {{
    ⊤ ▷ d : Δ fails(&~l) ▸ ok
  }} contingency (m : string) {{
    ⊤ ▷ recover ↑ once
  }}
  ⊤ ▷ □ over
}} ▸ over
{HANG_UP}"
        );
        format!("{fails}{}", f("control", &body))
    };
    kept(ONCE, &again("peek(&at)"));
    broken(ONCE, &again("read(&~at)"), PROBE_IN_USED, "f:9");
}

/// [PL7]: a control that others call is asked for the states in which they
/// give it a link, and not for the first. One that nobody calls is asked for
/// that one, and so are those that only call each other.
#[test]
fn a_program_begins_where_nobody_calls() {
    let policy = "\
policy p(l: link) {
  new { read(l) → ⊥ probe(l) ▸ done → asked }
  asked {}
}";
    let policy = policy.replace(
        "probe(l) ▸ done → asked",
        "bump(l) ▸ done → asked │ fault → asked",
    );
    let talks = "\
control talks(at: &~link) ■ {ok} uses net
  ⊤ ▷ r : Δ read(&~at) ▸ done
  ⊤ ▷ ■ ok
";
    let calls = format!("{DIAL}\n⊤ ▷ b : Δ bump(&~l) ▸ done\n⊤ ▷ t : Δ talks(&~l) ▸ ok\n{HANG_UP}");
    kept(&policy, &format!("{talks}{}", f("control", &calls)));

    let alone = format!("{talks}{}", f("control", ""));
    let (place, message) = refusal(&policy, &alone, "PL6");
    assert_eq!(place, "talks:2");
    assert!(
        message.starts_with("`read` may begin in the state `new`"),
        "{message}"
    );

    // Who calls it is never run, since nobody supervises the boundary.
    let unused = "\
boundary unused(l: link) {
  ⊤ ▷ ~mine : link := l
  ⊤ ▷ b : Δ bump(&~mine) ▸ done
  ⊤ ▷ t : Δ talks(&~mine) ▸ ok
  ⊤ ▷ h : Δ hang_up(mine) ▸ done
  ⊤ ▷ terminate
} contingency (m : string) {
  ⊤ ▷ escalate
}
";
    let code = format!("{talks}{unused}{}", f("control", ""));
    let why = "`read` begins in the state `new` of the policy `p` of `link#7`, which forbids it";
    assert_eq!(
        stuck_from(&policy, &code, "talks"),
        [why.to_string()].into()
    );
    let (place, _) = refusal(&policy, &code, "PL6");
    assert_eq!(place, "talks:2");
    // The certificate has to begin there.
    kept(ONCE, &code);
    // With somebody who supervises it, it is asked for what it is given there.
    let supervises = "⊤ ▷ o : Δ dial() ▸ up {first}\n⊤ ▷ supervise unused(first)";
    kept(
        &policy,
        &format!("{talks}{unused}{}", f("control", supervises)),
    );

    let each_other = "\
control ping(at: &~link, n: u8) ■ {ok} uses net
  ⊤ ▷ z : ? n = 0
  z.true ▷ r : Δ read(&~at) ▸ done
  z.true ▷ ■ ok
  ⊤ ▷ t : Δ pong(&~at, n - 1) ▸ ok
  ⊤ ▷ ■ ok
control pong(at: &~link, n: u8) ■ {ok} uses net
  ⊤ ▷ t : Δ ping(&~at, n) ▸ ok
  ⊤ ▷ ■ ok
";
    let (place, _) = refusal(&policy, &format!("{each_other}{}", f("control", "")), "PL6");
    assert_eq!(place, "ping:3");
    // With somebody who calls them they are asked for what they are given.
    let calls = calls.replace("talks(&~l)", "ping(&~l, 3)");
    kept(&policy, &format!("{each_other}{}", f("control", &calls)));
}

/// [PL7]: a stop finds what a control was lent in the states of its own
/// waits, and of those of the controls and the members to which it lends it.
#[test]
fn a_stop_finds_what_was_lent_further() {
    let further = "\
async control awaits(at: &~link) ■ {ok} uses net
  ⊤ ▷ d : Δ await twice(&~at) ▸ ok
  ⊤ ▷ ■ ok
async control spawns(at: &~link) ■ {ok} uses net
  ⊤ ▷ ~jobs : tasks⟨twice⟩ := tasks⟨twice⟩()
  ⊤ ▷ spawn twice(&~at) into jobs
  ⊤ ▷ all : ↻ drain() {
    ⊤ ▷ n : Δ await next(jobs) ▸ ok │ empty
    n.ok ▷ ↑ drain()
    n.empty ▷ □ over
  } ▸ over
  ⊤ ▷ ■ ok
async control looks(at: &link) ■ {ok} uses net
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ ■ ok
";
    let code = |lends: &str| {
        let lends = format!("⊤ ▷ spawn fails() into jobs\n    ⊤ ▷ d : Δ await {lends} ▸ ok");
        format!("{TWICE}{further}{FAILS}{}", again("fails", &lends))
    };
    broken(TO_AND_FRO, &code("awaits(&~l)"), PROBE_OUT, "f:27");
    broken(TO_AND_FRO, &code("spawns(&~l)"), PROBE_OUT, "f:27");
    kept(TO_AND_FRO, &code("looks(&l)"));
}

/// [PL7]: a name can be a borrow of one place or of another, by the branch
/// that bound it. An operation through it leads either.
#[test]
fn a_name_can_refer_to_several_places() {
    let code = |asks: &str| {
        f(
            "control",
            &format!(
                "{DIAL}
⊤ ▷ o2 : Δ dial() ▸ up {{second}}
⊤ ▷ ~k : link := second
⊤ ▷ b : Δ coin() ▸ heads │ tails
b.heads ▷ r := &~l
b.tails ▷ r := &~k
⊤ ▷ d : Δ read(r) ▸ done
{asks} ▸ done
⊤ ▷ h2 : Δ hang_up(k) ▸ done
{HANG_UP}"
            ),
        )
    };
    let coin = "extern control coin() ■ {heads │ tails} uses net\n";
    let code = |asks: &str| format!("{coin}{}", code(asks));
    broken(
        ONCE,
        &code("b.heads ▷ q : Δ probe(&l)"),
        PROBE_IN_USED,
        "f:11",
    );
    broken(
        ONCE,
        &code("b.tails ▷ q : Δ probe(&k)"),
        PROBE_IN_USED,
        "f:11",
    );
    // It is refused though no run breaks it: the history of a binding is
    // forgotten.
    let other = code("b.tails ▷ q : Δ probe(&l)");
    assert_eq!(stuck(ONCE, &other), BTreeSet::new());
    assert_eq!(refusal(ONCE, &other, "PL6").0, "f:11");
}

// What the tables have to say. No line of these policies leads to `⊥`, so
// each program is accepted, and `kept` asks that the kernel refuses its table
// without any one of the entries. Each program has an entry that comes from
// one part of the rule alone.

/// What a contingency can do.
const CONTINGENT: &str = "\
extern control boom() ■ {done} faults uses net
contingent extern control redial() ■ {up {to: link}} uses net
contingent extern control toss(all: [link]) ■ {done} uses net
";
const READ: &str = "policy p(l: link) { new { read(l) ▸ done → used } used {} }";
const PULL: &str =
    "policy p(l: link) { home { pull(l) ▸ got → out } out { pull(l) ▸ got → home } }";

/// A body stores what it was given: itself, by a call, by a member, and in
/// either body of a named boundary.
#[test]
fn a_summary_says_that_a_body_stores_its_resource() {
    let stores = "⊤ ▷ v : [link] := [l]\n  ⊤ ▷ z : Δ scrap(v) ▸ done";
    let keep = |head: &str, body: &str| {
        format!("{head} keep(l: link) ■ {{ok}} faults uses net\n  {body}\n  ⊤ ▷ ■ ok\n")
    };
    let further = format!("control further(l: link) ■ {{ok}} uses net\n  {stores}\n  ⊤ ▷ ■ ok\n");
    let boundary = |work: &str, contingency: &str| {
        format!(
            "boundary b(l: link) retains l {{\n  {work}\n  ⊤ ▷ terminate\n}} contingency (m: string) {{\n  {contingency}\n  ⊤ ▷ terminate\n}}\n"
        )
    };
    let closes = "⊤ ▷ h : Δ hang_up(l) ▸ done";
    let fails = format!(
        "⊤ ▷ v : [link] := []\n  ⊤ ▷ e : Δ boom() ▸ done\n  ⊤ ▷ z : Δ scrap(v) ▸ done\n  {closes}"
    );
    let supervised = "⊤ ▷ supervise b(l)";
    let calls = format!("{DIAL}\n⊤ ▷ k : Δ keep(l) ▸ ok");
    let member = format!(
        "async {further}{}",
        keep(
            "async control",
            &format!(
                "⊤ ▷ ~jobs : tasks⟨further⟩ := tasks⟨further⟩()\n  ⊤ ▷ spawn further(l) into jobs\n  {}",
                DRAIN.replace('\n', "\n  ")
            )
        )
    );
    let programs = [
        (keep("control", stores), "control", calls.clone()),
        (
            format!("{further}{}", keep("control", "⊤ ▷ t : Δ further(l) ▸ ok")),
            "control",
            calls.clone(),
        ),
        (
            format!(
                "{}{}",
                boundary(stores, closes),
                keep("control", supervised)
            ),
            "control",
            calls.clone(),
        ),
        (
            format!(
                "{CONTINGENT}{}{}",
                boundary(&fails, &stores.replace("scrap", "toss")),
                keep("control", supervised)
            ),
            "control",
            calls.clone(),
        ),
        (
            member,
            "async control",
            calls.replace("Δ keep", "Δ await keep"),
        ),
    ];
    for (more, head, body) in programs {
        kept(READ, &format!("{more}{}", f(head, &body)));
    }
}

/// The run goes on in a contingency: after a fault of the statement, and after
/// that of a member. What the contingency makes and stores is followed.
#[test]
fn a_contingency_makes_a_resource() {
    let contingency = "contingency (m : string) {
  ⊤ ▷ o : Δ redial() ▸ up {it}
  ⊤ ▷ v : [link] := [it]
  ⊤ ▷ z : Δ toss(v) ▸ done
  ⊤ ▷ escalate
}";
    let statement = format!("⊤ ▷ w : boundary {{\n  ⊤ ▷ e : Δ boom() ▸ done\n}} {contingency}");
    kept(READ, &format!("{CONTINGENT}{}", f("control", &statement)));
    let member = format!(
        "⊤ ▷ w : boundary {{
  ⊤ ▷ ~jobs : tasks⟨fails⟩ := tasks⟨fails⟩()
  ⊤ ▷ spawn fails() into jobs
  {}
}} {contingency}",
        DRAIN.replace('\n', "\n  ")
    );
    kept(
        READ,
        &format!("{CONTINGENT}{FAILS}{}", f("async control", &member)),
    );
}

/// A store has the states in which something is while it is lent from there: by
/// an operation that faults, while a control waits, and while a member has it.
#[test]
fn a_store_has_what_is_led_in_it() {
    let shelf = "⊤ ▷ o : Δ dial() ▸ up {first}\n⊤ ▷ ~v : [link] := [first]";
    let scrap = "⊤ ▷ z : Δ scrap(v) ▸ done";
    let bump = "policy p(l: link) { new { bump(l) ▸ done → new │ fault → broken } broken {} }";
    let faults = format!(
        "{shelf}
⊤ ▷ w : boundary {{
  ⊤ ▷ b : Δ bump(&~v[0]) ▸ done
}} contingency (m : string) {{
  ⊤ ▷ escalate
}}
{scrap}"
    );
    kept(bump, &f("control", &faults));
    let waits = format!("{shelf}\n⊤ ▷ a : Δ await twice(&~v[0]) ▸ ok\n{scrap}");
    kept(PULL, &format!("{TWICE}{}", f("async control", &waits)));
    let member = format!(
        "{shelf}
⊤ ▷ ~jobs : tasks⟨twice⟩ := tasks⟨twice⟩()
⊤ ▷ spawn twice(&~v[0]) into jobs
{DRAIN}
{scrap}"
    );
    kept(PULL, &format!("{TWICE}{}", f("async control", &member)));
}

/// What a control was lent, at its own waits: before an operation, while a
/// member has it that did not begin yet, and after the set is drained.
#[test]
fn a_summary_has_the_states_at_each_wait() {
    let holds = |body: &str| {
        format!(
            "async control holds(at: &~link) ■ {{ok}} faults uses net\n  {}\n  ⊤ ▷ ■ ok\n",
            body.replace('\n', "\n  ")
        )
    };
    let calls = f(
        "async control",
        &format!("{DIAL}\n⊤ ▷ d : Δ await holds(&~l) ▸ ok\n{HANG_UP}"),
    );
    let reads = "\
async control reads(at: &~link) ■ {ok} uses net
  ⊤ ▷ r : Δ read(&~at) ▸ done
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ ■ ok
";
    kept(
        PULL,
        &format!("{}{calls}", holds("⊤ ▷ a : Δ await pull(&~at) ▸ got")),
    );
    let spawns = format!(
        "⊤ ▷ ~jobs : tasks⟨reads⟩ := tasks⟨reads⟩()
⊤ ▷ spawn reads(&~at) into jobs
{DRAIN}
⊤ ▷ t : Δ await tick() ▸ ok"
    );
    let line =
        "policy p(l: link) { new { read(l) ▸ done → used } used { reads(l) ▸ ok → over } over {} }";
    kept(line, &format!("{reads}{}{calls}", holds(&spawns)));
}

/// A state that a resource has when it comes back is seen where it is stored
/// after that: from a call, from the first of two members and from the
/// second, by a loop, and through one of two borrows.
#[test]
fn a_store_has_what_came_back() {
    let stores = "⊤ ▷ v : [link] := [it]\n⊤ ▷ z : Δ scrap(v) ▸ done";
    let passes = "\
control passes(at: link) ■ {ok {back: link}} uses net
  ⊤ ▷ ~l : link := at
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ ■ ok {l}
";
    let call = format!("{DIAL}\n⊤ ▷ p : Δ passes(l) ▸ ok {{it}}\n{stores}");
    kept(READ, &format!("{passes}{}", f("control", &call)));

    // The member makes it, and the first that is done is closed.
    let makes = "\
async control makes() ■ {ok {back: link}} uses net
  ⊤ ▷ o : Δ dial() ▸ up {l}
  ⊤ ▷ ~k : link := l
  ⊤ ▷ r : Δ read(&~k) ▸ done
  ⊤ ▷ ■ ok {k}
";
    let members = "⊤ ▷ ~jobs : tasks⟨makes⟩ := tasks⟨makes⟩()
⊤ ▷ spawn makes() into jobs
⊤ ▷ spawn makes() into jobs
⊤ ▷ n : Δ await next(jobs) ▸ ok {one} │ empty
n.ok ▷ h : Δ hang_up(one) ▸ done
⊤ ▷ all : ↻ drain() {
  ⊤ ▷ n2 : Δ await next(jobs) ▸ ok {it} │ empty
  n2.empty ▷ □ over
  ⊤ ▷ v : [link] := [it]
  ⊤ ▷ z : Δ scrap(v) ▸ done
  ⊤ ▷ ↑ drain()
} ▸ over";
    kept(READ, &format!("{makes}{}", f("async control", members)));

    let round = format!(
        "{DIAL}
⊤ ▷ t : ↻ round(c : link := l, n : u8 := 2) {{
  ⊤ ▷ e : ? n = 0
  e.true ▷ □ out {{c}}
  ⊤ ▷ ~d : link := c
  ⊤ ▷ r : Δ read(&~d) ▸ done
  ⊤ ▷ ↑ round(d, n - 1)
}} ▸ out {{it}}
{stores}"
    );
    kept(READ, &f("control", &round));

    // The one that the member was not lent is as it was.
    let coin = "extern control coin() ■ {heads │ tails} uses net\n";
    let reads = "async control reads(at: &~link) ■ {ok} uses net\n  ⊤ ▷ r : Δ read(&~at) ▸ done\n  ⊤ ▷ ■ ok\n";
    let either = format!(
        "{DIAL}
⊤ ▷ o2 : Δ dial() ▸ up {{second}}
⊤ ▷ ~k : link := second
⊤ ▷ b : Δ coin() ▸ heads │ tails
⊤ ▷ w : ↻ part() {{
  b.heads ▷ m := &~l
  b.tails ▷ m := &~k
  ⊤ ▷ ~jobs : tasks⟨reads⟩ := tasks⟨reads⟩()
  ⊤ ▷ spawn reads(m) into jobs
  {}
  ⊤ ▷ □ done
}} ▸ done
⊤ ▷ v : [link] := [l]
⊤ ▷ z : Δ scrap(v) ▸ done
⊤ ▷ h2 : Δ hang_up(k) ▸ done",
        DRAIN.replace('\n', "\n  ")
    );
    kept(
        READ,
        &format!("{coin}{reads}{}", f("async control", &either)),
    );

    // What a boundary has in its care goes to the contingency as it is.
    let care = format!(
        "{DIAL}
⊤ ▷ r : Δ read(&~l) ▸ done
⊤ ▷ w : boundary {{
  ⊤ ▷ fault \"x\"
}} contingency [l] (m : string) {{
  ⊤ ▷ v : [link] := [l]
  ⊤ ▷ z : Δ toss(v) ▸ done
  ⊤ ▷ escalate
}}"
    );
    kept(READ, &format!("{CONTINGENT}{}", f("control", &care)));
}

/// A name of a boundary holds nothing after it, and what is on a history that
/// cannot happen begins no body.
#[test]
fn a_table_has_no_more_than_happens() {
    let ends = "\
⊤ ▷ o : Δ dial() ▸ up {first}
⊤ ▷ ~v : [link] := [first]
⊤ ▷ w : boundary {
  ⊤ ▷ r := &~v[0]
  ⊤ ▷ b : Δ bump(&~r) ▸ done
} contingency (m : string) {
  ⊤ ▷ escalate
}
⊤ ▷ x : ↻ round(n : u8 := 2) {
  ⊤ ▷ z : ? n = 0
  z.true ▷ □ out
  ⊤ ▷ ↑ round(n - 1)
} ▸ out
⊤ ▷ y : Δ scrap(v) ▸ done";
    kept(READ, &f("control", ends));

    // Once a set is drained nothing stands for what it was lent.
    let drained = format!(
        "{DIAL}
⊤ ▷ ~jobs : tasks⟨twice⟩ := tasks⟨twice⟩()
⊤ ▷ spawn twice(&~l) into jobs
{DRAIN}
⊤ ▷ x : ↻ round(i : u8 := 2) {{
  ⊤ ▷ e : ? i = 0
  e.true ▷ □ out
  ⊤ ▷ ↑ round(i - 1)
}} ▸ out
{HANG_UP}"
    );
    kept(PULL, &format!("{TWICE}{}", f("async control", &drained)));

    let never = "⊤ ▷ n : u8 := 3\n⊤ ▷ z : ? n = 0";
    let waits = format!("{DIAL}\n{never}\nz.true ▷ a : Δ await twice(&~l) ▸ ok\n{HANG_UP}");
    kept(PULL, &format!("{TWICE}{}", f("async control", &waits)));
    let member = format!(
        "{DIAL}
{never}
⊤ ▷ ~jobs : tasks⟨twice⟩ := tasks⟨twice⟩()
z.true ▷ spawn twice(&~l) into jobs
{DRAIN}
{HANG_UP}"
    );
    kept(PULL, &format!("{TWICE}{}", f("async control", &member)));
}

/// The certificate has the flow of every body, since the kernel finds itself
/// which are run. A boundary that nothing supervises is not, and nothing begins
/// there.
#[test]
fn a_certificate_has_every_body_and_begins_where_one_is_run() {
    let boundary = "\
boundary b(l: link) {
  ⊤ ▷ h : Δ hang_up(l) ▸ done
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
";
    let bodies = |statement: &str| {
        let code = format!(
            "{boundary}{}",
            f("control", &format!("{DIAL}\n{statement}"))
        );
        kept(READ, &code);
        let checked = verdict(READ, &code).expect("accepted");
        let followed = &checked.policies.followed[0];
        let begins = followed.proofs[0].table.beginnings.iter();
        let begins: BTreeSet<usize> = begins.map(|one| one.body).collect();
        (followed.flows.len(), begins.len())
    };
    let unused = bodies(HANG_UP);
    assert_eq!((unused, bodies("⊤ ▷ supervise b(l)")), ((3, 1), (3, 2)));
}

/// The states of the stores grow from walk to walk: each time that the link
/// comes out it is led one state further. The host gives the stores of an
/// entry in the first state.
#[test]
fn what_comes_out_of_a_store_is_led_and_goes_back() {
    let count = 9;
    let states = (0..count).map(|at| format!("q{at} {{ read(l) ▸ done → q{} }}\n", at + 1));
    let policy = format!(
        "policy p(l: link) {{\n{}q{count} {{ probe(l) → ⊥ }}\n}}",
        states.collect::<String>()
    );
    let code = "\
control turns(shelf: &~[link]) ■ {ok} uses net
  ⊤ ▷ t : Δ pop(&~shelf) ▸ item {it} │ empty
  t.empty ▷ ■ ok
  ⊤ ▷ ~l : link := it
  ⊤ ▷ q : Δ probe(&l) ▸ done
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ u : Δ push(&~shelf, l) ▸ done
  ⊤ ▷ ■ ok
";
    let calls = format!(
        "⊤ ▷ o : Δ dial() ▸ up {{first}}
⊤ ▷ ~v : [link] := [first]
{}
⊤ ▷ z : Δ scrap(v) ▸ done",
        (0..=count)
            .map(|at| format!("⊤ ▷ t{at} : Δ turns(&~v) ▸ ok"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let code = format!("{code}{}", f("control", &calls));
    let why = format!("`probe` begins in the state `q{count}` of the policy `p` of `link#1`");
    broken(&policy, &code, &why, "turns:5");

    let policy = "policy p(l: link) { new { read(l) ▸ done → used probe(l) → ⊥ } used {} }";
    let entry = "\
control asks(shelf: &[link]) ⊢ len(shelf) > 0 ■ {ok} uses net
  ⊤ ▷ q : Δ probe(&shelf[0]) ▸ done
  ⊤ ▷ ■ ok
";
    let (place, message) = refusal(policy, &format!("{entry}{}", f("control", "")), "PL6");
    assert_eq!(place, "asks:2");
    assert!(
        message.starts_with("`probe` may begin in the state `new`"),
        "{message}"
    );
}

/// What the sets say where an async boundary is supervised is in the text,
/// also where no other statement has the same formula: at each `await` here a
/// third set is there on every history.
#[test]
fn the_text_has_what_the_sets_say_at_a_boundary() {
    let coin = "extern control coin() ■ {heads │ tails} uses net\n";
    let boundary = "\
async boundary b() {
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ terminate
} contingency (m: string) {
  ⊤ ▷ terminate
}
";
    let (one, other) = (
        DRAIN,
        DRAIN
            .replace("jobs", "more")
            .replace("n.", "n2.")
            .replace("n :", "n2 :")
            .replace("all", "all2"),
    );
    let guarded = |text: &str, when: &str| text.replacen('⊤', when, 1);
    let body = format!(
        "{DIAL}
⊤ ▷ a : Δ coin() ▸ heads │ tails
⊤ ▷ c : Δ coin() ▸ heads │ tails
a.heads ▷ ~jobs : tasks⟨looks⟩ := tasks⟨looks⟩()
c.heads ▷ ~more : tasks⟨looks⟩ := tasks⟨looks⟩()
⊤ ▷ supervise b()
⊤ ▷ ~last : tasks⟨looks⟩ := tasks⟨looks⟩()
{}
{}
{}
{HANG_UP}",
        guarded(one, "a.heads"),
        guarded(&other, "c.heads"),
        other
            .replace("more", "last")
            .replace("n2", "n3")
            .replace("all2", "all3")
    );
    let looks =
        "async control looks() ■ {ok} uses net\n  ⊤ ▷ t : Δ await tick() ▸ ok\n  ⊤ ▷ ■ ok\n";
    kept(
        READ,
        &format!("{coin}{boundary}{looks}{}", f("async control", &body)),
    );
}

// What a flow has to say of a body: where a borrow comes from, what lies in a
// store, and where a run can go on. The kernel takes it as it is written, so
// a program stands here for each part that no other test needs.

/// Some run asks in the last `probe` for a link in the state `used`. The
/// program that only looks where this one reads is accepted.
#[track_caller]
fn asks_in_used(policy: &str, code: &str) {
    kept(policy, &code.replace("read(&~", "peek(&"));
    broken(policy, code, PROBE_IN_USED, &last_probe(code));
}

/// The last `probe` of the code: the control in which it is, and its line.
#[track_caller]
fn last_probe(code: &str) -> String {
    let lines: Vec<&str> = code.lines().collect();
    let line = lines.iter().rposition(|line| line.contains("probe("));
    let line = line.expect("a `probe`");
    let mut heads = lines[..line].iter().rev();
    let head = heads.find(|line| !line.starts_with(' ') && line.contains("control "));
    let (_, name) = head
        .expect("a head")
        .split_once("control ")
        .expect("a head");
    let (name, _) = name.split_once('(').expect("a head");
    format!("{name}:{}", line + 1)
}

const SECOND: &str = "⊤ ▷ o2 : Δ dial() ▸ up {second}\n⊤ ▷ ~k : link := second";
const HANG_UP_BOTH: &str = "⊤ ▷ h : Δ hang_up(l) ▸ done\n⊤ ▷ h2 : Δ hang_up(k) ▸ done";
const READ_L: &str = "⊤ ▷ r : Δ read(&~l) ▸ done";
const PROBE_L: &str = "⊤ ▷ q : Δ probe(&l) ▸ done";

/// [PL7]: the parameter of a loop refers to what it is given at the start and
/// in each round, and what the loop leaves with to what it was there. A
/// window of a store is outlived by the store alone.
#[test]
fn a_loop_leads_what_its_parameters_refer_to() {
    // The two change places, and the first is read in the second round: by
    // itself, or by a name that is bound before the round ends.
    for (by, name) in [("r", ""), ("t", "\n  ⊤ ▷ t : &~link := &~r")] {
        let body = format!(
            "{DIAL}
{SECOND}
⊤ ▷ x : ↻ turns(r : &~link := &~l, s : &~link := &~k, n : u8 := 1) {{
  ⊤ ▷ z : ? n = 0{name}
  z.true ▷ d : Δ read(&~{by}) ▸ done
  z.true ▷ □ out
  ⊤ ▷ ↑ turns(&~s, &~r, n - 1)
}} ▸ out
⊤ ▷ q : Δ probe(&k) ▸ done
{HANG_UP_BOTH}"
        );
        asks_in_used(ONCE, &f("control", &body));
    }

    let begins = "⊤ ▷ x : ↻ turns(r : &~link := &~l) {
  ⊤ ▷ d : Δ read(&~r) ▸ done
  ⊤ ▷ □ out
} ▸ out";
    let leaves = "⊤ ▷ x : ↻ turns(r : &~link := &~l) {
  ⊤ ▷ □ out {&~r}
} ▸ out {it}
⊤ ▷ d : Δ read(&~it) ▸ done";
    for turns in [begins, leaves] {
        let body = format!("{DIAL}\n{turns}\n{PROBE_L}\n{HANG_UP}");
        asks_in_used(ONCE, &f("control", &body));
    }

    let outlived = format!(
        "{DIAL}
⊤ ▷ ~v : [link] := [l]
⊤ ▷ x : ↻ turns() {{
  ⊤ ▷ e : ? len(v) = 0
  e.true ▷ □ none
  ⊤ ▷ r : &~link := &~v[0]
  ⊤ ▷ d : Δ read(&~r) ▸ done
  ⊤ ▷ □ out {{&~r}}
}} ▸ out {{it}} │ none
x.out ▷ q : Δ probe(&it) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done"
    );
    asks_in_used(ONCE, &f("control", &outlived));

    // A fault begins the round again with the parameters as they are.
    let owned = format!(
        "{DIAL}
⊤ ▷ x : ↻ turns(~c : link := l) {{
  ⊤ ▷ q : Δ probe(&c) ▸ done
  ⊤ ▷ d : Δ read(&~c) ▸ done
  ⊤ ▷ w : boundary {{
    ⊤ ▷ j : Δ jolt() ▸ done
  }} contingency (m : string) {{
    ⊤ ▷ recover ↑ turns
  }}
  ⊤ ▷ □ over {{c}}
}} ▸ over {{it}}
⊤ ▷ h : Δ hang_up(it) ▸ done"
    );
    asks_in_used(ONCE, &format!("{TURN}{}", f("control", &owned)));
}

/// [PL7]: a value lies in a store wherever a box, a vector, a map or a cell
/// holds it, and whoever puts it there: the program in a literal that it
/// hands on, or the host.
#[test]
fn a_store_is_whatever_holds_a_resource() {
    let link = |id| {
        let (ty, name) = (0, "link".to_string());
        Value::Resource { ty, name, id }
    };
    let host = "the host gives `g` a store with a `link` in the state `new`";
    let boxed = "\
extern control scrap_box(all: box⟨pair⟩) ■ {done} uses net
control g(given: box⟨pair⟩) ■ {ok} uses net
  ⊤ ▷ ~b : box⟨pair⟩ := given
  ⊤ ▷ r : Δ read(&~b.a) ▸ done
  ⊤ ▷ q : Δ probe(&b.a) ▸ done
  ⊤ ▷ z : Δ scrap_box(b) ▸ done
  ⊤ ▷ ■ ok
";
    // A box is its contents in a value.
    let pair = Value::Struct {
        ty: 0,
        name: "pair".to_string(),
        fields: vec![link(7), link(8)],
    };
    let read = "`g`:4 leaves a `link` in the state `used` in a store on history [r.done]";
    needs(("g", &[pair]), boxed, "g:5", &[host, read]);

    let mapped = "\
extern control scrap_map(all: u8 ⇀ link) ■ {done} uses net
control g(given: u8 ⇀ link) ■ {ok} uses net
  ⊤ ▷ ~m : u8 ⇀ link := given
  ⊤ ▷ k : u8 := 1
  ⊤ ▷ t : Δ remove(&~m, &k) ▸ removed {was} │ missing
  ⊤ ▷ z : Δ scrap_map(m) ▸ done
  t.missing ▷ ■ ok
  ⊤ ▷ ~it : link := was
  ⊤ ▷ r : Δ read(&~it) ▸ done
  ⊤ ▷ q : Δ probe(&it) ▸ done
  ⊤ ▷ h : Δ hang_up(it) ▸ done
  ⊤ ▷ ■ ok
";
    let given = [Value::Map(BTreeMap::from([(
        Value::Int(Int::from_u64(1)),
        link(7),
    )]))];
    needs(("g", &given), mapped, "g:10", &[host]);

    let programs = [
        // A control leaves with it.
        (
            "\
control packs(at: link) ■ {packed {all: [link]}} uses net
  ⊤ ▷ ~l : link := at
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ ■ packed {[l]}
",
            "⊤ ▷ o : Δ dial() ▸ up {first}
⊤ ▷ p : Δ packs(first) ▸ packed {all}
⊤ ▷ t : ? len(all) > 0
t.true ▷ q : Δ probe(&all[0]) ▸ done
⊤ ▷ z : Δ scrap(all) ▸ done"
                .to_string(),
        ),
        // It is an argument.
        (
            "\
control looks(all: [link]) ■ {ok} uses net
  ⊤ ▷ t : ? len(all) > 0
  t.true ▷ q : Δ probe(&all[0]) ▸ done
  ⊤ ▷ z : Δ scrap(all) ▸ done
  ⊤ ▷ ■ ok
",
            format!("{DIAL}\n{READ_L}\n⊤ ▷ p : Δ looks([l]) ▸ ok"),
        ),
        // It is a part of a struct.
        (
            "struct crate {n: u8, all: [link]}\n",
            format!(
                "{DIAL}
{READ_L}
⊤ ▷ c : crate := crate {{1, [l]}}
⊤ ▷ t : ? len(c.all) > 0
t.true ▷ q : Δ probe(&c.all[0]) ▸ done
⊤ ▷ crate {{n, all}} := c
⊤ ▷ z : Δ scrap(all) ▸ done"
            ),
        ),
        // The host gives back by itself what it was given in a store.
        (
            "extern control pop_one(all: [link]) ■ {one {to: link}} uses net\n",
            format!(
                "{DIAL}
{READ_L}
⊤ ▷ s : Δ pop_one([l]) ▸ one {{to}}
⊤ ▷ q : Δ probe(&to) ▸ done
⊤ ▷ h : Δ hang_up(to) ▸ done"
            ),
        ),
    ];
    for (more, body) in programs {
        asks_in_used(ONCE, &format!("{more}{}", f("control", &body)));
    }

    // The host can give a new one in a store, whatever it was given.
    let new = "\
policy p(l: link) {
  new { read(l) ▸ done → used probe(l) → ⊥ }
  used {}
}";
    let sort = "extern control sort(all: [link]) ■ {sorted {to: [link]}} uses net\n";
    let sorts = |asks: &str| {
        let body = format!(
            "{DIAL}
{READ_L}
⊤ ▷ s : Δ sort([l]) ▸ sorted {{to}}
{asks}⊤ ▷ z : Δ scrap(to) ▸ done"
        );
        format!("{sort}{}", f("control", &body))
    };
    let asks = "⊤ ▷ t : ? len(to) > 0\nt.true ▷ q : Δ probe(&to[0]) ▸ done\n";
    kept(new, &sorts(""));
    let why = "`probe` begins in the state `new` of the policy `p` of `link#";
    broken(new, &sorts(asks), why, &last_probe(&sorts(asks)));

    // What is led in an open cell is led in a store.
    let cell = |reads: &str| {
        let body = format!(
            "{DIAL}
⊤ ▷ c : cell⟨link⟩ := cell(l)
{reads}⊤ ▷ it : link := contents(c)
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done"
        );
        f("control", &body)
    };
    kept(ONCE, &cell(""));
    let reads = cell("⊤ ▷ r : Δ read(&~open(c)) ▸ done\n");
    broken(ONCE, &reads, PROBE_IN_USED, &last_probe(&reads));
}

/// [E-Extern], [PL7]: a borrow that the host or a control gives refers to
/// what its contract names: a place in a store, any of several arguments, or
/// what the borrows of a view refer to.
#[test]
fn a_payload_refers_to_what_its_contract_names() {
    let ends = "⊤ ▷ z : Δ scrap(v) ▸ done";
    let programs = [
        (
            "control",
            "extern control front(of: &~[link]) ⊢ len(of) > 0 ■ {one {it: &~link ∈ of}} uses net\n",
            format!(
                "{DIAL}
⊤ ▷ ~v : [link] := [l]
⊤ ▷ p : Δ front(&~v) ▸ one {{it}}
⊤ ▷ r : Δ read(&~it) ▸ done
⊤ ▷ t : ? len(v) > 0
t.true ▷ q : Δ probe(&v[0]) ▸ done
{ends}"
            ),
        ),
        (
            "control",
            "extern control face(of: &[link]) ⊢ len(of) > 0 ■ {one {it: &link ∈ of}} uses net\n",
            format!(
                "{DIAL}
{READ_L}
⊤ ▷ v : [link] := [l]
⊤ ▷ p : Δ face(&v[0..1]) ▸ one {{it}}
⊤ ▷ q : Δ probe(it) ▸ done
{ends}"
            ),
        ),
        (
            "control",
            "extern control either(a: &~link, b: &~link) ■ {one {it: &~link ∈ a, b}} uses net\n",
            format!(
                "{DIAL}
{SECOND}
⊤ ▷ t : Δ either(&~l, &~k) ▸ one {{it}}
⊤ ▷ r : Δ read(&~it) ▸ done
⊤ ▷ q : Δ probe(&k) ▸ done
{HANG_UP_BOTH}"
            ),
        ),
        (
            "control",
            "\
view struct holder {n: u8, at: &link}
control shows(v: &~holder) ■ {one {it: &link ∈ v.*}}
  ⊤ ▷ ■ one {v.at}
",
            format!(
                "{DIAL}
{READ_L}
⊤ ▷ ~e : holder := holder {{1, &l}}
⊤ ▷ t : Δ shows(&~e) ▸ one {{it}}
⊤ ▷ q : Δ probe(it) ▸ done
{HANG_UP}"
            ),
        ),
        // Through a borrow of a variant, into the box that it has.
        (
            "control",
            "\
variant nest {more {of: box⟨pair⟩} │ nil}
extern control scrap_box(all: box⟨pair⟩) ■ {done} uses net
",
            format!(
                "{DIAL}
{SECOND}
⊤ ▷ b : box⟨pair⟩ := box(pair {{l, k}})
⊤ ▷ ~n : nest := nest.more {{b}}
⊤ ▷ d : Δ nest(&~n) ▸ more {{it}} │ nil
d.more ▷ r : Δ read(&~it.a) ▸ done
⊤ ▷ e : Δ nest(&n) ▸ more {{at}} │ nil
e.more ▷ q : Δ probe(&at.a) ▸ done
⊤ ▷ u : Δ nest(n) ▸ more {{back}} │ nil
u.nil ▷ ■ ok
⊤ ▷ z : Δ scrap_box(back) ▸ done"
            ),
        ),
        (
            "async control",
            "extern async control choose(of: &~pair) ■ {one {it: &~link ∈ of} │ cancelled} uses net\n",
            format!(
                "{DIAL}
{SECOND}
⊤ ▷ ~both : pair := pair {{l, k}}
⊤ ▷ d : Δ await first {{ a : choose(&~both) ▸ one {{it}} }} ▸ cancelled
a.one ▷ r : Δ read(&~it) ▸ done
⊤ ▷ q : Δ probe(&both.a) ▸ done
⊤ ▷ pair {{x, y}} := both
⊤ ▷ h : Δ hang_up(x) ▸ done
⊤ ▷ h2 : Δ hang_up(y) ▸ done"
            ),
        ),
    ];
    for (head, more, body) in programs {
        asks_in_used(ONCE, &format!("{more}{}", f(head, &body)));
    }
}

/// [PL7]: a view has the borrows that it was made of, under each name that it
/// gets, in the control that is given it as well as in the one that made it.
#[test]
fn a_view_refers_to_what_it_was_made_of() {
    let lens = "view struct lens {n: u8, at: &~link}\n";
    let reads = [
        "⊤ ▷ r : Δ read(&~v.at) ▸ done",
        "⊤ ▷ w : lens := v\n⊤ ▷ r : Δ read(&~w.at) ▸ done",
        "⊤ ▷ lens {n, it} := v\n⊤ ▷ r : Δ read(&~it) ▸ done",
    ];
    for reads in reads {
        let own = format!("{DIAL}\n⊤ ▷ v : lens := lens {{1, &~l}}\n{reads}\n{PROBE_L}\n{HANG_UP}");
        asks_in_used(ONCE, &format!("{lens}{}", f("control", &own)));
        let through = format!(
            "control through(v: lens) ■ {{ok}} uses net\n  {}\n  ⊤ ▷ ■ ok\n",
            reads.replace('\n', "\n  ")
        );
        let lent = format!("{DIAL}\n⊤ ▷ t : Δ through(lens {{1, &~l}}) ▸ ok\n{PROBE_L}\n{HANG_UP}");
        asks_in_used(ONCE, &format!("{lens}{through}{}", f("control", &lent)));
    }
    let window = format!(
        "{DIAL}
⊤ ▷ ~v : [link] := [l]
⊤ ▷ e : lens := lens {{1, &~v[0]}}
⊤ ▷ lens {{n, it}} := e
⊤ ▷ r : Δ read(&~it) ▸ done
⊤ ▷ t : ? len(v) > 0
t.true ▷ q : Δ probe(&v[0]) ▸ done
⊤ ▷ z : Δ scrap(v) ▸ done"
    );
    asks_in_used(ONCE, &format!("{lens}{}", f("control", &window)));
}

/// What the programs below use beside the host's: `turn` leads a link on, and
/// `jolt` has nothing to do with any.
const TURN: &str = "\
extern control turn(at: &~link) ■ {done} uses net
extern control jolt() ■ {done} faults uses net
";

/// A link that was read is led on, and is not asked for before that.
const TURNED: &str = "\
policy p(l: link) {
  new { read(l) ▸ done → used }
  used { turn(l) ▸ done → turned probe(l) → ⊥ }
  turned {}
}";

/// A control that has read what it is lent when `waits` begins, and leads it
/// on after that.
fn lead(more: &str, waits: &str) -> String {
    format!(
        "\
{TURN}async control lead(at: &~link{more}) ■ {{ok}} faults uses net
  ⊤ ▷ r : Δ read(&~at) ▸ done
  {waits}
  ⊤ ▷ u : Δ turn(&~at) ▸ done
  ⊤ ▷ ■ ok
"
    )
}

/// The same program with the link in a vector.
fn in_a_store(code: &str) -> String {
    let asks = "⊤ ▷ e : ? len(v) = 0\n    e.true ▷ □ over\n    ⊤ ▷ q : Δ probe(&v[0]) ▸ done";
    code.replace("⊤ ▷ ~l : link := first", "⊤ ▷ ~v : [link] := [first]")
        .replace(PROBE_L, asks)
        .replace("lead(&~l)", "lead(&~v[0])")
        .replace(HANG_UP, "⊤ ▷ z : Δ scrap(v) ▸ done")
}

/// [E-Fault], [PL4]: what has nothing to do with a link can fault beside it,
/// and the run goes on in the contingency that is the nearest, and from there
/// in the next one.
#[test]
fn a_fault_beside_a_link_leaves_it_as_it_is() {
    let guards = "\
boundary guards() {
  ⊤ ▷ b : Δ jolt() ▸ done
  ⊤ ▷ terminate
} contingency (m : string) {
  ⊤ ▷ escalate
}
";
    let within = "⊤ ▷ i : boundary {
      ⊤ ▷ j : Δ jolt() ▸ done
    } contingency (e : string) {
      ⊤ ▷ escalate
    }";
    let faults = [
        ("", "⊤ ▷ j : Δ jolt() ▸ done"),
        (guards, "⊤ ▷ supervise guards()"),
        ("", within),
    ];
    for (more, faults) in faults {
        let code = format!("{TURN}{more}{}", once_more("", faults));
        asks_in_used(ONCE, &code);
    }
}

/// [E-Stop], [PL7]: a control can be stopped wherever it waits, at `supervise`
/// and at `await take` too, and before the operation that it waits for has
/// led anything. A store keeps the state in which that leaves a link.
#[test]
fn a_stop_comes_between_two_steps() {
    let pauses = "\
async boundary pauses() {
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ terminate
} contingency (m : string) {
  ⊤ ▷ terminate
}
";
    let stopped = "⊤ ▷ spawn fails() into jobs\n    ⊤ ▷ d : Δ await lead(&~l) ▸ ok";
    let code = again("fails", stopped);
    let supervises = lead("", "⊤ ▷ supervise pauses()");
    asks_in_used(TURNED, &format!("{pauses}{supervises}{FAILS}{code}"));
    let ticks = lead("", "⊤ ▷ t : Δ await tick() ▸ ok");
    asks_in_used(TURNED, &format!("{ticks}{FAILS}{}", in_a_store(&code)));

    let takes = lead(
        ", v: future⟨u8⟩",
        "⊤ ▷ ~mine : future⟨u8⟩ := v
  ⊤ ▷ w : Δ await take(&~mine) ▸ given {x} │ abandoned │ cancelled",
    );
    let gives = "\
async control gives(g: promise⟨u8⟩) ■ {ok} faults uses net
  ⊤ ▷ t : Δ await shaky() ▸ ok
  ⊤ ▷ e : Δ give(g, 1) ▸ given │ gone {back}
  ⊤ ▷ ■ ok
";
    let lends = "⊤ ▷ p : Δ promise⟨u8⟩() ▸ made {g, v}
    ⊤ ▷ spawn gives(g) into jobs
    ⊤ ▷ d : Δ await lead(&~l, v) ▸ ok";
    asks_in_used(TURNED, &format!("{takes}{gives}{}", again("gives", lends)));

    let policy = "\
policy p(l: link) {
  new { read(l) ▸ done → used }
  used { pull(l) ▸ got → out probe(l) → ⊥ }
  out {}
}";
    let lends = "⊤ ▷ r : Δ read(&~l) ▸ done
    ⊤ ▷ spawn fails() into jobs
    ⊤ ▷ d : Δ await pull(&~l) ▸ got";
    asks_in_used(policy, &format!("{FAILS}{}", again("fails", lends)));

    // The control is not stopped, and faults.
    let faults = lead("", "⊤ ▷ j : Δ jolt() ▸ done");
    let code = in_a_store(&once_more("", "⊤ ▷ d : Δ await lead(&~l) ▸ ok"));
    let code = code.replace("  ⊤ ▷ r : Δ read(&~l) ▸ done\n", "");
    asks_in_used(TURNED, &format!("{faults}{code}"));
}

/// [PL7]: a member has what it was lent in the state that it had before the
/// member's first turn, in each in which the member waits, and in the last
/// one until the set is drained. What it is given is in the set, where each
/// member may have left some.
#[test]
fn a_set_has_what_its_members_have() {
    // The owner faults, and stops the members that it has.
    let waits = lead("", "⊤ ▷ t : Δ await tick() ▸ ok");
    let lends = "⊤ ▷ spawn lead(&~l) into jobs\n    ⊤ ▷ d : Δ await shaky() ▸ ok";
    let code = in_a_store(&again("lead", lends));
    asks_in_used(TURNED, &format!("{waits}{code}"));

    let turns = "\
async control turns(at: &~link) ■ {ok} uses net
  ⊤ ▷ u : Δ turn(&~at) ▸ done
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ ■ ok
";
    let lends = "⊤ ▷ r : Δ read(&~l) ▸ done
    ⊤ ▷ spawn turns(&~l) into jobs
    ⊤ ▷ j : Δ jolt() ▸ done";
    asks_in_used(TURNED, &format!("{TURN}{turns}{}", again("turns", lends)));

    let late = "\
async control late(at: &~link) ■ {ok} uses net
  ⊤ ▷ t : Δ await tick() ▸ ok
  ⊤ ▷ r : Δ read(&~at) ▸ done
  ⊤ ▷ ■ ok
";
    let lends = "⊤ ▷ spawn late(&~l) into jobs\n    ⊤ ▷ d : Δ await shaky() ▸ ok";
    asks_in_used(ONCE, &format!("{late}{}", again("late", lends)));

    // It was lent one link or the other.
    let coin = "extern control coin() ■ {heads │ tails} uses net\n";
    let either = format!(
        "{DIAL}
{READ_L}
{SECOND}
⊤ ▷ c : Δ coin() ▸ heads │ tails
c.heads ▷ z := &~l
c.tails ▷ z := &~k
⊤ ▷ ~jobs : tasks⟨turns⟩ := tasks⟨turns⟩()
⊤ ▷ spawn turns(z) into jobs
{DRAIN}
{PROBE_L}
{HANG_UP_BOTH}"
    );
    let code = f("async control", &either);
    asks_in_used(TURNED, &format!("{coin}{TURN}{turns}{code}"));

    // Two members give a link each, and the second one's is asked for.
    let job = "\
async control job(at: link) ■ {ok {back: link}} uses net
  ⊤ ▷ ~l : link := at
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ ■ ok {l}
";
    let two = format!(
        "{DIAL}
{SECOND}
⊤ ▷ ~jobs : tasks⟨job⟩ := tasks⟨job⟩()
⊤ ▷ spawn job(l) into jobs
⊤ ▷ spawn job(k) into jobs
⊤ ▷ n1 : Δ await next(jobs) ▸ ok {{a}} │ empty
n1.ok ▷ h : Δ hang_up(a) ▸ done
⊤ ▷ n2 : Δ await next(jobs) ▸ ok {{b}} │ empty
n2.ok ▷ q : Δ probe(&b) ▸ done
n2.ok ▷ h2 : Δ hang_up(b) ▸ done
⊤ ▷ all : ↻ drain() {{
  ⊤ ▷ n : Δ await next(jobs) ▸ ok {{it}} │ empty
  n.empty ▷ □ over
  ⊤ ▷ h3 : Δ hang_up(it) ▸ done
  ⊤ ▷ ↑ drain()
}} ▸ over"
    );
    asks_in_used(ONCE, &format!("{job}{}", f("async control", &two)));

    // The member has made what it gives.
    let makes = "\
async control makes() ■ {ok {to: link}} uses net
  ⊤ ▷ o : Δ dial() ▸ up {first}
  ⊤ ▷ ~l : link := first
  ⊤ ▷ r : Δ read(&~l) ▸ done
  ⊤ ▷ ■ ok {l}
";
    let body = "⊤ ▷ ~jobs : tasks⟨makes⟩ := tasks⟨makes⟩()
⊤ ▷ spawn makes() into jobs
⊤ ▷ all : ↻ drain() {
  ⊤ ▷ n : Δ await next(jobs) ▸ ok {it} │ empty
  n.empty ▷ □ over
  ⊤ ▷ q : Δ probe(&it) ▸ done
  ⊤ ▷ h : Δ hang_up(it) ▸ done
  ⊤ ▷ ↑ drain()
} ▸ over";
    asks_in_used(ONCE, &format!("{makes}{}", f("async control", body)));
}

/// [PL7]: a control that a line names stores what it is given also where
/// another one does that for it.
#[test]
fn a_control_stores_by_another_one() {
    let policy = "\
policy p(l: link) {
  new { keep(l) ▸ kept → parked }
  parked { probe(l) → ⊥ }
}";
    let why = "`probe` begins in the state `parked` of the policy `p` of `link#1`";
    let puts = "\
control puts(l: link, shelf: &~[link]) ■ {ok}
  ⊤ ▷ u : Δ push(&~shelf, l) ▸ done
  ⊤ ▷ ■ ok
";
    let calls = "\
control keep(l: link, shelf: &~[link]) ■ {kept}
  ⊤ ▷ u : Δ puts(l, &~shelf) ▸ ok
  ⊤ ▷ ■ kept
";
    let spawns = format!(
        "\
async control keep(l: link, shelf: &~[link]) ■ {{kept}} uses net
  ⊤ ▷ ~jobs : tasks⟨puts⟩ := tasks⟨puts⟩()
  ⊤ ▷ spawn puts(l, &~shelf) into jobs
  {}
  ⊤ ▷ ■ kept
",
        DRAIN.replace('\n', "\n  ")
    );
    let body = |keep: &str| {
        format!(
            "⊤ ▷ o : Δ dial() ▸ up {{first}}
⊤ ▷ ~shelf : [link] := []
⊤ ▷ s : Δ {keep}(first, &~shelf) ▸ kept
⊤ ▷ t : Δ pop(&~shelf) ▸ item {{it}} │ empty
⊤ ▷ z : Δ scrap(shelf) ▸ done
t.empty ▷ ■ ok
⊤ ▷ q : Δ probe(&it) ▸ done
⊤ ▷ h : Δ hang_up(it) ▸ done"
        )
    };
    let code = format!("{puts}{calls}{}", f("control", &body("keep")));
    stored(policy, &code, why, "keep:5");
    let code = format!(
        "async {puts}{spawns}{}",
        f("async control", &body("await keep"))
    );
    stored(policy, &code, why, "keep:6");
}
