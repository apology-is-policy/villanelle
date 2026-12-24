# Ordered string maps

This experiment measures four implementations of the same ordered string-key operations. Two keep a sorted vector of key/value pairs. One scans linearly for a key, matching the search strategy of Villanelle's reference implementation, and the other uses binary search. The other two use Rust's B-tree and the blart adaptive radix tree (ART). Each stores owned UTF-8 keys and a `u32` payload and exposes borrowed keys in byte order. [Villanelle collection implementation](../../src/collection_support.rs) · [blart 0.6.0](https://docs.rs/blart/0.6.0/blart/struct.TreeMap.html)

## Results on Apple M2

Median nanoseconds per entry on one machine, using rustc 1.97.1 in release mode. The lookup mix is half hits and half misses. Scan visits borrowed entries in order. Drain repeatedly removes the smallest entry and drops it. Build memory is peak additional requested heap bytes during insertion.

| Workload | Layout | Insert | Lookup | Scan | Drain | Build memory |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 8 headers | Flat, linear | 74 | 7 | 2.3 | 14 | 333 B |
| | Flat, binary | 36 | 17 | 3.0 | 17 | 333 B |
| | B-tree | 41 | 20 | 2.8 | 23 | 397 B |
| | ART | 83 | 20 | 2.4 | 49 | 1,106 B |
| 4,096 settings | Flat, linear | 3,637 | 3,258 | 0.42 | 932 | 266,240 B |
| | Flat, binary | 571 | 125 | 0.38 | 813 | 266,240 B |
| | B-tree | 139 | 107 | 1.98 | 32 | 313,824 B |
| | ART | 154 | 76 | 5.53 | 57 | 684,920 B |

The eight real header names span 4–15 bytes. The larger workloads use 33-byte synthetic settings paths sharing 32 tenant prefixes. At 512 entries the B-tree lookup took 66 ns and ART took 73 ns. Their ordering reversed at 4,096. The gap depends on key distribution, layout and access pattern. Inserting the shuffled 4,096 keys into the flat model shifts 4,173,894 existing entries. Draining from the front shifts another 8,386,560. These are counts of entry moves derived from the trace. Tree-internal byte moves were not instrumented. [Full timings](results/timings.csv) · [Allocation counts](results/allocations.csv)

The current Villanelle 0.284 LLVM executable also ran a complete ordered drain. At 4,096 entries the median was 95.5 ms. A control that accepted and dropped the same input took 4.7 ms. At 64 entries the corresponding times were 3.6 and 3.5 ms. These wall times include launch and scenario decoding. The Rust layout timings above cover in-process operations. The trees have yet to be integrated into the Villanelle runtime. [Villanelle baseline](baseline.vn) · [Process timings](results/native-timings.csv)

### Borrowed traversal in Villanelle 0.286

The public `traversal.entry_at<u32>` control projects two slots in the sorted flat map and returns the next position. A full scan visits each pair once, with no key comparisons, entry clones or shifts. The timed loop obtains both references and advances. A separate conformance run reads each key and value and checks the emitted sequence before timing.

| Settings entries | Accept and drop | Borrowed scan | Consuming drain |
| ---: | ---: | ---: | ---: |
| 512 | 3.4 ms | 5.7 ms | 5.0 ms |
| 4,096 | 4.4 ms | 22.1 ms | 92.4 ms |
| 16,384 | 8.3 ms | 79.1 ms | — |

At four times the input size, scan time above the accept-and-drop baseline grew from 17.7 to 70.8 ms. For tiny maps, process startup dominates these measurements. Each figure is the median of nine fresh native processes on Apple M2, including scenario decoding. The earlier 0.284 drain measurement is retained above. [0.286 process timings](results/borrowed-traversal.csv)

Keep the B-tree as a baseline for large mixed workloads and ART as a candidate for lookup-heavy workloads with shared prefixes. Choosing a representation or promotion threshold needs measurements inside the runtime on application traces.

### Optimized traversal and memory in Villanelle 0.287

On the same Apple M2, Villanelle 0.287 builds the complete ordered event trace in about the same time as optimized Rust with a pooled trace. Each program reads every UTF-8 key, formats every decimal value and retains both messages. The runtime stores UTF-8 bytes in one buffer with an end offset per message. The pooled Rust control applies that layout to the standard-library B-tree. The original Rust control keeps one owned string per event.

| Median time | Villanelle LLVM O3, expanded | Rust B-tree, owned strings | Rust B-tree, pooled |
| --- | ---: | ---: | ---: |
| 4,096 entries, build trace in memory | 95.54 µs | 176.04 µs | 95.50 µs |
| 16,384 entries, build trace in memory | 334.79 µs | 656.00 µs | 345.58 µs |
| 4,096 entries, complete process and JSON output | 5.03 ms | 4.46 ms | 4.35 ms |
| 16,384 entries, complete process and JSON output | 10.06 ms | 10.33 ms | 9.52 ms |
| 4,096 entries, consume by repeated front removal | 46.28 ms | 3.74 ms | — |

The previous expanded O3 build took 28.75 ms for the 4,096-entry process with output. On the old release build, 480 of 1,470 CPU samples landed inside reference-origin evidence creation or its callees. Slot storage accounted for another 324 samples. Comparing one and nine expanded traversals on the same input gave about 74 allocations and four reallocations per additional entry visited. LLVM saw calls across a precompiled runtime boundary for each of those operations.

The optimized compiler recognizes a synchronous `map_entry_at` loop or a transparent forwarding control. It fuses complete successful iterations when references stay local and the observable actions consist of supported key/value emissions. A partially funded iteration, exhaustion, and loops with arbitrary predicates or escaping references run through the checked graph. An unobserved walk can advance straight to the end. Only the observed timing rows above compare actual visits in both languages.

The observed 4,096-entry process dropped from 430,837 allocation calls at 0.286 release to 4,725 at 0.287 O3. Pooled Rust used 4,911. Villanelle still requested 4.54 MB in total and reached 5.08 MiB peak RSS, compared with 2.82 MB requested and 3.75 MiB peak RSS for pooled Rust. Counts cover the entire process. Requested bytes include reallocations. The validation pass now borrows schema types and compares adjacent keys in place. The remaining front-drain cost includes 8,386,560 pair shifts for 4,096 entries even after removing each pair in one move.

Apple M2 arm64, rustc 1.97.1 (LLVM 22.1.6), Villanelle LLVM 22.1.8. The in-memory table reports medians of 25 interleaved measured trials. The process table uses 13. Every complete JSON result was checked after timing. RSS is the median of five additional processes. Small differences within a few percent vary between runs. [Harness and reproduction](comparison/README.md) · [Hot samples](results/0.287-trace.csv) · [Process samples](results/0.287-process.csv) · [Memory samples](results/0.287-memory.csv)

### Consuming traversal in Villanelle 0.288

The observed drain reads each sorted key, formats its u32 value, retains both messages and releases each owned entry. Hot timings cover this work on a freshly decoded map. The process timings also cover launch, decoding, validation and JSON output.

| Median on Apple M2 | Villanelle expanded O3 | Rust BTreeMap pop_first, pooled trace | Rust BTreeMap into_iter, pooled trace |
| --- | ---: | ---: | ---: |
| Hot, 4,096 entries | 168.83 µs | 228.42 µs | 154.67 µs |
| Hot, 16,384 entries | 1,030.58 µs | 972.33 µs | 634.88 µs |
| Process, 4,096 entries | 5.46 ms | 4.80 ms | 4.69 ms |
| Process, 16,384 entries | 11.69 ms | 11.01 ms | 10.63 ms |

The previous 0.287 release build took 50.58 ms end to end on the same 4,096-entry observed fixture. Consuming the entire flat map now requires zero suffix shifts. Repeated single-pair removals shifted 8,386,560 pairs. The optimized runtime emits the selected fields in one pass and drops the owned storage. A fuel cutoff commits only completed iterations and resumes checked execution with the remaining owner. A loop with its own early exit or per-entry resource disposition still takes the general path, where repeated front removal can be quadratic.

At 4,096 entries, whole-process allocation calls fell from 107,122 to 4,725. Rust's pooled consuming iterator made 4,911. Villanelle requested 4.54 MB cumulatively and peaked at 5.03 MiB resident, versus 2.82 MB and 3.73 MiB for Rust. At 16,384 entries Villanelle requested 17.80 MB versus 11.27 MB. The next map experiment should separate trace construction from destruction of the wider tagged values and owned keys at that size. Apple M2 arm64, Villanelle LLVM 22.1.8, Rust 1.97.1. The hot table uses 25 interleaved trials and the process table uses 13. Both validate every ordered message. [Hot samples](results/0.288-drain-trace.csv) · [Process samples](results/0.288-drain-process.csv) · [Previous release](results/0.288-drain-previous.csv) · [Memory samples](results/0.288-drain-memory.csv)

### Villanelle v2: the typed backend (2 December 2026)

The four workloads of the first table, written in Rails for the v2 crate over
the language's built-in map and compiled by its LLVM backend, which has no
runtime: [`v2/maps.rails`](v2/maps.rails) is checked by `vn2 check` (103
validated certificates) and run in the oracle and the erased semantics (11
runs). The map of the v2 crate is a sorted array of entries `{string, u32}`,
32 bytes each, searched by bisection with `memcmp`: the representation of
the flat binary layout above. [`v2/maps.rs`](v2/maps.rs) runs the same
workloads over that layout (`flat`, from [`src/main.rs`](src/main.rs)) and
over `BTreeMap` (`btree`), with the same overflow tests on the totals as the
kernel. The keys are those of the first table (8 headers, 4,096 shuffled
settings paths). `insert` builds a map from clones of the keys, `lookup`
looks every key up with the odd ones made to miss, `scan` adds the values
and key lengths in order, and `drain` empties the map from its smallest key
with `pop_first`, as Rust's does. `pop_first` is a bulk operation that the
author added to the core on 2 December 2026 (core, section 6.6); before it
the kernel's drain cloned the first key and removed the clone.
[`v2/driver.c`](v2/driver.c) calls the compiled module through the C interface
of `vn2 emit-c`. Each timing covers REPETITIONS calls (16 inserts or drains,
64 lookups, 1,024 scans of 4,096 keys, 512 times as many of 8), each through a
function pointer the compiler cannot see through; the maps a call reads or
consumes are built before the timer starts, those it builds are read and
freed after it, and every result of every trial is checked against the
script's own map. Thirteen trials in a shuffled order, the first discarded;
medians, here per entry. Apple M2, load average 3.5 to 3.4. vn2 was built
from `d178e85`, which the environment file names, with the `pop_first` of the
commit that holds these results, which copies a static map before its first
entry (oracle section 16.21; no map here is static). Clang 21
at `-O3 -flto`, Rust 1.97.1 at `-C opt-level=3`; the harness is
[`../v2_measure.py`](../v2_measure.py).

```sh
python3 -B experiments/ordered_maps/v2/measure.py PATH/TO/vn2 experiments/ordered_maps/results/v2
```

| Workload | Entries | Villanelle ns | Flat, binary ns | Ratio | B-tree ns | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Insert | 8 | 29.9 | 34.3 | 0.874 | 33.5 | 0.895 |
| | 4,096 | 545.0 | 555.3 | 0.981 | 133.6 | **4.063** |
| Lookup | 8 | 11.1 | 14.5 | 0.766 | 15.2 | 0.723 |
| | 4,096 | 112.2 | 141.4 | 0.794 | 94.4 | 1.171 |
| Scan | 8 | 0.62 | 0.88 | 0.704 | 1.82 | 0.344 |
| | 4,096 | 0.54 | 0.47 | 1.149 | 1.82 | 0.297 |
| Drain | 8 | 9.18 | 12.4 | 0.738 | 21.6 | 0.422 |
| | 4,096 | 10.5 | 799.6 | 0.013 | 35.2 | 0.309 |

The Villanelle map is timed beside each baseline; the table gives the median
measured beside the flat layout, and the one beside the B-tree differs by at
most 3.5% (the drain of 4,096 keys, 10.5 against 10.9 ns). [Every case](results/v2/summary.csv), [every trial](results/v2/trials.csv).

Against the same representation in Rust the compiled map is within 1.2× on
every workload, and faster on most: a lookup takes 0.77 to 0.79 times as
long. Its insert makes the same 4,107 allocations for 4,096 keys as Rust's,
and requests 4,096 bytes more, one for each key: the clone of a string in the
v2 crate allocates a byte more than its length. Its drain moves each entry
out with `pop_first` and makes no allocation, as Rust's does, and shifts
nothing: since 2 December 2026 the map that `pop_first` leaves is the rest of
its buffer (oracle section 16.18), where the flat layout in Rust removes the
first entry with `Vec::remove(0)` and shifts the rest. So the drain of 4,096
keys takes 0.013 times the flat layout's time and 0.31 times `BTreeMap`'s.
Before, it shifted the 8,386,560 entries as the flat layout does: 1.00 and
23.9 times as long, measured on `af8ce96` (`9a3a953`'s summary); and on
`662acd5`, before the crate had `pop_first`, it also cloned and searched
each first key, 3.17 times as long with 8 keys, with 4,096 allocations where
Rust makes none. Against `BTreeMap` the representation still decides for
insert: inserting into a sorted array shifts 4,173,894 entries for these
keys (above), and takes 4.06 times as long. A scan of the array takes 0.30
to 0.34 times as long as one of the tree, and a lookup of 4,096 keys 1.17
times. A map that is not a sorted array is a question of representation for
the crate. The gap stays recorded until it is closed (review, RB6).

### The counted B+tree in compiled code (9 December 2026)

Since 9 December 2026 a map of the v2 crate past one leaf of 64 entries is a
counted B+tree, with inner nodes of 32 children, a finger in its root and the
O(1) tail of `pop_first` in its leaves (oracle sections 16.45 to 16.47, the
author's choices of 7 and 8 December). Before the order of a program was set,
the search within a leaf and an inner node was measured in the crate, as the
author asked, on two kernels: [`v2/maps.rails`](v2/maps.rails) with the string
keys above at 8, 64, 512, 4,096 and 32,768 entries, and
[`v2/maps_u32.rails`](v2/maps_u32.rails) (97 certificates, 11 runs), the same
four workloads over `u32 ⇀ u32`, keys held in the entry, at 64 to 32,768
entries. Its keys are i times 2,654,435,769, wrapping, in a shuffled order,
and half its probes miss; [`v2/driver_u32.c`](v2/driver_u32.c),
[`v2/maps_u32.rs`](v2/maps_u32.rs) and
[`v2/measure_u32.py`](v2/measure_u32.py) are its driver, Rust baselines and
script. Three builds of vn2: `array`, the sorted array of `6c1084e`; `bisect`
and `linear`, `6c1084e` with the production order, searching each node by
halves or from its first key. The IR that the `linear` build emits for both
kernels, at both widths, is that of the commit that holds these results but
for the two functions of the check of a tree's shape, which nothing calls and
the commit leaves out of a program; compiled at `-O3`, both give the same
assembly, byte for byte.
Two paired rounds, the builds in one order and then the other, each with five
trials (the first discarded), under a load average of 8 to 14 from other
work. A Villanelle time is the median of the four measured beside the two
baselines in the two rounds; [`v2/tabulate.py`](v2/tabulate.py) writes the
table and [`results/v2/b-plus-tree/medians.csv`](results/v2/b-plus-tree/medians.csv)
from every [round](results/v2/b-plus-tree).

```sh
python3 -B experiments/ordered_maps/v2/measure.py PATH/TO/vn2 DIR --trials 5
python3 -B experiments/ordered_maps/v2/measure_u32.py PATH/TO/vn2 DIR --trials 5
python3 -B experiments/ordered_maps/v2/tabulate.py
```

| Keys | Workload | Entries | Array ns | Tree, linear ns | Tree, bisection ns | Linear / bisection | Linear / array | Linear / `BTreeMap` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| string | insert | 8 | 277 | 284 | 271 | 1.05 | 1.03 | 0.95 |
| string | insert | 64 | 5,130 | 5,325 | 5,195 | 1.03 | 1.04 | 1.29 |
| string | insert | 512 | 89,095 | 68,288 | 69,106 | 0.99 | 0.77 | 1.17 |
| string | insert | 4,096 | 2,650,432 | 729,674 | 874,048 | 0.83 | 0.28 | 1.08 |
| string | insert | 32,768 | 189,610,198 | 7,335,766 | 10,758,386 | 0.68 | 0.04 | 1.03 |
| string | lookup | 8 | 99 | 105 | 115 | 0.91 | 1.06 | 0.77 |
| string | lookup | 64 | 2,651 | 2,759 | 2,841 | 0.97 | 1.04 | 1.72 |
| string | lookup | 512 | 38,564 | 52,308 | 48,105 | 1.09 | 1.36 | 1.81 |
| string | lookup | 4,096 | 523,382 | 603,803 | 649,660 | 0.93 | 1.15 | 1.34 |
| string | lookup | 32,768 | 7,531,534 | 7,027,887 | 7,815,393 | 0.90 | 0.93 | 1.17 |
| string | scan | 8 | 7 | 9 | 8 | 1.12 | 1.24 | 0.51 |
| string | scan | 64 | 36 | 36 | 42 | 0.84 | 0.99 | 0.37 |
| string | scan | 512 | 306 | 688 | 754 | 0.91 | 2.25 | 0.88 |
| string | scan | 4,096 | 2,375 | 6,866 | 7,622 | 0.90 | 2.89 | 0.83 |
| string | scan | 32,768 | 18,522 | 66,556 | 64,714 | 1.03 | 3.59 | 0.74 |
| string | drain | 8 | 98 | 90 | 90 | 1.00 | 0.92 | 0.44 |
| string | drain | 64 | 675 | 703 | 802 | 0.88 | 1.04 | 0.31 |
| string | drain | 512 | 6,541 | 9,933 | 11,072 | 0.90 | 1.52 | 0.45 |
| string | drain | 4,096 | 65,306 | 90,181 | 112,986 | 0.80 | 1.38 | 0.44 |
| string | drain | 32,768 | 485,417 | 843,016 | 790,182 | 1.07 | 1.74 | 0.53 |
| u32 | insert | 64 | 1,732 | 1,522 | 1,578 | 0.96 | 0.88 | 1.14 |
| u32 | insert | 512 | 22,671 | 11,993 | 14,431 | 0.83 | 0.53 | 0.79 |
| u32 | insert | 4,096 | 759,204 | 185,036 | 268,095 | 0.69 | 0.24 | 0.63 |
| u32 | insert | 32,768 | 45,183,568 | 1,789,031 | 2,856,594 | 0.63 | 0.04 | 0.63 |
| u32 | lookup | 64 | 309 | 314 | 322 | 0.97 | 1.02 | 0.74 |
| u32 | lookup | 512 | 5,839 | 7,907 | 6,533 | 1.21 | 1.35 | 1.32 |
| u32 | lookup | 4,096 | 92,475 | 131,754 | 171,096 | 0.77 | 1.42 | 0.69 |
| u32 | lookup | 32,768 | 1,591,975 | 1,534,784 | 1,978,332 | 0.78 | 0.96 | 0.69 |
| u32 | scan | 64 | 37 | 27 | 41 | 0.68 | 0.73 | 0.30 |
| u32 | scan | 512 | 251 | 592 | 676 | 0.88 | 2.36 | 0.87 |
| u32 | scan | 4,096 | 2,201 | 5,916 | 6,879 | 0.86 | 2.69 | 0.86 |
| u32 | scan | 32,768 | 15,940 | 255,371 | 91,453 | 2.79 | 16.02 | 3.27 |
| u32 | drain | 64 | 53 | 73 | 73 | 1.00 | 1.37 | 0.05 |
| u32 | drain | 512 | 370 | 1,878 | 2,112 | 0.89 | 5.08 | 0.16 |
| u32 | drain | 4,096 | 3,416 | 23,661 | 24,218 | 0.98 | 6.93 | 0.21 |
| u32 | drain | 32,768 | 23,089 | 213,193 | 253,641 | 0.84 | 9.23 | 0.27 |

Times are per call of the workload, not per entry. A map of up to 64 entries
is an array in all three builds, so the rows of 8 and 64 entries differ only
by the code around the same array (the drain of 64 u32 keys, 73 against 53
ns, is the largest such difference).

**The search within a node.** From the first key, an insert took 0.63 to 0.83
times as long as by halves at 512 to 32,768 entries with u32 keys and 0.68 to
0.99 times with strings, and a lookup 0.77 to 0.93 times at 4,096 and 32,768
entries; by halves a lookup was faster only at 512 entries, 1.21 and 1.09
times. The author chose on 9 December 2026 to search every node from its
first key, for every type of key (plan, phase 5). A scan and a drain do not
search.

**Against the array and `BTreeMap`.** An insert into the tree took 0.04
times the array's time at 32,768 entries and 0.24 to 0.28 at 4,096, where the
array shifts its entries; against `BTreeMap`, 0.63 to 0.79 times with u32
keys from 512 entries on and 1.03 to 1.17 times with strings. A lookup took
0.93 to 1.42 times the array's time, and against `BTreeMap` 0.69 times with
u32 keys at 4,096 and 32,768 entries, 1.32 at 512, and 1.17 to 1.81 times with
strings, where the array is slower than `BTreeMap` too (1.16 to 1.65). A scan
by `entry_at` reads the finger at each position and descends from the root
once a leaf: 2.25 to 3.59 times the array's time, 0.74 to 0.88 times
`BTreeMap`'s. A drain by `pop_first` takes the first entry of the first leaf
by its tail, and merges or shares a leaf that gets short: 1.38 to 1.74 times
the array's time with strings and 5.1 to 9.2 times with u32 keys, where the
array's drain is a pointer step, and 0.16 to 0.53 times `BTreeMap`'s. Its 221
allocations for 32,768 strings are the separators that a share copies, clones
of keys. An insert of 32,768 u32 keys makes 779 allocations and needs
410,296 bytes at its peak (the array 14 and 262,144, `BTreeMap` 4,368 and
503,616); of 32,768 strings, 34,282 and 2,703,130 (the array 32,782 and
2,162,688, `BTreeMap` 37,164 and 2,537,696).

**Against the same tree in Rust** (22 December 2026, on Linux). The baseline
`tree` ([`v2/tree.rs`](v2/tree.rs)) is this tree written in Rust, the
criterion of phase 4. It makes the same requests but two: 34,280 allocations
for 32,768 strings against 34,282. On an AMD EPYC 9V74 and an Arm
Neoverse-N2, with string and u32 keys, none of 144 ratios is over 1.2. The
means are 0.66 and 0.70, and the worst is 1.18
([every ratio](results/v2/own-tree/ratios.csv), run `51065132604`).
Against the sorted array and `BTreeMap` the tree is another representation,
and there the same table has 66 of 288 ratios over 1.2.

**The scan of 32,768 u32 keys.** Its row is not a measure of the tree: in 9
of the 20 trials of the two tree builds a call took 450 to 660 µs, in the
others 54 to 123 µs, while the array's and `BTreeMap`'s trials kept within
twice their least. Run alone afterwards at a load of 9, the scan of the
bisection build took 54 to 112 µs in 32 runs as the system placed them, and
in six runs of a build with a counter in the descent each run descended
95,460 times for its 129 scans, 740 a scan, once a leaf, as the finger
should. Under
`taskpolicy -b`, which keeps a process on the efficiency cores, it took 120
to 312 µs, the array's 31 to 98 µs (15 to 16 as placed) and `BTreeMap`'s
116 to 486 µs (73 to 93 as placed). The slow trials are of that order, and
nothing in the tree's code depends on the run, so they are taken for
processes placed on the efficiency cores; that the tree's trials met it more
often than the others' was not explained. As placed, the tree's scan of
32,768 entries takes about 60 µs, 3.8 times the array's and 0.75 times
`BTreeMap`'s, as the scans of strings do.

*Corrected on 22 December 2026.* The slow trials are not explained by the efficiency
cores. A process has one of two speeds, 1.5 or 13 ns an entry, and which one depends on
the addresses that the heap gives it (finding RB39 of the
[review](../../docs/v2/review.md), section 7). Since 24 December 2026 the cause is known and gone: with the
root of the map 16 bytes before the end of a page, one load of the finger crossed the page for every entry
([`experiments/phase_four`](../phase_four/README.md)).

## Reproducing the experiment

Run from the repository root with Rust, Python 3 and a native Villanelle 0.286 compiler.

```sh
export CARGO_INCREMENTAL=0
cargo run --release --locked --manifest-path experiments/ordered_maps/Cargo.toml
cargo run --release --locked --manifest-path experiments/ordered_maps/Cargo.toml --features allocation-counts
python3 experiments/ordered_maps/tellur_baseline.py ./bin/vnc
```

The first two commands validate insertion, replacement, hits, misses, borrowed iteration and ordered removal against a B-tree oracle before measurement. Cases include empty strings, embedded zero bytes, prefixes, long keys, multibyte UTF-8 and distinct Unicode spellings. ART stores both the original string and a prefix-free encoded key. A zero byte becomes `00 FF` and the terminator is `00 00`. Lookup encodes short keys on the stack. This lets iteration expose the original borrowed spelling. The memory figures include the extra representation.

Input generation and shuffling use a fixed seed. The timing run takes the median of seven batches. Each batch visits at least 16,384 entries across repetitions. Setup and final map destruction are outside the timed region. The scan consumes each key reference and value through a black box and does no text processing. A separate single-threaded run counts allocation and reallocation calls and peak live requested bytes above the start of each phase. Allocator metadata and any internal overlap during reallocation are outside this accounting. Tiny-map results include timer overhead.

The Python command checks ordered removal, replacement and lookup on edge-case keys against the same expected Villanelle events in the authored and expanded interpreter and LLVM executable. It then measures nine fresh native processes per entry and size. It also checks both fields of every borrowed entry. Its inputs use settings-shaped keys at five sizes, with the destructive baseline measured through 4,096 entries.
