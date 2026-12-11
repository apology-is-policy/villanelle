//! [U10] walks map entries in key order. The input literal begins with the
//! largest and smallest keys. The explicit core program seeks each possible
//! byte key with `get`, independently of the Rails lowering through `entry_at`.

use super::{Emit, Source, Walk};
use crate::rng::{Rng, mix};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy)]
pub(super) struct Map {
    borrowed: bool,
    key_first: bool,
    offset: u8,
    stride: u8,
}

pub(super) fn draw(seed: u64) -> Option<Walk> {
    let mut rng = Rng::new(mix(&[seed, 0x6d617077616c6b]));
    if !rng.chance(1, 16) {
        return None;
    }
    let element = *rng.pick(&["u8", "u16", "u32"]);
    let map = Map {
        borrowed: rng.chance(1, 2),
        key_first: rng.chance(1, 2),
        offset: rng.below(256) as u8,
        stride: 1 + 2 * rng.below(128) as u8,
    };
    let inferred = rng.chance(1, 2);
    let stop = rng.chance(1, 2).then(|| rng.below(32));
    let mut emits = vec![if rng.chance(1, 2) {
        Emit::Element
    } else {
        Emit::Add(rng.below(100) + 1)
    }];
    if rng.chance(1, 2) {
        emits.push(Emit::Position);
    }
    // Some inputs cross the 64-entry leaf size. No representation is assumed.
    let len = if rng.chance(1, 4) {
        65 + rng.index(8)
    } else {
        4 + rng.index(7)
    };
    let mut values: Vec<_> = (0..len).map(|_| 32 + rng.below(192)).collect();
    if let Some(stop) = stop {
        // The first two keys are the endpoints. This leaves an entry on
        // either side of the one that exits, in the order of the traversal.
        values[2 + rng.index(len - 2)] = stop;
    }
    Some(Walk {
        element,
        source: Source::Map(map),
        inferred,
        stop,
        emits,
        inputs: vec![vec![], vec![32 + rng.below(192)], values],
    })
}

impl Map {
    fn entries(self, values: &[u64]) -> impl Iterator<Item = (u8, u64)> {
        // An odd stride permutes the byte domain. The endpoints have
        // already been written, and appear once even on a large map.
        let rest = (0..=u8::MAX)
            .map(move |i| self.offset.wrapping_add(i.wrapping_mul(self.stride)))
            .filter(|&key| key != 0 && key != u8::MAX);
        [u8::MAX, 0]
            .into_iter()
            .chain(rest)
            .zip(values.iter().copied())
    }

    pub(super) fn arguments(self, input: &[u64]) -> String {
        if input.is_empty() {
            return "∅".into();
        }
        let entries: Vec<_> = self
            .entries(input)
            .map(|(key, value)| format!("{key} ↦ {value}"))
            .collect();
        format!("{{{}}}", entries.join(", "))
    }

    pub(super) fn expected(self, walk: &Walk, input: &[u64]) -> String {
        let map: BTreeMap<_, _> = self.entries(input).collect();
        let mut out = Vec::new();
        for (i, (key, value)) in map.into_iter().enumerate() {
            if Some(value) == walk.stop {
                break;
            }
            if self.key_first {
                out.push(u64::from(key));
            }
            out.extend(walk.emits.iter().map(|emit| emit.observe(value, i)));
            if !self.key_first {
                out.push(u64::from(key));
            }
        }
        format!("done seen {{{out:?}}}")
    }

    fn observations(self, walk: &Walk) -> Vec<String> {
        let mut result: Vec<_> = walk
            .emits
            .iter()
            .map(|e| e.expression("value", "position"))
            .collect();
        let at = if self.key_first { 0 } else { result.len() };
        result.insert(at, "u64(key)".into());
        result
    }

    pub(super) fn rails(self, walk: &Walk) -> String {
        let mode = if self.borrowed { "&" } else { "" };
        let contract = if walk.inferred {
            "auto"
        } else {
            "seen {out: [u64]}"
        };
        let mut source = format!(
            "control walk(table: {mode}u8 ⇀ {}) ■ {contract}\n│ ~out: [u64] := []\n",
            walk.element
        );
        let numbered = walk.emits.iter().any(|e| matches!(e, Emit::Position));
        if numbered {
            source.push_str("│ ~position: usize := 0\n");
        }
        source.push_str("│ ∀ key, value ∈ table\n");
        if let Some(stop) = walk.stop {
            writeln!(source, "│ ║ ? value = {stop} → ■ seen {{out}}").unwrap();
        }
        for expr in self.observations(walk) {
            writeln!(source, "│ ║ out.push({expr})").unwrap();
        }
        if numbered {
            source.push_str("│ ║ position ← position +| 1\n");
        }
        source.push_str("│ ■ seen {out}\n╵\n");
        source
    }

    pub(super) fn reference(self, walk: &Walk) -> String {
        let mode = if self.borrowed { "&" } else { "" };
        let mut source = format!(
            "control walk(table : {mode}u8 ⇀ {})\n    ■ {{ seen {{out : [u64]}} }}\n    ⊤ ▷ ~out : [u64] := []\n",
            walk.element
        );
        let numbered = walk.emits.iter().any(|e| matches!(e, Emit::Position));
        if numbered {
            source.push_str("    ⊤ ▷ ~position : usize := 0\n");
        }
        source.push_str("    ⊤ ▷ scan : ↻ visit(k : u16 := 0) {\n        ⊢ k ≤ 256\n");
        source.push_str("        ⊤ ▷ end : ? k = 256\n        end.true ▷ ■ seen {out}\n");
        source.push_str("        ⊤ ▷ key : u8 := u8(k)\n");
        let table = if self.borrowed { "table" } else { "&table" };
        writeln!(
            source,
            "        ⊤ ▷ read : Δ get({table}, &key) ▸ found {{value}} │ missing {{}}"
        )
        .unwrap();
        source.push_str("        read.missing ▷ ↑ visit(k + 1)\n");
        if let Some(stop) = walk.stop {
            writeln!(
                source,
                "        ⊤ ▷ early : ? value = {stop}\n        early.true ▷ ■ seen {{out}}"
            )
            .unwrap();
        }
        for (i, expr) in self.observations(walk).iter().enumerate() {
            writeln!(
                source,
                "        ⊤ ▷ add{i} : Δ push(&~out, {expr}) ▸ done {{}}"
            )
            .unwrap();
        }
        if numbered {
            source.push_str("        ⊤ ▷ position ← position +| 1\n");
        }
        source.push_str("        ⊤ ▷ ↑ visit(k + 1)\n    }\n");
        source
    }
}
