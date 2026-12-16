//! Promises in Rails (`docs/v2/surface.md` section 4.3; [U11], [U12],
//! [U20]; core [E-Promise], [E-Give], [E-Abandon], [E-Take], [W17]): the
//! types `promise<t>` and `future<t>`, `Δ promise()` with the type of what
//! is promised from a written type, `give(▾g, e)`, `abandon(▾g)` and the
//! awaited `take`, as a call and in the method form. Rails gives the core
//! the forms of `v2/tests/promises.rs`, and the two semantics run them. The
//! checker accepts the Rails file (`promise_rules.rs`), and compiled code
//! runs it as the oracle does (`promises_native.rs`). The C header of a
//! program with a promise is refused by a stand-in, which the last test
//! holds for Rails.

use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::Script;
use villanelle_v2::oracle::{Config, End, Value};
use villanelle_v2::{codegen, resolve, script, surface};

const RAILS: &str = include_str!("promises/promises.rails");

#[test]
fn promises_in_rails_read_and_run_as_the_core() {
    let report = script::check_surface(RAILS);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (18, 18));
    assert!(report.stuck.is_empty(), "{:?}", report.stuck);
    // The rules that the runs apply, counted by hand for each run of the
    // file, in its order: the links made, the gives, the promises
    // abandoned, the tasks that give up their turn at `take`, and the run
    // at rest. The run at rest abandons nothing, and the cancelled one
    // gives up its turn all the same.
    let by_hand: [(&str, [u64; 5]); 18] = [
        ("kept", [1, 1, 0, 1, 0]),
        ("left", [1, 0, 1, 1, 0]),
        ("gone", [1, 1, 0, 0, 0]),
        ("abandons", [2, 0, 2, 2, 0]),
        ("places", [5, 5, 0, 5, 0]),
        ("two_tasks", [1, 1, 0, 1, 0]),
        ("two_tasks, the member first", [1, 1, 0, 1, 0]),
        ("alone", [1, 0, 0, 1, 1]),
        ("alone, cancelled", [1, 0, 1, 1, 0]),
        ("valued", [1, 1, 0, 1, 0]),
        ("captured", [1, 1, 0, 1, 0]),
        ("forwarded", [1, 1, 0, 1, 0]),
        ("adapted", [1, 0, 1, 1, 0]),
        ("through_an_adapter", [1, 1, 0, 1, 0]),
        ("in_a_struct", [1, 1, 0, 1, 0]),
        ("of_an_instance", [1, 1, 0, 1, 0]),
        ("generic", [2, 2, 0, 2, 0]),
        ("phantom", [1, 1, 0, 1, 0]),
    ];
    for (index, rule) in ["E-Promise", "E-Give", "E-Abandon", "E-Take", "E-Rest"]
        .iter()
        .enumerate()
    {
        let count: u64 = by_hand.iter().map(|(_, counts)| counts[index]).sum();
        assert_eq!(
            report.rules.get(*rule),
            Some(&count),
            "{rule}: {:?}",
            report.rules
        );
    }
    // The formatter keeps the file as it is written.
    assert_eq!(surface::format(RAILS).expect("formats"), RAILS);
    for written in [
        "Δ promise(): made {giver: promise<u32>, ~taker}",
        "Δ promise(): made {giver, ~taker: future<u32>}",
        "Δ promise(): made {giver: promise<u32>, taker: future<u32>}",
        "Δ promise(): made {giver, ~taker: future<boxed<[string]>>}",
        "Δ promise(): made {giver: promise<tagged<string>>, taker}",
        "■ Δ promise(): made {giver: promise<u32>, taker}",
        "Δ give(▾giver, 9): given → ■ taken │ gone {value} → ■ back {value}",
        "abandon(▾first)",
        "Δ abandon(▾second): done",
        "Δ await taker.take(): given {value} → ■ got {value} │ abandoned → ■ none │ cancelled → ■ none",
        "Δ await h.f.take(): given {field} │ abandoned → ■ other │ cancelled → ■ other",
        "Δ await fs[0].take(): given {element} │ abandoned → ■ other │ cancelled → ■ other",
        "Δ await take(~fs[1]): given {called} │ abandoned → ■ other │ cancelled → ■ other",
        "n := Δ await take(~taker)",
        "t := capture await take(~taker)",
        "forward await take(~taker)",
        "■ Δ await take(~taker): given {value} → got {value} │ abandoned │ cancelled → none",
        "spawn gives(▾giver, 5) into pool",
    ] {
        assert!(RAILS.contains(written), "{written}");
    }
    // What Rails gives the core (surface, [U…] of section 9): the type of
    // what is promised in the name of the operation, the promise moved
    // with its mark, the future lent exclusively, and each site named
    // after its operation.
    let core = surface::elaborate(RAILS).expect("elaborates").print();
    for given in [
        "⊤ ▷ promise : Δ promise⟨u32⟩() ▸ made {giver, taker}",
        "⊤ ▷ promise : Δ promise⟨boxed⟨[string]⟩⟩() ▸ made {giver, _v0}",
        "⊤ ▷ promise : Δ promise⟨tagged⟨string⟩⟩() ▸ made {giver, taker}",
        "control owe⟨string⟩(g : promise⟨tagged⟨string⟩⟩) ■ { out {g : promise⟨tagged⟨string⟩⟩} }",
        "struct waits⟨string⟩ {f : future⟨tagged⟨string⟩⟩}",
        "⊤ ▷ give : Δ give(▾giver, 9) ▸ given {} │ gone {value}",
        "⊤ ▷ abandon : Δ abandon(▾first) ▸ done {}",
        "⊤ ▷ abandon_4 : Δ abandon(▾second) ▸ done {}",
        "⊤ ▷ take : Δ await take(&~taker) ▸ given {value} │ abandoned {} │ cancelled {}",
        "⊤ ▷ take : Δ await take(&~h.f) ▸ given {field} │ abandoned {} │ cancelled {}",
        "⊤ ▷ take_11 : Δ await take(&~fs[0]) ▸ given {element} │ abandoned {} │ cancelled {}",
        "⊤ ▷ take_12 : Δ await take(&~fs[1]) ▸ given {called} │ abandoned {} │ cancelled {}",
        "⊤ ▷ take : Δ await take(&~r) ▸ given {value} │ abandoned {} │ cancelled {}",
        "⊤ ▷ r := capture give(▾giver, 7)",
        "⊤ ▷ t := capture await take(&~taker)",
        "struct both {g : promise⟨u32⟩, f : future⟨u32⟩}",
        "async control gives(g : promise⟨u32⟩, n : u32) ■ { done {} } uses io",
    ] {
        assert!(core.contains(given), "{given}\n{core}");
    }
}

/// What is refused where a Rails program is read: its clause, a part of
/// its words, and the program.
const REFUSED: &[(&str, &str, &str)] = &[
    // [U20]: a call has no type arguments, so the type of what is promised
    // is written for one of the two names; and the two agree ([U8]).
    (
        "U20",
        "`promise()` has the type of what is promised from a written type",
        "async control c() ■ out\n│ Δ promise(): made {giver, ~taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    (
        "U8",
        "`taker` has type future⟨u32⟩ in the contract of `promise`, not future⟨u64⟩",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker: future<u64>}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`promise` takes 0 arguments",
        "async control c() ■ out\n│ Δ promise(1): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    // The type is that of a promise for the first name and of a future
    // for the second.
    (
        "U20",
        "`promise()` has the type of what is promised from a written type",
        "async control c() ■ out\n│ Δ promise(): made {giver: future<u32>, ~taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    // [U7]: the one alternative is `made`, whatever type an arm writes.
    (
        "U7",
        "`link` is not an alternative of `promise`",
        "async control c() ■ out\n│ Δ promise(): link {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    // `promise()` is not awaited and not run.
    (
        "C1",
        "`promise` is not a control",
        "async control c() ■ out\n│ Δ await promise(): made {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`promise` is not a control",
        "async control c() ■ out\n│ Δ run promise(): made {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    // `promise()` is decided: it is no expression and binds no one name.
    (
        "C1",
        "`promise` is not a control",
        "async control c() ■ out\n│ p: promise<u32> := promise()\n│ abandon(▾p)\n│ ■ out\n╵\n",
    ),
    // [U11]: a promise holds an obligation, and moves with its mark.
    (
        "U11",
        "moving a value whose type holds an obligation requires the move mark `▾`",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ Δ give(giver, 7): given │ gone {value}\n│ ■ out\n╵\n",
    ),
    (
        "U11",
        "moving a value whose type holds an obligation requires the move mark `▾`",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(giver)\n│ ■ out\n╵\n",
    ),
    // The operands of `give` and `abandon`.
    (
        "C1",
        "`give` takes 2 arguments",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ Δ give(▾giver): given │ gone {value}\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`abandon` takes 1 argument",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver, 1)\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`give` requires a promise, which it consumes",
        "async control c() ■ out\n│ x: u32 := 1\n│ Δ give(▾x, 7): given │ gone {value}\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`abandon` requires a promise, which it consumes",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, taker}\n│ abandon(taker)\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    // `give` has two alternatives, and is decided ([U6]).
    (
        "U6",
        "`give` has 2 alternatives and must be decided with `Δ`",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ give(▾giver, 1)\n│ ■ out\n╵\n",
    ),
    // [U11]: the future is lent exclusively, by `~`, from a mutable place.
    (
        "U11",
        "an `&~` borrow argument must be marked with `~`",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await take(taker): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`taker` is not a mutable place",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ Δ await take(~taker): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`taker` is not a mutable place",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ Δ await taker.take(): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    // The operand of `take` is a future, and `take` of a future is awaited:
    // a `take` that is not takes from a vector.
    (
        "C1",
        "`await take` requires a future, which it is lent exclusively",
        "async control c() ■ out\n│ ~v: [u32] := []\n│ Δ await take(~v): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`await take` takes 1 argument",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await take(~taker, 1): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`take` takes 0 arguments",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await taker.take(1): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    (
        "C1",
        "`take` requires a vector",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ take(~taker): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    // [U4]: the site is named `take` in both forms, and a label that
    // names it follows it.
    (
        "U4",
        "the site `take` does not precede this label",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n╞═ take.given: ■ out\n│ Δ await take(~taker): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    (
        "U4",
        "the site `take` does not precede this label",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n╞═ take.given: ■ out\n│ Δ await taker.take(): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    // [U14]: the three alternatives are the operation's own, and `forward`
    // asks each as an own entry of the contract.
    (
        "U14",
        "`forward take` requires `cancelled` to be an own entry of `c`",
        "outcome stops\n├ cancelled\n└ halted\nasync control c() ■ given {value: u32} │ abandoned │ …stops\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ forward await take(~taker)\n╵\n",
    ),
    // [W10]: `await take` is an `await`.
    (
        "W10",
        "`await` occurs only in the body of an `async control`",
        "control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await take(~taker): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    // [U7]: the arms are the alternatives of the operation.
    (
        "U7",
        "`taken` is not an alternative of `take`",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await take(~taker): taken {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    // [U12]: of the built-in operations only `take` of a future is awaited
    // in the method form; a name before the dot that is no import and no
    // future calls nothing ([U22]).
    (
        "U12",
        "`pop` is not awaited in the method form",
        "async control c() ■ out\n│ ~v: [[u32]] := [[1]]\n│ Δ await v[0].pop(): item {value} │ empty\n│ ■ out\n╵\n",
    ),
    (
        "U22",
        "`v.pop` names no control",
        "async control c() ■ out\n│ ~v: [u32] := [1]\n│ Δ await v.pop(): item {value} │ empty\n│ ■ out\n╵\n",
    ),
    (
        "U22",
        "`x.y.serve` names no control",
        "struct s {y: u32}\nasync control c() ■ out\n│ x := s {1}\n│ Δ await x.y.serve(): done\n│ ■ out\n╵\n",
    ),
    // In `capture` and in `forward` as in a decision.
    (
        "U12",
        "`pop` is not awaited in the method form",
        "async control c() ■ out\n│ ~v: [[u32]] := [[1]]\n│ r := capture await v[0].pop()\n│ Δ ▾r: item {value} │ empty\n│ ■ out\n╵\n",
    ),
    (
        "U22",
        "`x.y.serve` names no control",
        "struct s {y: u32}\nasync control c() ■ done\n│ x := s {1}\n│ forward await x.y.serve()\n╵\n",
    ),
    (
        "C1",
        "`take` takes 0 arguments",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ t := capture await taker.take(1)\n│ Δ ▾t: given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    ),
    // [W17]: generic code makes no promise of a type that names one of its
    // type parameters, by itself, in a vector or in an instance.
    (
        "W17",
        "`promise⟨‹make.t›⟩` promises a type that names a type parameter",
        "control make<t>(x: t) ■ out {x: t}\n│ Δ promise(): made {giver: promise<t>, taker}\n│ abandon(▾giver)\n│ ■ out {x}\n╵\ncontrol c() ■ out\n│ Δ make(\"a\"): out {x}\n│ ■ out\n╵\n",
    ),
    (
        "W17",
        "`promise⟨[‹make.t›]⟩` promises a type that names a type parameter",
        "control make<t>(x: t) ■ out {x: t}\n│ Δ promise(): made {giver, taker: future<[t]>}\n│ abandon(▾giver)\n│ ■ out {x}\n╵\ncontrol c() ■ out\n│ Δ make(\"a\"): out {x}\n│ ■ out\n╵\n",
    ),
    (
        "W17",
        "`promise⟨boxed⟨‹make.t›⟩⟩` promises a type that names a type parameter",
        "struct boxed<t> {v: t}\ncontrol make<t>(x: t) ■ out {x: t}\n│ Δ promise(): made {giver: promise<boxed<t>>, taker}\n│ abandon(▾giver)\n│ ■ out {x}\n╵\ncontrol c() ■ out\n│ Δ make(\"a\"): out {x}\n│ ■ out\n╵\n",
    ),
    // The reader refuses by the written type: an instance at a type
    // parameter, though no field of `tagged` has the parameter's type
    // and the core would take it (surface, section 4.3).
    (
        "W17",
        "`promise⟨tagged⟨‹make.t›⟩⟩` promises a type that names a type parameter",
        "struct tagged<t> {n: u32}\ncontrol make<t>(x: t) ■ out {x: t}\n│ Δ promise(): made {giver: promise<tagged<t>>, taker}\n│ abandon(▾giver)\n│ ■ out {x}\n╵\ncontrol c() ■ out\n│ Δ make(\"a\"): out {x}\n│ ■ out\n╵\n",
    ),
    // [W17]: and a generic struct holds no end of a link of its parameter.
    (
        "W17",
        "`future⟨‹waiting.t›⟩` is of a type of the kind `must`",
        "struct waiting<t> {f: future<t>, n: u32}\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    // [W17]: what is promised has the kind `copy` or `drop`, in Rails as in
    // the core.
    (
        "W17",
        "`promise⟨promise⟨u32⟩⟩` is of a type of the kind `must`",
        "async control c() ■ out\n│ Δ promise(): made {giver: promise<promise<u32>>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
    // [W17]: no trait is implemented for a type that holds a promise or a
    // future, no associated type of an implementation is one, and no type
    // in the signature of a control of a trait is, a payload included.
    (
        "W17",
        "`named` is implemented for `waiter`, which holds a promise or a future",
        "struct waiter {f: future<u32>}\ntrait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for waiter\n│ control name(self: &waiter) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    (
        "W17",
        "`named` is implemented for `[box<promise<u32>>]`, which holds a promise or a future",
        "trait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for [box<promise<u32>>]\n│ control name(self: &[box<promise<u32>>]) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    // In a field of a generic struct, whatever its type arguments are.
    (
        "W17",
        "`named` is implemented for `holder<u32>`, which holds a promise or a future",
        "struct holder<t> {f: future<u32>, n: t}\ntrait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for holder<u32>\n│ control name(self: &holder<u32>) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    (
        "W16",
        "`named` is implemented for `holder<u32>`, which holds a cell",
        "struct holder<t> {f: cell<u32>, n: t}\ntrait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for holder<u32>\n│ control name(self: &holder<u32>) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    // A cell is refused as a cell, whatever it holds ([W16]).
    (
        "W16",
        "`named` is implemented for `[cell<promise<u32>>]`, which holds a cell",
        "trait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for [cell<promise<u32>>]\n│ control name(self: &[cell<promise<u32>>]) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    (
        "W17",
        "the associated type `item` of an implementation is `future<u32>`, which holds a promise or a future",
        "struct plain {n: u32}\ntrait source\n│ type item\n│ control first(self: &self) ■ got {n: u32}\n╵\nimplement source for plain\n│ type item := future<u32>\n│ control first(self: &plain) ■ got {n: u32}\n│ │ ■ got {self.n}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    (
        "W17",
        "the parameter `g` of the control `hand` of the trait `gives` has the type `promise<u32>`, which holds a promise or a future",
        "trait gives\n│ control hand(self: &self, g: promise<u32>) ■ done\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    (
        "W17",
        "the payload field `f` of the control `make` of the trait `makes` has the type `[future<u32>]`, which holds a promise or a future",
        "trait makes\n│ control make(self: &self) ■ made {f: [future<u32>]}\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    // In the key of a map, an end of a link and a cell.
    (
        "W17",
        "the parameter `m` of the control `hand` of the trait `gives` has the type `future<u32> ⇀ u32`, which holds a promise or a future",
        "trait gives\n│ control hand(self: &self, m: future<u32> ⇀ u32) ■ done\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    (
        "W16",
        "the parameter `m` of the control `hand` of the trait `gives` has the type `cell<u32> ⇀ u32`, which holds a cell",
        "trait gives\n│ control hand(self: &self, m: cell<u32> ⇀ u32) ■ done\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    ),
    // `promise()` is decided, where a name of `made` writes the type of
    // what is promised: after `forward` and `capture` nothing writes it,
    // and the call names no control (surface, section 4.3).
    (
        "C1",
        "`promise` is not a control",
        "control c() ■ made {giver: promise<u32>, taker: future<u32>}\n│ forward promise()\n╵\n",
    ),
    (
        "C1",
        "`promise` is not a control",
        "control c() ■ out\n│ m := capture promise()\n│ Δ ▾m: made {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    ),
];

/// The programs beside them that are read: each is a refused one without
/// what it has too much, or with what it lacks.
const READ: &[&str] = &[
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker: future<u32>}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ Δ give(▾giver, 7): given │ gone {value}\n│ ■ out\n╵\n",
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await take(~taker): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await taker.take(): given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    // A `take` that is not awaited takes from a vector, as before.
    "control c() ■ out\n│ v: [u32] := [1]\n│ Δ take(v): item {head, tail} │ empty\n│ ■ out\n╵\n",
    "control c() ■ out\n│ ~v: [[u32]] := [[1]]\n│ Δ v[0].pop(): item {value} │ empty\n│ ■ out\n╵\n",
    // A generic control promises a closed type, and a generic struct holds
    // a future of one.
    "control make<t>(x: t) ■ out {x: t}\n│ Δ promise(): made {giver: promise<[u32]>, taker}\n│ abandon(▾giver)\n│ ■ out {x}\n╵\ncontrol c() ■ out\n│ Δ make(\"a\"): out {x}\n│ ■ out\n╵\n",
    "struct waiting<t> {f: future<u32>, n: t}\ncontrol c() ■ out\n│ ■ out\n╵\n",
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<future<u32>>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
    // The traits with the same shapes and no end of a link.
    "struct waiter {f: [u32]}\ntrait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for waiter\n│ control name(self: &waiter) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    "struct plain {n: u32}\ntrait source\n│ type item\n│ control first(self: &self) ■ got {n: u32}\n╵\nimplement source for plain\n│ type item := [u32]\n│ control first(self: &plain) ■ got {n: u32}\n│ │ ■ got {self.n}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    "trait gives\n│ control hand(self: &self, g: [u32]) ■ done\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    "trait gives\n│ control hand(self: &self, m: u32 ⇀ u32) ■ done\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    "struct holder<t> {f: [u32], n: t}\ntrait named\n│ control name(self: &self) ■ got {n: u32}\n╵\nimplement named for holder<u32>\n│ control name(self: &holder<u32>) ■ got {n: u32}\n│ │ ■ got {1}\n│ ╵\n╵\ncontrol c() ■ out\n│ ■ out\n╵\n",
    // A label after the site, and `forward` where `cancelled` is an own
    // entry.
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ Δ await taker.take(): given {value} │ abandoned │ cancelled\n╞═ take.given: ■ out\n│ ■ out\n╵\n",
    "outcome stops\n├ stopped\n└ halted\nasync control c() ■ given {value: u32} │ abandoned │ cancelled │ …stops\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ forward await take(~taker)\n╵\n",
    // `capture` in the method form.
    "async control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, ~taker}\n│ abandon(▾giver)\n│ t := capture await taker.take()\n│ Δ ▾t: given {value} │ abandoned │ cancelled\n│ ■ out\n╵\n",
    // `promise()` decided where a control exits by it, and where its two
    // ends are used.
    "control c() ■ made {giver: promise<u32>, taker: future<u32>}\n│ ■ Δ promise(): made {giver: promise<u32>, taker}\n╵\n",
    "control c() ■ out\n│ Δ promise(): made {giver: promise<u32>, taker}\n│ abandon(▾giver)\n│ ■ out\n╵\n",
];

#[test]
fn each_misuse_of_a_promise_in_rails_is_refused_where_it_is_read() {
    let mut failures = Vec::new();
    assert_eq!(REFUSED.len(), 51);
    for (clause, message, source) in REFUSED {
        match villanelle_v2::load_surface(source) {
            Ok(_) => failures.push(format!(
                "accepted, `{message}` [{clause}] expected:\n{source}"
            )),
            Err(error) if !error.ends_with(&format!("[{clause}]")) || !error.contains(message) => {
                failures.push(format!(
                    "{error}\n`{message}` [{clause}] expected:\n{source}"
                ));
            }
            Err(_) => {}
        }
    }
    for source in READ {
        if let Err(error) = villanelle_v2::load_surface(source) {
            failures.push(format!("{error}, for a program to read:\n{source}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// `promise`, `future`, `give`, `abandon` and `take` are no reserved words
/// (surface, section 4.3): a control that the program declares with one of
/// the names is what a plain call of the name calls, the method form still
/// reaches `take` of a future, and a local may have any of the names.
#[test]
fn a_declared_control_of_the_name_of_a_form_is_called_in_rails() {
    let named = "control give(n: u32) ■ done {m: u32}
│ ■ done {n + 1}
╵

control abandon(n: u32) ■ done
│ ■ done
╵

control promise() ■ made {a: u32, b: u32}
│ ■ made {1, 2}
╵

async control take(n: u32) ■ given {value: u32}
│ ■ given {n * 10}
╵

async control calls() ■ out {n: u32}
│ Δ promise(): made {a, b}
│ Δ give(a): done {m}
│ abandon(b)
│ Δ await take(m): given {value}
│ ■ out {value}
╵

//! run calls() => done out {20}
";
    let report = script::check_surface(named);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    // Beside a declared `take`, the call is of the control and the method
    // form is of the future.
    let beside = "async control take(n: u32) ■ given {value: u32}
│ ■ given {n * 10}
╵

async control both() ■ out {n: u32}
│ Δ promise(): made {giver: promise<u32>, ~taker}
│ Δ give(▾giver, 7): given │ gone {value} → ⊥
│ Δ await taker.take(): given {value} │ abandoned → ⊥ │ cancelled → ⊥
│ Δ await take(value): given {tenfold}
│ ■ out {tenfold}
╵

//! run both() => done out {70}
";
    let report = script::check_surface(beside);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    // There the call takes what the control declares, and no future.
    let error =
        villanelle_v2::load_surface(&beside.replace("await take(value)", "await take(~taker)"))
            .expect_err("the declared `take` is given a future");
    assert!(error.contains("[C1]") || error.contains("[U11]"), "{error}");
    // A function of the name `promise` is what a call of the name calls,
    // and its call is decided as a `bool`.
    let function = "function promise(): bool := true

control decided() ■ out {n: u32}
│ Δ promise()
│ ├ true  → ■ out {1}
│ └ false → ■ out {2}
╵

//! run decided() => done out {1}
";
    let report = script::check_surface(function);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    // So is a parameter of function type or of control type, in a program
    // with no function of the name.
    let callables = "function no(): bool := false

control given(promise: () → bool) ■ out {n: u32}
│ Δ promise()
│ ├ true  → ■ out {1}
│ └ false → ■ out {2}
╵

control one() ■ made {a: u32}
│ ■ made {5}
╵

control made(promise: () ■ made {a: u32}) ■ out {n: u32}
│ Δ promise(): made {a}
│ ■ out {a}
╵

control calls() ■ out {b: u32, c: u32}
│ Δ given(no): out {b}
│ Δ made(one): out {c}
│ ■ out {b, c}
╵

//! run calls() => done out {2, 5}
";
    let report = script::check_surface(callables);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    // The two names are types only before `<`: a struct of either name is
    // the type it was.
    let structs = "struct promise {n: u32}
struct future {n: u32}

control structs() ■ out {n: u32}
│ p: promise := promise {1}
│ f: future := future {2}
│ ■ out {p.n + f.n}
╵

//! run structs() => done out {3}
";
    let report = script::check_surface(structs);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    let locals = "async control locals() ■ out {n: u32}
│ promise: u32 := 1
│ future: u32 := 2
│ give: u32 := 3
│ abandon: u32 := 4
│ take: u32 := 5
│ ■ out {promise + future + give + abandon + take}
╵

//! run locals() => done out {15}
";
    let report = script::check_surface(locals);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
}

/// `await f.take()` is `await take(~f)` ([U12]): with every `take` of the
/// file in the method form, in a decision, in one that gives a value, in
/// `■ Δ`, in `capture` and in `forward`, Rails gives the same core
/// program, and the formatter keeps each as it is written.
#[test]
fn the_method_form_of_take_gives_the_core_of_the_call_form() {
    // Twelve are written as calls in the file, counted by hand, and
    // nine in the method form.
    assert_eq!(RAILS.matches("await take(~").count(), 12);
    assert_eq!(RAILS.matches(".take()").count(), 9);
    let mut method = String::new();
    let mut rest = RAILS;
    while let Some(at) = rest.find("await take(~") {
        let place = &rest[at + "await take(~".len()..];
        let end = place.find(')').expect("the call is closed");
        method.push_str(&rest[..at]);
        method.push_str(&format!("await {}.take()", &place[..end]));
        rest = &place[end + 1..];
    }
    method.push_str(rest);
    assert_eq!(method.matches("await take(~").count(), 0);
    assert_eq!(method.matches(".take()").count(), 21);
    for written in [
        "n := Δ await taker.take()",
        "t := capture await taker.take()",
        "forward await taker.take()",
        "■ Δ await taker.take(): given {value} → got {value} │ abandoned │ cancelled → none",
        "Δ await fs[1].take(): given {called} │ abandoned → ■ other │ cancelled → ■ other",
        "Δ await f.take()",
    ] {
        assert!(method.contains(written), "{written}");
    }
    let core = |source: &str| surface::elaborate(source).expect("elaborates").print();
    assert_eq!(core(&method), core(RAILS));
    assert_eq!(surface::format(&method).expect("formats"), method);
    let report = script::check_surface(&method);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (18, 18));
}

/// `await a.m(ā)` is the call of the control `m` of the file imported as
/// `a` ([U22]), in a decision as in `forward`, and beside it the method
/// form of `take` on a local: the two are told apart where the files of
/// the program are joined.
#[test]
fn an_awaited_call_of_an_imported_control_is_no_method_call() {
    let library = "pub async control serve(n: u32) ■ done {m: u32}
│ ■ done {n + 1}
╵

pub async control take(n: u32) ■ given {value: u32}
│ ■ given {n + 100}
╵
";
    let entry = "import \"lib.rails\" as lib

pub async control start() ■ out {a: u32, b: u32, c: u32}
│ Δ await lib.serve(1): done {a}
│ Δ await lib.take(2): given {b}
│ Δ promise(): made {giver: promise<u32>, ~taker}
│ Δ give(▾giver, 3): given │ gone {value} → ⊥
│ Δ await taker.take(): given {c} │ abandoned → ⊥ │ cancelled → ⊥
│ ■ out {a, b, c}
╵

pub async control passes() ■ done {m: u32}
│ forward await lib.serve(5)
╵

pub async control keeps() ■ out {n: u32}
│ kept := capture await lib.take(6)
│ Δ ▾kept: given {value}
│ ■ out {value}
╵
";
    let read = |entry: &str| {
        let entry = entry.to_owned();
        surface::elaborate_with_files("main.rails", &mut move |name| match name {
            "main.rails" => Ok(entry.clone()),
            "lib.rails" => Ok(library.to_owned()),
            other => Err(format!("unexpected file {other}")),
        })
    };
    let elaborated = read(entry).unwrap_or_else(|error| panic!("{error:?}"));
    let program = resolve::resolve(&elaborated.program).expect("resolves");
    let outcome = compare(
        &program,
        "start",
        Vec::new(),
        &mut Script::default(),
        &Config::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Same);
    let int = |n: u64| Value::Int(villanelle_v2::int::Int::from_u64(n));
    assert!(
        matches!(
            &outcome.oracle.end,
            End::Done { alternative, payload }
                if alternative == "out" && payload == &[int(2), int(102), int(3)]
        ),
        "{}",
        outcome.oracle.end
    );
    for (entry, alternative, value) in [("passes", "done", 6), ("keeps", "out", 106)] {
        let outcome = compare(
            &program,
            entry,
            Vec::new(),
            &mut Script::default(),
            &Config::default(),
        );
        assert_eq!(outcome.verdict, Verdict::Same, "{entry}");
        assert!(
            matches!(
                &outcome.oracle.end,
                End::Done { alternative: a, payload } if a == alternative && payload == &[int(value)]
            ),
            "{entry}: {}",
            outcome.oracle.end
        );
    }
    // The formatter writes each as it was written.
    let formatted = surface::format_with_files("main.rails", &mut |name| match name {
        "main.rails" => Ok(entry.to_owned()),
        "lib.rails" => Ok(library.to_owned()),
        other => Err(format!("unexpected file {other}")),
    })
    .expect("formats");
    assert_eq!(formatted, entry);
    // A control that the file does not have is refused by its name, as
    // before the method form could be awaited.
    let error = read(&entry.replace("lib.serve(1)", "lib.absent(1)")).expect_err("no such control");
    assert_eq!(error.clause, "U22");
    assert!(
        error
            .message
            .contains("the file imported as `lib` has no declaration `absent`"),
        "{}",
        error.message
    );
}

/// A file that declares controls with the names of the forms does not
/// take the forms from a file it imports ([U21]): there `promise`, `give`
/// and `abandon` are the built-in operations, and the receiver of the
/// method form is read as an expression of that file, whose function it
/// calls.
#[test]
fn the_forms_of_an_imported_file_are_the_built_in_ones() {
    let library = "pub struct item {n: u32}

function first(): usize := 0

pub async control linked() ■ out {n: u32}
│ Δ promise(): made {giver: promise<u32>, taker}
│ Δ promise(): made {other: promise<u32>, spare}
│ abandon(▾other)
│ ~fs := [taker, spare]
│ Δ give(▾giver, 3): given │ gone {value} → ⊥
│ Δ await fs[first()].take(): given {n} │ abandoned → ⊥ │ cancelled → ⊥
│ ■ out {n}
╵

pub control owed() ■ made {giver: promise<item>, taker: future<item>}
│ ■ Δ promise(): made {giver: promise<item>, taker}
╵

pub control settle(g: promise<item>, v: item) ■ done
│ Δ give(▾g, v): given │ gone {value}
│ ■ done
╵
";
    let entry = "import \"lib.rails\" as lib

control give(n: u32) ■ done {m: u32}
│ ■ done {n + 1}
╵

control abandon(n: u32) ■ done
│ ■ done
╵

control promise() ■ made {a: u32, b: u32}
│ ■ made {1, 2}
╵

pub async control start() ■ out {a: u32, m: u32, n: u32}
│ Δ promise(): made {a, b}
│ Δ give(b): done {m}
│ abandon(m)
│ Δ await lib.linked(): out {n}
│ ■ out {a, m, n}
╵

pub async control typed() ■ out {n: u32}
│ Δ lib.owed(): made {giver, ~taker}
│ Δ lib.settle(▾giver, lib.item {8}): done
│ Δ await taker.take(): given {value} │ abandoned → ⊥ │ cancelled → ⊥
│ ■ out {value.n}
╵
";
    let elaborated = surface::elaborate_with_files("main.rails", &mut |name| match name {
        "main.rails" => Ok(entry.to_owned()),
        "lib.rails" => Ok(library.to_owned()),
        other => Err(format!("unexpected file {other}")),
    })
    .unwrap_or_else(|error| panic!("{error:?}"));
    let program = resolve::resolve(&elaborated.program).expect("resolves");
    let outcome = compare(
        &program,
        "start",
        Vec::new(),
        &mut Script::default(),
        &Config::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Same);
    let int = |n: u64| Value::Int(villanelle_v2::int::Int::from_u64(n));
    assert!(
        matches!(
            &outcome.oracle.end,
            End::Done { alternative, payload }
                if alternative == "out" && payload == &[int(1), int(3), int(3)]
        ),
        "{}",
        outcome.oracle.end
    );
    // One link is given and taken, and one abandoned.
    assert_eq!(outcome.oracle.links, 0);
    // The ends of a link of a type of the imported file, in the
    // signatures of its controls and in what the entry binds.
    let outcome = compare(
        &program,
        "typed",
        Vec::new(),
        &mut Script::default(),
        &Config::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Same);
    assert!(
        matches!(
            &outcome.oracle.end,
            End::Done { alternative, payload } if alternative == "out" && payload == &[int(8)]
        ),
        "{}",
        outcome.oracle.end
    );
    // And written by their qualified names in a file that declares no
    // control of the name `promise`.
    let written = "import \"lib.rails\" as lib

pub async control typed() ■ out {n: u32}
│ Δ promise(): made {giver: promise<lib.item>, ~taker}
│ Δ promise(): made {other, spare: future<lib.item>}
│ abandon(▾other)
│ Δ lib.settle(▾giver, lib.item {8}): done
│ Δ await taker.take(): given {value} │ abandoned → ⊥ │ cancelled → ⊥
│ ■ out {value.n}
╵
";
    let elaborated = surface::elaborate_with_files("main.rails", &mut |name| match name {
        "main.rails" => Ok(written.to_owned()),
        "lib.rails" => Ok(library.to_owned()),
        other => Err(format!("unexpected file {other}")),
    })
    .unwrap_or_else(|error| panic!("{error:?}"));
    let program = resolve::resolve(&elaborated.program).expect("resolves");
    let outcome = compare(
        &program,
        "typed",
        Vec::new(),
        &mut Script::default(),
        &Config::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Same);
    assert!(
        matches!(
            &outcome.oracle.end,
            End::Done { alternative, payload } if alternative == "out" && payload == &[int(8)]
        ),
        "{}",
        outcome.oracle.end
    );
}

/// An end of a link passes through generic code bound by a trait where
/// what is promised is an instance at an associated type that has the
/// kind `copy`: no field of `tagged` has the type of its parameter. The
/// generic control `both` passes its own witness on, so the receiver of
/// the callees is still open where it is read.
#[test]
fn an_end_of_a_link_at_an_associated_type_passes_through_generic_code() {
    let source = "struct tagged<t> {n: u32}

trait collection
│ type item
╵

struct texts {}
implement collection for texts
│ type item := string
╵

control lend<rule: collection>(f: future<tagged<rule.item>>, witness: &rule)
    ■ ready {f: future<tagged<rule.item>>}
│ ■ ready {f}
╵

control owe<rule: collection>(g: promise<tagged<rule.item>>, witness: &rule)
    ■ ready {g: promise<tagged<rule.item>>}
│ ■ ready {▾g}
╵

control both<kind: collection>(
    g: promise<tagged<kind.item>>, f: future<tagged<kind.item>>, witness: &kind
)
    ■ ready {g: promise<tagged<kind.item>>, f: future<tagged<kind.item>>}
│ Δ lend(f, witness): ready {passed}
│ Δ owe(▾g, witness): ready {owed}
│ ■ ready {▾owed, passed}
╵

async control c() ■ out {n: u32}
│ Δ promise(): made {giver: promise<tagged<string>>, taker}
│ witness := texts {}
│ Δ both(▾giver, taker, witness): ready {g, ~f}
│ v: tagged<string> := tagged {4}
│ Δ give(▾g, v): given │ gone {value} → ⊥
│ Δ await f.take(): given {value} │ abandoned → ⊥ │ cancelled → ⊥
│ ■ out {value.n}
╵

//! run c() => done out {4}
";
    let report = script::check_surface(source);
    assert!(report.failures.is_empty(), "{}", report.failures.join("\n"));
    assert_eq!((report.runs, report.compared), (1, 1));
    assert_eq!(surface::format(source).expect("formats"), source);
}

/// Compiled code has the promise, and runs the Rails file as the oracle
/// does (`promises_native.rs`). The C header of the file is written, and
/// leaves out what holds a link, as that of a program in the core text does
/// (`promises.rs`, oracle section 16.231): the struct `holder` and every
/// control whose signature holds an end of a link. The checker accepts the
/// file (`promise_rules.rs`). From 16 December 2026 until the header had
/// this rule this test held its refusal by a stand-in, and before that the
/// refusal of `emit_llvm`; each was right while the header or the code had
/// no link (review section 7).
#[test]
fn the_c_header_of_a_rails_program_with_a_promise_leaves_out_what_holds_a_link() {
    let program = villanelle_v2::load_surface(RAILS).expect("resolves");
    for bits in [32, 64] {
        let header = codegen::emit_c_header(&program, bits);
        assert!(!header.contains("vn2_struct_holder"), "{header}");
        for control in program.controls.iter().filter(|c| c.body.is_some()) {
            let entry = format!("int32_t vn2_call_{}(", codegen::symbol_name(&control.name));
            let linked = control
                .parameters
                .iter()
                .map(|parameter| &parameter.ty)
                .chain(
                    control
                        .contract
                        .iter()
                        .flat_map(|a| a.fields.iter().map(|f| &f.ty)),
                )
                .any(|ty| program.link_end_occurs(ty));
            assert_eq!(header.contains(&entry), !linked, "{}", control.name);
        }
        let code = codegen::emit_llvm(&program, bits).unwrap_or_else(|error| panic!("{error}"));
        assert!(code.contains("%vn2.link = type { i32, ptr, ptr }"));
    }
}
