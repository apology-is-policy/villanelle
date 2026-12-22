//! A built-in operation is pure where its set of effects is empty and no
//! resource, cell, promise or future is among what it takes and gives
//! ([I10] of `docs/v2/facts.md`): decided twice on equal operands it takes
//! the same alternative with the same payload. The checker knew that of
//! defined controls alone (RC61 of `docs/v2/review.md`).

use villanelle_v2::{certificate, check, load, script};

/// One decision after another on `first` and `second`. The history that goes
/// on after the first took the alternative `taken`, and `left` lists what
/// must not happen after the second.
struct Twice {
    parameters: &'static str,
    before: &'static str,
    first: &'static str,
    second: &'static str,
    /// The arms of the operation, with the payload names `{v}` and `{w}`.
    arms: [&'static str; 2],
    taken: &'static str,
    others: &'static [&'static str],
    /// A formula that two equal payloads satisfy, where one is compared.
    same: Option<&'static str>,
    arguments: &'static str,
}

impl Twice {
    fn source(&self, second: &str, arguments: &str, end: &str) -> String {
        let Twice {
            parameters,
            before,
            first,
            arms: [one, two],
            taken,
            others,
            ..
        } = self;
        let mut text = format!(
            "control twice({parameters}) ■ {{ done {{}} │ other {{}} }}\n{before}\
             ⊤ ▷ a : Δ {first} ▸ {one}\n\
             ¬a.{taken} ▷ ■ other {{}}\n\
             ⊤ ▷ b : Δ {second} ▸ {two}\n"
        );
        for other in *others {
            text.push_str(&format!("b.{other} ▷ ⊥\n"));
        }
        if let Some(same) = self.same {
            text.push_str(&format!("⊤ ▷ ⊢ {same}\n"));
        }
        text.push_str(&format!(
            "⊤ ▷ ■ done {{}}\n//! run twice({arguments}) => {end}\n"
        ));
        text
    }
}

fn accepted(source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.runs == 1 && report.compared == 1,
        "{:?}\n{source}",
        report.failures
    );
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let text = checked.certificate_text().unwrap();
    assert!(text.contains("operation-alt"), "{text}");
    let read = certificate::validate(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    assert_eq!(read, checked.certificates.len(), "{source}");
}

/// Refused by `clause`, and stuck in the oracle in the state `state`.
fn refused(clause: &str, state: &str, source: &str) {
    let report = script::check(source);
    assert!(
        report.failures.is_empty() && report.stuck.iter().any(|stuck| stuck == state),
        "{:?} {:?}\n{source}",
        report.stuck,
        report.failures
    );
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let error = check::check(&program).expect_err(source);
    assert_eq!(error.clause, clause, "{error}\n{source}");
}

const OPERATIONS: [Twice; 8] = [
    Twice {
        parameters: "x : f64, y : f64",
        before: "",
        first: "i64(x)",
        second: "i64(y)",
        arms: ["truncated {v} │ outside {}", "truncated {w} │ outside {}"],
        taken: "truncated",
        others: &["outside"],
        same: Some("v = w"),
        arguments: "2.5, 1e300",
    },
    Twice {
        parameters: "x : f64, y : f64",
        before: "",
        first: "total_order(x, x)",
        second: "total_order(x, y)",
        arms: ["before {} │ equal {} │ after {}"; 2],
        taken: "equal",
        others: &["before", "after"],
        same: None,
        arguments: "2.5, 3.5",
    },
    Twice {
        parameters: "x : u8, y : u8",
        before: "",
        first: "checked_mul(x, x)",
        second: "checked_mul(x, y)",
        arms: ["product {v} │ overflow {}", "product {w} │ overflow {}"],
        taken: "product",
        others: &["overflow"],
        same: Some("v = w"),
        arguments: "2, 200",
    },
    Twice {
        parameters: "x : &[u8], y : &[u8]",
        before: "",
        first: "as_text(x)",
        second: "as_text(y)",
        arms: ["text {v} │ invalid {p}", "text {w} │ invalid {q}"],
        taken: "text",
        others: &["invalid"],
        same: Some("v = w"),
        arguments: "[65], [255]",
    },
    Twice {
        parameters: "x : &u32 ⇀ u32, y : &u32 ⇀ u32",
        before: "⊤ ▷ one : u32 := 1\n",
        first: "get(x, &one)",
        second: "get(y, &one)",
        arms: ["found {v} │ missing {}", "found {w} │ missing {}"],
        taken: "found",
        others: &["missing"],
        same: Some("v = w"),
        arguments: "{1 ↦ 2}, {2 ↦ 2}",
    },
    Twice {
        parameters: "x : &u32 ⇀ u32, y : &u32 ⇀ u32",
        before: "",
        first: "entry_at(x, 0)",
        second: "entry_at(y, 0)",
        arms: [
            "item {k, v, n} │ finished {}",
            "item {j, w, m} │ finished {}",
        ],
        taken: "item",
        others: &["finished"],
        same: Some("k = j ∧ v = w ∧ n = m"),
        arguments: "{1 ↦ 2}, ∅",
    },
    Twice {
        parameters: "x : [u32], y : [u32]",
        before: "⊤ ▷ z : [u32] := clone(x)\n",
        first: "take(x)",
        second: "take(y)",
        arms: ["item {v, r} │ empty {}", "item {w, s} │ empty {}"],
        taken: "item",
        others: &["empty"],
        same: Some("v = w"),
        arguments: "[7, 8], []",
    },
    Twice {
        parameters: "x : [u32], y : [u32]",
        before: "⊤ ▷ ~z : [u32] := clone(x)\n⊤ ▷ ~o : [u32] := x\n⊤ ▷ ~u : [u32] := y\n",
        first: "pop(&~o)",
        second: "pop(&~u)",
        arms: ["item {v} │ empty {}", "item {w} │ empty {}"],
        taken: "item",
        others: &["empty"],
        same: Some("v = w"),
        arguments: "[7, 8], []",
    },
];

/// The second decision on the operands of the first, in the order of
/// `OPERATIONS`.
const AGAIN: [&str; 8] = [
    "i64(x)",
    "total_order(x, x)",
    "checked_mul(x, x)",
    "as_text(x)",
    "get(x, &one)",
    "entry_at(x, 0)",
    "take(z)",
    "pop(&~z)",
];

#[test]
fn a_built_in_operation_decided_twice_on_equal_operands_answers_alike_rc61() {
    for (operation, again) in OPERATIONS.iter().zip(AGAIN) {
        accepted(&operation.source(again, operation.arguments, "done done {}"));
    }
}

#[test]
fn on_other_operands_it_can_answer_otherwise_rc61() {
    for operation in &OPERATIONS {
        let state = "X6 E-Impossible";
        let end = format!("stuck {state}");
        let source = operation.source(operation.second, operation.arguments, &end);
        refused("P6", state, &source);
    }
}

/// The same two numbers have a sum at `u16` and none at `u8`: an operation at
/// each type has symbols of its own.
#[test]
fn an_operation_at_another_type_is_another_operation_rc61() {
    let program = |second: &str, end: &str| {
        format!(
            "control twice(x : u8, y : u8) ■ {{ done {{}} │ other {{}} }}\n\
             ⊤ ▷ a : Δ checked_mul(x, y) ▸ product {{v}} │ overflow {{}}\n\
             a.product ▷ ■ other {{}}\n\
             ⊤ ▷ b : Δ {second} ▸ product {{w}} │ overflow {{}}\n\
             b.product ▷ ⊥\n\
             ⊤ ▷ ■ done {{}}\n\
             //! run twice(200, 2) => {end}\n"
        )
    };
    accepted(&program("checked_mul(x, y)", "done done {}"));
    let wider = program("checked_mul(u16(x), u16(y))", "stuck X6 E-Impossible");
    refused("P6", "X6 E-Impossible", &wider);
}

/// An exchange and a block move have no symbol: which alternative one selects
/// follows from the indices and the length (RC63). So the same move in a copy
/// of a vector hits where it hit in the first, and in another vector it can
/// miss.
#[test]
fn a_move_in_a_copy_of_a_vector_answers_as_the_first_did_rc63() {
    for (operation, hit) in [("swap", "swapped"), ("slide", "moved")] {
        let program = |second: &str, end: &str| {
            format!(
                "control twice(x : [u32], y : [u32], i : usize, j : usize) ■ {{ done {{}} │ other {{}} }}\n\
                 ⊤ ▷ ~o : [u32] := clone(x)\n\
                 ⊤ ▷ ~u : [u32] := {second}\n\
                 ⊤ ▷ a : Δ {operation}(&~o, i, j) ▸ {hit} {{}} │ out_of_bounds {{}}\n\
                 a.out_of_bounds ▷ ■ other {{}}\n\
                 ⊤ ▷ b : Δ {operation}(&~u, i, j) ▸ {hit} {{}} │ out_of_bounds {{}}\n\
                 b.out_of_bounds ▷ ⊥\n\
                 ⊤ ▷ ■ done {{}}\n\
                 //! run twice([7, 8], [7], 0, 1) => {end}\n"
            )
        };
        let source = program("x", "done done {}");
        let report = script::check(&source);
        assert_eq!(report.failures, [""; 0], "{source}");
        assert_eq!(report.compared, 1, "{source}");
        let checked = check::check(&load(&source).unwrap())
            .unwrap_or_else(|error| panic!("{error}\n{source}"));
        let text = checked.certificate_text().unwrap();
        assert!(!text.contains("operation-alt"), "{text}");
        certificate::validate(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));

        let state = "X6 E-Impossible";
        refused("P6", state, &program("y", &format!("stuck {state}")));
    }
}

/// A symbol says something only where a second site applies it, and only of an
/// operation that can answer in two ways. No other one is written.
#[test]
fn an_operation_that_is_not_asked_again_has_no_symbol_rc61() {
    let program = |body: &str| {
        format!(
            "control asks(x : u8, v : [u8]) ■ {{ done {{}} }}\n⊤ ▷ ~w : [u8] := v\n{body}⊤ ▷ ■ done {{}}\n"
        )
    };
    let product = |site: &str| {
        format!("⊤ ▷ {site} : Δ checked_mul(x, x) ▸ product {{{site}v}} │ overflow {{}}\n")
    };
    let sum = "⊤ ▷ s : Δ checked_add(x, x) ▸ sum {sv} │ overflow {}\n";
    let push = |site: &str| format!("⊤ ▷ {site} : Δ push(&~w, x) ▸ done {{}}\n");
    let symbols = |body: String| {
        let source = program(&body);
        let program = load(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
        let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
        checked
            .certificate_text()
            .unwrap()
            .matches("operation-alt")
            .count()
    };
    assert_eq!(symbols(product("a") + sum), 0);
    assert_eq!(symbols(push("a") + &push("b")), 0);
    assert!(symbols(product("a") + &product("b")) > 0);
}
