//! The maintained settings service uses the prelude's Unicode whitespace trim.
use std::fmt::Write as _;
use villanelle_v2::{
    check, codegen,
    differential::{self, Verdict},
    host::Script,
    script, surface, syntax,
};

fn literal(value: &str) -> String {
    format!("\"{}\"", syntax::escape_string(value))
}

#[test]
fn existing_settings_trim_rejects_surrounding_unicode_whitespace() {
    // The maintained settings host returns text.trim().to_owned(); the corpus
    // accepts exactly nonempty keys that compare equal to the trimmed string.
    let mut rails = String::from(
        "pub control validate(key: string) ■ checked {text: string, valid: bool}\n│ result: string := key.trim()\n│ valid: bool := key ≠ \"\" ∧ key = result\n│ ■ checked {result, valid}\n╵\n",
    );
    let mut cases = vec![
        "\u{a0}key".into(),
        "\u{c}".into(),
        String::new(),
        "key".into(),
        "中\u{301}😀".into(),
        "a\0b".into(),
    ];
    // form feed and NBSP are the two minimal regressions, followed by every
    // scalar in the runtime's existing Unicode whitespace predicate.
    for ch in (0..=0x10ffff)
        .filter_map(char::from_u32)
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
