//! `await first` in compiled code (oracle section 16.236; [E-First] of the
//! core) in a task that is not a member of a set: the root of a run, and
//! the defined controls and boundaries that it awaits or supervises. The
//! runs of `first/e_first.core` and `first/first.rails` that end, those
//! that end `deadlocked` among them, are compared here with the oracle and
//! the erased semantics, at both widths, unoptimized and optimized, and so
//! are those of three files of this step, which the checker accepts whole:
//! `first/roots.core` (two operations of a root offered beside a member's,
//! leases given to the operations, a form in a defined control above the
//! owner of a set whose member faults), `first/links.core` and
//! `first/next.core` (no operation of the host in the program) and
//! `first/alone.core` (the turns of a task alone after the form). A C host holds what no run shows: the order in
//! which the host starts the operations, those it does not start, and the
//! place that an operation gives into a view. A form in a member task is
//! refused by a stand-in (`first_not_compiled`), so the clause file is
//! compiled without its members that wait at the form and the controls
//! that own them.

use villanelle_v2::codegen::NativeRunSpec;
use villanelle_v2::codegen::{self, run_native_batch};
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::typed::Program;
use villanelle_v2::{check, script, surface};

const CLAUSES: &str = include_str!("first/e_first.core");
const RAILS: &str = include_str!("first/first.rails");
const ROOTS: &str = include_str!("first/roots.core");
const LINKS: &str = include_str!("first/links.core");
const ALONE: &str = include_str!("first/alone.core");
const NEXT: &str = include_str!("first/next.core");

/// A member whose defined callee has the form.
const IN_A_CALLEE: &str =
    "extern async control recv() ■ { got {n : u32} │ closed {} │ cancelled {} } uses io
extern async control timer(ms : u32) ⊢ ms > 0 ■ { fired {} │ cancelled {} } uses io

async control waits() ■ { got {} │ other {} } uses io
    ⊤ ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    r.got ▷ ■ got {}
    ⊤ ▷ ■ other {}

async control member() ■ { done {} } uses io
    ⊤ ▷ c : Δ await waits() ▸ got {} │ other {}
    ⊤ ▷ ■ done {}

async control root() ■ { done {} } uses io
    ⊤ ▷ ~pool : tasks⟨member⟩ := tasks⟨member⟩()
    ⊤ ▷ spawn member() into pool
    ⊤ ▷ x : Δ await next(pool) ▸ done {} │ empty {}
    x.done ▷ y : Δ await next(pool) ▸ done {} │ empty {}
    x.done ∧ y.done ▷ ⊥
    ⊤ ▷ ■ done {}
";

#[path = "support/c_host.rs"]
mod c_host;

/// Runs `specs` in the oracle, the erased semantics and compiled code,
/// unoptimized and optimized, at the width `usize_bits`, with the host's
/// answers and choices of each run, and asks that the three agree on the
/// end and on the events. A run of compiled code that does not free what
/// it allocated ends `undefined` ([R4]), and so agrees with no run that
/// ends.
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
        let mut differences = Vec::new();
        for (run, ((end, trace), ((native_end, native_trace), spec))) in
            expected.iter().zip(native.iter().zip(specs)).enumerate()
        {
            let at = format!(
                "{label} run {run} {} (usize {usize_bits}, -O{level})",
                spec.entry
            );
            if &native_end.to_string() != end {
                differences.push(format!("{at}: compiled `{native_end}`, expected `{end}`"));
            } else if native_trace != trace {
                differences.push(format!(
                    "{at}: another trace\n  compiled {native_trace:?}\n  expected {trace:?}"
                ));
            }
        }
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}

/// Whether a line of the clause file begins a declaration.
fn declares(line: &str) -> bool {
    [
        "async control ",
        "control ",
        "async boundary ",
        "boundary ",
        "extern ",
        "struct ",
        "//",
    ]
    .iter()
    .any(|start| line.starts_with(start))
}

/// The clause file without the declarations of `names` and their runs.
fn without(names: &[&str]) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in CLAUSES.lines() {
        let named = |name: &&str| {
            [
                format!("async control {name}("),
                format!("async boundary {name}("),
            ]
            .iter()
            .any(|start| line.starts_with(start.as_str()))
        };
        let runs = |name: &&str| line.starts_with(&format!("//! run {name}("));
        if names.iter().any(named) {
            skipping = true;
        } else if declares(line) {
            skipping = false;
        }
        if !skipping && !names.iter().any(runs) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The clause file with only the declarations of `names`, its externs and
/// the runs of `names`.
fn only(names: &[&str]) -> String {
    let declared: Vec<&str> = CLAUSES
        .lines()
        .filter_map(|line| {
            line.strip_prefix("async control ")
                .or_else(|| line.strip_prefix("async boundary "))
        })
        .map(|rest| &rest[..rest.find('(').expect("parameters")])
        .filter(|name| !names.contains(name))
        .collect();
    without(&declared)
}

/// The members of the clause file that wait at the form, and every control
/// and boundary that owns a set of them, with their runs.
const MEMBERS_AT_THE_FORM: &[&str] = &[
    "holds_first",
    "owns_a_first_waiter",
    "stopped_at_first",
    "cancels_its_member",
    "cancelled_at_entry",
    "first_through",
    "ended_while_first",
    "none_to_wait_for",
    "complete_at_entry",
    "holds_then_keeps",
    "owns_a_completed_first",
    "stopped_after_first",
];

/// The rest of what has a task set: the clause file without them has none.
const OWNERS: &[&str] = &[
    "gives_late",
    "host_first",
    "worker",
    "serves",
    "nothing_to_wait_for",
    "fails",
    "waits_first_with_a_member",
    "member_fails",
    "empty_twice",
    "cancelled_then_fails",
    "first_then_a_member_fault",
    "member_fails_after_first",
];

/// The functions of `ir` that call `callee`, by the names they are defined
/// with.
fn callers<'a>(ir: &'a str, callee: &str) -> Vec<&'a str> {
    let call = format!(" {callee}(");
    let mut within = "";
    let mut found = Vec::new();
    for line in ir.lines() {
        if let Some(rest) = line.strip_prefix("define ") {
            let at = rest.find('@').expect("a defined name");
            within = &rest[at..at + rest[at..].find('(').expect("its parameters")];
        } else if line.contains(&call) && line.contains(" call ") && !found.contains(&within) {
            found.push(within);
        }
    }
    found
}

/// The stand-in: a form in a member task is refused before code is emitted,
/// by the name of the first member with one, in `emit_llvm` and in the
/// native harness, and by the name of a defined control that a member
/// awaits. Without the members that wait at the form, the clause file is
/// compiled.
#[test]
fn a_form_in_a_member_task_is_refused_by_name() {
    let said =
        "`await first` is not compiled yet in a member task: `holds_first` has one at line 251";
    let (program, specs) = script::native_runs(CLAUSES).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(codegen::first_not_compiled(&program), Err(said.to_string()));
    assert_eq!(codegen::emit_llvm(&program, 64), Err(said.to_string()));
    assert_eq!(
        codegen::emit_native_harness_llvm(&program, &specs, 64),
        Err(said.to_string())
    );
    // Without it, the next member with a form is named.
    let source = without(&MEMBERS_AT_THE_FORM[..5]);
    let (program, _) = script::native_runs(&source).unwrap_or_else(|error| panic!("{error}"));
    let line = source
        .lines()
        .position(|line| line.starts_with("async control first_through("))
        .expect("the member")
        + 2;
    assert_eq!(
        codegen::first_not_compiled(&program),
        Err(format!(
            "`await first` is not compiled yet in a member task: `first_through` has one at line {line}"
        ))
    );
    let (program, _) = script::native_runs(&without(MEMBERS_AT_THE_FORM))
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(codegen::first_not_compiled(&program), Ok(()));
    // A form in a defined control that a member awaits.
    let program = villanelle_v2::load(IN_A_CALLEE).unwrap_or_else(|error| panic!("{error}"));
    let said = "`await first` is not compiled yet in a member task: `waits` has one at line 5";
    assert_eq!(codegen::first_not_compiled(&program), Err(said.to_string()));
    assert_eq!(codegen::emit_llvm(&program, 64), Err(said.to_string()));
}

/// The runs of the clause file whose forms are in tasks that are not
/// members, at both widths: the root with the members of its sets, which
/// take their turns while it waits, give to its links and are done for its
/// `next`, and whose faults reach it at the form.
#[test]
fn the_runs_of_the_clause_file_in_tasks_that_are_not_members_agree() {
    let source = without(MEMBERS_AT_THE_FORM);
    let (program, specs) = script::native_runs(&source).unwrap_or_else(|error| panic!("{error}"));
    for usize_bits in [32, 64] {
        let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(ir.contains("%vn2.scheduler"), "{usize_bits}");
        agree("e_first.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 33);
}

/// A program with no task set: the task is alone in its run, and its wait
/// has no scheduler. Where nothing is given and the host has no operation
/// of it, the run is at rest. `alone.core` (checked whole) holds the turns
/// after the host completed an operation of the form, at which the root
/// can still be cancelled, and at the await after it.
#[test]
fn a_task_alone_waits_at_the_form_with_no_scheduler() {
    let mut names = MEMBERS_AT_THE_FORM.to_vec();
    names.extend(OWNERS);
    let source = without(&names);
    assert!(!source.contains("tasks⟨"), "{source}");
    for (label, source, runs) in [
        ("e_first.core alone", source, 24),
        ("alone.core", ALONE.to_string(), 5),
    ] {
        let (program, specs) =
            script::native_runs(&source).unwrap_or_else(|error| panic!("{error}"));
        if label == "alone.core" {
            check::check(&program).unwrap_or_else(|error| panic!("{label}: {error}"));
        }
        for usize_bits in [32, 64] {
            let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
                .unwrap_or_else(|error| panic!("{error}"));
            assert!(!ir.contains("%vn2.scheduler"), "{label} {usize_bits}");
            assert!(!callers(&ir, "@vn2_first_wait").is_empty(), "{label}");
            agree(label, &program, &specs, usize_bits);
        }
        assert_eq!(specs.len(), runs, "{label}");
    }
}

/// The runs of the Rails file, whose forms are all in tasks that are not
/// members.
#[test]
fn the_runs_of_the_rails_file_agree_in_compiled_code() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/first/first.rails")
        .to_string_lossy()
        .into_owned();
    let elaborated = surface::elaborate_file(&path).unwrap_or_else(|error| panic!("{error}"));
    let (program, specs) =
        script::native_surface_runs(&elaborated, RAILS).unwrap_or_else(|error| panic!("{error}"));
    for usize_bits in [32, 64] {
        agree("first.rails", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 18);
}

/// Two operations of a root offered to the host before a member's, in
/// written order, by the host's choice of each; a value given while the
/// root waits; the root cancelled while the member waits for the host, at
/// the turn before the member gives and at the turn after it, where the
/// value is taken; two leases given by value, the one that loses released,
/// or both in written order, and one that a link outruns; a form in a
/// defined control above the owner of a set, stopped by the fault of a
/// member, whether the host completed one of its operations first or not,
/// and where the member's fault arrives after the host gave the operation
/// that won a lease or a fault, before the task has the turn; the owner of
/// a set unwound by a fault that the host gave an operation of its form,
/// which stops its member; a value taken once; and a form with no
/// operation of the host, at which the member's operation is offered
/// alone.
#[test]
fn the_runs_of_the_roots_file_agree_in_compiled_code() {
    let (program, specs) = script::native_runs(ROOTS).unwrap_or_else(|error| panic!("{error}"));
    check::check(&program).unwrap_or_else(|error| panic!("roots.core: {error}"));
    for usize_bits in [32, 64] {
        agree("roots.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 23);
}

/// A program with no operation of the host: its wait offers the host
/// nothing, and a turn at which no task is ready is at rest. With a
/// scheduler (`links.core`, and `next.core`, whose forms wait for sets
/// alone, so that only the form asks the host whether the root is
/// cancelled) and with the task alone in its run (the take of
/// `written_order` and `rests` of the clause file).
#[test]
fn a_form_with_no_operation_of_the_host_asks_the_host_for_none() {
    let alone = only(&["written_order", "rests"]);
    for (label, source, scheduled, runs, rests) in [
        ("links.core", LINKS.to_string(), true, 6, true),
        ("next.core", NEXT.to_string(), true, 4, false),
        ("e_first.core takes", alone, false, 3, true),
    ] {
        let (program, specs) =
            script::native_runs(&source).unwrap_or_else(|error| panic!("{error}"));
        check::check(&program).unwrap_or_else(|error| panic!("{label}: {error}"));
        for usize_bits in [32, 64] {
            let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
                .unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(ir.contains("%vn2.scheduler"), scheduled, "{label}");
            assert!(!callers(&ir, "@vn2_first_wait").is_empty(), "{label}");
            assert!(callers(&ir, "@vn2_pick_waiting").is_empty(), "{label}");
            assert!(callers(&ir, "@vn2_select_host").is_empty(), "{label}");
            agree(label, &program, &specs, usize_bits);
        }
        assert_eq!(specs.len(), runs, "{label}");
        assert_eq!(source.contains(" => deadlocked\n"), rests, "{label}");
    }
}

/// The code of a program with the form and its C header are accepted by
/// clang, unoptimized and optimized, at both widths: the module's own code
/// asks the host through the C interface, which the header declares.
#[test]
fn the_code_and_the_header_of_a_program_with_the_form_are_accepted_by_clang() {
    let core = |source: &str| villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}"));
    let rails = villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let directory = std::env::temp_dir().join(format!("vn2-first-code-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    let mut names = MEMBERS_AT_THE_FORM.to_vec();
    names.extend(OWNERS);
    for (label, program) in [
        ("e_first.core", core(&without(MEMBERS_AT_THE_FORM))),
        ("e_first.core alone", core(&without(&names))),
        ("first.rails", rails),
        ("roots.core", core(ROOTS)),
        ("links.core", core(LINKS)),
        ("alone.core", core(ALONE)),
        ("next.core", core(NEXT)),
    ] {
        for usize_bits in [32, 64] {
            let code = codegen::emit_llvm(&program, usize_bits)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            assert!(
                code.contains("define internal fastcc i64 @vn2_first_wait("),
                "{label}"
            );
            let module = directory.join("module.ll");
            std::fs::write(&module, code).expect("written");
            let header = codegen::emit_c_header(&program, usize_bits);
            std::fs::write(directory.join("module.h"), header).expect("written");
            std::fs::write(
                directory.join("uses.c"),
                "#include \"module.h\"\nint main(void) { return 0; }\n",
            )
            .expect("written");
            let built = std::process::Command::new("clang")
                .current_dir(&directory)
                .args([
                    "-std=c11", "-Wall", "-Wextra", "-Werror", "-c", "uses.c", "-o", "uses.o",
                ])
                .output()
                .expect("clang runs");
            assert!(
                built.status.success(),
                "{label} (usize {usize_bits}), the header:\n{}",
                String::from_utf8_lossy(&built.stderr)
            );
            for level in ["-O0", "-O2"] {
                let built = std::process::Command::new("clang")
                    .current_dir(&directory)
                    .args([
                        level,
                        "-Wno-override-module",
                        "-c",
                        "module.ll",
                        "-o",
                        "module.o",
                    ])
                    .output()
                    .expect("clang runs");
                assert!(
                    built.status.success(),
                    "{label} (usize {usize_bits}, {level}):\n{}",
                    String::from_utf8_lossy(&built.stderr)
                );
            }
        }
    }
    std::fs::remove_dir_all(&directory).expect("removed");
}

/// A C host (`first/views.c`) and an operation of the form that is given a
/// view it may change (`first/views.rails`): the view is written back
/// where the operation wins, and the place that the host gives into it is
/// the task's, not the host's copy, which the host writes into after; where
/// the other wins, or the root is cancelled, the host withdraws it and the
/// view is as the task had it. The host starts the two in written order,
/// and neither where the root was cancelled before the form or an operand
/// is complete as it is entered, and it is told of one turn of the task
/// after each await.
#[test]
fn a_view_given_to_an_operation_of_the_form_is_written_back_where_it_wins() {
    c_host::run(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/first/views.rails"),
        include_str!("first/views.c"),
        "first_views",
        |_, _, header, ir| {
            assert!(header.contains("void vn2_withdraw_mark_soon("), "{header}");
            assert!(ir.contains("call fastcc i64 @vn2_first_wait("));
        },
    );
}
