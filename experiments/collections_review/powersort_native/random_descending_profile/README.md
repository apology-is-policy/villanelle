# Profiling the 4,096-row random descending sort

The earlier balanced study measured the directed insertion experiment at 1.244× and 1.179× block Rust on the EPYC 9V74. A second study measured 1.202× and 1.206× on the same processor model. Each ratio includes the entire importing Rails call. The ordinary public program uses adjacent swaps during insertion and its matching Rust implementation uses adjacent swaps. The directed experiment uses contiguous shifts and its matching Rust implementation uses contiguous shifts. Rust standard stable sort is a third independent reference. [Earlier balanced measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48840413372) · [Earlier same-model replication](https://github.com/apology-is-policy/villanelle/actions/runs/48846078217)

On the original EPYC 9V74, a new matched run reproduced the complete directed ratios at 1.238× and 1.210×. All 127 merge calls took 22.35 and 32.84 µs more than the equivalent Rust calls. All 128 preparations differed by +2.73 and −1.60 µs. A paired test changed only the closed comparator's direction selection in the merge. The directed full call then measured 1.021× and 1.058× the equivalent Rust call. The same change had mixed effects on another EPYC model. The public code stays at its measured baseline. [Original-processor raw data](epyc-9v74.tar.gz) · [Measured job](https://github.com/apology-is-policy/villanelle/actions/runs/48849943879)

## Input and independently observed work

All measurements use the original generator seed, 4,096 owning 32-byte rows, a descending comparator, and a distinct allocated eight-byte string identifying every input row. The rank sequence and owning payloads are identical across implementations. The C driver computes the expected stable order using rank and original position. Outside the timer it checks the vector's address, length and capacity, and every row's rank, original owner address, content, length and capacity. The driver frees every returned owner.

The compiler revision was `61f33cdb7132fd6e2f763b5488b39b9881967d32`. The complete public ordering module has SHA-256 `8544ac6adbc1d250c2be7bf6fe1d98ae8149235b29dc2e56a2ef68d0a17be3ad`. The importing consumer's frozen LLVM has SHA-256 `01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6`. A separate execution captures every prepared run after its normal call and the exact two input runs immediately before each merge. Independent stage replays matched 32,768 rank-and-owner records across 128 preparations and 127 merges. Each merge has two equal-length input runs, so this workload exercises the forward shorter-run kernel. All 128 runs have length 32. [Frozen module](https://github.com/apology-is-policy/villanelle/actions/runs/48782893208) · [Trace reader and replay](stages.c)

| Work | Ordinary adjacent insertion | Directed contiguous insertion |
| --- | ---: | ---: |
| Natural-run comparisons | 315 | 315 |
| Natural-run reversal writes | 138 | 138 |
| Insertion entries | 3,781 | 3,781 |
| Insertion comparisons | 36,020 | 36,020 |
| Insertion row writes | 65,110 | 36,034 |
| Merge comparisons | 28,434 | 28,434 |
| Merge row writes, including buffer and restore | 42,897 | 42,897 |
| All comparisons | 64,769 | 64,769 |
| All row writes | 108,145 | 79,069 |

The counters replay the original random keys for scanning and insertion and the actual recorded pre-merge ranks for merging. They reconcile with the separately instrumented complete implementations. There were 32,555 predecessor rows and 3,479 nonempty shifts. Previous matched full-path counters also found 127 pushes and 127 pops, stack peak 7, scratch capacity 2,048 rows, 3 heap requests for 65,728 bytes, peak live 65,664 bytes, and 2 frees for both Powersort implementations. Standard Rust used 53,113 comparisons and one 131,072-byte workspace request. Its internal writes were not measured. [Independent counters](run_cases.c) · [Recorded insertion entries](https://github.com/apology-is-policy/villanelle/actions/runs/48837336328) · [Original allocation counters](../results/initial/counts.csv.gz) · [Block-movement counters and comparison trace](https://github.com/apology-is-policy/villanelle/blob/fa5c2a26/experiments/collections_review/powersort_native/insertion_movement/results/movement-one.tar.gz)

## Complete and isolated timings

Each median uses 36 timed rounds with four independently owned inputs per sample. Within each implementation group, every method appears in each slot equally often, and each ordered pair of distinct successive methods within each round occurs equally often. The two link orders place the ordinary and directed modules in opposite order. Both layouts include a separately named call to the identical ordinary function to check positional variation. Each run pins one logical CPU. Clang 15.0.7 and Rust 1.97.1 both target their host CPU at optimization level three.

| Host and layout | Ordinary Rails, µs | Adjacent Rust, µs | Directed Rails, µs | Block Rust, µs | Standard Rust, µs |
| --- | ---: | ---: | ---: | ---: | ---: |
| EPYC 9V74, A | 247.21 | 217.46 | 189.23 | 152.86 | 94.19 |
| EPYC 9V74, B | 250.45 | 203.33 | 191.17 | 158.02 | 94.36 |
| EPYC 7763 sample one, A | 296.01 | 278.81 | 220.96 | 202.87 | 117.27 |
| EPYC 7763 sample one, B | 294.80 | 278.83 | 221.58 | 203.28 | 114.03 |
| EPYC 7763 sample two, A | 298.35 | 278.45 | 221.08 | 202.53 | 114.26 |
| EPYC 7763 sample two, B | 294.93 | 283.09 | 222.31 | 203.48 | 114.55 |
| Xeon 6975P-C, A | 219.17 | 222.41 | 197.55 | 197.01 | 113.48 |
| Xeon 6975P-C, B | 227.28 | 222.55 | 195.19 | 203.22 | 113.41 |
| Xeon 8573C, A | 282.76 | 286.75 | 258.18 | 255.61 | 139.69 |
| Xeon 8573C, B | 290.70 | 287.61 | 251.79 | 262.01 | 140.87 |

On AMD the benchmark compiles the original full Rust sources as separate units, using the baseline build flags. Separate Rust units export the stage adapters. In the first Intel run the stage adapters and the unchanged complete Rust functions were compiled in the same unit. CPU and build-unit layout both vary between the Intel and AMD runs. [AMD raw data and disassembly](amd-stages.tar.gz) · [AMD execution](https://github.com/apology-is-policy/villanelle/actions/runs/48848298772) · [Intel raw data and disassembly](intel-stages.tar.gz) · [Intel execution](https://github.com/apology-is-policy/villanelle/actions/runs/48847747388)

The preparation measurement times all 128 actual exported helper calls on fresh unsorted rows. The merge measurement prepares fresh rows before timing, then times all 127 real merges in their recorded order, including the first scratch allocation and final disposal. The scheduler measurement uses the original Rails and Rust scheduling bodies, supplies recorded run endpoints, and consumes each requested merge interval through the same opaque C observer. Its timed work includes boundary powers, stack allocation, pushes, pops and release. A separate checked run verifies its full requested sequence. The independent timings change how long the rows remain in cache and cross a helper ABI at the isolated stage boundaries. Subtracting these medians from one another cannot yield an exact decomposition of whole-sort time.

| AMD host and layout | Directed full excess, µs | Prepare excess, µs | Merge excess, µs | Scheduler excess, µs |
| --- | ---: | ---: | ---: | ---: |
| 9V74, A | +36.37 | +2.73 | +22.35 | −0.08 |
| 9V74, B | +33.15 | −1.60 | +32.84 | +0.18 |
| 7763 one, A | +18.08 | +1.04 | +12.62 | −0.07 |
| 7763 one, B | +18.30 | +7.23 | +6.26 | +0.28 |
| 7763 two, A | +18.55 | +0.93 | +13.37 | −0.05 |
| 7763 two, B | +18.82 | +6.59 | +7.08 | +0.21 |

Each entry subtracts the matching Rust median from the Rails median for that operation. The 9V74 reproduces the complete miss on both layouts and the merge replay has the largest measured difference on each. On the 7763 the merge replay has the largest difference on A. Preparation and merging contribute comparably on B. The scheduler difference stays under 0.3 µs. The same source on the two Intel hosts gives directed complete ratios of 0.960–1.010× block Rust. Across the ten placements the directed total is 1.72–2.03× standard stable sort.

## Selecting this immutable direction once per merge

In the emitted EPYC machine code, the ordinary merge reads the direction byte inside its loop when comparing unequal ranks. The private control selects the ascending or descending copy of the loop after copying the shorter nonempty run into scratch. Each copy invokes the original closed comparator using the selected immutable value. The original empty-run exit, reserve, row copies, equality handling, abnormal outcome and restoration remain in the IR. On 9V74, the compiled merge body grew from 710 to 855 bytes. The entire ordinary and directed modules each grew by 144 bytes of hot text. This specialization assumes the exact comparator body and valid independent receiver used here. The original sort has a public comparator protocol that also supports other implementations. [Transformation](merge_rule.py) · [Generated code and addresses](epyc-9v74.tar.gz)

The count build calls the actual comparator and records both eight-byte owner IDs at each invocation. The ordinary public program and the program with both insertion and merge direction selection produced identical ordered owner-ID pairs for 12 pattern/direction combinations. These cover sorted, reverse, all equal, duplicate-heavy, random, and mixed runs. The 4,096-row random cases produced 62,900 ascending and 64,769 descending pairs. Each measured variant also ran the independent full output and owner checks. [Exact pair audit](rule_probe.py) · [Counts and verification](rule_verify.py)

| EPYC 9V74 operation | Baseline A/B, µs | Direction selected A/B, µs | Matched Rust A/B, µs | Candidate / Rust A/B |
| --- | ---: | ---: | ---: | ---: |
| Full ordinary | 259.04 / 258.30 | 234.17 / 238.93 | 221.15 / 219.49 | 1.059 / 1.089 |
| Full directed | 197.60 / 202.79 | 172.34 / 174.64 | 168.77 / 165.02 | 1.021 / 1.058 |
| Merge in ordinary module | 118.48 / 117.46 | 87.24 / 88.23 | 98.34 / 96.46 | 0.887 / 0.915 |
| Merge in directed module | 118.62 / 121.41 | 87.75 / 85.56 | 98.72 / 95.48 | 0.889 / 0.896 |

This experiment links the controls into a separate binary. Each comparison above pairs programs in the same process, under the same placement. The different complete timings in the first table show how strongly layout and method mix affect the original 1.2× threshold. The separate public baseline and both independent stage comparisons point to the 9V74 merge path. Compared with its own matched baseline, the directed change reduced complete time by 12.8–13.9% and merge replay time by 26.0–29.5%.

| Processor | Placements | Full ordinary candidate / baseline | Full directed candidate / baseline | Directed merge candidate / baseline |
| --- | ---: | ---: | ---: | ---: |
| EPYC 9V74 | 2 | 0.904–0.925 | 0.861–0.872 | 0.705–0.740 |
| EPYC 7763 | 4 | 0.930–0.965 | 0.887–0.948 | 0.770–0.904 |
| EPYC 9V45 | 2 | 1.008–1.014 | 0.995–1.024 | 0.981–1.021 |
| Xeon 6975P-C | 6 | 0.951–0.959 | 0.974–1.0002 | 0.939–0.956 |

For this workload the direction specialization is a compiler research candidate. Adopting it would require an eligibility proof for the comparator and receiver, retention of observable comparator calls, and measurements beyond this single input and row layout. The 9V45 shows a complete-call regression of up to 2.4%. This study supports retaining the existing public algorithm and continuing any specialization work privately. [All secondary control data](merge-rule.tar.gz) · [9V45 and first Xeon control](https://github.com/apology-is-policy/villanelle/actions/runs/48849167082) · [Independent four-runner control](https://github.com/apology-is-policy/villanelle/actions/runs/48849542448)

## Reproduction

The archived stage runs use private workflow snapshots `4325df8653be13afe2beb1e853c0966800a759f1` for Intel and `d15a4f3f009351f2b87360be4a96a2ef3964f655` for the EPYC 7763. The direction study uses `949bbe194144b062b630861cfe7c658463c730a3` and `d0d817b46689a716db3f1ec63b40893820b9ada9`. The joint original-processor run uses `e615f38ddd7a38ae23e42364ac414bced2e2a274`. Its Ubuntu 22.04 job named fifth completed both measurements. The companion 9V74 on Ubuntu latest exited with status 100 after apt reported `E: Package 'clang-15' has no installation candidate`. It supplied no timing. [Qualified Ubuntu 22.04 job](https://github.com/apology-is-policy/villanelle/actions/runs/48849943879/job/150212380456) · [Companion setup failure](https://github.com/apology-is-policy/villanelle/actions/runs/48849943879/job/150212379796) An earlier image could not refresh an unrelated package repository. Its failed setup also supplied no timing.

From the repository root, set `study` to the study directory and run the measurements in separate directories containing the frozen `ordinary.ll` and `module.h`. The scripts require GNU binutils, Linux taskset, Rust 1.97.1 and Clang 15.0.7. The verifier checks the full event order, predecessor/slot coverage, comparator records, file hashes, exported symbols, and opposite placement of the two modules. It reports per-method quartiles, ratios of medians and within-round ratios. The four tarballs include every raw CSV, trace, environment, address table, object digest and captured disassembly from the measured jobs.

```sh
study="$PWD/experiments/collections_review/powersort_native/random_descending_profile"
mkdir -p random-profile/inputs random-profile/stages random-profile/rule random-profile/records
gh run download 48782893208 --name loop-emitted --dir random-profile/inputs
cp random-profile/inputs/ordinary.ll random-profile/inputs/module.h random-profile/stages/
cp random-profile/inputs/ordinary.ll random-profile/inputs/module.h random-profile/rule/
(cd random-profile/stages && CLANG=clang-15 RUSTUP_TOOLCHAIN=1.97.1 "$study/run.sh")
(cd random-profile/rule && MERGE_RULE_PROBE=1 CLANG=clang-15 RUSTUP_TOOLCHAIN=1.97.1 "$study/run.sh")
(
    cd random-profile/records
    mkdir stages rules
    tar -xzf "$study/intel-stages.tar.gz" -C stages
    tar -xzf "$study/amd-stages.tar.gz" -C stages
    tar -xzf "$study/merge-rule.tar.gz" -C rules
    tar -xzf "$study/epyc-9v74.tar.gz"
    python3 "$study/verify.py" stages/* epyc-9v74-stages
    python3 "$study/rule_verify.py" rules/* epyc-9v74-rule
)
```
