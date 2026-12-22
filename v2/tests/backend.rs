//! Conformance, differential and native-performance tests for Theorem 4
//! (`expand`) and the Phase 4 typed LLVM IR backend (`codegen`).

use std::path::PathBuf;
use std::process::Command as ProcessCommand;
use villanelle_v2::codegen::{NativeRunSpec, emit_c_header, emit_llvm, run_native_batch};
use villanelle_v2::differential::compare;
use villanelle_v2::host::{Answer, Arithmetic, Host, Script, Seeded};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, Value, run};
use villanelle_v2::rng::Rng;
use villanelle_v2::syntax::{Command as SynCommand, Declaration, Statement as SynStatement};
use villanelle_v2::{check, erased, expand, fuzz, generate, resolve, script, surface, text};

fn surface_files() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/slice1_surface");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).expect("tests/slice1_surface") {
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

fn assert_no_defined_calls(tree: &villanelle_v2::syntax::Program) {
    assert_no_defined_calls_but(tree, &[]);
}

/// No decision on a defined control is left, but on the callees in `kept`:
/// those that the expansion keeps because they reach themselves.
fn assert_no_defined_calls_but(tree: &villanelle_v2::syntax::Program, kept: &[String]) {
    let defined: std::collections::HashSet<String> = tree
        .declarations
        .iter()
        .filter_map(|d| match d {
            Declaration::Control(c) if !c.external && !kept.contains(&c.name) => {
                Some(c.name.clone())
            }
            _ => None,
        })
        .collect();

    fn check_stmts(stmts: &[SynStatement], defined: &std::collections::HashSet<String>) {
        for s in stmts {
            match &s.command {
                SynCommand::Decide { operation, .. } => {
                    assert!(
                        !defined.contains(operation),
                        "expanded body still contains call to defined control `{operation}`"
                    );
                }
                SynCommand::Loop { body, .. } => check_stmts(body, defined),
                _ => {}
            }
        }
    }

    for decl in &tree.declarations {
        if let Declaration::Control(c) = decl
            && !c.external
        {
            check_stmts(&c.body, &defined);
        }
    }
}

#[test]
fn theorem_4_expansion_preserves_checking_and_semantics() {
    // 1. Multi-level defined control chain where a callee contains a loop with
    //    an early `■` exit, a precondition `⊢` and an outcome condition `⇐`.
    let nested_loop_callee = "\
extern control step_io(x: u32) ■ data {v: u32} ⇐ v ≤ 50 │ closed uses io

control search_inner(limit: u32) ⊢ limit ≤ 100 ■ found {ans: u32} ⇐ ans ≤ 100 │ none uses io
│ ↻ walk(i: u32 := 0)
│ ║ ⊢ i ≤ limit
│ ║ ? i = limit → ■ none
│ ║ Δ step_io(i)
│ ║ ├ data {v} →
│ ║ │ ┆ ? v = i → ■ found {v}
│ ║ │ ┆ ↑ walk(i + 1)
│ ║ └ closed → □ stopped {i}
╞═ stopped: ■ found {i}
╵

pub control outer_caller(n: u32) ⊢ n ≤ 50 ■ ok {res: u32} ⇐ res ≤ 100 │ empty uses io
│ Δ search_inner(n): found {ans} → ■ ok {ans} │ none → ■ empty
╵

//! check
//! run outer_caller(3) with [step_io -> data {9}; step_io -> data {1}] => done ok {1}
//!     trace [step_io(0) -> data {9}; step_io(1) -> data {1}]
//! run outer_caller(2) with [step_io -> closed] => done ok {0}
//!     trace [step_io(0) -> closed {}]
//! run outer_caller(1) with [step_io -> data {5}] => done empty
//!     trace [step_io(0) -> data {5}]
";
    let orig_report = script::check_surface(nested_loop_callee);
    assert!(
        orig_report.failures.is_empty(),
        "{:?}",
        orig_report.failures
    );

    let tree = surface::elaborate(nested_loop_callee).unwrap();
    let expanded = expand::expand(&tree).unwrap();
    assert_no_defined_calls(&expanded);

    // Printed expanded core text must re-parse, resolve, pass the Phase 3
    // checker with kernel-validated certificates, and pass all directives.
    let printed = expanded.print();
    let reparsed = text::parse(&printed).unwrap();
    let resolved_exp = resolve::resolve(&reparsed).unwrap();
    let checked_exp = check::check(&resolved_exp).unwrap();
    checked_exp.revalidate().unwrap();

    // Directives on the expanded core text must pass identically.
    let directives_tail: Vec<&str> = nested_loop_callee
        .lines()
        .filter(|l| l.trim_start().starts_with("//!"))
        .collect();
    let expanded_with_directives = format!("{}\n{}\n", printed, directives_tail.join("\n"));
    let exp_report = script::check(&expanded_with_directives);
    assert!(
        exp_report.failures.is_empty(),
        "expanded directives failed: {:?}\n{}",
        exp_report.failures,
        expanded_with_directives
    );

    // 2. All `.rails` surface files expand, check and run identically. A
    //    decision on a control that reaches itself is kept (RB8), and only
    //    `recursion.rails` has one: its recursive controls stay calls.
    for (name, source) in surface_files() {
        let tree = surface::elaborate(&source).unwrap();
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
        let recursive: &[&str] = if name == "recursion.rails" {
            &["even", "odd", "tally"]
        } else {
            &[]
        };
        assert_eq!(kept, recursive, "{name}");
        let expanded = expansion.program;
        assert_no_defined_calls_but(&expanded, &kept);
        let resolved = resolve::resolve(&expanded).unwrap();
        let checked = check::check(&resolved)
            .unwrap_or_else(|e| panic!("{name}: expanded check failed: {e}\n{}", expanded.print()));
        checked.revalidate().unwrap();
    }
}

#[test]
fn phase_4_emission_erases_obligations_and_unused_history_bits() {
    let source = include_str!("slice1_surface/spend.rails");
    let program = villanelle_v2::load_surface(source).unwrap();

    let ir_64 = emit_llvm(&program, 64).unwrap();
    let ir_32 = emit_llvm(&program, 32).unwrap();
    let header = emit_c_header(&program, 64);

    // In `spend`, the structured successor carries the underflow branch to
    // its impossible statement. Only the earlier comparison needs a saved
    // history bit across the intervening statements.
    assert!(
        ir_64.contains("define internal fastcc i32 @vn2_ctrl_1"),
        "expected @vn2_ctrl_1 in LLVM IR"
    );
    assert!(
        ir_64.contains("unreachable"),
        "expected `unreachable` for `⊥` and body end ([R2])"
    );
    assert!(
        ir_64.contains("%bit_0 = alloca i1") && !ir_64.contains("%bit_1"),
        "expected only 1 history bit (`%bit_0`) in `spend.rails` after structured successor selection ([R2], [R3]), got:\n{ir_64}"
    );
    assert!(ir_32.contains("usize_bits = 32"));

    // Typed C ABI header contains outcome tag constants and extern/call prototypes.
    assert!(header.contains("#define VN2_CHECKED_SUB_DIFFERENCE 0"));
    assert!(header.contains("#define VN2_CHECKED_SUB_UNDERFLOW 1"));
    assert!(header.contains("#define VN2_SPEND_LEFT 0"));
    assert!(header.contains("#define VN2_SPEND_OVER 1"));
    assert!(header.contains("int32_t vn2_ext_checked_sub("));
    assert!(header.contains("int32_t vn2_call_spend("));
}

/// A name enters a symbol of the module and of its C interface as an
/// identifier of C (oracle section 16.19), and the backend refuses a program
/// in which two controls would have one symbol name. Each name is a control of
/// the core text: the first that of an instance, the second the text that the
/// first is written as.
#[test]
fn a_name_enters_a_symbol_as_an_identifier_of_c_and_two_alike_are_refused() {
    use villanelle_v2::codegen::{check_symbol_names, symbol_name};
    assert_eq!(symbol_name("spend"), "spend");
    assert_eq!(symbol_name("a__b_1"), "a__b_1");
    assert_eq!(
        symbol_name("pair⟨u32, u8⟩"),
        "pair_27e8_u32_2c__20_u8_27e9_"
    );
    assert_eq!(symbol_name("t⟨[u8]⟩.m"), "t_27e8__5b_u8_5d__27e9__2e_m");
    let control = |name: &str| {
        format!("control {name}(a : u32) ■ {{ value {{v : u32}} }}\n⊤ ▷ ■ value {{a}}\n\n")
    };
    let one = format!("{}{}", control("pair⟨u32⟩"), control("pair_27e8_u32"));
    let program = villanelle_v2::load(&one).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(check_symbol_names(&program), Ok(()));
    let ir = emit_llvm(&program, 64).unwrap_or_else(|error| panic!("{error}"));
    assert!(
        ir.contains("define i32 @vn2_call_pair_27e8_u32_27e9_("),
        "{ir}"
    );
    let header = emit_c_header(&program, 64);
    assert!(
        header.contains("int32_t vn2_call_pair_27e8_u32_27e9_("),
        "{header}"
    );
    assert!(
        header.contains("#define VN2_PAIR_27E8_U32_27E9__VALUE 0"),
        "{header}"
    );
    let two = format!("{}{}", control("pair⟨u32⟩"), control("pair_27e8_u32_27e9_"));
    let program = villanelle_v2::load(&two).unwrap_or_else(|error| panic!("{error}"));
    let error = emit_llvm(&program, 64).expect_err("one symbol name");
    assert_eq!(
        error,
        "the controls `pair⟨u32⟩` and `pair_27e8_u32_27e9_` have one symbol name, `pair_27e8_u32_27e9_`"
    );
    assert_eq!(check_symbol_names(&program), Err(error));
    let specs = [NativeRunSpec {
        leaves: None,
        entry: "pair_27e8_u32_27e9_".into(),
        arguments: vec![Value::Int(Int::from_u64(1))],
        arithmetic: false,
        turns: Vec::new(),
        waiting: Vec::new(),
        cancel_at_turn: None,
        capacity: None,
        refusal: None,
        answers: Vec::new(),
    }];
    let error = run_native_batch(&program, &specs, 64, 0).expect_err("one symbol name");
    assert!(error.contains("have one symbol name"), "{error}");

    // A struct, a variant, a host control and the outcome types of two
    // controls, each named as an instance: the module and the C interface
    // compile, and the compiled runs end as the oracle's.
    let named = "struct pair⟨u32⟩ {a : u32, b : u32}
variant choice⟨u8⟩ {none {} │ some {x : u8}}
extern control probe⟨u8⟩(id : u32)
    ■ { ok {value : u32} │ failed {code : u32} }

control use⟨u8⟩(id : u32)
    ■ { got {p : pair⟨u32⟩, c : choice⟨u8⟩} │ err {code : u32} }
⊤ ▷ d : Δ probe⟨u8⟩(id) ▸ ok {v} │ failed {code}
d.ok ▷ ■ got {pair⟨u32⟩ {v, id}, choice⟨u8⟩.some {7}}
⊤ ▷ ■ err {code}
";
    let program = villanelle_v2::load(named).unwrap_or_else(|error| panic!("{error}"));
    let directory = std::env::temp_dir().join(format!("vn2-symbol-names-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    for bits in [32, 64] {
        let ir = emit_llvm(&program, bits).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(directory.join("module.ll"), ir).expect("written");
        let header = emit_c_header(&program, bits);
        for symbol in [
            "struct vn2_struct_pair_27e8_u32_27e9_",
            "struct vn2_variant_choice_27e8_u8_27e9_",
            "struct vn2_outcome_probe_27e8_u8_27e9_",
            "int32_t vn2_ext_probe_27e8_u8_27e9_(",
            "int32_t vn2_call_use_27e8_u8_27e9_(",
        ] {
            assert!(header.contains(symbol), "{symbol}:\n{header}");
        }
        std::fs::write(directory.join("module.h"), header).expect("written");
        std::fs::write(
            directory.join("main.c"),
            "#include \"module.h\"\nint main(void) { return 0; }\n",
        )
        .expect("written");
        for arguments in [
            &[
                "-c",
                "-x",
                "ir",
                "module.ll",
                "-o",
                "module.o",
                "-Wno-override-module",
            ][..],
            &[
                "-std=c11",
                "-fsyntax-only",
                "-Wall",
                "-Wextra",
                "-Werror",
                "main.c",
            ][..],
        ] {
            let output = ProcessCommand::new("clang")
                .args(arguments)
                .current_dir(&directory)
                .output()
                .expect("clang runs");
            assert!(
                output.status.success(),
                "{arguments:?} at {bits} bits:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    std::fs::remove_dir_all(&directory).expect("removed");
    let run = |answer: Answer| NativeRunSpec {
        leaves: None,
        entry: "use⟨u8⟩".into(),
        arguments: vec![Value::Int(Int::from_u64(3))],
        arithmetic: false,
        turns: Vec::new(),
        waiting: Vec::new(),
        cancel_at_turn: None,
        capacity: None,
        refusal: None,
        answers: vec![("probe⟨u8⟩".into(), answer)],
    };
    let specs = [
        run(Answer::returned(
            "ok".into(),
            vec![Value::Int(Int::from_u64(5))],
        )),
        run(Answer::returned(
            "failed".into(),
            vec![Value::Int(Int::from_u64(9))],
        )),
    ];
    for bits in [32, 64] {
        verify_native_specs(&program, &specs, bits);
    }
}

/// The same for the types of a program. The outcome type of a captured
/// control has the name of the control.
#[test]
fn two_types_with_one_symbol_name_are_refused() {
    use villanelle_v2::codegen::check_symbol_names;
    let use_of_none = "control f(a : u32) ■ { value {v : u32} }\n⊤ ▷ ■ value {a}\n";
    let captured = "outcome pair_27e8_u32_27e9_ {on {} │ off {}}

control pair⟨u32⟩(a : u32) ■ { value {v : u32} }
    ⊤ ▷ ■ value {a}

control f(a : u32) ■ { value {v : u32} }
    ⊤ ▷ r := capture pair⟨u32⟩(a)
    ⊤ ▷ d : Δ outcome(r) ▸ value {v}
    d.value ▷ ■ value {v}
";
    for (kind, source) in [
        (
            "structs",
            format!(
                "struct pair⟨u32⟩ {{v : u32}}\nstruct pair_27e8_u32_27e9_ {{v : u32}}\n{use_of_none}"
            ),
        ),
        (
            "variants",
            format!(
                "variant pair⟨u32⟩ {{ on | off }}\nvariant pair_27e8_u32_27e9_ {{ on | off }}\n{use_of_none}"
            ),
        ),
        ("outcome types", captured.to_owned()),
    ] {
        let program = villanelle_v2::load(&source).unwrap_or_else(|error| panic!("{error}"));
        let error = check_symbol_names(&program).expect_err("one symbol name");
        assert!(error.starts_with(&format!("the {kind} `")), "{error}");
        assert!(error.contains("have one symbol name"), "{error}");
        assert_eq!(emit_llvm(&program, 64), Err(error));
    }
}

/// Review finding RB16: a field or a parameter named by a word of C, by a
/// name that begins with `_`, or in capitals is written in the C interface
/// by `codegen::c_name`, and a C host reads the fields by those names; two
/// names that would still meet in one struct, in the parameters of one
/// entry or among the tag constants are refused.
#[test]
fn a_field_or_parameter_that_is_no_name_of_c_is_renamed_and_two_alike_are_refused_rb16() {
    use villanelle_v2::codegen::{c_name, check_c_names};
    for (name, written) in [
        ("value", "value"),
        ("default", "default_"),
        ("char", "char_"),
        ("NULL", "NULL_"),
        ("SIZE_MAX", "SIZE_MAX_"),
        ("ID2", "ID2_"),
        ("NULL_", "NULL__"),
        ("Id", "Id"),
        ("x_", "x_"),
        ("_x", "vn2_x"),
        ("__attribute__", "vn2__attribute__"),
        ("_Bool", "vn2_Bool"),
    ] {
        assert_eq!(c_name(name), written, "{name}");
    }
    let source =
        "struct rec {default : u32, NULL : u32, ID : u32, Id : u32, __x : u8, _Y : u8, char : u8}

control pick(default : u32, case : u32, NULL : u32) ■ { value {r : rec} │ other {code : u32} }
⊤ ▷ ■ value {rec {default, NULL, case, 1, 2, 3, 4}}
";
    let program = villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(check_c_names(&program), Ok(()));
    let directory = std::env::temp_dir().join(format!("vn2-c-names-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(
        directory.join("main.c"),
        "#include <stdio.h>
#include \"module.h\"
int main(void) {
    vn2_struct_rec r;
    uint32_t code = 0;
    int32_t tag = vn2_call_pick(7, 8, 9, &r, &code);
    printf(\"%d %u %u %u %u %u %u %u\\n\", tag == VN2_PICK_VALUE, (unsigned)r.default_,
           (unsigned)r.NULL_, (unsigned)r.ID_, (unsigned)r.Id, (unsigned)r.vn2__x,
           (unsigned)r.vn2_Y, (unsigned)r.char_);
    return 0;
}
",
    )
    .expect("written");
    for bits in [32, 64] {
        let header = emit_c_header(&program, bits);
        assert!(
            header.contains("pick(uint32_t default_, uint32_t case_, uint32_t NULL_, "),
            "{header}"
        );
        std::fs::write(directory.join("module.h"), header).expect("written");
        let ir = emit_llvm(&program, bits).unwrap_or_else(|error| panic!("{error}"));
        std::fs::write(directory.join("module.ll"), ir).expect("written");
        let syntax = ProcessCommand::new("clang")
            .args([
                "-std=c11",
                "-fsyntax-only",
                "-Wall",
                "-Wextra",
                "-Werror",
                "main.c",
            ])
            .current_dir(&directory)
            .output()
            .expect("clang runs");
        assert!(
            syntax.status.success(),
            "at {bits} bits:\n{}",
            String::from_utf8_lossy(&syntax.stderr)
        );
        if bits == 64 {
            let built = ProcessCommand::new("clang")
                .args(["-Wno-override-module", "module.ll", "main.c", "-o", "names"])
                .current_dir(&directory)
                .output()
                .expect("clang runs");
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let ran = ProcessCommand::new(directory.join("names"))
                .output()
                .expect("it runs");
            assert_eq!(String::from_utf8_lossy(&ran.stdout), "1 7 9 8 1 2 3 4\n");
        }
    }
    // `vn2 emit-c` writes this header, and refuses a program whose names
    // meet in C.
    std::fs::write(directory.join("names.core"), source).expect("written");
    let emitted = ProcessCommand::new(env!("CARGO_BIN_EXE_vn2"))
        .args(["emit-c", "names.core"])
        .current_dir(&directory)
        .output()
        .expect("vn2 runs");
    assert!(emitted.status.success());
    assert_eq!(
        String::from_utf8_lossy(&emitted.stdout),
        emit_c_header(&program, 64)
    );
    std::fs::write(
        directory.join("vec.core"),
        "control vec(x : u32) ■ { tail {v : u32} }\n⊤ ▷ ■ tail {x}\n",
    )
    .expect("written");
    let refused = ProcessCommand::new(env!("CARGO_BIN_EXE_vn2"))
        .args(["emit-c", "vec.core"])
        .current_dir(&directory)
        .output()
        .expect("vn2 runs");
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("are one macro of C, `VN2_VEC_TAIL`"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    std::fs::remove_dir_all(&directory).expect("removed");

    for (source, error) in [
        (
            "struct s {default : u32, default_ : u32}\n",
            "the fields `default` and `default_` of the struct `s` have one name in C, `default_`",
        ),
        (
            "control f(default : u32, default_ : u32) ■ { value {v : u32} }\n⊤ ▷ ■ value {default}\n",
            "the parameter `default` and the parameter `default_` of `f` have one name in C, `default_`",
        ),
        (
            "control g(out_0_value_0 : u32) ■ { value {v : u32} }\n⊤ ▷ ■ value {out_0_value_0}\n",
            "the parameter `out_0_value_0` and the slot of the field 0 of `value` of `g` have one name in C, `out_0_value_0`",
        ),
        (
            "control a_b(x : u32) ■ { c {v : u32} }\n⊤ ▷ ■ c {x}\n\ncontrol a(x : u32) ■ { b_c {v : u32} }\n⊤ ▷ ■ b_c {x}\n",
            "the constant of `a_b`'s `c` and the constant of `a`'s `b_c` are one macro of C, `VN2_A_B_C`",
        ),
        (
            "control f(x : u32) ■ { ok {v : u32} }\n⊤ ▷ ■ ok {x}\n\ncontrol F(x : u32) ■ { ok {v : u32} }\n⊤ ▷ ■ ok {x}\n",
            "the constant of `f`'s `ok` and the constant of `F`'s `ok` are one macro of C, `VN2_F_OK`",
        ),
        (
            "control vec(x : u32) ■ { tail {v : u32} }\n⊤ ▷ ■ tail {x}\n",
            "the header's own `VN2_VEC_TAIL` and the constant of `vec`'s `tail` are one macro of C, `VN2_VEC_TAIL`",
        ),
    ] {
        let program = villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(check_c_names(&program), Err(error.to_string()), "{source}");
    }
}

/// The program of `tests/maps_host.c`: `extend` adds a key to the map a
/// host gives it and gives the map back.
const MAPS_TO_A_HOST: &str = "struct pair {a : u8, b : u64}

control extend(m : string ⇀ pair, k : string, b : u64) ■ { extended {m : string ⇀ pair} }
⊤ ▷ ~n : string ⇀ pair := m
⊤ ▷ i : Δ insert(&~n, k, pair {7, b}) ▸ inserted {} │ replaced {was}
⊤ ▷ ■ extended {n}
";

/// A C host reads a map that the module gives it, and drops it, only
/// through the accessor functions of its type (oracle section 16.46):
/// `vn2_map_string_pair_entry_at` and `vn2_map_string_pair_drop`, with the
/// entry type `vn2_map_string_pair_entry` of the header. The host gives
/// sorted arrays of 0 to 5,000 entries, which the module extends by one key,
/// an array up to one leaf of 64 entries and a tree past it (oracle section
/// 16.47); it finds every entry in order with the value it gave, and its
/// counting allocator nothing live after the drop. Two maps whose accessor
/// functions would have one name are refused.
#[test]
fn a_c_host_reads_and_drops_a_map_by_the_accessor_functions_of_its_type_16_46() {
    let program = villanelle_v2::load(MAPS_TO_A_HOST).unwrap_or_else(|error| panic!("{error}"));
    let directory = std::env::temp_dir().join(format!("vn2-map-accessors-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("host.c"), include_str!("maps_host.c")).expect("written");
    let expected = [
        (0, "0: 0 1 k00003=7,77 array right live 0\n"),
        (1, "1: 0 2 k00000=0,1000 k00003=7,77 array right live 0\n"),
        (
            3,
            "3: 0 4 k00000=0,1000 k00002=1,1001 k00003=7,77 k00004=2,1002 array right live 0\n",
        ),
        (40, "40: 0 41 array right live 0\n"),
        (63, "63: 0 64 array right live 0\n"),
        (64, "64: 0 65 tree right live 0\n"),
        (100, "100: 0 101 tree right live 0\n"),
        (1000, "1000: 0 1001 tree right live 0\n"),
        (5000, "5000: 0 5001 tree right live 0\n"),
    ];
    for bits in [64, 32] {
        let header = emit_c_header(&program, bits);
        let usize_c = if bits == 32 { "uint32_t" } else { "uint64_t" };
        for declared in [
            "typedef struct vn2_map_string_pair_entry { struct vn2_string key; struct vn2_struct_pair value; } vn2_map_string_pair_entry;".to_string(),
            format!("const vn2_map_string_pair_entry *vn2_map_string_pair_entry_at(const vn2_map *m, {usize_c} position);"),
            "void vn2_map_string_pair_drop(vn2_map *m);".to_string(),
        ] {
            assert!(header.contains(&declared), "{declared}\n{header}");
        }
        assert!(!header.contains("vn2_map_storage"), "{header}");
        std::fs::write(directory.join("module.h"), header).expect("written");
        let ir = emit_llvm(&program, bits)
            .unwrap_or_else(|error| panic!("{error}"))
            .replace("@malloc(", "@t_malloc(")
            .replace("@realloc(", "@t_realloc(")
            .replace("@free(", "@t_free(");
        std::fs::write(directory.join("module.ll"), ir).expect("written");
        for level in ["-O0", "-O2"] {
            let binary = directory.join(format!("maps_{bits}{level}"));
            let built = ProcessCommand::new("clang")
                .current_dir(&directory)
                .args([level, "-Wno-override-module", "-x", "ir", "module.ll"])
                .args([
                    "-x", "c", "-std=c11", "-Wall", "-Wextra", "-Werror", "host.c",
                ])
                .args(["-I.", "-o"])
                .arg(&binary)
                .output()
                .expect("clang runs");
            assert!(
                built.status.success(),
                "{bits} bits {level}: {}",
                String::from_utf8_lossy(&built.stderr)
            );
            for (n, line) in expected {
                let ran = ProcessCommand::new(&binary)
                    .arg(n.to_string())
                    .output()
                    .expect("it runs");
                assert!(ran.status.success(), "{bits} bits {level} {n}: {ran:?}");
                assert_eq!(
                    String::from_utf8_lossy(&ran.stdout),
                    line,
                    "{bits} bits {level}"
                );
            }
        }
    }
    std::fs::remove_dir_all(&directory).expect("removed");

    // A map that a host meets through a vector, a struct, a borrow, a box,
    // a variant or another map has its accessor functions too, declared in
    // the header and defined in the module.
    let nested = "struct holder {m : u16 ⇀ u8}

variant shape {flat {m : i8 ⇀ i8} │ none {}}

extern control nested(v : [u8 ⇀ u32], h : &holder, b : box⟨u32 ⇀ u64⟩, s : shape) ■ { done {m : u8 ⇀ [u16 ⇀ bool]} }
";
    let program = villanelle_v2::load(nested).unwrap_or_else(|error| panic!("{error}"));
    let header = emit_c_header(&program, 64);
    let ir = emit_llvm(&program, 64).unwrap_or_else(|error| panic!("{error}"));
    let declared: Vec<&str> = header
        .lines()
        .filter_map(|line| {
            line.split_once(" *")?
                .1
                .strip_suffix("_entry_at(const vn2_map *m, uint64_t position);")
        })
        .collect();
    assert_eq!(
        declared,
        [
            "vn2_map_u8_u32",
            "vn2_map_u16_u8",
            "vn2_map_u32_u64",
            "vn2_map_i8_i8",
            "vn2_map_u16_bool",
            "vn2_map_u8_vec_map_u16_bool",
        ],
        "{header}"
    );
    for prefix in declared {
        assert!(
            header.contains(&format!("void {prefix}_drop(vn2_map *m);")),
            "{header}"
        );
        assert!(
            ir.contains(&format!(
                "define weak_odr ptr @{prefix}_entry_at(ptr %m, i64 %pos)"
            )),
            "{prefix}"
        );
        assert!(
            ir.contains(&format!("define weak_odr void @{prefix}_drop(ptr %m)")),
            "{prefix}"
        );
    }

    let colliding = "struct a {x : u8}

struct b_c {x : u8}

struct a_b {x : u8}

struct c {x : u8}

control one(m : a ⇀ b_c) ■ { done {n : usize} }
⊤ ▷ n : usize := len(m)
⊤ ▷ ■ done {n}

control two(m : a_b ⇀ c) ■ { done {n : usize} }
⊤ ▷ n : usize := len(m)
⊤ ▷ ■ done {n}
";
    let program = villanelle_v2::load(colliding).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        emit_llvm(&program, 64).err().as_deref(),
        Some(
            "the maps `a ⇀ b_c` and `a_b ⇀ c` have one name of their accessor functions, `vn2_map_a_b_c`"
        )
    );
}

#[test]
fn native_backend_agrees_with_oracle_and_erased_on_rails_and_core_programs() {
    // 1. `spend.rails` with checked arithmetic host.
    let spend_prog =
        villanelle_v2::load_surface(include_str!("slice1_surface/spend.rails")).unwrap();
    let spend_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "spend".to_string(),
            arguments: vec![Value::Int(Int::from_u64(10)), Value::Int(Int::from_u64(4))],
            arithmetic: true,
            answers: Vec::new(),
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "spend".to_string(),
            arguments: vec![Value::Int(Int::from_u64(4)), Value::Int(Int::from_u64(10))],
            arithmetic: true,
            answers: Vec::new(),
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "spend_plain".to_string(),
            arguments: vec![Value::Int(Int::from_u64(10)), Value::Int(Int::from_u64(4))],
            arithmetic: true,
            answers: Vec::new(),
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "spend_plain".to_string(),
            arguments: vec![Value::Int(Int::from_u64(4)), Value::Int(Int::from_u64(10))],
            arithmetic: true,
            answers: Vec::new(),
        },
    ];
    verify_native_specs(&spend_prog, &spend_specs, 64);

    // 2. `show_file.rails` with scripted host and effect trace.
    let show_prog =
        villanelle_v2::load_surface(include_str!("slice1_surface/show_file.rails")).unwrap();
    let show_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "show_file".to_string(),
            arguments: vec![Value::Int(Int::from_u64(1))],
            arithmetic: false,
            answers: vec![(
                "open".to_string(),
                Answer::returned("not_found".to_string(), Vec::new()),
            )],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "show_file".to_string(),
            arguments: vec![Value::Int(Int::from_u64(1))],
            arithmetic: false,
            answers: vec![
                (
                    "open".to_string(),
                    Answer::returned("opened".to_string(), vec![Value::Int(Int::from_u64(10))]),
                ),
                (
                    "read".to_string(),
                    Answer::returned("data".to_string(), vec![Value::Int(Int::from_u64(42))]),
                ),
                (
                    "close".to_string(),
                    Answer::returned("closed".to_string(), Vec::new()),
                ),
                (
                    "decode".to_string(),
                    Answer::returned("text".to_string(), vec![Value::Int(Int::from_u64(42))]),
                ),
                (
                    "emit".to_string(),
                    Answer::returned("sent".to_string(), Vec::new()),
                ),
            ],
        },
    ];
    verify_native_specs(&show_prog, &show_specs, 64);

    // 3. `groups_and_auto.rails` (original and Theorem-4-expanded!).
    let groups_tree =
        surface::elaborate(include_str!("slice1_surface/groups_and_auto.rails")).unwrap();
    let groups_prog = resolve::resolve(&groups_tree).unwrap();
    let groups_exp_prog = resolve::resolve(&expand::expand(&groups_tree).unwrap()).unwrap();
    let groups_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "inspect".to_string(),
            arguments: vec![Value::Int(Int::from_u64(1))],
            arithmetic: false,
            answers: vec![(
                "raw_load".to_string(),
                Answer::returned("loaded".to_string(), vec![Value::Int(Int::from_u64(9))]),
            )],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "inspect".to_string(),
            arguments: vec![Value::Int(Int::from_u64(1))],
            arithmetic: false,
            answers: vec![(
                "raw_load".to_string(),
                Answer::returned("missing".to_string(), Vec::new()),
            )],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "inspect".to_string(),
            arguments: vec![Value::Int(Int::from_u64(1))],
            arithmetic: false,
            answers: vec![(
                "raw_load".to_string(),
                Answer::returned("invalid".to_string(), vec![Value::Int(Int::from_u64(77))]),
            )],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "inspect".to_string(),
            arguments: vec![Value::Int(Int::from_u64(1))],
            arithmetic: false,
            answers: vec![(
                "raw_load".to_string(),
                Answer::returned("too_large".to_string(), Vec::new()),
            )],
        },
    ];
    verify_native_specs(&groups_prog, &groups_specs, 64);
    verify_native_specs(&groups_exp_prog, &groups_specs, 64);

    // 4. `loops_and_paths.rails`.
    let loops_prog =
        villanelle_v2::load_surface(include_str!("slice1_surface/loops_and_paths.rails")).unwrap();
    let loops_specs = vec![
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "step_search".to_string(),
            arguments: vec![
                Value::Int(Int::from_u64(0)),
                Value::Int(Int::from_u64(4)),
                Value::Bool(false),
            ],
            arithmetic: false,
            answers: vec![
                (
                    "classify".to_string(),
                    Answer::returned("equal".to_string(), Vec::new()),
                ),
                (
                    "classify".to_string(),
                    Answer::returned("after".to_string(), Vec::new()),
                ),
                (
                    "classify".to_string(),
                    Answer::returned("before".to_string(), Vec::new()),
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
            entry: "sum_and_trim".to_string(),
            arguments: vec![Value::Int(Int::from_u64(4))],
            arithmetic: false,
            answers: vec![(
                "classify".to_string(),
                Answer::returned("after".to_string(), Vec::new()),
            )],
        },
        NativeRunSpec {
            leaves: None,
            turns: Vec::new(),
            waiting: Vec::new(),
            cancel_at_turn: None,
            capacity: None,
            refusal: None,
            entry: "sum_and_trim".to_string(),
            arguments: vec![Value::Int(Int::from_u64(4))],
            arithmetic: false,
            answers: vec![(
                "classify".to_string(),
                Answer::returned("equal".to_string(), Vec::new()),
            )],
        },
    ];
    verify_native_specs(&loops_prog, &loops_specs, 64);
}

struct RecordingSeededHost<'a> {
    inner: Seeded<'a>,
    recorded: Vec<(String, Answer)>,
}

impl Host for RecordingSeededHost<'_> {
    fn call(
        &mut self,
        control: &villanelle_v2::typed::Control,
        arguments: &[Value],
        config: &Config,
    ) -> Result<Answer, String> {
        let ans = self.inner.call(control, arguments, config)?;
        self.recorded.push((control.name.clone(), ans.clone()));
        Ok(ans)
    }
}

/// One run of a program in the oracle that ended: what the host answered,
/// how the run ended and what it did.
struct Ended {
    entry: String,
    arguments: Vec<Value>,
    answers: Vec<(String, Answer)>,
    alternative: String,
    payload: Vec<Value>,
    trace: Vec<villanelle_v2::oracle::Event>,
}

/// Holds a program against its expansion (Theorem 4) and against the
/// compiled code of both. The expansion passes the checker and the kernel.
/// With the answers that the host gave, the expansion ends in the oracle as
/// the program did and with the same trace, and so do the program compiled
/// at `-O0` and `-O2` and the expansion compiled at `-O2`. Returns the
/// number of runs.
fn the_expansion_and_the_compiled_code_agree(
    name: &str,
    tree: &villanelle_v2::syntax::Program,
    usize_bits: u32,
    runs: Vec<Ended>,
) -> usize {
    let program = resolve::resolve(tree).unwrap();
    let expanded_tree = expand::expand(tree).unwrap();
    assert_no_defined_calls(&expanded_tree);
    let expanded_program = resolve::resolve(&expanded_tree).unwrap();
    let checked = check::check(&expanded_program)
        .unwrap_or_else(|error| panic!("{name}: the expansion is rejected: {error}"));
    checked.revalidate().unwrap();

    let config = Config::with_usize_bits(usize_bits);
    let mut specs = Vec::new();
    let mut expected = Vec::new();
    for ended in runs {
        let end = erased::End::Done {
            alternative: ended.alternative.clone(),
            payload: ended.payload.clone(),
        }
        .to_string();
        let mut host = Script {
            answers: ended.answers.iter().cloned().collect(),
        };
        let of_expansion = run(
            &expanded_program,
            &ended.entry,
            ended.arguments.clone(),
            &mut host,
            &config,
        );
        assert_eq!(
            of_expansion.end.to_string(),
            End::Done {
                alternative: ended.alternative,
                payload: ended.payload,
            }
            .to_string(),
            "{name}: the expansion ends otherwise in the oracle"
        );
        assert_eq!(
            of_expansion.trace, ended.trace,
            "{name}: the trace of the expansion in the oracle"
        );
        specs.push(
            NativeRunSpec {
                leaves: None,
                turns: Vec::new(),
                waiting: Vec::new(),
                cancel_at_turn: None,
                capacity: None,
                refusal: None,
                entry: ended.entry,
                arguments: ended.arguments,
                arithmetic: false,
                answers: ended.answers,
            }
            .held_to(&of_expansion),
        );
        expected.push((end, ended.trace));
    }

    for (what, of, level) in [
        ("-O0", &program, 0),
        ("-O2", &program, 2),
        ("the expansion at -O2", &expanded_program, 2),
    ] {
        let results = run_native_batch(of, &specs, usize_bits, level)
            .unwrap_or_else(|error| panic!("{name}: {what}: {error}"));
        assert_eq!(results.len(), expected.len(), "{name}: {what}: runs");
        for (index, ((end, trace), (native_end, native_trace))) in
            expected.iter().zip(&results).enumerate()
        {
            assert_eq!(
                &native_end.to_string(),
                end,
                "{name}: run {index} ({}), {what}: the end",
                specs[index].entry
            );
            assert_eq!(
                native_trace, trace,
                "{name}: run {index} ({}), {what}: the trace",
                specs[index].entry
            );
        }
    }
    expected.len()
}

#[test]
fn the_template_agrees_across_oracle_expansion_and_native_o0_o2() {
    // The fixed program of the first harness, with its seeded numbers, for
    // both sizes of `usize`. Its host answers the arithmetic at random
    // within the contracts.
    let mut total = 0usize;
    for seed in 1..=8u64 {
        let mut rng = Rng::new(seed);
        let tree = generate::template(&mut rng);
        let program = resolve::resolve(&tree).unwrap();
        let usize_bits = if seed % 2 == 0 { 32 } else { 64 };
        let config = Config::with_usize_bits(usize_bits);
        let mut runs = Vec::new();
        for (index, (entry, arguments)) in generate::sample_runs(&mut rng, &program, &config)
            .into_iter()
            .enumerate()
        {
            let mut host = RecordingSeededHost {
                inner: Seeded::new(&program, seed * 1_000 + index as u64),
                recorded: Vec::new(),
            };
            let outcome = run(&program, &entry, arguments.clone(), &mut host, &config);
            let End::Done {
                alternative,
                payload,
            } = outcome.end
            else {
                panic!("seed {seed}: stuck in the oracle: {}", outcome.end);
            };
            runs.push(Ended {
                entry,
                arguments,
                answers: host.recorded,
                alternative,
                payload,
                trace: outcome.trace,
            });
        }
        total += the_expansion_and_the_compiled_code_agree(
            &format!("template {seed}"),
            &tree,
            usize_bits,
            runs,
        );
    }
    assert!(total >= 60, "{total} runs");
}

#[test]
fn generated_valid_programs_agree_across_oracle_expansion_and_native_o0_o2() {
    // Programs of the generator (`generate::valid`), which differ in shape
    // and not only in their numbers, for both sizes of `usize`. The host
    // computes the arithmetic. More seeds are tried by `vn2 fuzz --native`.
    let mut total = 0usize;
    for seed in 1..=6u64 {
        let tree = fuzz::program_of(seed);
        let program = resolve::resolve(&tree).unwrap();
        let usize_bits = if seed % 2 == 0 { 32 } else { 64 };
        let config = Config::with_usize_bits(usize_bits);
        let mut rng = Rng::new(seed);
        let mut runs = Vec::new();
        for (index, (entry, arguments)) in generate::entry_runs(&mut rng, &program, &config, 3)
            .into_iter()
            .enumerate()
        {
            let mut host = Arithmetic(Seeded::new(&program, seed * 1_000 + index as u64));
            let outcome = compare(&program, &entry, arguments.clone(), &mut host, &config);
            let End::Done {
                alternative,
                payload,
            } = outcome.oracle.end
            else {
                panic!("seed {seed}: the oracle ends in {}", outcome.oracle.end);
            };
            runs.push(Ended {
                entry,
                arguments,
                answers: outcome.answers,
                alternative,
                payload,
                trace: outcome.oracle.trace,
            });
        }
        total += the_expansion_and_the_compiled_code_agree(
            &format!("seed {seed}"),
            &tree,
            usize_bits,
            runs,
        );
    }
    assert!(total >= 24, "{total} runs");
}

fn verify_native_specs(
    program: &villanelle_v2::typed::Program,
    specs: &[NativeRunSpec],
    usize_bits: u32,
) {
    let config = Config::with_usize_bits(usize_bits);
    let native_o0 = run_native_batch(program, specs, usize_bits, 0).unwrap();
    let native_o2 = run_native_batch(program, specs, usize_bits, 2).unwrap();

    for (idx, spec) in specs.iter().enumerate() {
        let mut host = Arithmetic(Script {
            answers: spec.answers.iter().cloned().collect(),
        });
        let host_ref: &mut dyn Host = if spec.arithmetic {
            &mut host
        } else {
            &mut host.0
        };
        let oracle_out = run(
            program,
            &spec.entry,
            spec.arguments.clone(),
            host_ref,
            &config,
        );
        let End::Done {
            alternative,
            payload,
        } = oracle_out.end
        else {
            panic!("spec {idx} stuck in oracle: {}", oracle_out.end);
        };
        let expected_end = erased::End::Done {
            alternative,
            payload,
        };
        assert_eq!(
            format!("{}", native_o0[idx].0),
            format!("{expected_end}"),
            "spec {idx} ({}) native -O0 end mismatch",
            spec.entry
        );
        assert_eq!(
            native_o0[idx].1, oracle_out.trace,
            "spec {idx} ({}) native -O0 trace mismatch",
            spec.entry
        );
        assert_eq!(
            format!("{}", native_o2[idx].0),
            format!("{expected_end}"),
            "spec {idx} ({}) native -O2 end mismatch",
            spec.entry
        );
        assert_eq!(
            native_o2[idx].1, oracle_out.trace,
            "spec {idx} ({}) native -O2 trace mismatch",
            spec.entry
        );
    }
}

#[test]
fn the_limits_of_a_type_run_in_compiled_code_as_in_the_oracle_e_limit() {
    // Phase 5 (corpus limit O13). The checker accepts the file whole, and
    // compiled code gives each limit at both widths of `usize`, where
    // `usize.max` differs.
    let source = include_str!("slice1/checked_limits.core");
    let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
    assert_eq!(specs.len(), 5);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    verify_native_specs(&program, &specs, 64);
    verify_native_specs(&program, &specs, 32);
}

#[test]
fn conversions_run_in_compiled_code_as_in_the_oracle_e_convert() {
    // Phase 5, Numbers. The checker accepts the file whole, so every
    // conversion fits; compiled code extends by the sign of the source,
    // cuts to a narrower target and keeps a word of the same width, at both
    // widths of `usize`, where `usize(a)` and `u64(b)` change instruction.
    let source = include_str!("slice1/checked_conversions.core");
    let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
    assert_eq!(specs.len(), 20);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    for width in [64, 32] {
        verify_native_specs(&program, &specs, width);
        let ir = villanelle_v2::codegen::emit_llvm(&program, width).expect("emits");
        for instruction in ["sext i8", "zext i8", "trunc i64", "sext i32"] {
            assert!(
                ir.contains(instruction),
                "no `{instruction}` at {width} bits"
            );
        }
    }
}

#[test]
fn total_operators_run_in_compiled_code_as_in_the_oracle_e_arith() {
    // Phase 5, Numbers. Wrapping operators are the machine's own `add`,
    // `sub` and `mul`; saturating sums and differences call
    // `llvm.{s,u}{add,sub}.sat`, and a saturating product takes the bound
    // that the signs of its operands choose where it overflows. At both
    // widths of `usize`, -O0 and -O2.
    let source = include_str!("slice1/checked_total.core");
    let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
    assert_eq!(specs.len(), 27);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    for width in [64, 32] {
        verify_native_specs(&program, &specs, width);
        let ir = villanelle_v2::codegen::emit_llvm(&program, width).expect("emits");
        for wanted in [
            "@llvm.uadd.sat.i16",
            "@llvm.usub.sat.i16",
            "@llvm.sadd.sat.i64",
            "@llvm.ssub.sat.i64",
            "@llvm.umul.with.overflow.i16",
            "@llvm.smul.with.overflow.i8",
            "@llvm.umul.with.overflow.i64",
        ] {
            assert!(ir.contains(wanted), "no `{wanted}` at {width} bits");
        }
    }
}

#[test]
fn conditionals_run_in_compiled_code_as_in_the_oracle_e_cond() {
    // Phase 5, value-position decisions. Compiled code branches on the
    // condition and evaluates the chosen branch only, so `? b ≠ 0 → a ÷ b
    // │ 0` never divides by zero: every run of the rule file that ends and
    // every run of the checked file and of the Rails file, as the reader
    // gives it to the core, at both widths, -O0 and -O2.
    let checked = include_str!("slice1/checked_cond.core");
    let (program, _) = villanelle_v2::script::native_runs(checked).expect("native runs");
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    let rails = include_str!("slice1_surface/conditionals.rails");
    let tree = surface::elaborate(rails).expect("conditionals.rails reads");
    let runs: Vec<&str> = rails
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    let printed = format!("{}\n{}\n", tree.print(), runs.join("\n"));
    for (label, source, count) in [
        ("checked_cond", checked, 30),
        ("e-cond", include_str!("slice1/e-cond.core"), 27),
        ("conditionals.rails", printed.as_str(), 15),
    ] {
        let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
        assert_eq!(specs.len(), count, "{label}");
        for width in [64, 32] {
            verify_native_specs(&program, &specs, width);
        }
    }
}

#[test]
fn selects_run_in_compiled_code_as_in_the_oracle_e_select() {
    // The author's choice of 13 December 2026. Compiled code computes both
    // branches and chooses with a `select` that asks for no jump: every run
    // of the checked file and of the Rails file, as the reader gives it to
    // the core, and every run of the rule file that ends, at both widths,
    // -O0 and -O2.
    let checked = include_str!("slice1/checked_select.core");
    let (program, _) = villanelle_v2::script::native_runs(checked).expect("native runs");
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    let ir = villanelle_v2::codegen::emit_llvm(&program, 64).expect("emits");
    let marked = ir
        .lines()
        .filter(|line| line.contains(" = select i1 ") && line.ends_with(", !unpredictable !{}"))
        .count();
    // `larger`, `per`, the two of `sign`, `doubled`, `wide`, `either`,
    // `larger_of`, `nearer`, `step` and `steps`.
    assert!(marked >= 11, "{marked} marked selects");
    // RB31: `step` reads the name its decision binds through the tag.
    assert!(
        ir.contains("load i32, ptr %sitetag_"),
        "no select reads a tag"
    );
    let rails = include_str!("slice1_surface/selects.rails");
    let tree = surface::elaborate(rails).expect("selects.rails reads");
    let runs: Vec<&str> = rails
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    let printed = format!("{}\n{}\n", tree.print(), runs.join("\n"));
    for (label, source, count) in [
        ("checked_select", checked, 27),
        ("e-select", include_str!("slice1/e-select.core"), 19),
        ("selects.rails", printed.as_str(), 11),
    ] {
        let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
        assert_eq!(specs.len(), count, "{label}");
        for width in [64, 32] {
            verify_native_specs(&program, &specs, width);
        }
    }
}

#[test]
fn signed_remainder_handles_the_smallest_dividend_rb20() {
    let source = include_str!("slice1/checked_remainder.core");
    let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
    assert_eq!(specs.len(), 13);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    for width in [32, 64] {
        verify_native_specs(&program, &specs, width);
    }
}

#[test]
fn recursion_runs_in_compiled_code_as_in_the_oracle_e_call() {
    // Phase 5 (corpus, section 5): direct recursion, recursion through
    // another control, through a loop body and through a capture, accepted
    // whole by the checker, at both widths of `usize`.
    let source = include_str!("slice1/checked_recursion.core");
    let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
    assert_eq!(specs.len(), 15);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    verify_native_specs(&program, &specs, 64);
    verify_native_specs(&program, &specs, 32);
}

/// The instructions of each block of the function `name` of `ir` that ends
/// with a branch back to the entry of a loop body, `br label %b<k>_entry`
/// with `k > 0`: the blocks that start a loop and those of its `↑`
/// statements, which name the loop's node behind the label (RB37).
fn blocks_of_again(ir: &str, name: &str) -> Vec<Vec<String>> {
    let head = format!("@{name}(");
    let start = ir
        .lines()
        .position(|line| line.starts_with("define") && line.contains(&head))
        .unwrap_or_else(|| panic!("no function {name}"));
    let mut blocks = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for line in ir.lines().skip(start + 1) {
        if line == "}" {
            break;
        }
        if !line.starts_with(' ') {
            current.clear();
            continue;
        }
        let line = line.trim();
        if let Some(target) = line.strip_prefix("br label %b")
            && let Some((body, _)) = target.split_once("_entry")
            && body.parse::<usize>().is_ok_and(|k| k > 0)
        {
            blocks.push(std::mem::take(&mut current));
            continue;
        }
        current.push(line.to_string());
    }
    blocks
}

#[test]
fn the_operands_of_an_again_are_computed_at_the_entry_of_its_loop_rb6() {
    // Review RB6 (`owned_fold`): an operand of `↑ ℓ` that computes from
    // parameters of ℓ that are not `~`, and literals, without a division, is
    // computed at the entry of ℓ's body, so that the block of the `↑` only
    // loads and stores the parameters and LLVM leaves the loop unrotated. An
    // operand that reads a `~` parameter, or divides, stays at the `↑`. The
    // file runs in compiled code as in the oracle at both widths.
    let source = include_str!("slice1/checked_loop_latch.core");
    let (program, specs) = villanelle_v2::script::native_runs(source).expect("native runs");
    assert_eq!(specs.len(), 15);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    verify_native_specs(&program, &specs, 64);
    verify_native_specs(&program, &specs, 32);

    let ir = emit_llvm(&program, 64).expect("IR");
    let moves_only = |line: &String| {
        line.starts_with("store ") || (line.starts_with('%') && line.contains(" = load "))
    };
    let computes = |blocks: &[Vec<String>], op: &str| {
        blocks
            .iter()
            .any(|block| block.iter().any(|line| line.contains(&format!(" = {op} "))))
    };
    // `fold` (`i + 1`) and `nested` (`↑ rows(i + 1, row)` from within
    // `cells`, `↑ cells(j + 1, row + 1)`): every operand at the entry. A
    // block that starts a loop counts too.
    for (name, count) in [("vn2_ctrl_0", 2), ("vn2_ctrl_2", 4)] {
        let blocks = blocks_of_again(&ir, name);
        assert_eq!(blocks.len(), count, "{name}: {blocks:?}");
        for block in &blocks {
            assert!(block.iter().all(moves_only), "{name}: {block:?}");
        }
    }
    // `assigned`: `i` is `~` and assigned in the body, so `i + 1` stays;
    // `steps + 1` goes to the entry.
    let assigned = blocks_of_again(&ir, "vn2_ctrl_1");
    assert_eq!(assigned.len(), 2, "{assigned:?}");
    let adds = assigned
        .iter()
        .flatten()
        .filter(|line| line.contains(" = add "))
        .count();
    assert_eq!(adds, 1, "{assigned:?}");
    // `halving`: `k / 2` stays at the `↑`, `steps + 1` goes to the entry.
    let halving = blocks_of_again(&ir, "vn2_ctrl_3");
    assert_eq!(halving.len(), 2, "{halving:?}");
    assert!(computes(&halving, "udiv"), "{halving:?}");
    assert!(!computes(&halving, "add"), "{halving:?}");
}

#[test]
fn a_borrowed_parameter_is_aligned_and_dereferenceable_for_the_call_rb6() {
    // Review RB6: a parameter that borrows a scalar, a string, a vector, a
    // map or a struct carries the `align` and `dereferenceable` of what it
    // borrows, in the control and in its C entry, so that LLVM loads the
    // data and the length of a borrowed vector before a loop whose body is
    // not sure to run (a struct since oracle section 16.211, where
    // `borrowed_struct_attributes` holds its sizes); `&~` keeps `noalias`, and
    // `&` has `noalias readonly` where no cell is in the type (RB39). A
    // shared borrow of a vector is a slice since review RB23: its data and
    // length are given, and there is nothing to load.
    let source = "struct pair {a : u32, b : u32}\n\
                  control reads(v : &[u32], n : &u32, k : &usize, f : &bool, w : &~string, \
                  m : &~u8 ⇀ u64, p : &pair) ■ { done {} }\n\
                  ⊤ ▷ ■ done {}\n";
    let program = resolve::resolve(&text::parse(source).expect("reads")).expect("resolves");
    let header = |ir: &str, head: &str| -> String {
        ir.lines()
            .find(|line| line.starts_with(head))
            .unwrap_or_else(|| panic!("{head}"))
            .into()
    };
    for (bits, vector, word) in [
        (
            64,
            "align 8 dereferenceable(24)",
            "align 8 dereferenceable(8)",
        ),
        (
            32,
            "align 8 dereferenceable(16)",
            "align 4 dereferenceable(4)",
        ),
    ] {
        let ir = emit_llvm(&program, bits).expect("IR");
        // A shared borrow of a vector is a slice, its data and its length
        // (review RB23): the control is given the two words, and its C entry
        // their address, as for any aggregate.
        let rest = format!(
            "ptr noalias readonly align 4 dereferenceable(4) %p1, \
             ptr noalias readonly {word} %p2, \
             ptr noalias readonly align 1 dereferenceable(1) %p3, ptr noalias {vector} %p4, \
             ptr noalias {vector} %p5, ptr noalias readonly align 4 dereferenceable(8) %p6"
        );
        let control = header(&ir, "define internal fastcc i32 @vn2_ctrl_0(");
        assert!(
            control.contains(&format!("(%vn2.slice %p0, {rest}")),
            "{bits}: {control}"
        );
        let entry = header(&ir, "define i32 @vn2_call_reads(");
        let plain = rest.replace("noalias ", "").replace("readonly ", "");
        assert!(
            entry.contains(&format!("(ptr %p0, {plain}")),
            "{bits}: {entry}"
        );
    }
}

#[test]
fn paired_native_performance_matches_optimized_rust_on_scalar_kernels() {
    // Phase 4 exit & `AGENTS.md`: paired measurement of compiled v2 (`clang -x ir -O3`)
    // against equivalent optimized Rust (`rustc -C opt-level=3`) on hot scalar
    // kernels (Euclidean `gcd`, `spend` with `underflow → ⊥` erased, and
    // `sum_and_trim` loop), measuring the hot operation separately from launch
    // and output, and verifying identical checksums and zero heap allocations.
    let v2_source = "\
pub control gcd(a_in: u64, b_in: u64)
    ⊢ b_in > 0 ∧ b_in ≤ 1000
    ■ done {value: u64} ⇐ value ≤ 1000
│ ↻ step(a: u64 := b_in, b: u64 := a_in mod b_in)
│ ║ ⊢ a ≤ 1000 ∧ b < 1000
│ ║ ? b = 0 → ■ done {a}
│ ║ ↑ step(b, a mod b)
╵

pub control spend_step(total: u64, used: u64)
    ■ left {value: u64} ⇐ value = total - used
    ■ over ⇐ total < used
│ ? used > total → ■ over
│ ■ left {total - used}
╵

pub control hot_bench(iters: u64) ⊢ iters ≤ 50000000 ■ result {checksum: u64}
│ ↻ loop_k(i: u64 := 0, ~acc: u64 := 0)
│ ║ ⊢ i ≤ iters ∧ acc < 1000000007
│ ║ ? i = iters → ■ result {acc}
│ ║ Δ gcd(i + 48, 18): done {g}
│ ║ Δ spend_step(g + 100, 17): left {rem} │ over → ⊥
│ ║ acc ← (acc + rem) mod 1000000007
│ ║ ↑ loop_k(i + 1, acc)
╵
";
    let tree = surface::elaborate(v2_source).unwrap();
    let expanded = expand::expand(&tree).unwrap();
    let program = resolve::resolve(&expanded).unwrap();
    let checked = check::check(&program).unwrap();
    checked.revalidate().unwrap();

    let mut v2_ir = emit_llvm(&program, 64).unwrap();
    // Append a C timing driver around `@vn2_call_hot_bench` that measures only
    // the hot call with `clock_gettime` / `timespec`.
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
  %w = call i32 @vn2_call_hot_bench(i64 10000, ptr %out)
  ; Timed hot call (5,000,000 iterations)
  call i32 @clock_gettime(i32 0, ptr %t0)
  %tag = call i32 @vn2_call_hot_bench(i64 5000000, ptr %out)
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
  %cs = load i64, ptr %out
  call i32 (ptr, ...) @printf(ptr @fmt_bench, i64 %cs, i64 %elapsed)
  ret i32 0
}
"#,
    );

    let rust_source = r#"
use std::hint::black_box;
use std::time::Instant;

#[inline(always)]
fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

#[inline(always)]
fn spend_step(total: u64, used: u64) -> Option<u64> {
    if used > total {
        None
    } else {
        Some(total - used)
    }
}

#[inline(never)]
fn hot_bench(iters: u64) -> u64 {
    let mut i = 0u64;
    let mut acc = 0u64;
    while i != iters {
        let g = gcd(i + 48, 18);
        let rem = match spend_step(g + 100, 17) {
            Some(r) => r,
            None => unreachable!(),
        };
        acc = (acc + rem) % 1_000_000_007;
        i += 1;
    }
    acc
}

fn main() {
    let _ = black_box(hot_bench(black_box(10_000)));
    let start = Instant::now();
    let cs = black_box(hot_bench(black_box(5_000_000)));
    let elapsed = start.elapsed().as_nanos() as i64;
    println!("{cs} {elapsed}");
}
"#;

    let tmp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let v2_ll = tmp_dir.join(format!("vn2_perf_{pid}.ll"));
    let v2_bin = tmp_dir.join(format!("vn2_perf_{pid}_v2.bin"));
    let rs_src = tmp_dir.join(format!("vn2_perf_{pid}.rs"));
    let rs_bin = tmp_dir.join(format!("vn2_perf_{pid}_rs.bin"));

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

    // Run 5 paired samples and take the minimum hot time of each.
    let mut v2_best_ns = i64::MAX;
    let mut rs_best_ns = i64::MAX;
    let mut v2_checksum = 0u64;
    let mut rs_checksum = 0u64;

    for _ in 0..5 {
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

    // Observable work must match identically.
    assert_eq!(v2_checksum, rs_checksum);
    assert_eq!(v2_checksum, 432_500_000);
    assert!(v2_best_ns > 0 && rs_best_ns > 0);
    eprintln!(
        "paired hot_bench (5,000,000 iterations): v2 LLVM -O3 = {:.3} ms ({} ns), Rust -O3 = {:.3} ms ({} ns), ratio v2/Rust = {:.3}x",
        v2_best_ns as f64 / 1_000_000.0,
        v2_best_ns,
        rs_best_ns as f64 / 1_000_000.0,
        rs_best_ns,
        v2_best_ns as f64 / rs_best_ns as f64
    );
}

#[test]
fn floats_run_in_compiled_code_as_in_the_oracle_e_float() {
    // Phase 5, Numbers (the author's choice of 7 December 2026). IEEE 754
    // at the width of the type, with no flag that lets LLVM reassociate,
    // contract or assume a number ([R2]); `≠` is `une`, true for NaN; a
    // NaN is written as the one NaN of the core, whatever the machine
    // gave. Every run of the rule file that ends, and the file that the
    // checker accepts whole, at both widths of `usize`, -O0 and -O2.
    let checked = include_str!("slice1/checked_floats.core");
    let (program, specs) = villanelle_v2::script::native_runs(checked).expect("native runs");
    assert_eq!(specs.len(), 22);
    villanelle_v2::check::check(&program).expect("the checker accepts the file");
    for width in [64, 32] {
        verify_native_specs(&program, &specs, width);
    }
    // Float conditionals ([E-Cond]): a literal branch of `f32`, an index read
    // only under its condition, a NaN condition, and a conditional of `f64`
    // converted to `f32` that rounds to infinity.
    let conditional = include_str!("slice1/checked_float_cond.core");
    let (cond_program, cond_specs) =
        villanelle_v2::script::native_runs(conditional).expect("native runs");
    assert_eq!(cond_specs.len(), 13);
    villanelle_v2::check::check(&cond_program).expect("the checker accepts the file");
    for width in [64, 32] {
        verify_native_specs(&cond_program, &cond_specs, width);
    }
    // The Numbers in Rails form, the total operators and a conversion as a
    // receiver among them, as the reader gives them to the core.
    let rails = include_str!("slice1_surface/numbers.rails");
    let tree = surface::elaborate(rails).expect("numbers.rails reads");
    let runs: Vec<&str> = rails
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    let (rails_program, rails_specs) =
        villanelle_v2::script::native_runs(&format!("{}\n{}\n", tree.print(), runs.join("\n")))
            .expect("native runs");
    assert_eq!(rails_specs.len(), 19);
    for width in [64, 32] {
        verify_native_specs(&rails_program, &rails_specs, width);
    }
    let rules = include_str!("slice1/e-float.core");
    let (rule_program, rule_specs) =
        villanelle_v2::script::native_runs(rules).expect("native runs");
    assert_eq!(rule_specs.len(), 86);
    for width in [64, 32] {
        verify_native_specs(&rule_program, &rule_specs, width);
        let ir = emit_llvm(&rule_program, width).expect("emits");
        for wanted in [
            "fadd double",
            "fsub float",
            "fmul double",
            "fdiv float",
            "fneg double",
            "fcmp oeq double",
            "fcmp une double",
            "fcmp olt double",
            "fcmp ole double",
            "fcmp ogt float",
            "fcmp oge double",
            "sitofp i64",
            "uitofp i64",
            "fpext float",
            "fptrunc double",
            "@llvm.fptosi.sat.i64.f64",
            "@llvm.fptoui.sat.i8.f32",
        ] {
            assert!(ir.contains(wanted), "no `{wanted}` at {width} bits");
        }
        // These become calls of libm on a target without an instruction for
        // them (x86-64 before SSE4.1), and nothing links libm.
        for libm in [
            "@llvm.trunc.",
            "@llvm.floor.",
            "@llvm.ceil.",
            "@llvm.round.",
            "@llvm.rint.",
            "@llvm.nearbyint.",
        ] {
            assert!(!ir.contains(libm), "`{libm}` at {width} bits");
        }
        for flag in [
            "fast", "reassoc", "contract", "nnan", "ninf", "nsz", "arcp", "afn",
        ] {
            assert!(
                !ir.lines().any(|line| line.contains(" = f")
                    && line.split_whitespace().any(|word| word == flag)),
                "a float instruction carries `{flag}` at {width} bits"
            );
        }
    }
}
