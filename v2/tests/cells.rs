//! Cells (the author's choice of 14 December 2026 for the port of phase 8,
//! `docs/v2/sharing-proposal.md` section 3.1): `cell⟨τ⟩` holds one value of
//! `τ`, and an opening `&~open(p)` is an exclusive borrow of it, made
//! through any borrow of the cell ([E-Cell], [E-Open], [B6], section 6.1,
//! [C1], [W16] of the core), in the core text, Rails, the oracle and the
//! erased semantics. The checker's rules for a cell are held in
//! `cell_rules.rs`. Compiled code does not have cells yet: it refuses a
//! declaration that uses one, by a named error.

use std::collections::{BTreeMap, BTreeSet};

use villanelle_v2::oracle::{RuntimePlace, RuntimeStep};
use villanelle_v2::{check, codegen, script, surface, text};

const CLAUSES: &str = include_str!("cells/e_cell.core");
const RAILS: &str = include_str!("cells/cells.rails");

/// What ended the borrow of each control of the clause file that has a
/// run stuck by [B1]. `OTHERWISE_STUCK` has the four that are stuck by
/// another rule.
const ENDED_BY: &[(&str, &str)] = &[
    (
        "assigned_under",
        "an assignment to its place ended it ([B2], [B4])",
    ),
    (
        "borrowed_and_owned",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "captured_under",
        "another opening of its cell ended it ([B6])",
    ),
    // The cell of the iteration before, whose scope the restart ended.
    (
        "goes_round_with_a_cell",
        "the scope of what it refers to ended ([B4])",
    ),
    (
        "grown_under",
        "a change of shape of its collection ended it ([B2], [B5])",
    ),
    (
        "inner_and_outer",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "lent_exclusively_under",
        "an exclusive borrow of its place ended it ([B2], [B3])",
    ),
    // The opening of `bump`, which the caller's does not outlive.
    ("lent_under", "another opening of its cell ended it ([B6])"),
    ("member", "another opening of its cell ended it ([B6])"),
    (
        "moved_under",
        "a move of what it refers to ended it ([B2], [B4])",
    ),
    (
        "opened_through_dead",
        "an assignment to its place ended it ([B2], [B4])",
    ),
    // The exclusive borrow of the cell, which the opening read under.
    (
        "opened_under_exclusive",
        "a read of its place ended it, an exclusive borrow ([B2])",
    ),
    (
        "outer_ends_inner",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "passed_on_under",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "read_ends_exclusive",
        "a shared borrow of its place ended it, an exclusive borrow ([B2], [B3])",
    ),
    ("run_under", "another opening of its cell ended it ([B6])"),
    (
        "second_ends_first",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "second_ends_what_the_first_lent",
        "another opening of its cell ended it ([B6])",
    ),
    ("seen_under", "another opening of its cell ended it ([B6])"),
    (
        "sliced_under",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "spawned_under",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "taken_under",
        "a move of what it refers to ended it ([B2], [B4])",
    ),
    // The borrow that `leaks` gave of the contents of the caller's cell.
    (
        "takes_a_leak",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "two_elements",
        "another opening of its cell ended it ([B6])",
    ),
    ("two_ways", "another opening of its cell ended it ([B6])"),
    (
        "waits_for_a_member",
        "another opening of its cell ended it ([B6])",
    ),
    (
        "waits_in_a_control",
        "another opening of its cell ended it ([B6])",
    ),
    // The shared borrow of the struct, through which the cell was reached.
    (
        "written_beside",
        "an assignment to its place ended it ([B2], [B4])",
    ),
];

/// The controls of the clause file that are stuck by another rule than
/// [B1]: a cell that holds an open resource left at the end of its scope
/// or dropped as a temporary, and a name used after `cell` or `contents`
/// consumed it.
const OTHERWISE_STUCK: &[(&str, &str)] = &[
    ("consumed", "X2 E-Var"),
    ("kept", "X5 E-Scope"),
    ("read_and_dropped", "X5 E-Temp"),
    ("taken_twice", "X2 E-Var"),
];

#[test]
fn an_opening_borrows_the_contents_of_a_cell_e_cell_e_open_b6() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 63);
    // Every run that is not stuck ends in the erased semantics as in the
    // oracle: a cell is its value there, and an opening a borrow of it.
    assert_eq!(report.compared, 31);
    assert_eq!(ENDED_BY.len(), 28);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(stuck, ["X2 E-Var", "X4 B1", "X5 E-Scope", "X5 E-Temp"]);
    let expected: BTreeMap<String, BTreeSet<String>> = ENDED_BY
        .iter()
        .map(|(control, _)| (*control, "X4 B1"))
        .chain(OTHERWISE_STUCK.iter().copied())
        .map(|(control, stuck)| (control.to_string(), BTreeSet::from([stuck.to_string()])))
        .collect();
    assert_eq!(expected.len(), ENDED_BY.len() + OTHERWISE_STUCK.len());
    assert_eq!(report.stuck_in, expected);
    for (control, ended_by) in ENDED_BY {
        let said = &report.stuck_details[*control];
        assert!(
            said.iter().all(|detail| detail.contains(ended_by)) && !said.is_empty(),
            "{control}: {said:?}"
        );
    }
    assert_eq!(
        report.rules.get("E-Open"),
        Some(&RULES.0),
        "{:?}",
        report.rules
    );
    assert_eq!(
        report.rules.get("E-Cell"),
        Some(&RULES.1),
        "{:?}",
        report.rules
    );
    assert_eq!(report.rules.get("B6"), Some(&RULES.0), "{:?}", report.rules);
}

/// The openings made in the runs of the clause file, and the cells made or
/// consumed in them, counted by hand from the file: [E-Open] and [B6]
/// count the first, and [E-Cell] the second. The opening through a dead
/// borrow is not made, the function that makes a cell is no step of a
/// run, and a `contents` whose cell is not available is not counted. The
/// 38 runs that the file had before the checker's rules make (62, 59), and
/// the 25 runs added with them 55 openings and 38 cells more.
const RULES: (u64, u64) = (117, 97);

#[test]
fn the_core_text_of_a_cell_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    for written in [
        "common : cell⟨queue⟩ := cell(queue {[], 0})",
        "q : &~queue := &~open(common)",
        "Δ push(&~open(common), 3)",
        "■ ok {contents(▾common)}",
        "async control member(common : &cell⟨[u32]⟩, id : u32, hold : bool)",
        "far : box⟨cell⟨u32⟩⟩ := box(cell(1))",
    ] {
        assert!(first.contains(written), "{written}\n{first}");
    }
}

/// The contents of a cell are a place of their own (section 6.1 of the
/// core): they do not lie within the cell, and overlap it nowhere, but a
/// write to a place reaches the contents of every cell in it ([B6]).
#[test]
fn the_contents_of_a_cell_lie_outside_its_place_6_1() {
    let cell = RuntimePlace::root(3, 1).with_step(RuntimeStep::Field(0));
    let contents = cell.with_step(RuntimeStep::Contents);
    let inside = contents.with_step(RuntimeStep::Field(2));
    let deeper = inside.with_step(RuntimeStep::Contents);
    let around = RuntimePlace::root(3, 1);
    let beside = RuntimePlace::root(3, 1).with_step(RuntimeStep::Field(1));
    // Within and overlap stop at the cell.
    for outer in [&around, &cell] {
        for inner in [&contents, &inside, &deeper] {
            assert!(!outer.contains(inner) && !inner.contains(outer));
            assert!(!outer.overlaps(inner) && !inner.overlaps(outer));
            assert!(outer.reaches(inner) && !inner.reaches(outer));
        }
    }
    // The contents are a place like any other within themselves, as far
    // as the next cell.
    assert!(contents.contains(&contents) && contents.contains(&inside));
    assert!(contents.overlaps(&inside) && inside.overlaps(&contents));
    assert!(!contents.contains(&deeper) && !inside.contains(&deeper));
    assert!(contents.reaches(&deeper) && inside.reaches(&deeper));
    assert!(deeper.contains(&deeper));
    // A place beside the cell reaches nothing of it.
    for other in [&cell, &contents, &inside, &deeper] {
        assert!(!beside.reaches(other) && !other.reaches(&beside));
        assert!(!beside.overlaps(other));
    }
    // A range of cells reaches the contents of the cells in it, and of no
    // other.
    let cells = RuntimePlace::root(3, 2);
    let some = cells.range(1, 3);
    let of = |index: usize| cells.element(index).with_step(RuntimeStep::Contents);
    assert!(some.reaches(&of(1)) && some.reaches(&of(2)));
    assert!(!some.reaches(&of(0)) && !some.reaches(&of(3)));
    assert!(!some.contains(&of(1)) && !some.overlaps(&of(1)));
    assert!(of(1).contains(&of(1)) && !of(1).overlaps(&of(2)));
}

/// Compiled code finds a use of a cell wherever it stands: in the type of
/// a parameter, a payload field, a local or a field of a struct at any
/// depth, and in an expression of a statement where no name has such a
/// type, and names the first declaration that has one. The checker accepts
/// each of these programs, and the oracle runs it.
#[test]
fn compiled_code_finds_a_cell_in_a_signature_a_type_and_an_expression() {
    let plain = "control plain(x : u32) ■ { ok {y : u32} }\n⊤ ▷ ■ ok {x}\n";
    let checked_and_run = |source: &str| {
        let report = script::check(source);
        assert!(
            report.failures.is_empty() && report.stuck.is_empty(),
            "{:?}\n{source}",
            report.failures
        );
        assert_eq!((report.runs, report.compared), (1, 1), "{source}");
        let program =
            villanelle_v2::load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
        check::check(&program)
            .unwrap_or_else(|error| panic!("{error}\n{source}"))
            .revalidate()
            .unwrap_or_else(|error| panic!("the kernel rejected {error}\n{source}"));
        program
    };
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
        let program = checked_and_run(&format!("{plain}{uses}//! run {run}\n"));
        // Compiled code names the declaration it refuses the program for.
        let refused = codegen::emit_llvm(&program, 64).expect_err("no code for a cell");
        assert!(
            refused.contains("cells are not compiled yet") && refused.contains(name),
            "{name}: {refused}"
        );
    }
    // A function that uses a cell is found too. The first has a cell in
    // the type of its result alone, the second in the type of a parameter
    // alone; a function builds a cell only into its result, so none uses
    // one in its body alone.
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
        let program = checked_and_run(&format!(
            "{function}{made}control c() ■ {{ ok {{x : u32}} }}\n{body}//! run c() => done ok {{4}}\n"
        ));
        let refused = codegen::emit_llvm(&program, 64).expect_err("no code for a cell");
        assert!(
            refused.contains(&format!("the function `{name}`")),
            "{refused}"
        );
    }
    // A named boundary: by a parameter, in its body and in its contingency.
    // The control that runs it uses no cell where the boundary takes none.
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
        let program = checked_and_run(&format!(
            "boundary guarded({parameters}) {{\n{body}⊤ ▷ terminate\n}} contingency(m : string) {{\n\
             {contingency}⊤ ▷ terminate\n}}\n\
             control runs() ■ {{ ok }} faults\n{held}⊤ ▷ supervise guarded({arguments})\n⊤ ▷ ■ ok\n\
             //! run runs() => done ok\n"
        ));
        let refused = codegen::emit_llvm(&program, 64).expect_err("no code for a cell");
        assert!(refused.contains("the boundary `guarded`"), "{refused}");
    }
    // The program that uses none compiles as before.
    let program = checked_and_run(&format!("{plain}//! run plain(3) => done ok {{3}}\n"));
    codegen::emit_llvm(&program, 64).unwrap_or_else(|error| panic!("{error}"));
}

/// Compiled code refuses the clause file and the Rails file whole, in a
/// module and in the harness of the runs.
#[test]
fn compiled_code_refuses_a_program_with_a_cell_by_name() {
    for program in [
        villanelle_v2::load(CLAUSES).expect("resolves"),
        villanelle_v2::load_surface(RAILS).unwrap_or_else(|error| panic!("{error}")),
    ] {
        for bits in [32, 64] {
            let refused = codegen::emit_llvm(&program, bits).expect_err("no code for a cell");
            assert!(
                refused.starts_with("cells are not compiled yet"),
                "{refused}"
            );
            let refused = codegen::emit_native_harness_llvm(&program, &[], bits)
                .expect_err("no code for a cell");
            assert!(
                refused.starts_with("cells are not compiled yet"),
                "{refused}"
            );
        }
        assert!(codegen::cells_not_compiled(&program).is_err());
    }
    // `vn2 emit-c` writes no header for such a program, and writes one for
    // a program that uses no cell.
    let directory = std::env::temp_dir().join(format!("vn2-cells-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(directory.join("cells.core"), CLAUSES).expect("written");
    std::fs::write(
        directory.join("plain.core"),
        "control plain(x : u32) ■ { ok {y : u32} }\n⊤ ▷ ■ ok {x}\n",
    )
    .expect("written");
    let emit = |file: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_vn2"))
            .args(["emit-c", file])
            .current_dir(&directory)
            .output()
            .expect("vn2 runs")
    };
    let refused = emit("cells.core");
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("cells are not compiled yet: the function `wrapped` uses a cell"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    let written = emit("plain.core");
    assert!(written.status.success());
    assert!(String::from_utf8_lossy(&written.stdout).contains("plain"));
    std::fs::remove_dir_all(&directory).expect("removed");
}

#[test]
fn cells_in_rails_read_and_run_as_the_core() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (4, 4));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    // The formatter keeps the file as it is written.
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    for written in [
        "k := cell([1, 2, 3, 4])",
        "Δ count_in(k): counted {before}",
        "Δ trim_to(~open(k), 2): done {cut}",
        "~v := contents(k)",
        "q: &~queue := ~open(common)",
        "common: cell<queue> := cell(queue {[], 0})",
        "spawn connection(common, 1) into connections",
        "q: queue := contents(common)",
        "struct counted<t> {inside: cell<t>, opened: cell<u32>}",
        "slot: &~[t] := ~open(holder.inside)",
    ] {
        assert!(RAILS.contains(written), "{written}");
    }
}

/// What is refused where a program is read, by its clause and its words.
const REFUSED: &[(&str, &str, &str)] = &[
    (
        "C1",
        "a cell is opened by an exclusive borrow",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &u32 := &open(k)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "the contents of a cell stand only in an opening",
        "control c() ■ { out {x : u32} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {open(k)}",
    ),
    (
        "C1",
        "the contents of a cell stand only in an opening",
        "control c() ■ { out {x : u32} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {open(k) + 1}",
    ),
    (
        "C1",
        "a cell is opened by an exclusive borrow",
        "function f(x : &u32) : u32 := x\ncontrol c() ■ { out {x : u32} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {f(open(k))}",
    ),
    (
        "C1",
        "`open` takes a cell, and this place has the type u32",
        "control c() ■ { out }\n⊤ ▷ ~k : u32 := 1\n⊤ ▷ q : &~u32 := &~open(k)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "`open` takes one place",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &~u32 := &~open(k, k)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "expected a place",
        "control c() ■ { out }\n⊤ ▷ q : &~u32 := &~open(cell(1))\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "borrowed place has type u32, and u64 is expected",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &~u64 := &~open(k)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "`cell(…)` stands where u32 is expected",
        "control c() ■ { out }\n⊤ ▷ k : u32 := cell(1)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "`cell` takes one value",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1, 2)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "cell⟨u64⟩ is expected",
        "control c() ■ { out {x : u64} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {contents(▾k)}",
    ),
    // An opening is no place: a cell within the contents of a cell is
    // opened through a name that holds the outer opening.
    (
        "C1",
        "expected a place",
        "struct s {inner : cell⟨u32⟩}\ncontrol c() ■ { out }\n⊤ ▷ k : cell⟨s⟩ := cell(s {cell(1)})\n⊤ ▷ q : &~u32 := &~open(open(k).inner)\n⊤ ▷ ■ out",
    ),
    // No site records which branch of a conditional consumed its cell.
    (
        "C1",
        "a branch of a conditional of type [u32] names a place or moves a name",
        "control c(t : bool) ■ { out {x : [u32]} }\n⊤ ▷ a : cell⟨[u32]⟩ := cell([1])\n⊤ ▷ b : cell⟨[u32]⟩ := cell([2])\n⊤ ▷ ■ out {? t → contents(▾a) │ contents(▾b)}",
    ),
    (
        "C1",
        "a branch of a conditional of type cell⟨[u32]⟩ names a place or moves a name",
        "control c(t : bool) ■ { out {x : cell⟨[u32]⟩} }\n⊤ ▷ a : [u32] := [1]\n⊤ ▷ b : [u32] := [2]\n⊤ ▷ ■ out {? t → cell(▾a) │ cell(▾b)}",
    ),
    // A callable parameter of the name is called, so `open(k)` is no place.
    (
        "C1",
        "expected a place",
        "control c(open : (u32) → u32) ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &~u32 := &~open(k)\n⊤ ▷ ■ out",
    ),
    // A cell is not what it holds: neither stands for the other.
    (
        "C1",
        "cell⟨u32⟩",
        "control c() ■ { out {x : u32} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {▾k}",
    ),
    (
        "C1",
        "u32",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := 1\n⊤ ▷ ■ out",
    ),
    // The contents are read through an opening and in no other way: no
    // field, no comparison, no copy and no formula reads through the cell.
    (
        "C1",
        "",
        "struct s {n : u32}\ncontrol c() ■ { out {x : u32} }\n⊤ ▷ k : cell⟨s⟩ := cell(s {1})\n⊤ ▷ ■ out {k.n}",
    ),
    (
        "C1",
        "",
        "control c() ■ { out {x : bool} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ j : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {k = j}",
    ),
    (
        "C1",
        "cannot be cloned",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ j : cell⟨u32⟩ := clone(k)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "cannot be cloned",
        "struct s {k : cell⟨u32⟩}\ncontrol c() ■ { out }\n⊤ ▷ a : s := s {cell(1)}\n⊤ ▷ b : s := clone(a)\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "stands in no formula",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ⊢ contents(k) = 1\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "stands in no formula",
        "control c(k : cell⟨u32⟩) ⊢ contents(k) = 1 ■ { out {j : cell⟨u32⟩} }\n⊤ ▷ ■ out {▾k}",
    ),
    (
        "C1",
        "the contents of a cell stand only in an opening",
        "control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ⊢ open(k) = 1\n⊤ ▷ ■ out",
    ),
    // A lambda reads what it captures, as a function its arguments.
    (
        "W5a",
        "`contents(…)` consumes a cell",
        "control apply(f : (u32) → u32, x : u32) ■ { out {n : u32} }\n⊤ ▷ ■ out {f(x)}\ncontrol c() ■ { out {n : u32} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ a : Δ apply(x ↦ x + contents(k), 4) ▸ out {n}\n⊤ ▷ ■ out {n}",
    ),
    // A function reads what it is given, and `contents` consumes.
    (
        "W5a",
        "`contents(…)` consumes a cell",
        "function f(k : &cell⟨u32⟩) : u32 := contents(k)\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    // No borrow and no view is kept in a cell.
    (
        "W6",
        "borrow types `&τ` and `&~τ` may not occur inside another type",
        "control c(k : cell⟨&u32⟩) ■ { out }\n⊤ ▷ ■ out",
    ),
    // A cell is never `copy`, and holds its contents in no storage of its
    // own.
    (
        "T1",
        "",
        "copy struct s {k : cell⟨u32⟩}\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "T1",
        "contains itself by value",
        "struct s {k : cell⟨s⟩}\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    // No key of a map holds a cell: an opening would change a key where the
    // map keeps it. In a struct declared before the one that holds the cell
    // too.
    (
        "W16",
        "the key type cell⟨u32⟩ of a map holds a cell",
        "control c() ■ { out }\n⊤ ▷ m : cell⟨u32⟩ ⇀ u32 := ∅\n⊤ ▷ ■ out",
    ),
    (
        "W16",
        "the key type [cell⟨u32⟩] of a map holds a cell",
        "control c(m : &[[cell⟨u32⟩] ⇀ u32]) ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W16",
        "the key type b of a map holds a cell",
        "struct a {m : b ⇀ u32}\nstruct b {k : cell⟨u32⟩}\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W16",
        "the key type b of a map holds a cell",
        "variant a {one {m : [b ⇀ u32]}}\nvariant b {two {k : cell⟨u32⟩}}\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    // No signature of an extern control holds a cell.
    (
        "W16",
        "the parameter `k` of the extern control `host`",
        "extern control host(k : &cell⟨u32⟩) ■ { done }\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W16",
        "the parameter `k` of the extern control `host`",
        "struct s {inside : [cell⟨u32⟩]}\nextern control host(k : &~s) ■ { done }\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W16",
        "the payload field `k` of the extern control `host`",
        "extern control host() ■ { done {k : cell⟨u32⟩} }\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W16",
        "the parameter `k` of the extern control `wait`",
        "extern async control wait(k : box⟨cell⟨u32⟩⟩) ■ { done }\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    // A move mark stands on what is consumed, and a function reads.
    (
        "O3",
        "a move mark stands on an expression that is read",
        "function f(x : &[u32]) : usize := len(x)\ncontrol c() ■ { out {n : usize} }\n⊤ ▷ xs : [u32] := [1]\n⊤ ▷ ■ out {f(▾xs)}",
    ),
    (
        "O3",
        "a move mark stands on an expression that is read",
        "control c() ■ { out {x : u32} }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ ■ out {contents(▾k) + contents(▾k) + len(▾k)}",
    ),
    // A cell that is no place is consumed wherever it stands: nothing
    // reads one but an opening and a parameter that borrows, and the
    // argument for that is a place. So no function leaves a cell that it
    // makes unconsumed, of an empty vector of a resource either.
    (
        "C1",
        "for a parameter of type &cell⟨[handle]⟩ is a place",
        "extern resource handle\nfunction probe(c : &cell⟨[handle]⟩) : u32 := 1\nfunction f(x : u32) : u32 := x + probe(cell([]))\ncontrol c() ■ { out {x : u32} }\n⊤ ▷ ■ out {f(1)}",
    ),
];

#[test]
fn each_misuse_of_a_cell_is_refused_where_the_program_is_read() {
    let mut failures = Vec::new();
    for (clause, message, source) in REFUSED {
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
    // In Rails an opening is marked as every exclusive borrow is, and bound
    // with its borrow type; a shared one is refused as in the core.
    for (message, source) in [
        (
            "an `&~` borrow argument must be marked with `~`",
            "control c() ■ out\n│ k: cell<u32> := cell(1)\n│ q: &~u32 := open(k)\n│ ■ out\n╵\n",
        ),
        (
            "`~` requires an `&~` borrow type annotation on a bind",
            "control c() ■ out\n│ k: cell<u32> := cell(1)\n│ q := ~open(k)\n│ ■ out\n╵\n",
        ),
        (
            "a cell is opened by an exclusive borrow",
            "control c() ■ out\n│ k: cell<u32> := cell(1)\n│ q: &u32 := &open(k)\n│ ■ out\n╵\n",
        ),
        (
            "`▾` is only written when moving a value whose type holds an obligation",
            "control c() ■ out {x: u32}\n│ k: cell<u32> := cell(1)\n│ ■ out {contents(▾k)}\n╵\n",
        ),
        (
            "moving a value whose type holds an obligation requires the move mark `▾`",
            "extern resource handle\nextern control release(h: handle) ■ done\n\
             control c(h: handle) ■ out\n│ k: cell<handle> := cell(▾h)\n│ Δ release(contents(k)): done\n│ ■ out\n╵\n",
        ),
    ] {
        match villanelle_v2::load_surface(source) {
            Err(error) if error.contains(message) => {}
            other => failures.push(format!("{other:?}, `{message}` expected:\n{source}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `cell`, `open` and `contents` are no reserved names. A program that
/// declares a function of one of them calls it, a callable parameter of
/// the name is called, and a local, a struct and a control may have it.
#[test]
fn a_declared_function_of_the_name_of_a_form_is_called() {
    let source = "struct cell {open : u32}\n\
        function open(n : u32) : u32 := n +% 1\n\
        function contents(c : &cell) : u32 := c.open\n\
        control apply(cell : (u32) → u32, x : u32) ■ { out {n : u32} }\n⊤ ▷ ■ out {cell(x)}\n\
        control c() ■ { out {n : u32, m : u32, k : u32} }\n\
        ⊤ ▷ contents : cell := cell {7}\n\
        ⊤ ▷ a : Δ apply(open, 4) ▸ out {n}\n\
        ⊤ ▷ ■ out {open(4), contents(contents), n}\n\
        //! run c() => done out {5, 7, 5}\n";
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let program = villanelle_v2::load(source).expect("resolves");
    check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    // Where a function has the name, the form of the cell is not read.
    let hidden = "function open(n : u32) : u32 := n +% 1\n\
        control c() ■ { out }\n⊤ ▷ k : cell⟨u32⟩ := cell(1)\n⊤ ▷ q : &~u32 := &~open(k)\n⊤ ▷ ■ out\n";
    let error = villanelle_v2::load(hidden).expect_err("the function hides the opening");
    assert!(error.contains("expected a place"), "{error}");
    // A control is called by a decision and in no expression, so a control
    // of the name hides no form.
    let beside = "control open(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 1}\n\
        control cell(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 2}\n\
        control contents(n : u32) ■ { done {m : u32} }\n⊤ ▷ ■ done {n +% 3}\n\
        control c() ■ { out {a : u32, b : u32, c : u32, d : u32} }\n\
        ⊤ ▷ k : cell⟨u32⟩ := cell(1)\n\
        ⊤ ▷ q : &~u32 := &~open(k)\n\
        ⊤ ▷ x : Δ open(q) ▸ done {a}\n\
        ⊤ ▷ y : Δ cell(q) ▸ done {b}\n\
        ⊤ ▷ z : Δ contents(q) ▸ done {c}\n\
        ⊤ ▷ ■ out {a, b, c, contents(▾k)}\n\
        //! run c() => done out {2, 3, 4, 1}\n";
    let report = script::check(beside);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
}

/// In Rails as in the core: a declared function of the name of a form is
/// called, a generic one too, and a control of the name is called where
/// Rails calls a control, by a decision and by the bind whose whole value
/// it is ([U6]). Anywhere else the form is read, with its marks ([U11]).
#[test]
fn in_rails_a_control_of_the_name_of_a_form_is_called_by_a_bind_alone() {
    let controls = "extern resource handle\n\
        extern control release(h: handle) ■ done\n\n\
        control open(n: u32) ■ done {m: u32}\n│ ■ done {n +% 1}\n╵\n\n\
        control cell(n: u32) ■ done {m: u32}\n│ ■ done {n +% 2}\n╵\n\n\
        control contents(n: u32) ■ done {m: u32}\n│ ■ done {n +% 3}\n╵\n\n";
    let source = format!(
        "{controls}control made() ■ ok {{k: cell<u32>}}\n│ ■ ok {{cell(7)}}\n╵\n\n\
         control c() ■ out {{a: u32, b: u32, c: u32, d: u32, e: u32}}\n\
         │ a: u32 := open(4)\n\
         │ b: u32 := cell(4)\n\
         │ c: u32 := contents(4)\n\
         │ Δ made(): ok {{k}}\n\
         │ q: &~u32 := ~open(k)\n\
         │ q ← q + 1\n\
         │ Δ open(q): done {{d}}\n\
         │ ■ out {{a, b, c, d, contents(k)}}\n╵\n\n\
         //! run c() => done out {{5, 6, 7, 9, 8}}\n"
    );
    let report = script::check_surface(&source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    // The marks of the form are asked for beside a control of its name.
    for (signature, statement, marked) in [
        (
            "c(k: cell<handle>) ■ out",
            "Δ release(contents(k)): done\n│ ■ out",
            "contents(▾k)",
        ),
        (
            "c(h: handle) ■ out {k: cell<handle>}",
            "■ out {cell(h)}",
            "cell(▾h)",
        ),
    ] {
        let unmarked = format!("{controls}control {signature}\n│ {statement}\n╵\n");
        let error = villanelle_v2::load_surface(&unmarked).expect_err("an obligation is moved");
        assert!(
            error.contains(
                "moving a value whose type holds an obligation requires the move mark `▾`"
            ),
            "{error}"
        );
        let unmarked_form = marked.replace('▾', "");
        assert!(unmarked.contains(&unmarked_form), "{unmarked}");
        villanelle_v2::load_surface(&unmarked.replace(&unmarked_form, marked))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    // A function and a callable parameter named `contents` are called, and
    // what they give has the type of their result: a bind with no written
    // type takes it, and the vector is pushed to.
    let held = "struct held {n: u32}\n\n";
    for (declared, parameter, given) in [
        ("function contents(x: &held): [u32] := [x.n]\n\n", "", ""),
        (
            "function listed(x: &held): [u32] := [x.n]\n\n",
            "contents: &held → [u32], ",
            "listed, ",
        ),
    ] {
        let source = format!(
            "{held}{declared}control c({parameter}k: held) ■ out {{v: [u32]}}\n\
             │ ~v := contents(k)\n│ v.push(2)\n│ ■ out {{v}}\n╵\n\n\
             control d() ■ out {{v: [u32]}}\n│ forward c({given}held {{1}})\n╵\n\n\
             //! run d() => done out {{[1, 2]}}\n"
        );
        let report = script::check_surface(&source);
        assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
        assert_eq!((report.runs, report.compared), (1, 1), "{source}");
    }
    // Generic functions of the names are called, and one named `open`
    // hides the opening.
    let generic = "function cell<t>(x: &[t]): usize := len(x)\n\
        function contents<t>(x: &[t]): usize := len(x) + 1\n\n\
        control c() ■ out {a: usize, b: usize}\n│ xs: [u32] := [4, 5]\n\
        │ ■ out {cell(xs), contents(xs)}\n╵\n\n\
        //! run c() => done out {2, 3}\n";
    let report = script::check_surface(generic);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let hidden = "function open<t>(x: &[t]): usize := len(x)\n\n\
        control c() ■ out\n│ k: cell<u32> := cell(1)\n│ q: &~u32 := ~open(k)\n│ ■ out\n╵\n";
    let error = villanelle_v2::load_surface(hidden).expect_err("the function hides the opening");
    assert!(error.contains("expected a place"), "{error}");
}

/// No trait is implemented for a type that holds a cell, and no associated
/// type of an implementation holds one ([W16]): generic code holds a
/// control of a trait to be a function of what it is given. The same
/// implementation beside a cell that it does not reach is taken.
#[test]
fn no_trait_is_implemented_for_a_type_that_holds_a_cell_w16() {
    let program = |row: &str, rule: &str, target: &str| {
        format!(
            "trait comparator\n│ type item\n\
             │ control compare(rule: &self, left: &item, right: &item) ■ before │ equal │ after\n╵\n\n\
             struct row {{{row}}}\n{rule}\n\n\
             implement comparator for {target}\n│ type item := row\n\
             │ control compare(rule: &{target}, a: &row, b: &row) ■ before │ equal │ after\n\
             │ │ ? a.rank < b.rank → ■ before\n│ │ ? a.rank = b.rank → ■ equal\n│ │ ■ after\n│ ╵\n╵\n\n\
             control c() ■ out {{k: cell<row>}}\n│ ■ out {{cell(row {{1}})}}\n╵\n"
        )
    };
    let plain = "struct by_rank {descending: bool}";
    villanelle_v2::load_surface(&program("rank: u8", plain, "by_rank"))
        .unwrap_or_else(|error| panic!("{error}"));
    for (row, rule, target, message) in [
        (
            "rank: u8, seen: cell<u32>",
            plain,
            "by_rank",
            "the associated type `item` of an implementation is `row`, which holds a cell",
        ),
        (
            "rank: u8",
            "struct by_rank {calls: [cell<u32>]}",
            "by_rank",
            "`comparator` is implemented for `by_rank`, which holds a cell",
        ),
        (
            "rank: u8",
            "struct counting<t> {calls: t}",
            "counting<cell<u32>>",
            "`comparator` is implemented for `counting<cell<u32>>`, which holds a cell",
        ),
        (
            "rank: u8",
            "struct inner {calls: u32 ⇀ cell<u32>}\nvariant by_rank: plain │ counted {i: inner}",
            "by_rank",
            "`comparator` is implemented for `by_rank`, which holds a cell",
        ),
    ] {
        let source = program(row, rule, target).replace("row {1}", "row {1, cell(0)}");
        let source = if row.contains("cell") {
            source
        } else {
            source.replace("row {1, cell(0)}", "row {1}")
        };
        match villanelle_v2::load_surface(&source) {
            Err(error) if error.contains(message) && error.contains("[W16]") => {}
            other => panic!("{other:?}, `{message}` expected:\n{source}"),
        }
    }
    // Nor does the signature of a control of a trait hold a cell, in a
    // parameter or in a payload, of an outcome that it names too: such a
    // control could open the cell, and generic code decides it as a
    // function of the values it is given. The trait is refused where it
    // is read, whether or not anything implements or uses it.
    let watcher = |declared: &str, parameter: &str, contract: &str| {
        format!(
            "{declared}trait watcher\n│ control peek(with: &self{parameter}) ■ {contract}\n╵\n\n\
             control c() ■ out\n│ ■ out\n╵\n"
        )
    };
    let seen = "outcome seen\n├ zero {k: [cell<u32>]}\n└ other\n\n";
    let holder = "struct holder {inside: u32 ⇀ cell<u32>}\n\n";
    villanelle_v2::load_surface(&watcher("", ", c: &u32", "zero {k: [u32]} │ other"))
        .unwrap_or_else(|error| panic!("{error}"));
    villanelle_v2::load_surface(&watcher(&seen.replace("cell<u32>", "u32"), "", "…seen"))
        .unwrap_or_else(|error| panic!("{error}"));
    for (declared, parameter, contract, message) in [
        (
            "",
            ", c: &cell<u32>",
            "zero │ other",
            "the parameter `c` of the control `peek` of the trait `watcher` has the type `&cell<u32>`, which holds a cell: a control of a trait opens no cell",
        ),
        (
            holder,
            ", c: &~holder",
            "zero │ other",
            "the parameter `c` of the control `peek` of the trait `watcher` has the type `&~holder`, which holds a cell",
        ),
        (
            "",
            "",
            "zero {k: cell<u32>} │ other",
            "the payload field `k` of the control `peek` of the trait `watcher` has the type `cell<u32>`, which holds a cell",
        ),
        (
            seen,
            "",
            "…seen",
            "the payload field `k` of the control `peek` of the trait `watcher` has the type `[cell<u32>]`, which holds a cell",
        ),
    ] {
        let source = watcher(declared, parameter, contract);
        match villanelle_v2::load_surface(&source) {
            Err(error) if error.contains(message) && error.contains("[W16]") => {}
            other => panic!("{other:?}, `{message}` expected:\n{source}"),
        }
    }
}
