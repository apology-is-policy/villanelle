//! A C host runs a program with a promise (oracle section 16.231; [W17],
//! [E-Rest] and [R7] of the core). No link crosses the C interface: a
//! control whose signature holds an end of a link starts no execution, so
//! the header declares no entry for it, and a type that holds one is in no
//! signature of the header. The tasks of a run share their links among
//! themselves, and the host chooses their turns and cancels the root as in
//! any program with tasks. A run at rest stops the process.

use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use villanelle_v2::codegen::{self, NativeRunSpec};
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::oracle::End;
use villanelle_v2::typed::Program;
use villanelle_v2::{check, script};

const SOURCE: &str = include_str!("promises/c_host.core");
const DRIVER: &str = include_str!("promises_c_host.c");

/// The events and the end of a run in the oracle, held to the erased
/// semantics.
fn observed(program: &Program, spec: &NativeRunSpec, usize_bits: u32) -> (Vec<String>, End) {
    let mut host = Scheduled::new(Script {
        answers: spec.answers.iter().cloned().collect(),
    });
    host.turns = spec.turns.iter().copied().collect();
    host.waiting = spec.waiting.iter().copied().collect();
    host.cancel_at_turn = spec.cancel_at_turn;
    let comparison = compare(
        program,
        &spec.entry,
        spec.arguments.clone(),
        &mut host,
        &spec.config(usize_bits),
    );
    assert_eq!(comparison.verdict, Verdict::Same, "{}", spec.entry);
    let erased = comparison.erased.expect("a compared run");
    (
        erased.trace.iter().map(ToString::to_string).collect(),
        comparison.oracle.end,
    )
}

/// The driver `promises_c_host.c` runs each directive of the file with the
/// choices of its directive: the turns that the host picks and the turn
/// from which it cancels the root. The runs that end print what the oracle
/// gives, at both widths, unoptimized and optimized. Each run that comes to
/// rest is run alone: the process is stopped by a signal (the trap of
/// `@vn2_deadlock`, [R7]), after the events before the rest.
#[test]
fn a_c_host_runs_a_program_with_a_promise_as_the_oracle_does() {
    let (program, specs) = script::native_runs(SOURCE).unwrap_or_else(|error| panic!("{error}"));
    check::check(&program)
        .unwrap_or_else(|error| panic!("{error}"))
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    // The table of the driver, as the directives give it.
    let table: Vec<(&str, Vec<usize>, Option<u64>)> = specs
        .iter()
        .map(|spec| (spec.entry.as_str(), spec.turns.clone(), spec.cancel_at_turn))
        .collect();
    assert_eq!(
        table,
        [
            ("relay", vec![], None),
            ("relay", vec![1], None),
            ("relay", vec![], Some(1)),
            ("relay", vec![], Some(2)),
            ("relay", vec![], Some(3)),
            ("rests", vec![], None),
            ("rests", vec![], Some(1)),
            ("rests", vec![], Some(2)),
            ("rests", vec![], Some(3)),
        ]
    );
    let directory = std::env::temp_dir().join(format!("vn2-promise-c-host-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("host.c"), DRIVER).expect("written");
    for usize_bits in [32, 64] {
        let mut ending = Vec::new();
        let mut resting = Vec::new();
        for (index, spec) in specs.iter().enumerate() {
            let (trace, end) = observed(&program, spec, usize_bits);
            if matches!(end, End::Deadlocked) {
                resting.push((index, trace));
            } else {
                ending.extend(trace);
                ending.push(end.to_string());
            }
        }
        assert_eq!(
            resting.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
            [5, 8]
        );
        let header = codegen::emit_c_header(&program, usize_bits);
        let entries: Vec<&str> = header
            .lines()
            .filter(|line| line.starts_with("int32_t vn2_call_"))
            .collect();
        assert_eq!(entries.len(), 2, "{header}");
        assert!(entries[0].starts_with("int32_t vn2_call_relay("));
        assert!(entries[1].starts_with("int32_t vn2_call_rests("));
        std::fs::write(directory.join("module.h"), header).expect("written");
        let code =
            codegen::emit_llvm(&program, usize_bits).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(directory.join("module.ll"), code).expect("written");
        for level in ["-O0", "-O2"] {
            let built = Command::new("clang")
                .current_dir(&directory)
                .args([
                    level,
                    "-std=c11",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-Wno-override-module",
                    "module.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .expect("clang runs");
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let at = format!("usize {usize_bits}, {level}");
            let ran = Command::new(directory.join("host")).output().expect("runs");
            assert!(
                ran.status.success(),
                "{at}: {:?} {}",
                ran.status,
                String::from_utf8_lossy(&ran.stderr)
            );
            let lines: Vec<String> = String::from_utf8_lossy(&ran.stdout)
                .lines()
                .map(str::to_string)
                .collect();
            assert_eq!(lines, ending, "{at}");
            for (index, trace) in &resting {
                let ran = Command::new(directory.join("host"))
                    .arg(index.to_string())
                    .output()
                    .expect("runs");
                // A trap: SIGTRAP on arm64, SIGILL on x86-64.
                assert!(
                    matches!(ran.status.signal(), Some(4 | 5)),
                    "{at}, run {index}: {:?} {}",
                    ran.status,
                    String::from_utf8_lossy(&ran.stderr)
                );
                let lines: Vec<String> = String::from_utf8_lossy(&ran.stdout)
                    .lines()
                    .map(str::to_string)
                    .collect();
                assert_eq!(&lines, trace, "{at}, run {index}");
            }
        }
    }
    std::fs::remove_dir_all(&directory).expect("removed");
}
