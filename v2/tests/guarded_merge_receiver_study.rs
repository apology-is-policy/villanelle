//! Private qualification of two optional native lowerings of the same checked comparator.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use villanelle_v2::oracle::FrameRefusal;
use villanelle_v2::typed::{Program, Type};
use villanelle_v2::{check, codegen, load_surface_file};

fn directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../experiments/collections_review/merge_rule_eligibility")
}

fn load(path: &Path) -> Program {
    let program = load_surface_file(path.to_str().unwrap()).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    program
}

fn control_body(ir: &str, id: usize) -> &str {
    let marker = format!("define internal fastcc i32 @vn2_ctrl_{id}(");
    let definition = ir.split_once(&marker).unwrap().1;
    definition.split_once("\n}").unwrap().0
}

fn study_mode() -> String {
    if option_env!("VN2_ENABLE_MERGE_RECEIVER_STUDY") == Some("1") {
        std::env::var("VN2_MERGE_RECEIVER_STUDY").unwrap_or_default()
    } else {
        String::new()
    }
}

fn candidates(program: &Program) -> BTreeMap<String, usize> {
    (0..program.controls.len())
        .filter_map(|merge| {
            let compare = program.guarded_merge_comparator(merge)?;
            let Type::Struct(_, receiver) = program.controls[compare].parameters[0].ty.deref_type()
            else {
                panic!("unexpected comparator receiver type")
            };
            Some((receiver.clone(), merge))
        })
        .collect()
}

#[test]
fn the_selected_merge_uses_only_a_closed_field_read_from_the_supplied_record() {
    let program = load(&directory().join("consumer.rails"));
    let candidates = candidates(&program);
    assert_eq!(
        candidates.keys().map(String::as_str).collect::<Vec<_>>(),
        ["audited", "delegated", "lent", "paired", "tariff"],
    );
    let mode = study_mode();
    for width in [32, 64] {
        let ir = codegen::emit_llvm(&program, width).unwrap();
        for (receiver, id) in &candidates {
            let body = control_body(&ir, *id);
            assert!(body.contains("merge.reserve:"));
            let copy = receiver == "tariff" && mode == "copy";
            let split = receiver == "tariff" && mode == "split";
            for side in ["front", "back"] {
                assert_eq!(body.contains(&format!("%{side}.receiver = alloca")), copy);
                assert_eq!(body.contains(&format!("{side}.true.loop:")), split);
                assert_eq!(body.contains(&format!("{side}.false.loop:")), split);
                if copy || split {
                    let start = body.find(&format!("\n{side}.start:")).unwrap();
                    let transfer = start + body[start..].find("call void @llvm.memcpy").unwrap();
                    let load = body
                        .find(&format!("%{side}.bit = load i1, ptr %rule"))
                        .unwrap();
                    assert!(body.find("merge.reserve:").unwrap() < transfer && transfer < load);
                }
            }
        }
        let refused = FrameRefusal {
            callee: "ordered_rows".into(),
            after: 0,
        };
        let ir =
            codegen::emit_native_harness_with_frame_refusal(&program, &[], width, Some(&refused))
                .unwrap();
        assert!(!ir.contains("merge.reserve:") && !ir.contains("@vn2_merge_rule_"));
    }
}

#[test]
fn empty_nonboolean_and_computed_rule_values_use_the_general_path() {
    let dir = directory();
    let mut source = std::fs::read_to_string(dir.join("profile.rails")).unwrap();
    let canonical = Path::new(env!("CARGO_MANIFEST_DIR")).join("library/ordering.rails");
    source = source.replace(
        "../../../v2/library/ordering.rails",
        canonical.to_str().unwrap(),
    );
    let temporary =
        std::env::temp_dir().join(format!("vn2_reader_eligibility_{}", std::process::id()));
    std::fs::create_dir_all(&temporary).unwrap();
    for (name, variant) in [
        (
            "empty",
            source
                .replace("direction {down: bool}", "direction {}")
                .replace("? rule.down →", "? false →"),
        ),
        (
            "integer",
            source
                .replace("direction {down: bool}", "direction {down: u32}")
                .replace("? rule.down →", "? rule.down = 1 →"),
        ),
        (
            "computed",
            source.replace("? rule.down →", "? rule.down ∨ false →"),
        ),
    ] {
        let path = temporary.join(format!("{name}.rails"));
        std::fs::write(&path, variant).unwrap();
        let program = load(&path);
        let candidates = candidates(&program);
        assert_eq!(candidates.len(), 1);
        let ir = codegen::emit_llvm(&program, 64).unwrap();
        let body = control_body(&ir, *candidates.get("direction").unwrap());
        assert!(body.contains("merge.reserve:"));
        assert!(!body.contains("front.true.loop:") && !body.contains("%front.receiver = alloca"));
    }
    std::fs::remove_dir_all(temporary).unwrap();
}
