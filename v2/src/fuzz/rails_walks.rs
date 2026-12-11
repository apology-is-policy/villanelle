//! Seeded [U10] walks. The generated Rails and an independently written
//! core loop must both produce the observations calculated from the inputs.

use super::{Checked, Finding, FindingLanguage, Options, Report, checker, configs};
use crate::codegen::run_native_batch;
use crate::differential::{Verdict, compare};
use crate::host::Script;
use crate::rng::{Rng, mix};
use crate::{script, surface};
use std::fmt::Write;

mod iterators;
mod maps;
mod owned;
mod ranges;

#[derive(Clone, Copy)]
enum Emit {
    Element,
    Position,
    Add(u64),
}

impl Emit {
    fn expression(self, element: &str, position: &str) -> String {
        match self {
            Self::Element => format!("u64({element})"),
            Self::Position => format!("u64({position})"),
            Self::Add(by) => format!("u64({element}) +| {by}"),
        }
    }

    fn observe(self, element: u64, position: usize) -> u64 {
        match self {
            Self::Element => element,
            Self::Position => position as u64,
            Self::Add(by) => element.saturating_add(by),
        }
    }
}

#[derive(Clone, Copy)]
struct Vector {
    borrowed: bool,
    tail: bool,
    typed_tail: bool,
    indexed: bool,
}

#[derive(Clone, Copy)]
enum Source {
    Vector(Vector),
    Iterator(iterators::Cursor),
    Map(maps::Map),
    Owned(owned::Owned),
    Range(ranges::Range),
}

struct Walk {
    element: &'static str,
    source: Source,
    inferred: bool,
    stop: Option<u64>,
    emits: Vec<Emit>,
    inputs: Vec<Vec<u64>>,
}

impl Walk {
    fn draw(seed: u64) -> Option<Self> {
        let mut rng = Rng::new(mix(&[seed, 0x7261696c77616c6b]));
        if !rng.chance(1, 16) {
            return iterators::draw(seed)
                .or_else(|| ranges::draw(seed))
                .or_else(|| maps::draw(seed))
                .or_else(|| owned::draw(seed));
        }
        let element = *rng.pick(&["u8", "u16", "u32"]);
        let borrowed = rng.chance(1, 2);
        let tail = rng.chance(1, 2);
        let typed_tail = rng.chance(1, 2);
        let inferred = rng.chance(1, 2);
        let indexed = rng.chance(1, 2);
        let stop = rng.chance(1, 2).then(|| rng.below(32));
        let emits = (0..1 + rng.index(3))
            .map(|_| match rng.index(if indexed { 3 } else { 2 }) {
                0 => Emit::Element,
                1 => Emit::Add(rng.below(100) + 1),
                _ => Emit::Position,
            })
            .collect();
        let mut data: Vec<_> = (0..4 + rng.index(5)).map(|_| rng.below(200)).collect();
        if let Some(stop) = stop {
            let at = 2 + rng.index(data.len() - 3);
            data[at] = stop;
        }
        Some(Self {
            element,
            source: Source::Vector(Vector {
                borrowed,
                tail,
                typed_tail,
                indexed,
            }),
            inferred,
            stop,
            emits,
            inputs: vec![vec![], vec![rng.below(200)], data],
        })
    }

    fn expected(&self, input: &[u64]) -> String {
        let vector = match self.source {
            Source::Vector(vector) => vector,
            Source::Iterator(cursor) => return cursor.expected(self, input),
            Source::Map(map) => return map.expected(self, input),
            Source::Owned(owned) => return owned.expected(self, input),
            Source::Range(range) => return range.expected(input),
        };
        let mut out = Vec::new();
        for (i, &item) in input.iter().skip(usize::from(vector.tail)).enumerate() {
            if Some(item) == self.stop {
                break;
            }
            out.extend(self.emits.iter().map(|e| e.observe(item, i)));
        }
        format!("done seen {{{out:?}}}")
    }

    fn arguments(&self, input: &[u64]) -> String {
        match self.source {
            Source::Map(map) => map.arguments(input),
            Source::Owned(_) => owned::arguments(input),
            Source::Range(range) => range.arguments(input),
            Source::Vector(_) | Source::Iterator(_) => format!("{input:?}"),
        }
    }

    fn directives(&self, fuel: u64) -> String {
        let mut lines = String::new();
        for input in &self.inputs {
            writeln!(
                lines,
                "//! run walk({}) fuel {fuel} => {}",
                self.arguments(input),
                self.expected(input)
            )
            .unwrap();
        }
        lines
    }

    fn rails(&self) -> String {
        let vector = match self.source {
            Source::Vector(vector) => vector,
            Source::Iterator(cursor) => return cursor.rails(self),
            Source::Map(map) => return map.rails(self),
            Source::Owned(owned) => return owned.rails(self),
            Source::Range(range) => return range.rails(self),
        };
        let ty = self.element;
        let mode = if vector.borrowed { "&" } else { "" };
        let contract = if self.inferred {
            "auto"
        } else {
            "seen {out: [u64]}"
        };
        let mut source =
            format!("control walk(values: {mode}[{ty}]) ■ {contract}\n│ ~out: [u64] := []\n");
        let place = if vector.tail {
            source.push_str("│ ? len(values) = 0 → ■ seen {out}\n");
            let annotation = if vector.typed_tail {
                format!(": &[{ty}]")
            } else {
                String::new()
            };
            writeln!(source, "│ tail{annotation} := &values[1..len(values)]").unwrap();
            "tail"
        } else {
            "values"
        };
        let names = if vector.indexed { "i, item" } else { "item" };
        writeln!(source, "│ ∀ {names} ∈ {place}").unwrap();
        if let Some(stop) = self.stop {
            writeln!(source, "│ ║ ? item = {stop} → ■ seen {{out}}").unwrap();
        }
        for emit in &self.emits {
            writeln!(source, "│ ║ out.push({})", emit.expression("item", "i")).unwrap();
        }
        source.push_str("│ ■ seen {out}\n╵\n");
        source
    }

    fn reference(&self) -> String {
        let vector = match self.source {
            Source::Vector(vector) => vector,
            Source::Iterator(cursor) => return cursor.reference(self),
            Source::Map(map) => return map.reference(self),
            Source::Owned(owned) => return owned.reference(self),
            Source::Range(range) => return range.reference(self),
        };
        let start = usize::from(vector.tail);
        let mode = if vector.borrowed { "&" } else { "" };
        let mut source = format!(
            "control walk(values : {mode}[{}])\n    ■ {{ seen {{out : [u64]}} }}\n    ⊤ ▷ ~out : [u64] := []\n",
            self.element
        );
        if vector.tail {
            source.push_str("    ⊤ ▷ empty : ? len(values) = 0\n    empty.true ▷ ■ seen {out}\n");
        }
        writeln!(source, "    ⊤ ▷ scan : ↻ visit(at : usize := {start}) {{\n        ⊢ {start} ≤ at ∧ at ≤ len(values)").unwrap();
        source.push_str("        ⊤ ▷ end : ? at = len(values)\n        end.true ▷ ■ seen {out}\n");
        if let Some(stop) = self.stop {
            writeln!(
                source,
                "        ⊤ ▷ stop : ? values[at] = {stop}\n        stop.true ▷ ■ seen {{out}}"
            )
            .unwrap();
        }
        let position = if vector.tail { "at - 1" } else { "at" };
        for (site, emit) in self.emits.iter().enumerate() {
            writeln!(
                source,
                "        ⊤ ▷ add{site} : Δ push(&~out, {}) ▸ done {{}}",
                emit.expression("values[at]", position)
            )
            .unwrap();
        }
        source.push_str("        ⊤ ▷ ↑ visit(at + 1)\n    }\n");
        source
    }
}

/// The source that the ordinary slice-5 campaign tries for this seed, with
/// runnable expectations computed independently of the elaborator.
pub fn source(seed: u64, fuel: u64) -> Option<String> {
    let walk = Walk::draw(seed)?;
    Some(format!(
        "{}//! check\n{}",
        walk.rails(),
        walk.directives(fuel)
    ))
}

#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub programs: u64,
    pub iterator_programs: u64,
    pub map_programs: u64,
    pub owned_vector_programs: u64,
    pub owned_mutants: u64,
    pub owned_rejected: u64,
    pub owned_stuck_runs: u64,
    pub range_programs: u64,
    pub accepted_pairs: u64,
    /// One pair is the same input and width on the lowered and explicit core.
    pub compared_pairs: u64,
    /// Each compiled execution, counted at its optimization level and width.
    pub native_runs: u64,
}

pub(super) fn try_seed(seed: u64, options: &Options, report: &mut Report) {
    let Some(walk) = Walk::draw(seed) else { return };
    let directives = walk.directives(options.fuel);
    let rails = walk.rails();
    let reference = format!("{}{}", walk.reference(), directives);
    report.rails_walks.programs += 1;
    report.rails_walks.iterator_programs += u64::from(matches!(walk.source, Source::Iterator(_)));
    report.rails_walks.map_programs += u64::from(matches!(walk.source, Source::Map(_)));
    report.rails_walks.owned_vector_programs += u64::from(matches!(walk.source, Source::Owned(_)));
    report.rails_walks.range_programs += u64::from(matches!(walk.source, Source::Range(_)));
    if let Err(detail) = compare_walk(
        &walk,
        &rails,
        &directives,
        &reference,
        options,
        &mut report.rails_walks,
    ) {
        report.findings.push(Finding {
            seed,
            kind: "rails-walk",
            detail,
            program: format!("{rails}//! check\n{directives}"),
            reference_core: Some(reference),
            language: FindingLanguage::Rails,
        });
        return;
    }
    if options.mutants
        && options.checker
        && let Source::Owned(owned) = walk.source
    {
        owned.try_mutants(&walk, seed, options, report);
    }
}

fn compare_walk(
    walk: &Walk,
    rails: &str,
    directives: &str,
    reference: &str,
    options: &Options,
    counts: &mut Counts,
) -> Result<(), String> {
    let lowered = surface::elaborate_with_warnings(rails)
        .map_err(|error| error.to_string())?
        .closed_program()
        .map_err(|error| error.to_string())?
        .print();
    let lowered = format!("{lowered}\n{directives}");
    let mut checked = Vec::new();
    for (label, text) in [
        ("Rails walk", lowered.as_str()),
        ("explicit core loop", reference),
    ] {
        if options.checker {
            let result = checker(text, options.seconds);
            if !matches!(result, Checked::Accepted) {
                return Err(format!("{label}: {result:?}"));
            }
        }
        let model = script::native_runs(text).map_err(|error| format!("{label}: {error}"))?;
        if model.1.len() != walk.inputs.len() {
            return Err(format!(
                "{label}: {} runnable inputs for {} expected",
                model.1.len(),
                walk.inputs.len()
            ));
        }
        checked.push(model);
    }
    counts.accepted_pairs += u64::from(options.checker);
    for (bits, config) in configs(options.fuel) {
        for (i, input) in walk.inputs.iter().enumerate() {
            let expected = walk.expected(input);
            for ((program, specs), label) in
                checked.iter().zip(["Rails walk", "explicit core loop"])
            {
                let spec = &specs[i];
                let result = compare(
                    program,
                    &spec.entry,
                    spec.arguments.clone(),
                    &mut Script::default(),
                    &config,
                );
                if !matches!(result.verdict, Verdict::Same)
                    || result.oracle.end.to_string() != expected
                    || !result.oracle.trace.is_empty()
                {
                    return Err(format!(
                        "{label}({}), usize {bits}: expected {expected}, got {} with {:?}, {:?}",
                        walk.arguments(input),
                        result.oracle.end,
                        result.oracle.trace,
                        result.verdict
                    ));
                }
            }
            counts.compared_pairs += 1;
        }
        if options.native && options.checker {
            let (program, specs) = &checked[0];
            for level in [0, 2] {
                let results = run_native_batch(program, specs, bits, level)?;
                if results.len() != walk.inputs.len() {
                    return Err(format!(
                        "native usize {bits} -O{level}: {} results for {} inputs",
                        results.len(),
                        walk.inputs.len()
                    ));
                }
                for ((end, trace), input) in results.iter().zip(&walk.inputs) {
                    let expected = walk.expected(input);
                    if end.to_string() != expected || !trace.is_empty() {
                        return Err(format!(
                            "native({}) usize {bits} -O{level}: expected {expected}, got {end} with {trace:?}",
                            walk.arguments(input)
                        ));
                    }
                    counts.native_runs += 1;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_reference_loop_is_reported_even_when_the_rails_walk_is_right() {
        let walk = (1..=512)
            .filter_map(Walk::draw)
            .find(|walk| {
                matches!(walk.source, Source::Vector(vector) if !vector.tail)
                    && walk.stop.is_none()
                    && walk.emits.iter().any(|e| matches!(e, Emit::Element))
            })
            .expect("an entire vector walked without an early exit");
        let options = Options::default();
        let directives = walk.directives(options.fuel);
        let reference = walk.reference().replace("u64(values[at])", "u64(0)");
        let mut counts = Counts::default();
        let err = compare_walk(
            &walk,
            &walk.rails(),
            &directives,
            &format!("{reference}{directives}"),
            &options,
            &mut counts,
        )
        .unwrap_err();
        assert!(err.starts_with("explicit core loop("), "{err}");
        assert_eq!(counts.accepted_pairs, 1);
    }
    #[test]
    fn the_map_reference_must_visit_the_largest_key() {
        let walk = Walk::draw(116).unwrap();
        assert!(matches!(walk.source, Source::Map(_)));
        let options = Options::default();
        let directives = walk.directives(options.fuel);
        let reference = walk.reference().replace("k = 256", "k ≥ 255");
        let mut counts = Counts::default();
        let error = compare_walk(
            &walk,
            &walk.rails(),
            &directives,
            &format!("{reference}{directives}"),
            &options,
            &mut counts,
        )
        .unwrap_err();
        assert!(error.starts_with("explicit core loop({255 ↦"), "{error}");
        assert_eq!(counts.accepted_pairs, 1);
    }
}
