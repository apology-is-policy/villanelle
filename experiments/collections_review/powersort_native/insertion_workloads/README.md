# Stable insertion in the public Powersort operation

Each host ran 108 inputs in two link orders. The six implementations received identical owning rows and the same direction. After each sort the C caller checked the key, original ordinal, owning buffer address, capacity and bytes of every row. Preparation and observation fall outside the timed interval. Each reported value is the median of rounds 1 through 11, in nanoseconds per sort. Round 0 warms the program. The input sizes are 31, 32, 33, 63, 64, 65, 257, 4,096 and 32,768. Each size has six patterns and two directions.

The directed candidate first runs the original comparator, then selects the comparator direction for its insertion scan when a move is required. A contiguous shift moves the displaced rows. The comparison against Rust uses the same block shift. The ordinary source and its equivalent Rust implementation supply an independent baseline. The plain block candidate uses the original comparator for every pair. The generated IR experiment is specialized to the measured direction comparator.

| Host and link order | Source cases over 1.2× matched Rust | Plain block over 1.2× | Directed block over 1.2× | Worst directed / matched Rust |
| --- | ---: | ---: | ---: | ---: |
| Xeon 8573C, normal first | 1 | 42 | 0 | 1.166 |
| Xeon 8573C, variants first | 2 | 42 | 0 | 1.177 |
| EPYC 9V74, normal first | 7 | 46 | 2 | 1.214 |
| EPYC 9V74, variants first | 5 | 39 | 5 | 1.230 |
| Neoverse N2, normal first | 1 | 0 | 1 | 1.217 |
| Neoverse N2, variants first | 1 | 1 | 0 | 1.165 |

The directed candidate missed 8 of 648 workload and layout combinations against its matched Rust. The ordinary source missed 17 in this run. The largest directed residual was random descending at 4,096 rows on EPYC. Keep the public implementation and the half-vector workspace while those cases are investigated. This experiment measured timings; the earlier counted runs compared movement, allocations and comparator traces.

Run `python3 summarize.py > summary.csv` in this directory to reproduce all 648 rows. To repeat the measurement, dispatch the [pinned workflow](https://github.com/apology-is-policy/villanelle/blob/2418eaa442827ef2ab87e3e7760e053ba7309356/.github/workflows/v2.yml). It fetches the original compiler output and C driver, produces the candidate bodies, builds with Clang and Rust at optimization level 3 for the local CPU, and runs on a pinned logical CPU. Each compressed CSV contains 7,776 timings, including warm-up. [Hosted run and native disassembly](https://github.com/apology-is-policy/villanelle/actions/runs/48832905605)

| Runner | CPU | Clang | Rust |
| --- | --- | --- | --- |
| ubuntu-22.04 | INTEL(R) XEON(R) PLATINUM 8573C | Ubuntu clang version 15.0.7 | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-24.04 | AMD EPYC 9V74 80-Core Processor | Ubuntu clang version 18.1.3 (1ubuntu1) | rustc 1.97.1 (8bab26f4f 2026-07-14) |
| ubuntu-24.04-arm | Neoverse-N2 | Ubuntu clang version 18.1.3 (1ubuntu1) | rustc 1.97.1 (8bab26f4f 2026-07-14) |
