# Consuming stable partition on Apple M2

The experimental source module classifies each input once, borrowing it while deciding where its owner goes. Both output vectors preserve input order. A zero stops and returns both prefixes, that current element, the untouched suffix and `unclassified`. The Rust baseline consumes a `Vec<u32>` iterator and returns the same owners and ordering. Every run checks all returned elements and the selected outcome. [Source caller](../../examples/partition_batch/main.vn) · [Library contract](../../docs/collections-and-algorithms.md#consuming-stable-partition)

| Workload | Villanelle 0.297 | Rust | Villanelle allocations / reallocations | Requested bytes |
| --- | ---: | ---: | ---: | ---: |
| Empty | 7.88 µs | 41 ns | 19 / 1 | 4,589 |
| Full, 128 items | 325 µs | 2.17 µs | 3,349 / 9 | 418,093 |
| Full, 4,096 items | 30.41 ms | 11.79 µs | 106,517 / 19 | 13,270,445 |
| Stop on first | 24.46 µs | 459 ns | 36 / 2 | 8,234 |
| Stop at index 2,048 | 20.86 ms | 5.13 µs | 53,285 / 11 | 6,639,114 |
| Stop on last | 30.51 ms | 11.63 µs | 106,508 / 20 | 13,271,122 |

Inputs contain ascending values starting at one, replacing the selected stopping element with zero. The pivot is `n / 2 + 1`. The last three rows use 4,096 items. These are medians of 13 shuffled retained trials after one discarded trial, with one consuming operation per process. The timers exclude input construction, decoding, output serialization and verification; short cases include timer noise. LLVM uses the compiler's matching embedded runtime, pinned 22.1.8 default O3 passes and O3 object emission. Rust uses `opt-level=3`. This is a baseline, not a parity claim: the full large partition is about **2,579× slower than Rust**. [Raw timings](results/timings.csv) · [Environment](results/environment.json)

Separate probes attribute calls and heap requests inside the partition. The 8,193 collection calls request 4,558,160 bytes; the 4,096 classifier calls request 3,448,832 bytes in their own ABI work. The two scalar comparisons per item still use generic binary/variant dispatch. Rust makes 20 allocation/reallocation requests totalling 32,736 bytes for a complete large partition, and no requests for the first-item stop. Its `IntoIter` can reuse the untouched input buffer. [Per-operation requests](results/operations.csv) · [Totals and peak storage](results/allocations.csv)

Full-partition peak extra storage is 561,648 allocator-usable bytes for Villanelle and 16,384 requested live bytes for Rust. These differ in allocator size-class rounding. Both are relative to storage live at entry and exclude preexisting input and allocator-internal transient reallocation storage; neither is RSS. Peak-enabled Villanelle probes reproduce the plain request counts and checked outputs.

The current `vector_take` implementation drains the first slot and shifts the remaining flat vector. A full 4,096-item drain therefore requires 8,386,560 suffix-slot relocations. At the measured 136-byte runtime value width this represents **1,140,572,160 bytes of suffix movement**, before argument/result transport and output buffer growth. This count is derived from the drain algorithm and input size, not a hardware traffic counter. Rust's consuming iterator advances a cursor instead of repeatedly shifting a suffix. Both return 16,384 bytes of logical u32 payload on full completion. [Collection implementation](../../src/collection_support.rs)

A separate sample over 40 complete partitions captures 1,467 stacks inside partition, including 1,315 in collection dispatch. Copy routines appear in 444 stacks, including the drain implementation and allocation growth; these categories overlap. The complete LLVM path still dispatches collection access and classifier calls for each item. The next pass will prove a live, effect-free scalar classifier and move an advancing prefix in bulk, retaining the first stopping element's checked route and ordinary execution for effects, resources, tracing and fuel. [CPU counts](results/cpu.json)

The resource fixture separately verifies stable returned ticket identities, effects through the stopping element, and exactly one close for every owner, including a failed close. Original and expanded execution agrees across interpreter and LLVM/Rust. The scalar caller also has 492 backend comparisons across ordinary execution and 40 fuel budgets in both original and expanded forms. The module remains experimental while native performance, stable ordering and fresh-project adoption are completed.

```sh
python3 -B experiments/partition/measure.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/partition-results
```

Use `--alloc-only` to reuse the timing table while collecting per-operation allocation and peak evidence. Temporary executables and runtime extraction are removed on exit. Compiler/LSP/editor inputs are unchanged by this source-library checkpoint.

## Bulk scalar partition in 0.298

Optimized LLVM now proves both advancing branches of an effect-free u32 classifier and the consuming source loop. One runtime call scans the prefix up to the first sentinel, reserves each destination once, and moves that prefix into the two outputs in stable order. The first stopped element still executes the authored classifier, including terminal effects or a fault. A single prefix drain replaces repeated front drains. The ordinary terminal take can still shift its remaining suffix once. A resource element, an effect on either advancing branch, tracing, scripts or a fuel limit retains checked execution.

| Workload | 0.297, paired | 0.298 | Rust |
| --- | ---: | ---: | ---: |
| Empty | 21.46 µs | 21.54 µs | 83 ns |
| Full, 128 | 857 µs | 32.33 µs | 4.92 µs |
| Full, 4,096 | 75.76 ms | 174.25 µs | 24.92 µs |
| Stop on first | 70.83 µs | 55.08 µs | 833 ns |
| Stop at index 2,048 | 56.15 ms | 141.83 µs | 11.04 µs |
| Stop on last | 89.16 ms | 172.21 µs | 25.54 µs |

The complete large partition improves **435×** and remains **7.0× slower than Rust**. The small partition improves 26.5×. Empty input has no improvement. First-stop execution batches no elements and its heap counts are unchanged; do not attribute its timing difference to bulk work. Both 0.297 and Rust were slower than in the preceding baseline run, and the shared machine was under load. Compare variants within this paired run. The same 13 retained shuffled trials and checked outputs are used, with each compiler's own IR and matching runtime. Local tests, release construction and package qualification finished before measurement. [Paired timings](results/0.298-timings.csv) · [Environment](results/0.298-environment.json)

The complete large partition falls from **106,517 allocations and 19 reallocations to 21 allocations and one reallocation**. Requested bytes fall from 13,270,445 to 561,645. The prefix helper allocates two output buffers containing 557,056 bytes of generic values. Peak extra allocator-usable storage changes only slightly, from 561,648 to 559,872 bytes: this pass eliminates repeated shifts and transport, not the output storage. Rust requests 32,736 bytes and has 16,384 extra requested live bytes; its element representation is four bytes versus Villanelle's 136-byte generic value. The peak probes use the same baseline and rounding limits documented above and reproduce ordinary counts and outputs. [Allocation and peak totals](results/0.298-allocations.csv) · [Per-operation costs](results/0.298-operations.csv)

A full advancing prefix no longer shifts any source suffix: it transfers 4,096 generic values once to the outputs, representing 557,056 payload bytes, excluding allocator bookkeeping and loop-terminal transport. This removes the previous 1.14 GB of repeated suffix relocation. This is an algorithmic movement count, not measured hardware traffic. Early stopping retains a checked terminal take and its wide suffix movement. Generic value width, fixed call/outcome transport and that terminal path are the remaining costs.

A separate 6,000-partition CPU profile captures 470 stacks inside the partition. The prefix helper appears in 376, collection dispatch in ten. Joining the two outputs and repeating the operation runs outside the sampled partition. The old collection-dispatch hot loop has been replaced; native payload traversal and output writes now dominate the sampled helper. [CPU counts](results/0.298-cpu.json)

Regression coverage compares original/expanded optimized LLVM with unoptimized LLVM and Rust for stable ordering, sentinel positions, u32 limits, effects on all or only one advancing branch, terminal effects and terminal faults. Sixty fuel budgets and scripted/JSON execution agree byte for byte. A concrete u32 fault fixture preserves activation identities; the generic library itself cannot fault while arbitrary resource owners remain live. ABI cases verify preexisting outputs, aliased/invalid operands and observed-mode fallback. Resource ownership retains the existing ordinary path. Both Linux target packs link the actual new helper to ELF; those binaries were not executed on the M2.

The next library step is the prepared nonrecursive stable merge-sort prototype, followed by representation qualification and fresh-project adoption. The measured remaining gaps stay open during those passes. Repeat this comparison by adding `--previous-vnc /path/to/0.297/vnc` to the command above.

## Villanelle v2: the typed backend (2 December 2026)

The same partition, written in Rails for the v2 crate and compiled by its
LLVM backend, which has no runtime and no generic value: elements are u32 in
the vectors. [`v2/partition.rails`](v2/partition.rails) has three shapes of
it, all checked by `vn2 check` (132 validated certificates) and run in the
oracle and the erased semantics (15 runs). `partition` consumes the source by
`take`, as the generic partition of the corpus library
(`docs/v2/corpus/library/partition.txt`) does. `indexed` reads it by index
and copies the values after a zero into a new vector. `bulk` reads it by
index too, and takes the values after a zero with `split_off`, a bulk
operation that the author added to the core on 2 December 2026 (core,
section 6.6). The classifier of the baseline (below the limit to the left, a
zero stops) is written in place, since the generic library does not compile
yet (review, RS1). [`v2/partition.rs`](v2/partition.rs) is the baseline
above, consuming a `Vec<u32>` through its `IntoIter`.
[`v2/driver.c`](v2/driver.c) calls the compiled module through the C
interface of `vn2 emit-c`, which takes the source by value: the callee owns
it from the call on. The inputs are those of the tables above, and 4,096
pseudorandom values in `1..=4096` with no stop, a new input for each
partition, drawn alike by both programs and the script. Each timing is 256
partitions for 4,096 values (more for shorter inputs), each a call through a
function pointer the compiler cannot see through, consuming an input made
before the timer starts and keeping its results, which are read and freed
after it; every result of every trial is checked against the script's own
partition. The allocations are counted on one more partition by separate
counting binaries, which keep the requested size of every live block on both
sides. Thirteen trials in a shuffled order, the first discarded; medians.
Apple M2, load average 3.6 to 3.5. vn2 was built from `d178e85`, which the
environment file names, with the `take` of the commit that holds these
results (oracle section 16.21). Clang 21 at `-O3 -flto`, Rust 1.97.1
at `-C opt-level=3`; the harness is [`../v2_measure.py`](../v2_measure.py).

```sh
python3 -B experiments/partition/v2/measure.py PATH/TO/vn2 experiments/partition/results/v2
```

| Input | `partition` (`take`) ns | `indexed` ns | `bulk` ns | Rust ns | Ratios | Allocations (`take` / `indexed` / `bulk` / Rust) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Empty | 10.6 | 11.8 | 11.3 | 10.5 to 10.7 | 1.006 / 1.108 / 1.071 | 0 / 0 / 0 / 0 |
| Full, 128 | 508.9 | 485.2 | 496.8 | 501 to 505 | 1.008 / 0.969 / 0.990 | 10 / 10 / 10 / 10 |
| Full, 4,096 | 5,929 | 5,676 | 5,690 | 5,306 to 5,332 | 1.112 / 1.069 / 1.072 | 20 / 20 / 20 / 20 |
| Stop on first | 19.5 | 4,331 | 1,456 | 298 to 304 | 0.066 / **14.25** / **4.882** | 0 / 11 / 1 / 0 |
| Stop at index 2,048 | 2,942 | 5,109 | 3,752 | 3,219 to 3,255 | 0.914 / **1.570** / 1.160 | 10 / 20 / 11 / 11 |
| Stop on last | 5,975 | 5,671 | 5,827 | 5,307 to 5,337 | 1.126 / 1.062 / 1.094 | 20 / 20 / 20 / 20 |
| Random, 4,096 | 16,452 | 17,685 | 17,196 | 16,852 to 17,087 | 0.976 / 1.035 / 1.014 | 21 / 21 / 21 / 21 |

The Rust baseline is timed beside each shape, so each input has three
medians of it; the ratios are against the one measured beside the shape.
[Every case](results/v2/summary.csv), [every trial](results/v2/trials.csv).
Where both programs do the same work they make the same requests: 20
allocations and 32,736 requested bytes for a complete partition of 4,096
values, 16,384 bytes of peak extra live storage, against 106,517 allocations
in 0.297 and 21 in 0.298 above.

The shape of the corpus library is within 1.2× of Rust on every input. Until
2 December 2026 each `take` moved the remaining elements to the front of the
buffer, so consuming 4,096 values moved 8.4 million u32. A complete
partition took 77 times Rust's time then, a stop at index 2,048 92 times,
and random values 24 times (review, RB15; measured on `662acd5`, in the
summary of `e7a1405`). Since then the tail of `take` is the rest of the same
buffer, and a loop that consumes a vector by `take` does what Rust's
`IntoIter` does: one test of the length for each value, and no element
moved. On a stop at the first value it returns the 4,095 values left as the
tail of the source without touching them, where Rust's in-place `collect`
moves them to the front of their buffer: 0.066 times Rust's time there. A
first lowering of the O(1) `take` released the storage as soon as the last
element was taken, with a test of its own in every step; it took 1.267 times
Rust's time on a complete partition of 4,096 values and 1.222 on a stop at
the last (load average 6.1 to 5.7). It was rejected for the lowering that
leaves the storage with the empty tail: 1.138 and 1.128 in a run under a
load of 6.4 to 6.1, and 1.129 and 1.090 in the measurement of `9a3a953`
([both lowerings](results/v2/take-lowerings.csv), the shape of the library
only). Since the
commit that holds these results `take` copies a static vector into a buffer
of its own before its first element, so that the capacity it leaves is one
select (oracle section 16.21). No input here is static, so the copy is never
made, but each step tests for it: in three pairs of runs against the vn2 of
`d178e85` the shape of the library took 1.7 to 3.5% longer (medians of three:
6,007 against 5,909 ns on a complete partition of 4,096 values, 16,376
against 16,083 on random values). Three other lowerings of the copy were
measured and rejected, the copy written into the step (6,794 against 5,941),
one branch for the empty and the static vector (7,682 against 6,158) and the
copy out of line of the calling convention `fastcc` (17,087 against 16,429
on random values) ([every pair](results/v2/static-copy-lowerings.csv)).

On 22 December 2026 `take` was changed to ask first whether the vector is a tail,
with weights on its branches. On x86-64 a complete partition of 4,096 values had
taken up to 1.31 times Rust's time, and takes at most 1.13
([`../phase_four`](../phase_four/README.md), with the forms that were rejected).
The baseline `kept` was added there: a loop in Rust that gives back the rest of its
source, as `take` leaves it, where `collected` moves the rest to a vector of its own.

The indexed shape is within 1.2× wherever it partitions every value (0.97
to 1.11). After a stop it copies the rest one `push` at a time, growing from
4 by doubling, where Rust collects the rest in place: 14.3 and 1.57 times as
long (7.9 and 1.46 under a load of 8.5, on `662acd5`). The `bulk` shape takes
the rest with `split_off`, one request and one `memcpy`. It is within 1.2×
on every input but a stop at the first value (4.88), where `split_off`
copies the 4,095 values into a new buffer of their size and Rust keeps them
in the one they are in. That gap is of the shape: the shape of the library
has none. The table stays as the record of RB6 (review).

On 3 December 2026 a `push` that finds its vector full grows it through a
helper that takes the data, length and capacity as values and is out of
line (review, RB18; oracle section 16.25). Paired with the vn2 of `abfa676`
over five rounds, the shapes that push take less time: the indexed shape
5,331 against 5,731 ns on a complete partition of 4,096 values (1.00 of
Rust's time against 1.08), the `bulk` shape 5,272 against 5,687, the shape
of the library 16,418 against 16,989 on random values; a stop at the first
value, which pushes nothing, is as it was (1,433 against 1,451)
([every round](results/v2/grow-out-of-line.csv), medians). The checks of
RB17 had not made the partition slower than the vn2 of `246be26`.
