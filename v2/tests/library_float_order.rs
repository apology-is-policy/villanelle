//! The ordinary sorter and all three search queries use the float comparator.
#[path = "support/settings.rs"]
mod comparisons;

use std::fmt::Write;

const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/float_order.rails"
);
const SOURCE: &str = include_str!("library_support/float_order.rails");

// These indices are the specified total order, including both zeros and the NaN class.
const KEYS: [&str; 8] = ["-inf", "-3.0", "-0.0", "0.0", "1.5", "8.0", "inf", "NaN"];

struct Row {
    wide: usize,
    narrow: usize,
    id: usize,
}

impl Row {
    fn text(&self) -> String {
        format!(
            r#"row {{{}, {}, "id{}"}}"#,
            KEYS[self.wide], KEYS[self.narrow], self.id
        )
    }

    fn key(&self, wide: bool) -> usize {
        if wide { self.wide } else { self.narrow }
    }
}

fn display(rows: &[&Row]) -> String {
    let entries: Vec<_> = rows.iter().map(|r| r.text()).collect();
    format!("[{}]", entries.join(", "))
}

#[test]
fn sort_and_search_preserve_float_order_and_first_owner() {
    // The second run contains each key again, with another owned identity. The
    // narrow and wide columns put different owners in every equivalence class.
    let rows: Vec<_> = (0..64)
        .map(|id| Row {
            wide: (id % 32) / 4,
            narrow: 7 - (id % 32) / 4,
            id,
        })
        .collect();
    let input = display(&rows.iter().collect::<Vec<_>>());
    let mut cases = String::new();
    for wide in [false, true] {
        let mut sorted: Vec<_> = rows.iter().collect();
        sorted.sort_by_key(|r| r.key(wide));
        let ordered = display(&sorted);
        for (rank, key) in KEYS.iter().enumerate() {
            let first = rows.iter().find(|r| r.key(wide) == rank).unwrap().id;
            let lo = rank * 8;
            let hi = lo + 8;
            writeln!(cases, r#"//! run query({input}, {wide}, row {{{key}, {key}, "needle"}}) fuel 4000000 => done hit {{{ordered}, {lo}, {hi}, {lo}, "id{first}"}}"#).unwrap();
        }
        // A finite key absent between +0 and 1.5 selects the same insertion slot
        // in either precision.
        writeln!(cases, r#"//! run query({input}, {wide}, row {{1.0, 1.0, "missing"}}) fuel 4000000 => done miss {{{ordered}, 32, 32, 32}}"#).unwrap();
    }
    comparisons::check_native_cases(FILE, SOURCE, &cases, 18);
}
