//! An impossible statement describes its own position in a control (RB26).
use std::{fs, process::Command};

use villanelle_v2::{check, codegen, load, script};

const CHOOSE: &str = "
control choose(x: bool) ■ { a {} │ b {} }
    ⊤ ▷ t : ? x
    t.true ▷ ■ a {}
    t.false ▷ ■ b {}

control call(x: bool) ■ { left {} │ right {} }
    ⊤ ▷ s : Δ choose(x) ▸ a {} │ b {}
    s.b ▷ ■ right {}
    s.b ▷ ⊥
    s.a ▷ ■ left {}
";

const SWAP: &str = "
control exchange(values: &~[u8], i: usize, j: usize) ■ { changed {} │ missed {} }
    ⊤ ▷ s : Δ swap(values, i, j) ▸ swapped {} │ out_of_bounds {}
    s.out_of_bounds ▷ ■ missed {}
    s.out_of_bounds ▷ ⊥
    s.swapped ▷ ■ changed {}

control exercise(input: [u8], i: usize, j: usize) ■ { changed {v: [u8]} │ missed {v: [u8]} }
    ⊤ ▷ ~v: [u8] := input
    ⊤ ▷ s : Δ exchange(&~v, i, j) ▸ changed {} │ missed {}
    s.changed ▷ ■ changed {v}
    s.missed ▷ ■ missed {v}
";

const RUNS: &str = "
//! run call(false) => done right {}
//! run call(true) => done left {}
//! run exercise([3,8], 0, 1) => done changed {[8,3]}
//! run exercise([3,8], 0, 5) => done missed {[3,8]}
//! run exercise([], 0, 0) => done missed {[]}
";

const HOST: &str = r#"
#include "decisions.h"
#include <assert.h>
#include <stdbool.h>

int main(void) {
    assert(vn2_call_call(false) == VN2_CALL_RIGHT);
    assert(vn2_call_call(true) == VN2_CALL_LEFT);
    uint8_t bytes[] = {3, 8};
    vn2_vec v = {bytes, 2, 0};
    assert(vn2_call_exchange(&v, 0, 5) == VN2_EXCHANGE_MISSED);
    assert(bytes[0] == 3 && bytes[1] == 8);
    assert(vn2_call_exchange(&v, 0, 1) == VN2_EXCHANGE_CHANGED);
    assert(bytes[0] == 8 && bytes[1] == 3);
    vn2_vec empty = {NULL, 0, 0};
    assert(vn2_call_exchange(&empty, 0, 0) == VN2_EXCHANGE_MISSED);
}
"#;

#[test]
fn a_return_before_impossible_remains_the_selected_native_outcome() {
    let source = [CHOOSE, SWAP, RUNS].concat();
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (5, 5));
    let program = load(&source).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir =
        std::env::temp_dir().join(format!("vn2_impossible_successors_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("host.c"), HOST).unwrap();
    for bits in [32, 64] {
        fs::write(
            dir.join("decisions.ll"),
            codegen::emit_llvm(&program, bits).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("decisions.h"),
            codegen::emit_c_header(&program, bits),
        )
        .unwrap();
        for opt in ["-O2", "-O0"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "decisions.ll",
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
            let run = Command::new(dir.join("host")).output().unwrap();
            assert!(
                run.status.success(),
                "usize {bits} {opt}: {} {}",
                run.status,
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_reachable_impossible_statement_is_stuck_and_rejected() {
    let without_return = CHOOSE.replace("s.b ▷ ■ right {}", "");
    let source = format!("{without_return}\n//! run call(false) => stuck X6 E-Impossible\n");
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    let program = load(&source).unwrap();
    assert_eq!(check::check(&program).unwrap_err().clause, "P6");
}
