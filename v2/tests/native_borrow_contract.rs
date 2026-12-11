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
struct positions {lower: usize, upper: usize, index: usize}
control window(source: &[row], from: usize, end: usize, rule: &direction, needle: &row)
    ⊢ from ≤ end ∧ end ≤ len(source)
    ■ found {at: positions, value: &row ∈ source} │ missing {at: positions}
│ part: &[row] := &source[from..end]
│ Δ search.lower_bound(part, rule, needle): position {lo}
│ Δ search.upper_bound(part, rule, needle): position {hi}
│ ■ Δ search.first_equal(part, rule, needle)
│ ├ found {index, value} → found {positions {lo, hi, index}, value}
│ └ missing {insertion}  → missing {positions {lo, hi, insertion}}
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

// Compare indices with counts in the window and the returned loan with its
// exact backing row. Equal-ranked neighbors have separate addresses and names.
static void ordered_windows(unsigned down) {
    const uint8_t ranks[] = {2, 2, 2, 5, 8};
    const uint8_t probes[] = {0, 2, 3, 5, 8, 9};
    const char names[] = "abcde";
    const vn2_struct_direction rule = {(uint8_t)down};
    vn2_struct_row rows[5];
    for (unsigned i = 0; i < 5; ++i) {
        rows[i] = (vn2_struct_row){ranks[down ? 4-i : i], {names+i, 1, 0}, rule};
    }
    const vn2_slice source = {rows, 5};
    unsigned queries = 0;
    for (unsigned from = 0; from <= 5; ++from) {
        for (unsigned end = from; end <= 5; ++end) {
            for (unsigned n = 0; n < sizeof(probes)/sizeof(probes[0]); ++n) {
                ++queries;
                const vn2_struct_row needle = {probes[n], {NULL, 0, 0}, rule};
                unsigned before = 0, equal = 0;
                for (unsigned i = from; i < end; ++i) {
                    before += down ? rows[i].rank > needle.rank : rows[i].rank < needle.rank;
                    equal += rows[i].rank == needle.rank;
                }
                vn2_struct_positions hit = {0}, miss = {0};
                const vn2_struct_row *value = NULL;
                int32_t tag = vn2_call_window(&source, from, end, &rule, &needle,
                                               &hit, &value, &miss);
                if (equal) {
                    assert(tag == VN2_WINDOW_FOUND);
                    assert(value == &rows[from + before]);
                    assert(hit.lower == before && hit.upper == before + equal && hit.index == before);
                } else {
                    assert(tag == VN2_WINDOW_MISSING);
                    assert(miss.lower == before && miss.upper == before && miss.index == before);
                }
            }
        }
    }
    assert(queries == 126);
}

int main(void) {
    exercise(0);
    exercise(1);
    ordered_windows(0);
    ordered_windows(1);
}
"#;

#[test]
fn a_c_caller_keeps_the_comparator_separate_and_recovers_every_owner() {
    let tmp = std::env::temp_dir().join(format!("vn2_c_borrow_contract_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let caller = tmp.join("caller.rails");
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library");
    let mut source = format!(
        "import \"{}\" as ordering\nimport \"{}\" as search\n{PUBLIC_COLLECTIONS}",
        library.join("ordering.rails").display(),
        library.join("ordered_search.rails").display()
    );
    let rows = r#"[row {2, "a", direction {false}}, row {2, "b", direction {false}}, row {2, "c", direction {false}}, row {5, "d", direction {false}}, row {8, "e", direction {false}}]"#;
    for (from, end, rank, expected) in [
        (
            1,
            4,
            2,
            r#"found {positions {0, 2, 0}, row {2, "b", direction {false}}}"#,
        ),
        (1, 4, 3, "missing {positions {2, 2, 2}}"),
        (5, 5, 8, "missing {positions {0, 0, 0}}"),
    ] {
        source.push_str(&format!(
            "//! run window({rows}, {from}, {end}, direction {{false}}, row {{{rank}, \"probe\", direction {{false}}}}) => done {expected}\n"
        ));
    }
    std::fs::write(&caller, &source).unwrap();
    let report = script::check_surface_entry(caller.to_str().unwrap(), &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (6, 6));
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
