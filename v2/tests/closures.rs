//! Callable parameters and lambdas (phase 5, the author's choices of 9
//! December 2026): [W14], [W15] and the closed program of section 4.3 of
//! the core, in the oracle, the erased semantics and compiled code, and the
//! checker of them: a control with a callable parameter is checked once,
//! with a symbol for each ([I8], [I10]), and each lambda where it is given
//! ([P9]).

use villanelle_v2::codegen::{NativeRunSpec, run_native_batch};
use villanelle_v2::host::Script;
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, run};
use villanelle_v2::{certificate, check, erased, expand, script, text};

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
    let bodies = certificate::read(&text).expect("read");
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
