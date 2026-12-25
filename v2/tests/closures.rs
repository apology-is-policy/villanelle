//! Callable parameters and lambdas (phase 5, the author's choices of 9
//! December 2026): [W14], [W15] and the closed program of section 4.3 of
//! the core, in the oracle, the erased semantics and compiled code, and the
//! checker of them: a control with a callable parameter is checked once,
//! with a symbol for each ([I8], [I10]), and each lambda where it is given
//! ([P9]); and their Rails form ([U27] of the surface).

use villanelle_v2::codegen::{NativeRunSpec, run_native_batch};
use villanelle_v2::host::Script;
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, run};
use villanelle_v2::{certificate, check, erased, expand, script, surface, text};

const CLAUSES: &str = include_str!("closures/e_callable.core");

#[test]
fn callable_parameters_run_as_their_closed_instances_w14_w15() {
    let report = script::check(CLAUSES);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!(report.runs, 27);
    // Every run that is not stuck is compared with the erased semantics.
    assert_eq!(report.compared, 22);
    let stuck: Vec<&str> = report.stuck.iter().map(String::as_str).collect();
    assert_eq!(stuck, ["X2 E-Var", "X7 E-Arith", "X7 E-Exit"]);
}

#[test]
fn the_core_text_of_callable_parameters_reads_back_as_it_prints() {
    let first = text::parse(CLAUSES).expect("reads").print();
    let second = text::parse(&first)
        .unwrap_or_else(|error| panic!("{error}\n{first}"))
        .print();
    assert_eq!(first, second);
    assert!(first.contains("(u32, u32) → u32"), "{first}");
    assert!(first.contains("(u32) ■ {small │ large}"), "{first}");
    assert!(first.contains("(sum, v) ↦ sum + v * scale"), "{first}");
    // The word form reads as the glyphs.
    let words = first.replace('↦', "|->");
    assert_eq!(text::parse(&words).expect("reads").print(), first);
}

const CHECKED: &str = include_str!("closures/checked_callable.core");

/// The checker accepts the file whose runs are all done, and the kernel
/// validates every certificate again, from the checker's queries and from
/// the text of [V5], whose terms include the symbols of callable parameters.
#[test]
fn the_checker_checks_a_control_with_callable_parameters_once_and_each_lambda_where_it_is_given_i8_i10_p9()
 {
    let report = script::check(CHECKED);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (19, 19));
    assert!(report.stuck.is_empty());
    let program = villanelle_v2::load(CHECKED).expect("resolves");
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    checked
        .revalidate()
        .unwrap_or_else(|error| panic!("{error}"));
    let text = checked.certificate_text().expect("written");
    assert_eq!(certificate::validate(&text), Ok(checked.certificates.len()));
    // The text reads back as the terms that the checker wrote.
    let bodies = certificate::read(&text).expect("read").bodies;
    let written: Vec<_> = (checked.bodies.iter().enumerate())
        .filter(|(position, _)| checked.certificates.iter().any(|c| c.body == *position))
        .map(|(_, solver)| &solver.terms)
        .collect();
    assert_eq!(bodies.len(), written.len());
    for (body, terms) in bodies.iter().zip(written) {
        assert_eq!(&body.terms, terms);
    }
    assert!(
        checked.certificates.len() >= 190,
        "{}",
        checked.certificates.len()
    );
    for symbol in [
        "parameter-call",
        "parameter-alt",
        "parameter-pay",
        "pure-alt",
    ] {
        assert!(text.contains(symbol), "{symbol}");
    }
}

/// Each program is stuck in a run of the oracle, and the checker refuses it
/// by the clause named ([I8], [I10], [I12], [P9], [L1], [O2]).
const STUCK_AND_REFUSED: &[(&str, &str, &str)] = &[
    ("reject_p4_condition_of_a_symbol", "P4", "claims"),
    ("reject_p1_symbol_on_other_arguments", "P1", "unequal"),
    ("reject_p5_lambda_divides_by_a_capture", "P5", "divided"),
    ("reject_p3_lambda_calls_a_function", "P3", "through"),
    (
        "reject_p3_precondition_calls_a_parameter",
        "P3",
        "by_positive",
    ),
    ("reject_p4_condition_read_with_a_lambda", "P4", "divided"),
    (
        "reject_p6_control_parameter_on_other_operands",
        "P6",
        "halved",
    ),
    ("reject_p6_instances_of_two_controls", "P6", "two"),
    ("reject_p6_instances_of_two_lambdas", "P6", "two"),
    ("reject_p1_payload_on_other_operands", "P1", "halved"),
    ("reject_l3_capture_beside_an_exclusive_loan", "L3", "caller"),
    (
        "reject_o2_capture_of_a_moved_name",
        "O2",
        "moves_then_lends",
    ),
    (
        "reject_p4_captured_outcome_of_an_instance",
        "P4",
        "captured",
    ),
];

fn closures_file(name: &str) -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/closures")
        .join(format!("{name}.core"));
    std::fs::read_to_string(path).expect("a file of the closures")
}

#[test]
fn each_obligation_of_a_callable_parameter_is_refused_where_a_run_is_stuck() {
    for (name, clause, control) in STUCK_AND_REFUSED {
        let source = closures_file(name);
        let report = script::check(&source);
        assert!(
            report.failures.is_empty(),
            "{name}: {}",
            report.failures.join("\n")
        );
        assert!(!report.stuck.is_empty(), "{name}: no run is stuck");
        let program = villanelle_v2::load(&source).expect("resolves");
        let Err(error) = check::check(&program) else {
            panic!("{name}: accepted");
        };
        assert_eq!(
            (error.clause, error.control.as_str()),
            (*clause, *control),
            "{name}: {error}"
        );
    }
}

/// [P9]: a parameter of a lambda is a fresh name of its type, whatever the
/// operands of the control: the checker asks for more where no run is
/// stuck, as the author chose.
#[test]
fn a_parameter_of_a_lambda_is_any_value_of_its_type_p9() {
    let source = closures_file("reject_p5_lambda_parameter_is_any_value");
    let report = script::check(&source);
    assert!(report.failures.is_empty() && report.stuck.is_empty() && report.runs == 1);
    let program = villanelle_v2::load(&source).expect("resolves");
    let Err(error) = check::check(&program) else {
        panic!("accepted");
    };
    assert_eq!(
        (error.clause, error.control.as_str()),
        ("P5", "by_lambda"),
        "{error}"
    );
}

/// Theorem 4 expands no call of a control with a callable parameter: it runs
/// as the instance its operands give.
#[test]
fn expansion_keeps_the_calls_of_controls_with_callable_parameters() {
    let tree = text::parse(CLAUSES).expect("reads");
    let expansion = expand::expansion(&tree).expect("expands");
    let kept: Vec<String> = expansion
        .kept
        .iter()
        .filter(|kept| kept.reason == expand::Reason::Callable)
        .map(|kept| kept.callee.clone())
        .collect();
    for callee in ["apply_twice", "count_small", "fold", "first", "repeat"] {
        assert!(kept.iter().any(|name| name == callee), "{callee}: {kept:?}");
    }
    let program = villanelle_v2::resolve::resolve(&expansion.program).expect("resolves");
    for (entry, arguments, value) in [("by_lambda", [3, 4], 11), ("both", [3, 4], 11)] {
        let arguments = arguments
            .iter()
            .map(|n| villanelle_v2::oracle::Value::Int(Int::from_u64(*n)))
            .collect();
        let ran = run(
            &program,
            entry,
            arguments,
            &mut Script::default(),
            &Config::default(),
        );
        let End::Done { payload, .. } = &ran.end else {
            panic!("{entry}: {}", ran.end);
        };
        assert_eq!(
            payload[0],
            villanelle_v2::oracle::Value::Int(Int::from_u64(value))
        );
    }
}

/// A callable parameter hides the control of its name in its control's
/// body ([W14]): Theorem 4 takes a decision on it for no call of that
/// control, and puts in place no callee that decides on that control, where
/// the parameter would take the decision (`expand::Reason::Hidden`); `look`
/// reaches itself, so the decision on it stays in `probe`. The expanded
/// program runs as the program does.
#[test]
fn expansion_puts_in_place_no_control_that_a_callable_parameter_hides_w14() {
    const HIDDEN: &str = "\
control look(x : u32) ■ { gone }
⊤ ▷ t : ? x = 0
t.true ▷ ■ gone
⊤ ▷ r : Δ look(x - 1) ▸ gone
⊤ ▷ ■ gone

control probe(x : u32) ■ { fine {seen : u32} }
⊤ ▷ g : Δ look(x) ▸ gone
⊤ ▷ ■ fine {x}

control found(x : u32) ■ { hit {at : u32} │ miss }
⊤ ▷ t : ? x < 10
t.true ▷ ■ hit {x}
⊤ ▷ ■ miss

control look_twice(look : (u32) ■ { hit {at : u32} │ miss }, x : u32) ■ { seen {at : u32} │ unseen }
⊤ ▷ p : Δ probe(x) ▸ fine {y}
⊤ ▷ d : Δ look(y) ▸ hit {at} │ miss
d.miss ▷ ■ unseen
⊤ ▷ ■ seen {at}

control looked(x : u32) ■ { seen {at : u32} │ unseen }
⊤ ▷ r : Δ look_twice(found, x) ▸ seen {at} │ unseen
r.unseen ▷ ■ unseen
⊤ ▷ ■ seen {at}
";
    let tree = text::parse(HIDDEN).expect("reads");
    let expansion = expand::expansion(&tree).expect("expands");
    let kept: Vec<(String, String, expand::Reason)> = expansion
        .kept
        .iter()
        .map(|kept| (kept.holder.clone(), kept.callee.clone(), kept.reason))
        .collect();
    assert_eq!(
        kept,
        [
            ("look", "look", expand::Reason::Recursive),
            ("probe", "look", expand::Reason::Recursive),
            ("look_twice", "probe", expand::Reason::Hidden),
            ("looked", "look_twice", expand::Reason::Callable),
        ]
        .map(|(holder, callee, reason)| (holder.to_string(), callee.to_string(), reason))
    );
    let original = villanelle_v2::resolve::resolve(&tree).expect("resolves");
    let program = villanelle_v2::resolve::resolve(&expansion.program).expect("resolves");
    for x in [4, 40] {
        let arguments = vec![villanelle_v2::oracle::Value::Int(Int::from_u64(x))];
        let expected = run(
            &original,
            "looked",
            arguments.clone(),
            &mut Script::default(),
            &Config::default(),
        );
        let ran = run(
            &program,
            "looked",
            arguments,
            &mut Script::default(),
            &Config::default(),
        );
        assert!(matches!(ran.end, End::Done { .. }), "{}", ran.end);
        assert_eq!(format!("{}", ran.end), format!("{}", expected.end));
    }
    // In `callable.rails` the control `look` does not reach itself: the
    // decision on the parameter `look` is still no call of it.
    let tree = surface::elaborate(RAILS).expect("reads");
    let expansion = expand::expansion(&tree).expect("expands");
    assert!(
        expansion.kept.iter().all(|kept| kept.callee != "look"),
        "{:?}",
        expansion.kept
    );
}

/// The program, each with the clause that refuses it.
const REFUSED: &[(&str, &str)] = &[
    // [W14]: where a callable type occurs.
    (
        "W14",
        "function f(g : (u32) → u32) : u32 := 0\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "extern control e(g : (u32) → u32) ■ { out }\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "async control a(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "struct s {g : (u32) → u32}\ncontrol c() ■ { out }\n⊤ ▷ ■ out",
    ),
    ("W14", "control c() ■ { out {v : (u32) → u32} }\n⊤ ▷ ⊥"),
    // [W14]: the types of a callable type.
    ("W14", "control c(g : (string) → u32) ■ { out }\n⊤ ▷ ■ out"),
    ("W14", "control c(g : (u32) → &u32) ■ { out }\n⊤ ▷ ■ out"),
    (
        "W14",
        "control c(g : (u32) ■ { a {v : &u32} │ b }) ■ { out }\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "extern resource r\ncontrol c(g : (&r) ■ { a │ b }) ■ { out }\n⊤ ▷ ■ out",
    ),
    // [W14]: a callable parameter is called and passed on, and nothing else.
    (
        "W14",
        "control c(g : (u32) → u32) ■ { out {v : u32} }\n⊤ ▷ x := g\n⊤ ▷ ■ out {0}",
    ),
    (
        "W14",
        "control d(v : u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c(g : (u32) → u32) ■ { out }\n⊤ ▷ r : Δ d(g) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control c(t : (u32) ■ { a │ b }) ■ { out {v : bool} }\n⊤ ▷ ■ out {t(1)}",
    ),
    (
        "W14",
        "control c(g : (u32) → u32) ■ { out }\n⊤ ▷ r : Δ g(1) ▸ a\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control c(t : (u32) ■ { a │ b }) ■ { out }\n⊤ ▷ o := capture t(1)\n⊤ ▷ r : Δ outcome(o) ▸ a │ b\n⊤ ▷ ■ out",
    ),
    // [W14]: the operand for a callable parameter.
    (
        "W14",
        "function inc(x : u32) ⊢ x < 9 : u32 := x + 1\ncontrol t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(inc) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "function inc(x : u8) : u8 := x\ncontrol t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(inc) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(3) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ■ { large │ small }\n⊤ ▷ ■ small\ncontrol t(g : (u32) ■ { small │ large }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ■ { small │ large {v : u8} }\n⊤ ▷ ■ small\ncontrol t(g : (u32) ■ { small │ large {v : u32} }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ⊢ x < 9 ■ { small │ large }\n⊤ ▷ ■ small\ncontrol t(g : (u32) ■ { small │ large }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ■ { small ⇐ x < 10 │ large }\n⊤ ▷ t : ? x < 10\nt.true ▷ ■ small\n⊤ ▷ ■ large\ncontrol t(g : (u32) ■ { small │ large }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ■ { small │ large } faults\n⊤ ▷ ■ small\ncontrol t(g : (u32) ■ { small │ large }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "extern control k(x : u32) ■ { small │ large }\ncontrol t(g : (u32) ■ { small │ large }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ■ { small │ large } uses io\n⊤ ▷ ■ small\ncontrol t(g : (u32) ■ { small │ large }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out } uses io\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control k(x : u32) ■ { small │ large }\n⊤ ▷ ■ small\ncontrol t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol u(h : (u32) → bool) ■ { out }\n⊤ ▷ r : Δ t(h) ▸ out\n⊤ ▷ ■ out",
    ),
    // [W15]: where a lambda is written, and what it captures.
    (
        "W15",
        "control c() ■ { out {v : u32} }\n⊤ ▷ x := y ↦ y\n⊤ ▷ ■ out {0}",
    ),
    (
        "W15",
        "control t(g : (u32) ■ { a │ b }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(y ↦ true) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W15",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t((a, b) ↦ a) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W15",
        "control t(g : (u32, u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t((a, a) ↦ a) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W15",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c(v : &~u32) ■ { out }\n⊤ ▷ r : Δ t(y ↦ y + v) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W15",
        "view struct w {r : &u32}\ncontrol t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c(v : w) ■ { out }\n⊤ ▷ r : Δ t(y ↦ y + v.r) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W15",
        "function double(x : u32) : u32 := x * 2\ncontrol t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(y ↦ double(z ↦ z)) ▸ out\n⊤ ▷ ■ out",
    ),
    // A lambda calls no callable parameter ([W14]).
    (
        "W14",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c(h : (u32) → u32) ■ { out }\n⊤ ▷ r : Δ t(y ↦ h(y)) ▸ out\n⊤ ▷ ■ out",
    ),
    // [C1]: the types of a call of a parameter and of a lambda's body.
    (
        "C1",
        "control c(g : (u32) → u32) ■ { out {v : bool} }\n⊤ ▷ ■ out {g(1)}",
    ),
    (
        "C1",
        "control c(g : (u32) → u32) ■ { out {v : u32} }\n⊤ ▷ ■ out {g(1, 2)}",
    ),
    (
        "C1",
        "control c(g : (u32) → u32) ■ { out {v : u32} }\n⊤ ▷ ■ out {g(true)}",
    ),
    (
        "C1",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(y ↦ y = 1) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "C1",
        "control t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(nowhere) ▸ out\n⊤ ▷ ■ out",
    ),
    // [C1]: a lambda for a float function type gives that float, and a
    // function given by name has the precision of each parameter.
    (
        "C1",
        "control t(g : (i8) → f32) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(m ↦ f64(m)) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "function scale(x : f64, k : f64) : f64 := x * k\ncontrol t(g : (f64, f32) → f64) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(scale) ▸ out\n⊤ ▷ ■ out",
    ),
    // [W14]: and a control given for a control type, likewise.
    (
        "W14",
        "control k(x : f32) ■ { a │ b }\n⊤ ▷ ■ a\ncontrol t(g : (f64) ■ { a │ b }) ■ { out }\n⊤ ▷ ■ out\ncontrol c() ■ { out }\n⊤ ▷ r : Δ t(k) ▸ out\n⊤ ▷ ■ out",
    ),
    (
        "W14",
        "function double(x : u32) : u32 := x * 2\ncontrol t(g : (u32) → u32) ■ { out }\n⊤ ▷ ■ out\nboundary b(n : u32) {\n    ⊤ ▷ r : Δ t(double) ▸ out\n    ⊤ ▷ terminate\n} contingency (m : string) {\n    ⊤ ▷ terminate\n}\ncontrol c() ■ { out }\n⊤ ▷ supervise b(1)\n⊤ ▷ ■ out",
    ),
    // [W14]: nor taken into the care of a boundary, so no contingency
    // calls one.
    (
        "W14",
        "control c(t : (u32) ■ { a │ b }) ■ { out }\n⊤ ▷ x : boundary {\n    ⊤ ▷ ■ out\n} contingency [t] {\n    ⊤ ▷ r : Δ t(1) ▸ a │ b\n    ⊤ ▷ escalate\n}",
    ),
];

#[test]
fn each_misuse_of_a_callable_parameter_is_refused_by_its_clause_w14_w15_c1() {
    let mut failures = Vec::new();
    for (clause, source) in REFUSED {
        match villanelle_v2::load(source) {
            Ok(_) => failures.push(format!("accepted, [{clause}] expected:\n{source}")),
            Err(error) if !error.contains(&format!("[{clause}]")) => {
                failures.push(format!("{error}, [{clause}] expected:\n{source}"));
            }
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A control with callable parameters is invoked by a decision or a capture
/// in a defined control, and by nothing else ([W14]).
#[test]
fn a_control_with_a_callable_parameter_is_no_entry_of_a_run_w14() {
    let program = villanelle_v2::load(CLAUSES).expect("resolves");
    let arguments = vec![villanelle_v2::oracle::Value::Int(Int::from_u64(1))];
    let ran = run(
        &program,
        "apply_twice",
        arguments.clone(),
        &mut Script::default(),
        &Config::default(),
    );
    assert!(
        matches!(&ran.end, End::NotAnExecution(why) if why.contains("callable")),
        "{}",
        ran.end
    );
    let ran = erased::run(
        &program,
        "apply_twice",
        arguments,
        &mut Script::default(),
        &Config::default(),
    );
    assert!(
        matches!(&ran.end, erased::End::NotAnExecution(why) if why.contains("callable")),
        "{}",
        ran.end
    );
}

fn verify_native(label: &str, source: &str, usize_bits: u32) -> usize {
    let (program, specs) = script::native_runs(source).expect("native runs");
    let config = Config::with_usize_bits(usize_bits);
    let mut expected = Vec::new();
    for spec in &specs {
        let ran = run(
            &program,
            &spec.entry,
            spec.arguments.clone(),
            &mut Script {
                answers: spec.answers.iter().cloned().collect(),
            },
            &config,
        );
        let erased_ran = erased::run(
            &program,
            &spec.entry,
            spec.arguments.clone(),
            &mut Script {
                answers: spec.answers.iter().cloned().collect(),
            },
            &config,
        );
        let End::Done {
            alternative,
            payload,
        } = &ran.end
        else {
            panic!("{label}: {} ends {}", spec.entry, ran.end);
        };
        let end = erased::End::Done {
            alternative: alternative.clone(),
            payload: payload.clone(),
        };
        assert_eq!(format!("{}", erased_ran.end), format!("{end}"), "{label}");
        expected.push(end);
    }
    let specs: Vec<NativeRunSpec> = specs;
    for level in [0, 2] {
        let native = run_native_batch(&program, &specs, usize_bits, level)
            .unwrap_or_else(|error| panic!("{label} (usize {usize_bits}, -O{level}):\n{error}"));
        assert_eq!(native.len(), expected.len());
        for ((end, _), (wanted, spec)) in native.iter().zip(expected.iter().zip(&specs)) {
            assert_eq!(
                format!("{end}"),
                format!("{wanted}"),
                "{label} {} (usize {usize_bits}, -O{level})",
                spec.entry
            );
        }
    }
    specs.len()
}

/// Compiled code runs the closed program: each run of the clause file that
/// ends, at both widths and at -O0 and -O2, as the two semantics run it.
#[test]
fn callable_parameters_run_in_compiled_code_as_the_oracle_runs_them_w14_w15() {
    for bits in [32, 64] {
        assert_eq!(verify_native("e_callable", CLAUSES, bits), 22);
        assert_eq!(verify_native("checked_callable", CHECKED, bits), 19);
    }
}

const FLOATS: &str = include_str!("closures/float_callable.core");

/// Function types of floats ([W14], [C1]): a function given by name and
/// lambdas that capture an `f64` and an `f32`; and a control type that takes
/// an `f64` and gives an `f32`, for which a chooser is given by name and
/// decided on with −0.0 and NaN, which it does not find below zero. The checker accepts the file
/// and the kernel validates its certificates; each run ends as the oracle,
/// the erased semantics and compiled code at both widths, -O0 and -O2, say,
/// among them a signed zero, NaN, an f32 product rounded and one that
/// overflows to -inf.
#[test]
fn callable_parameters_of_float_types_run_in_compiled_code_as_the_oracle_runs_them() {
    let report = script::check(FLOATS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert!(report.stuck.is_empty());
    assert_eq!((report.runs, report.compared), (12, 12));
    let program = villanelle_v2::load(FLOATS).expect("resolves");
    check::check(&program)
        .expect("accepted")
        .revalidate()
        .expect("certificates replay");
    for bits in [32, 64] {
        assert_eq!(verify_native("float_callable", FLOATS, bits), 12);
    }
}

const RAILS: &str = include_str!("closures/callable.rails");

fn rails_path(name: &str) -> String {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/closures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// The core text of the program at `path`, with the runs of its file.
fn printed_with_runs(path: &str, source: &str) -> String {
    let elaborated = surface::elaborate_file(path).unwrap_or_else(|error| panic!("{error}"));
    let tree = elaborated
        .closed_program()
        .unwrap_or_else(|error| panic!("{error}"));
    let runs: Vec<&str> = source
        .lines()
        .filter(|line| line.starts_with("//! run"))
        .collect();
    format!("{}\n{}\n", tree.print(), runs.join("\n"))
}

/// [U27] Callable parameters in Rails: callable types `u32 → u32`,
/// `(u32, u32) → u32`, `&u32 → bool`, `() → u32` and `(u32) ■ K`, lambdas of
/// one, two and no parameters, named functions and controls, parameters
/// passed on, a decision on a parameter of control type and on a call of
/// one of function type to `bool`, and a call statement of one with one
/// alternative. Every run ends as the oracle and the erased semantics say,
/// in compiled code at both widths too; the checker accepts the file whole,
/// and its certificates validate again from their text. Across files, a
/// function of the entry file and `lib.halve` are given for a callable
/// parameter of an imported control, and the imported file gives its own
/// function and decides its own control in a bind, though the entry file
/// declares the same names (RS18).
#[test]
fn callable_parameters_in_rails_read_check_and_run_as_the_core_u27() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (20, 20));
    let program = surface::elaborate_file(&rails_path("callable.rails"))
        .unwrap_or_else(|error| panic!("{error}"))
        .resolve()
        .unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.certificates.len(), 193);
    let text = checked.certificate_text().expect("written");
    assert_eq!(certificate::validate(&text), Ok(193));

    let path = rails_path("modules.rails");
    let source = std::fs::read_to_string(&path).expect("modules.rails");
    let report = script::check_surface_entry(&path, &source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (4, 4));
    let program = surface::elaborate_file(&path)
        .unwrap_or_else(|error| panic!("{error}"))
        .resolve()
        .unwrap_or_else(|error| panic!("{error}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.certificates.len(), 53);

    for bits in [32, 64] {
        let printed = printed_with_runs(&rails_path("callable.rails"), RAILS);
        assert_eq!(verify_native("callable.rails", &printed, bits), 20);
        let printed = printed_with_runs(&path, &source);
        assert_eq!(verify_native("modules.rails", &printed, bits), 4);
    }
}

/// [U27], [G8], [G10]: the formatter writes a callable type and a lambda as
/// Rails does, one parameter without brackets, and keeps the files as they
/// are written; the word form reads as the glyphs.
#[test]
fn the_formatter_writes_callable_types_and_lambdas_in_rails_u27() {
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    for name in ["modules.rails", "lib/apply.rails"] {
        let source = std::fs::read_to_string(rails_path(name)).expect("reads");
        assert_eq!(
            surface::format_file(&rails_path(name)).expect("formats"),
            source,
            "{name}"
        );
    }
    let words = "\
control apply(f: u32 -> u32, step: (u32, u32) => u32, test: (u32) exit small | large) exits out
│ exit out
╵

control c(k: u32) where k >= 1 exits out
│ delta apply(y |-> y / k, (a, b) |-> if a < b => b | a, classify): out
│ exit out
╵

control named(test: &string -> bool) exits out
│ exit out
╵

control d() exits out
│ delta named(n |-> n.trim() == \"a\"): out
│ exit out
╵

control classify(x: u32) exits small | large
│ exit small
╵
";
    let glyphs = "\
control apply(f: u32 → u32, step: (u32, u32) → u32, test: (u32) ■ small │ large) ■ out
│ ■ out
╵

control c(k: u32) ⊢ k ≥ 1 ■ out
│ Δ apply(y ↦ y ÷ k, (a, b) ↦ ? a < b → b │ a, classify): out
│ ■ out
╵

control named(test: &string → bool) ■ out
│ ■ out
╵

control d() ■ out
│ Δ named(n ↦ n.trim() = \"a\"): out
│ ■ out
╵

control classify(x: u32) ■ small │ large
│ ■ small
╵
";
    assert_eq!(surface::format(words).expect("formats"), glyphs);
    assert_eq!(surface::format(glyphs).expect("formats"), glyphs);
    assert_eq!(
        surface::elaborate(words).expect("reads").print(),
        surface::elaborate(glyphs).expect("reads").print()
    );
}

/// Each misuse of a callable type or a lambda in Rails, with the clause that
/// refuses it and a part of its message: the reader's ([U27], [U7], [G8]),
/// and the core's, which the elaborated program meets ([W14], [W15], [C1],
/// [W10]).
#[test]
fn each_misuse_of_a_callable_parameter_in_rails_is_refused_u27() {
    let refused: &[(&str, &str, &str)] = &[
        (
            "U27",
            "in brackets",
            "control c(f: u32 ■ a │ b) ■ out\n│ ■ out\n╵\n",
        ),
        (
            "U27",
            "expected `→` or `■`",
            "control c(f: (u32)) ■ out\n│ ■ out\n╵\n",
        ),
        (
            "U27",
            "lists `a` twice",
            "control c(f: (u32) ■ a │ a) ■ out\n│ ■ out\n╵\n",
        ),
        (
            "U27",
            "no outcome group",
            "outcome g: a │ b\ncontrol c(f: (u32) ■ …g) ■ out\n│ ■ out\n╵\n",
        ),
        (
            "W14",
            "no condition",
            "control c(f: (u32) ■ a {v: u32} ⇐ v > 1 │ b) ■ out\n│ ■ out\n╵\n",
        ),
        (
            "G8",
            "expected `:=`",
            "function h(x: u32): u32 := x\ncontrol c() ■ out\n│ g: u32 → u32 := h\n│ ■ out\n╵\n",
        ),
        (
            "U7",
            "`medium` is not an alternative of `t`",
            "control c(t: (u32) ■ small │ large, x: u32) ■ out\n│ Δ t(x): small │ medium\n│ ■ out\n╵\n",
        ),
        (
            "U7",
            "`done` is not an alternative of `bool`",
            "control c(f: u32 → bool, x: u32) ■ out\n│ Δ f(x): done\n│ ■ out\n╵\n",
        ),
        (
            "W14",
            "only the type of a parameter of a control",
            "function f(g: u32 → u32): u32 := 0\ncontrol c() ■ out\n│ ■ out\n╵\n",
        ),
        (
            "W14",
            "is no value",
            "control c(f: u32 → u32) ■ out\n│ g := f\n│ ■ out\n╵\n",
        ),
        (
            "W14",
            "called only by a decision",
            "control c(t: (u32) ■ done, x: u32) ■ r {v: bool}\n│ ■ r {t(x)}\n╵\n",
        ),
        (
            "W14",
            "decided and not captured",
            "control c(t: (u32) ■ done, x: u32) ■ out\n│ o := capture t(x)\n│ Δ ▾o: done\n│ ■ out\n╵\n",
        ),
        (
            "W14",
            "has a precondition",
            "function d(x: u32) ⊢ x ≥ 1: u32 := 10 ÷ x\ncontrol a(f: u32 → u32) ■ out\n│ ■ out\n╵\ncontrol c() ■ out\n│ Δ a(d): out\n│ ■ out\n╵\n",
        ),
        (
            "W14",
            "is not of its type",
            "control k(x: u32) ■ large │ small\n│ ■ large\n╵\ncontrol a(t: (u32) ■ small │ large) ■ out\n│ ■ out\n╵\ncontrol c() ■ out\n│ Δ a(k): out\n│ ■ out\n╵\n",
        ),
        (
            "W15",
            "only as the operand for a parameter of function type",
            "control k(x: u32) ■ out\n│ ■ out\n╵\ncontrol c() ■ out\n│ k(y ↦ y)\n│ ■ out\n╵\n",
        ),
        (
            "W15",
            "an exclusive borrow",
            "control a(f: u32 → u32) ■ out\n│ ■ out\n╵\ncontrol c(r: &~u32) ■ out\n│ Δ a(y ↦ y + r): out\n│ ■ out\n╵\n",
        ),
        (
            "W15",
            "2 are written",
            "control a(f: u32 → u32) ■ out\n│ ■ out\n╵\ncontrol c() ■ out\n│ Δ a((y, z) ↦ y): out\n│ ■ out\n╵\n",
        ),
        (
            "C1",
            "`f` yields u32, and bool is expected",
            "control c(f: u32 → u32, x: u32) ■ out\n│ Δ f(x): true → ■ out │ false → ■ out\n╵\n",
        ),
        (
            "W10",
            "only in the body of an `async control`",
            "control c(t: (u32) ■ done, x: u32) ■ out\n│ Δ await t(x): done\n│ ■ out\n╵\n",
        ),
    ];
    let mut failures = Vec::new();
    for (clause, message, body) in refused {
        let source = format!("{body}\n//! reject {clause}\n");
        let report = script::check_surface(&source);
        if !report.failures.is_empty() || report.rejected.as_deref() != Some(*clause) {
            failures.push(format!(
                "[{clause}] expected, {:?} {:?}:\n{source}",
                report.rejected, report.failures
            ));
            continue;
        }
        let error = match surface::elaborate(&source) {
            Err(error) => error.to_string(),
            Ok(_) => villanelle_v2::load_surface(&source)
                .err()
                .unwrap_or_default(),
        };
        if !error.contains(message) {
            failures.push(format!("`{message}` expected in {error}:\n{source}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The obligations of a callable parameter in Rails are the core's: each
/// program is stuck in a run of the oracle, and the checker refuses it by
/// the clause named, in the control named ([P9], [P4]).
#[test]
fn a_program_in_rails_whose_lambda_is_stuck_is_refused_p9_p4() {
    let apply = "\
control apply_twice(f: u32 → u32, x: u32) ■ result {value: u32} ⇐ value = f(f(x))
│ ■ result {f(f(x))}
╵
";
    let programs: &[(&str, &str, &str)] = &[
        // [P9]: the lambda divides by a name that may be zero where it is
        // given.
        (
            "P5",
            "divided",
            "\
control divided(x: u32, k: u32) ■ result {value: u32}
│ v := apply_twice(y ↦ y ÷ k, x)
│ ■ result {v}
╵

//! run divided(12, 0) => stuck X7 E-Arith
",
        ),
        // [P4]: the condition, read with the lambda, does not hold.
        (
            "P4",
            "claims",
            "\
control claims(x: u32) ■ result {value: u32} ⇐ value = x ÷ 2
│ v := apply_twice(y ↦ y ÷ 2, x)
│ ■ result {v}
╵

//! run claims(3) => stuck X7 E-Exit
",
        ),
    ];
    for (clause, control, body) in programs {
        let source = format!("{apply}\n{body}");
        let report = script::check_surface(&source);
        assert!(
            report.failures.is_empty(),
            "{control}: {}",
            report.failures.join("\n")
        );
        assert!(!report.stuck.is_empty(), "{control}: no run is stuck");
        let program = villanelle_v2::load_surface(&source).expect("resolves");
        let Err(error) = check::check(&program) else {
            panic!("{control}: accepted");
        };
        assert_eq!(
            (error.clause, error.control.as_str()),
            (*clause, *control),
            "{error}"
        );
    }
}

/// [U27], [U24]: callable parameters of generic controls. The reference
/// program `first_match` runs on `search.txt` of the syntax lab, imported as
/// it is written there: a lambda that captures a local is given for
/// `accepts: &item → bool`, whose type the other argument gives, and a
/// control for `test: (&item) ■ matched │ skipped │ failed {reason: error}`,
/// whose type gives `error`. The other file gives a generic function and a
/// generic control by their names, each the instance that the parameter
/// types of the callable type give, type parameters that only a control's
/// payload, a function's result or a function's parameter types give, a
/// generic struct in a callable type, a callable parameter passed on from one
/// generic control to another, and a lambda over strings. Every run ends as the oracle and the
/// erased semantics say, in compiled code at both widths too; the checker
/// accepts each file whole, each instance and each generic declaration once,
/// as its abstract instance, in which a type parameter in a control type is
/// no resource ([W14]); and so it accepts the reference `search.txt` alone.
#[test]
fn generic_controls_take_callable_parameters_and_the_reference_programs_run_u27_u24() {
    for (name, runs, certificates) in [
        ("first_match.rails", 7, [49, 87]),
        ("generic_operands.rails", 19, [128, 219]),
    ] {
        let path = rails_path(name);
        let source = std::fs::read_to_string(&path).expect("a test file");
        let report = script::check_surface_entry(&path, &source);
        assert!(
            report.failures.is_empty(),
            "{name}: {}",
            report.failures.join("\n")
        );
        assert_eq!((report.runs, report.compared), (runs, runs), "{name}");
        let (program, templates) = villanelle_v2::load_surface_file_with_templates(&path)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(templates.is_some(), "{name}: generic declarations");
        let checked = villanelle_v2::check_with_templates(&program, templates.as_ref())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let counts: Vec<usize> = checked.iter().map(|c| c.certificates.len()).collect();
        assert_eq!(counts, certificates, "{name}");
        for bits in [32, 64] {
            let printed = printed_with_runs(&path, &source);
            assert_eq!(verify_native(name, &printed, bits), runs, "{name}");
        }
    }
    let printed = printed_with_runs(&rails_path("generic_operands.rails"), "");
    for used in [
        "always⟨u32⟩)",
        "keep⟨u32⟩)",
        "Δ outcome_of⟨u32, bool⟩(&x, checked)",
        "Δ outcome_of⟨u32, reason⟩(&x, coded)",
        "Δ first_pair⟨u32⟩(&values, left_small)",
        "Δ produce⟨u32⟩(seven)",
        "Δ ignores⟨u32⟩(even)",
        "Δ search__first⟨u32⟩(source, accepts)",
        "Δ search__first⟨string⟩(&texts, text ↦ len(text) ≥ least)",
    ] {
        assert!(printed.contains(used), "{used} in\n{printed}");
    }
    let reference = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../experiments/syntax_lab/rails/search.txt");
    let (program, templates) =
        villanelle_v2::load_surface_file_with_templates(&reference.to_string_lossy())
            .unwrap_or_else(|error| panic!("{error}"));
    let checked = villanelle_v2::check_with_templates(&program, templates.as_ref())
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(checked.last().map(|c| c.certificates.len()), Some(38));
}

/// [U27], [U20], [W14]: what a generic control with a callable parameter
/// refuses. A lambda gives a type parameter nothing; an instance whose
/// control type holds a resource is refused, though its abstract instance
/// is not, and the same program with a struct is accepted; a generic control
/// or function given by its name is the instance that the parameter types
/// give, refused when that instance is not of the callable type; a named
/// function is held to the type the other arguments give; and in the
/// abstract instance a parameter of a function type of a type parameter is
/// not `copy`.
#[test]
fn each_misuse_of_a_callable_parameter_of_a_generic_control_is_refused_u27() {
    let resource = "\
extern resource ticket

control issue(x: &u32) ■ ok │ bad {reason: ticket}
│ ■ ok
╵

control g<e>(x: u32, test: (&u32) ■ ok │ bad {reason: e}) ■ fine │ bad {reason: e}
│ Δ test(x)
│ ├ ok  → ■ fine
│ └ bad → ■
╵

control c(x: u32) ■ fine │ bad {reason: ticket}
│ Δ g(x, issue)
│ ├ fine → ■ fine
│ └ bad  → ■
╵
";
    let refused: &[(&str, &str, String)] = &[
        (
            "U20",
            "the type parameter `t` of `only` is not given by the types of its arguments",
            "control only<t>(f: &t → bool) ■ done\n│ ■ done\n╵\n\n\
             control c() ■ done\n│ only(x ↦ true)\n│ ■ done\n╵\n"
                .to_string(),
        ),
        (
            "W14",
            "a control type holds the resource type ticket",
            resource.to_string(),
        ),
        (
            "W14",
            "the control `keep⟨u32⟩` is not of its type",
            "control keep<t>(x: &t) ■ skipped │ matched\n│ ■ matched\n╵\n\n\
             control decide_by(value: &u32, test: (&u32) ■ matched │ skipped) ■ yes │ no\n\
             │ Δ test(value)\n│ ├ matched → ■ yes\n│ └ skipped → ■ no\n╵\n\n\
             control c(x: u32) ■ yes │ no\n│ Δ decide_by(x, keep)\n│ ├ yes → ■ yes\n│ └ no  → ■ no\n╵\n"
                .to_string(),
        ),
        (
            "W14",
            "the function `wrap⟨u32⟩` is not of the type (&u32) → bool",
            "function wrap<t>(x: &t): u32 := 0\n\n\
             control count(values: &[u32], accepts: &u32 → bool) ■ done\n│ ■ done\n╵\n\n\
             control c(values: [u32]) ■ done\n│ count(values, wrap)\n│ ■ done\n╵\n"
                .to_string(),
        ),
        (
            "W14",
            "the function `wide` is not of the type (&u32) → bool",
            "function wide(x: &u16): bool := x > 3\n\n\
             control same<t>(a: &t, f: &t → bool) ■ yes │ no\n│ ? f(a) → ■ yes\n│ ■ no\n╵\n\n\
             control c(x: u32) ■ yes │ no\n│ Δ same(x, wide)\n│ ├ yes → ■ yes\n│ └ no  → ■ no\n╵\n"
                .to_string(),
        ),
        (
            "W14",
            "the type ‹by_value.t›, which is not `copy` or `&τ`",
            "control by_value<t>(x: &t, f: t → bool) ■ done\n│ ■ done\n╵\n".to_string(),
        ),
    ];
    let mut failures = Vec::new();
    for (clause, message, source) in refused {
        let error = match villanelle_v2::load_surface_with_templates(source) {
            Err(error) => error,
            Ok((program, templates)) => {
                match villanelle_v2::check_with_templates(&program, templates.as_ref()) {
                    Err(error) => error.to_string(),
                    Ok(_) => String::from("accepted"),
                }
            }
        };
        if !error.contains(message) || !error.contains(&format!("[{clause}]")) {
            failures.push(format!(
                "[{clause}] `{message}` expected in {error}:\n{source}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    // The same program with a struct for the resource is accepted.
    let with_struct = resource.replace("extern resource ticket", "struct ticket {n: u32}");
    let (program, templates) =
        villanelle_v2::load_surface_with_templates(&with_struct).unwrap_or_else(|e| panic!("{e}"));
    let checked = villanelle_v2::check_with_templates(&program, templates.as_ref());
    assert!(checked.is_ok(), "{}", checked.err().unwrap());
}

/// Lambdas given as operands, for the mutation kinds of closures: `scaled`
/// and `divided` read a captured name in arithmetic that holds for the
/// value it has at the call, `compared` reads one in a comparison, and
/// `lends` captures a vector beside an operand that lends another vector
/// exclusively, `shares` one beside an operand that lends another shared,
/// and `looped` captures a loop's parameter in a lambda that a capture
/// gives.
const CLOSING: &str = r#"
control apply(f : (u32) → u32, x : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {f(x)}

control holds(f : (u32) → bool, x : u32) ■ { yes │ no }
⊤ ▷ t : ? f(x)
t.true ▷ ■ yes
⊤ ▷ ■ no

control grow(values : &~[u32], f : (u32) → bool) ■ { done {n : usize} }
⊤ ▷ t : ? f(1)
⊤ ▷ ■ done {len(values)}

control reads(values : &[u32], f : (u32) → bool) ■ { done {n : usize} }
⊤ ▷ t : ? f(1)
⊤ ▷ ■ done {len(values)}

control scaled() ■ { done {v : u32} }
⊤ ▷ k := 1000
⊤ ▷ r : Δ apply(y ↦ k * 3, 4000000000) ▸ result {v}
⊤ ▷ ■ done {v}

control divided() ■ { done {v : u32} }
⊤ ▷ k := 5
⊤ ▷ r : Δ apply(y ↦ k + 100 / k, 0) ▸ result {v}
⊤ ▷ ■ done {v}

control compared() ■ { done }
⊤ ▷ k := 7
⊤ ▷ r : Δ holds(y ↦ y < k, 3) ▸ yes │ no
⊤ ▷ ■ done

control lends() ■ { done }
⊤ ▷ ~v : [u32] := [1]
⊤ ▷ w : [u32] := [2]
⊤ ▷ r : Δ grow(&~v, y ↦ len(w) = 0) ▸ done {n}
⊤ ▷ ■ done

control shares() ■ { done }
⊤ ▷ v : [u32] := [1]
⊤ ▷ w : [u32] := [2]
⊤ ▷ r : Δ reads(&v, y ↦ len(w) = 0) ▸ done {n}
⊤ ▷ ■ done

control looped() ■ { done }
⊤ ▷ l : ↻ turn(k : u32 := 0) {
    ⊢ k ≤ 3
    ⊤ ▷ d : ? k = 3
    d.true ▷ □ out {}
    ⊤ ▷ o := capture holds(y ↦ y < k, 2)
    ⊤ ▷ e : Δ outcome(o) ▸ yes │ no
    ⊤ ▷ ↑ turn(k + 1)
} ▸ out {}
⊤ ▷ ■ done
"#;

/// The kinds of mutation of closures each break a rule of a lambda: a
/// mutant of [`CLOSING`] of each kind is stuck in the controls listed and
/// in no other, and the checker rejects every mutant of any kind that is
/// stuck. A captured name or a literal read as a parameter of the lambda
/// owes its obligations for the value the callee gives, `4000000000 * 3`
/// and `100 / 0` here ([P9], X7), and is valid where it owes none (`y <
/// y`); a capture or a literal of a type that no parameter has (`len(w) =
/// 0`) gives no such mutant, and each read is a mutant of its own. A
/// capture of the vector that another operand lends exclusively ends that
/// loan, and the callee is stuck where it reads through it ([L3], X4);
/// beside a shared loan it is no mutant. Lambdas in loops and in captures
/// are reached. The program itself runs to its ends, and the checker
/// accepts it.
#[test]
fn mutations_of_closures_are_stuck_and_rejected_p9_l3() {
    use std::collections::{BTreeMap, BTreeSet};
    use villanelle_v2::mutate::{Class, Kind, Mutant, classify, mutate};

    let tree = text::parse(CLOSING).expect("the program reads");
    let program = villanelle_v2::resolve::resolve(&tree).expect("the program resolves");
    assert!(
        check::check(&program).is_ok(),
        "the checker accepts the program"
    );
    // A mutant whose loop no longer ends is not stuck; a small fuel says
    // so soon.
    let config = Config {
        fuel: 10_000,
        ..Config::default()
    };
    let runs: Vec<(String, Vec<villanelle_v2::oracle::Value>)> =
        ["scaled", "divided", "compared", "lends", "shares", "looped"]
            .into_iter()
            .map(|entry| (entry.to_string(), Vec::new()))
            .collect();
    let whole = Mutant {
        kind: Kind::LambdaParameter,
        control: String::new(),
        detail: String::new(),
        program: tree.clone(),
    };
    assert!(
        matches!(classify(&whole, &runs, 1, &config), Class::Unstuck),
        "a run of the program is stuck"
    );

    let mutants = mutate(&tree);
    // The kinds of closures come after every other.
    let first = mutants
        .iter()
        .position(|mutant| matches!(mutant.kind, Kind::LambdaParameter | Kind::CaptureLent))
        .expect("mutants of closures");
    assert!(
        mutants[first..]
            .iter()
            .all(|mutant| matches!(mutant.kind, Kind::LambdaParameter | Kind::CaptureLent)),
        "a mutant of another kind after those of closures"
    );
    let mut stuck: BTreeMap<Kind, BTreeSet<String>> = BTreeMap::new();
    let mut made: BTreeMap<Kind, Vec<String>> = BTreeMap::new();
    let mut lambdas = Vec::new();
    let printed = tree.print();
    let printed: BTreeSet<&str> = printed.lines().collect();
    for mutant in mutants {
        if matches!(mutant.kind, Kind::LambdaParameter | Kind::CaptureLent) {
            made.entry(mutant.kind)
                .or_default()
                .push(format!("{}: {}", mutant.control, mutant.detail));
            let text = mutant.program.print();
            let changed = text.lines().filter(|line| !printed.contains(line));
            lambdas.extend(changed.map(|line| format!("{}: {}", mutant.control, line.trim())));
        }
        let Class::Stuck(state) = classify(&mutant, &runs, 1, &config) else {
            continue;
        };
        stuck.entry(mutant.kind).or_default().insert(format!(
            "{} X{} {}",
            mutant.control, state.state, state.clause
        ));
        let resolved = villanelle_v2::resolve::resolve(&mutant.program).expect("it ran");
        assert!(
            check::check(&resolved).is_err(),
            "{:?} in `{}` ({}) is stuck (X{} {}: {}) and the checker accepts it:\n{}",
            mutant.kind,
            mutant.control,
            mutant.detail,
            state.state,
            state.clause,
            state.detail,
            mutant.program.print()
        );
    }
    let states = |kind: Kind| -> Vec<String> {
        stuck
            .get(&kind)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default()
    };
    assert_eq!(
        made[&Kind::LambdaParameter],
        [
            "scaled: read 0, `k`, to the parameter `y` in the lambda for parameter 0 of `apply` \
             (call 0)",
            "scaled: read 1, `3`, to the parameter `y` in the lambda for parameter 0 of `apply` \
             (call 0)",
            "divided: read 0, `k`, to the parameter `y` in the lambda for parameter 0 of `apply` \
             (call 0)",
            "divided: read 1, `100`, to the parameter `y` in the lambda for parameter 0 of \
             `apply` (call 0)",
            "divided: read 2, `k`, to the parameter `y` in the lambda for parameter 0 of `apply` \
             (call 0)",
            "compared: read 0, `k`, to the parameter `y` in the lambda for parameter 0 of `holds` \
             (call 0)",
            "looped: read 0, `k`, to the parameter `y` in the lambda for parameter 0 of `holds` \
             (call 0)",
        ],
        "{made:?}"
    );
    assert_eq!(
        made[&Kind::CaptureLent],
        [
            "lends: read 0, `w`, to `v`, which operand 0 lends exclusively, in the lambda for \
             parameter 1 of `grow` (call 0)"
        ],
        "{made:?}"
    );
    assert_eq!(
        states(Kind::LambdaParameter),
        ["divided X7 E-Arith", "scaled X7 E-Arith"],
        "{stuck:?}"
    );
    assert_eq!(states(Kind::CaptureLent), ["lends X4 B1"], "{stuck:?}");
    // Each mutant changes the one read it names.
    assert_eq!(
        lambdas,
        [
            "scaled: ⊤ ▷ r : Δ apply(y ↦ y * 3, 4000000000) ▸ result {v}",
            "scaled: ⊤ ▷ r : Δ apply(y ↦ k * y, 4000000000) ▸ result {v}",
            "divided: ⊤ ▷ r : Δ apply(y ↦ y + 100 ÷ k, 0) ▸ result {v}",
            "divided: ⊤ ▷ r : Δ apply(y ↦ k + y ÷ k, 0) ▸ result {v}",
            "divided: ⊤ ▷ r : Δ apply(y ↦ k + 100 ÷ y, 0) ▸ result {v}",
            "compared: ⊤ ▷ r : Δ holds(y ↦ y < y, 3) ▸ yes {} │ no {}",
            "lends: ⊤ ▷ r : Δ grow(&~v, y ↦ len(v) = 0) ▸ done {n}",
            "looped: ⊤ ▷ o := capture holds(y ↦ y < y, 2)",
        ]
    );
}
