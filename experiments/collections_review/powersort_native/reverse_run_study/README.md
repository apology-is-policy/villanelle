# Stable sort on a single descending run

This study asks why 31 owning rows in reverse order exceeded the Phase 5 timing
target. Both Powersorts recognized one natural run. Each compared 30 adjacent
pairs, exchanged 15 pairs of rows and allocated zero bytes. Insertion and merge
moved no rows on this input.

On the EPYC 9V74 with Clang 15.0.7, scanning the run took about 21–23 ns in
Villanelle and 24 ns in Rust. Reversing the row pairs took about 25 ns and
19 ns respectively. Changing the native reversal regressed complete sorts on
other placements and on Arm. Finishing as soon as the first run covers the
input also changes observable resource behavior. With capacity 30, the public
control exhausted on the empty scratch append and the shortcut returned all
31 rows. Refusing the first pending-merge frame distinguished the two controls
at both target widths. Retaining those calls and the append preserved all 44
tested outcomes and all 32 allocation and comparator traces.

| Whole sort of 31 rows, median ns/call | Public object linked first | Candidate object linked first |
| --- | ---: | ---: |
| Public Villanelle | 45.09 | 46.45 |
| Villanelle with the first-run path and original scheduler calls | 44.76 | 46.69 |
| Rust with adjacent insertion swaps | 35.84 | 37.56 |
| Rust with block insertion | 36.97 | 37.28 |

The public sorter uses adjacent insertion swaps. Neither Rust build entered
insertion on these 31 rows. The candidate exceeded the 1.2× threshold in both
placements against either Rust build. On 4,096 random descending rows the
directed-insertion candidate took 1.200153× and 1.201091× block-insertion Rust.
Retain the public source and reversal while both workloads remain open.
[Original processor and compiler](https://github.com/apology-is-policy/villanelle/actions/runs/48846078217).

## Reproduce the comparisons

From this directory, run the following commands. The first regenerates every
median from the 89,244 raw observations. Each group has one warm-up and 36
measured rounds. Its two ratio columns use the adjacent-swap and block-insertion
Rust implementations respectively. The second checks the allocation,
comparison, capacity, frame-refusal and cancellation records across four
sources.

```sh
python3 summarize.py > medians.csv
python3 verify_observations.py
```

The SHA-256 of `medians.csv` is `772f6a2b4333cfba287afa455339f50a3f31b2eb07d93ae5e5951db44bd71a6c`. The process, compiler and link-order
controls, complete source variants and frozen native modules are available
with their build commands. [Rebuild the study](https://github.com/apology-is-policy/villanelle/tree/16235ba5618e2d6e2ef2af88c08dab1f59f50ac5/experiments/collections_review/powersort_native/reverse_run_study).
