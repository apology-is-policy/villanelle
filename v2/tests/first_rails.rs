//! `await first` in Rails (`docs/v2/surface.md`, [U28]; core [E-First],
//! [W18]): `Δ await first` with a line for each operand, marked `├`, whose
//! operation is written without `await` and followed by its arms, and the
//! last line `└ cancelled`; the plain form in braces ([G9]); the sites of
//! the operands and of the form. Rails gives the core the form of
//! `v2/tests/first.rs`, and the two semantics run it. The checker and
//! compiled code refuse a program with the form by a stand-in each (review,
//! section 6), which the last test holds for Rails.

use villanelle_v2::{check, codegen, script, surface, text};

const RAILS: &str = include_str!("first/first.rails");

#[test]
fn await_first_in_rails_reads_and_runs_as_the_core() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (18, 18));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    // How often a task enters the form, counted by hand for each run of
    // the file, in its order, and the run at rest. A run cancelled before
    // the form enters it all the same, and selects `cancelled` there. The
    // server enters it in each round: five in the first run (two
    // connections, two members done, and `closed`), one in the second.
    let by_hand: [(&str, [u64; 2]); 18] = [
        ("two_of_the_host, got", [1, 0]),
        ("two_of_the_host, closed", [1, 0]),
        ("two_of_the_host, fired", [1, 0]),
        ("two_of_the_host, cancelled", [1, 0]),
        ("holds_a_lease, fired", [1, 0]),
        ("holds_a_lease, held", [1, 0]),
        ("holds_a_lease, cancelled", [1, 0]),
        ("given_at_entry", [1, 0]),
        ("abandoned_at_entry", [1, 0]),
        ("written_order", [1, 0]),
        ("rests", [1, 1]),
        ("rests, cancelled", [1, 0]),
        ("serves, five rounds", [5, 0]),
        ("serves, closed", [1, 0]),
        ("waits_for, refused", [1, 0]),
        ("waits_for, fired", [1, 0]),
        ("waits_for, cancelled", [1, 0]),
        ("lends", [1, 0]),
    ];
    for (index, rule) in ["E-First", "E-Rest"].iter().enumerate() {
        let count: u64 = by_hand.iter().map(|(_, counts)| counts[index]).sum();
        assert_eq!(
            report.rules.get(*rule),
            Some(&count),
            "{rule}: {:?}",
            report.rules
        );
    }
    // The formatter keeps the file as it is written.
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    for written in [
        "│ Δ await first\n│ ├ recv():     got {n} → ■ got {n} │ closed → ■ closed\n│ ├ timer(100): fired → ■ late\n│ └ cancelled → ■ stopped\n",
        "│ w: Δ await first\n│ ├ h: hold(▾l): ok\n│ ├ t: timer(5): fired\n│ └ cancelled\n",
        "│ ├ t: taker.take(): given {v} → ■ got {v} │ abandoned → ■ none\n",
        "│ └ cancelled →\n│   ┆ Δ note(1): ok\n",
        "│ ║ ├ next pool: done {m} → total ← total + m │ empty → ■ served {count, total}\n",
        "│ ┆ ├ receive_a_long_message(ms, ms * 2): message {n} → ■ message {n} │ closed → ■ closed\n│ ┆                                       │ refused {code} → ■ refused {code}\n",
    ] {
        assert!(RAILS.contains(written), "{written}");
    }
    // What Rails gives the core ([U19], [U28]): the form at the site
    // `first` or as written, each operand at the site of its operation or
    // as written, `take` lent exclusively, `next` of the set, the
    // arguments where the form is, and the arms after it.
    let core = surface::elaborate(RAILS).expect("elaborates").print();
    for given in [
        "⊤ ▷ first : Δ await first {\n    recv : recv() ▸ got {n} │ closed {}\n    timer : timer(100) ▸ fired {}\n} ▸ cancelled {}\nrecv.got ▷ ■ got {n}\nrecv.closed ▷ ■ closed {}\ntimer.fired ▷ ■ late {}\nfirst.cancelled ▷ ■ stopped {}\n",
        "⊤ ▷ w : Δ await first {\n    h : hold(▾l) ▸ ok {}\n    t : timer(5) ▸ fired {}\n} ▸ cancelled {}\nh.ok ▷ ■ held {}\n",
        "    t : take(&~taker) ▸ given {v} │ abandoned {}\n",
        "    take : take(&~taker) ▸ given {v} │ abandoned {}\n",
        "    s : take(&~f) ▸ given {v} │ abandoned {}\n    t : take(&~k) ▸ given {v} │ abandoned {}\n",
        "    next : next(pool) ▸ done {m} │ empty {}\n",
        "next.done ▷ total ← total + m\n",
        "pause.ok ▷ first : Δ await first {\n    receive_a_long_message : receive_a_long_message(ms, ms * 2) ▸ message {n} │ closed {} │ refused {code}\n    timer : timer(ms + 1) ▸ fired {}\n} ▸ cancelled {}\n",
        "    take : take(&~r) ▸ given {v} │ abandoned {}\n",
        "first.cancelled ▷ note : Δ note(1) ▸ ok {}\n",
    ] {
        assert!(core.contains(given), "{given}\n{core}");
    }
}

/// The core that Rails gives is the core text form: printed, read back and
/// run, it runs as the Rails file does.
#[test]
fn the_core_of_rails_reads_back_and_runs_as_the_rails_file() {
    let printed = surface::elaborate(RAILS).expect("elaborates").print();
    let again = text::parse(&printed)
        .unwrap_or_else(|error| panic!("{error}\n{printed}"))
        .print();
    assert_eq!(printed, again);
    let runs = RAILS
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect::<Vec<_>>()
        .join("\n");
    let report = script::check(&format!("{printed}\n{runs}\n"));
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (18, 18));
}

/// The declarations that the refused programs and those read beside them
/// share: operations of the host that can and cannot be cancelled, one
/// that is not `async`, and a defined `async control` whose contract
/// lists `cancelled` of its own.
const DECLS: &str = "extern async control recv() ■ got {n: u32} │ closed │ cancelled uses io
extern async control timer(ms: u32) ■ fired │ cancelled uses io
extern async control pulse() ■ ok uses io
extern control poll() ■ ready │ cancelled uses io
async control job() ■ done │ cancelled
│ ■ done
╵
";

/// An `async control c` whose body is `body`, then `■ out`.
fn control(body: &str) -> String {
    format!("{DECLS}async control c() ■ out uses io\n{body}│ ■ out\n╵\n")
}

/// The form with the lines `lines` and the last line `└ cancelled`.
fn form(lines: &str) -> String {
    format!("│ Δ await first\n{lines}│ └ cancelled\n")
}

const RECV: &str = "│ ├ recv(): got {n} │ closed\n";
const MADE: &str = "│ Δ promise(): made {g: promise<u32>, ~f}\n│ abandon(▾g)\n";
const POOL: &str = "│ ~pool: tasks<job> := tasks()\n";

/// What is refused where a Rails program is read: its clause, its words,
/// and the program.
fn refused() -> Vec<(&'static str, &'static str, String)> {
    vec![
        // [U28]: the form has its lines, and is a statement of its own.
        (
            "U28",
            "`Δ await first` is followed by a line for each operand",
            control("│ Δ await first: recv(): got {n} │ closed\n"),
        ),
        (
            "U28",
            "`await first` is a decision, written `Δ await first` with a line for each operand",
            control("│ await first\n"),
        ),
        (
            "U28",
            "`await first` is a decision, written `Δ await first` with a line for each operand",
            control("│ x := capture await first\n"),
        ),
        (
            "U28",
            "`await first` is a decision, written `Δ await first` with a line for each operand",
            format!(
                "{DECLS}async control c() ■ got {{n: u32}} │ closed │ cancelled uses io\n│ forward await first\n╵\n"
            ),
        ),
        (
            "U28",
            "`■ Δ` does not take `await first`, which gives no value",
            format!(
                "{DECLS}async control c() ■ cancelled uses io\n│ ■ Δ await first\n│ ├ recv(): got {{n}} → ■ cancelled │ closed → ■ cancelled\n│ └ cancelled\n╵\n"
            ),
        ),
        (
            "U28",
            "`await first` gives no value",
            control(
                "│ x: u32 := Δ await first\n│ ├ recv(): got {n} → n │ closed → 0\n│ └ cancelled → 1\n",
            ),
        ),
        // [U28]: an operand has its arms on its line, without a block, and
        // its operation without `await`; the last line is `└ cancelled`.
        (
            "U28",
            "the arms of an operand of `await first` stand on its line, and none opens a block",
            control(&form(
                "│ ├ recv(): got {n} →\n│ │ ┆ ■ out\n│ ├ timer(5): fired\n",
            )),
        ),
        (
            "U28",
            "the last line of `await first` is `└ cancelled`",
            control("│ Δ await first\n│ ├ recv(): got {n} │ closed\n│ └ timer(5): fired\n"),
        ),
        (
            "U28",
            "`cancelled` is the last line of `await first`, marked `└`",
            control(&form(
                "│ ├ recv(): got {n} │ closed\n│ ├ cancelled → ■ out\n",
            )),
        ),
        (
            "U28",
            "an operand of `await first` is written without `await` or `run`",
            control(&form("│ ├ await recv(): got {n} │ closed\n")),
        ),
        (
            "U28",
            "an operand of `await first` is written without `await` or `run`",
            control(&form(
                "│ ├ recv(): got {n} │ closed\n│ ├ run timer(5): fired\n",
            )),
        ),
        (
            "U28",
            "expected `:` and the arms of the operand",
            control(&form("│ ├ recv()\n")),
        ),
        // [W18]: at least one operand, each of the three kinds.
        (
            "W18",
            "`await first` has at least one operand",
            control(&form("")),
        ),
        (
            "W18",
            "`job`: a defined control is no operand of `await first`",
            control(&form("│ ├ job(): done\n")),
        ),
        (
            "W18",
            "`poll`: an `extern control` that is not `async` is no operand of `await first`",
            control(&form("│ ├ poll(): ready\n")),
        ),
        (
            "W18",
            "`pulse`: an `extern async control` that does not list `cancelled` is no operand of `await first`",
            control(&form("│ ├ pulse(): ok\n")),
        ),
        (
            "W18",
            "`pop` is no operand of `await first`",
            control(&format!(
                "│ ~v: [u32] := [1]\n{}",
                form("│ ├ pop(~v): item {x} │ empty\n")
            )),
        ),
        // [W18]: the cancellation of an operation of the host and of `take`
        // is the form's, named by no arm, alone or in a group.
        (
            "W18",
            "`cancelled` of `recv` is not written in `await first`: the form has a `cancelled` of its own",
            control(&form("│ ├ recv(): got {n} │ closed │ cancelled\n")),
        ),
        (
            "W18",
            "`cancelled` of `take` is not written in `await first`: the form has a `cancelled` of its own",
            control(&format!(
                "{MADE}{}",
                form("│ ├ take(~f): given {v} │ abandoned │ cancelled\n")
            )),
        ),
        (
            "W18",
            "`cancelled` of `stopping` is not written in `await first`: the form has a `cancelled` of its own",
            format!(
                "outcome stops\n├ closed\n└ cancelled\nextern async control stopping() ■ got {{n: u32}} │ …stops uses io\n{}",
                control(&form("│ ├ stopping(): got {n} │ …stops\n"))
            ),
        ),
        // No set is the operand of two `next`, written either way.
        (
            "W18",
            "the set `pool` is the operand of two `next` of one `await first`",
            control(&format!(
                "{POOL}{}",
                form(
                    "│ ├ next pool: done │ cancelled │ empty\n│ ├ next(pool): done │ cancelled │ empty\n"
                )
            )),
        ),
        // [W10]: the form occurs only where an `await` does.
        (
            "W10",
            "`await first` occurs only in the body of an `async control` or the protected work of an `async boundary`",
            format!(
                "{DECLS}control c() ■ out uses io\n{}│ ■ out\n╵\n",
                form(RECV)
            ),
        ),
        // [U7]: each operand names every alternative of its operation but
        // the form's `cancelled`; `next` names a `cancelled` of the
        // producer, and the last line names `cancelled` alone.
        (
            "U7",
            "the decision on `recv` does not acknowledge `closed`",
            control(&form("│ ├ recv(): got {n}\n")),
        ),
        (
            "U7",
            "`shut` is not an alternative of `recv`",
            control(&form("│ ├ recv(): got {n} │ closed │ shut\n")),
        ),
        (
            "U7",
            "the alternative `closed` is listed twice",
            control(&form("│ ├ recv(): got {n} │ closed │ closed\n")),
        ),
        (
            "U7",
            "the decision on `next` does not acknowledge `cancelled`",
            control(&format!("{POOL}{}", form("│ ├ next pool: done │ empty\n"))),
        ),
        (
            "U8",
            "`cancelled` has 0 payload fields, and 1 patterns are given",
            control("│ Δ await first\n│ ├ recv(): got {n} │ closed\n│ └ cancelled {x}\n"),
        ),
        // [U1]: the sites are distinct.
        (
            "U1",
            "the site name `r` is used twice in `c`",
            control(&form(
                "│ ├ r: recv(): got {n} │ closed\n│ ├ r: timer(5): fired\n",
            )),
        ),
        (
            "U1",
            "the site name `w` is used twice in `c`",
            control("│ w: Δ await first\n│ ├ w: recv(): got {n} │ closed\n│ └ cancelled\n"),
        ),
        // The operations: a set, a future lent exclusively, the types of
        // the arguments.
        (
            "U19",
            "`k` is not a task set of type `tasks<f>`",
            control(&format!(
                "│ k: u32 := 1\n{}",
                form("│ ├ next k: done │ empty\n")
            )),
        ),
        (
            "C1",
            "`await take` requires a future, which it is lent exclusively",
            control(&format!(
                "│ ~k: u32 := 1\n{}",
                form("│ ├ take(~k): given {v} │ abandoned\n")
            )),
        ),
        (
            "U11",
            "an `&~` borrow argument must be marked with `~`",
            control(&format!(
                "{MADE}{}",
                form("│ ├ take(f): given {v} │ abandoned\n")
            )),
        ),
        (
            "C1",
            "a bool stands where u32 is expected",
            control(&form(
                "│ ├ recv(): got {n} │ closed\n│ ├ timer(true): fired\n",
            )),
        ),
        // Every operand is evaluated where the form is: no operand reads a
        // name that another binds.
        (
            "C1",
            "`n` is not a name here",
            control(&form("│ ├ recv(): got {n} │ closed\n│ ├ timer(n): fired\n")),
        ),
        // [U4]: a label names a site of the form, or a path of one of its
        // arms, after the form.
        (
            "U4",
            "the path `fired` does not precede this label",
            control(&format!(
                "╞═ fired: ■ out\n{}",
                form("│ ├ timer(5): fired\n")
            )),
        ),
        (
            "U4",
            "the site `t` does not precede this label",
            control(&format!(
                "╞═ t.fired: ■ out\n{}",
                form("│ ├ t: timer(5): fired\n")
            )),
        ),
        (
            "U4",
            "the site `first` does not precede this label",
            control(&format!("╞═ first.cancelled: ■ out\n{}", form(RECV))),
        ),
        // The arms of an operand are separated by `│`.
        (
            "U28",
            "unexpected `closed` after the arms of an operand of `await first`",
            control(&form("│ ├ recv(): got {n} closed\n")),
        ),
        // In Rails the head of the form ends its line.
        (
            "U28",
            "`Δ await first` is followed by a line for each operand",
            control(
                "│ Δ await first {recv(): got {n} │ closed, cancelled}\n│ ├ timer(5): fired\n│ └ cancelled\n",
            ),
        ),
        // In the plain form ([G9]): the operands, each followed by a comma,
        // and `cancelled`.
        (
            "U28",
            "`cancelled` is the last arm of `await first`, and the only one of its own",
            format!(
                "{DECLS}async control c() ■ out uses io {{\n    Δ await first {{\n        recv(): got {{n}} │ closed,\n        cancelled, done\n    }}\n    ■ out\n}}\n"
            ),
        ),
        (
            "G9",
            "expected `,` after the arms of an operand",
            format!(
                "{DECLS}async control c() ■ out uses io {{\n    Δ await first {{\n        recv(): got {{n}} │ closed\n        cancelled\n    }}\n    ■ out\n}}\n"
            ),
        ),
        (
            "W18",
            "`await first` has at least one operand",
            format!(
                "{DECLS}async control c() ■ out uses io {{\n    Δ await first {{ cancelled }}\n    ■ out\n}}\n"
            ),
        ),
    ]
}

/// The programs beside them that are read: each is a refused one without
/// what it has too much, or with what it lacks.
fn read() -> Vec<String> {
    vec![
        control(&form(RECV)),
        control(&form("│ ├ recv(): got {n} │ closed\n│ ├ timer(5): fired\n")),
        control(&form(
            "│ ├ r: recv(): got {n} │ closed\n│ ├ t: timer(5): fired\n",
        )),
        control("│ w: Δ await first\n│ ├ recv(): got {n} │ closed\n│ └ cancelled\n"),
        control(&format!(
            "{MADE}{}",
            form("│ ├ take(~f): given {v} │ abandoned\n")
        )),
        control(&format!(
            "{MADE}{}",
            form("│ ├ f.take(): given {v} │ abandoned\n")
        )),
        // `next` names the `cancelled` of the producer, written either way.
        control(&format!(
            "{POOL}{}",
            form("│ ├ next pool: done │ cancelled │ empty\n")
        )),
        control(&format!(
            "{POOL}{}",
            form("│ ├ next(pool): done │ cancelled │ empty\n")
        )),
        // A group of the contract that does not hold `cancelled`.
        format!(
            "outcome stops\n├ closed\n└ halted\nextern async control stopping() ■ got {{n: u32}} │ …stops │ cancelled uses io\n{}",
            control(&form("│ ├ stopping(): got {n} │ …stops\n"))
        ),
        // The last line may open a block, and an arm may route its path.
        control(
            "│ Δ await first\n│ ├ recv(): got {n} → done │ closed → done\n│ └ cancelled →\n│   ┆ ■ out\n",
        ),
        // In the work of an `async boundary`.
        format!(
            "{DECLS}async boundary b()\n{}│ terminate\n╵\ncontingency(m: string)\n│ terminate\n╵\nasync control c() ■ out uses io\n│ supervise b()\n│ ■ out\n╵\n",
            form(RECV)
        ),
        // Labels after the form, on a path of an operand and on its site.
        control(&format!(
            "{}╞═ fired: ■ out\n╞═ r.got: ■ out\n",
            form("│ ├ r: recv(): got {n} │ closed\n│ ├ timer(5): fired\n")
        )),
        // The plain form, each line followed by a comma and the last arm.
        format!(
            "{DECLS}async control c() ■ out uses io {{\n    Δ await first {{\n        recv(): got {{n}} │ closed,\n        cancelled\n    }}\n    ■ out\n}}\n"
        ),
    ]
}

#[test]
fn each_misuse_of_await_first_in_rails_is_refused_where_it_is_read() {
    let mut failures = Vec::new();
    let cases = refused();
    assert_eq!(cases.len(), 42);
    for (clause, message, source) in &cases {
        match villanelle_v2::load_surface(source) {
            Ok(_) => failures.push(format!(
                "accepted, `{message}` [{clause}] expected:\n{source}"
            )),
            Err(error) if !error.ends_with(&format!("[{clause}]")) || !error.contains(message) => {
                failures.push(format!(
                    "{error}\n`{message}` [{clause}] expected:\n{source}"
                ));
            }
            Err(_) => {}
        }
    }
    let read = read();
    assert_eq!(read.len(), 13);
    for source in &read {
        if let Err(error) = villanelle_v2::load_surface(source) {
            failures.push(format!("{error}, for a program to read:\n{source}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The layout of section 3: the arms of every operand begin at one column;
/// an operand whose arms pass the width goes on before the `│` of the
/// first that does not fit, in the column of the arms, and one that its
/// author broke but that fits is written on one line; the statement of
/// `cancelled` that does not fit after its arrow goes to its block; and
/// the comments stay, the one after that statement on a line of its own
/// where the block's line has no room for it. The formatter is the
/// identity on what it writes.
#[test]
fn the_formatter_writes_await_first_as_section_3_says() {
    let head = "extern async control recv() ■ got {n: u32} │ closed │ cancelled uses io
extern async control timer(ms: u32) ■ fired │ cancelled uses io
extern async control receive_a_long_message(channel: u32, limit: u32)
    ■ message {n: u32} │ closed │ refused {code: u32} │ cancelled uses io

async control c(ms: u32) ■ message {n: u32} │ closed │ refused {code: u32} │ late
    │ stopped {why: string}
    uses io
";
    let written = format!(
        "{head}│ Δ await first
│ ├ receive_a_long_message(ms, ms * 2): message {{n}} → ■ message {{n}} │ closed → ■ closed │ refused {{code}} → ■ refused {{code}}
│ ├ recv(): got {{n}} → ■ message {{n}}
│              │ closed → ■ closed ┄ written on two lines
│ ┄ the timer
│ ├ timer(ms + 1): fired → ■ late
│ └ cancelled → ■ stopped {{\"the task was cancelled while it waited for a message, a timer or a connection\"}} ┄ the end
╵
"
    );
    let formatted = format!(
        "{head}│ Δ await first
│ ├ receive_a_long_message(ms, ms * 2): message {{n}} → ■ message {{n}} │ closed → ■ closed
│                                       │ refused {{code}} → ■ refused {{code}}
│ ├ recv():                             got {{n}} → ■ message {{n}} │ closed → ■ closed
│ ┄ written on two lines
│ ┄ the timer
│ ├ timer(ms + 1):                      fired → ■ late
│ └ cancelled →
│   ┆ ■ stopped {{\"the task was cancelled while it waited for a message, a timer or a connection\"}}
│ ┄ the end
╵
"
    );
    assert_eq!(surface::format(&written).expect("formats"), formatted);
    assert_eq!(surface::format(&formatted).expect("formats"), formatted);
    let core = |source: &str| surface::elaborate(source).expect("elaborates").print();
    assert_eq!(core(&written), core(&formatted));
}

/// A loop is left from the arms of the form: by a named leave with an
/// output from an arm of an operand and from `cancelled` ([U9]), which
/// the labels after the loop take.
#[test]
fn a_loop_is_left_from_the_arms_of_await_first() {
    let source = "extern async control recv() ■ got {n: u32} │ closed │ cancelled uses io

async control counts() ■ counted {n: u32} │ stopped uses io
│ ~seen: u32 := 0
│ ↻ round
│ ║ Δ await first
│ ║ ├ recv(): got {n} → seen ← seen + n │ closed → □ finished {total: seen}
│ ║ └ cancelled → □ stopped
│ ║ ↑ round
╞═ round.finished: ■ counted {total}
╞═ round.stopped:  ■ stopped
╵

//! run counts() with [recv -> got {2}; recv -> got {3}; recv -> closed] => done counted {5}
//! run counts() with [recv -> got {2}] cancel_at 3 => done stopped
";
    let report = script::check_surface(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (2, 2));
    assert_eq!(surface::format(source).expect("formats"), source);
}

/// [G13]: a statement in an arm of an operand stands in one block more
/// than the form, as in an arm of any decision, and the limit of 64
/// counts it.
#[test]
fn g13_counts_the_blocks_of_an_arm_of_an_operand() {
    let nested = |count: usize| {
        control(&form(&format!(
            "│ ├ recv(): got {{n}} → {}■ out │ closed\n",
            "? n > 0 → ".repeat(count)
        )))
    };
    villanelle_v2::load_surface(&nested(62)).unwrap_or_else(|error| panic!("{error}"));
    let error = surface::elaborate(&nested(63)).expect_err("too deep");
    assert_eq!(error.clause, "G13", "{error}");
    assert_eq!(
        error.message,
        format!(
            "a statement stands in more than {} blocks",
            surface::MAX_BLOCKS
        )
    );
}

/// The plain form ([G9]) of a control with the form gives the core of its
/// Rails, which the formatter writes from it: the operands in braces, each
/// followed by a comma, and `cancelled` with a braced block.
#[test]
fn the_plain_form_of_await_first_gives_the_core_of_its_rails() {
    let plain = "extern async control recv() ■ got {n: u32} │ closed │ cancelled uses io
extern async control timer(ms: u32) ■ fired │ cancelled uses io

async control two() ■ got {n: u32} │ closed │ late │ stopped uses io {
    w: Δ await first {
        r: recv(): got {n} → ■ got {n} │ closed → ■ closed,
        timer(100): fired → ■ late,
        cancelled → { ■ stopped }
    }
}

//! run two() with [recv -> got {4}] => done got {4}
//! run two() with [timer -> fired] => done late
//! run two() cancel_at 1 => done stopped
";
    let rails = "extern async control recv() ■ got {n: u32} │ closed │ cancelled uses io
extern async control timer(ms: u32) ■ fired │ cancelled uses io

async control two() ■ got {n: u32} │ closed │ late │ stopped uses io
│ w: Δ await first
│ ├ r: recv():  got {n} → ■ got {n} │ closed → ■ closed
│ ├ timer(100): fired → ■ late
│ └ cancelled →
│   ┆ ■ stopped
╵

//! run two() with [recv -> got {4}] => done got {4}
//! run two() with [timer -> fired] => done late
//! run two() cancel_at 1 => done stopped
";
    assert_eq!(surface::format(plain).expect("formats"), rails);
    assert_eq!(surface::format(rails).expect("formats"), rails);
    let core = |source: &str| surface::elaborate(source).expect("elaborates").print();
    assert_eq!(core(plain), core(rails));
    for source in [plain, rails] {
        let report = script::check_surface(source);
        assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
        assert_eq!((report.runs, report.compared), (3, 3));
    }
}

/// `first`, `next` and `cancelled` are no reserved words ([U28]): a
/// control named `first` is called with its parentheses, the method form
/// reaches `take` of a future named `first`, an operation of the host
/// named `cancelled` is an operand, and `next(x)` is `next x`, which the
/// formatter writes. The form takes a core site other than that of the
/// call of `first` before it.
#[test]
fn first_and_cancelled_are_no_reserved_words_in_rails() {
    let source = "extern async control cancelled() ■ ok │ cancelled uses io
async control first(n: u32) ■ done {m: u32}
│ ■ done {n + 1}
╵
async control member() ■ done
│ ■ done
╵

async control c() ■ out {a: u32, b: u32} │ other uses io
│ Δ await first(1): done {m}
│ Δ promise(): made {g: promise<u32>, ~first}
│ Δ give(▾g, 5): given │ gone {back} → ■ other
│ Δ await first.take(): given {v} │ abandoned → ■ other │ cancelled → ■ other
│ ~pool: tasks<member> := tasks()
│ Δ await first
│ ├ cancelled(): ok → ■ other
│ ├ next(pool):  done → ■ other │ empty
│ └ cancelled → ■ other
│ ■ out {m, v}
╵

//! run c() => done out {2, 5} trace []
";
    let report = script::check_surface(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    assert_eq!(
        surface::format(source).expect("formats"),
        source.replace("│ ├ next(pool):  done", "│ ├ next pool:   done")
    );
    let core = surface::elaborate(source).expect("elaborates").print();
    for given in [
        "⊤ ▷ first : Δ await first(1) ▸ done {m}",
        "⊤ ▷ take : Δ await take(&~first) ▸ given {v} │ abandoned {} │ cancelled {}",
        "⊤ ▷ first_2 : Δ await first {\n    cancelled : cancelled() ▸ ok {}\n    next : next(pool) ▸ done {} │ empty {}\n} ▸ cancelled {}\ncancelled.ok ▷ ■ other {}\nnext.done ▷ ■ other {}\nfirst_2.cancelled ▷ ■ other {}\n",
    ] {
        assert!(core.contains(given), "{given}\n{core}");
    }
}

/// The operands of `await first` in a file that imports another ([U21],
/// [U22]): a payload of a type of the imported file, written in a pattern,
/// and an outcome group of it in an arm, which stands for each of its
/// alternatives. An imported `async control` is defined, and is refused as
/// an operand by the core ([W18]), with its name there.
#[test]
fn await_first_reads_the_names_of_an_imported_file() {
    let library = "pub struct item {n: u32}

pub outcome stops
├ closed
└ refused {code: u32}

extern async control fetch() ■ got {n: u32} │ …stops │ cancelled uses io

pub async control serve() ■ done │ cancelled
│ ■ done
╵
";
    let entry = "import \"lib.rails\" as lib

pub async control start() ■ got {n: u32} │ closed │ refused {code: u32} │ other uses io
│ Δ promise(): made {g: promise<lib.item>, ~f}
│ Δ give(▾g, lib.item {8}): given │ gone {back} → ■ other
│ Δ await first
│ ├ fetch():  got {n} → ■ got {n} │ …lib.stops → ■
│ ├ take(~f): given {v: lib.item} → ■ got {v.n} │ abandoned → ■ other
│ └ cancelled → ■ other
╵

//! run start() => done got {8} trace []
";
    let mut files = |name: &str| match name {
        "lib.rails" => Ok(library.to_owned()),
        other => Err(format!("unexpected file {other}")),
    };
    let report = script::check_surface_with_files("main.rails", entry, &mut files);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let elaborated = surface::elaborate_with_files("main.rails", &mut |name| match name {
        "main.rails" => Ok(entry.to_owned()),
        "lib.rails" => Ok(library.to_owned()),
        other => Err(format!("unexpected file {other}")),
    })
    .unwrap_or_else(|error| panic!("{error:?}"));
    let core = elaborated.program.print();
    assert!(
        core.contains("    fetch : fetch() ▸ got {n} │ closed {} │ refused {_v1}\n"),
        "{core}"
    );
    assert!(core.contains("fetch.refused ▷ ■ refused {_v1}\n"), "{core}");
    let formatted = surface::format_with_files("main.rails", &mut |name| match name {
        "main.rails" => Ok(entry.to_owned()),
        "lib.rails" => Ok(library.to_owned()),
        other => Err(format!("unexpected file {other}")),
    })
    .expect("formats");
    assert_eq!(formatted, entry);
    let operand = entry.replace("│ ├ fetch():", "│ ├ lib.serve(): done\n│ ├ fetch():");
    let report = script::check_surface_with_files("main.rails", &operand, &mut files);
    assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
    assert!(
        report.failures[0].contains("a defined control is no operand of `await first`")
            && report.failures[0].ends_with("[W18]"),
        "{}",
        report.failures[0]
    );
}

/// The stand-ins (review, section 6): the checker refuses the Rails file
/// by the name of its first control with the form, and so does compiled
/// code. The checker reads `waits_for` without it.
#[test]
fn the_checker_and_compiled_code_refuse_the_rails_file_by_name() {
    let program = villanelle_v2::load_surface(RAILS).expect("resolves");
    let error = check::check(&program).expect_err("refused");
    assert_eq!(error.clause, check::FIRST_NOT_CHECKED);
    assert_eq!(error.control, "two_of_the_host");
    let said = codegen::first_not_compiled(&program).expect_err("refused");
    assert!(
        said.starts_with("`await first` is not compiled yet: `two_of_the_host` has one at line"),
        "{said}"
    );
    assert_eq!(codegen::emit_llvm(&program, 64), Err(said));
}
