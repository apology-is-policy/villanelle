//! [U10] by-value walks move each nested vector out of its source. The
//! explicit core reverses the outer vector onto a stack, then pops its
//! rows in their original order. The expected result visits the input rows.

use super::{Source, Walk};
use crate::rng::{Rng, mix};
use std::fmt::Write;

#[derive(Clone, Copy)]
pub(super) struct Owned {
    append: Option<u64>,
}

// The common walk driver accepts a stream of unsigned values for each input.
// A delimiter outside the drawn element range terminates each row, empty or full.
const END_ROW: u64 = 255;

pub(super) fn draw(seed: u64) -> Option<Walk> {
    let mut rng = Rng::new(mix(&[seed, 0x6f776e656477616c]));
    if !rng.chance(1, 16) {
        return None;
    }
    let element = *rng.pick(&["u8", "u16", "u32"]);
    let inferred = rng.chance(1, 2);
    let stop = rng.chance(1, 2).then(|| rng.below(2));
    let append = rng.chance(1, 2).then(|| 225 + rng.below(30));

    let row_count = 4 + rng.index(5);
    let interior = 1 + rng.index(row_count - 2);
    let mut data = Vec::new();
    for row in 0..row_count {
        // A stopping row leaves an unvisited suffix. A full walk must also
        // preserve an empty inner vector at the same position.
        let len = if row == interior {
            stop.unwrap_or(0)
        } else {
            2 + rng.below(4)
        };
        data.extend((0..len).map(|_| rng.below(224)));
        data.push(END_ROW);
    }
    let single = if rng.chance(1, 2) {
        vec![rng.below(224), END_ROW]
    } else {
        vec![END_ROW]
    };
    Some(Walk {
        element,
        source: Source::Owned(Owned { append }),
        inferred,
        stop,
        emits: Vec::new(),
        inputs: vec![vec![], single, data],
    })
}

fn rows(input: &[u64]) -> impl Iterator<Item = &[u64]> {
    input.split_inclusive(|&value| value == END_ROW).map(|row| {
        row.strip_suffix(&[END_ROW])
            .expect("each drawn row has a terminator")
    })
}

pub(super) fn arguments(input: &[u64]) -> String {
    format!("{:?}", rows(input).collect::<Vec<_>>())
}

impl Owned {
    pub(super) fn expected(self, walk: &Walk, input: &[u64]) -> String {
        let out: Vec<_> = rows(input)
            .take_while(|row| Some(row.len() as u64) != walk.stop)
            .map(|row| {
                let mut row = row.to_vec();
                row.extend(self.append);
                row
            })
            .collect();
        format!("done seen {{{out:?}}}")
    }

    pub(super) fn rails(self, walk: &Walk) -> String {
        let ty = walk.element;
        let contract = if walk.inferred {
            "auto".into()
        } else {
            format!("seen {{out: [[{ty}]]}}")
        };
        let mut source = format!(
            "control walk(rows: [[{ty}]]) ■ {contract}\n│ ~out: [[{ty}]] := []\n│ ∀ row ∈ ▾rows\n"
        );
        if let Some(len) = walk.stop {
            writeln!(source, "│ ║ ? len(row) = {len} → ■ seen {{out}}").unwrap();
        }
        let item = if let Some(marker) = self.append {
            writeln!(
                source,
                "│ ║ ~payload: [{ty}] := row\n│ ║ payload.push({marker})"
            )
            .unwrap();
            "payload"
        } else {
            "row"
        };
        writeln!(source, "│ ║ out.push({item})\n│ ■ seen {{out}}\n╵").unwrap();
        source
    }

    pub(super) fn reference(self, walk: &Walk) -> String {
        let ty = walk.element;
        let mut source = format!(
            "control walk(values : [[{ty}]])\n    ■ {{ seen {{out : [[{ty}]]}} }}\n    ⊤ ▷ ~rows : [[{ty}]] := values\n    ⊤ ▷ ~stack : [[{ty}]] := []\n    ⊤ ▷ ~out : [[{ty}]] := []\n"
        );
        source.push_str(
            "    ⊤ ▷ rev : ↻ reverse() {\n        ⊤ ▷ take : Δ pop(&~rows) ▸ item {bucket} │ empty {}\n        take.empty ▷ □ ready {}\n        ⊤ ▷ save : Δ push(&~stack, bucket) ▸ done {}\n        ⊤ ▷ ↑ reverse()\n    } ▸ ready {}\n",
        );
        source.push_str(
            "    ⊤ ▷ scan : ↻ visit() {\n        ⊤ ▷ last : Δ pop(&~stack) ▸ item {row} │ empty {}\n        last.empty ▷ ■ seen {out}\n",
        );
        if let Some(len) = walk.stop {
            writeln!(
                source,
                "        ⊤ ▷ early : ? len(row) = {len}\n        early.true ▷ ■ seen {{out}}"
            )
            .unwrap();
        }
        let item = if let Some(marker) = self.append {
            writeln!(source, "        ⊤ ▷ ~payload : [{ty}] := row\n        ⊤ ▷ write : Δ push(&~payload, {marker}) ▸ done {{}}").unwrap();
            "payload"
        } else {
            "row"
        };
        writeln!(
            source,
            "        ⊤ ▷ emit : Δ push(&~out, {item}) ▸ done {{}}\n        ⊤ ▷ ↑ visit()\n    }}"
        )
        .unwrap();
        source
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::Options;
    use crate::fuzz::rails_walks::{Counts, compare_walk};

    #[test]
    fn popping_the_drained_outer_vector_loses_its_rows() {
        let walk = Walk::draw(39).unwrap();
        assert!(matches!(walk.source, Source::Owned(_)));
        let options = Options::default();
        let directives = walk.directives(options.fuel);
        let reference = walk.reference().replace("pop(&~stack)", "pop(&~rows)");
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
        assert!(error.starts_with("explicit core loop("), "{error}");
        assert_eq!(counts.accepted_pairs, 1);
    }
}
