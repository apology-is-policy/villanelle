//! What the checker reads of a name that several histories give ([I1] of
//! `docs/v2/facts.md`, finding RC58): a component on which all its values
//! agree is one term, so a write that leaves the length alone costs the
//! search nothing, however many conditions stand before it.

use villanelle_v2::check::{self, CheckedProgram};
use villanelle_v2::typed::Program;
use villanelle_v2::{counts, script, surface};

/// The nodes of diagrams that the checker may make for a program here, a
/// tenth of the steps that one question may take ([J6]). Reading each
/// combination of histories by itself takes more from seven conditional
/// writes on.
const NODES: u64 = 200_000;

fn check_within_bound(source: &str, program: &Program) -> Result<CheckedProgram, check::Error> {
    let before = counts::now();
    let result = check::check(program);
    let made = counts::now().since(&before).nodes;
    assert!(made <= NODES, "{source}\n{made} nodes");
    result
}

fn program(source: &str) -> Program {
    surface::elaborate_with_warnings(source)
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
        .resolve()
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
}

/// The program runs as its directives say, the checker accepts it within
/// [`NODES`], and each reading follows from the definitions of the names.
fn done_and_accepted(source: &str) {
    let proved = accepted(source, &script::check_surface(source), &program(source));
    assert!(proved > 0, "{source}\nno reading took another term");
}

/// Says how many readings took another term, each of them proved.
fn accepted(source: &str, report: &script::Report, program: &Program) -> usize {
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "{source}\n{:?}",
        report.failures
    );
    assert_eq!(report.compared, report.runs);
    let checked =
        check_within_bound(source, program).unwrap_or_else(|error| panic!("{source}\n{error}"));
    checked.revalidate().unwrap();
    checked
        .prove_readings()
        .unwrap_or_else(|error| panic!("{source}\n{error}"))
}

/// A run of the program gets stuck, and the checker refuses it for that and
/// not at its limit, within [`NODES`].
fn stuck_and_rejected(source: &str, rule: &str, line: u32) {
    let report = script::check_surface(source);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert!(
        report.failures.is_empty() && stuck == [rule],
        "{source}\n{stuck:?} {:?}",
        report.failures
    );
    let program = program(source);
    match check_within_bound(source, &program) {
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
    for n in [2, 7, 16, 40] {
        done_and_accepted(&writes(n, "", &format!("=> done result {{[77, {n}]}}")));
    }
    // After the only write no question reads the vector.
    let one = writes(1, "", "=> done result {[77, 1]}");
    let report = script::check_surface(&one);
    assert_eq!(accepted(&one, &report, &program(&one)), 0);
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

/// `n` moves of the elements of a vector of three, each of which may miss.
/// `extra` stands before the last one, and the vector is read behind it.
fn moves(n: usize, extra: &str, runs: &str) -> String {
    let kinds = [
        "s.swap(0, k): swapped",
        "s.slide(k, len(s) - 1): moved",
        "s.swap(len(s) ÷ 2, k): swapped",
    ];
    let body: String = (1..=n)
        .map(|i| {
            let before = if i == n { extra } else { "" };
            format!("{before}│ Δ {} │ out_of_bounds\n", kinds[i % kinds.len()])
        })
        .collect();
    format!(
        "pub control trial(v: [u8], k: usize) ■ result {{state: [u8]}} │ refused
│ ~s := v
│ ? len(s) ≠ 3 → ■ refused
{body}│ s[2] ← s[2] +% 100
│ ■ result {{s}}
╵

{runs}"
    )
}

/// RC63: an exchange and a block move keep the length, and the vector that
/// one leaves is read for its length as the vector before it.
#[test]
fn a_chain_of_moves_keeps_the_length_of_a_vector_rc63() {
    // What each move leaves, by the operations of the standard library.
    let left = |n: usize, k: usize| {
        let mut state = vec![1, 2, 3];
        for i in 1..=n {
            match i % 3 {
                0 if k < 3 => state.swap(0, k),
                1 if k < 3 => {
                    let moved = state.remove(k);
                    state.insert(2, moved);
                }
                2 if k < 3 => state.swap(1, k),
                _ => {}
            }
        }
        state[2] += 100;
        state
    };
    for n in [1, 3, 8, 24] {
        let runs: String = [0, 1, 2, 3, 9]
            .map(|k| {
                let left = left(n, k);
                format!("//! run trial([1, 2, 3], {k}) => done result {{{left:?}}}\n")
            })
            .concat();
        done_and_accepted(&moves(n, "", &runs));
    }
    // One element is taken out between two of them.
    for n in [2, 8, 24] {
        stuck_and_rejected(
            &moves(
                n,
                "│ Δ s.pop(): item {x} │ empty\n",
                "//! run trial([1, 2, 3], 0) => stuck X7 E-Index\n",
            ),
            "X7 E-Index",
            u32::try_from(n + 5).unwrap(),
        );
    }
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

/// `n` changes to a row, each under a condition of its own: `odd` and
/// `even` in turn, where `@` is the position. `last` is under none.
fn changes(n: usize, odd: &str, even: &str, last: &str, directive: &str) -> String {
    let body: String = (1..=n)
        .map(|i| {
            let change = if i % 2 == 1 { odd } else { even };
            format!("│ ? b{i} → {}\n", change.replace('@', &i.to_string()))
        })
        .collect();
    format!(
        "struct row {{payload: [u8], count: u32, other: u32}}

control work(x: &~row{flags}) ■ done │ invalid
│ ? len(x.payload) ≠ 2 ∨ x.count > 1000 ∨ x.other > 1000 → ■ invalid
{body}│ {last}
│ ■ done
╵

pub control trial(v: [u8]{flags}) ■ result {{state: [u8], count: u32}} │ refused
│ ~s := row {{v, 3, 7}}
│ Δ work(~s{arguments}): done │ invalid → ■ refused
│ row {{payload, count, other}} := s
│ ? other ≠ 7 → ■ refused
│ ■ result {{payload, count}}
╵

//! run trial([77, 88]{given}) {directive}
",
        flags = flags(n),
        arguments = arguments(n),
        given = ", true".repeat(n),
    )
}

/// The values of a name do not agree on a component that some of the
/// changes write. What it is on each history is stated for the component
/// itself, so the bounds of a count are found without an equality of rows.
#[test]
fn a_component_that_changes_is_followed_by_itself_rc58() {
    const WRITE: &str = "x.payload[1] ← @";
    const MORE: &str = "x.count ← x.count + 1";
    const LESS: &str = "x.count ← ? x.count > 0 → x.count - 1 │ 0";
    const TOO_MANY: &str = "x.count ← x.count + 4294967295";
    for (n, odd, even, excess, end) in [
        (10, "x.count ← @", WRITE, TOO_MANY, "[77, 10], 10"),
        (10, "x.count ← x.other", WRITE, TOO_MANY, "[77, 10], 8"),
        (10, MORE, WRITE, TOO_MANY, "[77, 10], 9"),
        (6, MORE, MORE, TOO_MANY, "[77, 88], 10"),
        (8, LESS, WRITE, "x.count ← x.count - 1", "[77, 8], 1"),
    ] {
        let done = format!("=> done result {{{end}}}");
        done_and_accepted(&changes(n, odd, even, MORE, &done));
        let source = changes(n, odd, even, excess, "=> stuck X7 E-Arith");
        stuck_and_rejected(&source, "X7 E-Arith", u32::try_from(n + 5).unwrap());
    }
    // A vector that grows, and its length with it.
    let push = "x.payload.push(@)";
    let done = "=> done result {[77, 5, 1, 3, 5, 7, 9], 8}";
    done_and_accepted(&changes(10, push, MORE, "x.payload[1] ← 5", done));
    let source = changes(10, push, MORE, "x.payload[7] ← 5", "=> stuck X7 E-Index");
    stuck_and_rejected(&source, "X7 E-Index", 15);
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

/// `n` rows, each with a copy of the payload of the one before it whatever
/// the condition says. `first` is what the first condition gives.
fn copies(n: usize, first: &str, directive: &str) -> String {
    let rows: String = (1..=n)
        .map(|i| {
            let copy = format!("clone(x{}.payload)", i - 1);
            let chosen = if i == 1 { first } else { &copy };
            format!(
                "│ x{i} := ? b{i} → row {{{chosen}, {i}}} │ row {{{copy}, x{}.count}}\n",
                i - 1
            )
        })
        .collect();
    format!(
        "struct row {{payload: [u8], count: u32}}

pub control trial(v: [u8]{flags}) ■ result {{n: u8}} │ refused
│ ? len(v) ≠ 2 → ■ refused
│ x0 := row {{v, 0}}
{rows}│ ■ result {{x{n}.payload[1]}}
╵

//! run trial([77, 88]{given}) {directive}
",
        flags = flags(n),
        given = ", true".repeat(n),
    )
}

#[test]
fn a_chain_of_conditional_values_has_the_payload_of_the_first_rc58() {
    for n in [1, 16] {
        done_and_accepted(&copies(n, "clone(x0.payload)", "=> done result {88}"));
        let line = u32::try_from(n + 6).unwrap();
        let odd = copies(n, "[4]", "=> stuck X7 E-Index");
        stuck_and_rejected(&odd, "X7 E-Index", line);
    }
}

/// The report of a refusal says the length of a name, which is that of a
/// field of a name with two values.
#[test]
fn a_refusal_says_the_length_of_a_field_rc58() {
    let source = "\
struct row {payload: [u8], count: u32}

pub control trial(r: row, b: bool) ■ result {n: u8}
│ ~x := r
│ ? b → x.count ← 1
│ y: &[u8] := &x.payload
│ ■ result {y[0]}
╵
";
    let refused = check::check(&program(source)).expect_err("a refusal");
    assert_eq!(
        refused.to_string(),
        "trial:7: vector index may be out of bounds [P5] — on the entry history with b = false, len(y) = 0"
    );
}

/// The write to the last element speaks of the length that the vector had
/// before it, which a condition stands before.
#[test]
fn an_element_is_read_back_after_a_conditional_write_rc58() {
    let source = "\
pub control trial(v: [u8], b: bool) ■ result {n: u8} │ refused
│ ~x := v
│ ? len(x) ≠ 2 → ■ refused
│ ? b → x[0] ← 1
│ x[1] ← 9
│ ⊢ x[1] = 9
│ ■ result {x[1]}
╵

//! run trial([77, 88], true) => done result {9}
//! run trial([77, 88], false) => done result {9}
";
    done_and_accepted(source);
}

/// The write after a join speaks of the length that the vector had. Without
/// that length as every version of the vector has it, the first program takes
/// 2,000,000 nodes and the second 1,276,000.
#[test]
fn an_element_is_read_back_after_twelve_conditional_writes_rc58() {
    let trial = |last: &str| {
        let writes: String = (0..12)
            .map(|i| format!("│ ? f[{i}] → x[{}] ← {i}\n", i % 3))
            .collect();
        format!(
            "\
pub control trial(v: [u8], f: [bool]) ■ done {{n: u8}} │ refused
│ ~x := v
│ ? len(x) < 3 ∨ len(f) < 12 → ■ refused
{writes}{last}│ ⊢ x[1] = 9
│ ■ done {{x[1]}}
╵

//! run trial([1, 2, 3], [{}]) => done done {{9}}
",
            ["true"; 12].join(", ")
        )
    };
    done_and_accepted(&trial("│ x[1] ← 9\n"));
    done_and_accepted(&trial("│ e: &~u8 := ~x[1]\n│ e ← 9\n"));
}

/// A field that both branches of each conditional value keep is one term
/// through all of them. Without that the checker takes more than 200,000
/// nodes.
#[test]
fn a_field_is_read_through_forty_conditional_values_rc58() {
    let values: String = (0..40)
        .map(|i| format!("│ y{} := ? f[{i}] → mark {{{i}, y{i}.n}} │ y{i}\n", i + 1))
        .collect();
    let source = format!(
        "\
pub copy struct mark {{k: u8, n: u8}}

pub control trial(p: mark, f: [bool]) ■ done {{n: u8}} │ refused
│ ? p.n > 9 ∨ len(f) < 40 → ■ refused
│ y0 := p
{values}│ ⊢ y40.n ≤ 9
│ ■ done {{y40.n}}
╵

//! run trial(mark {{1, 7}}, [{}]) => done done {{7}}
",
        ["true"; 40].join(", ")
    );
    done_and_accepted(&source);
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
    let proved = accepted(source, &script::check(source), &load(source));
    assert!(proved > 0, "no reading took another term");
    // Without the contract there is a run without `m`.
    let source = source.replace("x ≥ 1 ∧ len(y)", "len(y)").replace(
        "c(1, [1, 2, 3]) => done some {3}",
        "c(0, [1, 2, 3]) => stuck X2 E-Var",
    );
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.stuck.len(), 1);
    let refused = check::check(&load(&source)).expect_err("a refusal");
    assert_eq!((refused.clause, refused.line), ("O2", 4), "{refused}");
}

/// The readings of a program that the checker accepts, each proved.
fn proved(name: &str, program: &Program) -> usize {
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
