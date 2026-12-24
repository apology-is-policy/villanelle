//! Seeded generic Rails programs ([U24], [T1a]). A generic control `work`
//! goes through some steps on two vectors of an item type that it knows
//! nothing of but a bound. It is used at several types, each of whose values
//! stands for a number, and every use is given the same numbers. The steps
//! have to give what a model of them on plain numbers gives, at every type.
//!
//! In half of the programs the bound names the kind of the item type too
//! ([U29]), and some steps do what only that kind allows.
//!
//! The checker reads `work` once, at abstract types. What it accepts there
//! has to be accepted, and never stuck, at every type: that is what the
//! mutants ask, which change one line of the generic code. With a weaker
//! bound the same code has to be refused where a step needs the bound, and
//! has to run as before where none does.

use super::{Checked, Finding, FindingLanguage, Options, Report, checker_with_site, configs};
use crate::codegen::{NativeRunSpec, run_native_batch};
use crate::differential::{Verdict, compare};
use crate::host::Script;
use crate::rng::{Rng, mix};
use crate::typed::Kind;
use crate::{oracle, script, surface};
use std::fmt::Write;

/// The two vectors that every step works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    A,
    B,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Side::A => "a",
            Side::B => "b",
        }
    }

    fn other(self) -> Side {
        match self {
            Side::A => Side::B,
            Side::B => Side::A,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    /// The last item goes to the end of the other vector.
    Pass(Side),
    /// The same, through a generic variant.
    Held(Side),
    /// The last items of both vectors go through a generic struct, turned.
    Trade,
    Swap(Side, usize, usize),
    Slide(Side, usize, usize),
    /// Every item is moved, last first.
    Turn(Side),
    /// The items in pairs of a generic struct, whose vector is turned: an
    /// instance of the generic code at an instance.
    Pairs(Side),
    /// The items that the rule says yes to go to the other vector.
    Sift(Side),
    /// The items from an index on go to the other vector.
    Cut(Side, usize),
    /// Counts the items that the rule says yes to.
    Count(Side),
    /// Asks the rule about the item at an index.
    Peek(Side, usize),
    /// Ends early where the vector is longer than this.
    Stop(Side, usize),
    /// The last item is let go of.
    Lose(Side),
    /// The last item goes over the one at an index of the other vector.
    Over(Side, usize),
    Clear(Side),
    /// The last item goes to the other vector through a promise.
    Post(Side),
    /// The item at an index goes to the end of the other vector too.
    Copy(Side, usize),
    /// Every item becomes the last one.
    Fill(Side),
    /// The other vector becomes a clone of this one.
    Clone(Side),
    /// The last item that the rule says yes to goes to the other vector too.
    Chosen(Side),
    /// Some steps, this often.
    Again(u64, Vec<Step>),
}

impl Step {
    /// The largest kind of an item type at which the step can be done.
    fn needs(&self) -> Kind {
        match self {
            Step::Lose(_) | Step::Over(..) | Step::Clear(_) | Step::Post(_) => Kind::Drop,
            Step::Copy(..) | Step::Fill(_) | Step::Clone(_) | Step::Chosen(_) => Kind::Copy,
            Step::Again(_, steps) => needs(steps),
            _ => Kind::Must,
        }
    }
}

fn needs(steps: &[Step]) -> Kind {
    steps.iter().map(Step::needs).min().unwrap_or(Kind::Must)
}

/// The state of the model: the numbers that the items stand for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Model {
    a: Vec<u64>,
    b: Vec<u64>,
    count: u64,
}

impl Model {
    fn side(&mut self, side: Side) -> &mut Vec<u64> {
        match side {
            Side::A => &mut self.a,
            Side::B => &mut self.b,
        }
    }

    /// Goes through the steps. Whether one of them ended the control.
    fn go(&mut self, steps: &[Step]) -> bool {
        for step in steps {
            match step {
                Step::Pass(from) | Step::Held(from) => {
                    if let Some(item) = self.side(*from).pop() {
                        self.side(from.other()).push(item);
                    }
                }
                Step::Trade => {
                    if !self.a.is_empty() && !self.b.is_empty() {
                        let (at, to) = (self.a.len() - 1, self.b.len() - 1);
                        std::mem::swap(&mut self.a[at], &mut self.b[to]);
                    }
                }
                Step::Swap(on, i, j) => {
                    let items = self.side(*on);
                    if *i.max(j) < items.len() {
                        items.swap(*i, *j);
                    }
                }
                Step::Slide(on, from, to) => {
                    let items = self.side(*on);
                    if *from.max(to) < items.len() {
                        let item = items.remove(*from);
                        items.insert(*to, item);
                    }
                }
                Step::Turn(on) => self.side(*on).reverse(),
                Step::Pairs(on) => {
                    let items = std::mem::take(self.side(*on));
                    let turned = items.chunks(2).rev().flatten().copied().collect();
                    *self.side(*on) = turned;
                }
                Step::Sift(from) => {
                    let items = std::mem::take(self.side(*from));
                    let (yes, no): (Vec<u64>, Vec<u64>) = items.into_iter().partition(|n| yes(*n));
                    self.side(from.other()).extend(yes);
                    *self.side(*from) = no;
                }
                Step::Cut(from, at) => {
                    if *at <= self.side(*from).len() {
                        let tail = self.side(*from).split_off(*at);
                        self.side(from.other()).extend(tail);
                    }
                }
                Step::Count(on) => {
                    self.count += self.side(*on).iter().filter(|n| yes(**n)).count() as u64;
                }
                Step::Peek(on, at) => {
                    if self.side(*on).get(*at).is_some_and(|n| yes(*n)) {
                        self.count += 100;
                    }
                }
                Step::Stop(on, over) => {
                    if self.side(*on).len() > *over {
                        return true;
                    }
                }
                Step::Lose(on) => {
                    self.side(*on).pop();
                }
                Step::Over(from, at) => {
                    if let Some(item) = self.side(*from).pop()
                        && let Some(place) = self.side(from.other()).get_mut(*at)
                    {
                        *place = item;
                    }
                }
                Step::Clear(on) => self.side(*on).clear(),
                Step::Post(from) => {
                    if let Some(item) = self.side(*from).pop() {
                        self.side(from.other()).push(item);
                    }
                }
                Step::Copy(from, at) => {
                    if let Some(item) = self.side(*from).get(*at).copied() {
                        self.side(from.other()).push(item);
                    }
                }
                Step::Fill(on) => {
                    let items = self.side(*on);
                    if let Some(last) = items.last().copied() {
                        items.fill(last);
                    }
                }
                Step::Clone(from) => *self.side(from.other()) = self.side(*from).clone(),
                Step::Chosen(from) => {
                    let chosen = self.side(*from).iter().rev().find(|n| yes(**n)).copied();
                    self.side(from.other()).extend(chosen);
                }
                Step::Again(times, steps) => {
                    if (0..*times).any(|_| self.go(steps)) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// What the rule of every use says of the number that an item stands for.
fn yes(number: u64) -> bool {
    number.is_multiple_of(2)
}

/// The numbers are at most this, since a text and a vector stand for theirs
/// by their length.
const GREATEST: u64 = 7;

struct Generic {
    /// The kind that the bound names, `must` where it names none.
    kind: Kind,
    steps: Vec<Step>,
    /// What the two vectors of a run stand for.
    inputs: Vec<(Vec<u64>, Vec<u64>)>,
}

fn draw_steps(rng: &mut Rng, count: usize, depth: usize, kind: Kind) -> Vec<Step> {
    (0..count)
        .map(|_| {
            let side = *rng.pick(&[Side::A, Side::B]);
            let (i, j) = (rng.index(5), rng.index(5));
            // One step in three does what the bound allows.
            if kind < Kind::Must && rng.chance(1, 3) {
                return match rng.index(if kind == Kind::Copy { 8 } else { 4 }) {
                    0 => Step::Lose(side),
                    1 => Step::Over(side, i),
                    2 => Step::Clear(side),
                    3 => Step::Post(side),
                    4 => Step::Copy(side, i),
                    5 => Step::Fill(side),
                    6 => Step::Clone(side),
                    _ => Step::Chosen(side),
                };
            }
            match rng.index(if depth < 2 { 13 } else { 12 }) {
                0 => Step::Pass(side),
                1 => Step::Held(side),
                2 => Step::Trade,
                3 => Step::Swap(side, i, j),
                4 => Step::Slide(side, i, j),
                5 => Step::Turn(side),
                6 => Step::Pairs(side),
                7 => Step::Sift(side),
                8 => Step::Cut(side, i),
                9 => Step::Count(side),
                10 => Step::Peek(side, i),
                11 => Step::Stop(side, 3 + i),
                _ => {
                    let inner = 1 + rng.index(3);
                    Step::Again(1 + rng.below(3), draw_steps(rng, inner, depth + 1, kind))
                }
            }
        })
        .collect()
}

impl Generic {
    /// One seed in eight has a generic program beside its other one.
    fn draw(seed: u64) -> Option<Generic> {
        let mut rng = Rng::new(mix(&[seed, 0x0067_656e_6572_6963]));
        if !rng.chance(1, 8) {
            return None;
        }
        // From a source of its own: a program without a bound on the kind is
        // the one that the seed gave before there were such bounds.
        let kind = match Rng::new(mix(&[seed, 0x6b69_6e64])).below(4) {
            0 | 1 => Kind::Must,
            2 => Kind::Drop,
            _ => Kind::Copy,
        };
        let count = 3 + rng.index(5);
        let steps = draw_steps(&mut rng, count, 0, kind);
        let mut numbers = |most: usize| -> Vec<u64> {
            (0..rng.index(most + 1))
                .map(|_| rng.below(GREATEST + 1))
                .collect()
        };
        let inputs = vec![
            (Vec::new(), numbers(2)),
            (numbers(4), numbers(3)),
            (numbers(6), numbers(6)),
            ((0..6).map(|n| (n * 3) % 8).collect(), vec![5, 4, 1]),
        ];
        Some(Generic {
            kind,
            steps,
            inputs,
        })
    }

    fn uses(&self, asked: fn(&Step) -> bool) -> bool {
        fn any(steps: &[Step], asked: fn(&Step) -> bool) -> bool {
            steps.iter().any(|step| match step {
                Step::Again(_, inner) => any(inner, asked),
                step => asked(step),
            })
        }
        any(&self.steps, asked)
    }

    /// The generic declarations under a bound that names this kind: what a
    /// mutant changes a line of.
    fn generic_code(&self, kind: Kind) -> String {
        let mut out = String::from(
            "struct couple<t> {left: t, right: t}\n\nvariant maybe<t>\n├ some {value: t}\n└ none\n\n",
        );
        if self.uses(|step| matches!(step, Step::Held(_))) {
            out.push_str(LAST);
        }
        if self.uses(|step| matches!(step, Step::Trade)) {
            out.push_str(TRADE);
        }
        if self.uses(|step| matches!(step, Step::Turn(_) | Step::Pairs(_))) {
            out.push_str(TURN);
        }
        if self.uses(|step| matches!(step, Step::Pairs(_))) {
            out.push_str(PAIRS);
        }
        if self.uses(|step| matches!(step, Step::Peek(_, _))) {
            out.push_str(PEEK);
        }
        for (asked, text) in [
            (self.uses(|step| matches!(step, Step::Post(_))), POST),
            (self.uses(|step| matches!(step, Step::Fill(_))), FILL),
            (self.uses(|step| matches!(step, Step::Chosen(_))), CHOSEN),
        ] {
            if asked {
                out.push_str(&text.replace("{K}", bound(kind)));
            }
        }
        out.push_str(
            "control work<r: judge>(rule: &r, xs: [r.item], ys: [r.item])\n    ■ done {a: [r.item], b: [r.item], count: u64}\n│ ~a := xs\n│ ~b := ys\n│ ~count: u64 := 0\n",
        );
        write_steps(&mut out, &self.steps, 0, &mut 0);
        out.push_str("│ ■ done {a, b, count}\n╵\n\n");
        out
    }

    /// The program under a bound that names this kind, with its uses at the
    /// types that the bound takes.
    fn program(&self, kind: Kind) -> String {
        Generic::around(&self.generic_code(kind), kind, items(kind))
    }

    /// The runs of that program.
    fn directives(&self, fuel: u64, kind: Kind) -> String {
        let mut out = String::new();
        for (xs, ys) in &self.inputs {
            let expected = self.expected(xs, ys);
            for item in items(kind) {
                write!(out, "//! run main_{}({xs:?}, {ys:?})", item.name).unwrap();
                if item.host {
                    let count = xs.len() + ys.len();
                    let issued = (1..=count).map(|n| format!("issue -> issued {{key#{n}}}"));
                    let redeemed = (0..count).map(|_| "redeem -> redeemed".to_string());
                    let answers: Vec<String> = issued.chain(redeemed).collect();
                    if count > 0 {
                        write!(out, " with [{}]", answers.join("; ")).unwrap();
                    }
                }
                writeln!(out, " fuel {fuel} => {expected}").unwrap();
            }
        }
        out
    }

    fn expected(&self, xs: &[u64], ys: &[u64]) -> String {
        let mut model = Model {
            a: xs.to_vec(),
            b: ys.to_vec(),
            count: 0,
        };
        model.go(&self.steps);
        let Model { a, b, count } = model;
        format!("done done {{{a:?}, {b:?}, {count}}}")
    }

    /// The program with this generic code under a bound that names this kind,
    /// and its uses at some types.
    fn around(generic: &str, kind: Kind, items: &[Item]) -> String {
        let mut out = format!("{}{generic}", JUDGE.replace("{K}", bound(kind)));
        for Item {
            name, mark, uses, ..
        } in items
        {
            out.push_str(uses);
            write!(
                out,
                "control main_{name}(xs: [u64], ys: [u64]) ■ done {{a: [u64], b: [u64], count: u64}}
│ rule := even_{name} {{2}}
│ Δ make_{name}(xs): made {{first}}
│ Δ make_{name}(ys): made {{second}}
│ Δ work(rule, {mark}first, {mark}second): done {{a, b, count}}
│ Δ read_{name}({mark}a): read {{left}}
│ Δ read_{name}({mark}b): read {{right}}
│ ■ done {{left, right, count}}
╵

"
            )
            .expect("a string takes it");
        }
        out
    }
}

/// How a bound names a kind.
fn bound(kind: Kind) -> &'static str {
    match kind {
        Kind::Copy => ": copy",
        Kind::Drop => ": drop",
        Kind::Must => "",
    }
}

/// Writes the steps, `depth` loops deep. Each step takes a number of its own
/// for its names.
fn write_steps(out: &mut String, steps: &[Step], depth: usize, names: &mut usize) {
    let rail = format!("│ {}", "║ ".repeat(depth));
    // A label stands on the innermost rail.
    let label = match depth {
        0 => "╞═ ".to_string(),
        _ => format!("│ {}╠═ ", "║ ".repeat(depth - 1)),
    };
    for step in steps {
        *names += 1;
        let k = *names;
        let text = match step {
            Step::Pass(from) => format!(
                "{rail}Δ {}.pop(): item {{x{k}}} → had{k} │ empty\n{label}had{k}: {}.push(x{k})\n",
                from.name(),
                from.other().name()
            ),
            Step::Held(from) => format!(
                "{rail}Δ last(~{}): got {{m{k}}}\n{rail}Δ ▾m{k}: some {{x{k}}} → had{k} │ none\n{label}had{k}: {}.push(x{k})\n",
                from.name(),
                from.other().name()
            ),
            Step::Trade => format!("{rail}Δ trade(~a, ~b): done\n"),
            Step::Swap(on, i, j) => format!(
                "{rail}Δ {}.swap({i}, {j}): swapped │ out_of_bounds\n",
                on.name()
            ),
            Step::Slide(on, i, j) => format!(
                "{rail}Δ {}.slide({i}, {j}): moved │ out_of_bounds\n",
                on.name()
            ),
            Step::Turn(on) | Step::Pairs(on) => {
                let of = on.name();
                let by = if matches!(step, Step::Turn(_)) {
                    "turn"
                } else {
                    "pairs"
                };
                format!("{rail}Δ {by}({of}): got {{v{k}}}\n{rail}{of} ← v{k}\n")
            }
            Step::Sift(from) => {
                let (of, to) = (from.name(), from.other().name());
                let inner = format!("{rail}║ ");
                let branch = format!("{rail}╠═ ");
                format!(
                    "{rail}~kept{k}: [r.item] := []\n\
                     {rail}↻ sift{k}(rest{k}: [r.item] := {of})\n\
                     {inner}Δ take(rest{k}): item {{x{k}, tail{k}}} │ empty → □\n\
                     {inner}Δ rule.of(x{k}): yes → over{k} │ no → stay{k}\n\
                     {branch}over{k}: {to}.push(x{k})\n\
                     {branch}stay{k}: kept{k}.push(x{k})\n\
                     {inner}↑ sift{k}(tail{k})\n\
                     {rail}{of} ← kept{k}\n"
                )
            }
            Step::Cut(from, at) => format!(
                "{rail}Δ {}.split_off({at}): split {{tail{k}}} → cut{k} │ out_of_bounds\n{label}cut{k}: {}.append(tail{k})\n",
                from.name(),
                from.other().name()
            ),
            Step::Count(on) => format!(
                "{rail}∀ x{k} ∈ {}\n{rail}║ Δ rule.of(x{k}): yes → up{k} │ no\n{rail}╠═ up{k}: count ← count +| 1\n",
                on.name()
            ),
            Step::Peek(on, at) => format!(
                "{rail}Δ peek(rule, {}, {at}): yes → up{k} │ no\n{label}up{k}: count ← count +| 100\n",
                on.name()
            ),
            Step::Stop(on, over) => format!(
                "{rail}? len({}) > {over} → ■ done {{a, b, count}}\n",
                on.name()
            ),
            Step::Lose(on) => format!("{rail}Δ {}.pop(): item {{x{k}}} │ empty\n", on.name()),
            Step::Over(from, at) => {
                let (of, to) = (from.name(), from.other().name());
                format!(
                    "{rail}Δ {of}.pop(): item {{x{k}}} → had{k} │ empty\n\
                     {label}had{k}\n\
                     {rail}┆ ? {at} < len({to}) → {to}[{at}] ← x{k}\n"
                )
            }
            Step::Clear(on) => format!("{rail}{} ← []\n", on.name()),
            Step::Post(from) => {
                let (of, to) = (from.name(), from.other().name());
                format!(
                    "{rail}Δ {of}.pop(): item {{x{k}}} → had{k} │ empty\n\
                     {label}had{k}\n\
                     {rail}┆ Δ run post(x{k}): back {{y{k}}} → {to}.push(y{k}) │ lost\n"
                )
            }
            Step::Copy(from, at) => {
                let (of, to) = (from.name(), from.other().name());
                format!("{rail}? {at} < len({of}) → {to}.push({of}[{at}])\n")
            }
            Step::Fill(on) => {
                let of = on.name();
                format!(
                    "{rail}Δ {of}.pop(): item {{x{k}}} → had{k} │ empty\n\
                     {label}had{k}\n\
                     {rail}┆ {of}.push(x{k})\n\
                     {rail}┆ Δ fill(~{of}, x{k}): done\n"
                )
            }
            Step::Clone(from) => {
                format!("{rail}{} ← clone({})\n", from.other().name(), from.name())
            }
            Step::Chosen(from) => format!(
                "{rail}Δ chosen(rule, {}): found {{x{k}}} → had{k} │ none\n{label}had{k}: {}.push(x{k})\n",
                from.name(),
                from.other().name()
            ),
            Step::Again(times, inner) => {
                writeln!(
                    out,
                    "{rail}↻ again{k}(i{k}: u64 := 0)\n{rail}║ ? i{k} ≥ {times} → □"
                )
                .expect("a string takes it");
                write_steps(out, inner, depth + 1, names);
                format!("{rail}║ ↑ again{k}(i{k} + 1)\n")
            }
        };
        out.push_str(&text);
    }
}

const JUDGE: &str = "\
trait judge
│ type item{K}
│ control of(rule: &self, value: &item) ■ yes │ no
╵

";

const LAST: &str = "\
control last<t>(v: &~[t]) ■ got {m: maybe<t>}
│ Δ v.pop(): item {value} → ■ got {maybe.some {value}} │ empty
│ ■ got {maybe.none}
╵

";

const TRADE: &str = "\
control flip<t>(p: couple<t>) ■ got {q: couple<t>}
│ couple {left, right} := p
│ ■ got {couple {right, left}}
╵

control trade<t>(a: &~[t], b: &~[t]) ■ done
│ Δ a.pop(): item {x} │ empty → ■ done
│ Δ b.pop(): item {y} │ empty → alone
╞═ alone
│ ┆ a.push(x)
│ ┆ ■ done
│ Δ flip(couple {x, y}): got {q}
│ couple {left, right} := q
│ a.push(left)
│ b.push(right)
│ ■ done
╵

";

const TURN: &str = "\
control turn<t>(v: [t]) ■ got {out: [t]}
│ ~out: [t] := []
│ ↻ each(rest: [t] := v)
│ ║ ~left := rest
│ ║ Δ left.pop(): item {x} │ empty → done
│ ╠═ done
│ ║ ┆ Δ take(left): item → ⊥ │ empty
│ ║ ┆ ■ got {out}
│ ║ out.push(x)
│ ║ ↑ each(left)
╵

";

const PAIRS: &str = "\
control pairs<t>(v: [t]) ■ got {out: [t]}
│ ~all: [couple<t>] := []
│ ~odd: [t] := []
│ ↻ each(rest: [t] := v)
│ ║ Δ take(rest): item {x, tail} │ empty → □
│ ║ Δ take(tail): item {y, more} │ empty → odd_one
│ ╠═ odd_one
│ ║ ┆ odd.push(x)
│ ║ ┆ □
│ ║ all.push(couple {x, y})
│ ║ ↑ each(more)
│ Δ turn(all): got {turned}
│ ↻ flat(rest: [couple<t>] := turned)
│ ║ Δ take(rest): item {p, tail} │ empty → ■ got {odd}
│ ║ couple {left, right} := p
│ ║ odd.push(left)
│ ║ odd.push(right)
│ ║ ↑ flat(tail)
╵

";

const PEEK: &str = "\
control peek<r: judge>(rule: &r, v: &[r.item], at: usize) ■ yes │ no
│ ? at ≥ len(v) → ■ no
│ forward rule.of(v[at])
╵

";

/// What is lost gives a wrong answer, and never does.
const POST: &str = "\
async control post<t{K}>(value: t) ■ back {value: t} │ lost
│ Δ promise(): made {giver: promise<t>, ~taker}
│ Δ give(▾giver, value): given │ gone → ■ lost
│ Δ await take(~taker): given {back} → ■ back {back} │ abandoned │ cancelled
│ ■ lost
╵

";

const FILL: &str = "\
control fill<t{K}>(v: &~[t], x: t) ■ done
│ ↻ each(i: usize := 0)
│ ║ ? i ≥ len(v) → ■ done
│ ║ v[i] ← x
│ ║ ↑ each(i + 1)
╵

";

const CHOSEN: &str = "\
control chosen<r: judge>(rule: &r, v: &[r.item]) ■ found {x: r.item} │ none
│ ~kept: maybe<r.item> := maybe.none
│ ∀ x ∈ v
│ ║ Δ rule.of(x): yes → up │ no
│ ╠═ up: kept ← maybe.some {x}
│ Δ ▾kept: some {value} → ■ found {value} │ none
│ ■ none
╵

";

/// A type that the generic code is used at.
struct Item {
    name: &'static str,
    /// The mark of a move, where a value holds an obligation ([U11]).
    mark: &'static str,
    /// Whether the host makes a part of each value.
    host: bool,
    /// The rule and its implementation, and the controls that make a vector of
    /// the values that stand for some numbers and read one.
    uses: &'static str,
}

/// The types that a bound of this kind takes, of those that are written here.
fn items(kind: Kind) -> &'static [Item] {
    match kind {
        Kind::Must => &ITEMS[2..],
        Kind::Drop => &ITEMS[1..6],
        Kind::Copy => &ITEMS[..3],
    }
}

/// Those of a larger kind than the bound takes.
fn larger(kind: Kind) -> &'static [Item] {
    match kind {
        Kind::Must => &[],
        Kind::Drop => &ITEMS[6..],
        Kind::Copy => &ITEMS[3..],
    }
}

/// From the smallest kind to the largest.
const ITEMS: [Item; 7] = [
    Item {
        name: "small",
        mark: "",
        host: false,
        uses: "\
struct even_small {by: u64}

implement judge for even_small
│ type item := u8
│ control of(rule: &self, value: &u8) ■ yes │ no
│ │ ? value mod 2 = 0 → ■ yes
│ │ ■ no
│ ╵
╵

control make_small(numbers: [u64]) ■ made {out: [u8]}
│ ~out: [u8] := []
│ ∀ n ∈ numbers
│ ║ ~small: u8 := 0
│ ║ ↻ up(i: u64 := 0)
│ ║ ║ ? i ≥ n → □
│ ║ ║ small ← small +| 1
│ ║ ║ ↑ up(i + 1)
│ ║ out.push(small)
│ ■ made {out}
╵

control read_small(values: [u8]) ■ read {out: [u64]}
│ ~out: [u64] := []
│ ∀ value ∈ values
│ ║ out.push(u64(value))
│ ■ read {out}
╵

",
    },
    Item {
        name: "tag",
        mark: "",
        host: false,
        uses: "\
copy struct tag {number: u64, even: bool}

struct even_tag {by: u64}

implement judge for even_tag
│ type item := tag
│ control of(rule: &self, value: &tag) ■ yes │ no
│ │ ? value.even → ■ yes
│ │ ■ no
│ ╵
╵

control make_tag(numbers: [u64]) ■ made {out: [tag]}
│ ~out: [tag] := []
│ ∀ n ∈ numbers
│ ║ out.push(tag {n, n mod 2 = 0})
│ ■ made {out}
╵

control read_tag(values: [tag]) ■ read {out: [u64]}
│ ~out: [u64] := []
│ ∀ value ∈ values
│ ║ out.push(value.number)
│ ■ read {out}
╵

",
    },
    Item {
        name: "number",
        mark: "",
        host: false,
        uses: "\
struct even_number {by: u64}

implement judge for even_number
│ type item := u64
│ control of(rule: &self, value: &u64) ■ yes │ no
│ │ ? value mod 2 = 0 → ■ yes
│ │ ■ no
│ ╵
╵

control make_number(numbers: [u64]) ■ made {out: [u64]}
│ ■ made {numbers}
╵

control read_number(values: [u64]) ■ read {out: [u64]}
│ ■ read {values}
╵

",
    },
    Item {
        name: "text",
        mark: "",
        host: false,
        uses: "\
struct even_text {by: u64}

implement judge for even_text
│ type item := string
│ control of(rule: &self, value: &string) ■ yes │ no
│ │ ? len(value) mod 2 = 0 → ■ yes
│ │ ■ no
│ ╵
╵

control make_text(numbers: [u64]) ■ made {out: [string]}
│ ~out: [string] := []
│ ∀ n ∈ numbers
│ ║ ~text: string := \"\"
│ ║ ? n = 1 → text ← \"a\"
│ ║ ? n = 2 → text ← \"ab\"
│ ║ ? n = 3 → text ← \"abc\"
│ ║ ? n = 4 → text ← \"abcd\"
│ ║ ? n = 5 → text ← \"abcde\"
│ ║ ? n = 6 → text ← \"abcdef\"
│ ║ ? n = 7 → text ← \"abcdefg\"
│ ║ out.push(text)
│ ■ made {out}
╵

control read_text(values: [string]) ■ read {out: [u64]}
│ ~out: [u64] := []
│ ∀ value ∈ values
│ ║ out.push(u64(len(value)))
│ ■ read {out}
╵

",
    },
    Item {
        name: "bytes",
        mark: "",
        host: false,
        uses: "\
struct even_bytes {by: u64}

implement judge for even_bytes
│ type item := [u8]
│ control of(rule: &self, value: &[u8]) ■ yes │ no
│ │ ? len(value) mod 2 = 0 → ■ yes
│ │ ■ no
│ ╵
╵

control make_bytes(numbers: [u64]) ■ made {out: [[u8]]}
│ ~out: [[u8]] := []
│ ∀ n ∈ numbers
│ ║ ~bytes: [u8] := []
│ ║ ↻ fill(i: u64 := 0)
│ ║ ║ ? i ≥ n → □
│ ║ ║ bytes.push(7)
│ ║ ║ ↑ fill(i + 1)
│ ║ out.push(bytes)
│ ■ made {out}
╵

control read_bytes(values: [[u8]]) ■ read {out: [u64]}
│ ~out: [u64] := []
│ ∀ value ∈ values
│ ║ out.push(u64(len(value)))
│ ■ read {out}
╵

",
    },
    Item {
        name: "boxed",
        mark: "",
        host: false,
        uses: "\
struct twin {one: box<u64>, two: box<u64>}

control held(value: &u64) ■ is {number: u64}
│ ■ is {value}
╵

struct even_boxed {by: u64}

implement judge for even_boxed
│ type item := twin
│ control of(rule: &self, value: &twin) ■ yes │ no
│ │ Δ held(value.one): is {number}
│ │ ? number mod 2 = 0 ∧ value.one = value.two → ■ yes
│ │ ■ no
│ ╵
╵

control make_boxed(numbers: [u64]) ■ made {out: [twin]}
│ ~out: [twin] := []
│ ∀ n ∈ numbers
│ ║ out.push(twin {box(n), box(n)})
│ ■ made {out}
╵

control read_boxed(values: [twin]) ■ read {out: [u64]}
│ ~out: [u64] := []
│ ∀ value ∈ values
│ ║ Δ held(value.two): is {number}
│ ║ out.push(number)
│ ■ read {out}
╵

",
    },
    Item {
        name: "sealed",
        mark: "▾",
        host: true,
        uses: "\
extern resource key

extern control issue() ■ issued {k: key}

extern control redeem(k: key) ■ redeemed

struct sealed {number: u64, k: key}

struct even_sealed {by: u64}

implement judge for even_sealed
│ type item := sealed
│ control of(rule: &self, value: &sealed) ■ yes │ no
│ │ ? value.number mod 2 = 0 → ■ yes
│ │ ■ no
│ ╵
╵

control make_sealed(numbers: [u64]) ■ made {out: [sealed]}
│ ~out: [sealed] := []
│ ∀ n ∈ numbers
│ ║ Δ issue(): issued {k}
│ ║ out.push(sealed {n, ▾k})
│ ■ made {▾out}
╵

control read_sealed(values: [sealed]) ■ read {out: [u64]}
│ ~out: [u64] := []
│ ∀ value ∈ ▾values
│ ║ sealed {number, k} := ▾value
│ ║ redeem(▾k)
│ ║ out.push(number)
│ ■ read {out}
╵

",
    },
];

/// What became of the generic programs of a campaign and of their mutants.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub programs: u64,
    /// Runs in both interpreters that gave what the model gives.
    pub runs: u64,
    pub native_runs: u64,
    /// Mutants, and of them those that the reader refuses, those that the
    /// checker refuses at the abstract types, and those that it accepts there.
    pub mutants: u64,
    pub unread: u64,
    pub rejected: u64,
    pub accepted: u64,
    /// Refused mutants of which a run is stuck at some type.
    pub rejected_stuck: u64,
    /// Accepted mutants that give another answer than the program.
    pub accepted_differ: u64,
    /// Mutants, and programs under a weaker bound, on which the checker
    /// reached its limit.
    pub limited: u64,
    /// The programs whose bound names a kind.
    pub bounded: u64,
    /// Their uses at a type of a larger kind that the reader refuses.
    pub larger: u64,
    /// The same code under each weaker bound, and of it the programs that the
    /// reader refuses and those that the checker refuses at the abstract
    /// types, since a step needs the bound; the others run as before.
    pub weaker: u64,
    pub weaker_unread: u64,
    pub weaker_rejected: u64,
    /// No step needs the bound.
    pub weaker_accepted: u64,
    /// One does, and no run reaches it.
    pub weaker_unreached: u64,
    /// Those that the checker refuses of which a run is stuck at some type.
    pub weaker_stuck: u64,
}

/// The source that a campaign of slice 5 tries for this seed, with the
/// answers that the model gives.
pub fn source(seed: u64, fuel: u64) -> Option<String> {
    let generic = Generic::draw(seed)?;
    Some(format!(
        "{}//! check\n{}",
        generic.program(generic.kind),
        generic.directives(fuel, generic.kind)
    ))
}

type Runs = (crate::typed::Program, Vec<NativeRunSpec>);

/// Reads the program, and its runs from the directives.
fn read(rails: &str, directives: &str) -> Result<Runs, String> {
    let elaborated = surface::elaborate_with_warnings(rails).map_err(|error| error.to_string())?;
    script::native_surface_runs(&elaborated, &format!("{rails}{directives}"))
}

fn abstractly(source: &str) -> Result<crate::typed::Program, String> {
    crate::load_surface_with_templates(source)?
        .1
        .ok_or_else(|| "no generic declaration".to_string())
}

/// What the checker says of the generic code at its abstract types, and of
/// the program at the types it uses.
fn verdicts(rails: &str, seconds: u64) -> (Checked, Checked) {
    (
        checker_with_site(rails, seconds, abstractly).0,
        checker_with_site(rails, seconds, crate::load_surface).0,
    )
}

/// The generic programs alone of `count` seeds from `first`, which a campaign
/// of slice 5 tries beside the other programs of those seeds.
pub fn campaign(first: u64, count: u64, options: &Options) -> Report {
    let mut report = Report::default();
    for seed in first..first + count {
        try_seed(seed, options, &mut report);
    }
    report
}

/// The bounds alone of the generic programs of these seeds: their uses at a
/// type of a larger kind and the same code under each weaker bound, which a
/// campaign with mutants tries beside those.
pub fn bounds(first: u64, count: u64, options: &Options) -> Report {
    let mut report = Report::default();
    let mut counts = Counts::default();
    for seed in first..first + count {
        let Some(generic) = Generic::draw(seed) else {
            continue;
        };
        counts.programs += 1;
        counts.bounded += u64::from(generic.kind < Kind::Must);
        generic.try_bounds(options, &mut counts, &mut |kind, detail, program, runs| {
            report
                .findings
                .push(finding(seed, kind, detail, program, runs));
        });
    }
    report.generics = counts;
    report
}

fn finding(seed: u64, kind: &'static str, detail: String, program: &str, runs: &str) -> Finding {
    Finding {
        seed,
        kind,
        detail,
        program: format!("{program}//! check\n{runs}"),
        reference_core: None,
        language: FindingLanguage::Rails,
    }
}

pub(super) fn try_seed(seed: u64, options: &Options, report: &mut Report) {
    let Some(generic) = Generic::draw(seed) else {
        return;
    };
    let kind = generic.kind;
    report.generics.programs += 1;
    report.generics.bounded += u64::from(kind < Kind::Must);
    let code = generic.generic_code(kind);
    let rails = generic.program(kind);
    let directives = generic.directives(options.fuel, kind);
    let mut counts = std::mem::take(&mut report.generics);
    let mut find = |kind, detail, program: &str, runs: &str| {
        report
            .findings
            .push(finding(seed, kind, detail, program, runs));
    };
    match generic.compare(&rails, &directives, options, &mut counts) {
        Err(detail) => find("generic", detail, &rails, &directives),
        Ok(()) if options.mutants && options.checker => {
            for mutant in mutants(&code, &mut Rng::new(mix(&[seed, 0x6d75_7461_6e74]))) {
                let changed = Generic::around(&mutant, kind, items(kind));
                let types = items(kind).len();
                let tried = try_mutant(&changed, &directives, types, options, &mut counts);
                if let Err(detail) = tried {
                    find("generic-mutant", detail, &changed, &directives);
                }
            }
            generic.try_bounds(options, &mut counts, &mut find);
        }
        Ok(()) => {}
    }
    report.generics = counts;
}

impl Generic {
    fn compare(
        &self,
        rails: &str,
        directives: &str,
        options: &Options,
        counts: &mut Counts,
    ) -> Result<(), String> {
        let (program, specs) = read(rails, directives)?;
        let expected: Vec<String> = self
            .inputs
            .iter()
            .flat_map(|(xs, ys)| std::iter::repeat_n(self.expected(xs, ys), items(self.kind).len()))
            .collect();
        if specs.len() != expected.len() {
            return Err(format!("{} runs for {}", specs.len(), expected.len()));
        }
        if options.checker {
            let (of_types, of_uses) = verdicts(rails, options.seconds);
            if !matches!(
                (&of_types, &of_uses),
                (Checked::Accepted, Checked::Accepted)
            ) {
                return Err(format!("abstract types: {of_types:?}; uses: {of_uses:?}"));
            }
        }
        for (bits, config) in configs(options.fuel) {
            for (spec, expected) in specs.iter().zip(&expected) {
                let mut host = Script {
                    answers: spec.answers.iter().cloned().collect(),
                };
                let arguments = spec.arguments.clone();
                let result = compare(&program, &spec.entry, arguments, &mut host, &config);
                let end = result.oracle.end.to_string();
                if !matches!(result.verdict, Verdict::Same) || end != *expected {
                    return Err(format!(
                        "{}({:?}), usize {bits}: expected {expected}, got {end}, {:?}",
                        spec.entry, spec.arguments, result.verdict
                    ));
                }
                counts.runs += 1;
            }
            if !options.native || !options.checker {
                continue;
            }
            for level in [0, 2] {
                let results = run_native_batch(&program, &specs, bits, level)?;
                for ((end, _), (spec, expected)) in results.iter().zip(specs.iter().zip(&expected))
                {
                    if end.to_string() != *expected {
                        return Err(format!(
                            "compiled {}({:?}), usize {bits} -O{level}: expected {expected}, got {end}",
                            spec.entry, spec.arguments
                        ));
                    }
                    counts.native_runs += 1;
                }
            }
        }
        Ok(())
    }

    /// The program at each type of a larger kind than its bound takes, and
    /// under each weaker bound. What is wrong goes to `find`, with the program
    /// and its runs.
    fn try_bounds(
        &self,
        options: &Options,
        counts: &mut Counts,
        find: &mut impl FnMut(&'static str, String, &str, &str),
    ) {
        let kind = self.kind;
        for item in larger(kind) {
            let code = self.generic_code(kind);
            let changed = Generic::around(&code, kind, std::slice::from_ref(item));
            match surface::elaborate_with_warnings(&changed) {
                Err(error) if error.to_string().ends_with("[U29]") => counts.larger += 1,
                Err(error) => find("generic-bound", error.to_string(), &changed, ""),
                Ok(_) => find("generic-bound", "it is read".to_string(), &changed, ""),
            }
        }
        for weaker in [Kind::Drop, Kind::Must] {
            if weaker > kind
                && let Err(detail) = self.try_weaker(weaker, options, counts)
            {
                let directives = self.directives(options.mutant_fuel, weaker);
                find("generic-bound", detail, &self.program(weaker), &directives);
            }
        }
    }

    /// The same code under a weaker bound. Where a step needs the bound, the
    /// code is refused, by the reader or at the abstract types and at a type
    /// of the larger kind, unless the checker knows that no run gets to the
    /// step. Where none does, it is accepted. Accepted code gives the model's
    /// answer at the types of the larger kind too.
    fn try_weaker(
        &self,
        weaker: Kind,
        options: &Options,
        counts: &mut Counts,
    ) -> Result<(), String> {
        counts.weaker += 1;
        let needed = needs(&self.steps) < weaker;
        let rails = self.program(weaker);
        let directives = self.directives(options.mutant_fuel, weaker);
        let (program, specs) = match read(&rails, &directives) {
            Ok(runs) => runs,
            // A clone, and a promise.
            Err(error) if needed && (error.ends_with("[C1]") || error.ends_with("[W17]")) => {
                counts.weaker_unread += 1;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let (of_types, of_uses) = verdicts(&rails, options.seconds);
        let accepted = match (&of_types, &of_uses) {
            (Checked::Accepted, Checked::Accepted) => true,
            (Checked::Rejected(_), Checked::Rejected(_)) if needed => false,
            (Checked::Limited(_) | Checked::TimedOut, _)
            | (_, Checked::Limited(_) | Checked::TimedOut) => {
                counts.limited += 1;
                return Ok(());
            }
            _ => {
                return Err(format!(
                    "a step needs the bound: {needed}; abstract types: {of_types:?}; uses: {of_uses:?}"
                ));
            }
        };
        let types = items(weaker).len();
        let ran = run_by_type(&program, &specs, &directives, types, options);
        if !accepted {
            counts.weaker_rejected += 1;
            counts.weaker_stuck += u64::from(ran.stuck.is_some());
        } else if ran.stuck.is_some() || ran.differ || ran.uneven.is_some() {
            return Err(format!(
                "accepted: stuck {:?}, another answer {}, {:?}",
                ran.stuck, ran.differ, ran.uneven
            ));
        } else if needed {
            counts.weaker_unreached += 1;
        } else {
            counts.weaker_accepted += 1;
        }
        Ok(())
    }
}

/// How many mutants of one program are tried.
const MUTANTS: usize = 12;

/// Some of the texts that differ from `code` in one line: left out, written
/// twice, in the other order with the next, with the vectors `a` and `b` in
/// each other's place, with the bound of a comparison moved, or with one name
/// for another.
fn mutants(code: &str, rng: &mut Rng) -> Vec<String> {
    let lines: Vec<&str> = code.lines().collect();
    let body: Vec<usize> = (0..lines.len())
        .filter(|at| lines[*at].starts_with(['│', '╞']))
        .collect();
    let swap = |line: &str, one: &str, other: &str| {
        line.replace(one, "\0")
            .replace(other, one)
            .replace('\0', other)
    };
    (0..MUTANTS)
        .map(|_| {
            let at = *rng.pick(&body);
            let line = lines[at];
            let mut out: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
            match rng.index(6) {
                0 => {
                    out.remove(at);
                }
                1 => out.insert(at, line.to_string()),
                2 if at + 1 < lines.len() => out.swap(at, at + 1),
                3 => out[at] = swap(line, " a", " b"),
                4 => out[at] = swap(&swap(line, " ≥ ", " > "), " → ■", " → □"),
                _ => {
                    for (one, other) in [("left", "right"), ("(x", "(tail"), ("rest", "tail")] {
                        if line.contains(one) {
                            out[at] = swap(line, one, other);
                            break;
                        }
                    }
                }
            }
            out.join("\n") + "\n"
        })
        .filter(|changed| changed != code)
        .collect()
}

/// What the runs of a changed program gave.
struct Ran {
    /// A run that is stuck.
    stuck: Option<String>,
    /// Whether a run at the first type gives another answer than the model.
    differ: bool,
    /// The ends of a run whose ends are not the same at every type.
    uneven: Option<Vec<String>>,
}

/// Runs the program at each of its types, whose runs stand beside each other.
fn run_by_type(
    program: &crate::typed::Program,
    specs: &[NativeRunSpec],
    directives: &str,
    types: usize,
    options: &Options,
) -> Ran {
    let (_, config) = configs(options.mutant_fuel)
        .into_iter()
        .next()
        .expect("one");
    let mut ran = Ran {
        stuck: None,
        differ: false,
        uneven: None,
    };
    for (specs, line) in specs.chunks(types).zip(directives.lines().step_by(types)) {
        let mut ends = Vec::new();
        for spec in specs {
            let mut host = Script {
                answers: spec.answers.iter().cloned().collect(),
            };
            let arguments = spec.arguments.clone();
            let run = oracle::run(program, &spec.entry, arguments, &mut host, &config);
            if let oracle::End::Stuck(state) = &run.end {
                ran.stuck = Some(format!("{}({:?}): {state:?}", spec.entry, spec.arguments));
            }
            ends.push(run.end.to_string());
        }
        ran.differ |= !line.ends_with(&ends[0]);
        if ends.iter().any(|end| *end != ends[0]) {
            ran.uneven = Some(ends);
        }
    }
    ran
}

/// A mutant that the checker accepts at the abstract types is accepted and
/// ends at each type that it is used at, with one answer at all of them.
fn try_mutant(
    rails: &str,
    directives: &str,
    types: usize,
    options: &Options,
    counts: &mut Counts,
) -> Result<(), String> {
    counts.mutants += 1;
    let Ok((program, specs)) = read(rails, directives) else {
        counts.unread += 1;
        return Ok(());
    };
    let (of_types, of_uses) = verdicts(rails, options.seconds);
    match (&of_types, &of_uses) {
        (Checked::Accepted, Checked::Accepted) => counts.accepted += 1,
        (Checked::Rejected(_), _) => counts.rejected += 1,
        (Checked::Limited(_) | Checked::TimedOut, _)
        | (Checked::Accepted, Checked::Limited(_) | Checked::TimedOut) => {
            counts.limited += 1;
            return Ok(());
        }
        _ => return Err(format!("abstract types: {of_types:?}; uses: {of_uses:?}")),
    }
    let ran = run_by_type(&program, &specs, directives, types, options);
    if !matches!(of_types, Checked::Accepted) {
        counts.rejected_stuck += u64::from(ran.stuck.is_some());
        return Ok(());
    }
    // A free theorem: code that knows nothing of the type but its kind does
    // the same at every type.
    if let Some(ends) = ran.uneven {
        return Err(format!("the types give different answers: {ends:?}"));
    }
    if let Some(stuck) = ran.stuck {
        return Err(format!("accepted and stuck: {stuck}"));
    }
    counts.accepted_differ += u64::from(ran.differ);
    Ok(())
}
