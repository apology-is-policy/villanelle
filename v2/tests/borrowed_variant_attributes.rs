//! A parameter that borrows a variant or an outcome is `dereferenceable` for
//! its whole size, at the layout of the C header and of LLVM (oracle section
//! 16.638), as one that borrows a struct is (`borrowed_struct_attributes.rs`).
use std::process::Command;

use villanelle_v2::{
    check,
    codegen::{emit_c_header, emit_llvm},
    typed::Program,
};

const SHAPES: &str = "
struct wide {small : u8, name : string, ratio : f64}
variant unit {on {} │ off {}}
variant choice {none {} │ some {x : u64}}
variant heavy {tiny {b : u8} │ full {w : wide, n : u16} │ rows {r : [u32], last : bool}}
extern control probe(x : u32) ■ { hit {v : u64} │ miss {} }
extern control test(x : u32) ■ { yes {} │ no {} }

control read_unit(x : &unit) ■ { on {} │ off {} }
    ⊤ ▷ d : Δ unit(x) ▸ on {} │ off {}
    d.on ▷ ■ on {}
    d.off ▷ ■ off {}

control read_choice(x : &choice) ■ { done {v : u64} }
    ⊤ ▷ d : Δ choice(x) ▸ none {} │ some {n}
    d.none ▷ ■ done {0}
    d.some ▷ ■ done {n}

control read_heavy(x : &heavy) ■ { done {v : bool} }
    ⊤ ▷ d : Δ heavy(x) ▸ tiny {b} │ full {w, n} │ rows {r, last}
    d.tiny ▷ ■ done {b = 7}
    d.full ▷ ■ done {n = 9}
    d.rows ▷ ■ done {last}

control lend_hit(x : &outcome⟨probe⟩, n : u8) ■ { done {v : u8} }
    ⊤ ▷ ■ done {n}

control lend_test(x : &outcome⟨test⟩, n : u8) ■ { done {v : u8} }
    ⊤ ▷ ■ done {n}

control write_choice(x : &~choice, n : u64) ■ { done {} }
    ⊤ ▷ x ← choice.some {n}
    ⊤ ▷ ■ done {}
";

/// Each borrowed type: the control whose first parameter lends it, its type
/// in C, and its size and alignment at both widths.
const LENT: [(&str, &str, [usize; 2], usize); 5] = [
    ("read_unit", "int32_t", [4, 4], 4),
    ("read_choice", "vn2_variant_choice", [16, 16], 8),
    ("read_heavy", "vn2_variant_heavy", [48, 56], 8),
    ("lend_hit", "vn2_outcome_probe", [16, 16], 8),
    ("lend_test", "int32_t", [4, 4], 4),
];

/// The host prints what C takes each type for, and calls each control on a
/// value of its own. `heavy` is read at the last byte that it uses.
const HOST: &str = r#"
#include "shapes.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

int32_t vn2_ext_probe(uint32_t x, uint64_t *v) { *v = x; return 0; }
int32_t vn2_ext_test(uint32_t x) { return x != 0; }

#define SHAPE(name, type) printf(#name " %zu %zu\n", sizeof(type), _Alignof(type))

int main(void) {
    SHAPES
    int32_t off = 1;
    assert(vn2_call_read_unit(&off) == 1);
    vn2_variant_choice choice = {1, {41}};
    uint64_t v = 0;
    assert(vn2_call_read_choice(&choice, &v) == 0 && v == 41);
    assert(vn2_call_write_choice(&choice, 9) == 0);
    assert(vn2_call_read_choice(&choice, &v) == 0 && v == 9);
    choice.tag = 0;
    assert(vn2_call_read_choice(&choice, &v) == 0 && v == 0);
    struct { vn2_struct_wide w; uint16_t n; } full = {{1, {"a", 1, 0}, 2.5}, 9};
    vn2_variant_heavy heavy = {1, {0}};
    assert(sizeof full <= sizeof heavy.payload);
    memcpy(heavy.payload, &full, sizeof full);
    uint8_t is = 0;
    assert(vn2_call_read_heavy(&heavy, &is) == 0 && is == 1);
    vn2_outcome_probe hit = {0, {7}};
    int32_t yes = 0;
    assert(vn2_call_lend_hit(&hit, 5, &is) == 0 && is == 5);
    assert(vn2_call_lend_test(&yes, 6, &is) == 0 && is == 6);
}
"#;

/// The size that LLVM gives the type that the first parameter of `control`
/// lends, by a function added to the module.
fn sized(program: &Program, control: &str) -> String {
    use villanelle_v2::typed::Type;
    let found = &program.controls[program.control(control).unwrap()];
    let Type::Ref(_, lent) = &found.parameters[0].ty else {
        panic!("`{control}` lends nothing")
    };
    let ty = match &**lent {
        Type::Variant(id, _) if control == "read_unit" => {
            assert_eq!(program.variants[*id].name, "unit");
            "i32".to_string()
        }
        Type::Outcome(_, _) if control == "lend_test" => "i32".to_string(),
        Type::Variant(id, _) => format!("%vn2.variant.{id}"),
        Type::Outcome(id, _) => format!("%vn2.outcome.{id}"),
        other => panic!("`{control}` lends {other:?}"),
    };
    format!(
        "define i64 @size_{control}() {{\n  ret i64 ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to i64)\n}}\n"
    )
}

/// The first parameter of the function whose definition begins with `head`.
fn first<'a>(ir: &'a str, head: &str) -> &'a str {
    let line = ir.lines().find(|line| line.starts_with(head));
    let rest = &line.unwrap_or_else(|| panic!("{head}"))[head.len()..];
    &rest[..rest.find("%p0").unwrap() + 3]
}

#[test]
fn a_borrowed_variant_or_outcome_is_dereferenceable_for_its_size() {
    let program = villanelle_v2::load(SHAPES).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_borrowed_variant_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let shapes: String = LENT
        .iter()
        .map(|(name, ty, ..)| {
            format!(
                "SHAPE({name}, {ty}); extern uint64_t size_{name}(void); printf(\"%llu\\n\", (unsigned long long)size_{name}());\n    "
            )
        })
        .collect();
    std::fs::write(dir.join("host.c"), HOST.replace("SHAPES", &shapes)).unwrap();
    for (width, bits) in [32, 64].into_iter().enumerate() {
        let mut ir = emit_llvm(&program, bits).unwrap();
        for (name, _, size, align) in LENT {
            let expected = format!("ptr align {align} dereferenceable({}) %p0", size[width]);
            let entry = format!("define i32 @vn2_call_{name}(");
            assert_eq!(first(&ir, &entry), expected, "{name}, usize {bits}");
            let index = program.control(name).unwrap();
            let body = format!("define internal fastcc i32 @vn2_ctrl_{index}(");
            let kept = expected.replace("ptr ", "ptr noalias readonly ");
            assert_eq!(first(&ir, &body), kept, "{name}, usize {bits}");
        }
        // An exclusive borrow has them beside `noalias`.
        let index = program.control("write_choice").unwrap();
        assert_eq!(
            first(
                &ir,
                &format!("define internal fastcc i32 @vn2_ctrl_{index}(")
            ),
            "ptr noalias align 8 dereferenceable(16) %p0"
        );
        for (name, ..) in LENT {
            ir.push_str(&sized(&program, name));
        }
        std::fs::write(dir.join("shapes.ll"), &ir).unwrap();
        std::fs::write(dir.join("shapes.h"), emit_c_header(&program, bits)).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "shapes.ll",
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
            let expected: String = LENT
                .iter()
                .map(|(name, _, size, align)| {
                    let size = size[width];
                    format!("{name} {size} {align}\n{size}\n")
                })
                .collect();
            assert_eq!(
                String::from_utf8(run.stdout).unwrap(),
                expected,
                "usize {bits} {opt}"
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
