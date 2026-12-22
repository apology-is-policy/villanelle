//! RO25 (found and closed on 15 December 2026): the key type of a map
//! holds no float ([C1]), no cell ([W16]) and no promise or future
//! ([W17]) through an outcome type either. The reader looked for a float
//! in the fields of structs and variants only, so the outcome of a control
//! with a float in a payload was a key, and its floats were ordered; and
//! it asked the payloads of the outcomes once, where each was read, so a
//! key that holds a cell through an outcome read after it was accepted.

use villanelle_v2::script;

const FLOAT: &str = "of a map holds a float, which has no order of its own";
const CELL: &str =
    "of a map holds a cell, whose contents an opening would change where the map keeps the key";
const LINK: &str = "of a map holds a promise or a future, which are not compared";

/// A map whose keys are captured outcomes: each key is the outcome of
/// `gives` with what it was given, and a key given again replaces the
/// value.
const KEYED: &str = "control gives(x : u32) ■ { got {x : u32} │ none {} }
    ⊤ ▷ ■ got {x}

control keyed(a : u32, b : u32) ■ { built {m : outcome⟨gives⟩ ⇀ u32} }
    ⊤ ▷ ~m : outcome⟨gives⟩ ⇀ u32 := ∅
    ⊤ ▷ r := capture gives(a)
    ⊤ ▷ s := capture gives(b)
    ⊤ ▷ i : Δ insert(&~m, ▾r, 1) ▸ inserted {} │ replaced {old}
    ⊤ ▷ j : Δ insert(&~m, ▾s, 2) ▸ inserted {} │ replaced {old2}
    ⊤ ▷ ■ built {▾m}

//! run keyed(1, 1) => done built {{outcome.got {1} ↦ 2}}
//! run keyed(2, 1) => done built {{outcome.got {1} ↦ 2, outcome.got {2} ↦ 1}}
";

/// What is refused: the clause, the line, the key type, what it holds, the
/// program, and the change that leaves a program the reader accepts: the
/// same declarations with an integer for the float, a box for the cell, a
/// vector for the future, or with the type as the values of the map and
/// not as its keys.
type Case = (
    &'static str,
    u32,
    &'static str,
    &'static str,
    &'static str,
    (&'static str, &'static str),
);

const REFUSED: &[Case] = &[
    // A float in a payload of the outcome of a control: in a body, a
    // parameter, a field, and the payload of a control declared before
    // the one whose outcome is the key.
    (
        "C1",
        4,
        "outcome⟨gives⟩",
        FLOAT,
        "control gives(x : f64) ■ { got {x : f64} │ none {} }\n⊤ ▷ ■ got {x}\n\
         control c() ■ { out }\n⊤ ▷ m : outcome⟨gives⟩ ⇀ u32 := ∅\n⊤ ▷ ■ out\n",
        ("f64", "u64"),
    ),
    (
        "C1",
        1,
        "outcome⟨b⟩",
        FLOAT,
        "control a(m : &[outcome⟨b⟩ ⇀ u32]) ■ { none {} }\n⊤ ▷ ■ none {}\n\
         control b() ■ { got {x : f64} │ none {} }\n⊤ ▷ ■ none {}\n",
        ("f64", "u64"),
    ),
    (
        "C1",
        1,
        "outcome⟨b⟩",
        FLOAT,
        "struct s {m : outcome⟨b⟩ ⇀ u32}\n\
         control b() ■ { got {x : f64} │ none {} }\n⊤ ▷ ■ none {}\n",
        ("outcome⟨b⟩ ⇀ u32", "u32 ⇀ outcome⟨b⟩"),
    ),
    (
        "C1",
        1,
        "outcome⟨b⟩",
        FLOAT,
        "control a() ■ { one {m : outcome⟨b⟩ ⇀ u32} │ none {} }\n⊤ ▷ ■ none {}\n\
         control b() ■ { got {x : f64} │ none {} }\n⊤ ▷ ■ none {}\n",
        ("f64", "u64"),
    ),
    // A float in a payload of a declared outcome: read before the map,
    // read after it, and in the field of a struct that is the key.
    (
        "C1",
        2,
        "outcome⟨later⟩",
        FLOAT,
        "outcome later {two {f : f64} │ three {}}\n\
         outcome seen {zero {m : outcome⟨later⟩ ⇀ u32} │ other {}}\n\
         control c() ■ { out }\n⊤ ▷ ■ out\n",
        ("f64", "u64"),
    ),
    (
        "C1",
        1,
        "outcome⟨later⟩",
        FLOAT,
        "outcome seen {zero {m : outcome⟨later⟩ ⇀ u32} │ other {}}\n\
         outcome later {two {f : f64} │ three {}}\n\
         control c() ■ { out }\n⊤ ▷ ■ out\n",
        ("f64", "u64"),
    ),
    (
        "C1",
        1,
        "k",
        FLOAT,
        "outcome seen {zero {m : k ⇀ u32} │ other {}}\nstruct k {o : outcome⟨later⟩}\n\
         outcome later {two {f : f64} │ three {}}\n\
         control c() ■ { out }\n⊤ ▷ ■ out\n",
        ("m : k ⇀ u32", "m : u32 ⇀ k"),
    ),
    // A cell in a payload of an outcome that is read after the map: a
    // declared outcome, by itself and in a struct, and a contract.
    (
        "W16",
        1,
        "outcome⟨later⟩",
        CELL,
        "outcome seen {zero {m : outcome⟨later⟩ ⇀ u32} │ other {}}\n\
         outcome later {two {f : cell⟨u32⟩} │ three {}}\n\
         control c() ■ { out }\n⊤ ▷ ■ out\n",
        ("cell⟨u32⟩", "box⟨u32⟩"),
    ),
    (
        "W16",
        1,
        "k",
        CELL,
        "outcome seen {zero {m : k ⇀ u32} │ other {}}\nstruct k {o : outcome⟨later⟩}\n\
         outcome later {two {f : cell⟨u32⟩} │ three {}}\n\
         control c() ■ { out }\n⊤ ▷ ■ out\n",
        ("m : k ⇀ u32", "m : u32 ⇀ k"),
    ),
    (
        "W16",
        1,
        "outcome⟨b⟩",
        CELL,
        "control a() ■ { one {m : outcome⟨b⟩ ⇀ u32} │ none {} }\n⊤ ▷ ■ none {}\n\
         control b() ■ { got {x : cell⟨u32⟩} │ none {} }\n⊤ ▷ ■ none {}\n",
        ("cell⟨u32⟩", "box⟨u32⟩"),
    ),
    // A future in the payload of a contract that is read after the map.
    // `v2/tests/promises.rs` has the declared outcomes.
    (
        "W17",
        1,
        "outcome⟨b⟩",
        LINK,
        "control a() ■ { one {m : outcome⟨b⟩ ⇀ u32} │ none {} }\n⊤ ▷ ■ none {}\n\
         control b() ■ { got {x : future⟨u32⟩} │ none {} }\n⊤ ▷ ■ none {}\n",
        ("future⟨u32⟩", "[u32]"),
    ),
];

#[test]
fn no_key_of_a_map_holds_a_float_a_cell_or_a_link_through_an_outcome_ro25() {
    let mut failures = Vec::new();
    for (clause, line, key, holds, source, (from, to)) in REFUSED {
        let expected = format!("line {line}: the key type {key} {holds} [{clause}]");
        match villanelle_v2::load(source) {
            Ok(_) => failures.push(format!("accepted, `{expected}` expected:\n{source}")),
            Err(error) if error != expected => {
                failures.push(format!("{error}\n`{expected}` expected:\n{source}"));
            }
            Err(_) => {}
        }
        assert!(source.contains(from), "{from} is not in:\n{source}");
        let accepted = source.replace(from, to);
        if let Err(error) = villanelle_v2::load(&accepted) {
            failures.push(format!("{error}, for a program to accept:\n{accepted}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// An outcome type is a key where its payloads have an order: the two
/// semantics keep the captured outcomes of `gives` in the order of what
/// each was given, and one given again replaces the value. With a float
/// for the integer the program is refused: its keys would be ordered by
/// the floats in them, which is what the reader let through.
#[test]
fn a_map_keyed_by_an_outcome_orders_its_payloads_and_none_is_a_float() {
    let report = script::check(KEYED);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (2, 2));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    let floats = KEYED.replace("u32) ■ { got {x : u32}", "f64) ■ { got {x : f64}");
    assert_ne!(floats, KEYED);
    assert_eq!(
        villanelle_v2::load(&floats).err().as_deref(),
        Some(
            "line 4: the key type outcome⟨gives⟩ of a map holds a float, which has no order of its own [C1]"
        )
    );
}
