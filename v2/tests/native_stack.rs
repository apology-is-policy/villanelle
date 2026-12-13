//! Review finding RB30: compiled code checks the stack on a call within a
//! cycle of the call graph, and nowhere else (the author's choice of
//! 13 December 2026).

use std::collections::BTreeSet;
use std::os::unix::process::ExitStatusExt;
use std::{fs, process::Command};

use villanelle_v2::codegen::{self, Unit, units_in_cycles};
use villanelle_v2::{check, resolve, script, text};

const CYCLES: &str = include_str!("native_stack/cycles.core");
const DEEP: &str = include_str!("native_stack/deep.core");
const HOST: &str = include_str!("native_stack/host.c");

/// Each kind of edge closes a cycle: a decision (`count`, `even` and `odd`),
/// a capture (`captured`), an `await` (`descend`), a `spawn` (`fan`) and the
/// supervision of a named boundary (`layer` and `nested`). A unit that calls
/// into a cycle (`entry`, `run_descend`, `run_fan`), or that a unit on one
/// calls (`leaf`, the function `twice`), is on none.
#[test]
fn the_units_on_a_cycle_are_those_that_reach_themselves_rb30() {
    let report = script::check(CYCLES);
    assert_eq!(report.runs, 7);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let program = resolve::resolve(&text::parse(CYCLES).unwrap()).unwrap();
    let control = |name: &str| {
        Unit::Control(
            program
                .controls
                .iter()
                .position(|control| control.name == name)
                .unwrap_or_else(|| panic!("no control {name}")),
        )
    };
    let boundary = |name: &str| {
        Unit::Boundary(
            program
                .boundaries
                .iter()
                .position(|boundary| boundary.name == name)
                .unwrap_or_else(|| panic!("no boundary {name}")),
        )
    };
    let expected: BTreeSet<Unit> = [
        control("count"),
        control("even"),
        control("odd"),
        control("captured"),
        control("descend"),
        control("fan"),
        control("nested"),
        boundary("layer"),
    ]
    .into_iter()
    .collect();
    let found = units_in_cycles(&program);
    assert_eq!(found, expected);
    for name in ["leaf", "entry", "run_descend", "run_fan"] {
        assert!(!found.contains(&control(name)), "{name} is on no cycle");
    }
    assert!(!found.contains(&Unit::Function(0)), "twice is on no cycle");
}

/// The functions of the module that check the stack: one for each unit on a
/// cycle that calls another (the member of `fan` is a second body of the
/// same control), and none for `entry`, `run_descend`, `run_fan` or `leaf`,
/// which call into a cycle or are called by one. A program without a cycle
/// has neither the check nor the limit.
#[test]
fn only_a_call_within_a_cycle_checks_the_stack_rb30() {
    let program = resolve::resolve(&text::parse(CYCLES).unwrap()).unwrap();
    let id = |name: &str| {
        program
            .controls
            .iter()
            .position(|control| control.name == name)
            .unwrap()
    };
    let mut expected: BTreeSet<String> = ["count", "even", "odd", "captured", "descend", "fan"]
        .into_iter()
        .chain(["nested"])
        .map(|name| format!("@vn2_ctrl_{}", id(name)))
        .collect();
    expected.insert(format!("@vn2_member_{}", id("fan")));
    expected.insert("@vn2_boundary_0".to_string());
    for bits in [32, 64] {
        let ir = codegen::emit_llvm(&program, bits).unwrap();
        let mut checking = BTreeSet::new();
        let mut current = String::new();
        for line in ir.lines() {
            if let Some(rest) = line.strip_prefix("define ") {
                let name = rest.split('@').nth(1).unwrap_or("");
                current = format!("@{}", name.split('(').next().unwrap());
            }
            if line.trim().starts_with("call fastcc void @vn2_stack_check") {
                assert!(checking.insert(current.clone()), "two checks in {current}");
            }
        }
        assert_eq!(checking, expected, "usize {bits}");
        // A synchronous control on a cycle takes the limit from its caller
        // and checks against it; an async one, a member and a boundary ask
        // their thread. A control on no cycle takes no limit, and an entry
        // into a cycle reads the thread's limit for the call.
        let signature = |name: &str| {
            let head = format!("define internal fastcc i32 @vn2_ctrl_{}(", id(name));
            ir.lines()
                .find(|line| line.starts_with(&head))
                .unwrap_or_else(|| panic!("no {head}"))
                .to_string()
        };
        for name in ["count", "even", "odd", "captured", "nested"] {
            assert!(signature(name).contains(", i64 %vn2_limit)"), "{name}");
        }
        for name in ["descend", "fan", "leaf", "entry", "run_descend", "run_fan"] {
            assert!(!signature(name).contains("vn2_limit"), "{name}");
        }
        assert_eq!(
            ir.matches("call fastcc void @vn2_stack_check_at(i64 %vn2_limit)")
                .count(),
            5,
            "count, even, odd, captured and nested"
        );
        // descend, fan, the member of fan, and the work of layer.
        assert_eq!(ir.matches("call fastcc void @vn2_stack_check()").count(), 4);
    }
    let acyclic = "control leaf(n : u32) ■ { total {value : u32} }\n⊤ ▷ ■ total {n}\n\n\
        control entry(n : u32) ■ { total {value : u32} }\n\
        ⊤ ▷ l : Δ leaf(n) ▸ total {v}\n⊤ ▷ ■ total {v}\n";
    let program = resolve::resolve(&text::parse(acyclic).unwrap()).unwrap();
    assert!(units_in_cycles(&program).is_empty());
    let ir = codegen::emit_llvm(&program, 64).unwrap();
    assert!(!ir.contains("vn2_stack"), "{ir}");
}

/// A C host enters `down` on its main thread and then on a thread with a
/// stack of 512 KiB, at a depth of 1,000, where both return `counted {7}`.
/// At a depth of 10⁹ on either thread the run ends `exhausted`: the
/// process stops on the trap of `@vn2_exhaust` (`SIGTRAP` where `llvm.trap`
/// is `brk`, `SIGILL` where it is `ud2`), and not on `SIGSEGV` or `SIGBUS`
/// past the end of the stack, which it did before. The thread enters after
/// the main thread has recorded its limit, so a limit that is not the
/// thread's own fails the second case.
#[test]
fn a_recursion_past_the_stack_of_a_thread_ends_exhausted_rb30() {
    let program = resolve::resolve(&text::parse(DEEP).unwrap()).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let report = script::check(DEEP);
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let dir = std::env::temp_dir().join(format!("vn2_native_stack_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for bits in [32, 64] {
        fs::write(
            dir.join("module.ll"),
            codegen::emit_llvm(&program, bits).unwrap(),
        )
        .unwrap();
        fs::write(dir.join("module.h"), codegen::emit_c_header(&program, bits)).unwrap();
        fs::write(dir.join("host.c"), HOST).unwrap();
        for level in ["-O0", "-O2"] {
            let built = Command::new("clang")
                .current_dir(&dir)
                .args([level, "-std=c11", "-Wall", "-Wextra", "-Werror"])
                .args(["-Wno-override-module", "-pthread"])
                .args(["module.ll", "host.c", "-o", "host"])
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let run = |mode: &str| Command::new(dir.join("host")).arg(mode).output().unwrap();
            let shallow = run("shallow");
            assert!(shallow.status.success(), "{bits} {level}: {shallow:?}");
            assert_eq!(String::from_utf8_lossy(&shallow.stdout), "shallow\n");
            for mode in ["deep-main", "deep-thread"] {
                let deep = run(mode);
                assert!(
                    matches!(deep.status.signal(), Some(signal) if signal == 5 || signal == 4),
                    "{bits} {level} {mode}: {:?}",
                    deep.status
                );
                assert!(deep.stdout.is_empty(), "{bits} {level} {mode}: {deep:?}");
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
