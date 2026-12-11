# The complete public Powersort on owning records

**The complete public sort still misses its native performance target.** Its allocation and movement matched same-algorithm Rust on all 132 counted workloads. On the first CPU, 53 of the 108 timing cases met the 1.2× threshold. The profiles identify run preparation and comparator dispatch as the next work. A private layout reached 108 of 108 on one Intel CPU and 91 of 108 on an AMD repeat.

This benchmark imports the checked standard ordering module, instantiates its public sort for a 32-byte row, emits LLVM and calls the public C ABI. A row holds a rank and a distinct heap-owned string. Both Rust implementations take precisely the same row layout, including its non-Copy string owner and destructor. One uses the same Powersort algorithm and storage policy. The other calls Rust's stable slice sort.

All three receive the same input sequence and comparator direction. The driver prepares a batch of independent inputs outside the timer. It retains each original owner address and computes the required order with an independent C sort using rank and original position. After timing, every output must preserve the allocation of the vector, the exact string address, length, capacity, contents, rank and stable index for every row. The driver frees each returned owner once. The raw timing covers the public call, run detection, reversal and insertion, scheduling, allocation, merging and release of temporary storage.

The corpus includes sizes 31, 32, 33, 63, 64, 65, 257, 4,096 and 32,768. Every size is sorted both ways on increasing keys, decreasing keys, equal keys, thirteen frequent keys, pseudorandom keys and alternating ordered runs of lengths 17, 31, 32, 33, 65, 97, 128, 45, 9 and 257. Counts also cover empty and singleton inputs. Each timed case has one excluded warm-up and eleven recorded trials. The driver rotates implementation order and pins the process to one logical CPU. Batching uses at most 256 sorts per trial and targets 16,384 rows. Input setup, oracle checks, output verification and destruction stay outside the hot measurements.

## Run the comparison

On x86-64 Linux, from this directory:

```sh
cargo build --manifest-path ../../../v2/Cargo.toml --locked --release --bin vn2
bash measure.sh ../../../v2/target/release/vn2
```

The program requires Clang, GNU binutils, Rust and Python. Compile flags are `-O3 -march=native` for LLVM/C and `-C opt-level=3 -C target-cpu=native -C panic=abort` for Rust. The source pin for the complete public module is `7ee507de5237de37a4d0c2a4e26f2e2270344711`. Its source SHA-256 is `8544ac6adbc1d250c2be7bf6fe1d98ae8149235b29dc2e56a2ef68d0a17be3ad`. The qualified native compiler is `736a20a2cdaac6ecfae06b6582070b40896c1510`. The instrumenter requires the compiler to have selected exactly one standard native merge.

## Matched Rust and storage

Both Powersort implementations detect a nondecreasing or strictly descending natural run, reverse the latter, extend short runs to at least 32 with stable adjacent swaps, and schedule merges using the first differing bit between adjacent midpoint fractions. Each keeps one active run and a vector of pending start/power pairs. Merging copies the shorter side into reusable storage with capacity floor(n/2). The unfilled part of that buffer restores the live gap at the end of the merge. Rust's standard stable sort chooses its own algorithm and allocation policy.

A separate counting build records the actual comparator calls, whole-row destination writes during reversal, insertion and merge, and the maximum live stack depth. A swap writes two rows. A transfer to or from the merge buffer writes the number of rows transferred. Multiply a count by 32 for logical row bytes written. These counts exclude metadata updates, rank reads, compiler spills, cache fills and data movement internal to the allocator. Calls, requested bytes and peak simultaneously live bytes of heap storage are measured by intercepting malloc, calloc, realloc, free and aligned allocations while the sort is running. Peak live bytes count a successful resize at its new size. Internal Rust standard-library row transfers and its run stack were not instrumented.

In the 132 counted cases, both Powersorts made exactly the same number of comparisons, wrote the same number of rows, and had the same scratch capacities, stack peaks, pushes, pops, allocation counts, requested bytes, frees, and peak live bytes. Empty and single-run inputs used no heap storage. At 32,768 random ascending-key rows, each made 609,279 comparisons, wrote 998,283 rows, used 16,384 rows of scratch, and reached 10 pending records. Four allocation requests totaled 524,736 bytes and peaked at 524,544 live bytes. Rust's standard sort made 522,629 comparisons and one 1,048,576-byte request on this case. The largest observed stack depth was 10. The standard scheduler's strictly increasing positive boundary powers give its target-word-size upper bound. These workload observations cover a 64-bit target.

## First timed series

The initial hosted Linux series used an AMD EPYC 7763, Clang 21.1.8, and Rust 1.97.1 (LLVM 22.1.6). Of 108 workloads, 53 met the 1.2× time bound against equivalent optimized Rust. The geometric mean ratio was 1.161 and the maximum was 1.473, on 32 duplicate-heavy rows sorted in descending order. Ten of the twelve 32,768-row cases met the bound. Against Rust's standard stable sort the initial geometric mean was 1.248 and the largest ratio was 5.389. On 4,096 duplicate-heavy rows in descending order, the two Powersorts made 61,055 comparisons against 20,906 in Rust's standard sort. At 32 duplicate-heavy rows the two Powersorts made 267 comparisons, wrote 472 rows, allocated nothing and did no merge. That particular gap is in run preparation or calling overhead.

Raw trials, measured counters and median times are in `results/initial/`. The hosted artifact also preserves the raw LLVM, assembly, full environment, sanitizer results and external certificate validation. The checked interface produced 2,190 validated certificates. The 252 ASan/UBSan observer cases passed, with leak detection enabled and ASan load/store instrumentation verified in the generated module. [Initial hosted comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48755256649)

## Comparator and instruction profiles

`bash compare.sh ../../../v2/target/release/vn2` builds four source-level Rails comparators and an additional Rust control. The equality-first, direction-first and normalized comparators keep direction as a field read by the method. The fourth implementation checks the direction once and chooses between concrete ascending and descending comparator types, so the public library instantiates two sort bodies. The normalized form compares either the original ranks or their complements. They sort exactly the same owning inputs. Each additional Rails program passed both oracle scripts and external certificate validation. A first draft reused the same local name for the two differently typed comparator instances and was refused under C1. The measured program uses distinct bindings.

A seven-way trial series on an Intel Xeon 6973P-C gave the following ratios to the same Rust Powersort. The medians for the four Rails implementations were measured in the same process, rotating with the two Rust baselines and an equality-first Rust comparator.

| Comparator | Workloads within 1.2× (of 108) | Geometric mean | Worst |
|---|---:|---:|---:|
| Original equality-first | 51 | 1.130 | 1.577 |
| Direction first | 69 | 0.940 | 1.577 |
| Normalized integer keys | 59 | 1.141 | 1.968 |
| Two concrete direction types | 100 | 0.994 | 1.361 |
| Equality-first Rust control | 107 | 0.853 | 1.275 |

Seven of the eight misses for the two-type version involve increasing input sorted in descending order. These inputs are strict reverse runs. The other miss was the mixed-runs case at 32,768 rows. The concrete types generate two specializations. Summing the disassembled extents of the object’s text and cold text sections gave 9,483 bytes for the two-type program and 6,011 bytes for the original (58% larger). Their other source variants occupied 5,899 and 5,915 bytes. `results/comparators/` contains the 9,072 raw observations, median timings and selected instruction profiles.

Run `bash profile.sh` after the ordinary or seven-way benchmark with Valgrind installed. Callgrind collects only during the named public sort in a separate AVX2 build. The totals count simulated retired instructions for a single call, with all input generation and checks excluded.

| Input | Compiled Rails | Matched Rust | Rust std | Rails instructions in run preparation |
|---|---:|---:|---:|---:|
| 32, duplicate-heavy, descending | 7,597 | 4,351 | 3,365 | 98.3% |
| 257, random, ascending | 84,356 | 50,698 | 43,061 | 80.0% |
| 4,096, increasing, ascending | 61,581 | 57,440 | 66,105 | 99.8% |
| 4,096, duplicate-heavy, ascending | 1,566,782 | 1,088,994 | 670,094 | 58.3% |

The prepared-run code includes scanning, insertion and reversal. On 4,096 duplicate-heavy rows, 25.8% of Rails instructions were charged directly to the guarded merge and 14.3% to libc's copy routine. The public sort's specialization of the shorter-run merge cannot by itself remove the measured preparation gap. [Comparator series and instruction profiles](https://github.com/apology-is-policy/villanelle/actions/runs/48756202401)

## Indexed swap and the remaining gap

`bash compare_swaps.sh ../../../v2/target/release/vn2` first measures the unchanged compiler. It then tests equivalent LLVM layouts in separate objects. The inputs, public entry, explicit ownership checks and Rust baselines are shared by all the paths. These layout experiments apply only to the generated benchmark module. The compiler source used for published performance still emits the original swap.

In the original reverse loop's hot Intel assembly, every exchange tested the two indices against the vector length and tested them against one another. One side of the 32-byte owner moved in separate scalar and vector pieces. In the standard module an attempt to swap out of bounds already takes an unreachable disposition. Each proven bounds control below branches there before attempting movement. The typed exchange either retains the distinctness branch or loads both rows before the two stores, so equal valid addresses can hold the original row. The byte-movement control transfers left to disjoint temporary storage, uses overlap-safe memmove from right to left, then transfers the temporary to right. Logical owner movement in the public algorithms remains the same. The direct-transfer probe is fixed to this row layout. Existing public callers that can actually obtain an out-of-bounds outcome require that observable outcome. A production lowering also has to preserve evaluation of the two indices, other row layouts, self-swaps and ownership on all paths.

The following table gives the number of workload medians within the 1.2× threshold, followed by geometric mean and worst time divided by matched Rust. Every series contains 108 size, shape and direction combinations.

| Public comparator and emitted swap | Intel Xeon 6975P-C (8 implementations) | AMD EPYC 9V74 (12 implementations) |
|---|---|---|
| Original dynamic comparator and swap | 59 / 1.079 / 1.547 | 67 / 1.117 / 1.550 |
| Dynamic, bounds first, retain distinctness | 92 / 0.991 / 1.453 | 66 / 1.119 / 1.531 |
| Dynamic, bounds first, unconditional typed transfer on success | 93 / 1.024 / 1.760 | 67 / 1.120 / 1.534 |
| Dynamic, original dispatch, byte transfer | 53 / 1.128 / 2.013 | 63 / 1.132 / 1.593 |
| Dynamic, bounds first, byte transfer | 68 / 1.090 / 1.554 | 65 / 1.119 / 1.573 |
| Concrete directions, original swap | — | 93 / 1.091 / 1.359 |
| Concrete directions, bounds first, retain distinctness | — | 99 / 1.070 / 1.316 |
| Concrete directions, bounds first, unconditional typed transfer on success | — | 100 / 1.066 / 1.307 |
| Concrete directions, original dispatch, byte transfer | — | 99 / 1.053 / 1.298 |
| Concrete directions, bounds first, byte transfer | 108 / 0.965 / 1.174 | 91 / 1.044 / 1.326 |

The Intel observation that every case reached the target failed to repeat on AMD. The tests used the same compiler sources, but the CPU, generated instructions, object layout and number of bodies competing in the timed process differed. Both results belong in the record. The original source also missed the target on both machines. [Intel swap controls](https://github.com/apology-is-policy/villanelle/actions/runs/48756956494), [AMD replication with pristine concrete directions](https://github.com/apology-is-policy/villanelle/actions/runs/48757399077)

## Recommendation

Keep the half-vector workspace and bounded pending stack. They were measured through the public operation and matched equivalent optimized Rust across all counted workloads. Keep the 1.2× whole-sort performance exit open. For built-in ascending and descending orders, selecting a concrete comparator once is worth testing against the application's code-size budget. Arbitrary user comparators must retain their normal semantics.

Prioritize the common run-preparation path for the next compiler comparison. Test a real indexed-swap lowering on the public success, self-swap and out-of-bounds paths, then rerun the complete sort on both CPU families. The experiments do not justify a universal byte-transfer rule. If the goal changes to closing the gap to Rust's standard sort on inputs with few distinct keys, evaluate handling of equal keys as a separate algorithm decision, with its comparison counts, stability, ownership and extra storage exposed to the author.

Raw CSVs are stored losslessly as `.csv.gz`. For example, `gzip -dc results/initial/time.csv.gz > time.csv` restores the exact timed observations. `results/raw-sha256.txt` lists the SHA-256 of each uncompressed file. The median and metric tables are plain CSV. Build scripts produce uncompressed files so they can be inspected before archiving.
