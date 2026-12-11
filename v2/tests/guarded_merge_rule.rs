//! Compare a public consuming merge with its ordinary checked Rails implementation.
use std::path::Path;
use std::process::Command;
use villanelle_v2::{check, codegen, load, surface};

const CONSUMER: &str = r#"
struct direction {down: bool}
struct record {key: u8, hint: direction, name: string}
implement ordering.comparator for direction
│ type item := record
│ control compare(rule: &direction, a: &record, b: &record) ■ before │ equal │ after
│ │ ? a.key = b.key → ■ equal
│ │ ? rule.down →
│ │ ┆ ? a.key > b.key → ■ before
│ │ ┆ ■ after
│ │ ? a.key < b.key → ■ before
│ │ ■ after
│ ╵
╵
control combine(left: [record], right: [record], rule: &direction) ■ merged {values: [record]}
│ forward ordering.merge(left, right, rule)
╵
"#;

// The left vector has room for all three records, so consuming append keeps
// its allocation in place. Each one-byte string has a distinct owning address.
const HOST: &str = r#"
#include "module.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static void exercise(unsigned left_count, unsigned total, int shared_row) {
    vn2_struct_record *left = calloc(3, sizeof(*left));
    vn2_struct_record *right = calloc(3, sizeof(*right));
    char *owners[3] = {NULL, NULL, NULL};
    assert(left && right);
    for (unsigned i = 0; i < total; ++i) {
        owners[i] = malloc(1);
        assert(owners[i]); *owners[i] = (char)('0'+i);
        vn2_struct_record row = {i == 2, {i == 1}, {owners[i], 1, 1}};
        if (i < left_count) left[i] = row; else right[i-left_count] = row;
    }
    vn2_vec a = {left, left_count, 3}, b = {right, total-left_count, 3}, out = {0};
    vn2_struct_direction separate = {1};
    const vn2_struct_direction *rule = shared_row ? &left[1].hint : &separate;
    int32_t tag = vn2_call_combine(&a, &b, rule, &out);
    assert(tag == VN2_COMBINE_MERGED && out.len == total);
    unsigned seen = 0;
    printf("%u/%u %s ", left_count, total, shared_row ? "row" : "separate");
    for (unsigned i = 0; i < total; ++i) {
        const vn2_struct_record *row = (const vn2_struct_record *)out.data + i;
        unsigned id = (unsigned)(row->name.data[0] - '0');
        assert(id < total && !(seen & (1u << id)));
        seen |= 1u << id;
        assert(row->name.data == owners[id] && row->name.len == 1 && row->name.cap == 1);
        assert(row->key == (id == 2) && row->hint.down == (id == 1));
        putchar('0'+id);
    }
    putchar('\n');
    assert(seen == (1u << total)-1);
    for (unsigned i = 0; i < total; ++i) free(owners[i]);
    free(vn2_vec_storage(&out, sizeof(vn2_struct_record)));
}
int main(void) {
    exercise(2, 3, 0);
    exercise(2, 3, 1);
    exercise(2, 2, 1);
    exercise(0, 0, 0);
}
"#;

#[test]
fn a_shared_direction_field_preserves_the_public_merge_permutation() {
    let tmp = std::env::temp_dir().join(format!("vn2_merge_rule_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let caller = tmp.join("caller.rails");
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library/ordering.rails");
    std::fs::write(
        &caller,
        format!("import \"{}\" as ordering\n{CONSUMER}", library.display()),
    )
    .unwrap();
    let elaborated = surface::elaborate_file(caller.to_str().unwrap()).unwrap();
    let imported = elaborated.resolve().unwrap();
    let core = elaborated.closed_program().unwrap().print();
    let reference = load(&core).unwrap();
    let expected = "2/3 separate 201\n2/3 row 021\n2/2 row 01\n0/0 separate \n";
    std::fs::write(tmp.join("host.c"), HOST).unwrap();
    let mut differences = Vec::new();
    for (model, program, guarded) in [
        ("reference", &reference, false),
        ("imported", &imported, true),
    ] {
        let proof = check::check(program).unwrap();
        proof.revalidate().unwrap();
        assert_eq!(
            (0..program.controls.len()).any(|i| program.guarded_merge_comparator(i).is_some()),
            guarded
        );
        for width in [32, 64] {
            let ir = codegen::emit_llvm(program, width).unwrap();
            std::fs::write(tmp.join("module.ll"), ir).unwrap();
            std::fs::write(tmp.join("module.h"), codegen::emit_c_header(program, width)).unwrap();
            for opt in ["-O0", "-O2"] {
                let c = Command::new("clang")
                    .current_dir(&tmp)
                    .args([
                        opt,
                        "-Wno-override-module",
                        "-std=c11",
                        "-Wall",
                        "-Wextra",
                        "-Werror",
                        "host.c",
                        "module.ll",
                        "-o",
                        "host",
                    ])
                    .output()
                    .unwrap();
                assert!(c.status.success(), "{}", String::from_utf8_lossy(&c.stderr));
                let ran = Command::new(tmp.join("host")).output().unwrap();
                assert!(
                    ran.status.success(),
                    "{}",
                    String::from_utf8_lossy(&ran.stderr)
                );
                let order = String::from_utf8(ran.stdout).unwrap();
                eprintln!(
                    "{model} {width} {opt}, {} certificates\n{order}",
                    proof.certificates.len()
                );
                if order != expected {
                    differences.push(format!("{model} {width} {opt}: {order:?}"));
                }
            }
        }
    }
    std::fs::remove_dir_all(&tmp).unwrap();
    assert!(differences.is_empty(), "{differences:#?}");
}
