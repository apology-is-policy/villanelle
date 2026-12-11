//! Shared text is a byte span. A C input can still be an ordinary string
//! header and the C caller owns the returned descriptor.

use std::{fs, path::Path, process::Command};
use villanelle_v2::{check, codegen, surface};

fn c_runs(source: &str, host: &str, name: &str) {
    let program = surface::elaborate_file(source).unwrap().resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_text_view_{}_{name}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for bits in [32, 64] {
        let header = codegen::emit_c_header(&program, bits);
        let ir = codegen::emit_llvm(&program, bits).unwrap();
        assert!(header.contains("vn2_text_span;"), "{header}");
        fs::write(dir.join("module.ll"), ir).unwrap();
        fs::write(dir.join("module.h"), header).unwrap();
        fs::write(dir.join("host.c"), host).unwrap();
        for level in ["-O0", "-O2"] {
            let mut cc = Command::new("clang");
            cc.current_dir(&dir).args([
                level,
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wno-override-module",
            ]);
            if cfg!(target_os = "linux") {
                cc.arg("-fsanitize=address");
            }
            let built = cc
                .args(["module.ll", "host.c", "-o", "host"])
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let ran = Command::new(dir.join(Path::new("host")))
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{bits} {level}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn existing_whole_text_input_and_return_after_the_call() {
    c_runs(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/backend_text_views/whole.rails"
        ),
        include_str!("backend_text_views/whole.c"),
        "whole",
    );
}

#[test]
fn legacy_nested_view_inputs_and_caller_owned_result_fields() {
    c_runs(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/backend_text_views/aggregate.rails"
        ),
        include_str!("backend_text_views/aggregate.c"),
        "aggregate",
    );
}

#[test]
fn utf8_boundary_and_proved_ranges_preserve_the_callers_bytes() {
    c_runs(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/backend_text_views/ranges.rails"
        ),
        include_str!("backend_text_views/ranges.c"),
        "ranges",
    );
}
