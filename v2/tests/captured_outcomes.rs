//! The type of the result that `capture` keeps ([C4] of the core): a type
//! for each contract of an operation, by a name that messages show (RS64 of
//! `docs/v2/review.md`).

use villanelle_v2::{check, load};

/// The names of the outcome types of a program that begin with `stem`.
fn names(source: &str, stem: &str) -> Vec<String> {
    let program = load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let checked = check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    checked.revalidate().unwrap();
    let names = program.outcomes.iter().map(|outcome| outcome.name.clone());
    names.filter(|name| name.starts_with(stem)).collect()
}

/// A control that captures `pop` on a vector of `ty` twice. The second result
/// goes to the name of the first, so the two have one type.
fn pops(name: &str, ty: &str) -> String {
    format!(
        "control {name}(v : [{ty}]) ■ {{ done {{}} }}
⊤ ▷ ~w : [{ty}] := v
⊤ ▷ ~o := capture pop(&~w)
⊤ ▷ d : Δ outcome(▾o) ▸ item {{x}} │ empty {{}}
⊤ ▷ p := capture pop(&~w)
⊤ ▷ o ← ▾p
⊤ ▷ e : Δ outcome(▾o) ▸ item {{y}} │ empty {{}}
⊤ ▷ ■ done {{}}
"
    )
}

#[test]
fn a_built_in_operation_has_one_type_for_each_contract() {
    let source = [("a", "u8"), ("b", "u16"), ("c", "u8"), ("d", "string")]
        .map(|(name, ty)| pops(name, ty))
        .join("\n");
    assert_eq!(names(&source, "pop"), ["pop", "pop⟨u16⟩", "pop⟨string⟩"]);
}

/// An outcome that the program declares can have the name of a built-in
/// operation. It is the type of what the operation gives where it has the
/// same contract, and another type where it has not (RS64).
#[test]
fn an_outcome_of_the_name_of_an_operation_has_its_contract_or_is_another() {
    let declared = |contract: &str| format!("outcome pop {{{contract}}}\n\n{}", pops("a", "u8"));
    let same = declared("item {x : u8} │ empty {}");
    assert_eq!(names(&same, "pop"), ["pop"]);
    for contract in ["item {x : u16} │ empty {}", "empty {}"] {
        assert_eq!(names(&declared(contract), "pop"), ["pop", "pop⟨u8⟩"]);
    }
}

/// [F2]: a captured result that holds a resource is live where a call can
/// fault, so the resource has to be one that a fault releases.
#[test]
fn a_captured_result_is_released_by_a_fault_as_its_payload_is() {
    let program = |resource: &str| {
        format!(
            "{resource}
extern control release_all(v : [lock]) ■ {{ done {{}} }}
extern control release_one(l : lock) ■ {{ done {{}} }}
extern control boom() ■ {{ ok {{}} }} faults

control held(v : [lock]) ■ {{ ok {{}} }} faults
⊤ ▷ ~w : [lock] := ▾v
⊤ ▷ o := capture pop(&~w)
⊤ ▷ a : Δ release_all(▾w) ▸ done {{}}
⊤ ▷ b : Δ boom() ▸ ok {{}}
⊤ ▷ d : Δ outcome(▾o) ▸ item {{l}} │ empty {{}}
d.item ▷ e : Δ release_one(▾l) ▸ done {{}}
⊤ ▷ ■ ok {{}}
"
        )
    };
    let source = program("extern resource lock on fault release");
    assert_eq!(names(&source, "pop"), ["pop"]);
    let source = program("extern resource lock");
    let error = check::check(&load(&source).unwrap()).expect_err(&source);
    assert_eq!(error.clause, "F2", "{error}");
    assert!(error.to_string().contains("`o`"), "{error}");
}
