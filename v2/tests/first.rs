//! `await first` (the author's choices of 14 and 16 December 2026 for the
//! port of phase 8, `docs/v2/sharing-proposal.md` section 3.3; core
//! [E-First] and [W18], section 11, RF1 and RF2) in the core text, the
//! oracle and the erased semantics. The checker and compiled code do not
//! have the form yet: each refuses a program with one, by name, and the two
//! refusals are stand-ins (review, section 6) that the last tests of this
//! file hold.

use std::collections::{BTreeMap, BTreeSet};

use villanelle_v2::{check, codegen, script, text};

const CLAUSES: &str = include_str!("first/e_first.core");

/// The controls of the clause file in which a run is stuck, each with the
/// state it is stuck in. The precondition and the effects of an operation
/// of the host are asked where the form is ([E-Extern], [E-Effect]); an
/// alternative that the form does not list is stuck where it is selected
/// ([C2]); `take` reads the future through its borrow where the form is
/// and where the task has the turn again ([B1]); and after `empty` the set
/// is gone ([E-Var]).
const STUCK: &[(&str, &str)] = &[
    ("dead_at_first", "X4 B1"),
    ("empty_twice", "X2 E-Var"),
    // The member of `ended_while_first`, where it has the turn again.
    ("first_through", "X4 B1"),
    ("not_allowed", "X9 E-Effect"),
    ("partial", "X10 E-Decide"),
    ("too_soon", "X7 E-Extern"),
];

/// How often a task enters an `await first` in the runs of the clause
/// file, counted by hand, run by run: once in each run of a control with
/// one, but where the run is stuck before the form is entered (`too_soon`,
/// `not_allowed`, `dead_at_first`); in the member alone in
/// `stopped_at_first`, `cancels_its_member`, `ended_while_first`,
/// `complete_at_entry` (two runs), `cancelled_at_entry` and
/// `stopped_after_first`; in the owner's boundary in
/// `member_fails_after_first`. And the one run that comes to rest with no
/// request of the host to stop.
const RULES: &[(&str, u64)] = &[("E-First", 43), ("E-Rest", 1)];

#[test]
fn the_first_of_several_awaits_completes_e_first() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 46);
    // Every run that is not stuck ends in the erased semantics as in the
    // oracle, with the same events and in as many steps.
    assert_eq!(report.compared, 39);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(
        stuck,
        [
            "X10 E-Decide",
            "X2 E-Var",
            "X4 B1",
            "X7 E-Extern",
            "X9 E-Effect"
        ]
    );
    let expected: BTreeMap<String, BTreeSet<String>> = STUCK
        .iter()
        .map(|(control, stuck)| (control.to_string(), BTreeSet::from([stuck.to_string()])))
        .collect();
    assert_eq!(report.stuck_in, expected);
    for control in ["dead_at_first", "first_through"] {
        let said = &report.stuck_details[control];
        assert!(
            said.iter()
                .all(|detail| detail.contains("an assignment to its place ended it ([B2], [B4])"))
                && !said.is_empty(),
            "{control}: {said:?}"
        );
    }
    for (rule, count) in RULES {
        assert_eq!(
            report.rules.get(rule),
            Some(count),
            "{rule}: {:?}",
            report.rules
        );
    }
    // A withdrawn operation has no event, and releases what it was given
    // by value after the completion of the operation that won.
    assert!(CLAUSES.contains(
        "trace [pause() -> ok; acquire(1) -> ok {lease#1}; timer(5) -> fired; lease.release(lease#1) -> released]"
    ));
}

#[test]
fn the_core_text_of_await_first_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    for written in [
        "w : Δ await first {\n    r : recv() ▸ got {n} │ closed {}\n    t : timer(100) ▸ fired {}\n} ▸ cancelled {}",
        "    h : hold(▾l) ▸ ok {}\n",
        "    t : take(&~f) ▸ given {v} │ abandoned {}\n",
        "    x : next(pool) ▸ done {m} │ empty {}\n",
        "    t : take(r) ▸ given {v} │ abandoned {}\n",
        // A form that lists no `cancelled` prints none.
        "    r : recv() ▸ got {n}\n}\n",
    ] {
        assert!(first.contains(written), "{written}\n{first}");
    }
    // The program that was printed resolves, and runs as the file does.
    let again = format!(
        "{first}\n{}",
        CLAUSES
            .lines()
            .filter(|line| line.starts_with("//! run"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let report = script::check(&again);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (46, 39));
}

/// The declarations that the refused programs and their accepted
/// counterparts share: operations of the host that can and cannot be
/// cancelled, one that is not `async`, a defined `async control`, and a
/// producer whose contract lists `cancelled` of its own.
const DECLS: &str = "\
extern async control recv() ■ { got {n : u32} │ closed {} │ cancelled {} } uses io
extern async control timer(ms : u32) ■ { fired {} │ cancelled {} } uses io
extern async control pulse() ■ { ok {} } uses io
extern control poll() ■ { ready {} │ cancelled {} } uses io
async control job() ■ { done {} │ cancelled {} }
    ⊤ ▷ ■ done {}
";

/// An `async control c` whose body is `body` and then `■ out`.
fn control(body: &str) -> String {
    format!("{DECLS}async control c() ■ {{ out }} uses io\n{body}⊤ ▷ ■ out\n")
}

/// The form with the operands `operands` and the arms `arms`.
fn form(operands: &str, arms: &str) -> String {
    format!("⊤ ▷ w : Δ await first {{\n{operands}}}{arms}\n")
}

const RECV: &str = "    r : recv() ▸ got {n} │ closed {}\n";
const CANCELLED: &str = " ▸ cancelled {}";
const MADE: &str = "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {g, ~f}\n⊤ ▷ d : Δ abandon(g) ▸ done {}\n";
const POOL: &str = "⊤ ▷ ~pool : tasks⟨job⟩ := tasks⟨job⟩()\n";

/// What is refused where a program is read: its clause, its words, and
/// the program.
fn refused() -> Vec<(&'static str, &'static str, String)> {
    vec![
        // [W10]: the form occurs only where an `await` does.
        (
            "W10",
            "`await first` occurs only in the body of an `async control` or the protected work of an `async boundary`",
            format!(
                "{DECLS}control c() ■ {{ out }} uses io\n{}⊤ ▷ ■ out\n",
                form(RECV, CANCELLED)
            ),
        ),
        (
            "W10",
            "`await first` occurs only in the body of an `async control` or the protected work of an `async boundary`",
            format!(
                "{DECLS}async boundary b() {{\n⊤ ▷ terminate\n}} contingency (m : string) {{\n{}⊤ ▷ terminate\n}}\nasync control c() ■ {{ out }} uses io\n⊤ ▷ supervise b()\n⊤ ▷ ■ out\n",
                form(RECV, CANCELLED)
            ),
        ),
        // [W18]: at least one operand, each of the three kinds.
        (
            "W18",
            "`await first` has at least one operand",
            control(&form("", CANCELLED)),
        ),
        (
            "W18",
            "`job`: a defined control is no operand of `await first`",
            control(&form("    j : job() ▸ done {}\n", CANCELLED)),
        ),
        (
            "W18",
            "`poll`: an `extern control` that is not `async` is no operand of `await first`",
            control(&form("    q : poll() ▸ ready {}\n", CANCELLED)),
        ),
        (
            "W18",
            "`pulse`: an `extern async control` that does not list `cancelled` is no operand of `await first`",
            control(&form("    q : pulse() ▸ ok {}\n", CANCELLED)),
        ),
        // [W12], [W18]: the cancellation of an operation is the form's.
        (
            "W18",
            "`cancelled` of `recv` is not written in `await first`: the form has a `cancelled` of its own",
            control(&form(
                "    r : recv() ▸ got {n} │ closed {} │ cancelled {}\n",
                CANCELLED,
            )),
        ),
        (
            "W18",
            "`cancelled` of `take` is not written in `await first`: the form has a `cancelled` of its own",
            control(&format!(
                "{MADE}{}",
                form(
                    "    t : take(&~f) ▸ given {v} │ abandoned {} │ cancelled {}\n",
                    CANCELLED
                )
            )),
        ),
        // No set is the operand of two `next`.
        (
            "W18",
            "the set `pool` is the operand of two `next` of one `await first`",
            control(&format!(
                "{POOL}{}",
                form(
                    "    x : next(pool) ▸ done {} │ cancelled {} │ empty {}\n    y : next(pool) ▸ done {} │ cancelled {} │ empty {}\n",
                    CANCELLED
                )
            )),
        ),
        // [W1]: the sites of the form are distinct, and from those around.
        (
            "W1",
            "the site name `w` is used twice in one control",
            control(&form("    w : recv() ▸ got {n} │ closed {}\n", CANCELLED)),
        ),
        (
            "W1",
            "the site name `r` is used twice in one control",
            control(&form(
                "    r : recv() ▸ got {n} │ closed {}\n    r : timer(5) ▸ fired {}\n",
                CANCELLED,
            )),
        ),
        (
            "W1",
            "the site name `r` is used twice in one control",
            control(&format!("⊤ ▷ r : ? 1 = 1\n{}", form(RECV, CANCELLED))),
        ),
        // [C2]: what each site lists.
        (
            "C2",
            "`shut` is not an alternative of `recv`",
            control(&form("    r : recv() ▸ got {n} │ shut {}\n", CANCELLED)),
        ),
        (
            "C2",
            "the alternative `got` is listed twice",
            control(&form("    r : recv() ▸ got {n} │ got {m}\n", CANCELLED)),
        ),
        (
            "C2",
            "`got` has 1 payload fields, and 0 names are given",
            control(&form("    r : recv() ▸ got {} │ closed {}\n", CANCELLED)),
        ),
        (
            "C2",
            "`given` is not an alternative of `next`",
            control(&format!(
                "{POOL}{}",
                form("    x : next(pool) ▸ given {v} │ empty {}\n", CANCELLED)
            )),
        ),
        (
            "C2",
            "`done` is not an alternative of `await first`, whose one alternative is `cancelled`",
            control(&form(RECV, " ▸ done {}")),
        ),
        (
            "C2",
            "the alternative `cancelled` is listed twice",
            control(&form(RECV, " ▸ cancelled {} │ cancelled {}")),
        ),
        (
            "C2",
            "`cancelled` has no payload, and 1 names are given",
            control(&form(RECV, " ▸ cancelled {x}")),
        ),
        // The operations: a control, a future, a set.
        (
            "C1",
            "`nothing` is not a control",
            control(&form("    z : nothing() ▸ done {}\n", CANCELLED)),
        ),
        (
            "C1",
            "`await take` takes an exclusive borrow of a future",
            control(&format!(
                "⊤ ▷ ~k : u32 := 1\n{}",
                form("    t : take(&~k) ▸ given {v} │ abandoned {}\n", CANCELLED)
            )),
        ),
        (
            "TK1",
            "`await next(k)` requires a task set, found u32",
            control(&format!(
                "⊤ ▷ k : u32 := 1\n{}",
                form("    x : next(k) ▸ done {} │ empty {}\n", CANCELLED)
            )),
        ),
        (
            "C1",
            "a bool stands where u32 is expected",
            control(&form("    t : timer(true) ▸ fired {}\n", CANCELLED)),
        ),
        // [W4]: a name that two operands bind has one type.
        (
            "W4",
            "the binders of `n` in one body differ in type or mutability",
            control(&format!(
                "⊤ ▷ p : Δ promise⟨bool⟩() ▸ made {{g, ~f}}\n⊤ ▷ d : Δ abandon(g) ▸ done {{}}\n{}",
                form(
                    "    r : recv() ▸ got {n} │ closed {}\n    t : take(&~f) ▸ given {n} │ abandoned {}\n",
                    CANCELLED
                )
            )),
        ),
        // Every operand is evaluated where the form is: no operand reads
        // a name that another binds.
        (
            "C1",
            "`n` is not a name here",
            control(&form(
                "    r : recv() ▸ got {n} │ closed {}\n    t : timer(n) ▸ fired {}\n",
                CANCELLED,
            )),
        ),
    ]
}

#[test]
fn each_misuse_of_await_first_is_refused_where_the_program_is_read_w18() {
    let mut failures = Vec::new();
    let cases = refused();
    assert_eq!(cases.len(), 25);
    for (clause, message, source) in &cases {
        match villanelle_v2::load(source) {
            Ok(_) => failures.push(format!(
                "accepted, `{message}` [{clause}] expected:\n{source}"
            )),
            Err(error) if !error.contains(&format!("[{clause}]")) || !error.contains(message) => {
                failures.push(format!(
                    "{error}, `{message}` [{clause}] expected:\n{source}"
                ));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// What each refused program has too much: the same forms, written as
/// [W18] lets them be, are read. A `cancelled` of the producer of a set
/// is what a member exited with, and `next` lists it; a form need not
/// list its `cancelled` where it is read (the checker asks [C2] of it);
/// two operands bind a name of one type; and `next` of a set with no
/// members is an operand.
#[test]
fn the_forms_that_w18_lets_be_written_are_read() {
    for source in [
        control(&form(RECV, CANCELLED)),
        control(&form(RECV, "")),
        control(&form(
            "    r : recv() ▸ got {n} │ closed {}\n    t : timer(5) ▸ fired {}\n",
            CANCELLED,
        )),
        control(&format!(
            "{MADE}{}",
            form("    t : take(&~f) ▸ given {v} │ abandoned {}\n", CANCELLED)
        )),
        control(&format!(
            "{POOL}{}",
            form(
                "    x : next(pool) ▸ done {} │ cancelled {} │ empty {}\n",
                CANCELLED
            )
        )),
        control(&format!(
            "⊤ ▷ p : Δ promise⟨u32⟩() ▸ made {{g, ~f}}\n⊤ ▷ d : Δ abandon(g) ▸ done {{}}\n{}",
            form(
                "    r : recv() ▸ got {n} │ closed {}\n    t : take(&~f) ▸ given {n} │ abandoned {}\n",
                CANCELLED
            )
        )),
        format!(
            "{DECLS}async boundary b() {{\n{}⊤ ▷ terminate\n}} contingency (m : string) {{\n⊤ ▷ terminate\n}}\nasync control c() ■ {{ out }} uses io\n⊤ ▷ supervise b()\n⊤ ▷ ■ out\n",
            form(RECV, CANCELLED)
        ),
    ] {
        villanelle_v2::load(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    }
    // `capture` takes no `await first`: the form is a decision and nothing
    // else ([W18]), and the core text has no such capture.
    let captured =
        control("⊤ ▷ x := capture await first {\n    r : recv() ▸ got {n} │ closed {}\n}\n");
    assert!(villanelle_v2::load(&captured).is_err());
}

/// The stand-in of the checker: a program with an `await first` is refused
/// before any declaration is read, with the control or the named boundary
/// of the first form and its line. The same program without the form is
/// checked.
#[test]
fn the_checker_refuses_every_program_with_await_first_by_name() {
    let program = villanelle_v2::load(CLAUSES).expect("reads");
    let error = check::check(&program).expect_err("refused");
    assert_eq!(error.clause, check::FIRST_NOT_CHECKED);
    assert_eq!(
        (error.control.as_str(), error.line),
        ("two_of_the_host", 31)
    );
    assert!(error.message.contains("core [TK9]"), "{}", error.message);
    let in_a_boundary = format!(
        "{DECLS}async boundary b() {{\n⊤ ▷ k : ? 1 = 1\n{}⊤ ▷ terminate\n}} contingency (m : string) {{\n⊤ ▷ terminate\n}}\nasync control c() ■ {{ out }} uses io\n⊤ ▷ supervise b()\n⊤ ▷ ■ out\n",
        form(RECV, CANCELLED)
    );
    let program = villanelle_v2::load(&in_a_boundary).expect("reads");
    let error = check::check(&program).expect_err("refused");
    assert_eq!(error.clause, check::FIRST_NOT_CHECKED);
    assert_eq!((error.control.as_str(), error.line), ("b", 9));
    let without = format!(
        "{DECLS}async control c() ■ {{ out }} uses io\n⊤ ▷ r : Δ await recv() ▸ got {{n}} │ closed {{}} │ cancelled {{}}\n⊤ ▷ ■ out\n"
    );
    let program = villanelle_v2::load(&without).expect("reads");
    check::check(&program).unwrap_or_else(|error| panic!("{error:?}"));
}

/// The stand-in of compiled code: `emit_llvm`, the native harness and the
/// C header refuse a program with an `await first`, and name where it is.
#[test]
fn compiled_code_refuses_every_program_with_await_first_by_name() {
    let said = "`await first` is not compiled yet: `two_of_the_host` has one at line 31";
    let (program, specs) = script::native_runs(CLAUSES).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(codegen::first_not_compiled(&program), Err(said.to_string()));
    assert_eq!(codegen::emit_llvm(&program, 64), Err(said.to_string()));
    assert_eq!(
        codegen::emit_native_harness_llvm(&program, &specs, 64),
        Err(said.to_string())
    );
    let without = format!(
        "{DECLS}async control c() ■ {{ out }} uses io\n⊤ ▷ r : Δ await recv() ▸ got {{n}} │ closed {{}} │ cancelled {{}}\n⊤ ▷ ■ out\n"
    );
    let program = villanelle_v2::load(&without).expect("reads");
    assert_eq!(codegen::first_not_compiled(&program), Ok(()));
    assert!(codegen::emit_llvm(&program, 64).is_ok());
    // `vn2 emit-c` writes the header of compiled code, and refuses too.
    let directory = std::env::temp_dir().join(format!("vn2-first-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("first.core"), CLAUSES).expect("written");
    std::fs::write(directory.join("without.core"), &without).expect("written");
    let emit = |file: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_vn2"))
            .args(["emit-c", file])
            .current_dir(&directory)
            .output()
            .expect("vn2 runs")
    };
    let refused = emit("first.core");
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains(said),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    let written = emit("without.core");
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    std::fs::remove_dir_all(&directory).expect("removed");
}

/// A callee put in place beside an `await first` takes names other than
/// those of the form's sites and payloads (Theorem 4): here its site and
/// its local have the names of an operand's site and payload, and the
/// expanded program runs as the program does.
#[test]
fn a_callee_put_in_place_beside_await_first_takes_other_names() {
    let source = "\
extern async control recv() ■ { got {n : u32} │ closed {} │ cancelled {} } uses io
extern async control timer(ms : u32) ■ { fired {} │ cancelled {} } uses io
control double(k : u32) ■ { twice {m : u32} │ big {} }
    ⊤ ▷ r : ? k < 1000
    r.true ▷ n : u32 := k * 2
    r.true ▷ ■ twice {n}
    r.false ▷ ■ big {}

async control c() ■ { got {v : u32} │ closed {} │ ticked {} │ stopped {} │ big {} } uses io
    ⊤ ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    r.got ▷ d : Δ double(n) ▸ twice {m} │ big {}
    d.twice ▷ ■ got {m}
    d.big ▷ ■ big {}
    r.closed ▷ ■ closed {}
    t.fired ▷ ■ ticked {}
    w.cancelled ▷ ■ stopped {}
";
    let runs = "\
//! run c() with [recv -> got {4}] => done got {8} trace [recv() -> got {4}]
//! run c() with [recv -> got {5000}] => done big
//! run c() with [recv -> closed] => done closed
//! run c() with [timer -> fired] => done ticked
//! run c() cancel_at 1 => done stopped
";
    let report = script::check(&format!("{source}{runs}"));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (5, 5));
    let program = text::parse(source).expect("reads");
    let expansion = villanelle_v2::expand::expansion(&program).expect("it expands");
    assert!(expansion.kept.is_empty());
    let expanded = expansion.program.print();
    assert!(!expanded.contains("Δ double("), "{expanded}");
    assert!(
        expanded.contains("_exp0_r : ? _exp0_k < 1000"),
        "{expanded}"
    );
    assert!(
        expanded.contains("_exp0_n : u32 := _exp0_k * 2"),
        "{expanded}"
    );
    assert!(
        expanded.contains("    r : recv() ▸ got {n} │ closed {}\n"),
        "{expanded}"
    );
    let report = script::check(&format!("{expanded}\n{runs}"));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (5, 5));
}

/// A callee put in place that never selects an alternative leaves dead
/// the statements on it: an `await first` among them goes, and so do the
/// statements on the sites of its operands, which no run reaches.
#[test]
fn a_form_that_a_callee_put_in_place_leaves_dead_goes_with_its_sites() {
    let source = "\
extern async control recv() ■ { got {n : u32} │ closed {} │ cancelled {} } uses io
extern async control timer(ms : u32) ■ { fired {} │ cancelled {} } uses io
control always(k : u32) ■ { small {} │ never {} }
    ⊤ ▷ ■ small {}

async control c() ■ { got {v : u32} │ closed {} │ ticked {} │ stopped {} │ small {} } uses io
    ⊤ ▷ d : Δ always(1) ▸ small {} │ never {}
    d.never ▷ w : Δ await first {
            r : recv() ▸ got {n} │ closed {}
            t : timer(5) ▸ fired {}
        } ▸ cancelled {}
    r.got ▷ ■ got {n}
    r.closed ▷ ■ closed {}
    t.fired ▷ ■ ticked {}
    w.cancelled ▷ ■ stopped {}
    d.small ▷ ■ small {}
";
    let runs = "//! run c() => done small trace []\n";
    let report = script::check(&format!("{source}{runs}"));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let program = text::parse(source).expect("reads");
    let expansion = villanelle_v2::expand::expansion(&program).expect("it expands");
    assert!(expansion.kept.is_empty());
    let expanded = expansion.program.print();
    for gone in [
        "Δ always(",
        "await first",
        "r.got",
        "r.closed",
        "t.fired",
        "w.cancelled",
    ] {
        assert!(!expanded.contains(gone), "{gone}\n{expanded}");
    }
    let report = script::check(&format!("{expanded}\n{runs}"));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
}
