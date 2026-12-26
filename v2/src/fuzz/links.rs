//! Seeded programs about one type of resource, for the policies that it keeps
//! ([PL7] of the core). The programs of the slices have few resources: none
//! lies in a vector, a map or a cell there, and no task is lent one. Here every
//! statement does something with a link: it is led by the host through each
//! kind of borrow, goes through structs, variants, captured outcomes, loops,
//! stores and controls, is lent and given to tasks, and is held where a fault
//! or a stop comes.
//!
//! A program is a function of its seed, and the checker accepts each without a
//! policy: a block ends all that it has made, on every history. Its host is
//! that of `ways.rs`, which gives back what it was given or makes another.

use crate::rng::{Rng, mix};
use crate::ways::Way;
use std::fmt::Write;

/// What the host offers for a link.
const HOST: &str = "\
extern resource link on fault release
struct pair {a: link, b: link}
struct parcel {n: u8, l: link}
struct crate {n: u8, all: [link]}
view struct lens {n: u8, at: &~link}
variant slot {full {to: link} │ free}
variant nest {more {of: box⟨pair⟩} │ none}
extern control coin() ■ {heads │ tails} uses net.ctl
extern control dial() ■ {up {to: link}} uses net.ctl
extern control read(from: &~link) ■ {done │ closed} uses net.read
extern control bump(at: &~link) ■ {done} faults uses net.read
extern control splice(from: &~link, to: &~link) ■ {done} faults uses net.write
extern control pick(of: &~pair) ■ {one {it: &~link ∈ of}} uses net.ctl
extern control send(to: link) ■ {sent {back: link} │ lost} faults uses net.write
extern control post(it: parcel) ■ {back {to: link}} uses net.write
extern control jolt() ■ {done} faults uses net.ctl
extern control sort(all: [link]) ■ {sorted {to: [link]}} uses net.write
extern control front(of: &~[link]) ⊢ len(of) > 0 ■ {one {it: &~link ∈ of}} uses net.ctl
extern control face(of: &[link]) ⊢ len(of) > 0 ■ {one {it: &link ∈ of}} uses net.ctl
extern control scrap(all: [link]) ■ {done} uses net.ctl
extern control scrap_box(all: box⟨pair⟩) ■ {done} uses net.ctl
extern control scrap_map(all: u8 ⇀ link) ■ {done} uses net.ctl
contingent extern control probe(at: &link) ■ {done} uses net.read
contingent extern control hang_up(which: link) ■ {done} uses net.ctl
contingent extern control redial() ■ {up {to: link}} uses net.ctl
contingent extern control mend(at: &~link) ■ {done} uses net.read
";

/// What it completes later.
const WAITS: &str = "\
extern async control tick() ■ {ok} faults uses net.ctl
extern async control pull(from: &~link) ■ {got} faults uses net.read
extern async control ask(from: &~link) ■ {got │ cancelled} uses net.read
extern async control choose(of: &~pair) ■ {one {it: &~link ∈ of} │ cancelled} uses net.ctl
extern async control pass(to: link) ■ {ok {back: link} │ cancelled} uses net.write
";

const EFFECTS: &str = "faults uses net.ctl, net.read, net.write";

/// The program of `seed` for a slice, and what draws its policy. It has tasks
/// where the slice has them.
pub(super) fn of(seed: u64, slice: u8) -> (String, Rng) {
    // Two small numbers beside each other in `mix` can change places, and the
    // program is drawn from this source itself: another slice has others.
    let of_slice = mix(&[u64::from(slice), 0x006c_696e_6b73]);
    let mut rng = Rng::new(mix(&[of_slice, seed]));
    (program(&mut rng, slice >= 4), rng)
}

/// The text of a program, with tasks or without. Its entry is `f`.
fn program(rng: &mut Rng, tasks: bool) -> String {
    let mut out = HOST.to_string();
    if tasks {
        out.push_str(WAITS);
    }
    // Half of the programs have the plain steps and shapes alone. The others
    // store and lend so much that fewer policies are accepted there.
    let is_plain = rng.chance(1, 2);
    let mut known: Vec<Signature> = Vec::new();
    for at in 0..2 + rng.index(3) {
        let shapes = [
            Shape::Lend,
            Shape::Lend,
            Shape::Look,
            Shape::Pass,
            Shape::Pass,
            Shape::Keep,
            Shape::Both,
            Shape::Choose,
            Shape::Shelf,
            Shape::Make,
            Shape::Guard,
        ];
        let more = [Shape::Lens, Shape::Pack, Shape::Ahead, Shape::Drawer];
        let more = if is_plain { &[][..] } else { &more };
        let shape = *rng.pick(&[&shapes, more].concat());
        let signature = Signature {
            name: format!("c{at}"),
            shape,
            is_async: tasks && !shape.lends() && rng.chance(1, 2),
            counts: shape == Shape::Lend && rng.chance(1, 3),
        };
        let mut body = Body::of(rng, (tasks, is_plain), &known, &signature);
        body.write();
        out.push_str(&body.text);
        known.push(signature);
    }
    let entry = Signature {
        name: "f".to_string(),
        shape: Shape::Entry,
        is_async: tasks && rng.chance(3, 4),
        counts: false,
    };
    let mut body = Body::of(rng, (tasks, is_plain), &known, &entry);
    body.write();
    out.push_str(&body.text);
    out
}

/// The ways of the host of one run.
pub(super) struct Drawn(pub(super) Rng);

impl Way for Drawn {
    fn choose(&mut self, count: usize) -> usize {
        self.0.index(count)
    }

    fn cancels(&mut self) -> bool {
        self.0.chance(1, 12)
    }
}

/// What a control is given, and how it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Entry,
    /// It is lent a link, which it can lead.
    Lend,
    /// It is lent a link to look at.
    Look,
    /// It is given a link and may give one back.
    Pass,
    /// It is given a link and lent a vector.
    Keep,
    /// It is lent two links in a struct.
    Both,
    /// The same, and it lends one of them.
    Choose,
    /// It is lent a vector.
    Shelf,
    /// It gives a link.
    Make,
    /// It is a named boundary with two links, of which it retains one.
    Guard,
    /// It is given a view with a borrow of a link.
    Lens,
    /// It gives a vector.
    Pack,
    /// It is lent a vector that is not empty, and lends the first link.
    Ahead,
    /// It is lent a map.
    Drawer,
}

impl Shape {
    /// Whether its payload has a borrow.
    fn lends(self) -> bool {
        matches!(self, Shape::Choose | Shape::Ahead)
    }
}

#[derive(Clone, Debug)]
struct Signature {
    name: String,
    shape: Shape,
    is_async: bool,
    /// It calls itself, with a number that says how often.
    counts: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Link,
    Pair,
    /// `[link]`.
    Shelf,
    /// `u8 ⇀ link`.
    Drawer,
    /// `cell⟨link⟩`.
    Cell,
    /// `box⟨slot⟩`.
    Boxed,
    /// A view with a borrow of a link.
    Lens,
}

/// A name that is available on every history of a block.
#[derive(Clone, Debug)]
struct Held {
    name: String,
    what: What,
    /// It can be lent exclusively.
    leads: bool,
    /// The body owns it, and ends it before it ends itself.
    owned: bool,
    /// The block can move it.
    free: bool,
}

/// How the histories of a block can end inside of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sealed {
    /// By an exit or a fault.
    Open,
    /// A boundary around it has a link in its care: by a fault alone.
    Care,
    /// A set of tasks is there: by a fault alone, and nothing begins that
    /// takes a fault up.
    Set,
}

struct Body<'a> {
    rng: &'a mut Rng,
    known: &'a [Signature],
    signature: &'a Signature,
    /// Whether the program has tasks.
    tasks: bool,
    /// Whether it has the plain steps alone.
    is_plain: bool,
    text: String,
    depth: usize,
    names: usize,
    sealed: Sealed,
}

fn and(guard: &str, more: &str) -> String {
    match guard {
        "⊤" => more.to_string(),
        _ => format!("{guard} ∧ {more}"),
    }
}

impl<'a> Body<'a> {
    fn of(
        rng: &'a mut Rng,
        (tasks, is_plain): (bool, bool),
        known: &'a [Signature],
        signature: &'a Signature,
    ) -> Self {
        Self {
            rng,
            known,
            signature,
            tasks,
            is_plain,
            text: String::new(),
            depth: 1,
            names: 0,
            sealed: Sealed::Open,
        }
    }

    fn name(&mut self, of: &str) -> String {
        self.names += 1;
        format!("{of}{}", self.names)
    }

    fn line(&mut self, line: &str) {
        let indent = "  ".repeat(self.depth);
        writeln!(self.text, "{indent}{line}").expect("a string");
    }

    /// `guard ▷ command`.
    fn say(&mut self, guard: &str, command: &str) {
        self.line(&format!("{guard} ▷ {command}"));
    }

    /// A decision on `operation`, by the name of its site.
    fn decide(&mut self, guard: &str, operation: &str, ways: &str) -> String {
        let site = self.name("d");
        self.say(guard, &format!("{site} : Δ {operation} ▸ {ways}"));
        site
    }

    /// The two ways of a decision that the host takes.
    fn toss(&mut self, guard: &str) -> (String, String) {
        let site = self.decide(guard, "coin()", "heads │ tails");
        (
            and(guard, &format!("{site}.heads")),
            and(guard, &format!("{site}.tails")),
        )
    }

    fn write(&mut self) {
        let Signature {
            name,
            shape,
            is_async,
            counts,
        } = self.signature;
        let mut held = Vec::new();
        let mut give = |name: &str, what, leads, owned| {
            held.push(Held {
                name: name.to_string(),
                what,
                leads,
                owned,
                free: owned,
            });
        };
        let of = match shape {
            Shape::Entry => "() ■ {ok}",
            Shape::Lend => {
                give("at", What::Link, true, false);
                match counts {
                    true => "(at: &~link, n: u8) ■ {ok │ no}",
                    false => "(at: &~link) ■ {ok │ no}",
                }
            }
            Shape::Look => {
                give("at", What::Link, false, false);
                "(at: &link) ■ {ok}"
            }
            Shape::Pass => {
                give("at", What::Link, false, true);
                "(at: link) ■ {back {it: link} │ gone}"
            }
            Shape::Keep => {
                give("at", What::Link, false, true);
                give("shelf", What::Shelf, true, false);
                "(at: link, shelf: &~[link]) ■ {kept}"
            }
            Shape::Both => {
                give("both", What::Pair, true, false);
                "(both: &~pair) ■ {ok}"
            }
            Shape::Choose => {
                give("both", What::Pair, true, false);
                "(both: &~pair) ■ {one {it: &~link ∈ both}}"
            }
            Shape::Shelf => {
                give("shelf", What::Shelf, true, false);
                "(shelf: &~[link]) ■ {ok}"
            }
            Shape::Make => "() ■ {made {it: link}}",
            Shape::Lens => {
                give("lens", What::Lens, true, false);
                "(lens: lens) ■ {ok}"
            }
            Shape::Pack => "() ■ {packed {all: [link]}}",
            // It stays as long as it is.
            Shape::Ahead => {
                give("shelf", What::Shelf, false, false);
                "(shelf: &~[link]) ⊢ len(shelf) > 0 ■ {one {it: &~link ∈ shelf}}"
            }
            Shape::Drawer => {
                give("drawer", What::Drawer, true, false);
                "(drawer: &~u8 ⇀ link) ■ {ok}"
            }
            Shape::Guard => return self.write_boundary(),
        };
        let is_async = if *is_async { "async " } else { "" };
        let head = format!("{is_async}control {name}{of} {EFFECTS}\n");
        self.text.push_str(&head);
        if *counts {
            self.say("⊤", "z : ? n = 0");
            self.say("z.true", "■ no");
        }
        let steps = match shape {
            Shape::Entry => 4 + self.rng.index(5),
            _ => 2 + self.rng.index(5),
        };
        match shape {
            // A vector stays as long as it is where a loop may end the body.
            Shape::Ahead => self.sealed = Sealed::Care,
            Shape::Keep if self.rng.chance(1, 3) => {
                held.remove(0);
                self.decide("⊤", "push(&~shelf, at)", "done");
            }
            _ => {}
        }
        self.steps("⊤", &mut held, steps);
        if *counts {
            let site = self.invoke("⊤", &self.signature.clone(), "&~at, n - 1", "ok │ no");
            self.leave(&format!("{site}.no"), &held);
        }
        self.leave("⊤", &held);
    }

    /// A named boundary. What it retains is there wherever a fault may come.
    /// A parameter that is marked `~` can be led, and be replaced. A source
    /// aside draws that, so that a program without a mark is what it was
    /// before there were any.
    fn write_boundary(&mut self) {
        let mut aside = Rng::new(mix(&[self.rng.clone().word(), 0x6d61_726b]));
        let (kept, more) = (aside.chance(1, 2), aside.chance(1, 2));
        let mark = |is_marked| if is_marked { "~" } else { "" };
        let is_async = if self.signature.is_async {
            "async "
        } else {
            ""
        };
        let name = &self.signature.name;
        let head = format!(
            "{is_async}boundary {name}({}kept: link, {}more: link) retains kept {{\n",
            mark(kept),
            mark(more)
        );
        self.text.push_str(&head);
        let held = |name: &str, leads, free| Held {
            name: name.to_string(),
            what: What::Link,
            leads,
            owned: true,
            free,
        };
        let mut all = vec![held("more", more, true), held("kept", kept, false)];
        if kept && aside.chance(1, 4) {
            self.replace("kept", "dial");
        }
        let steps = 1 + self.rng.index(4);
        self.steps("⊤", &mut all, steps);
        if kept && aside.chance(1, 4) {
            self.replace("kept", "dial");
        }
        self.leave("⊤", &all);
        self.depth -= 1;
        self.line("} contingency (m : string) {");
        self.depth += 1;
        if kept && aside.chance(2, 3) {
            self.decide("⊤", "mend(&~kept)", "done");
        }
        if kept && aside.chance(1, 4) {
            self.replace("kept", "redial");
        }
        self.repair("kept");
        let ends = ["terminate", "escalate"];
        let ends = *self.rng.pick(&ends);
        self.say("⊤", ends);
        self.depth -= 1;
        self.line("}");
        self.depth += 1;
    }

    /// The marked parameter `name` gets another link, which `from` gives,
    /// and no fault can come while it has none.
    fn replace(&mut self, name: &str, from: &str) {
        self.decide("⊤", &format!("hang_up({name})"), "done");
        let link = self.name("l");
        self.decide("⊤", &format!("{from}()"), &format!("up {{{link}}}"));
        self.say("⊤", &format!("{name} ← {link}"));
    }

    /// Up to `count` steps on every history of `guard`.
    fn steps(&mut self, guard: &str, held: &mut Vec<Held>, count: usize) {
        let mut done = 0;
        for _ in 0..count * 6 {
            if done == count {
                break;
            }
            done += usize::from(self.step(guard, held));
        }
    }

    /// A block of its own on the histories of `guard`: it leaves what is
    /// around it as it is, and ends what it has made.
    fn block(&mut self, guard: &str, held: &[Held], more: Vec<Held>, count: usize) {
        let mut inner = self.lent_to_block(held);
        inner.extend(more);
        self.steps(guard, &mut inner, count);
        self.finish(guard, &inner);
    }

    fn lent_to_block(&self, held: &[Held]) -> Vec<Held> {
        let held = held.iter().cloned();
        held.map(|one| Held { free: false, ..one }).collect()
    }

    /// Ends what the block can move.
    fn finish(&mut self, guard: &str, held: &[Held]) {
        for one in held.iter().filter(|one| one.free) {
            self.end(guard, one);
        }
    }

    /// The command of a body that is nested in this one.
    fn nested(&mut self, guard: &str, opens: &str, ends: &str, body: impl FnOnce(&mut Self)) {
        self.say(guard, &format!("{opens} {{"));
        self.depth += 1;
        body(self);
        self.depth -= 1;
        self.line(&format!("}}{ends}"));
    }

    fn end(&mut self, guard: &str, one: &Held) {
        let Held { name, what, .. } = one;
        match what {
            What::Link => {
                self.decide(guard, &format!("hang_up({name})"), "done");
            }
            What::Boxed => {
                let link = self.name("l");
                let ways = format!("full {{{link}}} │ free");
                let site = self.decide(guard, &format!("slot({name})"), &ways);
                let there = and(guard, &format!("{site}.full"));
                self.decide(&there, &format!("hang_up({link})"), "done");
            }
            What::Pair => {
                let (a, b) = (self.name("a"), self.name("b"));
                self.say(guard, &format!("pair {{{a}, {b}}} := {name}"));
                self.decide(guard, &format!("hang_up({a})"), "done");
                self.decide(guard, &format!("hang_up({b})"), "done");
            }
            What::Shelf => {
                self.decide(guard, &format!("scrap({name})"), "done");
            }
            What::Drawer => {
                self.decide(guard, &format!("scrap_map({name})"), "done");
            }
            What::Cell => {
                self.decide(guard, &format!("hang_up(contents({name}))"), "done");
            }
            What::Lens => {}
        }
    }

    /// Exits on every history of `guard`, with all that the body owns ended.
    fn leave(&mut self, guard: &str, held: &[Held]) {
        let mut owned: Vec<&Held> = held.iter().filter(|one| one.owned).collect();
        let mut given = None;
        let gives = match self.signature.shape {
            Shape::Make | Shape::Pack => true,
            Shape::Pass => self.rng.chance(2, 3),
            _ => false,
        };
        if gives {
            let links = owned.iter().enumerate();
            let links = links.filter(|(_, one)| one.what == What::Link);
            let links: Vec<usize> = links.map(|(at, _)| at).collect();
            given = Some(match links.is_empty() {
                true => self.dial(guard),
                false => owned.swap_remove(*self.rng.pick(&links)).name.clone(),
            });
        }
        for one in owned {
            self.end(guard, one);
        }
        let ends = match (self.signature.shape, given) {
            (Shape::Choose, None) if self.rng.chance(1, 2) => "■ one {&~both.a}".to_string(),
            (Shape::Choose, None) => "■ one {&~both.b}".to_string(),
            (Shape::Ahead, None) => "■ one {&~shelf[0]}".to_string(),
            (Shape::Make, Some(link)) => format!("■ made {{{link}}}"),
            (Shape::Pack, Some(link)) => format!("■ packed {{[{link}]}}"),
            (_, Some(link)) => format!("■ back {{{link}}}"),
            (Shape::Pass, None) => "■ gone".to_string(),
            (Shape::Lend, None) if self.rng.chance(1, 3) => "■ no".to_string(),
            (Shape::Keep, None) => "■ kept".to_string(),
            (Shape::Guard, None) => "terminate".to_string(),
            (_, None) => "■ ok".to_string(),
        };
        self.say(guard, &ends);
    }

    /// Ends the histories of `guard` before the body does.
    fn stop(&mut self, guard: &str, held: &[Held]) {
        let is_fault = self.sealed != Sealed::Open || self.rng.chance(1, 3);
        match is_fault {
            true => self.say(guard, "fault \"x\""),
            false => self.leave(guard, held),
        }
    }

    fn dial(&mut self, guard: &str) -> String {
        let link = self.name("l");
        self.decide(guard, "dial()", &format!("up {{{link}}}"));
        link
    }

    /// The link `name` is the block's now, most often by another name under
    /// which it can be led.
    fn adopt(&mut self, guard: &str, name: String) -> Held {
        let leads = self.rng.chance(3, 4);
        let name = match leads {
            true => {
                let to = self.name("l");
                self.say(guard, &format!("~{to} : link := {name}"));
                to
            }
            false => name,
        };
        Held {
            name,
            what: What::Link,
            leads,
            owned: true,
            free: true,
        }
    }

    /// A link by one name where the histories of `with` have it by the name
    /// `link` and the others of `guard`, those of `without`, have none.
    fn either(&mut self, guard: &str, with: &str, link: &str, without: &str) -> Held {
        let to = self.name("l");
        self.say(&and(guard, with), &format!("~{to} : link := {link}"));
        let other = self.dial(&and(guard, without));
        self.say(&and(guard, without), &format!("~{to} : link := {other}"));
        Held {
            name: to,
            what: What::Link,
            leads: true,
            owned: true,
            free: true,
        }
    }

    /// The position of one of `held` that `is` says yes to.
    fn find(&mut self, held: &[Held], is: impl Fn(&Held) -> bool) -> Option<usize> {
        let found: Vec<usize> = (0..held.len()).filter(|at| is(&held[*at])).collect();
        (!found.is_empty()).then(|| *self.rng.pick(&found))
    }

    /// A link that the block can move, taken out of `held`.
    fn take(&mut self, held: &mut Vec<Held>, what: What) -> Option<String> {
        let at = self.find(held, |one| one.free && one.what == what)?;
        Some(held.remove(at).name)
    }

    /// The place of a link that can be led, or else be looked at. A name with
    /// a borrow of a link goes as the place that it refers to.
    fn place(&mut self, held: &[Held], leads: bool) -> Option<String> {
        let whats = [What::Link, What::Pair, What::Lens];
        let is = |one: &Held| whats.contains(&one.what) && (one.leads || !leads);
        let at = self.find(held, is)?;
        let name = &held[at].name;
        Some(match held[at].what {
            What::Pair if self.rng.chance(1, 2) => format!("{name}.a"),
            What::Pair => format!("{name}.b"),
            What::Lens => format!("{name}.at"),
            _ => name.clone(),
        })
    }

    /// An operation that is lent a link as `lent`, an exclusive borrow of it.
    /// It may wait where the borrow is not one of the contents of a cell.
    fn lead(&mut self, guard: &str, lent: &str, waits: bool) {
        let mut ways = vec![
            ("read".to_string(), "done │ closed"),
            ("bump".to_string(), "done"),
        ];
        if waits && self.tasks {
            ways.push((self.word("pull"), "got"));
            ways.push((self.word("ask"), "got │ cancelled"));
        }
        for one in self.known {
            if one.shape == Shape::Lend && (waits || !one.is_async) {
                let word = match one.is_async {
                    true => self.word(&one.name),
                    false => one.name.clone(),
                };
                let counts = if one.counts { "#" } else { "" };
                ways.push((format!("{word}{counts}"), "ok │ no"));
            }
        }
        let (word, ways) = self.rng.pick(&ways).clone();
        let call = match word.strip_suffix('#') {
            Some(word) => format!("{word}({lent}, {})", self.rng.index(3)),
            None => format!("{word}({lent})"),
        };
        self.decide(guard, &call, ways);
    }

    fn look(&mut self, guard: &str, lent: &str, waits: bool) {
        let looks = |one: &&Signature| one.shape == Shape::Look && (waits || !one.is_async);
        let known: Vec<Signature> = self.known.iter().filter(looks).cloned().collect();
        if known.is_empty() || self.rng.chance(1, 2) {
            self.decide(guard, &format!("probe({lent})"), "done");
            return;
        }
        let one = self.rng.pick(&known).clone();
        self.invoke(guard, &one, lent, "ok");
    }

    /// The operation `name`, which is async, as this body can name it.
    fn word(&self, name: &str) -> String {
        let how = if self.signature.is_async {
            "await"
        } else {
            "run"
        };
        format!("{how} {name}")
    }

    fn invoke(&mut self, guard: &str, one: &Signature, with: &str, ways: &str) -> String {
        let word = match one.is_async {
            true => self.word(&one.name),
            false => one.name.clone(),
        };
        self.decide(guard, &format!("{word}({with})"), ways)
    }

    /// One step. False where it needs what is not there.
    fn step(&mut self, guard: &str, held: &mut Vec<Held>) -> bool {
        let done = match self.rng.index(if self.is_plain { 27 } else { 42 }) {
            0 | 1 => self.new_link(guard, held),
            2..=5 => self.lead_one(guard, held),
            6 | 7 => self.look_at_one(guard, held),
            8 => self.splice(guard, held),
            9 => self.send(guard, held),
            10 => self.post(guard, held),
            11 => self.pair(guard, held),
            12 => self.borrow(guard, held),
            13 | 14 => self.shelf(guard, held),
            15 => self.drawer(guard, held),
            16 => self.cell(guard, held),
            17 => self.boxed(guard, held),
            18 | 19 => self.call(guard, held),
            20 => self.branch(guard, held),
            21 => self.rounds(guard, held),
            22 => match self.rng.chance(1, 2) {
                true => self.carry(guard, held),
                false => self.follow(guard, held),
            },
            23 => self.boundary(guard, held),
            24 | 25 => self.tasks(guard, held),
            26 => self.first(guard, held),
            27 => self.jolt(guard),
            28 | 29 => self.box_of_two(guard, held),
            30 => self.lens(guard, held),
            31 => self.crate_of(guard, held),
            32 => self.sort(guard, held),
            33 | 34 => self.ahead(guard, held),
            35 => self.window(guard, held),
            36 => self.follow_two(guard, held),
            37 => self.other_name(guard, held),
            38..=40 => self.call(guard, held),
            _ => self.first_lends(guard, held),
        };
        done.is_some()
    }

    fn new_link(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if held.iter().filter(|one| one.free).count() > 3 {
            let link = self.take(held, What::Link)?;
            self.decide(guard, &format!("hang_up({link})"), "done");
            return Some(());
        }
        let link = self.dial(guard);
        let link = self.adopt(guard, link);
        held.push(link);
        Some(())
    }

    fn lead_one(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let place = self.place(held, true)?;
        self.lead(guard, &format!("&~{place}"), true);
        Some(())
    }

    fn look_at_one(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let place = self.place(held, false)?;
        self.look(guard, &format!("&{place}"), true);
        Some(())
    }

    /// Two links in one operation.
    fn splice(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let one = self.place(held, true)?;
        let other = self.place(held, true)?;
        if one == other {
            return None;
        }
        self.decide(guard, &format!("splice(&~{one}, &~{other})"), "done");
        Some(())
    }

    /// The host closes a link or gives one back, at once or as an outcome that
    /// is decided later.
    fn send(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let link = self.take(held, What::Link)?;
        let back = self.name("l");
        let ways = format!("sent {{{back}}} │ lost");
        let site = match self.rng.chance(1, 3) {
            true => {
                let outcome = self.name("o");
                self.say(guard, &format!("{outcome} := capture send({link})"));
                self.lead_one(guard, held);
                self.decide(guard, &format!("outcome({outcome})"), &ways)
            }
            false => self.decide(guard, &format!("send({link})"), &ways),
        };
        let (sent, lost) = (format!("{site}.sent"), format!("{site}.lost"));
        if self.rng.chance(1, 2) {
            self.stop(&and(guard, &lost), held);
            let link = self.adopt(guard, back);
            held.push(link);
        } else {
            let link = self.either(guard, &sent, &back, &lost);
            held.push(link);
        }
        Some(())
    }

    /// A link as a part of what the host is given, or of a variant.
    fn post(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let link = self.take(held, What::Link)?;
        let back = self.name("l");
        if self.rng.chance(1, 2) {
            let call = format!("post(parcel {{1, {link}}})");
            self.decide(guard, &call, &format!("back {{{back}}}"));
            let link = self.adopt(guard, back);
            held.push(link);
        } else {
            let slot = self.name("s");
            let full = format!("{slot} : slot := slot.full {{{link}}}");
            self.say(guard, &full);
            let ways = format!("full {{{back}}} │ free");
            let site = self.decide(guard, &format!("slot({slot})"), &ways);
            let (full, free) = (format!("{site}.full"), format!("{site}.free"));
            let link = self.either(guard, &full, &back, &free);
            held.push(link);
        }
        Some(())
    }

    fn pair(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if let Some(pair) = self.take(held, What::Pair) {
            let (a, b) = (self.name("l"), self.name("l"));
            self.say(guard, &format!("pair {{{a}, {b}}} := {pair}"));
            for link in [a, b] {
                let link = self.adopt(guard, link);
                held.push(link);
            }
            return Some(());
        }
        let links = held.iter().filter(|one| one.free && one.what == What::Link);
        if links.count() < 2 {
            return None;
        }
        let (a, b) = (self.take(held, What::Link)?, self.take(held, What::Link)?);
        let pair = self.name("p");
        self.say(guard, &format!("~{pair} : pair := pair {{{a}, {b}}}"));
        held.push(Held {
            name: pair,
            what: What::Pair,
            leads: true,
            owned: true,
            free: true,
        });
        Some(())
    }

    /// A borrow by a name of its own, which may refer to one of two links.
    fn borrow(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let name = self.name("r");
        let pair = self.find(held, |one| one.what == What::Pair && one.leads);
        match pair {
            Some(at) if self.rng.chance(2, 3) => {
                let chooses = |one: &&Signature| one.shape == Shape::Choose;
                let mut ways = vec!["pick".to_string()];
                ways.extend(
                    self.known
                        .iter()
                        .filter(chooses)
                        .map(|one| one.name.clone()),
                );
                let call = format!("{}(&~{})", self.rng.pick(&ways), held[at].name);
                self.decide(guard, &call, &format!("one {{{name}}}"));
            }
            _ => {
                let one = self.place(held, true)?;
                let other = self.place(held, true)?;
                let which = self.one_of(guard, &one, &other);
                self.say(guard, &format!("{name} : &~link := &~{which}"));
            }
        }
        for _ in 0..1 + self.rng.index(2) {
            match self.rng.chance(1, 3) {
                true => self.look(guard, &format!("&{name}"), true),
                false => self.lead(guard, &format!("&~{name}"), true),
            }
        }
        Some(())
    }

    /// A name for a borrow of one of two places, by a toss.
    fn one_of(&mut self, guard: &str, one: &str, other: &str) -> String {
        let name = self.name("r");
        let (heads, tails) = self.toss(guard);
        self.say(&heads, &format!("{name} : &~link := &~{one}"));
        self.say(&tails, &format!("{name} : &~link := &~{other}"));
        name
    }

    /// An operation that has no link, and may fault beside those that are
    /// there.
    fn jolt(&mut self, guard: &str) -> Option<()> {
        match self.tasks && self.rng.chance(1, 2) {
            true => {
                let call = format!("{}()", self.word("tick"));
                self.decide(guard, &call, "ok");
            }
            false => {
                self.decide(guard, "jolt()", "done");
            }
        }
        Some(())
    }

    /// Two links in a box, which may lie in a variant. They are led there, and
    /// the host ends them.
    fn box_of_two(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let a = self.take(held, What::Link)?;
        let b = match self.take(held, What::Link) {
            Some(link) => link,
            None => self.dial(guard),
        };
        let boxed = self.name("b");
        self.say(
            guard,
            &format!("~{boxed} : box⟨pair⟩ := box(pair {{{a}, {b}}})"),
        );
        let part = *self.rng.pick(&["a", "b"]);
        self.lead(guard, &format!("&~{boxed}.{part}"), true);
        if self.rng.chance(1, 2) {
            self.look(guard, &format!("&{boxed}.{part}"), true);
            self.decide(guard, &format!("scrap_box({boxed})"), "done");
            return Some(());
        }
        let nest = self.name("s");
        self.say(guard, &format!("~{nest} : nest := nest.more {{{boxed}}}"));
        let lent = self.name("r");
        let ways = format!("more {{{lent}}} │ none");
        let site = self.decide(guard, &format!("nest(&~{nest})"), &ways);
        let there = and(guard, &format!("{site}.more"));
        self.lead(&there, &format!("&~{lent}.{part}"), true);
        let all = self.name("b");
        let ways = format!("more {{{all}}} │ none");
        let site = self.decide(guard, &format!("nest({nest})"), &ways);
        let there = and(guard, &format!("{site}.more"));
        self.look(&there, &format!("&{all}.{part}"), true);
        self.decide(&there, &format!("scrap_box({all})"), "done");
        Some(())
    }

    /// A view with a borrow of a link, which is used, taken apart or passed
    /// on.
    fn lens(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let place = self.place(held, true)?;
        let known = self.known.iter();
        let known = known.filter(|one| one.shape == Shape::Lens).cloned();
        let known: Vec<Signature> = known.collect();
        if !known.is_empty() && self.rng.chance(2, 3) {
            let one = self.rng.pick(&known).clone();
            self.invoke(guard, &one, &format!("lens {{1, &~{place}}}"), "ok");
            return Some(());
        }
        let lens = self.name("lens");
        self.say(guard, &format!("{lens} : lens := lens {{1, &~{place}}}"));
        if self.rng.chance(1, 2) {
            self.lead(guard, &format!("&~{lens}.at"), true);
            return Some(());
        }
        let (n, at) = (self.name("n"), self.name("r"));
        self.say(guard, &format!("lens {{{n}, {at}}} := {lens}"));
        self.lead(guard, &format!("&~{at}"), true);
        Some(())
    }

    /// The vector `name` is the block's now.
    fn keep_shelf(&mut self, guard: &str, held: &mut Vec<Held>, name: &str) {
        let shelf = self.name("v");
        self.say(guard, &format!("~{shelf} : [link] := {name}"));
        held.push(Held {
            name: shelf,
            what: What::Shelf,
            leads: true,
            owned: true,
            free: true,
        });
    }

    /// A vector as a part of a struct.
    fn crate_of(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let link = self.take(held, What::Link)?;
        let (whole, n, all) = (self.name("c"), self.name("n"), self.name("v"));
        self.say(guard, &format!("{whole} : crate := crate {{1, [{link}]}}"));
        self.say(guard, &format!("crate {{{n}, {all}}} := {whole}"));
        self.keep_shelf(guard, held, &all);
        Some(())
    }

    /// The host is given a vector and gives one back.
    fn sort(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let given = match self.take(held, What::Shelf) {
            Some(shelf) => shelf,
            None => format!("[{}]", self.take(held, What::Link)?),
        };
        let all = self.name("v");
        let ways = format!("sorted {{{all}}}");
        self.decide(guard, &format!("sort({given})"), &ways);
        self.keep_shelf(guard, held, &all);
        Some(())
    }

    /// The first link of a vector, which an operation lends.
    fn ahead(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let is_shelf = |one: &Held| one.what == What::Shelf && one.leads;
        let at = match self.find(held, is_shelf) {
            Some(at) => at,
            None => {
                self.shelf(guard, held)?;
                self.find(held, is_shelf)?
            }
        };
        let shelf = held[at].name.clone();
        let site = self.name("t");
        self.say(guard, &format!("{site} : ? len({shelf}) > 0"));
        let there = and(guard, &format!("{site}.true"));
        let link = self.name("r");
        let ways = format!("one {{{link}}}");
        if self.rng.chance(1, 4) {
            let range = *self.rng.pick(&["[0..1]", ""]);
            self.decide(&there, &format!("face(&{shelf}{range})"), &ways);
            self.look(&there, &link, true);
            return Some(());
        }
        let known = self.known.iter();
        let known = known.filter(|one| one.shape == Shape::Ahead);
        let mut names: Vec<String> = known.map(|one| one.name.clone()).collect();
        names.push("front".to_string());
        let name = self.rng.pick(&names).clone();
        self.decide(&there, &format!("{name}(&~{shelf})"), &ways);
        self.lead(&there, &format!("&~{link}"), true);
        if self.rng.chance(1, 2) {
            self.look(&there, &format!("&{link}"), true);
        }
        Some(())
    }

    /// A borrow of a link in a vector by a second name.
    fn window(&mut self, guard: &str, held: &mut [Held]) -> Option<()> {
        let at = self.find(held, |one| one.what == What::Shelf && one.leads)?;
        let shelf = held[at].name.clone();
        let (site, one, other) = (self.name("t"), self.name("r"), self.name("r"));
        self.say(guard, &format!("{site} : ? len({shelf}) > 0"));
        let there = and(guard, &format!("{site}.true"));
        self.say(&there, &format!("{one} : &~link := &~{shelf}[0]"));
        if self.rng.chance(1, 2) {
            self.lead(&there, &format!("&~{one}"), true);
        }
        self.say(&there, &format!("{other} : &~link := &~{one}"));
        self.lead(&there, &format!("&~{other}"), true);
        self.look(&there, &format!("&{shelf}[0]"), true);
        Some(())
    }

    /// A loop with two borrows that change places, of which one leaves it.
    fn follow_two(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        if self.is_deep() {
            return None;
        }
        let one = self.place(held, true)?;
        let other = self.place(held, true).filter(|other| *other != one)?;
        let (site, turn, n) = (self.name("x"), self.name("turn"), self.name("n"));
        let (a, b, out) = (self.name("r"), self.name("r"), self.name("r"));
        let count = 1 + self.rng.index(3);
        let opens = format!(
            "{site} : ↻ {turn}({a}: &~link := &~{one}, {b}: &~link := &~{other}, {n}: u8 := {count})"
        );
        self.nested(guard, &opens, &format!(" ▸ out {{{out}}}"), |body| {
            let zero = body.name("z");
            body.say("⊤", &format!("{zero} : ? {n} = 0"));
            body.say(&format!("{zero}.true"), &format!("□ out {{&~{a}}}"));
            body.lead("⊤", &format!("&~{a}"), true);
            body.say("⊤", &format!("↑ {turn}(&~{b}, &~{a}, {n} - 1)"));
        });
        self.lead(guard, &format!("&~{out}"), true);
        Some(())
    }

    /// A shared borrow that the body was given, by another name.
    fn other_name(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let is = |one: &Held| one.what == What::Link && !one.owned && !one.leads;
        let given = is(&held.first()?.clone()) && self.signature.shape == Shape::Look;
        if !given {
            return None;
        }
        let name = self.name("r");
        self.say(guard, &format!("{name} : &link := {}", held[0].name));
        self.look(guard, &name, true);
        Some(())
    }

    /// Several operations at once, of which one may lend one of two links.
    fn first_lends(&mut self, guard: &str, held: &mut [Held]) -> Option<()> {
        if !self.signature.is_async {
            return None;
        }
        let pair = self.find(held, |one| one.what == What::Pair && one.leads)?;
        let pair = held[pair].name.clone();
        let mut rest = held.to_vec();
        rest.retain(|one| one.name != pair);
        let other = self.place(&rest, true)?;
        let (a, b, form) = (self.name("d"), self.name("d"), self.name("d"));
        let link = self.name("r");
        let operands =
            format!("{{ {a} : choose(&~{pair}) ▸ one {{{link}}} {b} : ask(&~{other}) ▸ got }}");
        let command = format!("{form} : Δ await first {operands} ▸ cancelled");
        self.say(guard, &command);
        let there = and(guard, &format!("{a}.one"));
        self.lead(&there, &format!("&~{link}"), true);
        self.look(&there, &format!("&{pair}.a"), true);
        Some(())
    }

    fn shelf(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let Some(at) = self.find(held, |one| one.what == What::Shelf && one.leads) else {
            let link = self.take(held, What::Link);
            let shelf = self.name("v");
            let first = link.unwrap_or_default();
            self.say(guard, &format!("~{shelf} : [link] := [{first}]"));
            held.push(Held {
                name: shelf,
                what: What::Shelf,
                leads: true,
                owned: true,
                free: true,
            });
            return Some(());
        };
        let shelf = held[at].name.clone();
        match self.rng.index(4) {
            0 => {
                let link = self.take(held, What::Link)?;
                self.decide(guard, &format!("push(&~{shelf}, {link})"), "done");
            }
            1 => {
                let link = self.name("l");
                let ways = format!("item {{{link}}} │ empty");
                let site = self.decide(guard, &format!("pop(&~{shelf})"), &ways);
                if self.rng.chance(1, 2) {
                    let (item, empty) = (format!("{site}.item"), format!("{site}.empty"));
                    let link = self.either(guard, &item, &link, &empty);
                    held.push(link);
                } else {
                    let there = and(guard, &format!("{site}.item"));
                    let link = self.adopt(&there, link);
                    self.block(&there, held, vec![link], 1);
                }
            }
            _ => {
                let site = self.name("t");
                self.say(guard, &format!("{site} : ? len({shelf}) > 0"));
                let there = and(guard, &format!("{site}.true"));
                match self.rng.chance(1, 3) {
                    true => self.look(&there, &format!("&{shelf}[0]"), true),
                    false => self.lead(&there, &format!("&~{shelf}[0]"), true),
                }
            }
        }
        Some(())
    }

    fn drawer(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let Some(at) = self.find(held, |one| one.what == What::Drawer && one.leads) else {
            let drawer = self.name("m");
            self.say(guard, &format!("~{drawer} : u8 ⇀ link := ∅"));
            held.push(Held {
                name: drawer.clone(),
                what: What::Drawer,
                leads: true,
                owned: true,
                free: true,
            });
            let link = self.take(held, What::Link);
            if let Some(link) = link {
                self.insert(guard, &drawer, &link);
            }
            return Some(());
        };
        let drawer = held[at].name.clone();
        if self.rng.chance(1, 3) {
            let link = self.take(held, What::Link)?;
            self.insert(guard, &drawer, &link);
            return Some(());
        }
        let (key, link) = (self.name("k"), self.name("l"));
        let which = self.rng.index(2);
        self.say(guard, &format!("{key} : u8 := {which}"));
        if self.rng.chance(1, 2) {
            let ways = format!("found {{{link}}} │ missing");
            let site = self.decide(guard, &format!("get(&{drawer}, &{key})"), &ways);
            let there = and(guard, &format!("{site}.found"));
            self.look(&there, &link, true);
        } else {
            let ways = format!("removed {{{link}}} │ missing");
            let site = self.decide(guard, &format!("remove(&~{drawer}, &{key})"), &ways);
            let there = and(guard, &format!("{site}.removed"));
            let link = self.adopt(&there, link);
            self.block(&there, held, vec![link], 1);
        }
        Some(())
    }

    fn insert(&mut self, guard: &str, drawer: &str, link: &str) {
        let old = self.name("l");
        let key = self.rng.index(2);
        let call = format!("insert(&~{drawer}, {key}, {link})");
        let site = self.decide(guard, &call, &format!("inserted │ replaced {{{old}}}"));
        let there = and(guard, &format!("{site}.replaced"));
        self.decide(&there, &format!("hang_up({old})"), "done");
    }

    fn cell(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if let Some(at) = self.find(held, |one| one.what == What::Cell)
            && self.rng.chance(2, 3)
        {
            let lent = format!("&~open({})", held[at].name);
            self.lead(guard, &lent, false);
            return Some(());
        }
        if let Some(cell) = self.take(held, What::Cell) {
            let link = self.name("l");
            self.say(guard, &format!("~{link} : link := contents({cell})"));
            held.push(Held {
                name: link,
                what: What::Link,
                leads: true,
                owned: true,
                free: true,
            });
            return Some(());
        }
        let link = self.take(held, What::Link)?;
        let cell = self.name("e");
        self.say(guard, &format!("{cell} : cell⟨link⟩ := cell({link})"));
        held.push(Held {
            name: cell,
            what: What::Cell,
            leads: false,
            owned: true,
            free: true,
        });
        Some(())
    }

    fn boxed(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        let link = self.name("l");
        let ways = format!("full {{{link}}} │ free");
        if let Some(at) = self.find(held, |one| one.what == What::Boxed)
            && self.rng.chance(2, 3)
        {
            let leads = self.rng.chance(2, 3);
            let lent = if leads { "&~" } else { "&" };
            let call = format!("slot({lent}{})", held[at].name);
            let site = self.decide(guard, &call, &ways);
            let there = and(guard, &format!("{site}.full"));
            match leads {
                true => self.lead(&there, &format!("&~{link}"), true),
                false => self.look(&there, &link, true),
            }
            return Some(());
        }
        if let Some(boxed) = self.take(held, What::Boxed) {
            let site = self.decide(guard, &format!("slot({boxed})"), &ways);
            let (full, free) = (format!("{site}.full"), format!("{site}.free"));
            let link = self.either(guard, &full, &link, &free);
            held.push(link);
            return Some(());
        }
        let link = self.take(held, What::Link)?;
        let boxed = self.name("b");
        let command = format!("~{boxed} : box⟨slot⟩ := box(slot.full {{{link}}})");
        self.say(guard, &command);
        held.push(Held {
            name: boxed,
            what: What::Boxed,
            leads: true,
            owned: true,
            free: true,
        });
        Some(())
    }

    /// Calls a control of the program, or supervises a named boundary.
    fn call(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if self.known.is_empty() {
            return None;
        }
        let one = self.rng.pick(self.known).clone();
        match one.shape {
            Shape::Entry => return None,
            Shape::Lend => return self.lead_one(guard, held),
            Shape::Look => {
                let place = self.place(held, false)?;
                self.invoke(guard, &one, &format!("&{place}"), "ok");
            }
            Shape::Pass => {
                let link = self.take(held, What::Link)?;
                let back = self.name("l");
                let ways = format!("back {{{back}}} │ gone");
                let site = self.invoke(guard, &one, &link, &ways);
                let (gives, gone) = (format!("{site}.back"), format!("{site}.gone"));
                let link = self.either(guard, &gives, &back, &gone);
                held.push(link);
            }
            Shape::Keep => {
                let at = self.find(held, |one| one.what == What::Shelf && one.leads)?;
                let shelf = held[at].name.clone();
                let link = self.take(held, What::Link)?;
                self.invoke(guard, &one, &format!("{link}, &~{shelf}"), "kept");
            }
            Shape::Choose => return self.borrow(guard, held),
            Shape::Lens => return self.lens(guard, held),
            Shape::Ahead => return self.ahead(guard, held),
            Shape::Pack => {
                let all = self.name("v");
                self.invoke(guard, &one, "", &format!("packed {{{all}}}"));
                self.keep_shelf(guard, held, &all);
            }
            Shape::Both | Shape::Shelf | Shape::Drawer => {
                let what = match one.shape {
                    Shape::Both => What::Pair,
                    Shape::Drawer => What::Drawer,
                    _ => What::Shelf,
                };
                let at = self.find(held, |one| one.what == what && one.leads)?;
                let lent = format!("&~{}", held[at].name);
                self.invoke(guard, &one, &lent, "ok");
            }
            Shape::Make => {
                let link = self.name("l");
                self.invoke(guard, &one, "", &format!("made {{{link}}}"));
                let link = self.adopt(guard, link);
                held.push(link);
            }
            Shape::Guard => {
                if one.is_async && !self.signature.is_async {
                    return None;
                }
                let kept = self.dial(guard);
                let more = match self.take(held, What::Link) {
                    Some(link) => link,
                    None => self.dial(guard),
                };
                let with = match self.rng.chance(1, 2) {
                    true => format!("{kept}, {more}"),
                    false => format!("{more}, {kept}"),
                };
                self.say(guard, &format!("supervise {}({with})", one.name));
            }
        }
        Some(())
    }

    /// Steps on some of the histories, after which a few of those end.
    fn branch(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let (heads, _) = self.toss(guard);
        if self.rng.chance(1, 3) {
            self.stop(&heads, held);
            return Some(());
        }
        let count = 1 + self.rng.index(2);
        self.block(&heads, held, Vec::new(), count);
        Some(())
    }

    fn is_deep(&self) -> bool {
        self.depth > 3
    }

    /// A loop that goes round a few times.
    fn rounds(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        if self.is_deep() {
            return None;
        }
        let (site, turn, n) = (self.name("x"), self.name("turn"), self.name("n"));
        let count = 1 + self.rng.index(3);
        let opens = format!("{site} : ↻ {turn}({n}: u8 := {count})");
        self.nested(guard, &opens, " ▸ over", |body| {
            let zero = body.name("z");
            body.say("⊤", &format!("{zero} : ? {n} = 0"));
            body.say(&format!("{zero}.true"), "□ over");
            let steps = 1 + body.rng.index(3);
            body.block("⊤", held, Vec::new(), steps);
            body.say("⊤", &format!("↑ {turn}({n} - 1)"));
        });
        Some(())
    }

    /// A loop that has a link as its parameter.
    fn carry(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if self.is_deep() {
            return None;
        }
        let link = self.take(held, What::Link)?;
        let (site, turn, n) = (self.name("x"), self.name("turn"), self.name("n"));
        let (of, out) = (self.name("l"), self.name("l"));
        let count = 1 + self.rng.index(3);
        let opens = format!("{site} : ↻ {turn}({of}: link := {link}, {n}: u8 := {count})");
        let around = self.lent_to_block(held);
        self.nested(guard, &opens, &format!(" ▸ out {{{out}}}"), |body| {
            let zero = body.name("z");
            body.say("⊤", &format!("{zero} : ? {n} = 0"));
            body.say(&format!("{zero}.true"), &format!("□ out {{{of}}}"));
            let mut inner = around;
            let link = Held {
                free: true,
                ..body.adopt("⊤", of)
            };
            inner.push(link);
            let steps = 1 + body.rng.index(3);
            body.steps("⊤", &mut inner, steps);
            let next = match body.take(&mut inner, What::Link) {
                Some(link) => link,
                None => body.dial("⊤"),
            };
            body.finish("⊤", &inner);
            body.say("⊤", &format!("↑ {turn}({next}, {n} - 1)"));
        });
        let link = self.adopt(guard, out);
        held.push(link);
        Some(())
    }

    /// A loop that has a borrow as its parameter, of this link or of that.
    fn follow(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        let one = self.place(held, true)?;
        let other = self.place(held, true)?;
        let (site, turn, n) = (self.name("x"), self.name("turn"), self.name("n"));
        let (from, of) = (self.name("r"), self.name("r"));
        let (heads, tails) = self.toss(guard);
        self.say(&heads, &format!("{from} : &~link := &~{one}"));
        self.say(&tails, &format!("{from} : &~link := &~{other}"));
        let count = 1 + self.rng.index(3);
        let opens = format!("{site} : ↻ {turn}({of}: &~link := &~{from}, {n}: u8 := {count})");
        self.nested(guard, &opens, " ▸ over", |body| {
            let zero = body.name("z");
            body.say("⊤", &format!("{zero} : ? {n} = 0"));
            body.say(&format!("{zero}.true"), "□ over");
            body.lead("⊤", &format!("&~{of}"), true);
            body.say("⊤", &format!("↑ {turn}(&~{of}, {n} - 1)"));
        });
        Some(())
    }

    /// What a contingency does with a link in its care.
    fn repair(&mut self, link: &str) {
        if self.rng.chance(2, 3) {
            self.decide("⊤", &format!("probe(&{link})"), "done");
        }
        self.decide("⊤", &format!("hang_up({link})"), "done");
        if self.rng.chance(1, 3) {
            let link = self.name("l");
            self.decide("⊤", "redial()", &format!("up {{{link}}}"));
            self.decide("⊤", &format!("probe(&{link})"), "done");
            self.decide("⊤", &format!("hang_up({link})"), "done");
        }
    }

    /// Work that is done again after a fault, or whose fault goes on. In half
    /// of them the boundary has a link in its care, and the work faults.
    fn boundary(&mut self, guard: &str, held: &[Held]) -> Option<()> {
        if self.is_deep() || self.sealed == Sealed::Set {
            return None;
        }
        let (site, turn) = (self.name("x"), self.name("turn"));
        let opens = format!("{site} : ↻ {turn}()");
        self.nested(guard, &opens, " ▸ over", |body| {
            // What a fault has left is looked at when the work begins again.
            if body.rng.chance(1, 2) {
                body.look_at_one("⊤", held);
            }
            let (heads, _) = body.toss("⊤");
            body.say(&heads, "□ over");
            let steps = body.rng.index(3);
            body.block("⊤", held, Vec::new(), steps);
            let care = body.rng.chance(1, 2).then(|| {
                let link = body.dial("⊤");
                let link = body.adopt("⊤", link);
                if link.leads {
                    body.lead("⊤", &format!("&~{}", link.name), true);
                }
                link.name
            });
            let work = body.name("w");
            let sealed = body.sealed;
            if care.is_some() {
                body.sealed = Sealed::Care;
            }
            body.nested("⊤", &format!("{work} : boundary"), "", |body| {
                let steps = 1 + body.rng.index(3);
                if body.rng.chance(1, 3) {
                    body.tasks("⊤", &mut body.lent_to_block(held));
                }
                body.block("⊤", held, Vec::new(), steps);
                if care.is_some() {
                    body.say("⊤", "fault \"x\"");
                }
            });
            body.sealed = sealed;
            // The contingency goes on where the work ends.
            let names = care.iter().map(String::as_str).collect::<Vec<_>>();
            let cares = match names.is_empty() {
                true => String::new(),
                false => format!(" [{}]", names.join(", ")),
            };
            let message = body.name("m");
            let ended = body.text.trim_end().len();
            body.text.truncate(ended);
            let opens = format!(" contingency{cares} ({message} : string) {{\n");
            body.text.push_str(&opens);
            body.depth += 1;
            if let Some(link) = &care {
                body.repair(link);
            }
            match body.rng.chance(2, 3) {
                true => body.say("⊤", &format!("recover ↑ {turn}")),
                false => body.say("⊤", "escalate"),
            }
            body.depth -= 1;
            body.line("}");
            match care.is_some() {
                true => body.say("⊤", "⊥"),
                false => body.say("⊤", "□ over"),
            }
        });
        Some(())
    }

    /// A set of tasks, each with a link of its own or with one to look at.
    fn tasks(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if !self.signature.is_async || self.is_deep() || self.sealed == Sealed::Set {
            return None;
        }
        let is_member = |one: &&Signature| {
            use Shape::{Both, Lend, Look, Make, Pass, Shelf};
            one.is_async && matches!(one.shape, Lend | Look | Pass | Both | Shelf | Make)
        };
        let members: Vec<Signature> = self.known.iter().filter(is_member).cloned().collect();
        if members.is_empty() {
            return None;
        }
        let one = self.rng.pick(&members).clone();
        // What each member is given. A name that is lent is the set's until
        // the set is drained.
        let mut rest = self.lent_to_block(held);
        let mut given = Vec::new();
        let count = 1 + self.rng.index(3);
        for _ in 0..count {
            match one.shape {
                Shape::Lend => {
                    let Some(place) = self.place(&rest, true) else {
                        break;
                    };
                    let mut lent = place.clone();
                    let other = self.place(&rest, true).filter(|other| *other != place);
                    let of = |place: &str| place.split('.').next().expect("a name").to_string();
                    let mut names = vec![of(&place)];
                    if let Some(other) = other
                        && self.rng.chance(1, 3)
                    {
                        lent = self.one_of(guard, &place, &other);
                        names.push(of(&other));
                    }
                    rest.retain(|one| !names.contains(&one.name));
                    let counts = if one.counts { ", 1" } else { "" };
                    given.push(format!("&~{lent}{counts}"));
                }
                Shape::Look => {
                    let Some(place) = self.place(&rest, false) else {
                        break;
                    };
                    let of = place.split('.').next().expect("a name").to_string();
                    for one in rest.iter_mut().filter(|one| one.name == of) {
                        one.leads = false;
                    }
                    given.push(format!("&{place}"));
                }
                Shape::Pass => {
                    let link = match self.take(held, What::Link) {
                        Some(link) => link,
                        None => self.dial(guard),
                    };
                    rest.retain(|one| one.name != link);
                    given.push(link);
                }
                Shape::Both | Shape::Shelf => {
                    let what = match one.shape {
                        Shape::Both => What::Pair,
                        _ => What::Shelf,
                    };
                    let is = |one: &Held| one.what == what && one.leads;
                    let Some(at) = self.find(&rest, is) else {
                        break;
                    };
                    given.push(format!("&~{}", rest.remove(at).name));
                }
                _ => given.push(String::new()),
            }
        }
        if given.is_empty() {
            return None;
        }
        let jobs = self.name("jobs");
        let of = &one.name;
        self.say(guard, &format!("~{jobs} : tasks⟨{of}⟩ := tasks⟨{of}⟩()"));
        for with in given {
            self.say(guard, &format!("spawn {of}({with}) into {jobs}"));
        }
        let sealed = std::mem::replace(&mut self.sealed, Sealed::Set);
        let steps = self.rng.index(3);
        self.block(guard, &rest, Vec::new(), steps);
        if self.rng.chance(1, 4) {
            let (heads, _) = self.toss(guard);
            self.say(&heads, "fault \"x\"");
        }
        if self.rng.chance(1, 5) {
            self.say(guard, &format!("cancel {jobs}"));
        }
        let (site, turn) = (self.name("x"), self.name("turn"));
        let opens = format!("{site} : ↻ {turn}()");
        self.nested(guard, &opens, " ▸ over", |body| {
            let link = body.name("l");
            let gives = match one.shape {
                Shape::Lend => "ok │ no".to_string(),
                Shape::Pass => format!("back {{{link}}} │ gone"),
                Shape::Make => format!("made {{{link}}}"),
                _ => "ok".to_string(),
            };
            let next = format!("await next({jobs})");
            let ways = format!("{gives} │ empty");
            let next = body.decide("⊤", &next, &ways);
            body.say(&format!("{next}.empty"), "□ over");
            let there = match one.shape {
                Shape::Pass => Some(format!("{next}.back")),
                Shape::Make => Some("⊤".to_string()),
                _ => None,
            };
            if let Some(there) = there {
                let link = body.adopt(&there, link);
                let steps = 1 + body.rng.index(2);
                body.block(&there, &rest, vec![link], steps);
            }
            body.say("⊤", &format!("↑ {turn}()"));
        });
        self.sealed = sealed;
        Some(())
    }

    /// Several operations at once, of which one completes.
    fn first(&mut self, guard: &str, held: &mut Vec<Held>) -> Option<()> {
        if !self.signature.is_async {
            return None;
        }
        let one = self.place(held, true)?;
        let (a, b) = (self.name("d"), self.name("d"));
        let of = one.split('.').next().expect("a name").to_string();
        let mut rest = held.clone();
        rest.retain(|one| one.name != of);
        let taken = self.take(&mut rest, What::Link);
        let other = self.place(&rest, true);
        let (second, back) = match (taken, other) {
            (Some(link), _) if self.rng.chance(1, 2) => {
                held.retain(|one| one.name != link);
                let back = self.name("l");
                (format!("pass({link}) ▸ ok {{{back}}}"), Some(back))
            }
            (_, Some(other)) => (format!("ask(&~{other}) ▸ got"), None),
            _ => return None,
        };
        let form = self.name("d");
        let operands = format!("{{ {a} : ask(&~{one}) ▸ got {b} : {second} }}");
        let command = format!("{form} : Δ await first {operands} ▸ cancelled");
        self.say(guard, &command);
        if let Some(back) = back {
            let there = and(guard, &format!("{b}.ok"));
            let link = self.adopt(&there, back);
            self.block(&there, held, vec![link], 1);
        }
        Some(())
    }
}
