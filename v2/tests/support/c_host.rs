use std::{fs, process::Command};
use villanelle_v2::{check, codegen, surface, typed};

pub fn run(
    source: &str,
    host: &str,
    name: &str,
    inspect: impl Fn(&typed::Program, u32, &str, &str),
) {
    let program = surface::elaborate_file(source).unwrap().resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_c_host_{}_{name}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for bits in [32, 64] {
        let header = codegen::emit_c_header(&program, bits);
        let ir = codegen::emit_llvm(&program, bits).unwrap();
        inspect(&program, bits, &header, &ir);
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
