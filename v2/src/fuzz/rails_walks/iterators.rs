//! [U10], [U25]: `∀ item ∈ iter` over a declared view. A view with just
//! a shared source can be copied and walked twice. A view lending a log
//! exclusively moves; every successful `next` records the element even
//! when the body exits before emitting it.

use super::{Emit, Mutant, Site, Source, Walk};
use crate::fuzz::{Options, Report};
use crate::rng::{Rng, mix};
use std::fmt::Write;

#[derive(Clone, Copy)]
pub(super) struct Cursor {
    start: usize,
    reverse: bool,
    logs: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Misuse {
    ReuseCursor,
    ReadLog,
}

const SECOND_WALK: &str = "│ ∀ extra ∈ iter";
const READ_LOG: &str = "│ ║ out.push(u64(len(log)))";
const WRITE_LOG: &str = "│ │ it.seen.push(value)";

impl Misuse {
    fn expected(self) -> Mutant {
        let second_walk = Site {
            control: "walk",
            statement: Some(SECOND_WALK),
        };
        match self {
            Self::ReuseCursor => Mutant {
                kind: "rails-reuse-cursor",
                rejection: "O2",
                checker_site: second_walk,
                state: 2,
                clause: "E-Var",
                oracle_site: second_walk,
            },
            Self::ReadLog => Mutant {
                kind: "rails-read-iterator-log",
                rejection: "L3",
                checker_site: Site {
                    control: "walk",
                    statement: Some(READ_LOG),
                },
                state: 4,
                clause: "B1",
                // Reading log ends its exclusive tag. The next call that
                // writes through the cursor field is where execution gets stuck.
                oracle_site: Site {
                    control: "iterator⟨cursor⟩.next",
                    statement: Some(WRITE_LOG),
                },
            },
        }
    }
}

pub(super) fn draw(seed: u64) -> Option<Walk> {
    let mut rng = Rng::new(mix(&[seed, 0x6974657277616c6b]));
    if !rng.chance(1, 16) {
        return None;
    }
    let element = *rng.pick(&["u8", "u16", "u32"]);
    let cursor = Cursor {
        start: rng.index(4),
        reverse: rng.chance(1, 2),
        logs: rng.chance(1, 2),
    };
    let inferred = rng.chance(1, 2);
    let stop = rng.chance(1, 2).then(|| rng.below(32));
    let emits = (0..1 + rng.index(3))
        .map(|_| match rng.index(3) {
            0 => Emit::Element,
            1 => Emit::Add(rng.below(100) + 1),
            _ => Emit::Position,
        })
        .collect();
    let mut data: Vec<_> = (0..cursor.start + 4 + rng.index(5))
        .map(|_| 32 + rng.below(192))
        .collect();
    if let Some(stop) = stop {
        let step = cursor.start + 1 + rng.index(data.len() - cursor.start - 2);
        let at = if cursor.reverse {
            data.len() - 1 - step
        } else {
            step
        };
        data[at] = stop;
    }
    Some(Walk {
        element,
        source: Source::Iterator(cursor),
        inferred,
        stop,
        emits,
        inputs: vec![vec![], vec![rng.below(200)], data],
    })
}

impl Cursor {
    fn passes(self) -> usize {
        if self.logs { 1 } else { 2 }
    }

    fn result(self) -> &'static str {
        if self.logs { "out, log" } else { "out" }
    }

    pub(super) fn expected(self, walk: &Walk, input: &[u64]) -> String {
        let mut values = input.to_vec();
        if self.reverse {
            values.reverse();
        }
        let mut out = Vec::new();
        let mut log = Vec::new();
        'walk: for _ in 0..self.passes() {
            for (position, &item) in values.iter().skip(self.start).enumerate() {
                if self.logs {
                    log.push(item);
                }
                if Some(item) == walk.stop {
                    break 'walk;
                }
                out.extend(walk.emits.iter().map(|e| e.observe(item, position)));
            }
        }
        if self.logs {
            format!("done seen {{{out:?}, {log:?}}}")
        } else {
            format!("done seen {{{out:?}}}")
        }
    }

    pub(super) fn rails(self, walk: &Walk) -> String {
        self.render(walk, None)
    }

    fn render(self, walk: &Walk, misuse: Option<Misuse>) -> String {
        let ty = walk.element;
        let extra = if self.logs {
            format!(", seen: &~[{ty}]")
        } else {
            String::new()
        };
        let mut source = format!("view struct cursor {{source: &[{ty}], at: usize{extra}}}\n\n");
        writeln!(source, "implement iterator for cursor\n│ type item := {ty}").unwrap();
        writeln!(
            source,
            "│ control next(it: &~cursor) ■ found {{value: &{ty} ∈ it.*}} │ finished"
        )
        .unwrap();
        source.push_str("│ │ ? it.at ≥ len(it.source) → ■ finished\n");
        let at = if self.reverse {
            "len(it.source) - 1 - it.at"
        } else {
            "it.at"
        };
        writeln!(source, "│ │ value: &{ty} := it.source[{at}]").unwrap();
        if self.logs {
            writeln!(source, "{WRITE_LOG}").unwrap();
        }
        source.push_str("│ │ it.at ← it.at + 1\n│ │ ■ found {value}\n│ ╵\n╵\n\n");
        let result_type = if self.logs {
            format!("seen {{out: [u64], log: [{ty}]}}")
        } else {
            "seen {out: [u64]}".into()
        };
        let contract = if walk.inferred { "auto" } else { &result_type };
        writeln!(
            source,
            "control walk(values: &[{ty}]) ■ {contract}\n│ ~out: [u64] := []"
        )
        .unwrap();
        if self.logs {
            writeln!(
                source,
                "│ ~log: [{ty}] := []\n│ iter := cursor {{values, {}, ~log}}",
                self.start
            )
            .unwrap();
        } else {
            writeln!(source, "│ iter := cursor {{values, {}}}", self.start).unwrap();
        }
        let numbered = walk.emits.iter().any(|e| matches!(e, Emit::Position));
        for pass in 0..self.passes() {
            let item = format!("item{pass}");
            let position = format!("position{pass}");
            if numbered {
                writeln!(source, "│ ~{position}: usize := 0").unwrap();
            }
            writeln!(source, "│ ∀ {item} ∈ iter").unwrap();
            if misuse == Some(Misuse::ReadLog) {
                writeln!(source, "{READ_LOG}").unwrap();
            }
            if let Some(stop) = walk.stop {
                writeln!(
                    source,
                    "│ ║ ? {item} = {stop} → ■ seen {{{}}}",
                    self.result()
                )
                .unwrap();
            }
            for emit in &walk.emits {
                writeln!(
                    source,
                    "│ ║ out.push({})",
                    emit.expression(&item, &position)
                )
                .unwrap();
            }
            if numbered {
                writeln!(source, "│ ║ {position} ← {position} +| 1").unwrap();
            }
        }
        if misuse == Some(Misuse::ReuseCursor) {
            writeln!(source, "{SECOND_WALK}\n│ ║ out.push(u64(extra))").unwrap();
        }
        writeln!(source, "│ ■ seen {{{}}}\n╵", self.result()).unwrap();
        source
    }

    pub(super) fn try_mutants(
        self,
        walk: &Walk,
        seed: u64,
        options: &Options,
        report: &mut Report,
    ) {
        if !self.logs {
            return;
        }
        for (misuse, input) in [
            (Misuse::ReuseCursor, &walk.inputs[0]),
            (Misuse::ReadLog, &walk.inputs[2]),
        ] {
            let source = self.render(walk, Some(misuse));
            let counts = misuse.expected().try_source(
                seed,
                &source,
                &walk.arguments(input),
                options,
                report,
            );
            let total = match misuse {
                Misuse::ReuseCursor => &mut report.rails_walks.reused_cursors,
                Misuse::ReadLog => &mut report.rails_walks.read_logs,
            };
            total.programs += counts.programs;
            total.rejected += counts.rejected;
            total.stuck_runs += counts.stuck_runs;
        }
    }

    /// The reference has no view and calls no `next`. Its cursor starts at
    /// zero; it skips the initial positions in the loop and indexes the
    /// original input itself.
    pub(super) fn reference(self, walk: &Walk) -> String {
        let ty = walk.element;
        let log_field = if self.logs {
            format!(", log : [{ty}]")
        } else {
            String::new()
        };
        let mut source = format!(
            "control walk(values : &[{ty}])\n    ■ {{ seen {{out : [u64]{log_field}}} }}\n    ⊤ ▷ ~out : [u64] := []\n"
        );
        if self.logs {
            writeln!(source, "    ⊤ ▷ ~log : [{ty}] := []").unwrap();
        }
        for p in 0..self.passes() {
            writeln!(source, "    ⊤ ▷ scan{p} : ↻ visit{p}(i{p} : usize := 0) {{").unwrap();
            writeln!(source, "        ⊢ i{p} ≤ len(values)").unwrap();
            writeln!(source, "        ⊤ ▷ end{p} : ? i{p} = len(values)").unwrap();
            writeln!(source, "        end{p}.true ▷ □ finished").unwrap();
            if self.start != 0 {
                writeln!(source, "        ⊤ ▷ skip{p} : ? i{p} < {}", self.start).unwrap();
                writeln!(source, "        skip{p}.true ▷ ↑ visit{p}(i{p} + 1)").unwrap();
            }
            let at = if self.reverse {
                format!("len(values) - 1 - i{p}")
            } else {
                format!("i{p}")
            };
            let item = format!("value{p}");
            writeln!(source, "        ⊤ ▷ {item} : {ty} := values[{at}]").unwrap();
            if self.logs {
                writeln!(
                    source,
                    "        ⊤ ▷ save : Δ push(&~log, {item}) ▸ done {{}}"
                )
                .unwrap();
            }
            if let Some(stop) = walk.stop {
                writeln!(
                    source,
                    "        ⊤ ▷ stop{p} : ? {item} = {stop}\n        stop{p}.true ▷ ■ seen {{{}}}",
                    self.result()
                )
                .unwrap();
            }
            let position = format!("i{p} - {}", self.start);
            for (index, emit) in walk.emits.iter().enumerate() {
                writeln!(
                    source,
                    "        ⊤ ▷ add{p}_{index} : Δ push(&~out, {}) ▸ done {{}}",
                    emit.expression(&item, &position)
                )
                .unwrap();
            }
            writeln!(
                source,
                "        ⊤ ▷ ↑ visit{p}(i{p} + 1)\n    }} ▸ finished"
            )
            .unwrap();
        }
        writeln!(source, "    ⊤ ▷ ■ seen {{{}}}", self.result()).unwrap();
        source
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script;

    #[test]
    fn the_clause_at_another_statement_does_not_confirm_the_mutant() {
        let walk = Walk::draw(125).unwrap();
        let Source::Iterator(cursor) = walk.source else {
            panic!("seed 125 must draw its logged cursor")
        };
        // Require an existing statement in the right control but on the
        // wrong line. The checker and the oracle still reach the right clauses.
        for misuse in [Misuse::ReuseCursor, Misuse::ReadLog] {
            let source = cursor.render(&walk, Some(misuse));
            let (input, wrong_checker, wrong_oracle) = match misuse {
                Misuse::ReuseCursor => (&walk.inputs[0], "│ ∀ item0 ∈ iter", "│ ∀ item0 ∈ iter"),
                Misuse::ReadLog => (&walk.inputs[2], "│ ∀ item0 ∈ iter", "│ │ it.at ← it.at + 1"),
            };
            let mut expected = misuse.expected();
            expected.checker_site.statement = Some(wrong_checker);
            expected.oracle_site.statement = Some(wrong_oracle);
            let mut report = Report::default();
            let counts = expected.try_source(
                125,
                &source,
                &walk.arguments(input),
                &Options::default(),
                &mut report,
            );
            assert_eq!(
                (counts.programs, counts.rejected, counts.stuck_runs),
                (1, 0, 0)
            );
            assert_eq!(report.findings.len(), 1);
            let finding = &report.findings[0];
            assert_eq!(finding.seed, 125);
            assert_eq!(finding.kind, expected.kind);
            assert_eq!(finding.language, crate::fuzz::FindingLanguage::Rails);
            assert!(finding.detail.contains("usize 32") && finding.detail.contains("usize 64"));
            let replay = script::check_surface(&finding.program);
            assert_eq!(replay.runs, 2);
            assert!(replay.failures.is_empty(), "{:?}", replay.failures);
            assert!(replay.stuck_in.contains_key(expected.oracle_site.control));
        }
    }

    #[test]
    fn reading_the_log_on_the_last_item_needs_no_later_write() {
        let walk = Walk::draw(125).unwrap();
        let Source::Iterator(cursor) = walk.source else {
            panic!("seed 125 must draw its logged cursor")
        };
        let source = cursor.render(&walk, Some(Misuse::ReadLog));
        let input = vec![99; cursor.start + 1];
        // The extra output observes the single value already written by next.
        let mut out = vec![1];
        out.extend(walk.emits.iter().map(|emit| emit.observe(99, 0)));
        let replay = script::check_surface(&format!(
            "{source}//! run walk({input:?}) => done seen {{{out:?}, [99]}}\n"
        ));
        assert_eq!((replay.runs, replay.compared), (1, 1));
        assert!(replay.failures.is_empty(), "{:?}", replay.failures);
    }
}
