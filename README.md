# Villanelle

Villanelle is a systems language organized around **explicit named outcomes**, **decisions**, and **path selection**:

- Operations complete through named outcome alternatives (`■`) with typed payloads and optional logical conditions (`⇐ φ`) rather than single return values or implicit exceptions.
- Callers invoke multi-outcome operations with `Δ`, acknowledge every alternative in the contract, and select execution histories with Boolean path conditions (`╞═` in v2 Rails, `[mask]:` in v1 and plain form).
- Ownership (`copy < drop < must`), must-complete resource lifecycles, fault boundaries, second-class borrows, structured task sets, and arithmetic proof obligations (`⊢ φ`, `⊥`) are checked statically over reduced ordered binary decision diagrams (ROBDDs) without hidden control flow or runtime tags.

This repository holds two tracks:

1. **Villanelle v2 (`v2/`, [`docs/v2/`](docs/v2/README.md)) — active redesign**: The clean-slate v2 specification and an implementation in progress, following the [redesign plan](docs/redesign-plan.md). The specification introduces the **Rails** surface syntax, a small guarded-command core calculus, a linear integer and data fact logic ($\text{Th}_{\mathbb{Z}}$) with proof certificates and counterexamples, second-class borrows and views, and task sets. The implementation has code for much of it and is being requalified; [`docs/v2/review.md`](docs/v2/review.md) states what is verified.
2. **Villanelle v1 (root crate, `0.306.0`, tag `v1-final`, [`docs/language-reference.md`](docs/language-reference.md)) — frozen baseline**: The complete v1 compiler (`./bin/vnc`), reference and native LLVM 22.1.8 / Rust backends, collections library (`0.1.0`), persistent CLI and loopback HTTP settings service ([`applications/settings/`](applications/settings/README.md)), and VS Code extension ([`editors/vscode/`](editors/vscode/README.md)).

---

## v2 Redesign Status and Progressive Roadmap

The v2 redesign ([`docs/redesign-plan.md`](docs/redesign-plan.md)) progresses through paper specification (Phase 1), four vertical slices implemented across the executable oracle (Phase 2), certificate-producing checker (Phase 3), and typed LLVM IR backend (Phase 4), followed by expressiveness, formal mechanization, runtime performance, and tooling (Phases 5–8).

**State on 17 December 2026.** Phase 1 is accepted. Code exists for the four slices through the oracle, the checker and the backend. A [review](docs/v2/review.md) of 23 November found that no slice met the plan's exit, and the code has been requalified slice by slice since; section 3 of the review says what each slice has met and owes, and governs every status statement here. Phase 2: the oracle has a test for each clause of the rules of every slice, and the generators reach every construct of their slices; all 17 files of the paper corpus read and every program of it runs since 3 December. Phase 3: the exit is met for slices 1 to 4. In the campaigns of 16 December the checker accepted all 10,000 generated programs of each of the four slices and of the phase 5 profile ([run](https://github.com/apology-is-policy/villanelle/actions/runs/49701324763)). Phase 4: the backend refuses no construct of slices 1 to 4 that the checker accepts (RB9 closed), and compiled code agrees with the oracle on the generated programs of the four slices and, since 3 December, on every program of the corpus; the eight measured kernels under `experiments/` are within 1.2× of the same algorithm and representation in Rust, as the author chose on 3 December, `owned_fold` since its loop's latch exits the same day (RB6). Phase 5 is under way, and its exit is not met. In the oracle, the checker and compiled code are: the limits of a type, recursion, equality on structs and variants, `box⟨τ⟩` and checked arithmetic (3 December); conversions, the wrapping and saturating operators, floats and the counted B+tree of maps (7 to 9 December); conditional expressions, decisions in value position and closures that do not escape (9 December); slices, mutable views, the `iterator` trait and the four forms of `∀` (10 December); text ranges `&string` with scalar walks and interpolation, the public collection library of the eight corpus modules with its stable sort (Powersort) and the checked `swap` and `slide`, and the settings service of the corpus as a server on real files and sockets (11 to 14 December); the select `‽ c → a │ b` (13 December); and the byte length and the scalar boundaries of a string literal in the fact logic (14 December). The exit still owes two things. The library's sort took more than 1.2 times the same algorithm in Rust in 10 of 1,296 ratios measured on 14 December (worst 1.252; [report](experiments/collections_review/powersort_native/block_move/README.md)) and does in none since 22 December (worst 1.196; [report](experiments/collections_review/powersort_native/merge_rule/README.md)) on six machines with AMD and Arm processors. On Intel processors the place of the code in the program decided. Every loop asks for a multiple of 32 bytes since the same day (Clang 18 reads the wish, Clang 15 needs `-falign-loops=32`), and at the slowest of four places on eight x86-64 machines 4 of 864 ratios are over 1.2, all on two EPYC 7763 (worst 1.271; [report](experiments/collections_review/powersort_native/placement/README.md)). The phase 8 application, a port of the work queue `beanstalkd` (the author's choice of 14 December), began on 17 December with [command framing](v2/applications/beanstalkd/README.md). For it the author chose a way for tasks to share state ([proposal](docs/v2/sharing-proposal.md), accepted; of its three parts the cell is specified in the core and is in the readers, the oracle, the erased semantics, the checker and compiled code since 15 December, oracle sections 16.220 to 16.222, and the generator of slice 5 writes cells in one program in four since the same day, section 16.223, with generated tasks sharing a cell since 17 December (section 16.242), and the work showed that no run of the harness showed what a control leaves behind a borrowed argument, review RG21, closed the same day for the two interpreters and the test directives (section 16.224), for compiled runs (section 16.225) and for the audits of accepted mutants, whose draws, run again, are the same mutant by mutant (section 16.226); the promise with its future is specified in the core since the same day, with a run in which every task waits and none for the host ending the execution `deadlocked` (the author's answer), and is read and run in the core text, the oracle and the erased semantics since the same day (oracle section 16.227), and in Rails since 16 December (section 16.228), and the checker has its rules since the same day (section 16.229), and compiled code has it since the same day (section 16.230; RB34, a temporary destroyed twice, older than the promise, found and closed with it), and a C host runs one since the same day (section 16.231: no link crosses the C interface, [W17]), and the generator of slice 5 writes them in one program in four since the same day (section 16.232; RG22, the mutants of a campaign made of a tree that was not the program it read, and RB35, compiled code that refused a member declared before the leaf member it spawns, older than the promise, found and closed with it, and RC56, which its campaign found: the checker named a conditional anew each time it was written and gave up on an obligation that repeated nested calls, older than the promise too); `await first` is specified since the same day, with the author's answers that the form has one `cancelled` of its own and that it waits for members of a set too (core [E-First], [W18], [TK9]; surface [U28]), and is read and run in the core text, the oracle and the erased semantics since the same day (oracle section 16.233; RO26, the erased semantics releasing nothing that the statement after a completed await would take where the fault of a member reached its owner in the work of a named boundary, older than the form, found and closed with it), and is read and written in Rails since the same day (oracle section 16.234), and is checked since 17 December (oracle section 16.235), and is compiled since the same day, in a task that is not a member of a set (oracle section 16.236) and in a member task (oracle section 16.237), and the generator of slice 5 writes it and mutates its forms since the same day (oracle sections 16.239 and 16.240)), two built-in views between text and bytes, both in the crate, the bytes of a text as `&bytes(p)` (oracle section 16.215) and bytes read as text by the operation `as_text` (sections 16.216 and 16.218), both in the generated programs of slice 5 since 15 December (section 16.217), and binary heaps for its queues, a generic module of the library since 15 December (`v2/library/heap.rails`, section 16.219; the author confirmed its interface on 15 December; 0.96 to 1.04 of the time of the same generic heap in Rust, and 1.07 to 1.64 times the time of a heap written for one `copy` type in five cases of six, on one machine). The generator measurements are in section 3 of the review.

### Phase Overview

| Phase | Scope | Status | Primary Artifacts |
| --- | --- | --- | --- |
| **Phase 0** | Freeze v1 at `0.306.0` (`v1-final`) | **Complete** | Tag `v1-final`, [`docs/language-reference.md`](docs/language-reference.md) |
| **Phase 1** | Core calculus, $\text{Th}_{\mathbb{Z}}$ fact logic, second-class borrow model, Rails surface syntax, paper corpus, reading & repair test | **Complete** (accepted 20 Nov 2026) | [`docs/v2/README.md`](docs/v2/README.md), [`core.md`](docs/v2/core.md), [`facts.md`](docs/v2/facts.md), [`references.md`](docs/v2/references.md), [`surface.md`](docs/v2/surface.md), [`corpus.md`](docs/v2/corpus.md), [`reading-test.md`](docs/v2/reading-test.md) |
| **Phase 2** | Executable core oracle, erased semantics, differential fuzzer, mutation harness, Rails reader & elaborator | **Exit met for the four slices and the forms used by the paper corpus on 4 December 2026**: the oracle has a test for each clause of slices 1–4 and the generators reach every construct of their slices; the oracle runs the whole paper corpus since 3 December 2026 (all 17 files read and every program runs, the parser and the interpreter last); the generator draws integer limits, checked arithmetic, data equality, bounded recursive calls and boxed recursive data from phase 5 ([review](docs/v2/review.md)) | [`v2/`](v2/), [`docs/v2/oracle.md`](docs/v2/oracle.md), [`docs/v2/review.md`](docs/v2/review.md) |
| **Phase 3** | ROBDD + $\text{Th}_{\mathbb{Z}}$ checker, certificate kernel, counterexamples, canonical Rails formatter, warnings | Exit met for slices 1–4 since 2 December 2026: clause tests held against the oracle, the rewritten library with no filler arm, no stuck run in seeds 1 to 10,000 of each slice, every stuck mutant rejected and 100 accepted mutants of each slice explained. The kernel makes every axiom instance itself and validates certificates from their text. | [`v2/src/bdd.rs`](v2/src/bdd.rs), [`facts.rs`](v2/src/facts.rs), [`kernel.rs`](v2/src/kernel.rs), [`check.rs`](v2/src/check.rs), [`surface.rs`](v2/src/surface.rs) |
| **Phase 4** | Theorem 4 call expansion and direct typed LLVM IR & C ABI backend under erased semantics | Defined roots and awaits run with one ready task. The root and spawned members can each create sets and await callees that create their own sets. The host sees ready members in spawn order across those sets. Roots and spawned members can await nonfaulting host operations. On a host fault, the native backend releases undelivered results in sibling spawn order. A child can be stopped at a host await reached directly or through defined callees, including recursive calls. Stop withdraws a pending request and unwinds the child's live activations, innermost first. A stopped lexical boundary releases its work locals and then its captures. Within each boundary the captures are released in the order written. The ready choice determines whether the child executes its cancelled arm before the owner unwinds (RB9). The host selects the ready root before it unwinds, including when the await is in a callee. A cancelled member releases its arguments and yields. If its request was pending, the host withdraws it before ready tasks are offered. Explicit `cancel pool` withdraws pending cancellable requests in the affected subtree before the owner continues. Once no task is ready, the host chooses a waiting operation. Its completion makes the issuing task ready. The native test harness can replay the order of these completions independently of ready turns. A root can skip or withdraw a cancellable host await and release the arguments it owns. The host can then choose between the ready owner and its children. A direct host `run` returns or delivers a declared fault in the caller’s turn. The caller sees host writes before its contingency runs. Members can borrow owner fields across a defined await and return references to those fields. The host chooses which ready task runs next, including at a nested defined await in the owner or a member (RB9). For slices 1–3, generated programs of slices 1 and 2 agree with the oracle in compiled code since 23 November 2026, and those of slice 3 since 24 November, findings of the review are open, and of the directories under `experiments/` eight are measured (`reference_layout` has no kernel), and since 3 December 2026 all eight are, on an Apple M2, within 1.2× of the same algorithm and representation in Rust, the author's choice of that day (on Linux some cases are over it: review, RB38, open) (`sequence_storage` by `split_off` and `append`, the author's choice of 2 December); the corpus library's rotation in `sequence_storage` stays 1.24 to 1.33 times the same algorithm in Rust, a gap of the compiler, and `stable_ordering` against `sort_by_key` and `ordered_maps` against `BTreeMap` for insert are gaps of the algorithm and the representation. Since 11 December the nine findings of compiled code that the work of phase 5 turned up are each closed with a test (RB24 to RB32), among them a native recursion past the stack, which ends `exhausted` (RB30), and a parameter that borrows a struct is `dereferenceable` since 14 December ([review](docs/v2/review.md)) | [`v2/src/expand.rs`](v2/src/expand.rs), [`v2/src/codegen.rs`](v2/src/codegen.rs), [`v2/tests/backend.rs`](v2/tests/backend.rs), [`v2/tests/backend_slice2.rs`](v2/tests/backend_slice2.rs), [`v2/tests/backend_slice3.rs`](v2/tests/backend_slice3.rs), [`v2/tests/backend_slice4.rs`](v2/tests/backend_slice4.rs) |
| **Phase 5** | Language breadth: numbers, functions, loops as decisions, recursion, closures, recursive data, views | Begun 3 December 2026; **exit not met**. Through oracle, checker and compiled code: limits, recursion, equality on data, `box⟨τ⟩` and checked arithmetic; conversions, `+%` and `+|`, floats and the counted B+tree of maps; conditional expressions, decisions in value position and closures that do not escape; slices, mutable views, the `iterator` trait and `∀`; text ranges, scalar walks and interpolation; the collection library of the eight corpus modules with Powersort, `swap` and `slide`; the settings service on real files and sockets; the select `‽`; string-literal facts ([A3]). Open: the sort, at the slowest place that a linker can give it, is over 1.2× the same algorithm in Rust in 4 of 864 ratios on eight x86-64 machines (22 December, worst 1.271), and the phase 8 application, a port of `beanstalkd`, has a [loopback server](v2/applications/beanstalkd/README.md) with named tubes that passes 62 of the 63 cases of the original's wire tests, over TCP and a Unix socket, with its jobs in memory or in a log that either server reads; the removal of old files is still to come (22 December) ([review](docs/v2/review.md) section 3; [oracle](docs/v2/oracle.md) sections 16.27 to 16.214) | [`docs/redesign-plan.md`](docs/redesign-plan.md), [`v2/library/`](v2/library/), [`v2/applications/settings/`](v2/applications/settings/), [`experiments/collections_review/`](experiments/collections_review/README.md) |
| **Phase 6** | Algebra at compile time: symbolic automata, policies, resource protocols, behavioral contracts | Planned | [`docs/redesign-plan.md`](docs/redesign-plan.md) |
| **Phase 7** | Editor and migration | Planned | [`docs/redesign-plan.md`](docs/redesign-plan.md) |
| **Phase 8** | Evidence: an application of 5,000 to 10,000 lines, a repair benchmark, a reading study | Continuous | [`docs/redesign-plan.md`](docs/redesign-plan.md) |

### Vertical Slices Across Phases 2, 3, and 4 (`v2/`)

Each vertical slice is taken end-to-end through the Phase 2 oracle and erased interpreter, the Phase 3 certificate-producing checker and formatter, and the Phase 4 call expander and typed LLVM IR backend. The cells say what code and tests exist. "Draft" means written and not qualified; what each slice still owes is in section 3 of the [review](docs/v2/review.md):

| Slice | Language Constructs | Clauses | Phase 2: Oracle, Erased & Surface | Phase 3: Checker, Kernel & Formatter | Phase 4: Expansion & Typed Backend |
| --- | --- | --- | --- | --- | --- |
| **1. Scalars and decisions** | `bool`, `u8`..`u64`, `i8`..`i64`, `usize`, pure `function`, `?` tests, `Δ` decisions, `↻` loops, `■` exits, `□` leaves, `↑` again, `⊥` impossible, `⊢` / `⇐` formulas, `outcome` groups, `■ auto`, `forward`, `■ Δ` adapters | `W1`–`W5`, `W7`, `W9`, `H1`–`H4`, `K1`–`K8`, `N1`–`N5`, `P1`–`P8`, `C1`–`C3`, `F3`, `R1`–`R3`, `S1`–`S6`, `I1`–`I6`, `I8`, `I10`, `I13`, `A1`, `A2`, `A7`–`A9`, `J1`–`J6`, `V1`–`V5`, `M1`–`M6`, `Y1`–`Y10`, `G1`–`G10`, `U1`–`U9`, `U13`–`U18`; `X1`–`X3`, `X6`, `X7`, `X9`, `X10` | **Met** — a test for each clause (41 `.core` files, 126 runs, 12 rules, 15 stuck states); the generator reaches every construct; seeds 1 to 10,000 give the same observation in the erased semantics (400,492 runs) | **Exit met** — a test that accepts and one that rejects for each clause, run in the oracle too; no stuck run in seeds 1 to 10,000 (the long campaign the author accepted); every mutant with a stuck run rejected, and 100 accepted mutants explained one by one (the rate the author set); certificates that `vn2 validate` checks from their text; `vn2 format` owns the rails | **Draft** — `vn2 expand` (Theorem 4), `vn2 emit-llvm` and `vn2 emit-c`; 300 generated programs agree with the oracle at both widths of `usize`, at `-O0` and `-O2` (23,456 runs) |
| **2. Data, resources, and faults** | `struct` (`copy` / `drop`), `variant`, `[τ]`, `κ ⇀ υ`, `string`, `len`, `clone`, indexing `p[e]`, unpacking `S {x̄} := e`, usage kinds `copy < drop < must`, moves `▾`, `extern resource` (`on fault release`), captured `outcome⟨K⟩`, `fault`, lexical and named `boundary` / `contingency` / `supervise` | `T1`–`T6`, `O0`–`O6`, `F1`–`F6`, `R4`, `R5`, `I7`, `I9`, `I11`, `I12`, `A3`–`A6`, `M7`, `Y12`, `G4b`, `G7a`, `G12`, `U10`–`U12`; `X2`, `X3`, `X5`, `X8`, `X9` | **Met** — a test for each rule (100 files, 358 runs, 20 rules); the generator reaches all 56 constructs (data, resources, captured outcomes, faults, lexical and named boundaries); 900 generated programs give the same observation in the erased semantics | **Exit met** — as slice 1, with ownership (`[O0]`–`[O6]`), faults and boundaries (`[F1]`–`[F6]`) and the data axioms | **Draft** — 300 generated programs agree with the oracle at both widths and levels (23,432 runs, faults and `terminate n` among them), releasing every allocation |
| **3. Borrows and views** | `&τ`, `&~τ`, payload origins `∈`, `view struct`, borrow tags, place overlap, loop loan liveness | `W5a`, `W6`, `W8`, `W9`, `B1`–`B5`, `L1`–`L5`, `L2a`, `I7`, `I9`, `G4a`; `X4` | **Met** — a test for each rule of the borrows (25 files, 216 runs); the generator writes borrows, views and hosts that lend and write; 900 generated programs give the same observation in the erased semantics | **Exit met** — as slice 1, with the loans (`[L1]`–`[L5]`, `[L2a]`): each clause has a stuck program that is refused beside one that is accepted; the examples of the reference model get their verdicts | **Draft** — 300 generated programs agree with the oracle at both widths and levels (25,736 runs, 29,692 allocations, each released), with hosts lending places of every kind |
| **4. Tasks** | `async control`, `tasks⟨f⟩`, `spawn … into`, `await`, `await next`, `cancel`, `run`, `count`, cancellation & member fault delivery | `W10`–`W12`, `TK1`–`TK7`, `E-Run`–`E-Stop`, `R6`, `G7b`, `U19` | **Met** — the task rules reviewed independently and repaired (RT1 to RT4); a test for each rule (11 files, 95 runs); the generator writes every form of the tasks; schedule-replaying comparison with the erased semantics | **Exit met** — as slice 1, with `[TK1]`–`[TK7]` held against the oracle on the 11 rule files, control by control | **Draft** — since 3 December 2026 the backend compiles every construct of the slice that the checker accepts (RB9 closed): every core file of `v2/tests/slice4` that the checker accepts whole (61 files, 382 runs) and every run of seeds 1 to 300 in the oracle end in compiled code as the oracle's do |

### Paper Corpus Highlights (Phase 1)

Rewriting the 8 v1 collection modules and the 4-module settings service into v2 Rails ([`docs/v2/corpus.md`](docs/v2/corpus.md)) reduced code size by more than half and eliminated all 15 v1 filler arms:

| Corpus Group | v1 Lines | v2 Lines | v1 Labels | v2 Labels | v1 Routes | v2 Routes | v1 Filler Arms | v2 Filler Arms | v2 Proof Lines (`⊢`/`⇐`) | v2 Proven `⊥` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Collections library (8 modules)** | 476 | **231** | 66 | **7** | 72 | **7** | 13 | **0** | 8 | 3 |
| **Settings service (4 modules)** | 635 | **304** | 86 | **18** | 92 | **0** | 2 | **0** | 0 | 2 |
| **New stress programs (3 programs)** | — | **208** | — | **22** | — | **9** | — | **0** | 16 | 0 |

---

## v2 at a Glance: Rails and `vn2`

### Example 1: Arithmetic Proof Obligations and `⊥` Erasure

In [`v2/tests/slice1_surface/spend.rails`](v2/tests/slice1_surface/spend.rails), the test `? used > total → ■ over` establishes `¬(used > total)` on the continuing rail. When `checked_sub` is decided, its `underflow` alternative has contract condition `⇐ a < b`, which contradicts the continuing history. The programmer marks `underflow → ⊥`; the checker proves the arm unreachable and emits a certificate that the kernel validates, and the LLVM backend lowers the arm to `unreachable`:

```text
extern control checked_sub(a: u32, b: u32)
    ■ difference {value: u32} ⇐ a ≥ b ∧ value = a - b
    ■ underflow ⇐ a < b

control spend(total: u32, used: u32) ■ left {value: u32} │ over
│ ? used > total → ■ over
│ Δ checked_sub(total, used): difference {value} │ underflow → ⊥
│ ■ left {value}
╵
```

### Example 2: Decisions, Path Selection, and Guaranteed Cleanup

In [`v2/tests/slice1_surface/show_file.rails`](v2/tests/slice1_surface/show_file.rails), statements on the solid rail `│` run on every history still active, while junctions `╞═` select histories by Boolean combinations of outcomes:

```text
control show_file(filename: u32) ■ auto
│ Δ open(filename)
│ ├ opened {file}
│ ├ not_found → ■ missing
│ └ denied    → ■ failed
│ Δ read(file): data {contents} │ failed
│
│ ┄ Always attempt close, even if reading failed.
│ Δ close(file): closed │ failed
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

### Running the v2 Toolchain (`vn2`)

`v2/` is a self-contained crate with zero external dependencies.

```sh
cd v2
cargo test                                                               # all suites; the backend tests need clang and rustc
cargo run --bin vn2 -- test tests/slice1/*.core tests/slice1_surface/*.rails tests/slice2/*.core tests/slice2_surface/*.rails tests/slice3/*.core tests/slice3_surface/*.rails tests/slice4/*.core tests/slice4_surface/*.rails
cargo run --bin vn2 -- check tests/slice1_surface/*.rails tests/slice2_surface/*.rails tests/slice3_surface/*.rails # typecheck, prove & validate certificates
cargo run --bin vn2 -- check tests/slice1_surface/*.rails --certificates > certificates.txt # write the certificate text
cargo run --bin vn2 -- validate certificates.txt # validate it from the text alone
cargo run --bin vn2 -- format tests/slice1_surface/show_file.rails tests/slice2_surface/show_file_resource.rails tests/slice3_surface/*.rails tests/slice4_surface/*.rails --check
cargo run --bin vn2 -- expand tests/slice3_surface/borrows_and_variants.rails  # Theorem 4 in-place call expansion
cargo run --bin vn2 -- emit-llvm tests/slice3_surface/views_and_loops.rails      # Phase 4 typed LLVM IR ([R1]-[R5])
cargo run --bin vn2 -- emit-c tests/slice3_surface/borrows_and_variants.rails    # C ABI header for borrows, views & data
cargo run --bin vn2 -- run tests/slice1_surface/spend.rails spend 10 4 --arithmetic
cargo run --bin vn2 -- print tests/slice1_surface/show_file.rails        # elaborate Rails and print canonical core form
```

### v2 Code Map (`v2/src/`)

| Module | Responsibility |
| --- | --- |
| [`v2/src/int.rs`](v2/src/int.rs) | Arbitrary-precision mathematical integers for `[E-Formula]`, `[E-Arith]`, and the certificate kernel |
| [`v2/src/syntax.rs`](v2/src/syntax.rs), [`v2/src/text.rs`](v2/src/text.rs) | Core calculus AST, glyph printer, and core reader (`selector ▷ command`) |
| [`v2/src/surface.rs`](v2/src/surface.rs) | Rails and plain-form surface parser (`[Y1]`–`[Y10]`, `[G1]`–`[G9]`), canonical formatter (`[G10]`), elaborator (`[U1]`–`[U15]`), and surface warnings (`[U5]`, `[U17]`, `[U18]`) |
| [`v2/src/typed.rs`](v2/src/typed.rs), [`v2/src/resolve.rs`](v2/src/resolve.rs) | Well-formedness (`[W1]`–`[W9]`, `[T1]`–`[T6]`, `[F5]`, `[F6]`) and bidirectional type resolution (`[C1]`–`[C3]`) |
| [`v2/src/bdd.rs`](v2/src/bdd.rs), [`v2/src/facts.rs`](v2/src/facts.rs), [`v2/src/kernel.rs`](v2/src/kernel.rs) | ROBDD manager, $\text{Th}_{\mathbb{Z}}$ decision procedure (`[S1]`–`[S6]`, `[I1]`–`[I13]`, `[A1]`–`[A9]`, `[J1]`–`[J6]`), certificate kernel (checks lemma steps and the Boolean step; not yet axiom instances, so not yet `[V1]`–`[V5]`), and counterexample builder (`[M1]`–`[M7]`) |
| [`v2/src/check.rs`](v2/src/check.rs) | Phase 3 checker (`[K1]`–`[K8]`, `[N1]`–`[N5]`, `[C2]`, `[O0]`–`[O6]`, `[L1]`–`[L5]`, `[L2a]`, `[P1]`–`[P8]`, `[F1]`–`[F6]`) and impossible-arm warnings (`[U16]`) |
| [`v2/src/expand.rs`](v2/src/expand.rs) | Theorem 4 in-place call expansion of defined controls |
| [`v2/src/codegen.rs`](v2/src/codegen.rs) | Phase 4 typed LLVM IR and C ABI backend under `[R1]`–`[R5]`, structured arm-chain lowering, and native `clang -x ir` differential runner |
| [`v2/src/oracle.rs`](v2/src/oracle.rs), [`v2/src/erased.rs`](v2/src/erased.rs), [`v2/src/differential.rs`](v2/src/differential.rs) | Instrumented operational semantics (§6, borrow tags `[B1]`–`[B5]`), zero-tag erased machine-word semantics (§9), and Theorem 3 differential harness |
| [`v2/src/host.rs`](v2/src/host.rs), [`v2/src/script.rs`](v2/src/script.rs), [`v2/src/rng.rs`](v2/src/rng.rs) | Scripted, checked-arithmetic, and seeded extern hosts (`[E-Extern]`, `[E-Host]`) and `//!` test directive runner |
| [`v2/src/generate.rs`](v2/src/generate.rs), [`v2/src/mutate.rs`](v2/src/mutate.rs) | Core program generators (`valid` writes programs that are valid by construction from their histories and intervals, `template` is one fixed regression program, `free` is random) and single-step stuck-state mutation classifier; [`v2/src/fuzz.rs`](v2/src/fuzz.rs) (`vn2 fuzz`) holds reader, semantics and checker against each other on them |

---

## Villanelle v1 Baseline (`0.306.0`, Frozen at `v1-final`)

The root crate implements Villanelle v1 (`0.306.0`), frozen at tag `v1-final` before the v2 redesign. Its complete specification is in [`docs/language-reference.md`](docs/language-reference.md) and its companion chapters under [`docs/reference/`](docs/reference/grammar.md), with the full 0.46–0.306 checkpoint history recorded in [`docs/language-revision.md`](docs/language-revision.md).

### v1 Highlights

- **Language and verification**: Explicit outcome contracts (`exits`), `delta` routing, path selection labels `[mask]:`, second-class references and origin groups (`from`, `['a]`), traits and generic controls, must-complete resources with protocol state machines, lexical and named fault boundaries (`fault boundary`, `contingency`, `supervise`), and scoped async task execution (`async control`, `defer`, `spawn`, `await`, `cancel`).
- **Backends**: Reference interpreter, generated Rust backend (`--backend rust`), and direct native LLVM 22.1.8 / LLD backend (`--backend llvm`, including direct LLVM Switch-Resume coroutine lowering for async controls).
- **Collections library (`0.1.0`)**: Eight pure Villanelle modules in [`library/`](library/README.md) (`membership`, `search`, `reduction`, `partition`, `sequence_batches`, `traversal`, `ordering`, `ordered_search`).
- **Settings service**: Persistent CLI and concurrent loopback HTTP settings service in [`applications/settings/`](applications/settings/README.md) with typed Rust host adapters.
- **Editor tooling**: Language server (`vnc lsp`), formatter (`vnc format`), contract and outcome-absorption snapshots, path explanations (`vnc explain`), and the VS Code extension in [`editors/vscode/`](editors/vscode/README.md).

### Build and Run v1

For the direct LLVM native backend, set `LLVM_SYS_221_PREFIX` to a static LLVM/LLD 22.1.8 installation. For a Rust-only bootstrap without LLVM, add `--no-default-features`.

```sh
cargo build --locked --release --bin vnc
./target/release/vnc check playground/hello.vn
./target/release/vnc exec playground/hello.vn
./target/release/vnc build playground/hello.vn --release
./playground/build/hello
```

Common `./bin/vnc` commands:

```sh
./bin/vnc check playground/hello.vn
./bin/vnc exec playground/forwarding.vn
./bin/vnc exec playground/collections.vn
./bin/vnc exec playground/port.vn --entry parse_port -- 443
./bin/vnc format applications/settings/server.vn --check
./bin/vnc expand examples/refresh.vn examples/manifest.json refresh
./bin/vnc certify-expansion playground/forwarding.vn playground/manifest.json main > expansion.json
./bin/vnc verify-expansion playground/forwarding.vn playground/manifest.json expansion.json
./bin/vnc protocol playground/read_file.vn playground/manifest.json show_file playground/protocol/read_failed.json
```

Verify the v1 compiler and test suites:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
TELLUR_TEST_BACKEND=rust cargo test --locked --features llvm --test settings_application
TELLUR_TEST_BACKEND=llvm cargo test --locked --features llvm --test settings_application
```

### v1 Code Map

| Location | Responsibility |
| --- | --- |
| `src/syntax.rs`, `src/manifest.rs` | v1 parser, formatter, and trusted type/primitive contracts |
| `src/bdd.rs`, `src/check.rs`, `src/inference.rs` | Symbolic path analysis, typing, coverage, and ownership/borrow checking |
| `src/generics.rs`, `src/generic_controls.rs`, `src/traits.rs` | Concrete layouts, generic definition checking, trait conformance, and static dispatch |
| `src/ir.rs`, `src/verify.rs` | Checked representation, provenance, inspection, and structural verification |
| `src/expand.rs`, `src/runtime.rs` | Region expansion, expansion certificates, and reference execution |
| `src/native.rs`, `src/native/llvm.rs`, `src/native/runtime.rs` | Native Rust & LLVM 22.1.8 lowering, coroutine lowering, and host runtime |
| `src/lsp.rs`, `editors/vscode/` | Language server, diagnostics, hover, and VS Code extension |
| `library/` | Villanelle v1 collections library (`0.1.0`) |
| `applications/settings/` | Persistent CLI and loopback HTTP settings application |
| `playground/`, `examples/`, `tests/` | Interactive examples, conformance cases, and differential test suites |

The project is licensed under [Apache 2.0](LICENSE).
