//! Established string values across Rails, core, both semantics and the native ABI.
use std::{fmt::Write as _, fs, process::Command};

use villanelle_v2::{
    check, codegen,
    differential::{self, Verdict},
    host::Script,
    script, surface, syntax, text,
};

// In unsigned UTF-8 byte order. The private-use and supplementary entries differ
// in UTF-16 code-unit order. The decomposed and precomposed forms remain distinct.
const KEYS: &[&str] = &[
    "", "\0", "\0x", "A", "a", "a\0", "a\0a", "a\0z", "a//", "a{", "e\u{301}", "z", "é", "中",
    "\u{e000}", "𐀀", "😀", "😀a", "😁",
];

fn literal(s: &str) -> String {
    format!("\"{}\"", syntax::escape_string(s))
}

fn program() -> String {
    let words: Vec<_> = KEYS.iter().rev().map(|k| literal(k)).collect();
    format!(
        "pub control inspect(value: &string, other: &string) ■ seen {{bytes: usize, equal: bool, duplicate: string}}
│ ■ seen {{len(value), value = other, clone(value)}}
╵

control observe(value: string, other: string) ■ seen {{bytes: usize, equal: bool, duplicate: string}}
│ forward inspect(value, other)
╵

pub control ranked() ■ built {{entries: string ⇀ usize}}
│ words: [string] := [{}]
│ ~table: string ⇀ usize := ∅
│ ∀ word ∈ words
│ ║ Δ table.insert(clone(word), len(word)): inserted │ replaced {{previous}}
│ Δ table.insert({}, 77): inserted │ replaced {{old}}
│ ■ built {{table}}
╵\n",
        words.join(", "),
        literal("a\0z")
    )
}

fn directives() -> String {
    let mut source = String::new();
    for (index, key) in KEYS.iter().enumerate() {
        for other in [*key, KEYS[(index + 1) % KEYS.len()]] {
            let key_text = literal(key);
            writeln!(
                source,
                "//! run observe({key_text}, {}) => done seen {{{}, {}, {key_text}}}",
                literal(other),
                key.len(),
                *key == other
            )
            .unwrap();
        }
    }
    let entries: Vec<_> = KEYS
        .iter()
        .map(|k| {
            let marker = if *k == "a\0z" { 77 } else { k.len() };
            format!("{} ↦ {marker}", literal(k))
        })
        .collect();
    writeln!(
        source,
        "//! run ranked() => done built {{{{{}}}}}",
        entries.join(", ")
    )
    .unwrap();
    source
}

#[test]
fn string_values_survive_formatting_and_core_printing_with_their_original_bytes() {
    let source = program();
    let formatted = surface::format(&source).unwrap();
    let core = surface::elaborate(&source).unwrap().print();
    assert_eq!(surface::elaborate(&formatted).unwrap().print(), core);
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(text::parse(&core).unwrap().print(), core);
    let observations = directives();
    for rails in [&source, &formatted] {
        let report = script::check_surface(&format!("{rails}\n{observations}"));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(
            (report.runs, report.compared),
            (2 * KEYS.len() + 1, 2 * KEYS.len() + 1)
        );
    }
    let text = format!("{core}\n{observations}");
    let report = script::check(&text);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let (typed, runs) = script::native_runs(&text).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    assert_eq!(runs.len(), 2 * KEYS.len() + 1);
    for bits in [32, 64] {
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(actual.len(), runs.len());
            for (spec, (end, trace)) in runs.iter().zip(actual) {
                let both = differential::compare(
                    &typed,
                    &spec.entry,
                    spec.arguments.clone(),
                    &mut Script::default(),
                    &spec.config(bits),
                );
                assert_eq!(both.verdict, Verdict::Same);
                assert_eq!(
                    end.to_string(),
                    both.oracle.end.to_string(),
                    "{} {bits}/O{opt}",
                    spec.entry
                );
                assert_eq!(trace, both.oracle.trace);
            }
        }
    }
}

#[test]
fn accepted_literal_spellings_round_trip_to_the_same_value() {
    for (spelling, value) in [
        (r#""a\"b\\c\t\r\n\{\}""#, "a\"b\\c\t\r\n{}"),
        ("\"a\0😀e\u{301}\"", "a\0😀e\u{301}"),
        (r#""┄ // ; │ {}""#, "┄ // ; │ {}"),
    ] {
        let rails = format!("control sample() ■ got {{s: string}}\n│ ■ got {{{spelling}}}\n╵\n");
        let observation = format!("//! run sample() => done got {{{}}}\n", literal(value));
        for surface_source in [rails.clone(), surface::format(&rails).unwrap()] {
            let report = script::check_surface(&format!("{surface_source}{observation}"));
            assert!(report.failures.is_empty(), "{:?}", report.failures);
            assert_eq!((report.runs, report.compared), (1, 1));
            let printed = surface::elaborate(&surface_source).unwrap().print();
            let reread = text::parse(&printed).unwrap().print();
            assert_eq!(printed, reread);
            let report = script::check(&format!("{reread}{observation}"));
            assert!(report.failures.is_empty(), "{:?}", report.failures);
            assert_eq!((report.runs, report.compared), (1, 1));
        }
    }
}

const DRIVER: &str = r#"
#include "strings.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static const struct { const char *data; size_t len; } samples[] = { KEY_BYTES };

int main(void) {
    size_t count = sizeof samples / sizeof samples[0];
    for (size_t i = 0; i < count; ++i) {
        size_t n = samples[i].len;
        for (size_t j = 0; j < count; ++j) {
            char *owned = malloc(n + 1);
            assert(owned);
            memcpy(owned, samples[i].data, n);
            owned[n] = '\0';
            vn2_string value = {owned, n, n + 1};
            vn2_string other = {samples[j].data, samples[j].len, 0}, copy = {0};
            ABI_USIZE bytes = 0;
            uint8_t equal = 2;
            assert(vn2_call_inspect(&value, &other, &bytes, &equal, &copy) == VN2_INSPECT_SEEN);
            assert(bytes == n && equal == (i == j) && copy.len == n);
            assert(value.data == owned && value.len == n && value.cap == n + 1);
            assert(!memcmp(owned, samples[i].data, n));
            if (n) assert(copy.cap >= n && copy.data != owned);
            free(owned);
            if (n) assert(!memcmp(copy.data, samples[i].data, n));
            if (copy.cap) free((void *)copy.data);
        }
    }
    vn2_map table = {0};
    assert(vn2_call_ranked(&table) == VN2_RANKED_BUILT);
    assert(table.len == count);
    for (size_t i = 0; i < count; ++i) {
        const vn2_map_string_usize_entry *p = vn2_map_string_usize_entry_at(&table, i);
        assert(p && p->key.len == samples[i].len);
        if (p->key.len) assert(!memcmp(p->key.data, samples[i].data, p->key.len));
        assert(p->value == (i == REPLACED_INDEX ? 77 : samples[i].len));
    }
    vn2_map_string_usize_drop(&table);
}
"#;

#[test]
fn native_abi_uses_original_bytes_for_owned_clones_equality_and_sorted_map_keys() {
    let typed = villanelle_v2::load_surface(&program()).unwrap();
    let samples: Vec<_> = KEYS
        .iter()
        .map(|s| {
            let escaped: String = s.bytes().map(|b| format!("\\x{b:02x}")).collect();
            format!("{{\"{escaped}\", {}}}", s.len())
        })
        .collect();
    let updated = KEYS.iter().position(|k| *k == "a\0z").unwrap();
    let host = DRIVER
        .replace("KEY_BYTES", &samples.join(",\n"))
        .replace("REPLACED_INDEX", &updated.to_string());
    let dir = std::env::temp_dir().join(format!("vn2_string_values_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for bits in [32, 64] {
        fs::write(
            dir.join("strings.ll"),
            codegen::emit_llvm(&typed, bits).unwrap(),
        )
        .unwrap();
        fs::write(dir.join("strings.h"), codegen::emit_c_header(&typed, bits)).unwrap();
        fs::write(
            dir.join("host.c"),
            host.replace("ABI_USIZE", &format!("uint{bits}_t")),
        )
        .unwrap();
        for opt in ["-O0", "-O2"] {
            let compiled = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Werror",
                    "-Wno-override-module",
                    "strings.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .unwrap();
            assert!(
                compiled.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&compiled.stderr)
            );
            let run = Command::new(dir.join("host")).output().unwrap();
            assert!(
                run.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn existing_settings_trim_rejects_surrounding_unicode_whitespace() {
    // The maintained settings host returns text.trim().to_owned(); the corpus
    // accepts exactly nonempty keys that compare equal to the trimmed string.
    let mut rails = String::from(
        "pub control validate(key: string) ■ checked {text: string, valid: bool}\n│ result: string := key.trim()\n│ ■ checked {result, key ≠ \"\" ∧ key = result}\n╵\n",
    );
    let mut cases = vec![
        String::new(),
        "key".into(),
        "中\u{301}😀".into(),
        "a\0b".into(),
    ];
    // form feed and NBSP are the two minimal regressions, followed by every
    // scalar in the runtime's existing Unicode whitespace predicate.
    for ch in char::from_u32(0)
        .into_iter()
        .chain((1..=0x10ffff).filter_map(char::from_u32))
        .filter(|ch| ch.is_whitespace())
    {
        cases.push(format!("{ch}key"));
        cases.push(format!("key{ch}"));
        cases.push(format!("a{ch}b"));
    }
    for ch in ['\u{180e}', '\u{200b}', '\u{feff}', '\u{3001}'] {
        cases.push(format!("{ch}key{ch}"));
    }
    let mut observations = String::new();
    for input in &cases {
        let trimmed = input.trim();
        writeln!(
            observations,
            "//! run validate({}) => done checked {{{}, {}}}",
            literal(input),
            literal(trimmed),
            !input.is_empty() && trimmed == input
        )
        .unwrap();
    }
    let core = surface::elaborate(&rails).unwrap().print();
    rails.push_str(&observations);
    let interpreted = script::check_surface(&rails);
    assert!(
        interpreted.failures.is_empty(),
        "{:?}",
        interpreted.failures
    );
    assert_eq!(
        (interpreted.runs, interpreted.compared),
        (cases.len(), cases.len())
    );
    let (typed, runs) = script::native_runs(&format!("{core}\n{observations}")).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), cases.len());
            for (input, (end, trace)) in cases.iter().zip(results) {
                let both = differential::compare(
                    &typed,
                    "validate",
                    vec![villanelle_v2::oracle::Value::String(input.clone())],
                    &mut Script::default(),
                    &runs[0].config(bits),
                );
                assert_eq!(both.verdict, Verdict::Same);
                assert_eq!(
                    end.to_string(),
                    both.oracle.end.to_string(),
                    "input {input:?}, usize {bits} -O{opt}"
                );
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn rails_copy_field_keeps_its_name_in_printed_core() {
    let source = "control named() ■ got {copy: string}\n│ ■ got {\"x\"}\n╵\n";
    let printed = surface::elaborate(source).unwrap().print();
    assert_eq!(text::parse(&printed).unwrap().print(), printed);
}
