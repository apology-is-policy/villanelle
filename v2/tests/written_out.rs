//! Programs with every call written out in its place (Theorem 4). The
//! checker decides them as it decides the program with its calls, within a
//! bound on the nodes of its diagrams (finding RC60 of the review).

use villanelle_v2::{check, counts, expand, resolve, script, surface, text};

/// The nodes of diagrams that the checker may make for a program here, a
/// tenth of the steps that one question may take ([J6]).
const NODES: u64 = 200_000;

/// Seats of clients and what each watches, two vectors of one length. A
/// seat that was left is used again, and `mode` spoils the room between.
const ROOM: &str = "copy struct watch {tube: usize, at: usize}
copy struct seat {owner: u64, position: usize}
struct room {seats: [seat], free: [usize], watching: [[watch]], tubes: usize}

control subscribe(r: &~room, at: usize, tube: usize) ■ added │ known │ busy │ invalid
│ ? at ≥ len(r.watching) ∨ tube ≥ r.tubes → ■ invalid
│ ∀ w ∈ r.watching[at]
│ ║ ? w.at ≠ usize.max → ■ busy
│ ║ ? w.tube = tube → ■ known
│ r.watching[at].push(watch {tube, usize.max})
│ ■ added
╵

control join(r: &~room, owner: u64) ■ joined {at: usize} │ inconsistent
│ ? len(r.seats) ≠ len(r.watching) → ■ inconsistent
│ ~at := len(r.seats)
│ ? len(r.free) > 0 →
│ ┆ at ← r.free[len(r.free) - 1]
│ ┆ ? at ≥ len(r.seats) → ■ inconsistent
│ ┆ ? r.seats[at].owner ≠ 0 ∨ len(r.watching[at]) ≠ 0 → ■ inconsistent
│ ┆ Δ r.free.pop(): item │ empty → ⊥
│ ┆ r.seats[at] ← seat {owner, usize.max}
│ ? at = len(r.seats) →
│ ┆ r.watching.push([])
│ ┆ r.seats.push(seat {owner, usize.max})
│ Δ subscribe(~r, at, 0): added │ known → ■ inconsistent │ busy → ■ inconsistent │ invalid → ■ inconsistent
│ ■ joined {at}
╵

control depart(r: &~room, at: usize, owner: u64) ■ left │ missing │ busy │ inconsistent
│ ? at ≥ len(r.seats) ∨ owner = 0 → ■ missing
│ ? r.seats[at].owner ≠ owner → ■ missing
│ ? r.seats[at].position ≠ usize.max → ■ busy
│ ? at ≥ len(r.watching) → ■ inconsistent
│ ∀ w ∈ r.watching[at]
│ ║ ? w.at ≠ usize.max → ■ busy
│ ║ ? w.tube ≥ r.tubes → ■ inconsistent
│ r.watching[at] ← []
│ r.seats[at] ← seat {0, usize.max}
│ r.free.push(at)
│ ■ left
╵

pub control reuse(mode: u8) ■ observed {code: u8, owner: u64, spare: usize, watches: usize} │ broken
│ ~r := room {[], [], [], 1}
│ Δ join(~r, 7): joined {at} │ inconsistent → ■ broken
│ Δ depart(~r, at, 7): left │ missing → ■ broken │ busy → ■ broken │ inconsistent → ■ broken
│ ? len(r.seats) ≠ 1 ∨ len(r.free) ≠ 1 ∨ len(r.watching) ≠ 1 → ■ broken
│ ~code: u8 := 0
│ ? mode = 1 → r.free[0] ← 1
│ ? mode = 2 → r.seats[0].owner ← 18
│ ? mode = 3 → r.watching[0].push(watch {0, usize.max})
│ ? mode = 4 → r.watching.push([])
│ ? mode = 5 → r.seats ← []
│ Δ join(~r, 9)
│ ├ joined       → code ← 5
│ └ inconsistent → code ← 6
│ ? len(r.seats) ≠ 1 → ■ broken
│ ~count: usize := 0
│ ∀ group ∈ r.watching
│ ║ count ← count +% len(group)
│ ■ observed {code, r.seats[0].owner, len(r.free), count}
╵
";

const RUNS: &str = "//! run reuse(0) => done observed {5, 9, 0, 1}
//! run reuse(1) => done observed {6, 0, 1, 0}
//! run reuse(2) => done observed {6, 18, 1, 0}
//! run reuse(3) => done observed {6, 0, 1, 1}
//! run reuse(4) => done observed {6, 0, 1, 0}
//! run reuse(5) => done broken
";

/// The program of `source` with every call written out, as text.
fn written_out(source: &str) -> String {
    let tree = surface::elaborate(source).unwrap_or_else(|error| {
        panic!(
            "{source}
{error}"
        )
    });
    let expansion = expand::expansion(&tree).unwrap();
    assert!(expansion.kept.is_empty(), "a call was kept");
    expansion.program.print()
}

/// The answer of the checker for a program in core text, and the nodes that
/// it made.
fn checked(core: &str) -> (Result<check::CheckedProgram, check::Error>, u64) {
    let tree = text::parse(core).unwrap_or_else(|error| {
        panic!(
            "{core}
{error}"
        )
    });
    let program = resolve::resolve(&tree).unwrap_or_else(|error| {
        panic!(
            "{core}
{error}"
        )
    });
    let before = counts::now();
    let result = check::check(&program);
    (result, counts::now().since(&before).nodes)
}

/// A seat that is left and used again asks at every step whether a history
/// can happen. Each such question has a model, and what a few hundred pairs
/// of positions say of it made one diagram of all their cases.
#[test]
fn a_program_with_its_calls_written_out_is_accepted_rc60() {
    let core = written_out(ROOM);
    for report in [
        script::check_surface(&format!("{ROOM}{RUNS}")),
        script::check(&format!(
            "{core}
{RUNS}"
        )),
    ] {
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (6, 6));
    }
    let (result, nodes) = checked(&core);
    let program = result.unwrap_or_else(|error| {
        panic!(
            "{core}
{error}"
        )
    });
    program.revalidate().unwrap();
    assert!(nodes <= NODES, "{nodes} nodes");
}

/// Without the last check of the seats the run in mode 5 is stuck. The
/// checker finds that run, and is not at its limit.
#[test]
fn a_stuck_run_is_found_where_the_calls_are_written_out_rc60() {
    let check = "│ ? len(r.seats) ≠ 1 → ■ broken
";
    let source = ROOM.replacen(check, "", 1);
    assert_ne!(source, ROOM);
    let core = written_out(&source);
    let run = "//! run reuse(5) => stuck X7 E-Index
";
    for report in [
        script::check_surface(&format!("{source}{run}")),
        script::check(&format!(
            "{core}
{run}"
        )),
    ] {
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
        assert_eq!(stuck, ["X7 E-Index"]);
    }
    let (result, nodes) = checked(&core);
    let Err(error) = result else {
        panic!(
            "{core}
is accepted"
        );
    };
    assert_eq!((error.clause, error.control.as_str()), ("P5", "reuse"));
    let model = error.counterexample.expect("the run that is stuck");
    assert_eq!(model.values.get("mode").map(String::as_str), Some("5"));
    assert!(nodes <= NODES, "{nodes} nodes");
}
