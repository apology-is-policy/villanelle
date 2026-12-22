//! Cells in compiled code (oracle section 16.222; [E-Cell], [E-Open] of the
//! core). A cell is the value it holds, where the cell is: a `cell⟨τ⟩` has
//! the size, the alignment and the storage of a `τ`, an opening is the
//! address of the cell, and `cell(e)` and `contents(e)` are the value of
//! `e`. The runs of `cells/e_cell.core` and `cells/cells.rails` that end
//! are compared here with the oracle and the erased semantics; the
//! checker's verdicts on those files are in `cell_rules.rs`.

use villanelle_v2::codegen::NativeRunSpec;
use villanelle_v2::codegen::{self, run_native_batch};
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, Value};
use villanelle_v2::typed::{BorrowMode, IntType, Program, Type};
use villanelle_v2::{check, script, surface};

#[path = "support/c_host.rs"]
mod c_host;

const CLAUSES: &str = include_str!("cells/e_cell.core");
const RAILS: &str = include_str!("cells/cells.rails");
const COMPILED: &str = include_str!("cells/compiled.core");

/// Runs `specs` in the oracle, the erased semantics and compiled code,
/// unoptimized and optimized, at the width `usize_bits`, with the host's
/// answers of each run, and asks that the three agree on the end and on
/// the events. A run of compiled code that does not free what it
/// allocated ends `undefined` ([R4]), and so agrees with no run that ends.
fn agree(label: &str, program: &Program, specs: &[NativeRunSpec], usize_bits: u32) {
    let mut expected = Vec::new();
    for spec in specs {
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
        assert_eq!(
            comparison.verdict,
            Verdict::Same,
            "{label} {} (usize {usize_bits}): {}",
            spec.entry,
            comparison.oracle.end
        );
        let erased = comparison.erased.expect("a compared run");
        expected.push((erased.end.to_string(), erased.trace));
    }
    for level in [0, 2] {
        let native = run_native_batch(program, specs, usize_bits, level)
            .unwrap_or_else(|error| panic!("{label} (usize {usize_bits}, -O{level}):\n{error}"));
        assert_eq!(native.len(), expected.len());
        for ((end, trace), ((native_end, native_trace), spec)) in
            expected.iter().zip(native.iter().zip(specs))
        {
            let at = format!("{label} {} (usize {usize_bits}, -O{level})", spec.entry);
            assert_eq!(&native_end.to_string(), end, "{at}");
            assert_eq!(native_trace, trace, "{at}");
        }
    }
}

/// The runs of a core text that end, at both widths; gives their number.
fn agree_on_core(label: &str, source: &str) -> usize {
    let (program, specs) = script::native_runs(source).unwrap_or_else(|error| panic!("{error}"));
    for usize_bits in [32, 64] {
        agree(label, &program, &specs, usize_bits);
    }
    specs.len()
}

/// The 31 runs of the clause file that end: the other 32 are stuck, and
/// compiled code has no behaviour to compare there.
#[test]
fn the_runs_of_the_clause_file_that_end_agree_in_compiled_code() {
    assert_eq!(agree_on_core("e_cell.core", CLAUSES), 31);
}

/// What compiled code owes a cell beyond the forms of the clause file
/// (`cells/compiled.core`): every control is checked, every run ends, and
/// each agrees with the oracle and the erased semantics.
#[test]
fn compiled_code_releases_lends_and_passes_cells() {
    let report = script::check(COMPILED);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (17, 17));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    let program = villanelle_v2::load(COMPILED).expect("resolves");
    let verdicts = check::check_each(&program).unwrap_or_else(|error| panic!("{error}"));
    for (control, error) in &verdicts {
        assert!(error.is_none(), "{control}: {error:?}");
    }
    assert_eq!(agree_on_core("compiled.core", COMPILED), 17);
}

/// The four runs of the Rails file, with its tasks that share a cell and
/// its generic controls that open one.
#[test]
fn the_runs_of_the_rails_file_agree_in_compiled_code() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cells/cells.rails")
        .to_string_lossy()
        .into_owned();
    let elaborated = surface::elaborate_file(&path).unwrap_or_else(|error| panic!("{error}"));
    let (program, specs) =
        script::native_surface_runs(&elaborated, RAILS).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(specs.len(), 4);
    for usize_bits in [32, 64] {
        agree("cells.rails", &program, &specs, usize_bits);
    }
}

fn rails_path(name: &str) -> String {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cells")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// The parameters of the definition of the control `name` in `ir`, as the
/// text between the parentheses of its `define`.
fn parameters<'a>(program: &Program, ir: &'a str, name: &str) -> &'a str {
    let id = program.control(name).expect("a control of the program");
    let head = format!("@vn2_ctrl_{id}(");
    let line = ir
        .lines()
        .find(|line| line.starts_with("define") && line.contains(&head))
        .unwrap_or_else(|| panic!("no definition of `{name}`\n{ir}"));
    let from = line.find(&head).unwrap() + head.len();
    &line[from..line.rfind(')').unwrap()]
}

/// Each control says `noalias readonly` of a parameter that it is given as
/// the address of a shared borrow exactly where no cell is in the type
/// (RB39). A cell can stand in a field, an element or a value of a map.
fn kept_without_cells(program: &Program, ir: &str) {
    let mut seen = [0, 0];
    for control in &program.controls {
        if !ir.contains(&format!(
            "@vn2_ctrl_{}(",
            program.control(&control.name).unwrap()
        )) {
            continue;
        }
        let given: Vec<_> = parameters(program, ir, &control.name).split(", ").collect();
        for (at, parameter) in control.parameters.iter().enumerate() {
            let given = given[at];
            let address = given.starts_with("ptr ") && given.contains("dereferenceable");
            if address && matches!(parameter.ty, Type::Ref(BorrowMode::Shared, _)) {
                let cell = program.cell_occurs(&parameter.ty);
                let kept = given.starts_with("ptr noalias readonly ");
                assert_eq!(kept, !cell, "{}: {given}", control.name);
                assert_eq!(given.contains("noalias"), kept, "{given}");
                seen[usize::from(cell)] += 1;
            }
        }
    }
    assert!(seen[1] > 0, "no borrow of a cell: {seen:?}");
}

/// A borrow of a cell is the address of the value the cell holds: a
/// parameter that has one says how far it may be read, as a borrow of that
/// value does, and only an exclusive borrow says that nothing else reaches
/// it. No parameter with a cell in what it borrows says that nothing writes
/// there: an opening does.
#[test]
fn a_borrow_of_a_cell_is_an_address_that_may_be_written_through() {
    let program = villanelle_v2::load(CLAUSES).expect("resolves");
    for (usize_bits, vector) in [(32, 16), (64, 24)] {
        let ir = codegen::emit_llvm(&program, usize_bits).unwrap_or_else(|error| panic!("{error}"));
        // `bump(common : &cell⟨u32⟩)` and `reset(common : &~cell⟨u32⟩)`.
        assert_eq!(
            parameters(&program, &ir, "bump"),
            "ptr align 4 dereferenceable(4) %p0"
        );
        assert_eq!(
            parameters(&program, &ir, "reset"),
            "ptr noalias align 4 dereferenceable(4) %p0"
        );
        kept_without_cells(&program, &ir);
        // A shared borrow of a cell of a vector is the address of the
        // vector, three words, and not its data and its length.
        let compiled = villanelle_v2::load(COMPILED).expect("resolves");
        let ir = codegen::emit_llvm(&compiled, usize_bits).unwrap();
        assert!(
            parameters(&compiled, &ir, "given").starts_with(&format!(
                "%vn2.string %p0, ptr align 8 dereferenceable({vector}) %p1, i1 %p2, ptr noalias readonly align 1 dereferenceable(1) %p3"
            )),
            "{}",
            parameters(&compiled, &ir, "given")
        );
        // A cell of a cell is the value of the inner one.
        assert_eq!(
            parameters(&compiled, &ir, "twice"),
            "ptr align 4 dereferenceable(4) %p0"
        );
        kept_without_cells(&compiled, &ir);
    }
}

/// A C caller lends a cell as the address of its value and reads there
/// what the openings of the callee wrote, through two addresses of one
/// cell too. The header declares what a shared borrow refers to without
/// `const` where a cell is in it, and with it where none is.
#[test]
fn a_c_caller_lends_a_cell_and_reads_what_an_opening_wrote() {
    let source = std::fs::read_to_string(rails_path("to_a_caller.rails")).expect("reads");
    assert_eq!(surface::format(&source).expect("formats"), source);
    c_host::run(
        &rails_path("to_a_caller.rails"),
        include_str!("cells/caller.c"),
        "cells",
        |program, _, header, ir| {
            for declared in [
                "int32_t vn2_call_add(uint64_t * to, uint64_t amount);",
                "int32_t vn2_call_record(struct vn2_struct_account * a, uint32_t amount, uint64_t *out_0_done_0);",
                "int32_t vn2_call_close(struct vn2_struct_account * a);",
                "int32_t vn2_call_peek(const struct vn2_struct_plain * p, uint32_t *out_0_ok_0);",
                "int32_t vn2_call_both(const uint32_t * c, const uint8_t * flag, uint32_t *out_0_ok_0, uint8_t *out_0_ok_1);",
                "typedef struct vn2_struct_account { uint64_t balance; struct vn2_vec moves; uint8_t live; uint32_t owner; } vn2_struct_account;",
                "int32_t vn2_call_kept(struct vn2_struct_vault * v, uint32_t key, uint32_t n, uint32_t *out_0_ok_0, uint64_t *out_0_ok_1);",
                "void vn2_map_u32_u32_drop(vn2_map *m);",
                "void vn2_map_u32_cell_u64_drop(vn2_map *m);",
            ] {
                assert!(header.contains(declared), "{declared}\n{header}");
            }
            // A struct is declared after the struct that it holds in a
            // cell, which stands after it in the source.
            let at = |name: &str| {
                header
                    .find(&format!("typedef struct vn2_struct_{name} {{"))
                    .unwrap_or_else(|| panic!("{name}\n{header}"))
            };
            assert!(at("plain") < at("vault"), "{header}");
            kept_without_cells(program, ir);
        },
    );
}

/// A directive writes a value of a cell as the value it holds, and a value
/// of a box likewise, a float among them, whose type the reader takes from
/// the parameter ([E-Cell], [E-Box]; review finding RO24).
#[test]
fn a_run_is_given_a_cell_and_a_box_as_the_values_they_hold_ro24() {
    let source = "struct pair {left : cell⟨f32⟩, right : box⟨f32⟩}\n\
        control through(x : cell⟨f32⟩, xs : cell⟨[f32]⟩, y : box⟨f32⟩, p : pair, m : cell⟨u8 ⇀ box⟨cell⟨f32⟩⟩⟩)\n    \
        ■ { ok {x : cell⟨f32⟩, xs : cell⟨[f32]⟩, y : box⟨f32⟩, p : pair, m : cell⟨u8 ⇀ box⟨cell⟨f32⟩⟩⟩} }\n    \
        ⊤ ▷ ■ ok {▾x, ▾xs, ▾y, ▾p, ▾m}\n\
        //! run through(1.5, [0.5, 0.25], 2.5, pair {0.125, 4.5}, {1 ↦ 8.5}) => done ok {1.5, [0.5, 0.25], 2.5, pair {0.125, 4.5}, {1 ↦ 8.5}}\n\
        //! run through(1.5, [0.5], 2.5, pair {0.125, 4.5}, {300 ↦ 8.5}) => not-an-execution\n";
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (2, 1));
    assert_eq!(agree_on_core("through", source), 1);
    // A captured outcome in a box or in a cell is that of the type of the
    // parameter, where an outcome type before it has an alternative of
    // the same name.
    let source = "control first(x : u32) ■ { same {x : u32} }\n    ⊤ ▷ ■ same {x}\n\
        control second(x : u8) ■ { same {x : u8} }\n    ⊤ ▷ ■ same {x}\n\
        control settled(o : outcome⟨first⟩) ■ { ok {x : u32} }\n    \
        ⊤ ▷ d : Δ outcome(▾o) ▸ same {x}\n    ⊤ ▷ ■ ok {x}\n\
        control carried(o : box⟨outcome⟨second⟩⟩, c : cell⟨outcome⟨second⟩⟩)\n    \
        ■ { ok {o : box⟨outcome⟨second⟩⟩, c : cell⟨outcome⟨second⟩⟩} }\n    \
        ⊤ ▷ ■ ok {▾o, ▾c}\n\
        //! run settled(outcome.same {70000}) => done ok {70000}\n\
        //! run carried(outcome.same {7}, outcome.same {8}) => done ok {outcome.same {7}, outcome.same {8}}\n";
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (2, 2));
    assert_eq!(agree_on_core("carried", source), 2);
    // The values that fit a type with no program to look a struct up in,
    // as the generator asks of the arguments it writes.
    let config = Config::default();
    let cell_of = |ty: Type| Type::Cell(Box::new(ty));
    let byte = Type::Int(IntType::U8);
    let small = Value::Int(Int::from_u64(255));
    let large = Value::Int(Int::from_u64(256));
    for ty in [
        cell_of(byte.clone()),
        Type::Box(Box::new(cell_of(byte.clone()))),
        cell_of(Type::Box(Box::new(byte.clone()))),
    ] {
        assert!(config.fits(&small, &ty), "{ty}");
        assert!(!config.fits(&large, &ty), "{ty}");
        let vector = Type::Vector(Box::new(ty.clone()));
        assert!(config.fits(&Value::Vector(vec![small.clone()]), &vector));
        assert!(!config.fits(&Value::Vector(vec![large.clone()]), &vector));
    }
}

/// The program at `source` is checked, its one run ends in the oracle, and
/// compiled code agrees with it.
fn checked_and_compiled(label: &str, source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.stuck.is_empty(),
        "{:?}\n{source}",
        report.failures
    );
    assert_eq!((report.runs, report.compared), (1, 1), "{source}");
    let program = villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    check::check(&program)
        .unwrap_or_else(|error| panic!("{error}\n{source}"))
        .revalidate()
        .unwrap_or_else(|error| panic!("the kernel rejected {error}\n{source}"));
    assert_eq!(agree_on_core(label, source), 1, "{source}");
}

/// A cell is compiled wherever it stands: in the type of a parameter, a
/// payload field, a local or a field of a struct at any depth, in an
/// expression of a statement where no name has such a type, in a function
/// and in a named boundary, by a parameter, in its body and in its
/// contingency. Until 15 December 2026 compiled code refused each of these
/// programs by the name of the declaration that used a cell (oracle
/// section 16.220): the test of that refusal, which held these programs,
/// is replaced by this one, which runs each (section 16.222).
#[test]
fn a_cell_is_compiled_wherever_it_stands() {
    let plain = "control plain(x : u32) ■ { ok {y : u32} }\n⊤ ▷ ■ ok {x}\n";
    for (name, uses, run) in [
        (
            "by_parameter",
            "control by_parameter(c : &cell⟨u32⟩) ■ { ok }\n⊤ ▷ ■ ok\n\
             control calls() ■ { ok }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ d : Δ by_parameter(&k) ▸ ok\n⊤ ▷ ■ ok\n",
            "calls() => done ok",
        ),
        // The one use is the type of a payload field of an alternative
        // that the body does not exit by.
        (
            "by_payload",
            "control by_payload() ■ { ok {d : cell⟨u32⟩} │ none }\n⊤ ▷ ■ none\n",
            "by_payload() => done none",
        ),
        (
            "by_field",
            "struct inner {c : [cell⟨u32⟩]}\nstruct holder {i : inner}\ncontrol by_field(h : &holder) ■ { ok }\n⊤ ▷ ■ ok\n\
             control calls() ■ { ok }\n⊤ ▷ h : holder := holder {inner {[cell(1)]}}\n⊤ ▷ d : Δ by_field(&h) ▸ ok\n⊤ ▷ ■ ok\n",
            "calls() => done ok",
        ),
        (
            "by_local",
            "struct holder {c : cell⟨u32⟩, n : u32}\ncontrol by_local() ■ { ok }\n⊤ ▷ h : holder := holder {cell(1), 2}\n⊤ ▷ ■ ok\n",
            "by_local() => done ok",
        ),
        (
            "by_expression",
            "control by_expression() ■ { ok {x : u32} }\n⊤ ▷ ■ ok {contents(cell(7))}\n",
            "by_expression() => done ok {7}",
        ),
        // The one use is the name of a payload, bound by a decision.
        (
            "by_payload_name",
            "control by_payload_name() ■ { ok }\n⊤ ▷ d : Δ maker() ▸ made {k}\n⊤ ▷ ■ ok\n\
             control maker() ■ { made {k : cell⟨u32⟩} }\n⊤ ▷ ■ made {cell(1)}\n",
            "by_payload_name() => done ok",
        ),
        (
            "by_invariant_free_loop",
            "control by_invariant_free_loop() ■ { ok {x : u32} }\n⊤ ▷ l : ↻ once(x : u32 := contents(cell(7))) {\n⊤ ▷ □ out {x}\n} ▸ out {y}\n⊤ ▷ ■ ok {y}\n",
            "by_invariant_free_loop() => done ok {7}",
        ),
    ] {
        checked_and_compiled(name, &format!("{plain}{uses}//! run {run}\n"));
    }
    // A function with a cell in the type of its result alone, and one with
    // a cell in the type of a parameter alone.
    let made = "function made(x : u32) : cell⟨u32⟩ := cell(x)\n";
    for (name, function, body) in [
        (
            "passed",
            "function passed(x : u32) : cell⟨u32⟩ := made(x)\n",
            "⊤ ▷ k : cell⟨u32⟩ := passed(4)\n⊤ ▷ ■ ok {contents(▾k)}\n",
        ),
        (
            "given",
            "function given(k : &cell⟨u32⟩) : u32 := 4\n",
            "⊤ ▷ k : cell⟨u32⟩ := made(1)\n⊤ ▷ ■ ok {given(k)}\n",
        ),
    ] {
        checked_and_compiled(
            name,
            &format!(
                "{function}{made}control c() ■ {{ ok {{x : u32}} }}\n{body}//! run c() => done ok {{4}}\n"
            ),
        );
    }
    // A named boundary: by a parameter, in its body and in its contingency.
    for (parameters, arguments, body, contingency) in [
        ("k : cell⟨u32⟩", "▾held", "", ""),
        ("", "", "⊤ ▷ k : cell⟨u32⟩ := cell(1)\n", ""),
        ("", "", "", "⊤ ▷ k : u32 := contents(cell(1))\n"),
    ] {
        let held = if arguments.is_empty() {
            ""
        } else {
            "⊤ ▷ held : cell⟨u32⟩ := cell(1)\n"
        };
        checked_and_compiled(
            "guarded",
            &format!(
                "boundary guarded({parameters}) {{\n{body}⊤ ▷ terminate\n}} contingency(m : string) {{\n\
                 {contingency}⊤ ▷ terminate\n}}\n\
                 control runs() ■ {{ ok }} faults\n{held}⊤ ▷ supervise guarded({arguments})\n⊤ ▷ ■ ok\n\
                 //! run runs() => done ok\n"
            ),
        );
    }
}

/// `vn2 emit-c` writes the header of a program with cells, which it
/// refused until compiled code had them: a shared borrow of a cell is a
/// pointer that is not `const`.
#[test]
fn the_header_of_a_program_with_cells_is_written() {
    let directory = std::env::temp_dir().join(format!("vn2-cells-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("cells.core"), CLAUSES).expect("written");
    let written = std::process::Command::new(env!("CARGO_BIN_EXE_vn2"))
        .args(["emit-c", "cells.core"])
        .current_dir(&directory)
        .output()
        .expect("vn2 runs");
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    let header = String::from_utf8_lossy(&written.stdout);
    for declared in [
        "int32_t vn2_call_bump(uint32_t * common);",
        "int32_t vn2_call_reset(uint32_t * common);",
        "typedef struct vn2_struct_pair { uint32_t left; uint32_t right; } vn2_struct_pair;",
    ] {
        assert!(header.contains(declared), "{declared}\n{header}");
    }
    std::fs::remove_dir_all(&directory).expect("removed");
}

/// [E-Cell], [E-MemberFault]. A surviving cell has no fault mark.
/// Its owner reads the last completed write on the next iteration.
#[test]
fn recovery_reopens_a_cell_with_the_last_value_written_by_the_member() {
    let source = include_str!("cells/recovery.core");
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (3, 3));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    let program = villanelle_v2::load(source).expect("resolves");
    check::check(&program)
        .expect("the opening after recovery is legal")
        .revalidate()
        .expect("the kernel accepts the certificates");
    assert_eq!(agree_on_core("recovery.core", source), 3);

    // Moving the second write before the middle fault changes just
    // the middle observation. Keep the three expectations unchanged.
    let fault = "    between.true ▷ fault \"between writes\"\n";
    let write = "    ⊤ ▷ opened ← 17\n";
    let early = source.replace(&format!("{fault}{write}"), &format!("{write}{fault}"));
    let changed = script::check(&early);
    assert_eq!(changed.runs, 3);
    assert_eq!(changed.failures.len(), 1, "{:?}", changed.failures);
    assert!(
        changed.failures[0].contains("read {17}"),
        "{:?}",
        changed.failures
    );
}
