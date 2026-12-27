# How precisely phase 6 can analyze the forms of phase 5

Status: written 22 December 2026 for the clause of the [plan](../redesign-plan.md)
that asks each feature of phase 5 for "a statement of how precisely phase 6 can
analyze it". What stands here of the checker without policies is held by programs
(section 3). What stands here of traces follows from the
[core](core.md) and is an argument, not a measurement. Since 25 December 2026 the
core has the rules of policies (sections 6.13 and 7.9), and the oracle runs those of
section 6.13. The checker has those of section 7.9 for a policy of a control without
tasks ([oracle](oracle.md), sections 16.669 to 16.671), and since the day after
for one with tasks and for the policy of a resource. Section 7, on contracts of
behavior, was written on 27 December 2026.

[Index of the v2 design](README.md) · [Core calculus](core.md) ·
[Fact logic](facts.md)

## 1. Two questions

Phase 6 asks which traces a control has: the events of its runs in their order, and
how each run ends (core, section 6.11). An event is the completion of a host
operation, `emit`, or the release of a resource under a fault. A policy is a
regular language of such events, and a control satisfies it when no trace of the
control lies outside.

The answer can be wrong in one direction only. The analysis may keep a trace that no
run has, and then reports a violation that cannot happen. It leaves out no trace
that a run has. So "how precisely" is two questions for each form:

- **The events.** Take every decision as free: each alternative can happen
  whenever its site is reached. Is the set of traces that the analysis computes the
  set that the form then has? Where it is, the form is **exact in its events**.
- **The histories.** Decisions are not free: `i < len(v)` after `i ≥ len(v)` has one
  answer. Which histories can the facts leave out? Today's checker answers this,
  since `d.a → ⊥` is accepted exactly where the facts show that no history takes
  `d.a`. What it cannot leave out phase 6 follows.

## 2. The forms

| Form | Events | Histories that the facts leave out | What stays open |
| --- | --- | --- | --- |
| Numbers | None | Linear arithmetic, limits, conversions, sums and differences that wrap or saturate, results of checked arithmetic | Products of two unknowns beyond the bounds of their types, wrapping and saturating products, floats but for the same question asked twice |
| Functions | None | All that their bodies say, which are read in their place | Nothing |
| Loops | Exact | What the iteration that left knew, and the invariant | The number of rounds, and what is true of every round |
| Calls and recursion | Exact (section 4) | What the contract says, and equal answers of a pure control to equal arguments | What only the body of the callee shows |
| Closures | None | A lambda's body, read where the contract mentions the parameter, and the same question asked twice | What a control given for a parameter does, unless a contract says it |
| Boxes | None | All that is known of the value inside | Nothing of their own |
| Views and iteration | Those of the loop that a walk is | The length of a slice, the position and the element of a walk | That the elements of a slice are those of its vector, and the number of rounds |
| Decisions that give a value, conditionals, selects | Those of the operation decided | As for the decision or the test they stand for | Nothing of their own |
| Equality of data | None | Equal values have equal parts, and the reverse for structs and variants | Vectors cannot be compared |
| `swap`, `slide` and the other collection operations | None | Lengths, and which alternative the indices select | Where an element is afterwards |
| Text | None but `emit` | The length and the boundaries of a literal, the length of a slice and of a byte view | What a part of a text or a joined text says |
| Cells | None | What was written since the opening | The contents at each opening |
| Promises and futures | None | Nothing | Which alternative `give` and `take` select, and the value taken |
| `await first` | One operation's, and none of the others | What the contract of the operation that won says | Which operation wins |
| Generic code | As at each instance | What the contract says, once for all types | That a payload is the argument it came from |

"None" is a strong statement. A form with no event can be taken out of a control
without changing what its traces can be, once its decisions are taken as free. So
the forms that compute (numbers, functions, closures, boxes, equality, collections
and text) add no state to an automaton, and they matter to phase 6 only through the
histories.

## 3. What the programs hold

`v2/tests/precision/known.rails` has a control for each thing in the third column,
with an arm `→ ⊥` that the checker accepts. `v2/tests/precision/lost.rails` has one
for each thing in the fourth, with an arm that no run reaches and that the checker
refuses to leave out. `v2/tests/analysis_precision.rs` runs both files in the two
semantics, asks the checker about each control, and reads the lists below. If the
fact logic learns one of the lost facts, or forgets a known one, that test fails and
this page has to change.

| Form | Known | Lost |
| --- | --- | --- |
| Numbers | `limited`, `widened`, `saturated`, `wrapped`, `summed`, `cannot_pass_the_type`, `compared_twice`, `truncated_twice` | `product_of_two`, `wrapped_product`, `chain_of_floats`, `value_of_a_float` |
| Functions | `halved` | |
| Loops | `leaves_at`, `finds`, `adds_with_an_invariant` | `adds_without_an_invariant`, `finds_nothing` |
| Calls and recursion | `calls_with_a_condition` | `calls_without_a_condition`, `recurses_without_a_condition` |
| Closures | `reads_a_lambda`, `asks_twice` | `gives_a_control` |
| Boxes | `boxed`, `same_shape` | |
| Views and iteration | `slice_length`, `walks`, `walks_a_range` | `element_of_a_slice`, `rounds_of_a_walk` |
| Decisions that give a value | `chooses_the_least`, `bound_by_an_arm` | |
| Equality of data | `equal_pairs`, `equal_parts` | |
| Collections | `writes_an_element`, `slides`, `looks_twice` | `exchanged`, `pushed`, `inserted` |
| Text | `literal`, `bytes_of` | `part_of_a_literal`, `joined`, `bytes_of_a_text` |
| Cells | `one_opening` | `two_openings` |
| Promises and futures | | `the_future_is_here`, `the_promise_is_kept`, `what_was_given` |
| `await first` | `waits_for_the_first` | |
| Generic code | `instance` | `routed_value` |

Most of what is lost can be given back by the program, in the ways of section 11 of
the [fact logic](facts.md): an invariant, a condition on an outcome, a decision. The
first loop of each column is the same loop with and without its invariant.

## 4. Loops, calls and recursion

**A body** is a straight line of guarded statements, so its histories are a Boolean
formula over its decisions ([K1] to [K4]) and it has finitely many traces between
its loops and calls.

**A loop** goes round or leaves. Its traces are those of the rounds that go on,
repeated, and then those of a round that leaves: a regular language, exact in its
events. A round knows the invariant and what the body does not change, and nothing
of the rounds before it. "As many closes as opens" is no regular policy, and a loop
that needs it can only be over-approximated.

**A call** of a control that is not recursive has the traces of its body in its
place, one language for each alternative it completes with. Theorem 4 of the core
puts the body there for a control that is not `async`, and the facts of the body
come with it, so a history that the contract leaves open can be closed at the price
of a larger body. `calls_without_a_condition` is such a case.

**A recursive control** has in general no regular language: a control that opens a
group, calls itself and closes the group has the traces of balanced brackets. Its
answer to one policy is exact in its events all the same. For a policy with finitely
many states, let the summary of a control be the set of triples (state before,
alternative, state after) that its traces allow. There are finitely many triples,
and the least summaries that satisfy the bodies are found by adding triples until
none is new. That is why the plan says summaries for recursion. Two things do not
follow. Whether two recursive controls have the same traces is not decidable in
general, so the equivalence of refactorings is for controls without recursion. And
a summary carries no facts from one level to the next: what a level knows of the
others is the contract.

**A closure** adds nothing to this. A lambda is an expression, and a control given
for a parameter is pure ([W14]), so neither has an event, and a program has finitely
many instances (core, section 4.3).

## 5. Tasks

The order in which tasks have their turns is the host's choice, so the traces of a
task set are interleavings of the traces of its members, cut at each `await`. The
plan does not enumerate them. It follows one resource at a time, whose events form
one sequence. The forms of phase 5 keep that possible, with these limits.

- **A resource in a cell** is used by one task at a time, within an opening, and no
  opening lasts across an `await`. So its events are one sequence still. A task that
  opens the cell again does not know in which state of its protocol the resource is.
  The analysis has to take every state that some opening of a cell of that type
  leaves, or the program decides the state at the opening, as `one_opening` and
  `two_openings` show for a number.
- **A resource cannot be promised.** What a promise carries has the kind `copy` or
  `drop` ([W17]), so no obligation passes from one task to another that way, and a
  protocol needs no rule for it.
- **Every alternative of `give` and `take` is followed.** The logic has no term for
  a link. A program in which each promise is kept still has the histories
  `abandoned` and `gone`.
- **A run can come to rest.** Where tasks wait for promises or for one another, the
  end `deadlocked` ([E-Rest]) is among those that the analysis keeps. No check of
  phase 6 as planned excludes it.
- **`await first`** has the events of the operation that won. An operation that is
  withdrawn has none ([E-First]), so the form is a decision among its operands, and
  no trace shows that the others were started.

## 6. What this asks of phase 6

Nothing in phase 5 makes a control impossible to analyze. Three things are worth
deciding there, with measurements:

1. Whether a body is put in the place of a call to close the histories that a
   contract leaves open, and up to which size (proposals 1A and 1B of the
   [comparison with Rattle](rattle-proposals.md) are about the same question).
2. Whether the state of a protocol belongs to the type of a cell, so that an
   opening knows it. (Decided on 25 December 2026: it does not. What a cell or
   another store holds is in any state in which the program stores one: core,
   [PL7].)
3. Whether a program can state that a task set never comes to rest.

## 7. What a contract of behavior says

A behavior (core, [W22]) is a machine that lists what one thread may do. The tool
writes the smallest one with the traces that the analysis keeps (section 1), so a
contract is as precise as these.

**Exact in its events** is the behavior of a control that is not recursive, in the
sense of section 1, where every decision is free. The traces of its thread are a
regular language (section 4), and a regular language has one smallest
deterministic machine. Two programs with the same traces have the same machine, however
their code is cut into controls. The names of the states depend on the machine
alone too ([U33] of the [surface](surface.md)).

**A recursive control** has a larger machine. A machine cannot count the calls that are
open, so each end of the control goes on after each of its calls. The contract
then allows an order that no run has, and says that it is so.

**Histories that cannot happen** are left out where the checker can exclude them.
An alternative whose arm is `→ ⊥` is not in the contract, as far as the facts show
it at the decision itself. What only a later statement would exclude is listed.

**Tasks.** Each behavior is of one thread. Together they bound the order of all
events under a control `f`, if every control that is spawned under it has one: an event
of a member `g` lies after the `spawn g` of its owner and before the `next g` that
collects it, and the members follow the machine of `g`, each for itself. Whatever order the host
gives the turns, the events of a run are such a mixture. So a change of the order between two
tasks shows where it comes from the program, as a `spawn`, a `cancel` or a `next` that has
moved. A change that comes from values does not show: who waits for whose promise, and what
a cell says.

**Not in a contract** are the arguments of an operation, the values in a payload, how often a
loop goes round, and whether the control ends at all. A fault, a stop and `terminate`
are asked nothing. The signature says whether a control faults. That a program begins to end itself with
`terminate` shows only as far as something that comes before or after it changes.
