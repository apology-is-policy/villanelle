//! What the contracts of checked arithmetic say of both alternatives
//! (section 6.6 of `docs/v2/core.md`, the prelude, and [I5] of
//! `docs/v2/facts.md`), at each integer type. They said nothing of
//! `overflow`, of a product or of a quotient (RC62 of `docs/v2/review.md`).

use villanelle_v2::{certificate, check, load, script};

/// A type with its least and its greatest value.
const TYPES: [(&str, &str, &str); 9] = [
    ("u8", "0", "255"),
    ("u16", "0", "65535"),
    ("u32", "0", "4294967295"),
    ("u64", "0", "18446744073709551615"),
    ("usize", "0", "18446744073709551615"),
    ("i8", "-128", "127"),
    ("i16", "-32768", "32767"),
    ("i32", "-2147483648", "2147483647"),
    ("i64", "-9223372036854775808", "9223372036854775807"),
];

/// An operation, its first alternative, its operator, and two pairs of
/// operands: one with a result past the type, below it or above, and one
/// whose result fits.
fn operations(low: &str, high: &str) -> [(&'static str, &'static str, char, String, String); 4] {
    let signed = low != "0";
    let quotient = if signed {
        format!("{low}, -1")
    } else {
        String::new()
    };
    [
        (
            "checked_add",
            "sum",
            '+',
            format!("{high}, 1"),
            "2, 3".into(),
        ),
        (
            "checked_sub",
            "difference",
            '-',
            format!("{low}, 1"),
            "3, 2".into(),
        ),
        (
            "checked_mul",
            "product",
            '*',
            format!("{high}, 2"),
            "2, 3".into(),
        ),
        ("checked_div", "quotient", '/', quotient, "7, 2".into()),
    ]
}

/// The program decides `decided` and says `over` on `overflow` and `fits` on
/// the other alternative, each a command.
fn program(ty: &str, decided: &str, fit: &str, fits: &str, over: &str, runs: &str) -> String {
    format!(
        "control decides(x : {ty}, y : {ty}) ⊢ y ≠ 0 ■ {{ done {{}} │ over {{}} }}\n\
         ⊤ ▷ d : Δ {decided} ▸ {fit} {{v}} │ overflow {{}}\n\
         d.{fit} ▷ {fits}\n\
         d.overflow ▷ {over}\n\
         d.overflow ▷ ■ over {{}}\n\
         ⊤ ▷ ■ done {{}}\n{runs}"
    )
}

fn accepted(source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "{:?}\n{source}",
        report.failures
    );
    assert_eq!(report.compared, report.runs, "{source}");
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let text = checked.certificate_text().unwrap();
    let read = certificate::validate(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    assert_eq!(read, checked.certificates.len(), "{source}");
}

fn refused(clause: &str, source: &str) {
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let error = check::check(&program).expect_err(source);
    assert_eq!(error.clause, clause, "{error}\n{source}");
}

/// Refused by `clause` and stuck in the oracle.
fn stuck_and_refused(clause: &str, source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && !report.stuck.is_empty(),
        "{:?}\n{source}",
        report.failures
    );
    refused(clause, source);
}

#[test]
fn both_alternatives_say_what_the_result_is_rc62() {
    for (ty, low, high) in TYPES {
        for (name, fit, operator, past, within) in operations(low, high) {
            let decided = format!("{name}(x, y)");
            let value = format!("⊢ v = x {operator} y");
            let over = match name {
                "checked_div" if past.is_empty() => "⊥".to_string(),
                "checked_div" => format!("⊢ x = {ty}.min ∧ y = -1"),
                _ => format!("⊢ x {operator} y < {ty}.min ∨ x {operator} y > {ty}.max"),
            };
            let mut runs = format!("//! run decides({within}) => done done {{}}\n");
            if !past.is_empty() {
                runs.push_str(&format!("//! run decides({past}) => done over {{}}\n"));
            }
            accepted(&program(ty, &decided, fit, &value, &over, &runs));

            // `overflow` can happen where a result can pass the type, and
            // `value` is no other number than the result.
            let run = |given: &str, end: &str| format!("//! run decides({given}) => {end}\n");
            if !past.is_empty() {
                let stuck = run(&past, "stuck X6 E-Impossible");
                stuck_and_refused("P6", &program(ty, &decided, fit, &value, "⊥", &stuck));
            }
            let stuck = run(&within, "stuck X7 E-Oblige");
            let other = format!("⊢ v ≠ x {operator} y");
            stuck_and_refused("P1", &program(ty, &decided, fit, &other, &over, &stuck));
        }
    }
}

/// A signed sum can pass its type at either end, and the condition says no
/// more than that one of the two was passed.
#[test]
fn a_signed_result_can_pass_either_end_rc62() {
    for (name, below, above) in [
        ("checked_add", "-128, -1", "127, 1"),
        ("checked_sub", "-128, 1", "127, -1"),
        ("checked_mul", "-128, 2", "127, 2"),
    ] {
        let fit = operations("-128", "127")
            .into_iter()
            .find(|operation| operation.0 == name)
            .unwrap();
        let sides = [
            (format!("⊢ x {} y > i8.max", fit.2), below),
            (format!("⊢ x {} y < i8.min", fit.2), above),
        ];
        for (side, given) in sides {
            let run = format!("//! run decides({given}) => stuck X7 E-Oblige\n");
            let decided = format!("{name}(x, y)");
            stuck_and_refused(
                "P1",
                &program("i8", &decided, fit.1, "■ done {}", &side, &run),
            );
        }
    }
}

/// [I5]: an operand whose term is a number is that number in the condition,
/// written as a literal or bound to one.
#[test]
fn an_operand_that_is_a_number_is_a_factor_or_a_divisor_rc62() {
    let ten = |decided: &str, fits: &str, over: &str| {
        let fit = if decided.contains("mul") {
            "product"
        } else {
            "quotient"
        };
        let run = "//! run decides(25, 1) => done done {}\n";
        program("u32", decided, fit, fits, over, run).replacen(
            "⊤ ▷ d :",
            "⊤ ▷ ten : u32 := 10\n⊤ ▷ small : ? x < 100\nsmall.false ▷ ■ done {}\n⊤ ▷ d :",
            1,
        )
    };
    for factor in ["10", "ten"] {
        accepted(&ten(
            &format!("checked_mul(x, {factor})"),
            "⊢ v = 10 * x",
            "⊥",
        ));
        accepted(&ten(
            &format!("checked_mul({factor}, x)"),
            "⊢ v = 10 * x",
            "⊥",
        ));
        accepted(&ten(
            &format!("checked_div(x, {factor})"),
            "⊢ v ≤ 9 ∧ v = x / 10",
            "⊥",
        ));
    }
    // Of two operands that are not numbers the logic knows the bounds of
    // their types and no smaller ones ([A9]).
    refused("P6", &ten("checked_mul(x, x)", "⊢ v = x * x", "⊥"));
}

/// [I12]: a captured result has the condition of its operation, over the
/// operands of the capture where it is seen.
#[test]
fn a_captured_result_has_the_conditions_rc62() {
    let captured = |over: &str, run: &str| {
        format!(
            "control captures(x : u8, y : u8) ■ {{ done {{}} │ over {{}} }}\n\
             ⊤ ▷ r := capture checked_add(x, y)\n\
             ⊤ ▷ d : Δ outcome(▾r) ▸ sum {{v}} │ overflow {{}}\n\
             d.sum ▷ ⊢ v = x + y\n\
             d.overflow ▷ {over}\n\
             d.overflow ▷ ■ over {{}}\n\
             ⊤ ▷ ■ done {{}}\n{run}"
        )
    };
    accepted(&captured(
        "⊢ x + y > 255",
        "//! run captures(200, 100) => done over {}\n//! run captures(1, 2) => done done {}\n",
    ));
    stuck_and_refused(
        "P1",
        &captured(
            "⊢ x + y > 256",
            "//! run captures(255, 1) => stuck X7 E-Oblige\n",
        ),
    );
}
