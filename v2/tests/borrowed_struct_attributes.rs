//! A parameter that borrows a struct is `dereferenceable` for the struct's
//! size, at the layout of the C header and of LLVM (review RB6; oracle
//! sections 16.34 and 16.211).
use std::process::Command;

use villanelle_v2::{
    check,
    codegen::{emit_c_header, emit_llvm},
};

const SHAPES: &str = "
struct flag {down : bool}
struct mixed {small : u8, wide : u64}
struct row {rank : u32, owner : string}
struct nested {head : mixed, rows : [row], last : u16}
struct empty {}
struct holder {x : u16, n : u8}
struct wide {kind : choice, weight : f32, tree : box⟨chain⟩, index : u8 ⇀ u16, state : unit, held : holder, ratio : f64, tail : u8}
variant choice {none {} │ some {x : u64}}
variant chain {link {next : box⟨chain⟩} │ leaf {flag : bool}}
variant unit {on {} │ off {}}

control read_flag(x : &flag) ■ { done {v : bool} }
    ⊤ ▷ ■ done {x.down}

control read_mixed(x : &mixed) ■ { done {v : u64} }
    ⊤ ▷ ■ done {x.wide}

control read_row(x : &row) ■ { done {v : u32} }
    ⊤ ▷ ■ done {x.rank}

control read_nested(x : &nested) ■ { done {v : u16} }
    ⊤ ▷ ■ done {x.last}

control read_empty(x : &empty, n : u8) ■ { done {v : u8} }
    ⊤ ▷ ■ done {n}

control read_holder(x : &holder) ■ { done {v : u8} }
    ⊤ ▷ ■ done {x.n}

control read_wide(x : &wide) ■ { done {v : u8} }
    ⊤ ▷ ■ done {x.tail}

control write_mixed(x : &~mixed, n : u64) ■ { done {} }
    ⊤ ▷ x.wide ← n
    ⊤ ▷ ■ done {}
";

const NAMES: [&str; 7] = ["flag", "mixed", "row", "nested", "empty", "holder", "wide"];

// The host prints what C and LLVM take each struct for, and calls each
// control on a value of its own.
const HOST: &str = r#"
#include "shapes.h"
#include <assert.h>
#include <stdio.h>

#define SHAPE(index, name)                                                  \
    extern uint64_t vn2_size_##index(void);                                  \
    static void shape_##name(void) {                                         \
        printf(#name " %zu %zu %llu\n", sizeof(vn2_struct_##name),           \
               _Alignof(vn2_struct_##name), (unsigned long long)vn2_size_##index()); \
    }
SHAPE(0, flag)
SHAPE(1, mixed)
SHAPE(2, row)
SHAPE(3, nested)
SHAPE(4, empty)
SHAPE(5, holder)
SHAPE(6, wide)

int main(void) {
    shape_flag(); shape_mixed(); shape_row(); shape_nested(); shape_empty();
    shape_holder(); shape_wide();
    vn2_struct_flag flag = {1};
    uint8_t down = 0;
    assert(vn2_call_read_flag(&flag, &down) == 0 && down == 1);
    vn2_struct_mixed mixed = {7, 0x1122334455667788ull};
    uint64_t wide = 0;
    assert(vn2_call_read_mixed(&mixed, &wide) == 0 && wide == mixed.wide);
    assert(vn2_call_write_mixed(&mixed, 9) == 0 && mixed.wide == 9 && mixed.small == 7);
    vn2_struct_row row = {41, {"a", 1, 0}};
    uint32_t rank = 0;
    assert(vn2_call_read_row(&row, &rank) == 0 && rank == 41);
    vn2_struct_nested nested = {mixed, {&row, 1, 0}, 513};
    uint16_t last = 0;
    assert(vn2_call_read_nested(&nested, &last) == 0 && last == 513);
    vn2_struct_empty empty = {0};
    uint8_t n = 0;
    assert(vn2_call_read_empty(&empty, 5, &n) == 0 && n == 5);
    vn2_struct_holder holder = {300, 6};
    assert(vn2_call_read_holder(&holder, &n) == 0 && n == 6);
    // The last byte of the struct is read: the size given is not short of it.
    vn2_struct_wide big = {{0, {0}}, 1.5f, 0, {0, 0, 0}, 1, holder, 2.5, 77};
    assert(vn2_call_read_wide(&big, &n) == 0 && n == 77);
}
"#;

/// The alignment and the size that the IR gives the first parameter of the
/// function whose definition begins with `head`.
fn attributes(ir: &str, head: &str) -> (usize, usize) {
    let line = ir
        .lines()
        .find(|line| line.starts_with(head))
        .unwrap_or_else(|| panic!("{head}"));
    let rest = &line[head.len()..];
    let number = |key: &str| {
        let at = rest
            .find(key)
            .unwrap_or_else(|| panic!("no `{key}` in {line}"));
        rest[at + key.len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<usize>()
            .unwrap()
    };
    let first = rest.split(',').next().unwrap();
    assert!(
        first.contains("dereferenceable("),
        "the first parameter: {line}"
    );
    (number("align "), number("dereferenceable("))
}

#[test]
fn a_borrowed_struct_is_dereferenceable_for_its_size_in_c_and_in_llvm() {
    let program = villanelle_v2::load(SHAPES).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_borrowed_struct_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), HOST).unwrap();
    for (bits, expected) in [
        (
            32,
            [(1, 1), (16, 8), (24, 8), (40, 8), (1, 1), (4, 2), (72, 8)],
        ),
        (
            64,
            [(1, 1), (16, 8), (32, 8), (48, 8), (1, 1), (4, 2), (80, 8)],
        ),
    ] {
        let mut ir = emit_llvm(&program, bits).unwrap();
        // What LLVM takes each struct for, asked of the module itself.
        for index in 0..NAMES.len() {
            ir.push_str(&format!(
                "define i64 @vn2_size_{index}() {{\n  ret i64 ptrtoint (ptr getelementptr (%vn2.struct.{index}, ptr null, i32 1) to i64)\n}}\n"
            ));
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
            let printed = String::from_utf8(run.stdout).unwrap();
            let shapes: Vec<Vec<&str>> = printed
                .lines()
                .map(|line| line.split(' ').collect())
                .collect();
            assert_eq!(shapes.len(), NAMES.len(), "{printed}");
            for ((shape, name), (size, align)) in shapes.iter().zip(NAMES).zip(expected) {
                let [printed_name, c_size, c_align, llvm_size] = shape.as_slice() else {
                    panic!("{printed}");
                };
                assert_eq!(*printed_name, name);
                let numbers = [c_size, c_align, llvm_size].map(|n| n.parse::<usize>().unwrap());
                assert_eq!(numbers, [size, align, size], "{name}, usize {bits} {opt}");
                // The C entry and the control behind it say the same.
                let entry = attributes(&ir, &format!("define i32 @vn2_call_read_{name}("));
                assert_eq!(entry, (align, size), "{name}, usize {bits}");
            }
        }
        // An exclusive borrow has them beside `noalias`.
        let exclusive = ir
            .lines()
            .find(|line| {
                line.starts_with("define internal fastcc i32 @vn2_ctrl_")
                    && line.contains("(ptr noalias align 8 dereferenceable(16) %p0, i64 %p1)")
            })
            .is_some();
        assert!(exclusive, "usize {bits}");
        let controls = ir
            .lines()
            .filter(|line| {
                line.starts_with("define internal fastcc i32 @vn2_ctrl_")
                    && line.contains(" dereferenceable(")
            })
            .count();
        assert_eq!(controls, 8, "usize {bits}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
