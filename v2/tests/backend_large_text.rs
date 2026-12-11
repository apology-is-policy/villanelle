//! Unsigned byte offsets in a native trim and interpolation result.
use std::{fs, path::PathBuf, process::Command};
use villanelle_v2::{check, codegen, surface};

#[path = "support/settings.rs"]
mod comparisons;

#[test]
fn trim_and_assemble_text_across_the_upper_half_of_usize32() {
    let source = include_str!("backend_large_text/operations.rails");
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/backend_large_text/operations.rails"
    );
    let (source, runs) = source.split_once("//! run ").unwrap();
    comparisons::check_native_cases(file, source, &format!("//! run {runs}"), 5);
    let program = surface::elaborate_file(file).unwrap().resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_large_text_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let host = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/backend_large_text/host.c");
    for width in [32, 64] {
        fs::write(
            dir.join("module.ll"),
            codegen::emit_llvm(&program, width).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("module.h"),
            codegen::emit_c_header(&program, width),
        )
        .unwrap();
        for level in ["-O0", "-O2"] {
            let mut cc = Command::new("clang");
            cc.current_dir(&dir).args([
                level,
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wno-override-module",
                "-I.",
            ]);
            let system_copy = width == 32
                && level == "-O2"
                && std::env::var_os("VN2_MATERIALIZE_LARGE_TEXT").is_some();
            if cfg!(target_os = "linux") && !system_copy {
                cc.args([
                    "-DSPARSE_COPY",
                    "-Wl,--wrap=malloc,--wrap=free,--wrap=memcpy",
                ]);
            }
            let built = cc
                .arg(&host)
                .args(["module.ll", "-o", "host"])
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{width}/{level}: {}",
                String::from_utf8_lossy(&built.stderr)
            );
            let ran = Command::new(dir.join("host")).output().unwrap();
            assert!(
                ran.status.success(),
                "{width}/{level}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}
