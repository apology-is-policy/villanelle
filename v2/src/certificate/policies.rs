//! The text of the certificates of policies ([V6] of `docs/v2/facts.md`). The
//! format is in `docs/v2/oracle.md`, in the section on the certificate text.
//!
//! A skeleton stands in the body whose nodes its guards are. The policies of
//! a program stand after its bodies.

use super::{Body, Cursor, Reader, known, on_line, quote, resources};
use crate::bdd::Formula;
use crate::flow::Flow;
use crate::skeleton::{
    Act, Around, At, Beginning, Enters, Machine, MachineState, Operand, Others, Policed,
    PolicyProof, Skeleton, States, Step, Summary, Table,
};
use crate::typed::{PolicyEvent, PolicyRule, PolicyTarget, StateId};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

// Part 1. Writing.

/// The formulas that the policies have in the body at this position: the
/// guards of its skeletons, what is said of its task sets, and what the
/// tables say of its loops.
pub(super) fn formulas(policed: &Policed, position: usize) -> Vec<Formula> {
    let mut out = Vec::new();
    for (_, skeleton) in skeletons_of(policed, position) {
        for step in skeleton.blocks.iter().flatten() {
            out.push(step.guard);
            let around = match &step.act {
                Act::Await { around, .. } | Act::First { around, .. } => Some(around),
                Act::Supervise { around, .. } => around.as_ref(),
                _ => None,
            };
            out.extend(around.into_iter().flat_map(|sets| [sets.sets, sets.faults]));
        }
    }
    let tables = policed.proofs.iter().map(|proof| &proof.table);
    for beginning in tables.flat_map(|table| &table.beginnings) {
        if policed.skeletons[&beginning.body].tables == position {
            out.extend(beginning.heads.values().flat_map(States::values));
        }
    }
    out.extend(resources::formulas(policed, position));
    out
}

fn skeletons_of(policed: &Policed, position: usize) -> impl Iterator<Item = (usize, &Skeleton)> {
    let all = policed.skeletons.iter();
    all.filter(move |(_, skeleton)| skeleton.tables == position)
        .map(|(number, skeleton)| (*number, skeleton))
}

pub(super) fn event_text(event: PolicyEvent) -> String {
    match event {
        PolicyEvent::Emit => "emit".to_string(),
        PolicyEvent::Control(id) => format!("c{id}"),
        PolicyEvent::Given(id, parameter) => format!("c{id}.{parameter}"),
        PolicyEvent::Spawn(id) => format!("spawn{id}"),
        PolicyEvent::Cancel(id) => format!("cancel{id}"),
        PolicyEvent::Next(id) => format!("next{id}"),
    }
}

fn enters_text(enters: &Enters) -> String {
    let none = || "-".to_string();
    let event = enters.event.map_or_else(none, event_text);
    let body = enters.body.map_or_else(none, |body| format!("s{body}"));
    format!("{event} {body}")
}

pub(super) fn atoms_text<'a>(atoms: impl IntoIterator<Item = &'a usize>) -> String {
    let atoms: Vec<String> = atoms.into_iter().map(|atom| format!("h{atom}")).collect();
    format!("[{}]", atoms.join(" "))
}

pub(super) fn faults_text(faults: bool) -> &'static str {
    if faults { "faults" } else { "sure" }
}

pub(super) fn around_text(around: &Around) -> String {
    format!("n{} n{}", around.sets, around.faults)
}

fn operand_text(operand: &Operand) -> String {
    let event = operand.event.map_or_else(|| "-".to_string(), event_text);
    let atoms = operand.atoms.iter();
    let atoms = atoms.map(|atom| atom.map_or_else(|| "-".to_string(), |atom| format!("h{atom}")));
    let atoms: Vec<String> = atoms.collect();
    let faults = faults_text(operand.faults);
    format!("{event} [{}] {faults}", atoms.join(" "))
}

/// The words for a body that is not alone.
const OTHERS: [(&str, Others); 2] = [
    ("with-spawned", Others::Spawned),
    ("with-anyone", Others::Anyone),
];

/// `q1`, and `q0>q1` in a turn that began in another state.
fn at_text(at: &At) -> String {
    if at.since == at.now {
        format!("q{}", at.now)
    } else {
        format!("q{}>q{}", at.since, at.now)
    }
}

pub(super) fn write_skeletons(out: &mut String, policed: &Policed, position: usize) {
    for (number, skeleton) in skeletons_of(policed, position) {
        let kind = if skeleton.is_boundary {
            "boundary"
        } else {
            "control"
        };
        let _ = writeln!(out, "skeleton s{number} {kind} {}", quote(&skeleton.name));
        for block in &skeleton.blocks {
            out.push_str("block\n");
            for Step { line, guard, act } in block {
                let (word, rest) = match act {
                    Act::Run {
                        enters,
                        atoms,
                        faults,
                    } => {
                        let atoms = atoms_text(atoms);
                        let rest =
                            format!("{} {atoms} {}", enters_text(enters), faults_text(*faults));
                        ("run", rest)
                    }
                    Act::Await {
                        enters,
                        atoms,
                        faults,
                        around,
                    } => {
                        let (enters, atoms) = (enters_text(enters), atoms_text(atoms));
                        let faults = faults_text(*faults);
                        let around = around_text(around);
                        ("await", format!("{enters} {atoms} {faults} {around}"))
                    }
                    Act::First {
                        operands,
                        cancelled,
                        around,
                    } => {
                        let operands: Vec<String> = operands.iter().map(operand_text).collect();
                        let operands = operands.join(" ");
                        let around = around_text(around);
                        ("first", format!("[{operands}] h{cancelled} {around}"))
                    }
                    Act::Spawn(enters) => ("spawn", enters_text(enters)),
                    Act::Cancel(member) => ("cancel", format!("c{member}")),
                    Act::Supervise {
                        work,
                        contingency,
                        faults,
                        around,
                    } => {
                        let rest = format!("s{work} s{contingency} {}", faults_text(*faults));
                        match around {
                            Some(around) => {
                                let around = around_text(around);
                                ("supervise-async", format!("{rest} {around}"))
                            }
                            None => ("supervise", rest),
                        }
                    }
                    Act::Loop { block, inside } => {
                        ("loop", format!("{block} {}", atoms_text(inside)))
                    }
                    Act::Boundary { work, contingency } => {
                        ("boundary", format!("{work} {contingency}"))
                    }
                    Act::Again(block) => ("again", block.to_string()),
                    Act::Leave => ("leave", String::new()),
                    Act::Exit(alternative) => ("exit", alternative.to_string()),
                    Act::Fault => ("fault", String::new()),
                    Act::End => ("terminate", String::new()),
                    Act::Never => ("never", String::new()),
                };
                let step = format!(" {word} {line} n{guard} {rest}");
                let _ = writeln!(out, "{}", step.trim_end());
            }
        }
    }
}

pub(super) fn write_proofs(out: &mut String, policed: &Policed) {
    for PolicyProof {
        machine,
        root,
        table,
    } in &policed.proofs
    {
        let kind = if machine.is_behavior {
            "behavior"
        } else {
            "policy"
        };
        let _ = writeln!(out, "{kind} s{root} {}", quote(&machine.name));
        write_machine(out, machine);
        let turns = &table.turns;
        for (whose, turns) in [("spawned", &turns.spawned), ("roots", &turns.roots)] {
            for (begins, ends) in turns {
                let _ = writeln!(out, "turn {whose} q{begins} q{ends}");
            }
        }
        for body in &table.silent {
            let _ = writeln!(out, "silent s{body}");
        }
        for beginning in &table.beginnings {
            let _ = write!(out, "begin s{}", beginning.body);
            for (word, _) in OTHERS.iter().filter(|(_, one)| *one == beginning.others) {
                let _ = write!(out, " {word}");
            }
            let _ = writeln!(out, " q{}", beginning.state);
            for (block, head) in &beginning.heads {
                for (at, histories) in head {
                    let _ = writeln!(out, " head {block} {} n{histories}", at_text(at));
                }
            }
            let Summary {
                exits,
                on,
                faults,
                waits,
            } = &beginning.summary;
            for (alternative, at) in exits {
                let _ = writeln!(out, " exits {alternative} {}", at_text(at));
            }
            for at in on {
                let _ = writeln!(out, " goes-on {}", at_text(at));
            }
            for at in faults {
                let _ = writeln!(out, " faults {}", at_text(at));
            }
            for state in waits {
                let _ = writeln!(out, " waits q{state}");
            }
        }
        out.push_str("end\n");
    }
}

/// The states of a policy, with their lines.
pub(super) fn write_machine(out: &mut String, machine: &Machine) {
    let target = |target: &PolicyTarget| match target {
        PolicyTarget::State(state) => format!("q{state}"),
        PolicyTarget::Forbidden => "bottom".to_string(),
    };
    for (position, state) in machine.states.iter().enumerate() {
        let _ = writeln!(out, "state q{position} {}", quote(&state.name));
        for (event, rule) in &state.lines {
            let rule = match rule {
                PolicyRule::Forbidden => "forbidden".to_string(),
                PolicyRule::Steps {
                    alternatives,
                    fault,
                } => {
                    let steps: Vec<String> = alternatives.iter().map(target).collect();
                    let fault = fault.as_ref().map_or_else(|| "none".to_string(), target);
                    format!("steps [{}] {fault}", steps.join(" "))
                }
            };
            let _ = writeln!(out, " line {} {rule}", event_text(*event));
        }
        for alternative in &state.no_exit {
            let _ = writeln!(out, " no-exit {alternative}");
        }
    }
}

// Part 2. Reading.

/// The nodes that a body states, by their names.
pub(super) type Nodes = HashMap<usize, Formula>;

/// The policies of a text, as they are read.
#[derive(Default)]
pub(super) struct Programs {
    read: Vec<Policed>,
    /// The program whose bodies and policies are being read.
    pub(super) open: Policed,
    /// The flows of its bodies, by the number of the type of resource and of
    /// the body. That type takes them when it is read.
    pub(super) flows: BTreeMap<(usize, usize), Flow>,
    /// The nodes of its bodies that have a skeleton or a flow, by the position
    /// of the body.
    pub(super) nodes: BTreeMap<usize, Nodes>,
}

impl Programs {
    /// A body begins. The policies of a program come after its bodies, so
    /// this one belongs to another program if there was a policy.
    pub(super) fn body(&mut self) {
        if !self.open.proofs.is_empty() || !self.open.followed.is_empty() {
            self.read.push(std::mem::take(&mut self.open));
            self.flows.clear();
            self.nodes.clear();
        }
    }

    /// The nodes of a body, once it is read.
    pub(super) fn keep(&mut self, position: usize, nodes: Nodes) {
        let mut flows = self.flows.values();
        if self.open.names(position) || flows.any(|flow| flow.tables == position) {
            self.nodes.insert(position, nodes);
        }
    }

    /// The policies of each program that has some. A skeleton that no policy
    /// comes after says nothing.
    pub(super) fn end(mut self) -> Vec<Policed> {
        self.body();
        self.read
    }
}

impl Cursor<'_> {
    pub(super) fn event(&mut self) -> Result<PolicyEvent, String> {
        if self.next_is("emit") {
            self.at += 1;
            return Ok(PolicyEvent::Emit);
        }
        let word = self.word()?;
        let of_set = |name| word.strip_prefix(name).and_then(super::digits);
        let on_a_set = of_set("spawn").map(PolicyEvent::Spawn);
        let on_a_set = on_a_set.or_else(|| of_set("cancel").map(PolicyEvent::Cancel));
        if let Some(event) = on_a_set.or_else(|| of_set("next").map(PolicyEvent::Next)) {
            return Ok(event);
        }
        let numbers = word.strip_prefix('c').and_then(|numbers| {
            Some(match numbers.split_once('.') {
                Some((id, parameter)) => {
                    PolicyEvent::Given(super::digits(id)?, super::digits(parameter)?)
                }
                None => PolicyEvent::Control(super::digits(numbers)?),
            })
        });
        numbers.ok_or_else(|| format!("`{word}` is not an operation of a policy"))
    }

    /// What `read` gives, or nothing for the word.
    pub(super) fn unless<T>(
        &mut self,
        word: &str,
        read: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        if self.next_is(word) {
            self.at += 1;
            return Ok(None);
        }
        read(self).map(Some)
    }

    fn enters(&mut self) -> Result<Enters, String> {
        Ok(Enters {
            event: self.unless("-", Self::event)?,
            body: self.unless("-", |line| line.named('s'))?,
        })
    }

    /// `[…]`, with what `read` gives for each of its items.
    pub(super) fn items<T>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        self.expect("[")?;
        let mut out = Vec::new();
        while !self.next_is("]") {
            out.push(read(self)?);
        }
        self.at += 1;
        Ok(out)
    }

    pub(super) fn atoms(&mut self) -> Result<Vec<usize>, String> {
        self.items(|line| line.named('h'))
    }

    fn target(&mut self) -> Result<PolicyTarget, String> {
        let state = self.unless("bottom", |line| line.named('q'))?;
        Ok(state.map_or(PolicyTarget::Forbidden, PolicyTarget::State))
    }

    pub(super) fn state(&mut self) -> Result<StateId, String> {
        self.named('q')
    }

    fn at_state(&mut self) -> Result<At, String> {
        let word = self.word()?;
        let state = |word: &str| word.strip_prefix('q').and_then(super::digits);
        let at = match word.split_once('>') {
            Some((since, now)) => state(since).zip(state(now)),
            None => state(word).map(|now| (now, now)),
        };
        let (since, now) = at.ok_or_else(|| format!("`{word}` is not a state in a turn"))?;
        Ok(At { since, now })
    }

    /// Who else has turns, where the line says it.
    fn others(&mut self) -> Others {
        let told = OTHERS.into_iter().find(|(word, _)| self.next_is(word));
        let Some((_, others)) = told else {
            return Others::Nobody;
        };
        self.at += 1;
        others
    }

    pub(super) fn around(&mut self, nodes: &Nodes) -> Result<Around, String> {
        Ok(Around {
            sets: known(nodes, self.named('n')?)?,
            faults: known(nodes, self.named('n')?)?,
        })
    }

    fn operand(&mut self) -> Result<Operand, String> {
        Ok(Operand {
            event: self.unless("-", Self::event)?,
            atoms: self.items(|line| line.unless("-", |line| line.named('h')))?,
            faults: self.one_of("faults", "sure")?,
        })
    }

    fn step(&mut self, word: &str, nodes: &Nodes) -> Result<Step, String> {
        let line = self.count()?;
        let line = u32::try_from(line).map_err(|_| format!("`{line}` is not a line"))?;
        let guard = known(nodes, self.named('n')?)?;
        let act = match word {
            "run" => Act::Run {
                enters: self.enters()?,
                atoms: self.atoms()?,
                faults: self.one_of("faults", "sure")?,
            },
            "await" => Act::Await {
                enters: self.enters()?,
                atoms: self.atoms()?,
                faults: self.one_of("faults", "sure")?,
                around: self.around(nodes)?,
            },
            "first" => Act::First {
                operands: self.items(Self::operand)?,
                cancelled: self.named('h')?,
                around: self.around(nodes)?,
            },
            "spawn" => Act::Spawn(self.enters()?),
            "cancel" => Act::Cancel(self.named('c')?),
            "supervise" | "supervise-async" => Act::Supervise {
                work: self.named('s')?,
                contingency: self.named('s')?,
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
            },
            "again" => Act::Again(self.count()?),
            "leave" => Act::Leave,
            "exit" => Act::Exit(self.count()?),
            "fault" => Act::Fault,
            "terminate" => Act::End,
            "never" => Act::Never,
            other => return Err(format!("`{other}` is not a step of a skeleton")),
        };
        Ok(Step { line, guard, act })
    }
}

impl<'a> Reader<'a> {
    /// The next line, where its keyword is not one that ends the part that is
    /// being read.
    pub(super) fn within(&mut self, ends: &[&str]) -> Option<(&'a str, usize, Cursor<'a>)> {
        let keyword = self.keyword().filter(|keyword| !ends.contains(keyword))?;
        let (number, line) = self.line()?;
        Some((keyword, number, line))
    }

    /// A skeleton in the body at `position`, after its first word.
    pub(super) fn skeleton(
        &mut self,
        programs: &mut Programs,
        position: usize,
        nodes: &Nodes,
        number: usize,
        line: &mut Cursor,
    ) -> Result<(), String> {
        let head = (|| {
            let name = line.named('s')?;
            let is_boundary = line.one_of("boundary", "control")?;
            let skeleton = Skeleton {
                name: line.text()?,
                tables: position,
                is_boundary,
                blocks: Vec::new(),
            };
            line.end()?;
            Ok((name, skeleton))
        })();
        let (name, mut skeleton) = on_line(number, head)?;
        let ends = ["skeleton", "flow", "question", "end"];
        while let Some((word, number, mut line)) = self.within(&ends) {
            let read = if word == "block" {
                skeleton.blocks.push(Vec::new());
                Ok(())
            } else {
                match skeleton.blocks.last_mut() {
                    Some(block) => line.step(word, nodes).map(|step| block.push(step)),
                    None => Err(format!("`{word}` is where `block` belongs")),
                }
            };
            on_line(number, read.and_then(|()| line.end()))?;
        }
        if programs.open.skeletons.insert(name, skeleton).is_some() {
            return Err(format!(
                "line {number}: the skeleton s{name} is there twice"
            ));
        }
        Ok(())
    }

    /// The policy or the behavior that begins at line `number`, after its
    /// first word.
    pub(super) fn policy(
        &mut self,
        programs: &mut Programs,
        is_behavior: bool,
        number: usize,
        line: &mut Cursor,
    ) -> Result<(), String> {
        let head = (|| {
            let root = line.named('s')?;
            let name = line.text()?;
            line.end()?;
            Ok((root, name))
        })();
        let (root, name) = on_line(number, head)?;
        let states = Vec::new();
        let mut proof = PolicyProof {
            machine: Machine {
                name,
                is_behavior,
                states,
            },
            root,
            table: Table::default(),
        };
        while let Some((word, number, mut line)) = self.within(&PROGRAM) {
            if word == "end" {
                on_line(number, line.end())?;
                programs.open.proofs.push(proof);
                return Ok(());
            }
            let read = proof_line(programs, &mut proof, word, &mut line);
            on_line(number, read.and_then(|()| line.end()))?;
        }
        Err(format!("line {number}: the policy has no end"))
    }
}

/// The words that begin a part of a program.
pub(super) const PROGRAM: [&str; 5] = ["body", "policy", "behavior", "resource", "keeps"];

/// A line of the states of a policy. Whether it is one.
pub(super) fn machine_line(
    machine: &mut Machine,
    word: &str,
    line: &mut Cursor,
) -> Result<bool, String> {
    let twice = || Err(format!("this `{word}` is there twice"));
    match word {
        "state" => {
            if line.state()? != machine.states.len() {
                return Err("the states are not in their order".to_string());
            }
            machine.states.push(MachineState {
                name: line.text()?,
                lines: BTreeMap::new(),
                no_exit: BTreeSet::new(),
            });
        }
        "line" | "no-exit" => {
            let Some(state) = machine.states.last_mut() else {
                return Err(format!("`{word}` is where `state` belongs"));
            };
            if word == "no-exit" {
                if !state.no_exit.insert(line.count()?) {
                    return twice();
                }
                return Ok(true);
            }
            let event = line.event()?;
            let rule = if line.one_of("forbidden", "steps")? {
                PolicyRule::Forbidden
            } else {
                PolicyRule::Steps {
                    alternatives: line.items(Cursor::target)?,
                    fault: line.unless("none", Cursor::target)?,
                }
            };
            if state.lines.insert(event, rule).is_some() {
                return twice();
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// One line of a policy.
fn proof_line(
    programs: &Programs,
    proof: &mut PolicyProof,
    word: &str,
    line: &mut Cursor,
) -> Result<(), String> {
    let PolicyProof { machine, table, .. } = proof;
    if machine_line(machine, word, line)? {
        return Ok(());
    }
    let twice = || Err(format!("this `{word}` is there twice"));
    match word {
        "turn" => {
            let turns = if line.one_of("spawned", "roots")? {
                &mut table.turns.spawned
            } else {
                &mut table.turns.roots
            };
            if !turns.insert((line.state()?, line.state()?)) {
                return twice();
            }
        }
        "silent" => {
            if !table.silent.insert(line.named('s')?) {
                return twice();
            }
        }
        "begin" => table.beginnings.push(Beginning {
            body: line.named('s')?,
            others: line.others(),
            state: line.state()?,
            heads: BTreeMap::new(),
            summary: Summary::default(),
        }),
        "head" | "exits" | "goes-on" | "faults" | "waits" => {
            let Some(beginning) = table.beginnings.last_mut() else {
                return Err(format!("`{word}` is where `begin` belongs"));
            };
            let summary = &mut beginning.summary;
            let is_new = match word {
                "exits" => summary.exits.insert((line.count()?, line.at_state()?)),
                "goes-on" => summary.on.insert(line.at_state()?),
                "faults" => summary.faults.insert(line.at_state()?),
                "waits" => summary.waits.insert(line.state()?),
                _ => {
                    let head = beginning.heads.entry(line.count()?).or_default();
                    let at = line.at_state()?;
                    let body = programs.open.skeletons.get(&beginning.body);
                    let nodes = body.and_then(|body| programs.nodes.get(&body.tables));
                    let Some(nodes) = nodes else {
                        return Err(format!("there is no skeleton s{}", beginning.body));
                    };
                    let histories = known(nodes, line.named('n')?)?;
                    head.insert(at, histories).is_none()
                }
            };
            if !is_new {
                return twice();
            }
        }
        other => return Err(format!("`{other}` is not a line of a policy")),
    }
    Ok(())
}

impl Body {
    /// The tables of this body, without a question.
    pub(super) fn tables(&self) -> crate::kernel::Query<'_> {
        crate::kernel::Query {
            diagram: &self.diagram,
            first_theory_var: self.history.len(),
            terms: &self.terms,
            given: &self.given,
            arities: &self.arities,
            atoms: &self.atoms,
            structure: &[],
            facts: &[],
            goal: crate::bdd::TRUE,
        }
    }
}
