# A single 31-row descending run

The public case owns 31 rows with distinct strings and compares descending keys with an ascending rule. Its first natural run covers the entire input. Previous counted trials recorded 30 comparisons, 30 row writes, no pending-stack entries, no scratch rows, and zero allocations or frees for both Rails and Rust Powersort. The insertion block receives no entries. Each result in this study retained the source vector and all original row owners. [Frozen counts](../results/initial/counts.csv.gz) · [Earlier residual study](https://github.com/apology-is-policy/villanelle/actions/runs/48840413372)

## Identifying the cost

The ordinary LLVM is the public checked compiler’s emitted importing consumer. Its SHA-256 is `01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6`. The control flow enters preparation once and compares the 30 adjacent pairs in order. It swaps 15 distinct pairs. Each arm of the sort then follows its ordinary scheduler protocol. When the run already covers the input, Rails still finishes the empty pending stack and appends the empty scratch. The AMD Clang 15 object for this path calls the pending control at offset `0x4db` and checks the scratch size at `0x4f4`. Its reversed row exchange combines a 32-byte transfer in one direction with smaller typed transfers in the other. The Rust reverse loop copies full rows in both directions. [Frozen LLVM](https://github.com/apology-is-policy/villanelle/actions/runs/48782893208) · [Original disassembly](https://github.com/apology-is-policy/villanelle/actions/runs/48840413372)

The table gives medians in ns per call on the original EPYC 9V74 with Clang 15.0.7. The public sort, comparator, Rust and data were identical between link orders. The header control calls through the same function-pointer harness and returns the original vector. For the stage measurements, C wrappers call the actual exported Rails helpers. Rust exposes the matching scan prefix, slice reversal and preparation. The values include the individual call overhead. The scan adapters check the returned end and direction within the timed call. Reversal and final owner order are checked outside that interval. The calls run separately; subtracting their medians does not yield time spent in the corresponding inlined blocks.

| Operation | Ordinary object first | Candidate object first |
| --- | ---: | ---: |
| Return the same owning header | 2.54 | 2.54 |
| Rails natural run | 22.57 | 20.91 |
| Rust natural run | 23.94 | 24.12 |
| Rails reversal | 24.90 | 24.80 |
| Rust reversal | 19.32 | 19.13 |
| Rails preparation | 37.56 | 37.60 |
| Rust preparation | 36.81 | 36.70 |
| Ordinary public sort | 44.91 | 44.77 |
| First-run exit in frozen LLVM | 41.66 | 41.78 |
| Rust Powersort with adjacent insertion swaps | 35.32 | 35.50 |
| Rust Powersort with block insertion | 36.40 | 35.91 |
| Rust standard stable sort | 47.51 | 47.20 |

On the same EPYC model with Clang 18.1.3, the natural scan took 21.05–22.32 ns against 24.10–25.47 ns in Rust. Reversal took 24.90–25.60 ns against 19.17–19.75 ns. The complete preparation took 37.91–39.16 ns against 38.02–38.11 ns, and the complete ordinary sort took 42.95–44.50 ns. The first-run exit took 41.39–42.74 ns. The call through an empty driver took 2.27 ns. [Stage study](https://github.com/apology-is-policy/villanelle/actions/runs/48841960559) · [Original-CPU replay](https://github.com/apology-is-policy/villanelle/actions/runs/48842506596)

## Independent reversal control

The study crossed the first-run exit with a separate non-publishing native reversal. It exchanges each of the `(end-first)/2` distinct pairs using copies through one complete temporary row. Calls outside the declared range preserve the previous implementation. The exported candidate was checked on all 47,905 valid intervals of lengths zero through 64, including interior, empty and singleton intervals. Every field and each original owner remained in its expected position.

The complete public sort showed that the isolated reversal gap does not justify this replacement. On the original 9V74 with Clang 15, switching the reversal alone moved the ratios from 1.247 to 1.357 and from 1.246 to 1.213 against block-insertion Rust. On Neoverse-N2 the same two comparisons went from 1.124 to 1.388 and 1.125 to 1.452. The first-run exit alone reached 1.154 and 1.152 on the original EPYC configurations. Earlier Neoverse-V3 measurements showed a link-sensitive reversal of the gain for that first-run exit, 34.83 to 37.10 ns in one placement. [Four-way comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48842506596)

## What an early return changes

An initial checked-source version left the empty generic scratch vector live on the new return. The existing generic resource test rejected it under O5. Moving workspace creation below the early return allowed the public sort of resources and the original fault-release test. This version validated 2,202 consumer certificates. Its compiler output differs from the frozen baseline only in the public sort control. On two EPYC 9V45 assignments, Intel 6975P-C and Neoverse-N2, the 31-row case reached 0.987–1.114× block-insertion Rust over eight configurations. [Generic rejection](https://github.com/apology-is-policy/villanelle/actions/runs/48842990490) · [Checked-source tests and timings](https://github.com/apology-is-policy/villanelle/actions/runs/48843551399)

That performance result has two observable qualifications. At capacity 30 the original operation appends the empty scratch to the 31 sorted rows and ends exhausted. Returning without the append yields 31. Refusing the first `merge_pending` or `schedule_step` activation also ends the original run exhausted. With the early return, those frames are never requested. A second source kept the original empty workspaces and append and restored the capacity outcome, including at capacity 1. It still omitted the two named frames.

For a 70-row input split into two runs, all three versions made two run-time storage requests. Refusing either request exhausted the sort. With no refusal, or after both requests were granted, it returned length 70. There were no storage requests in the 31-row single-run case. The native harness separately counts storage for the input it constructs. The normal host allocator was also observed at the comparator ordinal of each event. At 64-bit usize, a 64-row duplicate-heavy input allocated 64 bytes and 1,024 bytes after comparison 622 and freed both buffers after comparison 681. The stateful comparator changed these ordinals to 320 and 369. All 32 native allocation ledgers per source matched at both widths and both optimization levels. The original C comparator test checked the complete ordered sequence of input owner IDs, including stateful comparisons. [Allocation and comparison events](https://github.com/apology-is-policy/villanelle/actions/runs/48844592350)

The 31- and 70-row calls were bracketed with two cancellable awaits, with a host marker emitted after the sort and before the second await. At both widths the oracle, erased semantics and native execution returned the same cancellation outcomes and traces. At turn 1 the operation stopped before the first host event. At turns 2 and 3 it stopped after the first tick and the marker. Without cancellation, the second tick completed and the caller returned the input length. These are scheduling observations for a synchronous comparator, with cancellation before or after its ordinary sorting call. [Capacity, named-frame, storage and cancellation comparisons](https://github.com/apology-is-policy/villanelle/actions/runs/48844824228)

## Keeping the original scheduler and exhaustion observations

The fourth checked source moves the first-run test ahead of the scheduler loop and leaves both empty workspace initializations in their original position. When preparation spans the whole input, it still calls `merge_pending` and `schedule_step`, reaches the original empty append, and returns the actual owning vector. Its fallback still calls the same repair control, appends scratch, and returns the vector. The consumer validated 2,247 certificates. For all 44 tested capacity, named-frame, heap-refusal and cancellation records, and all 32 allocation/comparator ledgers, its outcomes exactly matched the original. The tests cover the specified concrete host profiles. The extra outer predicate changes the number of intermediate steps. [Qualified source and emitted module](https://github.com/apology-is-policy/villanelle/actions/runs/48845258804) · [Outcomes](outcomes.csv) · [Allocator events](allocations.csv)

On the original EPYC 9V74 with Clang 15.0.7, the 31-row case still missed the per-workload 1.2× target on both placements. The exported ordinary sorter received the same dynamic direction and original string owners. Each of the 36 timed rounds used 256 complete sorts. The table gives ns per sort and the ratio to block-insertion Rust. The two Rust implementations do identical algorithmic work on this input because the natural run covers it. [Clang 15 measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48846078217)

| Complete sort | Ordinary object first | Candidate object first |
| --- | ---: | ---: |
| Public ordinary source | 45.09 ns / 1.220× | 46.45 ns / 1.246× |
| Checked first-run path with original scheduler calls | 44.76 ns / 1.211× | 46.69 ns / 1.252× |
| Directed insertion control | 45.97 ns / 1.243× | 47.39 ns / 1.271× |
| Checked first-run path with directed insertion | 46.16 ns / 1.249× | 47.77 ns / 1.281× |
| Rust with adjacent insertion swaps | 35.84 ns | 37.56 ns |
| Rust with block insertion | 36.97 ns | 37.28 ns |

On the 4,096-row random descending input, directed insertion with the checked first-run path took 1.200153× and 1.201091× its work-matched Rust on that host. With Clang 18.1.3 on the same processor model, the 31-row ordinary sort fell from 1.165×/1.211× to 1.146×/1.189× block Rust, while the directed 4,096-row case took 1.254×/1.264×. Other timed hosts included Intel 6975P-C, Intel 8573C, AMD 7763 and Neoverse-V3. [Clang 18 original-CPU replay](https://github.com/apology-is-policy/villanelle/actions/runs/48845880918) · [Additional processor results](https://github.com/apology-is-policy/villanelle/actions/runs/48845645496)

Keep the existing public sorting source and ordinary row reversal. The isolated reversal is slower than Rust on the original EPYC, but changing its row copies regressed full sorts on other placements and on ARM. The first-run path that preserves the measured outcomes adds source and has mixed results on the original compiler. The single-run and random descending timing misses remain open.

## Reproduction and data

The two Rust Powersorts use the same ordering algorithm and 32-byte owning row. `rust_original` uses adjacent insertion swaps as the public ordinary sorter does. `rust_matched` uses block insertion as the directed diagnostic does. All of these paths have the same 30 comparisons and 30 row writes on the 31-row reverse input. On random or duplicate-heavy inputs their insertion work differs. `rust_std` measures Rust’s stable standard-library sort.

Run `python3 summarize.py > medians.csv` in this directory to reproduce the unrounded-numerator ratios from the archived times. The compressed CSVs retain all measured trials, warm-ups and original batch sizes. The pinned CPU runs followed 36 timed rounds after warm-up. Each small-input median uses 256 sorts per trial with independently owned strings. Input creation, checking ordinals, stable keys, byte identity, owner addresses, vector identity and freeing the owners are outside the timed interval. The standalone scan checks its end and observed direction inside its adapter before returning the original header. The standalone reverse driver verifies the reversed ordinal at each destination after timing. C and native LLVM used `-O3 -march=native`; Rust used `-C opt-level=3 -C target-cpu=native -C panic=abort`. Elapsed time is measured on a pinned logical CPU. [Machine and compiler manifest](hosts.csv)

To repeat the phase and four-way experiments, use the `loop-emitted` archive from the frozen LLVM run linked above. Enter its directory, then run `reverse_run_study/run.sh` or `reverse_run_study/pairs.sh` by absolute path from this checkout. The scripts rebuild both languages and write raw trials and native disassembly. All product changes in these experiments were generated in the disposable measurement directory.

For the checked-source comparison, generate the frozen public module and C header with compiler `61f33cdb7132fd6e2f763b5488b39b9881967d32` and the tracked importing `consumer.rails`. In a disposable checkout of that compiler, run `source_exit.py CHECKOUT peeled`, rebuild, and emit the same consumer to `source.ll`. The two shorter diagnostic forms are `fast` and `preserve`. All variants explicitly reseal the complete source. Run `source_run.sh` in the frozen artifact directory with the selected `source.ll`. Its LLVM comparison requires every other function and global of the public consumer to be byte-identical to the frozen module. The compatible path’s complete module SHA-256 is `ffc925d84613478ff2a362b326250e67df2f45442df2d7d07260899133d22496`. The hosted qualification links contain the exact commands, public source delta and compiler versions. Run `python3 verify_observations.py` to check the four sets of observations.
