//! Exercise the reserved UTF-8 step through generated C entry points.
use std::{fs, process::Command};
use villanelle_v2::{check, codegen};

const SOURCE: &str = r#"
control step(s : &string, i : usize) ■ {found {value : u32, next : usize} │ finished {}}
    ⊤ ▷ d : Δ $text_step(s, i) ▸ found {v, n} │ finished {}
    d.found ▷ ■ found {v, n}
    d.finished ▷ ■ finished {}

control window(s : &string, a : usize, b : usize, i : usize)
    ⊢ a ≤ b ∧ b ≤ len(s) ∧ is_scalar_boundary(s, a) ∧ is_scalar_boundary(s, b)
    ■ {found {value : u32, next : usize} │ finished {}}
    ⊤ ▷ slice : &string := &s[a..b]
    ⊤ ▷ d : Δ $text_step(slice, i) ▸ found {v, n} │ finished {}
    d.found ▷ ■ found {v, n}
    d.finished ▷ ■ finished {}
"#;

#[test]
fn every_unicode_scalar_continuation_and_bounded_read() {
    let program = villanelle_v2::load(SOURCE).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_text_step_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // Rust's Unicode scalar type and UTF-8 encoder construct the independent input.
    let all: String = (0..=0x10ffff).filter_map(char::from_u32).collect();
    fs::write(dir.join("scalars.utf8"), all.as_bytes()).unwrap();
    fs::write(
        dir.join("host.c"),
        include_str!("backend_text_step/scalars.c"),
    )
    .unwrap();
    for bits in [32, 64] {
        let ir = codegen::emit_llvm(&program, bits).unwrap();
        let ir = ir
            .replace("@malloc(", "@unexpected_malloc(")
            .replace("@realloc(", "@unexpected_realloc(")
            .replace("@free(", "@unexpected_free(");
        // Clang's sanitizer needs this attribute on functions from an LLVM input.
        let ir: String = ir
            .lines()
            .map(|line| {
                if line.starts_with("define ") && line.ends_with(" {") {
                    format!("{} sanitize_address {{\n", &line[..line.len() - 2])
                } else {
                    format!("{line}\n")
                }
            })
            .collect();
        fs::write(dir.join("module.ll"), ir).unwrap();
        fs::write(dir.join("module.h"), codegen::emit_c_header(&program, bits)).unwrap();
        for level in ["-O0", "-O2"] {
            let built = Command::new("clang")
                .current_dir(&dir)
                .args([
                    level,
                    "-std=c11",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-Wno-override-module",
                    "-fsanitize=address",
                    "-fno-omit-frame-pointer",
                    &format!("-DVN_BITS={bits}"),
                    "module.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let ran = Command::new(dir.join("host"))
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "usize {bits} {level}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
