# First-match search on Apple M2

Both programs search the same vector of 256 consecutive u32 values. The first three cases use a threshold of 0, 255 or 256. The fallible predicate rejects the reading 127 with an error before the threshold of 255. Each program returns the same element, miss or error and prints the same output.

## Scalar predicate and borrowed hit in 0.291

The optimized synchronous search passes the candidate and threshold to LLVM as two u32 values. The M2 executable compares them with `cmp` and branches with `b.hs`. A proven match forms the loan into the original vector at the successful exit. The compiler emits the source and exit annotations from the checked program, including their dependence on the original owner. A fallible predicate's sentinel goes through the authored control, even when the sentinel equals the threshold. An observable action in the matching predicate or its caller also keeps the checked path.

| Outcome over 256 elements | 0.290 | 0.291 | Rust per search, batched | Search allocations, 0.290 → 0.291 |
| --- | ---: | ---: | ---: | ---: |
| First element | 4.77 µs | 1.69 µs | 0.85 ns | 39 → 13 |
| Last element | 5.81 µs | 2.58 µs | 94.7 ns | 45 → 19 |
| Miss | 3.25 µs | 3.35 µs | 96.0 ns | 17 → 17 |
| Predicate failure at 127 | 6.35 µs | 5.58 µs | 75.2 ns | 40 → 40 |

Both Villanelle compilers built the same fixture at O3. The harness linked each version's generated IR against its own runtime. The medians cover queries two through nine from 25 interleaved trials on Apple M2. The first hit improved in 24 paired trial medians and the last in 23. The miss improved in 11 and the failure in 16. The evidence supports a speedup on hits. Rust throughput uses 1,024 black-boxed searches per timed batch. [Paired timings](results/0.291-paired.csv) · [Per-query allocations](results/0.291-query-allocations.csv) · [Whole-process allocations](results/0.291-process-allocations.csv)

The first hit went from 83 runtime calls to 23, including 11 status checks. Requested heap bytes dropped from 4,387 to 2,731, including two reallocations. The nested predicate call disappears from the successful path. In a separate run of 300,000 first hits checked by the caller, 56 of 106 samples inside the generated search frame were in evidence handling. The surrounding search call and its setup are outside that sampling window and inside the paired timers. The remaining performance work includes transporting the escaping loan and its evidence more cheaply.

To reproduce the interleaved comparison, pass `--compare-ir` with the 0.290 fixture's release IR and `--compare-archive` with its runtime archive. The current fixture still builds through `vnc`. Both versions must accept the same inputs and produce identical results.

## Where a first-element match spends its time in 0.290

The generated search IR was byte-identical across versions. We linked the same O3 object once with each runtime and interleaved them with the Rust comparator on Apple M2. Each cell below is the median of 200 repeated queries (eight queries from each of 25 fresh processes). The Rust column uses 1,024 black-boxed searches per timed batch to resolve the shortest case. It measures hot throughput per search. Individual Rust calls, including timer overhead, are also in the raw data. [Paired timings](results/0.290-paired.csv)

| Outcome over 256 elements | Villanelle 0.289 | Villanelle 0.290 | Rust per search, batched | Search allocations, 0.289 → 0.290 |
| --- | ---: | ---: | ---: | ---: |
| First element | 7.83 µs | 6.00 µs | 1.06 ns | 68 → 39 |
| Last element | 9.13 µs | 7.29 µs | 119 ns | 74 → 45 |
| Miss | 4.33 µs | 3.98 µs | 120 ns | 28 → 17 |
| Predicate failure at 127 | 8.15 µs | 7.96 µs | 88.6 ns | 66 → 40 |

First and last matched faster in all 25 paired trial medians. A miss improved in 20 and predicate failure in 14, so the timing evidence for the failure path is inconclusive. The allocation counts come from a separate run. Each malloc or calloc is charged once, to the innermost active runtime call between search entry and return. A first hit also made three reallocations in both versions. Requested bytes, including reallocations, fell from 7,350 to 4,387. [0.289 per-call counts](results/0.289-query-allocations.csv) · [0.290 per-call counts](results/0.290-query-allocations.csv) · [Whole-process counts](results/0.290-process-allocations.csv)

On the first hit, four evidence annotations previously allocated 22 times and now allocate six times. A checked reborrow can reuse an identical bounded origin list after validating its formation identity and coverage. A single value transfer now takes its validated handle directly. Six stores and two dereferences together went from eight allocations to zero. Collection access went from 13 to nine by moving the incoming loan into the returned element and avoiding temporary dispatch data.

The first hit still makes 83 ABI calls including the outer call and 41 status checks. Four reference formations allocate 12 times. In a separate sampling run of 300,000 first hits, we checked the borrowed value every iteration. Inside the generated search frame, evidence accounted for 460 of 1,904 samples (24%, formerly 36%), collection access for 290, nested call handling for 270 and reference formation for 248. These shares exclude outer call setup and teardown. The Rust arm64 loop loads a u32, compares and returns a pointer into the vector. Villanelle still passes dynamic values with owned paths and origin lists between the candidate, predicate and result. The next experiment is to carry the proven scalar comparison through LLVM and form the full checked borrow once at the successful exit. The ordinary path provides the comparison for scripts, tracing, fuel, faults and origin validation.

## Prefix scanning in 0.289

| Repeated search, median | Villanelle 0.288 | Villanelle 0.289 | Rust |
| --- | ---: | ---: | ---: |
| First element | 6.58 µs | 6.29 µs | 0.041 µs |
| Last element | 2,092 µs | 7.75 µs | 0.166 µs |
| Miss | 2,089 µs | 3.85 µs | 0.166 µs |
| Predicate error at index 127 | 1,093 µs | 6.83 µs | 0.125 µs |

The timer covers the search call, including production of the borrowed result or error. Vector construction, I/O and checking the result are outside the timer. Each fresh process runs nine queries on that vector. The table uses queries two through nine over 25 interleaved trials per case and language. On the first query in each process the 0.289 medians were 31.33 µs, 35.21 µs, 26.75 µs and 32.58 µs, respectively. Rust's first-query medians ranged from 0.042 to 0.166 µs. The shortest Rust calls span only a few timer ticks. Rust black-boxes the collection, threshold and result. The Villanelle driver instruments the two outer generic calls and compiles the IR at O3. Apple M2 arm64, Villanelle LLVM 22.1.8, rustc 1.97.1 at O3. [Previous samples](results/0.288.csv) · [Current samples](results/0.289.csv)

On a single last-match query, the entire Villanelle process made 965 allocation calls and requested 317,528 bytes, down from 51,740 calls and 5,048,538 bytes. Rust made 131 calls and requested 12,931 bytes. In a separate CPU profile of 300,000 successful last-match queries, the caller checked the returned value and wrote output once per process. Of 459 stack samples in the search control, 120 included reference-evidence handling, 68 included the prefix scan and 53 included collection dispatch. The reference evidence connects the returned element to the original vector. Its construction and transfer are the next performance target. [Previous allocation counts](results/0.288-allocations.csv) · [Current allocation counts](results/0.289-allocations.csv)

From the checkout root on arm64 macOS, pass the pinned LLVM tools and the native archive for the corresponding compiler build. The fixture uses the runnable example's manifest.

```sh
python3 -B experiments/first_match/measure.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" "$archive" /tmp/first-match.csv
```

Pass `--allocator /absolute/path/to/probe.dylib` to record whole-process allocation counts in a separate single-query run for each case. [Allocator and CPU probes](../ordered_maps/comparison/README.md) · [Predicate contracts](../../docs/collections-and-algorithms.md#find-the-first-matching-vector-element) · [Original single-query baseline](hot.csv)


To compare runtimes with identical IR, add `--compare-archive /path/to/previous-runtime.a` to the timing command. Both archives must implement the generated ABI. To count allocations inside the search, first build `experiments/first_match/main.vn` with the example manifest and `--release --out /tmp/search`, then run the separate probe.

```sh
python3 -B experiments/first_match/attribute.py /tmp/search.ll \
  "$LLVM_SYS_221_PREFIX/bin" "$archive" /tmp/search-allocations.csv
```

## Villanelle v2: the typed backend (2 December 2026)

The same searches, written in Rails for the v2 crate and compiled by its LLVM
backend, which has no runtime: [`v2/search.rails`](v2/search.rails) is checked
by `vn2 check` (37 validated certificates; no index check is left in the code)
and its 7 runs agree in the oracle and the erased semantics. `find` gives the
first value at or above the limit; `find_valid` does the same but fails on
the reading 127 with the reason `invalid`, as the fallible predicate above
does. [`v2/driver.c`](v2/driver.c) calls the compiled module through the C
interface of `vn2 emit-c`; [`v2/search.rs`](v2/search.rs) is the Rust baseline,
`Iterator::find` and `find_map` as in `search.rs`, one function for each
search. The values are `0, 1, …, n-1`, and the limits are the first value, the
last, one past the last (a miss), or a pseudorandom sequence in `0..=n+1`
drawn alike by both programs and the script. Each timing is 200,000
searches, each a call through a function pointer the compiler cannot see
through; every result of every trial is checked against the script's own
search (the first search's value or reason, and a sum over all of them).
Thirteen trials in a shuffled order, the first discarded; the cells are
medians. Apple M2, load average 4.7 to 5.0; vn2 built at `662acd5` (the v2 crate
is the same at `4620ce6`), the module and the
driver compiled together by Apple clang 21 at `-O3 -flto`, Rust 1.97.1 at
`-C opt-level=3`. The harness is the one every kernel shares,
[`../v2_measure.py`](../v2_measure.py).

```sh
python3 -B experiments/first_match/v2/measure.py PATH/TO/vn2 experiments/first_match/results/v2
```

| Case | `find`, 256 | `find`, 4,096 | `find_valid`, 256 | `find_valid`, 4,096 |
| --- | ---: | ---: | ---: | ---: |
| First value | 1.25 / 1.46 (0.86) | 1.25 / 1.51 (0.83) | 1.54 / 1.70 (0.91) | 1.53 / 1.68 (0.91) |
| Last value | 92.8 / 90.5 (1.03) | 1,232 / 1,244 (0.99) | 64.3 / 62.9 (1.02) | 64.2 / 62.9 (1.02) |
| Miss | 87.1 / 90.6 (0.96) | 1,229 / 1,241 (0.99) | 64.1 / 62.8 (1.02) | 64.4 / 63.1 (1.02) |
| Random limits | 50.4 / 51.0 (0.99) | 624 / 627 (1.00) | 51.6 / 49.7 (1.04) | 63.4 / 62.0 (1.02) |

Nanoseconds per search, Villanelle / Rust (ratio); [every case](results/v2/summary.csv),
[every trial](results/v2/trials.csv). The worst ratio is 1.038 and the
geometric mean 0.973. With a limit above 127 `find_valid` stops at the
reading 127, so its last-value and miss cases read 128 values. Neither
program allocates in a search: the reason of a failure is a static string in
both (in the compiled module a string literal is the text with a capacity of
0, which nothing frees), counted on one search outside the timer. So
`first_match` is within 1.2× of Rust in time, allocations and peak memory on
every case measured.

On Linux `find` over 4,096 values took 1.31 to 1.41 times Rust's time at first
(22 December 2026). The cause was the harness, which linked with `-flto`: its
last passes left the loop an index where an ordinary compilation steps a pointer.
With `-flto=thin` no case is over 1.2 ([`../phase_four`](../phase_four/README.md)).

The module that `vn2 emit-llvm` gives for this program declares no
`%vn2.vec`, which it uses, and clang refuses it (review finding RB14, open:
the backend declares the aggregate types only where the program has a
struct, a variant, an outcome declaration, a boundary, a map or a registered
layout, and the payloads here are borrows). The harness adds the three
declarations to such a module, which changes no code, and
[`results/v2/environment.json`](results/v2/environment.json) records that it
did.
