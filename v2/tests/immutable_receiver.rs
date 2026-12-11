//! A one-field shared receiver may be copied only within a closed borrowing graph.
use std::path::Path;
use villanelle_v2::{check, codegen, load_surface_file, script};

const SOURCE: &str = r#"
struct record {rank: u8, name: string}
struct direction {down: bool}
implement ordering.comparator for direction
│ type item := record
│ control compare(rule: &direction, a: &record, b: &record) ■ before │ equal │ after
│ │ ? a.rank = b.rank → ■ equal
│ │ ? rule.down →
│ │ ┆ ? a.rank > b.rank → ■ before
│ │ ┆ ■ after
│ │ ? a.rank < b.rank → ■ before
│ │ ■ after
│ ╵
╵
control arrange(values: [record], rule: &direction) ■ sorted {values: [record]}
│ forward ordering.sort(values, rule)
╵
//! run arrange([record {2, "a"}, record {1, "b"}, record {2, "c"}], direction {false}) => done sorted {[record {1, "b"}, record {2, "a"}, record {2, "c"}]}
//! run arrange([record {1, "a"}, record {2, "b"}, record {1, "c"}], direction {true}) => done sorted {[record {2, "b"}, record {1, "a"}, record {1, "c"}]}
"#;

fn inspect(name: &str, source: &str, expected: usize) -> villanelle_v2::typed::Program {
    let dir = std::env::temp_dir().join(format!(
        "vn2_immutable_receiver_{}_{}",
        std::process::id(),
        name
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("caller.rails");
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("library/ordering.rails");
    let source = format!("import \"{}\" as ordering\n{source}", lib.display());
    std::fs::write(&path, &source).unwrap();
    let p = load_surface_file(path.to_str().unwrap()).unwrap();
    check::check(&p).unwrap().revalidate().unwrap();
    let report = script::check_surface_entry(path.to_str().unwrap(), &source);
    assert!(report.failures.is_empty(), "{name}: {:?}", report.failures);
    assert!(report.runs > 0 && report.compared == report.runs, "{name}");
    for width in [32, 64] {
        let ir = codegen::emit_llvm(&p, width).unwrap();
        assert_eq!(
            ir.matches("%receiver.value = load i1").count(),
            expected,
            "{name}, usize {width}"
        );
        if expected > 0 {
            let id = p
                .controls
                .iter()
                .position(|c| c.name.contains("prepare_run⟨"))
                .unwrap();
            let start = ir
                .find(&format!("define internal fastcc i32 @vn2_ctrl_{id}("))
                .unwrap();
            let body = ir[start..].split_once("\n}").unwrap().0;
            assert!(body.contains("%receiver.value = load i1"), "{name}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    p
}

#[test]
fn scalar_comparators_are_copied_at_entry_to_a_loop_with_a_repeated_helper() {
    inspect("original", SOURCE, 1);
    inspect(
        "renamed",
        &SOURCE
            .replace("direction", "order_setting")
            .replace("down", "descending")
            .replace("rank", "price"),
        1,
    );
}

#[test]
fn other_receiver_shapes_and_escaping_or_external_observations_keep_their_arguments() {
    let bare = SOURCE
        .lines()
        .filter(|l| !l.starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n");
    let single = "\n//! run arrange([record {2, \"a\"}], direction {false}) => done sorted {[record {2, \"a\"}]}\n";
    let source = bare + single;
    let empty = source
        .replace("direction {down: bool}", "direction {}")
        .replace("rule.down", "false")
        .replace("direction {false}", "direction {}");
    inspect("empty", &empty, 0);
    let two = source
        .replace(
            "direction {down: bool}",
            "direction {down: bool, extra: bool}",
        )
        .replace("direction {false}", "direction {false, true}");
    inspect("two", &two, 0);
    let u32_rule = source
        .replace("direction {down: bool}", "direction {down: u32}")
        .replace("? rule.down →", "? rule.down = 1 →")
        .replace("direction {false}", "direction {0}");
    inspect("u32", &u32_rule, 0);
    let external = source
        .replace(
            "implement ordering",
            "extern control observe(rule: &direction) ■ seen\nimplement ordering",
        )
        .replace(
            "│ │ ? a.rank = b.rank",
            "│ │ Δ observe(rule): seen\n│ │ ? a.rank = b.rank",
        );
    external_observer(&inspect("external", &external, 0));
    let escaping=source.replace("implement ordering","control flag(rule: &direction) ■ seen {value: &bool ∈ rule}\n│ ■ seen {&rule.down}\n╵\nimplement ordering")
        .replace("│ │ ? rule.down →","│ │ Δ flag(rule): seen {value}\n│ │ ? value →");
    inspect("escape", &escaping, 0);
    let read_only = r#"
struct direction {down: bool}
control first(rule: &direction) ■ read {value: bool}
│ ■ read {rule.down}
╵
control second(rule: &direction) ■ read {value: bool}
│ ■ read {rule.down}
╵
control repeat(rule: &direction) ■ finished {value: bool}
│ Δ first(rule): read {initial}
│ ↻ walk(i: usize := 0)
│ ║ ? i = 1 → ■ finished {initial}
│ ║ Δ second(rule): read {seen}
│ ║ ? seen → ■ finished {true}
│ ║ ↑ walk(1)
╵
//! run repeat(direction {true}) => done finished {true}
//! run repeat(direction {false}) => done finished {false}
"#;
    inspect("read_only_graph", read_only, 0);
}

// A conforming host may compare the address of the shared argument with the
// caller's independently stored receiver while that borrow remains live.
fn external_observer(program: &villanelle_v2::typed::Program) {
    const HOST: &str = r#"
#include "module.h"
#include <assert.h>
#include <stdlib.h>
static const vn2_struct_direction *expected;
static unsigned calls;
int32_t vn2_ext_observe(const vn2_struct_direction *received) {
    assert(received == expected && !received->down);
    ++calls; return 0;
}
int main(void) {
    static const char a[] = "a", b[] = "b";
    vn2_struct_record *records = malloc(2 * sizeof(*records));
    assert(records);
    records[0] = (vn2_struct_record){2, {a, 1, 0}};
    records[1] = (vn2_struct_record){1, {b, 1, 0}};
    vn2_vec input = {records, 2, 2}, output = {0};
    const vn2_struct_direction direction = {0};
    expected = &direction;
    assert(vn2_call_arrange(&input, &direction, &output) == VN2_ARRANGE_SORTED);
    assert(calls == 1 && output.len == 2 && output.data == records);
    assert(records[0].name.data == b && records[1].name.data == a);
    free(vn2_vec_storage(&output,sizeof(*records)));
}
"#;
    let dir = std::env::temp_dir().join(format!("vn2_receiver_observer_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), HOST).unwrap();
    for width in [32, 64] {
        std::fs::write(
            dir.join("module.ll"),
            codegen::emit_llvm(program, width).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.join("module.h"), codegen::emit_c_header(program, width)).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = std::process::Command::new("clang")
                .current_dir(&dir)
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
            let ran = std::process::Command::new(dir.join("host"))
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{width} {opt}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
