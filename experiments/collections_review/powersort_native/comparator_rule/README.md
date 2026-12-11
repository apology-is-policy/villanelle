# Reading a comparator’s direction during public Powersort

The public sorter calls a comparator that reads a shared Boolean to select ascending or descending order. These branch experiments measure where repeated reads cost time in sorting 32-byte rows that each own a heap string. They change the emitted LLVM for this particular comparator. The production compiler continues to emit the ordinary implementation.

## Results

The first study copied the direction once on each entry to run preparation, to merge, or to both. The timing fixture supplies the direction in separate, live storage for the duration of a sort. Copying it during preparation met the 1.2× matched Rust Powersort target in all 648 timing cells. Each pair below gives **ordinary object linked first / variants linked first**. Each count is out of 108 workloads. A factor below 1 means the preparation copy took less time. [Direction study and exact commands](https://github.com/apology-is-policy/villanelle/actions/runs/48773500695)

| Hosted CPU, Clang | Ordinary within 1.2× Rust Powersort | Preparation copy within 1.2× Rust Powersort | Preparation copy / ordinary, geometric mean | Preparation copy within 1.2× Rust std |
| --- | ---: | ---: | ---: | ---: |
| EPYC 9V74, 15.0.7 | 100 / 99 | 108 / 108 | 0.893 / 0.924 | 70 / 88 |
| Xeon Platinum 8573C, 18.1.3 | 107 / 107 | 108 / 108 | 0.900 / 0.898 | 81 / 81 |
| Neoverse N2, 18.1.3 | 108 / 108 | 108 / 108 | 0.965 / 0.965 | 64 / 64 |

A historical four-row control passed a pointer into a row. The subsequent public C ownership decision requires a comparator to remain outside any collection the call consumes or mutates. The recorded behavior of that control concerns the earlier experiment. When moving the row changed the direction visible through that reference, the ordinary sorter’s preparation step returned owner order `0132`. An unconditional copy returned `3012`. The two guarded variants retained `0132`. With a distinct direction all four variants returned `3012`. The workflow exercised both 32- and 64-bit index widths at Clang `-O0` and `-O2`. [Aliased field, fixture and results](https://github.com/apology-is-policy/villanelle/actions/runs/48774820506)

The second study tested a range check at preparation entry. The ordinary path handles overlap of the rule byte with row storage, the vector header or the result slot. One experimental fast path copies the disjoint value. A second fast path gives LLVM `readonly noalias` metadata for the disjoint argument. Copying was faster on average on every timed layout. The experiment covers this concrete comparator and storage arrangement. The fast path can read a disjoint direction before a comparison would require it, which remains a limitation. [Range check and two fast paths](https://github.com/apology-is-policy/villanelle/blob/f0a26c0363f9fe91095d7fb0eadf781f4fa0a5b9/experiments/collections_review/powersort_native/direction_guard_probe.py)

| Hosted CPU, Clang | Ordinary within 1.2× Rust Powersort | Metadata within 1.2× Rust Powersort | Guarded copy within 1.2× Rust Powersort | Guarded copy / ordinary, geometric mean | Guarded copy within 1.2× Rust std |
| --- | ---: | ---: | ---: | ---: | ---: |
| EPYC 7763, 15.0.7 | 78 / 74 | 76 / 74 | 108 / 107 | 0.930 / 0.922 | 66 / 68 |
| EPYC 9V74, 18.1.3 | 100 / 103 | 102 / 103 | 104 / 108 | 0.868 / 0.924 | 77 / 80 |
| Neoverse N2, 18.1.3 | 108 / 107 | 102 / 102 | 108 / 108 | 0.986 / 0.986 | 63 / 63 |

Five guarded-copy timings exceeded 1.2× Rust Powersort. The EPYC 7763 with variants linked first took 1.227× on 257 rows of mixed runs ascending. The EPYC 9V74 with the ordinary object linked first took 1.226× on 257 random rows descending, and 1.202×, 1.221× and 1.204× on ascending mixed runs at 257, 4,096 and 32,768 rows. Rust’s standard stable sort had a larger advantage on duplicate-heavy data. At 4,096 rows descending, the guarded copy took 4.166–4.817× Rust std across the six timing series. [All variants against both Rust implementations](summary.csv)

## Preserving the first read

A third study admitted the copied direction only when two rows remained and their first two rank keys differed. This guarantees the first source comparison needs the direction before rows move. It handles equal keys and shorter runs through the ordinary preparation path. Across the two link orders the resulting timings were within 1.2× matched Rust in 108 / 105 workloads on EPYC 7763 with Clang 15, 108 / 108 on Xeon 8573C with Clang 18 and 108 / 108 on Neoverse N2 with Clang 18. The slowest remaining case was descending order over 32,768 sorted ranks on EPYC, at 1.260×. The criterion depends on this exact equality-first comparator. [First-pair experiment with its source and commands](https://github.com/apology-is-policy/villanelle/actions/runs/48775878687)

The fourth study used the source comparator’s actual Boolean read as the point of observation. The natural-run scan only reads rows. In the split-continuation variant it records an optional direction during this scan. If the scan read the direction and the rule is disjoint from subsequent writes, insertion uses the observed Boolean throughout the remainder of preparation. If the scan never read it, preparation continues with the original receiver. The other variants tested a lazy cache check at each read and a single selected pointer for both continuations. All measurements exercise the same owning-row consumer and verify its permutation and stable order. The specific emitted module was transformed for this experiment. A compiler implementation still needs a proof of the concrete comparator and helper effects. [Three first-read approaches and reproducible commands](https://github.com/apology-is-policy/villanelle/actions/runs/48776333494)

| Hosted CPU, Clang | Ordinary within 1.2× Rust Powersort | Lazy / selected / split within 1.2× Rust Powersort, ordinary first | Lazy / selected / split, variants first | Split / ordinary, geometric mean | Split within 1.2× Rust std |
| --- | ---: | ---: | ---: | ---: | ---: |
| EPYC 9V74, 15.0.7 | 102 / 100 | 107 / 106 / 108 | 103 / 104 / 107 | 0.974 / 0.935 | 76 / 72 |
| EPYC 7763, 18.1.3 | 79 / 91 | 85 / 106 / 108 | 92 / 108 / 107 | 0.955 / 0.944 | 67 / 67 |
| Neoverse N2, 18.1.3 | 108 / 108 | 108 / 103 / 108 | 107 / 107 / 108 | 1.007 / 1.014 | 63 / 63 |

The split continuation met the matched Rust target in 646 of 648 measurements. Its two misses were both in the variants-first link order, on 257 mixed-run rows ascending at 1.20085× (EPYC 9V74) and 65 reverse rows ascending at 1.20842× (EPYC 7763). It took up to 4.907× Rust std on duplicate-heavy input. The transformed LLVM module grew from 82,128 to 99,149 text bytes. The separate compilation study below measures the resulting object text and Clang time.

A separate build counted both the ordinary and split-continuation programs against the same Rust Powersort. All 132 disjoint workloads on each of three hosts matched in comparator calls, whole-row writes, half-workspace, peak pending depth, push/pop counts, heap requests, requested bytes, peak live bytes and frees. Independent native address and undefined-behavior sanitizer runs checked 108 workloads per method per host. The ordinary and experimental paths each kept the original owner addresses and stable order. [Counted work, sanitizer and compilation commands](https://github.com/apology-is-policy/villanelle/actions/runs/48777850919)

| Hosted CPU, Clang | Ordinary → split hot/cold text bytes in the emitted object | Ordinary → split median Clang -O3 time |
| --- | ---: | ---: |
| EPYC 9V74, 15.0.7 | 7,347 → 8,259 (+12.4%) | 143.49 → 175.54 ms (+22.3%) |
| Xeon 6975P-C, 18.1.3 | 5,596 → 6,892 (+23.2%) | 114.68 → 143.67 ms (+25.3%) |
| Neoverse N2, 18.1.3 | 5,240 → 6,124 (+16.9%) | 121.29 → 155.09 ms (+27.9%) |

These times cover one Clang process compiling the emitted LLVM into an object. Each of fourteen rounds compiled both modules, reversing process order every round. The medians exclude the first round. Rails compilation, linking and final executable size are outside this measurement. The numerical gains and the size and compile costs support retaining the split continuation as an experiment while evaluating a smaller compiler transformation. [Raw compilation times, object sections and work counts](work/manifest.csv)

## Workload and reproduction

The consumer calls `ordering.sort` through a real import. The matched Rust control implements the same Powersort algorithm and the standard Rust control calls stable `sort_by`. Every implementation sorts the same deterministic ranks. A case combines one of nine lengths (31, 32, 33, 63, 64, 65, 257, 4,096 or 32,768), six patterns (sorted, reverse, all equal, 13-key duplicates, random or mixed natural runs), and two directions. Mixed runs cycle through lengths 17, 31, 32, 33, 65, 97, 128, 45, 9 and 257. Before the clock starts the driver allocates each string and computes the expected stable order using original ordinals. After the clock stops it checks the returned allocation, ranks, string pointer identity and bytes, and then frees the results. The timed interval encloses batched calls to the public sorter. The work counters in these timing records are disabled. The preceding study measured the ordinary implementation’s work and allocation counts separately. [Driver and timing loop](https://github.com/apology-is-policy/villanelle/blob/a21859a8217b5991710c3e5c92d384811d41b1e8/experiments/collections_review/powersort_native/driver.c) · [Rust controls](https://github.com/apology-is-policy/villanelle/blob/a21859a8217b5991710c3e5c92d384811d41b1e8/experiments/collections_review/powersort_native/rust.rs) · [Ordinary implementation’s counted run](https://github.com/apology-is-policy/villanelle/actions/runs/48772068078)

Each timing process was pinned to one logical CPU. Clang compiled the emitted LLVM and C driver at `-O3 -march=native`. Rust 1.97.1 (LLVM 22.1.6) compiled both controls with `-C opt-level=3 -C target-cpu=native -C panic=abort`. Each process rotated its five or six methods over twelve rounds. The archive retains all rounds. For each workload the verifier discards round zero and takes the median elapsed nanoseconds per sort over the remaining eleven batches. Each summary compares medians inside the same process, then takes an unweighted geometric mean of 108 workload ratios. Threshold counts use exact ratios before rounding. [Hosted CPU and raw file SHA-256 for each process](series.csv)

To reproduce any of the four timing studies, build `vn2` at `13d66877c656e73a790b094d47a114dcc4df3604` and place the consumer from `a21859a8217b5991710c3e5c92d384811d41b1e8` at `experiments/collections_review/powersort_native/consumer.rails`. Run `vn2 emit-llvm experiments/collections_review/powersort_native/consumer.rails > limited.ll`. Its SHA-256 is `01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6`. Use the compare job at the matching study revision for the transformations, compiler invocations, object link order, CPU pinning and runs. The emitted `prepare` and `pure_copy` control modules are byte-identical across the two studies. [Direction workflow at 8f2a7b9b](https://github.com/apology-is-policy/villanelle/blob/8f2a7b9bf56fc84019e02d64e06cc53b34da6cc1/.github/workflows/v2.yml) · [Guard workflow at f0a26c03](https://github.com/apology-is-policy/villanelle/blob/f0a26c0363f9fe91095d7fb0eadf781f4fa0a5b9/.github/workflows/v2.yml)

Run the following inside this directory to verify and recompute the 24 raw series. The diff compares the 180 summary rows with the recorded values. The last prints individual workload medians and ratios.

```sh
python3 verify.py > replay.csv
diff -u summary.csv replay.csv
python3 verify.py --cases
```
