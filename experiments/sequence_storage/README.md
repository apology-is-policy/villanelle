# Consuming split and join on Apple M2

The source prototype consumes both inputs to join and consumes the source to split. An invalid split returns the original vector. On success, every element belongs to exactly one returned vector, in its original order. The runnable batch example moves a prefix of pending request IDs to the back. [Source controls](../../library/sequence_batches.vn) · [Caller](../../examples/rotate_batch/main.vn)

The storage experiment compares Rust's flat `Vec<T>`, its consuming `IntoIter<T>` as a moving-start baseline for front draining, and an exclusively owned relaxed radix tree. Both split/join implementations reuse an entire owner at an empty boundary. The tree has 32-wide leaves, prefix-size tables, a radix estimate for indexing and 16–32 slots per non-root node. It repairs boundary occupancy during split and join. The prototype uses unique ownership, Vec-backed nodes and immediate boundary repair. Persistent snapshots, focused tails and a hybrid regular-node layout require further experiments. The original RRB work describes cumulative sizes and rebalancing for efficient concatenation. [Bagwell and Rompf](https://hypirion.com/pdf/RMTrees.pdf) · [Prototype](tree.rs)

## Timings

Rust 1.97.1, `-C opt-level=3`, arm64 macOS on Apple M2. Each cell is the median of 13 shuffled trials, after one discarded trial. The table reports microseconds for a complete workload on 65,536 elements.

| Workload | Flat, 8-byte items | Tree, 8-byte items | Flat, 64-byte items | Tree, 64-byte items |
| --- | ---: | ---: | ---: | ---: |
| Append all items | 77.2 | 1,131 | 598 | 1,838 |
| Scan all IDs | 6.75 | 126 | 55.3 | 159 |
| Pseudorandom index, N reads | 68.9 | 1,447 | 149 | 1,810 |
| Split and rotate, 128 times | 1,906 | 296 | 17,500 | 323 |
| Join 256-item batches | 50.4 | 155 | 508 | 146 |
| Drain from the front | 300,783 | 39,758 | 2,300,995 | 42,079 |

The moving-start flat buffer drained all 65,536 items in **32.0 µs** for 8-byte items and **126 µs** for 64-byte items. It made zero allocation requests during the drain. Its original allocation stays live until the iterator is dropped.

For 128 repeated splits and joins, the tree leads by **6.4×** at 65,536 eight-byte items and **54×** at 64-byte items. At 128 items the flat vector leads, taking 29.3 µs against 93.7 µs for eight-byte items. At 4,096 eight-byte items the pair takes 293 µs and 209 µs. For joining pre-existing batches, the tree wins on large records and pays overhead on small records.

Each process constructs its inputs before timing, except in the append workload. Scan and index read the ID word of each record. Full records move in append, split/join and drain. Every run verifies sequence order and all words in every surviving record, or the final drain checksum. Input/output go through `black_box`. Short, single-scan timings are subject to clock granularity and cache state. [Raw timings](results/timing.csv) · [Workloads](main.rs)

## Allocation and element movement

Separate instrumented builds count allocator calls, requested bytes, peak extra live bytes, explicit payload transfers and elements exposed to buffer growth. Metadata and child-pointer movement are outside the payload counter. Growth exposure records how many live elements *could* move if realloc cannot extend in place. It is separate from explicit moves.

For the 128 split/rotate operations on 65,536 eight-byte items:

| Measurement | Flat | Tree |
| --- | ---: | ---: |
| Allocator requests, including realloc | 254 | 3,011 |
| Cumulative requested bytes | 115,172,208 | 946,496 |
| Peak extra live bytes above input storage | 1,051,216 | 1,168 |
| Explicit element transfers | 8,323,072 | 3,855 |
| Elements exposed to buffer growth | 4,082,752 | 949 |

The tree reduces payload traffic while allocating more small nodes. Its single-item front drain currently requests 632,181 allocations and 231 MB cumulatively for 65,536 eight-byte items. That cost follows from repeatedly splitting and rebuilding the left boundary. The moving-start buffer advances through its allocation.

Appending 65,536 eight-byte values peaks at 524,288 extra live bytes for the flat vector and 1,566,656 for the tree. These measurements support further tree work for workloads dominated by rearranging large batches. Append, scans, random access and front drains each favor the flat storage or cursor baseline in this experiment. [All allocation and movement counts](results/counts.csv)

## Complete Villanelle operation

The runnable source uses the existing checked `vector_take` and `vector_push` operations. A second comparison times only the outer split and join calls in its LLVM O3 build and checks the returned IDs. It uses u32 elements in Villanelle and both Rust baselines.

| Rotate the first N/3 items to the end | Villanelle 0.292 | Rust flat | Rust tree |
| --- | ---: | ---: | ---: |
| N = 128 | 161 µs | 2.38 µs | 1.79 µs |
| N = 4,096 | 18.24 ms | 4.92 µs | 3.67 µs |

The Villanelle 4,096-item case makes 43,722 malloc/calloc requests plus 12 reallocations and requests 4,321,924 bytes. Rust flat makes two allocator requests totalling 32,772 bytes. The tree makes 17 totalling 4,320 bytes. The source loop's repeated front extraction shifts the flat collection's remaining elements. Native bulk split/join is the next compiler target before comparing the candidate representation through the same controls. [Native timing data](results/native.csv) · [Native allocation data](results/native-alloc.csv)

Original and expanded interpreter, LLVM and Rust execution agree on normal, empty, boundary and invalid splits. Resource tests return each opaque handle exactly once. The checker rejects discarded resources and consuming a vector while a returned element loan remains live. The tree tests rotate non-Clone owners, check one destruction per owner, audit node occupancy and size tables, and exercise a forest of interleaved append/split/join operations. [Module tests](../../tests/modules.rs)

## Native bulk transfer in 0.293

Optimized LLVM builds recognize a complete iteration that takes the front item from an owned vector and appends it to another owned vector. A comparison with the destination length can bound the transfer. The runtime moves the entire proven prefix in bulk. The original graph handles the final bound or empty outcome. Resource owners keep their destination. A loop with iteration effects retains checked execution, as do traced, scripted and fuel-limited invocations.

A fresh same-session comparison used the installed 0.292 compiler and the packaged 0.293 compiler, each in its own batch of 13 shuffled trials after one discarded trial. Rust was rebuilt with the same settings. These are complete u32 rotations, timing the two outer controls.

| Items | Villanelle 0.292 | Villanelle 0.293 | Rust flat in the 0.293 batch | Rust tree |
| --- | ---: | ---: | ---: | ---: |
| 128 | 152.5 µs | 31.9 µs | 2.29 µs | 1.88 µs |
| 4,096 | 17.17 ms | 62.6 µs | 4.79 µs | 3.08 µs |

The 4,096-item rotation improved **274×**. It still takes **13.1×** the Rust flat baseline. Its 43,722 malloc/calloc requests fell to **42**, reallocations fell from 12 to **3**, and requested bytes fell from 4,321,924 to **197,302**. The allocation count now stays constant between 128 and 4,096 items. Generic value storage, bulk payload movement and control-call transport remain candidates for the next profile. Short single-operation measurements vary with clock granularity and cache state.

The LLVM regression compares original and expanded programs with and without iteration effects, empty and nonempty inputs, valid boundaries and invalid positions, live and scripted execution, and 65 fuel limits. The ABI regression covers resource tokens and bounds both below and above the initial destination length. The existing collection ownership and module conformance tests also pass. [0.292 timings](results/native-0292-paired.csv) · [0.292 allocations](results/native-0292-paired-alloc.csv) · [0.293 timings](results/native-0293.csv) · [0.293 allocations](results/native-0293-alloc.csv)

## Where the remaining batch time goes

The next profile confirms `size_of::<V>() == 136` on this arm64 host, compared
with four bytes for `u32`. A plain 136-byte record performs similarly to the
runtime enum. The split allocates 1,365 values at 4,096 inputs: **185,640 bytes**,
or 94.1% of the complete operation's 197,302 requested bytes. Join reuses the
original buffer's capacity. The other ABI requests total 11,662 bytes at both
128 and 4,096 inputs.

Timing the bulk calls separately in 0.293 attributes about 31 µs to transfers
and 24 µs to the remaining control work at 4,096 inputs. This instrumentation
adds clock reads, so its totals are not substituted for the uninstrumented
comparison above. A separate repeated-call CPU sample found 378 of 470 samples
inside bulk transfer: 252 in `memmove` and 124 in Rust's `extend_trusted` loop.
The caller's checked loop is excluded from these sampled stacks. Small batches
spread their remaining cost across call transport, allocation, locals, length,
comparison, reference evidence and terminal outcomes.

The isolated kernel comparison uses the actual runtime enum, a fully checked
136-byte plain record, and Rust `u32`. Inputs are created before timing and every
output element is checked afterwards. Each result is a median of 13 shuffled
trials after one discarded trial. “Repeated” averages 256 operations in one
process, with fresh input storage for each operation. Runtime-matching O2,
debug assertions and overflow checks are enabled. An O3 build gives similar
results. Allocation instrumentation runs separately.

| 4,096 runtime values | One operation | Repeated, per operation | Requested bytes |
| --- | ---: | ---: | ---: |
| Existing prefix drain/extend, then append | 31.0 µs | 19.3 µs | 185,640 |
| Contiguous prefix copy, then append | 25.4 µs | 14.5 µs | 185,640 |
| Split off suffix, then extend | 41.9 µs | 9.61 µs | 1,114,248 |
| In-place rotation | 27.0 µs | 27.7 µs | 0 |

The scalar prefix kernel takes 1.42 µs once and 0.335 µs in the repeated process.
The backing payload width remains a substantial gap. The suffix strategy wins
in the repeated process but requests six times the memory and loses on a single
operation. In-place rotation is a diagnostic comparison: it does not implement
the two independent split and join calls.

Generated arm64 assembly shows the old large-value extension looping over
136-byte loads and stores. The contiguous candidate uses one prefix `memcpy`
and one suffix `memmove`, followed by the existing append. Both prefix kernels
explicitly transfer 5,461 elements, or 742,696 payload bytes, at this size; the
candidate changes how the prefix is copied, not its ownership or volume.
Regression checks cover non-Clone owners with 128-byte alignment, every split
position up to length 32, populated and empty destinations, spare capacity,
zero-sized destructors, invalid bounds, and exactly one destruction per owner.

The released 0.294 runtime was then compared with 0.293 using **identical LLVM
IR and the same timed object**, linked separately to each runtime archive.
Both executables and the Rust baselines were shuffled together for 13 measured
trials after one discarded trial. This controls for the differences between
separate benchmark batches.

| Complete rotation | Runtime 0.293 | Runtime 0.294 | Rust flat |
| --- | ---: | ---: | ---: |
| 128 u32 items | 29.92 µs | 30.42 µs | 2.25 µs |
| 4,096 u32 items | 59.50 µs | 54.75 µs | 4.63 µs |

The large operation improves **8.0%**. There is no small-batch improvement in
this run. Both versions still request 42 allocations and three reallocations;
the large request volume remains 197,302 bytes. The remaining large-case gap
is **11.8×** against Rust flat storage. The next targets are temporary reference
formation and control transport, alongside the established checked-arithmetic
fold gap. Payload width remains open before selecting a tree representation.
In the follow-up 0.294 CPU sample, 292 of 366 large-batch samples remain inside
bulk transfer. The old extension loop disappears from the sampled leaves;
the platform memory-copy routine now dominates the remaining payload work.

[Isolated timings](results/layout.csv) · [Allocation and peak memory](results/layout-alloc.csv) ·
[Compiler settings](results/layout-environment.json) · [0.293 transfer timing](results/transfer-time-0293.csv) ·
[0.293 CPU sample counts](results/batch-cpu-0293.json) ·
[0.294 CPU sample counts](results/batch-cpu-0294.json) ·
[Identical-IR runtime comparison](results/native-0294-paired.csv) ·
[Paired allocation counts](results/native-0294-paired-alloc.csv)

## Fresh collection length reads in 0.295

LLVM now reads a collection's length directly when its operand is a fresh
borrow of an owned place and its checked origin is exactly that place. The
read retains the frame, slot, projection, collection-type and u32-range checks.
It needs no temporary reference or reference evidence. Received loans,
indirect places, guarded origins and more complex dependencies keep their
ordinary lowering. Length queries also validate generic type shape without
allocating owned type strings or a temporary argument vector.

The same rotation comparison interleaves 0.294 and 0.295 with the Rust
baselines. Here each compiler supplies its own LLVM IR because the lowering
changed. Every executable verifies the same rotated IDs. The median of 13
shuffled trials, after one discarded trial, is:

| Complete rotation | Compiler 0.294 | Compiler 0.295 | Rust flat |
| --- | ---: | ---: | ---: |
| 128 u32 items | 28.63 µs | 21.46 µs | 2.13 µs |
| 4,096 u32 items | 56.92 µs | 44.71 µs | 4.58 µs |

The improvements are **25.0%** and **21.5%**. The large-case gap remains
**9.75×**. Allocation requests fall from 42 to **34**, reallocations from three
to **two**, and requested bytes from 197,302 to **195,608**. Both direct length
calls make zero allocation requests. Join's allocation profile is unchanged.
The payload still occupies 136 bytes per element and moves the same 742,696
bytes; this pass removes temporary reference and parsing work.

A separate peak probe tracks live allocator-usable bytes relative to each
control's entry. For the large split, peak extra live storage falls from
202,656 to 202,016 bytes; join remains 1,216 bytes. At 128 items the split falls
from 12,192 to 11,552 bytes. These figures include allocator size-class rounding,
exclude input storage already live at entry, and exclude allocator-internal
reallocation transients and RSS. They are not summed across controls. Enabling
peak accounting preserves every request-count row from the ordinary probe.

Regression coverage compares authored and expanded LLVM execution with Rust
and the interpreter, including 25 fuel cuts, effects and received borrows.
Direct ABI cases preserve opaque owners and match the original projection and
invalid-slot/type errors. Differential parser cases include nested generics,
array-size boundaries, malformed delimiters, whitespace and UTF-8. The existing
split/join, collection, origin and resource cases remain part of qualification.
The owned fold contains no length expression, so its checked-arithmetic gap is
unchanged and its existing evidence is retained for the next pass.

[Paired timings](results/native-0295-paired.csv) ·
[Compiler settings](results/native-0295-paired-environment.json) ·
[Allocation requests](results/native-0295-paired-alloc.csv) ·
[ABI attribution](results/length-0295-abi.json) ·
[Peak live storage](results/native-0295-peaks.csv)

## Complete join call transport in 0.302

The same whole-control proof used by stable ordering removes join's temporary
child context and terminal transport. The paired M2 rotation preserves each
compiler's own IR and runtime and times the entire split and join calls. The
measurement shim wraps the new summary ABI directly, so the optimized join remains
inside both the timed and allocation scopes. All result elements are checked.

| Complete rotation | 0.301 | 0.302 | Rust flat |
| --- | ---: | ---: | ---: |
| 128 u32 items | 22.33 µs | 18.04 µs | 2.250 µs |
| 4,096 u32 items | 50.21 µs | 45.08 µs | 4.833 µs |

The medians improve 19.2% and 10.2%, with a remaining **9.33×** large-case gap.
The separate owned relaxed-tree baseline takes 3.292 µs at 4,096 items; it remains
representation evidence, not the production Villanelle path. Shared-host timings
include outliers and should be compared only within this paired run.

Rotation requests fall **34 → 26 allocations**, with two reallocations unchanged.
Large-case requested bytes fall **195,608 → 194,383**. Join alone falls from ten
to two allocations, 1,367 to 142 requested bytes, and **1,216 → 144 peak extra
usable bytes**. Split remains 24 allocations, two reallocations and 202,016 peak
extra usable bytes. Per-control peaks are relative to entry and must not be summed.
The probe verifies that peak accounting leaves ordinary request counts unchanged.
Payload movement remains 742,696 modeled bytes at 136 bytes per generic value.

Source-level resource, origin and original/expanded native behavior tests pass;
scripted, traced and fuel-limited joins retain their original callback. Remaining
storage width, buffer movement and split transport are measured performance work.
[Timings](results/native-0302-paired.csv) ·
[Allocations](results/native-0302-paired-alloc.csv) ·
[Peak storage](results/native-0302-peaks.csv) ·
[Environment](results/native-0302-paired-environment.json)

## Villanelle v2: the typed backend (2 December 2026)

The complete rotation above (split before n / 3, join the suffix and the
prefix), written in Rails for the v2 crate and compiled by its LLVM backend,
which has no runtime and no generic value: elements are u32 in the vectors.
[`v2/rotate.rails`](v2/rotate.rails) has three shapes of it, all checked by
`vn2 check` (131 validated certificates) and run in the oracle and the erased
semantics (15 runs, the empty, boundary and invalid splits among them).
`rotate` splits and joins by `take`, as the corpus library
(`docs/v2/corpus/library/sequence_batches.txt`, generic there) does.
`indexed` copies each part by index with `push`. `bulk` splits with
`split_off` and joins with `append`, the bulk operations that the author
added to the core on 2 December 2026 (core, section 6.6), as the baseline
does with Rust's `split_off` and `extend`. [`v2/rotate.rs`](v2/rotate.rs) is
the flat baseline above (`flat`), and the algorithm of `rotate` written in
Rust (`same`: the split takes the prefix from the front of the source's
buffer and keeps the rest in place, as `take` does, and the join pushes onto
the suffix). [`v2/driver.c`](v2/driver.c) calls the compiled
module through the C interface of `vn2 emit-c`. The inputs are 0..n for the
n above, and none and 65,536 values too. Each timing is 256 rotations for 4,096 values (scaled to the
length), each a call through a function pointer the compiler cannot see
through, consuming an input made before the timer starts; every result of
every trial is checked against the script's own rotation. Thirteen trials in
a shuffled order, the first discarded; medians. Apple M2, load average 3.7
to 3.6. vn2 was built from `d178e85`, which the environment file names, with
the `take` of the commit that holds these results (oracle section 16.21).
Clang 21 at `-O3 -flto`, Rust 1.97.1 at `-C opt-level=3`; the harness is
[`../v2_measure.py`](../v2_measure.py).

```sh
python3 -B experiments/sequence_storage/v2/measure.py PATH/TO/vn2 experiments/sequence_storage/results/v2
```

| Values | `rotate` (`take`) ns | `indexed` ns | `bulk` ns | Rust flat ns | Ratios | Allocations (`take` / `indexed` / `bulk` / Rust) |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 5.40 | 5.27 | 5.11 | 5.14 to 5.31 | 1.025 / 1.026 / 0.961 | 0 / 0 / 0 / 0 |
| 128 | 233.9 | 487.8 | 131.2 | 131.8 to 133.1 | **1.774** / **3.666** / 0.995 | 5 / 11 / 2 / 2 |
| 4,096 | 2,471 | 4,223 | 1,986 | 1,981 to 2,058 | **1.247** / **2.052** / 0.982 | 10 / 21 / 2 / 2 |
| 65,536 | 33,633 | 35,987 | 18,411 | 18,785 to 19,318 | **1.741** / **1.897** / 0.980 | 14 / 29 / 2 / 2 |

The shape of the library against the same algorithm in Rust (`same`), which
makes the same allocations and requests the same bytes:

| Values | `rotate` ns | Rust, the same algorithm ns | Ratio | Allocations (each) |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 5.45 | 4.74 | 1.149 | 0 |
| 128 | 233.4 | 232.0 | 1.006 | 5 |
| 4,096 | 2,515 | 2,046 | **1.229** | 10 |
| 65,536 | 33,122 | 26,409 | **1.254** | 14 |

[Every case](results/v2/summary.csv), [every trial](results/v2/trials.csv).
The `bulk` shape is within 1.2× of Rust on every input, with the same work:
2 allocations and 32,772 requested bytes for 4,096 values, as Rust's
`split_off` and `extend` make, each part copied once with `memcpy`. The
shape of the library took 126 times Rust's time on 4,096 values while each
`take` moved the rest of the vector (review, RB15; measured on `662acd5`, in
the summary of `48c9eb9`), and 2.18 times with the O(1) `take` (`af8ce96`).
Its split leaves the suffix in place as a tail and takes only the n / 3
values of the prefix; its join pushes onto the suffix, then takes and pushes
the prefix value by value. Timed against the same algorithm written in Rust,
it took 2.32 times as long at 4,096 values, so most of that was the code the
compiler made, not the algorithm, and two causes were found. The tail that
the join pushes onto was copied into a new buffer, written for the first
time in each rotation; since `d178e85` it moves to the front of the storage
it holds (oracle section 16.20). The capacity of what `take` leaves was two
selects on the one it was given, a chain of three cycles in each step; since
the commit that holds these results a static vector is copied on its first
`take`, and the capacity is one select (section 16.21). Paired with the vn2
of `d178e85` in the harness, the rotation of 4,096 values took 3,170 and
3,225 ns, and takes 2,601 and 2,515. It takes 1.23 times the same algorithm
in Rust at 4,096 values and 1.25 at 65,536, and 1.01 at 128; the 1.25 to
1.77 times Rust's flat rotation beyond that is the algorithm's, which copies
the prefix one value at a time and grows the suffix by doubling (10 requests
and 16,368 bytes for 4,096 values, against 2 requests). The indexed shape
pushes every value, growing each vector from 4 by doubling (21 allocations
and 49,120 requested bytes for 4,096 values): 1.90 to 3.67 times Rust's
time. Its time at 4,096 values depends on where the linker places its
code: the same instructions took 3,283 ns or 4,209 in one module, with only
the place of an unrelated function moved, and 3,305 and 3,328 against 4,463
and 4,284 in the pairs above ([placement](results/v2/placement.csv); with
loops aligned to 64 bytes it stayed so). The language has the operations
that make the rotation as Rust makes it. The author chose on 2 December 2026
that the kernel meets the exit of phase 4 by the `bulk` shape, and that the
corpus library keeps its rotation by `take`; the library's shape stays
measured here, and its gap to the same algorithm in Rust is the compiler's
(review, RB6).

The checks of RB17 (3 December 2026) made these loops slower, and the table
above, measured before them, no longer held: paired with the vn2 of
`246be26` in three rounds, the vn2 of `abfa676` took 2,799 against 2,474 ns
for the rotation by `take` of 4,096 values, 38,766 against 33,181 for
65,536, and 50,591 against 35,706 by index for 65,536 (medians; 1.37 and
1.48 times the same algorithm in Rust, against 1.22 and 1.27). Each `push`
inlined the whole of growing, with its new checks, and the loop that
pushes no longer fitted into its caller; a helper out of line that took the
address of the vector kept the vector in memory, so each `push` loaded the
capacity and stored the length (review, RB18). A `push` grows through
`@vn2_vec_grown` now, which takes the data, length and capacity as values,
and the vector stays in registers: 2,562, 34,898 and 37,193 ns in the same
pairs, 4,152 against 4,264 by index for 4,096 values, and 1.25 and 1.33
times the same algorithm in Rust ([every round](results/v2/grow-out-of-line.csv)).
The loop of the join has ten instructions, two fewer than with the vn2 of
`246be26`; the 3.5 to 5% by which the rotation still takes longer than with
that vn2 is not explained (where the linker places the code is suspected,
as above, and not shown). A `take` whose capacity update is a branch that
expects a tail (`llvm.expect`) was measured too, in three pairs against
`abfa676`, and changed nothing beyond the spread of the runs (2,806 to
2,966 ns against 2,826 to 2,988); it was not kept.

On 22 December 2026 `take` got another order of its branches, with weights
([`../phase_four`](../phase_four/README.md)). Against the same algorithm in Rust the
rotation by `take` of 4,096 values had taken 0.96 to 1.24 times as long on hosted
machines, and takes 0.83 to 1.20. Not measured on an Apple M2 yet.

## Reproduce

From the repository root:

```sh
python3 -B experiments/sequence_storage/run.py /tmp/sequence-results
python3 -B experiments/sequence_storage/native.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/sequence-results
python3 -B experiments/sequence_storage/layout.py /tmp/sequence-layout
python3 -B experiments/sequence_storage/transfer_time.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/sequence-profile
python3 -B experiments/sequence_storage/sample.py ./bin/vnc \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/sequence-profile
python3 -B experiments/sequence_storage/peaks.py \
  "$LLVM_SYS_221_PREFIX/bin" /tmp/sequence-peaks.csv ./bin/vnc
./bin/vnc exec examples/rotate_batch/main.vn -- \
  --scenario examples/rotate_batch/main.scenario.json
```

The scripts use temporary build directories and remove their binaries after completion. Timings use an uninstrumented Rust binary. Allocation builds share the existing ordered-map allocator probe. The native probe uses the current compiler's embedded runtime archive, with LLVM 22.1.8 O3 passes and object emission.

An optional fourth argument to `native.py` supplies a previous compiler. The
script requires both compilers to emit identical IR, links the same timed
object against each embedded runtime, and interleaves both binaries in its
trial schedule. Run timings without concurrent compiler or packaging jobs.
When comparing changes to LLVM emission, add `--previous-ir`: each compiler
then contributes its own timed object and matching runtime. The environment
record identifies which comparison was used.
