//! Text walks yield scalar values and optional byte positions in the
//! selected string. The reference visits every byte of the original owner.

use super::{Emit, Source, Walk};
use crate::rng::{Rng, mix};
use std::fmt::Write;

#[derive(Clone, Copy)]
pub(super) struct Text {
    borrowed: bool,
    indexed: bool,
    sliced: bool,
}

// Keep the two endpoint arguments alongside the scalar values of each input.
fn input(text: &str, from: usize, until: usize) -> Vec<u64> {
    let mut values = vec![from as u64, until as u64];
    values.extend(text.chars().map(u64::from));
    values
}

fn unpack(input: &[u64]) -> (String, usize, usize) {
    let string = input[2..]
        .iter()
        .map(|&code| char::from_u32(code as u32).expect("a drawn scalar"))
        .collect();
    (string, input[0] as usize, input[1] as usize)
}

pub(super) fn draw(seed: u64) -> Option<Walk> {
    let mut rng = Rng::new(mix(&[seed, 0x7465787477616c6b]));
    if !rng.chance(1, 16) {
        return None;
    }
    let text = Text {
        borrowed: rng.chance(1, 2),
        indexed: rng.chance(1, 2),
        sliced: rng.chance(1, 2),
    };
    let inferred = rng.chance(1, 2);
    let ascii = *rng.pick(&['A', 'z', '7']);
    let two = *rng.pick(&['é', 'ß', 'λ']);
    let three = *rng.pick(&['中', 'ᄀ', '€']);
    let four = *rng.pick(&['🙂', '🦊', '𐐷']);
    let mark = *rng.pick(&['\u{301}', '\u{308}']);
    let mut mixed = String::from(ascii);
    mixed.extend([two, mark, three, four]);
    for _ in 0..1 + rng.index(4) {
        mixed.push(*rng.pick(&[ascii, two, three, four, mark]));
    }
    let stop = rng
        .chance(1, 2)
        .then(|| u64::from(*rng.pick(&[mark, four])));
    let mut emits = vec![Emit::Element];
    if text.indexed {
        if rng.chance(1, 2) {
            emits.insert(0, Emit::Position);
        } else {
            emits.push(Emit::Position);
        }
    }
    if rng.chance(1, 2) {
        emits.push(Emit::Add(1 + rng.below(9)));
    }
    let mut inputs = vec![
        input("", 0, 0),
        input(&four.to_string(), 0, 4),
        input(&mixed, 0, mixed.len()),
    ];
    if text.sliced {
        let boundaries: Vec<_> = mixed.char_indices().map(|(byte, _)| byte).collect();
        let first = boundaries[1 + rng.index(2)];
        let last = boundaries[4 + rng.index(boundaries.len() - 4)];
        inputs.extend([
            input(&mixed, first, last),
            input(&mixed, last, last),
            input(&mixed, 2, last), // inside the first two-byte scalar
            input(&mixed, 0, 2),
            input(&mixed, last, first),
            input(&mixed, 0, mixed.len() + 1),
        ]);
    }
    Some(Walk {
        element: "u32",
        source: Source::Text(text),
        inferred,
        stop,
        emits,
        inputs,
    })
}

impl Text {
    pub(super) fn arguments(self, input: &[u64]) -> String {
        let (source, from, until) = unpack(input);
        let quoted = format!("\"{}\"", crate::syntax::escape_string(&source));
        if self.sliced {
            format!("{quoted}, {from}, {until}")
        } else {
            quoted
        }
    }

    pub(super) fn expected(self, walk: &Walk, input: &[u64]) -> String {
        let (source, from, until) = unpack(input);
        let part = if self.sliced {
            let Some(part) = source.get(from..until) else {
                return "done invalid {}".into();
            };
            part
        } else {
            &source
        };
        let mut out = Vec::new();
        for (byte, ch) in part.char_indices() {
            if Some(u64::from(ch)) == walk.stop {
                break;
            }
            out.extend(
                walk.emits
                    .iter()
                    .map(|emit| emit.observe(u64::from(ch), byte)),
            );
        }
        format!("done seen {{{out:?}}}")
    }

    pub(super) fn rails(self, walk: &Walk) -> String {
        let mode = if self.borrowed { "&" } else { "" };
        let bounds = if self.sliced {
            ", a: usize, b: usize"
        } else {
            ""
        };
        let contract = match (walk.inferred, self.sliced) {
            (true, _) => "auto",
            (false, true) => "seen {out: [u64]} │ invalid",
            (false, false) => "seen {out: [u64]}",
        };
        let mut source =
            format!("control walk(text: {mode}string{bounds}) ■ {contract}\n│ ~out: [u64] := []\n");
        let collection = if self.sliced {
            source.push_str("│ ? a > b ∨ b > len(text) → ■ invalid\n│ ? ¬is_scalar_boundary(text, a) ∨ ¬is_scalar_boundary(text, b) → ■ invalid\n");
            "text[a..b]"
        } else {
            "text"
        };
        let names = if self.indexed { "byte, item" } else { "item" };
        writeln!(source, "│ ∀ {names} ∈ {collection}").unwrap();
        if let Some(stop) = walk.stop {
            writeln!(source, "│ ║ ? item = {stop} → ■ seen {{out}}").unwrap();
        }
        for emit in &walk.emits {
            writeln!(source, "│ ║ out.push({})", emit.expression("item", "byte")).unwrap();
        }
        source.push_str("│ ■ seen {out}\n╵\n");
        source
    }

    pub(super) fn reference(self, walk: &Walk) -> String {
        let mode = if self.borrowed { "&" } else { "" };
        let bounds = if self.sliced {
            ", a : usize, b : usize"
        } else {
            ""
        };
        let invalid = if self.sliced { " │ invalid {}" } else { "" };
        let mut source = format!(
            "control walk(text : {mode}string{bounds}) ■ {{ seen {{out : [u64]}}{invalid} }}\n    ⊤ ▷ ~out : [u64] := []\n"
        );
        let (first, last, byte) = if self.sliced {
            source.push_str("    ⊤ ▷ bad : ? a > b ∨ b > len(text) ∨ ¬is_scalar_boundary(text, a) ∨ ¬is_scalar_boundary(text, b)\n    bad.true ▷ ■ invalid {}\n");
            ("a", "b", "at - a")
        } else {
            ("0", "len(text)", "at")
        };
        let lent = if self.borrowed { "text" } else { "&text" };
        writeln!(source, "    ⊤ ▷ scan : ↻ visit(at : usize := {first}) {{\n        ⊢ {first} ≤ at ∧ at ≤ {last}\n        ⊤ ▷ end : ? at ≥ {last}\n        end.true ▷ ■ seen {{out}}\n        ⊤ ▷ step : Δ $text_step({lent}, at) ▸ found {{item, next}} │ finished {{}}\n        step.finished ▷ ↑ visit(at + 1)").unwrap();
        if let Some(stop) = walk.stop {
            writeln!(
                source,
                "        ⊤ ▷ stop : ? item = {stop}\n        stop.true ▷ ■ seen {{out}}"
            )
            .unwrap();
        }
        for (i, emit) in walk.emits.iter().enumerate() {
            writeln!(
                source,
                "        ⊤ ▷ add{i} : Δ push(&~out, {}) ▸ done {{}}",
                emit.expression("item", byte)
            )
            .unwrap();
        }
        source.push_str("        ⊤ ▷ ↑ visit(at + 1)\n    }\n");
        source
    }
}
