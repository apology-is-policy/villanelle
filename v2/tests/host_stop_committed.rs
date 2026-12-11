//! RB27. A ready host outcome already transferred its inputs and bound its
//! results. Stopping that member releases the latter before its activation.
use std::{fs, process::Command};
use villanelle_v2::{check, codegen, script};

const CORE: &str = include_str!("host_stop_committed/stop.core");
const HOST: &str = include_str!("host_stop_committed/host.c");

#[test]
fn stop_of_a_pending_or_completed_host_wait_keeps_the_owner_and_its_identity() {
    let cancellable = CORE
        .replace(
            "ok {output : lease} }",
            "ok {output : lease} │ cancelled {} }",
        )
        .replace("▸ ok {output}", "▸ ok {output} │ cancelled {}");
    let dir = std::env::temp_dir().join(format!("vn2_rb27_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("host.c"), HOST).unwrap();
    for source in [CORE, &cancellable] {
        let (program, specs) = script::native_runs(source).unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
        let checked = script::check(source);
        assert_eq!((checked.runs, checked.compared), (4, 4));
        assert!(checked.failures.is_empty(), "{:?}", checked.failures);
        for bits in [32, 64] {
            fs::write(
                dir.join("module.ll"),
                codegen::emit_llvm(&program, bits).unwrap(),
            )
            .unwrap();
            fs::write(dir.join("module.h"), codegen::emit_c_header(&program, bits)).unwrap();
            for level in [0, 2] {
                let counted = codegen::run_native_counted(&program, &specs, bits, level).unwrap();
                assert_eq!(counted.runs.len(), specs.len());
                for ((end, events), line) in counted
                    .runs
                    .iter()
                    .zip(source.lines().filter(|l| l.starts_with("//! run ")))
                {
                    let trace = events
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("; ");
                    assert_eq!(
                        format!("{end} trace [{trace}]"),
                        line.split_once(" => ").unwrap().1
                    );
                }
                let mut clang = Command::new("clang");
                clang.current_dir(&dir).args([
                    &format!("-O{level}"),
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-Wno-override-module",
                ]);
                // LeakSanitizer observes the owned C fault string which no
                // language resource callback can see.
                if cfg!(target_os = "linux") {
                    clang.arg("-fsanitize=address");
                }
                let build = clang
                    .args(["module.ll", "host.c", "-o", "host"])
                    .output()
                    .unwrap();
                assert!(
                    build.status.success(),
                    "{}",
                    String::from_utf8_lossy(&build.stderr)
                );
                let run = Command::new(dir.join("host"))
                    .env("ASAN_OPTIONS", "detect_leaks=1")
                    .output()
                    .unwrap();
                assert!(
                    run.status.success(),
                    "usize{bits} -O{level}: {}",
                    String::from_utf8_lossy(&run.stderr)
                );
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
