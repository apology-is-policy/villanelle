//! A bound on the kind of a type parameter or of an associated type ([U29]
//! of the surface, [T1a] of the core): what generic code may do with a value
//! under each bound, held against runs that are stuck where the bound is
//! weaker; the types that meet a bound; and how the bounds are written.

use std::collections::BTreeMap;
use villanelle_v2::check;
use villanelle_v2::codegen::run_native_batch;
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::Script;
use villanelle_v2::script;
use villanelle_v2::surface;
use villanelle_v2::typed::{Kind, Program};

const HOST: &str = "extern resource ticket

extern control open() ■ opened {t: ticket}

extern control close(t: ticket) ■ closed

extern async control pause() ■ woke │ cancelled uses clock

";

/// Something that generic code does with a value of its type parameter `t`.
struct Power {
    name: &'static str,
    /// The largest kind that `t` may have.
    needs: Kind,
    /// The generic code; `{B}` stands for the bound of `t`.
    generic: &'static str,
    /// Uses of it at types that meet both bounds, and their runs.
    ends: &'static str,
    /// Uses at a type of a larger kind than `needs`, with a run that is stuck
    /// in this state in the instance of the generic code.
    sticks: &'static str,
    state: &'static str,
    /// The clause that refuses the generic code under a weaker bound.
    clause: &'static str,
    words: &'static str,
    /// The refusal of `sticks` where the bound is strong enough.
    given: &'static str,
}

const POWERS: &[Power] = &[
    Power {
        name: "forget",
        needs: Kind::Drop,
        generic: "control act<t{B}>(value: t) ■ done\n│ ■ done\n╵\n",
        ends: "control ends(n: u32) ■ done\n│ ■ Δ act(n): done\n╵\n\n//! run ends(4) => done done\n",
        sticks: "control sticks() ■ done\n│ Δ open(): opened {k}\n│ ■ Δ act(▾k): done\n╵\n\n//! run sticks() with [open -> opened {ticket#1}] => stuck X5 E-Scope\n",
        state: "X5 E-Scope",
        clause: "O5",
        words: "`value` holds an unconsumed obligation when its scope ends",
        given: "line 15: the type parameter `t` of `act` takes a type of the kind `copy` or `drop`, and `ticket` has the kind `must`",
    },
    Power {
        name: "overwrite",
        needs: Kind::Drop,
        generic: "control act<t{B}>(value: t, other: t) ■ done {value: t}\n│ ~at: t := value\n│ at ← other\n│ ■ done {at}\n╵\n",
        ends: "control ends(n: u32) ■ done {value: u32}\n│ ■ Δ act(n, u32(5)): done\n╵\n\n//! run ends(4) => done done {5}\n",
        sticks: "control sticks() ■ done {value: ticket}\n│ Δ open(): opened {k}\n│ Δ open(): opened {l}\n│ ■ Δ act(▾k, ▾l): done\n╵\n\n//! run sticks() with [open -> opened {ticket#1}; open -> opened {ticket#2}] => stuck X5 E-Assign\n",
        state: "X5 E-Assign",
        clause: "O4",
        words: "`at` holds an unconsumed `must` value and cannot be overwritten",
        given: "line 18: the type parameter `t` of `act` takes a type of the kind `copy` or `drop`, and `ticket` has the kind `must`",
    },
    // What a stopped task holds is let go of. The task that holds the ticket
    // is stopped by the fault of the one that owns it.
    Power {
        name: "hold at an await",
        needs: Kind::Drop,
        generic: "async control act<t{B}>(value: t) ■ woke {value: t} │ cancelled uses clock\n│ Δ await pause(): woke → ■ woke {value} │ cancelled → ■ cancelled\n╵\n",
        ends: "async control ends(n: u32) ■ woke {value: u32} │ cancelled uses clock\n│ ■ Δ await act(n): woke │ cancelled\n╵\n\n//! run ends(4) with [pause -> woke] => done woke {4}\n//! run ends(4) with [pause -> cancelled] => done cancelled\n",
        sticks: "async control member() ■ done uses clock\n│ Δ open(): opened {k}\n│ Δ await act(▾k): woke {value} │ cancelled → ■ done\n│ Δ close(▾value): closed\n│ ■ done\n╵\n\nasync control sticks() ■ done faults uses clock\n│ ~pool: tasks<member> := tasks()\n│ spawn member() into pool\n│ Δ await pause(): woke │ cancelled\n│ fault \"over\"\n╵\n\n//! run sticks() with [open -> opened {ticket#1}; pause -> woke; pause -> woke] turns [1, 0] => stuck X8 E-Stop\n",
        state: "X8 E-Stop",
        clause: "TK4",
        words: "`value` holds a value that is not fault-releasable at an `await`",
        given: "line 15: the type parameter `t` of `act` takes a type of the kind `copy` or `drop`, and `ticket` has the kind `must`",
    },
    Power {
        name: "use again",
        needs: Kind::Copy,
        generic: "control act<t{B}>(value: t) ■ got {a: t, b: t}\n│ ■ got {value, value}\n╵\n",
        ends: "control ends(n: u32) ■ got {a: u32, b: u32}\n│ ■ Δ act(n): got\n╵\n\n//! run ends(4) => done got {4, 4}\n",
        sticks: "control sticks() ■ got {a: string, b: string}\n│ ■ Δ act(\"a\"): got\n╵\n\n//! run sticks() => stuck X2 E-Var\n",
        state: "X2 E-Var",
        clause: "O2",
        words: "`value` may not be available",
        given: "line 14: the type parameter `t` of `act` takes a type of the kind `copy`, and `string` has the kind `drop`",
    },
    Power {
        name: "read where it stands",
        needs: Kind::Copy,
        generic: "control act<t{B}>(values: &[t]) ■ got {value: t} │ none\n│ ? len(values) = 0 → ■ none\n│ ■ got {values[0]}\n╵\n",
        ends: "control ends(ns: [u32]) ■ got {value: u32} │ none\n│ ■ Δ act(ns): got │ none\n╵\n\n//! run ends([4, 5]) => done got {4}\n//! run ends([]) => done none\n",
        sticks: "control sticks() ■ got {value: string} │ none\n│ values := [\"a\"]\n│ ■ Δ act(values): got │ none\n╵\n\n//! run sticks() => stuck X2 E-Index\n",
        state: "X2 E-Index",
        clause: "O3",
        words: "cannot move out of a vector element of non-copy type",
        given: "line 16: the type parameter `t` of `act` takes a type of the kind `copy`, and `string` has the kind `drop`",
    },
];

/// The two bounds and none.
const BOUNDS: [(&str, Kind); 3] = [
    ("", Kind::Must),
    (": drop", Kind::Drop),
    (": copy", Kind::Copy),
];

fn read(source: &str) -> (Program, Option<Program>) {
    villanelle_v2::load_surface_with_templates(source)
        .unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// Every run of the program ends as its directive says, and the checker
/// accepts it, the generic code once for all types.
fn done_and_accepted(label: &str, source: &str) {
    let report = script::check_surface(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "[{label}] {:?}\n{source}",
        report.failures
    );
    assert_eq!(report.compared, report.runs, "[{label}]");
    let (program, templates) = read(source);
    let checked = villanelle_v2::check_with_templates(&program, templates.as_ref())
        .unwrap_or_else(|error| panic!("[{label}] {error}\n{source}"));
    for checked in &checked {
        checked
            .revalidate()
            .unwrap_or_else(|error| panic!("[{label}] the kernel rejected {error}"));
    }
}

/// The refusals of the controls of a program, those of the abstract
/// instances apart.
fn refusals(source: &str) -> (Vec<check::Error>, Vec<check::Error>) {
    let (program, templates) = read(source);
    let refused = |program: &Program| -> Vec<check::Error> {
        check::check_each(program)
            .unwrap_or_else(|error| panic!("{error}\n{source}"))
            .into_iter()
            .filter_map(|(_, error)| error)
            .collect()
    };
    let mut at_abstract_types = templates.map(|t| refused(&t)).unwrap_or_default();
    at_abstract_types.retain(|error| error.control.contains('‹'));
    (refused(&program), at_abstract_types)
}

fn not_read(clause: &str, words: &str, source: &str) {
    match villanelle_v2::load_surface_with_templates(source) {
        Ok(_) => panic!("[{clause}] `{words}` expected, and it reads:\n{source}"),
        Err(error) => assert!(
            error.contains(words) && error.ends_with(&format!("[{clause}]")),
            "[{clause}] `{words}` expected, got: {error}\n{source}"
        ),
    }
}

/// What the author accepted on 24 December 2026: under a bound, generic code
/// does with a value what its kind allows. Under a weaker one it is refused
/// at the abstract type, whatever it is used at, and a use at a type of the
/// larger kind is stuck. Under the bound that use is refused where it stands.
#[test]
fn generic_code_does_with_a_value_what_the_kind_of_its_bound_allows_u29() {
    for power in POWERS {
        for (bound, kind) in BOUNDS {
            let label = format!("{}{bound}", power.name);
            let generic = format!("{HOST}{}\n", power.generic.replace("{B}", bound));
            let ends = format!("{generic}{}", power.ends);
            let sticks = format!("{generic}{}", power.sticks);
            if kind <= power.needs {
                done_and_accepted(&label, &ends);
                let given = match kind {
                    Kind::Copy => power.given.replace("`copy` or `drop`", "`copy`"),
                    _ => power.given.to_string(),
                };
                not_read("U29", &given, &sticks);
                continue;
            }
            // Its runs at the other type end, and the checker refuses the
            // generic code nevertheless.
            let report = script::check_surface(&ends);
            assert!(
                report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
                "[{label}] {:?}\n{ends}",
                report.failures
            );
            let (_, refused) = refusals(&ends);
            assert!(
                matches!(refused.as_slice(), [error, ..]
                    if error.clause == power.clause && error.message.contains(power.words)),
                "[{label}] {refused:?}\n{ends}"
            );
            let report = script::check_surface(&sticks);
            let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
            assert!(
                report.failures.is_empty() && stuck == [power.state],
                "[{label}] {stuck:?} {:?}\n{sticks}",
                report.failures
            );
            let (refused, _) = refusals(&sticks);
            assert!(!refused.is_empty(), "[{label}]\n{sticks}");
        }
    }
}

/// What `resolve` asks the kind of a type for follows a bound too: a generic
/// `copy struct`, a parameter of a function and of a function type, and
/// `clone` of a value and of a vector. No program without the bound gets as
/// far as a run.
#[test]
fn the_forms_that_take_a_copy_type_take_a_parameter_under_that_bound_u29() {
    let forms = [
        (
            "T1",
            "has a field whose type is not `copy`",
            "copy struct two<t{B}> {a: t, b: t}\n\ncontrol ends(n: u32) ■ done {sum: u32}\n│ p: two<u32> := two {n, 1}\n│ q := p\n│ ■ done {p.a +| q.b}\n╵\n\n//! run ends(4) => done done {5}\n",
        ),
        (
            "W5a",
            "which is not `copy` or `&τ`",
            "function same<t{B}>(x: t): t := x\n\ncontrol ends(n: u32) ■ done {value: u32}\n│ ■ done {same(n)}\n╵\n\n//! run ends(4) => done done {4}\n",
        ),
        (
            "W14",
            "which is not `copy` or `&τ`",
            "control picks<t{B}>(x: t, pick: t → bool) ■ yes {x: t} │ no {x: t}\n│ ? pick(x) → ■ yes {x}\n│ ■ no {x}\n╵\n\ncontrol ends(n: u32) ■ yes {x: u32} │ no {x: u32}\n│ ■ Δ picks(n, value ↦ value > 3): yes │ no\n╵\n\n//! run ends(4) => done yes {4}\n//! run ends(3) => done no {3}\n",
        ),
        (
            "C1",
            "cannot be cloned",
            "control twice<t{B}>(x: &t) ■ got {a: t, b: t}\n│ ■ got {clone(x), clone(x)}\n╵\n\ncontrol ends(n: u32) ■ got {a: u32, b: u32}\n│ ■ Δ twice(n): got\n╵\n\n//! run ends(4) => done got {4, 4}\n",
        ),
        (
            "C1",
            "cannot be cloned",
            "control copied<t{B}>(xs: &[t]) ■ got {xs: [t]}\n│ ■ got {clone(xs)}\n╵\n\ncontrol ends(ns: [u32]) ■ got {xs: [u32]}\n│ ■ Δ copied(ns): got\n╵\n\n//! run ends([4, 5]) => done got {[4, 5]}\n",
        ),
    ];
    for (clause, words, form) in forms {
        done_and_accepted(clause, &form.replace("{B}", ": copy"));
        not_read(clause, words, &form.replace("{B}", ""));
        not_read(clause, words, &form.replace("{B}", ": drop"));
    }
}

/// Generic code that makes a promise of its type parameter, of a type that an
/// implementation gives, and of a generic struct, and takes what was given.
const PROMISES: &str = "struct boxed<t> {value: t}

struct link<t: drop> {giver: promise<t>, taker: future<t>}

trait source
│ type unit: copy
│ control unit(from: &self) ■ got {value: unit}
╵

struct one {n: u32}

implement source for one
│ type unit := u32
│ control unit(from: &one) ■ got {value: u32}
│ │ ■ got {from.n}
│ ╵
╵

async control through<t: drop>(value: t, taken: bool) ■ back {value: t} │ none
│ Δ promise(): made {giver: promise<t>, ~taker}
│ ? ¬taken →
│ ┆ abandon(▾giver)
│ ┆ ■ none
│ Δ give(▾giver, value): given │ gone → ■ none
│ Δ await take(~taker): given {back} → ■ back {back} │ abandoned │ cancelled
│ ■ none
╵

control ends<t: copy>(value: &t) ■ made {held: link<[boxed<t>]>}
│ Δ promise(): made {giver, taker: future<[boxed<t>]>}
│ ■ made {link {▾giver, taker}}
╵

async control twice<s: source>(from: &s) ■ got {a: s.unit, b: s.unit} │ none
│ Δ promise(): made {giver: promise<s.unit>, ~taker}
│ Δ from.unit(): got {value}
│ Δ give(▾giver, value): given │ gone → ■ none
│ Δ await take(~taker): given {back} → ■ got {back, value} │ abandoned │ cancelled
│ ■ none
╵

control number(n: u32, taken: bool) ■ back {value: u32} │ none
│ ■ Δ run through(n, taken): back │ none
╵

control text(n: string) ■ back {value: string} │ none
│ ■ Δ run through(n, true): back │ none
╵

control list(ns: [string]) ■ back {value: [string]} │ none
│ ■ Δ run through(ns, true): back │ none
╵

control given(n: u32) ■ got {a: u32, b: u32} │ none
│ from := one {n}
│ ■ Δ run twice(from): got │ none
╵

control apart(n: u32) ■ lost {value: u32} │ kept
│ Δ ends(n): made {held}
│ link {giver, taker} := ▾held
│ ? n > 5 →
│ ┆ Δ give(▾giver, [boxed {n}]): given → ■ kept │ gone → ■ lost {1}
│ Δ forget(taker): done
│ Δ give(▾giver, [boxed {n}]): given → ■ kept │ gone {back} → left
╞═ left
│ ┆ ? len(back) = 1 → ■ lost {back[0].value}
│ ■ lost {0}
╵

control forget<t: drop>(value: t) ■ done
│ ■ done
╵

//! run number(4, true) => done back {4}
//! run number(4, false) => done none
//! run text(\"abc\") => done back {\"abc\"}
//! run list([\"a\", \"b\"]) => done back {[\"a\", \"b\"]}
//! run given(4) => done got {4, 4}
//! run apart(4) => done lost {4}
//! run apart(6) => done kept
";

/// [W17] asks what is promised for the kind `copy` or `drop`, and a type
/// parameter has one of them where its bound says so. Without the bound the
/// same code is not read, whatever type it is used at.
#[test]
fn generic_code_promises_a_value_of_a_bounded_parameter_w17() {
    done_and_accepted("promises", PROMISES);
    assert_eq!(surface::format(PROMISES).expect("formats"), PROMISES);
    for (bound, weaker, of) in [
        ("through<t: drop>", "through<t>", "promise⟨‹through.t›⟩"),
        ("ends<t: copy>", "ends<t>", "promise⟨[boxed⟨‹ends.t›⟩]⟩"),
        ("type unit: copy", "type unit", "promise⟨‹twice.s.unit›⟩"),
    ] {
        let mut source = PROMISES.replace(bound, weaker);
        if weaker == "ends<t>" {
            // The bound of `link` is held before the promise is read.
            source = source.replace("link<t: drop>", "link<t>");
            not_read("W17", "is of a type of the kind `must`", &source);
            continue;
        }
        not_read(
            "W17",
            &format!("`{of}` is of a type of the kind `must`"),
            &source,
        );
    }
    not_read(
        "U29",
        "the type parameter `t` of `link` takes a type of the kind `copy` or `drop`, and `[boxed⟨‹ends.t›⟩]` has the kind `must`",
        &PROMISES.replace("ends<t: copy>", "ends<t>"),
    );
    // An instance at an unbounded parameter that no field holds a value of
    // has the kind `drop`.
    done_and_accepted(
        "tagged",
        "struct tagged<t> {n: u32}\n\ncontrol make<t>(x: t) ■ out {x: t}\n│ Δ promise(): made {giver: promise<tagged<t>>, taker}\n│ abandon(▾giver)\n│ ■ out {x}\n╵\n\ncontrol c() ■ out {s: string}\n│ ■ Δ make(\"a\"): out\n╵\n\n//! run c() => done out {\"a\"}\n",
    );
}

/// The core text has no name for a type that stands for a parameter: the
/// type that `promise⟨τ⟩` is written with is read from the name of the
/// operation, and nowhere else.
#[test]
fn no_core_program_writes_a_type_that_stands_for_a_parameter_t1a() {
    for source in [
        "extern resource ‹f.t›\n",
        "control f(x: ‹f.t›) ■ done\n{\n  ■ done {}\n}\n",
    ] {
        let error = villanelle_v2::text::parse(source).expect_err("no core text");
        assert!(
            error
                .message
                .contains("the character `‹` is not part of the core text"),
            "{}",
            error.message
        );
    }
}

/// Every program of this file whose runs end, in compiled code at both
/// widths and both levels: an instance under a bound is the closed control
/// that it is without one.
#[test]
fn generic_code_under_a_bound_runs_in_compiled_code_as_in_the_oracle_u29() {
    let mut programs = vec![PROMISES.to_string()];
    for power in POWERS {
        let generic = power.generic.replace("{B}", ": copy");
        programs.push(format!("{HOST}{generic}\n{}", power.ends));
    }
    let mut runs = 0;
    for source in &programs {
        let elaborated = surface::elaborate_with_warnings(source)
            .unwrap_or_else(|error| panic!("{error}\n{source}"));
        let (program, specs) = script::native_surface_runs(&elaborated, source)
            .unwrap_or_else(|error| panic!("{error}\n{source}"));
        for bits in [32, 64] {
            let mut expected = Vec::new();
            for spec in &specs {
                let mut host = Script {
                    answers: spec.answers.iter().cloned().collect(),
                };
                let arguments = spec.arguments.clone();
                let config = spec.config(bits);
                let run = compare(&program, &spec.entry, arguments, &mut host, &config);
                assert_eq!(
                    run.verdict,
                    Verdict::Same,
                    "{}: {}",
                    spec.entry,
                    run.oracle.end
                );
                let run = run.erased.expect("a compared run");
                expected.push((run.end.to_string(), run.trace));
            }
            for level in [0, 2] {
                let native = run_native_batch(&program, &specs, bits, level)
                    .unwrap_or_else(|error| panic!("{error}\n{source}"));
                let native: Vec<_> = native
                    .into_iter()
                    .map(|(end, trace)| (end.to_string(), trace))
                    .collect();
                assert_eq!(native, expected, "usize {bits}, -O{level}:\n{source}");
                runs += native.len();
            }
        }
    }
    assert_eq!(runs, 4 * (7 + 1 + 1 + 2 + 1 + 2));
}

/// A bound on a kind gives nothing but the kind: no values are compared, no
/// control of a trait is called, and a value under `drop` has no clone. The
/// mark `▾` of [U11] is not written either.
#[test]
fn a_bound_on_a_kind_gives_neither_equality_nor_a_trait_u29() {
    for (clause, words, source) in [
        (
            "C1",
            "`=` cannot compare values of type ‹equal.t›",
            "control equal<t: copy>(x: t, y: t) ■ yes │ no\n│ ? x = y → ■ yes\n│ ■ no\n╵\n",
        ),
        (
            "U12",
            "`size` is not a built-in method of `‹sized.t›`",
            "trait measure\n│ control size(it: &self) ■ got {n: u32}\n╵\n\ncontrol sized<t: copy>(x: t) ■ got {n: u32}\n│ ■ Δ x.size(): got\n╵\n",
        ),
        (
            "U11",
            "`▾` is only written when moving a value whose type holds an obligation",
            "control pass<t: drop>(x: t) ■ done {x: t}\n│ ■ done {▾x}\n╵\n",
        ),
    ] {
        not_read(clause, words, source);
    }
}

/// Each place that gives a type for a bounded parameter is held to the bound
/// there: a written type, a constructor, a call, generic code that passes a
/// parameter of its own on, a type in the signature of a trait, and the type
/// that an implementation gives for an associated type.
#[test]
fn a_type_that_does_not_meet_a_bound_is_refused_where_it_is_given_u29() {
    const TWO: &str = "struct two<t: copy> {a: t, b: t}\n\nstruct any<t> {value: t}\n\ncopy struct point {x: u32}\n\nvariant tree\n├ leaf\n└ node {below: [tree]}\n\n";
    const PLACED: &str = "trait placed\n│ type item: copy\n│ type key: drop\n│ control first(rule: &self) ■ got {value: item}\n╵\n\nstruct by {n: u32}\n\n";
    let copy = |ty: &str, kind: &str| {
        format!(
            "the type parameter `t` of `two` takes a type of the kind `copy`, and `{ty}` has the kind `{kind}`"
        )
    };
    let cases: Vec<(String, String)> = vec![
        // Written types, in a parameter, inside another type and in a field.
        (
            format!("line 11: {}", copy("string", "drop")),
            format!("{TWO}control c(p: two<string>) ■ done\n│ ■ done\n╵\n"),
        ),
        (
            format!("line 11: {}", copy("[u32]", "drop")),
            format!("{TWO}control c(p: &[any<two<[u32]>>]) ■ done\n│ ■ done\n╵\n"),
        ),
        (
            format!("line 11: {}", copy("tree", "drop")),
            format!("{TWO}struct holds {{p: two<tree>}}\n"),
        ),
        (
            format!("line 11: {}", copy("any⟨u32⟩", "drop")),
            format!("{TWO}control c(f: (two<any<u32>>) ■ yes) ■ done\n│ ■ done\n╵\n"),
        ),
        // A constructor and a call, whose types are inferred ([U20]).
        (
            format!("line 12: {}", copy("string", "drop")),
            format!("{TWO}control c() ■ done\n│ p := two {{\"a\", \"b\"}}\n│ ■ done\n╵\n"),
        ),
        (
            "line 16: the type parameter `t` of `keep` takes a type of the kind `copy` or `drop`, and `promise⟨u32⟩` has the kind `must`".to_string(),
            format!("{TWO}control keep<t: drop>(x: t) ■ done\n│ ■ done\n╵\n\ncontrol c(p: promise<u32>) ■ done\n│ ■ Δ keep(▾p): done\n╵\n"),
        ),
        (
            "line 18: the type parameter `t` of `keep` takes a type of the kind `copy` or `drop`, and `u32 ⇀ ticket` has the kind `must`".to_string(),
            format!("{TWO}control keep<t: drop>(x: t) ■ done\n│ ■ done\n╵\n\nextern resource ticket\n\ncontrol c(m: u32 ⇀ ticket) ■ done\n│ ■ Δ keep(▾m): done\n╵\n"),
        ),
        // Generic code passes a parameter on: it has the kind of its bound.
        (
            format!("line 11: {}", copy("‹c.u›", "must")),
            format!("{TWO}control c<u>(p: &two<u>) ■ done\n│ ■ done\n╵\n"),
        ),
        (
            format!("line 11: {}", copy("‹c.u›", "drop")),
            format!("{TWO}control c<u: drop>(p: &two<u>) ■ done\n│ ■ done\n╵\n"),
        ),
        (
            "line 6: the type parameter `t` of `inner` takes a type of the kind `copy`, and `‹outer.u›` has the kind `must`".to_string(),
            "control inner<t: copy>(x: t) ■ done\n│ ■ done\n╵\n\ncontrol outer<u>(x: u) ■ done\n│ ■ Δ inner(x): done\n╵\n".to_string(),
        ),
        // An associated type has the kind of its bound, and `self` `must`.
        (
            "line 3: the type parameter `t` of `two` takes a type of the kind `copy`, and `‹placed.key›` has the kind `drop`".to_string(),
            "trait placed\n│ type key: drop\n│ control first(rule: &self) ■ got {value: two<key>}\n╵\n\nstruct two<t: copy> {a: t}\n".to_string(),
        ),
        (
            "line 2: the type parameter `t` of `two` takes a type of the kind `copy`, and `‹placed.self›` has the kind `must`".to_string(),
            "trait placed\n│ control first(rule: &self) ■ got {value: two<self>}\n╵\n\nstruct two<t: copy> {a: t}\n".to_string(),
        ),
        // The types that an implementation gives.
        (
            "line 10: the associated type `item` of `placed` has the kind `copy`, and `string` has the kind `drop`".to_string(),
            format!("{PLACED}implement placed for by\n│ type item := string\n│ type key := string\n│ control first(rule: &by) ■ got {{value: string}}\n│ │ ■ got {{\"a\"}}\n│ ╵\n╵\n"),
        ),
        (
            "line 11: the associated type `key` of `placed` has the kind `copy` or `drop`, and `[ticket]` has the kind `must`".to_string(),
            format!("{PLACED}implement placed for by\n│ type item := u32\n│ type key := [ticket]\n│ control first(rule: &by) ■ got {{value: u32}}\n│ │ ■ got {{rule.n}}\n│ ╵\n╵\n\nextern resource ticket\n"),
        ),
    ];
    for (words, source) in &cases {
        not_read("U29", words, source);
    }
    // Types that meet the bounds, at the same places.
    done_and_accepted(
        "met",
        &format!(
            "{TWO}copy variant side\n├ left\n└ right {{by: u32}}\n\ncontrol keep<t: drop>(x: t) ■ done\n│ ■ done\n╵\n\ncontrol outer<u: copy>(x: u) ■ done\n│ p := two {{x, x}}\n│ Δ keep(p.a): done\n│ ■ Δ keep(p): done\n╵\n\ncontrol c() ■ done\n│ Δ outer(point {{4}}): done\n│ Δ outer(true): done\n│ Δ outer(side.right {{4}}): done\n│ names: u32 ⇀ string := ∅\n│ Δ keep(names): done\n│ Δ keep([\"a\"]): done\n│ leaf: tree := tree.leaf\n│ Δ keep(leaf): done\n│ real: f64 := 1.5\n│ ■ Δ outer(real): done\n╵\n\n//! run c() => done done\n"
        ),
    );
}

/// What an implementation gives for one trait can depend on what a later one
/// gives for another, and the bound is held then too.
#[test]
fn the_kind_of_an_associated_type_waits_for_every_implementation_u29() {
    let source = |unit: &str| {
        format!(
            "extern resource ticket\n\ntrait placed\n│ type item: drop\n│ control one(rule: &self, value: item) ■ got {{value: item}}\n╵\n\ntrait source\n│ type unit\n╵\n\nstruct cup<s: source> {{held: s.unit}}\n\nstruct by {{n: u32}}\n\nstruct from {{n: u32}}\n\nimplement placed for by\n│ type item := cup<from>\n│ control one(rule: &by, value: cup<from>) ■ got {{value: cup<from>}}\n│ │ ■ got {{value}}\n│ ╵\n╵\n\nimplement source for from\n│ type unit := {unit}\n╵\n\ncontrol forget<order: placed>(rule: &order, value: order.item) ■ done\n│ ■ done\n╵\n\ncontrol ends() ■ done\n│ held: cup<from> := cup {{\"a\"}}\n│ ■ Δ forget(by {{4}}, held): done\n╵\n\n//! run ends() => done done\n"
        )
    };
    done_and_accepted("string", &source("string"));
    not_read(
        "U29",
        "line 19: the associated type `item` of `placed` has the kind `copy` or `drop`, and `cup⟨from⟩` has the kind `must`",
        &source("ticket"),
    );
}

/// An associated type under a bound: a generic control keeps an item in its
/// hand and forgets it, which it may not do with an item of a trait that
/// says nothing of the kind.
#[test]
fn an_associated_type_has_the_kind_that_its_trait_names_u29() {
    let source = |bound: &str| {
        format!(
            "trait placed\n│ type item{bound}\n│ control before(rule: &self, left: &item, right: &item) ■ yes │ no\n╵\n\nstruct up {{by: u32}}\n\nimplement placed for up\n│ type item := u32\n│ control before(rule: &up, left: &u32, right: &u32) ■ yes │ no\n│ │ ? left +| rule.by < right → ■ yes\n│ │ ■ no\n│ ╵\n╵\n\ncontrol least<order: placed>(values: &[order.item], rule: &order) ■ least {{value: order.item}} │ none\n│ ? len(values) = 0 → ■ none\n│ ~kept: order.item := values[0]\n│ ∀ value ∈ values\n│ ║ Δ rule.before(value, kept): yes → kept ← value │ no\n│ ■ least {{kept}}\n╵\n\ncontrol ends(values: [u32]) ■ least {{value: u32}} │ none\n│ rule := up {{0}}\n│ ■ Δ least(values, rule): least │ none\n╵\n\n//! run ends([5, 3, 4]) => done least {{3}}\n//! run ends([]) => done none\n"
        )
    };
    done_and_accepted("least", &source(": copy"));
    for bound in ["", ": drop"] {
        let (_, refused) = refusals(&source(bound));
        assert!(
            matches!(refused.as_slice(), [error, ..] if error.clause == "O3"),
            "{refused:?}"
        );
    }
}

/// The types that stand for a parameter and for an associated type have the
/// kinds of the bounds, and are fault-releasable as [T3] says of the kinds.
/// Those of a program without bounds stay `must`.
#[test]
fn the_abstract_types_have_the_kinds_of_the_bounds_t1a() {
    let source = "trait placed\n│ type item: copy\n│ type key: drop\n│ type rest\n╵\n\ncontrol all<a, b: copy, c: drop, d: placed, e: copy + placed, f: drop + placed>(a: &a, b: &b, c: &c, d: &d, e: &e, f: &f) ■ done\n│ ■ done\n╵\n\nstruct free<t> {value: t}\n\nstruct bound<t: drop> {value: t}\n";
    let (_, templates) = read(source);
    let templates = templates.expect("generic declarations");
    let kinds: BTreeMap<&str, (Kind, bool)> = templates
        .resources
        .iter()
        .map(|r| (r.name.as_str(), (r.kind, r.is_fault_releasable())))
        .collect();
    let (copy, drop, must) = ((Kind::Copy, true), (Kind::Drop, true), (Kind::Must, false));
    let mut expected = BTreeMap::from([
        ("‹all.a›", must),
        ("‹all.b›", copy),
        ("‹all.c›", drop),
        ("‹all.d›", must),
        ("‹all.e›", copy),
        ("‹all.f›", drop),
        ("‹free.t›", must),
        ("‹bound.t›", drop),
    ]);
    for (item, key, rest) in [
        ("‹all.d.item›", "‹all.d.key›", "‹all.d.rest›"),
        ("‹all.e.item›", "‹all.e.key›", "‹all.e.rest›"),
        ("‹all.f.item›", "‹all.f.key›", "‹all.f.rest›"),
    ] {
        expected.extend([(item, copy), (key, drop), (rest, must)]);
    }
    assert_eq!(kinds, expected);
    let kind = |name: &str| {
        let st = templates.structs.iter().find(|st| st.name == name);
        st.unwrap_or_else(|| panic!("no {name}")).kind
    };
    assert_eq!(kind("free⟨‹free.t›⟩"), Kind::Must);
    assert_eq!(kind("bound⟨‹bound.t›⟩"), Kind::Drop);
}

/// A view under `iterator` is at most `drop`, so that kind adds nothing.
/// Under `copy` the abstract view holds its shared borrow alone: generic code
/// uses it again, and a view with an exclusive borrow is refused, whose run
/// is stuck where nothing asks for the kind.
#[test]
fn a_kind_before_iterator_says_whether_the_view_is_copied_u29() {
    let trait_file = include_str!("iterators/trait.rails");
    let views = &trait_file[..trait_file
        .find("┄ The view is moved")
        .expect("the generic code")];
    let source = |bound: &str, exclusive: bool| {
        let mut out = format!(
            "{views}control reuse<p: {bound}>(source: p) ■ counted {{n: usize}}\n│ ~a := source\n│ ~b := source\n│ ~n: usize := 0\n│ Δ a.next(): found {{x}} → n ← n +| 1 │ finished\n│ Δ b.next(): found {{y}} → n ← n +| 1 │ finished\n│ ■ counted {{n}}\n╵\n\n"
        );
        out.push_str(if exclusive {
            "control ends(values: [u32]) ■ counted {n: usize}\n│ ~seen: [u32] := []\n│ ■ Δ reuse(marked {&values, 0, &~seen}): counted\n╵\n\n//! run ends([4, 5]) => stuck X2 E-Var\n"
        } else {
            "control ends(values: [u32]) ■ counted {n: usize}\n│ ■ Δ reuse(cursor {&values, 0}): counted\n╵\n\n//! run ends([4, 5]) => done counted {2}\n"
        });
        out
    };
    done_and_accepted("copy", &source("copy + iterator", false));
    for bound in ["iterator", "drop + iterator"] {
        let (_, refused) = refusals(&source(bound, false));
        assert!(
            matches!(refused.as_slice(), [error] if error.clause == "O2"),
            "{refused:?}"
        );
        let report = script::check_surface(&source(bound, true));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.stuck.iter().collect::<Vec<_>>(), ["X2 E-Var"]);
    }
    not_read(
        "U29",
        "the type parameter `p` of `reuse` takes a type of the kind `copy`, and `marked` has the kind `drop`",
        &source("copy + iterator", true),
    );
    // What the abstract view is made of.
    for (bound, kind, fields) in [
        ("copy + iterator", Kind::Copy, 1),
        ("drop + iterator", Kind::Drop, 2),
        ("iterator", Kind::Drop, 2),
    ] {
        let (_, templates) = read(&format!(
            "control unused<p: {bound}>(source: p) ■ done\n│ ■ done\n╵\n"
        ));
        let templates = templates.expect("generic declarations");
        let [view] = templates.structs.as_slice() else {
            panic!("one abstract view");
        };
        assert_eq!((view.kind, view.fields.len()), (kind, fields), "{bound}");
    }
}

/// A control of a trait is no function of its receiver for the checker, not
/// even where the receiver is `copy` ([I10]): an implementation may `run`
/// tasks, which end in the order that the turns give. Two calls then answer
/// differently, and a program that says they do not is stuck.
#[test]
fn a_control_of_a_trait_is_no_function_of_a_copy_receiver_i10() {
    let source = "trait judge\n│ control pick(rule: &self) ■ got {n: u32}\n╵\n\ncopy struct racer {n: u32}\n\nasync control member(n: u32) ■ done {n: u32}\n│ ■ done {n}\n╵\n\nasync control race() ■ won {n: u32}\n│ ~pool: tasks<member> := tasks()\n│ spawn member(1) into pool\n│ spawn member(2) into pool\n│ Δ await next pool: done {n} │ empty → ■ won {0}\n│ cancel pool\n│ Δ await next pool: done {second} │ empty → ■ won {n}\n│ Δ await next pool: done {third} │ empty\n│ ■ won {n}\n╵\n\nimplement judge for racer\n│ control pick(rule: &racer) ■ got {n: u32}\n│ │ Δ run race(): won {n}\n│ │ ■ got {n}\n│ ╵\n╵\n\ncontrol twice<r: copy + judge>(rule: r) ■ same\n│ Δ rule.pick(): got {a}\n│ Δ rule.pick(): got {b}\n│ ? a ≠ b → ⊥\n│ ■ same\n╵\n\ncontrol sticks() ■ same\n│ ■ Δ twice(racer {4}): same\n╵\n\n//! run sticks() turns [0] => done same\n//! run sticks() turns [1] => stuck X6 E-Impossible\n";
    let report = script::check_surface(source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let (_, refused) = refusals(source);
    assert!(
        matches!(refused.as_slice(), [error] if error.clause == "P6"),
        "{refused:?}"
    );
}

/// `copy` and `drop` name a kind in a bound, unless a dot follows, and are no
/// reserved words elsewhere; no trait has one of them as its name.
#[test]
fn the_names_of_the_kinds_are_no_reserved_words_u29() {
    done_and_accepted(
        "names",
        "control drop<copy: copy>(copy: copy) ■ done {drop: copy}\n│ ■ done {copy}\n╵\n\ncontrol ends(copy: u32) ■ done {drop: u32}\n│ ■ Δ drop(copy): done\n╵\n\n//! run ends(4) => done done {4}\n",
    );
    for (words, source) in [
        (
            "line 1: `drop` names a kind in a bound, and no trait has the name",
            "trait drop\n│ type item\n╵\n",
        ),
        (
            "line 1: `copy` names a kind in a bound, and no trait has the name",
            "pub trait copy\n│ type item\n╵\n",
        ),
        (
            "line 1: a bound names one kind",
            "control c<t: copy + drop>(x: t) ■ done\n│ ■ done\n╵\n",
        ),
        (
            "line 1: a bound is a kind, a trait, or a kind before one trait: `copy + t`",
            "control c<t: placed + copy>(x: t) ■ done\n│ ■ done\n╵\n",
        ),
        (
            "line 1: a bound is a kind, a trait, or a kind before one trait: `copy + t`",
            "control c<t: copy + placed + other>(x: t) ■ done\n│ ■ done\n╵\n",
        ),
        (
            "line 2: the associated type `item` is bound by a kind, `copy` or `drop`",
            "trait placed\n│ type item: must\n╵\n",
        ),
        (
            "line 8: the trait bounds the type `item`, and an implementation gives it",
            "trait placed\n│ type item: copy\n╵\n\nstruct by {n: u32}\n\nimplement placed for by\n│ type item: copy := u32\n╵\n",
        ),
    ] {
        not_read("U29", words, source);
    }
    not_read(
        "U25",
        "`must` is no trait",
        "control c<t: must>(x: t) ■ done {x: t}\n│ ■ done {x}\n╵\n",
    );
}

/// The formatter writes one space on each side of `+` and after `:`, keeps a
/// line that the author broke at any part of a bound, and what it writes is
/// its own canonical text.
#[test]
fn the_formatter_writes_the_bounds_u29() {
    let format = |source: &str| {
        let out = surface::format(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
        assert_eq!(surface::format(&out).expect("formats"), out);
        out
    };
    assert_eq!(
        format(
            "trait placed\n│ type  item :copy\n│ type key:drop\n│ type rest\n╵\nstruct s<a:copy,b : drop+placed,c:placed , d> {a: a}\n"
        ),
        "trait placed\n│ type item: copy\n│ type key: drop\n│ type rest\n╵\nstruct s<a: copy, b: drop + placed, c: placed, d> {a: a}\n"
    );
    // The trait is one of the file or of an import, whose dot can be broken.
    for source in [
        "control c<\n    t: copy\n    + placed>(x: t) ■ done\n│ ■ done\n╵\n",
        "control c<t: copy +\n    placed>(x: t) ■ done\n│ ■ done\n╵\n",
        "control c<t:\n    copy + placed>(x: t) ■ done\n│ ■ done\n╵\n",
        "control c<t\n    : drop>(x: t) ■ done\n│ ■ done\n╵\n",
    ] {
        let source = format!("trait placed\n│ type item\n╵\n\n{source}");
        assert_eq!(format(&source), source);
    }
    let library = "pub trait placed\n│ type item: copy\n╵\n";
    let imported = "import \"lib.rails\" as lib\n\ncontrol c<t: copy +\n    lib\n    .placed>(x: t) ■ done\n│ ■ done\n╵\n";
    let formatted = surface::format_with_files("main.rails", &mut |path| {
        Ok(if path == "main.rails" {
            imported
        } else {
            library
        }
        .to_string())
    });
    assert_eq!(formatted.expect("formats"), imported);
    for source in [
        "trait placed\n│ type item:\n│     copy\n╵\n",
        "trait placed\n│ type item\n│     : copy\n╵\n",
    ] {
        assert_eq!(format(source), source);
    }
}

/// A bound of another file is held as one of the entry, and a message names
/// the declarations as the entry file does ([U21]).
#[test]
fn a_bound_of_an_imported_declaration_is_held_u29() {
    let library = "pub trait placed\n│ type item: copy\n│ control first(rule: &self) ■ got {value: item}\n╵\n\npub struct two<t: copy> {a: t, b: t}\n\npub control both<t: copy, order: drop + placed>(x: t, rule: order) ■ got {a: t, b: t}\n│ ■ got {x, x}\n╵\n";
    let read = |entry: &str| {
        let entry = format!("import \"lib.rails\" as lib\n\nstruct by {{n: u32}}\n\n{entry}");
        let report = script::check_surface_with_files("main.rails", &entry, &mut |path| {
            Ok(if path == "main.rails" {
                &entry
            } else {
                library
            }
            .to_string())
        });
        report.failures.join("\n")
    };
    // `drop` before a dot is the name of an import.
    let named = "import \"lib.rails\" as drop\n\nstruct by {n: u32}\n\nimplement drop.placed for by\n│ type item := u32\n│ control first(rule: &by) ■ got {value: u32}\n│ │ ■ got {rule.n}\n│ ╵\n╵\n\ncontrol c<t: drop.placed, u: copy + drop.placed>(x: &t, y: &u) ■ done\n│ ■ done\n╵\n\ncontrol d(x: by) ■ got {a: by, b: by}\n│ ■ Δ drop.both(x, x): got\n╵\n";
    let report = script::check_surface_with_files("main.rails", named, &mut |path| {
        Ok(if path == "main.rails" { named } else { library }.to_string())
    });
    assert_eq!(
        report.failures,
        [
            "the program is refused: line 17: the type parameter `t` of `drop.both` takes a type of the kind `copy`, and `by` has the kind `drop` [U29]"
        ]
    );
    let implement = |item: &str, value: &str| {
        format!(
            "implement lib.placed for by\n│ type item := {item}\n│ control first(rule: &by) ■ got {{value: {item}}}\n│ │ ■ got {{{value}}}\n│ ╵\n╵\n\n"
        )
    };
    let good = implement("u32", "rule.n");
    let call = |x: &str| {
        format!(
            "{good}control c(p: lib.two<u32>) ■ done\n│ Δ lib.both({x}, by {{4}}): got {{a, b}}\n│ ■ done\n╵\n"
        )
    };
    assert_eq!(read(&call("p.a")), "");
    for (words, entry) in [
        (
            "line 13: the type parameter `t` of `lib.both` takes a type of the kind `copy`, and `string` has the kind `drop` [U29]",
            call("\"x\""),
        ),
        (
            "line 5: the type parameter `t` of `lib.two` takes a type of the kind `copy`, and `by` has the kind `drop` [U29]",
            "control c(p: lib.two<by>) ■ done\n│ ■ done\n╵\n".to_string(),
        ),
        (
            "line 6: the associated type `item` of `lib.placed` has the kind `copy`, and `string` has the kind `drop` [U29]",
            implement("string", "\"x\""),
        ),
    ] {
        assert_eq!(
            read(&entry),
            format!("the program is refused: {words}"),
            "{entry}"
        );
    }
}
