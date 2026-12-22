//! Seeded generic Rails programs ([U24], [T1a]). A generic control `work`
//! goes through some steps on two vectors of an item type that it knows
//! nothing of but a bound. It is used at five types, each of whose values
//! stands for a number, and every use is given the same numbers. The steps
//! have to give what a model of them on plain numbers gives, at every type.
//!
//! The checker reads `work` once, at abstract types. What it accepts there
//! has to be accepted, and never stuck, at every type: that is what the
//! mutants ask, which change one line of the generic code.

use super::{Checked, Finding, FindingLanguage, Options, Report, checker_with_site, configs};
use crate::codegen::{NativeRunSpec, run_native_batch};
use crate::differential::{Verdict, compare};
use crate::host::Script;
use crate::rng::{Rng, mix};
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
    /// Some steps, this often.
    Again(u64, Vec<Step>),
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
    steps: Vec<Step>,
    /// What the two vectors of a run stand for.
    inputs: Vec<(Vec<u64>, Vec<u64>)>,
}

fn draw_steps(rng: &mut Rng, count: usize, depth: usize) -> Vec<Step> {
    (0..count)
        .map(|_| {
            let side = *rng.pick(&[Side::A, Side::B]);
            let (i, j) = (rng.index(5), rng.index(5));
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
                    Step::Again(1 + rng.below(3), draw_steps(rng, inner, depth + 1))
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
        let count = 3 + rng.index(5);
        let steps = draw_steps(&mut rng, count, 0);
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
        Some(Generic { steps, inputs })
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

    /// The generic declarations: what a mutant changes a line of.
    fn generic_code(&self) -> String {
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
        out.push_str(
            "control work<r: judge>(rule: &r, xs: [r.item], ys: [r.item])\n    ■ done {a: [r.item], b: [r.item], count: u64}\n│ ~a := xs\n│ ~b := ys\n│ ~count: u64 := 0\n",
        );
        write_steps(&mut out, &self.steps, 0, &mut 0);
        out.push_str("│ ■ done {a, b, count}\n╵\n\n");
        out
    }

    fn directives(&self, fuel: u64) -> String {
        let mut out = String::new();
        for (xs, ys) in &self.inputs {
            let expected = self.expected(xs, ys);
            for item in ITEMS {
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

    /// The program with this generic code: its uses at five types.
    fn around(generic: &str) -> String {
        let mut out = format!("{JUDGE}{generic}");
        for Item {
            name, mark, uses, ..
        } in ITEMS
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
│ type item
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

const ITEMS: [Item; 5] = [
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
    /// Mutants on which the checker reached its limit.
    pub limited: u64,
}

/// The source that a campaign of slice 5 tries for this seed, with the
/// answers that the model gives.
pub fn source(seed: u64, fuel: u64) -> Option<String> {
    let generic = Generic::draw(seed)?;
    Some(format!(
        "{}//! check\n{}",
        Generic::around(&generic.generic_code()),
        generic.directives(fuel)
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

pub(super) fn try_seed(seed: u64, options: &Options, report: &mut Report) {
    let Some(generic) = Generic::draw(seed) else {
        return;
    };
    report.generics.programs += 1;
    let code = generic.generic_code();
    let rails = Generic::around(&code);
    let directives = generic.directives(options.fuel);
    let mut counts = std::mem::take(&mut report.generics);
    let mut find = |kind, detail, program: &str| {
        report.findings.push(Finding {
            seed,
            kind,
            detail,
            program: format!("{program}//! check\n{directives}"),
            reference_core: None,
            language: FindingLanguage::Rails,
        });
    };
    match generic.compare(&rails, &directives, options, &mut counts) {
        Err(detail) => find("generic", detail, &rails),
        Ok(()) if options.mutants && options.checker => {
            for mutant in mutants(&code, &mut Rng::new(mix(&[seed, 0x6d75_7461_6e74]))) {
                let changed = Generic::around(&mutant);
                if let Err(detail) = try_mutant(&changed, &directives, options, &mut counts) {
                    find("generic-mutant", detail, &changed);
                }
            }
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
            .flat_map(|(xs, ys)| std::iter::repeat_n(self.expected(xs, ys), ITEMS.len()))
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

/// A mutant that the checker accepts at the abstract types is accepted and
/// ends at each type that it is used at, with one answer at all of them.
fn try_mutant(
    rails: &str,
    directives: &str,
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
    let accepted = matches!(of_types, Checked::Accepted);
    let (_, config) = configs(options.mutant_fuel)
        .into_iter()
        .next()
        .expect("one");
    let mut stuck = None;
    let mut differ = false;
    for (specs, line) in specs
        .chunks(ITEMS.len())
        .zip(directives.lines().step_by(ITEMS.len()))
    {
        let mut ends = Vec::new();
        for spec in specs {
            let mut host = Script {
                answers: spec.answers.iter().cloned().collect(),
            };
            let run = oracle::run(
                &program,
                &spec.entry,
                spec.arguments.clone(),
                &mut host,
                &config,
            );
            if let oracle::End::Stuck(state) = &run.end {
                stuck = Some(format!("{}({:?}): {state:?}", spec.entry, spec.arguments));
            }
            ends.push(run.end.to_string());
        }
        differ |= !line.ends_with(&ends[0]);
        // A free theorem: code that knows nothing of the type does the same
        // at every type.
        if accepted && ends.iter().any(|end| *end != ends[0]) {
            return Err(format!("the types give different answers: {ends:?}"));
        }
    }
    match (accepted, stuck) {
        (true, Some(stuck)) => return Err(format!("accepted and stuck: {stuck}")),
        (false, Some(_)) => counts.rejected_stuck += 1,
        (true, None) => counts.accepted_differ += u64::from(differ),
        (false, None) => {}
    }
    Ok(())
}
