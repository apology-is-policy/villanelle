# Villanelle

Villanelle is an experimental language built around `control`s with explicit named
outcomes; a `delta` routes each outcome to a path. This repository holds the Rust
compiler (`vnc`: checker, reference interpreter, direct LLVM backend, legacy
generated-Rust backend, formatter, language server), the precompiled runtime, the
source library, the VS Code extension and the maintained settings application.

The language was called **Path** (to 0.35), then **Tellur** (0.36–0.284), and
**Villanelle** since 0.285. Old names are still load-bearing: the library crate is
`tellur`, environment variables are `TELLUR_*`, build directories are
`*.tellur-build`, the extension package is `tellur-language`, and `tellur`,
`tellurc`, `pathc` and friends remain as compatibility commands. Do not rename
these in passing. Sources are `.vn`; `.tellur`/`.path` files are legacy snapshots.

The conduct that binds every agent, Claude included, the source style, the
native performance rule and how agents coordinate through Yap are in
`AGENTS.md`:

@AGENTS.md

Machine-specific paths, authorizations and the current working state belong in a
git-ignored `CLAUDE.local.md` beside this file. Keep them out of this one.

## Hard rules

- Stage files by explicit path; never `git add -A` or `git add .`. A checkout can
  hold untracked files that are private to the author. Do not read, stage or copy
  an untracked file you did not create.
- Never reload or restart the author's existing VS Code windows. Editor tests run
  in an isolated VS Code instance and workspace.
- Do not rebuild LLVM when a pinned static LLVM/LLD 22.1.8 install exists; a cold
  build takes over an hour. Point `LLVM_SYS_221_PREFIX` at the existing install.
- Build with `CARGO_INCREMENTAL=0`. Run one heavy build or test suite at a time
  and check free disk space before large builds. Take the `workstation` bay on
  Yap before heavy work (`AGENTS.md`, "Yap").
- Agent configuration (`.claude/`, `.opencode/`, `.mcp.json`, `CLAUDE.md`,
  `CLAUDE.local.md`, `AGENTS.md`) is excluded from source freezes and backups.

## Working with the author

- Proceed through routine checkpoints autonomously. Ask only at a real
  language-design fork, with a recommended option first. The exit of each plan
  phase that says "the author accepts" is such a point.
- Record a failure as a failure. Never describe unverified work as done, and never
  claim Rust parity that was not measured on the complete Villanelle path. Keep
  measured gaps visible in docs.
- Reuse valid evidence for unchanged inputs instead of rerunning suites.
- Accepted design decisions are recorded in `docs/redesign-plan.md` (section 3
  and section 5.5, for v2) and in `docs/language-revision.md` ("Decisions carried
  forward", for v1). Where they differ, the plan governs v2. Do not relitigate
  them.
- Commit and push only within the authorization the author has given.

## Where the truth lives

Prefer, in order: the latest instruction from the author, current repository
state, then `docs/language-revision.md`. Older handoff notes lose to newer facts.

| Source | Holds |
| --- | --- |
| `docs/redesign-plan.md` | The roadmap: the accepted v2 redesign, its decisions, phases and design sketches. Section 5.5 is the adopted Rails surface syntax. |
| `docs/v2/` | The v2 specification: core calculus first, then fact logic, surface, reference model and the corpus. `README.md` there lists the state of each. Accepted on 20 November 2026; corrected when the oracle, the checker or a review finds an error, with the change recorded in the document. `oracle.md` describes the v2 crate, the core text form and the conformance suite. `review.md` says what of the crate is verified, lists the open findings and what each slice still owes, and governs every status statement about v2. |
| `docs/language-revision.md` | The v1 record. "Active checkpoint queue" is newest-first; later sections hold history, decisions and the six language milestones. |
| `experiments/syntax_lab/` | Reference programs in Rails form, their word-form sources and the transpiler. Nothing in it compiles yet. |
| `docs/collections-and-algorithms.md`, `library/COLLECTIONS.md` | Standard-library design, contracts and the measured performance table. |
| `docs/reference/` | The maintained manual. `maintenance.md` is the per-checkpoint checklist, `support-status.md` the feature matrix, `llvm-backend.md` the backend reference. |
| `docs/conformance.md` | Requirement-to-evidence inventory. |
| `docs/path-language-vision.md`, `docs/path-language-spec-v0.1.md` | Original vision and spec. Unchanged on purpose. |
| `experiments/*/README.md` | Performance and representation experiment reports, including rejected candidates. |

## Roadmap

**v1 is frozen** at compiler 0.306.0 and collections 0.1.0 (19 November 2026): no
further performance passes, library modules or target work. v1 stays buildable,
receives corrections, and becomes the test oracle for v2. Its seventeen stations
are history in `docs/language-revision.md`; the Thylacine target and the
retirement of the generated-Rust backend were never started.

The roadmap is the accepted redesign, **v2**, in `docs/redesign-plan.md`. The
plan's phase sections are authoritative for scope and exit conditions.

| Phase | Work | State |
| --- | --- | --- |
| 0 | Close out v1 | Done; tagged `v1-final` |
| 1 | Design on paper: core specification, fact logic, reference model, surface, the corpus rewritten by hand, a reading and repair test. No compiler code. | Done; accepted 20 November 2026 |
| 2 | Oracle interpreter, program generator, differential harness, mutation tests | Exit met on 4 December 2026 for the four slices and the forms used by the paper corpus. The oracle runs every program in the 17 corpus files. The generators reach every listed construct of slices 1–4 and the phase 5 limits, checked arithmetic, data equality, recursion and boxes used by the corpus. The phase 5 campaign covers 131,268 oracle runs of 900 generated programs (review section 3). |
| 3 | Checker on a typed core, with the formatter that owns the rails | Exit met for slices 1 to 4 since 2 December 2026 (`docs/v2/review.md` section 3): a test that accepts and one that rejects for each clause, held against the oracle on the rule files control by control; the rewritten library checks with no filler arm; no stuck run in seeds 1 to 10,000 of each slice (the long campaign the author accepted); every mutant with a stuck run rejected and 100 accepted mutants of each slice explained (the rate the author set). RC35, the last open finding of the checker, closed on 3 December 2026, and RC38, which the long campaign of slice 4 found after it, the same day. The 4 December campaigns accepted all 10,000 slice 1 and all 10,000 phase 5 programs (RC39 and RC42, review section 5). The phase 5 interpreters agreed on 1,469,844 runs. Slice 2 accepted 9,999 after RC43. Seed 4180 still exceeded ten seconds, as it did with the published checker. All 1,956 phase 5 mutants with an observed stuck run were rejected. The 100 accepted mutants in its audit have individual explanations, with storage refusals recorded separately. |
| 4 | Typed backend; exit is 1.2× optimized Rust on every kernel under `experiments/` | Draft code for slices 1 to 3 and for defined task roots, awaits with one ready task, and task sets in the root, in spawned members and in the defined callees that either awaits. The host sees eligible members in spawn order. Finishing a child wakes a parent waiting for that set. Roots and spawned members can await host operations, including through a defined callee; a fault that the host gives unwinds a member from its await, as a faulting callee does. In the native harness a step past a run's capacity ends it `exhausted` ([E-Exhaust]). Every request for storage asks whether the host gave it, and a refusal ends the execution `exhausted`: a trap in a program, the next run in the harness, which can refuse any request of a run; a capacity grows to `isize.max` at most, and the execution ends `exhausted` past it (RB17 closed). Since 3 December 2026 the backend refuses no construct of slices 1 to 4 that the checker accepts, and every file of `v2/tests/slice4` that the checker accepts whole runs natively as the oracle does (RB9 closed). On a host fault, the native backend releases undelivered results in sibling spawn order. An owner that unwinds in its own turn (a fault, `supervise`, a faulting call, or one in a control it awaits) stops its ready members in spawn order, and a member stopped before its first turn releases the inputs of its spawn. A member that faults leaves its set, and its owner takes the fault at its await, after the activations above it are stopped and its own host request is withdrawn; an owner that runs in a member task is given the fault before any other turn. A member that owns a set can be stopped: the release of its set stops the members left in it, before the rest of its scope and before the next sibling. A child can be stopped at a host await reached directly or through defined callees, including recursive calls. Stop withdraws a pending request and unwinds the child's live activations, innermost first. A stopped lexical boundary releases its work locals and then its captures. Within each boundary the captures are released in the order written. The ready choice determines whether the child executes its cancelled arm before the owner unwinds (RB9). The host selects the ready root before it unwinds, including when the await is in a callee. Root cancellation withdraws cancellable requests in task order and releases their owned inputs before the ready choice. Explicit `cancel pool` marks current members and reaches their descendants. The owner continues after their pending cancellable requests have been withdrawn. When no task is ready, the C host chooses a pending operation and the issuing task becomes ready. The native harness replays explicit waiting choices and root cancellation at a scheduled turn. A root can skip or withdraw a cancellable host await, release its owned arguments and resume with `cancelled`. If a child is ready, the host can run either task on the withdrawal turn. A member delivers to its set only when it exits. A direct host `run` completes in the caller’s turn. It can return an alternative, receive cancellation or propagate a declared fault after the host commits its writes. Both top-level and repeated spawns are supported. Both the owner and a spawned member can yield through nested defined awaits. Members can read and write borrowed owner fields across suspension and return shared or exclusive references or views (RB9). Eight of the nine directories under `experiments/` measured (`reference_layout` has no kernel); by the author's choice of 3 December 2026 a kernel meets the exit within 1.2× of the same algorithm and representation in Rust, which all eight do on an Apple M2 since 3 December 2026 (on Linux some cases are over it: RB38, open), `owned_fold` since the backend computes the operands of an `↑` at the entry of its loop's body, so that the latch exits and LLVM no longer rotates the loop, and gives a borrowed vector `dereferenceable` (1.010 on its worst case, review RB6, oracle section 16.34): `ordered_bounds` (in the shape of `partition_point`) and `first_match` within 1.2× of optimized Rust, `owned_fold` within it on all 10 cases (the tenth was 1.24, as is the same fold in C, until its latch exited), `partition` within it on every input consumed by `take` as the corpus library does (O(1) `take` since RB15), `stable_ordering` at parity with the same algorithm in Rust and within 1.2× of `sort_by_key` on 4 of 9 inputs, `sequence_storage` within it by `split_off` and `append` (the shape that meets the exit, the author's choice of 2 December 2026) and not in the library's shape (1.25× by `take` at 4,096 values, 1.23× the same algorithm in Rust, a gap of the compiler; the algorithm copies one value at a time; 1.25× the same algorithm since RB18, found and closed on 3 December 2026: the checks of RB17 had made the loops that push 13% to 41% slower), `ordered_maps` within it of the same sorted array in Rust on every case (the drain by an O(1) `pop_first`) and of `BTreeMap` but for insert (4.06×), `coroutines` at 0.22 to 0.92 of Rust `async fn`s on a minimal executor for all five specimens, the two in which a member faults included (review, RB6); since 11 December 2026 the nine findings of compiled code that the work of phase 5 turned up are each closed with a test (RB24 to RB32, review section 7), among them a native recursion past the stack, which ends `exhausted` since 13 December (RB30, the author's choice), and the C header, which defines a variant or an outcome before a struct that holds it (RB32, 14 December); a parameter that borrows a struct is `dereferenceable` since 14 December (oracle section 16.211). Three directories added under `experiments/` since then are studies and hold no kernel of this exit: `collections_review` (the representations and algorithms put to the author, and the timings of the library's sort, which the exit of phase 5 names), `stack_check` (the cost of the check of RB30) and `bytes_as_text` (the built-in `as_text` against Rust's `from_utf8`) |
| 5 | Language breadth: numbers, functions, loops as decisions, recursion, closures, recursive data, views | Begun 3 December 2026, by the author's leave, with the forms the corpus parser and interpreter use, which the phase 2 exit and the corpus part of phase 4 wait for: the limits of a type (`τ.min`, `τ.max`, [E-Limit]), the recursion of controls (core section 6.6; the oracle linear in the depth of a run since RO19) and equality on structs and variants ([E-Compare]) are in the crate through oracle, checker and backend, with generated limits, equality, recursive calls and boxed trees; `box<τ>` ([E-Box]) is in the readers, the oracle, the erased semantics, the checker and compiled code (RB19, a temporary struct left live, found and closed with it), and so is the checked arithmetic of the prelude, built in (RO20, a built-in captured at two types typed as the first, found and closed with it); the corpus parser and interpreter read, check whole and run, in the oracle and in compiled code (23 and 21 runs, oracle section 16.33): the oracle runs the whole paper corpus, and compiled code agrees with it on every program of the corpus; phase 5 Numbers (7 December 2026, the author's choices): conversions `u64(x)`, the wrapping and saturating operators `+% +|` and floats `f32`/`f64` (IEEE 754, opaque to the fact logic, `total_order`, a float made an integer only by `Δ i64(x)`) are in the core text, Rails, the oracle, the erased semantics, the checker and compiled code; the generator writes conversions and the wrapping and saturating operators in one program of slice 5 in four, and floats (names, parameters, payloads, their arithmetic, comparisons and conversions, `Δ total_order`, `Δ τ(x)`) in half of those since 8 December; the counted B+tree that the author chose for maps is in compiled code for the native harness since 8 December (oracle section 16.45), the first of two steps; C hosts read and drop a map through accessor functions since 9 December (oracle section 16.46), and since the same day programs and the C interface hold a map past one leaf as a tree of leaves of 64 and inner nodes of 32, searched from the first key for every type of key, the author's choice after both searches were measured against the array and `BTreeMap` (oracle section 16.47, `experiments/ordered_maps`); value-position decisions (9 December 2026, the author's choices): the conditional expression `? c → a │ b` is in the core text, Rails, the oracle, the erased semantics, the checker and compiled code (oracle section 16.48), and the generator writes it in one program of slice 5 in four (oracle section 16.50), and the decision that gives a value in a bind or an assignment (`x := Δ ω(ā)` with arms `├ a {p} → e`, surface [U26]) and `x := ω(ā)` ([U6]) are in Rails, which gives the core the decision and one guarded bind for each arm (oracle section 16.49); closures (9 December 2026, the author's choices: closures that do not escape the call, as closed instances; parameters of function and control types, lambdas `x ↦ e` that capture by shared loans) are specified in the core ([W14], [W15], section 4.3, [P9]), the fact logic ([I8]) and Rails ([U27]), and since the same day are in the core text, the oracle, the erased semantics and compiled code as the closed program of section 4.3 (oracle section 16.51), and the checker checks a control with a callable parameter once, with a symbol for each, and each lambda where it is given (oracle section 16.52), and Rails reads and writes them (oracle section 16.53), and generic controls take them, as the reference programs `first_match` and `search` do (oracle section 16.54); the generator writes them in one program of slice 5 in four: callable parameters of function and control types, the lambdas, functions and controls given for them and parameters passed on (oracle section 16.58), and two mutation kinds aim at the rules of a lambda, [P9] and [L3] (oracle section 16.59); views and iteration (10 December 2026, the author's choices: `&[τ]` is the slice, an iterator trait with borrowed items, built-in `∀` forms, text views later): slices `&p[e₁..e₂]` are in the core, the core text, Rails, the oracle, the erased semantics and the checker (oracle section 16.60), and in compiled code, which passes a shared borrow of a vector as its data and its length, to a C host too (RB23 closed, oracle section 16.61); the four forms of `∀` (positions, the entries of a map, a vector by value, a range of integers) are in Rails as loops of the core (surface [U10], oracle section 16.62); for the iterator trait (the author's choices of the same day: views mutable in their `copy` fields and lent as `&~V`, the origin `∈ it.*`, a built-in trait `iterator`, `∀` over an implementation by value), mutable views lent exclusively are in the crate through oracle, checker and compiled code ([W6], [W8], [L5], oracle section 16.63), and so is the origin `∈ it.*`, items that outlive the call of `next` that gave them ([T4], [L1], [L4], oracle section 16.64), and the trait of the prelude, `iterator`, which only views implement, with generic code bound by it checked once at an abstract view of the kind `drop` (surface [U24], [U25], oracle section 16.65), and `∀ x ∈ e` over an implementation, which copies or moves `e` into a hidden mutable name lent to `next` each round (surface [U10], oracle section 16.66); since 11 December 2026 (oracle sections 16.67 to 16.214; review section 3 has the gate of every tenth checkpoint): the generator of slice 5 writes slices, views of live places, Rails walks of vectors, ranges and maps, implementations of `iterator`, text assembly and scalar walks (16.68 to 16.78, 16.158, 16.166), floats in each form that the survey finished on 13 December names (16.181 to 16.199), and selects (16.204); the public collection library holds the eight modules of the paper corpus, which the six original clients run against (16.107), with the stable sort (Powersort over natural runs with a guarded merge, 16.79 to 16.96), the checked exchange `swap` (16.82) and the checked block move `slide` (16.208, the author's choice of 14 December); text: `&string` is a range of a text, with byte positions, `is_scalar_boundary`, one scalar step, scalar walks and interpolation in Rails (16.148 to 16.171), and since 14 December the fact logic knows the byte length of a string literal and its scalar boundaries at constant positions ([A3], the author's choice; 16.213, RC53 found and closed with it, and RC54, which its campaigns found: a literal has its length where a text is measured, 16.214); the settings service of the corpus runs as a server on real files and loopback sockets with concurrent clients (16.110 to 16.156, corpus O14 closed), and the retry client waits on real connections and timers (16.168, 16.169); the select `‽ c → a │ b` with the word `!?` (13 December, the author's choice) is in the core, Rails, the oracle, the erased semantics, the checker and compiled code, and the ordered search chooses its base by it: the generic library takes 0.97 to 1.03 times Rust's `partition_point` on a hosted x86-64 runner (RB31, 16.200 to 16.207); the sort inserts by one block move since 14 December (16.209). **The exit is not met.** The sort, on six hosted machines (16.212, `experiments/collections_review/powersort_native/block_move`), was over 1.2 times the same algorithm in Rust in 10 of 1,296 ratios (worst 1.252), with random ranks at 4,096 rows on two AMD EPYC 9V74 machines at 1.205 to 1.221 in both link orders. That gap closed on 22 December 2026 (RB36: the merge read its comparator for every element; `experiments/collections_review/powersort_native/merge_rule`): none of 1,296 ratios is over 1.2 on six machines, two EPYC 9V74 among them (worst 1.196), and there was no Intel processor among them; on those the place of the code in the program decided (RB37), every loop of a module asks for a multiple of 32 bytes since the same day (Clang 18 reads the wish, Clang 15 does not), and at the slowest of the four places a function can have 4 of 864 ratios are over 1.2 on eight x86-64 machines, all on two EPYC 7763 (worst 1.271; `experiments/collections_review/powersort_native/placement`); with Clang 15, equal ranks take up to 1.71 times the time they took before the borrowed struct was marked (0.78 of Rust's), cause not read; against `slice::sort_by` the library takes 0.53 to 0.89 of the time on `sorted`, `reverse`, `equal` and `runs` inputs and 1.00 to 1.41 on `random` and `duplicates` (means by pattern and machine; the worst single ratio is 3.88). The application of phase 8 is a port of the work queue `beanstalkd` (C, 4,967 lines of server; the author's choices of 14 December, plan phase 5), and the port has a loopback server with named tubes, its jobs in memory or in a log on disk, that passes 62 of the 63 cases of the original's wire tests, over TCP and a Unix socket (oracle sections 16.243 to 16.636); it does not remove old files of the log yet. For it the author chose, the same day and after the original was read: tasks for the connections that share the queues through a cell opened between awaits, a promise and a future, and `await first` (`docs/v2/sharing-proposal.md`, core section 11); two built-in views between text and bytes; and binary heaps in the library for the queues of a tube (`experiments/collections_review/job_queue`). Of these the two views are in the crate through oracle, checker and compiled code: the bytes of a text as `&bytes(p)` of the type `&[u8]` since 14 December (16.215), and since 15 December the built-in operation `as_text`, which reads a shared borrow of a vector of `u8` as text where its bytes are well-formed UTF-8 and gives the length of the well-formed prefix where they are not (16.216; its validator of UTF-8 was written again the same day, 16.218: against Rust's `from_utf8`, `experiments/bytes_as_text`, a study and no kernel of the exit of phase 4, it takes 0.39 to 1.06 times its time on an Apple M2, on an Arm Neoverse-N2 and on an AMD EPYC 9V45 and an EPYC 7763 with two versions of Clang each, but for text of scalars of four bytes on the EPYC 9V45 with Clang 15, which takes 1.08 to 1.20 times, an open gap; the gap of the first validator on the Neoverse-N2, 1.24 to 1.29 for such text, is closed at 0.94 to 0.95; not measured on a Neoverse-V3, where the first validator took 1.35 to 1.39 times for letters), and since the same day the generator of slice 5 writes both views in one program in four, with two mutation kinds aimed at the loan of a name that reads a place the other way (16.217); the heap is a generic module of the library since 15 December, `v2/library/heap.rails` (16.219; the author confirmed its interface on 15 December): the heap and the vector of places are the caller's, heaps can share the places, and items move by the checked `swap`; on an Apple M2 it takes 0.96 to 1.04 of the time of the same generic heap in Rust, and 1.07 to 1.64 times the time of the study's heap for one `copy` type in five cases of six (`experiments/collections_review/job_queue`), which generic code cannot match without a bound on its type parameter (RS1); of the sharing, the cell is specified in the core since 15 December (`cell⟨τ⟩`, `cell(e)`, the opening `&~open(p)`, `contents(e)`; [E-Cell], [E-Open], [B6], [L3], [L4], [W16]; the author kept the names on 16 December) and is in the core text, Rails, the oracle and the erased semantics (16.220) and in the checker (16.221: the loan of an opening, the three writes to the contents of cells that [L3] counts, among them every `await` and the supervision of an `async boundary`, [L4], and nothing known of the contents at an opening; the rules go by the type of a cell and refuse some programs whose runs end) and in compiled code (16.222: a cell is the value it holds and an opening is its address; in the C interface a shared borrow of a cell is a pointer without `const`), and since the same day the generator of slice 5 writes cells in one program in four, in one body at a time, with two mutation kinds aimed at an opening (16.223; RG20, a run given the number 0 for a cell, found and closed with it; RG21, found with it: no run showed what a control leaves behind a borrowed argument, so the harness and the audits were blind to a write that nothing gives back; since the same day the two interpreters record it, are compared on it, and a directive states it with `leaves` (16.224, with core sections 6.11 and 8), and the native harness says it for a compiled run, which is held to it (16.225; RB33, the harness freeing nothing behind the borrows of a view argument, found and closed with it), and the audits count a run of a mutant as differing where it leaves another value there than the program's run: the draws of slices 3 to 5, run again, are the same mutant by mutant, and no run of the 300 explained mutants differs from its program's in that alone (16.226; RG21 closed)), and generated tasks share a cell since 17 December (16.242); the promise with its future is specified in the core since 15 December (`promise⟨τ⟩`, `future⟨τ⟩`, `give`, `abandon` and the awaited `take` on a link that the two ends share; [E-Promise], [E-Give], [E-Abandon], [E-Take], [W17], [TK8]; a future is destroyed exactly where the semantics says, since the holder of its promise sees it go, [T2]), with the author's three answers of that day (a run in which every task waits and none for the host ends the execution `deadlocked`, [E-Rest]; `take` lists `cancelled`; the promise is `must`), and is in the core text, the oracle and the erased semantics since the same day (16.227: a future leaves its link exactly where it is destroyed in both semantics, which are compared on the links left too; a run at rest ends `deadlocked`) and in Rails since 16 December (16.228: the two types, `Δ promise()` with the type of what is promised from a written type, `give(▾g, e)`, `abandon(▾g)` and `await take(~f)` or `await f.take()`; generic code makes no promise of a type that names a type parameter) and in the checker since the same day (16.229: a promise is an obligation that a fault or a stop releases, `await take` is an `await` for [TK4], [TK5] and [L3] (a) and a write to the future, and nothing is known of what `give` selects or of what `take` gives; a program whose run comes to rest is accepted, since the checker proves nothing of [E-Rest]; the prelude lists the four operations) and in compiled code since the same day (16.230: a promise and a future are each the address of their link, storage of its own that the host may refuse; a task waits for a link in its own body or in a callee, as a root or a member; a run at rest ends `deadlocked` in the native harness and stops the process in a program; RB34, a temporary destroyed twice, older than the promise, found and closed with it), and a C host runs a program that uses one since the same day (16.231: no link crosses the C interface, as [W17] of the core says, so the header leaves out every declaration that holds one, and a run at rest stops the process), (RO25, a float or a cell in the key type of a map through an outcome type, found and closed with the promise's reading), and since the same day the generator of slice 5 writes promises in one program in four, with members that give, take and relay and runs that come to rest, which the campaigns count and compare, and two mutation kinds aimed at a promise and at `take` (16.232; RG22, the mutants of a campaign made of a tree that was not the program it read, and RB35, compiled code that refused a member declared before the leaf member it spawns, older than the promise, found and closed with it, and RC56, which its campaign found: the checker named a conditional anew each time it was written and reached the limit of [J6] on an obligation that repeated nested calls, older than the promise too); `await first` is specified since the same day (core [E-First], [W18], [TK9], surface [U28]; the author's answers that day: one `cancelled` of the form's own, `next` of a set among its operands, and the cell's names and one exclusive opening kept), and since the same day the core text, the oracle and the erased semantics read and run it (16.233: the checker and compiled code each refuse a program with one by a stand-in, and the generator writes none; RO26, the erased semantics releasing nothing that the statement after a completed await would take where the fault of a member reached its owner in the work of a named boundary, older than the form, found and closed with it), and Rails reads and writes it since the same day: the operands on lines of their own and `└ cancelled`, and the plain form (16.234), and the checker checks it since 17 December ([TK9], [C2], [K3], [K4]; 16.235: the checker's stand-in is gone, and the generator writes none), and compiled code has it since the same day, in a task that is not a member of a set (16.236: the task asks at the start of each turn whether it is cancelled or an operand is complete, as the oracle does, and the host is offered its operations in written order before the members') and in a member task (16.237: the member parks at the form with a record that its header names, the scheduler asks at the start of each turn after the root, offers its operations in spawn order and written order and withdraws them where it is cancelled; the stand-in is gone), and the generator of slice 5 writes it since the same day, with operands of the three kinds and runs that come to rest, in the programs in which an episode begins (16.239; RO27, an operation of the host that completes with `cancelled`, which its operand does not list, found and closed with it: the form selects its own `cancelled`) |
| 6 | Algebra at compile time: symbolic automata, policies, resource protocols, behavioral contracts | |
| 7 | Editor and migration | |
| 8 | Evidence: a 5,000 to 10,000 line application, repair benchmark, reading study | Continuous |

Phases 2 to 4 are built as vertical slices (scalars and decisions, then data,
then borrows, then tasks); each slice passes specification, oracle, checker,
backend and differential fuzzing before the next begins. Code for all four
was written ahead of that rule on 21 and 22 November 2026 and is being
requalified slice by slice, in the order of section 10 of
`docs/v2/review.md`. A slice is called complete only when its row in section
3 of the review is met; a finding is closed there with the test that holds
it.

v2 source is written in **Rails** (plan section 5.5): glyphs and box-drawing
rails are the canonical text, and the word form is the input spelling. New
design text and examples use Rails. Existing `.vn` files are v1 and keep v1
syntax and the style in `AGENTS.md`.

Standing goal: match or beat equivalent optimized Rust for every operation. In
v1 the generic value/reference transport, checked payloads and the 136-byte
generic value are the measured costs; they are the baseline for phase 4.

## Build and test

The default `llvm` feature needs a static LLVM 22.1.8 install that includes LLD:

```sh
export CARGO_INCREMENTAL=0 LLVM_SYS_221_PREFIX=/path/to/llvm-22.1.8
```

```sh
cargo test --offline --test reference_manual      # manual examples, links, version marker; seconds
cargo test --test collections --test llvm_backend --test modules --test native_host --test reference_manual
cargo test --locked                               # everything; long, run it alone
TELLUR_TEST_BACKEND=rust cargo test --locked --test settings_application   # or =llvm
cargo clippy --locked --all-targets -- -D warnings
cargo fmt
cargo build --locked --release --bin vnc          # add --no-default-features for a Rust-only bootstrap
python3 -B ci/check-collections.py --vnc /absolute/path/to/vnc   # library adoption check
(cd editors/vscode && npm test)                   # grammar and configuration tests
```

The v2 crate builds on its own, in seconds, and needs no LLVM install. Its
backend tests compile the emitted IR with `clang` and their reference kernels
with `rustc`, so both must be on the path. The whole suite is long: run it
alone, or one part of it with `python3 -B ci/v2-tests.py PART PARTS`, as the
workflow does on four machines:

```sh
(cd v2 && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
(cd v2 && cargo run --bin vn2 -- test tests/slice1/*.core tests/slice1_surface/*.rails)
(cd v2 && cargo run --bin vn2 -- check tests/slice1_surface/*.rails)
(cd v2 && cargo run --bin vn2 -- check --certificates tests/slice1_surface/*.rails > "$TMPDIR/certificates.txt" \
  && cargo run --bin vn2 -- validate "$TMPDIR/certificates.txt")
```

`vn2` with no arguments lists its commands (`test`, `check`, `validate`,
`format`, `expand`, `emit-llvm`, `emit-c`, `run`, `print`, `fuzz`, `audit`). `check
--certificates` prints the certificate text, and `validate` reads one and
validates it in the kernel. `check --counts` prints the work of the search
as counts (theory checks, nodes of diagrams, exchanges, entries written);
measure the checker with them, since a time depends on the load of the
machine. `vn2 fuzz --seed N
--count N [--slice 2|3|4|5] [--mutants] [--native] [--out DIR]` tries generated programs in the
reader, the two semantics and the checker, their mutants, and with `--native`
their compiled code, and prints the counts of the search over the campaign;
a program is a function of its seed, `--slice 2` takes the programs with the
data of slice 2, `--slice 3` those with borrows and hosts that lend and write,
`--slice 4` those with tasks, and `--slice 5` those of slice 4 with the forms
of phase 5 that the generator writes so far (limits, checked arithmetic,
equality of data, bounded recursive calls and boxed trees, and in one
program in four conversions and the wrapping and saturating operators,
and in half of those floats, in one in two changes to a copy of a
map that a run may be given long, in one in four conditional
expressions, and in one in four closures; since 11 December also slices,
views, Rails walks, implementations of `iterator`, text assembly, scalar
walks and selects, and floats in more forms, at the rates that oracle
sections 16.68 to 16.78, 16.158, 16.166, 16.181 to 16.199 and 16.204
give; since 15 December byte views and bytes read as text in one program
in four, section 16.217, and cells in one program in four, section
16.223, including a cell lent to members since 17 December (16.242);
since 16 December promises in one program in four, section
16.232; since 17 December `await first` in the programs in which an
episode begins, section 16.239; since 22 December `swap` and `slide` in
one program in fifteen, section 16.637). With `--mutants` the harness also denies
the form's cancellation, takes the same future twice and counts a set
after `empty` (16.240). With `--native` each compiled run is held to what the oracle's
run leaves behind its borrowed arguments (section 16.225). `vn2 audit
[--slice N] [--seeds N] [--count N] [--draw N] [--out DIR]` draws accepted
mutants and runs each beside its program; a run differs in its end, its
events or what it leaves behind a borrowed argument (section 16.226). A release build (`cargo run --release`) is
some ten times faster. With
`VN2_KEEP_IR=DIR` in the environment the IR of every compiled batch is kept
in `DIR`. Inputs are `.core` (the core text form) or `.rails`.

Set `TELLUR_NATIVE_TARGET_DIR` to share the native dependency cache between
builds. `./bin/vnc` is the installed release compiler when present; otherwise use
`target/release/vnc`. `vnc --help` lists every command:

```sh
vnc check playground/hello.vn
vnc exec playground/hello.vn                      # add: -- ARGS, --json
vnc build FILE --release [--backend rust|llvm] [--target x86_64-unknown-linux-musl]
vnc run SOURCE MANIFEST SCENARIO [--expanded]     # reference interpreter
vnc format FILE --write
vnc lock-native FILE                              # after changing Rust adapter dependencies
```

LLVM is the default backend on macOS arm64, Linux x86_64/arm64 and Windows x64;
`--backend rust` selects generated Rust. A plain build needs only `vnc`. Rust
source adapters also need Cargo. `bin/`, `*.vsix`, `**/build/` and
`*.tellur-build/` are ignored build outputs.

## Checkpoint discipline

Every implementation checkpoint is a small release (0.3xx). A change to compiler
or editor inputs runs the full workflow. A source- or docs-only checkpoint reuses
the current release evidence and needs no version bump or reinstall.
This workflow governs corrections to v1, and v2 work from the point where v2
code is linked into `vnc`.

Until then v2 is the crate in `v2/`, which is not an input of the released
compiler. A v2 checkpoint needs: tests that accept and tests that reject for
every clause it implements, `cargo fmt --check`, `cargo clippy -D warnings`
and `cargo test` in `v2/`, the documents under `docs/v2/` brought up to date
(a question the code asks of the specification is answered in the
specification, with an entry in that document's list of changes), and a green
`v2` workflow after the batch push. Run the full regression campaigns every tenth
checkpoint as specified in `AGENTS.md`. It needs no version bump of the compiler,
no release build and no reinstall: the v1 evidence stands for unchanged inputs.

1. Implement with positive tests and rejection tests, a runnable example, and
   agreement between interpreter, LLVM and generated Rust, original and expanded,
   at O0 and O2 where it applies.
2. Follow `docs/reference/maintenance.md`: update the reference, grammar, feature
   matrix and conformance entries, and add an entry at the top of "Active
   checkpoint queue". Put proposed syntax in design notes, never in checked
   examples.
3. For performance work, follow `AGENTS.md`: paired runs against the previous
   compiler and optimized Rust, with allocations, requested and peak bytes and
   data movement. Reject candidates that regress, and record the rejection in
   `experiments/`.
4. Bump the version together in `Cargo.toml`, `Cargo.lock`,
   `editors/vscode/package.json` and its `package-lock.json`, the version marker
   in `docs/language-reference.md`, `docs/reference/support-status.md`, the README
   and the VSIX name in `editors/vscode/README.md`. `reference_manual` checks that
   the marker matches Cargo.
5. Qualify the release: tests, release build, package, `ci/check-release.py`,
   paired measurement, Linux cross-links, isolated editor tests, install, source
   freeze.
6. Commit with a descriptive subject (see `git log`), push when authorized, and
   check CI with `gh run list`.
7. Update the roadmap and handoff records so the next session, in any agent, can
   resume from them.

## Context economy and handoff

Adapted from the Thylacine operational contract.

- **The compaction line is 400k tokens** (`.claude/ctx-thresholds`, read by the
  context hook). Below it, run through checkpoints without stopping. At the
  line, carry the current step to a clean boundary and hand off.
- **Checkpoint contract.** At every resting point: account for every shell,
  monitor and background task, or say nothing is running; keep the handoff
  already written, not offered, so the author can compact at any moment; and say
  what is next in one `Next` line and one `Ahead` line.
- **Handoff.** At every session boundary update the state and the pickup pointer
  (in `CLAUDE.local.md`, plus the shared records it names), including a
  **Working set**: the files to load first, in order, one `- path` each
  (`path:A-B` for a window). Commit the updates. Do not land partial work just
  to close a chunk.
- **Resume note.** Make the last message before a compaction the resume note:
  what is in flight, what must not be redone, and the working set, in at most
  8,000 characters. It is re-injected after the compaction.
- **After a compaction** load the working set first, and decide what else is
  needed only then. Do not re-survey the project.
- **Every call re-reads the whole context.** Batch independent calls and
  bookkeeping writes; never poll a background job; cap output (count before
  dumping, read windows not whole files); load deferred tools once.
- **Compact before researching the next chunk**, not after, when a chunk closes
  within about 100k of the line. Do not leave a session idle at high context.
- **Stopping versus finishing.** A full summary is for stopping: the compaction
  line, a design fork, a real block, or the author asking. At a checkpoint that
  is run through, give three lines (what landed, what is running, what is next)
  and continue.
- **Self-compaction.** Where `CLAUDE.local.md` names a self-compaction tool and
  the session runs in tmux, use it at the line: commit, write the resume note
  to the tool's note slot, run its check, then run it and end the turn. It
  refuses a tracked tree with uncommitted changes, a stale or oversized note, a
  working set with a missing path, and a second compaction with no new commit.
  Without the tool, write the resume note and recommend `/compact` to the
  author.

## Code map

| Location | Responsibility |
| --- | --- |
| `src/syntax.rs`, `src/manifest.rs`, `src/modules.rs` | Syntax, trusted primitive contracts, file imports |
| `src/check.rs`, `src/check/`, `src/bdd.rs`, `src/inference.rs`, `src/origins.rs`, `src/lifetimes.rs` | Path analysis, typing, coverage, ownership and origins |
| `src/generics.rs`, `src/generic_controls.rs`, `src/traits.rs` | Layouts, generic checks, trait dispatch |
| `src/ir.rs`, `src/verify.rs`, `src/expand.rs`, `src/certificate.rs` | Checked IR, verification, expansion and certificates |
| `src/runtime.rs`, `src/runtime/` | Scripted reference interpreter |
| `src/native.rs`, `src/native/` | Native lowering and runtime for both backends |
| `src/llvm.rs`, `src/llvm/lld_shim.cpp`, `build.rs` | Embedded LLVM and in-process LLD |
| `runtime/` | Precompiled runtime crate and target link packs |
| `src/lsp.rs`, `src/lsp/`, `src/format.rs`, `editors/vscode/` | Language server, formatter, extension |
| `src/main.rs`, `src/bin/` | CLI; `vnc` is the canonical binary |
| `library/` | Source library: eight collection modules, plus experimental JSON and loopback HTTP |
| `applications/settings/` | The one maintained real application (settings service); also the style reference |
| `examples/`, `playground/`, `experiments/` | Runnable examples, small live programs, performance and representation experiments |
| `tests/` | About 115 integration suites: conformance, differential, native and live host tests |
| `v2/` | The v2 crate (`villanelle-v2`, binary `vn2`), with no dependencies: mathematical integers (`int`), the core text form (`syntax`, `text`), the Rails reader and formatter (`surface`), `resolve` to the typed core (`typed`), the oracle and its hosts (`oracle`, `host`, `script`), the erased interpreter and the comparison with it (`erased`, `differential`), generator, mutations and fuzzing (`generate`, `mutate`, `fuzz`, `rng`), the checker (`check`, `facts`, `terms`, `lia`, `rational`, `counts`, `kernel`, `certificate`, `bdd`), call expansion (`expand`), the LLVM IR backend (`codegen`), and the conformance suite under `v2/tests/`. `docs/v2/oracle.md` section 1 has the module table |
| `ci/`, `.github/workflows/` | Release qualification, Windows, Linux and Thylacine pack scripts |
