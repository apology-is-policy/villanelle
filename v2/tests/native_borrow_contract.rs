//! C callers follow the same ownership and borrowing rules as checked Rails callers.
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use villanelle_v2::{check, codegen, load_surface, load_surface_file, script};

const CALLS: &str = r#"
struct direction {down: bool}
struct row {rule: direction, name: string}
control consume(values: [row], rule: &direction) ■ finished {down: bool}
│ ■ finished {rule.down}
╵
control mutate(values: &~[row], rule: &direction) ■ finished {down: bool}
│ values.push(row {direction {false}, "b"})
│ ■ finished {rule.down}
╵
control moved() ■ finished {down: bool}
│ values: [row] := [row {direction {false}, "a"}]
│ independent := direction {true}
│ rule := &independent
│ forward consume(values, rule)
╵
control modified() ■ finished {down: bool}
│ ~values: [row] := [row {direction {false}, "a"}]
│ independent := direction {true}
│ rule := &independent
│ forward mutate(~values, rule)
╵
//! run moved() => done finished {true}
//! run modified() => done finished {true}
"#;

#[test]
fn separate_rules_outlive_a_collection_move_or_mutation() {
    let report = script::check_surface(CALLS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (2, 2));
    check::check(&load_surface(CALLS).unwrap())
        .unwrap()
        .revalidate()
        .unwrap();
}

#[test]
fn a_live_rule_borrowed_from_the_collection_prevents_a_move_or_mutation() {
    let source = CALLS
        .replace("rule := &independent", "rule := &values[0].rule")
        .replace("done finished {true}", "stuck X4 B1");
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 2);
    assert_eq!(report.stuck, ["X4 B1".to_string()].into_iter().collect());
    let refused: BTreeMap<_, _> = check::check_each(&load_surface(&source).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|(name, error)| error.map(|e| (name, e.clause)))
        .collect();
    assert_eq!(
        refused,
        BTreeMap::from([("modified".into(), "L3"), ("moved".into(), "L3")])
    );
}

const PUBLIC_COLLECTIONS: &str = r#"
struct direction {down: bool}
struct row {rank: u8, name: string, hint: direction}
implement ordering.comparator for direction
│ type item := row
│ control compare(rule: &direction, a: &row, b: &row) ■ before │ equal │ after
│ │ ? a.rank = b.rank → ■ equal
│ │ ? rule.down →
│ │ ┆ ? a.rank > b.rank → ■ before
│ │ ┆ ■ after
│ │ ? a.rank < b.rank → ■ before
│ │ ■ after
│ ╵
╵
control combine(left: [row], right: [row], rule: &direction) ■ merged {values: [row]}
│ forward ordering.merge(left, right, rule)
╵
control locate(source: &[row], rule: &direction, needle: &row)
    ■ found {value: &row ∈ source} │ missing
│ ■ Δ search.first_equal(source, rule, needle)
│ ├ found {index, value} → found {value}
│ └ missing              → missing
╵
control read_inside(source: &[row], at: usize) ■ found {name: string} │ missing
│ ? at ≥ len(source) → ■ missing
│ Δ locate(source, source[at].hint, source[at]): found {value} │ missing → ■
│ ■ found {clone(value.name)}
╵
//! run read_inside([row {2, "first", direction {false}}, row {2, "other", direction {false}}, row {4, "last", direction {false}}], 1) => done found {"first"}
//! run read_inside([row {4, "high", direction {true}}, row {2, "tie1", direction {true}}, row {2, "tie2", direction {true}}], 2) => done found {"tie1"}
//! run read_inside([], 0) => done missing
"#;

// The independently allocated names move into the output and are released there.
const HOST: &str = r#"
#include "module.h"
#include <assert.h>
#include <stdlib.h>

static void exercise(unsigned down) {
    vn2_struct_row *left = malloc(3 * sizeof(*left));
    vn2_struct_row *right = malloc(sizeof(*right));
    char *owners[3];
    assert(left && right);
    for (unsigned i = 0; i < 3; ++i) {
        owners[i] = malloc(1);
        assert(owners[i]);
        *owners[i] = (char)('a' + i);
        vn2_struct_row row = {i == 2, {owners[i], 1, 1}, {(uint8_t)down}};
        if (i < 2) left[i] = row; else right[0] = row;
    }
    const vn2_struct_direction rule = {(uint8_t)down};
    vn2_vec first = {left, 2, 3}, second = {right, 1, 1}, out = {0};
    assert(vn2_call_combine(&first, &second, &rule, &out) == VN2_COMBINE_MERGED);
    assert(out.len == 3 && rule.down == down);
    vn2_struct_row *rows = out.data;
    const unsigned order[2][3] = {{0, 1, 2}, {2, 0, 1}};
    // The returned vector can now be searched by shared borrow. Both the
    // comparator and the needle live in the source; the result points to
    // the first equal row even when the needle denotes the second one.
    vn2_slice source = {rows, out.len};
    unsigned first_tie = down ? 1 : 0;
    const vn2_struct_row *needle = &rows[first_tie + 1], *found = NULL;
    assert(vn2_call_locate(&source, &needle->hint, needle, &found) == VN2_LOCATE_FOUND);
    assert(found == &rows[first_tie] && found->name.data == owners[0]);
    for (unsigned i = 0; i < 3; ++i) {
        unsigned id = order[down][i];
        assert(rows[i].rank == (id == 2));
        assert(rows[i].name.data == owners[id] && rows[i].name.data[0] == 'a' + (char)id);
        assert(rows[i].name.len == 1 && rows[i].name.cap == 1);
        free((void *)rows[i].name.data);
    }
    free(vn2_vec_storage(&out, sizeof(*rows)));
}

int main(void) {
    exercise(0);
    exercise(1);
}
"#;

#[test]
fn a_c_caller_keeps_the_comparator_separate_and_recovers_every_owner() {
    let tmp = std::env::temp_dir().join(format!("vn2_c_borrow_contract_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let caller = tmp.join("caller.rails");
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library");
    let source = format!(
        "import \"{}\" as ordering\nimport \"{}\" as search\n{PUBLIC_COLLECTIONS}",
        library.join("ordering.rails").display(),
        library.join("ordered_search.rails").display()
    );
    std::fs::write(&caller, &source).unwrap();
    let report = script::check_surface_entry(caller.to_str().unwrap(), &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (3, 3));
    let program = load_surface_file(caller.to_str().unwrap()).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    std::fs::write(tmp.join("host.c"), HOST).unwrap();
    for width in [32, 64] {
        let header = codegen::emit_c_header(&program, width);
        assert!(
            header.contains("Keep a shared argument outside storage the call consumes or mutates.")
        );
        std::fs::write(tmp.join("module.h"), header).unwrap();
        std::fs::write(
            tmp.join("module.ll"),
            codegen::emit_llvm(&program, width).unwrap(),
        )
        .unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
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
            assert!(
                build.status.success(),
                "{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let ran = Command::new(tmp.join("host")).output().unwrap();
            assert!(
                ran.status.success(),
                "{width} {opt}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
    std::fs::remove_dir_all(&tmp).unwrap();
}
