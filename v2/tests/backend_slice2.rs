//! Slice 2 Phase 4 conformance, differential, and paired native-performance
//! tests for Theorem 4 expansion (`expand`) and the typed LLVM IR + C ABI
//! backend (`codegen`).

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command as ProcessCommand;
use villanelle_v2::codegen::{
    NativeRunSpec, emit_c_header, emit_llvm, emit_native_harness_llvm, harness_holds_as_tree,
    run_native_batch, run_native_counted, run_native_ir,
};
use villanelle_v2::host::{Answer, Completion, Script};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, Value, run};
use villanelle_v2::syntax::{Command as SynCommand, Declaration, Statement as SynStatement};
use villanelle_v2::{check, erased, expand, resolve, script, surface, text};

fn slice2_surface_files() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/slice2_surface");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).expect("tests/slice2_surface") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|ext| ext == "rails") {
            let name = path
                .file_name()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            out.push((name, std::fs::read_to_string(&path).expect("readable")));
        }
    }
    out.sort();
    out
}

/// No decision on a defined control is left, but on the callees in `kept`:
/// those that the expansion keeps because they reach themselves.
fn assert_no_expandable_defined_calls(tree: &villanelle_v2::syntax::Program, kept: &[String]) {
    let defined: HashSet<String> = tree
        .declarations
        .iter()
        .filter_map(|d| match d {
            Declaration::Control(c) if !c.external && !kept.contains(&c.name) => {
                Some(c.name.clone())
            }
            _ => None,
        })
        .collect();

    fn check_stmts(stmts: &[SynStatement], defined: &HashSet<String>) {
        for s in stmts {
            match &s.command {
                SynCommand::Decide { operation, .. } => {
                    assert!(
                        !defined.contains(operation),
                        "expanded body still contains expandable call to defined control `{operation}`"
                    );
                }
                SynCommand::Loop { body, .. } => check_stmts(body, defined),
                SynCommand::Boundary {
                    body, contingency, ..
                } => {
                    check_stmts(body, defined);
                    check_stmts(contingency, defined);
                }
                _ => {}
            }
        }
    }

    for decl in &tree.declarations {
        match decl {
            Declaration::Control(c) if !c.external => check_stmts(&c.body, &defined),
            Declaration::Boundary(b) => {
                check_stmts(&b.body, &defined);
                check_stmts(&b.contingency, &defined);
            }
            _ => {}
        }
    }
}

fn verify_native_specs(
    label: &str,
    program: &villanelle_v2::typed::Program,
    specs: &[NativeRunSpec],
    usize_bits: u32,
) {
    let config = Config {
        fuel: 200_000,
        ..Config::with_usize_bits(usize_bits)
    };

    let mut expected = Vec::with_capacity(specs.len());
    // Each run is held to what the oracle's leaves behind its borrowed
    // arguments (core, section 6.11).
    let mut held = Vec::with_capacity(specs.len());
    for (idx, spec) in specs.iter().enumerate() {
        let config = Config {
            capacity: spec.capacity.map(Int::from_u64),
            ..config.clone()
        };
        let mut o_host = Script {
            answers: spec.answers.iter().cloned().collect(),
        };
        let mut e_host = Script {
            answers: spec.answers.iter().cloned().collect(),
        };
        let oracle_out = run(
            program,
            &spec.entry,
            spec.arguments.clone(),
            &mut o_host,
            &config,
        );
        let erased_out = erased::run(
            program,
            &spec.entry,
            spec.arguments.clone(),
            &mut e_host,
            &config,
        );
        let expected_end = match &oracle_out.end {
            End::Done {
                alternative,
                payload,
            } => erased::End::Done {
                alternative: alternative.clone(),
                payload: payload.clone(),
            },
            End::Faulted(msg) => erased::End::Faulted(msg.clone()),
            End::Terminated(status) => erased::End::Terminated(*status),
            End::Exhausted => erased::End::Exhausted,
            other => panic!(
                "{label} run {idx} ({}, usize={usize_bits}) did not finish cleanly in oracle: {other}",
                spec.entry
            ),
        };
        assert_eq!(
            format!("{}", erased_out.end),
            format!("{expected_end}"),
            "{label} run {idx} ({}, usize={usize_bits}): oracle vs erased outcome mismatch",
            spec.entry
        );
        assert_eq!(
            erased_out.trace, oracle_out.trace,
            "{label} run {idx} ({}, usize={usize_bits}): oracle vs erased trace mismatch",
            spec.entry
        );
        held.push(spec.clone().held_to(&oracle_out));
        expected.push((expected_end, oracle_out.trace));
    }

    let native_o0 = run_native_batch(program, &held, usize_bits, 0)
        .unwrap_or_else(|e| panic!("{label} (usize={usize_bits}, -O0) failed:\n{e}"));
    let native_o2 = run_native_batch(program, &held, usize_bits, 2)
        .unwrap_or_else(|e| panic!("{label} (usize={usize_bits}, -O2) failed:\n{e}"));

    assert_eq!(native_o0.len(), expected.len(), "{label} -O0 count");
    assert_eq!(native_o2.len(), expected.len(), "{label} -O2 count");

    for (i, ((exp_end, exp_trace), ((o0_end, o0_tr), (o2_end, o2_tr)))) in expected
        .iter()
        .zip(native_o0.iter().zip(native_o2.iter()))
        .enumerate()
    {
        assert_eq!(
            format!("{o0_end}"),
            format!("{exp_end}"),
            "{label} run {i} ({}, usize={usize_bits}): native -O0 outcome mismatch",
            specs[i].entry
        );
        assert_eq!(
            o0_tr, exp_trace,
            "{label} run {i} ({}, usize={usize_bits}): native -O0 trace mismatch",
            specs[i].entry
        );
        assert_eq!(
            format!("{o2_end}"),
            format!("{exp_end}"),
            "{label} run {i} ({}, usize={usize_bits}): native -O2 outcome mismatch",
            specs[i].entry
        );
        assert_eq!(
            o2_tr, exp_trace,
            "{label} run {i} ({}, usize={usize_bits}): native -O2 trace mismatch",
            specs[i].entry
        );
    }
}

fn u32_val(v: u32) -> Value {
    Value::Int(Int::from_u64(u64::from(v)))
}

fn res_val(name: &str, id: u64) -> Value {
    Value::Resource {
        ty: 0,
        name: name.to_string(),
        id,
    }
}

fn ans(alt: &str, payload: Vec<Value>) -> Answer {
    Answer::returned(alt.to_string(), payload)
}

#[test]
fn slice_two_theorem_4_expansion_preserves_checking_and_semantics() {
    // 1. Every `.rails` file of slice 2 expands, re-parses, checks with
    //    kernel-validated certificates, and passes every `//! run` directive
    //    identically. A use of a generic declaration names its instance first,
    //    as `vn2 expand` has it (`empty_vectors.rails`).
    //    A decision on a control that reaches itself is kept (RB8), and only
    //    `boxes.rails` has one: its recursive control stays a call.
    for (name, source) in slice2_surface_files() {
        let tree = surface::elaborate_with_warnings(&source)
            .unwrap()
            .closed_program()
            .unwrap();
        let expansion = expand::expansion(&tree).unwrap();
        let mut kept: Vec<String> = expansion
            .kept
            .iter()
            .map(|kept| {
                assert_eq!(kept.reason, expand::Reason::Recursive, "{name}: {kept}");
                kept.callee.clone()
            })
            .collect();
        kept.sort();
        kept.dedup();
        let recursive: &[&str] = if name == "boxes.rails" {
            &["size"]
        } else {
            &[]
        };
        assert_eq!(kept, recursive, "{name}");
        let expanded = expansion.program;
        assert_no_expandable_defined_calls(&expanded, &kept);

        let printed = expanded.print();
        let reparsed = text::parse(&printed)
            .unwrap_or_else(|e| panic!("{name}: expanded core failed to re-parse: {e}\n{printed}"));
        let resolved = resolve::resolve(&reparsed)
            .unwrap_or_else(|e| panic!("{name}: expanded core failed to resolve: {e}\n{printed}"));
        let checked = check::check(&resolved)
            .unwrap_or_else(|e| panic!("{name}: expanded core failed check: {e}\n{printed}"));
        checked.revalidate().unwrap();

        let directives_tail: Vec<&str> = source
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                t.starts_with("//!") || t.starts_with("┄!")
            })
            .collect();
        let with_directives = format!("{printed}\n{}\n", directives_tail.join("\n"));
        let report = script::check(&with_directives);
        assert!(
            report.failures.is_empty(),
            "{name}: expanded directives failed: {:?}\n{with_directives}",
            report.failures
        );
    }

    // 2. Dedicated Slice 2 expansion case exercising `&τ` shared borrow (both
    //    place and rvalue temp), `&~τ` exclusive borrow + `old(y)` / `len(old(y))`
    //    postconditions, resources (`on fault release`), faults, and a named boundary.
    let borrow_and_fault_source = r#"
copy struct point {x: u32, y: u32}
struct labeled {tag: string, value: u32}

extern resource conn on fault release
extern control open_conn() ■ opened {c: conn} uses net
extern control close_conn(c: conn) ■ closed uses net

control read_labeled(item: &labeled) ■ ok {v: u32} ⇐ v = item.value
│ ■ ok {item.value}
╵

control read_str(s: &string) ■ ok {n: usize} ⇐ n = len(s)
│ ■ ok {len(s)}
╵

control push_point(pts: &~[point], p: point)
    ■ pushed ⇐ len(pts) = len(old(pts)) + 1
│ pts.push(p)
│ ■ pushed
╵

control with_conn(fail_now: bool) ■ ok faults uses net
│ Δ open_conn(): opened {c}
│ ? fail_now → fault "callee failed"
│ close_conn(▾c)
│ ■ ok
╵

contingent control log_msg(tag: &string, msg: &string) ■ done uses console.write
│ emit(tag)
│ emit(msg)
│ ■ done
╵

boundary guarded_job(tag: string, fail_now: bool) retains tag
│ Δ with_conn(fail_now): ok
│ terminate
╵
contingency (m: string)
│ log_msg(tag, m)
│ terminate
╵

control run_all(fail_now: bool) ■ done {total: u32, count: usize, slen: usize} uses net, console.write
│ ~pts: [point] := [point {1, 2}]
│ push_point(&~pts, point {3, 4})
│ item: labeled := labeled {"lbl", 10}
│ Δ read_labeled(item): ok {v1}
│ Δ read_str(trim("  hello  ")): ok {v2}
│ supervise guarded_job("job", fail_now)
│ p1: point := pts[1]
│ ■ done {(p1.x mod 10000) + (p1.y mod 10000) + v1, len(pts), v2}
╵
"#;
    let orig_tree = surface::elaborate(borrow_and_fault_source).unwrap();
    let orig_prog = resolve::resolve(&orig_tree).unwrap();
    let orig_checked = check::check(&orig_prog).unwrap();
    orig_checked.revalidate().unwrap();

    let exp_tree = expand::expand(&orig_tree).unwrap();
    assert_no_expandable_defined_calls(&exp_tree, &[]);
    let exp_printed = exp_tree.print();
    let exp_reparsed = text::parse(&exp_printed)
        .unwrap_or_else(|e| panic!("expanded borrow/fault failed to parse: {e}\n{exp_printed}"));
    let exp_prog = resolve::resolve(&exp_reparsed)
        .unwrap_or_else(|e| panic!("expanded borrow/fault failed to resolve: {e}\n{exp_printed}"));
    let exp_checked = check::check(&exp_prog)
        .unwrap_or_else(|e| panic!("expanded borrow/fault failed check: {e}\n{exp_printed}"));
    exp_checked.revalidate().unwrap();

    let specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "run_all".to_string(),
            arguments: vec![Value::Bool(false)],
            arithmetic: false,
            answers: vec![
                (
                    "open_conn".to_string(),
                    ans("opened", vec![res_val("conn", 1)]),
                ),
                ("close_conn".to_string(), ans("closed", vec![])),
            ],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "run_all".to_string(),
            arguments: vec![Value::Bool(true)],
            arithmetic: false,
            answers: vec![(
                "open_conn".to_string(),
                ans("opened", vec![res_val("conn", 2)]),
            )],
        },
    ];
    verify_native_specs("borrow_and_fault_orig", &orig_prog, &specs, 64);
    verify_native_specs("borrow_and_fault_exp", &exp_prog, &specs, 64);
}

#[test]
fn slice_two_phase_4_ir_and_c_abi_erasure() {
    let rec_prog =
        villanelle_v2::load_surface(include_str!("slice2_surface/records_and_variants.rails"))
            .unwrap();
    let col_prog =
        villanelle_v2::load_surface(include_str!("slice2_surface/collections_and_foreach.rails"))
            .unwrap();
    let res_prog =
        villanelle_v2::load_surface(include_str!("slice2_surface/show_file_resource.rails"))
            .unwrap();
    let bnd_prog =
        villanelle_v2::load_surface(include_str!("slice2_surface/boundaries_and_faults.rails"))
            .unwrap();

    let rec_ir = emit_llvm(&rec_prog, 64).unwrap();
    let rec_hdr = emit_c_header(&rec_prog, 64);
    let col_ir = emit_llvm(&col_prog, 64).unwrap();
    let col_ir_32 = emit_llvm(&col_prog, 32).unwrap();
    let res_ir = emit_llvm(&res_prog, 64).unwrap();
    let res_hdr = emit_c_header(&res_prog, 64);
    let bnd_ir = emit_llvm(&bnd_prog, 64).unwrap();
    let bnd_hdr = emit_c_header(&bnd_prog, 64);

    // [R1]: Flat static native representations, zero dynamic Value wrapper.
    assert!(rec_ir.contains("%vn2.struct.0 = type { i32, i32 }"));
    assert!(rec_ir.contains("%vn2.variant.1 = type { i32, ["));
    // Unit variant `op` lowers directly to `i32`, never to a struct type.
    assert!(!rec_ir.contains("%vn2.variant.0 = type"));
    assert!(!rec_ir.contains("Value"));
    assert!(col_ir.contains("%vn2.vec = type { ptr, i64, i64 }"));
    assert!(col_ir.contains("%vn2.map = type { ptr, i64, i64 }"));
    assert!(col_ir.contains("%vn2.string = type { ptr, i64, i64 }"));
    assert!(col_ir_32.contains("%vn2.vec = type { ptr, i32, i32 }"));

    // [R2]: `⊥` compiles directly to `unreachable`, and indexing emits no bounds trap.
    assert!(col_ir.contains("unreachable"));
    assert!(!col_ir.contains("oob"));

    // [R4]/[R5]: Static history-bit release (`@vn2_release_conn`) and drop (`@vn2_drop_`),
    // zero runtime moved-flag arrays.
    assert!(bnd_ir.contains("declare void @vn2_release_conn(ptr)"));
    assert!(bnd_ir.contains("call void @vn2_release_conn("));
    assert!(res_ir.contains("declare void @vn2_builtin_emit(ptr)"));
    assert!(!bnd_ir.contains("moved_flag"));
    assert!(!res_ir.contains("moved_flag"));

    // Typed C ABI header declarations for structs, variants, resources, emit, and faults.
    assert!(
        rec_hdr.contains(
            "typedef struct vn2_struct_point { uint32_t x; uint32_t y; } vn2_struct_point;"
        )
    );
    assert!(rec_hdr.contains("typedef struct vn2_variant_shape {"));
    assert!(res_hdr.contains("void vn2_release_file_handle(void *handle);"));
    assert!(res_hdr.contains("void vn2_builtin_emit(const struct vn2_string *text);"));
    assert!(bnd_hdr.contains("#define VN2_FAULT (-1)"));
    assert!(bnd_hdr.contains("void vn2_release_conn(void *handle);"));
    assert!(bnd_hdr.contains("struct vn2_string *out_fault"));
}

#[test]
fn slice_two_surface_programs_agree_across_oracle_erased_expanded_and_native() {
    let cases: Vec<(&str, &str, Vec<NativeRunSpec>)> = vec![
        (
            "records_and_variants.rails",
            include_str!("slice2_surface/records_and_variants.rails"),
            vec![
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "eval_op".to_string(),
                    arguments: vec![
                        Value::Variant {
                            ty: 0,
                            name: "op".to_string(),
                            constructor: 0,
                            constructor_name: "add".to_string(),
                            fields: vec![],
                        },
                        u32_val(6),
                        u32_val(7),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "eval_op".to_string(),
                    arguments: vec![
                        Value::Variant {
                            ty: 0,
                            name: "op".to_string(),
                            constructor: 1,
                            constructor_name: "sub".to_string(),
                            fields: vec![],
                        },
                        u32_val(4),
                        u32_val(9),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "eval_op".to_string(),
                    arguments: vec![
                        Value::Variant {
                            ty: 0,
                            name: "op".to_string(),
                            constructor: 2,
                            constructor_name: "mul".to_string(),
                            fields: vec![],
                        },
                        u32_val(4),
                        u32_val(5),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "describe_shape".to_string(),
                    arguments: vec![
                        Value::Variant {
                            ty: 1,
                            name: "shape".to_string(),
                            constructor: 0,
                            constructor_name: "circle".to_string(),
                            fields: vec![u32_val(4)],
                        },
                        Value::String("  circle  ".to_string()),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "describe_shape".to_string(),
                    arguments: vec![
                        Value::Variant {
                            ty: 1,
                            name: "shape".to_string(),
                            constructor: 1,
                            constructor_name: "rect".to_string(),
                            fields: vec![u32_val(3), u32_val(5)],
                        },
                        Value::String(" box ".to_string()),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
            ],
        ),
        (
            "collections_and_foreach.rails",
            include_str!("slice2_surface/collections_and_foreach.rails"),
            vec![
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "sum_vector".to_string(),
                    arguments: vec![Value::Vector(vec![
                        u32_val(1),
                        u32_val(2),
                        u32_val(3),
                        u32_val(4),
                    ])],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "forward_captured".to_string(),
                    arguments: vec![
                        Value::Vector(vec![u32_val(2), u32_val(8), u32_val(5)]),
                        u32_val(6),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "forward_captured".to_string(),
                    arguments: vec![
                        Value::Vector(vec![u32_val(1), u32_val(2), u32_val(3)]),
                        u32_val(10),
                    ],
                    arithmetic: false,
                    answers: vec![],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "collect_and_map".to_string(),
                    arguments: vec![],
                    arithmetic: false,
                    answers: vec![],
                },
            ],
        ),
        (
            "show_file_resource.rails",
            include_str!("slice2_surface/show_file_resource.rails"),
            vec![
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "show_file".to_string(),
                    arguments: vec![Value::String("notes.txt".to_string())],
                    arithmetic: false,
                    answers: vec![
                        (
                            "open".to_string(),
                            ans("opened", vec![res_val("file_handle", 1)]),
                        ),
                        (
                            "read".to_string(),
                            ans("data", vec![Value::String("hello".to_string())]),
                        ),
                        ("close".to_string(), ans("closed", vec![])),
                        (
                            "decode_utf8".to_string(),
                            ans("text", vec![Value::String("hello".to_string())]),
                        ),
                    ],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "show_file".to_string(),
                    arguments: vec![Value::String("absent.txt".to_string())],
                    arithmetic: false,
                    answers: vec![("open".to_string(), ans("not_found", vec![]))],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "show_file".to_string(),
                    arguments: vec![Value::String("secret.txt".to_string())],
                    arithmetic: false,
                    answers: vec![("open".to_string(), ans("denied", vec![]))],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "show_file".to_string(),
                    arguments: vec![Value::String("broken.txt".to_string())],
                    arithmetic: false,
                    answers: vec![
                        (
                            "open".to_string(),
                            ans("opened", vec![res_val("file_handle", 2)]),
                        ),
                        ("read".to_string(), ans("failed", vec![])),
                        ("close".to_string(), ans("closed", vec![])),
                    ],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "show_file".to_string(),
                    arguments: vec![Value::String("badutf8.txt".to_string())],
                    arithmetic: false,
                    answers: vec![
                        (
                            "open".to_string(),
                            ans("opened", vec![res_val("file_handle", 3)]),
                        ),
                        (
                            "read".to_string(),
                            ans("data", vec![Value::String("?".to_string())]),
                        ),
                        ("close".to_string(), ans("closed", vec![])),
                        ("decode_utf8".to_string(), ans("invalid", vec![])),
                    ],
                },
            ],
        ),
        (
            "boundaries_and_faults.rails",
            include_str!("slice2_surface/boundaries_and_faults.rails"),
            vec![
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "run_worker".to_string(),
                    arguments: vec![Value::Bool(false)],
                    arithmetic: false,
                    answers: vec![
                        (
                            "open_conn".to_string(),
                            ans("opened", vec![res_val("conn", 1)]),
                        ),
                        ("close_conn".to_string(), ans("closed", vec![])),
                    ],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "run_worker".to_string(),
                    arguments: vec![Value::Bool(true)],
                    arithmetic: false,
                    answers: vec![(
                        "open_conn".to_string(),
                        ans("opened", vec![res_val("conn", 1)]),
                    )],
                },
                NativeRunSpec {
                    leaves: None,
                    turns: Vec::new(),
                    waiting: Vec::new(),
                    cancel_at_turn: None,
                    capacity: None,
                    refusal: None,
                    entry: "direct_fault".to_string(),
                    arguments: vec![],
                    arithmetic: false,
                    answers: vec![],
                },
            ],
        ),
    ];

    for (name, source, specs) in &cases {
        let tree = surface::elaborate(source).unwrap();
        let orig_prog = resolve::resolve(&tree).unwrap();
        let exp_tree = expand::expand(&tree).unwrap();
        let exp_prog = resolve::resolve(&exp_tree).unwrap();

        for usize_bits in [64u32, 32u32] {
            verify_native_specs(&format!("{name} (orig)"), &orig_prog, specs, usize_bits);
            verify_native_specs(&format!("{name} (exp)"), &exp_prog, specs, usize_bits);
        }
    }
}

#[test]
fn slice_two_core_programs_agree_natively() {
    // 1. records_and_variants.core
    let rec_core = villanelle_v2::load(include_str!("slice2/records_and_variants.core")).unwrap();
    let rec_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "calc".to_string(),
            arguments: vec![
                Value::Variant {
                    ty: 0,
                    name: "op".to_string(),
                    constructor: 0,
                    constructor_name: "add".to_string(),
                    fields: vec![],
                },
                u32_val(4),
                u32_val(5),
            ],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "calc".to_string(),
            arguments: vec![
                Value::Variant {
                    ty: 0,
                    name: "op".to_string(),
                    constructor: 1,
                    constructor_name: "sub".to_string(),
                    fields: vec![],
                },
                u32_val(9),
                u32_val(3),
            ],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "calc".to_string(),
            arguments: vec![
                Value::Variant {
                    ty: 0,
                    name: "op".to_string(),
                    constructor: 2,
                    constructor_name: "mul".to_string(),
                    fields: vec![],
                },
                u32_val(3),
                u32_val(7),
            ],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "area_and_unpack".to_string(),
            arguments: vec![
                Value::Variant {
                    ty: 1,
                    name: "shape".to_string(),
                    constructor: 0,
                    constructor_name: "circle".to_string(),
                    fields: vec![u32_val(4)],
                },
                Value::String("  hi  ".to_string()),
            ],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "area_and_unpack".to_string(),
            arguments: vec![
                Value::Variant {
                    ty: 1,
                    name: "shape".to_string(),
                    constructor: 1,
                    constructor_name: "rect".to_string(),
                    fields: vec![u32_val(3), u32_val(5)],
                },
                Value::String("\tok\n".to_string()),
            ],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "copy_reuse".to_string(),
            arguments: vec![Value::Struct {
                ty: 0,
                name: "point".to_string(),
                fields: vec![u32_val(3), u32_val(4)],
            }],
            arithmetic: false,
            answers: vec![],
        },
    ];
    verify_native_specs("records_and_variants.core", &rec_core, &rec_specs, 64);

    // 2. collections_and_builtins.core
    let col_core =
        villanelle_v2::load(include_str!("slice2/collections_and_builtins.core")).unwrap();
    let col_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "vec_ops".to_string(),
            arguments: vec![],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "operands_order".to_string(),
            arguments: vec![],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "map_ops".to_string(),
            arguments: vec![],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "say_hello".to_string(),
            arguments: vec![Value::String("hello".to_string())],
            arithmetic: false,
            answers: vec![],
        },
    ];
    verify_native_specs("collections_and_builtins.core", &col_core, &col_specs, 64);

    // 3. ownership_and_resources.core
    let own_core =
        villanelle_v2::load(include_str!("slice2/ownership_and_resources.core")).unwrap();
    let own_specs = vec![NativeRunSpec {
        leaves: None,
        turns: Vec::new(),
        waiting: Vec::new(),
        cancel_at_turn: None,
        capacity: None,
        refusal: None,
        entry: "clean_resource".to_string(),
        arguments: vec![Value::String("a.txt".to_string())],
        arithmetic: false,
        answers: vec![
            (
                "open_file".to_string(),
                ans("opened", vec![res_val("file_handle", 1)]),
            ),
            (
                "read_file".to_string(),
                ans("data", vec![Value::String("ok".to_string())]),
            ),
            ("close_file".to_string(), ans("closed", vec![])),
        ],
    }];
    verify_native_specs("ownership_and_resources.core", &own_core, &own_specs, 64);

    // 4. captured_outcomes.core
    let cap_core = villanelle_v2::load(include_str!("slice2/captured_outcomes.core")).unwrap();
    let cap_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "capture_and_decide".to_string(),
            arguments: vec![u32_val(1)],
            arithmetic: false,
            answers: vec![("fetch".to_string(), ans("ok", vec![u32_val(42)]))],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "capture_and_decide".to_string(),
            arguments: vec![u32_val(2)],
            arithmetic: false,
            answers: vec![("fetch".to_string(), ans("failed", vec![u32_val(404)]))],
        },
    ];
    verify_native_specs("captured_outcomes.core", &cap_core, &cap_specs, 64);

    // 5. faults_and_boundaries.core (all 6 non-stuck controls, including lexical recover/escalate/terminate)
    let flt_core = villanelle_v2::load(include_str!("slice2/faults_and_boundaries.core")).unwrap();
    let flt_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "root_fault_with_release".to_string(),
            arguments: vec![Value::Bool(false)],
            arithmetic: false,
            answers: vec![
                (
                    "open_conn".to_string(),
                    ans("opened", vec![res_val("conn", 1)]),
                ),
                ("close_conn".to_string(), ans("closed", vec![])),
            ],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "root_fault_with_release".to_string(),
            arguments: vec![Value::Bool(true)],
            arithmetic: false,
            answers: vec![(
                "open_conn".to_string(),
                ans("opened", vec![res_val("conn", 1)]),
            )],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "assumed_fault".to_string(),
            arguments: vec![],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "lexical_recover".to_string(),
            arguments: vec![u32_val(7)],
            arithmetic: false,
            answers: vec![
                (
                    "open_conn".to_string(),
                    ans("opened", vec![res_val("conn", 1)]),
                ),
                ("check_ready".to_string(), ans("not_ready", vec![])),
                (
                    "open_conn".to_string(),
                    ans("opened", vec![res_val("conn", 2)]),
                ),
                ("check_ready".to_string(), ans("ready", vec![u32_val(1)])),
                ("close_conn".to_string(), ans("closed", vec![])),
            ],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "lexical_escalate".to_string(),
            arguments: vec![],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "lexical_terminate".to_string(),
            arguments: vec![],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "run_supervised".to_string(),
            arguments: vec![Value::Bool(false)],
            arithmetic: false,
            answers: vec![],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "run_supervised".to_string(),
            arguments: vec![Value::Bool(true)],
            arithmetic: false,
            answers: vec![],
        },
    ];
    verify_native_specs("faults_and_boundaries.core", &flt_core, &flt_specs, 64);

    // 6. lexical_boundaries.core: every run of the file that ends.
    let lex_core = villanelle_v2::load(include_str!("slice2/lexical_boundaries.core")).unwrap();
    let spec = |entry: &str, arguments: Vec<Value>, answers: Vec<(&str, Answer)>| NativeRunSpec {
        leaves: None,
        turns: Vec::new(),
        waiting: Vec::new(),
        cancel_at_turn: None,
        capacity: None,
        refusal: None,
        entry: entry.to_string(),
        arguments,
        arithmetic: false,
        answers: answers
            .into_iter()
            .map(|(control, answer)| (control.to_string(), answer))
            .collect(),
    };
    // `conn` is the first resource type of the file and `lock` the second.
    let opened = |name: &str, id: u64| {
        let ty = usize::from(name == "lock");
        let name = name.to_string();
        ans("opened", vec![Value::Resource { ty, name, id }])
    };
    let lex_specs = vec![
        spec("falls_off", vec![u32_val(4)], vec![]),
        spec("ends_inside", vec![u32_val(3)], vec![]),
        spec("leaves_inside", vec![u32_val(2)], vec![]),
        spec(
            "cares",
            vec![Value::String("t".to_string())],
            vec![
                ("open_lock", opened("lock", 1)),
                ("open_conn", opened("conn", 1)),
                ("close_lock", ans("closed", vec![])),
            ],
        ),
        spec("from_below", vec![], vec![("open_conn", opened("conn", 1))]),
        spec(
            "retries",
            vec![u32_val(3)],
            vec![
                ("open_conn", opened("conn", 1)),
                ("open_conn", opened("conn", 2)),
                ("open_conn", opened("conn", 3)),
                ("close_conn", ans("closed", vec![])),
            ],
        ),
        spec(
            "recovers_outer",
            vec![Value::String("kept".to_string())],
            vec![],
        ),
        spec("escalates_to_outer", vec![], vec![]),
        spec("loops_in_contingency", vec![u32_val(2)], vec![]),
        spec("ends_execution", vec![u32_val(0)], vec![]),
        spec("ends_execution", vec![u32_val(1)], vec![]),
        spec("supervises", vec![], vec![]),
    ];
    verify_native_specs("lexical_boundaries.core", &lex_core, &lex_specs, 64);
}

/// The core text files of the slice 2 suite that the checker accepts, with
/// the runs of their directives that end.
fn checked_core_files() -> Vec<(String, villanelle_v2::typed::Program, Vec<NativeRunSpec>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slice2");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "core"))
        .collect();
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(&path).unwrap();
        let Ok((program, specs)) = script::native_runs(&source) else {
            continue;
        };
        if specs.is_empty() || check::check(&program).is_err() {
            continue;
        }
        files.push((name, program, specs));
    }
    files
}

/// How the oracle ends each run, and what it does.
fn oracle_ends(
    program: &villanelle_v2::typed::Program,
    specs: &[NativeRunSpec],
) -> Vec<(String, Vec<villanelle_v2::oracle::Event>)> {
    specs
        .iter()
        .map(|spec| {
            let script = Script {
                answers: spec.answers.iter().cloned().collect(),
            };
            let config = spec.config(64);
            let arguments = spec.arguments.clone();
            let out = if spec.arithmetic {
                let mut host = villanelle_v2::host::Arithmetic(script);
                run(program, &spec.entry, arguments, &mut host, &config)
            } else {
                let mut host = script;
                run(program, &spec.entry, arguments, &mut host, &config)
            };
            (out.end.to_string(), out.trace)
        })
        .collect()
}

/// What a checked program becomes is compiled: every file of the suite that
/// the checker accepts runs its directives in compiled code, at `-O0` and
/// `-O2`, to the end and the trace of the oracle ([R1] to [R5]).
#[test]
fn checked_core_programs_of_slice_two_run_natively_as_the_oracle_does() {
    let files = checked_core_files();
    let mut runs = 0;
    let mut failures = Vec::new();
    for (name, program, specs) in &files {
        let expected = oracle_ends(program, specs);
        // What run `index` says where it does not end as the oracle's does.
        let differs = |level: u8, index: usize, native: &(erased::End, Vec<_>)| {
            let (end, trace) = &expected[index];
            let entry = &specs[index].entry;
            if native.0.to_string() != *end {
                Some(format!(
                    "{name} -O{level} run {index} of `{entry}`: `{}`, and the oracle `{end}`",
                    native.0
                ))
            } else if native.1 != *trace {
                Some(format!(
                    "{name} -O{level} run {index} of `{entry}`: the trace is not the oracle's"
                ))
            } else {
                None
            }
        };
        for level in [0, 2] {
            let native = match run_native_batch(program, specs, 64, level) {
                Ok(native) if native.len() == expected.len() => native,
                Ok(native) => {
                    failures.push(format!(
                        "{name} -O{level}: {} runs of {}",
                        native.len(),
                        expected.len()
                    ));
                    continue;
                }
                Err(_) => {
                    // The runs of a batch share a process. Each one alone
                    // says which of them ended it.
                    for (index, spec) in specs.iter().enumerate() {
                        let entry = &spec.entry;
                        match run_native_batch(program, std::slice::from_ref(spec), 64, level) {
                            Ok(one) if one.len() == 1 => {
                                failures.extend(differs(level, index, &one[0]))
                            }
                            Ok(_) => failures
                                .push(format!("{name} -O{level} run {index} of `{entry}`: no end")),
                            Err(error) => {
                                let error: String = error.chars().take(200).collect();
                                failures.push(format!(
                                    "{name} -O{level} run {index} of `{entry}`: {error}"
                                ));
                            }
                        }
                    }
                    continue;
                }
            };
            for (index, run) in native.iter().enumerate() {
                failures.extend(differs(level, index, run));
            }
        }
        runs += specs.len();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The files of the suite that the checker accepts whole: most of the
    // others hold a control that is there to be stuck.
    let names: Vec<&str> = files.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "checked_arithmetic.core",
            "checked_box.core",
            "checked_bulk.core",
            "checked_cond_data.core",
            "checked_equality.core",
            "checked_faults_and_boundaries.core",
            "checked_float_tree.core",
            "checked_map_tree.core",
            "checked_nested_boundaries.core",
            "checked_pop_first.core",
            "checked_release_order.core",
            "checked_skipped_bodies.core",
            "checked_take.core",
            "checked_temporary_paths.core",
            "erased_nested_ownership.core",
            "scripted_outcome_types.core",
        ]
    );
    // `checked_cond_data.core` (15 runs) since 9 December 2026: conditionals
    // of strings, structs and vectors, which the checker accepts whole;
    // `checked_float_tree.core` (5 runs) since 12 December 2026;
    // `checked_temporary_paths.core` (6 runs) since 16 December 2026: the
    // components of values that no name holds (RB34).
    assert_eq!(runs, 331);
}

/// `ir` with every release of a string by the program done `times` times:
/// the calls are taken out or doubled in every function but `main` and the
/// hosts, which are the harness.
fn with_string_releases(ir: &str, times: usize) -> String {
    let mut out = String::new();
    let mut harness = false;
    for line in ir.lines() {
        if line.starts_with("define ") {
            harness = line.contains("@main(") || line.contains("@vn2_ext_");
        }
        let release = !harness && line.contains("call fastcc void @vn2_str_drop(");
        for _ in 0..if release { times } else { 1 } {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// How many strings with text are in the values that the harness gives a run,
/// as arguments of its entry and as answers of its host.
fn strings_given(spec: &NativeRunSpec) -> u64 {
    fn strings(value: &Value) -> u64 {
        match value {
            Value::String(text) => u64::from(!text.is_empty()),
            Value::Struct { fields, .. } | Value::Variant { fields, .. } => {
                fields.iter().map(strings).sum()
            }
            Value::Outcome { payload, .. } => payload.iter().map(strings).sum(),
            Value::Vector(items) => items.iter().map(strings).sum(),
            Value::Map(entries) => entries.iter().map(|(k, v)| strings(k) + strings(v)).sum(),
            _ => 0,
        }
    }
    let answered = |answer: &Answer| match &answer.completion {
        Completion::Returned { payload, .. } => payload.iter().map(strings).sum(),
        Completion::Fault(_) => 0,
    };
    let answers: u64 = spec
        .answers
        .iter()
        .map(|(_, answer)| answered(answer))
        .sum();
    spec.arguments.iter().map(strings).sum::<u64>() + answers
}

/// [R4] is observed: the harness counts the allocations of a run, and a run
/// of compiled code that leaves one live does not end as the oracle's run
/// does. The programs here are the checked files of the suite with the
/// release of a string taken out of what was compiled.
///
/// Every string with text that the harness gives has storage of its own
/// (RB7), so the runs that show it are those that are given one, and those
/// that build one by `trim`. Until 22 December 2026 the given ones stood in
/// constant storage and only the latter were seen, 34 of the 331 at each
/// level.
#[test]
fn a_run_of_compiled_code_that_leaves_an_allocation_live_is_seen() {
    // For each file with an allocation: the runs that are given no string
    // and build one; the allocations that a run makes whatever it is given;
    // and the copies that it makes of the strings it is given.
    let expected = |name: &str| match name {
        // The three strings of `trim` in the two runs of `describe`.
        "checked_arithmetic.core" => (2, 3, 0),
        // One for each box that a run or its host builds, a clone of one
        // included, the three vector literals, the storage of a map and the
        // three strings of `trim`. The names cloned: one in `first_name`,
        // one in `nested`, one in each run of `boxes_compare` and two in
        // the run of `same_chain` that gives a clone back.
        "checked_box.core" => (0, 69, 6),
        "checked_bulk.core" => (0, 34, 0),
        // The vector literal of `values` and the storage that `push` asks
        // for an empty one; one name cloned in `build`, one in each `pick`.
        "checked_cond_data.core" => (0, 2, 3),
        // The strings that `trim` builds for a comparison.
        "checked_equality.core" => (0, 4, 0),
        "checked_faults_and_boundaries.core" => (0, 21, 0),
        // The sixteen boxes of the four trees that each of its five runs
        // builds (5, 5, 3 and 3); it holds no string.
        "checked_float_tree.core" => (0, 80, 0),
        // The arrays, leaves and nodes of the counted B+tree that a map
        // becomes past four entries in the harness, oracle section 16.45,
        // those of the maps that entries and a host give it, a tree where it
        // has an odd number of entries and more than four (RG17), and the
        // strings of `names`; 971 before those, 1,129 before the two runs of
        // `unseen`. One map of nine names is given, a tree of four leaves:
        // three names are copied as its separators.
        "checked_map_tree.core" => (0, 1141, 3),
        "checked_nested_boundaries.core" => (9, 50, 0),
        // A tail that needs room moves to the front of its storage, with no
        // allocation (oracle section 16.20): this file made 25 and
        // `checked_take.core` 40 while a tail was copied into a new buffer.
        "checked_pop_first.core" => (0, 19, 0),
        "checked_release_order.core" => (0, 2, 0),
        "checked_skipped_bodies.core" => (0, 7, 0),
        "checked_take.core" => (0, 32, 0),
        // 8 in `two_steps` (two vectors and six strings of `trim`), 9 in
        // `nested_elements` (the three vectors of its argument and of each
        // of its two clones), 9 in `through_boxes` (two vectors, three
        // boxes, four strings), 8 in `measured` (three vectors and five
        // strings), 8 in `cloned` (a vector, four strings and three clones)
        // and 4 in `compared` (a vector and three strings). `measured` also
        // clones the string it is given.
        "checked_temporary_paths.core" => (0, 46, 1),
        // No string and no collection.
        "erased_nested_ownership.core" | "scripted_outcome_types.core" => (0, 0, 0),
        _ => panic!("{name}: say what its runs allocate"),
    };
    let (mut runs, mut seen) = (0, 0);
    for (name, program, specs) in &checked_core_files() {
        let ir = emit_native_harness_llvm(program, specs, 64).unwrap();
        let leaking = with_string_releases(&ir, 0);
        // The RO21 fixture carries only tags and u8 payloads, and the float
        // trees only floats and boxes. They serve as the control cases for
        // this mutation at both optimization levels.
        assert_eq!(
            ir == leaking,
            name == "scripted_outcome_types.core" || name == "checked_float_tree.core",
            "{name}"
        );
        let (building, own, copies) = expected(name);
        let given: Vec<u64> = specs.iter().map(strings_given).collect();
        let shown = building + given.iter().filter(|given| **given > 0).count();
        for level in [0, 2] {
            let whole = run_native_ir(program, specs, &ir, level).unwrap();
            let leaked = run_native_ir(program, specs, &leaking, level).unwrap();
            assert_eq!(whole.runs.len(), specs.len());
            assert_eq!(leaked.runs.len(), specs.len());
            // Taking a release out makes no allocation more or fewer.
            assert_eq!(whole.allocations, leaked.allocations);
            let made = own + given.iter().sum::<u64>() + copies;
            assert_eq!(whole.allocations, made, "{name} -O{level}");
            let mut here = 0;
            for ((end, _), (leaked_end, _)) in whole.runs.iter().zip(&leaked.runs) {
                assert!(
                    !matches!(end, erased::End::Undefined(_)),
                    "{name} -O{level}: `{end}`"
                );
                runs += 1;
                if let erased::End::Undefined(message) = leaked_end {
                    assert!(message.contains("allocations live"), "{message}");
                    here += 1;
                }
            }
            assert_eq!(here, shown, "{name} -O{level}");
            seen += here;
        }
    }
    assert_eq!((runs, seen), (662, 250));
}

/// A string that the harness gives has storage of its own where it has text,
/// as an argument of the entry and as an answer of the host, and none where
/// it is empty (RB7). A program that releases it never, or twice, does not
/// end as the oracle's run does; both ended so while the harness gave
/// constant text, which a release leaves alone.
#[test]
fn a_string_that_the_harness_gives_is_released_once_rb7() {
    let source = "\
extern control ask() ■ { answered {text : string} }

control given(text : string) ■ { sized {n : usize} }
⊤ ▷ ■ sized {len(text)}

control asked() ■ { sized {n : usize} }
⊤ ▷ a : Δ ask() ▸ answered {text}
⊤ ▷ ■ sized {len(text)}

//! run given(\"text\") => done sized {4}
//! run given(\"\") => done sized {0}
//! run asked() with [ask -> answered {\"host\"}] => done sized {4}
//! run asked() with [ask -> answered {\"\"}] => done sized {0}
";
    let (program, specs) = script::native_runs(source).unwrap();
    check::check(&program).unwrap();
    assert_eq!(
        specs.iter().map(strings_given).collect::<Vec<_>>(),
        [1, 0, 1, 0]
    );
    for level in [0, 2] {
        // One run at a time: the second release of one storage may stop the
        // process.
        for (run, spec) in specs.iter().enumerate() {
            let one = std::slice::from_ref(spec);
            let ir = emit_native_harness_llvm(&program, one, 64).unwrap();
            let whole = run_native_ir(&program, one, &ir, level).unwrap();
            let size = [4, 0, 4, 0][run];
            assert_eq!(
                whole.runs[0].0.to_string(),
                format!("done sized {{{size}}}")
            );
            assert_eq!(whole.allocations, u64::from(size > 0));
            for times in [0, 2] {
                let broken = with_string_releases(&ir, times);
                assert_ne!(broken, ir);
                let unseen = run_native_ir(&program, one, &broken, level)
                    .is_ok_and(|batch| !matches!(batch.runs[0].0, erased::End::Undefined(_)));
                assert_eq!(
                    unseen,
                    size == 0,
                    "run {run} released {times} times, -O{level}"
                );
            }
        }
    }
}

#[test]
fn paired_native_performance_matches_optimized_rust_on_slice_two_data_kernel() {
    // Slice 2 data kernel:
    //   1. Build a `[point]` vector (`copy struct point {x: u64, y: u64}`) by
    //      pushing `n = 2000` points.
    //   2. Run `passes = 200` unchecked indexed passes over `pts[j]`, dispatching
    //      on `copy variant op: add | sub | mix | scale`, updating `pts[j]` in
    //      place, and accumulating a checksum mod 1_000_000_007.
    //   3. Pop all `2000` points back out (`pts.pop()`) into the checksum and
    //      drop the vector cleanly via `[R4]`.
    let v2_source = include_str!("kernels/slice2_data.rails");

    let tree = surface::elaborate(v2_source).unwrap();
    let expanded = expand::expand(&tree).unwrap();
    let program = resolve::resolve(&expanded).unwrap();
    let checked = check::check(&program).unwrap();
    checked.revalidate().unwrap();

    let mut v2_ir = emit_llvm(&program, 64).unwrap();
    v2_ir.push_str(
        r#"
%timespec = type { i64, i64 }
declare i32 @clock_gettime(i32, ptr)
declare i32 @printf(ptr, ...)
@fmt_bench = private unnamed_addr constant [11 x i8] c"%llu %lld\0A\00"

define i32 @main() nounwind {
entry:
  %t0 = alloca %timespec
  %t1 = alloca %timespec
  %out = alloca i64
  store i64 0, ptr %out
  ; Warm-up call
  %w = call i32 @vn2_call_data_bench(i64 256, i64 20, ptr %out)
  ; Timed hot call: 2000 points x 200 passes (x 10 reps for stable timing)
  call i32 @clock_gettime(i32 0, ptr %t0)
  %rep = alloca i32
  store i32 0, ptr %rep
  %tot = alloca i64
  store i64 0, ptr %tot
  br label %lp
lp:
  %r = load i32, ptr %rep
  %more = icmp slt i32 %r, 10
  br i1 %more, label %body, label %done
body:
  %tag = call i32 @vn2_call_data_bench(i64 2000, i64 200, ptr %out)
  %cur = load i64, ptr %out
  %prev = load i64, ptr %tot
  %sum = add i64 %prev, %cur
  store i64 %sum, ptr %tot
  %nr = add i32 %r, 1
  store i32 %nr, ptr %rep
  br label %lp
done:
  call i32 @clock_gettime(i32 0, ptr %t1)
  %s0_p = getelementptr %timespec, ptr %t0, i32 0, i32 0
  %ns0_p = getelementptr %timespec, ptr %t0, i32 0, i32 1
  %s1_p = getelementptr %timespec, ptr %t1, i32 0, i32 0
  %ns1_p = getelementptr %timespec, ptr %t1, i32 0, i32 1
  %s0 = load i64, ptr %s0_p
  %ns0 = load i64, ptr %ns0_p
  %s1 = load i64, ptr %s1_p
  %ns1 = load i64, ptr %ns1_p
  %ds = sub i64 %s1, %s0
  %dns = sub i64 %ns1, %ns0
  %ds_ns = mul i64 %ds, 1000000000
  %elapsed = add i64 %ds_ns, %dns
  %cs = load i64, ptr %tot
  call i32 (ptr, ...) @printf(ptr @fmt_bench, i64 %cs, i64 %elapsed)
  ret i32 0
}
"#,
    );

    let rust_source = r#"
use std::hint::black_box;
use std::time::Instant;

#[derive(Clone, Copy)]
struct Point {
    x: u64,
    y: u64,
}

#[derive(Clone, Copy)]
enum Op {
    Add,
    Sub,
    Mix,
    Scale,
}

#[inline(always)]
fn choose_op(k: u64) -> Op {
    if k == 0 {
        Op::Add
    } else if k == 1 {
        Op::Sub
    } else if k == 2 {
        Op::Mix
    } else {
        Op::Scale
    }
}

#[inline(never)]
fn data_bench(n: usize, passes: u64) -> u64 {
    let mut pts: Vec<Point> = Vec::new();
    for _ in 0..n {
        pts.push(Point { x: 17, y: 29 });
    }
    let mut acc = 0u64;
    for p in 0..passes {
        let mut sub_acc = acc;
        for j in 0..n {
            let cur = pts[j];
            let x0 = cur.x % 1_000_000;
            let y0 = cur.y % 1_000_000;
            let (nx, ny) = match choose_op((p + x0 + y0) % 4) {
                Op::Add => ((x0 + y0 + 1) % 1_000_000, (y0 + 3) % 1_000_000),
                Op::Sub => (
                    if x0 >= y0 { x0 - y0 } else { y0 - x0 },
                    (x0 + 5) % 1_000_000,
                ),
                Op::Mix => ((x0 * 3 + y0) % 1_000_000, (y0 * 5 + 7) % 1_000_000),
                Op::Scale => ((x0 * 7 + 11) % 1_000_000, (y0 * 2 + x0) % 1_000_000),
            };
            pts[j] = Point { x: nx, y: ny };
            sub_acc = (sub_acc + nx + ny) % 1_000_000_007;
        }
        acc = sub_acc;
    }
    let mut final_acc = acc;
    for _ in 0..n {
        let pt = match pts.pop() {
            Some(v) => v,
            None => unreachable!(),
        };
        final_acc = (final_acc + (pt.x % 1_000_000) + (pt.y % 1_000_000)) % 1_000_000_007;
    }
    final_acc
}

fn main() {
    let _ = black_box(data_bench(black_box(256), black_box(20)));
    let start = Instant::now();
    let mut tot = 0u64;
    for _ in 0..10 {
        tot = tot.wrapping_add(black_box(data_bench(black_box(2000), black_box(200))));
    }
    let elapsed = start.elapsed().as_nanos() as i64;
    println!("{tot} {elapsed}");
}
"#;

    let tmp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let v2_ll = tmp_dir.join(format!("vn2_s2_perf_{pid}.ll"));
    let v2_bin = tmp_dir.join(format!("vn2_s2_perf_{pid}_v2.bin"));
    let rs_src = tmp_dir.join(format!("vn2_s2_perf_{pid}.rs"));
    let rs_bin = tmp_dir.join(format!("vn2_s2_perf_{pid}_rs.bin"));

    std::fs::write(&v2_ll, &v2_ir).unwrap();
    std::fs::write(&rs_src, rust_source).unwrap();

    let c1 = ProcessCommand::new("clang")
        .args(["-x", "ir"])
        .arg(&v2_ll)
        .args(["-O3", "-Wno-override-module", "-o"])
        .arg(&v2_bin)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&v2_ll);
    assert!(
        c1.status.success(),
        "clang -O3 failed: {}",
        String::from_utf8_lossy(&c1.stderr)
    );

    let c2 = ProcessCommand::new("rustc")
        .arg(&rs_src)
        .args(["-C", "opt-level=3", "-o"])
        .arg(&rs_bin)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&rs_src);
    assert!(
        c2.status.success(),
        "rustc -O3 failed: {}",
        String::from_utf8_lossy(&c2.stderr)
    );

    let mut v2_best_ns = i64::MAX;
    let mut rs_best_ns = i64::MAX;
    let mut v2_checksum = 0u64;
    let mut rs_checksum = 0u64;

    // The best time of each side estimates its cost, and noise only adds to
    // a time. On a loaded machine five rounds do not reach the best, so the
    // measurement goes on, up to 40 rounds, until the ratio is within the
    // bound; a kernel that is slower than the bound stays so.
    for round in 0..40 {
        if round >= 5
            && v2_best_ns > 0
            && rs_best_ns > 0
            && v2_best_ns as f64 <= 1.20 * rs_best_ns as f64
        {
            break;
        }
        let out_v2 = ProcessCommand::new(&v2_bin).output().unwrap();
        assert!(out_v2.status.success());
        let s_v2 = String::from_utf8_lossy(&out_v2.stdout);
        let mut parts_v2 = s_v2.split_whitespace();
        v2_checksum = parts_v2.next().unwrap().parse().unwrap();
        let ns_v2: i64 = parts_v2.next().unwrap().parse().unwrap();
        if ns_v2 > 0 {
            v2_best_ns = v2_best_ns.min(ns_v2);
        }

        let out_rs = ProcessCommand::new(&rs_bin).output().unwrap();
        assert!(out_rs.status.success());
        let s_rs = String::from_utf8_lossy(&out_rs.stdout);
        let mut parts_rs = s_rs.split_whitespace();
        rs_checksum = parts_rs.next().unwrap().parse().unwrap();
        let ns_rs: i64 = parts_rs.next().unwrap().parse().unwrap();
        if ns_rs > 0 {
            rs_best_ns = rs_best_ns.min(ns_rs);
        }
    }

    let _ = std::fs::remove_file(&v2_bin);
    let _ = std::fs::remove_file(&rs_bin);

    assert_eq!(v2_checksum, rs_checksum, "v2 and Rust checksums must match");
    assert!(v2_best_ns > 0 && rs_best_ns > 0);
    let ratio = v2_best_ns as f64 / rs_best_ns as f64;
    eprintln!(
        "paired Slice 2 data_bench (10 x 2000 points x 200 passes, checksum={v2_checksum}): v2 LLVM -O3 = {:.3} ms ({v2_best_ns} ns), Rust -O3 = {:.3} ms ({rs_best_ns} ns), ratio v2/Rust = {:.3}x",
        v2_best_ns as f64 / 1_000_000.0,
        rs_best_ns as f64 / 1_000_000.0,
        ratio
    );
    assert!(
        ratio <= 1.20,
        "Slice 2 data_bench ratio {ratio:.3}x exceeded 1.20x target (v2={v2_best_ns} ns, Rust={rs_best_ns} ns)"
    );
}

/// What `tests/tails_host.c` prints: `take` gives the rest of the same
/// buffer (`tail`, of no element too, which keeps the storage) and
/// `pop_first` leaves a map so, a tail that grows moves to the front of its
/// storage and owns it (`own`, with its capacity: the elements taken and
/// those left, then twice that, or the length needed where that is more,
/// where it needs more room), a static vector or map comes back as a tail of
/// a copy while its static storage is as it was (`fixed`), a map longer than
/// a leaf that the host gives stays an array through `pop_first` and a
/// replacement and becomes a tree where an insert adds a key (`tree`, oracle
/// section 16.47), and the host has freed every vector by its storage and
/// every map by the accessor functions of its type (`live 0`).
const TAILS_SEEN_BY_THE_HOST: &str = "\
rest 0: 1 0 
rest 1: 0 1 [] tail
rest 2: 0 1 [2] tail
rest 3: 0 1 [2, 3] tail
rest 4: 0 1 [2, 3, 4] tail
rest_twice 2: 0 1 2 [] tail
rest_twice 3: 0 1 2 [3] tail
rest_twice 4: 0 1 2 [3, 4] tail
grow 1: 0 1 [9, 9] own 2
grow 2: 0 1 [2, 9, 9] own 4
grow 3: 0 1 [2, 3, 9, 9] own 6
join 1: 0 1 [7, 8] own 2
join 2: 0 1 [2, 7, 8] own 4
join 3: 0 1 [2, 3, 7, 8] own 6
join 4: 0 1 [2, 3, 4, 7, 8] own 8
least 0: 1 0 0 
least 1: 0 1 10 {} tail
least 2: 0 1 10 {2: 20} tail
least 3: 0 1 10 {2: 20, 3: 30} tail
refill 3 9: 0 1 {2: 20, 3: 30, 9: 10} own 3
refill 3 2: 1 1 20 {2: 10, 3: 30} tail
refill 1 5: 0 1 {5: 10} own 1
rest static 1: 0 1 [] tail
rest static 2: 0 1 [2] tail
rest static 3: 0 1 [2, 3] tail
least static 1: 0 1 10 {} tail
least static 2: 0 1 10 {2: 20} tail
least static 3: 0 1 10 {2: 20, 3: 30} tail
least static 70: 0 1 10 {2: 20, 3: 30, .., 70: 700} 69 tail
refill 70 200: 0 1 {2: 20, 3: 30, .., 200: 10} 70 tree
refill 70 5: 1 1 50 {2: 20, 3: 30, .., 70: 700} 69 tail
refill static 70 200: 0 1 {2: 20, 3: 30, .., 200: 10} 70 tree
fixed 1 2 3 1 20 30 1 700
live 0
";

/// Review finding RB15: `take` and `pop_first` are O(1) in compiled code.
/// The tail of a vector, and the map that `pop_first` leaves, is the rest of
/// the same buffer, marked by the top bit of its capacity, and the C
/// interface says how a host frees one (`VN2_VEC_TAIL`, `vn2_vec_storage`,
/// and for a map the accessor functions of oracle section 16.46). The host's
/// allocator checks every request of the module: a free of a pointer that
/// starts no block (a tail freed at its data), a write past the end of a
/// block (a tail taken to have room) and a block left live all fail the run. A static vector or map that the host
/// gives (capacity 0) is copied into a buffer of its own on its first `take`
/// or `pop_first`, so the host frees what comes back as any other tail and
/// finds its static storage as it was (oracle section 16.21).
#[test]
fn a_host_frees_the_tails_that_compiled_code_gives_it_by_their_storage_rb15() {
    let source = include_str!("slice2_surface/tails_to_a_host.rails");
    let program = villanelle_v2::load_surface(source).unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_rb15_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), include_str!("tails_host.c")).unwrap();
    for bits in [64, 32] {
        let ir = emit_llvm(&program, bits)
            .unwrap()
            .replace("@malloc(", "@t_malloc(")
            .replace("@realloc(", "@t_realloc(")
            .replace("@free(", "@t_free(");
        std::fs::write(dir.join("tails.ll"), ir).unwrap();
        std::fs::write(dir.join("tails.h"), emit_c_header(&program, bits)).unwrap();
        for level in ["-O0", "-O2"] {
            let binary = dir.join(format!("tails_{bits}{level}"));
            let build = ProcessCommand::new("clang")
                .current_dir(&dir)
                .args([level, "-Wno-override-module", "-x", "ir", "tails.ll"])
                .args(["-x", "c", "host.c", "-I.", "-o"])
                .arg(&binary)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{bits} bits {level}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = ProcessCommand::new(&binary).output().unwrap();
            let printed = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success(), "{bits} bits {level}:\n{printed}");
            assert_eq!(printed, TAILS_SEEN_BY_THE_HOST, "{bits} bits {level}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The program of `tests/refusing_host.c` and `tests/capacity_host.c`.
const REFUSED: &str = "control grow(values: [u32], extra: u32) ■ grown {more: [u32]}
│ ~more: [u32] := values
│ more.push(extra)
│ ■ grown {more}
╵

control extend(values: [u32], other: [u32]) ■ extended {more: [u32]}
│ ~more: [u32] := values
│ more.append(other)
│ ■ extended {more}
╵

control rest(values: [u32]) ■ item {head: u32, tail: [u32]} │ empty
│ ■ Δ take(values): item {head, tail} → item {head, tail} │ empty → empty
╵

control put(entries: u32 ⇀ u32, k: u32) ■ put {more: u32 ⇀ u32} │ replaced {previous: u32}
│ ~more: u32 ⇀ u32 := entries
│ Δ more.insert(k, 1): inserted │ replaced {previous} → ■ replaced {previous}
│ ■ put {more}
╵
";

/// What `tests/refusing_host.c` prints when it refuses no request.
const ALL_THE_STORAGE: &str = "grow own: 0 [1, 2, 9]
grow empty: 0 [9]
grow static: 0 [1, 2, 9]
extend own: 0 [1, 2, 7, 8]
extend static: 0 [1, 2, 7, 8]
rest static: head 1, tail: 0 [2, 3]
fixed 1 2 3
asked 6
";

#[test]
fn a_program_that_is_refused_storage_traps_rb17() {
    // [E-Exhaust] outside the harness: compiled code asks whether `malloc`
    // and `realloc` gave it storage, and where the host refused it the
    // execution ends as its system ends a process, by a trap, before it
    // writes through a null pointer. The host of `tests/refusing_host.c`
    // refuses each request of the module in turn: `push` onto a full buffer
    // (`realloc`), onto an empty vector and onto a static one (`malloc`),
    // `append` onto a full buffer and onto a static vector, and the copy of
    // a static vector on its first `take`, which only a host can give
    // compiled code (the harness gives every vector a buffer of its own).
    // The run prints what it printed until then, and the trap, which the
    // host takes.
    let program = villanelle_v2::load_surface(REFUSED).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_rb17_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), include_str!("refusing_host.c")).unwrap();
    let lines: Vec<&str> = ALL_THE_STORAGE.lines().collect();
    let asked = 6;
    for bits in [64, 32] {
        let ir = emit_llvm(&program, bits)
            .unwrap()
            .replace("@malloc(", "@t_malloc(")
            .replace("@realloc(", "@t_realloc(")
            .replace("@free(", "@t_free(");
        std::fs::write(dir.join("refused.ll"), ir).unwrap();
        std::fs::write(dir.join("refused.h"), emit_c_header(&program, bits)).unwrap();
        for level in ["-O0", "-O2"] {
            let binary = dir.join(format!("refused_{bits}{level}"));
            let build = ProcessCommand::new("clang")
                .current_dir(&dir)
                .args([level, "-Wno-override-module", "-x", "ir", "refused.ll"])
                .args(["-x", "c", "host.c", "-I.", "-o"])
                .arg(&binary)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{bits} bits {level}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = ProcessCommand::new(&binary).output().unwrap();
            let printed = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success(), "{bits} bits {level}:\n{printed}");
            assert_eq!(printed, ALL_THE_STORAGE, "{bits} bits {level}");
            let mut said = Vec::new();
            for refused in 0..asked {
                let run = ProcessCommand::new(&binary)
                    .arg(refused.to_string())
                    .output()
                    .unwrap();
                let printed = String::from_utf8_lossy(&run.stdout).to_string();
                let mut seen: Vec<&str> = printed.lines().collect();
                assert_eq!(
                    (run.status.code(), seen.pop()),
                    (Some(86), Some("trapped")),
                    "{bits} bits {level}, request {refused}:\n{printed}"
                );
                assert!(
                    seen.len() < lines.len() - 2 && lines.starts_with(&seen),
                    "{bits} bits {level}, request {refused}:\n{printed}"
                );
                said.push(seen.len());
            }
            // The lines printed before each refusal: each call asks once.
            assert_eq!(said, [0, 1, 2, 3, 4, 5], "{bits} bits {level}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_capacity_never_passes_isize_max_rb17() {
    // The top bit of a capacity marks a tail, so a vector or a map grows to
    // `isize.max` at most, and the execution ends `exhausted` where it
    // needs more or where the size in bytes would wrap ([E-Exhaust], at the
    // host's choice, as Rust's `Vec` stops at `isize::MAX` bytes): a trap
    // in a program, before anything changes. The host of
    // `tests/capacity_host.c` gives lengths that no storage of its holds:
    // `push` onto a vector, with a buffer of its own or static, whose
    // doubled length would take the bit (it asks for `isize.max` elements at
    // 32 bits; their size wraps at 64), onto a vector of `isize.max`
    // elements, and `append` of two lengths that add up to more. Before, the
    // capacity took the bit, and was a tail's. A map grows as an array only
    // within one leaf of 64 entries, so its capacity never comes near the
    // bit: `insert` into a map of `isize.max / 2` or `isize.max` entries that
    // a host gives (at 32 bits; it reads only the entries that its search
    // reads) makes it a tree, whose first request, the level of its leaves
    // (`len / 32` children of 16 bytes), the host's allocator refuses above
    // 256 MiB (oracle section 16.47). Until maps were trees, the insert
    // doubled the array to `isize.max` entries.
    let program = villanelle_v2::load_surface(REFUSED).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_rb17_capacity_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), include_str!("capacity_host.c")).unwrap();
    for bits in [64, 32] {
        let ir = emit_llvm(&program, bits)
            .unwrap()
            .replace("@malloc(", "@t_malloc(")
            .replace("@realloc(", "@t_realloc(")
            .replace("@free(", "@t_free(");
        std::fs::write(dir.join("capacity.ll"), ir).unwrap();
        std::fs::write(dir.join("capacity.h"), emit_c_header(&program, bits)).unwrap();
        let cases: &[(&str, &str)] = if bits == 32 {
            &[
                ("push-half", "realloc 8589934588\ntrapped\n"),
                ("push-static-half", "malloc 8589934588\ntrapped\n"),
                ("push-full", "trapped\n"),
                ("append-past", "trapped\n"),
                ("insert-half", "malloc 536870912\ntrapped\n"),
                ("insert-static-half", "malloc 536870912\ntrapped\n"),
                ("insert-full", "malloc 1073741808\ntrapped\n"),
            ]
        } else {
            &[
                ("push-half", "trapped\n"),
                ("push-static-half", "trapped\n"),
                ("push-full", "trapped\n"),
                ("append-past", "trapped\n"),
            ]
        };
        for level in ["-O0", "-O2"] {
            let binary = dir.join(format!("capacity_{bits}{level}"));
            let build = ProcessCommand::new("clang")
                .current_dir(&dir)
                .args([level, "-Wno-override-module", "-x", "ir", "capacity.ll"])
                .args(["-x", "c", "host.c", "-I.", "-o"])
                .arg(&binary)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{bits} bits {level}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            for (case, expected) in cases {
                let run = ProcessCommand::new(&binary).arg(case).output().unwrap();
                let printed = String::from_utf8_lossy(&run.stdout);
                assert_eq!(
                    (run.status.code(), printed.as_ref()),
                    (Some(86), *expected),
                    "{bits} bits {level}, {case}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A loop that takes from one vector and pushes onto another, as the corpus
/// library joins two vectors (`experiments/sequence_storage`).
const JOIN: &str = "pub control join(left: [u32], right: [u32]) ■ joined {values: [u32]}
│ ~result: [u32] := left
│ ↻ append(rest: [u32] := right)
│ ║ Δ take(rest)
│ ║ ├ item {next, tail}
│ ║ └ empty → ■ joined {result}
│ ║ result.push(next)
│ ║ ↑ append(tail)
╵
";

#[test]
fn a_loop_that_pushes_keeps_its_vector_in_registers_and_grows_out_of_line_rb6() {
    // A push grows a full vector by `@vn2_vec_grown`, which takes the data,
    // length and capacity as values and returns the new data and capacity,
    // cold and out of line. With the checks of RB17 the whole of growing,
    // inlined into each push, made the loops of `experiments/sequence_storage`
    // too large to be inlined into their callers: 13% slower by `take` and
    // 41% slower by index at 65,536 values than before those checks. A
    // helper given the address of the vector kept it in memory, and each
    // push loaded the capacity and stored the length. Optimized, the
    // function that holds the loop has no slot in memory, asks for no
    // storage itself, and calls the helper.
    let program = villanelle_v2::load_surface(JOIN).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_grown_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for bits in [64, 32] {
        std::fs::write(dir.join("join.ll"), emit_llvm(&program, bits).unwrap()).unwrap();
        let built = ProcessCommand::new("clang")
            .current_dir(&dir)
            .args(["-O2", "-S", "-emit-llvm", "-Wno-override-module"])
            .args(["-x", "ir", "join.ll", "-o", "join.opt.ll"])
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{bits} bits: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let optimized = std::fs::read_to_string(dir.join("join.opt.ll")).unwrap();
        let start = optimized
            .find("@vn2_call_join(")
            .and_then(|at| optimized[..at].rfind("define "))
            .expect("the exported join");
        let body = &optimized[start..start + optimized[start..].find("\n}").unwrap()];
        assert!(!body.contains("alloca"), "{bits} bits:\n{body}");
        assert!(!body.contains("@realloc("), "{bits} bits:\n{body}");
        assert!(!body.contains("@malloc("), "{bits} bits:\n{body}");
        assert!(body.contains("@vn2_vec_grown("), "{bits} bits:\n{body}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_path_of_take_for_a_tail_is_marked_as_the_common_one_rb38() {
    // Each step of a loop after the first takes from a tail. Without weights
    // LLVM set that path apart: each element took three jumps, and on an EPYC
    // 7763 the rotation of `experiments/sequence_storage` took 1.38 times
    // Rust's time, with them 1.13 (`experiments/phase_four`).
    let program = villanelle_v2::load_surface(JOIN).unwrap();
    for bits in [64, 32] {
        let ir = emit_llvm(&program, bits).unwrap();
        let weights = |first: &str| {
            let to = format!(", label %{first}_");
            let branches = ir.lines().filter(|line| line.contains(&to));
            branches
                .map(|line| line.split_once("!prof ").map_or("", |(_, weights)| weights))
                .collect::<Vec<_>>()
        };
        let [likely, rare] = [("1023", "1"), ("1", "1023")]
            .map(|(yes, no)| format!("!{{!\"branch_weights\", i32 {yes}, i32 {no}}}"));
        assert_eq!(weights("take_rest"), [likely], "{bits} bits: a tail");
        assert_eq!(weights("take_own"), [rare], "{bits} bits: a static vector");
    }
}

/// Checked arithmetic (section 6.6) runs in compiled code as the oracle and
/// the erased semantics run it: each operation at each integer type, at the
/// edges of the type, at 32 and at 64 bits, where `usize` differs, and one
/// operation captured at two types (RO20). The divisor is never zero, since
/// the checker requires it ([P3]), and the rule file runs the stuck case.
#[test]
fn checked_arithmetic_runs_in_compiled_code_as_the_oracle_runs_it() {
    let files = [
        (
            "checked_arithmetic.core",
            include_str!("slice2/checked_arithmetic.core"),
            43,
        ),
        (
            "op_checked.core",
            include_str!("slice2/op_checked.core"),
            36,
        ),
    ];
    for (label, source, count) in files {
        let (program, specs) = script::native_runs(source).expect("the file reads");
        assert_eq!(specs.len(), count, "{label}");
        for bits in [32, 64] {
            // Each intrinsic that the code calls is declared: a clang that
            // declares one it meets (Apple clang 21 does) cannot tell.
            let ir = emit_llvm(&program, bits).unwrap_or_else(|e| panic!("{label}: {e}"));
            let called: HashSet<&str> = ir
                .lines()
                .filter(|line| line.contains(" = call "))
                .filter_map(|line| {
                    let name = &line[line.find("@llvm.")?..];
                    Some(&name[..name.find('(')?])
                })
                .collect();
            assert!(
                called.iter().any(|name| name.contains("with.overflow")),
                "{label}, {bits} bits: {called:?}"
            );
            for name in called {
                assert!(
                    ir.lines()
                        .any(|line| line.starts_with("declare")
                            && line.contains(&format!("{name}("))),
                    "{label}, {bits} bits: {name} is called and not declared"
                );
            }
            verify_native_specs(label, &program, &specs, bits);
        }
    }
}

/// [E-Box] in compiled code: a box asks the host for storage of its own; a
/// field, an element, `len` and a borrow go through it; a decision by value
/// takes the value out and gives the storage back; a decision through a
/// borrow lends a boxed field as what it holds; a clone is a box of a
/// clone; two boxes compare as what they hold; a box destroyed or released
/// destroys or releases its value, then its storage; and a box that no name
/// holds is destroyed once it is read ([E-Temp]). Every run of the rule file
/// that ends, and every run of the checked file, at both widths, at `-O0`
/// and `-O2`, ends with the oracle's end and trace, and the erased
/// semantics' (the harness counts every allocation, so a box left live is
/// a difference). So do trees with `f64` and `f32` leaves, whose sums in
/// two groupings differ in the last place and by overflow
/// (`checked_float_tree.core`), and the expression tree of the corpus,
/// written in Rails (`boxes.rails`). The production lowering takes the programs too.
#[test]
fn boxes_run_in_compiled_code_as_the_oracle_runs_them_e_box() {
    let rails = include_str!("slice2_surface/boxes.rails");
    let tree = surface::elaborate(rails).expect("boxes.rails reads");
    let runs: Vec<&str> = rails
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    let files = [
        (
            "e_box.core",
            include_str!("slice2/e_box.core").to_string(),
            14,
        ),
        (
            "checked_box.core",
            include_str!("slice2/checked_box.core").to_string(),
            30,
        ),
        // Trees whose leaves hold floats, summed in the tree's grouping.
        (
            "checked_float_tree.core",
            include_str!("slice2/checked_float_tree.core").to_string(),
            5,
        ),
        (
            "boxes.rails",
            format!("{}\n{}\n", tree.print(), runs.join("\n")),
            4,
        ),
    ];
    for (label, source, count) in files {
        let (program, specs) = script::native_runs(&source).expect("the file reads");
        assert_eq!(specs.len(), count, "{label}");
        for bits in [32, 64] {
            emit_llvm(&program, bits).unwrap_or_else(|e| panic!("{label}, {bits} bits: {e}"));
            verify_native_specs(label, &program, &specs, bits);
        }
    }
}

/// [E-Cond] A conditional of a type that is not `copy` in compiled code:
/// the chosen branch builds the value, which moves where the conditional is
/// consumed and is destroyed where it is read ([E-Temp]); the other branch
/// builds nothing. Every run, at both widths, at `-O0` and `-O2`, ends with
/// the oracle's end and trace and the erased semantics', and leaves no
/// allocation live.
#[test]
fn conditionals_of_data_run_in_compiled_code_as_the_oracle_runs_them_e_cond() {
    let source = include_str!("slice2/checked_cond_data.core");
    let (program, specs) = script::native_runs(source).expect("the file reads");
    assert_eq!(specs.len(), 15);
    for bits in [32, 64] {
        verify_native_specs("checked_cond_data.core", &program, &specs, bits);
    }
}

/// The counted B+tree of a map (oracle section 16.45), in the native
/// harness, whose leaves and inner nodes hold at most four entries and
/// children: maps built, thinned, walked by `entry_at`, drained by
/// `pop_first`, half drained and changed, churned, replaced in, cloned, and
/// maps of owned strings, at both widths, at `-O0` and `-O2`, end as the
/// oracle's and the erased semantics' runs do, with every allocation given
/// back (the harness counts them), and every tree that the harness prints
/// or releases of the shape the helpers keep (`@vn2_map_valid_<mid>`; the
/// runs of `unseen` show only a length, so that only the check at the
/// release sees a leaf that a share left short). The production
/// lowering builds the same trees with leaves of 64 entries and inner nodes
/// of 32 children (oracle section 16.47), and leaves the check of their
/// shape out.
#[test]
fn a_map_past_one_leaf_is_a_counted_b_plus_tree_in_compiled_code_16_45() {
    let label = "checked_map_tree.core";
    let (program, specs) =
        script::native_runs(include_str!("slice2/checked_map_tree.core")).expect("the file reads");
    assert_eq!(specs.len(), 66);
    // The maps that entries and hosts give of more than one leaf and an odd
    // number of entries, which the harness gives as trees (RG17).
    let mut given_trees = 0;
    for spec in &specs {
        let mut values: Vec<&Value> = spec.arguments.iter().collect();
        for (_, answer) in &spec.answers {
            if let Completion::Returned { payload, .. } = &answer.completion {
                values.extend(payload);
            }
        }
        given_trees += values
            .iter()
            .filter(|value| harness_holds_as_tree(map_len(value)))
            .count();
    }
    assert_eq!(given_trees, 10);
    for bits in [32, 64] {
        let harness = emit_native_harness_llvm(&program, &specs, bits).unwrap();
        assert_eq!(
            harness.matches("store i1 true, ptr @vn2_h_hosting").count(),
            given_trees,
            "{bits} bits"
        );
        for helper in [
            "@vn2_map_branch_",
            "@vn2_map_node_split_",
            "@vn2_map_leaf_merge_",
            "@vn2_map_node_share_",
            "@vn2_map_seek_",
            "@vn2_map_pop_tree_",
            "@vn2_map_clone_node_",
            "@vn2_map_valid_",
        ] {
            assert!(harness.contains(helper), "{bits} bits: no {helper}");
        }
        let production = emit_llvm(&program, bits).unwrap();
        let word = if bits == 32 { "i32" } else { "i64" };
        for (shape, present) in [
            (
                format!("type {{ ptr, {word}, {word}, {word}, [32 x i32], [33 x ptr]"),
                true,
            ),
            (format!("%small = icmp ult {word} %len, 64"), true),
            ("@vn2_map_branch_".to_string(), true),
            ("@vn2_map_valid_".to_string(), false),
            ("@vn2_h_malformed".to_string(), false),
        ] {
            assert_eq!(production.contains(&shape), present, "{bits} bits: {shape}");
        }
        verify_native_specs(label, &program, &specs, bits);
    }
    // Each request of a run for storage, refused, ends it `exhausted`
    // ([E-Exhaust]), the requests for leaves, nodes, separators and the
    // levels of a branch among them, with its trace so far; a run after it
    // that is not refused ends as before. The runs that make trees with
    // splits and merges, the one of owned strings, and those given a tree
    // of three levels and an array longer than a leaf by an entry and a
    // tree by a host, whose storage the harness makes and never refuses.
    let chosen = [
        "build(19)",
        "thin(40, 30)",
        "drain(19)",
        "half_drain(19, 3, 9)",
        "twin(19, 10)",
        "names(9, \"a\", \"z\", \"k4\")",
        "given(19, 46, 17, 47)",
        "given(20, 57, 0, 3)",
        "fetched(21, 50)",
    ];
    let mut asked_in_all = Vec::new();
    for (bits, level) in [(64, 0), (32, 2)] {
        let mut asked_here = 0;
        let mut tried = 0;
        for (index, spec) in specs.iter().enumerate() {
            let short = format!("{}({})", spec.entry, args_text(&spec.arguments));
            if !chosen.contains(&short.as_str()) || spec.capacity.is_some() {
                continue;
            }
            let given = run_native_counted(&program, std::slice::from_ref(spec), bits, level)
                .unwrap_or_else(|error| panic!("{short}: {error}"));
            let whole = (given.runs[0].0.to_string(), given.runs[0].1.clone());
            let refusing: Vec<_> = (0..=given.asked)
                .flat_map(|refusal| {
                    [
                        NativeRunSpec {
                            refusal: Some(refusal),
                            ..spec.clone()
                        },
                        spec.clone(),
                    ]
                })
                .collect();
            let refused = run_native_counted(&program, &refusing, bits, level)
                .unwrap_or_else(|error| panic!("{short}: {error}"));
            for (at, (end, trace)) in refused.runs.iter().enumerate() {
                let run = (end.to_string(), trace.clone());
                let request = at as u64 / 2;
                if at % 2 == 1 || request == given.asked {
                    assert_eq!(
                        run, whole,
                        "{short} run {index}, {bits} bits, after {request}"
                    );
                } else {
                    assert_eq!(
                        run.0, "exhausted",
                        "{short}, {bits} bits, request {request}"
                    );
                    assert!(whole.1.starts_with(&run.1), "{short}, request {request}");
                }
            }
            asked_here += given.asked;
            tried += 1;
        }
        assert_eq!(tried, chosen.len(), "{bits} bits");
        asked_in_all.push(asked_here);
    }
    // The requests of the nine runs: the same at both widths and levels. The
    // six that were chosen first make 113; the three given maps make 17,
    // none for the storage of a tree that the harness gives.
    assert_eq!(asked_in_all, [130, 130]);
}

/// The number of entries of a map value written by the script.
fn map_len(value: &Value) -> usize {
    match value {
        Value::Map(entries) => entries.len(),
        _ => 0,
    }
}

/// The arguments of a run as a directive writes them, a map as its number
/// of entries.
fn args_text(arguments: &[Value]) -> String {
    arguments
        .iter()
        .map(|value| match value {
            Value::Map(entries) => entries.len().to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// [U26] Decisions that give a value, and `x := ω(ā)` ([U6]), in compiled
/// code: the reader gives the core the decision and one guarded bind or
/// assignment for each arm that gives a value, so compiled code has nothing
/// of its own to do. Every run of both Rails files, scalars and data, as the
/// reader gives them to the core, at both widths, at `-O0` and `-O2`, ends
/// with the oracle's end and trace and the erased semantics', and leaves no
/// allocation live.
#[test]
fn decisions_that_give_a_value_run_in_compiled_code_as_the_oracle_runs_them_u26() {
    for (label, rails, count) in [
        (
            "slice1_surface/value_decisions.rails",
            include_str!("slice1_surface/value_decisions.rails"),
            28,
        ),
        (
            "slice2_surface/value_decisions.rails",
            include_str!("slice2_surface/value_decisions.rails"),
            14,
        ),
    ] {
        let tree = surface::elaborate(rails).unwrap_or_else(|e| panic!("{label}: {e}"));
        let runs: Vec<&str> = rails
            .lines()
            .filter(|line| line.starts_with("//! run"))
            .collect();
        let printed = format!("{}\n{}\n", tree.print(), runs.join("\n"));
        let (program, specs) = script::native_runs(&printed).expect("the file reads");
        assert_eq!(specs.len(), count, "{label}");
        check::check(&program).unwrap_or_else(|e| panic!("{label}: {e}"));
        for bits in [32, 64] {
            verify_native_specs(label, &program, &specs, bits);
        }
    }
}
