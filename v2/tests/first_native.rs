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
use villanelle_v2::host::{Arithmetic, Scheduled, Script, Seeded};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, Event, Value};
use villanelle_v2::typed::Program;
use villanelle_v2::{check, script, surface};

const CLAUSES: &str = include_str!("first/e_first.core");
const RAILS: &str = include_str!("first/first.rails");
const ROOTS: &str = include_str!("first/roots.core");
const LINKS: &str = include_str!("first/links.core");
const ALONE: &str = include_str!("first/alone.core");
const NEXT: &str = include_str!("first/next.core");
const MEMBERS: &str = include_str!("first/members.core");
const MEMBER_LINKS: &str = include_str!("first/member_links.core");
const MANY: &str = include_str!("first/many.core");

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
    compiled_agrees(label, program, specs, &expected, usize_bits);
}

/// Runs `specs` in compiled code, unoptimized and optimized, and asks that
/// each ends and leaves the events that `expected` has for it.
fn compiled_agrees(
    label: &str,
    program: &Program,
    specs: &[NativeRunSpec],
    expected: &[(String, Vec<Event>)],
    usize_bits: u32,
) {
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
    "quits",
    "members_own_cancelled",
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

/// The runs of the whole clause file, at both widths: the root with the
/// members of its sets, which take their turns while it waits, give to its
/// links and are done for its `next`, and whose faults reach it at the
/// form; and members that wait at the form among other members, the host
/// offered their operations after the root's, that are cancelled there,
/// stopped there and given a member's fault there.
#[test]
fn the_runs_of_the_clause_file_agree() {
    let (program, specs) = script::native_runs(CLAUSES).unwrap_or_else(|error| panic!("{error}"));
    for usize_bits in [32, 64] {
        let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            !callers(&ir, "@vn2_member_first").is_empty(),
            "{usize_bits}"
        );
        agree("e_first.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 42);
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
        ("e_first.core alone", source, 26),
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

/// Members at the form (`first/members.core`, checked whole): two members
/// at the form with one that waits for the host between them, whose
/// operations the host is offered in spawn order and written order, and
/// the second operation of the later one chosen; the two cancelled with the
/// root, and by their owner in its turn, before its next operation of the
/// host; a member at the form for a link that a sibling gives, and for a
/// set of its own; a member's fault that reaches an owner at the form, or
/// after the host completed an operation of it; a member stopped at the
/// form, after which the host is asked for another member's operation, or
/// where it is ready with the lease that the host gave it; members at the
/// form for operations of the host and for a link alone, stopped where
/// their owner takes a fault from the host; a member whose link is given
/// while the root waits for the host, at a single await or at a form of
/// its own; the root and a member complete at the same turn, the root's
/// operations withdrawn first; the work of a boundary that a member
/// supervises, at the form when a member's fault reaches it, after which
/// the member goes on, and is cancelled by its owner where it waits for a
/// set of its own; and a form in a defined control that a member awaits,
/// its tag kept, and its owner stopped there.
#[test]
fn the_runs_of_the_members_file_agree_in_compiled_code() {
    let (program, specs) = script::native_runs(MEMBERS).unwrap_or_else(|error| panic!("{error}"));
    check::check(&program).unwrap_or_else(|error| panic!("members.core: {error}"));
    for usize_bits in [32, 64] {
        let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            !callers(&ir, "@vn2_member_first").is_empty(),
            "{usize_bits}"
        );
        agree("members.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 27);
}

/// Many members at a time (`first/many.core`, checked whole). The scheduler
/// keeps the operations that members wait for in the order in which it
/// offers them, in the run's own storage where they are few, and the ready
/// members in spawn order. So a seeded host completes any of up to 44
/// operations, among them those of forms and of a root with three, takes
/// any ready member, and in some runs cancels the root at a turn when most
/// of the members wait; an owner cancels one of two sets whose members were
/// spawned in turn, or unwinds and stops all of them; members own sets whose
/// members fault while the owner waits for the host or is ready, or are
/// stopped while they are the last ready ones. Each run agrees with the
/// oracle's by the events, whose arguments name the member. The scripted runs
/// hold a member that waits for a link alone when the root is cancelled.
#[test]
fn members_that_wait_together_are_offered_in_spawn_order_in_compiled_code() {
    let (program, scripted) = script::native_runs(MANY).unwrap_or_else(|error| panic!("{error}"));
    check::check(&program).unwrap_or_else(|error| panic!("many.core: {error}"));
    assert_eq!(scripted.len(), 7);
    let number = |n| Value::Int(Int::from_u64(n));
    let mut runs = Vec::new();
    for members in [1, 3, 11] {
        for kind in 0..4 {
            for (cancels, fails) in [(false, false), (true, false), (false, true)] {
                let end = [Value::Bool(cancels), Value::Bool(fails)];
                for rounds in 1..=2 {
                    let mut arguments = vec![number(members), number(kind), number(rounds)];
                    arguments.extend(end.clone());
                    runs.push(("crowd", arguments));
                }
                let mut arguments = vec![number(members), number(kind)];
                arguments.extend(end);
                runs.push(("relays", arguments));
            }
            for waits in [false, true] {
                let arguments = vec![number(members), number(kind), Value::Bool(waits)];
                runs.push(("wards", arguments));
            }
        }
    }
    let mut reached = Vec::new();
    for usize_bits in [32, 64] {
        agree("many.core", &program, &scripted, usize_bits);
        let config = Config::with_usize_bits(usize_bits);
        let (mut specs, mut expected) = (Vec::new(), Vec::new());
        let (mut latest, mut cancelled, mut faulted) = (0, 0, 0);
        for (index, (entry, arguments)) in runs.iter().enumerate() {
            for cancel_at_turn in [None, Some(8 + index as u64 % 40)] {
                let seed = 2 * index as u64 + u64::from(cancel_at_turn.is_some());
                let mut host = Scheduled::new(Arithmetic(Seeded::new(&program, seed)));
                host.cancel_at_turn = cancel_at_turn;
                let outcome = compare(&program, entry, arguments.clone(), &mut host, &config);
                assert_eq!(outcome.verdict, Verdict::Same, "{entry} {arguments:?}");
                latest = latest.max(outcome.waiting.iter().copied().max().unwrap_or(0));
                cancelled += u64::from(outcome.cancel_at_turn.is_some());
                faulted += u64::from(matches!(outcome.oracle.end, End::Faulted(_)));
                specs.push(NativeRunSpec {
                    entry: entry.to_string(),
                    arguments: arguments.clone(),
                    arithmetic: false,
                    turns: outcome.turns,
                    waiting: outcome.waiting,
                    cancel_at_turn: outcome.cancel_at_turn,
                    capacity: None,
                    refusal: None,
                    answers: outcome.answers,
                    leaves: None,
                });
                let erased = outcome.erased.expect("a compared run");
                expected.push((erased.end.to_string(), erased.trace));
            }
        }
        compiled_agrees("many.core", &program, &specs, &expected, usize_bits);
        reached.push((specs.len(), latest, cancelled, faulted));
    }
    // In the oracle's runs the host chose as late as the 44th of the
    // operations, cancelled 90 roots and saw 72 owners unwind: they reach
    // what the test is for.
    assert_eq!(reached, [(264, 43, 90, 72); 2]);
}

/// A program with no operation of the host: its wait offers the host
/// nothing, and a turn at which no task is ready is at rest. With a
/// scheduler (`links.core`, `next.core`, whose forms wait for sets alone,
/// so that only the form asks the host whether the root is cancelled, and
/// `member_links.core`, where a member waits at the form for two links)
/// and with the task alone in its run (the take of `written_order` and
/// `rests` of the clause file).
#[test]
fn a_form_with_no_operation_of_the_host_asks_the_host_for_none() {
    let alone = only(&["written_order", "rests"]);
    for (label, source, scheduled, runs, rests) in [
        ("links.core", LINKS.to_string(), true, 6, true),
        ("next.core", NEXT.to_string(), true, 4, false),
        ("member_links.core", MEMBER_LINKS.to_string(), true, 8, true),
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
/// asks the host through the C interface, which the header declares. In
/// the clause file whole, `members.core` and `member_links.core`, members
/// park at the form.
#[test]
fn the_code_and_the_header_of_a_program_with_the_form_are_accepted_by_clang() {
    let core = |source: &str| villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}"));
    let rails = villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let directory = std::env::temp_dir().join(format!("vn2-first-code-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    let mut names = MEMBERS_AT_THE_FORM.to_vec();
    names.extend(OWNERS);
    for (label, program, members) in [
        ("e_first.core", core(CLAUSES), true),
        (
            "e_first.core without members at the form",
            core(&without(MEMBERS_AT_THE_FORM)),
            false,
        ),
        ("e_first.core alone", core(&without(&names)), false),
        ("first.rails", rails, false),
        ("roots.core", core(ROOTS), false),
        ("links.core", core(LINKS), false),
        ("alone.core", core(ALONE), false),
        ("next.core", core(NEXT), false),
        ("members.core", core(MEMBERS), true),
        ("member_links.core", core(MEMBER_LINKS), true),
        ("many.core", core(MANY), true),
    ] {
        for usize_bits in [32, 64] {
            let code = codegen::emit_llvm(&program, usize_bits)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            assert!(
                code.contains("define internal fastcc i64 @vn2_first_wait("),
                "{label}"
            );
            assert_eq!(
                code.contains("call fastcc void @vn2_member_first("),
                members,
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
/// after each await. A member at the form, lent the place of the entry's
/// caller, is stopped by its owner's fault where it is ready with the
/// operation that won complete: what the host wrote is written back to the
/// place, which the run leaves to the host.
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
