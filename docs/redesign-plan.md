# Villanelle redesign plan

Status: **accepted** by the author on 19 November 2026: the surface syntax
(section 5.5, Rails) and all eight decisions in section 3, as recommended. Written
by Claude Code at the author's request. Nothing of v2 is implemented. Syntax
outside section 5.5 is illustrative, predates Rails and uses `text` fences so the
manual checks ignore it. "v1" means the language and compiler at 0.306; "v2" means
the redesign.

The plan follows from the [vision](path-language-vision.md), the
[semantic foundation](semantic-foundation.md) and a review of 0.306 that included
hands-on probes of the compiler. It revisits several accepted decisions on purpose;
section 3 lists them.

## 1. Diagnosis

The review found nine weak points. They come from four root causes. Removing the
causes removes the symptoms together, which is why the plan is ordered by cause
and not by symptom.

| Root cause | Evidence in 0.306 | Symptoms it produces |
| --- | --- | --- |
| **A. Path facts have no meaning.** A fact records which alternative was taken, never what that implies about data. | Deciding the same boolean twice yields four histories. `checked_div(count, 2)` needs a `zero_divisor` arm. `ordered_search.bound` has six arms that cannot occur, each given an invented exit. | Filler dispositions that readers cannot tell from policy; false alarms in every analysis; protocol models that forget all data |
| **B. The type and ownership core grew case by case.** | Runtime values carry their type names as strings. Borrow validity is re-checked at run time through five forms of `ReferenceEvidence`; 104 of 147 files in `src/native` handle it. The async chapter admits borrowed captures one shape at a time, in about 18 sections. References fill 35% of the manual, yet stored references appear in 1 of 39 source files under `applications`, `library` and `examples`. | Code 7× to 648× slower than Rust on the project's kernels; a manual nobody can hold in their head; soundness argued by tests; a restriction at every boundary |
| **C. The surface is the intermediate representation.** | Addition is a two-arm decision. Loops are tail-only blocks. There are no general expressions, no recursion, no nested loops, no closures and one integer type. | Ceremony; low expressiveness; label count that grows with arithmetic |
| **D. The hypothesis is untested at scale.** | About 8,000 lines of Villanelle exist, against 113,000 lines of compiler and 70,000 of tests. The largest program is about 700 lines. | Unknown readability; design choices made without data |

One further finding, made while preparing this plan, is a gap in the central
guarantee:

> A flat delta routes omitted alternatives to same-named paths, and a later
> `[entry]:` statement disposes all of them. A callee can therefore gain an
> outcome while its caller still compiles. This was verified on 0.306. A bare
> `forward` has the same property when the new label already exists in the
> caller's contract. The guarantee "a new outcome cannot pass unnoticed" holds
> today only for exhaustive adapters and for callers that name every disposition.

## 2. Principles for v2

1. **One small core, specified before it is built.** The surface language
   elaborates into a core calculus with a written semantics. The manual defers to
   that specification.
2. **Facts are propositions.** A path fact is either an event (an effectful
   operation completed with this alternative) or a logical statement about values.
   One engine checks coverage, availability, ownership and feasibility.
3. **Checked means erased.** What the checker proves, generated code does not
   re-check. The dynamic runtime of v1 survives as the test oracle, not as the
   production path.
4. **Every proof leaves a certificate.** Solvers and analyses are untrusted
   producers; a small independent kernel validates what they claim. This extends
   the expansion-certificate pattern that already works.
5. **No hidden control flow, no anonymous absorption.** Closed outcomes, no
   exceptions, no wildcard. Anything that covers several alternatives at once
   does so through a named, closed group.
6. **Programs before compiler.** Each design step is validated by rewriting real
   programs in the proposed form before any compiler work starts.

What stays unchanged: deltas and named outcomes, path selectors with symbolic
coverage, must-complete resources, the fault and contingency model, structured
tasks with cancellation as an outcome, certified expansion, the CLI, language
server, packaging, CI and the embedded LLVM toolchain.

## 3. Decisions for the author

**All eight recommendations were accepted on 19 November 2026.** D4 was settled
by adopting Rails (section 5.5), where structure is drawn. The alternatives stay
listed as the record of what was declined and what it would have cost.

| # | Fork | Recommendation | Alternative and its cost |
| --- | --- | --- | --- |
| D1 | Reference model | **Second-class borrows and views** (section 5.3). Drops origin groups and stored references in ordinary data. | Keep stored references and re-found them on compositional origin types in the style of Polonius. More expressive; multiplies the cost of the soundness proof, refinement checking and resource protocols. |
| D2 | Feasibility | **Logical facts in linear integer arithmetic, with proven `impossible` arms** (5.2). | Constants and repeated decisions only, with no solver. Cheap, but binary search and every indexed loop keep their filler arms. |
| D3 | Acknowledgement | **Every alternative is named at its decision or covered by a named group** (5.4). Closes the gap in section 1. | Keep identity routing of unnamed alternatives and rely on contract-diff tooling to show absorbed outcomes. |
| D4 | Label extent | **Indentation is normative**: a label governs its line and the block indented under it. Labels stay unbraced. | Keep the current rule and make misleading indentation a compile error. |
| D5 | Build strategy | **New core beside v1 in this repository**, built as vertical slices; v1 remains buildable and becomes the oracle. Parser shell, formatter, language server, CLI, packaging and CI are kept. | Evolve v1 in place. Lower risk per step, but the stringly typed IR and runtime evidence are woven through the checker and all of `src/native`. |
| D6 | Assurance | **Differential fuzzing against the oracle from the first slice; mechanize the core in Lean 4 in stages.** | Fuzzing and certificates only. Reasonable if D1 goes to the alternative, where mechanization becomes a research project. |
| D7 | Solver | **A built-in decision procedure that emits certificates**, with an external SMT solver used only in CI to cross-check it. Keeps the single-binary rule and makes results reproducible. | Embed an SMT solver. Faster to start; adds a large dependency and heuristic behavior. |
| D8 | Compatibility | **v2 drops the Path and Tellur legacy forms and ships a migrator from current v1 syntax.** | Carry all legacy spellings into v2. |

Accepted decisions this plan reopens: precise origin groups (26 October);
"checked arithmetic is outcome-producing, not hidden inside `+`"; dynamic values
first with typed lowering later; identity routing of omitted arms; JSON manifests
as the home of primitive contracts.

## 4. Order of work

Phases 2 to 4 are built as **vertical slices**: scalars and decisions first, then
data, then borrows, then tasks. Each slice passes specification, oracle, checker,
backend and differential fuzzing before the next begins.

| Phase | Removes | Relative size |
| --- | --- | --- |
| 0. Close out v1 | Loose ends | Small |
| 1. Design on paper | Root causes A, B, C at the level of design; first evidence for D | Medium |
| 2. Oracle and harness | Soundness by anecdote | Medium |
| 3. Checker | Filler arms, the accountability gap, case-by-case typing | Very large |
| 4. Typed backend | The performance limit | Very large |
| 5. Language breadth | Numeric types, nesting, recursion, closures, recursive data | Large |
| 6. Algebra at compile time | Explicit-state, synchronous-only, data-blind analysis | Large |
| 7. Editor and migration | Readability at scale, ceremony in existing code | Medium |
| 8. Evidence | The untested hypothesis | Medium, continuous |

### Phase 0. Close out v1

- Review and commit the collections 0.1.0 slice that sits uncommitted in the
  working tree, so `main` is clean. Its performance table becomes the v1 baseline.
- Diagnose the Windows parity failures since `2fe0b08`, or record Windows as
  unqualified at 0.306.
- Freeze v1: no further performance passes, library modules or target work. Those
  goals move to phases 4 and 5.
- Replace the Yip arc with the v2 phases once this plan is accepted.

Exit: `main` clean and pushed; v1 tagged; roadmap replaced.

State on 19 November 2026:

- The collections slice is committed (`ccf5141`) after requalification: 28
  adoption cases on LLVM and generated Rust, 3 manual tests.
- The Windows failures were a fault in two tests, not in the compiler. The tests
  derive programs by replacing anchors that contain a line break in embedded
  sources, and a Windows checkout delivered those sources with CRLF. Converting
  the sources to CRLF on macOS reproduces both failures exactly. Every `.vn` file
  is now pinned to LF (`019d012`), and the Windows workflow passed on that
  commit.
- v1 is frozen from this point. Corrections stay possible, because v1 is the
  oracle in phase 2.
- The roadmap records are replaced by the phases of this plan.
- v1 is tagged `v1-final` at `019d012`. Phase 0 is complete.

### Phase 1. Design on paper

No compiler code. The documents are in [`docs/v2/`](v2/README.md). Deliverables:

1. **Core specification** (section 5.1), including an instrumented small-step
   semantics that gets stuck on every violation the checker is meant to exclude.
2. **Fact logic** (5.2), **reference model** (5.3) and **surface** (5.4) as
   normative text with worked examples.
3. **The corpus on paper.** Rewrite by hand, in v2: the settings application, the
   eight collection modules, and three new programs chosen to stress the design
   (a retrying network client, a recursive-descent parser, a small interpreter
   over a tree). Record lines, labels, filler arms and annotations for both
   versions.
4. **A first reading and repair test.** Give the v1 and v2 versions of the same
   programs to people and to agents: find the origin of an outcome, add a new
   outcome to a callee and repair the callers, find a seeded omission.

Exit: the author accepts the specification; the rewritten library has no filler
arm; the paper corpus shows no construct that v2 cannot express without a
workaround; the reading test does not favor v1.

State on 20 November 2026:

- The author accepted the specification, with the recommendation of every
  question the documents raised (Q1 to Q19). Phase 1 is complete.
- The rewritten library has no filler arm, in 231 lines against 476.
- Three of the thirteen limits that the corpus left open are workarounds that
  phase 5 is meant to remove: consuming a vector element by element, receiving
  a single result through a decision, and disposing of an empty vector. The
  author accepted with these named, so the third condition is not met to the
  letter.
- The reading test, 24 runs with agents, showed no difference between the
  versions on reading. The repair needs 8 edits in v2 against 14. People have
  not taken the test.
- The repairs to the task rules that the combined review led to have not been
  reviewed again. They get a second review before the task slice.

### Phase 2. Oracle and harness

- **Oracle.** A reference interpreter that implements the instrumented semantics
  directly. It tracks ownership, loans, obligations and facts dynamically and
  traps on any violation. Where v1 semantics are unchanged, v1's interpreter and
  runtime are the starting point.
- **Program generator.** Produces random well-typed core programs, biased toward
  borrows, resources, nested decisions and loops.
- **Differential harness.** Oracle against compiled code, original against
  expanded, optimized against unoptimized, on the same inputs and scripts.
- **Checker mutation tests.** Seed defects into valid programs (remove a
  disposition, leak a resource, reorder a cleanup, use a value after its move)
  and require the checker to reject each.
- **Conformance suite** regenerated from specification clauses, so every rule has
  an accepting and a rejecting test.

Exit: the oracle runs the whole paper corpus; the generator reaches every core
construct of the current slice.

### Phase 3. Checker

- A typed, interned intermediate representation. Types are never strings.
- Coverage and availability on the existing BDD engine, which already scales (48
  independent decisions check instantly).
- Ownership under the chosen reference model: usage kinds, moves, loans, one
  origin set per borrowed value, scoped task captures as a single rule.
- Effects: inferred for private controls, declared for public ones.
- Fact logic: logical facts, outcome conditions, `where` clauses, `impossible`,
  the decision procedure and its certificate kernel.
- The acknowledgement rule and outcome groups.
- Diagnostics keep the named-history witness and add concrete values when a
  history is feasible.

Exit: the rewritten library checks with zero filler arms; no generated well-typed
program traps in the oracle across a long fuzzing campaign; mutation tests are
rejected at a rate the author sets in advance (proposed: 95% or better, with every
survivor explained). The author set it on 2 December 2026: every mutant for which
a run of the oracle is stuck is rejected, without exception, on the standing
campaigns and on the programs written for each kind of mutation; and 100 accepted
mutants of each slice, drawn at random, are each explained as still valid, as
equivalent, or as a gap of the checker, which becomes a finding. On the same
day the author accepted seeds 1 to 10,000 of each slice (`vn2 fuzz --slice N
--seed 1 --count 10000`) as the long fuzzing campaign.

### Phase 4. Typed backend

- Monomorphized generics and static layouts: structs and variants as native
  aggregates, strings and vectors as pointer, length and capacity.
- Borrows are pointers. Origins and loans are erased.
- Facts are SSA bits. They double as drop flags, so destruction is placed
  statically from the availability analysis.
- Outcomes return as a tag with payload in registers or a caller slot; inlining
  removes most of them.
- Alternatives proven impossible generate no code. Proven bounds and overflow
  facts remove the corresponding checks, which safe Rust keeps unless its
  optimizer happens to eliminate them.
- Two build profiles: **release**, with no fuel, event recording or scripting,
  and **instrumented**, which is the oracle.
- Async keeps frontend state machines, with typed frames.
- Host adapters get a typed C ABI generated from `extern` declarations.
- The generated-Rust backend and the dynamic runtime leave the release path.

Exit: compiled code agrees with the oracle on the corpus and on generated
programs; every kernel under `experiments/` is within 1.2× of optimized Rust for
time, allocations and peak memory, measured as `AGENTS.md` prescribes. On
2 December 2026 the author chose, for `sequence_storage`, that the kernel meets
the exit by the rotation that splits with `split_off` and joins with `append`,
as Rust's baseline does, and that the corpus library keeps its rotation by
`take` as written; the library's shape is measured beside it, and its gap to the
same algorithm written in Rust stays recorded as a gap of the compiler. On
3 December 2026 the author chose that a kernel meets the exit when its compiled
code is within 1.2× of the same algorithm and representation written in Rust:
the gaps of `stable_ordering` to `sort_by_key` and of the insertions of
`ordered_maps` to `BTreeMap` stay recorded as gaps of the algorithm and the
representation, for the rewrite of the library in phase 5, and a gap of the
compiler's own making, such as the layout of the loop in `owned_fold` was
until 3 December 2026 (review, RB6), is still the compiler's to close.

### Phase 5. Language breadth

Each feature lands with its core rule, oracle semantics, and a statement of how
precisely phase 6 can analyze it ([the statements](v2/analysis.md), since
22 December 2026).

- **Numbers.** Signed and unsigned integers of 8 to 64 bits, floats, explicit
  conversions. Infix operators carry proof obligations (5.2); `+%` wraps and `+|`
  saturates.
- **Functions.** `function` declares a total, effect-free, single-result
  computation usable in expressions and in `where` and `when` clauses.
- **Loops as decisions.** A loop is a local recursive control that completes with
  its own outcomes through `leave`; the enclosing body continues on those paths.
  Nested loops follow. A tail loop is the case with no local outcomes.
- **Recursion**, with explicit contracts. Recursive calls are opaque to
  expansion; analysis uses summaries.
- **Closures** as anonymous trait implementations. Non-escaping closures capture
  by borrow; escaping closures capture by move.
- **Recursive data** through owned `box<t>`.
- **Views and iteration.** Built-in `slice<t>` and text views, an iterator trait,
  and `for` as sugar over it.
- **Value-position decisions**: `delta` as an expression when every arm yields a
  value of one type.

Exit: the collection library is rewritten idiomatically, its stable sort
within 1.2× of the same algorithm written in Rust, with the gap to Rust's own
sort recorded; the phase 8 application compiles. The author accepted this exit
on 24 December 2026 ([review](v2/review.md), section 12).

On 3 December 2026 the author let this phase begin with the forms that the
corpus programs of the parser and the interpreter use: recursion, `box<τ>`,
equality on variants and structs, and the limits of a type (corpus limit O13).
The exit of phase 2 (the oracle runs the whole paper corpus) and the corpus part
of the exit of phase 4 wait for them. Each goes through the specification, the
oracle, the checker and the backend in the order of the slices; the rest of the
phase follows.

On 7 December 2026 the author chose, from the measurements of
`experiments/collections_review` (the review the author asked for on 5
December, before any collection representation or algorithm is chosen):

- the library's stable sort is powersort: natural runs, each shorter than 32
  extended by insertion, merged in the order of Munro and Wild's powersort,
  with one buffer of half the length;
- the exit asks that sort to be within 1.2× of the same algorithm written in
  Rust, as phase 4 asked of its kernels, and keeps the gap to Rust's own sort
  recorded. Before, it asked for "stable merge sort in about 40 lines". The
  merge of that length does no run detection and took 7 to 53 times Rust's
  time on sorted, reversed and equal input;
- before the representation of the built-in map is chosen, a counted B+tree
  is measured on the same workloads. Its leaves are sorted arrays, so a map
  of one leaf is the array of today, and its inner nodes hold counts for
  `entry_at`. Today's sorted array won scans, `pop_first`, `entry_at` and
  memory, and lost random inserts, removes and churn to a B-tree (13 to 52
  times at 32,768 entries);
- if the map's representation changes, C hosts get accessor functions and
  the layout becomes private to compiled code;
- sequences stay flat vectors.

On 11 December 2026 the author chose a checked indexed swap available
to ordinary programs through an exclusive vector borrow. Two in-bounds
indices, including an equal pair, select `swapped`. An invalid index
selects `out_of_bounds` and preserves the whole vector. The stable
sort will use a library-private guarded merge. It borrows the one
half-size workspace to move the shorter adjacent run. Its guard must
account for every owning element through comparison and cleanup. Equal
keys come from the left run when merging forward and from the right
when filling backwards.

The comparison used records owning separate strings. For two
interleaved runs totaling 2,048 records of 32 bytes, the guarded Rust
prototype took 2,575 ns, buffered rotations 10,725 ns, swap-only
rotations 12,338 ns, and swaps following a compact permutation plan
12,511 ns. The guarded version touched 32,768 bytes of workspace, the
compact plan 768 bytes. All four prototypes preserved identities and
drop counts across 17,546 injected comparison failures. These are merge
measurements. The complete public Villanelle sort has since been timed
against both Rust implementations. It met the 1.2× same-algorithm goal
on 53 of 108 workloads, with a 1.161× geometric mean and a 1.473×
worst case. Against Rust's standard sort the geometric mean was
1.248× and the worst case 5.389×. The half-size workspace, movement
and allocation counts matched same-algorithm Rust on all 132 counted
inputs. The timing exit remains open (oracle section 16.96). The
[experiment](https://github.com/apology-is-policy/villanelle/tree/2d22bc3611d5e3281f3412262ae84844b264b264/experiments/collections_review/owned_move_probe)
gives the programs, compiler flags, raw samples and matched C ABI runs.
A compiler experiment on 11 December copied a comparator's Boolean
setting before the first eligible helper call. The public sort still took
its comparator from its caller. Across 108 inputs, three compiler/CPU
pairs and two link orders, the ordinary compiler met the 1.2× threshold
on 560 of 648 measurements against the original Rust Powersort. The early
copy met it on 646 and the later copy on 628. With the direction-specific
Rust scan as the denominator, the counts were 431, 604 and 493. Against
Rust's standard stable sort they were 390, 400 and 399. Replaying the two
misses with call order and code placement controlled on the original EPYC
9V74 brought both within 1.2× of the original Rust scan. The largest ratio
against the direction-specific scan in this replay was 1.203924. The
ordinary compiler remains the default. The speed exit is open.

A second study compared moving each displaced block once with the
published insertion by swaps. On two EPYC 9V74 samples the plain block
reduced the duplicate workload's time by 10–17% and the random workload's
by 11–16% against the original Villanelle implementation. Selecting the
comparison direction after the first move was needed reduced those times
further. On the full 108 workloads, two x86-64 hosts and one Arm host ran
each case in two link orders. The directed candidate exceeded 1.2× its
matched Rust in 8 of 648 combinations, with a worst case of 1.230× for
4,096 random descending records. The original source exceeded 1.2× its
own matched Rust in 17 combinations in the same run. The five residual reverse-input cases made zero calls to
insertion in each of the three variants. The random descending case made
3,781 calls. [Insertion counts](https://github.com/apology-is-policy/villanelle/actions/runs/48837336328).
Retain the current
algorithm and workspace while the remaining cases are investigated.
[Counted movement and comparator traces](https://github.com/apology-is-policy/villanelle/tree/fa5c2a2605145116f7ea78437d93db11bc1ea72d/experiments/collections_review/powersort_native/insertion_movement)
and [complete workload results](https://github.com/apology-is-policy/villanelle/tree/8e1d71be182b0940afd1297a890bd8d038a237cc/experiments/collections_review/powersort_native/insertion_workloads).

The workload explains part of the gap to the standard sort. At 4,096
duplicate-heavy rows descending, both Powersorts used 61,055 comparisons
and requested 65,728 bytes. Rust's standard sort used 20,906 comparisons
and requested 131,072 bytes. At 32,768 mixed-run rows ascending, Powersort
used 345,243 comparisons and requested 524,736 bytes. Rust's standard sort
used 508,422 comparisons and requested 1,048,576 bytes. The study records
the timings, owner identities and all ten Powersort counters. [Measured
work and full timing matrix](https://github.com/apology-is-policy/villanelle/blob/ab5911988ae3cd9bc0e70a71b690e81b10d2e111/experiments/collections_review/powersort_native/comparator_rule/compiler/placement/README.md)
and [controlled replay on the original processor](https://github.com/apology-is-policy/villanelle/tree/161eda20632e94868d2f13df8b5f883511b877c4/experiments/collections_review/powersort_native/placement_balance/x86/9v74).

The merge schedule follows [Munro and Wild](https://doi.org/10.4230/LIPIcs.ESA.2018.63).
A published implementation of the shorter-run cleanup is
[Rust's merge guard](https://github.com/rust-lang/rust/blob/1.85.0/library/core/src/slice/sort/stable/merge.rs).

On 14 December 2026 the author chose how the stable sort inserts. The
library extends a short run by adjacent swaps. Against the same algorithm
in Rust, 17 of the 648 measured combinations of workload, host and link
order took more than 1.2× its time, the worst 1.55× at 32,768 rows with
short runs on an EPYC 9V74
(`experiments/collections_review/powersort_native/insertion_workloads`,
whose raw timings give every figure of this paragraph). Two native bodies
made by hand were measured beside it. The first finds the position and then
shifts the displaced rows once. It took 0.94 of the published sort's time in
the geometric mean, and against Rust with the same shift, which takes 0.89
of the Rust with swaps, it missed 1.2× in 170 of the 648. The second also
chooses the direction of the comparison once for each insertion scan, which
is a specialization of compiled code and nothing the library can write. It
took 0.86 of the published sort's time and missed in 8, the worst 1.23×.
So the shift makes a sort faster, and the exit harder to meet until
compiled code reads the comparator as the second body does. Rails could not
write the shift. The choice, which the author kept when the two bodies were
told apart:

- a checked block move, an operation of the prelude beside the checked
  swap and as available to ordinary programs: it moves one element of a
  vector to another index and shifts the elements between by one. It is a
  permutation of the vector, so it needs no guard, and an ordinary program
  gets an ordered insert with it;
- the stable sort inserts with it;
- the library as written is measured against Rust with the same shift
  before the exit of the sort is judged, and how compiled code reads the
  comparator is the compiler's work toward that exit.

The alternatives were the same move private to the library, as the guarded
merge is, and insertion by swaps with the misses recorded.

The comparator was the compiler's work, as the last point says. Since
14 December compiled code marks a borrowed struct, so that the scan of an
insertion reads the comparator once, and 10 of 1,296 ratios were over 1.2×
(oracle section 16.212). Since 22 December the merge says the same of its
comparator (review finding RB36), and none is, on six hosted machines with
AMD and Arm processors; the worst is 1.196×
(`experiments/collections_review/powersort_native/merge_rule`). On Intel
processors, timed the same day, the place of the code in the program decided. With
every loop at a multiple of 32 bytes, 4 of 864 ratios are over 1.2× at the slowest
of the four places a function can have, on eight x86-64 machines, all on two EPYC
7763; the worst is 1.271×
(`experiments/collections_review/powersort_native/placement`). The compiler asks
for that place on x86-64 since then (RB37); on Arm the alignment costs more than it
gives. Clang 18 reads the wish; with Clang 15 a program
needs `-falign-loops=32`.

The counted B+tree was measured the same day (`experiments/collections_review`,
"The counted B+tree"). At 4,096 and 32,768 entries it took 0.70 to 0.81 times
`BTreeMap`'s time on random updates of u32 keys and 1.04 to 1.27 times for
string keys, 3 to 43 times less than the sorted array. Its scans took 1.1 to
2.8 times the array's time, and `entry_at` 15 to 29 ns. The author chose to
adopt it for `k ⇀ v` once the Numbers of this phase are in the crate:

- leaves of 64 entries;
- the search within a node chosen per key type and measured again in the
  crate;
- `pop_first` keeps the array's O(1) tail;
- C hosts get accessor functions.

The scans of that measurement walked the tree natively, which no Villanelle
program can do: the core reads a map in order only by `entry_at` at each
position, and on the tree every position descends from the root, 9 to 55 ns
a step at 512 to 32,768 entries against 0.5 to 1 ns on the array
(`experiments/collections_review`, "Walks by position", 8 December 2026).
On 8 December 2026 the author chose a finger: the root of a tree keeps the
leaf that `entry_at` reached last and the position of its first entry, and
forgets it at every change, so that the next position reads that leaf. In
the prototype a walk then takes 1.0 to 2.9 ns a step and a random
`entry_at` no more than before. The finger is a write behind the shared
borrow that `entry_at` takes; no program observes it, and it holds while
the tasks of a run share one thread. A map of one leaf has none. The first
of the two steps of the design (`experiments/collections_review`, "How the
crate will hold it"), trees in the native harness with leaves and nodes of
four, is in the crate since 8 December 2026 (oracle section 16.45); of
the second, the C accessors are in the crate since 9 December 2026 (oracle
section 16.46), and trees in programs and the C interface with leaves of 64
and inner nodes of 32 since the same day (oracle section 16.47). The search
within a node was measured in the crate first (`experiments/ordered_maps`,
"The counted B+tree in compiled code"): searched from the first key rather
than by halves, an insert took 0.63 to 0.83 times as long at 512 to 32,768
entries with u32 keys and 0.68 to 0.99 times with string keys, a lookup 0.77
to 0.93 times at 4,096 and 32,768 entries and 1.21 and 1.09 times at 512. On
9 December 2026 the author chose to search every leaf and inner node from
its first key, for every type of key.

The integer conversions, spelled `u64(x)` by the author's choice of 7
December 2026, and the operators `+% -% *%` and `+| -| *|` are in the crate
since that day. For the floats of Numbers, which neither v1 nor the core had,
the author chose the same day:

- `f32` and `f64` are IEEE 754 binary32 and binary64, rounded to nearest
  with ties to even. NaN and the infinities are values, and `+`, `-`, `×`
  and `÷` on floats are total and carry no obligation. Compiled code
  computes exactly as IEEE says (no reassociation or contraction), so the
  oracle and compiled code agree bit for bit;
- `=`, `<` and the other comparisons of floats are IEEE's: NaN is equal to
  nothing, itself included, and `-0.0 = 0.0`. A type that holds a float is
  not compared as a whole and is not the key of a map, as Rust's `Eq` and
  `Ord` exclude it, and a built-in `total_order(a, b)` orders floats for
  sorting;
- the fact logic knows nothing of a float but that a pure decision on the
  same values gives the same answer. A float operation has no obligation
  to prove, so nothing is lost;
- a float becomes an integer only by a decision, `Δ i64(x)`: one
  alternative gives `x` truncated toward zero, the other takes NaN, the
  infinities and the values out of range, as checked arithmetic hides no
  failure. `i64(x)` of a float as an expression is refused. An integer
  becomes a float, and an `f64` an `f32`, rounded to nearest, and is
  never stuck.

Value-position decisions come next, then closures, then views and iteration.
For value-position decisions (corpus limits O2 and O3) the author chose on 9
December 2026:

- a conditional expression `? c → a │ b`, pure, in functions, formulas and
  control bodies, whose branches carry their obligations only under their
  condition, so that a function can branch;
- a decision whose arms give values, `x := Δ ω(ā)` with `├ a {p} → e`,
  only on the right of a bind or an assignment. It elaborates to the decision
  and one guarded bind for each arm, so the core does not change, and an arm
  may end with `■`, `□`, `↑` or `⊥` instead;
- `x := ω(ā)` binds the one field of the one alternative of an operation
  that has exactly that, and stops compiling when the operation gains an
  alternative or a field;
- the value of an arm is one expression after `→`; an arm that needs
  statements first is an ordinary decision with paths.

For closures the author chose on 9 December 2026:

- non-escaping closures only in this step. A callable type is the type of a
  parameter, `accepts: &item → bool`, and nothing else. Its argument is a
  named function, or a lambda `value ↦ value ≥ limit` that holds what it
  reads by shared borrow for the length of the call. Each call makes a
  closed instance, as generics do: compiled code calls directly and has no
  closure values. A closure is never bound to a name, stored, returned or
  spawned; escaping closures, which capture by move, wait until a program
  needs them;
- a parameter may have a control type with outcomes, as the reference
  program `try_first` writes it: `test: (&item) ■ matched │ skipped │ failed
  {reason: error}`. The type gives the alternatives and the types of their
  payloads. The argument is a named control with exactly that contract, with
  no precondition and no conditions, no effects, no faults, and not `async`;
  a decision on it is a site named after the parameter. Anonymous control
  bodies are not in this step;
- a lambda's body is one expression. Its obligations follow from the types
  of its parameters and from the facts known where the lambda is written
  about the names it captures, which cannot change during the call because
  the lambda holds them by shared borrow. A callable type has no
  precondition;
- a contract may mention a function parameter, as `found ⇐ accepts(value)`.
  The generic check treats its calls as a symbol, which gives the same
  answer for the same arguments; at each call the formula holds the body of
  the argument, so the caller of `first(readings, value ↦ value ≥ limit)`
  learns `value ≥ limit` on `found`.

For views and iteration the author chose on 10 December 2026:

- `&[τ]` is the slice: a shared borrow of all or part of a vector, as
  Rust's `&[T]`. `&p[a..b]` makes one, with the obligation
  `a ≤ b ≤ len(p)`, and `len`, indexing, `∀`, payload borrows and slicing
  again read it as they read a vector, so a control that takes `&[τ]` takes
  a slice. `&~[τ]` stays the exclusive borrow of a whole vector, which can
  push and pop; exclusive slices wait. Compiled code passes a shared borrow
  of a vector as its data and its length, where it passed a pointer to the
  vector. The plan's separate type `slice<t>` is not made;
- an iterator trait whose `next` takes the iterator by exclusive borrow and
  gives borrowed items, with `∀` over any implementation. The reference
  model is extended for it: a payload may derive from the shared borrows
  that a view holds behind an exclusive borrow (`∈ it.values`), so that an
  item outlives the call of `next` that gave it, as with Rust's
  `Iterator<Item = &T>`;
- the built-in `∀` takes, besides a vector or a slice by shared borrow, a
  vector by value (`∀ x ∈ ▾v`, corpus limit O1), the entries of a map in
  the order of their keys (`∀ k, v ∈ m`), a range of integers
  (`∀ i ∈ a..b`, with `a ≤ i ≤ b` known in the body) and the position of
  each element (`∀ i, x ∈ p`);
- text views use half-open UTF-8 byte ranges. Each endpoint must be a
  Unicode scalar boundary. Scalar iteration returns each scalar and the
  byte position at which it begins. The item is a `u32` that is at most
  U+10FFFF and outside the surrogate range. The author chose these coordinates on
  11 December 2026. A lexer can reuse the byte position it already found,
  and the final boundary is the value of `len(string)`. Whole and partial
  shared text both have type `&string`. The library operation `text_slice`
  accepts runtime byte positions and returns a borrowed slice or
  `invalid_range`. A program may also write `&s[a..b]` when it proves
  the bounds and both scalar boundaries. A C caller receiving shared text
  provides storage for its data pointer and byte length.
  [Text position study and reproduction](https://github.com/apology-is-policy/villanelle/tree/a97efe209456083b04a5357fd9a946358d20acad/experiments/collections_review/text_positions)

Slices come first, then the forms of `∀`, then the iterator trait.

For the iterator trait the author chose, later on 10 December 2026:

- views become mutable as far as an iterator needs. A view may be bound
  `~` and lent exclusively, as `&~V`; through `~` or `&~` its fields of
  kind `copy` (an index) may be assigned, and its borrow fields are never
  pointed elsewhere. A view still never sits behind a shared borrow or
  inside a struct, a variant or a collection;
- a payload field may write `∈ it.*`: it holds the loans of every shared
  borrow field of the view behind `it`, and no loan on the view itself, so
  an item outlives the call that gave it while the iterator is lent again.
  `∈ it` keeps its meaning, a borrow into the view. An implementation
  writes the origin of the trait's control, as [U25] asks of the rest of
  its signature;
- the trait is built in, in the prelude beside the built-in operations:
  `iterator`, with an associated type `item` and the control
  `next(it: &~self) ■ found {value: &item ∈ it.*} │ finished`. Programs
  and the library implement it for their views, and `∀` and the bounds of
  generic code name it;
- `∀ x ∈ e` over an implementation copies or moves `e` into a hidden
  mutable name and lends that to `next` each round, so nothing is left
  over after the loop. Only view structs implement `iterator`, so a type
  parameter that it bounds is an abstract view of the kind `drop`, which
  generic code may walk and drop.

On 13 December 2026 the author chose two things that the kernels and the
campaigns had asked for (they are in the specification since that day and
are recorded here on 14 December):

- a native program that recurses past its stack ends `exhausted`, as a
  refused request for storage does. A call within a cycle of the call graph
  checks the stack before it is made, and no other call does (core, section
  6.6; oracle section 16.198);
- the select `‽ c → a │ b`, with the word `!?`: a conditional in value
  position that evaluates its condition and both branches, in that order,
  and chooses afterwards. Its type is of the kind `copy`. Compiled code asks
  for a choice without a jump, which is a hint and no promise of code free of
  branches or of constant time. The ordered search chooses its base with it
  (core, [E-Select]; oracle sections 16.200 to 16.207). A library function
  was the alternative.

On 14 December 2026 the author chose three more:

- the application of phase 8, which the exit of this phase asks to compile,
  is a port of an existing, maintained open-source service with a wire
  protocol, durable storage, timeouts and many concurrent clients. The
  original is the reference that the port is tested against, and it gives
  the same program in another language for the repair benchmark of phase 8.
  The candidates are put to the author with their sizes before the port
  begins. The alternatives were a module from the C# codebase, the settings
  service grown to the size, and a lower size criterion;
- the insertion of the stable sort, above;
- the fact logic knows the UTF-8 byte length of a string literal, and which
  constant positions in a literal are scalar boundaries, as it knows the
  length of a vector literal ([A3]). A program can then slice and walk the
  text of a literal with proofs. Before, the logic knew nothing of a string
  literal but that two different ones are different values.

The same day, after batch 160 was published, the author chose the service
that the application ports: `beanstalkd`, a work queue written in C under
the MIT licence. Its server is 4,967 lines without blank lines, and its
tests 2,497. It has a text protocol over TCP, its own log on disk with
compaction and recovery, timeouts on jobs (time to run, delay, a reserve
that waits), and one event loop for many clients. It is the one candidate
whose durable storage is in its own source, and its tests drive the server
over the wire, so they can be run against the port. Its last commit was of
18 March 2025. The other candidates were `nsqd` (Go, about 8,700 lines with
its lookup daemon; its disk queue is an external module) and `mochi-mqtt`
(Go, about 9,100 lines; storage through hooks to external engines). The
sizes were counted in shallow clones on 14 December 2026. The port began on
17 December with [command framing](../v2/applications/beanstalkd/README.md).
On 18 December the loopback server and the original each passed
[44 selected upstream tests](../v2/applications/beanstalkd/README.md#running-upstream-tests)
(oracle sections 16.301, 16.316, 16.325, 16.355, 16.481, 16.547 and 16.548). Since
22 December the server has named tubes, a Unix socket and a log and passes
62 (sections 16.606, 16.617 and 16.636).
The server now counts commands and connections. The directory
keeps the number of expired reservations across slot reuse
(oracle sections 16.327 to 16.336). The server now answers `stats`.
A two-client trial checked 13 pairs of server and tube reports on
both implementations (oracle sections 16.337 to 16.344). It now
covers 22 pairs. SIGUSR1 enters drain mode, including for a put
waiting for its trailer (sections 16.345 to 16.353). The version 7
codec and in-memory replay have been exercised on
[two upstream log files](../v2/applications/beanstalkd/README.md#replaying-two-upstream-files)
(sections 16.357 to 16.376). The reader also replays
[a version 5 file followed by version 7](../v2/applications/beanstalkd/README.md#replaying-a-version-change)
on the measured little-endian 64-bit log layout. A job keeps
the file number of its last full record (sections 16.377 to
16.386). The job and server reports accept file numbers and
counters. The directory host excludes a second writer and the
reader distinguishes a segment from a name that only affects
the next writer (sections 16.387 to 16.396). The pinned server
reads [two files written by the port](../v2/applications/beanstalkd/README.md#restarting-on-files-written-by-the-port).
An interrupted burial could delete a job on restart. The writer
now replaces its first byte last, preserving the previous job at
all 85 tested cuts (sections 16.397 to 16.409). This measures a
process exit without cleanup. Power loss remains untested. Two workers now
[reserve jobs by ID](../v2/applications/beanstalkd/README.md#reserving-by-id)
during a pause and exchange ownership (16.480). Ordinary and
timed reserves can now wait in a connection task. Two
[loopback clients](../v2/applications/beanstalkd/README.md#delivery-inside-one-command)
checked half closes and the assignment of eight jobs to two
workers against both servers (16.544 to 16.546). The running
server still needs replay at startup, log writes and the full
comparison. The original upstream version
5 test fails on the quoted tube name even against the pinned
server (16.388).

The original was then read (commit `25085c5f`), and the author chose four
things for the port, on the same day:

- **Connections are tasks that share the queues.** The first question
  recommended one task with the host as the multiplexer, as the original
  is written, since tasks share no state they can change, cannot wait for
  one another, wait for one thing at a time and are cancelled only as a
  whole set. The author asked for a feature instead, and of the
  [proposal](v2/sharing-proposal.md) chose the recommendation of each
  part: a **cell**, one value that many tasks reach through shared borrows
  and open exclusively between two awaits, by the one rule that an `await`
  is a write to the contents of every cell; a **promise** and a **future**,
  a pair of owned values by which one task ends the wait of another, the
  promise of kind `must`; and **`await first`**, a decision on several
  awaited operations of which the first to complete wins and the others
  are withdrawn as a cancelled host operation is. The alternatives were
  mailboxes with no shared state, wake-ups by key, a wait on a condition,
  and for the third a small task set. The author confirmed the names on
  16 and 17 December (core section 11).
- **Text and bytes.** The language gets two built-in views: the bytes of a
  text as a shared view, and a checked operation that reads bytes as text.
  Before, there was no conversion between `string` and `[u8]` in either
  direction, and a vector is no key of a map. The alternatives were bytes
  only, which works today, and conversions by the host.
- **The queues of a tube are binary heaps**, as the original's, in a
  generic module of the library. Measured in compiled code on an Apple M2
  (`experiments/collections_review/job_queue`): the heap takes 0.82 to
  0.97 of the time of the same heap in Rust, and the built-in ordered map
  with the priority and the id as its key takes 0.89 to 3.64 times the
  heap's time, and 0.44 to 1.45 of `BTreeMap`'s.

Of the four, the two views are in the crate: since 14 December 2026
`&bytes(p)`, a shared borrow of a text read as its UTF-8 bytes, of the
type `&[u8]` (core, [E-Bytes]; oracle section 16.215), and since
15 December the built-in operation `as_text`, which reads a shared borrow
of a vector of `u8` as text where its bytes are well-formed UTF-8 (core,
[E-AsText]; oracle section 16.216). The heap is in the library since
15 December, `v2/library/heap.rails`, generic in its items and their
order, with the places in a vector of the caller's that heaps can share
(oracle section 16.219); the author confirmed its interface on
15 December 2026.
It takes 0.96 to 1.04 of the time of the same generic heap in Rust, and
1.07 to 1.64 times the time of the study's heap for one `copy` type in
five cases of six, since generic code moves an item by exchanges. (On
25 December 2026 the author chose that the heap takes `copy` items alone,
which the bound of the day before allows. It holds the moving item in a
name since then: oracle section 16.666.) Of the
three parts of sharing, the cell is specified since 15 December (core,
[E-Cell], [E-Open], [B6], [L3]; written `cell⟨τ⟩`, `cell(e)`,
`&~open(p)` and `contents(e)`, names that are the specification's) and is
in the readers, the oracle and the erased semantics (oracle section
16.220), and the checker has its rules since the same day (section
16.221), and compiled code has the cell too (section 16.222: a cell is
the value it holds and an opening is its address, at no cost at run
time), and the generator of slice 5 writes cells in one program in four
(section 16.223), with generated tasks sharing a cell since 17
December (section 16.242). The promise with its future is specified in the core since
15 December 2026 ([E-Promise], [E-Give], [E-Abandon], [E-Take], [W17],
[TK8]), and the core text, the oracle and the erased semantics read and
run it since the same day (oracle section 16.227), and Rails reads and
writes its forms since 16 December (section 16.228), and the checker has
its rules since the same day (section 16.229), and compiled code has it
since the same day (section 16.230), and a C host runs a program that
uses one since the same day (section 16.231), and the generator of slice 5
writes promises since the same day (section 16.232). Three
questions that its rules
raised the author answered on 15 December, with the recommendation in each: a
run in which every task waits for a promise or a member, and none for the
host, ends the execution with a result of its own, `deadlocked`
([E-Rest]); `take` lists `cancelled`, so that a cancelled task that waits
for a promise learns of it there; and the promise has the kind `must`.
`await first` is in the core since 16 December 2026 ([E-First], [W18],
[TK9]) and in the surface ([U28]), with the author's two answers of that
day: the form has one `cancelled` of its own, and `next` of a task set is
among its operands; the core text, the oracle and the erased semantics of the crate read and run it since the same day (oracle section 16.233), and Rails since the same day (section 16.234), and the checker since 17 December (section 16.235), and compiled code since the same day, in a task that is not a member of a set (section 16.236) and in a member task (section 16.237), and the generator and mutator of slice 5 since the same day (sections 16.239 and 16.240). The author kept the
names of the cell and its one exclusive opening on 16 December. On
17 December the author confirmed the remaining spellings and chose to
keep the last write to a cell after a fault. The queue port frames
and parses command lines and reads binary job bodies in Rails (oracle
sections 16.243 to 16.246). The caller can read one request at a
time from a pipeline and reuse the input buffer after the last use of
its borrowed fields (sections 16.247 and 16.248).

**Where a job resides, 17 December 2026.** The author chose to map
each live job ID to a reusable position in a vector of records.
The heaps still use the positions chosen on 14 December. The
[study](../experiments/collections_review/job_directory/README.md)
compares keeping the records in the map, boxing them and indexing
them by slot. Slots gave the lowest median time in all eight cases.
They can retain more space just after growth. At 1,025 live jobs
their peak was 234,560 bytes against 152,832 with boxes. A reference
saved by a queue must identify the job occupying a slot so that an
old reference cannot reach a new occupant.

**Unpacking a public struct, 18 December 2026.** The author chose
to allow `row.pair {id, sender} := ▾p` when `pair` is a public struct
in the file imported as `row`. Field order and the ownership rules
are the same as for a local struct ([U22](v2/surface.md)).

**Six choices for the port, 18 and 19 December 2026.** The author chose
the following after the paired trials. Each measurement isolates
a part of the server.

- For [reservation deadlines](../experiments/collections_review/reservations/README.md),
  give each connection an indexed binary heap. Reuse the two links
  in each held slot for disconnect order. An earlier reservation
  wins a tie. Touching a job keeps that order.
- For [tube names](../experiments/collections_review/tube_names/README.md),
  scan in listing order until the count reaches 160. Then build an
  ordered index and keep it until the list empties. Check the first
  name in listing order before consulting the index.
- For [recovery](../experiments/collections_review/log_order/README.md),
  collect the canonical file numbers in a vector and sort it once.
  A spelling that only affects the next writer adds no read.
- For [waiting clients](../experiments/collections_review/watches/README.md),
  store each position on its watch. A tube entry points back to
  the client and the ordinal of its watch. When a client leaves
  several tubes, only the one that delivered advances its cursor.
- For [waiting requests](../experiments/collections_review/requests/README.md),
  the author chose a packed vector on 18 December. Keep the row
  position on its client. When the last row moves into a gap,
  update the position of its client. The row can hold the ledger
  after delivery until the worker collects it.
- For [tube storage](../experiments/collections_review/tube_names/records.md),
  the author chose parallel vectors on 19 December. The same slot
  addresses the label and the scheduling state. Keep listing order
  separately so moving the last name into a gap never changes the
  tube number held by a job, a watch or a reply.

### Phase 6. Algebra at compile time

- **Symbolic automata.** The checker already computes, for each instruction, the
  set of live histories as a BDD. That is a symbolic state set. Protocol queries
  become symbolic image computations in place of today's explicit enumeration,
  which stops at 14 independent decisions.
- **Policies.** Regular expressions over events and effect labels, declared in
  source and checked by language inclusion: `require serve satisfies audited;`.
  Counterexamples are shortest traces, with values when available.
- **Resource protocols.** A must-complete type declares its permitted operation
  order. `linear: true` becomes the special case "ends with a consuming
  operation". Operations that change protocol state require exclusive access;
  shared access permits only state-preserving operations. Under that rule and
  linear ownership, each resource follows one sequential trace even across
  tasks, so checking is modular and does not enumerate interleavings.
- **Behavioral contracts.** A public control's contract snapshot includes its
  trace summary. `contract-diff` reports behavioral change, and a refinement
  gate (new traces within old traces) can run in CI. This also exposes the
  delegated changes of `forward`.
- **Equivalence for refactoring.** Two control bodies are compared with
  primitives left uninterpreted, in the style of guarded Kleene algebra with
  tests extended with mutable tests. Extraction and expansion can then be
  certified by one mechanism.
- **Feasibility.** The logical facts of phase 3 prune infeasible traces, so
  policies do not drown in impossible paths. The
  [queue examples](v2/rattle-proposals.md) give two proposals for the
  author's decision on preserving facts across calls (1A and 1B).
  They also isolate the cost of joining paths after writes (RC58, closed on
  22 December 2026).
  Measure this before trying controlled unfolding and reuse of
  certificates between edits. See sections 2 and 3 of the comparison.
- **Explanations as histories.** `explain` returns ordered alternatives derived
  from the automaton, as the vision's section 8 shows, in place of an unordered
  set.

**The form, 25 December 2026.** The author accepted the
[proposal](v2/behavior-proposal.md) and chose each of its recommendations:

- A policy is drawn in Rails as a small machine with named states. It is not
  written as a regular expression over events.
- It may name the completion of the program's own controls, and not of host
  operations alone.
- The protocol of a resource is a policy with a subject, kept at the
  declaration of the resource. A type for each state can be written today.
- A resource that was stored comes back in any state in which the program
  stores one. A policy names no state for it.
- The equivalence of two bodies comes last, after the exit.

The rules are on paper since the same day: the core's sections 6.13 and 7.9,
the surface's [U30] and [U31], and [seven policies](v2/policies.md) by hand.
The order of work is section 9 of the proposal: the rules on paper, policies
of controls without tasks, tasks, resources, contracts of behavior,
explanations. Proposals 1A and 1B are asked when the policies of two programs
show how many false reports there are. Policies of controls without tasks are
built since 25 December 2026, with a control that has 48 decisions
([review](v2/review.md), section 11.20), and those of controls with tasks since the day
after, with four policies in the two applications (section 11.21). A policy that a type of
resource keeps is checked since 26 December, and each connection of the port keeps one
(section 11.22). Each connection of the settings server keeps one since 27 December, the
third policy there (section 11.23).

Exit: the asynchronous settings server is analyzed end to end; the 48-decision
stress control is analyzed; three real policies are enforced in the application;
the CI gate reports a behavioral change that a signature diff misses.

Not pursued: sheaf-style gluing, reversible execution, a novel logic. General
reasoning about independent effects stays out of the decision procedures, since
equivalence modulo commutation is undecidable in general. Declared commuting
effects may be used later to reduce schedules in testing.

### Phase 7. Editor and migration

- **History lens.** Select a label, outcome or diagnostic witness; the editor
  dims every statement not on that history. This is the smallest useful form of
  the vision's projection editor and the direct answer to label-heavy bodies.
- **Nest and flatten** refactorings between flat selectors and nested arms,
  certified by BDD equivalence.
- **Migrator** from v1 syntax, plus a formatter that owns the layout rule.
- **Trust report.** `vnc check --trust` lists every `extern` contract,
  unproved assumption and policy in force. The
  [proposed report for v2](v2/rattle-proposals.md) gives stable lines
  for host promises, [I10] purity assumptions, release duties, C entry
  preconditions and assumptions about the target and runtime.
- **Guide for coding agents.** A compact Villanelle `SKILL.md` pairs
  accepted examples with nearby refusals. Include formatting, contracts,
  counterexamples, borrows, tasks and cancellation. See section 5 of
  the [comparison](v2/rattle-proposals.md).

### Phase 8. Evidence

- One application of 5,000 to 10,000 lines, maintained across releases as the
  settings service was. A service with storage, retries and concurrent clients
  exercises the design better than a compiler-shaped program would.
- If it can be arranged, one real module from the C# codebase that motivated the
  language, rewritten in v2. It is the most direct test of the original claim.
- An agent repair benchmark: seeded omissions and API changes in Villanelle and
  in equivalent Rust, scored on correct repairs and unrelated edits.
- A human reading study on the same material.
- Results published in the repository, whichever way they point, and used to
  settle the surface questions in D3 and D4.

After phase 8 the ordinary roadmap resumes: supported library modules, public
releases, the Thylacine target.

## 5. Design sketches

### 5.1 Core

- **Terms**: statements guarded by selectors over facts, decisions, local
  recursive controls (loops), calls, exits, faults.
- **Types**: nominal structs, variants and outcomes; three usage kinds (`copy`,
  droppable, must-complete); borrows and views per D1.
- **Judgments**: coverage (every live history is disposed), availability (a value
  is read only where defined), ownership (moves, loans, obligations), effects, and
  fact entailment.
- **Theorems to state, test, then mechanize**: no execution reaches an undisposed
  state; no read of an unavailable value; every must-complete resource is
  completed exactly once or settled by a declared fault disposition; no access
  through a dead or conflicting borrow; no `impossible` arm is reached; the
  erased semantics agrees with the instrumented one on well-typed programs.

### 5.2 Fact logic

Two kinds of fact. An **event fact** says an effectful operation completed with a
given alternative; it stays uninterpreted. A **logical fact** is a predicate over
immutable values in a decidable theory: linear integer arithmetic, equality,
constructor tests and collection length.

Logical facts come from boolean decisions on comparisons, from outcome conditions
in contracts, from `where` clauses and from constants. A pure decision is a
function of its operands, so deciding the same value twice yields the same fact.

```text
extern control vector_get<t>(ref vector<t> v, u32 i)
    exits found { ref t value from v } when i < len(v),
          out_of_bounds               when i >= len(v);
```

The checker keeps the BDD for the Boolean structure and asks the theory whether a
candidate history is satisfiable, the arrangement used by lazy SMT solvers. An
uncovered or leaking history is reported only when it is feasible, with concrete
values as the witness.

An alternative that cannot occur is written `=> impossible`. The compiler must
prove it, and a failed proof is an error with a counterexample. The unproven form
`=> assume impossible "reason"` compiles to a fault, appears in the trust report
and carries `faults`.

Infix `a + b`, `a / b` and `v[i]` are the checked operations with the failing
alternative `impossible`. When the proof fails, the author handles the
alternative with an explicit delta, adds a `where` precondition, or chooses a
wrapping or saturating operator. No failure is hidden: either it cannot happen or
the program does not compile.

`where` on control parameters is a precondition checked at each call. `where` on
loop parameters is an invariant checked at entry and at each `again`.

Binary search today takes about 45 lines and has six filler arms. The same
control in v2:

```text
control bound<order: comparator>(
    ref vector<order.item> source, ref order rule, ref order.item needle, bool upper
) exits position { u32 index }
{
    loop search(u32 start = 0, u32 count = len(source))
        where start + count <= len(source)
    {
        delta (count == 0) { true => exit position { start }, false => halve }
        [halve]:
            u32 half = count / 2;
            u32 middle = start + half;
            delta rule.compare(source[middle], needle) {
                before => less, equal => same, after => greater
            }
        [same]: delta upper { true => high, false => low }
        [greater | low]: again search(start, half);
        [less | high]: again search(middle + 1, count - half - 1);
    }
}
```

Every arithmetic step and the index are proved from the invariant and the
`count == 0` decision. Deleting the `where` line makes the program fail to
compile, with a counterexample.

Out of scope for v2.0: quantifiers, heap predicates, user-defined recursive
predicates, nonlinear arithmetic.

### 5.3 References

- `ref` and `ref mutable` parameters, as today.
- Borrowed results in outcome payloads, declared `from input` on public controls
  and inferred on private ones, as today.
- **Views**: built-in `slice<t>` and text views, and user types declared
  `view struct`, may hold borrows. A view behaves as one borrow with one origin
  set.
- Borrows and views are **second-class**: they live in parameters, locals and
  payloads. They cannot be stored in ordinary structs, variants or collections,
  and cannot be captured by a task that outlives its scope.
- A scoped task may borrow from its parent because the parent joins its children
  before leaving scope. This one rule replaces the shape-by-shape admissions of
  the async chapter.
- Origin groups, carriers, contained origins and reference evidence disappear.

What is given up: an ordinary data structure that holds borrows into another.
`library/traversal.vn`'s `window` becomes a `view struct`; nothing else in the
corpus is affected.

### 5.4 Surface

- **Acknowledgement.** Each alternative of a decision is named at the decision or
  covered by a named group. A bare name routes to the same-named path.
  `forward f(...)` requires the callee's contract to be a named contract or group
  included in the caller's; otherwise the labels are listed.
- **Outcome groups.** A named outcome declaration can be included in a contract
  and routed as a unit. A group is closed; extending it is an edit to one
  declaration that every including contract shows.

  ```text
  outcome storage_error {
      invalid_file { string message }, storage_failed { string message }, too_large
  }
  pub control get(ref string path, ref string key)
      exits found { string value }, missing, invalid_key, ..storage_error

  // today: four arms, repeated in three controls
  delta load(path) { loaded { values }, ..storage_error => exit }
  ```

- **Names-only patterns.** `failed { message }` binds; payload types come from
  the contract and may still be written.
- **Layout.** A label governs its own line and the block indented under it.
  `[entry]:` is no longer needed to resume the enclosing selection.
- **Live histories.** A statement without a label runs on every history that is
  still live, so code after an exiting arm needs no label. This is safe only
  together with the acknowledgement rule.
- **Boolean tests** are written `if`. `delta` is kept for operations with named
  outcomes.
- **Call-site marks.** Reading a value is unmarked. `mutable x` marks a call that
  may change `x`; `move x` marks the call that ends a resource.
- **Default path names.** A path is named after its operation and outcome, as in
  `read.failed`, unless the arm renames it.
- **Short associated names and method form.** `order.item`, `rule.compare(a, b)`
  and `values.get(key)` where the bound is unambiguous.
- **Contracts in source.** `extern` declarations replace JSON manifests for
  primitives, with outcome conditions, effects (`uses net.write`) and resource
  protocols.

Several conveniences already exist in v1 and are underused by the corpus: `exit
result;` for an identity adapter, plain statements for single-outcome calls,
named decision sites. The migrator should apply them.

### 5.5 Adopted surface: Rails

On 19 November 2026 the author adopted the **Rails** rendering wholesale as the
surface syntax of v2, after trying alternative glyphs in a playground and
keeping the defaults. It supersedes the word spellings shown in sections 5.2 to
5.4 and settles D4: structure is drawn, so a label's extent is the dashed rail
beneath it. The other decisions in section 3 were accepted the same day.

Canonical source text is the glyph form, rail characters included. The word
form remains the input spelling: every glyph has a word, and the formatter
stores the glyph. Six reference programs are in
[`experiments/syntax_lab/rails/`](../experiments/syntax_lab/rails/), produced
from the word form by `experiments/syntax_lab/glyphs/lab.js`.

| Role | Glyph | Word |
| --- | --- | --- |
| Decide on an operation | `Δ` | `delta` |
| Route an alternative | `→` | `=>` |
| Exit the control; also introduces the exits in a signature | `■` | `exit`, `exits` |
| Leave a loop with an outcome | `□` | `leave` |
| Loop, and go round again | `↻`, `↑` | `loop`, `again` |
| For each element | `∀ x ∈ xs` | `for x in xs` |
| Boolean test | `? c →` | `if c` |
| Must be proved here | `⊢` | `where` |
| Outcome occurs when | `⇐` | `when` |
| Cannot occur | `⊥` | `impossible` |
| Shared reference, mutable, move | `&`, `~`, `▾` | `ref`, `mutable`, `move` |
| Borrowed from | `∈` | `from` |
| Bind a name | `name: type := value` | `type name = value` |
| Function value, status mapping | `↦` | `(x) => e`, `@exit` |
| Vector and map types | `[T]`, `K ⇀ V` | `vector<T>`, `map<K, V>` |
| Named group of outcomes | `…group` | `..group` |
| Compare and combine | `= ≠ ≤ ≥ ∧ ∨ ¬ ÷` | `== != <= >= && \|\| ! /` |
| Empty map | `∅` | `map {}` |
| Body rail and its end | `│`, `╵` | braces |
| Loop rail | `║` | braces |
| Path label and its rail | `╞═` (`╠═` inside a loop), `┆` | `[a & b]:` |
| Alternatives of a decision | `├`, `└`, or `: a │ b` on one line | `{ a, b }` |
| Comment | `┄` | `//` |

Words that stay words: `control`, `function`, `outcome`, `import … as`, `pub`,
`async`, `extern`, `resource`, `protocol`, `uses`, `emit`, `spawn … into`,
`await`, `next`, `cancel`, `capture`, `run`, `forward`, `auto`, `clone`.

Consequences for the plan:

- The formatter owns the rails. It is needed with the parser in phase 3, not as
  a late convenience in phase 7.
- The language needs a blessed font. DejaVu Sans Mono covers every glyph above;
  Menlo lacks `⊢` and `⊥`; SF Mono, Cascadia Code and Monaco miss most of the
  arrows and logic signs.
- Box characters join only at the font's natural line height (1.164 em for
  DejaVu Sans Mono), so the editor extension must set it.
- Thin arrows such as `⇥` and `≔` are illegible at code size and are not used.
  Characters with emoji variants are avoided.

## 6. Risks

- **Second-system scope.** Contained by vertical slices, by keeping v1 shippable,
  and by exit gates that are measurements.
- **Solver predictability.** Contained by a decidable fragment, a deterministic
  built-in procedure and certificates. A missing proof is always a compile error
  with a counterexample or an "outside the fragment" message, never a timeout.
- **Annotation burden from `where` clauses.** Measured on the paper corpus in
  phase 1 before anything is built. If invariants are needed often, inference
  from templates is added in phase 3.
- **Expressiveness lost with second-class borrows.** Measured on the paper
  corpus. D1's alternative remains available if a real program needs it.
- **Loss of working features during the transition.** v1 stays buildable and
  remains the oracle until v2 reaches parity on the corpus.

## 7. Prior art the plan relies on

- Refinement types over ownership: Liquid types; Flux for Rust.
- Proof of absence of run-time errors as a compile condition: SPARK.
- Second-class references and mutable value semantics: Hylo.
- An instrumented interpreter as the definition of validity: Miri.
- Faults separated from expected outcomes: Midori's error model; Erlang
  supervision.
- Calls with several return points: Shivers and Fisher, "Multi-return function
  call".
- Typestate: Strom and Yemini; Vault; Plaid.
- Equivalence and inclusion: Kozen's Kleene algebra with tests and its treatment
  of nonlocal control; guarded KAT (Smolka and others, 2020); KAT with mutable
  tests (Grathwohl, Kozen and Mamouras); bisimulation up to congruence (Bonchi and
  Pous); symbolic KAT (Pous); KATch for NetKAT.
- Untrusted producer with trusted checker: translation validation and
  proof-carrying code. The [comparison with Rattle](v2/rattle-proposals.md)
  relates the trust report and controlled unfolding to that work and
  gives a starting point for the staged Lean 4 proof under D6.
