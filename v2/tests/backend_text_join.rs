//! Differential and storage witnesses for the native lowering of interpolation.
use villanelle_v2::{
    check,
    codegen::run_native_counted,
    differential::{self, Verdict},
    host::Script,
    script,
};

const EXAMPLES: &str = r#"
struct named {value : string}

control limits(a : i8, b : i16, c : i32, d : i64, e : u8, f : u16, g : u32, h : u64, n : usize)
    ■ { result {joined : string} }
⊤ ▷ ■ result {$text_join(a, "/", b, "/", c, "/", d, "/", e, "/", f, "/", g, "/", h, "/", n)}

control reuse(input : string, number : i64) ■ { result {joined : string, original : string} }
⊤ ▷ first : string := trim(input)
⊤ ▷ joined : string := $text_join(first, "<nul>", number, first, $text_join("✓", number))
⊤ ▷ ■ result {joined, first}

control moves(input : string) ■ { result {joined : string} }
⊤ ▷ s : string := trim(input)
⊤ ▷ ■ result {$text_join(s, len([s]))}

control projection(input : string) ■ { result {joined : string} }
⊤ ▷ ■ result {$text_join(named {trim(input)}.value, "!")}

control empty() ■ { result {joined : string} }
⊤ ▷ ■ result {$text_join()}

control pair(a : string, b : string) ■ { result {joined : string} }
⊤ ▷ ■ result {$text_join(a, b)}

control limit() ■ { result {joined : string} }
⊤ ▷ ■ result {$text_join(usize.max)}

//! run limits(-128, -32768, -2147483648, -9223372036854775808, 255, 65535, 4294967295, 18446744073709551615, 4294967295) => done result {"-128/-32768/-2147483648/-9223372036854775808/255/65535/4294967295/18446744073709551615/4294967295"}
//! run limits(0, -1, 10, 9223372036854775807, 0, 0, 10, 0, 0) => done result {"0/-1/10/9223372036854775807/0/0/10/0/0"}
//! run reuse("  a<nul>λ  ", -7) => done result {"a<nul>λ<nul>-7a<nul>λ✓-7", "a<nul>λ"}
//! run moves("  owned  ") => done result {"owned1"}
//! run projection("  café  ") => done result {"café!"}
//! run empty() capacity 0 => done result {""}
//! run pair("", "") capacity 0 => done result {""}
//! run pair("é", "x") capacity 3 => done result {"éx"}
//! run pair("é", "x") capacity 2 => exhausted
"#;

#[test]
fn joins_decimal_limits_exact_bytes_and_live_owners_once() {
    let source = EXAMPLES.replace("<nul>", "\0");
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (9, 9));
    let (typed, runs) = script::native_runs(&source).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();

    for bits in [32, 64] {
        let expected = runs
            .iter()
            .map(|spec| {
                let comparison = differential::compare(
                    &typed,
                    &spec.entry,
                    spec.arguments.clone(),
                    &mut Script::default(),
                    &spec.config(bits),
                );
                assert_eq!(comparison.verdict, Verdict::Same);
                (comparison.oracle.end.to_string(), comparison.oracle.trace)
            })
            .collect::<Vec<_>>();
        for opt in [0, 2] {
            let batch = run_native_counted(&typed, &runs, bits, opt).unwrap();
            let got = batch
                .runs
                .into_iter()
                .map(|(end, trace)| (end.to_string(), trace))
                .collect::<Vec<_>>();
            assert_eq!(got, expected, "usize {bits} -O{opt}");
            let mut limit = runs.iter().find(|r| r.entry == "empty").unwrap().clone();
            limit.entry = "limit".into();
            limit.capacity = None;
            let single = run_native_counted(&typed, &[limit.clone()], bits, opt).unwrap();
            assert_eq!(single.allocations, 1, "decimal scratch is on the stack");
            let max = if bits == 32 {
                u64::from(u32::MAX)
            } else {
                u64::MAX
            };
            assert_eq!(
                single.runs[0].0.to_string(),
                format!("done result {{\"{max}\"}}")
            );
            limit.refusal = Some(1);
            let refused = run_native_counted(&typed, &[limit], bits, opt).unwrap();
            assert_eq!(refused.runs[0].0.to_string(), "exhausted");
        }
    }
}
