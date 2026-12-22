//! What the checker reads of a name that several histories give ([I1] of
//! `docs/v2/facts.md`, finding RC58): a component on which all its values
//! agree is one term, so a write that leaves the length alone costs the
//! search nothing, however many conditions stand before it.

use villanelle_v2::{check, facts, script, surface};

/// The steps that one question of an accepted program may take here, a
/// hundredth of the limit ([J6]). Reading each combination of histories by
/// itself takes more from seven conditional writes on.
const STEPS: u64 = 20_000;

fn program(source: &str) -> villanelle_v2::typed::Program {
    surface::elaborate_with_warnings(source)
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
        .resolve()
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
}

/// The program runs as its directives say, the checker accepts it within
/// [`STEPS`], and each reading follows from the definitions of the names.
fn done_and_accepted(source: &str) {
    accepted(source, &script::check_surface(source), &program(source));
}

fn accepted(source: &str, report: &script::Report, program: &villanelle_v2::typed::Program) {
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "{source}\n{:?}",
        report.failures
    );
    assert_eq!(report.compared, report.runs);
    let checked = facts::with_step_limit(STEPS, || check::check(program))
        .unwrap_or_else(|error| panic!("{source}\n{error}"));
    checked.revalidate().unwrap();
    let proved = checked
        .prove_readings()
        .unwrap_or_else(|error| panic!("{source}\n{error}"));
    assert!(proved > 0, "{source}\nno reading took another term");
}

/// A run of the program gets stuck, and the checker refuses it for that and
/// not at its limit.
fn stuck_and_rejected(source: &str, rule: &str, line: u32) {
    let report = script::check_surface(source);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert!(
        report.failures.is_empty() && stuck == [rule],
        "{source}\n{stuck:?} {:?}",
        report.failures
    );
    let program = program(source);
    match facts::with_step_limit(STEPS, || check::check(&program)) {
        Ok(_) => panic!("{source}\nis accepted"),
        Err(error) => assert_eq!(
            (error.clause, error.line),
            ("P5", line),
            "{source}\n{error}"
        ),
    }
}

fn flags(n: usize) -> String {
    (1..=n).map(|i| format!(", b{i}: bool")).collect()
}

fn arguments(n: usize) -> String {
    (1..=n).map(|i| format!(", b{i}")).collect()
}

/// `n` writes to the second element of a vector of two, each under a
/// condition of its own. `extra` stands before the last one.
fn writes(n: usize, extra: &str, directive: &str) -> String {
    let body: String = (1..=n)
        .map(|i| {
            let before = if i == n { extra } else { "" };
            format!("{before}│ ? b{i} → x[1] ← {i}\n")
        })
        .collect();
    format!(
        "control write(x: &~[u8]{flags}) ■ written │ invalid
│ ? len(x) ≠ 2 → ■ invalid
{body}│ ■ written
╵

pub control trial(v: [u8]{flags}) ■ result {{state: [u8]}} │ refused
│ ~s := v
│ Δ write(~s{arguments}): written │ invalid → ■ refused
│ ■ result {{s}}
╵

//! run trial([77, 88]{given}) {directive}
",
        flags = flags(n),
        arguments = arguments(n),
        given = ", true".repeat(n),
    )
}

#[test]
fn conditional_writes_to_a_vector_keep_its_length_rc58() {
    for n in [1, 7, 16, 40] {
        done_and_accepted(&writes(n, "", &format!("=> done result {{[77, {n}]}}")));
    }
    // One of them replaces the vector. The next write needs its length.
    for n in [2, 7, 16] {
        stuck_and_rejected(
            &writes(n, "│ ? b1 → x ← []\n", "=> stuck X7 E-Index"),
            "X7 E-Index",
            u32::try_from(n + 3).unwrap(),
        );
    }
    // The same length again, by another vector.
    done_and_accepted(&writes(
        3,
        "│ ? b1 → x ← [5, 6]\n",
        "=> done result {[5, 3]}",
    ));
}

const ROW: &str = "\
struct row {payload: [u8], count: u32}

pub control trial(v: [u8], a: bool, b: bool, c: bool, d: bool) ■ result {n: u32} │ refused
│ ~s := row {v, 7}
│ ? len(s.payload) ≠ 2 → ■ refused
│ s.payload[1] ← 5
│ ? a → s.count ← 1
│ ? b → s.count ← 2
│ ? c → s.payload[0] ← 0
│ ? d → s.count ← 3
│ ■ result {100 ÷ u32(s.payload[1])}
╵

//! run trial([77, 88], true, false, true, true) => done result {20}
";

#[test]
fn a_write_to_one_field_leaves_the_others_as_they_were_rc58() {
    // The count of a row, between writes to its vector.
    let changes: String = (1..=10)
        .map(|i| match i % 2 {
            1 => format!("│ ? b{i} → x.count ← x.count + 1\n"),
            _ => format!("│ ? b{i} → x.payload[1] ← {i}\n"),
        })
        .collect();
    let counter = format!(
        "struct row {{payload: [u8], count: u32}}

control work(x: &~row{flags}) ■ done │ invalid
│ ? len(x.payload) ≠ 2 ∨ x.count > 1000 → ■ invalid
{changes}│ ■ done
╵

pub control trial(v: [u8]{flags}) ■ result {{state: [u8], count: u32}} │ refused
│ ~s := row {{v, 7}}
│ Δ work(~s{arguments}): done │ invalid → ■ refused
│ row {{payload, count}} := s
│ ■ result {{payload, count}}
╵

//! run trial([77, 88]{given}) => done result {{[77, 10], 12}}
",
        flags = flags(10),
        arguments = arguments(10),
        given = ", true".repeat(10),
    );
    done_and_accepted(&counter);

    // An element of the row's vector that no later write touched, and one
    // that a write may have made 0.
    done_and_accepted(ROW);
    stuck_and_rejected(
        &ROW.replace("s.payload[0] ← 0", "s.payload[1] ← 0")
            .replace("=> done result {20}", "=> stuck X7 E-Arith"),
        "X7 E-Arith",
        11,
    );
}

const NESTED: &str = "\
struct row {payload: [u8], spare: [u8]}
struct envelope {slot: row, stamp: u32}

control write(x: &~envelope, a: bool, b: bool, c: bool) ■ written │ invalid
│ ? len(x.slot.payload) ≠ 2 → ■ invalid
│ ? a → x.slot.payload[1] ← 1
│ ? b → x.slot.spare ← []
│ ? c → x.slot.payload[1] ← 3
│ ■ written
╵

pub control trial(v: [u8], a: bool, b: bool, c: bool) ■ result {state: [u8], other: [u8]} │ refused
│ ~s := envelope {row {v, [91, 92, 93]}, 19}
│ Δ write(~s, a, b, c): written │ invalid → ■ refused
│ envelope {inner, stamp} := s
│ ? stamp ≠ 19 → ■ refused
│ row {now, other} := inner
│ ■ result {now, other}
╵

";

#[test]
fn a_component_is_read_through_every_field_on_the_way_rc58() {
    done_and_accepted(&format!(
        "{NESTED}//! run trial([77, 88], true, true, true) => done result {{[77, 3], []}}
//! run trial([77, 88], true, false, false) => done result {{[77, 1], [91, 92, 93]}}
"
    ));
    // The whole row is replaced, and with it the vector that is written.
    stuck_and_rejected(
        &format!(
            "{}//! run trial([77, 88], false, true, true) => stuck X7 E-Index
",
            NESTED.replace("x.slot.spare ← []", "x.slot ← row {[], [1]}")
        ),
        "X7 E-Index",
        8,
    );
    // The two fields of one type are not each other.
    stuck_and_rejected(
        &format!(
            "{}//! run trial([77, 88], false, true, true) => stuck X7 E-Index
",
            NESTED.replace("? c → x.slot.payload[1]", "? c → x.slot.spare[1]")
        ),
        "X7 E-Index",
        8,
    );
}

#[test]
fn a_conditional_value_has_what_both_its_branches_have_rc58() {
    let source = "\
struct row {payload: [u8], count: u32}

pub control trial(v: [u8], a: bool) ■ result {n: u8} │ refused
│ ? len(v) ≠ 2 → ■ refused
│ s := ? a → row {clone(v), 1} │ row {clone(v), 2}
│ ■ result {s.payload[1]}
╵

//! run trial([77, 88], true) => done result {88}
//! run trial([77, 88], false) => done result {88}
";
    done_and_accepted(source);
    stuck_and_rejected(
        &source
            .replace("row {clone(v), 2}", "row {[4], 2}")
            .replace("false) => done result {88}", "false) => stuck X7 E-Index"),
        "X7 E-Index",
        6,
    );
}

#[test]
fn a_loop_that_leaves_with_a_vector_tells_its_length_rc58() {
    let source = "\
pub control trial(v: [u8], n: u32) ■ result {n: u8} │ refused
│ ~s := v
│ ? len(s) ≠ 2 → ■ refused
│ ↻ more(i: u32 := 0)
│ ║ ⊢ len(s) = 2
│ ║ ? i ≥ n → □
│ ║ ? i = 3 → □
│ ║ s[1] ← 9
│ ║ ↑ more(i + 1)
│ ■ result {s[1]}
╵

//! run trial([77, 88], 0) => done result {88}
//! run trial([77, 88], 9) => done result {9}
";
    done_and_accepted(source);
    stuck_and_rejected(
        &source
            .replace("? i = 3 → □", "? i = 3 →\n│ ║ ┆ s ← []\n│ ║ ┆ □")
            .replace("9) => done result {9}", "9) => stuck X7 E-Index"),
        "X7 E-Index",
        12,
    );
}

/// `t.true` is the only answer that a run can give, so `m` is there after it.
/// Its length is read on every history, and the proof of that needs the
/// contract.
#[test]
fn a_name_is_read_where_the_checker_proved_that_it_is_there_rc58() {
    let source = "\
control c(x : u8, y : [i16]) ⊢ x ≥ 1 ∧ len(y) = 3 ■ { some {n : usize} }
⊤ ▷ t : ? x ≥ 1
t.true ▷ ~m : [i16] := y
⊤ ▷ m[1] ← 4
⊤ ▷ ⊢ len(m) = 3
⊤ ▷ ■ some {len(m)}

//! run c(1, [1, 2, 3]) => done some {3}
";
    let load = |source: &str| villanelle_v2::load(source).expect("a program");
    accepted(source, &script::check(source), &load(source));
    // Without the contract there is a run without `m`.
    let source = source.replace("x ≥ 1 ∧ len(y)", "len(y)").replace(
        "c(1, [1, 2, 3]) => done some {3}",
        "c(0, [1, 2, 3]) => stuck X2 E-Var",
    );
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.stuck.len(), 1);
    let refused = check::check(&load(&source)).err().expect("a refusal");
    assert_eq!((refused.clause, refused.line), ("O2", 4), "{refused}");
}

/// The readings of a program that the checker accepts, each proved.
fn proved(name: &str, program: &villanelle_v2::typed::Program) -> usize {
    let checked = check::check(program).unwrap_or_else(|error| panic!("{name}: {error}"));
    checked
        .prove_readings()
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn proved_in(directory: &str) -> usize {
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .expect("a directory of the crate")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "rails"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| path.to_string_lossy())
        .filter_map(|path| Some((villanelle_v2::load_surface_file(&path).ok()?, path)))
        .map(|(program, path)| proved(&path, &program))
        .sum()
}

#[test]
fn every_reading_of_the_library_and_the_suites_is_proved_rc58() {
    for directory in ["library", "tests/slice2_surface", "tests/slice3_surface"] {
        let count = proved_in(directory);
        println!("{directory}: {count} readings");
        assert!(count > 0, "{directory}");
    }
}

fn proved_of_generated(slice: u8) {
    let count: usize = (1..=20)
        .map(|seed| {
            let tree = villanelle_v2::fuzz::program_in(seed, slice);
            let program = villanelle_v2::load(&tree.print()).expect("a generated program");
            proved(&format!("slice {slice}, seed {seed}"), &program)
        })
        .sum();
    println!("slice {slice}: {count} readings");
    assert!(count > 0);
}

#[test]
fn every_reading_of_generated_programs_with_data_is_proved_rc58() {
    proved_of_generated(2);
}

#[test]
fn every_reading_of_generated_programs_with_borrows_is_proved_rc58() {
    proved_of_generated(3);
}

#[test]
fn every_reading_of_generated_programs_with_tasks_is_proved_rc58() {
    proved_of_generated(4);
}

#[test]
fn every_reading_of_generated_programs_with_the_forms_of_phase_5_is_proved_rc58() {
    proved_of_generated(5);
}
