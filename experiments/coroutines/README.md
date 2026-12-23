# E2.1: LLVM coroutine experiment

This standalone experiment asks whether Villanelle's checked async controls can be
lowered to LLVM's switched-resume coroutines while keeping the reference
executor's observable behavior. The production backend is unchanged: generated
executables still use the Rust continuation machinery. Nothing here is a
supported compiler feature.

## Contents

| File | Role |
| --- | --- |
| `runtime.c` | Single-thread runtime: FIFO runnable tasks, scripted host operations, round-robin idle readiness signals, sticky structured cancellation, joins, task sets, fault settlement, loan and frame accounting |
| `intrinsics.ll` | `coro_resume`, `coro_destroy` and `coro_done` for the runtime (C cannot name the intrinsics) |
| `cancellation.ll` | [`playground/cancellation.vn`](../../playground/cancellation.vn), the Milestone 5 specimen |
| `sets.vn`, `sets.ll` | A task set whose first completion cancels the remaining members, drained in completion order |
| `fault.vn`, `fault.ll` | A sibling fault while another child's operation is pending |

Each `.ll` file was lowered by hand from its Villanelle source, following the rules in
the header of `cancellation.ll`:

- An async control is a coroutine (`presplitcoroutine`, `llvm.coro.id`/`begin`/
  `suspend`/`free`/`end`).
- Path labels are basic blocks, and `delta` is a switch on outcome codes.
- `spawn` creates a frame that starts suspended. An await of a host operation is a
  handoff (requeue, suspend, then start).
- A join is a loop that suspends while the runtime reports pending.
- A direct await of an async control drives the nested frame inside the caller's
  task.

## Running

The toolchain is pinned to Homebrew `llvm@22` (22.1.4; rustc uses LLVM 22.1.6):

```sh
clang=/opt/homebrew/opt/llvm@22/bin/clang
$clang -isysroot "$(xcrun --show-sdk-path)" -O2 -Wall -Werror -Wno-override-module \
    runtime.c intrinsics.ll cancellation.ll -o cancellation
./cancellation script.txt
```

A script lists host calls in start order as `operation outcome waits [text]`.
[`tests/coroutine_experiment.rs`](../../tests/coroutine_experiment.rs) builds every
specimen at O0 and O2. It derives the script from the same scenario it gives the
reference executor, and requires identical events and process status. It skips
when the toolchain is absent, unless `TELLUR_REQUIRE_COROUTINE_EXPERIMENT=1` is set.

Since 0.234, with the cargo feature `llvm`, the test also builds every specimen with
the LLVM and LLD embedded in `tellurc` (`tellurc llvm-smoke [--release] OUT IN.ll...`).
The C runtime is lowered to IR once by the clang above; the rest happens in-process.

## Evidence

- **Cancellation specimen:** 12 schedules agree at O0 and O2:
  - the slower receive pending when cancelled;
  - both receives completed before the request (the ordinary outcome wins the race);
  - the primary ending early, or answering later;
  - neither answering;
  - three close-failure combinations;
  - an unavailable handle.
- **Task set:** all 64 combinations of three members' readiness delays agree,
  including members that completed before `cancel active;`.
- **Fault:** a sibling fault with the other child's operation pending, or already
  completed, gives the reference events, the fault message and status 1 for six
  delays.
- **Frames:** the runtime allocates every frame and fails if any frame is released
  twice or is still allocated at exit. Frames destroyed while suspended (fault
  settlement) take the same cleanup path as completed frames.
- **Loans:** a frame keeps its borrowed handle until the consuming join.
  - Two mutations of `cancellation.ll` are caught at run time as "loan violated".
    One closes a handle before the borrowing reader is joined; the checker rejects
    the equivalent program with `E_LOAN`. The other skips the cancelled child's join.

## Findings

1. **Frames.** CoroSplit stores every value live across a suspension in the
   heap frame. Examples are `data` held across two joins and the direct-await
   result slots, so no manual frame layout was needed.
   - Frame sizes are identical at O0 and O2: reader, worker, step and gather
     32 bytes; first_answer 56; fetch 72; failing 32, or 24 at O2.
   - Frames never move, so a borrowed reference stored in a frame stays valid
     until the frame is destroyed.
2. **Ownership of protocol state.** Coroutines own only control state.
   Scheduling, readiness, cancellation flags, task sets, completion order and
   fault settlement all stay in the runtime, as the roadmap requires. The lowering
   also never relies on `llvm.coro.destroy` to mean cancellation. Cancellation
   is observed at an operation, and the frame finishes through a declared outcome.
   The frame is destroyed only after its join, or by settlement after a fault.
3. **Optimization.**
   - At O2 the child ramps are inlined into their spawner.
   - CoroElide did not remove the heap allocation of a frame created and
     destroyed by a direct await. The handle passes through the runtime, so this
     is expected.
   - Elision would need frames owned and destroyed in the same function, which
     is a later optimization, not a correctness requirement.
4. **Integration cost.** Rust cannot call the coroutine intrinsics. A production
   lowering therefore needs one of two approaches:
   - Emit LLVM IR for async control bodies directly and link it with the
     Rust-generated executable, keeping the current runtime in Rust behind a C ABI.
   - Emit all of the native program as LLVM IR.

   Either way the LLVM version must be pinned, because coroutine lowering is not
   guaranteed to be compatible across releases. Intrinsic signatures also differ
   between releases: in LLVM 22, `llvm.coro.end` takes a token and returns void.
5. **Not covered by this experiment.**
   - Lowering is by hand, not generated from checked IR.
   - Boundaries and contingency recovery (local settlement that resumes an
     owner) are not covered.
   - The original three specimens do not cover nested direct-await faults; B1.4a below adds this case for both lowerings.
   - There are no live adapters, launch signals or debug information.

## Original E2.1 recommendation (superseded by B1)

**Go, staged.** The coroutine model expresses spawn, joins, task sets, cooperative
cancellation, borrowed captures and fault settlement with the reference schedules
and no hidden semantics. Suggested E2.2 scope:

- Generate this lowering from the checked IR for the async subset these specimens
  use, behind a build flag.
- Keep the Rust runtime and call it through a C ABI.
- Compare against the reference executor with the existing scenario, fuel and
  quota matrices before any production use.


## Frontend frame comparison (B1.4a)

The author selected explicit frontend state machines on 9 November 2026. Release
0.250 measures that model before generated checked-IR lowering. The original
coroutine artifacts remain the comparison baseline; production LLVM still admits
synchronous programs only, and Rust remains default.

`frontend-{cancellation,sets,fault,nested-fault}.ll` contain hand-written typed frames
and resume-state switches, with `frontend.ll` providing the common dispatch header.
There are no coroutine intrinsics in these files. A direct-await frame is a field
inside its parent's struct. Root/spawned frames use the shared runtime's stable bump
arena; the runtime retires frames individually and frees arena chunks after domain
settlement. This bounded experiment uses one 4096-byte chunk per run, not a production
allocator or a claim that arena space is fully utilized.

`nested-fault.vn` and both corresponding lowerings add a fault inside an awaited
child. Cleanup destroys the inline/heap child before its parent. Runtime checks reject
retiring a parent that still owns an inline child, duplicate retirement, unjoined
borrowers and surviving frames/loans. Direct-await entry hands off before the child
starts: the new reference comparison caught that missing handoff in the initial hand
lowerings. The cancellation baseline also spells out that handoff now; its prior
root-only trace could not expose the omission.

The same runtime retains FIFO scheduling, scripted readiness, sticky cancellation,
non-interruptible joins, set completion order and fault settlement in both models.
The 12 cancellation, 64 task-set, 6 sibling-fault and 6 nested-fault schedules match
the reference through clang22 and embedded LLVM/LLD22.1.8, at O0 and O2 (704 executions).
Mutations exercise missing joins and missing/duplicate inline cleanup. These tests
still omit generated lowering, resource destructors inside arbitrary frames, local
boundary recovery, live adapters, launch signals and debug information.

### Reproducing the measurements

```sh
CARGO_INCREMENTAL=0 TELLUR_REQUIRE_COROUTINE_EXPERIMENT=1 \
  cargo test --features llvm --test coroutine_experiment
python3 experiments/coroutines/measure.py --out /tmp/tellur-frame-measurements
```

The measurement script uses `bin/vnc llvm-smoke` and its embedded LLVM/LLD22.1.8
for both models. Homebrew clang22.1.4 only translates the shared C test runtime and
benchmark driver to IR. All inputs, tool versions and hashes are recorded in
[the raw evidence](measurements-0.250.json). The unchanged 0.249 compiler engine was
used before the 0.250 metadata bump. The machine was macOS arm64; these numbers do
not predict other targets or larger programs.

`benchmark.c` runs each scenario 100,000 times per sample, with five samples and
alternating model order. Its monotonic timer excludes process launch, script parsing,
1001 warmup runs and output. It includes runtime reset, allocation/free, scheduling,
scripted operations, hashed event text, result checks and settlement. Every model
produces the same event checksum and status. No compiler/test job was run concurrently
with the recorded serial measurement; ordinary machine activity is not controlled.
The table shows medians, not confidence intervals or general speedup claims.

| Specimen | O0 coroutine / frontend (ns/run) | O2 coroutine / frontend (ns/run) |
| --- | ---: | ---: |
| cancellation | 834.6 / 805.6 | 525.6 / 494.3 |
| sets | 961.3 / 887.5 | 617.0 / 570.6 |
| fault | 517.3 / 387.3 | 248.5 / 230.1 |
| nested-fault | 437.4 / 380.2 | 264.9 / 230.9 |

At O2, live frame bytes (coroutine → frontend) are cancellation 192 → 184, task sets
128 → 160, sibling fault 88 → 112 and nested fault 120 → 144. Direct awaits remove one
separate frame allocation. The coroutine runs request 3–4 heap allocations totaling
88–192 bytes; every frontend run requests one **4120-byte** arena chunk including its
header. These requested sizes exclude allocator metadata, runtime tables and stack
storage. Fewer allocation calls cost more reserved memory in these tiny scenarios.

O2 executable text bytes are cancellation 8148 → 7972, sets 7660 → 7548, fault
7468 → 7440 and nested fault 7800 → 7940. Whole Mach-O binaries are slightly larger
with explicit frames (112–192 bytes in these O2 samples); symbol/link alignment means
binary size and instruction size need not move together. The raw record includes
both levels, every sample and allocation counts/peaks.

Proceed with the accepted frontend model and private async ABI. Measure the eventual
generated lowering again: these results include this C scheduler and its exact
lifetime instrumentation, not the production Rust runtime. Keep the whole-language
parity gate before changing the default backend.

## Villanelle v2: the typed backend (2 December 2026)

The four specimens above, written in Rails for the v2 crate and compiled by
its LLVM backend, against Rust `async fn`s on a minimal single-threaded
executor (the author's choice of 2 December 2026). v2 has no `yield`, and a
task gives up its turn only at an await, so the `yield`s of the v1 specimens
are a host operation, `pause`, whose completion the host orders against the
others. A spawned task is a member of a task set, so each reader of the
cancellation specimen has a set of its own.

- [`v2/sets.rails`](v2/sets.rails): three members tick, and the first done
  cancels the others (3 schedules, 23 validated certificates).
- [`v2/cancellation.rails`](v2/cancellation.rails): two receives on borrowed
  handles, the cancellation of one, both handles closed after the readers
  are delivered (11 schedules, 121 certificates). A failure to close is one
  alternative, without the pair of errors of the v1 specimen.
- [`v2/fault.rails`](v2/fault.rails) and
  [`v2/nested-fault.rails`](v2/nested-fault.rails): a member faults, directly
  or in a control it awaits, while another member's operation is pending
  (2 schedules each, 24 and 25 certificates). Until 2 December the native
  backend refused both ("needs a nonfaulting task-set producer"), and the
  faulting call in their owner as well, so they ran in the oracle and the
  checker only. Since then it stops the owner's ready members and delivers
  a member's fault ([E-MemberFault], RB9, oracle.md 18.37), and both
  compile and are measured.
- [`v2/host_fault.rails`](v2/host_fault.rails): the fault the native backend
  compiles. The host completes the owner's `pause` with a fault while its
  member's tick is pending (2 schedules, 15 certificates).

Each schedule is a `//! run` directive, which the oracle and the erased
semantics run with the host's answers, its choice of the operation that
completes, and the trace of events. The C hosts
([`v2/driver_sets.c`](v2/driver_sets.c),
[`v2/driver_host_fault.c`](v2/driver_host_fault.c),
[`v2/driver_cancellation.c`](v2/driver_cancellation.c), and
[`v2/driver_fault.c`](v2/driver_fault.c) for both specimens whose members
fault) play those schedules through the task interface of `vn2 emit-c`.
[`v2/coroutines.rs`](v2/coroutines.rs) plays them too, under these rules:

- The executor keeps the ready tasks in a FIFO queue.
- An operation completes only when no task is ready, as [E-Turn] of the core
  says.
- A set owns its members: dropping the set drops its members, and a dropped
  operation is withdrawn, with no event.
- `cancel` withdraws a member's cancellable operation, which answers
  `Cancelled`.
- A member of a set that may fault leaves the set when it faults, and its
  fault wakes the owner, which takes it at the await where it waits
  (`unless_fault`). The owner then returns the fault, and dropping its sets
  withdraws a pending operation of a member, as [E-MemberFault] does.

The host's strings and bytes are static on both sides. A Rust reader gets
the number of its handle, since spawned futures are `'static`; the Rails
reader borrows the handle.

Both binaries hash each event as it happens (its operation and alternative,
and a word for each value). On every run of either binary,
[`v2/measure.py`](v2/measure.py) checks four things against the oracle's
trace of the directive: the end, the number of events, the digest of the
counted run, and the sum of the digests of all runs. Eight breaks of the
check are each caught: a wrong event code, a wrong choice and a wrong value
in the C hosts; no withdrawal on `cancel`, a LIFO ready queue and a wrong
text in the Rust baseline; a trace of the oracle shortened; and the script's
own digest changed. Five more for the specimens whose members fault are
caught too: a wrong event code and a wrong choice in `driver_fault.c`; a
fault never delivered and a wrong event code in the Rust baseline; and the
codes of the script given in another order.

Each timing is 200,000 runs of a schedule, each run a call of the root
through a function pointer the compiler cannot see through. A run counts
allocations after a first run, so that the executor's tables are grown.
Thirteen trials in a shuffled order, the first discarded; medians. Apple M2,
load average 6.7 to 8.0; vn2 built at `290a15b`, clang 21 at `-O3 -flto`,
Rust 1.97.1 at `-C opt-level=3`; the harness is
[`../v2_measure.py`](../v2_measure.py). The first measurement of the three
specimens that compiled before, at `662acd5` under a load of 3.0, gave the
same ratios within 0.04.

```sh
python3 -B experiments/coroutines/v2/measure.py PATH/TO/vn2 experiments/coroutines/results/v2
```

| Specimen | Schedules | Villanelle ns | Rust ns | Ratios | Allocations, bytes (V / R) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `sets` | 3 | 156.0 to 161.5 | 286.9 to 299.8 | 0.520 to 0.562 | 1, 48 / 6, 672 |
| `host_fault` | 2 | 32.0 and 40.9 | 122.0 and 143.2 | 0.262 and 0.285 | 1, 32 / 3, 288 |
| `cancellation`, both handles open | 8 | 141.1 to 157.9 | 310.4 to 323.2 | 0.448 to 0.508 | 1, 32 / 8, 704 |
| `cancellation`, an open fails | 3 | 8.77 to 15.08 | 9.49 to 18.52 | 0.815 to 0.924 | 0 / 0 |
| `fault` | 2 | 49.5 and 66.6 | 224.8 and 259.8 | 0.220 and 0.256 | 1, 32 / 6, 568 |
| `nested-fault` | 2 | 65.1 and 83.5 | 220.3 and 252.2 | 0.295 and 0.331 | 2, 152 / 6, 584 |

The results of every case and every trial are in
[`results/v2/`](results/v2/), one directory for each specimen.

The compiled specimens are within 1.2× of the Rust baseline on all 20
schedules, at 0.22 to 0.92 of its time.

- **Frames.** The module keeps a member's frame in its owner's frame: each
  spawn site is a stack slot of a static layout (`%vn2.member.N`). A spawn
  that repeats takes a heap frame instead (`vn2_take_frame`), which no
  specimen here does. The one allocation of a run was the array of host
  handles that the module gave `vn2_pick_waiting` when more than one
  operation was pending. In `nested-fault` a member awaits a defined control,
  whose activation the module allocates (`vn2_activate_3`, 120 bytes): the
  second allocation of its runs. Rust keeps the awaited future inside the
  member's.
- **Since 23 December 2026** the scheduler keeps those handles between the
  host's choices (oracle section 16.658), and the first of the two
  allocations is gone. The lists that let it pass over waiting members cost up
  to 18 ns a run where there are few to pass over. Six hosted machines,
  before and after on each, `experiments/phase_four/exit.py`:

  | Specimen | Time, after over before | Over Rust's | Allocations (V / R) |
  | --- | ---: | ---: | ---: |
  | `sets` | 1.05 to 1.16 | 0.27 to 0.37 | 0 / 6 |
  | `host_fault` | 0.90 to 1.07 | 0.20 to 0.36 | 0 / 3 |
  | `cancellation`, both handles open | 1.03 to 1.14 | 0.31 to 0.42 | 0 / 8 |
  | `cancellation`, an open fails | 0.87 to 1.11 | 0.63 to 1.01 | 0 / 0 |
  | `fault` | 1.05 to 1.12 | 0.24 to 0.33 | 0 / 6 |
  | `nested-fault` | 1.05 to 1.11 | 0.29 to 0.38 | 1 / 6 |

  No task is spawned where an open fails, and the code of those runs is the
  same but for the storage of the scheduler.
- **The Rust baseline.** The executor boxes every spawned future. Each set is
  an `Rc<RefCell<…>>` with a vector of members and a queue of results. Every
  step reaches the executor and the host through thread-locals.
- **No task.** Where no task is spawned (an open fails), the work is three
  host calls or fewer, and the difference is the thread-local's.

What is not measured:

- A Rust program that polls its members in place (`join!` or `select!`, or a
  combinator written by hand) would allocate no frame. That is not a task
  set, with its own cancellation and delivery order.
