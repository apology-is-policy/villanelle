//! What the documents under `docs/v2` say of themselves and of the crate, where
//! a program can hold it: the grammar of the core text form (oracle section 3),
//! and the table of findings (review section 9).

use std::collections::{BTreeMap, BTreeSet};
use villanelle_v2::text;

const ORACLE: &str = include_str!("../../docs/v2/oracle.md");
const REVIEW: &str = include_str!("../../docs/v2/review.md");
const TASK_REVIEW: &str = include_str!("../../docs/v2/task-review.md");
const READER: &str = include_str!("../src/text.rs");

/// The text between two marks, the first of which stands once in `of`.
fn between<'a>(of: &'a str, first: &str, last: &str) -> &'a str {
    assert_eq!(of.matches(first).count(), 1, "`{first}`");
    let (_, rest) = of.split_once(first).expect("the first mark");
    rest.split_once(last).expect("the last mark").0
}

fn text_form() -> &'static str {
    between(ORACLE, "\n## 3. The core text form\n", "\n## 4. ")
}

/// The words between double quotes in a line of the reader.
fn quoted(line: &str) -> impl Iterator<Item = &str> {
    line.split('"').skip(1).step_by(2)
}

#[test]
fn the_text_with_every_form_reads_and_so_does_its_print() {
    let source = between(text_form(), "```text core-form\n", "```");
    let read = |text: &str| text::parse(text).unwrap_or_else(|error| panic!("{error:?}\n{text}"));
    let first = read(source).print();
    assert_eq!(read(&first).print(), first);
    // The print keeps every statement.
    let statements = |text: &str| text.matches('▷').count();
    assert_eq!(statements(&first), statements(source));
}

#[test]
fn the_text_form_names_every_word_and_glyph_of_its_reader() {
    let grammar = between(text_form(), "```text\n", "```");
    let example = between(text_form(), "```text core-form\n", "```");
    let words = between(READER, "fn word(text: &str) -> Tok {", "\n}\n");
    let mut count = 0;
    for word in words
        .lines()
        .filter(|line| line.contains("=> Tok::"))
        .flat_map(quoted)
    {
        let stands = |text: &str| {
            text.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == word)
        };
        // The word is in the grammar, or in the table beside its glyph.
        assert!(
            stands(grammar) || text_form().contains(&format!("`{word}`")),
            "`{word}`"
        );
        count += 1;
    }
    // `top` and `retains` are no longer among them (RS74).
    assert_eq!(count, 41);
    // The words that are names wherever they do not stand in their place.
    let mut count = 0;
    for asked in ["at_word_and_name(\"", "eat_word(\""] {
        for (at, _) in READER.match_indices(asked) {
            let word = quoted(&READER[at..]).next().expect("a word");
            let mut words = grammar.split(|c: char| !c.is_alphanumeric());
            assert!(words.any(|w| w == word), "no `{word}` in the grammar");
            count += 1;
        }
    }
    // `policy`, `require` and `behavior` stand in two places each.
    assert_eq!(count, 10);
    let glyphs = between(
        READER,
        "let (tok, length) = match character {",
        "\n            };",
    );
    let mut count = 0;
    for glyph in glyphs.lines().filter_map(|line| {
        let (glyph, _) = line.trim().strip_prefix('\'')?.split_once('\'')?;
        glyph.chars().next().filter(|c| !c.is_ascii())
    }) {
        assert!(grammar.contains(glyph), "no `{glyph}` in the grammar");
        assert!(example.contains(glyph), "no `{glyph}` in the example");
        count += 1;
    }
    assert_eq!(count, 29);
}

/// The findings of a cell or a heading: `RS27 to RS67`, `RD4, RD5 and RD6`.
fn findings(of: &str) -> Vec<String> {
    let mut found: Vec<(String, u32)> = Vec::new();
    let mut range = false;
    for word in of.split([' ', ',']) {
        let word = word.trim_end_matches('.');
        if word == "to" {
            range = true;
            continue;
        }
        let Some((kind, number)) = word.split_at_checked(2) else {
            continue;
        };
        let (true, Ok(number)) = (kind.starts_with('R'), number.parse()) else {
            continue;
        };
        if range {
            let from = found.last().expect("a range has a start").1 + 1;
            found.extend((from..number).map(|n| (kind.to_string(), n)));
        }
        range = false;
        found.push((kind.to_string(), number));
    }
    found
        .into_iter()
        .map(|(kind, n)| format!("{kind}{n}"))
        .collect()
}

#[test]
fn every_finding_of_the_review_has_one_row_with_its_state() {
    let table = between(REVIEW, "\n| Finding | State |\n| --- | --- |\n", "\n\n");
    let mut rows = BTreeMap::new();
    for row in table.lines() {
        let cells: Vec<_> = row.splitn(3, '|').collect();
        let [_, names, state] = cells[..] else {
            panic!("{row}");
        };
        let names = findings(names);
        assert!(!names.is_empty(), "a row without a finding: {row}");
        for name in names {
            let earlier = rows.insert(name.clone(), state.trim());
            assert!(earlier.is_none(), "two rows for {name}");
        }
    }
    // `**RB4.` and `**RS28, RS31 and RS32.` begin the account of a finding.
    // Each finding has one, those of the task rules in a review of their own.
    let mut described = BTreeSet::new();
    for account in [REVIEW, TASK_REVIEW]
        .iter()
        .flat_map(|review| review.split("\n**R").skip(1))
    {
        let heading = account.split('.').next().expect("a heading");
        let heading = heading.lines().next().expect("a line");
        for name in findings(&format!("R{heading}")) {
            assert!(rows.contains_key(&name), "{name} has no row");
            assert!(described.insert(name.clone()), "two accounts of {name}");
        }
    }
    for name in rows.keys() {
        assert!(described.contains(name), "no account of {name}");
    }
    // A row says at its beginning whether the finding is open.
    for (name, state) in &rows {
        let said = ["Closed", "Found and closed", "Open", "Stands"];
        assert!(said.iter().any(|s| state.starts_with(s)), "{name}: {state}");
    }
}
