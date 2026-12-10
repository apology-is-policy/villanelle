# Fold with an owned accumulator on Apple M2

Villanelle 0.291.0 and Rust 1.97.1 fold the same readings in order. A zero fails with the previous total. An overflowing addition fails with the previous total and a different reason. Reaching the target stops with the new total. Exhaustion returns the last total. Each timed round checks the outcome, total and reason. [Villanelle reducer](../../examples/batch_fold/scale.vn) · [Rust baseline](fold.rs)

| Case | Items visited | Villanelle | Rust | Villanelle malloc/calloc | Realloc | Requested bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Empty | 0 | 2.46 µs | 1.42 ns | 14 | 0 | 2,021 |
| Target on first | 1 | 9.44 µs | 1.51 ns | 86 | 3 | 10,675 |
| Target on last | 256 | 1.688 ms | 168 ns | 32,216 | 513 | 3,244,075 |
| Exhausted | 256 | 1.690 ms | 169 ns | 32,270 | 513 | 3,249,189 |
| Offline | 128 | 843 µs | 90.4 ns | 16,039 | 257 | 1,616,350 |
| Overflow | 2 | 19.5 µs | 2.03 ns | 210 | 5 | 23,233 |

Times are warm medians on arm64 macOS. Twelve shuffled trials per case followed one discarded trial. Each process ran seven rounds and the median uses rounds two through seven. The Villanelle timer surrounds the outer fold call. The Rust timer covers batches of 1,024 folds with inputs and outputs passed through `black_box`. The short Rust times describe batched throughput. Input decoding, vector construction and printing are outside both timers. The Villanelle artifact uses the compiler's embedded runtime, pinned LLVM 22.1.8's default O3 passes and O3 object emission. Rust uses `-C opt-level=3`. [Per-query timings](results/timings.csv)

The full scan visits 1,024 bytes of logical u32 input in each language. Stopping after the first reading has identical allocation counts and bytes for vectors of length 1 and 256. In separate allocator runs Rust made zero heap requests inside every fold. Villanelle's 512 checked additions during the exhausted scan account for 24,576 allocations and 2,401,792 requested bytes. The 256 reducer calls account for another 276,736 bytes in their own ABI work. Counts are exclusive to each innermost operation. Requested bytes sum allocator requests and do not measure peak memory or bytes copied. [Scoped counts by operation](results/timings.alloc.csv) · [Whole-process counts including decoding and output](results/timings.process.csv)

The generated loop dispatches a host primitive for both the weight addition and the index increment. Each call clones its JSON declaration in `declared_primitive` and validates the invocation and outcome. The probe measures that path as a whole. The first runtime experiment is to borrow or cache immutable primitive declarations and compare allocation counts with identical fold IR. Scripted increments, overflow, traced effects and resource completion need to retain their observable behavior. [ABI entry](../../src/native/abi.rs) · [Host primitive dispatch](../../src/native/runtime.rs)

Run on arm64 macOS from the repository root. The driver extracts the matching runtime archive into a temporary cache and writes timing, scoped allocation and process allocation CSVs.

```sh
python3 -B experiments/owned_fold/measure.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/owned-fold.csv
```

## Checked primitive dispatch in 0.292

We linked one optimized fold object against three Darwin arm64 runtimes. The intermediate build changes declaration lookup to borrow the manifest entry. The final build also checks built-in signatures against static slices and compares effect and outcome names in place. Both versions validate the declaration on every live invocation, including calls with legacy outcome spellings.

| Full fold, 256 items | 0.291 | Borrow declaration only | 0.292 |
| --- | ---: | ---: | ---: |
| Allocations in 512 checked additions | 24,576 | 5,120 | 2,048 |
| Bytes requested in those additions | 2,401,792 | 306,176 | 214,528 |
| Allocations in the whole fold | 32,270 | 12,814 | 9,742 |
| Bytes requested in the whole fold | 3,249,189 | 1,153,573 | 1,061,925 |

The baseline spends 38 allocations per addition cloning a JSON declaration. Constructing and comparing the built-in contract takes another six. Each checked addition on this full scan now makes four allocations. Per-call requested bytes fell from 4,691 to 419. The fold still makes the same 512 checked additions, reads the same 256 weights and issues the same number of runtime calls. The allocation probe records 513 additional reallocations across the fold in each version. [Scoped allocation data](results/0.292-allocations.csv) · [Whole-process counts](results/0.292-process.csv)

On the same M2, the warm full scan improved from 1.646 ms to 1.081 ms with declaration borrowing and to 1.004 ms with both changes. Optimized Rust took 166 ns. All twelve paired trial medians improved on last hit, exhaustion, early stop, offline failure and overflow. The empty input visited no primitive and its allocation counts were identical in all builds.

| Case | 0.291 | 0.292 | Rust (batched) |
| --- | ---: | ---: | ---: |
| Empty | 2.35 µs | 2.25 µs | 1.42 ns |
| Target on first | 10.0 µs | 8.00 µs | 1.63 ns |
| Target on last | 1.639 ms | 1.001 ms | 166 ns |
| Exhausted | 1.646 ms | 1.004 ms | 166 ns |
| Offline at item 128 | 821 µs | 503 µs | 90.0 ns |
| Overflow at item 2 | 20.0 µs | 14.1 µs | 2.03 ns |

The timed call excludes argument decoding and output. Rust uses the same workload and batching as the original comparison. Input order and outcome checks cover all timed variants. [Interleaved trial data](results/0.292-paired.csv)

A separate CPU sample ran 1,800 complete folds per runtime and checked every returned total. Primitive dispatch appeared as the innermost ABI call in 1,259 of 2,054 samples inside the baseline fold (61%) and 477 of 1,411 in 0.292 (34%). Collection access, child calls and reference evidence together account for another 377 samples in 0.292. These shares include the callees' work. The remaining scalar-fold performance experiment is to lower a proved live checked addition to native arithmetic while preserving its overflow exit, trace, scripted behavior and fuel accounting. The next collection representation experiment is consuming split/join. [CPU sample counts](results/0.292-cpu.json)

To repeat the paired timings, add `--previous-archive /path/to/0.291-runtime.a` to the benchmark command above. Pass `--borrow-only-archive /path/to/intermediate.a` to include the declaration-only stage. The intermediate uses 0.292's borrowed declaration lookup and 0.291's `contract` and `check_contract` implementations, with the same release runtime flags.

## Direct checked arithmetic in 0.296

Optimized LLVM builds now guard live u32 arithmetic and emit overflow intrinsics for addition, subtraction and multiplication. Division branches around a zero divisor before executing `udiv`. The selected outcome is bound directly, avoiding the temporary argument vector and named result payload. The current manifest contract is checked on every invocation. Scripts, tracing, fuel limits, custom adapters, incompatible declarations and unproved call shapes retain ordinary dispatch. Both modern and legacy outcome spellings are supported.

On Apple M2 the 256-reading exhausted fold improves **18.0%**, from 1.012 ms to 0.830 ms. Optimized Rust takes 166 ns in batches of 1,024 folds. The remaining gap is about **4,994×**: this pass removes arithmetic transport allocations, but the loop still executes generic collection access, child calls and reference/evidence operations for every item. It does not establish Rust parity.

| Case | 0.295 | 0.296 | Rust, batched |
| --- | ---: | ---: | ---: |
| Empty | 2.27 µs | 2.33 µs | 1.42 ns |
| Target on first | 8.46 µs | 7.00 µs | 1.63 ns |
| Target on last | 1.005 ms | 0.817 ms | 167 ns |
| Exhausted | 1.012 ms | 0.830 ms | 166 ns |
| Offline at item 128 | 500 µs | 411 µs | 90.0 ns |
| Overflow at item 2 | 13.8 µs | 13.0 µs | 2.03 ns |

The comparison uses each compiler's own emitted IR and embedded runtime, because lowering changed. Workloads and checked outputs match. There are twelve retained shuffled trials after one discarded trial; the table uses queries two through seven. Compilation, qualification and tests finished before measurement. Empty input shows no improvement. [Raw timings](results/0.296-paired.csv) · [Toolchain and comparison mode](results/0.296-environment.json)

The 512 additions in a full exhausted fold now request **zero allocations**, down from 2,048 allocations and 214,528 bytes. Whole-fold requests fall from 9,742 to 7,694 allocations and from 1,061,925 to 847,397 bytes. Reallocations remain 513. Early-stop requested bytes are identical for one input and 256 inputs, so the unused suffix is not copied. The logical input remains 1,024 bytes and runtime values remain 136 bytes; input traversal and per-element ownership transfers are unchanged. [Per-operation requests](results/0.296-allocations.csv) · [Process requests, including decoding and output](results/0.296-process.csv)

Peak extra allocator-usable storage during the exhausted fold falls from 4,336 to 4,144 bytes. This is relative to storage live at control entry and includes allocator size-class rounding. It excludes preexisting input storage, transient allocator-internal reallocation storage and RSS. A separate probe verifies identical output and request-count rows when peak accounting is enabled. Rust makes no heap requests within these folds. [Peak measurements](results/0.296-peaks.csv)

A separate 1,800-fold CPU sample finds the arithmetic guard inside 93 of 379 fold samples (24.5%). Child calls, collection access and reference evidence remain substantial. The emitted arithmetic is native; repeated manifest checks and generic per-item execution are now the next targets. Prove a scalar fold segment whose guards can be checked once and whose state can remain in LLVM scalars, retaining checked execution for effects, scripts, fuel, failures and resource-bearing states. [CPU sample counts](results/0.296-cpu.json)

Boundary regression cases cover all four operations at zero, u32 limits, exact multiplication limits and division by zero, before and after expansion, against generated Rust and interpreter reports. Separate cases cover scripted overrides, thirty fuel limits, mutable manifest contracts, legacy names and operand ownership on fallback. The existing fold resource and fault suites also pass. The runnable caller remains `./bin/vnc exec examples/batch_fold/main.vn -- 20 0`.

```sh
python3 -B experiments/owned_fold/measure.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/owned-fold.csv \
  --previous-vnc /path/to/0.295/vnc
```

## Scalar advancing prefixes in 0.297

Optimized LLVM builds recognize an effect-free advancing path for a borrowed u32 vector and a u32 accumulator. A single runtime call checks the live arithmetic contract, then carries the index and total as native scalars while reading the existing vector in place. The scalar loop lives in the precompiled Rust runtime. The first sentinel, threshold hit or overflowing addition still executes the authored reducer. Other reducers, resource states, advancing effects, scripts, tracing and fuel limits retain checked execution. Completed child frame and activation identities are accounted for even when their execution is skipped.

| Case | 0.296 | 0.297 | Rust, batched |
| --- | ---: | ---: | ---: |
| Empty | 4.96 µs | 6.33 µs | 2.62 ns |
| Target on first | 15.48 µs | 15.15 µs | 2.81 ns |
| Target on last | 2.469 ms | 18.29 µs | 362 ns |
| Exhausted | 2.430 ms | 6.67 µs | 348 ns |
| Offline at item 128 | 1.254 ms | 15.31 µs | 209 ns |
| Overflow at item 2 | 28.00 µs | 14.69 µs | 3.46 ns |

The full exhausted fold improves **365×** within this paired run. It remains **19.2× slower than Rust**; the terminal-hit case remains 50.6× slower. Empty input regresses about 28%, and first-item termination has no material improvement. Both the previous compiler and Rust ran slower than in the earlier 0.296 experiment: compare variants within this run, not absolute times across runs. The machine was not idle. Compilation and local qualification had finished before the interleaved measurement. Each compiler uses its own IR and matching runtime. Twelve shuffled trials after one discarded trial verify all outcomes, totals and reasons; warm queries two through seven are retained. Rust batches 1,024 black-boxed folds. [Timings](results/0.297-paired.csv) · [Environment](results/0.297-environment.json)

The exhausted fold falls from **7,694 allocations and 513 reallocations to 14 allocations and no reallocations**, with requested bytes falling from 847,397 to 2,021. The advancing-prefix helper allocates nothing. A last-item stop still uses the ordinary terminal reducer and makes 38 allocations plus three reallocations, requesting 5,984 bytes. Rust makes no requests inside these folds. [Per-operation allocation counts](results/0.297-allocations.csv) · [Whole-process counts](results/0.297-process.csv)

Peak extra allocator-usable storage falls from 4,144 to 1,600 bytes on exhaustion. It remains 4,144 bytes for the last-item stop. The probe measures storage above the entry baseline, including allocator size classes; it excludes preexisting input, allocator-internal reallocation transients and RSS. Separate peak-enabled runs reproduce request counts and outcomes. The logical input is still 1,024 bytes and each generic runtime value is still 136 bytes. The prefix reads values in place and removes per-item argument, reference and result materialization; this pass does not compact the input representation. [Peak storage](results/0.297-peaks.csv)

A separate 180,000-fold CPU profile captures only 30 samples inside the now-short fold: 16 in the prefix helper and eight in collection dispatch. This is too small a sample to rank fine-grained costs. The emitted code and runtime disassembly confirm the single helper and scalar loop. Fixed contract/entry/return work, generic storage width and the retained terminal path remain performance targets. The next library checkpoint is consuming stable partition, followed by stable ordering, representation qualification and fresh-project adoption. [CPU counts](results/0.297-cpu.json)

Regressions compare original and expanded controls across optimized LLVM, unoptimized LLVM and Rust. They exercise projected owners, empty/first/last/full scans, sentinel failure, arithmetic overflow, advancing and terminal effects, terminal faults with preserved activation identity, 45 fuel budgets and a scripted sum override. ABI tests additionally cover nonzero state/index, index exhaustion, invalid speculative projections, changed contracts and unchanged owners. Existing must-complete resource folds retain their checked path. The runnable caller remains `./bin/vnc exec examples/batch_fold/main.vn -- 20 0`.

For a paired rerun, use the command above with `--previous-vnc /path/to/0.296/vnc`.

## Villanelle v2: the typed backend (2 December 2026)

The same fold, written in Rails for the v2 crate and compiled by its LLVM
backend, which has no runtime: [`v2/fold.rails`](v2/fold.rails) is checked by
`vn2 check` (31 validated certificates: no index check and no overflow check
is left but the test that the fold itself makes) and its 7 runs agree in the
oracle and the erased semantics. An addition that would pass the largest u32
is the test `weights[index] > 4294967295 - total`, so the kernel needs no
checked arithmetic. The four ends are four alternatives;
[`v2/fold.rs`](v2/fold.rs), the Rust baseline, is `fold.rs` above returning an
enum of the four ends in place of a static reason. [`v2/driver.c`](v2/driver.c)
calls the compiled module through the C interface of `vn2 emit-c`. The cases
are those of the table above at 256 readings, the last and the exhausted ones
at 4,096 too, and pseudorandom targets in `1..=n+1` drawn alike by both
programs and the script. Each case is measured a second time with the Rust
fold called through the C interface that `vn2 emit-c` gives the compiled
kernel (`fold.rs` with `slots`): the vector by reference to its three words
(since 10 December 2026 a slice, by reference to its data and its length),
the end as the result and the total through the slot of the end, which the
caller then reads, as `driver.c` calls the module. Each timing is 200,000
folds, each a call through a function pointer the compiler cannot see
through; every result of every trial is checked against the script's own
fold. Thirteen trials in a shuffled order, the first discarded; medians.
Apple M2, load average 3.3 to 4.3; vn2 built at `662acd5` (the crate is the
same at `4765110`), clang 21 at `-O3 -flto`, Rust 1.97.1 at `-C
opt-level=3`; the harness is [`../v2_measure.py`](../v2_measure.py).

```sh
python3 -B experiments/owned_fold/v2/measure.py PATH/TO/vn2 experiments/owned_fold/results/v2
```

| Case | Villanelle ns | Rust ns | Ratio | Rust through the C interface ns | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: |
| Empty | 1.229 | 1.184 | 1.038 | 1.176 | 1.068 |
| Target on first, 256 | 1.471 | 1.177 | **1.250** | 1.361 | 1.080 |
| Target on last, 256 | 160.3 | 163.5 | 0.980 | 160.3 | 1.000 |
| Exhausted, 256 | 158.0 | 159.5 | 0.991 | 159.8 | 1.017 |
| Offline at 128, 256 | 84.56 | 86.04 | 0.983 | 85.29 | 0.973 |
| Overflow at 2, 256 | 1.787 | 1.764 | 1.013 | 1.764 | 1.037 |
| Random targets, 256 | 88.00 | 87.60 | 1.005 | 88.01 | 1.002 |
| Target on last, 4,096 | 2,469 | 2,513 | 0.983 | 2,498 | 0.999 |
| Exhausted, 4,096 | 2,475 | 2,510 | 0.986 | 2,490 | 0.993 |
| Random targets, 4,096 | 1,281 | 1,249 | 1.026 | 1,250 | 1.006 |

[Every case](results/v2/summary.csv), [every trial](results/v2/trials.csv);
the last ratio of a row is against the Villanelle time measured beside it in
the same trials. Neither program allocates in a fold. Against Rust's own
interface, nine of the ten cases are within 1.2×; the fold that ends at its
first reading is not, by 0.29 ns (1.471 against 1.177). Called through the
interface of the compiled kernel, the same Rust fold takes 1.361 ns, and all
ten cases are within 1.2× (worst 1.080): 0.18 ns of the gap is the interface,
which passes the vector by reference, so that the callee loads its data and
length, and returns the total through memory, where Rust passes the slice and
returns its enum in registers (the end in `w0`, the total in `x1`). The two
loops are alike: for each reading a load, a test for zero, an addition tested
for a carry and a compare with the target, where the compiled control tests
the carry with a `cmn` before its `add` and Rust's `adds` does both; the other
0.11 ns of the gap is not measured apart. The gap stays recorded until the C
interface of an exported control passes a borrowed vector and a small payload
in registers, which is the backend's (review, RB6).

**Corrected on 3 December 2026: the gap is the layout of the loop, not the
interface.** The column "Rust through the C interface" times Rust's fold in a
second loop of `fold.rs`, which costs more than its first; it does not
separate the interface from the loop around the call.
[`v2/layout.py`](v2/layout.py) does: one driver, `driver.c`, linked with four
callees behind the one interface of `vn2 emit-c`, the compiled module, the
module with LLVM's loop rotation held off (`-rotation-max-header-size=0`),
the fold written in C ([`v2/c_fold.c`](v2/c_fold.c)) and Rust's fold
exported under that interface ([`v2/rust_fold.rs`](v2/rust_fold.rs)), beside
`fold.rs` in its own loop. Eleven rounds in alternating orders, medians, every
end, total and sum checked alike; Apple M2, load average 4.5 to 5.4, vn2 at
`9366d62`:

```sh
python3 -B experiments/owned_fold/v2/layout.py PATH/TO/vn2
```

| Case | Villanelle | Villanelle, unrotated | C | Rust behind the interface | Rust |
| --- | ---: | ---: | ---: | ---: | ---: |
| Empty | 1.254 (0.996) | 1.249 (0.992) | 1.250 (0.993) | 1.250 (0.993) | 1.259 |
| Target on first, 256 | 1.562 (**1.243**) | 1.296 (1.031) | 1.564 (1.244) | 1.302 (1.036) | 1.257 |
| Target on last, 256 | 169.1 (1.016) | 171.2 (1.028) | 170.1 (1.021) | 166.0 (0.997) | 166.5 |
| Random targets, 256 | 88.05 (0.983) | 89.22 (0.996) | 87.79 (0.980) | 87.13 (0.972) | 89.59 |
| Exhausted, 4,096 | 2,527 (0.981) | 2,576 (1.000) | 2,605 (1.011) | 2,576 (0.999) | 2,577 |

Times in ns, ratios to Rust in its own loop ([results](results/v2/layout.csv)).
Behind the interface Rust's fold costs 0.045 ns more than in its own loop, not
0.18; a result returned by value and a slice passed in registers, each tried by
hand around the compiled control, changed nothing. What differs is the code of
the loop. LLVM rotates the loop that `vn2 emit-llvm` writes, because its latch,
the block of `↑ more(…)` that computes `position + 1`, does not exit: the test
of the length moves to the bottom, and the end at the first reading is a taken
branch (`b.hs` to `reached`). Rust's iterator loop exits at its latch (`cmp`,
`b.lo` back to the head), so LLVM leaves it as it is and `reached` falls
through. Clang rotates the loop in C as it rotates ours, and gives it the same
time. With the rotation held off the compiled kernel is within 1.04 on every
case, the long ones included. The fix is the backend's: a latch that exits, by
computing the cheap operands of an `↑` that follows a test before the test's
branch; it changes the layout of most loops, so it waits for a measurement of
every kernel it reaches (review, RB6).

**The latch that exits, 3 December 2026.** Computing the operands before the
test's branch did nothing: InstCombine sinks an instruction into the block of
its one use when that block's only predecessor is the instruction's own
block, so `position + 1` went back into the block of the `↑`. The backend now
computes such an operand at the entry of the loop's body, where it has the
same value, since the parameters it reads are not `~` and no statement
changes them (oracle section 16.34). The block of the `↑` then only loads and
stores, LLVM folds it into the block before it, the latch exits, and the loop
stays as written. With that alone `find_valid` of `first_match` took 1.005
to 1.056 times as long: unrotated, the load of the data pointer of the
borrowed vector stayed in the loop, since LLVM moves a load ahead of a test
only from memory it knows it may read. A parameter that borrows a scalar, a
string, a vector or a map carries `align` and `dereferenceable` of what it
borrows since then, and both loads leave the loop. `layout.py` with the two
changes (vn2 built from the checkpoint, eleven rounds, load 3.2 to 4.3):

| Case | Villanelle | Villanelle, unrotated | C | Rust behind the interface | Rust |
| --- | ---: | ---: | ---: | ---: | ---: |
| Empty | 1.249 (1.000) | 1.250 (1.001) | 1.249 (1.000) | 1.249 (1.000) | 1.249 |
| Target on first, 256 | 1.257 (**1.035**) | 1.256 (1.035) | 1.561 (1.286) | 1.283 (1.057) | 1.214 |
| Target on last, 256 | 165.9 (1.010) | 166.2 (1.012) | 166.3 (1.012) | 166.5 (1.013) | 164.2 |
| Random targets, 256 | 86.30 (0.966) | 85.52 (0.957) | 88.14 (0.987) | 88.39 (0.989) | 89.34 |
| Exhausted, 4,096 | 2,544 (0.998) | 2,549 (1.000) | 2,542 (0.997) | 2,539 (0.996) | 2,549 |

([results](results/v2/layout-latch.csv)). The compiled loop is now the loop
that the rotation held off gave, and the fold in C, which clang rotates, is
the slowest. The change reaches the loops of six kernels and the parameters
of all eight, so every kernel was measured against the build before it, four
rounds of its `measure.py --trials 7` with the two compilers alternating
([`latch-pairs.csv`](results/v2/latch-pairs.csv); the rounds of the latch
alone are in [`latch-only-pairs.csv`](results/v2/latch-only-pairs.csv)). The
fold that ends at its first reading takes 1.243 ns where it took 1.555, 1.010
times Rust's time where it took 1.247, and all ten cases are within 1.2×
(worst 1.010). Elsewhere: `first_match` 0.909 to 1.015 of the build before;
`partition`, `sequence_storage`, `stable_ordering`, `ordered_maps` and
`coroutines` 0.91 to 1.03, but for a partition that stops at its first value
(21.7 to 23.7 ns, 0.075 times Rust); and `ordered_bounds`, whose IR differs
only by the attributes, 0.91 to 1.04 but for `lower_bound` and `upper_bound`
at 4,096 values, 1.04 to 1.09. Their loop is the same instruction for
instruction, at another address: built with every block aligned to 64 bytes,
so that both loops start at the same address, the two compilers are within
0.98 to 1.02 of each other on those cases
([`placement-latch.csv`](../ordered_bounds/results/v2/placement-latch.csv)).
The search in the shape of `partition_point` stays within 1.2× of Rust on
every case (worst 1.104). The gap of this kernel is closed (review, RB6).

Since 10 December 2026 compiled code passes a shared borrow of a vector as a
slice, its data and its length, and the C interface gives a slice by
reference to those two words (review RB23); `driver.c`, `c_fold.c`,
`rust_fold.rs` and the `slots` mode of `fold.rs` pass one. The C entry of the
fold loads the data and the length from the same offsets as before, and
clang at `-O3` gives the module of the fold the same machine code,
instruction for instruction, as the module of `a41aeb1`.
