//! Promises in compiled code (oracle section 16.230; [E-Promise],
//! [E-Give], [E-Abandon], [E-Take] and [E-Rest] of the core, [R1], [R7]).
//! A promise and a future are each the address of their link. The runs of
//! `promises/e_promise.core` and `promises/promises.rails` that end, those
//! that end `deadlocked` among them, are compared here with the oracle and
//! the erased semantics; the checker's verdicts on those files are in
//! `promise_rules.rs`. Two files hold what those two do not reach in
//! compiled code, and the checker accepts both whole: `promises/alone.core`,
//! a program with no task set, whose one task waits with no scheduler; and
//! `promises/callees.core`, in which a task waits for a link inside a
//! callee, one activation deep and two.

use villanelle_v2::codegen::NativeRunSpec;
use villanelle_v2::codegen::{self, run_native_batch, run_native_counted, run_native_ir};
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Scheduled, Script};
use villanelle_v2::oracle::{Config, End, FrameRefusal};
use villanelle_v2::typed::Program;
use villanelle_v2::{check, erased, script, surface};

const CLAUSES: &str = include_str!("promises/e_promise.core");
const RAILS: &str = include_str!("promises/promises.rails");
const ALONE: &str = include_str!("promises/alone.core");
const CALLEES: &str = include_str!("promises/callees.core");

/// Runs `specs` in the oracle, the erased semantics and compiled code,
/// unoptimized and optimized, at the width `usize_bits`, with the host's
/// answers and choices of each run, and asks that the three agree on the
/// end and on the events. A run of compiled code that does not free what
/// it allocated ends `undefined` ([R4]), and so agrees with no run that
/// ends: a link that is left shows there.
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
                differences.push(format!("{at}: another trace"));
            }
        }
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}

/// The runs of the clause file that end, at both widths.
#[test]
fn the_runs_of_the_clause_file_that_end_agree_in_compiled_code() {
    let (program, specs) = script::native_runs(CLAUSES).unwrap_or_else(|error| panic!("{error}"));
    for usize_bits in [32, 64] {
        agree("e_promise.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 62);
}

/// The runs of the Rails file.
#[test]
fn the_runs_of_the_rails_file_agree_in_compiled_code() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/promises/promises.rails")
        .to_string_lossy()
        .into_owned();
    let elaborated = surface::elaborate_file(&path).unwrap_or_else(|error| panic!("{error}"));
    let (program, specs) =
        script::native_surface_runs(&elaborated, RAILS).unwrap_or_else(|error| panic!("{error}"));
    for usize_bits in [32, 64] {
        agree("promises.rails", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 18);
}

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

/// A program with no task set (`promises/alone.core`, which the checker
/// accepts whole): its code has no scheduler, and its one task waits by
/// asking the host once whether its root is to cancel, and rests where it
/// is not ([E-Rest]). Every run agrees with the oracle and the erased
/// semantics, at both widths, unoptimized and optimized; five of them end
/// `deadlocked` and one faults. What is promised owns storage, and a run
/// that leaves it live or frees it twice does not agree ([R4]).
#[test]
fn a_task_alone_takes_and_rests_with_no_scheduler_in_compiled_code() {
    let (program, specs) = script::native_runs(ALONE).unwrap_or_else(|error| panic!("{error}"));
    assert!(check::check(&program).is_ok(), "alone.core is checked");
    for usize_bits in [32, 64] {
        let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(!ir.contains("%vn2.scheduler"), "{usize_bits}");
        assert!(callers(&ir, "@vn2_choose_taker").is_empty());
        assert!(callers(&ir, "@vn2_wait_link").is_empty());
        // The awaits of `take` in the ten controls that have one, in a
        // callee among them.
        assert_eq!(callers(&ir, "@vn2_take_alone").len(), 10, "{usize_bits}");
        agree("alone.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 26);
    assert_eq!(ALONE.matches(" => deadlocked\n").count(), 5);
    assert_eq!(ALONE.matches(" => faulted ").count(), 1);
    // The program's own code ends a run at rest as it ends an exhausted
    // one: nothing is left to run, and the host has nothing to answer.
    let own = codegen::emit_llvm(&program, 64).unwrap_or_else(|error| panic!("{error}"));
    assert!(own.contains(
        "define internal void @vn2_deadlock() cold noreturn nounwind {\n  call void @llvm.trap()"
    ));
}

/// A task that waits for a link inside a callee (`promises/callees.core`,
/// which the checker accepts whole): a member of a set, one activation
/// deep and two, and the root. The member is woken there by what is given,
/// by an abandoned promise, by the cancellation of its set, after it began
/// to wait or before its first turn, and by the host's request to cancel
/// the root, up to the last turn at which the request finds it waiting;
/// it is stopped there when its owner faults, and its future leaves the
/// link, or stays where the task had it by a borrow, and then the link
/// forgets the task; a member that holds the promise in a callee is
/// stopped, which wakes the one that waits; and a task that owns a set
/// takes the fault of a member of it where it waits. Every run agrees
/// with the oracle and the erased semantics, at both widths, unoptimized
/// and optimized.
#[test]
fn a_task_that_waits_in_a_callee_is_woken_and_stopped_in_compiled_code() {
    let (program, specs) = script::native_runs(CALLEES).unwrap_or_else(|error| panic!("{error}"));
    assert!(check::check(&program).is_ok(), "callees.core is checked");
    for usize_bits in [32, 64] {
        let ir = codegen::emit_native_harness_llvm(&program, &specs, usize_bits)
            .unwrap_or_else(|error| panic!("{error}"));
        // A control that awaits `take` is compiled as a member where it is
        // spawned, as an activation of a member where a member awaits it,
        // and as a call of the root; a boundary as a nested activation and
        // as a call. The first kinds give up the member's turn; a root, in
        // its own body, in a callee or in a boundary, chooses the next turn
        // itself. Each kind is in the file.
        let kinds = |found: Vec<&str>, prefixes: &[&str]| {
            for name in &found {
                assert!(
                    prefixes.iter().any(|prefix| name.starts_with(prefix)),
                    "{name} in {found:?}"
                );
            }
            for prefix in prefixes {
                assert!(
                    found.iter().any(|name| name.starts_with(prefix)),
                    "no {prefix} in {found:?}"
                );
            }
        };
        kinds(
            callers(&ir, "@vn2_wait_link"),
            &["@vn2_member_", "@vn2_nested_boundary_", "@vn2_nested_"],
        );
        kinds(
            callers(&ir, "@vn2_choose_taker"),
            &["@vn2_ctrl_", "@vn2_boundary_"],
        );
        assert!(callers(&ir, "@vn2_take_alone").is_empty());
        agree("callees.core", &program, &specs, usize_bits);
    }
    assert_eq!(specs.len(), 80);
    assert_eq!(CALLEES.matches(" => deadlocked\n").count(), 12);
    assert_eq!(CALLEES.matches(" cancel_at ").count(), 35);
}

/// The link is storage that the host can refuse ([E-Promise], [E-Exhaust]):
/// the oracle's refusal of the frame `promise` after `after` links ends
/// the compiled run as it ends the oracle's, `exhausted` before a link is
/// made and whole where the run asks for no more than it is given.
#[test]
fn a_link_that_the_host_refuses_ends_the_compiled_run_exhausted_e_exhaust() {
    let (program, _) = script::native_runs(CLAUSES).unwrap_or_else(|error| panic!("{error}"));
    for (entry, after, wanted) in [
        ("kept", 0, "exhausted"),
        ("overwritten", 1, "exhausted"),
        ("overwritten", 2, "done first_gone {7}"),
        ("across", 0, "exhausted"),
        ("across", 1, "done got {7}"),
    ] {
        let config = Config {
            frame_refusal: Some(FrameRefusal {
                callee: "promise".to_string(),
                after,
            }),
            ..Config::default()
        };
        let outcome = compare(&program, entry, Vec::new(), &mut Script::default(), &config);
        assert_eq!(outcome.verdict, Verdict::Same, "{entry} after {after}");
        assert_eq!(
            outcome.oracle.end.to_string(),
            wanted,
            "{entry} after {after}"
        );
        assert_eq!(
            matches!(outcome.oracle.end, End::Exhausted),
            wanted == "exhausted"
        );
        let spec = NativeRunSpec {
            leaves: None,
            entry: entry.to_string(),
            arguments: Vec::new(),
            arithmetic: false,
            answers: outcome.answers,
            turns: outcome.turns,
            waiting: outcome.waiting,
            cancel_at_turn: outcome.cancel_at_turn,
            capacity: None,
            refusal: None,
        };
        // The run with the refusal, and the same run again in the same
        // process: the count of the links begins again with each run.
        let specs = [spec.clone(), spec];
        for usize_bits in [32, 64] {
            let ir = codegen::emit_native_harness_with_frame_refusal(
                &program,
                &specs,
                usize_bits,
                config.frame_refusal.as_ref(),
            )
            .unwrap_or_else(|error| panic!("{error}"));
            for level in [0, 2] {
                let native = run_native_ir(&program, &specs, &ir, level)
                    .unwrap_or_else(|error| panic!("{entry} after {after}:\n{error}"));
                let ends: Vec<String> =
                    native.runs.iter().map(|(end, _)| end.to_string()).collect();
                assert_eq!(
                    ends,
                    [wanted, wanted],
                    "{entry} after {after} (usize {usize_bits}, -O{level})"
                );
            }
        }
    }
}

/// Every request for storage that a run with a link makes can be refused
/// ([E-Exhaust] at the host's choice): the link itself, the frame of a
/// member that waits for it, what is given. A refused request ends the
/// run `exhausted` with the beginning of its trace; the same run follows
/// each refused one in the same process and ends as it does alone, so no
/// refusal, no link and no task that waited outlives its run. The runs
/// are those of `chosen`, which names them by their entries, and each is
/// tried with its first `tries` requests refused, which is more than any
/// of them makes; gives how many refusals ended a run.
fn refused_at_each_request(
    label: &str,
    source: &str,
    chosen: &[&str],
    tries: u64,
    bits: u32,
    level: u8,
) -> u64 {
    let (program, specs) = script::native_runs(source).unwrap_or_else(|error| panic!("{error}"));
    let specs: Vec<NativeRunSpec> = specs
        .into_iter()
        .filter(|spec| chosen.contains(&spec.entry.as_str()))
        .collect();
    let given = run_native_counted(&program, &specs, bits, level)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(given.runs.len(), specs.len(), "{label}");
    let refusing: Vec<NativeRunSpec> = specs
        .iter()
        .flat_map(|spec| {
            (0..tries).flat_map(|refusal| {
                [
                    NativeRunSpec {
                        refusal: Some(refusal),
                        ..spec.clone()
                    },
                    spec.clone(),
                ]
            })
        })
        .collect();
    let refused = run_native_counted(&program, &refusing, bits, level)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(refused.runs.len(), refusing.len(), "{label}");
    let mut ended = 0;
    let text =
        |run: &(erased::End, Vec<villanelle_v2::oracle::Event>)| (run.0.to_string(), run.1.clone());
    for (index, whole) in given.runs.iter().map(text).enumerate() {
        let entry = &specs[index].entry;
        let of_run = &refused.runs[2 * index * tries as usize..2 * (index + 1) * tries as usize];
        let mut asks = None;
        for (request, pair) in of_run.chunks(2).enumerate() {
            let (run, after) = (text(&pair[0]), text(&pair[1]));
            assert_eq!(
                after, whole,
                "{label} `{entry}` after request {request} was refused"
            );
            if run == whole {
                asks.get_or_insert(request);
            } else {
                assert_eq!(
                    asks, None,
                    "{label} `{entry}`: request {request} past its last"
                );
                assert_eq!(run.0, "exhausted", "{label} `{entry}`, request {request}");
                assert!(
                    whole.1.starts_with(&run.1),
                    "{label} `{entry}`, request {request}"
                );
                ended += 1;
            }
        }
        // A run of these makes a link, and so asks at least once.
        assert!(
            asks.is_some_and(|asks| asks > 0),
            "{label} `{entry}`: {asks:?}"
        );
    }
    ended
}

#[test]
fn each_request_for_storage_of_a_run_with_a_link_can_be_refused() {
    let alone = [
        "kept",
        "taken_twice",
        "lends_its_future",
        "left_at_the_link",
        "gone_with_its_scope",
        "gives_a_vector",
        "given_a_future",
        "full_in_full",
        "relayed",
        "abandoned_by_a_fault",
        "faults_with_both",
        "starts_a_run",
    ];
    let callees = [
        "cancelled_first",
        "stopped_while_waiting",
        "abandoned_by_a_stop",
        "forgotten_by_its_link",
        "owner_in_a_member",
        "handed_over",
    ];
    let clauses = [
        "across",
        "each_waits_for_the_other",
        "owner_waits",
        "relayed",
        "from_a_vector",
    ];
    let mut ended = Vec::new();
    for (bits, level) in [(64, 0), (32, 2)] {
        ended.push([
            refused_at_each_request("alone.core", ALONE, &alone, 8, bits, level),
            refused_at_each_request("callees.core", CALLEES, &callees, 12, bits, level),
            refused_at_each_request("e_promise.core", CLAUSES, &clauses, 8, bits, level),
        ]);
    }
    // The requests are those of the program, the same at either width.
    // In `alone.core` a run asks for each of its links, each text of
    // `trim`, each copy of the text it is given, its vector and its boxes:
    // 2 and 2; 2, 1, 1 and 1 in the four runs of `lends_its_future`; 2; 2;
    // 6 and 6; 3; 3; 3; 1; 3; 2 and 1. In `callees.core` a run asks also
    // for the frame of each activation of a callee that awaits (2 to 7
    // requests in a run, 117 in the 25 runs), and in the clause file for
    // its links and a vector (18 in 11 runs): a member's own frame is its
    // set's. The counts were 39 and 95 while the harness gave a text in
    // constant storage, whose copy asks for nothing (review, RB7): 26
    // copies, one in each run of `gives_a_vector` and `abandoned_by_a_stop`
    // and in its two late runs one more, and two in each of the nine runs
    // of `handed_over`. Until 23 December 2026 the scheduler asked for a list
    // of the operations at every choice of the host among more than one, and
    // the count was 119: in each late run of `abandoned_by_a_stop` the root
    // waits for `pause` while a member waits for `pulse`.
    assert_eq!(ended[0], ended[1]);
    assert_eq!(ended[0], [41, 117, 18]);
}

/// The code of a program, as `vn2 emit-llvm` writes it and with no
/// harness, is a module that `clang` accepts, at both widths, unoptimized
/// and optimized: the four files of this suite, of which `alone.core` has
/// no task set and so none of the declarations of one. Its C header, which
/// leaves out what holds a link (oracle section 16.231), is accepted by
/// `clang -std=c11 -Wall -Wextra -Werror`. A run of such a module at rest
/// stops the process ([R7]); `promises_c_host.rs` runs one.
#[test]
fn the_code_and_the_header_of_a_program_with_a_promise_are_accepted_by_clang() {
    let rails = villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}"));
    let core = |source: &str| villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}"));
    let directory = std::env::temp_dir().join(format!("vn2-promise-code-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    for (label, program) in [
        ("e_promise.core", core(CLAUSES)),
        ("promises.rails", rails),
        ("alone.core", core(ALONE)),
        ("callees.core", core(CALLEES)),
    ] {
        for usize_bits in [32, 64] {
            let code = codegen::emit_llvm(&program, usize_bits)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
            assert!(code.contains("@vn2_link_abandon"), "{label}");
            assert_eq!(
                code.contains("%vn2.link = type { i32, ptr, ptr }"),
                label != "alone.core",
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

/// A program whose one await is a `take`, with no task set and no other
/// await: its task gives up its turn there, and the host is asked for the
/// turn as in the oracle's scheduler, so the program has the code that
/// asks it.
#[test]
fn a_program_whose_one_await_is_a_take_runs_in_compiled_code() {
    let source = "async control kept() ■ { got {v : u32} │ none {} │ stopped {} }
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}
    ⊤ ▷ d : Δ give(g, 7) ▸ given {} │ gone {back}
    ⊤ ▷ t : Δ await take(&~f) ▸ given {value} │ abandoned {} │ cancelled {}
    t.given ▷ ■ got {value}
    t.abandoned ▷ ■ none {}
    t.cancelled ▷ ■ stopped {}

async control rests() ■ { got {v : u32} │ none {} │ stopped {} }
    ⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}
    ⊤ ▷ t : Δ await take(&~f) ▸ given {value} │ abandoned {} │ cancelled {}
    ⊤ ▷ a : Δ abandon(g) ▸ done {}
    t.given ▷ ■ got {value}
    t.abandoned ▷ ■ none {}
    t.cancelled ▷ ■ stopped {}

//! run kept() => done got {7}
//! run kept() cancel_at 1 => done got {7}
//! run rests() => deadlocked
//! run rests() cancel_at 1 => done stopped
//! run rests() cancel_at 2 => deadlocked
";
    let (program, specs) = script::native_runs(source).unwrap_or_else(|error| panic!("{error}"));
    assert!(check::check(&program).is_ok());
    assert_eq!(specs.len(), 5);
    for usize_bits in [32, 64] {
        agree("one take", &program, &specs, usize_bits);
    }
}
