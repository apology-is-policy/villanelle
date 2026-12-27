# Villanelle v2 fact logic

Status: **draft 1**, 19 November 2026. Phase 1, deliverable 2 of the
[redesign plan](../redesign-plan.md). Accepted by the author on 20 November
2026 as the working specification ([index](README.md)). The crate in `v2/`
implements it in part; [the review](review.md) says what of that is verified.
Section 14 lists what has changed here since the acceptance.

One independent review has been folded in. It confirmed the worked proofs and
most of the axioms. It also found that the first version of the theory was
inconsistent (a range was claimed for terms that need not have one), that two
axiom families were false outside the range of their type, that purity was
defined too widely, and that entailment was not fixed precisely enough for two
compilers to agree. The text below includes the repairs, which have not been
reviewed again. A later review of all five phase 1 documents found three
things here: the length of a literal ([A3]) was never an instance of a query
([J3]), a control that runs tasks counted as pure ([I10]), and a loop did not
rename a task set that its body changes ([I9]). They are repaired below.

[Index of the v2 design](README.md) · [Core calculus](core.md) ·
[Plan](../redesign-plan.md)

## 1. Purpose and scope

The [core calculus](core.md) states every check as an entailment: `Θ ⊨ F` for a
history formula ([N1]) and `Θ; G ⊨ φ` for a logical formula on the histories `G`
([N2]). It leaves open what a logical formula may say, what `⊨` means for
arithmetic and data, how it is decided, and what the compiler shows when it
fails. This document fixes those four things.

- **The fragment** (sections 3 to 5): the terms and formulas, how program text
  denotes them, and the theory `𝒯` that gives them meaning. It is linear integer
  arithmetic, equality, structs, variants, vector length and element writes,
  and uninterpreted symbols for everything else. There are no quantifiers.
- **Entailment** (section 6): the definition that completes [N1] and [N2], and
  the requirement that the compiler decide it exactly.
- **The procedure and its evidence** (sections 7 to 9): a reference decision
  procedure, the certificate that every proof carries, and the counterexample
  that every failed proof carries.
- **Worked examples** (sections 2 and 10) and the limits of the fragment
  (section 11).

The design follows three accepted decisions of the plan: D2 (logical facts in
linear integer arithmetic, `⊥` proved), D7 (a built-in decision procedure with
certificates, an external solver only in CI) and the sketch in its section 5.2.
Section 12 lists what this document needed the core to say; those changes have
been made there.

Clause identifiers here use the families **S** (sorts and terms), **I**
(interpretation of program text), **A** (axioms), **J** (the judgment), **V**
(certificates and their validation) and **M** (models and counterexamples).

## 2. The logic in three obligations

### 2.1 An alternative proved away

```text
control spend(total: u32, used: u32) ■ left {value: u32} │ over
│ ? used > total → ■ over
│ Δ checked_sub(total, used): difference {value} │ underflow → ⊥
│ ■ left {value}
╵
```

`checked_sub` is the contract from the Rails reference programs: `difference`
occurs `⇐ a ≥ b` and `underflow` occurs `⇐ a < b`. The core form:

```text
1  ⊤            ▷ t : ? used > total
2  t.true       ▷ ■ over {}
3  ⊤            ▷ s : Δ checked_sub(total, used) ▸ difference {value} │ underflow {}
4  s.underflow  ▷ ⊥
5  ⊤            ▷ ■ left {value}
```

Statement 4 needs `Θ ⊨ ¬R₄` ([P6]). The checker has `R₄ = ¬t.true ∧ s.underflow`
after simplification, the structure `t.true ∨ t.false` ([K5]), and the facts

```text
t.false      ⇒ ¬(used > total)
s.underflow  ⇒ total < used
```

Over the integers `used > total` and `total < used` are the same atom, `total + 1
≤ used`. One fact asserts its negation and the other asserts it. The obligation
holds by Boolean reasoning alone; no arithmetic is done.

Most obligations in ordinary code are of this kind: a test established a
comparison and a later statement needs the same comparison. Writing the
subtraction with the infix operator needs the same proof and no arm at all:

```text
│ ? used > total → ■ over
│ ■ left {total - used}
```

### 2.2 An index proved in range

Statement 5 of binary search (core, section 2) reads `source[middle]` and needs
`middle < len(source)` ([P5]). The facts on the histories that reach it:

```text
count ≥ 1                       the test at 1 was false, and count is unsigned
2·half ≤ count                  half = count ÷ 2
start + count ≤ len(source)     the invariant
middle = start + half           the bind at 4
```

Suppose the index were out of range: `middle ≥ len(source)`. Write each line as
a row `e ≤ 0`, or `e = 0`:

```text
B   1 - count                     ≤ 0
A   2·half - count                ≤ 0
I   start + count - len(source)   ≤ 0
E   middle - start - half         = 0
G   len(source) - middle          ≤ 0
```

Then `B + A + 2·I + 2·E + 2·G` is `1 ≤ 0`. The five numbers `(1, 1, 2, 2, 2)` are
the whole proof. The compiler finds them; a separate small program, the kernel,
checks them by adding the rows up (section 8).

### 2.3 A proof that fails

Delete the invariant line `⊢ start + count ≤ len(source)`. Row `I` is gone and
the remaining rows are satisfiable. The compiler reports the obligation with an
assignment that satisfies everything it knows:

```text
cannot prove  middle < len(source)        at source[middle], loop search
on the history  count = 0 is false
with  start = 0, count = 1, len(source) = 0
      half = 0, middle = 0
note  these are values at the start of an iteration; the loop states
      nothing that excludes them
```

Every failed proof has such an assignment (section 9). The loop never starts an
iteration in that state, but nothing written in the program says so, and the
checker reasons only from what is written.

## 3. Terms and formulas

### 3.1 Sorts

- **[S1]** `Int` is the set of mathematical integers. Every integer type of the
  language (`uN`, `iN`, `usize`) has the sort `Int`; the type contributes a
  range ([A1]) and nothing else.
- **[S2]** `Bool`; one sort for each struct type and each variant type; the
  sort `[σ]` of vectors over `σ`.
- **[S3]** Every other type is an **uninterpreted sort**: `string`, the
  floats `f32` and `f64`, maps, resources, captured outcomes, task sets,
  cells, promises and futures, and type parameters. The
  logic knows that a value of such a sort equals itself and nothing more, apart
  from the measures of [A3]. A cell is such a sort for a reason of its own:
  its contents change through an opening while the cell keeps its logical
  name ([I7]), so no term of a cell says what it holds.

A borrow type has the sort of what it refers to ([I7]). A view has the sort of
a struct whose fields are what its borrows refer to.

### 3.2 Terms and formulas

```text
Term     t ::= n                        integer literal
             | x                        logical name
             | usize.max                the address-width constant ([A2])
             | t + t | t - t | n · t    linear arithmetic
             | t ÷ n | t mod n          quotient and remainder by a nonzero literal
             | len(t)                   measure
             | t.x                      field of a struct
             | S {t̄} | V.c {t̄}          constructors
             | [t̄] | ∅                  vector literal, empty map
             | t[t]                     element of a vector
             | t[t ↦ t]                 the vector with one element replaced
             | g(t̄)                     application of a symbol
Formula  φ ::= t ≤ t | t = t | t is c | b | q(t̄)
             | φ ∧ φ | φ ∨ φ | ¬φ | true | false
```

`<`, `≥`, `>` and `≠` abbreviate the obvious combinations; on integers `s < t` is
`s + 1 ≤ t`. `b` is a term of sort `Bool` and `q` a symbol with a `Bool`
result. `t is c` says that the variant value `t` was built by constructor `c`.
`t[i ↦ e]` is notation of the logic; programs do not write it. Since
3 December 2026 a program writes `usize.max` and the limits of the other
integer types ([E-Limit] of the core): `usize.max` is the constant of [A2],
and every other limit is the integer it stands for. The remainder is written `mod` here, and the surface document fixes its
spelling.

- **[S4]** A formula in a program (`⊢ φ`, `⇐ φ`) is written as an ordinary
  Boolean expression, plus `old(y)` in a contract condition ([W7]). There is
  no separate specification language. Its arithmetic is that of the
  mathematical integers and carries no obligations ([E-Formula]). A test
  `? e` is an expression: its arithmetic is checked by [P5], and the fact it
  yields is the formula with the same text. Section 4 says which term each
  expression denotes; an expression the fragment does not interpret still
  denotes a term, an application of a symbol.
- **[S5]** A **symbol** `g` is a function the logic does not interpret. There is
  one for each operator outside the fragment at each type it is used at, one
  for the alternative and for each payload field of every pure operation
  ([I10]), one for each function parameter in the body of its control
  ([I8]), and internal ones that section 5 introduces. A symbol is a function:
  equal arguments give equal results. That is the only thing known about it,
  apart from the axioms of section 5.
- **[S6]** An **atomic term** is one that linear arithmetic does not see into:
  any term that is not a literal, a sum, a difference or a multiple by a
  literal. Names, fields, elements, measures, applications of symbols, and
  quotients and remainders are atomic. A linear combination of atomic integer
  terms with a constant is a **linear term**, and the atomic terms are the
  variables of its rows. A **value term** is a logical name, or a field or an
  element of a value term: a part of a value that some name holds.

## 4. What program text denotes

The core gives every value a logical name and renames it when it changes
([N5]). A term never changes its value. The clauses below say which term a
piece of program text denotes at a statement.

- **[I1] Names.** A program name denotes its logical name on the current
  history. Where the name has different logical names on different histories
  at a statement (several binders, or an assignment on some histories), a
  formula that mentions it is taken once for each, on the histories where that
  logical name is current.
- **[I2] Arithmetic.** `+`, `-`, negation, and multiplication by a constant
  denote the mathematical operations on `Int`. The checked operators of the
  language denote the mathematical result; that the result fits its type is the
  proof obligation [P5], and is not assumed.
- **[I3] Constants.** A **constant expression** is an integer literal; or a
  name with a single binder that is not mutable, not a parameter of any kind
  and not a payload name, bound to a constant expression; or `+`, `-`, `*`,
  negation, `÷` and `mod` with a nonzero divisor, or a conversion between
  integer types, applied to constant expressions. Nothing else is constant.
  The care list of a boundary is no binder: a name that the boundary takes
  is, in the contingency, the name it was, and constant if it was.
  The order is fixed: functions are unfolded first ([I8]), constant
  expressions are then folded to literals, and only then are divisions and
  products classified ([I4], [I5]). Whether a product is linear is therefore
  decided by the program text and not by the search.
- **[I4] Division.** `e ÷ k` and `e mod k` with a nonzero constant `k` are the
  interpreted terms of [A7]. Signed division truncates toward zero and the
  remainder has the sign of the dividend. With a divisor that is not constant
  they are the symbols `div` and `rem`, with the bounds of [A8].
- **[I5] Products.** A product of two operands of which neither is constant is
  the symbol `mul`, with the bounds of [A9]. Its operands are ordered, so
  `a * b` and `b * a` are one term. In the conditions of checked arithmetic
  (core, section 6.6) an operand whose term is a number ([S6]) stands for
  that number, so `checked_mul(x, 10)` gives `10 · x`.
- **[I6] Other operators.** A conversion between integer types denotes the
  same integer. That it fits is [P5], unless every value of the source type
  is a value of the target type. Every operation on floats is a symbol by
  operator and types: a literal, `+`, `-`, `*`, `/`, `-e`, a conversion to a
  float, and each comparison, `=` and `≠` included, which are symbols with
  a `Bool` result and not the equality of the logic, since IEEE's `=` does
  not hold of NaN and NaN ([E-Float] of the core). Nothing else is known of
  a float: a decision on the same comparison of the same values gives the
  same answer, by [S5], and a float operation has no obligation (the
  author's choice of 7 December 2026). The wrapping and saturating operators,
  bitwise operators and shifts are symbols by operator and type, with the
  axioms of [A10] and [A11]. A comparison of integers is a linear formula.
  Equality at any other type is `=`. An ordering at another type is a symbol
  with a `Bool` result. `∧`, `∨` and `¬` are the connectives.
  For interpolation ([E-Text]), a decimal conversion denotes a symbol
  from mathematical integers to strings. Concatenation is a string
  symbol for each arity, applied to the ordered parts after conversion.
  [S5] gives congruence for both. The certificate text writes them as
  `decimal` and `text-join`.
- **[I7] Places.** `p.x` is a field and `p[e]` an element. A place read through
  a borrow denotes the value behind the borrow. A local borrow name is an
  abbreviation of the place it borrows, read at the current logical name of
  that place's root, with any index as it was when the borrow was made. A
  name borrows one place for as long as it lives ([W8]). A borrow that arrives
  as a parameter, as a loop parameter or as a payload field is a logical name
  of its own for the value behind it. A slice `&p[e₁..e₂]` (core, [E-Slice])
  is a logical name of its own too, whose length is `e₂ - e₁`, at the terms
  of its bounds where it is made; nothing is known of its elements.
  A byte view `&bytes(p)` (core, [E-Bytes]) is a logical name of its own as
  well, a vector of `u8` whose length is `len(p)`; nothing is known of its
  bytes, and nothing of the text follows from them. The text that `as_text`
  gives (core, [E-AsText]) is a payload field, so a logical name of its own
  as well: the contract of the operation gives it the length of the bytes,
  and gives `at` as less than that length on `invalid`; the logic has no
  term for well-formed bytes, so neither alternative is excluded for any
  operand, a byte view included.
  An opening `&~open(p)` (core, [E-Open]) is a logical name of its own for
  the contents of the cell where it is made. Nothing is known of them
  there, whatever an earlier opening of the cell learned or wrote: every
  task that holds a borrow of the cell may have changed them since, and
  the loan rules end every borrow of them where the task waits, at an
  `await` and at the supervision of an `async boundary` (core, [L3] (a)).
  While the name lives it is read and written as a borrow that arrives as
  a parameter is, and a write through it gives the cell no new logical
  name. `cell(e)` and `contents(e)` are logical names of which nothing is
  known, the value of `e` included, and no formula mentions either or an
  opening (core, [C1]).
  The length of a text slice in bytes is the same difference under
  [P5]. The predicate `is_scalar_boundary(s, i)` has equal answers for
  equal text and position. Zero and `len(s)` are boundaries of `s`,
  including when `s` is itself a substring. Between them [A3] gives the
  answer for a string literal at a numeral, and nothing gives it elsewhere.
  `clone(p)` denotes the same term as `p`.
- **[I8] Functions.** `fn(ē)` denotes the body of `fn` with the argument terms
  in place of its parameters. Functions are not recursive ([W5]), so this
  ends. A function is transparent to the logic. A call `x(ē)` of a function
  parameter `x` ([W14] of the core) denotes, in the body of its control, the
  symbol `x` applied to the argument terms: the control is checked once, for
  every function it may be given, and the only fact about `x` is that equal
  arguments give equal results ([S5]). The application has no range and no
  declared interval of its own ([A1], [A9]): a formula may apply `x` to
  terms that no parameter type holds, where the body of the operand gives
  no value of the result type, as `(y ↦ y + 1)(255)` at `u8` gives 256; a
  name bound to a call of `x` has the range of its type, as every value
  term has. Where a formula of the control's signature is read at a call (its
  precondition by [P3], a condition by [I10] and [I12]), `x(t̄)` denotes the
  body of the operand given for `x`, with the terms `t̄` for its parameters:
  of the function by the rule above; of a lambda, with each name it captures
  as the term of that name at the statement of the call; and for a
  parameter of the caller passed on, the caller's own symbol. A decision on
  a control parameter is a decision on a pure operation ([I10]), with the
  symbols `alt_x` and `pay_x.a` of the parameter.
- **[I9] Writes.** A change to a place is a functional update of its root. For
  a place `y.π`, where `π` is a path of fields and indices, define

  ```text
  upd(t, ε, e)       = e
  upd(t, .x π, e)    = S {t.x₁, …, upd(t.x, π, e), …, t.xₙ}
  upd(t, [i] π, e)   = t[i ↦ upd(t[i], π, e)]
  ```

  Each of the following events gives `y` a fresh logical name `y′` on the
  histories `G` concerned, with the fact `G ⇒ y′ = upd(y, π, z)`:

  | Event | `z` |
  | --- | --- |
  | An assignment `y.π ← e` | The term of `e` |
  | Lending `&~y.π` to an operation | A fresh name. The contract's conditions read the parameter as `z` and `old` of the parameter as `y.π`. |
  | A write or a loan through a local borrow name | As above, for the place the name abbreviates |
  | A write or a loan through a borrow that is a parameter, a loop parameter or a payload field | The value behind it is renamed in the same way. Every root on which that borrow holds a loan gets a fresh name with no fact. |
  | `spawn … into x`, `await next(x)` | The set `x` is renamed, with the fact about `count` that the core gives ([TK6]). |
  | Entry to a loop | Every name that some event of the body, nested loops included, renames by a row above is renamed at entry. A place the body changes directly gets a fresh `z`, one for each such place, with a path through an index cut at the collection. A name that the row above renames with no fact gets none here. |

  What a body can change is read off its text and its loans: the places it
  assigns or lends exclusively, the values behind the exclusive borrows it
  writes or lends through, and the roots on which those borrows hold loans.
  The fields of `y` outside the places changed directly keep their facts
  across the event, the loop included.
- **[I10] Pure operations.** An operation is **pure** when its set of effects
  is empty, whether declared or inferred ([F3]), it is not `async`, no `run`
  occurs in its body, in the body of a control it calls, or in a named boundary
  it supervises, and no resource type occurs in its parameters or payloads
  (a type parameter counts as one, whatever kind its bounds name: the
  implementation that an instance calls may `run` a control, which the
  signature in the capability does not tell),
  and no type there holds a cell (core, [W16]): what an operation does with a
  cell it is given depends on the contents, of which no term speaks ([S3]),
  and none holds a promise or a future (core, [W17]): what `give` selects
  depends on whether the future is still there, and what `take` gives on
  another task. It neither changes nor
  observes the world, and no order of turns can reach it ([E-Turn]), so its
  alternative and its payload are functions of the values it was given. A decision at site
  `d` on a pure operation `f` with argument terms `t̄` (borrows as the values
  behind them, at entry) adds, for each alternative `a` with payload names `ȳ`,

  ```text
  d.a ⇒ alt_f(t̄) = a ∧ ȳ = pay_f.a(t̄)
  ```

  where the alternatives of `f` are distinct constants. Deciding the same pure
  operation on equal arguments twice therefore gives the same alternative and
  the same payload. For an extern control this is part of what its signature
  asserts, and the trust report lists it ([T5]); a host that answers a pure
  extern control differently on equal arguments is not faithful ([E-Host]).
  A decision on a control with callable parameters decides its instance
  (core, section 4.3): its symbols are those of the control together with
  the functions, controls and lambdas given for its callable parameters, and
  the terms of the names that each lambda captures are among its arguments,
  so that two decisions with different lambdas, or with one lambda that
  captured different values, are not taken for one.
- **[I11] Variants.** A decision at `d` on the variant `x`, or on a borrow of
  it, adds `d.c ⇒ x = V.c {ȳ}` for each constructor `c` with payload names `ȳ`.
- **[I12] Captured outcomes.** A capture records the terms of its arguments
  with the captured value. A decision on that value adds the conditions of the
  captured operation over those terms. Where the capture is not visible (the
  value arrived as a parameter or a payload), the arguments are fresh names:
  one for each parameter, of the type of the parameter, and for an `&~`
  parameter a second one for its value at completion. That there are such
  arguments is what makes a value one of the type: a capture gives no
  other, and the core asks the same of the arguments of the entry and of
  the answers of the host ([E-Host], section 8 of the core).
  The operation runs at the capture ([E-Capture]), so an `&~` argument has
  two terms in the record: its value at the capture, and a fresh name for
  its value at completion, which the place holds from the capture on
  ([I9]). Which alternative completed is not known there, so nothing else
  is known of the fresh name until the decision. The record belongs to the
  value and not to the name: a name that is bound or assigned a captured
  outcome has the record of that outcome, and a name that is assigned loses
  the record it had.
- **[I13] Formulas as values.** A Boolean expression that stands where a term
  is needed (an argument of a symbol or of an operation, a field, a payload)
  is named: a fresh name `b` of sort `Bool`, with the fact `b ↔ φ`.
- **[I14] Conditionals.** A conditional `? c → e₁ │ e₂` of type `bool` is the
  formula `(c ∧ φ₁) ∨ (¬c ∧ φ₂)`. Any other is named: a name `t` of the
  sort of its type, with the facts `c ⇒ t = t₁` and `¬c ⇒ t = t₂`, and no
  interval of its type, since in a formula its branches are terms of the
  integers ([I2]) and `t` may be a sum that no type holds. The facts define
  `t` in every model, so nothing is assumed that a run could refute. They
  make `t` a function of `c`, `t₁` and `t₂`, whose sort is that of the
  branches, so a conditional with the same three is the same name `t`
  wherever it is written: an
  obligation that repeats a bind, or two calls of one function, which
  is unfolded where it is called, name its conditionals once (RC56). A
  select `‽ c → e₁ │ e₂` (core, [E-Select]) has the same term: what it
  changes is which branches are evaluated, not its value.

## 5. The theory

`𝒯` is the set of axioms below. Each is true of the real values and operations
of the language, which is what makes the checker's reasoning sound. Free
variables range over all values of their sort, and for `Int` that is every
integer: a term may denote a sum that no type holds ([I2]). An axiom about an
operator of a type is therefore either true for all integers or guarded by its
operands lying in the range of that type. [A1] and [A9] differ in kind from
the rest. They speak about terms, and have one instance for each term they
apply to (section 6).

### 5.1 Integers and measures

- **[A1] Ranges.** A value term of integer type `τ` lies in the range of `τ`:
  `0 ≤ t ≤ 2ᴺ - 1` for `uN`, `-2ᴺ⁻¹ ≤ t ≤ 2ᴺ⁻¹ - 1` for `iN`, and
  `0 ≤ t ≤ usize.max` for `usize`. So does the result of a total operator of
  type `τ` (wrapping, saturating, bitwise, shift) whose operands lie in the
  range of `τ`. No other term has a range by this axiom: not the result of a
  checked operator, a product, a quotient or a remainder, and not a field of a
  constructor term or an element of an update term, which are whatever was put
  there.
- **[A2] Address width.** `2³² - 1 ≤ usize.max ≤ 2⁶⁴ - 1`. The constant is not
  fixed further, so a proof holds on every target whose addresses have between
  32 and 64 bits.
- **[A3] Measures.** `len` applies to vectors, strings and maps, and
  `0 ≤ len(t) ≤ usize.max`. `count` applies to task sets, with the same
  bounds; the core says how the task forms change it ([TK6]). A step that
  would make a length or a count greater than `usize.max` ends the
  execution instead (core, [E-Exhaust]), so the bound holds in every
  configuration that is reached, and a fact that adds one to a measure holds
  wherever the history goes on. A vector
  literal has the length it shows, `len([t₁, …, tₙ]) = n`, and the empty map
  has none, `len(∅) = 0`. A vector literal and `∅` in program text denote
  these terms, and the logic knows nothing else about a literal: its elements
  are whatever was put there, as for any constructor term. Different string
  literals are different values.
  `len` of a string counts the bytes of its UTF-8 text (core, [E-Text]),
  and a string literal has the length it shows: `len("…") = n`, where `n`
  is the number of bytes of the text that the literal denotes, with its
  escapes read. Where `is_scalar_boundary` ([I7]) is applied to a string
  literal and a numeral, its answer is the one that the bytes give: it
  holds at zero, at `n` and at the first byte of each scalar, and at no
  other position. The logic knows nothing else of a string literal. A
  position that is not a numeral has what [I7] says of every text, and no
  byte and no scalar of a literal is a term.

### 5.2 Structs, variants and vectors

| | Axiom | True because |
| --- | --- | --- |
| **[A4]** | `S {t̄}.xᵢ = tᵢ` and `t = S {t.x₁, …, t.xₙ}` | A struct value is the tuple of its fields |
| **[A5]** | `V.c {s̄} ≠ V.c′ {t̄}` for `c ≠ c′`; `V.c {s̄} = V.c {t̄}` implies `s̄ = t̄`; `t is c` holds for exactly one constructor `c` of the type of `t`, and then `t = V.c {ū}` for some `ū` | A variant value is one constructor applied to its fields |
| **[A6]** | `len(t[i ↦ e]) = len(t)`; `0 ≤ i < len(t)` implies `t[i ↦ e][i] = e`; `i ≠ j` implies `t[i ↦ e][j] = t[j]` | Replacing one element changes that element only. A write is made only at an index proved in range. |

Vectors have no other axioms. Two vectors with equal lengths and equal elements
are not known to be equal, and an operation that changes a vector's shape tells
the logic only what its contract states. The term `t[i]` with `i` out of range
denotes a value of the element type that depends only on `t` and `i`
([E-Formula]).

### 5.3 Operators the fragment interprets in part

- **[A7] Division by a constant.** For a literal `k ≥ 1`, with `q = t ÷ k`:

  ```text
  t ≥ 0  implies  k·q ≤ t ≤ k·q + (k - 1)
  t < 0  implies  k·q - (k - 1) ≤ t ≤ k·q
  t mod k = t - k·q
  ```

  The two cases are told apart by the one row `0 ≤ t` and its complement.

  Division by `-k` is `-(t ÷ k)`, and `t mod (-k) = t mod k`.
- **[A8] Division by a term.** With `q = div(s, t)` and `r = rem(s, t)`:

  | When | Then |
  | --- | --- |
  | `t ≥ 1`, `s ≥ 0` | `0 ≤ q ≤ s`, `0 ≤ r ≤ t - 1`, `r ≤ s` |
  | `t ≥ 1`, `s ≤ 0` | `s ≤ q ≤ 0`, `-(t - 1) ≤ r ≤ 0`, `r ≥ s` |
  | `t ≤ -1`, `s ≥ 0` | `-s ≤ q ≤ 0`, `0 ≤ r ≤ -t - 1` |
  | `t ≤ -1`, `s ≤ 0` | `0 ≤ q ≤ -s`, `t + 1 ≤ r ≤ 0` |

- **[A9] Products.** Every integer term has a **declared interval**, each end
  of which is a literal or absent. It is computed from the term as section 4
  produces it, before the procedure rewrites anything. A literal is its own
  interval. A value term has the bounds of its type that are literals (so a
  `usize` has the lower bound 0 and no upper bound), and a measure has the
  lower bound 0. The other intervals follow from those of the operands, and
  an end exists when the ends it is computed from exist:

  | Term | Interval, for operands in `[a, A]` and `[b, B]` |
  | --- | --- |
  | `-s` | `[-A, -a]` |
  | `s + t`, `s - t` | `[a + b, A + B]`, `[a - B, A - b]` |
  | `k·s`, for a literal `k` | `[k·a, k·A]` for `k > 0`, `[k·A, k·a]` for `k < 0`, `[0, 0]` for `k = 0` |
  | `s ÷ k`, for a literal `k ≠ 0` | `[a ÷ k, A ÷ k]` for `k > 0`, `[A ÷ k, a ÷ k]` for `k < 0` |
  | `s mod k`, for a literal `k ≠ 0`, with `m = \|k\| - 1` | The lower end is `0` if `a` exists and `a ≥ 0`, and `-m` otherwise. The upper end is `0` if `A` exists and `A ≤ 0`, and `m` otherwise. |
  | `mul(s, t)` | The least and the greatest of `a·b`, `a·B`, `A·b` and `A·B`, when all four ends exist; no end otherwise |
  | A conversion of `s` | `[a, A]` |

  Every other term (a quotient or remainder by a term, the result of a total
  operator, any other application) has no bounds. The interval of a
  remainder is deliberately no finer than the sign of its dividend allows:
  the declared interval is read off the text, and what the facts add comes
  from the instances. For `w = mul(s, t)`, with `s` in `[a, A]` and `t` in
  `[b, B]`, the instances are those of the four below whose two bounds
  exist:

  ```text
  w ≥ a·t + b·s - a·b        w ≤ A·t + b·s - A·b
  w ≥ A·t + B·s - A·B        w ≤ a·t + B·s - a·B
  ```

  Each is linear, since the bounds are literals. They follow from
  `(s - a)(t - b) ≥ 0` and its three companions. For unsigned operands they
  say that the product is not negative and is at most `A·t` and `B·s`.
- **[A10] Bit operations.** `t ≥ 0` implies `0 ≤ and(s, t) ≤ t`, and the same
  with the operands exchanged. A right shift of a non-negative value by a
  literal `k` is `÷ 2ᵏ`. Both hold for all integers. The other bit operations
  have only the range that [A1] gives them.
- **[A11] Wrapping and saturating addition and subtraction.** With `m` the
  number of values of the type (`usize.max + 1` for `usize`), and for operands
  that lie in the range of the type: the wrapping result is `s ± t + j·m` for
  one `j` among `-1`, `0`, `1`. The saturating result, for any operands, is
  `s ± t` if that lies in the range, the upper bound if it is above, and the
  lower bound if it is below. Wrapping and saturating multiplication have only
  the range that [A1] gives them.

The axioms of 5.3 are a list, and the list is part of the language version.
Adding an axiom makes more programs provable and breaks none. Each axiom is
also a property test of the phase 2 fuzzer, against the oracle's arithmetic.

## 6. Entailment

Entailment is defined by a base logic and a set of instances. Both are fixed
here, so that two compilers cannot disagree about a program.

- **[J1] Base logic.** Linear arithmetic over the integers, equality, and
  uninterpreted sorts and symbols, with the constructors, fields and tests of
  [A4] and [A5]. A structure gives `Int` and `Bool` their standard meaning,
  every other sort a non-empty set, and every constructor, field, measure and
  symbol a function. Two parts of [A4] and [A5] are not in the base logic
  and come only as the facts and instances that this document names: that a
  value of a variant type is one of its constructors applied to fields holds
  where a decision took the value apart ([I11]), and `t = S {t.x₁, …, t.xₙ}`
  is an instance of [J3]. So nothing is known of which constructor a variant
  value has before a decision on it, even where its type has one
  constructor, and two values of a struct without fields are not known to be
  equal.
- **[J2] Terms of a query.** A query at a statement is made from `Ω`, from
  every fact that the body and the bodies around it have added to `Ψ` up to
  that statement, and from the formula asked about. Its terms are all the
  terms in those, with their subterms. No fact is left out because it looks
  irrelevant.
- **[J3] Instances.** The instance set of a query is the least set that holds:
  the range of every term to which [A1] gives one; [A2]; [A3] for every
  measure term; the length of [A3] for every vector literal and every `∅`
  among the terms, whether or not the query applies `len` to it; the length
  of [A3] for every string literal among the terms, where a term of the
  query is the measure of a text, `len(t)` with `t` of the sort `string`
  (without such a term the length of a literal meets nothing: it is the
  measure of the literal alone, and [S5] gives it to a term equal to the
  literal only where that term has a measure); the answer of [A3] for every
  string literal among the terms
  at every numeral to which the query applies `is_scalar_boundary`, whatever
  text it applies it to, so that a text equal to the literal has the
  literal's answer by [S5]; the instance
  of [A7] to [A11] for every quotient, remainder,
  product and other operator application; the first two parts of [A6] for
  every update term `t[i ↦ e]`; and the frame part of [A6] for every update
  term together with every term `j` that the query uses as an index on a
  vector of the same sort; and the second part of [A4] for every two terms
  of one struct sort, each a constructor term or a term whose every field
  the query applies. The terms of an instance count as terms of the
  query. The set is finite: an instance adds elements of vectors, and never
  an update term or an index.
- **[J4] Entailment.** [N1] and [N2] hold when no structure of the base logic,
  with a truth assignment `h` to the atoms and a valuation `ν` of the logical
  names, satisfies the formulas of the query together with its instances. An
  interpretation, as the core uses the word, is such a structure with `h` and
  `ν`.
- **[J5] Exactness.** The compiler answers yes when the entailment holds, and
  only then. Whether a program is accepted is therefore a property of the
  program and the language version. It does not depend on heuristics, on the
  order of a search, on which facts an implementation chose to look at, or on
  which release of the compiler is used. An implementation may leave facts or
  instances out of its work only where that cannot change the answer.
- **[J6] Determinism.** The answer, the certificate and the counterexample are
  functions of the program text. Nothing depends on time, on the machine, or
  on the order in which a hash table is traversed. A compiler may bound its
  work by a count of steps. Exceeding the bound is reported as a limit of the
  compiler, with the query that exceeded it; it is neither a yes nor a
  counterexample, and raising the bound never changes an answer already given.

Soundness needs only that every instance is true of real values, which
section 5 argues family by family. Exactness is achievable because the base
logic is decidable: there are no quantifiers, the instance set is finite, and
what remains is linear integer arithmetic with uninterpreted functions and
free constructors. The worst case is exponential. Section 7 says why the
common case is small.

The instances also decide the axioms as general statements, with one
exception that is deliberate. [A9] bounds a product by the declared intervals
of its operands as they are written, and by nothing else. So a product is
proved to fit by the types of what is multiplied, or by a fact the program
states about that product. An earlier statement of the same body that
multiplies the same values contributes its instance, by [J2]; that is part of
the definition, and the same in every compiler.

## 7. Reference procedure

A compiler may use any procedure that meets [J5] and [J6]. This is the reference
one. It is the arrangement of a lazy SMT solver, with the binary decision
diagram the checker already keeps for histories in place of a SAT solver.

A query is the question whether `Ω ∧ Ψ ∧ Q` has an admissible interpretation,
where `Q` is `¬F` for [N1] and `G ∧ ¬φ` for [N2]. The entailment holds exactly
when there is none.

1. **Translate and instantiate.** Program text becomes terms by section 4. The
   instances of [J3] are added.
2. **Canonical atoms.** A linear comparison becomes `Σ aᵢ·uᵢ ≤ b` over atomic
   terms `uᵢ` in a fixed order, with integer coefficients that have no common
   factor. A strict comparison is tightened: `e < b` is `e ≤ b - 1`. An
   integer equality is the pair of its two inequalities, so a disequality is a
   disjunction and becomes a case split of the Boolean structure. An atom and
   its negation share one Boolean variable. Other atoms stand as they are, with
   their arguments in canonical form.
3. **Boolean abstraction.** With each theory atom as a Boolean variable beside
   the history atoms, the query is one Boolean function. Build its diagram.
   The crate places a site guarded by a single history atom in the same
   group as the site of that atom. It visits the parent before its children,
   preserving declaration order among siblings and roots. A counterexample
   lists the selected alternatives in program order ([M2]).
4. **Candidates.** If the diagram is false, answer yes. Otherwise take a path
   to true. It assigns some atoms; the theory literals among them are the
   candidate.
5. **Theory check.** Decide whether the candidate's literals can hold together:
   congruence closure for equalities and symbols; the simplex method over the
   rationals for the linear rows, one variable for each class of atomic integer
   terms; rounding and splitting for integrality; and a split on `s = t` for
   integer arguments of symbols that the arithmetic leaves undetermined.
6. **Learn or stop.** If the literals cannot hold together, the subset the
   refutation used is a **theory lemma**: not all of these at once. Conjoin it
   with the diagram and return to step 4. If they can, the candidate and the
   model are a counterexample: answer no.

The procedure ends: the atoms are finite, each lemma removes at least the
current candidate, and the integrality step is required to be a method that
decides linear integer arithmetic without assuming bounds, since a product or
a quotient by a term may have none. The Omega test is one. Branching within
the bound that the small-model property of integer programs gives is another.

**The integrality step of the crate in `v2/`** (`lia.rs`) is such a method.
It replaces a variable that an equality defines, removes a variable
whose coefficient is a unit on one side by adding up its bounds, rounds every
row it derives, looks for a model along the splits it prefers, and adds the
rounded sum of two rows where rounding says more than the rows did, in
rounds, with a search for a model after each. A preliminary split search
may spend at most 4,096 steps. If it spends them, the Omega test takes the
original rows and the smaller of 4,096 steps and half the remaining steps.
An undecided test yields
the rest to the search, which resumes with the bounds from before the
interrupted split. After the rounds, the Omega test also gets half the
remaining steps if the rows still have no answer. In an equality
without a unit coefficient it changes a variable for a new one, which is a
sum of the terms, until a coefficient is a unit. For a variable that no
side bounds with units it splits on each bound of one side, at a distance
that the coefficients fix. Beyond the split, the bound holds with less than
that distance to spare: with one of so many equalities, the splinters, and
each is decided on its own. Where every bound has that distance to spare,
the sums of a bound of each side, in which the variable is gone, leave an
integer for it, and the method goes on without the variable. The variable
it removes next is one without splinters where there is one, else the one
whose sums add the fewest rows to those they replace, and then the one
with the fewest splinters: a removal with few splinters can multiply the
rows, and every row is read again below it (finding RC38 of the review). Every answer
of the step is right: a yes has a proof that the kernel validated, and a no
has a model that was evaluated. The count of steps of [J6] still ends a
search that is too long, and such a query is reported as the compiler's
limit: the number of splinters grows with the coefficients, so the step
ends on every set of rows and is not fast on every one. Where the test
runs out of its steps, the splits go on with the other half, and leave the
branch they prefer a number of times that is raised step by step. The
first tableau splits on the earliest fractional atomic term. After adding
rounded sums, and during the final search with turns, the search starts
at the other end of the same term order. This can refute a narrow quotient
before trying many fractional values of an input.

**The search of the crate** (`facts/search.rs`) takes the premises as it
needs them. It begins with the goal and `Ω`. The rows of a candidate are
those on its path in the diagram, and those that the premises give it. A
candidate that has a model is completed to a model of every term of the
body, and the search looks at each fact and each instance that this model
fails. From then on it asks the premise what it says of a candidate, whose
history and rows decide a part of it:

- A premise can leave the candidate no choice: an equation of its history,
  the range of a name, an instance of [S5] whose premise the rows give. The
  rows that it says are then rows of the theory check, each with its reason:
  the premise, and the rows of other premises that it needed. More rows can
  leave another premise no choice, so this is repeated until none has more
  to say.
- A premise can fail. It joins the diagram, with the premises behind the
  rows that it needed.
- A premise can leave a choice. Where a model fails it, the model has the
  choice: the candidate takes the other rows of the premise as they are in the
  model, one after the other, until the premise says the rest. The theory
  check has the rows again then. An instance of [S5] for two elements says
  that they are equal where the vectors and the positions are. If the model
  has both equal, the candidate takes that, and the premise gives the equality
  of the elements.

The rows of a candidate can be refuted in several ways. In a chain of
definitions with a bound of each name, every bound refutes them together with
the definitions up to it. The search takes the refutation that stays nearest to the rows on the
path of the diagram, where two rows that mention one term are neighbours: it halves
the distance and asks the theory check again. A lemma from the far end of the
chain excludes one combination of its histories, and the nearest excludes them all
(finding RC64).

When the theory check refutes the rows, the lemma joins the diagram, and
with it the premises behind the rows of the lemma, and no others. The
diagram has then what excludes the candidate. A premise that no refutation
rests on stays out, and so does its size: the diagram of ten definitions
of a count and ten of a length has every combination of their histories,
and a question often needs the few of one history (finding RC58 of the
review). The certificate names what the diagram has, as before.

Before the rows of a candidate are checked, the instance of every term that
they mention is asked, and joins the diagram if it leaves a choice:
the range of a name, the band of a quotient ([A7]), the planes of a product
([A9]). Without them a candidate can name a quotient or a product with
nothing that bounds it, and the theory check looks among unbounded rows
for an integer point that the instance would have bounded or excluded at
once: a candidate of 189 rows was decided neither by the Omega test nor by
the splits in 40 million steps (finding RC35 of the review). An instance
is true, so this changes no answer, only the candidates.

No premise joins the diagram because a model failed it. The search did that
with those that leave a choice until 24 December 2026, and a few hundred
instances of [S5], each of four to six nodes, made one diagram of all their
cases (finding RC60).

When the diagram has grown by one sixteenth of the question's step allowance,
the search can retry from the goal and `Ω`, with the steps still available. On
the retry it chooses a satisfying path with the fewest true history atoms and,
among those, the fewest tested variables. Equal lengths prefer the low edge
([M6]). A short path can leave an unrelated choice or arithmetic row out of a
candidate. The diagram records the two counts for each new node from the
counts of its children. All attempts can use already proved lemmas. The retry
can prove the goal with a small subset of the premises. A counterexample must
satisfy them all ([M1]). Each new node of a search conjunction costs a step of
[J6], including the nodes of an unfinished conjunction. Only completed
subdiagrams enter the cache.

**A question whose model no report shows.** Most questions of [N1] ask whether
a history is feasible, and a yes is a model that nobody sees. Three things
make them cheap (finding RC60):

- A model that the search found with the premises of now answers every other
  question that it satisfies. It was evaluated in all of them ([M1]), and the
  question is evaluated in it. When a premise is added this ends for the
  models found before it.
- The search first looks for a model alone, with half of the steps and at most
  one thirty-second of them as nodes. It begins at the last earlier model that
  satisfies the goal, or else at the last one, and follows its alternatives
  and its rows wherever the diagram leaves that open: a statement adds a few
  premises, and the model of the statement before it holds in all others. [M6]
  asks for a short history only of a counterexample that is reported.
- In that search a refutation joins one thing to the diagram: that the
  alternatives and the rows it rests on, of those that the path or a model
  chose, do not hold together. The premises and the theory say so. Of the
  premises only those of a single term join, so the diagram stays small. If it
  leaves no path there is no model, but the diagram does not name the
  premises, so the search goes on as for any other question and makes the
  proof.

**`Ω`** is part of every question. The body makes it one formula and conjoins
that with the goal. Taken after the goal, formula by formula, each one makes
the diagram above its site anew, for each question. The conjunction by itself
can be the larger of the two, since a goal excludes histories, so the body
makes it with as many nodes as the questions without it have made, and no
more. A certificate names the formulas of `Ω` as before.

What the search adds depends on the model, so the completion
(`facts/completion.rs`) makes the model as values are. A quotient, a
remainder and a product are what their operands make them. A value of a
sort without arithmetic is, in a structure of [J1], an element of a set,
and the crate writes it as a number that says only which element it is.
The theory check sees such terms only in rows that say two of them are
equal, or which of two is the smaller, and answers with one number for all
that no row keeps apart. The completion gives them the numbers of their
contents instead: a constructor term, a vector literal and a string
literal have one number for one content and another for every other
content, in an order that the rows of the candidate hold in, and a field,
a length and a tag are those of the constructor term that has the number.
A struct of which every field is a term of the body has the number of those
fields too, whether it is a name, one of several that the rows make equal,
or a struct within a struct: with another number for it a model fails the
extensionality of [A4] for every two of one content. A vector that a write
made is the vector before it but for one element ([A6]). It has a number of
its own for each vector, position and element, and its length and its other
elements are those of the vector before it, whichever of the two a row speaks
of. With one number for all such vectors a model fails the instance of every
write and the congruence of the elements of every two, and each of these
leaves a choice: sixteen conditional writes to one vector reached the limit of
[J6] (finding RC58).
With one number for two contents a model fails, for every two constructor
terms with different arguments, the instance that says equal terms have
equal arguments ([A4], [A5]). A search that added all of those for a body
with a dozen such terms built a diagram of more than a million nodes, and
gave no answer in two minutes (finding RC22 of the review). A name of such
a sort that no row of the candidate speaks of has a number of its own,
apart from every other, unless a definition or the fields of a struct give
it one. With one number for all of them, `count` of every two versions of a
task set with different counts failed the instance of [S5], and a body
that awaits a set a dozen times added thousands of such premises (finding
RC34). A task set has a sort of its own for each producer, as [S3] has it.
The crate had given it none, so its count was paired with the length of
every string, vector and map.

Two properties keep the work small. Step 2 settles most obligations of ordinary
code in step 3, as in section 2.1: a test and the obligation it serves are the
same atom. And a theory lemma is true in every structure, so the lemmas learned
for one query of a body are kept for all the others; a body is checked against
one growing set.

## 8. Certificates

- **[V1]** Every yes carries a certificate. The compiler accepts an entailment
  only after its **kernel** has validated the certificate. The kernel shares no
  code with the search, and it is given the query by the checker: the goal,
  the premises and the terms as the checker wrote them, and not as the search
  reports them. A defect in the search can therefore cause a rejection or a
  compiler error, and cannot cause a wrong acceptance.
- **[V2]** A certificate holds the query, the axiom instances used, and the
  theory lemmas, each with a proof. An instance is given by its name: the
  axiom, and the terms it is applied to. The kernel checks that each instance
  is an instance by making its formula from the name. It validates each
  proof, and then recomputes the Boolean step: the conjunction of the query,
  the instances and the lemmas is false. That step needs no evidence, because
  it is a function of formulas the kernel already has. A term that only an
  instance speaks of ([J3]) is a term of the query like any other. What the
  theory says of it by its type, it says by the type that section 4 gives the
  term, and the search has no say in that.
- **[V3]** The proof of a lemma refutes a set of literals. It is a tree of
  these steps, and every branch must close:

  | Step | Derives | The kernel checks |
  | --- | --- | --- |
  | Row | A row `e ≤ b` or `e = b` from a literal | That the literal has that canonical form |
  | Chain | An equality `s = t`: a sequence of links, each a literal, an instance, or congruence (`g(s̄) = g(t̄)` from `s̄ = t̄`). A literal `q(s̄)` is the link `q(s̄) = true`, and `¬q(s̄)` is `q(s̄) = false`. | Each link. An integer equality may be used as a row. |
  | Combine | A row, as a sum of earlier rows with integer multipliers, non-negative for inequalities | The sum |
  | Round | From `e ≤ b`, where the coefficients of `e` have the common factor `g ≥ 1`: `e/g ≤ ⌊b/g⌋` | That `g` is positive and divides the coefficients, and the floor |
  | Split | Two branches, with `e ≤ n` and with `e ≥ n + 1`, for a linear term `e` and an integer `n` | That `e` has integer coefficients; the two cases then cover every integer value |
  | Merge | The equality `s = t` from the rows `s - t ≤ 0` and `t - s ≤ 0` | The two rows |
  | Close | The branch, by a row `0 ≤ b` with `b < 0`, by an equality that contradicts a disequality literal, or by an equality between different constructors, different literals (`true` and `false` among them) or different alternatives of one operation | The contradiction |

  Combine with Close is Farkas' lemma, and suffices whenever the rows have no
  rational solution. Round is the Chvátal–Gomory cut; with Combine it is
  complete for rows that have rational solutions and no integer one. Split is
  admitted because it is often shorter.
- **[V4]** The kernel validates the proof of a query. It does not validate that
  the query is the right one for the program: the translation of section 4 and
  the checking rules of the core are outside it. Those are covered by the
  differential tests of phase 2 against the oracle and by the mechanization
  that decision D6 sets out.
- **[V5]** Certificates are written out on request, in a documented text
  format, so that a second checker can read them.

- **[V6]** The certificate of a policy (core, section 7.9) is a table that the
  rules of that section leave as it is. The kernel is given the policy, the
  control that it is required of, and a **skeleton** of each body. These are
  the question, which the checker writes, as in [V1]. A skeleton has, for
  each statement that matters to a policy, its guard over the history atoms
  and what it does: an operation that runs, with the lines that a policy can
  have for it, the body that it enters, the atom of each alternative, and
  whether it may fault; the supervision of a boundary; a loop, with the atoms
  of its body; a lexical boundary; or where the run goes from there. A
  statement in which no operation completes is left out.

  An `await` and the supervision of an async boundary have the histories on
  which a task set is available there, and those on which one is whose
  producer `faults`.

  The search gives the table. It names the bodies that are silent, and each
  body and state in which the body can begin, and has for each of these the
  formulas `H(q)` of its loops and its summary. For tasks ([PL5]) it has the
  two relations `Wₛ` and `Wᵣ`, a pair of states wherever the rules have one, and
  for each beginning who else can have turns there: nobody, spawned threads,
  or any thread. The formulas `Lᵢ(q)` are not
  in it. They follow from the rest in one walk through the body, in order, and
  the kernel makes that walk for each beginning. It asks no search, and
  checks that what each rule adds is in the table:

  - the control begins in the first state of the policy, and each body that a
    walk enters in a state begins in it;
  - `Rᵢ(q) → H(q)` where a loop begins, and `Θ ⊨ Rⱼ(q) → H(q)` at each `↑ ℓ`. The
    second rests on an entailment where the diagrams do not show it. `H(q)` names
    no atom of the body of its loop, and only atoms that a statement before the
    loop decides or names, or one of the body names, whether that statement can
    run or not. So it does not name the atoms of the loop itself, of which `Θ`
    says more at `↑ ℓ` than holds in the next iteration;
  - each way in which a body ends is in its summary, with its state;
  - no step in a body that is named silent has a line in the policy, and each
    body that it enters is named silent;
  - each turn that ends or is cut where others can see it, each completion of
    an awaited operation there, and each end of a member is in the relation of
    its thread. What `J` leads to the kernel finds from these.

  A state, a triple or a round can be left out where its histories cannot
  happen, and each obligation of [PL6] says that some cannot. In both cases
  the formula of the histories is `⊥`, or it implies the negated goal of an
  entailment of the same body that the kernel has validated by [V2]. The
  kernel does not ask whether the table is the least: one that holds more can
  only refuse more. That the skeletons are the right ones for the program is
  outside the kernel, as in [V4].

  That no other thread is there is an entailment too: the histories on which
  a set is available are left out where they cannot happen. The crate has the
  rules for controls without tasks since 25 December 2026 and those for tasks
  since the day after, and its kernel has both.

  *A behavior* ([PL8]) has the certificate of a policy, and the question says that
  it is one. Its machine has the lines that are written: where there is none, and
  where a line does not list a way to complete, the kernel takes `⊥`. The
  skeletons are the same. They name the control of the set at a `next`, a `spawn`
  and a `cancel`, which a policy has no line for and passes over. The table has no
  relation `Wₛ` or `Wᵣ`, and nobody else at any beginning. In their place a summary has
  the states in which its body may wait, and the walk checks that each wait puts its
  states there.

  *A policy that a type of resource keeps* ([PL7]) has a certificate of its
  own kind. The question is the policy and, for each body of the program, run or
  not, a **flow**: the followed places of the body, with the block whose end ends
  each; the followed places of its parameters, in order; the bodies that it
  enters; and for each statement that matters its guard and the moves of its
  operands from place to place, and what it does. An operation has what it is
  given (the parameter place, the lines for it, the places that the operand may
  be or be a borrow of, and whether it is given by value, exclusively or
  shared), who runs it, and for each alternative the atom, the moves, and the
  places of the payload.

  The table has the states of the stores, and a **beginning** for each body
  and each parameter place and state in which it is given a resource there. A body
  into which a resource comes from outside, out of a store, from the host or in
  the payload of a body that it enters, has one more, for all of these
  together. Each beginning has the formulas `H(π, q)` of its loops and its
  summary: the exits, each with the alternative, where the resource is and its state; the states at a fault,
  those that a stop can find, those in which each parameter place of a named boundary has it for the
  contingency; and whether the body puts the resource into a store.

  The kernel finds the entries itself, from the bodies that each body enters,
  and with them the bodies that are run. It walks each beginning as above, and
  checks that this is in the table:

  - a beginning for each parameter place of an entry, in the first state, and
    the first state for the stores if an entry is given one; a beginning of a
    body that is run and into which a resource comes from outside;
  - a beginning for whatever a statement gives to a body on a history that can
    happen, and for the contingency of a named boundary one for each state that its work
    keeps;
  - each state in which a resource is put into a store, or is while it is lent
    from one;
  - each exit, fault, stop and state kept of a beginning, and that it is stored;
  - `R(π, q) → H(π, q)` where a loop begins, and `Θ ⊨ R(π, q) → H(π, q)` at each
    `↑ ℓ`, with the same condition on `H(π, q)`.

  A walk follows what one parameter place gives and nothing that is behind
  another one. Before the walks the kernel checks that a flow names only
  places, atoms, blocks and bodies that are there, that each block but the
  first is entered by one statement, and that nothing moves into a parameter
  or behind one. The crate has this since 26 December 2026.

The kernel is integer arithmetic of unbounded size, a congruence check, a
matcher for the axiom list, and the diagram. It needs no search and no
rationals, since multipliers are integers.

**The kernel of the crate in `v2/`** (`kernel.rs`) is the integers, a matcher
for the axiom list, and a diagram of its own, into which it copies the
checker's formulas. Of the rest of the crate it uses the data that the search
reads too (terms, rows, proofs) and has its own arithmetic on them. A
certificate in memory holds what the search found: the positions, in the
checker's lists, of the premises it used; the names of the instances; and the
lemmas. The kernel reads the goal and the premises from the checker.

It has no congruence check, because the crate has no Chain step. For every
two applications of one symbol among the terms of a query, the search adds
the instance "`s̄ = t̄` implies `g(s̄) = g(t̄)`", and the kernel makes that
instance from its name as it makes any other. For symbols this decides the
same entailment, since the terms of a query are finitely many. A proof
therefore uses Row, Combine, Round, Split, and Close by a row `0 ≤ b`; Chain,
Merge and the other forms of Close do not occur.

For [A4] and [A5] the crate has instances of two terms together: the
argument of a constructor term is the field of an equal value; constructor
terms are equal exactly when their arguments are, and different for
different constructors; and two values of a struct are equal when their
fields are, for values whose fields the checker wrote. It writes them for
every struct value that a formula compares. For [A6] the crate has the
instances that [J3] names. Every instance is true of real values, and the
instances decide each axiom as a statement of a program: the tests of slice
2 hold both against the oracle (section 12.4 of the
[oracle document](oracle.md)). One thing they do not decide (review finding
RC26, open). That a value of a variant type is of one of its constructors,
and that a struct without fields has one value, is known in the crate only
of a value that a decision has taken apart ([I11]). [J1] entails both of
every value, so there the crate answers no where the entailment holds.

A literal is a term of its type. `[]` at two types is two terms, and so is
`∅`; `[1, 0]` is another term than `[true, false]`. Every term so has one
sort, and a value of one type is never the same number as a value of
another.

The crate reads a component of a name through the definitions that give the
name its value. Where histories meet, [N5] gives a name a new logical name,
which equals on each of them the one that was current there, and [I9] gives it
one for a change to a place. A field that no change touched is then the same
term on all those histories, and so is the length of a vector of which only
elements were replaced ([A6]). An exchange or a block move that hits gives its
vector a new name too, and its contract keeps the length (core, section 6.6), so
the length of that name is the length of the vector before it. The crate writes that term for the component of
the new name. Where the values of a name differ in a component, the crate states
it for each history, as the definitions entail it. A name is current on the
histories of its definitions and on no others ([I1]), so the terms are equal
wherever a formula of the query speaks of them, and the answer is that of [J4].
A component to which [A1] gives a range is not replaced by a term without one.
Without this the search establishes the equality again for each combination of
the histories that met, and seven conditional writes to one vector reached the
limit of [J6] (finding RC58). `v2/tests/reads.rs` proves every such reading of
its programs from the definitions, the axioms and what those two contracts say,
with a certificate for each.

A number to which several histories give a value is bounded by what the values
have in common. The crate writes each value as a sum of terms and a constant,
going through the names whose own bounds it knows, the lengths of literals ([A3]) and what each operation says
of the length that it leaves ([B5]). Where the sums agree but for the
constant, the name is at least the sum with the least constant and at most the one with the
greatest, on every history on which it is one of the values and the names in that value are
current. Where they do not agree, the types of their terms ([A1], [A3]) can still give constants. Unless
the type of the name says as much, the checker has this proved before its next question, from
the facts that give the name its values and the bounds stated before, and the kernel validates the certificate ([V1]).
Then it is one more premise, which the search asks beside the range of the term (section 7). An
error in a bound can so cost an answer and cannot change one. A count to which `n` conditions may each
add one is so at most `n` more than it was. Without this a question about it had a case for
each combination of the conditions, and twelve reached the limit of [J6]
(finding RC64). A bound follows from the premises, so the answer is that of [J4].

The symbols of [I10] are written for a built-in operation only where a body
decides it at more than one site, and never for `swap` and `slide`. A symbol at one
site stands in no other fact. The two moves give no payload, and which alternative
they select follows from the indices and the length, which their contracts state.
Leaving these out changes no answer.

The text of [V5] is described in section 10 of the
[oracle document](oracle.md). It holds the tables of a body (history atoms,
terms, rows, formulas) and, for each question, the goal and the premises as
formulas, the names of the instances and the lemmas with their proofs. What
reads it needs neither the program nor the checker. The crate has a reader
that gives a text to the kernel.

The frame instance of [A6] speaks of an element `t[j]` that the program
may not mention, and the crate gives that term no range. The kernel grants
what the theory says of a term by its type, by its declared interval or by
the number of its constructors only for a term that the checker wrote, and
the search does not always know the type of such an element (finding RC17).
[J3] has the range, and leaving it out cannot change an answer ([J5]). The
term stands only in instances of [A6] and of [S5], and there only as a side
of the equality that the instance concludes. So all that a model says of it
is which other elements it equals. Where one of those is a term of the
program, that term has the range, and the equality carries it over. Where
none is, the elements that are equal can be given any value of the type
together, and the model is a model with the range as well.

## 9. Counterexamples

- **[M1]** Every no carries a model: a history, the values of the logical
  names, and the values of the symbol applications and measures it relies on.
  Before reporting, the compiler evaluates the query in the model. A no is
  checked evidence as a yes is.
- **[M2]** The report gives the obligation and where it arises; the history, as
  the alternatives taken at the sites reached, in program order; and the values
  of the program names the obligation depends on. A name that has no value on
  that history is left out, and so is one whose scope has ended. A name of a
  data type has no value that the model holds ([M7]): the report gives its
  length, where the model has one, and nothing else of it.
- **[M3] Assumed values.** A value the model chose for a symbol application is
  marked as assumed. The compiler then computes the real operation on the
  model's arguments where it has one (a product, a wrapping sum, a function of
  the standard library). If the real result differs, the report says that the
  failure depends on an operator the checker does not interpret, and names it.
- **[M4]** In a loop body the model is a state at the start of one iteration.
  The report says so, as in section 2.3.
- **[M5]** A failed obligation is reported and then assumed, so that each
  report stands for a different missing fact.
- **[M6]** The counterexample is deterministic ([J6]). The compiler should
  prefer a short history and small values; it need not find the smallest.

- **[M7]** A model may hold two vectors, strings or maps that it treats as
  different although they agree in length and in every element the program
  mentions, because the logic does not derive equality from contents. The
  report then says that the checker cannot conclude the two are equal, and
  names the terms. It does not print contents it does not have.

A counterexample is always a model of what the program states. It is not always
a state the program can reach, and there are four reasons: an operator the
fragment does not interpret ([M3]); a host contract that says less than the
host does; a loop or a control that states less than it maintains ([M4]); and
the equality of [M7]. The first three are repaired by writing the missing fact
down: as a precondition, a condition on an outcome, an invariant, or a
decision (section 11).

## 10. Worked examples

### 10.1 Binary search, in full

The program and its core form are in the [core calculus](core.md), section 2.
The names are `source`, `start`, `count`, `half`, `middle` and `usize.max`,
with `n` for `len(source)`. The rows available in the loop body, each with the
histories it holds on:

```text
I   start + count - n       ≤ 0      ⊤          the invariant
H   -half                   ≤ 0      ⊤          range of half
C   -count                  ≤ 0      ⊤          range of count
N   n - usize.max           ≤ 0      ⊤          range of len
A   2·half - count          ≤ 0      ¬z.true    half = count ÷ 2
A′  count - 2·half - 1      ≤ 0      ¬z.true    the same
E   middle - start - half   = 0      ¬z.true    the bind at 4
B   1 - count               ≤ 0      z.false    count ≠ 0, with C
```

`B` is not a fact as written. The test gives `count = 0` as the atoms
`count ≤ 0` and `¬(count ≤ -1)`; `z.false` asserts that one of them fails; the
range of `count` asserts the second. So `¬(count ≤ 0)` holds, which is `B`, by
the Boolean step. [K5] makes `¬z.true` and `z.false` the same histories.

Each obligation is refuted by adding its negation `G` and combining:

| Statement | Obligation | Negation `G` | Combination giving `1 ≤ 0` |
| --- | --- | --- | --- |
| 2 | `start ≤ n` | `n + 1 - start ≤ 0` | `I + C + G` |
| 3 | `0 ≤ count ÷ 2` | `half + 1 ≤ 0` | `A′ + C + 2·G` |
| 3 | `count ÷ 2 ≤ usize.max` | `usize.max + 1 - half ≤ 0` | `A + H + I′ + N + G`, with `I′` below |
| 4 | `start + half ≤ usize.max` | `usize.max + 1 - start - half ≤ 0` | `A + H + I + N + G` |
| 5 | `middle < n` | `n - middle ≤ 0` | `B + A + 2·I + 2·E + 2·G` |
| 7 | `start + half ≤ n` | `n + 1 - start - half ≤ 0` | `A + H + I + G` |
| 8 | `middle + 1 ≤ usize.max` | `usize.max - middle ≤ 0` | `P + N + G`, with `P` below |
| 8 | `0 ≤ count - half` | `count - half + 1 ≤ 0` | `A + H + G` |
| 8 | `0 ≤ count - half - 1` | `count - half ≤ 0` | `B + A + 2·G` |
| 8 | `(middle + 1) + (count - half - 1) ≤ n` | `n + 1 - middle - count + half ≤ 0` | `I + E + G` |

`I′` is `count - n ≤ 0`, which is `I` with the range of `start`. `P` is
`middle + 1 - n ≤ 0`, the obligation proved at statement 5 and a fact from
then on ([P7]). The divisor at statement 3 is the literal 2. At statement 3
the quotient is a term and has no range of its own ([A1]): `A` and `A′` are
its rows, with the quotient in place of `half`, and the two obligations are
proved in order. The first yields `H` for the quotient and the second uses
it. Once `half` is bound, `H` is also its range as a name.

All of these are refuted over the rationals. Tightening strict comparisons in
step 2 of the procedure is the only use of integrality.

### 10.2 An empty set that cannot be empty

From the service in the Rails reference programs: when 64 connections are
active, wait for one to finish.

```text
extern async control next⟨t⟩(set : &~tasks⟨t⟩)
    ■ { handled {} ⇐ count(set) = count(old(set)) - 1
      │ empty {}   ⇐ count(old(set)) = 0 }

1  ⊤          ▷ k : ? count(active) ≥ 64
2  k.true     ▷ n : Δ await next(active) ▸ handled {} │ empty {}
3  n.empty    ▷ ⊥
4  n.handled  ▷ ↑ admit(remaining)
```

`count` is the measure of a task set. The core gives `await next` these facts
directly ([TK6]). The contract above is only a way to read them: it is not
program text, since a set is never lent and a producer is never a type
parameter ([W10], [W11]). An awaited
operation is never pure ([I10]). The decision renames the set: `old(set)` is
`active` and `set` is the fresh `active′`. The facts are

```text
k.true     ⇒ count(active) ≥ 64
n.empty    ⇒ count(active) = 0
n.handled  ⇒ count(active′) = count(active) - 1
```

and the structure has `n.empty → k.true` ([K4]). Statement 3 needs `¬R₃`
([P6]). The only candidate asserts `count(active) ≤ 0` and
`¬(count(active) ≤ 63)`. The rows `c ≤ 0` and `64 - c ≤ 0` sum to `64 ≤ 0`. The
lemma is "not both", its proof is the pair `(1, 1)`, and with the lemma the
diagram is false.

### 10.3 A field changes and the others keep their facts

```text
struct counter {served: u32, limit: u32}

control note(state: &~counter) ⊢ state.served < state.limit
    ■ noted ⇐ state.served = old(state).served + 1 ∧ state.limit = old(state).limit
│ state.served ← state.served + 1
│ ■ noted
╵
```

In the body, `state` is a logical name for the value behind the borrow. The
assignment needs `state.served + 1 ≤ 2³² - 1` ([P5]), which follows from the
precondition and the range of `state.limit`. It then renames ([I9]):

```text
state′ = counter {state.served + 1, state.limit}
```

At the exit, `state` in the condition is `state′` and `old(state)` is `state`.
Both conjuncts follow from [A4] by a chain: `state′.served` is the first field
of that constructor, and `state′.limit` the second.

A caller that lends a whole counter learns exactly what the contract says:

```text
1  ⊤       ▷ k : ? c.served < c.limit
2  k.true  ▷ n : Δ note(&~c) ▸ noted {}
3  k.true  ▷ ⊢ c.served ≤ c.limit
```

After statement 2, `c` denotes a fresh `c′` on `k.true`, with
`n.noted ⇒ c′.served = c.served + 1 ∧ c′.limit = c.limit`. Statement 3 runs on
`k.true ∧ n.noted` and asks for `c′.served ≤ c′.limit`, which is
`c.served + 1 ≤ c.limit`: the test at 1. Had the contract not mentioned
`limit`, the obligation would fail, with a counterexample in which the callee
lowered it.

### 10.4 A product within its type

Two `u32` values are multiplied as `u64`. The conversion denotes the same
integers ([I6]), so the declared interval of each operand is `[0, 2³² - 1]`
([A9]). With `M = 2³² - 1` and `w = mul(width, height)`, the axioms include
`w ≤ M·height`, and the range of `height` gives `w ≤ M·M`, which is less than
`2⁶⁴`. The obligation that the product fits `u64` is proved. No fact about the
product itself was needed, and none is available.

### 10.5 A remainder as an index

```text
control slot(buckets: &[bucket], hash: usize) ⊢ len(buckets) ≥ 1
    ■ at {index: usize} ⇐ index < len(buckets)
│ ■ at {hash mod len(buckets)}
╵
```

The divisor is not constant, so the payload is `rem(hash, len(buckets))`
([I4]). The divisor is not zero by the precondition. [A8], first row, gives
`0 ≤ rem ≤ len(buckets) - 1`, which is the range obligation and the outcome
condition.

### 10.6 The same question asked twice

```text
1  ⊤       ▷ a : Δ order.compare(rule, &x, &y) ▸ before {} │ equal {} │ after {}
…
7  a.equal ▷ b : Δ order.compare(rule, &x, &y) ▸ before {} │ equal {} │ after {}
8  b.before ∨ b.after ▷ ⊥
```

If `compare` declares no effects, [I10] gives `a.equal ⇒ alt(rule, x, y) =
equal` and `b.before ⇒ alt(rule, x, y) = before`. Unless `x`, `y` or `rule`
was renamed between the two statements, the two applications are one term, and
`equal` and `before` are different constants. Statement 8 is proved by a chain
of two links. The same holds for a variant decided twice, by [I11] and [A5].

## 11. Limits, and what to do at one

Out of scope for v2.0, as the plan says: quantifiers, predicates over the
heap, user-defined recursive predicates and nonlinear arithmetic. In practice
the fragment cannot prove:

- A property of every element of a collection (sorted, all below a bound). An
  index read from one vector and used on another needs a decision.
- A property that survives a change of shape, other than what the contract of
  the operation states about length.
- Anything that depends on the value of a product of two unknowns, beyond the
  bounds of [A9]. Row-major indexing, `row * width + column`, is the usual
  case: its counterexample assigns the product a value that the real product
  could not have, and the report says so ([M3]).

- Anything that ties a value to the state of a policy (core, section 7.9). No
  term speaks of that state, so no invariant and no condition can say "`ok` is
  true only while nothing has failed". The program can keep the two apart
  instead, by a path of its own for each.

When a proof fails, the program is changed in one of four ways, and the
language offers nothing else:

1. **Decide.** Use the operation with outcomes (`get` with its `out_of_bounds`
   alternative, `checked_mul` with `overflow`) and dispose the alternative.
2. **State.** Write the missing fact where it becomes someone's obligation: a
   precondition on a control or function, an invariant on a loop, a condition
   on an outcome, or a `⊢` line that is provable where it stands.
3. **Choose a total operator**: wrapping or saturating arithmetic, where that
   is what the program means.
4. **Assume**, as `assume ⊥ "reason"`: a fault at run time, permission to
   fault, and an entry in the trust report ([F4]).

## 12. What this document asked of the core

Applied to `core.md` together with the repairs from its second review:

1. [N3] gains exactness and determinism ([J5], [J6]). A failed proof always
   has a counterexample; "outside the fragment" becomes the remark of [M3].
   "No timeouts" becomes the step bound of [J6].
2. [N4]: the row for a write to a component is replaced by [I9]; rows are added
   for decisions on variants ([I11]) and on pure operations ([I10]).
3. [N5]: entry to a loop renames what the body can change and no more ([I9]).
4. [E-Arith] states the rounding of signed division ([I4]). [E-Formula] says
   that a term without a defined value has a value of its type that depends
   only on its operands.
5. `len` applies to maps as well as to vectors and strings ([A3]). The measure
   of a task set, `count`, came with the core's draft 2 ([TK6]). The lengths
   of a vector literal and of the empty map came with the [corpus](corpus.md),
   which needs `len([]) = 0` for every invariant over a vector it builds.
6. The largest `usize` is the constant of [A2].
7. [E-Host]: a faithful host answers a pure extern control with the same
   alternative and payload on equal arguments ([I10]).
8. [P5]: a conversion is checked unless every value of its source type is a
   value of its target type ([I6]).
9. [P7]: the obligations of one statement are proved in the order of
   evaluation, each a fact for the next.

## 13. Choices and questions

Choices of this draft that follow from the accepted decisions. The author
accepted them with phase 1 on 20 November 2026:

1. **Formulas are Boolean expressions** ([S4]). There is no second language for
   specifications.
2. **Acceptance is defined by a base logic and an instance set, not by a
   solver** ([J3], [J5]). The reference procedure is one way to decide it.
3. **The kernel is in the acceptance path** ([V1]), and a counterexample is
   evaluated before it is shown ([M1]).
4. **Element facts are minimal** ([A6]): one write changes one element. Nothing
   about elements survives a change of shape.
5. **Products get bounds from declared types only** ([A9]), so that what is
   provable can be read off the program text.
6. **A failed obligation is assumed after it is reported** ([M5]).
7. **Only a part of a held value has a range** ([A1]), and every axiom about a
   typed operator is true for all integers or guarded by its operands' range.
8. **An operation is pure only if nothing about it can touch the world**
   ([I10]): no effects, declared or inferred, no `async`, no resources.

The author answered the questions of this draft on 20 November 2026 and took
the recommendation in each case:

| | Question | Decision |
| --- | --- | --- |
| Q6 | Is the width of `usize` fixed? | **No.** One constant between `2³² - 1` and `2⁶⁴ - 1` ([A2]), so that a checked program is checked for every supported target. The cost: converting `u64` to `usize` needs a proof or a decision, even in a program that will only run on 64-bit machines. A build could later be allowed to fix the constant. |
| Q7 | May the compiler give up on a proof? | **Only as a counted limit** ([J6]), never as a verdict. Acceptance must not depend on the speed of a machine or on the compiler's release. |
| Q8 | Is a function's body visible to the logic at its calls? | **Yes** ([I8]). Functions are non-recursive expressions, and a caller usually needs exactly what the body computes. The body of a public function is then part of its interface. Phase 5, which adds recursion, has to revisit this; the alternative is a stated result condition, as controls have. |
| Q9 | Is an operation with no declared effects a function of its arguments? | **Yes** ([I10]). It is what the plan's section 5.2 says of pure decisions, and it removes filler arms for repeated questions. It makes "no `uses`" a real assertion about an extern control: observing the world is an effect too. |
| Q10 | How does signed division round? | **Toward zero**, and the remainder has the sign of the dividend ([I4]): what the hardware and the systems languages do. v1 had no infix division, so nothing is carried over. |

## 14. Changes after the acceptance

Changes to this document since 20 November 2026, each with what asked for
it.

1. **23 November 2026, [A9]: the declared interval is stated rule by rule.**
   "In the usual way" left two readings of the interval of a remainder by a
   literal (with or without the ends of the dividend), and the checker read
   a multiple by a literal as a product, which lost the ends that a `usize`
   has. The generator of valid programs and the checker disagreed on four of
   300 programs. Both now compute the table of [A9].
2. **23 November 2026, section 7: a note on the integrality step of the
   crate.** The step is exact where it answers and is not complete without
   bounds; the note says what it does and where the limit of [J6] ends it.
3. **23 November 2026, [V1] and [V2]: who tells the kernel what.** [V1] did
   not say where the kernel gets the query, and the kernel of the crate took
   the query, the diagram and the formula of every instance from the search
   (findings RC9 and RC10 of the review). [V1] now says that the checker gives
   the kernel the query. [V2] says that an instance is given by its name and
   that the kernel makes the formula, and that the type of a term which only
   an instance speaks of is the one that section 4 gives it.
4. **23 November 2026, section 8: a note on the kernel of the crate.** It
   says what the kernel shares with the rest of the crate, that congruence is
   an instance and not a Chain step, which steps of [V3] occur, and what is
   open: the text of [V5], and the range of an element that only a frame
   instance speaks of.
5. **23 November 2026, section 8: the text of [V5] is written.** The note on
   the kernel of the crate named it as open (finding RC13 of the review). It
   now says what a text holds and where the format is described.
6. **23 November 2026, section 7: the order of the integrality step of the
   crate.** The note now names the search for a model that comes before the
   rounded sums. Most candidates have a model, and the rounded sums of a
   candidate with quotients and remainders were many times its rows
   (finding RC16 of the review). No clause changed. The crate was also
   brought to [J6] as it stands: a check depended on the order of a hash
   table (finding RC19).
7. **23 November 2026, section 7: the integrality step of the crate is
   complete.** The note said that the step was not a method that decides
   linear integer arithmetic without bounds, and that a query could reach
   the limit of [J6] for that reason (finding RC12 of the review). The
   crate now has the Omega test behind its splits, and the note says what
   it does. No clause changed. The proofs use the steps of [V3] as they
   are: a variable that the test brings in is a sum of terms, the change
   to it leaves every row as it was, and a split names the sum.
8. **23 November 2026, [I12]: the record of a capture has both terms of an
   `&~` argument, and it goes with the value.** The checker left the facts
   about the collection of a captured `pop` as they were before the
   capture, and kept the record of a capture with the name after the name
   was assigned another outcome; it accepted a program that is stuck in
   each case (review findings RC2 and RC3). The clause said "the terms of
   its arguments" and "with the captured value", and now says what that
   means for an argument that is written and for a name that changes.
9. **23 November 2026, [I12]: what a fresh name for an argument is.** The
   checker added no condition where the capture was not visible (review
   finding RC23). Adding them asked two things of the clause, which it now
   answers: a fresh name has the type of its parameter, and so the interval
   of that type, and a parameter that is not `&~` has one name for the
   argument at the capture and at completion, since the two are one value
   ([P4]).
10. **24 November 2026, [I12]: why the fresh names stand for something.**
   The clause assumes of a value that arrived as a parameter or a payload
   that arguments exist for which the condition of its alternative holds.
   A capture gives only such values, but the generator of slice 2 asked
   what a host and an entry may give (review finding RG7), and nothing
   said. The core says it now ([E-Host], section 8), and the clause points
   there. The precondition of the operation holds of those arguments too;
   the clause does not use it.
11. **24 November 2026, [I3]: a name in the care of a boundary.** The
   clause counts the binders of a name, and did not say whether the care
   list `[x̄]` of a boundary is one. The checker read it as one, so a
   constant was no constant in the contingency, and it refused a program
   of the generator in which a product with such a name decides a test
   (review finding RC24). The care list moves the value and binds nothing.
12. **24 November 2026, section 7: the search of the crate, its models and
   the order of the integrality step.** The section described the
   reference procedure and the integrality step of the crate, and not how
   the crate takes its premises, which is by the models of its candidates.
   A model had the number zero for every constructor term that the
   candidate did not speak of, the search added an instance for every two
   of them, and the checker gave no answer on four programs of the
   generator of slice 2 (finding RC22 of the review). The notes now say
   what a model of the crate is, that a node of a diagram is a step of
   [J6], and that the Omega test is asked before the splits take turns:
   one candidate of a fifth program kept the splits for 26,213 tableaus
   and was refuted by the test in seven splinters. No clause changed.
13. **24 November 2026, [M2]: a name of a data type in a counterexample.**
   The report gives its length where the model has one, and no number
   for the name. The crate printed the number that the model of its
   search gives the term (review finding RC25).
14. **24 November 2026, section 8: a literal is a term of its type, and
   the two notes that were open.** The instances of [A3] to [A6] were held
   against real values, as section 6 says soundness needs. The crate had
   one term for `[]` at every type, one for `∅`, and one for `[1, 0]` and
   `[true, false]`, so a value of one type was the same number as a value
   of another. No wrong acceptance was reproduced: the names of two such
   values have their sorts, and the search pairs elements of one sort only.
   A literal term now has its type. The note on an element that only a
   frame instance speaks of said that a proof could be lost; it says now
   why none is (finding RC17). The note on the instances for constructors
   says what the examination found (finding RC26, open). No clause
   changed.
15. **24 November 2026, [A3]: the bound of a measure is kept by the
   semantics.** The second review of the task rules (finding RT3) found a
   loop that spawns without an await and gives a set `usize.max + 1`
   members: [TK6] of the core then says `count(x′) = count(x) + 1` and
   [A3] bounds `count(x′)` by `usize.max`, and the facts of a reachable
   history had no valuation. `push` and `insert` had the same gap for
   `len`. The author chose that such a step ends the execution `exhausted`
   ([E-Exhaust] of the core); [A3] says that its bound holds in every
   configuration that is reached for that reason. No axiom changed.
16. **1 December 2026, section 7: a name that no row speaks of.** The
   generator of slice 4 found controls that await a set six times or more
   and reached the limit of [J6] (finding RC34 of the review). The note on
   the models of the crate now says that a name of a sort without
   arithmetic that no row speaks of is a value of its own, and that a task
   set has a sort of its own as [S3] says. The crate gave all such names
   one number, and task sets no sort. No clause changed.
17. **1 December 2026, [J1] and [J3]: a decision gives the constructor.**
   [J1] had all of [A4] and [A5] in the base logic, so every value of a
   variant type was entailed to have one of its constructors, and every two
   values of a struct without fields to be equal; the crate knows the first
   only from a decision ([I11]) and the second only as an instance for two
   values whose fields are terms (finding RC26 of the review). The author
   chose on 1 December 2026 that the logic says what the crate does: those
   two parts come as the facts of [I11] and as an instance of [J3]. Three
   statements that every run finds true stay refused (`LEFT_OUT` in
   `v2/tests/checker_slice2.rs`), as [J1] now says they are.
18. **3 December 2026, [A7]: one row decides the case of a quotient.** The
   second case said `t ≤ 0`, so an instance had two rows of its dividend,
   `0 ≤ t` and `t ≤ 0`, where one decides which band holds: at `t = 0`
   both bands give `q = 0`. Where several quotients divide one name and the
   instances of other names lie between them in the order of the diagram,
   the diagram kept every such row open and doubled with each, and the
   candidates had both rows of every dividend. A generated program of
   slice 4 reached the limit of [J6] that way (finding RC35 of the review).
   The second case says `t < 0` now, the complement of the first row. It
   is the same axiom: each case is true of `t ÷ k` for every integer `t`.
19. **3 December 2026, section 7: the instances of the terms of a
   candidate.** The note on the search of the crate now says that the
   instance of every term that the rows of a candidate mention is conjoined
   before the rows are checked. The crate added an instance only when a
   model failed it, and the rows of a candidate could leave a quotient or a
   product unbounded (finding RC35 of the review). No clause changed.
20. **3 December 2026, section 7: the variable that the Omega test removes
   next.** The note on the integrality step of the crate now says which
   variable the Omega test removes next: one without splinters, else the
   one whose sums add the fewest rows, then the one with the fewest
   splinters. The crate chose by splinters first, and on a candidate of 40
   rows its rows grew to 1,826 and it reached the limit of [J6] (finding
   RC38 of the review). No clause changed.

21. **3 December 2026, section 3: programs write `usize.max`.** The core
    gives the limits of the integer types, `τ.min` and `τ.max` ([E-Limit]),
    the author's choice that phase 5 begins with the forms of the corpus
    parser and interpreter (corpus limit O13). `usize.max` in a program is
    the constant of [A2], with its instance, and the other limits are
    numbers. No clause changed.

22. **4 December 2026, section 7.** The crate reserves steps for the
   exact integer procedure when a preliminary split search runs long.
   It can also retry a large decision diagram by learning one failed
   premise per model. Both searches share the question's original
   allowance. See findings RC39 and RC42 in the review.

23. **4 December 2026, section 7.** The early Omega test has the same
    4,096-step ceiling as the preliminary split search. Some integer
    contradictions are cheaper to prove in the following round of rounded
    sums. Both procedures still draw from the original question budget
    (RC43 in the review).

24. **4 December 2026, section 7.** The crate groups the variables of a
    guarded site with those of its parent in the decision diagram. The
    declaration-order diagram for slice 2 seed 4180 grew to 18,285,451
    nodes. See RC44 in the review.

25. **7 December 2026, sections 3 and 4: floats.** The core has the
    floats `f32` and `f64` ([E-Float]). [S3] counts them among the
    uninterpreted sorts, and [I6] makes every operation on them a symbol,
    a comparison included: the author chose a fact logic that knows
    nothing of a float but that a symbol is a function. IEEE's `=` is not
    the logic's `=`, which holds of every term and itself.

26. **9 December 2026, section 4: conditionals.** The core has the
    conditional expression `? c → e₁ │ e₂` (core, [E-Cond]), the
    author's choice for the value-position decisions of phase 5. [I14]
    gives its term: a formula where it is a `bool`, and otherwise a fresh
    name defined by the two cases. The name has no interval of its type,
    because a formula computes in the integers: with the interval, the
    case `a = 255` of `? a = 255 → a + 1 │ 0` at `u8` would be
    contradictory, and the checker would prove the false `≠ 256` there.
27. **9 December 2026, sections 3 and 4: callable parameters.** The core
    has parameters of function and control types, and lambdas as their
    operands (the author's choices of 9 December 2026, plan phase 5).
    [S5] has a symbol for each function parameter in the body of its
    control, and [I8] says that a call of the parameter there is that
    symbol, and that where a caller reads the control's precondition or
    conditions it is the body of the operand given for it: a function's
    body, or a lambda's with its captured names at the call. A decision on
    a control parameter is a pure decision by [I10], and a decision on a
    control with callable parameters decides its instance, whose symbols
    name what was given for them. The control is then
    checked once for every operand, as a generic definition is, and its
    caller learns from `found ⇐ accepts(value)` what the lambda it gave
    computes.
28. **9 December 2026, [I8]: a call of a function parameter has no range.**
    [I8] gave the application `x(t̄)` the interval of the result type. A
    formula computes in the integers, and may apply `x` to terms outside
    the types of its parameters; the body of the lambda `y ↦ y + 1` at
    `u8` gives 256 at 255, so the interval would let the control prove a
    formula that the closed program's formula finds false. The checker
    gives the application no range, as it gives none to the result of a
    checked operator, and a name bound to a call has its own.
29. **10 December 2026, [I7]: slices.** The core has the slice
    `&p[e₁..e₂]`, a shared borrow of part of a vector (the author's choice
    of 10 December 2026, plan phase 5). [I7] makes a slice a logical name
    of its own with the length `e₂ - e₁`: it is not an abbreviation of a
    place, since no term of the logic is a range of elements. Its elements
    are not related to those of `p`, which loses facts and admits nothing
    false.

30. **11 December 2026, section 7.** On a retry of the decision diagram
    the search tries a shortest history before it checks the arithmetic
    rows of the candidate. Taking the low edge whenever it could reach a
    model spent the limit of [J6] on a map contingency and a repeated
    conditional expression (RC46 in the review).

31. **11 December 2026, section 7.** In a later round the integer search
    changes which fractional term it splits first. The original order
    exhausted [J6] on the shifted modulus in slice-5 seed 4. Both orders
    use the same bounds, split rule and total allowance.

32. **11 December 2026, section 4.** [I6] states the two interpolation
    symbols. The kernel checks their congruences after reading a printed
    certificate. A decimal conversion replaced with a trim fails the
    guarded equality in `tests/text_assembly/read.core`.

33. **11 December 2026, section 4.** [I7] gives the length and endpoint
    facts for shared text ranges following the author’s text-view decision.
34. **13 December 2026, section 4: the select.** [I14] gives the select
    `‽ c → e₁ │ e₂` (core, [E-Select], the author's choice of 13 December
    2026) the term of the conditional. Both its branches are evaluated, but
    its value is the conditional's.
35. **14 December 2026, [A3], [J3] and [I7]: string literals.** The logic
    knows the length in bytes of a string literal and, at a position that
    is a numeral, whether it is a scalar boundary of the literal (the
    author's choice of 14 December 2026, plan phase 5). Both are instances
    of [J3], as the length of a vector literal is, so the kernel computes
    them from the literal in the certificate. A slice needs a place, so a
    program slices a name that holds the literal: [J3] therefore asks every
    literal about every numeral that the query asks of any text, and
    congruence carries the answer to the name. Before, [A3] said that the
    logic did not know the length of a string literal, which dated from
    before [E-Text] fixed that text positions count bytes; and since
    11 December the crate had answered `is_scalar_boundary` of a literal
    at a numeral while it built the formula, with no axiom behind the
    answer and nothing in the certificate for the kernel to check.
36. **14 December 2026, [J3]: the length of a string literal where a text
    is measured.** [J3] gave the length of [A3] to every string literal
    among the terms, as to a vector literal. The campaigns of that day
    showed what it cost: the checker did a tenth to a quarter more work on
    every generated program that holds a string, for a fact that few of
    them ask (review RC54). The instance now belongs to the set where a
    term of the query is the measure of a text. Without such a term the
    instance says the measure of the literal and nothing else speaks of
    it: [S5] can give it to another term only where that term has a
    measure too, and two literals are different values, so their measures
    never meet. No query changes its answer. The length of a vector
    literal and of `∅` stay as they were.

37. **14 December 2026, [I7]: byte views.** The core has the byte view
    `&bytes(p)`, a shared borrow of a text read as its UTF-8 bytes (the
    author's choice of 14 December 2026, plan phase 5). [I7] makes a view
    a logical name of its own with the length of the text: no term of the
    logic is a byte of a text, so the bytes of a view are not related to
    the text, to its scalar boundaries or to another view of it. That
    loses facts and admits nothing false: a statement about a byte of a
    literal, true in every run, is not proved.

38. **15 December 2026, [I7]: bytes read as text.** The core has the
    built-in operation `as_text` ([E-AsText]), the second of the two views
    the author chose on 14 December 2026. [I7] says what the logic knows
    of it: the two conditions of its contract, on lengths. The logic has no
    predicate for well-formed bytes, so a decision on `as_text` has both
    alternatives live whatever its operand is, the byte view of a text
    included, which every run answers with `text`. That loses a fact and
    admits nothing false: a program handles an alternative that no run
    takes.

39. **15 December 2026, [S3], [I7], [I10]: cells.** The core has the cell
    `cell⟨τ⟩`, whose contents are borrowed by an opening `&~open(p)`
    through any borrow of it (the author's choice of 14 December 2026,
    plan phase 5). [S3] makes a cell an uninterpreted sort, and [I7] an
    opening a logical name of its own of which nothing is known where it
    is made, and `cell(e)` and `contents(e)` names of which nothing is
    known. A term that related a cell to what it holds would be false
    after the next write through an opening, which gives the cell no new
    name. That loses facts and admits nothing false: `contents(cell(7))`
    is not known to be 7, and what one opening established is established
    again in the next. [I10] takes no operation for pure whose signature
    holds a cell: two decisions on it with one borrow of a cell would be
    given one answer, and the contents may have changed between them.
40. **15 December 2026, [I7], [I10]: where a borrow of the contents
    ends, and what purity keeps out.** [I7] said that the loan rules end
    every borrow of the contents of a cell at an `await`; the core's [L3]
    (a) counts the supervision of an `async boundary` too since this day
    (core, section 12), and [I7] says "where the task waits". Nothing of
    the logic changes. A consequence of [I10] that the first entry did not
    name: the core's [W14] gives only a pure control for a parameter of
    control type, so a control that is lent a cell is given for none, and
    a decision on such a parameter stays a decision on a function of its
    arguments (`v2/tests/cell_rules.rs`).
41. **15 December 2026, [S3], [I10]: promises and futures.** The core has
    the promise `promise⟨τ⟩` and its future `future⟨τ⟩`, two values that
    share a link (the author's choice of 14 December 2026, plan phase 5;
    core, [E-Promise] to [E-Take]). [S3] makes both uninterpreted sorts:
    a term of one says nothing of the state of its link, which changes
    while the value keeps its logical name. [I10] takes no operation for
    pure whose signature holds one, the four built-in operations among
    them: `give` selects `gone` where the future was destroyed, by code
    that the giver does not see, and `take` gives what another task gave.
    Nothing is known of the payload of `take` or of the `value` that
    `gone` gives back. That loses a fact, that `gone` returns what was
    given, and admits nothing false.

42. **16 December 2026, [I14]: one name for a conditional.** A
    conditional that is not a formula was a fresh name each time it was
    written, and the review found the cost (RC56): a bind of nested calls
    of a function whose body holds a conditional, repeated by an
    obligation, had two names for each conditional and a quotient of
    its own above each, the two sides were equal only through their
    arithmetic, and the question reached the limit of [J6]. The facts of
    [I14] define the name as a function of the condition and the two
    branches, so the same three have one name now. That is
    no new assumption: two such names were equal in every model before.

43. **16 December 2026: `await first`.** The core has the first of
    several awaits (core, [E-First], [W18], [TK9]). It asks nothing new of
    the fact logic: each site of the form has the facts of its operation
    at its alternatives, those of a call for a host operation ([N4]),
    those of [TK6] for `next`, and none for `take` ([I10]), and the
    `cancelled` of the form has none. An operation that is awaited is not
    pure ([I10]), in the form as alone.

44. **22 December 2026, [M2]: names without a value.** A report listed every
    name in scope, and gave one that has no value on the history of the
    counterexample the number that the model happened to have for it
    (finding RC59). Such a name is left out. So is a name of a boundary's or a
    loop's body after it, which the checker had carried on to the end of the
    control, with a new term at each join.

45. **22 December 2026, section 8: components of a name.** The crate
    renames a value whole where histories meet, so a length or a field that
    no history changed had to be found equal again for every combination
    of them, which took the search to the limit of [J6] (finding RC58). It
    now reads the component that all values of a name have as the one term
    it is. No rule changes: the terms are equal on every history on which
    the name is current, and an answer other than the limit is what it was.

46. **22 December 2026, section 7: premises as rows.** The note on the
    search of the crate says what it does with a premise that leaves a
    candidate no choice. Every premise that a model failed joined the
    diagram before, also where the next candidate needed only the equation
    that the premise gives on its history, and a diagram of many conditional
    definitions reached the limit of [J6] (finding RC58). The completion
    gives a struct of known fields the number of its content wherever the
    struct stands, and a written vector the elements and the length of the
    vector before it. No rule changes and no certificate has a new part.

47. **22 December 2026, [I5]: when checked arithmetic overflows.** The
    contracts of `checked_add`, `checked_sub`, `checked_mul` and `checked_div`
    say on `overflow` that the result is no value of the type, and on the
    other alternative what `value` is, for a product and a quotient too
    (core, section 6.6; the prelude). They were written before a program could
    write the limits of a type ([E-Limit]), and said nothing of `overflow`, so
    no program could prove that alternative away (finding RC62). [I5] says how
    a product with a number among its operands is read in them. More programs
    are accepted, and none that was is refused.

48. **22 December 2026, section 8: the length behind a move.** The crate
    knew that an exchange and a block move keep the length of their vector
    only on the history on which each hits, so every question about the vector
    after a chain of moves had to establish it for each combination of hits and
    misses, and some twelve moves reached the limit of [J6] (finding RC63). The
    length is read now as that of the vector before the move. The two operations
    have no symbols of [I10], which said nothing new. No rule changes, and an
    answer other than the limit is what it was.

49. **24 December 2026, section 8: numbers that several histories give.** The
    crate says between which sums such a number lies, once the kernel has validated a proof of it. A question about a
    count to which conditions may add had to go through every combination
    of them, and a control with twelve such additions was refused at the limit of
    [J6] (finding RC64). Section 7 says which of several refutations the search
    takes. No rule changes, and an answer other than the limit is what it was.
50. **24 December 2026, section 7: questions that have a model.** A premise
    that leaves a choice has it from the model that fails it, and joins the
    diagram only where a refutation rests on it. A question whose model no
    report shows begins near an earlier model and excludes what a refutation
    rests on, or is answered by a model at hand. `Ω` is one formula once the
    questions of a body have paid for it. A program of the port with every
    call written out was refused at the limit of [J6] (finding RC60). No rule
    changes, and an answer other than the limit is what it was. A report can
    name another number of a counterexample.
51. **24 December 2026, [I10]: a type parameter counts as a resource type.** The
    checker has taken it for one since generic code is checked at a resource,
    and the clause did not say so. It matters now that a bound can make the
    parameter `copy` ([U29] of the surface): an implementation may `run` a
    control, so two calls with equal arguments can answer differently.
52. **25 December 2026, [V6] and section 11: policies.** The certificate of a
    policy (core, section 7.9) is a set of tables that the kernel holds to
    the rules, with the entailments that they rest on. No term speaks of the
    state of a policy, so no invariant can tie a value to one. On paper: the
    crate has no policies.
53. **25 December 2026, [V6]: what the certificate of a policy holds.** The
    clause put the formulas `Lᵢ(q)` into the certificate, and did not say what
    the kernel is asked. They follow from the formulas of the loops and the
    summaries, so a text would have repeated them for each statement. The
    question is now named: the policy, the control and the skeletons. The
    silent bodies ([PL2]) are in the table, since the kernel has to see that
    nothing in them is a step. Asked by the crate's kernel (oracle, section
    16.671).

54. **26 December 2026, [V6]: tasks.** The table has the relations `Wₛ` and
    `Wᵣ`, a pair of states where [PL5] has one, and who else can have turns
    for each beginning. The clause said that it would have `J`. The kernel
    makes `J` from the two, since a table that states a relation and the turns
    in it would say the same twice (oracle, section 16.677).
55. **26 December 2026, [V6]: histories that cannot happen.** Their formula had
    to be the negated goal of a validated entailment, and now it has to imply
    one. What else the kernel has validated of a body decides which histories
    a walk leaves out, so it came to a smaller formula than the one that was
    proved, and refused a certificate that it had accepted before (RC65).
56. **26 December 2026, [V6]: the policies of resources.** The clause said that
    the states of the stores would be parts of the table, and no more. It says
    what a flow is, what the table has, and what the kernel finds itself: the
    controls at which a program can begin, and the bodies into which a resource
    comes from outside (oracle, section 16.685).
57. **26 December 2026, [V6]: the flows of all bodies.** The question had those
    of the bodies that are run. So the checker had decided which these are, and
    the kernel could not find out that it was wrong. It has every body now, and
    the kernel decides (oracle, section 16.687).
58. **27 December 2026, [V6]: what a parameter of a boundary has at a fault.**
    The summary of a work had the state alone. Since a parameter can be marked
    `~`, it has the parameter place too, and a resource may move into such a
    place (oracle, section 16.694).
59. **27 December 2026, [V6]: behaviors.** The certificate of a behavior (core,
    [PL8]) is that of a policy whose missing lines are `⊥`. Its table has the
    states in which a body may wait in place of the relations between threads. The
    crate has it since the same day (oracle, section 16.698).
60. **27 December 2026, [V6]: what goes round.** The kernel takes a proof that the
    histories cannot go round that `H(q)` leaves out, and it holds `H(q)` to the
    atoms that the statements before the loop decide or name, and those that the
    ones in it name. The entry says which atoms these are, since the facts of a
    body also say how the last iteration left (core, [PL3], [K8]; oracle, section
    16.702).
