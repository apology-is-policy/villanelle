//! The C header defines a type before the struct that holds it by value
//! (review RB32).
use std::process::Command;

use villanelle_v2::{
    check,
    codegen::{emit_c_header, emit_llvm},
    script,
};

// The structs are declared before the variant and the outcome they hold.
const HELD: &str = "
struct holder {kind : choice, n : u8}
struct record {last : outcome⟨verdict⟩, inner : holder}
variant choice {none {} │ some {x : u64}}
outcome verdict {kept {code : u32} │ dropped {}}

control held(h : &holder) ■ { some {x : u64, n : u8} │ none {n : u8} }
    ⊤ ▷ d : Δ choice(&h.kind) ▸ none {} │ some {x}
    d.some ▷ ■ some {x, h.n}
    d.none ▷ ■ none {h.n}

control wrap(x : u64, n : u8) ■ { made {h : holder} }
    ⊤ ▷ ■ made {holder {choice.some {x}, n}}

control inner_of(r : &record) ■ { some {x : u64, n : u8} │ none {n : u8} }
    ⊤ ▷ d : Δ held(&r.inner) ▸ some {x, n} │ none {m}
    d.some ▷ ■ some {x, n}
    d.none ▷ ■ none {m}

control counted(m : &u8 ⇀ holder) ■ { done {n : u64} }
    ⊤ ▷ ■ done {u64(len(m))}

control round(x : u64, n : u8) ■ { some {x : u64, n : u8} │ none {n : u8} }
    ⊤ ▷ w : Δ wrap(x, n) ▸ made {h}
    ⊤ ▷ d : Δ held(&h) ▸ some {y, m} │ none {k}
    d.some ▷ ■ some {y, m}
    d.none ▷ ■ none {k}

//! run round(42, 7) => done some {42, 7}
";

// A host makes each struct, with the variant and the outcome in it, and
// reads what the module wrote into one. The entry of a map holds a struct by
// value too, and the header defines it after the struct.
const HOST: &str = r#"
#include "held.h"
#include <assert.h>

int main(void) {
    vn2_struct_holder made;
    assert(vn2_call_wrap(42, 7, &made) == VN2_WRAP_MADE);
    assert(made.kind.tag == 1 && made.kind.payload[0] == 42 && made.n == 7);
    uint64_t x = 0;
    uint8_t n = 0, m = 0;
    assert(vn2_call_held(&made, &x, &n, &m) == VN2_HELD_SOME && x == 42 && n == 7);
    vn2_struct_holder none = {{0, {0}}, 9};
    assert(vn2_call_held(&none, &x, &n, &m) == VN2_HELD_NONE && m == 9);
    vn2_struct_record record = {{1, {0}}, made};
    assert(sizeof(record.last) == 16 && sizeof(record) == 40);
    x = 0;
    assert(vn2_call_inner_of(&record, &x, &n, &m) == VN2_INNER_OF_SOME && x == 42);
    vn2_map_u8_holder_entry entries[2] = {{3, none}, {5, made}};
    vn2_map map = {entries, 2, 2};
    uint64_t count = 0;
    assert(vn2_call_counted(&map, &count) == VN2_COUNTED_DONE && count == 2);
    assert(vn2_map_u8_holder_entry_at(&map, 1)->value.kind.payload[0] == 42);
    return 0;
}
"#;

#[test]
fn a_struct_that_holds_a_variant_or_an_outcome_has_a_header_that_c_accepts_rb32() {
    let report = script::check(HELD);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let program = villanelle_v2::load(HELD).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_header_order_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), HOST).unwrap();
    for bits in [32, 64] {
        let header = emit_c_header(&program, bits);
        // Each definition stands before its first use.
        for (name, user) in [
            ("vn2_variant_choice", "vn2_struct_holder"),
            ("vn2_outcome_verdict", "vn2_struct_record"),
            ("vn2_struct_holder", "vn2_struct_record"),
            ("vn2_struct_holder", "vn2_map_u8_holder_entry"),
        ] {
            let defined = header.find(&format!("typedef struct {name} {{")).unwrap();
            let used = header.find(&format!("typedef struct {user} {{")).unwrap();
            assert!(defined < used, "{name} before {user}:\n{header}");
        }
        std::fs::write(dir.join("held.ll"), emit_llvm(&program, bits).unwrap()).unwrap();
        std::fs::write(dir.join("held.h"), header).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wall",
                    "-Werror",
                    "-Wno-override-module",
                    "held.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = Command::new(dir.join("host")).output().unwrap();
            assert!(
                run.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
