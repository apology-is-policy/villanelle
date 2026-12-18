# Villanelle v2 oracle, checker and typed backend

Status: **under requalification**, 23 November 2026. Phases 2, 3 and 4 of
the [redesign plan](../redesign-plan.md). The crate holds code for slices 1 to
3 through oracle, erased interpreter, checker, call expansion and typed LLVM
IR backend. Slice 4 has an oracle, a checker, and native code for defined
roots, direct runs of host operations including fault completions, and
task sets whose owners and members can yield at a defined await. Roots and members can
wait for the host in their own activations or in a callee (sections 18.4 to
18.29). The oracle of slice 1 and its conformance suite (sections 1 to 7) are qualified. Everything described from
section 8 on was written on 21 and 22 November and is **draft**: the
[review](review.md) of 23 November found that no slice meets its exit, and
lists the defects. Sections 8 to 18 describe what the code does and which
tests exist; where they say "verified", "complete" or "parity", read it as
"on the programs of the test suite". Section 19 lists what is owed.

[Index of the v2 design](README.md) · [Review](review.md) ·
[Core calculus](core.md) · [Fact logic](facts.md) · [Surface](surface.md)

## 1. What it is

The oracle is the instrumented semantics of the [core](core.md), section 6,
written as a program. It runs a core program and is stuck on every violation
the checker is meant to exclude. A stuck run names the row of the table of
stuck states (X1 to X10) and the clause that had no successor. The checker of
phase 3 and the compiled code of phase 4 are tested against it.

It lives in `v2/`, a crate of its own beside v1. The crate has no
dependencies and shares no code with the v1 compiler, so that the definition
can be read on its own. Nothing in it is built for speed.

| Module | Holds |
| --- | --- |
| `int` | Mathematical integers. A formula is evaluated over them ([E-Formula]), and a result fits its type when the mathematical result lies within the type's bounds ([E-Arith]). |
| `syntax`, `text` | The core text form (section 3): its tree, printer and reader |
| `surface` | The Rails surface syntax ([surface](surface.md)): layout ([Y1] to [Y10]), grammar ([G1] to [G10]), elaboration ([U1] to [U15]) into `syntax::Program` and surface warnings ([U5], [U17], [U18]) (section 9) |
| `typed`, `resolve` | The typed core, and what is checked on the way to it (section 4) |
| `bdd`, `facts`, `kernel` | The ROBDD engine; the `Th_Z` fact logic with its search, the models of its candidates (`facts/completion.rs`) and its counterexamples ([M1] to [M6]); and the certificate kernel, which is given the query by the checker, makes the formula of every instance from its name with its own matcher for the axiom list, checks the proof of every lemma (a tree of the steps of [V3], with Split) and recomputes the Boolean step in a diagram of its own ([V1] to [V4]) (section 10) |
| `certificate` | The text of certificates ([V5]): the writer, and a reader that makes the tables, the goals and the premises from a text alone and gives them to the kernel (section 10) |
| `counts` | The work of the search as counts for each thread, which `vn2 check --counts` prints; nothing reads them to decide anything (section 10) |
| `terms`, `lia`, `rational` | The terms, rows, proofs, names of instances and certificates that the search and the kernel both read; the theory check for the rows of a candidate, which answers with a model, a proof or the counted limit of [J6], and whose last part, the Omega test (`lia/omega.rs`), decides rows without bounds (section 7 of the [fact logic](facts.md) has a note on the method); and the rationals of its simplex method |
| `check` | The phase 3 checker: coverage ([K1] to [K8]), conditional facts and SSA renaming ([N1] to [N5]), acknowledgement ([C2]), availability ([O1], [O2], [O4], [O6]), obligations ([P1] to [P8]), effects ([F3]) and impossible-arm warnings ([U16]) (section 10). `check_body_inner` goes through the statements of a body and keeps the histories that reach each ([K2], [K3]); a statement is checked by the method of its command (`check_bind`, `check_decide`, `check_loop`, `check_boundary` and the others) |
| `closing` | The closed program of section 4.3 of the core: each control with callable parameters as the instances that its operands give, which the oracle, the erased semantics and compiled code run (section 16.51) |
| `expand` | Theorem 4 call expansion: in-place expansion of decisions on defined controls, lifting loop exits and preserving checking and observations (section 11) |
| `codegen` | The phase 4 typed LLVM IR and C ABI backend under the erased semantics ([R1] to [R3]), with native `-O0`/`-O2`/`-O3` compilation and differential execution (section 11) |
| `oracle` | Section 6 of the core, one function for each rule |
| `erased` | Section 9 of the core ([R1] to [R3]): machine-word slots, wrapping arithmetic and one bit for each atom a selector mentions |
| `differential` | Theorem 3 tested run by run: where the oracle is not stuck, the erased run with the host's answers replayed gives the same observation |
| `host` | Hosts for extern controls (section 5): `Script`, `Arithmetic` and `Seeded` |
| `script` | The directives that state runs beside a program (section 6) |
| `rng` | A seeded SplitMix64 generator and stateless word mixer |
| `generate` | Core programs as `syntax::Program` trees (`valid`, one fixed program with seeded choices, and `free`, random), and a counter for the 61 constructs of the slice (section 8) |
| `mutate` | Single-step mutations of valid programs, classified by the oracle (section 8) |

Slice 1 is the scalar language: `bool`, the integer types, functions, tests,
decisions on defined and extern controls, loops, exits, obligations and `⊥`.
Every value has kind `copy`, so no slot is moved and no borrow tag exists yet.

## 2. Running it

```sh
cd v2
cargo test                                     # unit tests and the conformance suite
cargo run --bin vn2 -- test tests/slice1/*.core tests/slice1_surface/*.rails
cargo run --bin vn2 -- check tests/slice1_surface/*.rails
cargo run --bin vn2 -- check tests/slice1_surface/*.rails --certificates > certificates.txt
cargo run --bin vn2 -- validate certificates.txt   # the kernel, from the text alone
cargo run --bin vn2 -- check tests/slice1_surface/*.rails --counts   # the work of the search
cargo run --bin vn2 -- format tests/slice1_surface/show_file.rails --check
cargo run --bin vn2 -- expand tests/slice1_surface/groups_and_auto.rails
cargo run --bin vn2 -- emit-llvm tests/slice1_surface/spend.rails
cargo run --bin vn2 -- emit-c tests/slice1_surface/spend.rails
cargo run --bin vn2 -- run tests/slice1/e-loop.core gcd 48 18
cargo run --bin vn2 -- run tests/slice1_surface/spend.rails spend 10 4 --arithmetic
cargo run --bin vn2 -- print tests/slice1_surface/show_file.rails
```

`vn2 run FILE ENTRY VALUES...` prints the events of the run and how it ends:

```text
$ vn2 run tests/slice1/e-arith.core add 250 6
stuck X7 E-Arith at add:5: 250 + 6 = 256 is not a value of u8
```

`--arithmetic` gives the run a host that computes checked arithmetic for a
program that declares it as `extern control`s (section 16.32 makes it built
in),
`--usize 32` makes the greatest `usize` `2³² - 1`, `--fuel N` bounds the
steps, and `--erased` runs the program under the erased semantics.

## 3. The core text form

The oracle reads the notation of the core document: a body is a list of
guarded statements, `selector ▷ command`. This is a form for tests and for
reports. Programs are written in Rails, and the reader of Rails, which
elaborates into this form, is a later checkpoint.

```text
Program    ::= Declaration*
Declaration ::= function name ( Param,* ) [⊢ Formula] : Type := Expr
              | [pub] control name ( Param,* ) Signature Statement*
              | extern control name ( Param,* ) Signature
Signature  ::= [⊢ Formula] ■ { Alt (│ Alt)* } [uses name,*]
Alt        ::= name [{ Param,* }] [⇐ Formula]
Param      ::= name : Type
Type       ::= bool | u8 | u16 | u32 | u64 | i8 | i16 | i32 | i64 | usize

Statement  ::= [number] Selector ▷ Command
Selector   ::= ⊤ | name . name | ¬ Selector | Selector ∧ Selector
             | Selector ∨ Selector | ( Selector )
Command    ::= [~] name [: Type] := Expr
             | name ← Expr
             | ⊢ Formula
             | name : ? Expr
             | name : Δ name ( Expr,* ) [▸ Arm (│ Arm)*]
             | name : ↻ name [( LoopParam,* )] { [⊢ Formula] Statement* }
                   [▸ Arm (│ Arm)*]
             | ↑ name ( Expr,* )
             | □ name [{ Expr,* }]
             | ■ name [{ Expr,* }]
             | ⊥
Arm        ::= name [{ name,* }]
LoopParam  ::= [~] name : Type := Expr

Expr       ::= number | true | false | name | name ( Expr,* ) | ( Expr )
             | ¬ Expr | - Expr | Expr op Expr
```

The operators and their order are those of the [surface](surface.md), section
4.3. A formula is an expression of type `bool`.

- The body of a control is the statements after its signature, up to the next
  declaration. The body of a loop is in braces, and a `⊢` line that opens it
  is the loop's invariant.
- A statement may begin with a number, as the documents print them. The
  number means nothing.
- A comment runs from `┄` or `//` to the end of the line.
- The text has no layout, with one exception: a `(` that is the first token
  on its line does not continue the expression before it. A statement may
  therefore begin with a selector in parentheses.
- `x<-1` is an assignment. A comparison with a negative number needs the
  space: `x < -1`.
- A name of a struct, a variant, a function, a control or a type may be
  that of a closed instance, `f⟨τ̄⟩` (section 3 of the core): the types
  between `⟨` and `⟩`, separated by commas. Only `⟨` opens them, so `<` stays
  a comparison. Where an operation or the name of a control stands, an
  instance name may go on with `.m`: `t⟨τ⟩.m` is the control `m` of the
  implementation of the trait `t` for `τ` ([U25] of the surface). The
  reader writes the types as the printer does, so `pair⟨u8,bool⟩` reads as
  `pair⟨u8, bool⟩` (16.14).

Every glyph has a spelling in ASCII. They are those of the surface ([G8]),
with three more that only the core form needs:

| Glyph | Word | Glyph | Word | Glyph | Word |
| --- | --- | --- | --- | --- | --- |
| `⊤` | `top` | `▷` | `\|>` | `▸` | `>>` |
| `Δ` | `delta` | `■` | `exit`, `exits` | `□` | `leave` |
| `↻` | `loop` | `↑` | `again` | `?` | `if` |
| `⊢` | `where` | `⇐` | `when` | `⊥` | `impossible` |
| `←` | `<-` | `~` | `mutable` | `│` | `\|` |
| `≠ ≤ ≥` | `!= <= >=` | `∧ ∨ ¬` | `&& \|\| !` | `÷` | `/` |

`=` may be written `==`. `vn2 print` gives a program in the glyph form, and
reading the print gives the same program.

## 4. What is refused, and what is stuck

A program has to be resolved and typed before it can run. `resolve` does that
and refuses a program whose text is not well formed. Everything that depends
on which history runs is left to the oracle, which runs the program and is
stuck where it goes wrong. The checker of phase 3 starts from the same
`resolve` and adds the judgments that exclude the stuck states.

| Refused by `resolve` | Clause |
| --- | --- |
| A site name used twice in one control | [W1] |
| A selector that mentions a site which does not precede it in its body or around its loop | [W2] |
| `↑` outside its loop, `□` outside a loop | [W3] |
| A name bound in two nested bodies; binders of one name that differ in type or mutability | [W4] |
| A function that reaches itself | [W5] |
| A contract that lists an alternative twice | [W7] |
| An expression that is not typed: operands of two types, a literal outside its type, an unknown name, an assignment to a name that is not mutable | [C1] |
| An arm for an alternative the operation does not have, a repeated arm, a wrong number of payload names | [C2] |
| An exit or a `□` with an alternative that is not listed, a listed alternative that no `□` uses, `□` statements that differ in a payload type | [C3] |

| Stuck in the oracle | State | Clause |
| --- | --- | --- |
| A body reaches its end | X1 | [E-End] |
| A name is read where it has no slot | X2 | [E-Var] |
| A name is assigned where it has no slot | X2 | [E-Assign] |
| A name is bound twice in one run of its body | X3 | [E-Bind] |
| `⊥` runs | X6 | [E-Impossible] |
| A result leaves its type; a divisor is zero | X7 | [E-Arith] |
| A false precondition of a function, a defined control, an extern control | X7 | [E-Fn], [E-Call], [E-Extern] |
| A false obligation | X7 | [E-Oblige] |
| A false condition of the alternative at an exit | X7 | [E-Exit] |
| A false invariant at entry, at `↑` | X7 | [E-Loop], [E-Again] |
| An effect that an activation on the stack does not allow | X9 | [E-Effect] |
| An operation completes with an alternative the decision does not list | X10 | [E-Decide] |

A missing arm is left to the oracle on purpose: it is the gap that decision
D3 closes, and the checker's rejection of it ([C2]) is tested against a run
that is stuck.

## 5. Hosts

In a host step ([E-Extern]), the host can return an alternative and a payload
or deliver a fault message if the extern declares `faults`. The oracle checks
each answer against the contract ([E-Host]). On a return it checks the
alternative, the field types and the condition of the alternative. On either
completion it checks writes through exclusive borrows. A control without
an effect gives the same answer to the same arguments. An answer that fails
ends the run in `violation`. That is a fault of the trusted host and not a
stuck state. A step of a control with an effect is recorded as an event.

A control is without an effect, in the sense of [I10], when it declares none,
is not `async`, and no resource type occurs in its parameters or payloads at
any depth: a struct, a variant or an outcome that holds a resource counts
(`Program::resource_occurs`).

A host is given values and sees no slots. For a field of the payload that is
a borrow it names a place within one of its arguments
(`Value::within(mode, argument, steps)`), and the step of the oracle makes the
reborrow: a tag under the tag of that argument, by [B3]. A view in the
payload holds such a place for each of its borrows. The oracle refuses, as a
violation, a value where a borrow is expected, a place that is not there or
holds a value of another type, an exclusive borrow of what was lent shared,
an argument that the field does not list after `∈`, and two places of one
payload that overlap unless both are shared. The erased interpreter makes
the same borrow without a tag.

Beside the payload a host may name, for an argument lent exclusively, the
value it leaves behind that borrow (`Answer.writes`), and the step writes it
there through the argument's tag before it makes the borrows of the payload
(RO11, section 15.1). A write behind an argument that was not lent
exclusively, a value of another type, and a change to a value of kind
`must` are violations. The seeded host writes nothing.

Three hosts exist. `Script` answers from a list, in order, and a run whose list
is exhausted or names another control ends in `host-failed`: a defect of the
test. `Arithmetic` computes the checked arithmetic of the prelude where a
program declares it, as an `extern control` that takes the place of the
built-in operation of section 16.32 ([U23]): a control whose name begins with `checked_add`, `checked_sub`, `checked_mul`,
`checked_div` or `checked_rem`, with two alternatives of which the first
carries the result, and passes every other call on. `Seeded` draws answers from
a seeded generator and checks each candidate against the alternative's
condition (`signature_holds`) before returning it; a control without an effect
derives its generator from the host's seed, the control's name and the
arguments (`rng::mix`), so two calls with the same arguments get the same
answer. For a borrow it draws one of the places of the wanted type within
the origins of the field, and passes over an alternative for which the
arguments hold none. A value of an outcome type, in an answer or among the
arguments that `generate::entry_runs` draws for an entry, is one that its
operation gives ([E-Host]): `draw_outcome` draws arguments that satisfy the
precondition of the operation, and then an alternative and a payload as for
an answer. The oracle does not test this of a host, and a checked program
relies on it ([I12]); the native harness writes such a value as a capture
lays it out.

## 6. Directives

A line that begins with `//!` states a run beside the program, and what it
must yield.

```text
//! run add(250, 5) => done sum {255}
//! run add(250, 6) => stuck X7 E-Arith
//! run pump(2) with [read -> value {7}; read -> closed] => done total {7}
//!     trace [read(2) -> value {7}; read(2) -> closed {}]
//! run reads(8) with [first_item -> item {&xs[1]}] => done ok {8}
//! run bumps(4) with [bump -> done ~x <- 5] => done ok {5}
//! run grows([4, 5], 6) => done ok {} leaves ([4, 5, 6])
//! run address(4294967295) usize 32 => stuck X7 E-Arith
//! reject W1
```

`run` names an entry control and its arguments. The options follow: `with
arithmetic`, `with [...]` for a scripted host, `usize 32`, `fuel N`, and for
tasks `turns [i, …]` (each time the host gives a turn, the index of the task
among those that are ready, in the order of the run's tasks), `waiting [i,
…]` (each time no task is ready, the index of the operation the host
completes among those that wait), `cancel_at N` (the host sets the flag of
the root of the innermost run at its `N`th turn), and `capacity N` (the
largest length of a collection and count of a set that a step may make,
[E-Exhaust]). A script can supply `fault "message"` to an extern that
declares `faults`. After either completion, `~x <- v` gives the value that
the host leaves behind its parameter `x`. After
`=>` comes the expected end: `done` with the alternative and its payload,
`faulted` with the message, `terminated` with the status of `terminate n`,
`stuck` with the state and the clause, `exhausted`, `violation`,
`host-failed`, `fuel`, or `not-an-execution` (the arguments are not values of the parameter types, or
the precondition of the entry is false; section 8 of the core does not count
such a run as an execution). `leaves (v̄)`, after `done` or `faulted`, states
what the run leaves behind the borrows among the arguments of its entry
(core, section 6.11): one value for each parameter of borrow type and for
each borrow of a view, in the order written. A directive without `leaves`
states that each is left as it was given, so a run that writes through a
borrow of its entry fails until its directive says what it wrote (since
15 December 2026, section 16.224). A compiled run of the directive is held
to the same list (`script::native_runs`, section 16.225). `trace [...]`
states the events. `reject` names the clause by which `resolve` must refuse
the program.

In the answer of a scripted host a borrow is written as the place it refers
to: `&x` or `&~x`, with `x` a parameter of the control that is answered,
followed by any number of `.field` and `[value]` steps, where `[n]` is an
element of a vector and `[key]` the value at a key of a map.

A name in a directive may be that of an instance with its types, as the core
text writes it (section 3): `use⟨u8⟩(3)`, `probe⟨u8⟩ -> ok {5}`, `pair⟨u32⟩
{5, 3}`, `choice⟨u8⟩.some {7}` (since 2 December 2026, section 16.19).

Every `run` that ends in `done`, `faulted`, `terminated`, `exhausted` or `fuel` is also carried out under the erased
semantics with the host's answers replayed, and the two observations must agree
(Theorem 3), in what the run leaves behind the borrows among its arguments
too where it ends `done` or `faulted`. `erased` in the place of `run` states a run of the erased
semantics alone; it may also end in `undefined` (`⊥`, the end of a body, an
alternative that the waiting decision does not list, or a division by zero).

An `outcome.alt {…}` in a directive has the type of its declared
parameter or payload field. The reader uses that type for entry arguments,
host answers, expected returns and trace events, including outcomes inside
aggregates. Two controls may use the same alternative name at different
positions in their contracts.

## 7. Conformance of slice 1

`v2/tests/slice1` holds 41 programs with 126 runs (62 of them compared with the
erased semantics). The suite carries them out
and then checks that together they reach what the slice has: each of the
twelve rules a statement can apply, each of the fifteen ways of being stuck,
and each of the nine clauses of refusal.

| Clause | File |
| --- | --- |
| [E-Arith], [A2] | `e-arith.core` |
| [E-Bool] | `e-bool.core` |
| [E-Fn] | `e-fn.core` |
| [E-Formula] | `e-formula.core`, `e-fn.core` |
| [E-Oblige] | `e-oblige.core` |
| [E-Skip], [E-End] | `e-end.core` |
| [E-Var] | `e-var.core` |
| [E-Bind] | `e-bind.core` |
| [E-Assign] | `e-assign.core` |
| [E-Test], [H2], [H3] | `e-test.core` |
| [E-Decide], [E-Call], [E-Exit] | `e-decide.core` |
| [E-Impossible] | `e-impossible.core` |
| [E-Extern], [E-Host], [E-Effect] | `e-extern.core` |
| [E-Loop], [E-Again], [E-Leave], [H1], [H4] | `e-loop.core` |
| [R1], [R2], [R3] | `r-erasure.core` |
| [C3], [W9] | `c3-leave-types.core` |
| [G8] | `words.core` |
| [W1] to [W5], [W7], [C1] to [C3] | `reject-*.core`, 24 files |

The clauses of checking (K, N, P) have no test here. They are judgments, and
their accepting and rejecting tests come with the checker. Each has its
stuck state above: coverage [K7] is X1, [P1] to [P5] are X7, and [P6] is X6.

## 8. Generator, differential harness, mutations and axioms

- **Fact-logic axioms (`v2/tests/axioms.rs`).** The nonlinear axioms of the
  [fact logic](facts.md) — division by a constant ([A7]), division by a term
  ([A8]) and the four bounding planes of a product ([A9]) — are tested across
  100,000 random and boundary integer draws against `Int::divide` and
  `Int::times`, and across 20,000 runs as `⊢` obligations of a core program in
  the oracle.
- **Program generator (`generate`, `v2/tests/harness.rs`).** Every generated
  program is built as a `syntax::Program`, printed as core text, parsed back
  and resolved. `generate::valid` writes a body statement by statement and
  keeps beside it every history that is still running ([K1] to [K3]): its
  atoms, the names bound on it and an interval for each integer. A statement
  runs on the histories that satisfy its selector, a test or a decision
  splits each of them, a terminator ends them, and the body is complete when
  none is left ([K7]). Every obligation ([P1] to [P6]) is discharged on the
  intervals of the histories that run the statement, and the partial
  operators are bounded as the fact logic bounds them ([A7] to [A9],
  `generate/interval.rs`), so the generator concludes nothing that the fact
  logic does not entail. A history whose intervals become empty gets `⊥` or
  nothing. Loops have a counter that every `↑` moves; preconditions,
  invariants and the conditions of alternatives are intervals, and the
  conditions of a defined control are what held at its exits. A program is a
  function of its seed (`fuzz::program_of`). Over seeds 1 to 300, at both
  widths of `usize`, 11,728 runs end in `done`, none is stuck, each gives
  the same observation under the erased semantics, and the programs reach
  all 61 constructs and all 12 statement rules. `generate::template` is the
  fixed program of 53 lines that was `valid` until 23 November
  ([review](review.md), RG1); it is kept as one regression program, and the
  tests that run on it say so. The checker, mutation and backend tests run
  on programs of the generator as well.
  `generate::free` builds
  unconstrained well-resolved programs of 10 to 20 lines; across 250 seeds it
  reaches all 61 constructs, and every run that is not stuck in the oracle
  agrees with the erased semantics. Most of its runs are stuck in the first
  statements.
- **Mutations (`mutate`, `v2/tests/harness.rs`, `v2/tests/checker.rs`).**
  `mutate::mutate` produces all single-step mutants of a valid program
  across seven kinds: `RemoveArm` ([C2], X10), `RemoveDisposition` ([K7],
  X1), `DropGuard` ([O2] to [O4], [P1] to [P8], X2, X3, X6, X7),
  `DropInvariant` ([K4], [P4]), `DropEffect` ([F3], X9), `ShiftLiteral` (an
  integer literal is one greater or one less) and `FlipComparison` (`<` and
  `≤`, `>` and `≥`, `=` and `≠` are replaced by each other). The last two
  change one expression of a control: of its precondition, of the conditions
  of its contract or of its body ([P1] to [P8], X6, X7). Since 24 November
  2026 there are five more, for the ownership of slice 2:
  `RemoveStatement` (a statement that is no disposition and holds no body
  is removed: what it consumed is still owed, [O4], [O5], X5),
  `SwapStatements` (two statements that follow one another in a body change
  places: what the second gives away is gone when the first runs, or a
  fault comes while something is owed, [O2] to [O5], [F2], X2, X5, X8),
  `ConsumeClone` (`clone(e)` becomes `e`, [O2], X2), `DropFaults` (a control
  loses `faults`, [F1], X8) and `DropFaultRelease` (a resource loses `on
  fault release`, [F2], X8). The kinds that change a body reach into the
  bodies of loops, of the work and the contingency of a boundary, and of a
  named boundary, and `RemoveDisposition` takes `terminate`, `escalate` and
  `recover` too. Taking a name out of the care of a boundary or out of what
  a named boundary retains is no kind: where the contingency mentions the
  name `resolve` refuses, and where it does not the program means the same
  (21 such mutants of 8 generated programs: none stuck).
  `mutations_of_ownership_are_stuck_and_rejected`
  (`v2/tests/checker_slice2.rs`) has a program with a stuck mutant of each
  of the five kinds, in the states the kind is for, and requires that the
  checker rejects every stuck mutant of it. Since 24 November 2026 there are
  four more, for the borrows of slice 3, each aimed at a run that uses a
  borrow after it ended: `FlipBorrow` (a borrow `&p` that a name or a loop
  parameter is bound to becomes `&~p`, or the reverse, and the declared
  type of the name with it, [B1] to [B3], X4), `ConflictingBorrow` (before
  a statement that mentions a name that holds a borrow of `p`, a borrow of
  `p` in the other mode is bound to a fresh name, [B2], [B3], X4),
  `AccessLent` (there, the root of `p` is bound to a fresh name, which reads
  a value that is copied and moves one that is not, [B2], [B4], X4) and
  `ExtendBorrow` (a name of borrow type is borrowed again after a later
  statement of its body, [B1], [L2], X4, and [O2], X2 where a statement
  between moved it). Which names are of borrow type is read from the program
  as `resolve` types it. A name holds a borrow of `p` where it is bound to
  `&p` or `&~p`, or where it is a payload name that the contract derives
  from a parameter (`∈ y`) for which the argument is `&p` or `&~p`. A write
  through a shared borrow name is no kind: `resolve` refuses it.
  `mutations_of_borrows_are_stuck_and_rejected`
  (`v2/tests/checker_slice3.rs`) has a program of eight controls in which
  each of the four kinds has a stuck mutant in the controls where it meets a
  conflict and in no other, and requires that the checker rejects every
  stuck mutant of it (section 16.4). Since 30 November 2026 there are three
  more, for the tasks of slice 4, each aimed at a rule of the tasks that a
  run can find broken: `RepeatSpawn` (a `spawn` is written twice, so that
  the set has a member more than the decisions that drain it take: it
  leaves its scope with one, or an alternative that the count excluded is
  taken, [TK2], [TK6], X5, X6), `SkipDrain` (a loop whose body awaits the
  next member of a set is removed, so that the set leaves its scope with
  its members, [TK2], X5) and `ContainAwait` (the statements from an
  `await` to the end of their body become the work of a lexical boundary,
  at a fresh site, whose contingency is `⊥`: a fault that a member or the
  host delivers at the `await` runs `⊥`, [TK5], [F1], X6, and a set
  available at the boundary is one that [TK5] forbids there, which no run
  finds stuck). The statement that ends a resource swapped with the `await`
  after it, which [TK4] forbids, is a `SwapStatements` mutant; `cancel` and
  `count` are no kind, since a run cannot find a change of either wrong.
  None of the three applies to a program of slices 1 to 3.
  `mutations_of_tasks_are_stuck_and_rejected` (`v2/tests/harness.rs`) has
  a program of four sets in which each of the three kinds has a stuck
  mutant in the controls listed and in no other, and a swap leaves a lock
  held where a member is stopped (X8 E-Stop); it requires that the checker
  rejects every stuck mutant of it, of any kind. Since the loans of sets
  were written, a set into which `&p` or `&~p` was spawned is a holder of
  that borrow for `ConflictingBorrow` and `AccessLent` ([TK3]): the borrow
  in the other mode or the access is put before a statement that mentions
  the set (a spawn into it, an `await next` of it, `cancel`, `count`, or a
  loop whose body mentions it). No `ExtendBorrow` borrows a set.
  `mutations_of_the_loans_of_a_set_are_stuck_and_rejected` holds it: of
  three mutants of each kind, the two before the first `await next` are
  stuck in the member (X4 [B1]), and the checker rejects every stuck
  mutant. Since 10 December 2026 there are two more, for the closures of
  phase 5, each aimed at a lambda given as an operand (section 16.59):
  `LambdaParameter` (a name that the body reads where the call is, or an
  integer literal in it, becomes a parameter of the lambda of its type, so
  that what the body owes must hold for every value the callee gives,
  [P9], X7) and `CaptureLent` (a name that the body reads becomes the root
  of a place that another operand of the call lends exclusively, of its
  type, so that the lambda lends it shared beside that loan, [L1], [L3],
  X4). They come after every other kind, so that a program keeps the
  mutants it had at the same places. An operand of a callable type swapped
  for another of its type is no kind: no generated signature says what its
  callable parameter gives, so callee and caller know of the operand only
  its type ([I8], [I10]). `mutations_of_closures_are_stuck_and_rejected_p9_l3`
  (`v2/tests/closures.rs`) holds them. Since 15 December 2026 there are
  two more, for the two views between text and bytes (section 16.217),
  each aimed at the loan of a name that reads a place the other way, a
  name bound to a byte view `&bytes(p)` or the text that `as_text(&p)`
  gave: `ConflictingReading` (before a statement that mentions the name,
  `&~p` is bound to a fresh name, [L1], [B2], X4) and `AccessRead` (there,
  the root of `p` is bound to a fresh name, which moves a text or a vector
  of bytes, [B4], X4). They are what `ConflictingBorrow` and `AccessLent`
  are for a borrow `&p`, made of the place read: a view itself is lent
  shared only ([C1]). Only a program with one of the two forms has them.
  `a_borrow_or_an_access_under_a_reading_is_stuck_and_rejected_l3`
  (`v2/tests/generated_byte_views.rs`) holds them. Since the same day
  there are two more, for the cell (section 16.223), each aimed at an
  opening, the exclusive borrow of the contents that `&~open(p)` gave a
  name: `SecondOpening` (before a statement that mentions the name, the
  cell at `p` is opened again to a fresh name, which ends the first
  opening, [B6], [B1], X4) and `AccessOpened` (there, the root of `p` is
  bound to a fresh name where the root is no borrow name, which moves the
  cell or what holds it, [B6], [L3] (c), X4). They stand in the place of
  `ConflictingBorrow` and `AccessLent`, which an opening does not have: a
  shared opening is no form of the core ([C1]). Only a program with an
  opening has them.
  `a_second_opening_or_a_move_under_an_opening_is_stuck_and_rejected_l3`
  (`v2/tests/generated_cells.rs`) holds them. Since 16 December there are
  two more, for the promise (section 16.232), after every other kind:
  `AbandonGiven` (after a statement that gives or abandons a promise held
  by a name, the name is abandoned again under the statement's guard,
  [O2], X2) and `MoveTaken` (before an `await take(&~p)`, the root of `p`
  is bound to a fresh name where the root is no borrow name, which moves
  the future before it is read, [O2], X2). Only a program with a promise
  has them.
  `a_promise_consumed_twice_or_a_future_moved_before_its_take_is_stuck_and_rejected_o2`
  (`v2/tests/generated_promises.rs`) holds them. `mutate::classify`
  runs a mutant in the oracle; across 16 sets of numbers of the template,
  the stuck mutants reach all 15 stuck states of slice 1. They are the
  target rejection set for the phase 3 checker.
  `every_stuck_mutant_of_a_generated_program_is_rejected`
  (`v2/tests/checker.rs`) takes every mutant of four generated programs,
  draws the runs of each for its own preconditions, and requires that
  `resolve` or the checker rejects each mutant with a stuck run: 72 of them,
  of every kind but `DropInvariant`, which leaves no run stuck.
- **Data in generated programs (`generate::valid_data`,
  `v2/src/generate/valid/data.rs`, `vn2 fuzz --slice 2`).** The same
  generator writes the data of slice 2 when it is asked to. It declares
  structs and variants, and gives names, parameters, payloads and loop
  parameters the types of data as well. Beside the interval of an integer it
  keeps, for every name on every history, whether its value has moved ([O3])
  and what the fact logic knows of it: a struct field by field ([A4]), a
  variant by the constructors it can be ([A5]), a vector, a map or a string
  by the interval of its length ([A3] and the conditions of the built-in
  operations). One statement evaluates its operands in an order
  ([E-Operands], [O0]): a name that an operand has consumed is gone for the
  operands after it, and a name that one operand lends is not consumed by
  another. A body moves no name of a body around a loop it is in ([O6]).
  What it writes: binds of constructors, clones and moves; `S {x̄} := e`;
  assignments to names, fields and elements; decisions on variants, with
  `⊥` on a constructor that the value cannot be; `push`, `pop`, `take`,
  `split_off`, `append`, `get`, `entry_at`, `insert`, `remove`,
  `pop_first` and `emit`, with `⊥` on an alternative that the length
  excludes; fields, elements at an index known
  to be in range, and lengths, inside any integer expression;
  `t : ? i < len(v)` followed by `v[i]`, where the test alone puts the
  index in range; preconditions on the length of a vector; and `&τ` and
  `&~τ` parameters of extern controls. A program of slice 1 is unchanged by
  this: the generator draws nothing more for it, and the programs of 600
  seeds were compared text for text. `generate::DATA_CONSTRUCTS` lists the
  59 constructs of the slice, and a campaign names those it did not reach.
  The bulk operations of 2 December 2026 are written since that day (review
  finding RG15): one time in two, `append` takes the place of a `push`,
  `split_off` that of a `pop`, and `pop_first` that of an operation on a map
  that may be written, by a draw from a source of randomness of its own
  (`Generator.bulk`), so that a program with none is the program it was
  before. Of seeds 1 to 10,000, 479 programs of slice 2 have one, 636 of
  slice 3 and 896 of slice 4, and the others are unchanged, text for text.
  `v2/tests/harness.rs` runs 240 seeds in the two semantics and asks the
  checker about 30; over 900 seeds `vn2 fuzz --slice 2` gives
  36,348 runs with no stuck run and no difference, of which 3,732 end in a
  fault and 1,338 with `terminate n`, and the
  checker accepts all 900 (it gave no answer in ten seconds on four of
  them before review finding RC22 was closed).
- **Obligations in generated programs.** A program with data declares up to
  two resources, and for each a contingent extern control that takes a
  value of it and ends it. A value of kind `must` ([T1]) is a resource, a
  struct or a variant that holds one, or a captured outcome. It comes from
  the payload of a decision, from a parameter or from `x := capture f(ō)`,
  and it moves like other data: into a name, a constructor, a payload, an
  operand, a parameter of a loop. A name that holds one is lent as `&x` and
  is never a temporary ([O3a]); it is assigned only where its value has
  moved on every history ([O4]). Before every terminator the generator
  discharges what the histories of its selector still hold in the scopes
  that the terminator ends ([O5]): all bodies of the control for `■`, the
  loop body for `□`, the bodies up to the loop for `↑ ℓ`. It closes a
  resource, takes a struct apart, and decides on a variant or on a captured
  outcome, until nothing is held. Where only some of the histories hold a
  name, the statement stands under the selector and one more atom that
  picks them, or under every atom of one history. The expressions of the
  terminator are written first, since they may give an obligation away, and
  they read nothing of a name that holds one. A loop is entered only where
  every obligation is held by all of the histories that enter or by none:
  the others are discharged before it, since its body could not end them.
  Inside a body, a name of a body around it is not consumed ([O6]), except
  before `■` and before the `↑` of a loop further out, which end its scope.
  One alternative of every contract and of every loop has no obligation in
  its payload, so that a history can end whatever it holds. A captured
  outcome keeps, for each history, the intervals of the arguments at its
  capture; a decision on it gives each alternative what the conditions of
  the captured operation say over them ([I12]), and what they say over
  names of which nothing is known once the outcome has passed through a
  loop. A parameter or a payload field of a control, of an extern control
  or of a named boundary has, now and then, the outcome type of an
  operation declared before it. Such a value is decided where its capture
  is not visible, by what the conditions say over names of which nothing is
  known. The hosts and the entries give only values of the type that its
  operation gives (`host::draw_outcome`, review finding RG7).
- **Faults and boundaries in generated programs
  (`v2/src/generate/valid/faults.rs`).** A control of a program with data
  may say `faults`, may be `contingent`, and may be an entry control, which
  nothing invokes. A statement that may fault ([F1]) is `fault e`, a
  decision or a capture on an operation that says `faults`, or `supervise`
  of a boundary whose contingency lets a fault out. It is written where a
  fault is permitted, and before it the histories that run it give up what
  may not be held there: every obligation that is not fault-releasable
  ([F2], [T3]), and what the end of the contingency asks of the bodies
  around the boundary. A statement that goes on consumes only names of the
  loop body it is in ([O6]) and is not written where another name would have
  to go; `fault e` ends its histories and may consume any name that the
  fault and the contingency end. The operands of such a statement read no
  name that holds an obligation and lend none.
  A lexical boundary is written with the end of its contingency chosen
  first: none (no statement of the work may fault, and the contingency is
  `⊥`), `escalate` or a new `fault` (where a fault is permitted around the
  boundary), `terminate n` (in an entry control), or `recover ↑ ℓ` for a
  loop around the boundary that the bodies between let end (`recoveries`).
  For `recover` an assignment has moved the counter of the loop since the
  loop went round, so that a fault that comes again does not come for ever.
  The counter is declared `~` in three of four loops, and an assignment
  moves it just before the boundary; or it has moved on these histories
  already, before another boundary or before a loop between (`prime`),
  whose body does not assign the counters of the loops around it; or a work
  around the boundary restarts the same loop. A counter that has moved may
  go round as it is (`↑ ℓ(i)`). The parameters of the loop are available
  and within the invariant at the boundary, none holds what a fault does not
  release, and the work does not see them ([F5](c)). The work
  is a body that sees the names around it and may consume them; it may end
  with the terminators of the bodies around it, with `fault`, or by falling
  off its end, before which it ends its own obligations and makes those of
  the bodies around it even. After the boundary a name that the work may
  have assigned is known by what the histories that fell off know of it.
  The boundary takes names into its care: values that may be dropped, and an
  obligation only where every history of the work ends in a fault
  ([E-Boundary], [O5]). The contingency is written as a body that nothing
  encloses, with the names in care as they were at the boundary and the
  message; it calls contingent operations and built-in ones, and each of its
  histories ends as chosen, after what [O5] or [F2] asks of its names.
  A named boundary takes owned parameters, retains some of them, and is
  written as a control that permits faults and ends with `terminate`; a
  retained name is consumed nowhere before that ([F6]). Its contingency
  sees the retained names and the message and ends with `terminate`, or
  with `escalate` or a new `fault` when it is drawn to let faults out, which
  makes `supervise` a statement that may fault. A campaign counts the runs
  that end in a fault that leaves the entry and with `terminate n`: both
  are ends, compared with the erased semantics as an outcome is.
  A boundary may stand in the work of another, to two works and five bodies
  in all. A fault then goes to the contingency of the inner one and, where
  that passes it on, to the next one around, so a statement that may fault
  answers for the ends of all the contingencies on its way (`settled`):
  what `recover` or `terminate n` of an outer one ends is given up before a
  statement of the inner work that may fault. `terminate n` belongs to a
  boundary that stands in the work of no other ([F5](e)).
- **Borrows in generated programs (`generate::valid_borrows`,
  `v2/src/generate/valid/borrows.rs`, `vn2 fuzz --slice 3`).** The
  generator of slice 2 with the borrows of slice 3; programs of slices 1 and
  2 are unchanged (600 seeds of each, text for text). For every name on
  every history it keeps the loans the name holds ([L1]): a place, as a
  root and the fields and indexes from it, and a mode. The name a borrow is
  bound to holds it, and so do the copies of a shared one, the name an
  exclusive one moves to, a borrow made through it, and a payload name of a
  decision whose contract field borrows from the argument. While a
  statement is written, a name that a live loan lends exclusively is not
  available to it, and one lent shared is read and not written, moved or
  lent exclusively ([L3]); the steps of slice 2 therefore keep the loans
  without knowing of them. A borrow of a place is made where no live loan
  overlaps it, unless both are shared; the test goes by places, so two
  fields of one struct may be lent exclusively at once. A loan ends where
  the generator stops mentioning each name that holds it ([L2]): a holder
  bound in the body being written is retired now and then and never named
  again. A statement that ends the histories or may fault does not name a
  holder of a loan on a name that holds an obligation, since the discharge
  before it consumes that name (review RG13). A loop body keeps what was lent around it lent throughout ([L2a]):
  an exclusive borrow name of a body around is either written in the body,
  and then nothing is known of it or of what it borrows, or kept read-only.
  What is known of the value behind a borrow name is what was known of the
  place ([I7]), with no integer taken as a constant ([I3] takes a name bound
  to a constant as that constant, and a borrow name is no such name); a write
  through it leaves what its exclusive loans are on known by its type alone
  ([I9]). Statements: `r : &τ := &p` and `r : &~τ := &~p` of names, fields
  and elements, also through borrow names; copies of shared and moves of
  exclusive borrow names; `r ← e`, `r.f ← e`, `r[i] ← e`; borrow names read
  in expressions; a borrow name or `&r`, `&~r` as an operand, of a built-in
  operation too; controls with borrowed parameters. Since 30 November a
  defined control gives a borrow of a place behind a borrowed parameter now
  and then, `&τ ∈ p`, or `&~τ ∈ p` where `p` is exclusive ([L4]): the value
  behind `p` or a field within it, written at an exit as `p` itself (copied
  where it is shared, moved where it is exclusive) or as a borrow made
  through it, last in its alternative, and never in the alternative that
  holds no obligation or in `cancelled` (`lend_from_control`,
  `derived_borrow`). A caller's payload name holds what the argument lends
  ([L1]). The choices are drawn from a source of randomness of their own,
  so that a program in which no control gives a borrow is the program it
  was (review, RG10). An extern control may
  borrow its data, now and then one map or vector more (with a precondition
  on the length of a vector), and its payload fields may borrow places
  within the borrowed arguments, `&τ ∈ p` or `&~τ ∈ p`: a struct field, the
  whole value, a field of a variant, an element, a value or a key of a map
  (keys shared only). An alternative that the conditions may leave as the
  only one an argument allows asks only for a place that every argument
  has. A value that no name holds is bound to a name first where an operand
  borrows it, with `~` where it is lent exclusively. The seeded host of
  slice 3 (`host::Seeded::writing`) writes, now and then, a drawn value
  behind an argument lent exclusively whose referent holds no obligation and
  that the condition of the alternative does not mention, and then names
  the places of the payload in what it left ([E-Extern], [E-Host]).
  `generate::BORROW_CONSTRUCTS` lists the 23 constructs of the slice;
  `v2/tests/harness.rs` runs 300 seeds in the two semantics, requires every
  construct of the three slices and every kind of place lent, and asks the
  checker about 31 seeds. Over 900 seeds, with the controls that give
  borrows, `vn2 fuzz --slice 3` gives 36,456 runs with no stuck run and no
  difference, 3,518 of them ending in a fault and 1,124 with `terminate n`,
  the checker accepts all 900, and the hosts lent 8,662 whole arguments, 709
  fields, 43 fields of variants, 738 elements, 23 values and 38 keys of
  maps. Of the 900 programs, 182 have a control that gives a borrow (22 an
  exclusive one), and 17 decide on one. With `--native`, 300 programs
  give 25,736 compiled runs that end as the oracle's do, with 29,692
  allocations, each released (before the controls that give borrows; with
  them, 25,696 runs and 29,752 allocations).
  Review findings RG8 and RC30 came from it, and RG10 was found in it.
- **Tasks in generated programs (`generate::valid_tasks`,
  `v2/src/generate/valid/tasks.rs`, `vn2 fuzz --slice 4`).** The generator
  of slice 3 with the tasks of slice 4; programs of slices 1 to 3 are
  unchanged (600 seeds of each, text for text). A program declares one or
  two `extern async control`s, half of them cancellable (they list
  `cancelled`, with no payload and no condition, [W12]), and one to three
  defined `async control`s before the controls that are not async; a
  defined one lists `cancelled` now and then as an alternative like any
  other. An async control is invoked only by `await`, `run` and `spawn`
  ([W10]), so its signature is kept apart from those a decision calls, and
  it is never an entry control or `contingent`. Its parameters and payload
  fields hold no obligation, so their types are fault-releasable ([TK4]),
  and no payload field and no parameter of an extern one is a borrow. Since
  30 November a defined one borrows a parameter of data now and then, `&τ`
  or `&~τ` (`lend_to_tasks`), drawn from a source of randomness of its own
  so that a program in which none does is the program it was: of seeds 1
  to 900, the 576 programs without one are unchanged, text for text. The body of an async control awaits the async
  controls declared before it, `d : Δ await f(ō) ▸ …`; a control that is not
  async runs them, `d : Δ run f(ō) ▸ …` ([E-Run]), in its body and the works
  of its boundaries but not in a contingency, and since 1 December so does
  the work of a named boundary, which is not async whatever control
  supervises it, in one of eight places where the step is drawn, by a
  source of randomness of its own (review RG12). A task set is never
  assigned, even where `empty` has consumed it ([W11], review RG11). Before an `await` the histories
  that run it end every obligation that a fault does not release, as they end
  obligations before a terminator (`discharge` with `Due::Stop`), and the
  `await` is written only where each such name can be ended there: a name of
  a body around the innermost loop cannot ([O6]), and nothing in the care of
  a boundary around it may be such a name. An `await` or a `run` of a control
  that says `faults` is written as a decision on one ([F1], `expose`).
  The body of an async control binds task sets, `~u : tasks⟨g⟩ :=
  tasks⟨g⟩()` ([W11]), only where an `await` could stand, since the set is
  drained before its scope ends ([TK2], [O5]); most get one or two members
  at once, `spawn g(ō) into u`, and a loop of the body spawns into a set of a
  body around half of the time, one member an iteration. The generator keeps
  the count of each set on each history as an interval (`Know::Count`):
  `spawn` adds one, an alternative of `await next` takes one away, and
  `empty` moves the set ([TK6]). An alternative that the count excludes is
  `⊥` now and then, and `empty` too where the set has a member. A loop
  whose body spawns into or awaits a set of a body around renames it
  ([I9]), so its count is known by its type alone in the loop and after it.
  A set is drained (`discharge` ends one, as a terminator would) by a loop
  `↻ l() { d : Δ await next(u) ▸ … │ empty {} ; d.empty ▷ □ drained {} ;
  ↑ l() } ▸ drained {}`, or, where its count is known to be zero or one, by
  that many decisions and one more that can only be `empty`. `cancel u` and
  `count(u)` are written as steps too. No set is available at a boundary,
  and a set whose producer says `faults` is bound only where a fault leaves
  the control: every `await` of the owner may then fault while the set is
  available ([TK5]), and is written as one that does. A set holds what the
  operands of a `spawn` into it borrow ([TK3]): the generator puts their
  loans on the slot of the set, so that the steps of slices 1 to 3 see the
  places lent for as long as the set is available, whether or not a later
  statement names it, and the loans end where the set is drained; a set is
  never retired as a borrow name is. The lender outlives the set. A spawn
  into a set of the body being written lends any name it sees, or a value
  bound to a name of its own just before, which ends with the body after the
  drain. A spawn into a set of a body around the innermost loop is written
  with borrowed operands only at the start of the loop body, one loop in from
  the set, and it lends shared and only names of the set's body or of those
  around it (`Ctx.lenders`): what one iteration lends is held in the next
  ones, where a second shared loan of the place does not conflict with it,
  and after the loop (`LoopInfo.carried`). So that such a spawn has
  something to lend, the body around binds a value of each type that a
  producer of its sets borrows before the loop (`prepare_lenders`), and the
  loop then spawns into such a set three times in four. An `await` or a `run` lends as a
  call does. Since 30 November a defined async control that borrows may
  give a borrow of a place behind a borrowed parameter in a payload, as a
  control does (`lend_from_control`, review RG10), and a payload name of
  `await next` of borrow type holds every loan of the set, since any member
  may be the one that delivers ([TK3]). The seeded host of
  slice 4 (`host::Seeded::tasking`) is that of slice 3, and in one run of
  four it cancels the root of the innermost run from a turn among the first
  eight ([E-Cancel]); it chooses the turns and the operation that completes
  at random, as before. Some runs depend on those choices: a member that
  calls a host with an effect while its owner waits gives its event before
  or after the owner's, as the turns go. `differential::depends_on_order`
  replays a run in the erased semantics with the oracle's answers and the
  first ready task at every turn, and again with the first waiting
  operation each time no task is ready, and says whether the run then ends
  otherwise or gives another trace; `vn2 fuzz` counts such runs
  (`Report.turn_dependent`, `waiting_dependent`), and with `--native` the
  compiled runs among them that end as the oracle's
  (`native_turn_dependent`, `native_waiting_dependent`). Over seeds 1 to
  900, 309 runs depend on the ready task of a turn and 1,364 on the waiting
  operation. Each entry of a program with tasks has one run more with a
  capacity of a length or a count of a set (`Config::capacity`), from none
  to two, drawn from a source of randomness of its own, so that the other
  runs are those of before: a `spawn`, `push` or `insert` past it ends the
  run `exhausted` ([E-Exhaust]), in both semantics alike
  (`Report.capacity_runs`, `exhausted`). Such runs are not compiled, since
  compiled code has no capacity. Over seeds 1 to 900, 2,796 of the 35,537
  runs with a capacity end `exhausted`; with them the campaign has 106,611
  runs, with no stuck run and no difference, 10,095 ending in a fault and
  1,390 with `terminate n`, and 385 and 1,640 of them depend on the ready
  task and the waiting operation. With the `run`s in named boundaries (RG12), the
  900 programs give 106,791 runs. Over seeds 1 to 10,000 (1 December, nine
  minutes) no run of 1,166,343 is stuck and none differs, and the checker
  accepts 9,973 programs (review, section 3). Since 1 December an `await`
  or a `run` whose outcome may be held ([T6], and no `&~` parameter) is
  captured in one of sixteen places, `x := capture await f(ō)` or
  `x := capture run f(ō)`, drawn from a source of randomness of its own
  (`Generator.captures`), and a decision on `outcome` takes it later
  (review RG14); 188 of the first 900 programs change, each with such a
  capture, and with them the 900 give 106,293 runs, and seeds 1 to 10,000
  give 1,166,127, none stuck and none different, 9,974 programs accepted. `generate::TASK_CONSTRUCTS` lists the 43 constructs;
  `v2/tests/harness.rs` runs 400 seeds in the two semantics, requires every
  construct of the four slices and every rule of section 6.12 of the
  core, `E-Run`, `E-Turn`, `E-Await`, `E-AwaitHost`, `E-Spawn`, `E-Next`,
  `E-Cancel`, `E-Done`, `E-MemberFault`, `E-Stop` and `E-Exhaust`, and asks the checker about seeds 1 to 31, 34, 50, 53, 102, 635, 1647 and 4088:
  each of them is refused where the generator is broken in one way on
  purpose (the comment of `the_checker_accepts_generated_programs_with_tasks`
  lists them). Over 900 seeds, with the loans of sets and the members that
  give borrows, `vn2 fuzz --slice 4` gives 71,074 runs with no stuck run and
  no difference, 6,983 of them ending in a fault and 944 with `terminate
  n`; the host cancelled the root of a run in 6,017 of them. Of the 900
  programs, 324 have a defined async control that borrows, 60 spawn one (22
  with an exclusive borrow), 52 await one and 101 run one (104 before RG12); 153 have one
  that gives a borrow, 30 spawn one, 31 have an `await next` on a set of
  one, 23 await one and 43 run one (44 before RG12). The checker accepts 895. Seeds 75, 148,
  161 and 848 reach the limit of [J6] on the count facts of sets, or take
  more than ten seconds there (RC34), and seed 376 reaches it by the splits
  of the theory check (RC35). Before the loans, the same command gave
  70,194 runs and 896 accepted, and with the loans but before the members
  that give borrows, 70,590 runs and 894 accepted. Found on the way: RG9, a
  defect of the generator of slice 3 (the loans of a borrow bound on some
  histories only were lost at the start of a body), RC35 and RG10. The generator's test of the care of a
  boundary around an `await` is needed by none of the 900 programs; a probe
  by hand shows that the checker refuses what it prevents. Since 30
  November `--native` gives the compiled program of slice 4 the host's
  choices of the oracle's run: `differential::compare` keeps the ready task
  and the waiting operation chosen at each turn and the first turn at which
  the host cancelled the root (`Outcome.turns`, `waiting`,
  `cancel_at_turn`), and `fuzz` passes them on in the `NativeRunSpec` as a
  script's `turns`, `waiting` and cancellation do. Over seeds 1 to 300,
  with the loans of sets and the members that give borrows, 40,164
  compiled runs of 263 programs end as the oracle's; 34 programs get a
  diagnostic of the backend for a construct it does not support yet, and
  none differs (review, section 3). Of those compiled runs, 40 are of runs
  whose observation depends on the ready task of a turn and 486 of runs
  that depend on the waiting operation.
- **The forms of phase 5 in generated programs (`generate::valid_breadth`,
  `v2/src/generate/valid/breadth.rs`, `vn2 fuzz --slice 5`, 3 December
  2026).** The generator of slice 4 with three of the forms of phase 5 that
  the corpus parser and interpreter use; programs of slices 1 to 4 are
  unchanged, text for text over 600 seeds of each. Every choice of a form
  comes from a random source of its own (`Generator.wide`), and slice 5
  takes the seeds of slice 4; its programs are others from the first
  statement on, since a statement of phase 5 is among the choices of each.
  A limit `τ.min` or `τ.max` is an atom of an integer expression, a
  constant for the fixed widths; `usize.max` lies between `2³² - 1` and
  `2⁶⁴ - 1`, so an operator takes it only where the result is a value on
  every target, as in `usize.max mod 9` ([A2]). No name of such a program
  is that of an integer type (`Generator::fresh` skips `i8`, `u16` and the
  like), since [E-Limit] reads `τ.max` as a limit only where no name `τ` is
  in scope. `d : Δ checked_add(a, b) ▸ sum {v} │ overflow` and the other
  three are a statement: the first alternative knows `v = a + b` or `v = a
  - b` of a sum or a difference, and the type alone of a product or a
  quotient, which is what the checker knows; `overflow` is taken to be
  reachable always, since the checker knows nothing there, and a divisor
  is known not to be zero ([P3]). A `usize` result whose interval passes
  32 bits is known only by its type, since no literal of `usize` bounds it
  on every target. `p = q` and `p ≠ q` compare two places of one type of
  data whose components compare ([C1]): a string, a struct or a variant,
  through a borrow name too, and two places where the type has two; the
  answer is unknown, so the comparison stands where a Boolean may be
  either. `generate::BREADTH_CONSTRUCTS` (10) and
  `Coverage::missing_breadth`; a comparison is counted in the typed
  program, by the type of its operands. Over seeds 1 to 900, `vn2 fuzz
  --slice 5 --seconds 10` gives 104,250 runs with no stuck run and no
  difference from the erased semantics, 9,400 of them ending in a fault,
  1,166 with `terminate n` and 2,363 `exhausted`, and reaches every
  construct listed for these generators. The checker accepts 899 programs.
  Seed 687 now checks (review RC40). Seed 39 reaches the two-million-step
  limit of [J6] on history feasibility, including on the checker preceding
  RC40 (`v2/tests/open/phase5_seed39.core`).

  With `--slice 5 --seed 1 --count 300 --seconds 10 --native`, the 299
  accepted programs give 70,632 native runs with the same observations as
  the oracle, including 1,724 exhausted runs. With `--count 40 --mutants`
  and the same seed and time limit, 2,262 of 16,247 mutants fail resolution.
  The checker rejects 3,411 (1,888 with a stuck run) and accepts 10,560
  whose sampled runs are never stuck. The remaining 14, all from seed 39,
  time out. These campaigns also report the original seed 39 refusal.

  On 4 December the generator gained an eleventh construct, a synchronous
  call to the enclosing control (section 16.28). Over the new seeds 1 to
  900, `vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10` accepts
  all 900 programs, reaches every listed construct and gives 109,950
  agreeing oracle and erased runs. Over the first 20 seeds with
  `--native`, 4,752 compiled runs agree, including 70 exhausted runs.

  On 7 December one program of slice 5 in four gained the conversions
  between integer types and the wrapping and saturating operators of
  phase 5 Numbers, with eight constructs more (section 16.42).
  On 8 December half of those gained floats, with eight constructs more
  (section 16.43). On 9 December one program in two gained changes to a
  copy of a map (section 16.45 and review RG17), and one in four
  conditional expressions, with one construct more (section 16.50). On
  the same day one in four gained closures, with nine constructs more
  (section 16.58).
- **Fuzzing (`fuzz`, `vn2 fuzz`).** `vn2 fuzz --seed N --count N` takes the
  program of each seed through the reader, the oracle and the erased
  semantics on entries that satisfy its precondition, and asks the checker.
  `--native` compiles each accepted program at `-O0` and `-O2`, for both
  widths of `usize`, and requires that every run ends as the oracle's did
  and with the same trace; a run that ends in a fault or with `terminate n`
  is compared as one that ends in an outcome. The runs of a program share a
  process, which has 60 seconds; where it fails, each run is compiled and
  run alone, and the finding names the runs that fail with the answers of
  their hosts. The harness counts the allocations of each run, and a run
  that ends with one live, or with more released than made, ends
  `undefined` and so differs from the oracle ([R4]); the report says how
  many allocations the compiled runs made. With
  `VN2_KEEP_IR=DIR` in the environment the text of every
  compiled module is kept in `DIR`. For slice 2 on 24 November 2026:
  300 programs, 23,432 runs of compiled programs with no difference, which
  make 26,768 allocations.
  `--mutants` tries every mutant too, where a
  mutant that the checker accepts must have no stuck run. A run of a mutant
  has 20,000 steps (`--mutant-fuel`), a tenth of the steps of a run of a
  program: a mutant that never ends uses all of them in every run. Each
  failure is a finding with its seed, and `--out DIR` writes the programs.
  The state on 23 November 2026: the reader, the two semantics, the checker
  and the compiled code have no finding over 300 seeds, in 11,728 runs in
  the oracle and 23,456 runs of compiled programs. The first run of the
  checker on these programs accepted 268, rejected 13, panicked on 16 and
  gave no answer within 20 seconds on 3; all 32 were defects of the decision
  procedure and of the declared interval of a multiple by a literal, and are
  repaired ([review](review.md), RC12, RC16). Of 5,403 mutants of the
  first 25 programs, `resolve` refuses 285, the checker rejects
  1,052 (a stuck run was found for 761 of them) and accepts
  4,066, none of which has a stuck run among those tried. With the kinds
  of 24 November these programs have 6,851 mutants: 832 refused, 1,068
  rejected (769 with a stuck run), 4,951 accepted; the report gives the
  counts for each kind, and the seven kinds of before have their numbers
  of before. For slice 2 (`--slice 2 --mutants`, 40 programs): 13,073
  mutants, 1,608 refused, 2,080 rejected (1,454 with a stuck run), 9,385
  accepted with no stuck run, and gives an answer in ten seconds on every one.
  These numbers are the same before and after the search was changed for
  review finding RC22. The time
  limit of the checker is of the clock. A check that reaches it ends
  (`counts::set_deadline`: the search asks for the time now and then, and
  so does the diagram package as a diagram grows); before 23 November it
  went on in its thread after the campaign had stopped waiting, and on a
  program of review finding RC22 it took 800 megabytes of memory in five
  seconds. On a machine under load, a campaign
  with a limit of four seconds reported four mutants as unanswered that the
  checker accepts in a third of a second; the numbers here are of a campaign
  with the limit of 20 seconds. `the_checker_accepts_generated_valid_programs`
  (`v2/tests/harness.rs`) holds the first part for 40 seeds.

**The audit of accepted mutants (2 December 2026).** The rate of the exit of
phase 3, as the author set it, asks that 100 accepted mutants of each slice,
drawn at random, be explained one by one (review, section 3). `vn2 audit
[--slice N] [--seeds N] [--count N] [--draw N] [--out DIR]` draws them
(`audit::sample`): a draw goes through the mutants of the campaign's
programs (seeds 1 to 25 of slice 1, 1 to 40 of the others) in a random
order, and keeps a mutant where `resolve` reads it and the checker accepts
it in ten seconds. Since 2 December 2026 the order is that of a key of each
mutant, drawn from the draw, the seed, the mutant's index and the text of
its program (`audit::order`): a change to the generator that changes some
programs changes only the mutants of those in the sample, and the last ones
that theirs put after its end, where before it moved every draw. It then
runs the mutant and the program on the same entries and hosts, at both
widths of `usize`, with 24 entries for each width, 8 hosts for each entry
and 200,000 steps of fuel (`audit::Effort`), and counts the runs whose end
or trace differ, and since 15 December 2026 those that end `done` or
`faulted` and leave another list behind their borrowed arguments than the
program's run (section 16.226). A stuck run of an accepted mutant is a gap and is
reported, not kept. It prints each kept mutant with its change and the
declaration it changes, and with `--out` writes the program and the mutant
as core text. `v2/tests/audit/sliceN.txt` explains each mutant of the draw
of slice N (`v2/tests/audit.rs`, which holds each line to the mutant it
names and to the mutants that the draw tried, as many as the head of the
file says it drew).

The audit convention of 4 December 2026 records the ordinary class with
storage available at the changed steps. It records separately any
distinguishing storage refusal under [E-Exhaust], including a request made
by only one program. The 4 December draw recorded 88 ordinarily equivalent and
12 ordinarily valid mutants, with 22 storage annotations. The interpolation
draw of 11 December records 93 and seven respectively, with 26 storage
annotations. Section 3 of the review gives the draw history. The draw itself compares ordinary executions.

## 9. The Rails surface reader and elaborator

`surface::elaborate` reads a program in the Rails surface syntax (or the plain
braced form of [G9]) and translates it into a `syntax::Program`, which
`resolve::resolve` then turns into the typed core. Every refusal names the
clause of [surface.md](surface.md) that excludes the text:

- **Layout ([Y1] to [Y10]).** Column-1 declarations and 4-space signature
  continuations ([Y1]); two-column rail segments `│ `, `║ `, `┆ ` and finished
  arm rails `  ` before `┆ ` ([Y2]); control rails `│ ` closed by `╵` ([Y3]);
  loop rails `║ ` ([Y4]); label junctions `╞═` on a control's rail and `╠═` on
  a loop's rail, never inside a `┆ ` block ([Y5]); tests `? e →` on one line or
  opening a `┆ ` block ([Y6]); vertical arms `├ ` and `└ ` with `│ ┆ ` and
  `  ┆ ` blocks, and horizontal arms `: a │ b` ([Y7]); content-indented
  statement continuations ([Y8]); blank rail lines and `┄` / `//` comments
  ([Y9]); prefix mismatch rejection ([Y10]).
- **Grammar and formatter ([G1] to [G10]).** Multi-line `■` contract entries
  ([G1]); `outcome` declarations, `…group` entries and single-name outcome
  contracts ([G2]); callee-first `■ auto` contract inference on private controls
  with group preservation and literal type agreement ([G3]); `↦ number` process
  exit statuses on outcome alternatives ([G4]); mask precedence and single-path
  `¬` ([G5]); first-line `⊢` loop invariants ([G6]); ASCII word spellings for
  all glyphs ([G7], [G8]); plain braced bodies, arms and `[mask]:` labels
  ([G9]); and `surface::format` (`vn2 format FILE... [--write | --check]`),
  which writes Rails, word-form and plain-form programs in canonical Rails glyph
  text with aligned vertical `→` arrows and aligned consecutive short labels
  while preserving elaborated core semantics and idempotence ([G10]).
- **Elaboration and warnings ([U1] to [U9], [U13] to [U18]).** Default and
  explicit (`name : Δ`) site names with collision checking ([U1]); path names
  from continuing arms, routes `→ name` and loop leaves `□ a`, and suppression
  on terminators and blocks ([U2]); qualified `site.alt` and unqualified path
  disjunctions with default-name ambiguity checking and route merging ([U3]);
  preceding-site scope checking ([U4]); two-path negation warnings ([U5],
  [U18]); statement elaboration under selection `σ`, including `? e → B`,
  Boolean decisions `Δ e` and single-outcome bare calls ([U6]); the
  acknowledgement rule for explicit and `…group` arms ([U7]); arm patterns
  `[~] name [: Type]`, patternless arms with hidden payload vars, and targets
  including `→ ■` ([U8]); loop alternatives collected from `□`,
  `{name, field: expr}` outputs, inner variable renaming for [W4], bare `□` and
  zero-`□` loops ([U9]); adapters `■ Δ` ([U13]); `forward` with group and
  entry matching ([U14]); exit arity checking ([U15]); impossible-arm warnings
  when the fact logic proves an alternative cannot happen and the arm is not `⊥`
  ([U16]); and unused-route warnings when a route `→ name` is never mentioned in
  a later label mask ([U17]).

`v2/tests/surface.rs`, `v2/tests/checker.rs` and `v2/tests/slice1_surface/*.rails`
test every one of the 33 surface clauses of slice 1 with both an accepting
program and a rejecting or warning (`//! reject` / `//! warn`) test.

Since 23 November 2026 `v2/tests/surface.rs` also holds the tests that close
the reader's findings of the [review](review.md) (RS2, RS4, RS7 to RS9,
RS11), with their programs in `v2/tests/format/` (comments through the
formatter, and the canonical text of `spend.rails`, whose second control is
in the plain form on purpose) and `v2/tests/loop_names/` (the renaming of
[U9]). One of them puts a comment at every position of every Rails file of
the suite and requires that the formatter keeps it.

## 10. The phase 3 checker, certificates and counterexamples

`check::check` judges a resolved `typed::Program` against every checking clause
of slice 1:

- **ROBDD histories and Boolean structure (`bdd`, [K1] to [K8]).** Each site
  alternative `d.a` and each canonical positive linear inequality atom
  `Σ aᵢ·uᵢ ≤ b` is a variable of one reduced ordered binary decision diagram.
  Selectors ([K1]), statement reachability `Rᵢ = Lᵢ ∧ gᵢ` ([K2]), live-history
  updates across dispositions, decisions and loops ([K3]), site implications
  and mutual exclusion ([K4]), test totality ([K5]), generic loop iterations
  with `L₁ = R_d` ([K6]), body coverage `Θ ⊨ ¬Lₙ₊₁` ([K7]) and exact loop-arm
  reachability `d.a ↔ R_{j₁} ∨ … ∨ R_{jₖ}` ([K8]) are formulas of that diagram.
- **Facts, SSA renaming and availability ([N1] to [N5], [C2], [O1], [O2], [O4],
  [O6], [F3]).** Entry parameter bounds and preconditions ([N1]), binding and
  assignment equalities with multiplexer collapse at joins ([N2]), `⊢`
  assumptions ([N3]), test, decision and loop outcome facts ([N4]), fresh
  logical versions on assignment and loop entry ([N5]), full decision
  acknowledgement ([C2]), definedness `D(x)` on histories for disjoint binding
  ([O1]), reads ([O2]), assignments ([O4]) and outer names across loops ([O6]),
  and effect inclusion on feasible histories with private-control effect
  inference in `surface::elaborate` ([F3]).
- **Fact logic `Th_Z` and obligations (`facts`, [S1] to [S6], [I1] to [I13],
  [A1], [A2], [A7] to [A9], [J1] to [J6], [P1] to [P8]).** Transparent function
  unfolding ([I8]), pure operation congruence `alt_f` and `pay_{f,a,i}` ([I10]),
  Boolean value terms ([I13]), fixed-width and `usize` ranges ([A1], [A2]),
  division and remainder by constants ([A7]) and terms ([A8]), four-corner
  product envelopes from declared intervals ([A9]), lazy CEGAR refinement over
  `Ω`, `Ψ` and `[J3]`, and the theory check of `lia`: equalities replaced,
  variables with a unit coefficient projected out, the simplex method over
  the rationals, a search for a model along the splits before each round
  of rounded sums, the Omega test, and behind it splits that take turns,
  with a proof as a tree of the steps of [V3] that is pruned to what its
  ends rely on. The Omega test has half of the steps that are left and
  starts from the rows as they were given; where it does not end, the
  splits have the other half. It changes variables in an
  equality without a unit coefficient, and for a variable that no side
  bounds with units it tries the sums of the bounds as they are, then the
  sums of the bounds tightened by the distance that the coefficients fix,
  and then one equality, a splinter, for each value within that distance.
  Its search has the shape of its proof: a split for each bound, with the
  splinters on one side and the tightened bound on the other. The refinement
  starts from the goal and the structure. A candidate that has a model is
  completed to one of every term (`facts/completion.rs`): a quotient, a
  remainder and a product are what their operands make them; a constructor
  term, a vector literal and a string literal are the number of their
  content, one number for one content; the terms that the candidate only
  says are equal, or in an order, get the numbers of their contents in
  that order; and a field, a length and a tag are those of the constructor
  term that has the number. Every premise and every instance that
  this model fails is conjoined before the next candidate is taken: a model
  that fails one fails several, and each would cost a candidate. A model
  that had one number for two contents failed an instance for every two
  constructor terms (review finding RC22). A node that the diagram grows
  by is a step of the limit of [J6].
  A model that fails nothing is the counterexample, and the goal and every premise are
  evaluated in it before it is shown ([M1]). The truth of a row in a model
  is worked out when a formula reads it. A query has three
  answers besides a fault of the procedure itself: proved, refuted with a
  model, and the counted limit of [J6], which is reported with the clause
  `J6` and is not a verdict. Checked obligations cover
  `⊢ φ` ([P1]), loop invariants at entry and `↑` ([P2]), function and control
  preconditions ([P3]), exit contract conditions `⇐ φₐ` ([P4]), arithmetic
  bounds and non-zero divisors ([P5]), unreachable `⊥` ([P6]), left-to-right
  and short-circuit `∧` / `∨` order ([P7]) and function bodies ([P8]).
- **Certificate kernel and counterexamples (`kernel`, [V1] to [V4],
  [M1] to [M6]).** For every yes the search returns a `Certificate`: the
  positions of the premises it used, the names of the instances
  (`terms::Instance`) and the lemmas with their proofs. The checker has
  `Kernel::validate` check it against the goal that the checker itself asked
  about (`kernel::Query`), and accepts only then ([V1]). The kernel reads the
  premises from the checker's lists, makes the formula of every instance
  itself, grants what rests on the type of a term only for a term that the
  checker wrote, validates the proof of every lemma, and conjoins all of it
  in a diagram of its own ([V2], [V3]). One kernel serves the queries of one
  body. `CheckedProgram` keeps the goal of every certificate and the solver
  of every body, and `CheckedProgram::revalidate` validates all of them again
  with a fresh kernel. `vn2 check FILE --certificates` writes all of them as
  a text, which is described below ([V5]). Every refuted obligation constructs
  an integer valuation and history witness verified against the query ([M1],
  [M2], [M6]), with nonlinear operator remarks ([M3]) and generic loop
  iteration notes ([M4]).

**The work of the search is measured by counts** (`counts`): queries,
candidates, theory checks and their rows, premises added, the nodes that
the diagrams came to hold, tableaus,
exchanges of the simplex method with the entries they write, splits, and
the theory checks that went on to the Omega test with the splinters it
tried. `vn2 check --counts` prints them, and `vn2 fuzz` prints their sum
over a campaign. A count is the same on every machine and
under every load, and by [J6] the same in every run: the checker keeps
names and terms in ordered tables, and a hash table is used only where
nothing reads its order (the tables of the diagram, the tables that give
a term or a row its number, and sets that are only asked whether they hold
a thing). The counts of 24 November 2026, for the
ten surface programs of the three slices: 553 queries, 568 candidates, 536
theory checks of 5,012 rows, 1,015 premises added, 23,301 nodes, and no
exchange. For the
data kernel of slice 2 (`v2/tests/kernels/slice2_data.rails`): 212 queries,
607 candidates, 490 theory checks of 16,239 rows, 95,568 nodes, 1,299
exchanges that write 35,514 entries, and 632 splits (before a model gave a
content one number: 915 candidates and 581 theory checks of 35,051 rows).
Over the 6,851 mutants of 25 generated programs: 1,323,287 queries,
1,664,289 candidates, 1,480,640 theory checks of 25,703,861 rows,
274,463,989 nodes, 264,489 exchanges that write 3,515,700 entries, and
84,201 splits. Six of these theory checks go on to the Omega test, with 24
splinters between them; before the test was asked ahead of the splits that
take turns, one did, and the exchanges wrote 7,881,928 entries. Over the
13,073 mutants of 40 programs of slice 2: 2,836,869 queries, 2,215,849
theory checks of 27,946,898 rows, 3,814,652 premises added, 453,442,725
nodes, and 8,743,177 exchanges that write 248,677,216 entries (before:
2,428,111 theory checks of 45,332,785 rows, 7,173,936 premises added, and
357,502,067 entries). The answers are the same, mutant for mutant.

`v2/tests/kernel.rs` tests the kernel's matcher: every instance of [A1],
[A2] and [A7] to [A9] that it grants is evaluated with the values that the
real operations give, on operands at the ends of every type and beyond them;
the kernel grants every instance that the search makes for terms of every
form; and it refuses eighteen names that name no instance, and the range of a
term that the checker did not write. Every instance of [A3] to [A6] is
evaluated with values of the oracle as well (section 12.4).

`v2/tests/checker.rs` tests every checking, fact-logic, certificate and
counterexample clause of slice 1 with accepting and rejecting programs, verifies
that the kernel refuses a certificate without its lemmas, its instances or its
facts, with a wrong step, with a name that is no instance, with a premise that
the checker did not state, and as the answer to another goal, checks
all four `.rails` programs in `v2/tests/slice1_surface/`, the template with
80 sets of numbers (over 1,000 kernel-validated certificates) and ten
generated programs, and verifies that every stuck mutant of four generated
programs, and every stuck mutant and every `DropInvariant` mutant of the
template, is rejected by `resolve` or `check::check`. Two tests hold the
search itself: a program that is checked a second time, on another thread,
gives the same certificate text and the same counts (30 programs with 2,136
certificates: the surface programs, the data kernel, four generated
programs, and the expansion of each); and the data kernel, its expansion,
and a program whose exit condition rests on remainders and a product
(`v2/tests/kernels/remainders_and_products.core`) are checked within a
stated number of theory checks and of entries written. The last is a mutant
that a campaign found: it is valid, one of its candidates has rows that
the splits do not decide, and its answer was the limit of [J6] until the
Omega test refuted that candidate. A precondition on the difference of two
parameters, which bounds neither, holds the Omega test in the checker: the
splits do not end on it, the answer was the limit of [J6], and it is now a
proof with sixteen splinters that validates from the certificate text.
Five programs of the generator of slice 2 on which the checker gave no
answer, or one after a minute (review finding RC22), are in
`v2/tests/kernels/` too: four are checked within a stated number of theory
checks, of premises and of nodes of diagrams, and the fifth, in which a
candidate without a model kept the splits, within a stated number of
entries. A body of sixteen tests has no answer with sixty steps, though
its questions take fewer candidates, tableaus, exchanges and splits than
that: the nodes of its diagram are steps. The
same test holds the limit that remains: a wedge between two lines with
coefficients of a million has no integer point and about a million
splinters, and its answer is the limit of [J6], after 283,119 splinters
and 0.7 seconds with the two million steps of a query.

The tests of `v2/src/lia.rs` compare the theory check with a search of
every point on 3,000 sets of rows in a box. Those of `v2/src/lia/omega.rs`
do the same for the Omega test alone, on 3,000 sets of rows in a box, on
1,500 in which each variable is a sum of two terms and none has a bound,
and on 1,500 pairs of thin bands, many of which have rational solutions and
no integer one; the kernel validates every proof, and every model is
evaluated.

### The certificate text ([V5])

`vn2 check FILE... --certificates` prints the certificates of the files as
one text, and `vn2 validate TEXT...` reads such texts and validates every
certificate in them. A text holds each query as well as what the search
found for it ([V2]). What reads it therefore needs neither the program nor
the checker: `certificate::read` makes the tables, the goals and the premises
from the text alone, in a diagram of its own, and `Body::validate` gives them
to a kernel. The reader uses the integers, the diagram and the data of
`terms`, and nothing of the search. That the queries are the ones the program
gives rise to is outside the text, as it is outside the kernel ([V4]).

A text is lines. An empty line says nothing, and neither does a line that
begins with `#`. A line is words with spaces between them. Each of `{`, `}`,
`[` and `]` is a word by itself. A string is in double quotes, with the
escapes `\"`, `\\`, `\n`, `\r`, `\t` and `\u{…}` (hexadecimal). The first
line is `villanelle certificates 1`. Bodies follow, one for each body of the
program that had a question. A body is the line `body`, its tables in the
order of this list, its questions, and the line `end`:

| Line | States |
| --- | --- |
| `history hK "site" "alternative"` | History atom `K`: the site took the alternative. Numbered from 0, in order |
| `term uK written FORM`, `term uK added FORM` | Term `K`, numbered from 0, in order. `written`: the checker wrote the term. `added`: the search added it, as a term that an instance speaks of |
| `row aK {FORM} <= B` | Row `K`, numbered from 0, in order: the linear form is at most the integer `B` |
| `arity S N` | Struct `S` has `N` fields |
| `node nK V nL nH` | Formula `K`: formula `H` if `V` holds, and formula `L` if not. `V` is a history atom `hK` or a row `aK`. `n0` is false and `n1` is true. A formula is stated before it is named |
| `question "control" LINE "clause"` | A question: what the clause asked at that line of the control |
| `goal nK` | The goal of the question, negated. It comes first |
| `structure nK`, `fact nK` | A premise: a formula of `Ω`, a fact of `Ψ` |
| `instance NAME` | An instance of the theory ([J3]), by its name |
| `lemma LITERALS` | A theory lemma: the literals do not hold together. A literal is a row `aK`, or `!aK` for its negation. The proof follows, a step a line |

The tables of a body are as they stood at the end of the body, and all its
questions share them. A linear form is `{c k*uI …}`: the constant, which is
left out when it is zero, and each term with its integer coefficient. The
form of a row and of a split has no constant.

The forms of a term ([S6]) are these. A term stands for one integer: a value
of another sort is counted by one ([J1]).

| Form | Term |
| --- | --- |
| `var "name" TYPE RANGE` | A logical name. `TYPE` is an integer type or `none`. `RANGE` is `ranged` when [A1] gives the name the range of its type, and `free` when it does not |
| `usize-max` | `usize.max` ([A2]) |
| `div-const {t} k` | `t ÷ k` for a literal `k ≥ 1` ([A7]) |
| `div {s} {t}`, `rem {s} {t}` | `div(s, t)` and `rem(s, t)` ([A8]) |
| `mul {s} {t} a A b B` | `mul(s, t)`, with the declared interval `[a, A]` of `s` and `[b, B]` of `t` ([A9]). A bound that is not known is `none` |
| `pure-alt F [ARGUMENTS]` | `alt_F(t̄)`, the alternative that the pure operation `F` takes ([I10]) |
| `pure-pay F A I [ARGUMENTS]` | `pay_{F, A, I}(t̄)`, field `I` of the payload of its alternative `A` |
| `parameter-call P [ARGUMENTS]` | `x(t̄)`, a call of the function parameter at index `P` of the control checked ([I8]) |
| `parameter-alt P [ARGUMENTS]` | `alt_x(t̄)`, the alternative of a decision on the control parameter at index `P` ([I10]) |
| `parameter-pay P A I [ARGUMENTS]` | `pay_x.A.I(t̄)`, field `I` of the payload of its alternative `A` |
| `len {t}` | `len(t)` ([A3]) |
| `str "text"` | A string literal |
| `empty-map "key" "value"` | `∅`, with the types of its keys and of its values. A literal is a term of its type |
| `vec "element" [ITEMS]` | A vector literal, with the type of its elements |
| `struct S [ARGUMENTS]` | The constructor term `S {t̄}` ([A4]) |
| `field {t} S I TYPE KIND RANGE` | `t.xᵢ`, field `I` of struct `S`. `KIND` is `bool` or `other`; `TYPE` and `RANGE` are as for `var` |
| `ctor V C N [ARGUMENTS]` | Constructor `C` of the `N` constructors of variant `V`, applied ([A5]) |
| `tag {t} V N` | The number of the constructor of `t`, a value of variant `V` |
| `index {t} {i} TYPE KIND RANGE` | `t[i]` ([A6]) |
| `update {t} {i} {e}` | `t[i ↦ e]` ([A6]) |
| `trim {t}` | `trim(t)` ([S5]) |

An instance is named, and the kernel makes its formula ([V2]):

| Name | The instance |
| --- | --- |
| `term uK` | What the theory says of term `K` by itself. For a `ranged` name, field or element that the checker wrote: the range of its type, or `0 ≤ u ≤ 1` for `bool` ([A1]); a field or an element of a constructor term, a literal or an update term has none. For `usize-max`: `2³² - 1 ≤ u ≤ 2⁶⁴ - 1` ([A2]). For `len`: `0 ≤ u ≤ usize.max`. For a vector literal and `∅`: the length ([A3]). For a `ctor` that the checker wrote: `tag(u) = C`. For a `tag` that the checker wrote, or whose value is such a `ctor`: `0 ≤ u ≤ N - 1` ([A5]). For an `update`: `len(u) = len(t)`, and `0 ≤ i < len(t)` implies `u[i] = e` ([A6]). For `div-const`, `div` and `rem`: the bounds of [A7] and [A8]. For a `mul` that the checker wrote: those planes of [A9] whose two bounds are known |
| `pair uI uJ` | What it says of two terms together. For two applications of one symbol: equal arguments imply equal results ([S5]); for two applications of one constructor, the converse too ([A4], [A5]). For two different string literals and for two different constructors of one variant: the terms are not equal ([A3], [A5]). For a field term and a constructor term of its struct: if the value of the field term is the constructor term, the field is the argument ([A4]) |
| `frame uU uE uO` | For the update term `U` = `t[i ↦ e]`, its element `E` = `U[j]` and the element `O` = `t[j]`: `j ≠ i` implies `E = O` ([A6]) |
| `extension S uL [FIELDS] uR [FIELDS]` | For two values of struct `S`: equal fields imply equal values ([A4]). A side is a constructor term, with no field listed, or another term with the field term of each of its fields, in order, each written by the checker |

The formula of an instance is over the rows of the table. Each comparison in
it is brought to the canonical form of a row (step 2 of the reference
procedure: the coefficients divided by their common factor and the bound
rounded down, with the first coefficient positive; a comparison whose first
coefficient is negative is the negation of the row of its complement). An
instance is refused when the table lacks a row or a term that it needs.

A proof ([V3]) refutes the literals of its lemma. Its steps and its end are
these lines:

| Line | Step |
| --- | --- |
| `literal I` | The row of literal `I` of the lemma, counted from 0: the row `e ≤ b` of `aK`, or for `!aK` its complement `-e ≤ -b - 1` |
| `combine M*pR …` | The sum of rows of the path, each with a positive integer multiplier |
| `round pR D` | From row `R`, whose coefficients the integer `D ≥ 1` divides: the coefficients divided by `D`, and the bound divided by `D` and rounded down |
| `close pR` | The end of a branch: row `R` is `0 ≤ b` with `b < 0` |
| `split {FORM} <= B` | The end of a branch in two. The proof of the first follows, with the row `FORM ≤ B` more, and then the proof of the second, with the row `FORM ≥ B + 1` |

`pR` is a position on the path from the root of the proof, counted from 0.
Every step adds its row to the path, and so does a split, for each of its two
branches. A branch sees the rows of the branches above it and its own. The
reader takes a proof in which at most 256 splits nest, which is as deep as
the search goes.

For a question the kernel validates the proof of every lemma, makes the
formula of every instance, and requires that these have no case in common:
the goal, the premises, the instances, and for each lemma the statement that
its literals do not all hold. This text states that no `x` of type `u8` is
greater than 300, and was written by hand:

```text
villanelle certificates 1
body
term u0 written usize-max
term u1 written var "x" u8 ranged
row a0 {1*u1} <= -1
row a1 {1*u1} <= 255
row a2 {1*u1} <= 300
node n2 a2 n1 n0
question "by hand" 1 "N2"
goal n2
instance term u1
lemma a1 !a2
 literal 0
 literal 1
 combine 1*p0 1*p1
 close p2
end
```

`v2/tests/certificate.rs` tests the text. The text of every surface program
of slices 1 to 3 and of twelve generated programs is read back: the tables
are those of the check, every goal and premise is the same formula, every
certificate is the same, and the kernel validates all of them from the text.
The text above validates, and is refused with the bound 200, without its
lemma, and with `x` as a term that the search added. A text of the checker
is refused after each of eight changes: a question without its facts, with
another goal, with a row whose bound was raised, with a term marked as
added, with an instance that is none, with a proof that closes on a row
that is no contradiction, with a proof that has no end, and with the
literals of a lemma negated. The reader refuses thirty-four texts that are
not well formed. A proof in which 256 splits nest is read and validated, and
one with 257 is refused. Names and literals with quotes, line breaks and
brackets in them are read as they were written.

The reader and the kernel are one crate, by one hand. A second checker that
another hand writes from this description is not there.

## 11. Call expansion (Theorem 4) and the phase 4 typed LLVM IR backend

- **Call expansion (`expand`, `vn2 expand FILE`, Theorem 4 of [core.md](core.md)
  section 8).** `expand::expand` replaces every decision on a defined control in
  place by the callee's body with fresh names and sites, binding the callee's
  parameters to the call arguments, preserving the callee's precondition (`⊢ φ`)
  and exit conditions (`⇐ φₐ`) as `[P1]` obligations, lifting any `■` (`Exit`)
  inside a loop of the callee out of the loop through a fresh `□` (`Leave`)
  alternative, binding the caller's arm variables at each exit of the callee,
  and substituting the disjunction of the callee's exit histories for each atom
  `d.a` in the rest of the caller's body. Every expanded program re-parses,
  resolves, passes `check::check` with kernel-validated certificates, and yields
  the same observations in the oracle, the erased interpreter and native code.
  Since 2 December 2026 (finding RB8 of the [review](review.md)):
  - Every name, site and loop that an expansion makes begins with a stem that
    begins no word of the program: `_exp`, with `_` added until no word begins
    with it. A call or a lifted exit takes the next number, so its names are
    the stem, the number, then `_` and the callee's name, or a letter for the
    names the call adds (`t` a temporary, `o` and `l` the snapshots of
    `old(p)` and `len(old(p))`, `e`, `v` and `u` the alternative and the names
    of an exit lifted out of a loop). No two are equal, and none is a name of
    the program, which before could meet one ([O1]): a parameter called
    `_exp0_x` was bound a second time.
  - Three kinds of decision are kept as they are, and `expand::expansion`
    names each one with its reason (`Expansion.kept`; `vn2 expand` writes
    them as comments at the top of its output). A decision on a control that
    reaches itself through decisions: no number of expansions removes it, and
    before, the body was put in place once more in each round, as many rounds
    as the program has controls, so that a program of nine controls gave no
    answer in a minute. A decision on a control with an exit inside a
    boundary: the caller's continuation cannot stand inside the callee's
    boundary, where its faults would reach the callee's contingency. A
    decision in an `async` control on a control whose body holds `run`
    ([W10], Theorem 4).
  - An operand of the body put in place that moves an exclusive borrow
    parameter of the callee is a reborrow of it. A run does not tell the two
    apart, and the obligation of an exit condition reads the parameter after
    the body, as [E-Exit] reads it at completion; before, it read a moved
    name ([O2]).

  Tests: `v2/tests/expansion.rs`.
- **Typed LLVM IR and C ABI emission (`codegen`, `vn2 emit-llvm FILE`, `vn2
  emit-c FILE`, [core.md](core.md) section 9, `[R1]` to `[R3]`).**
  - **[R1]** Every variable slot is a native scalar `alloca` (`i1`, `i8`, `i16`,
    `i32`, `i64`, with `usize` lowered to `i32` or `i64` according to
    `--usize 32|64`), promoted to SSA registers by LLVM's `mem2reg`. There are
    no dynamic value tags, no moved marks and no runtime frame tables.
  - **[R2]** `⊢` obligations, loop invariants, preconditions, exit conditions
    `⇐` and effect allowances emit zero instructions. Arithmetic compiles to
    direct machine operations (`add`, `sub`, `mul`, `udiv`/`sdiv`,
    `urem`/`srem`), short-circuit `∧`/`∨` to conditional branches, and functions
    to `alwaysinline fastcc` helpers. `⊥` (`Impossible`) and decision switch arms
    guarded by `site.alt ▷ ⊥` emit `unreachable`, so LLVM's optimizer deletes
    impossible branches (in `spend.rails`, `checked_sub.underflow → ⊥` is folded
    into `unreachable` with zero history bits allocated for `checked_sub`).
  - **[R3]** Only `(site, alternative)` atoms mentioned in non-erased selectors
    allocate an `i1` history bit. Entering a loop clears only the bits of sites
    belonging to that loop body.
  - **Typed C ABI.** Each `extern` control is declared as `i32 @vn2_ext_<name>`
    and each defined control exports `i32 @vn2_call_<name>`, returning the
    0-based alternative index in `i32` and writing payload fields through typed
    output pointers. `codegen::emit_c_header` emits the matching C header with
    `#define VN2_<CONTROL>_<ALT>` constants and prototypes.
- **Differential native verification and paired Rust benchmark
  (`v2/tests/backend.rs`).** `codegen::run_native_batch` compiles programs with
  `clang -x ir` at both `-O0` and `-O2` (original and Theorem-4-expanded) and
  verifies agreement on outcomes and event traces against `oracle::run` and
  `erased::run` across all `.rails` programs, the template with eight sets of
  numbers and six generated programs (32-bit and 64-bit `usize`); the
  expansion of each passes the checker and ends in the oracle as the program
  does. `vn2 fuzz --native` does the same for the program of any seed
  (section 8). In paired hot-loop measurements on Apple M2
  (`clang -x ir -O3` vs `rustc -C opt-level=3`, 5,000,000 iterations of composed
  Euclidean `gcd`, `spend_step` with `over → ⊥` erased, and modular accumulation,
  measured separately from launch and output with `clock_gettime`), compiled v2
  runs in **12.99 ms** against optimized Rust in **13.11 ms** (**0.991×** of
  optimized Rust), with identical checksum (`432,500,000`). The kernel is
  written inside the test and is scalar code, which allocates nothing by
  construction; allocations were not measured, and the test asserts nothing
  about the ratio. This is not the measurement of the phase 4 exit, which is
  every kernel under `experiments/` for time, allocations and peak memory
  ([review](review.md), RB6).

## 12. Slice 2 Phase 2: Data, Resources, Captured Outcomes, Faults, and Boundaries

Slice 2 Phase 2 extends the core syntax (`syntax.rs`, `text.rs`), resolver
(`typed.rs`, `resolve.rs`), instrumented oracle (`oracle.rs`), erased semantics
(`erased.rs`), differential harness (`differential.rs`, `script.rs`, `host.rs`),
and Rails surface reader, elaborator, and formatter (`surface.rs`):

- **Types and usage kinds (`[T1]`–`[T6]`, `[W5a]`, `[W6]`–`[W8]`).** Adds
  `string`, `[pub] [copy] struct`, `[pub] [copy] variant`, `[τ]` (`vector<τ>`),
  `κ ⇀ υ` (`map<κ, υ>`), `extern resource R [on fault release]`, `outcome⟨O⟩`,
  and `&τ` / `&~τ` parameter and operand modes. `resolve.rs` checks type-cycle
  rejection (`[T1]`), `copy` kind propagation (`[T1]`/`[G4b]`), function
  must-parameter prohibition (`[W5a]`), borrow nesting (`[W6]`/`[T6]`),
  `old(y)` on `&~` parameters (`[W7]`), and non-borrow assignment (`[W8]`).
- **Instrumented semantics (`oracle.rs`).** Implements `Slot::{Available,
  Moved}`, move-on-consume (`[E-Var]`, `X2 E-Var`), partial-move rejection
  (`X2 E-Field`, `X2 E-Index`), bounds checking (`X7 E-Index`),
  non-lending-before-lending operand order (`[E-Operands]`) with `&~`
  writebacks, temporary obligation check (`X5 E-Temp`), struct unpacking
  (`[E-Unpack]`), place assignment (`[E-Assign]`, `X2`/`X5`), captured outcomes
  (`[E-Capture]`, `[E-Outcome]`), resource open/close lifecycle
  (`[E-Resource]`), scope obligation check (`X5 E-Scope`), faults and unwinding
  (`[E-Fault]` / `X8 E-Fault`, `[E-Unwind]` / `X8 E-Unwind`, `[E-Root]`),
  lexical boundaries (`[E-Boundary]`, `[E-Contingency]` with `recover ↑ ℓ`,
  `escalate`, `terminate`), named boundaries (`[E-Supervise]`, `X2
  E-Supervise`), and all eight built-in operations (`push`, `pop`, `take`,
  `get`, `insert`, `remove`, `entry_at`, `emit`).
- **Erased semantics (`erased.rs`, `[R4]`, `[R5]`).** Computes static
  availability formulas `avail_at[body][pc][var] = D(var) ∧ ¬M(var)` as
  history-bit selectors during planning (`plan()`) with zero runtime moved
  flags, and releases `on fault release` resources during fault unwinding using
  those selectors alone. Since 23 November 2026 (review finding RO5) the
  formulas of a body take what the bodies inside it do to its names: after a
  boundary a name is as the work left it at its end, and after a loop as the
  `□` that ended the loop left it; on a history on which the boundary or
  the loop did not run, as it was before (RB12: the atom of the boundary's
  alternative, or none of the bits of the loop's `□`, says so). For the
  second the interpreter keeps one
  more bit of the history for each `□` of a loop that leaves some name
  otherwise than the loop found it; [O6](b) makes the `□` of one alternative
  agree, so in a checked program such a bit says no more than the atom of
  the alternative, and the interpreter is spared deciding which of the three
  answers of [O6](b) holds. A contingency finds the names around its
  boundary as the statement of the work that faulted left them ([F5]): the
  layout keeps a bit for each statement of the work that may fault and
  leaves some such name otherwise than the boundary found it, the fault sets
  it, and the formulas of the contingency are written over these bits. So
  the formulas of a statement cover the names of every body around it, and
  a fault or a terminator ends each scope by the formulas of the statement
  at which it occurred ([R3] and [R4] of the core, which say so since that
  day). `erased::layout` is this layout and the backend takes it from there
  (RB1): the interpreter runs the formulas that compiled code evaluates. A
  fault at a statement where the layout expects none ends the run as
  undefined. Differential tests verify exact outcome and trace
  agreement (including `conn.release(...)` events and `faulted "..."` ends)
  between `oracle` and `erased`.
- **Rails surface & formatter (`surface.rs`).** Adds layout (`[Y12]`),
  grammar (`[G4a]`, `[G4b]`, `[G7a]`, `[G12]`, `[G8]`/`[G9]` plain and ASCII
  forms), elaboration (`[U6]` variant & captured-outcome decisions, `[U10]`
  `∀ x ∈ p`, `[U11]` move marks `▾` and `~` borrows, `[U12]` method form with
  module-control rejection, `[U14]` `■ ▾x`), and canonical Rails formatting
  (`[G10]`).
- **Conformance suite (`v2/tests/slice2.rs`, `tests/slice2/*.core`,
  `tests/slice2_surface/*.rails`).** 37 core files (13 before section 12.1) and 4 canonical Rails files
  (including `show_file_resource.rails` from section 2 of `surface.md`) with
  accepting, rejecting, stuck-state, core round-trip, formatter idempotence,
  and oracle-vs-erased differential checks.

### 12.1 Fault boundaries, as requalified on 23 November 2026

The rules of fault boundaries were wrong in three ways (review findings RO1,
RO3, RO4). They now follow sections 6.9 and 7.7 of the core, which say since
that day how each end of a contingency runs.

- **What `resolve` refuses.** The requirements of form of [F5] and [F6]. In
  a contingency there is no `■`, no boundary, no `supervise`, and `↑` and `□`
  only of a loop of the contingency itself. The contingency of a lexical
  boundary mentions the names it retains, the message and its own: a name or
  a site of the body around it is not found (`C1`, `W2`). `terminate`
  without a status ends a body of a named boundary and occurs nowhere else.
  `terminate n` occurs in the contingency of a boundary of a control that is
  inside no other boundary, with a literal from 0 to 255, and a control that
  holds one is invoked by nothing. `recover ↑ ℓ` names a loop around its
  boundary, and the body of the boundary does not mention a parameter of
  that loop. `□` in the body of a boundary leaves the loop around the
  boundary; its operands are built where the statement stands, where the
  names of that body are in scope.
- **Unwinding** is one function, `unwind`. The scopes of the current
  activation end innermost first. The scope of a lexical boundary starts its
  contingency; the body of a named boundary starts its own when only its
  scope is left; an activation with no scope left is popped, and the caller
  permits `faults` or has a boundary around the waiting statement. The
  erased interpreter has the same order, and moves the frame around a
  boundary past the boundary statement when a fault leaves the contingency,
  so that what the boundary had taken is not released a second time.
- **The ends of a contingency.** `recover ↑ ℓ` reads the parameters of the
  loop as operands, ends the scopes up to the loop by [E-Scope] and enters
  it again; no copy of the parameters is kept. `escalate` finds the message
  of the innermost contingency, from inside a loop as well. `terminate n`
  ends every scope of the entry activation by [E-Scope] and gives the end
  `terminated n`; `terminate` ends the scopes of a body of a named boundary
  and lets the supervising control go on.
- **The backend** follows: it kept a copy of the parameters of a restarted
  loop, taken when the loop was first entered, and restored it at `recover`.
  The parameters now stay in their slots. The driver prints `terminated n`.
- **Conformance.** `lexical_boundaries.core` (12 runs that end, each also
  compiled and compared at `-O0` and `-O2` in
  `slice_two_core_programs_agree_natively`), `lexical_boundaries_stuck.core`
  (12 stuck runs: X1, X2, X5, X7 and X8 in the ways a boundary can reach
  them), 22 files `reject_*.core` for the requirements of form, and seven
  more runs of named boundaries in `faults_and_boundaries.core`. The suite
  of slice 2 has 37 files and 64 runs.

### 12.2 Hosts, built-in operations and exit conditions, as requalified on 23 November 2026

Five further findings of the review are closed (RO2, RO6, RO8, RO9, RO10).
Three of them are about borrows and have their tests with slice 3.

- **The condition of an exit** ([E-Exit], RO2). An activation keeps, for
  each parameter that is or holds a borrow, the borrow as it was passed, and
  the condition of an alternative reads the value at completion through it.
  The oracle read the parameter's slot, which is empty when the body passed
  the borrow on, and then took the value at entry: a true condition was
  stuck and a false one passed. `tests/slice3/exit_conditions.core`.
- **Borrows from a host** ([E-Extern], [E-Host], RO6): section 5.
  `tests/slice3/host_borrows.core` has 11 runs that end and 10 violations,
  and `the_seeded_host_answers_borrowed_payloads_with_places_within_its_arguments`
  (`tests/slice3.rs`) runs its controls under 60 seeds in both semantics.
  The native driver of the backend answered a borrowed payload with a
  value in a cell of its own, which is no place within an argument, until
  24 November (section 17.1).
- **Pure operations** ([I10], RO8): a resource inside a struct or a variant
  of the payload makes an extern control impure, so two calls may give two
  resources. `tests/slice2/pure_operations.core`, with the violation of a
  pure control that answers in two ways.
- **Built-in operations** (RO9, RO10). Their contracts are those of the
  corpus prelude, which the core now names. The collection of `push`, `pop`,
  `insert` and `remove` is `&~p` or a name of type `&~`, which passes the
  borrow itself and is moved by it; a value or `&p` is refused by `C1`. The
  map of `get` and `entry_at`, the key of `get` and `remove` and the text of
  `emit` are operands for a `&` parameter: `&p` or a name of that type;
  `&~p` is refused, and since 24 November a value too (RO14: bind it to a
  name first, as the surface does). Four files
  `tests/slice2/reject_c1_*.core` hold the refusals, and
  `tests/slice3/builtin_operands.core` the runs, with example 6.3 of the
  reference model, whose `insert` gives back the value it replaced.

### 12.3 The rules of the data, as requalified on 24 November 2026

Every rule that the data of slice 2 applies has a file of its own in
`tests/slice2`, as the rules of slice 1 have: the runs that apply the
rule, and a run for each way of being stuck by it. A comment over each
control says which sentence of the rule it holds.

| File | Rule | Stuck states it reaches |
| --- | --- | --- |
| `e_var.core` | [E-Var]: a read leaves the slot, a consumed name of kind `copy` stays, any other moves | `X2 E-Var` for a read, a move, a borrow, a formula, a base of a field, a payload name of another alternative, a second round of a loop, a second payload field and a loop parameter |
| `e_field_index.core` | [E-Field], [E-Index], and a term of a formula that indexes out of range | `X2 E-Field`, `X2 E-Index`, `X7 E-Index` (read, borrowed, assigned, in a base), `X7 E-Arith`, `X2 E-Var` |
| `e_build.core` | [E-Build]: the constructors, `∅`, `clone` | `X2 E-Var` (a field or an element consumed twice), `X7 E-Index` |
| `e_temp.core` | [E-Temp] | `X5 E-Temp` with a resource and with a captured outcome |
| `e_bind_unpack.core` | [E-Bind], [E-Unpack] | `X3 E-Bind` by an unpack, by a payload name and after a move; `X2 E-Var`; `X5 E-Scope` |
| `e_assign.core` | [E-Assign] | `X2 E-Assign`, `X2 E-Var` (a component of a moved or unbound root), `X5 E-Assign` (a name, a field, an element, an owner, a captured outcome), `X7 E-Index`, `X7 E-Arith` |
| `e_operands.core` | [E-Operands] | `X2 E-Var` |
| `e_outcome.core` | [E-Capture], [E-Outcome] | `X2 E-Var`, `X5 E-Scope`, `X7 E-Call` |
| `e_resource_scope.core` | [E-Resource], [E-Scope] | `X5 E-Scope` in a name, a parameter, a struct, a vector, a variant, a map, and at `↑` and `□` |
| `e_unwind_values.core` | [E-Unwind] through a value ([T3]) | `X8 E-Unwind` in a name, a struct, a vector, a variant, a map and a captured outcome |
| `checked_release_order.core` | [E-Unwind]: the order of release | none; the checker accepts it and it runs in compiled code |
| `op_vectors.core`, `op_maps.core`, `op_text.core` | The built-in operations, every alternative of each, and `trim` | `X2 E-Var`, `X9 E-Effect` |

38 more files `reject_*.core` hold a refusal of the reader each: the kinds
([T1], [T6]), the forms of types ([W4] to [W8]), the typing of
constructors, fields, indexes, unpacks, assignments and built-in operands
([C1], [C2], [C4]) and the move mark on a read ([O3]). The test
`slice_two_core_conforms_and_matches_erased` asks that 20 rules are
applied, 18 stuck labels reached and 15 clauses of refusal met; the suite
of slice 2 has 100 files and 358 runs, 236 of them compared with the
erased semantics. One of the files and 58 of the runs are those of section
12.4, with the label `X7 E-Oblige`. The oracle counts an application of
[E-Temp] now.

What the files found:

- **The order of release** (RO12). `Machine::unwind_scope_with_clause`
  visited the slots of a scope in the reverse of the order in which the
  run had bound them. It visits them by the ids of their names now, which
  `resolve` gives in the order in which the text of a body first binds
  them; [E-Unwind] of the core states that order.
- **A component of a moved root** is `X2 E-Var`, and [E-Assign] of the
  core says that the root is looked up.
- **An outcome type that names a control** was refused in a declaration
  and in a signature before the control (RO13). Since 1 December 2026
  `resolve` registers the outcome type of every control before it
  resolves any declared type, and refuses `outcome⟨f⟩` by [T6] where a
  payload of `f` holds a borrow or a view. `outcome_types.core` runs a
  struct and a variant that hold a captured outcome. The check for a type
  that contains itself follows outcome types ([T1]).

The checker is held against the same files control by control.
`check::check_each` gives the verdict on every defined control of a
program, each checked against the signatures of the others, and
`script::Report::stuck_in` the controls in which a run was stuck.
`the_rule_files_of_the_data_are_rejected_exactly_where_a_run_is_stuck`
(`tests/checker_slice2.rs`) asks that the two agree: of the 124 controls
of the fourteen files the checker refuses the 62 in which a run is stuck
and accepts 59. The other three are in a table of the test with the
reason: an empty vector of resources holds no obligation and its type has
kind `must` ([O5]); an empty vector of locks is destroyed under a fault
and its type is not fault-releasable ([F2]); and an effect is stuck in the
control that has it, where the control that does not allow it is its
caller ([F3]).

A counterexample gives no number for a name of a data type (RC25): the
model of the search has one for every term, and it is no value of the
name. `Solver::counterexample` leaves such a name out and gives its
length where the model has one.

### 12.4 The axioms of the data, held against real values on 24 November 2026

Soundness needs that every instance of the theory is true of real values
(section 6 of the [fact logic](facts.md)). For [A1], [A2] and [A7] to [A9]
`tests/kernel.rs` has held that since the kernel makes the instances. For
[A3] to [A6], and for [S5] on a field, an element, a length, a write and
`trim`, three tests of the same file hold it now.

- `the_instances_of_the_data_axioms_hold_for_real_values` writes terms as
  the checker writes them, in 200 worlds drawn at random: names of sixteen
  types (integers, `bool`, `string`, two structs, a variant, six vector
  types, two map types) that hold values of the oracle, and over them
  fields, elements, lengths, constructor terms, literals, writes of an
  element, the names that a decision gives the fields of a variant value,
  and names bound to the value of a term. A term has the value that the
  oracle's operation gives. An element out of range is the oracle's value
  for the type ([E-Formula]), and a write out of range leaves the vector
  as it was. Every term then gets a number: its value for an integer, zero
  or one for a truth value, and for any other value a number that no other
  value has, of its type or of another. Every instance that the search
  makes is granted by the kernel and true for these numbers. The test
  counts the instances of each part of the theory, and where an instance
  has a condition it counts those whose condition holds.
- `a_wrong_value_makes_the_instance_of_its_axiom_false` gives one term a
  number that is not that of its real value, sixteen times: a literal of
  two elements with the length three, `∅` with an entry, a length below
  zero and one above `usize.max`, two string literals that are one value,
  a field that is not the argument, constructor terms with different
  arguments that are one value and with equal arguments that are two, two
  values with equal fields that differ, a constructor term of another
  constructor, terms of two constructors that are one value, a value of
  no constructor, a write that changes the length, a written element that
  is not what was written, and a write that changes another element. Each
  time the instance of the axiom is false. Four more numbers are wrong
  where the condition of the instance does not hold, and the instance
  stays true.
- `a_literal_at_two_types_is_two_terms`: `[]` at six types, `∅` at two,
  and `[1, 0]` beside `[true, false]`. Before this test the crate had one
  term for each of the three, and a value of one type had the number of a
  value of another.

`tests/slice2/facts_data.core` has the same axioms as statements of a
program, and the oracle says what is true: an obligation `⊢ φ` that a run
finds false is stuck ([E-Oblige]). Each axiom is there as a statement that
every run finds true, with a statement beside it that some run finds
false. `the_axioms_of_the_data_are_proved_and_what_they_do_not_say_is_not`
(`tests/checker_slice2.rs`) holds the checker against the 58 runs, control
by control, as section 12.3 describes: of the 49 controls it refuses the
21 in which a run is stuck and proves 23. The other five are true of
every run and not proved. Two are what the logic leaves out ([A3]): the
elements of a vector literal, and the length of a string literal. Three
are review finding RC26: two values of a struct without fields are equal,
two values of a variant with one constructor are equal, and a value of a
variant with three constructors is one of the three. The checker knows
the constructor of a variant value only where a decision has taken the
value apart. Since 14 December 2026 the file has 61 runs of 52 controls
(section 16.213): the length of a string literal is of [A3] now, proved
beside a statement that a run finds false, as its scalar boundaries at a
numeral are, so the checker refuses 23 and proves 25, and four are true
and not proved, one of them what the logic leaves out.

With a literal as a term of its type the campaigns answer as before,
program for program and mutant for mutant. The search of the 13,073
mutants of slice 2 makes the same 2,215,849 theory checks, of 27,945,739
rows where there were 27,946,898, and adds 3,815,083 premises where it
added 3,814,652; the campaigns of slice 1, which has no literal of data,
count the same in every number.

## 13. Slice 2 Phase 3: Ownership, Faults, Boundaries, and Data Fact Logic

Slice 2 Phase 3 extends the checker (`check.rs`), fact logic (`facts.rs`), and
independent certificate kernel (`kernel.rs`) to verify all data, resource,
ownership, fault, and boundary constructs of slice 2:

- **Ownership (`[O0]`–`[O6]`, `[P8]`).** Tracks movedness `M(x)` alongside
  definedness `D(x)` on ROBDD histories (availability `D(x) ∧ ¬M(x)`). Checks
  non-lending-before-lending operand order (`[O0]`), disjoint binding (`[O1]`),
  availability at reads, moves, and borrows (`[O2]`), move-on-consume and
  rejection of non-copy partial moves (`[O3]`) and discarded `must` temporaries
  (`O3a`), assignment rules including preventing overwrite of available `must`
  values and mutating places of non-`must` type (`[O4]`), scope-exit
  completion obligations at `■`, `□`, `↑`, `terminate`, `recover ↑`, and
  lexical boundary fallthrough (`[O5]`), outer-name loop invariance at `↑`
  and across `□ a` leaves (`[O6]`), and `[O3]`/`[O3a]` inside functions
  (`[P8]`).
- **Faults and boundaries (`[F1]`–`[F6]`).** Enforces fault permission
  (`faults` signature or enclosing boundary, `[F1]`), emptiness of live
  non-fault-releasable values at any faulting statement (`[F2]`), effects of
  calls, `emit` (`console.write`), and `supervise` (`[F3]`), `assume ⊥`
  obligations (`[F4]`), lexical boundary capture moves, `B₁` fallthrough
  completion, contingency `in_contingency` restrictions (`[F5]`), and named
  boundary `B₁`/`B₂` checking including retained-parameter availability across
  possible faults (`[F6]`).
- **Data fact logic and kernel (`[A3]`–`[A6]`, `[I7]`, `[I9]`, `[I11]`, `[I12]`,
  `[M7]`).** Extends `AtomTerm` with `Len`, `StrLit`, `EmptyMap`, `VecLit`,
  `StructCtor`, `Field`, `VariantCtor`, `VariantTag`, `Index`, `Update`, and
  `Trim`; instantiates measure bounds and literals (`[A3]`), struct field
  projection, injectivity, and extensionality (`[A4]`), variant constructor
  distinctness, injectivity, and decision facts (`[A5]`, `[I11]`), vector update
  length preservation, read-after-write, and `[J3]`-finite frame axioms
  (`[A6]`, `[I9]`), `&~` post-exit parameters and `old(y)` (`[P4]`), vector
  index bounds `0 ≤ i < len(v)` (`[P5]`), captured-outcome contract propagation
  (`[I12]`), built-in collection contracts (`push`, `pop`, `take`, `insert`,
  `remove`, `get`, `entry_at`), kernel clause validation for `A3`–`A6` in
  `kernel::validate`, and `[M7]` counterexample extensionality notes.
- **Conformance (`v2/tests/checker_slice2.rs`, `tests/slice2_surface/*.rails`).**
  Tests accepting and rejecting cases for every Slice 2 Phase 3 clause,
  validates all generated certificates across all four canonical Slice 2
  `.rails` files (over 148 certificates), and confirms every stuck control of
  `tests/slice2/*.core` is rejected by its corresponding Phase 3 clause.

### 13.1 Captures, as requalified on 23 November 2026

Two programs that the checker accepted are stuck in the oracle (review
findings RC2 and RC3), and both are refused now.

- **A captured operation writes at the capture.** For `push`, `pop`,
  `insert` and `remove` the place gets a fresh name at the capture
  statement, as it does at a decision. The record of the capture keeps the
  collection before and after, and the decision of the outcome adds what
  the alternative says of the two (`shape_facts`: the conditions of the
  corpus prelude, and that the collection is the same on an alternative
  that leaves it). A decision that is written directly uses the same
  function.
- **The record goes with the value** ([I12]). An assignment to a name drops
  the record of its capture on those histories, a bind or an assignment of
  a captured outcome carries the record to the new name, and a loop that
  assigns a name of the body around it drops the record at its entry.
- **Tests that run the program too.** `stuck_and_rejected` and
  `done_and_accepted` (`tests/checker_slice2.rs`) take a program with its
  directive, require the oracle to find it stuck, or to run it to its end,
  and the checker to refuse it by the clause given, or to accept it with
  certificates that validate again. The tests of these two findings use
  them; the earlier tests of the file ask the checker alone.

### 13.2 Fault boundaries of the checker, as requalified on 23 November 2026

Four findings of the review are closed (RC4, RC5, RC6, RC20). Each test
runs its programs in the oracle too.

- **A contingency begins where the work faulted** ([F5], RC4). `B₂` was
  checked with the ownership of the names around the boundary as it was at
  the entry of the boundary. A work that fills an outer name before it
  faults was accepted and is stuck (`X5`); one that consumes it was
  refused. The checker now keeps, for the `B₁` under check, the state of
  ownership at each statement that may fault (`FaultState`, recorded by
  `check_may_fault`), and runs the checks of a terminator of `B₂` once for
  each state, with the names around the boundary as they were in it and on
  the histories of both statements (`for_each_fault_state`): [O5] at
  `terminate n`; at `recover ↑ ℓ`, [O2] for the parameters of the loop,
  which it reads as operands and moves, then [O5] and [O6]. A statement of
  `B₂` that may fault (`escalate`, `fault`, a call) hands each of those
  states on to the boundary around it, and [F2] and [F6] at such a
  statement leave out the names around the boundary, of which they were
  required where `B₁` faulted. The values of those names in `B₂` are the
  ones of before, forgotten where `B₁` writes them; `B₂` cannot name them.
- **What a boundary has in its care** ([E-Boundary], RC5). While `B₁` is
  checked the checker keeps what the boundary took, and every check of the
  scopes that a terminator ends ([O5]) refuses a value of kind `must`
  among it when the scope of `B₁` is one of them. The end of `B₁` is such
  a terminator.
- **The contingency of a named boundary** ([F6], RC6). A call there that
  may fault is refused by [F1], since nothing encloses it.
- **Effects through `supervise`** ([F6], RC20). `resolve` adds to the
  effects of a named boundary those of every boundary its `B₁` supervises,
  to a fixed point, so that they count toward whatever supervises it.

Tests: seven of `tests/checker_slice2.rs`, 22 programs.

Two smaller findings went with them.

- **The move mark of the text form** (RC7). `▾e` says that `e` is
  consumed, and the position of an expression decides that ([E-Var]). The
  oracle moved `v` at `len(▾v)` and the checker read it. `resolve` now
  refuses the mark on an expression that is read, by [O3]: under an
  operator, as an argument of a function, as the base of a field or an
  index, as the place of `len` or `clone`, in a borrow. On the value of a
  bind, an operand given by value, a payload or a field of a constructor it
  is accepted and says what the position says already.
- **The declared interval of a component** (RC8, [A9]). The checker gave a
  field or an element the interval of its type unless its base was a
  constructor written in place, so one level of nesting hid the
  constructor: `wrap {pair {a + 1, 0}}.inner.left` had the interval of a
  `u32`, which `a + 1` in a formula need not have, and the planes of a
  product by it proved what is false. A component now has that interval
  only as a component of a place.
- **The histories of a contingency** (RC21, [F5], [F6], [P6]). `B₂` was
  checked on every history of its boundary. It is checked now on the
  histories of the statements of `B₁` that may fault: the disjunction of
  the reach that `check_may_fault` records for each, so that `⊥` is
  accepted in the contingency of work that cannot fault and a fact of the
  faulting histories is known in `B₂`. The `B₂` of a named boundary has a
  diagram of its own, and is entered on every history or on none, by
  whether a statement of `B₁` that no lexical boundary encloses may fault
  on a history that can happen (`work_can_fault`).
- **A captured outcome whose capture is not visible** (RC23, [I12]). The
  record of a capture is kept for the histories that saw it. On the others,
  where the outcome arrived as a parameter of a control or of a loop or as
  the payload of a loop, a decision on it now adds the conditions of the
  captured operation over fresh names: one for each parameter, of the type
  of the parameter, and a second one for `old(p)` where the parameter is
  `&~`. The operation is the control that the outcome type names
  (`outcome_control`).

## 14. Slice 2 Phase 4: Call Expansion and Typed LLVM IR Backend for Data, Resources, and Boundaries

Slice 2 Phase 4 completes Theorem 4 call expansion (`expand.rs`), the typed
LLVM IR and C ABI backend (`codegen.rs`), and the Slice 2 differential and
paired native-performance suite (`v2/tests/backend_slice2.rs`):

- **Theorem 4 call expansion for slice 2 (`expand.rs`).** Extends in-place call
  expansion across `Declaration::Boundary` (`body` and `contingency`), lexical
  `Command::Boundary`, `Unpack`, `AssignPlace`, `Supervise`, `Fault`,
  `Terminate`, `Escalate`, and `Recover`. Evaluates operands in `[E-Operands]`
  order, substitutes `&τ` shared borrow parameters (either direct place
  substitution or an owned temporary binding for rvalues) and `&~τ` exclusive
  borrow parameters (direct caller-place substitution plus `old(y)` /
  `len(old(y))` snapshots for `⇐` postconditions) without introducing core
  local borrows (`[W8]`), tracks fault/termination reachability for selector
  pruning, and leaves `Command::Capture` unexpanded (as core has no outcome
  expression constructor).
- **Typed native layouts and portable C ABI (`codegen.rs`, `[R1]`–`[R5]`).**
  Lowers structs to flat `%vn2.struct.<id>` aggregates, unit variants/outcomes
  directly to `i32`, payload variants/outcomes to tagged
  `{ i32, [N x i64] }` layouts, strings and vectors to `{ ptr, usize, usize }`
  (with string literals using `cap = 0` so `.rodata` is never freed), maps to
  sorted flat `{ ptr, usize, usize }` arrays with binary-search key lookup
  matching `BTreeMap` order, and resources/borrows to opaque `ptr` values with
  zero dynamic value wrappers. Internal `fastcc` functions pass aggregates by
  value while C ABI boundaries (`@vn2_call_*`, `@vn2_ext_*`, `emit_c_header`)
  pass aggregates by pointer for portability across Apple `arm64` and Linux
  `x86_64`.
- **Static cleanup, resource release, and structured arm-chain lowering
  (`[R2]`–`[R5]`).** Takes the layout of the erased semantics
  (`erased::layout`, including post-end
  snapshots for lexical boundary fallthrough) so `[R4]` destruction and `[R5]`
  `on fault release` unwinding (`@vn2_release_<res>`) are driven purely by
  static history-bit selectors with zero runtime moved flags. Since 23
  November 2026 (review findings RB1, RB3, RB11) every scope that a
  terminator or a fault ends is ended by the formulas of that statement
  (`end_scopes` and `emit_unwind` in `emit_body_unit`); a `□` and a
  statement of the work of a boundary set a bit where a formula asks which
  one ended the loop or faulted; what a boundary has in its care ends with
  the scope of its work however the work ends; and the message of a fault
  has one owner: the contingency holds it in a slot of its own
  (`%lex_fault_<body>`, `%unit_fault` for a named boundary), `escalate`
  passes that slot on, every other end of the contingency destroys it, and
  the name of the message reads the slot where no statement consumes the
  name and owns a copy otherwise. Unchecked vector
  indexing and `⊥ → unreachable` follow `[R2]`. A general structured arm-chain
  lowering pass (`plan_structured_flow`) chains mutually exclusive `Decide` and
  two-sided `Test` arm spans directly into their arm statements, eliminating
  redundant history-bit checks and speculative arm branches in hot loops.
- **The allocation count of the native harness.** `emit_native_harness_llvm`
  ends by `count_allocations`: every call of `malloc`, `realloc` and `free`
  in the text of the module goes through `@vn2_h_malloc`, `@vn2_h_realloc`
  and `@vn2_h_free`, which keep the number of live allocations in
  `@vn2_h_live` and the number made in `@vn2_h_made`. Where a run has
  ended, `main` frees what the harness kept: the value behind each
  reference it gave the entry control, that behind each borrow of a view
  it gave (since section 16.225, RB33), and the places its hosts lent,
  which are globals (`@h_lent_<n>`) written when the answer is given.
  Before it frees them, where the run ended `done` or `faulted`, `main`
  writes `LEFT n (v̄)` after the `DONE` line: what stands behind each
  borrow among the arguments of the entry (section 16.225). A host frees
  what it was given by value. `main` then writes `LIVE n` if the
  number is not zero and sets it to zero for the next run, and
  `run_native_batch` gives that run the end `undefined`; at its end `main`
  writes `MADE n`, which `run_native_counted` returns with the runs.
  Freeing here is the destruction of memory only: no resource is released
  by it. `run_native_ir` compiles and runs a text, so that a test can
  change what was compiled:
  `a_run_of_compiled_code_that_leaves_an_allocation_live_is_seen` takes the
  release of a string out and requires the count to see it.
- **Checked files of the suite in compiled code.** `script::native_runs`
  gives the runs of the directives of a core text file as a compiled program
  takes them, and
  `checked_core_programs_of_slice_two_run_natively_as_the_oracle_does`
  compiles every file of `v2/tests/slice2/` that the checker accepts whole
  and compares each run with the oracle at `-O0` and `-O2`. Most files of
  the suite hold a control that is there to be stuck, so the checker
  refuses them; the four it accepts are `erased_nested_ownership.core`,
  `checked_faults_and_boundaries.core`, which is written for this (the ends
  of a contingency with messages that own memory, care lists, a boundary in
  the work of another, a named boundary), `checked_skipped_bodies.core`
  (RB12: a boundary or a loop that does not run, and what the names around
  it still own), and `checked_nested_boundaries.core` (the shapes that the
  generator writes since 24 November: boundaries in the work of boundaries,
  and contingencies that restart a loop further out than the body their
  boundary stands in). Where a batch of runs fails, the test runs each run alone
  and names those that differ.
- **Verification (`v2/tests/backend_slice2.rs`).** Verifies Theorem 4 expansion
  plus `check::check` and `kernel::validate` across all 4 Slice 2 `.rails`
  files and a dedicated `&τ`/`&~τ`/`old(y)`/resource/fault/boundary test;
  checks LLVM IR and C header erasure; runs differential native tests at `-O0`
  and `-O2` across 64-bit and 32-bit `usize` on all 4 Slice 2 `.rails` files
  (original and expanded) and all 15 non-stuck controls of `tests/slice2/*.core`
  against `oracle::run` and `erased::run`.
- **Paired native performance (`paired_native_performance_matches_optimized_rust_on_slice_two_data_kernel`).**
  - **Workload:** Build a `[point]` vector (`copy struct point {x: u64, y: u64}`)
    by pushing 2,000 elements, run 200 unchecked indexed passes dispatching on
    `copy variant op: add │ sub │ mix │ scale` (through a Theorem-4-inlined
    `choose_op` control) with in-place element updates, pop all 2,000 elements
    into a checksum mod `1_000_000_007`, and drop via `[R4]` (repeated 10×
    inside a single timed hot region separate from launch/output, 5 paired
    samples, minimum hot time taken). Both binaries produce identical verified
    checksum `2426593890`.
  - **Environment:** Apple M2 (`Darwin arm64`), `Apple clang 21.0.0 -x ir -O3`
    vs. `rustc 1.97.1 -C opt-level=3`.
  - **Measured result:** Before structured arm-chain lowering, v2 ran in
    `27.056 ms` (`2.418×` Rust) because flat history-bit dispatch kept extra
    conditional branches inside the inner loop. After structured arm-chain
    lowering, v2 runs in `10.863 ms` (`10,863,000 ns`) vs. Rust `10.600 ms`
    (`10,599,584 ns`), ratio **`1.025×`** (gap `+0.26 ms` / `+2.5%`; Slice 1
    scalar `hot_bench` remains `0.997×`). This is one synthetic kernel
    written inside the test, not the measurement of the phase 4 exit. A map
    is a sorted array: inserting 20,000 keys in descending order takes 55 ms
    against 0.52 ms for Rust's `BTreeMap` ([review](review.md), RB6).
  - **Next experiment:** Emit natural alignment hints (`align 8` for `i64`/`ptr`
    loads and stores) and evaluate pre-sized vector growth in Phase 7 to close
    the remaining `2.5%` gap.

## 15. Slice 3 Phase 2: Second-Class Borrows, Views, and Borrow Tag Semantics

Slice 3 Phase 2 implements the executable core oracle, zero-tag erased
semantics, well-formedness and typing rules, Rails surface reader/elaborator/
formatter, and conformance suite for second-class borrows and views
([`references.md`](references.md)):

- **Core syntax, typed AST, and well-formedness (`syntax.rs`, `text.rs`,
  `typed.rs`, `resolve.rs`).** Adds `view struct` declarations, payload origins
  `∈`, local borrows (`&p`, `&~p`), borrowed variant decisions (`[E-Outcome]`,
  `Operation::Variant { borrow }`), recursive `Expr::lends()` across view
  constructors (`[E-Operands]`), and normative borrowed-payload contracts for
  `get` (`&v ∈ 0`) and `entry_at` (`&k ∈ 0, &v ∈ 0, next : usize`). Enforces
  `[W5a]` (no borrow or view inside an owning container), `[W6]` (no reference
  to a reference or to a view, no borrow or view inside a regular `struct` or
  `variant`, and at least one borrow/view field in a `view struct`), `[W8]`
  (no borrows/views in function parameters or outputs), `[W9]` (valid payload
  origins on every borrow/view outcome payload, exclusive origin matching for
  `&~` and `&~`-containing views, and no origin on owned payloads), `[T1]`
  (view kinds: `copy` if all fields are `&`/copy, `drop` if any field is `&~`),
  `[T4]` (immutable `&` places; mutable `&~` and view-projected `&~` places),
  `[T6]` (no move out of a borrowed place), `[F5]` (no `&~` across a fault
  boundary), and `[F6]` (no borrow/view outcome payload escaping a boundary),
  plus borrow-preserving `□` (`LeaveKind`).
- **Instrumented borrow tag oracle and erased semantics (`oracle.rs`,
  `erased.rs`, `host.rs`).** Replaces call-end writebacks with live
  `RuntimePlace` references (`Value::Ref { mode, place, tag }`) across struct
  fields, vector elements, variant payload fields, and map keys/values, and
  adds `TagTable` implementing `[B1]`–`[B5]` (`X4 B1` stuck states on tag
  invalidation, element-granular place overlap, child reborrow chains,
  collection shape write invalidation, and scope-end tag kills `[B4]`).
  Enforces `[E-Formula]` read-only dereferencing without tag mutation,
  `[E-Outcome]` variant field reborrows, and `[E-Host]` borrow/origin/overlap
  checks on host extern calls. `erased.rs` runs zero-tag `[R1]` live
  `RuntimePlace` references and matches `oracle::run` differentially.
- **Rails surface, elaboration, and formatter (`surface.rs`).** Supports
  `[pub] view struct`, `∈`/`in`/`from` payload origins (keeping `from` usable
  as a field name, e.g. `tail {items: &~[u32], from: usize}`), brace literals
  in call arguments, `[U11]` + Q16 (`~r` required for `&~τ` and automatic
  temporary binding for non-place rvalues passed to `&τ`) across all typed
  slots (bindings, calls, loop initial values, `↑`, `■`, view constructors),
  `[U6]` borrowed variant decisions (`Δ p`, `Δ ~p`, `Δ ▾p`), `[U9]`
  borrow-preserving `□`, `[U10]` `∀ x ∈ p` with origin propagation, `[G3]`
  `■ auto` origin inference, and `[G10]` canonical formatting (printing
  exclusive borrows as `~p`).
- **Conformance (`v2/tests/slice3.rs`, `tests/slice3/*.core`,
  `tests/slice3_surface/*.rails`).** Exercises 22 core runs (valid borrows,
  views, variant borrows, `get`, loops, and 9 `X4 B1` tag-invalidation stuck
  cases including the [`references.md`](references.md) §10 trace), 10 Rails
  surface runs with differential erased checking and `[G10]` format
  idempotence, `[G3]` `■ auto` origin inference, 25 core well-formedness
  refusals, ASCII `in`/`from` and `[U11]`/Q16 surface refusals, and `[E-Host]`
  host borrow violation checks.

### 15.1 The borrow rules, as requalified on 24 November 2026

The suite of slice 3 has a file for each rule of the borrows, as slices 1
and 2 have: `b1_access.core`, `b2_invalidation.core`, `b3_creation.core`,
`b4_moves_and_scopes.core`, `b5_shapes.core`, `e_borrow_operands.core`
([E-Borrow], [E-Operands], [E-Fn], [W8] and the borrows that a decision on
a variant gives) and `e_views.core`, each with the runs that apply the rule
and a run for each way of being stuck by it, and eight refusals
`reject_c1_*.core`. With the five files before them: 20 files, 130 runs, 67
compared with the erased semantics. `slice_three_core_conforms_and_matches_erased`
(`v2/tests/slice3.rs`) asks for 13 rules (`SLICE3_RULES`), three stuck
labels (`SLICE3_STUCK`) and the refusal (`SLICE3_REFUSALS`).

A run that is stuck by `X4 B1` says what ended the borrow. The tag table
(`TagTable` in `oracle.rs`) keeps, for a dead tag, the `Death`: the
`Access` that killed it (`Read`, `Assign`, `Move`, `LendShared`,
`LendExclusive`, `Shape`) or the end of the scope of what it refers to, and
a descendant has the death of the tag that took it along. The detail of the
stuck state reads, for example, "the borrow is dead: a change of shape of
its collection ended it ([B2], [B5])". `script::Report.stuck_details` gives
the details by control, and the table `DEATHS` of the test names the cause
of each of the 39 dead borrows of the rule files, so that a run about [B5]
is stuck by a change of shape and not by the borrow that the operation's
operand makes. The count `B2` is an access that killed a tag.

What the oracle did otherwise, and does now: a formula read through a dead
borrow (RO15); a function's borrow argument made a borrow (RO16); a call
and an exit read every borrowed argument for the formulas of the signature,
mentioned or not (RO17: `Control::signature_reads`, `typed::mentions`,
`Machine::entry_values`); `r ← e` through a moved borrow name was reported
as `X2 E-Assign` and is `X2 E-Var`. The reader takes `&p`, `&~p` or a name
or field of a view of the borrow type where a borrow type is expected
(`Typer::borrow_operand` in `resolve.rs`), and a place for a borrow
parameter of a function (`Typer::function_argument`); a formula reads its
terms in place as before (`Typer::read_in_place`). The generator of slice 2
binds a value that an operand lends to a name of its own before the
statement (`Ctx.hidden`, `bind_hidden` in `generate/valid/data.rs`), as the
surface does by [U11]. Such a bind runs before every operand of the
statement, so its value moves no name that an operand before it mentions
(`Ctx.read`); the first campaign without that rule had one program rejected
by [O2], with `len(v2)` read after the bind had moved `v2`. The programs of
slice 1 are unchanged, text for text over 600 seeds.

A host writes behind an argument lent exclusively (RO11, [E-Extern]).
`host::Answer` has `writes`, a list of an argument's index and the value
the host leaves behind it; in a directive the answer is followed by
`~x <- v`, with `x` the name of the parameter (`script.rs` resolves it at
the parameter's type). `Machine::host_writes` (`oracle.rs`) checks each
write ([E-Host]: the argument is lent exclusively, the value is of the type
it refers to, and a value of kind `must` is not changed), makes the write
an access through the argument's tag (`Access::Host`, whose death reads "a
write of the host behind it ended it"), and stores the value before the
borrows of the payload are made; the event holds the values of the call.
The condition of the alternative reads the argument after the write and
`old` of it from the values of the call. The table of the answers of a
pure control (`Machine.answers`) has the values at completion beside the
answer, so a host that writes otherwise on equal arguments is a
violation. `erased.rs` writes the same values at its
three calls of a host. `e_extern_writes.core` holds it: 21 files, 143 runs,
73 compared, and 40 dead borrows with their causes. Until 24 November
the native driver wrote nothing behind an argument, and those runs were
left out of compiled code; section 17.1 says how it writes them.

## 16. Slice 3 Phase 3: Static ROBDD Loan Checking and Borrow/View Fact Logic

Slice 3 Phase 3 adds static borrow/view ownership refinements, borrow and view
fact propagation/invalidation, and Pass 2 static ROBDD loan checking to
`v2/src/check.rs`:

- **Borrow ownership refinements (`[O0]`, `[O3]`).** Rejects moving non-`copy`
  values out through shared or exclusive borrows in `check_expr_pure_ownership`
  and `check_consume_expr` without marking the borrow itself moved (`[O3]`),
  orders `view struct` constructor fields non-lending before lending matching
  `[E-Operands]`, and evaluates `Operation::Variant { borrow: Some(_), .. }`
  using `check_consume_expr`.
- **Borrow and view fact logic (`[I7]`, `[I9]`).** Tracks multi-hop
  `local_borrows` with functional updates when owners change (`[I7]`), tracks
  `var_loan_roots` across `Bind`, `Unpack`, `Decide` (controls, builtins, and
  borrowed variants), `Loop`, and `Leave` (`Leave::roots`),
  invalidates dependent roots on non-local borrow/view writes and exclusive view
  arguments (`apply_call_exclusive_updates`, `invalidate_exclusive_view_arg`)
  (`I9`), and transitively closes `modified_outer` across loops and lexical
  boundaries (`collect_operand_modified`, `close_modified_with_borrows`).
- **Static ROBDD loan checker (`LoanChecker`, `[L1]`–`[L5]`, `[L2a]`, `[RM7]`).**
  Runs Pass 2 after Pass 1 (`check_control` and `check_boundary`), tracking
  `LoanRoot::{Owned, Behind, ParamOrigin}` with `[RM7]` structural place overlap
  (`LoanPlace::overlaps`), path-sensitive ROBDD holder liveness including
  cross-iteration loop `repeat_g` and lexical boundary fallthrough/contingency
  flow (`compute_body_liveness`), fixed-point loop back-edge loan seeding
  (`seed_loop_again_loans`), operand temporary lifetimes in `eval_loan_operands`
  (covering `Expr::Var`, `Expr::Field`, `Expr::Borrow`, and view constructors),
  reassignment loan attachment (`Command::Assign`), `[L3]` conflict queries
  validated through `require_entailment` and `kernel::validate`, `[L4]` exit
  origin checking, and scope-end loan checks (`check_scope_end_loans`).
- **Conformance (`v2/tests/checker_slice3.rs`, `tests/slice3_surface/*.rails`).**
  Verifies all 34 synchronous worked examples from [`references.md`](references.md)
  (§§4–10), `[I7]`/`[I9]`/`[O3]` checks, both `tests/slice3_surface/*.rails`
  programs under `vn2 check --certificates`, and all 9 stuck controls plus
  `[RM7]` `disjoint_elements` from `tests/slice3/*.core`.

### 16.1 The checker against the rule files of the borrows, 24 November 2026

`the_rule_files_of_the_borrows_are_rejected_exactly_where_a_run_is_stuck`
(`v2/tests/checker_slice3.rs`) gives each control of the eight rule files
of slice 3 to `check::check_each` and asks that the checker refuse exactly
the controls in which a run of the oracle is stuck, and by the clause that
excludes the stuck state (`excludes`: `X4 B1` by a loan clause, `X2
E-Var` by [O2], `X7 E-Index` by [P5]); a refusal for another reason where a
run is stuck is a failure, since it hides whether the clause holds. Of 84
controls, 39 are refused and 35 accepted; `ASKS_MORE` lists four that the
checker refuses where no run is stuck (two by [RM7], which does not compare
indices, one by [L2], for which a use of a view uses each of its borrows,
and one because a write through a field of a view leaves the root with no
fact, [I7] and [I9]); `STUCK_BY_ANOTHER` lists three pairs in which a run
is stuck in a control that keeps its contract (it reads a borrow it was
given, or one a callee returned) and the checker refuses the caller or the
callee that broke the clause ([L3], [L4]).

The loan check runs after the check of the facts, so a control that is
stuck by a dead borrow and also adds numbers the logic cannot bound was
refused by [P5] first. The rule files were written for the oracle: ten of
their controls with only runs that end added or compared numbers that the
logic does not know (an element of a vector literal, [A3]; a value found
in a map; a payload of a host; a condition the control does not
establish), and bound them now by a precondition, a condition of the
host, a guard or an element written before it is read, or keep the
arithmetic out; four that are stuck by a dead borrow keep it out, so that
the loan clause is the one that refuses them. `add_from` of
`e_borrow_operands.core` is `copy_from`, and copies.

Found and closed: RC27, an assignment through a name of exclusive borrow
type that had moved was accepted (`check_assign` asks [O2] of the name);
RO18, the operands of a decision for an `&~` parameter took a bare place as
`&~p` (`Resolver::arguments`), and the move mark on such a name is read now
([C1]). RC1 is closed in the same part (section 9 of the review): a loop
renames at its entry every place its body lends exclusively
(`collect_modified_vars`).

### 16.2 The clause tests of the loans, 24 November 2026

`v2/tests/slice3/l_loans.core` takes the loans of section 7.5 of the core
a clause at a time: for each way a rule makes a loan ([L1]: a bound name,
a payload derived with `∈`, a decision through a borrow, the payload of
`□`, a copy, a borrow through a borrow name), keeps it live ([L2]: a later
mention, a history, the command of the statement, a later operand, a
formula; [L2a]: a loop parameter that receives a borrow through `↑`, the
end of an iteration), meets an access ([L3]: a read, an exclusive borrow, a
move, a change of shape, fields, passing a borrow name), escapes ([L4]) or
is held by a view ([L5]), a control in which a run is stuck and one beside
it that runs to its end. `each_loan_rule_refuses_where_a_run_is_stuck_and_accepts_beside_it`
(`v2/tests/checker_slice3.rs`, table `LOANS`) asks that the checker refuse
the control that broke the rule, by the clause named, and accept the one
beside it and every callee. In four rows the run is stuck in another
control that keeps its contract: a callee that reads a borrow which the
operands of its call ended, or a caller that reads what its callee
returned. The oracle suite holds the cause of each of the 27 dead borrows.
A name of borrow type cannot be declared mutable ([W8]), so the holder of
[L2a] that outlives an iteration is a loop parameter or the payload of a
leave in practice.

Found and closed: RC28 (the arguments of a function in an operand were
checked as if the statement lent nothing) and RC29 (a borrow in the operand
of `len` counted as used by the command); both are in `eval_loan_expr`. The
checker uses each field of a view in its own mode where [L5] said the view
is one borrow; [L5] says what the checker does now (change entry of the
core).

### 16.3 Generated programs with borrows, 24 November 2026

The generator of slice 3 (section 8, "Borrows in generated programs") found
RC30: at `recover ↑ ℓ`, `compute_body_liveness` took a name bound in a body
within the restarted loop, such as the work of a boundary around the one
that recovers, as live after the restart, and a valid program whose payload
borrow is held there was refused by [L3]. The name is bound anew by the
next iteration ([L2a]), as the head of the loop already said; the condition
is `var_in_body_tree` now.
`a_name_bound_within_the_restarted_loop_is_not_live_after_recover_l2a`
(`v2/tests/checker_slice3.rs`) holds it with a program that runs to its end
and is accepted, and one that carries the borrow on through a parameter of
the loop, which is stuck and refused. The checker accepts all of 900
generated programs with borrows (36,396 runs, none stuck).

### 16.4 Mutants of the borrows, 24 November 2026

The four kinds of mutation of the borrows (section 8, "Mutations") and the
twelve before them, on the first 40 generated programs of slice 3
(`vn2 fuzz --slice 3 --seed 1 --count 40 --mutants --seconds 10`):
11,088 mutants; `resolve` refuses 1,408, the checker rejects 1,732 (1,261
of them with a stuck run) and accepts 7,948 with none. No mutant with a
stuck run was accepted, and the checker gave an answer in ten seconds on
every one. The twelve kinds before give, kind for kind, the lines they gave
before. Of the four kinds: `FlipBorrow` 83 mutants (47 refused, one
rejected and stuck, 35 accepted), `ConflictingBorrow` 16 (8 refused, 7
rejected, 5 of them stuck, one accepted), `AccessLent` 16 (5 rejected, 3 of
them stuck, 11 accepted), `ExtendBorrow` 393 (11 rejected and stuck, 382
accepted). They meet few conflicts in generated programs: the generator ends a borrow where
it stops mentioning the names that hold it, and most of its borrows are of
names that nothing writes or moves afterwards (of the 83 borrows bound to
names in these 40 programs, 19 are mentioned after the statement that binds
them). The program of `mutations_of_borrows_are_stuck_and_rejected` has the
conflicts that the generated programs lack: in it each kind is stuck in the
controls where it meets one (X4 B1, and X2 E-Var where a statement before
moved the borrow name), and in no other; the test fails with a conflicting
borrow made in the same mode, with payload names that hold no place, and
with a checker that allows a read beside an exclusive loan.

### 16.5 Two exclusive operands in one call, 25 November 2026

[I9] applies each write to the record produced by the preceding write in
the same invocation. The indices of the lent places and the values used
by `old` come from entry to the call. The updates occur when the call
runs, including when its outcome is captured ([I12]).

Two tests in `v2/tests/checker_slice3.rs` exercise RC33 in the checker and
oracle. Run them with `cargo test --test checker_slice3 rc33`.

- `exclusive_call_operands_update_the_same_record_rc33` passes two fields
  of a record as direct borrows, inside a constructed view, and by local
  borrow names. In each form the checker refuses an assertion of the old
  value of either changed field by [P1]. The oracle gets stuck at the
  assertion. Both accept the assertion that the third field kept its value.
- `a_capture_keeps_both_exclusive_postconditions_rc33` decides the
  captured outcome of a call. Its contract relates each changed field to
  the other parameter’s entry value. The checker proves both resulting
  values and the unchanged third field. The assertion that the first field
  kept its old value is refused. The oracle confirms both verdicts.

Before the repair the checker accepted the stale first field in the
direct call and refused the true assertion after the capture.

### 16.6 Liveness through a contingency, 1 December 2026

RC36, found by the mutants of slice 4: `compute_body_liveness` gave the work
of a boundary only what is live after the boundary on the histories on which
the work ends without a fault, and the names that the contingency itself
mentions. A lexical contingency sees no borrow and cannot exit, but a
`recover ↑ ℓ` there goes on to the next iteration of `ℓ` and to the code
after `ℓ`, so a write in a work that always faults could end a borrow that
is used after the loop, and was accepted. `compute_body_liveness` now
returns what is live before the first statement of a body and takes the
names live where a fault of the body arrives (`fault_live`):

- the contingency is computed first, and what is live at its start, of the
  names bound outside it, is live after every statement of the work;
- a fault in the contingency, or its `escalate`, goes where a fault of the
  body around it goes;
- a loop body keeps the names live where its faults arrive whatever its
  histories, since a fault comes before any `↑` or `□` of it.

`what_a_contingency_that_restarts_a_loop_uses_is_live_in_the_work_rc36`
(`v2/tests/checker_slice3.rs`) has three pairs: a contingency that restarts
the loop, one that escalates to a contingency that does, and a fault from a
loop in the work. In each pair the program that uses the borrow after the
loop is stuck and refused by [L3], and the program with the use moved before
the loop runs to its end and is accepted. The test fails without the fix.
Each of the three parts, taken out alone, lets at least one stuck program
through. The core needed no change: [L2] counts every later statement that
mentions the holder.

### 16.7 A restart of an outer loop, 1 December 2026

RC37, found by the campaigns of seeds 1 to 10,000: where `↑ ℓ`, or
`recover ↑ ℓ` from a contingency, stands in a loop inside the body of `ℓ`,
`compute_body_liveness` seeded the inner loop body with every restart of a
loop around it as a history on which a name bound outside the inner loop
stays live. A borrow bound in the body of `ℓ` and mentioned in the inner
loop was then live after `↑ ℓ`, and the end of the scope of what it borrows,
at that statement, was refused by [L3]. The restart ends the scope of the
borrow too, and the next iteration binds it anew. `repeat_guards_by_target`
gives the restarts of each loop apart, and a name is kept live across the
restarts of a loop only where it outlives them (`outlives_restart`): it is
bound outside the body of that loop, or it is a parameter of the loop.
[L2a] says so now (change entry of the core).

`a_restart_of_a_loop_ends_the_borrows_bound_in_its_body_rc37`
(`v2/tests/checker_slice3.rs`) has four programs that run to their end and
are accepted. Two are the shape at its smallest, with `↑ ℓ` and with
`recover ↑ ℓ`. The other two are the generated programs reduced, seed 3879
and seed 7458 of slice 3. Four stuck programs are refused by [L3]: a borrow
bound outside `ℓ` that a write in the inner loop ends, before `↑ ℓ` or in a
work whose contingency restarts `ℓ`; a borrow of the body of `ℓ` that `↑`
passes to a parameter of `ℓ`; and a parameter of `ℓ` kept by
`recover ↑ ℓ` after a write in the inner loop ended its borrow. The test
fails without the change and with the seeding of the inner loop as it was.
Without the exception for a parameter, the last stuck program is accepted.
A filter of the same kind on what a `recover` keeps alive from after its
boundary changed no verdict: the reach of a statement after the boundary
excludes the histories that the contingency ended. So it was left out.

### 16.8 The count facts of a set, 1 December 2026

RC34, found by the generator of slice 4: a control that awaits the next
member of a set several times reached the limit of [J6], although each of
its questions is a matter of counting. Neither cause was in what the facts
say; both were in how the search meets them.

- `next_facts` gave the set a new name on each alternative of the
  producer, and the next statement joined the names. Every history atom
  comes before every theory atom in the diagram, so the diagram of the
  premises has a part for each set of premises that hold together on some
  histories. With one name for each alternative, there was one such set
  for each combination of the alternatives of the decisions before.
  `check_decide` now gives the set one name on all the producer's
  alternatives, with `count(x′) = count(x) − 1`, as [TK6] says.
- The completion gave the number zero to every name of a sort without
  arithmetic that no row of the candidate speaks of. A set's name stands in
  no row, only its count does, so every two versions of a set were one
  value in the model. For every two with different counts, `count` then
  failed an instance of [S5], and the search added every such instance, a
  number of premises that grows with the square of the versions. Such a
  name now has a number of its own (`complete_int_model`). A task set has a
  sort, `SortTag::Tasks`, as [S3] of facts.md says. Without one, its count
  was paired with the length of every string, vector and map, and the
  completion did not take it for a value without arithmetic.

`the_count_facts_of_a_set_keep_the_diagram_small_rc34`
(`v2/tests/checker_slice4.rs`) awaits a set six times and twelve times:
twelve decisions take 64,493 nodes of diagrams and 645 premises. Without
one name for all the alternatives, six decisions take 1,574,873 nodes.
Without the numbering, or without the sort, twelve take 2,852,412 nodes and
4,517 premises. Seeds 148, 161 and 848 of `vn2 fuzz --slice 4`, and seeds
1437, 3834, 6049, 6524, 6858, 7081 and 9237 of the campaign of 10,000, are
accepted. Seed 3834 awaits two sets in a boundary in a loop; it takes 3.8
seconds and 4.0 million nodes. A join of a set's versions by their counts,
in place of the equality of their values, was tried too. Once the set had a
sort it gave 56,267 nodes for twelve decisions in place of 64,493, and it
was left out.

### 16.9 The worked examples in the oracle, 1 December 2026

The tests of the worked examples of the reference model, and the test of
[I7], [I9] and [O3] beside them (`v2/tests/checker_slice3.rs`), gave the
checker 43 programs and asked only for its verdict. Each program has runs
now, and the helpers `done_and_accepted_rails`, `stuck_and_rejected_rails`
and `done_and_rejected_rails` (with `done_and_accepted` and
`stuck_and_rejected` for core text) run them in the oracle first. The 15
accepted programs run to their end in 57 runs with the rest. Of the 28
rejected ones, 25 are stuck in a run: by [B1] where a borrow has died, and
by [E-Field], [E-Var] or an assertion of [E-Oblige] where a value is moved
out through a shared borrow or a fact is wrong. Three are refused where
every run ends, and the test says why: example 5.9, by [RM7], which takes
two elements of one vector as one place, and two programs after a call that
lends a view, by [I9], which leaves the name it writes with no fact. Two
programs had no stuck run and failed the new assertion: `wrong_origin`,
whose own run gives back `b` where its contract says `∈ a`, and a view that
holds `&~t` and `&t.a` and is never used. Each got what shows the stuck
state: a caller that writes `y` while it holds the payload, as the contract
allows, and a read through the exclusive field.

### 16.10 The files of a program, 1 December 2026

`surface::elaborate_file(path)` reads a Rails program whose entry file is at
`path`, with every file it imports ([U21] to [U23] of the surface), and
`surface::elaborate_with_files(entry, read)` does the same with the files
given by `read`; `elaborate_with_warnings(source)` reads a program of one
file. `v2/src/surface/modules.rs` is the stage between the reader and the
elaborator: `load` reads each file once (paths relative to the importing file,
with `.` and `..` taken out), refuses cycles, missing files and the limits of
256 files and 8 MiB, and `merge` gives every declaration its name in the one
core program. The entry file keeps its names, another file's declarations
are `stem__name`, a control with the name of a built-in operation gets one of
those too (RS6), and the host's declarations keep theirs. A qualified name
`a.m` becomes the name of the `pub` declaration `m` of the file imported as
`a`. `Elaborated.renamed` maps a renamed control of the entry to its core
name, which `script` uses for the runs of a directive; the elaborator names
the site of a decision on a renamed operation after the name its file writes
([U1]). `vn2` reads every Rails file through `elaborate_file`, and
`script::check_surface_file(path, source)` runs the directives of `source`
against the program at `path`, which is how `v2/tests/corpus.rs` runs the
corpus without directives in it. Tests: `v2/tests/modules.rs` with the files
of `v2/tests/modules/` (19 runs, 14 refusals, the limits), and
`v2/tests/corpus.rs`. Effects: a spawned member's effects now count toward
the private control that spawns it in the inference of [F3]
(`collect_called_operations`).

### 16.11 Generic declarations, 1 December 2026

The reader takes `Generics` on a struct, variant, view struct, function and
control, and a type `S<τ̄>` (`typed::Type::Applied`, a form of the syntax
alone, like `Named`). `v2/src/surface/generics.rs` keeps each generic
declaration as a template, which is never elaborated itself ([U24]). A
written type `S<τ̄>` of any other declaration becomes the name of the
instance, `S⟨τ̄⟩` (`Instances::close`). The other uses of a generic
declaration are resolved where the types are known: `resolve::resolve_with`
takes a `resolve::Instances`, which gives the instance that a call (of a
control in any mode, or of a function), a constructor (by the type its place
asks for, or its fields) and a struct taken apart name ([U20]). An instance
it names that does not exist yet fails the resolution, and the elaborator
then makes the instance (the template with its parameters replaced and its
written types closed), elaborates it, and resolves again, until no instance
is missing (`elaborate_decls`; at most 256 instances). The core program,
typed or not, has closed declarations only, so the oracle, the erased
semantics, the checker and the backend are unchanged: the checker checks
each instance. The syntax tree of such a program still calls a template by
its name, so `Elaborated::resolve` is how it is resolved (`lib::load_surface`,
`load_surface_file` and `script` use it), and `vn2 print` and `vn2 expand`
do not take a program with generic declarations. The inference of [F3] gives
a call of a template the effects of its instances. Tests:
`v2/tests/generics.rs` with the files of `v2/tests/generics/` (18 runs, 11
of them of the corpus's `traversal.txt`, `sequence_batches.txt` and
`membership.txt`; 10 refusals; the names of the instances; the effects of a
call of a template; the formatter). Six mutants of the inference, the
constructors, the arity, the effects and the struct taken apart each fail
it.

### 16.12 Traits and their implementations, 1 December 2026

The reader takes `trait` and `implement t for τ` with their items on a rail
([G11], [Y11]): `rail_block` takes the lines of the rail without it, and
`parse_lines` reads them as the declarations of a file are read, in a
`Block` that allows associated types and, in a trait, controls without a
body. `modules.rs` renames the trait, its bounds and the types of the items
(`self` and the associated types are no declarations of a file), checks
[U22] for the signatures of a `pub` trait and the bounds of a `pub`
declaration, and refuses an implementation in a file that declares neither
its trait nor its type ([U25]). `generics.rs` keeps each trait
(`Instances::add_trait`: each type and control once, a receiver, a written
contract) and each implementation (`add_implementation`: every member once,
one implementation for a trait and a type), and gives each control of an
implementation as a control of the program named `t⟨τ⟩.m`, `pub`, with
`self` and the associated types replaced and its types closed, beside the
trait's signature under the same replacement; `Elaborator::check_conformance`
compares the two ([U25]). Since the same day that includes the precondition
and the condition of each alternative, compared as text once the trait's
names of the parameters and the payload fields are replaced by the
implementation's, by position (`rename_expr`); the host signatures by which
a generic declaration is checked once (16.13) carry the trait's, so its
abstract instance proves the precondition and assumes the conditions
(`tests/generics/conditions.rails`, `reject_p3_trait_precondition.rails`).
An instance checks that each bounded type argument
has an implementation (in `resolve::Instances::instance`, which now gives the
clause of its refusal, and in `instantiate` for a struct named with its
types), replaces `p.x` by the implementation's type, and gives its bounds,
which the elaborator keeps by the instance's name. `Elaborator::trait_call`
makes a method call on a receiver whose type, or the type it borrows, is a
bounded type argument of the instance into a call of `t⟨τ⟩.m` with the
receiver first, in a decision, a capture, `forward` and a call statement
([U12], [U20]); a decision on it is a site named `m`, and so is now a call
statement, a capture or a `forward` on any control that has another name in
the core ([U1]). The formatter writes the items on the rail, each as a
declaration of a file, with their comments (`format_trait_items`).
Found on the way and fixed: a name bound `~` from the payload of a generic
callee was given the type of the template's payload (`[[item]]`), which the
instance does not declare; it takes the type of its value now.
Tests: `v2/tests/generics.rs` with `traits.rails` (10 runs: two
implementations, an instance at each, two parameters bound by one trait, a
borrow derived from parameters of other names, each form of call) and four
files of the corpus with implementations of its traits (18 runs; 15 of the
17 files read, `v2/tests/corpus.rs`), all accepted by the checker; 33
refusals, one for each way [U25], [G11], [Y11], [U22] and [U12] refuse a
trait or an implementation, the names and calls of the implementations'
controls, and a formatting that moves the comments of a trait with its items.
Each of 23 mutants (the call, the bounds of an instance, the receiver, the
bound checks, conformance, coherence, the file rule, the replacements, the
receiver rule, the wildcard of `forward`, the payload binder, the site, the
[U22] checks, the rail, the marks of comments, the effects) fails it.

### 16.13 Generic declarations checked once, 1 December 2026

Section 4 of the core checks a generic definition once, against its bounds.
`Instances::abstract_instances` names, for every generic declaration `f`,
its instance at the host resources `‹f.p›` (one for each type parameter, and
`‹f.p.x›` for each associated type of a bound), which have the kind `must`
and are not fault-releasable ([T1a]); each bound `t` of `p` gets an
implementation for `‹f.p›` whose controls are `extern` signatures, the
trait's with `self` and the associated types replaced. The resources and the
signatures are declared after the program that runs is complete, and the
instances are made as any other, in a second program,
`Elaborated::templates` (`resolve_templates`), which does not run.
`lib::load_surface_with_templates`, `load_surface_file_with_templates` and
`check_with_templates` give and check both; `load_surface` and
`load_surface_file` refuse a program whose abstract instances do not
resolve, and `script` and `vn2 check` check both programs. The reader's
[U11] does not ask for `▾` on a value of a stand-in resource, as it does
not on one of a type parameter (`generics::stands_for_parameter`). The
instance loop declares every instance named in a round before it
elaborates any, so that one names the structs and variants of another.
Every generic declaration of the corpus is accepted so (`ordering.txt`
alone gives 1,807 certificates with its driver). Three test files of
16.11 cloned or dropped a value of a parameter type and were accepted at
the types they were used at; they are rewritten, and the old forms are
refusals: `reject_o5_drop_parameter.rails` (its one instance, at `u8`,
passes the checker), `reject_c1_clone_parameter.rails` and
`reject_u12_unbound_method.rails` (neither declaration is used), and
`reject_u25_bound_not_trait.rails`. Test:
`each_generic_declaration_is_checked_once_as_its_abstract_instance_t1a`;
three mutants (no abstract instances, the stand-ins counted by [U11], the
signatures given bodies) each fail the tests.

### 16.14 Generic programs printed, 1 December 2026

The elaborated program names a template at each use (`pair {a, b}`,
`length_of(v)`, `choice.none`), and `resolve` asks for the instance that the
types of the use give (16.11). The core text has no templates, so
`vn2 print` and `vn2 expand` write `Elaborated::closed_program()`: a copy of
the program that `resolve` reads with a `closed::Recorder` between it and
the instances. The recorder records the instance named at each use, from
`instance` and from a true `instance_of`, by the address and the length of
the name's text in the tree that `resolve` reads; `closed::rename` then
gives each of those names in the same tree its instance, and refuses ([U24])
a use of a generic declaration for which none was recorded, rather than
write a template's name. Two places where `resolve` read a copy of the tree
read the tree now: `V.c` written as a field of the variant's name
(`build_variant`), and the index expressions of an assigned place
(`resolve_target`, `field_step`, `index_step`), which a copy had kept from
the recorder (`v[first_index(v)] ← 7` was refused so). The core reader
takes the names of instances (section 3). Test:
`a_generic_program_prints_as_core_text_that_reads_back_and_runs_u24`
(`v2/tests/generics.rs`): every generic file that runs is printed, read
back to the same text, and run with its directives, printed and expanded,
as the file runs; among them an instance of two types
(`excesses⟨up_to, by_length⟩`), an instance of an instance, a control of an
implementation in a decision (`measure⟨up_to⟩.size`), a constructor of a
generic variant with fields and without, a struct taken apart, and a call in
the index of an assigned place (`tests/generics/assigned_places.rails`).
`a_use_whose_instance_was_not_recorded_is_refused_u24` (in
`surface/closed.rs`) holds the refusal. Eight mutants each fail them (no
instance names read, no `.m`, `instance_of` not recorded, `V.c` or a
place's index built from a copy, an unpacked struct or a decision not
renamed, a template's name left).

### 16.15 The prelude held against the checker and the oracle, 2 December 2026

The contracts of the built-in operations are those of the corpus prelude
(core, section 6.6), which `resolve` gives without conditions and the
checker knows through its own facts (`apply_builtin_facts`, `shape_facts`).
`each_contract_of_the_prelude_is_proved_by_the_checker_and_holds_in_the_oracle_rs12`
(`v2/tests/corpus.rs`) reads `docs/v2/corpus/prelude.txt` and makes, for each
entry `f`, a control `the_f` with the entry's signature at `u8`, `u16` and
`u32` for its types `t`, `k` and `v`, whose body is `forward f(…)` (a
function `the_trim` whose result is `trim(text)`); an entry of checked
arithmetic, which the crate did not provide yet (core, section 6.6), was
declared to the host with its signature too, until section 16.32. The checker
accepts the program, so each condition of the prelude follows from what it
knows of the operation, and 19 runs (26 since the bulk operations of
section 16.16) through controls that own what the
operations borrow take every alternative of every operation, at each of
whose exits the oracle holds the condition of the prelude. The four entries
of checked arithmetic ran eight times through `oracle::run` with
`host::Arithmetic`, which `script` does not use; since section 16.32 they
are built in, and the eight runs are directives of the program (34 runs). The prelude did not state
the conditions that the checker gives `get`, `remove` and `entry_at`; it
does now (review RS12, corpus section 9). Nine mutants each fail the test.

### 16.16 The bulk operations, 2 December 2026

The author added `split_off`, `append` and `pop_first` to the built-in
operations on 2 December 2026 (core, section 6.6, with the contracts of the
prelude). `resolve` gives them as `BuiltinOp::SplitOff`, `Append` and
`PopFirst`, each with the collection as an exclusive operand and the place
as its target ([B5]); the Rails reader takes the method forms
`values.split_off(at)`, `values.append(other)` and `map.pop_first()` and the
calls ([U12]); a defined control of a file with one of their names is
renamed as for the others (`modules::BUILTIN_OPERATIONS`). `BuiltinOp::consumes`
says which operands an operation consumes (`other` of `append`), for the
layout of the erased semantics and of compiled code. The oracle and the
erased semantics do what section 6.6 says; `append` ends the execution
`exhausted` where the two lengths together pass the capacity of the run
(`Config::exceeds`). The checker knows each through `shape_facts`, which
now takes the operand terms and the payload terms: on `split` the vector is
`at` long and the tail has the rest, on `out_of_bounds` `at` is past the
end and the vector is as it was, `append` adds the length of `other`, and
`pop_first` is `pop` on a map. Compiled code (`emit_split_off`,
`emit_append`, `emit_pop_first` in `codegen.rs`) copies the tail into a
buffer of its length with one `memcpy` (with `at` zero the tail takes the
buffer, and the vector is left empty with no request), grows the vector
once for `append` (to twice its capacity, or to the length needed where
that is more) and copies `other` with one `memcpy`, freeing its buffer
(where the vector is empty it takes the buffer of `other` instead), and
moves the entries of the map down by one with `memmove` after the first is
taken out. A vector of capacity 0 that holds elements, which only a host
can give, is copied into a buffer of its own before it grows; no test
reaches that path.

`v2/tests/slice2/op_bulk.core` has the rule: 10 controls, 31 runs, each
alternative of each operation, the rotation by a split and a join, the
drain of a map, `append` at the capacity and past it, and a stuck run for
each condition that a program could get wrong (X7 where an obligation says
more than the contract, X2 where `other` is read after `append`). It is in
`RULE_FILES` of `checker_slice2.rs`, so the checker refuses exactly its five
controls with a stuck run and accepts the other five.
`v2/tests/slice2/checked_bulk.core` (7 controls, 26 runs, elements that own
storage) is accepted whole, so its runs go to compiled code in
`checked_core_programs_of_slice_two_run_natively_as_the_oracle_does`, at
`-O0` and `-O2`, with the allocations of each run counted: every path of the
compiled operations is taken but the one of the capacity 0 vector.
`v2/tests/slice2_surface/bulk_operations.rails` has the method forms and the
calls (8 runs, checked). Thirteen breaks each fail one of these tests
(scratchpad of the session, `bulk/breaks.py`).

### 16.17 An O(1) `take` in compiled code, 2 December 2026

Review finding RB15: compiled code moved the rest of a vector to the front
of its buffer at each `take`, so a loop that consumes n values by `take`
moved n(n − 1)/2 of them. Since this day the tail of `take` is the rest of
the same buffer. Its `data` is one element on, and its capacity is a tail's:
the top bit of `cap` is set (`vector_tail_bit` in `codegen.rs`; as a signed
number the capacity is negative), and the other bits count the elements
between the storage and `data`. A vector with a buffer of its own becomes a
tail one element from its storage, a tail goes one element further, and a
vector of capacity 0 (empty, or static from a host) stays at 0. A tail has
no room of its own. `push` finds it full (`len ≥ cap`, signed), and
`@vn2_vec_grow` moves it into a buffer of twice its length. `append` copies
it into a buffer of the length it needs or of twice its own. Both release
the old storage through `@vn2_vec_release(data, cap, stride)`. That helper
frees nothing for capacity 0, `data` for a buffer of its own, and for a tail
the storage `cap & ~tail` elements before `data`. The drop of a vector, a
`take` of an empty one, and the storage of `other` after `append` go through
it too. The tail of the last element is a tail of no element that keeps the
storage, as `pop` leaves it, so a loop that consumes a vector by `take`
tests its length once for each element, as Rust's `IntoIter` does. A first
lowering released the storage as soon as the last element was taken, with a
test of its own in each step, and was rejected by the measurement of
`experiments/partition` (1.267 times Rust's time on a complete partition of
4,096 values, against 1.138). `split_off` and `pop` keep the capacity they find, since
they keep the storage. A tail is copied by the same code that copies a
vector of capacity 0 before it grows (section 16.16), so that path is now
taken.

The C interface says how a host frees a vector that the module gave it:
the header defines `VN2_VEC_TAIL` and `vn2_vec_storage(v, element)`, which
gives the pointer to free (NULL for none). The drivers of the kernels under
`experiments/*/v2/` and the hosts of `backend_slice4.rs` free so. The bit
takes half the range of a capacity, as the allocations of Rust are limited
to `isize::MAX` bytes. Elements of size zero would reach it after 2^30
pushes on a 32-bit target. Compiled code has no capacity and reports no
exhaustion (section 8), and this is one more limit of that kind.

`v2/tests/slice2/checked_take.core` (9 controls, 29 runs, accepted whole)
starts each path from a tail. It consumes a vector to the end, takes a tail
of a tail, and grows a tail by `push` and by `append`. It appends a tail to
another vector, cuts one by `split_off` and empties one by `pop` before the
next `take`. It also rotates by takes and returns a tail to the caller. Its
runs are compiled in `checked_core_programs_of_slice_two_run_natively_as_the_oracle_does`
with the allocations of each run counted (40 at `-O0` and at `-O2`).
`a_host_frees_the_tails_that_compiled_code_gives_it_by_their_storage_rb15`
(`backend_slice2.rs`) compiles `v2/tests/slice2_surface/tails_to_a_host.rails`
with the C host `v2/tests/tails_host.c` at both widths, `-O0` and `-O2`. The
host's allocator puts guard bytes after each block, accepts a free only of
the start of a live block, and counts what is live at the end. The host
prints each vector it is given with what its storage is (`tail`, `own`,
`none`) and frees it by `vn2_vec_storage`. Fourteen breaks each fail one of
these tests (scratchpad of the session, `rb15/breaks.py`).

### 16.18 An O(1) `pop_first` in compiled code, 2 December 2026

A map of the crate is a sorted array of entries, and `pop_first` moved the
other entries down by one with `memmove` (section 16.16), so a drain from
the front moved n(n − 1)/2 entries: 23.9 times the time of a drain of
Rust's `BTreeMap` for 4,096 keys (`experiments/ordered_maps`). Since this day
the map that `pop_first` leaves is the rest of its buffer, a tail as `take`
leaves a vector (section 16.17), with the offset counted in entries. Map
insert finds a tail full (`len ≥ cap`, signed) and moves it into a buffer of
twice its length, or of four entries, before it adds an entry. A map of
capacity 0 that holds entries, which only a host can give, is copied the
same way; before, insert called `realloc` on its data. The drop of a map
releases its storage through `@vn2_vec_release` with the stride of an
entry. `get`, `entry_at` and `remove` read and move entries within
`data` and need no change. The C header has `vn2_map_storage(m, entry)`,
which gives the pointer a host frees, and the driver of
`experiments/ordered_maps` frees so. (Withdrawn on 9 December 2026: a host
drops a map by the accessor functions of its type, section 16.46.)

`v2/tests/slice2/checked_pop_first.core` (6 controls, 23 runs, accepted
whole) starts each path from a tail. It pops a tail of a tail, reads one by
`get` and `entry_at`, and removes from one. It inserts a key a tail has, and
inserts new keys before, among and after the others. It empties a map and
fills it again, and returns a tail to the caller. Its runs are compiled in
`checked_core_programs_of_slice_two_run_natively_as_the_oracle_does`
(25 allocations at `-O0` and at `-O2`). The C host of section 16.17 frees
the maps that `least` and `refill` of `tails_to_a_host.rails` give it by
`vn2_map_storage`, and sees an insert grow a tail into a buffer of its own.
Seven breaks each fail one of these tests (scratchpad of the session,
`rb15/breaks_maps.py`).

### 16.19 The names of instances in compiled code, 2 December 2026

The name of an instance has the types it is made at, `f⟨u8, string⟩`, and
the control of an implementation is `t⟨τ⟩.m` (sections 16.11 and 16.12).
`codegen.rs` wrote such a name into the symbols of the module and of its C
interface as it was (`@vn2_call_search__predicate⟨at_least⟩.test`), which is
neither valid LLVM IR nor an identifier of C, so no program with a generic
declaration compiled. Since this day a name enters a symbol through
`codegen::symbol_name`: a letter, a digit or `_` of ASCII stays as it is,
and any other character is written `_`, its code point in lowercase
hexadecimal, and `_`. `pair⟨u32⟩` is so `pair_27e8_u32_27e9_`, and
`ordering__comparator⟨ascending⟩.compare` is
`ordering__comparator_27e8_ascending_27e9__2e_compare`; a name of the core
text is itself, so no symbol of an existing program changes. LLVM would take
the names in quotes (`@"…"`), but a host's C code calls the same symbols,
and C has no such form. The rule covers every symbol that a name enters: the
entry `vn2_call_<name>`, the host control `vn2_ext_<name>` with
`vn2_start_`, `vn2_complete_`, `vn2_withdraw_` and `struct vn2_wait_` of a
host await, `vn2_release_<name>` of a resource, `vn2_struct_`,
`vn2_variant_` and `vn2_outcome_<name>`, and the tag constants
`VN2_<NAME>_<ALTERNATIVE>`, which take the symbol name in capitals. Since
another name could be written as the text that the rule makes of one,
`codegen::check_symbol_names` refuses a program in which two controls,
structs, variants, outcome types or resources would have one symbol name;
`emit_llvm`, the native harness and `vn2 emit-c` ask it first. The names of
resources and of host controls of a program are never those of instances
today, so their part of the rule is reached only by core text.

The native harness prints the end of each compiled run and reads it back as
a directive, and the reader of directives took no name with `⟨`, so a run
that ends with a value of a generic struct or variant could not be compared
either. It takes the name of an instance as one word now (section 6).

Tests: `the_library_runs_natively_as_the_oracle_does_phase_4`
(`v2/tests/corpus.rs`): the six files of `v2/tests/generics/` that run the
instances of the eight library files, 29 runs, compiled at both widths of
`usize` and at `-O0` and `-O2`, end each run as the oracle and the erased
semantics end it; `the_c_interface_of_the_library_names_each_instance_as_a_c_identifier`:
the header of each, at both widths, compiles with `-Wall -Wextra -Werror`
and declares the entries of an instance and of an implementation's control
by their symbol names; and
`a_name_enters_a_symbol_as_an_identifier_of_c_and_two_alike_are_refused`
(`v2/tests/backend.rs`): the rule on four names, a control named as an
instance beside one whose name only begins as its symbol does, the refusal
of two controls with one symbol name by `emit_llvm` and the native harness,
and a struct, a variant, a host control and two outcome types named as
instances, whose module and header compile and whose two compiled runs end
as the oracle's. Fifteen breaks each fail one of them (scratchpad of the
session, `names/breaks.py`).

### 16.20 A tail grows in its own storage, 2 December 2026

Sections 16.17 and 16.18 had a tail that needs room (for `push`, `append`
or map insert) copied into a new buffer, and its storage released. A tail
holds the storage of the vector or map it was taken from, and that storage
has room for `offset + len` elements, since `take` and `pop_first` only move
`data` on (the offset is the count in its capacity). Since this day such a
tail moves its elements to the front of that storage with `memmove` and
owns it, with capacity `offset + len`, so it has room for `offset` more, at
least one, and nothing is allocated (`@vn2_vec_front(ptr, stride)` in
`codegen.rs`, which a map shares, since it has a vector's layout). `push`
calls it from `@vn2_vec_grow`; `append` calls it first and then grows the
buffer as one of its own where `other` does not fit (`realloc` to twice
`offset + len`, or to the length needed); map insert calls it and then has
room. A vector or map of capacity 0 that holds elements (static, from a
host) is still copied into a new buffer, since its storage is not the
module's. It is what Rust's `collect` of the rest of a `Vec`'s `IntoIter`
does with its buffer. The rotation of the corpus library
(`experiments/sequence_storage`), whose `join` pushes onto the suffix that
`take` left, made a new buffer of 21,848 bytes for 4,096 values, written
for the first time in each rotation, and took 4,733 ns where the same
algorithm in Rust takes 2,098 (median of seven runs each, interleaved, by
the binaries of `experiments/sequence_storage/v2/measure.py`); with this
change it takes 3,238.

The capacities a host sees change with it (`tests/tails_host.c`): the tail
of `[1, 2, 3]` with two values pushed owns 6 places (3, then twice that),
where it owned 4; appended to, it owns twice its storage or the length
needed; a map tail with an entry inserted owns its storage and allocates
nothing. `checked_take.core` makes 32 allocations where it made 40, and
`checked_pop_first.core` 19 where it made 25. Every run still ends as the
oracle's, and the host's checking allocator still finds every block freed
once, from its start, with none live. Eight breaks each fail one of these
tests (the move to `data`, a capacity of the offset alone, the storage after
`data`, `push`, `append` and map insert copying a tail as before, `append`
checking room in the old capacity, map insert copying after the move;
scratchpad of the session, `front/breaks.py`).

### 16.21 A static vector or map is copied on its first take, 2 December 2026

`take` gave what it leaves a capacity by two selects on the capacity it was
given (section 16.17): `cap + 1` for a tail, the first tail `TAIL | 1` for a
vector of its own, and 0 again for a static vector (capacity 0, which only a
host gives: storage that the host keeps), whose tail stayed static. A loop
that consumes a vector by `take` carries the capacity from step to step, and
on Apple M2 the two selects made a chain of three cycles in each step (`cmp`,
`csinc`, `csel`), longer than the rest of a step of the rotation of the
corpus library. Since this day `take` copies a static vector into a buffer
of its own before it moves the first element out, in a branch that a loop
takes at most once, and the capacity it leaves is one select, `cap + 1` for
a tail and `TAIL | 1` for anything else, which the backend lowers to one
`csinc`. `pop_first` copies a static map the same way. A host that gives a
static vector or map gets back a tail of the copy, which it frees by its
storage as any other, and finds its own storage as it was. The rotation of
the corpus library (`experiments/sequence_storage`, the shape `rotate`) took
3,170 and 3,225 ns for 4,096 values with the vn2 of `d178e85`, and takes
2,601 and 2,515 with this change, in two pairs of runs of the experiment's
harness (45,305 and 45,664 ns against 34,060 and 33,220 for 65,536 values).
In the measurement of the experiment it takes 1.229 times the time of the
same algorithm written in Rust, which makes the same 10 allocations, where
it took 1.55 times.

The copy is a function of its own, `@vn2_vec_own(data, len, stride)`,
`cold`, `noinline` and of the calling convention `preserve_mostcc`. Three
other lowerings were measured on `experiments/partition`, whose library
shape consumes a vector by `take` and pushes each value onto one of two
vectors, each in three pairs of runs against the vn2 of `d178e85`
([`static-copy-lowerings.csv`](../../experiments/partition/results/v2/static-copy-lowerings.csv),
medians of three, a complete partition of 4,096 values):

- the copy written into the step (`malloc` and `memcpy`): 6,794 ns where
  `d178e85` took 5,941, since LLVM kept the count of bytes of the copy as a
  value of the loop and moved the pointers of the two vectors to the stack;
- one branch for the empty and the static vector together: 7,682 where
  `d178e85` took 6,158;
- the copy out of line, of the calling convention `fastcc`: 6,032 against
  5,941, but 17,087 against 16,429 on random values (4.0% more), since the
  call took the registers in which the step kept the limit and a constant;
- out of line and `preserve_mostcc` (the callee saves those registers, and
  the step keeps both): 6,007 against 5,909, 6,073 against 5,867 on a stop
  at the last value and 16,376 against 16,083 on random values, 1.7 to 3.5%
  more. That is the cost of the branch left in each step, and the lowering
  of this day; the shape stays within 1.2× of Rust on every input.

A capacity of a tail that holds the number of elements of its storage,
`TAIL | (offset + len)`, was tried too, by editing the IR of the rotation by
hand: `take` leaves such a capacity as it is. The rotation of 4,096 values
took 2,487 ns with it and 2,427 with the one select (3,161 with the two
selects, 2,064 in Rust; medians of 12 interleaved runs). It was rejected
since `pop`, `split_off` and `remove` change the length of a vector, so they
would have to change the capacity of a tail too (a select in every `pop`),
and `vn2_vec_storage` of the C interface would need the length.

Tests: `a_host_frees_the_tails_that_compiled_code_gives_it_by_their_storage_rb15`
(`v2/tests/backend_slice2.rs`): `tests/tails_host.c` gives `rest` static
vectors of one, two and three elements and `least` static maps, prints what
comes back (a tail, freed by its storage) and its own static storage after
them. Six breaks each fail it (the take using the static storage, the map
left on it, a copy of one element, a vector or map of its own copied too,
the tail of the copy static as before; scratchpad of the session,
`static/br/breaks.py`).

### 16.22 The names of fields and parameters in the C interface, 2 December 2026

Section 16.19 gave the declarations of a program symbol names; the header of
`vn2 emit-c` still wrote the names of fields and of parameters as they were
(review finding RB16). A name of the core is a word of ASCII letters, digits
and `_`, and three kinds of such word are no name of a C program there: a
word of C (`default`, `char`), a name that begins with `_`, which C reserves
or an implementation may use (`__attribute__`, `_Bool`), and a name of
capitals, digits and `_`, which may be a macro of the headers it includes
(`NULL`, `SIZE_MAX`) or of its own (`VN2_FAULT`). Since this day
`codegen::c_name` writes the first and the third with `_` after them
(`default_`, `NULL_`) and the second after `vn2` (`vn2__x`, `vn2_Y`), and
any other name as it is; a C host reads the fields of a struct by those
names. The parameters of a host await's request (`in_<name>`) keep their
names, which their prefix makes names of C.

Two names can still meet: `default` and `default_` are one name in C, a
parameter can be named as the slot of a result
(`out_<alternative index>_<alternative>_<field index>`, `out_fault`,
`out_terminated`), and the tag constants `VN2_<CONTROL>_<ALTERNATIVE>` are
written in capitals, so the constant of `a_b`'s `c` is that of `a`'s `b_c`,
controls `f` and `F` meet, and a control `vec` with an alternative `tail`
would redefine the header's `VN2_VEC_TAIL`. `codegen::check_c_names` refuses
such a program, naming both and the name in C, and `vn2 emit-c` asks it
after `check_symbol_names`. The module does not depend on these names, so
`emit_llvm` and the native harness do not ask it.

Test: `a_field_or_parameter_that_is_no_name_of_c_is_renamed_and_two_alike_are_refused_rb16`
(`v2/tests/backend.rs`): the rule on twelve names; a struct and a control
named by each kind, whose header compiles at both widths with `-Wall
-Wextra -Werror` and whose module a C host calls and reads by the new names;
`vn2 emit-c` writing that header and refusing a program; and six programs
refused, one for each way of meeting. Ten breaks each fail it (scratchpad of
the session, `rb16/breaks.py`).

### 16.23 One row for the case of a quotient, 3 December 2026

RC35, in part. Seed 376 of `vn2 fuzz --slice 4` reached the limit of [J6]
in the theory check, after 252,576 splits. The instance of [A7] for
`q = t ÷ k` had a row for each of its cases, `0 ≤ t` and `t ≤ 0`, where one
row decides the case: at `t = 0` both bands give `q = 0`. A name that
several quotients divide (`p1 ÷ 12`, `p1 ÷ 6`, `p1 ÷ 4`, …) has an instance
for each, and the instances of other names come between them in the order
of the diagram. So the diagram kept both rows of every such name open and
doubled at every row `t ≤ 0`, and every candidate had both rows of every
dividend. The second case says `t < 0` now, the complement of `0 ≤ t`
(facts.md change entry 18), and `Solver::instantiate_term` and the kernel's
`of_term` write the same instance. Seed 376 is accepted with 80 splits and
no Omega test.

Test: `the_quotients_of_one_name_keep_the_diagram_small_rc35`
(`v2/tests/checker.rs`), eight names each taken modulo 2 to 5 and added up,
run in the oracle and checked: 1.6 million nodes of diagrams before, about
133,000 now, and the bound is 300,000. It fails with the old instance in the
checker, in the kernel or in both (scratchpad of the session,
`a7/br/breaks.py`). On the mutants of slice 1 (`vn2 fuzz --seed 1 --count
25 --mutants`) every verdict is as before, with 11% fewer candidates and 8%
fewer nodes, and so in every campaign of the full gate but one: one mutant
of seed 39 of slice 4 that the checker rejected in seconds takes 9.5 minutes
now, and is still rejected (review, RC35). The reproducer of RC35 (then
`v2/tests/open/rc35_nested_calls.core`) still reached the limit, on one
candidate of 189 rows that neither the Omega test nor the splits decided
(review, RC35). Both are decided since 16.24.

### 16.24 The instances of the terms of a candidate, 3 December 2026

`Solver::search` (`v2/src/facts.rs`) conjoins, before the rows of a
candidate go to `lia::solve`, the instance of every term that they mention
and that the question has not added yet (`Solver.term_instances` maps a
term to its `Instance::Term`), and takes the next candidate. Before, an
instance was added only when a model failed it, and a candidate could name
a quotient or a product with nothing that bounded it: the theory check
spent its steps on unbounded rows (review, RC35; facts.md section 7, change
entry 19). The certificate names each such instance as it names those that
a model failed, so the kernel is unchanged.

The reproducer of RC35, now `v2/tests/kernels/nested_quotients.core`, is
accepted with no split, 229 theory checks and 507 certificates; the mutant
of seed 39 of slice 4 that took 9.5 minutes, now
`v2/tests/kernels/products_of_remainders.core` with a run stuck at its
obligation, is rejected by [P1] in 0.2 seconds. Tests:
`the_nested_quotients_of_rc35_are_decided` and
`a_product_of_remainders_is_bounded_before_it_is_checked_rc35`
(`v2/tests/checker.rs`). Five breaks, each caught: no instance added (the
search before), the instances of quotients and products alone, of ranges
alone, the instances marked added without being conjoined, and conjoined
with the candidate checked anyway. The full gate gave every verdict of the
one before but four: three mutants of seed 39 of slice 4 that timed out
are rejected with a stuck run, and a mutant of seed 21 of slice 2 that
was refused at the limit of [J6] is accepted; in every campaign the
theory checks are 24 to 28% fewer, and no Omega test is asked. The kernel
of RC22 (`v2/tests/kernels/exchanges.core`) needs no Omega test now, and
its test is `rows_that_kept_the_splits_are_decided_rc22`; the Omega test is
held by `a_condition_without_a_bound_is_decided_by_the_omega_test`.

### 16.25 A full vector grows by value, out of line, 3 December 2026

A `push` onto a full vector calls `@vn2_vec_grown(ptr %data, usize %len,
usize %cap, i64 %stride)`, defined `cold noinline` beside `@vn2_vec_grow`
(`emit_runtime_helpers` in `v2/src/codegen.rs`). It stores the three fields
in a slot of its own, calls `@vn2_vec_grow` on it, and returns the new data
and capacity as `{ ptr, usize }`; the `push` (`BuiltinOp::Push` in
`emit_operation_call`) stores them in its vector, whose address goes to no call,
so that the optimizer keeps the vector of a loop in registers. Before,
`@vn2_vec_grow(ptr %v, ...)` was called with the address of the vector and
inlined into every `push`; with the checks of RB17 it was large enough that
the loop that pushes was no longer inlined into its caller, and the loops of
`experiments/sequence_storage` took 13% to 41% longer than before those
checks (review, RB18). The length is the same after either helper, and
`append` and the map's insert, which grow in their own code, are unchanged.

Test: `a_loop_that_pushes_keeps_its_vector_in_registers_and_grows_out_of_line_rb6`
(`v2/tests/backend_slice2.rs`): a control that takes from one vector and
pushes onto another, compiled at `-O2` at 64 and 32 bits, has no `alloca`,
no call of `malloc` or `realloc` of its own, and a call of
`@vn2_vec_grown`. Three breaks each fail it (the call by address, as before;
the helper out of line by address; the helper by value inlined). The
measurements are in the two experiments' `results/v2/grow-out-of-line.csv`.

### 16.26 The variable that the Omega test removes next, 3 December 2026

`chosen` (`v2/src/lia/omega.rs`) orders the variables by a key: one
without splinters first, then the number of rows its sums add beyond those
they replace (pairs of a lower and an upper bound, less the rows with the
variable), then its splinters, then its pairs. Before, it took the fewest
splinters, then the fewest pairs. On a candidate of 40 rows of seed 9890
of slice 4 that held the band of a quotient its contradiction does not
need, the old order removed a variable with 2 splinters and 110 pairs of
21 rows, then others, and the rows grew to 1,826 with 81,086 splinters;
the question reached the limit of [J6] (review, RC38; facts.md section 7,
change entry 20). With the new order the candidate is refuted in 105,223
steps and the program (`v2/tests/kernels/nested_functions.core`) is
accepted with 192 certificates. No proof step and no part of the kernel
changed. Tests: `the_rows_that_a_removal_adds_are_weighed_before_its_splinters_rc38`
(the 40 rows, in `omega.rs`) and `the_nested_functions_of_rc38_are_decided`
(`v2/tests/checker.rs`); both fail with the old order and with the
splinters weighed before the rows.

### 16.27 The limits of a type, 3 December 2026

The first form of phase 5 ([E-Limit] of the core; corpus limit O13).
`resolve.rs` reads `τ.min` and `τ.max`, for an integer type `τ` that is no
name in scope, where the reader gives a field of a name (`limit`, in
`kind`, `leave_kind` and `build`): the limits of the fixed widths are
integer literals, and `usize.max` is `typed::Expr::UsizeMax`. The oracle
gives it `Config::usize_max`, the erased semantics the greatest word of its
width, the checker the term of [A2] (`Solver::usize_max_term`, whose
instance bounds it), and compiled code the greatest `usize` of the target.
A limit at another type is refused by [C1]. Tests:
`tests/slice1/e-limit.core` (12 runs, through functions too),
`reject-c1-limit-type.core`, `tests/slice1_surface/limits.rails`,
`the_limits_of_a_type_are_its_least_and_greatest_value_e_limit_a2`
(`tests/checker.rs`, three pairs in the oracle and the checker) and
`the_limits_of_a_type_run_in_compiled_code_as_in_the_oracle_e_limit`
(`tests/backend.rs`, `tests/slice1/checked_limits.core` at both widths).
Seven breaks were caught by them.

### 16.28 Recursion, 3 December 2026

The second form of phase 5 (section 6.6 of the core; corpus, section 5).
The crate ran, checked and compiled a control that reaches itself before
the core said what that is: the oracle and the erased semantics push an
activation with its own scopes at every call, the checker holds each call
to the callee's contract whatever the callee is, and compiled code makes a
call of the machine. What was owed was the text and its tests:
`tests/slice1/e-recursion.core` (16 runs: direct recursion 5,000 deep, two
controls that call each other, an activation's own local beside the inner
one's, a recursive call in each turn of a loop, a precondition broken three
calls down, stuck X7 E-Call, an exit condition broken by the innermost
exit, stuck X7 E-Exit, and a recursion without end that runs out of fuel),
`tests/slice1/checked_recursion.core` (15 runs, accepted whole, 59
certificates: through a loop body and through a capture too),
`tests/slice1_surface/recursion.rails` (the effect of an extern reaches two
private controls through their cycle, each inferring it from the other, or
the run is stuck at [E-Effect]), `tests/slice4/checked_recursive_await.core`
(an async control that awaits itself in a root and in two members of a set,
whose order the host's choice changes),
`a_recursive_call_is_checked_against_the_contract_of_its_callee_e_call_p3_p4`
(`tests/checker.rs`, three pairs in the oracle and the checker) and
`recursion_runs_in_compiled_code_as_in_the_oracle_e_call` (`tests/backend.rs`,
the checked file at both widths). Before, `tests/slice4/
checked_stop_nested_recursion.core` already stopped a member in the middle of
its own recursion natively (RB9). The expansion of Theorem 4 keeps a
decision on a control that reaches itself (RB8):
`theorem_4_expansion_preserves_checking_and_semantics` (`tests/backend.rs`),
which expands every Rails file of slice 1, now asks that the decisions it
keeps are exactly those on the three recursive controls of
`recursion.rails`, and that no other decision on a defined control is left.

On the way the oracle was found to take time quadratic in the depth of a
run (RO19 of the review): `TagTable::access` scanned every tag ever made.
It keeps the tags of each root (`by_root`) and the children of each tag
(`children`) now, and looks only at the tags of the root of the place:
`a_deep_recursion_runs_in_time_linear_in_its_depth` (`tests/conformance.rs`)
runs 200,000 activations, about 4 s in a debug build.

Since 4 December, the phase 5 generator sometimes gives a synchronous
control with scalar arguments a depth parameter with an upper bound
between two and five. The control calls itself with the depth reduced by
one or two, forwards the selected outcome and its payload, and runs its
original body at the base case. The test
`generated_recursive_calls_run_and_forward_the_base_outcome`
(`v2/tests/harness.rs`) enters three generated controls at zero and at
two. It checks their observations in both interpreters and requires an
extra call at depth two. It catches a generator that skips the recursive
branch or forwards the depth unchanged.

On 4 December 2026 the author extended [E-Exhaust] to storage refused
for a function or control frame. After argument evaluation and the entry
precondition, refusal ends the run before the callee starts. Earlier host
events remain in the trace. A function used only in a proof formula
denotes its body under [E-Formula]. It makes no frame request.

In the interpreter profile, `vn2 run FILE ENTRY --refuse-frame NAME N`
grants the first `N` frames of that name and refuses the next. The entry
control counts. The same profile applies under `--erased`. In
`v2/tests/frame_storage.rs` the effectful runs distinguish entry, a
nested function, a recursive control and defined activations created
by run, await and spawn. A call whose frame is granted returns its value.
Theorem 4 permits expansion to remove a frame: a refused call to
`leaf` ends the original run after one event, and its expansion returns
the same payload that a fully granted run returns, after two events.
A refusal inside the call that remains in the expansion takes effect
after those two events. These counts describe the instrumented host.
The native harness accepts the same profile
(`emit_native_harness_with_frame_refusal`). It requests a frame after
evaluating the operands of an executable function, a defined decision,
capture or spawn, and before entering a harness root. Resuming a suspended
activation uses the frame it already has. All fifteen cases run natively at
both widths of `usize`, at `-O0` and `-O2`. The 60 end results and trace
prefixes agree with both interpreters. The ordinary harness emits the
extra calls only when the profile specifies a refusal. The physical limit
of an operating-system thread stack was measured on 13 December 2026: a
recursion past it ended the process on `SIGSEGV`, not `exhausted` (review
finding RB30, closed the same day by section 16.198).

### 16.29 Equality on structs and variants, 3 December 2026

The third form of phase 5 (corpus, section 5: the parser compares a token
with the punctuation it expects). The crate compared such values already:
`resolve.rs` gives every struct and variant a flag `comparable` (every
field compares, and a struct is no view), the oracle compares values
whole, the checker makes `=` an equality of terms and gives the fields of
two equal structs ([A4], `ensure_struct_fields`), and compiled code calls
`@vn2_eq_<type>`, field by field. What was owed was the rule and its tests.
The core has [E-Compare] (section 6.4) and a sentence of [C1] on the types
that compare, and the oracle counts [E-Compare] for `=` and `≠`. Tests:
`tests/slice2/e_equality.core` (21 runs: copy and non-copy structs and
variants, strings in fields, a borrow compared as what it refers to,
through a function, and an operand that has moved, stuck X2 E-Var), held
against the checker control by control (`RULE_FILES` of
`tests/checker_slice2.rs`: 6 accepted, the stuck one refused);
`tests/slice2/checked_equality.core` (16 runs, accepted whole), which the
whole-file native test of `tests/backend_slice2.rs` runs, two strings that
`trim` builds for a comparison among them (4 allocations, each freed: the
leak test sees all four runs leak where releases are taken out); seven
refusals by [C1] (`reject_c1_compare_*.core`: a vector, a struct with a
map, a variant with a vector, a resource, a captured outcome, a view, two
struct types with the same fields); `tests/slice2_surface/equality.rails`
(a token compared with a constructor, as the corpus parser does); and
`a_test_of_equality_on_structs_and_variants_gives_its_facts_e_compare_a4_a5`
(`tests/checker_slice2.rs`, four pairs in the oracle and the checker:
which alternative a test selects, equal structs have equal fields, structs
whose fields are equal are equal, two constructors are two values).

Six of seven breaks were caught: the oracle comparing only the kind of two
values, no count of [E-Compare], vectors that compare, a struct that
compares whatever its fields, compiled code comparing the first field only,
and the checker reading `=` on data as `≠`. The seventh is not caught: the
checker without `ensure_struct_fields`, which makes a term for each field
of both sides of an equality of structs, gives every one of these programs
the same verdict, since their conditions name the fields that matter; no
program was found whose verdict depends on it.

### 16.30 `box⟨τ⟩`, 3 December 2026

The fourth form of phase 5 (corpus, section 5: the parser builds a tree whose
nodes hold their operands in boxes, and the interpreter walks it through a
borrow). The core has the type `box⟨τ⟩` and the expression `box(e)`, and
[E-Box] says that a box is the value it holds, kept in storage of its own:
the semantics does not tell the storage from the value, so a value of type
`box⟨τ⟩` is a value of `τ` and no step of a path goes into a box (section
6.1). [T1] gives a box the kind of what it holds and never `copy`, and lets a
struct, a variant or an outcome type contain itself inside one; [W13] says
that no borrow refers to a box; [C1] says where a box stands for what it
holds (the base of a field or an index, the place of `len` and of a borrow,
the operand of a decision) and that elsewhere it is a value of its own type.
Section 11 of the core lists the three choices the corpus leaves open.

In the crate: `typed::Type::Box` and `Expr::Box` (`box(e)`), with
`Type::unboxed`; `resolve.rs` reads a box as what it holds with an explicit
`Expr::Unbox` (the base of a field or an index, the place of `len`) and
`PlaceStep::Unbox` (`lent_place`, `unbox_place`: a borrow of a box, a field
or an element through one), so that the lowering cannot miss one; a decision
through a borrow types a boxed payload field as `&τ` or `&~τ`
(`Operation::contract`, the decision in `resolve.rs`, the Rails reader), and
a decision by value keeps the type of its operand. The oracle and the erased
semantics evaluate `box(e)` and `Unbox` as the value inside and take no
runtime step for `PlaceStep::Unbox`; the oracle counts [E-Box] and gives an
element out of range in a formula the first constructor of a variant that
does not hold itself (`default_value_within`; before, a variant whose first
constructor holds itself would recur without end). The checker makes the
term of a box the term of what it holds (`translate_term`, `translate_place`,
`functional_update`; `SortTag::from_type` unboxes), and its loans and frozen
places pass over the step. The readers: `box⟨τ⟩` and `box(e)` in the core
text, `box<τ>` and `box(e)` in Rails, printed back by both. Compiled code
refused a program that named a box until section 16.31 (a stand-in,
`codegen::refuse_boxes`, now gone).

Tests: `tests/slice2/e_box.core` (18 runs: the corpus shapes, a decision
through a borrow that lends a boxed field, `box(e)` building a tree from the
inside out, a field, `len` and a borrow of a local box, a decision by value
on a box, a box of a vector lent to `push`, a clone and a comparison of
boxes and of chains through every box, an element out of range of a vector
of a recursive variant in a formula, and four stuck runs: a box read after
it moved, after a decision took it apart, a value read after `box` consumed
it (X2 E-Var), and a box of a resource left at the end of its scope (X5
E-Scope)), held against the checker control by control (`RULE_FILES` of
`tests/checker_slice2.rs`: 12 accepted, the 4 stuck ones refused); six
refusals (`reject_c1_box_for_value`, `reject_c1_value_for_box`,
`reject_c1_box_arithmetic`, `reject_w13_borrow_of_box`,
`reject_w6_borrow_in_box`, `reject_t1_copy_with_box`);
`tests/slice2_surface/boxes.rails` (the expression tree of the corpus in
Rails, checked whole); and
`a_box_is_the_value_it_holds_for_the_facts_and_the_loans_e_box`
(`tests/checker_slice2.rs`, three pairs and one accepted program in the
oracle and the checker: a fact of a value holds of its box, a borrow of a
box ends at a read of the box, a borrow of one field of a boxed struct
leaves another to be read, and a boxed payload lent by a decision is held
to the callee's precondition).

Eight of nine breaks were caught: a decision through a borrow that lends a
boxed field as the box, a box that is `copy`, the term of `box(e)` taken as
zero, the oracle not moving the operand of `box`, the checker reading it, the
loans of the checker not passing through a box (caught only after the
program with two fields was added: without it the checker is coarser, not
wrong), a borrow of a box that keeps the box, and the default value of a
variant that does not stop at itself (the stack overflows). The ninth is not
caught: the Rails reader recording a boxed payload of a borrowed decision as
`&box⟨τ⟩`, since `resolve` gives the payload its type whatever the reader
records. With boxes the corpus parser (`programs/parser.txt`) reads, and
the checker accepts it whole (265 certificates); the interpreter stopped at
`checked_add`, the checked arithmetic of the prelude (`NOT_YET` of
`tests/corpus.rs`), until section 16.32. Not done: compiled code (section
16.31 does it), the generator, and runs of the corpus parser in the oracle.

Since 4 December the seeded host and the entry sampler draw the type inside
a box (review RG16). Within one candidate value they admit up to sixteen
revisits to a boxed type on the current path. A recursive declaration
with no leaf supplies no input. This is a sampling bound. The core places
no such bound on values. The two tests in `v2/tests/boxed_host.rs` cover
both kinds of inputs and a recursive outcome.

The phase 5 generator declares a recursive variant in some programs.
Its leaves have an integer type from the program's palette. Each branch
holds one to three boxed children. A generated control takes a box apart
and follows a child selected for that program. In ordinary bodies, a
generator step builds a tree up to three branches deep from the scalar
expressions available there and binds the leaf returned by the control.
`generated_boxed_trees_return_the_selected_leaf` distinguishes each
child and each arity using two-level inputs with distinct leaves. The
phase 5 harness also requires a run that executes [E-Box]. A generator
that declares a tree and never builds one fails that check.

Over seeds 1 to 900, `vn2 fuzz --slice 5 --count 900 --seconds 10`
checks all 900 programs and gives 131,268 oracle runs with the same
observations under the erased semantics. Every listed construct occurs,
including box construction and a field of the enclosing variant's boxed
type. Of those runs, 2,639 end exhausted.

The first native campaign over seeds 1 to 300 had two findings at seed
125 (review RB20). Its control computes `i16.min mod -1`. The mathematical
remainder is zero. LLVM leaves signed remainder undefined if the quotient
overflows, so the emitter selects divisor one for signed divisor minus
one. The other signed divisors and unsigned remainder keep their ordinary
lowering. After the repair all 228 native runs of that seed agree with the
oracle at both widths and both optimization levels. The rerun of
`vn2 fuzz --slice 5 --seed 1 --count 300 --seconds 10 --native` gives
87,456 matching compiled runs, including 1,630 exhausted runs, and
160,958 allocations. The instruction's
operand requirements are in the [LLVM Language Reference](https://llvm.org/docs/LangRef.html#srem-instruction).

### 16.31 `box⟨τ⟩` in compiled code, 3 December 2026

A box is a pointer to storage of its own that holds its value
(`llvm_ty` gives `ptr`, the C header `τ *`). `box(e)` asks `malloc` for the
size of `τ`, checks the answer as every request does (RB17: a refusal ends
the execution `exhausted`), and stores the value there. `PlaceStep::Unbox`
and `Expr::Unbox`, which `resolve` writes wherever a box is read, lent or
taken apart as what it holds (section 16.30), load the pointer: a field, an
element, `len` and a borrow go through it. A decision by value on a box
loads the value out of each box around it and gives each storage back
(`IrEmitter::out_of_boxes`); a decision through a borrow lends a boxed field
as the address of what the box holds. The helpers of each type have a box
case: equality and the order of map keys compare what two boxes hold, a
clone asks for new storage and clones what the box holds into it, and the
destruction and the release ([T2], [T3]) destroy or release what the box
holds and then free its storage. The harness builds a box of a value that a
run is given or a host answers in storage of the host's own, prints a box as
what it holds, as the oracle writes it, and follows a box in a place that a
host lends (`emit_host_place`); the script reads such a place through a box
too (`resolve_answer_value` in `script.rs`: `&w.inner.at` for a field `inner
: box⟨named⟩`, where it refused the step). A box that no name holds is a
temporary: once its value is read its storage is given back
(`rooted_in_name`), and a struct that no name holds is destroyed once a field
of it is read, which compiled code did not do (RB19, found here; [E-Temp]).
The IR of a program without a box is as before, byte for byte: the kernels
of `experiments/` and every checked file of the suites, at both widths, were
compared with the vn2 of `4baabcc`.

Tests: `tests/slice2/checked_box.core` (30 runs, 210 certificates, the
checker accepts it whole: the controls of `e_box.core` whose runs end, a box
of a box, a vector of boxes, a map whose keys are boxes, an assignment to a
box and to a field through one, a box left at the end of its scope on each
history, a box given to a host and given back, a host that lends a box and
a place within one, a fault that releases what a box holds, and the
temporaries of RB19) in
`checked_core_programs_of_slice_two_run_natively_as_the_oracle_does` (69
allocations at each level, every one released) and in
`a_refusal_of_storage_ends_a_run_exhausted_in_compiled_code_rb17` (49
requests, each refused in turn, each ending its run `exhausted`);
`boxes_run_in_compiled_code_as_the_oracle_runs_them_e_box`
(`tests/backend_slice2.rs`: the 14 runs of `e_box.core` that end, the 30 of
`checked_box.core` and the 4 of `slice2_surface/boxes.rails`, at both widths
and at `-O0` and `-O2`, against the oracle and the erased semantics, and the
production lowering of each). Eighteen breaks each fail one of them: a box
destroyed without freeing its storage or without destroying what it holds,
released without releasing what it holds, a clone that shares the storage,
boxes compared or ordered by address, an unbox step or the place of an unbox
without the load, a decision by value that keeps the storage, a boxed field
lent as the box, `box(e)` without the check of its storage, a box of the
harness left null, a box printed as nothing, the temporary struct and the
temporary box left live, a host's place that does not follow a box or stops
at one, and the script that does not read a place through a box.


### 16.32 Checked arithmetic, built in, 3 December 2026

`checked_add`, `checked_sub`, `checked_mul` and `checked_div` are built-in
operations of the crate (`BuiltinOp::CheckedAdd` and the others), as
section 6.6 of the core lists them since the author's choice of 2 December
2026. `resolve` types the two operands as those of an arithmetic operator
([C1]: the type of either, `u32` where both are literals, integers only)
and gives the contract of the prelude at that type: `sum`, `difference`,
`product` or `quotient` with a field `value` of that type, and `overflow`.
The Rails elaborator takes them as calls and in the method form
(`high.checked_sub(low)`), and `modules.rs` renames a defined control with
one of their names, as it does for the other built-in operations. A program
that declares one as an `extern control` keeps that control ([U23]), which
`host::Arithmetic` answers.

The oracle computes on mathematical integers and selects the first
alternative where the number is a value of the type (`Config::fits`); a
divisor of zero is stuck by the precondition (`X7 E-Extern`). The erased
semantics computes on the words of the machine: it reads the two words as
numbers of the type and tests the result against the range of the type.
The checker knows `value = a + b` on `sum` and `value = a - b` on
`difference`, the conditions of the prelude, after a decision and after a
capture ([I12]); it requires `b ≠ 0` at `checked_div`, at a decision and at
a capture ([P3]), and knows it afterwards. `product` and `quotient` give
only the range of their type, as the prelude gives them no condition.
Compiled code calls `llvm.{s,u}{add,sub,mul}.with.overflow`, declared where
a program uses one (`RuntimeRegistry.needed_intrinsics`); a quotient of a
signed type overflows only as `min / -1`, which it tests, dividing by 1
there so that no `sdiv` overflows, and the checker has proved that the
divisor is not zero. The IR of a program without checked arithmetic is as
before: 200 emissions, of the kernels of `experiments/` and of the checked
and surface files of the suites at both widths, are byte for byte those of
the vn2 of `0bacd3d`.

Found on the way: RO20 (review). `resolve` named the outcome type of a
captured operation by the operation, so `checked_mul` captured at `u8` and
at `usize` gave both captures the type of the first, and the program was
refused by [C1]; the same held for any built-in operation captured at two
types. The outcome type of a contract is the one with that contract now
([C4]), and a second one for an operation is named with its payload types
(`checked_mul⟨usize⟩`).

With checked arithmetic the corpus interpreter reads, and the checker
accepts it whole (375 certificates): every one of the 17 files of the corpus
reads (`the_files_of_the_corpus_read_rs1`, where `NOT_YET` named the
interpreter).

Tests: `tests/slice2/op_checked.core` (40 runs: each operation at several
types, both alternatives, the edges of the types, the truncation of a
quotient, `min / -1`, a divisor of zero at a decision and at a capture
(stuck `X7 E-Extern`), a wrong statement on `sum` and on `overflow` (stuck
`X7 E-Oblige`), literals alone at `u32`, and one operation captured at two
types), among the rule files of `checker_slice2.rs` (four controls refused
where a run is stuck, eight accepted); `reject_c1_checked_types.core` and
`reject_c1_checked_text.core`; `checked_arithmetic.core` (43 runs, 417
certificates, accepted whole: the four operations at each of the nine
integer types, at the edges of each, `usize` at the width of the target, a
string that `trim` made released, and a capture at two types) in
`checked_core_programs_of_slice_two_run_natively_as_the_oracle_does` (3
allocations at each level) and in
`checked_arithmetic_runs_in_compiled_code_as_the_oracle_runs_it`
(`tests/backend_slice2.rs`: its 43 runs and the 36 of `op_checked.core`
that end, at both widths and at `-O0` and `-O2`, against the oracle and the
erased semantics); `slice2_surface/checked_arithmetic.rails` (8 runs, calls
and method forms, 25 certificates); and the prelude test, whose checker
proves the conditions of `sum` and `difference` and the precondition of
`checked_div` through the declarations of the prelude (34 runs).
Fifteen breaks each fail one of these tests: the oracle's test of the range
inverted, the erased semantics' range one short and its sum a difference,
the checker without the fact of `sum`, with `a - b` for it, and without
[P3] at a decision and at a capture, the prelude's `difference` given
`a + b`, a signed sum as an unsigned one, a quotient without its test of
`min / -1`, the alternative inverted, RO20 undone, literals alone at `i64`,
the method form gone, and the intrinsics left undeclared. The last passed
at first, since Apple clang 21 declares an intrinsic that it meets and an
older clang refuses the IR; the native test reads the IR for the
declaration of each intrinsic it calls now.

### 16.33 The parser and the interpreter of the corpus run, 3 December 2026

`programs/parser.txt` and `programs/interpreter.txt` were the last programs
of the corpus without runs. `tests/corpus.rs` gives them runs as it gives the
settings application and the retry client: `PARSER_RUNS` (23) on the parser,
whose entry `parse` takes a vector of tokens, and `INTERPRETER_RUNS` (21) on
the interpreter, whose entry `compute` takes a tree of the parser's type. The
interpreter imports the parser as `syntax`, so its types are `parser__expr`
and `parser__op` in the core program ([U22]: a file that another imports
names its declarations `stem__name`), and its runs name them so. The
expected ends were derived by hand from the grammar and the rules before
they were run; the oracle and the erased semantics gave each.

The parser's runs take each rule of its grammar, the precedence of `*` and
`/` over `+` and `-`, their grouping to the left, a negation of a
parenthesized sum, a `let`, and every way it ends: `trailing` with the
position of the first token left over, and `unexpected`, `unclosed` and
`ended` from each place that gives them (an operator or a mark where a
factor belongs, a `let` without a name, `=` or `in`, a group not closed by
`)` or closed by another mark, input that stops after an operator or a
`let`). The interpreter's runs take each operator, checked arithmetic at the
limits of `i64` (a sum, a difference, a product and `min / -1` that
overflow, a product that just fits, a quotient truncated toward zero), a
negation of `i64.min`, a division by zero, a name that no `let` binds, a
`let` within the bound value of another, a name shadowed and the outer
binding given back after the body, a name that a `let` bound and removed
again, and an error in a bound value and in a body.

The checker accepts both whole (the parser with at least 250 certificates,
the interpreter with at least 350), and
`the_parser_and_the_interpreter_read_check_and_run_rs1` asks that the runs
end in the oracle as written and in the erased semantics alike.
`the_parser_and_the_interpreter_run_natively_as_the_oracle_does_phase_4`
compiles both programs as `compiled_as_the_oracle_runs` compiles the
others, at both widths of `usize` and at `-O0` and `-O2`, and asks that each
run ends as in the oracle and the erased semantics with every allocation
released: the boxes of a tree, the strings of its names and the map of the
interpreter's scope. No construct of the two programs needed a change to the
crate. Five breaks each fail one of the two tests: unit variants compared
by `sle` in compiled code (the parser's `is_mark`), `remove` on a map that
removes nothing (the interpreter's run with a name bound and removed again),
a signed quotient without its test of `min / -1`, a box whose storage is not
given back (a run that leaves an allocation live), and the oracle's
difference reversed.

### 16.34 A loop whose latch exits, 3 December 2026

`owned_fold`'s one case past 1.2× was the layout of its loop (section 7 of
the review, RB6): the block of `↑ more(i + 1, next)` computed `i + 1`, so the
latch of the loop did not exit, and LLVM rotated the loop, moving the test of
the length to the bottom and making the end at the first reading a taken
branch. `codegen.rs` now computes such an operand at the entry of the loop's
body (`loop_invariant_operands`, `computes`, `cheap`): an operand of an `↑ ℓ`
that computes (it is more than a name or a literal) from parameters of ℓ
that are not `~` and from literals, by negation, `¬`, `+`, `-`, `*`, a
comparison of scalars, `∧` and `∨`. A parameter that is not `~` keeps its
value through the body ([W8]), so the value at the entry is the value at
the `↑`, and none of those operations traps or calls, so computing it on a
path that does not reach the `↑` changes nothing. A division or a remainder
stays at the `↑`, since its divisor may be zero on such a path. The block of
the `↑` then only loads and stores the parameters, LLVM folds it into the
block before, the latch exits, and the loop stays as written, as Rust's
iterator loops do. Computing the operands before the branch of the test that
precedes the `↑` was tried first and did nothing: InstCombine sinks an
instruction into the block of its one use when that block's only
predecessor is the instruction's own block, so the addition went back into
the `↑`. A unit with a frame of its own (a task member, or an activation that
a member awaits) returns at each await and comes back through a resume label
inside the body, which the entry of the body does not dominate, so such a
unit computes every operand at its `↑`.

`tests/slice1/checked_loop_latch.core` has four loops, each accepted by the
checker: the fold of `owned_fold`, a loop that assigns its `~` counter
before `↑ walk(i + 1, steps + 1)` (so `i + 1` stays and `steps + 1` moves),
an `↑` of an outer loop from within an inner one, and `↑ halve(k / 2,
steps + 1)`. `the_operands_of_an_again_are_computed_at_the_entry_of_its_loop_rb6`
(`tests/backend.rs`) runs its 15 runs in compiled code as in the oracle at
both widths and both levels, and asks of the emitted IR that every block
that branches back to a loop's entry only loads and stores in the fold and
the nested loops, that the assigning loop keeps one addition there and the
halving loop its `udiv` and no addition. Four breaks each fail a test: no
operand computed at the entry (the IR of the fold), a `~` parameter taken
for fixed (the runs of the assigning loop), a division taken for cheap (the
IR of the halving loop), and operands computed at the entry in a unit with a
frame of its own (`checked_member_await.core`, whose member loops over an
await, in the whole-file test of slice 4, where clang refuses the IR).

With the latch alone, `find_valid` of `first_match` took up to 1.056 times as
long as before: unrotated, the load of the data pointer of the borrowed
vector stayed in the loop, since LLVM moves a load ahead of a test only from
memory that it knows it may read. A parameter of a control that borrows a
scalar, a string, a vector or a map carries the `align` and the
`dereferenceable` of what it borrows since then (`borrow_attributes`), in the
control and in its C entry: what it borrows is a place that outlives the
call, and nothing that the call does frees it, since the callee reaches it
only through the borrow ([B1]), and a write or a push changes it in place.
Both loads of the vector then leave the loop. A borrow of a struct, a variant
or an outcome carries none yet (a struct does since 14 December, section
16.211).
`a_borrowed_parameter_is_aligned_and_dereferenceable_for_the_call_rb6`
asks for the attributes of seven
parameters at both widths, in the control and its entry; four breaks each
fail it (no attributes, maps left out, none in the C entry, a vector given the
size of a pointer). `slice_three_phase_4_ir_and_c_abi_erasure`
(`tests/backend_slice3.rs`) asked for the text `ptr noalias %p0` of an `&~u32`
parameter; it asks for `ptr noalias align 4 dereferenceable(4) %p0` now, the
`noalias` it held and the attributes beside it.

Measured against the build before them, four rounds of each kernel's
`measure.py` with the two compilers alternating
(`experiments/owned_fold/results/v2/latch-pairs.csv`): the fold of
`owned_fold` that ends at its first reading takes 1.243 ns where it took
1.555, 1.010 times Rust's time where it took 1.247, and the other kernels are
within 0.91 to 1.04 of before but for a partition that stops at its first
value (21.7 to 23.7 ns, 0.075 times Rust) and `lower_bound` and
`upper_bound` of `ordered_bounds` at 4,096 values (1.04 to 1.09), whose loop
is the same instruction for instruction at another address: with every block
aligned to 64 bytes in both builds they are within 0.98 to 1.02
(`experiments/ordered_bounds/results/v2/placement-latch.csv`). The four
native campaigns of the full gate give their files of the last full gate
byte for byte, before the attributes and after.

### 16.35 Storage in the mutation audit, 4 December 2026

Section 8 records the author's decision to classify ordinary executions
and document a distinguishing storage refusal separately. The two length
probes in `the_audit_separates_an_unused_vector_from_its_storage_request`
(`tests/audit.rs`) witness the storage difference for seed 27, mutant 336.
Each accepts the actual vector length and rejects the opposite length.
The unchanged program and the mutant both return `high {}` with storage
available. Section 3 of the review gives the phase 5 draw and its counts.

### 16.36 Outcome types in run directives, 4 December 2026

Section 6 specifies how the directive reader resolves an outcome literal.
The conformance file `v2/tests/slice2/scripted_outcome_types.core` uses two
contracts with `same` and `off` in opposite orders. It exercises entry
arguments, host answers, expected returns and both sides of a trace event.
The test `scripted_outcomes_are_read_in_the_declared_type_ro21` also rejects
an alternative belonging to the other contract and an incorrect trace.

### 16.37 Conversions between integer types, 7 December 2026

`τ(e)` converts an integer to the integer type `τ` ([E-Convert] of the
core; the spelling is the author's choice of 7 December 2026). The readers
already parse it as a call, so neither reader changed: `resolve` reads a
call of an integer type's name as a conversion where no function of that
name is declared (`Typer::conversion`, as `trim`), types the operand as an
integer of its own type, or as a literal of `τ` where it has none, and
builds `typed::Expr::Convert(operand, τ)`. The oracle is stuck
(`X7 E-Convert`) where the number is not a value of `τ` (`Config::fits`),
in a body and in a function, and counts `E-Convert`; in a formula a
conversion is the same integer ([I6], [E-Formula]). The erased semantics
extends the word by the sign of its source and keeps the bits of the target
(`Arith::convert`), as [R2] says release code does; its runs of
`tests/slice1/e-convert.core` that the oracle finds stuck give the cut
word (`erased narrow(300)` is 44). The checker translates a conversion as
the term of its operand ([I6]), folds it as a constant ([I3]), gives it the
interval of its operand ([A9]), and asks [P5], that the term lies in the
range of `τ`, unless every value of the source type is one of `τ` for every
`usize.max` that [A2] allows (`converts_every_value`: `u32` to `usize` and
`usize` to `u64` need no proof, `u64` to `usize` and `usize` to `u32` do).
Compiled code extends by `sext` or `zext` as the source is signed, cuts by
`trunc` and keeps a word of the same width, at the width of `usize` of the
target.

Tests: `tests/slice1/e-convert.core` (27 runs of the oracle: every width
and sign, both widths of `usize`, a conversion in a function, in a formula,
of a literal and of a sum whose own obligation comes first; 4 runs of the
erased semantics), `e-convert-function.core` (a declared function `u8` is called),
four `reject-c1-convert-*.core` (a `bool` operand, two operands, a result of
another type, a literal out of range), `checked_conversions.core` (20 runs,
55 certificates; compiled at both widths, -O0 and -O2, in
`conversions_run_in_compiled_code_as_in_the_oracle_e_convert` of
`tests/backend.rs`, which also asks for `sext`, `zext` and `trunc` in the
IR), `tests/slice1_surface/conversions.rails`, and
`a_conversion_fits_its_target_type_unless_every_value_does_e_convert_p5_i6`
(`tests/checker.rs`, 11 programs, each run in the oracle). `E-Convert` and
`X7 E-Convert` are in the lists of `tests/conformance.rs`.

Eight mutants of the code each fail one of these tests: `sext` and `zext`
exchanged, no `trunc`, no obligation, the target's range taken at a
`usize` of 64 bits, a conversion as a fresh term, an oracle that is never
stuck, an erased semantics that extends without the sign, and a literal
operand typed `u32`.

Open: the Rails elaborator types the receiver of a method form by its own
`expr_type`, which does not know a conversion yet, so
`u64(width).checked_mul(u64(height))` is refused by [U12], while a name
bound to a conversion is the receiver of one. The fix is an arm in
`surface.rs`.

### 16.38 Wrapping and saturating operators, 7 December 2026

`+%`, `-%`, `*%` wrap and `+|`, `-|`, `*|` saturate ([E-Arith] of the core,
[A11] of the fact logic). The core text reads them (`text.rs`, tokens
`WrapPlus` to `SatStar`; `syntax::Binary::WrapAdd` to `SatMultiply`, at the
level of `+` and `*`), and `resolve` builds
`typed::Expr::Total(overflow, op, left, right, τ)` with both operands of one
integer type. `typed::Overflow::apply` is their meaning on mathematical
integers (modulo the number of values of `τ`, or the bound that the result
passes), which the oracle uses in a body, a function and a formula, and the
model completion of the checker too. The erased semantics computes on words
(`Arith::total`: the machine's wrapping instruction, or a clamp of the
numbers in `i128`). The checker gives a total operator no obligation of its
own, checks its operands, and translates it as the term
`AtomTerm::Total`, which the checker writes ([RC17]: its range rests on its
type), with the instance of [A1] and [A11] (`Solver::instantiate_a11`, and
`Kernel::of_total` row for row) and congruence with a term of the same
operator and type; the certificate text writes it
`total "+|" u8 left right`. A wrapping or saturating product has only the
range of its type, and a counterexample that rests on one says so ([M3]).
Compiled code emits `add`, `sub` and `mul` for the wrapping operators,
`llvm.{s,u}{add,sub}.sat` for saturating sums and differences, and for a
saturating product `llvm.{s,u}mul.with.overflow` with the bound that the
signs of the operands choose.

Tests: `tests/slice1/e-arith-total.core` (27 runs: every operator at `u8`,
`i8`, `u64`, `i64` and `usize` at both widths, its binding, a checked
operand that is stuck first, a function and a formula),
`checked_total.core` (23 runs, 56 certificates; compiled at both widths,
-O0 and -O2, in `total_operators_run_in_compiled_code_as_in_the_oracle_e_arith`
of `tests/backend.rs`, which asks for each intrinsic in the IR),
`the_text_of_the_total_operators_reads_back_and_a_changed_operator_is_refused`
(`tests/certificate.rs`: the round trip, and four texts with another
operator or type refused by the kernel), and
`a_total_operator_has_no_obligation_and_the_facts_of_a11_e_arith_i6`
(`tests/checker.rs`, 11 programs, each run in the oracle). Ten mutants of
the code each fail one of these tests (a saturating sum by the other sign,
the bounds of a signed product exchanged, an unsigned product saturating
to zero, `apply` that does not clamp, an erased clamp of unsigned numbers,
an instance of the solver or of the kernel that differs from [A11], the
certificate text of another operator, no congruence, `+|` read as `+%`);
the first run of them found two tests that could not fail, both since
strengthened (no run overflowed an unsigned saturating product, and the
products compared for congruence were one term). The Rails reader does not
read the operators yet: its lexer is in `surface.rs`.

### 16.39 Floats in the core, the oracle and the checker, 7 December 2026

`f32` and `f64` are IEEE 754 binary32 and binary64 ([E-Float] of the core;
what they are is the author's choice of 7 December 2026, core section 11).
The core text reads a float literal (`1.5`, `1e9`, `2.5e-3`; `text.rs`
`Tok::Float`, `syntax::Expr::Float` keeps the text as written), and
`resolve` types it as `f64` unless the place it stands in wants `f32`, and
refuses one that is not finite at its type. `typed::Float` is the bits of
a binary64; an `f32` is the binary32 value widened, which is exact, and the
core's one NaN is `Float::NAN`, so that equal values have equal bits and a
`Value` derives `Ord` and `Hash` as before. `typed::FloatType` has the
meaning on values (`round`, `from_int`, `literal`, `apply`, `negate`,
`display`, which writes `1.5`, `-0.0`, `NaN`, `inf`), and `Float` has
IEEE's comparison (`compare`), `total_order` and `truncated`. The typed core
has `Expr::Float`, `FloatArithmetic`, `FloatNegate` and `ToFloat` (a
conversion to a float type from an integer or a float), and the built-in
decisions `BuiltinOp::TotalOrder` (`before`, `equal`, `after`) and
`BuiltinOp::Truncate(τ)` (`truncated {value : τ}`, `outside`), which
`resolve` reads from `Δ total_order(a, b)` and `Δ τ(x)` with a float
operand. It refuses `%` and the total operators of floats, an integer type's
conversion of a float as an expression, operands of two float types, a
struct or variant that holds a float where it is compared whole, and a map
whose key holds a float, also through a struct declared after the field
(`Globals::float_key_in`, asked again of every declared field once all are
resolved).

The oracle has `Value::Float(τ, value)`, computes each operation with the
meaning above in a body, a function and a formula, counts `E-Float`, and
counts the two decisions as `E-Extern`, as checked arithmetic. A float
operation is never stuck. The erased semantics computes as the machine:
`f32` in binary32 and `f64` in binary64 (`Real`), an integer word converted
by its sign, `total_cmp` for `total_order`, and the decision by comparing
the truncation with the powers of two that bound the target. Run directives
read `1.5`, `-2.5e-3`, `NaN`, `inf` and `-inf` at the type of the signature
(`RawValue::Float`), and the seeded host draws floats (`host::draw_float`:
half of the time a zero, an infinity, NaN, an extreme or a subnormal).

The checker translates every float operation as a symbol by operator and
type ([I6], `AtomTerm::Float` with `FloatOp`), with congruence ([S5]: the
pair instance of two terms with the same operator and type) and nothing
else: a float term has no arithmetic in the completion of a model, and a
comparison of floats, `=` and `≠` included, is a symbol with a `Bool`
result, read as `1 ≤ t`, never the equality of the logic. So a test of
`x < y` proves a condition that asks `x < y` of the same values, and its
false arm does not prove `x ≥ y`, which NaN breaks. A float operation has no
obligation; its operands keep theirs. The certificate text writes the terms
`float literal f64 0x3ff0000000000000`, `float add f64 l r`,
`float less f32 l r`, `float negate`, `from-int` and `from-float`, and the
reader refuses a literal that is no value of its type.

At this checkpoint compiled code refused every program with a float, a
stand-in (`codegen::refuse_floats`) that section 16.40 replaced the same
day.

Tests: `tests/slice1/e-float.core` (74 runs, 70 compared with the erased
semantics: every operator at both widths, the zeros, the infinities, NaN,
subnormals, rounding of literals and of conversions, every comparison,
`total_order` at both widths, the decision at `i64`, `u8` and `usize` at
both widths, a checked operand stuck first, a function, a formula whose
`=` is false for NaN, a precondition false for NaN), `checked_floats.core`
(22 runs, 42 certificates, every control accepted), ten
`tests/slice1/reject-c1-*.core` and five `tests/slice2/reject_c1_*.core`
(compared whole, map keys), `a_float_is_opaque_and_its_comparisons_are_symbols_e_float_i6`
(`tests/checker.rs`, 8 programs, each run in the oracle),
`the_text_of_float_symbols_reads_back_and_a_changed_operation_is_refused`
(`tests/certificate.rs`: the round trip, four texts with another operator,
type or order of arguments in a pair instance, and an `f32` literal that
binary32 does not hold, each refused), and
`a_program_with_a_float_is_refused_by_compiled_code_for_now`
(`tests/backend.rs`, replaced by section 16.40). `E-Float` is in the rules
of `tests/conformance.rs`.
Fourteen mutants of the code each fail one of these tests: `=` by the bits,
`f32` computed in binary64, `total_order` without the sign of zero, an
oracle decision that does not ask the range, an erased decision that
admits `2^63`, a float comparison as a linear formula, float `=` as the
equality of the logic, map keys with a float allowed (in a parameter and in
a field of a later struct), structs with a float compared, a pair instance
of two operators, a literal of the certificate text not checked, a codegen
refusal that looks at types only, and `-inf` read as `inf`.

### 16.40 Floats in compiled code, 7 December 2026

Compiled code computes `f32` in LLVM's `float` and `f64` in `double`, with
`fadd`, `fsub`, `fmul`, `fdiv` and `fneg` and no fast-math flag, so that
LLVM neither reassociates, contracts nor assumes a number ([R2]). A
literal is the hexadecimal binary64 constant, which LLVM takes for a
`float` too since binary32 holds every value of `f32`. The comparisons are
`fcmp oeq`, `olt`, `ole`, `ogt`, `oge`, and `une` for `≠`, true for NaN. A
conversion to a float is `sitofp` or `uitofp` by the sign of the integer
(at the width of `usize` of the target), `fpext` or `fptrunc` between the
float types. `total_order` takes the bits of each operand, with every NaN
the one NaN of the core (`emit_float_bits`: the machine may give a NaN the
sign, as x86 gives `0/0`, and `-e` of NaN has it everywhere), flips the
bits other than the sign of a negative value, and compares the keys as
signed integers. The decision `Δ τ(x)` selects `truncated` where
`least - 1 < x < past`, `least` and `past` the integers that bound `τ`
(NaN fails both comparisons), and converts by `llvm.fptosi.sat` or
`llvm.fptoui.sat`, which truncate toward zero and have a value on the path
that does not take it. No truncation is computed: `x` truncated toward
zero is below the integer `past` exactly where `x` is, and at least
`least` exactly where `x > least - 1`. `least - 1` is `-1` for an unsigned
type, and an odd integer for a signed one, a value of the float type where
it has no more bits than the significand (`i8`, `i16` at `f32`; `i32` too
at `f64`); where it has more, no float lies strictly between it and
`least`, and the comparison is `x ≥ least`. The harness writes a float as `f64x` or `f32x` and
the 16 hexadecimal digits of its binary64 bits, and `script.rs` reads them
back (`float_value`; any NaN reads as the one NaN). The C header writes
`float` and `double`, passed by value; no test drives a float through a C
host yet.

Tests: `floats_run_in_compiled_code_as_in_the_oracle_e_float`
(`tests/backend.rs`): the 22 runs of `checked_floats.core` and the 72 runs
of `e-float.core` that end at the default width, at both widths of
`usize`, -O0 and -O2, against the oracle and the erased semantics, with
each instruction asked for in the IR and none of the fast-math flags on a
float instruction. `e-float.core` gained `order_negated` (a NaN that `-e`
gave is the one NaN). Eight mutants each fail the test: `one` for `≠`, no
canonical NaN in `total_order`, unsigned key comparison, the upper bound
of the decision inclusive, the lower exclusive, `sitofp` and `uitofp`
exchanged, `-e` as `0.0 - e` (which loses `-0.0`), and `fast` on `fadd`.

Found by the workflow the same day (run 47862221111): the first lowering
of the decision truncated by `llvm.trunc`, which is an instruction on
arm64 but a call of libm's `truncf` or `trunc` on x86-64 without SSE4.1,
and the harness links no libm, so the test could not link on Linux. macOS
links libm with the C library, so the local gate did not see it. The
lowering above asks nothing of libm, and the test asks that the IR name
none of `llvm.trunc`, `floor`, `ceil`, `round`, `rint` and `nearbyint`.
The kept IR of the test, compiled for `x86_64-unknown-linux-gnu` at -O0
and -O2, has no undefined symbol of libm. `e-float.core` gained `to_i8`
and `to_i32` at `f32` and `to_i32_wide` at `f64`, each at the least value
of the type and the float below it (89 runs; 83 of them in the test).
Four mutants each fail the test: `x ≥ least` at every signed type, `x >
least - 1` at every signed type (at `i64`, `least - 1` rounds to `least`),
the upper bound inclusive, and `x ≥ 0` at an unsigned type.

### 16.41 Numbers in Rails, 7 December 2026

The Rails reader (`surface.rs`) takes the forms of phase 5 Numbers that the
core took the same day (sections 16.37 to 16.40), as section 4.3 and [G3]
of the surface document now say. The lexer has the tokens `+%`, `-%`,
`*%`, `+|`, `-|` and `*|`, at the levels of `+` and `*`, and float
literals of the core's form: digits with a decimal point before a digit,
an exponent, or both. The elaborator's types follow: a call of a number
type with no function of that name has that type (`expr_type`), so the
method form finds the checked arithmetic of `u64` in
`u64(w).checked_mul(h)`; and the parser of a decision takes a receiver
that begins with a call. A float literal that nothing else types is an
`f64` in an inferred contract (`AutoField::FloatLiteral`) and in a
binding without a type, where an integer literal is a `u32`. `Δ
total_order(a, b)` (two floats of one type, `f64` for literals alone) and
`Δ τ(x)` of a float `x` and an integer type `τ` are built-in decisions of
the elaborator with the contracts of the core's section 6.6, and `Δ τ(x)`
of an integer is refused by [C1] in the reader. `f32` and `f64` were
already names of types of Rails (`Type::from_name`).

Tests: `tests/slice1_surface/numbers.rails` (19 runs, all compared with the
erased semantics, `//! check`, in the format lists of the gate and the
workflow), its runs compiled at both widths of `usize`, -O0 and -O2, in
`floats_run_in_compiled_code_as_in_the_oracle_e_float`, and
`numbers_in_rails_are_refused_where_their_types_disagree_g3_c1`
(`tests/surface.rs`: a field of an inferred contract given an integer and
a float literal; a float literal where the other exit gives `u8`; `Δ u64`
of an integer, refused by the reader itself; `total_order` of two float
types and of integers; `+%` of floats; a float bound by a literal given as
a `u32`). Eleven mutants each fail a test: `+|` read as `+%`, `*%` as
`*`, no exponent, a conversion without its type, no call as a receiver,
`u32` for float literals in an inferred contract and in a binding, no
check that a float literal fits, `u32` for `total_order` of literals, no
decision `Δ τ(x)`, and `Δ τ(x)` of an integer passed on to the core.

### 16.42 Numbers in generated programs, 7 December 2026

The generator of slice 5 (`generate::valid_breadth`, `vn2 fuzz --slice 5`)
writes the conversions between integer types and the six wrapping and
saturating operators of sections 16.37 and 16.38, in one program in four
(`v2/src/generate/valid/numbers.rs`). The programs are chosen by a flag
drawn from a random source of their own (`Generator.figures`), from which
every choice of these forms is drawn, so that every other program of
slice 5, and every program of slices 1 to 4, is the program it was: the
first 600 programs of each slice were compared text for text before and
after, and 133 of those of slice 5 changed. Where such a program proposes
an integer expression of depth one or more, one time in five it writes
`τ(e)` for an integer `e` of another type, most often the type of a name,
known to lie in `τ` on every target (`gen_int_in`), or a total operator on
two operands. What the generator knows of each (`Lib::int`,
`numbers::total`) is what the fact logic knows: a conversion is the term
of its operand ([I6]), with its value and its declared interval, and is
written only where [P5] holds, with its operand evaluated at its own type
(a literal alone takes `τ`, [C1]); `+%` and `-%` are the exact result
where that is known to lie in the type ([A11]) and the range of the type
otherwise ([A1]); `+|` and `-|` are the exact result moved into the type,
for any operands, where for `usize` an exact result past 32 bits may be
`usize.max = 2³² - 1`; `*%` and `*|` lie in the type; a wrapping result or
a product of operands not known to lie in the type is unknown; and no
result of a total operator has a declared interval ([A9]) or is a
constant ([I3]). `Lib::anchor` gives `τ(e)` the type `τ`, as `resolve`
does.

`generate::BREADTH_CONSTRUCTS` has 21: `convert-widening` (every value of
the source is one of the target, so no proof is asked), `convert-narrowing`
(a proof by [P5]), `wrap-add`, `wrap-sub`, `wrap-mul`, `sat-add`, `sat-sub`
and `sat-mul`, counted in the typed program. With the release build, seeds
1 to 900 of `vn2 fuzz --slice 5 --seconds 30` give 131,862 runs with no
stuck run and no difference from the erased semantics, every construct
reached and all 900 programs accepted; `--count 300 --native` gives 87,360
compiled runs that end as the oracle's (168,850 allocations, 1,632 runs
`exhausted`); and `--count 40 --seconds 10 --mutants` tries 15,380
mutants, of which `resolve` refuses 2,325, the checker rejects 2,716,
among them all 1,829 with a stuck run, and accepts 10,339 with no stuck
run; no finding and no check out of time in any of the three.

Tests: `the_interval_of_a_total_operator_holds_for_its_values_on_both_targets`
(a unit test of `numbers.rs`: for every operator and integer type, operands
in intervals near the ends of the type, past 32 bits for `usize`, and
unknown, on a 32-bit and a 64-bit target, the value that `Overflow::apply`
gives lies in the interval of `numbers::total`) and
`a_total_operator_is_known_as_the_fact_logic_knows_it_a11` (the exact
intervals of seven cases); the harness tests of slice 5 (seeds 1 to 60
reach every construct, and seeds 1 to 20, which hold each, are accepted by
the checker); and `a_conversion_is_evaluated_at_its_operands_type_and_proved_to_fit_p5`
(`Lib::int` and `Lib::anchor` on conversions, which the generator writes
only where they fit, so that no campaign meets one that does not). Nine
mutants each fail a test: a wrapping sum known exactly where it does not
fit, the least end of a saturated `usize` not cut at 32 bits, a wrapping
product known exactly, a wrapping result of unknown operands known, a
declared interval for a total operator, a conversion not proved to fit,
its operand evaluated without obligations, or at the target's type, and a
conversion without a type of its own. The audit of slice 5 was drawn again
(`tests/audit/slice5.txt`): 70 explanations stand, and the 30 mutants
drawn from the ten changed programs among seeds 1 to 40 are explained
anew, all equivalent, three with a sentence on storage. Seeds 3618 and
9622 of slice 5 are among the changed programs, and they held two of the
five search findings of RC42 (review section 5): the five programs are
kept as text (`tests/kernels/rc42_seed*.core`), and
`the_five_phase_five_search_findings_are_decided_rc42` tries each with the
entries and hosts of its seed through `fuzz::one_of`, which tries a given
program as `fuzz::one` tries the program of a seed. Not yet: floats.

### 16.43 Floats in generated programs, 8 December 2026

The generator of slice 5 writes the floats of sections 16.39 to 16.41 in
half of the programs that have the numbers of section 16.42
(`v2/src/generate/valid/floats.rs`). The flag (`Generator.floats`) and
every choice of a float are drawn from a random source of their own
(`Generator.fractions`), so that a program in which no float is chosen is
the program it was: the first 600 programs of each slice were compared
text for text before and after, slices 1 to 4 are unchanged, and 61 of
those of slice 5 changed, each of them to hold floats. A float enters a
program as the type of a name, a loop parameter, a parameter of a control
or a boundary, or a payload field (`Generator::value_type`, one time in
six in such a program), never as that of a function, a field of data, an
element or a key, and it is never borrowed. Its expressions are literals
(twelve of `f64` and eleven of `f32`, among them an inexact one, values
past the significand of each type, one near the greatest value and a
subnormal one), names, `+ - * ÷`, negation, a conversion of an integer
evaluated at its own type, and a conversion between `f32` and `f64`; an
expression of `f32` names one or is a conversion, since literals alone are
`f64` ([C1]). A comparison of floats stands where a Boolean does, and one
step of phase 5 in three is a decision `Δ total_order(a, b) ▸ before │
equal │ after` or `Δ τ(x) ▸ truncated {v} │ outside`. What the generator
knows (`Lib::float`, `Lib::float_comparison`) is what the fact logic
knows: nothing of a float (`Know::Opaque`), and nothing of a comparison of
floats, which is a symbol even where it compares a value with itself
([I6]; `x = x` is false of a NaN); every alternative of the two decisions
is reachable, and the value that `truncated` gives lies in its type ([A9]).

The first campaign found a defect of `resolve` from section 16.39: where
every `□` of a loop leaves a float literal alone in a place of its
payload, nothing expects a type there and [C1] gives the literal `f64`,
but `resolve` gave every such place `u32` and refused the program (seeds
69 and 527). It now gives the place the type of its literals, and refuses
by [C3] where the `□` of one alternative leave a float literal alone and
an integer literal alone. Tests: the control `leaves` of
`tests/slice1/e-float.core` (three runs, compiled too, so the native float
test has 86 runs of that file) and
`tests/slice1/reject-c3-leave-float-and-integer-literals.core`; both fail
without the change.

`generate::BREADTH_CONSTRUCTS` has 29: `float-arith`, `float-negate`,
`float-from-int`, `float-between`, `float-compare`, `float-f32` (an
expression of `f32`), `total-order` and `truncate`, counted in the typed
program. With the release build, seeds 1 to 900 of `vn2 fuzz --slice 5
--seconds 30` give 132,156 runs with no stuck run and no difference from
the erased semantics, every construct reached and all 900 programs
accepted; `--count 300 --native` gives 87,528 compiled runs that end as
the oracle's (164,482 allocations, 1,572 runs `exhausted`); and `--count
40 --seconds 10 --mutants` tries 14,846 mutants, of which `resolve`
refuses 2,245, the checker rejects 2,718, among them all 1,844 with a
stuck run, and accepts 9,882 with no stuck run. One mutant was not
decided in time: a ShiftLiteral of seed 4 (`(…) mod 6` to `mod 7` in an
obligation of `g1` over products of remainders, a saturating sum and a
conversion to `i16`, no float among them). Alone it takes 16.7 seconds and
reaches the limit of [J6] (100,763 splits), so the checker refuses it, and
the oracle finds a stuck run of it; with `--seconds 60` the campaign of
that seed rejects it. Its verdict is right; its cost is left open (review
section 3, the slice 5 mutants).

Tests: `every_float_literal_of_the_generator_is_a_finite_value_of_its_type`
and `a_comparison_of_floats_is_unknown_and_asks_what_its_integers_ask_i6`
(unit tests of `floats.rs`: a comparison of floats is unknown, of a value
with itself too, and refines nothing; floats of two types do not compare;
an integer converted to a float asks what it asks at its own type); the
harness tests of slice 5, whose checker test takes seed 23 beside seeds 1
to 20, since no program of the first 20 decides on a float, and seed 63,
where the value that `truncated` gives is used. Thirteen mutants each fail
a test: a comparison of floats known true, floats of two types compared,
an integer converted to a float without its obligations, a literal alone
of `f32` not converted, a value of `truncated` known to be 0 (the checker
refuses the conversion of it to `i8` that seed 63 then writes, by [P5]),
`total_order` always `before`, a comparison of floats that is no Boolean
to the generator, none counted, the type, the comparison or the decision
of a float drawn from the main source (each changes programs that hold
no float, and the audit sees it), the loop payload of section 16.39
typed `u32` again, and a float that is no copy value, with which the two
harness tests of slice 5 do not end in ten minutes (why the generator
does not end then was not traced). The
audit of slice 5 was drawn again (`tests/audit/slice5.txt`): the 19
mutants of the five changed programs among seeds 1 to 40 left the draw,
nine others of four of them and ten of unchanged programs came in, and
the 19 are explained, 17 equivalent and two valid. The five programs of
RC42 are kept as text since section 16.42, so they are as they were.

### 16.44 A saturating product in the erased semantics, 8 December 2026

The full gate after the phase 5 Numbers (review section 3) ran the long
campaign of slice 5, `vn2 fuzz --slice 5 --seed 1 --count 10000 --seconds
10`, on the programs of sections 16.42 and 16.43 for the first time. The
erased semantics ended three programs (seeds 6892, 8067 and 8504) otherwise
than the oracle, in 104 runs: a saturating product of two `u64` words, or
of two `usize` words of 64 bits, gave 0 where [E-Arith] gives the greatest
value, for instance `u64.max *| 18446744073709551615` as an argument of a
host. `Arith::total` formed the exact product in `i128`, and a product of
two words near 2^64 passes 2^127, so a release build wrapped it to a
negative number, which the clamp took to 0. Sums and differences of two
words, and the checked products of `checked_mul`, which uses
`i128::checked_mul`, were right. The product is now formed with
`checked_mul`; where it passes `i128` it is past every bound, and takes the
one on the side of its sign (review RO22).

Tests: a control `product` in `tests/slice1/e-arith-total.core`, with
`u64.max *| u64.max`, `2^32 *| 2^32`, `(2^32 - 1) *| (2^32 + 1)` (exactly
`u64.max`), `usize` products at both widths and `i64` squares, and the same
control without `usize` in `tests/slice1/checked_total.core`, which the
checker accepts and compiled code runs at both widths and both levels (27
runs). The first run of each fails with the old `erased.rs`. The three
seeds give no finding now, and the whole campaign 1,472,901 runs that agree.

### 16.45 The counted B+tree of a map in the native harness, 8 December 2026

The author chose on 7 December 2026 that a map `k ⇀ v` becomes a counted
B+tree past one leaf (plan, phase 5), and on 8 December a finger in the
root node for walks by position. The design for compiled code is in
`experiments/collections_review/README.md`, "How the crate will hold it".
This is its first step: the native harness builds trees, and the
production lowering keeps every map a sorted array, since the C interface
still reads a map as one; the accessors that let a host read a tree, the
order of production (leaves of 64, inner nodes of 32) and the measurements
are the second step (the accessors and the order since 9 December,
sections 16.46 and 16.47). Nothing of the oracle, the erased semantics or the
checker changes.

A map value is `{data, len, cap}` as before, and `len` is the number of
entries. A tree has `cap` equal to the tail bit alone, which no array has,
since a tail is at least one entry on (section 16.18); then `data` is the
root node. A node (`%vn2.map_node.<mid>`) holds the finger (the data of
the leaf that `entry_at` reached last, the position of its first entry and
its number of entries), its number of children, its separators, and each
child's data, count and `cap`, as a map value: a child whose `cap` is the
mark is a node, and any other a leaf, an array in storage for the most
entries of a leaf, its own buffer or a tail. Separator `j - 1` is no more
than any key under child `j` and more than any key under child `j - 1`; it
is a copy of a key, a clone where the key owns storage. Only the root's
finger is set, and every insert, remove and `pop_first` forgets it.

The tree is a template of LLVM text, `v2/src/codegen/map_tree.ll`,
instantiated once for each map type by `codegen::emit_map_tree`, which
replaces its names (the map's types, the order, the mark) and emits three
hooks: a copy of a key into a separator, the drop of a separator, and, in
the instrumented profile, the capacity of the run before a key is added
([E-Exhaust]). The array's helpers are emitted as before, named
`@vn2_map_flat_*` where a map may be a tree, and the tree's `get`,
`insert` and `remove` call them for a map that is an array. An insert that
adds a key to an array of the most entries of a leaf makes it a tree of
leaves at least half full under nodes at least half full; a leaf or a node
that a key would make too full splits, and a root that splits gets a new
root; a leaf or a node that falls short merges with a neighbour where both
fit in one and shares with it otherwise; a root of one child gives way to
it, so a tree of one leaf is an array again. `pop_first` takes the least
entry out of the first leaf, which becomes a tail as an array does, so it
stays O(1) but for a merge. `entry_at` reads its position in the leaf of
the finger where it is there, and otherwise descends by the counts and
moves the finger. Equality and the printer of the harness read a map
through `entry_at`, so two maps of different shapes compare by their
entries; a clone copies the nodes, each leaf into storage of its own and
each separator by the hook; a drop or a release walks the nodes.

The native harness uses an order of its own, `HARNESS_MAP_ORDER`: at most
four entries in a leaf and four children in a node, and at least two of
either (the author's order has a quarter; half makes a child that falls
short both merge and share), so a map of five entries is a tree and one of
nineteen has three levels in every native test and campaign. Before the
harness prints a map that is a tree, it asks `@vn2_map_valid_<mid>`
whether the tree has the shape the helpers keep: every node of 2 (the
root) or the fewest to the most children, and no finger but the root's;
every leaf of the fewest to the most entries, in ascending order, all at
one depth; every count the number of entries under its child; every
separator no more than each key under the child after it and more than
each key under the child before it. A tree of another shape prints as no
value, so the run differs from the oracle's. A tree that is unbalanced but
answers right is seen only so.

Tests: `tests/slice2/checked_map_tree.core` (64 runs, which the checker
accepts whole, 385 certificates) builds maps of keys in scrambled orders,
thins them, walks them by `entry_at`, drains them by `pop_first`, half
drains and changes them, reads one position before and after an insert, a
remove and a `pop_first` (`revisit`, which a finger that a change did not
forget would read wrong), churns, replaces, clones, makes maps of strings
that own their text (re-keyed by `trim`, since a string of the host or a
literal owns none), has seven runs at a capacity, on the path that makes
a tree and on a tree, and since RG17 fifteen runs of maps that an entry
and a host give (`given`, `fetched`, `dropped`). Its results were computed
by a model of the
maps written apart from the crate, and agree with the oracle's and the
erased semantics'. In compiled code
(`a_map_past_one_leaf_is_a_counted_b_plus_tree_in_compiled_code_16_45` in
`tests/backend_slice2.rs`) every run ends as the oracle's and the erased
semantics' at both widths, at `-O0` and `-O2`, with every allocation given
back; each of the 130 requests for storage of nine of its runs, refused,
ends the run `exhausted` with its trace so far, at 64 bits `-O0` and 32
bits `-O2`; and the production lowering of the file names no node. The
file is among the checked files that compiled code runs whole, where it
makes 1,129 allocations (971 before the runs of RG17), the same at both
levels, and the runs of `names`
show a string release taken out of what was compiled. The allocations of
every other checked file are as they were. One count pinned by another
test moved: `maps(9)` of `tests/slice4/checked_refused_storage.core` makes
a map of five entries, which is a tree in the harness, so the requests
that `a_refusal_of_storage_ends_a_run_exhausted_in_compiled_code_rb17`
refuses in turn there are 17 where they were 12: its fifth key asks for
the level of the branch, two leaves and a node where the array asked to
grow, and its clone for a node and two leaves where it asked for one
array. The production lowering of
every kernel under `experiments/`, every checked file, every Rails file of
the suites and every kernel of `tests/kernels`, and their C headers, at
both widths, are byte for byte those of the crate before (524 emissions).

Seventeen mutants of the tree each fail these tests: a count not kept; a
finger kept after an insert, a remove or a `pop_first`; a separator that
is not a copy of a key that owns storage, and separators that a clone
shares; a merge of leaves or of nodes that does nothing; a share of leaves
that does nothing, which leaves every answer right and is seen only by the
check of the shape, in `thin(6, 1)` and `thin(12, 13)`; a tail not moved
to the front of its storage; the counts of a share of nodes not moved; a
merged leaf not released; the capacity not asked on a tree, nor where an
array becomes one; a refused node not checked; a `pop_first` that leaves
no tail; and a check of the shape that asks for full leaves. A store that
forgot the finger of a node that collapse made the root could not be seen,
since only a root's finger is ever set and the insert that makes a root a
child forgets it first; it is gone. AddressSanitizer found nothing in the
harness of the file at both widths and both levels, nor in a batch of its
refusals, and `leaks` nothing for the runs that end; the four runs that
end `exhausted` leave their storage, as [E-Exhaust] says.

The native campaigns of slices 2 to 5, seeds 1 to 300 each, gave their
reports byte for byte as before, the counts of allocations included: no
generated run made a map of more than four entries, so they held the path
of an array in this code and not the tree (review RG17, closed on 9
December 2026). Since then one map in three that a seeded host or an
entry draws has from 3 to 24 entries more, as many as its keys allow
(`host::ValueDraw`), drawn from a source of its own that is taken from a
copy of theirs, so that every other value of a run is the one drawn
before. The harness gives a map of more than four entries that an entry
or a host passes as a tree where its number of entries is odd, made by the
branch of the template with storage of the host's, which is never asked
nor refused (`@vn2_h_hosting`), and as a sorted array longer than a leaf
where it is even, as a C host gives a map
(`codegen::harness_holds_as_tree`), so that the helpers meet both; and
`vn2 fuzz --native` counts the compiled runs given a map of more than one
leaf, and those given one held as a tree. In the native campaigns of
seeds 1 to 300 every compiled run ends as the oracle's, with 0 findings:

| Slice | Compiled runs | Given a map past a leaf | As a tree | Allocations (before) |
| --- | ---: | ---: | ---: | ---: |
| 2 | 23,512 | 604 | 264 | 28,680 (26,370) |
| 3 | 25,656 | 790 | 342 | 32,202 (28,596) |
| 4 | 69,804 | 2,136 | 1,010 | 107,252 (98,558) |
| 5 | 87,528 | 2,092 | 836 | 171,570 (164,482) |

The numbers of runs and of compiled runs are as before; of the oracle's
counts, only those of runs whose larger map changes what they do moved
(slice 4: four faults more and five runs fewer that end `exhausted`; slice
5: one cancelled root fewer). Seed 31 of slice 4, whose compiled runs a
test pins, gives 50 compiled runs a map past a leaf and 14 a tree, and
makes 702 allocations where it made 568, every other count as it was.
`a_map_draws_its_larger_part_from_a_source_of_its_own_rg17`
(`tests/harness.rs`) draws 300 maps and finds what follows each on the
host's source as it was, and 100 maps past a leaf, 59 of them trees. Six
breaks of this each fail one of those tests or the test of
`checked_map_tree.core`: no tree given, the host's storage asked and
refusable, its storage never the program's again after a tree is given,
trees of an even count, the larger part drawn from the host's own source,
and no larger maps. The generated runs read the trees they are given and
seldom change one: a build that ends a run where it reaches an operation
of the tree finds, in the 39 programs of slice 2 among seeds 1 to 300
whose runs get a map past a leaf, seeks by position in 7 and lookups in 4,
and no insert, remove, rebalance, `pop_first` or clone of a tree (in
slices 3 to 5, seeds 1 to 100, 73 such programs: inserts into a tree in 2,
a `pop_first` of one in 1, a clone in 1, no remove nor rebalance), since
the generator changes only maps that a program binds itself. A count not
kept by an insert, a share of leaves that does nothing and a finger kept
after a remove gave the native campaign of slice 2 no finding.

So one program of slice 5 in two binds a copy of a map, one that its run
may have been given where there is one, and changes it one to four
times: an insert first, then inserts, removals of keys that `entry_at`
found, `pop_first` and seeks (`generate/valid/changes.rs`, from a source
of its own, so that slices 1 to 4 and the other programs of slice 5 keep
their text); where an extern control with an effect takes a map of its
type, the copy is given to it, whose event shows it. The harness checks
the shape of a tree where it releases one as where it prints one
(`@vn2_h_malformed` prints `MALFORMED TREE` and ends the process), so that
a tree that a change left of another shape ends the run though nothing
shows the tree; `unseen` in `checked_map_tree.core` thins a map as `thin`
does and shows only its length (66 runs, 433 certificates; 1,141
allocations). Of seeds 1 to 600 of slice 5, 68 programs change, all
accepted, every compiled run as the oracle's; 28 of them have runs given
a map past a leaf (672 compiled runs, 272 a tree). Seeds 1 to 900 of
slice 5 give 132,162 runs, all 900 programs accepted, every construct
reached; seeds 1 to 300 natively 87,048 compiled runs as the oracle's
(168,792 allocations; 2,036 given a map past a leaf, 790 a tree), 0
findings; the mutants of seeds 1 to 40 are 14,831, every one with a stuck
run rejected, and the one not decided in 10 seconds is seed 4's of before
(review section 3). In those 28 the build
that ends a run at an operation finds inserts into a tree in 7, arrays
that an insert makes trees in 4, removals from a tree in 4, rebalances in
4, a `pop_first` of a tree in 2 and clones of a tree in 7; the count not
kept gives 12 findings in 4 of them and the share that does nothing 2 in
1, which only the check at the release sees. The finger kept after a
remove gives none and is held by `checked_map_tree.core` alone: it
misleads only a seek of a position in its leaf after a removal before
that leaf, where the run shows what the seek found. Review RG17 has the
check written for it and left out, and what the changes cost the checker.

### 16.46 The accessor functions of a map in the C interface, 9 December 2026

The author chose on 7 December 2026 that C hosts read a map through
accessor functions once its representation changes (plan, phase 5). This is
the first part of the second step of the design of section 16.45: the
functions are in the module and the header, and the hosts of the
repository use them. The production lowering still keeps every map a
sorted array, so that what a host reads and frees is as before; the order
of production, which makes a map past one leaf a tree in programs too, is
the next part (section 16.47).

The maps that a host can meet are those that the parameters and the fields
of the results of the controls name, defined and extern, through vectors,
borrows, boxes, maps and the fields of structs, variants and outcome types
(`codegen::c_map_types`, in that order). For each, the header declares the
entry type and two functions, named after the types of the key and the
value:

```c
typedef struct vn2_map_string_pair_entry { struct vn2_string key; struct vn2_struct_pair value; } vn2_map_string_pair_entry;
const vn2_map_string_pair_entry *vn2_map_string_pair_entry_at(const vn2_map *m, uint64_t position);
void vn2_map_string_pair_drop(vn2_map *m);
```

`<prefix>_entry_at` gives the address of the entry at a position that the
map has; for a tree it is the helper of `entry_at` of the program, which
reads the finger and moves it. `<prefix>_drop` drops the map as the module
drops one: its keys and values, then its storage, of a tail too. The word
of a type in the prefix is the type as the core writes it for a scalar and
`string`, `vec_<τ>`, `box_<τ>`, `map_<k>_<v>` and `ref_<τ>`, and the name
of a declared type by `symbol_name`. Two maps whose prefixes are one (`a ⇀
b_c` and `a_b ⇀ c`) are refused, by `check_symbol_names`, since their
functions would be one symbol. The functions have the C calling convention
and are `weak_odr`: every module of a host that names the map defines them
alike, and the linker keeps one. A host still gives a map as a sorted
array of its entries in `data`, `len` and `cap`, as a vector; the helpers
take an array longer than a leaf as section 16.45 says. `vn2_map_storage`
is gone from the header, since the storage of a tree is not one block, so a
host that freed a map by it fails to compile instead of leaking a tree.

`tests/maps_host.c` gives `extend` of `MAPS_TO_A_HOST` (`backend.rs`) a map
`string ⇀ pair` of 0, 1, 3, 40 and 100 entries, reads the map that comes
back, one key more, by `vn2_map_string_pair_entry_at`, finds every entry in
order with the value it gave, and drops the map by
`vn2_map_string_pair_drop`; the module's requests and the host's go to
counting functions, which find nothing live after the drop. It is compiled
at both widths, `-O0` and `-O2`, with `-Wall -Wextra -Werror`. The same
test asks the header and the module for the functions of six maps reached
through a vector, a borrowed struct, a box, a variant and a vector of maps,
and the refusal of two maps with one prefix. The host of section 16.17
(`tests/tails_host.c`) reads the maps of `least` and `refill` by their
functions and drops them by them, its checking allocator finding each free
at the start of a block and nothing live; it still prints the kind of a
map's storage, which the test reads from the representation and a host
need not know. The driver of `experiments/ordered_maps` digests and drops
its maps by them: its allocations, bytes, counts and digests are those of
the driver before, on every workload at 8, 64 and 4,096 entries. Eight
breaks each fail one of the tests: an entry one position on, a drop that
does nothing, a drop that frees the storage alone, no refusal of two
prefixes, the entry type with the key's type for the value, and maps
missed through a vector, through the fields of a struct and in the
results of a control. The IR of the 110 programs of the experiments and
the checked files and Rails files of the suite, at both widths, is the
IR before for 200 of the 220 emissions and the IR before with the
functions added for the other 20, six of them with the drop of the map,
which no code of theirs had needed. The native harness, which no C host
links, has none of them.

### 16.47 Maps past one leaf are trees in programs, 9 December 2026

The second part of the second step of section 16.45: since 9 December 2026
the production lowering, of a program and of the C interface, holds a map
past one leaf as a counted B+tree too, with the author's order of 7
December 2026: leaves of at most 64 entries and at least 16, inner nodes of
at most 32 children and at least 8 (`codegen::PRODUCTION_MAP_ORDER`, which
`emit_llvm` sets; the native harness keeps the order of four of section
16.45). Nothing of the oracle, the erased semantics or the checker changes.

**The search within a node.** The author chose that the search within a
leaf and an inner node be measured in the crate for each type of key. Two
builds of the crate, one searching each node by halves and one from its
first key, and the sorted array of `6c1084e`, were measured against Rust's
sorted vector and `BTreeMap` on the kernels of `experiments/ordered_maps`,
with string keys and with u32 keys (its README, "The counted B+tree in
compiled code"). From the first key an insert took 0.63 to 0.83 times as long
as by halves at 512 to 32,768 entries with u32 keys and 0.68 to 0.99 times
with strings, a lookup 0.77 to 0.93 times at 4,096 and 32,768 entries and
1.21 and 1.09 times at 512. The author chose on 9 December 2026 to search
every node from its first key, for every type of key: `@vn2_map_leaf_find`
gives the first entry whose key is no less than the key sought, and
`@vn2_map_child` counts the separators no more than it, both from the first
on, in the harness as in a program. An array, a map of up to one leaf or one
that a host gave longer, is searched by the bisection of the array's
helpers, which `@vn2_map_lookup` now calls where the map is not a tree
(before, it searched an array as a leaf).

**The check of a tree's shape is the harness's.** The release of a tree
asked `@vn2_map_valid_<mid>` and called `@vn2_h_malformed` where it failed
(RG17); the first build of production found that a program did so too, and
the C host failed to link. The release asks it only in the instrumented
profile now, and `emit_map_tree` leaves the functions of the check out of a
program: the template marks them `; @harness`, and they are its last lines.

**What a host sees.** A map of up to 64 entries is an array, as before. An
insert of a new key into a map of 64 entries or more, an array that a host
gave among them, makes it a tree (`@vn2_map_branch`, section 16.45), and the
host reads it by the accessor functions of section 16.46. A `pop_first` and
a replacement leave an array an array, of any length, a static one copied
first (section 16.21). Tests:

- `tests/maps_host.c` (`a_c_host_reads_and_drops_a_map_by_the_accessor_functions_of_its_type_16_46`,
  `backend.rs`) gives maps `string ⇀ pair` of 0, 1, 3, 40, 63, 64, 100,
  1,000 and 5,000 entries, keys `k00000`, `k00002` and so on, which sort
  as text up to 99,999 (with three digits they did not past 999, and the
  host found them out of order), and reads the representation it is given
  back: an array up to 64 entries, a tree from 65, every entry in order
  with its value, nothing live after the drop, at both widths, `-O0` and
  `-O2`.
- `tests/tails_host.c` (`a_host_frees_the_tails_that_compiled_code_gives_it_by_their_storage_rb15`,
  `backend_slice2.rs`) gives maps of 70 entries: `pop_first` of a static
  one leaves an array of 69 in a copy, `refill` of one of its own or a
  static one (a `pop_first` and an insert) a tree of 70, and of an existing
  key an array; its checking allocator finds each free at the start of a
  block and nothing live, and the static storage as it was.
- `a_capacity_never_passes_isize_max_rb17` (`backend_slice2.rs`): its three
  map cases give maps of `isize.max / 2` and `isize.max` entries at 32
  bits, as before, which an insert made arrays of `isize.max` entries
  before, and makes trees now; the first request, the level of 2^25 and
  2^26 - 1 leaves, is refused, and the program traps (review RB17 says why
  the expectations changed and the limit of the host's allocator with them).
- `a_map_past_one_leaf_is_a_counted_b_plus_tree_in_compiled_code_16_45`
  asks of the production lowering of `checked_map_tree.core` at both widths
  a node with room for 32 separators and 33 children, one of each more than
  a node keeps, for the moment before a split, the leaf of 64 entries
  (`icmp ult %len, 64`), the branch, and no shape check: before, it asked
  that the production lowering name no node.

The kernels of `experiments/ordered_maps` emit, at both widths, the IR of
the build that was measured but for the two functions of the shape check,
and compile at `-O3` to the same assembly, byte for byte. Of the 131 programs of the
experiments and of the suite's checked files, Rails files and kernels, at
both widths, the IR of the 26 that name a map changes, and the IR of every
other and every C header is that of `6c1084e`, byte for byte (472 of 524
emissions).

Seven of eight breaks each fail one of these tests or more: no trees in a
program (all four tests); the shape check in a program's release (the C
hosts do not link); the functions of the check left in a program; a leaf's
search that goes on past an equal key, and a node's that stops before a
separator equal to the key (the harness's runs of trees end otherwise than
the oracle's); leaves of 32 (a host's map of 63 entries comes back a tree,
and the capacity cases ask for twice the leaves); inner nodes of 16. The
eighth, an array searched as a leaf, from its first key, gives the same
answers more slowly, and no test sees it. Over seeds 1 to 300 of slice 5
(`vn2 fuzz --slice 5 --native`), where the trees of the harness now search
from the first key, the report is that of the campaign that closed RG17,
line for line: 87,048 compiled runs end as the oracle's, 2,036 of them given
a map of more than one leaf and 790 a tree, 168,792 allocations, no
finding.

### 16.48 The conditional expression, 9 December 2026

The first of the value-position decisions of phase 5, by the author's
choices of 9 December 2026 (plan, phase 5): `? c → a │ b` (core [E-Cond],
[C1], [P7]; fact logic [I14]; surface section 4.3). `syntax::Expr::Cond`
and `typed::Expr::Cond` hold it; the core text and Rails read `?`, `→` and
`│` (word form `if c => a | b`) and print it at the loosest level, so that
the second branch chains and a conditional elsewhere is bracketed.

- `resolve.rs` (`Typer::conditional`): a `bool` condition, two branches of
  the expected type, no borrow or view type, and, through
  `Typer::names_or_moves`, no branch that is a place of a type that is not
  `copy` or moves a name, through a constructor's fields or otherwise.
  Availability and the history bits of release are formulas over sites,
  and the condition of an expression is none.
- The oracle and the erased semantics evaluate the condition and the
  chosen branch only, consumed or read as the conditional is; the oracle
  counts `E-Cond`.
- The checker owes the obligations of each branch under its condition
  (`check_expr_obligations`). A conditional of `bool` is the formula
  `(c ∧ φ₁) ∨ (¬c ∧ φ₂)`, any other a fresh term `_cond` defined by
  `add_def_linear` in each case, with no interval of its type: in a formula
  a branch is a term of the integers, and with the interval `? a = 255 →
  a + 1 │ 0` at `u8` would make the case `a = 255` contradictory.
- Compiled code branches on the condition, stores the chosen branch into a
  temporary and reads it after the join. A conditional of a type that is
  not `copy` is never rooted in a name, so a reader that does not consume
  it destroys it as any temporary ([E-Temp]).

Tests: `tests/slice1/e-cond.core` (31 runs, 27 compared with the erased
semantics; `share(9, 0)` is done only if the first branch is not evaluated,
`eager(9, 0)` is stuck by its branch), `tests/slice1/checked_cond.core` (30
runs, accepted whole, 89 certificates), `tests/slice2/checked_cond_data.core` (15
runs: strings, structs and vectors consumed and read in place),
`tests/slice1_surface/conditionals.rails` (15 runs, 38 certificates, kept
by the formatter as written), refusals `reject-c1-cond-condition`,
`reject-c1-cond-branch-types`, `reject_c1_cond_moves_name`,
`reject_c1_cond_moves_field`, `reject_c1_cond_field_place`,
`reject_c1_cond_borrow` and `reject_c1_cond_view`, the checker test
`a_conditional_owes_each_branch_only_under_its_condition_e_cond_p5_i14`
(six pairs of a program accepted and one stuck and refused), and the native
tests `conditionals_run_in_compiled_code_as_in_the_oracle_e_cond` (the two
slice 1 files and the Rails file, both widths, `-O0` and `-O2`) and
`conditionals_of_data_run_in_compiled_code_as_the_oracle_runs_them_e_cond`
(allocations counted). Seven breaks each fail one of these tests: the
oracle or compiled code evaluating both branches, the erased semantics
taking the other branch, the checker owing the first branch everywhere or
giving the conditional's term the interval of its type, `resolve` letting a
branch move a name, and the Rails reader without the conditional.

### 16.49 Decisions that give a value and `x := ω(ā)`, 9 December 2026

The rest of the value-position decisions of phase 5, by the author's
choices of 9 December 2026 (plan, phase 5): a decision on the right of a
bind or an assignment whose arms give values, `x := Δ ω(ā)` with
`├ a {p} → e` or on one line (surface [U26]), and `x := ω(ā)` for an
operation with one alternative of one field ([U6]). Both are forms of the
Rails reader; the core and everything after it are unchanged.

- `surface.rs` reads a statement whose `:=` or `←` is followed by `Δ` (or
  by `name : Δ`) as a decision with `gives`, a `ValueSlot` (`Bind`,
  `Assign`, `AssignPlace`), and its arms, read with `Parser.giving`, as
  `ArmTarget::Value` unless they begin with a terminator. A vertical
  decision is found by `after_value_slot` before `is_vertical_decision`
  looks for `Δ`. `check_value_arms` refuses an arm with no target, a path
  or a block, and a decision of which no arm gives a value.
- `Elaborator::elaborate_stmt` lowers each value arm to a block holding the
  slot's bind or assignment of its value, which the decision elaborates
  under the arm's alternative as any block, refuses the call of an
  operation as a value, and `type_value_binds` gives the binds of a slot
  with no written type one type: an arm of literals only takes the type of
  the others, and two types, or literals of integers and of floats only,
  are refused by [U26].
- A bind whose value is the call of an operation (`is_operation`: a control,
  a built-in operation or `total_order`, not a function, a conversion or
  `trim`) is `elaborate_short_bind`: the decision with one arm that binds
  its one field to the name, through `elaborate_resolved_decision`, so a
  written type is held against the field's ([U8]) and `~x` is bound as a
  pattern is.

The formatter writes the slot before the decision (`decision_head`) and a
value after the arrow of its arm, on one line where it fits and in the
vertical form otherwise or where it was written so. A bind of a borrow
writes its type, `r: &string := Δ get(m, k): found {value} → value │ …`,
as any bind does ([U11]): without it the bind takes the value behind the
borrow, which the checker refuses ([O3]).

Tests: `tests/slice1_surface/value_decisions.rails` (28 runs, 133
certificates: vertical, one line, literals before the arm that types them,
a written type, `~`, an assignment, a
decision on a `bool`, a group arm, `■` alone, `⊥`, `□` and `↑` in a loop,
`x := ω(ā)` of an extern and of a defined control) and
`tests/slice2_surface/value_decisions.rails` (14 runs, 62 certificates: a
variant, strings, a field assigned, a map read, a borrow given), both in
canonical form; `decisions_that_give_a_value_refuse_arms_without_one_u26_u6`
(`tests/surface.rs`, twelve refusals, each with its clause and message);
`decisions_that_give_a_value_run_in_compiled_code_as_the_oracle_runs_them_u26`
(`tests/backend_slice2.rs`, both files as the reader gives them to the
core, accepted by the checker, at both widths, `-O0` and `-O2`, with the
oracle's end and trace and the erased semantics'). Thirteen breaks each
fail one of these tests: the arms' binds left out, the literals left
untyped (seen only once an arm of literals comes before the arm that types
it), the check of two types, of an arm with no target and of a field count
left out, the arms of one line or of the vertical form read as routes, the
vertical form not found, `x := ω(ā)` read as an expression, an operation
taken as an arm's value, the formatter without the slot, an assignment made
a bind, and the short form without its written type.

### 16.50 Conditionals in generated programs, 9 December 2026

The generator of slice 5 writes the conditional expression of section
16.48 in one program in four (`v2/src/generate/valid/conditionals.rs`).
The flag (`Generator.conditionals`) is drawn from a copy of the program's
random source, and the choice of writing one from a source of its own
(`Generator.choices`), so that a program without conditionals is the
program it was: the first 600 programs of each slice were compared text
for text before and after, slices 1 to 4 are unchanged, and 140 of those
of slice 5 changed, each of them to hold conditionals (2,325 in all).
Where such a program proposes an integer expression below the top of its
tree, one time in six it is `? c → a │ b`: a condition drawn as any
Boolean, and each branch drawn as an operand on the history narrowed by
the condition having the value that chooses it (`Lib::chosen_by`, through
`Lib::refine`), so that a branch may rely on its condition. What the
generator knows (`Lib::conditional`) is what the fact logic knows ([I14]):
the condition is evaluated with its obligations, and each branch with its
own on the history that chooses it ([P7]), or on the history as it is
where the narrowing finds that the condition cannot choose it, which asks
more than [P7]; the value is the hull of what is known of the two
branches, with no declared interval ([A9]) and no constant ([I3]).

The first campaign found that the generator took a conditional whose two
branches are one literal to be that literal. The checker gives every
conditional a fresh term, which is no constant, so a remainder by it is
one by a term ([A8]) and a product of remainders of it is bounded by the
declared intervals of its factors ([A9]); it refused seeds 454 and 484 by
[P5], rightly. The generator now gives a conditional no constant.

`generate::BREADTH_CONSTRUCTS` has 31: `conditional`, counted in the typed
program. With the release build, seeds 1 to 900 of `vn2 fuzz --slice 5
--seconds 10` give 132,024 runs with no stuck run and no difference from
the erased semantics, every construct reached and all 900 programs
accepted; the search splits 67,028 times where it split 5,843 times
before, 42,452 of them in seed 41 (40 conditionals; checked in 1.2
seconds). `--count 300 --native` gives 86,256 compiled runs that end as
the oracle's (169,690 allocations, 1,934 runs `exhausted`), and `--count
40 --seconds 10 --mutants` tries 16,801 mutants, of which `resolve`
refuses 2,403, the checker rejects 2,671, among them all 1,879 with a stuck
run, and accepts 11,726 with no stuck run; the one mutant not decided in
time is the ShiftLiteral of seed 4 of section 16.43, which has no
conditional. The audit of slice 5 was drawn again (review section 3): 44
mutants of nine changed programs came in, 42 equivalent and two valid.

Tests: `a_conditional_is_known_as_the_hull_of_its_branches_each_under_its_condition_i14`
and `a_conditional_that_names_a_mutable_name_changes_with_it` (unit tests
of `conditionals.rs`: a branch that relies on its condition, the other
branch without it, a formula, two equal literals that are no constant and
a remainder by them, the anchor, a condition that overflows, a branch that
the condition cannot choose, and the names whose definitions a Boolean
keeps); `generated_programs_with_the_forms_of_phase_five_run_to_an_end_and_reach_them`
reaches `conditional` in seeds 1 to 60; and
`the_checker_accepts_generated_programs_with_the_forms_of_phase_five`
checks seeds 1, 11, 12 and 18, which hold conditionals, and seed 69 in
place of seed 23, which held the decisions on floats until conditionals
were written in its program. Eleven breaks each fail one of these tests
or the audit's: a conditional of two equal literals taken for that
literal, a branch evaluated without its condition or with the other
branch's, the condition's obligations left out, the value of the first
branch alone, the declared intervals of the branches taken for the
conditional's, no anchor, a conditional taken as unchanging whatever it
names, none drawn, the flag drawn from the program's random source itself
(slices 2 to 4 change), and the construct not counted.

The full gate of the tenth checkpoint after `f913cc9` ran the twenty
standing campaigns on a release build of this change and compared them
with those of 8 December. Nine are byte for byte the same: every campaign
of slice 1 (the long one with the timeout of seed 326, as before), the two
of slice 2 and the mutants of slices 2 and 3. The reports
of slices 3 and 4, the native campaigns of slices 2 to 4, the mutants of
slice 4 and the long campaigns of slices 2 to 4 differ in counts of runs
(faults, `exhausted`, places lent, allocations, maps past a leaf), as the
longer maps that hosts draw since `86502df` (RG17) make them; a build of
`17b436b` gives the same report of slice 3, and every verdict but a
stuck-run count of slice 4's mutants (2,258 where it was 2,259) is as it
was. The long campaign of slice 5 accepts 9,998 of 10,000 programs as
before; the two it refuses now reach the limit of [J6] (review RC46, open).

### 16.51 Callable parameters as closed instances, 9 December 2026

The closures that the author chose on 9 December 2026 (plan, phase 5) are
in the core text, `resolve`, the oracle, the erased semantics and compiled
code. The checker refused them at first, by a stand-in, which section 16.52
replaced with the checker of them; the Rails reader ([U27]) and the
generator do not write them yet.

The core text writes a callable type `(τ̄) → τ` or `(τ̄) ■ K` as the type of
a parameter of a control, a lambda `x ↦ e` or `(x̄) ↦ e` (word form `|->`)
as an operand, `x(ē)` for a call of a parameter of function type, and a
decision on a parameter of control type as on any operation
(`typed::Type::Callable`, `typed::Expr::Apply`, `Expr::Lambda`,
`Expr::Callee`, `Operation::Parameter`). `resolve` holds them to [W14] and
[W15]: where a callable type occurs and what its types may be, that a
callable parameter is only called or passed on, and what an operand for one
is. It lifts each lambda to a function of the program, numbered after the
declared ones (`λ1`, `λ2`, …; `Function.lambda` is the number of its own
parameters): the body is typed with the lambda's parameters and the names
it captures, in the order of their first mention, each taken as a shared
borrow (`LambdaScope`), and the operand is the function with the operands
that lend those names, `&z` or a name of shared borrow type. A control
given for a parameter of control type is checked against the type, with its
alternatives in their order, and its purity ([I10]) once the program is
whole (`check_control_operands`).

`closing::closed` gives the closed program of section 4.3 of the core,
which the oracle, the erased semantics and every entry of compiled code run
in the place of the program. It keeps every control, function and name at
its index and appends a view struct for the captures of each lambda, an
empty view, and the instances `f{c̄}` that a run can reach, made from the
calls of the controls that take no callable parameter and then from the
instances themselves. In an instance a callable parameter keeps its place
with the type of the view; `x(ē)` calls the function given, with the fields
of the view after `ē` for a lambda; a decision on a parameter is one on the
control given, at the same site; a parameter passed on passes its view, and
the callee's instance is the one for what it stands for, so a recursion
through a callable parameter is one instance that calls itself. The
precondition and the conditions of an instance call what its parameters
stand for, which the oracle evaluates as it evaluates any function
([E-Formula]). A control that takes a callable parameter keeps its
parameters and the body `⊥`; nothing invokes it, no run may start in it
(`not-an-execution`), and compiled code emits none (`Control::takes_callable`).
`expand` keeps the calls of such controls (`Reason::Callable`).

Three questions that the code asked of the specification are answered there
(core, change row of 9 December): the alternatives of a control given for a
parameter of control type are those of the type in their order, since an
arm names an alternative by its place; a callable parameter is not taken
into the care of a boundary, so no contingency calls one; and an instance
has one parameter of the view type in the place of each callable parameter,
not one for each capture, which keeps the names of the instance those of
its control. [E-Operands] says that a lambda lends where a capture lends.

`v2/tests/closures/e_callable.core` has 27 runs (22 compared with the erased
semantics; stuck by `X2 E-Var`, `X7 E-Arith` and `X7 E-Exit`): functions,
controls and lambdas given, captures of copy names, a vector, a string, a
borrow, a box, a payload and a loop parameter, two lambdas for one control,
lambdas of two parameters, parameters passed on, a recursion that passes
its parameter on, a capture of the outcome of such a call, a condition that
calls the parameter and holds or breaks with what it is given, a division
by a captured zero in a lambda's body, and a move that comes before the
loan of a lambda written first ([E-Operands]). `v2/tests/closures.rs` runs
them, reads them back as they print, holds 41 refusals each to its clause
([W14], [W15], [C1]), checks that no run starts in a control with a callable
parameter, that expansion keeps their calls and runs the program, that the
checker refused them by the stand-in (until section 16.52), and that compiled code runs the 22
runs that end at both widths and at -O0 and -O2 as both semantics do.
Sixteen mutants were tried; fourteen fail these tests: one instance
whatever the operands, a lambda called without its captures or with them
in reverse, a parameter passed on that stands for another function, the
conditions of an instance left without the call, the alternatives taken in
any order, impure controls given, a callable parameter taken into care, a
lambda that captures an exclusive borrow, a function with a precondition
given, no word form, expansion of such a call, compiled code of the
program and not of the closed one, and the checker without the stand-in.
Two are equivalent for runs, and wait for the checker: a captured name
typed in the lambda's body as the value and not as the borrow (a name of
borrow type stands for its value, [W8]), and a lambda that does not lend
in `Expr::lends`, since the closed program lends through the view that it
becomes.

### 16.52 The checker of callable parameters, 9 December 2026

The checker checks the programs of section 16.51 as section 4.3 of the core
and [I8], [I10] and [P9] of the fact logic say; the stand-in is gone. It
checks the program as written, not the closed one: a control with a callable
parameter is checked once, for every operand it may be given.

- `check::Env` has, for each callable parameter of the control whose names
  it reads, what the parameter stands for (`Given`): in the control's own
  body and signature its symbol (`Given::Symbol`); where a formula of a
  callee's signature is read at an invocation, the operand given
  (`given_operands`): a named function, a lambda with the terms of the
  names it captures at the statement, a named control, or the caller's own
  symbol for a parameter passed on. A captured outcome keeps them with its
  operands ([I12]); where the capture is not seen nothing is known of them
  (`Given::Unknown`, a fresh name for each call).
- A call `x(ē)` is the term `AtomTerm::Parameter(ParameterSymbol::Call(i),
  t̄)` for a symbol (`1 ≤ t` where its result is a `bool`), and otherwise
  the body of the function or lambda given with the argument expressions
  for its parameters, the names a lambda captures read as parameters after
  those of the names read (`applied`). The application has no range of its
  own (fact logic, change 28).
- A decision on a control parameter is a pure decision with the symbols
  `ParameterSymbol::Alternative(i)` and `Payload(i, a, f)` over its
  operands; its control has no precondition, faults, effects or condition
  to check ([W14]). A decision on a pure control with callable parameters
  has the symbols of the control over its operands, in which each callable
  operand is a number of its own (`Given::key`: four times the index of
  the function, lambda, control or parameter passed on, plus its kind),
  followed by the terms that each lambda captured ([I10]).
- A lambda's body is checked where it is given ([P9]): in
  `check_expr_obligations`, with a fresh name of its type for each of its
  own parameters and the term of each captured name at the statement, on
  the statement's histories, after the operands that lend nothing. A
  lambda's ownership is checked as a function's (`check_function`), whose
  facts it skips. The loan pass lends each captured name shared for the
  operation, as the view of the captures does ([L1]), and a call of a
  function parameter accesses its arguments as a function call does.
- The search and the kernel pair two applications of one parameter symbol
  as two of any symbol ([S5]); the certificate text writes them
  `parameter-call`, `parameter-alt` and `parameter-pay` (section 10).

`v2/tests/closures/checked_callable.core` is a file the checker accepts
whole (200 certificates, validated again from their text): a condition and
a precondition that call a function parameter and are read with a lambda
or a function at the call, a symbol called twice on equal arguments, a
lambda that divides by a captured name or calls a function with a
precondition that the facts at its statement prove, decisions on a control
parameter and on an instance taken twice, a parameter passed on and through
a recursion, a lambda of two parameters whose body is a conditional,
captures of a vector, a string and a borrow, and a captured outcome of an
instance. Its 19 runs are done, compared with the erased semantics and run
in compiled code at both widths, -O0 and -O2. Thirteen programs
`reject_*.core` beside it are each stuck in a run and refused by their
clause ([P4], [P1], [P5], [P3], [P6], [L3], [O2]), among them decisions on
two instances given two controls or two lambdas, which are not taken for
one; `reject_p5_lambda_parameter_is_any_value.core` has no stuck run and is
refused by [P5], since a lambda's parameter is any value of its type
([P9]).

Fifteen mutants were tried (scratch break runner); fourteen fail these
tests: a call of a parameter as a fresh name each time, the body of a
lambda in a formula as a fresh name, no check of a lambda's body where it
is given, its captured names fresh there, a callee's precondition read with
nothing known of its operands, one key for every operand, no symbols for a
decision on a control parameter, a lambda that lends nothing or reads
nothing, a lambda checked as a function with fresh captures, a captured
outcome without its operands, no pair rule for the symbols in the kernel or
in the search, and a certificate text that reads a call as an alternative
(caught by reading the text back term for term). One is equivalent: the
captured terms left out of the arguments of an instance's symbols. A lambda
is written at one statement, so no two decisions in a body share its key,
and the captures distinguish nothing the key does not; [I10] states them,
and they stay.

### 16.53 Callable parameters in Rails, 9 December 2026

Rails reads and writes the callable parameters of sections 16.51 and 16.52
([U27] of the surface); the core has nothing new.

- The reader (`surface.rs`): `Parser::parameter_ty` reads the type of a
  parameter, a type or a callable type: `τ → τ` with one parameter,
  `(τ̄) → τ` with several or none, `(τ̄) ■ K` (`callable_contract`: the
  alternatives with the names and types of their payloads; a condition is
  refused by [W14], a group, a declared outcome and an alternative listed
  twice by [U27]); a control type without brackets is refused. Which
  parameters may have one is left to `resolve` ([W14]). `Parser::argument`
  reads an argument of a call, an expression or a lambda `x ↦ e`,
  `(x̄) ↦ e`, `() ↦ e`; where one may stand is left to `resolve` ([W15]).
- The elaborator: `Elaborator::defined_signature` gives the parameter
  types and the contract of a parameter of control type, which a control of
  that name does not hide, or of a defined control, wherever the reader
  took a control's: a decision, a capture, a call statement ([U6]) and a
  bind `x := ω(ā)`. A decision on a call of a parameter of function type is
  a Boolean decision, as on a function, and `expr_type` gives the call its
  result type. Arguments for a callable parameter pass to the core as
  written.
- The formatter: `format_surface_type` writes a callable type, one
  parameter of a function type without brackets, and
  `format_surface_expr_prec` a lambda, one parameter without brackets.
- Modules (`surface/modules.rs`): the renamer keeps the names that a
  declaration binds, its parameters among them, in the order it reads
  them (`Renamer.values`), and renames an operand of a call of a control
  that is a name of a function or a control of the file, or `a.f` of an
  import, as its declaration, where no value of that name is bound before
  it (`Renamer::operands`). Found with it, RS18: the name of a call in an
  expression was renamed only as a function's, so a bind `x := ω(ā)` in an
  imported file decided the entry file's control of that name; it is
  renamed as a function's or a control's now.
- Expansion (`expand.rs`), found with it, RB22: a callable parameter hides
  the control of its name in its control's body, so the body puts in place
  neither that control nor one whose body decides on that name
  (`hidden_by`, `visible_to`, `Reason::Hidden`); `vn2 expand` of
  `callable.rails` panicked before.

`v2/tests/closures/callable.rails` is accepted whole (193 certificates) and
its 20 runs are done: function types of one, two and no parameters and of
a borrow, control types with and without payloads and of one alternative,
lambdas of one, two and no parameters that capture copy names, vectors, a
string and a borrow, named functions and controls, parameters passed on, a
decision on a control parameter that a control of its name does not hide,
a Boolean decision on a call of a function parameter and on a name bound
to one, an exit of `■ auto` that gives one, and a call statement of a
control parameter.
`tests/closures/modules.rails` and `tests/closures/lib/apply.rails` give a
function of the entry file and `lib.halve` for a callable parameter of an
imported control, and the imported file gives its own function and binds
its own control, though the entry file declares both names, and binds a
local of the name of its function before an operand (4 runs, 53
certificates). `v2/tests/closures.rs` runs both in the oracle, the erased
semantics and compiled code at both widths and both levels, holds the
formatter to them and to the word form (`->`, `exit`, `|`, `|->`, `if`),
refuses 19 misuses each by its clause, and refuses two programs in Rails
whose lambda gets a run stuck ([P5], [P4]);
`a_bind_of_an_operation_decides_the_control_of_its_own_file_rs18`
(`v2/tests/modules.rs`) holds RS18.

Twenty-two mutants each fail these tests (scratch break runner): no function
type of one parameter, a control type read as a function type, an
alternative listed twice or a condition let through, the payload of a
control type dropped, no lambda of one parameter or of several, no
signature of a parameter of control type, a control of its name taken
before the parameter, no Boolean decision on a call of a function
parameter, no type of such a call, a function type of one parameter or a
lambda of one parameter written in brackets, a lambda written as the core
writes it, the call of a bind renamed as a function only (RS18), no operand
renamed, a bound name renamed too, no qualified operand, a binder not
kept, and in expansion the hidden names taken without the recursive
controls, nothing hidden, or a callee that decides on a hidden name put in
place. Three of them were caught only once the tests had a case for them: a
control whose contract differs from the parameter's it would hide, an exit
of `■ auto` that a call of a function parameter gives, and a lambda whose
body the two printers write differently (`n.trim()`).

### 16.54 Generic controls with callable parameters, 9 December 2026

A generic control takes callable parameters ([U27], [U24] of the surface);
the core has nothing new, since every instance is a closed declaration and
section 16.51 closes it as any other.

- Instances (`surface/generics.rs`): `substitute` and `close_type` go into
  the types of a callable type (`Callable::types_mut`, `typed.rs`), so the
  instance `first⟨u32⟩` of `first<item>(source: &[item], accepts: &item →
  bool)` has `accepts : (&u32) → bool`, and a written `pair<t>` inside a
  callable type is the instance `pair⟨u32⟩`. `unify` matches a callable type
  part by part: its parameter types in order, then its result or the
  payload types of each alternative in order (W14 asks for the order), and
  `unresolve` gives the names of the types inside it.
- Inference at a call (`resolve.rs`): `Builder::operand_types` gives the
  types of the arguments of a call of a generic control. A lambda gives none
  ([U27]: it gives a type parameter nothing), nor does the name of a generic
  function or control; the name of another function or control gives its
  callable type, so the control `usable` given for `test: (&item) ■ matched
  │ skipped │ failed {reason: error}` gives `error = string`. Every other
  argument gives its type as before (`Typer::kind`, `Typer::instance_at`).
- A generic operand (`Builder::callable_operand`): a generic function or
  control given by its name is the instance that the parameter types of the
  callable type give, as a call's argument types give one: `always<t>(x:
  &t)` for `&u32 → bool` is `always⟨u32⟩`. The instance must then be of the
  callable type, as any named operand ([W14]).
- The abstract instance: [W14] refuses a resource in a control type, and
  the resource that stands for a type parameter (`‹f.p›`) is not one
  (`resolve::stands_for_parameter`, which `surface/generics.rs` now asks
  too); it is a type of the kind `must` ([U24]). An instance at a resource
  is refused where it is resolved, by [W14].
- Found with it and closed, RS20: `substitute`, `close_type` and `unify` had
  no arm for `box<…>`, so `struct holder<t> {inner: box<t>}` was refused at
  every use. Found with it and open: RS19 ([U11] at an instance whose type
  argument holds an obligation) and RS21 (a decision on a value of a
  generic variant type in a control that is not generic); review section 8.
  RS19 also refuses an expression that is not a place given for a borrowed
  parameter of a type parameter, which is why no test gives `[]` for the
  source of `first`.

`v2/tests/closures/first_match.rails` is the reference program of the syntax
lab with the entry taking its readings and limit; it imports
`experiments/syntax_lab/rails/search.txt` as it is written there (7 runs;
49 certificates for the instances and 87 for the abstract instances).
`generic_operands.rails` gives a generic function and a generic control by
their names, named functions and controls whose types give a type
parameter, also through a struct payload, a generic struct in a callable
type of a generic control and of one that is not, a callable parameter
passed on from one generic control to another, type parameters that only
the result or the parameter types of a named function give, and a lambda
over strings (19 runs; 128 and 219 certificates). `v2/tests/closures.rs` runs both in the
oracle, the erased semantics and compiled code at both widths and both
levels, reads the instances that the printed core program names, checks
`search.txt` alone (38 certificates for its abstract instances), and
refuses six misuses each by its clause: a type parameter that only a
lambda would give ([U20]), an instance whose control type holds a resource
(the same program with a struct is accepted), a generic control or
function whose instance is not of the callable type, a named function of
another type than the other arguments give, and a function type of a bare
type parameter in the abstract instance ([W14]).
`tests/generics/boxes.rails` holds RS20.

Sixteen of eighteen mutants each fail these tests (scratch break runner):
`substitute` or `close_type` without the callable arm, `unify` without it,
without the result of a function type or without the parameter types of a
callable type, `substitute`, `close_type` or `unify` without the box arm
(RS20), a lambda whose type is asked of it, a generic name whose type is
asked of it, a named function or control that gives nothing, a named
control that gives no payload types, no instance of a generic operand, and
a stand-in that counts as a resource in a control type, or no resource that
does. Two of them were caught only once `generic_operands.rails` had a case
for them: a type parameter that only the result of a function gives
(`produce<t>(f: () → t)`), and one that only its parameter types give
(`ignores<t>(f: &t → bool)`, a control that does not call `f`, since RS19
refuses `[]` for a borrowed source). Two are equivalent: `unresolve`
without the callable arm or the box arm binds a type parameter to the
resolved type of a struct rather than its name, which makes the same
instance, since the identifiers of declared types do not change from one
round of instances to the next.

### 16.55 The marks of generic code, 9 December 2026

RS19, closed in part (review section 8). [U11] says that generic code moves
a value of a type parameter unmarked and that the call that instantiates it
carries the mark; the reader asked the template's types instead.

- `Elaborator::slot_holds_obligation`: a slot whose declared type names a
  type parameter of the declaration called (`names_type_parameter`: a name
  that no declaration declares, or `S<τ̄>` as only a template writes it)
  takes the mark that the type of the value given asks for.
- The hidden name of an expression that is not a place, given for such an
  `&τ`, has the expression's own type, so `count_of([5, 6, 7])` for
  `source: &[item]` binds `[u32]`; `[]`, which has no type of its own, is
  refused there, as anywhere without a written type.
- `Elaborator.unmarked`: the instances at types that the program writes,
  which `make_instances` records (`generics::is_abstract` tells the
  abstract instance, at the template's own stand-ins, which is held to the
  marks); an instance is not held to them again.

Left open: a payload binder of a generic callee has the template's type in
the caller, so `unwrap(▾b)` for `b: boxed<t>` given back at a resource is
refused; it waits for RS21.

`tests/generics/resources.rails` (3 runs, 51 certificates),
`reject_u11_unmarked_instance_argument.rails` and
`reject_u11_marked_parameter_value.rails` (`v2/tests/generics.rs`).
Five of six mutants each fail these tests (scratch break runner):
instances held to the marks, the abstract instance not held to them, the
mark taken from the slot's type alone, the hidden name given the template's
type, and no type parameter seen inside a vector. Not reached: `S<τ̄>` taken
for no type parameter; a slot of a generic struct type is given a value of
an instance type, which is not declared when the body of a declaration that
is not generic is elaborated (RS21).

### 16.56 Instances declared before the bodies, 9 December 2026

RS21, closed (review section 8). `elaborate_decls` (`surface.rs`) made the
instances that the written types of the declarations name (`close` records
them) only in the rounds of `make_instances`, after it had elaborated the
bodies of those declarations; a body that is not generic did not see
`choice⟨u16⟩` as a variant, so `Δ c` on `c: &choice<u16>` was read as a
Boolean decision, and did not see a `choice⟨ticket⟩` hold an obligation.

- `declare_pending` makes and declares every instance named and not yet
  made, each with its contract, before any of them is elaborated, and
  records an instance at types the program writes in `Elaborator.unmarked`;
  `make_instances` uses it for each round.
- `elaborate_decls` calls it after the declarations and their contracts are
  declared and before any body is elaborated, and elaborates those
  instances with the declarations.

`tests/generics/instances_in_bodies.rails` (5 runs, 130 certificates,
`v2/tests/generics.rs`). Controls that are not
generic decide on a `choice<u16>` through a borrow and by value, read the
fields of a `pair<u32>`, and give a `choice<ticket>` to a generic control
with the mark that its type asks for, which reaches the `S<τ̄>` arm of
`names_type_parameter` (16.55). Four mutants each fail the test (scratch
break runner): no early declaration, its instances left out of the program,
its instances held to the marks again, and `S<τ̄>` taken for no type
parameter. A template takes such a value apart by `Δ ▾c`; unmarked, the
decision lends it, and the abstract instance refuses a payload moved out of
the loan ([O3]).

### 16.57 The binders of a generic callee, 9 December 2026

RS19, closed (review section 8): the part that 16.55 left open. A payload
binder of a call of a generic control had the type that the template's
contract writes, so `unwrap(▾b)` for `b: boxed<t>` given back at a resource
was refused ([U11]: no obligation seen), `Δ ▾c` on a `choice<t>` given back
was not read as a decision on a variant, and `{b: boxed<u32>}` was refused
([U8]: another type than the contract's).

- `generics::Instances::instance_types`: the types of the template's
  parameters unified with those of the arguments ([U20], `unify`), each
  payload type whose parameters are all given substituted and closed to
  the instance that it names (`close_type`); one that names an associated
  type `p.x`, or a parameter that no argument gives (a lambda gives none),
  is left as it was.
- `Elaborator::contract_at`, which `defined_signature` asks for every
  defined control (decisions, binds, call statements, captures and
  `forward`), applies it to a generic control's contract and
  makes and declares the instances so named (`declare_pending`); they are
  kept in `Elaborator.early` and elaborated into the program after the
  bodies of the round (`elaborate_decls`, `make_instances`). The elaborator
  holds the instances of the program behind an `Rc` for it; the abstract
  instances are added while it holds none.

`tests/generics/binders.rails` (5 runs, 166 certificates,
`v2/tests/generics.rs`). A boxed ticket given back and given
on with the mark, a variant given back and decided by `Δ ▾c`, a binder
written `{b: boxed<u32>}`, a bind `c := offer(x)`, and a generic control
that calls two others, used at a resource. Eight mutants each fail the
suite (scratch break runner): the template's contract at every call, types
substituted and not closed, closed and not substituted, instances named and
not declared, those made in the bodies or in the instances left out of the
program, an associated type substituted (the corpus library and the trait
tests), and a type with a parameter that no argument gives closed.

### 16.58 Closures in generated programs, 9 December 2026

The generator of slice 5 writes the closures of sections 16.51 to 16.53 in
one program in four (`v2/src/generate/valid/closures.rs`). The flag
(`Generator.closures`) is drawn from a copy of the program's random source,
and every choice of the closures from a source of its own
(`Generator.lambdas`), so that a program without them is the program it
was: the first 600 programs of each slice were compared text for text
before and after, slices 1 to 4 are unchanged, and 157 of those of slice 5
changed, each of them to hold closures. Such a program has:

- one or two **choosers** (`j0`, `j1`) before its controls: defined controls
  of one or two integer or Boolean parameters that test them and give one
  of two or three alternatives, each with no payload or one integer. A
  chooser is pure and has no precondition, no condition and no `faults`, so
  it is an operand for a parameter of its control type ([W14]); it is
  called and entered as any control;
- in two of three of its controls that are not async, not entries, do not
  fault and are not contingent, one callable parameter after the others: of
  the type of a callable parameter of a control before it (so that it may
  be passed on), of a function with no precondition, of a chooser, or a
  function type of integers and Booleans of its own. The first statement
  of the body uses it, and so may later ones outside contingencies: `v :=
  x(ē)` for a function type, the name with the interval of its type and no
  more ([I8]), and `Δ x(ē)` for a control type, every alternative possible
  and each payload any value of its type ([I10]). Nothing the signature
  says depends on it;
- a control written last, with no callable parameter, so that those with
  one have a caller more; such a control is invoked by decisions only
  ([W14]): the host enters none (`generate::entry_runs` skips it), no named
  boundary invokes one, and the generator captures none of their outcomes
  nor gives their outcome type to a value.

The operand for a callable parameter is, one time in two where there is
one, a parameter of the calling control of the same type, passed on; then,
for a function type, one time in two a function of that type with no
precondition by name, and otherwise a lambda; for a control type, a chooser
of that type by name. A lambda's parameters are fresh names with the
intervals of their types, and its body is an expression of the result type
over them and over the integers and Booleans that the operation can read
and that no operand before it lends exclusively; one lambda in four
captures nothing. Its obligations hold for every value of its parameters
and wherever the operation is, as [P9] asks, and the names it reads are lent
shared for the operation ([L1]). A decision step of its own
(`Step::Invoke`) invokes a control with a callable parameter where one may
be invoked.

`generate::BREADTH_CONSTRUCTS` has 40: `function-parameter`,
`control-parameter`, `apply-parameter`, `decide-parameter`,
`lambda-operand`, `lambda-capture`, `function-operand`, `control-operand`
and `pass-on-operand`, counted in the typed program. With the release
build, seeds 1 to 900 of `vn2 fuzz --slice 5 --seconds 20` give 143,340
runs with no stuck run and no difference from the erased semantics, every
construct reached and all 900 programs accepted. `--count 300 --native`
gives 94,140 compiled runs that end as the oracle's (171,954 allocations,
1,954 runs `exhausted`; the controls with a callable parameter are
compiled as closed instances only, section 16.51), and `--count 40
--seconds 10 --mutants` tries 18,145 mutants, of which `resolve` refuses
2,586, the checker rejects 2,872, among them all 1,962 with a stuck run,
and accepts 12,687 with no stuck run; every mutant was decided in time.
The audit of slice 5 was drawn again (review section 3): 34
mutants of 13 programs came in, 33 equivalent and one valid.

Tests: `generated_programs_with_the_forms_of_phase_five_run_to_an_end_and_reach_them`
reaches the nine constructs in seeds 1 to 63 (seed 63 holds the one
function given by name), and
`the_checker_accepts_generated_programs_with_the_forms_of_phase_five`
checks seed 49 too, which passes a parameter on, besides seeds 2 (a control
parameter, a decision on it and a chooser given by name), 13 and 14; and
`the_closures_of_the_first_900_programs_of_slice_five_resolve_w14_w15`
resolves the first 900 programs and asks for at least five of each shape
of operand and parameter among them, which seeds 1 to 63 hold one or two
of (since 15 December 2026 it is
`the_closures_of_the_first_1200_programs_of_slice_five_resolve_w14_w15`
and resolves 1,200, section 16.217). Of 13 breaks, the tests catch eight: a lambda's parameters taken to
be 1, a call of a function parameter taken to give 0, a control parameter
taken to give its first alternative, the host entering a control with a
callable parameter, a parameter of another type passed on, a named
boundary invoking such a control, a chooser of another type given, and a
callable parameter read as a name (the generator then loops, and the
harness tests hang). Two change none of the first 900 programs, so no test
can see them there: a function with a precondition given by name (none has
the type of a callable parameter there; `resolve` refuses one by [W14])
and a lambda reading a name that an operand before it lends exclusively.
Two lift restrictions of what is written rather than guards, and every
test passes with either lifted: an outcome of such a control captured, and
a lambda that captures floats and data; neither is written yet. The
thirteenth showed that the lending of what a lambda captures was dead code
(the lambda is the last operand, and it captures copies), and it is gone.

### 16.59 Mutations of closures, 10 December 2026

`mutate.rs` has two kinds more, each aimed at a rule of a lambda given as an
operand that a run can find broken:

- `LambdaParameter`: a name that the body of the lambda reads where the call
  is, or an integer literal in it, is replaced by a parameter of the lambda
  of its type. What the body owes must then hold for every value the callee
  gives it, not only for the value read before ([P9], X7). A name's type is
  read from the program as `resolve` types it; a literal has no type in the
  text, so a literal replaced by a parameter is kept only where `resolve`
  takes the mutant. Each read is a mutant of its own.
- `CaptureLent`: a name that the body reads is replaced by the root of a
  place that another operand of the call lends exclusively, where the two
  have one type. The lambda lends the name shared for the call beside the
  exclusive loan ([L1], [L3]); whichever loan is made second ends the
  other, and the callee is stuck where it uses the dead one (X4 [B1]).

The mutants of these kinds come after all others, so that the mutants of a
program are those it had, at the same places, and then those of its lambdas;
the key of a mutant in the audit's draw (`audit::order`) depends on its
place, so an entry of the audit stays the mutant it was. An operand of a
callable type swapped for another of its type is no kind: no signature that
the generator writes says what its callable parameter gives, so what the
callee and the caller know of the operand is its type ([I8], [I10]), and no
such mutant can be stuck. The body of a lambda is mutated as any expression
besides (`ShiftLiteral`, `FlipComparison`).

`mutations_of_closures_are_stuck_and_rejected_p9_l3` (`v2/tests/closures.rs`)
has a program of six callers. `scaled` and `divided` read a captured name in
arithmetic that holds for its value at the call, so the mutants
`y ↦ y * 3` and `y ↦ k * y` with `4000000000`, and `y ↦ k + 100 ÷ y` with
`0`, are stuck (X7 E-Arith), and `y ↦ k + y ÷ k` is valid. `compared` and
`looped` (a lambda in a loop body, given in a `capture`) read one in a
comparison (`y < y`, valid). In `lends`, the lambda's capture of a vector
replaced by the vector that the first operand lends exclusively is stuck
(X4 B1), and `shares`, beside a shared loan, has no such mutant. Neither
`len(w) = y` (a literal of another type) nor `len(y) = 0` is made. The test
names every mutant of the two kinds and the line each changes, and the
checker rejects every stuck mutant of the program, of any kind. Of seven
breaks of the code, the test catches seven: a captured name replaced by a
parameter of another type, a literal kept where `resolve` refuses it, a
capture beside a shared loan taken for one beside an exclusive loan, every
read replaced instead of the one named, the mutants of closures put first,
and the lambdas in loops and in captures not reached. Two filters are
defensive and the test cannot see them: the parameters of a lambda are never
its captures (no generated name of a lambda is a name of its control), and
only literals of integer parameters are tried (`resolve` refuses the
others anyway).

In generated programs the kinds are few, since the generator's lambdas
read few captured names and many literals, and no operand beside a lambda
lends exclusively: of the nine programs with closures among seeds 1 to 40
of slice 5, three have `LambdaParameter` mutants (seeds 13, 37 and 38, 25
mutants: 14 rejected by the checker, 4 of them with a stuck run, and 11
accepted), and none has a `CaptureLent` mutant. The mutants of every other
kind of those nine programs are those of before, kind for kind.
The audit of slice 5 was drawn again (review section 3): the same 145
draws and the same 100 mutants, none of the new kinds among them.

The full gate of the tenth checkpoint after `819456f` ran the twenty
standing campaigns on a release build of this change and compared them
with those of `819456f` (section 16.50). Eighteen are byte for byte the
same: every campaign of slices 1 to 4, checked, native, mutant and long
(the long one of slice 1 with the timeout of seed 326, as before). The two
of slice 5 differ, as the closures of section 16.58 and the kinds above
make them. Seeds 1 to 10,000 give 1,601,463 runs (1,472,307 before) with
no stuck run and no difference from the erased semantics, every construct
reached, and 9,997 programs accepted: the checker refuses seeds 3338 and
4762 at the limit of [J6] in the same places as before (review RC46), and
seed 1031, a program that the closures changed (it gained a chooser and
holds no lambda), passed ten seconds under a load of about 20; alone it is accepted in 3.3 seconds of the processor. The
mutants of seeds 1 to 40 are 18,170: `resolve` refuses 2,586, the checker
rejects 2,885, among them all 1,965 with a stuck run, and accepts 12,698
with no stuck run. The 25 more than at `bf76ee5` are the `LambdaParameter`
mutants above; the mutant of seed 4 that took the checker past ten
seconds in every campaign before `bf76ee5` (review section 3) did so
again, and so it counts one rejection fewer.

### 16.60 Slices, 10 December 2026

The author chose on 10 December 2026 that `&[τ]` is the slice (plan, phase
5): `&p[e₁..e₂]` is a shared borrow of the elements of the vector `p` from
`e₁` up to, and not including, `e₂` ([E-Slice], section 6.1, [E-Index],
[C1], [P5], [L1] of the core; [I7] of the fact logic).

- The core text reads and writes `p[e₁..e₂]` (`syntax::Expr::Slice`, the
  token `..`), and Rails reads it where a shared borrow is expected, with
  or without `&`, and writes `..` for the `..` or the `…` that it read.
- `resolve` makes the range the last step of the place of a shared borrow
  (`typed::PlaceStep::Range`, `Typer::range_place`), with bounds of type
  `usize`, and refuses an exclusive slice and a range anywhere else by
  [C1] (`refuse_range`).
- The oracle and the erased semantics have the runtime step
  `RuntimeStep::Range`: the value at a range is the vector of its elements;
  `RuntimePlace::element` and `range` count an index and a range through a
  range from its first element, so that a place through a slice is one of
  the vector; `contains` and `overlaps` follow section 6.1, so that a write
  to an element within the range or a change of shape ends the slice
  ([B2], [B5]) and a write outside it does not; a host lends within the
  range it is given (`extended`). A slice is counted as `E-Slice`, and is
  stuck `X7 E-Slice` where its bounds are out of order or past the end of
  the vector or of the range that the place already is.
- The checker gives a slice a fresh logical name whose length is `e₂ - e₁`,
  guarded by the bounds, so that the fact that a length is never negative
  proves nothing of them (`translate_slice_term`); asks [P5] of the bounds
  (`check_place_obligations`); makes no abbreviation of a slice bound to a
  name ([I7]); and gives it the loan of an element, which covers every
  element of the vector ([L1]).
- Compiled code refused a slice by a stand-in (`codegen::refuse_slices`,
  review RB23) until section 16.61.

`v2/tests/slices.rs` (6 tests) runs `v2/tests/slices/e_slice.core` (15
runs, 9 compared with the erased semantics; stuck `X4 B1`, `X7 E-Index`,
`X7 E-Slice`) and holds the checker to it: it refuses exactly the five
controls with a stuck run, by [P5] for X7 and [L3] for X4, and
`write_outside`, which no run gets stuck. `slices.rails` reads, checks
(its certificates validate again from their text), runs and formats.
Six misuses are refused by [C1], and an exclusive slice in Rails too.
Thirteen of fifteen breaks of the code fail one of these tests. Of the
other two, one takes away the guard on the length of a slice, which no
statement reaches, since the checker proves the bounds before it knows the
length, and the other changes how a host's step into a range is counted,
which no host names.

### 16.61 Slices in compiled code, 10 December 2026

Compiled code passes a shared borrow of a vector as its data and its length,
as the author chose on 10 December 2026 (plan, phase 5), which closes review
RB23.

- `&[τ]` is `%vn2.slice = { ptr, usize }` (`codegen::is_slice`,
  `llvm_ty`), two words of the crate's layout (16 bytes at both widths); an
  exclusive borrow of a vector stays its address, since a push may move its
  storage.
- A slice is made from the vector at a place, its data and its length
  (`IrEmitter::slice_of`), and from a range of one, the address of the
  first element of the range and its length (the `PlaceStep::Range` arm of
  `emit_place_ptr`); a slice of a slice is a range of the same elements.
- Where code reads a vector at an address (an index, `len`, `clone`, a
  built-in, the harness's printer), a slice is given a header in the frame
  of the activation with its data, its length and a capacity of its length
  (`IrEmitter::slice_header`); nothing writes through a shared borrow, so
  the header is only read, and LLVM takes it apart where nothing else sees
  it. `borrow_target`, `load_borrow_target` and `borrow_at` go between the
  two for any borrow.
- Calls of functions and controls, `supervise`, the frames of tasks, view
  fields, payloads, loop parameters, the payloads of `get` and `entry_at`
  on a map whose values or keys are vectors, and a vector field that a
  decision through a borrow lends hold and pass the two words.
- A C host gives and takes a slice as `struct vn2_slice { const void *data;
  usize len; }` at its address, as it does any aggregate; this keeps the C
  interface free of the rules by which LLVM and C would place two words in
  registers. A host control is given one so, and the native harness's stub
  reads it as a vector at a header of its own.

`v2/tests/slices/checked_slices.core` (15 runs, 197 certificates, accepted
whole) goes through each of these, and
`compiled_code_runs_a_slice_as_its_data_and_length_rb23` runs it with the
clause file (9 runs) and `slices.rails` (1) in compiled code, at both
widths, unoptimized and optimized, against the oracle and the erased
semantics, events included; `a_c_host_gives_and_takes_slices_as_their_data_and_length_rb23`
compiles `to_a_host.core` with the C host `v2/tests/slices_host.c`, which
gives slices, takes one back that points into its elements, gives a view
that holds one, and implements a host control that lends from one. Ten of
eleven breaks of the new code each fail one of these tests: the length or
the start of a range, the length read from the capacity of the vector,
`get` making its slice on the other alternative, `entry_at`, a decision
through a borrow and a host each storing an address where a slice belongs,
the stub reading its argument as a vector, the C entry taking a slice by
value, and the header without the length. The break of the capacity passed
until the file borrowed a vector that a push had grown (`pushed`), whose
capacity is past its length. The eleventh gives the header of a slice a
capacity of 0, which nothing reads, since no operation through a shared
borrow reads a capacity.
The kernel drivers of `ordered_bounds`, `first_match`, `owned_fold` and
`ordered_maps` give their vectors as slices now. Against a build of
`a41aeb1`, clang gives three kernels the same machine code and the rest
fewer instructions where a slice is passed within the module; the paired
timings at a load of 12 to 34 decide nothing, and a timing on a quiet
machine is owed (review RB23).

### 16.62 The forms of `∀`, 10 December 2026

Rails has the four forms of `∀` that the author chose on 10 December 2026
(plan, phase 5; surface [U10]): the positions of a vector `∀ i, x ∈ p`, the
entries of a map in the order of their keys `∀ k, v ∈ m`, the elements of a
vector by value `∀ x ∈ ▾v` (corpus limit O1), and a range of integers
`∀ i ∈ a..b`. Each elaborates into a loop of the core
(`Elaborator::elaborate_forall`, with `walk_of` and `range_type` choosing
the form, `ForEach` and `Walk` in `surface.rs`), so the core, the oracle,
the erased semantics, the checker and compiled code are unchanged:

- the positions are the loop of `∀ x ∈ p` with its index named;
- the entries are a loop over positions that decides `entry_at(&m, i)` and
  goes round with the position it gives, with the invariant `i ≤ len(m)`;
- by value, the loop holds the vector left and decides `take` on it; the
  vector is moved, and what is not taken is released with the vector left;
- a range binds its ends once, before the loop, and tests `i ≥ b` with the
  invariant `a ≤ i`; the type of `i` is that of either end, `u32` where
  both are literals ([G3]).

`SurfaceStmt::ForAll` holds one name or two and the end of a range; the
reader takes `∀ i, x ∈ p`, `∀ x ∈ ▾v` and `∀ i ∈ a..b` (and their word
forms `for i, x in p`, `for x in move v`, `for i in a..b`), and the
formatter writes them back.

`v2/tests/slices/for_each.rails` (23 runs, 313 certificates, accepted
whole) has each form: positions found and the last even one, entries
through a shared and an exclusive borrow and in a local map, strings and
resources that each iteration closes by value, and ranges from an
expression, signed, of literals, empty and nested.
`v2/tests/slices/stuck/for_each_bounds.rails` (13 runs) holds what each
form lets the checker know against the oracle: a range gives `a ≤ i < b`
(an index and a subtraction proved), and the checker refuses exactly the
five controls in which a run is stuck, by the clause that excludes the
state: an index past a range not bounded by the length and a subtraction
below its start ([P5]), a removal from the map that the walk is at the end
of ([P2], the invariant at `↑`), a walk by value that leaves with
resources not taken ([O5]) and a read of the vector after it ([O2]).
`each_misuse_of_a_form_of_for_each_is_refused_u10` refuses ten headers by
[U10]. Every run of both files that ends runs in compiled code as in the
oracle and the erased semantics, at both widths, unoptimized and
optimized (`the_forms_of_for_each_run_in_compiled_code_as_in_the_oracle_u10`,
31 runs). Each of thirteen breaks of the elaboration fails one of these
tests: the test of a range by `=`, a range without its invariant or
starting one late, the entries without their invariant, skipping one or
with the key and the value exchanged, a walk by value ending on its first
alternative or taking a borrowed vector, positions naming the element
first, literals of a range typed `u64`, ends of two types, a map walked
with one name, and the formatter losing the end of a range.

### 16.63 Mutable views, lent exclusively, 10 December 2026

The first part of the iterator trait that the author chose on 10 December
2026 (plan, phase 5): its `next` takes the iterator by exclusive borrow and
advances it, so a view is mutable as far as an index in it. A name or a
loop parameter of view type may be bound `~` ([W8]), and its fields that
hold no borrow and no view are assigned where it is a mutable place; a view
is lent exclusively as `&~V`, the type of a parameter of a control or of a
control type and of nothing else, and never shared ([W6]). `resolve.rs`
reads `&~V` (`Globals::lends_a_view`, `view_named`), refuses it in any
other place (`refuse_lent_view`: binds, loop parameters, payload and view
fields and the parameters of functions, through `resolve_parameters`, while
`resolve_lending_parameters` takes the parameters of a control), and
refuses `~` only on a borrow. The assignments refused as before need no
change: a whole view and a field that holds a borrow or a view are refused
by [W8], a field behind a shared borrow by [C1].

The oracle, the erased semantics and compiled code needed no change: a
view lent exclusively is a borrow of a place like any other, and compiled
code passes the address of the view. The checker needed one ([L5], found by
a run that was stuck): lending a view uses it, as passing it does, so the
borrow reads what is behind each shared field and writes what is behind
each exclusive one, and holds the loans of the view
(`BodyChecker::lends_a_view` and the arm of `Expr::Borrow` in
`eval_loan_expr`). This section said at first that no access check behind
the fields of a lent view was needed, since a loan that one would meet was
refused where it was made, and the code left them out; that overlooked a
borrow made through the view itself, which goes through it and is refused
nowhere, and the checks are back since section 16.64 (review RC47). Without it the checker accepted `Δ two(~c, ~v)`, which
lends a cursor over `v` and `v` itself exclusively, and the run was stuck
reading through the cursor.

`v2/tests/iterators/mutable_views.rails` (7 runs, 92 certificates,
accepted whole) has a cursor advanced through `&~`, passed on and kept in
a mutable local and a mutable loop parameter, a copy that keeps its own
index, and a view holding an exclusive borrow written through two borrows.
`v2/tests/iterators/stuck/mutable_views.rails` (10 runs) is refused by the
checker exactly where a run is stuck, in the control or in the control
that lent the view to the one where it is stuck: a read through a cursor
out of range ([P5]), a push to the vector a cursor lends, a read of the
vector a view lends exclusively, and a call that lends a view and its
vector in either order ([L3]), and a view that moved ([O2]).
`each_misuse_of_a_mutable_view_is_refused_w6_w8_c1` refuses thirteen
programs, and every run of both files that ends runs in compiled code as in
the oracle, at both widths, unoptimized and optimized (11 runs); example
8.6 of the reference model, a cursor that advances, runs and checks as the
document has it. Each of seven breaks of the first form fails one of these
tests: views never mutable, a view lent shared, an exclusive borrow of a
view in any parameter list, as a written local or as a loop parameter, and
lending a view that holds none of its loans, with the access checks or
without them.

### 16.64 Items that outlive the call that gave them, 10 December 2026

The second part of the iterator trait that the author chose on 10 December
2026 (plan, phase 5): a payload field may write `∈ it.*`, the shared
borrows of the view behind a parameter `it : &~V`, and not the view, so
that an item of the iterator outlives the call of `next` that gave it while
the iterator is lent again ([T4], [L1], [L4]). Both readers take the origin
(`text.rs` and `surface.rs`, `origin_name`), and a syntax origin stays a
string, `"it.*"`; `typed::Parameter` has `held` beside `origins`, the
parameters named with `.*`, which `resolve.rs` fills where the parameter
lends a view exclusively and the field holds no exclusive borrow ([T4]).
[U25] compares the origins of an implementation by position, `.*`
included.

The checker gives each parameter `y : &~V` a second loan that is live
throughout, `LoanRoot::ParamHeld(y)`, shared and held by `y`: the loans of
the borrows of the view, which the caller made before the call. Behind
such a parameter each borrow field of the view is a place of its own, as in
a view a name owns (`lent_view` in `place_to_loan_place` and
`decompose_place_expr`), so `it.values[i]` is a place behind `it.values`
and `it.at` one behind `it`, and the two do not overlap; a use of the
parameter uses each borrow of the view in its own mode ([L5]). A borrow
made through a shared borrow field of the view holds, of the loans of
`it`, only `ParamHeld(it)` (`inherited_behind`), and [L4] lets a field
`∈ it.*` hold that loan and loans behind the shared fields of the view.
At a call, a payload `∈ y.*` holds the loans of the operand for `y` but
those on the view itself (`held_through`, `operand_root`, `on_the_view`),
in the loan pass and in the pass that carries loans round loops; the fact
pass records the roots as for `∈ y`. At this checkpoint the loans of every
borrow of the view were given to the payload. This could keep a separate
exclusive field lent too long. Section 16.69 records the correction. The pass that carries loans round loops also gave the
borrow of an owned view `&~c` none of the loans of `c`, as the loan pass
had not before 16.63; it gives them now. And lending a view, owned or
behind an `&~V`, makes an access behind each of its borrows in that
borrow's mode again (RC47): `a := &t.values[0]` and then `zero(~t)` was
accepted and stuck.

The oracle and the erased semantics needed one change, for hosts: a place
that a host names through a borrow that the view behind an argument
`&~V` holds is reached through that borrow, with a tag under its tag and
in the lesser of the two modes (`oracle::through_stored_borrows`, used by
`Machine::lend` and `erased::lend`); before, the oracle looked for the
place within the view itself and found a borrow where it wanted a value.
[E-Host] takes as sources of `∈ y` the borrows of the view behind `y` as
well as `y`, and of `∈ y.*` its shared borrows only. The seeded host names
places behind the shared borrows of the view for `∈ y.*` (`Wanted::held`)
and no exclusive place through a shared borrow. A borrow made in a
defined control through a borrow field of the view already took that
field's tag ([B3]), so an item survives the caller lending the cursor
again. Compiled code needed no change: a payload borrow is an address, and
the native stub of a host already went through a borrow it met on the way.

`v2/tests/iterators/items.rails` (24 runs, 108 certificates, accepted
whole) keeps an item while the cursor is lent again, carries the largest
round a loop that lends the cursor each round, gives an item on through a
control that lends the cursor on twice, and has hosts that give an item
`∈ it.*`, a place within the view or through its borrows `∈ it`, and an
exclusive borrow through the exclusive borrow of a view, with four answers
that are host violations: a place in the view under `∈ it.*`, a value where
a borrow belongs, an exclusive borrow through a shared one, and an item of
a view that holds no shared borrow. `v2/tests/iterators/stuck/items.rails`
(7 runs) is refused exactly where a run is stuck or in the control whose
payload broke the caller's run: a push to the vector while an item is used,
in a statement, round a loop and carried to the next round, and a view,
owned or behind an `&~V`, lent while a borrow made through its exclusive
borrow is used ([L3], [L5], RC47), an index of the cursor given as an item
and an item through an exclusive borrow of a view, which a later call
writes ([L4]). With `∈ it` the second call of `next` while the first item
is used is refused by [L3]; five misuses of `.*` are refused by [T4];
every run that ends runs in compiled code as in the oracle, at both widths,
unoptimized and optimized (20 runs), from the core text that writes
`∈ it.*`; example 8.7 of the reference model runs and checks as the
document has it; the seeded host gives items `∈ it.*` over 40 seeds and
no exclusive place through a shared borrow, as the erased semantics runs
them. Each of 22 breaks fails one of these tests but one: [L4]'s condition
that a loan behind the view lies behind a shared borrow of it, for `.*`, is
equivalent, since a loan behind anything else in the view comes with the
origin of `it`, which [L4] refuses for `.*`; the condition stays, as the
rule says it. A use of the parameter itself is reached only from the core
text, which can pass `zero(it)` where Rails reborrows, and the test runs
that form too.

### 16.65 The trait of the prelude, `iterator`, 10 December 2026

The third part of the iterator trait that the author chose on 10 December
2026 (plan, phase 5): the prelude declares one trait,

```text
trait iterator
│ type item
│ control next(it: &~self) ■ found {value: &item ∈ it.*} │ finished
╵
```

which only view structs implement, so that a type parameter it bounds is an
abstract view of the kind `drop` (surface [U24], [U25]). The text is
`surface::ITERATOR_TRAIT`, and `prelude.txt` of the corpus lists it as it is
written there (`the_prelude_lists_the_trait_that_the_crate_declares_u25`);
`generics::Instances::add_prelude` reads it with the Rails reader and takes
it before the traits of the program. Nothing changed in the core, the
oracle, the erased semantics, the checker or the backend: an implementation
is a control `iterator⟨V⟩.next` as any other, and the instances of generic
code are closed as before.

The elaborator refuses a file that declares a trait named `iterator`
(`modules.rs`, where the written name is known) and an implementation of it
for a type that is not a view struct or an instance of a generic one
(`add_implementation`, given the views of the program). An implementation
belongs to the file of its type, since the trait belongs to no file, which
the rule of [U25] for files already gave.

The abstract instance of a generic declaration had each type parameter as a
host resource of the kind `must` ([U24]); a resource cannot be lent as
`&~p`, which [W6] keeps for views, nor dropped, which the author allowed.
For a parameter `p` of `f` bound by `iterator`, `abstract_instances` now
declares a view struct `‹f.p›` instead, after the resource `‹f.p.item›`,
with two fields that no program can name: `‹shared› : &‹f.p.item›` and
`‹exclusive› : &~‹f.p.item›`. The exclusive borrow makes it of the kind
`drop`, so generic code may drop it and may not copy it; lending it reads
behind the shared borrow and writes behind the exclusive one ([L5]), as an
implementation may; an item `∈ it.*` holds the loans of its borrows, as of
any view. Generic code may move such a value, lend it from a name bound `~`
or a parameter `&~p`, and name it as the origin of an item; it may not copy,
clone or lend it shared, put it in a vector, name a field of it, or lend it
from a name that is not mutable (`ABSTRACT_VIEWS` in `tests/iterators.rs`).

The method form lends its receiver as the control declares ([U12]), and a
control of a trait now does too: `trait_call` lends the receiver
exclusively where the receiver of the control is `&~self`. Before, it
passed the receiver as written, and the elaborator refused it by [U11]
(review RS22).

RC48, found while probing the abstract view, is closed with it: the typer
applied [W6] to written types only, so `a := [c]` and `a := box(c)` for a
view `c` were accepted, and a run that grew the vector the view borrows
while `a` was used was stuck (`X4 B1`; checked with a build of `4e1fc7d`).
`Typer::holds_no_borrow` refuses a vector literal and `box(…)` whose element
type holds a borrow or a view.

Tests (`v2/tests/iterators.rs`, seven new):
`v2/tests/iterators/trait.rails` (13 runs, all compared with the erased
semantics; 142 certificates for the program and 169 for the program of the
abstract instances) has three views implementing `iterator`, one of the
kind `drop` (`marked`, which writes each item down through an exclusive
borrow), and generic code that walks a view by value, keeps an item across
a call behind `&~p`, gives one through the origin of the view, and drops
one; the test asks that each bound parameter be a view of the kind `drop`
in the abstract instance. `stuck/trait.rails` (4 runs) is refused exactly
where a run is stuck: generic code that uses a view after moving it is
refused by [O2] in its abstract instance and in its instance at `marked`
(stuck `X2 E-Var`), and accepted in its instance at a view of the kind
`copy`, which runs; a caller that grows the vector while an item of an
instance is used is refused by [L3] (stuck `X4 B1`). Eight misuses of the
trait are refused by [U25], eight cases of generic code are accepted or
refused as [U24] says, the RC48 programs are refused by [W6], and every
run of both files that ends runs natively as in the oracle at both widths.
Of eleven breaks of the change, ten fail a test. The eleventh makes both
fields of the abstract view exclusive and fails none, and cannot: generic
code names neither field, so no borrow is made behind the shared one, and
the checker at this checkpoint gave an item `∈ it.*` the loans of every
borrow of the view (sections 16.64 and 16.69). The shared field states what an item derives from, as
[T4] has it.

### 16.66 `∀` over an implementation of `iterator`, 10 December 2026

The fourth part of the iterator trait that the author chose on 10 December
2026 (plan, phase 5): `∀ x ∈ e`, where the type `V` of `e` implements
`iterator`, copies or moves `e` into a hidden mutable name and lends that to
`next` each round (surface [U10]). The elaborator gives

```text
⊤ ▷ ~h := e
ℓ : ↻ ℓ()
      ⊤          ▷ d : Δ iterator⟨V⟩.next(&~h) ▸ found {x} │ finished
      d.finished ▷ □ done {}
                   B
      ⊤          ▷ ↑ ℓ()
    ▸ done {}
```

with `h`, `ℓ`, `d` and `done` hidden. `walk_of` takes the form where the
contract of `iterator⟨V⟩.next` is known (`Elaborator::iterator_next`, which
gives the control and the type of the item from the payload of `found`): a
view of the program, the instance of a generic view, a view of an imported
file, and in generic code a type parameter that `iterator` bounds, whose
control is the witness of the abstract instance and the implementation's in
each instance ([U24]). A loop of the core may have no parameter, so the
walk carries nothing round; nothing changed in the core, the oracle, the
erased semantics, the checker or the backend. The checker sees an owned
view lent exclusively in a loop, as section 16.64 has it: each item holds
the loans of what the view lends and none on `h`, so it outlives the round
and may leave the loop in a payload, and what `h` lends exclusively is free
after the loop, where `h` is used no more.

A walk of a borrow of an iterator is refused, though lending the borrow to
`next` in place of `h` would work: the author's choice says that `e` is
copied or moved, and a loop that decides on `next` walks a borrow. So is a
mark `▾` on an iterator, which is always walked by value, and a second name.

Tests (`v2/tests/iterators.rs`, four new): `v2/tests/iterators/walks.rails`
(22 runs, all compared with the erased semantics; 289 certificates for the
program and 314 for the program of the abstract instances) walks a view of
the kind `copy` twice and within its own walk, a method called on an item, one of the kind `drop`
whose exclusive borrow is read after the walk, an item that leaves the walk
through the origin of the view, a body that exits, and generic code that
walks a bound parameter at three views; the test asks that each of the 14
loops of the closed program have no parameter and that each lend a hidden
name to the `next` of its view. `stuck/walks.rails` (7 runs) is refused
exactly where a run is stuck: a view of the kind `drop` walked again after
a walk moved it ([O2], stuck `X2 E-Var`), the vector that a walk lends
grown in its body and the vector that it lends exclusively read there
([L3]; the runs are stuck `X4 B1` in the `next` that the walk calls next,
which keeps its contract), and an item read after its vector grew ([L3],
stuck `X4 B1`). Six misuses are refused by [U10], and every run of both
files that ends runs natively as in the oracle at both widths. Each of
eleven breaks of the change fails a test; the last, an item given the type
of the view in the elaborator's scope, failed none until the method call on
an item was added to `walks.rails`, since only an expression that the
elaborator types reads it.


The full regression at `48438e9` compared twenty release campaigns with
`bf76ee5`. Eighteen reports were byte-identical. Two programs previously
over the ten-second limit finished within it. In slice 1, seed 326 brought
the total to 10,000 accepted in 400,492 runs. In slice 5, seed 1031
brought it to 9,998 accepted in 1,601,463 runs. The other two programs
still reached [J6] at the same places (RC46). The 40-seed slice 5 mutant
campaign still timed out on the `ShiftLiteral` mutant of seed 4, expression
118. All three remaining findings had the same core text as at `bf76ee5`.
The two changed campaigns can be repeated from `v2/` with a release
`vn2 fuzz --slice S --seed 1 --count 10000 --seconds 10`, for `S` equal
to 1 and 5. For the mutant campaign use
`vn2 fuzz --slice 5 --seed 1 --count 40 --mutants --seconds 10`.

### 16.67 Names exported from iterator walks, 11 December 2026

A walk may leave with the name it bound in its body, just as a loop may
([U9], [U10]). The elaborator renames the inner binding wherever it occurs
in the loop body, parameters and invariant. The exported name keeps its
source spelling. A constructor in a braced walk header is evaluated as
in Rails. See review RS23 for the two refusals at `48438e9`.

`v2/tests/iterators/walk_expressions.rails` returns the first item from a
freshly constructed cursor and the position and item from a vector. It
also runs both absent outcomes. Each of the four runs agrees with the
erased semantics and with native evaluation for 32- and 64-bit `usize`.
The braced program in `walks_bind_their_named_outputs_and_read_constructed_iterators_u9_u10`
walks a constructor and a named cursor on nonempty and empty input. Its
two additional runs agree with the erased semantics. The test retains the
[W4] refusal of a genuine shadowing declaration and the [C1] refusal of a
conditional that would return a view. The complete Rust suite ran 606 tests.
The certificate text for the surface programs revalidated all 3,279 proofs.

### 16.68 Generated slices and reversed bounds, 11 December 2026

`vn2 fuzz --slice 5` can now draw a slice from a vector place that is
available to lend on the selected histories. It chooses two ordered bounds
within the known minimum length, including empty ranges. The bound name
carries the loan on the elements and the loans inherited through a borrow
of the source. The generator records the exact length for subsequent
statements. Its separate random stream changed 53 of the first 900
slice 5 programs, which contain 65 slice bindings. The first 600 draws
of each of slices 1–4 compared byte-for-byte with `48438e9` using
`vn2 fuzz --slice S --seed 1 --count 600 --show`.

With `vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10`, all 900
programs checked, the two interpreters agreed on 143,178 runs, and every
tracked construct was reached. With `--count 300 --native`, 93,876
compiled runs agreed with the oracle on 46,938 runs at the two widths.
This shorter campaign did not reach `spawn-lends-in-loop`.

`SwapSliceBounds` reverses two differently written bounds. The first 40
programs contain only empty slices, so the 40-seed mutant campaign did
not exercise it. With `--seed 563 --count 1 --mutants --seconds 10`,
both reversed ranges were reached, both stuck at `X7 E-Slice`, and the
checker rejected both under [P5]. Of 651 mutants at that seed, resolution
refused 106, the checker refused 127 (98 with a stuck run), and 418 were
accepted with no stuck run. The standing `--seed 1 --count 40 --mutants
--seconds 10` run produced 17,769 mutants. Resolution refused 2,554,
the checker rejected 2,778 (1,897 with a stuck run), and accepted 12,436
with no stuck run. Its one timeout was the same seed 4 `ShiftLiteral`
program as in section 16.66. With 90 seconds to diagnose it, the checker
reached the two-million-step [J6] limit at `g1:43`.

The ten ranges of a three-element vector are compared with Rust subslices
in `drawing_a_slice_reborrows_the_source_and_keeps_its_values`. Tests in
`v2/tests/harness.rs` require [E-Slice] in the generated executions and
check each of the two actual seed 563 mutants separately. The audit under
`v2/tests/audit/slice5.txt` explains the 100 current accepted mutants.

### 16.69 An item from a view with shared and exclusive fields, 11 December 2026

At a view constructor the loan checker records which fields carry each
loan on each history. For a payload with origin `∈ it.*`, it omits a loan
known to be held solely by an exclusive field. A shared field retains
every ancestor of its reborrow, even when that ancestor was lent
exclusively. A nested view retains the classification of its own fields.
An ordinary origin can be repackaged into new fields by the callee. Where
the resulting field is unknown its loans remain possible shared sources.
The loop pass likewise retains loans whose field is unknown.

`v2/tests/iterators/mixed_origins.rails` keeps a scalar borrowed from one
field across a write to the other, keeps a vector element across a push
to the other vector, uses a shared reborrow of an exclusive ancestor
inside a nested view, and repackages an exclusive field into a shared
one by an ordinary return. `v2/tests/mixed_origins.rs` checks the four
originals and revalidates their certificates. Redirecting each write to
the borrowed source produces `X4 B1` in the oracle and [L3] in precisely
the affected controls (review RC49).

### 16.70 Expressions inside iterator constructors, 11 December 2026

A constructor field may contain a scalar conditional or a slice. Both had
tokens that the reader also recognizes in a decision. A brace now looks
only at its own nesting level for arm separators. A conditional at that
level owns its own arrow and bar (review RS24).

`offset` and `prefix` in `v2/tests/iterators/walk_expressions.rails`
contribute five oracle/erased runs. They cover both initial offsets, an
empty slice, a nonempty prefix and a rejected length handled by the
program. The braced comparison runs conditional expressions inside the
two arms of a real decision. Removing the bracket-depth correction while
keeping the conditional fix still refuses the prefix constructor. The
unchecked version in `stuck/walks.rails` finishes on an in-bounds input
and ends at `X7 E-Slice` otherwise; the checker refuses that control at
[P5]. The validated certificate text for the combined short gate contains
3,383 certificates.

### 16.71 Generated views of live places, 11 December 2026

The slice 5 generator draws a view with one exclusive field or one to three
shared fields of the same integer type. At a selected statement it chooses
places of that type which the active histories permit it to lend, builds
the view, and reads one of its fields into an ordinary integer name. The
view's last use is the projection. On the first 900 seeds, 64 programs
differed from the slice generator of section 16.68. They constructed 88
views, of which 15 were exclusive and 73 shared. Eight projections used a
later field with a different source from the first. In seed 17, changing
`window8.source1` to `source0` changed the result of `g1(50)` from
`ok {true, 3}` to `ok {false, 3}`. In seed 111, writing `v3[0]` before
the field was read gave `X4 B1` and [L3]. Writing it after that read
finished normally. The unit test `generated_view_reads_the_selected_source_and_holds_it_until_that_read`
exercises both orders and checks the value read and the value subsequently
written to the source.

With `vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10`, all 900
programs checked and the interpreters agreed on 143,514 runs. Every
tracked construct was reached. At `--count 300 --native`, 93,864 compiled
runs agreed with 46,932 oracle runs at the two widths. The first 40 seeds
with `--mutants --seconds 10` produced 17,175 mutants. Resolution refused
2,473, the checker rejected 2,688 (1,841 with a stuck run), and 12,013
were accepted with no stuck run. The one timeout was the same seed 4
mutant as in section 16.68. In the 100-mutant audit, 92 original–mutant
pairs were byte-identical to their previous draws. Eight new explanations
cover one changed and seven unchanged programs. The draw made 173,216
paired comparisons with 1,611 differing observations and no stuck run.

### 16.72 Generated Rails vector walks, 11 December 2026

A slice 5 campaign now also generates Rails programs that walk elements
or positions of a borrowed or owned vector, sometimes through a borrowed
tail slice. The draw varies the integer type, early exit, inferred or
written contract, and the number and order of output operations. The
lowered program and an explicit core loop are each checked against the
ordered values calculated directly from the input. The reference loop
indexes the original vector even when the Rails walk takes a tail slice.
Empty, singleton and longer inputs run on both widths. The draw uses its
own seed stream. `--show` still gives the core program;
`vn2 fuzz --slice 5 --seed 47 --count 1 --show-rails` gives the Rails
source and its expectations. A finding under `--out` retains both
sources for replay.

`vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10` drew 57 source
programs alongside the 900 core programs. Both versions of every walk
checked. The 342 input/width pairs agreed with the independent result.
The 143,514 ordinary core runs also agreed. With `--count 300 --native`,
14 Rails programs gave 84 pairs and 168 compiled executions at the two
widths and optimization levels. The ordinary core programs in that run
gave 93,864 compiled observations. Neither campaign found a discrepancy.
The source tests include a walk with an incorrect position and an
independently altered reference loop. Each is caught while still well typed.

### 16.73 Mutating a loan held in a generated view, 11 December 2026

The slice 5 mutator now visits the distinct places explicitly borrowed
by a view constructor. It can borrow a place exclusively or access a
place already lent exclusively before the program reads the field. Repeated
shared fields over the same place give one target. Seed 111 holds a loan
of `v3[0]` in the second field of `window4`. Its original finishes.
Inserting `&~v3[0]` before the field read makes the oracle stop at [X4]
and the checker refuse [L3]. Removing the field traversal loses that mutant.

`vn2 fuzz --slice 5 --seed 1 --count 40 --mutants --seconds 10`
produced 17,187 mutants. Of these, 2,478 failed resolution, 2,689 were
rejected by the checker (1,842 observed stuck) and 12,019 checked.
The remaining input was the same unanswered seed 4 mutant as in section
16.68. Twelve mutants were added, including one newly observed stuck.
The accepted-mutant audit compared 173,216 runs and observed 1,611
differences. Its 100 labels stayed the same. Ninety-nine selected source
pairs were byte-identical. Seed 17 mutant 143 now removes the unused
struct `v10`. The revised audit entry identifies the allocation that
can be refused and the next statement that would otherwise run.

### 16.74 Walking generated iterator implementations, 11 December 2026

A second draw on seeds without a vector walk declares a view and
implements the prelude iterator for it. It walks forward or backward,
skipping zero to three items. A shared cursor can be copied and walked
twice. A cursor that borrows a log exclusively moves into the walk. Its
`next` logs each returned item, including one that makes the loop body
exit early. An explicit core loop and a separate calculation on the
input vector check the output and the log. Tests change the traversal
direction or the value written to the log. Both programs still check and
produce different observations. Walking the moved cursor twice is
refused at [O2] and stuck at [X2] on the second walk.

`vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10` drew 50 declared
iterators alongside the 57 vector walks of section 16.72. All 107 source
pairs checked. On 642 input/width pairs both programs agreed with the
calculated observations. The 900 ordinary core programs gave 143,514
runs. With `--count 300 --native`, 13 iterators and 14 vector walks gave
162 input/width pairs and 324 compiled executions of the lowered Rails
at two optimization levels. The 93,864 compiled observations of the
ordinary programs still agreed with the oracle. Both campaigns had zero
findings.

### 16.75 Half-open integer ranges in the source generator, 11 December 2026

A slice 5 seed without a vector or declared iterator walk can now walk
a half-open integer range. The draw varies signed and unsigned 8- and
64-bit endpoints, inferred and written results, early exit and an
additional emitted successor. Every draw runs equal bounds, reversed
bounds, a singleton and a longer range. Some bodies assign the original
upper-bound variable on every iteration. An explicit core loop keeps
the initial bound, and the expected output is calculated over a Rust
range with widened endpoints. Tests exercise both `i64.min` and
`u64.max`. Replacing the upper bound by the lower bound keeps
the mutant well typed but loses the singleton and longer outputs.

`vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10` drew 58 ranges
alongside the previous 107 source walks. The 165 source pairs checked
and agreed on 1,106 input/width pairs. All 143,514 ordinary core runs
agreed. With `--count 300 --native`, there were 21 ranges among 48
source walks. All 330 input/width pairs and 660 compiled walk executions
gave the expected results, alongside 93,864 matching compiled core
observations. Both campaigns had zero findings.

### 16.76 Ordered map walks in the source generator, 11 December 2026

A slice 5 seed can now walk the entries of an owned or borrowed map in
Rails. It receives its keys out of order. An explicit core loop tries
each possible `u8` key with `get`, and the third comparison computes the
expected sequence using a Rust `BTreeMap`. The draw varies the emitted
keys, values and positions, the declared result, and early exit. Seed
12 stops during a 72-key owned map. Seed 116 traverses a borrowed map
of 67 keys. Empty inputs and a singleton with key 255 are exercised in
both. Stopping the reference search before 255 loses this singleton.
Emitting the value in place of its key keeps a well-typed Rails walk but
changes the observations.

`vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10` drew 50 map
walks and retained all 165 preceding source draws. All 215 source pairs
and 1,406 input/width comparisons agreed, alongside 143,514 ordinary
core runs. With `--count 300 --native`, 17 of the 65 walks traversed
maps. Both optimization levels and widths yielded 864 compiled
executions of the source programs, alongside the 93,864 compiled
observations of the ordinary programs. Both campaigns had zero findings.

The full regression comparison at the tenth checkpoint used the same
twenty campaigns as at `48438e9` (section 16.66). Eighteen reports
were byte-identical. All twenty exit statuses and all three previous
finding files matched. The changed slice 5 draw gave 1,600,245 ordinary
runs at 10,000 seeds, compared with 1,601,463 at the preceding gate.
It added 2,278 Rails pairs, all checked, and 14,756 input/width
comparisons. The two existing [J6] refusals at seeds 3338 and 4762
remain. The 40-seed mutant campaign gave 17,187 mutants and retained
the identical unanswered seed 4 input (section 16.73). Those two
campaigns returned status 1. No new finding was observed. The complete
reports and witness files are in [the campaign run](https://github.com/apology-is-policy/villanelle/actions/runs/48743608696).

### 16.77 Consuming a generated vector of owned elements, 11 December 2026

A by-value walk moves each inner vector into an output, sometimes after
appending a marker to that element. An early exit on an inner length
can leave a suffix unvisited. The empty outer vector and an empty inner
vector are distinct inputs. The explicit core loop first pops the input
onto a stack and then pops that stack in the original order. A third
calculation takes the corresponding input prefix. Seed 39 preserves all
its rows. Seed 87 changes each emitted row and exits before a singleton.
Reusing the original outer vector or moving a yielded row twice is
refused at [O2] and stuck at [X2].

`vn2 fuzz --slice 5 --seed 1 --count 900 --seconds 10` drew 47
by-value walks and retained the 215 source walks of section 16.76.
All 262 pairs checked. Both versions agreed with the separately
calculated output on 1,688 input/width pairs. With
`--count 300 --native`, 19 of 84 source pairs were by-value walks;
546 input/width pairs and 1,092 compiled source runs agreed. The
ordinary core observations remained at 143,514 for 900 seeds and
93,864 compiled for the 300-seed sample. Both campaigns had zero findings.

### 16.78 Ownership mutations in generated Rails, 11 December 2026

With `--mutants`, an accepted by-value walk is also exercised after
two changes to its original Rails. One reads the outer vector after
the walk has moved it. The other pushes an already moved row anew.
The campaign requires [O2] on each and [X2] at `E-Var` in the walk
on both widths. An unexpected result saves the Rails with both
runnable witness directives. The suite also feeds the classifier the
original accepting source and verifies that it reports the discrepancy.

`vn2 fuzz --slice 5 --seed 1 --count 40 --mutants --seconds 10`
tried four such source mutations. All four were rejected and all eight
witness executions were stuck at the expected clause. The separate
core classifications remained at 17,187 mutants and the identical
unanswered seed 4 input (section 16.73). Repeating the command with
one seed at 39 and 87 gave two rejected source mutations and four
stuck executions each, with zero findings on either seed.

### 16.79 Natural runs in the stable ordering library, 11 December 2026

The phase 5 ordering module in `v2/library/ordering.rails` finds the
longest monotone run starting at the given element. It calls the
supplied comparator on borrowed neighbors. Equal elements extend an
ascending run. A descending run ends at the first tie, so reversing it
cannot reverse the order of equals. A singleton is ascending.

`cargo test --test library_ordering` checks all 81 four-element
sequences over three ranks at all five start positions, plus an empty
vector. The 406 oracle and erased runs agree with the longest qualifying
prefix calculated independently. The unguarded entry is rejected at
[P3] and stuck at [X7] on empty input. Five selected runs also compare
the exact boundary and direction in native code at both widths and
optimization levels. These checks cover run detection. The complete sort
and its workload timings are still owed.

### 16.80 Powersort boundary depth at full width, 11 December 2026

For two adjacent nonempty runs inside the source, `boundary_power`
returns the first binary digit at which their normalized midpoints
differ. The control represents a doubled midpoint by its relation to
the total length and a remainder. Comparing a remainder to its
complement allows doubling it without overflowing a `usize`. In the
loop, the separation of the two remainders bounds the next level. All
arithmetic is checked, including the depth increment.

The independent test uses widened fixed-point midpoint prefixes. There
are 275 cases at 32 bits and 339 at 64 bits, including the largest
representable total and depths of 32 and 64 respectively. All 614
oracle/erased runs and 1,228 compiled runs at `-O0` and `-O2` gave the
expected depth. Three callers with invalid boundaries are refused at
[P3] and stuck at [X7]. A mutant that fails to count the next level
gives 1 where two unit runs at the start of a four-element vector
require 2. Run `cargo test --test library_ordering` from the v2 crate.

### 16.81 Ordered search on borrowed rows, 11 December 2026

The collection library supplies `lower_bound`, `upper_bound` and
`first_equal` for slices sorted under the caller's comparator.
`first_equal` returns the first matching source row by shared loan,
or the index at which the needle would be inserted. Its returned loan
has the source as its sole origin.

Run `cargo test --test library_ordered_search` in the v2 crate. The
490 oracle/erased runs count the ranks independently in both comparator
directions, with distinct owned identities for ties. A caller may
change the needle after a hit. Changing the source and reading the old
loan is rejected at [L3] and stuck at [X4]. At both target widths and
both optimization levels, 96 native runs returned the expected index
and first identity. A mutant that stops advancing on equality in the
upper-bound search returned 0 for two matching rows where the expected
upper bound was 2. Checking the module
with `vn2 check v2/library/ordered_search.rails` validates 446 certificates.

On a borrowed slice of 4,096 owning rows with randomized needles, the
median times per lookup in ns were:

| Query | Villanelle | Equivalent Rust loop | Rust standard library |
| --- | ---: | ---: | ---: |
| Lower bound | 64.567 | 69.892 | 17.140 |
| Upper bound | 67.264 | 66.460 | 20.310 |
| First equal | 69.540 | 70.893 | 31.374 |

The eight benchmark variants allocated zero bytes in all 144 instrumented
batches. The emitted rank comparison branched to choose the next base.
A diagnostic build that selected the base with a conditional move took
0.956–1.036 times the standard library across 18 workloads. Production
code still owes that improvement on random queries. It has it since 13
December 2026: the library chooses its base by a select (section 16.202),
and compiled code keeps the select's mark through LLVM (section 16.207);
on a hosted runner the same probe takes 0.974 to 1.032 times the standard
library in all 18 cases. The selected source
also took 9.957 ns on the repeated middle upper-bound query at 4,096
rows, against 8.123 ns for the earlier source. Run `bash compare.sh
/path/to/vn2` in the [benchmark snapshot](https://github.com/apology-is-policy/villanelle/tree/e574f7ba70c2cc207be387ae314ff6e887d7c331/experiments/ordered_bounds/owned_probe)
for the raw timings, toolchain, assembly and allocation counts.

### 16.82 Public checked indexed exchange, 11 December 2026

`v.swap(i, j)` exchanges two owners through an exclusive borrow.
`swapped` proves that both indices are below the length and includes
equal valid indices. An invalid index takes `out_of_bounds` before any
write. Both outcomes preserve length. On a miss or a self exchange the
checker retains facts about the prior contents. On a distinct successful
exchange it must forget those facts. The old-element assertion in
`collection_swap` is refused at [P1] and stuck at [X7]. Keeping an
element loan live across the exclusive exchange is refused at [L3]
and stuck at [X4].

Eleven Rails executions exercise the two outcomes, including equal
invalid indices, on owned strings and byte vectors. The twelfth slice-2
surface file adds 56 certificates to the standing text. The prelude
contract is checked by forwarding it and executing four cases. The
existing closed names of a generic user control called `swap` are
preserved. Tests exercise bare calls to that control and built-in method
calls in the same source.

At both widths and both optimization levels, 64 C-ABI calls checked
the original allocation address of each field, the vector descriptor
and the invisible prefix of an offset tail. The host aborts on any
allocation or free by the exchange. Twelve native fault cases released
each identity once in its resulting position. Loading the second
element after overwriting it duplicates a resource and changes the
release trace. Checking the wrong boundary or indexing a tail from the
allocation base changes the returned outcome or a tracked owner.

Run `cargo test --test collection_swap --test collection_swap_native`
in the v2 crate. This exchange is the public movement operation. The
ordering library's private merge and the complete sort have separate exits.

### 16.83 Splitting and joining owning sequences, 11 December 2026

The generic library controls in `v2/library/sequence_batches.rails`
implement the paper corpus contracts. On a valid cut, `split_at` moves
the prefix and suffix to separate owners. An index above the length
returns the original vector. `join` consumes both inputs and appends
the right sequence to the left. The two abstract bodies yield 24
certificates which the test reads from their serialized text.

`cargo test --test library_sequence_batches` in the v2 crate exercises
every cut from zero to one past the end at lengths zero through four,
and four joins of differently shaped string vectors. Five further
oracle/erased runs split and rejoin three resource tickets in a new
order. Their close traces retain each original identity exactly once.
All 29 outputs and traces agreed in native code at 32 and 64 bits and
at `-O0` and `-O2`, for 116 compiled executions. A mutant passing the
same owned suffix to both arguments of `join` is refused at [O2] and
gets stuck at [X2] before the second transfer.

### 16.84 Mutating the original declared-iterator walk, 11 December 2026

The slice-5 mutant campaign now changes the Rails that constructs
and moves a cursor with an exclusive log. Reusing the moved cursor
in a second walk is refused by [O2] and stuck at [X2] in the outer
walk. Reading the exclusively lent log conflicts with the next pull:
the checker reports [L3] at the read and the oracle gets stuck at
[X4] when `next` writes to the log. On a last item with no subsequent
write, the same observation finishes and returns the recorded value.
The suite checks the named control and clause as well as the verdict.
A saved discrepancy carries the original Rails and both width-specific
witnesses.

Run `vn2 fuzz --slice 5 --seed N --count 1 --mutants --seconds 10`
with N equal to 28, 125, 253 and 718. The copied cursors at 28 and 253
were accepted and have neither of these mutations. Each of 125 and 718
drew one of each kind, refused both and observed both expected stuck
states at 32 and 64 bits. All four campaigns had zero findings. The
ordinary integration test uses 253 and 718, whose accompanying generated
core programs are smaller. The original seed 125 is also exercised by
the named-site and final-item tests. The standing first forty seeds drew
a copied cursor and no logged cursor. Their outstanding core mutant of
seed 4 is independent of these two source mutations.

### 16.85 Retrying a proof with fewer selected outcomes, 11 December 2026

Run `vn2 fuzz --slice 5 --seed 1 --count 10000 --seconds 10` to reproduce
the RC46 comparison. Seeds 3338 and 4762 exhausted two million steps per
question while building decision diagrams. No integer call spent 20,000
steps there. The retry now selects a path to true with the fewest selected
history outcomes and, among those paths, the fewest tested variables.
It keeps the existing premise order, proof rules and budget. On the two
original programs, `vn2 check --counts` validated 239 and 237 certificates.
Preferring failed axioms by rank also accepted both originals but still
exhausted the budget on the 38-line map reduction. The shortest-history
retry validated 85 certificates on that reduction.

The [three-compiler campaign](https://github.com/apology-is-policy/villanelle/actions/runs/48747366855)
compared 54,985 per-seed source digests across twenty commands. Slice 5 went
from 9,998 to 10,000 accepted across 1,600,245 runs. All other verdicts
were unchanged, including the separately timed literal mutation at seed 4.
The twenty-one archived kernels retained twenty acceptances and one [P1].
Separately reading the certificate text validated 6,215 certificates for
each compiler. In the 10,000-program slice-5 run, total diagram nodes fell
from 305,047,802 to 298,044,861. A single kernel can cost more. On RC42
seed 9760, nodes rose from 4,115,483 to 5,203,150 and peak resident memory
from 778,316 to 859,936 KiB, measured with
`/usr/bin/time -f 'elapsed=%e maxrss=%M' vn2 check --counts FILE`.

The regressions replay two map histories and a repeated conditional.
Making the escalation impossible gives [X6] in each map oracle run and
[P6] from the checker. Changing equality to disequality in the conditional
gives [X7] and [P1]. A BDD unit test distinguishes both path-ordering
criteria and the tie between equally short paths.

### 16.86 Checked swaps on owning rows and the second iterator gate, 11 December 2026

The [indexed swap experiment](../../experiments/collections_review/indexed_swap/README.md)
builds a checked public Rails caller and an optimized Rust caller with the
same C ABI. Each row owns a distinct heap string. A trial verifies all
returned outcomes, the complete permutation and every original owner.
Across 330 measured samples the two hot loops made zero allocations and
zero frees. At 4,096 rows random swaps took 2.076 ns in Villanelle and
1.703 ns in Rust. Adjacent swaps took 2.132 and 1.672 ns. Thirteen of the
fifteen size/workload medians fell within 1.2 times Rust. Each distinct
successful exchange read 64 bytes from the two rows and wrote 64 bytes.
The measured trials alternated which implementation ran first. With an
odd number of trials, one implementation has one additional first position.

The [twenty regression campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48753672390)
all exited zero. Eleven reports were byte-identical to the preceding gate
at `136e5d7`. All 10,000 valid slice-5 programs checked. Their 1,600,245
oracle runs reached every listed construct. The 2,768 generated Rails
pairs gave 17,696 matching comparisons across inputs and widths. The
forty-seed mutant campaign tried 17,187 core mutations: 2,478 refused
during resolution, 2,690 rejected by the checker, including all 1,843
with an observed stuck run, and 12,019 accepted without an observed
stuck run. All four source mutations of an owning walk were rejected,
with eight width-specific stuck runs. The seed-4 mutation finished
within ten seconds in this campaign. The earlier integrated campaign
timed out on it. Replaying the saved program separately still reached
the decision limit of [J6]; its arithmetic search remains open.

The short gate ran 649 Rust tests, 2,324 conformance runs over 368 files,
1,939 comparisons with erased semantics and 89 additional module and
generic runs. A separate reader validated all 3,439 written certificates.

### 16.87 Operand order when swapping inside a vector, 11 December 2026

The two non-lending indices of `swap` are evaluated before the expression
that lends the inner vector. A one-byte temporary forms the first index, a
two-byte temporary the second index, and a three-byte temporary locates the
receiver. The [native regression](https://github.com/apology-is-policy/villanelle/actions/runs/48756366312)
links a C allocator that requires the sequence 1, 2, 3 and three frees.
For the inner vector `[2,4,9]` the result is `[2,9,4]`. For `[2]` the
miss preserves `[2]`. The interpreter and erased semantics agree on these
two runs and the native test checks both widths at both optimization
levels. With the earlier emitter the first request was three bytes.

### 16.88 The state denoted by a captured swap miss, 11 December 2026

Capture `swap(&~v, i, j)` on `[4,9]`, then decide its outcome. On
`out_of_bounds` the original length and both elements are available to
the checker. The [comparison with the previous checker](https://github.com/apology-is-policy/villanelle/actions/runs/48756971724)
shows the former [P1] refusal with a model assigning length three to the
post-state of the two-element vector. The repaired test accepts a left
miss, a right miss and a success. If a distinct valid swap takes place
before the captured miss is decided, an assertion that the first element
is still four fails at [X7] in the oracle and is rejected at [P1].
Run `cargo test --test checker_slice2 a_captured_swap_miss` in `v2`.

### 16.89 An arithmetic answer for the shifted modulus, 11 December 2026

Run `vn2 check --counts v2/tests/kernels/seed4-integer-search.core`.
In the archived program the local uses a modulus of six. The mutation
changes it to seven inside the assertion. The oracle gets stuck at [X7]
on `g1(0,13)`. With the original modulus the assertion holds, the
entry returns `miss {-1,4.0}`, and all 78 certificates of the reduction
validate. The checker returns [P1] with an explicitly opaque arithmetic
model. Its `p1 = 2147483647` is a model of bounds on saturating
multiplication. The concrete oracle witness above is independent.

At the original [J6] allowance the full mutant fell from 694,923
tableau exchanges, 103,032,264 cell writes and 100,763 splits to 23,275
exchanges, 1,865,349 cell writes and 5,503 splits. Preliminary and final
Omega tests together tried 68 splinters, previously 3,026. On the same
host `/usr/bin/time -f 'elapsed=%e maxrss=%M' vn2 check --counts FILE`
measured 11.87 seconds and 53,336 KiB for the old [J6] and 0.31 seconds
and 18,316 KiB for [P1]. Two of 26 answers changed, the full and reduced
mutants. Both compilers independently read the other's certificates on all
accepted files. The [paired replay](https://github.com/apology-is-policy/villanelle/actions/runs/48756294439)
retains the times, counts and diagnostics of every input.

Across the [twenty regression campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48756141399)
all twenty exited zero. All output lines except the search counters were
identical to section 16.86. Six entire reports, counters included, were
byte-identical. The unchanged aggregate of checker refusals does not
distinguish [P1] from a fast [J6]; the separate paired replay does.

### 16.90 Distinguishing an undecided mutation from a semantic rejection, 11 December 2026

Run `vn2 fuzz --slice 5 --seed 4 --count 1 --mutants --seconds 60 --out RESULTS`.
The [old and new integer solvers](https://github.com/apology-is-policy/villanelle/actions/runs/48757670103)
tried 257 mutations each. Both had 31 resolution refusals and 154
survivors. The old solver had 71 semantic rejections, 64 with an observed
stuck run, and one counted limit. That command exited one and wrote the
failing source. The corrected solver had 72 semantic rejections, 65 with
a stuck run, and exited zero. The same limit used to increase the two
rejection totals on hosts where the proof budget expired before the clock.

A counted limit is a finding for a generated original or a mutant. Its
counter and the wall-clock timeout counter remain independent. A saved
mutant includes the operation, source, checker site and the oracle's first
observed stuck run. The unit test runs a real bounded arithmetic question
under two allowances. It checks the resulting findings and counts, then
replays the stuck input against the oracle.

In the [audit comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48759758831)
draw 1221 starts at seed 4, mutant 174. The previous solver exceeded the
usual ten-second audit deadline. With sixty seconds in the diagnostic build
the same audit command reported one counted [J6] at `g1:41`, zero semantic
rejections and zero timeouts. Its exit was one. Its saved source matched the
fuzz witness byte for byte. With the new solver the audit gave one semantic
rejection and returned zero. A separate 100,000-step probe also produced a
semantic rejection because the changed allowance selected a different
search path. The limit comparison keeps the two-million-step allowance.

### 16.91 Preparing an owning run for Powersort, 11 December 2026

The library keeps an ascending run intact and reverses only a strictly
descending run. If it contains fewer than 32 elements, stable insertion
extends it to 32 or the end of the vector. Insertion stops on equality. The
run can start anywhere in the vector. A start at its end returns `finished`
and a start beyond it violates the precondition.

Run `cargo test --test library_ordering_extend`. The [run preparation
checks](https://github.com/apology-is-policy/villanelle/actions/runs/48750911435)
compare 1,134 cases with independently sorted owner identities and unchanged
neighbors. There are 160 native comparisons and four native resource-release
checks across the two widths and optimization levels. An invalid starting
index is refused at [P3] and stuck at [X7]. Letting equal records pass each
other reverses the original owners b and c.

In the [matched preparation
benchmark](https://github.com/apology-is-policy/villanelle/actions/runs/48751188152),
32 of 36 size/workload medians fell within 1.2 times Rust. The 4,096-row
workload with nine-element descending runs made 4,086 comparisons and 2,043
swaps and wrote 130,752 row bytes. It took 6,333 ns in Villanelle and 7,229 ns
in Rust. These measurements cover preparation alone.

### 16.92 A streaming schedule for natural runs, 11 December 2026

The scheduler stores a starting position and boundary power for each pending
run. An incoming boundary collapses deeper boundaries before its own record is
pushed. A final request drains the stack. Each call returns at most one pair
of adjacent runs to merge, so the caller can perform that merge immediately.
The scheduler does not build a list of merge events in the sorting path.

The tests compare each emitted triple and the high-water mark with an
independent Cartesian-tree construction. They cover all 512 small compositions
at both widths and full-width inputs that attain stack depth 32 or 64.
Reversing only the incoming power comparison still gives a checked program but
changes its merge order. A caller that omits the nonempty-run precondition is
refused at [P3] and stuck at [X7]. Invalid pending records exercise the
ordinary `invalid` outcome. Run `cargo test --test powersort_schedule` in the
v2 crate.

### 16.93 The checked adjacent-merge reference, 11 December 2026

The private merge accepts adjacent sorted runs inside one owning vector and an
empty workspace. When the left run is shorter or equal it fills forwards,
taking the left owner on a tie. When the right run is shorter it fills
backwards, taking the right owner on a tie. The checked reference keeps every
owner in the vector and moves a selected owner by adjacent exchanges. Its
outcome preserves vector length and returns the workspace empty.

The [reference
comparisons](https://github.com/apology-is-policy/villanelle/actions/runs/48753641960)
replay 800 pairs of small sorted runs in both comparator directions. Distinct
original IDs and sentinels detect reordered ties and writes beyond the range.
Forty compiled runs returned the same IDs. A host separately observes both
original string owners passed to each comparison and their order. Four invalid
range/workspace calls are refused at [P3] and stuck at [X7]. Run `cargo test
--test library_ordering_merge` in the v2 crate.

### 16.94 The public stable sort and the schedule it executes, 11 December 2026

The public `ordering.sort` consumes the source vector and returns every
original owner in stable order. It prepares each run, computes the next
boundary power and executes each merge requested by the pending stack. One
workspace is reused across merges. An inconsistent private stack triggers
stable insertion over the current vector.

The normal suite imports the real module. It checks empty, singleton, equal,
decreasing, duplicate-heavy and six-run inputs under both comparator
directions, with a different token for every row. The twelve inputs return
their expected owners in the oracle, erased semantics and compiled reference
at both target widths and `-O0` and `-O2`. A separate observer sees the exact
five merge triples on the six-run input and two on the 81-row alternating
input. Forging a pending run with the same start as the active run exercises
the actual scheduler rejection and repair. It keeps stable ownership but
changes the observed calls. `vn2 check v2/library/ordering.rails` validates
1,330 certificates at this checkpoint. Run `cargo test --test
library_stable_sort`.

### 16.95 Recognizing the reviewed private merge, 11 December 2026

An exact copy of the complete reviewed standard ordering module can identify a
closed private merge and the comparator supplied for it. The reader checks the
full embedded source and its pinned revision. For each eligible instance the
typed program records the original merge, slide and comparator controls.
Before selecting the specialization it checks all three live controls against
those records. A user filename, a matching control name or a printed core
program cannot supply that provenance.

Run `cargo test --test guarded_merge_provenance`. The four tests distinguish
two concrete comparators on the same row type, a modified source under the
standard filename, copied source fragments, a printed core reload and edits to
the live controls. The edited reference executes its changed behavior through
the normal checked path. The [provenance
checks](https://github.com/apology-is-policy/villanelle/actions/runs/48754191451)
exercise this decision independently of the native movement optimization.

### 16.96 Guarded native movement and the public sort, 11 December 2026

The native backend copies the shorter adjacent run to the shared workspace.
The merge cursors track both unread runs and the gap in the output. If
comparison terminates the operation, the guard fills the gap with the
remaining owners before cleanup. The same workspace may enter empty, retain
capacity between merges or arrive with an existing vector front.

Run `cargo test --test guarded_merge_native --test library_stable_sort`. The
direct C host made 1,352 calls, including eight with nested vectors. It
injected 296 comparison failures and checked owner identities and order. The
public fault cases released all 280 original resources. The public import and
the reloaded ordinary core returned the same stable owner sequence on twelve
inputs across both target widths and optimization levels. The [stateful
comparator
study](https://github.com/apology-is-policy/villanelle/actions/runs/48757332628)
also compared entire call traces and owner permutations over 352 compiled
sorts.

The [adjacent merge
study](https://github.com/apology-is-policy/villanelle/tree/aa44b9b8832d028b64a60675112ce4b98e83ba77/experiments/collections_review/guarded_merge_probe)
measured all 128 configurations within 1.2× of the equivalent Rust merge. With
4,096 interleaved rows and retained scratch, native code took 18,239 ns and
Rust took 18,600 ns. Both made 4,095 comparisons and 6,144 row writes without
allocating. The [complete public
sort](https://github.com/apology-is-policy/villanelle/blob/1ff7b54083b1bf62abb2e52132dfee3a355ef5f9/experiments/collections_review/powersort_native/README.md)
met the time threshold on 53 of 108 workloads. All 132 counted cases agreed
with the same Rust algorithm on comparisons, writes, workspace and allocation
counters. Across the 108 timing cases the geometric mean was 1.161× that Rust
algorithm and 1.248× Rust's standard sort. At 32 duplicate-heavy rows sorted
descending, the 1.473× same-algorithm case performed 267 comparisons and 472
writes without making a merge. The Phase 5 time exit remains open.

### 16.97 Associated payload types in an owning walk, 11 December 2026

A caller that receives a vector from a generic control can walk it by value
when the item type comes from the chosen trait implementation. A generic
control returning `[rule.item]` used to leave that name unresolved at the
walk. The reader now uses the associated types of the selected implementation
while elaborating the caller.

Run `cargo test --test generic_associated_payloads`. One implementation
returns strings and one returns resource tokens. The oracle and erased
interpreter agree on an empty walk, the last string of a nonempty walk and the
order in which the caller closes the two original tokens. The template and
concrete callers validate their certificates. Closing a token twice is refused
by [O2] and is stuck at [X2] in the oracle (RS25).

### 16.98 Consuming merge of two ordered vectors, 11 December 2026

`ordering.merge(left, right, rule)` returns one vector containing the original
owners. Equivalent keys on the left precede those on the right. The wrapper
remembers the boundary, appends the right input and calls the reviewed
adjacent merge. Both vectors are consumed even when one is empty. Scratch
remains private to the ordering module.

Run `cargo test --test library_consuming_merge --test
guarded_merge_provenance`. The inputs include repeated keys, both comparator
directions and each choice of shorter side. An independent stable merge checks
the identities on 98 oracle and erased runs. Native tests compare the real
public import to its ordinary core on both target widths at both optimization
levels and carry a resource token per row. A caller that tries to reuse a
transferred vector is refused by [O2] and stuck at [X2]. Adding the public
wrapper changed the standard-module checksum. The provenance test first
observed zero eligible instances, then recovered both after the reviewed
source was pinned again. Timing the complete consuming wrapper is a separate
measurement from oracle section 16.96.

### 16.99 The first matching owner in a slice, 11 December 2026

The public `search.first` and `search.try_first` test the elements of a
borrowed slice in order. A match lends the original element. A failing
predicate returns its error immediately. The selected borrow belongs to the
source, so a caller can change the predicate while it still holds a hit.

Run `cargo test --test library_linear_search`. An independent scan predicts
the original labels across 180 cases covering every half-open subrange,
duplicate keys, misses and competition between a match and an error.
Twenty-seven of these calls run natively at both target widths and
optimization levels. A scripted host observes ranks 3 then 2 before a hit,
rank 3 before a failure, and no calls on an empty slice. Writing to the source
while retaining a hit is rejected by [L3] and stuck at [X4].

### 16.100 A membership query on borrowed keys and maps, 11 December 2026

The public `membership.contains_key` reports whether a string key is present.
It borrows the map and key for that decision, leaving the caller free to
change the key or to update the map once an outstanding value loan ends.

Run `cargo test --test library_membership`. The 32 inputs include empty maps,
misses before and after the key range, updates, and maps of up to 65
individually numbered resource tokens. Both interpreters and four native
configurations agree on the result and all original tokens. A live value loan
survives a membership check. An intervening map write before its last read is
refused by [L3] and stuck at [X4]. The original fixture compared the empty
map's input spelling `{}` to the canonical rendering `∅` and failed. The suite
now checks its independent expected map as a value and compares the compiled
result with the oracle at the same width.

### 16.101 Reduction that returns the original accumulator, 11 December 2026

The public `reduction.fold` lends each source element and gives the reducer
the current accumulator by value. Advancing transfers the updated accumulator
to the next iteration. Stopping or failing immediately returns the state
supplied by that decision.

Run `cargo test --test library_reduction`. An independently computed visited
prefix and the identity of the original resource appear in the expected
outcomes for all 75 combinations of slice and stop/failure rule. Each outcome
is exercised, including a failure and a stop competing at the same element.
Compiled cases run at both target widths and optimization levels. Returning
the same moved state twice is refused by [O2] and stuck at [X2].

### 16.102 Bounded windows and ordered map traversal, 11 December 2026

The public `traversal.range` validates half-open bounds before constructing a
window. `get` slices the source at those bounds and tests the requested offset
against the slice length. An offset of `usize.max` safely returns `finished`.
`entry_at` lends the key and value in map order and returns the next rank.

Run `cargo test --test library_traversal`. The 126 independent predictions
cover malformed and empty ranges, the target's largest offset, and key order
after reverse-order construction of maps of up to 65 entries. Each runs in
both interpreters and four native configurations. An interfering write while a
window item is live is refused by [L3] and stuck at [X4]. Two directly
constructed malformed windows fail the precondition of `get` with [P3] and
[X7].

### 16.103 Returning all owners on either partition outcome, 11 December 2026

The public `partition.partition` gives the classifier a shared borrow of the
current element. Selecting a side transfers that owner to its output vector in
encounter order. Selecting `stopped` returns the two completed prefixes, the
current owner, the untouched tail and the classifier's reason. The explicit
`take` loop keeps the remaining vector available at that exit.

Run `cargo test --test library_partition`. An independent walk predicts each
original ticket on 72 combinations of input, pivot and stopping key, including
duplicates, an empty input and a stop at either end. Every case runs in both
interpreters and four native configurations. Passing an already moved vector
to the partition is refused by [O2] and stuck at [X2].

### 16.104 Evaluation of an explicitly lent or previously bound swap receiver, 11 December 2026

The native lowering of checked indexed swap now uses the common operand
evaluator. For a fresh exclusive borrow, both value indices are evaluated
before computing the place being lent. For an exclusive borrow bound by a
previous statement, its place has already been computed.

Run `cargo test --test collection_swap_native`. The real C host observes
requests of one, two and three bytes for a fresh receiver and three, one and
two bytes for an already bound receiver. Each case makes three releases. Both
the successful and out-of-bounds inputs run at 32 and 64 bits and at
optimization levels 0 and 2. The tests also check the original nested vector
after the call.

### 16.105 Native indexed swap on distinct, equal and invalid indices, 11 December 2026

Native code tests the two bounds, checks whether the indices differ and
combines the outcome tag after the movement. An in-bounds equal pair succeeds
without reading either element. A miss preserves the complete vector
descriptor. Distinct in-bounds indices transfer the two original typed owners.

Run `cargo test --test collection_swap_native --test collection_swap` for
ownership, tag and allocation controls. A C host checks both separately
allocated fields and the marker adjacent to the row's padding across all three
paths. The [public-swap
experiment](https://github.com/apology-is-policy/villanelle/tree/80ce439806ec0f0e5b7f7e4245835d5cca5fa8cc/experiments/collections_review/indexed_swap_controls)
retains ordinary executable timings as well as controlled code layouts. Two
ordinary AMD hosts met the 1.2× threshold in all fifteen cases apiece. The
ordinary Intel executable met it on fourteen. On 4,096 random indexed swaps it
took 1.193× Rust and on adjacent swaps 1.227×. The fixed-layout controls met
all 45 thresholds. The ordinary Intel adjacent case remains above the target.

A second [movement
study](https://github.com/apology-is-policy/villanelle/blob/15982fe4c92979301de2316a8344cc48a152939e/experiments/collections_review/indexed_swap_controls/README.md)
measured four owning row layouts on two CPUs. Typed movement met 114 of 120
thresholds. Replacing one typed transfer with a byte copy met 113. It improved
the original 32-byte adjacent case on Intel while regressing on other layouts
and misses. The library keeps typed movement.

### 16.106 Internal checker diagnostics in a mutation audit, 11 December 2026

The mutation harness distinguishes an internal [M1] model error, a [V1]
certificate error and a checker panic from a semantic rejection or a search
limit. The audit retains the mutation's original source, its seed and index
and the diagnostic. With `--out` the source and explanation are written
together. An affected audit exits unsuccessfully and continues to sample later
accepted draws.

Run `cargo test
internal_errors_do_not_count_as_rejections_or_displace_the_accepted_sample`.
The [instrumented CLI
comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48761228009)
injected each of panic, [M1] and [V1] at a chosen mutation. The old audit
returned success with one rejection in each case. The corrected audit reported
zero rejections, one internal failure and status 1. It preserved the same
accepted sample byte-for-byte, the exact mutant and its diagnostic. Without
injection the draw retained a genuine rejection and returned success (RG19).

### 16.107 The eight standard modules through the original corpus clients, 11 December 2026

The ordinary suite now runs the six original collection clients against the
eight public standard modules. Only the import lines change. Nested imports
use their real paths, and the ordering module can select its reviewed native
implementation. The original paper imports continue to run separately.

Run `cargo test --test corpus
the_eight_standard_collections_run_the_original_six_clients`. Each of the 29
handwritten outcomes agrees with the oracle and erased interpreter. The closed
program and its generic templates revalidate their certificates. Both widths
at both optimization levels return the same outcomes and traces on all 116
compiled executions. This checks compatibility of the observed public API
across the rewrite.

### 16.108 Standalone certificates for the standard collection modules, 11 December 2026

The public command now has a standing regression that formats and checks the
eight standard collection modules and the Powersort scheduler. For each file
it counts the exported questions. The independent kernel reads the complete
certificate text and must validate the sum of those counts.

Run `cargo test --test library_certificates`. With the original consuming
merge, the nine inputs produced 3,489 certificates. A negative control changes
the trivial terminal of the first membership obligation. The kernel refuses it
in `contains_key` for leaving an uncovered case. The test derives its expected
total from the exported questions, so a change in proof count still checks the
entire new export.

### 16.109 The empty side of the public consuming merge, 11 December 2026

After joining the two input vectors, the public consuming merge returns
immediately when either original run is empty. The join consumes both input
owners and disposes any unused allocation, including a zero-length vector with
capacity. No private adjacent merge is entered in those cases.

Run `cargo test --test library_consuming_merge`. A C caller exercises both
empty, either empty, and tied nonempty owners, checks the retained descriptor
and the exact released buffer, and observes guard entry and allocator calls at
both widths and levels. Removing only the early exit and updating the source
checksum makes that observation fail. The [public merge
study](https://github.com/apology-is-policy/villanelle/blob/7763fc8e/experiments/collections_review/consuming_merge/README.md)
measured 128 shape and order combinations with two nonempty inputs and 65 with
an empty side. For an empty side, the EPYC 9V74 median against equivalent Rust
fell from 1.479× to 1.195×. With the right side empty its median fell from
2.257× to 1.767×. A [three-entry
measurement](https://github.com/apology-is-policy/villanelle/actions/runs/48764255897)
isolates part of the remaining cost in the importing wrapper.

### 16.110 Storage outcomes in the maintained settings application, 11 December 2026

The V2 application starts from the maintained settings service. Its
`applications/settings/json_file.rails` module calls the bounded file and JSON
mechanisms independently. A missing, oversized or unreadable file ends the
load before decoding. Encoding must succeed before replacement. Failure to
prepare a write and an uncertain replacement have distinct outcomes. This
preserves the application policy of the v1 JSON module and lets a real host
implement the file and codec boundaries independently.

Run `cargo test --test settings_storage`. Ten scripted cases specify the final
result and exact visible file trace, including the path, byte limit and text
given to replacement. All cases run in the oracle, erased semantics and four
native configurations. Changing an uncertain replacement to `saved` makes the
corresponding application expectation fail. These cases measure the compiled
control with scripted host replies. The complete application, real storage
adapter and concurrent service remain separate exits.

### 16.111 Native fixtures retain the original Rails entry and its module information, 11 December 2026

The native fixture helper resolves a Rails program directly from its
elaborated modules. It maps the original entry names with the same table as
the oracle runner and prepares the same native cases as the core text reader.
It no longer needs to print the closed program, rename fixture entries by hand
and parse that string to build a native input.

Run `cargo test --test corpus`. The maintained paper settings clients include
entries named `get` and `remove`, which have different core names. The
original collection clients exercise real checked imports and assert that both
closed ordering comparators retain the reviewed private merge. A
print-and-reload removes this information and fails that assertion. The
existing core-input helper still filters stuck runs and non-native
configurations as before.

### 16.112 Unicode whitespace in native trim, 11 December 2026

The existing prelude function `trim` removes the Unicode White_Space scalars
from both ends of a string and preserves its other bytes. The earlier native
emitter recognized only tab, line feed, carriage return and space. Both
interpreters and the maintained v1 settings host already used Unicode
whitespace. A key with U+00A0 before `key` consequently failed validation in
the oracle but passed in native code (RB25).

Run `cargo test --test string_trim`. The suite covers all 25 whitespace code
points admitted by the pinned Rust implementation, both ends and interior
positions, and nearby nonmembers. Its 85 cases give 340 native settings-style
outcomes across both widths and both optimization levels. The original
mismatch is retained in the [old compiler
run](https://github.com/apology-is-policy/villanelle/actions/runs/48765269137).

The public trim benchmark used 14 workloads on two processors and checked the
retained bytes and allocation totals. Plain ASCII copies measured 0.991–1.042
times equivalent Rust. A short ASCII suffix measured 1.278 and 1.142 times
Rust, and all-ASCII whitespace measured 0.995 and 1.435. Mixed Unicode
whitespace at both ends measured 0.735 and 0.769. The short ASCII cases remain
open for optimization. [Measurements and reproduction
command](https://github.com/apology-is-policy/villanelle/blob/1478543b6d4ee39fc4cce4b36cd139337df2a1d6/experiments/strings/trim_native/README.md)

### 16.113 A contextual name in printed core, 11 December 2026

A legal Rails program may use `copy` for a parameter, a struct field or a
payload field. In the core reader the word qualifies a struct or variant
declaration in declaration position. Elsewhere it remains a name. The old
reader tokenized the word as a modifier everywhere and could refuse the text
printed from an accepted Rails file.

Run `cargo test --test conformance
copy_is_a_declaration_modifier_and_a_name_in_ordinary_positions`. The test
prints and rereads a copy struct and a copy variant, including a parameter,
projection and outcome field named `copy`. The reprinted core is identical and
the original value 9 is returned in both interpreters. A `copy control`
declaration is refused.

### 16.114 Existing strings across source and the native interface, 11 December 2026

Existing string operations preserve the exact UTF-8 bytes through accepted
literal spellings, cloning, equality and string-key map lookup. The test
corpus includes ASCII, an embedded U+0000 with different suffixes, decomposed
and precomposed text, supplementary scalars and adjacent emoji. Keys with
different original bytes remain distinct.

Run `cargo test --test string_value_parity`. Thirty-nine scripted cases run in
both interpreters and 156 native configurations of those cases. A direct C
caller checks all 361 equality pairs across four builds, ownership of
independent clones after the input is released, and 76 map entries across the
builds. Three escaped-literal examples round-trip through formatting and core
printing. These observations cover the existing operations; text-view
positions remain a separate language choice.

### 16.115 Settings keys and preservation of the edited map, 11 December 2026

The maintained settings domain now loads, looks up, inserts, replaces and
removes string values through the separate bounded file and JSON operations. A
missing file begins as an empty map. An invalid key ends the request before
reading the file. An unsuccessful removal leaves the store untouched, and an
uncertain replacement retains its diagnostic.

Run `cargo test --test settings_domain`. Sixteen independently specified
decisions include two invalid Unicode keys, a non-ASCII valid key, absent
files, rejected edits and uncertain replacement. Their file traces include the
1 MiB bound. A host observer checks the map given to each of the six encoder
calls, including the unmodified second entry and the empty map after removing
the last key. The 64 native executions use both target widths and optimization
levels.

### 16.116 Settings display, lookup, update and removal, 11 December 2026

The Rails CLI provides the maintained service's `main`, `get`, `set` and
`remove` entry controls. Display and lookup write the selected message to the
console. Updates and removals preserve the domain's outcomes, including
uncertain replacement.

Run `cargo test --test settings_cli`. Twelve independent cases fix the exact
file and console trace as well as the final outcome. They run through both
interpreters and 48 native executions. Changing the missing-key print path to
exit `failed` leaves its text intact and fails the outcome check. This
exercises the compiled public controls with scripted hosts. Process launch,
filesystem persistence and the concurrent service have separate evidence.

### 16.117 Native agreement for an exit preceding an impossible statement, 11 December 2026

A proof that a statement is unreachable applies at that statement. An earlier
exit can already have completed the control on the same history. The emitter
retains the normal decision successors and records a history bit when a later
guard needs it.

Run `cargo test --test impossible_successors --test native_exit_histories`.
The two-alternative witness, a public checked swap and every permutation of
three alternatives exercise the old shortcut. The 24 layouts vary the position
of the early exit and an intervening test. Four input pairs per layout produce
96 independent expected outcomes in both interpreters and 384 compiled
outcomes at 32 and 64 bits, at `-O0` and `-O2`. Removing the covering exit
reaches `E-Impossible` (X6) and the checker refuses it under P6. The original
two-alternative binary trapped at `-O0` and chose the wrong tag at `-O2`.

### 16.118 Native bounded storage and JSON adapters, 11 December 2026

The native settings module calls the same bounded UTF-8 file and strict JSON
implementations used by the maintained service. Its C shim exchanges the
generated string and map descriptors, uses the emitted accessors for
tree-backed maps and releases consumed decoder inputs on success and failure.

Run `SANITIZE=1 applications/settings/host/smoke.sh target/debug/vn2` from
`v2` with the compiler built. The independent C caller checks the exact file
and JSON bytes, duplicate keys, embedded NUL, Unicode, bounded reads and
replacements, and an 81-entry map built through Rails. Removing the
consumed-input release in the decoder left nine live allocations totaling
2,384 bytes in the Linux sanitizer run. The permanent workflow also tracks
edits to both imported host modules.

### 16.119 Settings commands over a persistent file, 11 December 2026

The launcher calls the compiled Rails display, lookup, update and removal
controls. It renders their emitted messages and final outcome, and reports the
established statuses 0 through 4 to the operating system.

Run `applications/settings/host/smoke.sh target/debug/vn2` from `v2`. Separate
invocations share a real settings file. The harness checks Unicode and
embedded NUL, empty values, missing keys, invalid input, strict JSON and size
errors. Two FIFO-coordinated filesystem replacements reproduce the uncertain
status from both update and removal. At this checkpoint the plain command
mirrors the written status annotations of the display and lookup controls.
Reading them from generated metadata and emitting a JSON execution report
remain open.

### 16.120 Checked swap dispatch in the public sorter, 11 December 2026

A built-in swap miss may jump directly to its next statement when the planned
structured successor already selects that very impossible statement. The miss
must have no binding or history write. Swaps with captured outcomes,
intervening statements or returned misses retain their tag and ordinary
dispatch.

Run `cargo test --test swap_successor_dispatch --test native_exit_histories
--test impossible_successors`. The public checked exchange emitted
byte-identical LLVM to its baseline. For the whole public sorter, both link
orders met the 1.2× matched Rust target on all 108 Neoverse N2 workloads. The
32,768-record ascending mixed run still cost as much as 1.566× Rust on x86.
Ten measured work and allocation counters matched Rust on 132 workloads per
runner. [Measurements, object comparisons and
replay](https://github.com/apology-is-policy/villanelle/blob/b8ef74852470782485231d7fe5039324809f5df9/experiments/collections_review/powersort_native/swap_dispatch/README.md)

### 16.121 HTTP read responses in the maintained application, 11 December 2026

The read handlers use the application’s storage policy, validate the media
type and one-field lookup object, and return the maintained service’s JSON or
text response.

Run `cargo test --test settings_http --test settings_cli`. Nineteen cases
specify the response tag, numeric status, body and file effects. Both
interpreters and four native configurations run each case. Allowing extra
lookup fields changes a 400 response with no storage access into an attempted
file read. These cases use scripted codec and file answers.

### 16.122 File-backed HTTP list and lookup responses, 11 December 2026

The host smoke calls the generated list and lookup entry points with a real
missing file, then with a file containing an empty value and a Unicode value
with an embedded NUL. The C caller checks output lengths and all response
bytes, including how the JSON encoder escapes that NUL. It rereads the file
through the list endpoint after the rejected requests.

Run `SANITIZE=1 applications/settings/host/smoke.sh target/debug/vn2` from
`v2`. The HTTP smoke checks both admitted media types and statuses 200, 400,
404 and 415 against the real codec. Omitting the `value` key or encoding the
stored map instead of the selected value changes the required bytes. It calls
the request handlers in process. Socket framing and write endpoints have
separate qualification.

### 16.123 Selecting a settings request, 11 December 2026

The settings request selector checks the host header and the origin first. It
then selects a handler or returns a rejection with the status, message or
allowed methods of the original service. It requires an empty body on the
settings GET path.

Run `cargo test --test settings_http`. The table crosses four method
spellings, four target classes, two request bodies and four header cases. Each
of the 128 results has an independent expected tag and payload and an empty
effect trace. They run through both interpreters and 512 native executions.
Reordering the host and origin checks changes the expected 403 message on the
combined header case. The write handlers and socket framing are separate work.

### 16.124 Process statuses from the selected Rails contract, 11 December 2026

The Rails reader records the numeric defaults of the final outcome groups
named by an entry. The C header emits a status constant alongside each
annotated alternative, and checks for a collision with any other emitted
outcome or status constant. The settings launcher reads those constants for
display and lookup. Update and removal keep their established entry-specific
mappings.

Run `cargo test --test process_status_metadata` and the settings host smoke.
The latter rebuilds the executable from edited source annotations and observes
the changed process status. Nested calls still return ordinary tags. Printed
core currently contains no process defaults, so this evidence applies to
compilation from a Rails source entry.

### 16.125 Structured settings execution reports, 11 December 2026

The settings executable accepts `--json`. Its report contains the actual
effectful calls and codec events in order, emitted messages and the terminal
outcome with typed fields. It preserves empty strings, embedded NUL, Unicode
and sorted map entries. Rails trims keys locally. The v2 declaration records
`file.write` for replacement while the frozen v1 manifest records
`file.replace`.

Run `applications/settings/host/smoke.sh target/debug/vn2`. Eleven full
reports and two real uncertain replacements expose the process boundary.
Removing the replacement event breaks the successful-set expectation. Four
frozen v1 interpreter scenarios on Linux and macOS matched the ordered
contents after accounting for the two source differences. [Cross-platform
reference and mutant
runs](https://github.com/apology-is-policy/villanelle/actions/runs/48778358286)

### 16.126 Ownership at native collection entry points, 11 December 2026

The author chose the same ownership and borrowing rules at generated C entry
points as in Rails. In particular a comparator is a separate shared input when
a control takes a vector by value or lends the whole vector exclusively. The
generated header states the caller’s obligation.

Run `cargo test --test native_borrow_contract`. The two Rails callers that
lend an independent rule return the expected value in the oracle and erased
interpreter. Borrowing the rule from a row in the same vector makes the oracle
stop at X4 B1 and the checker reject both calls under L3. A C caller uses
separate rules to merge owning records in both directions. It recovers the
original string allocations and checks the output order, at both target widths
and `-O0` and `-O2`.

### 16.127 Owned settings update fields, 11 December 2026

The update input parser accepts exactly the key and value fields. It moves
both strings from the decoded map, reports a missing key before a missing
value, and validates the media type before calling the decoder.

Run `cargo test --test settings_http an_update_takes_its_two_fields`. Eleven
cases compare the independent names, bodies and results with both interpreters
and 44 native executions. Reversing the returned fields fails on the Unicode
and empty-value cases. The request parser performs no storage access.

### 16.128 Settings updates through the mutation handler, 11 December 2026

The handler validates the update body before calling the domain and returns
the original success body, status codes and failure messages. It carries an
uncertain replacement and its detail separately for the final request
formatter.

Run `cargo test --test settings_http the_update_handler`. Twelve cases check
48 compiled executions against the two interpreters, including rejection
before storage, the read and replace trace, and the difference between a
failed write and an uncertain result. Mapping uncertainty to an ordinary error
fails the uncertain-write case.

### 16.129 Removal through the settings mutation handler, 11 December 2026

Update and removal share a private mutation-result contract. Removal returns
404 for a missing key, 413 for a size error, and the original JSON body after
successful replacement. It preserves the message and distinct disposition of
an uncertain replacement.

Run `cargo test --test settings_http the_remove_handler`. Twelve source cases
cover both interpreter results and 48 native outcomes with their exact file
traces. Changing the missing-key status from 404 to 400 fails a case even
though the body is unchanged.

### 16.130 Dispatch and persisted settings requests, 11 December 2026

The internal dispatcher joins the existing request selector and the list,
update, lookup and removal handlers. It forwards rejection details or the
selected handler result. A C caller transfers a newly decoded header map on
each request.

Run `cargo test --test settings_http dispatch_preserves` and the native
settings host smoke. The C program checks rejection before a write, saves a
new key, looks it up, removes it, repeats removal and compares the full
original response after the cycle. Five scripted calls also compare
uncertainty, rejection order and file effects through the interpreters and
four native configurations. This exercises the internal response before final
uncertain-message rendering or socket framing.

### 16.131 A real settings listener and its owner, 11 December 2026

The transport binds a nonblocking IPv4 loopback listener and returns the
actual address selected by the system. The successful Rails call transfers one
opaque resource to its caller, and release consumes it.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. A C
caller connects to the returned ephemeral port, observes a refused second bind
and binds again after release. Both native optimization levels exercise the
real socket. The source probe checks successful and failed listen traces and
refuses a second consumption of the same handle.

### 16.132 Listener acquisition and server configuration, 11 December 2026

The settings server checks the original allowed port, connection budget and
idle timeout before it calls the transport. Port zero requests an ephemeral
address. Budgets range from one through one million and idle timeouts from one
through 60,000 milliseconds.

Run `cargo test --test settings_server`. Six invalid cases return without a
listen event. The two boundary configurations return the listener and
authority, and an occupied-port reply retains its error. The nine expectations
run through both interpreters and four native configurations. Changing each
inclusive maximum to an exclusive maximum fails the upper-bound case.

### 16.133 A comparator borrowed from a read-only search source, 11 December 2026

Read-only queries may share a source with their comparator and needle. The
public C caller searches the vector returned by the owning merge, lending both
a row field as the comparator and the second equal row as the needle. The
result points to the first equal row and retains the original owner.

Run `cargo test --test native_borrow_contract`. The two sort directions
exercise different positions in the result. Three Rails cases also check the
first matching name and an empty source through both interpreters. The
existing negative cases keep the same shared input out of a source that is
consumed or mutated.

### 16.134 Asynchronous settings accept, 11 December 2026

The settings transport uses the maintained nonblocking accept implementation
and exposes an accepted connection as an owned Rails resource. A wait can
distinguish two live listeners and an idle deadline. Withdrawal releases the
pending request without consuming its listener.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. Two real
clients exercise selection of the younger listener, timeout handling,
withdrawal and reuse. The client observes EOF after the selected connection is
closed. Source cases also exercise oracle and erased outcomes. These tests
cover ordinary cancellable accepts. The full server signal policy has its own
integration. [Cross-platform focused
checks](https://github.com/apology-is-policy/villanelle/actions/runs/48780535045)

### 16.135 Receiving a settings request, 11 December 2026

The public receive control returns an owned method, target, header map and
body from the existing nonblocking HTTP reader. Its native fixture checks
three typed header entries and a body containing both a multibyte scalar and
NUL, then tries to receive a second time on the same connection. It also
checks client EOF, the HTTP version diagnostic and cancellation.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. The
sixteen accumulated transport runs agreed with erasure, and the kernel
revalidated 180 transport certificates. Both native optimization levels
exercised the socket cases on Linux and macOS. [Focused receive
run](https://github.com/apology-is-policy/villanelle/actions/runs/48781481478)

### 16.136 Sending a response and finishing the connection, 11 December 2026

The settings transport feeds status, body, media type and Allow to the polled
writer and transfers ownership of the connection to finish. A real peer
compares the entire HTTP message for GET, HEAD and method rejection. HEAD
advertises the body length and sends only the headers. The peer reads through
EOF. The fixture also attempts an unsupported status and a second send.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. The
twenty accumulated transport runs agreed with erasure, and the kernel
revalidated 291 transport certificates. The focused run exercised both
optimization levels with AddressSanitizer on Linux and macOS. [Focused
delivery
run](https://github.com/apology-is-policy/villanelle/actions/runs/48781883317)

### 16.137 Preparing a settings response, 11 December 2026

The application turns each receive outcome into a response, a disconnect or a
failure. The request branch calls the settings dispatcher. An uncertain file
replacement retains its message as a separate outcome pending the text
operation for its final response.

Run `cargo test --test settings_server`. Thirteen cases cover the HTTP
statuses, media, body, Allow, storage uncertainty and read failure. Changing
the shutdown response from 503 to 500 fails the cancellation case. The four
settings dispatch tags keep their order in the C interface. The first explicit
contract changed the parameter order on the C interface. The existing HTTP
smoke failed at `r.status == status` with exit 134. Restoring the published
output order corrected the failure. [First
run](https://github.com/apology-is-policy/villanelle/actions/runs/48817728540)
and [corrected
run](https://github.com/apology-is-policy/villanelle/actions/runs/48817909643).

### 16.138 The settings contingency response, 11 December 2026

A contingency may borrow a connection for one emergency response. Success, an
already started response and a write error are distinct outcomes. Closing the
connection remains the owner's responsibility after the attempt.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. A
supervised source fault sends a real 500 response, including the no-body HEAD
case. An already committed 200 is preserved. A peer reset produces an owned
error message and consumes the one opportunity to send. Returning success for
a repeated attempt fails the focused smoke. [Linux and macOS
results](https://github.com/apology-is-policy/villanelle/actions/runs/48816880410)

### 16.139 Linking both settings hosts, 11 December 2026

`applications/settings/host/build.sh --server MODULE DRIVER VN2 OUTPUT`
compiles the generated module and both sets of C adapters against one header.
A Cargo feature brings the loopback implementation into the same Rust static
library as the file and JSON operations.

Run `applications/settings/host/smoke.sh target/debug/vn2`. A source client
decodes a real file and opens a listener. The native driver verifies a missing
file, invalid JSON, the stored value, a refusal to bind a busy port and peer
EOF. Removing the loopback archive dependency from this build leaves the
socket symbol unresolved. [Linux and macOS
results](https://github.com/apology-is-policy/villanelle/actions/runs/48817514841)

### 16.140 A settings exchange from the wire to the file, 11 December 2026

The generated exchange receives a request through the loopback host, prepares
the application response and sends it. A disconnect ends the exchange without
writing. An ordinary send failure returns its own diagnostic. An uncertain
write is still a separate result.

Run `applications/settings/host/smoke.sh target/debug/vn2`. The external
client starts a fresh single-connection driver for each of eight exchanges
sharing a file. It compares all HTTP response bytes and EOF, checks a Unicode
value after PUT and lookup, keeps the file bytes across a refused edit and
checks removal. Five scripted cases exercise the transport trace and the
separate failed, disconnected and uncertain outcomes. Forcing send to use
status 200 fails both the malformed and cancelled traces.

### 16.141 A stopped send or finish, 11 December 2026

The socket fixture places a send or finish in a child task, then faults its
owner. The child withdraws the parked operation once and releases the
connection once. On ordinary completion the selected operation consumes its
inputs or the source closes the connection. The real peer checks the bytes and
EOF.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. Four
additional source directives cover fault and normal completion for both
operations. Linux and macOS run both optimization levels. Freeing the send
inputs during withdrawal frees them twice under AddressSanitizer. [Focused
stop
run](https://github.com/apology-is-policy/villanelle/actions/runs/48818089870)

### 16.142 Process cancellation in a settings socket wait, 11 December 2026

The serving process can install handlers for SIGINT and SIGTERM. The first
signal sets the root cancellation flag and wakes a parked socket poll. A
pending accept or receive may then return cancelled. A send or finish
completes normally. A second signal ends the process with status 130 or 143,
following the original launcher.

Run `applications/settings/host/loopback/smoke.sh target/debug/vn2`. The real
process cases cover two listeners, a pending reader that sends a 503, a
finish, the two second-signal statuses and restoration of the previous signal
handlers. The serving signal policy is opt-in.

### 16.143 Placement of an immutable comparator read, 11 December 2026

The public sort study measured the original compiler and two experimental
placements of the comparator read on 108 inputs, two link orders and three
CPU/compiler pairs. Against the original Rust Powersort, the ordinary, early
and late implementations met 1.2× in 560, 646 and 628 of 648 measurements.
Against Rust's direction-specific scan, those counts were 431, 604 and 493.
The all-workload exit remains open.

In the archived placement directory, `python3 -B verify.py | diff -u
summary.csv -` regenerated 90 summary rows from the raw artifacts. The
balanced Arm replay verified 144 contrasts. On the original EPYC 9V74,
`python3 -B verify.py | diff -u comparisons.csv -` regenerated all 12
comparisons, including a 1.203924× case against the direction-specific scan.
The redesign plan links to the source, compiler flags, samples and workload
counters. [Measured
study](https://github.com/apology-is-policy/villanelle/blob/ab5911988ae3cd9bc0e70a71b690e81b10d2e111/experiments/collections_review/powersort_native/comparator_rule/compiler/placement/README.md)

### 16.144 Supervised I/O and a ready sibling, 11 December 2026

A real slow client sent only twelve bytes of its request. In three
comparisons, the paper server's nested receive held the ready second client
until the first sent its suffix. An explicit member await let the second
connection finish before the suffix on all three. Both versions delivered a
source fault as a 500 on the affected connection and a 200 on its sibling.

Build the archived study with `v2/applications/settings/host/build.sh
--server` as its README specifies and run `python3
experiments/settings_member_scheduling/clients.py SERVER`. The paper case took
1,151.657–1,151.672 ms to complete the ready client. The member await took
0.164–0.232 ms. The V2 rules for nested runs account for the difference
([E-Turn]).

The author chose an explicitly async named boundary whose normal body may
await in the caller's pool. Its contingency remains synchronous. [W10],
[E-Supervise], [TK4], [TK5] and surface [G12] specify the choice. This
checkpoint establishes the design. Full application execution, including the
new form's native lowering, requires its own tests. [Programs and reproduction
commands](https://github.com/apology-is-policy/villanelle/tree/db969c0c/experiments/settings_member_scheduling)

### 16.145 Observing an emit before process exit, 11 December 2026

The settings host flushes each plain emit. The process fixture redirects
stdout, waits until the application blocks on a file read, and requires the
emitted bytes before releasing the file. JSON mode emits its report only when
the process exits. Removing the flush makes the live plain-output assertion
fail.

Run `applications/settings/host/smoke.sh target/debug/vn2`. The focused
workflow exercised actual pipes on Linux and macOS. [Focused emit
run](https://github.com/apology-is-policy/villanelle/actions/runs/48821162643)

### 16.146 Listener and connection identities in a process report, 11 December 2026

The opt-in JSON report gives an opaque identity to each listener and accepted
connection. The real host fixture checks that the same identity appears at
release, that subsequent resources receive fresh identities, and that file
operations retain their order among socket events.

Run `applications/settings/host/smoke.sh target/debug/vn2`. The focused native
run checks the network report alongside the real socket host. [Network-report
run](https://github.com/apology-is-policy/villanelle/actions/runs/48822869425)

### 16.147 A host result awaiting its stopped owner, 11 December 2026

A member may still own the arguments of a parked request, or the host may
already have transferred a result to it. The scheduler records when the
request starts. Stopping a pending request withdraws it and releases its
inputs. Once the host has committed, the stopped member disposes of the
selected output or the superseded fault message. A member that has resumed
owns its normal cleanup.

Run `cargo test --locked --test host_stop_committed`. Four scripts give
distinct results for these timings, for both cancellable and noncancellable
declarations. A second consumer in C checks the identities, the completion and
withdrawal counts and the winning fault. The counted backend and the C driver
exercise usize32 and usize64 at both optimization levels. Linux also checks
the allocated fault text with LeakSanitizer.

### 16.148 Byte positions in a text, 11 December 2026

In the measured 32,768-scalar mixed input, a caller that already had byte
endpoints could obtain the range in about 6–8 ns. The dense scalar-ordinal
index took about 8–10 ns per lookup and required 262,152 bytes for its index.
The redesign plan links to both machines, raw timings and checksums, and
records the starting assumptions for each lookup.

The author selected half-open byte ranges bounded by Unicode scalars and an
iterator that supplies each scalar’s starting byte offset. Core [E-Text]
records the decision and the semantics of integer and string interpolation
used in the corpus.

### 16.149 Suspension and ownership across named supervision, 11 December 2026

The accepted declaration carries its async mode through Rails, printed core,
resolution and expansion. Its contingency retains the synchronous
restrictions. At a supervising call the checker moves the boundary arguments
first and checks the caller’s remaining live values for suspension, stop and
member faults. In the previous checker the caller could retain a lock without
a fault release, and the oracle got stuck unwinding it.

Run `cargo test --test async_boundary_source --test checker_slice4`. Programs
cover a resource consumed before waiting, a moved retained resource on a
fault, stopped activations, and a member fault reaching the owning caller. The
source tests also cover imports and a misplaced await in an uncalled boundary.
Native emission in this checkpoint explicitly refuses the new declaration.

### 16.150 Native supervision with a competing client, 11 December 2026

The native member retains its task identity and task pool on entry to the
boundary. The normal body can suspend between entry and its synchronous
contingency. The C scheduler fixture records scheduling opportunities,
including the actual await. Two protected members exercise independent
ownership and fault recovery, compared at usize32 and usize64 and at both
optimization levels. Run `cargo test --test async_boundary_native`.

A real slow peer withheld its request suffix. On four runs the ready peer
returned in 0.204–0.243 ms. When the slow request faulted before sending, the
host sent a 500. When it had already sent a 404, the client received that one
response. All four ready peers received an exact 200. The experiment ran all
13 paired cases again under AddressSanitizer. [Raw ordinary and sanitized
results](https://github.com/apology-is-policy/villanelle/tree/76a8cb8281e5a8e93bc8e5587f926302eaff4cbf/experiments/settings_member_scheduling)

### 16.151 Core text assembly and its proof terms, 11 December 2026

The core operation reads each part once in source order. The proof language
distinguishes the decimal conversion of an integer from string concatenation.
Equal arguments give equal results. Swapping the order of two parts cannot
prove equality. The independent kernel re-reads both symbols from serialized
certificates and rejects a proof with one decimal operation changed to a trim.

Run `cargo test --test checker_slice2 --test backend_text_join`. Source cases
include reuse and movement, UTF-8, numeric limits and capacity at the exact
byte length. The C entry and the counted backend check native ownership,
failure to allocate and both target word widths.

### 16.152 Rails interpolation in the original settings and retry applications, 11 December 2026

A placeholder reads an ordinary expression. Escaped braces remain literal, and
the formatter preserves the spelling of an interpolated string. An ordinary
user function called text_join remains available. The fresh-name and module
tests include names visible only inside a placeholder and an escaped-brace
module filename.

Run `cargo test --test rails_interpolation --test corpus --test surface`. The
unmodified settings source now emits its listening URL and inserts the
file-host reason into both uncertain-write paths. The original retry client
emits the actual status and attempt number. Before this change five retry
scripts and two of three route scripts failed those concrete expectations.

The formatter supplies a rail for each physical line of a quoted string in a
braced control and preserves the written break between payload fields. Five
before-and-after executions check the exact newline, spaces, nested strings
and comments. The former formatter refused its own output under [Y3]. The
key-parity fixture escapes braces when printing a literal Rails key and
retains all 19 original keys. [Formatter regression and removed-fix
test](https://github.com/apology-is-policy/villanelle/actions/runs/48829103378)

### 16.153 Request and response values in a process report, 11 December 2026

The network report includes the selected receive outcome, method, target,
headers and body. The send, emergency reply and finish events use the
connection token established by accept. The fixture checks typed values and
actual peer output.

Run `applications/settings/host/smoke.sh target/debug/vn2`. A separate
comparison with the frozen settings service produced identical 149-, 162- and
168-byte HTTP messages on GET, Unicode PUT and POST lookup. It checked the
persisted file and the matching primitive payloads for these exchanges.
[Frozen service
comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48824074913)

### 16.154 A pending socket operation in a stopped process report, 11 December 2026

The native reporting fixture parks a socket operation, faults the owner and
checks the resulting event history. The same opaque connection is released
once. The existing real peer and file checks still run with reporting enabled.

Run `applications/settings/host/smoke.sh target/debug/vn2`. Changing the
release label in the report is detected by the Python consumer.

### 16.155 The concurrent settings service in Rails, 11 December 2026

The application starts a bounded task set. Each accepted connection receives,
routes and sends under its own async request boundary. A fault before a send
invokes the synchronous contingency. A response committed before the fault
reaches the peer once. The uncertain file replacement outcome carries the file
host’s reason and selects status 500.

Run `cargo test --test settings_server`. The open, prepare, exchange and
service scripts exercise 9, 13, 5 and 13 cases respectively, and the native
combined host checks eight real exchanges. The expected operation history
includes the file read and replacement limits.

### 16.156 Launch and stop the public settings service, 11 December 2026

Run `applications/settings/host/smoke.sh target/debug/vn2`. The public serve
entry accepts a settings file, port, request budget and idle limit. The
launcher uses the status values generated from the entry contract. The tests
rebuild with an edited discriminator and also build a file-only executable. An
incomplete first request and a ready second request exercise the actual
application, launcher, Rust socket adapter and generated boundary together.

In three ordinary trials the ready client finished in 0.489–0.599 ms while the
first client still held back its final header bytes. The three sanitized
trials took 0.800–0.887 ms. Both clients’ full responses, resource release,
first-signal shutdown and second-signal process status are checked. [Ordinary
and sanitized application
runs](https://github.com/apology-is-policy/villanelle/actions/runs/48827648231)

### 16.157 The contract of a shared substring, 11 December 2026

The author selected one shared type, `&string`, for whole strings and
substrings, and two ways to obtain a substring. A library control tests
incoming positions and returns a borrowed slice or `invalid_range`. A program
with evidence of ordered bounds and both scalar boundaries can lend
`&s[a..b]`. A substring starts its own coordinate system at zero and retains
its origin. A C caller receiving shared text supplies space for the byte
pointer and length.

This checkpoint specifies the operations. The later implementation has
separate exits for checker admission, concrete execution and C return storage.

### 16.158 Generated text assembly and its executed clauses, 11 December 2026

Over seeds 1 through 128, the generator built 97 joins in 33 slice-five
programs. All 33 reached the oracle assembly operation. Twenty joins had zero
parts, 21 had one and 56 had several. The operands include 77 reads of integer
variables and two reads of string variables. The first 128 programs from each
of slices one through four retained their exact source. The slice-five
programs without a join also kept their source.

Thirty-two generated programs checked and supplied 4,890 interpreted and
erased executions. The native comparison observed all 300 compiled executions
of seed 1 and all 240 of seed 23. In a separate two-branch program the event
appears only on the executing branch. Removing its actual event fails the
test, and replacing one operand with a Boolean is refused. [Seed programs,
commands and campaign
outputs](https://github.com/apology-is-policy/villanelle/actions/runs/48831786791)

Three existing audit assertions failed after the generator began producing
interpolation. The new draw retained 100 of 146 mutants at the original seed
and effort limits, with 23 resolver and 23 checker refusals. Eighty original
and mutated source pairs and their observation counts were unchanged. Twenty
pairs received fresh classifications, nineteen ordinarily equivalent and one
valid. Of 174,400 paired executions, 1,504 differed and none got stuck. The
total is 93 ordinarily equivalent and seven valid mutants. [Audit draw and
independent witness
tests](https://github.com/apology-is-policy/villanelle/actions/runs/48836331851)

### 16.159 Complete comparison of insertion movement on owning rows, 11 December 2026

The 108 workloads cover nine sizes, six input patterns and two directions. Two
x86-64 hosts and an Arm host ran both link orders. After each sort the C
caller checked stable order, original owner address and contents. Each of 648
workloads and layouts has eleven timed samples per implementation after
warm-up. Across the six implementations the archive contains 46,656
observations including warm-ups.

A comparison-first block shift exceeded 1.2× its matched Rust on eight
combinations; the largest ratio was 1.230 on EPYC at 4,096 random descending
records. The original source exceeded 1.2× its own matched Rust on seventeen
combinations in this run. The whole-sort performance exit stays open. Run
`python3 summarize.py` in the [measurement
archive](https://github.com/apology-is-policy/villanelle/tree/8e1d71be182b0940afd1297a890bd8d038a237cc/experiments/collections_review/powersort_native/insertion_workloads)
to reproduce all 648 result rows.

Instrumenting entry to the insertion routine gave zero calls on all five
reverse-input cases among the remaining misses. At 4,096 random descending
records each implementation entered insertion 3,781 times. The 4,096-row
duplicate control entered it 3,790 times. This count locates which cases
exercise insertion; it does not measure how much time those calls take.
[Dynamic counts with sorted-owner
validation](https://github.com/apology-is-policy/villanelle/actions/runs/48837336328)

### 16.160 The text boundary predicate, 11 December 2026

The predicate reads its text and byte position, preserves the owner and
returns a Boolean. Both zero and the byte length are valid, including for an
empty string. An interior continuation byte and a position past the end both
return false. A native read happens only at an interior byte.

Run `cargo test --test checker_slice3 utf8_boundary`. The test checks ten
positions against the five known boundaries of `a🦊é`, checks that equal
string and integer operands have equal answers, and refuses the assertion that
every in-bounds byte is a scalar boundary. All ten positions run at both word
widths and both optimization levels.

### 16.161 Shared text crosses a native call, 11 December 2026

A C caller still passes a shared string as a pointer to its original string
descriptor. A borrowed result carries a pointer and a byte length in storage
the caller provides. Existing nested C view inputs keep their old field types.
A field borrowed from an exclusively lent view is returned at the original C
address; changes of copy fields are written back. An extern taking a view can
return one of its fields through both a root run and a suspended await.

Run `cargo test --test backend_text_views`. The old C input spelling, an empty
owner, two successive returns, nested input/output views, copies, actual
mutable fields and returned addresses are tested at both target widths and
LLVM optimization levels 0 and 2. [Native nested-view and suspended-host
tests](https://github.com/apology-is-policy/villanelle/actions/runs/48833508901)

The previous clone and sorted-key test exposed a draft error in which cloning
a shared string kept its source’s backing bytes. The external C input
advertises a borrow. For internal reads the compiler now preserves the
readable extent so an owned clone survives release of its owner. A direct
static literal keeps its existing clone behavior. [Clone regression and
original sorted-key
test](https://github.com/apology-is-policy/villanelle/actions/runs/48836770144)

### 16.162 Borrowed ranges in ordinary and native code, 11 December 2026

The checker requires ordered byte bounds and two scalar boundaries. The
library control checks external positions in ordinary Rails, lending the
substring on success. A second slice measures from the beginning of the first.
Its caller may pass the result to an existing shared-string reader, and
replacing the source while the result is live is refused.

Run `cargo test --test library_text_ranges --test backend_text_views` and
`cargo test --test checker_slice3 shared_text_ranges`. A 100-case grid has
exactly fifteen valid ranges in `a🦊é`; four nested cases and one empty source
also run in both interpreters. Removing either endpoint proof separately makes
the checker accept an input that gets stuck. The C consumer checks 144
positions and ranges, the original address plus the byte offset, and the empty
range. A valid input with an unsigned 32-bit offset in its upper half also
returns the original address of the requested bytes under both word widths and
both LLVM settings. [C address and byte
checks](https://github.com/apology-is-policy/villanelle/actions/runs/48834843095)

The native clone of a nonempty substring also survives release of the original
owner. The standard library certificate test now includes the public text
module. On 32,768 precomputed pairs, both the checked range and boundary
predicate stayed within 1.2 times matched Rust in the first sixteen Intel and
Arm measurements. A second Arm sample met the same threshold in eight cases.
On AMD EPYC 9V74 six of eight met it; valid UTF-8 ranges reached 1.366 times
Rust and mixed ranges 1.316 times. Each returned address and length was
checked, with zero allocations or copies in the measured modules. [Driver,
initial 544 observations and 544 replay
observations](https://github.com/apology-is-policy/villanelle/tree/6a8ef5f384d942d881860c31ed569ef79b3d8870/experiments/collections_review/text_span_native)

### 16.163 Ordinary vector element projection above the signed 32-bit range, 11 December 2026

A real C caller lent a valid byte vector to a checked control. With a 32-bit
language word on a 64-bit target the former compiler sign-extended the index
during pointer arithmetic. Two ordinary source forms and a function argument
now address the same element. The native pointer offset, original address and
byte value are checked directly. The C caller also asks for the first position
beyond the end through a checked wrapper.

Run `cargo test --test backend_unsigned_indices`. The control produced fifteen
certificates; the ordinary and erased programs agree on the two small scripts.
In the native high-offset case the caller received the original byte 231 at
the requested unsigned position on both target widths at optimization levels 0
and 2, also with AddressSanitizer. [Native vector element
tests](https://github.com/apology-is-policy/villanelle/actions/runs/48835447181)

### 16.164 One scalar step and the next byte position, 11 December 2026

The core step reads one scalar at a byte boundary before the end. Its result
exposes the scalar value as a valid `u32` and the next boundary as a strictly
larger `usize` at most the length. The result suffices to borrow exactly the
UTF-8 encoding of that scalar. A continuation byte, the end and a position
past the end finish the step. The core spelling is reserved; a Rails
declaration named `text_step` retains its name.

Run `cargo test --test checker_slice3 scalar_steps` and `cargo test --test
backend_text_step`. The acceptance case asserts scalar validity before using
the two positions for a proved slice. A real execution with U+10FFFF rejects a
proposed stricter bound. Native tests compare the scalar and next byte at each
encoding width and exercise empty input, an unsigned position in the upper
half of the 32-bit range and the last representable endpoint.

### 16.165 Scalar walks in Rails, 11 December 2026

A walk of a string borrows it for the loop and yields each scalar as a
computed `u32`. With two binders the first is its starting byte position. A
walk of a substring starts at zero in that substring. An early leave ends the
loan; replacing its owner before the next iteration is refused by [L3] and
causes X4 in the oracle.

Run `cargo test --test iterators`. Ten source programs and their printed cores
check empty input, all four UTF-8 widths, a combining accent, early leave,
literal input and positions in a nested range. The same outcomes and traces
were observed in 40 native executions. Advancing by one byte instead of the
next scalar boundary stops early in the multibyte example. [Surface checks and
removed-fix
case](https://github.com/apology-is-policy/villanelle/actions/runs/48833952403)
and [native
replay](https://github.com/apology-is-policy/villanelle/actions/runs/48834420686).

### 16.166 Generated scalar walks and a byte-by-byte reference, 11 December 2026

A generated walk supplies a scalar alone or with its byte position, on a whole
string or a checked substring. Its reference starts from the original owner,
checks every byte and subtracts the starting byte of the range. An independent
expectation uses Rust scalar indices. Over 512 seeds the generator preserved
all 153 earlier Rails companions and added 21 text programs. The core text of
the first 64 seeds in each of the five slices kept its exact bytes.

In 222 text input and width pairs there were 158 valid ranges or whole strings
and 64 invalid ranges. The oracle executed 446 scalar steps in the lowered
walks and 736 steps in the reference. The reference traversed 326 scalar
starts and 410 continuation positions. The lowered walks made 120 terminal
checks. Native seeds 26 and 184 exercised 48 compiled executions at two widths
and two optimization levels. Removing either scalar-boundary guard in seed 184
exposes a concrete stuck substring. [Executed counts and seeded
sources](https://github.com/apology-is-policy/villanelle/actions/runs/48837367946)
and [boundary refusal
tests](https://github.com/apology-is-policy/villanelle/actions/runs/48837733183).

The full regression drew 420 new text walks in 10,000 slice-five programs.
They contributed 9,250 actually executed scalar steps in the lowered walks and
15,402 in the byte-by-byte references. All twenty campaign commands exited
zero, with 16 reports identical to checkpoint 90. Section 3 of the review
records the four changes, including two increases in allocation counts. [Full
campaign](https://github.com/apology-is-policy/villanelle/actions/runs/48838039216)

### 16.167 Upper-half byte addresses in owned text results, 11 December 2026

The native trim and assembly routines widen unsigned language positions before
computing a host pointer, including the end of the new string. An
unrepresentable allocation size returns exhaustion. With a 32-bit word the old
LLVM operand for a position of 2,147,483,664 gave a displacement of
−2,147,483,632 on the 64-bit target. The original displacement was compared
without reading through that address.

Run `cargo test --test backend_large_text`. On Linux the normal controls trim
a valid 2,147,483,652-byte UTF-8 input to an independent result of length
2,147,483,650 and append two bytes to yield a result of length 2,147,483,654.
A sparse backing file keeps the regular tests bounded. A separate 32-bit-word
optimized run used the actual allocator and libc to materialize each complete
result. Small cases also cover leading whitespace and an interpolated selected
vector element. [Prior address
calculations](https://github.com/apology-is-policy/villanelle/actions/runs/48838370809)
and [corrected native
results](https://github.com/apology-is-policy/villanelle/actions/runs/48838281787).

### 16.168 Real connection and timer waits in the retry client, 11 December 2026

The opt-in client host implements the corpus program’s connect, close and
sleep operations for the IPv4 loopback service. A pending connect owns its
socket until selection or withdrawal. The client and server use the same poll
and cancellation procedure. A deadline longer than the largest signed poll
interval remains a single language sleep: the host wakes to check its
remaining interval.

Run `applications/settings/host/client/smoke.sh target/debug/vn2` from `v2`.
The client checks the generated slots against those of the corpus, opens and
closes real connections, observes refusal and timeout, and cancels and
withdraws pending operations. The C fixture checks peer EOF and refusal of a
non-loopback host. The server and client remain separately linked consumers of
the native wait interface.

### 16.169 Retrying a real read after a storage failure, 11 December 2026

The public corpus fetch control issues a complete GET to the local settings
service. The exchange retains its deadline across partial writes and reads the
length-framed UTF-8 reply. Each attempt closes its own connection. The
integration waits for the real sleep to be parked before replacing a malformed
settings file. The next request receives status 200 and the pretty-printed
JSON with an unchanged Unicode value.

Run `applications/settings/host/smoke.sh target/debug/vn2`. An unknown route
returns 404 on one connection. A permanently unreadable JSON object yields two
status-500 replies and the exact exhaustion message. Changing the retry policy
to treat 500 as final makes the permanent-failure case fail. The same three
cases ran locally in ordinary and address-sanitized builds at optimization
levels zero and two. The response reader is tested at every possible split of
four responses emitted by the actual writer, including a split inside a
multibyte scalar.

### 16.170 Checking a scalar boundary on the native path, 11 December 2026

An in-bounds UTF-8 byte is a scalar start when its signed byte value is at
least −64. The start and end of the range retain separate checks. The change
reduced the public checked-range machine code from 108 to 70 bytes on the
measured x86 targets and from 136 to 96 on Arm.

Across 3,888 timed trials and both link orders, all 36 checked-range
combinations met 1.2 times matched Rust. Every valid-range comparison improved
over the prior compiler, by 2.0–20.4 percent. The standalone boundary
predicate met the target on 35 of 36 combinations; on Intel 8573C, ASCII took
1.205 times Rust in both versions. The mixed-input range slowed 5.5 percent on
one Intel 8370C placement and still took 0.973 times Rust. [Raw
measurements](https://github.com/apology-is-policy/villanelle/tree/0dc477542c6b4169442e12f34cece6d8f72e6007/experiments/collections_review/text_span_native)
and [native regression
tests](https://github.com/apology-is-policy/villanelle/actions/runs/48840593568).

### 16.171 Native scalar decoding inside a valid UTF-8 view, 11 December 2026

The extent required by a valid leading byte is already part of a valid UTF-8
view. The native scalar step retains the in-range and continuation-byte
checks, then decodes that extent. The test corpus includes every scalar, all
encoding widths, guarded ends, byte positions above the 32-bit midpoint and
the last representable endpoint.

The complete Rails walk and Rust char_indices computed the same digest,
40,668,561,424,397,376, for 1,112,064 scalars and 4,382,592 byte-read stages.
In the first two studies the change reduced 49 of 50 non-ASCII medians. Intel
multibyte and random walks still took 1.325–1.473 times Rust in the first
study. The reachability proof and its changed-premise refusal are independent
of timing. [Whole-walk
comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48839687675)
and [repeated
comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48840311371).

Across 60 whole-loop timing rows the number within 1.2 times Rust rose from
nine to 26. The Intel ASCII result varied with native entry placement. On the
same host, matching the entry address modulo 128 gave 1.016, 1.001, 0.998 and
0.985 times the previous compiler. The measured multibyte improvement does not
close the whole-walk target. [Raw whole-loop measurements, exact instruction
counts and
proof](https://github.com/apology-is-policy/villanelle/tree/abf3f8bf/experiments/text_step_fits_study).

### 16.172 Balanced measurements of the remaining sort timings, 11 December 2026

Six distinct inputs missed the directed insertion candidate’s threshold in the
108-input study. A second study ran those six and a duplicate-heavy control.
Every implementation occupied every position six times and followed each of
its five peers six times within a round. Input generation and checks of each
row’s contents, identity and stable order stayed outside the timing. The 9,324
batches including warm-up contained 1,379,952 complete sorts.

The directed candidate exceeded 1.2 times equivalently implemented Rust in
four of 42 measured combinations. Three misses were reverse inputs of size 31,
where insertion was never reached. For 4,096 random descending records, EPYC
9V74 took 1.244 and 1.179 times Rust in the two layouts. The ordinary compiler
exceeded the target in three of the 42. The public Powersort and half-vector
workspace remain in place. The archive includes every timing and scripts that
regenerate the 648 original and 42 balanced rows. [Balanced run and
disassemblies](https://github.com/apology-is-policy/villanelle/actions/runs/48840413372).

### 16.173 A parser result evaluated through its public interface, 11 December 2026

A single Rails consumer imports the two original paper modules. It borrows the
actual returned tree for the interpreter. Both modules resolve its recursive
expression type through the parser’s declaration. The wrapper propagates
syntax outcomes and interpreter errors. Fourteen comparisons cover precedence,
associativity, shadowing, an unbound Unicode name, arithmetic overflow and
division by zero, and each form of syntax failure.

Run `cargo test --test corpus_pipeline`. Both interpreters run the cases and
the native test repeats them at both widths and both optimization levels. The
original source revalidates 389 certificates. Replacing the returned tree with
a constant zero before calling the real interpreter fails nine of the fourteen
expectations. The separate parser and interpreter corpus cases remain in the
suite.

### 16.174 Short horizontal decisions in the paper interpreter, 11 December 2026

The original interpreter uses short labelled decisions to restore a scope
entry after a binding and to return checked arithmetic outcomes. The printer
previously expanded all five. It now tests the operand and arm layout of a
horizontal decision when choosing the short form of its label. The normal
label alignment and 100-column limit still apply.

Run `cargo test --test surface`. The unmodified interpreter now formats byte
for byte. `y5_label_keeps_a_horizontal_decision_through_column_100` keeps a
two-outcome decision on its label at columns 99 and 100 and puts it beneath
the label at 101. All three compare elaborations, exercise both outcomes,
check idempotence and reject a missing alternative. Sixteen of the seventeen
paper sources format byte for byte. The parser’s authored space before the
result colon in `is_mark` remains the one observed difference.

### 16.175 Direct shifts in the native UTF-8 scalar step, 11 December 2026

The native step puts each byte's payload directly in its final position in the
`u32` scalar. A four-byte encoding uses shifts of 18, 12, 6 and 0. The lead
byte determines which continuation bytes to read. A position on a continuation
byte, at the end or past the end returns `finished` as before.

Run `cargo test --test backend_text_step` in `v2/`. The permanent test
compares every scalar and next position to an independent encoding, checks
every interior position and places each width at a protected page end. A
four-byte lead mask of 3 in place of 7 drops a payload bit and fails this
test. The public Rails walk also returned the digest 40,668,561,424,397,376
over all 1,112,064 scalars and 4,382,592 bytes at both word widths and at
`-O0` and `-O2`. [Permanent regression
control](https://github.com/apology-is-policy/villanelle/actions/runs/48845444411)
and [complete public
digest](https://github.com/apology-is-policy/villanelle/actions/runs/48843770777).

The public walk ran faster than checkpoint 105 in all 120 measured cases
containing multibyte text. Across 144 workload and code-placement cases, 142
came within 1.2× of a Rust decoder using the same direct shifts. The two
misses were three-byte text on EPYC 7763 (1.209×) and ASCII on one virtual
Apple M1 run (1.303×). Against Rust's `char_indices`, 136 of 144 met the same
target. The remaining cases were three- or four-byte text on EPYC 7763,
four-byte or random text on Neoverse V3, and two-byte text at one Intel
placement. The largest ratio was 1.312× on random Neoverse V3 text. [Commands,
toolchains and raw
observations](https://github.com/apology-is-policy/villanelle/tree/0386f86a20cb7fb146909e5a46857fa6a756ef04/experiments/text_step_shift_study).

### 16.176 Binary32 and binary64 across an ordinary C host, 11 December 2026

A C caller invokes a Rails control, which sends a binary64 and a binary32 to a
real extern, receives results of both widths and passes them to the published
`blend` control. An absent reply takes another path. The extern checks a
double one ULP beyond the binary32 representation of one, and returns a double
one ULP beyond four. A second call distinguishes two neighboring binary32
values too. The other public controls check the float ordering of signed zero,
subnormals, infinities and NaNs and the checked conversion of binary64 at both
signed 64-bit bounds.

Run `cargo test --test backend_c_floats`. Seven script expectations run
through both interpreters and all four compiled configurations. A separately
compiled C translation unit checks the real callback and public return slots
at both widths and optimization levels. A mutant narrowing the binary64 extern
argument to binary32 before widening it back fails the callback’s first
equality at native optimization level two. The validated client uses the
public C header.

The full twenty-campaign regression reproduced all twenty reports from
checkpoint 100 byte for byte. Section 3 of the review records the
allocation-site replay and the [complete
campaign](https://github.com/apology-is-policy/villanelle/actions/runs/48846372959).

### 16.177 The first natural run and its observable resource requests, 11 December 2026

The 31 reverse rows cost no heap allocations and never enter insertion. The
native scan on the original EPYC 9V74 was faster than the Rust scan. The 15
pair exchanges took about 25 ns against 19 ns. The complete candidate that
still enters the scheduler and appends the empty scratch took 44.76 and 46.69
ns across two link placements. The Rust sort with adjacent swaps took 35.84
and 37.56 ns. The block-insertion build took 36.97 and 37.28 ns.

A shortcut that omits an empty append can succeed when a capacity-limited
original exhausts on its 31 rows. Omitting a scheduler call removes a frame
refusal too. The version preserving these operations matched all 44 tested
outcomes and 32 allocator/comparator ledgers at both widths. Its time exceeded
the 1.2× threshold in both placements. Retain the public sorting source. Run
`python3 summarize.py` and `python3 verify_observations.py` in
`experiments/collections_review/powersort_native/reverse_run_study` for the
89,244 raw observations, both Rust comparisons and the resource records.

### 16.178 A generated capture beside an exclusive string operand, 11 December 2026

A generated lambda can read the length of one string while the callee holds an
exclusive loan of another. The generator chooses an available string or binds
a fresh string before the call. The original operands therefore admit both
loans. The existing `CaptureLent` mutation replaces that read with a read of
the exclusive operand. This exercises the language’s existing capture rule
[L3].

In the first 10,000 slice-five programs the earlier generator produced 333
programs containing lambdas. In 25 a call contained both a lambda and an
exclusive operand, but none produced the capture mutation. The revised
generator produced 18 such mutations in ten seeds. The checker refused all 18
at [L3]. On both target widths eight reached the dead loan in the sampled
executions. Ten had no stuck execution in that sample. One of the reached
calls is held by `cargo test --test generated_closure_loans`: the original
seed 5084 returns two owned rows with Boolean fields, and the changed body
reaches [X4 B1] at both widths. The entry’s third parameter is `usize`, and
the test supplies one below its maximum at each width.

The ten affected seeds ran 1,974 interpreter comparisons and 3,948 native
comparisons, with 6,930 recorded allocations. Across 7,013 mutants there were
zero findings. The forty-seed mutation report was byte-identical to checkpoint
110. With 10,000 seeds there were 1,600,275 runs (30 more) and 111,467 faults
(36 more). All 10,000 programs were accepted, with zero findings. The targeted
reports and their recorded digests are retained in [the
campaign](https://github.com/apology-is-policy/villanelle/actions/runs/48850172832).

### 16.179 Field diagnostics through the public settings server, 11 December 2026

The paper application specifies three distinct refusals of a decoded settings
edit. The public native server now receives those requests through its normal
HTTP entry and a real settings file. One string field gives “Expected exactly
two string fields: key and value”. Two fields with no key give “Missing key
field”. Two fields with no value give “Missing value field”. Each response has
status 400 and the UTF-8 plain-text media type. After each response, the
original Unicode file still has its exact byte sequence, including its
noncanonical spacing.

A valid edit sends the value before the key and changes the selected setting
to the empty string. The 200 response contains the specified JSON, and the
saved document keeps the unrelated Unicode setting. The focused run rebuilt
the application with a changed missing-value branch. That executable returned
“Missing key field” and the new check failed on the response body. Run the
existing native host smoke driver in the V2 suite to exercise these four
requests. [Public server and diagnostic
control](https://github.com/apology-is-policy/villanelle/actions/runs/48853080548)

### 16.180 Literal sharing, linker retention and native text clone costs, 11 December 2026

A private experiment lets each linked literal be collected independently. The
linker identifies immutable literal storage that the native clone can share. A
consumer that reads a single six-byte literal retained seven literal bytes on
all three tested links. A consumer reading only foreign data retained zero.
The first single-object experiment kept over four megabytes in the one-literal
workload.

The corrected experiment checks the ordinary C caller that includes the
literal terminator in its bounded view. That case needs an owned copy. An
earlier guard read beyond the original object there. The corrected build
passed the independent C runs, including the producer in a second module, and
the native campaigns for slices three and four compared 95,460 runs with zero
findings.

At 4,096 bytes the whole-literal median fell from 131 to 5.7 ns with GNU ld,
from 157 to 5.8 ns with LLD and from 430 to 4.0 ns with Apple ld. A prefix
needing copying cost more in all three pairs. On GNU ld its median went from
138 to 177 ns. The production compiler at this checkpoint still copies a
returned foreign borrow. Run `python3 compare.py` in
`experiments/collections_review/text_clone_study` for all three comparisons.
The archive has 336 paired medians with equal checksums and iteration counts
and the original size and retention rows.

### 16.181 Floating-point arguments to generated pure functions, 11 December 2026

A pure function can receive a generated float of either precision. A
float-returning function can return its parameter directly. The generator
checks the argument against the formal type when choosing a call and when
reasoning about its result. At an indirect call it uses the formal precision
as well. A first draft wrote a Boolean comparison for an f64 argument at seed
384. That program failed resolution.

Among the first 600 programs eleven had actual float arguments, seven f32
arguments and sixteen f64. The revised 100-mutant draw kept 94 original and
mutant pairs byte-identical. The six new explanations include the two unused
shared reborrows and the local boundary around an await at seed 12. There were
171,408 comparisons, with 1,504 differing observations, zero stuck accepted
mutants and zero search limits. All 93 ordinarily equivalent and seven
valid-but-different mutants have an explanation. The four targeted native
seeds produced 1,548 comparisons with zero findings. Seed 126’s generated f64
identity returned two different inputs. Negating the generated body failed
both expected results. [Targeted native
comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48855046178)

In the ten-thousand-seed run the checker accepted every program. The campaign
recorded 1,600,395 interpreter comparisons and zero findings. The forty-seed
mutation campaign tried 17,260 mutants. The targeted jobs recorded 1,548
compiled runs with zero findings. [Reports and recorded
digests](https://github.com/apology-is-policy/villanelle/actions/runs/48855257812)

### 16.182 Floats held in generated vectors, 11 December 2026

The ordinary generator can select f32 or f64 as the element type of a vector.
It constructs and uses these vectors through the same paths as other
elements. The new observations count resolved nonempty vectors. A vector type
in a signature or an empty literal contributes zero. Removing float element
selection makes the seeded generation test fail. Counting only the vector
type incorrectly counts the empty example. Seed 43 constructs nonempty
vectors of both precisions.

The 100-accepted-mutant draw retained 98 original and mutant pairs byte for
byte. Two survivors from seed 4 replaced two from other seeds. Moving a
length threshold from two to one gives the same answer for a vector that has
three elements. Reversing the second comparison in a conjunction preserves
its false guard because the first operand calls a function whose body is
always false. Each pair kept its complete end and trace in 960 further runs
at both widths with varied hosts, capacities and frame refusals. The fixed
draw made 170,304 comparisons, with 1,504 differing observations, no stuck
accepted mutant and no search limit. [Normal generator campaign and source
pairs](https://github.com/apology-is-policy/villanelle/actions/runs/48854888780)

In the ten-thousand-seed run the checker accepted every program. The campaign
recorded 1,599,891 interpreter comparisons and zero findings. The forty-seed
mutation campaign tried 17,296 mutants. The targeted jobs recorded 3,996
compiled runs with zero findings. [Reports and recorded
digests](https://github.com/apology-is-policy/villanelle/actions/runs/48854888780)

The previous audit unit test expected the first two mutations of a generated
seed to include a rejection followed by an acceptance. After its vector
changed, it counted zero rejections and failed before reaching the injected
failure. The revised test feeds the ordinary sampler two real mutations of a
short control. The first breaks a proof. The second changes the return from
three to four. It checks the refused and retained sources and both
internal-error diagnostics. The production drawing order is unchanged.
Counting a checker defect as a rejection made the replacement test fail with
one rejected instead of zero. [Focused diagnostic test and removed-fix
case](https://github.com/apology-is-policy/villanelle/actions/runs/48858919092)

### 16.183 A typed read-only direction in the native merge, 11 December 2026

An experiment selects a private merge only when the sealed comparator reads a
shared receiver’s single Boolean field and ordinary integer row fields. On
4,096 random descending rows the copied-direction build took 0.885 to 0.933
times the ordinary program on three EPYC 9V74 runners in six link placements.
On an EPYC 9V45 it took 1.021 to 1.063 times the ordinary program. A
split-loop candidate also moved in opposite directions across those
processors. Retain the ordinary lowering.

The three native modes and the same-algorithm Rust code agreed on the complete
ordered sequence of 64,769 comparisons, 108,145 row writes, three allocation
requests of 65,728 bytes in total and two frees. The C caller also observed
comparator identity in a case excluded from specialization. The archive
verifies the raw evidence of each CPU, 25 ordered-pair streams, ten
physical-work counters and the C qualification records. Its README gives the
commands to reproduce the 144 medians, whose output has SHA-256
`b64fec6659559d983434f6654eebdd9217273e60f30cf562c1aa14afae4872d1`.
[Archive](../../experiments/collections_review/merge_rule_eligibility/README.md)
and [compiler source and ordinary
callers](https://github.com/apology-is-policy/villanelle/tree/4e4e7ee7a162b3a7d23f20280808e4464512b69b/experiments/collections_review/merge_rule_eligibility)

### 16.184 Relative search positions and borrowed row identities, 11 December 2026

A consumer of the ordinary ordered-search library lends an interior slice to
`lower_bound`, `upper_bound` and `first_equal`. A returned index is relative to
that slice. The returned row has the address of the matching row in the
backing buffer. The native C caller in `tests/native_borrow_contract.rs`
compares both, computed independently, for all 21 valid half-open windows of
five owning rows, six probes and two directions. At two target widths and two
optimization levels this gives 1,008 calls.

For keys 2, 2, 2, 5 and 8, the window from 1 to 4 contains two leading equal
keys. Searching for 2 returns lower bound 0, upper bound 2 and a borrow of the
backing row at index 1. The key 3 inserts at position 2. At the empty window
at the end, every position is zero. Both interpreters run these three cases.
A native mutant that kept the length of a range but dropped its offset
(`PlaceStep::Range` in `codegen.rs` storing the container's data pointer)
returned a different row pointer, and the C caller failed its row-address
assertion at the first width and optimization level. [Public window
comparison and offset
mutant](https://github.com/apology-is-policy/villanelle/actions/runs/48855767379)

### 16.185 Borrowing floating-point places in generated programs, 11 December 2026

A separate random draw can choose a live standalone float when binding a
shared or exclusive loan. Ordinary place selection continues to include
vector projections, and a draw that selects no float root keeps the earlier
list and position. The generator observes a borrow only when resolution gives
its place a float precision. Over 10,000 programs the counts for shared f32,
shared f64, exclusive f32 and exclusive f64 were 143, 308, 10 and 26. Before
standalone selection, the counts were 4, 13, 1 and 4. Seeds 156, 43, 821 and
337 hold the four constructs in the harness; a generator that never lends a
float root fails it at seed 156.

Seed 83 reads a borrowed f64 in the expression that computes the first
element of its returned vector. Negating the read changes the sign of the
returned subnormal number. Seed 78,764 assigns through its exclusive loan
after an earlier host cancellation. Redirecting the write to the owner
instead invalidates the subsequent reborrow. The checker refuses the changed
program by [L3]. The oracle encounters [X4] at [B1] after the same two host
events, on both word widths.

The full draw of one hundred accepted mutants from the first forty programs
retained every source file, mutant file and observation from the vector
checkpoint. It made 170,304 comparisons, with 1,504 differing observations,
zero stuck accepted mutants and zero search limits. [Source pairs and
observations](https://github.com/apology-is-policy/villanelle/actions/runs/48858659760)

### 16.186 Distinct-slot transfers in a short descending run, 11 December 2026

The public sort of 31 reverse-ordered owning rows compares 30 adjacent pairs
and exchanges 15 distinct pairs without allocating. The whole-row copy
version shortened the reversal itself in both link placements on the
original EPYC 9V74. The complete sort took 43.29 and 46.47 ns, against 45.38
and 44.71 ns for ordinary code. Its ratios to matched Rust were 1.195 and
1.322, against 1.253 and 1.272 for ordinary code. Using the loop distance to
remove the redundant equality check gave ratios of 1.232 and 1.272. Retain
the ordinary lowering. The Phase 5 time exit remains open.

The public exchange qualification compared 29,580 calls, including equal
indices and bounds misses. Four native alternatives retained owner
comparisons and storage counts in five complete-sort workloads. The
experimental LLVM did not repeat the cancellation campaign. The archive
verifies 225 raw files and reproduces 800 timing medians from eight workers;
the replay has SHA-256
`d6586ed86d03170d156f5a9fb0d874eed5bb2666b9d735103b0051474d7e3243`.
[Archive](../../experiments/collections_review/reverse_swap_movement/README.md)
and [full study and build
commands](https://github.com/apology-is-policy/villanelle/tree/b5bed9b305078f017464d8b9d10a0d939f67bd08/experiments/collections_review/reverse_swap_movement)

### 16.187 Sorting and searching by the total order of floats, 12 December 2026

`tests/library_float_order.rs` sorts 64 owning rows through the ordinary
`ordering.sort` and queries them with `lower_bound`, `upper_bound` and
`first_equal` of `ordered_search`, under a comparator that decides with
`Δ total_order` on an `f64` or an `f32` field. The keys are −∞, −3, −0, +0,
1.5, 8, +∞ and NaN, eight rows each, in two runs, and the two columns put
different owners in each class. The expected sorted vector, the bounds, the
first index and the name of its owner are computed independently in Rust as
a stable sort by the rank of the key in the specified total order. Eighteen
queries (eight keys and one absent key at each precision) run in both
interpreters and in compiled code at both widths and optimization levels.

Three comparator mutants fail the test: deciding on the other column,
reversing the `f32` comparison, and answering `equal` where the `f64` keys
compare equal by `=`, which puts +0 rows beside −0 rows and breaks the
order of the sorted vector. [Hosted
run](https://github.com/apology-is-policy/villanelle/actions/runs/48860102634)

### 16.188 Float values in generated maps, 12 December 2026

The generator of slice 5 can give a map float values of either precision.
The draw comes from a source of its own, after the key and the ordinary value
type, so a map that is not chosen leaves every other choice of its program as
it was. A fresh, empty float-valued map that a binding or an exit takes is
sometimes given one entry first: a literal key and a generated float, by
`insert` through an exclusive borrow, with both outcomes rejoining. The
coverage counts an `insert` whose value is a float, not a declared type, a
lookup or an empty map. Over 10,000 programs, 82 insert an f32 value (94
sites) and 180 an f64 value (228 sites). Seeds 114 and 129 hold the two
constructs in the breadth harness. Four generated controls (seeds 1329,
1711, 2195 and 2797) return a map holding the inserted row, among them −0.0
and NaN, and agree in both interpreters and in compiled code at both widths
and optimization levels. A generator that never chooses a float value type,
and one that never fills the fresh map, each fail that test.

The draft (Astra's) moved three fixed witnesses: seed 83 no longer lends a
float, and seed 78,764's run took another path, as did the coverage of
`borrow-f64-shared` at seed 43. A scan of seeds 1 to 120,000 for each
witness's property chose seed 5544 for the exclusive loan (redirecting the
write `r2 ← f32(7 ÷ 7)` to the owner is refused at [L3] and stuck at [B1] at
the reborrow) and seed 45950 for the shared one (`c2` ends
`miss {7, 5.0e-324 − 0.1 ÷ r7}`, −1.0, and 1.0 with the read negated, both
derived by hand); seed 63 now holds `borrow-f64-shared`. The 100-mutant
audit draw of slice 5 is byte-identical before and after.

The 10,000-seed campaign first recorded a checker timeout at seed 1861
(RC52, review section 5), closed in the preceding checkpoint. With it, all
twenty campaigns exit zero with no finding; the checker accepted all 10,000
programs of slice 5 over 1,598,661 runs, the mutant campaign of the first 40
programs is unchanged (17,296 mutants), and the eighteen reports of slices 1
to 4 are byte-identical to those of checkpoint 120. [Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49016625849)

### 16.189 Float fields of generated structs and variants, 12 December 2026

The generator of slice 5 can give a declared struct or a variant constructor
fields of either float precision. One program in two of those that use floats
may have them, and each integer field of such a program becomes a float with
chance one in three. Both draws come from sources of their own, so a field
that stays an integer leaves every other choice of its program as it was. A
type with a float field does not compare ([C1], `comparable`), so no
generated equality or map key reaches one. The coverage counts a struct or
variant value built with a float item, as `float-field-f32` and
`float-field-f64`. Over 10,000 programs, 235 build an f32 field (671 sites)
and 403 an f64 field (1,274 sites); 7,912 of the first 200,000 programs
change. Both constructs are reached within the first 63 seeds of the breadth
harness and among the seeds that the checker test accepts. A generator that
never chooses a float field fails both tests.

The change moved fixed witnesses, each re-chosen by a scan for its property:
the shared float loan of `generated_float_borrows` is now seed 74,244 (`g2(1)`
ends `right {r4}`, 1.0, and −1.0 with the read negated); the two map rows of
`generated_float_maps` are now seeds 9053 (`g0(−0.0, −55, "key")` gives the row
5 ↦ −0.0) and 14,798 (`g0(38, NaN, 255)` gives 5 ↦ NaN); the harness takes the
first function given by name from seed 128 and `borrow-f64-shared` from seed
12, and the interpolation test reads a constant of seed 14. The 100-mutant
audit of slice 5 was redrawn: fifteen pairs left and fifteen from the changed
seeds 12, 23 and 26 replaced them, each explained as ordinarily equivalent
(`v2/tests/audit/slice5.txt`).

### 16.190 Floats in generated closures, 12 December 2026

A function type that the generator of slice 5 writes for a callable
parameter took and gave only integers and Booleans; a float reached one only
when a free pure function with a float parameter was given by name (10 of
10,000 programs). In a program with closures and floats, two function types
in three are now drawn from a source of their own: each parameter a float of
either precision one time in two, the result a float two times in three, and
the result a float wherever no parameter is. A lambda there may capture a
float name as it captures an integer, lent shared for the call ([W15]). A
program without floats draws nothing more, so its closures are those they
were. The coverage counts a control parameter of a function type with a
float (`callable-float`) and a lambda that captures a float
(`lambda-capture-float`, a capture lent as `&f32` or `&f64`). Over 10,000
programs, 106 have the first (124 sites) and 12 the second (20 sites); 2,009
of the first 200,000 programs change, none among the first forty, so the
audit draw of slice 5 is unchanged. Seed 1951 holds both in the breadth
harness and among the seeds the checker test accepts; a generator that
writes no float function type, and one that captures no float, each fail
both tests.

No conformance file had a float function type, so compiled code had never
run one. `tests/closures/float_callable.core` gives a function of type
`(f64, f32) → f64` by name and two lambdas, one capturing an `f64` and one an
`f32` and giving an `f32`. The checker accepts it (20 certificates), and its
eight runs agree in the oracle, the erased semantics and compiled code at
both widths, `-O0` and `-O2`. Among them are −0.0, NaN from ∞ − ∞, the
product 3 × 0.1 in `f32` (exactly 0.30000000447, which rounds to the `f32`
nearest 0.3), and −128 × `f32.max`, which overflows to −∞. A lambda of the
other precision is refused by [C1], and a function whose parameter has the
other precision by [W14].

The change moved one witness of section 16.188: seed 1329's `c3` now passes
a lambda to a control that needs host answers, so its scripted run is not
compared. Seed 37,143 replaces it: `c0(0, 0)` inserts
`f32(0.5 * (16777217.0 * 16777217.0))`, whose literals are read at `f32`
(16777217 rounds to 2^24), so the row holds 2^47, printed
`140737490000000.0`.

### 16.191 Float conditionals in generated programs, 12 December 2026

The generator of slice 5 wrote the conditional `? c → a │ b` at integer
types only (section 16.50), and no conformance file had a float one. In one
program in two of those with conditionals and floats, a float expression of
either precision is now a conditional one time in six where it is not an
atom, drawn from a source of its own. Its condition is drawn as any
condition, and each branch as a float expression on the history that the
condition chooses it on, as an integer conditional's is. What the generator
knows of its type is [C1]'s: the float type of a typed branch, which a
literal branch takes, with branches of two float types refused, and the
condition and each branch evaluated with their obligations ([P7]). A unit
test holds each of these, and each of three mutants of it fails: the
conditional untyped, two precisions accepted, and no conditional ever
written (the last also fails both phase-five harness tests). The coverage
counts `float-conditional-f32` and `float-conditional-f64`. Over 10,000
programs, 89 write the first (186 sites) and 127 the second (365 sites).
2,839 of the first 200,000 programs change, none among the first forty, so
the audit draw is unchanged. Seed 59 holds both in the breadth harness and
among the seeds that the checker test accepts. The checker accepts all of
the first 1,500 programs of the slice, over 242,592 runs, with no finding.

`tests/slice1/checked_float_cond.core` is accepted whole (22 certificates),
and its thirteen runs agree in the oracle, the erased semantics and compiled
code at both widths, `-O0` and `-O2`. They cover:

- a literal branch of `f32`, with −0.0 and NaN failing `x < 0.0`;
- an index read only under its condition;
- a NaN that makes `a > b` false, so the second branch is chosen;
- an `f64` conditional converted to `f32`, with 1.0e300 and its negation
  rounding to ±∞.

`reject-c1-cond-float-types.core` refuses branches of `f32` and `f64` by
[C1].

The change moved the shared float loan of section 16.189: seed 74,244 now
writes a float conditional. Seed 94,319 replaces it. It destructures
`v27 := f32(1.0e-45 ÷ 1.0)` from a struct with a float field, and its
literals are read at `f32`, so `v27` is the least subnormal, 2^-149. The
control lends `v27` as `r30 : &f32`, and `g0()` ends `none {r30}`: 1e-45,
and −1e-45 with the read negated.

### 16.192 Slices of float vectors in generated programs, 12 December 2026

The generator of slice 5 wrote slices of float vectors only by chance, and
never read one. A new coverage count shows it: over 10,000 programs, 2 sliced
an `f32` vector and 4 an `f64` one. All six slices were empty, because a
float vector seldom has a known length where a slice is drawn: of 558 slice
sites, 8 had a float vector to choose, and 7 of those had length 0.

In one program in two of those with slices and floats, a step now binds a
fresh vector of one to four floats of either precision, slices it within its
length, and, where the slice is not empty, reads one of its elements at a
literal index below the slice's length (`x : τ := r[i]`, proved by [P5] from
[A3]). Every choice comes from a source of its own. Over 10,000 programs, 31
now slice an `f32` vector (38 sites) and 64 an `f64` one (78 sites). Of the 81
programs whose text slices a named float vector, 34 read an element through
the slice; before the change it was 2. 1,525 of the first 200,000 programs
change and none among the first forty, so the audit draw is unchanged; no
fixed witness moved. The checker accepts all of the first 2,000 programs,
over 322,848 runs, with no finding.

A unit test draws the step on 64 seeds and checks the vector, the range and
the index. It also runs each draw as a program the checker accepts, whose
element and length agree with the vector's item evaluated alone. It fails:

- when the index is one too high, by the checker's own [P5] refusal with its
  assertion removed;
- when no element is read.

Seed 6251 reads through a slice of each precision and holds `slice-f32` and
`slice-f64` in the breadth harness and in the checker test. A generator
without the step fails both tests.

`tests/slices/float_slices.core` takes ranges of `f64` and `f32` vectors,
reads an element directly and through a function, sums and clones a slice,
doubles an `f32` element, and takes an empty slice. It is accepted whole
(25 certificates), and its seven runs agree in the oracle, the erased
semantics and compiled code at both widths, `-O0` and `-O2`. Among them are
−0.0 kept by a clone, NaN from ∞ − ∞, and an `f32` doubling that overflows
to ∞.

### 16.193 Views of floats in generated programs, 12 December 2026

The view `read_window` that the generator of slice 5 declares had fields that
borrow an integer of the palette, and no test anywhere had a view with a
float field. In one program in two of those with floats and a view, the
view's fields now borrow floats of one precision, `&f64` two times in three
and `&f32` otherwise, drawn from a source of their own. A float view is
built from float places that may be lent in its mode ([L3]). Where there is
none, the step first binds one, writable where the view lends exclusively.
The read of a field then gives a name of that float.

The coverage counts a read of a view field of each float type
(`view-field-f32`, `view-field-f64`). Over 10,000 programs, 34 read the
first (51 sites) and 46 the second (70 sites). Without the fresh source, 9
and 11 programs did.

1,753 of the first 200,000 programs change. None is among the first forty,
so the audit draw is unchanged, and no fixed witness moved. The checker
accepts all of the first 2,000 programs, over 322,896 runs, with no finding.
Seeds 527 and 375 hold the constructs in the breadth harness and in the
checker test, and a generator that never draws a float view fails both.

A unit test draws the step on 64 seeds of both precisions and both modes, in
all four shapes of the view. It checks:

- each field's declared borrow of the float;
- the read, which gives −0.0, NaN or the fresh source's value, as a program
  that the checker accepts and the oracle runs;
- a write to the source before the read, refused by [L3] where the run is
  stuck at [B1].

It fails three mutants:

- fields declared over the integer;
- a fresh source that is never writable, which an exclusive view cannot
  borrow;
- no fresh source.

`tests/slice3/checked_float_views.core` has a shared view of two `&f64`
fields, read through a function and copied, and an exclusive view of `&~f32`
written through. It is accepted whole (21 certificates), and its eight runs
agree in the oracle, the erased semantics and compiled code at both widths,
`-O0` and `-O2`. Among them are −0.0, NaN from ∞ − ∞, an `f32` written as
3e38 × 10 that overflows to ∞, and `f32(0.1)`. A write to the owner while
the exclusive view is still read is stuck at [B1] and refused by [L3]
(`stuck_and_rejected`).

### 16.194 Boxed trees with float leaves in generated programs, 12 December 2026

The recursive variant `branching` that the generator of slice 5 declares
held an integer of the palette in its leaves, and no test had a recursive
variant with float leaves. In one program in four of those with floats and
a tree, its leaves now hold a float: `f64` two times in three, `f32`
otherwise, drawn from a source of its own. The values built for it are float
expressions, and the leaf that `read_leaf` gives back is a name of that
float, of which nothing is known.

The coverage counts a recursive variant with a float field
(`boxed-float-leaf-f32`, `boxed-float-leaf-f64`). Over 10,000 programs, 64
have the first and 152 the second. A draw of one in two changed 8,400 of the
first 200,000 programs, seed 26 of the audit among them; one in four changes
4,308 and none among the first forty, so the audit draw is unchanged. Eight
fixed witnesses are among the changed programs: seeds 63, 69, 337, 527,
2195, 6251, 37,143 and 94,319, each with float leaves in its tree and the
rest of its text as it was. Each test that names them, and each witness's
own check in the breadth harness, still holds. The checker accepts all of
the first 2,000 programs, over 322,836 runs, with no finding.

The test that gives each generated tree reader two-level trees now gives a
tree of float leaves float values, and it asserts that an `f64` tree occurs
among seeds 1 to 64 (seed 63). Seed 72 holds `boxed-float-leaf-f32` in the
breadth harness and in the checker test, with seed 63 for `f64`. A generator
that never draws float leaves fails all three tests.

`tests/slice2/checked_float_tree.core` sums a tree of `f64` leaves by
recursion in its two groupings, reads its first leaf, and reads an `f32`
leaf two boxes down. The sum `0.1 + (0.2 + 0.3)` is 0.6, and
`(0.1 + 0.2) + 0.3` is 0.6000000000000001. The sum
`1e308 + (1e308 − 1e308)` is 1e308, and `(1e308 + 1e308) − 1e308` is ∞. The
file is accepted whole (47 certificates). Its five runs agree in the oracle
and the erased semantics, as their directives say, and compiled code ends
each as the oracle does at both widths, `-O0` and `-O2`, with no allocation
left live. The two tests that walk the checked files of `tests/slice2` take
it in with their counts brought up to date, each derived before it was run:

- runs rise from 320 to 325 at one level, and from 640 to 650 at both, with
  no new leak (58), since the file holds no string;
- it is a control case of the string-release mutation, as the RO21 fixture
  is;
- it makes 80 allocations at each level: the sixteen boxes of its four
  trees (5, 5, 3 and 3) in each of five runs.

### 16.195 Floats in generated choosers, 13 December 2026

A chooser, the control that the generator of slice 5 writes for parameters
of a control type, took only integers and Booleans and gave only integers
(the gap recorded at checkpoint 130). In a program with float closures
(section 16.190), each parameter and each payload field of a chooser is now
a float one time in three, `f64` two times in three and `f32` otherwise. The
draws come from a source of their own, so every other choice of the chooser
is as it was. A chooser's tests may compare its float parameters, as any
condition may, and it gives a float payload as a float expression. When the
type of a callable parameter is drawn, a chooser with a float is taken one
time in three, from the same source, before the float function types of
section 16.190 are drawn.

`chooser-float` counts a control parameter of a control type with a float
among its parameters or payload fields. `callable-float` now counts function
types only, which is all it counted before. Over 10,000 programs, 57 have a
float chooser type (58 sites). Function types with a float fell from 106 to
63 programs, and lambdas that capture a float from 12 to 7. 4,800 of the
first 200,000 programs change, and none is among the first forty, so the
audit draw is unchanged. The checker accepts all of the first 2,000
programs, over 322,908 runs, with no finding.

Seed 1879 holds `chooser-float` in the breadth harness and in the checker
test. Its chooser `j1(p0 : f64, p1 : i32)` gives an `f32` or an `f64`, and a
control decides on it as `Δ p0(f64(…), 6)`. A generator whose choosers take
no float fails both tests.

The change moved two witnesses. Seed 1951 no longer captures a float, and
seed 745 takes `callable-float` and `lambda-capture-float` in its place;
1951 stays among the checker seeds. Seed 37,143 no longer returns its map
row, and seed 63,931 replaces it. That program is unchanged since checkpoint
125, and `g0(2, 0, 2147483635)` inserts `f32(3.0e38)` under `""`, read at
`f32` and printed `3e38`. Seeds 59, 63, 375 and 527 also changed, and each
of their tests still holds.

`tests/closures/float_callable.core` gains a chooser `(f64) ■ { below
{r : f32} │ at_least }` given by name and decided on, for 12 runs and 31
certificates. It compiles at both widths, `-O0` and `-O2`, and agrees with
the oracle: −0.75 gives 1.5, −1.0e300 gives an `f32` that overflows to ∞,
and −0.0 and NaN are not below zero. A control of the other float precision,
given for the control type, is refused by [W14].

### 16.196 Floats across tasks and named boundaries, 13 December 2026

The known gaps of checkpoint 130 said that no survey of the generator's
forms had been made. Part of one has been made now: the forms of slice 4,
and the named boundaries. `tasks.rs`, `faults.rs` and `recursion.rs` never
name a float. They do not need to, because an async control, a host async
control and a named boundary draw their parameters and payload fields
through `value_type`, which gives a float one time in six in a program with
floats. An async control keeps a float, since a float is of the kind `copy`
and so [TK4] admits it. No test held this, and the coverage map did not
name it.

Three constructs now name it:
- `await-float` counts an `await`, `run` or `await next` whose callee takes
  a float, or whose arm binds a float payload field.
- `spawn-float` counts a `spawn` given a float argument.
- `supervise-float` counts the supervision of a named boundary given a
  float argument.

The generator is unchanged, so no program changes. Over the first 10,000
programs of slice 5, 1,261 have a float. Of those:

| Construct | Programs | Sites |
| --- | ---: | ---: |
| `await-float` | 730 | 1,991 |
| `spawn-float` | 101 | 201 |
| `supervise-float` | 44 | 62 |

A scan of the declarations of the same programs, outside the suite, finds
549 defined async controls with a float parameter, 572 with a float payload
field, 700 host async controls with a float in their signature and 184 named
boundaries with a float parameter.

Seed 4 awaits a float and seed 59 supervises `w0(…, f64(8 - 2))`; both are
among the first 63 programs that the breadth harness runs. Seed 337 spawns
`g0(f64(p0))` into a set of `async control g0(p1 : f64)`; it joins the
harness's witnesses. All three seeds are already checker seeds, so the
accepted count stays 41. Dropping any one of the three hits from
`Coverage::tasks_with_floats` fails both harness tests.

The rest of the survey was not made: loop parameters, recursive arguments
and fault messages are not classified by type. Two forms keep floats out by
the specification, not by a gap: text interpolation takes only strings and
integers (`$text_join`, `tests/rails_interpolation.rs`), and [C1] keeps
floats out of map keys and compared types.

### 16.197 Floats in loops and recursive calls, 13 December 2026

This finishes the survey of section 16.196. A loop draws its parameters and
the payloads it leaves with through the same types as the body around it,
and a recursive call (section 16.33) forwards every parameter of its
control. So a loop or a recursive call carries a float wherever the program
has one in scope. Two constructs now hold it:
- `loop-float` counts a loop that starts with a float or leaves with one.
- `recursive-float` counts a recursive call that forwards a float.

Over the first 10,000 programs of slice 5:

| Construct | Programs | Sites |
| --- | ---: | ---: |
| `loop-float` | 399 | 521 |
| `recursive-float` | 118 | 126 |

A scan of the resolved programs outside the suite gives the same 118, and
250 loops that start with a float and 254 that leave with one, whose union
is the 399. Seed 26 leaves a loop with `high {0.5 * 100.0 + 1.0e300 ÷ 0.5,
v34}` and is among the first 63 programs of the breadth harness. Seed 375
forwards `p0 : f32` in `Δ c1(p0, depth19 - 1)` and joins the harness's
witnesses. Seeds 59 and 69 hold `loop-float` and seed 375 holds
`recursive-float` in the checker test. All three are checker seeds already,
so the accepted count stays 41. Dropping either hit fails both harness
tests. The generator is unchanged.

A fault message is a string ([E-Fault]; `resolve` builds it at `string`), so
it is not a gap either. Together with sections 16.181 to 16.196, the forms
that the coverage map names for floats are functions, vectors, maps,
fields, borrows, closures, choosers, conditionals, slices, views, boxed
leaves, tasks, named boundaries, loops and recursive calls. Resources and
captured outcomes were left unclassified here; section 16.199 classifies
them.

### 16.199 Floats in captured outcomes, 13 December 2026

The last forms that section 16.197 left unclassified are resources and
captured outcomes. A resource holds no float: it is a handle of the host,
`extern resource R`, whose value `res(r)` has no fields ([E-Resource]). A
captured outcome carries the payload of the operation it captured, so it
carries a float where that operation gives one.

`capture-float` now counts a capture whose outcome type has a float payload
field. Over the first 10,000 programs of slice 5 it has 165 programs and 211
sites. No seed among the first 63 programs, and none of the checker seeds,
had one. Seed 130 joins both. Its contingent host control
`e1(p0 : [i16]) ■ { some {r0 : f64, r1 : string} }` is captured as
`v7 := capture e1([])` and decided as `Δ outcome(v7) ▸ some {v8, v9}`, which
binds the float. The checker accepts the program, so the accepted count of
the checker test becomes 42. The same program's capture of `c0`, which
takes `f32` arguments but gives `stop {}`, does not count. Dropping the hit
fails both harness tests. The generator is unchanged.

With this, every form that the generator writes is classified: each one
that can hold a float is named in the coverage map and held by a witness,
and text interpolation, map keys, compared types, fault messages and
resources hold none by the specification.

### 16.198 The stack checked on calls within a cycle, 13 December 2026

Review finding RB30: compiled code took every frame from the stack of its
thread and asked nothing. A recursion deeper than that stack ended the
process on `SIGSEGV`, where [E-Call] and [E-Exhaust] end the run
`exhausted`. By the author's choice of 13 December 2026, compiled code now
checks the stack on a call within a cycle of the call graph, and nowhere
else:
- `codegen::units_in_cycles` gives the units on a cycle (functions, which
  [W5] keeps off every cycle, defined controls and named boundaries).
- A decision, capture, `run`, `await`, `spawn` or supervision, written in a
  unit on a cycle and naming a unit on a cycle, calls
  `@vn2_stack_check` once its operands are evaluated and before the
  callee starts: the place where the instrumented profile asks for a frame
  (section 16.28). A contingency, which names no boundary, counts as on a
  cycle wherever the program has one.
- `@vn2_stack_check` compares the address of the calling frame
  (`llvm.frameaddress`) with a thread-local limit, and ends the run on
  `@vn2_exhaust` below it. In a program that is the trap that every
  refusal ends on (RB17); in the native harness it ends the run
  `exhausted` and goes on with the next.
- The first `vn2_call_*` entry on a thread, or the harness's `main`, calls
  `@vn2_stack_enter`. It asks the system for the bounds of the thread's
  stack (Darwin: `pthread_get_stackaddr_np` and `pthread_get_stacksize_np`;
  Linux: `pthread_getattr_np` and `pthread_attr_getstack`) and records the
  lowest address plus a reserve. The reserve is an eighth of the stack, at
  least 64 KiB and at most half. It is meant for what runs below a check:
  chains of calls without a cycle, and the host's controls. It is a fixed
  share, not computed from the frames of those chains.
- Where the bounds cannot be had, the limit stays 0 and no check fails. The
  module names no target, so it is compiled for the system the compiler
  runs on, and the system is chosen when the module is written. A program
  without a cycle has no limit and no check, and its code is as before.

`v2/tests/native_stack.rs` holds it with three tests:
- `the_units_on_a_cycle_are_those_that_reach_themselves_rb30` is the
  analysis (review section 7).
- `only_a_call_within_a_cycle_checks_the_stack_rb30` requires exactly one
  check in each body of a unit on a cycle of `cycles.core` (nine bodies at
  both widths), none in an entry into a cycle or a unit that a cycle calls,
  and neither check nor limit in a program without a cycle.
- `a_recursion_past_the_stack_of_a_thread_ends_exhausted_rb30` builds
  `deep.core` with the C host `host.c` at both widths, `-O0` and `-O2`.
  Depth 1,000 returns `counted {7}` on the main thread and on a thread with
  a stack of 512 KiB. Depth 10⁹ on either ends on the trap (`SIGTRAP` or
  `SIGILL`). The thread enters after the main thread has recorded its own
  limit.

Five mutants each fail at least one of these tests:
- the check left out;
- no `@vn2_stack_enter` at the C entry;
- a limit shared by all threads;
- the caller's place on a cycle ignored;
- no reserve.

On the Apple M2 of RB30, with the 8,176 KB stack of its main thread, the
deepest `down` that returns is about 91,240 frames at `-O0` and 152,214 at
`-O2`, against 130,211 and 173,717 with no check. The difference is the
reserve, and at `-O0` the frame pointer that the check asks for. Past it
the process ends with status 133 at both levels.

The first form of the check read the limit from the thread-local variable at
every check. On Darwin that is a call through the variable's descriptor, and
it made a tree recursion 1.23 times slower at `-O2`. Since the same day, a
synchronous defined control on a cycle, written as a unit and not as the
native merge, takes the limit as its last argument (`i64 %vn2_limit`). It
checks against that argument with `@vn2_stack_check_at` and passes it to the
controls of its cycle. A caller off the cycle, a C entry and the harness's
`main` read the thread's limit once for the call. Async controls, members
and named boundaries keep the thread-local check: they already take their
scheduler as the last argument, and they run as frames of the scheduler.
`only_a_call_within_a_cycle_checks_the_stack_rb30` counts five checks
against an argument and four against the thread in `cycles.core`. It
requires the argument of each synchronous control on a cycle, and of no
other control. Three more mutants fail the tests: the argument ignored, and
0 passed by a caller or by the C entry.

`python3 -B experiments/stack_check/measure.py VN2` measures the cost. It
compiles the module of `kernels.core` with the check, and without the check,
the entry and the argument. Both run in the same C loop (`bench.c`), beside
the same recursion in Rust (`fib.rs`, `-C opt-level=3`, rustc 1.97.1).
Results: Apple M2, Apple clang 21.0.0, medians of 11 alternating trials,
nanoseconds a call, equal checksums.

| Kernel | `-O0` with | `-O0` without | `-O2` with | `-O2` without | Rust |
| --- | ---: | ---: | ---: | ---: | ---: |
| `down`, 10,001 deep | 9.402 | 8.219 | 6.018 | 6.032 | 6.069 |
| `fib(27)` | 3.065 | 2.755 | 1.268 | 1.271 | 1.265 |

At `-O2` the check costs nothing that these runs can tell apart, and the
recursion is as fast as Rust's. At `-O0` it costs 14% and 11%: the call of
`llvm.frameaddress` and the frame pointer it keeps. Not measured: x86-64,
Linux, and async recursion, which keeps the thread-local check.

### 16.200 The select in the core, 13 December 2026

The author chose on 13 December a second value-position choice beside the
conditional: the select `‽ c → a │ b`, with the word `!?`. It evaluates
`c`, then `a`, then `b`, and its value is `a` where `c` holds and `b`
otherwise ([E-Select]). Its type is `copy` ([C1]), so evaluating the
branch it does not choose consumes nothing. Because both branches are
evaluated, compiled code computes both and chooses with LLVM's `select`,
marked `!unpredictable`. The mark asks the x86 pass that turns a `cmov`
into a jump to leave it, which is the gap of section 16.81. It is a hint:
no promise of code without a branch or of constant time is made.

`typed::Choice` tells the two choices apart in `Expr::Cond`, so every site
that handles a conditional handles the select. The oracle and the erased
interpreter evaluate both branches, the oracle counting `E-Select`; a
formula reads a select as the conditional ([E-Formula], [I14]), since its
terms have values whichever is chosen. The checker owes the obligations of
both branches under the guard of the select itself ([P7]), where those of a
conditional's branch are owed under its condition. `resolve` refuses with
[C1] a select whose type is not `copy`.

Tests:

- `v2/tests/slice1/e-select.core`: 25 runs, the order of the branches
  (`ordered(300, 3)` is stuck by [E-Convert] in the branch the condition
  does not choose, `ordered(7, 0)` by [E-Arith] in the second), chains with
  `?`, a function body and a formula. `E-Select` joins the rules that
  `slice_one_conforms` asks for.
- `v2/tests/slice1/checked_select.core`: 23 runs the checker accepts whole,
  run in compiled code at both widths, -O0 and -O2, by
  `selects_run_in_compiled_code_as_in_the_oracle_e_select`
  (`v2/tests/backend.rs`), which also counts at least ten marked selects in
  its IR. The 19 runs of `e-select.core` that end run there too.
- `v2/tests/slice1/reject-c1-select-not-copy.core`: a select of `string`.
- `a_select_owes_both_branches_wherever_it_is_evaluated_e_select_p7`
  (`v2/tests/checker.rs`): three accepted and four refused programs,
  each run in the oracle, with `‽ b ≠ 0 → a ÷ b │ 0` stuck and refused.

Mutants, each run against these tests:

| Mutant | Caught by |
| --- | --- |
| the oracle evaluates a select in a statement as a conditional | the checker test: `share(9, 0)` ends |
| the oracle evaluates a select in a function body as a conditional | the checker test: `portioned(9, 0)` ends |
| the checker owes a branch under its condition | the checker test: `share` is accepted |
| `resolve` admits a select that is not `copy` | `slice_one_conforms`: the `string` select is accepted |
| compiled code drops `!unpredictable` | the backend test: no marked select |

The erased interpreter evaluating a select as a conditional is an
equivalent mutant on what is compared: it runs only where the oracle's run
ends, and there both branches end and have no effects.

### 16.201 The select in Rails, 13 December 2026

The Rails reader takes `‽` and its word `!?` as one token (surface, [G8]).
`!?` was free: `!` is the word for `¬`, and `¬ ?` without brackets reads in
no program. The core text takes `!?` too, as it takes `=>` for `→`. Where
the reader takes a conditional it takes a select, a field of a constructor
included, whose arrow and bar belong to the select. The formatter writes
`‽`. A line that begins with `‽` or `!?` is refused as no statement, and a
select in an unbracketed operand as no expression ([G8]); a select of
`string` is refused by [C1] in the core.

Tests: `v2/tests/slice1_surface/selects.rails` (11 runs; in canonical form,
accepted by the checker with the other Rails files, and run in compiled code
by `selects_run_in_compiled_code_as_in_the_oracle_e_select`), and
`g8_a_select_reads_in_glyph_and_word_form_where_a_value_stands`
(`v2/tests/surface.rs`). Mutants: dropping the reader's `!?`, dropping its
`‽`, reading a select as a conditional, letting the arrow of a select in a
field begin arms, writing `?` for a select, and dropping the core text's
`!?`: each fails at least one of these tests.

### 16.202 The ordered search selects its base, 13 December 2026

`bound` in `v2/library/ordered_search.rails` chose the next base by a
mutable name and a test, `~next_base := base` and `? advance → next_base ←
middle`, which section 16.81 found compiled to a jump on x86-64. It is
`next_base: usize := ‽ advance → middle │ base` now, and the `lower_bound`
and `upper_bound` of the kernel `experiments/ordered_bounds/v2/bounds.rails`
choose theirs the same way. Both candidates are names already computed, so
evaluating both costs nothing. The library checks with 1,754 certificates
(1,758 before; the test and the assignment are gone), the kernel with 127
(129).

`native_bounds_and_first_equal_return_the_same_indices_and_payloads`
(`v2/tests/library_ordered_search.rs`) now also asks for a marked select in
the IR of its consumer; the library as it was fails that. Its 96 native runs
and the 490 oracle and erased runs of the module's other tests are
unchanged.

The kernel's module, emitted by `vn2 emit-llvm` and compiled for
`x86_64-unknown-linux-gnu` by Apple clang 21.0.0 at `-O3` on the M2, has a
`cmovb` in the loop of `lower_bound`, a `cmova` in that of `upper_bound`
and one in `first_equal`, where the same source before this change has none
and a `jb` in each loop. This is the code of a cross compilation; no x86-64
machine ran it here.

On the M2, where AArch64 chose with `csel` before as after, the kernel's
`measure.py` (13 trials, 200,000 queries each) gives, against Rust's
`partition_point`, ratios of 1.034, 0.994 and 0.850 for the three queries on
4,096 values with random needles, and 1.002, 0.992 and 0.921 on 1,048,576;
the run before (`experiments/ordered_bounds/results/v2`, now replaced) gave
0.948, 0.935, 0.870 and 1.128, 0.979, 0.977. Both are within the spread of
one run on this machine, so no change is claimed there. The time on x86-64
is not measured yet.

### 16.203 The select on x86-64, 13 December 2026

`experiments/ordered_bounds/v2/hosted.sh` measures the kernel of section
16.202 as it is (`select`) and as it was before (`jump`, from commit
62dd0624), alternating, three rounds of the kernel's `measure.py` each (13
trials of 200,000 queries a round), and writes the assembly of both modules.
The driver and `experiments/v2_measure.py` run on Linux now: a monotonic
clock, `malloc_usable_size`, the machine's name from `/proc/cpuinfo`, and
`lld` for the link, since the system linker takes no LLVM bitcode. The
macOS build is unchanged. A GitHub-hosted `ubuntu-24.04` runner (AMD EPYC
9V45, Ubuntu clang 18.1.3, rustc 1.97.1) ran it in workflow run 49258534157
from a validation branch whose workflow did only this. The medians over the
rounds are in `experiments/ordered_bounds/results/x86-select/combined.csv`,
each round's summary and environment beside them, and `select.s` and
`jump.s`: the loops of `lower_bound`, `upper_bound` and `first_equal` have a
`cmov` in `select.s` and none in `jump.s`, as in the cross compilation of
section 16.202.

Times per query in ns, against Rust's `partition_point` (the median of both
builds' Rust runs):

| Query, 4,096 values | `select` | `jump` | Rust |
| --- | ---: | ---: | ---: |
| Lower bound, random needles | 7.730 | 49.814 | 8.050 |
| Upper bound, random needles | 9.595 | 49.077 | 11.700 |
| First equal, random needles | 9.213 | 49.422 | 9.386 |
| Lower bound, one needle repeated | 7.816 | 4.340 | 8.010 |

With random needles on 128 values or more, `select` takes 0.820 to 1.019
times Rust's time and `jump` 1.736 to 6.188. With one needle repeated, which
the branch predictor learns, `jump` is faster than both, at 0.286 to 0.673
times Rust, and `select` takes 0.775 to 1.059: a choice without a jump pays
for both candidates where a jump would have been predicted. That is the
trade the author chose with the select, and Rust's standard library makes
the same one. `library_lower_bound`, which chooses both start and count by a
test, is unchanged at 6.174 times Rust on random needles.

So on this machine the gap of section 16.81 is closed for the kernel at
`u32`. Not measured: the generic library on owning rows that section 16.81
timed, Intel processors, and any machine other than one hosted runner.

### 16.204 Generated selects, 13 December 2026

The generator of slice 5 writes selects. In one program with conditionals
in two, one conditional in three, of an integer or a float type, is
`‽ c → a │ b`, chosen from a source of its own (`Generator.picks`). Both
branches are drawn and evaluated with their obligations on the history
where the select is, not narrowed by the condition, since both are
evaluated ([E-Select], [P7]); `Lib::branch_env` says which history a branch
has. Coverage counts `select` and `float-select`.

Of the first 200,000 programs of slice 5, 24,094 changed: 24,051 hold a
select, and 43 drew one that the generator then discarded, which changed
what came after. With the choice of a select made never true, the source
still drawn, all 200,000 programs are byte for byte those of checkpoint
150.4. Of the first 10,000, 1,169 changed, and 1,164 hold `select` (6,496
sites) and 57 `float-select` (107). Within the first 63 seeds of the
breadth harness, seeds 11 and 59 are the first of each, and the checker's
seeds include both; its count of accepted programs stays 42. Of the first
forty programs, which the mutant campaign and the audit read, seeds 11 and
35 changed. The audit of slice 5 was drawn again: seven pairs left it, six
of those seeds and one of an unchanged program that fell past the end of a
draw of 148 (145 before; the checker rejected 23 where it rejected 20), and
seven of seeds 11 and 35 came in, six ordinarily equivalent and one valid,
each explained in `v2/tests/audit/slice5.txt`.

`a_select_owes_both_branches_on_the_history_as_it_is_e_select`
(`generate/valid/conditionals.rs`) asks that a select whose branch relies
on its condition be known as nothing, where the conditional is known. It
fails if a select's branch is narrowed by the condition. Not writing the
coverage hit, or never choosing a select, fails the breadth harness and the
checker's harness test.

### 16.205 The select on owning rows, and where the hint is lost, 13 December 2026

`experiments/ordered_bounds/owned_select.sh` restores the probe of section
16.81 (commit e574f7ba: 32-byte rows with an owned identity, the generic
library through a Rails comparator, Rust's `partition_point` on the same
rows) and runs its `run.sh` with the library as it is and as it was before
section 16.202, three rounds each. A hosted `ubuntu-24.04` runner (Intel
Xeon 6975P-C, clang 18.1.3, rustc 1.97.1) ran it in workflow run
49274365257 from a validation branch. Results:
`experiments/ordered_bounds/results/x86-owned-select`.

The select changed nothing here. With random needles on 4,096 rows the
library took 64.349, 66.096 and 69.286 ns for the three queries, 3.734,
3.257 and 2.230 times Rust's; before, 64.728, 66.402 and 69.364. Over all
18 cases the two builds are within 0.92% of each other, and the
assembly of the probe's module (`select.asm`, `jump.asm`) is the same
instruction for instruction, with a `jb` in each search loop. Both builds
made no allocation in the hot loop and passed the probe's checks.

The emitted IR of the probe holds the marked select. LLVM's `opt -O3`
(22.1.8, run on the M2) removes it in the first InstCombine of `bound`'s
instance: the condition `advance` is a phi of the comparator's decision,
`true`, `upper` and `false`, and InstCombine distributes the select over
that phi, folding two incomings to a branch value and making a new select
without the mark for the third. SimplifyCFG then makes the decision's
diamond a jump. In the kernel of section 16.202 the condition is a
comparison, which nothing distributes, and the mark survives. Freezing the
condition before the select does not keep it either: InstCombine looks
through the freeze.

So the gap of section 16.81 is closed for a select whose condition is a
comparison, and stays open for the generic library, whose condition is the
value of a decision. This is a gap of code generation, recorded in the
review. Next experiment: emit a value decision of `bool` whose arms are
literals or names as selects on the decided tag, so that no phi stands
under the select, and run the probe again.

### 16.206 Shapes of the condition that keep the mark, 13 December 2026

`experiments/ordered_bounds/rb31_shapes.py` takes the module of the probe of
section 16.205 as `vn2` emits it and rewrites, by text, how the instance of
`bound` reads `advance` just before its select. In the emitted module each
arm of the comparator's decision stores its value of `advance` in a slot,
which becomes a phi. The `tag` shape computes `advance` after the decision
instead, by two selects on the decided tag, with the arms' values. The
`barrier` shape passes `advance` through an empty inline assembly. Through
LLVM 22.1.8's `opt -O3` and `llc -O3` for x86-64, on the M2:

| Shape | Marked selects after -O3 | `cmov` in `lower` | Jumps in `lower` |
| --- | ---: | ---: | ---: |
| emitted | 0 | 0 | 6 |
| `tag` | 7 | 1 | 4 |
| `barrier` | 7 | 1 | 3 |

Both keep the mark, and the loop of `lower` chooses its base with a `cmov`.
The barrier hides the condition from every optimization, so it is no way to
compile a select. The `tag` shape is a way to compile a value decision whose
arms bind one name to a literal or a name, and it is the next step of RB31.
These are shapes of hand-edited IR: nothing here was timed, and the
compiler is unchanged.

### 16.207 A select reads a decided name through the tag, 13 December 2026

Compiled code now reads the condition of a select through the decision's
tag where the condition is a name of `bool` that is not `~` and that the
statements bind exactly once in each arm of one decision, guarded by that
arm alone, to a literal or to a parameter that is not `~`
(`codegen::decided_flags`). The decision stores its tag in
`%sitetag_<site>`, and the select's condition is a chain of selects on that
tag, the `tag` shape of section 16.206. The value is the one the name has:
on every history through the decision the tag names the arm that bound it,
and such a parameter keeps its value. Only a control without a task frame
does this, whose slots live for the whole call. `bound` of the ordered
search is such a case.

`checked_select.core` gains `order` and `step`, whose decision lists its
arms out of the contract's order, with four runs, compiled at both widths
and levels; the backend's select test asks that the IR read a tag and that
11 selects be marked. Three mutants each fail it: no name read through the
tag (the IR), the arm's position taken for its tag, and `icmp ne` for
`icmp eq` (both by the runs of `step`). `rb31_shapes.py` now finds the
emitted module with the mark kept: 7 marked selects after `-O3` and a
`cmov` in `lower`.

On a hosted x86-64 runner (Intel Xeon Platinum 8573C, clang 18.1.3, rustc
1.97.1), workflow run 49285871538 ran `owned_select.sh` with this compiler.
The generic library on owning rows takes 0.974 to 1.032 times Rust's
`partition_point` in all 18 cases; with random needles on 4,096 rows, 22.620,
24.925 and 37.944 ns for the three queries against 22.712, 25.361 and
38.957. The library as it was before the select takes 2.274 to 3.533 times
there, and is faster with one needle repeated (0.612 to 0.765 times on
4,096 and 65,536 rows), where `select` matches Rust. No allocation in any
hot loop. Results: `experiments/ordered_bounds/results/x86-owned-rb31`;
the run of section 16.205 used another Intel model, so its times are not
compared with these. This closes the gap of section 16.81 for this probe.
Not measured: other comparators, AMD for this probe, and arm64, where the
choice was a `csel` before.

### 16.208 The checked block move, 14 December 2026

`slide(values, from, to)` is in the crate through oracle, checker and
compiled code (core section 6.6, the author's choice of 14 December; the
names are the specification's, core section 11). It moves the element at
`from` to `to` through an exclusive borrow of the vector, and the elements
between by one index toward `from`.

`typed::BuiltinOp::Slide` shares the resolver's arm with `swap`: a vector
lent exclusively, two indices of `usize`, and the alternatives `moved` and
`out_of_bounds`. The oracle removes the element and inserts it; the erased
interpreter rotates the range between the two indices, so the two
semantics say what a move is in two ways and are compared on every run.
The checker gives a slide the facts of an exchange: both indices within
and the length kept on `moved`, the vector as it was where the indices are
equal and on a miss, and an index outside on a miss. After a hit the
vector has a new name, so no fact about an element survives a move,
neither of the element moved nor of one between. An alternative that
cannot happen is reported ([U16]). Rails has the method form
`v.slide(i, j)` and the call form `slide(~v, i, j)` ([U12]); a control of
a program named `slide` keeps its own name beside the method, as one
named `swap` does.

Compiled code tests the two bounds, and for two different indices reads
the owner at `from`, moves the owners between with one
`llvm.memmove.p0.p0.i64`, down or up as the indices say, and writes the
owner at `to`. Equal indices read and write nothing. A miss that leads
straight to `⊥` branches to its `unreachable`, as that of `swap` does
(section 16.105), so the test of bounds that the checker proved is LLVM's
to remove.

`tests/slice2_surface/slide.rails` is the thirteenth surface file of
slice 2, with 20 runs and 90 certificates: every direction and distance
on four strings, the misses on either index and on both, an empty vector,
the facts kept by a move to its own index and by a miss, and an ordered
insert, which finds its index by reading the vector and moves the new
last element there. `tests/collection_slide.rs` holds the clauses, each
with a program that is accepted and runs to its end and one that is stuck
and rejected: what each alternative says of the indices and the length
([P1], seven wrong assertions), `⊥` on an alternative ([P6]), a fact about
the element moved or one between after a move in either direction ([P1],
six assertions), a loan of an element across a slide ([L3], stuck at
[X4]), also where the slide moves nothing, a captured slide whose miss
keeps the vector as it was at the capture and not after a later move (the
case of RC51), [U16] on either alternative, and the errors of arity and
type. The prelude's contract is
proved by forwarding it, with five runs (`tests/corpus.rs`, 43 runs with
18 entries).

`tests/collection_slide_native.rs` compiles at both widths and at `-O0`
and `-O2`. A C host calls the operation on rows that own a string and a
vector, for every pair of indices of a vector of six and of a tail of
four, the index one past the end included, and three pairs with the
largest index: 133 calls for each build. After each it compares the
marker, both buffer addresses and both descriptors of every row with a
model, the hidden prefix of the tail included, and the vector's own
descriptor. It aborts on any allocation or release by the operation, and
counts the three operand allocations of a place written in the call and
of one bound before it (the order of RB24). On 40 bytes with a guard of
eight on each side, 112 moves leave the guards as they were. Four fault
runs release each resource once, in its position after the move. Seven
runs decide a slide late or through a captured outcome and keep the tag;
four runs take the guarded form, whose IR must branch from the miss to
`unreachable` and hold no tag for it.

Twenty-one mutants each fail a test of these. In compiled code: the
direction flipped, the block copied the other way, the owner written at
`from`, the owner read at `to`, the second index not tested, the miss not
forwarded (the IR), and one element too many in the block (the C host
alone, by a row or a guard byte past the block). In the oracle: no move,
an index equal to the length taken for a hit, and no access through the
borrow. In the erased interpreter: the range rotated the other way, and an
index at the length accepted. In the checker: a slide that changes
nothing, a hit with no bounds, a hit with no length, equal indices that
forget the vector, a miss that forgets it, a miss with no index outside, a
miss that says the first index is outside, one that says the second, and
no [U16].

Two of them passed every test as first written, and each then got its
test. The oracle without the access through the borrow: a move of two
different elements writes the vector, which ends a loan by itself, so
only a slide that moves nothing shows the access
(`a_use_of_the_exclusive_borrow_that_moves_nothing_ends_an_element_loan`,
which runs for `swap` as well). The checker whose miss names the first
index: no program asserted that on a miss by the second. The same
mutant of `swap` passed `collection_swap`, `checker_slice2` and `corpus`
as published; `a_swap_miss_does_not_say_which_index_is_outside` now fails
it and its twin for the second index. The checker itself was right in
both operations.

Not done. The generator writes no `slide`, as it writes no `swap`, so no
campaign reaches either: what holds them are the tests above. The fact
logic says nothing of where the elements are after a move, as after an
exchange; a program cannot yet prove that a vector it keeps ordered is
ordered. No time is measured here: the library's sort does not use the
operation yet.

### 16.209 The stable sort inserts by one block move, 14 December 2026

`insert_at` of `v2/library/ordering.rails` extends a short run to 32
elements (section 16.91) and repairs the order after an inconsistent
schedule (section 16.94). It compared the new element with its predecessor
and exchanged the two, one index at a time. It now compares the new
element, where it stands, with its predecessors from the nearest, and then
moves it before the last one that was greater with one `slide` (section
16.208, the author's choice of 14 December). The pairs compared are the
same owners in the same order and roles: after `k` exchanges the new
element stood at `at - k`, and now stands at `at` throughout. An owner
passed is written once where it was written twice. The contract of
`insert_at` is unchanged; its loop keeps `first ≤ i ∧ i ≤ at ∧ at < n`,
from which the checker proves that the slide cannot miss, so the arm of
`out_of_bounds` is `⊥`.

The compiler takes the library for the reviewed one only where its text
has the pinned checksum (`is_standard_ordering`, section 16.95), which is
the new text's. The three declarations by which it recognises the guarded
merge, `merge_adjacent`, `slide_owner` and `comparator`, are as they were,
and the tests of sections 16.95 and 16.96 pass on them.

What held the insertion holds it still: every vector of up to four rows
over three ranks, from each first index and in both directions, with the
boundary cases at 31 to 65 rows, in the oracle and compiled at both
widths and levels; the release of prepared resources in stable order; the
repair; and the public sort (`library_ordering_extend`,
`library_stable_sort`, `library_ordering`). One test is new:
`the_insertion_scans_and_then_moves_one_block` asks that the code of the
insertion hold the two block moves of a slide, one write of a row, no
exchange and no tag for the miss. Six mutants each fail a test: an equal
predecessor passed, which is not stable; the element always moved to the
first index; the scan comparing the element at `i`; the scan stopping one
before the first index; the move made the other way; and the text changed
without its checksum, which the tests of the guarded merge fail.

Read in the optimised IR of the insertion on rows of a `u32` and a
string, for arm64 (`opt -O3` of LLVM 22.1.8 on `vn2 emit-llvm`): the two
bounds tests of the slide are assumptions and no branch; the rank of the
new element is loaded once, before the scan; and the comparator's
direction, a `bool` behind its `&direction`, is loaded in every round.
The parameter is a plain pointer, without the `dereferenceable` that a
borrowed vector has (section 16.34), and the load stands behind the
comparison of the ranks, so LLVM may not move it before the loop. No time
is measured in this section, and the counts of comparisons and writes are
those of the next.

### 16.210 The header defines a variant before the struct that holds it, 14 December 2026

The C header gave the structs first, each after the structs among its
fields, and then the variants and the outcomes. A struct with a field of a
variant that has a payload, or of an outcome, is declared in C with that
field by value, so the header named `struct vn2_variant_…` before C had
its definition, and a C compiler refused it (review RB32). The module was
not affected, and no host of the suite had such a struct.

A variant in the header is `{ int32_t tag; uint64_t payload[n]; }` and an
outcome the same, with `n` the words of the widest payload: neither names
another type of the program. `emit_c_header` writes them before the
structs now, and the order among the structs is as it was. A unit variant
is an `int32_t` and a boxed one a pointer, which needed no definition.

`a_struct_that_holds_a_variant_or_an_outcome_has_a_header_that_c_accepts_rb32`
(`tests/c_header_order.rs`) declares two structs ahead of the variant and
the outcome they hold, one of them holding the other, and a map whose
values are one of the structs. It asks of the header that each of the
four definitions stand before its first use (the entry type of a map
holds its key and its value by value, and is defined after the structs),
compiles a host against it with `-Wall -Werror` at both widths and at
`-O0` and `-O2`, and the host reads a struct that the module made, gives
the module one that it made itself, with each constructor, one struct
inside another, and a map of two entries. The program's one scripted run
agrees in the oracle and the erased semantics. With the variants and the
outcomes after the structs again the test fails at the order and the host
does not compile.

### 16.211 A borrowed struct is dereferenceable, 14 December 2026

A parameter of a control that borrows a struct, `&S` or `&~S`, carries the
`align` and the `dereferenceable` of the struct now, in the control and in
its C entry, as one that borrows a scalar, a string, a vector or a map
does since section 16.34 (`borrow_attributes`). The reason is the one
given there: what it borrows is a place that outlives the call, and
nothing that the call does frees it. A borrow of a variant or of an
outcome carries none yet.

The attribute promises LLVM that so many bytes may be read, so a size
greater than the struct's would be a wrong promise.
`a_borrowed_struct_is_dereferenceable_for_its_size_in_c_and_in_llvm`
(`tests/borrowed_struct_attributes.rs`) asks three things to agree for
seven structs at both widths: `sizeof` and `_Alignof` of the header's
type in C; the size that LLVM gives the module's type, asked of the
module by a function added to it; and the attributes of the parameter in
the C entry. The structs are a `bool`; a `u8` and a `u64`; a `u32` and a
string; a struct, a vector and a `u16`; none; a `u16` and a `u8`, of
alignment 2; and a variant, an `f32`, a box, a map, a unit variant, a
struct, an `f64` and a last `u8`. A C host calls a control on each at
`-O0` and `-O2`, and the last control reads the last byte. An exclusive
borrow has the attributes beside its `noalias`. Four mutants each fail
the test: no attribute for a struct, the size plus one, the alignment of
a pointer for every struct, and a size of eight bytes at most. The test
of section 16.34 asked for `ptr %p6` for its `&pair`; it asks for `ptr
align 4 dereferenceable(8) %p6` now, and the first three mutants fail it
too. The header of the seventh struct was one that C refused (section
16.210, review RB32).

`the_insertion_scans_and_then_moves_one_block` (section 16.209) asks
that the rule of the insertion, a `&by_rank` of one `bool`, be `ptr align
1 dereferenceable(1)`; without the attribute it fails. That is the load
that section 16.209 found in every round of the scan. Read in what `opt
-O3` of LLVM 22.1.4 makes of the module of
`experiments/collections_review/powersort_native/block_move`: without the
attribute the direction is loaded inside the loop, in the block of the
comparison that follows the test of equal ranks; with it the direction is
loaded once, in the block before the loop, and a branch on it chooses
between two copies of the scan, one for each direction. Section 16.212 has
the times.

### 16.212 The block move and the borrowed struct, timed, 14 December 2026

`experiments/collections_review/powersort_native/block_move` times the
public stable sort on owning rows as three compilers make it, in one
process on each host: the library of `53bb30f3`, whose insertion
exchanges neighbours (`published`); the library of section 16.209 under
the compiler of that section (`block_move`); and the same library with a
borrowed struct marked `dereferenceable` (`current`, section 16.211).
Beside them run the same Powersort in Rust with each insertion and Rust's
`slice::sort_by`. There are 108 workloads (nine sizes from 31 to 32,768
rows, six patterns, two directions), 12 rounds of each, and two link
orders on each of six GitHub-hosted machines: a Xeon 6973P-C and an EPYC
9V74 with Clang 15, an EPYC 9V74 and a Xeon 8573C with Clang 18, and two
Neoverse-N2 with Clang 18. The report in that directory has every table;
its 1,296 ratios are in `summary.csv`.

Against Rust with the same insertion (scan, then `rotate_right(1)`), a
ratio over 1.2 is the miss of the exit of phase 4:

- `published`, against Rust with exchanges: 58 of 1,296;
- `block_move`: 289 of 1,296, up to 47 of 108 on an x86-64 sample and 1 to
  5 on arm64. The scan loads the comparator's direction in every round
  (section 16.209);
- `current`: 10 of 1,296, the worst 1.252. Two workloads are over in both
  link orders of a machine, random ranks at 4,096 rows on the two EPYC
  9V74, at 1.205 to 1.221. That gap is open. On those machines the
  inserting patterns average 0.93 to 1.07 by size up to 65 rows, where
  most of the work is the insertion, and 1.03 to 1.21 from 257 rows,
  where most of it is merging.

The geometric mean of `current` / `published` over all ratios is 0.808: the
block move gives 0.913 of it and the attribute 0.885. On the three patterns
that insert, `current` takes 0.63 to 0.78 of the published library's time
by machine. Two results are worse than before, and both are with Clang 15.
On `equal` inputs `current` takes 1.22 times `block_move`'s time on the
Xeon 6973P-C (1.24 to 1.71 on the 12 workloads of 63 rows and more, in
both link orders) and 1.13 on the EPYC 9V74, where Clang 18 gives 1.04 to
1.05 and arm64 0.98 to 0.99; it stays at 0.59 to 0.94 of Rust's time. The
loop that finds a run was not read in the assembly, and the cause is not
known. And on the Xeon 6973P-C the block move alone is no faster than the
exchanges (1.030 on the inserting patterns; 0.72 to 0.86 on the other
machines).

The counted build holds what is compared: on 132 workloads `current` and
`block_move` make the same comparisons, write the same rows and ask the
allocator for the same bytes as Rust with the same insertion, and
`published` as Rust with exchanges; the block move writes fewer rows than
the exchanges in 54 workloads and as many in 78.

A first run with two compilers showed one workload, `runs` ascending at
32,768 rows, slower than the published library on all six samples (1.05
to 1.28). It was the measurement: the timed region holds the request for
the merge's workspace, 512 KiB, and glibc answers it from fresh pages in
some rounds and from kept pages in others, by what earlier trials freed.
The driver counts minor page faults now, and the slow rounds are those
with 128 faults; which rounds they are differs between implementations
and not between machines, so the median of 11 rounds fell on either side.
The ratios above are taken with an allocator that keeps its pages
(`M_MMAP_THRESHOLD`, `M_TRIM_THRESHOLD`), in which no measured round
faults; the same binaries with the allocator as it comes are in
`raw/default`, where at 32,768 rows `current` / matched Rust reaches 1.60
on an inserting input against 1.19 with the steady allocator. The earlier
measurements of this sort used the allocator as it comes, so their ratios
at 32,768 rows carry this error; they were not repeated.

The compiler change was timed from a branch before it was committed. The
module that the compiler of section 16.211 (`be911b0b`) emits for the
study's `consumer.rails` is, byte for byte, the `current.ll` that the six
machines timed (SHA-256 `2c892eaa…7045`); those of `08ec7258` and
`53bb30f3` were built from the commits by the run. Not measured: Apple silicon (the macOS clock
steps by a microsecond, too coarse for the small workloads), other row
types and comparators, other AMD processors.

### 16.213 The length and the boundaries of a string literal, 14 December 2026

The fact logic knows two things of a string literal since the author's
choice of 14 December (facts, [A3] and [J3]): `len("…") = n`, the bytes
of its text, and at a numeral whether `is_scalar_boundary` holds. A
program can then take a range of a literal's text with proofs, where
before the bounds of `&s[1..6]` could not be proved for any `s`, since
the length of a literal was not known.

Both are instances that the search makes for a term (`instantiate_term`
of `facts.rs`) and that the kernel computes again from the literal in the
certificate (`of_term` of `kernel.rs`), as the length of a vector literal
is. The kernel has its own reading of the bytes: a scalar begins at a
byte that continues none. The predicate of a text is, in the crate, the
ends of the text or a term for the answer between them (section 16.160),
and the instance of [A3] gives that term its answer where the text is a
string literal and the position a numeral. A slice needs a place, so a
program slices a name that holds the literal, and the name is another
term. The search therefore asks every string literal among the terms
about every numeral that the query asks of any text, by adding the term
for it, and the congruence of the predicate ([S5]) carries the literal's
answer to a name that is equal to it. A name that holds another literal
gets that literal's answers.

The checker had answered the predicate of a literal at a numeral since
11 December, while it built the formula, with `true` or `false` in place
of a term (review RC53). No axiom stood behind the answer, and the
certificate held nothing of it for the kernel to check. That is removed:
the answer comes from the instance alone.

`tests/string_literal_facts.rs` holds the clauses against the oracle, on
the literal `aß€🦊z` of eleven bytes and five scalars: the length, of
the literal and of a name bound to it, with the number of scalars and a
parameter's length refused; the predicate at eleven positions, with
five wrong answers and a position that is a parameter refused; and
ranges of a name bound to the literal, with a position that is a name of
a numeral and a second literal in the same control, where four ranges
with an end inside a scalar or past the end, the boundaries of another
literal of the same length, and a parameter of that length are refused.
Each refused program is stuck in the oracle. The accepted ones are
validated by the kernel as given and from their certificate text, which
holds the term of the predicate. `tests/slice2/facts_data.core` has the
length and the boundaries among its axioms with a false statement beside
each (61 runs, section 12); it listed the length as true and not proved.
In `tests/kernel.rs` the texts of the instances that are held against
real values have scalars of more than one byte, the predicate is asked at
numerals, and both new families are among those required; four wrong
numbers each make an instance false; and
`the_predicate_has_an_answer_only_for_a_string_literal_at_a_numeral` asks
the kernel to refuse an answer for a name and for a position that is a
name.

Eleven mutants each fail a test: the number of scalars for the length, in
the search and the kernel, in the search alone and in the kernel alone;
the answers exchanged in both and in the kernel alone; no literal asked
about the numerals of other texts; a boundary at every position past the
end; the checker's constant answer put back; a kernel that answers for a
text that is no literal, and one that answers for a position that is no
numeral as for zero; and a search that does. The two kernel mutants
passed the test as first written, because the kernel refused the instance
for want of a row and not for what the term was; the test puts the rows
in the query now.

Not done: a position that is not a numeral has no answer from a literal,
so a loop over the positions of a literal proves its ranges as it does
for any text, from `$text_step`; and the scalars of a literal are no
terms.

Section 16.214 says when the search makes the instance of the length: it
made it for every literal of every query here, and the campaigns showed
the cost.

### 16.214 A literal's length where a text is measured, 14 December 2026

The twenty campaigns on the code of section 16.213 exited zero and left no
finding, and fifteen of their reports differed from those of the checkpoint
before: all but the five of slice 1, whose programs hold no string. Two
things had changed (review RC54).

The verdicts of twelve mutants, in four programs. Each was refused before
and is accepted now, none has a stuck run, and each acceptance rests on the
length of a literal that the logic did not know:

- seed 11 of slice 3, four mutants. `v1 : string := "key"` and a vector `v8`
  of three elements; a test `len(v8) > len(v1) mod 7` guards `v8[len(v1) mod
  7]`. A mutant shifts one of the two sevens to 6 or 8, so the test no
  longer says that the index is inside. With `len(v1) = 3` the test is
  false and the index is never read;
- seed 25 of slice 4, two mutants. `5 - len(v21.m2) mod 6` of the type
  `usize`, where the field holds `"key"`, becomes `4 - … mod 6` or `5 - …
  mod 7`, which could be below zero for some length and is 1 or 2 for this
  one;
- seed 11 of slice 5, two mutants. `v9 := len(v7)` of the payload `"b"` of a
  variant, and `⊢ v9 ≤ 18446744073709551615` becomes `<` or `≤ …614`, true
  of 1;
- seed 25 of slice 5, four mutants. `checked_sub(len(v3), 1 mod 5 * (len(v3)
  mod 7) * 5)` with `v3` the `"key"` of an unpacked constructor term is 3 -
  15 and always `overflow`, so nothing under `difference` is reached: not
  an overflow in `i16` that two mutants put there, nor an obligation that
  two others leave unconsumed ([O5]).

Thirty-nine more mutants of these slices are refused by the same clause at
the same line with another counterexample. The number of mutants refused
with a stuck run is the same in every report. The lists were made by a
program that prints the verdict of every mutant of the first forty seeds
of slices 3, 4 and 5 (47,577 mutants), run with the checker as it was
before section 16.213 and as that section left it: twelve verdicts differ,
the twelve above, as the reports count them.

The work of the search. Over the fifteen reports the checker made 5 to 9%
more candidates, wrote 11 to 16% more rows, added 19 to 28% more premises
and built 9 to 21% more nodes of diagrams, for as many queries (their
number moved by less than one in ten thousand). Section
16.213 gave every string literal among the terms the instance of its
length, as [J3] gave it to a vector literal. The instance adds the term
`len("…")`, which [S5] pairs with every other length among the terms, and
most literals of a program are messages of faults and keys whose length
nothing asks.

A literal now waits for its instance until a term is the length of
something that may be a text: of a term of the sort `string`, or of a term
whose sort the checker did not say (`asks_a_text_length` and
`instantiate_all` of `facts.rs`; facts, [J3] and change 36). Lengths of
vectors, maps and task sets are none. Without such a term the instance
says the measure of the literal and no other term can meet it, so no query
changes its answer: the same program gives the same verdict and the same
first line of its diagnostic for each of the 47,577 mutants with the
literal waiting as without. The checker writes the measure of a text
beside its predicate (`scalar_boundary`) and with a range of it, so what
section 16.213 proves is proved as before. The kernel is as it was: it
grants the instance of a literal's length to whoever asks it.

On the first 300 programs of slice 2 (`vn2 fuzz --slice 2 --seed 1 --count
300 --seconds 10`, a release build), with the same 55,965 queries each
time:

| Checker | Candidates | Rows | Premises added | Nodes of diagrams |
| --- | ---: | ---: | ---: | ---: |
| before section 16.213 | 54,822 | 447,611 | 69,050 | 5,384,058 |
| section 16.213 | 57,948 | 508,370 | 85,050 | 6,109,595 |
| with the literal waiting | 55,205 | 457,865 | 71,393 | 5,468,771 |

What is left over the first row, under 4%, is in controls where a term
may be the measure of a text: elsewhere the search is as it was. The
campaigns on this code are in section 3 of the review.

`a_literal_has_its_length_once_the_length_of_a_text_is_asked_rc54`
(`tests/string_literal_facts.rs`) asks the search itself: two literals
have no instance and no term of a length while nothing is measured and
while a vector and a map are; they have both once a term of the sort
`string` is measured, and a literal written afterwards has its own at
once; the length of a literal, and of a term of no known sort, count; and
so does a length that an instance speaks of in the pass that makes it (an
update of a term of no known sort, written after the literals). Three
tests of `tests/kernel.rs` wrote the predicate of a text by hand without
the measure that the checker writes beside it, and asked for the
literal's instance: they write the measure now, and assert what they
asserted.

Eight mutants each fail a test: a search that never takes a length for
asked, one that always does (the search of section 16.213), one for which
the length of anything counts, one for which a term of no known sort is no
text, one that does not walk the terms again in the pass, one that takes a
literal that waits for done, one for which only a term of no known sort
counts, and one that reads the terms for a length once. They were run
against `string_literal_facts`, `kernel`, `checker_slice2` and
`library_text_ranges`, and the second to the fifth fail the new test
alone. The fourth and the fifth change no count of the search on the
first 300 programs of each of slices 2 to 5: no program there has a
length of a term of no known sort, or a length that an instance adds
after a literal, so the test of the search is what holds those two, and
what the search adds over its work before section 16.213 comes from
terms of the sort `string`.

Not done. The instance of a vector literal's length and of `∅` is made as
before, whether or not a length is asked, and [S5] pairs the lengths of
terms of different sorts, which can never be equal: neither was measured
here. A program that measures one text gives every literal of its control
its length.

### 16.215 The bytes of a text as a view, 14 December 2026

For the port of phase 8 the author chose two built-in views between text
and bytes (14 December 2026; plan, phase 5). This is the first: `&bytes(p)`
is a shared borrow of the text `p` read as the vector of its UTF-8 bytes,
of the type `&[u8]` ([E-Bytes], section 6.1, [C1], [L1] of the core; [I7]
of the fact logic; section 4.3 of the surface). The form and the name are
the specification's (core section 11). The second view, which reads bytes
as text, followed on 15 December (section 16.216).

- No reader changed: `&bytes(p)` is the borrow of a call, which the core
  text and Rails read already. `resolve` makes the bytes the last step of
  the place of a shared borrow (`typed::PlaceStep::Bytes`,
  `Typer::bytes_place`), of the type `[u8]`, where the program declares no
  function `bytes` and no callable parameter has the name
  (`Typer::is_byte_view`); it refuses an exclusive view and the bytes
  anywhere else by [C1], with the range of a slice (`refuse_range`).
- A place of the oracle and of the erased semantics says how its borrow
  reads it (`oracle::Reading`, a field of `RuntimePlace`): as what is
  stored there, or a text as its bytes. `contains` and `overlaps` do not
  look at the reading, so the tags of a view are those of the text
  ([B1], [B2]). The value at a place that is read as bytes is the vector
  of the bytes of the text there; a range of it is taken of the bytes, so
  it may end inside a scalar; and an element of a text is its byte at that
  index, which is the place an index through a view names and the place a
  host lends from the view it is given. The oracle takes the bytes the
  text is stored as (`text_bytes`); the erased interpreter encodes each
  scalar of the text by the table of UTF-8 (`encoded`), so the two say
  what the bytes are in two ways and are compared on every run. A view is
  counted as `E-Bytes`.
- The checker gives a view a fresh logical name, a vector of `u8` with the
  length of the text (`translate_bytes_term`), and nothing of its bytes;
  makes no abbreviation of a view bound to a name ([I7]); asks nothing of
  it, since [E-Bytes] is never stuck; and gives it a loan on the text
  ([L1]), so that assigning or moving the text while the view is used is
  refused by [L3].
- In compiled code a text and a vector have their data and their length
  in the same two words, so the place of the bytes is the address of the
  text and the borrow made there is those two words, `%vn2.slice`
  (`emit_place_ptr`): no instruction is emitted for the view itself.
- Rails writes `bytes(p)` where a shared borrow of a vector of `u8` is
  expected, with or without `&` (`Elaborator::is_byte_view`), gives it the
  origins of its text for `∈`, and the type `[u8]`. A program that
  declares a function or a control `bytes` calls it.

`v2/tests/byte_views.rs` (10 tests) runs `v2/tests/byte_views/e_bytes.core`
(18 runs, 13 compared with the erased semantics; stuck `X4 B1`,
`X7 E-Index`, `X7 E-Slice`): texts with scalars of one, two, three and
four bytes, the empty text, the bytes of a range of a text, a slice of a
view that begins and ends inside a scalar and a slice of that, a view in a
payload with its origin, the bytes of a field, of an element and of what a
box holds, a function that reads a view where it is, a host that lends one
byte, and a write beside the text. It holds the checker to the file: the
checker refuses exactly the four controls with a stuck run, by [P5] for X7
and [L3] for X4. A formula reads a view as a run does, and the checker
proves no statement about a byte, a true one included ([I7]).
`byte_views.rails` reads, checks (115 certificates, which validate again
from their text), runs and formats: a view with the borrow sign and
without it, a local named `bytes`, a view bound to a name and lent on, a
generic control that takes a view at `u8`, and two inferred contracts
that have the type and the origin of a view. Nine misuses are refused by
[C1], and in Rails an exclusive view and a view bound with no written
type; a declared function `bytes` is called; and in Rails a declared
control `bytes` is what a bind decides, while a bare `bytes(p)` in an
argument is refused and `&bytes(p)` is the view. In compiled code every
run that ends agrees with the oracle and the erased semantics at both
widths, unoptimized and optimized (13 runs and 1), and a C host
(`byte_views/host.c`) is given views as `struct vn2_slice`, whole and cut
at every byte of a text of nine bytes that holds a zero byte, checks that
each points into the text it lent and takes one back.

Twenty-nine of thirty breaks of the new code each fail one of these
tests: in the oracle the bytes reversed, a
range of a view taken of the text, a view read as the text, an element
that is no byte, a step that makes no reading, a view in a formula read as
the text, and the count; in the erased interpreter each lead, the mark and
the bits of a continuation, a scalar of four bytes encoded in three, and
the same four of reading; in `resolve` the bytes of any place, an
exclusive view, a view of the type of the text, a function that does not
hide the view, and the bytes outside a borrow reported as a missing
function; in the checker the bytes without a length and one longer than
the text, and a bound view made an abbreviation; in the surface a view
without the borrow sign, without an origin and without a type, and a
control that does not hide the bare view. The breaks of the origin and of
the type passed until the Rails file had an inferred contract, which is
what reads them. The thirtieth makes the loan of a view one on an element
of the text, as that of a slice is: a text has no other part, so no
program tells the two loans apart.

In a run of breaks the tests rebuild the `vn2` binary of the tree, so the
binary left by the run is that of its last break; a probe by hand after it
needs a build first, which one probe of this checkpoint did not have.

Not done here: the generator writes no byte view and no mutation aims at
[E-Bytes], so the campaigns do not reach it; no timing was taken, since
the view emits no code of its own. The fact logic knows the number of the
bytes of a view and nothing of the bytes (fact logic, change 37). Section
16.217 has the generator and the mutations.

### 16.216 Bytes read as text, 15 December 2026

The second of the two views that the author chose for the port of phase 8
(14 December 2026; plan, phase 5): the built-in operation `as_text` takes a
shared borrow of a vector of `u8` and decides whether its bytes are
well-formed UTF-8. It gives `text {value}`, a shared borrow of the same
place read as text, or `invalid {at}`, the length of the longest
well-formed prefix ([E-AsText] and section 6.1 of the core; [I7] of the
fact logic; [U12] of the surface; the prelude). The name, the names of the
alternatives and their fields are the specification's (core section 11).

- `resolve` gives the operation its contract (`BuiltinOp::AsText`): the
  operand is built for the type `&[u8]`, so a borrow of a place, a name of
  that type, a slice and a byte view are operands, and `value` has the
  origin of the operand.
- A place of the oracle and of the erased semantics has a third reading
  (`oracle::Reading::Text`): a vector of `u8`, or a range of one, as the
  text its bytes encode. `RuntimePlace::text` makes it, and of the bytes of
  a text it makes the stored reading again, as `bytes` does of a vector
  read as text; so the text of a byte view is the text, held to its
  scalar boundaries where the view was a range. The oracle reads the bytes
  through the tag of the borrow ([B1]), asks the standard library whether
  they are text (`bytes_text`, `String::from_utf8` and `valid_up_to`), and
  makes the text a borrow of its own through that tag ([B3]). The erased
  interpreter reads the table of [E-AsText] (`well_formed`) and decodes
  each scalar by it (`decoded`), so the two say what is well-formed, and
  what text the bytes are, in two ways and are compared on every run. The
  operation is counted as `E-AsText`.
- The checker gives each alternative the condition of the prelude:
  `len(value) = len(bytes)` on `text` and `at < len(bytes)` on `invalid`
  (`apply_builtin_facts`). It has no term for well-formed bytes, so both
  alternatives are live for every operand, a byte view included (fact
  logic, change 38); an alternative that the lengths exclude is reported
  by [U16].
- Compiled code calls `@vn2_utf8_prefix` (`codegen/utf8_prefix.ll`,
  emitted where a module uses the operation), which gives the length of
  the longest well-formed prefix: letters sixteen at a time while none of
  sixteen has its high bit, then one at a time, and a sequence by its
  first byte, which gives the bounds of the second. The text is the two
  words of the bytes that were lent (`codegen/as_text.rs`): nothing is
  copied.
- Rails has the method form `b.as_text()` on a vector of `u8`, a borrow of
  one or a byte view, and the call form `as_text(b)`; the text has the
  origins of the receiver. `as_text` is a built-in operation of a module
  ([U21]): a declared control of the name is called by the plain call, and
  the method form reaches the built-in.

`v2/tests/as_text.rs` (10 tests) runs `v2/tests/as_text/e_as_text.core`
(39 runs, 32 compared with the erased semantics; stuck `X4 B1`,
`X7 E-Oblige`, `X7 E-Slice`): bytes that are text and bytes that are not,
no bytes, the text in a payload with its origin and the conditions of the
prelude proved of it, the text stepped through, asked for a boundary,
compared, measured by a function and cut to a range, a range of a vector
read as text, a range of the bytes of a text read as text at and inside
its scalar boundaries, the bytes of the text again and the text of those,
the bytes of a field, of an element and of what a box holds, a write
beside the bytes and one after the last use of the text. It holds the
checker to the file: the checker refuses exactly the seven controls with a
stuck run, by [P5] where a run cuts the text inside a scalar, by [L3]
where a byte is written or pushed under the text or the bytes are read
through a borrow that a write ended, and by [P1] for three statements
that the contract does not give (a text has a byte, a prefix has one,
more than one byte follows the prefix).

The table of [E-AsText] is a test of its own: 18 sequences at the bounds
of its rows, each with the scalar it encodes, and 46 just outside them or
cut short, each between letters in seven ways (none, and enough that
compiled code tests letters sixteen at a time before the sequence, after
it or both), and three where `at` follows a scalar of several bytes: 451
runs, in which a well-formed sequence is found where it stands with its
scalar and an ill-formed one is refused where it begins. The expected
values are written in the test and computed by none of the three that are
compared.

`as_text.rails` reads, checks (116 certificates, which validate again
from their text), runs and formats: the method form and the call form, a
`forward`, an inferred contract with the type and the origin of the text,
a walk of its scalars, an interpolation, a slice and a byte view as the
receiver, and a decision that gives a value. Eight misuses are refused by
[C1] and three more in Rails; a decision that lists one alternative is
refused by [C2], and its run that takes the other has no arm (X10); a
text given out under the origin of another parameter is refused by [L4].
A declared control `as_text` is called, and in Rails the method form
still reaches the built-in. An `invalid` arm for a vector of no bytes is
reported by [U16]. The prelude's entry is proved and run with the others
(`tests/corpus.rs`, 46 runs). In compiled code every run that ends agrees
with the oracle and the erased semantics at both widths, unoptimized and
optimized (32 runs, the 451 of the table and 1), and a C caller
(`as_text/host.c`) is given the text as `struct vn2_text_span` at the
address of the bytes it lent, the position for bytes cut inside a scalar
and for a surrogate after 33 letters, and lends bytes that end where a
page that may not be read begins, letters alone and letters before a
sequence cut short, so that a byte read past the bytes lent ends the
process.

Sixty-one of sixty-one breaks of the new code each fail one of these
tests (`python3 -B mutants.py V2 as_text LIST`, the list kept with the
batch's records): in the oracle the two readings confused each way, the
text read as the vector, no access through the borrow, no borrow of its
own for the text, and `at` one more or zero; in the erased interpreter
each bound of the table widened, a first byte dropped, the bits of a
first and of a following byte, one byte too few after `E0`, the text at
the stored reading, and `at` one more; in the checker the two facts
exchanged, each weakened, each strengthened past what a run gives, none,
and no report by [U16]; in `resolve` a text with no origin; in compiled
code the alternatives exchanged, `at` the length, an empty text, each
bound of the validator widened and each exact bound refused, a sequence
read past the bytes left, sixteen bytes read where eight are left, the
second eight of sixteen not tested, and `FF` taken for a letter; in the
surface no origin, arguments dropped in either form, the method on a
vector of any type, and the name not a built-in of a module. The break
that reads sixteen bytes where eight are left gives every answer right:
with it, and with the C caller's bytes at the end of a page left out, all
ten tests pass, and with those bytes the process ends at the read. On
this machine nothing else sees a read of that kind.

Timed on an Apple M2 against `std::str::from_utf8` of Rust on the same
bytes (`experiments/bytes_as_text`: six patterns of scalars at 16 to
65,536 bytes, every call checked against Python's decoder, no
allocation): compiled Villanelle takes 0.643 to 1.077 times the time of
Rust, 0.948 in the geometric mean of 24 cases, with nine above 1. Another
project's job was running. The same script on three hosted machines the
same day, two rounds each: 0.534 to 0.957 on an AMD EPYC 9V74 with Clang
15, 0.599 to 1.082 on the same processor with Clang 18, and 0.803 to 1.286
on an Arm Neoverse-N2 with Clang 18. **On the Neoverse-N2, text of scalars
of four bytes takes 1.24 to 1.29 times the time of Rust's at 256 bytes and
more**, in both rounds; every other case there is at most 1.026. The cause
was not read; the study's README has the next experiment, and section
16.218 the validator that followed it.

Not done here: the generator writes neither view and no mutation aims at
[E-Bytes] or [E-AsText], so the campaigns reach neither. The fact logic
excludes neither alternative for any operand: a program that reads the
bytes of a text as text writes an arm for `invalid` that no run takes
(fact logic, change 38). Section 16.217 has the generator and the
mutations.

### 16.217 Generated byte views and bytes read as text, 15 December 2026

`vn2 fuzz --slice 5` writes the two views between text and bytes
(`v2/src/generate/valid/bytes.rs`). One program of slice 5 in four has
them (`Generator.byte_views`), and every choice of them comes from a
random source of its own (`octets`), so a program without them is the
program it was: the first 600 programs of each of slices 1 to 4 are the
same bytes as before (`vn2 fuzz --slice S --seed 1 --count 600 --show`),
and of the first 900 of slice 5, 121 changed. In a program that has them,
a statement of phase 5 is one of two steps one time in three.

**A byte view** (one step in three): `r : &[u8] := &bytes(p)` of a text
that may be lent shared, or of a fresh literal where there is none and one
time in three besides (`""`, `"a"`, `"né"`, `"€5"`, `"🦊"`, `"héllo→"`,
bound with `~` half of the time). The name holds a shared loan on the text
and the loans of a borrow name that the text is behind ([L1]), and what is
known of it is the length known of the text ([I7]), which for a literal is
its number of bytes ([A3]). Where a fresh literal has a byte, half of the
views read one at a literal index below its length, `x : u8 := r[i]`
([P5]). Half of all views are read back as text at once. The steps of
slices 2 and 3 read a view as any vector behind a shared borrow.

**Bytes read as text**: `d : Δ as_text(b) ▸ text {t} │ invalid {at}` on a
place of the type `[u8]` that may be lent shared (an owned vector, one
behind a borrow name, a byte view, a slice), or on a fresh vector where
there is none and one time in three besides. A fresh vector has up to
three parts, each a scalar two times in three (of one to four bytes; U+D7FF
and U+10FFFF, the last scalars of their rows of the table of [E-AsText],
among them) and otherwise bytes that no text has (no lead byte, a
continuation alone, a scalar cut short after one, two and three bytes, an
overlong form, a surrogate, a scalar past U+10FFFF). The operand is
`&p`, or a shared borrow name as it is half of the time. The generator
does not say which alternative occurs, since the fact logic has no term
for well-formed bytes: both arms are checked, but for `invalid` of a
vector known to be empty, which `at < len(b)` excludes (`⊥` there three
times in five, as for any alternative that cannot occur). The text holds
the loans of the operand ([L4]) and has the length of the bytes. On
`invalid`, two times in three, `x : u8 := p[at]` reads the byte that ends
the well-formed prefix ([P5] by `at < len(b)`). On `text`, five times in
six, one statement more: `n : usize := len(t)`, `c : string := clone(t)`,
`b : &[u8] := &bytes(t)`, or (two in six) `e : Δ $text_step(t, 0) ▸ found
{value, next} │ finished`, the first scalar of the text, where `finished`
cannot occur for bytes known to be at least one and `found` for none
([E-TextStep] with `len(t) = len(b)`).

Of the first 200,000 programs of slice 5, 28,380 changed, and they are the
programs that hold one of the two forms: 16,064 hold a view (21,137 of
them) and 25,304 hold `as_text` (37,076), with 12,454 steps over a first
scalar. No program without a form changed. In the first 900, of 171
`as_text`, 137 read `&v` of an owned vector, 15 `&r` through a borrow name
and 19 a borrow name as it is; of 76 views, 40 are of a fresh literal and
26 of a text that `as_text` gave; 87 bytes are read at `at` and 21 at a
literal index; and `⊥` stands on `invalid` 24 times, on `finished` 25 and
on `found` 7. A text that may be lent is seldom there when the step is
drawn, so most views are of a literal or of bytes just read.
`vn2 fuzz --slice 5 --seed 1 --count 300`, in which 37 programs changed,
accepts all 300 on 47,310 runs (47,106 before) with no finding; its search
makes 89,326 queries and 7,545,568 nodes of diagrams (90,174 and
7,620,025).

Coverage counts `byte-view`, `as-text` and `first-scalar`, a step at the
literal position 0 (`BREADTH_CONSTRUCTS` has 78 names), and `as_text` is
the sixteenth built-in operation that `borrow_coverage` knows. The breadth
harness asks that the runs of its programs evaluate [E-Bytes], [E-AsText]
and [E-TextStep] and count the three names. Eleven of its first 63
programs changed (seeds 1, 6, 12, 16, 27, 38, 41, 49, 52, 60 and 63), and
three constructs that they alone held are read at other seeds:
`pass-on-operand` at seed 250 (seed 49 held it), `capture-float` at seed
158 (seed 130) and `text-read-string` at seed 83. The checker's harness
test reads the two new seeds and accepts 44 programs where it accepted 42.
The test of closures resolves the first 1,200 programs where it resolved
900: the first 900 now pass a parameter on four times, and the first 1,200
six times. Seed 869 of the test of RG17
keeps its control `c0` and has 312 compiled runs where it had 252, since a
boundary after it now reads bytes as text.

Two mutation kinds are aimed at the loan of a name that reads a place the
other way (section 8): `ConflictingReading` binds `&~p`, and `AccessRead`
the root of `p`, before a statement that mentions a name bound to
`&bytes(p)` or the text that `as_text(&p)` gave. On the six changed
programs among the first forty (`vn2 fuzz --slice 5 --seed N --count 1
--mutants --seconds 10` for seeds 1, 6, 12, 16, 27 and 38) there are
eleven of each. Of the `ConflictingReading` mutants `resolve` refuses
seven, whose place may not be lent exclusively, and the checker rejects
four, each with a stuck run; it rejects all eleven `AccessRead` mutants, eight of them with
a stuck run. No mutant with a stuck run is accepted.
`a_borrow_or_an_access_under_a_reading_is_stuck_and_rejected_l3`
(`v2/tests/generated_byte_views.rs`) holds eight mutants of a written
program to their details, each stuck X4 by [B1] and rejected by [L3]; a
declared control named `as_text` has no mutant of the kinds; and the
coverage of that program counts each form.

Five tests in `generate/valid/bytes.rs` hold the steps. Each drawn step is
made a control of its own, whose alternatives are the histories that the
generator goes on with and whose payloads are the names bound there. The
test follows the statements by hand, with `String::from_utf8` and the
scalars of Rust, and asks that the checker accept the program, that the
oracle and the erased semantics give what following gave, and that what the
generator knows of each name, a length or an interval, hold of its value.
`bytes_read_as_text_give_what_the_rust_library_gives` draws 256 steps on a
vector of which nothing is known, with five inputs, and asks for every
form that the step writes; `a_byte_view_gives_the_bytes_of_its_text` draws
96 on a text. The other three hold the loans: of a view of a borrowed
text, of a text read from borrowed bytes by a name and by a borrow, and of
bytes behind an exclusive borrow name, which are read through `&p` ([C1]).

Of 39 breaks of the steps, 36 failed a test at first. The other three
showed what the tests did not ask. A fresh literal known by its number of
scalars passed: the tests now hold what is known of a name to its value. A
fresh vector made only of sequences that no text has passed, since two of
them joined can be text: the test now asks for a scalar of the table at
the head of a fresh vector. An exclusive borrow name given as the operand
passed: it has a test of its own. All 39 now fail a test. Of 18 breaks of
the two mutation kinds, 16 failed at first. One was no break: it removed a
test for the alternative `text`, whose payload is the only one of `as_text`
that holds a borrow, and the test is gone from the code. The other bound
the exclusive borrow on every history, and
`a_reading_bound_on_one_alternative_has_its_mutants_there` now holds a
view bound on one alternative, whose mutant would not resolve otherwise.
With the same break of the access, all 18 fail.

Compiled code agrees with the oracle on the changed programs: `vn2 fuzz
--slice 5 --seed N --count 1 --native --seconds 10` for each of the 121
changed among the first 900 accepts every program and compares 41,376
compiled runs, at both widths, with 20,688 runs of the oracle, with no
finding. No hosted campaign compiles programs of slice 5, so these runs
are of an Apple M2 alone.

The audit of slice 5 was drawn again (`v2/tests/audit/slice5.txt`): six of
the first forty programs changed (seeds 1, 6, 12, 16, 27 and 38), 22 pairs
left the draw and 22 of the changed programs came in, of 150 draws (148
before; `resolve` refused 31 where it refused 25, and the checker rejected
19 where it rejected 23). Twenty are ordinarily equivalent and two, of
seed 12, valid. Seven of the 22 change a statement that no run reaches:
five follow the `invalid` of bytes that are well-formed, and two an exit
that a callee declares and never takes. The checker knows neither, and
checks the changed statement. The demonstration that an equivalent mutant
can ask for other storage was of seed 27, whose program changed; the suite
keeps the old program (`v2/tests/audit/unused_vector.core`) and holds the
demonstration on it.

What is not done. A text that may be lent is seldom there when a view is
drawn. The two mutation kinds were run on the six changed programs of the
first forty and on no later seed. The generator writes neither view in a
program of slices 1 to 4, and gives neither to a host or to a spawned
member on purpose.

### 16.218 The validator of `as_text` reads thirty-two letters at a time and a sequence by its first two bytes, 15 December 2026

Section 16.216 left a gap: on an Arm Neoverse-N2, bytes read as text
took 1.24 to 1.29 times the time of Rust's `from_utf8` where every scalar
has four bytes. `@vn2_utf8_prefix` (`codegen/utf8_prefix.ll`) is written
again; what it gives is unchanged, the length of the longest well-formed
prefix, and so is every other part of the operation.

- Letters: sixteen bytes are tested for a high bit, as before; where they
  have none and sixteen more are left, thirty-two are tested at a time
  while none has one, then sixteen once more, then bytes one at a time.
  The branch after the first sixteen has weights that place the bytes
  read one at a time next in the code, so that a text of fewer than
  thirty-two letters takes no branch more than it took.
- A scalar of three bytes: the first two bytes as one number are `E0 A0`
  at least and none of `ED A0` to `ED BF`, and the second and third each
  begin with the bits 10, which one mask tests in both. A scalar of four:
  the first two as one number are `F0 90` to `F4 8F`, and one mask tests
  the other three. Before, the first byte chose two bounds for the second
  and each later byte was tested alone. A scalar of two bytes is read as
  before.

The cause of the gap was not found by reading: for a scalar of four
bytes the code of the first validator runs 29 instructions and takes 4
branches on the Arm machine, and that of `from_utf8` 31, 5 and a load
from a table. Six variants were timed instead, on an Apple M2 and in
four hosted runs that drew four processors (`experiments/bytes_as_text`,
whose README has each variant with its figures and its verdict, the
tables and what is still open). The first validator had more gaps than
the one that began this: 1.35 to 1.39 on a Neoverse-V3 for letters at
4,096 bytes and more, and 1.08 to 1.43 for scalars of four bytes on an
AMD EPYC 9V45 and an EPYC 7763.

With the validator of this section, against the first in the same
session, as times of Rust's:

- scalars of four bytes at 256 bytes and more take 0.94 to 0.95 on the
  Neoverse-N2 (1.23 to 1.29), 0.89 to 0.91 on the EPYC 9V45 with Clang 18
  (1.28 to 1.41), 0.98 to 1.00 on the EPYC 7763 with Clang 15 and with
  Clang 18 (1.13 to 1.33) and 0.83 to 0.86 on the Apple M2 (0.99 to
  1.04);
- letters at 256 bytes and more take 0.39 to 0.73 on all of them (0.54 to
  1.03), and sixteen letters what they took or less;
- the worst of the 26 cases is 1.00 on the Neoverse-N2 (1.29), 0.93 and
  1.20 on the EPYC 9V45 with Clang 18 and Clang 15 (1.41 and 1.19), 1.04
  and 1.05 on the EPYC 7763 (1.33 and 1.17) and 1.06 on the Apple M2
  (1.08).

**Open.** On the EPYC 9V45 with Clang 15, scalars of four bytes take 1.08
to 1.20 times Rust's time, as they did (1.08 to 1.19); the same machine
code takes 0.98 to 1.00 on the EPYC 7763. No hosted run with this
validator drew a Neoverse-V3: a variant with the same loops took 0.82 to
0.84 there for letters, and 1.21 to 1.24 for scalars of mixed widths at
65,536 bytes, where the first validator takes 0.94 to 0.96. Two cases are
slower than with the first validator by more than 3% in both rounds of a
session, both of mixed widths at 65,536 bytes, where a processor has
learned part of the widths from the calls before: one scalar in eight of
two bytes on the Apple M2 (0.99 to 1.06, from 0.91 to 0.99) and equal
shares of one to four bytes on the EPYC 9V45 with Clang 15 (0.80 to 0.82,
from 0.57 to 0.58). The study measures both patterns at 1,048,576 bytes
since this checkpoint: there the two validators differ by 0.05 at most.
A loop whose IR is unchanged took 9% and 15% longer on the two Arm
processors when another variant moved it by 8 bytes, and nothing in the
module fixes where a loop begins; the README lists the next experiments.

`experiments/bytes_as_text/variants/check.c` compares a validator with
the table of [E-AsText] read byte by byte: every first and second byte
with sixteen chosen third and fourth bytes after 0 to 97 letters, cut
after one to six bytes, and letters of every number to 150 at eight
alignments with a byte that is no letter, or a scalar and such a byte,
at every position. The validator of the tree and each of the seven kept
files agree with it on all 1,518,868,016 cases; with one bound of the
tree's moved by one (`E0 9F` begins three bytes), 40,320 differ.

The table test of section 16.216 holds more (`v2/tests/as_text.rs`): a
sequence stands between letters in seventeen ways where it stood in
seven, so that it lies in each of the four words of the thirty-two that
are tested after the first sixteen, at the head of the thirty-two after
them, in the second word of the sixteen tested once more, and just past
what was tested; and five more ill-formed sequences have a byte
of neither bit where a byte follows (`3F` as the second or third of
three and as the second, third or fourth of four). It is 1,176 runs (451
before), which compiled code ends as the oracle and the erased semantics
do at both widths, unoptimized and optimized. The C caller lends letters
of every number to a hundred (fifty before) that end where a page that
may not be read begins.

Sixty-six breaks of the validator, one for each constant, test and step
of it (the list is kept with the batch's records): 61 failed a test at
first. The five that did not each let a byte of `00` to `3F` follow in
one of the five places that a mask tests; the table had `7F` and `C0`
there, the bounds of the first validator's comparisons, and `7F` has the
second of the two bits. With the five rows all 66 fail. Seven of them
read past the bytes lent and give every answer right; only the C caller's
bytes at the end of a page see them.

Found with it: `v2/tests/as_text/host.c`, the C caller of section 16.216,
did not compile on Ubuntu 22.04, where glibc 2.35 declares `MAP_ANON`
only under a feature macro and the suite compiles hosts as ISO C. The
strict workflow runs on Ubuntu 24.04 and had not seen it; a hosted job of
this checkpoint on 22.04 did. The host defines `_DEFAULT_SOURCE` first,
and the three later hosted jobs on 22.04 built it and passed the ten
tests.

Compiled code agrees with the oracle on the generated programs that
reach the validator: `vn2 fuzz --slice 5 --seed N --count 1 --native
--seconds 10` for each of the 121 programs among the first 900 that the
generator of section 16.217 changed accepts every program and compares
41,376 compiled runs, at both widths, with 20,688 runs of the oracle,
with no finding, the counts of that section. These runs are of an Apple
M2 alone, since no hosted campaign compiles programs of slice 5.

Not done here: the measurements of the adopted validator are of the
study's variant file, which is the file of the tree without its comments,
built on a branch; no run measured the committed tree itself. The
generator and the mutations are as section 16.217 left them.

### 16.219 A binary heap with places in the library, 15 December 2026

For the queues of a tube the author chose binary heaps, as the original
has them, in a generic module of the library (14 December, plan phase 5).
The module is `library/heap.rails`. Its interface is the implementer's and
the author had not confirmed it when this section was written; the author
confirmed it on 15 December 2026.

- **The order and the slot.** A rule implements the trait `placed`:
  `compare(rule, left, right)` with the alternatives `before`, `equal`
  and `after`, as `comparator` of `ordering.rails` has it, and
  `slot(rule, value)`, which gives a number that no other item of the heap
  has. A type parameter has one bound, so the trait repeats `compare`.
- **The heap and the places are the caller's.** The heap is a vector of
  items, `&~[order.item]`, in which no item is before its parent, the item
  at half its index, so that the least stands first; the caller reads it
  as any vector. The places are a second vector, `&~[usize]`: `places[s]`
  is the index of the item whose slot is `s`, and `usize.max` after that
  item was removed. Several heaps can share one vector of places where an
  item is in one of them at a time, which is what a job of the original
  has: one index, in the ready heap of its tube or in the delayed one. An
  item whose slot is past the end of the places has no place kept, so
  with no places the module is a queue of priorities and nothing more.
- **The operations.** `insert(heap, places, rule, value)`;
  `pop_least(heap, places, rule)` with `item {value}` and `empty`;
  `remove(heap, places, rule, slot)` with `removed {value}` and `absent`;
  `remove_at(heap, places, rule, index)`, which asks that the index is
  within the heap. `remove` gives `absent` unless the slot has a place,
  the place is within this heap and the item there has the slot: a place
  that another heap wrote is never taken for one of this heap. The module
  has no operation that changes the order of an item where it stands; the
  item is removed and inserted.
- **Items move by the checked exchange `swap`** (section 16.82), since
  generic code cannot ask that an item is `copy` (review, RS1): the module
  takes any type of item, and pays for it (below).

What the checker proves of the module, and what it does not. Every index
is within its vector: each `out_of_bounds` of an exchange and the `empty`
of the removal are `⊥`, and `vn2 check v2/library/heap.rails` validates
832 certificates. Each alternative ensures the lengths: one item more
after `inserted`, one less after `removed` and `item`, the same after
`absent`, an empty heap before and after `empty`, and the same number of
places after each. A caller reads on from these with no test, and
`churn_library` of `experiments/collections_review/job_queue` has no
alternative for a broken queue, as the study's own heap had. That the
least item stands first and that a place is the index of its item the
checker does not prove: the contents of a collection are outside the fact
logic. The test holds them.

`v2/tests/library_heap.rs` has three tests.

- A driver (`tests/library_support/heap.rails`) plays steps on two heaps
  that share their places: insertions, removals of the least, by slot and
  at an index, and moves of the least job from one heap to the other. The
  test draws 108 lists of 12 to 48 steps, with one, three or a thousand
  priorities, with places for none, half or all of the slots, and with a
  rule that reads the ids or holds jobs of one priority equal. The module's
  algorithm written again in Rust foretells the order of each heap and
  every place at the end, and each id taken. Beside it the test keeps what
  each heap holds as an ordered set and checks after every step, with no
  knowledge of the algorithm, that each heap holds its members and no
  other job, that no job is before its parent, that the places are those
  of the jobs whose slot has one, that a job taken is the least, and that
  a removal by slot gives the job where the heap holds it and its slot
  has a place, and nothing otherwise. The runs take each of 21 ways
  through the module at least once, which the test asks: among them a job
  that rises after a removal, a place past the end of the heap asked, and
  another job at the place. The oracle and the erased semantics agree on
  the 111 runs of the file, and compiled code gives the 108 ends at 32
  and 64 bits, at `-O0` and `-O2`.
- `remove_at` with an index that may be past the end is refused ([P3])
  and its run is stuck.
- A caller, `lengths`, reads the heap and the places after each operation
  by the lengths ensured alone. With one insertion less its call of
  `remove_at` is refused ([P3]); with one removal less, or with no
  insertion, a `⊥` may run ([P6]); each with its stuck run.

Each of 65 breaks of the module fails a test: every comparison turned or
answered otherwise, every index and child chosen otherwise, every place
not written or written wrong, each test of `remove`, and each length
ensured left out. 64 did at first. The last, `pop_least` ensuring nothing
of the places where it takes a job, survived until `lengths` read a place
after its last removal. The checker refuses 20 of the 65 before any run,
7 in the module and 13 in `lengths`; the other 45 check, and only a run
shows them.

Measured on an Apple M2 under load, in the study's workload
(`experiments/collections_review/job_queue`, its README has the tables):
the module takes 0.961 to 1.038 of the time of the same generic heap in
Rust, and allocates as often. **It takes 1.07 to 1.64 times the time of
the study's own heap in five cases of six** (0.76 in the sixth), and 1.01
to 1.29 times that heap's time in Rust, more than 1.2 times in one case
(1.286, equal priorities at depth 16). The study's heap is written for
one `copy` type of item and holds the moving item in a name. In Rust the
generic heap with the item held takes 0.78 to 0.94 of the time it takes
by exchanges; the same in Villanelle needs a bound on the type parameter
and is not measured. One machine and one compiler of each kind; no hosted
runner measured it.

The module belongs to the certificates of the library
(`tests/library_certificates.rs`, eleven modules). The forged goal of
that test is now sought in the part of `membership.rails`, which is no
longer the first module of the list.

### 16.220 Cells: read and run, and not yet checked or compiled, 15 December 2026

For the connections of the port of phase 8 the author chose tasks that
share its queues through a feature designed for that, and accepted the
three parts of the [proposal](sharing-proposal.md) (14 December 2026; plan,
phase 5). This is the first, the cell: `cell⟨τ⟩` holds one value,
`cell(e)` makes one, `contents(e)` consumes one for what it holds, and an
opening `&~open(p)` borrows the contents exclusively through any borrow of
the cell, a shared one too ([E-Cell], [E-Open], [B6], section 6.1, [W16],
[T1], [C1], [L1], [L3], [L4] of the core; [S3], [I7] of the fact logic;
section 4.3 of the surface). The names and the form are the
specification's (core section 11).

**This is the first of two steps, and the cell is not done.** The core
text, Rails, the oracle and the erased semantics have it. The checker and
compiled code do not: each refuses, by name, every program that uses one.
The loan rules that the core gives a cell ([L1], the three writes of [L3],
[L4], and when the contents of two cells are one place) are written in the
specification and built nowhere, so no program with a cell is checked and
no claim of the core about one is held by a test. The generator writes no
cell.

- **Reading.** The core text reads the type `cell⟨τ⟩`; the three forms are
  calls in the syntax tree, as `bytes(p)` is. `resolve` reads them as the
  forms where no function, no generic function and no callable parameter
  has the name (`Typer::is_cell_form`): `typed::Expr::Cell` and
  `Expr::Contents`, and for an opening the last step of the place of an
  exclusive borrow (`PlaceStep::Open`, `Typer::open_place`), a mutable
  place whatever the place of the cell is. It refuses by [C1] a shared
  opening, the contents anywhere but under `&~`, an opening of an opening,
  a clone or a comparison of a cell, a conditional whose branch consumes
  one, and every form in a formula; by [W5a] `contents` in a function or
  a lambda; by [W16] a cell in the signature of an extern control; by [T1]
  a cell in a `copy` struct and a struct that holds itself in one; by [W6]
  a borrow in a cell.
- **The oracle.** A cell is the value it holds, as a box is, and its
  contents are a place of their own, the step `RuntimeStep::Contents`:
  `RuntimePlace::contains`, which is "lies within", stops at that step,
  and `RuntimePlace::reaches` does not. `TagTable::open` is [B6]: a read
  access to the cell through the tag that reaches it, then the death of
  every live tag whose place the contents reach (`Access::Open`; a stuck
  run says "another opening of its cell ended it ([B6])"), then a fresh
  exclusive tag at the contents, a child of the tag that the cell was
  reached by. At a write, `TagTable::access` ends the tags that the
  written place reaches and does not hold. No tag is kept with a cell,
  where the plan of this step had one: so an opening made through an
  exclusive borrow of the cell ends when that borrow does (core, section
  11). An opening is counted as `E-Open` and `B6`, and each `cell(e)` and
  `contents(e)` as `E-Cell`.
- **The erased semantics.** A cell is its value and an opening the place
  of the cell with the step; `cell` and `contents` consume their operand.
- **Rails.** `cell<t>`, `cell(e)`, `contents(e)`, and `~open(p)` where an
  exclusive borrow is expected, bound with its type
  (`Elaborator::is_cell_form`). The operands of `cell` and `contents`
  carry the marks of [U11]; a bind with no written type takes the type of
  a cell of literals and of what `contents` gives; generic declarations
  unify, substitute and close through a cell. A control with the name of
  a form is called by a decision and by the bind whose whole value it is
  ([U6]), and hides the form nowhere else; a function of the name is
  called.
- **The two refusals.** `check::CELLS_NOT_CHECKED`: the checker refuses a
  function, a named boundary and a control that uses a cell, in its
  signature or in its body (`Program::control_uses_cell`,
  `unit_uses_cell`, `typed::cell_form_occurs`), before any rule meets
  one. `codegen::cells_not_compiled`: `emit_llvm`, the native harness and
  `vn2 emit-c` refuse the program and name the first declaration that
  uses one (`Program::first_use_of_a_cell`). A control of the same
  program that uses no cell is checked as before.

`resolve` also refuses, by [W16], a cell in the key type of a map, in a
field declared before the struct that holds the cell too (`cell_key_in`):
an opening would change a key where the map keeps it, through the borrow
that `entry_at` gives. And Rails refuses a trait implemented for a type
that holds a cell, or with an associated type that does
(`Instances::add_implementation`, `written_type_holds_cell`): generic code
takes a control of a trait for a function of what it is given. The draft
of this step accepted both; neither had a run, since the checker accepts
no cell.

`v2/tests/cells.rs` (11 tests) runs `v2/tests/cells/e_cell.core`: 38 runs
of 34 controls, 21 of them compared with the erased semantics and 17 stuck
(13 by `X4 B1`, two by `X2 E-Var`, one each by `X5 E-Scope` and
`X5 E-Temp`). The file has a cell made, opened, written and opened again;
an operation and a host given an opening; two cells in two names, in two
fields and in two elements, where equal indices are one cell; an opening
through a shared borrow made before another opening; a control that is
lent a cell and opens it, and its caller after it; a cell lent exclusively
and assigned whole; a cell in the contents of a cell; a box of a cell and
a cell of a box; a cell as the value of a map; a cell of a resource,
consumed for it or left; a conditional that chooses between two cells
built for it; and two tasks that share a cell, in two orders of turns.
Each stuck control is held to the oracle's words for what ended its
borrow: another opening, an assignment, a move, an exclusive borrow, a
shared borrow of the cell under an exclusive one, a change of shape. The
test counts by hand, from the file, the openings (62, `E-Open` and `B6`)
and the cells made or consumed (59, `E-Cell`). A second test holds
`contains`, `reaches` and `overlaps` to section 6.1 on places written out.
The checker is asked of each of the 34 controls and refuses each by the
name of the refusal, and a use of a cell is found where it stands alone:
in a parameter, in a payload field that no exit gives, in a field of a
struct at depth, in a local, in an expression, in the name of a payload,
in a loop parameter; in the result of a function and in its parameter; in
a parameter, the body and the contingency of a named boundary. Compiled
code refuses the same programs and names the declaration, in a module, in
the harness and by `vn2 emit-c`, which the test runs. 39 programs are
refused where they are read, each by its clause and its words.
`cells.rails` reads, runs (4 runs, all compared) and formats to itself:
two connections that put and take through a cell that a set lends them,
with the jobs left in the queue telling the two orders of turns apart; a
generic struct of cells; a bind with no written type of a cell of literals
and of `contents`; and two generic controls, one lent a cell and one given
an opening, whose type parameter is found in the contents. Two more tests
hold the names: a declared function, a generic one and a callable
parameter of the name of a form are called, in the core and in Rails; a
control of the name is called by a decision and by its bind, and stands
beside the form.

**RO23**, found here and closed (review, section 6): a generic function
named `bytes` was taken for the byte view of section 16.215 and its calls
refused; `Typer::is_byte_view` asks the generic declarations too. The
test `a_generic_function_named_bytes_is_called` makes `byte_views.rs` 11
tests.

**Breaks.** 76 breaks of the code of this step were written, each one
change at one place of `v2/src`, and run against `cells.rs` and
`byte_views.rs` as they stand: 69 fail a test and 7 pass every test. Of
the 62 written with the first draft, 47 failed a test at once. Nine of the
other 15 showed a test that was missing, and each has one now: a run that
consumes one cell twice in the operands of an operator; a callable
parameter named `open` beside an opening; a move mark on the argument of a
function; a payload field of a cell type that no exit gives; a function
whose result alone holds a cell; and in Rails a generic control that is
given an opening, a bind with no written type of a cell of literals, a
type parameter found within a cell, and a function of the name of a form
whose result a bind with no written type needs. Of the 14 written for the
code added since the first draft (the key of a map, the trait, the
signature of a function), 12 failed at once and one asked for a variant
declared after the map that holds it.

The seven that pass change nothing a program can show, and stay:

- *a parameter of a cell type is no use of a cell*, *the checker reads a
  boundary that takes a cell* and *compiled code does not ask the
  parameters of a boundary*: the parameters of a defined control and of a
  boundary are names of its body, where the same question finds them, and
  an extern control has no cell in its signature ([W16]);
- *an opening is no form of a cell*: the place of an opening starts at a
  name whose type holds a cell;
- *the checker does not ask the body of a function*: a function builds a
  cell only into its result, whose type then holds one, and `contents`
  stands in no function ([W5a]);
- *in Rails a form of a cell hides a callable parameter*: the type of a
  call of a callable parameter is found before the forms are asked, and
  such a call gives no value that holds an obligation, so [U11] asks no
  mark of its operand;
- *a key that holds a cell is not sought within the key of a map*: a key
  type with such a key within it holds a cell itself. The same branch was
  dead in the search for a float in a key.

### 16.221 The checker's rules for a cell, 15 December 2026

The second step for the cell of section 16.220: the checker has the rules
that the core and the fact logic give one, and no longer refuses a
program that uses a cell by name. **The cell is still not done.** Compiled
code refuses, by name, every program that uses one
(`codegen::cells_not_compiled`, section 16.220), the generator writes no
cell, and the promise and `await first` are neither specified nor built.

- **The fact logic.** A cell has a sort of its own (`SortTag::Cell`,
  [S3]). An opening is a logical name of its own for the contents, of
  which nothing is known (`check::translate_opening`, [I7]), and so are
  `cell(e)` and `contents(e)`. The name of an opening is read and written
  as a borrow that arrives as a parameter is: it abbreviates no place
  (`check_bind`), a write through it renames nothing (`write_place`
  returns for a place that opens, and `expr_loan_roots` gives an opening
  no roots). A control whose signature holds a cell is not pure
  (`Control::is_pure`, [I10]), so `resolve` gives none for a parameter of
  control type ([W14]).
- **Ownership.** `cell(e)` and `contents(e)` consume their operand as a
  box does, and what either gives where it is only read is a temporary
  value ([O2], [O3a]).
- **The loan rules.** The contents of a cell are a place of their own in
  the loan pass: `LoanRoot::Contents`, with the place of the cell and its
  cell type, which `place_to_loan_place` gives for the place of an
  opening. Two such places overlap where the two cells are taken for one
  (`one_cell`, section 7.5 of the core): their types are equal or one
  mentions a type parameter (`one_cell_type`), and the places of the
  cells overlap or their roots do not tell them apart (`told_apart`: two
  names that own, or two places behind one borrow name, are told apart).
  They overlap no place of a name. [L1]: an opening reads its cell, is an
  exclusive loan on the contents, and holds the loans of the borrow name
  through which the cell is reached (`reached_through`). [L3] (a) and
  (b): `check_command_cells`, after the operands of a decision, a capture
  and a `spawn`, for a command that waits and for each cell type that an
  operand gives a shared way to (`Program::cells_shared_by`, in the
  contents of a cell too). [L3] (c): `check_cells_written`, with every
  write, for the cells in the place written and for those taken for one
  of them (`Program::cells_within`). [L4]: a loan on the contents of a
  cell is on no place behind a parameter, so no borrow from an opening
  leaves its control.

**Two corrections of the specification, found while the rules were
written.** Each was a program that the oracle and the checker were asked
about before the tests were pinned.

- *The supervision of an `async boundary`* (RC55, review section 5).
  [L3] (a) named the `await` alone. The body of an `async boundary` waits
  in the task that supervises it ([E-Supervise]), so an opening held
  across `supervise` is dead where a member that had the turn opened the
  cell. The oracle found the run
  stuck (X4, [B1]) and the checker accepted the control. (a) counts the
  supervision too now (core section 12, the fact logic's entry 40), and
  the loan pass asks it at `Command::Supervise` of a boundary that is
  `async`. A boundary is given no way to a cell, since its parameters own
  what they hold, so (b) has nothing to ask there.
- *A control of a capability that is lent a cell* (RS26, review section
  8). [W16] kept cells out of the types that implement a capability and
  out of its associated types, for the reason that generic code takes a
  control of a capability for a function of what it is given. A control
  of a trait with a parameter of the type `&cell<u32>` could open the
  cell all the same. The crate refused such a trait only where a generic
  declaration was bound by it, and in the words of the rule for an extern
  control, since the abstract instance holds the controls of a bound as
  signatures. [W16] names the signature now, and the reader refuses the
  trait where it is declared (`surface::elaborate`, after the traits are
  taken).

Two errors of the checkpoint before were found the same way. The Rails
file `cells.rails` had two generic controls that the checker refuses in
their abstract instances, which section 16.220 could not see while the
checker refused every cell by name: `store<t>` assigned through `&~t`,
which drops a value of the parameter type ([O4]), and `trim_to<t>` dropped
what it popped ([O5]). `store` pushes to a vector in the cell now, and
`trim_to` gives back what it cut; two runs of the file have other results
for it. Two sums of the file on the contents of a cell add with `+%` now,
since nothing is known of the contents at an opening, and its
`connection` has a precondition on the number it multiplies, which [P5]
asks of any product. And seven controls of the clause file added one to
the contents of a cell with `+`, which [P5] refuses since nothing is
known of them at an opening: they add with `+%`, `member` and
`connection` have a precondition on the number they add to, and
`in_a_map` exits by a second alternative where it had `⊥` after the
decisions on its map. No result of a run of the clause file changed.

**The clause file, held against the oracle.** `v2/tests/cells/e_cell.core`
has 70 controls and 63 runs, 36 controls and 25 runs more than in section
16.220: 31 runs end and are compared with the erased semantics, and 32
are stuck, one in each of 32 controls. `v2/tests/cell_rules.rs` asks the
checker of each control (`check::check_each`) and holds the verdict
against the oracle's:

- 31 controls with a stuck run are refused, each by a clause that
  excludes its stuck state and in the words written for it in the table
  `REFUSED`: 27 by [L3] (6 an opening against an opening, 6 by (c), 3 by
  (a), 8 by (b), 4 by the loans that an opening reads under or inherits),
  and one each by [O5] and [O3a] and two by [O2].
- 34 controls with no stuck run are accepted.
- 3 are refused with no run stuck in them (`ASKS_MORE`):
  `another_of_the_type`, where (b) goes by the type of the cell and takes
  the cell that is given for the one that is open; `another_assigned`,
  where (c) takes a cell behind a borrow name and a cell of a name that
  owns for one; and `gives_both`, whose run is stuck in the control it
  calls, which it gives a borrow from an opening together with a way to
  its cell.
- One pair: `leaks` gives a borrow from an opening out and is refused by
  [L4] with no run stuck in it, and its caller `takes_a_leak`, in which
  the run is stuck, is accepted.

**Programs of their own** (`cell_rules.rs`, 15 tests with that of the
clause file; each program runs in the oracle, and each that is accepted
has certificates that the kernel validates):

- *[I7].* A sum on the contents at an opening is refused by [P5] though
  the one run ends; it is accepted after a test of the contents and after
  a write through the opening. The next opening knows nothing of either,
  and two programs show why: a control that was lent the cell wrote
  `u32.max` in between, and the sum is stuck (X7). `contents(e)` knows
  nothing of what `cell(e)` was given, with the same stuck run. A write
  through an opening, an opening lent to an operation and a control that
  is lent the cell leave what is known beside the cell known.
- *[I10].* Two decisions on a control that is lent a cell, with a control
  that opens the cell between them, take two alternatives: the arm that a
  pure operation would make impossible runs (X6), and [P6] refuses it. The
  same two decisions on a control that is lent a number are accepted with
  the arm. A control that is lent a cell is refused for a parameter of
  control type ([W14]).
- *[L3] (a) for a boundary.* The program of the first correction above;
  the same with the opening not used after the supervision, and with a
  boundary that is not `async`, are accepted.
- *Where the loan of an opening goes.* A member that is given an opening
  keeps it while it waits; another member, given a way to the cell
  before, opens it, and the run is stuck in the first member, which the
  checker accepts: its owner is refused where it first waits, since the
  set holds the loan. So is the owner that opens the cell itself. A view
  that holds an opening, and the payload of a loop that an opening
  leaves, are stuck and refused where the cell is opened again.
- *[S3].* No verdict shows the sort of a cell, since a cell is compared
  with nothing ([C1]): the test asks `SortTag::from_type` for a cell of
  `u32`, a cell of `bool` and a number.
- *What `cell(e)` and `contents(e)` are given.* Each consumes its operand
  with or without the move mark ([E-Cell]). `cell(xs)` while a borrow of
  `xs` is used after it, and `contents(common)` while an opening of
  `common` is, are stuck (X4, [B1]) and refused by [L3], the second as a
  write to the contents of every cell in the place.
- *[L2a].* The contents of a cell are outside a loop where the cell is:
  an opening of such a cell that a parameter of the loop receives through
  `↑` is held from the start of the next iteration, where the body opens
  the cell again, and the run is stuck. With the parameter passed on, the
  program is accepted.
- *[L4].* An opening, and a view that holds one, given out through an
  exclusive borrow of the cell are refused though no run is stuck: the
  rule is the specification's and asks more here. A borrow of the cell
  itself leaves, and its holder opens it.
- *What is no write to the contents.* An exclusive borrow of another cell
  that a name owns, and a move of a view that holds a shared borrow of a
  cell.
- *A built-in operation.* A second `get` on a map of cells while a cell
  of it is open is refused by (b), though the run ends and no built-in
  operation opens a cell: (b) counts an operand of every operation. `len`
  of the map is a function ([W5a]) and is accepted.
- *A type parameter in a cell type.* A generic control with a cell of its
  parameter type and a cell of `u32` is checked once, at an abstract type
  ([U24]). With both openings live, in either order, or with a way to one
  given while the other is open, the abstract instance is refused by
  [L3], where the instance at `string` is accepted and its run ends; at
  `u32`, given one cell twice, the run is stuck and the instance is
  refused too. The handoff note of this checkpoint said that the rule
  shows only in a declaration bound by a trait: that was wrong, the probe
  had asked the instances alone.
- *The Rails file* is accepted with the abstract instances of its three
  generic controls, 291 certificates in `vn2 check`.
- *A named boundary* that owns a cell, in a parameter, in its body and in
  its contingency, is accepted and runs; a cell moved into one while it
  is open is stuck and refused by (c).

`v2/tests/cells.rs` (10 tests) has the oracle's side as before, with what
ended the borrow of each of the 28 controls stuck by [B1], and the counts
of the rules by hand: 117 openings and 97 cells made or consumed. The
test of the checker's refusal by name is gone, and a fortieth program is
refused where it is read: a function that gives a cell which is no place
for a parameter that borrows ([C1]). The programs that showed a
cell in each position are accepted by the checker and run now, and
compiled code still names the declaration it refuses each for.

**What the rules ask beyond what a run needs.** Each is pinned by a test
above.

- Nothing is known of the contents at an opening, so arithmetic on them
  needs a test, a write or an operator that cannot be stuck.
- (b) and (c) go by the type of the cell, and (c) takes a cell behind a
  borrow name for a cell of a name that owns. (b) counts the operands of
  a built-in operation as it does those of a control, so a map of cells
  is not read by `get` while one of its cells is open. No program was found in
  which the second clause of (c) alone excludes a stuck run: a write to a
  place that holds another cell reaches an open one only through a borrow
  that the ordinary rules or (b) already refuse. It is the overlap rule of
  section 7.5 applied to a write, and is kept as the specification has
  it.
- (a) refuses a set that holds an opening where its owner waits, though
  the member that holds it may be the only one with a way to the cell.
- [L4] refuses a borrow from an opening that leaves through an exclusive
  borrow of the cell.
- An instance of a generic control at a type that holds a cell is held to
  the rules by the types of the instance: `beside<t>(x: &t, c: &cell<u32>)`
  opens `c` and passes `x` on, its abstract instance is accepted, since a
  type parameter by itself holds no cell, and its instance at
  `cell<u32>` is refused by (b) though the control that `x` goes to
  cannot open it. A generic declaration that the check accepts can so be
  refused at an instance, which the core says of (b) since this step.

**Breaks.** 49 breaks of the code of this step were written, each one
change at one place of `v2/src`, and run against `cells.rs` and
`cell_rules.rs` as they stand: 48 fail a test and one passes every test.
As first run, 43 failed a test, one did not compile and five passed.
Three of the five showed a test that was missing, and each has one now:
*a cell has the sort of its contents* (the test of [S3]), *cell and
contents read their operand* in the loan pass (the test of the move
without the mark) and *the contents of a cell are never outside a loop*
(the test of [L2a]). The fourth, *a write through an opening renames the
root of its cell*, removed a guard of `write_place` that a second guard
repeated in `functional_update`: the second is `unreachable!` now, and
four tests fail with the first removed. The break that did not compile,
*every opening is one name*, fails the first test of [I7] as repaired.

The one that passes changes nothing a program can show, and stays: *a
function drops a cell of the kind `must`*. The arm refuses a cell that a
function makes and does not consume, as the arm of a struct does. A
function can make such a cell, of an empty vector of a resource, and
every position that takes it consumes it: nothing reads a cell that is
no place, since an opening is no expression, the argument for a borrow
parameter is a place and a cell is compared with nothing ([W5a], [C1];
the refusal of such an argument is among those of `cells.rs`).
The reason first recorded for it, that no value of the kind `must`
stands in a function, was wrong: a struct that holds such a cell, read
for another field, is refused by the arm of the struct.

**The search for programs without a cell.** The first 300 programs of
each of slices 2 to 5, none of which holds a cell, were checked with the
checker of section 16.220 and with this one (`vn2 fuzz --slice N --seed 1
--count 300 --seconds 10`, release builds): the four reports are
byte-identical, the line of the search included (55,965 queries and
5,468,771 nodes of diagrams in slice 2, 49,904 and 3,359,295 in slice 3,
83,407 and 4,908,844 in slice 4, 89,326 and 7,545,568 in slice 5). What
the checker asks of a program without a cell did not change. The
campaigns on this code are in the review (section 3, checkpoint 170).

Not done, and where it stands: compiled code for a cell (a cell is its
value, an opening the same pointer, and a parameter that borrows a cell
may be neither `readonly` nor `noalias`); the generator, which writes no
cell, so no campaign reaches these rules; the promise and the future and
`await first`, which the core does not have; and the questions of the
names and of a shared opening, which are the author's
([proposal](sharing-proposal.md), section 8).

### 16.222 Cells in compiled code, 15 December 2026

The third step for the cell of sections 16.220 and 16.221: compiled code
has cells, and refuses no program for one. **The cell is still not
done**: the generator writes none, so no campaign reaches a compiled
cell, and the promise and `await first` are neither specified nor built.

- **What a cell is in compiled code.** The value it holds, where the cell
  is ([E-Cell]): a `cell⟨τ⟩` has the LLVM type, the size and the
  alignment of a `τ` (`llvm_ty`, `type_size_align`), `cell(e)` and
  `contents(e)` are the value of `e` (`emit_expr`), and the step of an
  opening adds nothing to the address of its place (`emit_place_ptr`,
  [E-Open]): an opening is the address of the cell, through whatever
  borrow led to it. A cell costs nothing at run time, as the proposal
  asked.
- **A borrow of a cell is an address.** A shared borrow of a vector or of
  a text is its data and its length (`is_slice`, section 16.61), and a
  shared borrow of a cell of one is not: an opening made through it
  appends, so `&cell⟨[τ]⟩` and `&cell⟨string⟩` are the address of the
  vector and of the text. That is why the cell stays in the types of the
  program that the backend reads. The first plan was to erase cells from
  the closed program before code is emitted, and it was dropped for three
  reasons found in the code: the erased `&cell⟨[τ]⟩` is a slice; the
  backend builds the types of borrows from the types of collections (the
  borrow that `get` gives of the value of a map, the fields that a
  variant decided by a borrow lends), so the owned type has to say `cell`
  too; and a name that is not `~` no longer keeps its value once the cell
  in it is a plain value, which two places of the backend rely on (below).
- **What compiled code owes a cell is what it owes the value.** The
  registry of types holds a cell type as itself (`intern_type`); its
  drop and its release call those of what it holds (`require_drop`,
  `require_release`, `emit_type_cleanup`), and so does
  its printer in the harness (`emit_printers`, `register_print_type`),
  which writes a cell among the arguments of a run as its value
  (`emit_harness_value_into`). No host control is given a cell ([W16]),
  so no place that a host names goes into one (`emit_host_place`).
- **Attributes.** A parameter that borrows a cell has the `align` and
  the `dereferenceable` of a borrow of the value (`borrow_attributes`):
  the storage is there for the call, and an opening writes it in place.
  `noalias` stays on exclusive borrows alone, where [L3] (b) holds it:
  no operand gives a shared way to a cell while an opening of one of its
  type is live. No module says `readonly` of what a shared borrow refers
  to. The one `readonly` of the backend, on the receiver of the guarded
  merge (section 16.96, `codegen/guarded_merge.rs`), is given for a
  receiver of the kind `copy`,
  which a cell never is ([T1]); and the merge meets no cell at all, since
  no control of a trait has one in its signature ([W16], RS26).
- **Values that the lowering keeps.** Two places compute early or read
  late what a name that is not `~` holds: the operands of an `↑` that
  are computed at the entry of the body (`loop_invariant_operands`,
  section 16.34) and the flags that a decision binds (`decided_flags`,
  RB31). Both take names and literals alone, and the contents of a cell
  are read by `contents(e)` or through an opening, which is neither: the
  operand `cell(contents(▾c) +% 1)` of an `↑` is computed at the `↑`,
  after the opening in the body wrote `c` (`goes_round`).
- **Interpolation.** A part that makes a cell of a name, or consumes a
  named cell for its contents, consumes the name as a box does, so an
  earlier part that read its text keeps a copy (`can_consume_name`,
  section 16.151): `$text_join(s, len([cell(s)]))` and
  `$text_join(q, len([contents(▾c)]))`, where `q` is an opening of `c`.
- **The C interface.** A parameter `&cell⟨τ⟩` is a pointer to a `τ`,
  and the header declares what a shared borrow refers to without `const`
  where a cell is within it (`Program::cells_within`): the callee writes
  there. A cell given by value is given by the address of its value, as
  every value that is no scalar, a cell of a scalar too. A struct is
  declared after the struct that it holds in a cell; a map in a cell, and
  a map whose values are cells, have their accessor functions, with
  `cell_<τ>` in the name (`type_word`, `c_map_types`). A C caller that
  lends a cell of a `bool` keeps 0 or 1 in it: the entry of the C
  interface copies a `&bool` in and out of the call
  (`emit_control_c_wrapper`), and a cell cannot be copied, since two
  borrows of one cell are one address.
- **Removed.** `codegen::cells_not_compiled` and what it asked
  (`Program::first_use_of_a_cell`, `unit_uses_cell`, `control_uses_cell`,
  `typed::cell_form_occurs`). Three expectations of the refusal are
  replaced. The two tests of `v2/tests/cells.rs` that held it expected an
  error by name for each program; `a_cell_is_compiled_wherever_it_stands`
  and `the_header_of_a_program_with_cells_is_written`
  (`v2/tests/cells_native.rs`) compile and run the same programs. The
  last line of `the_cells_of_the_rails_file_are_checked_with_its_generic_
  declarations` (`v2/tests/cell_rules.rs`) asked that `emit_llvm` fails
  for the Rails file, whose runs `cells_native.rs` now compares. The old
  expectation was right for a backend with no cells and is wrong for this
  one.

**RO24**, found with the first run that was given a cell, and closed. The
oracle refused every value of a type that holds a cell as an argument of
a run ("are not arguments of"): `Config::fits` and `fits_in_program`
looked through a box and not through a cell, against [E-Cell], by which
the values of `cell⟨τ⟩` are those of `τ`. The reader of the directives
of a file had the same gap, and an older one for a box: it took the type
of a float, of the elements of a vector, of the entries of a map and of
a captured outcome from the parameter only where no box or cell stood
around it, so `1.5` was "no value of `box⟨f32⟩`". Both look through
boxes and cells in any order now (`Type::held`, `script::written_as`).
No run was wrong: runs were refused. Test:
`a_run_is_given_a_cell_and_a_box_as_the_values_they_hold_ro24`.

Tests (`v2/tests/cells_native.rs`, eight; each run in the oracle, the
erased semantics and compiled code at both widths, unoptimized and
optimized, and a run of compiled code that does not free what it
allocated ends `undefined`, [R4]): the 31 runs of
`tests/cells/e_cell.core` that end (the other 32 are stuck, and compiled
code has no behaviour to compare there); the four of `cells.rails`, with
tasks that open one cell between their waits; the 17 of
`tests/cells/compiled.core`, a new file whose controls are all checked:
the release of a cell with its scope as a name, in a struct, a vector, a
variant, a box and a map, and where a fault unwinds; cells among the
arguments and the results of a run, by value and behind a borrow, of a
text, a vector and a `bool`; the borrow that `get` gives of a cell of a
vector, and the one a variant lends; a view of two cells; `pop`, `take`
and `swap` of cells; a cell of a cell; the loop and the two
interpolations above; and a control that opens the cells of a struct it
is lent, twenty times from a loop of its caller. A C caller
(`tests/cells/to_a_caller.rails`, `caller.c`) lends cells by their
addresses, two addresses of one cell among them, and reads what the
openings wrote, in a struct, a vector, a struct in a cell and two maps.
The test of the attributes reads the parameters in the IR.

Breaks (`mutants-cp1.log` of the batch): 32 written, one for each arm
above, for the four arms of a cell that the backend had and never
reached (`needs_drop`, `llvm_ty`, `type_size_align`,
`c_header_value_ty`), and ten for RO24. 31 fail a test. The one that
did not showed an arm that was not needed, which is removed: the
registry interned what a cell holds when the cell was interned, and each
request that looks it up interns it first.

The code of a program without a cell did not change. Of the 589 `.core`
and `.rails` files under `v2/tests` and `v2/library`, the backend of
checkpoint 170 (`6e07b415`) compiles 361, and `vn2 emit-llvm` gives each
of them the IR it gave before, byte for byte, at both widths (722
modules, 33.9 MB). Their headers (`vn2 emit-c`) differ by the one
sentence of the comment and by nothing else. Both backends refuse 224
files with the same message (223 files of rejections and a module that
one of them imports), and this one alone compiles the four files with
cells. In a release build, `vn2 fuzz --slice N --seed 1 --count 300
--seconds 10` prints for each of the slices 2 to 5 what it printed at
checkpoint 170.

Not done, and where it stands. The generator writes no cell, so the
campaigns compile none: what holds compiled cells is the files above. A
cell of a scalar that a C caller gives by value goes by its address (a
choice of this section, for the one rule; by value would be the other).
Nothing is measured: no kernel has a cell, and the cost that the proposal
puts at nothing is read from the IR, not timed. The promise, the future
and `await first` are neither specified nor built, and the names and the
shared opening are still the author's ([proposal](sharing-proposal.md),
section 8).

### 16.223 Generated cells, 15 December 2026

`vn2 fuzz --slice 5` writes cells (`v2/src/generate/valid/cells.rs`), so
the campaigns reach the cell of sections 16.220 to 16.222 in the oracle,
the erased semantics, the checker and compiled code. One program of
slice 5 in four has them (`Generator.shared`), and that choice and every
choice of a step come from a random source of its own (`shares`), so a
program without cells is the program it was: the first 600 programs of
each of slices 1 to 4 are the same bytes as before
(`vn2 fuzz --slice S --seed 1 --count 600 --show`), and of the first 900
of slice 5, 225 changed, the 225 that have cells. **The cell is still
not done**: no generated task shares one, and the promise and `await
first` are neither specified nor built.

**What a program with cells declares.** A struct of two cells and four
controls, of one integer type that the program draws:

```
struct shared_pair {first : cell⟨τ⟩, second : cell⟨τ⟩}
contingent control bump_shared(held : &cell⟨τ⟩, by : τ) ■ { done {now : τ} }
contingent control exchange_shared(both : &shared_pair) ■ { done {first : τ, second : τ} }
contingent control refill_shared(held : cell⟨τ⟩, by : τ) ■ { done {back : cell⟨τ⟩} }
contingent control append_shared(held : &cell⟨[τ]⟩, last : τ) ■ { done {count : usize} }
```

`bump_shared` opens the cell it is lent and adds `by` with `+%`;
`exchange_shared` opens both cells of the struct it is lent at once and
exchanges what they hold; `refill_shared` consumes the cell it is given
(`contents(▾held) -% by`) and gives a new one back; `append_shared`
pushes through the opening of a cell of a vector. The harness runs each
of them on its own too, with cells that it draws, and a run shows its end
and its events, not what it leaves behind a borrow. So each control gives
back what it wrote through its opening: the contents after the write, or
the length after the push. The first draft gave back nothing, and the
audit drew a mutant of it that removed the push of `append_shared` and
differed on none of 3,072 runs. The five declarations stand after every
other declaration of the program, so that the controls before them, and
the runs that the harness draws for those, are what they were: of the
225 programs with cells among the first 900, 83 have no
other statement with a cell, and each of those is the program it was with
the five declarations after it.

**Episodes.** In a program with cells a statement of phase 5 is, one
time in two, an episode: statements written together, whose cells and
openings are names that the environment of the generator never holds. The
environment has the loans of [L1]. It has neither the place `open(p)` nor
the three writes to the contents of cells that [L3] counts (an `await`,
an operand that gives a shared way to a cell, a write to a place that
holds one), so no other step may be given a cell or an opening. What an
episode gives the statements after it is one plain name read from a cell,
of which the generator knows what its type says and no more, as the
checker does: nothing is known of the contents at an opening ([I7]). The
values that go into a cell are literals from 0 to 100, which every integer
type has, and integer names of the body that are not lent; what is
computed in a cell is computed by `+%`, `-%` and `*%`, which are total.
There are four, drawn evenly:

- **A cell of a scalar**: `c : cell⟨τ⟩ := cell(e)`, bound with `~` half
  of the time, an opening `r : &~τ := &~open(c)` and a write `r ← r ∘ e`.
  Then one of four: nothing; `bump_shared(&c, e)`, after which the opening
  is dead ([L3] (b)); a shared borrow name `w : &cell⟨τ⟩ := &c` that is
  passed to `bump_shared` and then opened itself; or a write to the cell,
  `c ← cell(e)`, which is a write to its contents ([L3] (c)), where the
  name is mutable, and a second opening where it is not. The value comes
  back by `contents(▾c)`, by a new opening, or through
  `refill_shared(▾c, e)` and the contents of the cell that it gives.
- **A cell of a vector**: `c : cell⟨[τ]⟩ := cell([ē])` of up to two
  items, an opening and a `push` through it, half of the time
  `append_shared(&c, e)`; then the contents, or through a new opening the
  length or a `clone`.
- **The struct**: `s : shared_pair := shared_pair {cell(e), cell(e′)}`,
  whose two cells are open at once, since two places of a name that owns
  its value are two cells (core, section 7.5); each opening is written,
  one with what the other reads; half of the time
  `exchange_shared(&s)`; then one of the two cells is opened again and
  read.
- **A vector of cells**: `v : [cell⟨τ⟩] := [cell(e), …]` of two or
  three, one element opened at a literal index below the length of the
  literal ([P5]) and written, half of the time `bump_shared(&v[j], e)`,
  then an element opened and read. One element is open at a time: every
  index of one collection overlaps every other.

**Counts.** Of the first 900 programs of slice 5, 225 have cells and
142 of those at least one episode: 272 episodes, 69 of a scalar, 76 of a
vector, 59 of the struct and 68 of a vector of cells, with 558 openings.
They call `bump_shared` 77 times, `exchange_shared` 30, `refill_shared`
26 and `append_shared` 43, consume a cell by `contents` 83 times, write
to a cell 11 times and bind 28 shared borrow names of one. The cells of a
program hold one of the nine integer types, each in 19 to 35 of the 225.
Of the first forty programs ten have cells (seeds 15, 16, 18, 19, 21, 30,
32, 33, 39 and 40) and three an episode (18, 19 and 32). In a release
build, `vn2 fuzz --slice 5 --seed 1 --count 300 --seconds 10` accepts
all 300 programs and has no finding, on 57,408 runs where checkpoint 170
had 47,310; the search asks 93,222 queries (89,326 before) and builds
7,334,975 nodes of diagrams (7,545,568). The same command for slices 2,
3 and 4 prints what it printed at checkpoint 170.

**The harness gave a run the number 0 for a cell (RG20, found and closed
here).** `host::ValueDraw::value` draws the arguments of an entry and
the answers of a host. It had no arm for `cell⟨τ⟩`, and its last arm
gave the integer 0 for every type without one. No campaign had drawn a
cell. With the four controls above, every run of `append_shared` was no
execution: a build with the arm as it was gives each of the ten programs
with cells among the first forty 36 findings
(`vn2 fuzz --slice 5 --seed N --count 1`), every one of the kind `host`
and of that control, as `append_shared(0, 6)`, which ends
`not-an-execution: (0, 6) are not arguments of append_shared`, since 0
is no vector. The cells of the other three controls held 0 in every run,
which is a value of their types and no finding, and no draw of what a
cell holds. A cell is now drawn as a value of what it holds ([E-Cell]),
and the last arm names the types that are left, so that a type added to
the core must be given an arm.
`a_run_is_given_cells_that_hold_values_of_their_types_rg20`
(`v2/tests/generated_cells.rs`) holds it: 24 runs of a control that
takes a `&cell⟨[u32]⟩` and a `cell⟨u32⟩` are given vectors with elements
and numbers other than 0.

**Coverage and the harness tests.** Coverage counts `cell-made`,
`cell-opened` and `cell-contents` (`BREADTH_CONSTRUCTS` has 81 names).
The breadth harness asks that the runs of its programs evaluate [E-Cell],
[E-Open] and [B6] and count the three names. Programs that the tests of
`v2/tests/harness.rs` pin changed, and each pin that went is replaced by
one that holds what it held:

- `float-map-insert-f32` is read at seed 127 (seed 114 held it) and
  `capture-float` at seed 586 (seed 158); the checker's harness test reads
  seed 586 too and accepts 45 programs where it accepted 44.
- The test of RG17 read seed 426, whose program copied a map parameter
  that runs are given as a tree, changed the copy and wrote it back. That
  program now has a vector of cells in the place of its copy. Of the first
  3,000 programs, 133 remove a found key from a copy of a map, and the
  runs of 53 of them are given a tree. With a share of leaves that does
  nothing (the break of section 16.45 that only the check of the shape at
  the release sees) one of the 133 has findings: seed 1009, whose `g0`
  copies its parameter `p2`, inserts, removes the key that `entry_at`
  found, pops the first entry, inserts again and releases the copy. The
  test reads it now: 228 compiled runs, 24 given a map past a leaf and 12
  a tree, no finding; 4 findings with the count of entries not kept by an
  insert and 2 with the share that does nothing, each a tree that the
  check refuses (`MALFORMED TREE`). Both breaks fail the test
  (`mutants-rg17.log` of the batch). Seed 869, the other program of the test, is
  unchanged, and sees neither break.

**Two mutation kinds** are aimed at an opening (section 8), the
exclusive borrow of the contents that `&~open(p)` gave a name. Before a
statement that mentions the name, `SecondOpening` opens the cell at `p`
again, to a fresh name, which ends the first opening ([B6]); and
`AccessOpened` binds the root of `p` to a fresh name where the root is
no borrow name, which moves the cell or what holds it, and a write to a
cell ends every opening of it ([B6], [L3] (c)). The statement then uses
a borrow that is dead (X4 [B1]). They stand in the place of
`ConflictingBorrow` and `AccessLent`, which an opening does not have: a
shared opening is no form of the core ([C1]). On the ten changed
programs of the first forty
(`vn2 fuzz --slice 5 --seed N --count 1 --mutants --seconds 10`),
`SecondOpening` gives 107 mutants, all rejected, 106 with a stuck run,
and `AccessOpened` six, all rejected, five with a stuck run; no campaign
of the ten has a finding, so no mutant of any kind with a stuck run is
accepted. The four controls give ten second openings in each program,
each stuck and rejected, and no access, since what they open is behind a
borrow parameter; the other mutants are of the episodes of seeds 18, 19
and 32. The two that are rejected with no stuck run are of an episode of
seed 18 in a boundary that no control supervises, whose statements no
run reaches.
`a_second_opening_or_a_move_under_an_opening_is_stuck_and_rejected_l3`
(`v2/tests/generated_cells.rs`) holds the seven mutants of a written
program to their details: each is stuck X4 by [B1], and the checker
rejects five by [L3] and two by [O2], where a later statement reads the
name that moved.
`the_mutants_of_generated_openings_are_rejected_with_their_stuck_runs`
holds the counts of seeds 19 and 32.

**Tests of the episodes.**
`each_episode_is_accepted_and_gives_what_following_it_gives`
(`generate/valid/cells.rs`) draws each of the four episodes 64 times for
cells of each of the nine integer types. Each drawn episode is made a
control, after the declarations that a program with cells has; the test
follows its statements by hand, with cells as places in a store, for four
inputs, and asks that the checker accept the program, that the oracle and
the erased semantics give what following gave, that the name given to the
body be known by its type alone, and that every form an episode writes be
among those drawn. Each program has five runs of the four controls on
their own besides, with cells that the directive gives, and each gives
back what it wrote. `one_program_in_four_has_cells_declared_after_every_other_declaration`
(`v2/tests/generated_cells.rs`) holds the rates and the place of the
declarations over the first 900 programs.

**Breaks** (`m_cp2.txt` and `mutants-cp2a.log` to `mutants-cp2c.log` of
the batch). 51 breaks of the code of this step were written, each one
change at one place of `v2/src`: four of the rate of the programs with
cells and of the place of their declarations, twelve of what the four
controls do and give back, six of the values that go into a cell,
thirteen of the order of the statements of an episode, one of the draw of
a cell, ten of the two mutation kinds and five of the coverage. As first
run, 46 failed a test, four passed every test and one did not compile.
Three of the four let an episode put into a cell a name that it may not
read: one that is lent, one whose value has moved, one of another integer
type. The module test gave each episode one parameter and no other name,
so it never offered one of those. It now binds three such names in the
environment of the generator, which the program does not declare, and
asks that no source mention one. The fourth left what `contents(e)`
consumes out of the walk of the coverage, and the test of the coverage
now counts the forms inside one (`contents(cell(4 +% 1))`). The break
that did not compile wrote the last arm of the draw as it was, which the
match no longer has; written as an arm that gives a cell the number 0, it
fails the test of RG20. All 51 fail a test now.

**Compiled code.**
`vn2 fuzz --slice 5 --seed N --count 1 --native --seconds 10` on each of
the 225 programs with cells among the first 900: all are accepted, and
the 136,932 runs of their compiled code, each of 68,466 runs at `-O0`
and at `-O2`, end as the oracle's do, with no finding. No hosted
campaign compiles programs of slice 5, so these runs are of an Apple M2
alone.

**The audit of slice 5 was drawn again**
(`v2/tests/audit/slice5.txt`): ten of the first forty programs changed
(seeds 15, 16, 18, 19, 21, 30, 32, 33, 39 and 40; those of 18, 19 and 32
have episodes). Of 153 draws (150 before) `resolve` refused 32 and the
checker rejected 21; 72 explanations stand, and 28 pairs came in, all of
changed programs: 25 ordinarily equivalent and three valid (seed 16,
mutant 59 admits entries that the program refuses; seed 32, mutants 361
and 379 each give a loop one round more). Three change a statement that
no run reaches. The classes are 90 ordinarily equivalent and 10 valid,
and no mutant was a gap. No mutant of the four controls is among the 100.

What is not done. No generated task shares a cell: the episodes are
written in one body, and an `await` between an opening and its use, the
case that [L3] (a) is for, is reached only by the mutants of a body that
awaits after an episode, not on purpose. No cell is given to a host or
to a spawned member, and no cell holds a struct, a map, a text or a
float. The other steps of the generator never see a cell or an opening,
so a cell is never the operand of a slice, a view, a walk or a closure.
The two mutation kinds were run on the ten changed programs of the first
forty and on no later seed. A run shows nothing of what it leaves behind
a borrowed argument: the four controls give back what they wrote for
that reason, and a generated control of slice 3 that writes through an
exclusive borrow parameter and gives nothing back has the same blind
spot, which this section does not close (RG21, open; review, section 4).

### 16.224 What a run leaves behind its borrowed arguments, 15 December 2026

The first step of the repair of RG21 (review, section 4): the two
interpreters record what a run leaves in the places of the borrows among
the arguments of its entry, they are compared on it, and a directive
states it. **RG21 is still open**: a compiled run is compared by its end
and its events as before, and so is a mutant with its program in the
audits. (The second and the third step, sections 16.225 and 16.226,
close it.)

**The specification.** Section 8 of the core started an execution "on
arguments of its parameter types" and did not say what an argument of the
type `&~τ` is, and section 6.11 made the observation of the trace and the
end. Since this step section 8 says that an argument of a borrow type is
a borrow of a place of its own, with one place for each borrow of a view,
and section 6.11 counts what stands in those places among the observation
of an execution that ends `done` or `faulted`, since a caller of the
control goes on with those values. `terminated(n)` and `exhausted` end
the program. Neither semantics changes: each had the places
(`entry_slots`), and nothing read them at the end.

**The interpreters.** `oracle::Run` and `erased::Run` have `left`: the
value in each such place when the run ends, in the order in which the
places are made, which `oracle::lent` gives with the type and the given
value of each (one place for a parameter of borrow type, shared or
exclusive, and one for each borrow field of a view argument, in the
order written). In the oracle a place whose value has moved is `None`;
no run has been seen to leave one, since a move out of a borrow is stuck
([E-Var]).

**The comparison.** `differential::differ` compares the two lists where
the runs end `done` or `faulted` (`left_differs`), after the end and the
events and before the steps. So every compared run of `vn2 test` and of
the campaigns is held to it, and so is the measure of the runs whose
observation depends on the host's order (`depends_on_order`), which uses
the same comparison.

**Directives.** `leaves (v̄)` after `done` or `faulted` states the list
(section 6): `run grows([4, 5], 6) => done ok {} leaves ([4, 5, 6])`. A
directive without it states that each place is left as it was given, so
a run that writes through a borrow of its entry fails until its
directive says what it wrote. `leaves` after another end is an error of
the directive, and so is a list of another length than the borrows among
the arguments.

**The suite under the default.** Of the 2,465 runs of the conformance
suite before this step, 86 end `done` or `faulted` with a borrow among
the arguments of their entry, and none of them leaves a place changed:
where a test wrote through a borrow, a control around the write showed
it. (With the new file the suite has 381 files and 2,482 runs, 2,086
compared; 102 with a borrow, and the ten that leave a place changed are
the new file's. `script::Report` counts them, `lent_runs` and
`left_changed`.) Thirteen directives of five other tests ran a control
that writes behind its argument and said nothing of it, and each has its
`leaves` now. Six are in `checker_slice3.rs`: five reference examples of
the borrows (`restart` of example 5.3, which leaves `tally {1,
"restarted"}`; `swap_first_two` of examples 5.5 to 5.8, `[2, 1, 3]`;
`touch` of examples 6.3 and 6.4 on a key that is missing, the map with
that key; `make_square` of examples 6.5 and 6.6, `shape.rect {3, 3}`;
`zero_smallest` of the examples of section 7, `[3, 0, 2]`) and
`two_elems`, which [L3] refuses and the oracle runs. The others are the
two runs of `given` in `tests/cells/compiled.core`, `lent` in
`generated_cells.rs`, and four runs of the controls that a generated
program with cells declares, in the module test of the episodes. A test
function stops at its first failing example, so these showed one at a
time.

**The campaigns count** the runs that end `done` or `faulted` with a
borrow among the arguments of their entry (`Report.lent_runs`) and those
of them that leave a place changed (`left_changed`); the summary does
not print them. Over the first forty programs of slice 3
(`fuzz::campaign_without_checker`), 792 runs have such a borrow and 55
leave a place changed; over those of slice 5, 2,525 and 1,050; the two
semantics agree on each. Each of those writes was compared by nothing
before this step, unless another control of the program called that one
and showed the place.

**Tests.** `v2/tests/slice3/e_left_behind.core` has 17 runs: the two
controls of RG21 that differ only in a write, a shared borrow beside an
exclusive one, a `push` through a borrow, a write before a fault, the
write of a host, a view with two borrows, a control with no borrow, and
three runs of the erased semantics alone. `v2/tests/left_behind.rs` (six
tests) runs it, and holds thirteen directives that state another value
than the run leaves to the failure that names both lists; the errors of
the directive; four controls that are lent a cell and give nothing back,
among them the one without its push that the audit drew (section
16.223), which a directive now tells from the one that pushes; the
comparison place by place; and the counts of the campaigns above. A
module test of `differential.rs` holds `differ` to the ends at which it
compares.

**Breaks** (`m_cp3.txt`, `m_cp3b.txt` and their logs, of the batch). 28
were written, each one change at one place of `v2/src`: four of the list
that the oracle gives and of the places that `lent` counts, one of the
erased run, six of the comparison, ten of what a directive is held to
and of how `leaves` is read, three of the counts of a campaign and four
of the counts of a report. As first run, 26 failed a test. The two that
passed were of the counts of a report, which the one file that pinned
them could not tell apart: each of its runs had a borrow, and of its two
runs of the erased semantics one left its place changed and one did not.
The file has a run without a borrow and a third erased run now, and all
28 fail a test.

**The campaigns.** `vn2 fuzz --slice N --seed 1 --count 300 --seconds 10`
for the slices 2 to 5, in a release build, prints what it printed before
this step, byte for byte: 11,756, 12,828, 34,902 and 57,408 runs of 300
programs each, all accepted, with no finding. The runs whose end or
events depend on the host's order are counted as before (83 and 519 in
slice 4, 79 and 436 in slice 5, by the ready task and by the waiting
operation), so among these programs no run depends on the order in what
it leaves alone. Among the 10,000 programs of slice 5 that the hosted
campaign runs, seven runs do, all of one control of seed 753, which is
lent a vector and leaves it otherwise when the first waiting operation
completes first: the campaign counts 14,377 runs that depend on the
waiting operation where it counted 14,370, and a copy of the crate that
prints each run whose replay differs in what it leaves and in nothing
else prints those seven over the same programs. The other nineteen
reports of the hosted campaigns are the same bytes as before this step.

Not done. The native harness prints nothing of the places, so compiled
code that writes another value behind a borrowed argument of an entry
than the oracle is still not seen: the next step. The audits compare a
mutant with its program by the end and the events (`audit.rs`), and the
300 explained mutants of slices 3 to 5 are not drawn again. No generated
run was looked at for whether its `left` is what the program should
leave: the campaigns compare the two semantics with each other, and a
write that both make wrongly is seen by neither.

### 16.225 What a compiled run leaves behind its borrowed arguments, 15 December 2026

The second step of the repair of RG21 (review, section 4): the native
harness says what a compiled run leaves in the places of the borrows
among the arguments of its entry, and a compiled run is held to it.
**RG21 is still open for the audits**, which compare a mutant with its
program by the end and the events. (The third step, section 16.226,
closes it.)

**The harness.** For a run, `main` has a place for each borrow among the
arguments of the entry, in the order of `oracle::lent`: the slot that it
makes for a parameter of borrow type, and for a view given by value the
slot behind each of its borrows. Where the run ends `done` or `faulted`,
`main` writes after the `DONE` line

```
LEFT n (v̄)
```

with the value in each place, written as a payload is. A run that is
lent no place writes no such line, and neither does one that ends
`terminated` or `exhausted`: the program ends there (core, section
6.11).

**The slots of a view (RB33, found and closed with this step).** `main`
made a slot for each borrow of a view argument and freed none of them.
A compiled run that was given a view of a vector that is not empty, or
that pushed through a borrow of its view, ended with an allocation live,
which the driver reads as `undefined` ([R4]). No run of the tests or of
a campaign had ended so: the entries that the suite runs in compiled
code are given no such view. `main` frees those slots now, with the
places of the borrow parameters. A view holds no borrow of a view
([W6]), so each slot of a view given by value is a place of its own; a
parameter `&~V` of a view `V` is one place, which holds the view with
what its borrows refer to, and the slots behind those are freed and are
no places.

**The driver.** `native_results` reads the line strictly: it follows the
`DONE` line of the same run, and has one value for each place that the
run was lent, read by the type of the place, and nothing after them; a
batch with another line is an error. `NativeBatch.left` has the list of
each run. A run can be held to a list, `NativeRunSpec::leaves`: where
the run ends `done` or `faulted` and leaves another, its end is
`undefined`, as that of a run that leaves an allocation live is, and
the text has both lists (`the run ended as … and leaves (7) behind its
borrowed arguments, where (3) is to be left`). So whatever compares the
end of a compiled run with the oracle's holds the run to the list, and
no comparison had to learn it.

**Who states the list.** `script::native_runs` and
`native_surface_runs` hold the compiled run of a directive to what the
directive states (section 6): the list after `leaves`, and without the
clause what the places were given. `NativeRunSpec::held_to` takes the
list of an oracle's run; the campaigns hold every compiled run so
(`fuzz.rs`), and so do the helpers of `backend_slice2.rs` and
`backend_slice3.rs` and the comparison of an expansion in `backend.rs`,
which build their runs by hand. A run built by hand that states nothing
is held to nothing, and still says what it leaves.

**The suite under it.** As first built, with every compiled run of a
directive held to its list, the 894 tests before this step pass: no
compiled run of the suite leaves another list than its directive states,
after the thirteen directives of section 16.224 were given theirs.

**The campaigns** count, of the compiled runs that end as the oracle's,
those held to a list of one place at least and those of them that say
they leave a place changed (`Report.native_lent_runs`,
`native_left_changed`), and a report prints them, with the two counts
of section 16.224 for the interpreters, where a run was lent a place:

```
N runs end `done` or `faulted` with a borrow among the arguments of their entry, and M of them leave another value behind one than they were given
N of the compiled runs were held to what the oracle's run leaves behind its borrowed arguments, and M of them leave another value behind one than they were given
```

The reports of slices 1 and 2 have neither line, and those of slices 3
to 5 gain them and are otherwise as before.

**Measured.** Over the first 300 programs of a slice (`vn2 fuzz --slice
N --seed 1 --count 300 --seconds 10`, a release build), the reports of
slices 3, 4 and 5 gain the line of the interpreters and are otherwise
the same bytes as before this step: 4,992 runs are lent a place and 308
of them leave one changed in slice 3, 11,878 and 1,026 in slice 4,
17,842 and 7,407 in slice 5. The report of slice 2 is the same bytes.
With `--native`, on an Apple M2: in slice 3, 25,656 compiled runs end as
the oracle's, 9,984 of them held to a list of one place at least and 616
that leave a place changed; in slice 5, 114,816 compiled runs, 35,684
and 14,814, the report otherwise the same bytes as before this step.
Neither has a finding. Each count of compiled runs is twice that of the
interpreters: every such run is compiled at two levels.

**Tests.** `v2/tests/left_behind_native.rs` (eight tests). The 17 runs
of `slice3/e_left_behind.core` in compiled code, at both widths and
levels, each leave what their directive states; eight directives that
state another list end `undefined` with both lists, one after a fault,
two of a view. A run that states nothing is held to nothing, and one
that ends `exhausted` says nothing and is held to nothing. Four
controls with views: the view given by value and borrowed (`walk(c :
&~cursor)` leaves `cursor {[1, 2, 7], 1}`, one place), a view within a
view, and two views, each of which pushes through a borrow and leaves no
allocation live. The text that the harness gave is read for where the
line is written (18 places for the 17 runs: once for each run that is
lent a place, twice where the entry can fault, and none for the run that
is lent nothing), and three changes of that text, compiled and run
(`run_native_ir`), are refused: the line of another run, one value for
two places, a value after the list. A native campaign of the programs
of seeds 15 and 38 to 40 of slice 3, in which 55 runs leave a place
changed, has no finding, holds each such run at both levels and prints
both lines; one of two programs of slice 2 prints neither.

**Breaks** (`m_cp4.txt`, `m_cp4b.txt` and their logs, of the batch).
31 were written, each one change at one place of `v2/src`: one of
`held_to`, twelve of what the harness writes and frees, five of what the
driver reads and holds a run to, five of what a directive gives its
compiled run and of how the line is read, and eight of the campaigns and
their report. All fail a test; one of them did so when it was written
again, since as first written it did not compile. Two more that I set
out to write would have changed nothing, and showed two lines of the
draft to be without effect: a mark on a slot made behind another slot,
which the places of a view given by value never need ([W6]), and an
order of freeing. Both lines were removed.

Not done. The audits compare a mutant with its program by the end and
the events (`audit.rs`), and the 300 explained mutants of slices 3 to 5
are not drawn again: the next step. A C host that calls a compiled
control (`emit_c_header`, the tests under `tests/support`) reads what
the control left through its own pointers, and no test of this step is
of one. As for the interpreters, no generated run was looked at for
whether what it leaves is what the program should leave: the campaigns
compare the semantics and compiled code with each other.

### 16.226 What the runs of an audited mutant leave behind their borrowed arguments, 15 December 2026

The third step of the repair of RG21 (review, section 4), which closes
it: the audit compares a mutant with its program on what their runs
leave behind the borrows among the arguments of an entry, and the draws
of the five slices were made again with it.

**The comparison.** `audit::sample_with` runs a kept mutant and its
program on the same entries, arguments and hosts (section 8) and counts
the runs of the mutant that differ from the program's. A run differed
where its end or its trace did. It differs now also where it ends `done`
or `faulted`, is lent a place, and leaves another list than the
program's run (`Run.left`, section 16.224): what a caller that goes on
finds in the places it lent (core, section 6.11). A mutant that changes
only what a control writes behind a borrowed parameter had no differing
run and was a candidate for "equivalent"; its runs differ now.

**Three counts** beside the runs and the differing runs of a kept mutant
(`audit::Sampled`): `lent`, its runs that end `done` or `faulted` with a
borrow among the arguments of their entry; `leave_otherwise`, those of
them that leave another list than the program's run; and `leave_alone`,
those of the latter whose end and events are the program's, the runs
that only this comparison tells apart. The line of a mutant
(`Sampled::show`) names the last where there is one, after its count of
differing runs:

```
…; R runs, none stuck, D differ from the program's, K of them in what they leave behind a borrowed argument alone
```

and is as it was where there is none. After the line of the draw, `vn2
audit` prints the sums over the kept mutants (`Drawn::lent_runs`) where
a run of one is lent a place, and nothing where none is:

```
of the N runs of the kept mutants, L end `done` or `faulted` with a borrow among the arguments of their entry; M of them leave another value behind one than the program's run, and K of those have the end and the events of the program's run
```

**The draws, made again.** `vn2 audit --slice N` for the five slices, in
a release build of the crate before this step and of the crate with it
(`cp5/` of the batch: `before-sN.txt`, `after-sN.txt`). The draws of
slices 1 and 2 are the same bytes: their programs lend an entry nothing.
In those of slices 3, 4 and 5 the line of every mutant is the same, the
same mutants with the same counts of runs and of differing runs, and one
line is added:

| Slice | Runs of the 100 mutants | Lent a place at `done` or `faulted` | Leave another list than the program's run | Of those, with the program's end and events |
| --- | ---: | ---: | ---: | ---: |
| 3 | 80,352 | 37,648 | 0 | 0 |
| 4 | 112,384 | 43,008 | 0 | 0 |
| 5 | 219,296 | 78,336 | 192 | 0 |

So no run of the 300 explained mutants differs from its program's in
what it leaves alone, and the count of differing runs of each mutant is
what it was: none of the 300 is called equivalent because the audit
could not see what its runs leave, which the review had recorded as not
looked at. The 192 runs of slice 5 that leave another list end otherwise
or have other events as well, and were counted as differing before. The
heads of `v2/tests/audit/slice3.txt`, `slice4.txt` and `slice5.txt` say
that the draw was run again and give its counts; no explanation in them
changed.

**Tests.** The module test of `audit.rs`,
`a_mutant_that_changes_only_what_a_run_leaves_differs_from_its_program`,
audits the mutants of single lines of a program of four controls. Those
of a write behind `a : &~u32` that the control gives back nothing of
(`a ← a + 2`, then `■ ok {7}`), and of a write before a fault (`a ← a +
3`, then `fault`): each differing run of each kept mutant differs in
what it leaves alone, and the line of the mutant says so. Those of a
write that the control gives back (`a ← a + 4`, then `■ ok {a}`): each
differing run leaves another list and none alone. Those of what a
control gives back and does not write (`■ ok {7}`): the runs differ and
none leaves another list, and the line of the mutant is as before this
step. The line of the sums is held for each of these draws, with its
four numbers. The draw of a program whose one control has no borrow has
no line of the sums. In `v2/tests/audit.rs`,
`the_audit_says_what_the_runs_of_its_mutants_leave` draws the first four
mutants of slice 3 with a small effort (30 runs, 8 of them lent a place,
none that leaves another list; each of the four is among the explained)
and two of slice 1, which have no line; and
`the_command_prints_what_the_runs_of_its_mutants_leave` runs `vn2 audit
--slice 3 --count 4` and `--slice 1 --count 4` and finds the line once,
directly after the line of the draw, in the first and not in the second.

**Breaks** (`m_cp5.txt` and its two logs, of the batch). 15 were written,
each one change at one place: the comparison of what is left switched
off, taken at `done` alone, and taken for a run that is lent nothing;
the count of the lent runs and that of the runs that leave another list,
each fed by the other's condition; a run that leaves another list not
counted as differing; the runs that differ in what they leave alone
taken without the one and without the other of their two conditions; the
line of a mutant that never names them and that always does; the line of
the sums printed where no run is lent a place and never printed, and
with one of its sums in the place of another, at two places; and `vn2
audit` without the line. As first run (`mutants-cp5.log`), 14 failed a
test and one passed every test: the line of the sums with the count of
the runs that leave another list alone in the place of the count of
those that leave another list. In every draw of the tests the two were
equal, both the differing runs or both 0. The module test holds the
line of the sums now for each of its draws, that of the write that is
given back among them, where the counts differ, and all 15 fail a test
(`mutants-cp5b.log`): fourteen the module test, and the last, of the
command, `the_command_prints_what_the_runs_of_its_mutants_leave`.

Not done. No generated run was looked at for whether what it leaves is
what its program should leave: the interpreters, compiled code and the
audit compare runs with each other. The audit runs its mutants in the
oracle alone, as before. A C host that calls a compiled control reads
what the control left through its own pointers, and no test of these
three steps is of one (section 16.225).

### 16.227 Promises: read and run in the core text, and not yet in Rails, checked or compiled, 15 December 2026

The second part of the sharing that the author chose for the port of
phase 8 (14 December 2026; [proposal](sharing-proposal.md), section 3.2),
with the author's three answers of 15 December (core section 11, RP1 to
RP3). `promise⟨τ⟩()` makes a link and its two ends, a `promise⟨τ⟩` and a
`future⟨τ⟩`; `give` and `abandon` consume the promise; a task awaits
`take` on an exclusive borrow of the future; and a run in which every
task waits and none for the host is at rest, and ends the execution
`deadlocked` ([E-Promise], [E-Give], [E-Abandon], [E-Take], [E-Rest],
[W17], [T1] to [T3], [C1], [TK8] of the core, which the checkpoint before
this one specified).

**This is the first of several steps, and the promise is not done.** The
core text, the oracle and the erased semantics have it. Rails does not
read the forms that section 4.3 of the surface gives them. The checker
and compiled code do not have them: each refuses, by name, every program
that uses a promise or a future, and both refusals are stand-ins. So no
program with a promise is checked and none is compiled, the generator
writes none, and no claim of the core about a promise (Theorem 1 for a
link, [TK8], what [L3] says of an `await`) is held by a test. The prelude
lists none of the four operations: its test proves each entry in the
checker.

- **Reading.** The core text reads the types `promise⟨τ⟩` and
  `future⟨τ⟩` (`text::ty`); the two names are types only before `⟨`, as
  `cell` and `box` are, so a struct, a control and a local of either name
  are what they were. The operation `promise⟨τ⟩` keeps its type in its
  name in the syntax tree, as it prints, and `resolve` reads the type back
  (`text::parse_type`) where no control named `promise` is declared
  (`resolve_builtin_op`). `give` and `abandon` are built-in operations
  beside it (`BuiltinOp::{Promise, Give, Abandon}`), and `await take(o)`
  is `Operation::AwaitTake` where no control is named `take`
  (`resolve_take`); a `take` that is not awaited takes from a vector, as
  before. `resolve` refuses by [W17] a promise of a type of the kind
  `must`, asked again of every field and payload once the kinds are known
  (`must_promised_in`, `kinds_known`), a promise or a future in the key
  type of a map, in a struct or a variant declared before the one that
  holds it and through an outcome that is read after the map too
  (`link_key_in`; RO25, below), and in the signature of an extern control
  (`no_link_for_a_host`); by [W6] a borrow or a view in what is promised,
  which no type takes inside it; by [T1] an end of a link in a `copy`
  struct and a struct that contains itself in one; by [C1] the operands
  (no operand of `promise⟨τ⟩`, a promise for `give` and `abandon` and no
  borrow of one, a value of the promised type, and for `take` an exclusive
  borrow of a mutable place that holds a future), each of the three other
  forms awaited or written as an expression, and a field, an element, a
  measure, a comparison, an order, a clone and a formula of either end; by
  [W10] `await take` outside an `async` control; by [W5a] a function that
  is given either end by value. A function may be lent one, with which it
  can do nothing: [W17] has no clause for functions and needs none.
- **The oracle.** The two ends are `Value::Promise(k)` and
  `Value::Future(k)`, and `Machine.links` has the state of each link
  (`Link::{Open, Full, Spent, Gone}`; a link whose second end has gone has
  none). A promise is an obligation (`contains_obligation`), so one that
  is left at the end of a scope, overwritten or dropped with a temporary
  is stuck (X5), as an open resource is. `Machine::destroy` makes each
  future in a value leave its link, with what was given and not taken,
  where the value is destroyed: at the end of a scope, for its names and
  for what a boundary has in its care ([E-Scope], [E-Boundary]); where a
  name, a component or what a borrow refers to is assigned ([E-Assign]);
  and with a temporary that was read ([E-Temp]). Unwinding abandons a
  promise and makes a future leave ([E-Unwind], [E-Stop]). At
  `await take(o)` the task reads the future through the borrow ([B1]) and
  gives up its turn (`TaskState::WaitingTake`); it is ready when its link
  is not open or the task is cancelled, and reads through the borrow again
  when it has the turn. Where no task of the innermost run is ready, none
  waits for the host and one waits for a link, the host having been asked
  in that step whether it cancels the root, the execution ends
  `End::Deadlocked`. The rules are counted as `E-Promise`, `E-Give`,
  `E-Abandon` (for a promise that a fault or a stop abandons too),
  `E-Take` (where a task gives up its turn) and `E-Rest`. A link is
  storage of its own: the frame refusal named `promise` ends the execution
  `exhausted` at [E-Promise] (`Config.frame_refusal`). `Run.links` says how
  many links are when the run ends, and `oracle::entry_link_end` is the
  rule of section 8: no execution starts with a control whose signature
  holds either end, in a parameter or in a payload.
- **The erased semantics.** It keeps no moved marks, and a future must
  leave its link exactly where the oracle's does ([T2]). It goes by the
  formulas of [R3] and [R4]: a name whose type owns a future (one that is
  not behind a borrow, `Program::owns_future`) has its bits, as a name
  that holds an obligation has (`erased::released`), and
  `Machine::end_frame` destroys the names of a frame whose formula holds,
  after the arguments of the statement have moved, at every end of a frame
  that is no unwinding: the end of a boundary's work, with what it has in
  its care, `↑`, `□`, `■`, `terminate` and `recover`. An assignment
  destroys a name where its formula holds, and a component or what a
  borrow refers to always. A temporary is destroyed by its reader
  (`eval_read`): the struct of a field, the vector of an element and what
  `len` measures, through a box too. No other reader takes a temporary
  that can hold a future, since a temporary is no operand for a parameter
  that borrows, of a function or of a control ([C1]). The links are in a
  `RefCell`, since the evaluation of an expression is otherwise a reading
  of the machine. A link that is used in a state with no successor ends
  the run `undefined` and says which.
- **The comparison.** `differential::differ` takes `deadlocked` for an
  end that both runs have, and asks that neither run has a link left where
  every scope has ended, at `done`, at a fault and at `terminated`: a
  future that erased code did not destroy where the oracle does shows
  there, and nowhere else where no `give` follows. Two runs at rest, which
  release nothing, are asked for as many links. A directive expects
  `=> deadlocked`.
- **Expansion.** A decision on a control that binds a name whose type
  holds a future is kept (`expand::Reason::Future`, Theorem 4 of the
  core): put in place, the scope of the name would end with the scope
  around the decision.
- **The two refusals.** `check::PROMISES_NOT_CHECKED` and
  `codegen::promises_not_compiled` (`emit_llvm`, the native harness and
  `vn2 emit-c`) refuse the whole program and name the first declaration
  that uses a promise or a future, and where
  (`Program::first_use_of_a_promise`, `typed::PromiseUse`): a struct, a
  variant or an outcome by a field or a payload, whether or not anything
  is of the type; a named boundary or a control by its signature or its
  body; a function by its signature. Unlike the refusal that the cell had,
  no control of such a program is checked.

**What the code asked of the specification.** [E-Take] said that the task
reads the future through its borrow when it has the turn again. It reads
it where `take` is awaited too, since the task waits for the link of the
future that the place holds; a borrow that is dead there is stuck at the
`await`. The core says so now (section 12). A second question, of a
parameter of control type whose signature holds a promise, is answered by
the specification as it stands. The fact logic takes a decision on such a
parameter for a function of what it is given ([I8]), which what `give`
selects is not; and a control with an end of a link in its signature is
not pure ([I10]; `Control::is_pure`), so `resolve` refuses it where it is
given for a parameter of control type ([W14]). The refusals below have the
program.

**RO25, found here and closed** (review, section 6). A break of this step
took away the question of [W17] for the key type of a map in the payloads
of the declared outcomes, and no test failed. The program that only that
question refuses has a key that holds a future through an outcome read
after the map, and the same program with a cell for the future was
accepted, against [W16]: the payloads were asked once, where each was
read, and the fields of structs and variants a second time, once all were.
With a float it was accepted in either order, against [C1]:
`Globals::holds_float` looked in the fields of structs and variants and
not in the payloads of an outcome, so `outcome⟨f⟩ ⇀ u32` was a type where
a payload of `f` is an `f64`, and both semantics ran a map of captured
outcomes ordered by the floats in them. `holds_float` looks in the
payloads now, and the pass over the outcomes, the contracts of the
controls among them, asks the three questions of the keys as the passes
over the structs and the variants do. [C1] of the core says where the
float may stand. `v2/tests/map_keys.rs` (two tests): eleven programs, each
refused with its line, its key type and its clause, and each accepted with
one change (an integer for the float, a box for the cell, a vector for the
future, or the type as the values of the map); and a map keyed by captured
outcomes of integers, which both semantics run in the order of the
payloads (two runs, both compared), refused with a float for the integer.

**What the tests found in the code of this step**, each repaired:

- The erased semantics ended no frame at `terminate n`, where section 8 of
  the core leaves no link, so a future that was alive there stayed at its
  link; and the comparison asked the links at `done` and at a fault alone.
  `Command::Terminate(Some(_))` ends the frames of its activation,
  innermost first, and the comparison asks at `terminated` too (the entry
  `ends_early` of the clause file, and the unit test of `differential`).
- `emit_llvm` met the stand-in's `unreachable!` for a program in which a
  struct holds a promise and no control uses one: the refusal asked the
  controls and the boundaries alone. `first_use_of_a_promise` asks the
  declared types and the functions too.
- A program that breaks [O6] has no erased behavior. The first clause file
  had four programs in which the work of a boundary in a loop moves a name
  of the body around the loop and the contingency restarts the loop. The
  oracle keeps what has moved; the erased run goes by the formulas of
  [R3], whose bits the restart cleared, finds the name available where its
  scope ends, and makes a future leave a link that it left before. It ends
  `undefined` and says so, and the comparison of the links found all
  four. The theorems of section 9 of the core are of checked programs, and
  the checker has no rules for a promise yet, so the clause programs are
  written as a checked program would be; the test
  `a_program_that_breaks_o6_has_no_erased_behavior` holds one such program
  with the two ends that the comparison reports, and beside it the same
  program with the move before the loop, on which the two runs agree.
- `take` on `&~f` where `f` is not mutable said what the operand of `take`
  is, and says now that `f` is not a mutable place; one message had a run
  of spaces in it; and a question of [W6] in the reading of the two types
  was dead, since no type takes a borrow or a view inside it.

**Tests** (`v2/tests/promises.rs`, eleven, and one unit test of
`differential`):

- `a_link_has_two_ends_e_promise_e_give_e_abandon_e_take_e_rest` runs the
  clause file `v2/tests/promises/e_promise.core`: 69 runs of 59 entries (74
  controls and seven named boundaries). 60 are compared with the erased
  semantics and agree in their ends, their events and their steps; eight
  controls are stuck, each by the rule that a table of the test names (a
  promise given twice and a future taken after it moved, [E-Var]; a
  promise left in a name and in a struct, [E-Scope]; one overwritten,
  [E-Assign]; one read and dropped with its temporary, [E-Temp]; a borrow
  that an assignment ended before the await and one ended while the task
  waited, [B1]); and one entry is no execution. Six runs end `deadlocked`
  and one `terminated`. The runs apply [E-Promise] 94 times, [E-Give] 65,
  [E-Abandon] 14, [E-Take] 42 and [E-Rest] 6: the five numbers were
  counted by hand, run by run, before the oracle's were read, and the test
  holds the oracle to them. The file has the three alternatives of `take`
  with both orders of the turns, a cancelled task that still takes what
  was given, a task set whose members wait for each other, a future in a
  struct, a variant, a vector, a box, a cell and the values of a map, each
  destroyed with its holder, what a boundary has in its care, a loop left
  and a loop restarted with a future alive, and a promise passed on
  through a payload and through a capture.
- `the_core_text_of_a_promise_reads_back_as_it_prints`: the clause file
  printed, read again and printed is the same text, with each form as it
  is written, and the printed program runs as the file does.
- `a_promise_is_must_and_a_future_is_drop_tk8`: the kind, the obligation,
  the release at a fault, and that neither is cloned or compared, asked of
  the loaded program for the two types, for a vector of each, and for the
  three structs and the variant of the clause file as the reader computed
  them.
- `a_run_that_ends_leaves_no_link_and_a_run_at_rest_leaves_its_links`:
  eight entries with the number of links that each run leaves, none where
  it ends `done`, at a fault or `terminated`, and one or two where it ends
  `deadlocked`, in both semantics.
- `a_link_that_the_host_refuses_ends_the_execution_exhausted_e_exhaust`:
  the first and the second link of a run refused, and the run with both
  granted.
- `no_execution_starts_with_an_end_of_a_link_w17`: five controls with an
  end in a parameter or a payload, directly and in a struct, each refused
  as an entry with the words of the rule.
- `each_misuse_of_a_promise_is_refused_where_the_program_is_read`: 71
  programs, each refused by its clause with its words (34 by [C1], 23 by
  [W17], five by [W6], three by [T1], two each by [C2] and [W5a], one each
  by [W10] and [W14]), and eight programs beside them that are accepted,
  each a refused one without what it has too much.
- `a_declared_control_of_the_name_of_a_form_is_called`: a struct, a local,
  a function and a control named as a form or a type of the promise.
- `a_callee_that_binds_a_future_is_not_expanded_theorem_4`: the decisions
  that the expansion keeps for `Reason::Future`, by the control that
  decides and its callee, in the order of the file; a callee that binds a
  promise alone is expanded, and one that is lent a future is kept.
- `the_checker_and_compiled_code_refuse_a_program_with_a_promise_by_name`:
  the two stand-ins, for a use in a body, by an operation alone, in a
  signature, a payload, a boundary, a struct, a variant and a function,
  through `check::check`, `emit_llvm`, the native harness and the commands
  `check`, `emit-llvm` and `emit-c`.
- `two_runs_differ_where_a_link_is_left_when_every_scope_has_ended` (in
  `differential.rs`): a link left by either run at `done`, at a fault and
  at `terminated` is a difference; at `deadlocked` the two runs differ
  where one has more links than the other; and where a run ends
  `exhausted` or out of steps the links are not asked.

**Breaks** (`m_cp7_*.txt`, `m_cp7b_*.txt`, `m_cp7c.txt`, `m_cp7d.txt` and
their logs, of the batch). Each is one change at one place of `v2/src`, run against
`promises.rs`, and those of the comparison against the unit test. 118 were
written with the draft, 41 of the erased semantics, 36 of the oracle, 16
of `resolve`, 14 of `typed` and 11 of the other modules: 109 failed a
test, two did not build and seven passed every test. One of the seven was
miswritten and is replaced. Four showed a test that was missing, and each
has one now: a callee that is lent a future, a program whose only use of
a promise is the operation, a payload of a declared outcome that promises
a type of the kind `must`, and a control with a promise given for a
parameter of control type. A second round of 13 had those four, the one
that was replaced, the two written again and six new ones: nine failed a
test and four passed every test, a promise with the kind `drop` in
`typed`, one that holds no obligation in `resolve`, and the question of
the key in the pass over the variants and in the pass over the outcomes.
The test of the kinds, a variant declared after a variant and the
programs of RO25 are for them. A third round of nine, those four, a
future with the kind `must` and four of RO25, run against `map_keys.rs`
too: all nine fail a test. So do the two of the comparison at rest, with
which it was added: two runs at rest that may differ in their links, and
a run at rest held to none.

Two of the first seven pass every test and stay, since they change nothing
a program can show:

- *a future behind a borrow is owned* (`Program::owns_future` looking
  through borrows): the erased semantics spends bits on a name that
  borrows a future, and destroying a borrow destroys nothing;
- *the names of a body are no use of a promise* (the stand-ins asking the
  parameters, the payloads and the operations alone): a name of such a
  type has it from a parameter, from a payload, which is found first with
  its outcome, or from an operation of the same body.

Not done. Rails does not read the forms (the next step). The checker has
no rule of a promise and compiled code has no link: both refuse by the
stand-ins above, so nothing here is checked or compiled, and no test
holds [TK8], Theorem 1 for a link or what [L3] says of an `await take`.
The generator writes no promise, so no campaign reaches a link: the rules
rest on the clause file and the tests above. The prelude lists none of
the operations. `await first`, the third part of the sharing, is neither
specified nor built. The runs that cancel their root are of a root that
waits for a link itself and of members whose own bodies do: no run of the
clause file cancels the root while a task waits for a link in a callee
that it awaits. And where the first clause file broke [O6], nothing but
the care of the writer keeps the clause programs within the rules until
the checker has them.

### 16.228 Promises in Rails, 16 December 2026

The step that section 16.227 left for the reader of Rails: it reads and
writes the forms that section 4.3 of the surface gives the promise, and
gives the core the forms of that section. **The promise is still not
done.** The checker and compiled code refuse, by name, every program
that uses a promise or a future, in Rails as in the core text: the two
stand-ins of section 16.227 stand, so no program with a promise is
checked or compiled, the generator writes none, and the prelude lists
none of the operations.

- **The types.** `promise<t>` and `future<t>` (`Parser::atom_ty`,
  `format_surface_type`). The two names are types only before `<`, as
  `cell` and `box` are: a struct, a control, a function and a local of
  either name are what they were.
- **`Δ promise()`** (`Elaborator::resolve_promise`). A call has no type
  arguments in Rails ([U20]), so the type of what is promised is the one
  written for a name of the arm: `made {giver: promise<t>, taker}` or
  `made {giver, taker: future<t>}`. The core gets `d : Δ promise⟨τ⟩() ▸
  made {x, y}`, with the site named `promise`. Where neither name has such
  a type the decision is refused by [U20], and an arm of another name by
  [U7]. A control named `promise`, declared or given for a parameter, is
  what the call names, since its signature is found first; a function and
  a parameter of function type of the name are decided as a `bool`.
- **`give(▾g, e)` and `abandon(▾g)`** (`resolve_builtin_call`). Calls with
  two alternatives, `given` and `gone {value}`, and with one. The promise
  carries the move mark, since it holds an obligation ([U11]), and the
  value is checked at the type that the promise has.
- **`await take(~f)` and `await f.take()`** (`awaited_take`, `take_of`).
  The operand is an exclusive borrow of a future: `~f` for a mutable place
  of the type `future<t>` or for a name of the type `&~future<t>`. The
  method form lends its receiver so ([U12]). Both give the core `d : Δ
  await take(&~f) ▸ given {x} │ abandoned {} │ cancelled {}`, with the site
  named `take`. A decision, one that gives a value ([U26]), `■ Δ`,
  `capture` and `forward` take both forms.
- **The awaited method form** (`SurfaceCall::AwaitMethod`,
  `Parser::try_parse_awaited_method`). `await p.m(ā)` is read where an
  awaited call is, in the operand of a decision and after `capture` and
  `forward`, as the grammar of section 4.2 has it. Of the built-in
  operations it finds `take` of a future alone, and another `m` is refused
  by [U12]. Where `p` is the name of an import the call is the awaited
  call of the control `m` of that file, which the files of a program tell
  apart where they are joined (`modules::Renamer::call`); where `p` is
  another name, with or without fields after it, and `m` is not `take`,
  the call names no control ([U22]), as it did when `a.m` was read as a
  qualified name alone.
- **Names.** `promise`, `give` and `abandon` are among the names of
  built-in operations (`modules::BUILTIN_OPERATIONS`, 21), so a control
  that a file declares with one of them has another name in the core
  program ([U21]) and a file that it imports still reaches the operation.
- **Traits and generic code.** No trait is implemented for a type that
  holds a promise or a future, no associated type of an implementation is
  one, and no type in the signature of a control of a trait is ([W17]),
  by the traversal that asks the same of a cell (`written_type_holds`,
  which gives the first of the two that it finds; a cell is refused as a
  cell, whatever it holds). The types pass through the instances of
  generic declarations (`generics::{close_type, substitute,
  names_parameter, unresolve, unify}`). A generic control or struct holds
  and passes an end of a link whose type names its type parameter where
  the instance has the kind `copy` or `drop`. `Δ promise()` of a type that
  names a type parameter is refused by [W17]
  (`generics::names_abstract_parameter`).

**Three things the code asked of the specification**, each answered in
section 4.3 of the surface with an entry in its list of changes:

- The grammar gave an awaited call the method form, and nothing said
  which operation it finds. It finds `take` of a future, in a decision,
  in `capture` and in `forward`.
- `capture`, `forward` and `■ Δ` take `take` as they take a control.
- Generic code makes no promise of a type that names one of its type
  parameters. The core's [W17] refuses such a promise by the kind, and
  would take the instance of a generic struct that does not use its
  parameter (`struct tagged<t> {n: u32}`); Rails refuses that one too,
  because the core operation keeps its type in its name and the resource
  that stands for a type parameter is not written in one. **This is
  stricter than the core**, and is the author's to overrule.

**How the awaited method form came to be a call.** The first draft held
it as a third variant of `SurfaceCall` with the three fields of the
method form, and `cargo clippy` refused the crate: a statement grew by
eight bytes, past the limit of `large_enum_variant` on `SurfaceItem`. A
second draft made it an operand of a decision, which `capture` and
`forward` could not hold, against the grammar. It is a variant of the
call that holds its three parts in a box, so that a call is no larger
for it, and no lint is silenced.

**Tests** (`v2/tests/promises_rails.rs`, eight, six of them over
`v2/tests/promises/promises.rails` or programs beside it, two over two
files):

- `promises_in_rails_read_and_run_as_the_core` runs the file: 18 runs of
  16 entries, all compared with the erased semantics, none stuck. A table
  in the test has, for each run, the rules it applies, counted by hand
  before the oracle's were read: [E-Promise] 24 times, [E-Give] 18,
  [E-Abandon] 5, [E-Take] 23 and [E-Rest] once, and the test holds the
  oracle to the sums. The file formats to itself; each form is in it as
  it is written; and the core that Rails gives has each line that the
  test names (the type in the name of the operation, the promise moved
  with its mark, the future lent exclusively, the sites `promise`, `give`,
  `abandon` and `take`). The file has the type written for the giver, for
  the taker and for both; a promise given, abandoned and gone; the future
  in a name, a field, an element of a vector and a name of the type
  `&~future<u32>`; a member task that gives while the root waits, in both
  orders of the turns; a task at rest, `deadlocked`, and the same task
  cancelled; a decision that gives a value; `capture`, `forward` and
  `■ Δ` on `take`, and `■ Δ promise()`; both ends in a struct; what is
  promised an instance of a generic struct; and generic declarations that
  promise a closed type and that hold and pass an end of a link of an
  instance at their type parameter.
- `each_misuse_of_a_promise_in_rails_is_refused_where_it_is_read`: 49
  programs, each refused by its clause with its words (15 by [C1], 13 by
  [W17], three each by [U11], [U22] and [W16], two each by [U4], [U7],
  [U12] and [U20], one each by [U6], [U8], [U14] and [W10]), and 17
  programs beside them that are read, each a refused one without what it
  has too much or with what it lacks.
- `a_declared_control_of_the_name_of_a_form_is_called_in_rails`: controls
  named `give`, `abandon`, `promise` and `take`; `take` of a future in
  the method form beside a declared `take`; a function named `promise`,
  and in a program with no such function a parameter of function type
  and one of control type; structs named `promise` and `future`; and
  locals of the five names.
- `the_method_form_of_take_gives_the_core_of_the_call_form`: the file with
  each of its 13 calls `await take(~p)` written `await p.take()` gives the
  same core program, formats to itself and runs as the file does.
- `an_awaited_call_of_an_imported_control_is_no_method_call`: `await
  lib.serve(…)` and `await lib.take(…)` of an imported file in a
  decision, in `forward` and in `capture`, beside `take` of a future in
  the method form; the files formatted as written; and a control that the
  file lacks refused by its name ([U22]).
- `the_forms_of_an_imported_file_are_the_built_in_ones`: a file that
  declares controls `give`, `abandon` and `promise` imports one that uses
  the three operations, with a future taken from a vector at an index
  that a function of that file gives; and the ends of a link of a struct
  of the imported file, in the signatures of its controls and written
  `promise<lib.item>` and `future<lib.item>` in a file that imports it.
- `an_end_of_a_link_at_an_associated_type_passes_through_generic_code`:
  controls bound by a trait hold and pass a promise and a future of an
  instance at an associated type, one of them through a generic control
  that passes its own witness on, so that the receiver is still open
  where the payload types of the callee are read.
- `the_checker_and_compiled_code_refuse_a_rails_program_with_a_promise_by_name`:
  the two stand-ins on the Rails file.

**Breaks** (`m_cp8.txt`, `m_cp8b.txt`, `m_cp8c.txt`, `m_cp8d.txt` and
their logs, of the batch). Each is one change at one place of `v2/src`,
run against `promises_rails.rs` and the tests of the cell and of the
files of a program (`cells.rs`, `cell_rules.rs`, `modules.rs`). 86 were
written for the second draft: 60 failed a test and 26 passed every test.

- Three of the 26 showed a condition that no program reaches, and each
  is removed: a declared control `take` and a declared control `promise`
  asked for again where the signature of a declared control is found
  first, and the name of the arm from which the type of a promise is
  taken, which [U7] holds.
- Nineteen showed a test that was missing, and each has one now: a
  struct named as one of the two types; the key of a map and a field of
  a generic struct in a trait, each for an end of a link and for a cell,
  whose own tests lacked the two; `cancelled` as an own entry where
  `forward` asks for one; an adapter with the arms of [U13], on `take`
  and on `promise()`; a label before the site of `take`; `promise()`
  awaited and run; a function and a parameter of function type named
  `promise`; controls named `give` and `abandon` beside a file that uses
  the operations; a receiver that calls a function of an imported file;
  a future of an instance of a generic struct, written; and instances at
  a type parameter in the parameters, payloads and fields of generic
  declarations.
- Four stay (below).

A second round of 84 ran on the code as it is: the 86 less six that the
removed conditions and the restructuring took away, eleven of them
written again, and four new. 79 failed a test and five passed: the four
that stay, and one whose test had a function and a parameter of the same
name in one program, which is two programs now. A third round of nine,
those five and four new (a type of an imported file inside each of the
two types, and the mark of each): three failed a test, two did not build
and the four passed. The two, written again, fail a test.

Four pass every test and stay, since they change nothing a program can
show:

- *a type parameter is not looked for in a promise*, and *in a future*
  (`Elaborator::names_type_parameter`). The question is asked where a
  slot takes the mark `▾` and where a value that is no place is lent to a
  generic callee. A promise holds an obligation and a future none,
  whatever is promised, so the type of the slot and the type of the value
  answer alike; and no expression that is no place has the type of an end
  of a link, since a conditional of such a type is refused.
- *a type parameter is not looked for in a promise*, and *in a future*,
  *of a payload* (`generics::names_parameter`). `instance_types` leaves a
  payload type that still names a type parameter as it is written. A call
  whose arguments do not give a type parameter is refused by [U20] either
  way (three programs, run with each break), and where the receiver of a
  bound is still open the instance is the same (the program of the last
  test, run with each break).

Not done. The checker has no rule of a promise and compiled code has no
link: both refuse by the stand-ins of section 16.227, so nothing here is
checked or compiled, and no test holds [TK8], Theorem 1 for a link or
what [L3] says of an `await take`. The generator writes no promise, in
Rails or in the core text. The prelude lists none of the operations.
`await first` is neither specified nor built. Generic code makes no
promise of an instance at a type parameter that the core would take.
Rails holds a program with a promise to the rules of the reader alone:
the runs of the file are within the rules of the core by the care of the
writer, as those of the clause file of section 16.227 are.

### 16.229 The checker's rules for a promise, 16 December 2026

The step that sections 16.227 and 16.228 left for the checker: it has the
rules that [TK8] of the core and [S3] and [I10] of the fact logic give a
promise and its future, and no longer refuses a program that uses one by
name. **The promise is still not done.** Compiled code refuses, by name,
every program that uses one (`codegen::promises_not_compiled`, the one
stand-in that is left), the generator writes no promise, so no campaign
reaches these rules, and `await first` is neither specified nor built.
**The checker proves nothing of [E-Rest]**: a program whose run comes to
rest and ends `deadlocked` is accepted, since whether the holder of a
promise ever gives it is no claim of the core (section 8).

- **What the crate had.** The kinds were in it since section 16.227,
  behind the stand-in: a promise is `must`, holds an obligation and is
  fault-releasable, a future is `drop` (`Program::kind`,
  `holds_obligation`, `is_fault_releasable`, and the same three where the
  reader computes them for a declared struct or variant), and a control
  whose signature holds either end is not pure (`Control::is_pure`,
  `Program::link_end_occurs`; [I10]). With the stand-in gone the
  ownership pass holds a promise to what it holds every `must` value to
  ([O2] to [O5], [F2], [F6], [TK4]), with no line of its own.
- **What this step adds** (`check.rs`, `terms.rs`). The stand-in
  `check::PROMISES_NOT_CHECKED` and its refusal are removed.
  `promise⟨τ⟩`, `give` and `abandon` are built-in operations of which no
  fact is known (`apply_builtin_facts`): not which alternative `give`
  selects, and not what `gone` gives back. `await take`, decided
  (`check_decided_operands`) or captured (`check_capture`), asks what
  every `await` asks (`check_await`): the task can be stopped there
  ([TK4]), and the fault of a member arrives there ([TK5]). Its
  alternatives say nothing of what they give (`arm_facts`). The loan pass
  counts it among the commands that wait, at a decision and at a capture,
  so it is a write to the contents of every cell ([L3] (a),
  `check_command_cells`); its operand is an exclusive borrow, which the
  pass takes as it takes any, so the await is a write to the future. A
  promise and a future have sorts of their own, each with the type
  written (`SortTag::Promise`, `SortTag::Future`; [S3]).

**The code asked nothing of the specification that it does not answer.**
One answer loses a fact and is the author's to overrule: the oracle
gives back, by `gone`, the value that was given ([E-Give]), and the
checker knows of it a value of its type and no more, as the fact logic
has it (its entry 41: "that loses a fact, that `gone` returns what was
given, and admits nothing false"). The contract of section 3 of the core
has no condition. One on `gone` would state the fact, and the payload
would then need another name than the parameter `value` ([W7]). The core
says since this step that the prelude lists the four operations (its
section 3, with an entry in its list of changes).

**Errors of the two checkpoints before, found by the checker.** While
the checker refused every promise by name, only the writer kept the
clause file and the Rails file within the rules (section 16.227 said so).
The checker was asked of each control before the tests were pinned, and
each refusal was held against the oracle:

- *A stuck run that the clause file did not state.* The boundary
  `waits_with_a_member` awaited `take` with a member in its set and ended
  its work. The checker refused it by [O5]. The file had one run of its
  owner, in which the member's fault arrives at the `take`. Where the
  host cancels the root and gives the owner the turn first, `take`
  selects `cancelled`, the work ends with the member in its set, and the
  oracle finds the run stuck (X5, [E-Scope]): the run was no run of the
  file. The boundary waits for its member now, and the file has that run
  in both orders of the turns (`owner_waits() cancel_at 1`, and with
  `turns [1]`), each ending `done caught {true}`.
- *A name bound twice* ([O1]). Seven controls bound `value` in `gone
  {value}` and in `given {value}` of a later `take`. No run binds both,
  so the oracle said nothing. `gone` binds `back` in them now.
- *A promise left on an arm that no run takes* ([O5]). `alone` and
  `given_a_future` consumed their promise on the arms that their runs
  take. Each abandons it on the others now.
- *Three sums* ([P5]) on what `take` gives or `gone` gives back, of which
  nothing is known: `gone_with_each_holder`, `gone_each_round` and
  `from_a_vector` add with `+%`.
- *`ended_while_waiting`*, the owner that assigns to the future while its
  member waits through a borrow of it, left its set with a member, so
  [O5] refused it before [L3] was asked. It drains the set, and [L3]
  refuses it.
- *The Rails file* (`promises.rails`). 23 decisions had `→ ⊥` on an arm
  of `give`, of `take` or of a control that passes a `take` on, 33 arms
  in all. Nothing proves one of them impossible ([P6]), and each is
  written out. `two_tasks` drains its set; `alone` abandons on every arm; and
  the generic controls `relay<t>` and `wait<t>` held a value of their
  parameter type across an `await`, which their abstract instances are
  refused for ([TK4], [T1a]): they give the future back now, and
  `generic` takes from it.

The clause file has 71 runs now, two more, and 62 are compared; its runs
apply [E-Promise] 96 times, [E-Give] 67, [E-Abandon] 14, [E-Take] 44 and
[E-Rest] 6, counted by hand for the two runs added (`promises.rs`). The
Rails file has its 18 runs, all compared, with the rule counts of section
16.228.

**The clause file, held against the oracle.** `promise_rules.rs` asks the
checker of each of the 74 controls of `v2/tests/promises/e_promise.core`
(`check::check_each`; the seven named boundaries are checked first, and
each is accepted) and holds the verdict against the oracle's:

- Seven controls with a stuck run are refused, each by a clause that
  excludes its stuck state and in the words written for it in the table
  `REFUSED`: a promise left in a name and in a struct ([O5], X5), one
  overwritten ([O4], X5), one read and dropped with its temporary ([O3a],
  X5), a promise given twice and a future taken after it moved ([O2],
  X2), and a borrow of the future that an assignment ended before the
  await ([L3], X4).
- 65 controls with no stuck run are accepted. The six runs that end
  `deadlocked` are runs of controls among them.
- One pair: the run of `ended_while_waiting` is stuck in its member
  `takes_through`, which waits through a borrow of the future that its
  owner's assignment ended. The member is accepted, and the owner is
  refused by [L3], since the set holds the loan.

The file whole is refused for the first of the eight. Without them it is
checked whole, 66 controls and the two bodies of each of the seven
boundaries, with certificates that the kernel validates; its 63 runs end,
62 compared; and its expansion (Theorem 4), which keeps each decision on
a callee that binds a future, is checked too.

**Programs of their own** (`promise_rules.rs`, 13 tests with the two of
the clause file; each program runs in the oracle, and each that is
accepted has certificates that the kernel validates):

- *[TK8], [T1]: an obligation in whatever holds it.* A promise in a
  vector, a map, a box, a cell, a variant, a struct and a captured
  outcome of `give`, and both ends in the captured outcome of `promise`,
  each left at the end of its scope: stuck (X5) and refused by [O5] for
  the name of the holder. Each taken out and abandoned, and the captured
  operations decided, are accepted. A promise that an iteration of a
  loop makes and leaves is stuck and refused; given in its round, or
  passed on as a parameter of the loop, it is accepted.
- *[F6].* A named boundary that is given a promise and ends its work
  with it, and one that retains it and ends its contingency with it, are
  stuck and refused in the boundary and in its contingency; the first
  abandoning and the second giving are accepted, and the supervisor
  takes what the contingency gave.
- *[T3], [F2].* A promise, and a struct of a promise and a number, are
  held where a call may fault, and the fault abandons the promise. A
  struct of a promise and a lock that is not `on fault release` is not
  held there: stuck (X8) and refused by [F2].
- *[TK4] at `take`*, decided and captured. A member waits for a link with
  a lock and is stopped when its owner faults: stuck (X8, [E-Stop]) and
  refused in the member. With a lease, which the stop releases, the run
  ends by the owner's fault.
- *[TK5] at `take`*, decided and captured. The fault of a member arrives
  where its owner awaits `take`: without `faults` the owner is stuck (X8)
  and refused by [F1], at the line of the await; with it the run ends by
  the member's fault.
- *[L3] (a) at `take`*, decided and captured. A member opens the cell
  while its owner waits for the link, and the owner's opening is dead
  where it reads through it (X4): refused. With the opening not used
  after the await and the cell opened again, accepted. A future in a
  cell is not taken where it stands: the borrow from the opening is an
  operand of the await that ends it, and the member puts another future
  there meanwhile (X4, refused).
- *[L3]: `take` writes the future.* A borrow of the future made before a
  `take` on the place is dead at a `take` through it (X4, refused), and
  in the other order the program is accepted. Where a set holds an
  exclusive loan on the future, its owner does not take from the place:
  the run is stuck in the member, and the owner is refused. A shared
  borrow of the future that is passed on after the `take` is refused
  though the run ends (below).
- *Nothing known of what `give` and `take` select.* `⊥` on `gone` with
  the future held, and on `given` with it dropped; `⊥` on `abandoned` and
  on `cancelled` of a `take` of what was given, and on `given` of one
  that nothing gives: five programs whose runs end, each refused by
  [P6]. Four with `⊥` on the alternative that the run takes are stuck
  (X6) and refused. With the alternatives written out each is accepted,
  the one whose run ends `deadlocked` among them. A sum with `+` on what
  `take` gives, and one on what `gone` gives back, is refused by [P5]
  though the run ends, with the counterexamples `value = 4294967295` and
  `back = 4294967295`; with `+%` each is accepted.
- *[I10].* `makes()` has no operand and gives a new link each time. Two
  decisions on a control that gives what `makes` made take different
  alternatives where the future of the first is dropped: the arm that a
  pure operation would make impossible runs (X6), and [P6] refuses it;
  written out, the program is accepted. The same two decisions on
  controls with no end of a link in their signatures are accepted with
  the arm. A control that is given a promise, and one that is lent a
  future, are refused for a parameter of control type ([W14]).
- *[S3].* `SortTag::from_type` for a promise of `u32`, a future of `u32`,
  a borrow of a future of `bool` and a number; and a counterexample of a
  control with both ends in scope names its number alone.
- *The Rails file* is accepted with the abstract instances of its six
  generic controls, and the kernel validates its certificates. A generic
  control that holds a value of its parameter type where it awaits `take`
  is refused in its abstract instance by [TK4], while the program with
  its instance at `bool` runs and is accepted.

`promises.rs` and `promises_rails.rs` keep the oracle's side. The tests
of the two stand-ins hold the one that is left
(`compiled_code_refuses_a_program_with_a_promise_by_name`, and the same
for the Rails file), and the programs with a declared control of the
name of a form are accepted by the checker now.

**The prelude.** [`prelude.txt`](corpus/prelude.txt) lists `promise`,
`give`, `abandon` and `async take` with the contracts of section 3 of the
core, and says that none has a condition. Its test
(`each_contract_of_the_prelude_is_proved_by_the_checker_and_holds_in_the_oracle_rs12`,
`v2/tests/corpus.rs`) reads 23 entries, four more, two of them named
`take`: an entry that begins with `async` is passed on by an `async
control` that awaits it, and `promise`, which has no operand to take its
type from, by a decision that writes the type. The checker accepts the
program, and five runs more, 51 in all, take each alternative of the
four in the oracle (`given` and `gone` of `give`; `given`, `abandoned`
and `cancelled` of `take`), and one of them ends at rest.

**What the rules ask beyond what a run needs.** Each is pinned by a test
above.

- An alternative of `give` or `take` that no run of a program takes is a
  history of it all the same: each arm is written out ([P6]).
- Arithmetic on what `take` gives or `gone` gives back needs a test or
  an operator that cannot be stuck ([P5]).
- A shared borrow of a future is ended by a `take` on its place, though
  no operation reads a future through one.
- Generic code holds no value of a parameter type where it awaits, `take`
  or any other, since such a value is not fault-releasable ([T1a],
  [TK4]): each instance at a type that is fault-releasable would be
  accepted. It is the question of a bound on the kind of a type
  parameter again (review, RS1), and it is open.

**Breaks** (`m_cp9.txt`, `m_cp9b.txt`, `m_cp9p.txt` and their logs, of
the batch). Each is one change at one place. 38 of `v2/src` were run
against `promise_rules.rs`, `promises.rs` and `promises_rails.rs`: at
each site of `check.rs` that this step wrote (an alternative of `give`,
of `abandon`, of `promise` and of `take` made impossible; what `gone`
gives back and what `take` gives made known; a decided and a captured
`take` that is no `await`, that takes no fault of a member, that checks
no operand, that writes the contents of no cell), the two sorts, and the
kinds, the release at a fault, the obligation and the purity that
section 16.227 wrote and that the checker reads only now, in `typed.rs`
and in `resolve.rs`. 35 fail a test and three pass every test. None
showed a test that was missing. The three stay, since they change
nothing a program can show:

- *`give` and `abandon` change a collection*, and *an alternative of
  `promise`, `give` or `abandon` is impossible where a collection is
  shaped* (`changes_collection`, `shape_facts`). The two questions are
  asked of the nine operations that write a collection alone, and the
  three operations stand in both because the matches are exhaustive.
- *a body that awaits `take` has no run of its own*
  (`Program::control_is_pure`). The question is asked of a control that
  is not `async`, and goes through the controls that it calls and the
  boundaries that it supervises, none of which is async ([W10]): no body
  that it reaches awaits. The arm stands beside those of `await f` and
  `await next`, which no program reaches either.

Nine breaks of the text of the prelude were run against its test, and
each fails it: `gone` without its payload, `give` with one alternative,
`take` without `cancelled`, not awaited and given the future by value,
`abandon` with a second alternative, `promise` making two promises, and
two conditions. With the condition that `gone` gives back what was given
the checker refuses the entry ([P4], "on history [give.gone] with value
= 1") while every run holds it: the test pins that the checker does not
know it. With the condition that `take` gives 0 the checker refuses and
the oracle's run is stuck too (X7).

**The search for programs without a promise.** The first 300 programs
of each of slices 2 to 5, none of which holds a promise, were checked
with the checker of section 16.228 and with this one (`vn2 fuzz --slice
N --seed 1 --count 300 --seconds 10`, release builds): the four reports
are byte-identical, the line of the search included (55,965 queries and
5,468,771 nodes of diagrams in slice 2, 49,904 and 3,359,295 in slice 3,
83,407 and 4,908,844 in slice 4, 93,222 and 7,334,975 in slice 5). What
the checker asks of a program without a promise did not change.

Not done, and where it stands. Compiled code has no link and refuses by
its stand-in, so no program with a promise is compiled and none runs
natively. The generator writes no promise, so no campaign reaches these
rules: they rest on the clause file and the tests above. `await first`
is neither specified nor built. That a run does not come to rest is
proved by nothing. A promise that stands directly in a box is taken out
by no form, since a box is consumed only where a box is expected ([C1]):
a program that makes one is refused by [O5], and a variant with a promise
is what a box holds. In Rails `forward promise()` and `capture promise()`
are refused, since nothing in them writes the type of what is promised;
`Δ promise()` and `■ Δ promise()` are read. The prelude's test asked,
the surface says so now (section 4.3, with an entry in its list of
changes), and two programs of `promises_rails.rs` hold the refusals, in
the words of the core ("`promise` is not a control [C1]"): its table has
51 refused programs and 19 read beside them. The runs that cancel their
root are still those of section 16.227: no run cancels the root while a
task waits for a link in a callee that it awaits. The names of the forms
and of `deadlocked` are the author's ([proposal](sharing-proposal.md),
section 8).

### 16.230 Promises in compiled code, 16 December 2026

The step that section 16.229 left for the backend: compiled code has the
link of a promise, and the stand-in that refused every program with one
(`codegen::promises_not_compiled`) is gone. The runs of the clause file
and of the Rails file that end, and those of two files written for this
step, end in compiled code as they do in the oracle and in the erased
semantics, at both widths, unoptimized and optimized. **The promise is
still not done.** The C interface of a program that uses one is not
written: `vn2 emit-c` refuses such a program by a stand-in
(`codegen::promises_have_no_header`), so no C host runs one, and what a
program does at rest outside the native harness is compiled and not run.
The generator writes no promise, so no campaign reaches this code. `await
first` is neither specified nor built.

- **The link** (`v2/src/codegen/links.rs`). A promise and a future are
  each the address of their link ([R1]), which is storage of its own:
  three words, the state (`open`, `full`, `spent`, `gone`; core section
  6.12), the member task that waits for it and that task's scheduler, and
  after them what was given, at the layout of the promised type. `promise`
  asks the host for it, a request that the host may refuse as any other
  ([E-Exhaust]), and which the frame refusal `promise` of the oracle
  names. The link is freed when the second of its two ends goes: by
  `give` or `abandon` on a link that is `gone`, or by the future where
  the link is `full` or `spent`.
- **The four forms.** `give` leaves the value at an open link, makes it
  `full` and wakes a task that waits; on a link that is `gone` it frees
  the link and the value is the giver's again (`gone`). `abandon` makes
  an open link `spent` and wakes, or frees one that is `gone`. `await
  take` reads the future through its borrow, gives up the turn, and with
  the turn again completes by the state of the link: `given` takes the
  value and makes the link `spent`, `abandoned` finds it `spent`, and
  `cancelled` finds it still open.
- **The ends of a scope.** A promise is an obligation, so no scope that
  ends otherwise than by a fault or a stop holds one, and it needs no
  drop; a fault or a stop releases it, which abandons it ([T3]). A future
  needs a drop: it leaves its link ([T2]), an open one is `gone` from
  then on, and what was given and not taken is destroyed with it, by the
  drop of the promised type.
- **Waiting** (`v2/src/codegen/task_set.ll`). The await has three shapes,
  by where it stands. *In a program with no task set* the task is alone
  in its run: it asks the host once whether its root is to cancel
  (`@vn2_take_alone`), and has the turn where its link is not open or it
  is cancelled. *In a root task of a program with sets* it chooses the
  turns itself, as at `await next` (`@vn2_choose_taker`): it is task zero
  while its link is not open or it is cancelled, its members take their
  turns meanwhile, and a member's fault is delivered to it there
  ([E-MemberFault]). *In a member task, or in an activation of one*, the
  member blocks and gives up its turn (`@vn2_wait_link`), with the link
  kept in its frame. The header of a member has one word more, the link
  that it waits for, and the link names its waiter: `give` and `abandon`
  find the task by the link (`@vn2_link_wake`), a cancelled set and a
  cancelled root find it by the header (`@vn2_wake_takers`), an owner
  that takes a member's fault is made ready as it is at a host await
  (`@vn2_ready_owner`), and a stop clears both words, so that a link
  whose future outlives the stopped task (a task that waited through a
  borrow) names no one (`@vn2_detach_members`). The scheduler has one
  word more, the count of the members that wait for a link, which the
  two cancellations read before they walk the members. A member that
  awaits `take`, in its body or in a callee, can be stopped there as one
  that awaits the host can (`StopTargets` in `codegen/tasks.rs`), and a
  program whose only await is a `take` asks the host in each turn
  whether its root is to cancel (`root_cancel::needed`).
- **A run at rest** ([E-Rest], [R7]). Where a task that chooses turns
  (the root at `await take` or at `await next`) finds no task ready and
  no member that waits for the host, the run is at rest. The host was
  asked in that turn whether the root is to cancel, as in every turn of
  the oracle's scheduler, so the request at the turn `n` wakes the tasks
  exactly where it does in the oracle. The native harness ends such a
  run and goes on with the next, and writes `DONE n deadlocked`; the
  directives of a file that expect `deadlocked` are runs of compiled
  code now (`script::native_runs`). A program's own code stops the
  process (`@vn2_deadlock`, a trap), as it does where the execution is
  `exhausted`: [R7] has release code wait only for a request that its
  launch policy can still deliver, and the hosts that exist answer in
  the turn or not at all. A launch policy that delivers a request later
  is not built.

**The code asked nothing of the specification.** [R1] and [R7] say what
is built.

**Found: RB34, a temporary destroyed twice** (review section 7). The
clause file reads a field of an element of a vector that no name holds,
`[holder {f, 4}][0].n`, and the compiled run died there. Compiled code
took the element out of the vector as a value, destroyed the vector with
its elements, and then destroyed the element again as the temporary of
the field. The defect is older than the promise and needs none: any
path of two components out of a value that no name holds, and any
component that is no `copy` read by `len`, `clone` or `=`, freed
storage twice, or read it after it was freed. A read operand is now
either a place or a component of a temporary with the temporary that
owns it (`IrEmitter::emit_read_operand`), and the temporary is destroyed
once, by the reader of the last component, as the erased semantics
destroys it ([E-Temp]). Text interpolation had a walk of its own for the
same reason and uses this one. `v2/tests/slice2/checked_temporary_paths.core`
(six controls, which the checker accepts: fields of elements, elements
of fields, fields of fields, elements of elements, paths through boxes,
and components measured, cloned and compared) runs in the suite of slice
2 at both levels; before the change each of its six runs died in
compiled code. The checker could not be given a literal vector of
vectors there: it does not know the length of an element of a vector
literal, so the nested vectors are clones of an argument whose lengths a
precondition states.

**A defect of this step's first draft, found before it was committed.**
The first tests were the clause file and the Rails file, both programs
with task sets, and compiled code named the type of a link's three words,
which only the text for task sets defines. A program with a promise and
no task set did not compile. `promises/alone.core` showed it; the three
words are written out where a link is made.

**Tests** (`v2/tests/promises_native.rs`, eight tests; each run is
compared with the oracle and the erased semantics, and a compiled run
that leaves an allocation live or frees one twice does not end as they
do).

- The clause file `promises/e_promise.core`: the 62 of its 71 runs that
  end (54 `done`, one `faulted`, one `terminated`, six `deadlocked`), at
  both widths and both levels. The Rails file: its 18 runs.
- `promises/alone.core`, a program with no task set, which the checker
  accepts whole: 26 runs, five of them `deadlocked` and one `faulted`.
  What is promised owns storage (a text of `trim`, a struct that holds
  one, a vector of boxes, a future of a text), given and taken, left at
  the link, come back from a link that is gone, a full link within a
  full link, a `take` in a callee and a link that passes into a `run`.
  Its code has no scheduler, and its ten `take`s each call
  `@vn2_take_alone`.
- `promises/callees.core`, which the checker accepts whole (491
  certificates): 80 runs, twelve of them `deadlocked`, in which a task
  waits for a link inside a callee, one activation deep and two. A
  member is woken there by what is given, by an abandoned promise, by
  the cancellation of its set after it began to wait and before its
  first turn, and by the host's request to cancel the root: 35 runs
  carry such a request, and for each shape the last turn at which it
  still finds the task waiting and the first at which it comes too late
  are both stated. A member is stopped there when its owner faults in
  its own turn, and when the host gives a fault to an owner that does
  not unwind in its own turn, so that only its `take` makes the member
  one that can be stopped; nothing after a `take` at which a task is
  stopped, or takes a fault, runs. One that waited through a borrow
  leaves the future where it is, and what is given afterwards is taken
  by the owner; a member that holds the promise in a callee is stopped
  and the one that waits is woken with `abandoned`; a task that owns a
  set, the root or a member, takes the fault of a member of it where it
  waits, and a member that does so through a borrow of its owner's
  future is forgotten by the link; one member gives in a callee what
  another takes in a callee; the root waits in a callee while a member
  holds the promise; a member that took what was given is stopped where
  it waits for the host, after which the root comes to rest at a `take`;
  and the root and a member each wait for the link that the other
  gives, which is a run at rest unless the host cancels the root.
  Section 16.229 said that no run cancels the root while a task waits
  for a link in a callee: these do. The callers of the three ways to
  wait are counted: `@vn2_choose_taker` only from controls and
  boundaries that a root runs, `@vn2_wait_link` only from members and
  their nested activations.
- A program whose only await is a `take` (five runs, two of them at
  rest): the host is asked in each turn whether its root is to cancel,
  so a `take` that waits ends `cancelled` where the request comes in
  time, and the run is at rest where it comes too late.
- The frame refusal `promise` ends the compiled run as it ends the
  oracle's, `exhausted` before the link is made and whole where the run
  is given the links it asks for, in the same process twice.
- Each request for storage of 53 runs of the three files (17, 25 and
  11) is refused in turn (the link, the frame of an activation that
  waits, what is given): 152 refusals (39, 95 and 18) end a run
  `exhausted` with the beginning of its trace, and the same run after
  each ends as it does alone, at 64 bits unoptimized and at 32 bits
  optimized.
- The code of each of the four files without the harness is a module
  that `clang` accepts, at both widths and both levels.

The two tests that held the old stand-in (`v2/tests/promises.rs`,
`promises_rails.rs`) asked `emit_llvm`, the harness and `vn2 emit-llvm`
for the refusal. That was right for a backend without links and is wrong
now: they hold the header's stand-in, and ask that the code of each
program is emitted. The test that section 16.229 names,
`compiled_code_refuses_a_program_with_a_promise_by_name`, is
`the_c_header_of_a_program_with_a_promise_is_refused_by_name` since, and
the same for the Rails file.

**Breaks.** 87 changes of the code, each made alone and run against the
tests of this step. Six of RB34's walk, each of which fails the tests of
slice 2. 81 of the links: 34 in `links.rs`, 35 in `task_set.ll`, seven
in `codegen.rs`, two in `tasks.rs`, two in `script.rs` and one in
`root_cancel.rs`. 65 failed a test at once. Of the 16 others, one did
not build and was written again, and 15 passed every test; each led to
a scenario or a test above (the program whose only await is a `take`
among them), after which 11 fail. Five pass every test, and none can
change what a run shows:

- *the count of the members that wait for a link stays where a member
  is woken*, and *a stopped member that waited is still counted*: the
  count is read only to decide whether a cancellation walks the members
  of a set, and the walk asks each header whether its member waits. A
  count too high costs a walk; one too low would skip a member, and the
  break that counts no member that waits fails.
- *a stopped member still names its link*: a stopped member is out of
  its scheduler's list, so nothing reads its header, and `@vn2_spawn`
  clears the word where the frame is used again.
- *a task alone picks no turn at its `take`*: in a program with no task
  set a run has one task, and a choice among one changes nothing; the
  pick is kept so that compiled code asks the host what the oracle's
  scheduler asks at every turn.
- *the root that waits for a link does not first take a member's fault
  that is pending*: a member's fault is recorded only where a member has
  just taken its turn (`@vn2_step_member`), each loop that chooses turns
  returns right after that step, and the task that owns the set asks for
  the fault right after its await, takes it, or is stopped and returns
  to its owner; an owner that runs in a member is made ready at once
  (`@vn2_ready_owner`). So no loop is entered with a fault pending. The
  guard is copied from `@vn2_choose_owner_polled`, which has the same
  entry.

**The code of programs without a promise.** The old `vn2` (`c18fe2a2`)
and the new one were given each `.core` and `.rails` file under
`v2/tests` at both widths: 584 files, 1,168 emissions. 544 are the same
text, 448 are refused by both (the 223 files that the suite holds to be
refused, and a module that one of them imports), and the eight that only the old one refuses are the four files
of the promise. 168 differ. In the 164 of the 82 programs with task
sets, every function of the program is the same once the functions of
`task_set.ll` are set aside, the names of the values in a function are
renumbered, and an index of the old code into a member, its header or
an ordered member past the seventh word is moved by one: they differ by
the two words, by the type of a link, by `@vn2_deadlock`, and by the
functions of a link in the text for task sets, which such a program
defines and never calls. The other four are the two files of RB34's
paths, `checked_box.core` and `checked_temporary_paths.core`: their
controls read a component of a temporary in place and destroy it once,
with one new drop function, and the rest of their code is the same but
for the numbers of its functions.

Not done, and where it stands. No C host runs a program with a promise:
the header is refused by its stand-in, so what a program's own code does
at rest is accepted by `clang` and run by nothing. The generator writes
no promise, so no campaign reaches links: this step rests on the four
files and the tests above. A launch policy that delivers a request to
cancel after the run came to rest is not built. `await first` is neither
specified nor built. The names of the forms and of `deadlocked` are the
author's ([proposal](sharing-proposal.md), section 8).

### 16.231 The C interface of a program with a promise, 16 December 2026

The step that section 16.230 left for the C interface: `vn2 emit-c`
writes the header of a program that uses a promise, and the stand-in
that refused it (`codegen::promises_have_no_header`) is gone, so no
stand-in of the promise is left. **The promise is still not done.** The
generator writes no promise, so no campaign reaches links, and `await
first` is neither specified nor built.

- **No link crosses the interface** ([W17]; `codegen::in_the_c_interface`).
  No type in the signature of an extern control holds an end of a link,
  nor any in that of the control with which an execution starts (core
  section 8). So no host holds a promise or a future, and no declaration
  of the header holds one. A defined control whose signature holds an
  end of a link starts no execution: it has no entry `vn2_call_<name>`,
  in the header or in the code, and the header has no constants of its
  alternatives. A control that uses a promise only in its body has its
  entry, as any other. A struct, a variant or an outcome type with a
  field or a payload that holds an end of a link is in no signature of
  the header, which leaves it out; a type that holds none stays beside
  it. The map types of the header, with their accessor functions
  (section 16.46), are those of the controls in the interface.
- **A host of a program with a promise** is asked for nothing new. The
  program asks it, in each turn, whether its root is to cancel
  (`vn2_should_cancel_root`), and for the turn among the ready tasks
  (`vn2_pick_turn`), as any program with tasks does, and as a program
  whose only await is a `take` does since section 16.230. The tasks of a
  run share their links among themselves.
- **A run at rest** stops the process of a C host, as an execution that
  ends `exhausted` does ([E-Rest], [R7]): `@vn2_deadlock` is a trap. What
  the host wrote before the rest is written.
- The scan `Program::first_use_of_a_promise`, by which the stand-ins of
  sections 16.227 to 16.230 named the first declaration that uses a
  promise, served nothing else and is gone with them.

**The code asked nothing of the specification.** [W17] and [R7] say what
is built.

**Tests.**

- `v2/tests/promises/c_host.core` (new; the checker accepts it whole,
  76 certificates): a root gives to a member, which takes in its body
  and gives back one more through a promise of its own, while the root
  waits for it at `take` (`relay`); and a member waits for a link that
  its owner gives only after it has waited for the member (`rests`).
  Nine runs: two at rest, and five with a request to cancel the root at
  a turn, for each root the last turn at which the request finds a task
  waiting and the first at which it comes too late.
  `v2/tests/promises_c_host.rs` builds the driver `promises_c_host.c`
  with the program's code and header, at both widths, unoptimized and
  optimized. The driver runs each directive with its choices (the turns
  that it picks, the turn from which it cancels the root), and what it
  writes of the seven runs that end, their events and their ends, is
  what the oracle and the erased semantics give. Each of the two runs at
  rest, run alone, ends the process by a signal, after the events before
  the rest. The header declares the entries of the two roots and none of
  the two members, whose signatures hold a future.
- `v2/tests/promises.rs`
  (`the_c_header_of_a_program_with_a_promise_leaves_out_what_holds_a_link`):
  nine programs with a promise in a control's body, by an operation, in
  a signature, in a payload, in a boundary, in a struct, a variant and an
  outcome type, and in a function, each beside a control that uses none,
  before it and after it, at both widths. The entries of the header and
  the wrappers of the code are those of the controls whose signatures
  hold no end of a link, and the types that hold one are left out; a
  struct and a variant that hold none stay beside them. The clause
  file's 74 controls have 59 entries; the 15 left out are named, and its
  header has no struct, since each of its structs holds a link. `vn2
  emit-c` writes the header that `emit_c_header` gives.
  `promises_rails.rs` holds the same of the Rails file, control by
  control.
- `v2/tests/promises_native.rs`: the header of each of the four files of
  that suite is accepted by `clang -std=c11 -Wall -Wextra -Werror` at
  both widths, with the code.

The tests that held the header's stand-in asked for its refusal, which
was right while the header had no rule for a link and is wrong since;
they hold what the header leaves out (the test that sections 16.229 and
16.230 name is
`the_c_header_of_a_program_with_a_promise_leaves_out_what_holds_a_link`
now, and the same for the Rails file). One test of `promises.rs` asked
the scan which of three programs uses a promise; it asks the checker of
each, as it did.

**Breaks.** Ten changes of the code, each made alone, and each fails a
test: the two halves of `in_the_c_interface` (a parameter and a result
that hold a link), the header's leaving out a struct, a variant and an
outcome type that hold one, an entry for every control in the header,
a wrapper for every control in the code, the map types of every control,
a struct that holds a link written with a type that C does not know
(which the header's test with `clang` fails), and a run at rest that
ends its process normally (which the C host's test fails).

Not done, and where it stands. The generator writes no promise, so no
campaign reaches links: this step rests on the five files and the tests
above. A launch policy that delivers a request to cancel after the run
came to rest is not built, and the host has no way to wait for one. `await
first` is neither specified nor built. The names of the forms and of
`deadlocked` are the author's ([proposal](sharing-proposal.md), section
8).

### 16.232 Generated promises, 16 December 2026

`vn2 fuzz --slice 5` writes promises (`v2/src/generate/valid/promises.rs`),
so the campaigns reach the promise of sections 16.227 to 16.231 in the
oracle, the erased semantics, the checker and compiled code, and runs that
come to rest. One program of slice 5 in four has them
(`Generator.promised`), and that choice and every choice of a step come
from a random source of its own (`promises`), so a program without
promises is the program it was: the first 600 programs of each of slices
1 to 4 are the same bytes as before (`vn2 fuzz --slice S --seed 1 --count
600 --show`), and of the first 900 of slice 5, 225 changed, the 225 that
have promises. **The promise is still not done**: no generated task
shares a cell, `await first` is neither specified nor built, and a link
carries an integer and nothing else (below, what is not done).

**What a program with promises declares.** Four controls, of one integer
type that the program draws, after every other declaration (after those
of cells, where the program has both):

```
async control give_promised(g : promise⟨τ⟩, x : τ) ■ { gave {} │ back {v : τ} }
async control take_promised(f : future⟨τ⟩) ■ { got {v : τ} │ none {} │ stopped {} }
async control relay_promised(f : future⟨τ⟩, g : promise⟨τ⟩) ■ { passed {v : τ} │ none {} │ stopped {} }
contingent control forget_promised(f : future⟨τ⟩) ■ { done {} }
```

`give_promised` gives what it is given and says whether the future was
there; `take_promised` takes through a mutable name of its own and ends
with what `take` selected; `relay_promised` takes from one link and gives
one more (`v +% 1`) to another, or abandons it; `forget_promised` lets the
future it is given go at its end, so that its link is `gone` ([E-Take]).
Each holds an end of a link in its signature, so no execution starts at
one ([W17]), and the harness, which draws no value of a link
(`host::ValueDraw::value`), starts no run at one: they run as members of
the sets of episodes, and `forget_promised` as a callee. An async control
with an episode that awaits is run, spawned or awaited as the generator
writes any async control, so a `take` waits in a root, in a member and
in a callee that a task awaits: of the 225 programs, 26 await or run
such a control from another (`Δ await`, `Δ run`), and of those 6 await
and 13 run one that takes itself. Of the 225
programs with promises among the first 900, 94 have no episode, and each
of those is the program it was with the four declarations after it.

**Episodes.** In a program with promises a statement of phase 5 is, one
time in two (after the step of cells, where the program has both), an
episode: statements written together, whose links, ends and sets are
names that the environment of the generator never holds. Each promise an
episode makes is given or abandoned in it, or passed to a member that
gives or abandons it ([TK8], [O5]); each set it binds has one member and
is drained in it by two `await next`, the first of which finds the
member and the second `empty`, with `⊥` on the other arm of each ([TK2],
[TK6]); a future is left to the end of its scope or passed on. What an
episode gives the statements after it is at most one plain name, bound by
one guarded bind on each arm of its last decision, of which the
generator knows what its type says and no more: nothing is known of what
`give` selects or of what `take` gives ([TK8]). The values given are
literals from 0 to 100 and integer names of the body that are not lent;
a member computes by `+%`.

An episode that awaits is written only in the body of an async control,
outside a contingency and the work of a named boundary, where an `await`
can be ([TK4]): the names that may not be held where a task waits are
ended first, as before any `await` the generator writes
(`Generator::stoppable`, `discharge`). There, three episodes in four
await; elsewhere none does. The one that does not await makes a promise,
lets its future go first half of the time (by `forget_promised`), and
abandons the promise one time in four, or gives, with a name bound to a
literal on `given` and to what comes back on `gone`. The five that await,
drawn with the weights 2, 2, 2, 1 and 1:

- **alone**: the task gives (three times in four) or abandons, and
  takes, one time in three twice, which finds `abandoned` the second time
  ([E-Take]);
- **a member gives**: `give_promised` is spawned with the promise, and
  the task takes;
- **a member takes**: `take_promised` is spawned with the future, and the
  task gives or abandons before it drains the set, which gives what the
  member took;
- **a relay**: `relay_promised` is spawned with the future of one link and
  the promise of a second; the task gives or abandons the first and takes
  from the second;
- **at rest**: the task takes before anyone can give, and gives after.
  A run that gets there comes to rest and ends `deadlocked` ([E-Rest]),
  unless the host cancels the root, whose `take` then selects `cancelled`.

**Counts.** Of the first 900 programs of slice 5, 225 have promises and
131 of those at least one episode, which make 232 promises between them:
they give 155 times and abandon 54, take 53 times, let a future go 82
times, and spawn `give_promised` 15 times, `take_promised` 14 and
`relay_promised` 8 (counted in the text of the programs before the four
declarations). 58 of the 225 have cells too. Of the first forty programs
fourteen have promises (seeds 3, 7, 8, 9, 18, 21, 26, 27, 31, 34, 35, 36,
38 and 40) and seven an episode (3, 8, 9, 26, 27, 31 and 35). In a
release build, `vn2 fuzz --slice 5 --seed 1 --count 300 --seconds 10`
accepts all 300 programs and has no finding, on 57,492 runs where
checkpoint 2 had 57,408, of which 98 come to rest and end `deadlocked`
(in seeds 8, 31 and 103); the search asks 95,977 queries (93,222
before) and builds 7,818,432 nodes of diagrams (7,334,975), and
7,682,844 since RC56 was closed (below). Of the
constructs, `pass-on-operand` is no longer reached in those 300 (seed
250 had it; the breadth harness reads it at seed 409 now, below). The
same command for slices 2, 3 and 4 prints the same bytes as at
checkpoint 2.

**The harness.** A run that ends `deadlocked` was a finding of the
campaigns, of the kind `deadlocked`, since no generated program had a
promise; with the first, 98 runs of the 300 programs were findings.
It is an end of a valid program now ([E-Rest], the author's choice of 15
December 2026), as `exhausted` is: the campaign compares it with the
erased run and with the compiled runs, keeps it for those, counts it,
and prints ``n of the runs come to rest and end `deadlocked` `` and
``n of the compiled runs end `deadlocked` `` where `n` is not 0, so that the
reports of programs without promises are what they were.

**Found with it: the mutants were of a tree that was not the program
read (RG22, review section 4; found and closed here).** The first draft
wrote `await next(u)` as an `await` of an operation named `next` with
the set as its operand, which prints as the reader's form does
(`CallMode::AwaitNext`, with the set as its operation). The campaign
reads the printed text back, asks that it print the same, which it did,
and resolves, runs and checks what it read; but it makes the mutants of
the tree that the generator wrote and resolves each as a tree, and
`resolve` refused that tree (`next` is not a control, [C1]). So every
mutant of such a program was counted as refused by `resolve` and none
as a finding: all 334 of seed 3. The campaign now asks that the
generated tree have the shape of the tree that its text reads back to,
which is that tree but for the line of each declaration and statement
(`fuzz::shape`), and a tree of another shape is a finding of the kind
`reader`.
`a_generated_tree_that_is_not_the_tree_its_text_reads_back_to_is_a_finding_rg22`
(`v2/src/fuzz.rs`) holds it with a program written by hand whose first
`next` is rewritten so: the two trees print alike, the rewritten one
does not resolve, every one of its mutants is refused, and its campaign
has that finding and no run, where the program as written has runs and
none; and a generated program differs from its reading in its lines
alone. The 50,000 programs of seeds 1 to 10,000 of the five slices,
which hold the seeds of every campaign, each have the shape of their
reading.

**Coverage and the harness tests.** Coverage counts `promise-made`,
`promise-given`, `promise-abandoned` and `promise-taken`
(`BREADTH_CONSTRUCTS` has 85 names). The breadth harness asks that the
runs of its programs (seeds 1 to 63) evaluate [E-Promise], [E-Give],
[E-Abandon], [E-Take] and [E-Rest], that some come to rest, and that the
four names be counted. Programs that the tests pin changed, and each pin
that went is replaced by one that holds what it held:

- in the breadth harness, `view-field-f32` is read at seed 642 (seed 527
  held it), `recursive-float` at seed 285 (375) and `pass-on-operand` at
  seed 409 (250);
- the checker's harness reads seeds 127, 285, 409 and 642 besides, for
  `float-map-insert-f32` (which seeds 375 and 527 held), `recursive-float`,
  `pass-on-operand` and `view-field-f32`, and accepts 49 programs where it
  accepted 45;
- the test of RG21 that counts what the runs of the first forty programs
  of slice 5 leave behind their borrowed arguments counts 2,536 runs lent
  a place and 1,036 that leave another value there (2,525 and 1,050
  before): of the forty, seeds 3, 8, 26, 27 and 31 changed, each with an
  episode, and the runs of every other program are those they were;
- the test of the cells' declarations finds the four controls of a
  program with promises after them, and 143 programs with an episode of
  a cell where it found 142: five programs with both changed from their
  first episode of a promise on, and of them seeds 200 and 426 have no
  episode of a cell any more, and seeds 206, 702 and 823 have one now.

**Two mutation kinds**, one aimed at the obligation of a promise and one
at `take` (section 8), after every other kind, so that the mutants of a
program are those it had before them: after a statement that gives or
abandons a promise held by a name, `AbandonGiven` abandons the name again,
under the guard of the statement; before an `await take(&~p)`,
`MoveTaken` binds the root of `p` to a fresh name where the root is no
borrow name, under the guard of the `take`. Either reads a name that
holds nothing (X2 [O2]). On the fourteen programs with promises among the
first forty (`vn2 fuzz --slice 5 --seed N --count 1 --mutants --seconds
10`), the two kinds make 85 mutants, 52 `AbandonGiven` and 33
`MoveTaken`; the checker rejects all 85, 13 of them have a stuck run (7
and 6, all in the seven programs with an episode), and no campaign has a
finding. Each of the seven programs without an episode has five, all in
the four controls, at which no run starts ([W17]). A mutant of either
kind is stuck wherever a run reaches it, so the 72 with no stuck run
change a statement that no run of the harness reaches.
`a_promise_consumed_twice_or_a_future_moved_before_its_take_is_stuck_and_rejected_o2`
(`v2/tests/generated_promises.rs`) holds the seven mutants of a written
program to their details, their places and their guards: each of the
four that a run reaches is stuck X2, and the checker rejects all seven by
[O2]. `the_mutants_of_generated_promises_are_rejected_with_their_stuck_runs`
holds the counts of seeds 3 and 8.

**Tests of the episodes.**
`each_episode_is_accepted_and_gives_what_following_it_gives`
(`generate/valid/promises.rs`) draws each of the six episodes 64 times for
links of each of the nine integer types. Each drawn episode is made a
control `sample(n)`, async where the episode awaits, after the four
declarations; the test follows its statements by hand, with links in a
store and members that run, in the order of their spawns, whenever the
task waits, for four inputs and once more with the root cancelled at its
first turn; it asks that the checker accept the program, that the oracle
and the erased semantics give what following gave (`deadlocked` where
following comes to rest), that the name given to the body be known by its
type alone, that no name be read that has moved, is lent or is of another
integer type, and that every form an episode writes be among those drawn.
`one_program_in_four_has_promises_declared_after_every_other_declaration`
holds the rates and the place of the declarations over the first 900
programs; `no_run_of_the_harness_starts_at_a_control_that_holds_an_end_of_a_link_w17`
the runs of the harness; and
`a_run_at_rest_ends_deadlocked_in_every_semantics_and_is_no_finding` the
16 runs of seed 8 that come to rest, and its 32 compiled runs that end so
too (`v2/tests/generated_promises.rs`).

**Breaks** (`m_cp3_gen.txt`, `m_cp3_fuzz.txt`, `m_cp3_mut.txt`,
`m_cp3_misc.txt`, `m_cp3_rerun.txt` and their logs, of the batch). Each
is one change at one place, run against the tests of this step. Of the
38 of the first round, 30 fail a test, one did not build (a harness that
draws a link for a parameter that holds one), and seven passed every
test. Each of the seven showed a test that was missing or a condition
that was not needed:

- *the value given and taken is dropped* and *a member's payload is
  dropped*: the test followed the links and asked nothing of what a name
  bound on an arm holds. For each episode it follows, it asks now that
  the name bound on the selected arm hold the integer that following
  put in the link (`carries_the_payload`).
- *the names that a stop cannot release are not ended before an episode
  awaits* (`discharge`): of the first 900 programs of slice 5 this
  changes seed 709 alone, which the checker then refuses by [TK4], and
  no test read that seed.
  `an_episode_that_awaits_ends_first_what_a_stop_cannot_release_tk4`
  (`v2/tests/generated_promises.rs`) holds it: `v10` is ended before the
  first `await` of the episode, and the checker accepts the program.
- *an episode that awaits is written in any unit*: the condition that
  the unit be the body of a control asked again what `stoppable` asks,
  which is false in a contingency and in the work of a named boundary,
  the other two units. It is removed; no program changes.
- *a future lent to a control is moved before its take*, *no mutant in
  the body of a loop* and *none in the work of a boundary*: no program
  the tests read has a `take` through a borrow name, or a promise given
  in a loop or taken in a boundary. The written program of
  `a_promise_in_a_loop_or_a_boundary_is_mutated_there_and_a_borrowed_future_is_not_o2`
  has all three, and the test holds its three mutants to their places
  and their details, each stuck X2 and rejected by [O2].

The other six that passed, and the one that did not build, written
again so that it builds, were run again against the tests above, and
each of the seven fails one now.

**Compiled code, and RB35, found and closed here.** Each of the 225
programs with promises among the first 900 was run with `vn2 fuzz
--slice 5 --seed N --count 1 --native --seconds 10`. The checker accepts
all 225; of their 43,890 runs in the oracle, 365 (in twelve programs)
come to rest, and the 87,780 compiled runs, at both widths and levels,
end as the oracle's do, 730 of them `deadlocked`, with no finding. The
first time, nine programs (41, 91, 136, 200, 315, 471, 674, 699 and
893) had four findings each: clang
refused their modules. In each, a member spawns a control of the
generator, which is declared after every other declaration, and the
frame of a member that spawns a leaf member once holds that member's
frame inline (`tasks::spawn`); the type of each member's frame was
written just before its code, in the order of declaration, so clang
read the owner's code before the type of the inline frame was defined.
That is older than the promise: a member declared before the leaf
member it spawns is refused without one (RB35, review section 7). Each
member is now emitted after the members of its own sets
(`tasks::children_first`), and
`a_member_that_spawns_a_member_declared_after_it_compiles_rb35`
(`v2/tests/backend_slice4.rs`) runs such a program in compiled code at
both widths and levels as in the oracle; it failed in clang before the
change.

**The campaigns, and RC56, found and closed here.** The twenty campaigns
of the gate (`v2.yml` of `bf035943`) ran on the checkpoint before this
paragraph. Of the 10,000 programs of slice 5 the checker accepted 9,999:
seed 4955 reached the limit of [J6] on an obligation that repeats a bind
of nested calls of a function with a conditional, in a control with no
promise. The checker was not changed by this step, and the checker of the
checkpoint before reaches the limit on the reduction of four lines too:
the gap is older than the promise, and the generator only drew the
program now. The term of a conditional that is not a formula was a fresh
name each time it was written ([I14]); it is one name for its condition
and branches now (`Solver::conditional`; fact logic [I14] and change
42; review section 5, RC56), and seed 4955 is accepted. Over the first
300 programs of slices 2 to 4, which write no conditional expression,
the reports are the same bytes as before it; over those of slice 5 the
same but for the line of the search: the same queries, 1.7% fewer nodes
of diagrams, and no other count larger but the candidates decided by an
earlier lemma (6,047 to 6,110). The six breaks of the
change are in the review: five fail a test, and the sixth showed that
the type was not needed in the key, which no longer holds it.

**The audit of slice 5**, drawn again (`vn2 audit --slice 5 --seeds 40
--count 100 --draw 1`; `v2/tests/audit/slice5.txt` says the rest). Of
the first forty programs fourteen changed, so the 28 pairs of eleven of
them left the draw, and ten of unchanged programs fell past its end. The
38 that came in are each explained: 35 ordinarily equivalent and three
valid, and two of them are of controls of the generator, which no run
reaches. No mutant of the two new kinds is among them, since the
checker rejects every one. The draw tried 145 mutants (26 refused by
`resolve`, 19 rejected) and ran the 100 it kept on 221,424 runs; 76,680
of those were lent a place, and each of the 192 that leave another
value there than the program's run ends otherwise or has other events
as well. The test that counts the explanations of slice 5 that set
apart a storage request counts nine, where it counted fourteen: five
such entries left the draw and none came in.

What is not done. No generated task shares a cell, and no generated
`take` is written in an `await first`, which does not exist. A link
carries one integer type of the program; no promise or future is held in
a struct, a vector, a box, a cell or a map, none is lent, and none is
given to the host, which [W17] forbids. The members that are given an
end of a link are three of the four declared controls, one to a set; no
other control of the program has one among its parameters, and an
episode in the body of an async control of the program runs in a member
only where the generator spawns that control, as it spawns any other.
The two mutation kinds were run on the fourteen programs with promises
among the first forty, which the campaign of slice 5 with mutants
covers, and on no later seed. The mutants of the three members have a run
only where an episode spawns them.

### 16.233 `await first`: read and run in the core text, and not yet in Rails, checked or compiled; RO26, 16 December 2026

The third part of the sharing that the author chose for the port of
phase 8 (14 December 2026; [proposal](sharing-proposal.md), section 3.3),
with the author's answers of 16 December (core section 11, RF1 and RF2):
a task awaits several operations at once, cancellable operations of the
host, `take` of a future and `next` of a task set, each at a site of its
own; the first to complete selects its alternative there, and the host
withdraws the others ([E-First], [W18] of the core, which the checkpoint
before this one specified).

**This is the first of several steps, and `await first` is not done.**
The core text, the oracle and the erased semantics have it. Rails does
not read the form of [U28]. The checker and compiled code do not have
it: each refuses, by name, every program with one, and both refusals are
stand-ins. So no program with `await first` is checked or compiled, the
generator writes none, and no claim of the core about it ([TK9], what
[K3], [K4] and [L3] say of its sites) is held by a test.

- **Reading.** `syntax::Command::First` holds the form's site, its
  operands (`syntax::FirstOperand`: a site, the operation, its operands
  and its arms) and the arms of its own site. The core text reads
  `d : Δ await first {F₁ … Fₙ} ▸ ā` where `first` follows `await` and
  `{` follows `first` (`text::first_form`), so that a control named
  `first` is awaited as before; an operand is `dⱼ : ω(ō) ▸ āⱼ` with its
  operation written without `await`, and `next(x)` names a set. The
  printer writes one operand to a line. `resolve` (`Resolver::first`)
  resolves every operation before it declares a payload name, so that no
  operand reads a name that another binds, and refuses by [W10] the form
  outside an `async` body (a named contingency among them); by [W18] a
  form with no operand, an operand that is a defined control, an
  `extern control` that is not `async` or an `extern async control` that
  does not list `cancelled`, a `cancelled` written for an operation of
  the host or for `take`, and a set that is the operand of two `next`;
  by [W1] two sites of one name, among the form's and those around it;
  by [C2] an alternative that an operation does not have, one listed
  twice, a payload of the wrong size, and at the form's own site anything
  but `cancelled {}` once; and by [W4] a name bound by two operands at
  two types. A form that lists no `cancelled` is read, as a decision
  that lists too few alternatives is: [C2] asks it of the checker. The
  operations are resolved as those of a decision (`resolve_operation`),
  with what [C1] and [TK1] say of their operands. `typed::Command::First`
  has the site, the operands (`typed::FirstOperand`, whose operation is
  `Operation::AwaitControl`, `AwaitTake` or `AwaitNext`) and the arms;
  the site has one alternative, `cancelled` (`typed::FIRST_ALTERNATIVES`).
  The effects of a named boundary count those of the operations of the
  host among the operands of its forms.
- **The oracle.** `Machine::await_first` evaluates the operands in
  written order: for an operation of the host it reads the borrows among
  the arguments and asks the precondition, the effects and the resources
  (`Machine::host_request`, which the await of an operation of the host
  uses now too); for `take` it reads the future through the borrow
  ([B1]); for `next` it reads the slot of the set. The task gives up its
  turn. Where an operand is complete or the task is cancelled, the host
  is not asked: what the operations of the host were given by value is
  released (`Machine::withdraw_first`) and the task is ready
  (`TaskState::FirstReady`); otherwise it waits (`TaskState::WaitingFirst`).
  It is ready from the first step at which an operand is complete, and
  where the root of the run is cancelled or `cancel` sets the flag of
  its set the host withdraws the operations of the form at once, in the
  order of the tasks, as it withdraws an await of the host
  (`withdraw_cancelled_host_waits`). Where no task is ready, the host is
  offered every operation that a task waits for, those of a form in
  written order after those of the tasks before it (`pick_waiting`), and
  completes the one it picks (`complete_first_host`): its event, then the
  withdrawal of the others in written order, then the completion of the
  operand's site, as at an await of the host, or the fault pending at the
  form. When the task has the turn (`Machine::first_turn`) it reads the
  futures of its `take` operands through their borrows once more, and
  then exactly one site completes: the one that the host completed, or
  else the first complete operand in written order (`take` with `given`
  and its link spent, or with `abandoned`; `next` with `empty` and the
  slot of its set `◌`, or with the member that was done first), or else
  the form's own, with `cancelled` (stuck where the task is not
  cancelled, which the rules of readiness leave to no run). A stop and a
  fault of a member that the owner takes at the form withdraw its
  operations ([E-Stop], [E-MemberFault]). A task at the form with no
  operation of the host waits for links and members, and a run whose
  tasks all wait so is at rest ([E-Rest]). The rule is counted as
  `E-First`, where a task enters the form.
- **The erased semantics.** It does the same with no moved marks. The
  layout of [R3] and [R4] takes what the operations of the host are given
  by value at the form, whichever operand completes; defines the payload
  names of each operand at its own atoms; and moves the set of a `next`
  at `empty`. The form is a place where a fault may arrive where an
  operation of the host or the producer of a set may fault (`may_fault`).
  A task whose form completed at a site of the host stands, at a stop
  and at a fault of a member, before the statement after it, as a task
  that is ready does.
- **RO26**, found with a run of this step and older than it. Where the
  fault of a member reached an owner that was ready in the work of a
  named boundary, the erased semantics ended the work by the formulas
  after the statement at which the owner stood, and released nothing that
  the statement would take; the oracle and compiled code released it.
  `Machine::enter_named_contingency` takes whether the work stands before
  the statement now, as the frames of a lexical boundary did (review,
  section 6).
- **The comparison** is as it was: the two runs agree on their ends,
  their events and their steps.
- **Expansion.** A callee put in place beside the form takes names of
  its own (Theorem 4), and the form is renamed with the body around it
  (`rename_command`). Where a callee that is put in place never selects
  an alternative, the statements on it are dropped, and a form among them
  takes the statements on the sites of its operands with it
  (`collect_sites_in_command`). No callee put in place holds the form: it
  is not `async`, the program is resolved before it is expanded, and
  [W10] keeps the form out of its body, so `collect_callee_names` has no
  arm for it but `unreachable!`. `closing` and the call graph of compiled
  code walk the operands.
- **The two refusals.** `check::FIRST_NOT_CHECKED` and
  `codegen::first_not_compiled` (`emit_llvm`, the native harness and
  `vn2 emit-c`) refuse the whole program and name the control or the
  named boundary of its first form and the form's line
  (`Program::first_await_first`).

**What the code asked of the specification.** [W18] said that an
operand lists the alternatives of its operation but `cancelled`. The
contract of a producer may list `cancelled` as an alternative like any
other ([W12]): it is what a member exited with, and `next`, which is not
cancellable, has no `cancelled` of its own; left out, a set of such
members could be no operand, since [C2] asks every alternative. [W18]
says now that only the `cancelled` of an operation of the host and of
`take` is the form's. And [E-First] did not say in what order the event
of a completion and the releases of what the operations that lose were
given come: the completion first, then the withdrawals in written
order. Core section 12 has both.

**Tests** (`v2/tests/first.rs`, eight, and one in
`v2/tests/backend_slice4.rs`):

- `the_first_of_several_awaits_completes_e_first` runs the clause file
  `v2/tests/first/e_first.core`: 46 runs, 39 compared with the erased
  semantics, the seven others stuck where the file says (a precondition
  and the effects asked at the form, an alternative that a site does not
  list, a borrow of `take` dead where the form is and where the task has
  the turn again, and a `next` of a set after the form's `empty`). The runs: two operations of the host, either of
  which the host completes, the other withdrawn with no event; a lease
  given to an operation that loses, released after the completion of
  the other, at a cancellation while the task waits, and where the task
  is cancelled before the form and the host is not asked; a fault of the
  host pending at the form; a value given, and a promise abandoned,
  before the form, which complete `take` at once; a task cancelled before
  the form, which takes what was given; two futures given, the first
  written selected and the second's value left for a later `take`; a run
  at rest, and its root cancelled; an operation of the host completed
  while a member gives before the waiting task has its turn, the host's
  selected and the value left at the link; a root that waits for a
  connection and for its members in one form, either first, and
  cancelled; `next` of a set with no members; a member that faults while
  its owner waits at the form, and a member stopped there, each releasing
  the lease of a withdrawn operation; and a member cancelled by `cancel`,
  whose operations are withdrawn before its owner's next event. And
  where a task stands: an operand complete, or the task cancelled, where
  the form is entered, which releases what the host would have been given
  there, before the cancellation of the root at the next step withdraws
  the root's own await; a member whose form the host completed, stopped
  before its turn, and an owner whose form the host completed, given the
  fault of a member before its turn, each standing before the statement
  after the form, whose lease is released; the payload of an operand,
  released by a fault after the form; and a fault of the host at the
  form, which releases what the task holds across it, in the body of a
  control and in the work of a lexical boundary, whose contingency takes
  it. The rule is counted by hand: 43 entries, and one run at rest.
- `the_core_text_of_await_first_reads_back_as_it_prints`: the printed
  program reads back to the same text and runs as the file does.
- `each_misuse_of_await_first_is_refused_where_the_program_is_read_w18`:
  25 programs, each refused with its clause and its words, and
  `the_forms_that_w18_lets_be_written_are_read`: the forms that [W18]
  lets be written, among them a `next` that lists the `cancelled` of its
  producer, a form with no `cancelled` and the form in the work of a
  named boundary; and no `capture` of the form.
- `the_checker_refuses_every_program_with_await_first_by_name` and
  `compiled_code_refuses_every_program_with_await_first_by_name` hold
  the two stand-ins, in a control and in a named boundary, through
  `emit_llvm`, the native harness and the binary's `emit-c`, and that
  the same program without the form is checked and compiled.
- `a_callee_put_in_place_beside_await_first_takes_other_names`: a callee
  with a site and a local named as an operand's site and payload is put
  in place under other names, and the expanded program runs as the
  program does (five runs, all compared); and
  `a_form_that_a_callee_put_in_place_leaves_dead_goes_with_its_sites`:
  the form on an alternative that the callee never selects goes, with
  the statements on the sites of its operands, and the expansion runs.
- `a_member_fault_at_a_ready_owner_in_a_named_boundary_releases_before_the_statement_ro26`
  (`v2/tests/backend_slice4.rs`) holds RO26 with an await of the host, in
  the oracle, the erased semantics and compiled code
  (`v2/tests/slice4/checked_owner_ready_fault.core`, two runs).

**Breaks.** 64 breaks of the code of this step, 29 of the reader,
`resolve`, `typed` and the walkers and 35 of the two semantics
(`mutants3.py` against `v2/tests/first.rs`): 49 failed a test and 15
passed every test. Eight of the 15 showed a run that was missing, each
written: a `next` of the set after the form's `empty`; an operand
complete, and a task cancelled, where the form is entered; a member and
an owner that stand before the statement after a completed form, one
stopped, one given the fault of a member; the payload of an operand
released by a fault; a fault of the host at a form in the work of a
lexical boundary; and a form left dead by a callee put in place. The run
of the owner given a member's fault found RO26. Two were of the arm of
`expand::collect_callee_names` for the form, which no program reaches (a
callee put in place is not `async`, the program is resolved first, and
[W10] keeps the form out of its body): the arm is `unreachable!` now.
Five pass every test and stay:

- the effects of a named boundary without those of the operations among
  the operands of its forms (`resolve`): `BoundaryDef::uses` is read by
  the checker alone, for [F6] at `supervise`, and the checker refuses
  every program with the form; the oracle asks the effects of each
  operation where the form is ([E-Effect]). The checker of the form will
  be held to it;
- `typed::Command::exprs` of the form empty: the method has no caller,
  in the crate or in the bridge crate of the workbench;
- the oracle's guard that the form's `cancelled` is selected only for a
  cancelled task: a task is ready at the form only where an operand is
  complete or it is cancelled, and a complete operand stays complete
  until the turn (a link given or abandoned is not open again, and only
  the task itself spawns into the set of its `next` or takes from it), or
  the task is stuck by [B1] where it reads the borrow of a `take` again;
- the readiness of a waiting form by the cancellation of its task: the
  two places that cancel a task, the host's cancellation of the root and
  `cancel`, withdraw at once (`withdraw_cancelled_host_waits`), so that
  the scheduler finds no waiting form whose task is cancelled;
- the erased semantics' move of the set of a `next` at `empty`: a set at
  `empty` has no members, and its release stops none and has no event.

Run again on the code as it is, 63 breaks (the 64 but the two of the
collector, and one of the repair of RO26): 58 fail a test, and the five
above pass.

What is not done. Rails ([U28]), the checker ([TK9], and [C2], [K3],
[K4] and [L3] of the form), compiled code, the generator and the
mutation kinds of the form. A run is offered the operations of the host
of a form in written order, and the native harness, which does not run
the form, says nothing of how a host picks among them.

### 16.234 `await first` in Rails, 16 December 2026

The step that section 16.233 left for the reader of Rails: it reads and
writes the form of [U28] of the [surface](surface.md), and gives the core
the form of section 16.233. **`await first` is still not done.** The
checker and compiled code refuse, by name, every program with the form,
in Rails as in the core text: the two stand-ins of section 16.233 stand,
so no program with the form is checked or compiled, and the generator
writes none.

- **Reading.** A head `[name :] Δ await first` is a vertical decision
  ([Y7]), whose arm lines are the lines of the form; the layout of the
  body is read as before (`build_rails_body`). `parse_raw_stmt` sees the
  form (`Parser::at_await_first`: the words `await first` followed by the
  end of the line, `{`, a colon, `;` or `}`, so that `await first(ā)` and
  `await first.take()` are a call and the method form as before), and
  `first_from_lines` reads every line but the last as an operand
  (`Parser::first_line`: a site, the operation, written without `await`,
  as `next x` or `next(x)` (`next_of_set`), in the method form or as a
  call, then a colon and the arms in the horizontal form), and the last
  as the arm `cancelled` (`at_cancelled_arm`), which may open a block.
  A line that continues the arms of an operand begins with the `│` before
  its next arm, and [Y8] joins it to the line above as it joins any
  statement. The plain form ([G9]) has the operands in braces, each with
  its arms and a comma, and then `cancelled` (`Parser::plain_first`).
  `SurfaceOperand::First` holds the operand lines (`FirstLine`), and the
  arms of the decision are the form's own. Refused where the program is
  read ([U28]): the form after `■ Δ`, after a slot that a decision gives
  a value to, after `capture` and `forward`, without `Δ` and on one line;
  an operand line with a block, with `await` or `run`, without its colon,
  or with tokens after its arms; and a last line that is not `└
  cancelled`, or a `cancelled` line before it.
- **What Rails gives the core** (`Elaborator::elaborate_first`). The
  form's own site (`first`, or as written), then the operation and the
  arguments of every operand, all before any operand binds a name: `next`
  with the alternatives of the producer and `empty` (`next_contract`,
  which the decision on `await next` uses too), `take` as an awaited
  `take` is read (`awaited_take`, `take_of`), and a call with the
  signature of the control and its arguments passed as [U11] says. The
  `cancelled` of an operation of the host and of `take` is the form's: it
  leaves the contract the operand is read against, and an arm that names
  it, by itself or in an outcome group, is refused by [W18]. The arms of
  each operand are read as those of a decision; then `Command::First`, and
  then what the arms do, those of the operands in their order and then
  `cancelled`. For that `elaborate_resolved_decision` is two steps now,
  `decision_arms` (the site, [U7], [U8], the arms of the core) and
  `arm_targets` (what each arm does under its alternative), which a
  decision takes in that order as before. A call that is none of the
  three kinds is refused by [W18]; a defined control, an `extern
  control` that is not `async`, one that does not list `cancelled` and a
  set that is the operand of two `next` are refused by `resolve`, in the
  core's words.
- **The walks of a body.** `written_arms` gives the arms of the operands
  before those of the form: the depth of [G13], the sites and paths that
  [U4] asks of a label before the form, the `□` of a loop, and the names
  that a file which imports another qualifies ([U22];
  `surface/modules.rs`, where the walk of the arms of a decision is the
  method `arms` now).
- **The formatter** (`format_first`), as section 3 of the surface says:
  the arms of every operand begin at one column, one space after the
  longest operation and its colon; an operand whose line passes the width
  goes on before the `│` of the first arm that does not fit, in the
  column of the arms; an arm is not broken further; and `└ cancelled` is
  the last arm of a decision, whose statement goes to its block where it
  does not fit. A break that its author wrote and that fits is not kept.

**What the code asked of the specification.** The example of [U28]
continued the arms of an operand under the rail `│` of the arms, which
[Y7] does not have, and began the line with the arm, which the reader
cannot tell from the end of the arm before it: a line that goes on begins
with the `│` before its next arm now, on the rail of the body. [U28] said
that an operand names every alternative of its operation but `cancelled`,
where the core's [W18] lists the `cancelled` of a producer for `next`. And
[G9] gave the form no spelling, the order of the arguments and the
names that the operands bind was not said, nor that `first`, `next` and
`cancelled` are no reserved words. The surface says each now, its
example is drawn as the formatter writes it, and its list of changes has
the entry.

**Tests** (`v2/tests/first_rails.rs`, ten):

- `await_first_in_rails_reads_and_runs_as_the_core` runs the Rails file
  `v2/tests/first/first.rails`: 18 runs, all compared with the erased
  semantics, none stuck: two operations of the host, either completed and
  the other withdrawn, and cancelled; a lease moved to an operation that
  loses and released, at named sites with paths that continue to labels;
  a value given and a promise abandoned before the form, in the call and
  the method form; two futures given, the first written selected; a run
  at rest, and its root cancelled with a block on `cancelled`; a server
  that waits for a connection and for its members in a loop, round after
  round; arguments evaluated where the form is, in the block of a label,
  with an operand that goes on to a second line; and `take` through a
  borrow that a callee was given. The rule `E-First`, 22 entries to the
  form, and `E-Rest`, one, are counted by hand, run by run. The file is
  as the formatter writes it, and the core it gives has the forms that
  the test lists.
- `the_core_of_rails_reads_back_and_runs_as_the_rails_file`: the core
  that Rails gives, printed and read back as the core text, is the same
  and runs the 18 runs.
- `each_misuse_of_await_first_in_rails_is_refused_where_it_is_read`: 42
  programs refused, each with its clause and words ([U28], [W18], [W10],
  [U7], [U8], [U1], [U4], [U19], [U11], [C1], [G9]), and 13 read beside
  them.
- `the_formatter_writes_await_first_as_section_3_says`,
  `a_loop_is_left_from_the_arms_of_await_first`,
  `g13_counts_the_blocks_of_an_arm_of_an_operand`,
  `the_plain_form_of_await_first_gives_the_core_of_its_rails`,
  `first_and_cancelled_are_no_reserved_words_in_rails` and
  `await_first_reads_the_names_of_an_imported_file` hold the layout, a
  loop left by named leaves from the arms of the form, the limit of 64
  blocks through an arm of an operand, the plain form, the
  names that stay free, and an operand of a file that imports another
  (its types and outcome groups, and an imported defined control refused
  as the core refuses it, by the core's name for it, `lib__serve`).
- `the_checker_and_compiled_code_refuse_the_rails_file_by_name` holds the
  two stand-ins for the Rails file.

**Breaks** (`mutants3.py` against `first_rails.rs` and `surface.rs`): 52
breaks of the new code, of which 48 failed a test at once. Of the four
that passed every test, one was a condition that no caller can make true
(the plain form read where a decision takes no braced arms, which no
caller asks), and is gone; three showed a test that was missing, and
each fails a test now: a head of the form with tokens after it in Rails
(a refused program), the leaves of a loop in the arms of an operand
(`a_loop_is_left_from_the_arms_of_await_first`), and a comment after a
statement of `cancelled` that goes to its block (the formatter test). No
break was made of the order in which the operations of the operands are
read before their arms: it decides whether Rails or the core refuses a
name that a later operand reads, and both refuse it in the same words.

### 16.235 The checker's rules for `await first`, 17 December 2026

The step that sections 16.233 and 16.234 left for the checker: [TK9] of
the [core](core.md), and what [C2], [K3] and [K4] say of the sites of
the form. `check::FIRST_NOT_CHECKED`, the stand-in that refused every
program with the form before any declaration was read, is gone, and so is
the test that held it (`v2/tests/first.rs`); the checker checks the
clause file of section 16.233 control by control and the Rails file of
section 16.234 whole. **`await first` is still not done**: compiled code
refuses every program with the form by the stand-in of section 16.233
(`codegen::first_not_compiled`), and the generator writes none.

- **`check_first`.** [C2]: each operand lists the alternatives of [W18],
  every one of its operation but the `cancelled` of an operation of the
  host and of `take` (`next` all of its producer's and `empty`); the form
  lists its `cancelled` (the resolver refuses an alternative that is
  unknown or repeated, and leaves the missing ones to the checker, as for
  a decision). Then the operands of all the operations, in written order,
  each as its own await checks them: an operation of the host by [O0],
  [TK4] (what the host holds and what its payloads give a task that can be
  stopped), [F1] to [F3] and [P3] (`check_call`, which makes the
  precondition known and writes through an `&~` operand); `take` by [O0];
  `next` by [TK2]. The task waits once, after every operand has moved
  (`check_await`: [TK4] for the names in scope, [TK5] where no operation
  of the host may fault). The form is one decision with the sites of its
  operands and its own (section 7.1): each alternative implies `Rᵢ` and
  excludes every other, of one site or of two, and the histories after it
  are those on one of them. Each operand site has the facts of its
  operation (`arm_facts`: [N4] for an operation of the host, [TK6] for
  `next`, which renames the set on the alternatives of the producer and
  moves it at `empty`, none for `take`), its payload names are bound on
  its alternatives alone ([O1]), and an alternative that cannot happen is
  warned of ([U16]). The form's `cancelled` has no payload and no fact.
  No form is in a contingency ([W10]), so [F5] asks nothing of an operand.
- **The loans** (`check_body_loans`). The operands of all the operations
  are one list of the statement, evaluated in written order and lent
  together while the task waits ([L2], [L3]): a future taken by two
  operands is refused. The form is an `await` for [L3] (a), a write to
  the contents of every cell (`check_command_cells`). The payloads of each
  operand take their loans from the operands of its operation and from
  the set of `next`, by `attach_arm_loans`, which a decision shares now,
  with the slice of the list that is the operand's; the walk of a loop
  body does the same by `propagate_arm_loans`.
- **The walks of a body.** The order of the sites for the diagrams
  (`history_site_order`: the sites of the operands and the form's under
  the statement's guard), the names that a loop body changes
  (`collect_modified_vars`: the set of `next` and the places that the
  operands write), the names that a statement mentions
  (`stmt_direct_mentions`) and the constants of a body
  (`find_constant_locals`, which counts the payload names as bound).

**What the checker found in the files of the form.** Three controls of
the Rails file of section 16.234, refused where no run goes, which the
stand-in had hidden: `written_order` left a promise to the end of the
control on the alternative `gone` of a `give` (it makes and gives each
promise in turn now); the loop of `serves` added to two counters that
nothing bounded (it states `count ≤ 2` and adds the totals with `+|`);
and `waits_for` doubled a `u32` (it requires `ms ≤ 1000`). No run of the
file changes. In the clause file of section 16.233 the checker refuses
the five controls in which a run is stuck by the clause that excludes the
state, and the owner whose member is stuck through a borrow that the
owner ended, and accepts 24; it refuses four more whose runs all end, each
because it states what only a run knows: by `⊥`, which alternative a
member exits with (`cancels_its_member`, `complete_at_entry`,
`cancelled_at_entry`; [TK6] knows the count of a set and nothing of its
members' alternatives), and by leaving a set to the end of its scope on
the alternatives that an operand complete at entry keeps from winning
(`none_to_wait_for`). Core [TK9] says so now, with an entry in its list
of changes.

**Tests** (`v2/tests/first_rules.rs`, 17):

- `the_clause_file_is_refused_exactly_where_a_run_is_stuck`: the 35
  controls of the clause file, each with its verdict: 5 refused where a
  run is stuck, by the clause that excludes the state and in its words
  ([P3], [F3], [C2], [L3], [O2]); the pair of a member stuck through a
  borrow that its owner ended and the owner refused by [L3]; the four
  refused whose runs end; 24 accepted.
- `the_clause_file_without_what_is_refused_is_checked_and_so_is_its_expansion`
  and `the_rails_file_is_checked_whole`, with certificates that the
  kernel validates.
- One test for each rule, each program run in the oracle beside its
  verdict: [C2] for an operation of the host, `next`, `take` and the
  form; the form as one decision ([K3], [K4]: alternatives of two sites,
  and an alternative and the histories on which the form did not run,
  are exclusive, and a history left with no disposition is refused by
  [K7]); [TK4] (a lock held across the form, given to an operation of
  the host by value, and given by its payload); [TK5] (the fault of a
  member, and an operation of the host that may fault); [N4] and [U16];
  [TK6] (one member, two, and none); [O1]; [O0] for `take` and [TK2] for
  `next` (a future that moved, a set gone at `empty`); [L2] and [L3] (a
  future taken by two operands, and a borrow that the form's `take`
  ends); [L3] (a); the loans that a payload takes from its operation's
  operands and from the set of `next`, at the second operand, and round
  a loop through a parameter; the set and the place that the form
  changes in a loop body ([I9]); and the loans of a set that the form's
  `next` uses last.

**Breaks** (`mutants3.py` against `first_rules.rs`, `first.rs` and
`first_rails.rs`): 37 breaks of the new code, of which 28 failed a test at
once. Of the nine that passed every test, five showed a test that was
missing, each written, and each fails a test now: [O0] for the future of
`take`, [TK2] for the set of `next`, the set and the place that a loop
body changes through the form, and the loans of a payload round a loop.
Four pass every test and stay. Where an operation of the host may fault,
the form does not ask [TK5] again (`check_await` with `faults`): [F1] and
[F2] were asked of the same histories by `check_call`, and asked twice
they are answered alike. The order of the sites of the form among the
atoms of a body (`history_site_order`) is the order of the variables of
the diagrams, on which no verdict depends. The payload names of the form
counted as bound (`find_constant_locals`) are no constants whatever their
count, since none has a binding expression. And the set of `next` among
the names that the form mentions (`stmt_direct_mentions`) changes nothing,
since a set holds its loans wherever it is available, mentioned or not:
the test of a set that the form uses last holds the rule, and passes
with the break too. One check was removed before the breaks: [F5] for an
operand, which no program can reach, since no form is in a contingency
([W10]).

### 16.236 `await first` in compiled code, in a task that is not a member, 17 December 2026

The step that section 16.235 left for compiled code, split in two. Compiled
code has the form in a task that is not a member of a set: the root of a
run, and the defined controls and async boundaries that it awaits or
supervises, which run as direct code. A form in a member task, a member
of a set or a defined control or boundary that one awaits or supervises
at any depth, is the next step: `codegen::first_not_compiled`, the
stand-in of section 16.233, refuses such a program now, and no other, by
the name of the first such control or boundary in the order of the units
and the line of its form (`tasks::first_in_member`). A member waits at
the form among the other members of its run, parked at several
operations at once, which the scheduler of compiled code does not do yet.
The generator writes no form, so no campaign reaches it. **`await first`
is not done.**

- **The statement** (`v2/src/codegen/first.rs`, `first::emit`). The task
  evaluates the operands of the operations in written order: an
  operation of the host is given a request of its own, `%vn2.wait.{id}`,
  with its arguments (`emit_call_arguments`, which the call of an
  operation shares now), the slots of the payloads that it may give (a
  `bool` of the host a byte, [E-Extern]) and of its fault; `take` reads
  its future through the borrow once ([B1]: a checked program's borrow is
  live while the task waits, and its place holds the same future then,
  by [L3]); `next` reads its set. Where the root is cancelled or an
  operand is complete as the form is entered, the host is not asked, and
  what its operations were given by value is released in written order;
  otherwise the host starts them, in written order.
- **The wait** (`@vn2_first_wait`). It returns the index of the operation
  that the host completed, whose alternative is in its entry, or -1. At
  the start of each turn it asks what the oracle's step asks there
  (section 16.233): the turn is counted and the host asked whether the
  root is cancelled; a cancelled task withdraws the operations that it
  started, in written order, before any member's are withdrawn; a member's
  fault that is undelivered ends the wait; the members parked at a
  cancellable operation are woken where the root is cancelled
  (`vn2_cancel_parked`); and where an operand is complete (the link of a
  `take` that is not open, the set of a `next` that can deliver, with no
  member or one that is done) the host withdraws every operation of the
  form that it started. The ready tasks are then offered to the host,
  the task first where it no longer waits; where none is ready the host
  is asked for an operation, and offered the task's own in written order
  before those of the members that wait for it, in spawn order
  (`@vn2_select_host`, which takes several operations of a root now and
  returns the index of the one chosen, or -1 where it completed a
  member's; the scheduler's idle callbacks offer no root, and the wait of
  a single await offers one). Where the host completes one of the
  task's, it withdraws the others, in written order, and the task is
  ready at the next turn; with nothing to offer the run is at rest
  ([E-Rest]). In a program with no set the task is alone in its run, and
  the wait has no scheduler; no other task gives to its links there, so an
  operand is complete only where the form is entered, and the task does
  not wait then. In a program where no operation of the host is awaited,
  the host is never asked for one.
- **After the wait.** What the host may change behind a view is written
  back, with the places that the operation that won gives into it, and
  the temporaries that the operations read are done, on every path: the
  host committed its writes where it completed ([E-Extern]). Then a
  member's fault that ended the wait is taken at the form
  ([E-MemberFault]), after what the operation that won gave, a payload or
  a fault, is released; the host may have completed the operation at the
  turn before, where the member had the turn first.
  Then exactly one site completes: the operation that the host completed
  (a fault completion unwinds the statement, as a faulting await does),
  or the first complete operand in written order (`take` gives what was
  given and leaves the link spent, or `abandoned`; `next` takes out the
  member that was done first, or gives `empty`: `tasks::next_result`,
  which `await next` shares now), or the form's own, with `cancelled`. A
  form that does not list its `cancelled`, which the checker refuses,
  has no code for it.
- **The walks of compiled code** see the operands of a form
  (`command_operations`): the operations of the host that a program
  awaits, whether a task gives up its turn, the defined controls awaited,
  and the controls that a body awaits (`tasks::awaits`), so that the owner
  of a set whose form may take a fault from the host can stop its
  members. The walks that see only the bodies of members (`tasks::callees`
  for what a member awaits, `links::takes`) do not see the operands yet,
  since a member has no form in compiled code. A program with the form
  asks its host whether the root is cancelled (`root_cancel::needed`),
  even where nothing else does. The type of an entry of
  the wait, `%vn2.first_host`, is written with the declarations
  (`first::emit_type`), since clang reads the allocation of one in a body
  only after its type.

The code asked no question of the specification.

**Tests** (`v2/tests/first_native.rs`, 8). Each run is compared
with the oracle and the erased semantics, and run in compiled code at
both widths and both levels:

- `the_runs_of_the_clause_file_in_tasks_that_are_not_members_agree`: the
  33 runs of the clause file of section 16.233 without its members that
  wait at the form and the controls that own them;
- `a_task_alone_waits_at_the_form_with_no_scheduler`: the 24 runs of the
  same file without any set, whose wait has no scheduler, and the 5 of
  `v2/tests/first/alone.core`, which the checker accepts whole: the
  turns after the host completed an operation of the form, at which the
  root can still be cancelled, and at the await after it;
- `the_runs_of_the_rails_file_agree_in_compiled_code`: the 18 runs of the
  Rails file of section 16.234;
- `the_runs_of_the_roots_file_agree_in_compiled_code`: the 23 runs of
  `v2/tests/first/roots.core`, which the checker accepts whole: two
  operations of a root offered before a member's, by the host's choice of
  each; a value given while the root waits; the root cancelled while the
  member waits for the host, at the turn before the member gives and at
  the turn after; two leases given by value, the one that loses released,
  or both in written order, and one that a link outruns; a form in a
  defined control above the owner of a set whose member faults, whether
  the host completed one of its operations first or not, and where the
  host gave the operation that won a lease or a fault at the turn before
  the member's fault, which the member takes first (the root cancelled at
  that turn wakes the member that waits for the host); the owner of a set
  unwound at the form by a fault that the host gave one of its
  operations, which stops its member that waits for the host; a value
  taken once, which a later `take` finds spent; and a form with no
  operation of the host, at which the host is offered the member's
  alone;
- `a_form_with_no_operation_of_the_host_asks_the_host_for_none`: the 6
  runs of `v2/tests/first/links.core`, the 4 of `v2/tests/first/next.core`
  (a form whose operands are all `next`, in a program with no operation
  of the host and no `take`) and 3 of the clause file, whose code calls
  neither of the host's choices of an operation; the two files are
  checked whole;
- `a_form_in_a_member_task_is_refused_by_name`: the stand-in, by the first
  member with a form and, without it, by the next, and by a defined
  control that a member awaits;
- `the_code_and_the_header_of_a_program_with_the_form_are_accepted_by_clang`:
  seven programs, at both widths and both levels;
- `a_view_given_to_an_operation_of_the_form_is_written_back_where_it_wins`:
  a C host (`v2/tests/first/views.c`) of `v2/tests/first/views.rails`,
  at both widths and both levels. The view is written back where its
  operation wins, and the place that the operation gives into it is the
  task's, read after an await at which the host writes into its own copy;
  where the other operation wins, or the root is cancelled, the host
  withdraws it. The host starts the operations in written order, and none
  where the root was cancelled at an await before the form, which the
  host cannot withdraw, or where a value given before the form completes
  its `take`; and it is told of one turn of the task after each await.

`v2/tests/first.rs` and `v2/tests/first_rails.rs` hold the narrowed
stand-in: the clause file is refused by the name of its first member with
a form, and the Rails file, whose forms are all in tasks that are not
members, is compiled.

**Breaks** (`mutants3.py`, each made alone, against `first_native.rs`,
`first.rs` and `first_rails.rs`, and those of `task_host.ll`, `tasks.rs`,
`links.rs`, `root_cancel.rs` and the walks also against
`promises_native.rs` and `backend_slice4.rs`): 75 breaks of the new
code, of which 48 failed a test at once. Of the 27 that passed every
test, 16 showed a test that was missing, each written, and each fails a
test now: the order in which the host starts the operations, and that it
starts none where the root was cancelled or an operand is complete as
the form is entered (three breaks; the C host); the places that an
operation that won gives into a view (two); what the operation that won
gave, released where a member's fault arrives before the task's turn
(two); a value taken at the form left at its link; the operations not
withdrawn where a link completes in a run with a set; the operations of
the members not counted where the form has none of the host; the turn
and the count of the turns of a task alone after the form (two); a form
in a member's callee let through the stand-in; the members of an owner
whose form may take a fault from the host not made stoppable; and a
program whose forms alone ask the host whether the root is cancelled.
Five were of code that is gone: the fault path wrote the views back and
destroyed the temporaries by a copy of its own, which it shares with the
other paths now (two); a task alone asked at each turn whether an
operand was complete, which none can be after the form is entered, since
no other task gives to its links (one); and two walks that see only the
bodies of members saw the operands, which no member has in compiled code
yet (two, the walks restored). Six pass every test and stay. The release
of a fault that the host gave the operation that won, where a member's
fault arrives before the task's turn, is run (`risky -> fault "boom"` in
`roots.core`), and the native harness gives the host's text as text that
owns no storage, so releasing it or not shows nothing. The write-back of
a view of an operation that lost with its tag would translate addresses
in slots of its payload that the host never wrote, which nothing reads.
No operation of the host reads a temporary that is destroyed after it,
and no `take` reads one: [C1] lets a parameter of a borrow type take only
`&p` or a name of that type, which the reader finds where it is (two
breaks). A slot of a `bool` of the host typed `i1` has the size of the
byte that the host writes, and the task reads it as that byte
(`load_result`). And a member's fault pending as a turn of the wait
begins, which the wait delivers before any task has the turn as the
scheduler's own loop does (`vn2_choose_owner_polled`), is never pending
there: every loop that gives a member the turn takes its fault in that
turn.

### 16.237 `await first` in compiled code, in a member task, 17 December 2026

The second step of section 16.236: compiled code has the form in a member
task too, a member of a set or a defined control or async boundary that
one awaits or supervises at any depth. The stand-in of section 16.233,
`codegen::first_not_compiled`, is gone with `tasks::first_in_member`, and
compiled code refuses no program with the form. The generator still writes
no form, so no campaign reaches it. **`await first` is not done**: the
generator is its next step.

- **The record of a form** (`%vn2.member_first`, in the frame of the
  task). A member gives up its turn at the form, and the scheduler must
  find what it waits for: the operations of the host that it started,
  the links of its `take` operands and the sets of its `next` operands,
  each with its count, and the state of the form: -5 while the task waits,
  then the index of the operation that the host completed, or -1. The
  header of a member names the record where it names the request of a
  single await (field 6), and the record has null where a request has its
  own address, so that the routines of the scheduler tell the two apart.
  The header and the frames of members keep their size; the scheduler has
  one more count, of the members that wait at a form (`%vn2.scheduler`,
  field 8), and its count of the operations of the host that members wait
  for counts each of a form's.
- **The statement in a member** (`first::member_wait`). The operands are
  evaluated as in a task that is not a member (section 16.236). Where the
  task is cancelled (in a member's turn `@vn2_root_cancelled` is the
  task's flag, [E-Cancel]) or an operand is complete as the form is
  entered, the host is not asked, the inputs of the operations are
  released in written order, and the task gives up its turn ready;
  otherwise the host starts them, in written order, and the task parks at
  the form (`@vn2_member_first`) and gives up its turn. Where it has
  operations of the host, it installs the scheduler's withdrawal and the
  host's choice, as a single await does (`@vn2_member_host`). With the
  turn again it finds in the record what happened; where it still waits,
  a member's fault arrived for it ([E-MemberFault]: the owner is made
  ready to take the fault), and the host withdraws every operation of the
  form then. What follows is the code of section 16.236: the views and
  temporaries, the member's fault, and exactly one site.
- **The scheduler** (`task_set.ll`, `task_host.ll`, the routines of
  `first::MEMBERS`). At the start of each turn, after the root, as the
  oracle's step does (section 16.233), a member at the form that is
  cancelled or has an operand complete is ready, and the host withdraws
  its operations then, members in spawn order (`@vn2_poll_firsts`, in
  every loop of the scheduler: `vn2_choose_owner_polled`,
  `vn2_choose_taker`, `vn2_wait_for_root`, and `@vn2_first_wait` after the
  root's own operands). Where the root or the member's set is cancelled
  (`vn2_cancel_parked`, `vn2_cancel_set`), the withdrawal of parked
  operations (`@vn2_withdraw_members`) withdraws those of a member at the
  form too, in spawn order with the single awaits, as the oracle's
  [E-Cancel] does. Where no task is ready, the host is offered the
  operations of a member at the form in written order, in spawn order
  among the members (`@vn2_select_host`, `@vn2_first_offer`); where it
  completes one, it withdraws the others, and the member is ready
  (`@vn2_first_complete_member`, `@vn2_first_ready`). A member's fault
  delivered to an owner at the form (`vn2_ready_owner`) and the stop of a
  member at the form (`vn2_detach_members`) take its operations out of
  the counts (`@vn2_first_unpark`); its code withdraws them. A member
  stopped at the form withdraws the operations where it still waits, or
  releases what the operation that won gave (a payload, or the message of
  a fault), and its activation stops ([E-Stop]). A member is never the
  waiter of a link or a set at the form: the scheduler polls instead, so
  that the host withdraws at the start of the turn, as the oracle's step
  does, and not in the turn of the task that gives or is done. Where the
  program has no form, the routines are stand-ins that find none, and the
  poll is empty (`first::NO_FORM`).
- **The walks of compiled code** that see the bodies of members see the
  operands of a form now (`command_operations`): what a member awaits
  (`tasks::callees`, whose operations of the host are leaves), whether a
  member gives up its turn (`tasks::needs_activation`), and whether it
  awaits `take` (`links::takes`), so that a member at the form can be
  stopped where its owner can take a fault from the host.

The code asked no question of the specification.

**Tests** (`v2/tests/first_native.rs`, 8). Each run is compared
with the oracle and the erased semantics, and run in compiled code at
both widths and both levels:

- `the_runs_of_the_clause_file_agree`: the 39 runs of the clause file of
  section 16.233 that end (the other 7 are stuck), its members at the
  form among them, whose code parks there (`@vn2_member_first` has
  callers at both widths). It replaces the test of the stand-in and that
  of the clause file without its members at the form;
- `the_runs_of_the_members_file_agree_in_compiled_code`: the 27 runs of
  `v2/tests/first/members.core`, which the checker accepts whole: two
  members at the form with a member that waits for the host between them,
  offered to the host in spawn order and written order, by the host's
  choice of each, and cancelled with the root, or by their owner in its
  turn before its next operation of the host; a member at the form for a
  link that a sibling gives, ready at the start of the next turn, and for
  a set of its own; a member's fault that reaches an owner at the form,
  before or after the host completed an operation of it; a member stopped
  at the form by its owner's fault, after which the host is asked for
  another member's operation, or where it is ready with the lease that
  the host gave it; members at the form for operations of the host and
  for a link alone, stopped where their owner takes a fault from the
  host; a member whose link is given while the root waits for the host at
  a single await or at a form of its own; the root and a member complete
  at the same turn, the root's operations withdrawn first; the work of a
  boundary that a member supervises, at the form when a member's fault
  reaches it, after which the member goes on, and is cancelled by its
  owner where it waits for a set of its own; and a form in a defined
  control that a member awaits, the tag of what won kept, and its owner
  stopped there;
- `a_form_with_no_operation_of_the_host_asks_the_host_for_none`: now with
  the 8 runs of `v2/tests/first/member_links.core`, which the checker
  accepts whole: a member at the form for two links, ready at the start
  of the turn after a sibling gives to one, as it enters the form where
  one is given already, where the root is cancelled, and where its owner
  cancels its set; a member at the form that relays to the root, which
  waits for its link meanwhile; and a run at rest;
- `the_code_and_the_header_of_a_program_with_the_form_are_accepted_by_clang`:
  ten programs now, the clause file whole, `members.core` and
  `member_links.core` among them, whose members park at the form;
- `a_view_given_to_an_operation_of_the_form_is_written_back_where_it_wins`:
  the C host `views.c` runs a member at the form too, lent the place of
  the entry's caller, which its owner's fault stops where it is ready
  with the operation that won complete: what the host wrote behind the
  view is in the place that the run leaves to the host, faulted;
- `a_task_alone_waits_at_the_form_with_no_scheduler`,
  `the_runs_of_the_rails_file_agree_in_compiled_code` and
  `the_runs_of_the_roots_file_agree_in_compiled_code` as in section
  16.236.

`v2/tests/first.rs` (`compiled_code_has_every_form_of_the_clause_file`)
holds that compiled code takes the whole clause file: `emit_llvm` and the
native harness accept it, its members park at the form, and `vn2 emit-c`
writes the header of compiled code. `v2/tests/first_rails.rs` no longer
asserts the stand-in.

**Breaks** (`mutants3.py`, each made alone, against `first_native.rs`,
`first.rs` and `first_rails.rs`): 58 breaks of the new code, of which 43
failed a test at once, and 2 did not build (they left arguments of a
format unused); written again, those 2 fail a test. Of the 13 that passed
every test, 12 showed a test that was missing, each written, and each
fails a test now: a member's fault that reaches the work of a boundary
that a member supervises, at the form, after which the member goes on
(three breaks of `vn2_ready_owner`: the record taken for a request, the
counts kept, and the header left naming the record, which a withdrawal
reads where the member's set is cancelled while it waits for a set of
its own); what won given where a member's fault arrives at the form; the
poll at the start of a turn in `vn2_choose_taker`, `vn2_wait_for_root`
and `@vn2_first_wait` (a member whose link is given while the root waits
for a link, for the host at a single await, or at a form of its own; three
breaks) and its order in `@vn2_first_wait` (the root and a member
complete at the same turn); the tag of an operation that a member's form
in a callee completes; a member's own flag at the poll (its owner
cancels its set while it waits for links alone); the release of what won
where a member is stopped while it is ready (the root cancelled at the
turn after the host gave it a lease); and the write-back of a view there,
which only a C host shows, since the host of the native harness writes
nothing behind a view. One passes every test and stays: without its
decrement in `@vn2_first_unpark`, the count of the members at a form
(`%vn2.scheduler`, field 8) only grows; `@vn2_poll_firsts` alone reads
it, to skip its scan where it is zero, and the scan finds each form by
the header of its member, so that the count spares a scan and changes no
turn.

### 16.238 A member stopped at a single await writes its view back, 17 December 2026

A test that was missing, which a break showed during the work of section
16.237. Where a member is stopped at a single await of an operation of
the host that is given a view it may change ([E-Stop]; `stop_call` in
`codegen.rs`), compiled code writes the view back before the activation
stops, as the stop of a member at `await first` does (section 16.237).
Without the write-back every test of the crate passed. The code is
unchanged. No native run can show it, since the host of the native
harness writes nothing behind a view.

**Test** (`v2/tests/host_stop_view.rs`). A C host
(`v2/tests/host_stop_view/host.c`) runs `host_stop_view/stop.rails`,
which the checker accepts whole, at both widths and both levels: a
member lent the place of the entry's caller, at an await of an operation
that may change it, and its owner, which fails. Where the host completes
the member's operation, writes into its copy of the view and cancels the
root at the next turn, at which the owner is chosen before the member,
which is ready, the place that the run leaves to the host holds what the
host wrote; where the host completes the owner's operation first, it
withdraws the member's, and the place holds what the task had. The break
of the write-back fails the test.

The code asked no question of the specification.

### 16.239 Generated `await first`, 17 December 2026

`vn2 fuzz --slice 5` writes `await first` (`v2/src/generate/valid/firsts.rs`),
so the campaigns reach the form of sections 16.233 to 16.237 in the
oracle, the erased semantics, the checker and compiled code. One program
of slice 5 in four may have it (`Generator.firsts`), and that choice and
every choice of a step, but the operands of an operation of the host, come
from a random source of its own (`races`). A program declares the three
controls of the form only where an episode began (`Generator.raced`), so a
program in which none began is the program it was: the first 600 programs
of each of slices 1 to 4 are the same bytes as before (`vn2 fuzz --slice S
--seed 1 --count 600 --show`), and of the first 900 of slice 5, 67
changed, each with an episode. **`await first` is still not done** in
what the campaigns can say of it: the mutation kinds of section 8 are not
aimed at it yet (below, what is not done).

**What a program with the form declares.** Three async controls, of one
integer type that the program draws, after every other declaration (after
those of cells and of promises, where the program has them):

```
async control gives_first(g : promise⟨τ⟩, x : τ) ■ { gave {} │ back {v : τ} }
async control exits_first(x : τ) ■ { done {v : τ} }
async control waits_first(f : future⟨τ⟩) ■ { got {v : τ} │ none {} │ stopped {} }
```

`gives_first` gives what it is given, `exits_first` exits at once with it,
and `waits_first` waits at a form of its own, whose one operand takes from
the future it is given, and ends with what the form selected: a member at
a form (section 16.237). `gives_first` and `waits_first` hold an end of a
link in their signatures, so no run starts at either ([W17]).

**Episodes.** In a program with the form a statement of phase 5 is, one
time in two (after the steps of cells and of promises), an episode where
an `await` can be written: in the body of an async control, outside a
contingency and the work of a named boundary, once the names that may not
be held where a task waits are ended, and what a fault asks where a member
of a set of the body may fault is done ([TK4], [TK5]; `Generator::wait`).
An episode writes one form of one to three operands, at most one of each
kind, in an order that it draws:

- an operation of the host, two times in three where the program has a
  cancellable `extern async control` that the body may await (one that
  says `faults` where a fault has a way out, with what [F2] asks before
  it), with operands drawn as for its `await`;
- `take`, two times in three, of the future of a promise that the task
  gives before the form (two times in eight) or abandons there (one in
  eight), that a member `gives_first` gives (three in eight), or that the
  task gives or abandons after the form (two in eight): the operand is
  complete where the form is entered, becomes complete while the task
  waits, or never is;
- `next`, one time in two, of a set of one member `exits_first` (three
  times in six), of one member `waits_first` (two in six) whose link the
  task gives before the form, or abandons there, or whose set it cancels
  first, or whose link it gives or abandons after the form (one time in
  four each), or of a set with no member (one in six), whose `next` is
  complete where the form is entered.

Where none of the three is drawn, `take` is. Each promise of the episode
that is not given before the form is given or abandoned after it, and
each set is drained, with `⊥` on the arms that its count rules out
([TK6]): where the `next` of the form took the member, one `await next`
finds the set empty; where another site completed, two drain it; and a
set with no member is drained by one `await next` where its `next` did not
complete. What the episode gives the statements after it is one plain
name of the type of the links, bound on every arm of every site of the
form, to the first payload of the arm where it is of that type and to a
literal elsewhere, of which the generator knows what its type says and no
more: which site completes is no fact ([TK9]). A run that reaches a form
none of whose operands can complete comes to rest and ends `deadlocked`
([E-Rest]), unless the host cancels the root.

**Found with it, and closed: an operation of the host that completes with
`cancelled` (RO27, review section 6).** The first campaign of the form,
`vn2 fuzz --slice 5 --seed 1 --count 300`, had 21 stuck runs in four
programs (seeds 105, 181, 186 and 212), each `stuck X10 E-Decide: `q0`
completed with `cancelled`, which the form does not list`. [E-Extern] lets
the host complete a cancellable operation with any alternative of its
contract, `cancelled` among them, as a single await of it lists; [W18]
leaves the operations' `cancelled` out of the operands, since the form has
one of its own (RF1); and [E-First] selected the site of the operation
that the host completed, which does not list the alternative. The checker
accepted the four programs, since the text gave the run no step. Compiled
code went to an `unreachable` there. Core [W12] and [E-First] say now that
such a completion selects the form's `cancelled`, as a single await of the
operation selects its `cancelled`, and section 11 says why (the document's
answer, under RF1); the form's `cancelled` is no fact, so the checker
accepts what it accepted. The oracle and the erased semantics select the
form's site (`oracle::first_site`), and compiled code branches to it from
the completion of the operation (`codegen/first.rs`). A form that lists no
`cancelled` is stuck there as before.

**Counts.** Of the first 900 programs of slice 5, the 67 that changed
write 80 forms between them, 36 of one operand, 33 of two and 11 of
three: 39 operations of the host, 53 `take` and 43 `next`, and they spawn
`gives_first` 21 times, `exits_first` 18 and `waits_first` 19 (counted
in the text of the programs before the three declarations). Of the first
forty programs eight changed (seeds 5, 12, 17, 23, 25, 28, 32 and 37).
In a release build, `vn2 fuzz --slice 5 --seed 1 --count 300 --seconds
10` accepts all 300 programs and has no finding, on 58,038 runs where
the code of section 16.238 had 57,492, of which 103 come to rest and end
`deadlocked` (98 before); the search asks 96,535 queries (95,977
before) and builds 8,014,178 nodes of diagrams (7,682,844), and the
constructs not reached are those that were not. The same command for
slices 2, 3 and 4 prints the same bytes as before. Each of the 67
programs was run with `vn2 fuzz --slice 5 --seed N --count 1 --native
--seconds 10`: the checker accepts all 67, none has a finding, and the
30,828 compiled runs of their 15,414 runs in the oracle, at `-O0` and at
`-O2`, end as the oracle's do, 318 of them `deadlocked` (in seven
programs: seeds 220, 317, 403, 444, 598, 689 and 752).

**Tests.** The module test of the generator
(`each_site_of_a_generated_form_completes_and_the_semantics_agree`)
draws 192 episodes, 48 for links of each of four integer types, each with
seeds of its own, and writes each as a control `sample` that exits with an
alternative of its own for each alternative of each site of the form. The
checker accepts each program, and the two semantics agree on every run of
the harness. The name that the episode gives the body holds, on each arm
whose first payload is of the type of the links, that payload. Across 24
hosts for each program, the runs select every alternative that a site
can select: an operation of the host; `take` given and abandoned; a
member done; a member that took, found its link abandoned, or was stopped
at a form of its own; a set with no member; and the form's own
`cancelled`, both where the host cancelled the root and where it
completed an operation with `cancelled` (RO27). Some runs come to rest.
Read from the statements, the operands are written in more than one
order, some forms have no `take`, and the link of a `take` is given in
each of the four ways. Some episodes cancel a set, and every `next`, at
the form and after it, has a `⊥` on the arms that the count of its set
rules out. When the test first ran, it found that no generated form could
select `none` at its `next`, since nothing abandoned the link of a
waiting member before the form; the generator abandons it there since,
in one of four such members. `v2/tests/generated_firsts.rs` holds five
tests:
- of the first 900 programs of slice 5, the 67 that declare the three
  controls declare them last and in one order, each has an episode, and
  among them are operands of the three kinds; a program without the
  declarations has no form;
- no run of the harness starts at `gives_first` or `waits_first`
  ([W17]);
- the campaigns of the four programs of RO27 have no finding;
- two programs whose episode depends on what is done before its form, as
  before an `await`: in that of seed 7211 a value that a stop does not
  release is ended before the form ([TK4], `Generator::wait`), and in
  that of seed 3259 the operation of the host takes a name that the
  statements after the form no longer read (`Generator::apply`); the
  campaign of each has no finding;
- the campaigns of seeds 23 and 28, with their mutants and their
  compiled code, have none.

Four runs in `tests/first/e_first.core`, compiled too
(`tests/first_native.rs`), hold RO27:
- at a form of two operations, the host completes `recv` with
  `cancelled`, and the form selects its own `cancelled`;
- likewise where the host completes `timer` with `cancelled`;
- a form that lists no `cancelled` is stuck there;
- a member exits with a `cancelled` of its own, which the `next` of the
  form lists, and selects the site of the `next`. After either wait
  returns the member, a further `next` must give `empty` [TK2, TK6].
  Omitting that wait leaves the set unconsumed [O5] in `first_rules.rs`.

The pins of the tests of slice 5 that read changed programs moved, each
with its reason beside it:
- the breadth and the checker of `tests/harness.rs`;
- `tests/left_behind.rs`;
- `tests/generated_cells.rs`, with seed 94 for seed 32, which has no
  episode of a cell any more;
- `tests/generated_promises.rs`;
- the audit of slice 5, redrawn: 25 mutants came in, explained in
  `tests/audit/slice5.txt`.

The test of RG17 reads seed 3930 where it read seed 1009. That program
gained an episode before its copy, and neither of the two breaks of the
review's record of RG17 gave its campaign a finding any more. The tests
of compiled maps still caught both: oracle section 16.45 and the C host
of 16.46 for the count that an insert does not keep, and 16.45 for the
share that does nothing. Of the first 10,000 programs of slice 5, 388
remove a key from a copy of a map. The campaigns of three of them see
both breaks; seed 3930 is the one with no cell, promise or form, and
gives 2 findings with each.

**Breaks** (`m_cp1.txt` and the logs `m_cp1_r1.log` to `m_cp1_r4.log`
of the batch; `mutants3.py`, each made alone, against the module test of
the generator, `generated_firsts.rs` but its campaign of seeds 23 and
28, `first.rs` and `first_native.rs`): 45 breaks of the new code, of
which 30 failed a test at once. One no longer applied, since formatting
had moved its text; written again, it fails the module test. Of the 14
that passed every test:

- eight showed what the module test did not read from the statements of
  an episode, which it reads now (above): how the link of a `take` is
  given (`take` drawn always, a link given before the form written as
  given after it, and one given by a member written as given before),
  a set cancelled (never drawn, and drawn and not written), and the `⊥`
  on the arms that a count rules out (at the `next` of a set with no
  member, at the `next` of a set of one member, and where an empty set
  is drained);
- one was of code that is gone: [E-First] selected the form's
  `cancelled` for an operation that completed with `cancelled` only
  where the operand did not list `cancelled` itself, but `resolve`
  refuses `cancelled` among the arms of an operation of the host and of
  a `take` ([W18]), so the condition always held; it is removed from
  `oracle::first_site` and from `codegen/first.rs`;
- one (the form's `cancelled` selected for any operand that completes
  with `cancelled`, not only an operation of the host) showed a run
  that was missing: a member that exits with a `cancelled` of its own,
  which the `next` of the form lists (above);
- one (an operation of the host that may fault drawn where its fault has
  no way out) fails a slower test, of the declarations of
  `generated_cells.rs`, which the third round ran with `harness.rs`,
  `generated_promises.rs`, `left_behind.rs` and all of
  `generated_firsts.rs`;
- two changed programs that no test read: without what
  `Generator::wait` does before the form, seeds 7211, 7320 and 7465 of
  the first 10,000 of slice 5 change, and the checker refuses each by
  [TK4]; without `Generator::apply` after an operation of the host,
  seven change, and five of them are refused or stuck at [E-Var] on a
  name that the operation took. The test of seeds 7211 and 3259 (above)
  fails with each;
- one passes every test and stays: without `bind_hidden` for an
  operation of the host, no program of the first 10,000 of slice 5
  changes. An `extern async control` takes only parameters that a task
  may hold (`task_parameters`), never a borrow, so the operands of such
  an operation bind no hidden name.

The two breaks of the review's record of RG17 (the count that an insert
into a tree does not keep, and the share of a leaf that does nothing;
`m_cp1_rg17.txt`) each fail the test of RG17 at seed 3930
(`m_cp1_rg17b.log`).

**What is not done.** No mutation kind is aimed at the form: the mutants
of a program with one are those of the kinds before it. Generated forms
have no faulting member at the form whose fault the owner takes there
([E-MemberFault]), since the three controls do not fault, though a form
written in a body that holds a set of a producer that faults may take one.
No generated task shares a cell, and the port of `beanstalkd` is not
begun.

The code asked one question of the specification, RO27 above, which core
[W12], [E-First] and section 11 answer, with an entry in the core's list
of changes.

### 16.240 Mutants of `await first`, 17 December 2026

The mutator visits a form in the same walk as a promise. It collects its
mutants separately and appends them after those of promises, so the
earlier mutants keep their indices. A form can yield all three kinds.
Each changes one place in the program.

- **DenyFirstCancellation.** Immediately after a form with at least one
  host operation, insert `w.cancelled ▷ ⊥`, where `w` is the site's name.
  The host can complete the operation with `cancelled` (RO27). Then the
  assertion is stuck (X6 [E-Impossible]) and [P6] refuses it. A declared
  control named `take` is a host operation here too. An earlier experiment
  removed the arm. All five such mutants of seeds 1 to 40 failed to
  resolve [W2] because the generated statements still named it.
- **TakeTwice.** Repeat an operand `take(&~p)` beside it under a fresh
  site. Both exclusive borrows have to live together [TK9]. Making the
  second invalidates the first (X4 [B1], [L3]). The new site may also
  leave a name unbound [O2] or a path without a disposition [K7]. The
  mutant does not duplicate an operand that passes a borrow name.
- **CountEmptied.** On the `empty` of the form's `next(pool)`, bind
  `count(pool)` to a fresh name. That alternative consumed the set [TK2],
  so a run reaching the read is stuck (X2 [E-Var], [O2]). Where [TK6]
  rules out `empty`, the read is unreachable.

In `tests/first_rules.rs`,
`the_mutants_of_a_form_are_stuck_and_rejected_at_the_operand_or_the_form`
runs and checks three originals and their printed mutants. Two host
operations share one cancellation arm, a future already holds a value,
and a set starts empty. `a_declared_take_in_a_form_has_the_host_mutant`
holds the case where a declaration takes precedence over the built-in.
In `tests/generated_firsts.rs`,
`each_kind_of_operand_has_its_mutant_after_the_earlier_kinds` compares
the counts of the three kinds with the typed coverage for each seed
from 1 to 40. The generator writes at most one host operation per form
and every `take` in a form makes an exclusive borrow.

Six changes made separately each failed a test. They put the assertion
before its form, treated a declared `take` as the built-in, replaced the
operand instead of repeating it, counted on cancellation, omitted the
mutants of `waits_first`, or put the new kinds before the old ones.

**Measurements.** Build with `cargo build --release --locked --bin vn2`
in `v2`. The campaign `vn2 fuzz --slice 5 --seed 1 --count 40 --mutants
--seconds 10` gave 7,818 runs, 40 accepted programs and no findings.

| Kind | Mutants | Refused by resolution | Rejected by the checker | Of those, stuck | Accepted |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier kinds (16.239) | 20,721 | 3,306 | 3,687 | 2,334 | 13,728 |
| DenyFirstCancellation | 5 | 0 | 5 | 4 | 0 |
| TakeTwice | 15 | 0 | 15 | 7 | 0 |
| CountEmptied | 3 | 0 | 0 | 0 | 3 |
| Total | 20,744 | 3,306 | 3,707 | 2,345 | 13,731 |

The three reads of `count` (seeds 17, 32 and 37) all follow a `next`
on a set with a member. The count excludes `empty` there. The test
`generated_operands_reach_all_three_failures` adds seed 142, where the
set is empty and the read is stuck. It holds X4 at seed 5 and X6 at
seed 105 too. The checker refuses the printed mutants by [O2], [P6]
and [O2] at seeds 5, 105 and 142 respectively.

`vn2 audit --slice 5` kept the same 100 accepted mutants in the same
order. It needed 141 draws instead of 140. Draw 8 is now seed 25,
mutant 489, a second `take` in the member `waits_first`. Its new site
has no disposition on `abandoned` [K7]. Resolution refused 21 and the
checker rejected 20. There were no timeouts or gaps. The 222,240
comparisons gave 3,040 different observations, as before. The
explanations are in `tests/audit/slice5.txt`.

The 40 programs do not exercise every rejection in a run. In particular
a program may declare the member that takes a future without spawning
it. The generator still has no tasks that share a cell.

### 16.241 A shared cell after a member faults, 17 December 2026

The author chose to keep the last completed write to a cell that
survives a fault. The cell carries no fault mark ([E-Cell], core
section 11). The rule clarifies existing behavior. No change to the
runtime or to the layout of a cell was needed.

In `tests/cells/recovery.core` an owner lends a cell initially holding
1 to a member that writes 9 and then 17. The member faults before the
first write, between the writes or after both. The owner receives the
fault at `await next` [E-MemberFault]. Its boundary recovers into a
loop. On the following iteration the owner reopens the same cell.

`vn2 test tests/cells/recovery.core` gave three runs and three comparisons
with the erased semantics, with no failures. The reads returned 1, 9
and 17 in that order. `vn2 check tests/cells/recovery.core` validated 40
certificates. In `tests/cells_native.rs`,
`recovery_reopens_a_cell_with_the_last_value_written_by_the_member`
checks the certificates again and compares the runs with compiled code
at both widths of `usize`, at `-O0` and `-O2`. Moving the second write
before the middle fault made exactly one directive fail. It expected
`done read {9}` and got `done read {17}`.

### 16.242 Generated tasks sharing a cell, 17 December 2026

When a cell episode is chosen in an async body, a separate draw one
time in two asks for a loan to members. This requires a place where
the task can wait [TK4]. The generator ends obligations that cannot
survive a stop and checks for members that may fault before writing the
episode. Only a program with such a loan declares `update_shared`.
Its declaration precedes the other cell declarations. The new coverage
count `spawn-borrowed-cell` counts spawns with a shared borrow of a cell
among their typed operands.

One or two members receive a shared borrow of the same cell. Each opens
it and replaces the value by three times that value plus its digit,
using wrapping arithmetic. The digits are 1 and 2, in either order.
With two members the owner may also open the cell and add one between
deliveries. It drains the set through `empty` [TK2], marking the arms
excluded by the count [TK6] impossible. After its last await the owner
opens the cell afresh and keeps a plain value. The generator knows only
its type. It carries no opening across an await [L3].

**Orders.** The root starts running. The first turn choice is between
members. After the first finishes, the next choice is between its owner
and the other member. For example, starting at zero, with digits 1 then
2 and the owner adding one between deliveries, the four schedules
`[0, 0]`, `[1, 0]`, `[0, 1]`, `[1, 1]` give 8, 10, 6, 8. Where the
other member runs before the owner, it multiplies the first result by
three before the owner adds one. A first hand calculation counted
starting the root as a choice and predicted 10 for `[0, 1, 0]` and 6
for `[0, 0, 1]`. The two semantics gave 6 and 8 respectively. The
root starts before [E-Turn] makes its first choice.

`lending_one_cell_distinguishes_the_orders_of_members_and_owner` in
`src/generate/valid/cells.rs` draws 64 episodes for each of `u8`, `i8`
and `u32`. It computes the expected payload from the initial value, the
digits and the schedule for every order. It checks the program, compares
the two semantics, and requires both one-member episodes and all four
two-member combinations for each type. The first 24 seeds missed the
owner write with digits 1 then 2. The 192 seeds include it. For one
two-member episode with an owner write per type, the test checks the
four orders in compiled code too, at both widths and both optimization
levels.

**Measurements.** With `cargo build --release --locked --bin vn2` and
`vn2 fuzz --slice 5 --seed 1 --count 300 --seconds 10`, 300 programs
were accepted, 58,674 runs, 103 at rest and no findings. To count the
loans in `vn2 fuzz --slice 5 --seed 1 --count 900 --show`, count the
programs declaring `update_shared`, the sets of its members and the
spawns of that control. There are 45 programs, 54 sets and 80 spawns
(28 sets of one and 26 of two). The test of the declarations in
`tests/generated_cells.rs` compares the spawns with the typed count.
For 10,000 seeds the counts are 481, 547 and 805.

For each of the 45 seeds, `vn2 fuzz --slice 5 --seed S --count 1
--seconds 10 --native` gave no findings. A total of 30,456 compiled
runs ended as the oracle's runs did, including 114 at rest. The first
40 programs contain no such loan. The output of `vn2 audit --slice 5`
is byte-identical to that of section 16.240. With `--mutants` in place
of `--native` at seeds 62, 112, 133 and 196, 551 of 3,210 mutants were
refused by resolution, 682 were rejected by the checker (496 with a
stuck run) and 1,977 were accepted without a stuck run. No findings.
The review records why the tests counting promises and `await first`
changed. No generated member of `update_shared` faults. A hand-written
member faults in section 16.241.

Eight changes made separately failed a test. The order test caught
discarding the old value, dropping the owner's increment, giving both
members the same digit, spawning only one member, and omitting the
drain. The declaration test caught omitting the member declaration,
counting the spawn as an opening, and disabling the episode.

### 16.243 Reading a command line for the queue, 17 December 2026

The [port](../../v2/applications/beanstalkd/README.md) starts with
`command_line` in `wire.rails`. Its argument is a shared view of
unread bytes. Its answer tells the reader how many bytes to consume
or that it needs more. No text conversion or search through the body
of a job is needed. The 224 bytes of the longest command include CR LF.

From `v2`, run

```
vn2 format applications/beanstalkd/wire.rails --check
vn2 check applications/beanstalkd/wire.rails
cargo test --test beanstalkd_wire
```

The checker validates 32 certificates. The 33 calls in
`command_window_preserves_a_split_delimiter_and_the_next_frame`
require the same answer and empty trace in the oracle, the erased
semantics and compiled code at both widths of `usize`, at -O0 and
-O2. Each proper prefix of a put needs another read. For a complete
put the answer stays the same even with a binary body and another
command already present. The test also takes the inputs of
`cttest_longest_command` and `cttest_too_long_commandline` from
upstream `testserv.c` at `25085c5f`. The 500-byte line before a put
requires two discards of 223 bytes and one error consuming 56 bytes.
The next 13 bytes are the put. This tests the framing alone.

Nine changes, each made separately to the Rails source, failed a
scripted expectation. They cut the window to 223, discarded all 224
bytes, looked for byte 11 after CR, allowed a bare LF, allowed a NUL,
allowed a stray CR, forgot the discard mode, took the entire input
after finding a delimiter, or stopped one byte early.

### 16.244 Command fields for the queue, 17 December 2026

`decimal` in `v2/applications/beanstalkd/wire.rails` tests the
accumulator against `u64.max ÷ 10` before multiplication. It then tests
the digit against what remains before addition. `decimal32` checks
the result before narrowing. The two guards fail independently on
20000000000000000000 and 18446744073709551616. In each case omitting
the guard made a run stuck at [E-Arith] instead of giving `bad_format`.
A long run of leading zeroes can still be a small number.

`tube_name` returns a shared text view of the field. The protocol
allows letters, digits and nine punctuation characters. A hyphen
cannot come first. The limit of 200 bytes applies to the name alone.

From `v2`, `cargo test --test beanstalkd_wire` includes 42 calls of the
decimal readers and 520 of the name reader. The latter try each byte
in first and second position and exercise the length limit with and
without a following field. The test requires the exact result and no
events at both widths in the two semantics and in compiled code at
-O0 and -O2. Fourteen separate changes failed a script. Besides the
two missing guards they rejected the largest integers, changed
spacing or the returned offset, admitted a leading hyphen or extra
characters, refused a semicolon, moved the length limit in either
direction or returned text from the beginning of the command.

### 16.245 Parsing the queue commands, 17 December 2026

`parse` in `v2/applications/beanstalkd/commands.rails` returns one
alternative per verb. Tube names are views of the input. A malformed
field or wrong arity gives `bad_format`, an unrecognized verb
`unknown_command`. The parser keeps seconds and byte counts in the
units sent. It has no queue state and performs no I/O.

From `v2`, `cargo test --test beanstalkd_wire` includes
`all_commands_distinguish_bad_fields_from_an_unknown_verb`. Its 101
calls cover all 25 verbs, a trailing field for each, missing fields
and malformed inputs, including examples from upstream `testserv.c`.
They require the expected end and an empty trace in both semantics
and compiled code at both widths and optimization levels. Twelve
changes failed individually. They included swapping the delay and
time to run, swapping release fields, confusing job and tube verbs,
accepting a trailing field, refusing the largest timeout and
reporting an unknown verb as a malformed command.

### 16.246 The body of a put, 17 December 2026

In `v2/applications/beanstalkd/body.rails`, a complete body is a
shared byte view that ends just before the two trailer bytes.
`expected_crlf` also consumes the entire frame, including the two
incorrect bytes. In either case later bytes belong to the next line.
For an oversized job `skip_body` counts the remaining bytes in a
`u64`. The largest declaration with its trailer needs 4,294,967,297.
No buffer of that size is needed.

From `v2`, `cargo test --test beanstalkd_wire` includes 30 calls in
`put_bodies_use_the_declared_size_and_drain_oversize_frames`.
The test requires the expected result and no events in both semantics
and in compiled code at both widths and optimization levels. It covers
all proper prefixes of a binary job, a pipelined command, errors in
either trailer byte, a discard over several reads and the limits
from upstream `dat.h`. Large sizes are declarations only. The test
does not transfer a gigabyte. Twelve separate changes failed a script.
They include checking only one trailer byte, returning the trailer in
the body, draining the next command, narrowing before adding two and
requiring an extra byte for a complete body.

### 16.247 One request in a pipeline, 17 December 2026

`read` in `v2/applications/beanstalkd/request.rails` calls the line
scanner, the command parser and, for a put, the body reader. A
completed request carries its byte count, proved positive and at most
the input length. The body count includes the command header even on
`expected_crlf` and `job_too_big`. The caller may keep the unread tail.
A complete put lends the body from the original buffer.

From `v2`, `cargo test --test beanstalkd_wire` includes
`a_request_stops_before_the_next_header_even_on_error`. The 54 calls
require the expected end and no events in both semantics and compiled
code at both widths and optimization levels. Each verb has a case.
A put with four bytes of binary data needs more input at all 19
proper prefixes. With a use and a quit already in the buffer, the
three successive requests consume 19, 10 and 6 bytes. Twelve changes
failed a script, among them retaining a CR in the command, reading a
body from byte zero, exchanging size and limit, losing the header
count on an error and interchanging the delay and time to run.

### 16.248 When a caller may grow the input buffer, 17 December 2026

The client `v2/tests/beanstalkd/loans.rails` imports the port's
request reader. It reads the length of the job data from a put or
the length of the name from a use, then pushes a byte onto the same
buffer. The field remains a loan of the original vector through the
calls and the slices. The loan ends with its last use.

Run `cargo test --test beanstalkd_wire` from `v2`. In
`a_buffer_can_grow_only_after_the_last_use_of_the_borrowed_request_field`
the two calls must give lengths 2 and 4 and final vector lengths 18
and 11. The test holds the oracle, erased semantics and native runs
to these results. It moves the push just before the length is read,
once per arm. Each changed program must be stuck at [X4] [B1] and
refused by [L3] for writing the buffer while it is lent.

### 16.249 IDs and reusable job slots, 17 December 2026

`v2/applications/beanstalkd/jobs.rails` keeps a vector of vacant and
live rows. A live row owns its body. A map gives the slot for a job
ID and a vector holds the slots freed by deletion. A ticket contains
the ID as well as the slot. The directory uses the layout chosen
after the [job storage study](../../experiments/collections_review/job_directory/README.md).
The study did not include this free list or the vacant alternative.

From `v2`, run `vn2 test tests/beanstalkd/jobs.rails` and
`cargo test --test beanstalkd_jobs`. The latter runs the ten cases
in both semantics and in native code at both widths and both
optimization levels. The four sizes of `churn` are 0, 1, 64 and
257 jobs. It deletes in descending ID order. Each replacement must
occupy the vacated slot, have a fresh ID and keep its new binary
body. The old ticket and ID fail separately. The test also checks
the last ID, a stale deletion, a zero time to run and four instances
of inconsistent bookkeeping. The checker gives 274 certificates.

Changing any of twelve parts of the directory separately broke the
scripts. Removing the ID comparison let a saved ticket read another
job. Removing the vacancy check let a corrupt free list overwrite a
live job. Allowing the free index equal to the vector length failed
[P5] as well as the run.

### 16.250 Ready and delayed queue entries, 17 December 2026

The port gives the library heap a ticket and a signed 64-bit rank.
For a ready job the rank is its unsigned 32-bit priority widened to
64 bits. For a delayed job it is the deadline in nanoseconds.
In either case the smaller rank comes first, then the smaller job
ID, as in upstream `job_pri_less` and `job_delay_less`. Comparisons
work directly on the two ranks, even at opposite signed limits.

From `v2`, run `vn2 test tests/beanstalkd/queues.rails` and
`cargo test --test beanstalkd_jobs heaps_follow_rank`. Eight cases
cover order, ties, empty queues, two heaps sharing a position vector,
reuse of a slot and removal by ticket at three different positions.
The checker gives 1,876 certificates including the imported heap.

Thirteen changes each broke the scripts. Dropping the ID comparison
removed a replacement job. Dropping the slot comparison let a ticket
with the right ID but the other heap's slot remove a job. Using index
zero instead of the recorded position removed the wrong job. Allowing
either index to equal its vector length also failed [P5].

### 16.251 When a delayed job becomes ready, 17 December 2026

`v2/applications/beanstalkd/schedule.rails` places a job in one
tube. The zero delay path uses its priority. A positive delay gives
an absolute deadline using the time of enqueue, which can differ
from the time of creation. The port reports overflow before changing
either heap. The tick moves one due job and gives its ticket so the
caller can serve a waiter before promoting the next. As in upstream
`prottick`, equality is due. Only ready jobs of priority under 1,024
count as urgent.

From `v2`, run `vn2 test tests/beanstalkd/schedule.rails` and
`cargo test --test beanstalkd_jobs delayed_jobs`. Sixteen cases give
1,982 certificates. Two jobs with different delays share a deadline.
They arrive in reverse ID order. A third job is immediately ready.
The script checks the wait one nanosecond early, the first move at
the deadline, the second a nanosecond later and the new priority
order. It also checks the largest delay, the last representable
deadline, overflow, stale tickets and inconsistent tube state.

Twelve changes each broke the scripts. A strict comparison at the
deadline left both jobs delayed. Using creation time changed the
deadline. Deferring the urgent count check until after detaching a
job lost that job on the inconsistent path. Popping without checking
the recorded position overlooked a missing position.

### 16.252 The directory and the two queues together, 17 December 2026

`v2/applications/beanstalkd/store.rails` keeps the directory with
its heap positions. Insertion checks the time before allocating a
job ID. Only a new slot needs a new position. Deletion by ID first
detaches the ticket from the specified tube. A ready job decrements
the urgent count only for priority below 1,024. To check the rank
and count before removal, `queues.position` now returns a checked
index. Both lookup and removal check both parts of the ticket.

From `v2`, run `cargo test --test beanstalkd_jobs` and
`vn2 test tests/beanstalkd/{queues,schedule,store}.rails`. Those three
scripts give 34 runs and respectively 1,890, 1,996 and 2,074
certificates after factoring out the position check. Ten runs of
the last script include two tubes sharing the same pool. A delayed
job takes a slot from an earlier ready job. The old ticket fails,
the new job reaches the ready queue with its binary body and the
second tube retains its own job.

Thirteen changes each broke the last script. Appending a position
on reuse gave four positions for three slots. Dropping the deadline
check consumed an ID on overflow. Treating an absent heap entry as
detached allowed deletion of a job outside both queues.

### 16.253 Reserving a job and extending its deadline, 17 December 2026

A job in the directory can carry its reservation owner and deadline.
`jobs.edit` checks the slot and the ID before lending the live record
exclusively. The port's `reserve.next` takes the first ready job of
the supplied tube. A caller with an explicit ticket can also reserve
a delayed job. The deadline is the time of reservation plus the time
to run, as in upstream `conn_reserve_job`. Touch uses the current
time, leaves the reservation count alone and checks the owner first.

From `v2`, run `vn2 test tests/beanstalkd/reserve.rails` and
`cargo test --test beanstalkd_jobs reservations_follow`. Eight cases
give 2,376 certificates. They include an owner of zero, an empty
ready queue with a delayed job, a second reservation, a wrong owner,
overflow of the clock, wrap of the unsigned 32-bit count and a
replacement at the same slot reserved by the same owner.

Thirteen changes each broke the scripts. Omitting the ID check in
`edit` let the old ticket extend the replacement's reservation.
Using creation time changed the deadline, allowing a second claim
to reach the time check reported overflow instead of a missing job,
and assuming a vacant slot to be impossible failed [P6].

### 16.254 A reservation ends on timeout or disconnect, 17 December 2026

The timer for a reservation uses a different comparison from the one
for a delayed job. Upstream `prot.c` stops expiring reservations
when the earliest deadline is at or after the current time. Thus
`schedule.requeue` puts a reserved job back on the ready heap only
when a tick is strictly later. Disconnect returns it immediately.
Both paths retain the recorded delay and priority, and only the
timer increments the unsigned 32-bit timeout count.

From `v2`, run `vn2 test tests/beanstalkd/timeouts.rails` and
`cargo test --test beanstalkd_jobs a_reservation_expires`. Eight cases
give 2,226 certificates. Three ticks are one nanosecond before, at
and one nanosecond after a deadline extended by touch. An immediate
disconnect and a second reservation exercise reuse of the same job.
A wrong owner, wrong tube, stale ticket or occupied position must
leave the owner, deadline and count as they were.

Eleven changes each broke a script. Returning the job at equality
made the second tick succeed early. Counting both paths gave one
timeout after a disconnect. Returning the job with priority 1,024
lost the urgent count.

### 16.255 Release and deletion of a reserved job, 17 December 2026

Only the current owner can release or delete a reservation. The
release delay starts at the time supplied to `schedule.release`.
Zero sends the job to the ready queue with the new priority. The
job's priority, delay, reservation and release count are updated
after insertion. The body, creation time and time to run survive.
`reserve.delete` checks that the slot has no heap position before
freeing it.

From `v2`, run `vn2 test tests/beanstalkd/release.rails` and
`cargo test --test beanstalkd_jobs only_the_owner`. Eleven cases give
2,382 certificates. They cover immediate and delayed releases through
the maximum delay, a replacement at the same slot and seven refusals.
The latter check that the reservation stays intact.

Fourteen changes each broke a script. Using the original priority
left the urgent count at zero. Using the creation time made the
deadline 48 nanoseconds early. Omitting the check for an occupied
position let a deletion free a slot still marked in use.

### 16.256 Kicking a delayed job, 17 December 2026

The port can move one delayed job early. `schedule.kick_delayed`
accepts a ticket and `kick_first_delayed` selects the job with the
least deadline. These share the move to the ready queue with timer
promotion. Only a successful kick increments the job's kick count.
The recorded delay stays intact. The upstream command chooses buried
jobs when any are present at the start of a batch. This step covers
only the delayed queue.

From `v2`, run `vn2 test tests/beanstalkd/kick.rails` and
`cargo test --test beanstalkd_jobs a_delayed_kick`. Nine cases give
2,370 certificates. One pair of jobs has opposite deadline and
priority orders. Both paths end with the same least ready job and
the same urgent count. The other cases include an ordinary promotion,
a stale ID, a reservation and inconsistent queue state.

Ten changes each broke the scripts. Giving the new ready entry
priority 1,024 lost the urgent count. Dropping the reservation check
allowed a job marked held in the delayed queue to become ready.
Confusing an invalid position with an empty queue hid a failure.

### 16.257 From the input buffer to an owned job, 17 December 2026

`v2/tests/beanstalkd/submit.rails` is a test client. It reads two
consecutive puts, copies only the body of each into the job pool,
counts any bytes left over and drops the input before reserving
the first ready job. It reports the chosen ID, priority, deadline
and bytes. On a request other than a complete put it reports the
number stored so far. The four-byte limit belongs to the test.

From `v2`, run `cargo test --test beanstalkd_jobs two_puts`.
The nine inputs include NUL, 255, CR LF inside a body, a trailing
command, ties, a delay, a missing trailer and an oversized job.
The checker gives 3,348 certificates. The two interpreters agreed on
the nine results. Ten changes each failed a script. Copying all the
input kept the header and the next request in the stored bytes.
Replaying the first request picked the wrong winner. Ignoring delay
let a higher-priority job be reserved early.

### 16.258 Mentions at the root of a control, 17 December 2026

A link update in the buried job study exposed a limit in loan
checking (review RC57). From `v2`, run the following commands.

```sh
vn2 test tests/kernels/rc57_slot_links.core
vn2 check tests/kernels/rc57_slot_links.core
cargo test --test checker --test checker_slice3 --no-fail-fast
```

With the checker of `dc6d8b23`, the four runs agree but the check
reaches [J6] at `dense_change:24` while deciding whether a history
is feasible. Without the unused queries at the root, the checker
gives 75 certificates and the reader validates all 75 from text.
`updating_slot_links_does_not_query_a_restart_of_the_root_rc57`
also admits the index equal to the vector length in the guard of
a second program. Its last run is stuck at [X7] E-Index and the
checker rejects the assignment by [P5].

The two test binaries give 45 and 22 tests respectively. The second
includes the tests for a contingency that restarts a loop (RC36)
and for borrows that end on a restart (RC37). The new test catches
the old checker with the root feasibility query restored.

### 16.259 Pausing a tube, 17 December 2026

From `v2`, run `vn2 test tests/beanstalkd/pause.rails` and
`cargo test --test beanstalkd_jobs a_pause_delays`. The two
interpreters agree on 14 cases. An idle tube resumes even with no
job to give out. Replacing a pause resets its deadline. Overflow
leaves the old pause and count alone. The tests include the last
nanosecond before expiry, equality, a late tick, the longest
delay, a deadline at the limit of `i64` and a count that wraps.

Seventeen deliberate changes each failed a script. Treating a
zero delay as immediate service lost the wake at the next
nanosecond. Checking the pause in `claim` refused an explicit
reservation. Checking it on promotion left a due job delayed.
Skipping the poll in `next` gave a job to a waiter early.

### 16.260 Keeping jobs in burial order, 17 December 2026

From `v2`, run `vn2 test tests/beanstalkd/buried.rails` and
`cargo test --test beanstalkd_jobs buried_jobs_rejoin`.
The interpreters agree on 19 cases. The checker gives 483
certificates. Bury jobs 2, 1 and 3 in that order. Taking each
one in turn in a fresh run and putting it at the back gives
1, 3, 2 or 2, 3, 1 or 2, 1, 3 respectively. A second tube shares
the link vector in the slot reuse case. A stale ticket cannot
unlink the replacement. Other cases supply broken links or a
bad head or count. Constructing the eight damaged states with
eight conditional assignments reached [J6] in the test client.
The script now supplies those same fields as arguments.

Twenty deliberate changes each failed a script. Ignoring the ID
failed on the reused slot. Advancing the head on every removal
changed the order. Leaving either neighbour pointing to a removed
slot broke the next traversal.

### 16.261 Burial links in the shared pool, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs the_pool_unlinks`.
The two interpreters agree on seven cases. Two tubes share three
slots. Delete the oldest buried job in one tube and reuse its slot
in the other. The old ticket fails and claiming the oldest job
in the second tube leaves its replacement at the front. Check
the deadline before the owner deletes the reservation.

The first six cases caught ten of eleven changes. They missed
dropping the test for an uncleared successor because only the
predecessor was damaged. The last case supplies the other broken
link. All eleven changes now fail a script. A free slot still
linked in either direction must be refused before issuing an ID.

### 16.262 Burying a reservation, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs the_owner_can_bury`.
The two interpreters agree on ten runs. Bury jobs 1 and 2, reserve
1 by ticket and bury it again. The oldest ticket is now 2. Job 1
has the new priority, the original delay and bytes, two reservations
and two burials. Its former owner cannot touch it. A wrong owner,
another tube, a stale ticket or an inconsistent queue cannot change
the old reservation. The last case wraps the 32-bit burial count.

Thirteen deliberate changes each failed a script. Keeping the lease
made a second burial report `inconsistent` instead of `missing`. Clearing the delay changed the stored job.
Using checked addition instead of wrapping addition got stuck on
the last case at [X7] E-Arith.

### 16.263 One kick from the burial list, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs kick_by_ticket`.
The two interpreters agree on eleven cases. Job 1 was buried first
at priority 1,024 and job 2 second at 1,023. An explicit ticket
can take job 2 first. Once both are ready, job 2 leads in either
case and only it counts as urgent. A delayed job can also be
selected by ticket without unburying a job. Another kick of a
ready job fails. The other cases cover stale tickets, the wrong
tube, damaged queues and a reservation still in the list.

Twelve deliberate changes failed a script. Substituting zero for
the priority reversed the winner and counted both jobs as urgent.
Checking the heap position or urgent count only after unlinking
lost a buried job on an inconsistent queue.

### 16.264 The source of a batch of kicks, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs a_batch_of_kicks`.
Both interpreters agree on twelve runs. The client reserves each
job before the next step. With jobs 2 and 3 buried, the greatest
bound takes just 2 then 3. With all four delayed the same bound
takes 4, 3, 2 and 1. Zero moves nothing in either case. Other cases
cover smaller bounds, empty queues, switching tubes and errors
before the first kick.

Eleven deliberate changes each failed a script. Choosing the source
again after each reservation continued into the delayed queue.
Using a strict comparison on the bound kicked a job at zero.
Counting a failed step as the end of the batch hid a bad urgent
count in both cases.

### 16.265 A peek survives deletion, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs a_peek_owns`.
Both interpreters agree on nine cases. In a paused tube the heads
are job 3 by priority, 4 by deadline and 5 by burial order. A
fourth case looks up a reserved job by ID. The client deletes
each job and reuses the slot before returning the bytes it read.
The remaining cases cover absent IDs, a stale heap entry, a
wrong tube and a reserved job in the ready heap.

Ten deliberate changes each failed a script. Looking in the
delayed heap for the ready job returned job 4 and its bytes.
Returning an empty body failed for both lookups. Removing the
tube or lease check admitted a damaged entry.

### 16.266 Pipelined commands through the first peek, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs pipelined_commands_select`.
The twelve cases pass a single byte buffer to a one-tube test client.
It advances by the reader's byte count after each successful command.
A peek returns the job ID, the copied body and the number of unread
bytes, or reports an empty queue. A refused, incomplete or unsupported
command stops at its first byte.

Both interpreters agreed on all twelve cases. One job contains a zero,
255 and a CRLF in its four bytes, followed by the framing CRLF. Another
case buries the lower-ranked job with a new priority, kicks it by ID
and expects it ahead of its competitor. Eleven deliberate changes each
failed a case. The client uses one owner and a fixed clock. It exercises
neither network replies nor waiting clients.

### 16.267 The last second of a reservation, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_jobs the_safety_margin`.
The client in `tests/beanstalkd/wait.rails` distinguishes a refusal
before waiting from a timer firing after a chance to deliver a job.
It supplies the clock readings, the earliest reservation deadline
and whether a watched tube has ready jobs.

The two interpreters agreed on 18 cases. Seventeen changes each failed
a case. Forgetting the safety margin when the requested timeout
is shorter turns a late warning into a timeout. With a reservation
due at 3,000,000,010 and a one second timeout starting at 10, a tick
at 1,000,000,010 times out. A first tick at 2,000,000,010 gives the
warning. A tick a nanosecond before either limit still waits when
that limit is the first.

### 16.268 Finding the earliest reservation, 17 December 2026

The [deadline study](../../experiments/collections_review/reservations/README.md)
compares three ways to find the next deadline after a touch. Run
`python3 -B experiments/collections_review/reservations/probe.py "$VN2"`.
The two interpreters agreed on 125 cases. A change to the result
of comparing equal deadlines survived the heap tests because they
only ask whether the left entry comes first. The five direct cases
now check all three results. Each of twelve changes failed a case.

The checksum covers the earliest slot and deadline after each poll
and the entire list in reservation order on disconnect. The heap
breaks deadline ties by reservation order. In the 54 timed cases
both compiled implementations gave the expected checksums. The
experiments hold a fixed set of jobs in one connection.

### 16.269 Status lines for the job server, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_wire status_replies`.
The two interpreters agreed on 33 cases. Each of the 17 fixed
replies ends with CR LF. Four numbered replies include the largest
job ID, a zero kick count, and a count of watched tubes. A tube name
must occupy the whole argument. The cases include names of 200 and
201 bytes and a line break in a name.

Twenty-eight changes each failed a case. Dropping CR from any
reply fails, as does accepting just the first word of a tube name.

### 16.270 Job data and the count in its header, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_wire the_size_of_a_reply`.
The two interpreters agreed on 15 cases. Each of `RESERVED`, `FOUND`
and `OK` carries the byte count without the trailing CR LF. The
test passes an empty body, a zero and 255 followed by CR LF, a
multibyte string, two CR LF pairs and all 256 byte values. It checks
the whole header and the bytes still owned by the sender.

Ten changes each failed a case. Counting the final delimiter, swapping
the fields of a job header, losing a nonempty body or writing a bare
LF all change the observed end.

### 16.271 A write that stops inside a reply, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_wire a_short_write`.
The two interpreters agreed on 197 cases with distinct inputs.
The test cuts four replies at each byte offset. It asks for the
remaining slices after a successful prefix, a second write, a zero
write and a write one byte too large. It also writes one byte at a
time, gives the maximum 32-bit count, checks malformed positions
and tries to start a reply with a bad tube name.

The test computes each expected suffix from the wire bytes in Rust.
Nineteen changes each failed a case. Keeping the header position
but dropping progress on the body resends bytes. Omitting the last
CR LF loses bytes even when the body has length zero.

### 16.272 Sending the remainder after a short write, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_sender`.
The two interpreters agreed on 15 scripts. The host sees the header,
body and trailer in order. One ten-byte reply takes four writes of
five, two, two and one byte. Its fourth call offers only the final LF.
The scripts also cover disconnect, host failure, zero and excessive
counts, a damaged position, failure to close and cancellation.
Swapping either pair of adjacent buffers changes the trace. Eleven
changes each failed a case.

The first script for cancellation after one write used turn two.
The connection closed before that write and the script still had
its write answer. The script now checks each turn from one through
six. The first three turns close without a write, turns four and
five close after one, and turn six closes after two. Each trace
includes the close. A host answer of `cancelled` is separate and
leaves a write event in the trace.

A second comparison initially passed the answers without the
cancellation schedule. At each width six cases then failed. For
example the host had `queue_close` next and the caller asked for
`queue_write`. Replaying the schedule alongside the answers gave
all fifteen expected ends at each width. Removing the schedule
reproduces the six failures.

### 16.273 Refilling the command window, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport a_refill`.
The interpreters agreed on 20 cases. Each host trace gives the space
left after accounting for unread bytes. A CR at the end of one read
can meet LF at the beginning of the next. Full windows make no read.
On cancellation, failure, disconnect, an empty reply or an excessive
reply the client retains the old length, position and unread bytes.

Skipping compaction for two consumed bytes survived the first test.
It left the right suffix with a stale prefix. The test now checks
that a successful refill starts at zero and the vector length fits
the limit. Fifteen changes to the window and seven to the receiver
then failed a case each.

### 16.274 Reading past one refused request, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport recovery_skips`.
Thirteen scripts check the bytes left, the error, every read and
the close. The two interpreters agreed on each. A line with 446
letters can have the delimiter together or split across reads.
A rejected job with a CR LF in its data can end in a later read
before the next command. A remaining count of 4,294,967,297 can
survive another read before disconnect.

Fifteen changes each failed a case. Dropping one extra byte of a
long line left the right final byte in one case but changed the read
budget in the trace. Forgetting the latest remaining count on refill
changes how much the receiver skips.

### 16.275 Borrowing the next command across refills, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_reader_lends`.
The two interpreters agreed on 43 scripts. Each of the 25 commands
arrives in parts. The caller saves all fields before advancing the
input, then returns the unread bytes. A job includes zero, 255 and
CR LF. A tube name spans a read. Four kinds of refusal leave the
following bytes unread. Disconnect, failure, cancellation and an
empty successful read stop both normal input and recovery.

Forty-five deliberate changes each failed a case. For example,
swapping priority and delay changed the returned put. Consuming
only one byte when the line was too long changed the next read's
budget even when the final bytes were the same.

### 16.276 Putting and peeking on one scripted connection, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport pipelined_puts`.
The two interpreters agreed on 17 scripts in `exchange.rails`. The
client uses a private tube, a four-byte job limit and time zero.
The traces specify every byte offered to the host, including the
remaining suffix after a short write. The final result records why
the exchange ended and how many jobs the client left in the pool.

Two puts in one stream give IDs 1 and 2. A ready peek returns the
second job by priority, then a peek by ID returns the first job
with its binary data. Another stream has a delayed job with an empty
body. An oversized put can end in the same read as a valid put.
A failed write leaves the inserted job in the pool and prevents
the next put. Twenty-three deliberate changes each failed a case,
including using a fixed priority and returning the wrong ID.

### 16.277 Taking and releasing a connected stream, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_socket the_connection`.
The C fixture includes the header generated from `transport.rails`.
For both widths of `usize`, at `-O0` and `-O2`, it reports
`four retirements and eight refusals`. The same cases ran with
`-O1 -fsanitize=address,undefined -fno-sanitize-recover=all`.

A local socket pair gives a connected stream. The fixture checks
its descriptor flags, the peer's EOF, the count of live allocations
and the number of calls to close. It calls both the normal and the
fault release entry, with and without an injected interruption after
close. It tries a negative descriptor, an unconnected stream, a
connected datagram, four failures setting up the descriptor and a
refused allocation.

Fifteen changes each failed a case, including keeping a datagram,
omitting nonblocking mode and retrying an interrupted close.

### 16.278 A pending socket read has not consumed bytes, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_socket withdrawing_a_read`.
For both widths at `-O0` and `-O2` the host test prints
`withdrawal, two reads, EOF and seven refusals`. The same cases
ran with the sanitizers of section 16.277.

The peer has already written five bytes before the host withdraws
a read. Completing the next request with room for three bytes
returns zero, 255 and CR. The next two bytes are LF and q. With
room for a gigabyte and more, the host requests only 16,384 bytes.
A failed receive frees its buffer and leaves the result slot alone.
Fifteen changes each failed a case, including keeping a withdrawn
interest, dropping a retry after interruption and reporting the
capacity as the length.

### 16.279 Offering a reply to the socket, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_socket the_socket_writes`.
The two widths at `-O0` and `-O2` and the sanitizer runs of
section 16.277 each print `withdrawal, three writes and nine refusals`.

The fixture checks every prefix from zero to one byte more than
the length of an offer. The trailer shares two bytes with the
header. The peer receives the header, a binary body and the trailer
in order. A second write contains just the trailer. The third offers
a megabyte on a nonblocking socket with a small send buffer. The
peer checks the returned count against the bytes read and checks
that no more data is available. The final write is to a closed
peer with the default disposition of SIGPIPE.

The first zero-byte test inherited a disconnect error from the
previous call. Dropping the check for zero still passed. Injecting
an unrelated error with a zero return catches that change. Nineteen
changes each failed a case, including swapping the body and trailer.

### 16.280 Selecting a waiting queue operation, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_socket the_host_selects`.
Both widths at `-O0` and `-O2` and the sanitizer runs of section
16.277 each print `twelve selections and two undisturbed streams`.

Two local socket pairs have one byte each to deliver. The second
has data first. It remains selectable after a poll, a retry on
interruption and another poll with duplicate interests. When the
first byte for the first pair arrives, the first interest wins.
Only then does the test complete both reads. It also checks a
writable socket, EOF, an invalid request, a failed allocation and
a poll failure. The test injects hangup, error and invalid descriptor
events individually. It polls ready sockets with a zero timeout
after checking the timeout requested by the host.

Fourteen changes each failed a case, including preferring the last
ready descriptor, ignoring a hangup and forgetting the retry.

### 16.281 Putting and peeking over a socket pair, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_socket the_compiled_client`.
The host links to the LLVM IR for `tests/beanstalkd/exchange.rails`.
For both widths at `-O0` and `-O2` and with the C host instrumented
as in section 16.277, the fixture prints `eleven socket exchanges`.

Each peer checks every reply byte and EOF. The caller checks the
returned reason, job count and descriptor release. A 240-byte
oversized body with embedded CR LF and a 400-byte command each
require more than the 230-byte window. A put after either still
gets the first ID. Other cases include priority order, a binary
job, a truncated second put, quit, an unsupported command and
root cancellation. Eight changes each failed a case, including
dropping one byte of a long read and interchanging the body and
trailer.

### 16.282 Binding and releasing a loopback listener, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_listener`
and `cargo test --test beanstalkd_socket the_listener`. Both
interpreters agree on three scripts. At both widths and both
optimization levels and with the C host instrumented as in section
16.277, the linked fixture reports `loopback bind, collision, reuse
and eight injected errors`.

Checking the listening flag with `SO_ACCEPTCONN` returned −1 with
error 42 on the development system. The fixture now connects and
accepts a peer. An immediate nonblocking accept could fail before
the listener was ready. The fixture polls first. Rebinding after
closing a connected peer also failed. The host now requests
`SO_REUSEADDR` as in upstream `net.c`. Twenty consecutive runs at
`-O0` with the 64-bit interface rejected a second live bind and
allowed the bind after release.

Failures at socket creation, descriptor setup, the reuse option,
bind, listen, reading the port, allocation and close exercise the
release paths. Fourteen C changes and two Rails changes each failed
a case. The four connection tests from section 16.277 at the two
widths and levels ran again with the shared flag setup.

### 16.283 Withdrawing and retrying an accept, 17 December 2026

From `v2`, run `cargo test --test beanstalkd_transport an_accept`
and `cargo test --test beanstalkd_socket the_listener_keeps`.
The interpreters agree on ten scripts. With both widths at both
levels and the instrumentation of section 16.277, the linked
fixture prints `three peers, withdrawal, cancellation, retry and refusal`.

The fixture first tries an empty nonblocking listener. A peer then
connects. The host withdraws a ready request. The compiled caller
cancels a second wait on turn two. Neither calls accept. A simulated
descriptor limit fails the next request. After a simulated aborted
connection, the first peer still receives the byte sent by the
accepted socket. Refusing adoption closes the second socket.
An interrupt before accepting the third leads to another wait
and a successful close. Nine changes in C and three in Rails each
failed a case.

### 16.284 One tube shared across task turns, 18 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_shared_queue`.
Both interpreters agreed on twelve scripts. A task keeps the answer
to a peek while a member deletes the job and inserts a replacement.
The first ID goes missing, the second is 2 and the directory still
has one row. Both answers keep their original bytes.

The promotion cases ask one nanosecond before the deadline, at it
and one nanosecond later. Other cases check the tube, priority,
delay, time to run and creation time, as well as an empty ID space,
overflow and an extra heap position. Sixteen changes each failed a
case, including exchanging delay and priority and losing the ID
across a promotion.

### 16.285 A connection using the shared tube, 18 December 2026

From `v2`, run `cargo test --test beanstalkd_transport pipelined_puts`
and `cargo test --test beanstalkd_socket the_compiled_client`.
The original seventeen scripts and eleven socket exchanges of
sections 16.276 and 16.281 retain their inputs and expectations.
Three more in each group delete a ready job, delete a delayed job
before a replacement and request deletion of unknown IDs. The job
count is the number of live IDs, which can fall below the number
of slots.

The interpreters agreed on twenty scripts. The socket fixture prints
`fourteen socket exchanges` at both widths and both levels and with
the C host instrumented as in section 16.277. Sixteen changes each
failed a case, including deleting the wrong ID and consuming one
byte after an already consumed rejection.

### 16.286 Two TCP clients sharing the tube, 18 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_two_connection`
and `cargo test --test beanstalkd_socket the_producer`.
The interpreters agreed on thirteen scripts. The harness must replay
the waiting choices. Omitting them changed three ends at each
width, including which peer closed first. A scheduled write of the
first job's bytes can finish after the other peer has deleted that
job and inserted its replacement. Sixteen changes each failed a
case, including giving each worker its own cell.

The linked fixture prints `three two-client exchanges over loopback`
at both widths and both optimization levels and with the C host
instrumented as in section 16.277. In the first two, the consumer
sends only p. Either peer can be the producer. In the third,
the consumer does not connect until the producer has received
`INSERTED 1` and EOF. In all three, the consumer finishes its peek,
deletes the job, receives the exact binary reply and deletion
status, then sees EOF. Twenty further runs of the instrumented
64-bit fixture did so as well.

### 16.287 The queue clock, 18 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_live_clock`
and `cargo test --test beanstalkd_socket the_clock_keeps`. The two
interpreters agreed on six scripts, including a clock adjustment
backwards and a failure on the second reading. The frozen readings
make no host calls. Four changes in Rails each failed a case.

The linked fixture prints `fixed time, three pairs and eight refusals`
at both widths and both optimization levels, and with the C host
instrumented as in section 16.277. The last representable whole
microsecond succeeds. The next fails without writing the output.
Ten host changes each failed a case, including a conversion that
accepts a negative fraction of a positive second.

### 16.288 Kicking jobs in the shared queue, 18 December 2026

From `v2`, run `cargo test --test beanstalkd_transport the_shared_queue_kicks`.
The interpreters agreed on fifteen scripts. A ready job and a held
job cannot be kicked. A successful kick by ID cannot be repeated.
A batch with a bound of 4,294,967,295 stops after the last buried
job, leaving both delayed jobs where they were. With no buried
jobs, the earlier deadline wins the first kick even when the other
job has higher priority. The scripts check the next ready ID and
the lengths of all three queues. A damaged urgent count must
refuse either operation. Twelve changes each failed a case,
including reporting the bound as the number kicked.

## 17. Slice 3 Phase 4: Theorem 4 Expansion and Typed LLVM IR / C ABI Backend for Borrows and Views

Slice 3 Phase 4 completes Theorem 4 call expansion (`expand.rs`), erased borrow
consumption (`erased.rs`), and direct typed LLVM IR and C ABI code generation
(`codegen.rs`, `[R1]`–`[R5]`) for borrows (`&τ`, `&~τ`) and `view struct` values:

- **Erased consumption fix (`v2/src/erased.rs`).** Updates
  `collect_consumed_vars` on `Expr::Var(VarRef::Local(id), expr_ty)` so
  reading or mutating through an exclusive borrow `&~r` does not mark `r` moved,
  while moving `&~r` itself (`Type::Ref(BorrowMode::Exclusive, _)`) or any
  non-`copy` owned value still consumes it.
- **Theorem 4 call expansion (`v2/src/expand.rs`).** Adds `expr_lends_syntax`,
  updates `inline_callee` to rename and bind all parameters (`&τ`, `&~τ`, and
  `view struct`) as `_exp{call_id}_{name}` locals in `[E-Operands]` order
  (non-lending before lending) with `old(...)` snapshots reading through renamed
  `&~` locals, updates `subst_and_rename_expr`, `rename_place`, and
  `rename_command`, and preserves `[E-Operands]` evaluation order for
  `Command::Exit` payload bindings in `lift_exits_in_body`.
- **Typed LLVM IR and C ABI backend (`v2/src/codegen.rs`, `[R1]`–`[R5]`).**
  - Lowers `&τ` and `&~τ` with zero runtime borrow tags (`ptr`, with
    `ptr noalias` on `&~` control parameters in `emit_body_unit`), emits
    `unreachable` for `⊥` and zero bounds-check traps (`[R2]`), and removes
    dead `require_clone` in `BuiltinOp::Get` so `@vn2_map_get_` stores `ptr`
    directly with no `@vn2_clone_` call.
  - Dereferences borrow-typed fields in `emit_place_ptr` (`PlaceStep::Field`),
    `emit_expr_ptr_if_place` (`Expr::Field`, including `extractvalue` for
    by-value `view struct` parameters in pure functions), `emit_read_operand`
    (`Type::Ref` guard), `emit_expr`, and `emit_printers`, while preserving
    `[E-Operands]` order in `emit_exprs_ordered` (lending `view struct`
    constructors, `Loop`, `Again`, `Leave`, `Exit`) and Pass 2
    `emit_operation_call`.
  - Orders `struct` declarations topologically in `emit_c_header`, formats
    pointer fields cleanly (`const struct vn2_vec *items;` /
    `struct vn2_vec *items;`), guards shared `vn2_string` / `vn2_vec` / `vn2_map`
    typedefs under `#ifndef VN2_RUNTIME_TYPES_DEFINED` so generated headers
    compose cleanly in a single C translation unit, forwards `&bool` origin
    pointers without dangling stack temporaries in `emit_control_c_wrapper`, and
    extends `emit_harness_value_into` (`heap_refs` + `Type::Ref`) and
    `emit_native_harness_llvm` for borrowed payloads and trace printing.
- **Conformance and paired benchmark (`v2/tests/backend_slice3.rs`).** Verifies
  Theorem 4 expansion + kernel-validated certificates + directive parity on both
  `tests/slice3_surface/*.rails` programs and a multi-control Slice 3 suite
  (`widest`, `pick_mut`, `halves`, `longest`, chained views, `clear`, and loop
  exit lifting); verifies zero-tag / zero-`oob` / zero-clone `@vn2_map_get_` IR
  plus composable dual-header `clang -fsyntax-only`; checks `-O0`/`-O2` 32/64-bit
  differential parity across orig/expanded `.rails`, `.core`, and `extern`
  borrowed `&string`/`&bool` payloads; and benchmarks `borrow_view_bench` (`4096`
  `u64` elements × `200` passes × `10` reps, checksum `4790574320`, Apple M2
  `arm64`, `Apple clang 21.0.0 -O3` vs. `rustc 1.97.1 -O3`): **24.440 ms** (v2)
  vs. **23.932 ms** (Rust) = **1.021×** (0.508 ms / 2.1% remaining gap from
  loop induction and `urem`/modulo lowering across `scale_tail` and
  `sum_window`; next experiment: inspect generated arm64 assembly and align
  unsigned `mod` constant strength-reduction). This is one synthetic kernel
  written inside the test, not the measurement of the phase 4 exit
  ([review](review.md), RB6).

### 17.1 Hosts that lend and write, in compiled code, 24 November 2026

RO6 and RO11 of the review are closed for compiled code, and RB13 is found
and closed with them. The native driver answered a borrow in a payload with
a value in a cell of its own, which is no place within an argument, and
wrote nothing behind an argument: `emit_native_harness_llvm` refused a run
whose host writes and `script::native_runs` left such runs out. The one
test of a borrowed payload gave values and compared compiled code with the
erased semantics alone. What changed, in `codegen.rs`:

- `emit_host_place` is the address of the place that a host names within an
  argument of its stub (`%p0`, `%p1`, …), along the steps of
  `oracle::lent_within`: a step from a place that holds a borrow goes
  through it (the fields of a view, then what its borrow refers to), and
  struct fields, variant fields, vector elements and map values and keys
  (by `@vn2_map_find_<mid>` on a key the stub writes and releases) follow.
- `emit_harness_value_into` takes `Refs`: `Slots` for the arguments of the
  entry (a slot of `main`), `Within(control)` for a host's payload (a place
  within an argument, and nothing else: the cell is gone, and a value where
  a borrow belongs stops the driver, as [E-Host] stops the run), and
  `Nothing` for a key and for a write. `Lent` and the globals `@h_lent_N`
  are gone.
- The stub of a host prints the event first, with the arguments as they
  were at the call; then it writes what the host leaves behind each
  argument lent exclusively (nothing behind a value of kind `must`), making
  the new value before it releases the old one, so that the two never share
  an address; then it makes the payload, and prints it.
- RB13: an argument `&bool` of an extern control was passed as a byte in a
  temporary that held a copy. The place itself is passed now, as for every
  other type behind a borrow: a `bool` is a byte that holds 0 or 1.

`tests/slice3/checked_host_places.core` (16 runs; the checker accepts every
control) has a host that writes behind a `bool` and one that lends it, a
value of a map by its key, a borrow through the borrow of a view, shared
and exclusive, two exclusive borrows of one payload, a view of two borrows,
a write that releases a vector and one after which the payload is made in
the new vector, two writes in one answer, and four hosts with `uses io`, so
their calls are events. `hosts_that_lend_from_and_write_behind_arguments_run_natively_ro6_ro11`
(`tests/backend_slice3.rs`) compiles the runs of the controls that the
checker accepts in that file, `host_borrows.core` and
`e_extern_writes.core`, 28 runs, at both widths of `usize` and at `-O0`
and `-O2`, and compares the end, the trace and the allocations with the
oracle and the erased semantics. Each of five mutants of the driver fails
it: the temporary of RB13, no release of the old value, a null pointer for
the place, the event printed after the write, and the payload made before
it. ASan and `leaks` by hand on the emitted code: 73 runs, no error and no
leak. The checker refuses `writes`, `splits` and `spans` of
`host_borrows.core` by [P5] (an index or a sum over what the call left
unknown) where no run is stuck, so those three run in compiled code in the
forms of the first file. No test reaches a step into a variant field or to
a map key in compiled code: a directive has no step for either (the seeded
host draws variant fields), and the generator of slice 3 is to.

## 18. Slice 4 Phase 2: Second Review of Task Rules, Instrumented/Erased Task Scheduler, and Rails Task Surface

Before coding Slice 4, the task-rule repairs named at Phase 1 acceptance
(`[TK3]`–`[TK6]`, `[E-Await]`, `[E-AwaitHost]`, `[E-Stop]`, `[N5]`, `[F5]`,
`[F6]` of [`core.md`](core.md); `[J3]`, `[I10]` of [`facts.md`](facts.md);
`[G3]` of [`surface.md`](surface.md)) received their second review and three
further specification repairs were folded in (`core.md` section 12):

1. **`[TK6]` `old(y)` freshness.** `d : Δ await next(x)` instantiates each
   alternative condition `φₐ` with a fresh logical name for each parameter and
   a separate fresh logical name for `old(y)` of each `&~` parameter `y`, so
   postconditions like `y = old(y) + 1` do not collapse to `u = u + 1` and
   falsely prove `⊥`.
2. **`[W11]` `await next(x)` in decisions only.** `await next(x)` is permitted
   only in a decision (`Δ`), never in `capture`, because `capture` records no
   `d.empty` atom to track `[TK2]` consumption of `x`.
3. **`[E-AwaitHost]` ordering and turn handoff + `[I10]` supervised `run`.**
   `[E-AwaitHost]` checks its precondition (`[E-Extern]`) and effect allowance
   (`[E-Effect]`) before taking the immediate `cancelled` shortcut and passes
   the turn (`ready`) when it does; `[I10]` in [`facts.md`](facts.md) excludes
   any `run` inside a named boundary supervised by a control from purity.

Slice 4 Phase 2 then implements tasks across core syntax, resolution, the
instrumented oracle, the erased interpreter, differential scheduling, and the
Rails surface:

- **Core syntax, parser, and well-formedness (`typed.rs`, `syntax.rs`,
  `text.rs`, `resolve.rs`).** Adds `async control`, `extern async control`,
  `tasks⟨f⟩` (`Kind::Must`, fault-releasable, non-obligation), `tasks⟨f⟩()`,
  `count(x)`, `spawn f(ō) into x`, `cancel x`, `await f(ō)`, `await next(x)`,
  `run f(ō)`, and `capture [await | run] f(ō)` (keeping `next`, `tasks`,
  `into`, and `count` contextual), enforcing `[W10]`–`[W12]`, `[TK1]`, and
  transitive `[I10]` purity (`Program::control_is_pure`).
- **Instrumented cooperative scheduler (`oracle.rs`, `host.rs`, `script.rs`).**
  Implements `TaskSet`, `TaskState`, `Task`, `TaskRun`, cross-task borrow
  resolution (`find_slot_ref`/`slot_mut`), `[E-Run]`, `[E-Turn]`, `[E-Await]`,
  `[E-AwaitHost]` (with precondition/effect checks before the `cancelled`
  shortcut and `on fault release` unwinding on cancellation/withdrawal),
  `[E-Spawn]`, `[E-Next]` (marking `x` moved on `empty`), `[E-Cancel]` (with
  root cancellation propagating through spawned members and nested `run`),
  `[E-Done]`, `[E-MemberFault]`, `[E-Stop]` (stopping activations and sibling
  task sets without running contingencies or asking fault permission, sticking
  in `X8 E-Stop` on non-fault-releasable open resources), `X5 E-Scope` on
  undrained non-empty task sets, and `[E-Effect]` across parent task
  allowances. Extends `Host` with non-breaking default scheduling methods
  (`pick_turn`, `pick_waiting`, `should_cancel_root`), `Scheduled<H>`, and
  `turns [...]` / `cancel_at N` options in `//! run`.
- **Erased task scheduler and Theorem 3 replay (`erased.rs`,
  `differential.rs`).** Implements `[R6]` in `erased.rs` with zero borrow tags,
  zero contract checks, and static history-bit availability formulas
  (`d.empty` marking `x` moved so `[R4]`/`[R5]`/`[R6]` unwind and stop live
  task sets with zero runtime moved flags), preserving exact step-count parity.
  `differential::Recording` records every turn choice, waiting-host completion,
  and root-cancellation decision and replays them identically via
  `Scheduled<Script>` into `erased::run`.
- **Rails surface, elaboration, and canonical formatter (`surface.rs`).**
  Implements `[G7b]` and `[U19]` (`async control`, `extern async control`,
  `tasks<f>`, `tasks()`, `x.count()`, `spawn f(ā) into x`, `cancel x`,
  `Δ await f(ā)`, `Δ await next x`, `Δ run f(ā)`, single-alternative
  `await f(ā)`/`run f(ā)`, `capture await/run`, `forward await/run`,
  `■ Δ await/run/await next`, `[G3]` `■ auto` inference across `await`/`run`,
  and idempotent `[G10]` canonical formatting).
- **Conformance suite (`tests/slice4/*.core`, `tests/slice4_surface/*.rails`,
  `tests/slice4.rs`).** Exercises every Slice 4 dynamic rule (`E-Run` through
  `E-Stop`), turn-schedule interleavings, cross-task shared and exclusive
  borrows plus `X4 B1`, `X5 E-Scope`, `X7 E-Extern` before cancel shortcut,
  `X8 E-Stop`, `X8 E-Unwind`, `X9 E-Effect`, `on fault release` cleanup on
  cancel and member-fault stop, all `[W10]`–`[W12]`/`[TK1]`/`[U19]` refusals,
  `[I10]` supervised-`run` impurity, `[G3]` `■ auto`, `[G10]` canonical
  formatting, and oracle-vs-erased differential parity.

That was the account of the draft (22 November). What the suite held then
was two files, and its test asserted no stuck state; the review counted the
oracle of slice 4 as not met.

### 18.1 The clause tests of the task rules, 24 November 2026

`v2/tests/slice4/` has a file for each rule of the tasks, each with the runs
that apply it and a run for each way of being stuck by it: `e_run.core`,
`e_turn.core`, `e_await.core`, `e_await_host.core`, `e_spawn_next.core`
([E-Spawn], [E-Next], [E-Done], `count`), `e_cancel.core`,
`e_member_fault.core`, `e_stop.core` and `e_exhaust.core`, beside the two
files of the draft. On 24 November these 11 files had 93 runs, 70 compared
with the erased semantics. `slice_four_core_conforms_and_matches_erased`
(`v2/tests/slice4.rs`) asks that each of the 11 rules be applied and that
each stuck run be stuck in the control and the state that `STUCK` lists (22
rows: X2 `E-Var` for a set used after `empty`, X4 `B1`, X5 `E-Scope`, X7
`E-Call`, `E-Extern` and `E-Spawn`, X8 `E-Stop` and `E-Unwind`, X9
`E-Effect`, X10 `E-Decide` for `await next` without `empty`), and every
stuck control of the suite is in the table. The test of the refusals has 23
programs ([W10], [W11], [W12], [TK1]).

What the rules of 24 November changed (core section 12), and what the files
found:

- **[E-Run] of an extern control (RT1).** The draft asked the host at once,
  as a plain call. A run of an `extern async control` is now a run whose
  root task has no activation and waits for the operation (`TaskState::
  WaitingHost` with an empty stack): the host completes it when no task is
  ready, or withdraws it when it cancels the root, and
  `Machine::finish_extern_root` ends the run and completes the caller's
  decision, in the oracle and in the erased semantics. A root cancellation
  that ends such a run gives the caller the turn (`step_scheduler`).
- **[E-MemberFault] (RT2).** The oracle withdrew the operation that the
  owner itself awaits already; `runs_owner_waits` holds it (the script has
  no answer for the operation, and the lease it was given is released once).
- **[E-Exhaust] (RT3).** `End::Exhausted` in both semantics, written
  `exhausted`; `Config::capacity` (directive `capacity N`) is the largest
  length and count, `usize_max` otherwise; `push`, an `insert` of a new key
  and `spawn` check it. No scope ends and nothing is released.
- **RO5 with tasks** (the review's probe
  `r6_repo_suite_other_schedule.core`). The erased semantics ended the
  scopes of a stopped task by the formulas of the statement at which it
  stood, which count the arguments of that statement as moved; a task that
  is ready stands before a statement it has not begun, so a lease that the
  next statement would give away was not released. `erased::Layout` has
  `before_at` now, the formulas before the arguments of each statement
  move, and `stop_activation` uses them for the top activation of a task
  that is ready. The same held where the fault of a member arrives at an
  owner that is ready (`trigger_unwind`, `before`). Both are runs of the
  suite that differed (`runs_stops_keeper` with the probe's schedule,
  `runs_owner_ready`).
- **Theorem 4 (RT4).** `expand.rs` expanded only plain decisions already;
  the test of the expansion of the suite
  (`slice_four_expansion_keeps_turns_and_runs_rt4`: every file, expanded, is
  well formed, and each run that ends gives its end and trace) found that it
  put the body of a synchronous control that runs an async one into the
  async control that called it, which [W10] refuses. It does not now, and
  the theorem leaves that case out.
- The directive `waiting [i, …]` chooses the operation the host completes
  when no task is ready.

Each change was broken and its test failed: a stop of a ready task by the
formulas of its next statement, and the arrival at a ready owner likewise
(one run each), the release of the owner's own withdrawn operation (two
runs), the capacity of `push` (one run, oracle against erased), and the
guard that keeps `run` out of an async control in the expansion (four
files). Before the change of [E-Run], `runs_finish` with `cancel_at 1`
ended in `host-failed`.

Limits of the instrumented profile: the host sets the flag of the root of
the innermost run only, where [E-Cancel] lets it set that of any root.
At this checkpoint the native harness omitted explicit turns, waiting order,
cancellation and capacity. Sections 18.4 to 18.22 record the subsequent
native comparisons, including replay of both scheduling choices.

### 18.2 The first task-checker checkpoint, 25 November 2026

`check.rs` checks the statements of the tasks by [TK1], [TK2] and [TK4] to
[TK7] of the core (section 7.8). The first checkpoint left task-set loans open.
Section 18.3 records their checks.

- **Counts.** `count(x)` is a measure ([A3]). The crate writes it with the
  symbol of `len` over the term of the set (`count_of`), so the kernel
  grants `0 ≤ count(x) ≤ usize.max` as it does for a length.
  - `x := tasks⟨f⟩()` binds a fresh term whose count is 0
    (`bind_empty_set`).
  - `spawn … into x`, and each alternative of the producer in `await
    next(x)`, rename the set with one member more or one fewer
    (`rename_set`, [I9]).
  - A loop renames a set that its body spawns into or awaits
    (`collect_modified_vars`).
  - On `empty` the set has no members, and it moves ([TK2]).
  - The payload of an alternative satisfies that alternative's condition,
    over fresh names for the member's arguments. `fresh_arguments` makes
    these names; [I12] uses it too.
- **Spawn, cancel and count.** `check_spawn` asks that the set be available
  and checks the operands as those of a call: the producer's precondition
  ([P3]) and its effects ([TK7]). A spawn does not fault. `cancel` reads the
  set, and `count(x)` asks for it ([O2]).
- **`await f` and `run f`.** These are checked as calls
  (`check_invocation`): facts, faults, effects, and what they write through
  `&~` parameters.
- **What every await asks.** An `await` asks [TK4] in `check_stop`: after
  the operands move, no name that is not fault-releasable is available, and
  what a boundary around the await has in its care is fault-releasable. It
  also asks [TK5] in `member_fault_histories`: where a set whose producer
  permits `faults` is available, the await may fault, and [F1] and [F2]
  apply.
- **What a stopped task can hold.** `check_held_operands` and
  `check_held_payloads` ask for fault-releasable types in four places:
  - the operands given by value to `await f` and to `spawn f`;
  - the operands given by value to a `run` of a cancellable extern control;
  - the payloads of a producer, at a spawn;
  - the payloads of an extern control, at an await.
- **Boundaries.** A lexical boundary asks that no set be available ([TK5]).
- **Loans.** The loan pass reads the operands of a spawn as those of a
  call. At this checkpoint the checker refused a spawn whose producer took
  a borrow or a view. Section 18.3 records the replacement.

The tests are in `v2/tests/checker_slice4.rs`.
`the_rule_files_of_the_tasks_are_rejected_exactly_where_a_run_is_stuck`
holds the checker against the 11 rule files of section 18.1, control by
control. The first checkpoint had these verdicts for its 160 controls:

- 18 are refused where a run is stuck, each by a clause that excludes the
  run's stuck state;
- 132 are accepted;
- two are refused by the stand-in (`ASKS_MORE`);
- eight form four pairs (`STUCK_BY_ANOTHER`) in which a run is stuck in a
  control that keeps its contract, because the other control broke a rule
  and is the one refused:
  - two members that hold a lock are stopped by the fault of a sibling;
  - a member uses an effect that its parent does not allow ([E-Effect]);
  - a parent writes a place while a member holds a borrow of it. The
    stand-in refused the spawn in this example.

The clause tests run each program in the oracle as well:

- [TK4]: four programs stuck and refused, one accepted, and one refused
  although every run ends (an awaited extern payload, RC32);
- [TK5]: a set at a boundary;
- [TK6]: counts, the condition of a payload, and a loop that renames the
  set;
- [L3]: the operands of a spawn, read as a call's;
- [TK7]: `run`.

At this checkpoint each of 18 mutations failed at least one test. The
mutations exercised these parts of the checker.

- the facts of a count;
- the renaming in a loop, at a spawn and at `await next`;
- the names at an await, the operands held and the payloads held;
- the faults of members, and the boundary;
- the count of `empty`, and the move of the set on `empty`;
- the read of the set by `count`;
- the effects, the precondition and the loans of a spawn;
- the stand-in;
- the operands of a run of a cancellable extern control;
- the set asked for by `await next`;
- the condition of a payload.

Sixteen controls of the rule files, one of them extern, got bounds, so that
a control whose runs all end can be proved:

- preconditions on `add`, `runs_add`, `waiter`, `sub_add` and its five
  callers, `bump`, `excl_pool` and `run_excl_pool`;
- the condition `⇐ v = n` on `echo`;
- bounds on the payloads of `host_work` and `worker`;
- an invariant on the loop of `two_workers`, written by cases on
  `count(pool)`: the core has no conversion between integer types, so the
  sum and the count cannot meet in one formula.

No run changed.

### 18.3 The loans of a task set, 25 November 2026

[TK3] makes a set a holder of every loan passed to one of its members.
The facts pass records the availability of sets after each statement.
The loan pass includes those histories when it checks a read, a write
or the end of the lender's scope. A fault can stop members without a
drain. A borrow or view received from a member holds the loans of the set
on its alternative, including after the owner takes the empty alternative.
The loop pass carries loans of outer sets into the next iteration. A
spawn made on an earlier inner iteration and an outer back edge can
have different inner decisions.

On the 160 controls of section 18.2 the verdicts are now 18 refused where
a run gets stuck, 134 accepted, and the same four pairs. The parent
`race_write` is refused by [L3] where it writes the borrowed vector.
The `shared_pool` example could overflow its unsigned accumulator on
inputs outside the original run. The fixture checks the sum before adding
and faults explicitly on overflow. The suite exercises the original sum
of 42, an exact sum of `u32.max` and an overflowing sum. The 11 core files
now have 95 runs, 72 compared with the erased semantics.

The command `cargo test --test checker_slice4` exercises the rule files
and the paired owner/member examples in the oracle and the checker.
Six deliberate mutations each broke a test. They removed the set holder at
spawn, liveness by availability, the loop-carried set loan, inheritance by
a payload, the exclusive update at spawn, or cumulative field updates.
A separate nested-loop test failed when the inner spawn and outer back edge
were treated as decisions of the same inner iteration.

### 18.4 Native run of a defined root, 25 November 2026

Under [E-Turn] a defined root has the only turn when its run starts.
If it can neither await nor spawn, no other task can run before it returns
or faults. A synchronous control it calls can start a nested run. Its
caller resumes when the inner root ends. The backend uses the defined
control's calling convention for this case, including its outcome slots
and fault unwinding. At this first checkpoint both emitters refused a module if a body
needed a task set, an await or a run of an extern control. Section 18.5
adds defined awaits. The diagnostic names the enclosing control
or boundary.

From `v2/`, run `cargo test --test backend_slice4`. The checker accepts
`tests/slice4/checked_run.core` as a whole. Its six directives give explicit
outcomes and traces. The test compares those oracle and erased runs with
compiled code at both widths of `usize`, at `-O0` and `-O2`. On the fault
path the root releases its lease before the caller releases its own.
On the nested path the three emits occur in order. Four vector inputs
account for the four allocations in each six-run batch. Each run ends with
zero live allocations. Before the change both tests stopped at the
unimplemented task-operation arm. No run here needs a schedule choice.
The scheduler and comparisons on generated task programs remain open (RB9).

### 18.5 A defined await gives up the turn, 25 November 2026

For a decision or capture on `await f`, the caller evaluates the operands
and binds them in a native activation. Its slots also hold the destinations
for the alternative payload and any fault. The ready task has a continuation
that enters `f` with this activation. The caller's stack keeps the activation
and borrowed places alive until the task returns. Entering a root at `run`,
and returning to its caller, give up no turn.

Modules that await a defined control declare the C host function
`uint64_t vn2_pick_turn(uint64_t ready_count)`. The host returns an index
among the ready tasks. A defined await in this checkpoint calls the host
with 1 before resuming the sole ready task. Section 18.6 adds choices among
members of a task set.

From `v2/`, run `cargo test --test backend_slice4`. The six directives in
`tests/slice4/checked_await.core` give 24 compiled comparisons with the
oracle and the erased interpreter across both widths and optimization levels.
The owned vectors account for both allocations per batch. The C-host test
also compares the complete sequence of turn offers and samples with each
interpreter independently. The two nested awaits offer one ready task each.
On four successive calls the host returns 0, 1, 2 and 2. The alternative that
skips both awaits makes one host call and receives 0. Omitting the host
selection or moving it after the continuation changes the transcript.

### 18.6 Native spawn and delivery of nonsuspending members, 25 November 2026

The single-set implementation used two queues. Section 18.12 shares the ready
queue across sets. A top-level `spawn` binds the arguments in an activation
in the owner's stack frame and appends it to the ready queue. At `await next`,
the C host receives the number of ready tasks. The owner is first when it can
receive a completed member or observe an empty set. The ready children follow
in spawn order. The index is taken modulo the offered count, as in the oracle.
A selected child runs to its exit and appends its activation, including the
tag and payload, to the done queue. The host chooses again. Selecting the owner
delivers the oldest completion. A done member contributes to `count` until
delivery. Selecting the owner on an empty set consumes the set.

This checkpoint covers one set with spawn sites in the owner's top-level
body. Each site runs at most once per invocation. Section 18.11 covers
spawns inside loops.
Decisions on `await next` can repeat in a loop. Section 18.6 covers producers
that finish in one turn. Section 18.7 extends this to defined awaits. A
producer at that checkpoint took and returned owned or copy values and let no fault escape. Sections 18.13 and 18.14 add borrowed inputs and results.
Section 18.8 covers defined awaits in the owner. Host waits, cancellation,
faulting calls and fault boundaries in an owner still give diagnostics. A synchronous call that starts a nested run uses a
separate invocation. The scripted native host consumes one `turns` choice
at each offer and chooses the first ready task after the choices run out.

In `tests/slice4/checked_spawn.core`, changing the first choice reverses two
pairs of emits. A second owner moves a vector to one child and receives it
under different completion orders. A third selects the middle of three ready
children, then appends another after a delivery. The commands to reproduce
the comparisons are `vn2 test tests/slice4/checked_spawn.core` and
`cargo test --test backend_slice4`. The latter tests both widths of `usize`
at `-O0` and `-O2`, including allocation accounting.

### 18.7 A member awaits with ready siblings, 25 November 2026

A spawned member can await a defined control that finishes its work in the
same turn. At each executed await the member binds its operands and result
destinations in its frame, saves the point where execution will resume, and
returns to the scheduler. It keeps its original position among the ready
members. The host can select a sibling, or the owner if a completed member
is waiting for delivery. When the host selects the suspended member again,
it enters the awaited callee. Its alternative and payload return to the
decision or capture in the member, which continues on the same turn.

The owner keeps the member's locals, history bits and native temporary
slots in its activation, including any place lent to the awaited callee.
They survive another member's turn and a return from `await next` to the
owner. Only first entry initializes the slots. A loop can use the same
resume point on successive iterations. A call of the producer as a root
uses the ordinary defined-await entry.

Run `cargo test --test backend_slice4` from `v2/`. The six directives in
`tests/slice4/checked_member_await.core` compare event order, returned
vectors and local writes across the two interpreters and compiled code.
A C host separately links the emitted module and records the number of ready
tasks at every turn of `rounds(2, 1)`. Its eight offers are 2, 2, 2, 2,
1, 1, 1, 1. Its three emits are q, p, p. Both interpreters produce the
same offers, emits and final result. A member awaiting an extern control
or a callee with its own set still receives a diagnostic. Section 18.10
covers a defined callee that awaits again.

### 18.8 A set owner awaits with ready children, 25 November 2026

At a defined await the owner binds the operands and gives up its turn. The
host sees the owner first, followed by ready members in spawn order. A member
can yield, or finish and leave its result queued. When the host selects the
owner, it enters the awaited callee. Results stay queued and counted until
the owner receives them through `await next`. A defined await before the set
is created, while it is empty, or after it is consumed offers one ready task.

This checkpoint covers a defined callee that finishes on that turn without
a fault or termination. Section 18.9 extends it to nested awaits.
Run `cargo test --test backend_slice4` from `v2/`. In `runs_parent` from
`tests/slice4/e_await.core`, both interpreters and a separately linked C host
observe ready counts of 2, 1, 1, 1. The default schedule emits parent then
child. Choosing index 1 on the first offer emits child then parent.
`tests/slice4/checked_owner_await.core` also exercises two suspended children,
a captured vector result, delivery in completion order and a borrow of an
owner local across an await.

### 18.9 Nested defined awaits in the set owner, 26 November 2026

Each defined await binds its operands and gives the host a turn choice before
the callee starts. Each awaited activation inherits its owner’s ready children.
At the next await, the host can select one of those children. Result
slots and borrowed locals stay live during the child's turn. A separate `run`
starts a fresh root. The outer children become eligible again when execution
returns to the outer run and reaches another await.

The internal async entry takes a pointer to the owner’s scheduler. Each set
records its producer's resume function. A public C entry and a fresh run
start without inherited children. At this checkpoint, targets on the owner's await chain had to be defined,
have no set of their own and neither fault nor terminate. Section 18.10
extends nested suspension to a spawned member. Section 18.15 covers sets
created on the owner's await chain.

From `v2/`, run `vn2 test tests/slice4/checked_nested_owner_await.core`
and `cargo test --test backend_slice4`. The fixture gives the child the
first, second or third turn choice. A separately linked C host requests
indices 0, 1, 0, 1 in `example`. The second request sees only the root of
the nested run. The fourth sees the outer child, which runs before the
leaf. Both interpreters and the C host see the leaf write 5 through the
borrow of the local in `middle`.

### 18.10 Nested defined awaits in a spawned member, 26 November 2026

When a member awaits a defined control, it binds the operands and result
destinations before it yields. If the callee reaches another defined
await, the same member gives up the turn again. The host can select a
sibling while the caller and callee are both suspended. When the callee
returns, its caller continues on that turn.

The scheduler keeps one queue entry for the member. Each active awaited
callee whose body can suspend has its own resume index and local slots.
The caller allocates this frame on entry to the await and frees it when
the callee returns. Bound arguments and result destinations stay in the
caller. A borrow into a suspended activation therefore still names the
same place when the host selects the member again. A callee that finishes
in one turn uses the existing bound arguments without a heap frame.

From `v2/`, run `vn2 test tests/slice4/checked_nested_member_await.core`
and `cargo test --test backend_slice4`. Five runs exercise both delivery
orders, two members suspended in the same callees, an ordinary root call
and a recursive member that resumes three callers at the same await site.
The counted native batch makes 19 allocations, eight vectors and eleven
callee frames, and releases each. A separately linked C host selects the
sibling on turn 4. The owner receives its result on turn 5. On turn 6 the
leaf writes through the borrow of the local in `middle`.

### 18.11 Repeated spawn sites, 26 November 2026

A loop can spawn several outstanding members of one set at the same site.
Each visit binds its arguments in a distinct member frame. A member keeps
its frame while ready, suspended or waiting for delivery. At `await next`
the owner moves the selected payload out before it can spawn again.

Top-level sites keep their stack frames. Loop sites draw from the heap.
A set keeps at most one delivered heap frame for the next loop spawn,
which resets its resume index and binds new arguments. Delivering another
heap frame frees the previous spare. Receiving `empty` frees the last spare.
A spawn traps if increasing the count would exceed the target's
`usize.max`. Native reporting of the `exhausted` end and scripted capacity
limits remain open.

From `v2/`, run `vn2 test tests/slice4/checked_repeated_spawn.core` and
`cargo test --test backend_slice4 repeated_spawn`. The six directives
cover zero iterations, mixed stack and heap frames, several completions queued
before delivery, and a suspended member overtaken by its sibling.
In `alternating(4)` four visits to one site use one member allocation.
Across all six runs the counted batch makes 29 allocations and releases
each. A separate test lowers the emitted count limit to four and three.
The fourth spawn fits at four and reaches the trap at three. Both
interpreters run the same program at both limits.

### 18.12 Scheduling across sets in one owner, 26 November 2026

All ready members of the owner enter one queue in spawn order. A yielding
member retains its position. Each member carries its originating set, which
supplies the producer entry and receives the completed frame. Each set keeps
its own completion queue, undelivered count and spare frame.

At a defined await the host can select the owner or any ready member. At
`await next(s)`, the owner becomes eligible when `s` is empty or has a
completion. A different set's members can run and finish while the owner
waits. Delivery takes the oldest completion of `s`. Consuming an empty set
leaves the members of other sets eligible, including through a nested
defined await. A fresh `run` still starts with its own root.

From `v2/`, run `vn2 test tests/slice4/checked_multiple_sets.core` and
`cargo test --test backend_slice4 multiple_sets`. In `interleaved` two
packets return vectors and a stamp returns the host's sampled turn. When
both packets finish before the stamp, the C host sees the owner first
become eligible after the stamp finishes on turn 4. When the stamp
finishes first, the host can still select either packet at the await that
consumes the empty stamp set. In `iterations(3)` the owner consumes and
recreates a second set of the same producer three times before receiving
the outer value of 99.

### 18.13 Borrowed spawn inputs, 26 November 2026

A spawned member stores the address of each borrowed place in its frame.
A view argument carries the addresses of its borrowed fields. A member can
forward those borrows to a defined callee at an await. The checker holds the
loans in the set until the owner consumes it on the empty arm ([TK3]).

From `v2/`, run `vn2 test tests/slice4/checked_borrowed_spawn.core` and
`cargo test --test backend_slice4 borrowed_spawn_inputs`. In `pair`, each
member borrows two different fields of the owner's record. Its callee reads
the destination's old value and writes the source value through the exclusive
borrow. The owner observes both writes after draining the set. The second
schedule delivers the second member first. The other two runs pass borrows
in a view to a nonsuspending member and forward the same shared borrow to
two outstanding loop members. The four runs allocate two loop frames per
batch and leave no allocations live at any exit.

The paired checker test
`a_task_set_holds_shared_and_exclusive_loans_until_drained_tk3` exercises
the owner writing a shared lender or reading an exclusive lender. Each
conflict is rejected and gets stuck in the oracle. Moving that access
after the drain is accepted and the oracle reaches the owner's exit.

### 18.14 Borrowed task results, 26 November 2026

At `await next`, the selected arm loads the result from the completed
member's frame into the owner's payload slot. For a shared or exclusive
borrow, the value it loads is the address the member returned. A view
carries the addresses of its fields in the same way. The owner can keep
the payload through another spawn that reuses the member frame and through
the empty arm that frees it. Under [TK3] the payload inherits the loans
held by its set and continues to hold them while it is live.

From `v2/`, run `vn2 test tests/slice4/checked_borrowed_result.core` and
`cargo test --test backend_slice4 borrowed_results_keep`. In `order`, two
suspended members return different fields of the same owner record. Two
schedules deliver the values in opposite orders. In `recycle`, two loop
spawns use one heap frame. After draining the set the owner reads 79
through the first reference and 31 through the second. In `edit`, one set
delivers a shared reference. Another delivers either an exclusive reference
or a view containing shared and exclusive fields. Writing through each
alternative after draining both sets changes the selected owner field.

The checker test `await_next_payload_holds_the_loan_after_the_set_is_consumed_tk3`
pairs a write to a shared lender and a read of an exclusive lender with
the same accesses to a different local. While the payload is still used,
each conflict is rejected and the oracle gets stuck. Each access to the
different local is accepted and the oracle reaches the owner's exit.

### 18.15 Task sets in an awaited callee, 26 November 2026

A defined callee on the root task's await chain can create and drain its
own sets. The first activation that owns a set supplies storage for the run's
ready queue. Awaited activations use that queue, including through a callee
that owns no set. Each set keeps its completion queue. At an inner
`await next`, an outer member can run, but its completion goes back to its
own set. A fresh `run` starts its own queue.

From `v2/`, run `vn2 test tests/slice4/checked_awaited_set.core` and
`cargo test --test backend_slice4 awaited_set_owners`. In `outer(false)`
the host sees three choices at the await inside `inner`: the root, the
outer packet and the inner packet. At the following `await next` only
the two packets are eligible. Selecting the outer packet leaves one ready
task, the inner packet. Selecting the inner packet first gives the root
a turn while the outer packet is still ready. In both schedules the two
callers receive their own vectors. `outer(true)` enters the same inner
control through a fresh run. In `collect(2)` three recursive activations
drain distinct sets of the same producer and return `[0, 1, 2]`.

### 18.16 A spawned member waits for its children, 26 November 2026

A nonfaulting spawned member can own sets. At `await next(s)` it saves
where to resume and gives up its turn. If `s` is empty or has a completion,
the member stays eligible. Otherwise the set records the member waiting
for it. The scheduler counts eligible members and skips blocked ones when
applying the host's index in spawn order. The first completion in `s` clears
its waiter and makes the member eligible in its original position. Delivery
takes place on the parent's selected turn, in completion order.

A child spawned once by a member can use space in that member's frame when
the child owns no sets. A repeated spawn takes separate storage. So does
a member's child if the child owns sets. That keeps recursive frame layouts finite.
Each set can reuse one delivered heap frame and frees it on the empty arm.

From `v2/`, run `vn2 test tests/slice4/checked_member_set.core` and
`cargo test --test backend_slice4 member_owned_sets`. The parent in
`owner` waits for the two packets in `wanted`. A peer and a side packet can
finish while it waits. One schedule delivers `[22]` then `[44]`. Another
finishes both wanted packets before the parent runs again, delivers them
in the opposite order, and wakes the parent once. In each run the side set
delivers `[70]`. The linked C host checks every ready count and sampled
turn. In `twins`, two recursive producers return paths of different lengths
in either completion order. In `borrow_after_empty` the member yields on an
empty set and returns a reference to its owner's local.

### 18.17 Task sets in a callee awaited by a member, 26 November 2026

A defined await extends the same task. The callee keeps its own resume point,
locals and sets. When it waits for a child, the scheduler parks the spawned
member to which that activation belongs. A completion in the requested set
wakes that member. On its selected turn it resumes at the innermost pending
await. When the callee returns, the caller continues on that turn.

From `v2/`, run `vn2 test tests/slice4/checked_nested_member_set.core` and
`cargo test --test backend_slice4 nested_member_sets`. In `pair`, two workers
wait in separate invocations of `collect`, whose only suspension points are
`await next`. At the fifth offer both workers are blocked and their two
children are ready. Choosing the second child delivers `[22]` before `[11]`.
Choosing the first reverses the order. The linked C host checks every offer
and the turn on which each worker continues after its captured await.

In `recursive(3)` three invocations of `descend` each keep a child and a set
across a recursive await. The deepest activation drains an empty set. Two
schedules return `[1, 2, 3]`, including one in which each child finishes
before the deeper call returns.

### 18.18 A defined root waits for the host, 26 November 2026

A root alone in its run can await a noncancellable, nonfaulting extern async
control. The operands and the caller's output slots are bound before the
request starts. While the root waits, its run has one pending operation. The
host selects that operation, completes it, and chooses the ready root for its
next turn ([E-AwaitHost], [E-Turn]). A later await can use the first result.
If a synchronous caller starts a fresh run, tasks in the outer run stay
suspended while that root waits.

For `await fetch(...)`, the generated C header declares
`struct vn2_wait_fetch`. Its fields hold the host's opaque `host_state`
(initially null), the typed inputs (`in_key`, for example) and result-slot
pointers in alternative and field order. The request lives through completion
and belongs to the caller. The host can keep its operation handle in
`host_state`. By-value operands transfer to the host once. Borrowed operands
remain valid for the operation and returned loans name their declared origins.

1. `vn2_start_fetch(request)` starts the operation on the bound inputs.
2. With no ready task, `vn2_pick_waiting(states, count)` receives the host
   state values of the pending operations. It may wait until a completion is
   available. In this subset the sole operation has index zero for every
   choice modulo `count`.
3. `vn2_complete_fetch(request)` receives the same request, fills the
   selected alternative's result slots, releases any host-owned operation
   state, and returns the alternative tag. A C boolean payload uses one byte.
4. `vn2_pick_turn(1)` offers the ready root. Execution continues in the
   selected arm or with the captured outcome.

Run `vn2 test tests/slice4/checked_host_wait.core` and
`cargo test --test backend_slice4 root_host_wait` from `v2/`. The fixture
exercises both outcomes, a unit result, an owned vector, a returned exclusive
loan, and an inner run with an outer member ready. A linked C host checks
each waiting and ready offer, request identity and bound operands. It supplies
the byte 2 for true in both a capture and a decision. The scripted native
host uses the only pending operation and consumes its answer at completion.

### 18.19 A direct run of a host operation, 26 November 2026

In `run fetch(...)`, the host operation itself is the root of the fresh run
([E-Run]). The caller binds inputs and result slots and starts the same
typed request described in section 18.18. The host selects the sole pending
operation and completes it. That ends the run. The caller immediately receives
the chosen alternative and its fields, in a decision or a capture. A module
using only direct host runs needs `vn2_pick_waiting` and can link without
`vn2_pick_turn`.

Tasks ready in an enclosing run keep their place while the inner run executes.
In `checked_host_run.core`, two successive calls to `fetch` finish before the
host is offered either outer member. The caller receives 37. The first scripted
turn still determines whether the caller receives member 11 or member 22 first.

Run `vn2 test tests/slice4/checked_host_run.core` and
`cargo test --test backend_slice4 direct_host_runs` from `v2/`. The fixture
also transfers an owned vector and returns a resource whose type has no
fault release. The caller consumes that resource once. A linked C host checks
the order of waiting, completion and ready offers, and writes byte 2 for true
to the boolean result slot. The native subset here covers noncancellable,
nonfaulting host operations.

### 18.20 A task-set owner awaits the host, 27 November 2026

When the root awaits a noncancellable, nonfaulting host operation, the host
starts the bound request immediately ([E-AwaitHost]). Until it completes,
the ready choices contain only eligible members of that run ([E-Turn]).
A member can yield, spawn a child, wait for it and wake on its completion.
The scheduler checks the ready count after every turn. Once that count is
zero, `vn2_pick_waiting` sees the sole pending operation in this example. The host completes
it, then `vn2_pick_turn(1)` offers the root its turn. Finished members stay
in their sets until their owner takes their results.

Run `vn2 test tests/slice4/checked_owner_host_wait.core` and
`cargo test --test backend_slice4 owner_host_wait` from `v2/`. In
`collect`, the C host checks that `fetch` starts before the first ready
offer. Selecting the first eligible member each time gives ready counts of
2, 2, 1 and 1 before the host selects the completion. The root receives 37
and finds two results in its set. Another scripted order delivers member 22
before member 11.

In `inherited`, the await is in `relay`, which has no set of its own.
It uses the scheduler of the owner that awaited it. A member spawns a child
that calls `ping(55)`. The child wakes its parent, which drains the set and
finishes. Both interpreters and compiled code record `ping` before the host
completion of `fetch(8, false)`.

### 18.21 A spawned member waits for the host, 27 November 2026

A member that awaits a noncancellable, nonfaulting extern starts the bound
request and gives up its turn ([E-AwaitHost]). Its activation retains the
request, operands and result slots. Once the run has no ready task, the
host sees the pending root first, if any, then waiting members in spawn
order ([E-Turn]). The host selects an index modulo the number of operations
offered. Completion fills the selected activation's slots and makes its
task ready. The member can await again before it exits. An owner blocked
on that set can take the member's result only after the exit ([E-Next]).

Run `vn2 test tests/slice4/checked_member_host_wait.core` and
`cargo test --test backend_slice4 member_host_wait` from `v2/`.
In `owner`, the member resumes between two requests and its owner eventually
receives 37. In `nested`, a callee in the member transfers an owned vector
to the host and returns its replacement. In `overlap`, the root and member
wait on different controls. The scripted host chooses the first pending
control matching the next answer, just as the interpreter does.

In `pair`, two members wait for the same control. A linked C host starts
member 22 first, receives the handles for 11 and 22 in spawn order, and
chooses index 3 modulo 2. It completes 22, offers the resumed member and
then its owner a turn, and finally completes 11. A single candidate fits
on the stack. For overlapping waits, the scheduler allocates temporary
arrays for the host handles and corresponding members and releases them
before calling the selected completion.

### 18.22 Replaying choices among pending host operations, 27 November 2026

A native run keeps separate positions in its `turns` and `waiting` lists.
When the scheduler offers pending operations, the scripted host consumes
one waiting index, even for a single operation. The scheduler reduces the
index modulo the number offered. When the list runs out, the scripted
host selects the first pending operation whose control matches the next
answer, or the first operation if there is no match. An explicit selection
takes precedence even if the next answer then fails. Both lists start
afresh at each run in a batch.

From `v2/`, run `vn2 test tests/slice4/e_turn.core
tests/slice4/checked_waiting_choices.core` and
`cargo test --test backend_slice4 waiting_choices`. The seventh turn
directive completes two reads in the specified order. In the new fixture,
a lone operation consumes the first item of `waiting [0, 5]`. The next
offer holds the root's stamp and the reads from members 11 and 22. Index 5
selects member 22. The next scripted answer selects member 11, ahead of
the pending stamp. A linked C host checks the identity and order of the
handles on all four offers and returns the same trace and payload. A
separate test selects the stamp when the answer belongs to a read and
checks the three events recorded before the host failure.

### 18.23 Cancellation at a host await in a single root, 27 November 2026

In a module with a cancellable host await, the native scheduler asks
`vn2_should_cancel_root(turn)` whether the host requests cancellation of
the innermost root. Turns start at one and count both ready-task and
pending-host selections. A nonzero answer sets the flag. Once it is set,
turns continue to count and the host receives no further cancellation
queries for that root. A nested language run inherits the flag and shares
the count. Its caller regains its own flag at return. A fresh C entry
starts its own count and flag, including when called from a host callback.
The native test harness accepts `cancel_at` on the same terms as the oracle.

For a nonfaulting, cancellable await in a defined root running alone,
the typed inputs and result slots are bound before testing the flag.
A flag already set releases the by-value arguments under [E-Unwind]. The
root receives `cancelled` and gives up its turn. The host sees no request.
Otherwise `vn2_start_hold(request)` can retain its handle in `host_state`.
Until completion, the runtime owns the by-value arguments. The host keeps
the input and result-slot bindings intact. If the next scheduling turn
sets the flag, `vn2_withdraw_hold(request)` detaches that same handle
before the runtime releases the arguments. Withdrawal produces no host
event. The root is ready for selection on that turn. A normal completion
transfers the by-value arguments to the host and delivers the selected
alternative, including when the host itself selects `cancelled`.

From `v2/`, run `vn2 test tests/slice4/checked_root_cancel.core` and
`cargo test --test backend_slice4 root_cancel`. The root lends an exclusive
cell and gives the operation a lease and a vector. Cancellation leaves
the cell at 7 and releases the lease. A completion writes 9 to the cell
and returns 37. A linked C host checks the callbacks and the ready turn
on both paths. It also reenters the module and makes a one-shot request
inside a nested run. Three directives count earlier member and host turns
before starting an independent root. At this checkpoint the backend still
diagnosed a cancellable await in a task-set owner or member and a direct
run of a cancellable extern.

### 18.24 Direct runs of cancellable host operations, 27 November 2026

The root of `run finish(...)` has no activation ([E-Run]). Once the
operands are bound, an inherited cancellation releases the by-value
arguments and returns `cancelled` immediately. Otherwise the host starts
the request. On the next scheduling turn, cancellation withdraws the
bound request before its arguments are released. If the host completes
the operation instead, it consumes the by-value inputs and supplies the
alternative, writes and payload. All three paths return to the caller in
its current turn. Other ready tasks of the caller's run wait until it
yields. The inner run's cancellation flag ends with that run.

From `v2/`, run `vn2 test tests/slice4/checked_cancel_run.core` and
`cargo test --test backend_slice4 cancel_run`. The fixture puts a
`cancelled` tag first in the contract. The completion that selects it
writes 13 through an exclusive borrow and produces a host event. A
withdrawal leaves the cell at 7 and produces the lease-release event.
The C test requests cancellation once, so the second of two direct
runs can finish normally before a ready sibling runs. It also exercises
an await of the same control: completion there offers the root a ready
turn. The LLVM module and C header for the direct-only program have no
reference to `vn2_pick_turn`.

### 18.25 Cancellable host awaits in a set owner, 27 November 2026

At the start of each scheduling turn, the native scheduler polls for
root cancellation before choosing a ready task or a pending host request
([E-Turn], [E-Cancel]). If the root has an outstanding cancellable await,
the host withdraws that request and the runtime releases the arguments
given by value. The owner joins its ready children on that same turn,
with the owner first and the children in spawn order. A child waiting on
a noncancellable operation keeps its request. A callee awaited by the
owner shares this scheduler.

If the root was already cancelled when it reached the await, it releases
its arguments before yielding. If the host completed the operation on an
earlier turn, its writes and selected alternative survive a later
cancellation. In each case the root resumes only when the host selects it.

From `v2/`, run `vn2 test tests/slice4/checked_owner_cancel.core` and
`cargo test --test backend_slice4 owner_cancel`. The linked C host checks
the bound lease, vector and exclusive borrow at withdrawal. It picks
each of the two ready tasks first in separate runs. When a second request
is pending, it checks the handles offered and which operation completes.
A fresh run after the owner checks the next turn number.

### 18.26 Root cancellation of a spawned member’s host await, 28 November 2026

A member that reaches a cancellable host await after root cancellation
releases its by-value operands, records the `cancelled` alternative and
gives up its turn. If the request was already pending, cancellation first
withdraws it using the original bound request. The root’s own request is
withdrawn first, then the members’ requests in spawn order, including
requests bound in awaited callees. Each withdrawal releases that request’s
operands before the next withdrawal. Noncancellable requests stay pending.

The ready choice on the cancellation turn includes every member just
woken. A member can finish before an older sibling even when its request
was withdrawn second. An owner at `await next` can take the member’s
result once the member exits. If the root completed its own host operation
on the preceding turn, it competes with any newly ready members.

From `v2/`, run `vn2 test tests/slice4/checked_member_cancel.core` and
`cargo test --test backend_slice4 member_cancel`. The linked C host checks
the request addresses, leases, vectors and exclusive borrows. It checks
the full ready counts and which handles the host is offered, including
when a noncancellable request belongs to a sibling. The rule-file test in
section 18.27 exercises a grandchild while its parent awaits its result.

### 18.27 Explicit cancellation of a task set, 28 November 2026

`cancel pool` marks the current members. Their descendants inherit the flag,
including a child that a cancelled parent spawns later. A later spawn into
`pool` itself takes the flag of the owning task. Completed members keep their
results until the owner collects them.

The native scheduler keeps unfinished tasks in spawn order. Each set points
to its owning member's cancellation flag, so visiting a parent before its
children propagates an explicit cancellation in one walk. A second walk
withdraws affected cancellable host requests and releases their by-value
arguments in the same order. Both walks finish in the issuing task's turn.
A subsequent choice offers the woken tasks in their original positions.
Other sets retain their requests for completion or a later cancellation.

From `v2/`, run `vn2 test tests/slice4/checked_set_cancel.core tests/slice4/e_cancel.core`
and `cargo test --test backend_slice4 set_cancel`. The linked C host checks
the bound request at each withdrawal, release before the owner's next host
call, a sibling's later completion or withdrawal, and preservation of a result
already delivered by the host. The Rust tests also run the Rails lease example
and compare a nested run started by a cancelled member.

### 18.28 Direct runs of faulting host operations, 28 November 2026

In a host script, `send -> fault "lost" ~cell <- 12` supplies a fault
message and an exclusive write. The event records the arguments at issue
and the message. A direct `run` resumes its caller in the same turn.
The caller's own live resources unwind before its contingency runs.
A host that completes a call owns the arguments taken by value. When
the host withdraws a pending request, the runtime releases those arguments.

At the C interface, the completion callback fills the bound `out_fault`
string and returns `VN2_FAULT`. An owned string transfers to the boundary
or to the caller receiving an escaping fault. In the linked host test
the message uses heap storage. A caller that receives it frees the buffer.

From `v2/`, run `vn2 test tests/slice4/{checked_host_fault_run,host_fault_rules}.core`
and `cargo test --test backend_slice4 host_fault_run`. The C host checks
the request identity, the transferred lease and vector, the preserved
caller result slot on a fault, and the order of release and recovery.
`cargo test --test checker_slice4 a_host_fault` checks permission at the
run site. `cargo test --test slice4 an_awaited_host_fault` checks both
interpreters select the waiting task before it unwinds at an await.
Section 18.29 covers native delivery in a root running alone.

### 18.29 A single root awaiting a faulting host operation, 28 November 2026

A host can deliver a fault to a defined root waiting at `await`, directly
or inside an awaited callee. When `vn2_complete_*` returns `VN2_FAULT`,
the root becomes ready with its fault message. The host selects the root
with `vn2_pick_turn(1)`. Only then does the callee release the resources
it still owns and pass the message to its boundary or caller.

Cancellation before issue releases the inputs. Cancellation while
the request is pending withdraws it and releases those inputs. If the
host already delivered a fault, cancellation on the next ready turn
preserves both the message and the host’s writes.

From `v2/`, run `vn2 test tests/slice4/checked_host_fault_await.core` and
`cargo test --test backend_slice4 host_fault_await`. The linked C host
checks the bound request and the values visible at the ready callback,
including the lease awaiting release. A second host checks the callback
sequence for a noncancellable await, including a program that also declares
an independent task set.

### 18.30 A host fault with completed task-set members, 28 November 2026

A host completion becomes eligible once the run has no ready task. A child
whose spawned descendants and awaited controls never park at the host must
therefore have finished. Its result stays in its set until the owner takes
it. A fault that unwinds the set releases the selected alternative's fields
and the set's retained member frames. A vector already delivered to the
owner follows ordinary scope cleanup.

The first native checkpoint for this case admitted undelivered results
with no obligations. Section 18.31 extends it to result resources and parked members. A lexical boundary can handle the fault and retry. If a defined
callee awaits the host, the fault can also propagate through its callers,
provided every possible escaping fault on that path comes from a host await.
The linked host observes the children completing, its own write to a borrowed
cell, the root's ready turn and then the release of the owner's lease.

From the v2 directory, run the following commands.

```sh
vn2 check tests/slice4/checked_owner_fault*.core
vn2 test tests/slice4/checked_owner_fault*.core
cargo test --test backend_slice4
```

### 18.31 Spawn-order stop and direct parked requests, 28 November 2026

On fault, a set stops each remaining member in spawn order. Normal delivery
uses the order in which the results became available. Delivering a result
removes that member from the set. A heap frame reused for another spawn
joins at the end. The checked reverse-completion and frame-reuse fixtures
distinguish these orders by their release events.

A member can be stopped while parked in a direct host await. The qualified
producer has no lexical boundary or child set, and all its awaits are direct
noncancellable host operations that return normally. Section 18.32 extends this to cancellable host operations. Synchronous calls and
loops are allowed. Completed siblings release their payloads. A parked
sibling's host first relinquishes the request. The runtime then releases
the bound by-value inputs, followed by the member's live lexical scopes.
A caller's independent set keeps its parked members when an inner owner
recovers from its fault.

For a host operation on this stop path the generated C header declares
a withdrawal callback even if the operation has no cancellation alternative.
Implement the callback under the name and signature in the header. Relinquish
the bound request there, with its buffers and by-value inputs still valid.
The runtime releases those inputs when the callback returns. A completed
request has already transferred its inputs to the host.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_stop*.core
vn2 test tests/slice4/checked_stop*.core
cargo test --test backend_slice4
```

### 18.32 Cancellation at the ready turn before owner stop, 29 November 2026

When the host returns a fault to an owner, the scheduler offers the ready
owner before it unwinds. Cancellation on this turn withdraws each affected
pending request and releases its by-value inputs before the host chooses
a ready task. A child selected first executes its cancelled arm. It can
finish or reach another await. A subsequent cancellable await observes the
flag before issue and releases its own inputs. Each await gives up the turn.

Selecting the owner stops its remaining children in spawn order. For each
unfinished child, the current resume point determines which scopes to
unwind. A parked request still needs withdrawal. After cancellation the stop releases the
remaining live values in the child's activation. The host receives one withdrawal per issued
request withdrawn, including when the owner stops the child on the same
turn that cancellation woke it. A recovered owner's caller keeps the ready
and parked members of its own sets.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_stop_cancel*.core
vn2 test tests/slice4/checked_stop_cancel*.core
cargo test --test backend_slice4
```

### 18.33 Stopping a child inside a defined await, 29 November 2026

When an owner receives a host fault, a child may be several defined calls
deep at a host await. Stop follows the same saved activations the child
would use to resume. At the leaf, it withdraws an outstanding request and
releases its by-value inputs. If cancellation already withdrew the request,
those inputs have already been released. Stop then unwinds the live scopes
of each activation from the leaf out to the member. Each recursive invocation
owns its own locals. Completed siblings retain their place in spawn order.

A defined await binds its parameters before giving up the turn. If the
owner stops the child at that point, the callee releases its owned parameters
in reverse declaration order. Its borrowed parameters still refer to the
caller's places. Its first statement runs only if the child gets another
turn before stop.

The qualified chain can contain loops, recursion and multiple host waits.
The awaited hosts are nonfaulting. Section 18.34 extends stop to lexical boundaries inside the
chain. Child sets still need their own stop cases. The generated C withdrawal
callback has the same contract at every depth.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_stop_nested*.core
vn2 test tests/slice4/checked_stop_nested*.core
cargo test --test backend_slice4
```

### 18.34 Stopping protected work, 29 November 2026

When a task owner faults while a child is inside a lexical boundary, the
runtime withdraws any outstanding host request and releases its by-value
inputs. As stop unwinds the child, it first releases the live locals of each
boundary's protected work, then the values held for its contingency. An outer
boundary retains its captures until its own work has ended. Stop runs no
contingency. A fault raised by the child itself transfers its captures and
message to the nearest contingency, which may recover or escalate.

Cancellation can withdraw a callee's request and give the child a ready
turn before the owner unwinds. If the owner runs first, stop releases the
capture in the caller. If the child runs first and raises its own fault, its
contingency can retire that same resource. The linked C host checks both
schedules and the lifetimes of the bound request and its arguments.

The cases of 29 November cover multiple nested boundaries with at most one
obligation-bearing capture per boundary. Since 30 November the native backend
also releases two distinct resource captures in the order written. Swapping
their places in the list swaps the release events in a stop. A contingency
that runs can consume them in the order of its own statements.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_stop_boundary*.core
vn2 test tests/slice4/checked_stop_boundary*.core
cargo test --test backend_slice4
```

### 18.35 Written capture order on stop, 30 November 2026

When an owner stops a child inside `boundary {work} contingency [a, b]`,
the host first sees releases from the live work locals. It then sees all
the releases from `a`, followed by all those from `b`. For example, if
`a` is a record holding two leases, its fields release in field order
before `b` releases. With nested boundaries the inner work and its
captures end before unwinding reaches the outer captures. A stop before
inner entry visits only the outer list.

The linked C host tests both written orders for the same two captured
leases. When the owner stops the child, its release callback checks the
position and identity of each lease as well as which handles are still
live. When the child runs its contingency, the host sees the original
message and the explicit retire calls in statement order.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_stop_capture*.core
vn2 test tests/slice4/checked_stop_capture*.core
cargo test --test backend_slice4
```

### 18.36 An owner that unwinds with members ready, 2 December 2026

Until this day the native backend refused the owner of a set that may
unwind in a turn of its own task. That happens by `fault`, `escalate` or
`supervise` in its body, by a call that may fault, or by such a statement
in a defined control that it awaits. In that turn a member of the set can
be ready, either before its first turn or where it gave up its turn at a
defined await ([E-Await]). [E-Stop] stops it in spawn order, just as the
members waiting at a host have been stopped since section 18.31. A host
fault reaches the owner only when no task is ready, so it never meets a
ready member.

`StopTargets::new` (`v2/src/codegen/tasks.rs`) now registers the producers
of such an owner as members that can be stopped, whether or not they wait
at a host (`unwinds_in_turn`, `register_member(.., ready)`). A registered
member also checks for the stop at its first statement. A member stopped
before its first turn owns the inputs of its spawn and releases them, the
last parameter first, as [E-Unwind] ends the scope of its parameters
(`release_member_inputs`). A member that never suspends has no activation
of its own, and gets the same check before its call. A member stopped
where it gave up its turn at a defined await unwinds as at a host await
(section 18.33).

`emit_support` still refuses an owner that may unwind in its turn while a
member that cannot be stopped is ready. Three kinds of member cannot be
stopped yet: one that owns a set, one that awaits a host operation that
may fault, and a producer that says `faults` ([E-MemberFault]).
`terminate n` occurs only in the entry control ([F5]), which is not async,
so no owner of a set terminates.

`v2/tests/slice4/checked_owner_unwinds.core` validates 92 certificates.
Its 12 runs agree in the oracle and the erased semantics, and cover:

- a fault of the owner with two members unstarted;
- a fault after one delivery, with the other member unstarted or done;
- a member with two inputs, released last first;
- members stopped at a defined await, one of them in a nested activation,
  and one member done while the other has not started; the two sets end
  in the reverse of the order of their declarations;
- a supervised boundary that escalates;
- a call that faults, beside the run where it does not.

`an_owner_that_unwinds_by_its_own_statement_stops_its_ready_members`
(`v2/tests/backend_slice4.rs`) compares the 12 runs natively at both
widths and at `-O0` and `-O2`, with the oracle's end, trace and 8
allocations. The same test asserts that the backend refuses a program
whose ready member owns a set. Before this change,
`an_awaited_host_fault_unwinds_through_the_set_owner` asserted that the
backend refuses its "early" variant. Now it compares that variant
natively: the fault in `read`, awaited through `relay`, reaches the owner
with both children unstarted. Six breaks each fail one of the two tests.

Seeds 1 to 300 of slice 4 (`vn2 fuzz --slice 4 --seed 1 --count 300
--native --seconds 10`) measure the change. At `0eec87c` the backend
refused 34 programs in 136 compilations; it now refuses 20 programs in
80. The 14 others compile, and each of the 42,808 compiled runs ends as
the oracle's, against 40,432 before. The compiled runs make 61,332
allocations and release each. Of the 20 programs left, 15 have a producer
that says `faults`, and 5 have a member that cannot be stopped yet while
their owner may unwind in its turn.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_owner_unwinds.core
vn2 test tests/slice4/checked_owner_unwinds.core
cargo test --test backend_slice4
vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10
```

### 18.37 A member that faults, 2 December 2026

Until this day the native backend refused every producer that says
`faults`. [E-MemberFault] removes such a member from its set when its
last activation is popped in mode `fault`, and no task takes a turn
before the owner `A` of the set receives the fault. Every activation of
the owner's task above `A` is stopped ([E-Stop]); an operation that the
waiting activation awaits is withdrawn and the arguments that it was
given by value are released; and `A` goes on in mode `fault` from the
await at which it waits, as when a callee faults.

In compiled code the scheduler holds two more fields: the set of a member
whose fault is not yet delivered, and its message. A member that faults
writes its message there (`%out_fault` of `emit_member_entry`) and
returns -1. `@vn2_step_member` then unlinks it, takes it out of the ready
count, the count of its set and, for an ordered set, the order of its
set, and keeps a frame of its own as the set's spare. The loops that give
turns, `@vn2_choose_owner_polled` and `@vn2_wait_for_root`, return at
once when a fault waits, without polling for cancellation, since no turn
begins.

A root task's activations are native calls, so the fault reaches them in
turn. After each wait of the root task (`await next`, a defined await
before its callee begins and after it returns, and a host await)
`tasks::member_fault` asks whether a fault waits. It first gives back
what the wait still holds: the bound inputs of a callee that has not
begun (`release_bound_inputs`), a started host request, which is
withdrawn with its inputs (RT2), or a result that the host has given and
the owner has not yet bound, where the fault arrives while the owner is
ready (`release_alternative_fields`, the last field first). The
activation that holds the set in one of its slots takes the message and
unwinds from the await (the set is in its slot from its binding until
`await next` gives `empty`, and every slot is null before then). Any
other activation is above the owner: it is stopped, as section 18.33
stops a member's activations, and returns -4, which its caller's defined
await reads as the same question. The controls that a member's fault can
reach are the owners of such a set and the controls that they await
(`StopTargets::fault_units`). Their producers are registered as members
that can be stopped, and the host operations that they await can be
withdrawn. A member that waits inside a defined control that may fault
can now be stopped too; before, `register_member` left it out. A stopped
activation does not fault.

The backend still refuses the owner of a set whose member faults when
the owner runs in a member, since the fault is delivered only in a root
task. It also refuses a fault unit while one of its members that cannot
be stopped is ready: one that owns a set, or that awaits a host
operation that may fault. [TK5] keeps a set out of a boundary statement,
so a set never outlives the boundary that takes its member's fault.

`v2/tests/slice4/checked_member_faults.core` holds the programs of
`e_member_fault.core` that the checker accepts and more. It validates
237 certificates, and its 21 runs agree in the oracle and the erased
semantics. They cover:

- a boundary around the set, with the other member unstarted or done;
- a boundary that takes the fault and restarts a loop, after which the
  control waits for the host with the same scheduler, at two turns of
  the root's cancellation: the member has left the ready count, the
  fault is taken, and no turn passed for it;
- repeated spawns, each with a frame of its own;
- the owner's own host await, cancellable and not, withdrawn with its
  lease;
- an awaited control that waits for the host, stopped with both leases;
- an awaited control that has not begun and releases its bound lease,
  beside the run where it has begun;
- an awaited control with a set of its own, whose unstarted member
  releases its lease;
- an awaited control whose boundary around a set that may fault does not
  take a fault that is not its own, and the statement after its await,
  which does not run;
- a member of another set stopped while it waits inside a control that
  may fault;
- an owner that is ready after its await completed, with and without a
  result that it has not bound.

`a_member_that_faults_is_removed_and_its_owner_takes_the_fault`
(`v2/tests/backend_slice4.rs`) compares the 21 runs natively at both
widths and at `-O0` and `-O2`, with the oracle's end, trace and 17
allocations. It asserts two refusals too: an owner that runs in a member,
and a member that faults while it owns a set. Before this change
`task_set_diagnostics_cover_unsupported_awaits_sets_and_faults` asserted
the refusal of a producer that says `faults`; it compares that program
natively now. Seventeen breaks each fail the test; four of them
(another turn before delivery, a stopped callee not seen, the ready count
and the fault left as they were) failed nothing until `catches_waits` and
the statement after the await in `owner_over` were added.

Seeds 1 to 300 of slice 4 (`vn2 fuzz --slice 4 --seed 1 --count 300
--native --seconds 10`) measure the change. At `3ed2a8b` the backend
refused 20 programs in 80 compilations; it now refuses 5 in 20. The 15
others are the programs whose producer says `faults` (seeds 12, 17, 23,
50, 55, 63, 124, 126, 130, 134, 210, 215, 255, 256 and 269); they
compile, and each of the 45,416 compiled runs ends as the oracle's,
against 42,808 before. The compiled runs make 67,214 allocations and
release each; 56 of them depend on the ready task of a turn and 728 on
the waiting operation. Each of the 5 programs left has a member that
cannot be stopped yet while its owner may unwind in its turn.
`experiments/coroutines/v2/fault.rails` and `nested-fault.rails`,
which the backend refused, compile. Measured the same day against Rust
`async fn`s on the minimal executor of `coroutines.rs`, with the C host
`driver_fault.c`, they take 0.22 to 0.33 times its time (review RB6,
`experiments/coroutines/README.md`).

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_member_faults.core
vn2 test tests/slice4/checked_member_faults.core
cargo test --test backend_slice4
vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10
```

### 18.38 A member that owns a set, stopped, 2 December 2026

The native backend could not stop a member that owns a task set
(review RB9). An owner that may unwind in its turn, or that a member's
fault or a host fault can reach while such a member is ready or waiting,
was refused ("... while a member that it cannot stop is ready"). [E-Stop]
ends the stopped member's scopes, and [E-Unwind] releases its set, which
stops the members left in it in spawn order: a grandchild is stopped, its
host request withdrawn and what it holds released, before the rest of its
parent's scope and before the next sibling.

Most of it was there: stopping a member ends its scopes by
`stop_activation`, and releasing a set whose members can be stopped
detaches them from the scheduler and stops each that has not finished.
Three things were missing.

- `StopTargets::register_member` refused a member that owns a set. It now
  walks the members of the sets that the member and the controls it
  awaits own, however deep, and registers them all, or none if one of
  them cannot be stopped.
- A member blocked at `await next` of its own set, or woken there and not
  yet resumed, had no stop continuation (`tasks::next` in a member). Its
  stop now ends its scopes at that statement, where the set is still in
  its slot.
- `vn2_detach_members` took a detached member out of the ready count
  unless it was parked at a host operation. A member blocked at
  `await next` of its own set is in neither count, so it is now taken out
  of none.

The backend still refuses a member's fault whose owner runs in a member,
and a member that awaits a host operation that may fault.

`v2/tests/slice4/checked_stop_owned_sets.core` validates 195 certificates,
and its 15 runs agree in the oracle and the erased semantics. They cover:

- a host fault at the owner while the parent is blocked at `await next`
  and its member waits for `hold`, which is withdrawn, beside the runs
  where nothing faults and where the parent ends first;
- the owner's own fault at a defined await, with the parent unstarted,
  blocked with its member unstarted, or blocked with its member waiting;
- a parent woken by its member's end and not yet resumed, whose set holds
  the member's result, beside the run where it goes on to its end;
- a member's fault at the owner, with the parent's member unstarted or
  waiting;
- two parents, each with a member waiting, stopped in spawn order, and
  the run where the second has ended;
- a set owned by a defined control that the member awaits;
- a boundary that takes the host's fault, after which the control waits
  for the host with the same scheduler.

`a_member_that_owns_a_set_is_stopped_with_the_members_left_in_it`
(`v2/tests/backend_slice4.rs`) compares the 15 runs natively at both
widths and at `-O0` and `-O2`, with the oracle's end, trace and 12
allocations. Three programs that the tests asserted to be refused compile
now, and the tests compare them natively instead: the member owning a set
stopped before its first turn (in
`an_owner_that_unwinds_by_its_own_statement_stops_its_ready_members`),
the member that owns a set and faults (in
`a_member_that_faults_is_removed_and_its_owner_takes_the_fault`), and the
chain of `checked_owner_fault_nested.core` with a host wait at its bottom
(`nested_members_finish_before_the_owners_host_fault`), with a third run
in which the owner's fault withdraws that wait. Five breaks each fail the
test; one of them, the ready count left as it was, failed nothing until
`retries` waited for the host after the stop.

Seeds 1 to 300 of slice 4 (`vn2 fuzz --slice 4 --seed 1 --count 300
--native --seconds 10`) measure the change. At `290a15b` the backend
refused 5 programs in 20 compilations; it now refuses 2 in 8. Seeds 175,
203 and 206 compile, and each of the 46,040 compiled runs ends as the
oracle's, against 45,416 before; they make 67,912 allocations and release
each, and 56 of them depend on the ready task of a turn and 730 on the
waiting operation. Seed 26 has a member that awaits a host operation that
may fault, and seed 216 a member's fault whose owner runs in a member.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_stop_owned_sets.core
vn2 test tests/slice4/checked_stop_owned_sets.core
cargo test --test backend_slice4
vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10
```

### 18.39 A member's fault in a member task, 2 December 2026

The native backend delivered the fault of a member only to an owner in
the root task, whose activations are native calls; an owner that runs in
a member task was refused ("... delivers the fault of a member only to an
owner in the root task, and this one runs in a member"). [E-MemberFault]
gives the fault to the owner task wherever it waits, before any task
takes a turn: every activation of that task above the owner `A` is
stopped, an operation that the waiting activation awaits is withdrawn,
and `A` goes on in mode `fault` from its await.

- A set made in a member task records the task (`%vn2.pool` field 8, null
  in the root task) when its producer may fault.
- When a member faults, `vn2_run_member` (the body of `vn2_step_member`)
  looks at the owner of its set. A member task is given the turn at once
  (`vn2_ready_owner`): blocked at `await next` it is made ready; parked at
  a host operation it is unparked with no completion, and its tag is -5.
  The task's own fault goes to the owner of its set in the same way, so a
  fault reaches the root through any number of member tasks within the
  turn in which it arose. A fault left in the scheduler is the root's.
- Each wait of a member task asks for the fault where it resumes, with
  what the wait still holds: at `await next`; at a host await, where tag
  -5 withdraws the request and releases its inputs (RT2) and any other
  tag releases the result that the host gave; before a callee that does
  not suspend has begun, releasing its bound inputs; and after a callee
  with an activation returns -4. The activation that holds the set takes
  the fault (`tasks::member_fault`); any other stops and returns -4. An
  activation that has not begun has no set: it releases its bound inputs
  and returns -4 at once.

A member task blocked at `await next` stays the waiter of that set: the
fault ends the scope of every set at that statement, since no set is in
scope at a boundary ([TK5]), and releasing a set does not wake its
waiter.

`v2/tests/slice4/checked_member_owner_faults.core` validates 215
certificates, and its 16 runs agree in the oracle and the erased
semantics. In each, the root owns a set of member tasks that own the set
of the member that faults. They cover:

- a boundary in the member task that takes the fault, after which the
  task goes on to its exit, with the other member unstarted or done;
- the fault leaving the member task to the root, and leaving two member
  tasks in turn;
- the task blocked at `await next` of another set, whose member is
  stopped while it waits for the host (its operation withdrawn) or before
  it begins;
- the task's own host await withdrawn, with the lease it was given;
- a defined callee waiting for the host, stopped with both its leases,
  and the same callee before it begins;
- a callee that has not begun, one that does not suspend and one with an
  activation of its own, releasing its bound lease; that activation
  blocked at `await next` with its member unstarted (its spawn's lease
  released) or done;
- the task ready with a lease that the host gave and it has not bound,
  and the task whose operation is withdrawn because the member faulted
  first.

`a_member_task_that_owns_the_set_takes_the_fault_of_its_member`
(`v2/tests/backend_slice4.rs`) compares the 16 runs natively at both
widths and at `-O0` and `-O2`, with the oracle's end, trace and 11
allocations. The program that
`a_member_that_faults_is_removed_and_its_owner_takes_the_fault` asserted
to be refused, a member that takes the fault of its own member in a
boundary, is compared natively now, with its 1 allocation. Ten breaks
each fail the tests: the scheduler not giving the task its fault, the
pool recording no owner, the owner not made ready, the parked owner
resumed as if completed, and the question left out at each of the waits
above or in every member task.

Seeds 1 to 300 of slice 4 (`vn2 fuzz --slice 4 --seed 1 --count 300
--native --seconds 10`) measure the change. At `fffee75` the backend
refused 2 programs in 8 compilations; it now refuses 1 in 4. Seed 216
compiles, and each of the 46,248 compiled runs ends as the oracle's,
against 46,040 before; they make 68,886 allocations and release each,
and 80 of them depend on the ready task of a turn and 810 on the waiting
operation. Seed 26 has a member that awaits a host operation that may
fault.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_member_owner_faults.core
vn2 test tests/slice4/checked_member_owner_faults.core
cargo test --test backend_slice4
vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10
```

### 18.40 A member that awaits a host operation that may fault, 2 December 2026

The native backend refused a member that awaits an `extern async control`
that may fault, directly or through a defined control ("... a faulting
host await of `q0` in task-set member `g0`"), and could not stop one, so
an owner that may unwind while such a member is ready was refused too.
[E-AwaitHost] completes the await in mode `fault(message)`, and the
member unwinds from it as from a faulting callee; a fault that leaves the
member is [E-MemberFault].

Nothing of it was missing but the refusals: the completion gives -1 with
the message in the fault slot of the request, which lives in the member's
frame, and the code after an operation that may fault unwinds on -1 in a
member as in the root. `emit_support` no longer refuses the await, and
`StopTargets::register_member` registers such a member, whose stop
withdraws the operation as it withdraws any other.

`v2/tests/slice4/checked_member_host_faults.core` validates 76
certificates, and its 8 runs agree in the oracle and the erased
semantics. They cover the member's operation completing and faulting,
where the lease that the member holds in its scope is released and the
fault reaches the root; a boundary in the member that takes the fault; a
defined control between the member and the operation; an owner that
runs in a member task; and an owner that unwinds while the member waits
for the operation (withdrawn with the lease it was given) or before the
member begins.

`a_member_that_awaits_a_host_operation_that_may_fault_takes_its_fault`
(`v2/tests/backend_slice4.rs`) compares the 8 runs natively at both
widths and at `-O0` and `-O2`, with the oracle's end, trace and 1
allocation. The program that
`task_set_diagnostics_cover_unsupported_awaits_sets_and_faults` asserted
to be refused, a member awaiting a `read` that may fault, is compared
natively now, with a run in which the host faults. Three breaks each
fail the tests: either refusal put back, and the stop of a member parked
at the operation without its withdrawal.

Seeds 1 to 300 of slice 4 (`vn2 fuzz --slice 4 --seed 1 --count 300
--native --seconds 10`) measure the change. At `46a04b7` the backend
refused seed 26 in 4 compilations; now every program compiles, and each
of the 46,536 compiled runs ends as the oracle's, against 46,248 before;
they make 69,908 allocations and release each, and 122 of them depend on
the ready task of a turn and 848 on the waiting operation.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_member_host_faults.core
vn2 test tests/slice4/checked_member_host_faults.core
cargo test --test backend_slice4
vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10
```

### 18.41 Capacity in compiled code, 3 December 2026

[E-Exhaust] ends an execution `exhausted` where a step would make a length
or a count greater than `usize.max`, and the instrumented profile lets a
script give a smaller capacity (`capacity N`). Compiled code had no
capacity: `script::native_runs` and `vn2 fuzz --native` left out every run
with one, and a run that the oracle ends `exhausted` was never compiled.

The native harness is the instrumented profile now
(`RuntimeRegistry.instrumented`, set by `emit_native_harness_llvm` alone).
`NativeRunSpec.capacity` is the capacity of a run, which `@main` stores in
`@vn2_capacity` before the run (`usize.max` of the width where the script
gives none), and `NativeRunSpec::config` is the oracle's configuration for
the run. `IrEmitter::exhaust_past_capacity` asks it before a step changes
anything: `push` with the length, `append` with the sum of the two lengths
(an empty second vector too, as the rule says), `spawn` with the count of
the set, and `@vn2_map_insert_<mid>` where the key is not there. The sum is
taken in 128 bits, so no width wraps. Past the capacity the step calls
`@vn2_exhaust`, which returns to `@main` by `_longjmp` to the `_setjmp` made
before the run; `@main` writes `DONE n exhausted`, forgets what the run
holds (`@vn2_h_live` is set to 0: [E-Exhaust] releases nothing and leaves
what the run holds to the host) and goes on with the next run, whose
prologue sets the scheduling, cancellation and script state afresh. Outside
the harness nothing is asked, so compiled code pays nothing for it; there
the capacity is `usize.max`, which `@vn2_spawn` guards with a trap; a
length of elements that take room cannot reach it before the storage runs
out, and a refusal of storage is not asked for (review, RB17).

`v2/tests/slice4/checked_exhaust.core` validates 94 certificates, and its
26 runs agree in the oracle and the erased semantics: `push` onto a vector
of structs with a lease held, `insert` of a new key and of a key that is
there, `append` (a second vector that is empty among them), capacities of
0, a boundary whose work reaches the capacity (no contingency runs and the
lease is not released, beside a run in which the work faults and both
happen), and `spawn` in the root task and in a member task that owns a set
while the root waits for it, under both orders of the first turn.
`a_step_past_the_capacity_of_a_run_ends_it_exhausted_in_compiled_code`
(`v2/tests/backend_slice4.rs`) compares them natively at both widths and
at `-O0` and `-O2`, with the oracle's end, trace and 39 allocations;
`[E-Exhaust]` is counted once in each run that ends `exhausted` and in no
other. The same test compiles a program with a map that it never inserts
into, whose two runs (one with a capacity of 0) make the 2 allocations of
the maps that the harness gives. Twelve breaks each fail it: no check at
`push`, `insert` or `spawn`, `append` by the first length alone, the check
of `insert` before the key is looked up, a step at the capacity
exhausting, an exhausted run's allocations counted live, one capacity for
every run, `@vn2_exhaust` ending the process, the end `exhausted` neither
read nor kept by `script::native_runs`, and the insert helper asking the
capacity where no step does (the defect below).

`vn2 fuzz --native` compiles the runs that have a capacity now
(`fuzz::Report.native_exhausted` counts those that end `exhausted`). Its
first campaign found a defect of the draft: `@vn2_map_insert_<mid>`,
which is emitted for every map type, asked the capacity in programs that
never insert, where the harness defines none, and clang refused the module
of most programs. The helper asks it now only where an `insert` does
(`needed_exhaust`). Seeds
1 to 300 of slice 4 (`vn2 fuzz --slice 4 --seed 1 --count 300 --native
--seconds 10`) give 69,804 compiled runs that end as the oracle's,
against 46,536 before: every run of the oracle, at both widths and at
`-O0` and `-O2`, the 11,634 runs with a capacity among them, and 1,658 of
them end `exhausted`. They make 98,558 allocations and release each but
those of the exhausted runs, which the harness takes back; 166 depend on
the ready task of a turn and 1,038 on the waiting operation. The test of
seed 31 (`compiled_runs_of_a_generated_program_with_tasks_replay_the_hosts_choices`)
counts 288 compiled runs where it counted 192, 12 of them `exhausted`.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_exhaust.core
vn2 test tests/slice4/checked_exhaust.core
cargo test --test backend_slice4
vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10
```

### 18.42 The last refusals of the slice 4 backend, 3 December 2026

`codegen/tasks.rs` kept five refusals that no test and no program of seeds
1 to 300 reached. Two of them, in `check_owner_awaits`, are reached by a
checked program: an owner whose member waits for the host and which
awaits a control that does not fault, because a boundary in it takes the
fault of the host operation that it awaits, or of a control that passes it
on ("... a faulting host await of `risky` in task-set owner `owner`", and
"... a faulting or terminating call in a task-set owner"). The check
followed the awaits into controls that cannot pass a fault on.

A fault that a host gives reaches the owner only through awaited controls
that declare `faults` ([F1]), and only when no task is ready ([E-Turn]).
An owner that awaits such a control has each member that waits for the
host registered by `StopTargets::new`, which can stop it; a member that
does not wait for the host is blocked or done then. So the check is gone,
with `members_can_stop_at_host`. The other three refusals are assertions
now, of what the backend ensures: every member of an owner that may unwind
in its own turn, or that a member's fault may reach, is registered
(`StopTargets::new` registers them all, and `register_member` follows only
defined controls), and no producer terminates (`terminate n` is in an entry
control, which is not async and which nothing invokes).

`v2/tests/slice4/checked_owner_caught_faults.core` validates 58
certificates, and its 6 runs agree in the oracle and the erased semantics:
the operation completes, or faults while the member's operation is still
to complete or after it (`waiting [0]`), for a control that takes the
fault itself and one that takes it from a control that passes it on.
`an_owner_whose_awaited_control_takes_a_host_fault_keeps_its_members`
compares them natively at both widths and at `-O0` and `-O2`, with the
oracle's end, trace and 6 allocations (the host's choice between the two
waiting operations in each run).
`checked_core_programs_of_slice_four_run_natively_as_the_oracle_does`
compiles every core file of `v2/tests/slice4` that the checker accepts
whole, at 64 bits and `-O0`: 60 files and 376 runs end as the oracle's,
and the 8 files that the checker does not accept are named. With
`tasks.rs` as before, both tests fail on the refusal; with the members of
an owner that unwinds registered only where they wait for the host, or
those of a fault unit not registered, an assertion fails in the tests of
owner unwinding and of member faults.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_owner_caught_faults.core
vn2 test tests/slice4/checked_owner_caught_faults.core
cargo test --test backend_slice4
```

### 18.43 Storage that the host refuses, 3 December 2026

[E-Exhaust] lets the host end an execution `exhausted` at a step that
makes a value or a task, where it refuses storage. Compiled code used what
`malloc` and `realloc` gave without asking whether it was null (review,
RB17); only the task runtime asked, and trapped.

Each request for storage that compiled code makes now asks
(`codegen::emit_storage_check`): the strings of `clone` and `trim`, the
two ways `@vn2_vec_grow` grows a vector (in place, or an empty or static
one into a buffer of its own), `@vn2_vec_own`, the `clone` of a vector and
of a map, the two ways `@vn2_map_insert_<mid>` grows a map, a vector
literal, `split_off`, the two ways of `append`, the activation of an
awaited control in a member (`@vn2_activate_<id>`), the frame of a member
on the heap and the host's choice list among pending operations. A null
pointer for a size that is not zero is refused storage (C lets `malloc(0)`
give a null pointer, and `realloc(p, 0)` free `p`), and the code calls
`@vn2_exhaust`. In a program `@vn2_exhaust` traps, as the task runtime
did, whose traps (a refused frame or list, a count past `usize.max`) call
it too; the execution stops as a process does when its system stops it.
In the harness it is the `_longjmp` to `@main` of section 18.41, so the
run ends `exhausted` and the next begins. The test of the guard of
`@vn2_spawn` (`repeated_spawn_stops_before_count_would_exceed_the_target_limit`),
which lowers it from `usize.max` to 3 in the harness's text, saw the process
end by the trap; it sees the run end `exhausted` now, as the oracle's run
with a capacity of 3 does. The harness always defines it
and the capacity of a run now, and `needed_exhaust` is gone. Each check is
on a slow path, after a call of the allocator.

The harness can refuse a request: `NativeRunSpec.refusal` numbers it among
the requests of the run, from 0, and `@main` stores its number in
`@vn2_h_refuse` before the run's call and takes it back after. The counting
allocator (`count_allocations`) numbers every request of compiled code in
`@vn2_h_asked`, gives a null pointer for that one and makes nothing (a
refused `realloc` leaves the old storage as it was), and writes `ASKED n` at
the end of the batch (`NativeBatch.asked`). The values that the harness
makes as the host, the arguments of a run and the vectors and maps of its
answers, are its own storage (`@vn2_h_host_malloc`), counted among the
allocations and never refused: a first draft refused them too, and a
host's answer was cut in the middle of the event that it was writing. The
oracle counts no allocations, so a run with a refusal is held against the
run without it: it ends `exhausted`, with the beginning of the trace that
the run without it makes, or, where the run makes fewer requests, as that
run does.

`v2/tests/slice4/checked_refused_storage.core` validates 50 certificates,
and its 6 runs agree in the oracle and the erased semantics: strings that
`trim` and `clone` make, a vector literal grown twice in place, an empty
vector grown, an empty map grown into a buffer and then in place, the
clones of both, and a vector and a map that the host answers with.
`a_refusal_of_storage_ends_a_run_exhausted_in_compiled_code_rb17`
(`v2/tests/backend_slice4.rs`) compiles it and seven files more (`take`,
`pop_first` and `split_off`/`append` of slice 2, capacities, repeated
spawns, a member's awaited activation and the host's choice among waiting
operations), and each of their 130 runs again with each request refused,
up to the number that its batch made, at 64 bits and `-O0` and at 32 bits
and `-O2`: 92 refusals end a run, each `exhausted` with the beginning of
its trace, and each larger number leaves the run as it was. Each run with a
refusal is followed by the run without one, which ends as it does alone.
The harness gives every vector a buffer of its own, and a tail moves to
the front of its storage before `append` grows it, so two requests are
made only for a static vector, which only a host can give: the copy of
`@vn2_vec_own` and the fresh buffer of `append`. Outside the harness,
`a_program_that_is_refused_storage_traps_rb17`
(`v2/tests/backend_slice2.rs`) links a program of `push`, `append` and
`take` with the C host `v2/tests/refusing_host.c`, whose allocator refuses
the request that its argument numbers: `push` onto a full buffer, an empty
vector and a static one, `append` onto a full buffer and a static vector,
and `take` of a static vector. At both widths and at `-O0` and `-O2`, each
of the six requests ends the program by a trap, which the host takes,
after the lines of the calls before it. Twenty-one breaks each fail one of
the two tests: each of the sixteen checks left out, a null pointer refused
only for no bytes, a harness that refuses nothing or no `realloc`, a
refusal left in place after its run, and a `@vn2_exhaust` that returns in
a program.

A capacity could still grow past `isize.max`, whose bit marks a tail, and
a size in bytes could wrap; section 18.44 closes it.

From the v2 directory run the following commands.

```sh
vn2 check tests/slice4/checked_refused_storage.core
vn2 test tests/slice4/checked_refused_storage.core
cargo test --test backend_slice4 a_refusal_of_storage
cargo test --test backend_slice2 a_program_that_is_refused_storage
```

### 18.44 No capacity past isize.max, 3 December 2026

The top bit of the capacity of a vector or a map marks a tail
(`codegen::vector_tail_bit`), so a capacity of its own is at most
`isize.max`. Compiled code doubled a capacity with `shl` and never asked:
at 32 bits a vector or a map of 2^30 elements that grew took the bit and
was a tail from then on, with an offset that frees its storage at the wrong
address, and a static one of 2^30 elements did the same in its first
buffer; at 64 bits, where 2^62 elements cannot be had, the size in bytes of
the doubled capacity wrapped (to 0 for elements of 4 bytes, and
`realloc(p, 0)` freed the buffer). The sum of `append` had the same fault.
Review, RB17.

`codegen::emit_grown_capacity` gives the capacity that a vector or a map
grows to: twice what it held (four for an empty one), or what it needs
where that is more, and never past `isize.max`. Where it needs more than
`isize.max`, or where the size in bytes of the capacity would pass what an
`i64` holds (taken in 128 bits), the execution ends `exhausted` in
`@vn2_exhaust` before anything changes, at the host's choice ([E-Exhaust]):
a vector holds `isize.max` elements at most, as Rust's `Vec` holds
`isize::MAX` bytes. `@vn2_vec_grow` (in place, and into a buffer of its
own), the grow path of `@vn2_map_insert_<mid>` (both ways) and `append` use
it. Two lengths of at most `isize.max` add up to less than `usize.max`, so
the sum of `append` cannot wrap. Each check is on a path that calls the
allocator; the fast paths are as they were, and no kernel was measured
again.

`a_capacity_never_passes_isize_max_rb17` (`v2/tests/backend_slice2.rs`)
links a program of `push`, `append` and `insert` with the C host
`v2/tests/capacity_host.c`, which gives vectors and maps whose lengths no
storage of its holds (the entries of a map are pages of zeros that are
read and never written, and only those that the search reads are read);
its allocator prints each request and refuses those of more than 1 GiB. At
32 bits a vector of 2^30 elements, with a buffer of its own or static, asks
for `isize.max` elements (8,589,934,588 bytes) where it asked for 2^31, and
a map of 2^30 entries for `isize.max` entries; at 64 bits the size of
`isize.max` elements wraps and nothing is asked. A vector of `isize.max`
elements, a map of `isize.max` entries and two vectors whose lengths add
up to more end the program before they ask. Each case ends by the trap,
which the host takes, at `-O0` and `-O2`. Eight breaks each fail the test:
the old formula at each of the five places (at 64 bits the old code
asked `realloc` for 0 bytes and returned a vector whose capacity was a
tail's), no capacity capped, a need past `isize.max` let through, and a
size that wraps let through.

From the v2 directory run the following command.

```sh
cargo test --test backend_slice2 a_capacity_never_passes
```

## 19. What is open

- **Requalification.** No slice meets its exit. The [review](review.md)
  lists the defects and, in its section 3, what each slice owes: a generator
  that is not one program (done for slice 1), a kernel that validates axiom
  instances and a certificate text that
  a reader validates (done), a decision procedure that is complete without bounds (done), the
  fault-boundary rules of the oracle, the unsound cases of the
  checker in slices 2 and 3, the double free in compiled code, a reader that
  reads the corpus, and a formatter that keeps comments. The work follows
  section 10 of the review, slice 1 first.
- **This document.** Sections 3, 4 and 7 describe slice 1 only, and the list
  of choices below was not extended for slices 2 to 4 (review, RO9, RD3).
  Each is brought up to date when its slice is requalified.
- **Operators that the surface does not have yet.** The wrapping and
  saturating operators and the numeric conversions are named in the core and
  the fact logic and have no spelling. They belong to phase 5.

Choices the oracle makes where the core leaves one:

1. **A quotient by zero in a formula is 0 and a remainder by zero is the
   dividend.** [E-Formula] asks only that the value depend on the operands
   alone.
2. **The greatest `usize` is a parameter of the run**, `2⁶⁴ - 1` unless the
   run says `2³² - 1`. The fact logic proves for every width between ([A2]),
   so a checked program must not be stuck under either.
3. **A literal of type `usize` must fit 32 bits**, since it has to be a value
   on every target.
4. **Effects are checked in slice 1** ([E-Effect]), because an extern control
   with an effect is what makes a trace. The checker's rule for them ([F3])
   belongs to slice 2.
5. **A run is bounded by fuel**, and a run that exhausts it ends in `fuel`.
   Running forever is not stuck ([core](core.md), section 6.10).

Writing the oracle asked four questions of the core, which section 12 of the
[core](core.md) records with the answers: the order of `∧` and `∨`, a
function call inside a formula, an assignment to a name without a slot, and
the type of an integer literal.
