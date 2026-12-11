//! [U10] integer ranges. The input pair stores offsets from the chosen
//! base so the same campaign can exercise i64.min and u64.max exactly.

use super::{Source, Walk};
use crate::rng::{Rng, mix};

#[derive(Clone, Copy)]
pub(super) struct Range {
    base: i128,
    change_bound: bool,
    exit_early: bool,
    emit_successor: bool,
}

pub(super) fn draw(seed: u64) -> Option<Walk> {
    let mut rng = Rng::new(mix(&[seed, 0x72616e676577616c]));
    if !rng.chance(1, 16) {
        return None;
    }
    let &(element, min, max) = rng.pick(&[
        ("i8", i128::from(i8::MIN), i128::from(i8::MAX)),
        ("u8", 0, i128::from(u8::MAX)),
        ("i64", i128::from(i64::MIN), i128::from(i64::MAX)),
        ("u64", 0, i128::from(u64::MAX)),
    ]);
    let span = 3 + rng.below(5);
    let base = match rng.index(4) {
        0 => min,
        1 => max - i128::from(span),
        2 if min < 0 => -2,
        _ => i128::from(rng.below(60)),
    };
    Some(Walk {
        element,
        source: Source::Range(Range {
            base,
            change_bound: rng.chance(1, 2),
            exit_early: rng.chance(1, 2),
            emit_successor: rng.chance(1, 2),
        }),
        inferred: rng.chance(1, 2),
        stop: None,
        emits: Vec::new(),
        inputs: vec![
            vec![0, 0],
            vec![span, 1],
            vec![span - 1, span],
            vec![0, span],
        ],
    })
}

impl Range {
    fn bounds(self, input: &[u64]) -> (i128, i128) {
        (
            self.base + i128::from(input[0]),
            self.base + i128::from(input[1]),
        )
    }

    pub(super) fn arguments(self, input: &[u64]) -> String {
        let (low, high) = self.bounds(input);
        format!("{low}, {high}")
    }

    pub(super) fn expected(self, input: &[u64]) -> String {
        let (low, high) = self.bounds(input);
        let mut out = Vec::new();
        for item in low..high {
            if self.exit_early && item == low + 1 {
                break;
            }
            out.push(item);
            if self.emit_successor {
                out.push(item + 1);
            }
        }
        format!("done seen {{{out:?}}}")
    }

    pub(super) fn rails(self, walk: &Walk) -> String {
        let ty = walk.element;
        let contract = if walk.inferred {
            "auto".into()
        } else {
            format!("seen {{out: [{ty}]}}")
        };
        let mut source =
            format!("control walk(low: {ty}, high: {ty}) ■ {contract}\n│ ~out: [{ty}] := []\n");
        if self.change_bound {
            source.push_str("│ ~limit := high\n│ ∀ i ∈ low..limit\n│ ║ limit ← low\n");
        } else {
            source.push_str("│ ∀ i ∈ low..high\n");
        }
        if self.exit_early {
            source.push_str("│ ║ ? i = low +| 1 → ■ seen {out}\n");
        }
        source.push_str("│ ║ out.push(i)\n");
        if self.emit_successor {
            source.push_str("│ ║ out.push(i +| 1)\n");
        }
        source.push_str("│ ■ seen {out}\n╵\n");
        source
    }

    pub(super) fn reference(self, walk: &Walk) -> String {
        let ty = walk.element;
        let mut source = format!(
            "control walk(low : {ty}, high : {ty})\n    ■ {{ seen {{out : [{ty}]}} }}\n    ⊤ ▷ ~out : [{ty}] := []\n    ⊤ ▷ scan : ↻ visit(at : {ty} := low) {{\n        ⊢ low ≤ at\n        ⊤ ▷ end : ? at ≥ high\n        end.true ▷ ■ seen {{out}}\n"
        );
        if self.exit_early {
            source
                .push_str("        ⊤ ▷ stop : ? at = low +| 1\n        stop.true ▷ ■ seen {out}\n");
        }
        source.push_str("        ⊤ ▷ item : Δ push(&~out, at) ▸ done {}\n");
        if self.emit_successor {
            source.push_str("        ⊤ ▷ successor : Δ push(&~out, at +| 1) ▸ done {}\n");
        }
        source.push_str("        ⊤ ▷ ↑ visit(at + 1)\n    }\n");
        source
    }
}
