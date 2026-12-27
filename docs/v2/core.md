# Villanelle v2 core calculus

Status: **draft 2**, 19 November 2026. Phase 1, deliverable 1 of the
[redesign plan](../redesign-plan.md). Accepted by the author on 20 November
2026 as the working specification ([index](README.md)). An implementation
is in progress; the [review](review.md) states what of it is verified.

Two independent reviews have been folded in. The first found seven programs
that the checking rules accepted and the semantics left stuck, most of them in
the loan rules. The second, of the repaired rules, found twelve further
problems, seven of them confirmed: accepted programs that get stuck or lose a
resource, a grammar that could not write the borrows the rules speak of, and
an ambiguity in what a borrow name stands for. The rules below include both
sets of repairs; choices 11 and 13 to 18 of section 11 come from the second.
Writing the examples of the [reference model](references.md) added five
clarifications and one rule, [E-Operands] (its section 13; choice 19 here).
Draft 2 adds tasks (sections 6.12 and 7.8). A third review, of all five
phase 1 documents together, read the tasks for the first time and found four
programs that the task rules accepted and the semantics left stuck or with a
lost resource, and that the named boundaries which the corpus added had no
checking rule. The repairs are in [TK3] to [TK6], [E-Await], [E-AwaitHost],
[E-Stop], [N5], [F5] and [F6] (choices 25 to 28 of section 11). The
implementation of the task slice folded three further repairs into [W11],
[E-AwaitHost], [TK6] and [I10] (section 12); the entries there call their
source a second review, but it was made by the implementation and left no
written record. The independent second review of the task rules was made on
23 November 2026 ([task-review.md](task-review.md)); it found the repairs
right and four further defects, RT1 to RT4. The rules answer them since 24
November 2026, in [E-Run], [TK4], [E-MemberFault], [E-Exhaust] and Theorem 4
(section 12); RT1 and RT3 by choices of the author (section 11). Whether the
implementation holds them is for the [review](review.md) to say, in its
section 9. The author has answered the five questions that draft 1 raised
(section 11).

[Index of the v2 design](README.md) · [Fact logic](facts.md) ·
[Reference model](references.md) · [Surface](surface.md) ·
[Plan](../redesign-plan.md) ·
[Rails reference programs](../../experiments/syntax_lab/rails/)

## 1. Purpose and scope

The core is the small language that every v2 program elaborates into. The meaning
of a program is the meaning of its core form. The surface syntax (Rails) is
defined separately, by elaboration into the core.

This document gives three things.

- **The instrumented semantics** (section 6). It executes a core program while
  tracking facts, ownership, borrows and obligations, and it is *stuck* on every
  violation the checker is meant to exclude. It is the definition of validity.
  The phase 2 oracle implements it directly.
- **The checker** (section 7): the judgments a program must satisfy.
- **The claims** (sections 8 and 9): a checked program is never stuck, and the
  erased semantics, which is what release code does, agrees with the instrumented
  one.

Each normative clause has an identifier in brackets, such as **[K3]** or
**[E-Exit]**. The conformance suite of phase 2 takes one accepting and one
rejecting test from every clause.

Core programs are written in Rails glyphs without sugar. One sign is added: `▷`
separates a selector from the command it guards. Surface programs never show it;
they draw the same thing with rails. All program text below is in `text` fences
and is not compiled.

Draft 1 specified the synchronous language: scalars, decisions, loops and
calls (slice 1), data, ownership, resources and faults (slice 2), borrows and
views (slice 3). Draft 2 adds tasks (slice 4) in sections 6.12 and 7.8. The
theory behind `⊨` and the certificates are the
subject of the [fact logic](facts.md); the Rails grammar and the elaboration
into this core are the subject of the [surface](surface.md) document.

## 2. The core in one example

Binary search, as written in Rails:

```text
control bound<order: ordering.comparator>(
    source: &[order.item], rule: &order, needle: &order.item, upper: bool
) ■ position {index: usize} ⇐ index ≤ len(source)
│ ↻ search(start: usize := 0, count: usize := len(source))
│ ║ ⊢ start + count ≤ len(source)
│ ║ ? count = 0 → ■ position {start}
│ ║
│ ║ half: usize := count ÷ 2
│ ║ middle: usize := start + half
│ ║ Δ rule.compare(source[middle], needle): before │ equal │ after
│ ║
│ ╠═ equal
│ ║ ┆ Δ upper: true → high │ false → low
│ ║
│ ╠═ after ∨ low
│ ║ ┆ ↑ search(start, half)
│ ╠═ before ∨ high
│ ║ ┆ ↑ search(middle + 1, count - half - 1)
╵
```

Its core form names every decision site and gives every statement a selector:

```text
control bound⟨order : comparator⟩(source : &[order.item], rule : &order,
                                  needle : &order.item, upper : bool)
    ■ { position {index : usize} ⇐ index ≤ len(source) }

1  ⊤ ▷ s : ↻ search(start : usize := 0, count : usize := len(source))
             ⊢ start + count ≤ len(source)
     1  ⊤                 ▷ z : ? count = 0
     2  z.true            ▷ ■ position {start}
     3  ⊤                 ▷ half : usize := count ÷ 2
     4  ⊤                 ▷ middle : usize := start + half
     5  ⊤                 ▷ c : Δ order.compare(rule, &source[middle], needle)
                                  ▸ before {} │ equal {} │ after {}
     6  c.equal           ▷ u : ? upper
     7  c.after ∨ u.false ▷ ↑ search(start, half)
     8  c.before ∨ u.true ▷ ↑ search(middle + 1, count - half - 1)
```

Reading it:

- A body is a list of guarded statements. It runs once, top to bottom. A
  statement runs when its selector holds for what has happened so far.
- A decision (`z`, `c`, `u`) runs its operation once and records exactly one
  alternative. `c.equal` is the fact "site `c` completed with `equal`".
- A terminator (`■`, `↑`, `□`, `fault`, `⊥`) ends the body for the history that
  reaches it. Statement 3 has selector `⊤` and still does not run after
  statement 2 has exited.
- A loop is a decision whose operation is a local body that may restart itself.
  This loop never leaves, so site `s` has no alternatives and nothing follows it.

The checker establishes, among other things:

| Obligation | Where | Follows from |
| --- | --- | --- |
| Every history ends | End of the loop body | The selectors of 2, 7 and 8 cover `z`, `c` and `u` |
| `index ≤ len(source)` | 2 | Invariant, with `count = 0` |
| `2 ≠ 0` | 3 | Constant |
| `start + half` fits `usize` | 4 | `half ≤ count`, the invariant, and the range of `len` |
| `middle < len(source)` | 5 | `count ≠ 0`, so `half < count`; then the invariant |
| Invariant for the next iteration | 7 | `start + half ≤ start + count` |
| `middle + 1` and `count - half - 1` in range; invariant | 8 | `half < count`; the sum is `start + count` |

No arm is a filler, and no check remains at run time. Deleting the `⊢` line makes
the obligations at 2, 4, 5 and 8 unprovable, and the program is rejected with a
counterexample. Lengths and indices have the type `usize` (section 11, Q3).

## 3. Syntax

Metavariables: `x`, `y` variables; `d` decision sites; `a`, `b` alternatives; `f`
controls; `fn` functions; `ℓ` loops; `S`, `V`, `W`, `R`, `O` declared type names;
`α` type parameters; `ε` effect labels; `φ` logical formulas (section 7.2); `n`
integer literals; `r` float literals; `o` operands. An overbar is a sequence.

In the printed core, `copy` before a struct or variant declaration marks
the declared type as copy. In name positions, including parameters,
fields and payloads, `copy` is an ordinary identifier.

```text
Program       P ::= D̄
Declaration   D ::= struct S⟨ᾱ⟩ {x̄ : τ̄}
                  | variant V⟨ᾱ⟩ {c̄ {x̄ : τ̄}}
                  | view struct W⟨ᾱ⟩ {x̄ : τ̄}
                  | outcome O⟨ᾱ⟩ K
                  | extern resource R [keeps p̄] [on fault release]
                  | policy p[(x : R)] {q₁ {l̄₁} … qₙ {l̄ₙ}}          its states, the first one first ([W19])
                  | require f satisfies p̄                           ([W20])
                  | behavior f {q₁ {k̄₁} … qₙ {k̄ₙ}}                 its states, the first one first ([W22])
                  | function fn⟨ᾱ⟩(x̄ : τ̄) [⊢ φ] : τ := e
                  | [pub] [async] control f⟨ᾱ : C̄⟩(x̄ : π̄) Sig := B
                  | extern [async] control f(x̄ : τ̄) Sig
                  | [async] boundary b(z̄) [retains ȳ] {B} contingency(m : string) {B}    ([E-Supervise])
Boundary parameter z ::= [~]x : τ                `~x` is mutable ([W4])
Signature   Sig ::= [⊢ φ] ■ K [faults] [uses ε̄]
Parameter type π ::= τ | (τ̄) → τ | (τ̄) ■ K      the last two callable ([W14])
Contract      K ::= { a₁ {q̄₁} [⇐ φ₁] │ … │ aₙ {q̄ₙ} [⇐ φₙ] }
Line          l ::= v → ⊥ | v ▸ a₁ → t₁ │ … │ aₙ → tₙ [│ fault → t] | uses ε → ⊥
                  | ■ → ⊥ | ■ a → ⊥
Event         v ::= f | f([y :] x)               the second in a policy with a subject ([W21])
Target        t ::= q | ⊥                        q a state of the policy
Behavior line k ::= w ▸ a₁ → q₁ │ … │ aₙ → qₙ [│ fault → q] | spawn f → q | cancel f → q
                  | ■ a
Its event     w ::= f | next f                   the second for `await next` on a `tasks⟨f⟩`
Payload field q ::= x : τ  |  x : τ ∈ ō          the second for a borrow or view type
Origin        o ::= y  |  y.*                     the second for y : &~V ([T4])

Type          τ ::= bool | uN | iN | usize | f32 | f64 | string
                  | S⟨τ̄⟩ | V⟨τ̄⟩ | [τ] | τ ⇀ τ | box⟨τ⟩ | cell⟨τ⟩ | R | outcome⟨K⟩
                  | promise⟨τ⟩ | future⟨τ⟩
                  | &τ | &~τ | W⟨τ̄⟩ | tasks⟨f⟩
                  | α | α.t

Body          B ::= s₁ … sₙ
Statement     s ::= g ▷ c
Selector      g ::= ⊤ | d.a | g ∧ g | g ∨ g | ¬g
Command       c ::= [~]x [: τ] := o                     bind
                  | S {x̄} := e                           take a struct apart
                  | [~]x := capture ω(ō)                 capture a completed outcome
                  | p ← e                                assign
                  | ⊢ φ                                  obligation
                  | d : ? e                              test
                  | d : Δ ω(ō) ▸ a₁ {x̄₁} │ … │ aₙ {x̄ₙ}    decision
                  | d : Δ await first {F₁ … Fₙ} ▸ cancelled {}    the first of several awaits
                  | d : ↻ ℓ(x̄ : τ̄ := ō) [⊢ φ] {B} ▸ a₁ {x̄₁} │ … │ aₙ {x̄ₙ}    loop
                  | spawn f⟨τ̄⟩(ō) into x                  start a member of a task set
                  | cancel x                              ask the members of a set to stop
                  | d : boundary {B} contingency [x̄] {B}  lexical fault boundary
                  | supervise b(ō)                        run a named boundary
                  | ↑ ℓ(ō)                               again        (terminator)
                  | □ a {ō}                              leave        (terminator)
                  | ■ a {ō}                              exit         (terminator)
                  | fault e                              fault        (terminator)
                  | ⊥                                    impossible   (terminator)
                  | terminate | escalate | recover ↑ ℓ   in a boundary (terminators, [F5], [F6])
                  | terminate n                           end the execution (terminator, [F5])
Operation     ω ::= f⟨τ̄⟩ | α.m | op | outcome | V | x
                  | await f⟨τ̄⟩ | await next | run f⟨τ̄⟩
                  | promise⟨τ⟩ | await take
First         F ::= d : ω(ō) ▸ a₁ {x̄₁} │ … │ aₙ {x̄ₙ}   an operand of await first ([W18])
Operand       o ::= e | &p | &~p | &p[e..e] | &bytes(p) | &~open(p)
                  | x̄ ↦ e | fn⟨τ̄⟩ | f⟨τ̄⟩
Expression    e ::= n | r | true | false | "…" | x | e.x | S {ē} | V.c {ē} | [ē] | ∅
                  | fn⟨τ̄⟩(ē) | e ⊕ e | ⊖ e | len(p) | p[e] | clone(p) | W {ō}
                  | tasks⟨f⟩() | count(x) | τ.min | τ.max | τ(e) | box(e)
                  | cell(e) | contents(e)
                  | ? e → e │ e | ‽ e → e │ e | x(ē)
Place         p ::= x | p.x | p[e]
```

`op` ranges over the built-in operations on vectors, maps, strings, integers
and floats that have several outcomes or an effect. `outcome` decides a captured outcome value and `V`
decides which constructor a variant has, given the variant or a borrow of it.
`⊕` ranges over arithmetic, comparison and Boolean operators. Arithmetic
includes the total operators: `+%`, `-%` and `*%` wrap, and `+|`, `-|` and
`*|` saturate ([E-Arith]). `[ē]` is a vector
of the given elements and `∅` the empty map. `p[e]` indexes a
vector; a map is reached only through operations. `len(p)` applies to vectors,
strings and maps. `τ(e)`, for an integer type `τ`, is the integer `e` as a
value of `τ` ([E-Convert]), and for a float type the number `e` rounded to
`τ` ([E-Float]). A float literal `r` has a decimal point or an exponent:
`1.5`, `0.25e-3`, `1e9`. `f32` and `f64` are the floats ([E-Float]). `box(e)` keeps the value of `e` in storage of its own, and
a place of type `box⟨τ⟩` is used as the `τ` inside it ([E-Box], [C1]); it is
how a variant contains itself ([T1]). An **operand** stands where a value is kept: it is an
expression, or a borrow `&p` or `&~p` of a place. Borrows are written nowhere
else. A **slice** `&p[e₁..e₂]` is a shared borrow of the elements of the
vector `p` from position `e₁` up to, and not including, position `e₂`
([E-Slice]); it has the type of a shared borrow of a whole vector.
For text the positions count UTF-8 bytes and the slice has type `&string`.
A **byte view** `&bytes(p)` is a shared borrow of the text `p` read as the
vector of its UTF-8 bytes ([E-Bytes]); it has the type `&[u8]`, so the
bytes of a text stand wherever a shared borrow of a vector of bytes does.
`bytes(p)` is read so only where no function `bytes` is declared and no
callable parameter has the name; there it is a call.

A program may declare a function `len`, `clone`, `count` or `trim`, or have a
callable parameter of that name. The bare call then means that one, in the
whole program or in the parameter's control. The method form, `e.len()`,
`e.clone()`, `s.count()` and `t.trim()`, always means the built-in one, and the
printer writes it where the bare call would mean another.

A **cell** `cell⟨τ⟩` holds one value of `τ`, its **contents**, and is how
the tasks of a run share one place (the author's choice of 14 December
2026, section 11). `cell(e)` makes a cell of the value of `e`, and
`contents(e)` consumes a cell and is what it held ([E-Cell]). An
**opening** `&~open(p)` is an exclusive borrow of the contents of the cell
at the place `p`, of the type `&~τ`; it is made through the owner of the
cell or through any borrow of it, a shared one too ([E-Open], [B6]). The
contents are reached in no other way: a cell has no field, is not indexed,
measured, compared or cloned, and `open(p)` stands only under `&~`
([C1]). `cell`, `open` and `contents` are read so only where no function
of the name is declared and no callable parameter has it; there they are
calls. A control may have the name: a control is called by a decision and
in no expression.

A **promise** is how one task waits for what another gives (the author's
choice of 14 December 2026, section 11). The operation `promise⟨τ⟩` makes
two values that share one **link**: a `promise⟨τ⟩`, the end that gives,
and a `future⟨τ⟩`, the end that waits ([E-Promise]). `give` consumes the
promise and a value of `τ` and leaves the value at the link for the
future, or gives it back where the future is no more ([E-Give]).
`abandon` consumes the promise and gives nothing ([E-Abandon]). A task
that awaits `take` on an exclusive borrow of the future waits until one
of the two has happened, or until it is cancelled ([E-Take]). The four
have fixed contracts, as the built-in operations of section 6.6 have,
and the corpus prelude lists them beside those
([`prelude.txt`](corpus/prelude.txt)):

```text
promise⟨τ⟩() ■ made {giver : promise⟨τ⟩, taker : future⟨τ⟩}
give(giver : promise⟨τ⟩, value : τ) ■ given {} │ gone {value : τ}
abandon(giver : promise⟨τ⟩) ■ done {}
async take(taker : &~future⟨τ⟩) ■ given {value : τ} │ abandoned {} │ cancelled {}
```

`promise`, `give`, `abandon` and `take` are read so only where no control
of the name is declared, as every built-in operation is. `take` of a
future is awaited and never run, which tells it from the `take` of a
vector (section 6.6).

A parameter of a control may have a **callable type**: `(τ̄) → τ`, a function
from the types `τ̄` to `τ`, or `(τ̄) ■ K`, a control with those parameters and
the contract `K` ([W14]). The operand for it is a function `fn⟨τ̄⟩`, a
control `f⟨τ̄⟩`, a parameter of that callable type, or, for a function type,
a **lambda** `x̄ ↦ e` ([W15]): a function written where it is passed, whose
parameters take their types from the callable type, and which may read the
names around it. `x(ē)` calls a parameter `x` of function type, and a
decision on the operation `x` calls a parameter of control type. Section 4.3
says what a call of a control with callable parameters runs.

A **policy** says in which order things may happen (the author's choice of
25 December 2026, section 11). It is a machine with named states and begins
in the first of them. A state has a line for each operation that matters in
it. The line gives, for each alternative of the operation, the state that
follows, or it is `v → ⊥`, and then the operation must not happen in this
state. `require f satisfies p` puts `p` in force for each run of the control
`f`. A policy `p(x : R)` speaks of one resource, its **subject**, and `extern
resource R keeps p` puts it in force for each `R` that the host makes.
Policies stand in no expression and in no statement. Section 6.13 says what
they mean and section 7.9 how they are checked. The crate reads them since
25 December 2026 ([W19] to [W21]), and its oracle has section 6.13. Its checker
has [PL1] to [PL7] since the day after ([oracle](oracle.md),
sections 16.667 to 16.670, 16.677 and 16.683 to 16.685).

A **behavior** is the other half of this. A policy says what must not happen,
and is silent about the rest. `behavior f {…}` says all that may happen: what a
state does not list cannot happen there. It is a machine of the same shape,
and speaks of the operations of the host, of `emit`, and of what a control
does with its task sets. Nobody writes one by hand. A tool writes the
behaviors of a program into a file, its **contract of behavior**, and compares
that file with a later version of the program ([surface](surface.md), [U33] and
[U34]). The word contract alone means what it means everywhere in this
document, the alternatives of a control. The crate reads, runs and checks
behaviors since 27 December 2026 ([W22], sections 6.13 and 7.9, [PL8]).

The forms with `async`, `await`, `run`, `spawn`, `cancel`, `tasks` and `count`
belong to tasks (sections 6.12 and 7.8). `await next` takes the name of a task
set as its one operand.

`await first` is a decision on several awaited operations, the third part
of the sharing between tasks that the author chose on 14 December 2026
([proposal](sharing-proposal.md), section 3.3). Each operand `F` is a site
of its own with an operation, written without `await`: a cancellable
`extern async control`, `take` of a future, or `next` of a task set, with
the alternatives of that operation but `cancelled` ([W18]). All are
awaited at once; the first to complete selects its alternative at its
site, the order in which they are written deciding between those
complete at the same turn, and the host withdraws the others
([E-First]). The site of the form
has one alternative, `cancelled`, which a cancelled task selects where no
operand has completed (the author's choice of 16 December 2026, section
11). Exactly one site of the form has an alternative where it completes.

Faults also arise from `fault boundary` and its contingency, which are carried
over from v1 and described in section 6.9.

Well-formedness:

- **[W1]** Site names are unique within a control, loops included. Every
  decision, test and loop has one.
- **[W2]** The selector of a statement mentions only sites that precede the
  statement in its own body, or that precede the enclosing loop statement in an
  enclosing body.
- **[W3]** `↑ ℓ` occurs only inside the body of `ℓ`, at any depth. `□` occurs
  only inside a loop body and leaves the innermost loop.
- **[W4]** A name belongs to the body that binds it: the control body or a loop
  body. Nested blocks of the surface do not open scopes. A loop body sees the
  names of the bodies around it. A name is never bound in two nested bodies, and
  all binders of one name in one body give it the same type and mutability.
  The parameters of a control are not mutable: a parameter is never assigned
  or lent exclusively, though what is behind an `&~` parameter is. The same
  holds of a named boundary, but for a parameter that its declaration marks
  `~`: that one is mutable in the work, and in the contingency where it is
  retained ([E-Supervise]).
- **[W5]** Expressions have no effect, cannot fault and always terminate.
  Functions are not recursive. Everything with an effect or several outcomes is
  an operation, and occurs only in a decision or a capture.
- **[W5a]** A function reads its arguments and keeps nothing. Its parameters
  have types of kind `copy`, or shared borrow types `&τ`. The argument for a
  borrow parameter is a place, which the function reads where it is; no borrow
  value is made. Its result is not a borrow or a view. `contents(e)`
  consumes a cell, so it stands in the body of a control and not in a
  function or a lambda; and neither opens a cell, since an opening is an
  operand and no expression.
- **[W6]** Borrow types `&τ`, `&~τ` and view types occur only as the types of
  parameters, locals, loop parameters and payload fields, and as fields of view
  structs. They never occur inside `S`, `V`, `[τ]`, `⇀`, `box⟨τ⟩`, `cell⟨τ⟩`, `promise⟨τ⟩`, `future⟨τ⟩` or `outcome⟨K⟩`, never
  as a type argument, and never as what a borrow refers to, but for one
  case: a view is lent exclusively. `&~W` is the type of a parameter of a
  control, and of a parameter of a control type, and of nothing else; no
  view is lent shared. The fields of a
  view struct have borrow types, view types and types of kind `copy` only, so
  a view never owns anything that must be completed.
- **[W7]** A contract lists each alternative once. A formula `⇐ φ` mentions only
  the parameters and the fields of its own alternative. A field may have the
  name of a parameter, and then the formula of its alternative does not
  mention that name. For an `&~` parameter
  `y`, `y` means the value at completion and `old(y)` the value at entry.
- **[W8]** A name of borrow type stands for the borrow itself where a borrow
  is expected: as an operand for a parameter, a payload field, a loop
  parameter or a field of a view that has borrow type, as the value of a bind
  whose written type is a borrow type, and as a payload of `□` ([W9]).
  Everywhere else it stands for the value it refers to; an untyped bind
  expects a value. A field of a view that has borrow type is read in the same
  two ways. `r ← e` writes the value of `e` through `r`. A name of borrow
  type is never assigned and never bound `~`: it borrows the same place for
  as long as it lives. A name of view type may be bound `~`, and so may a
  loop parameter of view type. A view is never assigned whole, and no field
  of a view that holds a borrow or a view is assigned, so its borrows too
  stay where they are; its other fields are assigned where the view is a
  mutable place ([C1]), in a name bound `~` or behind an exclusive borrow.
- **[W9]** A loop statement lists the alternatives that the `□` statements of
  its body use, with a name for each payload field. A payload field of a loop
  has the type of the operand that leaves through it, so a name of borrow or
  view type leaves as the borrow or view it is. A payload field of a
  contract that has a borrow or view type always has `∈`. A payload name of a
  loop has none; it holds the loans of the value that leaves ([L1]).

- **[W10]** `await`, `spawn`, `cancel` and `tasks⟨f⟩()` occur only in the body
  of an `async control`, and `run` only in a control that is not `async`. An
  `async control` is invoked only by `await f`, `run f` and `spawn f`. The `f`
  of `spawn f` and of `tasks⟨f⟩` is a defined `async control`, the
  **producer** of the set. The normal body of an `async boundary` is async
  and follows the same task rules as an async control. Only an async body
  can supervise that declaration. An ordinary named boundary and every
  named contingency execute synchronously.
- **[W11]** `tasks⟨f⟩` is the type of a local, bound once by
  `~x : tasks⟨f⟩ := tasks⟨f⟩()`, and of nothing else: not a parameter, a loop
  parameter, a payload field, a field or an element. A task set is never
  moved, lent or assigned. `spawn … into x`, `await next(x)`, `cancel x` and
  `count(x)` name it directly. `await next(x)` occurs only in a decision or
  as an operand of `await first` ([W18]), not in `capture`.
- **[W12]** The alternative `cancelled` never has a payload. An
  `extern async control` that lists it is **cancellable**, and there the
  alternative has no condition either: a cancelled task receives it without
  the host being asked ([E-AwaitHost]). The awaited `take` of a future
  lists it too, with what [E-Take] says of it. In the contract of
  a defined control it is an alternative like any other: the body exits with
  it, in practice to pass on the `cancelled` of an operation it awaited. The
  contract of a producer has no alternative `empty`. In `await first` the
  operations' `cancelled` is not written: the form has one of its own
  ([W18], [E-First]), which is selected too where the host completes one
  of its operations with `cancelled`, as [E-Extern] lets it.
- **[W13]** A borrow never refers to a box: `&box⟨τ⟩` and `&~box⟨τ⟩` are no
  types, since a box is lent as the `τ` inside it ([C1]).
- **[W14] Callable types.** A callable type is the type of a parameter of a
  defined control that is not `async`, and of nothing else: not of a
  function, an extern control, a local, a loop parameter, a payload field, a
  field or an element, nor a type argument or a part of another type. In
  `(τ̄) → τ` each `τᵢ` has kind `copy` or is a shared borrow type and `τ` is
  no borrow or view type, as for a function ([W5a]). In `(τ̄) ■ K` the
  parameter and payload types hold no resource, the payloads no borrow or
  view, and `K` has no condition. A parameter `x` of callable type is used
  only by calling it, `x(ē)` for a function type and a decision on `x` for
  a control type, and as the operand for a callable parameter of the
  same type; it is never read otherwise, bound, captured, taken into the
  care of a boundary or passed to anything else. The operand for a parameter of callable type `π` is one of
  these, and occurs nowhere else:
  - for `(τ̄) → τ`, a function `fn⟨τ̄′⟩` with no precondition whose
    parameter types are `τ̄` and whose result is `τ`, or a lambda ([W15]);
  - for `(τ̄) ■ K`, a defined control `f⟨τ̄′⟩` that is not `async`, is pure
    (fact logic, [I10]), has no precondition, no condition, no `faults` and
    no callable parameter, whose parameter types are `τ̄` and whose contract
    has the alternatives of `K` in their order, each with the payload types
    of `K` in their order;
  - a parameter of the calling control that has the type `π`.

  A control with a callable parameter is invoked only by a decision or a
  capture in a defined control: not by the host, by a script or by a named
  boundary.
- **[W15] Lambdas.** A lambda `x̄ ↦ e` has one parameter for each type of
  its function type, of that type, and its body `e` is an expression of the
  result type that contains no lambda. Its parameters are names of the
  lambda alone. Every other name that `e` mentions is a name of the body
  around the operation, or a parameter of its control, that the lambda
  **captures**: of a type that is not callable, not an exclusive borrow and
  not a view. A captured name is read where the operation is ([O3]): it is
  available there ([O1]), and the lambda moves nothing.
- **[W16] Where no cell stands.** A type **holds a cell** when it is a cell
  type, or a borrow, a vector, a map or a box of a type that does, or a
  struct, a variant or `outcome⟨K⟩` with a field or a payload that does,
  at any depth. Three places take no such type. No type in the signature of
  an `extern control` holds a cell, neither a parameter type nor the type of
  a payload field: a host knows nothing of an opening, and is lent the
  contents of a cell for one call, by an opening given for a parameter of
  the type `&~τ`. The key type of a map holds no cell: a map keeps its keys
  in their order, and an opening would change a key where it stands,
  through the shared borrow of it that `entry_at` gives. And no capability
  is implemented for a type that holds a cell, nor with an associated type
  that does, and no type in the signature of a control of a capability
  holds one, neither a parameter type nor the type of a payload field:
  generic code takes a control of a capability for a function of
  the values it is given (fact logic, [I10]) and lends it places while it
  may hold an opening ([L3]), and neither would be right of a control that
  opened a cell.
- **[W17] Promises.** In `promise⟨τ⟩` and `future⟨τ⟩` the type `τ` has the
  kind `copy` or `drop` ([T1]): what was given and is not taken holds no
  obligation, and is destroyed with the future that would have taken it
  ([E-Take]). A type parameter has neither kind until a bound says so
  ([T1a]), and generic code makes a promise of one there alone. A type **holds a
  promise**, or **a future**, when it is that type, or a borrow, a vector,
  a map, a box or a cell of a type that does, or a struct, a variant or
  `outcome⟨K⟩` with a field or a payload that does, at any depth. Three
  places take no type that holds either, as they take none that holds a
  cell ([W16]). No type in the signature of an `extern control` does: a
  host knows nothing of a link. The key type of a map does not: a promise
  and a future are not compared ([C1]). And no capability is implemented
  for such a type, nor with an associated type that is one, and no type in
  the signature of a control of a capability is one: generic code takes a
  control of a capability for a function of the values it is given (fact
  logic, [I10]), and what `give` selects depends on the link, of which no
  term speaks. A fourth place is the signature of the control with which
  an execution starts (section 8): an end that the execution was handed
  would have its other end outside it, and what was given through it
  would be part of no observation (section 6.11).
- **[W18] The first of several awaits.** In `d : Δ await first {F₁ … Fₙ}
  ▸ cancelled {}` there is at least one operand, and each `Fⱼ = dⱼ :
  ωⱼ(ōⱼ) ▸ āⱼ` has an operation of one of three kinds: a cancellable
  `extern async control` ([W12]), with the operands of a call of it; `take`,
  with the operand of an awaited `take`; or `next`, with the name of a
  task set ([W11]). A defined `async control` is none of them: to end one
  in the middle is a stop ([E-Stop]), which the language keeps for the
  members of a set. `āⱼ` lists the alternatives of `ωⱼ` but the
  `cancelled` of an operation of the host and of `take`, which is the
  form's: `given {x}` and `abandoned {}` for `take`. `next` is not
  cancellable, and lists those of the producer and `empty`; a `cancelled`
  in the contract of the producer is an alternative like any other
  ([W12]), with which a member exited, and is listed. The sites `d`, `d₁`, …, `dₙ` are distinct ([W1]),
  and no set is the operand of two `next`. The form is a decision and
  nothing else, as `await next(x)` is ([W11]), and it occurs only where
  an `await` does ([W10]).
- **[W19] Policies.** A policy has at least one state, and no two of its
  states have one name. An event `v` names an extern control, `emit`, or a
  defined control, and a generic control stands for each of its instances.
  It names no control of a capability, no named boundary and no other
  built-in operation. A state has at most one line for each event, for each
  effect, for `■` and for each `■ a`. The line of an event
  gives each alternative of the operation's contract exactly once, and
  `fault` exactly where the signature of the operation says `faults`. The
  line `uses ε → ⊥` stands for `v → ⊥` for each extern control, and for
  `emit`, whose signature has the effect `ε` and for which the state has no
  line of its own. Where no operation of the program has the effect it stands
  for none, so a library can forbid what a program does not have. `■ → ⊥` and `■ a → ⊥` speak of the exits of the control
  that the policy is required of.
- **[W20] Requirements.** `require f satisfies p̄` names a defined control `f`
  and policies without a subject, and no policy is required of `f` twice.
  Where a line of one of them says `■ a`, the contract of `f` has the
  alternative `a`.
- **[W21] Policies with a subject.** In `p(x : R)` each event is `f(x)`, for
  a control `f` with exactly one parameter whose type is `R`, `&R` or `&~R`,
  or `f(y : x)`, which names such a parameter `y`. There `uses ε` stands for
  the operations that are given an `R` in such a parameter. The policy has no
  line with `■`. An operation that can lead the policy from one state to
  another is given its subject by value or exclusively: that parameter has
  the type `R` or `&~R`. So what many may do at once, through shared
  borrows, changes no state. `extern resource R keeps p̄` names policies whose
  subject has the type `R`, each once.
- **[W22] Behaviors.** `behavior f` names a defined control `f`, and no control
  has two. A behavior has at least one state, and no two of its states have one
  name. An event is an extern control, `emit`, or `next g`; `spawn`, `cancel` and
  `next` name a defined `async` control `g`. A generic control stands for each of
  its instances, as `f`, as a member and as the control of a set. A state has at
  most one line for each event, for each `spawn g`, for each `cancel g` and for
  each `■ a`. A line with alternatives lists at least one way in which the
  operation completes, and each at most once: alternatives of its contract, for
  `next g` those of `g` and `empty`, and `fault` where the signature of the
  operation says `faults`. `■ a` names an alternative of `f`.

A decision with one alternative and no payload is how the core writes a plain
call such as `emit(e)`.

## 4. Types, kinds and contracts

### 4.1 Usage kinds

Every type has one of three usage kinds, ordered `copy < drop < must`.

| Kind | Meaning | Types |
| --- | --- | --- |
| `copy` | May be duplicated; reading it leaves the source available | `bool`, integers, floats, `&τ`, views of shared borrows, structs and variants declared `copy` whose components are all `copy` |
| `drop` | Has one owner; reading it by value moves it; may be destroyed silently | `string`, `[τ]`, `τ ⇀ τ`, `box⟨τ⟩`, `cell⟨τ⟩`, `future⟨τ⟩`, `&~τ`, views that hold an exclusive borrow, other structs and variants |
| `must` | Has one owner; may not be destroyed; must be consumed by an operation | Resources `R`, `outcome⟨K⟩`, task sets, `promise⟨τ⟩` |

- **[T1]** The kind of a struct, variant, vector, map, box or cell is the
  largest kind among its components, and at least `drop` unless it is a
  struct or a variant declared `copy`; a box is never `copy`, and neither
  is a cell, nor a struct or a variant with a field that holds one. A
  struct, a variant or `outcome⟨K⟩` contains itself only inside a vector,
  a map or a box: no field of it, payload of it or field of those holds a
  value of its own type directly, and a cell holds its contents directly,
  as a field does. A promise and a future are neither `copy`, and a struct,
  a variant or `outcome⟨K⟩` does not contain itself in one.
- **[T1a]** A type parameter has kind `must` and is not fault-releasable, unless
  its bounds say otherwise. A bound may name the kind `copy` or `drop`
  (surface, [U29]). The type parameter has that kind then and is
  fault-releasable ([T3]), and one of the kind `copy` is clonable
  ([E-Build]). Generic code may do with a value only what the bounds of its
  type allow.
- **[T2]** Destroying a `drop` value runs no program code and is not observable,
  with one exception: where a future is destroyed, the holder of its promise
  finds it gone ([E-Give]). An implementation may destroy a `drop` value at
  any point after its last use and no later than the end of its scope. A
  value of a type that holds a future ([W17]) it destroys where section 6
  does and no earlier: at the end of its scope, where it is overwritten, or
  with the value it is part of.
- **[T3]** A type is **fault-releasable** when it has kind `copy` or `drop`, or
  is a resource declared `on fault release`, or is an aggregate (a struct, a
  variant, a vector, a map, a box or a cell) or `outcome⟨K⟩`
  all of whose components and payload types are fault-releasable, or is a task
  set, whose members can be stopped ([E-Stop]), or is a promise, which a
  fault or a stop abandons ([E-Abandon]).

### 4.2 Contracts

A contract is a closed set of alternatives. Each alternative has a payload and
may state a condition `⇐ φ` that holds whenever it occurs. A signature may also
state a precondition `⊢ φ`, the permission `faults`, and the effects it `uses`.

- **[T4]** A borrowed payload field `x : &τ ∈ ō` names the borrow or view
  parameters it may be derived from. A payload borrow has no other origin.
  The origin `y.*` names the shared borrows that the view behind a parameter
  `y : &~V` holds, and not the view: a field that names it holds no
  exclusive borrow, and it derives from what those borrows refer to, which
  the caller lent before the call and which nothing in the call can change,
  since a borrow field of a view is never assigned ([W8]). The origin `y`
  of such a parameter is the view and everything it lends.
- **[T5]** An `extern` signature is trusted. Its conditions, payload types,
  effects and resource behavior are assumptions about the host, listed in the
  trust report. A defined control's signature is checked against its body.
- **[T6]** `outcome⟨K⟩` is allowed only when no payload of `K` contains a borrow
  or a view.

Generic definitions are checked once, against their bounds. The dynamic
semantics is given for closed instances: every type parameter is replaced by a
type and every capability call `α.m` by the control that implements it.

### 4.3 Callable parameters

A control with callable parameters is checked once, as a generic definition
is (section 7): in its body a call of a function parameter is a symbol, and a
decision on a control parameter is a decision on a pure operation whose
answer is not known (fact logic, [S5], [I10]). The dynamic semantics is given
for the **closed program**, in which every callable parameter is replaced by
its operand, as the author chose on 9 December 2026: each call names a closed
instance, which calls directly, and no closure is a value.

- A lambda `x̄ ↦ e` of a control is a function `λ` of the closed program:
  its parameters are `x̄`, then one for each name `z` that it captures, in
  the order of their first mention in `e`, of type `&τ` for a name of type
  `τ` (the `τ` inside it for a box, [W13]), or of `z`'s own type where that
  is a shared borrow; its body is `e`. Its captures are the fields `z̄` of a
  view struct `W_λ` of those types, and `W₀` is a view struct with no field.
- A decision or capture on a control `f` whose operands for its callable
  parameters are `c̄` invokes the instance `f{c̄}`. In its signature each
  callable parameter `x` keeps its place and has the type `W_λ` where it is
  given a lambda and `W₀` where it is given a named function or control.
  In its body each call of a callable parameter calls the operand given
  for it: `x(ē)` becomes `fn(ē)` for a function, and `λ(ē, x.z₁, …, x.zₖ)`
  for a lambda; a decision on `x` becomes one on the control `g`, at the
  same site, with its arms in their order. At the call, the operand of the
  lambda becomes the view `W_λ {ō}`, with `&z` for a captured name `z`, or
  `z` itself for a name of shared borrow type ([W8]), and a named function
  or control becomes `W₀ {}`.
- A callable parameter passed on passes on what it stands for: in the
  instance `f{c̄}`, the operand `x` for a parameter of a callee stands for
  the operand that `c̄` gives `x`, and passes on its view.

A lambda calls no callable parameter ([W14]), so a lambda is one function of
the closed program whatever instance it is in, and a program has finitely
many instances. A formula of the signature of `f{c̄}` that calls a function
parameter calls the function that replaced it, which [E-Formula] evaluates
as it evaluates any function.

## 5. Histories

An **atom** is a pair `d.a` of a decision site and one of its alternatives. A
test has the alternatives `true` and `false`. A loop has one alternative for each
name used by a `□` in its body.

A **history** `Φ` is the set of atoms established so far in one run of one body.
Satisfaction is ordinary: `Φ ⊨ ⊤`; `Φ ⊨ d.a` when `d.a ∈ Φ`; and the Boolean
connectives as usual. An atom that has not been established is false.

- **[H1]** Each run of a body starts with the empty history. This includes each
  iteration of a loop.
- **[H2]** A site is reached at most once in a run of its body. When its
  operation completes with alternative `a`, the atom `d.a` joins the history. A
  history therefore holds at most one atom per site.
- **[H3]** An atom, once established, stays. A selector that held keeps holding
  for the rest of the run, unless it contains `¬`.
- **[H4]** A loop body may consult the history of the bodies around it, which
  does not change while the loop runs.

Atoms come in two sorts. An **event atom** records the completion of an
operation with an effect, and has no further meaning. A **logical atom** has a
meaning: a formula over the values the operation was given and returned. A test
`d : ? e` gives `d.true` the meaning `e` and `d.false` the meaning `¬e`. A
decision on an operation with conditions gives `d.a` the meaning `φₐ`. The
meaning is what lets the checker discard histories that cannot happen
(section 7.2).

## 6. Instrumented semantics

### 6.1 Values, places and slots

```text
Value   v ::= n | r | true | false | "…"
            | S {v̄} | V.c {v̄} | [v̄] | {k̄ ↦ v̄}
            | res(r)                      a resource, r its identity in the host
            | out(a, v̄)                   a captured outcome
            | ref(m, π, t)                a borrow: mode m ∈ {shr, exc}, place π, tag t
            | W {v̄}                       a view
            | promise(k) | future(k)      the two ends of the link k
Place   π ::= (ς, x) | π.x | π[n] | π[k]  a variable of scope instance ς, then a path
            | π[n..n′]                    a range of elements, which ends a place
            | open(π)                     the contents of the cell at π
Slot      ::= v | ◌                       available with value v, or moved
```

Data has value semantics. There is no heap of shared objects: a value is a tree,
each variable owns its tree, and the only way to refer to part of another
variable's tree is a borrow. A **range** `π[n..n′]`, with `n ≤ n′`, stands
for the elements `π[n]` to `π[n′ - 1]` of the vector at `π`; the value at it
is the vector of those elements, and its element `k` is the place `π[n + k]`.
A place **lies within** another when the other is a prefix of it, or when
the other is the range `π[n..n′]` and it is `π[m]`, followed by any path,
with `n ≤ m < n′`, or a range `π[m..m′]` with `n ≤ m ≤ m′ ≤ n′`. Two places
**overlap** when one lies within the other, or when they are ranges of one
vector that share an element.

A text is stored as the bytes that encode its scalars in UTF-8 ([E-Text]),
and a place of a text has elements and ranges as that of a vector has:
`π[n]` is the place of its byte `n`, and `π[n..n′]` the range of its bytes
`n` to `n′ - 1`. A borrow **reads** the text at its place, or the range of
one, in one of two ways: as text, as every borrow of the type `&string`
does, or **as bytes**, as a byte view does ([E-Bytes]). Read as bytes, the
value at the place is the vector of those bytes, each a `u8`. In the same
way a borrow reads a vector of `u8` at its place, or the range of one, as
that vector, or **as text**, as the borrow that `as_text` gives does
([E-AsText]). Read as text, the value at the place is the text that those
bytes encode. A text read as bytes and then as text is read as it is
stored, and so is a vector read as text and then as bytes. The reading
belongs to the borrow and names no storage: whether a place lies within
another, and whether two overlap, is as said above, however they are read.

The values `r` of `f32` and `f64` are those of IEEE 754 ([E-Float]).

A box adds no value of its own: a value of type `box⟨τ⟩` is a value of `τ`,
which the box keeps in storage of its own ([E-Box]). A place within a box is
a place within that value, and no step of a path goes into the box.

A cell adds no value of its own either: a value of type `cell⟨τ⟩` is a value
of `τ`, its **contents**, kept where the cell is. But the contents are a
place of their own, `open(π)` for the cell at `π`, and no part of the place
of the cell, as what is behind a borrow is no part of the borrow. One place
**reaches** another when it is a prefix of it, or a range that holds its
element as said above, whatever steps follow: a place reaches the contents
of every cell in it, the contents of the cells in those, and so on. A place
lies within another only when the other reaches it and no step `open`
follows the other's own steps in it. So `open(π)` and the places within it
lie within no place of which `π` is a part, and overlap none; among
themselves they lie within and overlap one another as the places of any
value do, as far as the next step `open`.

A promise is the one exception to the tree. The values `promise(k)` and
`future(k)` are the two **ends** of the **link** `k`, which is storage of
its own and part of neither. Each end is owned as any value is, by one
slot or as a part of one value, and is never copied. What the two share
is the state of `k` (section 6.12), and through it a value passes from
the holder of the one to the holder of the other.

### 6.2 Configurations

A **scope** `Σ = ⟨ς, B, pc, ρ, Φ⟩` is one run of one body: a fresh identity, the
body, the index of the next statement, the slots of the names bound so far, and
the history.

An **activation** is one call of a control: a nonempty stack of scopes, the
control body first and one scope for each loop currently entered and for the
body of each lexical boundary currently entered, or for its contingency in its
place (section 6.9), together with
the control's declared effects and fault permission. Variables are looked up
from the innermost scope outward. `Φ*` is the union of the histories of the
activation's scopes.

A **configuration** is `⟨Ā, W, T, mode⟩`: a stack of activations, the host world
`W` (section 6.6), the tag table `T` (section 6.3), and a mode, which is `run`,
`fault(message)` or a final result.

### 6.3 Borrow tags

The tag table records which borrows are still usable. Every slot gets an *owner
tag* when it is bound. Every borrow gets a fresh tag whose parent is the tag it
was made through: the owner tag for `&x`, or the tag of `r` for a reborrow
through `r`. A tag has a mode, a place, a parent, and is alive or dead.

- **[B1] Access.** An access through tag `t` to place `π`, reading or writing,
  requires that `t` is alive, that `π` lies within the place of `t`, and, for
  writing, that `t` is an owner tag or has mode `exc`. Otherwise the
  configuration is stuck.
- **[B2] Invalidation.** The access then kills every other live tag `u` whose
  place overlaps `π`, unless `u` is an ancestor of `t`, in these cases: for a
  write, always; for a read, when `u` has mode `exc`. Killing a tag kills its
  descendants.
- **[B3] Creation.** Making a shared borrow of `π` through `t` is a read access
  followed by a fresh tag with mode `shr`. Making an exclusive borrow is a write
  access followed by a fresh tag with mode `exc`.
- **[B4] Moves and destruction.** Moving a value out of a slot, assigning to it
  and destroying it are write accesses through the owner tag. When a scope ends,
  the owner tags of its slots are killed.
- **[B5]** Operations that change the shape of a collection (insert, remove,
  push, pop) are write accesses to the whole collection. Reading or writing one
  element is an access to that element's place only.
- **[B6] Cells.** The contents of a cell are reached through an **opening**
  and in no other way. Opening the cell at `π`, where `π` is reached through
  the tag `t`, is a read access through `t` to `π` ([B1], [B2]). It then
  kills every live tag whose place `open(π)` reaches (section 6.1): the
  earlier openings of the cell, the borrows made through them, and the
  openings of the cells in its contents. And it makes a fresh tag with the
  mode `exc`, the place `open(π)` and the parent `t`. So an opening asks no
  more of the cell than a shared borrow does and leaves the borrows of the
  cell alive, and at any moment one tag at most, with the tags made through
  it, gives access to the contents. A write access to a place `π′`, by any
  of [B2] to [B5], also kills every live tag whose place `π′` reaches and
  that does not lie within `π′`: a write to a cell, or to a place that holds
  one, is a write to its contents. A read access kills no such tag: reading
  a cell does not read its contents. Nothing happens to a tag at an `await`
  or at a turn ([E-Turn]): an opening that the opening of another task
  ended while its task waited is dead where it is next used ([B1]).

Copying a shared borrow copies its tag. Moving an exclusive borrow moves its
tag. Neither is an access.

A C caller of a compiled control must supply arguments with the ownership
and borrowing relations of the Rails signature. A by-value owner transfers
to the callee. Shared borrows may overlap other shared borrows. An
exclusive borrow requires exclusive access to its place until the call
releases it. In particular a comparator borrowed by an operation on a
whole collection must live outside every collection the call consumes
or borrows exclusively, even if a row's address would stay stable. A
caller can instead lend a separate comparator value. The C caller
establishes these conditions before the call.

### 6.4 Expressions

`e ⇓ v` evaluates an expression in the current activation. It can change slots
(a move) and tags (an access), and nothing else.

An expression is **consumed** when its value is kept: as the value of a bind,
the source of an assignment, an operand given by value, a payload field, a
field of a constructor, the operand of `box`, of `cell` or of `contents`,
or the value of a loop parameter. Every other
occurrence is a **read**: an operand of an operator, an argument of a
function, the base of a field or an index, the place of `len` or `clone`, a
term of a formula.

- **[E-Var]** `x` looks up the slot of `x`. If `x` has no slot, or the slot is
  `◌`, evaluation is stuck. A read, and a consumed `x` whose type has kind
  `copy`, yield the value after a read access and leave the slot as it is. A
  consumed `x` of any other kind yields the value after a write access, and
  the slot becomes `◌`. Where [W8] makes a borrow name stand for what it
  refers to, that value is read through the borrow's tag.
- **[E-Field]**, **[E-Index]** `e.x` and `p[e]` read a component after a read
  access to its place, through the owner tag or, when the path passes through
  a borrow, through that borrow's tag. A consumed component has kind `copy`
  ([O3]). An indexed place, wherever it is evaluated (read, borrowed or
  assigned), is stuck when the index is not less than the length. Through
  a borrow of a range `π[n..n′]` ([E-Slice]) the index `k` counts from the
  first element of the range and is compared with its length `n′ - n`: the
  element is `π[n + k]`. `len(p)` of such a borrow is `n′ - n`.
- **[E-Limit]** For an integer type `τ`, `τ.min` and `τ.max` are the least
  and the greatest value of `τ` (fact logic, [A1]), and `usize.max` is the
  greatest `usize` of the run ([A2]). `τ.min` is read so only where no name
  `τ` is in scope; then it is the field `min` of that name.
- **[E-Convert]** For an integer type `τ`, `τ(e)` reads `e`, an integer of
  any integer type, and is the same integer as a value of `τ`. It is stuck
  when that integer is not a value of `τ`. A conversion keeps the number,
  its sign included: it never wraps, cuts or saturates. `τ(e)` is read so
  only where no function `τ` is declared; then it is a call of that
  function. A conversion is proved to fit by [P5], unless every value of
  the type of `e` is a value of `τ`.
- **[E-Arith]** `e₁ ⊕ e₂` on integers of type `τ` is stuck when the mathematical
  result is not a value of `τ`, and for division when the divisor is zero.
  Division truncates toward zero, and the remainder has the sign of the
  dividend. The wrapping and saturating operators are total and never stuck.
  `e₁ +% e₂`, `e₁ -% e₂` and `e₁ *% e₂` are the mathematical result modulo
  the number of values of `τ` (`2ᴺ` for `uN` and `iN`, `usize.max + 1` for
  `usize`), as the value of `τ` that is congruent to it. `e₁ +| e₂`,
  `e₁ -| e₂` and `e₁ *| e₂` are the mathematical result where it is a
  value of `τ`, and otherwise the bound of `τ` that it passes. Their
  operands are evaluated as those of any operator, with their own
  obligations, and they bind as `+`, `-` and `*` do.
- **[E-Float]** The values of `f32` and `f64` are those of IEEE 754 binary32
  and binary64: the finite numbers, with `-0.0` beside `0.0`, the two
  infinities, and NaN. No step tells two NaNs apart, so the core has one.
  A literal `r` is the value of its type nearest to the decimal number it
  writes, ties to even. `e₁ + e₂`, `e₁ - e₂`, `e₁ * e₂` and `e₁ / e₂` on floats
  of one type give the result of IEEE 754, rounded to nearest with ties to
  even. They are never stuck: a division by zero gives an infinity or NaN.
  `-e` changes the sign. The comparisons are IEEE's: `e₁ = e₂` is true where
  neither is NaN and the numbers are equal, so that `-0.0 = 0.0` and NaN is
  equal to nothing, itself included; `≠` is the negation of `=`; `<`, `≤`, `>`
  and `≥` are false where either operand is NaN and order the numbers
  otherwise. For a float type `τ`, `τ(e)` reads an integer or a float and is
  the value of `τ` nearest to it, ties to even: an `f64` too large for `f32`
  becomes an infinity of its sign, and NaN stays NaN. It is never stuck. A
  float becomes an integer only by the decision of section 6.6. The
  operands are evaluated as those of any operator, with their own
  obligations (the author's choices of 7 December 2026, section 11).
- **[E-Bool]** `e₁ ∧ e₂` evaluates `e₁` and, only when it is true, `e₂`.
  `e₁ ∨ e₂` evaluates `e₂` only when `e₁` is false. Expressions have no
  effects ([W5]), so the order shows in one thing: the left operand can keep
  the right one from being evaluated where it would be stuck, as in
  `b ≠ 0 ∧ a ÷ b > 1`. `¬` and the comparisons evaluate their operands.
- **[E-Cond]** `? e₁ → e₂ │ e₃` evaluates `e₁`, and then `e₂` where it is
  true and `e₃` where it is false; the value is that of the branch
  evaluated, and the other branch is not evaluated, so a branch may rely on
  its condition as the right operand of `∧` relies on the left one, as in
  `? b ≠ 0 → a ÷ b │ 0`. The branch is evaluated as the conditional is:
  consumed where the conditional is consumed, and read where it is read
  (the author's choice of 9 December 2026). The second branch may be a
  conditional, which chains; a conditional in the condition, in the first
  branch or in an operand of an operator is bracketed.
- **[E-Select]** `‽ e₁ → e₂ │ e₃`, the select, evaluates `e₁`, then `e₂`,
  then `e₃`, whatever `e₁` is; its value is that of `e₂` where `e₁` is true
  and that of `e₃` where it is false. Both branches are evaluated, so the
  select is stuck where either branch is, in that order: neither may rely
  on the condition. Its type is `copy` ([C1]), so evaluating a branch
  consumes nothing. It chains and is bracketed as the conditional is, and
  stands only where an expression does. `!?` is its word. Release code
  computes the two branches and then chooses between their values, and
  asks the compiler below it to keep the choice free of a jump. That is a
  request: nothing promises code without a branch or a time that does not
  depend on the condition (the author's choice of 13 December 2026).
- **[E-Compare]** `e₁ = e₂` reads both operands and is true when their values
  are equal: the same boolean, integer or text, or two values built by the
  same constructor of one struct or variant from fields that are equal, field
  by field. A name of borrow type that stands for what it refers to ([W8])
  gives that value. `e₁ ≠ e₂` is the negation. `<`, `≤`, `>` and `≥` order
  integers by their value. Floats compare as [E-Float] says. The types that
  compare are those of [C1].
- **[E-Box]** `box(e)` consumes `e`, and its value is the value of `e`, kept
  in storage of its own. Asking for that storage makes a value, so the step
  that evaluates `box(e)` may end the execution `exhausted` ([E-Exhaust]).
  A box is read, lent and decided as the `τ` inside it: a field, an element,
  `len` and a borrow of a place of type `box⟨τ⟩` are those of its value
  ([E-Field], [E-Index], [E-Borrow]), and a decision on it takes its value
  apart. Consumed, a box moves whole ([E-Var]); destroyed, it destroys its
  value ([T2]).
- **[E-Cell]** `cell(e)` consumes `e`, and its value, a cell, is the value
  of `e`: a cell keeps its contents where it is itself, so the step asks
  for no storage. `contents(e)` consumes `e`, a cell, and its value is the
  contents. Consumed, a cell moves whole and its contents with it
  ([E-Var]), by a write access to its place, which ends every borrow of
  the contents ([B6]); destroyed, it destroys its contents ([T2]). Nothing
  else reads a cell: its contents are borrowed by an opening ([E-Open]).
  If a fault leaves the cell alive, it retains the value of the last
  completed write, or its initial value if there was none. The fault
  puts no mark on the cell. A later opening follows [E-Open] as usual,
  including after recovery from a member's fault ([E-MemberFault]).
- **[E-Fn]** `fn⟨τ̄⟩(ē)` evaluates the arguments left to right and then the body
  of `fn` with its parameters bound. A place given for a borrow parameter is
  read where it is ([W5a]). It is stuck when the precondition of `fn` is false
  for them. If the host cannot supply storage for the call frame, the
  execution ends `exhausted` before the function body starts ([E-Exhaust]).
- **[E-Borrow]** An operand `&p` or `&~p` resolves `p` to a place and creates a
  borrow of it by [B3].
- **[E-Slice]** A slice `&p[e₁..e₂]` resolves `p`, whose indices are
  evaluated first, to the place `π` of a vector or string, then evaluates `e₁` and
  `e₂` to `n` and `n′`, and creates a shared borrow of the range `π[n..n′]`
  by [B3]. Where `p` is reached through a borrow of a range `π[m..m′]`, the
  range is `π[m + n..m + n′]`, with the same origin. It is stuck when
  `n > n′`, or when `n′` is greater than the length of the vector, or of the
  range that `p` borrows. For a string either endpoint inside a UTF-8
  scalar is also stuck (X7). Positions in a substring start at zero.
- **[E-Bytes]** A byte view `&bytes(p)` resolves `p`, whose indices are
  evaluated first, to the place `π` of a text, and creates by [B3] a shared
  borrow of `π` that reads it as bytes (section 6.1). Where `p` is reached
  through a borrow of a range `π[m..m′]` of a text, the view is of that
  range, with the same origin. It is never stuck. What is read through the
  view is the vector of the UTF-8 bytes of the text, as long as the text is
  ([E-Text]): the index `k` reads the byte at `π[k]`, or at `π[m + k]`,
  and a slice of the view ([E-Slice]) is a range of those bytes, whose
  bounds are held to the length alone, since a range of bytes may begin
  and end inside a scalar. Nothing is written through a view and no view
  is exclusive ([C1]), so the bytes of a text remain the encoding of its
  scalars.
- **[E-Open]** An opening `&~open(p)` resolves `p`, whose indices are
  evaluated first, to the place `π` of a cell, reached through the owner
  tag or, when the path passes through a borrow, through that borrow's
  tag, and opens the cell by [B6]. Its value is the exclusive borrow of
  `open(π)` with the tag that the opening made. A cell in a box is opened
  as the cell, and contents that are a box are lent as what the box holds
  ([E-Box]). An opening is stuck where a read of `π` through that tag is
  ([B1]), and nowhere else: what was borrowed from the contents before is
  ended, not asked for.
- **[E-Operands]** An operand **lends** when it is `&p` or `&~p`, a view
  constructor with a field that lends, or a lambda with a capture that
  lends, as the view it becomes does (section 4.3). Where a command or a view constructor
  takes several operands, those that do not lend are evaluated first, left to
  right, and those that lend afterwards, left to right. Expressions have no
  effects ([W5]), so only the bookkeeping can tell: every read of a statement
  comes before any place is lent by it, and `Δ push(&~v, len(v))` reads the
  length first.
- **[E-Build]** `S {ē}`, `V.c {ē}`, `[ē]`, `∅`, `W {ō}` and `clone(p)` build
  values. `clone` reads its place and requires a type whose components are all
  clonable; resources, captured outcomes, exclusive borrows and cells are
  not: a clone of a cell would read its contents with no opening.
- **[E-Temp]** A value that was read and not consumed, and that no slot holds
  (the result of a constructor, a function, `clone`, `cell` or `contents`),
  is destroyed when its
  reader is done. If it contains an obligation (section 6.8), stuck.

There are no partial moves: a component of kind `drop` or `must` leaves its
owner only when the owner moves as a whole or is taken apart, a struct by
[E-Unpack] and a variant by a decision on it.

### 6.5 Statements

Let the innermost scope be at statement `g ▷ c`. If the mode is `run`:

- **[E-Skip]** If `Φ* ⊭ g`, the statement is skipped: `pc` advances.
- **[E-End]** If `pc` is past the last statement, the configuration is stuck.
  A body never falls off its end.

Otherwise `c` runs:

- **[E-Bind]** `[~]x : τ := o`. Evaluate `o` to `v`. If `x` already has a slot in
  this scope, stuck. Otherwise `x` gets the slot `v` and an owner tag.
- **[E-Unpack]** `S {x̄} := e`. Evaluate `e` to `S {v̄}` and bind each name to its
  component, as in [E-Bind].
- **[E-Assign]** `p ← e`. Evaluate `e` to `v`, then write `v` at the place of
  `p`: a write access by [B1]. If the value being replaced contains an
  obligation (section 6.8), stuck. A moved slot may be assigned as a whole and
  becomes available. A name that has no slot in this run cannot be assigned:
  stuck. A component is written within the value of its root, so the root
  of `p.x` or `p[e]` is looked up as [E-Var] says, and the configuration is
  stuck where it has no slot or was moved. So is a name of borrow type
  through which the assignment writes ([W8]): `r ← e` reads `r` and
  assigns what it refers to.
- **[E-Oblige]** `⊢ φ`. If `φ` is false in the current state, stuck.
- **[E-Formula]** A formula is evaluated on current values, over the
  mathematical integers, and makes no access: it reads through borrows and
  changes no tag. It reads through a borrow only while the tag of that
  borrow is alive, as [B1] asks of an access: where the tag is dead the
  configuration is stuck. In a contract condition a parameter stands for the value it
  had at entry, which the instrumented semantics keeps; an `&~` parameter
  stands for the value at completion, and `old(y)` for the value at entry.
  The value at completion is what the borrow that was passed refers to then,
  whatever the body did with the parameter: the instrumented semantics keeps
  that borrow too, and the condition reads through it when the parameter
  itself has been passed on. Such a value, at entry or at completion, is
  read where a formula of the signature mentions the parameter, and only
  there: passing a borrow is no access (section 6.3), so a call that passes
  a dead borrow which nothing reads is not stuck. A
  term that indexes out of range has a value of the element type, and a term
  that divides by zero has an integer value. This document does not fix those
  values, but each depends only on the operands of its term: the same term on
  equal operands has the same value wherever it is evaluated. A formula has
  no order of evaluation: every name it mentions is read, on both sides of
  `∧` and `∨`. A select `‽` in a formula is the conditional `?` on the same
  operands, since its terms have values whichever is chosen. A function in a formula is its body on the argument terms
  ([fact logic](facts.md), [I8]), and its precondition is not asked there.
- **[E-Test]** `d : ? e`. Evaluate `e`; add `d.true` or `d.false` to the scope's
  history.
- **[E-Decide]** `d : Δ ω(ō) ▸ …`. Evaluate the operands ([E-Operands]) and run
  `ω` (sections 6.6 and 6.7). When it completes with `a` and payload `v̄`: if `a`
  is not among the listed alternatives, stuck. Otherwise add `d.a` to the
  history and bind the names of that alternative to `v̄`, as in [E-Bind].
- **[E-Capture]** `x := capture ω(ō)`. As [E-Decide], but no atom is added: `x`
  is bound to `out(a, v̄)`.
- **[E-Outcome]** The operation `outcome` takes a captured outcome by value and
  completes with its alternative and payload. The operation `V` takes a variant
  value and completes with its constructor and fields. Given a borrow of a
  variant, it completes with borrows of the fields, in the mode of that borrow:
  each is a reborrow of its field through the argument, as if a contract said
  `∈` the argument for every field.
- **[E-Impossible]** `⊥`. Stuck.

The remaining commands end scopes and are given in sections 6.7 to 6.9.

### 6.6 Calls and the host

**Defined controls.** `ω = f⟨τ̄⟩`, with argument values `v̄`.

- **[E-Call]** If `f` has a precondition and it is false for `v̄`, stuck.
  Otherwise push a new activation of `f` with its parameters bound to `v̄`. The
  caller waits at its decision. If the host cannot supply storage for the
  activation, the execution ends `exhausted` before the callee starts
  ([E-Exhaust]).
- **[E-Exit]** `■ a {ō}` in an activation of `f`. Evaluate `ō` to `v̄`. If the
  condition `φₐ` of the contract is false for the parameters and `v̄`, stuck. End
  every scope of the activation (section 6.8) and pop it. The waiting decision
  completes with `a` and `v̄`. If there is no caller, the configuration is final
  with result `done(a, v̄)`.

A control may invoke itself, directly or through other controls, by a
decision, a capture or `await`; a control may name one declared after it.
[E-Call] pushes a new activation whatever activations of `f`
are on the stack, each with scopes and slots of its own, and holds every
call to the precondition and every exit to the condition of the contract
at every depth: the contract is all that a caller knows of a recursion, as
of any call (section 7). Nothing proves that a recursion ends. An execution
that recurses without end is infinite, as one whose loop never leaves, and
section 8 claims nothing of termination. Functions are not recursive
([W5]).

**The host.** The world `W` holds the resource table, the event trace, and
whatever state the host keeps. On a normal completion the host relation
`host(W, f, v̄) ∋ (W′, a, v̄′, ū)` yields a new world, an alternative, a
payload and the values left behind the exclusive borrows (unchanged where
the host writes nothing). For an extern declared `faults` the relation also
admits `(W′, fault(message), ū)`.

- **[E-Extern]** A decision on an extern control takes one step of the host
  relation. On normal completion it appends the event `(f, v̄, a, v̄′)` to the
  trace when `f` has an effect. If the precondition of `f` is false for `v̄`, stuck. A borrow that the
  host returns in a field `∈ ō` is a reborrow, by [B3], of a place within one of
  the arguments `ō`: the host names the argument and the place within what it
  lends, and the step makes the borrow, with a tag under the tag of that
  argument. Where the place goes into the view behind an argument `&~V` and
  through one of the borrows that the view holds, the borrow is made through
  that borrow, with a tag under its tag. For `∈ y.*` the place is within what
  a shared borrow of the view behind `y` refers to. The mode is the one the
  field declares, and an exclusive borrow comes only from an argument that was
  lent exclusively, through no shared borrow. A value that the host
  leaves behind an argument lent exclusively is written there by the step, a
  write access through the tag of that argument ([B1], [B2]), before the borrows
  of the payload are made; the event holds the arguments as they were at the
  call. The condition of the alternative reads the argument at completion, after
  the write, and `old` of it before ([E-Formula]). Nothing is written behind an
  argument whose type has kind `must`: the host cannot complete an obligation in
  place.

  A host may instead complete a call to an extern declared `faults` with a
  fault message and its exclusive-borrow writes. The step applies the same
  write checks. The host completes the arguments it took by value
  ([E-Resource]). An effectful operation appends the event
  `(f, v̄, fault(message))`, with the argument values at issue. No alternative
  is selected and no payload is bound, including in a capture. The fault
  reaches the caller at the call site under [E-Unwind]. A fault completion
  for an extern without `faults` is a host violation. The consistency check
  for a pure extern includes the choice of returning or faulting, the fault
  message, and the values left behind exclusive borrows.
- **[E-Host]** If the host yields an alternative outside the contract, a payload
  of the wrong type, a value behind an argument that is of the wrong type, that
  changes what an argument of kind `must` refers to, or that stands behind an
  argument that was not lent exclusively, a borrow that is not such a reborrow
  (for `∈ y.*`, one that does not go through a shared borrow of the view),
  payload borrows that are not all alive together when it completes (an
  exclusive one overlaps no other), or a payload for which `φₐ` is false, the
  configuration ends in `host-violation`. So it does when the host answers an
  extern control that is pure ([fact logic](facts.md), [I10]) differently on
  equal arguments. This is a fault of the trusted host and not a stuck state:
  the claims of section 8 assume a host that respects its contracts.

  A value of an outcome type in a payload is to be one that its operation
  **gives**. `out(a, v̄)` of type `outcome⟨g⟩` is given by `g` when there are
  arguments of the parameter types of `g` that satisfy its precondition and
  of which, together with `v̄`, the condition of `a` in the contract of `g`
  is true (with some value at completion for an `&~` parameter), and when
  every value of an outcome type within `v̄` is given by its own operation.
  A capture makes no other value: [E-Call] and [E-Extern] test the
  precondition, and [E-Exit] and this clause the condition. The fact logic
  relies on it where it does not see the capture ([I12]). The step of the
  host does not test it, since the test would have to find the arguments:
  it is part of what section 8 asks of a host.
- **[E-Resource]** A resource value `res(r)` is created only by the host, which
  records `r` as open. An extern control that takes a resource by value
  completes it: the host records `r` as closed, unless it returns `res(r)` in
  its payload. Between those two events exactly one slot holds `res(r)`.

Built-in operations `op` behave as extern controls with fixed contracts and no
host state, except for the collection shapes they change by [B5], and the elements exchanged by `swap` or moved by `slide`. They are
`push`, `pop`, `take`, `swap`, `slide`, `split_off`, `append`, `get`, `insert`, `remove`,
`entry_at`, `pop_first`, `emit` and `as_text` ([E-AsText]), and
`checked_add`, `checked_sub`, `checked_mul` and `checked_div` for each integer
type, with the contracts of the corpus prelude
([`prelude.txt`](corpus/prelude.txt)), which writes those of checked
arithmetic at `i64`, and two operations on floats, whose contracts are
these, for each float type `fN` and integer type `τ`:

```text
total_order(a : fN, b : fN) ■ before {} │ equal {} │ after {}
τ(x : fN) ■ truncated {value : τ} │ outside {}
```

`total_order` orders floats totally: NaN after every number, `-0.0` before
`0.0`, and the numbers otherwise as `<` does; NaN is `equal` to NaN. It
gives the order that a sort needs, which the IEEE comparisons of [E-Float]
do not. The second is a conversion of a float to an integer type, decided
as an operation: `d : Δ τ(x) ▸ truncated {value} │ outside {}` selects
`truncated` where `x` is a number whose truncation toward zero is a value
of `τ`, with that integer as `value`, and `outside` for NaN, the infinities
and every other number. As an expression, `τ(x)` of a float is refused
([C1]): a float becomes an integer only where a program says what happens
when it does not fit (the author's choice of 7 December 2026). An operation of checked arithmetic takes two operands of
one integer type ([C1]) and computes their sum, difference, product or
quotient, the quotient truncated toward zero as `/` is ([E-Arith]); it selects
its first alternative, with that number as `value`, where the number is a
value of the type, and `overflow` where it is not. The conditions of its
contract say both. `checked_div` requires a
divisor that is not zero. `swap(values, left, right)` borrows the vector exclusively. If both indices
are less than its length, it exchanges the two elements and selects
`swapped`. Equal valid indices select the same outcome and keep the
element in place. If either index is outside the vector, it selects
`out_of_bounds` and leaves every element in place. Both outcomes preserve
the vector's length. An exchange transfers the owned elements with their
identities and obligations. It invokes no destructor or host operation
and requests no new buffer. The exclusive borrow follows [B3] on both
outcomes.

`slide(values, from, to)` borrows the vector exclusively. If both indices
are less than its length, it moves the element at `from` to the index `to`,
moves each element between the two by one index toward `from`, and selects
`moved`: with `from < to` the elements at `from + 1` through `to` each go
one index down, and with `to < from` those at `to` through `from - 1` each
go one index up. Every other element keeps its index, and the elements
between keep their order. Equal valid indices select `moved` and keep every
element in place. If either index is outside the vector, it selects
`out_of_bounds` and leaves every element in place. Both outcomes preserve
the vector's length. As an exchange does, the move transfers the owned
elements with their identities and obligations, invokes no destructor or
host operation and requests no new buffer, and the exclusive borrow follows
[B3] on both outcomes. It is the block move of an insertion: a sort finds
the index for an element by comparisons that read the vector, and then
moves the element there with one `slide`, where it took one `swap` for each
index passed.

The contracts of the collections give lengths; what the three bulk
operations do with the elements is this (the author's choice of 2 December
2026). `split_off(values, at)` with `at ≤ len(values)` leaves the first `at`
elements in `values` and gives the others, in their order, as a new vector
`tail`; with `at > len(values)` it changes nothing and selects
`out_of_bounds`. `append(values, other)` places the elements of `other`, in
their order, after those of `values`, and consumes `other`. `pop_first(map)`
removes the entry of the least key and gives its key and value, or selects
`empty` and changes nothing. An operand of one is an operand for a
parameter of the type its contract gives, as for any control: a collection
that the contract takes as `&~` is written `&~p` or is a name of that borrow
type, which passes the borrow itself ([W8]). `trim` is a prelude function. It returns an owned string
with leading and trailing Unicode White_Space characters removed. It
preserves the bytes between those boundaries and returns the empty string
when the entire input is whitespace.

**[E-Text]** Text positions count UTF-8 bytes from zero. A range
`a..b` covers the bytes beginning at `a` and ending just before `b`.
Its endpoints satisfy `0 ≤ a ≤ b ≤ len(text)`. Both endpoints lie on
Unicode scalar boundaries. Zero and the byte length are boundaries, so an
empty range at either end is valid. In a scalar walk each item gives the
scalar and the byte position of its first byte, measured from the beginning
of the text being walked. For `a🦊é`, the positions are 0, 1, 5 and 6.
The final boundary is 8. The combining accent is a separate scalar.

Each scalar value has type `u32`. It lies from zero through U+10FFFF
and outside U+D800 through U+DFFF. The core operation
`Δ $text_step(&s, i)` returns `found {value: u32, next: usize}` when
`i < len(s)` and `is_scalar_boundary(s, i)`. The bytes `i..next`
encode `value`, and `next` is a scalar boundary with
`i < next ≤ len(s)`. All other positions return `finished`.
The step holds a shared borrow while reading the source.

A whole shared string and a shared substring have type `&string`.
`is_scalar_boundary(s, i)` is a total Boolean predicate on text and a
`usize`. It holds at zero, at the end and at the first byte of every scalar.
It is false past the end. The text library control `text_slice(s, a, b)`
returns `slice {text: &string ∈ s}` exactly when `a ≤ b ≤ len(s)` and
both positions are scalar boundaries. Otherwise it returns `invalid_range`.
Neither outcome consumes or alters the source. For the example above,
`1..5` borrows the fox, `2..5` is invalid and `8..8` borrows empty text.

**[E-AsText]** Bytes are **well-formed UTF-8** when they are, one after
another, sequences of this table, each of which encodes one scalar (the
Unicode Standard, table 3-7). The bounds are inclusive.

| Scalars | First byte | Second | Third | Fourth |
| --- | --- | --- | --- | --- |
| U+0000 to U+007F | `00..7F` | | | |
| U+0080 to U+07FF | `C2..DF` | `80..BF` | | |
| U+0800 to U+0FFF | `E0` | `A0..BF` | `80..BF` | |
| U+1000 to U+CFFF | `E1..EC` | `80..BF` | `80..BF` | |
| U+D000 to U+D7FF | `ED` | `80..9F` | `80..BF` | |
| U+E000 to U+FFFF | `EE..EF` | `80..BF` | `80..BF` | |
| U+10000 to U+3FFFF | `F0` | `90..BF` | `80..BF` | `80..BF` |
| U+40000 to U+FFFFF | `F1..F3` | `80..BF` | `80..BF` | `80..BF` |
| U+100000 to U+10FFFF | `F4` | `80..8F` | `80..BF` | `80..BF` |

No scalar has two sequences, none of U+D800 through U+DFFF has one, and
none lies past U+10FFFF, so the well-formed bytes are exactly the bytes
that texts are stored as. The empty sequence of bytes is well-formed.

The built-in operation `as_text(bytes)` takes a shared borrow of a vector
of `u8` and reads the vector through it, a read access ([B1]); it changes
nothing and copies nothing. Where the bytes are well-formed it selects
`text` with `value`: a shared borrow that [B3] makes, through the borrow
`bytes`, of the place of `bytes`, and that reads the place as text (section
6.1). So `value` is the text that those bytes encode, with their number as
its length, for as long as the borrow lives: a byte written to the vector
ends it as a write ends any shared borrow ([B2]). Otherwise the operation
selects `invalid` with `at`, the greatest `k` for which the first `k` bytes
are well-formed. That is the position of the first byte that belongs to no
sequence of the table, so `at < len(bytes)`, and the bytes before it are
well-formed. Where `bytes` is a byte view ([E-Bytes]), its place is that
of a text, or of a range of one, and `value` reads it as text again: the
operation selects `text` for the view of a whole text, and for a range of
its bytes exactly when both ends of the range are scalar boundaries.

A C caller receiving shared text supplies storage for its byte pointer and
length. The byte range keeps the origin and lifetime declared on the Rails
result. An existing C parameter borrowing a whole string still accepts
its string descriptor.

A Rails interpolated string constructs one owned string. Its parts are
read once from left to right. A string contributes its UTF-8 bytes and
an integer contributes its mathematical value in decimal, with a minus
sign for negative values. Reading a string place retains its owner. The
result has the total byte length of its parts and is subject to
[E-Exhaust]. Core text spells this pure operation `$text_join(ē)`.
Other operand types are refused.

Storage is the host's, and running out of it is not an outcome.

- **[E-Exhaust]** A step that makes a value or a task may instead end the
  execution, at the host's choice, with the final result `exhausted`. A call to a function or control also
  ends the execution `exhausted` if the host cannot supply storage for
  its call frame. This applies at every call depth. The execution also
  ends this way where it would make a length or a count greater than `usize.max`
  ([fact logic](facts.md), [A3]): `push` onto a vector, or `insert` of a key
  that is not there into a map, that has `usize.max` elements, `append` of
  vectors whose lengths add up to more than `usize.max`, and `spawn`
  into a set that has `usize.max` members. No
  scope ends, nothing is released, no contingency runs and no permission is
  asked: the execution stops as a process does when its system stops it, and
  leaves what it holds to the host. The instrumented profile lets a script give the
  largest length and count that a step may make.

Effects are checked against allowances. Each activation carries the effect set
its control declares.

- **[E-Effect]** A host step with effect `ε` is stuck when some activation on
  the stack does not allow `ε`.

### 6.7 Loops

- **[E-Loop]** `d : ↻ ℓ(x̄ := ō) ⊢ φ {B}`. Evaluate `ō` to `v̄`. If `φ` is false
  for `v̄`, stuck. Push a scope for `B` with `x̄` bound to `v̄` and an empty
  history. The enclosing scope waits at site `d`.
- **[E-Again]** `↑ ℓ(ō)`. Evaluate `ō` to `v̄` in the current scope. End every
  scope up to and including the scope of `ℓ` (section 6.8). If `φ` is false for
  `v̄`, stuck. Push a fresh scope for the body of `ℓ` with `x̄` bound to `v̄`.
- **[E-Leave]** `□ a {ō}`. Evaluate `ō` to `v̄`. End the innermost loop scope.
  In the scope that contains the loop statement, add `d.a` to the history and
  bind the payload names of `a` to `v̄`. That scope resumes after the loop.

`↑` replaces the scope; it does not nest. A loop runs in constant space.

### 6.8 Ending a scope

A value **contains an obligation** when it contains `res(r)` with `r` open, a
captured outcome, a task set with members, or a promise.

- **[E-Scope]** To end a scope, visit each of its slots. A moved slot is passed
  over. If the value contains an obligation, the configuration is stuck. Any
  other value is destroyed, and a future in it leaves its link ([E-Take]).
  Then the owner tags of the scope are killed by [B4].

Payload and argument values are evaluated before the scope ends, so they have
already moved out of their slots.

### 6.9 Faults

A fault abandons the normal continuation of the execution it occurs in. It is
not an outcome and cannot be converted into one.

- **[E-Fault]** `fault e` evaluates the message and sets the mode to
  `fault(message)`. It is stuck when the control of the current activation does
  not permit `faults`, unless a fault boundary of the same activation encloses
  the statement.
- **[E-Unwind]** In mode `fault`, the innermost scope is ended by this variant
  of [E-Scope], which follows [T3] through each value: an open resource whose
  type is declared `on fault release` is released by the host, which appends a
  release event; an open resource of any other type makes the configuration
  stuck; a promise is abandoned ([E-Abandon]), which is no event; a
  captured outcome and an aggregate are released part by part;
  everything else is destroyed. A release is an event of the trace, so the
  order is part of the meaning. The slots of a scope are visited in the
  reverse of the order in which the text of its body first binds their
  names, its parameters before its other names and the names of one
  statement as it writes them. That is not always the order in which the
  run bound them: a name may have a binder on each of two histories, and the
  alternatives of one decision may name their payloads in different orders.
  The parts of a value are visited in their order: the fields of a struct,
  of a constructor and of a payload from the first, the elements of a vector
  from the first, and the entries of a map by key, each key before its
  value. When an activation has no scopes
  left it is popped, and the unwinding continues in the caller, whose waiting
  decision completes with no alternative. An activation that does not permit
  `faults` is stuck when a fault reaches it, unless a boundary encloses the
  waiting decision.
- **[E-Root]** When the last activation is popped, the configuration is final
  with result `faulted(message)`.

The scopes of an activation end innermost first, so a fault reaches the
nearest boundary: a lexical boundary inside the body of a named boundary
takes it before the named one does.

Fault boundaries and contingency are carried over from v1 without change of
meaning ([reference](../reference/contingency.md)). In core terms:

- **[E-Boundary]** `d : boundary {B₁} contingency [x̄] {B₂}` moves the listed
  owned values `x̄` into the boundary's care and runs `B₁` in a scope of its own.
  `B₁` may fall off its end, which completes site `d` with its single
  alternative; this is the one exception to [E-End]. Its names and atoms do not
  escape. It may also end with any terminator: `↑ ℓ` and `□` in it are those
  of the loops around the boundary. What the boundary has in its care ends
  with the scope of `B₁`: when `B₁` ends otherwise than by a fault, `x̄` are
  ended by [E-Scope] after the names of `B₁`, so a value among them that
  contains an obligation is stuck.
- **[E-Contingency]** When a fault unwinds to the boundary, the scope of `B₁` is
  ended by [E-Unwind] and `B₂` runs with `x̄` and the fault's message, in a
  scope of its own that takes the place of the scope of `B₁`. The mode is
  `run` again. `B₂` sees `x̄`, the message and its own names, and no name or
  atom of the bodies around the boundary. `B₂` cannot
  complete site `d`, exit, leave, or go again normally; reaching its end is
  stuck by [E-End]. Every history of `B₂` ends in one of four ways:
  - `recover ↑ ℓ` restarts the loop `ℓ`, which encloses the boundary, with
    the parameters it had when the boundary was entered. It is `↑ ℓ(x̄ℓ)` for
    the parameters `x̄ℓ` of `ℓ` themselves ([E-Again]): each is read as an
    operand is ([E-Var]), every scope up to and including that of `ℓ` ends by
    [E-Scope], and the invariant is evaluated for the new run. `B₁` does not
    mention `x̄ℓ` ([F5]) and `B₂` does not see them, so they are what they
    were when the boundary was entered.
  - `escalate` continues the original fault outward: the mode is `fault`
    with the original message, and [E-Unwind] goes on from the scope of `B₂`.
  - A new `fault e`, which carries the original as its cause, does the same
    with its own message ([E-Fault]).
  - `terminate n`, in the entry control only, ends the execution. Every
    scope of the activation ends by [E-Scope] and the configuration is final
    with result `terminated(n)`, which is not an outcome.

  For `escalate` and `fault` the boundary no longer encloses the statement,
  since its scope has ended: the control permits `faults` or another
  boundary of the activation is around this one, as [E-Fault] says.
- **[E-Supervise]** A **named boundary** is a declaration
  `boundary b(x̄ : τ̄) retains ȳ {B₁} contingency(m : string) {B₂}`, with `ȳ`
  among `x̄`, each of which may be marked `~`. Its parameters own what they
  hold: no borrow and no view crosses into it. One that is marked is bound as
  a bind `~x` binds its name, so `B₁` assigns it and lends it exclusively, and
  so does `B₂` where it is retained. `supervise b(ō)` evaluates and moves the operands and runs `B₁` as
  a boundary of its own, with `faults` permitted inside. Every history of
  `B₁` ends with `terminate`. When a fault unwinds to it, the scope of `B₁`
  is ended by [E-Unwind] except for the retained `ȳ`, and `B₂` runs with `ȳ`
  and the message, which is stuck if a retained name is not available then;
  [F6] requires it to be available at every statement of `B₁` that may
  fault. `ȳ` have the values that they had when the scope of `B₁` ended. For
  a marked one that is what the work, a control below it or an operation of
  the host that then faulted ([E-Extern]) wrote there. Every history of `B₂` ends with `terminate`, with
  `escalate` or with a new `fault`, which leave the boundary: the fault
  reaches the supervising control as a fault from a call does ([E-Unwind]).
  Nothing encloses a statement of `B₂`, so a call in it that faults is
  stuck. After `terminate` in either body the
  supervising control continues with its next statement. It learns nothing:
  `supervise` has no alternatives, no payload and no fact, and it may not
  fault unless `B₂` can end otherwise than by `terminate`. This is the one
  form in which a control goes on after a fault below it, and the control
  cannot tell that there was one.

  For `async boundary b`, supervision pushes the normal body onto the
  supervising task's activation stack in its current turn. At an await
  the task yields to its existing pool. No new root, set or cancellation
  flag is created. A fault from the protected work takes the same retained
  values into the synchronous contingency as above. If the task or the
  activation is stopped, [E-Stop] withdraws pending operations and releases
  live owners once, skipping the contingency. An ordinary host outcome
  named `cancelled` follows its selected path ([E-AwaitHost]).

### 6.10 Stuck states

A configuration is **stuck** when its mode is `run` or `fault`, it is not final,
and no rule applies. Each way of being stuck is a violation that the checker
excludes.

| | Stuck when | Clause | Excluded by |
| --- | --- | --- | --- |
| **X1** | A body reaches its end with the history undisposed | [E-End] | Coverage [K7] |
| **X2** | A name is read, moved or borrowed where it is unbound or moved, or assigned where it is unbound; a component that is not `copy` is consumed; a retained name is not available when the contingency of a named boundary begins | [E-Var], [E-Assign], [E-Field], [E-Index], [E-Supervise] | Availability [O2], [O3], [O4], retained names [F6] |
| **X3** | A name is bound twice in one run | [E-Bind] | [O1] |
| **X4** | An access goes through a dead tag, or writes through a shared one; a formula reads through a dead tag | [B1], [E-Formula] | Loans [L3], mutable places [C1] |
| **X5** | A value that contains an obligation is destroyed or overwritten | [E-Scope], [E-Assign], [E-Temp] | Obligations [O4], [O5], temporaries [O3a], task sets [TK2] |
| **X6** | `⊥` runs | [E-Impossible] | [P6] |
| **X7** | A stated or implied condition is false: `⊢`, an invariant, a precondition, an outcome condition, an arithmetic range, a divisor, an index, the bounds of a slice | [E-Oblige], [E-Arith], [E-Index], [E-Slice], [E-Call], [E-Exit], [E-Loop], [E-Again] | Proof obligations [P1] to [P5] |
| **X8** | A fault occurs or arrives where it is not permitted, or a fault or a stop meets an obligation that is not fault-releasable | [E-Fault], [E-Unwind], [E-Stop] | Fault permission [F1], [F2], tasks [TK4], [TK5] |
| **X9** | An effect occurs outside an allowance | [E-Effect] | Effects [F3] |
| **X10** | A value has the wrong shape, or a decision meets an unlisted alternative | [E-Decide] and typing | Typing [C1], acknowledgement [C2] |
| **X11** | A policy forbids what begins, what completes, or an exit, or a behavior does not list it | [E-Begin], [E-Step], [E-Settle] | Policies [PL6], behaviors [PL8] |

Running forever is not stuck. `host-violation` is not stuck, and neither is
`exhausted` ([E-Exhaust]) nor `deadlocked` ([E-Rest]).

### 6.11 Observations

The observation of an execution is its event trace together with how it ends:
`done(a, v̄)`, `faulted(message)`, `terminated(n)`, `exhausted`, `deadlocked`,
or divergence.
Where it ends `done` or `faulted`, the observation holds also what stands in
each place that the execution was given for a borrow among its arguments
(section 8): a caller of the control would go on with those values. Scope
identities, tags, slot states, histories and the states of policies are not observable. Given the
host's choices, which include the order of turns ([E-Turn]), execution is
deterministic.

### 6.12 Tasks

An `async control` may suspend. Its executions are **tasks**, and tasks take
turns: one task runs at a time, and the turn passes only at an `await`.

A **task** has a stack of activations, a state (`ready`, `waiting`,
`done(a, v̄)`), the task set it is a member of (none for a root), and a
cancellation flag. A value of type `tasks⟨f⟩` is the identity of a **task
set**. The **owner** of a set is the activation whose scope holds it, in the
**owner task**. A **run** is a pool of tasks with one root. Runs nest as calls
do: the activation that started a run waits at its `run` decision.

A **link** is what a promise and its future share (section 6.1). It is in
one of four states: `open`, nothing was given and both ends exist;
`full(v)`, the value `v` was given and not taken, and the future exists;
`spent`, the promise was abandoned or what it gave was taken, and the
future exists; and `gone`, the future was destroyed and the promise
exists. When the second of its ends goes, the link is no more. The
configuration holds the state of every link, which belongs to no run: an
end may pass from the tasks of one run to those of another, as any value
does.

- **[E-Run]** `d : Δ run f(ō) ▸ …`. Evaluate `ō`, check the precondition of `f`
  ([E-Call]) and start a run whose root task has one activation of `f`. The
  tasks of the run take turns until the root is `done(a, v̄)`, and the decision
  completes with `a` and `v̄`. If the root's last activation is popped in mode
  `fault`, the decision completes with no alternative and the fault continues
  in the caller ([E-Unwind]). When `f` is an `extern async control`, the root
  task has no activation. It waits for the operation of `f` on `v̄`, as a task
  that awaits `f` does ([E-AwaitHost]), with the precondition and the
  allowance checked first: if the root is cancelled and `f` is cancellable,
  the root is `done(cancelled)` at once, the host is not asked, and the
  arguments given by value are released as [E-Unwind] releases them;
  otherwise the host starts the operation. A normal completion leaves the
  root `done(a, v̄′)`. A host fault ends that run and reaches its caller at
  the `run` decision in the same turn. When the root becomes cancelled while
  it waits and `f` is cancellable, the host withdraws the operation, its arguments given by
  value are released in the same way, and the root is `done(cancelled)`.
- **[E-Turn]** When no task of the innermost run has the turn, the host gives
  it to a task of that run that is `ready`. That task runs until it awaits,
  is done, or faults; nothing interrupts it in between. If no task of the run
  is `ready`, the host completes an operation that one of them waits for
  ([E-AwaitHost], [E-First]). A run all of whose tasks wait for the host
  is not stuck.
  The tasks of the runs around the innermost one stand still until it ends.
- **[E-Rest]** The innermost run is **at rest** when none of its tasks is
  `ready` and none waits for an operation of the host: each waits for a
  link ([E-Take]) or for a member of its set ([E-Next]), or for links and
  members at an `await first` with no operation of the host ([E-First]).
  No task can end
  that: the tasks of the runs around stand still ([E-Turn]), and a task of
  the run would have to have the turn to give, to abandon or to be done.
  The host can, in one way. It may set the flag of a root, as at any other
  moment ([E-Cancel]), and where that cancels the root of this run, every
  task of it that waits for a link is cancelled and `ready` ([E-Take]).
  Where the host does not, the run at rest ends the execution, with the
  final result `deadlocked` (the author's choice of 15 December 2026,
  section 11). As where an execution ends `exhausted` ([E-Exhaust]), no
  scope ends, nothing is released, no contingency runs and no permission
  is asked. A run whose root is cancelled is never at rest, and only a
  promise brings a run to rest: a task that waits at `await next`, or for a
  set at `await first`, has a member that is not done, and following such
  members ends at a task that
  is `ready`, waits for the host, or waits for a link.
- **[E-Await]** `d : Δ await f(ō) ▸ …`, with `f` a defined `async control`.
  Evaluate `ō` and call `f` by [E-Call], in the same task, so that its
  parameters are bound. The task then gives up its turn, before the first
  statement of `f`, and is `ready`. No value is between scopes while the task
  waits.
- **[E-AwaitHost]** `d : Δ await f(ō) ▸ …`, with `f` an `extern async control`.
  Evaluate `ō`, check the precondition of `f` ([E-Extern]) and its effect
  allowance ([E-Effect]). If the task is cancelled ([E-Cancel]) and `f` is
  cancellable, the decision completes with `cancelled`, the host is not asked,
  the arguments given by value are released as [E-Unwind] releases them, and
  the task gives up its turn and is `ready`. Otherwise the host starts the
  operation and the task is `waiting`. The host later completes it as in
  [E-Extern]. On a normal completion the payload names are bound in the
  task's scope and the task is `ready`. On a fault completion the task is
  `ready` with the fault pending at the await. When chosen it enters
  [E-Unwind] before executing another statement. If the task becomes cancelled
  while it waits and `f` is cancellable, the host withdraws the operation and the task is
  `ready` with `cancelled`. An operation that is withdrawn, here or by
  [E-Stop], has no completion and no event, and the arguments it was given by
  value are released as [E-Unwind] releases them.
- **[E-Spawn]** `spawn f(ō) into x`. Evaluate `ō` and check the precondition of
  `f`. A new task with one activation of `f` on those arguments becomes a
  member of the set in `x`, in state `ready`. It does not run yet: `spawn`
  does not pass the turn. A spawn that would give the set more than
  `usize.max` members ends the execution instead ([E-Exhaust]).
- **[E-Next]** `d : Δ await next(x) ▸ a₁ {x̄₁} │ … │ empty {}`. The task gives up
  its turn. It is `ready` when the set in `x` has no members, or has a member
  that is `done`. With no members the decision completes with `empty`, and the
  slot of `x` becomes `◌`. Otherwise it completes with the alternative and
  the payload of the member that was done first, and that member is removed.
- **[E-Cancel]** `cancel x` sets the flag of every member of the set in `x`. A
  task is **cancelled** when its flag is set or the owner task of its set is
  cancelled. Nothing else happens at the `cancel`. A cancelled task learns of
  it only as the alternative `cancelled` of an operation it awaits
  ([E-AwaitHost]), of a `take` ([E-Take]) or of an `await first`
  ([E-First]), and it ends by its own exits.
  The host may set the flag of
  a root, which is how a launch policy turns a signal into a request. The root
  of a run that a cancelled task starts, or is waiting for, is cancelled too,
  so a request reaches the operations that synchronous code awaits through
  `run`.
- **[E-Done]** `■ a {ō}` in the last activation of a task is [E-Exit], and the
  task is `done(a, v̄)`. A member that is done keeps its payload until
  [E-Next] delivers it.
- **[E-MemberFault]** When the last activation of a member is popped in mode
  `fault(message)`, the member is removed, and no task takes a turn before the
  fault is delivered. Let `A` be the owner of its set. The owner task waits at
  an `await`, in `A` or in an activation that `A` awaits. Every activation of
  that task above `A` is stopped ([E-Stop]). When `A` itself waits at an
  await of an `extern async control` whose operation the host has started,
  the host withdraws that operation ([E-AwaitHost]), and at an `await
  first` every operation of the form that it started ([E-First]): it has
  no completion and no event, and the arguments it was given by value are
  released as [E-Unwind] releases them. The await at which `A` waits
  completes with no alternative, and the owner task continues in mode
  `fault(message)`, as when a callee faults ([E-Unwind]).
- **[E-Stop]** Stopping an activation ends its scopes, innermost first, as
  [E-Unwind] ends them: a resource declared `on fault release` is released,
  any other open resource makes the configuration stuck, and an operation the
  host has started is withdrawn ([E-AwaitHost]). When stop ends the protected
  work of a boundary, release its live locals first, then release the captures
  from left to right in the written contingency list. Finish releasing each
  captured value as [E-Unwind] prescribes before starting the next. No contingency
  runs and no fault permission is asked: a stopped activation did not fault.
  Stopping a task stops its activations, last first. Whenever a scope that
  holds a task set ends by [E-Unwind] or [E-Stop], stop its remaining members
  in spawn order, oldest first. Finish stopping each member, including its
  descendants, before proceeding to the next. For a member already done,
  release its undelivered payload in field order. Ending scopes does not pass the turn, so no member runs
  between the fault or the stop and its own stopping, whichever scope is
  ended first.
- **[E-Promise]** `d : Δ promise⟨τ⟩() ▸ made {x, y}` makes a fresh link `k`
  in the state `open` and completes with `promise(k)` for `x` and
  `future(k)` for `y`. A link is storage of its own, so the host may end
  the execution at this step ([E-Exhaust]).
- **[E-Give]** `d : Δ give(o₁, o₂) ▸ given {} │ gone {x}`. The operands
  are evaluated to `promise(k)` and a value `v`, and both are consumed.
  Where `k` is `open` it becomes `full(v)` and the decision completes with
  `given`; a task that waits for `k` is `ready` from then on ([E-Take]).
  Where `k` is `gone` the link is no more and the decision completes with
  `gone` and `v`, which is the giver's again. The turn does not pass, and
  the step is no event.
- **[E-Abandon]** `d : Δ abandon(o) ▸ done {}` consumes `promise(k)`. Where
  `k` is `open` it becomes `spent`, and a task that waits for `k` is
  `ready` from then on; where `k` is `gone` the link is no more. A promise
  that a fault or a stop releases is abandoned in the same way
  ([E-Unwind], [E-Stop]). The step is no event either.
- **[E-Take]** `d : Δ await take(o) ▸ given {x} │ abandoned {} │ cancelled {}`.
  The operand is evaluated to an exclusive borrow of a place, and the
  task reads through it the future that the place holds ([B1]),
  `future(k)`. The task gives up its turn. It **waits for** `k` while `k`
  is `open` and the task is not cancelled ([E-Cancel]), and is `ready`
  otherwise. When it has the turn again it reads the future through the
  borrow once more ([B1]): a borrow that was ended while the task waited
  is stuck there. Where `k` is `full(v)`, `k` becomes `spent` and the
  decision completes with `given` and `v`. Where `k` is `spent`, it
  completes with `abandoned`. Where `k` is `open`, the task is cancelled
  and the decision completes with `cancelled`; the link stays `open`, so a
  later `give` leaves its value there and a later `take` finds it. So a
  value that was given before the task awaits is kept for it, and no
  wake-up is lost. A value that was given is taken by a cancelled task
  too, since its giver was told `given`: `cancelled` is selected only
  where there is nothing to take. And a second `take` on a future whose
  value was taken selects `abandoned`, since the promise is consumed and
  nothing more will come. A task that is stopped while it waits for a
  link is stopped as at any `await` ([E-Stop]), and the link is as it was.

  A future **leaves** its link where it is destroyed: at the end of its
  scope, where it is overwritten, or with the value it is part of
  ([E-Scope], [E-Assign], [E-Unwind], [E-Stop]). Where `k` is `open` it
  becomes `gone`. Where `k` is `full(v)`, `v` is destroyed with the
  future and the link is no more. Where `k` is `spent` the link is no
  more. This is the one destruction of a `drop` value that another part of
  the program can see ([T2]): a later `give` selects `gone`.
- **[E-First]** `d : Δ await first {d₁ : ω₁(ō₁) ▸ ā₁ … dₙ : ωₙ(ōₙ) ▸
  āₙ} ▸ cancelled {}`. Evaluate the operands of the operations in
  written order: for an `extern async control` check its precondition
  and its effect allowance ([E-Extern], [E-Effect]); for `take` read the
  future through its borrow ([E-Take]). An operand is **complete** where
  its `take` finds its link `full(v)` or `spent`, or the set of its `next`
  has no members or a member that is `done`. The task gives up its turn.
  Where an operand is complete or the task is cancelled ([E-Cancel]), the
  host is not asked, the arguments given by value to the host operations
  are released as [E-Unwind] releases them, and the task is `ready`.
  Otherwise the host starts the operation of each `extern async control`
  among the operands, in written order, and the task is `waiting`. It is
  `ready` from the first step at which an operand is complete, the host
  completes one of its operations, or the task is cancelled; at that step
  the host withdraws every other operation of the form that it started
  ([E-AwaitHost]), in written order and after the completion where it
  completed one: it has no completion and no event, and the arguments it
  was given by value are released as [E-Unwind] releases them. When
  the task has the turn again it reads the futures of its `take` operands
  through their borrows once more ([B1]): a borrow that was ended while
  the task waited is stuck there. Then exactly one site completes:
  1. where the host completed an operation, its site, as at
     [E-AwaitHost]: on a normal completion with its alternative and
     payload, and on a fault completion with no alternative, the fault
     pending at the await; but a normal completion with `cancelled`,
     which the site of the operation does not list ([W18]), selects the
     site `d` with `cancelled`, as a single await of the operation
     selects its `cancelled`;
  2. otherwise the first complete operand in written order, as its own
     await completes: `take` with `given` and `v`, its link becoming
     `spent`, or with `abandoned` ([E-Take]); `next` with `empty`, the
     slot of its set becoming `◌`, or with the alternative and the
     payload of the member that was done first, which is removed
     ([E-Next]);
  3. otherwise the site `d`, with `cancelled`: the task is cancelled.

  An operation that the host completed is selected first, since its
  writes are made; a value that was given is taken by a cancelled task,
  as at [E-Take]; and the order in which the operands are written decides
  between operands that are complete at the same turn. An operand that
  loses leaves what it waits for as it is: a later `take` finds the value
  given or the link spent, and a later `next` the member that is done.

A task is stopped only while it is `ready`, `waiting` at an `await` or `done`.
It is never stopped while one of its activations waits at a `run`: the run it
started is then the innermost one, and the task that could fault and unwind
its set stands still ([E-Turn]). The awaits of async controls are therefore
the only places where [TK4] has something to require.

For [E-Effect], the stack of a task continues below its first activation into
the activation that spawned or ran it.

### 6.13 Policies

The state of a policy is bookkeeping, as tags and moved marks are. This
semantics keeps it, and is stuck where a policy forbids what happens. The
erased one has nothing of it ([R2]).

- **[E-Watch] What a policy sees.** An activation of `f` holds a state of
  each policy that is required of `f`. It is the first state when the
  activation is pushed, and it ends with the activation. The policy **sees**
  each operation of a statement of this activation and of the activations
  above it on the stack, where the stack of a task continues below its first
  activation as it does for [E-Effect]. So it sees what `f` does itself, what
  the controls do that it calls, and what the members of their task sets do.
  It does not see what another task does beside it, nor the completion of its
  own activation, which is gone by then ([E-Step]).

  The host's record of an open resource holds a state of each policy that
  the type of the resource keeps. It is the first state when the host makes
  the resource or hands it to the entry, and it ends when the resource is
  closed or released ([E-Resource], [E-Unwind]). Such a policy sees each
  operation that is given this resource in the parameter that its line names,
  by value or through a borrow, whoever gives it. The last completion that it
  sees is that of the operation of the host that was given the resource by
  value and does not return it. This holds for `cancelled` too, where the
  resource was released because the host withdrew the operation or was not
  asked ([E-AwaitHost], [E-First]). A defined control in which the resource was
  closed or released completes after the policy has ended, and is not seen.

  An activation of `f` holds a state of the behavior of `f` too, where one is
  declared, for as long. A behavior sees what its own **thread** does: the
  statements of this activation and of the activations above it, where the
  stack of the root of a run continues below into the activation that runs it,
  and that of a member ends at its first activation. It sees the operations of the host,
  `emit`, `await next(x)`, `spawn` and `cancel`. It does not see the program's
  own controls, `take`, or any other operation. What a member does is the matter
  of the behavior of the control that was spawned.
- **[E-Begin]** An operation **begins** where a decision, a capture, an
  `await`, a `run` or a `spawn` names it, after its operands are evaluated
  and its precondition is checked. The operations of an `await first` begin
  together. An awaited operation begins although the task is cancelled and
  the host is not asked. If a policy that sees the operation is in a state
  with the line `v → ⊥` for it, the configuration is stuck. The entry is no
  operation, since the host starts it and no statement names it: no policy sees
  it begin or end.

  A behavior that sees an operation has a line for it in its state, and
  otherwise the configuration is stuck. An `await next(x)` on a set of the type
  `tasks⟨g⟩` begins as `next g` does in a line, alone or in an `await first`.
- **[E-Step]** An operation **completes** with an alternative:
  - an extern control and `emit` where the host completes it, which for an
    awaited one can be before its task has the turn ([E-AwaitHost]);
  - a defined control at its exit, after its activation is popped ([E-Exit],
    [E-Done]), unless it is the entry;
  - an operation that is awaited or run and that a cancelled task gets
    `cancelled` for, although the host was never asked or withdrew it;
  - each operation of the host in an `await first` with `cancelled`, in
    written order, where the form selects its own `cancelled` ([E-First]),
    whether the task was cancelled or the host gave one of them this answer.

  It completes with `fault` where the host completes it with a fault, and
  where a fault pops the last scope of a defined control ([E-Unwind],
  [E-MemberFault]). An operation of an `await first` that another one won
  over, and whatever a stop ends ([E-Stop]), completes with nothing.

  Every policy that sees the operation then takes a step. In a state with
  the line `v → ⊥` the configuration is stuck: the operation may have begun
  in another state, and what is under way ends in the state that has come
  since. A line with alternatives leads to the target of this one, and the
  configuration is stuck where the target is `⊥`. In a state without a line
  for the operation the policy stays where it is.

  A behavior that sees the operation takes the step of its line, and the
  configuration is stuck where the line does not list the way in which the
  operation completes. `next g` completes where the decision does ([E-Next],
  [E-First]), with the alternative that it selects, `empty` among them. The
  fault of a member is no completion of it. `spawn g → q` is taken where the
  member has joined its set, and `cancel g → q` where the flags of the set are
  set; in a state without such a line the configuration is stuck there.
- **[E-Settle]** `■ a {ō}` in an activation of `f` is stuck where a policy
  required of `f` is in a state with the line `■ → ⊥` or `■ a → ⊥`. This is
  asked after the condition of the alternative ([E-Exit]). An activation that
  ends otherwise asks nothing: by a fault, by a stop, with `terminate n`, or
  because the execution ends `exhausted` or `deadlocked`. A policy says what
  must not happen, and never that something will. The same exit is stuck where
  the behavior of `f` is in a state without the line `■ a`. An activation that
  ends otherwise is asked nothing by it either.

The steps of policies are not the events of the trace (section 6.11). They
have the completions of the program's own controls too, and every
`cancelled` that a program is given, which is no completion of the host's.

## 7. Checking

The checker works on one body at a time. Everything that depends on control flow
is a **history formula**: a Boolean formula over the atoms of the body. There is
no control-flow graph and no fixed point; a body is a straight line, and a loop
body is checked once.

### 7.1 Live histories and coverage

For a body `s₁ … sₙ` with `sᵢ = gᵢ ▷ cᵢ`, the checker computes which histories
are still running before each statement (`Lᵢ`) and which of them run it (`Rᵢ`):

```text
[K1]  L₁    = ⊤
[K2]  Rᵢ    = Lᵢ ∧ gᵢ
[K3]  Lᵢ₊₁  = Lᵢ                           cᵢ binds, captures, assigns, obliges, tests,
                                            spawns, cancels or supervises
            = Lᵢ ∧ (gᵢ → d.a₁ ∨ … ∨ d.aₙ)   cᵢ is a decision, loop or boundary at site d
            = Lᵢ ∧ ¬gᵢ                      cᵢ is a terminator
```

A decision can end a history without establishing an alternative: its operation
may fault, run forever, or, for a loop, exit the control from inside. So a
history is live after a decision it ran only if one of the alternatives holds. A
terminator is the case with no alternatives.

The **structure** `Ω` of a body says how atoms relate:

```text
[K4]  d.a → Rᵢ                  for each alternative a of the site d at statement i
      ¬(d.a ∧ d.b)              for alternatives a ≠ b of one site
[K5]  Rᵢ → d.true ∨ d.false     for a test d at statement i
```

An `await first` at statement `i` is one decision with the sites `d`,
`d₁`, …, `dₙ`: in [K3] its alternatives are those of all its sites
together, and [K4] gives each of them `→ Rᵢ` and excludes any two, of one
site or of two. So one alternative of the form holds on a history that
goes on after it ([E-First]).

- **[K6]** A loop body is checked for one generic iteration. Its own `L₁` is
  `R_d`, the condition on which the loop statement at site `d` runs. That is a
  formula over the atoms of the enclosing bodies, which do not change while
  the loop runs ([H4]). Every `Rᵢ`, every fact and every atom of the body
  therefore implies that the loop ran.
- **[K7] Coverage.** `Θ ⊨ ¬Lₙ₊₁`: no feasible history is live at the end of the
  body.
- **[K8]** After a loop statement at site `d`, the enclosing body keeps the
  atoms and logical names of the generic iteration as hidden atoms and names,
  and `Ω` gains `d.a ↔ R_j₁ ∨ … ∨ R_jₖ` for the `□ a` statements `j₁ … jₖ` of
  the loop body. The facts of the iteration that left are therefore known after
  the loop, on the alternative it left with. An outer name that the loop
  changed has, after the loop, the logical name it had where that iteration
  left. Selectors cannot mention hidden atoms.

### 7.2 Facts and entailment

`Θ` is the checker's state at a statement: `L`, the structure `Ω`, the ownership
formulas of section 7.4, the loans of section 7.5, and a set `Ψ` of
**conditional facts** `G ⇒ φ`, each a history formula and a logical formula.

Logical formulas are built from terms over **logical names**. Each binder
introduces one. Every pure expression denotes a term: an operator or function
outside the interpreted fragment denotes an uninterpreted symbol applied to the
terms of its operands, so two evaluations on equal operands are equal. A place
read through a shared borrow denotes the value it refers to. A call of a
function parameter is a symbol in the body of its control; where a caller
reads the callee's precondition or conditions, it is the body of the operand
given for the parameter (fact logic, [I8]). The interpreted
fragment (linear integer arithmetic, equality, constructor tests, collection
length), the denotation of every expression and the axioms are fixed in the
[fact logic](facts.md).

An **interpretation** is a truth assignment `h` to the atoms and a valuation `ν`
of the logical names. It is **admissible** for `Θ` when `h` satisfies `Ω` and,
for every `G ⇒ φ` in `Ψ`, `h ⊨ G` implies `ν ⊨ φ`.

- **[N1]** `Θ ⊨ F`, for a history formula `F`, when `h ⊨ F` in every admissible
  interpretation.
- **[N2]** `Θ; G ⊨ φ` when `ν ⊨ φ` in every admissible interpretation with
  `h ⊨ G`.
- **[N3]** The checker decides these exactly: it answers yes when the
  entailment holds and only then, by any procedure it likes. Every yes carries
  a certificate that an independent kernel validates. Every no rejects the
  program and carries a counterexample interpretation, with a remark where the
  interpretation depends on an operator the logic does not interpret. The
  answer does not depend on time or on the machine. A compiler may bound its
  work by a count of steps, and reports exceeding the bound as its own limit,
  never as an answer. The fact logic fixes the entailment ([J4] to [J6]), the
  certificates and the counterexamples.
- **[N4]** `Ψ` receives:

  | From | Fact |
  | --- | --- |
  | A bind `x := e` at statement `i` | `Rᵢ ⇒ x = e` |
  | An assignment `x ← e` at statement `i` | `Rᵢ ⇒ x′ = e`, for the fresh name `x′` of [N5] |
  | A write to a place `x.π`, or an exclusive loan of it, at statement `i` | `Rᵢ ⇒ x′ =` the old `x` with that place replaced: a functional update, so every other part keeps its facts (fact logic, [I9]) |
  | A test `d : ? e` | `d.true ⇒ e` and `d.false ⇒ ¬e` |
  | A decision at site `d` on an operation with `a … ⇐ φₐ` | `d.a ⇒ φₐ`, over the arguments and the payload names |
  | A decision on a captured outcome | As for the captured operation, over the logical names its arguments had at the capture |
  | A decision at site `d` on a variant `x` | `d.c ⇒ x = V.c {ȳ}`, for the payload names `ȳ` of constructor `c` |
  | A decision at site `d` on a pure operation | `d.a ⇒` the alternative and the payload are functions of the arguments (fact logic, [I10]); a decision on a control parameter is one ([W14]) |
  | An obligation proved at statement `i` | `Rᵢ ⇒ φ` |
  | The precondition of the control being checked | `⊤ ⇒ φ` |
  | The invariant of the loop whose body is being checked | `R_d ⇒ φ`, for the loop statement at site `d` |
  | The type of a logical name | Its range, and `0 ≤ len(x) ≤ usize.max`. The largest `usize` is a constant that the fact logic bounds and does not fix ([A2]). |

- **[N5]** A value that changes gets a new logical name, on the histories
  concerned. A borrow and the place it borrows denote the same value, so a
  change through either renames both. An assignment to a name or through a
  borrow, and an operation that receives `&~p` or an exclusive borrow, give a
  fresh name to the root of every place written or lent, and to the root of
  every place on which the borrow used holds a loan. `spawn … into x` and
  `await next(x)` give a fresh name to the set `x` ([TK6]), and `spawn` is an
  operation in this sense for the borrows among its operands. Entry to a loop gives
  fresh names to the loop's parameters and to every outer name that its body,
  nested loops included, can change in these ways; the parts of a name that
  the body cannot change keep their facts (fact logic, [I9]). Facts stated earlier keep referring to the earlier
  name. When a name has several binders, its logical name on a history is that
  of the binder that ran.

Every check below is an entailment, so a history that cannot happen never
causes an error, and every reported error comes with a feasible history.

### 7.3 Typing

- **[C1]** No function, control or callable parameter is named `old`, `box` or
  `tasks`. Expressions, operands, payloads and assignments are typed in the
  ordinary way. An integer literal has the integer type that its place
  expects, and `u32` where nothing expects one. It must be a value of that
  type, and for `usize` a value on every target (fact logic, [A2]). The
  negation of a literal is a literal. A float literal has the float type
  that its place expects, and `f64` where nothing expects one, and must be
  finite in that type; an integer literal is not a float. A limit `τ.min`
  or `τ.max` has the type `τ` ([E-Limit]). A conditional `? e₁ → e₂ │ e₃`
  has a `bool` condition and two branches of one type, its own
  ([E-Cond]). It lends nothing, so its type holds no borrow and is no
  view. Where its type is not `copy`, neither branch is a place or a borrow,
  and neither moves a name, through the fields of a constructor or
  otherwise: a branch is a value built for the conditional, such as a
  literal, a constructor of such values, `clone(p)` or a call, since no site
  records which branch the condition chose and so which name would have
  moved. A select `‽ e₁ → e₂ │ e₃` is typed as the conditional is, and its
  type is `copy` ([E-Select]). A conversion `τ(e)` has the
  type `τ`. For an integer type `τ` its one operand is an integer of any
  integer type, and a literal there is a literal of `τ` ([E-Convert]); a
  float is its operand only where the conversion is the operation of a
  decision (section 6.6). For a float type `τ` the operand is an integer
  or a float of any type, and a float literal there is a literal of `τ`
  ([E-Float]). Both operands of an arithmetic
  operator or of a comparison have one type; `%` and the total operators
  take integers; a formula is typed in the same
  way, except that a literal in it may be any integer ([E-Formula]). `=` and
  `≠` compare values of a type whose components all compare: `bool`, the
  integer and float types, `string`, a struct that is not a view and a variant whose
  fields all have such types, a box of one of them, which compares as what
  it holds, and a borrow of one of them, which compares
  as what it refers to; vectors, maps, resources, outcome types, task sets,
  cells and views do not compare. The floats compare as [E-Float] says, and a
  struct or a variant that holds a float, in a field at any depth, does not
  compare, since IEEE's `=` is not an equality of values; nor is a float
  in the key type of a map, in a field or in a payload of an outcome type
  at any depth of it: a map keeps its keys in their order. `box(e)` has
  the type `box⟨τ⟩` where `e` has the type `τ`. A place or an expression of type `box⟨τ⟩` stands for the
  `τ` inside it where it is the base of a field or an index, the place of
  `len`, the place of a borrow `&p` or `&~p`, which then has the type `&τ`
  or `&~τ`, or the operand of a decision `Δ V(o)` on the variant `V = τ`,
  which takes the box apart and consumes it when it is given by value. A
  decision through a borrow lends a payload field of type `box⟨τ⟩` as `&τ`
  or `&~τ`. Elsewhere a box is a value of its own type: it is consumed where
  `box⟨τ⟩` is expected and not where `τ` is, and a value of `τ` is not
  one of `box⟨τ⟩`. A slice `&p[e₁..e₂]` takes a place `p` of a vector type
  `[τ]`, or of a borrow of one, and bounds of the type `usize`, and has the
  type `&[τ]`: a slice stands wherever a shared borrow of a whole vector
  does ([E-Slice]). For a string place the same bounds have type
  `usize` and the result has type `&string`. An exclusive slice `&~p[e₁..e₂]` is refused, and a range
  is part of no other place. A byte view `&bytes(p)` takes a place `p` of
  the type `string`, or of a borrow of one, and has the type `&[u8]`
  ([E-Bytes]). An exclusive view `&~bytes(p)` is refused, and the bytes of
  a text are part of no other place: `bytes(p)` is not indexed, measured,
  cloned or given to a function where it stands, as a name bound to the
  view is. `cell(e)` has the type `cell⟨τ⟩` where `e` has the type `τ`,
  and where a cell type is expected `e` is typed as its contents
  ([E-Cell]). `contents(e)` has the type `τ` where `e` has the type
  `cell⟨τ⟩`, and stands in the body of a control only ([W5a]). A cell is
  a value of its own type: it is consumed where `cell⟨τ⟩` is expected and
  not where `τ` is, and a value of `τ` is no cell. An opening `&~open(p)`
  takes a place `p` of the type `cell⟨τ⟩`, of a borrow of one in either
  mode, or of a box of one, and has the type `&~τ`, or `&~σ` where `τ` is
  `box⟨σ⟩` ([E-Open], [W13]). The contents of a cell are a mutable place
  whatever the place of the cell is: `p` need not be one. A shared opening
  `&open(p)` is refused, and the contents of a cell are part of no other
  place: `open(p)` has no field and no element, is not measured, cloned,
  compared or given to a function where it stands, as a name bound to the
  opening is; and it is no place of an opening, so a cell in the contents
  of a cell is opened through a name that holds the opening of the outer
  one. No formula mentions `cell(e)`, `contents(e)` or an opening.
  `promise⟨τ⟩` is decided with no operand and has the contract of section
  3 at `τ`, which is a type that [W17] admits. `give` takes a promise and a
  value of its type, both consumed, and `abandon` takes a promise. `take`
  is awaited ([W10]) and takes an exclusive borrow of a future: `&~p` for
  a mutable place `p` of the type `future⟨τ⟩`, or a name of the type
  `&~future⟨τ⟩`. A promise and a future have no field and no element, and
  are not measured, compared or cloned; no formula mentions one. The
  other comparisons take integers, or floats of one
  type. The two operands of
`checked_add`, `checked_sub`, `checked_mul` and `checked_div` have one
integer type, as those of an arithmetic operator, and the contract is the
prelude's at that type (section 6.6). The two operands of `total_order`
are floats of one type. An operand is given by value, as `&p` or as `&~p`, as the type
  expected there says ([W8]). Where a borrow type is expected (a parameter
  of an operation, a payload field, a loop parameter, a field of a view, a
  bind with a written borrow type), the operand is `&p` or `&~p` in the
  mode of that type, or a name or a field of a view that has that very
  type and stands for the borrow itself. A name of exclusive borrow type
  that stands there is moved, and may carry the move mark `▾`; a name of
  shared borrow type is read, and a mark on it is refused ([O3]). An
  expression of the type that the
  borrow refers to is no operand there, and neither is a name of exclusive
  borrow type where a shared borrow is expected: `&r` lends what is behind
  it again. The surface binds an expression that is not a place to a hidden
  name first ([surface](surface.md), [U11]). The argument of a function for
  a borrow parameter is a place and is written without `&` ([W5a]). An assignment, an exclusive borrow `&~p` and an
  operation that changes a collection's shape each need a **mutable place**:
  one whose root was bound with `~`, or that passes through an exclusive
  borrow. A call `x(ē)` of a parameter of type `(τ̄) → τ` has the type `τ`,
  and its arguments are those of a function with the parameter types `τ̄`
  ([W5a]); a decision on a parameter of type `(τ̄) ■ K` lists the
  alternatives of `K` ([C2]) and takes operands of the types `τ̄`. The
  operand for a callable parameter is typed by [W14], and a lambda's body,
  with each parameter of the type that the callable type gives it and each
  captured name of its own type, has the result type.
- **[C2] Acknowledgement.** A decision lists exactly the alternatives of its
  operation's contract, each once, with one name for each payload field. An
  alternative that is missing, unknown or repeated is an error. The surface
  rules for outcome groups and `forward` expand to this.
- **[C3]** `■ a {ō}` names an alternative of the control's contract. A loop
  statement lists exactly the alternatives that the `□` statements of its body
  use, each once, and all `□ a` of one loop agree on the payload types of `a`.
- **[C4]** `x := capture ω(ō)` gives `x` the type `outcome⟨K⟩` for the contract
  `K` of `ω`. The type is written so for a declared outcome too. `K` alone in
  the place of a type is a struct or a variant. An outcome and a control may have
  one name only where they have the same alternatives in the same order with
  payloads of the same types, so that `outcome⟨K⟩` has one meaning. The result of a
  built-in operation has a type for each instance, and that of a callable
  parameter one of its own. No other outcome is taken for having the same
  alternatives.

### 7.4 Ownership

For each name `x` the checker keeps two history formulas: `D(x)`, on which `x`
has been bound, and `M(x)`, on which it has been moved. `x` is **available** on
`D(x) ∧ ¬M(x)`.

- **[O0] Order.** The rules apply to the operands of a statement one at a
  time, in the order of evaluation ([E-Operands]): those that do not lend,
  left to right, then those that lend, and then its command. So the second `x`
  in `Δ f(x, x)` is a use after a move. A terminator's own checks, and the availability `A₀`
  of [O6], are taken after the statement's expressions.

- **[O1] Bind.** Binding `x` at statement `i`, by a bind or as a payload name of
  alternative `a`, requires `Θ ⊨ ¬(Rᵢ ∧ D(x))`. Afterwards `D(x)` includes
  `Rᵢ`, or `d.a` for a payload name.
- **[O2] Use.** Reading, moving or borrowing `x` at statement `i` requires
  `Θ ⊨ Rᵢ → D(x) ∧ ¬M(x)`. A formula reads the names it mentions and moves
  none. A parameter in a contract condition is not a use: it denotes the value
  at entry ([P4]).
- **[O3] Move.** A consumed expression ([E-Var]) that is a name whose type is
  not `copy` moves it: `M(x)` afterwards includes `Rᵢ`. Only a whole name owned
  by the current body or an enclosing one moves. A consumed expression that is
  a component, an element or a place behind a borrow must have a type of kind
  `copy`: there are no partial moves, and nothing moves out through a borrow.
  `clone`, a borrow, or taking the owner apart are the alternatives. A read
  moves nothing, whatever the kind.
- **[O3a] Temporaries.** A value that is read and not consumed, and that no
  name holds ([E-Temp]), must not have kind `must`.
- **[O4] Assign.** `x ← e` requires `Θ ⊨ Rᵢ → D(x)` and afterwards removes `Rᵢ`
  from `M(x)`. If the type of `x` has kind `must`, it also requires
  `Θ ⊨ Rᵢ → M(x)`: nothing may be overwritten. An assignment to a component, or
  through a borrow, requires [O2] for the root or the borrow, and a written
  place whose type is not of kind `must`.
- **[O5] Obligations.** A terminator at statement `i` ends scopes: `■` and
  `fault` end all scopes of the control, `□` the innermost loop, `↑ ℓ` the loops
  up to and including `ℓ`. Of the terminators of a boundary, `terminate n`
  ends all scopes of the control as `■` does, `escalate` as `fault` does,
  `recover ↑ ℓ` the scopes up to and including `ℓ` as `↑ ℓ` does, and
  `terminate` all scopes of the body of the named boundary it is in. The
  scope of `B₁` or `B₂` of a lexical boundary is among the scopes that a
  terminator inside it ends, and with the scope of `B₁` what the boundary
  has in its care. For every name `x` of those scopes whose type has
  kind `must`, after the terminator's own expressions have been checked:
  `Θ ⊨ ¬(Rᵢ ∧ D(x) ∧ ¬M(x))`. For `fault`, names of fault-releasable type are
  exempt.
- **[O6] Outer names in loops.** Let `x` be a name of an enclosing body, and
  `A₀` its availability `D(x) ∧ ¬M(x)` at the loop statement.
  (a) At every `↑` of the loop, at statement `j`, `x` is available exactly when
  it was at entry: `Θ ⊨ Rⱼ → ((D(x) ∧ ¬M(x)) ↔ A₀)`. An iteration that goes
  round again leaves the ownership of outer names as it found it, which is what
  makes one generic iteration stand for all of them.
  (b) For each alternative `a` of the loop, the `□ a` statements agree on `x`:
  at all of them it is as it was at entry, or at all of them it is moved, or at
  all of them it is available. After the loop, the availability of `x` on `d.a`
  is that common answer.

The availability formula is also the destruction condition: when a scope ends,
exactly the names available on the current history are destroyed.

### 7.5 Loans

A **loan** `⟨p, m, G, H⟩` records that the place `p` is borrowed in mode `m` on
the histories `G`, and that the names in `H`, its **holders**, may carry a
borrow derived from it. A place is a name with a path, or the place **behind** a
borrow name `r`, written `*r`, with a path. `*r` is not part of `r`: the name
holds the borrow, and what is behind it belongs to someone else. A field of a
view that has borrow type counts as a borrow name here. In a place,
every index of one collection overlaps every other.

The **contents** of the cell at a place `p`, written `open(p)`, with a
path, are a place too, and no part of `p` ([B6]): a loan on `p` and a loan
on `open(p)` do not overlap, and `open(p)` is not behind the parameter that
`p` is behind. The contents of two cells, `open(p)` and `open(p′)`, are
taken for one place unless the two cannot be one cell: unless the types of
`p` and `p′` differ and neither mentions a type parameter; or `p` and `p′`
do not overlap, and both are places of names that own their values in this
body, or both are places behind one borrow name. Two borrow names may
refer to one cell, and so may a borrow name and a name that owns.

- **[L1] Creation.** `&p` or `&~p` at statement `i` creates a loan on `p` with
  `G = Rᵢ`. A borrow bound to a name is held by that name. A borrow passed as an
  argument is held by the operation, and by the payload names that the contract
  derives from that parameter with `∈`. A payload name derived with `∈ y.*`
  holds the loans that the borrow passed for `y` holds, and not the loan on
  the view, nor a loan that the view's name holds as a parameter: the loans
  of the borrows of the view. A lambda given as an operand lends
  each name it captures shared, as `&z` does, and the operation holds the
  loan ([E-Operands], section 4.3); a captured name of shared borrow type
  is copied, and the operation becomes a holder of every loan that name
  holds. A decision on a variant through a
  borrow derives every payload name from that borrow ([E-Outcome]). A borrow
  written as an operand of `■`, `□` or `↑` is held by the payload field or the
  loop parameter it is given to, which the terminator uses ([L2]). Whenever a
  borrow flows into a name, by a bind, a copy, a loop parameter or a derived
  payload, that name becomes a holder of every loan its source holds. A borrow made through a borrow `r` is a loan
  on `*r`, and its holder also becomes a holder of every loan that `r` holds.
  Behind a parameter `y : &~V`, each borrow field of the view is a place of
  its own, as in a view that a name owns ([L5]): a borrow made through it is
  a loan behind that field, and behind a shared field it holds, of the loans
  of `y`, only the origin of `y.*` ([L2]).
  A slice `&p[e₁..e₂]` is a shared loan on the place `p[e₁]`, which, as every
  index of one collection overlaps every other, covers each element of `p`.
  A byte view `&bytes(p)` is a shared loan on the place `p`.
  An opening `&~open(p)` is an exclusive loan on `open(p)`, and it reads
  `p` ([L3]). Where `p` is reached through a borrow name `r`, its holder
  becomes a holder of every loan that `r` holds, as the holder of any
  borrow made through `r` does. Nothing is known of the contents where a
  cell is opened (fact logic, [I7]).
- **[L2] Liveness.** A statement evaluates its operands in the order of
  [E-Operands] and then runs its command, which uses every borrow among their
  values: an
  operation its arguments, a loop statement its initial arguments, `↑` its
  arguments, `□` and `■` their payloads, a bind its value, an assignment the
  borrows through which its target is reached. A holder is **used
  after** an access when the command of the same statement uses it, or a later
  part of the statement or a later statement mentions it; a loop statement
  mentions what its body mentions. The condition is a history formula: the
  disjunction of `Rⱼ` over those statements. A loan is **live after an access**
  on `G`, conjoined with the disjunction of those conditions for its holders.
  The origin of a borrow parameter is a loan that is live throughout the
  control, and so is the origin `y.*` of a parameter `y : &~V`, a shared loan
  that `y` holds. A function applied in an operand, and `len`, use a borrow among
  their arguments where they are applied; their value carries no borrow, so
  the command does not use it. Their arguments are accesses like any other
  part of the statement, made while the borrows of the operands before them
  are live.
- **[L2a] Loops.** One generic iteration stands for all of them, so a loan that
  can survive an iteration is treated as present from the start of the next. If
  a loan made in a loop body has a holder that outlives the iteration (a name
  of an enclosing body, or a loop parameter that receives it through `↑`), then
  throughout the body that holder holds the loan on every history: its `G` is
  the condition on which the loop runs. A loop parameter likewise holds every
  loan of its initial argument. A holder that outlives the iteration is used
  after an access when any statement of the loop body mentions it, or a
  statement after the loop does. A restart of a loop `ℓ`, by `↑ ℓ` or
  `recover ↑ ℓ`, ends the scopes of the body of `ℓ` ([E-Again]): a holder
  bound there, or in a body within it, is not used after the restart, even
  where it outlives an iteration of a loop inside `ℓ`, since the next
  iteration of `ℓ` binds it anew. A parameter of `ℓ` outlives a restart of
  `ℓ`. A selected control exit ends the activation. Its payload operands
  use their loans as in [L2], and the transferred loans must satisfy [L4].
  No local holder is used by a later iteration after that exit.
- **[L3] Conflict.** These are **accesses**. Reading a place and borrowing it
  shared are reads. Assigning to it, moving it, borrowing it exclusively and
  changing a collection's shape are writes. Reading or writing a place `r.π`
  through a borrow name `r` is a read or a write of `*r.π`. Passing, moving or
  copying `r` itself is an access to all of `*r`: a write when `r` is
  exclusive, a read when it is shared. Ending a scope is a
  write to every name of that scope that owns its value.
  Three more accesses are writes to the contents of cells ([B6]).
  (a) Every `await`, of a control, of a host operation or of `next`, is a
  write to the contents of every cell: another task may open any of them
  while this one waits ([E-Turn]). So is every `supervise` of an
  `async boundary`, whose body waits in the task that supervises it
  ([E-Supervise]).
  (b) An operand of an operation, a `spawn`, a `run` or a capture that
  gives a way to a cell and does not lend it exclusively is a write to the
  contents of every cell of the type `cell⟨τ⟩`, for each `τ` such that the
  type behind the borrow holds `cell⟨τ⟩` ([W16]), in the contents of a
  cell too. Such an operand is a shared borrow `&p`, a slice, a name of
  shared borrow type, or a view with a field of shared borrow type. The
  operation may open every cell it is given a way to, and a shared borrow
  says nothing of who else holds one. Two cell types are taken for one
  here unless they differ and neither mentions a type parameter; a type
  parameter by itself holds no cell, since no capability opens one
  ([W16]). An instance of a generic definition is a control of the
  program as any other, and is held to this rule by its own types: a
  definition that is accepted with a borrow of a parameter type among
  such operands can be refused at an instance whose type holds a cell,
  though its code opens nothing through the parameter. An argument of a
  function is no such access, and neither is a
  capture of a lambda: neither opens a cell ([W5a]).
  (c) A write to a place is a write to the contents of every cell in it:
  to `open(p′)` for each place `p′` of a cell type within it.
  The writes of (a) and (b) are made by the command, when every operand of
  the statement has been evaluated, so a borrow among those operands is
  used after them ([L2]): no borrow from an opening is an operand of an
  `await`, and none is given together with a way to its cell. A named
  boundary is given no way to a cell: its parameters own what they hold
  ([E-Supervise]).
  An access **goes
  through** a loan when it is made through one of the loan's holders. For an
  access at statement `i` to place `p′`, and every loan `⟨p, m, G, H⟩` with `p`
  overlapping `p′` that the access does not go through, if the access is a
  write or `m` is exclusive: `Θ ⊨ ¬(Rᵢ ∧ L)`, where `L` is the condition on
  which the loan is live after the access.
- **[L4] Escape.** A borrow or view in a payload field of `■ a {ō}` holds loans
  only on places behind the parameters that the field names with `∈`, and
  loans that those parameters hold. For an origin `y.*` these are the places
  behind the shared borrows of the view behind `y`, and the origin of `y.*`:
  not the view, its fields that hold no borrow, nor what an exclusive borrow
  of it refers to. Loans on the control's own names cannot be
  live there, because the exit ends their scope ([L3]); the same holds for `□`
  and `↑` and the names of the loop scopes they end. The contents of a
  cell behind a parameter are not behind the parameter, so a payload field
  holds no loan on the contents of a cell: no borrow from an opening
  leaves the control that made it. The caller would hold it by a loan on
  the cell, which a second opening does not conflict with.
- **[L5] Views.** A view is a holder of every loan its borrow fields hold. A
  use of the view uses each borrow field in that field's own mode: copying,
  moving or passing the view is a read of what is behind each shared field and
  a write of what is behind each exclusive one ([L3]). Lending the view,
  `&~p`, uses it in the same way, and the borrow holds every loan that the
  view holds, as a borrow made through a borrow holds that borrow's ([L1]),
  so the command that uses the borrow uses them ([L2]). A mention of any of its
  fields is a mention of the view, and so a use of every loan it holds
  ([L2]). A use of a parameter `y : &~V` likewise uses each borrow of the view
  behind it in that borrow's own mode, as well as the view.

Two consequences are worth stating. Two payload fields may derive from one
exclusive parameter only if they borrow places that do not overlap, because
the exit uses both at once. And a borrow stored in an outer name inside a loop
cannot point at anything the iteration owns, because ending the iteration is a
write to it.

And three for cells. A borrow from an opening lives between two waits of
its task, since each `await` writes the contents of every cell, and so
does each supervision of an `async boundary`. Two
openings are live together only where they are of two cells of different
types, of two cells that the body owns, or of two cells behind one borrow.
And a control that is lent a cell opens it only where its caller holds no
opening of a cell of that type, since lending the cell wrote their
contents.

Because a body is a straight line, liveness is one backward pass over
statements whose `Rⱼ` the forward pass has already computed.

### 7.6 Proof obligations

Each of these is an entailment by [N2], on the histories that run the statement.

- **[P1]** `⊢ φ` at statement `i`: `Θ; Rᵢ ⊨ φ`.
- **[P2]** A loop with invariant `φ`: `φ` with the initial arguments, at the
  loop statement; `φ` with the new arguments, at every `↑`. Inside the body it
  is assumed by [N4].
- **[P3]** A decision or capture on an operation with a precondition: the
  precondition, with the arguments.
- **[P4]** `■ a {ō}`: the condition `φₐ` of the contract, with the payload `ō`
  and with each parameter as [W7] reads it: its value at entry, or for an `&~`
  parameter the value behind it at the exit, with `old` for the value at
  entry.
- **[P5]** A partial primitive: the result of integer arithmetic lies in its
  type; a divisor is not zero; an index is less than the length, wherever an
  indexed place is read, borrowed or assigned; the bounds of a slice
  `&p[e₁..e₂]` satisfy `e₁ ≤ e₂ ≤ len(p)`. For text each endpoint
  must also satisfy `is_scalar_boundary(p, i)`; a conversion fits its target
  type, unless every value of the source type is a value of the target type.
- **[P6]** `⊥` at statement `i`: `Θ ⊨ ¬Rᵢ`. No feasible history runs it.
- **[P7]** A proved obligation is a fact afterwards, by [N4]. The obligations of
  one statement are proved in the order of evaluation, each a fact for the next.
  The obligations of the right operand of `∧` are proved where the left
  operand is true, and those of the right operand of `∨` where it is false
  ([E-Bool]); those of the first branch of a conditional where its
  condition is true, and those of the second where it is false ([E-Cond]).
  The obligations of both branches of a select are proved wherever the
  select is evaluated, the first branch's before the second's
  ([E-Select]).
- **[P8]** A function body is checked as one expression under the function's
  precondition, with [P5] for its primitives and with [O3] and [O3a]; by
  [W5a] it owns nothing. A call of a function in an expression is checked by
  [P3]. A formula carries no obligations, so a call in a formula is not
  ([E-Formula]). A call of a function parameter has no precondition to prove
  ([W14]); its arguments carry their own obligations.
- **[P9]** A lambda's body is checked at the statement that gives it, as one
  expression by [P8], on the histories that run the statement and after the
  operands before it: each captured name is the term it is there, with every
  fact known of it, and each parameter of the lambda is a fresh name of its
  type that nothing else is known of. The captured names cannot change while
  the operation runs, since the operation holds them by shared loans
  ([L1], [L3]). A function given for a function parameter was checked as
  itself, and a control given for a control parameter as itself.

### 7.7 Faults and effects

- **[F1]** A statement **may fault** when it is `fault e` or `escalate`, or a
  decision or capture on an operation whose signature says `faults`, or a
  `supervise` of a named boundary from whose contingency a fault can escape
  ([F6]). It requires `faults` in the signature of the control being checked,
  or an enclosing boundary.
- **[F2]** At a statement `i` that may fault, for every name `x` in scope whose
  type is not fault-releasable, after the statement's own arguments have moved:
  `Θ ⊨ ¬(Rᵢ ∧ D(x) ∧ ¬M(x))`. A value lent to a callee is still owned by the
  caller, so this covers faults raised below.
- **[F3]** The effects of the operations in a body are within the `uses` of its
  control. A `pub` control declares them; a private control's are inferred as
  the union. Functions have none.
- **[F4]** The unproven form `assume ⊥ "reason"` is `fault "reason"`. It needs
  [F1] and [F2] and is listed in the trust report.
- **[F5] Lexical boundaries.** The rules of v1 for boundaries carry over
  ([reference](../reference/contingency.md)). These are the ones that the
  other clauses of this section rely on. For
  `d : boundary {B₁} contingency [x̄] {B₂}`, each name of `x̄` owns its value,
  is available at the statement, and is moved by it ([O3]). Where `B₁` can
  fall off its end, that end is checked as a terminator that ends the scope
  of `B₁` ([O5]). `B₂` calls only operations declared `contingent`, built-in
  operations and `emit`, and supervises nothing. Each of its histories ends
  with one of the terminators that [E-Contingency] lists; [O5] applies there
  to `x̄` as to any other name. `escalate` and a
  `fault` in `B₂` may fault in the sense of [F1], and their own boundary does
  not count as enclosing them; the same holds for a call in `B₂` that may
  fault.

  `B₂` runs after a fault at a statement of `B₁`, and neither `B₂` nor the
  unwinding of `B₁` changes a name of the bodies around the boundary. So
  where a terminator of `B₂` asks for the availability of such a name ([O2]
  for the parameters that `recover ↑ ℓ` reads, [O5], [O6]), it is the
  availability at that statement of `B₁`, after the statement's own
  arguments have moved, and the rule holds for every statement of `B₁` that
  may fault, on the histories of both statements. [F2] at a statement of
  `B₂` concerns `x̄`, the message and the names of `B₂`: for the names around
  the boundary it was required at the statement of `B₁`. A statement of `B₂`
  that may fault is, for a boundary around this one, a statement of that
  boundary's `B₁` that may fault, with the same availability of the names
  around it.

  The histories that run `B₂` are those of the statements of `B₁` that may
  fault: what holds at every one of them holds in `B₂`, and where no
  statement of `B₁` may fault no history runs `B₂`, so that `⊥` is a body
  for it ([P6]). The same holds of the `B₂` of a named boundary ([F6]),
  which no history runs when no statement of its `B₁` outside every lexical
  boundary may fault on a history that can happen.

  The requirements of form, which a reader of programs refuses:
  (a) In `B₂`, at any depth, there is no `■`, no boundary, no `supervise`
  and no `terminate` without a status; `↑` and `□` there are those of a
  loop of `B₂` itself. ([W3] counts `B₁` as part of the body around the
  boundary, and `B₂` as a body that nothing encloses.)
  (b) `B₂` mentions `x̄`, the message and its own names, and its selectors
  mention its own sites ([W2], [W4]).
  (c) `recover ↑ ℓ` occurs only in `B₂`, and `ℓ` is a loop that encloses the
  boundary. `B₁` does not mention a parameter of a loop that a `recover` of
  its `B₂` names; this is v1's rule that supervisor state stays outside
  protected work.
  (d) `escalate` occurs only in a contingency.
  (e) `terminate n` occurs only in `B₂` of a boundary in the body of a
  control, and that boundary is inside the `B₁` of no other. `n` is a
  literal from 0 to 255. A control that holds one is an **entry control**:
  no decision, capture, `spawn`, `await` or `run` names it.
- **[F6] Named boundaries.** For
  `boundary b(x̄ : τ̄) retains ȳ {B₁} contingency(m : string) {B₂}`, no `τ` is or
  contains a borrow or a view, and `ȳ` are distinct names among `x̄`. `B₁` is
  checked as the body of a control that permits `faults` and has no exit:
  each of its histories ends with `terminate`, a terminator to which [O5]
  applies. At every statement `i` of `B₁` that may fault, after the
  statement's own arguments have moved, every retained name is wholly
  available, `Θ ⊨ Rᵢ → (D(y) ∧ ¬M(y))`, and [F2] holds for every other name.
  A retained name may be consumed where no later statement of the history
  may fault, and a marked one may be assigned again before the next that may.
  No loan of a retained name outlives `B₁`: a name, an activation or a task
  set of `B₁` holds it, and each has ended when `B₂` begins. Nothing is known
  in `B₂` of the values of `ȳ`, whatever `B₁` knew of them. `B₂` is checked as a body in which `ȳ` and `m` are bound, as
  [F5] says of a contingency, and each of its histories ends with
  `terminate`, `escalate` or `fault`. `supervise b(ō)` is typed as a call
  with no alternative, and its operands move. It may fault exactly when a
  history of `B₂` ends with `escalate` or `fault`. The effects of both bodies
  count toward the control that supervises ([F3]). A boundary is invoked only
  by `supervise`, and not from a contingency. As requirements of form:
  `terminate` without a status occurs only in the two bodies of a named
  boundary, and not in the contingency of a lexical boundary inside them;
  neither body has `■` or `terminate n`; `B₂` has no boundary and no
  `recover`. A call in `B₂` that may fault is not permitted by [F1], since
  `B₂` has no signature and nothing encloses it.

### 7.8 Tasks

A task is checked as any activation of its control is. These rules are about
the set that owns it.

- **[TK1] Typing.** `spawn f(ō) into x`, `await next(x)`, `cancel x` and
  `count(x)` need `x : tasks⟨f⟩`. The operands of `spawn f`, `await f` and
  `run f` are typed as for a call of `f`, and the precondition of `f` is an
  obligation there ([P3]). `await next(x)` has the alternatives of the
  contract of `f`, with their payloads, and `empty`; [C2] applies to it.
  `count(x)` has the type `usize`.
- **[TK2] Ownership.** `tasks⟨f⟩` has kind `must`. The decision
  `d : Δ await next(x)` moves `x` on `d.empty`: afterwards `M(x)` includes
  `d.empty`. Nothing else consumes a set. By [O5], every history therefore
  drains every set before the scope that holds it ends. `spawn`, `await next`,
  `cancel` and `count` require `x` to be available ([O2]).
- **[TK3] Loans.** A borrow among the operands of `spawn f(ō) into x` is held by
  `x`. A payload name of `await next(x)` of borrow or view type becomes a
  holder of every loan that `x` holds. For [L3], `spawn … into x` and
  `await next(x)` are writes to `x`, and `cancel x` and `count(x)` are reads.
  A set uses the loans it holds for as long as it is available, whether or
  not a later statement names it: for [L2], the holder `x` is used after an
  access at statement `i` on every history on which `x` is available after
  that statement. A member may run at any `await` until the set is drained,
  and a history that faults or never ends has no later `await next(x)` to
  stand for that. The end of a scope that owns a lender is a write to it
  ([L3]), so a lender cannot go while the set holds the loan. There is one
  exception: the scopes that a `fault` ends do not conflict with the loans of
  the sets they hold, because the members of those sets are stopped without
  running again ([E-Stop]).
- **[TK4] Stops.** A task can be stopped wherever it waits at an `await`
  ([E-Stop]), so everything it holds there is fault-releasable. At every
  `await` of an `async control`, at statement `i`, the condition of [F2]
  holds: no name in scope whose type is not fault-releasable is available.
  This includes the live retained values at an await in an async boundary.
  At `supervise` of an async boundary the caller's remaining live values
  satisfy the same condition after the operands move. The boundary runs
  immediately and checks its own values at the points where it may suspend. A
  name in the care of a lexical boundary that encloses the `await` has a
  fault-releasable type. The operands that `await f(ō)` and `spawn f(ō)` pass
  by value have fault-releasable types: `f` holds them while it waits for
  its first turn, or the host does ([E-Await], [E-AwaitHost]). So do the
  operands that `run f(ō)` passes by value where `f` is a cancellable
  `extern async control`: the host releases them when the run is cancelled
  ([E-Run]). The root of a run is a member of no set and is never stopped,
  so the operands of a `run` of any other control are free of this rule:
  the checks at the awaits of the control that is run cover them. The payloads
  of a producer, and of an `extern async control` that a task awaits, have
  fault-releasable types: a payload can reach a task that is stopped before
  it runs again. For an awaited extern control that happens when the host
  completes the operation and, on the turn where the task is ready, cancels
  the root of the run, whose contingency or fault then stops the task. A run of an `extern async control` gives its payload to the
  control that started the run, which is not `async` and is never stopped.
- **[TK5] Faults from members.** An `await` at statement `i` may fault, in the
  sense of [F1], unless `Θ ⊨ ¬(Rᵢ ∧ D(x) ∧ ¬M(x))` for every name `x` in scope
  whose type is `tasks⟨f⟩` with a producer that permits `faults`. No task set
  is available at a lexical `boundary` statement: the same entailment holds
  there for every name of a task set type. A set bound inside the body of a
  boundary belongs to that body. A synchronous named boundary runs to its
  end in the current turn. At supervision of an async boundary, a fault
  from a member of the caller's set can arrive while the boundary is
  suspended. [E-MemberFault] stops the activations above the set owner
  and delivers that fault in the owner. The caller therefore checks [F1]
  and [F2] on histories with a live set whose producer permits faults.
  A fault from a member of a set owned inside the normal boundary body
  reaches that body, where [F6] applies.
- **[TK6] Facts.** `count` is a measure (fact logic, [A3]).

  | From | Fact |
  | --- | --- |
  | `x := tasks⟨f⟩()` at statement `i` | `Rᵢ ⇒ count(x) = 0` |
  | `spawn f(ō) into x` at statement `i` | `Rᵢ ⇒ count(x′) = count(x) + 1`, for the fresh name `x′` |
  | `d : Δ await next(x)`, an alternative `a` of `f` | `d.a ⇒ count(x′) = count(x) - 1`, and the condition `φₐ` of `f` with a fresh name for each parameter and a separate fresh name for `old(y)` of each `&~` parameter `y` |
  | `d : Δ await next(x)`, `empty` | `d.empty ⇒ count(x) = 0` |

  A spawn that would make the count greater than `usize.max` ends the
  execution ([E-Exhaust]), so the fact of a spawn holds wherever the history
  goes on, and [A3] bounds `count(x′)`.

  `await f(ō)` and `run f(ō)` give the facts of a call of `f` ([N4]). No
  operation that is awaited or run is pure, and neither is a control whose
  body contains `run`, directly or in a control it calls: which member is
  done first is the host's choice ([E-Turn]; fact logic, [I10]).
- **[TK7] Effects.** `spawn f`, `await f` and `run f` count the effects of `f`
  toward the control that contains them ([F3]).
- **[TK8] Promises.** `promise⟨τ⟩` has kind `must`: `give` and `abandon`
  consume it, and nothing else does, so by [O5] every history gives or
  abandons each promise it holds, or passes it on, before the scope that
  holds it ends. It is fault-releasable ([T3]), so a promise may be
  available where a `fault` ends its scope ([O5]), where a statement may
  fault ([F2]) and at an `await` ([TK4]). `future⟨τ⟩` has kind `drop`.
  `await take` is an `await` for every rule that names one: [W10], [L3]
  (a), [TK4] and [TK5]. Its operand is an exclusive borrow, so the await
  is a write to the future ([L3]) and holds a loan on it while the task
  waits; one task at most waits for a link. Its `cancelled` has no
  payload and no condition ([W12]). No fact is known of what `take`
  gives, nor of what `give` selects. `promise`, `give` and
  `abandon` have no effect ([F3]) and are no functions of their operands:
  no operation whose signature holds a promise or a future is pure (fact
  logic, [I10]).
- **[TK9] The first of several awaits.** `await first` is an `await` for
  every rule that names one: [W10], [L3] (a), [TK4] and [TK5]. Each
  operand is typed and checked as its own await would be: an `extern
  async control` as `await f(ō)` ([TK1], its precondition an obligation
  by [P3]), `take` as in [TK8], and `next(x)` as `await next(x)` ([TK1],
  [TK2], [TK3]), which moves `x` at its `empty`; its site has the
  alternatives that [W18] lists, with the facts of those of the
  operation: of a call at those of an extern control ([N4]), of [TK6] at
  those of `next`, and none at those of `take`. The site of the form has
  `cancelled`, with no payload and no fact. The operands of all the
  operations are the operands of the statement for [L2] and [L3]: they are
  evaluated in written order, and their borrows are live together while
  the task waits, so a future taken by two operands, or taken and read by
  another, conflicts. The operands that an operation is passed by value
  have fault-releasable types ([TK4]): the host releases them where the
  operation loses. [TK7] counts the effects of every `extern async
  control` among the operands. Which alternative of the form holds is
  no fact beyond those: that an operand complete where the form is
  entered wins over the host and over `cancelled` ([E-First]) is a fact
  of a run, and a program that leans on it (that leaves the set of an
  empty `next` to the end of its scope on the alternatives of the other
  sites, say) is refused. The form is never in a contingency ([W10]),
  so [F5] asks nothing of an operand.

Three consequences. A child may borrow from its parent, because the scope
that owns the lender cannot end while the set holds the loan. A place lent
exclusively to a child cannot be read by the parent until the set is drained,
so nothing the parent knows about its own names changes at an `await`. The
contents of a cell are the one exception, and a chosen one (section 11):
every task that holds a borrow of the cell may change them while another
waits, so no borrow of them is live across an `await` ([L3]) and nothing
is known of them where they are opened next. And a
fault that leaves a member reaches the boundary around its set, never an
alternative of `await next`.

### 7.9 Policies

Policies are checked on the closed program, in which each instance of a
generic control, and of a control with callable parameters, is a control of
its own (sections 4.2 and 4.3). An instance has the sites of the one body that
sections 7.1 to 7.8 check, and the facts of that check hold in it. What
follows is for one policy `p` with the set of states `Q`, required of one
control `f`. `δ(q, v, a)` is where `v` leads from the state `q` when it
completes with `a`: the target of its line, `⊥` where the line is `v → ⊥`, and
`q` where `q` has no line for `v`. `A` is the set of alternatives, `fault` among
them.

- **[PL1] Histories by state.** For each statement `i` and each state `q` the
  checker has a history formula `Lᵢ(q)`: the histories that are live before
  the statement and on which the policy may be in `q`. `Rᵢ(q) = Lᵢ(q) ∧ gᵢ`. A
  statement in which no operation completes leaves the state as it is, and
  nothing is live after a terminator on the histories that ran it. After a
  decision at site `d` on an operation `ω`:

  ```text
  Lᵢ₊₁(q′) = (Lᵢ(q′) ∧ ¬gᵢ) ∨ ⋁ { Rᵢ(q) ∧ d.a │ (q, a, q′) ∈ T(ω) }
  ```

  A capture is such a decision with a hidden atom for each alternative. What
  the condition of an alternative says of the operands alone holds under its
  hidden atom from the capture on ([I12]). A
  decision on the captured outcome implies the atom of its alternative where
  the capture is seen. The formulas of two states can both hold on one
  history, since a call can end in either state with one alternative.
- **[PL2] What an operation does** is a set `T(ω)` of triples `(q, a, q′)`. For an
  extern control, and for `emit`, these are the triples `(q, a, δ(q, ω, a))`
  whose third part is a state. Another built-in operation leaves the state
  as it is. For a defined control `g` they are the triples
  `(q, a, δ(q″, g, a))` with `(q, a, q″)` in the **summary** of `g`.

  The summary has `(q, a, q″)` where a run of `g` that begins in `q` may exit
  with `a` in `q″`. It comes from the body of `g`, checked once for each state
  in which some call under `f` can begin, with `L₁(q) = ⊤` for that state and
  `⊥` for the others. An exit `■ a` at statement `j` adds `(q, a, q″)` unless
  `Θ ⊨ ¬Rⱼ(q″)`. A statement that may fault, with no boundary of `g` around it
  ([F1]), adds the triples with `fault` for the states in which it does. The
  summaries are the least that the bodies give. There are finitely many
  triples, so adding them until none is new ends, for recursive controls
  too.

  A control or a named boundary is **silent** for `p` where no operation in its
  body has a line in `p`, nor one in a body that it calls, awaits, runs, spawns
  or supervises. Nothing in it is a step of `p`, so its summary is read from
  its signature: `(q, a, q)` for each alternative `a` of the contract, and
  `(q, fault, q)` where it `faults`, or where the boundary may fault ([F6]). Its
  body is not checked for `p`, and a change in it that leaves it silent and
  keeps the signature moves no verdict on what calls it.
- **[PL3] Loops.** For a loop at statement `i`, `H(q)` is a formula over the
  atoms that are decided before the loop, and takes the place of `R_d` in [K6]
  for the state `q`. It has `Rᵢ(q) → H(q)`, and `Θ ⊨ Rⱼ(q) → H(q)` for each `↑ ℓ`
  and `recover ↑ ℓ` at a statement `j` of the body. The checker takes the union
  of `Rᵢ(q)` and of `∃ (Rⱼ(q) ∧ Ω′)` for each `j` where `Θ ⊭ ¬Rⱼ(q)`. The
  quantifier takes the atoms of the body away, and `Ω′` is what `Ω` says of the
  decisions of the body that `Rⱼ(q)` names. Without it a history that ended the
  iteration otherwise would go round too, where it meets one in `q` that does go
  round. `H(q)` does not name the atoms of the loop itself. `Ω` says how this
  iteration would leave it ([K8]), and in the next one that is another matter.
  After the loop the state goes with the `□` that left it, as the facts do ([K8]).
- **[PL4] Boundaries.** The contingency of a boundary begins in the states in
  which the statements of its `B₁` may fault. `supervise b` has a summary as a
  call has, with `fault` and with one way to go on.
- **[PL5] Tasks.** The **threads** under `f` are the one that begins there, the
  root of each run, and each control that is spawned; the last are called
  spawned threads. While a thread waits at an `await`, others may have turns.
  What one thread does in a turn is one step for the others, since nothing
  interrupts it ([E-Turn]).

  *Turns.* In an async body the formulas of [PL1] are for pairs `(s, q)`: the
  policy may be in `q`, in a turn that began in `s`. A step changes `q`. A
  call and a `run` leave `s` as it is. Two relations on `Q` say what threads
  do, `Wₛ` for the spawned ones and `Wᵣ` for the others. The relation of a
  thread has

  - `(s, q)`, where one of its turns ends in `q`: at an `await`, and for a
    spawned thread at its end too, after the step of its control. A turn is
    **cut** at a `spawn` and at the supervision of an async boundary. It
    counts as ended there, and what follows as a turn that begins in `q`;
  - `(q, q′)`, where the host completes an operation that it awaits, in `q`,
    and the step leads to `q′`.

  *Others.* `J(t)` says where others may lead the policy while `t` waits.
  For a spawned thread it is `J*`, the least reflexive and transitive relation
  that has `Wₛ` and `Wᵣ`: its own turns are there too, since a set can have
  several members of one control. For any other thread it is the least one
  that has `Wₛ`, since no two of these have turns in one run. It is the
  identity, and the relations get nothing, where nobody else is there: `t` is
  not spawned, and no task set is available at the `await`, in its body or in
  one that waits for this body. That is the entailment of [TK5], asked of every
  set. A run is entered alone, since the tasks around it stand still.

  *Waiting.* An `await` that is reached in `(s, q)` ends the turn.
  - An operation `ω` of the host completes with `a` in a state `q₁` with
    `(q, q₁) ∈ J(t)`, and `t` goes on in `(q₂, q₂)` for each `q₂` with
    `(δ(q₁, ω, a), q₂) ∈ J(t)`. `take` and `next` are no step, and `t` goes on in
    `(q₁, q₁)`.
  - A defined control `g` has its first statement in `(q₁, q₁)`. Its summary has
    a pair for each way in which it ends, and its exit passes no turn: where it
    exits with `a` in `(s′, q″)`, `t` goes on in `(s′, δ(q″, g, a))`. A silent `g`
    exits in `(q₁, q₁)`.
  - `await first` completes in `q₁` as one of its operands does. With its own
    `cancelled`, each operation of the host among them takes the step of
    `cancelled` there, in written order, and no turn passes between two.
  - The work of an async boundary begins in `(q, q)`, and ends as an awaited
    control does. Its contingency runs in the turn in which the work faulted.

  *Members.* A control `h` that is spawned in the state `q` has its first
  statement in `(q₁, q₁)` with `(q, q₁) ∈ J*`. Where it ends in `(s′, q″)` with `a`,
  or by a fault, the step of `h` leads from `q″` to `δ(q″, h, a)`.

  *Faults of members.* On the histories on which a set is available whose
  producer `faults` ([TK5]), an `await`, or the supervision of an async
  boundary, that is reached in `q` can end in a fault, in `(q₁, q₁)` with
  `(q, q₁) ∈ J*`. It is `J*` for every thread: what `t` awaits may have had turns
  of its own before the fault, or the host may have completed it.

  The relations, the states in which bodies begin and the summaries depend on
  each other. All of them together are the least family that these rules give.
  No order of turns is listed.
- **[PL6] Obligations.** Each is an entailment by [N1], in each body that
  runs under `f`, for the states in which a call or a turn can begin it:
  - where `v` begins at statement `i` and the state `q` has the line `v → ⊥`:
    `Θ ⊨ ¬Rᵢ(q)`;
  - where `v` begins at statement `i` in a state `q` and may complete with `a` in
    a state `q₁` with `δ(q₁, v, a) = ⊥`: `Θ ⊨ ¬(Rᵢ(q) ∧ d.a)`. The two states
    differ where `v` is a control that has steps of its own, and where others
    have had turns. A `spawn` has no site, and for each way in which the
    member may end so it is `Θ ⊨ ¬Rᵢ(q)`;
  - for `■ → ⊥` and `■ a → ⊥` in a state `q`: `Θ ⊨ ¬Rᵢ(q)` at each exit of `f`, or
    at each exit with `a`.

  A refusal names the policy, the state and the operation, and gives a
  history for each body on the way there. Where it rests on pairs of `Wₛ` and
  `Wᵣ` ([PL5]), it names each of them, with the statement that puts it there.
  Those that it names are enough for a refusal, and without any one of them
  there would be none.
- **[PL7] The policy of a resource.** Let the type `R` keep the policy `p`. A
  resource can go anywhere in the program, so `p` is checked for the program as
  a whole. Each resource is followed from where it comes to where it ends, with
  the formulas of [PL1] for each place that can hold it: `Lᵢ(π, q)` are the
  histories that are live before the statement `i` and on which the place `π`
  may hold a resource in the state `q`.

  *Places.* A place is **followed** when it leads from a name to a component of
  the type `R` through fields: those of a struct, of a constructor of a
  variant, or of an alternative of a captured outcome. It may lead through a
  borrow. The payload of a member that is done is followed too, by alternative,
  as a part of the name of its set. Every other place that holds an `R` is a
  **store**: an element of a vector or a map, the inside of a box, the contents
  of a cell. A value that moves takes the states along ([O3]), and a name whose
  scope has ended holds nothing.

  *Stores.* The program has one set of states for all stores of `R`. It has
  each state in which a resource is put into one, and each in which one is while
  it is lent from there. What is taken out of a store, or lent from it, can be
  in each of them (the author's choice of 25 December 2026). A decision that
  takes the variant in a box apart takes its payload out of a store.

  *Borrows.* A borrow and the place that it borrows have one state, as they
  have one value ([N5]). A name of borrow type **refers to** each place that a
  binder of the name may have given it, whatever the history. A payload field
  with `∈ ō` may be of each place of its type within what `ō` refer to. An
  operation through a borrow that refers to one followed place leads the state
  of this place. Where the borrow refers to several, any of them may have been
  meant, so the obligations are asked for each, and each is afterwards in the
  old state or in a new one. A borrow of what is in a store is a followed place
  itself, from its binding on.

  *Operations.* An operation that is given a resource in the state `q`, in the
  parameter `x` or in a part of it, does what [PL2] says, with these additions.
  The lines for it are those of `f(x)`, and there are none where the resource
  is a part of what is given.
  - An operation of the host that is given it by value closes it, or gives it
    back in any place of the type `R` in the payload, in the state that the step
    led to. Every such place can also hold a resource that the host has just
    made, in the first state. The host may do either, whatever it was given.
  - The summary of a defined control `g` has, for each followed place of its
    parameters and each state in which a call can give it a resource there, the
    alternatives with which `g` exits, and with each of them where the resource
    is then and in which state: behind the borrow through which it was lent, or
    in a place of the payload. Nothing is said of one that was closed or put
    into a store. What comes in the payload of `g` and was not given to it, it
    has made or taken out of a store. This is found once for each body.
  - Nothing is read from the signature of a silent control. A resource that it
    was given need not be the one that it gives back.

  *A line for a control that is given its subject by value.* The completion of
  such a control is a step of the resource wherever it is by then ([E-Step]).
  Where the control has put it into a store, another task can hold it already,
  and no rule can say which name it has. So no history puts a resource into a
  store that is an argument, by value, of a defined control on the stack for
  which `p` has a line `g(x)`.

  *Tasks.* No other task changes the state of a resource that a task holds or
  was lent, since a state changes only through the owner or an exclusive borrow
  ([W21], [L3]). So no relation of [PL5] is needed. But a task can be
  **stopped** where it waits ([E-Stop]), and what it was lent stays as it is
  then, although the task neither exits nor faults.
  - A summary has therefore, for each place behind a parameter, also the states
    in which a stop can find it. At every `await` and at the supervision of an
    async boundary these are the state before it, those in which a stop finds
    the control that it awaits, and those that a completion of the operation
    leads to, since the host may have completed it before the stop. What is lent to a
    member of a set of this body is found as the next rule but one says.
  - Where the fault of a member can arrive at an `await` ([TK5]), what was lent
    to the awaited operation is in one of these states.
  - A resource that `spawn g(ō) into x` gives by value is in the payload of the
    member, or gone. One that it lends exclusively is, once `x` is drained, in
    a state in which `g` can exit, after the step of `g`. Where a fault or a
    stop ends `x` before, it is as it was at the `spawn`, or as the exit, a fault or a
    stop of the member has left it.

  *Boundaries.* The contingency of a lexical boundary has what is in its care,
  and that of a named one what it retains, in the states of [PL4]. A parameter
  that is marked `~` can have another resource there than the one that was given
  for it: one that another parameter was given, or one that the work has got
  itself. So the summary of a work says which parameter has the resource where
  it faults, and in which state, and the resources that come into the work from
  outside have a summary too. After
  `recover ↑ ℓ` and `escalate` the names around the boundary have the states
  that they had where the fault came.

  *Where a program begins.* A control is an **entry** for `p` where every
  control that calls, awaits, runs or spawns it, directly or through others, is
  also reached from it so. So a control that nothing names is one. A named
  boundary is no control. What one runs is run by the controls that supervise
  it, and by nobody where there are none. What the host gives to an entry is in
  the first state, in its stores too. Every body of the program that is run at
  all is run from an entry.

  The obligations are those of [PL6] for the beginning and the completion of
  an operation, for each state of the resource that it is given.

  A refusal says what [PL6] asks of one. Where it rests on states of the
  stores, it names each of them, with a statement that leaves a resource in a
  store so, or with the entry to which the host gives its stores. Those that it
  names are enough for a refusal, and without any one of them there would be
  none of this clause.

- **[PL8] Behaviors.** The behavior of `f` is checked by [PL1] to [PL6] as a
  policy that is required of `f`. It has a line for each event of [W22]: where a
  state has none it is `v → ⊥`, a way to complete that a line does not list leads
  to `⊥`, and `■ a → ⊥` stands for each alternative of `f` that a state does not
  list. The rules differ in this, since a behavior sees one thread:

  - *Task sets.* A `spawn g` or `cancel g` in `q` is a step to `δ(q, spawn g)` or
    `δ(q, cancel g)`, and begins no body. `next g` completes with `a` in
    `δ(q, next g, a)`. In a state without the line it is `Θ ⊨ ¬Rᵢ(q)`.
  - *Turns.* `Wₛ` and `Wᵣ` are empty and `J` is the identity. An `await` that is
    reached in `q` goes on in the state to which its own operation leads. There
    is one state for each formula of [PL1], and no pair.
  - *Silent bodies.* A body is silent where nothing that it does itself or
    enters is an event. What it spawns is not entered.
  - *Faults of members.* Where the fault of a member can arrive at an `await`
    or at the supervision of an async boundary ([PL5]), it arrives in each state
    in which this statement may wait. The summary of a body has these states for
    it, `(q, wait, q″)`. A statement that is reached in `q` waits in `q`; for an
    operation `ω` of the host, alone or in an `await first`, also in `δ(q, ω, a)`
    for each way in which it completes, since the host may complete it before the
    fault, and for an `await first` in the state to which its own `cancelled`
    leads; and for an awaited control or an async boundary also in each state in
    which the bodies that it enters may wait. A `call` and a `run` do not wait.

  A refusal names the behavior, its state, and what the state does not list. The
  behavior of a member is checked by itself, from its own first state, and the
  verdict on one behavior needs no other.

**What is lost.** The checker asks whether each history can happen (section
7.2), and three things that would exclude one are not kept. Nothing ties the
value of a loop parameter to the state from one iteration to the next
([PL3]). A summary does not say on which arguments or values an alternative
and a state go together, and that of a silent control has each alternative of
the contract, although the body may never exit with one ([PL2]). And what
others may do is taken in any number and any order: nobody counts the members
of a set, a silent async body is taken to wait, and a member is taken to begin
at the `spawn`, although the turn goes on after it ([PL5]). For the policy of a
resource ([PL7]) the stores of the program have one set of states, a borrow
forgets on which history it was made of which place, and a resource that the
host is given by value and gives back may be a new one. A policy can
therefore be refused although every run respects it. The other direction is the claim of section 8: no
policy that is accepted is broken.

## 8. Claims

A program is **checked** when every declaration satisfies sections 3, 4 and 7. A
host is **faithful** when it never yields `host-violation` and every value of
an outcome type in its answers is one that its operation gives ([E-Host]). An
execution starts with one activation of an entry control, on arguments of its
parameter types that satisfy its precondition and in which every value of an
outcome type is one that its operation gives. An argument of a borrow type is
a borrow of a place of its own, which holds a value of the type lent and
belongs to no scope of the execution; a view among the arguments has such a
place for each of its borrows. No type in the signature of the entry
control holds a promise or a future ([W17]): every link is made within the
execution ([E-Promise]), which has both its ends, and none is left where
it ends `done`, `faulted` or `terminated`. Where a type in the signature holds a
resource that keeps a policy, the control is one that [PL7] calls an entry.

**Theorem 1 (safety).** No execution of a checked program under a faithful host
reaches a stuck configuration, whatever order of turns the host chooses.

Read against the table of section 6.10: no history is left undisposed; no value
is read where it is unavailable; no borrow is used after it died or while it
conflicts; no obligation is destroyed; no `⊥` is reached; no stated condition
fails; no fault or effect occurs where it is not permitted; and nothing
begins, completes or exits that a policy forbids or a behavior does not list.

**Theorem 2 (resources).** In every finite execution of a checked program under
a faithful host that ends neither `exhausted` ([E-Exhaust]) nor `deadlocked`
([E-Rest]), each resource the
host created has been closed by exactly one
completing operation, or released by its declared fault disposition, or is part
of the final payload.

**Theorem 3 (erasure).** See section 9.

**Theorem 4 (expansion).** Expanding in place a decision on a defined control
`g` that is not `async` (the body of `g` with fresh names and sites, its
parameters bound to the arguments, and each exit replaced by the caller's
continuation for that alternative) yields a checked program, unless the
decision is in an `async` control and the body of `g` contains `run`.
For the same host choices at the remaining steps, the two runs have the
same observations when storage for the eliminated call frames is available,
and when no name bound in the body of `g`, a parameter among them, has a
type that holds a future ([W17]): the scope of such a name ends with the
call in the one run and with the scope around the decision in the other,
and a `give` between the two selects `gone` in the one and `given` in the
other ([T2]).
If the original execution ends `exhausted` solely on a request for one of
those frames, the expanded execution can continue from the same trace prefix
and may finish. A refusal at a call that remains in both executions still
ends the run under [E-Exhaust].

The expanded program has no policies and no behaviors: they were checked before. The body put in
place has no completion of `g` that a policy could name, and no activation
that could hold the state of one (section 6.13). The observations have
nothing of either. The behavior of a control that is left stays true of it: the
body put in place does in its thread what the call did.

The theorem says nothing of `await f` and `run f`. `await f` on a defined
control passes the turn before the first statement of `f` ([E-Await]), so a
member of a set of the caller may run there, and `run f` starts a run with a
pool and a root of its own ([E-Run]). The body put in place keeps neither,
and the core has no statement that would. Nor does it put a `run` into the
body of an `async` control, which [W10] forbids.

The proofs rest on six invariants of reachable configurations, each relating a
scope at statement `i` to the checker's state there:

- **Adequacy.** The histories of the activation's scopes, the hidden atoms of
  each loop that has left as its leaving iteration had them, every other atom
  false, and the current values form an admissible interpretation that
  satisfies `Lᵢ`.
- **Ownership.** A name has an available slot exactly when the history
  satisfies `D(x) ∧ ¬M(x)`, a moved slot exactly when it satisfies
  `D(x) ∧ M(x)`, and no slot otherwise.
- **Loans.** Every borrow in an available slot whose holder is used later on
  this history has a live tag, and so has every borrow that a member of a set
  holds while the set is not drained.
- **Linearity.** Every open resource is in exactly one available slot, or is an
  argument or payload in transit, or is an argument of an operation that the
  host has started, or is in the care of a boundary, or is in the payload of
  a member that is done.
- **Policies.** At statement `i` of an activation, each policy that sees it is in
  a state `q` for which the history satisfies `Lᵢ(q)`, and in an async body
  `Lᵢ(s, q)` with a state `s` in which it was in this turn. Each behavior that
  sees it is in a state `q` for which the history satisfies `Lᵢ(q)`.
- **Structure.** Every task that is not a root is a member of a set held by an
  available slot of a scope of its owner task, and the owner task is at an
  `await` whenever a member has the turn.

For the contents of a cell the Loans invariant rests on four steps. A
borrow from an opening lives within one turn of its task, since an `await`
ends it, and so does the supervision of an `async boundary`, in whose body
the task waits ([L3] (a)). In that turn no other task of the run executes
([E-Turn]). A control called within the turn, and the tasks of a run
started within it, reach the cell only where they are given a way to it,
which ends the borrow as well ([L3] (b), (c)). And a task is stopped only
where it waits ([E-Stop]), where it holds no such borrow. So while a
borrow from an opening is live, every access to the contents goes through
it. The [review](review.md) says what of this the checker and the fuzzer
hold.

For a link the invariants add this. Each of its two ends is in one
available slot, or is an argument or a payload in transit, or is a part of
one value, and in no two of these, since neither end is `copy`; the state
of the link says which of the two exist; and it is `full(v)` only while
the future exists, so a value that was given is taken, or is destroyed
with the future, or came back by `gone`. One task at most waits for a
link, since it waits with an exclusive borrow of the future ([L3]). A
promise is given or abandoned by a holder, or abandoned by the fault or
the stop that ends its scope ([O5], [T3]), so a link whose promise is no
more is not `open`, and a task that waits for it is `ready`. Whether the
holder of a promise ever gives it is no claim of this document.

At `await first`, the host withdraws every operation of the form but one
at the step where the task becomes `ready`, and completes none while the
task is `ready` ([E-Turn]), so one operation at most completes, and it is
the one selected ([E-First]). An operation that loses has no completion
and no event, and a `take` or a `next` that loses changes nothing: the
value given stays for the future, and the member that is done for its
owner.

Order of evidence, as the plan's decision D6 sets it: each claim is first a
property of the phase 2 fuzzer, where a stuck oracle run of a checked program is
a defect in the checker or in this document, and is then mechanized in Lean 4 in
stages: histories, coverage and proof obligations (X1, X6, X7); ownership and
obligations (X2, X3, X5, X8, Theorem 2); borrows (X4); erasure; expansion.

## 9. Erasure

The **erased semantics** is the instrumented semantics with the bookkeeping
removed. It is what release code implements.

- **[R1]** Slots hold values. There are no moved marks and no tags. A borrow is
  an address. A cell is its contents, with no header, flag or count: a
  borrow of a cell is the address of the contents, and an opening is that
  address. A promise and a future are each the address of their link,
  which is storage of its own with its state, the value given and the task
  that waits for it, and is freed when the second of the two goes.
- **[R2]** `⊢`, invariants, preconditions, outcome conditions and effect
  allowances are not evaluated, and policies and behaviors have no state. Integer arithmetic, conversions and indexing
  are unchecked: a conversion extends the word by the sign of its source and
  keeps as many bits as its target has. Floats are computed as IEEE 754
  says ([E-Float]), with no reassociation, contraction or other change of
  the rounding.
  `⊥` has no behavior, and no code is generated for it.
- **[R3]** Histories remain, as one bit per atom that some selector or
  destruction condition mentions. Two things of a history are not atoms, and
  a destruction condition can depend on them: the `□` at which a loop ended,
  where two `□` of the loop leave a name of the bodies around it in
  different states ([O6]), and the statement of `B₁` at which a fault
  occurred, where two such statements do ([F5]). The erased semantics keeps a
  bit for each such `□` and each such statement, which is set when the loop
  ends there or the fault occurs there, and none where they all leave the
  names alike.
- **[R4]** At the end of a scope the names destroyed are those whose
  availability formula holds on the current history ([O5], [O6]). The
  formula is that of the statement at which the scope ends. It covers the
  names of the bodies around that statement as the bodies inside them left
  them, so a terminator or a fault that ends several scopes ends each of
  them by the formulas of its own statement. A statement that holds a body
  runs on some histories only: after it, a name of the bodies around it is
  as the body left it on the histories on which the body ended there, and
  as it was before the statement on the others. No value carries a flag of
  its own.
- **[R5]** Under a fault, resources declared `on fault release` are released
  under the same condition, in the order of [E-Unwind]. That order is read
  off the text, so it needs no record of the order in which a run bound its
  names.
- **[R6]** Tasks, sets, turns and cancellation flags are behavior and remain.
  Each task has its own histories.
- **[R7]** A step ends the execution `exhausted` where [E-Exhaust] says, with
  the same choices of the host. Release code stops the process there. A run
  at rest ends the execution `deadlocked` ([E-Rest]): release code finds
  the rest where its scheduler has no task to give the turn and no
  operation of the host to wait for. It waits there only for a request
  that its launch policy can still deliver ([E-Cancel]), and stops the
  process where none can come.

**Theorem 3 (erasure).** For a checked program and a faithful host, the
instrumented and the erased semantics yield the same observation from the same
initial state and the same host choices.

The event trace is a device of this specification. Release code performs the
effects and records nothing; recording, fuel and scripted hosts belong to the
instrumented profile.

An implementation may also destroy `drop` values early by [T2], those that
hold a future excepted, and may expand calls by Theorem 4.

## 10. Slices, and what draft 1 leaves out

| Slice | Constructs | Clauses |
| --- | --- | --- |
| 1. Scalars and decisions | Integers, `bool`, tests, decisions on controls and externs, loops, exits, `⊥`, obligations | W, H, K, N, P, C; X1, X6, X7, X10 |
| 2. Data | Structs, variants, vectors, maps, strings, moves, resources, captured outcomes, faults, boundaries | T, O, F; X2, X3, X5, X8, X9 |
| 3. Borrows | `&`, `&~`, payload borrows, views | B, L; X4 |
| 4. Tasks | `async`, `spawn … into`, `await`, `cancel`, `run`, task sets | 6.12, TK |

Draft 2 gives tasks their rules. They meet the requirements that draft 1
carried over from v1's accepted decisions:

- A task set is a local of kind `must`. Its scope cannot end while it has
  members, except by a fault or a stop, which stops them; so children finish
  before the scope that owns them ([TK2], [E-Stop]). This is the one rule
  that lets a child borrow from its parent ([TK3]).
- Tasks interleave only at `await`. The order of turns is the host's choice;
  given it, execution is deterministic ([E-Turn]).
- Cancellation is a request. It arrives as the `cancelled` alternative of an
  awaited operation and never abandons a frame ([E-Cancel], [E-AwaitHost]).
- A child's fault reaches the boundary that owns the set before any other task
  takes a turn ([E-MemberFault], [TK5]).
- The borrow rules extend to tasks without a new mechanism: what a child
  captures is a loan held by the set ([TK3]).

Still outside this draft: the rules of trait declarations and coherence (the
core's capabilities; their surface form is [G11] of the surface document, and
their rules are v1's), modules and visibility, closures that escape the
call they are given to, text views, process entry and launch
declarations. Recursion and `box⟨τ⟩` belong to phase 5; the
[corpus](corpus.md) states what two of its programs assume of them. Phase 5
began on 3 December 2026 with the forms those programs use: the limits of a
type ([E-Limit]), the recursion of controls (section 6.6), equality on
structs and variants ([E-Compare], [C1]) and `box⟨τ⟩` ([E-Box], [T1],
[W13], [C1]) are in the core. The numbers of phase 5 follow: conversions
between the integer types ([E-Convert]) and the wrapping and saturating
operators ([E-Arith]), since 7 December 2026, and the floats `f32` and
`f64` ([E-Float], the operations of section 6.6, [C1]). The conditional
expression of value-position decisions ([E-Cond], [C1], [P7]) follows,
since 9 December 2026, and callable parameters with lambdas that do not
escape the call ([W14], [W15], section 4.3, [C1], [L1], [P9]), the closures
of phase 5, since the same day. Of the views and iteration of phase 5,
slices `&p[e₁..e₂]` ([E-Slice], section 6.1, [E-Index], [C1], [P5], [L1])
are in the core since 10 December 2026, and so are views that are mutable
in their fields of kind `copy` and lent exclusively ([W6], [W8], [L5]),
the first part of the iterator trait, and the origin `y.*` ([T4], [L1],
[L2], [L4], [E-Extern]), its second. Shared text ranges and their checked
operation are specified by [E-Slice] and [E-Text]. The byte view
`&bytes(p)` ([E-Bytes], section 6.1, [C1], [L1]) is in the core since
14 December 2026, the first of the two views between text and bytes that
the author chose that day, and the second, the built-in operation `as_text`
that reads bytes as text ([E-AsText], section 6.1), since 15 December.
The cell `cell⟨τ⟩` ([E-Cell], [E-Open], [B6], section 6.1, [W16], [T1],
[C1], [L1], [L3], [L4]) is in the core since 15 December 2026, the first
of the three parts of the sharing between tasks that the author chose on
14 December. The promise with its future (`promise⟨τ⟩`, `future⟨τ⟩`,
[E-Promise], [E-Give], [E-Abandon], [E-Take], [E-Rest], [W17], [T2],
[TK8]) is in the core since the same day, the second part, and `await
first` ([E-First], [W18], [TK9]) since 16 December 2026, the third.

Phase 6 began on 25 December 2026 with policies ([W19] to [W21], sections 6.13
and 7.9). The crate reads them, the oracle holds them, and the checker has the
rules for a policy of a control, with tasks or without, and a certificate for it
(oracle, sections 16.667 to 16.671 and 16.677). The policies of resources ([PL7])
followed on 26 December. Behaviors ([W22], [PL8]) followed the day after, with
a certificate that the kernel validates too (oracle, sections 16.697 and 16.698). The order in which all of this is built is that of the
[proposal](behavior-proposal.md), section 9.

## 11. Choices made in this draft

These follow from the accepted decisions but were not spelled out in the plan.
The author accepted them with phase 1 on 20 November 2026.

1. **A body is a flat list of guarded statements.** Nesting exists only in the
   surface. Names and atoms belong to the whole body.
2. **A decision may end a history without an alternative.** "Live after a
   decision" means "one of its alternatives holds" ([K3]). A loop that never
   leaves needs nothing after it.
3. **No shadowing.** One name may have several binders on disjoint histories if
   they agree on its type.
4. **Expressions are pure and total.** Partial primitives carry proof
   obligations. Everything with an effect or several outcomes is an operation.
5. **A decision lists exactly the contract's alternatives** ([C2]). This is the
   core form of decision D3.
6. **Conditions cross calls only through contracts.** A defined control's
   conditions are proved at its exits and assumed at its calls. Loops need no
   declared conditions, because the facts of the leaving iteration stay visible
   ([K8]).
7. **Borrow validity is defined by tags** in a tree discipline, as Miri's
   models are. It can be this small because borrows are second-class.
8. **A misbehaving host is not a stuck program.** The claims are conditional on
   the host contracts, which the trust report lists.
9. **Destroying a `drop` value is unobservable.** There are no destructors;
   anything that must happen is a resource protocol.
10. **Borrows never instantiate type parameters, and no borrow refers to a
    borrow** ([W6]). A type parameter has kind `must` unless its bounds say
    otherwise ([T1a]).
11. **Passing or moving an exclusive borrow is a write to all that is behind
    it** ([L3]); reading or writing through it touches only the place reached.
    The semantics is more permissive, since moving a borrow touches no tag; the
    checker's rule is what keeps two payload borrows from aliasing.
12. **Functions may state preconditions**, and their bodies are checked under
    them ([P8]).
13. **Reading does not move** ([E-Var], [O3]). Operators, functions, `len`,
    `clone` and formulas read their operands where they are. A value moves
    only where it is kept: a bind, an assignment, an operand given by value, a
    payload, a constructor field, a loop parameter.
14. **Functions own nothing** ([W5a]). Their parameters are `copy` values or
    shared borrows read in place.
15. **A borrow name is never re-pointed** ([W8]). `r ← e` always writes
    through `r`. A borrow that changes from one iteration to the next is a
    loop parameter.
16. **A view holds borrows and `copy` values only** ([W6]), so no view carries
    an obligation.
17. **A term of a formula always has a value** ([E-Formula]). An index out of
    range or a zero divisor yields a value that depends only on the operands.
    Formulas carry no obligations of their own.
18. **Parameters are not mutable** ([W4]), so a parameter in a contract
    condition has one value, the one at entry. A named boundary has no
    contract, and its parameters may be marked `~` (the author's choice of
    26 December 2026).
19. **Reads before loans** ([E-Operands]). The operands of a command that lend
    are evaluated after the others. It is question Q17 of the
    [reference model](references.md), which the author decided this way.
20. **Task sets are the only form of concurrency** ([W10], [W11]). v1's single
    task handles, deferred tasks and `yield` are not carried over; a single
    child is a set with one member. This is question Q18 below.
21. **A task set is a plain local**, never moved, lent or passed ([W11]), and
    never in scope at a fault boundary ([TK5]).
22. **Every `await` passes the turn** ([E-Await], [E-Next]), also when its
    answer is already there. A program may not depend on who runs next.
23. **A loan given to a child is held by the set as a whole** ([TK3]) and ends
    when the set is drained, not when that child is joined.
24. **Only values that can be released are held across an `await`** ([TK4]),
    in every async control, because any of them can be stopped by a fault
    elsewhere under the same boundary. v1 required this of spawned controls.
25. **A set's loans last as long as the set, not as long as it is named**
    ([TK3]). The third review found that liveness by mention let a parent
    that faults or never ends read what a running child holds.
26. **An awaited control has its arguments before it waits** ([E-Await]), a
    completed host operation binds its payload at once ([E-AwaitHost]), and a
    withdrawn one releases what it was given. With [TK4] this leaves no
    resource between scopes when a task is stopped.
27. **A control that runs tasks is not pure** ([TK6]): which member finishes
    first is the host's choice, so two calls need not agree.
28. **Boundaries have their checking rules written down** ([F5], [F6]). They
    are v1's. The first corpus draft used a named boundary that the core
    described only in its semantics.
29. **`∧` and `∨` evaluate their right operand only where it decides the
    result** ([E-Bool], [P7]). The draft did not say. Writing the oracle
    asked the question, and the answer is the one every reader expects:
    `i < len(v) ∧ v[i] = x` is one test and needs no nesting. A formula is
    not evaluated in an order and reads both sides ([E-Formula]).
30. **A function's precondition is an obligation in expressions only**
    ([P8], [E-Formula]). In a formula a call is the function's body.
31. **An integer literal takes the type its place expects** ([C1]), `u32`
    where nothing expects one, as the surface says of `■ auto`.

The author answered the five questions of this draft on 19 November 2026 and
took the recommendation in each case:

| | Question | Decision |
| --- | --- | --- |
| Q1 | May a component of kind `drop` or `must` be moved out of a struct while the rest stays? | **No** in v2.0. The owner moves whole or is taken apart ([E-Unpack]). Ownership stays one formula per name. |
| Q2 | When a loop leaves with alternative `a`, may an outer name be moved on some ways of leaving and not on others? | **No** ([O6]). All `□ a` statements agree. The remedy is a second alternative, or passing the value as loop state. |
| Q3 | What is the type of lengths and indices? | **`usize`**, an unsigned integer of address width, distinct from the fixed-width types. `len` returns it and indices have it. The ordered-search reference program is updated. The name can still change at no cost. |
| Q4 | Is `¬` allowed in a Rails path label? | **Yes, sparingly.** The surface document says when. |
| Q5 | An arm disposes an alternative that the checker can prove impossible. | **A warning** in non-generic code, suggesting `⊥`. Silent in generic code, where the arm may be reachable in another instance. |

Draft 2 raised one question. The author answered it on 20 November 2026 and
took the recommendation.

| | Question | Decision |
| --- | --- | --- |
| Q18 | Does v2.0 keep v1's single task handles (`child := spawn f(…)`, `await child`), deferred tasks (`defer`) and `yield`? | **No.** Task sets only, as the plan's list of words has it (`spawn … into`, `await`, `next`, `cancel`, `run`). A handle is a set with one member, a deferred task is a call made later, and `yield` only made schedules observable. One form means one ownership rule and one loan rule for all concurrency. |

The second review of the task rules raised two questions. The author answered
them on 24 November 2026 and took the recommendation in each case.

| | Question | Decision |
| --- | --- | --- |
| RT1 | May `run` start an `extern async control` directly, and what happens to the arguments it was given by value when that run is cancelled? | **Yes, with a rule** ([E-Run], [TK4]). The root of such a run has no activation and waits for the operation as an awaiting task does; a cancelled root takes `cancelled` and its arguments given by value are released. Where the extern control is cancellable, those arguments have fault-releasable types. Synchronous code calls one host operation without a wrapper. The other choice was to admit only defined controls to `run`. |
| RT3 | What happens at a `spawn` that would take `count` past `usize.max`, and at a `push` or an `insert` that would take `len` past it? | **The execution ends `exhausted`** ([E-Exhaust]). It is not stuck and not a fault: nothing is released and no contingency runs, as a process that runs out of storage is stopped. The host may end any step that makes a value so, which is how memory exhaustion is written. No program changes. The other choices were a proof obligation at every such step, which asks an invariant of every loop that grows a collection or a set, and a fault, which asks a permission of every control that cannot prove the bound. |

On 28 November 2026 the author chose to let an extern declared `faults`
deliver a Villanelle fault into its caller. It keeps responsibility for its
by-value inputs. Exclusive writes remain visible, and an effectful call
records the fault before the caller unwinds.

On 28 November 2026 the author chose spawn order for stopping siblings. The
order remains observable when younger siblings finish before older ones and
their payloads contain resources with release effects.

On 30 November 2026 the author chose the written order of a boundary's capture
list for [E-Stop]. After the protected locals, a stop at `contingency [a, b]`
releases all of `a` before `b`. The bindings of `a` and `b` can occur in
either order.

With `box⟨τ⟩` on 3 December 2026 come three choices that the corpus does not
make, put to the author with it. A box is never `copy` ([T1]): a copy would
ask for storage where nothing is written, as Rust's `Box` is never `Copy`.
A box is not consumed where `τ` is expected, and a value of `τ` is not one
of `box⟨τ⟩` ([C1]): `box(e)` writes where storage is asked for, and a
decision by value is where it is given back. A borrow does not refer to a
box ([W13]): what a box holds is lent instead, so `&box⟨τ⟩` would say no
more than `&τ`.

On 4 December 2026 the author chose `exhausted` for a function or control
call whose frame the host cannot store. Recursive and nonrecursive calls
follow the same rule. The available storage is the host's ([E-Exhaust]).
The author also chose to let the expanded program finish when it no longer
needs the frame whose storage the original was refused (Theorem 4).

On 7 December 2026 the author chose what the floats of phase 5 are, with
each recommendation. They are IEEE 754 and total ([E-Float]): NaN and the
infinities are values, and no float operation is stuck or carries an
obligation; the other choice made an operation that gives NaN or an
infinity stuck, with an obligation the fact logic cannot prove. The
comparisons are IEEE's, as hardware and C have them, and a struct or a
variant that holds a float does not compare and no map key holds one
([C1]), as Rust's `Eq` and `Ord` leave floats out; `total_order` gives a
total order for sorting (section 6.6). The other choices were IEEE's total
order for every comparison, and that order for values compared whole and
for keys only. The fact logic treats a float as opaque ([facts](facts.md),
[S2]): a decision on the same comparison of the same values gives the same
answer, and nothing more is known. A float becomes an integer only by a
decision, `Δ τ(x)`, whose `outside` takes what does not fit; the other
choices were a conversion that saturates, as Rust's `as` does, and one that
is stuck where it does not fit, which the opaque fact logic could never
prove. The names of the alternatives (`truncated`, `outside`, and
`before`, `equal`, `after`, those of the corpus comparator) are not the
author's.

On 9 December 2026 the author chose what the closures of phase 5 are, with
each recommendation. Only closures that do not escape: a callable type is
the type of a parameter ([W14]), its operand a named function or control or
a lambda that holds what it reads by shared loans for the call ([L1]), and
each call is a closed instance with no closure value (section 4.3); the
other choices were closures that capture by move and may be bound, stored
or spawned, and closures as values of code and environment. A parameter may
have a control type, whose operand is a named pure control with no
precondition and no condition. A lambda's obligations follow from the types
of its parameters and from the facts of the names it captures ([P9]); the
others were the types alone, or a precondition in the callable type. A
contract may mention a function parameter, and a caller reads there the
body of what it gave (fact logic, [I8]). Three restrictions are this
document's: a control with a callable parameter is not `async`, a lambda
calls no callable parameter and captures no exclusive borrow and no view,
and a decision on a control parameter is not captured. Each keeps the
closed program of section 4.3 one function per lambda; none is needed by
the reference programs. The views of section 4.3 are this document's too:
with one parameter in the place of each callable parameter, an instance
keeps the names and the order of the parameters of its control.

On 14 December 2026 the author chose a public checked block move for the
insertion of the library's stable sort: an operation beside `swap` that
moves one element to another index and moves those between by one. The
other choices were a move private to the library, as its guarded merge is,
and insertion by adjacent exchanges as before. An exchange for each index
passed writes each element passed twice, and the block move writes it
once; a private move would have left every other insertion in a program to
the exchanges. The names are this document's, not the author's: `slide`,
its parameters `from` and `to` and its alternative `moved` are those of the
library's reference move `slide_owner`, and `out_of_bounds` is the miss of
`swap`. So is the choice that equal valid indices select `moved`, as equal
valid indices of `swap` select `swapped`.

On 14 December 2026 the author chose two built-in views between text and
bytes for the port of phase 8 (plan, phase 5): the bytes of a text as a
shared view, and a checked operation that reads bytes as text. The other
choices were the first view alone and conversions by the host. The port
compares the bytes of a command with words, writes texts it has built to
a socket and keeps names as texts, and a conversion that copies would
copy every line read and written. The form and the name of the first view
are this document's, not the author's: an operand `&bytes(p)`, as a slice
is an operand, of the type `&[u8]`, read as a call where a program
declares a function `bytes`. A view is made of a place only, so a literal
is bound to a name first, and it is shared only, since a byte written
through it could leave a text that is no encoding of scalars.

The second view is the built-in operation `as_text` (15 December 2026).
These are this document's and not the author's: the name, the names of its
alternatives and of their fields, and the payload of `invalid`. It is a
decision, since bytes may be no text, and `invalid` gives the position of
the first byte that is part of no scalar, which a reply to a client or a
diagnostic names; the bytes before it are text. It gives a borrow and copies
nothing, as the first view does, and an owned text is a `clone` of what it
gives. What is well-formed is the definition of the Unicode Standard,
with no other encoding of a scalar admitted, since [E-Text] promises that
a scalar step finds a scalar. The alternatives considered were a function
with a precondition, which no program could meet for bytes from a socket,
and a conversion that consumes the vector and gives an owned text, which
the port would follow with a copy wherever it keeps the bytes.

On 14 December 2026 the author chose how the connections of the port of
phase 8 share its queues (plan, phase 5): each connection is a task, and
the tasks share through a feature designed for it, where the
recommendation had been one loop that owns everything. The
[proposal](sharing-proposal.md) that followed has three parts, a cell
opened between awaits, a promise with its future, and `await first`, and
the author accepted each. The cell is in this document since 15 December
2026, and so is the promise, and `await first` since 16 December (below).
Of the other
choices that the proposal
weighed, the nearest were mailboxes, where one task owns the state and the
others send it requests, and no feature, with one loop for all the
connections (its section 5). A cell costs nothing at run
time and needs no rule that the borrow rules do not already have: an
`await` is a write to the contents of every cell, and the conflict rule
does the rest. What it costs the program is that the contents change at
every `await` behind the back of the task, which the rules make visible,
since no borrow and no fact of them survives one; and that a turn that
faults leaves the contents as the fault found them.

These are this document's and not the author's. The names `cell`, `open`
and `contents`, and the form `&~open(p)`, an operand as a slice is; the
proposal wrote `open(c)`. `contents(e)`, which the proposal described as
taking the value out again and did not write. That only an exclusive
opening exists: the proposal leaves a shared one to the author (its
section 8). That no tag is kept for the contents of a cell ([B6]): an
opening is a borrow made through the tag that reaches the cell, so an
opening made through an exclusive borrow of the cell ends when that borrow
does, and one made through the owner or a shared borrow ends at the next
opening or the next write to the cell. That a way to a cell is any shared
borrow through whose type the cell is reached, a view too, and that cells
of different types are different cells ([L3]); the proposal named the
borrow of the cell and a view that holds one. [L4], that no borrow from
an opening leaves its control, which the proposal did not consider: the
caller would hold such a borrow by a loan on the cell, and open the cell
again under it. And [W16]: that no signature of an extern control holds a
cell, since a host knows nothing of an opening and is lent the contents;
that no key of a map holds one, since an opening would change the key
where the map keeps it; and that no capability is implemented for a type
that holds a cell, so that generic code need not ask what a capability
opens. A control whose signature holds a cell is not pure (fact logic,
[I10]).

The promise with its future is in this document since 15 December 2026
([E-Promise], [E-Give], [E-Abandon], [E-Take], [E-Rest], [W17], [TK8]).
Writing its rules raised three questions. The author answered them the
same day and took the recommendation in each case.

| | Question | Decision |
| --- | --- | --- |
| RP1 | With a promise a run can come to rest: none of its tasks is `ready` and none waits for the host. The proposal did not say what happens then. | **The execution ends `deadlocked`** ([E-Rest]), a result of its own, as `exhausted` is one: nothing is released and no contingency runs. Not chosen: to end `exhausted`, which reports an error of the program as a limit of the machine; a fault in the root of the run, after which every await of a control that may be a root may fault; and a cancellation of the root by the host as the rule, by which a deadlock looks like a request to stop. The host may still cancel a root at any moment ([E-Cancel]); with RP2 such a request ends a rest, and [E-Rest] is what happens where none comes. |
| RP2 | Does `take` list `cancelled`? The proposal gave it `given {value}` and `abandoned`. | **Yes** ([E-Take], [W12]). A cancelled task that waits for a link resumes with `cancelled`, as at a cancellable operation of the host, and the task that asked it to stop need not find and abandon its promise. |
| RP3 | Has `promise⟨τ⟩` the kind `must`, as the proposal had it, or `drop`, with abandoning as what a drop does? | **`must`** ([TK8]). A task that takes over a waiter cannot forget it, and a fault or a stop abandons the promise ([T3]). |

These are this document's and not the author's. The word **link** for
what the two ends share: the proposal said slot, which is this document's
word for where a name keeps its value (section 6.1). That `take` borrows
the future exclusively, where the proposal wrote `&taker`: one task at
most waits for a link, by the loan rules, and an implementation keeps one
waiter. That what is promised has the kind `copy` or `drop` ([W17]),
where the proposal admitted every fault-releasable type: nothing between
the two ends holds an obligation, so a future that is destroyed with a
value given and not taken releases nothing, and no resource is closed by
a step that is no event. That a future is destroyed where section 6
destroys it and no earlier ([T2]), and that Theorem 4 says nothing of a
callee that binds one: the holder of the promise sees the future go,
which is the one destruction of a `drop` value that is seen. That a value
given is taken by a cancelled task too, with `cancelled` selected only
where there is nothing to take, and that a second `take` selects
`abandoned` ([E-Take]). That no struct contains itself in a promise or a
future ([T1]), and where no promise stands ([W17]): the signature of an
extern control, the key of a map, the types and the controls of a
capability; and the signature of the control with which an execution
starts (section 8), since what such a control gave through an end it was
handed would be seen by no observation, as what a control leaves behind a
borrowed argument was not until this day (section 12). That the awaited
`take` shares its name with the `take` of a vector. And the name `deadlocked`. A map that holds promises has the kind
`must` and no operation consumes a map, as `take` consumes a vector: a
program keeps its promises in vectors until one does.

On 17 December 2026 the author kept `promise` and `future` for the
two ends, `give` and `abandon` for the sender, `await take` for the
receiver, `await first` for competing waits and `deadlocked` for the
end at rest. The `await` distinguishes this `take` from a vector's.

On 16 December 2026 the author kept the names `open` and `contents` of
the cell and its Rails spelling `~open(c)` (surface, section 4.3), and the
exclusive opening as the only one for now: a reader opens a cell
exclusively too, which costs nothing, since a turn is never interrupted.

On 17 December 2026 the author chose to keep the last value written to
a cell when a turn faults, with no fault mark ([E-Cell]). A fault between
two writes can therefore leave a change half made. A program that needs
the two to stand together can prepare one value before writing it.

`await first` is in this document since 16 December 2026 ([E-First],
[W18], [TK9]). The proposal did not say how a cancelled task leaves it,
nor whether it waits for a member of a set as well. The author answered
both the same day and took the recommendation each time.

| | Question | Decision |
| --- | --- | --- |
| RF1 | Every operation of `await first` lists `cancelled`, and the cancellation of the task withdraws them all at once. How does the form say so? | **One `cancelled` of the form's own** ([W18], [E-First]); the operations' `cancelled` is not written. As at [E-Take], a value that was given is taken before `cancelled` is selected. Not chosen: each operation keeps its `cancelled` and the first in written order is selected, so that the others are written and never taken. |
| RF2 | May `next` of a task set be an operand, beside the cancellable operations of the host and `take`? | **Yes** ([W18]). A `next` that loses delivers nothing and withdraws nothing. The root of a server waits for a connection and for its members that are done in one `await first`; without it, a root that waits for the host receives no member that is done, and each keeps its payload until one is received. Not chosen: the two kinds of the proposal alone. |

These are this document's. That each operand is a site of its own, which
Rails names after its operation, as the proposal named the alternatives
(`take.given`), and that the site of the form holds `cancelled`. That
there is at least one operand. That an operation that the host completed
is selected first, since its writes are made, and that otherwise the
order in which the operands are written decides between those complete at
the same turn, where the proposal said that the first to complete is
selected: the configuration keeps the state of a link and of a set and
not when it changed, and nothing is lost either way, since an operand that
loses leaves what it waits for as it was. That an operand complete at the
start is selected at once, and no operation of the host starts. That
`next` of a set with no members is complete, as its own await is: a loop
that waits for the host and for a set that may be empty asks `count`
first. That a cancelled task takes a value that was given, finds a link
spent, or receives a member that is done before it selects `cancelled`.
That no set is the operand of two `next`. And that the form is a
decision and nothing else.

The author confirmed RO27 on 17 December 2026, when the generator first
wrote the form (review section 6). The host may complete a cancellable operation with
`cancelled` of its own accord ([E-Extern] lets it, as at a single
await), and the site of the operation does not list it. Such a
completion selects the form's `cancelled`, so that a form of one
operation of the host is the single await of it: RF1 makes the
operations' `cancelled` the form's, and the text had said so only of a
cancelled task. The form's `cancelled` was no fact before and is none
now ([TK9]), so the checker accepts what it accepted.

Policies are in this document since 25 December 2026 ([W19] to [W21], sections
6.13 and 7.9). The author accepted the [proposal](behavior-proposal.md) that
day and chose five things: that a policy is a machine with named states, that
it may name the program's own controls, that the protocol of a resource is a
policy with a subject, that a stored resource is in any state in which the
program stores one, and that the equivalence of bodies comes last.

These are this document's, and follow from writing the rules.

1. **A policy belongs to an activation and sees what is on the stack above
   it** ([E-Watch]), by the rule that effects have. Two requests that are
   served side by side each have a state of their own.
2. **A forbidden operation may neither begin nor complete** ([E-Begin],
   [E-Step]). To ask at the beginning alone would let an `accept` end after the
   server had closed; to ask at the end alone would let one begin.
3. **A line gives `fault` where the operation can fault** ([W19]). The proposal
   spoke of the alternatives alone, and a fault would have left the state as
   it was without a word.
4. **A line of its own stands before `uses ε`** ([W19]), so that a state can
   forbid an effect and allow one operation that has it.
5. **`cancelled` is a step wherever a program is given it** ([E-Step]), although
   the trace has no event for an operation that was withdrawn. A server
   learns of its end in no other way.
6. **A policy asks nothing of a run that does not exit** ([E-Settle]).

Behaviors followed on 27 December 2026 ([W22], [PL8]). The author had accepted
the contract of behavior with the proposal: the smallest machine that has the
events of a control, compared by CI. These are this document's.

1. **A behavior is closed** ([W22]). It lists what may happen, so an operation
   or an alternative that comes later is new to it without a word.
2. **It is of one thread** ([E-Watch]). A policy sees the members of the task
   sets under it. A machine that did, and that had to list everything, would
   have each event of each member in every state after the first `spawn`, since
   the host orders the turns. A behavior for each control that is spawned says
   more in fewer lines.
3. **It has the operations on task sets** ([W22]). The proposal names the
   operations of the host and `emit` alone, so that code can be moved without a
   change of the contract. With these alone nothing would tie the events of
   a member to those of its owner. A server that spawns the task that accepts
   clients before it has read its log would have the same behaviors as one that
   spawns it after. With `spawn`, `cancel` and `next` the two differ, and code can still be moved.
4. **It has another name in the core.** The contract of a control is its
   alternatives here (section 4.2), so the declaration is `behavior`.

## 12. Changes after acceptance

The author accepted this document on 20 November 2026. What changed afterwards,
and what asked for it:

| Date | Change | Asked for by |
| --- | --- | --- |
| 20 November 2026 | [E-Bool] added, with its part of [P7]: `∧` and `∨` evaluate the right operand only where it decides the result. | The oracle of slice 1: the semantics did not say whether `b ≠ 0 ∧ a ÷ b > 1` is stuck for `b = 0`. |
| 20 November 2026 | [E-Formula] and [P8] say that a formula reads every name it mentions and that a function call in a formula is the function's body, without its precondition. | The oracle: [P8] said "wherever it occurs", and [S4] of the fact logic says a formula carries no obligations. |
| 20 November 2026 | [E-Assign] is stuck on a name that has no slot, and X2 names the case. | The oracle: [O4] already required `D(x)`, and the semantics had no stuck state for it. |
| 20 November 2026 | [C1] states how an integer literal is typed. | The oracle's reader, which has to give every literal a type before anything runs. |
| 22 November 2026 | [TK6] gives `old(y)` of each `&~` parameter a separate fresh name from `y` in `φₐ` at `await next(x)`. | Second review of the task rules before slice 4: sharing one fresh name turned `y = old(y) + 1` into `u = u + 1` (false), letting a checked program prove `⊥` and stick (`X6`). |
| 22 November 2026 | [W11] restricts `await next(x)` to decisions (`Δ`), not `capture`. | Second review of the task rules: `capture` records no `d.empty` atom to track `[TK2]` consumption of `x` (the surface grammar already restricted `capture` to calls). |
| 22 November 2026 | [E-AwaitHost] checks precondition and effect allowance before the `cancelled` shortcut and passes the turn (`ready`) when completing immediately with `cancelled`. | Second review of the task rules: prevents cancellation from bypassing `X7`/`X9` in unchecked programs and aligns immediate `cancelled` completion with choice 22 ("Every `await` passes the turn"). |
| 23 November 2026 | [E-Contingency] says how each of the four ends of `B₂` runs, and that `B₂` has a scope of its own and sees only `x̄` and the message. `terminate n` is in the grammar, with the final result `terminated(n)` (sections 6.9 and 6.11). [E-Boundary] says that what the boundary has in its care ends with the scope of `B₁`. [E-Supervise] says that a fault leaves `B₂` as a fault from a call does. [O5] lists the scopes that the terminators of a boundary end. [F5] and [F6] list their requirements of form. | The oracle of slice 2 (review findings RO1, RO3, RO4, and the questions of RC5, RC6 and RC14): the rules were carried over from v1 by reference, and the code had read them five ways. The answers are v1's, where the text above does not say otherwise: the status is a literal from 0 to 255 and belongs to the outermost contingency of an entry control, which nothing invokes; a contingency sees only what it retains; the body of the boundary leaves the parameters of the restarted loop alone, which is what "the parameters it had when the boundary was entered" rests on. Two readings are stricter than v1: `recover` and `terminate n` end the scopes around the boundary by [E-Scope], where v1 released by fault disposition; and a contingency does not let its control go on (corpus finding O10 stays open). |
| 23 November 2026 | [E-Formula] says that the value of an `&~` parameter at completion is read through the borrow as it was passed, which the instrumented semantics keeps. | The oracle (review finding RO2): it read the parameter's slot, which is empty when the body passed the borrow on, and then took the value at entry. The checker had it right. |
| 23 November 2026 | [E-Extern] says that the host names the place a returned borrow refers to and the step makes the reborrow. | The oracle (RO6): a host sees values and no slots, so no host could answer a borrowed payload. The directive form is `&x…` or `&~x…`, with `x` a parameter ([oracle document](oracle.md)). Not answered here: whether a host may write through an `&~` argument. The host relation has no part of the store, so by this document it does not, although [W7] reads such a parameter at completion in the contract of an extern control too (review finding RO11). |
| 23 November 2026 | Section 6.6 names the built-in operations and gives them the contracts of the corpus prelude; an operand of one follows the rule of any operand. The row X2 of section 6.10 lists the clauses under which the oracle reports that state. | The oracle (RO9, RO10): `take`, `entry_at` and `trim` were in the prelude and not in this document; the written mode of a collection operand was ignored, so `push(&v, x)` was read as `push(&~v, x)`; and the labels `X2 E-Field`, `X2 E-Index` and `X2 E-Supervise` had no row. `X5 E-Resource` is a check of the oracle on its own table of resources, which no run of a program reaches. |
| 23 November 2026 | [F5] says in which state the names around a lexical boundary are when its contingency ends: as they were at the statement of `B₁` that faulted, for every such statement; and that a statement of `B₂` that may fault is one of the `B₁` of a boundary around it. | The checker (RC4): it took the availability at the entry of the boundary, so it accepted a program whose `B₁` fills an outer name before it faults (stuck, `X5`) and refused one whose `B₁` consumes it. |
| 23 November 2026 | [F5] says on which histories a contingency runs: those of the statements of `B₁` that may fault, and none where there is no such statement. | The generator of slice 2 (review finding RC21): the checker gave a contingency every history of its boundary and refused `⊥` in the contingency of work that cannot fault, which the oracle never runs. |
| 23 November 2026 | [R3] says what the erased semantics keeps of a history beside its atoms: the `□` at which a loop ended and the statement of `B₁` at which a fault occurred, where the availability of a name around the loop or the boundary depends on it. [R4] says that a scope is ended by the formulas of the statement at which it ends. | The erased interpreter and the backend (review findings RO5 and RB1): both ended an outer scope by the formulas of the statement that holds the loop or the boundary, which do not see what the body inside did, and compiled code freed a moved value a second time. |
| 23 November 2026 | [R4] says what a name of the bodies around a boundary or a loop is after the statement, on a history on which the statement did not run: as it was before. | The layout of the erased semantics and the backend (review finding RB12): it gave the name the state in which the body left it on every history. The allocation count of the native harness found it. |
| 24 November 2026 | [E-Host] says which values of an outcome type an operation gives, and section 8 asks that the answers of a faithful host and the arguments of the entry hold no other. | The generator of slice 2 (review finding RG7). [I12] lets a checked program assume the conditions of the operation of a value whose capture it does not see, and nothing said that a value from outside the execution has them: Theorem 1 was false as stated. A checked control that is given `out(low, 7)` of an operation whose `low` says `v ≤ 4` is stuck by `X7` at the exit that rests on it. The precondition is part of the definition because every captured value has it; [I12] uses the condition alone. |
| 24 November 2026 | [E-Unwind] gives the order in which the slots of a scope and the parts of a value are released under a fault: the names of a body in the reverse of the order in which its text first binds them, the parts of a value from the first. [R5] refers to it. | The clause tests of the data rules (review finding RO12). The order was not stated, and a release is an event of the trace: the oracle released in the reverse of the order in which the run had bound the names, the erased semantics and compiled code in the order of the text, and the three differed on a program in which a name has a binder on each of two histories. The order of the text is the one an implementation has without a record of each run ([R4]). |
| 24 November 2026 | [E-Assign] says that an assignment to a component looks its root up as [E-Var] does. | The same tests: [O4] asks [O2] of the root, and the semantics named the stuck state only for a whole name without a slot. The oracle reports it as `X2 E-Var`. |
| 24 November 2026 | [E-Formula] says that a formula reads through a borrow only while its tag is alive, and is stuck otherwise; the row X4 of section 6.10 names it. | The clause tests of the borrow rules (review finding RO15). A formula makes no access, so [B1] did not apply to it, and nothing said what `⊢ r = 5` is worth when the place that `r` borrowed is gone. The oracle read the place as it was then, and was stuck by `X7 E-Index` where an element had been popped. [L2] counts a mention in a formula as a use, so the checker excludes the state. |
| 24 November 2026 | The host relation gives, beside the payload, the value that the host leaves behind each argument lent exclusively, and [E-Extern] writes it there; [E-Host] says which such values are violations. | Review finding RO11, named in the entry of 23 November above. [W7] reads an `&~` parameter at completion in the contract of an extern control as of a defined one, and with a host that could not write, a condition such as `x = old(x) + 1` had no faithful host. The write is an access through the tag of the argument, so it ends the borrows made through that argument before the call, and the borrows of the payload are made after it. The checker treats what such an argument refers to after the call as a value of its type that the condition constrains ([I9]), which was sound with or without the write. |
| 24 November 2026 | [E-Formula] says that the value of a parameter at entry or at completion is read only where a formula of the signature mentions it. | The same tests (review finding RO17): the oracle read every argument through its borrow at a call and every borrowed parameter at an exit, so a call that passed a dead borrow to a control that never reads it was stuck, although passing a borrow is no access. |
| 24 November 2026 | [E-Assign] says that a name of borrow type through which an assignment writes is read as [E-Var] says. | The same tests: `r ← e` where `r` was moved is a read of a moved name, and the oracle reported an assignment to one (`X2 E-Assign`). It reports `X2 E-Var`. |
| 24 November 2026 | [C1] says what stands where a borrow type is expected: `&p` or `&~p`, or a name or a field of a view of that type. | The reader of the core text (review finding RO14): it took any expression of the type that the borrow refers to, a constructor or a literal among them, and a name of exclusive borrow type for a shared one. The grammar has `&p` and `&~p` as the only borrows, [W5a] gives a function a place, and [U11] of the surface binds other expressions to hidden names; the reader asks for these forms now. |
| 24 November 2026 | [C1] says that a name of exclusive borrow type where a borrow is expected may carry the move mark, and a name of shared borrow type may not. | The checker against the rule files of the borrows (review findings RO18 and RC27): the reader took a bare place given for an `&~` parameter of an operation as `&~p`, and refused `▾r` there, although the name moves and [O3] allows the mark on a name that is consumed. A name of shared borrow type is read there, as RC7 has it for `len(▾v)`. |
| 24 November 2026 | [L2] says that a function applied in an operand, and `len`, use a borrow among their arguments where they are applied, and that their arguments are accesses while the borrows of the operands before them are live. | The clause tests of the loans (review findings RC28 and RC29). The checker held the borrow in `len(&v)` as used by the command, so `■ ok {len(&v)}` conflicted with the end of the scope at the exit, and it checked the arguments of a function in an operand as if the statement lent nothing, so `two(r, id(x))` was accepted where `r` lends `x` exclusively. The rule already gave both answers; the sentence says how it reads for a value computed from a borrow. |
| 24 November 2026 | [L5] says that a use of a view uses each borrow field in its own mode, where it said that the view is used as one borrow, exclusive if any of its borrows is. | The same tests. The checker uses each field in its own mode: a shared field can be read through by whoever holds the view and written through by no one, so moving or passing the view does not end a borrow made through that field, and the oracle runs such a program to its end. The rule as it stood refused it. What a mention of a view keeps live is unchanged. |
| 24 November 2026 | [E-Run] says how a run of an `extern async control` asks the host: its root has no activation and waits for the operation as [E-AwaitHost] says, and is `done(cancelled)` when it is cancelled and the operation is cancellable. [TK4] asks fault-releasable types of the operands that such a run passes by value. | The second review of the task rules (finding RT1) and the author's choice of 24 November (section 11). [W10] allowed the run, and nothing said how it starts; the draft oracle released the arguments of a cancelled one, and a lock that is not `on fault release` made it stuck (`X8 E-Unwind`) where the checker had nothing to refuse. |
| 24 November 2026 | [E-MemberFault] withdraws the operation that the owner itself awaits when the fault of a member reaches it, and releases its arguments given by value. | The same review (RT2). The rule stopped the activations above the owner, whose operations [E-Stop] withdraws, and said nothing of an operation the owner awaits: the lease it holds would have been neither released nor completed, against Theorem 2. The oracle withdrew it already. |
| 24 November 2026 | [E-Exhaust] (section 6.6): a step that makes a value or a task may end the execution with the final result `exhausted`, and does where a length or a count would pass `usize.max`. [E-Spawn], [TK6], sections 6.10 and 6.11, Theorem 2 and [R7] refer to it. | The same review (RT3) and the author's choice of 24 November (section 11). A loop that spawns without an await could give a set `usize.max + 1` members, and [TK6] and [A3] then had no valuation on a reachable history; `push` and `insert` had the same gap for `len`, and the prelude said only that memory exhaustion is not an outcome. |
| 24 November 2026 | Theorem 4 is about decisions on controls that are not `async`, says why `await f` and `run f` are not expanded, and leaves out a decision in an `async` control on a control whose body contains `run`. | The same review (RT4). Putting the body of an awaited control in place drops the turn that [E-Await] gives up before its first statement, so a member that would have run first runs later, which is a different trace. The last exception was found by the test of the expansion of slice 4: the crate put the body of a synchronous control that runs an async one into the async control that called it, and [W10] refused the result. |
| 25 November 2026 | [TK4] asks fault-releasable payloads of an `extern async control` where a task awaits it, and no longer where a `run` starts it. | The checker of slice 4. The root of a run of an extern control has no activation, and the `run` decision completes in a control that is not `async`, which is never stopped ([E-Run], section 6.12): no task holds the payload. The rule asked it of every `extern async control`, also of one that only synchronous code runs. |
| 28 November 2026 | [E-Extern] admits a fault completion with exclusive writes and a fault event. [E-Run] and [E-AwaitHost] deliver the fault at the waiting call. | The direct host run in RB9 exposed a missing case in the host relation. The author chose fault propagation for externs declared `faults` (section 11). |
| 28 November 2026 | [E-Stop] stops remaining siblings in spawn order. [E-Next] continues to deliver completed members in completion order. | The RB9 reverse-completion example exposed two observable release traces. The author chose spawn order (section 11). |
| 30 November 2026 | [E-Stop] releases a stopped boundary's captures in the order written, after its protected locals. | Two distinct captured resources make the order visible at the host. The author chose capture-list order for RB9 (section 11). |
| 1 December 2026 | [L2a] says that a restart of `ℓ` uses no holder bound in the body of `ℓ`, also where the holder outlives an iteration of a loop inside `ℓ`, and that a parameter of `ℓ` outlives it. | The campaigns of seeds 1 to 10,000 (review RC37). [L2a] could be read to count a mention in the inner loop as a use after `↑ ℓ`, and the checker did, refusing four programs that are not stuck. [E-Again] already ended those scopes, so no execution changes. |
| 1 December 2026 | [W7] says that a payload field may have the name of a parameter, where the condition of its alternative does not mention it. | The reader of the corpus (review finding RS12): `route` in `settings/http.txt` has a parameter `body` and a contract whose alternatives have a field `body`, and the reader refused it by [W7], which did not say so. |
| 1 December 2026 | [T1] says that a struct, a variant or an outcome type contains itself only inside a vector or a map. | Review finding RO13. The reader refused a struct or a variant that contains itself by value by [T1], which did not say so, and a declared outcome whose payload holds that outcome was accepted. Once `outcome⟨f⟩` may stand in a field, a struct can hold itself through the outcome of a control as well. |
| 1 December 2026 | [TK4] says how the payload of an awaited `extern async control` can reach a task that is stopped. | Review finding RC32 proposed to drop that condition, as for `run`, on the ground that no schedule stops a task that holds such a payload. A run of the oracle shows one: the host completes the member's operation, cancels the root's cancellable wait on the next turn, the root faults, and the member is stopped with a lock (`a_stopped_member_can_hold_the_payload_of_its_awaited_extern_control_rc32`). The condition stays. |
| 2 December 2026 | Section 6.6 lists checked arithmetic (`checked_add`, `checked_sub`, `checked_mul`, `checked_div`, for each integer type) among the built-in operations, with the contracts of the prelude. | The author's choice of 2 December 2026 (review finding RS12): the prelude listed checked arithmetic with the built-in operations and the corpus calls it without declaring it, as v1 had it, while this section did not list it. The crate does not provide it yet; a program of the crate declares each one it calls as an `extern control`, which takes the built-in operation's place. |
| 3 December 2026 | [E-Limit], the grammar of expressions and [C1] give the limits of the integer types, `τ.min` and `τ.max`. | The author's choice of 3 December 2026 that phase 5 begins with the forms the corpus parser and interpreter use (corpus limit O13): the interpreter guards a negation with `i64.min`. `usize.max` was notation of the fact logic only. The crate reads, checks, runs and compiles the limits. |
| 3 December 2026 | Section 6.6 says that a control may invoke itself, directly or through others, that each call makes an activation of its own and is held to the contract at every depth, and that nothing proves that a recursion ends; section 10 says that recursion is in the core. | The author's choice of 3 December 2026 that phase 5 begins with the forms the corpus parser and interpreter use (corpus, section 5). No rule changes: the core never forbade a control to reach itself, and the crate ran, checked and compiled such programs, but the text did not say what a recursion is or that its end is not proved. |
| 3 December 2026 | [E-Compare] says when two values are equal, and [C1] which types `=` and `≠` compare: `bool`, the integers, `string`, structs that are not views and variants whose fields all compare, and a borrow of one as what it refers to. | The author's choice of 3 December 2026 that phase 5 begins with the forms the corpus parser uses (corpus, section 5: equality on variants and structs). The crate compared such values already, and refused vectors, maps, resources, outcomes and views, but the core gave no rule for the value of a comparison of data and did not say which types compare. |
| 3 December 2026 | The grammar has `box⟨τ⟩` and `box(e)`. [E-Box] says that a box is the value it holds, kept in storage of its own, and that it is read, lent and decided as that value; section 6.1 that no step of a path goes into a box; [T1] that a box has the kind of what it holds and is never `copy`, and that a struct, a variant or an outcome type may contain itself inside a box; [T3] that a box is fault-releasable as what it holds; [W6] and [W13] that a box holds no borrow and that no borrow refers to a box; [C1] where a box stands for what it holds and where it does not. Section 11 lists the choices the corpus leaves open. | The author's choice of 3 December 2026 that phase 5 begins with the forms the corpus parser and interpreter use (corpus, section 5: a box owns one `τ`, `box(e)` makes one, a place of type `box⟨τ⟩` is read, lent and decided as the `τ` inside, and a variant may contain a box of itself). The crate reads, resolves, runs and checks boxes; compiled code refuses a program that names one. |
| 3 December 2026 | Section 6.6 says what checked arithmetic computes, that a quotient is truncated toward zero, and that `checked_div` requires a divisor that is not zero; [C1] says that its two operands have one integer type. | The crate provides checked arithmetic as built-in operations since this day (review finding RS12; oracle section 16.32), which the corpus interpreter calls without declaring it. The contracts of the prelude said what each alternative gives, and not how the operands are typed or how a quotient is rounded; `/` truncates toward zero ([E-Arith]), and so does `checked_div`, as the hosts of the crate did. |
| 2 December 2026 | Section 6.6 lists the bulk operations `split_off`, `append` and `pop_first` among the built-in operations, says what each does with the elements, and [E-Exhaust] names `append` among the steps that could pass `usize.max`. | The author's choice of 2 December 2026 (review finding RB6): measured in compiled code, the kernels `partition` and `sequence_storage` copy a range one `push` at a time and `ordered_maps` drains a map by a clone and a search of each first key, since the language had no operation that splits a vector, appends one to another or removes the first entry of a map; Rust's `split_off`, `extend` and `pop_first` each do it in one step. The contracts are in the prelude. The crate does not provide the operations yet; a program of the crate declares each one it calls as an `extern control`, which takes the built-in operation's place. |
| 4 December 2026 | [E-Fn], [E-Call] and [E-Exhaust] specify the result when storage for a function or control call frame is unavailable. The execution ends `exhausted` before entering the callee. Theorem 4 accounts for storage requests eliminated by expansion. | The author's decision of 4 December 2026 (section 11). The previous exhaustion rule named values and tasks. |
| 4 December 2026 | [L2a] specifies the end of loop liveness at a control exit. | Phase 5 seed 8564 was refused for a possible restart after the control had returned (review finding RC41). |
| 7 December 2026 | The grammar of expressions has `τ(e)`. [E-Convert] says that a conversion between integer types keeps the number and is stuck where the number is not a value of the target, and that `τ(e)` is a call where a function `τ` is declared; [C1] types it; [R2] says what release code does with it. Section 10 no longer lists numeric conversions as outside the core. | The plan's phase 5 (Numbers) asks for explicit conversions, and [P5] and the fact logic ([I3], [I6], [A9]) had their obligation and their meaning, but the core had no form for them. The spelling is the author's choice of 7 December 2026, between `τ(e)`, `e as τ` and `convert⟨τ⟩(e)`: the target type applied like a function, which the readers already parse as a call and which, unlike Rust's `as`, does not suggest a cut. |
| 7 December 2026 | Section 3 lists the wrapping operators `+%`, `-%`, `*%` and the saturating operators `+|`, `-|`, `*|` among the arithmetic operators, and [E-Arith] says what each gives and that they bind as `+`, `-` and `*`. | The plan's phase 5 (Numbers): `+%` wraps and `+|` saturates (plan section 5.2 names them as the total choice where a proof fails). [E-Arith] said only that these operators are total, and the fact logic ([I6], [A1], [A11]) had their meaning, but the core named none of them. The operators of subtraction and multiplication follow the plan's two by the same signs, as [A11] already speaks of them. |
| 7 December 2026 | The grammar has the types `f32` and `f64` and the float literals `r`. [E-Float] says what a float is and what its literals, operators, comparisons and conversions to a float give; section 6.6 adds `total_order` and a decision that converts a float to an integer type; [C1] types them, says that a value compared whole holds no float, and keeps floats out of the keys of maps; [E-Compare], [R2], the table of kinds and section 6.1 refer to them. Section 10 no longer lists floating-point numbers as outside the core. | The plan's phase 5 (Numbers) lists floats, which neither v1 nor this document had. What they are is the author's choice of 7 December 2026 (section 11); the names of the alternatives of the two operations are not. |
| 9 December 2026 | The grammar of expressions has the conditional `? e → e │ e`. [E-Cond] says that only the branch the condition chooses is evaluated, and that it is consumed or read as the conditional is; [C1] types it and says that it lends nothing and, where its type is not `copy`, has values built for it as branches; [P7] says that a branch's obligations are owed under its condition. Section 10 lists it. | The author's choices of 9 December 2026 for the value-position decisions of phase 5 (plan, phase 5; corpus limits O2 and O3): a conditional expression, pure, in functions, formulas and control bodies, so that a function can branch. The restriction on branches of a type that is not `copy` is this document's: the history bits of [R4] and the availability of [O1] are formulas over sites, and a condition inside an expression is none. |
| 9 December 2026 | Section 3 has callable parameter types `(τ̄) → τ` and `(τ̄) ■ K`, lambdas `x̄ ↦ e`, named functions and controls as operands, the call `x(ē)` and a decision on a parameter. [W14] and [W15] say where they occur and what an operand for a callable parameter is; section 4.3 gives the closed program that runs; [E-Operands] and [L1] say that a lambda lends what it captures shared; [C1] types them; [P8] and [P9] say where a lambda's body is checked; section 7.2 and the fact logic's [I8] say what a call of a function parameter denotes; sections 10 and 11. | The author's choices of 9 December 2026 for the closures of phase 5 (plan, phase 5): non-escaping closures as anonymous instances, control parameters that are pure and named, a lambda's obligations from its types and the facts where it is written, and contracts that mention a function parameter. The reference programs `first_match` and `search` take callable parameters. |
| 9 December 2026 | [W14] asks that a control given for a parameter of control type list the alternatives of its type in their order, and says that a callable parameter is not taken into the care of a boundary. Section 4.3 gives an instance one parameter of a view type in the place of each callable parameter, the view of a lambda's captures or the empty view, where it gave one parameter for each capture. [E-Operands] says that a lambda lends where a capture lends. | The crate (oracle section 16.51): an arm names an alternative by its place in the contract, so a decision on a parameter becomes one on the control given only where the orders agree; a parameter of control type taken into the care of a boundary would be called in its contingency; one parameter for each callable parameter keeps the names of the instance those of its control, and a capture of a name of borrow type lends nothing. |
| 10 December 2026 | Section 3 has the slice `&p[e₁..e₂]`, a shared borrow of part of a vector of the type `&[τ]`. Section 6.1 has ranges of elements as places and says when a place lies within a range and when two places overlap; [E-Slice] says how a slice is made and when it is stuck; [E-Index] says how an index and `len` count through a slice; [C1] types it and refuses an exclusive slice; [P5] has its obligation; [L1] its loan; the row X7 of section 6.10 lists [E-Slice]; section 10. | The author's choice of 10 December 2026 for the views of phase 5 (plan, phase 5): `&[τ]` is the slice, a shared borrow of all or part of a vector, as Rust's `&[T]`, so that a control that takes `&[τ]` takes a slice; exclusive slices wait. |
| 10 December 2026 | [W6] lets a view be lent exclusively, as `&~W`, the type of a parameter of a control or of a control type and of nothing else, and lends no view shared. [W8] lets a name and a loop parameter of view type be bound `~`, and assigns a view only in its fields that hold no borrow and no view. [L5] says that lending a view uses it as passing it does, and that the borrow holds the loans of the view. Section 10. | The author's choice of 10 December 2026 for the iterator trait (plan, phase 5): its `next` takes the iterator by exclusive borrow and advances it, so a view must be mutable as far as an index in it. The checker accepted a statement that lent a view and, exclusively, the vector the view borrows, and the run was stuck (`v2/tests/iterators/stuck/mutable_views.rails`, `both` and `owing`): lending the view had held none of its loans. |
| 10 December 2026 | The grammar has the origin `y.*` of a payload field. [T4] says what it names; [L1] what a payload derived from it holds, and that the borrow fields of the view behind an `&~V` parameter are places of their own; [L2] that its origin is live throughout; [L4] what such a payload may hold; [L5] that a use of the parameter uses the view's borrows; [E-Extern] and [E-Host] how a host gives one, and that a place named through a borrow of the view behind an argument is reached through that borrow. Section 10. | The author's choice of 10 December 2026 for the iterator trait (plan, phase 5): `next` gives an item that outlives the call that gave it while the iterator is lent again, as with Rust's `Iterator<Item = &T>`. With `∈ it` an item holds the loan on the cursor, so a second call of `next` is refused while the first item is used. The text of [L5] on lending a view was right; the checker had departed from it (review RC47). |
| 11 December 2026 | Section 6.6 and the prelude specify checked indexed `swap`, with the outcomes `swapped` and `out_of_bounds`. | The author selected indexed exchange through an exclusive vector borrow and an unchanged vector on a bounds miss, including the case of two equal invalid indices. |
| 11 December 2026 | Section 6.6 specifies which characters the prelude function `trim` removes. | The maintained host and both interpreters use Unicode whitespace. Native code recognized only four ASCII characters (RB25). |
| 11 December 2026 | Section 3 describes the contextual declaration modifier `copy`. | The core reader refused its own printed text for a legal Rails field named `copy`. The round-trip and invalid modifier cases are in oracle section 16.113. |
| 11 December 2026 | Section 6.3 states the ownership and borrowing obligations of callers of generated C entry points. | The author chose the same rules as Rails. A comparator borrowed by a whole-collection operation must be separate from the collections consumed or lent exclusively. |
| 11 December 2026 | [W10], [E-Supervise], [TK4] and [TK5] specify explicitly async named boundaries. The normal body can suspend in the supervising task and the contingency runs synchronously. | The author selected this form after the two-client settings comparison documented in corpus section 8. |
| 11 December 2026 | [E-Text] specifies text positions, scalar iteration and the owned result of interpolation. | The author selected byte positions on scalar boundaries following the text position study in the redesign plan. Corpus section 5 uses string and integer interpolation. |
| 11 December 2026 | [C1], [E-Slice], [E-Text] and [P5] specify checked and proved shared text ranges, including the origin of a returned substring. | The author selected `&string` for both whole and partial shared text and both forms of range selection. |
| 11 December 2026 | [E-Text] specifies the scalar step, its byte positions and the scalar validity guarantee. | The author selected a guaranteed-valid `u32` for the item of a text walk. |
| 13 December 2026 | The grammar of expressions has the select `‽ e → e │ e`, with the word `!?`. [E-Select] says that the condition and both branches are evaluated in order and that release code asks for a choice without a jump, which is not promised; [C1] types it and asks that its type be `copy`; [P7] says that both branches owe their obligations unconditionally; [E-Formula] reads it as the conditional. | The author's choice of 13 December 2026. A binary search written with `?` was compiled on x86-64 with a jump where Rust's uses `cmov`, and marking the choice by hand closed the gap (oracle section 16.81). A conditional cannot carry the mark, since only one of its branches may be evaluated. |
| 14 December 2026 | Section 6.6 and the prelude specify the checked block move `slide`, with the outcomes `moved` and `out_of_bounds`; section 11 records the choice and which names are this document's. | The author's choice of 14 December 2026 for the insertion of the stable sort (plan, phase 5): a public operation that moves one element to another index and those between by one, through an exclusive vector borrow, with the vector unchanged on a bounds miss. |
| 14 December 2026 | Section 3 has the byte view `&bytes(p)`, a shared borrow of a text read as its UTF-8 bytes, of the type `&[u8]`. Section 6.1 says that a place of a text has bytes as elements and ranges, and that a borrow reads it as text or as bytes; [E-Bytes] says how a view is made and what is read through it; [C1] types it and refuses an exclusive view; [L1] has its loan; sections 10 and 11. | The author's choice of 14 December 2026 for the port of phase 8 (plan, phase 5): two built-in views between text and bytes. This is the first; the form and the name are this document's (section 11). |
| 15 December 2026 | [E-AsText] defines well-formed UTF-8 by the table of the Unicode Standard and specifies the built-in operation `as_text`, which reads a shared borrow of a vector of `u8` as text: `text {value}` with a shared borrow of the same place that reads it as text, or `invalid {at}` with the length of the longest well-formed prefix. Section 6.1 has the reading as text, section 6.6 lists the operation, the prelude has its contract, and section 11 says which names are this document's. | The second of the two views between text and bytes that the author chose on 14 December 2026 for the port of phase 8 (plan, phase 5). |
| 15 December 2026 | Section 3 has the cell: the type `cell⟨τ⟩`, the expressions `cell(e)` and `contents(e)`, and the opening `&~open(p)`, an exclusive borrow of the contents of a cell made through any borrow of it. Section 6.1 has the place `open(π)`, which is no part of the place of the cell, and says when one place reaches another; [B6] says what an opening does to the tags and that a write to a place writes the contents of the cells in it; [E-Cell] and [E-Open] evaluate the forms; [E-Build] and [E-Temp] name them. [W16] keeps cells out of the signatures of extern controls, of the keys of maps and of the types that implement a capability, [W5a] `contents` out of functions, [W6] borrows out of cells; [T1] and [T3] give a cell its kind. [C1] types the forms; section 7.5 has the contents as a place of the loan rules and when the contents of two cells are one place; [L1] has the loan of an opening; [L3] counts three more writes, at every `await`, where a way to a cell is given, and with every write to a place that holds one; [L4] keeps a borrow from an opening in its control. Sections 7.8, 8, 9, 10 and 11. | The author's choice of 14 December 2026 for the port of phase 8 (plan, phase 5): the connections are tasks that share the queues through a cell, the first of the three parts of the [proposal](sharing-proposal.md) that the author accepted. The names, the form of the opening, the tag of an opening, [L4] and [W16] are this document's (section 11). |
| 15 December 2026 | [L3] (a) counts the supervision of an `async boundary` among the writes to the contents of every cell, and says that a named boundary is given no way to a cell. [W16] keeps cells out of the signatures of the controls of a capability, as out of the types that implement one. Sections 7.5 and 8 say "waits" where they said "awaits". [L3] (b) says that an instance of a generic definition is held to it by its own types, and can be refused where the definition is accepted. | Found on the same day, while the checker's rules for a cell were written and held against the oracle (oracle section 16.221). The body of an `async boundary` waits in the task that supervises it ([E-Supervise]), so a member that has the turn in the meantime opens a cell of which the supervising control holds an opening: the run is stuck by [B1], and (a) as first written, which named the `await` alone, did not exclude it. A control of a capability that is lent a cell could open it, which [W16] gives as the reason for the two rules it had; the crate refused such a capability only where generic code was bound by it, in the words of the rule for an extern control. Section 4 says that a generic definition is checked once, and the dynamic semantics and the loan rules are given for closed instances: (b) reads an operand of the type `&α` as no way to a cell and the same operand at `cell⟨u32⟩` as one, so the check of the definition does not answer for such an instance. The rule asks more there than a run needs; it is recorded and not changed. |
| 15 December 2026 | Section 6.11 counts among the observation of an execution that ends `done` or `faulted` what stands in the places that it was given for the borrows among its arguments, and section 8 says what an argument of a borrow type is: a borrow of a place of its own, and for a view one place for each of its borrows. | Review finding RG21, found the same day by the audit of the generated programs with cells. Section 8 started an execution "on arguments of its parameter types" and did not say what stands behind an argument of the type `&~τ`, and the observation was the trace and the end alone. So two controls that differ only in what they write through a borrow parameter had the same observations, and Theorem 3 said nothing of that write: an erased semantics, or compiled code, that left another value there agreed with the oracle on every run of the control. A caller of the control reads the place after the call, so the write is behavior. `terminated(n)` and `exhausted` end the program, and nothing goes on with the places. Theorems 3 and 4 are claimed for the observation as it now reads; neither semantics changes. |
| 15 December 2026 | Section 3 has the promise: the types `promise⟨τ⟩` and `future⟨τ⟩`, the operation `promise⟨τ⟩`, `give`, `abandon` and the awaited `take`, with their contracts. Section 6.1 has the two ends of a link, the one thing that two values share. Section 6.12 has the states of a link, [E-Promise], [E-Give], [E-Abandon], [E-Take], how a future leaves its link, and [E-Rest], by which a run at rest ends the execution `deadlocked`; sections 6.10, 6.11, 8 and 9 name that result. [W6] keeps borrows out of a promise, [W17] says what may be promised and where no promise stands, the entry of an execution among those places (section 8), and [W12] and [E-Cancel] count `take` among what gives `cancelled`. [T1] and [T3] give the two ends their kinds, and [T2] excepts a future from the freedom to destroy a `drop` value early, as Theorem 4 and section 9 do. [E-Scope] and [E-Unwind] say what the end of a scope does to each end. [C1] types the forms and [TK8] collects what the task rules say of them. Sections 10 and 11. | The second of the three parts of the sharing between tasks that the author chose on 14 December 2026 for the port of phase 8 (plan, phase 5; [proposal](sharing-proposal.md), section 3.2), and the author's three answers of 15 December 2026 (section 11, RP1 to RP3). The proposal did not say what a run does when every task waits for a promise, when exactly a future is gone, or how many tasks wait for one; section 11 lists what this document added. No part of the crate has the promise yet. |
| 15 December 2026 | [E-Take] says that the task reads the future through its borrow where `take` is awaited, and once more when it has the turn again. | The crate (oracle section 16.227): the task waits for the link of the future that the place holds, so it reads the place before it gives up its turn, and a borrow that is dead there is stuck at the `await` ([B1]). The text of the same day had the read at the turn after alone. |
| 15 December 2026 | [C1] says that the float that the key type of a map does not hold is one at any depth of it, in a field or in a payload of an outcome type. | Review finding RO25. The text said "a float in the key type of a map" and spoke of fields in the sentence before; the reader looked in the fields of structs and variants alone, so the outcome of a control with a float in a payload was a key, and the oracle ordered such keys by their floats. [W16] and [W17] name `outcome⟨K⟩` where they say what a type holds. |
| 16 December 2026 | Section 3 says that the corpus prelude lists the four operations of a promise beside the built-in operations of section 6.6. | The checker has the rules of a promise since this day (oracle section 16.229). The test of the prelude proves each entry in the checker, so the prelude listed none of the four while the checker refused every program with a promise; it lists them now, with the contracts of section 3 and no condition. |
| 16 December 2026 | Section 3 has `await first`: the form, its operands `F` and [W18]; [W11] admits `next` among them and [W12] leaves out their `cancelled`. Section 6.12 has [E-First], and [E-Turn], [E-Rest], [E-Cancel] and [E-MemberFault] name it; section 7.1 gives it its coverage, section 7.8 has [TK9], and section 8 says what is claimed of it. Section 11 has the author's answers RF1 and RF2 and what is this document's, and records the names of the cell and its one opening. | The third of the three parts of the sharing between tasks that the author chose on 14 December 2026 ([proposal](sharing-proposal.md), section 3.3), and the author's answers of 16 December 2026 (section 11). No part of the crate has `await first` yet. |
| 16 December 2026 | [W18] says that `next` among the operands of `await first` lists a `cancelled` of its producer, and that only the `cancelled` of an operation of the host and of `take` is the form's. [E-First] says that the host withdraws the operations that lose in written order, and after the completion of the one that won. | The crate (oracle section 16.233). The text left out every `cancelled` of an operand, and the `cancelled` of a producer is an alternative with which a member exited ([W12]), not a cancellation of `next`, which has none: a set of such members could not be an operand. The order of the events of a completion and of the releases of what the operations that lose were given was not said. |
| 17 December 2026 | [W12] and [E-First] say that a completion of an operation of the host among the operands of `await first` with `cancelled`, which the site of the operation does not list, selects the form's `cancelled`; section 11 says why (RO27). | The generator of slice 5 (oracle section 16.239): its first campaign of the form had 21 stuck runs in four programs, each a host operation that the host completed with `cancelled`, which [E-Extern] allows and [W18] leaves out of the operand. The text selected a site that does not list the alternative, and the checker accepted the programs. |
| 17 December 2026 | [TK9] says that which alternative of `await first` holds is no fact beyond those of its operations, so that an operand complete where the form is entered is not known to win, and that [F5] asks nothing of an operand, since no form is in a contingency. | The checker of the crate (oracle section 16.235): a control of the clause file of the form relies on an empty set completing its `next` at once, and leaves the set to the end of its scope on the alternatives of the other operand and of `cancelled`; the checker refuses it by [O5], and the text did not say whether it should know better. The checker's question for an operand in a contingency has no program to ask it of. |
| 17 December 2026 | [E-Cell] records which value a surviving cell holds after a fault. A later opening needs no recovery of the cell. | The author's answer on a turn that faults ([proposal](sharing-proposal.md), section 8). A member can write through a shared borrow before its owner recovers. |
| 17 December 2026 | Section 11 records the author's choice of names for the promise, the future, their operations, `await first` and the end at rest. |
| 22 December 2026 | [C4] writes the type of a captured result `outcome⟨K⟩` for a declared outcome as well as for a control. | The author's choice of 20 December (surface section 4.3; RS38, oracle 16.612). |
| 22 December 2026 | [C1] reserves `old`, `box` and `tasks` among the callables. | The author's choice of 20 December (RS47, oracle 16.613). |
| 22 December 2026 | Section 3 says what the bare call and the method form of `len`, `clone`, `count` and `trim` mean where the program declares the name. | A printed program could read back with another meaning (RS56, oracle 16.615). |
| 22 December 2026 | Section 6.6 says that the conditions of the contracts of checked arithmetic state both alternatives, and the prelude writes them. | The contracts said nothing of `overflow`, nor of what a product and a quotient are, so no program could prove an overflow away (RC62, oracle 16.640). |
| 22 December 2026 | [C4] refuses an outcome and a control of one name with different contracts, and says that a captured result never has the type of another outcome with the same alternatives. | The author's choice of that day (RS64, oracle 16.642). |
| 24 December 2026 | [T1a] says what a bound on a kind gives a type parameter: the kind, and with it release by a fault and, under `copy`, a clone. | The clause left the place for it since 20 November, and the surface has such a bound now ([U29]; RS1, oracle 16.664). |
| 24 December 2026 | [W17] says that generic code makes a promise of a type parameter where a bound names its kind. | [T1a] has such bounds since that day (RS1, oracle 16.664). |
| 25 December 2026 | [W19] to [W21], section 6.13 ([E-Watch], [E-Begin], [E-Step], [E-Settle]), section 7.9 ([PL1] to [PL7]) and X11 are new. Section 3 has `policy`, `require` and `keeps`; sections 6.11, 8 and 9 say what policies change there. | The author accepted the form of phase 6 that day ([proposal](behavior-proposal.md)). These are its rules, on paper. |
| 25 December 2026 | [W19] says that a state has at most one line for each effect, for `■` and for each `■ a` too, and that `uses ε → ⊥` stands for nothing where no operation has the effect. | The first version spoke of events alone, and the reader had to decide both (oracle 16.667). |
| 25 December 2026 | [E-Watch] says that the policy of a resource sees the completion that closes the resource, and the `cancelled` that comes with its release, and that a defined control in which it was closed ends after the policy. A resource among the arguments of the entry begins in the first state. | The oracle (16.669): the clause said that the state ends with the resource, and not whether the step that ends it is seen. [PL7] reads it so for a resource that the operation returns. |
| 25 December 2026 | [PL2] reads the summary of a control in which nothing is a step of the policy from its signature, and says so of a named boundary. [PL1] says that a decision on a captured outcome implies the hidden atom where the capture is seen, and nothing of an exit with one: `forward` expands to such a decision. | The checker (oracle 16.670). The bodies of controls that a policy has nothing to do with would have been checked again for each state, and a change in one could have moved a verdict on its callers that no signature shows ([T5]). |
| 25 December 2026 | [PL1] says that the part of a condition that names no payload holds under the hidden atom of its alternative from the capture on. | A sample of the policies that were refused though no run broke them (oracle 16.674). Before the outcome was decided, an alternative that its own condition excludes was counted as possible after a capture, and not after a decision. |
| 26 December 2026 | [PL5] is written anew. It has pairs of states, so that a turn is one step for others; the relations `Wₛ` and `Wᵣ` in place of one for each thread; the end of a member as the step of its control, with an obligation at the `spawn` ([PL6]); a cut at a `spawn` and at the supervision of an async boundary; and `J*` for the fault of a member. | Read again before it was built, against [E-Turn], [E-MemberFault] and [E-Step], the first version accepted policies that a run breaks. It began a member as if the turn that spawned it had ended there. It let the fault of a member arrive in a state that others made, and the control that the owner awaits had made another. It did not say that the end of a member is a step, nor that a member is never alone. A test has a run for each (oracle 16.677). |
| 26 December 2026 | [PL6] says that a refusal names the pairs of `Wₛ` and `Wᵣ` that it rests on. | A refusal under tasks named a state that nothing in the body leads to, and not who did (oracle 16.679). |
| 26 December 2026 | [PL7] is written anew. It has the states in which a stop leaves what a task was lent; the first state for what the host gives back; the places that a borrow may refer to; a refusal where a control that a line names has put its resource into a store; no reading of a silent control from its signature; and the controls at which a program can begin, which section 8 names too. The payload of a variant, of a captured outcome and of a member that is done is followed and is no store. | Read again before it was built, against sections 6.3 to 6.13, the first version accepted policies that a run breaks, or did not say which state a resource is in. `v2/tests/policy_resources.rs` has a program for each case (oracle 16.683). |
| 26 December 2026 | [E-Begin] and [E-Step] say that the entry is no operation. | No statement names the entry, so by [E-Begin] it does not begin for a policy, and the clauses did not say whether it ends for one. The oracle asked nothing when an entry began and took a step of the policy of a resource when it ended (oracle 16.686). |
| 26 December 2026 | [PL7] says of a named boundary that it is no control where it says at which controls a program begins, and that a decision takes what is in a box out of a store. | The checker and the kernel took a boundary that nothing supervises for one that calls. A control that such a boundary alone names was then no entry, and its body was not looked at (oracle 16.687). |
| 26 December 2026 | [PL7] says that a refusal names the states of stores that it rests on. | What comes out of a store can be in any state in which one was put there. A refusal named such a state, and not the statement that led to it (oracle 16.689). |
| 26 December 2026 | A parameter of a named boundary may be marked `~` ([W4], [E-Supervise], [F6], section 3). It is mutable in the work, and in the contingency where it is retained. Section 3 has the declaration of a named boundary, which it did not list. [F6] says that no loan of a retained name outlives the work, and that the contingency knows nothing of the values that it is given. | The author's choice of that day. A policy that a resource keeps asks for an exclusive borrow where its state changes ([W21]), and the work of a boundary that retains the resource could make none: it could not bind it to another name either, since the contingency gets the retained parameters alone ([policies](policies.md), policy 2). The mark means what `~` means at a bind, so a marked parameter may be assigned too. |
| 27 December 2026 | [PL7] says that a marked parameter of a boundary can have another resource where the work faults than the one that was given for it. The summary of a work says which parameter has it, and what comes into the work from outside has a summary too. | With the mark ([W4]) the work can assign a resource to a parameter. The contingency was not begun in the states of such a one (oracle 16.694). |
| 27 December 2026 | [W22] and [PL8] are new, and behaviors are in section 3, [E-Watch], [E-Begin], [E-Step], [E-Settle], X11 and section 8. Section 11 has the choices. On paper. | Step 5 of the [proposal](behavior-proposal.md), section 9: the contract of behavior. |
| 27 December 2026 | [PL3]: `Θ ⊨ Rⱼ(q) → H(q)` in place of `(∃ Rⱼ(q)) → H(q)`, over atoms that are decided before the loop. | A machine that the search had found for a generated control was refused, though it has all its runs (oracle, section 16.702). Two histories met in one state, one of them had left the loop, and the quantifier forgot by which alternative. |
