# Villanelle v2 surface: Rails

Status: **draft 1**, 19 November 2026. Phase 1, part of deliverable 2 of the
[redesign plan](../redesign-plan.md). Accepted by the author on 20 November
2026 as the working specification ([index](README.md)). Nothing here is
implemented. Writing the [corpus](corpus.md) amended it: traits, named
boundaries, `copy` types, the move mark and five smaller points of grammar
(section 12). One review, of all five phase 1 documents together, has been
folded in. It found three forms that the grammar did not derive (a label in a
loop, a decision on a Boolean expression, a constructor without braces), a `■
auto` that did not determine a contract, and a method rule narrower than the
core's. The repairs have not been reviewed again.

[Index of the v2 design](README.md) · [Core calculus](core.md) ·
[Fact logic](facts.md) · [Reference model](references.md) ·
[Rails reference programs](../../experiments/syntax_lab/rails/)

## 1. Purpose and scope

Rails is the source syntax of v2, adopted in the plan's section 5.5. This
document gives it three things the reference programs cannot give by example.

- **Layout** (section 3): how the rails express block structure, exactly enough
  for a parser to read it and a formatter to draw it.
- **Grammar** (section 4): the declarations, statements, arms, labels and
  expressions.
- **Elaboration** (sections 5 to 8): the translation of every surface form into
  the [core calculus](core.md). The meaning of a Rails program is the meaning
  of its core form, and every check is made there.

It also fixes the input spelling for people who type words (section 9).

Draft 1 covers the synchronous language and the task forms of the core's
draft 2 ([U19]). Fault boundaries, callable parameters, modules and process
entry are listed in section 11 with the syntax the reference programs already
use for them.

Clause identifiers here use the families **Y** (layout), **G** (grammar) and
**U** (elaboration).

## 2. Rails in one example

```text
control show_file(filename: string) ■ auto
│ Δ open(filename)
│ ├ opened {file}
│ ├ not_found → ■ missing
│ └ denied    → ■ failed
│ Δ read(file): data {contents} │ failed
│
│ ┄ Always attempt close, even if reading failed.
│ Δ close(▾file): closed │ failed
│
╞═ data
│ ┆ Δ decode_utf8(contents): text {text} → decoded │ invalid
│
╞═ decoded ∧ closed
│ ┆ emit(text)
│ ┆ ■ done
╞═ read.failed ∨ close.failed ∨ invalid
│ ┆ ■ failed
╵
```

Reading it:

- The solid rail `│` is the body of the control. A statement on it runs on every
  history that is still running. `╵` ends the body.
- `Δ` decides an operation. Each alternative of the operation is named, on one
  line after a colon or on lines of its own marked `├` and `└`.
- An alternative with `→` and a terminator ends there: `not_found → ■ missing`.
  One without a target continues: after `opened {file}` the body goes on, with
  `file` bound.
- Every alternative that continues is a **path**, named after itself (`data`,
  `closed`) or renamed by a route (`text {text} → decoded`). A route names a
  path. It does not jump anywhere.
- A junction `╞═` introduces a **label**: a condition over paths. The dashed
  rail `┆` beneath it is the extent of the label, and the statements on it run
  on the histories for which the condition holds.
- Two decisions here have an alternative `failed`, so the name alone would be
  ambiguous; the label says `read.failed` and `close.failed`.

Its core form, with each site named after its operation:

```text
1  ⊤                    ▷ open : Δ open(&filename) ▸ opened {file} │ not_found {} │ denied {}
2  open.not_found       ▷ ■ missing {}
3  open.denied          ▷ ■ failed {}
4  ⊤                    ▷ read : Δ read(&file) ▸ data {contents} │ failed {}
5  ⊤                    ▷ close : Δ close(file) ▸ closed {} │ failed {}
6  read.data            ▷ decode_utf8 : Δ decode_utf8(&contents) ▸ text {text} │ invalid {}
7  decode_utf8.text ∧ close.closed
                        ▷ emit : Δ emit(&text) ▸ done {}
8  decode_utf8.text ∧ close.closed
                        ▷ ■ done {}
9  read.failed ∨ close.failed ∨ decode_utf8.invalid
                        ▷ ■ failed {}
```

Statement 4 has the selector `⊤` and still does not run after statement 2 or 3
has exited ([K3]). The checker proves that no history reaches the end ([K7]):
every combination of `read`, `close` and `decode_utf8` is disposed by statement 8 or
9. `■ auto` makes the contract the set of exits the body uses: `missing`,
`failed` and `done`.

## 3. Layout

Rails are syntax. The block structure of a body is read from the rail
characters at the start of each line, as other languages read it from braces
or indentation.

- **[Y1]** Source is UTF-8 text with lines ended by a line feed. A declaration
  starts in the first column. A signature may continue on following lines
  indented by four spaces or more, and the line that closes its parameter list
  may begin with `)` in the first column.
- **[Y2]** Inside a control, every line is a **prefix** followed by content. The
  prefix is a sequence of **segments**, each two columns wide: a rail character
  and a space. There is one segment for each block the line lies in, outermost
  first:

  | Segment | Block |
  | --- | --- |
  | `│ ` | The body of the control |
  | `║ ` | The body of a loop |
  | `┆ ` | The block of a label, of a test, or of an arm |
  | `│ ` or two spaces, before a `┆ ` | The arms above: the rail continues while more arms follow, and is blank under the last arm |

- **[Y3] Control.** After the signature, the lines of the body carry `│ `. The
  body ends with a line that holds `╵` alone in the first column.
- **[Y4] Loop.** A loop statement is one line (`↻` or `∀`). The lines of its
  body carry one more segment, `║ `. The loop ends before the first line that
  does not carry it.
- **[Y5] Label.** A label stands directly in the body of a control or of a
  loop, never inside a `┆` block. On its line the junction takes the place of
  the body's own segment: `╞═` on a control's rail, `╠═` on a loop's. The mask
  follows. The lines of its block carry the body's segment again and then `┆ `.
  The short form puts a colon after the mask and the statements on the same
  line, separated by `;`.
- **[Y6] Test.** `? e →` is followed on the same line by one statement that
  needs no block, or ends the line and is followed by a block whose lines carry
  one more `┆ `.
- **[Y7] Arms.** In the vertical form each arm is a line of its own that begins
  with `├ `, and the last with `└ `, at the nesting of the decision. An arm may
  continue on the same body rail under [Y8]. Its marker appears only on the
  first line. An arm that
  ends in `→` opens a block; its lines carry the arm rail of [Y2] and then `┆ `.
  In the horizontal form the arms follow the operation on its line, after a
  colon and separated by `│`; no arm has a block.
- **[Y8] Continuation.** A line whose content begins with white space continues
  the statement of the line above. The prefix is read first: the two spaces
  that stand for a finished arm rail before a `┆` ([Y2]) belong to the prefix
  and do not begin a continuation.
- **[Y9]** A blank line in a body is its prefix alone. A comment is `┄` and the
  rest of the line, as content at any nesting or in the first column between
  declarations.
- **[Y10]** A line whose prefix does not fit the blocks open at that point is an
  error. The compiler does not guess; the formatter draws rails, and a person
  does not have to (section 9).
- **[Y11] Traits and implementations.** The items of a `trait` or of an
  `implement` stand on a rail `│ ` of the declaration, which ends with `╵` in
  the first column. A control inside an `implement` has its own body rail
  after that segment, and its own `╵` in the third column.
- **[Y12] Named boundaries.** The body of a `boundary` is drawn as the body of
  a control. Its `contingency` follows at once, starting in the first column,
  with a body and a `╵` of its own. Its message parameter may continue under [Y1], as a boundary parameter does. In the plain form [G9], the contingency may begin on the same line as the preceding closing brace or on a line of its own. Its signature may continue in either position.

- **[Y13] Policies.** The states of a `policy` stand on a rail `│ ` of the
  declaration, each a name alone on its line, and `╵` in the first column ends
  it. The lines of a state follow it as the arms of a decision follow their
  operation ([Y7]): each begins with `├ `, and the last with `└ `. A line gives
  the alternatives of its operation after a colon, separated by `│`, or one
  to a line below it. Then each alternative carries the rail of the lines
  above, `│ ` while more lines of the state follow and two spaces under the
  last, and its own `├ ` or `└ `. The formatter puts the alternatives below
  their operation where the line is too wide or its author did, with the
  arrows below each other. Of neighboring lines that forbid operations it
  aligns the arrows, of neighbors that forbid effects and of neighbors that
  forbid exits too, and of neighbors with alternatives on one line what
  follows the colon. An empty line stays between two states and nowhere else.

- **[Y14] Contract files.** A contract of a contract file ([U33]) begins in the first
  column with its signature, which continues as that of a control does ([Y1]). Its
  states and their lines are drawn as those of a policy are ([Y13]), and `╵` in the
  first column ends it. In a state the lines of the operations come first, then
  those of `next`, `spawn` and `cancel`, and one line `■` with all alternatives
  comes last. An empty line stands between two contracts.

An effect list that is too wide on its own signature line continues between
qualified names, four spaces further in, with each comma after its name.
Retain written breaks on either side of a dot in an effect, named outcome,
outcome group, implementation header, associated type definition or generic
bound. Count only the part before the next written break when placing a
qualified name. A generic comma or closing angle following its final member
uses one column.

An `extern resource` whose cleanup clause does not fit after the name writes
`on fault release` on a line four spaces in. A name that does not fit after
`extern resource` starts a continuation. A break written before the name or
a word of the cleanup clause is kept.

Trait names and implementation headers follow the same width. An implementation
keeps `for` with its target where the pair fits on a continuation, and may split
before the target where it does not. An import treats its quoted path as one
part and `as` with its alias as another. These heads keep a written break
before any of their parts. The width of an associated type declaration includes
the trait or implementation rail; a name, `:=` or its type can begin an
indented continuation on that rail.

In a generic struct, variant, function or control header, a type parameter
that does not fit starts a continuation four spaces in. Count the closing
`>` and the punctuation needed on that line for the fields, constructors or
value parameters. A bound that cannot fit with its parameter may start a
line after the colon. Keep written continuations before the opening angle,
a parameter, its bound, a comma or the closing angle, with their comments.

When a typed field or parameter is too wide even on its own line, keep
its colon after its name and continue its type. Indent the type four more
spaces when it fits there; otherwise use the field indentation. The comma
after a field counts towards the width of its type. When a borrowed result
still exceeds the width, continue its `∈` clause and wrap between complete
origin names. Include the rail in the available width.
A struct or input parameter list keeps a break before a name or its type
even if the closing delimiter follows the last type on the same line.
Keep comments with the field or parameter they describe. Within a declaration head, retain the lines where the author placed the
modifiers, declaration keyword and name. Include the two columns of a trait
or implementation rail when checking the width. When appending a delimiter
would exceed 100 columns, continue with the delimiter four spaces in.
A field, input parameter or trait-bound colon begins a continuation where its author put
it. A struct's opening brace, a signature's opening parenthesis, and the
colon introducing variant or outcome alternatives do the same. In a function,
keep written breaks on either side of the result colon and definition operator.
A variant constructor or named outcome with a continued payload uses the colon
form. Keep a break before its opening brace, a field name or type, or the
closing brace. A status arrow and its number each begin a line where written.
An explicit control result keeps these payload breaks as well. Keep written
breaks at its origin marker, before individual origin names, and on either
side of its postcondition arrow. A function or control precondition keeps a
break before its marker or its predicate. In a control contract, keep breaks
before `auto`, an explicit alternative or the group name after `…`. A name or
predicate that fits on its own continuation may use the whole line when its
marker would take it past the width. Count the body rail and commas in the width.

The formatter chooses line breaks, aligns the arrows of the arms of a
decision that have one, to the widest of their heads, and the bodies of a
run of labels written on one line that each name one alternative (a label
that names several stands alone and ends the run), and wraps at 100
columns. Those choices
are not syntax: the parser accepts any spacing inside content. A
declaration head that does not fit is wrapped as [Y1] allows: the
parameters fill lines indented by four spaces, and the signature goes on
from a `)` in the first column; a comment among wrapped parameters stands
four spaces in, where they do. A control's signature that is written on
one line and does not fit has its precondition and each entry of its
contract on a line of its own, below the head or the `)`. One that its
author broke into lines keeps those breaks: the parameters stay wrapped,
each parameter that began a line beginning one,
and `⊢`, each `■`, each `│` of a contract and `faults` and `uses` begin a
line where they began one. Either way a part that does not fit where it
stands begins a line, indented by four spaces, so that the entries of one
`■` go on after a `│` on the next line, and an alternative too wide for a
line of its own has its fields one to a line, four spaces in from its
name, with `}` below its name. Where a contract has several `■`, each
begins a line, and an entry with a condition among other entries is alone
on its line. A function whose signature does
not fit has its precondition on a line of its own, as a control has, and
its parameters wrapped only where they do not fit themselves, or where
its author wrapped them, with the author's breaks; its
expression keeps call arguments that began a line. It goes after `:=` where
the whole declaration fits on one line with those breaks,
and on a line of its own otherwise. Within the rail of a trait or an
implementation the width is 98, for the rail and its space. The head of a
named boundary wraps its parameters in the same way; `retains` stays on the
line of the parameters where its author wrote it there and it fits, and
begins a line of its own, four spaces in, otherwise; its parameters keep
the breaks their author wrote, as a control's do; and `contingency(`
takes no space before its parenthesis, as every other head. When the one-line header exceeds 100 columns, or its author began a line with the message parameter or the closing parenthesis, the formatter writes the parameter four spaces in and the closing parenthesis on its own line. An outcome
declaration keeps the form its author wrote, on one line or one
alternative to a line, and goes to lines where its line does not fit.
If a variant constructor or outcome alternative with fields exceeds the
width even on its own marked line, the formatter writes the declaration in the colon form.
Each constructor begins a four-space continuation. Fields that exceed
that line fill lines four spaces further in and the closing brace starts
a continuation at the alternative's indentation. An outcome status follows
the closing brace.
`len(e)`, `clone(e)` and `old(x)` are written as calls, and `count` and
`trim` in the method form, `s.count()` and `t.trim()` ([U12], [U19]), as
the corpus writes them; both forms of each read as the same expression
where nothing else has the name. The method form of `len`, `clone`, `count` and
`trim` always means the built-in one. In a file with a function or control of
the name, or where a callable parameter has it, the bare call `trim(t)` calls
that one, and the formatter rewrites neither form into the other (the author's
choice of 20 December 2026). A
test whose condition is a chain of `∨`, or of `∧` where no `∨` stands
outside brackets, breaks before an operator of the chain where its author
broke it and where a line would pass the width; each line that goes on
stands two spaces in from the `?` ([Y8]), and a body that does not fit
after the condition goes below it, as a block. Any other statement, a line
of a condition, or a function's expression that does not fit breaks after
the opening bracket of a list: of the lists that hold a comma and open
within the width, the outermost, and of those the last. Its items fill
lines that stand four spaces in from the statement, the closing bracket
and what follows it go on after the last item ([Y8]), and an item that
does not fit there breaks in the same way, four spaces further in. A comma
or a bracket within a string is not a list's. A comment after such a
statement stays after it, since [Y8] has none between the lines of one
statement. A trailing comment after its final token stays on the last
continuation if it fits there, or follows on a comment line. When formatting
splits a declaration, a trailing comment on its parameter list, predicate,
result, final effect, function body or field list follows the last token of
that part. The same holds for a boundary’s captures and a contingency’s
message parameter. A trailing comment after the comma of an effect stays
after that comma when the next effect begins a written line, even where the
width has moved `uses` to a continuation. The fields of a struct that does not fit fill lines four spaces
in, as a head's parameters do, and `}` closes them in the first column. A
label whose short form does not fit, alone or aligned with the labels
before it, has its statements below it, as a block. Within the rail of a
trait or an implementation a line of a body is 98 columns too. An ordinary
arm whose statement does not fit after its aligned arrow has the statement
in its block. An adapter keeps its exit on its arm ([U13]). If a marked
arm exceeds the width, its fields and arguments can continue four spaces
in from the arm head. Where the head and target still do not fit together,
the arrow and target can start a continuation. Only arrows on the junction
line set the alignment column for other arms. A trailing arrow opens a
block as before. In `await first` the arms of every operand begin at one
column, one space after the longest operation and its colon; an operand
whose line passes the width goes on before the `│` of the first arm that
does not fit, on a line that begins with that `│` in the column of the
arms ([Y8]), and an arm is not broken further. The last line, `└
cancelled`, is written as the last arm of a decision. A loop's head occupies one line ([Y4]). Where no list can
break a long expression, its binary operators provide the breaks. Each
line takes as many operands as fit and each continuation begins with its
operator, four spaces in. The contents of a string literal stay together.
In a rail statement, including a test, a decision or a marked arm, an argument, vector element or field
that begins a [Y8] continuation keeps its break when the same list is
printed. Repeated calls of the same name and arity keep their own breaks
in source order. Each list that has continued items adds four spaces of
indentation. A simple statement in a braced body keeps its own list breaks when drawn
as Rails, including when a semicolon separates neighbors on the same line.
A trailing comment follows the last statement on that line. The same list
rule applies to the predicate and consequence of a test, a decision's
operand and each of its arms, and a loop invariant. If a label's statement
keeps a list break, it stands below the label. Grouping parentheses that
disappear from the printed expression do not force a block. The same layout applies within a function expression (review finding RS14). A string
literal is written as its author wrote it, escapes included: `\{` and `\}`
keep a brace from the interpolation that comes with the library (section
11), so the formatter does not take them out. Where a file writes one value
in two ways, both are written with the escapes of the core text (`\"`,
`\\`, `\n`, `\r`, `\t` and nothing else).

## 4. Grammar

Blocks are written `{…}` in the grammar below and are drawn as section 3 says.
`,*` is a comma-separated list. The words of the grammar and of the word
form ([G8]) are keywords, and no name is one of them, except these, which
stand only where a name cannot and are names everywhere else: `as`,
`clone`, `copy`, `implement`, `import`, `into`, `keeps`, `len`, `next`, `on`,
`policy`, `release`, `require`, `retains`, `satisfies`, `self`, `tasks`,
`trait`, `type`, `view`, and the names of the built-in types (`bool`, `string`, `usize`, `uN`, `iN`, `f32`,
`f64`). An
`async control` is not named `next` ([G7b]).

The built-in types keep their names among the types: no file declares a
struct, a view struct or a variant of such a name, generic or not ([C1]), and
no trait an associated type ([G11]). A function or a control may have one (the
author's choice of 20 December 2026).

`old`, `box` and `tasks` have a meaning of their own before `(` or `<`, so no
function, control or callable parameter has one of these names ([C1]; the
author's choice of 20 December 2026). A value may.

### 4.1 Declarations

```text
File      ::= Decl*
Decl      ::= import "path" as name
            | [pub] outcome name Alts
            | [pub] [copy] struct name [Generics] { Field,* }
            | [pub] [copy] variant name [Generics] Alts
            | [pub] view struct name [Generics] { Field,* }
            | [pub] function name [Generics] ( Param,* ) [⊢ Formula] : Type := Expr
            | extern resource name [keeps QName,*] [on fault release]
            | [pub] policy name [( name : name )] {State+}   ([U30])
            | require name satisfies QName,*                 ([U31])
            | extern [async] control name ( Param,* ) Sig
            | [pub] [contingent] [async] control name [Generics] ( Param,* ) Sig {Body}
            | [pub] trait name {TraitItem*}
            | implement QName for Type {ImplItem*}
            | [async] boundary name ( [~] Param,* ) [retains name,*] {Body}
              contingency ( Param ) {Body}
Sig       ::= [⊢ Formula] ■ Contract [faults] [uses QName,*]
Contract  ::= auto | QName | Entry (│ Entry)*
Entry     ::= name [{ Field,* }] [⇐ Formula] | …QName
State     ::= name {Line*}
Line      ::= Event → ⊥ | Event : Step (│ Step)*   |   Event, with one line for each Step
            | uses QName → ⊥ | ■ [name] → ⊥
Event     ::= QName [( [name :] name )]
ContractFile ::= (contract name ( Param,* ) Sig {CState+})*          a file of its own ([U33])
CState    ::= name {CLine*}
CLine     ::= (name | next name) : CStep (│ CStep)*   |   the same with one line for each CStep
            | (spawn | cancel) name [→ name] | ■ name (│ name)*
CStep     ::= (name | fault) [→ name]
Step      ::= (name | …name | fault) [→ (name | ⊥)]
TraitItem ::= type name [: Kind] | control name ( Param,* ) Sig
ImplItem  ::= type name := Type | control name ( Param,* ) Sig {Body}
Alts      ::= : Alt (│ Alt)*   |   one line for each, marked ├ and └
Alt       ::= name [{ Field,* }] [↦ number]
Field     ::= name : Type [∈ Origin,*]
Origin    ::= name | name . *                    the second for name : &~V (core [T4])
Param     ::= name : Type | name : Callable
Callable  ::= Type → Type | ( Type,* ) → Type | ( Type,* ) ■ CAlt (│ CAlt)*
CAlt      ::= name [{ name : Type,* }]
Generics  ::= < (name [: Bound]),* >
Bound     ::= Kind | [Kind +] QName
Kind      ::= copy | drop
QName     ::= name (. name)*
Type      ::= bool | uN | iN | usize | string | name [< Type,* >] | name . name
            | [ Type ] | Type ⇀ Type | & Type | &~ Type | tasks < QName >
            | outcome < QName >
```

- **[G1]** A contract may put each entry on a line of its own, each introduced
  by `■`. One with conditions is always written so.
- **[G2]** `…name` in a contract includes every alternative of the outcome
  declaration `name`, and a contract that is one name declared as an outcome
  is that declaration's contract. The contract remembers which declarations
  it took alternatives from ([U7], [U14]).
- **[G3]** `■ auto` is allowed on a control that is not `pub`. Its contract is
  the set of entries its exits use. A `■ a {ē}`, and a target `a {ē}` of an
  adapter, gives the alternative `a`. A `forward`, a `■ ▾x` and an arm that
  exits under the alternative's own name give the entries of the contract
  they pass on, so a group that is passed on whole stays a group ([G2],
  [U14]). The type of a payload field is the type of the expressions given
  for it, which must agree. An integer literal fits any integer type that
  holds it, takes the type of the other exits for that field, and is `u32`
  when every one of them is a literal. A float literal, or its negation,
  fits any float type, takes the type of the other exits for that field,
  and is `f64` when every one of them is a float literal; a field given
  only literals of both kinds is an error. A binding `x := e` without a type
  gives `x` the type `f64` where a float literal gives `e` its type (a float
  literal, its negation, or arithmetic with one among its operands), as
  the core does. For a payload that is a borrow or a
  view, `∈` lists the parameters it is derived from at those exits. Contracts
  are inferred callee first: a control with `■ auto` that reaches itself
  through `forward` or adapters of other `■ auto` controls needs a written
  contract. The contract of a generic control is inferred in the generic
  declaration, with its type parameters, their bounds and associated types, and
  a call puts its own types in. A field passed on without a name, by `forward`,
  by an adapter arm ([U13]) or by an arm that ends in `■` alone ([U8]), is
  derived from the arguments of the call that stand for the parameters in the
  callee's `∈`; for `it.*` that is the argument for `it` ([T4]).
- **[G4]** `↦ number` on an alternative of a named outcome declaration
  gives its default process status, a decimal integer from 0 to 255. An
  entry takes these defaults from the outcome groups named by its final
  written contract, including spread groups. An inferred `auto` contract
  carries no process defaults. A nested call returns its chosen alternative
  to its caller in the usual way. See the [process-entry reference](../reference/process-entry.md).
- **[G4a]** `&` and `&~` apply to the whole type that follows them:
  `&string ⇀ string` is a borrow of a map. No borrow type occurs inside
  another type ([W6]), so there is no other reading to choose from.
- **[G4b]** `copy` before `struct` or `variant` declares the kind `copy`
  ([T1]). Every component must have that kind.
- **[G11] Traits.** A trait is what the core calls a capability, carried over
  from v1. It names associated types and the signatures of controls, in which
  `self` is the implementing type. `implement t for τ` gives each associated
  type and a body for each control. A type parameter is bound by a trait in
  `Generics`, by a kind, or by both ([U29]). In the scope of `name: t`, an associated type is written
  `name.item` and a control of the trait is called in the method form
  ([U12], [U20]). A control of a trait declares its effects like any other,
  and an implementation may use no more ([F3]).
- **[G12] Named boundaries.** `boundary`, `contingency`, `supervise` and
  `terminate` are the named form of a fault boundary ([E-Supervise]). The
  contingency declares exactly one message parameter of type `string`.
  `contingent` marks a control that a contingency may call; it is v1's
  `@contingent`. The declaration `async boundary` permits its normal body to
  `await` in the supervising task. An async caller enters it with
  `supervise` in the current turn. Every contingency and both bodies of
  an ordinary boundary execute synchronously. Effects in either body
  count toward the supervising control ([W10], [F6]). A parameter that the
  declaration marks `~` is mutable in the work, and in the contingency where
  `retains` names it: either may lend it as `~x` and assign it, as a name
  bound `~x` ([W4]). `retains` names it without the mark, and so does
  `supervise`, whose operand is written as any other ([G7a]). No other
  parameter takes the mark: not that of a control, of a function or of a
  contingency. The lexical form `fault boundary` keeps its v1 syntax and
  comes with draft 2 of this document.

### 4.2 Statements

```text
Body     ::= (Stmt | Label)*
Label    ::= Mask {Stmt*}   |   Mask : Simple (; Simple)*
Mask     ::= Path | ¬ Path | Mask ∧ Mask | Mask ∨ Mask | ( Mask )
Path     ::= name | name . name

Stmt     ::= [~] name [: Type] := Arg                       bind
           | [~] name [: Type] := [name :] Δ Operand Arms   bind the value of a decision ([U26])
           | Place ← [name :] Δ Operand Arms                assign the value of a decision ([U26])
           | [~] name [: Type] := capture [await | run] Call   capture a completed outcome
           | [name .] name { name,* } := (Expr | ▾ Place)  take a struct apart
           | Place ← (Expr | ▾ Place)                       assign
           | ⊢ Formula                                      obligation
           | ? Expr → (Simple | {Stmt*})                    test
           | [name :] Δ Operand Arms                        decision
           | [name :] Δ await first Firsts                  the first of several awaits ([U28])
           | ■ Δ Operand Arms                               exit by adapting a decision
           | forward [await | run] Call                     exit with the callee's outcome
           | spawn Call into name                           start a member of a task set
           | cancel name                                    ask the members of a set to stop
           | [await | run] Call                             call with one outcome
           | supervise Call                                 run a named boundary
           | ↻ name [( LoopParam,* )] {[⊢ Formula] (Stmt | Label)*}   loop
           | ∀ name [, name] ∈ (▾ Place | Expr [.. Expr]) {(Stmt | Label)*}   for each ([U10])
           | Terminator
Terminator ::= ■ name [{ Arg,* }] | ■ ▾ name | □ [name [{ Out,* }]]
           | ↑ name [( Arg,* )] | fault Expr | ⊥
           | terminate                                      in a named boundary only
Simple   ::= a statement with no block and no vertical arms
LoopParam ::= [~] name : Type := Arg
Out      ::= name | name : Arg

Operand  ::= [await | run] Call | await next name | [▾ | ~] Place
           | Expr                                           of type bool ([U6])
Firsts   ::= a line for each operand, ├ [name :] First : Arm (│ Arm)*,
             and a last line └ cancelled [→ Target]
First    ::= Call | next name | next ( name )                ([U28])
Call     ::= QName ( Arg,* ) | Place . name ( Arg,* )
Arg      ::= Expr | ~ Place | ▾ Place
Arms     ::= : Arm (│ Arm)*   |   one line for each, marked ├ and └
Arm      ::= (name [{ Pattern,* }] | …name) [→ Target]
Pattern  ::= [~] name [: Type]
Target   ::= name | Terminator | ■ | {Stmt*}
           | name [{ Arg,* }]                               in an adapter only
           | Expr                                           in a decision that gives a value only ([U26])
```

- **[G5]** In `Mask`, `¬` binds tighter than `∧`, and `∧` tighter than `∨`. `¬`
  applies to a single path and not to a parenthesis.
- **[G6]** A `⊢` line that is the first statement of a loop body is the loop's
  invariant. Anywhere else it is an obligation at that point.
- **[G7]** `fault`, `forward`, `supervise` and `terminate` are words, and so
  are the task words of [G7b]. Everything else in a statement has a glyph.
- **[G7a]** `Arg` stands wherever a value is kept. The marked forms `~ place`
  and `▾ place` are accepted as [U11] says for the type of the slot, and the
  fields of a view constructor take `Arg` as well. `▾ place` is also accepted
  as an element of a vector literal and as a field of a struct or variant
  constructor, where a value moves in the same way.
- **[G7b]** `async`, `await`, `next`, `run`, `spawn`, `into`, `cancel` and
  `capture` are words. `next` is one only after `await`, and `into` only
  after the call of a `spawn` (section 4): no `await` could reach an `async
  control` named `next`, and none is.

### 4.3 Expressions

```text
Expr   ::= literal | name | Expr . name | Place [ Expr ] | QName ( Arg,* )
         | Expr . name ( Arg,* ) | name { Expr,* } | name . name [{ Expr,* }]
         | [ Expr,* ] | ∅ | len ( Place ) | clone ( Place )
         | ( Expr ) | ¬ Expr | - Expr
         | Expr op Expr | ? Expr → Expr │ Expr | ‽ Expr → Expr │ Expr
Place  ::= name | Place . name | Place [ Expr ]
Arg    ::= Expr | name ↦ Expr | ( name,* ) ↦ Expr
         | [&] Place [ Expr .. Expr ]
```

A slice `p[e₁..e₂]` is written where a shared borrow of a vector or string is
expected, as an argument, a payload field or the value of a bind whose
written type is `&[τ]` or `&string`, and lends the range as `&p[e₁..e₂]` does, which
may be written too (core, [E-Slice]); a range is written nowhere else, and
`~p[e₁..e₂]` is refused, since a slice is a shared borrow. The reader takes
`…` for `..` there as it does in a group, and the formatter writes `..`.

A byte view `bytes(p)` is written in the same places, where a shared borrow
of a vector of `u8` is expected, and lends the bytes of the text `p` as
`&bytes(p)` does, which may be written too (core, [E-Bytes]); `~bytes(p)`
is refused, and so is a view bound with no written type, since an untyped
bind expects a value. `bytes` is no reserved word: a program that declares
a function or a control of that name calls it, a parameter of callable
type of that name is called, and a local may have the name. Where a control
has the name, `bytes(p)` without `&` is refused in a place where no control is
called ([C1]), and `&bytes(p)` is the view.

The type of a captured result is written `outcome<signal>`, whether `signal`
is a declared outcome or a control (the author's choice of 20 December 2026;
core, [C4]). `signal` alone is a type only where a struct or a variant has the
name, and then its own fields say whether it is moved. A contract is still
written `■ signal` ([G2]). For a declaration of an import the type is
`outcome<unit.signal>` ([U22]). A capture may write it,
`x: outcome<signal> := capture signal(7)`, as any bind may write its type (the
author's choice of 22 December 2026). The type is then the one that the core
gives the result ([C4]), and another is refused. The result of a built-in
operation and that of a callable parameter have no written type.

An outcome and a control of one file may have one name where their contracts
are the same: the same alternatives in the same order, with payloads of the same
types. `outcome<signal>` then means that contract, whichever of the two it is
read from. With different contracts the pair is refused ([C4], the author's
choice of 22 December 2026).

A cell is written as in the core: `cell<t>` is its type, `cell(e)` makes
one, and `contents(e)` consumes one for what it holds (core, [E-Cell]). An
opening is written `~open(p)` where an exclusive borrow is expected, and
lends the contents of the cell `p` as `&~open(p)` does, which may be
written too (core, [E-Open]; the spelling and the names are the author's
choice of 16 December 2026): as an argument for a parameter of the type
`&~τ`, and as the value of a bind whose written type is `&~τ`, as in
`q: &~queue := ~open(common)`. A bind with no written type expects a
value, so an opening bound without one is refused; `open(p)` with no mark
is refused as every exclusive loan written without its mark is ([U11]),
and `&open(p)` as in the core. The operand of `cell` and that of
`contents` are consumed, and carry the move mark `▾` where their type
holds an obligation ([U11]). `cell`, `open` and `contents` are no
reserved words: a program that declares a function of that name calls it,
a parameter of callable type of that name is called, and a local, a
struct or a control may have the name. A control of the name is called
where Rails calls a control, by a decision and by the bind or the
assignment whose whole value it is ([U6]); in every other position the
form is read, as in the core. No trait is implemented for a type that
holds a cell, no associated type of an implementation holds one, and no
type in the signature of a control of a trait does, a payload of an
outcome that it names included (core, [W16]): a control of a trait opens
no cell. The trait is refused where it is declared, whether or not
anything implements it or is bound by it.

A promise is written as in the core, with the types `promise<t>` and
`future<t>` (core, [E-Promise] to [E-Take], [W17]). `Δ promise()` makes
the two ends and has the one alternative `made {giver, taker}`. A call
has no type arguments in Rails ([U20]), so the type of what is promised
comes from a written type: one of the two payload names has its own,
`giver: promise<t>` or `taker: future<t>`, as the producer of a task set
comes from the type written for it. `Δ give(▾g, e)` has the arms `given`
and `gone {value}`, and `abandon(▾g)` is a call with one outcome; each
consumes the promise, which carries the move mark `▾`, since a promise
holds an obligation ([U11]). `Δ await take(~f)` waits on an exclusive
borrow of a future and has the arms `given {value}`, `abandoned` and
`cancelled`; `~f` is written for a mutable place of the type `future<t>`
or for a name of the type `&~future<t>`, as for every `&~` parameter
([U11]). The method form reaches `take`, as `await f.take()`, with the
receiver lent exclusively as the operation declares ([U12]); `give` and
`abandon` consume their first operand, which carries its mark, and are
written as calls. Of the built-in operations `take` of a future is the
one that is awaited, so it is the one with an awaited method form:
`await p.m(ā)` with another `m` is refused ([U12]), and where `p` is a
name, with or without fields after it, that begins at no import, it
names no control ([U22]). `capture`, `forward` and `■ Δ` take `await
take(~f)` and `await f.take()` as they take the awaited call of a
control. `promise()` is decided, by `Δ` or by `■ Δ`, where a name of
`made` writes the type of what is promised: after `capture` and
`forward` nothing writes it, and the call is refused as the call of a
control that no file declares (core, [C1]). `promise`, `future`, `give`, `abandon` and `take` are
no reserved words: a control that a program declares with one of the
names is what a plain call of the name calls, as with every built-in
operation ([U12]), and a local may have the name. No trait is implemented
for a type that holds a promise or a future, no associated type of an
implementation is one, and no type in the signature of a control of a
trait is, as for a cell (core, [W17]). What is promised has the kind
`copy` or `drop` ([W17]). So generic code makes a promise of a type
parameter, and holds and passes the ends of its link, where the bound of
the parameter names one of the two kinds ([U29]). Of a generic struct or
variant at a type parameter without such a bound it makes one where the
instance has one of the kinds all the same, since no field holds a value
of the parameter's type.

A callable type is written only for a parameter of a control ([U27]):
`&item → bool` takes one parameter, `(&a, &b) → bool` several, `() → u32`
none, and `(&item) ■ matched │ skipped` is a control whose contract follows
`■` up to the `,` or `)` that ends the parameter. A control type writes its
parameter types in brackets, even one, and its contract lists its
alternatives, each with the names and the types of its payload: it has no
condition ([W14]), includes no outcome group and names no declared outcome,
and it lists an alternative once. A lambda `value ↦ value ≥ limit`, with
its parameters in brackets where it has several or none, `(a, b) ↦ e` and
`() ↦ e`, is written only as the argument of a call for a parameter of
function type; its body runs to the `,` or `)` that ends the argument, and
its word form is `value |-> value >= limit`. The formatter writes a
function type of one parameter and a lambda of one parameter without
brackets.

A constructor without fields may leave out its braces: `op.add`. It is told
from the field of a value by its first name, which is a variant type and not
a value. It is a value wherever one may stand: as an argument, in a payload
and as what a decision reads. A name bound in scope hides the type, in every
file: `op.add` is then a field of that value. The limits `t.min` and `t.max`
([E-Limit]) are told from a field in the same way. In `{ Field,* }`, a name after `∈` that is followed by `:` begins
the next field, and any other name there is one more origin. The origin
`it.*` is the shared borrows of the view behind a parameter `it : &~V`, and
not the view (core [T4]); a contract written `■ auto` infers the origin
`it`, never `it.*`.

A conditional `? c → a │ b` is the value of `a` where `c` holds and of `b`
where it does not, and only that branch is evaluated (core, [E-Cond], the
author's choice of 9 December 2026); its word form is `if c => a | b`.
A constructor field may contain a conditional or a slice, as in
`cursor {&values[0..stop], ? skip → 1 │ 0}`. The range belongs to
the slice, and the arrow and bar belong to the conditional.
A conditional binds more loosely than every operator: its second branch may be a
conditional, which chains, as `? a < 0 → -1 │ ? a = 0 → 0 │ 1`, and a
conditional in the condition, in the first branch or in an operand is
bracketed. The formatter writes it on one line. Where its type is not
`copy`, its branches are values built for it (core, [C1]).

A select `‽ c → a │ b` evaluates `c` and then both branches, and is the
value of `a` where `c` holds and of `b` where it does not (core, [E-Select],
the author's choice of 13 December 2026); its word form is `!? c => a | b`.
Its type is `copy`. It is written, bound and bracketed as a conditional is,
the two chain into each other, and the formatter writes it on one line. It
is a value: a line that begins with `‽` is no test. Compiled code computes
both branches and asks for a choice without a jump, which is not promised.

Operators, loosest first: `∨`; `∧`; `= ≠ < ≤ > ≥` (not associative);
`+ - +% -% +| -|`; `* ÷ mod *% *|`; unary `¬` and `-`. `+%`, `-%` and `*%`
wrap and `+|`, `-|` and `*|` saturate (core, [E-Arith]). `=` is equality,
and binding is always `:=`.

A literal is an integer, a float, a string, `true` or `false`. A float
literal is digits with a decimal point before a digit, an exponent (`e` or
`E`, a sign, digits), or both: `1.5`, `1e9`, `2.5e-3` (core, [E-Float]). A
point that no digit follows is no part of the literal.
A call of a number type with no function of that name, `u64(x)` or
`f64(x)`, is a conversion (core, [E-Convert], [E-Float]) and has that type,
so it may be the receiver of a method form: `u64(w).checked_mul(h)` ([U12]).
`Δ total_order(a, b)`, of two floats of one type, and `Δ τ(x)`, of a float
`x` and an integer type `τ`, are the decisions of the core's section 6.6;
`Δ τ(x)` of an integer `x` is an error of [C1], since a conversion between
integer types is an expression.
`∧` and `∨` evaluate their right operand only where it decides the result
(core, [E-Bool]). A formula is an expression of type `bool`; in a contract
condition it may also use `old(name)` ([W7]).

### 4.4 Depth

- **[G13] Depth.** A statement stands in at most 64 blocks: one in the body
  of a control, of a boundary or of a contingency stands in one, and one in
  the block of a label, a test or an arm, or in the body of a loop, stands
  in one more than what holds it, whether the block has lines of its own or
  is the statement after `→` on the line of its test or arm. An expression
  is a tree at most 256 deep: a literal or a name is 1 deep, and an
  operator, a call, a field, an index, a constructor or a list is one deeper
  than the deepest expression it holds, while parentheses add nothing. An
  expression holds at most 1,024 brackets, braces, parentheses and prefix
  operators nested in one another. A program beyond any of these limits is
  an error of this clause. They bound the recursion of every stage that
  follows the tree: the reader and the formatter run on a stack of their own
  of 64 MiB, and `vn2` runs each command on one of that size. A program at
  all the limits at once (63 tests nested around a call 255 deep) was
  measured in a debug build, which needs the most stack, through `vn2 test`,
  `check`, `format` and `emit-llvm` on that stack; each overflowed the 8 MiB
  of a main thread (review finding RS10).

## 5. Paths

- **[U1] Sites.** Every decision, test and loop is a site of the core. A
  decision's site is named after its operation: the last name in the call, or
  the last name of the place it decides. A loop's site has the loop's name. A
  site may be named explicitly, `name : Δ …`, and must be when two sites of one
  control would otherwise share a name and a label needs to tell them apart.
  The sites of tests have no names.
- **[U2] Path names.** An arm without a target gives its alternative the path
  name of the alternative. An arm with a route, `→ name`, gives it that name
  instead. An arm with a terminator or a block gives it no path name. A `□ a`
  gives the alternative `a` of its loop the path name `a` in the body that
  contains the loop.
- **[U3] Meaning.** In a mask, `site.alternative` is the atom of that name. An
  unqualified `name` is the disjunction of the atoms that have the path name
  `name`. If more than one arm has it only by default, the unqualified name is
  an error and the qualified form is required; routes may share a name on
  purpose.
- **[U4] Masks.** A mask is the selector built from its paths with `∧`, `∨` and
  `¬`. It may mention the paths of sites that precede the label in its own body
  or that precede an enclosing loop ([W2]).
- **[U5] Negation.** `¬ name` holds on a history where no arm with that path
  name was taken, including one where its decision never ran. The compiler
  warns when `¬` is applied to a path whose complement in its own decision is
  a single other path, and suggests naming that path.

## 6. Elaboration of statements

Every surface block has a **selection**, a selector of the core. The body of a
control and the body of a loop have the selection `⊤`. The block of a label has
its mask. The block of a test at site `d` has `d.true`, and the block of an arm
for alternative `a` at site `d` has `d.a`; neither needs the selection of the
block around it, because `d.a` implies that `d` ran ([K4]).

- **[U6] Statements.** A statement in a block with selection `σ` becomes one or
  more core statements, in source order:

  | Surface, under `σ` | Core |
  | --- | --- |
  | A bind, capture, unpacking, assignment or `⊢` | `σ ▷` the same command |
  | A terminator | `σ ▷` the same terminator |
  | `? e → B` | `σ ▷ d : ? e`, then `B` under `d.true` |
  | `Δ ω(ā) arms` | `σ ▷ d : Δ ω(ā′) ▸ …`, listing every alternative of the contract with its payload names; then the target of each arm, in order, under `d.a` |
  | `Δ e arms`, `e` of type `bool` | `σ ▷ d : ? e`; the arms `true` and `false` each need a target |
  | `Δ p arms`, `p` a variant | A decision on the variant through a shared borrow; `Δ ~p` through an exclusive one; `Δ ▾p` by value |
  | `Δ ▾x arms`, `x` a captured outcome | `σ ▷ d : Δ outcome(x) ▸ …` |
  | `ω(ā)` | `σ ▷ d : Δ ω(ā′) ▸ a {}`; the operation must have exactly one alternative, and its payload, if any, is dropped |
  | `[~] x [: τ] := ω(ā)`, `ω` an operation | `σ ▷ d : Δ ω(ā′) ▸ a {x}`; the operation must have exactly one alternative, with exactly one field, which binds `x` as the pattern `[~] x [: τ]` would ([U8]) |
  | `p ← ω(ā)`, `ω` an operation | As the bind, with a fresh name `v`; then `p ← v` under `d.a`, or `p ← ▾v` where the field is moved |
  | `x := Δ … arms` and `p ← Δ … arms` | [U26] |
  | A loop | `σ ▷ ℓ : ↻ ℓ(…) ⊢ φ {body under ⊤} ▸ …` ([U9]) |

  `Δ f(ā) arms`, where `f` is a function with the result `bool`, is the decision
  on a `bool` above, and `f` is looked up in the file of the decision, as in
  `? f(ā)`. So is `Δ e arms` where `e` is a method, such as `flag.clone()`, or
  `contents(c)` of a `cell<bool>`. Where `f` is an operation, its contract gives
  the arms. A conversion of a float to an integer type is an operation, not a
  test. Brackets around the call, or around the name of the import, change
  nothing.

  The bind and the assignment look `ω` up in the same way: a control of the
  file or of the host comes before every built-in expression of its name, a
  conversion such as `u32(x)`, `trim(t)` and `is_scalar_boundary(t, i)`
  included (the author's choice of 22 December 2026). Both forms need
  the call to be the whole right side. Inside a larger expression no control is
  called, and the name is the built-in expression: with a control `u32` in the
  file, `x := u32(n)` calls it and `x := 1 +% u32(n)` converts. The call runs once. The assignment is
  checked under its arm, so the old value of `p` must be gone by then ([O4]).

- **[U7] Acknowledgement.** The arms of a decision name every alternative of
  the operation's contract exactly once: by an arm of its own, or by one group
  arm `…g`. A group arm is allowed only when the operation's contract includes
  `g` by name, and stands for the alternatives of `g` that have no arm of their
  own. There is no arm that means "everything else". This is the rule [C2] of
  the core as a person writes it.
- **[U8] Arms.** A pattern names the payload fields in order; types come from
  the contract and may be written. An arm without a pattern binds nothing. For
  each arm, by its target:

  | Target | Under `d.a` |
  | --- | --- |
  | None, or a route | Nothing. The history continues, and the alternative has a path name ([U2]). |
  | A terminator | That terminator |
  | `■` alone | `■ a {ȳ}`: exit with the same alternative and its payload |
  | A block | The statements of the block |
  | A value `e`, in a decision that gives a value | The bind or assignment of `e` ([U26]) |
  | A group arm with a target | The same target for each alternative it stands for |

- **[U9] Loops.** The loop statement lists the alternatives that the `□`
  statements of its body use ([W9]). All `□ a` of one loop give the same field
  names: an entry `name` both names the field and supplies the value of that
  name, and `name : e` supplies another value. A name of borrow or view type
  leaves as the borrow or view it is ([W9]). After the loop those names are
  bound in the body that contains it. If the loop body has a name of its own
  that is the same, elaboration renames the inner one, so [W4] holds in the
  core. A `□` without a name is allowed when every `□` of the loop has none;
  the body then continues after the loop with nothing to tell apart.
- **[U10] For each.** `∀` walks a collection, text, a range of integers
  or an iterator. The type of its source determines the form.

  | Written | Binds in `B` |
  | --- | --- |
  | `∀ x ∈ p` | `x : &τ`, a shared borrow of each element of the vector `p` in order |
  | `∀ i, x ∈ p` | the position `i : usize` of each element too |
  | `∀ scalar ∈ s` | `scalar : u32`, the value of each Unicode scalar of the borrowed text |
  | `∀ byte, scalar ∈ s` | also `byte : usize`, the starting byte relative to this text. It satisfies `is_scalar_boundary(s, byte)` and `byte < len(s)` |
  | `∀ k, v ∈ m` | `k : &κ` and `v : &ν`, borrows of the key and the value of each entry of the map `m`, in the order of the keys |
  | `∀ x ∈ ▾v` | `x : τ`, each element of the vector `v` by value, the first first |
  | `∀ i ∈ a..b` | `i`, each integer from `a` up to `b`, without `b` |
  | `∀ x ∈ e` | `x : &item`, each item that the control `next` of the implementation of `iterator` for the type of `e` gives, in order ([U25]) |

  Each elaborates into a loop of the core with a hidden name `ℓ` and a
  hidden alternative `done` that ends it. `∀ x ∈ p {B}` is a loop over the
  indices of the vector `p`, with a hidden index `i`:

  ```text
  ℓ : ↻ ℓ(i : usize := 0) ⊢ i ≤ len(p)
        ⊤       ▷ e : ? i = len(p)
        e.true  ▷ □ done {}
        ⊤       ▷ x := &p[i]
                  B
        ⊤       ▷ ↑ ℓ(i + 1)
      ▸ done {}
  ```

  `∀ i, x ∈ p {B}` is the same loop with the index named `i`, which `B`
  reads and cannot assign. `∀ k, v ∈ m {B}` walks the positions of the map
  by `entry_at`, which gives the next position `n`:

  ```text
  ℓ : ↻ ℓ(i : usize := 0) ⊢ i ≤ len(m)
        ⊤          ▷ d : Δ entry_at(&m, i) ▸ item {k, v, n} │ finished
        d.finished ▷ □ done {}
                     B
        ⊤          ▷ ↑ ℓ(n)
      ▸ done {}
  ```

  `∀ x ∈ ▾v {B}` takes each element off the front of the vector left, which
  the loop holds:

  ```text
  ℓ : ↻ ℓ(rest : [τ] := ▾v)
        ⊤       ▷ d : Δ take(▾rest) ▸ item {x, tail} │ empty
        d.empty ▷ □ done {}
                  B
        ⊤       ▷ ↑ ℓ(▾tail)
      ▸ done {}
  ```

  `∀ i ∈ a..b {B}` evaluates its ends once, before the loop, `a` first:

  ```text
  ⊤ ▷ lo : τ := a
  ⊤ ▷ hi : τ := b
  ℓ : ↻ ℓ(i : τ := lo) ⊢ lo ≤ i
        ⊤      ▷ e : ? i ≥ hi
        e.true ▷ □ done {}
                 B
        ⊤      ▷ ↑ ℓ(i + 1)
      ▸ done {}
  ```

  `∀ x ∈ e {B}`, where the type `V` of `e` implements `iterator`, copies
  or moves `e` into a hidden mutable name `h`, which a loop without a
  parameter lends to `next` each round:

  ```text
  ⊤ ▷ ~h := e
  ℓ : ↻ ℓ()
        ⊤          ▷ d : Δ iterator⟨V⟩.next(&~h) ▸ found {x} │ finished
        d.finished ▷ □ done {}
                     B
        ⊤          ▷ ↑ ℓ()
      ▸ done {}
  ```

  The names `i` of the first form, `n`, `rest`, `tail`, `lo`, `hi` and `h`
  are hidden as `done` is. `p` and `m` are places, of a vector or a map or of a
  borrow of one, which every iteration reads. The ends of a range have one
  integer type, the type of `i`; where both are integer literals it is
  `u32` ([G3]). In the body `lo ≤ i < hi` is known, so `i + 1` fits, and a
  range whose start is not below its end runs no iteration. `▾v` names a
  vector and moves it: the mark is written whatever the type of the
  elements, since it is what tells the walk by value from the first form,
  and is not the mark of [U11]. After the loop `v` is moved ([O2]). The
  elements that `B` has not taken when it leaves or exits are released with
  the vector left, so a vector whose elements hold an obligation is walked
  to its end ([O5]). `e` is a view whose type implements `iterator`, or in
  generic code a value of a type parameter that `iterator` bounds, whose
  walk names the control of the bound ([U24]). It is copied where its type
  is of the kind `copy`, so it is where it was after the loop and may be
  walked again, and moved otherwise, so that nothing is left of it after the
  loop ([O2]). Each item outlives the round that gave it ([T4] of the
  core), and may leave the loop in a payload. The walk of an iterator is
  always by value: a mark `▾` on it is refused, and so is a walk of a borrow
  of one, `&V` or `&~V`, which a loop that decides on `next` walks instead.
  Two names walk the positions of a vector or the entries of a map, one
  name the elements of a vector, a range or the items of an iterator; any
  other combination is refused, and so are a walk by value of anything but
  a vector, a range of anything but integers, and a walk of any other type.

  A history that reaches the end of `B` goes on to the next element. `B` may
  exit, and may leave with a named alternative. As in [U9], a field may take
  the name of its binder inside the walk. The `done` of the expansion
  is hidden: no name in a program equals it, so a `□ done` written in `B` is
  an alternative of its own. The obligations of the expansions (the index,
  the increment and the invariant) are proved from the test, the
  alternative and the invariant in every case; a body that shortens `p` or
  removes an entry of `m` may fail the invariant at `↑` and is rejected
  there ([P2]).
- **[U26] Decisions that give a value.** A decision on the right of a bind
  or of an assignment gives the value of the arm that its history takes
  (the author's choice of 9 December 2026). Each arm gives one expression,
  `├ a {p} → e`, or ends with a terminator (`■`, `■ b {ē}`, `□`, `↑`,
  `fault`, `⊥`, and in a contingency `escalate`, `recover` and
  `terminate`); one arm at least gives a value, and none has a path, a
  block or no target. An arm that needs statements before its value
  belongs to an ordinary decision with paths, and the call of an operation
  is no expression, so it is not the value of an arm. Under `σ`,
  `[~] x [: τ] := Δ ω(ā) arms` is the decision of [U6], then for each arm
  that gives `e`, `d.a ▷ [~] x [: τ] := e`, and for each arm that ends, its
  terminator under `d.a`; `p ← Δ ω(ā) arms` has `d.a ▷ p ← e` instead. The
  core has nothing of its own for it: [W4] lets one body bind a name in
  several statements of one type and mutability, and the history that goes
  on past the decision has taken exactly one arm that gives a value. The
  arms give one type: where `x` has no written type, an arm that gives
  only literals takes the type of the arms that do not, as a field of an
  inferred contract does ([G3]), and arms of two types, or only literals
  of integers and of floats, are errors of this clause. The decision may
  be on a call, a captured outcome, a variant or a `bool`, as [U6] says,
  and its arms acknowledge the alternatives as [U7] says; a group arm with
  a value gives it for each alternative it stands for. The arms that give
  a value have no path name ([U2]); a mask names them qualified, `d.a`.

## 7. Elaboration of calls and exits

- **[U11] Arguments.** How an argument is passed is decided by the parameter's
  type, and marked at the call where the call can change or end something:

  | Parameter | Written | Core argument |
  | --- | --- | --- |
  | `&τ` | `p`, or any expression | `&p`; an expression that is not a place is first bound to a hidden name |
  | `&~τ` | `~p` | `&~p` |
  | By value, and the type does not hold an obligation | `e` | `e` (a move, unless the kind is `copy`) |
  | By value, and the type holds an obligation | `▾p` | `p` (a move) |

  A type **holds an obligation** when it is a resource, a captured outcome,
  a promise, or a struct, a variant, a vector, a map, a box or a cell with a
  component that does. A
  type parameter and an associated type do not count: a value of such a type
  moves unmarked, like a `drop` value, although its kind is `must` ([T1a])
  where no bound says otherwise ([U29]).
  The mark shows where something that is known to need completing changes
  hands; in generic code nothing is known, and the call that instantiates it
  carries the mark (corpus, question Q19). So a slot whose declared type
  names a type parameter of the generic declaration called takes the mark
  that the type of the value given asks for, and an expression that is not
  a place given for such an `&τ` is bound to a hidden name of its own type:
  `[]` and `∅`, which have none, are bound with a written type first. The
  text of an instance is its declaration's, which is held to the marks once,
  in the abstract instance ([U24]); an instance is not held to them again.

  The table applies wherever a slot has a declared type: a parameter, a bind
  with a written type (`r: &τ := p` borrows the place `p`, and
  `r: &~τ := ~p` borrows it exclusively), a loop parameter at the loop
  statement and at each `↑`, a payload field of `■`, and a field of a view. A
  bind without a written type always takes a value ([W8]).

  A name of shared borrow type given for an `&τ` slot is passed as it is, a
  copy. For an `&~τ` slot the mark is written whatever the place is: `~r`, for
  a name `r` of exclusive borrow type, lends what is behind `r` again, and `r`
  can be used when that loan has ended. The bare name is not accepted there
  (reference model, question Q16).

  The arguments that do not lend are evaluated before the others
  ([E-Operands]), so `values.push(len(values))` reads the length first
  (reference model, question Q17).
- **[U12] Method form.** `p.m(ā)` is `m(p, ā)`, where `m` is found among the
  built-in operations and functions of the type of `p`, and the controls of
  the traits that bound it. A control of a module is not found this way: it
  is called by its name. Where `p` is the name of an import, `p.m(ā)` is the
  qualified call. The receiver is lent as `m` declares, a control of a
  trait as well; an exclusive loan
  needs a receiver that is a mutable place ([C1]): its root is bound with
  `~`, or it passes through an exclusive borrow. `await p.m(ā)` is the
  awaited call `await m(p, ā)` in the same way, and of the built-in
  operations it finds `take` of a future alone: `await f.take()` is
  `await take(~f)`. Where `p` is the name of an import it is the awaited
  qualified call, and where `p` is another name, with or without fields
  after it, and `m` is not `take`, it names no control ([U22]).
- **[U13] Adapters.** `■ Δ ω(ā) arms` decides `ω` and exits on every
  alternative. Each arm is `a` alone, which exits with the alternative `a` and
  its payload; or `a {pattern} → b {ē}`, which exits with `b`. A group arm
  exits with each of its alternatives under its own name. The elaboration is
  the decision followed by one `d.a ▷ ■ …` for each alternative.
- **[U14] Forward.** `forward ω(ā)` is the adapter in which every alternative
  exits under its own name. It requires every entry of the callee's contract,
  a single alternative or a group included by name, to be an entry of the
  caller's contract with the same payload types. `■ ▾x`, for a captured
  outcome `x`, is the same for `Δ ▾x`. The mark is the one [U11] asks for, and
  it keeps a captured outcome apart from an alternative of the same name.
- **[U15] Exits.** The payload of `■ a {ē}` is positional, against the fields
  of `a` in the contract. Conditions `⇐ φ` of the caller's contract are proof
  obligations at each exit the elaboration produces ([P4]), including those of
  an adapter and of `forward`.
  A vector's checked exchange is `Δ v.swap(i, j): swapped │ out_of_bounds`.
  Its call form is `Δ swap(~v, i, j)` with the same two outcomes.
  Both indices have type `usize` (core, section 6.6).
  A vector's checked block move is `Δ v.slide(i, j): moved │ out_of_bounds`,
  which moves the element at `i` to `j`. Its call form is
  `Δ slide(~v, i, j)`, and its indices have type `usize` too.
  Bytes are read as text by `Δ b.as_text(): text {value} │ invalid {at}`,
  where `b` is a vector of `u8`, a shared borrow of one or a byte view
  `bytes(p)`; the receiver is lent shared, and `value` is a `&string` that
  holds its loan. Its call form is `Δ as_text(b)` (core, [E-AsText]).

- **[U19] Tasks.** The task forms are the core's own (core, sections 6.12 and
  7.8), with arguments passed as [U11] says:

  | Surface | Core |
  | --- | --- |
  | `Δ await f(ā) arms` | `d : Δ await f(ā′) ▸ …`; the site is named after `f` |
  | `Δ await next x arms` | `d : Δ await next(x) ▸ …`, with the alternatives of the producer and `empty`; the site is named `next` |
  | `Δ run f(ā) arms` | `d : Δ run f(ā′) ▸ …` |
  | `capture`, `forward` and `■ Δ` on `await f(ā)`, `run f(ā)`, `await take(~f)` or `await f.take()` | The same forms on that operation |
  | `spawn f(ā) into x`, `cancel x` | The same commands |
  | `~x: tasks<f> := tasks()` | `~x : tasks⟨f⟩ := tasks⟨f⟩()`; the producer comes from the written type |
  | `Δ promise() arms`, with `giver: promise<t>` or `taker: future<t>` among the names of `made` | `d : Δ promise⟨τ⟩() ▸ made {x, y}`; `τ` comes from the written type, and the site is named `promise` |
  | `Δ await take(~f) arms`, `Δ await f.take() arms` | `d : Δ await take(&~f) ▸ given {x} │ abandoned {} │ cancelled {}`; the site is named `take` |
  | `Δ await first` and its lines ([U28]) | `d : Δ await first {d₁ : ω₁(ā₁′) ▸ … ⋯} ▸ cancelled {}`; the site is named `first` |
  | `x.count()` | `count(x)` |

  [U7] applies to `await next`: `empty` is named like any other alternative,
  and so is `cancelled` on an operation that lists it.

- **[U28] The first of several awaits.** `Δ await first` is followed by a
  line for each operand, marked `├`, and a last line `└ cancelled`, at the
  nesting of the decision ([Y7]). An operand line holds an operation
  written without `await`: a call of a cancellable `extern async control`,
  `take(~f)` or `f.take()`, or `next x`, also written `next(x)` (core,
  [W18]). Its arms follow in the horizontal form, after a colon and
  separated by `│`, and may go on to the lines below under [Y8], where a
  line that continues them begins with the `│` before its next arm; none
  has a block. The last line is an arm of a vertical decision, and may
  open one. Each operand is a site, named after its operation as [U1]
  says (`take`, `next`, the name of the control) or as written before its
  operation, `name : take(~f)`, and the form is a site named `first`, or
  as written before `Δ`. [U7] applies to each operand, which names every
  alternative of its operation but the `cancelled` of an operation of the
  host and of `take`, which is the form's, by itself or in an outcome
  group; `next` names a `cancelled` of its producer, with which a member
  exited, as any other alternative. It applies to the last line too, which
  names `cancelled`. An arm without a target continues, with the path
  `site.alternative` ([U2]). Arguments are passed as [U11] says, and are
  evaluated where the form is, before any operand binds a name. The form
  is a statement: it gives no value ([U26]), and `■ Δ`, `capture` and
  `forward` do not take it. `first`, `next` and `cancelled` are no
  reserved words: `await first(ā)` calls a control named `first`, an
  operand may call an operation named `cancelled`, and only the words
  `await first` that end the line, or open the braces of the plain form,
  begin the form. In the plain form ([G9]) the operands follow `Δ await
  first` in braces, each with its arms and a comma after them, and then
  `cancelled` with its target, as the last arm of a decision is written
  there: `Δ await first {recv(): got {n} │ closed, cancelled → ■ out}`.

  ```text
  │ Δ await first
  │ ├ take(~taker):    given {id} → ■ reserved {id} │ abandoned → ■ stopping
  │ ├ hung_up(link):   closed → ■ hung_up
  │ ├ until(deadline): elapsed → ■ timed_out
  │ └ cancelled → ■ stopping
  ```

- **[U27] Callable parameters.** A parameter of callable type, a lambda and a
  named function or control given for one are the core's ([W14], [W15] and
  section 4.3 of the core; the author's choices of 9 December 2026). A call
  `x(ā)` of a parameter of function type is an expression, and `Δ x(ā)` on a
  parameter of control type a decision whose site is named `x` ([U1]); a
  call statement `x(ā)` decides it where its contract has one alternative
  ([U6]). A lambda's parameters take the types that the callable type gives
  them, and it gives a type parameter nothing ([U20], [U24]): the callable
  type of a generic control is given by the other arguments. The name of a
  function or control written as an argument for a callable parameter names
  it; one that is not generic gives the type parameters of the callable type
  as the type of an argument does, and an instance of a generic one is the
  one that the parameter types of the callable type give, as the types of a
  call's arguments give one. In the abstract instance of a generic control
  a type parameter in a callable type is a type of the kind `must`, as
  everywhere ([U24]), and not a resource, which a control type does not
  hold ([W14]); an instance whose control type holds a resource is an error
  where the instance is used.
  A control of a trait is only a signature, so it takes no callable parameter
  ([W14]), and one is refused at the trait, whether or not a bound uses it.
  Neither a lambda nor a callable name is written anywhere else. As every name
  of a file does ([U22]), such a name, `f` or `a.f` of an import,
  names the declaration of that file, unless the declaration that holds the
  call binds a value of that name before it, a parameter or a local: then
  it is that value, as in the core. A callable parameter with the name of a
  number type, or `total_order`, is called where it is in scope, in a decision
  too.
- **[U20] Traits.** In a control with `name: t` among its generics, `name.item`
  is the core type `α.item` and `p.m(ā)`, for `p` of type `name` or a borrow
  of it, is the capability call `α.m(p, ā)`. An instance replaces both by the
  types and controls of the `implement` that the type argument selects, and
  type arguments are never written at a call: they are inferred from the
  arguments. Which bound a method belongs to is decided in the generic
  declaration, by the type of the receiver there. In
  `choose<t: first, u: second>(k: &t, z: &u)`, `k.read()` is the control of
  `first` and `z.read()` that of `second`, also in an instance where `t` and `u`
  are one type. A method of a value of another type is found by [U12], also
  where that type is the one given for `t`. `p.m(ā)` can be the whole right side
  of a bind or an assignment, as a call of a control can ([U6]), and brackets
  around the call or the receiver change nothing.

The three rules below are those of v1's file modules (`docs/modules.md`),
carried over on 1 December 2026, with what the v2 grammar changes: fields have
no `pub` of their own, and the host's declarations are written in source
(section 14).

- **[U21] Files and imports.** Each file is a module. `import "p" as a` names
  the file at the path `p`, taken relative to the directory of the importing
  file, and the name `a` stands for it in the importing file only. A program
  is its entry file and every file that it imports, directly or through
  others. Two paths that name one file once `.` and `..` are taken out name
  one module, which is read once however many files import it.
  This includes the entry file. On disk, resolve relative paths from
  the working directory when comparing names. For a reader supplied
  by the caller, compare names in that reader's paths. In particular,
  a leading `..` with no preceding directory to cancel stays in a
  relative path. Diagnostics keep the path used to read the file. An empty
  path, a file that cannot be read, imports that form a cycle, two imports
  with one name, an import with the name of a declaration of its file, and a
  name of an import used as a value (as an argument too, `trim(a)`) or bound as
  one are errors, and so is a
  program of more than 256 files or 8 MiB of text. Every file of a program is
  read and checked, whether or not anything of it is called. The directives
  of a test are those of the entry file. A message names the file that it is
  about, unless that is the entry file, and writes each declaration as that
  file would: `m`, `a.m` for one of the file it imports as `a`, and for one of
  a file that it does not import the stem of that file in the place of `a`.
- **[U22] Qualified names and visibility.** A file names its own declarations
  by their names, and a declaration `m` of the file imported as `a` by `a.m`,
  which is an error unless `m` is declared `pub` there. A bare name that the
  file does not declare is an error in it (but for the host's declarations,
  [U23]), whatever the entry file or another file declares. The qualified forms
  are a type `a.t`, a constructor `a.S {ē}`, `a.V.c {ē}` and `a.V.c`,
  an unpacking `a.S {x̄} := e`, a call
  `a.f(ā)` in a decision, a capture, `forward`, a call statement and an
  expression (a function), `await a.f(ā)`, `run a.f(ā)`, `spawn a.f(ā) into x`
  and `tasks<a.f>`, a contract `■ a.o`, and an outcome group `…a.g` in a
  contract or an arm. `a.m` is an error where `m` is a declaration of another
  kind than the form names. Where the file declares `m` several times, as a
  struct, an outcome and a control, say, each form means the declaration of its
  own kind, and that one must be `pub`. A boundary is never `pub`. A `pub` declaration of
  a file that another file imports names no declaration of its own file that
  is not `pub`: not in a parameter, a field or a result, nor in its contract.
  The fields of a `pub` struct are visible wherever the struct is.
  In `a.S {x̄} := e`, `S` must be a public struct of the file imported
  as `a`. The names in the braces are local binders in field order.
  After resolving `a.S`, the same unpacking and ownership rules apply
  as for a local struct (core, [E-Unpack]). In particular, moving a
  value with a promise field still consumes that value. A decision
  on `a.f(ā)` is a site named `f` ([U1]), as the call names the operation.
- **[U23] The host's declarations.** `extern control` and `extern resource`
  declare what the host provides. Neither declaration takes `pub`. They belong to the program, not to the
  file that holds them: every file names one by its bare name, without an
  import, and `a.m` is an error for one. A host declaration is in one file of
  the program, and no other declaration of any file has its name. One with the
  name of a built-in operation (core, section 6.6) takes its place, as in a
  core program. One with the name of a built-in expression, `clone` say, is
  called by the bare call `clone(x)` in every file, where the call is a whole
  statement, bind, assignment or decision; `x.clone()` stays the built-in one.

One program of several files elaborates to one core program. The declarations
of the entry file keep their names; a declaration of another file, and a
control with the name of a built-in operation in any file, get a name of their
own, which is unique in the program and begins with the stem of the file's
name (`settings__load`). The host's declarations keep theirs, which are the
names the host answers to.

A variant may have the name of a control (the author's choice of 20 December
2026). A decision on a value of the variant reads the value, and a call calls
the control. The core writes both as `Δ name(…)`, so the variant gets a name of
its own there, in the entry file too. The same holds beside a callable
parameter or a built-in operation of that name. A callable parameter with the
name of a built-in operation gets one too, so that `push(n)` calls the parameter
and `q.push(7)` the operation. The C interface keeps the written names.

A function or a control may also have the name of a built-in expression: a
number type (a conversion), `cell`, `open`, `contents`, `trim`, `bytes`,
`is_scalar_boundary` or `total_order`. It takes the place of the built-in one in
its own file only, and an outcome of the same name goes with the control
([C4]). In every other file the built-in keeps its meaning (the author's choice
of 20 December 2026). In the core such a declaration has a name of its own; in
the C interface it keeps the written one.

- **[U24] Generic declarations and their instances.** A struct, variant, view
  struct, function or control with `Generics` is generic: each of its type
  parameters stands for a type in its fields, parameters, result, contract
  and body. A declaration lists each parameter once, none has the name of a
  built-in type, and a host declaration has none. `S<τ̄>` is a type where `S`
  is a generic struct or variant with as many parameters as the types given;
  a generic struct or variant is never named without them. Each name in a type
  argument must be declared in the file, and the argument must be a type that a
  field could have: no borrow, no view ([W6]) and no task set ([W11]), also
  where no field stores it. The state of a parameter bound by `iterator` is a
  view ([U25]). Every other use
  of a generic declaration names an instance, whose types are inferred as
  [U20] says: a call (in a decision, a capture, `forward`, a call statement,
  `await`, `run`, or an expression) by the types of its arguments; a
  constructor by the type that its place asks for, and otherwise by the
  types of its fields; and a struct taken apart by the type of the value, whose
  instance also says whether the value is moved ([U11]) and what types the names
  get. The value of a field may itself be such a constructor, in a vector, a box
  or a cell too. A place read through a borrow gives the type behind the borrow,
  since the field gets a copy. A variant's constructor gives the types of its own
  fields, and a decision on the value has that instance. A
  parameter is given by the first argument whose type has it in place, and
  an argument that is a borrow gives the type it borrows. A parameter that
  no argument gives is an error. The instance of `f` at the types τ̄ is the
  core declaration `f⟨τ̄⟩` (section 3 of the core), with each parameter
  replaced by its type, and each use names it so in the core program, which
  holds no generic declaration. A file may have a generic type and a generic
  function or control of one name, and a constructor or a type means the first,
  a call the second; two types, or two callables, of one name are an error
  ([C1]), generic or not; the program holds the instances that its
  declarations use, directly or through other instances, and at most 256 of
  them, so that a control that calls itself at a larger type is an error. A
  closed outcome binder has the type of its instantiated payload field,
  including associated types selected by the concrete implementation. A
  generic control produces no task set: `tasks<f>` names a control that is
  not generic. Each generic declaration is checked once, against its bounds,
  whether or not anything uses it (section 4 of the core). It is checked as
  its abstract instance, at types that the program cannot write: each type
  parameter is a type of the kind `must` that is not fault-releasable
  ([T1a]), each associated type of a bound is another, and each control of a
  bound is a signature that every implementation meets ([U25]). Generic code
  may therefore move and borrow a value of a parameter type, and neither
  drop nor clone one, unless a bound names its kind ([U29]). A type parameter that the trait `iterator` bounds is
  a view struct instead, of the kind `drop`, since only views implement
  that trait ([U25]): its fields, which no program can name, are a shared
  and an exclusive borrow of its item, so that lending it reads and writes
  behind borrows as an implementation may ([L5] of the core). Generic code
  may move such a value, lend it exclusively from a name bound `~` or from
  a parameter `&~p`, name it as the origin of an item, walk it with `∀`
  ([U10]), and drop it; it may
  neither copy, clone nor lend it shared, nor put it in a vector, a box or
  a struct ([W6]).
- **[U25] Traits and their implementations.** These are the rules of v1's
  traits (`docs/traits.md`), carried over on 1 December 2026. A trait
  declares each associated type and each control once. A control of a trait
  has a receiver, its first parameter, of the type `self`, `&self` or
  `&~self`, and writes its contract, with a precondition and conditions where
  it likes, as any control. `implement t for τ` gives every
  associated type and every control of `t` exactly once: a type or a control
  that `t` does not declare, one given twice and one left out are errors. In
  the type given for an associated type, `self` is τ, and the names of the
  trait's associated types are those types, in any order. The type given for
  `x` is the one place where `x` is not the associated type: in
  `type x := [x]` it is the struct or variant `x` of the file, or a host
  resource of that name. A declaration of a file that imports this one does
  not count. No type given may depend on itself, whether or not anything uses
  it: `type x := x` in a file without such a type is an error, and so are
  `type x := y` and `type y := x` in any file. As in v1
  (`docs/traits.md`), such a type is expanded to a depth of 64 at most, and its
  core spelling has at most 16,384 bytes of UTF-8. The depth is 0 at the type
  given and grows by one at each part of a type and at each name followed.
  τ and the types given are declared and owned: they hold no borrow and no
  view, except that τ is a view for `iterator`. This is checked even where the
  trait has no control. A program has at most 1,024 implementations, over all
  its files; the abstract instances of [U24] do not count.
  Each control of the implementation has the signature of the trait's once
  `self` is replaced by τ and each associated type by the type given for it.
  That is, the types of its parameters, in their order; the alternatives of
  its contract, in any order, each with the types of its payload in their
  order and each borrow derived from the parameters at the same places; it
  is `async` where the trait's control is, faults only where that one may,
  uses no effect that that one does not ([F3]), and has the precondition of
  the trait's control and the condition of each of its alternatives, and no
  other: the same formulas, once the parameters of the trait's control and
  the fields of each payload are named as the implementation names them, by
  position. A generic declaration that calls the control of the trait is
  checked once ([U24]), against that precondition and those conditions, and
  each of its instances calls a control with the same ones. Equality is the
  author's choice of 1 December 2026: a rule by which an implementation may
  ask less and promise more, proved at each implementation, would accept
  every program that this one accepts. The types in a trait's signatures are
  checked where the trait is declared, whether or not anything implements it:
  each name must be declared, each generic type must have its arguments
  ([U24]), and none may hold a cell, a promise or a future ([W16], [W17]). A
  type argument counts as held only where a field stores it, directly or
  through other generic types. A trait has at most one
  implementation for a type in a program. The prelude declares one trait,
  `iterator`, with the associated type `item` and the control
  `next(it: &~self) ■ found {value: &item ∈ it.*} │ finished` (the
  author's choice of 10 December 2026; `prelude.txt` of the
  [corpus](corpus.md)). No file declares a trait of that name, and only a
  view struct, or an instance of a generic one, implements it. An implementation is in the file
  that declares its trait or the struct or variant that τ names; a built-in
  type belongs to no file, so its implementations are in the files of the
  traits. τ names no type parameter. A type given for a parameter that `t`
  bounds is one for which `t` has an implementation. The control `m` of the
  implementation of `t` for τ is the core control `t⟨τ⟩.m`. In an instance,
  a method call `r.m(ā)` on a receiver whose type, or the type it borrows,
  stands for a parameter bound by `t` is a call of that control with `r` as
  its first argument ([U12], [U20]), and a decision on it is a site named `m`
  ([U1]). On a receiver of any other type the method form finds no control
  of an implementation. An implementation is visible outside its file
  where its trait and its type are ([U22]: each is `pub` in a file that
  another imports, declared in another file, or built in), and then each
  type it gives for an associated type names only `pub` declarations of its
  file, as in v1. The bound of an associated type is a kind ([U29]); v1's
  `type item: clone` is not in this draft.
- **[U29] A bound on a kind.** A type parameter may be bound by a kind, `copy`
  or `drop`, alone or before a trait: `t: copy`, `order: drop + placed`. A
  trait may bound an associated type by one: `type item: copy`. A type meets
  `copy` where its kind is `copy`, and `drop` where its kind is `copy` or
  `drop` ([T1]). Without such a bound a type parameter and an associated type
  have the kind `must` ([T1a]).

  A generic declaration is checked at types that have the kind of the bound
  ([U24]), which are fault-releasable, as every type of these kinds is
  ([T3]). What generic code may do with a value of one follows from the rules
  that there are. With either bound it forgets the value, overwrites it,
  holds it where it awaits ([TK4]) and makes a promise of it ([W17]). With `copy` it also reads the value where
  it stands and uses it again, gives it to a function ([W5a]) and declares a
  `copy struct` with a field of the type ([T1]). A value of a `copy` type has
  a clone where it is no view ([E-Build]), so generic code may clone one, and
  a vector of them. A bound gives nothing else. In particular such values are
  not compared, since a float is `copy` and has no `=` ([C1]). A value still
  moves without the mark `▾` ([U11]).

  A type given for a parameter meets its bound. That holds for a written
  type, for an inferred one ([U20]) and where generic code passes a type
  parameter of its own on, which has the kind that its own bound says. The
  type that an implementation gives for an associated type meets the bound
  that the trait writes, and in the signatures of the trait's controls an
  associated type has the kind of its bound, and `self` the kind `must`. The
  error stands where the type is given, and names the parameter or the
  associated type, its bound, and the kind that the type has.

  A parameter that `iterator` bounds is a view, whose kind is `copy` or
  `drop`. So `drop` before `iterator` adds nothing. With `copy` before it the
  view of [U24] holds its shared borrow alone, so generic code may copy it,
  and only a view without an exclusive borrow meets the bound.

  `copy` and `drop` are no reserved words. In a bound each is the kind unless
  a dot follows it, and no trait has one of them as its name.

- **[U30] Policies.** The author chose on 25 December 2026 that a policy is
  drawn, as a machine with named states ([proposal](behavior-proposal.md)):

  ```text
  ┄ The server accepts nobody before it has read its log.
  policy recovers_first
  │ starting
  │ ├ admission.start: ready → open │ failed
  │ └ queue_accept → ⊥
  │ open
  ╵
  ```

  It becomes the policy of the core with the same states, the first of them
  first. An operation is named as a call of it would be ([U22], [U23]): a
  control of the file or of an import, a control of the host, or `emit`. The
  steps of a line name the alternatives of its contract as the arms of a
  decision do ([U7]): each exactly once, by a step of its own or by a group
  `…g`, which stands for the alternatives of `g` that have none. So a policy
  is refused when an operation that it names gets a new alternative, until it
  says where that leads. The operation's fault is the step `fault`, which is
  written exactly where the signature says `faults`. A step without an arrow
  stays in the state. The core writes it with the state itself as its target.

  An operation that a state has no line for changes nothing in this state.
  `op → ⊥` forbids it with every alternative, one that it gets later too.
  `uses file.write → ⊥` forbids every operation of the host with that effect,
  but for those that have a line of their own in the state. `■ → ⊥` says that
  the control may not end here, and `■ a → ⊥` that it may not end with `a`.

  The lines of a generic control are those of each of its instances in the
  program ([U24]). What a policy says is no part of a signature, so one that is
  `pub` may speak of a control that its file keeps to itself ([U22]).

  In `policy quiet(c: queue_connection)` the name `c` is the subject, and each
  operation is written with it, `queue_read(c)`. Where an operation has two
  parameters of the subject's type, the line names the one that is meant, as
  in `copy(to: c)`.
- **[U31] Policies in force.** `require f satisfies p` puts `p` in force for
  each run of `f`, which is a control that this file defines. What a file's
  controls respect is so written in that file. The policy can be of another
  one, `satisfies rules.recovers_first`. `extern resource r keeps p` puts the
  policy `p`, whose subject has the type `r`, in force for each `r`. What a
  policy sees, and when it moves, is section 6.13 of the [core](core.md).

- **[U33] Contracts of behavior.** `vn2 contract FILE` writes what the public
  controls of a program do, and in which order, into a file beside it:
  `server.contract` for `server.rails`.

  ```text
  contract start(path: &string, port: u32, max_connections: u32, idle_ms: u32)
      ■ completed │ idle │ stopped │ failed {message: string} │ invalid_configuration
      uses console.write, file.read, file.write, net.accept, net.listen, net.read, net.write
  │ start
  │ ├ http_listen: listening → http_listen_listening │ failed → http_listen_failed
  │ └ ■ invalid_configuration
  │ http_listen_listening
  │ └ emit: done → emit_done
  …
  ╵
  ```

  The file has a contract for each `pub` control that the entry file defines, in
  their order there, and after these one for each control that a task set runs
  under one of them, in the order in which they are found. Each has two parts:

  - the **signature**, with every alternative and its payload written out, the
    groups and named outcomes among them, and with the conditions;
  - the **behavior** of the core ([W22]), the smallest machine that the tool finds. It
    names operations of the host, and controls, as the printed core does. An
    alternative without an arrow stays in its state. What a state does not list
    cannot happen there.

  A control without a body, one that has type parameters or callable parameters,
  and one that is not `pub` and that no task set runs have no contract. A `pub`
  control of these is named in a note.

  A state is named after the completion that first leads to it on a shortest
  history, `http_accept_idle`, and a later state of the same name gets a number.
  The first state has the name `start`. So an edit in one place renames little.

  Nobody writes such a file by hand, and a program does not import one. The tool
  finds the machine by a search, and the search is not trusted: the behaviors
  are given to the checker with the program ([PL8] of the core), which has to accept each
  of them and whose certificates the kernel validates. Where no machine within
  the limit of the tool has the events of a control, the command fails and names it.
  A recursive control can have a machine that allows more than the control does,
  and a comment in its contract says so ([analysis](analysis.md), section 7).
- **[U34] Comparison.** `vn2 contract --check FILE` finds the contracts of the program as it is
  now and compares them with the file. Nothing is written. These are errors:

  - an order of events that the contract in the file does not have. The message
    gives a shortest one: the completions from the first state on, and the first
    thing that the file does not list;
  - a signature that is not the one in the file;
  - a contract that is missing in the file, or that has no control now.

  A program that can do less than its file says is accepted with a note, since
  nobody who relied on the file is surprised. After a change that is meant,
  `vn2 contract FILE` writes the file again, and its text shows what changed.

The rule [U14] is what keeps `forward` from absorbing a new alternative
silently. A new alternative in a callee's own list has no entry in the caller
and is an error there. A new alternative in a group that both contracts
include appears in both signatures by that one edit.

## 8. Warnings

- **[U16]** An arm that disposes an alternative the checker proves impossible
  gets a warning that suggests `⊥`, in code that is not generic (core, Q5).
  Neither a generic control nor an instance of one gets it.
- **[U17]** A route to a path name that no label mentions gets a warning.
- **[U18]** The warning of [U5].
- **[U32]** A policy that is not `pub`, and that nothing requires or keeps,
  gets a warning, and so does a state to which no line of another state leads
  and which is not the first.

Warnings never change the meaning of a program. `vn2 check` prints them on
standard error, each once, as `FILE: CONTROL:LINE: warning: …`, with the name
that the entry file gives the control ([U21]). The verdict, the certificates
and the exit status are those of the program without them.

## 9. Input spelling and the formatter

The stored text is the glyph form with its rails. Nobody is asked to type it.

- **[G8] Words for glyphs.** Each glyph has a spelling in ASCII, accepted
  wherever the glyph is:

  | Glyph | Word | Glyph | Word |
  | --- | --- | --- | --- |
  | `Δ` | `delta` | `∀ x ∈ p`, `∀ i ∈ a..b` | `for x in p`, `for i in a..b` |
  | `→` | `=>` or `->` | `∈` | `in`, `from` |
  | `■` | `exit`, `exits` | `⊢` | `where` |
  | `□` | `leave` | `⇐` | `when` |
  | `↻` | `loop` | `⊥` | `impossible` |
  | `↑` | `again` | `←` | `<-` |
  | `?` | `if` | `↦` | `\|->` |
  | `‽` | `!?` | | |
  | `&` | `ref` | `…` | `..` |
  | `~` | `mutable` | `∅` | `map {}` |
  | `▾` | `move` | `┄` | `//` |
  | `≠ ≤ ≥` | `!= <= >=` | `∧ ∨ ¬` | `&& \|\| !` |
  | `÷` | `/` | `=` | `==` |
  | `[T]` | `vector<T>` | `K ⇀ V` | `map<K, V>` |

- **[G9] Braces for rails.** In the **plain form** a body, a loop body, a test
  block and an arm block are written in braces, the arms of a decision in
  braces separated by commas, and a label as `[mask]:` followed by a braced
  block or by statements on the same line. Statements are separated by line
  ends or `;`. A declaration is read in the plain form when its body opens
  with `{`, and in Rails otherwise.
- **[G10] The formatter** turns either form into the canonical Rails text. It
  is the identity on its own output. It never changes the order of statements,
  adds or removes a label, or changes what a mask says, and it keeps comments
  and blank lines. When formatting a file with imports, the formatter
  writes the same entry text it elaborated. A caller can supply the entry
  and imports from memory using `surface::format_with_files` ([U21]).

The control `spend` of the [fact logic](facts.md), section 2.1, in the plain
form:

```text
control spend(total: u32, used: u32) exits left {value: u32} | over {
    if used > total => exit over
    delta checked_sub(total, used) { difference {value}, underflow => impossible }
    exit left {value}
}
```

The plain form has the grammar of section 4: names come before types, and
binding is `:=`. The word-form files under `experiments/syntax_lab/syntax/v2`
predate this document; they put types first, as v1 does, and are the lab
transpiler's input only (question Q11).

## 10. Worked elaborations

### 10.1 An adapter with a group

```text
pub outcome storage_error
├ invalid_file {message: string}
├ storage_failed {message: string}
└ too_large

pub control load(path: &string) ■ loaded {values: string ⇀ string} │ …storage_error
│ ■ Δ json_file.load(path, 1048576)
│ ├ loaded
│ ├ too_large
│ ├ missing               → loaded {∅}
│ ├ invalid {message}     → invalid_file {message}
│ └ read_failed {message} → storage_failed {message}
╵
```

```text
control load(path : &string)
    ■ { loaded {values : string ⇀ string} │ invalid_file {message : string}
      │ storage_failed {message : string} │ too_large {} }

1  ⊤                ▷ load : Δ json_file.load(path, 1048576)
                          ▸ loaded {v} │ too_large {} │ missing {}
                          │ invalid {message} │ read_failed {message}
2  load.loaded      ▷ ■ loaded {v}
3  load.too_large   ▷ ■ too_large {}
4  load.missing     ▷ ■ loaded {∅}
5  load.invalid     ▷ ■ invalid_file {message}
6  load.read_failed ▷ ■ storage_failed {message}
```

`message` has two binders on histories that exclude each other, which the core
allows ([O1]). The arm `loaded` binds nothing in the source; elaboration gives
its payload the hidden name `v`. A caller disposes the three errors in one arm
and still names them where it wants to:

```text
│ Δ load(path): loaded {~values} │ …storage_error → ■
```

Under [U7] the group arm stands for `invalid_file`, `storage_failed` and
`too_large`, and `→ ■` exits with each under its own name. If `storage_error`
gains an alternative, this line and the caller's own signature take it up
through the group, and every caller that named the alternatives one by one
stops compiling until it names the new one.

### 10.2 For each

```text
pub control first<item>(source: &[item], accepts: &item → bool)
    ■ found {value: &item ∈ source} │ missing
│ ∀ value ∈ source
│ ║ ? accepts(value) → ■ found {value}
│ ■ missing
╵
```

```text
1  ⊤ ▷ each : ↻ each(i : usize := 0) ⊢ i ≤ len(source)
          1  ⊤         ▷ end : ? i = len(source)
          2  end.true  ▷ □ done {}
          3  ⊤         ▷ value := &source[i]
          4  ⊤         ▷ t : ? accepts(value)
          5  t.true    ▷ ■ found {value}
          6  ⊤         ▷ ↑ each(i + 1)
        ▸ done {}
2  ⊤ ▷ ■ missing {}
```

At statement 3 the index is in range because `end.false` and the invariant give
`i < len(source)`. At statement 6 the same two facts give the invariant for
`i + 1`. At statement 5 the payload borrow is derived from `source` alone,
which is what the contract's `∈ source` requires ([L4]). The callable parameter
`accepts` is the core's ([U27]): statement 4 tests a symbol of the logic, and
each call of `first` runs the instance that the function or lambda it is
given makes.

### 10.3 Binary search

The Rails text and the core form of `bound` are in the
[core calculus](core.md), section 2. Three points of this document appear in
it. `Δ upper: true → high │ false → low` is a decision on a `bool`, so it is a
test whose two alternatives have the path names `high` and `low` ([U6]). The
labels `after ∨ low` and `before ∨ high` mix the default names of one decision
with the routes of another ([U3]). And the `⊢` line is the loop's invariant
because it is the first line on the loop's rail ([G6]).

## 11. Outside draft 1

The reference programs use these forms. Their syntax stands as shown there;
their rules come with the core's draft 2 or with phase 5.

| Form | Example | Comes with |
| --- | --- | --- |
| Lexical fault boundaries | `fault boundary` and its contingency, as in v1. The named form is [G12]. | Draft 2 of this document, with a Rails drawing |
| Recursion and owned boxes | A control that calls itself; `box<expr>`, `box(e)` | Phase 5. The corpus states what its parser and interpreter assume. |
| Cells | `common: cell<queue> := cell(queue {[], 0})`, `q: &~queue := ~open(common)`, `contents(common)` | Since 15 December 2026: section 4.3, for the tasks of the port of phase 8 (core, [B6]) |
| Promises | `Δ promise(): made {giver: promise<u64>, taker}`, `Δ give(▾giver, id) arms`, `abandon(▾giver)`, `Δ await take(~taker) arms` | Since 15 December 2026: section 4.3, the second part of the same choice (core, [E-Promise] to [E-Take]) |
| The first of several awaits | `Δ await first` with a line for each operand and `└ cancelled` | Since 16 December 2026: [U28], the third part (core, [E-First]); read, written and given to the core by Rails since the same day (oracle, section 16.234); checked since 17 December (section 16.235); compiled since the same day, in a task that is not a member of a set (section 16.236) and in a member task (section 16.237) |
| Callable parameters and function values | `accepts: &item → bool`, `value ↦ value ≥ limit`, `test: (&item) ■ matched │ skipped` | Since 9 December 2026: [U27], for closures that do not escape the call; escaping closures later in phase 5 |
| Policies and resource protocols | `policy`, `require … satisfies`, `keeps` | Since 25 December 2026: [Y13], [U30], [U31]. The reader and the formatter have them, the oracle holds them, and the checker has the rules for a policy of a control. It refuses by name a program in which a resource keeps one (oracle, sections 16.667 to 16.670 and 16.677). They take the place of `protocol a? ; (b │ c)`, which the reference programs show. |
| Contracts of behavior | `server.contract`, written by `vn2 contract server.rails` | Since 27 December 2026: [Y14], [U33], [U34]. On paper. |
| Modules and visibility | `import "…" as name`, `pub` | Since 1 December 2026: [U21] to [U23], section 7 |
| Process entry and status | `outcome process_result: done ↦ 0 │ missing ↦ 3` | Draft 2 of this document |
| Text interpolation | `emit("{value}")` | Core [E-Text]. Each unescaped brace pair encloses an integer or string expression. |

## 12. What this document asked of the core

1. A bind may take a borrow, `x := &p` and `x := &~p`. The core now writes
   this with operands; an assignment never takes one ([W8]).
2. The test at the site of a `Δ` on a `bool` and the test `?` are one core
   form; nothing changes.
3. The acknowledgement rule [C2] stays as it is. Groups exist only in the
   surface and in the record a contract keeps of the groups it includes.

Writing the [corpus](corpus.md) added these to this document: traits and
their layout ([G11], [Y11], [U20]); named boundaries ([G12], [Y12]); `copy`
types ([G4b]); the narrower move mark ([U11], question Q19) and `▾` in
assignments, literals and constructors ([G7a]); `■ ▾x` ([U14]); a qualified
name for a contract or a group; `await` and `run` on a call statement; and the
lookup of the method form ([U12]). It added [E-Supervise] to the core, and
changed [W12] and [E-Cancel] there.

## 13. Choices and questions

Choices of this draft that follow from the accepted decisions and from the
reference programs. The author accepted them with phase 1 on 20 November
2026:

1. **Rails are syntax** ([Y10]). The parser reads block structure from them
   and does not repair them.
2. **A label stands only on a body's rail** ([Y5]), never inside a dashed
   block. Paths belong to the body, as names and atoms do in the core.
3. **A route names and does not jump** ([U2]). Every statement on the solid
   rail runs on every history still running.
4. **A name that two arms have by default must be qualified; routes may
   merge** ([U3]).
5. **An arm without a pattern binds nothing** ([U8]).
6. **`▾` is required exactly where a value moves whose type holds an
   obligation**, and for taking a variant apart by value ([U6], [U11]).
   Moving any other value is unmarked. The first draft asked for the mark on
   every value of kind `must`; the corpus showed what that does to generic
   code (question Q19).
7. **A group arm needs the group in the callee's contract by name** ([U7]),
   and `forward` needs each entry of the callee in the caller ([U14]). This
   refines the plan's section 5.4, which asked for a named contract; the
   reference program `ordered_search` forwards a contract of one unnamed
   alternative, and the rule admits it.
8. **`¬` applies to one path** ([G5]), with the warning of [U5]. This is the
   answer to Q4 of the core.
9. **Mutating a vector or a map inside `∀` is checked, not forbidden**
   ([U10]): the invariant at `↑` decides.
10. **`■ auto` is inferred callee first, and an integer literal that nothing
    else types is `u32`** ([G3]), as in v1. A group that is passed on whole
    stays a group in the inferred contract.

The author answered the questions of this draft on 20 November 2026 and took
the recommendation in each case:

| | Question | Decision |
| --- | --- | --- |
| Q11 | Is the input spelling a second grammar or the same one? | **The same one** ([G8], [G9]): Rails with words for glyphs and braces for rails, names before types. One grammar to specify, to parse and to learn. The plan's table shows the type-first form `type name = value` as the word for a binding; taking the recommendation retires that form, and the migrator of decision D8 reads v1 instead. |
| Q12 | How is assignment written? | **`x ← e`**, typed `<-`. The reference programs never assign, so nothing was adopted. `=` is equality and `:=` binds. |
| Q13 | How is the remainder written? | **`mod`**, as a word operator: `hash mod len(buckets)`. No glyph for it is in common use. |
| Q14 | How is a decision site named when two would collide? | **`name : Δ …`** ([U1]), the core's own form. |
| Q15 | What does a `□` with no name mean? | **Leaving with nothing to tell apart**, allowed only when no `□` of the loop has a name ([U9]). |
| Q19 | Is the move mark `▾` written where a value of a parameter type moves? | **No** ([U11]). A type parameter has kind `must`, so the first draft marked every move in generic code: 76 marks in the 231 lines of the rewritten library, against 6 in the settings application. The mark is kept for types known to hold an obligation, and an exit by a captured outcome is written `■ ▾result`, where the reference program has `■ result`. |

## 14. Changes after acceptance

The author accepted this document on 20 November 2026. What changed afterwards,
and what asked for it:

| Date | Change | Asked for by |
| --- | --- | --- |
| 1 December 2026 | [U21] to [U23] (section 7) give modules and visibility their rules, those of v1's file modules (`docs/modules.md`): a file is a module, an import names a file relative to its own, a qualified name reaches only a `pub` declaration, a `pub` declaration of an imported file names no declaration of its file that is not `pub`, and cycles, missing files and the limits of 256 files and 8 MiB are errors. Two points differ from v1, because the v2 grammar has no `pub` on a field and writes the host's declarations in source, where v1 has a manifest: the fields of a `pub` struct are visible with it, and `extern control` and `extern resource` belong to the program and are named without an import in every file, as the corpus names `json_encode` and `http_connection`. Both are listed for the author. | The reader of the corpus (review finding RS1): 7 of its 17 files import another, and the rules were left to this draft (section 11). |
| 1 December 2026 | [Y1] lets the line that closes a parameter list begin with `)` in the first column. | The reader of the corpus (review finding RS12): seven files of the corpus and the reference programs of `experiments/syntax_lab/rails/` close a parameter list so. |
| 1 December 2026 | A control with the name of a built-in operation has another name in the core program ([U21]), so that the method form reaches the built-in and the plain call the control, as [U12] says. | The reader of the corpus (review finding RS6): `values.get(key)` in `settings.txt`, which declares a control `get`, was refused. |
| 1 December 2026 | [U24] says which instance each use of a generic declaration names, how a constructor and a struct taken apart get theirs, that a parameter no argument gives is an error, how an instance is named in the core, and the limit of 256 instances. Section 4 of the core gives the dynamic semantics for closed instances, and [U20] infers type arguments from the arguments; neither said what a constructor or a struct taken apart names, nor what bounds the instances of a program. | The reader of the corpus (review finding RS1): 8 of its 17 files declare generic controls, and `traversal.txt` a generic view struct and function. |
| 1 December 2026 | [U25] gives traits and their implementations the rules of v1's traits (`docs/traits.md`): conformance member by member, the signature compared once `self` and the associated types are replaced, one implementation for a trait and a type, and an implementation in the file of its trait or of its type. It says what an instance calls for a method call on a parameter bound by a trait, what the core names that control, and what this draft leaves out. | The reader of the corpus (review finding RS1): five of its 17 files declare traits, and their rules were left to v1 (core, section 10). |
| 1 December 2026 | [U24] says how a generic declaration is checked once against its bounds: as its instance at abstract types of the kind `must`, with the controls of its bounds as signatures, whether or not anything uses it. Section 4 of the core and [T1a] require the check, and said nothing of how it is made. | Review finding RS1: the crate checked each instance and not the definitions, so a generic declaration that nothing used was not checked, and one that dropped a value of a parameter type passed at the types it was used at. |
| 1 December 2026 | Section 3 says how the formatter wraps a declaration head and a function that do not fit in 100 columns. | The formatter put every head on one line, however long (review finding RS14), while the corpus wraps long heads with `)` in the first column, as [Y1] allows since RS12. The layout is the corpus's. |
| 1 December 2026 | Section 4 lists the words that are names wherever a name can stand, and [G7b] says that `next` and `into` are words only after `await` and after a spawned call, and that no `async control` is named `next`. | Review finding RS12: section 4 made every word of the grammar a keyword, while the reference model uses `next` as a loop parameter, the prelude's `entry_at` has a payload field `next`, and the corpus uses `next`, `view` and `release` as names. The author chose on 1 December 2026 that such words are names where no grammar word can stand, as the reader took them. |
| 1 December 2026 | Section 3 says that the formatter keeps the line breaks that the author of a control's signature wrote, and breaks it further only where a line does not fit. | Review finding RS14: the formatter put a contract that did not fit after the head one entry to a line and `uses` beside its last entry, while the corpus keeps several entries of one `■` on a line, `⊢` on the head line where it fits, and `faults` and `uses` on lines of their own, as its author chose. Five of the twelve corpus files that read were changed by the formatter for that alone. |
| 1 December 2026 | [U24] says that each use of a generic declaration names its instance in the core program, which holds no generic declaration. | Review finding RS1: `vn2 print` and `vn2 expand` did not take a program with generic declarations, since the elaborated program named templates at their uses and only `resolve` knew the instances. They write the core program now, and the core reader reads the names of instances (oracle.md 16.14). |
| 1 December 2026 | The grammar lists `outcome < QName >`, the type of a captured outcome of a control or of a declared outcome ([C4] of the core). | Review findings RO13 and RS13: the reader read the form and the formatter wrote it, and the grammar did not list it. The author chose on 1 December 2026 to list it. |
| 1 December 2026 | Section 3 says how the formatter writes the head of a named boundary, an outcome declaration, and `count` and `trim`. | Review finding RS14: the formatter put `retains` on the line of the parameters however long, wrote `contingency (` with a space, put every outcome declaration with a status one alternative to a line, and wrote `trim(t)` and, in a test, `count(s)`, while the corpus writes `contingency(`, `retains` on a line of its own where its author broke the head, statuses on one line, `t.trim()` and `s.count()`. The layout is the corpus's. |
| 1 December 2026 | Section 3 says which arms and labels the formatter aligns, and that a list of parameters keeps the breaks its author wrote. | Review finding RS14: the formatter aligned a label that names several alternatives with the labels beside it and filled wrapped parameters into as few lines as fit, while the corpus does neither (`main.txt`, `http.txt`). The arms of three decisions of the corpus are aligned as in every other (corpus, section 9). |
| 1 December 2026 | Section 3 says how the formatter breaks the condition of a test. | Review finding RS14: the formatter joined a condition that its author broke at `∨` into one line, however long (`server.txt`, 104 columns). |
| 1 December 2026 | Section 3 says that a function's parameters that its author wrapped keep the author's breaks. | Review finding RS14: a control's and a boundary's parameters kept them, and a function's were joined wherever they fit. |
| 1 December 2026 | Section 3 says how the formatter wraps a statement, a function's expression and a struct's fields that do not fit, and when a label's short form gives way to its block. | Review finding RS14: the formatter wrote each of them on one line, however long. The corpus has no statement too wide for a line; the layout is that of a head's parameters ([Y1]) as far as [Y8] allows, where a line that goes on begins with white space, so its closing bracket cannot stand alone in the statement's column. |
| 1 December 2026 | [U25] says when an implementation is visible outside its file, and that its associated types then name only `pub` declarations, the rule of v1 that the draft had left out. | Review finding RS1: an imported file could give a type that is not `pub` for an associated type of a `pub` trait and a `pub` type, and so show it to every file that imports the trait. |
| 1 December 2026 | [U25] says that a control of an implementation has no precondition. | Review finding RS1: an implementation's control could have a precondition that the trait's control, which has none, does not; the generic declaration that called it was accepted, and the checker refused each of its instances instead ([P3]). |
| 1 December 2026 | [U25] lets a control of a trait write a precondition and conditions, and asks each implementation for the same ones, its own names for the parameters and the fields of the payloads aside. | The reader refused them in a trait, and an implementation could write conditions that no generic declaration could use. The author chose equality over entailment and over none: it needs no proof of its own, compares them as [U25] compares the rest of the signature, and can be relaxed later without refusing any program that it accepts. |
| 1 December 2026 | Section 3 says that an arm whose statement does not fit after it has the statement in its block, and which arms keep their line. | Review finding RS14: the formatter wrote each arm on its line, however long, and [Y7] does not continue an arm's line. A block is what an arm that ends in `→` opens already, as a test's body goes below its condition; an adapter's arm opens none ([U13]). |
| 2 December 2026 | [G13] (section 4.4) limits the depth of blocks to 64 and of an expression to 256, and its nested brackets and prefix operators to 1,024, and says on what stack the reader, the formatter and `vn2` run. | Review finding RS10: the reader recursed without bound, so a deep enough program overflowed the stack of whoever read it (in a debug build an operator chain 256 deep, 512 nested calls and 256 nested tests each did, on the 8 MiB of a main thread). The limits are those of the design that Astra wrote down on 23 November (Yip 0001), counted on the tree, operator chains included, and checked against the code of now. |
| 2 December 2026 | Section 3 says that a string literal is written as its author wrote it, escapes included. | Review findings RS3 and RS14: the formatter wrote every string with the escapes of the core text, so `\{` and `\}`, which keep a brace from interpolation, were taken out, and `settings/http.txt` was not kept as written. |
| 4 December 2026 | Section 3 gives the breaks before binary operators in an expression with no list to wrap. | A function or statement could run past 100 columns for the full length of an operator chain (RS14). The breaks use existing continuations in [Y1] and [Y8]. |
| 4 December 2026 | Section 3 specifies how the formatter wraps a variant constructor whose marked line exceeds 100 columns. | The colon form already admits signature continuations for the fields ([Y1], [G4b], RS14). |
| 4 December 2026 | Section 3 applies the same payload wrapping to an outcome alternative, with its status after the closing brace. | An individual outcome could exceed the width on a marked line even after the declaration went to lines (RS14). |
| 4 December 2026 | Section 9 describes formatting a supplied entry with imports. | The file formatter reopened the entry after elaboration. RS15 records the two-revision example and the tests. |
| 4 December 2026 | Section 3 preserves an authored continuation before a call argument in a rail statement. | RS14. A short binding and a forwarded call both lost their argument breaks on formatting. |
| 4 December 2026 | [Y7] allows a marked arm to continue on its body rail. The formatter uses this for wide adapter arms. | Author decision on RS14. The colon form could run the same adapter, but a comment between its continued arms interrupted the statement under [Y8]. |
| 4 December 2026 | Section 3 preserves call argument breaks in a function expression, independently of its parameters. | RS14. A short signature and expression previously collapsed to one line even when an argument began a continuation. |
| 4 December 2026 | Section 3 preserves a continued vector element, constructor field and exit payload field. | RS14. All three lists were joined even where the author had put their next item on a new line. |
| 4 December 2026 | Section 3 preserves list breaks in test conditions, horizontal decisions and marked arms. | RS14. These constructs each chose their layout before the ordinary statement formatter saw their lists. |
| 4 December 2026 | Section 3 preserves the breaks of corresponding lists when grouping elsewhere in the expression changes. | RS14. Removing redundant parentheses previously discarded the breaks of a second call to the same function. |
| 4 December 2026 | A trailing comment follows the final token of a wrapped statement. | RS14. A comment after an adapter payload moved inside its opening brace when the arm was wrapped. |
| 4 December 2026 | Section 3 aligns arrows on the junction line. | RS14. A continued head with three fields pushed the neighboring `high → failed` onto two lines. |
| 4 December 2026 | [G10] keeps list item breaks when converting a simple plain statement on its own lines. | RS14. A multiline call was joined when its plain body was drawn with rails. |
| 5 December 2026 | Section 3 specifies the scope of written argument breaks when plain statements share a line ([G9], [G10]). | RS14. A split call between two calls of the same name was joined. |
| 5 December 2026 | [G9] and [Y9] attach a trailing comment to the last statement on its line. | Two semicolon-separated calls printed the comment beside the first |
| 5 December 2026 | [Y6] keeps written argument breaks in a plain test predicate. | A braced test joined the operands of its call |
| 5 December 2026 | [Y6] preserves authored list breaks in an inline consequence. | A plain test can keep its consequence on the arrow and still continue a call |
| 5 December 2026 | [Y7] keeps argument breaks in a plain decision operand. | The rule holds in the horizontal form and above marked arms |
| 5 December 2026 | [Y7] keeps list breaks in the corresponding plain decision arm. | A braced arm list can be printed after the operand or with junctions |
| 5 December 2026 | [G6] retains the location and list breaks of the first loop obligation. | A split invariant call was joined when separated from the loop body |
| 5 December 2026 | [Y5] uses a label block when its printed statement retains a list break. | Redundant grouping that disappears does not force an otherwise short label into a block |
| 5 December 2026 | [U10] prints the collection of a for-each with the surface expression spelling. | Indices now keep authored string escapes and the normal method spelling |
| 5 December 2026 | Section 3 wraps the effects of an explicit control between whole qualified names. | Two `uses` lists in a checked forwarding program each occupied 157 columns. |
| 5 December 2026 | Inferred controls use the signature width for effect lists. | The same forwarding program printed a 164-column inferred contract. |
| 5 December 2026 | An effect that starts a signature continuation keeps its break. | Joining effects moved a comment from the first effect to the last. |
| 5 December 2026 | Named boundaries wrap long retention lists between names. | Four retained parameters produced a 128-column continuation. |
| 5 December 2026 | Retained names preserve breaks written within the list. | The formatter had joined a short list across its intervening comment. |
| 5 December 2026 | A control precondition wraps its expression within the signature width. | The same boolean chain occupied 155 columns on its own continuation. |
| 5 December 2026 | A function precondition reserves room for its result and binding symbol. | A valid identity function printed a 163-column precondition. |
| 5 December 2026 | Outcome postconditions wrap at expression boundaries. | A single-field outcome ended with a 159-column closing-brace and condition line. |
| 5 December 2026 | Inferred signatures keep the authored lines of their contract clauses. | The earlier printer joined a short precondition, inferred contract and effects onto one line. |
| 5 December 2026 | The signature width includes the rails of traits and implementations. | RS14 and RB21. The twelve 99-, 100- and 101-column cases exercise top-level and nested formatting. |
| 5 December 2026 | The Rails reader applies [Y1] to the contingency signature after a boundary. | A parameter on the line after the opening parenthesis stopped the reader at the end of the first line. |
| 5 December 2026 | An overwide contingency signature wraps its message parameter. | The single-line reproducer was 105 columns. |
| 5 December 2026 | A contingency keeps a break before its parameter or closing parenthesis. | A short message parameter was joined even when the author began a line with it. |
| 5 December 2026 | A separate plain-form contingency can continue its signature before its opening brace. | The reader collected a braced body but stopped at the first header line when the brace came later. |
| 5 December 2026 | List breaks of a statement inside a separate braced handler follow that statement. | An emit call sharing a line with a binding lost the break before its argument. |
| 5 December 2026 | An attached braced contingency can continue after the line it shares with the work body. | The work body balanced its braces before the message parameter was read. |
| 5 December 2026 | A trailing comment on a contingency header follows its closing parenthesis when the header wraps. | The closing comment would otherwise attach to the opening parenthesis. |
| 5 December 2026 | [G12] requires the declared message type to agree with the core fault message. | A non-string annotation was lost before resolution. |
| 5 December 2026 | A named boundary keeps an authored parameter break when its closing parenthesis follows the final parameter. | The reader previously derived wrapping just from the closing token. |
| 5 December 2026 | Contingency heads in Rails and either placement of a braced handler share the 100-column boundary. | A previously unreadable split signature and a previously overwide one must both print and reread. |
| 5 December 2026 | An external resource wraps its optional cleanup clause between the name and `on fault release`. | The cleanup clause of an 80-character resource name printed on a 113-column line. |
| 5 December 2026 | A resource name that does not fit after `extern resource` goes four spaces in. | The head and its name could exceed the width even before the cleanup clause. |
| 5 December 2026 | Written breaks before the resource name or a cleanup word retain their positions. | Joining the words also moved intervening comments. |
| 5 December 2026 | Explicit file visibility is rejected on both kinds of host declaration. | The reader accepted both markers even though the grammar gives neither declaration a `pub` form. |
| 5 December 2026 | A trait name may start a four-space continuation under [Y1], including after a keyword alone. | The printer kept a long trait name on the first line and the reader refused a line holding only `trait`. |
| 5 December 2026 | Implementation signatures keep written breaks and wrap the `for` clause between its trait and target. | Two individually short names could produce an overwide declaration. |
| 5 December 2026 | An associated type declaration wraps within the two columns occupied by its rail. | An implementation could print its associated type assignment beyond physical column 100. |
| 5 December 2026 | An import wraps at its path or `as` clause without splitting the path literal. | A valid loaded import had no width handling in the formatter. |
| 5 December 2026 | An import keeps the written breaks before its path, `as` and alias. | Joining an import moved comments written between its parts. |
| 5 December 2026 | The 100-column boundary applies to resources, traits, implementation headers, associated types and imports. | The preceding compiler produced the expected layout in ten of thirty physical-width and authored-break cases. |
| 5 December 2026 | Count the field opener when wrapping generic struct headers. | The single-parameter `pair` header reached 105 columns. |
| 5 December 2026 | Retain a written break before a generic struct parameter, including after a comma. | An authored parameter break or a comment preceding it could move. |
| 5 December 2026 | Use the available head width for generic variants in marked and colon layouts. | Choosing the constructor layout previously left the type parameter list unwrapped. |
| 5 December 2026 | Lay out type parameters before value parameters in a generic function. | A wrapped value parameter list could still start with an overwide function head. |
| 5 December 2026 | Wrap the type parameter list before the value parameters of a control. | The single-line type list could exceed the width with both inferred and explicit outcomes. |
| 5 December 2026 | Continue a trait bound after the colon if the whole type parameter exceeds a continuation. | Moving the whole bounded parameter could still exceed 100 columns. |
| 5 December 2026 | Retain a written break after the colon of a generic bound. | Two bounds of the same trait can have distinct comments and breaks. |
| 5 December 2026 | Keep a comma or closing angle that begins a generic continuation. | A comment before the closing angle could land after the field list. |
| 5 December 2026 | Keep an opening generic angle on a continuation when written there or when the angle overflows. | A comment between a declaration name and its type list could move to the next declaration. |
| 5 December 2026 | Qualify flat and continued generic heads on both sides of the 100-column boundary. | A one-column error changes which input the formatter keeps. |
| 5 December 2026 | Wrap a field or value parameter that does not fit on a line of its own. | Two 101-column fields remained in the generic `pair` reproducer. |
| 5 December 2026 | Include the contract indentation and any implementation rail when continuing a typed payload field. | A field that fit at file indentation could overflow in a control alternative. |
| 5 December 2026 | Wrap long origin clauses between complete origin names, counting commas. | Moving the whole type and its origins after the field colon could still leave a result wider than 100 columns. |
| 5 December 2026 | Use field continuation width for the single message parameter of a contingency. | Four spaces and a long message name could leave the wrapped parameter over width. |
| 5 December 2026 | Keep a break before a function parameter when the closing parenthesis follows the final type on its line. | The formatter only remembered written breaks when the closing parenthesis started a line. |
| 5 December 2026 | Keep breaks before control parameters when the last input shares a line with its closing parenthesis. | An authored break between value parameters disappeared for explicit and inferred contracts. |
| 5 December 2026 | Retain a written break after an input colon in functions, controls, boundaries and contingencies. | The input list recorded parameter starts but had no record for the type. |
| 5 December 2026 | Place comments at the source lines of parameter names and continued types. | Moving the opening parenthesis onto its own line shifted the remaining input comments. |
| 5 December 2026 | Keep authored struct field, type and closing-brace continuations with their comments. | A small multiline struct could collapse, leaving its documentation after the declaration. |
| 5 December 2026 | Qualify 99-, 100- and 101-column typed fields at file and trait depth. | The field separator and the physical rail can each change the wrapping decision. |
| 6 December 2026 | Use the colon form to retain a written field or type continuation in a variant. | The short `some {value: item}` constructor lost a written type break. |
| 6 December 2026 | Retain a written break between variant constructors and attach comments to the constructor they accompany. | Joining short alternatives moved the comment on a constructor. |
| 6 December 2026 | Retain written field and type breaks in a named outcome, including a status on its closing brace. | A short outcome payload lost its field-type continuation. |
| 6 December 2026 | Retain a written break before a named outcome’s status arrow or its number. | The status and its comment can occupy different source lines. |
| 6 December 2026 | Retain the written type of an explicit result field on its continuation. | A short result contract lost a written field-type break and moved a trailing comment. |
| 6 December 2026 | Keep written breaks on either side of the result postcondition arrow. | A condition may continue after a short explicit result, with or without fields. |
| 6 December 2026 | Retain a written continuation before the origin marker of a borrowed result field. | A short explicit result rejoined its origin marker and moved its comment. |
| 6 December 2026 | Retain written breaks before individual borrowed origin names. | A comment after the marker or a comma accompanies that part of the list. |
| 6 December 2026 | Retain a written opening brace on a continuation of a nonempty result payload. | Moving the opening brace back beside the alternative changed the position of its comment. |
| 6 December 2026 | Count the field indentation and trailing comma when wrapping alternatives at the 100-column boundary. | A written type continuation takes precedence even when the field would fit. |
| 6 December 2026 | Keep a colon written on a continuation of a variant, outcome or explicit control-result field. | The field name and the colon can each carry their own comment. |
| 6 December 2026 | Retain a written break immediately before the colon of a struct field. | A generic struct could move a field comment past the colon. |
| 6 December 2026 | Retain a colon continued after a function, control, boundary or contingency parameter name. | A short input previously pulled the colon back to its name. |
| 6 December 2026 | Keep the colon of a trait bound on its own continuation when written there. | The type parameter and its bound can carry comments on different lines. |
| 6 December 2026 | Retain the opening brace of a struct on a continuation when written there. | The brace introduces either an empty struct or a list of typed fields. |
| 6 December 2026 | Keep the opening parenthesis on its written continuation in a function, control, boundary or contingency head. | Rejoining a short parameter list moved comments after the declaration name. |
| 6 December 2026 | Keep the colon introducing variant constructors or named outcome alternatives on a continuation when written there. | Comments can accompany the declaration name, the colon or the first alternative. |
| 6 December 2026 | Retain a written break before a function result colon or before its type. | The closing parameter list, colon and result type can each end different lines. |
| 6 December 2026 | Retain the written start of a function definition operator or its body expression. | A short function joined the expression to its binding, moving a comment. |
| 6 December 2026 | Include indentation, a trait or implementation rail, and the field separator when measuring a continued colon at 100 columns. | A written colon break should survive whether the flat field occupies 99, 100 or 101 columns. |
| 6 December 2026 | Keep written line starts among a struct’s visibility, type modifier, declaration keyword and name. | A generic struct name on a continuation lost its line and moved the keyword’s comment. |
| 6 December 2026 | Retain a continued variant name or modifier before either spelling of its constructors. | Joining the name to the keyword moved a comment ahead of the first constructor. |
| 6 December 2026 | Keep written continuations between the visibility, keyword and name of a named outcome. | A public outcome may present its alternatives as a colon list or with markers. |
| 6 December 2026 | Keep written breaks before a function keyword and its name, alongside any continued generic or input list. | A comment after the keyword belongs before the function name. |
| 6 December 2026 | Retain written control-head continuations in host declarations, fault handlers, traits and implementations. | The rail counts toward the width and stays on every continued method line. |
| 6 December 2026 | Retain a continued boundary name in both Rails and braced declarations. | The work signature can continue before the name and again before its input list. |
| 6 December 2026 | Retain a line beginning with `trait` after `pub`, independently of a break before its name. | A public trait could move the visibility comment onto the trait keyword. |
| 6 December 2026 | Keep `resource` on its continuation after `extern` alongside breaks in the resource name or release clause. | Joining the host prefix moved its comment across the resource keyword. |
| 6 December 2026 | Move an opening delimiter or a declaration colon to a continuation when appending it would exceed the available width. | A 100-column control or outcome name could gain a 101st column from its delimiter. |
| 6 December 2026 | At widths 99, 100 and 101, preserve authored word breaks and continue an overwide declaration name or its delimiter. | The rail, spaces and delimiter each consume columns. |
| 6 December 2026 | Retain the line of a control precondition marker and the line where its predicate starts. | Joining a continued predicate detached a comment from `⊢`. |
| 6 December 2026 | Retain a function precondition marker written on a continuation. | A short function could collapse a written precondition onto the parameter line. |
| 6 December 2026 | Honor a function predicate continued after the marker even when the marker follows the parameters on the same line. | The predicate and result type can each start on their own line. |
| 6 December 2026 | Retain a line beginning with `auto` after the contract marker. | Inferred contracts joined the marker and its keyword across a comment. |
| 6 December 2026 | Keep an explicit outcome on its continuation after `■` or `│`. | Indent a wrapped payload from the position of its continued name. |
| 6 December 2026 | Retain a line beginning with the outcome group name after `…` in a control contract. | A comment following the ellipsis belongs with that marker. |
| 6 December 2026 | Give an explicit outcome its own continuation when its name would exceed the available width after the marker. | The marker, rail and indentation count towards the width before an outcome payload. |
| 6 December 2026 | Move a predicate to its own line when it fits there and its precondition marker would take it past the width. | A boolean parameter name can occupy the entire predicate continuation. |
| 6 December 2026 | Continue a group name when its outcome marker and ellipsis take it past the target width. | The ellipsis and the outcome marker each consume one column. |
| 6 December 2026 | At 99, 100 and 101 columns, retain authored marker comments and keep continued contract names and predicates within the available width. | The rail of a trait or implementation consumes two columns. |
| 6 December 2026 | Retain a written break before or after a dot inside an effect name and attach a following comma to its last component. | Joining the components moved comments across the dot or member. |
| 6 December 2026 | Retain the source positions of `faults` and `uses` after the formatter expands a parameter list. | The keyword comments could move onto the generated parameter lines. |
| 6 December 2026 | Retain a written break inside the qualified name of a control’s named outcome. | Joining the name moved a comment across the exported outcome reference. |
| 6 December 2026 | Keep written dot and member continuations in a qualified outcome group, including after a continued ellipsis. | The ellipsis and the dotted path can each carry their own comment. |
| 6 December 2026 | Retain a continued dot or trait member in an implementation header. | A qualified implementation trait can be continued independently of `for` and its target. |
| 6 December 2026 | Retain an authored continuation inside an imported trait bound, counting only its first fragment on the preceding generic line. | Generic delimiters follow the final member of the bound. |
| 6 December 2026 | Retain a written break inside the qualified target type after `for`. | A local trait can be implemented for a type exported by another module. |
| 6 December 2026 | Retain a written break around a dot in an associated type definition on its implementation rail. | Type delimiters and constructors can precede qualified names in the definition. |
| 6 December 2026 | Give a generic comma or closing angle its own continuation when the last fragment of a bound fills the line. | A member can fit at column 100 while the following delimiter would take column 101. |
| 6 December 2026 | At 99, 100 and 101 columns, retain written dot and member breaks in qualified names across module snapshots. | Imported names and their comments occupy columns on both declaration and implementation rails. |
| 7 December 2026 | Place a trailing contract comment after the closing parenthesis and result when parameter wrapping puts them together on a new line. | An inline comment after `■ ok` moved to the opening parenthesis. |
| 7 December 2026 | Retain a trailing comment after the last token of an explicit or inferred result when the result expands. | A generated line for `■ auto` or a closing payload brace could leave its comment on an earlier line. |
| 7 December 2026 | Keep a final signature comment after the last effect or fault clause when layout introduces continuation lines. | A comment on the last effect could print beside the result that precedes the effect list. |
| 7 December 2026 | Retain a comment before a continued function result or body, including comments following its predicate, result type, or assignment. | After automatic parameter wrapping these three source-line endings could attach to the opener. |
| 7 December 2026 | Place a function body’s trailing comment on the output line containing the end of its expression. | Moving the body away from its parameters could leave its comment at the declaration opener. |
| 7 December 2026 | Retain a comment at the end of boundary inputs or its capture clause when parameter wrapping introduces lines. | A trailing capture comment could attach to the beginning of the boundary. |
| 7 December 2026 | Keep the trailing comment of a partially continued contingency parameter with its closing parenthesis. | If the author had already broken the parameter, a further width-induced break could attach the comment to its type. |
| 7 December 2026 | Retain a field list’s closing source line independently of whether that brace began a continuation. | A generated closing brace could leave its comment on a field or on the opening line of a struct. |
| 7 December 2026 | Keep a precondition’s trailing comment with the final predicate token when the formula wraps at boolean operators. | The predicate’s first line can move independently of its final operand. |
| 7 December 2026 | At flat declaration widths of 99, 100 and 101 columns, retain trailing comments on declarations with both flat and continued inputs. | A generated line can separate the end of the contract from the start of the declaration. |
| 7 December 2026 | Section 4.3 gives the wrapping and saturating operators `+% -% *%` and `+\| -\| *\|` their levels, float literals their form, a conversion `τ(x)` its type (so `u64(w).checked_mul(h)` is a method form, [U12]), and `Δ total_order(a, b)` and `Δ τ(x)` of a float their place; [G3] types a float literal that nothing else types as `f64`, in an inferred contract and in a binding; `f32` and `f64` are names of built-in types (section 4). | Phase 5 Numbers of the plan: the core gained conversions, the total operators and floats on 7 December, and the Rails reader had none of them (review, course item 5). |
| 9 December 2026 | Section 4.3 has the conditional `? c → a │ b` in the grammar of expressions, its word form, its level and how it chains. | The author's choice of 9 December 2026 for the value-position decisions of phase 5 (core, [E-Cond]). |
| 9 December 2026 | [U26] gives decisions that give a value, `x := Δ ω(ā)` and `p ← Δ ω(ā)` with arms `├ a {p} → e`, their grammar (section 4.2) and their elaboration to the decision and one guarded bind or assignment for each arm; [U6] gives `x := ω(ā)` for an operation with one alternative of one field; [U8] lists the value as a target. | The author's choice of 9 December 2026 for the value-position decisions of phase 5 (plan, phase 5; corpus findings O2 and O3). |
| 9 December 2026 | Sections 4.1 and 4.3 have callable parameter types, written `&item → bool`, `(&a, &b) → τ` and `(&item) ■ K`, and lambdas `value ↦ e` as arguments; [U27] says what they elaborate to; section 11 no longer lists callable parameters as outside. | The author's choices of 9 December 2026 for the closures of phase 5 (plan, phase 5; core, [W14], [W15], section 4.3). The spellings are those of the reference programs `first_match` and `search`, which section 11 said stand as shown there. |
| 9 December 2026 | Section 4.1 gives the contract of a control type its own rule, `CAlt (│ CAlt)*`: alternatives with the names and types of their payloads, without a condition, a group or a declared outcome, each once; section 4.3 says that a control type brackets even one parameter type, that a lambda may have none, `() ↦ e`, and how the formatter writes both; [U27] says that a name given for a callable parameter names the declaration of its file unless a value of that name is bound before it. | The reader of Rails (oracle section 16.53). The grammar had `Contract` after `■`, which allows `auto`, a group, a declared outcome and conditions; the plan has the type give the alternatives and the types of their payloads, and [W14] of the core forbids a condition. Left as written, a name given for a callable parameter in an imported file would name the entry file's declaration of that name, as the control of a bind `x := ω(ā)` in an imported file did (RS18, found with it). |
| 9 December 2026 | [U27] says what a named function or control gives the type parameters of a generic control, that a generic one given by its name is the instance that the parameter types of the callable type give, and that a type parameter in a callable type is no resource in the abstract instance, while an instance whose control type holds one is an error. | Generic controls with callable parameters and the reference programs `first_match` and `search` (oracle section 16.54). `search.txt` has `failed {reason: error}` in a control type; the abstract instance stood a resource in for `error`, which [W14] refused, while [U24] says the type of a parameter is a type of the kind `must`, which need not be a resource. "Inferred from the callable type" did not say which part of it; the parameter types, as for a call, are what the crate infers from. |
| 9 December 2026 | [U11] says that a slot whose type names a type parameter of the declaration called takes the mark that the value given asks for, that an expression that is not a place given for such an `&τ` is bound to a hidden name of its own type, and that an instance is held to the marks only in its abstract instance. | RS19 (review section 8): the reader asked the template's type, so a call that carried the mark at a resource was refused and one that did not was accepted, an instance at a resource was refused for the unmarked move that its abstract instance asks for, and a literal given for `source: &[item]` was bound at the type `[item]`. The sentence that the call carries the mark said so already. |
| 10 December 2026 | Section 4.3 has the slice `p[e₁..e₂]`, written where a shared borrow of a vector is expected, with or without `&`; the formatter writes `..`. | The author's choice of 10 December 2026 for the views of phase 5 (plan, phase 5): `&[τ]` is the slice, `&p[e₁..e₂]` in the core ([E-Slice]). |
| 10 December 2026 | [U10] has the forms `∀ i, x ∈ p`, `∀ k, v ∈ m`, `∀ x ∈ ▾v` and `∀ i ∈ a..b` with their elaborations, the grammar of section 4.2 the header `∀ name [, name] ∈ ([▾] Place \| Expr .. Expr)`, and note 9 the map. | The author's choice of 10 December 2026 for the iteration of phase 5 (plan, phase 5; corpus limit O1). |
| 10 December 2026 | The grammar of section 4.2 has the origin `name.*` of a payload field, and section 4.3 says what it is. | The author's choice of 10 December 2026 for the iterator trait (plan, phase 5): the origin `∈ it.*` (core [T4]). |
| 10 December 2026 | [U25] has the trait of the prelude, `iterator`, which no file declares and only a view struct implements; [U24] says that a type parameter it bounds is an abstract view of the kind `drop`, and what generic code may do with one; [U12] says that the receiver of a control of a trait is lent as that control declares too. | The author's choice of 10 December 2026 for the iterator trait (plan, phase 5). The method form passed the receiver of a control of a trait as it was written, so a receiver `&~self` was refused by [U11] (review RS22). |
| 10 December 2026 | [U10] has the sixth form, `∀ x ∈ e` over an implementation of `iterator`, with its elaboration: a hidden mutable copy of `e`, or `e` moved, lent to `next` by a loop without a parameter; a mark `▾` on an iterator and a walk of a borrow of one are refused. | The author's choice of 10 December 2026 for the iterator trait (plan, phase 5): `∀` over an implementation by value. A borrow of an iterator could be lent to `next` in place of the hidden name, but the choice says that `e` is copied or moved; a loop that decides on `next` walks a borrow. |
| 11 December 2026 | Section 4.2 admits an iterator expression in the header of `∀`. [U10] applies [U9] when a named leave exports a binder under its own name. | The grammar still required a place for an iterator, and the walk gave both the inner binder and its exported field the same core name. |
| 11 December 2026 | Section 4.3 illustrates a slice and a conditional in constructor fields. | The reader mistook the range in brackets and the separators of the conditional for the arms of a decision, including in an iterator expression. |
| 11 December 2026 | [U12] lists the method and call forms for checked indexed swap. | The author selected a public indexed exchange and the two outcomes of core section 6.6. |
| 11 December 2026 | [U24] gives a concrete outcome binder the instantiated payload type, including associated members. | A direct owning walk over such a binder could leave its item type unresolved (RS25). |
| 11 December 2026 | [G4] records the range and the source of a process-status default. | The settings launcher previously duplicated two final contracts’ defaults in C. The generated header now carries those defaults from the Rails entry. |
| 11 December 2026 | [G12] admits `async boundary` with a synchronous contingency. | The author chose same-pool request supervision after the measured settings case in corpus section 8. |
| 11 December 2026 | The text interpolation row refers to [E-Text]. A scalar walk reports UTF-8 byte positions. | The author selected these positions for the Phase 5 text library. |
| 11 December 2026 | Section 4.3 admits a shared text range wherever `&string` is expected. | The author chose one shared text type for whole strings and substrings. |
| 11 December 2026 | [U10] walks text and borrowed substrings with an optional UTF-8 position. | The author selected byte positions and a guaranteed-valid `u32` scalar. |
| 13 December 2026 | A trailing comment after an interior effect comma stays after that comma when the next effect begins a written line. | RS14. With `uses` moved to a continuation by the width, the comment went to the line of `■`. |
| 13 December 2026 | Section 4.3 has the select `‽ c → a │ b`, and [G8] its word `!?`. | The author's choice of the select in the core (core, [E-Select]). |
| 14 December 2026 | [U12] lists the method and call forms for the checked block move `slide`. | The author's choice of a public block move for the insertion of the stable sort, with the two outcomes of core section 6.6. |
| 14 December 2026 | Section 4.3 has the byte view `bytes(p)`, written where a shared borrow of a vector of `u8` is expected, with or without `&`. | The author's choice of 14 December 2026 of two built-in views between text and bytes (core, [E-Bytes]). |
| 15 December 2026 | [U12] lists the method and call forms of `as_text`, which reads bytes as text. | The second of the two views that the author chose on 14 December 2026 (core, [E-AsText]). |
| 15 December 2026 | Section 4.3 has the cell: the type `cell<t>`, `cell(e)`, `contents(e)` and the opening `~open(p)`, written where an exclusive borrow is expected and bound with its type; it says where a declared function, callable parameter or control of one of the three names is called, and that no trait is implemented for a type that holds a cell. [U11] counts a box and a cell among the types that hold an obligation where a component does, as the reader does. Section 11 lists the form. | The author's choice of 14 December 2026 for the port of phase 8 (core, [E-Cell], [E-Open], [B6]). The spelling `~open(p)` is this document's: the [proposal](sharing-proposal.md) wrote `open(c)`, and every exclusive loan of Rails carries the mark. |
| 15 December 2026 | Section 4.3 says that no type in the signature of a control of a trait holds a cell, and that the trait is refused where it is declared. | The core's [W16] as corrected on this day (core, section 12). The reader refused such a trait only where a generic declaration was bound by it, with the message of the rule for an extern control, since the abstract instance holds the controls of a bound as signatures ([U24]). |
| 15 December 2026 | Section 4.3 has the promise: the types `promise<t>` and `future<t>`, `Δ promise()` with the type of what is promised taken from the written type of a payload name, `give`, `abandon` and `await take` on an exclusive borrow of a future; it says that the method form reaches `take` and that `give` and `abandon` are written as calls, where a declared control of one of the names is called, and that no trait is implemented for a type that holds a promise or a future. [U11] counts a promise among the types that hold an obligation, and [U19] has the two core forms. Section 11 lists the forms. | The second of the three parts of the sharing between tasks that the author chose on 14 December 2026 for the port of phase 8 (core, section 12). Rails writes no type argument at a call ([U20]), and `promise` has no operand to infer one from, so the written type of a name gives it, as it gives the producer of `tasks()`. |
| 16 December 2026 | Section 4.3 says that of the built-in operations `take` of a future is the one with an awaited method form, what `await p.m(ā)` is with another `m`, that `capture`, `forward` and `■ Δ` take `take` in both forms, and that generic code makes no promise of a type that names one of its type parameters while it holds and passes an end of such a link. [U12] has the awaited method form, and the table of [U19] has `await f.take()` beside `await take(~f)`. | The Rails reader of the promise (oracle, section 16.228) asked each. The grammar gave an operand and a `capture` an awaited call in the method form, and nothing said which operation it finds: `await a.m(ā)` was read as a qualified call alone, which it stays for an import. The core operation `promise⟨τ⟩` keeps its type in its name, where the resource that stands for a type parameter is not written, so the reader refuses by the written type what [W17] refuses by the kind, and with it the instance of a generic struct that does not use its parameter, which the core would take: said here so that the difference is the document's and not the reader's alone. |
| 16 December 2026 | Section 4.3 says that `promise()` is decided, by `Δ` or by `■ Δ`, and that `capture promise()` and `forward promise()` are refused. | The test of the prelude (oracle, section 16.229) passes each entry on by `forward`, and for `promise` the reader refused it: the type of what is promised is written for a name of `made`, and neither form has one. The text gave `Δ promise()` and did not say what the two other forms are. The crate refuses them in the words of the core, "`promise` is not a control [C1]", and `v2/tests/promises_rails.rs` holds both refusals. Taking the type from the contract of the control that forwards would read `forward promise()`; that is a change of [U20] and the author's. |
| 16 December 2026 | [U28] and the grammar have `await first`, and [U19] its core form; section 4.3 says that the spelling `~open(p)` and the names of the cell are the author's. | The core's `await first` (core, [E-First], [W18]) and the author's answers of 16 December 2026 (core, section 11). |
| 16 December 2026 | [U28] says that a line that continues the arms of an operand begins with the `│` before its next arm, that `next` names a `cancelled` of its producer, that the last line may open a block, that the arguments are evaluated before any operand binds a name, that `first`, `next` and `cancelled` are no reserved words, and how the plain form writes the form; its example is drawn as the formatter writes it. The grammar has `next(x)`, and section 3 the layout of the form. | Rails for `await first` (oracle, section 16.234). The example drew a line that went on under the rail `│` of the arms, which [Y7] does not have (an arm goes on on the rail of the body), and began it with the arm, which the reader cannot tell from the end of the arm before it; [U28] said that an operand names every alternative but `cancelled`, where the core's [W18] lists the `cancelled` of a producer for `next`; and [G9] gave the form no spelling. |
| 18 December 2026 | Qualified unpacking in section 4.2 and [U22] takes apart a public struct of an imported file. | The author chose to allow the same qualified name in construction and unpacking. The queue can transfer an owned sender together with its reservation ledger. |
| 18 December 2026 | [U21] includes the entry in the one-read rule and distinguishes the disk working directory from paths supplied by a caller. | Two spellings of a module through the parent directory produced two nominal types on disk. A cycle through the same parent could reread an unsaved entry from disk (oracle 16.551). |
| 22 December 2026 | Section 4.2 says where a constructor without braces is a value and that a name bound in scope hides its type; [U22] says that a bare name is never looked up in another file. | The reader asked for a move mark on such a constructor, read a field of a library's parameter as a constructor, and let a library use what the entry file declares (RS27 to RS29, oracle 16.607). |
| 22 December 2026 | [U22] says which declaration `a.m` means where a file uses one name for several kinds; [U25] says that the types in a trait's signatures are checked at the trait, and [U27] that no control of a trait takes a callable parameter. | `unit.mark` could need the wrong one of three declarations to be `pub`, and a trait that nothing implements could hold a cell or name a type that does not exist (RS29 to RS31, RS68, oracle 16.608). |
| 22 December 2026 | [U24] separates a generic type from a generic callable of the same name and refuses two of one kind; [U25] says that `self` is the implementing type in the type given for an associated type. | The later of two generic declarations replaced the earlier one without a word, a call could ask for an instance of a struct, and `type bag := tag<[self]>` was not the type that a method wrote (RS32, RS33, oracle 16.609). |
| 22 December 2026 | [U25] says that associated types may refer to each other in any order, that none depends on itself, what `type x := x` means, and how far they are expanded. | A sibling's name was looked up in the caller's file, a cycle was accepted, and a printed name could hold an unresolved argument (RS33, oracle 16.610). |
| 22 December 2026 | Section 4 keeps the names of the built-in types for the built-in types, in every file. | The author's choice of 20 December. An imported file could declare a struct `u32` (RS37, oracle 16.611). |
| 22 December 2026 | [U23] separates a variant, a callable parameter and an operation of one name. | The author's choice of 20 December for a variant and a control. A decision on the variant called the control and gave its answer (RS36, oracle 16.611). |
| 22 December 2026 | Section 4.3 writes the type of a captured result `outcome<signal>` in every case, and [U24] asks that each name in a type argument be declared. | The author's choice of 20 December. A bare `signal` could take a private outcome of the caller, and an argument that no field stores was never looked up (RS38, oracle 16.612). |
| 22 December 2026 | [U23] limits a function or control with the name of a built-in expression to its file; section 3 tells `t.trim()` from `trim(t)`. Section 4.3 says where a control `bytes` hides the view. | The author's choices of 20 December. A function `u32` of the entry file changed what a library computed (RS40, RS41, oracle 16.612). |
| 22 December 2026 | [U6] assigns the single result of an operation to a place, as a bind does. | The author's choice of 20 December. `x ← cell(7)` made a cell where the file has a control `cell` (RS42, oracle 16.613). |
| 22 December 2026 | Section 4 reserves `old`, `box` and `tasks` among the callables. | The author's choice of 20 December. A function `tasks` could be declared, and `tasks()` still made a task set (RS47, oracle 16.613). |
| 22 December 2026 | [U24] and [U25] say which types may be an argument, a receiver and an associated type, and give the limit of 1,024 implementations. | Where no field and no control used the type, nothing checked it, and nothing counted the implementations (RS39, RS44 to RS46, oracle 16.613). |
| 22 December 2026 | Section 3 has one rule for `len`, `clone`, `count` and `trim`: the method form is the built-in, a bare call the file's own. | The author's choice of 20 December (RS48, oracle 16.614). |
| 22 December 2026 | [U6] says how a decision on a `bool` finds its function; [U21] refuses an import as an argument; [U23] covers a host control with the name of a built-in expression. | A decision in a library called the entry file's function, brackets changed which contract a call had, and formatting turned an error into a call (RS49 to RS54, oracle 16.614). |
| 22 December 2026 | [U20] says which bound a method belongs to, and allows it as the right side of a bind or assignment; [U27] gives a callable parameter its name before a conversion. | With two parameters at one type the method of the first bound was called for both (RS55, RS57, RS58, oracle 16.615). |
| 22 December 2026 | [G3] says how the contract of a generic control is inferred and from which arguments an unnamed field is derived; [U24] says how nested constructors give an instance and what the instance decides; section 4.3 has `outcome<unit.signal>`. | Valid programs were refused, and a field passed on by `forward` could get another parameter as its origin (RS60 to RS62, RS65 to RS67, oracle 16.616). |
| 22 December 2026 | [U21] says which names a message gives the declarations and which file it names. | A message wrote the reader's own names, `lib2__pack`, and the resolver's errors in an imported file named the entry (RS69, RS70). |
| 22 December 2026 | Section 8 says where the warnings are printed and that an instance of a generic control gets none of [U16]. | `vn2 check` dropped them, and the workbench showed those of instances and gave others twice (RS72). |
| 22 December 2026 | [U6] says that a control comes before every built-in expression of its name in a bind and an assignment. | The author's choice of that day. For `cell`, `len`, `clone` and `count` it did, and for the conversions, `trim` and `is_scalar_boundary` it did not (RS59, oracle 16.642). |
| 22 December 2026 | Section 4.1 lets a capture write its type. | The author's choice of that day. The reader took it, the grammar did not list it, and the formatter wrote what no reader takes (RS63, oracle 16.642). |
| 22 December 2026 | Section 4.3 refuses an outcome and a control of one name with different contracts. | The author's choice of that day. A capture took the first outcome with the same fields, whatever its name (RS64, oracle 16.642). |
| 24 December 2026 | [U29] is new: a kind, `copy` or `drop`, bounds a type parameter, alone or before a trait, and a trait bounds an associated type by one. [G11], [U11], [U24], [U25] and the grammar of section 4.1 name it. | The author's choice of that day, by the [proposal](kind-bounds-proposal.md). Generic code was written for a type that cannot be copied or dropped, whatever it was used at (RS1). |
| 24 December 2026 | Section 4.3 lets generic code make a promise of a type parameter whose bound names a kind, and of an instance that has the kind `copy` or `drop` although the parameter does not. | What is promised is `copy` or `drop` ([W17]), and [U29] gives a parameter one of the two. The second was refused only since the reader could not name the type (RS1, oracle 16.664). |
| 25 December 2026 | [Y13], [U30], [U31] and [U32] are new, and `policy`, `require … satisfies` and `keeps` are in the grammar of section 4.1. Section 11 takes `protocol` back. | The author accepted the form of phase 6 that day ([proposal](behavior-proposal.md)). On paper. |
| 25 December 2026 | [Y13] says how the formatter draws a policy. [U30] says what a line for a generic control stands for and that a `pub` policy may speak of what is private to its file. [U32] leaves out a policy that is `pub`. | Questions of the reader (oracle 16.668). A library offers a policy that its own file requires of nothing. |
| 26 December 2026 | [G12] and the grammar of section 4.1 let a parameter of a named boundary be marked `~`: `boundary request(~connection: http_connection) retains connection`. | The author's choice of that day (core, [W4]). The work of a boundary could not lend what it retains exclusively, and a policy that a resource keeps asks for that. |
| 27 December 2026 | [Y14], [U33] and [U34] are new: the file that `vn2 contract` writes, and what `--check` compares. | Step 5 of the proposal ([behavior-proposal](behavior-proposal.md), section 9). On paper. |
