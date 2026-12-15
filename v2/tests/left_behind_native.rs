//! What a compiled run leaves behind the borrows among the arguments of
//! its entry (core, sections 6.11 and 8; review RG21; oracle section
//! 16.225). The native harness writes a `LEFT` line after the end of a run
//! that ends `done` or `faulted`, with what stands in each place that the
//! run was lent, and a run that is held to a list
//! (`NativeRunSpec::leaves`) and leaves another ends `Undefined`. The
//! oracle's and the erased semantics' runs of the same file are in
//! `left_behind.rs`.

use villanelle_v2::codegen::{
    NativeRunSpec, emit_native_harness_llvm, run_native_batch, run_native_counted, run_native_ir,
};
use villanelle_v2::oracle::{Value, list};
use villanelle_v2::{erased, fuzz, script};

const LEFT: &str = include_str!("slice3/e_left_behind.core");

/// A view that is itself borrowed, beside the same view given by value:
/// `walk` is lent one place, which holds the view with what its borrows
/// refer to, and `steps` is lent one place for each borrow of the view.
/// `deep` is given a view within a view, and `pair` two views: the places
/// are those of the borrows in the order written.
const VIEWS: &str = r#"
view struct cursor {items : &~[u32], at : &~usize}
view struct outer {inner : cursor, n : &~u32}

control walk(c : &~cursor)
    ⊢ c.at < 1000
    ■ { ok {} }
    ⊤ ▷ a : Δ push(&~c.items, 7) ▸ done {}
    ⊤ ▷ c.at ← c.at + 1
    ⊤ ▷ ■ ok {}

control steps(c : cursor)
    ⊢ c.at < 1000
    ■ { ok {} }
    ⊤ ▷ a : Δ push(&~c.items, 7) ▸ done {}
    ⊤ ▷ c.at ← c.at + 1
    ⊤ ▷ ■ ok {}

control deep(o : outer)
    ⊢ o.inner.at < 1000 ∧ o.n < 1000
    ■ { ok {} }
    ⊤ ▷ a : Δ push(&~o.inner.items, 7) ▸ done {}
    ⊤ ▷ o.inner.at ← o.inner.at + 1
    ⊤ ▷ o.n ← o.n + 2
    ⊤ ▷ ■ ok {}

control pair(a : cursor, b : cursor)
    ⊢ a.at < 1000 ∧ b.at < 1000
    ■ { ok {} }
    ⊤ ▷ p : Δ push(&~b.items, 8) ▸ done {}
    ⊤ ▷ a.at ← a.at + 1
    ⊤ ▷ ■ ok {}

//! run walk(cursor {[1, 2], 0}) => done ok {} leaves (cursor {[1, 2, 7], 1})
//! run walk(cursor {[], 4}) => done ok {} leaves (cursor {[7], 5})
//! run steps(cursor {[1, 2], 0}) => done ok {} leaves ([1, 2, 7], 1)
//! run steps(cursor {[], 4}) => done ok {} leaves ([7], 5)
//! run deep(outer {cursor {[1, 2], 0}, 5}) => done ok {} leaves ([1, 2, 7], 1, 7)
//! run pair(cursor {[1], 0}, cursor {[2], 3}) => done ok {} leaves ([1], 1, [2, 8], 3)
"#;

/// The ends of the runs of `source` that end, in compiled code at both
/// widths and both levels, with what each run says that it leaves.
fn compiled(source: &str) -> Vec<(NativeRunSpec, Vec<(String, String)>)> {
    let (program, specs) = script::native_runs(source).unwrap_or_else(|error| panic!("{error}"));
    let mut runs: Vec<(NativeRunSpec, Vec<(String, String)>)> = specs
        .iter()
        .cloned()
        .map(|spec| (spec, Vec::new()))
        .collect();
    for usize_bits in [32, 64] {
        for level in [0, 2] {
            let batch = run_native_counted(&program, &specs, usize_bits, level)
                .unwrap_or_else(|error| panic!("usize {usize_bits}, -O{level}:\n{error}"));
            assert_eq!(batch.runs.len(), specs.len());
            assert_eq!(batch.left.len(), specs.len());
            for ((_, seen), ((end, _), left)) in
                runs.iter_mut().zip(batch.runs.iter().zip(&batch.left))
            {
                seen.push((end.to_string(), list(left)));
            }
        }
    }
    runs
}

/// The directive of each run of the file states what it leaves, and the
/// compiled run leaves that: 17 runs, those that the file asks of the
/// erased semantics alone among them, 16 of them lent a place. A run that
/// faults says what it leaves as one that ends `done` does.
#[test]
fn a_compiled_run_says_what_it_leaves_behind_its_borrowed_arguments() {
    // The file is the oracle's first: every directive holds there.
    let report = script::check(LEFT);
    assert_eq!(report.failures, Vec::<String>::new());

    let runs = compiled(LEFT);
    let mut lent = 0;
    let mut said = Vec::new();
    for (spec, seen) in &runs {
        let stated = list(
            spec.leaves
                .as_ref()
                .expect("a run that ends done or faulted"),
        );
        for (end, left) in seen {
            assert!(
                end.starts_with("done ok {") || end == "faulted \"after the write\"",
                "{}({}): {end}",
                spec.entry,
                list(&spec.arguments)
            );
            assert_eq!(left, &stated, "{}({})", spec.entry, list(&spec.arguments));
        }
        lent += usize::from(!stated.is_empty());
        said.push(format!(
            "{}({}) ({stated})",
            spec.entry,
            list(&spec.arguments)
        ));
    }
    assert_eq!((runs.len(), lent), (17, 16));
    assert_eq!(
        said,
        [
            "writes(3, 4) (7)",
            "writes(3, 0) (3)",
            "writes(3, 0) (3)",
            "writes_nothing(3, 4) (3)",
            "writes_nothing(3, 4) (3)",
            "adds(5, 6) (5, 11)",
            "grows([], 1) ([1])",
            "grows([4, 5], 6) ([4, 5, 6])",
            "writes_then_faults(1, 0) (9)",
            "writes_then_faults(1, 1) (9)",
            "sets(false) (true)",
            "sets(false) (false)",
            "steps(cursor {[1, 2], 0}) ([1, 2, 7], 1)",
            "plain(4) ()",
            "writes(3, 4) (7)",
            "grows([4], 5) ([4, 5])",
            "writes_nothing(3, 4) (3)",
        ]
    );
}

/// A run held to another list than its compiled code leaves ends
/// `Undefined`, with both lists: a write that the directive does not
/// state, a write stated that is not made, another value, and the same
/// after a fault.
#[test]
fn a_compiled_run_that_leaves_another_list_than_stated_is_no_run_of_the_program() {
    let declarations = LEFT
        .lines()
        .filter(|line| !line.starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n");
    for (directive, end, left, stated) in [
        ("run writes(3, 4) => done ok {}", "done ok {}", "7", "3"),
        (
            "run writes_nothing(3, 4) => done ok {} leaves (7)",
            "done ok {}",
            "3",
            "7",
        ),
        (
            "run adds(5, 6) => done ok {} leaves (5, 12)",
            "done ok {}",
            "5, 11",
            "5, 12",
        ),
        (
            "run adds(5, 6) => done ok {} leaves (6, 11)",
            "done ok {}",
            "5, 11",
            "6, 11",
        ),
        (
            "run grows([4, 5], 6) => done ok {}",
            "done ok {}",
            "[4, 5, 6]",
            "[4, 5]",
        ),
        (
            "run writes_then_faults(1, 0) => faulted \"after the write\"",
            "faulted \"after the write\"",
            "9",
            "1",
        ),
        (
            "run steps(cursor {[1, 2], 0}) => done ok {} leaves ([1, 2, 7], 0)",
            "done ok {}",
            "[1, 2, 7], 1",
            "[1, 2, 7], 0",
        ),
        (
            "run steps(cursor {[1, 2], 0}) => done ok {} leaves ([1, 2], 1)",
            "done ok {}",
            "[1, 2, 7], 1",
            "[1, 2], 1",
        ),
    ] {
        let source = format!("{declarations}\n//! {directive}\n");
        let runs = compiled(&source);
        assert_eq!(runs.len(), 1, "{directive}");
        let expected = format!(
            "undefined: the run ended as `{end}` and leaves ({left}) behind its borrowed arguments, where ({stated}) is to be left"
        );
        for (seen_end, seen_left) in &runs[0].1 {
            assert_eq!(seen_end, &expected, "{directive}");
            assert_eq!(seen_left, left, "{directive}");
        }
    }
}

/// A run that states nothing is held to nothing, and still says what it
/// leaves; a run that ends otherwise than `done` or `faulted` says nothing,
/// and is held to nothing whatever it states.
#[test]
fn a_run_that_states_nothing_is_held_to_nothing() {
    let (program, mut specs) = script::native_runs(LEFT).unwrap();
    specs.truncate(14);
    specs.retain(|spec| spec.entry == "writes" || spec.entry == "grows");
    for spec in &mut specs {
        spec.leaves = None;
    }
    // A capacity of one element ends the second `grows` at its push.
    let mut small = specs
        .iter()
        .find(|spec| spec.entry == "grows" && spec.arguments[0] == Value::Vector(Vec::new()))
        .expect("grows([], 1)")
        .clone();
    small.capacity = Some(0);
    small.leaves = Some(vec![Value::Vector(vec![Value::Bool(true)])]);
    specs.push(small);
    let batch = run_native_counted(&program, &specs, 64, 2).unwrap();
    let seen: Vec<String> = batch
        .runs
        .iter()
        .zip(&batch.left)
        .map(|((end, _), left)| format!("{end} ({})", list(left)))
        .collect();
    assert_eq!(
        seen,
        [
            "done ok {} (7)",
            "done ok {} (3)",
            "done ok {} (3)",
            "done ok {} ([1])",
            "done ok {} ([4, 5, 6])",
            "exhausted ()",
        ]
    );
}

/// The places behind the borrows of a view argument are the harness's: it
/// says what each holds and frees it, so a push through one leaves no
/// allocation live. A view that is itself borrowed is one place, which
/// holds the view with what its borrows refer to.
#[test]
fn the_places_of_a_view_argument_are_said_and_freed() {
    let report = script::check(VIEWS);
    assert_eq!(report.failures, Vec::<String>::new());
    assert_eq!(
        (report.runs, report.lent_runs, report.left_changed),
        (6, 6, 6)
    );

    let runs = compiled(VIEWS);
    let said: Vec<String> = runs
        .iter()
        .map(|(spec, seen)| {
            for (end, left) in seen {
                // An allocation left live would end the run `undefined` ([R4]).
                assert_eq!(end, "done ok {}", "{}", spec.entry);
                assert_eq!(left, &seen[0].1, "{}", spec.entry);
            }
            format!("{} ({})", spec.entry, seen[0].1)
        })
        .collect();
    assert_eq!(
        said,
        [
            "walk (cursor {[1, 2, 7], 1})",
            "walk (cursor {[7], 5})",
            "steps ([1, 2, 7], 1)",
            "steps ([7], 5)",
            "deep ([1, 2, 7], 1, 7)",
            "pair ([1], 1, [2, 8], 3)",
        ]
    );
}

/// The harness writes the line where a run that is lent a place ends
/// `done` or `faulted`, and nowhere else: once for each alternative of the
/// entry and once where it faults. Of the 17 runs of the file, 14 are of a
/// control that cannot fault, two of one that can, and one is lent nothing.
#[test]
fn the_harness_writes_the_line_where_a_lent_run_ends_done_or_faulted() {
    let (program, specs) = script::native_runs(LEFT).unwrap();
    let ir = emit_native_harness_llvm(&program, &specs, 64).unwrap();
    assert_eq!(ir.matches("@printf(ptr @h_fmt_left_hdr, i32 ").count(), 18);
    let plain = specs
        .iter()
        .position(|spec| spec.entry == "plain")
        .expect("plain(4)");
    for (run, spec) in specs.iter().enumerate() {
        let lines = ir
            .matches(&format!("@printf(ptr @h_fmt_left_hdr, i32 {run})\n"))
            .count();
        let expected = match spec.entry.as_str() {
            "plain" => 0,
            "writes_then_faults" => 2,
            _ => 1,
        };
        assert_eq!(lines, expected, "run {run}, {}", spec.entry);
    }
    assert_eq!(plain, 13);
}

/// The driver reads the line strictly: it is the line of the run that has
/// just ended, and has one value for each place that the run was lent and
/// nothing after them. Each change of the text that the harness gave is
/// refused, and the text as given is read.
#[test]
fn a_line_that_is_not_what_the_run_was_lent_is_refused() {
    let (program, specs) = script::native_runs(LEFT).unwrap();
    let adds: Vec<NativeRunSpec> = specs
        .iter()
        .filter(|spec| spec.entry == "adds")
        .cloned()
        .collect();
    assert_eq!(adds.len(), 1);
    let ir = emit_native_harness_llvm(&program, &adds, 64).unwrap();
    let header = "@printf(ptr @h_fmt_left_hdr, i32 0)";
    assert_eq!(ir.matches(header).count(), 1);
    let as_given = run_native_ir(&program, &adds, &ir, 0).unwrap();
    assert_eq!(list(&as_given.left[0]), "5, 11");

    // The parts of the line, after its header.
    let (before, after) = ir.split_at(ir.find(header).unwrap());
    let separator = "  call i32 (ptr, ...) @printf(ptr @h_fmt_sep)\n";
    let separator_at = after.find(separator).unwrap();
    let second = &after[separator_at + separator.len()..];
    let second_end = second.find('\n').unwrap() + 1;
    assert!(second[..second_end].contains("(ptr %r0_rin_1)"), "{second}");
    let close = "  call i32 @putchar(i32 41)\n";
    let close_at = after.find(close).unwrap();
    assert!(close_at > separator_at);

    let of_another_run = ir.replace(header, "@printf(ptr @h_fmt_left_hdr, i32 1)");
    let one_value = format!(
        "{before}{}{}",
        &after[..separator_at],
        &second[second_end..]
    );
    let closed_twice = format!(
        "{before}{}{close}{}",
        &after[..close_at],
        &after[close_at..]
    );
    for (changed, error) in [
        (
            of_another_run,
            "`LEFT 1 (5, 11)` does not follow the end of run 1",
        ),
        (
            one_value,
            "native `LEFT 0 (5)`: 1 values are left, and 2 places were lent",
        ),
        (
            closed_twice,
            "native `LEFT 0 (5, 11))`: trailing tokens after what a native run leaves",
        ),
    ] {
        assert_ne!(changed, ir, "{error}");
        match run_native_ir(&program, &adds, &changed, 0) {
            Err(refusal) => assert_eq!(refusal, error),
            Ok(batch) => panic!("{error}: read as ({})", list(&batch.left[0])),
        }
    }
}

/// The campaigns hold every compiled run to what the oracle's leaves. Of
/// the first forty programs of slice 3, those of seeds 15, 38 and 40 have
/// runs that leave a place changed (24, 20 and 11 of them): each run that
/// ends `done` or `faulted` with a borrow among its arguments is compiled
/// at two levels, and each compiled run that says it leaves a place
/// changed is one of an oracle's run that does.
#[test]
fn generated_compiled_runs_are_held_to_what_the_oracle_leaves() {
    let options = fuzz::Options {
        slice: 3,
        native: true,
        ..fuzz::Options::default()
    };
    for (first, count, lent, changed) in [(15, 1, 48, 24), (38, 3, 48, 31)] {
        let report = fuzz::campaign(first, count, &options);
        assert!(report.findings.is_empty(), "{:#?}", report.findings);
        assert_eq!(report.accepted, report.programs, "seed {first}");
        assert_eq!(
            (report.lent_runs, report.left_changed),
            (lent, changed),
            "seed {first}"
        );
        assert_eq!(
            (report.native_lent_runs, report.native_left_changed),
            (2 * lent, 2 * changed),
            "seed {first}"
        );
        // The report of a campaign says both counts.
        let summary = report.summary();
        for line in [
            format!(
                "{lent} runs end `done` or `faulted` with a borrow among the arguments of their entry, and {changed} of them leave another value behind one than they were given"
            ),
            format!(
                "{} of the compiled runs were held to what the oracle's run leaves behind its borrowed arguments, and {} of them leave another value behind one than they were given",
                2 * lent,
                2 * changed
            ),
        ] {
            assert!(
                summary.lines().any(|written| written == line),
                "seed {first}: no line `{line}` in\n{summary}"
            );
        }
    }
    // A campaign in which no run is lent a place says neither.
    let none = fuzz::campaign(
        1,
        2,
        &fuzz::Options {
            slice: 2,
            native: true,
            ..fuzz::Options::default()
        },
    );
    assert_eq!((none.lent_runs, none.native_lent_runs), (0, 0));
    assert!(none.native_runs > 0);
    let summary = none.summary();
    assert!(
        !summary.contains("of their entry") && !summary.contains("were held to"),
        "{summary}"
    );
}

/// What `run_native_batch` gives is as before for a run held to what it
/// leaves: the end and the events.
#[test]
fn a_held_run_that_leaves_what_is_stated_ends_as_it_did() {
    let (program, specs) = script::native_runs(LEFT).unwrap();
    let mut free = specs.clone();
    for spec in &mut free {
        spec.leaves = None;
    }
    let held = run_native_batch(&program, &specs, 64, 0).unwrap();
    let unheld = run_native_batch(&program, &free, 64, 0).unwrap();
    assert_eq!(held.len(), 17);
    for ((end, trace), (free_end, free_trace)) in held.iter().zip(&unheld) {
        assert_eq!(end.to_string(), free_end.to_string());
        assert_eq!(trace, free_trace);
        assert!(!matches!(end, erased::End::Undefined(_)));
    }
}
