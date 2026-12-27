//! A parameter of a named boundary that is marked `~` ([W4], [E-Supervise],
//! [F6] of the core; [G12] of the surface). The programs of `marked.core` and
//! `waiting.core` run in the oracle, the erased semantics and compiled code.
//! Each refused program below has a run that is stuck, and one beside it
//! that differs by the repair alone.

use villanelle_v2::rng::Rng;
use villanelle_v2::syntax::{self, Declaration};
use villanelle_v2::{check, codegen, expand, generate, load, load_surface, script, surface, text};

const MARKED: &str = include_str!("boundary_parameters/marked.core");
const WAITING: &str = include_str!("boundary_parameters/waiting.core");

#[track_caller]
fn runs(source: &str) -> script::Report {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0,
        "{:?}\n{source}",
        report.failures
    );
    report
}

/// Every run ends as its directive says, and the checker accepts the program
/// with certificates that the kernel validates.
#[track_caller]
fn done_and_accepted(source: &str) {
    let report = runs(source);
    assert!(report.stuck.is_empty(), "{:?}\n{source}", report.stuck);
    assert_eq!(report.compared, report.runs, "{source}");
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("the kernel rejected {error}\n{source}"));
}

/// The run of the program is stuck in the state `state`, and the checker
/// refuses the program by `clause`, in `words`.
#[track_caller]
fn stuck_and_rejected(clause: &str, words: &str, state: &str, source: &str) {
    let report = runs(source);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(stuck, [state], "{source}");
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    match check::check(&program) {
        Ok(_) => panic!("[{clause}] expected, and the checker accepts\n{source}"),
        Err(error) => assert!(
            error.clause == clause && error.message.contains(words),
            "[{clause}] `{words}` expected, got: {error}\n{source}"
        ),
    }
}

#[track_caller]
fn not_read(clause: &str, words: &str, read: Result<villanelle_v2::typed::Program, String>) {
    match read {
        Ok(_) => panic!("[{clause}] `{words}` expected, and it reads"),
        Err(error) => assert!(
            error.contains(words) && error.ends_with(&format!("[{clause}]")),
            "[{clause}] `{words}` expected, got: {error}"
        ),
    }
}

/// The traces of the compiled runs are those that the directives state.
fn compiled(source: &str) {
    let (program, specs) = script::native_runs(source).unwrap();
    let stated: Vec<(&str, &str)> = source
        .lines()
        .filter_map(|line| line.strip_prefix("//! run ")?.split_once(" => "))
        .map(|(_, outcome)| outcome.split_once(" trace [").expect("a trace"))
        .map(|(end, trace)| (end, trace.strip_suffix(']').expect("its end")))
        .collect();
    assert_eq!(specs.len(), stated.len());
    let plain = |text: String| text.replace(" {}", "");
    for bits in [32, 64] {
        for opt in [0, 2] {
            let batch = codegen::run_native_counted(&program, &specs, bits, opt).unwrap();
            assert_eq!(batch.runs.len(), stated.len());
            for ((end, events), (stated_end, stated_trace)) in batch.runs.iter().zip(&stated) {
                let events: Vec<String> = events.iter().map(ToString::to_string).collect();
                let (end, trace) = (plain(end.to_string()), plain(events.join("; ")));
                assert_eq!(
                    (&*end, &*trace),
                    (*stated_end, *stated_trace),
                    "{bits} {opt}"
                );
            }
        }
    }
}

#[test]
fn the_work_and_the_contingency_lend_and_assign_a_marked_parameter() {
    done_and_accepted(MARKED);
    assert_eq!(script::check(MARKED).runs, 14);
}

#[test]
fn a_marked_parameter_is_the_contingencys_once_everything_that_held_it_has_ended() {
    done_and_accepted(WAITING);
    assert_eq!(script::check(WAITING).runs, 7);
}

#[test]
fn compiled_code_leaves_in_a_marked_parameter_what_the_oracle_does() {
    compiled(MARKED);
}

#[test]
fn compiled_tasks_leave_in_a_marked_parameter_what_the_oracle_does() {
    compiled(WAITING);
}

/// The lines that declare a boundary.
fn heads(source: &str) -> impl Iterator<Item = &str> {
    let lines = source.lines();
    lines.filter(|line| line.starts_with("boundary ") || line.starts_with("async boundary "))
}

/// The marks of each boundary, in the order of the declarations.
fn marks(source: &str) -> Vec<usize> {
    heads(source)
        .map(|head| head.matches('~').count())
        .collect()
}

/// Each mark of the two files is needed: without it the program is not read.
#[test]
fn without_its_mark_a_parameter_is_neither_lent_exclusively_nor_assigned_c1() {
    let mut taken = Vec::new();
    for source in [MARKED, WAITING] {
        for head in heads(source) {
            for (at, _) in head.match_indices('~') {
                let name = head[at + 1..].split(' ').next().unwrap();
                let mut unmarked = head.to_string();
                unmarked.remove(at);
                let words = match (head.starts_with("boundary filled"), name) {
                    (true, "values") => "cannot take an exclusive borrow of an immutable place",
                    _ => &format!("`{name}` is not a mutable place"),
                };
                not_read("C1", words, load(&source.replace(head, &unmarked)));
                taken.push(name);
            }
        }
    }
    let marks = [
        "n", "name", "values", "spare", "c", "n", "c", "values", "values",
    ];
    assert_eq!(taken, marks);
}

/// The core text and the expansion keep the marks, and the expanded program
/// has the same runs.
#[test]
fn printing_and_expansion_keep_the_marks() {
    for source in [MARKED, WAITING] {
        let program = text::parse(source).unwrap();
        let printed = program.print();
        assert_eq!(text::parse(&printed).unwrap().print(), printed);
        let expanded = expand::expand(&program).unwrap().print();
        // What is awaited is not expanded (Theorem 4).
        assert_eq!(expanded == printed, source == WAITING);
        let directives: Vec<&str> = source
            .lines()
            .filter(|line| line.starts_with("//! "))
            .collect();
        for print in [printed, expanded] {
            assert_eq!(marks(&print), marks(source));
            done_and_accepted(&format!("{print}\n{}\n", directives.join("\n")));
        }
    }
}

/// A boundary of `head`, which one control supervises with `given`.
fn supervised(head: &str, work: &str, contingency: &str, given: &str, run: &str) -> String {
    let body = |lines: &str| -> String {
        let lines = lines.lines().map(|line| format!("    {}\n", line.trim()));
        lines.collect()
    };
    format!(
        "extern resource lock\n\
         extern control turn(k : &~lock) ■ {{ done {{}} }} uses net\n\
         contingent extern control undo(k : lock) ■ {{ done {{}} }} uses net\n\
         boundary b({head} {{\n{}}} contingency (m : string) {{\n{}}}\n\
         control f(t : bool) ■ {{ ok {{}} }} uses net\n    \
         ⊤ ▷ supervise b({given})\n    ⊤ ▷ ■ ok {{}}\n\n//! run {run}\n",
        body(work),
        body(contingency)
    )
}

/// [F6]: a marked name that was consumed is there again once it is assigned,
/// on the histories that assign it.
#[test]
fn a_marked_parameter_that_was_consumed_is_assigned_before_the_next_fault_f6() {
    let program = |again: &str, run: &str| {
        let work = format!("⊤ ▷ d : ? t\n⊤ ▷ gone : string := s\n{again}⊤ ▷ fault \"late\"");
        supervised(
            "~s : string, t : bool) retains s",
            &work,
            "⊤ ▷ terminate",
            "\"a\", t",
            run,
        )
    };
    let refused = |again: &str, run: &str| {
        let words = "retained parameter `s` may already be moved where a fault can occur";
        stuck_and_rejected("F6", words, "X2 E-Supervise", &program(again, run));
    };
    refused("", "f(true) => stuck X2 E-Supervise");
    refused("d.true ▷ s ← \"b\"\n", "f(false) => stuck X2 E-Supervise");
    done_and_accepted(&program("⊤ ▷ s ← \"b\"\n", "f(true) => done ok"));
}

/// [L3]: a name of the work that holds the exclusive borrow is dead once the
/// parameter is assigned.
#[test]
fn an_assignment_ends_the_loans_of_a_marked_parameter_l3() {
    let program = |after: &str, run: &str| {
        let work = format!(
            "⊤ ▷ r : &~[u32] := &~v\n⊤ ▷ a : Δ push(&~r, 1) ▸ done {{}}\n⊤ ▷ v ← [1]\n\
             ⊤ ▷ p : Δ push(&~{after}, 2) ▸ done {{}}\n⊤ ▷ terminate"
        );
        supervised("~v : [u32])", &work, "⊤ ▷ ⊥", "[]", run)
    };
    let words = "cannot write `v` while `v` is lent and its borrow is still used";
    stuck_and_rejected(
        "L3",
        words,
        "X4 B1",
        &program("r", "f(true) => stuck X4 B1"),
    );
    done_and_accepted(&program("v", "f(true) => done ok"));
}

/// [F6]: nothing that the work knew of a retained name is known in the
/// contingency, where the name has the value that the fault found.
#[test]
fn the_contingency_knows_nothing_of_the_value_it_finds_p1() {
    let program = |claim: &str, run: &str| {
        let work = "⊤ ▷ z : ? n = 0\nz.false ▷ terminate\n⊤ ▷ n ← 1\n⊤ ▷ fault \"late\"";
        let contingency = format!("{claim}⊤ ▷ terminate");
        supervised("~n : u32) retains n", work, &contingency, "0", run)
    };
    stuck_and_rejected(
        "P1",
        "proof obligation may not hold",
        "X7 E-Oblige",
        &program("⊤ ▷ ⊢ n = 0\n", "f(true) => stuck X7 E-Oblige"),
    );
    let asks = "⊤ ▷ y : ? n = 0\ny.false ▷ terminate\n⊤ ▷ ⊢ n = 0\n";
    done_and_accepted(&program(asks, "f(true) => done ok"));
}

/// [O4], [O5]: the mark takes no obligation away. A lock that the work lends
/// exclusively is still its own to give back, and is not overwritten.
#[test]
fn a_marked_parameter_keeps_its_obligation_o4_o5() {
    let program = |head: &str, last: &str, given: &str, run: &str| {
        let work = format!("⊤ ▷ a : Δ turn(&~k) ▸ done {{}}\n{last}⊤ ▷ terminate");
        let source = supervised(head, &work, "⊤ ▷ ⊥", given, run);
        let locks = "k : lock, l : lock";
        source.replace("control f(t : bool)", &format!("control f({locks})"))
    };
    let undo = "⊤ ▷ u : Δ undo(k) ▸ done {}\n";
    let host = "with [turn -> done; undo -> done; undo -> done]";
    let both = "~k : lock, l : lock)";
    stuck_and_rejected(
        "O5",
        "`k`",
        "X5 E-Scope",
        &program(
            both,
            "⊤ ▷ v : Δ undo(l) ▸ done {}\n",
            "k, l",
            &format!("f(lock#1, lock#2) {host} => stuck X5 E-Scope"),
        ),
    );
    stuck_and_rejected(
        "O4",
        "`k` holds an unconsumed `must` value and cannot be overwritten",
        "X5 E-Assign",
        &program(
            both,
            &format!("⊤ ▷ k ← l\n{undo}"),
            "k, l",
            &format!("f(lock#1, lock#2) {host} => stuck X5 E-Assign"),
        ),
    );
    done_and_accepted(&program(
        both,
        &format!("{undo}⊤ ▷ k ← l\n⊤ ▷ w : Δ undo(k) ▸ done {{}}\n"),
        "k, l",
        &format!("f(lock#1, lock#2) {host} => done ok"),
    ));
}

/// The mark belongs to a parameter of a named boundary, where it is
/// declared, and gives the contingency nothing that is not retained.
#[test]
fn only_the_declaration_of_a_boundarys_parameter_takes_the_mark() {
    let boundary = |head: &str, contingency: &str| {
        supervised(
            head,
            "⊤ ▷ terminate",
            contingency,
            "0",
            "f(true) => done ok",
        )
    };
    done_and_accepted(&boundary("~n : u32) retains n", "⊤ ▷ ⊥"));
    // The contingency assigns what is retained where it is marked alone.
    let assigns = |head: &str| load(&boundary(head, "⊤ ▷ n ← 1\n⊤ ▷ terminate"));
    assert!(assigns("~n : u32) retains n").is_ok());
    let words = "`n` is not a mutable place";
    not_read("C1", words, assigns("n : u32) retains n"));
    assert!(load(&boundary("~n : u32) retains ~n", "⊤ ▷ ⊥")).is_err());
    assert!(load(&boundary("~n : u32)", "⊤ ▷ n ← 1\n⊤ ▷ terminate")).is_err());
    assert!(load("control f(~n : u32) ■ { ok {} }\n    ⊤ ▷ ■ ok {}\n").is_err());
    let words = "only a parameter of a named boundary may be marked `~`";
    for source in [
        "control f(~n: u32) ■ ok\n│ ■ ok\n╵\n",
        "function f(~n: u32): u32 := n\n",
        "extern control f(~n: u32) ■ ok\n",
        "boundary b(~n: u32)\n│ terminate\n╵\ncontingency(~m: string)\n│ terminate\n╵\n",
    ] {
        not_read("W4", words, load_surface(source));
    }
}

const RAILS: &str = "\
extern resource conn on fault release
extern control read(from: &~conn) ■ got {n: u32} faults uses net
extern control tell(n: u32) ■ done uses net
extern control reset(at: &~conn) ■ done uses net
extern control close(which: conn) ■ done uses net

contingent control undo(at: &~conn, n: u32) ■ done uses net
│ tell(n)
│ reset(~at)
│ ■ done
╵

contingent control end(which: conn) ■ done uses net
│ forward close(▾which)
╵

boundary request(~connection: conn, path: string, ~seen: u32) retains connection, seen
│ seen ← read(~connection)
│ seen ← read(~connection)
│ tell(seen)
│ close(▾connection)
│ terminate
╵
contingency(reason: string)
│ undo(~connection, seen)
│ seen ← 0
│ undo(~connection, seen)
│ end(▾connection)
│ terminate
╵

control serve(connection: conn) ■ done uses net
│ supervise request(▾connection, \"p\", 5)
│ ■ done
╵

//! run serve(conn#1) with [read -> got {7}; read -> got {8}; tell -> done; close -> done] => done done trace [read(conn#1) -> got {7}; read(conn#1) -> got {8}; tell(8) -> done; close(conn#1) -> done]
//! run serve(conn#1) with [read -> got {7}; read -> fault \"cut\"; tell -> done; reset -> done; tell -> done; reset -> done; close -> done] => done done trace [read(conn#1) -> got {7}; read(conn#1) -> fault \"cut\"; tell(7) -> done; reset(conn#1) -> done; tell(0) -> done; reset(conn#1) -> done; close(conn#1) -> done]
";

#[test]
fn rails_writes_the_mark_at_the_parameter_g12() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (2, 2));
    let program = load_surface(RAILS).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let core = surface::elaborate(RAILS).unwrap().print();
    let head = "boundary request(~connection : conn, path : string, ~seen : u32) retains connection, seen {";
    assert!(core.contains(head), "{core}");
}

/// A mark stands with its name, wherever its author broke the line, and the
/// word form is read as the glyph.
#[test]
fn the_formatter_keeps_a_mark_with_its_name_g12() {
    assert_eq!(surface::format(RAILS).unwrap(), RAILS);
    let head = "(~connection: conn, path: string, ~seen: u32) retains connection, seen\n";
    let broken =
        "(\n    ~connection: conn, path: string,\n    ~seen: u32\n) retains connection, seen\n";
    let kept = RAILS.replace(head, broken);
    assert_eq!(surface::format(&kept).unwrap(), kept);
    let core = surface::elaborate(RAILS).unwrap().print();
    for written in [
        "(mutable connection: conn, path: string, mutable seen: u32) retains connection, seen\n",
        "(~\n    connection: conn, path: string,\n    ~\n    seen: u32\n) retains connection, seen\n",
        "(\n    ~\n    connection: conn, path: string,\n    ~seen\n    : u32\n) retains connection, seen\n",
    ] {
        let source = RAILS.replace(head, written);
        let formatted = surface::format(&source).unwrap();
        assert!(
            !formatted.contains("~\n") && !formatted.contains("mutable"),
            "{formatted}"
        );
        assert_eq!(surface::format(&formatted).unwrap(), formatted);
        assert_eq!(surface::elaborate(&formatted).unwrap().print(), core);
    }
    // One column more than the line has, for the mark alone.
    let width = |name: usize| {
        let name = "n".repeat(name);
        let source = RAILS.replace("~connection: conn, path", &format!("~{name}: conn, path"));
        let source = source.replace("connection", &name);
        let formatted = surface::format(&source).unwrap();
        assert_eq!(surface::format(&formatted).unwrap(), formatted);
        let head = formatted.lines().find(|line| line.starts_with("boundary"));
        head.unwrap().chars().count()
    };
    let one_line = (1..100).map(width).max().unwrap();
    assert_eq!(one_line, 100);
}

/// Slice 5 has such boundaries in one program in four, after every other
/// declaration. Their bodies assign what is marked and lend it exclusively.
#[test]
fn the_programs_of_slice_five_have_marked_parameters() {
    let (mut programs, mut lent, mut assigned, mut in_contingency) = (0, 0, 0, 0);
    for seed in 1..=600 {
        let program = generate::valid_breadth(&mut Rng::new(seed));
        let mut marked = program.declarations.iter().filter_map(|one| match one {
            Declaration::Boundary(boundary) if !boundary.mutable.is_empty() => Some(boundary),
            _ => None,
        });
        let Some(boundary) = marked.next() else {
            continue;
        };
        assert!(marked.next().is_none(), "seed {seed}");
        let last = &program.declarations[program.declarations.len() - 2..];
        assert!(
            matches!(last, [Declaration::Boundary(one), Declaration::Control(_)] if one.name == boundary.name),
            "seed {seed}"
        );
        let declarations = vec![Declaration::Boundary(boundary.clone())];
        let printed = syntax::Program { declarations }.print();
        let (work, contingency) = printed.split_once("\n} contingency(").unwrap();
        let has = |text: &str, before: &str, after: &str| {
            let of = |name: &String| text.contains(&format!("{before}{name}{after}"));
            boundary.mutable.iter().any(of)
        };
        programs += 1;
        lent += usize::from(has(work, "&~", ""));
        assigned += usize::from(has(work, "▷ ", " ← "));
        in_contingency += usize::from(has(contingency, "&~", "") || has(contingency, "▷ ", " ← "));
    }
    println!("{programs} {lent} {assigned} {in_contingency}");
    assert!((120..=180).contains(&programs), "{programs}");
    assert!(lent >= 10 && assigned >= 10 && in_contingency >= 5);
}
