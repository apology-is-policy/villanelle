//! Measure creating the peak population separately from retiring
//! the last names. Both windows finish with the same observations.
use super::{live, mix, timed, Cost, Input, Table};

fn window<T>(baseline: usize, measure: bool, f: impl FnOnce() -> T) -> (T, Cost) {
    if measure {
        timed(baseline, f)
    } else {
        (f(), Cost::default())
    }
}

fn run(input: &Input, measure: bool) -> Option<((u64, u64), Cost)> {
    let &[mode, phase] = input.words.as_slice() else {
        return None;
    };
    let high = input.stride;
    if high == 0 || high > input.n || phase > 1 {
        return None;
    }
    let baseline = live();
    let (built, build_cost) = window(baseline, measure && phase == 0, || {
        Table::seed(input.layout, input.n, 1, &input.names, mode)
    });
    let mut table = built?;
    let (reduced, retire_cost) = window(baseline, measure && phase == 1, || {
        table.reduce(input.n, high)
    });
    let mut digest = 0u64;
    for head in reduced? {
        if let Some((rank, tie, slot)) = head {
            digest = mix(digest, slot as u64 + 1);
            digest = mix(digest, rank.try_into().ok()?);
            digest = mix(digest, tie);
        } else {
            digest = mix(digest, 0);
        }
    }
    let cost = if phase == 0 { build_cost } else { retire_cost };
    Some(((digest, table.finish(&input.names)?), cost))
}

pub(super) fn one(input: &Input, full: bool) -> Option<((u64, u64), Cost)> {
    let baseline = live();
    let result = if full {
        let (observation, cost) = timed(baseline, || run(input, false).map(|r| r.0));
        (observation?, cost)
    } else {
        run(input, true)?
    };
    assert_eq!(live(), baseline);
    Some(result)
}
