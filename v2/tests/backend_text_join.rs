//! Differential and storage witnesses for the native lowering of interpolation.
use std::process::Command;
use villanelle_v2::{
    check,
    codegen::{emit_c_header, emit_llvm, run_native_counted},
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
            let single =
                run_native_counted(&typed, std::slice::from_ref(&limit), bits, opt).unwrap();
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
            limit.refusal = Some(0);
            let refused = run_native_counted(&typed, &[limit], bits, opt).unwrap();
            assert_eq!(refused.runs[0].0.to_string(), "exhausted");
        }
    }
}

#[test]
fn evaluates_operands_once_in_source_order_and_checks_native_length_limits() {
    let source = "
control ordered(a : &string, b : &string, c : &string) ■ { result {joined : string} }
⊤ ▷ ■ result {$text_join(trim(a), len(trim(b)), trim(c))}
";
    let typed = villanelle_v2::load(source).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_text_order_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let host = r#"
#include "join.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

static unsigned requests;
void *observed_malloc(size_t size) {
    // Each trim and then the whole result, including each trailing NUL.
    static const size_t sizes[] = {2, 3, 4, 6};
    assert(requests < 4 && size == sizes[requests]);
    ++requests;
    return malloc(size);
}

extern void check_join_size(int);
int main(int argc, char **argv) {
    if (argc == 2) {
        check_join_size(atoi(argv[1]));
        return 0;
    }
    const vn2_string a = {" a ",3,0}, b = {"bc",2,0}, c = {"def",3,0};
    vn2_string result = {0};
    assert(vn2_call_ordered(&a, &b, &c, &result) == VN2_ORDERED_RESULT);
    assert(requests == 4 && result.len == 5 && result.cap == 6);
    assert(!memcmp(result.data, "a2def", 6));
    free((void *)result.data);
    return 0;
}
"#;
    std::fs::write(dir.join("host.c"), host).unwrap();
    for bits in [32, 64] {
        let header = emit_c_header(&typed, bits);
        std::fs::write(dir.join("join.h"), header).unwrap();
        let mut ir = emit_llvm(&typed, bits)
            .unwrap()
            .replace("@malloc(", "@observed_malloc(");
        // Probe the same checked arithmetic used for each segment and the
        // terminating byte, without constructing an invalid input descriptor.
        ir.push_str(&format!(
            r#"
define void @check_join_size(i32 %mode) {{
entry:
  %overflow = icmp eq i32 %mode, 2
  %add = select i1 %overflow, i{bits} 2, i{bits} 1
  %total = call fastcc i{bits} @vn2_text_add(i{bits} -2, i{bits} %add)
  %terminate = icmp eq i32 %mode, 3
  br i1 %terminate, label %buffer, label %done
buffer:
  %buf = call fastcc %vn2.string @vn2_text_buffer(i{bits} %total)
  br label %done
done:
  ret void
}}
"#
        ));
        std::fs::write(dir.join("join.ll"), ir).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "join.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let exe = dir.join("host");
            assert!(
                Command::new(&exe).status().unwrap().success(),
                "usize {bits} {opt} operand order"
            );
            assert!(
                Command::new(&exe).arg("1").status().unwrap().success(),
                "last representable sum"
            );
            for mode in ["2", "3"] {
                use std::os::unix::process::ExitStatusExt;
                let status = Command::new(&exe).arg(mode).status().unwrap();
                // llvm.trap, not the allocator or a failed C assertion.
                assert!(
                    matches!(status.signal(), Some(4 | 5)),
                    "usize {bits} {opt} mode {mode}: {status}"
                );
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
