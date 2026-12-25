//! The text of the certificates of policies ([V6] of `docs/v2/facts.md`). The
//! format is in `docs/v2/oracle.md`, in the section on the certificate text.
//!
//! A skeleton stands in the body whose nodes its guards are. The policies of
//! a program stand after its bodies.

use super::{Body, Cursor, Reader, known, on_line, quote};
use crate::bdd::Formula;
use crate::skeleton::{
    Act, Beginning, Enters, Machine, MachineState, Policed, PolicyProof, Skeleton, States, Step,
    Summary, Table,
};
use crate::typed::{PolicyEvent, PolicyRule, PolicyTarget, StateId};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

// Part 1. Writing.

/// The formulas that the policies have in the body at this position: the
/// guards of its skeletons, and what the tables say of its loops.
pub(super) fn formulas(policed: &Policed, position: usize) -> Vec<Formula> {
    let mut out = Vec::new();
    for (_, skeleton) in skeletons_of(policed, position) {
        out.extend(skeleton.blocks.iter().flatten().map(|step| step.guard));
    }
    let tables = policed.proofs.iter().map(|proof| &proof.table);
    for beginning in tables.flat_map(|table| &table.beginnings) {
        if policed.skeletons[&beginning.body].tables == position {
            out.extend(beginning.heads.values().flat_map(States::values));
        }
    }
    out
}

fn skeletons_of(policed: &Policed, position: usize) -> impl Iterator<Item = (usize, &Skeleton)> {
    let all = policed.skeletons.iter();
    all.filter(move |(_, skeleton)| skeleton.tables == position)
        .map(|(number, skeleton)| (*number, skeleton))
}

fn event_text(event: PolicyEvent) -> String {
    match event {
        PolicyEvent::Emit => "emit".to_string(),
        PolicyEvent::Control(id) => format!("c{id}"),
        PolicyEvent::Given(id, parameter) => format!("c{id}.{parameter}"),
    }
}

fn enters_text(enters: &Enters) -> String {
    let none = || "-".to_string();
    let event = enters.event.map_or_else(none, event_text);
    let body = enters.body.map_or_else(none, |body| format!("s{body}"));
    format!("{event} {body}")
}

fn atoms_text<'a>(atoms: impl IntoIterator<Item = &'a usize>) -> String {
    let atoms: Vec<String> = atoms.into_iter().map(|atom| format!("h{atom}")).collect();
    format!("[{}]", atoms.join(" "))
}

fn faults_text(faults: bool) -> &'static str {
    if faults { "faults" } else { "sure" }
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
                    Act::Supervise {
                        work,
                        contingency,
                        faults,
                    } => {
                        let rest = format!("s{work} s{contingency} {}", faults_text(*faults));
                        ("supervise", rest)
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
                    Act::Task(named) => {
                        let named: Vec<String> = named.iter().map(enters_text).collect();
                        ("task", format!("[{}]", named.join(" ")))
                    }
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
        let _ = writeln!(out, "policy s{root} {}", quote(&machine.name));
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
        for body in &table.silent {
            let _ = writeln!(out, "silent s{body}");
        }
        for beginning in &table.beginnings {
            let _ = writeln!(out, "begin s{} q{}", beginning.body, beginning.state);
            for (block, head) in &beginning.heads {
                for (state, histories) in head {
                    let _ = writeln!(out, " head {block} q{state} n{histories}");
                }
            }
            let Summary { exits, on, faults } = &beginning.summary;
            for (alternative, state) in exits {
                let _ = writeln!(out, " exits {alternative} q{state}");
            }
            for state in on {
                let _ = writeln!(out, " goes-on q{state}");
            }
            for state in faults {
                let _ = writeln!(out, " faults q{state}");
            }
        }
        out.push_str("end\n");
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
    open: Policed,
    /// The nodes of its bodies that have a skeleton, by the position of the
    /// body.
    nodes: BTreeMap<usize, Nodes>,
}

impl Programs {
    /// A body begins. The policies of a program come after its bodies, so
    /// this one belongs to another program if there was a policy.
    pub(super) fn body(&mut self) {
        if !self.open.proofs.is_empty() {
            self.read.push(std::mem::take(&mut self.open));
            self.nodes.clear();
        }
    }

    /// The nodes of a body, once it is read.
    pub(super) fn keep(&mut self, position: usize, nodes: Nodes) {
        let mut skeletons = self.open.skeletons.values();
        if skeletons.any(|skeleton| skeleton.tables == position) {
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
    fn event(&mut self) -> Result<PolicyEvent, String> {
        if self.next_is("emit") {
            self.at += 1;
            return Ok(PolicyEvent::Emit);
        }
        let word = self.word()?;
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
    fn unless<T>(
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
    fn items<T>(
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

    fn atoms(&mut self) -> Result<Vec<usize>, String> {
        self.items(|line| line.named('h'))
    }

    fn target(&mut self) -> Result<PolicyTarget, String> {
        let state = self.unless("bottom", |line| line.named('q'))?;
        Ok(state.map_or(PolicyTarget::Forbidden, PolicyTarget::State))
    }

    fn state(&mut self) -> Result<StateId, String> {
        self.named('q')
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
            "supervise" => Act::Supervise {
                work: self.named('s')?,
                contingency: self.named('s')?,
                faults: self.one_of("faults", "sure")?,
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
            "task" => Act::Task(self.items(Self::enters)?),
            other => return Err(format!("`{other}` is not a step of a skeleton")),
        };
        Ok(Step { line, guard, act })
    }
}

impl<'a> Reader<'a> {
    /// The next line, where its keyword is not one that ends the part that is
    /// being read.
    fn within(&mut self, ends: &[&str]) -> Option<(&'a str, usize, Cursor<'a>)> {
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
        let ends = ["skeleton", "question", "end"];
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

    /// The policy that begins at line `number`, after its first word.
    pub(super) fn policy(
        &mut self,
        programs: &mut Programs,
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
            machine: Machine { name, states },
            root,
            table: Table::default(),
        };
        while let Some((word, number, mut line)) = self.within(&["body", "policy"]) {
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

/// One line of a policy.
fn proof_line(
    programs: &Programs,
    proof: &mut PolicyProof,
    word: &str,
    line: &mut Cursor,
) -> Result<(), String> {
    let PolicyProof { machine, table, .. } = proof;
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
                return Ok(());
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
        "silent" => {
            if !table.silent.insert(line.named('s')?) {
                return twice();
            }
        }
        "begin" => table.beginnings.push(Beginning {
            body: line.named('s')?,
            state: line.state()?,
            heads: BTreeMap::new(),
            summary: Summary::default(),
        }),
        "head" | "exits" | "goes-on" | "faults" => {
            let Some(beginning) = table.beginnings.last_mut() else {
                return Err(format!("`{word}` is where `begin` belongs"));
            };
            let summary = &mut beginning.summary;
            let is_new = match word {
                "exits" => summary.exits.insert((line.count()?, line.state()?)),
                "goes-on" => summary.on.insert(line.state()?),
                "faults" => summary.faults.insert(line.state()?),
                _ => {
                    let head = beginning.heads.entry(line.count()?).or_default();
                    let state = line.state()?;
                    let body = programs.open.skeletons.get(&beginning.body);
                    let nodes = body.and_then(|body| programs.nodes.get(&body.tables));
                    let Some(nodes) = nodes else {
                        return Err(format!("there is no skeleton s{}", beginning.body));
                    };
                    let histories = known(nodes, line.named('n')?)?;
                    head.insert(state, histories).is_none()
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
