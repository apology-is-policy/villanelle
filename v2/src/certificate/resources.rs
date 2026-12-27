//! The text of the certificates of the policies that types of resources keep
//! ([V6] of `docs/v2/facts.md`). The format is in `docs/v2/oracle.md`, in the
//! section on the certificate text.
//!
//! How the resources go through a body stands in the body whose nodes its
//! guards are. The types of resources stand after the bodies of a program,
//! each with the policies that it keeps.

use super::policies::{
    Nodes, PROGRAM, Programs, around_text, atoms_text, event_text, faults_text, machine_line,
    write_machine,
};
use super::{Cursor, Reader, known, on_line, quote};
use crate::bdd::Formula;
use crate::flow::{
    Act, Beginning, By, Ends, Flow, Followed, From, Given, Held, How, Kind, Move, PlaceId,
    Protocol, RUN, Runs, Slot, Spot, Step, Summary, Table, To, Way,
};
use crate::skeleton::{Machine, Policed};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

// Part 1. Writing.

/// The formulas that the types of resources have in the body at this
/// position.
pub(super) fn formulas(policed: &Policed, position: usize) -> Vec<Formula> {
    let mut out = Vec::new();
    for followed in &policed.followed {
        let flows = followed.flows.values();
        for step in flows
            .filter(|flow| flow.tables == position)
            .flat_map(|flow| flow.blocks.iter().flatten())
        {
            out.push(step.guard);
            let around = match &step.act {
                Act::Await(_, _, around) => Some(around),
                Act::Supervise { around, .. } => around.as_ref(),
                _ => None,
            };
            out.extend(around.into_iter().flat_map(|sets| [sets.sets, sets.faults]));
        }
        let tables = followed.proofs.iter().map(|proof| &proof.table);
        for beginning in tables.flat_map(|table| &table.beginnings) {
            if followed.flows[&beginning.body].tables == position {
                out.extend(beginning.heads.values().flat_map(BTreeMap::values));
            }
        }
    }
    out
}

fn list(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    format!("[{}]", items.join(" "))
}

fn from_text(from: From) -> String {
    match from {
        From::Place(place) => format!("p{place}"),
        From::Store => "store".to_string(),
        From::New => "new".to_string(),
    }
}

fn to_text(to: To) -> String {
    match to {
        To::Place(place) => format!("p{place}"),
        To::Store => "store".to_string(),
    }
}

fn moves_text(moves: &[Move]) -> String {
    let moves = moves.iter();
    list(moves.map(|one| format!("{}>{}", from_text(one.from), to_text(one.to))))
}

fn targets_text(all: &[To]) -> String {
    list(all.iter().map(|to| to_text(*to)))
}

/// The words for the ways in which an operand is given.
const HOW: [(&str, How); 3] = [
    ("value", How::ByValue),
    ("exclusive", How::Exclusive),
    ("shared", How::Shared),
];

fn given_text(given: &[Given]) -> String {
    let one = |one: &Given| {
        let event = one.event.map_or_else(|| "-".to_string(), event_text);
        let how = word_of(&HOW, &one.how);
        let from = list(one.from.iter().map(|from| from_text(*from)));
        format!("x{} {event} {how} {from}", one.slot)
    };
    list(given.iter().map(one))
}

fn runs_text(runs: &Runs) -> String {
    let by = match runs.by {
        By::Body(body) => format!("s{body}"),
        By::Host => "host".to_string(),
        By::Itself => "itself".to_string(),
    };
    let way = |way: &Way| {
        let atom = way
            .atom
            .map_or_else(|| "-".to_string(), |atom| format!("h{atom}"));
        let shares = if way.shares { "shares" } else { "takes" };
        let back = list(way.back.iter().map(|place| format!("p{place}")));
        let (moves, payload) = (moves_text(&way.moves), targets_text(&way.payload));
        format!("{atom} {moves} {payload} {shares} {back}")
    };
    let ways = list(runs.ways.iter().map(way));
    let faults = faults_text(runs.faults);
    format!("{by} {} {ways} {faults}", given_text(&runs.given))
}

const KINDS: [(&str, Kind); 3] = [
    ("control", Kind::Control),
    ("work", Kind::Work),
    ("contingency", Kind::Contingency),
];

fn word_of<T: PartialEq>(words: &[(&'static str, T)], of: &T) -> &'static str {
    let mut words = words.iter();
    words.find(|(_, one)| one == of).expect("a word").0
}

pub(super) fn write_flows(out: &mut String, policed: &Policed, position: usize) {
    for (number, followed) in policed.followed.iter().enumerate() {
        let flows = followed.flows.iter();
        for (body, flow) in flows.filter(|(_, flow)| flow.tables == position) {
            write_flow(out, number, *body, flow);
        }
    }
}

fn write_flow(out: &mut String, resource: usize, body: usize, flow: &Flow) {
    let kind = word_of(&KINDS, &flow.kind);
    let stores = if flow.given_stores { "stores" } else { "bare" };
    let runs = list(flow.runs.iter().map(|body| format!("s{body}")));
    let _ = writeln!(
        out,
        "flow r{resource} s{body} {kind} {stores} {runs} {}",
        quote(&flow.name)
    );
    // The first place is the run itself.
    for (place, spot) in flow.places.iter().enumerate().skip(1) {
        let scope = spot
            .scope
            .map_or_else(|| "-".to_string(), |block| block.to_string());
        let _ = write!(out, "place p{place} {scope}");
        if spot.in_store {
            out.push_str(" in-store");
        }
        if let Some(lent) = spot.lent {
            let _ = write!(out, " lent p{lent}");
        }
        out.push('\n');
    }
    for slot in &flow.slots {
        let event = slot.event.map_or_else(|| "-".to_string(), event_text);
        let _ = writeln!(out, "slot p{} {event}", slot.place);
    }
    for block in &flow.blocks {
        out.push_str("block\n");
        for step in block {
            let (word, rest) = act_text(&step.act);
            let Step {
                line, guard, moves, ..
            } = step;
            let step = format!(" {word} {line} n{guard} {} {rest}", moves_text(moves));
            let _ = writeln!(out, "{}", step.trim_end());
        }
    }
}

/// The word for what a statement does, and what the word needs.
fn act_text(act: &Act) -> (&'static str, String) {
    match act {
        Act::Go => ("go", String::new()),
        Act::Run(runs) => ("run", runs_text(runs)),
        Act::Await(all, cancelled, around) => {
            let all = list(all.iter().map(runs_text));
            let cancelled = cancelled.map_or_else(|| "-".to_string(), |atom| format!("h{atom}"));
            let around = around_text(around);
            ("await", format!("{all} {cancelled} {around}"))
        }
        Act::Spawn {
            body,
            given,
            payload,
            lent,
        } => {
            let given = given_text(given);
            let payload = list(payload.iter().map(|to| targets_text(to)));
            (
                "spawn",
                format!("s{body} {given} {payload} {}", pairs_text(lent)),
            )
        }
        Act::Supervise {
            work,
            contingency,
            given,
            retained,
            faults,
            around,
        } => {
            let retained = retained.iter();
            let retained = list(retained.map(|(here, there)| format!("x{here}>x{there}")));
            let (given, faults) = (given_text(given), faults_text(*faults));
            let rest = format!("s{work} s{contingency} {given} {retained} {faults}");
            match around {
                Some(around) => ("supervise-async", format!("{rest} {}", around_text(around))),
                None => ("supervise", rest),
            }
        }
        Act::Loop { block, inside } => ("loop", format!("{block} {}", atoms_text(inside))),
        Act::Boundary {
            work,
            contingency,
            care,
        } => {
            let care = care.iter().map(|(from, to)| (from, to));
            (
                "boundary",
                format!("{work} {contingency} {}", pairs_text(care)),
            )
        }
        Act::Again(block) => ("again", block.to_string()),
        Act::Leave => ("leave", String::new()),
        Act::Exit(alternative, gives) => {
            let gives = gives.iter();
            let gives = list(gives.map(|from| from.map_or_else(|| "-".to_string(), from_text)));
            ("exit", format!("{alternative} {gives}"))
        }
        Act::Fault => ("fault", String::new()),
        Act::End => ("end-of-run", String::new()),
    }
}

fn pairs_text<'a>(pairs: impl IntoIterator<Item = (&'a PlaceId, &'a PlaceId)>) -> String {
    let pairs = pairs.into_iter();
    list(pairs.map(|(from, to)| format!("p{from}>p{to}")))
}

pub(super) fn write_proofs(out: &mut String, policed: &Policed) {
    for (number, followed) in policed.followed.iter().enumerate() {
        let _ = writeln!(out, "resource r{number} {}", quote(&followed.resource));
        for Protocol { machine, table } in &followed.proofs {
            let _ = writeln!(out, "keeps {}", quote(&machine.name));
            write_machine(out, machine);
            for state in &table.stores {
                let _ = writeln!(out, "stores q{state}");
            }
            for beginning in &table.beginnings {
                write_beginning(out, beginning);
            }
            out.push_str("end\n");
        }
    }
}

fn write_beginning(out: &mut String, beginning: &Beginning) {
    let _ = write!(out, "begin s{}", beginning.body);
    if let Some((slot, state)) = beginning.gift {
        let _ = write!(out, " x{slot} q{state}");
    }
    out.push('\n');
    for (block, head) in &beginning.heads {
        for (Held { place, state }, histories) in head {
            let _ = writeln!(out, " head {block} p{place} q{state} n{histories}");
        }
    }
    let Summary {
        exits,
        faults,
        stops,
        kept,
        stored,
    } = &beginning.summary;
    for (alternative, ends, state) in exits {
        let ends = match ends {
            Ends::Behind => "behind".to_string(),
            Ends::Payload(at) => format!("y{at}"),
        };
        let _ = writeln!(out, " exits {alternative} {ends} q{state}");
    }
    for (word, states) in [("faults", faults), ("stops", stops)] {
        for state in states {
            let _ = writeln!(out, " {word} q{state}");
        }
    }
    for (slot, state) in kept {
        let _ = writeln!(out, " retains x{slot} q{state}");
    }
    if *stored {
        out.push_str(" stored\n");
    }
}

// Part 2. Reading.

impl Cursor<'_> {
    fn place(&mut self) -> Result<PlaceId, String> {
        self.named('p')
    }

    fn from(&mut self) -> Result<From, String> {
        let word = self.word()?;
        from_word(word).ok_or_else(|| format!("`{word}` is not where a resource comes from"))
    }

    fn to(&mut self) -> Result<To, String> {
        let word = self.word()?;
        to_word(word).ok_or_else(|| format!("`{word}` is not where a resource goes"))
    }

    fn moves(&mut self) -> Result<Vec<Move>, String> {
        self.items(|line| {
            let word = line.word()?;
            let ends = word.split_once('>');
            let ends = ends.and_then(|(from, to)| from_word(from).zip(to_word(to)));
            let (from, to) = ends.ok_or_else(|| format!("`{word}` is not a move"))?;
            Ok(Move { from, to })
        })
    }

    /// `p1>p2`, with this letter.
    fn pair(&mut self, letter: char) -> Result<(usize, usize), String> {
        let word = self.word()?;
        let number = |word: &str| word.strip_prefix(letter).and_then(super::digits);
        let ends = word.split_once('>');
        let ends = ends.and_then(|(from, to)| number(from).zip(number(to)));
        ends.ok_or_else(|| format!("`{word}` is not a pair"))
    }

    fn one_word<T: Copy>(&mut self, words: &[(&str, T)]) -> Result<T, String> {
        let word = self.word()?;
        let known = words.iter().find(|(one, _)| *one == word);
        let known = known.map(|(_, known)| *known);
        known.ok_or_else(|| format!("`{word}` is not a word that belongs here"))
    }

    fn given(&mut self) -> Result<Vec<Given>, String> {
        self.items(|line| {
            Ok(Given {
                slot: line.named('x')?,
                event: line.unless("-", Self::event)?,
                how: line.one_word(&HOW)?,
                from: line.items(Self::from)?,
            })
        })
    }

    fn runs(&mut self) -> Result<Runs, String> {
        let by = if self.next_is("host") {
            self.at += 1;
            By::Host
        } else if self.next_is("itself") {
            self.at += 1;
            By::Itself
        } else {
            By::Body(self.named('s')?)
        };
        Ok(Runs {
            by,
            given: self.given()?,
            ways: self.items(|line| {
                Ok(Way {
                    atom: line.unless("-", |line| line.named('h'))?,
                    moves: line.moves()?,
                    payload: line.items(Self::to)?,
                    shares: line.one_of("shares", "takes")?,
                    back: line.items(Self::place)?,
                })
            })?,
            faults: self.one_of("faults", "sure")?,
        })
    }

    /// A step of a flow, after its first word.
    fn flow_step(&mut self, word: &str, nodes: &Nodes) -> Result<Step, String> {
        let line = self.count()?;
        let line = u32::try_from(line).map_err(|_| format!("`{line}` is not a line"))?;
        let guard = known(nodes, self.named('n')?)?;
        let moves = self.moves()?;
        let act = match word {
            "go" => Act::Go,
            "run" => Act::Run(self.runs()?),
            "await" => Act::Await(
                self.items(Self::runs)?,
                self.unless("-", |line| line.named('h'))?,
                self.around(nodes)?,
            ),
            "spawn" => Act::Spawn {
                body: self.named('s')?,
                given: self.given()?,
                payload: self.items(|line| line.items(Self::to))?,
                lent: {
                    let pairs = self.items(|line| line.pair('p'))?;
                    let lent: BTreeMap<PlaceId, PlaceId> = pairs.iter().copied().collect();
                    if lent.len() != pairs.len() {
                        return Err("a place is lent twice".to_string());
                    }
                    lent
                },
            },
            "supervise" | "supervise-async" => Act::Supervise {
                work: self.named('s')?,
                contingency: self.named('s')?,
                given: self.given()?,
                retained: self.items(|line| line.pair('x'))?,
                faults: self.one_of("faults", "sure")?,
                around: match word {
                    "supervise" => None,
                    _ => Some(self.around(nodes)?),
                },
            },
            "loop" => Act::Loop {
                block: self.count()?,
                inside: self.atoms()?.into_iter().collect(),
            },
            "boundary" => Act::Boundary {
                work: self.count()?,
                contingency: self.count()?,
                care: self.items(|line| line.pair('p'))?,
            },
            "again" => Act::Again(self.count()?),
            "leave" => Act::Leave,
            "exit" => Act::Exit(
                self.count()?,
                self.items(|line| line.unless("-", Self::from))?,
            ),
            "fault" => Act::Fault,
            "end-of-run" => Act::End,
            other => return Err(format!("`{other}` is not a step of a flow")),
        };
        Ok(Step {
            line,
            guard,
            moves,
            act,
        })
    }
}

fn from_word(word: &str) -> Option<From> {
    match word {
        "store" => Some(From::Store),
        "new" => Some(From::New),
        _ => word
            .strip_prefix('p')
            .and_then(super::digits)
            .map(From::Place),
    }
}

fn to_word(word: &str) -> Option<To> {
    match word {
        "store" => Some(To::Store),
        _ => word
            .strip_prefix('p')
            .and_then(super::digits)
            .map(To::Place),
    }
}

impl Reader<'_> {
    /// How the resources go through the body at `position`, after the first
    /// word.
    pub(super) fn flow(
        &mut self,
        programs: &mut Programs,
        position: usize,
        nodes: &Nodes,
        number: usize,
        line: &mut Cursor,
    ) -> Result<(), String> {
        let head = (|| {
            let of = (line.named('r')?, line.named('s')?);
            let flow = Flow {
                tables: position,
                kind: line.one_word(&KINDS)?,
                given_stores: line.one_of("stores", "bare")?,
                runs: line.items(|line| line.named('s'))?.into_iter().collect(),
                name: line.text()?,
                places: vec![Spot::default()],
                slots: Vec::new(),
                blocks: Vec::new(),
            };
            line.end()?;
            Ok((of, flow))
        })();
        let (of, mut flow) = on_line(number, head)?;
        let ends = ["flow", "question", "end"];
        while let Some((word, number, mut line)) = self.within(&ends) {
            let read = match word {
                "place" | "slot" if !flow.blocks.is_empty() => {
                    Err(format!("`{word}` comes after a block"))
                }
                "place" => spot(&mut flow, &mut line),
                "slot" => slot(&mut flow, &mut line),
                "block" => {
                    flow.blocks.push(Vec::new());
                    Ok(())
                }
                _ => match flow.blocks.last_mut() {
                    Some(block) => line.flow_step(word, nodes).map(|step| block.push(step)),
                    None => Err(format!("`{word}` is where `block` belongs")),
                },
            };
            on_line(number, read.and_then(|()| line.end()))?;
        }
        if programs.flows.insert(of, flow).is_some() {
            let (resource, body) = of;
            return Err(format!(
                "line {number}: the flow r{resource} s{body} is there twice"
            ));
        }
        Ok(())
    }

    /// A type of resource, after the first word. The flows of its number are
    /// its.
    pub(super) fn resource(
        &mut self,
        programs: &mut Programs,
        number: usize,
        line: &mut Cursor,
    ) -> Result<(), String> {
        let head = (|| {
            let of = line.named('r')?;
            if of != programs.open.followed.len() {
                return Err("the resources are not in their order".to_string());
            }
            let resource = line.text()?;
            line.end()?;
            Ok((of, resource))
        })();
        let (of, resource) = on_line(number, head)?;
        let flows = std::mem::take(&mut programs.flows).into_iter();
        let (own, others) = flows.partition(|((resource, _), _)| *resource == of);
        programs.flows = others;
        let own: BTreeMap<(usize, usize), Flow> = own;
        programs.open.followed.push(Followed {
            resource,
            flows: own
                .into_iter()
                .map(|((_, body), flow)| (body, flow))
                .collect(),
            proofs: Vec::new(),
        });
        Ok(())
    }

    /// A policy that the last type of resource keeps, after the first word.
    pub(super) fn keeps(
        &mut self,
        programs: &mut Programs,
        number: usize,
        line: &mut Cursor,
    ) -> Result<(), String> {
        let name = line.text().and_then(|name| line.end().map(|()| name));
        let (name, states) = (on_line(number, name)?, Vec::new());
        let mut proof = Protocol {
            machine: Machine {
                name,
                is_behavior: false,
                states,
            },
            table: Table::default(),
        };
        if programs.open.followed.is_empty() {
            return Err(format!(
                "line {number}: `keeps` is where `resource` belongs"
            ));
        }
        while let Some((word, number, mut line)) = self.within(&PROGRAM) {
            if word == "end" {
                on_line(number, line.end())?;
                let last = programs.open.followed.last_mut().expect("a resource");
                last.proofs.push(proof);
                return Ok(());
            }
            let read = protocol_line(programs, &mut proof, word, &mut line);
            on_line(number, read.and_then(|()| line.end()))?;
        }
        Err(format!("line {number}: the policy has no end"))
    }
}

/// `place pK B`, with what is said of the place.
fn spot(flow: &mut Flow, line: &mut Cursor) -> Result<(), String> {
    if line.place()? != flow.places.len() {
        return Err("the places are not in their order".to_string());
    }
    let mut spot = Spot {
        scope: line.unless("-", Cursor::count)?,
        ..Spot::default()
    };
    if line.next_is("in-store") {
        line.at += 1;
        spot.in_store = true;
    }
    if line.next_is("lent") {
        line.at += 1;
        spot.lent = Some(line.place()?);
    }
    flow.places.push(spot);
    Ok(())
}

fn slot(flow: &mut Flow, line: &mut Cursor) -> Result<(), String> {
    flow.slots.push(Slot {
        place: line.place()?,
        event: line.unless("-", Cursor::event)?,
    });
    Ok(())
}

/// One line of a policy that a type of resource keeps.
fn protocol_line(
    programs: &Programs,
    proof: &mut Protocol,
    word: &str,
    line: &mut Cursor,
) -> Result<(), String> {
    let Protocol { machine, table } = proof;
    if machine_line(machine, word, line)? {
        return Ok(());
    }
    let is_new = match word {
        "stores" => table.stores.insert(line.state()?),
        "begin" => {
            let body = line.named('s')?;
            let gift = if line.end().is_ok() {
                None
            } else {
                Some((line.named('x')?, line.state()?))
            };
            table.beginnings.push(Beginning {
                body,
                gift,
                heads: BTreeMap::new(),
                summary: Summary::default(),
            });
            true
        }
        "head" | "exits" | "faults" | "stops" | "retains" | "stored" => {
            let Some(beginning) = table.beginnings.last_mut() else {
                return Err(format!("`{word}` is where `begin` belongs"));
            };
            let summary = &mut beginning.summary;
            let states: &mut BTreeSet<usize> = match word {
                "faults" => &mut summary.faults,
                "stops" => &mut summary.stops,
                "retains" => {
                    let is_new = summary.kept.insert((line.named('x')?, line.state()?));
                    return match is_new {
                        true => Ok(()),
                        false => Err("this `retains` is there twice".to_string()),
                    };
                }
                "stored" => {
                    if std::mem::replace(&mut summary.stored, true) {
                        return Err("this `stored` is there twice".to_string());
                    }
                    return Ok(());
                }
                "exits" => {
                    let alternative = line.count()?;
                    let ends = if line.next_is("behind") {
                        line.at += 1;
                        Ends::Behind
                    } else {
                        Ends::Payload(line.named('y')?)
                    };
                    let is_new = summary.exits.insert((alternative, ends, line.state()?));
                    return match is_new {
                        true => Ok(()),
                        false => Err("this `exits` is there twice".to_string()),
                    };
                }
                _ => {
                    let head = beginning.heads.entry(line.count()?).or_default();
                    let (place, state) = (line.place()?, line.state()?);
                    let last = programs.open.followed.last().expect("a resource");
                    let body = last.flows.get(&beginning.body);
                    let nodes = body.and_then(|body| programs.nodes.get(&body.tables));
                    let Some(nodes) = nodes else {
                        return Err(format!("there is no flow of s{}", beginning.body));
                    };
                    let histories = known(nodes, line.named('n')?)?;
                    return match head.insert(Held { place, state }, histories) {
                        None => Ok(()),
                        Some(_) => Err("this `head` is there twice".to_string()),
                    };
                }
            };
            states.insert(line.state()?)
        }
        other => return Err(format!("`{other}` is not a line of a policy")),
    };
    if !is_new {
        return Err(format!("this `{word}` is there twice"));
    }
    Ok(())
}

const _: () = assert!(RUN == 0, "the first place, which no line of a text says");
