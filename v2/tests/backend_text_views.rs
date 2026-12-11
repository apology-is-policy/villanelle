//! Shared text is a byte span. A C input can still be an ordinary string
//! header and the C caller owns the returned descriptor.

use std::{fs, process::Command};

#[path = "support/settings.rs"]
mod comparisons;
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
        assert!(ir.contains(&format!("%vn2.slice = type {{ ptr, i{bits} }}")));
        if let Some(id) = program.control("range") {
            let signature = format!(
                "define internal fastcc i32 @vn2_ctrl_{id}(%vn2.slice %p0, i{bits} %p1, i{bits} %p2, ptr %out_0_0)"
            );
            assert!(ir.contains(&signature), "{signature}");
            assert!(header.contains(&format!("int32_t vn2_call_range(const struct vn2_string * s, uint{bits}_t a, uint{bits}_t b, struct vn2_text_span *out_0_slice_0);")));
        }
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
            let ran = Command::new(dir.join("host"))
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

#[test]
fn suspended_host_script_returns_a_place_in_an_exclusive_view() {
    let source = include_str!("backend_text_views/aggregate.rails");
    let (source, case) = source.split_once("//! run ").unwrap();
    comparisons::check_native_cases(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/backend_text_views/aggregate.rails"
        ),
        source,
        &format!("//! run {case}"),
        1,
    );
}

#[test]
fn scripted_host_can_lend_a_valid_part_of_the_argument() {
    use villanelle_v2::{differential, host, oracle, script};
    let elab = surface::elaborate_file(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/backend_text_views/whole.rails"
    ))
    .unwrap();
    let (typed, mut runs) = script::native_surface_runs(&elab,
        "//! run read_host(\"a🦊z\") with [observe -> returned {&input}] => done returned {\"a🦊z\"}"
    ).unwrap();
    let host::Completion::Returned { payload, .. } = &mut runs[0].answers[0].1.completion else {
        unreachable!()
    };
    let oracle::Value::Ref { place, .. } = &mut payload[0] else {
        unreachable!()
    };
    place.steps.push(oracle::RuntimeStep::Range(1, 5));
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        let run = &runs[0];
        let mut replies = host::Script {
            answers: run.answers.clone().into(),
        };
        let result = differential::compare(
            &typed,
            &run.entry,
            run.arguments.clone(),
            &mut replies,
            &run.config(bits),
        );
        assert_eq!(result.verdict, differential::Verdict::Same);
        assert!(replies.answers.is_empty());
        assert_eq!(result.oracle.end.to_string(), "done returned {\"🦊\"}");
        for level in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, level).unwrap();
            assert_eq!(actual[0].0.to_string(), result.oracle.end.to_string());
            assert_eq!(actual[0].1, result.oracle.trace);
        }
    }
}
